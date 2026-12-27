//! Reminders in a Radicale (CalDAV) collection, as events (VEVENT) or as reminders (VTODO, Apple Erinnerungen).
//! Every habit with a reminder time gets one resource with RRULE and VALARM,
//! stored as `habit-<uid>.ics`. Changing or archiving a habit updates or deletes it.
//! Completed reminders (VTODO) are read back and tick the habit for today.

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
    /// Emoji or symbol in front of the title.
    pub icon: String,
    /// Write a reminder (VTODO) instead of an event (VEVENT).
    pub todo: bool,
    /// Reminder mode only: the days (today and the next few) on which a task should exist.
    pub wanted: Vec<NaiveDate>,
}

fn display_title(h: &ReminderHabit) -> String {
    if h.icon.trim().is_empty() {
        h.title.clone()
    } else {
        format!("{} {}", h.icon.trim(), h.title)
    }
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
    build(h, today, false, stamp)
}

/// One reminder (VTODO) for exactly one day, without recurrence.
pub fn build_day_ics(h: &ReminderHabit, day: NaiveDate, stamp: &str) -> anyhow::Result<String> {
    build(h, day, true, stamp)
}

fn build(h: &ReminderHabit, today: NaiveDate, single_day: bool, stamp: &str) -> anyhow::Result<String> {
    let time = h.reminder_time.as_deref().context("Keine Erinnerungszeit")?;
    let (hh, mm) = time.split_once(':').context("Zeit im Format HH:MM erwartet")?;
    let (hh, mm): (u32, u32) = (hh.parse()?, mm.parse()?);
    if hh > 23 || mm > 59 {
        bail!("Ungültige Uhrzeit");
    }
    let mask = if h.reminder_days & 127 == 0 { 127 } else { h.reminder_days & 127 };
    let start = if single_day { today } else { first_day(today, mask) };
    // Kurzer Termin (5 Minuten), damit er im Kalender kaum Platz braucht.
    let end_minutes = hh * 60 + mm + 5;
    let (eh, em) = ((end_minutes / 60).min(23), if end_minutes / 60 > 23 { 59 } else { end_minutes % 60 });
    let rrule = if mask == 127 {
        "RRULE:FREQ=DAILY".to_string()
    } else {
        let days: Vec<&str> = (0..7).filter(|i| mask & (1 << i) != 0).map(|i| DAY_CODES[i]).collect();
        format!("RRULE:FREQ=WEEKLY;BYDAY={}", days.join(","))
    };
    let ymd = start.format("%Y%m%d");
    let title = display_title(h);
    let mut lines: Vec<String> = vec![
        "BEGIN:VCALENDAR".to_string(),
        "VERSION:2.0".to_string(),
        "PRODID:-//habits//Habit Tracker//DE".to_string(),
        (if h.todo { "BEGIN:VTODO" } else { "BEGIN:VEVENT" }).to_string(),
        if single_day { format!("UID:habit-{}-{}@habits", h.uid, today.format("%Y%m%d")) } else { format!("UID:habit-{}@habits", h.uid) },
        format!("DTSTAMP:{stamp}"),
        format!("DTSTART:{ymd}T{hh:02}{mm:02}00"),
    ];
    if h.todo {
        lines.push(format!("DUE:{ymd}T{hh:02}{mm:02}00"));
        if !single_day {
            lines.push(rrule);
        }
        lines.push(format!("SUMMARY:{}", escape(&title)));
        lines.push("STATUS:NEEDS-ACTION".to_string());
    } else {
        lines.push(format!("DTEND:{ymd}T{eh:02}{em:02}00"));
        lines.push(rrule);
        lines.push(format!("SUMMARY:{}", escape(&title)));
        lines.push("DESCRIPTION:Habit erledigen".to_string());
        // Zeigt sich als "frei", blockiert also keine Termine anderer.
        lines.push("TRANSP:TRANSPARENT".to_string());
    }
    let main = hh as i64 * 60 + mm as i64;
    let mut offsets = vec![-h.lead_minutes.clamp(0, 180)];
    for t in &h.extra_times {
        offsets.push(minutes(t)? - main - h.lead_minutes.clamp(0, 180));
    }
    for off in offsets {
        lines.extend([
            "BEGIN:VALARM".to_string(),
            "ACTION:DISPLAY".to_string(),
            format!("DESCRIPTION:{}", escape(&title)),
            trigger(off),
            "END:VALARM".to_string(),
        ]);
    }
    lines.extend([(if h.todo { "END:VTODO" } else { "END:VEVENT" }).to_string(), "END:VCALENDAR".to_string()]);
    Ok(lines.iter().map(|l| fold(l)).collect::<Vec<_>>().join("\r\n") + "\r\n")
}

