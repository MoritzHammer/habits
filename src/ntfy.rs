//! ntfy als zusätzlicher Benachrichtigungsweg neben Web-Push. Der Server veröffentlicht auf ein
//! Thema pro Person. Der Knopf "Erledigt" ruft eine Adresse mit signiertem Einmal-Link auf, der nur
//! dieses eine Habit an diesem einen Tag abhaken kann. In der Nachricht steht kein Zugangsschlüssel.

use std::sync::OnceLock;

use axum::{
    extract::{Path, State},
    http::StatusCode,
    Extension, Json,
};
use chrono::Duration;
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::{
    auth::CurrentUser,
    error::{AppError, AppResult},
    habits,
    state::AppState,
};

fn secret(state: &AppState) -> anyhow::Result<&'static Vec<u8>> {
    static KEY: OnceLock<Vec<u8>> = OnceLock::new();
    if let Some(k) = KEY.get() {
        return Ok(k);
    }
    let path = state.config.data_dir.join("ntfy.key");
    let key = match std::fs::read_to_string(&path).ok().and_then(|t| hex::decode(t.trim()).ok()).filter(|k| k.len() >= 32) {
        Some(k) => k,
        None => {
            use std::io::Read;
            let mut buf = vec![0u8; 32];
            std::fs::File::open("/dev/urandom")?.read_exact(&mut buf)?;
            std::fs::write(&path, hex::encode(&buf))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
            }
            buf
        }
    };
    Ok(KEY.get_or_init(|| key))
}

/// HMAC-SHA256 (RFC 2104).
fn hmac(key: &[u8], msg: &[u8]) -> Vec<u8> {
    let mut k = if key.len() > 64 { Sha256::digest(key).to_vec() } else { key.to_vec() };
    k.resize(64, 0);
    let inner: Vec<u8> = k.iter().map(|b| b ^ 0x36).chain(msg.iter().copied()).collect();
    let inner = Sha256::digest(&inner);
    let outer: Vec<u8> = k.iter().map(|b| b ^ 0x5c).chain(inner.iter().copied()).collect();
    Sha256::digest(&outer).to_vec()
}

fn sign(state: &AppState, habit_id: i64, date: &str) -> anyhow::Result<String> {
    // Jede Nachricht bekommt einen eigenen Link (Zufallsteil), damit einer verbrauchte Links anderer Nachrichten nicht sperrt.
    use std::io::Read;
    let mut nonce = [0u8; 8];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut nonce)?;
    let payload = format!("{habit_id}.{date}.{}", hex::encode(nonce));
    let sig = hex::encode(hmac(secret(state)?, payload.as_bytes()));
    Ok(format!("{payload}.{sig}"))
}

fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Prüft die Signatur des Links und liefert Habit-Id, Tag und Signatur (zum Verbrauchen).
fn verify(state: &AppState, token: &str) -> Option<(i64, String, String)> {
    let mut parts = token.splitn(4, '.');
    let (id, date, nonce, sig) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    let expected = hex::encode(hmac(secret(state).ok()?, format!("{id}.{date}.{nonce}").as_bytes()));
    if !same(expected.as_bytes(), sig.as_bytes()) {
        return None;
    }
    Some((id.parse().ok()?, date.to_string(), sig.to_string()))
}

