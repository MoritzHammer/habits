//! Summen nachtragen: "X-mal zwischen A und B". Ergänzt die Einzeltage, ohne Tage zu erfinden.
//! Gezählt wird in Gesamtzahlen der Statistik und in Monats-/Jahreszielen, nicht in Serien und Heatmap.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    Extension, Json,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{
    auth::CurrentUser,
    error::{AppError, AppResult},
    habits,
    state::AppState,
};

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Backfill {
    pub id: i64,
    pub from_day: String,
    pub to_day: String,
    pub count: i64,
    pub note: String,
}

#[derive(Deserialize)]
pub struct Input {
    from: String,
    to: String,
    count: i64,
    #[serde(default)]
    note: String,
}

async fn list_for(s: &AppState, habit_id: i64) -> AppResult<Vec<Backfill>> {
    Ok(sqlx::query_as("SELECT id, from_day, to_day, count, note FROM habit_backfills WHERE habit_id = ? ORDER BY to_day DESC, id DESC").bind(habit_id).fetch_all(&s.db).await?)
}

pub async fn list(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<Json<Value>> {
    habits::get_habit(&s.db, u.id, id).await?;
    let items = list_for(&s, id).await?;
    let total: i64 = items.iter().map(|b| b.count).sum();
    Ok(Json(json!({ "items": items, "total": total })))
}

pub async fn create(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>, Json(i): Json<Input>) -> AppResult<(StatusCode, Json<Value>)> {
    habits::get_habit(&s.db, u.id, id).await?;
    let from = habits::parse_day(&i.from)?;
    let to = habits::parse_day(&i.to)?;
    if to < from {
        return Err(AppError::BadRequest("Das Ende liegt vor dem Anfang.".into()));
    }
    if to > habits::today() {
        return Err(AppError::BadRequest("Nur vergangene Zeiträume können nachgetragen werden.".into()));
    }
    if from < habits::today() - chrono::Duration::days(365 * 10) {
        return Err(AppError::BadRequest("Der Zeitraum liegt zu weit zurück.".into()));
    }
    let days = (to - from).num_days() + 1;
    if i.count < 1 || i.count > days {
        return Err(AppError::BadRequest(format!("Die Anzahl muss zwischen 1 und {days} liegen (höchstens einmal pro Tag).")));
    }
    let note: String = i.note.trim().chars().take(200).collect();
    let existing: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM habit_backfills WHERE habit_id = ?").bind(id).fetch_one(&s.db).await?;
    if existing >= 500 {
        return Err(AppError::BadRequest("Es sind höchstens 500 Nachträge pro Habit möglich.".into()));
    }
    sqlx::query("INSERT INTO habit_backfills (habit_id, from_day, to_day, count, note) VALUES (?, ?, ?, ?, ?)")
        .bind(id)
        .bind(habits::fmt(from))
        .bind(habits::fmt(to))
        .bind(i.count)
        .bind(note)
        .execute(&s.db)
        .await?;
    let items = list_for(&s, id).await?;
    let total: i64 = items.iter().map(|b| b.count).sum();
    Ok((StatusCode::CREATED, Json(json!({ "items": items, "total": total }))))
}

pub async fn delete(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<StatusCode> {
    let r = sqlx::query("DELETE FROM habit_backfills WHERE id = ? AND habit_id IN (SELECT id FROM habits WHERE user_id = ?)").bind(id).bind(u.id).execute(&s.db).await?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound("Nachtrag nicht gefunden.".into()));
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Summen je Habit für die Statistik: (habit_id, to_day, count).
pub async fn all_for_user(db: &sqlx::SqlitePool, user_id: i64) -> AppResult<Vec<(i64, String, String, i64)>> {
    Ok(sqlx::query_as("SELECT b.habit_id, b.from_day, b.to_day, b.count FROM habit_backfills b JOIN habits h ON h.id = b.habit_id WHERE h.user_id = ?").bind(user_id).fetch_all(db).await?)
}
