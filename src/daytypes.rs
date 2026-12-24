//! Tagestypen: frei definierbare Arten von Tagen (Arbeitstag, Homeoffice, Wochenende, ...).
//! Jeder Wochentag gehört zu genau einem Typ. Feiertage, Urlaub und Kalender-Termine überschreiben das.

use std::collections::HashMap;

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Extension, Json,
};
use chrono::{Datelike, Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::SqlitePool;

use crate::{
    auth::CurrentUser,
    error::{AppError, AppResult},
    habits,
    state::AppState,
};

const COLORS: &[&str] = &["red", "blue", "yellow", "green", "ink", "orange", "purple", "teal", "pink", "brown", "gray"];
const MAX_TYPES: usize = 12;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct DayType {
    pub id: i64,
    pub name: String,
    pub color: String,
    pub weekdays: i64,
    pub cal_words: Option<String>,
    #[serde(skip)]
    pub sort: i64,
    pub pauses: bool,
}

/// Was für ein Tag ist es? `system` ist `vacation` (Urlaub) oder `holiday` (Feiertag), sonst ein eigener Typ.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct DayInfo {
    pub id: Option<i64>,
    pub name: String,
    pub color: String,
    /// `vacation`, `holiday` oder `pause` (Typ, der Habits pausiert, etwa Krank).
    pub system: Option<&'static str>,
    /// Für diesen einen Tag von Hand gesetzt.
    pub overridden: bool,
}

/// Legt bei neuen Personen die Standardtypen an: Arbeitstag Mo bis Fr, Frei Sa und So.
pub async fn ensure(db: &SqlitePool, user_id: i64) -> AppResult<()> {
    // Parallele Anfragen einer neuen Person dürfen die Standardtypen nicht doppelt anlegen.
    static LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _guard = LOCK.lock().await;
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM day_types WHERE user_id = ?").bind(user_id).fetch_one(db).await?;
    if n > 0 {
        return Ok(());
    }
    sqlx::query("INSERT INTO day_types (user_id, name, color, weekdays, sort) VALUES (?, 'Arbeitstag', 'blue', 31, 0)").bind(user_id).execute(db).await?;
    sqlx::query("INSERT INTO day_types (user_id, name, color, weekdays, sort, pauses) VALUES (?, 'Krank', 'red', 0, 2, 1)").bind(user_id).execute(db).await?;
    let free = sqlx::query("INSERT INTO day_types (user_id, name, color, weekdays, sort) VALUES (?, 'Frei', 'yellow', 96, 1)").bind(user_id).execute(db).await?.last_insert_rowid();
    sqlx::query("UPDATE users SET holiday_type_id = ? WHERE id = ? AND holiday_type_id IS NULL").bind(free).bind(user_id).execute(db).await?;
    Ok(())
}

pub async fn load(db: &SqlitePool, user_id: i64) -> AppResult<Vec<DayType>> {
    ensure(db, user_id).await?;
    Ok(sqlx::query_as("SELECT id, name, color, weekdays, cal_words, sort, pauses FROM day_types WHERE user_id = ? ORDER BY sort, id").bind(user_id).fetch_all(db).await?)
}

/// Tagestyp pro Wochentag (0 = Montag). Nicht vergebene Wochentage fallen auf den ersten Typ.
pub fn weekday_map(types: &[DayType]) -> [i64; 7] {
    let first = types.iter().find(|t| !t.pauses).or(types.first()).map(|t| t.id).unwrap_or(0);
    let mut map = [first; 7];
    let mut taken = 0i64;
    for t in types.iter().filter(|t| !t.pauses) {
        for (wd, slot) in map.iter_mut().enumerate() {
            let bit = 1i64 << wd;
            if t.weekdays & bit != 0 && taken & bit == 0 {
                *slot = t.id;
                taken |= bit;
            }
        }
    }
    map
}

