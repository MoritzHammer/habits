//! Weekly review: how the last week went compared with the one before.

use std::collections::{BTreeSet, HashMap};

use axum::{
    extract::{Query, State},
    Extension, Json,
};
use chrono::{Duration, NaiveDate};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    auth::CurrentUser,
    error::AppResult,
    habits::{self, Habit},
    schedule,
    state::AppState,
};

#[derive(Deserialize)]
pub struct ReviewQuery {
    /// Any day of the week to review. Default is the last finished week.
    week: Option<String>,
}

struct Row<'a> {
    habit: &'a Habit,
    done: f64,
    expected: f64,
}

fn de(v: f64, digits: usize) -> String {
    format!("{v:.digits$}").replace('.', ",")
}

fn rows<'a>(
    list: &'a [Habit],
    days: &HashMap<i64, BTreeSet<NaiveDate>>,
    skips: &HashMap<i64, BTreeSet<NaiveDate>>,
    from: NaiveDate,
    to: NaiveDate,
) -> Vec<Row<'a>> {
    let empty = BTreeSet::new();
    list.iter()
        .filter(|h| h.start() <= to)
        .map(|h| {
            let s = h.schedule();
            let begin = from.max(h.start());
            let mut expected = s.expected(begin, to);
            if s.freq != schedule::Freq::Weekly {
                let mut d = begin;
                while d <= to {
                    if s.scheduled_on(d) && skips.get(&h.id).is_some_and(|k| k.contains(&d)) {
                        expected -= 1.0;
                    }
                    d += Duration::days(1);
                }
            }
            let done = days.get(&h.id).unwrap_or(&empty).range(from..=to).count() as f64;
            Row { habit: h, done, expected: expected.max(0.0) }
        })
        .collect()
}

fn rate(rows: &[Row]) -> Option<f64> {
    let expected: f64 = rows.iter().map(|r| r.expected).sum();
    (expected > 0.0).then(|| rows.iter().map(|r| r.done.min(r.expected)).sum::<f64>() / expected)
}

async fn mood_avg(s: &AppState, user_id: i64, from: NaiveDate, to: NaiveDate) -> AppResult<Option<f64>> {
    Ok(sqlx::query_scalar("SELECT AVG(mood) FROM moods WHERE user_id = ? AND day >= ? AND day <= ? AND mood IS NOT NULL")
        .bind(user_id)
        .bind(habits::fmt(from))
        .bind(habits::fmt(to))
        .fetch_one(&s.db)
        .await?)
}

pub async fn review(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Query(q): Query<ReviewQuery>) -> AppResult<Json<Value>> {
    let now = habits::today();
    let start = match q.week.as_deref() {
        Some(w) => schedule::week_start(habits::parse_day(w)?),
        None => schedule::week_start(now) - Duration::days(7),
    };
    let end = start + Duration::days(6);
    let prev_start = start - Duration::days(7);
    let list = habits::list_habits(&s.db, u.id, false).await?;
    let days = habits::load_days(&s.db, u.id).await?;
    let skips = habits::load_skips(&s.db, u.id).await?;
    let this = rows(&list, &days, &skips, start, end);
    let prev = rows(&list, &days, &skips, prev_start, start - Duration::days(1));
    let (r, pr) = (rate(&this), rate(&prev));
    let done: f64 = this.iter().map(|r| r.done).sum();
    let expected: f64 = this.iter().map(|r| r.expected).sum();

    let mut per_day = Vec::new();
    for i in 0..7 {
        let d = start + Duration::days(i);
        per_day.push(days.values().filter(|set| set.contains(&d)).count());
    }
    let ranked: Vec<&Row> = this.iter().filter(|r| r.expected >= 1.0).collect();
    let best = ranked.iter().max_by(|a, b| (a.done / a.expected).total_cmp(&(b.done / b.expected)).then(a.expected.total_cmp(&b.expected)));
    let weakest = ranked.iter().min_by(|a, b| (a.done / a.expected).total_cmp(&(b.done / b.expected)));
    let empty = BTreeSet::new();
    let longest = list
        .iter()
        .map(|h| (h, schedule::streaks(&h.schedule(), h.start(), days.get(&h.id).unwrap_or(&empty), skips.get(&h.id).unwrap_or(&empty), end.min(now)).0))
        .max_by_key(|(_, n)| *n)
        .filter(|(_, n)| *n >= 2);
    let (mood, prev_mood) = (mood_avg(&s, u.id, start, end).await?, mood_avg(&s, u.id, prev_start, start - Duration::days(1)).await?);

    let mut lines = Vec::new();
    if let Some(r) = r {
        let mut l = format!("{} von {} Einträgen geschafft ({} %)", de(done, 0), de(expected.round(), 0), (r * 100.0).round());
        if let Some(p) = pr {
            let delta = ((r - p) * 100.0).round() as i64;
            l.push_str(&match delta {
                0 => ", so viel wie in der Vorwoche.".to_string(),
                d if d > 0 => format!(", {d} Prozentpunkte mehr als in der Vorwoche."),
                d => format!(", {} Prozentpunkte weniger als in der Vorwoche.", -d),
            });
        } else {
            l.push('.');
        }
        lines.push(l);
    }
    if let Some(b) = best.filter(|b| b.done > 0.0) {
        lines.push(format!("Am besten lief {}: {} von {}.", b.habit.title, de(b.done, 0), de(b.expected.round(), 0)));
    }
    if let Some(w) = weakest.filter(|w| w.done < w.expected && best.is_none_or(|b| b.habit.id != w.habit.id)) {
        lines.push(format!("Am meisten gehangen hat {}: {} von {}.", w.habit.title, de(w.done, 0), de(w.expected.round(), 0)));
    }
    if let Some((h, n)) = &longest {
        lines.push(format!("Längste laufende Serie: {n} bei {}.", h.title));
    }
    if let Some(m) = mood {
        lines.push(match prev_mood {
            Some(p) => format!("Stimmung im Schnitt {} (Vorwoche {}).", de(m, 1), de(p, 1)),
            None => format!("Stimmung im Schnitt {}.", de(m, 1)),
        });
    }

    Ok(Json(json!({
        "week_start": habits::fmt(start),
        "week_end": habits::fmt(end),
        "has_data": expected > 0.0 || done > 0.0,
        "done": done,
        "expected": (expected * 10.0).round() / 10.0,
        "rate": r,
        "prev_rate": pr,
        "per_day": per_day,
        "mood": mood,
        "prev_mood": prev_mood,
        "lines": lines,
        "habits": this.iter().map(|r| json!({ "id": r.habit.id, "title": r.habit.title, "icon": r.habit.icon, "color": r.habit.color, "done": r.done, "expected": (r.expected * 10.0).round() / 10.0 })).collect::<Vec<_>>(),
    })))
}
