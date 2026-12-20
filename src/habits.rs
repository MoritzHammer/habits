//! Data access and read models for habits, today view, statistics and widgets.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use chrono::{Datelike, Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::{
    error::{AppError, AppResult},
    mood::Mood,
    schedule::{self, Freq, Schedule},
};

pub const COLORS: [&str; 5] = ["red", "blue", "yellow", "green", "ink"];

#[derive(Debug, Clone, sqlx::FromRow, Serialize)]
pub struct Habit {
    pub id: i64,
    #[serde(skip)]
    pub uid: String,
    pub title: String,
    pub icon: String,
    pub color: String,
    pub category_id: Option<i64>,
    pub goal_id: Option<i64>,
    pub freq: String,
    pub per_week: i64,
    pub weekdays: i64,
    pub reminder_time: Option<String>,
    pub reminder_days: i64,
    pub start_date: String,
    pub archived: bool,
    pub sort: i64,
    pub sync_status: String,
    pub sync_error: Option<String>,
    pub kind: String,
    pub target: f64,
    pub unit: String,
    pub reminder_extra: String,
    pub reminder_lead: i64,
    pub after_id: Option<i64>,
    pub share_code: Option<String>,
    pub is_public: bool,
    #[serde(skip)]
    pub public_fields: i64,
    pub nudge: bool,
    pub mode: String,
    pub minimal: String,
    pub minimal_target: Option<f64>,
    /// must (auf jeden Fall), should (sollte), nice (wäre schön).
    pub priority: String,
    pub interval_days: i64,
    pub end_date: Option<String>,
    #[sqlx(rename = "steps")]
    #[serde(skip)]
    pub steps_raw: String,
    #[sqlx(skip)]
    pub steps: Vec<String>,
    /// Zeitfenster pro Tagestyp. Leer = das Habit gilt an jedem Tag.
    #[sqlx(skip)]
    pub windows: Vec<Window>,
    /// Wochentage (Bit-Maske, Mo = 1), an denen das Habit wegen seiner Zeitfenster nie dran ist.
    /// Wird beim Laden aus den Tagestypen des Nutzers berechnet.
    #[sqlx(skip)]
    #[serde(skip)]
    pub blocked_days: u8,
}

impl Habit {
    /// Nur "auf jeden Fall" und "sollte" zählen in Serien; "wäre schön" nie.
    pub fn counts_streak(&self) -> bool {
        self.priority != "nice"
    }

    /// `(aktuell, beste)` Serie, bei "wäre schön" immer `(0, 0)`.
    pub fn streaks(&self, days: &BTreeSet<NaiveDate>, skips: &BTreeSet<NaiveDate>, today: NaiveDate) -> (u32, u32) {
        if self.counts_streak() { schedule::streaks(&self.schedule(), self.start(), days, skips, today) } else { (0, 0) }
    }

    /// Rhythmus für Serien und Stärke: Wochentage, an denen das Habit wegen seiner Zeitfenster nie dran ist, fallen weg.
    pub fn schedule(&self) -> Schedule {
        self.schedule_with(self.blocked_days)
    }

    /// Rhythmus ohne die Zeitfenster-Sperre. Heute entscheidet der Tagestyp des Tages (auch ein von Hand gesetzter).
    pub fn base_schedule(&self) -> Schedule {
        self.schedule_with(0)
    }

    fn schedule_with(&self, blocked: u8) -> Schedule {
        if self.interval_days >= 2 && self.freq == "daily" {
            return Schedule {
                freq: Freq::Interval(self.interval_days.clamp(2, 365) as u32, self.start()),
                per_week: 1,
                weekdays: 127,
            };
        }
        let mut freq = Freq::parse(&self.freq).unwrap_or(Freq::Daily);
        let mut weekdays = (self.weekdays & 127) as u8;
        if blocked != 0 {
            // Ein tägliches Habit mit Zeitfenstern nur für manche Tagestypen ist an den übrigen Wochentagen nicht dran.
            if freq == Freq::Daily {
                freq = Freq::Weekdays;
                weekdays = 127;
            }
            if freq == Freq::Weekdays {
                weekdays &= !blocked;
            }
        }
        Schedule { freq, per_week: self.per_week.clamp(1, 7) as u32, weekdays }
    }

    pub fn start(&self) -> NaiveDate {
        parse_day(&self.start_date).unwrap_or_else(|_| today())
    }
}

/// Zeitfenster eines Habits für einen Tagestyp.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Window {
    pub day_type_id: i64,
    pub from: String,
    #[serde(default)]
    pub to: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct HabitInput {
    pub title: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default = "default_color")]
    pub color: String,
    pub category_id: Option<i64>,
    pub goal_id: Option<i64>,
    #[serde(default = "default_freq")]
    pub freq: String,
    #[serde(default = "one")]
    pub per_week: i64,
    #[serde(default = "all_days")]
    pub weekdays: i64,
    pub reminder_time: Option<String>,
    #[serde(default = "all_days")]
    pub reminder_days: i64,
    #[serde(default)]
    pub archived: bool,
    #[serde(default = "default_kind")]
    pub kind: String,
    #[serde(default = "one_f")]
    pub target: f64,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub reminder_extra: String,
    #[serde(default)]
    pub reminder_lead: i64,
    /// Habit that this one follows in a chain.
    pub after_id: Option<i64>,
    /// Routine: Zeitfenster pro Tagestyp. Ohne Fenster gilt das Habit an jedem Tag.
    #[serde(default)]
    pub windows: Vec<Window>,
    #[serde(default = "yes")]
    pub nudge: bool,
    /// build (aufbauen) oder quit (abbauen).
    #[serde(default = "default_mode")]
    pub mode: String,
    /// Minimalversion: Text (Ja/Nein) oder Mindestwert (Zahl).
    #[serde(default)]
    pub minimal: String,
    #[serde(default)]
    pub minimal_target: Option<f64>,
    #[serde(default = "default_priority")]
    pub priority: String,
    #[serde(default)]
    pub interval_days: i64,
    #[serde(default)]
    pub end_date: Option<String>,
    #[serde(default)]
    pub steps: Vec<String>,
}

pub fn default_priority() -> String {
    "must".into()
}

fn default_mode() -> String {
    "build".into()
}

fn yes() -> bool {
    true
}

pub fn valid_time(t: &str) -> bool {
    t.len() == 5
        && t.as_bytes()[2] == b':'
        && t[..2].parse::<u32>().is_ok_and(|h| h < 24)
        && t[3..].parse::<u32>().is_ok_and(|m| m < 60)
}

