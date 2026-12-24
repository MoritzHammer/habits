//! Datenpflege: Überblick, Abgleich-Status, Dubletten zusammenführen, Aufräumen, Einträge suchen und gesammelt ändern.

use std::collections::HashMap;

use axum::{
    extract::{Query, State},
    Extension, Json,
};
use chrono::Duration;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::SqlitePool;

use crate::{
    api::{invalidate_stats, is_admin, remove_calendar_event},
    auth::CurrentUser,
    error::{AppError, AppResult},
    habits::{self, NOTE_MAX},
    state::AppState,
};

const MAX_BULK: usize = 500;
const EXPORT_WARN_DAYS: f64 = 30.0;
const BACKUP_WARN_DAYS: f64 = 7.0;

/// Merkt sich einen Zeitpunkt (UTC) unter einem Schlüssel.
pub async fn touch_meta(db: &SqlitePool, key: &str) {
    if let Err(e) = sqlx::query("INSERT INTO app_meta (key, value) VALUES (?, datetime('now')) ON CONFLICT(key) DO UPDATE SET value = excluded.value")
        .bind(key)
        .execute(db)
        .await
    {
        tracing::warn!("app_meta {key} nicht gespeichert: {e}");
    }
}

/// Alter in Tagen seit dem gemerkten Zeitpunkt, `None` wenn nie.
async fn meta_age(db: &SqlitePool, key: &str) -> Option<f64> {
    sqlx::query_scalar::<_, f64>("SELECT julianday('now') - julianday(value) FROM app_meta WHERE key = ?").bind(key).fetch_optional(db).await.ok().flatten()
}

/// Neueste `.sqlite`-Datei im Backup-Ordner: Name und Alter in Tagen.
fn newest_backup_file(dir: &std::path::Path) -> Option<(String, f64)> {
    let mut best: Option<(String, std::time::SystemTime)> = None;
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !name.ends_with(".sqlite") {
            continue;
        }
        let Ok(t) = e.metadata().and_then(|m| m.modified()) else { continue };
        if best.as_ref().is_none_or(|(_, b)| t > *b) {
            best = Some((name, t));
        }
    }
    let (name, t) = best?;
    let days = std::time::SystemTime::now().duration_since(t).map(|d| d.as_secs_f64() / 86400.0).unwrap_or(0.0);
    Some((name, days))
}

fn age_text(days: f64) -> String {
    if days < 1.0 {
        "heute".into()
    } else {
        let d = days.floor() as i64;
        if d == 1 { "vor 1 Tag".into() } else { format!("vor {d} Tagen") }
    }
}

// ---------------------------------------------------------------- Überblick

pub async fn overview(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    let (habits_n, archived): (i64, i64) = sqlx::query_as("SELECT COUNT(*), COALESCE(SUM(archived), 0) FROM habits WHERE user_id = ?").bind(u.id).fetch_one(&s.db).await?;
    let (checks, notes, first, last): (i64, i64, Option<String>, Option<String>) = sqlx::query_as(
        "SELECT COUNT(*), COALESCE(SUM(c.note <> ''), 0), MIN(c.day), MAX(c.day) FROM checks c JOIN habits h ON h.id = c.habit_id WHERE h.user_id = ?",
    )
    .bind(u.id)
    .fetch_one(&s.db)
    .await?;
    let mut warnings: Vec<String> = Vec::new();
    let export_age = meta_age(&s.db, &format!("last_export:{}", u.id)).await;
    match export_age {
        None if checks > 0 => warnings.push("Du hast deine Daten noch nie exportiert.".into()),
        Some(a) if a > EXPORT_WARN_DAYS => warnings.push(format!("Der letzte Export ist {} her.", age_text(a).trim_start_matches("vor "))),
        _ => {}
    }
    let mut out = json!({
        "habits": habits_n, "archived": archived, "checks": checks, "notes": notes, "first_day": first, "last_day": last,
        "last_export": export_age.map(age_text), "admin": false, "warnings": warnings,
    });
    if is_admin(&s.config, &u) {
        let (pages, size): (i64, i64) = sqlx::query_as("SELECT (SELECT page_count FROM pragma_page_count), (SELECT page_size FROM pragma_page_size)").fetch_one(&s.db).await?;
        let app_age = meta_age(&s.db, "last_backup").await;
        let dir = s.config.backup_dir.clone();
        let file = dir.and_then(|d| newest_backup_file(&d));
        let newest = match (app_age, file.as_ref().map(|f| f.1)) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let o = out.as_object_mut().expect("object");
        o.insert("admin".into(), json!(true));
        o.insert("db_bytes".into(), json!(pages * size));
        o.insert("last_backup".into(), json!(newest.map(age_text)));
        o.insert("backup_dir_set".into(), json!(s.config.backup_dir.is_some()));
        o.insert("backup_file".into(), json!(file.map(|f| f.0)));
        let w = o.get_mut("warnings").and_then(|w| w.as_array_mut()).expect("array");
        match newest {
            None => w.push(json!("Es ist noch keine Sicherung der Datenbank bekannt. Richte das Backup-Skript ein (SETUP.md) und setze BACKUP_DIR.")),
            Some(a) if a > BACKUP_WARN_DAYS => w.push(json!(format!("Die letzte Sicherung ist {} her.", age_text(a).trim_start_matches("vor ")))),
            _ => {}
        }
    }
    Ok(Json(out))
}

