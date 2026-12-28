//! Data access and read models for habits, today view, statistics and widgets.

use std::collections::{BTreeSet, HashMap};

use chrono::{Datelike, Duration, NaiveDate};
use serde::Serialize;
use sqlx::SqlitePool;

use crate::{
    error::{AppError, AppResult},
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
    /// Zustellweg: all, app (Push, ntfy) oder calendar (Radicale).
    pub remind_via: String,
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
pub const PRIORITIES: [&str; 3] = ["must", "should", "nice"];

pub const HABIT_COLS: &str = "id, uid, title, icon, color, category_id, goal_id, freq, per_week, weekdays, reminder_time, \
    reminder_days, start_date, archived, sort, sync_status, sync_error, kind, target, unit, reminder_extra, reminder_lead, remind_via, after_id, share_code, is_public, public_fields, nudge, mode, minimal, minimal_target, priority, interval_days, end_date, steps";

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
            reminder_time, reminder_days, start_date, archived, sort, sync_status, kind, target, unit, reminder_extra, reminder_lead, remind_via, after_id,
            nudge, mode, minimal, minimal_target, priority, interval_days, end_date, steps)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'pending', ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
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
    .bind(&input.remind_via)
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
    let mut tx = crate::state::begin_write(&db).await?;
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
    if status == "done" || status == "part" {
        crate::proof::require_for_done(db, habit, &fmt(day)).await?;
    } else if status == "none" {
        crate::proof::drop_for_day(db, habit.id, &fmt(day)).await?;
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


mod goals;
mod input;
mod stats;
mod today;
mod widgets;
pub use goals::*;
pub use input::*;
pub use stats::*;
pub use today::*;
pub use widgets::*;
