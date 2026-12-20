//! Apple Health und andere Quellen: ein Kurzbefehl lädt Trainings (oder fertige Werte) stapelweise hoch.
//! Die Trainingsart wird über eine Zuordnung (Einstellungen) einem Habit zugeordnet. Mit Schlüssel, wie `/api/hook`.

use std::collections::{BTreeMap, HashMap};

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    Extension, Json,
};
use chrono::Duration;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    auth::CurrentUser,
    error::{AppError, AppResult},
    habits::{self, CheckChange},
    hooks,
    state::AppState,
};

const MAX_ITEMS: usize = 3000;
const MAX_MAPS: i64 = 60;

/// Häufige Trainingsarten aus Apple Health (englische Namen, wie ein Kurzbefehl sie liefert).
const SUGGESTIONS: &[&str] = &[
    "Traditional Strength Training",
    "Functional Strength Training",
    "Core Training",
    "High Intensity Interval Training",
    "Running",
    "Walking",
    "Hiking",
    "Cycling",
    "Swimming",
    "Yoga",
    "Pilates",
    "Rowing",
    "Elliptical",
    "Mixed Cardio",
    "Traditionelles Krafttraining",
    "Funktionelles Krafttraining",
    "Laufen",
    "Gehen",
    "Radfahren",
    "Schwimmen",
];

fn key(t: &str) -> String {
    t.trim().to_lowercase()
}

pub async fn list_maps(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    let rows: Vec<(i64, String, i64, String)> = sqlx::query_as(
        "SELECT m.id, m.workout_type, m.habit_id, h.title FROM workout_maps m JOIN habits h ON h.id = m.habit_id WHERE m.user_id = ? ORDER BY m.workout_type",
    )
    .bind(u.id)
    .fetch_all(&s.db)
    .await?;
    let maps: Vec<Value> = rows.into_iter().map(|(id, t, hid, title)| json!({ "id": id, "type": t, "habit_id": hid, "habit": title })).collect();
    Ok(Json(json!({ "maps": maps, "suggestions": SUGGESTIONS })))
}

#[derive(Deserialize)]
pub struct MapInput {
    #[serde(rename = "type")]
    workout_type: String,
    habit_id: i64,
}

pub async fn put_map(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<MapInput>) -> AppResult<(StatusCode, Json<Value>)> {
    let t = key(&i.workout_type);
    if t.is_empty() || t.chars().count() > 60 {
        return Err(AppError::BadRequest("Die Trainingsart fehlt oder ist zu lang.".into()));
    }
    habits::get_habit(&s.db, u.id, i.habit_id).await?;
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM workout_maps WHERE user_id = ? AND workout_type <> ?").bind(u.id).bind(&t).fetch_one(&s.db).await?;
    if n >= MAX_MAPS {
        return Err(AppError::BadRequest("Es sind höchstens 60 Zuordnungen möglich.".into()));
    }
    sqlx::query("INSERT INTO workout_maps (user_id, workout_type, habit_id) VALUES (?, ?, ?) ON CONFLICT(user_id, workout_type) DO UPDATE SET habit_id = excluded.habit_id")
        .bind(u.id)
        .bind(&t)
        .bind(i.habit_id)
        .execute(&s.db)
        .await?;
    let (_, Json(v)) = (StatusCode::OK, list_maps(State(s), Extension(u)).await?);
    Ok((StatusCode::CREATED, Json(v)))
}