fn auth(req: reqwest::RequestBuilder, t: &Target) -> reqwest::RequestBuilder {
    match &t.user {
        Some(u) => req.basic_auth(u, t.password.as_deref()),
        None => req,
    }
}

/// Reminders (VTODO) are written for the next few days, one resource per habit and day.
const DAYS_AHEAD: i64 = 3;

pub(crate) fn day_url(t: &Target, uid: &str, day: NaiveDate) -> String {
    format!("{}/habit-{}-{}.ics", t.url, uid, day.format("%Y%m%d"))
}

async fn delete_url(state: &AppState, t: &Target, url: &str) -> anyhow::Result<()> {
    let res = auth(state.http.delete(url), t).send().await.map_err(|e| crate::netguard::net_err("Radicale nicht erreichbar", e))?;
    match res.status() {
        s if s.is_success() || s == StatusCode::NOT_FOUND => Ok(()),
        s => bail!("Radicale antwortete beim Löschen mit {s}"),
    }
}

pub(crate) async fn get_text(state: &AppState, t: &Target, url: &str) -> anyhow::Result<Option<String>> {
    let res = auth(state.http.get(url), t).send().await.map_err(|e| crate::netguard::net_err("Radicale nicht erreichbar", e))?;
    if res.status() == StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !res.status().is_success() {
        bail!("Radicale antwortete mit {}", res.status());
    }
    Ok(Some(res.text().await.context("Antwort nicht lesbar")?))
}

async fn put_ics(state: &AppState, t: &Target, url: &str, body: String) -> anyhow::Result<()> {
    let res = auth(state.http.put(url), t)
        .header("Content-Type", "text/calendar; charset=utf-8")
        .body(body)
        .send()
        .await
        .map_err(|e| crate::netguard::net_err("Radicale nicht erreichbar", e))?;
    match res.status() {
        s if s.is_success() => Ok(()),
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => bail!("Radicale lehnt die Zugangsdaten ab"),
        StatusCode::NOT_FOUND => bail!("Kalender nicht gefunden, Pfad prüfen"),
        s => bail!("Radicale antwortete mit {s}"),
    }
}

fn unfold(ics: &str) -> String {
    ics.replace("\r\n ", "").replace("\n ", "")
}

/// Hat jemand (zum Beispiel in Apple Erinnerungen) diese Aufgabe abgehakt?
pub fn is_completed(ics: &str) -> bool {
    let mut in_todo = false;
    for line in unfold(ics).lines() {
        let line = line.trim_end();
        match line {
            "BEGIN:VTODO" => in_todo = true,
            "END:VTODO" => in_todo = false,
            "STATUS:COMPLETED" if in_todo => return true,
            l if in_todo && (l.starts_with("COMPLETED:") || l.starts_with("COMPLETED;")) => return true,
            _ => {}
        }
    }
    false
}

/// Same task as we would write? Compares only what we control (title, due time, alarms), so that
/// fields added by the phone do not cause a rewrite on every pass.
fn same_task(existing: &str, new: &str) -> bool {
    /// Radicale rewrites "-PT0M" as "PT0S", so alarms are compared by their offset in seconds.
    fn trigger_secs(value: &str) -> Option<i64> {
        let (neg, rest) = match value.strip_prefix('-') {
            Some(r) => (true, r),
            None => (false, value.strip_prefix('+').unwrap_or(value)),
        };
        let rest = rest.strip_prefix('P')?;
        let (days, time) = match rest.split_once('T') {
            Some((d, t)) => (d, t),
            None => (rest, ""),
        };
        let mut secs = 0i64;
        let mut num = String::new();
        for (part, units) in [(days, [('D', 86400i64), ('W', 604800), ('H', 0), ('M', 0), ('S', 0)]), (time, [('D', 0), ('W', 0), ('H', 3600), ('M', 60), ('S', 1)])] {
            for c in part.chars() {
                if c.is_ascii_digit() {
                    num.push(c);
                } else if let Some((_, mult)) = units.iter().find(|(u, _)| *u == c) {
                    secs += num.parse::<i64>().ok()? * mult;
                    num.clear();
                } else {
                    return None;
                }
            }
        }
        Some(if neg { -secs } else { secs })
    }
    fn key(ics: &str) -> Vec<String> {
        let mut v: Vec<String> = unfold(ics)
            .lines()
            .map(str::trim_end)
            .filter_map(|l| {
                if l.starts_with("SUMMARY:") || l.starts_with("DUE:") || l.starts_with("DUE;") {
                    Some(l.to_string())
                } else if let Some((name, value)) = l.split_once(':').filter(|(n, _)| *n == "TRIGGER" || n.starts_with("TRIGGER;")) {
                    Some(format!("{name}:{}", trigger_secs(value).map_or(value.to_string(), |s| s.to_string())))
                } else {
                    None
                }
            })
            .collect();
        v.sort();
        v
    }
    key(existing) == key(new)
}

