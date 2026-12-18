//! Messwerte für Überziele (z. B. Gewicht) sowie Monats- und Jahresziele.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    Extension, Json,
};
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{
    auth::CurrentUser,
    error::{AppError, AppResult},
    habits,
    state::AppState,
};

#[derive(Deserialize)]
pub struct ValueInput {
    day: Option<String>,
    value: f64,
}

async fn owns_goal(s: &AppState, user: i64, id: i64) -> AppResult<()> {
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM goals WHERE id = ? AND user_id = ?").bind(id).bind(user).fetch_one(&s.db).await?;
    if n == 0 {
        return Err(AppError::NotFound("Ziel nicht gefunden.".into()));
    }
    Ok(())
}

/// Trägt einen Messwert ein (ein Wert pro Tag, ein zweiter überschreibt den ersten).
pub async fn add_value(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>, Json(i): Json<ValueInput>) -> AppResult<StatusCode> {
    owns_goal(&s, u.id, id).await?;
    if !i.value.is_finite() || i.value.abs() > 1e9 {
        return Err(AppError::BadRequest("Ungültiger Wert.".into()));
    }
    let day = match i.day.as_deref().filter(|d| !d.is_empty()) {
        Some(d) => habits::parse_day(d)?,
        None => habits::today(),
    };
    if day > habits::today() {
        return Err(AppError::BadRequest("Messwerte in der Zukunft gibt es nicht.".into()));
    }
    sqlx::query("INSERT INTO goal_values (goal_id, day, value) VALUES (?, ?, ?) ON CONFLICT(goal_id, day) DO UPDATE SET value = excluded.value")
        .bind(id)
        .bind(habits::fmt(day))
        .bind(i.value)
        .execute(&s.db)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn delete_value(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path((id, day)): Path<(i64, String)>) -> AppResult<StatusCode> {
    owns_goal(&s, u.id, id).await?;
    sqlx::query("DELETE FROM goal_values WHERE goal_id = ? AND day = ?").bind(id).bind(&day).execute(&s.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

// ------------------------------------------------------- Monats- und Jahresziele

#[derive(Deserialize)]
pub struct PeriodInput {
    period: String,
    target: i64,
    habit_id: Option<i64>,
    /// "2026-12" oder "2026"; leer heißt: jeder Monat bzw. jedes Jahr.
    period_key: Option<String>,
    #[serde(default)]
    title: String,
}

#[derive(Serialize)]
pub struct PeriodOut {
    id: i64,
    period: String,
    period_key: Option<String>,
    habit_id: Option<i64>,
    habit_title: Option<String>,
    title: String,
    target: i64,
    count: i64,
    remaining: i64,
    /// So viele Erledigungen wären nach Zeitplan jetzt erreicht.
    expected: f64,
    on_track: bool,
    days_left: i64,
    from: String,
    to: String,
}

fn bounds(period: &str, now: NaiveDate) -> (NaiveDate, NaiveDate) {
    if period == "year" {
        let from = NaiveDate::from_ymd_opt(now.year(), 1, 1).unwrap_or(now);
        (from, NaiveDate::from_ymd_opt(now.year(), 12, 31).unwrap_or(now))
    } else {
        habits::month_bounds(now)
    }
}

fn key_now(period: &str, now: NaiveDate) -> String {
    if period == "year" {
        format!("{}", now.year())
    } else {
        format!("{}-{:02}", now.year(), now.month())
    }
}

pub async fn list_period(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Vec<PeriodOut>>> {
    Ok(Json(period_progress(&s, u.id, habits::today()).await?))
}

pub async fn period_progress(s: &AppState, user: i64, now: NaiveDate) -> AppResult<Vec<PeriodOut>> {
    let rows = sqlx::query_as::<_, (i64, String, Option<String>, Option<i64>, Option<String>, i64, String)>(
        "SELECT p.id, p.period, p.period_key, p.habit_id, h.title, p.target, p.title
         FROM period_goals p LEFT JOIN habits h ON h.id = p.habit_id
         WHERE p.user_id = ? ORDER BY p.period DESC, p.id",
    )
    .bind(user)
    .fetch_all(&s.db)
    .await?;
    let mut out = Vec::new();
    for (id, period, key, habit_id, habit_title, target, title) in rows {
        // Einmalige Ziele zeigen wir nur im passenden Zeitraum.
        if let Some(k) = &key {
            if *k != key_now(&period, now) {
                continue;
            }
        }
        let (from, to) = bounds(&period, now);
        let count: i64 = match habit_id {
            Some(hid) => sqlx::query_scalar("SELECT COUNT(*) FROM checks WHERE habit_id = ? AND status = 'done' AND day >= ? AND day <= ?")
                .bind(hid)
                .bind(habits::fmt(from))
                .bind(habits::fmt(to))
                .fetch_one(&s.db)
                .await?,
            None => sqlx::query_scalar(
                "SELECT COUNT(*) FROM checks c JOIN habits h ON h.id = c.habit_id
                 WHERE h.user_id = ? AND c.status = 'done' AND c.day >= ? AND c.day <= ?",
            )
            .bind(user)
            .bind(habits::fmt(from))
            .bind(habits::fmt(to))
            .fetch_one(&s.db)
            .await?,
        };
        // Nachgetragene Summen zählen, wenn ihr Zeitraum ganz in diesem Monat oder Jahr liegt.
        let extra: i64 = match habit_id {
            Some(hid) => sqlx::query_scalar("SELECT COALESCE(SUM(count), 0) FROM habit_backfills WHERE habit_id = ? AND from_day >= ? AND to_day <= ?")
                .bind(hid)
                .bind(habits::fmt(from))
                .bind(habits::fmt(to))
                .fetch_one(&s.db)
                .await?,
            None => sqlx::query_scalar("SELECT COALESCE(SUM(b.count), 0) FROM habit_backfills b JOIN habits h ON h.id = b.habit_id WHERE h.user_id = ? AND b.from_day >= ? AND b.to_day <= ?")
                .bind(user)
                .bind(habits::fmt(from))
                .bind(habits::fmt(to))
                .fetch_one(&s.db)
                .await?,
        };
        let count = count + extra;
        let total = (to - from).num_days() + 1;
        let elapsed = ((now - from).num_days() + 1).clamp(0, total);
        let expected = target as f64 * elapsed as f64 / total as f64;
        out.push(PeriodOut {
            id,
            period,
            period_key: key,
            habit_id,
            habit_title,
            title,
            target,
            count,
            remaining: (target - count).max(0),
            expected,
            on_track: count as f64 + 0.5 >= expected,
            days_left: (to - now).num_days().max(0),
            from: habits::fmt(from),
            to: habits::fmt(to),
        });
    }
    Ok(out)
}

pub async fn create_period(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<PeriodInput>) -> AppResult<(StatusCode, Json<Value>)> {
    if i.period != "month" && i.period != "year" {
        return Err(AppError::BadRequest("Zeitraum muss Monat oder Jahr sein.".into()));
    }
    if !(1..=10000).contains(&i.target) {
        return Err(AppError::BadRequest("Das Ziel muss zwischen 1 und 10000 liegen.".into()));
    }
    let max = if i.period == "year" { 366 } else { 31 };
    if i.habit_id.is_some() && i.target > max {
        let unit = if i.period == "year" { "Jahr" } else { "Monat" };
        return Err(AppError::BadRequest(format!("Mehr als {max} Erledigungen pro Habit und {unit} sind nicht möglich.")));
    }
    let title = i.title.trim().to_string();
    if title.chars().count() > 60 {
        return Err(AppError::BadRequest("Der Titel ist zu lang.".into()));
    }
    if let Some(hid) = i.habit_id {
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM habits WHERE id = ? AND user_id = ?").bind(hid).bind(u.id).fetch_one(&s.db).await?;
        if n == 0 {
            return Err(AppError::NotFound("Habit nicht gefunden.".into()));
        }
    }
    let key = i.period_key.as_deref().map(str::trim).filter(|k| !k.is_empty());
    if let Some(k) = key {
        let ok = if i.period == "year" { k.len() == 4 && k.chars().all(|c| c.is_ascii_digit()) } else { k.len() == 7 && k.as_bytes()[4] == b'-' && NaiveDate::parse_from_str(&format!("{k}-01"), "%Y-%m-%d").is_ok() };
        if !ok {
            return Err(AppError::BadRequest("Ungültiger Zeitraum.".into()));
        }
    }
    let id: i64 = sqlx::query_scalar("INSERT INTO period_goals (user_id, habit_id, period, period_key, target, title) VALUES (?, ?, ?, ?, ?, ?) RETURNING id")
        .bind(u.id)
        .bind(i.habit_id)
        .bind(&i.period)
        .bind(key)
        .bind(i.target)
        .bind(title)
        .fetch_one(&s.db)
        .await?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id }))))
}

pub async fn delete_period(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<StatusCode> {
    sqlx::query("DELETE FROM period_goals WHERE id = ? AND user_id = ?").bind(id).bind(u.id).execute(&s.db).await?;
    Ok(StatusCode::NO_CONTENT)
}
