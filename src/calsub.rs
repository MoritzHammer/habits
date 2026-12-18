//! Kalender-Abos: Kalender (z. B. aus Radicale oder eine .ics-Adresse) werden gelesen, aber nicht
//! angezeigt. Aus den Terminen werden nur Feiertage und Urlaubstage erkannt, anhand von Suchwörtern
//! im Titel. Gespeichert werden nur Tag und Art. Urlaub pausiert alle Habits, ein Feiertag zählt als freier Tag.

use anyhow::{bail, Context};
use axum::{
    extract::{Path, State},
    http::StatusCode,
    Extension, Json,
};
use chrono::{Duration, Months, NaiveDate, NaiveDateTime};
use reqwest::Method;
use serde::Deserialize;
use serde_json::{json, Value};
use sqlx::SqlitePool;

use crate::{
    auth::CurrentUser,
    caldav::{self, Target},
    error::{AppError, AppResult},
    habits,
    state::AppState,
};

pub const HOLIDAY_WORDS: &[&str] = &[
    "feiertag", "holiday", "neujahr", "karfreitag", "ostersonntag", "ostermontag", "christi himmelfahrt", "pfingstsonntag",
    "pfingstmontag", "fronleichnam", "tag der deutschen einheit", "tag der arbeit", "allerheiligen", "reformationstag",
    "weihnachtstag", "weihnachtsfeiertag", "buß- und bettag", "mariä himmelfahrt", "heilige drei könige",
];
pub const VACATION_WORDS: &[&str] = &["urlaub", "ferien", "vacation", "out of office", "abwesen", "brückentag", "freier tag", "resturlaub"];

const MAX_SUBS: i64 = 10;
const MAX_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct Ev {
    pub start: NaiveDate,
    /// Letzter Tag, einschließlich.
    pub end: NaiveDate,
    pub title: String,
    pub whole_day: bool,
}

fn unfold(ics: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in ics.replace("\r\n", "\n").replace('\r', "\n").split('\n') {
        if (line.starts_with(' ') || line.starts_with('\t')) && !out.is_empty() {
            out.last_mut().unwrap().push_str(&line[1..]);
        } else {
            out.push(line.to_string());
        }
    }
    out
}

fn unescape(s: &str) -> String {
    s.replace("\\n", " ").replace("\\N", " ").replace("\\,", ",").replace("\\;", ";").replace("\\\\", "\\")
}

/// `20261224` oder `20261224T000000Z`: Datum, Uhrzeit (falls vorhanden).
fn parse_dt(v: &str) -> Option<(NaiveDate, Option<NaiveDateTime>)> {
    let v = v.trim();
    let date = NaiveDate::parse_from_str(v.get(..8)?, "%Y%m%d").ok()?;
    if v.len() >= 15 && v.as_bytes()[8] == b'T' {
        let dt = NaiveDateTime::parse_from_str(&v[..15], "%Y%m%dT%H%M%S").ok()?;
        Some((date, Some(dt)))
    } else {
        Some((date, None))
    }
}

struct Rule {
    freq: String,
    interval: u32,
    count: Option<u32>,
    until: Option<NaiveDate>,
}

fn parse_rule(v: &str) -> Rule {
    let mut r = Rule { freq: String::new(), interval: 1, count: None, until: None };
    for part in v.split(';') {
        let Some((k, val)) = part.split_once('=') else { continue };
        match k.to_ascii_uppercase().as_str() {
            "FREQ" => r.freq = val.to_ascii_uppercase(),
            "INTERVAL" => r.interval = val.parse().unwrap_or(1).clamp(1, 100),
            "COUNT" => r.count = val.parse().ok(),
            "UNTIL" => r.until = parse_dt(val).map(|x| x.0),
            _ => {}
        }
    }
    r
}

/// Alle Vorkommen der Termine, die das Fenster [from, to] berühren. Wiederholungen: täglich, wöchentlich,
/// monatlich, jährlich mit INTERVAL, COUNT und UNTIL. BYDAY und Ausnahmen werden nicht ausgewertet.
pub fn parse_events(ics: &str, from: NaiveDate, to: NaiveDate) -> Vec<Ev> {
    let mut out = Vec::new();
    let mut cur: Option<Vec<(String, String)>> = None;
    for line in unfold(ics) {
        let up = line.trim_end();
        if up.eq_ignore_ascii_case("BEGIN:VEVENT") {
            cur = Some(Vec::new());
        } else if up.eq_ignore_ascii_case("END:VEVENT") {
            if let Some(props) = cur.take() {
                expand(&props, from, to, &mut out);
            }
        } else if let Some(props) = cur.as_mut() {
            if let Some((name, value)) = up.split_once(':') {
                props.push((name.to_ascii_uppercase(), value.to_string()));
            }
        }
    }
    out
}