/// Writes or removes the reminder(s) of one habit. In reminder mode there is one task per wanted day.
pub async fn sync_habit(state: &AppState, t: &Target, h: &ReminderHabit, today: NaiveDate) -> anyhow::Result<()> {
    check_url(&t.url)?;
    crate::netguard::check_str(&state.allow, &t.url).await?;
    let removed = h.archived || h.reminder_time.is_none();
    if removed || h.todo {
        // The old recurring resource, from before there were single-day tasks, always goes.
        delete_url(state, t, &event_url(t, &h.uid)).await?;
    }
    if h.todo && !removed {
        let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
        for off in -1..=DAYS_AHEAD {
            let day = today + Duration::days(off);
            let url = day_url(t, &h.uid, day);
            if off < 0 || !h.wanted.contains(&day) {
                delete_url(state, t, &url).await?;
                continue;
            }
            let body = build_day_ics(h, day, &stamp)?;
            if let Some(existing) = get_text(state, t, &url).await? {
                // A task ticked on the phone stays until the read-back has seen it.
                if is_completed(&existing) || same_task(&existing, &body) {
                    continue;
                }
            }
            put_ics(state, t, &url, body).await?;
        }
        return Ok(());
    }
    if removed {
        for off in -1..=DAYS_AHEAD {
            delete_url(state, t, &day_url(t, &h.uid, today + Duration::days(off))).await?;
        }
        return Ok(());
    }
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%SZ").to_string();
    put_ics(state, t, &event_url(t, &h.uid), build_ics(h, today, &stamp)?).await
}

/// Builds the reminder of a habit from its settings. `wanted` is only used in reminder mode.
pub fn reminder_for(h: &crate::habits::Habit, todo: bool, wanted: Vec<NaiveDate>) -> ReminderHabit {
    // Zeitfenster nur für bestimmte Tagestypen: die Erinnerung kommt nur an den passenden Wochentagen.
    let days = (h.reminder_days & 127) as u8 & !h.blocked_days;
    let off = days == 0 || h.remind_via == "app";
    ReminderHabit {
        uid: h.uid.clone(),
        title: h.title.clone(),
        reminder_time: if off { None } else { h.reminder_time.clone() },
        reminder_days: days,
        extra_times: h.reminder_extra.split(',').filter(|t| !t.is_empty()).map(String::from).collect(),
        lead_minutes: h.reminder_lead,
        archived: h.archived,
        icon: h.icon.clone(),
        todo,
        wanted,
    }
}

/// For the next days: the habits that still need a reminder (scheduled, not done, not paused, not skipped).
pub async fn wanted_map(db: &sqlx::SqlitePool, user_id: i64, today: NaiveDate) -> crate::error::AppResult<std::collections::HashMap<i64, Vec<NaiveDate>>> {
    let mut map: std::collections::HashMap<i64, Vec<NaiveDate>> = std::collections::HashMap::new();
    for off in 0..=DAYS_AHEAD {
        let day = today + Duration::days(off);
        let view = crate::habits::today_view(db, user_id, day).await?;
        let bit = 1i64 << day.weekday().num_days_from_monday();
        for item in view.items.iter().filter(|i| i.open && !i.paused) {
            if (item.habit.reminder_days & bit) != 0 && (item.habit.blocked_days & bit as u8) == 0 {
                map.entry(item.habit.id).or_default().push(day);
            }
        }
    }
    Ok(map)
}

