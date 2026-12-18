//! Tagesroutine: Zeitfenster pro Habit, getrennt für Arbeitstage und freie Tage (Wochenende,
//! Urlaub), und die Nachfass-Erinnerung, wenn ein Habit nach Beginn seines Fensters offen bleibt.

use axum::{extract::State, Extension, Json};
use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::SqlitePool;

use crate::{
    auth::CurrentUser,
    error::{AppError, AppResult},
    habits::{self, Habit},
    state::AppState,
};

#[derive(Debug, Clone, Serialize)]
pub struct Slot {
    pub from: String,
    pub to: Option<String>,
}

impl Habit {
    /// Zeitfenster für diesen Tagestyp. Ist für freie Tage nichts eingetragen, gilt das vom Arbeitstag.
    pub fn slot(&self, free: bool) -> Option<Slot> {
        let work = self.work_from.clone().map(|from| Slot { from, to: self.work_to.clone() });
        if free {
            self.free_from.clone().map(|from| Slot { from, to: self.free_to.clone() }).or(work)
        } else {
            work
        }
    }
}

/// `work`, `free` (Wochenende), `holiday` (Feiertag aus einem Kalender-Abo) oder `vacation` (Pause für alle Habits oder Urlaub im Kalender).
pub async fn day_type(db: &SqlitePool, user_id: i64, date: NaiveDate) -> AppResult<&'static str> {
    let d = habits::fmt(date);
    let vacation: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM pauses WHERE user_id = ? AND habit_id IS NULL AND start_date <= ? AND end_date >= ?")
        .bind(user_id)
        .bind(&d)
        .bind(&d)
        .fetch_one(db)
        .await?;
    if vacation > 0 {
        return Ok("vacation");
    }
    match crate::calsub::kind_on(db, user_id, &d).await? {
        Some("vacation") => return Ok("vacation"),
        Some(_) => return Ok("holiday"),
        None => {}
    }
    let workdays: i64 = sqlx::query_scalar("SELECT workdays FROM users WHERE id = ?").bind(user_id).fetch_one(db).await?;
    Ok(if workdays & (1 << date.weekday().num_days_from_monday()) != 0 { "work" } else { "free" })
}

pub fn is_free(day_type: &str) -> bool {
    day_type != "work"
}

pub async fn get(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    let (workdays, nudge, jokers): (i64, i64, i64) = sqlx::query_as("SELECT workdays, nudge_minutes, jokers_per_month FROM users WHERE id = ?").bind(u.id).fetch_one(&s.db).await?;
    Ok(Json(json!({ "workdays": workdays, "nudge_minutes": nudge, "jokers": jokers })))
}

#[derive(Deserialize)]
pub struct Input {
    workdays: i64,
    nudge_minutes: i64,
    /// Joker-Tage pro Habit und Monat, 0 = aus. Fehlt das Feld, bleibt es unverändert.
    jokers: Option<i64>,
}

pub async fn put(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<Input>) -> AppResult<Json<Value>> {
    if !(0..=127).contains(&i.workdays) {
        return Err(AppError::BadRequest("Ungültige Arbeitstage.".into()));
    }
    if !(0..=480).contains(&i.nudge_minutes) {
        return Err(AppError::BadRequest("Die Nachfrage kommt nach 0 bis 480 Minuten.".into()));
    }
    if i.jokers.is_some_and(|j| !(0..=10).contains(&j)) {
        return Err(AppError::BadRequest("Joker: 0 bis 10 pro Monat.".into()));
    }
    sqlx::query("UPDATE users SET workdays = ?, nudge_minutes = ?, jokers_per_month = COALESCE(?, jokers_per_month) WHERE id = ?").bind(i.workdays).bind(i.nudge_minutes).bind(i.jokers).bind(u.id).execute(&s.db).await?;
    get(State(s), Extension(u)).await
}