fn expand(props: &[(String, String)], from: NaiveDate, to: NaiveDate, out: &mut Vec<Ev>) {
    let get = |n: &str| props.iter().find(|(k, _)| k == n || k.starts_with(&format!("{n};"))).map(|(_, v)| v.as_str());
    if get("STATUS").is_some_and(|s| s.eq_ignore_ascii_case("CANCELLED")) {
        return;
    }
    let Some((start, start_dt)) = get("DTSTART").and_then(parse_dt) else { return };
    let title = unescape(get("SUMMARY").unwrap_or(""));
    let (end, whole_day) = match get("DTEND").and_then(parse_dt) {
        Some((e, None)) => ((e - Duration::days(1)).max(start), start_dt.is_none()),
        Some((e, Some(edt))) => {
            let whole = start_dt.is_some_and(|s| s.time() == chrono::NaiveTime::MIN) && edt.time() == chrono::NaiveTime::MIN && e > start;
            (if whole { e - Duration::days(1) } else { e }, whole)
        }
        None => (start, start_dt.is_none()),
    };
    let span = (end - start).num_days();
    let rule = props.iter().find(|(k, _)| k == "RRULE").map(|(_, v)| parse_rule(v));
    let mut push = |s: NaiveDate| {
        let e = s + Duration::days(span);
        if e >= from && s <= to {
            out.push(Ev { start: s, end: e, title: title.clone(), whole_day });
        }
    };
    let Some(r) = rule.filter(|r| matches!(r.freq.as_str(), "DAILY" | "WEEKLY" | "MONTHLY" | "YEARLY")) else {
        push(start);
        return;
    };
    for n in 0..1500u32 {
        if r.count.is_some_and(|c| n >= c) {
            break;
        }
        let step = n * r.interval;
        let Some(s) = (match r.freq.as_str() {
            "DAILY" => Some(start + Duration::days(step as i64)),
            "WEEKLY" => Some(start + Duration::days(7 * step as i64)),
            "MONTHLY" => start.checked_add_months(Months::new(step)),
            _ => start.checked_add_months(Months::new(12 * step)),
        }) else { break };
        if s > to || r.until.is_some_and(|u| s > u) {
            break;
        }
        push(s);
    }
}

/// Feiertag oder Urlaub? Gilt nur für Termine über ganze Tage.
pub fn classify(ev: &Ev, holiday: &[String], vacation: &[String]) -> Option<&'static str> {
    if !ev.whole_day {
        return None;
    }
    let t = ev.title.to_lowercase();
    if holiday.iter().any(|w| t.contains(w.as_str())) {
        Some("holiday")
    } else if vacation.iter().any(|w| t.contains(w.as_str())) {
        Some("vacation")
    } else {
        None
    }
}

/// Gehört ein ganztägiger Termin zu einem eigenen Tagestyp? Der erste Typ mit passendem Suchwort gewinnt.
pub fn classify_type(ev: &Ev, types: &[(i64, Vec<String>)]) -> Option<i64> {
    if !ev.whole_day {
        return None;
    }
    let t = ev.title.to_lowercase();
    types.iter().find(|(_, words)| words.iter().any(|w| t.contains(w.as_str()))).map(|(id, _)| *id)
}

fn words(raw: Option<&str>, defaults: &[&str]) -> Vec<String> {
    let list: Vec<String> = raw.map(|r| r.split(',').map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty()).collect()).unwrap_or_default();
    if list.is_empty() {
        defaults.iter().map(|s| s.to_string()).collect()
    } else {
        list
    }
}

async fn user_words(db: &SqlitePool, user_id: i64) -> AppResult<(Vec<String>, Vec<String>)> {
    let (h, v): (Option<String>, Option<String>) = sqlx::query_as("SELECT cal_holiday_words, cal_vacation_words FROM users WHERE id = ?").bind(user_id).fetch_one(db).await?;
    Ok((words(h.as_deref(), HOLIDAY_WORDS), words(v.as_deref(), VACATION_WORDS)))
}

