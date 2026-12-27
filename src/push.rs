//! Web push: reminders with a "Erledigt" button on the lock screen and the weekly review.
//! The reminder times are the same as for the Radicale event of a habit (time, extra times, lead).

use std::sync::OnceLock;

use axum::{extract::State, http::StatusCode, Extension, Json};
use base64ct::{Base64UrlUnpadded, Encoding as _};
use chrono::{Datelike, Duration, Local, Timelike};
use serde::Deserialize;
use serde_json::{json, Value};
use web_push_native::{jwt_simple::algorithms::{ECDSAP256KeyPairLike, ES256KeyPair}, p256::PublicKey, Auth, WebPushBuilder};

use crate::{
    auth::CurrentUser,
    error::{AppError, AppResult},
    habits, schedule,
    state::AppState,
};

const MAX_SUBS: i64 = 10;
/// Hosts of the push services of the common browsers. Subscriptions to other hosts are refused,
/// otherwise the server could be made to call arbitrary addresses.
const ALLOWED_HOSTS: &[&str] = &["googleapis.com", "mozilla.com", "push.apple.com", "windows.com", "mozaws.net"];

fn key_pair(state: &AppState) -> anyhow::Result<&'static ES256KeyPair> {
    static KEY: OnceLock<ES256KeyPair> = OnceLock::new();
    if let Some(k) = KEY.get() {
        return Ok(k);
    }
    let path = state.config.data_dir.join("vapid.key");
    let pair = match std::fs::read_to_string(&path) {
        Ok(text) => ES256KeyPair::from_bytes(&Base64UrlUnpadded::decode_vec(text.trim()).map_err(|e| anyhow::anyhow!("vapid.key: {e}"))?)?,
        Err(_) => {
            let pair = ES256KeyPair::generate();
            std::fs::write(&path, Base64UrlUnpadded::encode_string(&pair.to_bytes()))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
            }
            pair
        }
    };
    Ok(KEY.get_or_init(|| pair))
}

fn public_key(state: &AppState) -> anyhow::Result<String> {
    let pair = key_pair(state)?;
    Ok(Base64UrlUnpadded::encode_string(&pair.key_pair().public_key().to_bytes_uncompressed()))
}

fn endpoint_allowed(endpoint: &str) -> bool {
    let Ok(url) = url::Url::parse(endpoint) else { return false };
    let host = url.host_str().unwrap_or("");
    url.scheme() == "https"
        && url.username().is_empty()
        && url.port().is_none_or(|p| p == 443)
        && ALLOWED_HOSTS.iter().any(|h| host == *h || host.ends_with(&format!(".{h}")))
}

pub async fn key(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM push_subs WHERE user_id = ?").bind(u.id).fetch_one(&s.db).await?;
    Ok(Json(json!({ "public_key": public_key(&s)?, "subscriptions": n })))
}

#[derive(Deserialize)]
pub struct Keys {
    p256dh: String,
    auth: String,
}

#[derive(Deserialize)]
pub struct Subscription {
    endpoint: String,
    keys: Option<Keys>,
}

