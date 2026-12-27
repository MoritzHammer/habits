//! Öffentliche Ansicht pro Person. Alles ist opt-in: Profil, Biografie, Abzeichen und jedes einzelne
//! Habit. Öffentlich sind nur Titel, Symbol, Serie, Stärke und erledigte Tage. Notizen, Werte,
//! Erinnerungen, Stimmung und E-Mail verlassen den Server nie.

use std::collections::BTreeMap;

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

const STRIP_DAYS: i64 = 84;
const BIO_MAX: usize = 160;

// Profil-Optionen (users.public_opts)
const O_LEVEL: i64 = 1;
const O_STATS: i64 = 2;
const O_HEATMAP: i64 = 4;
const O_NAME: i64 = 8;
const O_ADOPT: i64 = 16;
const O_LIST: i64 = 32;
// Felder je Habit (habits.public_fields)
const F_STREAK: i64 = 1;
const F_STRENGTH: i64 = 2;
const F_ACTIVITY: i64 = 4;
const F_ADOPT: i64 = 8;

const OPT_KEYS: [(&str, i64); 6] = [("level", O_LEVEL), ("stats", O_STATS), ("heatmap", O_HEATMAP), ("name", O_NAME), ("adopt", O_ADOPT), ("list", O_LIST)];
const FIELD_KEYS: [(&str, i64); 4] = [("streak", F_STREAK), ("strength", F_STRENGTH), ("activity", F_ACTIVITY), ("adopt", F_ADOPT)];

fn mask_json(mask: i64, keys: &[(&str, i64)]) -> Value {
    Value::Object(keys.iter().map(|(k, bit)| (k.to_string(), json!(mask & bit != 0))).collect())
}

/// Wendet die in `patch` genannten Schalter auf die Maske an, der Rest bleibt.
fn apply_mask(mut mask: i64, patch: &std::collections::HashMap<String, bool>, keys: &[(&str, i64)]) -> i64 {
    for (k, bit) in keys {
        if let Some(on) = patch.get(*k) {
            if *on { mask |= bit } else { mask &= !bit }
        }
    }
    mask
}

/// Die Seite selbst ist statisch, die Daten kommen aus `/api/public/u/{name}`.
pub async fn page(Path(_): Path<String>) -> Response {
    assets::serve("public.html").await
}

/// `/`: Angemeldete bekommen die App, alle anderen die öffentliche Übersicht.
pub async fn home(State(s): State<AppState>, req: axum::extract::Request) -> Response {
    let peer = req.extensions().get::<axum::extract::ConnectInfo<std::net::SocketAddr>>().map(|c| c.0);
    if crate::auth::is_signed_in(&s, peer, req.headers()) {
        assets::serve("index.html").await
    } else {
        assets::serve("public.html").await
    }
}

/// `/start`: die öffentliche Übersicht für alle, auch für Angemeldete.
pub async fn start() -> Response {
    assets::serve("public.html").await
}

/// `/app`: Anmelde-Einstieg. Hinter Authelia geschützt, leitet danach in die App.
pub async fn app_entry() -> axum::response::Redirect {
    axum::response::Redirect::to("/")
}

/// Wer in der öffentlichen Übersicht steht: nur Profile, die öffentlich sind und das Auflisten ausdrücklich erlauben.
pub async fn users(State(s): State<AppState>, parts: axum::http::request::Parts) -> AppResult<Json<Value>> {
    if !crate::ratelimit::hit(&s, crate::ratelimit::Class::Profile, &parts) {
        return Err(AppError::BadRequest("Zu viele Anfragen. Bitte gleich nochmal versuchen.".into()));
    }
    let rows: Vec<(i64, String, Option<String>, String, i64)> =
        sqlx::query_as("SELECT id, username, display_name, public_bio, public_opts FROM users WHERE public_profile = 1 AND (public_opts & ?) != 0 ORDER BY lower(COALESCE(NULLIF(display_name, ''), username))")
            .bind(O_LIST)
            .fetch_all(&s.db)
            .await?;
    let mut out = Vec::new();
    for (id, username, display, bio, opts) in rows {
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM habits WHERE user_id = ? AND is_public = 1 AND archived = 0").bind(id).fetch_one(&s.db).await?;
        let name = if opts & O_NAME != 0 { display.filter(|d| !d.trim().is_empty()).unwrap_or_else(|| username.clone()) } else { username.clone() };
        out.push(json!({ "username": username, "name": name, "bio": bio, "habits": n }));
    }
    Ok(Json(json!({ "users": out })))
}