/// Suchwörter der eigenen Tagestypen (nur Typen mit Wörtern).
async fn type_words(db: &SqlitePool, user_id: i64) -> AppResult<Vec<(i64, Vec<String>)>> {
    let types = crate::daytypes::load(db, user_id).await?;
    Ok(types
        .into_iter()
        .filter_map(|t| {
            let w: Vec<String> = t.cal_words.as_deref().unwrap_or("").split(',').map(|w| w.trim().to_lowercase()).filter(|w| !w.is_empty()).collect();
            (!w.is_empty()).then_some((t.id, w))
        })
        .collect())
}

/// Ersetzt die erkannten Tage eines Abos. Gibt (Feiertage, Urlaubstage) zurück.
pub async fn apply_ics(db: &SqlitePool, user_id: i64, sub_id: i64, ics: &str) -> AppResult<(usize, usize)> {
    let (hw, vw) = user_words(db, user_id).await?;
    let tw = type_words(db, user_id).await?;
    let mode: String = sqlx::query_scalar("SELECT mode FROM calendar_subs WHERE id = ?").bind(sub_id).fetch_one(db).await?;
    let today = habits::today();
    let events = parse_events(ics, today - Duration::days(60), today + Duration::days(400));
    let mut days: Vec<(String, String)> = Vec::new();
    for ev in &events {
        // Eigener Feiertags- oder Urlaubskalender: jeder ganztägige Termin zählt, ohne Titelsuche.
        let kind = match mode.as_str() {
            "holiday" if ev.whole_day => Some("holiday".to_string()),
            "vacation" if ev.whole_day => Some("vacation".to_string()),
            "auto" => classify(ev, &hw, &vw).map(String::from).or_else(|| classify_type(ev, &tw).map(|id| format!("type:{id}"))),
            _ => None,
        };
        let Some(kind) = kind else { continue };
        let mut d = ev.start;
        let mut n = 0;
        while d <= ev.end && n < 120 {
            days.push((habits::fmt(d), kind.clone()));
            d += Duration::days(1);
            n += 1;
        }
    }
    let mut tx = db.begin().await?;
    sqlx::query("DELETE FROM calendar_days WHERE sub_id = ?").bind(sub_id).execute(&mut *tx).await?;
    for (day, kind) in &days {
        sqlx::query("INSERT OR IGNORE INTO calendar_days (user_id, sub_id, day, kind) VALUES (?, ?, ?, ?)").bind(user_id).bind(sub_id).bind(day).bind(kind).execute(&mut *tx).await?;
    }
    tx.commit().await?;
    let count = |k: &str| days.iter().filter(|d| d.1 == k).map(|d| &d.0).collect::<std::collections::BTreeSet<_>>().len();
    Ok((count("holiday"), count("vacation")))
}

fn check_url(url: &str) -> anyhow::Result<url::Url> {
    let parsed = url::Url::parse(url.trim()).context("Die Adresse ist ungültig")?;
    if !matches!(parsed.scheme(), "http" | "https") {
        bail!("Die Adresse muss mit http oder https beginnen");
    }
    Ok(parsed)
}

/// Zugangsdaten gehen nur an den Server des eigenen Radicale, nie an fremde Adressen.
fn creds_for<'a>(url: &url::Url, target: Option<&'a Target>) -> Option<&'a Target> {
    let t = target?;
    let tu = url::Url::parse(&t.url).ok()?;
    (tu.host_str() == url.host_str() && tu.port_or_known_default() == url.port_or_known_default() && tu.scheme() == url.scheme()).then_some(t)
}

async fn fetch(state: &AppState, url: &str, target: Option<&Target>) -> anyhow::Result<String> {
    let parsed = check_url(url)?;
    crate::netguard::check(&state.allow, &parsed).await?;
    let mut req = state.http.get(parsed.clone()).header("Accept", "text/calendar").timeout(std::time::Duration::from_secs(20));
    if let Some(t) = creds_for(&parsed, target) {
        if let Some(u) = &t.user {
            req = req.basic_auth(u, t.password.as_deref());
        }
    }
    let res = req.send().await.map_err(|e| crate::netguard::net_err("Kalender nicht erreichbar", e))?;
    match res.status().as_u16() {
        200..=299 => {}
        401 | 403 => bail!("Zugangsdaten abgelehnt"),
        404 => bail!("Kalender nicht gefunden"),
        s => bail!("Der Server antwortete mit {s}"),
    }
    let bytes = res.bytes().await.context("Antwort unvollständig")?;
    if bytes.len() > MAX_BYTES {
        bail!("Der Kalender ist größer als 4 MB");
    }
    let text = String::from_utf8_lossy(&bytes).into_owned();
    if !text.contains("BEGIN:VCALENDAR") {
        bail!("Das ist kein Kalender (.ics)");
    }
    Ok(text)
}