fn default_kind() -> String {
    "check".into()
}
fn one_f() -> f64 {
    1.0
}
fn default_color() -> String {
    "blue".into()
}
fn default_freq() -> String {
    "daily".into()
}
fn one() -> i64 {
    1
}
fn all_days() -> i64 {
    127
}

pub fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

pub fn now_for(offset_min: Option<i32>) -> chrono::DateTime<chrono::FixedOffset> {
    use chrono::Offset;
    match offset_min {
        Some(m) => {
            let off = chrono::FixedOffset::east_opt(m.clamp(-14 * 60, 14 * 60) * 60).unwrap_or_else(|| chrono::Local::now().offset().fix());
            chrono::Utc::now().with_timezone(&off)
        }
        None => chrono::Local::now().fixed_offset(),
    }
}

pub fn today_for(offset_min: Option<i32>) -> NaiveDate {
    now_for(offset_min).date_naive()
}

pub async fn user_offset(db: &SqlitePool, user_id: i64) -> Option<i32> {
    sqlx::query_scalar::<_, Option<i32>>("SELECT tz_offset_min FROM users WHERE id = ?").bind(user_id).fetch_one(db).await.ok().flatten()
}

pub fn parse_day(s: &str) -> AppResult<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").map_err(|_| AppError::BadRequest("Datum im Format JJJJ-MM-TT erwartet.".into()))
}

/// Accepts dates up to one day ahead (clients in other time zones) and at most 5 years back.
pub fn checked_day(s: Option<&str>) -> AppResult<NaiveDate> {
    let Some(s) = s else { return Ok(today()) };
    let d = parse_day(s)?;
    if d > today() + Duration::days(1) {
        return Err(AppError::BadRequest("Zukünftige Tage können nicht abgehakt werden.".into()));
    }
    if d < today() - Duration::days(365 * 5) {
        return Err(AppError::BadRequest("Datum liegt zu weit zurück.".into()));
    }
    Ok(d)
}

pub fn fmt(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

impl HabitInput {
    pub fn validate(&mut self) -> AppResult<()> {
        self.title = self.title.trim().to_string();
        if self.title.is_empty() || self.title.chars().count() > 80 {
            return Err(AppError::BadRequest("Der Name braucht 1 bis 80 Zeichen.".into()));
        }
        self.icon = self.icon.trim().chars().take(4).collect();
        if !COLORS.contains(&self.color.as_str()) {
            return Err(AppError::BadRequest("Unbekannte Farbe.".into()));
        }
        if self.freq == "interval" {
            self.freq = "daily".into();
            if !(2..=365).contains(&self.interval_days) {
                return Err(AppError::BadRequest("Das Intervall muss zwischen 2 und 365 Tagen liegen.".into()));
            }
        } else if Freq::parse(&self.freq).is_none() {
            return Err(AppError::BadRequest("Unbekannter Rhythmus.".into()));
        } else if self.freq != "daily" || self.interval_days < 2 {
            self.interval_days = 0;
        } else if self.interval_days > 365 {
            return Err(AppError::BadRequest("Das Intervall muss zwischen 2 und 365 Tagen liegen.".into()));
        }
        self.end_date = self.end_date.take().map(|d| d.trim().to_string()).filter(|d| !d.is_empty());
        if let Some(d) = &self.end_date {
            self.end_date = Some(fmt(parse_day(d)?));
        }
        self.steps = self.steps.iter().map(|s| s.trim().chars().take(80).collect::<String>()).filter(|s| !s.is_empty()).take(20).collect();
        if !(1..=7).contains(&self.per_week) {
            return Err(AppError::BadRequest("Pro Woche sind 1 bis 7 Mal möglich.".into()));
        }
        self.weekdays &= 127;
        if self.freq == "weekdays" && self.weekdays == 0 {
            return Err(AppError::BadRequest("Mindestens ein Wochentag nötig.".into()));
        }
        if !["check", "count"].contains(&self.kind.as_str()) {
            return Err(AppError::BadRequest("Unbekannte Art.".into()));
        }
        if self.kind == "check" {
            self.target = 1.0;
            self.unit.clear();
        } else {
            if !self.target.is_finite() || self.target <= 0.0 || self.target > 1_000_000.0 {
                return Err(AppError::BadRequest("Das Ziel muss größer als 0 sein.".into()));
            }
            self.unit = self.unit.trim().chars().take(12).collect();
        }
        if !["build", "quit"].contains(&self.mode.as_str()) {
            return Err(AppError::BadRequest("Unbekannte Richtung.".into()));
        }
        if !PRIORITIES.contains(&self.priority.as_str()) {
            return Err(AppError::BadRequest("Unbekannte Priorität.".into()));
        }
        self.minimal = self.minimal.trim().chars().take(60).collect();
        if self.kind == "check" {
            self.minimal_target = None;
        } else {
            // Mindestwert: nur sinnvoll unter dem Ziel und beim Aufbauen.
            self.minimal_target = self.minimal_target.filter(|m| m.is_finite() && *m > 0.0 && *m < self.target && self.mode == "build");
            self.minimal.clear();
        }
        if self.mode == "quit" {
            self.minimal.clear();
        }
        self.reminder_days &= 127;
        if self.reminder_days == 0 {
            self.reminder_days = 127;
        }
        self.reminder_time = self.reminder_time.take().map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
        if let Some(t) = &self.reminder_time {
            if !valid_time(t) {
                return Err(AppError::BadRequest("Uhrzeit im Format HH:MM erwartet.".into()));
            }
        }
        let mut seen: Vec<i64> = Vec::new();
        for w in &mut self.windows {
            w.from = w.from.trim().to_string();
            w.to = w.to.take().map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
            if !valid_time(&w.from) || w.to.as_deref().is_some_and(|t| !valid_time(t)) {
                return Err(AppError::BadRequest("Zeitfenster: Zeiten im Format HH:MM erwartet.".into()));
            }
            if w.to.as_deref().is_some_and(|t| t < w.from.as_str()) {
                return Err(AppError::BadRequest("Zeitfenster: Das Ende liegt vor dem Beginn.".into()));
            }
            if seen.contains(&w.day_type_id) {
                return Err(AppError::BadRequest("Pro Tagestyp gibt es nur ein Zeitfenster.".into()));
            }
            seen.push(w.day_type_id);
        }
        if !(0..=180).contains(&self.reminder_lead) {
            return Err(AppError::BadRequest("Die Vorlaufzeit liegt zwischen 0 und 180 Minuten.".into()));
        }
        let mut extra: Vec<String> = Vec::new();
        for t in self.reminder_extra.split(',').map(str::trim).filter(|t| !t.is_empty()) {
            if !valid_time(t) {
                return Err(AppError::BadRequest("Zusätzliche Zeiten im Format HH:MM erwartet.".into()));
            }
            if Some(t) != self.reminder_time.as_deref() && !extra.iter().any(|e| e == t) {
                extra.push(t.to_string());
            }
        }
        if extra.len() > 3 {
            return Err(AppError::BadRequest("Höchstens drei zusätzliche Zeiten.".into()));
        }
        extra.sort();
        // Ohne Hauptzeit gibt es keinen Termin, also auch keine Zusatzzeiten.
        self.reminder_extra = if self.reminder_time.is_some() { extra.join(",") } else { String::new() };
        Ok(())
    }
}

pub const PRIORITIES: [&str; 3] = ["must", "should", "nice"];

pub const HABIT_COLS: &str = "id, uid, title, icon, color, category_id, goal_id, freq, per_week, weekdays, reminder_time, \
    reminder_days, start_date, archived, sort, sync_status, sync_error, kind, target, unit, reminder_extra, reminder_lead, after_id, share_code, is_public, public_fields, nudge, mode, minimal, minimal_target, priority, interval_days, end_date, steps";

pub async fn list_habits(db: &SqlitePool, user_id: i64, with_archived: bool) -> AppResult<Vec<Habit>> {
    let sql = format!(
        "SELECT {HABIT_COLS} FROM habits WHERE user_id = ? {} ORDER BY archived, CASE priority WHEN 'must' THEN 0 WHEN 'should' THEN 1 ELSE 2 END, sort, id",
        if with_archived { "" } else { "AND archived = 0" }
    );
    let mut list = sqlx::query_as::<_, Habit>(sqlx::AssertSqlSafe(sql)).bind(user_id).fetch_all(db).await?;
    attach_windows(db, user_id, &mut list).await?;
    Ok(list)
}

/// Inserts a validated habit at the end of the list and returns its id.
pub async fn insert_habit(db: &SqlitePool, user_id: i64, input: &HabitInput, start: &str) -> AppResult<i64> {
    let sort: i64 = sqlx::query_scalar("SELECT COALESCE(MAX(sort), 0) + 1 FROM habits WHERE user_id = ?").bind(user_id).fetch_one(db).await?;
    let steps_json = serde_json::to_string(&input.steps).unwrap_or_else(|_| "[]".into());
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO habits (user_id, uid, title, icon, color, category_id, goal_id, freq, per_week, weekdays,
            reminder_time, reminder_days, start_date, archived, sort, sync_status, kind, target, unit, reminder_extra, reminder_lead, after_id,
            nudge, mode, minimal, minimal_target, priority, interval_days, end_date, steps)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'pending', ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
    )
    .bind(user_id)
    .bind(ulid::Ulid::new().to_string().to_lowercase())
    .bind(&input.title)
    .bind(&input.icon)
    .bind(&input.color)
    .bind(input.category_id)
    .bind(input.goal_id)
    .bind(&input.freq)
    .bind(input.per_week)
    .bind(input.weekdays)
    .bind(&input.reminder_time)
    .bind(input.reminder_days)
    .bind(start)
    .bind(input.archived)
    .bind(sort)
    .bind(&input.kind)
    .bind(input.target)
    .bind(&input.unit)
    .bind(&input.reminder_extra)
    .bind(input.reminder_lead)
    .bind(input.after_id)
    .bind(input.nudge)
    .bind(&input.mode)
    .bind(&input.minimal)
    .bind(input.minimal_target)
    .bind(&input.priority)
    .bind(input.interval_days)
    .bind(&input.end_date)
    .bind(&steps_json)
    .fetch_one(db)
    .await?;
    save_windows(db, user_id, id, &input.windows).await?;
    Ok(id)
}

