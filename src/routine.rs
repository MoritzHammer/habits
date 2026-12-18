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
    /// Gibt es überhaupt Zeitfenster? Dann ist das Habit nur an Tagestypen dran, für die eines eingetragen ist.
    pub fn constrained(&self) -> bool {
        self.work_from.is_some() || self.home_from.is_some() || self.free_from.is_some()
    }

    /// Zeitfenster für diesen Tagestyp: `work` (Büro), `home` (Homeoffice), sonst frei (Wochenende, Feiertag, Urlaub).
    /// Es gibt keinen Rückgriff auf ein anderes Fenster: Wer nur Arbeitstag einträgt, hat das Habit nur im Büro.
    pub fn slot_for(&self, day_type: &str) -> Option<Slot> {
        let (from, to) = match day_type {
            "work" => (&self.work_from, &self.work_to),
            "home" => (&self.home_from, &self.home_to),
            _ => (&self.free_from, &self.free_to),
        };
        from.clone().map(|from| Slot { from, to: to.clone() })
    }

    /// Ist das Habit an diesem Tagestyp dran? Ohne Zeitfenster immer.
    pub fn applies(&self, day_type: &str) -> bool {
        !self.constrained() || self.slot_for(day_type).is_some()
    }
}

/// Arbeitstage und Homeoffice-Tage des Nutzers als Wochentag-Masken (Mo = 1).
#[derive(Debug, Clone, Copy)]
pub struct Masks {
    pub workdays: i64,
    pub home: i64,
}

pub async fn user_masks(db: &SqlitePool, user_id: i64) -> AppResult<Masks> {
    let (workdays, home): (i64, i64) = sqlx::query_as("SELECT workdays, homeoffice_days FROM users WHERE id = ?").bind(user_id).fetch_one(db).await?;
    Ok(Masks { workdays, home })
}

/// Tagestyp eines Wochentags (0 = Montag) allein nach den Einstellungen, ohne Kalender, Feiertage und Urlaub.
pub fn weekday_type(m: Masks, weekday: u32) -> &'static str {
    let bit = 1 << weekday;
    if m.workdays & bit == 0 {
        "free"
    } else if m.home & bit != 0 {
        "home"
    } else {
        "work"
    }
}

/// Wochentage, an denen ein Habit wegen seiner Zeitfenster nie dran ist (Bit-Maske).
pub fn blocked_days(h: &Habit, m: Masks) -> u8 {
    if !h.constrained() {
        return 0;
    }
    (0..7).filter(|wd| !h.applies(weekday_type(m, *wd))).fold(0u8, |acc, wd| acc | (1 << wd))
}

/// `work` (Büro), `home` (Homeoffice), `free` (Wochenende), `holiday` (Feiertag aus einem Kalender-Abo) oder `vacation` (Pause für alle Habits oder Urlaub im Kalender).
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
    let cal = crate::calsub::kind_on(db, user_id, &d).await?;
    match cal {
        Some("vacation") => return Ok("vacation"),
        Some("holiday") => return Ok("holiday"),
        _ => {}
    }
    let base = weekday_type(user_masks(db, user_id).await?, date.weekday().num_days_from_monday());
    // Ein Homeoffice-Termin im Kalender macht aus einem Bürotag einen Homeoffice-Tag, nie aus einem freien Tag.
    Ok(if base == "work" && cal == Some("home") { "home" } else { base })
}

pub async fn get(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    let (workdays, nudge, jokers, home): (i64, i64, i64, i64) = sqlx::query_as("SELECT workdays, nudge_minutes, jokers_per_month, homeoffice_days FROM users WHERE id = ?").bind(u.id).fetch_one(&s.db).await?;
    Ok(Json(json!({ "workdays": workdays, "homeoffice_days": home & workdays, "nudge_minutes": nudge, "jokers": jokers })))
}

#[derive(Deserialize)]
pub struct Input {
    workdays: i64,
    nudge_minutes: i64,
    /// Joker-Tage pro Habit und Monat, 0 = aus. Fehlt das Feld, bleibt es unverändert.
    jokers: Option<i64>,
    /// Homeoffice-Tage (Wochentag-Maske). Fehlt das Feld, bleibt es unverändert.
    homeoffice_days: Option<i64>,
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
    if i.homeoffice_days.is_some_and(|d| !(0..=127).contains(&d)) {
        return Err(AppError::BadRequest("Ungültige Homeoffice-Tage.".into()));
    }
    let before = user_masks(&s.db, u.id).await?;
    sqlx::query("UPDATE users SET workdays = ?, nudge_minutes = ?, jokers_per_month = COALESCE(?, jokers_per_month), homeoffice_days = COALESCE(?, homeoffice_days) WHERE id = ?")
        .bind(i.workdays)
        .bind(i.nudge_minutes)
        .bind(i.jokers)
        .bind(i.homeoffice_days)
        .bind(u.id)
        .execute(&s.db)
        .await?;
    // Die Kalender-Erinnerungen hängen an den Tagestypen: bei geänderten Tagen neu senden.
    let after = user_masks(&s.db, u.id).await?;
    if (before.workdays, before.home) != (after.workdays, after.home) {
        let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM habits WHERE user_id = ? AND reminder_time IS NOT NULL").bind(u.id).fetch_all(&s.db).await?;
        crate::api::spawn_sync(&s, &u, ids);
    }
    get(State(s), Extension(u)).await
}