// ---------------------------------------------------------------- Status der Abgleiche

pub async fn status(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    let radicale_set: bool = sqlx::query_scalar::<_, Option<String>>("SELECT caldav_url FROM users WHERE id = ?").bind(u.id).fetch_one(&s.db).await?.is_some_and(|x| !x.is_empty())
        || s.config.caldav_url.is_some();
    let counts: Vec<(String, i64)> = sqlx::query_as("SELECT sync_status, COUNT(*) FROM habits WHERE user_id = ? AND archived = 0 GROUP BY sync_status").bind(u.id).fetch_all(&s.db).await?;
    let errors: Vec<(i64, String, String, String)> = sqlx::query_as(
        "SELECT id, title, sync_status, COALESCE(sync_error, '') FROM habits WHERE user_id = ? AND archived = 0 AND sync_status IN ('error', 'nocal') ORDER BY title LIMIT 50",
    )
    .bind(u.id)
    .fetch_all(&s.db)
    .await?;
    // Adressen der Abos sind geheim und kommen nie in die Antwort.
    let subs: Vec<(i64, String, Option<String>, Option<String>)> = sqlx::query_as("SELECT id, label, synced_at, error FROM calendar_subs WHERE user_id = ? ORDER BY id").bind(u.id).fetch_all(&s.db).await?;
    let lib: Option<(Option<String>, Option<String>)> = sqlx::query_as("SELECT synced_at, error FROM library_links WHERE user_id = ?").bind(u.id).fetch_optional(&s.db).await?;
    let push: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM push_subs WHERE user_id = ?").bind(u.id).fetch_one(&s.db).await?;
    let clip = |t: String| t.chars().take(160).collect::<String>();
    Ok(Json(json!({
        "radicale": {
            "configured": radicale_set,
            "counts": counts.into_iter().collect::<HashMap<_, _>>(),
            "errors": errors.into_iter().map(|(id, title, st, e)| json!({ "id": id, "title": title, "status": st, "error": clip(e) })).collect::<Vec<_>>(),
        },
        "subs": subs.into_iter().map(|(id, label, at, e)| json!({ "id": id, "label": label, "synced_at": at, "error": e.map(clip) })).collect::<Vec<_>>(),
        "library": lib.map(|(at, e)| json!({ "synced_at": at, "error": e.map(clip) })),
        "ntfy": { "server": s.config.ntfy_url.is_some() },
        "push_devices": push,
    })))
}

// ---------------------------------------------------------------- Dubletten und Zusammenführen

fn norm_title(t: &str) -> String {
    t.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect()
}

#[derive(sqlx::FromRow)]
struct HabitStat {
    id: i64,
    title: String,
    archived: bool,
    shared: bool,
    checks: i64,
    first_day: Option<String>,
    last_day: Option<String>,
}