async fn user_target(state: &AppState, user_id: i64, username: &str) -> AppResult<Option<Target>> {
    let (url, user, pass): (Option<String>, Option<String>, Option<String>) =
        sqlx::query_as("SELECT caldav_url, caldav_user, caldav_password FROM users WHERE id = ?").bind(user_id).fetch_one(&state.db).await?;
    let pass = pass.as_deref().map(crate::secrets::open_lossy);
    Ok(caldav::resolve_target(&state.config, username, url.as_deref(), user.as_deref(), pass.as_deref()))
}

async fn sync_one(state: &AppState, user_id: i64, sub_id: i64, url: &str, target: Option<&Target>) -> AppResult<()> {
    let now = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    match fetch(state, url, target).await {
        Ok(ics) => {
            apply_ics(&state.db, user_id, sub_id, &ics).await?;
            sqlx::query("UPDATE calendar_subs SET synced_at = ?, error = NULL WHERE id = ?").bind(now).bind(sub_id).execute(&state.db).await?;
        }
        Err(e) => {
            sqlx::query("UPDATE calendar_subs SET synced_at = ?, error = ? WHERE id = ?").bind(now).bind(format!("{e:#}")).bind(sub_id).execute(&state.db).await?;
        }
    }
    Ok(())
}

pub async fn sync_user(state: &AppState, user_id: i64, username: &str) -> AppResult<()> {
    let target = user_target(state, user_id, username).await?;
    let subs: Vec<(i64, String)> = sqlx::query_as("SELECT id, url FROM calendar_subs WHERE user_id = ?").bind(user_id).fetch_all(&state.db).await?;
    for (id, url) in subs {
        sync_one(state, user_id, id, &crate::secrets::open_lossy(&url), target.as_ref()).await?;
    }
    Ok(())
}

/// Alle sechs Stunden gleicht ein Hintergrundlauf die Abos ab.
pub fn spawn_scheduler(state: AppState) {
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(30)).await;
        loop {
            let due: Result<Vec<(i64, String, i64, String)>, _> = sqlx::query_as(
                "SELECT s.user_id, u.username, s.id, s.url FROM calendar_subs s JOIN users u ON u.id = s.user_id
                 WHERE s.synced_at IS NULL OR s.synced_at < strftime('%Y-%m-%dT%H:%M:%SZ', 'now', '-6 hours')",
            )
            .fetch_all(&state.db)
            .await;
            match due {
                Ok(rows) => {
                    for (uid, name, id, url) in rows {
                        let target = user_target(&state, uid, &name).await.ok().flatten();
                        if let Err(e) = sync_one(&state, uid, id, &crate::secrets::open_lossy(&url), target.as_ref()).await {
                            tracing::warn!("Kalender-Abo: {e}");
                        }
                    }
                }
                Err(e) => tracing::warn!("Kalender-Abo: {e}"),
            }
            tokio::time::sleep(std::time::Duration::from_secs(600)).await;
        }
    });
}

// ------------------------------------------------------------------ Radicale-Kalender finden

fn xml_text(s: &str) -> String {
    s.trim().replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"")
}

/// Liest Antworten eines PROPFIND: (href, Name) aller Einträge, die ein Kalender sind.
pub fn parse_calendars(xml: &str) -> Vec<(String, String)> {
    #[derive(Default)]
    struct Entry {
        href: String,
        name: String,
        cal: bool,
    }
    let mut list: Vec<Entry> = Vec::new();
    for token in xml.split('<').skip(1) {
        let Some((tag, text)) = token.split_once('>') else { continue };
        if tag.starts_with('/') || tag.starts_with('?') {
            continue;
        }
        let name = tag.split_whitespace().next().unwrap_or("").trim_end_matches('/');
        let name = name.rsplit(':').next().unwrap_or("").to_ascii_lowercase();
        match name.as_str() {
            "response" => list.push(Entry::default()),
            "href" => {
                if let Some(e) = list.last_mut() {
                    if e.href.is_empty() {
                        e.href = xml_text(text);
                    }
                }
            }
            "displayname" => {
                if let Some(e) = list.last_mut() {
                    e.name = xml_text(text);
                }
            }
            "calendar" => {
                if let Some(e) = list.last_mut() {
                    e.cal = true;
                }
            }
            _ => {}
        }
    }
    list.into_iter().filter(|e| e.cal && !e.href.is_empty()).map(|e| (e.href, e.name)).collect()
}