async fn holiday_type(db: &SqlitePool, user_id: i64, types: &[DayType]) -> AppResult<Option<i64>> {
    let id: Option<i64> = sqlx::query_scalar("SELECT holiday_type_id FROM users WHERE id = ?").bind(user_id).fetch_one(db).await?;
    Ok(id.filter(|i| types.iter().any(|t| t.id == *i && !t.pauses)).or_else(|| types.iter().rev().find(|t| !t.pauses).map(|t| t.id)))
}

fn info_of(types: &[DayType], id: i64) -> DayInfo {
    let t = types.iter().find(|t| t.id == id).or(types.first());
    // Ein pausierender Typ hat kein Zeitfenster: die Habits bleiben sichtbar und sind pausiert.
    DayInfo {
        id: t.filter(|t| !t.pauses).map(|t| t.id),
        name: t.map(|t| t.name.clone()).unwrap_or_default(),
        color: t.map(|t| t.color.clone()).unwrap_or_else(|| "blue".into()),
        system: t.filter(|t| t.pauses).map(|_| "pause"),
        overridden: false,
    }
}

/// Tagestyp für jeden Tag von `from` bis `to`: Urlaub, dann Feiertag, dann Kalender-Wörter, dann Wochentag.
pub async fn resolve_range(db: &SqlitePool, user_id: i64, from: NaiveDate, to: NaiveDate) -> AppResult<Vec<(NaiveDate, DayInfo)>> {
    let types = load(db, user_id).await?;
    let map = weekday_map(&types);
    let holiday = holiday_type(db, user_id, &types).await?;
    let pauses: Vec<(String, String)> = sqlx::query_as("SELECT start_date, end_date FROM pauses WHERE user_id = ? AND habit_id IS NULL AND end_date >= ? AND start_date <= ?")
        .bind(user_id)
        .bind(habits::fmt(from))
        .bind(habits::fmt(to))
        .fetch_all(db)
        .await?;
    let cal: Vec<(String, String)> = sqlx::query_as("SELECT day, kind FROM calendar_days WHERE user_id = ? AND day >= ? AND day <= ?").bind(user_id).bind(habits::fmt(from)).bind(habits::fmt(to)).fetch_all(db).await?;
    let overrides: HashMap<String, i64> = sqlx::query_as::<_, (String, i64)>("SELECT day, day_type_id FROM day_overrides WHERE user_id = ? AND day >= ? AND day <= ?")
        .bind(user_id)
        .bind(habits::fmt(from))
        .bind(habits::fmt(to))
        .fetch_all(db)
        .await?
        .into_iter()
        .collect();
    let mut by_day: HashMap<&str, Vec<&str>> = HashMap::new();
    for (d, k) in &cal {
        by_day.entry(d.as_str()).or_default().push(k.as_str());
    }
    let mut out = Vec::new();
    let mut d = from;
    while d <= to {
        let ds = habits::fmt(d);
        let kinds = by_day.get(ds.as_str()).cloned().unwrap_or_default();
        let info = if let Some(t) = overrides.get(&ds) {
            DayInfo { overridden: true, ..info_of(&types, *t) }
        } else if kinds.contains(&"vacation") || pauses.iter().any(|(s, e)| s.as_str() <= ds.as_str() && e.as_str() >= ds.as_str()) {
            DayInfo { id: None, name: "Urlaub".into(), color: "green".into(), system: Some("vacation"), overridden: false }
        } else if kinds.contains(&"holiday") {
            let base = info_of(&types, holiday.unwrap_or(0));
            DayInfo { id: base.id, name: "Feiertag".into(), color: base.color, system: Some("holiday"), overridden: false }
        } else if let Some(t) = types.iter().find(|t| kinds.iter().any(|k| *k == format!("type:{}", t.id))) {
            info_of(&types, t.id)
        } else {
            info_of(&types, map[d.weekday().num_days_from_monday() as usize])
        };
        out.push((d, info));
        d += Duration::days(1);
    }
    Ok(out)
}