/// Ersetzt die Zeitfenster eines Habits. Nur Tagestypen der Person sind erlaubt.
pub async fn save_windows(db: &SqlitePool, user_id: i64, habit_id: i64, windows: &[Window]) -> AppResult<()> {
    let mut tx = db.begin().await?;
    sqlx::query("DELETE FROM habit_windows WHERE habit_id = ?").bind(habit_id).execute(&mut *tx).await?;
    for w in windows {
        let r = sqlx::query("INSERT INTO habit_windows (habit_id, day_type_id, from_time, to_time) SELECT ?, id, ?, ? FROM day_types WHERE id = ? AND user_id = ?")
            .bind(habit_id)
            .bind(&w.from)
            .bind(&w.to)
            .bind(w.day_type_id)
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        if r.rows_affected() == 0 {
            return Err(AppError::BadRequest("Tagestyp unbekannt.".into()));
        }
    }
    tx.commit().await?;
    Ok(())
}

/// Lädt Zeitfenster und blockierte Wochentage für eine Liste von Habits.
pub async fn attach_windows(db: &SqlitePool, user_id: i64, list: &mut [Habit]) -> AppResult<()> {
    let rows: Vec<(i64, i64, String, Option<String>)> =
        sqlx::query_as("SELECT w.habit_id, w.day_type_id, w.from_time, w.to_time FROM habit_windows w JOIN habits h ON h.id = w.habit_id WHERE h.user_id = ? ORDER BY w.day_type_id").bind(user_id).fetch_all(db).await?;
    let map = crate::daytypes::weekday_map(&crate::daytypes::load(db, user_id).await?);
    for h in list {
        h.steps = serde_json::from_str(&h.steps_raw).unwrap_or_default();
        h.windows = rows.iter().filter(|r| r.0 == h.id).map(|r| Window { day_type_id: r.1, from: r.2.clone(), to: r.3.clone() }).collect();
        h.blocked_days = crate::routine::blocked_days(h, &map);
    }
    Ok(())
}

