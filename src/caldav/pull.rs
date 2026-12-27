//! Reading back what was ticked in Apple Erinnerungen, keeping the tasks of the next days in line, and the diagnosis.

use anyhow::{bail, Context};
use chrono::{Duration, NaiveDate};
use reqwest::Method;

use super::{auth, check_url, day_url, get_text, is_completed, reminder_for, resolve_target, sync_habit, wanted_map, Target};
use crate::state::AppState;

/// Alle fünf Minuten: Erinnerungen, die in Radicale (Apple Erinnerungen) abgehakt wurden, haken das Habit ab,
/// danach werden die Aufgaben der nächsten Tage abgeglichen (Erledigtes, Pausiertes und Verschobenes verschwindet).
pub fn spawn_pull_scheduler(state: AppState) {
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        loop {
            if let Err(e) = pull_all(&state).await {
                tracing::warn!("Erinnerungen aus Radicale lesen: {e:#}");
            }
            tokio::time::sleep(std::time::Duration::from_secs(300)).await;
        }
    });
}

pub(crate) async fn target_of(state: &AppState, uid: i64, username: &str) -> anyhow::Result<Option<Target>> {
    let row: (Option<String>, Option<String>, Option<String>) = sqlx::query_as("SELECT caldav_url, caldav_user, caldav_password FROM users WHERE id = ?").bind(uid).fetch_one(&state.db).await?;
    let pass = row.2.as_deref().map(crate::secrets::open_lossy);
    Ok(resolve_target(&state.config, username, row.0.as_deref(), row.1.as_deref(), pass.as_deref()))
}

async fn pull_all(state: &AppState) -> anyhow::Result<()> {
    let users: Vec<(i64, String)> = sqlx::query_as("SELECT id, username FROM users WHERE caldav_mode = 'todo'").fetch_all(&state.db).await?;
    let today = crate::habits::today();
    for (uid, username) in users {
        let Some(t) = target_of(state, uid, &username).await? else { continue };
        if let Err(e) = pull_user(state, uid, &t, today).await {
            tracing::debug!("Erinnerungen lesen: {e:#}");
        }
        if let Err(e) = reconcile_user(state, uid, &t, today).await {
            tracing::debug!("Erinnerungen abgleichen: {e:#}");
        }
    }
    Ok(())
}

/// Reads the tasks of yesterday and today and ticks the habits that were completed.
pub(crate) async fn pull_user(state: &AppState, uid: i64, t: &Target, today: NaiveDate) -> anyhow::Result<()> {
    check_url(&t.url)?;
    crate::netguard::check_str(&state.allow, &t.url).await?;
    for h in crate::habits::list_habits(&state.db, uid, false).await? {
        if h.reminder_time.is_none() || h.remind_via == "app" {
            continue;
        }
        for day in [today - Duration::days(1), today] {
            let any: Option<(String,)> = sqlx::query_as("SELECT status FROM checks WHERE habit_id = ? AND day = ?").bind(h.id).bind(crate::habits::fmt(day)).fetch_optional(&state.db).await?;
            if any.is_some() {
                continue;
            }
            match get_text(state, t, &day_url(t, &h.uid, day)).await {
                Ok(Some(text)) if is_completed(&text) => {
                    crate::habits::apply_check(&state.db, &h, day, crate::habits::CheckChange { done: true, ..Default::default() }).await.map_err(|e| anyhow::anyhow!("{e}"))?;
                }
                Ok(_) => {}
                Err(e) => tracing::debug!("Erinnerung lesen: {e:#}"),
            }
        }
    }
    Ok(())
}

/// Brings the tasks of the next days in line with the current state of all habits.
pub(crate) async fn reconcile_user(state: &AppState, uid: i64, t: &Target, today: NaiveDate) -> anyhow::Result<()> {
    let wanted = wanted_map(&state.db, uid, today).await.map_err(|e| anyhow::anyhow!("{e}"))?;
    for h in crate::habits::list_habits(&state.db, uid, false).await? {
        if h.reminder_time.is_none() {
            continue;
        }
        let rh = reminder_for(&h, true, wanted.get(&h.id).cloned().unwrap_or_default());
        let (status, error) = match sync_habit(state, t, &rh, today).await {
            Ok(()) if rh.reminder_time.is_none() => ("off", None),
            Ok(()) => ("ok", None),
            Err(e) => ("error", Some(format!("{e:#}"))),
        };
        sqlx::query("UPDATE habits SET sync_status = ?, sync_error = ? WHERE id = ?").bind(status).bind(error).bind(h.id).execute(&state.db).await?;
    }
    Ok(())
}

/// What the collection looks like from our side: reachable, what it accepts, how many resources it holds.
#[derive(Debug, serde::Serialize)]
pub struct Diag {
    pub reachable: bool,
    pub error: Option<String>,
    /// Some(true) if the collection accepts reminders (VTODO), None if Radicale did not say.
    pub accepts_todo: Option<bool>,
    pub accepts_event: Option<bool>,
    pub resources: usize,
}

pub async fn diagnose(state: &AppState, t: &Target) -> Diag {
    let mut d = Diag { reachable: false, error: None, accepts_todo: None, accepts_event: None, resources: 0 };
    let res: anyhow::Result<String> = async {
        check_url(&t.url)?;
        crate::netguard::check_str(&state.allow, &t.url).await?;
        let body = r#"<?xml version="1.0"?><D:propfind xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav"><D:prop><D:resourcetype/><C:supported-calendar-component-set/></D:prop></D:propfind>"#;
        let r = auth(state.http.request(Method::from_bytes(b"PROPFIND")?, &t.url), t)
            .header("Depth", "1")
            .header("Content-Type", "application/xml; charset=utf-8")
            .body(body)
            .send()
            .await
            .map_err(|e| crate::netguard::net_err("Radicale nicht erreichbar", e))?;
        match r.status().as_u16() {
            200..=299 => Ok(r.text().await.context("Antwort nicht lesbar")?),
            401 | 403 => bail!("Zugangsdaten abgelehnt"),
            404 => bail!("Kalender nicht gefunden, Pfad prüfen"),
            s => bail!("Radicale antwortete mit {s}"),
        }
    }
    .await;
    match res {
        Ok(xml) => {
            d.reachable = true;
            let (todo, event) = (xml.contains("name=\"VTODO\""), xml.contains("name=\"VEVENT\""));
            if todo || event {
                d.accepts_todo = Some(todo);
                d.accepts_event = Some(event);
            }
            d.resources = xml.matches(".ics<").count();
        }
        Err(e) => d.error = Some(format!("{e:#}")),
    }
    d
}

