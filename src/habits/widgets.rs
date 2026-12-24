use std::collections::BTreeMap;

use chrono::Duration;
use serde::Serialize;
use sqlx::SqlitePool;

use crate::{
    error::AppResult,
    schedule::{self},
};


use super::*;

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

