use axum::{
    extract::{Path, State},
    http::StatusCode,
    Extension, Json,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    auth::CurrentUser,
    caldav::{self, ReminderHabit},
    error::{AppError, AppResult},
    habits::{self, Habit, HabitInput},
    state::AppState,
};

use super::*;

// ------------------------------------------------------------ Habits

pub(super) async fn list_habits(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Vec<Habit>>> {
    Ok(Json(habits::list_habits(&s.db, u.id, true).await?))
}

pub(super) async fn create_habit(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(mut input): Json<HabitInput>) -> AppResult<(StatusCode, Json<Habit>)> {
    input.validate()?;
    habits::check_refs(&s.db, u.id, input.category_id, input.goal_id).await?;
    habits::check_chain(&s.db, u.id, None, input.after_id).await?;
    let id = habits::insert_habit(&s.db, u.id, &input, &habits::fmt(habits::today())).await?;
    spawn_sync(&s, &u, vec![id]);
    Ok((StatusCode::CREATED, Json(habits::get_habit(&s.db, u.id, id).await?)))
}

pub(super) async fn update_habit(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>, Json(mut input): Json<HabitInput>) -> AppResult<Json<Habit>> {
    habits::get_habit(&s.db, u.id, id).await?;
    input.validate()?;
    habits::check_refs(&s.db, u.id, input.category_id, input.goal_id).await?;
    habits::check_chain(&s.db, u.id, Some(id), input.after_id).await?;
    let steps_json = serde_json::to_string(&input.steps).unwrap_or_else(|_| "[]".into());
    sqlx::query(
        "UPDATE habits SET title = ?, icon = ?, color = ?, category_id = ?, goal_id = ?, freq = ?, per_week = ?,
            weekdays = ?, reminder_time = ?, reminder_days = ?, archived = ?, kind = ?, target = ?, unit = ?, reminder_extra = ?, reminder_lead = ?, remind_via = ?, after_id = ?, nudge = ?, mode = ?, minimal = ?, minimal_target = ?, priority = ?, interval_days = ?, end_date = ?, steps = ?, sync_status = 'pending', sync_error = NULL
         WHERE id = ? AND user_id = ?",
    )
    .bind(&input.title)
    .bind(&input.icon)
    .bind(&input.color)
    .bind(input.category_id)
    .bind(input.goal_id)
    .bind(&input.freq)
    .bind(input.per_week)
    .bind(input.weekdays)
    .bind(&input.reminder_time)
    .bind(input.reminder_days)
    .bind(input.archived)
    .bind(&input.kind)
    .bind(input.target)
    .bind(&input.unit)
    .bind(&input.reminder_extra)
    .bind(input.reminder_lead)
    .bind(&input.remind_via)
    .bind(input.after_id)
    .bind(input.nudge)
    .bind(&input.mode)
    .bind(&input.minimal)
    .bind(input.minimal_target)
    .bind(&input.priority)
    .bind(input.interval_days)
    .bind(&input.end_date)
    .bind(&steps_json)
    .bind(id)
    .bind(u.id)
    .execute(&s.db)
    .await?;
    habits::save_windows(&s.db, u.id, id, &input.windows).await?;
    spawn_sync(&s, &u, vec![id]);
    Ok(Json(habits::get_habit(&s.db, u.id, id).await?))
}

/// Entfernt das Kalenderereignis eines gelöschten Habits im Hintergrund.
pub(crate) fn remove_calendar_event(s: &AppState, u: &CurrentUser, uid: String, title: String) {
    let reminder = ReminderHabit { uid, title, reminder_time: None, reminder_days: 127, extra_times: vec![], lead_minutes: 0, archived: true, icon: String::new(), todo: false, wanted: vec![] };
    let (state, user) = (s.clone(), u.clone());
    tokio::spawn(async move {
        if let Ok(Some(t)) = target_for(&state, &user).await {
            if let Err(e) = caldav::sync_habit(&state, &t, &reminder, habits::today()).await {
                tracing::warn!("Kalenderereignis konnte nicht gelöscht werden: {e:#}");
            }
        }
    });
}

pub(super) async fn delete_habit(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<StatusCode> {
    let h = habits::get_habit(&s.db, u.id, id).await?;
    sqlx::query("DELETE FROM habits WHERE id = ? AND user_id = ?").bind(id).bind(u.id).execute(&s.db).await?;
    remove_calendar_event(&s, &u, h.uid, h.title);
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub(super) struct Order {
    ids: Vec<i64>,
}

pub(super) async fn order_habits(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(o): Json<Order>) -> AppResult<StatusCode> {
    let mut tx = crate::state::begin_write(&s.db).await?;
    for (i, id) in o.ids.iter().enumerate() {
        sqlx::query("UPDATE habits SET sort = ? WHERE id = ? AND user_id = ?").bind(i as i64 + 1).bind(id).bind(u.id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub(super) struct BulkInput {
    ids: Vec<i64>,
    action: String,
    target_id: Option<i64>,
}

pub(super) async fn bulk_habits(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(b): Json<BulkInput>) -> AppResult<Json<Value>> {
    if b.ids.is_empty() || b.ids.len() > 200 {
        return Err(AppError::BadRequest("Bitte 1 bis 200 Habits auswählen.".into()));
    }
    match b.action.as_str() {
        "category" => habits::check_refs(&s.db, u.id, b.target_id, None).await?,
        "goal" => habits::check_refs(&s.db, u.id, None, b.target_id).await?,
        "archive" | "unarchive" => {}
        _ => return Err(AppError::BadRequest("Unbekannte Aktion.".into())),
    }
    let mut tx = crate::state::begin_write(&s.db).await?;
    let mut updated = 0u64;
    for id in &b.ids {
        let res = match b.action.as_str() {
            "archive" => sqlx::query("UPDATE habits SET archived = 1 WHERE id = ? AND user_id = ?").bind(id).bind(u.id).execute(&mut *tx).await?,
            "unarchive" => sqlx::query("UPDATE habits SET archived = 0 WHERE id = ? AND user_id = ?").bind(id).bind(u.id).execute(&mut *tx).await?,
            "category" => sqlx::query("UPDATE habits SET category_id = ? WHERE id = ? AND user_id = ?").bind(b.target_id).bind(id).bind(u.id).execute(&mut *tx).await?,
            "goal" => sqlx::query("UPDATE habits SET goal_id = ? WHERE id = ? AND user_id = ?").bind(b.target_id).bind(id).bind(u.id).execute(&mut *tx).await?,
            _ => unreachable!(),
        };
        updated += res.rows_affected();
    }
    tx.commit().await?;
    Ok(Json(json!({ "updated": updated })))
}

#[derive(Deserialize)]
pub(super) struct CheckBody {
    date: Option<String>,
    #[serde(default)]
    done: bool,
    #[serde(default)]
    skip: bool,
    value: Option<f64>,
    note: Option<String>,
    #[serde(default)]
    minimal: bool,
    /// 1 bis 5, 0 löscht, fehlt: bleibt.
    effort: Option<i64>,
    steps_done: Option<Vec<bool>>,
}

pub(super) async fn check_habit(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>, Json(b): Json<CheckBody>) -> AppResult<Json<habits::Today>> {
    let date = habits::checked_day(b.date.as_deref())?;
    let habit = habits::get_habit(&s.db, u.id, id).await?;
    habits::apply_check(&s.db, &habit, date, habits::CheckChange { done: b.done, skip: b.skip, value: b.value, note: b.note, minimal: b.minimal, effort: b.effort, steps_done: b.steps_done }).await?;
    invalidate_stats(&s, u.id).await;
    Ok(Json(habits::today_view(&s.db, u.id, date).await?))
}

/// Marks everything that is still open on that day as done.
pub(super) async fn check_all(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(b): Json<DateQuery>) -> AppResult<Json<habits::Today>> {
    let date = habits::checked_day(b.date.as_deref())?;
    let view = habits::today_view(&s.db, u.id, date).await?;
    for item in view.items.iter().filter(|i| i.open && i.proof.is_none()) {
        habits::set_check(&s.db, &item.habit, date, true).await?;
    }
    invalidate_stats(&s, u.id).await;
    Ok(Json(habits::today_view(&s.db, u.id, date).await?))
}