async fn habit_stats(db: &SqlitePool, user_id: i64) -> AppResult<Vec<HabitStat>> {
    Ok(sqlx::query_as(
        "SELECT h.id, h.title, h.archived, (h.share_code IS NOT NULL AND h.share_code <> '') AS shared,
                (SELECT COUNT(*) FROM checks c WHERE c.habit_id = h.id) AS checks,
                (SELECT MIN(day) FROM checks c WHERE c.habit_id = h.id) AS first_day,
                (SELECT MAX(day) FROM checks c WHERE c.habit_id = h.id) AS last_day
         FROM habits h WHERE h.user_id = ? ORDER BY h.archived, h.sort, h.id",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?)
}

pub async fn duplicates(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    let all = habit_stats(&s.db, u.id).await?;
    let mut groups: Vec<(String, Vec<&HabitStat>)> = Vec::new();
    for h in &all {
        let key = norm_title(&h.title);
        if key.is_empty() {
            continue;
        }
        match groups.iter_mut().find(|(k, _)| *k == key) {
            Some((_, v)) => v.push(h),
            None => groups.push((key, vec![h])),
        }
    }
    let list: Vec<Value> = groups
        .into_iter()
        .filter(|(_, v)| v.len() > 1)
        .map(|(_, v)| json!(v.into_iter().map(|h| json!({ "id": h.id, "title": h.title, "archived": h.archived, "shared": h.shared, "checks": h.checks, "first_day": h.first_day, "last_day": h.last_day })).collect::<Vec<_>>()))
        .collect();
    Ok(Json(json!({ "groups": list, "habits": all.iter().map(|h| json!({ "id": h.id, "title": h.title, "archived": h.archived, "shared": h.shared, "checks": h.checks })).collect::<Vec<_>>() })))
}

#[derive(Deserialize)]
pub struct MergeBody {
    from_id: i64,
    into_id: i64,
}

fn rank(status: &str) -> i32 {
    match status {
        "done" => 3,
        "part" => 2,
        "skip" => 1,
        _ => 0,
    }
}

fn join_notes(keep: &str, other: &str) -> String {
    let (keep, other) = (keep.trim(), other.trim());
    if other.is_empty() || keep.contains(other) {
        keep.to_string()
    } else if keep.is_empty() {
        other.to_string()
    } else {
        format!("{keep}\n{other}").chars().take(NOTE_MAX).collect()
    }
}

#[derive(sqlx::FromRow, Clone)]
struct FullCheck {
    day: String,
    status: String,
    value: Option<f64>,
    note: String,
    level: String,
    effort: Option<i64>,
    steps_done: String,
}

/// Legt zwei Habits zusammen: Einträge, Pausen und Nachträge wandern ins Ziel, das andere Habit wird gelöscht.
/// Am selben Tag gewinnt der bessere Status (erledigt vor teilweise vor übersprungen), Notizen werden verbunden.
pub async fn merge(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(b): Json<MergeBody>) -> AppResult<Json<Value>> {
    if b.from_id == b.into_id {
        return Err(AppError::BadRequest("Wähle zwei verschiedene Habits.".into()));
    }
    let from = habits::get_habit(&s.db, u.id, b.from_id).await?;
    let into = habits::get_habit(&s.db, u.id, b.into_id).await?;
    let shared: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM habits WHERE id IN (?, ?) AND share_code IS NOT NULL AND share_code <> ''").bind(from.id).bind(into.id).fetch_one(&s.db).await?;
    if shared > 0 {
        return Err(AppError::BadRequest("Gemeinsame Habits lassen sich nicht zusammenführen. Verlasse die Gruppe zuerst.".into()));
    }
    let mut tx = crate::state::begin_write(&s.db).await?;
    let rows: Vec<FullCheck> = sqlx::query_as("SELECT day, status, value, note, level, effort, steps_done FROM checks WHERE habit_id = ?").bind(from.id).fetch_all(&mut *tx).await?;
    let (mut moved, mut merged) = (0u32, 0u32);
    for r in rows {
        let target: Option<FullCheck> = sqlx::query_as("SELECT day, status, value, note, level, effort, steps_done FROM checks WHERE habit_id = ? AND day = ?").bind(into.id).bind(&r.day).fetch_optional(&mut *tx).await?;
        match target {
            None => {
                sqlx::query("UPDATE checks SET habit_id = ? WHERE habit_id = ? AND day = ?").bind(into.id).bind(from.id).bind(&r.day).execute(&mut *tx).await?;
                moved += 1;
            }
            Some(t) => {
                let better = rank(&r.status) > rank(&t.status);
                let note = if better { join_notes(&r.note, &t.note) } else { join_notes(&t.note, &r.note) };
                let win = if better { &r } else { &t };
                sqlx::query("UPDATE checks SET status = ?, value = ?, note = ?, level = ?, effort = ?, steps_done = ? WHERE habit_id = ? AND day = ?")
                    .bind(&win.status)
                    .bind(win.value)
                    .bind(note)
                    .bind(&win.level)
                    .bind(win.effort)
                    .bind(&win.steps_done)
                    .bind(into.id)
                    .bind(&r.day)
                    .execute(&mut *tx)
                    .await?;
                merged += 1;
            }
        }
    }
    sqlx::query("UPDATE pauses SET habit_id = ? WHERE habit_id = ?").bind(into.id).bind(from.id).execute(&mut *tx).await?;
    sqlx::query("UPDATE habit_backfills SET habit_id = ? WHERE habit_id = ?").bind(into.id).bind(from.id).execute(&mut *tx).await?;
    sqlx::query("UPDATE habits SET after_id = NULL WHERE id = ? AND after_id = ?").bind(into.id).bind(from.id).execute(&mut *tx).await?;
    sqlx::query("UPDATE habits SET after_id = ? WHERE after_id = ? AND id <> ? AND user_id = ?").bind(into.id).bind(from.id).bind(into.id).bind(u.id).execute(&mut *tx).await?;
    // Das früheste Startdatum bleibt, damit alte Einträge nicht vor dem Start liegen.
    if from.start_date < into.start_date {
        sqlx::query("UPDATE habits SET start_date = ? WHERE id = ?").bind(&from.start_date).bind(into.id).execute(&mut *tx).await?;
    }
    sqlx::query("DELETE FROM habits WHERE id = ? AND user_id = ?").bind(from.id).bind(u.id).execute(&mut *tx).await?;
    tx.commit().await?;
    invalidate_stats(&s, u.id).await;
    remove_calendar_event(&s, &u, from.uid, from.title);
    Ok(Json(json!({ "moved": moved, "merged": merged, "into": into.id })))
}

// ---------------------------------------------------------------- Aufräumen

async fn idle_archived(db: &SqlitePool, user_id: i64) -> AppResult<Vec<(i64, String, Option<String>, i64)>> {
    let cutoff = habits::fmt(habits::today() - Duration::days(365));
    Ok(sqlx::query_as(
        "SELECT h.id, h.title, (SELECT MAX(day) FROM checks c WHERE c.habit_id = h.id) AS last_day, (SELECT COUNT(*) FROM checks c WHERE c.habit_id = h.id)
         FROM habits h WHERE h.user_id = ? AND h.archived = 1 AND COALESCE((SELECT MAX(day) FROM checks c WHERE c.habit_id = h.id), '') < ?
           AND (h.share_code IS NULL OR h.share_code = '') ORDER BY h.title",
    )
    .bind(user_id)
    .bind(cutoff)
    .fetch_all(db)
    .await?)
}

async fn never_used(db: &SqlitePool, user_id: i64) -> AppResult<Vec<(i64, String)>> {
    Ok(sqlx::query_as(
        "SELECT h.id, h.title FROM habits h WHERE h.user_id = ? AND h.archived = 0 AND h.created_at < datetime('now', '-30 days')
           AND NOT EXISTS (SELECT 1 FROM checks c WHERE c.habit_id = h.id) AND NOT EXISTS (SELECT 1 FROM habit_backfills b WHERE b.habit_id = h.id) ORDER BY h.title",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?)
}

async fn empty_categories(db: &SqlitePool, user_id: i64) -> AppResult<Vec<(i64, String)>> {
    Ok(sqlx::query_as("SELECT c.id, c.name FROM categories c WHERE c.user_id = ? AND NOT EXISTS (SELECT 1 FROM habits h WHERE h.category_id = c.id) ORDER BY c.name").bind(user_id).fetch_all(db).await?)
}

async fn empty_goals(db: &SqlitePool, user_id: i64) -> AppResult<Vec<(i64, String)>> {
    Ok(sqlx::query_as(
        "SELECT g.id, g.title FROM goals g WHERE g.user_id = ? AND NOT EXISTS (SELECT 1 FROM habits h WHERE h.goal_id = g.id)
           AND NOT EXISTS (SELECT 1 FROM goal_values v WHERE v.goal_id = g.id) ORDER BY g.title",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?)
}

async fn stale_tokens(db: &SqlitePool, user_id: i64) -> AppResult<Vec<(i64, String, Option<String>)>> {
    Ok(sqlx::query_as(
        "SELECT id, name, last_used FROM api_tokens WHERE user_id = ?
           AND ((last_used IS NULL AND created_at < datetime('now', '-30 days')) OR (last_used IS NOT NULL AND last_used < datetime('now', '-180 days'))) ORDER BY id",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?)
}

async fn old_push_log(db: &SqlitePool, user_id: i64) -> AppResult<i64> {
    let cutoff = habits::fmt(habits::today() - Duration::days(60));
    Ok(sqlx::query_scalar("SELECT COUNT(*) FROM push_log p JOIN habits h ON h.id = p.habit_id WHERE h.user_id = ? AND p.day < ?").bind(user_id).bind(cutoff).fetch_one(db).await?)
}

pub async fn cleanup_list(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    let item = |id: i64, title: String, hint: String| json!({ "id": id, "title": title, "hint": hint });
    Ok(Json(json!({
        "idle_archived": idle_archived(&s.db, u.id).await?.into_iter().map(|(id, t, last, n)| item(id, t, match last { Some(d) => format!("{n} Einträge, zuletzt {d}"), None => "keine Einträge".into() })).collect::<Vec<_>>(),
        "never_used": never_used(&s.db, u.id).await?.into_iter().map(|(id, t)| item(id, t, "seit über 30 Tagen ohne Eintrag".into())).collect::<Vec<_>>(),
        "empty_categories": empty_categories(&s.db, u.id).await?.into_iter().map(|(id, t)| item(id, t, "ohne Habits".into())).collect::<Vec<_>>(),
        "empty_goals": empty_goals(&s.db, u.id).await?.into_iter().map(|(id, t)| item(id, t, "ohne Habits und Messwerte".into())).collect::<Vec<_>>(),
        "stale_tokens": stale_tokens(&s.db, u.id).await?.into_iter().map(|(id, t, last)| item(id, t, match last { Some(d) => format!("zuletzt benutzt {d}"), None => "nie benutzt".into() })).collect::<Vec<_>>(),
        "push_log": old_push_log(&s.db, u.id).await?,
    })))
}

#[derive(Deserialize)]
pub struct CleanupBody {
    kind: String,
    #[serde(default)]
    ids: Vec<i64>,
}

/// Führt eine Aufräum-Aktion aus. Der Server prüft die Bedingung selbst noch einmal, nur Treffer der Liste werden angefasst.
pub async fn cleanup_run(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(b): Json<CleanupBody>) -> AppResult<Json<Value>> {
    let want = |id: &i64| b.ids.contains(id);
    let mut n = 0u64;
    match b.kind.as_str() {
        "idle_archived" => {
            for (id, _, _, _) in idle_archived(&s.db, u.id).await?.into_iter().filter(|x| want(&x.0)) {
                let h = habits::get_habit(&s.db, u.id, id).await?;
                n += sqlx::query("DELETE FROM habits WHERE id = ? AND user_id = ?").bind(id).bind(u.id).execute(&s.db).await?.rows_affected();
                remove_calendar_event(&s, &u, h.uid, h.title);
            }
        }
        "never_used" => {
            for (id, _) in never_used(&s.db, u.id).await?.into_iter().filter(|x| want(&x.0)) {
                n += sqlx::query("UPDATE habits SET archived = 1 WHERE id = ? AND user_id = ?").bind(id).bind(u.id).execute(&s.db).await?.rows_affected();
            }
        }
        "empty_categories" => {
            for (id, _) in empty_categories(&s.db, u.id).await?.into_iter().filter(|x| want(&x.0)) {
                n += sqlx::query("DELETE FROM categories WHERE id = ? AND user_id = ?").bind(id).bind(u.id).execute(&s.db).await?.rows_affected();
            }
        }
        "empty_goals" => {
            for (id, _) in empty_goals(&s.db, u.id).await?.into_iter().filter(|x| want(&x.0)) {
                n += sqlx::query("DELETE FROM goals WHERE id = ? AND user_id = ?").bind(id).bind(u.id).execute(&s.db).await?.rows_affected();
            }
        }
        "stale_tokens" => {
            for (id, _, _) in stale_tokens(&s.db, u.id).await?.into_iter().filter(|x| want(&x.0)) {
                n += sqlx::query("DELETE FROM api_tokens WHERE id = ? AND user_id = ?").bind(id).bind(u.id).execute(&s.db).await?.rows_affected();
            }
        }
        "push_log" => {
            let cutoff = habits::fmt(habits::today() - Duration::days(60));
            n = sqlx::query("DELETE FROM push_log WHERE day < ? AND habit_id IN (SELECT id FROM habits WHERE user_id = ?)").bind(cutoff).bind(u.id).execute(&s.db).await?.rows_affected();
        }
        _ => return Err(AppError::BadRequest("Unbekannte Aufräum-Art.".into())),
    }
    invalidate_stats(&s, u.id).await;
    Ok(Json(json!({ "affected": n })))
}

// ---------------------------------------------------------------- Einträge suchen und gesammelt ändern

#[derive(Deserialize)]
pub struct EntryQuery {
    habit: Option<i64>,
    from: Option<String>,
    to: Option<String>,
    status: Option<String>,
    q: Option<String>,
    /// 1: nur mit Notiz
    note: Option<u8>,
    limit: Option<i64>,
    offset: Option<i64>,
}

pub async fn entries(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Query(q): Query<EntryQuery>) -> AppResult<Json<Value>> {
    for d in [&q.from, &q.to].into_iter().flatten().filter(|d| !d.is_empty()) {
        habits::parse_day(d)?;
    }
    if let Some(st) = q.status.as_deref().filter(|x| !x.is_empty()) {
        if !["done", "part", "skip", "none"].contains(&st) {
            return Err(AppError::BadRequest("Unbekannter Status.".into()));
        }
    }
    let like = q.q.as_deref().map(str::trim).filter(|x| !x.is_empty()).map(|x| format!("%{}%", x.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")));
    let filter = "h.user_id = ?1 AND (?2 IS NULL OR c.habit_id = ?2) AND (?3 IS NULL OR c.day >= ?3) AND (?4 IS NULL OR c.day <= ?4)
        AND (?5 IS NULL OR c.status = ?5) AND (?6 IS NULL OR c.note LIKE ?6 ESCAPE '\\' OR h.title LIKE ?6 ESCAPE '\\') AND (?7 = 0 OR c.note <> '')";
    let nz = |o: &Option<String>| o.clone().filter(|x| !x.is_empty());
    let total: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT COUNT(*) FROM checks c JOIN habits h ON h.id = c.habit_id WHERE {filter}")))
        .bind(u.id)
        .bind(q.habit)
        .bind(nz(&q.from))
        .bind(nz(&q.to))
        .bind(nz(&q.status))
        .bind(like.clone())
        .bind(i64::from(q.note.unwrap_or(0)))
        .fetch_one(&s.db)
        .await?;
    let rows: Vec<(i64, String, String, String, Option<f64>, String, Option<i64>)> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT c.habit_id, h.title, c.day, c.status, c.value, c.note, c.effort FROM checks c JOIN habits h ON h.id = c.habit_id WHERE {filter}
         ORDER BY c.day DESC, h.title LIMIT ?8 OFFSET ?9"
    )))
    .bind(u.id)
    .bind(q.habit)
    .bind(nz(&q.from))
    .bind(nz(&q.to))
    .bind(nz(&q.status))
    .bind(like)
    .bind(i64::from(q.note.unwrap_or(0)))
    .bind(q.limit.unwrap_or(100).clamp(1, MAX_BULK as i64))
    .bind(q.offset.unwrap_or(0).max(0))
    .fetch_all(&s.db)
    .await?;
    let items: Vec<Value> = rows.into_iter().map(|(habit_id, title, day, status, value, note, effort)| json!({ "habit_id": habit_id, "title": title, "day": day, "status": status, "value": value, "note": note, "effort": effort })).collect();
    Ok(Json(json!({ "total": total, "items": items })))
}

#[derive(Deserialize)]
pub struct EntryRef {
    habit_id: i64,
    day: String,
}

#[derive(Deserialize)]
pub struct BulkBody {
    items: Vec<EntryRef>,
    /// delete | status | shift | clear_note
    action: String,
    status: Option<String>,
    days: Option<i64>,
}

pub async fn entries_bulk(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(b): Json<BulkBody>) -> AppResult<Json<Value>> {
    if b.items.is_empty() || b.items.len() > MAX_BULK {
        return Err(AppError::BadRequest(format!("Wähle 1 bis {MAX_BULK} Einträge.")));
    }
    let mut items: Vec<(i64, chrono::NaiveDate)> = Vec::with_capacity(b.items.len());
    for it in &b.items {
        items.push((it.habit_id, habits::parse_day(&it.day)?));
    }
    let shift = b.days.unwrap_or(0);
    match b.action.as_str() {
        "delete" | "clear_note" => {}
        "status" => {
            if !b.status.as_deref().is_some_and(|x| ["done", "part", "skip", "none"].contains(&x)) {
                return Err(AppError::BadRequest("Unbekannter Status.".into()));
            }
        }
        "shift" => {
            if shift == 0 || shift.abs() > 31 {
                return Err(AppError::BadRequest("Verschiebung: 1 bis 31 Tage, vor oder zurück.".into()));
            }
            // Beim Verschieben nach vorn von hinten anfangen, nach hinten von vorn, damit Einträge der Auswahl sich nicht gegenseitig im Weg sind.
            items.sort_by_key(|(_, d)| *d);
            if shift > 0 {
                items.reverse();
            }
        }
        _ => return Err(AppError::BadRequest("Unbekannte Aktion.".into())),
    }
    let limit = habits::today() + Duration::days(1);
    let (mut done, mut skipped) = (0u64, 0u64);
    let mut tx = crate::state::begin_write(&s.db).await?;
    for (habit_id, day) in items {
        let d = habits::fmt(day);
        // Nur eigene Habits: Fremde IDs treffen keine Zeile.
        let own = "habit_id = ? AND day = ? AND habit_id IN (SELECT id FROM habits WHERE user_id = ?)";
        let n = match b.action.as_str() {
            "delete" => sqlx::query(sqlx::AssertSqlSafe(format!("DELETE FROM checks WHERE {own}"))).bind(habit_id).bind(&d).bind(u.id).execute(&mut *tx).await?.rows_affected(),
            "clear_note" => sqlx::query(sqlx::AssertSqlSafe(format!("UPDATE checks SET note = '' WHERE {own}"))).bind(habit_id).bind(&d).bind(u.id).execute(&mut *tx).await?.rows_affected(),
            "status" => sqlx::query(sqlx::AssertSqlSafe(format!("UPDATE checks SET status = ? WHERE {own}"))).bind(b.status.as_deref()).bind(habit_id).bind(&d).bind(u.id).execute(&mut *tx).await?.rows_affected(),
            _ => {
                let target = day + Duration::days(shift);
                if target > limit || target < chrono::NaiveDate::from_ymd_opt(2000, 1, 1).expect("date") {
                    0
                } else {
                    sqlx::query(sqlx::AssertSqlSafe(format!("UPDATE OR IGNORE checks SET day = ? WHERE {own}"))).bind(habits::fmt(target)).bind(habit_id).bind(&d).bind(u.id).execute(&mut *tx).await?.rows_affected()
                }
            }
        };
        if n > 0 {
            done += n;
        } else {
            skipped += 1;
        }
    }
    tx.commit().await?;
    invalidate_stats(&s, u.id).await;
    Ok(Json(json!({ "changed": done, "skipped": skipped })))
}
