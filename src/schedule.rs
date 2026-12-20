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
    /// Every `every` days starting from `start`.
    Interval(u32, NaiveDate),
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
            Freq::Interval(every, start) => d >= start && every >= 2 && ((d - start).num_days() % every as i64) == 0,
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
            Freq::Weekdays | Freq::Interval(_, _) => {
                let mut n = 0;
                let mut d = from;
                while d <= to {
                    if self.scheduled_on(d) {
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
pub fn streaks(s: &Schedule, start: NaiveDate, days: &BTreeSet<NaiveDate>, skips: &BTreeSet<NaiveDate>, today: NaiveDate) -> (u32, u32) {
    let first = days.iter().next().copied().map_or(start, |f| f.min(start));
    if first > today {
        return (0, 0);
    }
    let mut units: Vec<bool> = Vec::new();
    match s.freq {
        Freq::Daily | Freq::Weekdays | Freq::Interval(_, _) => {
            let mut d = first;
            while d <= today {
                // Auch ein erledigter Tag zählt, an dem das Habit nicht dran war (etwa wegen Zeitfenstern): sonst fehlt er in der Serie, obwohl er abgehakt ist.
                if s.scheduled_on(d) || days.contains(&d) {
                    let met = days.contains(&d);
                    // Übersprungene Tage zählen weder als Erfolg noch als Bruch.
                    if met || (d != today && !skips.contains(&d)) {
                        units.push(met);
                    }
                }
                d += Duration::days(1);
            }
        }
        Freq::Weekly => {
            let current = week_start(today);
            let mut week_counts: std::collections::HashMap<NaiveDate, u32> = std::collections::HashMap::new();
            for &d in days.range(week_start(first)..=today) {
                *week_counts.entry(week_start(d)).or_default() += 1;
            }
            let mut w = week_start(first);
            while w <= current {
                let met = week_counts.get(&w).copied().unwrap_or(0) >= s.per_week;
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

/// Habit strength between 0 and 1 (exponential smoothing, similar to Loop Habit Tracker).
/// Daily and weekday habits step per scheduled day (half-life about 13 days), weekly habits
/// step per finished week (half-life 6 weeks). Skipped days are neutral.
pub fn strength(s: &Schedule, start: NaiveDate, days: &BTreeSet<NaiveDate>, skips: &BTreeSet<NaiveDate>, today: NaiveDate) -> f64 {
    let raw_first = days.iter().next().copied().map_or(start, |f| f.min(start));
    if raw_first > today {
        return 0.0;
    }
    let mut score = 0.0f64;
    match s.freq {
        Freq::Daily | Freq::Weekdays | Freq::Interval(_, _) => {
            // Halbwertszeit ~13 Tage: nach 180 Tagen liegt der Einfluss davor unter 0,01 %.
            let first = raw_first.max(today - Duration::days(180));
            let m = 0.5f64.powf(1.0 / 13.0);
            let mut d = first;
            while d <= today {
                if s.scheduled_on(d) {
                    let met = days.contains(&d);
                    if met || (d != today && !skips.contains(&d)) {
                        score = score * m + if met { 1.0 - m } else { 0.0 };
                    }
                }
                d += Duration::days(1);
            }
        }
        Freq::Weekly => {
            // Halbwertszeit 6 Wochen: nach 84 Wochen liegt der Einfluss davor unter 0,01 %.
            let first = raw_first.max(today - Duration::days(7 * 84));
            let m = 0.5f64.powf(1.0 / 6.0);
            let current = week_start(today);
            let mut week_counts: std::collections::HashMap<NaiveDate, u32> = std::collections::HashMap::new();
            for &d in days.range(week_start(first)..=today) {
                *week_counts.entry(week_start(d)).or_default() += 1;
            }
            let mut w = week_start(first);
            while w <= current {
                let c = week_counts.get(&w).copied().unwrap_or(0);
                let v = (c as f64 / s.per_week as f64).min(1.0);
                if w != current || v >= 1.0 {
                    score = score * m + v * (1.0 - m);
                }
                w += Duration::days(7);
            }
        }
    }
    score.clamp(0.0, 1.0)
}

/// Expected days between two completions.
pub fn interval_days(s: &Schedule) -> f64 {
    match s.freq {
        Freq::Daily => 1.0,
        Freq::Weekly => 7.0 / s.per_week.max(1) as f64,
        Freq::Weekdays => 7.0 / s.weekdays.count_ones().max(1) as f64,
        Freq::Interval(every, _) => every.max(1) as f64,
    }
}

/// Days since the last completion relative to the usual interval (1.2 = 20 percent overdue).
/// Without any completion the start date counts.
pub fn overdue_ratio(s: &Schedule, start: NaiveDate, days: &BTreeSet<NaiveDate>, today: NaiveDate) -> f64 {
    let last = days.range(..=today).next_back().copied().unwrap_or(start);
    ((today - last).num_days().max(0) as f64) / interval_days(s)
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

    const NONE: BTreeSet<NaiveDate> = BTreeSet::new();
    const DAILY: Schedule = Schedule { freq: Freq::Daily, per_week: 1, weekdays: 127 };

    #[test]
    fn daily_streak_open_today_does_not_break() {
        // 2026-12-18 is a Friday
        let days = set(&["2026-12-15", "2026-12-16", "2026-12-17"]);
        assert_eq!(streaks(&DAILY, d("2026-12-15"), &days, &NONE, d("2026-12-18")), (3, 3));
    }

    #[test]
    fn daily_streak_counts_today_and_breaks_on_gap() {
        let days = set(&["2026-12-10", "2026-12-11", "2026-12-12", "2026-12-14", "2026-12-15"]);
        assert_eq!(streaks(&DAILY, d("2026-12-10"), &days, &NONE, d("2026-12-15")), (2, 3));
        assert_eq!(streaks(&DAILY, d("2026-12-10"), &days, &NONE, d("2026-12-17")), (0, 3));
    }

    #[test]
    fn weekdays_skip_unscheduled_days() {
        // Montag, Mittwoch, Freitag
        let s = Schedule { freq: Freq::Weekdays, per_week: 1, weekdays: 0b0010101 };
        let days = set(&["2026-12-14", "2026-12-16", "2026-12-18"]);
        assert_eq!(streaks(&s, d("2026-12-14"), &days, &NONE, d("2026-12-19")), (3, 3));
        // Mittwoch verpasst
        let days = set(&["2026-12-14", "2026-12-18"]);
        assert_eq!(streaks(&s, d("2026-12-14"), &days, &NONE, d("2026-12-19")), (1, 1));
    }

    #[test]
    fn weekly_counts_weeks_reaching_target() {
        let s = Schedule { freq: Freq::Weekly, per_week: 2, weekdays: 127 };
        // Wochen ab 2026-11-30 und 2026-12-07 erreicht, aktuelle Woche (ab 12-14) offen mit 1
        let days = set(&["2026-11-30", "2026-12-02", "2026-12-08", "2026-12-11", "2026-12-14"]);
        assert_eq!(streaks(&s, d("2026-11-30"), &days, &NONE, d("2026-12-16")), (2, 2));
        let days = set(&["2026-11-30", "2026-12-02", "2026-12-14", "2026-12-15"]);
        // Woche 12-07 verpasst, aktuelle Woche erreicht
        assert_eq!(streaks(&s, d("2026-11-30"), &days, &NONE, d("2026-12-16")), (1, 1));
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

    #[test]
    fn skipped_days_do_not_break_streak() {
        let days = set(&["2026-12-14", "2026-12-16", "2026-12-17"]);
        let skips = set(&["2026-12-15"]);
        assert_eq!(streaks(&DAILY, d("2026-12-14"), &days, &skips, d("2026-12-17")), (3, 3));
        assert_eq!(streaks(&DAILY, d("2026-12-14"), &days, &NONE, d("2026-12-17")), (2, 2));
    }

    #[test]
    fn strength_rises_and_falls() {
        let all: Vec<String> = (1..=30).map(|i| format!("2026-11-{i:02}")).collect();
        let days = set(&all.iter().map(String::as_str).collect::<Vec<_>>());
        let high = strength(&DAILY, d("2026-11-01"), &days, &NONE, d("2026-11-30"));
        assert!(high > 0.75 && high <= 1.0);
        let after_gap = strength(&DAILY, d("2026-11-01"), &days, &NONE, d("2026-12-10"));
        assert!(after_gap < high && after_gap > 0.3);
        assert_eq!(strength(&DAILY, d("2026-12-20"), &NONE, &NONE, d("2026-12-18")), 0.0);
    }

    #[test]
    fn overdue_uses_interval() {
        let s = Schedule { freq: Freq::Weekly, per_week: 1, weekdays: 127 };
        let days = set(&["2026-12-01"]);
        assert!((overdue_ratio(&s, d("2026-11-01"), &days, d("2026-12-10")) - 9.0 / 7.0).abs() < 1e-9);
        assert_eq!(overdue_ratio(&DAILY, d("2026-12-18"), &NONE, d("2026-12-18")), 0.0);
    }
}

#[cfg(test)]
mod unscheduled_done_tests {
    use super::*;
    fn d(s: &str) -> NaiveDate { NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap() }

    #[test]
    fn done_on_unscheduled_day_counts_in_streak() {
        // Nur Mo bis Fr dran, aber auch Sa 2026-12-19 erledigt: 14.-19. am Stück = 6.
        let s = Schedule { freq: Freq::Weekdays, per_week: 1, weekdays: 0b0011111 };
        let days: BTreeSet<NaiveDate> = ["2026-12-14", "2026-12-15", "2026-12-16", "2026-12-17", "2026-12-18", "2026-12-19"].iter().map(|x| d(x)).collect();
        assert_eq!(streaks(&s, d("2026-12-14"), &days, &BTreeSet::new(), d("2026-12-20")).0, 6);
    }
}