pub async fn profile(State(s): State<AppState>, parts: axum::http::request::Parts, Path(username): Path<String>) -> AppResult<Json<Value>> {
    if !crate::ratelimit::hit(&s, crate::ratelimit::Class::Profile, &parts) {
        return Err(AppError::BadRequest("Zu viele Anfragen. Bitte gleich nochmal versuchen.".into()));
    }
    let not_found = || AppError::NotFound("Dieses Profil gibt es nicht oder es ist nicht öffentlich.".into());
    let row: Option<(i64, String, Option<String>, String, i64, i64)> = sqlx::query_as(
        "SELECT id, username, display_name, public_bio, public_badges, public_opts FROM users WHERE lower(username) = ? AND public_profile = 1",
    )
    .bind(username.trim().to_lowercase())
    .fetch_optional(&s.db)
    .await?;
    let Some((uid, uname, dname, bio, show_badges, opts)) = row else { return Err(not_found()) };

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
        let (cur, top) = h.streaks(d, sk, now);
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
        // Je Habit nur die freigegebenen Felder, der Rest fehlt in der Antwort.
        let f = h.public_fields;
        let mut item = json!({ "uid": h.uid, "title": h.title, "icon": h.icon, "color": h.color, "freq": h.freq });
        if f & F_STREAK != 0 {
            item["streak"] = json!(cur);
            item["best"] = json!(top);
        }
        if f & F_STRENGTH != 0 {
            item["strength"] = json!((strength * 100.0).round() as i64);
        }
        if f & F_ACTIVITY != 0 {
            item["strip"] = json!(strip);
        }
        item["adopt"] = json!(f & F_ADOPT != 0 && opts & O_ADOPT != 0);
        out.push(item);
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
    let name = if opts & O_NAME != 0 { dname.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| uname.clone()) } else { uname.clone() };
    let mut res = json!({
        "username": uname, "name": name, "bio": bio, "today": habits::fmt(now), "from": habits::fmt(from),
        "habits": out, "badges": badges,
    });
    if opts & O_HEATMAP != 0 {
        res["days"] = json!(per_day);
        res["max"] = json!(max);
    }
    if opts & O_STATS != 0 {
        res["total"] = json!(total);
        res["best_streak"] = json!(best);
    }
    if opts & O_LEVEL != 0 {
        let all_done: usize = days.values().map(|s| s.len()).sum();
        let top = all.iter().map(|h| h.streaks(days.get(&h.id).unwrap_or(&empty), skips.get(&h.id).unwrap_or(&empty), now).1).max().unwrap_or(0) as i64;
        let unlocked: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM achievements WHERE user_id = ?").bind(uid).fetch_one(&s.db).await?;
        let xp = all_done as i64 * 10 + top * 20 + unlocked * 50;
        let (level, start, next) = crate::achievements::level_for(xp);
        res["level"] = json!({ "level": level, "xp": xp, "xp_start": start, "xp_next": next });
    }
    Ok(Json(res))
}

pub async fn get_settings(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    let (on, bio, badges, opts): (i64, String, i64, i64) = sqlx::query_as("SELECT public_profile, public_bio, public_badges, public_opts FROM users WHERE id = ?")
        .bind(u.id)
        .fetch_one(&s.db)
        .await?;
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM habits WHERE user_id = ? AND is_public = 1 AND archived = 0").bind(u.id).fetch_one(&s.db).await?;
    Ok(Json(json!({ "enabled": on != 0, "bio": bio, "badges": badges != 0, "show": mask_json(opts, &OPT_KEYS), "username": u.username, "public_habits": n })))
}

#[derive(Deserialize)]
pub struct SettingsInput {
    enabled: bool,
    #[serde(default)]
    bio: String,
    #[serde(default)]
    badges: bool,
    /// Einzelne Schalter: level, stats, heatmap, name, adopt. Fehlende bleiben unverändert.
    #[serde(default)]
    show: std::collections::HashMap<String, bool>,
}

