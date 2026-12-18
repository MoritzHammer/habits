//! Verknüpfung mit der Bibliothek (library): Die App fragt den lesenden Widget-Endpunkt der Bibliothek
//! (`GET <Adresse>/api/widget`, `Authorization: Bearer wgt_...`) und haken Habits ab, wenn heute gelesen wurde.
//! Die Bibliothek wird nur gelesen und nie verändert. Der Schlüssel liegt verschlüsselt in der Datenbank.

use anyhow::{bail, Context};
use axum::{extract::State, http::StatusCode, Extension, Json};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    auth::CurrentUser,
    error::{AppError, AppResult},
    habits::{self, CheckChange},
    state::AppState,
};

/// Was die App aus der Antwort der Bibliothek braucht.
#[derive(Debug, PartialEq)]
pub struct Reading {
    /// Seiten diesen Monat (Summe der Lesesitzungen). Fehlt in alten Versionen nie.
    pub month_pages: i64,
    /// Seiten heute, falls die Bibliothek sie selbst liefert (`seiten_heute`).
    pub today_pages: Option<i64>,
    pub book: Option<String>,
}

pub fn parse_reading(v: &Value) -> Option<Reading> {
    let month_pages = v.get("seiten_monat")?.as_i64()?.max(0);
    let today_pages = v.get("seiten_heute").and_then(Value::as_i64).map(|n| n.max(0));
    let book = v.pointer("/aktuell/titel").and_then(Value::as_str).map(|t| t.chars().take(80).collect());
    Some(Reading { month_pages, today_pages, book })
}

/// Neuer Stand der heute gelesenen Seiten aus dem Zuwachs seit dem letzten Abgleich.
/// `last` = (Tag, Seiten im Monat) des letzten Abgleichs, `pages_today` = bisheriger Tageswert.
pub fn next_pages_today(reading: &Reading, last: Option<(&str, i64)>, pages_today: i64, today: &str) -> i64 {
    if let Some(t) = reading.today_pages {
        return t;
    }
    let Some((last_day, last_month)) = last else { return 0 };
    // Neuer Monat: der Zähler beginnt bei null, alles zählt als neu.
    let delta = if reading.month_pages >= last_month { reading.month_pages - last_month } else { reading.month_pages };
    if last_day == today { pages_today + delta } else { delta }
}

fn endpoint(base: &str) -> anyhow::Result<String> {
    let u = url::Url::parse(base.trim()).context("Die Adresse ist ungültig")?;
    if !matches!(u.scheme(), "http" | "https") || u.host_str().is_none() {
        bail!("Die Adresse muss mit http oder https beginnen");
    }
    Ok(format!("{}/api/widget", u.as_str().trim_end_matches('/')))
}

async fn fetch(state: &AppState, base: &str, key: &str) -> anyhow::Result<Reading> {
    let res = state.http.get(endpoint(base)?).bearer_auth(key).header("Accept", "application/json").timeout(std::time::Duration::from_secs(15)).send().await.context("Bibliothek nicht erreichbar")?;
    match res.status().as_u16() {
        200..=299 => {}
        401 | 403 => bail!("Schlüssel abgelehnt"),
        404 => bail!("Dort läuft keine Bibliothek (Pfad /api/widget fehlt)"),
        s => bail!("Die Bibliothek antwortete mit {s}"),
    }
    let v: Value = res.json().await.context("Antwort der Bibliothek nicht lesbar")?;
    parse_reading(&v).context("Das ist keine Antwort der Bibliothek")
}

/// Gleicht eine Person ab und haken ihre Habits ab. Fehler landen im Feld `error` der Verknüpfung.
pub async fn sync_user(state: &AppState, user_id: i64) -> AppResult<()> {
    let row: Option<(String, String, Option<String>, Option<i64>, i64)> =
        sqlx::query_as("SELECT base_url, widget_key, last_day, last_month_pages, pages_today FROM library_links WHERE user_id = ?").bind(user_id).fetch_optional(&state.db).await?;
    let Some((base, key, last_day, last_month, pages_today)) = row else { return Ok(()) };
    let now = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    let today = habits::fmt(habits::today());
    match fetch(state, &base, &crate::secrets::open_lossy(&key)).await {
        Ok(r) => {
            let last = last_day.as_deref().zip(last_month);
            let pages = next_pages_today(&r, last, pages_today, &today);
            sqlx::query("UPDATE library_links SET synced_at = ?, error = NULL, pages_today = ?, last_day = ?, last_month_pages = ?, book = ? WHERE user_id = ?")
                .bind(now)
                .bind(pages)
                .bind(&today)
                .bind(r.month_pages)
                .bind(&r.book)
                .bind(user_id)
                .execute(&state.db)
                .await?;
            apply(&state.db, user_id, pages).await?;
        }
        Err(e) => {
            sqlx::query("UPDATE library_links SET synced_at = ?, error = ? WHERE user_id = ?").bind(now).bind(format!("{e:#}")).bind(user_id).execute(&state.db).await?;
        }
    }
    Ok(())
}