fn valid_topic(t: &str) -> bool {
    !t.is_empty() && t.len() <= 64 && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// Sendet die Nachricht an das ntfy-Thema der Person. `false`, wenn ntfy aus ist oder es nicht klappt.
pub async fn send(s: &AppState, user_id: i64, payload: &Value) -> bool {
    let Some(base) = s.config.ntfy_url.as_deref() else { return false };
    let Ok(Some(topic)) = sqlx::query_scalar::<_, Option<String>>("SELECT ntfy_topic FROM users WHERE id = ?").bind(user_id).fetch_one(&s.db).await else { return false };
    if !valid_topic(&topic) {
        return false;
    }
    let mut msg = json!({
        "topic": topic,
        "title": payload["title"].as_str().unwrap_or("Habits"),
        "message": payload["body"].as_str().filter(|b| !b.is_empty()).unwrap_or("Habits"),
        "tags": ["white_check_mark"],
    });
    if let Some(public) = s.config.public_url.as_deref() {
        msg["click"] = json!(public);
        let wants_done = payload["actions"].as_array().is_some_and(|a| a.iter().any(|x| x == "done"));
        if let (true, Some(id), Some(date)) = (wants_done, payload["habit_id"].as_i64(), payload["date"].as_str()) {
            if let Ok(token) = sign(s, id, date) {
                msg["actions"] = json!([{ "action": "http", "label": "Erledigt", "url": format!("{public}/api/ntfy/done/{token}"), "method": "POST", "clear": true }]);
            }
        }
    }
    let mut req = s.http.post(base).json(&msg);
    if let Some(t) = s.config.ntfy_token.as_deref() {
        req = req.bearer_auth(t);
    }
    match req.send().await {
        Ok(r) if r.status().is_success() => true,
        Ok(r) => {
            tracing::warn!("ntfy abgelehnt: {}", r.status());
            false
        }
        Err(e) => {
            tracing::warn!("ntfy nicht erreichbar: {e}");
            false
        }
    }
}

/// Ohne Anmeldung erreichbar: der Einmal-Link ist die Berechtigung. Gilt für heute und gestern.
pub async fn done(State(s): State<AppState>, parts: axum::http::request::Parts, Path(token): Path<String>) -> AppResult<StatusCode> {
    if !crate::ratelimit::hit(&s, crate::ratelimit::Class::NtfyDone, &parts) {
        return Err(AppError::BadRequest("Zu viele Anfragen.".into()));
    }
    let bad = || AppError::Forbidden("Der Link ist ungültig.".into());
    let (id, date, sig) = verify(&s, &token).ok_or_else(bad)?;
    let day = habits::parse_day(&date).map_err(|_| bad())?;
    if (habits::today() - day).num_days().abs() > 1 || day > habits::today() + Duration::days(1) {
        return Err(AppError::Forbidden("Der Link ist abgelaufen.".into()));
    }
    let owner: Option<i64> = sqlx::query_scalar("SELECT user_id FROM habits WHERE id = ?").bind(id).fetch_optional(&s.db).await?;
    let habit = habits::get_habit(&s.db, owner.ok_or_else(bad)?, id).await?;
    // Einmal-Link: Die Signatur wird atomar verbraucht, ein zweiter Aufruf scheitert. Alte Einträge fallen nach 3 Tagen weg
    // (der Link gilt höchstens 2 Tage).
    sqlx::query("DELETE FROM ntfy_used WHERE used_at < datetime('now', '-3 days')").execute(&s.db).await?;
    let fresh = sqlx::query("INSERT OR IGNORE INTO ntfy_used (sig) VALUES (?)").bind(&sig).execute(&s.db).await?.rows_affected();
    if fresh == 0 {
        return Err(AppError::Forbidden("Der Link wurde schon benutzt.".into()));
    }
    habits::set_check(&s.db, &habit, day, true).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn get(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    let topic: Option<String> = sqlx::query_scalar("SELECT ntfy_topic FROM users WHERE id = ?").bind(u.id).fetch_one(&s.db).await?;
    Ok(Json(json!({
        "configured": s.config.ntfy_url.is_some(),
        "server": s.config.ntfy_url,
        "topic": topic.unwrap_or_default(),
        "actions": s.config.public_url.is_some(),
    })))
}

#[derive(Deserialize)]
pub struct Input {
    topic: String,
}

pub async fn put(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<Input>) -> AppResult<Json<Value>> {
    let topic = i.topic.trim();
    if !topic.is_empty() && !valid_topic(topic) {
        return Err(AppError::BadRequest("Das Thema darf Buchstaben, Ziffern, - und _ enthalten (höchstens 64 Zeichen).".into()));
    }
    sqlx::query("UPDATE users SET ntfy_topic = ? WHERE id = ?").bind(Some(topic).filter(|t| !t.is_empty())).bind(u.id).execute(&s.db).await?;
    get(State(s), Extension(u)).await
}

pub async fn test(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    if s.config.ntfy_url.is_none() {
        return Err(AppError::BadRequest("ntfy ist auf dem Server nicht eingerichtet (NTFY_URL).".into()));
    }
    let ok = send(&s, u.id, &json!({ "title": "Habits", "body": "ntfy funktioniert." })).await;
    Ok(Json(json!({ "sent": ok })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_parts() -> axum::http::request::Parts {
        axum::http::Request::builder().body(()).unwrap().into_parts().0
    }

    #[test]
    fn hmac_matches_rfc_4231_case_2() {
        let mac = hmac(b"Jefe", b"what do ya want for nothing?");
        assert_eq!(hex::encode(mac), "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
    }

    #[tokio::test]
    async fn done_link_checks_one_habit_for_one_day_and_nothing_else() {
        let dir = std::env::temp_dir().join(format!("habits-ntfy-{}", ulid::Ulid::new()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = crate::open_db(&format!("sqlite://{}", dir.join("t.sqlite").display())).await.unwrap();
        let s = AppState::new(db.clone(), crate::config::Config::test());
        let uid: i64 = sqlx::query_scalar("INSERT INTO users (username) VALUES ('a') RETURNING id").fetch_one(&db).await.unwrap();
        let today = habits::fmt(habits::today());
        let mk = |t: &str| format!("INSERT INTO habits (user_id, uid, title, start_date) VALUES ({uid}, '{t}', 'x', '{today}') RETURNING id");
        let h1: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(mk("u1"))).fetch_one(&db).await.unwrap();
        let h2: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(mk("u2"))).fetch_one(&db).await.unwrap();
        let token = sign(&s, h1, &today).unwrap();
        assert_eq!(done(State(s.clone()), no_parts(), Path(token.clone())).await.unwrap(), StatusCode::NO_CONTENT);
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM checks WHERE habit_id = ? AND day = ?").bind(h1).bind(&today).fetch_one(&db).await.unwrap();
        assert_eq!(n, 1);
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM checks WHERE habit_id = ?").bind(h2).fetch_one(&db).await.unwrap();
        assert_eq!(n, 0);
        // Ein anderes Habit oder Datum lässt sich mit diesem Link nicht abhaken.
        let (id, date, nonce, sig) = { let mut p = token.splitn(4, '.'); (p.next().unwrap().to_string(), p.next().unwrap().to_string(), p.next().unwrap().to_string(), p.next().unwrap().to_string()) };
        assert!(verify(&s, &format!("{h2}.{date}.{nonce}.{sig}")).is_none());
        assert!(verify(&s, &format!("{id}.2020-01-01.{nonce}.{sig}")).is_none());
        assert!(verify(&s, &format!("{id}.{date}.0000000000000000.{sig}")).is_none());
        assert!(verify(&s, "1.2026-01-01.abc").is_none());
        // Einmal-Link: der zweite Aufruf scheitert, ein neuer Link für dasselbe Habit geht wieder.
        assert!(done(State(s.clone()), no_parts(), Path(token.clone())).await.is_err());
        assert_ne!(sign(&s, h1, &today).unwrap(), token);
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM checks WHERE habit_id = ?").bind(h1).fetch_one(&db).await.unwrap();
        assert_eq!(n, 1);
        // Zu alte Tage sind abgelaufen.
        let old = habits::fmt(habits::today() - Duration::days(5));
        assert!(done(State(s.clone()), no_parts(), Path(sign(&s, h1, &old).unwrap())).await.is_err());
        assert!(done(State(s), no_parts(), Path("müll".into())).await.is_err());
    }

    #[test]
    fn topics_are_restricted() {
        assert!(valid_topic("habits-a1b2_C3"));
        assert!(!valid_topic(""));
        assert!(!valid_topic("a b"));
        assert!(!valid_topic("../x"));
        assert!(!valid_topic(&"a".repeat(65)));
    }
}
