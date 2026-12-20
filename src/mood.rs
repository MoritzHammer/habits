//! Mood and energy per day (1 to 5) and how they relate to the habits.

use std::collections::{BTreeSet, HashMap};

use axum::{
    extract::{Query, State},
    Extension, Json,
};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::SqlitePool;

use crate::{auth::CurrentUser, error::{AppError, AppResult}, habits, state::AppState};

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct Mood {
    pub mood: Option<i64>,
    pub energy: Option<i64>,
}

pub async fn get(db: &SqlitePool, user_id: i64, day: NaiveDate) -> AppResult<Option<Mood>> {
    Ok(sqlx::query_as("SELECT mood, energy FROM moods WHERE user_id = ? AND day = ?").bind(user_id).bind(habits::fmt(day)).fetch_optional(db).await?)
}

#[derive(Deserialize)]
pub struct MoodInput {
    date: Option<String>,
    /// 1 to 5, 0 clears the value, missing keeps it.
    mood: Option<i64>,
    energy: Option<i64>,
}

fn clean(v: Option<i64>, old: Option<i64>) -> AppResult<Option<i64>> {
    match v {
        None => Ok(old),
        Some(0) => Ok(None),
        Some(n) if (1..=5).contains(&n) => Ok(Some(n)),
        Some(_) => Err(AppError::BadRequest("Stimmung und Energie gehen von 1 bis 5.".into())),
    }
}

pub async fn put(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<MoodInput>) -> AppResult<Json<Option<Mood>>> {
    let day = habits::checked_day(i.date.as_deref())?;
    let old = get(&s.db, u.id, day).await?;
    let mood = clean(i.mood, old.as_ref().and_then(|m| m.mood))?;
    let energy = clean(i.energy, old.as_ref().and_then(|m| m.energy))?;
    if mood.is_none() && energy.is_none() {
        sqlx::query("DELETE FROM moods WHERE user_id = ? AND day = ?").bind(u.id).bind(habits::fmt(day)).execute(&s.db).await?;
        return Ok(Json(None));
    }
    sqlx::query(
        "INSERT INTO moods (user_id, day, mood, energy) VALUES (?, ?, ?, ?)
         ON CONFLICT(user_id, day) DO UPDATE SET mood = excluded.mood, energy = excluded.energy",
    )
    .bind(u.id)
    .bind(habits::fmt(day))
    .bind(mood)
    .bind(energy)
    .execute(&s.db)
    .await?;
    Ok(Json(Some(Mood { mood, energy })))
}

#[derive(Default, Deserialize)]
pub struct StatsQuery {
    days: Option<i64>,
}

fn avg(v: &[i64]) -> Option<f64> {
    (!v.is_empty()).then(|| v.iter().sum::<i64>() as f64 / v.len() as f64)
}

/// Averages and the difference per habit between days with and without a completion.
pub async fn stats(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Query(q): Query<StatsQuery>) -> AppResult<Json<Value>> {
    let window = q.days.unwrap_or(90).clamp(14, 730);
    let from = habits::today() - chrono::Duration::days(window);
    let rows: Vec<(String, Option<i64>, Option<i64>)> =
        sqlx::query_as("SELECT day, mood, energy FROM moods WHERE user_id = ? AND day >= ? ORDER BY day").bind(u.id).bind(habits::fmt(from)).fetch_all(&s.db).await?;
    let mut mood_by_day: HashMap<NaiveDate, i64> = HashMap::new();
    let mut energy_by_day: HashMap<NaiveDate, i64> = HashMap::new();
    let mut series = Vec::new();
    for (day, m, e) in &rows {
        if let Ok(d) = habits::parse_day(day) {
            if let Some(m) = m {
                mood_by_day.insert(d, *m);
            }
            if let Some(e) = e {
                energy_by_day.insert(d, *e);
            }
        }
        series.push(json!({ "day": day, "mood": m, "energy": e }));
    }
    let days = habits::load_days(&s.db, u.id).await?;
    let list = habits::list_habits(&s.db, u.id, false).await?;
    let empty = BTreeSet::new();
    let mut per_habit = Vec::new();
    for h in &list {
        let set = days.get(&h.id).unwrap_or(&empty);
        for (label, by_day) in [("mood", &mood_by_day), ("energy", &energy_by_day)] {
            let (mut with, mut without) = (Vec::new(), Vec::new());
            for (d, v) in by_day.iter() {
                if set.contains(d) { with.push(*v) } else { without.push(*v) }
            }
            // Mindestens drei Tage auf beiden Seiten, sonst ist der Vergleich Zufall.
            if with.len() >= 3 && without.len() >= 3 {
                per_habit.push(json!({
                    "id": h.id, "title": h.title, "icon": h.icon, "metric": label,
                    "with": avg(&with), "without": avg(&without), "n_with": with.len(), "n_without": without.len(),
                }));
            }
        }
    }
    let all_m: Vec<i64> = mood_by_day.values().copied().collect();
    let all_e: Vec<i64> = energy_by_day.values().copied().collect();
    Ok(Json(json!({ "days": window, "tracked": rows.len(), "avg_mood": avg(&all_m), "avg_energy": avg(&all_e), "series": series, "habits": per_habit })))
}

/// Habit-to-habit correlations over the last 90 days.
pub async fn correlations(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    let today = habits::today();
    let from = today - chrono::Duration::days(89);
    let list = habits::list_habits(&s.db, u.id, false).await?;
    let days = habits::load_days(&s.db, u.id).await?;
    let empty = BTreeSet::new();
    let mut pairs = Vec::new();
    for a in &list {
        let sa = days.get(&a.id).unwrap_or(&empty);
        let a_start = a.start().max(from);
        for b in &list {
            if a.id == b.id {
                continue;
            }
            let sb = days.get(&b.id).unwrap_or(&empty);
            let start = a_start.max(b.start());
            if start > today {
                continue;
            }
            let (mut with_n, mut with_b, mut without_n, mut without_b) = (0usize, 0usize, 0usize, 0usize);
            let mut d = start;
            while d <= today {
                if sa.contains(&d) {
                    with_n += 1;
                    if sb.contains(&d) {
                        with_b += 1;
                    }
                } else {
                    without_n += 1;
                    if sb.contains(&d) {
                        without_b += 1;
                    }
                }
                d += chrono::Duration::days(1);
            }
            if with_n >= 5 && without_n >= 5 {
                let rw = with_b as f64 / with_n as f64;
                let rwo = without_b as f64 / without_n as f64;
                let diff = rw - rwo;
                if diff.abs() >= 0.15 {
                    pairs.push((
                        diff.abs(),
                        json!({
                            "a_id": a.id, "a_title": a.title, "a_icon": a.icon,
                            "b_id": b.id, "b_title": b.title, "b_icon": b.icon,
                            "rate_with": rw, "rate_without": rwo, "diff": diff,
                        }),
                    ));
                }
            }
        }
    }
    pairs.sort_by(|x, y| y.0.partial_cmp(&x.0).unwrap_or(std::cmp::Ordering::Equal));
    pairs.truncate(8);
    let out: Vec<Value> = pairs.into_iter().map(|(_, v)| v).collect();
    Ok(Json(json!({ "pairs": out })))
}