async fn discover_calendars(state: &AppState, t: &Target) -> anyhow::Result<Vec<(String, String)>> {
    let own = url::Url::parse(&t.url).context("Kalender-URL ist ungültig")?;
    let mut parent = own.clone();
    parent.path_segments_mut().map_err(|_| anyhow::anyhow!("Kalender-URL ist ungültig"))?.pop_if_empty().pop().push("");
    let body = r#"<?xml version="1.0"?><d:propfind xmlns:d="DAV:"><d:prop><d:displayname/><d:resourcetype/></d:prop></d:propfind>"#;
    crate::netguard::check(&state.allow, &parent).await?;
    let mut req = state.http.request(Method::from_bytes(b"PROPFIND")?, parent.clone()).header("Depth", "1").header("Content-Type", "application/xml").body(body).timeout(std::time::Duration::from_secs(15));
    if let Some(u) = &t.user {
        req = req.basic_auth(u, t.password.as_deref());
    }
    let res = req.send().await.map_err(|e| crate::netguard::net_err("Radicale nicht erreichbar", e))?;
    if !res.status().is_success() {
        bail!("Radicale antwortete mit {}", res.status());
    }
    let xml = res.text().await?;
    let own_path = own.path().trim_end_matches('/').to_string();
    Ok(parse_calendars(&xml)
        .into_iter()
        .filter_map(|(href, name)| {
            let abs = parent.join(&href).ok()?;
            (abs.path().trim_end_matches('/') != own_path).then(|| (abs.to_string(), if name.is_empty() { href.trim_end_matches('/').rsplit('/').next().unwrap_or("").to_string() } else { name }))
        })
        .collect())
}

// ------------------------------------------------------------------ API

async fn overview(state: &AppState, user_id: i64) -> AppResult<Value> {
    let subs: Vec<(i64, String, String, Option<String>, Option<String>, String)> =
        sqlx::query_as("SELECT id, url, label, synced_at, error, mode FROM calendar_subs WHERE user_id = ? ORDER BY id").bind(user_id).fetch_all(&state.db).await?;
    let (h, v): (Option<String>, Option<String>) = sqlx::query_as("SELECT cal_holiday_words, cal_vacation_words FROM users WHERE id = ?").bind(user_id).fetch_one(&state.db).await?;
    let mut list = Vec::new();
    for (id, url, label, synced, error, mode) in subs {
        let url = crate::secrets::open_lossy(&url);
        let counts: Vec<(String, i64)> = sqlx::query_as("SELECT kind, COUNT(*) FROM calendar_days WHERE sub_id = ? GROUP BY kind").bind(id).fetch_all(&state.db).await?;
        let n = |k: &str| counts.iter().find(|c| c.0 == k).map(|c| c.1).unwrap_or(0);
        list.push(json!({ "id": id, "url": url, "label": label, "mode": mode, "synced_at": synced, "error": error, "holidays": n("holiday"), "vacation": n("vacation") }));
    }
    Ok(json!({
        "subs": list,
        "holiday_words": h.unwrap_or_default(),
        "vacation_words": v.unwrap_or_default(),
        "default_holiday_words": HOLIDAY_WORDS.join(", "),
        "default_vacation_words": VACATION_WORDS.join(", "),
    }))
}

pub async fn list(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    Ok(Json(overview(&s, u.id).await?))
}

#[derive(Deserialize)]
pub struct AddInput {
    url: String,
    #[serde(default)]
    label: String,
    /// auto, holiday oder vacation
    #[serde(default = "auto")]
    mode: String,
}

fn auto() -> String {
    "auto".into()
}

fn check_mode(m: &str) -> AppResult<()> {
    if ["auto", "holiday", "vacation"].contains(&m) { Ok(()) } else { Err(AppError::BadRequest("Unbekannte Art des Abos.".into())) }
}