pub async fn day_info(db: &SqlitePool, user_id: i64, date: NaiveDate) -> AppResult<DayInfo> {
    Ok(resolve_range(db, user_id, date, date).await?.remove(0).1)
}

// ------------------------------------------------------------------ API

async fn overview(db: &SqlitePool, user_id: i64) -> AppResult<Value> {
    let types = load(db, user_id).await?;
    let holiday = holiday_type(db, user_id, &types).await?;
    Ok(json!({ "types": types, "holiday_type_id": holiday }))
}

pub async fn list(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    Ok(Json(overview(&s.db, u.id).await?))
}

#[derive(Deserialize)]
pub struct Input {
    name: String,
    #[serde(default = "default_color")]
    color: String,
    #[serde(default)]
    weekdays: i64,
    #[serde(default)]
    cal_words: String,
    /// Pausiert die Habits an diesen Tagen (Krank). Solche Typen haben keine festen Wochentage.
    #[serde(default)]
    pauses: bool,
}

fn default_color() -> String {
    "blue".into()
}

fn check(i: &Input) -> AppResult<(String, Option<String>)> {
    let name = i.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 30 {
        return Err(AppError::BadRequest("Der Name braucht 1 bis 30 Zeichen.".into()));
    }
    if !COLORS.contains(&i.color.as_str()) {
        return Err(AppError::BadRequest("Unbekannte Farbe.".into()));
    }
    if !(0..=127).contains(&i.weekdays) {
        return Err(AppError::BadRequest("Ungültige Wochentage.".into()));
    }
    if i.cal_words.len() > 300 {
        return Err(AppError::BadRequest("Die Suchwörter sind zu lang.".into()));
    }
    Ok((name, Some(i.cal_words.trim().to_string()).filter(|w| !w.is_empty())))
}

/// Nach jeder Änderung: Erinnerungen im Kalender neu senden und Kalender-Abos neu auswerten.
async fn changed(s: &AppState, u: &CurrentUser, resync_subs: bool) {
    if let Ok(ids) = sqlx::query_scalar::<_, i64>("SELECT id FROM habits WHERE user_id = ? AND reminder_time IS NOT NULL").bind(u.id).fetch_all(&s.db).await {
        crate::api::spawn_sync(s, u, ids);
    }
    if resync_subs {
        let (state, user) = (s.clone(), u.clone());
        tokio::spawn(async move {
            let _ = crate::calsub::sync_user(&state, user.id, &user.username).await;
        });
    }
}

pub async fn create(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<Input>) -> AppResult<(StatusCode, Json<Value>)> {
    let (name, words) = check(&i)?;
    let types = load(&s.db, u.id).await?;
    if types.len() >= MAX_TYPES {
        return Err(AppError::BadRequest(format!("Es sind höchstens {MAX_TYPES} Tagestypen möglich.")));
    }
    if types.iter().any(|t| t.name.eq_ignore_ascii_case(&name)) {
        return Err(AppError::BadRequest("Diesen Namen gibt es schon.".into()));
    }
    let sort = types.iter().map(|t| t.sort).max().unwrap_or(0) + 1;
    let id = sqlx::query("INSERT INTO day_types (user_id, name, color, weekdays, cal_words, sort, pauses) VALUES (?, ?, ?, 0, ?, ?, ?)")
        .bind(u.id)
        .bind(&name)
        .bind(&i.color)
        .bind(&words)
        .bind(sort)
        .bind(i.pauses)
        .execute(&s.db)
        .await?
        .last_insert_rowid();
    claim_weekdays(&s.db, u.id, id, if i.pauses { 0 } else { i.weekdays }).await?;
    changed(&s, &u, words.is_some()).await;
    Ok((StatusCode::CREATED, Json(overview(&s.db, u.id).await?)))
}

