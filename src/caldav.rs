//! Reminders as recurring calendar events in a Radicale (CalDAV) collection.
//! Every habit with a reminder time gets one VEVENT with RRULE and VALARM,
//! stored as `habit-<uid>.ics`. Changing or archiving a habit updates or deletes it.

use anyhow::{bail, Context};
use chrono::{Datelike, Duration, NaiveDate};
use reqwest::{Method, StatusCode};

use crate::{config::Config, state::AppState};

#[derive(Debug, Clone)]
pub struct Target {
    pub url: String,
    pub user: Option<String>,
    pub password: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ReminderHabit {
    pub uid: String,
    pub title: String,
    pub reminder_time: Option<String>,
    pub reminder_days: u8,
    /// More reminder times (HH:MM) of the same event, sent as extra alarms.
    pub extra_times: Vec<String>,
    /// Minutes before each time at which the alarm fires.
    pub lead_minutes: i64,
    pub archived: bool,
}

fn minutes(t: &str) -> anyhow::Result<i64> {
    let (hh, mm) = t.split_once(':').context("Zeit im Format HH:MM erwartet")?;
    let (hh, mm): (i64, i64) = (hh.parse()?, mm.parse()?);
    if !(0..24).contains(&hh) || !(0..60).contains(&mm) {
        bail!("Ungültige Uhrzeit");
    }
    Ok(hh * 60 + mm)
}

/// RFC 5545 duration relative to the start of the event.
fn trigger(offset: i64) -> String {
    if offset <= 0 {
        format!("TRIGGER:-PT{}M", -offset)
    } else {
        format!("TRIGGER:PT{offset}M")
    }
}

/// User settings win over the environment defaults.
pub fn resolve_target(
    cfg: &Config,
    username: &str,
    url: Option<&str>,
    user: Option<&str>,
    password: Option<&str>,
) -> Option<Target> {
    let url = url.filter(|s| !s.trim().is_empty()).map(str::to_string).or_else(|| cfg.caldav_url.clone())?;
    let url = url.replace("{user}", username);
    let user = user.filter(|s| !s.is_empty()).map(str::to_string).or_else(|| cfg.caldav_user.clone());
    let password = password.filter(|s| !s.is_empty()).map(str::to_string).or_else(|| cfg.caldav_password.clone());
    Some(Target { url: url.trim_end_matches('/').to_string(), user, password })
}

fn check_url(url: &str) -> anyhow::Result<()> {
    let parsed = url::Url::parse(url).context("Kalender-URL ist ungültig")?;
    if !matches!(parsed.scheme(), "http" | "https") {
        bail!("Kalender-URL muss mit http oder https beginnen");
    }
    Ok(())
}

fn event_url(t: &Target, uid: &str) -> String {
    format!("{}/habit-{}.ics", t.url, uid)
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace('\r', "").replace('\n', "\\n")
}

/// Folds content lines at 75 octets as required by RFC 5545.
fn fold(line: &str) -> String {
    let mut out = String::new();
    let mut len = 0;
    for ch in line.chars() {
        let n = ch.len_utf8();
        if len + n > 74 {
            out.push_str("\r\n ");
            len = 1;
        }
        out.push(ch);
        len += n;
    }
    out
}

const DAY_CODES: [&str; 7] = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];

/// First date on or after `from` that falls on an enabled reminder day.
fn first_day(from: NaiveDate, mask: u8) -> NaiveDate {
    let mut d = from;
    for _ in 0..7 {
        if mask & (1 << d.weekday().num_days_from_monday()) != 0 {
            return d;
        }
        d += Duration::days(1);
    }
    from
}

