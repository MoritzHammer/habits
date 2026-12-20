//! Evaluation of the optional effort (1 to 5) given when checking a habit.

use std::collections::BTreeMap;

use axum::{
    extract::{Query, State},
    Extension, Json,
};
use chrono::{Datelike, Duration, NaiveDate};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{auth::CurrentUser, error::AppResult, habits, state::AppState};

#[derive(Default, Deserialize)]
pub struct StatsQuery {
    days: Option<i64>,
}

fn avg(v: &[i64]) -> Option<f64> {
    (!v.is_empty()).then(|| v.iter().sum::<i64>() as f64 / v.len() as f64)
}

fn monday(d: NaiveDate) -> NaiveDate {
    d - Duration::days(d.weekday().num_days_from_monday() as i64)
}

/// Average effort overall, by weekday and per habit, with the weekly course and the trend
/// (last 30 days against the 30 days before).
pub async fn stats(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Query(q): Query<StatsQuery>) -> AppResult<Json<Value>> {
    let window = q.days.unwrap_or(90).clamp(14, 730);
    let today = habits::today();
    let from = today - Duration::days(window);
    let rows: Vec<(i64, String, i64)> = sqlx::query_as(
        "SELECT c.habit_id, c.day, c.effort FROM checks c JOIN habits h ON h.id = c.habit_id
         WHERE h.user_id = ? AND c.effort IS NOT NULL AND c.status = 'done' AND c.day >= ? ORDER BY c.day",
    )
    .bind(u.id)
    .bind(habits::fmt(from))
    .fetch_all(&s.db)
    .await?;
    let mut dist = [0i64; 5];
    let mut weekday: Vec<Vec<i64>> = vec![Vec::new(); 7];
    let mut by_habit: BTreeMap<i64, Vec<(NaiveDate, i64)>> = BTreeMap::new();
    let mut all = Vec::new();
    for (hid, day, e) in &rows {
        let Ok(d) = habits::parse_day(day) else { continue };
        if !(1..=5).contains(e) {
            continue;
        }
        dist[(*e - 1) as usize] += 1;
        weekday[d.weekday().num_days_from_monday() as usize].push(*e);
        by_habit.entry(*hid).or_default().push((d, *e));
        all.push(*e);
    }
    // Wochenverlauf: die letzten 12 Wochen, Montag als Schlüssel.
    let week0 = monday(today) - Duration::weeks(11);
    let weeks: Vec<String> = (0..12).map(|i| habits::fmt(week0 + Duration::weeks(i))).collect();
    let recent_from = today - Duration::days(29);
    let prev_from = today - Duration::days(59);
    let list = habits::list_habits(&s.db, u.id, false).await?;
    let mut per_habit = Vec::new();
    for h in &list {
        let Some(v) = by_habit.get(&h.id) else { continue };
        let vals: Vec<i64> = v.iter().map(|x| x.1).collect();
        let recent: Vec<i64> = v.iter().filter(|x| x.0 >= recent_from).map(|x| x.1).collect();
        let prev: Vec<i64> = v.iter().filter(|x| x.0 >= prev_from && x.0 < recent_from).map(|x| x.1).collect();
        let series: Vec<Option<f64>> = (0..12)
            .map(|i| {
                let a = week0 + Duration::weeks(i);
                let b = a + Duration::weeks(1);
                avg(&v.iter().filter(|x| x.0 >= a && x.0 < b).map(|x| x.1).collect::<Vec<_>>())
            })
            .collect();
        // Mindestens zwei Werte je Zeitraum, sonst ist die Veränderung Zufall.
        let trend = (recent.len() >= 2 && prev.len() >= 2).then(|| avg(&recent).unwrap_or(0.0) - avg(&prev).unwrap_or(0.0));
        per_habit.push(json!({ "id": h.id, "title": h.title, "icon": h.icon, "color": h.color, "avg": avg(&vals), "n": vals.len(), "trend": trend, "series": series }));
    }
    per_habit.sort_by(|a, b| b["avg"].as_f64().partial_cmp(&a["avg"].as_f64()).unwrap_or(std::cmp::Ordering::Equal));
    let weekdays: Vec<Option<f64>> = weekday.iter().map(|v| avg(v)).collect();
    Ok(Json(json!({ "days": window, "tracked": all.len(), "avg": avg(&all), "distribution": dist, "weekdays": weekdays, "weeks": weeks, "habits": per_habit })))
}
