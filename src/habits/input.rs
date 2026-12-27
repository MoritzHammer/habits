
use chrono::{Duration, NaiveDate};
use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;

use crate::{
    error::{AppError, AppResult},
    schedule::Freq,
};


use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Window {
    pub day_type_id: i64,
    pub from: String,
    #[serde(default)]
    pub to: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct HabitInput {
    pub title: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default = "default_color")]
    pub color: String,
    pub category_id: Option<i64>,
    pub goal_id: Option<i64>,
    #[serde(default = "default_freq")]
    pub freq: String,
    #[serde(default = "one")]
    pub per_week: i64,
    #[serde(default = "all_days")]
    pub weekdays: i64,
    pub reminder_time: Option<String>,
    #[serde(default = "all_days")]
    pub reminder_days: i64,
    #[serde(default)]
    pub archived: bool,
    #[serde(default = "default_kind")]
    pub kind: String,
    #[serde(default = "one_f")]
    pub target: f64,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub reminder_extra: String,
    #[serde(default)]
    pub reminder_lead: i64,
    #[serde(default = "via_all")]
    pub remind_via: String,
    /// Habit that this one follows in a chain.
    pub after_id: Option<i64>,
    /// Routine: Zeitfenster pro Tagestyp. Ohne Fenster gilt das Habit an jedem Tag.
    #[serde(default)]
    pub windows: Vec<Window>,
    #[serde(default = "yes")]
    pub nudge: bool,
    /// build (aufbauen) oder quit (abbauen).
    #[serde(default = "default_mode")]
    pub mode: String,
    /// Minimalversion: Text (Ja/Nein) oder Mindestwert (Zahl).
    #[serde(default)]
    pub minimal: String,
    #[serde(default)]
    pub minimal_target: Option<f64>,
    #[serde(default = "default_priority")]
    pub priority: String,
    #[serde(default)]
    pub interval_days: i64,
    #[serde(default)]
    pub end_date: Option<String>,
    #[serde(default)]
    pub steps: Vec<String>,
}

pub fn default_priority() -> String {
    "must".into()
}

fn default_mode() -> String {
    "build".into()
}

fn yes() -> bool {
    true
}

pub fn valid_time(t: &str) -> bool {
    t.len() == 5
        && t.as_bytes()[2] == b':'
        && t[..2].parse::<u32>().is_ok_and(|h| h < 24)
        && t[3..].parse::<u32>().is_ok_and(|m| m < 60)
}

fn default_kind() -> String {
    "check".into()
}
fn via_all() -> String {
    "all".into()
}

fn one_f() -> f64 {
    1.0
}
fn default_color() -> String {
    "blue".into()
}
fn default_freq() -> String {
    "daily".into()
}
fn one() -> i64 {
    1
}
fn all_days() -> i64 {
    127
}

pub fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

pub fn now_for(offset_min: Option<i32>) -> chrono::DateTime<chrono::FixedOffset> {
    use chrono::Offset;
    match offset_min {
        Some(m) => {
            let off = chrono::FixedOffset::east_opt(m.clamp(-14 * 60, 14 * 60) * 60).unwrap_or_else(|| chrono::Local::now().offset().fix());
            chrono::Utc::now().with_timezone(&off)
        }
        None => chrono::Local::now().fixed_offset(),
    }
}

pub fn today_for(offset_min: Option<i32>) -> NaiveDate {
    now_for(offset_min).date_naive()
}

pub async fn user_offset(db: &SqlitePool, user_id: i64) -> Option<i32> {
    sqlx::query_scalar::<_, Option<i32>>("SELECT tz_offset_min FROM users WHERE id = ?").bind(user_id).fetch_one(db).await.ok().flatten()
}

pub fn parse_day(s: &str) -> AppResult<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").map_err(|_| AppError::BadRequest("Datum im Format JJJJ-MM-TT erwartet.".into()))
}

/// Accepts dates up to one day ahead (clients in other time zones) and at most 5 years back.
pub fn checked_day(s: Option<&str>) -> AppResult<NaiveDate> {
    let Some(s) = s else { return Ok(today()) };
    let d = parse_day(s)?;
    if d > today() + Duration::days(1) {
        return Err(AppError::BadRequest("Zukünftige Tage können nicht abgehakt werden.".into()));
    }
    if d < today() - Duration::days(365 * 5) {
        return Err(AppError::BadRequest("Datum liegt zu weit zurück.".into()));
    }
    Ok(d)
}

pub fn fmt(d: NaiveDate) -> String {
    d.format("%Y-%m-%d").to_string()
}

