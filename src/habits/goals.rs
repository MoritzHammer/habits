use std::collections::{BTreeSet, HashMap};

use chrono::NaiveDate;
use serde::Serialize;
use sqlx::SqlitePool;

use crate::error::AppResult;


use super::*;
use super::stats::rate;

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

