//! Shared habits: every member keeps their own copy of the habit and its entries. Copies with the
//! same share code see each other's display name, streak and whether it is done today.
//! Nothing else is shared.

use std::collections::{BTreeSet, HashMap};

use axum::{
    extract::{Path, State},
    http::StatusCode,
    Extension, Json,
};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::{
    auth::CurrentUser,
    error::{AppError, AppResult},
    habits::{self, Habit},
    schedule,
    state::AppState,
};

const MAX_MEMBERS: i64 = 10;

/// Number of members per share code of the given habits.
pub async fn member_counts(db: &SqlitePool, list: &[Habit]) -> AppResult<HashMap<String, u32>> {
    let codes: Vec<&String> = list.iter().filter_map(|h| h.share_code.as_ref()).collect();
    let mut out = HashMap::new();
    for code in codes {
        if out.contains_key(code) {
            continue;
        }
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM habits WHERE share_code = ? AND archived = 0").bind(code).fetch_one(db).await?;
        out.insert(code.clone(), n as u32);
    }
    Ok(out)
}

pub async fn share(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<Json<serde_json::Value>> {
    let h = habits::get_habit(&s.db, u.id, id).await?;
    let code = match h.share_code {
        Some(c) => c,
        None => {
            let c = crate::widget::new_key()?[..16].to_string();
            sqlx::query("UPDATE habits SET share_code = ? WHERE id = ? AND user_id = ?").bind(&c).bind(id).bind(u.id).execute(&s.db).await?;
            sqlx::query("INSERT OR IGNORE INTO habit_groups (code, owner_id) VALUES (?, ?)").bind(&c).bind(u.id).execute(&s.db).await?;
            c
        }
    };
    Ok(Json(serde_json::json!({ "code": code })))
}

pub async fn leave(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<StatusCode> {
    habits::get_habit(&s.db, u.id, id).await?;
    sqlx::query("UPDATE habits SET share_code = NULL WHERE id = ? AND user_id = ?").bind(id).bind(u.id).execute(&s.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct JoinInput {
    code: String,
}

/// Creates the user's own copy of a shared habit.
pub async fn join(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<JoinInput>) -> AppResult<(StatusCode, Json<Habit>)> {
    let code = i.code.trim().to_lowercase();
    if code.len() != 16 || !code.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(AppError::BadRequest("Der Code ist ungültig.".into()));
    }
    let src: Option<Habit> = sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT {} FROM habits WHERE share_code = ? ORDER BY id LIMIT 1", habits::HABIT_COLS)))
        .bind(&code)
        .fetch_optional(&s.db)
        .await?;
    let Some(src) = src else { return Err(AppError::NotFound("Diesen Code gibt es nicht.".into())) };
    let mine: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM habits WHERE share_code = ? AND user_id = ?").bind(&code).bind(u.id).fetch_one(&s.db).await?;
    if mine > 0 {
        return Err(AppError::BadRequest("Du bist schon dabei.".into()));
    }
    let members: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM habits WHERE share_code = ?").bind(&code).fetch_one(&s.db).await?;
    if members >= MAX_MEMBERS {
        return Err(AppError::BadRequest("Das Habit hat schon zehn Mitglieder.".into()));
    }
    let input = habits::HabitInput {
        title: src.title,
        icon: src.icon,
        color: src.color,
        category_id: None,
        goal_id: None,
        freq: src.freq,
        per_week: src.per_week,
        weekdays: src.weekdays,
        reminder_time: None,
        reminder_days: 127,
        archived: false,
        kind: src.kind,
        target: src.target,
        unit: src.unit,
        reminder_extra: String::new(),
        reminder_lead: 0,
        remind_via: "all".into(),
        after_id: None,
        windows: vec![],
        nudge: src.nudge,
        mode: src.mode,
        minimal: src.minimal,
        minimal_target: src.minimal_target,
        priority: src.priority,
        interval_days: src.interval_days,
        end_date: src.end_date,
        steps: src.steps,
    };
    let id = habits::insert_habit(&s.db, u.id, &input, &habits::fmt(habits::today())).await?;
    sqlx::query("UPDATE habits SET share_code = ? WHERE id = ?").bind(&code).bind(id).execute(&s.db).await?;
    Ok((StatusCode::CREATED, Json(habits::get_habit(&s.db, u.id, id).await?)))
}

#[derive(Serialize)]
pub struct Member {
    name: String,
    username: String,
    cheered: bool,
    me: bool,
    done_today: bool,
    streak: u32,
    strength: f64,
}

pub async fn members(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<Json<Vec<Member>>> {
    let h = habits::get_habit(&s.db, u.id, id).await?;
    let Some(code) = h.share_code.clone() else { return Ok(Json(Vec::new())) };
    let rows: Vec<(i64, i64, String, Option<String>, String)> = sqlx::query_as(
        "SELECT h.id, h.user_id, h.start_date, u.display_name, u.username FROM habits h JOIN users u ON u.id = h.user_id WHERE h.share_code = ? ORDER BY h.id",
    )
    .bind(&code)
    .fetch_all(&s.db)
    .await?;
    let now = habits::today();
    let sched = h.schedule();
    let mut out = Vec::new();
    for (hid, uid, start, display, username) in rows {
        let days: Vec<(String,)> = sqlx::query_as("SELECT day FROM checks WHERE habit_id = ? AND status = 'done'").bind(hid).fetch_all(&s.db).await?;
        let set: BTreeSet<_> = days.iter().filter_map(|d| habits::parse_day(&d.0).ok()).collect();
        let skips = BTreeSet::new();
        let start = habits::parse_day(&start).unwrap_or(now);
        let (streak, _) = if h.counts_streak() { schedule::streaks(&sched, start, &set, &skips, now) } else { (0, 0) };
        let cheered: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM cheers WHERE code = ? AND from_user = ? AND to_user = ? AND day = ?")
            .bind(&code).bind(u.id).bind(uid).bind(habits::fmt(now)).fetch_one(&s.db).await?;
        out.push(Member {
            username: username.clone(),
            cheered: cheered > 0,
            name: display.filter(|d| !d.is_empty()).unwrap_or(username),
            me: uid == u.id,
            done_today: set.contains(&now),
            streak,
            strength: schedule::strength(&sched, start, &set, &skips, now),
        });
    }
    Ok(Json(out))
}

/// Kinds of cheers. The app shows a symbol for each.
const CHEERS: &[&str] = &["fire", "clap", "muscle", "nudge"];

#[derive(Deserialize)]
pub struct CheerInput {
    to: String,
    kind: String,
}

/// Sends a cheer to another member of the group. One per person, habit and day.
pub async fn cheer(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>, Json(i): Json<CheerInput>) -> AppResult<StatusCode> {
    let h = habits::get_habit(&s.db, u.id, id).await?;
    let Some(code) = h.share_code.clone() else { return Err(AppError::BadRequest("Das Habit ist nicht gemeinsam.".into())) };
    if !CHEERS.contains(&i.kind.as_str()) {
        return Err(AppError::BadRequest("Unbekannte Art des Anfeuerns.".into()));
    }
    let to: Option<i64> = sqlx::query_scalar("SELECT h.user_id FROM habits h JOIN users u ON u.id = h.user_id WHERE h.share_code = ? AND u.username = ?")
        .bind(&code)
        .bind(&i.to)
        .fetch_optional(&s.db)
        .await?;
    let Some(to) = to else { return Err(AppError::NotFound("Diese Person ist nicht in der Gruppe.".into())) };
    if to == u.id {
        return Err(AppError::BadRequest("Du kannst dich nicht selbst anfeuern.".into()));
    }
    let res = sqlx::query("INSERT OR IGNORE INTO cheers (code, from_user, to_user, kind, day) VALUES (?, ?, ?, ?, ?)")
        .bind(&code)
        .bind(u.id)
        .bind(to)
        .bind(&i.kind)
        .bind(habits::fmt(habits::today()))
        .execute(&s.db)
        .await?;
    if res.rows_affected() == 0 {
        return Err(AppError::BadRequest("Du hast heute schon angefeuert.".into()));
    }
    let who = u.display_name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| u.username.clone());
    let title = if i.kind == "nudge" { format!("{who} erinnert dich") } else { format!("{who} feuert dich an") };
    let (s2, title2, body) = (s.clone(), title, h.title.clone());
    tokio::spawn(async move {
        crate::push::send_to_user(&s2, to, &serde_json::json!({ "title": title2, "body": body, "tag": "cheer", "url": "/" })).await;
    });
    Ok(StatusCode::NO_CONTENT)
}

/// Unseen cheers for the current user.
pub async fn cheers(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<serde_json::Value>> {
    let rows: Vec<(i64, String, String, Option<String>, String)> = sqlx::query_as(
        "SELECT c.id, c.kind, COALESCE(NULLIF(f.display_name, ''), f.username), \
            (SELECT title FROM habits WHERE share_code = c.code AND user_id = c.to_user LIMIT 1), c.day \
         FROM cheers c JOIN users f ON f.id = c.from_user WHERE c.to_user = ? AND c.seen = 0 ORDER BY c.id LIMIT 20",
    )
    .bind(u.id)
    .fetch_all(&s.db)
    .await?;
    Ok(Json(serde_json::Value::Array(
        rows.into_iter().map(|(id, kind, from, title, day)| serde_json::json!({ "id": id, "kind": kind, "from": from, "habit": title, "day": day })).collect(),
    )))
}

pub async fn cheers_seen(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<StatusCode> {
    sqlx::query("UPDATE cheers SET seen = 1 WHERE to_user = ?").bind(u.id).execute(&s.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Group streak: consecutive days on which every member has done the habit.
/// Today only counts once everyone is through, otherwise the count ends yesterday.
pub async fn group(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<Json<serde_json::Value>> {
    let h = habits::get_habit(&s.db, u.id, id).await?;
    let Some(code) = h.share_code.clone() else { return Ok(Json(serde_json::json!({ "streak": 0, "members": 0, "all_today": false }))) };
    let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM habits WHERE share_code = ?").bind(&code).fetch_all(&s.db).await?;
    let mut sets = Vec::new();
    for hid in &ids {
        let days: Vec<String> = sqlx::query_scalar("SELECT day FROM checks WHERE habit_id = ? AND status = 'done'").bind(hid).fetch_all(&s.db).await?;
        sets.push(days.iter().filter_map(|d| habits::parse_day(d).ok()).collect::<BTreeSet<_>>());
    }
    let now = habits::today();
    let all = |d| !sets.is_empty() && sets.iter().all(|set| set.contains(&d));
    let all_today = all(now);
    let mut day = if all_today { now } else { now - chrono::Duration::days(1) };
    let mut streak = 0u32;
    while all(day) && streak < 3650 {
        streak += 1;
        day -= chrono::Duration::days(1);
    }
    Ok(Json(serde_json::json!({ "streak": streak, "members": ids.len(), "all_today": all_today })))
}

/// Wer die Gruppe verwaltet: der eingetragene Ersteller, solange er noch dabei ist, sonst das älteste Mitglied.
async fn owner_of(db: &SqlitePool, code: &str) -> AppResult<Option<i64>> {
    let stored: Option<i64> = sqlx::query_scalar("SELECT owner_id FROM habit_groups WHERE code = ?").bind(code).fetch_optional(db).await?;
    if let Some(o) = stored {
        let still: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM habits WHERE share_code = ? AND user_id = ?").bind(code).bind(o).fetch_one(db).await?;
        if still > 0 {
            return Ok(Some(o));
        }
    }
    let oldest: Option<i64> = sqlx::query_scalar("SELECT user_id FROM habits WHERE share_code = ? ORDER BY id LIMIT 1").bind(code).fetch_optional(db).await?;
    if let Some(o) = oldest {
        sqlx::query("INSERT INTO habit_groups (code, owner_id) VALUES (?, ?) ON CONFLICT(code) DO UPDATE SET owner_id = excluded.owner_id").bind(code).bind(o).execute(db).await?;
    }
    Ok(oldest)
}

struct Managed {
    code: String,
    habit: Habit,
}

/// Das Habit des Aufrufers und seine Gruppe, nur für den Ersteller.
async fn managed(s: &AppState, u: &CurrentUser, id: i64) -> AppResult<Managed> {
    let habit = habits::get_habit(&s.db, u.id, id).await?;
    let Some(code) = habit.share_code.clone() else { return Err(AppError::BadRequest("Das Habit ist nicht gemeinsam.".into())) };
    if owner_of(&s.db, &code).await? != Some(u.id) {
        return Err(AppError::Forbidden("Nur wer die Gruppe gestartet hat, kann sie verwalten.".into()));
    }
    Ok(Managed { code, habit })
}

/// Übersicht für die Verwaltung: Mitglieder mit Fortschritt, dazu Kennzahlen der ganzen Gruppe.
pub async fn manage(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<Json<serde_json::Value>> {
    let habit = habits::get_habit(&s.db, u.id, id).await?;
    let Some(code) = habit.share_code.clone() else { return Ok(Json(serde_json::json!({ "is_owner": false, "members": [] }))) };
    let owner = owner_of(&s.db, &code).await?;
    let is_owner = owner == Some(u.id);
    let rows: Vec<(i64, i64, String, Option<String>, String)> = sqlx::query_as(
        "SELECT h.id, h.user_id, h.start_date, u.display_name, u.username FROM habits h JOIN users u ON u.id = h.user_id WHERE h.share_code = ? ORDER BY h.id",
    )
    .bind(&code)
    .fetch_all(&s.db)
    .await?;
    let now = habits::today();
    let sched = habit.schedule();
    let mut members = Vec::new();
    let (mut sum_rate, mut done_today, mut total_all) = (0.0, 0u32, 0u32);
    for (hid, uid, start, display, username) in &rows {
        let days: Vec<(String,)> = sqlx::query_as("SELECT day FROM checks WHERE habit_id = ? AND status = 'done'").bind(hid).fetch_all(&s.db).await?;
        let set: BTreeSet<_> = days.iter().filter_map(|d| habits::parse_day(&d.0).ok()).collect();
        let skips = BTreeSet::new();
        let start_d = habits::parse_day(start).unwrap_or(now);
        let (streak, best) = if habit.counts_streak() { schedule::streaks(&sched, start_d, &set, &skips, now) } else { (0, 0) };
        let from = (now - chrono::Duration::days(29)).max(start_d);
        let expected = sched.expected(from, now);
        let rate30 = if expected > 0.0 { (set.range(from..=now).count() as f64 / expected).min(1.0) } else { 0.0 };
        sum_rate += rate30;
        if set.contains(&now) {
            done_today += 1;
        }
        total_all += set.len() as u32;
        members.push(serde_json::json!({
            "username": username,
            "name": display.clone().filter(|d| !d.is_empty()).unwrap_or_else(|| username.clone()),
            "me": *uid == u.id,
            "owner": Some(*uid) == owner,
            "joined": start,
            "total": set.len(),
            "last_done": set.iter().next_back().map(|d| habits::fmt(*d)),
            "streak": streak,
            "best": best,
            "rate30": rate30,
            "strength": schedule::strength(&sched, start_d, &set, &skips, now),
            "done_today": set.contains(&now),
        }));
    }
    let n = rows.len().max(1) as f64;
    Ok(Json(serde_json::json!({
        "is_owner": is_owner,
        "code": if is_owner { Some(code.clone()) } else { None },
        "goal": { "title": habit.title, "kind": habit.kind, "target": habit.target, "unit": habit.unit, "freq": habit.freq, "per_week": habit.per_week },
        "summary": { "members": rows.len(), "done_today": done_today, "avg_rate30": sum_rate / n, "total": total_all, "max_members": MAX_MEMBERS },
        "members": members,
    })))
}

/// Der Ersteller entfernt eine Person. Sie behält ihr eigenes Habit samt Einträgen, nur die Gruppe ist weg.
pub async fn remove_member(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path((id, username)): Path<(i64, String)>) -> AppResult<StatusCode> {
    let m = managed(&s, &u, id).await?;
    let target: Option<(i64, i64)> = sqlx::query_as("SELECT h.id, h.user_id FROM habits h JOIN users x ON x.id = h.user_id WHERE h.share_code = ? AND x.username = ?")
        .bind(&m.code)
        .bind(&username)
        .fetch_optional(&s.db)
        .await?;
    let Some((hid, uid)) = target else { return Err(AppError::NotFound("Diese Person ist nicht in der Gruppe.".into())) };
    if uid == u.id {
        return Err(AppError::BadRequest("Dich selbst entfernst du über Gruppe verlassen.".into()));
    }
    sqlx::query("UPDATE habits SET share_code = NULL WHERE id = ?").bind(hid).execute(&s.db).await?;
    sqlx::query("DELETE FROM cheers WHERE code = ? AND (from_user = ? OR to_user = ?)").bind(&m.code).bind(uid).bind(uid).execute(&s.db).await?;
    let _ = &m.habit;
    Ok(StatusCode::NO_CONTENT)
}

/// Neuer Einladungscode für alle Mitglieder. Der alte Code funktioniert danach nicht mehr.
pub async fn rotate_code(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<Json<serde_json::Value>> {
    let m = managed(&s, &u, id).await?;
    let new = crate::widget::new_key()?[..16].to_string();
    let mut tx = crate::state::begin_write(&s.db).await?;
    sqlx::query("UPDATE habits SET share_code = ? WHERE share_code = ?").bind(&new).bind(&m.code).execute(&mut *tx).await?;
    sqlx::query("UPDATE habit_groups SET code = ? WHERE code = ?").bind(&new).bind(&m.code).execute(&mut *tx).await?;
    sqlx::query("UPDATE cheers SET code = ? WHERE code = ?").bind(&new).bind(&m.code).execute(&mut *tx).await?;
    tx.commit().await?;
    Ok(Json(serde_json::json!({ "code": new })))
}
