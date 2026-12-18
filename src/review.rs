//! Weekly review: how the last week went compared with the one before.

use std::collections::{BTreeSet, HashMap};

use axum::{
    extract::{Query, State},
    Extension, Json,
};
use chrono::{Datelike, Duration, Months, NaiveDate};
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
    /// week (default), month or year.
    period: Option<String>,
    /// Any day (YYYY-MM-DD) or, for months, YYYY-MM inside the period. Default is the last finished period.
    at: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Period {
    Week,
    Month,
    Year,
}

impl Period {
    fn prev_word(self) -> &'static str {
        match self {
            Period::Week => "Vorwoche",
            Period::Month => "Vormonat",
            Period::Year => "Vorjahr",
        }
    }
    fn name(self) -> &'static str {
        match self {
            Period::Week => "week",
            Period::Month => "month",
            Period::Year => "year",
        }
    }
}

fn prev_phrase(p: Period) -> &'static str {
    match p {
        Period::Week => "in der Vorwoche",
        Period::Month => "im Vormonat",
        Period::Year => "im Vorjahr",
    }
}

fn first_of_month(d: NaiveDate) -> NaiveDate {
    d.with_day(1).unwrap_or(d)
}

/// First and last day of the period that contains `d`.
fn bounds(p: Period, d: NaiveDate) -> (NaiveDate, NaiveDate) {
    match p {
        Period::Week => {
            let s = schedule::week_start(d);
            (s, s + Duration::days(6))
        }
        Period::Month => {
            let s = first_of_month(d);
            (s, s + Months::new(1) - Duration::days(1))
        }
        Period::Year => (NaiveDate::from_ymd_opt(d.year(), 1, 1).unwrap_or(d), NaiveDate::from_ymd_opt(d.year(), 12, 31).unwrap_or(d)),
    }
}

/// The period before the one that starts on `start`.
fn before(p: Period, start: NaiveDate) -> (NaiveDate, NaiveDate) {
    bounds(p, start - Duration::days(1))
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
    let period = match q.period.as_deref() {
        None | Some("week") => Period::Week,
        Some("month") => Period::Month,
        Some("year") => Period::Year,
        Some(_) => return Err(crate::error::AppError::BadRequest("Zeitraum: week, month oder year.".into())),
    };
    let anchor = match q.at.as_deref().or(q.week.as_deref()) {
        Some(a) if a.len() == 7 => habits::parse_day(&format!("{a}-01"))?,
        Some(a) => habits::parse_day(a)?,
        None => before(period, bounds(period, now).0).0,
    };
    let (start, full_end) = bounds(period, anchor);
    // Läuft der Zeitraum noch, zählt er nur bis heute.
    let end = full_end.min(now);
    let (prev_start, prev_end) = before(period, start);
    let list = habits::list_habits(&s.db, u.id, false).await?;
    let days = habits::load_days(&s.db, u.id).await?;
    let skips = habits::load_skips(&s.db, u.id).await?;
    let this = rows(&list, &days, &skips, start, end);
    let prev = rows(&list, &days, &skips, prev_start, prev_end);
    let (r, pr) = (rate(&this), rate(&prev));
    let done: f64 = this.iter().map(|r| r.done).sum();
    let expected: f64 = this.iter().map(|r| r.expected).sum();

    // Balken: Woche und Monat je Tag, Jahr je Monat.
    let per_day: Vec<usize> = match period {
        Period::Year => (1..=12u32)
            .map(|m| {
                let (ms, me) = bounds(Period::Month, NaiveDate::from_ymd_opt(start.year(), m, 1).unwrap_or(start));
                days.values().map(|set| set.range(ms..=me).count()).sum()
            })
            .collect(),
        _ => {
            let n = (full_end - start).num_days() + 1;
            (0..n).map(|i| { let d = start + Duration::days(i); days.values().filter(|set| set.contains(&d)).count() }).collect()
        }
    };
    let ranked: Vec<&Row> = this.iter().filter(|r| r.expected >= 1.0).collect();
    let best = ranked.iter().max_by(|a, b| (a.done / a.expected).total_cmp(&(b.done / b.expected)).then(a.expected.total_cmp(&b.expected)));
    let weakest = ranked.iter().min_by(|a, b| (a.done / a.expected).total_cmp(&(b.done / b.expected)));
    let empty = BTreeSet::new();
    let longest = list
        .iter()
        .map(|h| (h, schedule::streaks(&h.schedule(), h.start(), days.get(&h.id).unwrap_or(&empty), skips.get(&h.id).unwrap_or(&empty), end.min(now)).0))
        .max_by_key(|(_, n)| *n)
        .filter(|(_, n)| *n >= 2);
    let (mood, prev_mood) = (mood_avg(&s, u.id, start, end).await?, mood_avg(&s, u.id, prev_start, prev_end).await?);

    let mut lines = Vec::new();
    if let Some(r) = r {
        let mut l = format!("{} von {} Einträgen geschafft ({} %)", de(done, 0), de(expected.round(), 0), (r * 100.0).round());
        if let Some(p) = pr {
            let delta = ((r - p) * 100.0).round() as i64;
            l.push_str(&match delta {
                0 => format!(", so viel wie {}.", prev_phrase(period)),
                d if d > 0 => format!(", {d} Prozentpunkte mehr als {}.", prev_phrase(period)),
                d => format!(", {} Prozentpunkte weniger als {}.", -d, prev_phrase(period)),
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
            Some(p) => format!("Stimmung im Schnitt {} ({} {}).", de(m, 1), period.prev_word(), de(p, 1)),
            None => format!("Stimmung im Schnitt {}.", de(m, 1)),
        });
    }

    Ok(Json(json!({
        "period": period.name(),
        "week_start": habits::fmt(start),
        "week_end": habits::fmt(full_end),
        "prev_start": habits::fmt(prev_start),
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