pub async fn get_habit(db: &SqlitePool, user_id: i64, id: i64) -> AppResult<Habit> {
    let sql = format!("SELECT {HABIT_COLS} FROM habits WHERE id = ? AND user_id = ?");
    let mut h = sqlx::query_as::<_, Habit>(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(user_id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| AppError::NotFound("Habit nicht gefunden.".into()))?;
    let rows: Vec<(i64, String, Option<String>)> =
        sqlx::query_as("SELECT day_type_id, from_time, to_time FROM habit_windows WHERE habit_id = ? ORDER BY day_type_id").bind(id).fetch_all(db).await?;
    let map = crate::daytypes::weekday_map(&crate::daytypes::load(db, user_id).await?);
    h.steps = serde_json::from_str(&h.steps_raw).unwrap_or_default();
    h.windows = rows.into_iter().map(|(day_type_id, from, to)| Window { day_type_id, from, to }).collect();
    h.blocked_days = crate::routine::blocked_days(&h, &map);
    Ok(h)
}

/// Verifies that the optional category and goal belong to the user.
pub async fn check_refs(db: &SqlitePool, user_id: i64, category: Option<i64>, goal: Option<i64>) -> AppResult<()> {
    if let Some(c) = category {
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM categories WHERE id = ? AND user_id = ?")
            .bind(c)
            .bind(user_id)
            .fetch_one(db)
            .await?;
        if n == 0 {
            return Err(AppError::BadRequest("Kategorie unbekannt.".into()));
        }
    }
    if let Some(g) = goal {
        let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM goals WHERE id = ? AND user_id = ?")
            .bind(g)
            .bind(user_id)
            .fetch_one(db)
            .await?;
        if n == 0 {
            return Err(AppError::BadRequest("Ziel unbekannt.".into()));
        }
    }
    Ok(())
}

/// A chain follows one habit of the same user and must not loop back to itself.
pub async fn check_chain(db: &SqlitePool, user_id: i64, id: Option<i64>, after: Option<i64>) -> AppResult<()> {
    let Some(mut cur) = after else { return Ok(()) };
    if Some(cur) == id {
        return Err(AppError::BadRequest("Ein Habit kann nicht auf sich selbst folgen.".into()));
    }
    let rows: Vec<(i64, Option<i64>)> = sqlx::query_as("SELECT id, after_id FROM habits WHERE user_id = ?").bind(user_id).fetch_all(db).await?;
    let next_map: HashMap<i64, Option<i64>> = rows.into_iter().collect();
    for _ in 0..30 {
        let Some(&next) = next_map.get(&cur) else {
            return Err(AppError::BadRequest("Das Habit für die Kette gibt es nicht.".into()));
        };
        match next {
            Some(n) if Some(n) == id => return Err(AppError::BadRequest("Die Kette würde sich im Kreis drehen.".into())),
            Some(n) => cur = n,
            None => return Ok(()),
        }
    }
    Err(AppError::BadRequest("Die Kette ist zu lang.".into()))
}

/// All completion days of the user's habits.
pub async fn load_days(db: &SqlitePool, user_id: i64) -> AppResult<HashMap<i64, BTreeSet<NaiveDate>>> {
    let rows: Vec<(i64, String)> = sqlx::query_as(
        "SELECT c.habit_id, c.day FROM checks c JOIN habits h ON h.id = c.habit_id WHERE h.user_id = ? AND c.status = 'done'",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;
    let mut map: HashMap<i64, BTreeSet<NaiveDate>> = HashMap::new();
    for (id, day) in rows {
        if let Ok(d) = parse_day(&day) {
            map.entry(id).or_default().insert(d);
        }
    }
    Ok(map)
}

/// All skipped days of the user's habits (neutral for streaks and strength).
pub async fn load_skips(db: &SqlitePool, user_id: i64) -> AppResult<HashMap<i64, BTreeSet<NaiveDate>>> {
    let mut map = load_skip_rows(db, user_id).await?;
    for (id, days) in pause_days(db, user_id).await? {
        map.entry(id).or_default().extend(days);
    }
    Ok(map)
}

/// Days covered by a pause (all habits or one), expanded per habit.
pub async fn pause_days(db: &SqlitePool, user_id: i64) -> AppResult<HashMap<i64, BTreeSet<NaiveDate>>> {
    let pauses: Vec<(Option<i64>, String, String)> = sqlx::query_as("SELECT habit_id, start_date, end_date FROM pauses WHERE user_id = ?").bind(user_id).fetch_all(db).await?;
    let cal = crate::calsub::vacation_days(db, user_id).await?;
    if pauses.is_empty() && cal.is_empty() {
        return Ok(HashMap::new());
    }
    let ids: Vec<i64> = sqlx::query_scalar("SELECT id FROM habits WHERE user_id = ?").bind(user_id).fetch_all(db).await?;
    let mut map: HashMap<i64, BTreeSet<NaiveDate>> = HashMap::new();
    for (habit, start, end) in pauses {
        let (Ok(mut d), Ok(end)) = (parse_day(&start), parse_day(&end)) else { continue };
        let end = end.min(today() + Duration::days(1));
        let targets: Vec<i64> = match habit {
            Some(h) => vec![h],
            None => ids.clone(),
        };
        let mut n = 0;
        while d <= end && n < 400 {
            for t in &targets {
                map.entry(*t).or_default().insert(d);
            }
            d += Duration::days(1);
            n += 1;
        }
    }
    // Urlaub aus Kalender-Abos pausiert alle Habits.
    for d in cal {
        if d <= today() + Duration::days(1) {
            for id in &ids {
                map.entry(*id).or_default().insert(d);
            }
        }
    }
    Ok(map)
}

async fn load_skip_rows(db: &SqlitePool, user_id: i64) -> AppResult<HashMap<i64, BTreeSet<NaiveDate>>> {
    let rows: Vec<(i64, String)> = sqlx::query_as(
        "SELECT c.habit_id, c.day FROM checks c JOIN habits h ON h.id = c.habit_id WHERE h.user_id = ? AND c.status = 'skip'",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;
    let mut map: HashMap<i64, BTreeSet<NaiveDate>> = HashMap::new();
    for (id, day) in rows {
        if let Ok(d) = parse_day(&day) {
            map.entry(id).or_default().insert(d);
        }
    }
    Ok(map)
}

#[derive(Debug, Clone, Default, sqlx::FromRow)]
struct Entry {
    habit_id: i64,
    status: String,
    value: Option<f64>,
    note: String,
    level: String,
    effort: Option<i64>,
    steps_done: String,
}

async fn load_entries(db: &SqlitePool, user_id: i64, day: NaiveDate) -> AppResult<HashMap<i64, Entry>> {
    let rows: Vec<Entry> = sqlx::query_as(
        "SELECT c.habit_id, c.status, c.value, c.note, c.level, c.effort, c.steps_done FROM checks c JOIN habits h ON h.id = c.habit_id WHERE h.user_id = ? AND c.day = ?",
    )
    .bind(user_id)
    .bind(fmt(day))
    .fetch_all(db)
    .await?;
    Ok(rows.into_iter().map(|e| (e.habit_id, e)).collect())
}

async fn load_week(db: &SqlitePool, user_id: i64, start: NaiveDate) -> AppResult<HashMap<i64, HashMap<String, String>>> {
    let rows: Vec<(i64, String, String)> = sqlx::query_as(
        "SELECT c.habit_id, c.day, c.status FROM checks c JOIN habits h ON h.id = c.habit_id WHERE h.user_id = ? AND c.day >= ? AND c.day <= ?",
    )
    .bind(user_id)
    .bind(fmt(start))
    .bind(fmt(start + Duration::days(6)))
    .fetch_all(db)
    .await?;
    let mut map: HashMap<i64, HashMap<String, String>> = HashMap::new();
    for (id, day, status) in rows {
        map.entry(id).or_default().insert(day, status);
    }
    Ok(map)
}

fn week_cells(h: &Habit, start: NaiveDate, rows: Option<&HashMap<String, String>>, paused: Option<&BTreeSet<NaiveDate>>) -> Vec<WeekCell> {
    let s = h.schedule();
    let now = today();
    (0..7)
        .map(|i| {
            let d = start + Duration::days(i);
            let key = fmt(d);
            let status = rows.and_then(|r| r.get(&key)).map(String::as_str);
            let cell = match status {
                Some("done") => "done",
                Some("part") => "part",
                Some("skip") => "skip",
                _ if paused.is_some_and(|p| p.contains(&d)) => "skip",
                _ if !s.scheduled_on(d) => "off",
                _ if d < h.start() && d <= now => "none",
                _ if d > now => "future",
                _ if s.freq == Freq::Weekly => "none",
                _ if d == now => "open",
                _ => "miss",
            };
            WeekCell { d: key, s: cell }
        })
        .collect()
}

/// What the client wants to store for one habit and day.
#[derive(Debug, Default)]
pub struct CheckChange {
    pub done: bool,
    pub skip: bool,
    pub value: Option<f64>,
    /// `None` keeps the existing note.
    pub note: Option<String>,
    /// Nur die Minimalversion geschafft: zählt als erledigt, wird markiert.
    pub minimal: bool,
    /// Wie schwer es fiel, 1 bis 5. `None` behält den Wert, 0 löscht ihn.
    pub effort: Option<i64>,
    pub steps_done: Option<Vec<bool>>,
}

pub const NOTE_MAX: usize = 500;

/// Stores, changes or clears the entry of a habit for a day. Clearing keeps an existing note.
pub async fn apply_check(db: &SqlitePool, habit: &Habit, day: NaiveDate, c: CheckChange) -> AppResult<()> {
    let old: Option<(String, Option<i64>, String)> =
        sqlx::query_as("SELECT note, effort, steps_done FROM checks WHERE habit_id = ? AND day = ?").bind(habit.id).bind(fmt(day)).fetch_optional(db).await?;
    let note = match c.note {
        Some(n) => {
            let n = n.trim().to_string();
            if n.chars().count() > NOTE_MAX {
                return Err(AppError::BadRequest("Die Notiz ist zu lang.".into()));
            }
            n
        }
        None => old.as_ref().map(|o| o.0.clone()).unwrap_or_default(),
    };
    let mut effort = match c.effort {
        Some(0) => None,
        Some(e) if (1..=5).contains(&e) => Some(e),
        Some(_) => return Err(AppError::BadRequest("Die Anstrengung geht von 1 bis 5.".into())),
        None => old.as_ref().and_then(|o| o.1),
    };
    let steps_done = match c.steps_done {
        Some(mut v) => {
            v.truncate(habit.steps.len());
            serde_json::to_string(&v).unwrap_or_else(|_| "[]".into())
        }
        None => old.as_ref().map(|o| o.2.clone()).unwrap_or_else(|| "[]".into()),
    };
    let counting = habit.kind == "count";
    let quit = habit.mode == "quit";
    let value = match (counting, c.value, c.done) {
        (true, Some(v), _) => {
            if !v.is_finite() || !(0.0..=1_000_000.0).contains(&v) {
                return Err(AppError::BadRequest("Ungültiger Wert.".into()));
            }
            Some(v)
        }
        (true, None, true) if c.minimal => Some(habit.minimal_target.unwrap_or(habit.target)),
        (true, None, true) => Some(habit.target),
        _ => None,
    };
    let mut level = "full";
    let status = if c.skip {
        "skip"
    } else if counting && value.is_some() {
        let v = value.unwrap_or(0.0);
        if quit {
            // Abbauen: das Ziel ist eine Obergrenze, 0 ist das Beste.
            if v <= habit.target { "done" } else { "part" }
        } else if v >= habit.target {
            "done"
        } else if habit.minimal_target.is_some_and(|m| v >= m) {
            level = "min";
            "done"
        } else if v > 0.0 {
            "part"
        } else {
            "none"
        }
    } else if c.done {
        if c.minimal && !habit.minimal.is_empty() {
            level = "min";
        }
        "done"
    } else {
        "none"
    };
    if status == "none" || status == "skip" {
        effort = None;
    }
    if status == "skip" {
        check_joker(db, habit, day).await?;
    }
    let has_steps = steps_done != "[]" && steps_done.contains("true");
    if status == "none" && note.is_empty() && effort.is_none() && !has_steps {
        sqlx::query("DELETE FROM checks WHERE habit_id = ? AND day = ?").bind(habit.id).bind(fmt(day)).execute(db).await?;
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO checks (habit_id, day, status, value, note, level, effort, steps_done) VALUES (?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(habit_id, day) DO UPDATE SET status = excluded.status, value = excluded.value, note = excluded.note, level = excluded.level, effort = excluded.effort, steps_done = excluded.steps_done",
    )
    .bind(habit.id)
    .bind(fmt(day))
    .bind(status)
    .bind(if status == "skip" || status == "none" { None } else { value })
    .bind(note)
    .bind(level)
    .bind(effort)
    .bind(steps_done)
    .execute(db)
    .await?;
    // Nachtragen vor dem Startdatum: Start rückt auf diesen Tag, damit der Tag sichtbar bleibt und zählt.
    if day < habit.start() {
        sqlx::query("UPDATE habits SET start_date = ? WHERE id = ?").bind(fmt(day)).bind(habit.id).execute(db).await?;
    }
    Ok(())
}

/// Joker-Tage (Opt-in): Überspringen kostet einen Joker, pro Habit und Monat gibt es `jokers_per_month`.
/// Ein schon übersprungener Tag kostet nichts. Bei 0 ist Überspringen unbegrenzt.
async fn check_joker(db: &SqlitePool, habit: &Habit, day: NaiveDate) -> AppResult<()> {
    let limit: i64 = sqlx::query_scalar("SELECT u.jokers_per_month FROM users u JOIN habits h ON h.user_id = u.id WHERE h.id = ?").bind(habit.id).fetch_one(db).await?;
    if limit == 0 {
        return Ok(());
    }
    let already: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM checks WHERE habit_id = ? AND day = ? AND status = 'skip'").bind(habit.id).bind(fmt(day)).fetch_one(db).await?;
    if already > 0 {
        return Ok(());
    }
    let (from, to) = month_bounds(day);
    let used: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM checks WHERE habit_id = ? AND status = 'skip' AND day >= ? AND day <= ?").bind(habit.id).bind(fmt(from)).bind(fmt(to)).fetch_one(db).await?;
    if used >= limit {
        return Err(AppError::BadRequest(format!("Alle {limit} Joker dieses Monats sind verbraucht.")));
    }
    Ok(())
}

pub fn month_bounds(day: NaiveDate) -> (NaiveDate, NaiveDate) {
    let from = day.with_day(1).unwrap_or(day);
    (from, from + chrono::Months::new(1) - Duration::days(1))
}

pub async fn set_check(db: &SqlitePool, habit: &Habit, day: NaiveDate, done: bool) -> AppResult<()> {
    apply_check(db, habit, day, CheckChange { done, ..Default::default() }).await
}

// ---------------------------------------------------------------- Heute

#[derive(Debug, Serialize)]
pub struct Item {
    pub habit: Habit,
    pub done: bool,
    /// Needs a check on this day (open and scheduled).
    pub open: bool,
    /// Done today or, for weekly habits, the weekly target is already met.
    pub complete: bool,
    pub week_done: u32,
    pub week_target: u32,
    pub streak: u32,
    pub best: u32,
    pub skipped: bool,
    /// Covered by a pause or vacation.
    pub paused: bool,
    /// People who share this habit (0 = not shared).
    pub members: u32,
    /// Progress of a counting habit (also below the target).
    pub value: Option<f64>,
    pub note: String,
    pub effort: Option<i64>,
    /// Habit strength 0 to 1.
    pub strength: f64,
    /// Days since the last completion relative to the interval (1.2 = 20 percent overdue).
    pub overdue: f64,
    /// The Monday to Sunday week of the shown day, one cell per day.
    pub week: Vec<WeekCell>,
    /// Zeitfenster der Routine für den Tagestyp dieses Tages.
    pub slot: Option<crate::routine::Slot>,
    /// Minimalversion statt voller Leistung (zählt als erledigt).
    pub minimal_done: bool,
    /// Übrige Joker in diesem Monat, nur wenn Joker-Tage eingeschaltet sind.
    pub jokers_left: Option<i64>,
    pub steps_done: Vec<bool>,
}

#[derive(Debug, Serialize)]
pub struct WeekCell {
    pub d: String,
    /// done, part, skip, miss (scheduled and open in the past), open (today), none (flexible weekly), future, off (not scheduled)
    pub s: &'static str,
}

#[derive(Debug, Serialize)]
pub struct Summary {
    pub total: u32,
    pub complete: u32,
    pub open: u32,
}

#[derive(Debug, Serialize)]
pub struct Today {
    pub mood: Option<Mood>,
    /// Tagestyp des Tages nach den Einstellungen der Person.
    pub day_type: crate::daytypes::DayInfo,
    pub date: String,
    pub is_today: bool,
    pub items: Vec<Item>,
    pub summary: Summary,
}

pub async fn today_view(db: &SqlitePool, user_id: i64, date: NaiveDate) -> AppResult<Today> {
    let habits = list_habits(db, user_id, false).await?;
    let days = load_days(db, user_id).await?;
    let pauses = pause_days(db, user_id).await?;
    let mut skips = load_skip_rows(db, user_id).await?;
    for (id, d) in &pauses {
        skips.entry(*id).or_default().extend(d);
    }
    let counts = crate::sharing::member_counts(db, &habits).await?;
    let entries = load_entries(db, user_id, date).await?;
    let week_start = schedule::week_start(date);
    let week_rows = load_week(db, user_id, week_start).await?;
    let empty = BTreeSet::new();
    let day_type = crate::daytypes::day_info(db, user_id, date).await?;
    let jokers: i64 = sqlx::query_scalar("SELECT jokers_per_month FROM users WHERE id = ?").bind(user_id).fetch_one(db).await?;
    let mut joker_used: HashMap<i64, i64> = HashMap::new();
    if jokers > 0 {
        let (from, to) = month_bounds(date);
        let rows: Vec<(i64, i64)> = sqlx::query_as(
            "SELECT c.habit_id, COUNT(*) FROM checks c JOIN habits h ON h.id = c.habit_id WHERE h.user_id = ? AND c.status = 'skip' AND c.day >= ? AND c.day <= ? GROUP BY c.habit_id",
        )
        .bind(user_id)
        .bind(fmt(from))
        .bind(fmt(to))
        .fetch_all(db)
        .await?;
        joker_used = rows.into_iter().collect();
    }
    let mut items = Vec::new();
    for h in habits {
        let s = h.schedule();
        let set = days.get(&h.id).unwrap_or(&empty);
        let skip_set = skips.get(&h.id).unwrap_or(&empty);
        let entry = entries.get(&h.id).cloned().unwrap_or_default();
        let done = set.contains(&date);
        let paused = pauses.get(&h.id).is_some_and(|p| p.contains(&date));
        let skipped = entry.status == "skip" || (paused && !done);
        let week_done = schedule::week_count(set, date);
        let week_target = if s.freq == Freq::Weekly { s.per_week } else { 0 };
        let scheduled = h.base_schedule().scheduled_on(date) && h.applies(&day_type);
        if !scheduled && !done {
            continue;
        }
        if h.start() > date && !done {
            continue;
        }
        if h.end_date.as_deref().and_then(|s| parse_day(s).ok()).is_some_and(|e| date > e) && !done {
            continue;
        }
        let weekly_met = s.freq == Freq::Weekly && week_done >= s.per_week;
        let (streak, best) = h.streaks(set, skip_set, date);
        let mut steps_done: Vec<bool> = serde_json::from_str(&entry.steps_done).unwrap_or_default();
        steps_done.resize(h.steps.len(), done);
        items.push(Item {
            open: !done && !weekly_met && !skipped,
            complete: done || weekly_met || skipped,
            skipped,
            paused,
            members: h.share_code.as_ref().and_then(|c| counts.get(c)).copied().unwrap_or(0),
            value: entry.value,
            note: entry.note,
            effort: entry.effort,
            steps_done,
            strength: schedule::strength(&s, h.start(), set, skip_set, date),
            overdue: schedule::overdue_ratio(&s, h.start(), set, date),
            week: week_cells(&h, week_start, week_rows.get(&h.id), pauses.get(&h.id)),
            slot: h.slot_for(&day_type),
            minimal_done: done && entry.level == "min",
            jokers_left: if jokers > 0 { Some((jokers - joker_used.get(&h.id).copied().unwrap_or(0)).max(0)) } else { None },
            done,
            week_done,
            week_target,
            streak,
            best,
            habit: h,
        });
    }
    let summary = Summary {
        total: items.len() as u32,
        complete: items.iter().filter(|i| i.complete).count() as u32,
        open: items.iter().filter(|i| i.open).count() as u32,
    };
    let mood = crate::mood::get(db, user_id, date).await?;
    Ok(Today { mood, day_type, date: fmt(date), is_today: date == today(), items, summary })
}

// ---------------------------------------------------------------- Statistik

#[derive(Debug, Default, Deserialize)]
pub struct Filter {
    pub habit: Option<i64>,
    pub category: Option<i64>,
    pub goal: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct HabitStat {
    pub id: i64,
    pub title: String,
    pub icon: String,
    pub color: String,
    pub streak: u32,
    pub best: u32,
    pub total: u32,
    pub rate30: f64,
    pub strength: f64,
}

#[derive(Debug, Serialize)]
pub struct Stats {
    pub year: i32,
    pub first_year: i32,
    pub days: BTreeMap<String, u32>,
    pub max: u32,
    pub total: u32,
    pub year_total: u32,
    pub active_days: u32,
    pub best_streak: u32,
    pub current_streak: u32,
    pub rate30: f64,
    pub weekdays: [u32; 7],
    pub months: [u32; 12],
    pub habits: Vec<HabitStat>,
}

fn matches(h: &Habit, f: &Filter) -> bool {
    f.habit.is_none_or(|v| v == h.id)
        && f.category.is_none_or(|v| Some(v) == h.category_id)
        && f.goal.is_none_or(|v| Some(v) == h.goal_id)
}

fn rate(h: &Habit, set: &BTreeSet<NaiveDate>, end: NaiveDate, window: i64) -> f64 {
    let from = (end - Duration::days(window - 1)).max(h.start());
    let expected = h.schedule().expected(from, end);
    if expected <= 0.0 {
        return 0.0;
    }
    let done = set.range(from..=end).count() as f64;
    (done / expected).min(1.0)
}

pub async fn stats(db: &SqlitePool, user_id: i64, year: Option<i32>, f: &Filter) -> AppResult<Stats> {
    let now = today();
    let year = year.unwrap_or_else(|| now.year()).clamp(2000, now.year() + 1);
    let all = list_habits(db, user_id, f.habit.is_some()).await?;
    let habits: Vec<Habit> = all.into_iter().filter(|h| matches(h, f)).collect();
    let days = load_days(db, user_id).await?;
    let skips = load_skips(db, user_id).await?;
    let empty = BTreeSet::new();

    let mut per_day: BTreeMap<NaiveDate, u32> = BTreeMap::new();
    let mut stats_out = Vec::new();
    let (mut total, mut rate_sum, mut rate_n) = (0u32, 0.0, 0u32);
    let mut best_streak = 0;
    let mut current_streak = 0;
    let mut first_year = now.year();
    for h in &habits {
        let set = days.get(&h.id).unwrap_or(&empty);
        for d in set {
            *per_day.entry(*d).or_default() += 1;
        }
        if let Some(first) = set.iter().next() {
            first_year = first_year.min(first.year());
        }
        let (streak, best) = h.streaks(set, skips.get(&h.id).unwrap_or(&empty), now);
        let r = rate(h, set, now, 30);
        total += set.len() as u32;
        rate_sum += r;
        rate_n += 1;
        best_streak = best_streak.max(best);
        current_streak = current_streak.max(streak);
        stats_out.push(HabitStat {
            id: h.id,
            title: h.title.clone(),
            icon: h.icon.clone(),
            color: h.color.clone(),
            streak,
            best,
            total: set.len() as u32,
            rate30: r,
            strength: schedule::strength(&h.schedule(), h.start(), set, skips.get(&h.id).unwrap_or(&empty), now),
        });
    }

    let mut weekdays = [0u32; 7];
    let mut months = [0u32; 12];
    let mut year_days = BTreeMap::new();
    let mut year_total = 0;
    // Nachgetragene Summen: zählen in Gesamt, Jahr und Monat (nach Enddatum), nicht in Serien, Heatmap und Wochentagen.
    for (hid, _from, to, n) in crate::backfill::all_for_user(db, user_id).await? {
        if !habits.iter().any(|h| h.id == hid) {
            continue;
        }
        let n = n.max(0) as u32;
        total += n;
        if let Some(st) = stats_out.iter_mut().find(|x| x.id == hid) {
            st.total += n;
        }
        if let Ok(d) = parse_day(&to) {
            if d.year() == year {
                months[d.month0() as usize] += n;
                year_total += n;
            }
        }
    }
    for (d, n) in &per_day {
        weekdays[d.weekday().num_days_from_monday() as usize] += n;
        if d.year() == year {
            months[d.month0() as usize] += n;
            year_total += n;
            year_days.insert(fmt(*d), *n);
        }
    }
    Ok(Stats {
        year,
        first_year,
        max: year_days.values().copied().max().unwrap_or(0),
        days: year_days,
        total,
        year_total,
        active_days: per_day.len() as u32,
        best_streak,
        current_streak,
        rate30: if rate_n > 0 { rate_sum / rate_n as f64 } else { 0.0 },
        weekdays,
        months,
        habits: stats_out,
    })
}

// ---------------------------------------------------------------- Ziele

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct Category {
    pub id: i64,
    pub name: String,
    pub color: String,
    pub sort: i64,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct GoalRow {
    pub id: i64,
    pub title: String,
    pub color: String,
    pub target_date: Option<String>,
    pub archived: bool,
    pub unit: String,
    pub start_value: Option<f64>,
    pub target_value: Option<f64>,
    pub start_date: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct GoalOut {
    #[serde(flatten)]
    pub goal: GoalRow,
    pub habit_ids: Vec<i64>,
    pub rate30: f64,
    /// Letzter Messwert (oder Startwert), falls das Ziel messbar ist.
    pub current: Option<f64>,
    /// Anteil des Weges von Start zu Ziel, 0 bis 1.
    pub progress: Option<f64>,
    /// Anteil, der nach Zeitplan (Start bis Zieldatum) erreicht sein sollte.
    pub expected: Option<f64>,
    pub on_track: Option<bool>,
    pub days_left: Option<i64>,
    pub values: Vec<(String, f64)>,
}

type GoalCalc = (Option<f64>, Option<f64>, Option<f64>, Option<bool>, Option<i64>);

/// Fortschritt eines messbaren Ziels. Die Richtung ergibt sich aus Start und Ziel
/// (Abnehmen: Ziel kleiner als Start, Aufbauen: Ziel größer).
fn goal_progress(g: &GoalRow, values: &[(String, f64)], now: NaiveDate) -> GoalCalc {
    let end = g.target_date.as_deref().and_then(|d| parse_day(d).ok());
    let days_left = end.map(|e| (e - now).num_days());
    let (Some(start), Some(target)) = (g.start_value, g.target_value) else {
        return (values.last().map(|v| v.1), None, None, None, days_left);
    };
    let current = values.last().map(|v| v.1).unwrap_or(start);
    let span = target - start;
    let progress = if span.abs() < f64::EPSILON { 1.0 } else { ((current - start) / span).clamp(0.0, 1.0) };
    let begin = g.start_date.as_deref().and_then(|d| parse_day(d).ok()).or_else(|| values.first().and_then(|v| parse_day(&v.0).ok()));
    let expected = match (begin, end) {
        (Some(b), Some(e)) if e > b => Some((((now - b).num_days() as f64) / ((e - b).num_days() as f64)).clamp(0.0, 1.0)),
        _ => None,
    };
    let on_track = expected.map(|x| progress + 0.05 >= x);
    (Some(current), Some(progress), expected, on_track, days_left)
}

pub async fn goals(db: &SqlitePool, user_id: i64) -> AppResult<Vec<GoalOut>> {
    let rows = sqlx::query_as::<_, GoalRow>(
        "SELECT id, title, color, target_date, archived, unit, start_value, target_value, start_date FROM goals WHERE user_id = ? ORDER BY archived, id",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?;
    let habits = list_habits(db, user_id, false).await?;
    let days = load_days(db, user_id).await?;
    let empty = BTreeSet::new();
    let now = today();
    let mut all_values: HashMap<i64, Vec<(String, f64)>> = HashMap::new();
    for (gid, day, v) in sqlx::query_as::<_, (i64, String, f64)>(
        "SELECT v.goal_id, v.day, v.value FROM goal_values v JOIN goals g ON g.id = v.goal_id WHERE g.user_id = ? ORDER BY v.day",
    )
    .bind(user_id)
    .fetch_all(db)
    .await?
    {
        all_values.entry(gid).or_default().push((day, v));
    }
    Ok(rows
        .into_iter()
        .map(|g| {
            let values = all_values.remove(&g.id).unwrap_or_default();
            let (current, progress, expected, on_track, days_left) = goal_progress(&g, &values, now);
            let mine: Vec<&Habit> = habits.iter().filter(|h| h.goal_id == Some(g.id)).collect();
            let rate30 = if mine.is_empty() {
                0.0
            } else {
                mine.iter().map(|h| rate(h, days.get(&h.id).unwrap_or(&empty), now, 30)).sum::<f64>() / mine.len() as f64
            };
            GoalOut { habit_ids: mine.iter().map(|h| h.id).collect(), rate30, current, progress, expected, on_track, days_left, values, goal: g }
        })
        .collect())
}

// ---------------------------------------------------------------- Widgets

#[derive(Debug, Serialize)]
pub struct StreakEntry {
    pub title: String,
    pub icon: String,
    pub color: String,
    pub streak: u32,
}

#[derive(Debug, Serialize)]
pub struct WidgetData {
    pub name: String,
    pub date: String,
    pub total: u32,
    pub complete: u32,
    pub streaks: Vec<StreakEntry>,
    /// Completions per day for the last 18 weeks, ending today.
    pub heat: BTreeMap<String, u32>,
    pub max: u32,
    pub week_start: String,
}

pub async fn widget_data(db: &SqlitePool, user_id: i64, name: String) -> AppResult<WidgetData> {
    let now = today();
    let view = today_view(db, user_id, now).await?;
    let mut streaks: Vec<StreakEntry> = view
        .items
        .iter()
        .filter(|i| i.streak > 0)
        .map(|i| StreakEntry { title: i.habit.title.clone(), icon: i.habit.icon.clone(), color: i.habit.color.clone(), streak: i.streak })
        .collect();
    streaks.sort_by(|a, b| b.streak.cmp(&a.streak));
    streaks.truncate(5);
    let from = schedule::week_start(now) - Duration::days(7 * 17);
    let rows: Vec<(String, i64)> = sqlx::query_as(
        "SELECT c.day, COUNT(*) FROM checks c JOIN habits h ON h.id = c.habit_id
         WHERE h.user_id = ? AND h.archived = 0 AND c.status = 'done' AND c.day >= ? AND c.day <= ? GROUP BY c.day",
    )
    .bind(user_id)
    .bind(fmt(from))
    .bind(fmt(now))
    .fetch_all(db)
    .await?;
    let heat: BTreeMap<String, u32> = rows.into_iter().map(|(d, n)| (d, n as u32)).collect();
    Ok(WidgetData {
        name,
        date: view.date,
        total: view.summary.total,
        complete: view.summary.complete,
        max: heat.values().copied().max().unwrap_or(0),
        streaks,
        heat,
        week_start: fmt(from),
    })
}