/// Hakt Habits ab: Ja/Nein ab `min_pages`, Zahl-Habits bekommen die gelesenen Seiten als Wert.
/// Es wird nie etwas zurückgenommen oder verkleinert, und Übersprungenes bleibt übersprungen.
pub(crate) async fn apply(db: &sqlx::SqlitePool, user_id: i64, pages: i64) -> AppResult<()> {
    if pages <= 0 {
        return Ok(());
    }
    let today = habits::today();
    let rows: Vec<(i64, i64)> = sqlx::query_as("SELECT h.id, l.min_pages FROM library_habits l JOIN habits h ON h.id = l.habit_id WHERE h.user_id = ? AND h.archived = 0").bind(user_id).fetch_all(db).await?;
    for (id, min) in rows {
        let habit = habits::get_habit(db, user_id, id).await?;
        let entry: Option<(String, Option<f64>)> = sqlx::query_as("SELECT status, value FROM checks WHERE habit_id = ? AND day = ?").bind(id).bind(habits::fmt(today)).fetch_optional(db).await?;
        if entry.as_ref().is_some_and(|e| e.0 == "skip") {
            continue;
        }
        if habit.kind == "count" {
            let v = pages as f64;
            if v > entry.and_then(|e| e.1).unwrap_or(0.0) {
                habits::apply_check(db, &habit, today, CheckChange { value: Some(v), ..Default::default() }).await?;
            }
        } else if pages >= min && !entry.is_some_and(|e| e.0 == "done") {
            habits::set_check(db, &habit, today, true).await?;
        }
    }
    Ok(())
}

/// Alle fünf Minuten gleicht ein Hintergrundlauf alle Verknüpfungen ab.
pub fn spawn_scheduler(state: AppState) {
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(45)).await;
        loop {
            match sqlx::query_scalar::<_, i64>("SELECT user_id FROM library_links").fetch_all(&state.db).await {
                Ok(ids) => {
                    for id in ids {
                        if let Err(e) = sync_user(&state, id).await {
                            tracing::warn!("Bibliothek-Abgleich: {e}");
                        }
                    }
                }
                Err(e) => tracing::warn!("Bibliothek-Abgleich: {e}"),
            }
            tokio::time::sleep(std::time::Duration::from_secs(300)).await;
        }
    });
}

// ------------------------------------------------------------------ API

async fn overview(state: &AppState, user_id: i64) -> AppResult<Value> {
    let row: Option<(String, Option<String>, Option<String>, i64, Option<String>)> =
        sqlx::query_as("SELECT base_url, synced_at, error, pages_today, book FROM library_links WHERE user_id = ?").bind(user_id).fetch_optional(&state.db).await?;
    let linked: Vec<(i64, i64)> = sqlx::query_as("SELECT l.habit_id, l.min_pages FROM library_habits l JOIN habits h ON h.id = l.habit_id WHERE h.user_id = ?").bind(user_id).fetch_all(&state.db).await?;
    let habits: Vec<Value> = linked.into_iter().map(|(id, min)| json!({ "habit_id": id, "min_pages": min })).collect();
    Ok(match row {
        None => json!({ "linked": false, "habits": habits }),
        Some((base, synced, error, pages, book)) => json!({ "linked": true, "base_url": base, "synced_at": synced, "error": error, "pages_today": pages, "book": book, "habits": habits }),
    })
}

pub async fn get(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    Ok(Json(overview(&s, u.id).await?))
}

#[derive(Deserialize)]
pub struct LinkInput {
    base_url: String,
    /// Leer lassen behält den gespeicherten Schlüssel.
    #[serde(default)]
    widget_key: String,
}

