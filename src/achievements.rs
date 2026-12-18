//! Level and badges, computed from the entries. Unlocked badges are stored once so that the app
//! can announce each of them exactly one time.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use axum::{extract::State, http::StatusCode, Extension, Json};
use serde_json::{json, Value};

use crate::{auth::CurrentUser, error::AppResult, habits, schedule, state::AppState};

pub struct Badge {
    pub key: &'static str,
    pub icon: &'static str,
    pub title: &'static str,
    pub desc: &'static str,
    goal: i64,
    metric: Metric,
}

#[derive(Clone, Copy)]
enum Metric {
    Done,
    BestStreak,
    Habits,
    BestDay,
    MoodDays,
    Notes,
    Skips,
}

pub const BADGES: &[Badge] = &[
    Badge { key: "first", icon: "1", title: "Erster Schritt", desc: "Den ersten Eintrag abhaken", goal: 1, metric: Metric::Done },
    Badge { key: "done50", icon: "50", title: "Im Fluss", desc: "50 Einträge erledigt", goal: 50, metric: Metric::Done },
    Badge { key: "done250", icon: "250", title: "Dranbleiber", desc: "250 Einträge erledigt", goal: 250, metric: Metric::Done },
    Badge { key: "done1000", icon: "1K", title: "Tausender", desc: "1000 Einträge erledigt", goal: 1000, metric: Metric::Done },
    Badge { key: "streak7", icon: "7", title: "Eine Woche", desc: "7 Tage in Folge bei einem Habit", goal: 7, metric: Metric::BestStreak },
    Badge { key: "streak30", icon: "30", title: "Ein Monat", desc: "30 in Folge bei einem Habit", goal: 30, metric: Metric::BestStreak },
    Badge { key: "streak100", icon: "100", title: "Hundert", desc: "100 in Folge bei einem Habit", goal: 100, metric: Metric::BestStreak },
    Badge { key: "streak365", icon: "365", title: "Ein ganzes Jahr", desc: "365 in Folge bei einem Habit", goal: 365, metric: Metric::BestStreak },
    Badge { key: "habits3", icon: "3x", title: "Gut aufgestellt", desc: "3 aktive Habits", goal: 3, metric: Metric::Habits },
    Badge { key: "habits6", icon: "6x", title: "Vielseitig", desc: "6 aktive Habits", goal: 6, metric: Metric::Habits },
    Badge { key: "day3", icon: "D3", title: "Dreierpack", desc: "3 Einträge an einem Tag", goal: 3, metric: Metric::BestDay },
    Badge { key: "day5", icon: "D5", title: "Starker Tag", desc: "5 Einträge an einem Tag", goal: 5, metric: Metric::BestDay },
    Badge { key: "mood7", icon: "M7", title: "Auf sich achten", desc: "An 7 Tagen die Stimmung eingetragen", goal: 7, metric: Metric::MoodDays },
    Badge { key: "notes10", icon: "N10", title: "Aufgeschrieben", desc: "10 Notizen zu Einträgen", goal: 10, metric: Metric::Notes },
    Badge { key: "skips5", icon: "S5", title: "Klug pausiert", desc: "5 Tage bewusst übersprungen", goal: 5, metric: Metric::Skips },
];

pub fn level_for(xp: i64) -> (i64, i64, i64) {
    let level = ((xp.max(0) as f64 / 100.0).sqrt().floor() as i64) + 1;
    (level, 100 * (level - 1) * (level - 1), 100 * level * level)
}

pub async fn list(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    let now = habits::today();
    let active = habits::list_habits(&s.db, u.id, false).await?;
    let days = habits::load_days(&s.db, u.id).await?;
    let skips = habits::load_skips(&s.db, u.id).await?;
    let empty = BTreeSet::new();
    let mut per_day: BTreeMap<chrono::NaiveDate, i64> = BTreeMap::new();
    let mut done_total = 0i64;
    for set in days.values() {
        done_total += set.len() as i64;
        for d in set {
            *per_day.entry(*d).or_default() += 1;
        }
    }
    let best_streak = active
        .iter()
        .map(|h| schedule::streaks(&h.schedule(), h.start(), days.get(&h.id).unwrap_or(&empty), skips.get(&h.id).unwrap_or(&empty), now).1)
        .max()
        .unwrap_or(0) as i64;
    let mood_days: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM moods WHERE user_id = ? AND mood IS NOT NULL").bind(u.id).fetch_one(&s.db).await?;
    let notes: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM checks c JOIN habits h ON h.id = c.habit_id WHERE h.user_id = ? AND c.note != ''").bind(u.id).fetch_one(&s.db).await?;
    let skip_rows: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM checks c JOIN habits h ON h.id = c.habit_id WHERE h.user_id = ? AND c.status = 'skip'").bind(u.id).fetch_one(&s.db).await?;
    let value = |m: Metric| match m {
        Metric::Done => done_total,
        Metric::BestStreak => best_streak,
        Metric::Habits => active.len() as i64,
        Metric::BestDay => per_day.values().copied().max().unwrap_or(0),
        Metric::MoodDays => mood_days,
        Metric::Notes => notes,
        Metric::Skips => skip_rows,
    };

    let stored: Vec<(String, String, i64)> = sqlx::query_as("SELECT key, unlocked_at, seen FROM achievements WHERE user_id = ?").bind(u.id).fetch_all(&s.db).await?;
    let mut known: HashMap<String, (String, bool)> = stored.into_iter().map(|(k, t, seen)| (k, (t, seen != 0))).collect();
    let mut out = Vec::new();
    for b in BADGES {
        let progress = value(b.metric);
        let reached = progress >= b.goal;
        if reached && !known.contains_key(b.key) {
            sqlx::query("INSERT OR IGNORE INTO achievements (user_id, key) VALUES (?, ?)").bind(u.id).bind(b.key).execute(&s.db).await?;
            known.insert(b.key.to_string(), (habits::fmt(now), false));
        }
        let entry = known.get(b.key);
        out.push(json!({
            "key": b.key, "icon": b.icon, "title": b.title, "desc": b.desc, "goal": b.goal,
            "progress": progress.min(b.goal), "unlocked": entry.is_some(),
            "unlocked_at": entry.map(|e| e.0.clone()), "new": entry.is_some_and(|e| !e.1),
        }));
    }
    let unlocked = known.len() as i64;
    let xp = done_total * 10 + best_streak * 20 + unlocked * 50;
    let (level, start, next) = level_for(xp);
    Ok(Json(json!({ "level": level, "xp": xp, "xp_start": start, "xp_next": next, "unlocked": unlocked, "badges": out })))
}

/// The app has announced the new badges.
pub async fn seen(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<StatusCode> {
    sqlx::query("UPDATE achievements SET seen = 1 WHERE user_id = ?").bind(u.id).execute(&s.db).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::level_for;

    #[test]
    fn levels_grow_quadratically() {
        assert_eq!(level_for(0), (1, 0, 100));
        assert_eq!(level_for(99).0, 1);
        assert_eq!(level_for(100), (2, 100, 400));
        assert_eq!(level_for(400).0, 3);
    }
}