pub fn build_ics(h: &ReminderHabit, today: NaiveDate, stamp: &str) -> anyhow::Result<String> {
    let time = h.reminder_time.as_deref().context("Keine Erinnerungszeit")?;
    let (hh, mm) = time.split_once(':').context("Zeit im Format HH:MM erwartet")?;
    let (hh, mm): (u32, u32) = (hh.parse()?, mm.parse()?);
    if hh > 23 || mm > 59 {
        bail!("Ungültige Uhrzeit");
    }
    let mask = if h.reminder_days & 127 == 0 { 127 } else { h.reminder_days & 127 };
    let start = first_day(today, mask);
    let end_minutes = hh * 60 + mm + 15;
    let (eh, em) = ((end_minutes / 60).min(23), if end_minutes / 60 > 23 { 59 } else { end_minutes % 60 });
    let rrule = if mask == 127 {
        "RRULE:FREQ=DAILY".to_string()
    } else {
        let days: Vec<&str> = (0..7).filter(|i| mask & (1 << i) != 0).map(|i| DAY_CODES[i]).collect();
        format!("RRULE:FREQ=WEEKLY;BYDAY={}", days.join(","))
    };
    let ymd = start.format("%Y%m%d");
    let lines = [
        "BEGIN:VCALENDAR".to_string(),
        "VERSION:2.0".to_string(),
        "PRODID:-//habits//Habit Tracker//DE".to_string(),
        "BEGIN:VEVENT".to_string(),
        format!("UID:habit-{}@habits", h.uid),
        format!("DTSTAMP:{stamp}"),
        format!("DTSTART:{ymd}T{hh:02}{mm:02}00"),
        format!("DTEND:{ymd}T{eh:02}{em:02}00"),
        rrule,
        format!("SUMMARY:{}", escape(&h.title)),
        "DESCRIPTION:Habit erledigen".to_string(),
        "TRANSP:TRANSPARENT".to_string(),
    ];
    let main = hh as i64 * 60 + mm as i64;
    let mut offsets = vec![-h.lead_minutes.clamp(0, 180)];
    for t in &h.extra_times {
        offsets.push(minutes(t)? - main - h.lead_minutes.clamp(0, 180));
    }
    let mut lines = lines.to_vec();
    for off in offsets {
        lines.extend([
            "BEGIN:VALARM".to_string(),
            "ACTION:DISPLAY".to_string(),
            format!("DESCRIPTION:{}", escape(&h.title)),
            trigger(off),
            "END:VALARM".to_string(),
        ]);
    }
    lines.extend(["END:VEVENT".to_string(), "END:VCALENDAR".to_string()]);
    Ok(lines.iter().map(|l| fold(l)).collect::<Vec<_>>().join("\r\n") + "\r\n")
}

fn auth(req: reqwest::RequestBuilder, t: &Target) -> reqwest::RequestBuilder {
    match &t.user {
        Some(u) => req.basic_auth(u, t.password.as_deref()),
        None => req,
    }
}

/// Writes or removes the event of one habit.
pub async fn sync_habit(state: &AppState, t: &Target, h: &ReminderHabit, today: NaiveDate) -> anyhow::Result<()> {
    check_url(&t.url)?;
    let url = event_url(t, &h.uid);
    if h.archived || h.reminder_time.is_none() {
        let res = auth(state.http.delete(&url), t).send().await.context("Radicale nicht erreichbar")?;
        return match res.status() {
            s if s.is_success() || s == StatusCode::NOT_FOUND => Ok(()),
            s => bail!("Radicale antwortete beim Löschen mit {s}"),
        };
    }
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    let body = build_ics(h, today, &stamp)?;
    let res = auth(state.http.put(&url), t)
        .header("Content-Type", "text/calendar; charset=utf-8")
        .body(body)
        .send()
        .await
        .context("Radicale nicht erreichbar")?;
    match res.status() {
        s if s.is_success() => Ok(()),
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => bail!("Radicale lehnt die Zugangsdaten ab"),
        StatusCode::NOT_FOUND => bail!("Kalender nicht gefunden, Pfad prüfen"),
        s => bail!("Radicale antwortete mit {s}"),
    }
}

