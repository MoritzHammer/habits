use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike, Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::{
    error::AppResult,
    schedule::{self},
};


use super::*;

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

pub(super) fn rate(h: &Habit, set: &BTreeSet<NaiveDate>, end: NaiveDate, window: i64) -> f64 {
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

