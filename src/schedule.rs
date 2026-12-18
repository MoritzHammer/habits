//! Pure scheduling logic: when is a habit due, streaks and completion rates.
//! Weeks start on Monday. Weekday bit 0 = Monday.

use std::collections::BTreeSet;

use chrono::{Datelike, Duration, NaiveDate};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freq {
    Daily,
    /// `per_week` completions on any days of the week.
    Weekly,
    /// Fixed weekdays (bit mask).
    Weekdays,
}

impl Freq {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "daily" => Some(Self::Daily),
            "weekly" => Some(Self::Weekly),
            "weekdays" => Some(Self::Weekdays),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Schedule {
    pub freq: Freq,
    pub per_week: u32,
    pub weekdays: u8,
}

pub fn week_start(d: NaiveDate) -> NaiveDate {
    d - Duration::days(d.weekday().num_days_from_monday() as i64)
}

fn in_mask(mask: u8, d: NaiveDate) -> bool {
    mask & (1 << d.weekday().num_days_from_monday()) != 0
}

impl Schedule {
    /// Is the habit scheduled on this exact day? Weekly habits are flexible and count as due
    /// every day until the weekly target is met (see `week_done`).
    pub fn scheduled_on(&self, d: NaiveDate) -> bool {
        match self.freq {
            Freq::Daily | Freq::Weekly => true,
            Freq::Weekdays => in_mask(self.weekdays, d),
        }
    }

    /// Number of completions expected between `from` and `to` (inclusive).
    pub fn expected(&self, from: NaiveDate, to: NaiveDate) -> f64 {
        if to < from {
            return 0.0;
        }
        let days = (to - from).num_days() + 1;
        match self.freq {
            Freq::Daily => days as f64,
            Freq::Weekdays => {
                let mut n = 0;
                let mut d = from;
                while d <= to {
                    if in_mask(self.weekdays, d) {
                        n += 1;
                    }
                    d += Duration::days(1);
                }
                n as f64
            }
            Freq::Weekly => self.per_week as f64 * days as f64 / 7.0,
        }
    }
}

pub fn week_count(days: &BTreeSet<NaiveDate>, d: NaiveDate) -> u32 {
    let start = week_start(d);
    days.range(start..=start + Duration::days(6)).count() as u32
}

/// Returns `(current, best)` streak. Daily and weekday habits count days (unscheduled days are
/// skipped), weekly habits count weeks that reached the target. The still open current unit
/// never breaks a streak.
pub fn streaks(s: &Schedule, start: NaiveDate, days: &BTreeSet<NaiveDate>, today: NaiveDate) -> (u32, u32) {
    let first = days.iter().next().copied().map_or(start, |f| f.min(start));
    if first > today {
        return (0, 0);
    }
    let mut units: Vec<bool> = Vec::new();
    match s.freq {
        Freq::Daily | Freq::Weekdays => {
            let mut d = first;
            while d <= today {
                if s.scheduled_on(d) {
                    let met = days.contains(&d);
                    if met || d != today {
                        units.push(met);
                    }
                }
                d += Duration::days(1);
            }
        }
        Freq::Weekly => {
            let current = week_start(today);
            let mut w = week_start(first);
            while w <= current {
                let met = week_count(days, w) >= s.per_week;
                if met || w != current {
                    units.push(met);
                }
                w += Duration::days(7);
            }
        }
    }
    let mut best = 0u32;
    let mut run = 0u32;
    for met in &units {
        run = if *met { run + 1 } else { 0 };
        best = best.max(run);
    }
    (run, best)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn set(list: &[&str]) -> BTreeSet<NaiveDate> {
        list.iter().map(|s| d(s)).collect()
    }

    const DAILY: Schedule = Schedule { freq: Freq::Daily, per_week: 1, weekdays: 127 };

    #[test]
    fn daily_streak_open_today_does_not_break() {
        // 2026-12-18 is a Friday
        let days = set(&["2026-12-15", "2026-12-16", "2026-12-17"]);
        assert_eq!(streaks(&DAILY, d("2026-12-15"), &days, d("2026-12-18")), (3, 3));
    }

    #[test]
    fn daily_streak_counts_today_and_breaks_on_gap() {
        let days = set(&["2026-12-10", "2026-12-11", "2026-12-12", "2026-12-14", "2026-12-15"]);
        assert_eq!(streaks(&DAILY, d("2026-12-10"), &days, d("2026-12-15")), (2, 3));
        assert_eq!(streaks(&DAILY, d("2026-12-10"), &days, d("2026-12-17")), (0, 3));
    }

    #[test]
    fn weekdays_skip_unscheduled_days() {
        // Montag, Mittwoch, Freitag
        let s = Schedule { freq: Freq::Weekdays, per_week: 1, weekdays: 0b0010101 };
        let days = set(&["2026-12-14", "2026-12-16", "2026-12-18"]);
        assert_eq!(streaks(&s, d("2026-12-14"), &days, d("2026-12-19")), (3, 3));
        // Mittwoch verpasst
        let days = set(&["2026-12-14", "2026-12-18"]);
        assert_eq!(streaks(&s, d("2026-12-14"), &days, d("2026-12-19")), (1, 1));
    }

    #[test]
    fn weekly_counts_weeks_reaching_target() {
        let s = Schedule { freq: Freq::Weekly, per_week: 2, weekdays: 127 };
        // Wochen ab 2026-11-30 und 2026-12-07 erreicht, aktuelle Woche (ab 12-14) offen mit 1
        let days = set(&["2026-11-30", "2026-12-02", "2026-12-08", "2026-12-11", "2026-12-14"]);
        assert_eq!(streaks(&s, d("2026-11-30"), &days, d("2026-12-16")), (2, 2));
        let days = set(&["2026-11-30", "2026-12-02", "2026-12-14", "2026-12-15"]);
        // Woche 12-07 verpasst, aktuelle Woche erreicht
        assert_eq!(streaks(&s, d("2026-11-30"), &days, d("2026-12-16")), (1, 1));
    }

    #[test]
    fn week_helpers() {
        assert_eq!(week_start(d("2026-12-20")), d("2026-12-14"));
        assert_eq!(week_start(d("2026-12-14")), d("2026-12-14"));
        let days = set(&["2026-12-13", "2026-12-14", "2026-12-20"]);
        assert_eq!(week_count(&days, d("2026-12-17")), 2);
    }

    #[test]
    fn expected_counts() {
        assert_eq!(DAILY.expected(d("2026-12-01"), d("2026-12-30")), 30.0);
        let s = Schedule { freq: Freq::Weekdays, per_week: 1, weekdays: 0b0000011 };
        assert_eq!(s.expected(d("2026-12-14"), d("2026-12-20")), 2.0);
        let w = Schedule { freq: Freq::Weekly, per_week: 2, weekdays: 127 };
        assert_eq!(w.expected(d("2026-12-14"), d("2026-12-20")), 2.0);
    }
}