/// Checks that the collection exists and the credentials work.
pub async fn test_connection(state: &AppState, t: &Target) -> anyhow::Result<()> {
    check_url(&t.url)?;
    crate::netguard::check_str(&state.allow, &t.url).await?;
    let method = Method::from_bytes(b"PROPFIND")?;
    let res = auth(state.http.request(method, &t.url), t)
        .header("Depth", "0")
        .send()
        .await
        .map_err(|e| crate::netguard::net_err("Radicale nicht erreichbar", e))?;
    match res.status().as_u16() {
        200..=299 => Ok(()),
        401 | 403 => bail!("Zugangsdaten abgelehnt"),
        404 => bail!("Kalender nicht gefunden, Pfad prüfen"),
        s => bail!("Radicale antwortete mit {s}"),
    }
}

/// Legt eine eigene Sammlung neben der bisherigen an (MKCALENDAR) und gibt ihre Adresse zurück.
/// Ist sie schon da, wird sie weiterverwendet.
pub async fn create_collection(state: &AppState, t: &Target, slug: &str, name: &str, color: &str, todo: bool) -> anyhow::Result<String> {
    check_url(&t.url)?;
    crate::netguard::check_str(&state.allow, &t.url).await?;
    let (parent, _) = t.url.rsplit_once('/').context("Kalender-URL hat keinen übergeordneten Pfad")?;
    let url = format!("{parent}/{slug}");
    let comp = if todo { "VTODO" } else { "VEVENT" };
    let color = if color.len() == 7 && color.starts_with('#') && color[1..].chars().all(|c| c.is_ascii_hexdigit()) { color } else { "#144DB3" };
    let name_x = name.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let body = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><C:mkcalendar xmlns:D=\"DAV:\" xmlns:C=\"urn:ietf:params:xml:ns:caldav\" xmlns:A=\"http://apple.com/ns/ical/\"><D:set><D:prop><D:displayname>{name_x}</D:displayname><A:calendar-color>{color}</A:calendar-color><C:supported-calendar-component-set><C:comp name=\"{comp}\"/></C:supported-calendar-component-set></D:prop></D:set></C:mkcalendar>"
    );
    let method = Method::from_bytes(b"MKCALENDAR")?;
    let res = auth(state.http.request(method, &url), t).header("Content-Type", "application/xml; charset=utf-8").body(body).send().await.map_err(|e| crate::netguard::net_err("Radicale nicht erreichbar", e))?;
    match res.status().as_u16() {
        200..=299 | 405 | 409 => Ok(url),
        401 | 403 => bail!("Radicale lehnt die Zugangsdaten ab oder erlaubt hier keine neue Sammlung"),
        404 => bail!("Übergeordneter Pfad nicht gefunden, Kalender-URL prüfen"),
        s => bail!("Radicale antwortete mit {s}"),
    }
}

/// Alle fünf Minuten: Erinnerungen, die in Radicale (Apple Erinnerungen) abgehakt wurden, haken das Habit ab,
/// danach werden die Aufgaben der nächsten Tage abgeglichen (Erledigtes, Pausiertes und Verschobenes verschwindet).
pub fn spawn_pull_scheduler(state: AppState) {
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        loop {
            if let Err(e) = pull_all(&state).await {
                tracing::warn!("Erinnerungen aus Radicale lesen: {e:#}");
            }
            tokio::time::sleep(std::time::Duration::from_secs(300)).await;
        }
    });
}

pub(crate) async fn target_of(state: &AppState, uid: i64, username: &str) -> anyhow::Result<Option<Target>> {
    let row: (Option<String>, Option<String>, Option<String>) = sqlx::query_as("SELECT caldav_url, caldav_user, caldav_password FROM users WHERE id = ?").bind(uid).fetch_one(&state.db).await?;
    let pass = row.2.as_deref().map(crate::secrets::open_lossy);
    Ok(resolve_target(&state.config, username, row.0.as_deref(), row.1.as_deref(), pass.as_deref()))
}

async fn pull_all(state: &AppState) -> anyhow::Result<()> {
    let users: Vec<(i64, String)> = sqlx::query_as("SELECT id, username FROM users WHERE caldav_mode = 'todo'").fetch_all(&state.db).await?;
    let today = crate::habits::today();
    for (uid, username) in users {
        let Some(t) = target_of(state, uid, &username).await? else { continue };
        if let Err(e) = pull_user(state, uid, &t, today).await {
            tracing::debug!("Erinnerungen lesen: {e:#}");
        }
        if let Err(e) = reconcile_user(state, uid, &t, today).await {
            tracing::debug!("Erinnerungen abgleichen: {e:#}");
        }
    }
    Ok(())
}