pub async fn subscribe(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<Subscription>) -> AppResult<StatusCode> {
    let Some(keys) = i.keys else { return Err(AppError::BadRequest("Schlüssel fehlen.".into())) };
    if !endpoint_allowed(&i.endpoint) || i.endpoint.len() > 600 {
        return Err(AppError::BadRequest("Dieser Push-Dienst wird nicht unterstützt.".into()));
    }
    if parse(&i.endpoint, &keys.p256dh, &keys.auth).is_err() {
        return Err(AppError::BadRequest("Das Abo ist ungültig.".into()));
    }
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM push_subs WHERE user_id = ?").bind(u.id).fetch_one(&s.db).await?;
    if n >= MAX_SUBS {
        return Err(AppError::BadRequest("Es sind höchstens zehn Geräte möglich.".into()));
    }
    sqlx::query(
        "INSERT INTO push_subs (user_id, endpoint, p256dh, auth) VALUES (?, ?, ?, ?)
         ON CONFLICT(endpoint) DO UPDATE SET user_id = excluded.user_id, p256dh = excluded.p256dh, auth = excluded.auth",
    )
    .bind(u.id)
    .bind(&i.endpoint)
    .bind(&keys.p256dh)
    .bind(&keys.auth)
    .execute(&s.db)
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn unsubscribe(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<Subscription>) -> AppResult<StatusCode> {
    sqlx::query("DELETE FROM push_subs WHERE endpoint = ? AND user_id = ?").bind(&i.endpoint).bind(u.id).execute(&s.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn test(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    let n = send_to_user(&s, u.id, &json!({ "title": "Habits", "body": "Benachrichtigungen funktionieren.", "tag": "test" })).await;
    Ok(Json(json!({ "sent": n })))
}

fn parse(endpoint: &str, p256dh: &str, auth: &str) -> anyhow::Result<WebPushBuilder> {
    let public = PublicKey::from_sec1_bytes(&Base64UrlUnpadded::decode_vec(p256dh).map_err(|e| anyhow::anyhow!("{e}"))?).map_err(|e| anyhow::anyhow!("{e}"))?;
    let auth = Auth::try_from(&*Base64UrlUnpadded::decode_vec(auth).map_err(|e| anyhow::anyhow!("{e}"))?).map_err(|_| anyhow::anyhow!("auth"))?;
    Ok(WebPushBuilder::new(endpoint.parse()?, public, auth))
}

/// Sends one message over every channel of the user: web push devices and ntfy. Returns how many were reached.
pub(crate) async fn send_to_user(s: &AppState, user_id: i64, payload: &Value) -> usize {
    send_webpush(s, user_id, payload).await + usize::from(crate::ntfy::send(s, user_id, payload).await)
}

async fn send_webpush(s: &AppState, user_id: i64, payload: &Value) -> usize {
    let Ok(subs) = sqlx::query_as::<_, (i64, String, String, String)>("SELECT id, endpoint, p256dh, auth FROM push_subs WHERE user_id = ?").bind(user_id).fetch_all(&s.db).await else { return 0 };
    let Ok(pair) = key_pair(s) else { return 0 };
    let body = payload.to_string();
    let mut ok = 0;
    for (id, endpoint, p256dh, auth) in subs {
        let Ok(builder) = parse(&endpoint, &p256dh, &auth) else { continue };
        let Ok(req) = builder.with_vapid(pair, "mailto:habits@localhost").build(body.clone().into_bytes()) else { continue };
        let (parts, bytes) = req.into_parts();
        let mut r = s.http.post(parts.uri.to_string());
        for (k, v) in parts.headers.iter() {
            r = r.header(k, v);
        }
        match r.body(bytes).send().await {
            Ok(res) if res.status().is_success() => ok += 1,
            Ok(res) if matches!(res.status().as_u16(), 404 | 410) => {
                if let Err(e) = sqlx::query("DELETE FROM push_subs WHERE id = ?").bind(id).execute(&s.db).await {
                    tracing::warn!("Push-Abo {id} nicht entfernt: {e}");
                }
            }
            Ok(res) => tracing::warn!("Push abgelehnt: {}", res.status()),
            Err(e) => tracing::warn!("Push nicht gesendet: {e}"),
        }
    }
    ok
}

fn minutes_of(t: &str) -> Option<i64> {
    let (h, m) = t.split_once(':')?;
    Some(h.parse::<i64>().ok()? * 60 + m.parse::<i64>().ok()?)
}

pub fn is_quiet(quiet_from: Option<&str>, quiet_to: Option<&str>, snooze_until: Option<&str>, today: chrono::NaiveDate, minute: i64) -> bool {
    if let Some(s) = snooze_until.filter(|s| !s.is_empty()) {
        if let Ok(d) = habits::parse_day(s) {
            if today <= d {
                return true;
            }
        }
    }
    if let (Some(f), Some(t)) = (quiet_from.and_then(minutes_of), quiet_to.and_then(minutes_of)) {
        if f < t {
            return minute >= f && minute < t;
        }
        if f > t {
            return minute >= f || minute < t;
        }
    }
    false
}

#[derive(Deserialize)]
pub struct QuietInput {
    quiet_from: Option<String>,
    quiet_to: Option<String>,
    snooze_today: Option<bool>,
}

pub async fn get_quiet(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    let (qf, qt, sn): (Option<String>, Option<String>, Option<String>) =
        sqlx::query_as("SELECT quiet_from, quiet_to, snooze_until FROM users WHERE id = ?").bind(u.id).fetch_one(&s.db).await?;
    let now = Local::now();
    let minute = now.hour() as i64 * 60 + now.minute() as i64;
    let active = is_quiet(qf.as_deref(), qt.as_deref(), sn.as_deref(), now.date_naive(), minute);
    Ok(Json(json!({ "quiet_from": qf, "quiet_to": qt, "snooze_until": sn, "active_now": active })))
}

pub async fn put_quiet(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<QuietInput>) -> AppResult<Json<Value>> {
    let qf = i.quiet_from.map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    let qt = i.quiet_to.map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
    if qf.is_some() != qt.is_some() {
        return Err(AppError::BadRequest("Bitte Start- und Endzeit für die Ruhezeit angeben.".into()));
    }
    if let (Some(f), Some(t)) = (&qf, &qt) {
        if !habits::valid_time(f) || !habits::valid_time(t) {
            return Err(AppError::BadRequest("Uhrzeit im Format HH:MM erwartet.".into()));
        }
    }
    let current_sn: Option<String> = sqlx::query_scalar("SELECT snooze_until FROM users WHERE id = ?").bind(u.id).fetch_one(&s.db).await?;
    let sn = match i.snooze_today {
        Some(true) => Some(habits::fmt(habits::today())),
        Some(false) => None,
        None => current_sn,
    };
    sqlx::query("UPDATE users SET quiet_from = ?, quiet_to = ?, snooze_until = ? WHERE id = ?")
        .bind(&qf)
        .bind(&qt)
        .bind(&sn)
        .bind(u.id)
        .execute(&s.db)
        .await?;
    let now = Local::now();
    let minute = now.hour() as i64 * 60 + now.minute() as i64;
    let active = is_quiet(qf.as_deref(), qt.as_deref(), sn.as_deref(), now.date_naive(), minute);
    Ok(Json(json!({ "quiet_from": qf, "quiet_to": qt, "snooze_until": sn, "active_now": active })))
}

/// Reminder times of a habit as minutes after midnight, lead time already subtracted.
fn fire_minutes(h: &habits::Habit) -> Vec<(i64, String)> {
    let Some(main) = h.reminder_time.as_deref().and_then(minutes_of) else { return Vec::new() };
    let mut out = vec![(main, h.reminder_time.clone().unwrap_or_default())];
    for t in h.reminder_extra.split(',').filter(|t| !t.is_empty()) {
        if let Some(m) = minutes_of(t) {
            out.push((m, t.to_string()));
        }
    }
    out.into_iter().map(|(m, slot)| ((m - h.reminder_lead).rem_euclid(1440), slot)).collect()
}

/// Looks at the current minute and sends what is due.
pub async fn tick(s: &AppState) -> AppResult<()> {
    let users: Vec<i64> = sqlx::query_scalar("SELECT user_id FROM push_subs UNION SELECT id FROM users WHERE ntfy_topic IS NOT NULL").fetch_all(&s.db).await?;
    for user_id in users {
        let (qf, qt, sn, tz_off): (Option<String>, Option<String>, Option<String>, Option<i32>) =
            sqlx::query_as("SELECT quiet_from, quiet_to, snooze_until, tz_offset_min FROM users WHERE id = ?").bind(user_id).fetch_one(&s.db).await?;
        let now = habits::now_for(tz_off);
        let minute = now.hour() as i64 * 60 + now.minute() as i64;
        let today = now.date_naive();
        if is_quiet(qf.as_deref(), qt.as_deref(), sn.as_deref(), today, minute) {
            continue;
        }
        let list = habits::list_habits(&s.db, user_id, false).await?;
        let due: Vec<(&habits::Habit, String)> = list
            .iter()
            .filter(|h| h.remind_via != "calendar")
            .filter(|h| h.reminder_days & (1 << today.weekday().num_days_from_monday()) != 0)
            .flat_map(|h| fire_minutes(h).into_iter().filter(|(m, _)| *m == minute).map(move |(_, slot)| (h, slot)))
            .collect();
        if !due.is_empty() {
            let view = habits::today_view(&s.db, user_id, today).await?;
            for (h, slot) in due {
                let Some(item) = view.items.iter().find(|i| i.habit.id == h.id) else { continue };
                if !item.open || item.paused {
                    continue;
                }
                let fresh = sqlx::query("INSERT OR IGNORE INTO push_log (habit_id, day, slot) VALUES (?, ?, ?)")
                    .bind(h.id)
                    .bind(habits::fmt(today))
                    .bind(&slot)
                    .execute(&s.db)
                    .await?
                    .rows_affected();
                if fresh == 0 {
                    continue;
                }
                let body = if h.kind == "count" { format!("Ziel heute: {} {}", h.target, h.unit).trim().to_string() } else { "Zeit für dein Habit.".to_string() };
                send_to_user(s, user_id, &json!({ "title": h.title, "body": body, "habit_id": h.id, "date": habits::fmt(today), "tag": format!("habit-{}", h.id), "actions": ["done"] })).await;
            }
        }
        // Routine: ein Habit, das eine Stunde (einstellbar) nach Beginn seines Zeitfensters noch offen ist.
        let nudge_min: i64 = sqlx::query_scalar("SELECT nudge_minutes FROM users WHERE id = ?").bind(user_id).fetch_one(&s.db).await?;
        if nudge_min > 0 {
            let day_type = crate::daytypes::day_info(&s.db, user_id, today).await?;
            let late: Vec<(&habits::Habit, crate::routine::Slot)> = list
                .iter()
                .filter(|h| h.nudge && h.remind_via != "calendar")
                .filter_map(|h| h.slot_for(&day_type).map(|slot| (h, slot)))
                .filter(|(_, slot)| minutes_of(&slot.from).is_some_and(|m| m + nudge_min == minute))
                .collect();
            if !late.is_empty() {
                let view = habits::today_view(&s.db, user_id, today).await?;
                for (h, slot) in late {
                    let Some(item) = view.items.iter().find(|i| i.habit.id == h.id) else { continue };
                    if !item.open || item.paused {
                        continue;
                    }
                    let fresh = sqlx::query("INSERT OR IGNORE INTO push_log (habit_id, day, slot) VALUES (?, ?, 'nachfrage')")
                        .bind(h.id)
                        .bind(habits::fmt(today))
                        .execute(&s.db)
                        .await?
                        .rows_affected();
                    if fresh == 0 {
                        continue;
                    }
                    let when = match &slot.to {
                        Some(to) => format!("Geplant {} bis {}", slot.from, to),
                        None => format!("Geplant um {}", slot.from),
                    };
                    send_to_user(s, user_id, &json!({ "title": format!("Noch offen: {}", h.title), "body": when, "habit_id": h.id, "date": habits::fmt(today), "tag": format!("habit-{}", h.id), "actions": ["done"] })).await;
                }
            }
        }
        // Wochenrückblick: Montag ab 8 Uhr, einmal pro Woche.
        if today.weekday().num_days_from_monday() == 0 && minute >= 8 * 60 {
            let week = habits::fmt(schedule::week_start(today) - Duration::days(7));
            let fresh = sqlx::query("INSERT OR IGNORE INTO push_review (user_id, week) VALUES (?, ?)").bind(user_id).bind(&week).execute(&s.db).await?.rows_affected();
            if fresh > 0 {
                send_to_user(s, user_id, &json!({ "title": "Dein Wochenrückblick ist da", "body": "So lief die letzte Woche.", "tag": "review", "url": "/" })).await;
            }
        }
    }
    Ok(())
}

/// Background loop, once per minute.
pub fn spawn_scheduler(state: AppState) {
    tokio::spawn(async move {
        loop {
            let now = Local::now();
            let wait = 60 - now.second() as u64;
            tokio::time::sleep(std::time::Duration::from_secs(wait.clamp(1, 60))).await;
            if let Err(e) = tick(&state).await {
                tracing::warn!("Push-Planer: {e}");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_push_services() {
        assert!(endpoint_allowed("https://fcm.googleapis.com/fcm/send/abc"));
        assert!(endpoint_allowed("https://updates.push.services.mozilla.com/wpush/v2/abc"));
        assert!(endpoint_allowed("https://web.push.apple.com/abc"));
        assert!(!endpoint_allowed("http://fcm.googleapis.com/x"));
        assert!(!endpoint_allowed("https://evil.example.com/x"));
        assert!(!endpoint_allowed("https://googleapis.com.evil.example/x"));
        assert!(!endpoint_allowed("https://user@fcm.googleapis.com/x"));
        assert!(!endpoint_allowed("https://fcm.googleapis.com:8080/x"));
        assert!(!endpoint_allowed("https://127.0.0.1/x"));
    }

    #[test]
    fn builds_encrypted_request_with_vapid() {
        use web_push_native::p256::elliptic_curve::{sec1::ToSec1Point, Generate};
        let secret = web_push_native::p256::SecretKey::generate();
        let public = Base64UrlUnpadded::encode_string(secret.public_key().to_sec1_bytes().as_ref());
        let auth = Base64UrlUnpadded::encode_string(&[7u8; 16]);
        let builder = parse("https://fcm.googleapis.com/fcm/send/abc", &public, &auth).unwrap();
        let pair = ES256KeyPair::generate();
        let req = builder.with_vapid(&pair, "mailto:habits@localhost").build(b"{\"title\":\"x\"}".to_vec()).unwrap();
        assert_eq!(req.headers().get("content-encoding").unwrap(), "aes128gcm");
        assert!(req.headers().get("authorization").unwrap().to_str().unwrap().starts_with("vapid "));
        assert!(!req.body().is_empty());
        assert!(parse("https://fcm.googleapis.com/x", "kaputt", &auth).is_err());
    }

    #[test]
    fn fire_minutes_use_lead_and_extra_times() {
        let mut h = crate::habits::Habit {
            id: 1, uid: String::new(), title: "x".into(), icon: String::new(), color: "blue".into(), category_id: None, goal_id: None,
            freq: "daily".into(), per_week: 1, weekdays: 127, reminder_time: Some("07:30".into()), reminder_days: 127,
            start_date: "2026-01-01".into(), archived: false, sort: 0, sync_status: "off".into(), sync_error: None,
            kind: "check".into(), target: 1.0, unit: String::new(), reminder_extra: "20:00".into(), reminder_lead: 10, remind_via: "all".into(), after_id: None, share_code: None,
            is_public: false, public_fields: 15, mode: "build".into(), minimal: String::new(), minimal_target: None, priority: "must".into(),
            interval_days: 0, end_date: None, steps_raw: "[]".into(), steps: vec![],
            windows: vec![], blocked_days: 0, nudge: true,
        };
        let m: Vec<i64> = fire_minutes(&h).into_iter().map(|(m, _)| m).collect();
        assert_eq!(m, vec![7 * 60 + 20, 19 * 60 + 50]);
        h.reminder_time = None;
        assert!(fire_minutes(&h).is_empty());
    }
}
