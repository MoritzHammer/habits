//! Öffentliche Ansicht pro Person. Alles ist opt-in: Profil, Biografie, Abzeichen und jedes einzelne
//! Habit. Öffentlich sind nur Titel, Symbol, Serie, Stärke und erledigte Tage. Notizen, Werte,
//! Erinnerungen, Stimmung und E-Mail verlassen den Server nie.

use std::{collections::BTreeMap, time::{Duration, Instant}};

use axum::{
    extract::{Path, State},
    response::Response,
    Extension, Json,
};
use chrono::Duration as Days;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    achievements::BADGES,
    assets,
    auth::CurrentUser,
    error::{AppError, AppResult},
    habits, schedule,
    state::AppState,
};

const WINDOW: Duration = Duration::from_secs(60);
const MAX_HITS: u32 = 240;
const STRIP_DAYS: i64 = 84;
const BIO_MAX: usize = 160;

/// Grobe Begrenzung für den ungeschützten Endpunkt: höchstens 240 Anfragen pro Minute insgesamt.
fn allow(s: &AppState) -> bool {
    let mut g = s.public_hits.lock().unwrap_or_else(|e| e.into_inner());
    if g.0.elapsed() > WINDOW {
        *g = (Instant::now(), 0);
    }
    g.1 += 1;
    g.1 <= MAX_HITS
}

/// Die Seite selbst ist statisch, die Daten kommen aus `/api/public/u/{name}`.
pub async fn page(Path(_): Path<String>) -> Response {
    assets::serve("public.html").await
}

pub async fn profile(State(s): State<AppState>, Path(username): Path<String>) -> AppResult<Json<Value>> {
    if !allow(&s) {
        return Err(AppError::BadRequest("Zu viele Anfragen. Bitte gleich nochmal versuchen.".into()));
    }
    let not_found = || AppError::NotFound("Dieses Profil gibt es nicht oder es ist nicht öffentlich.".into());
    let row: Option<(i64, String, Option<String>, String, i64)> = sqlx::query_as(
        "SELECT id, username, display_name, public_bio, public_badges FROM users WHERE lower(username) = ? AND public_profile = 1",
    )
    .bind(username.trim().to_lowercase())
    .fetch_optional(&s.db)
    .await?;
    let Some((uid, uname, dname, bio, show_badges)) = row else { return Err(not_found()) };

    let now = habits::today();
    let all = habits::list_habits(&s.db, uid, false).await?;
    let days = habits::load_days(&s.db, uid).await?;
    let skips = habits::load_skips(&s.db, uid).await?;
    let empty = Default::default();
    let from = now - Days::days(STRIP_DAYS - 1);
    let mut per_day: BTreeMap<String, u32> = BTreeMap::new();
    let mut out = Vec::new();
    let mut total = 0usize;
    let mut best = 0u32;
    for h in all.iter().filter(|h| h.is_public) {
        let d = days.get(&h.id).unwrap_or(&empty);
        let sk = skips.get(&h.id).unwrap_or(&empty);
        let (cur, top) = schedule::streaks(&h.schedule(), h.start(), d, sk, now);
        let strength = schedule::strength(&h.schedule(), h.start(), d, sk, now);
        total += d.len();
        best = best.max(top);
        let mut strip = String::with_capacity(STRIP_DAYS as usize);
        for i in 0..STRIP_DAYS {
            let day = from + Days::days(i);
            if d.contains(&day) {
                *per_day.entry(habits::fmt(day)).or_default() += 1;
                strip.push('1');
            } else if sk.contains(&day) {
                strip.push('2');
            } else {
                strip.push('0');
            }
        }
        out.push(json!({
            "uid": h.uid, "title": h.title, "icon": h.icon, "color": h.color, "freq": h.freq,
            "streak": cur, "best": top, "strength": (strength * 100.0).round() as i64, "strip": strip,
        }));
    }
    let badges: Vec<Value> = if show_badges != 0 {
        let keys: Vec<String> = sqlx::query_scalar("SELECT key FROM achievements WHERE user_id = ? ORDER BY unlocked_at").bind(uid).fetch_all(&s.db).await?;
        keys.iter()
            .filter_map(|k| BADGES.iter().find(|b| b.key == k))
            .map(|b| json!({ "icon": b.icon, "title": b.title, "desc": b.desc }))
            .collect()
    } else {
        Vec::new()
    };
    let max = per_day.values().copied().max().unwrap_or(0);
    Ok(Json(json!({
        "username": uname,
        "name": dname.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| uname.clone()),
        "bio": bio, "today": habits::fmt(now), "from": habits::fmt(from),
        "habits": out, "badges": badges, "days": per_day, "max": max,
        "total": total, "best_streak": best,
    })))
}

pub async fn get_settings(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    let (on, bio, badges): (i64, String, i64) = sqlx::query_as("SELECT public_profile, public_bio, public_badges FROM users WHERE id = ?")
        .bind(u.id)
        .fetch_one(&s.db)
        .await?;
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM habits WHERE user_id = ? AND is_public = 1 AND archived = 0").bind(u.id).fetch_one(&s.db).await?;
    Ok(Json(json!({ "enabled": on != 0, "bio": bio, "badges": badges != 0, "username": u.username, "public_habits": n })))
}

#[derive(Deserialize)]
pub struct SettingsInput {
    enabled: bool,
    #[serde(default)]
    bio: String,
    #[serde(default)]
    badges: bool,
}

pub async fn put_settings(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<SettingsInput>) -> AppResult<Json<Value>> {
    let bio = i.bio.trim();
    if bio.chars().count() > BIO_MAX {
        return Err(AppError::BadRequest(format!("Die Kurzbeschreibung darf höchstens {BIO_MAX} Zeichen haben.")));
    }
    sqlx::query("UPDATE users SET public_profile = ?, public_bio = ?, public_badges = ? WHERE id = ?")
        .bind(i.enabled)
        .bind(bio)
        .bind(i.badges)
        .bind(u.id)
        .execute(&s.db)
        .await?;
    get_settings(State(s), Extension(u)).await
}

#[derive(Deserialize)]
pub struct PublicInput {
    public: bool,
}

pub async fn set_habit_public(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>, Json(i): Json<PublicInput>) -> AppResult<Json<Value>> {
    let h = habits::get_habit(&s.db, u.id, id).await?;
    sqlx::query("UPDATE habits SET is_public = ? WHERE id = ?").bind(i.public).bind(h.id).execute(&s.db).await?;
    Ok(Json(json!({ "public": i.public })))
}
