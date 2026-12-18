//! Pauses and vacation: days that neither break streaks nor lower the habit strength.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    Extension, Json,
};
use chrono::Duration;
use serde::{Deserialize, Serialize};

use crate::{
    auth::CurrentUser,
    error::{AppError, AppResult},
    habits,
    state::AppState,
};

#[derive(Serialize, sqlx::FromRow)]
pub struct Pause {
    id: i64,
    habit_id: Option<i64>,
    habit_title: Option<String>,
    start_date: String,
    end_date: String,
    note: String,
}

#[derive(Deserialize)]
pub struct PauseInput {
    habit_id: Option<i64>,
    start_date: String,
    end_date: String,
    #[serde(default)]
    note: String,
}

async fn list_for(s: &AppState, user_id: i64) -> AppResult<Vec<Pause>> {
    Ok(sqlx::query_as(
        "SELECT p.id, p.habit_id, h.title AS habit_title, p.start_date, p.end_date, p.note
         FROM pauses p LEFT JOIN habits h ON h.id = p.habit_id WHERE p.user_id = ? ORDER BY p.end_date DESC, p.id DESC",
    )
    .bind(user_id)
    .fetch_all(&s.db)
    .await?)
}

pub async fn list(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Vec<Pause>>> {
    Ok(Json(list_for(&s, u.id).await?))
}

pub async fn create(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<PauseInput>) -> AppResult<(StatusCode, Json<Vec<Pause>>)> {
    let start = habits::parse_day(&i.start_date)?;
    let end = habits::parse_day(&i.end_date)?;
    if end < start {
        return Err(AppError::BadRequest("Das Ende liegt vor dem Start.".into()));
    }
    if (end - start).num_days() > 365 {
        return Err(AppError::BadRequest("Eine Pause darf höchstens ein Jahr dauern.".into()));
    }
    if start < habits::today() - Duration::days(365) || start > habits::today() + Duration::days(730) {
        return Err(AppError::BadRequest("Der Start liegt zu weit weg.".into()));
    }
    if let Some(h) = i.habit_id {
        habits::get_habit(&s.db, u.id, h).await?;
    }
    let note: String = i.note.trim().chars().take(80).collect();
    sqlx::query("INSERT INTO pauses (user_id, habit_id, start_date, end_date, note) VALUES (?, ?, ?, ?, ?)")
        .bind(u.id)
        .bind(i.habit_id)
        .bind(habits::fmt(start))
        .bind(habits::fmt(end))
        .bind(note)
        .execute(&s.db)
        .await?;
    Ok((StatusCode::CREATED, Json(list_for(&s, u.id).await?)))
}

pub async fn delete(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<StatusCode> {
    sqlx::query("DELETE FROM pauses WHERE id = ? AND user_id = ?").bind(id).bind(u.id).execute(&s.db).await?;
    Ok(StatusCode::NO_CONTENT)
}
