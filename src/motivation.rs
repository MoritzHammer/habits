//! Motivation: Grund, Identität und Belohnung pro Habit, Hinweise auf der Übersicht
//! (nie zweimal verpassen, Belohnung erreicht, Ziel anheben, Jahrestage) und Einträge für schlechte Tage.

use std::collections::{BTreeSet, HashMap};

use axum::{
    extract::{Path, Query, State},
    Extension, Json,
};
use chrono::Duration;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::SqlitePool;

use crate::{
    auth::CurrentUser,
    error::{AppError, AppResult},
    habits::{self, Habit},
    state::AppState,
};

#[derive(Debug, Clone, Default, sqlx::FromRow)]
struct Motivation {
    habit_id: i64,
    why: String,
    identity: String,
    reward: String,
    reward_after: i64,
    reward_claimed: i64,
    raise_dismissed: Option<String>,
}

async fn load_all(db: &SqlitePool, user_id: i64) -> AppResult<HashMap<i64, Motivation>> {
    let rows: Vec<Motivation> = sqlx::query_as(
        "SELECT m.habit_id, m.why, m.identity, m.reward, m.reward_after, m.reward_claimed, m.raise_dismissed
         FROM habit_motivation m JOIN habits h ON h.id = m.habit_id WHERE h.user_id = ?",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|m| (m.habit_id, m)).collect())
}

fn default_for(habit_id: i64) -> Motivation {
    Motivation { habit_id, reward_after: 30, ..Default::default() }
}

/// Erreichte Belohnungen, die noch nicht abgeholt sind: Gesamtzahl geteilt durch Schwelle minus Abgeholte.
pub fn rewards_due(total: i64, after: i64, claimed: i64) -> i64 {
    if after < 1 {
        return 0;
    }
    (total / after - claimed).max(0)
}

/// Neuer Zielwert beim automatischen Steigern, `None` wenn das Habit keinen Wert zum Anheben hat.
pub fn raised(h: &Habit) -> Option<(String, f64)> {
    if h.mode == "quit" || h.archived {
        return None;
    }
    if h.kind == "count" && h.target > 0.0 {
        let next = if h.target >= 10.0 { (h.target * 1.1).ceil() } else { h.target + 1.0 };
        return Some(("target".into(), next));
    }
    if h.freq == "weekly" && h.per_week < 7 {
        return Some(("per_week".into(), (h.per_week + 1) as f64));
    }
    None
}

fn clean_text(s: &str, max: usize, what: &str) -> AppResult<String> {
    let t = s.trim().to_string();
    if t.chars().count() > max {
        return Err(AppError::BadRequest(format!("{what} ist zu lang (höchstens {max} Zeichen).")));
    }
    Ok(t)
}

#[derive(Deserialize)]
pub struct MotivationInput {
    why: Option<String>,
    identity: Option<String>,
    reward: Option<String>,
    reward_after: Option<i64>,
}

pub async fn put_habit(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>, Json(i): Json<MotivationInput>) -> AppResult<Json<Value>> {
    habits::get_habit(&s.db, u.id, id).await?;
    let old = load_all(&s.db, u.id).await?.remove(&id).unwrap_or_else(|| default_for(id));
    let why = match &i.why { Some(v) => clean_text(v, 300, "Der Grund")?, None => old.why };
    let identity = match &i.identity { Some(v) => clean_text(v, 120, "Die Identität")?, None => old.identity };
    let reward = match &i.reward { Some(v) => clean_text(v, 120, "Die Belohnung")?, None => old.reward.clone() };
    let after = i.reward_after.unwrap_or(old.reward_after);
    if !(1..=1000).contains(&after) {
        return Err(AppError::BadRequest("Die Belohnung kommt nach 1 bis 1000 erledigten Tagen.".into()));
    }
    // Eine geänderte Schwelle startet neu, damit nichts rückwirkend fällig wird.
    let claimed = if after != old.reward_after || old.reward.is_empty() { total_done(&s.db, id).await? / after } else { old.reward_claimed };
    sqlx::query(
        "INSERT INTO habit_motivation (habit_id, why, identity, reward, reward_after, reward_claimed) VALUES (?, ?, ?, ?, ?, ?)
         ON CONFLICT(habit_id) DO UPDATE SET why = excluded.why, identity = excluded.identity, reward = excluded.reward,
         reward_after = excluded.reward_after, reward_claimed = excluded.reward_claimed",
    )
    .bind(id)
    .bind(&why)
    .bind(&identity)
    .bind(&reward)
    .bind(after)
    .bind(claimed)
    .execute(&s.db)
    .await?;
    Ok(Json(json!({ "habit_id": id, "why": why, "identity": identity, "reward": reward, "reward_after": after })))
}

pub async fn get_habit(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<Json<Value>> {
    habits::get_habit(&s.db, u.id, id).await?;
    let m = load_all(&s.db, u.id).await?.remove(&id).unwrap_or_else(|| default_for(id));
    Ok(Json(json!({ "habit_id": id, "why": m.why, "identity": m.identity, "reward": m.reward, "reward_after": m.reward_after })))
}

async fn total_done(db: &SqlitePool, habit_id: i64) -> AppResult<i64> {
    Ok(sqlx::query_scalar("SELECT COUNT(*) FROM checks WHERE habit_id = ? AND status = 'done'").bind(habit_id).fetch_one(db).await?)
}

pub async fn claim(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<Json<Value>> {
    habits::get_habit(&s.db, u.id, id).await?;
    let m = load_all(&s.db, u.id).await?.remove(&id).ok_or_else(|| AppError::BadRequest("Für dieses Habit ist keine Belohnung festgelegt.".into()))?;
    if m.reward.is_empty() || rewards_due(total_done(&s.db, id).await?, m.reward_after, m.reward_claimed) < 1 {
        return Err(AppError::BadRequest("Die Belohnung ist noch nicht erreicht.".into()));
    }
    sqlx::query("UPDATE habit_motivation SET reward_claimed = reward_claimed + 1 WHERE habit_id = ?").bind(id).execute(&s.db).await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn dismiss_raise(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<Json<Value>> {
    habits::get_habit(&s.db, u.id, id).await?;
    sqlx::query(
        "INSERT INTO habit_motivation (habit_id, raise_dismissed) VALUES (?, ?)
         ON CONFLICT(habit_id) DO UPDATE SET raise_dismissed = excluded.raise_dismissed",
    )
    .bind(id)
    .bind(habits::fmt(habits::today()))
    .execute(&s.db)
    .await?;
    Ok(Json(json!({ "ok": true })))
}

pub async fn apply_raise(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<Json<Value>> {
    let h = habits::get_habit(&s.db, u.id, id).await?;
    let Some((field, value)) = raised(&h) else {
        return Err(AppError::BadRequest("Bei diesem Habit gibt es nichts zum Anheben.".into()));
    };
    if field == "target" {
        sqlx::query("UPDATE habits SET target = ? WHERE id = ? AND user_id = ?").bind(value).bind(id).bind(u.id).execute(&s.db).await?;
    } else {
        sqlx::query("UPDATE habits SET per_week = ? WHERE id = ? AND user_id = ?").bind(value as i64).bind(id).bind(u.id).execute(&s.db).await?;
    }
    // Ein frischer Zähler: die nächsten Wochen entscheiden, ob es wieder leicht fällt.
    sqlx::query("INSERT INTO habit_motivation (habit_id, raise_dismissed) VALUES (?, ?) ON CONFLICT(habit_id) DO UPDATE SET raise_dismissed = excluded.raise_dismissed")
        .bind(id)
        .bind(habits::fmt(habits::today()))
        .execute(&s.db)
        .await?;
    Ok(Json(json!({ "field": field, "value": value })))
}

#[derive(Default, Deserialize)]
pub struct HintsQuery {
    pub date: Option<String>,
}

/// Meilensteine in Tagen seit dem ersten erledigten Tag.
const ANNIVERSARIES: [i64; 8] = [30, 100, 200, 365, 500, 730, 1000, 1825];

/// Hinweise für die Übersicht: gestern verpasst, Belohnungen, Ziel anheben, Jahrestage.
pub async fn hints(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Query(q): Query<HintsQuery>) -> AppResult<Json<Value>> {
    let today = habits::checked_day(q.date.as_deref())?;
    let yesterday = today - Duration::days(1);
    let list = habits::list_habits(&s.db, u.id, false).await?;
    let days = habits::load_days(&s.db, u.id).await?;
    let skips = habits::load_skips(&s.db, u.id).await?;
    let mot = load_all(&s.db, u.id).await?;
    let handled: BTreeSet<i64> = sqlx::query_scalar::<_, i64>(
        "SELECT c.habit_id FROM checks c JOIN habits h ON h.id = c.habit_id WHERE h.user_id = ? AND c.day = ? AND c.status != 'none'",
    )
    .bind(u.id)
    .bind(habits::fmt(yesterday))
    .fetch_all(&s.db)
    .await?
    .into_iter()
    .collect();
    let recent_from = today - Duration::days(27);
    let efforts: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT c.habit_id, c.effort FROM checks c JOIN habits h ON h.id = c.habit_id
         WHERE h.user_id = ? AND c.status = 'done' AND c.effort IS NOT NULL AND c.day >= ? AND c.day <= ?",
    )
    .bind(u.id)
    .bind(habits::fmt(recent_from))
    .bind(habits::fmt(today))
    .fetch_all(&s.db)
    .await?;
    let mut effort_by: HashMap<i64, Vec<i64>> = HashMap::new();
    for (id, e) in efforts {
        effort_by.entry(id).or_default().push(e);
    }
    let empty = BTreeSet::new();
    let (mut missed, mut rewards, mut raise, mut anniv) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for h in &list {
        let m = mot.get(&h.id).cloned().unwrap_or_else(|| default_for(h.id));
        let done = days.get(&h.id).unwrap_or(&empty);
        let skipped = skips.get(&h.id).unwrap_or(&empty);
        let streak = h.streaks(done, skipped, yesterday).0;

        // Nie zweimal verpassen: gestern fällig, nichts eingetragen, heute noch offen.
        let due_daily = h.freq != "weekly" && h.schedule().scheduled_on(yesterday);
        if due_daily && h.start() <= yesterday && !handled.contains(&h.id) && !skipped.contains(&yesterday) && !done.contains(&today) && h.mode != "quit" {
            let earlier = done.range(..yesterday).next_back().copied();
            let seen = earlier.map(|d| (yesterday - d).num_days()).unwrap_or(i64::MAX);
            // Nur wenn es überhaupt schon eine Gewohnheit gab (in den letzten 14 Tagen etwas erledigt).
            if seen <= 14 {
                missed.push(json!({ "id": h.id, "title": h.title, "icon": h.icon, "color": h.color, "why": m.why, "best_streak": h.streaks(done, skipped, yesterday).1, "last_done_days": seen, "streak": streak }));
            }
        }

        let total = done.len() as i64;
        if !m.reward.is_empty() && rewards_due(total, m.reward_after, m.reward_claimed) > 0 {
            rewards.push(json!({ "id": h.id, "title": h.title, "icon": h.icon, "reward": m.reward, "after": m.reward_after, "total": total }));
        }

        if let Some(v) = effort_by.get(&h.id) {
            let dismissed = m.raise_dismissed.as_deref().and_then(|d| habits::parse_day(d).ok()).is_some_and(|d| d >= recent_from);
            let avg = v.iter().sum::<i64>() as f64 / v.len() as f64;
            // Mindestens sechs Bewertungen in 4 Wochen, und es fällt leicht.
            if v.len() >= 6 && avg <= 2.0 && !dismissed {
                if let Some((field, value)) = raised(h) {
                    raise.push(json!({ "id": h.id, "title": h.title, "icon": h.icon, "avg": avg, "n": v.len(), "field": field, "from": if field == "target" { h.target } else { h.per_week as f64 }, "to": value, "unit": h.unit }));
                }
            }
        }

        if let Some(first) = done.iter().next() {
            let since = (today - *first).num_days();
            if let Some(mile) = ANNIVERSARIES.iter().find(|a| since >= **a && since < **a + 3) {
                let note: Option<String> = sqlx::query_scalar("SELECT note FROM checks WHERE habit_id = ? AND status = 'done' AND note != '' ORDER BY day LIMIT 1").bind(h.id).fetch_optional(&s.db).await?;
                anniv.push(json!({ "id": h.id, "title": h.title, "icon": h.icon, "days": mile, "since": habits::fmt(*first), "total": total, "note": note, "identity": m.identity }));
            }
        }
    }
    Ok(Json(json!({ "missed": missed, "rewards": rewards, "raise": raise, "anniversaries": anniv })))
}

fn mood_of(v: &[i64]) -> Option<f64> {
    (!v.is_empty()).then(|| v.iter().sum::<i64>() as f64 / v.len() as f64)
}

/// Alles für den Motivations-Reiter: Gründe, Identitäten, Belohnungen, Einträge und Stimmungsverlauf.
pub async fn overview(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    let today = habits::today();
    let list = habits::list_habits(&s.db, u.id, false).await?;
    let days = habits::load_days(&s.db, u.id).await?;
    let skips = habits::load_skips(&s.db, u.id).await?;
    let mot = load_all(&s.db, u.id).await?;
    let empty = BTreeSet::new();
    let mut out = Vec::new();
    for h in &list {
        let m = mot.get(&h.id).cloned().unwrap_or_else(|| default_for(h.id));
        let done = days.get(&h.id).unwrap_or(&empty);
        let (cur, best) = h.streaks(done, skips.get(&h.id).unwrap_or(&empty), today);
        let total = done.len() as i64;
        let into = if m.reward_after > 0 { total % m.reward_after } else { 0 };
        out.push(json!({
            "id": h.id, "title": h.title, "icon": h.icon, "color": h.color, "why": m.why, "identity": m.identity, "reward": m.reward,
            "reward_after": m.reward_after, "total": total, "streak": cur, "best": best,
            "reward_due": !m.reward.is_empty() && rewards_due(total, m.reward_after, m.reward_claimed) > 0,
            "reward_progress": into, "reward_claimed": m.reward_claimed,
        }));
    }
    let notes: Vec<(i64, String, String, Option<i64>)> =
        sqlx::query_as("SELECT id, day, text, mood FROM motivation_notes WHERE user_id = ? ORDER BY day DESC, id DESC LIMIT 60").bind(u.id).fetch_all(&s.db).await?;
    let items: Vec<(i64, String, String, String)> =
        sqlx::query_as("SELECT id, kind, text, source FROM motivation_items WHERE user_id = ? ORDER BY id DESC LIMIT 200").bind(u.id).fetch_all(&s.db).await?;
    let from = habits::fmt(today - Duration::days(29));
    let moods: Vec<(String, Option<i64>, Option<i64>)> =
        sqlx::query_as("SELECT day, mood, energy FROM moods WHERE user_id = ? AND day >= ? ORDER BY day").bind(u.id).bind(&from).fetch_all(&s.db).await?;
    let m_vals: Vec<i64> = moods.iter().filter_map(|x| x.1).collect();
    let week_from = habits::fmt(today - Duration::days(6));
    let week: Vec<i64> = moods.iter().filter(|x| x.0 >= week_from).filter_map(|x| x.1).collect();
    // Erledigte Haken der letzten 30 Tage insgesamt, als Ermutigung an schwachen Tagen.
    let done_30: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM checks c JOIN habits h ON h.id = c.habit_id WHERE h.user_id = ? AND c.status = 'done' AND c.day >= ?",
    )
    .bind(u.id)
    .bind(&from)
    .fetch_one(&s.db)
    .await?;
    let done_all: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM checks c JOIN habits h ON h.id = c.habit_id WHERE h.user_id = ? AND c.status = 'done'").bind(u.id).fetch_one(&s.db).await?;
    Ok(Json(json!({
        "habits": out,
        "items": items.into_iter().map(|(id, kind, text, source)| json!({ "id": id, "kind": kind, "text": text, "source": source })).collect::<Vec<_>>(),
        "notes": notes.into_iter().map(|(id, day, text, mood)| json!({ "id": id, "day": day, "text": text, "mood": mood })).collect::<Vec<_>>(),
        "moods": moods.into_iter().map(|(d, m, e)| json!({ "day": d, "mood": m, "energy": e })).collect::<Vec<_>>(),
        "avg_mood": mood_of(&m_vals), "avg_mood_week": mood_of(&week), "done_30": done_30, "done_all": done_all,
    })))
}

#[derive(Deserialize)]
pub struct NoteInput {
    text: String,
    mood: Option<i64>,
    date: Option<String>,
}

pub async fn add_note(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<NoteInput>) -> AppResult<Json<Value>> {
    let text = clean_text(&i.text, 2000, "Der Eintrag")?;
    if text.is_empty() {
        return Err(AppError::BadRequest("Schreib etwas auf.".into()));
    }
    if let Some(m) = i.mood {
        if !(1..=5).contains(&m) {
            return Err(AppError::BadRequest("Die Stimmung geht von 1 bis 5.".into()));
        }
    }
    let day = habits::checked_day(i.date.as_deref())?;
    let id: i64 = sqlx::query_scalar("INSERT INTO motivation_notes (user_id, day, text, mood) VALUES (?, ?, ?, ?) RETURNING id")
        .bind(u.id)
        .bind(habits::fmt(day))
        .bind(&text)
        .bind(i.mood)
        .fetch_one(&s.db)
        .await?;
    // Die Stimmung des Eintrags gilt auch als Stimmung des Tages (Energie bleibt).
    if let Some(m) = i.mood {
        sqlx::query("INSERT INTO moods (user_id, day, mood) VALUES (?, ?, ?) ON CONFLICT(user_id, day) DO UPDATE SET mood = excluded.mood")
            .bind(u.id)
            .bind(habits::fmt(day))
            .bind(m)
            .execute(&s.db)
            .await?;
    }
    Ok(Json(json!({ "id": id, "day": habits::fmt(day), "text": text, "mood": i.mood })))
}

pub async fn delete_note(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<Json<Value>> {
    let r = sqlx::query("DELETE FROM motivation_notes WHERE id = ? AND user_id = ?").bind(id).bind(u.id).execute(&s.db).await?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound("Eintrag nicht gefunden.".into()));
    }
    Ok(Json(json!({ "ok": true })))
}


#[derive(Deserialize)]
pub struct ItemInput {
    kind: String,
    text: String,
    source: Option<String>,
}

/// Eigenes Zitat ("quote") oder etwas, worauf man stolz ist ("proud").
pub async fn add_item(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<ItemInput>) -> AppResult<Json<Value>> {
    if !matches!(i.kind.as_str(), "quote" | "proud") {
        return Err(AppError::BadRequest("Die Art ist Zitat oder Stolz.".into()));
    }
    let text = clean_text(&i.text, 600, "Der Text")?;
    if text.is_empty() {
        return Err(AppError::BadRequest("Schreib etwas auf.".into()));
    }
    let source = clean_text(i.source.as_deref().unwrap_or(""), 80, "Die Quelle")?;
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM motivation_items WHERE user_id = ?").bind(u.id).fetch_one(&s.db).await?;
    if n >= 200 {
        return Err(AppError::BadRequest("Es sind schon 200 Einträge. Lösch erst einen.".into()));
    }
    let id: i64 = sqlx::query_scalar("INSERT INTO motivation_items (user_id, kind, text, source) VALUES (?, ?, ?, ?) RETURNING id")
        .bind(u.id)
        .bind(&i.kind)
        .bind(&text)
        .bind(&source)
        .fetch_one(&s.db)
        .await?;
    Ok(Json(json!({ "id": id, "kind": i.kind, "text": text, "source": source })))
}

pub async fn delete_item(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<Json<Value>> {
    let r = sqlx::query("DELETE FROM motivation_items WHERE id = ? AND user_id = ?").bind(id).bind(u.id).execute(&s.db).await?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound("Eintrag nicht gefunden.".into()));
    }
    Ok(Json(json!({ "ok": true })))
}