pub async fn delete_map(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<StatusCode> {
    sqlx::query("DELETE FROM workout_maps WHERE id = ? AND user_id = ?").bind(id).bind(u.id).execute(&s.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct Item {
    /// Trainingsart, wird über die Zuordnung einem Habit zugeordnet.
    #[serde(rename = "type", default)]
    workout_type: Option<String>,
    /// Alternativ direkt das Habit (Id oder Titel).
    #[serde(default)]
    habit: Option<Value>,
    date: String,
    /// Dauer: Zahl in Minuten oder Text wie "45 min", "1 hr 5 min", "1:05:30".
    #[serde(default)]
    duration: Option<Value>,
    /// Fertiger Wert (Schritte, Liter ...), wird je Habit und Tag addiert.
    #[serde(default)]
    value: Option<f64>,
    /// Aktive Energie in kcal (Training), geht in die Notiz.
    #[serde(default)]
    energy: Option<f64>,
    /// Durchschnittspuls in Schlägen pro Minute, geht in die Notiz und dient als Ersatz für `effort`.
    #[serde(default)]
    heart_rate: Option<f64>,
    /// Anstrengung des Trainings wie in Apple Health (1 bis 10), wird auf 1 bis 5 umgerechnet.
    #[serde(default)]
    effort: Option<f64>,
    /// Beim automatischen Anlegen: Einheit und Tagesziel des neuen Zahl-Habits.
    #[serde(default)]
    unit: Option<String>,
    #[serde(default)]
    target: Option<f64>,
}

#[derive(Deserialize)]
pub struct ImportBody {
    items: Vec<Item>,
    /// Legt für unbekannte `habit`-Namen mit `value` ein Zahl-Habit an (Schritte, Stehstunden, Aktivitätsminuten ...).
    #[serde(default)]
    auto_create: bool,
}

/// Anstrengung 1 bis 5 aus Apples Wert (1 bis 10) oder, ersatzweise, dem Durchschnittspuls.
fn effort_level(effort: Option<f64>, heart_rate: Option<f64>) -> Option<i64> {
    if let Some(e) = effort.filter(|e| e.is_finite() && *e >= 1.0) {
        return Some(((e.min(10.0) / 2.0).ceil() as i64).clamp(1, 5));
    }
    heart_rate.filter(|h| h.is_finite() && *h >= 40.0).map(|h| match h {
        h if h < 100.0 => 1,
        h if h < 115.0 => 2,
        h if h < 130.0 => 3,
        h if h < 145.0 => 4,
        _ => 5,
    })
}

const NOTE_PREFIX: &str = "Health: ";

fn health_note(minutes: f64, energy: f64, hr: Option<f64>, effort: Option<i64>) -> Option<String> {
    let mut parts = Vec::new();
    if minutes > 0.0 {
        parts.push(format!("{} Min", minutes.round() as i64));
    }
    if let Some(e) = effort {
        parts.push(format!("Anstrengung {e}/5"));
    }
    if let Some(h) = hr {
        parts.push(format!("Puls {}", h.round() as i64));
    }
    if energy > 0.0 {
        parts.push(format!("{} kcal", energy.round() as i64));
    }
    (!parts.is_empty()).then(|| format!("{NOTE_PREFIX}{}", parts.join(", ")))
}

/// Tageswerte eines Habits aus allen Einträgen des Tages.
#[derive(Default)]
struct Agg {
    minutes: f64,
    value: f64,
    has_value: bool,
    energy: f64,
    hr_sum: f64,
    hr_n: u32,
    effort: Option<i64>,
}

/// Dauer in Minuten aus einer Zahl oder einem Text ("45 min", "1 hr 5 min", "1:05:30", "45,5").
pub fn parse_minutes(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64().filter(|m| m.is_finite() && *m >= 0.0),
        Value::String(s) => {
            let t = s.trim().to_lowercase().replace(',', ".");
            if t.is_empty() {
                return None;
            }
            if t.contains(':') {
                let p: Vec<f64> = t.split(':').filter_map(|x| x.trim().parse().ok()).collect();
                return match p.as_slice() {
                    [h, m] => Some(h * 60.0 + m),
                    [h, m, sec] => Some(h * 60.0 + m + sec / 60.0),
                    _ => None,
                };
            }
            if let Ok(n) = t.parse::<f64>() {
                return (n >= 0.0).then_some(n);
            }
            let (mut total, mut num, mut any) = (0.0, String::new(), false);
            let mut chars = t.chars().peekable();
            while let Some(c) = chars.next() {
                if c.is_ascii_digit() || (c == '.' && !num.is_empty()) {
                    num.push(c);
                } else if c.is_alphabetic() && !num.is_empty() {
                    let mut unit = c.to_string();
                    while let Some(n) = chars.peek().copied().filter(|n| n.is_alphabetic()) {
                        unit.push(n);
                        chars.next();
                    }
                    let x: f64 = num.parse().ok()?;
                    total += match unit.as_str() {
                        "h" | "hr" | "hrs" | "std" | "stunde" | "stunden" | "hour" | "hours" => x * 60.0,
                        "m" | "min" | "mins" | "minute" | "minuten" | "minutes" => x,
                        "s" | "sec" | "secs" | "sek" | "second" | "seconds" | "sekunden" => x / 60.0,
                        _ => return None,
                    };
                    num.clear();
                    any = true;
                }
            }
            any.then_some(total)
        }
        _ => None,
    }
}

fn is_minutes(unit: &str) -> bool {
    matches!(unit.trim().to_lowercase().trim_end_matches('.'), "min" | "mins" | "minute" | "minuten")
}
fn is_hours(unit: &str) -> bool {
    matches!(unit.trim().to_lowercase().trim_end_matches('.'), "h" | "std" | "stunde" | "stunden")
}

/// Lädt viele Einträge auf einmal hoch. Gleiche Habits und Tage werden zusammengefasst (Summe), ein erneuter
/// Upload ändert nichts: ein vorhandener Haken bleibt, ein vorhandener Wert wird nur größer, nie kleiner.
pub async fn import(State(s): State<AppState>, headers: HeaderMap, Json(body): Json<ImportBody>) -> AppResult<Json<Value>> {
    let user_id = hooks::user_for_token(&s, &headers).await?;
    if body.items.len() > MAX_ITEMS {
        return Err(AppError::BadRequest(format!("Höchstens {MAX_ITEMS} Einträge pro Aufruf.")));
    }
    let maps: HashMap<String, i64> = sqlx::query_as::<_, (String, i64)>("SELECT workout_type, habit_id FROM workout_maps WHERE user_id = ?").bind(user_id).fetch_all(&s.db).await?.into_iter().collect();
    let mut all = habits::list_habits(&s.db, user_id, false).await?;
    let limit = habits::today() + Duration::days(1);

    let mut groups: BTreeMap<(i64, String), Agg> = BTreeMap::new();
    let mut created: Vec<String> = Vec::new();
    let mut unmapped: BTreeMap<String, u32> = BTreeMap::new();
    let mut missing: BTreeMap<String, u32> = BTreeMap::new();
    for it in &body.items {
        let day = habits::parse_day(it.date.trim().get(..10).unwrap_or(""))?;
        if day > limit || day < habits::today() - Duration::days(365 * 10) {
            return Err(AppError::BadRequest(format!("Das Datum {} ist nicht erlaubt.", it.date)));
        }
        let habit_id = if let Some(k) = &it.habit {
            match hooks::find(&s, user_id, k).await {
                Ok(h) => h.id,
                Err(_) if body.auto_create && it.value.is_some() && k.as_str().is_some_and(|t| !t.trim().is_empty() && t.trim().chars().count() <= 60) => {
                    let title = k.as_str().unwrap_or_default().trim().to_string();
                    let input: habits::HabitInput = serde_json::from_value(json!({
                        "title": title, "kind": "count", "unit": it.unit.clone().unwrap_or_default().trim(), "target": it.target.filter(|t| *t > 0.0).unwrap_or(1.0)
                    }))
                    .map_err(|e| AppError::BadRequest(e.to_string()))?;
                    let mut input = input;
                    input.validate()?;
                    let id = habits::insert_habit(&s.db, user_id, &input, &habits::fmt(habits::today())).await?;
                    all.push(habits::get_habit(&s.db, user_id, id).await?);
                    created.push(title);
                    id
                }
                Err(_) => {
                    *missing.entry(k.to_string().trim_matches('"').to_string()).or_default() += 1;
                    continue;
                }
            }
        } else if let Some(t) = it.workout_type.as_deref().map(key).filter(|t| !t.is_empty()) {
            match maps.get(&t) {
                Some(id) if all.iter().any(|h| h.id == *id) => *id,
                _ => {
                    *unmapped.entry(it.workout_type.clone().unwrap_or_default().trim().to_string()).or_default() += 1;
                    continue;
                }
            }
        } else {
            return Err(AppError::BadRequest("Jeder Eintrag braucht eine Trainingsart (type) oder ein Habit.".into()));
        };
        let e = groups.entry((habit_id, habits::fmt(day))).or_default();
        if let Some(m) = it.duration.as_ref().and_then(parse_minutes) {
            e.minutes += m;
        }
        if let Some(v) = it.value.filter(|v| v.is_finite() && *v >= 0.0) {
            e.value += v;
            e.has_value = true;
        }
        if let Some(k) = it.energy.filter(|k| k.is_finite() && *k > 0.0) {
            e.energy += k;
        }
        if let Some(h) = it.heart_rate.filter(|h| h.is_finite() && *h >= 40.0) {
            e.hr_sum += h;
            e.hr_n += 1;
        }
        if let Some(l) = effort_level(it.effort, it.heart_rate) {
            e.effort = Some(e.effort.map_or(l, |o| o.max(l)));
        }
    }

    let (mut written, mut kept) = (0u32, 0u32);
    let mut days: BTreeMap<String, u32> = BTreeMap::new();
    for ((hid, day), g) in groups {
        let (minutes, value, has_value) = (g.minutes, g.value, g.has_value);
        let hr = (g.hr_n > 0).then(|| g.hr_sum / g.hr_n as f64);
        let note = health_note(minutes, g.energy, hr, g.effort);
        let Some(habit) = all.iter().find(|h| h.id == hid) else { continue };
        let d = habits::parse_day(&day)?;
        let old: Option<(String, Option<f64>, String, Option<i64>)> = sqlx::query_as("SELECT status, value, note, effort FROM checks WHERE habit_id = ? AND day = ?").bind(hid).bind(&day).fetch_optional(&s.db).await?;
        // Eine eigene Notiz oder Anstrengung bleibt, nur frühere Health-Notizen werden ersetzt.
        let new_note = note.clone().filter(|n| old.as_ref().is_none_or(|o| o.2.is_empty() || o.2.starts_with(NOTE_PREFIX)) && old.as_ref().is_none_or(|o| &o.2 != n));
        let new_effort = g.effort.filter(|_| old.as_ref().is_none_or(|o| o.3.is_none()));
        let details = new_note.is_some() || new_effort.is_some();
        let change = if habit.kind == "count" {
            let amount = if has_value { Some(value) } else if is_minutes(&habit.unit) && minutes > 0.0 { Some(minutes) } else if is_hours(&habit.unit) && minutes > 0.0 { Some(minutes / 60.0) } else { None };
            match amount {
                Some(a) => {
                    let a = (a * 10.0).round() / 10.0;
                    if old.as_ref().is_some_and(|(st, v, ..)| st == "skip" || (v.unwrap_or(0.0) >= a && !details)) {
                        None
                    } else {
                        Some(CheckChange { done: false, skip: false, value: Some(a.max(old.as_ref().and_then(|o| o.1).unwrap_or(0.0))), note: new_note.clone(), minimal: false, effort: new_effort, steps_done: None })
                    }
                }
                // Zahl-Habit ohne passende Einheit: nur abhaken (Ziel erreicht).
                None => (!old.as_ref().is_some_and(|(st, ..)| st == "skip" || (st == "done" && !details))).then_some(CheckChange { done: true, skip: false, value: None, note: new_note.clone(), minimal: false, effort: new_effort, steps_done: None }),
            }
        } else {
            (!old.as_ref().is_some_and(|(st, ..)| st == "skip" || (st == "done" && !details))).then_some(CheckChange { done: true, skip: false, value: None, note: new_note.clone(), minimal: false, effort: new_effort, steps_done: None })
        };
        match change {
            Some(c) => {
                habits::apply_check(&s.db, habit, d, c).await?;
                written += 1;
                *days.entry(habit.title.clone()).or_default() += 1;
            }
            None => kept += 1,
        }
    }
    let by_habit: Vec<Value> = days.into_iter().map(|(h, n)| json!({ "habit": h, "days": n })).collect();
    Ok(Json(json!({
        "ok": true,
        "received": body.items.len(),
        "written": written,
        "unchanged": kept,
        "habits": by_habit,
        "created": created,
        "unmapped": unmapped.into_iter().map(|(t, n)| json!({ "type": t, "count": n })).collect::<Vec<_>>(),
        "missing": missing.into_iter().map(|(t, n)| json!({ "habit": t, "count": n })).collect::<Vec<_>>(),
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_are_read_from_numbers_and_texts() {
        let m = |v: Value| parse_minutes(&v);
        assert_eq!(m(json!(45)), Some(45.0));
        assert_eq!(m(json!("45 min")), Some(45.0));
        assert_eq!(m(json!("1 hr 5 min")), Some(65.0));
        assert_eq!(m(json!("1h 5m 30s")), Some(65.5));
        assert_eq!(m(json!("1:05:30")), Some(65.5));
        assert_eq!(m(json!("52,5")), Some(52.5));
        assert_eq!(m(json!("1 Std. 5 Min.")), Some(65.0));
        assert_eq!(m(json!("55 Min.")), Some(55.0));
        assert_eq!(m(json!("zwei Stunden")), None);
        assert_eq!(m(json!(-3)), None);
    }
}