pub async fn put_settings(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<SettingsInput>) -> AppResult<Json<Value>> {
    let bio = i.bio.trim();
    if bio.chars().count() > BIO_MAX {
        return Err(AppError::BadRequest(format!("Die Kurzbeschreibung darf höchstens {BIO_MAX} Zeichen haben.")));
    }
    let current: i64 = sqlx::query_scalar("SELECT public_opts FROM users WHERE id = ?").bind(u.id).fetch_one(&s.db).await?;
    sqlx::query("UPDATE users SET public_profile = ?, public_bio = ?, public_badges = ?, public_opts = ? WHERE id = ?")
        .bind(i.enabled)
        .bind(bio)
        .bind(i.badges)
        .bind(apply_mask(current, &i.show, &OPT_KEYS))
        .bind(u.id)
        .execute(&s.db)
        .await?;
    get_settings(State(s), Extension(u)).await
}

#[derive(Deserialize)]
pub struct PublicInput {
    public: Option<bool>,
    /// Felder: streak, strength, activity, adopt. Fehlende bleiben unverändert.
    #[serde(default)]
    fields: std::collections::HashMap<String, bool>,
}

pub async fn get_habit_public(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<Json<Value>> {
    let h = habits::get_habit(&s.db, u.id, id).await?;
    Ok(Json(json!({ "public": h.is_public, "fields": mask_json(h.public_fields, &FIELD_KEYS) })))
}

pub async fn set_habit_public(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>, Json(i): Json<PublicInput>) -> AppResult<Json<Value>> {
    let h = habits::get_habit(&s.db, u.id, id).await?;
    let public = i.public.unwrap_or(h.is_public);
    let fields = apply_mask(h.public_fields, &i.fields, &FIELD_KEYS);
    sqlx::query("UPDATE habits SET is_public = ?, public_fields = ? WHERE id = ?").bind(public).bind(fields).bind(h.id).execute(&s.db).await?;
    Ok(Json(json!({ "public": public, "fields": mask_json(fields, &FIELD_KEYS) })))
}

/// Vorlage eines freigegebenen Habits. Nur für Angemeldete, nur wenn Profil und Habit freigegeben sind.
async fn template_of(s: &AppState, uid: &str) -> AppResult<(habits::Habit, String)> {
    let sql = format!(
        "SELECT {} FROM habits WHERE uid = ? AND is_public = 1 AND archived = 0 AND (public_fields & 8) != 0 AND user_id IN (SELECT id FROM users WHERE public_profile = 1 AND (public_opts & 16) != 0)",
        habits::HABIT_COLS
    );
    let h: Option<habits::Habit> = sqlx::query_as(sqlx::AssertSqlSafe(sql)).bind(uid.trim().to_lowercase()).fetch_optional(&s.db).await?;
    let Some(h) = h else { return Err(AppError::NotFound("Diese Vorlage gibt es nicht oder sie ist nicht mehr freigegeben.".into())) };
    let owner: String = sqlx::query_scalar("SELECT COALESCE(NULLIF(u.display_name, ''), u.username) FROM users u JOIN habits h ON h.user_id = u.id WHERE h.id = ?")
        .bind(h.id)
        .fetch_one(&s.db)
        .await?;
    Ok((h, owner))
}

pub async fn template(State(s): State<AppState>, Path(uid): Path<String>) -> AppResult<Json<Value>> {
    let (h, owner) = template_of(&s, &uid).await?;
    Ok(Json(json!({
        "title": h.title, "icon": h.icon, "color": h.color, "freq": h.freq, "per_week": h.per_week,
        "weekdays": h.weekdays, "kind": h.kind, "target": h.target, "unit": h.unit, "owner": owner,
    })))
}

/// Legt eine eigene Kopie an. Erinnerungen, Kategorie, Ziel und Kette werden nicht übernommen.
pub async fn adopt(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(uid): Path<String>) -> AppResult<(axum::http::StatusCode, Json<habits::Habit>)> {
    let (src, _) = template_of(&s, &uid).await?;
    let input = habits::HabitInput {
        title: src.title, icon: src.icon, color: src.color, category_id: None, goal_id: None, freq: src.freq,
        per_week: src.per_week, weekdays: src.weekdays, reminder_time: None, reminder_days: 127, archived: false,
        kind: src.kind, target: src.target, unit: src.unit, reminder_extra: String::new(), reminder_lead: 0, remind_via: "all".into(), after_id: None,
        windows: vec![], nudge: src.nudge, mode: src.mode, minimal: src.minimal, minimal_target: src.minimal_target, priority: src.priority,
        interval_days: src.interval_days, end_date: src.end_date, steps: src.steps,
    };
    let id = habits::insert_habit(&s.db, u.id, &input, &habits::fmt(habits::today())).await?;
    Ok((axum::http::StatusCode::CREATED, Json(habits::get_habit(&s.db, u.id, id).await?)))
}
