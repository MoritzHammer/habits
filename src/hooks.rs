//! Access tokens for automations (Home Assistant, iOS Shortcuts, scripts) that tick habits off.
//! A token can only list habit names and write entries, nothing else. Only its SHA-256 hash is stored.

use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderMap, StatusCode},
    Extension, Json,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::{
    auth::CurrentUser,
    error::{AppError, AppResult},
    habits::{self, CheckChange, Habit},
    state::AppState,
};

const MAX_TOKENS: i64 = 20;

fn hash(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

#[derive(Serialize, sqlx::FromRow)]
pub struct TokenRow {
    id: i64,
    name: String,
    created_at: String,
    last_used: Option<String>,
}

pub async fn list(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Vec<TokenRow>>> {
    Ok(Json(sqlx::query_as("SELECT id, name, created_at, last_used FROM api_tokens WHERE user_id = ? ORDER BY id").bind(u.id).fetch_all(&s.db).await?))
}

#[derive(Deserialize)]
pub struct NewToken {
    name: String,
}

/// The token itself is returned exactly once.
pub async fn create(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<NewToken>) -> AppResult<(StatusCode, Json<Value>)> {
    let name: String = i.name.trim().chars().take(40).collect();
    if name.is_empty() {
        return Err(AppError::BadRequest("Der Name fehlt.".into()));
    }
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM api_tokens WHERE user_id = ?").bind(u.id).fetch_one(&s.db).await?;
    if n >= MAX_TOKENS {
        return Err(AppError::BadRequest("Es sind höchstens 20 Schlüssel möglich.".into()));
    }
    let token = format!("hbt_{}", crate::widget::new_key()?);
    let id: i64 = sqlx::query_scalar("INSERT INTO api_tokens (user_id, name, token_hash) VALUES (?, ?, ?) RETURNING id")
        .bind(u.id)
        .bind(&name)
        .bind(hash(&token))
        .fetch_one(&s.db)
        .await?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id, "name": name, "token": token }))))
}