impl HabitInput {
    pub fn validate(&mut self) -> AppResult<()> {
        self.title = self.title.trim().to_string();
        if self.title.is_empty() || self.title.chars().count() > 80 {
            return Err(AppError::BadRequest("Der Name braucht 1 bis 80 Zeichen.".into()));
        }
        self.icon = self.icon.trim().chars().take(4).collect();
        if !COLORS.contains(&self.color.as_str()) {
            return Err(AppError::BadRequest("Unbekannte Farbe.".into()));
        }
        if self.freq == "interval" {
            self.freq = "daily".into();
            if !(2..=365).contains(&self.interval_days) {
                return Err(AppError::BadRequest("Das Intervall muss zwischen 2 und 365 Tagen liegen.".into()));
            }
        } else if Freq::parse(&self.freq).is_none() {
            return Err(AppError::BadRequest("Unbekannter Rhythmus.".into()));
        } else if self.freq != "daily" || self.interval_days < 2 {
            self.interval_days = 0;
        } else if self.interval_days > 365 {
            return Err(AppError::BadRequest("Das Intervall muss zwischen 2 und 365 Tagen liegen.".into()));
        }
        self.end_date = self.end_date.take().map(|d| d.trim().to_string()).filter(|d| !d.is_empty());
        if let Some(d) = &self.end_date {
            self.end_date = Some(fmt(parse_day(d)?));
        }
        self.steps = self.steps.iter().map(|s| s.trim().chars().take(80).collect::<String>()).filter(|s| !s.is_empty()).take(20).collect();
        if !(1..=7).contains(&self.per_week) {
            return Err(AppError::BadRequest("Pro Woche sind 1 bis 7 Mal möglich.".into()));
        }
        self.weekdays &= 127;
        if self.freq == "weekdays" && self.weekdays == 0 {
            return Err(AppError::BadRequest("Mindestens ein Wochentag nötig.".into()));
        }
        if !["check", "count"].contains(&self.kind.as_str()) {
            return Err(AppError::BadRequest("Unbekannte Art.".into()));
        }
        if self.kind == "check" {
            self.target = 1.0;
            self.unit.clear();
        } else {
            if !self.target.is_finite() || self.target <= 0.0 || self.target > 1_000_000.0 {
                return Err(AppError::BadRequest("Das Ziel muss größer als 0 sein.".into()));
            }
            self.unit = self.unit.trim().chars().take(12).collect();
        }
        if !["build", "quit"].contains(&self.mode.as_str()) {
            return Err(AppError::BadRequest("Unbekannte Richtung.".into()));
        }
        if !PRIORITIES.contains(&self.priority.as_str()) {
            return Err(AppError::BadRequest("Unbekannte Priorität.".into()));
        }
        self.minimal = self.minimal.trim().chars().take(60).collect();
        if self.kind == "check" {
            self.minimal_target = None;
        } else {
            // Mindestwert: nur sinnvoll unter dem Ziel und beim Aufbauen.
            self.minimal_target = self.minimal_target.filter(|m| m.is_finite() && *m > 0.0 && *m < self.target && self.mode == "build");
            self.minimal.clear();
        }
        if self.mode == "quit" {
            self.minimal.clear();
        }
        self.reminder_days &= 127;
        if self.reminder_days == 0 {
            self.reminder_days = 127;
        }
        self.reminder_time = self.reminder_time.take().map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
        if let Some(t) = &self.reminder_time {
            if !valid_time(t) {
                return Err(AppError::BadRequest("Uhrzeit im Format HH:MM erwartet.".into()));
            }
        }
        let mut seen: Vec<i64> = Vec::new();
        for w in &mut self.windows {
            w.from = w.from.trim().to_string();
            w.to = w.to.take().map(|t| t.trim().to_string()).filter(|t| !t.is_empty());
            if !valid_time(&w.from) || w.to.as_deref().is_some_and(|t| !valid_time(t)) {
                return Err(AppError::BadRequest("Zeitfenster: Zeiten im Format HH:MM erwartet.".into()));
            }
            if w.to.as_deref().is_some_and(|t| t < w.from.as_str()) {
                return Err(AppError::BadRequest("Zeitfenster: Das Ende liegt vor dem Beginn.".into()));
            }
            if seen.contains(&w.day_type_id) {
                return Err(AppError::BadRequest("Pro Tagestyp gibt es nur ein Zeitfenster.".into()));
            }
            seen.push(w.day_type_id);
        }
        if !matches!(self.remind_via.as_str(), "all" | "app" | "calendar") {
            return Err(AppError::BadRequest("Zustellweg: all, app oder calendar erwartet.".into()));
        }
        if !(0..=180).contains(&self.reminder_lead) {
            return Err(AppError::BadRequest("Die Vorlaufzeit liegt zwischen 0 und 180 Minuten.".into()));
        }
        let mut extra: Vec<String> = Vec::new();
        for t in self.reminder_extra.split(',').map(str::trim).filter(|t| !t.is_empty()) {
            if !valid_time(t) {
                return Err(AppError::BadRequest("Zusätzliche Zeiten im Format HH:MM erwartet.".into()));
            }
            if Some(t) != self.reminder_time.as_deref() && !extra.iter().any(|e| e == t) {
                extra.push(t.to_string());
            }
        }
        if extra.len() > 3 {
            return Err(AppError::BadRequest("Höchstens drei zusätzliche Zeiten.".into()));
        }
        extra.sort();
        // Ohne Hauptzeit gibt es keinen Termin, also auch keine Zusatzzeiten.
        self.reminder_extra = if self.reminder_time.is_some() { extra.join(",") } else { String::new() };
        Ok(())
    }
}