/// Checks that the collection exists and the credentials work.
pub async fn test_connection(state: &AppState, t: &Target) -> anyhow::Result<()> {
    check_url(&t.url)?;
    let method = Method::from_bytes(b"PROPFIND")?;
    let res = auth(state.http.request(method, &t.url), t)
        .header("Depth", "0")
        .send()
        .await
        .context("Radicale nicht erreichbar")?;
    match res.status().as_u16() {
        200..=299 => Ok(()),
        401 | 403 => bail!("Zugangsdaten abgelehnt"),
        404 => bail!("Kalender nicht gefunden, Pfad prüfen"),
        s => bail!("Radicale antwortete mit {s}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn habit(time: Option<&str>, days: u8) -> ReminderHabit {
        ReminderHabit { uid: "abc".into(), title: "Lesen, 10 Seiten".into(), reminder_time: time.map(String::from), reminder_days: days, extra_times: vec![], lead_minutes: 0, archived: false }
    }

    #[test]
    fn daily_event() {
        let ics = build_ics(&habit(Some("07:30"), 127), NaiveDate::from_ymd_opt(2026, 12, 18).unwrap(), "20261218T060000Z").unwrap();
        assert!(ics.contains("DTSTART:20261218T073000\r\n"));
        assert!(ics.contains("DTEND:20261218T074500\r\n"));
        assert!(ics.contains("RRULE:FREQ=DAILY\r\n"));
        assert!(ics.contains("SUMMARY:Lesen\\, 10 Seiten\r\n"));
        assert!(ics.contains("BEGIN:VALARM"));
        assert!(ics.ends_with("END:VCALENDAR\r\n"));
    }

    #[test]
    fn lead_and_extra_times_become_alarms() {
        let mut h = habit(Some("07:30"), 127);
        h.lead_minutes = 10;
        h.extra_times = vec!["12:00".into(), "06:30".into()];
        let ics = build_ics(&h, NaiveDate::from_ymd_opt(2026, 12, 18).unwrap(), "x").unwrap();
        assert_eq!(ics.matches("BEGIN:VALARM").count(), 3);
        assert!(ics.contains("TRIGGER:-PT10M\r\n"));
        assert!(ics.contains("TRIGGER:PT260M\r\n"));
        assert!(ics.contains("TRIGGER:-PT70M\r\n"));
    }

    #[test]
    fn weekly_event_starts_on_matching_day() {
        // Freitag 2026-12-18, Erinnerung nur Mo und Mi: erster Termin Montag 2026-12-21
        let ics = build_ics(&habit(Some("20:00"), 0b0000101), NaiveDate::from_ymd_opt(2026, 12, 18).unwrap(), "x").unwrap();
        assert!(ics.contains("DTSTART:20261221T200000"));
        assert!(ics.contains("RRULE:FREQ=WEEKLY;BYDAY=MO,WE"));
    }

    #[test]
    fn rejects_bad_time_and_folds_long_lines() {
        assert!(build_ics(&habit(Some("25:00"), 127), NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(), "x").is_err());
        let long = "ä".repeat(80);
        let folded = fold(&format!("SUMMARY:{long}"));
        assert!(folded.split("\r\n").all(|l| l.len() <= 75));
    }

    #[test]
    fn target_placeholder_and_defaults() {
        let mut cfg = Config::test();
        cfg.caldav_url = Some("https://r.example/{user}/habits/".into());
        cfg.caldav_user = Some("svc".into());
        let t = resolve_target(&cfg, "moritz", None, None, None).unwrap();
        assert_eq!(t.url, "https://r.example/moritz/habits");
        assert_eq!(t.user.as_deref(), Some("svc"));
        let t = resolve_target(&cfg, "moritz", Some("https://x/y/"), Some("me"), Some("pw")).unwrap();
        assert_eq!((t.url.as_str(), t.user.as_deref(), t.password.as_deref()), ("https://x/y", Some("me"), Some("pw")));
        assert!(resolve_target(&Config::test(), "moritz", None, None, None).is_none());
    }
}