pub async fn put(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<LinkInput>) -> AppResult<Json<Value>> {
    let base = i.base_url.trim().trim_end_matches('/').to_string();
    endpoint(&base).map_err(|e| AppError::BadRequest(e.to_string()))?;
    if base.len() > 300 || i.widget_key.len() > 200 {
        return Err(AppError::BadRequest("Adresse oder Schlüssel ist zu lang.".into()));
    }
    let key = i.widget_key.trim();
    let sealed = if key.is_empty() {
        sqlx::query_scalar::<_, String>("SELECT widget_key FROM library_links WHERE user_id = ?").bind(u.id).fetch_optional(&s.db).await?
            .ok_or_else(|| AppError::BadRequest("Bitte den Widget-Schlüssel der Bibliothek eintragen.".into()))?
    } else {
        crate::secrets::seal(key)?
    };
    sqlx::query("INSERT INTO library_links (user_id, base_url, widget_key) VALUES (?, ?, ?) ON CONFLICT(user_id) DO UPDATE SET base_url = excluded.base_url, widget_key = excluded.widget_key, error = NULL")
        .bind(u.id)
        .bind(&base)
        .bind(sealed)
        .execute(&s.db)
        .await?;
    sync_user(&s, u.id).await?;
    Ok(Json(overview(&s, u.id).await?))
}

pub async fn sync(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    sync_user(&s, u.id).await?;
    Ok(Json(overview(&s, u.id).await?))
}

pub async fn delete(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<StatusCode> {
    sqlx::query("DELETE FROM library_habits WHERE habit_id IN (SELECT id FROM habits WHERE user_id = ?)").bind(u.id).execute(&s.db).await?;
    sqlx::query("DELETE FROM library_links WHERE user_id = ?").bind(u.id).execute(&s.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct HabitInput {
    habit_id: i64,
    enabled: bool,
    #[serde(default = "one")]
    min_pages: i64,
}

fn one() -> i64 {
    1
}

pub async fn put_habit(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<HabitInput>) -> AppResult<Json<Value>> {
    habits::get_habit(&s.db, u.id, i.habit_id).await?;
    if !(1..=1000).contains(&i.min_pages) {
        return Err(AppError::BadRequest("Mindestens 1 bis 1000 Seiten.".into()));
    }
    if i.enabled {
        sqlx::query("INSERT INTO library_habits (habit_id, min_pages) VALUES (?, ?) ON CONFLICT(habit_id) DO UPDATE SET min_pages = excluded.min_pages").bind(i.habit_id).bind(i.min_pages).execute(&s.db).await?;
    } else {
        sqlx::query("DELETE FROM library_habits WHERE habit_id = ?").bind(i.habit_id).execute(&s.db).await?;
    }
    Ok(Json(overview(&s, u.id).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(month: i64, today: Option<i64>) -> Reading {
        Reading { month_pages: month, today_pages: today, book: None }
    }

    #[test]
    fn parses_widget_json() {
        let v = json!({ "aktuell": { "titel": "Dune", "seite": 10 }, "seiten_monat": 120, "bestand": 5 });
        assert_eq!(parse_reading(&v), Some(Reading { month_pages: 120, today_pages: None, book: Some("Dune".into()) }));
        assert!(parse_reading(&json!({ "foo": 1 })).is_none());
        assert_eq!(parse_reading(&json!({ "seiten_monat": 5, "seiten_heute": 3 })).unwrap().today_pages, Some(3));
    }

    #[test]
    fn today_pages_come_from_month_growth() {
        // Erster Abgleich: Grundstand, nichts gilt als heute gelesen.
        assert_eq!(next_pages_today(&r(100, None), None, 0, "2026-12-18"), 0);
        // Am selben Tag wächst der Zähler mit dem Monatswert.
        assert_eq!(next_pages_today(&r(112, None), Some(("2026-12-18", 100)), 0, "2026-12-18"), 12);
        assert_eq!(next_pages_today(&r(120, None), Some(("2026-12-18", 112)), 12, "2026-12-18"), 20);
        // Neuer Tag: nur der Zuwachs seit dem letzten Abgleich.
        assert_eq!(next_pages_today(&r(125, None), Some(("2026-12-18", 120)), 20, "2026-12-19"), 5);
        // Monatswechsel: Zähler fängt bei null an.
        assert_eq!(next_pages_today(&r(7, None), Some(("2026-12-31", 400)), 30, "2027-01-01"), 7);
        // Eine Bibliothek, die seiten_heute liefert, hat Vorrang.
        assert_eq!(next_pages_today(&r(500, Some(9)), Some(("2026-12-18", 400)), 0, "2026-12-18"), 9);
    }

    #[test]
    fn endpoint_needs_http_url() {
        assert_eq!(endpoint("https://lib.example.org/").unwrap(), "https://lib.example.org/api/widget");
        assert!(endpoint("ftp://x").is_err());
        assert!(endpoint("nonsense").is_err());
    }
}
