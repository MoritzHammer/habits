//! Tagesroutine: Zeitfenster pro Habit und Tagestyp (siehe `daytypes`) und die Nachfass-Erinnerung, wenn ein Habit nach Beginn seines Fensters offen bleibt.

use axum::{extract::State, Extension, Json};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{
    auth::CurrentUser,
    daytypes::DayInfo,
    error::{AppError, AppResult},
    habits::Habit,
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
        !self.windows.is_empty()
    }

    /// Zeitfenster für diesen Tag. Es gibt keinen Rückgriff auf ein anderes Fenster:
    /// Wer nur Arbeitstag einträgt, hat das Habit nur an Arbeitstagen. Urlaub hat nie ein Fenster.
    pub fn slot_for(&self, info: &DayInfo) -> Option<Slot> {
        let id = info.id?;
        self.windows.iter().find(|w| w.day_type_id == id).map(|w| Slot { from: w.from.clone(), to: w.to.clone() })
    }

    /// Ist das Habit an diesem Tag dran? Ohne Zeitfenster immer. Im Urlaub bleiben die Habits sichtbar (pausiert).
    /// "X pro Woche" ist flexibel: so ein Habit bleibt an jedem Tag sichtbar und abhakbar, auch wenn sein Zeitfenster nur für andere Tagestypen gilt.
    pub fn applies(&self, info: &DayInfo) -> bool {
        self.freq == "weekly"
            || !self.constrained() || info.id.is_none() || self.slot_for(info).is_some()
    }
}

/// Wochentage, an denen ein Habit wegen seiner Zeitfenster nie dran ist (Bit-Maske).
pub fn blocked_days(h: &Habit, map: &[i64; 7]) -> u8 {
    if !h.constrained() {
        return 0;
    }
    (0..7).filter(|wd| !h.windows.iter().any(|w| w.day_type_id == map[*wd])).fold(0u8, |acc, wd| acc | (1 << wd))
}

pub async fn get(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    let (nudge, jokers): (i64, i64) = sqlx::query_as("SELECT nudge_minutes, jokers_per_month FROM users WHERE id = ?").bind(u.id).fetch_one(&s.db).await?;
    Ok(Json(json!({ "nudge_minutes": nudge, "jokers": jokers })))
}

#[derive(Deserialize)]
pub struct Input {
    nudge_minutes: i64,
    /// Joker-Tage pro Habit und Monat, 0 = aus. Fehlt das Feld, bleibt es unverändert.
    jokers: Option<i64>,
}

pub async fn put(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<Input>) -> AppResult<Json<Value>> {
    if !(0..=480).contains(&i.nudge_minutes) {
        return Err(AppError::BadRequest("Die Nachfrage kommt nach 0 bis 480 Minuten.".into()));
    }
    if i.jokers.is_some_and(|j| !(0..=10).contains(&j)) {
        return Err(AppError::BadRequest("Joker: 0 bis 10 pro Monat.".into()));
    }
    sqlx::query("UPDATE users SET nudge_minutes = ?, jokers_per_month = COALESCE(?, jokers_per_month) WHERE id = ?").bind(i.nudge_minutes).bind(i.jokers).bind(u.id).execute(&s.db).await?;
    get(State(s), Extension(u)).await
}
