use std::collections::{BTreeSet, HashMap};

use chrono::NaiveDate;
use serde::Serialize;
use sqlx::SqlitePool;

use crate::{
    error::AppResult,
    mood::Mood,
    schedule::{self, Freq},
};


use super::*;

// ---------------------------------------------------------------- Heute

#[derive(Debug, Serialize)]
pub struct Item {
    pub habit: Habit,
    /// Beweis-Modus (photo, photo_ai) oder None.
    pub proof: Option<String>,
    /// Foto dieses Tages, falls vorhanden.
    pub proof_id: Option<i64>,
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
    let (proof_modes, proof_ids) = crate::proof::day_info(db, user_id, date).await?;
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
            proof: proof_modes.get(&h.id).cloned(),
            proof_id: proof_ids.get(&h.id).copied(),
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

