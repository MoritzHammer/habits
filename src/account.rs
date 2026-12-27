//! Konto und alle Daten löschen (DSGVO). Die Anmeldung selbst liegt bei Authelia und bleibt bestehen:
//! Wer sich danach wieder öffnet, bekommt ein neues, leeres Konto.

use axum::{extract::State, http::StatusCode, Extension, Json};
use serde::Deserialize;

use crate::{
    api, auth::CurrentUser,
    caldav::{self, ReminderHabit},
    error::{AppError, AppResult},
    habits,
    state::AppState,
};

#[derive(Deserialize)]
pub struct Confirm {
    /// Muss dem eigenen Benutzernamen entsprechen, damit ein versehentlicher Aufruf nichts löscht.
    confirm: String,
}

pub async fn delete(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(c): Json<Confirm>) -> AppResult<StatusCode> {
    if c.confirm.trim() != u.username {
        return Err(AppError::BadRequest("Der Benutzername stimmt nicht.".into()));
    }
    // Zugang und Habit-Ids zum Aufräumen in Radicale merken, solange die Zeilen noch da sind.
    let target = api::target_for(&s, &u).await?;
    let habits: Vec<(String,)> = sqlx::query_as("SELECT uid FROM habits WHERE user_id = ?").bind(u.id).fetch_all(&s.db).await?;
    // Alle Tabellen mit user_id hängen per ON DELETE CASCADE am Konto: Habits, Einträge, Ziele, Tokens, Push, ntfy-Thema,
    // Kalender-Abos, Messwerte und so weiter. Gruppen: Das Habit der anderen bleibt, die Verwaltung geht ans älteste Mitglied.
    let res = sqlx::query("DELETE FROM users WHERE id = ?").bind(u.id).execute(&s.db).await?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound("Konto nicht gefunden.".into()));
    }
    s.user_cache.write().await.remove(&u.username);
    tracing::info!(user = %u.username, "Konto gelöscht");
    if let Some(t) = target {
        let state = s.clone();
        tokio::spawn(async move {
            for (uid,) in habits {
                let gone = ReminderHabit { uid, title: String::new(), reminder_time: None, reminder_days: 127, extra_times: vec![], lead_minutes: 0, archived: true, icon: String::new(), todo: false, wanted: vec![] };
                if let Err(e) = caldav::sync_habit(&state, &t, &gone, habits::today()).await {
                    tracing::warn!("Kalenderereignis konnte nicht gelöscht werden: {e:#}");
                    break;
                }
            }
        });
    }
    Ok(StatusCode::NO_CONTENT)
}