/// Gibt `mask` an den Typ `id`: die Wochentage werden den anderen Typen weggenommen.
async fn claim_weekdays(db: &SqlitePool, user_id: i64, id: i64, mask: i64) -> AppResult<()> {
    sqlx::query("UPDATE day_types SET weekdays = (weekdays & ~?) & 127 WHERE user_id = ? AND id <> ?").bind(mask).bind(user_id).bind(id).execute(db).await?;
    sqlx::query("UPDATE day_types SET weekdays = ? WHERE id = ? AND user_id = ?").bind(mask).bind(id).bind(user_id).execute(db).await?;
    Ok(())
}

pub async fn update(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>, Json(i): Json<Input>) -> AppResult<Json<Value>> {
    let (name, words) = check(&i)?;
    let types = load(&s.db, u.id).await?;
    let Some(old) = types.iter().find(|t| t.id == id) else { return Err(AppError::NotFound("Tagestyp nicht gefunden.".into())) };
    if types.iter().any(|t| t.id != id && t.name.eq_ignore_ascii_case(&name)) {
        return Err(AppError::BadRequest("Diesen Namen gibt es schon.".into()));
    }
    let words_changed = old.cal_words != words;
    if old.pauses != i.pauses && types.iter().filter(|t| !t.pauses && t.id != id).count() == 0 {
        return Err(AppError::BadRequest("Ein normaler Tagestyp muss übrig bleiben.".into()));
    }
    sqlx::query("UPDATE day_types SET name = ?, color = ?, cal_words = ?, pauses = ? WHERE id = ? AND user_id = ?").bind(&name).bind(&i.color).bind(&words).bind(i.pauses).bind(id).bind(u.id).execute(&s.db).await?;
    claim_weekdays(&s.db, u.id, id, if i.pauses { 0 } else { i.weekdays }).await?;
    if i.pauses {
        sqlx::query("UPDATE users SET holiday_type_id = NULL WHERE id = ? AND holiday_type_id = ?").bind(u.id).bind(id).execute(&s.db).await?;
    }
    changed(&s, &u, words_changed || old.pauses != i.pauses).await;
    Ok(Json(overview(&s.db, u.id).await?))
}