/// Reads the tasks of yesterday and today and ticks the habits that were completed.
pub(crate) async fn pull_user(state: &AppState, uid: i64, t: &Target, today: NaiveDate) -> anyhow::Result<()> {
    check_url(&t.url)?;
    crate::netguard::check_str(&state.allow, &t.url).await?;
    for h in crate::habits::list_habits(&state.db, uid, false).await? {
        if h.reminder_time.is_none() || h.remind_via == "app" {
            continue;
        }
        for day in [today - Duration::days(1), today] {
            let any: Option<(String,)> = sqlx::query_as("SELECT status FROM checks WHERE habit_id = ? AND day = ?").bind(h.id).bind(crate::habits::fmt(day)).fetch_optional(&state.db).await?;
            if any.is_some() {
                continue;
            }
            match get_text(state, t, &day_url(t, &h.uid, day)).await {
                Ok(Some(text)) if is_completed(&text) => {
                    crate::habits::apply_check(&state.db, &h, day, crate::habits::CheckChange { done: true, ..Default::default() }).await.map_err(|e| anyhow::anyhow!("{e}"))?;
                }
                Ok(_) => {}
                Err(e) => tracing::debug!("Erinnerung lesen: {e:#}"),
            }
        }
    }
    Ok(())
}

/// Brings the tasks of the next days in line with the current state of all habits.
pub(crate) async fn reconcile_user(state: &AppState, uid: i64, t: &Target, today: NaiveDate) -> anyhow::Result<()> {
    let wanted = wanted_map(&state.db, uid, today).await.map_err(|e| anyhow::anyhow!("{e}"))?;
    for h in crate::habits::list_habits(&state.db, uid, false).await? {
        if h.reminder_time.is_none() {
            continue;
        }
        let rh = reminder_for(&h, true, wanted.get(&h.id).cloned().unwrap_or_default());
        let (status, error) = match sync_habit(state, t, &rh, today).await {
            Ok(()) if rh.reminder_time.is_none() => ("off", None),
            Ok(()) => ("ok", None),
            Err(e) => ("error", Some(format!("{e:#}"))),
        };
        sqlx::query("UPDATE habits SET sync_status = ?, sync_error = ? WHERE id = ?").bind(status).bind(error).bind(h.id).execute(&state.db).await?;
    }
    Ok(())
}

/// What the collection looks like from our side: reachable, what it accepts, how many resources it holds.
#[derive(Debug, serde::Serialize)]
pub struct Diag {
    pub reachable: bool,
    pub error: Option<String>,
    /// Some(true) if the collection accepts reminders (VTODO), None if Radicale did not say.
    pub accepts_todo: Option<bool>,
    pub accepts_event: Option<bool>,
    pub resources: usize,
}

