//! Einrichtung für neue Nutzer und Funktions-Tour: serverseitiger Fortschritt pro Nutzer.
//! Aufbau wie in der Bibliothek. Einrichtung: `erledigt` (Abschluss, `onboarding_done_at`),
//! `uebersprungen` ("Nicht mehr anzeigen", `onboarding_skipped = 1`) oder `offen`.
//! Das Später-Merken liegt nur im Browser.

use axum::{extract::State, Extension, Json};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{auth::CurrentUser, error::AppResult, state::AppState};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Progress {
    /// `offen`, `erledigt` oder `uebersprungen`.
    pub state: &'static str,
    /// Zeitpunkt des Abschlusses (UTC, ISO 8601), nur bei `erledigt`.
    pub done_at: Option<String>,
    pub tour_done: bool,
}

impl Progress {
    /// Wahr, sobald der Assistent nicht mehr von selbst angeboten wird.
    pub fn onboarding_done(&self) -> bool {
        self.state != "offen"
    }
}

/// Abschluss hat Vorrang vor Überspringen.
pub fn onboarding_state(completed: bool, skipped: bool) -> &'static str {
    if completed {
        "erledigt"
    } else if skipped {
        "uebersprungen"
    } else {
        "offen"
    }
}

/// Bei einem Fehler gilt nichts mehr als offen (kein ungewollter Assistent).
pub async fn progress(db: &sqlx::SqlitePool, user_id: i64) -> Progress {
    let row = sqlx::query_as::<_, (Option<String>, bool, bool)>("SELECT onboarding_done_at, onboarding_skipped, tour_done_at IS NOT NULL FROM users WHERE id = ?")
        .bind(user_id)
        .fetch_optional(db)
        .await
        .ok()
        .flatten();
    match row {
        Some((done_at, skipped, tour_done)) => Progress { state: onboarding_state(done_at.is_some(), skipped), done_at, tour_done },
        None => Progress { state: "erledigt", done_at: None, tour_done: true },
    }
}

#[derive(Debug, Deserialize)]
pub struct OnboardingInput {
    /// `true` = abgeschlossen, `false` = zurücksetzen (offen).
    #[serde(default)]
    pub onboarding_done: Option<bool>,
    #[serde(default)]
    pub tour_done: Option<bool>,
    /// `true` = "Nicht mehr anzeigen", `false` = wieder anbieten.
    #[serde(default)]
    pub skipped: Option<bool>,
}

pub fn json_for(p: &Progress) -> Value {
    json!({
        "onboarding_done": p.onboarding_done(),
        "onboarding_state": p.state,
        "onboarding_at": p.done_at,
        "tour_done": p.tour_done,
    })
}

/// `PUT /api/me/onboarding`: wirkt nur auf den angemeldeten Nutzer.
pub async fn put_onboarding(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(input): Json<OnboardingInput>) -> AppResult<Json<Value>> {
    set_progress(&s.db, u.id, &input).await?;
    Ok(Json(json_for(&progress(&s.db, u.id).await)))
}

pub async fn set_progress(db: &sqlx::SqlitePool, user_id: i64, input: &OnboardingInput) -> AppResult<()> {
    if let Some(done) = input.onboarding_done {
        sqlx::query("UPDATE users SET onboarding_done_at = CASE WHEN ? THEN strftime('%Y-%m-%dT%H:%M:%SZ', 'now') END, onboarding_skipped = 0 WHERE id = ?")
            .bind(done)
            .bind(user_id)
            .execute(db)
            .await?;
    }
    if let Some(skipped) = input.skipped {
        // Wieder anbieten gilt auch nach einem Abschluss, sonst bliebe der Schalter wirkungslos.
        sqlx::query("UPDATE users SET onboarding_skipped = ?1, onboarding_done_at = CASE WHEN ?1 THEN onboarding_done_at END WHERE id = ?2")
            .bind(skipped)
            .bind(user_id)
            .execute(db)
            .await?;
    }
    if let Some(done) = input.tour_done {
        sqlx::query("UPDATE users SET tour_done_at = CASE WHEN ? THEN strftime('%Y-%m-%dT%H:%M:%SZ', 'now') END WHERE id = ?")
            .bind(done)
            .bind(user_id)
            .execute(db)
            .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_prefers_completion_over_skip() {
        assert_eq!(onboarding_state(false, false), "offen");
        assert_eq!(onboarding_state(false, true), "uebersprungen");
        assert_eq!(onboarding_state(true, false), "erledigt");
        assert_eq!(onboarding_state(true, true), "erledigt");
    }
}