pub async fn add(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<AddInput>) -> AppResult<(StatusCode, Json<Value>)> {
    let url = i.url.trim().to_string();
    check_url(&url).map_err(|e| AppError::BadRequest(e.to_string()))?;
    if url.len() > 500 || i.label.chars().count() > 60 {
        return Err(AppError::BadRequest("Adresse oder Name ist zu lang.".into()));
    }
    check_mode(&i.mode)?;
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM calendar_subs WHERE user_id = ?").bind(u.id).fetch_one(&s.db).await?;
    if n >= MAX_SUBS {
        return Err(AppError::BadRequest(format!("Es sind höchstens {MAX_SUBS} Abos möglich.")));
    }
    let existing: Vec<String> = sqlx::query_scalar("SELECT url FROM calendar_subs WHERE user_id = ?").bind(u.id).fetch_all(&s.db).await?;
    if existing.iter().any(|e| crate::secrets::open_lossy(e) == url) {
        return Err(AppError::BadRequest("Dieser Kalender ist schon abonniert.".into()));
    }
    let id = sqlx::query("INSERT INTO calendar_subs (user_id, url, label, mode) VALUES (?, ?, ?, ?)").bind(u.id).bind(crate::secrets::seal(&url)?).bind(i.label.trim()).bind(&i.mode).execute(&s.db).await?.last_insert_rowid();
    let target = user_target(&s, u.id, &u.username).await?;
    sync_one(&s, u.id, id, &url, target.as_ref()).await?;
    Ok((StatusCode::CREATED, Json(overview(&s, u.id).await?)))
}

pub async fn remove(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<StatusCode> {
    sqlx::query("DELETE FROM calendar_days WHERE sub_id = ? AND user_id = ?").bind(id).bind(u.id).execute(&s.db).await?;
    let r = sqlx::query("DELETE FROM calendar_subs WHERE id = ? AND user_id = ?").bind(id).bind(u.id).execute(&s.db).await?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound("Abo nicht gefunden.".into()));
    }
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct ModeInput {
    mode: String,
}

pub async fn put_mode(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>, Json(i): Json<ModeInput>) -> AppResult<Json<Value>> {
    check_mode(&i.mode)?;
    let r = sqlx::query("UPDATE calendar_subs SET mode = ? WHERE id = ? AND user_id = ?").bind(&i.mode).bind(id).bind(u.id).execute(&s.db).await?;
    if r.rows_affected() == 0 {
        return Err(AppError::NotFound("Abo nicht gefunden.".into()));
    }
    sync_user(&s, u.id, &u.username).await?;
    Ok(Json(overview(&s, u.id).await?))
}

pub async fn sync(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    sync_user(&s, u.id, &u.username).await?;
    Ok(Json(overview(&s, u.id).await?))
}

#[derive(Deserialize)]
pub struct WordsInput {
    holiday_words: String,
    vacation_words: String,
}

pub async fn put_words(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<WordsInput>) -> AppResult<Json<Value>> {
    if i.holiday_words.len() > 500 || i.vacation_words.len() > 500 {
        return Err(AppError::BadRequest("Die Liste ist zu lang.".into()));
    }
    let norm = |t: &str| Some(t.trim().to_string()).filter(|x| !x.is_empty());
    sqlx::query("UPDATE users SET cal_holiday_words = ?, cal_vacation_words = ? WHERE id = ?").bind(norm(&i.holiday_words)).bind(norm(&i.vacation_words)).bind(u.id).execute(&s.db).await?;
    sync_user(&s, u.id, &u.username).await?;
    Ok(Json(overview(&s, u.id).await?))
}