pub async fn diagnose(state: &AppState, t: &Target) -> Diag {
    let mut d = Diag { reachable: false, error: None, accepts_todo: None, accepts_event: None, resources: 0 };
    let res: anyhow::Result<String> = async {
        check_url(&t.url)?;
        crate::netguard::check_str(&state.allow, &t.url).await?;
        let body = r#"<?xml version="1.0"?><D:propfind xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav"><D:prop><D:resourcetype/><C:supported-calendar-component-set/></D:prop></D:propfind>"#;
        let r = auth(state.http.request(Method::from_bytes(b"PROPFIND")?, &t.url), t)
            .header("Depth", "1")
            .header("Content-Type", "application/xml; charset=utf-8")
            .body(body)
            .send()
            .await
            .map_err(|e| crate::netguard::net_err("Radicale nicht erreichbar", e))?;
        match r.status().as_u16() {
            200..=299 => Ok(r.text().await.context("Antwort nicht lesbar")?),
            401 | 403 => bail!("Zugangsdaten abgelehnt"),
            404 => bail!("Kalender nicht gefunden, Pfad prüfen"),
            s => bail!("Radicale antwortete mit {s}"),
        }
    }
    .await;
    match res {
        Ok(xml) => {
            d.reachable = true;
            let (todo, event) = (xml.contains("name=\"VTODO\""), xml.contains("name=\"VEVENT\""));
            if todo || event {
                d.accepts_todo = Some(todo);
                d.accepts_event = Some(event);
            }
            d.resources = xml.matches(".ics<").count();
        }
        Err(e) => d.error = Some(format!("{e:#}")),
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    fn habit(time: Option<&str>, days: u8) -> ReminderHabit {
        ReminderHabit { uid: "abc".into(), title: "Lesen, 10 Seiten".into(), reminder_time: time.map(String::from), reminder_days: days, extra_times: vec![], lead_minutes: 0, archived: false, icon: String::new(), todo: false, wanted: vec![] }
    }

    #[test]
    fn daily_event() {
        let ics = build_ics(&habit(Some("07:30"), 127), NaiveDate::from_ymd_opt(2026, 12, 18).unwrap(), "20261218T060000Z").unwrap();
        assert!(ics.contains("DTSTART:20261218T073000\r\n"));
        assert!(ics.contains("DTEND:20261218T073500\r\n"));
        assert!(ics.contains("TRANSP:TRANSPARENT\r\n"));
        assert!(ics.contains("RRULE:FREQ=DAILY\r\n"));
        assert!(ics.contains("SUMMARY:Lesen\\, 10 Seiten\r\n"));
        assert!(ics.contains("BEGIN:VALARM"));
        assert!(ics.ends_with("END:VCALENDAR\r\n"));
    }

    #[test]
    fn todo_has_due_status_and_emoji_title() {
        let mut h = habit(Some("07:30"), 127);
        h.todo = true;
        h.icon = "🏋".into();
        let ics = build_ics(&h, NaiveDate::from_ymd_opt(2026, 12, 18).unwrap(), "x").unwrap();
        assert!(ics.contains("BEGIN:VTODO\r\n") && ics.contains("END:VTODO\r\n") && !ics.contains("VEVENT"));
        assert!(ics.contains("DUE:20261218T073000\r\n"));
        assert!(ics.contains("STATUS:NEEDS-ACTION\r\n"));
        assert!(ics.contains("SUMMARY:🏋 Lesen\\, 10 Seiten\r\n"));
    }

    #[test]
    fn completed_tasks_are_detected() {
        let open = "BEGIN:VCALENDAR\r\nBEGIN:VTODO\r\nSTATUS:NEEDS-ACTION\r\nEND:VTODO\r\nEND:VCALENDAR\r\n";
        assert!(!is_completed(open));
        assert!(is_completed("BEGIN:VTODO\r\nCOMPLETED:20261218T080000Z\r\nSTATUS:COMPLETED\r\nEND:VTODO\r\n"));
        assert!(is_completed("BEGIN:VTODO\r\nSTATUS:COMPLETED\r\nEND:VTODO\r\n"));
        assert!(is_completed("BEGIN:VTODO\r\nCOMPLETED;TZID=Europe/Berlin:20261218T080000\r\nEND:VTODO\r\n"));
        // Only inside the task: a COMPLETED line elsewhere does not count.
        assert!(!is_completed("BEGIN:VCALENDAR\r\nCOMPLETED:20261218T080000Z\r\nBEGIN:VTODO\r\nEND:VTODO\r\n"));
    }

    #[test]
    fn day_task_has_own_uid_no_recurrence_and_the_day_as_due() {
        let mut h = habit(Some("07:30"), 127);
        h.todo = true;
        let day = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        let ics = build_day_ics(&h, day, "20261227T000000Z").unwrap();
        assert!(ics.contains("UID:habit-abc-20261230@habits\r\n"));
        assert!(ics.contains("DUE:20261230T073000\r\n"));
        assert!(!ics.contains("RRULE"));
        assert!(ics.contains("BEGIN:VTODO\r\n") && ics.contains("STATUS:NEEDS-ACTION"));
    }

    #[test]
    fn same_task_ignores_what_the_phone_adds() {
        let mut h = habit(Some("07:30"), 127);
        h.todo = true;
        let day = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
        let ours = build_day_ics(&h, day, "20261227T000000Z").unwrap();
        let later = ours.replace("STATUS:NEEDS-ACTION", "STATUS:NEEDS-ACTION\r\nX-APPLE-SORT-ORDER:5").replace("20261227T000000Z", "20261227T120000Z");
        assert!(same_task(&later, &ours));
        // Radicale stores a zero offset as PT0S.
        assert!(same_task(&ours.replace("TRIGGER:-PT0M", "TRIGGER:PT0S"), &ours));
        let moved = build_day_ics(&ReminderHabit { reminder_time: Some("08:00".into()), ..h }, day, "20261227T000000Z").unwrap();
        assert!(!same_task(&moved, &ours));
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