pub async fn delete(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<StatusCode> {
    sqlx::query("DELETE FROM api_tokens WHERE id = ? AND user_id = ?").bind(id).bind(u.id).execute(&s.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) async fn user_for_token(s: &AppState, headers: &HeaderMap) -> AppResult<i64> {
    let bearer = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|t| t.starts_with("hbt_") && t.len() < 100);
    let Some(token) = bearer else { return Err(AppError::Unauthorized("Authorization: Bearer <Schlüssel> fehlt.".into())) };
    let row: Option<(i64, i64)> = sqlx::query_as("SELECT id, user_id FROM api_tokens WHERE token_hash = ?").bind(hash(token)).fetch_optional(&s.db).await?;
    let Some((id, user_id)) = row else { return Err(AppError::Unauthorized("Der Schlüssel ist ungültig.".into())) };
    if let Err(e) = sqlx::query("UPDATE api_tokens SET last_used = datetime('now') WHERE id = ?").bind(id).execute(&s.db).await {
        tracing::warn!("last_used nicht gespeichert: {e}");
    }
    Ok(user_id)
}

#[derive(Deserialize)]
pub struct ListQuery {
    /// Nur offene Habits (heute noch zu erledigen).
    open: Option<bool>,
    date: Option<String>,
    /// Nur dieses Habit (Name oder Id), z. B. für "Apps erst nach dem Gym": `open` im Ergebnis ist dann 0 oder 1.
    habit: Option<String>,
}

/// Habits des Tages für Kurzbefehle: Id, Titel, Zustand und ein fertiges `label` für "Aus Liste wählen".
/// Mit `?open=true` nur die offenen. Die Reihenfolge ist die der App.
pub async fn hook_list(State(s): State<AppState>, headers: HeaderMap, Query(q): Query<ListQuery>) -> AppResult<Json<Value>> {
    let user_id = user_for_token(&s, &headers).await?;
    let date = habits::checked_day(q.date.as_deref())?;
    let view = habits::today_view(&s.db, user_id, date).await?;
    let only_open = q.open.unwrap_or(false);
    let only_id = match q.habit.as_deref().filter(|h| !h.trim().is_empty()) {
        Some(h) => Some(find(&s, user_id, &Value::String(h.to_string())).await?.id),
        None => None,
    };
    let (open, total) = match only_id {
        Some(id) => (view.items.iter().filter(|it| it.habit.id == id && it.open).count() as u32, 1),
        None => (view.summary.open, view.summary.total),
    };
    let list: Vec<Value> = view
        .items
        .iter()
        .filter(|it| only_id.is_none_or(|id| it.habit.id == id))
        .filter(|it| !only_open || it.open)
        .map(|it| {
            let h = &it.habit;
            let state = if it.done { "erledigt" } else if it.skipped || it.paused { "pausiert" } else { "offen" };
            json!({
                "id": h.id, "title": h.title, "icon": h.icon, "kind": h.kind, "target": h.target, "unit": h.unit,
                "done": it.done, "open": it.open, "value": it.value, "streak": it.streak,
                "reminder_time": h.reminder_time, "reminder_extra": h.reminder_extra, "reminder_days": h.reminder_days, "remind_via": h.remind_via,
                "label": format!("{}{} ({state})", if h.icon.is_empty() { String::new() } else { format!("{} ", h.icon) }, h.title),
            })
        })
        .collect();
    Ok(Json(json!({
        "date": habits::fmt(date), "day_type": view.day_type.name,
        "open": open, "total": total, "habits": list,
    })))
}

/// Alles erledigt: hakt alle heute offenen Habits ohne Zahl ab (Siri: "Alles erledigt").
pub async fn hook_all(State(s): State<AppState>, headers: HeaderMap) -> AppResult<Json<Value>> {
    let user_id = user_for_token(&s, &headers).await?;
    let date = habits::checked_day(None)?;
    let view = habits::today_view(&s.db, user_id, date).await?;
    let mut n = 0;
    for it in view.items.iter().filter(|it| it.open && it.habit.kind != "count") {
        habits::apply_check(&s.db, &it.habit, date, CheckChange { done: true, skip: false, value: None, note: None, minimal: false, effort: None, steps_done: None }).await?;
        n += 1;
    }
    let after = habits::today_view(&s.db, user_id, date).await?;
    Ok(Json(json!({ "ok": true, "checked": n, "open_today": after.summary.open })))
}

#[derive(Deserialize)]
pub struct HookInput {
    /// Id or title (case insensitive, a unique partial match also works).
    habit: Value,
    date: Option<String>,
    /// Default is true. false clears the entry.
    done: Option<bool>,
    skip: Option<bool>,
    value: Option<f64>,
    /// Zahl-Habits: addiert zum heutigen Wert (statt ihn zu setzen). Ohne Zahl (`true`) ist es +1. Ignoriert, wenn `value` gesetzt ist.
    increment: Option<Value>,
    note: Option<String>,
    /// Nur die Minimalversion geschafft.
    minimal: Option<bool>,
}

pub(crate) async fn find(s: &AppState, user_id: i64, key: &Value) -> AppResult<Habit> {
    let list = habits::list_habits(&s.db, user_id, false).await?;
    let found = match key {
        Value::Number(n) => n.as_i64().and_then(|id| list.iter().find(|h| h.id == id)),
        Value::String(t) => {
            let t = t.trim().to_lowercase();
            // Genauer Titel, sonst Id, sonst ein eindeutiger Treffer, der den Text enthält oder darin vorkommt (Siri hört selten genau).
            let fuzzy = || {
                let hits: Vec<&Habit> = list.iter().filter(|h| { let n = h.title.to_lowercase(); !t.is_empty() && (n.contains(&t) || t.contains(&n)) }).collect();
                (hits.len() == 1).then(|| hits[0])
            };
            list.iter().find(|h| h.title.to_lowercase() == t).or_else(|| t.parse::<i64>().ok().and_then(|id| list.iter().find(|h| h.id == id))).or_else(fuzzy)
        }
        _ => None,
    };
    found.cloned().ok_or_else(|| AppError::NotFound("Habit nicht gefunden.".into()))
}

/// Ticks a habit off (or sets a value, skips, clears) with a token instead of a login.
pub async fn hook_check(State(s): State<AppState>, headers: HeaderMap, Json(i): Json<HookInput>) -> AppResult<Json<Value>> {
    let user_id = user_for_token(&s, &headers).await?;
    let habit = find(&s, user_id, &i.habit).await?;
    let date = habits::checked_day(i.date.as_deref())?;
    let skip = i.skip.unwrap_or(false);
    let mut value = i.value;
    if value.is_none() && habit.kind == "count" && !skip {
        let step = match &i.increment {
            Some(Value::Number(n)) => n.as_f64(),
            Some(Value::Bool(true)) => Some(1.0),
            _ => None,
        };
        if let Some(step) = step {
            if !step.is_finite() || step.abs() > 1_000_000.0 {
                return Err(AppError::BadRequest("Ungültiger Wert für increment.".into()));
            }
            let old: Option<Option<f64>> = sqlx::query_scalar("SELECT value FROM checks WHERE habit_id = ? AND day = ?").bind(habit.id).bind(habits::fmt(date)).fetch_optional(&s.db).await?;
            value = Some((old.flatten().unwrap_or(0.0) + step).max(0.0));
        }
    }
    let done = !skip && i.done.unwrap_or(value.is_none());
    habits::apply_check(&s.db, &habit, date, CheckChange { done, skip, value, note: i.note, minimal: i.minimal.unwrap_or(false), effort: None, steps_done: None }).await?;
    let view = habits::today_view(&s.db, user_id, date).await?;
    let item = view.items.iter().find(|it| it.habit.id == habit.id);
    Ok(Json(json!({
        "ok": true,
        "habit": habit.title,
        "date": habits::fmt(date),
        "done": item.is_some_and(|it| it.done),
        "streak": item.map(|it| it.streak),
        "value": item.map(|it| it.value),
        "open_today": view.summary.open,
    })))
}