pub async fn discover(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<Value>> {
    let Some(t) = user_target(&s, u.id, &u.username).await? else {
        return Err(AppError::BadRequest("Trag zuerst unter Kalender die Radicale-Adresse ein.".into()));
    };
    let found = discover_calendars(&s, &t).await.map_err(|e| AppError::BadRequest(format!("{e:#}")))?;
    Ok(Json(json!(found.into_iter().map(|(url, name)| json!({ "url": url, "name": name })).collect::<Vec<_>>())))
}

/// Tage, die alle Habits pausieren: Urlaub aus Kalender-Abos sowie Tage mit einem pausierenden Tagestyp
/// (zum Beispiel Krank), per Kalender-Suchwort oder von Hand für einen Tag gesetzt.
pub async fn vacation_days(db: &SqlitePool, user_id: i64) -> AppResult<Vec<NaiveDate>> {
    let days: Vec<String> = sqlx::query_scalar(
        "SELECT day FROM calendar_days WHERE user_id = ? AND (kind = 'vacation' OR kind IN (SELECT 'type:' || id FROM day_types WHERE user_id = ? AND pauses = 1))
         UNION SELECT o.day FROM day_overrides o JOIN day_types t ON t.id = o.day_type_id WHERE o.user_id = ? AND t.pauses = 1",
    )
    .bind(user_id)
    .bind(user_id)
    .bind(user_id)
    .fetch_all(db)
    .await?;
    Ok(days.iter().filter_map(|d| habits::parse_day(d).ok()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }
    fn hw() -> Vec<String> { words(None, HOLIDAY_WORDS) }
    fn vw() -> Vec<String> { words(None, VACATION_WORDS) }

    const ICS: &str = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20261224\r\nDTEND;VALUE=DATE:20261227\r\nSUMMARY:Urlaub\\, Skifahren\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20261225\r\nSUMMARY:1. Weihnachtsfeiertag\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nDTSTART:20261218T100000\r\nDTEND:20261218T110000\r\nSUMMARY:Urlaub besprechen\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20250101\r\nRRULE:FREQ=YEARLY\r\nSUMMARY:Neujahr\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nDTSTART;VALUE=DATE:20261230\r\nSUMMARY:Zahnarzt\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

    #[test]
    fn detects_holidays_and_vacation() {
        let evs = parse_events(ICS, d(2026, 12, 1), d(2027, 2, 1));
        let kinds: Vec<_> = evs.iter().map(|e| (e.title.as_str(), classify(e, &hw(), &vw()))).collect();
        assert!(kinds.contains(&("Urlaub, Skifahren", Some("vacation"))));
        assert!(kinds.contains(&("1. Weihnachtsfeiertag", Some("holiday"))));
        // Termin mit Uhrzeit zählt nicht als Urlaub
        assert!(kinds.contains(&("Urlaub besprechen", None)));
        assert!(kinds.contains(&("Zahnarzt", None)));
        // jährliche Wiederholung erzeugt Neujahr 2027
        assert!(evs.iter().any(|e| e.title == "Neujahr" && e.start == d(2027, 1, 1)));
        let ski = evs.iter().find(|e| e.title.starts_with("Urlaub, S")).unwrap();
        assert_eq!((ski.start, ski.end), (d(2026, 12, 24), d(2026, 12, 26)));
    }

    #[test]
    fn custom_words_replace_defaults() {
        let w = words(Some(" Brücke , Sabbatical "), VACATION_WORDS);
        assert_eq!(w, vec!["brücke".to_string(), "sabbatical".to_string()]);
        assert_eq!(words(Some(""), VACATION_WORDS).len(), VACATION_WORDS.len());
    }

    #[test]
    fn credentials_only_for_own_server() {
        let t = Target { url: "https://rad.example.org/u/habits".into(), user: Some("a".into()), password: Some("b".into()) };
        assert!(creds_for(&url::Url::parse("https://rad.example.org/u/feiertage").unwrap(), Some(&t)).is_some());
        assert!(creds_for(&url::Url::parse("https://evil.example.com/x.ics").unwrap(), Some(&t)).is_none());
        assert!(creds_for(&url::Url::parse("http://rad.example.org/u/x").unwrap(), Some(&t)).is_none());
    }

    #[test]
    fn finds_calendars_in_propfind() {
        let xml = r#"<?xml version="1.0"?><multistatus xmlns="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav"><response><href>/u/</href><propstat><prop><resourcetype><collection /></resourcetype></prop></propstat></response>
<response><href>/u/feiertage/</href><propstat><prop><displayname>Feiertage</displayname><resourcetype><collection /><C:calendar /></resourcetype></prop></propstat></response></multistatus>"#;
        assert_eq!(parse_calendars(xml), vec![("/u/feiertage/".to_string(), "Feiertage".to_string())]);
    }

    #[test]
    fn rejects_bad_urls() {
        assert!(check_url("ftp://x/y").is_err());
        assert!(check_url("nonsense").is_err());
        assert!(check_url("https://x.example/a.ics").is_ok());
    }
}
