//! Month calendar, export (JSON, CSV) and import of habits and their entries.

use std::collections::{BTreeMap, HashMap};

use axum::{
    extract::{Query, State},
    http::{header, HeaderValue},
    response::{IntoResponse, Response},
    Extension, Json,
};
use chrono::{Datelike, Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{
    api::spawn_sync,
    auth::CurrentUser,
    error::{AppError, AppResult},
    habits::{self, HabitInput, NOTE_MAX},
    state::AppState,
};

const MAX_HABITS: usize = 200;
const MAX_CHECKS: usize = 50_000;

// ---------------------------------------------------------------- Kalender

#[derive(Deserialize)]
pub struct CalendarQuery {
    /// `JJJJ-MM`, default is the current month.
    month: Option<String>,
    habit: Option<i64>,
}

#[derive(Serialize, Default)]
struct DayCell {
    done: u32,
    part: u32,
    skip: u32,
    note: bool,
    value: Option<f64>,
}

#[derive(sqlx::FromRow)]
struct CalRow {
    habit_id: i64,
    day: String,
    status: String,
    value: Option<f64>,
    note: String,
}

fn parse_month(s: Option<&str>) -> AppResult<NaiveDate> {
    let Some(s) = s else {
        return Ok(habits::today().with_day(1).unwrap_or_else(habits::today));
    };
    NaiveDate::parse_from_str(&format!("{s}-01"), "%Y-%m-%d")
        .ok()
        .filter(|d| d.year() >= 2000 && d.year() <= habits::today().year() + 1)
        .ok_or_else(|| AppError::BadRequest("Monat im Format JJJJ-MM erwartet.".into()))
}

/// Entries of one month, either summed over all active habits or for a single habit.
pub async fn calendar(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Query(q): Query<CalendarQuery>) -> AppResult<Json<Value>> {
    let first = parse_month(q.month.as_deref())?;
    let next = if first.month() == 12 { NaiveDate::from_ymd_opt(first.year() + 1, 1, 1) } else { NaiveDate::from_ymd_opt(first.year(), first.month() + 1, 1) }
        .ok_or_else(|| AppError::BadRequest("Ungültiger Monat.".into()))?;
    let last = next - Duration::days(1);
    if let Some(id) = q.habit {
        habits::get_habit(&s.db, u.id, id).await?;
    }
    let rows: Vec<CalRow> = sqlx::query_as(
        "SELECT c.habit_id, c.day, c.status, c.value, c.note FROM checks c JOIN habits h ON h.id = c.habit_id
         WHERE h.user_id = ? AND c.day >= ? AND c.day <= ? AND ((? IS NOT NULL AND c.habit_id = ?) OR (? IS NULL AND h.archived = 0))",
    )
    .bind(u.id)
    .bind(habits::fmt(first))
    .bind(habits::fmt(last))
    .bind(q.habit)
    .bind(q.habit)
    .bind(q.habit)
    .fetch_all(&s.db)
    .await?;
    let mut days: BTreeMap<String, DayCell> = BTreeMap::new();
    for r in rows {
        let cell = days.entry(r.day).or_default();
        match r.status.as_str() {
            "done" => cell.done += 1,
            "part" => cell.part += 1,
            "skip" => cell.skip += 1,
            _ => {}
        }
        if !r.note.is_empty() {
            cell.note = true;
        }
        if q.habit == Some(r.habit_id) {
            cell.value = r.value;
        }
    }
    let active = habits::list_habits(&s.db, u.id, false).await?.len();
    Ok(Json(json!({
        "month": first.format("%Y-%m").to_string(),
        "first_weekday": first.weekday().num_days_from_monday(),
        "days_in_month": last.day(),
        "habits": if q.habit.is_some() { 1 } else { active },
        "days": days,
    })))
}

// ---------------------------------------------------------------- Export und Import

#[derive(Serialize, Deserialize, Clone)]
struct ExportCheck {
    day: String,
    #[serde(default = "done")]
    status: String,
    value: Option<f64>,
    #[serde(default)]
    note: String,
}

fn done() -> String {
    "done".into()
}

#[derive(Serialize, Deserialize)]
struct ExportHabit {
    #[serde(flatten)]
    input: HabitFields,
    start_date: Option<String>,
    /// Category and goal travel by name.
    category: Option<String>,
    goal: Option<String>,
    #[serde(default)]
    checks: Vec<ExportCheck>,
}

#[derive(Serialize, Deserialize)]
struct ExportWindow {
    day_type: String,
    from: String,
    #[serde(default)]
    to: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct HabitFields {
    title: String,
    #[serde(default)]
    icon: String,
    #[serde(default = "blue")]
    color: String,
    #[serde(default = "daily")]
    freq: String,
    #[serde(default = "one")]
    per_week: i64,
    #[serde(default = "all")]
    weekdays: i64,
    reminder_time: Option<String>,
    #[serde(default = "all")]
    reminder_days: i64,
    #[serde(default)]
    reminder_extra: String,
    #[serde(default)]
    reminder_lead: i64,
    #[serde(default)]
    archived: bool,
    #[serde(default = "check")]
    kind: String,
    #[serde(default = "onef")]
    target: f64,
    #[serde(default)]
    unit: String,
    /// Zeitfenster, der Tagestyp reist mit seinem Namen.
    #[serde(default)]
    windows: Vec<ExportWindow>,
    #[serde(default = "yes")]
    nudge: bool,
    #[serde(default = "build")]
    mode: String,
    #[serde(default)]
    minimal: String,
    #[serde(default)]
    minimal_target: Option<f64>,
    #[serde(default = "crate::habits::default_priority")]
    priority: String,
    #[serde(default)]
    interval_days: i64,
    #[serde(default)]
    end_date: Option<String>,
    #[serde(default)]
    steps: Vec<String>,
}

fn build() -> String {
    "build".into()
}

fn yes() -> bool {
    true
}

fn blue() -> String {
    "blue".into()
}
fn daily() -> String {
    "daily".into()
}
fn check() -> String {
    "check".into()
}
fn one() -> i64 {
    1
}
fn all() -> i64 {
    127
}
fn onef() -> f64 {
    1.0
}

#[derive(Deserialize)]
pub struct ExportQuery {
    format: Option<String>,
}

#[derive(sqlx::FromRow)]
struct ExportRow {
    habit_id: i64,
    day: String,
    status: String,
    value: Option<f64>,
    note: String,
}

/// Neutralises cells that a spreadsheet would run as a formula.
fn csv_cell(v: &str) -> String {
    let v = if v.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{v}") } else { v.to_string() };
    if v.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", v.replace('"', "\"\""))
    } else {
        v
    }
}

pub async fn export(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Query(q): Query<ExportQuery>) -> AppResult<Response> {
    crate::datacare::touch_meta(&s.db, &format!("last_export:{}", u.id)).await;
    let list = habits::list_habits(&s.db, u.id, true).await?;
    let cats: HashMap<i64, String> = sqlx::query_as::<_, (i64, String)>("SELECT id, name FROM categories WHERE user_id = ?").bind(u.id).fetch_all(&s.db).await?.into_iter().collect();
    let goals: HashMap<i64, String> = sqlx::query_as::<_, (i64, String)>("SELECT id, title FROM goals WHERE user_id = ?").bind(u.id).fetch_all(&s.db).await?.into_iter().collect();
    let type_names: HashMap<i64, String> = crate::daytypes::load(&s.db, u.id).await?.into_iter().map(|t| (t.id, t.name)).collect();
    let rows: Vec<ExportRow> = sqlx::query_as(
        "SELECT c.habit_id, c.day, c.status, c.value, c.note FROM checks c JOIN habits h ON h.id = c.habit_id WHERE h.user_id = ? ORDER BY c.day",
    )
    .bind(u.id)
    .fetch_all(&s.db)
    .await?;
    let mut by_habit: HashMap<i64, Vec<ExportCheck>> = HashMap::new();
    for r in rows {
        by_habit.entry(r.habit_id).or_default().push(ExportCheck { day: r.day, status: r.status, value: r.value, note: r.note });
    }
    let stamp = habits::fmt(habits::today());
    if q.format.as_deref() == Some("csv") {
        let mut out = String::from("\u{feff}habit,datum,status,wert,notiz\r\n");
        for h in &list {
            for c in by_habit.get(&h.id).map(Vec::as_slice).unwrap_or_default() {
                let value = c.value.map(|v| v.to_string()).unwrap_or_default();
                out.push_str(&format!("{},{},{},{},{}\r\n", csv_cell(&h.title), c.day, c.status, value, csv_cell(&c.note)));
            }
        }
        return Ok(download(out, "text/csv; charset=utf-8", &format!("habits-{stamp}.csv")));
    }
    let habits_out: Vec<ExportHabit> = list
        .iter()
        .map(|h| ExportHabit {
            input: HabitFields {
                title: h.title.clone(),
                icon: h.icon.clone(),
                color: h.color.clone(),
                freq: h.freq.clone(),
                per_week: h.per_week,
                weekdays: h.weekdays,
                reminder_time: h.reminder_time.clone(),
                reminder_days: h.reminder_days,
                reminder_extra: h.reminder_extra.clone(),
                reminder_lead: h.reminder_lead,
                archived: h.archived,
                kind: h.kind.clone(),
                target: h.target,
                unit: h.unit.clone(),
                windows: h.windows.iter().filter_map(|w| Some(ExportWindow { day_type: type_names.get(&w.day_type_id)?.clone(), from: w.from.clone(), to: w.to.clone() })).collect(),
                nudge: h.nudge,
                mode: h.mode.clone(),
                minimal: h.minimal.clone(),
                minimal_target: h.minimal_target,
                priority: h.priority.clone(),
                interval_days: h.interval_days,
                end_date: h.end_date.clone(),
                steps: h.steps.clone(),
            },
            start_date: Some(h.start_date.clone()),
            category: h.category_id.and_then(|c| cats.get(&c).cloned()),
            goal: h.goal_id.and_then(|g| goals.get(&g).cloned()),
            checks: by_habit.remove(&h.id).unwrap_or_default(),
        })
        .collect();
    let body = serde_json::to_string_pretty(&json!({ "format": "habits", "version": 1, "exported": stamp, "habits": habits_out }))
        .map_err(|e| AppError::Internal(e.into()))?;
    Ok(download(body, "application/json", &format!("habits-{stamp}.json")))
}

fn download(body: String, content_type: &'static str, name: &str) -> Response {
    let mut res = body.into_response();
    let h = res.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    if let Ok(v) = HeaderValue::from_str(&format!("attachment; filename=\"{name}\"")) {
        h.insert(header::CONTENT_DISPOSITION, v);
    }
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    res
}

#[derive(Deserialize)]
pub struct ImportBody {
    #[serde(default)]
    format: String,
    habits: Vec<ExportHabit>,
    /// Nur prüfen und zählen, nichts schreiben (Vorschau).
    #[serde(default)]
    dry_run: bool,
}

async fn find_or_create(db: &sqlx::SqlitePool, user_id: i64, table: &str, col: &str, name: &str, cache: &mut HashMap<String, i64>) -> AppResult<i64> {
    let name: String = name.trim().chars().take(60).collect();
    if let Some(id) = cache.get(&name.to_lowercase()) {
        return Ok(*id);
    }
    let found: Option<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT id FROM {table} WHERE user_id = ? AND lower({col}) = lower(?)")))
        .bind(user_id)
        .bind(&name)
        .fetch_optional(db)
        .await?;
    let id = match found {
        Some(id) => id,
        None => sqlx::query_scalar(sqlx::AssertSqlSafe(format!("INSERT INTO {table} (user_id, {col}) VALUES (?, ?) RETURNING id"))).bind(user_id).bind(&name).fetch_one(db).await?,
    };
    cache.insert(name.to_lowercase(), id);
    Ok(id)
}

fn to_input(f: HabitFields, type_ids: &HashMap<String, i64>) -> HabitInput {
    HabitInput {
        title: f.title,
        icon: f.icon,
        color: f.color,
        category_id: None,
        goal_id: None,
        freq: f.freq,
        per_week: f.per_week,
        weekdays: f.weekdays,
        reminder_time: f.reminder_time,
        reminder_days: f.reminder_days,
        archived: f.archived,
        kind: f.kind,
        target: f.target,
        unit: f.unit,
        reminder_extra: f.reminder_extra,
        reminder_lead: f.reminder_lead,
        remind_via: "all".into(),
        after_id: None,
        windows: f
            .windows
            .into_iter()
            .filter_map(|w| Some(habits::Window { day_type_id: *type_ids.get(&w.day_type.trim().to_lowercase())?, from: w.from, to: w.to }))
            .collect(),
        nudge: f.nudge,
        mode: f.mode,
        minimal: f.minimal,
        minimal_target: f.minimal_target,
        priority: f.priority,
        interval_days: f.interval_days,
        end_date: f.end_date,
        steps: f.steps,
    }
}

fn validate_check(c: &ExportCheck, limit: NaiveDate) -> AppResult<NaiveDate> {
    let day = habits::parse_day(&c.day)?;
    if day > limit || day.year() < 2000 {
        return Err(AppError::BadRequest(format!("Datum {} ist nicht erlaubt.", c.day)));
    }
    if !["done", "part", "skip", "none"].contains(&c.status.as_str()) {
        return Err(AppError::BadRequest("Unbekannter Status im Eintrag.".into()));
    }
    if c.value.is_some_and(|v| !v.is_finite() || !(0.0..=1_000_000.0).contains(&v)) {
        return Err(AppError::BadRequest("Ungültiger Wert im Eintrag.".into()));
    }
    Ok(day)
}

/// Adds the habits of an export. Habits with the same title are kept, their entries are merged
/// (the imported entry wins on the same day).
pub async fn import(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(body): Json<ImportBody>) -> AppResult<Json<Value>> {
    if !body.format.is_empty() && body.format != "habits" {
        return Err(AppError::BadRequest("Das ist kein Export dieser App.".into()));
    }
    if body.habits.len() > MAX_HABITS || body.habits.iter().map(|h| h.checks.len()).sum::<usize>() > MAX_CHECKS {
        return Err(AppError::BadRequest("Die Datei ist zu groß.".into()));
    }
    let limit = habits::today() + Duration::days(1);
    let existing: HashMap<String, i64> = habits::list_habits(&s.db, u.id, true).await?.into_iter().map(|h| (h.title.to_lowercase(), h.id)).collect();
    let type_ids: HashMap<String, i64> = crate::daytypes::load(&s.db, u.id).await?.into_iter().map(|t| (t.name.to_lowercase(), t.id)).collect();
    let (mut created, mut matched, mut checks) = (0u32, 0u32, 0u32);
    let (mut cat_cache, mut goal_cache) = (HashMap::new(), HashMap::new());
    let mut new_ids = Vec::new();
    let dry = body.dry_run;
    let mut preview = Vec::new();
    let (mut c_new, mut c_changed, mut c_same) = (0u32, 0u32, 0u32);
    for eh in body.habits {
        if dry {
            let title = eh.input.title.trim().to_string();
            let known = existing.get(&title.to_lowercase()).copied();
            if known.is_none() {
                to_input(eh.input, &type_ids).validate()?;
            }
            let have: HashMap<String, (String, Option<f64>, String)> = match known {
                Some(id) => sqlx::query_as::<_, (String, String, Option<f64>, String)>("SELECT day, status, value, note FROM checks WHERE habit_id = ?")
                    .bind(id)
                    .fetch_all(&s.db)
                    .await?
                    .into_iter()
                    .map(|(d, st, v, n)| (d, (st, v, n)))
                    .collect(),
                None => HashMap::new(),
            };
            let (mut n_new, mut n_changed, mut n_same) = (0u32, 0u32, 0u32);
            for c in &eh.checks {
                let day = habits::fmt(validate_check(c, limit)?);
                let note: String = c.note.trim().chars().take(NOTE_MAX).collect();
                match have.get(&day) {
                    None => n_new += 1,
                    Some((st, v, n)) if *st == c.status && *v == c.value && *n == note => n_same += 1,
                    Some(_) => n_changed += 1,
                }
            }
            if known.is_some() {
                matched += 1;
            } else {
                created += 1;
            }
            (c_new, c_changed, c_same) = (c_new + n_new, c_changed + n_changed, c_same + n_same);
            preview.push(json!({ "title": title, "new": known.is_none(), "new_checks": n_new, "changed": n_changed, "same": n_same }));
            continue;
        }
        let f = eh.input;
        let id = if let Some(id) = existing.get(&f.title.trim().to_lowercase()) {
            matched += 1;
            *id
        } else {
            let mut input = to_input(f, &type_ids);
            input.validate()?;
            if let Some(c) = eh.category.as_deref().filter(|c| !c.trim().is_empty()) {
                input.category_id = Some(find_or_create(&s.db, u.id, "categories", "name", c, &mut cat_cache).await?);
            }
            if let Some(g) = eh.goal.as_deref().filter(|g| !g.trim().is_empty()) {
                input.goal_id = Some(find_or_create(&s.db, u.id, "goals", "title", g, &mut goal_cache).await?);
            }
            let start = eh.start_date.as_deref().and_then(|d| habits::parse_day(d).ok()).filter(|d| *d <= limit).unwrap_or_else(habits::today);
            let id = habits::insert_habit(&s.db, u.id, &input, &habits::fmt(start)).await?;
            created += 1;
            new_ids.push(id);
            id
        };
        let mut tx = crate::state::begin_write(&s.db).await?;
        for c in eh.checks {
            let day = validate_check(&c, limit)?;
            let note: String = c.note.trim().chars().take(NOTE_MAX).collect();
            sqlx::query(
                "INSERT INTO checks (habit_id, day, status, value, note) VALUES (?, ?, ?, ?, ?)
                 ON CONFLICT(habit_id, day) DO UPDATE SET status = excluded.status, value = excluded.value, note = excluded.note",
            )
            .bind(id)
            .bind(habits::fmt(day))
            .bind(&c.status)
            .bind(c.value)
            .bind(note)
            .execute(&mut *tx)
            .await?;
            checks += 1;
        }
        tx.commit().await?;
    }
    if dry {
        return Ok(Json(json!({ "dry_run": true, "created": created, "matched": matched, "new_checks": c_new, "changed": c_changed, "same": c_same, "habits": preview })));
    }
    if !new_ids.is_empty() {
        spawn_sync(&s, &u, new_ids);
    }
    crate::api::invalidate_stats(&s, u.id).await;
    Ok(Json(json!({ "created": created, "matched": matched, "checks": checks })))
}

/// Consistent SQLite snapshot via VACUUM INTO (admins only).
pub async fn backup(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Response> {
    if !crate::api::is_admin(&s.config, &u) {
        return Err(AppError::Forbidden("Nur für Admins.".into()));
    }
    let tmp = std::env::temp_dir().join(format!("habits-backup-{}.sqlite", ulid::Ulid::new()));
    let tmp_str = tmp.to_string_lossy().to_string();
    let res = sqlx::query("VACUUM INTO ?").bind(&tmp_str).execute(&s.db).await;
    if let Err(e) = res {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(e.into());
    }
    let bytes = tokio::fs::read(&tmp).await;
    let _ = tokio::fs::remove_file(&tmp).await;
    let bytes = bytes.map_err(anyhow::Error::from)?;
    crate::datacare::touch_meta(&s.db, "last_backup").await;
    let name = format!("habits-{}.sqlite", habits::fmt(habits::today()));
    let mut res = bytes.into_response();
    res.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/vnd.sqlite3"));
    if let Ok(v) = HeaderValue::from_str(&format!("attachment; filename=\"{name}\"")) {
        res.headers_mut().insert(header::CONTENT_DISPOSITION, v);
    }
    Ok(res)
}