pub async fn remove(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<Json<Value>> {
    let types = load(&s.db, u.id).await?;
    let Some(old) = types.iter().find(|t| t.id == id) else { return Err(AppError::NotFound("Tagestyp nicht gefunden.".into())) };
    let Some(heir) = types.iter().find(|t| t.id != id && !t.pauses) else {
        return Err(AppError::BadRequest("Ein normaler Tagestyp muss übrig bleiben.".into()));
    };
    // Die Wochentage des gelöschten Typs gehen an den ersten anderen Typ.
    sqlx::query("UPDATE day_types SET weekdays = weekdays | ? WHERE id = ?").bind(old.weekdays).bind(heir.id).execute(&s.db).await?;
    sqlx::query("UPDATE users SET holiday_type_id = ? WHERE id = ? AND holiday_type_id = ?").bind(heir.id).bind(u.id).bind(id).execute(&s.db).await?;
    sqlx::query("DELETE FROM calendar_days WHERE user_id = ? AND kind = ?").bind(u.id).bind(format!("type:{id}")).execute(&s.db).await?;
    sqlx::query("DELETE FROM day_types WHERE id = ? AND user_id = ?").bind(id).bind(u.id).execute(&s.db).await?;
    changed(&s, &u, false).await;
    Ok(Json(overview(&s.db, u.id).await?))
}

#[derive(Deserialize)]
pub struct HolidayInput {
    type_id: i64,
}

pub async fn put_holiday(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<HolidayInput>) -> AppResult<Json<Value>> {
    let types = load(&s.db, u.id).await?;
    if !types.iter().any(|t| t.id == i.type_id && !t.pauses) {
        return Err(AppError::BadRequest("Tagestyp unbekannt oder pausierend.".into()));
    }
    sqlx::query("UPDATE users SET holiday_type_id = ? WHERE id = ?").bind(i.type_id).bind(u.id).execute(&s.db).await?;
    Ok(Json(overview(&s.db, u.id).await?))
}

#[derive(Deserialize)]
pub struct OrderInput {
    ids: Vec<i64>,
}

/// Neue Reihenfolge der Tagestypen. Die Liste muss genau die eigenen Typen enthalten.
pub async fn put_order(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<OrderInput>) -> AppResult<Json<Value>> {
    let types = load(&s.db, u.id).await?;
    let mut have: Vec<i64> = types.iter().map(|t| t.id).collect();
    let mut want = i.ids.clone();
    have.sort_unstable();
    want.sort_unstable();
    if have != want {
        return Err(AppError::BadRequest("Die Reihenfolge muss alle Tagestypen genau einmal enthalten.".into()));
    }
    let mut tx = crate::state::begin_write(&s.db).await?;
    for (pos, id) in i.ids.iter().enumerate() {
        sqlx::query("UPDATE day_types SET sort = ? WHERE id = ? AND user_id = ?").bind(pos as i64).bind(id).bind(u.id).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    Ok(Json(overview(&s.db, u.id).await?))
}

#[derive(Deserialize)]
pub struct MonthQuery {
    month: Option<String>,
}

/// Der Monat als Kalender: für jeden Tag der Tagestyp nach den aktuellen Einstellungen.
pub async fn calendar(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Query(q): Query<MonthQuery>) -> AppResult<Json<Value>> {
    let first = match q.month.as_deref() {
        Some(m) => NaiveDate::parse_from_str(&format!("{m}-01"), "%Y-%m-%d").map_err(|_| AppError::BadRequest("Monat im Format JJJJ-MM erwartet.".into()))?,
        None => habits::today().with_day(1).unwrap(),
    };
    let next = if first.month() == 12 { NaiveDate::from_ymd_opt(first.year() + 1, 1, 1) } else { NaiveDate::from_ymd_opt(first.year(), first.month() + 1, 1) }.unwrap();
    let days = resolve_range(&s.db, u.id, first, next - Duration::days(1)).await?;
    Ok(Json(json!({
        "month": first.format("%Y-%m").to_string(),
        "first_weekday": first.weekday().num_days_from_monday(),
        "today": habits::fmt(habits::today()),
        "days": days.iter().map(|(d, i)| json!({ "date": habits::fmt(*d), "type": i })).collect::<Vec<_>>(),
    })))
}

#[derive(Deserialize)]
pub struct OverrideInput {
    type_id: i64,
}

fn check_day(day: &str) -> AppResult<NaiveDate> {
    let d = habits::parse_day(day)?;
    if (d - habits::today()).num_days().abs() > 800 {
        return Err(AppError::BadRequest("Das Datum liegt zu weit weg.".into()));
    }
    Ok(d)
}

/// Tagestyp für genau einen Tag setzen (spontan Homeoffice, krank).
pub async fn put_override(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(day): Path<String>, Json(i): Json<OverrideInput>) -> AppResult<Json<Value>> {
    let d = check_day(&day)?;
    let types = load(&s.db, u.id).await?;
    if !types.iter().any(|t| t.id == i.type_id) {
        return Err(AppError::BadRequest("Tagestyp unbekannt.".into()));
    }
    sqlx::query("INSERT INTO day_overrides (user_id, day, day_type_id) VALUES (?, ?, ?) ON CONFLICT(user_id, day) DO UPDATE SET day_type_id = excluded.day_type_id")
        .bind(u.id)
        .bind(habits::fmt(d))
        .bind(i.type_id)
        .execute(&s.db)
        .await?;
    changed(&s, &u, false).await;
    Ok(Json(json!(day_info(&s.db, u.id, d).await?)))
}

/// Zurück zum Tagestyp nach den Einstellungen.
pub async fn delete_override(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(day): Path<String>) -> AppResult<Json<Value>> {
    let d = check_day(&day)?;
    sqlx::query("DELETE FROM day_overrides WHERE user_id = ? AND day = ?").bind(u.id).bind(habits::fmt(d)).execute(&s.db).await?;
    changed(&s, &u, false).await;
    Ok(Json(json!(day_info(&s.db, u.id, d).await?)))
}
