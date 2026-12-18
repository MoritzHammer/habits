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
        after_id: None,
    };
    let id = habits::insert_habit(&s.db, u.id, &input, &habits::fmt(habits::today())).await?;
    sqlx::query("UPDATE habits SET share_code = ? WHERE id = ?").bind(&code).bind(id).execute(&s.db).await?;
    Ok((StatusCode::CREATED, Json(habits::get_habit(&s.db, u.id, id).await?)))
}

#[derive(Serialize)]
pub struct Member {
    name: String,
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
        let (streak, _) = schedule::streaks(&sched, start, &set, &skips, now);
        out.push(Member {
            name: display.filter(|d| !d.is_empty()).unwrap_or(username),
            me: uid == u.id,
            done_today: set.contains(&now),
            streak,
            strength: schedule::strength(&sched, start, &set, &skips, now),
        });
    }
    Ok(Json(out))
}
