//! Freundesgruppen (Crews): geteilte Beweisfotos, Monatswertung und Strafe für den Schlechtesten.
//! Gewertet werden nur Habits mit Beweis-Modus, jede Person nach ihrer Quote (erledigt gegen fällig),
//! damit unterschiedlich viele Habits fair vergleichbar sind.

use std::collections::{BTreeSet, HashMap};

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Extension, Json,
};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::SqlitePool;

use crate::{
    auth::CurrentUser,
    error::{AppError, AppResult},
    habits::{self, Habit},
    schedule::Freq,
    state::AppState,
};

const MAX_MEMBERS: i64 = 20;

#[derive(Serialize, sqlx::FromRow)]
pub struct Crew {
    id: i64,
    name: String,
    code: String,
    penalty: String,
    keep_days: i64,
    owner_id: i64,
    #[sqlx(default)]
    members: i64,
}

async fn load(db: &SqlitePool, crew_id: i64, user_id: i64) -> AppResult<Crew> {
    let c: Option<Crew> = sqlx::query_as(
        "SELECT c.id, c.name, c.code, c.penalty, c.keep_days, c.owner_id, (SELECT COUNT(*) FROM crew_members WHERE crew_id = c.id) AS members
         FROM crews c JOIN crew_members m ON m.crew_id = c.id AND m.user_id = ? WHERE c.id = ?",
    )
    .bind(user_id)
    .bind(crew_id)
    .fetch_optional(db)
    .await?;
    c.ok_or_else(|| AppError::NotFound("Diese Gruppe gibt es nicht oder du bist nicht dabei.".into()))
}

fn view(c: &Crew, me: i64) -> serde_json::Value {
    json!({ "id": c.id, "name": c.name, "code": c.code, "penalty": c.penalty, "keep_days": c.keep_days, "members": c.members, "owner": c.owner_id == me })
}

pub async fn list(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<serde_json::Value>> {
    let rows: Vec<Crew> = sqlx::query_as(
        "SELECT c.id, c.name, c.code, c.penalty, c.keep_days, c.owner_id, (SELECT COUNT(*) FROM crew_members WHERE crew_id = c.id) AS members
         FROM crews c JOIN crew_members m ON m.crew_id = c.id WHERE m.user_id = ? ORDER BY c.id",
    )
    .bind(u.id)
    .fetch_all(&s.db)
    .await?;
    Ok(Json(json!(rows.iter().map(|c| view(c, u.id)).collect::<Vec<_>>())))
}

#[derive(Deserialize)]
pub struct CrewInput {
    name: String,
    #[serde(default)]
    penalty: String,
    keep_days: Option<i64>,
}

fn clean(i: &CrewInput) -> AppResult<(String, String, i64)> {
    let name = i.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 40 {
        return Err(AppError::BadRequest("Der Name braucht 1 bis 40 Zeichen.".into()));
    }
    let penalty = i.penalty.trim().to_string();
    if penalty.chars().count() > 120 {
        return Err(AppError::BadRequest("Die Strafe ist zu lang (höchstens 120 Zeichen).".into()));
    }
    let keep = i.keep_days.unwrap_or(30);
    if !(1..=365).contains(&keep) {
        return Err(AppError::BadRequest("Die Aufbewahrung geht von 1 bis 365 Tagen.".into()));
    }
    Ok((name, penalty, keep))
}

pub async fn create(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<CrewInput>) -> AppResult<(StatusCode, Json<serde_json::Value>)> {
    let (name, penalty, keep) = clean(&i)?;
    let code = crate::widget::new_key()?[..16].to_string();
    let id: i64 = sqlx::query_scalar("INSERT INTO crews (name, code, owner_id, penalty, keep_days) VALUES (?, ?, ?, ?, ?) RETURNING id")
        .bind(name).bind(&code).bind(u.id).bind(penalty).bind(keep).fetch_one(&s.db).await?;
    sqlx::query("INSERT INTO crew_members (crew_id, user_id) VALUES (?, ?)").bind(id).bind(u.id).execute(&s.db).await?;
    Ok((StatusCode::CREATED, Json(view(&load(&s.db, id, u.id).await?, u.id))))
}

#[derive(Deserialize)]
pub struct JoinInput {
    code: String,
}

pub async fn join(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Json(i): Json<JoinInput>) -> AppResult<Json<serde_json::Value>> {
    let code = i.code.trim().to_lowercase();
    let id: Option<i64> = sqlx::query_scalar("SELECT id FROM crews WHERE code = ?").bind(&code).fetch_optional(&s.db).await?;
    let Some(id) = id else { return Err(AppError::NotFound("Diesen Code gibt es nicht.".into())) };
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM crew_members WHERE crew_id = ?").bind(id).fetch_one(&s.db).await?;
    if n >= MAX_MEMBERS {
        return Err(AppError::BadRequest("Die Gruppe ist voll.".into()));
    }
    sqlx::query("INSERT OR IGNORE INTO crew_members (crew_id, user_id) VALUES (?, ?)").bind(id).bind(u.id).execute(&s.db).await?;
    Ok(Json(view(&load(&s.db, id, u.id).await?, u.id)))
}

pub async fn update(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>, Json(i): Json<CrewInput>) -> AppResult<Json<serde_json::Value>> {
    let c = load(&s.db, id, u.id).await?;
    if c.owner_id != u.id {
        return Err(AppError::Forbidden("Nur wer die Gruppe gegründet hat, ändert sie.".into()));
    }
    let (name, penalty, keep) = clean(&i)?;
    sqlx::query("UPDATE crews SET name = ?, penalty = ?, keep_days = ? WHERE id = ?").bind(name).bind(penalty).bind(keep).bind(id).execute(&s.db).await?;
    crate::proof::sweep(&s.db).await?;
    Ok(Json(view(&load(&s.db, id, u.id).await?, u.id)))
}

/// Gründer: Gruppe auflösen. Alle anderen: Gruppe verlassen.
pub async fn leave(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<StatusCode> {
    let c = load(&s.db, id, u.id).await?;
    if c.owner_id == u.id {
        sqlx::query("DELETE FROM crews WHERE id = ?").bind(id).execute(&s.db).await?;
    } else {
        sqlx::query("DELETE FROM crew_members WHERE crew_id = ? AND user_id = ?").bind(id).bind(u.id).execute(&s.db).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Neueste Beweisfotos aller Mitglieder.
pub async fn feed(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<Json<serde_json::Value>> {
    let c = load(&s.db, id, u.id).await?;
    #[allow(clippy::type_complexity)]
    let rows: Vec<(i64, String, String, Option<String>, String, bool, String, String, i64, Option<String>, String, i64, i64)> = sqlx::query_as(
        "SELECT p.id, p.day, p.created_at, p.ai_verdict, p.ai_note, p.data IS NOT NULL, h.title, h.icon, p.user_id, us.display_name, us.username,
                (SELECT COUNT(*) FROM proof_flags f JOIN crew_members fm ON fm.user_id = f.user_id AND fm.crew_id = ?1 WHERE f.proof_id = p.id),
                (SELECT COUNT(*) FROM proof_flags f WHERE f.proof_id = p.id AND f.user_id = ?2)
         FROM proofs p JOIN habits h ON h.id = p.habit_id JOIN users us ON us.id = p.user_id
         JOIN crew_members m ON m.user_id = p.user_id AND m.crew_id = ?1
         ORDER BY p.created_at DESC, p.id DESC LIMIT 60",
    )
    .bind(id)
    .bind(u.id)
    .fetch_all(&s.db)
    .await?;
    let others = (c.members - 1).max(1);
    let list: Vec<_> = rows
        .into_iter()
        .map(|(pid, day, at, verdict, note, has_image, title, icon, uid, display, username, flags, mine_flag)| {
            json!({
                "id": pid, "day": day, "at": at, "ai": verdict, "ai_note": note, "has_image": has_image, "habit": title, "icon": icon,
                "name": display.filter(|d| !d.is_empty()).unwrap_or(username), "mine": uid == u.id,
                "flags": flags, "flagged": mine_flag > 0, "void": flags * 2 > others,
            })
        })
        .collect();
    Ok(Json(json!(list)))
}

#[derive(Serialize)]
struct Score {
    username: String,
    name: String,
    me: bool,
    done: f64,
    expected: f64,
    rate: f64,
    voided: u32,
}

fn excused_weight(h: &Habit, d: NaiveDate) -> f64 {
    let s = h.schedule();
    match s.freq {
        Freq::Weekly => s.per_week as f64 / 7.0,
        _ if s.scheduled_on(d) => 1.0,
        _ => 0.0,
    }
}

/// Erledigt und fällig eines Habits im Zeitraum. Freie Tage (Überspringen, Pause) zählen nicht als fällig,
/// Tage mit abgelehntem Foto nicht als erledigt.
fn habit_score(h: &Habit, from: NaiveDate, to: NaiveDate, done: &BTreeSet<NaiveDate>, excused: &BTreeSet<NaiveDate>, void: &BTreeSet<NaiveDate>) -> (f64, f64, u32) {
    let f = from.max(h.start());
    let t = h.end_date.as_deref().and_then(|e| habits::parse_day(e).ok()).map_or(to, |e| e.min(to));
    if t < f {
        return (0.0, 0.0, 0);
    }
    let in_range = |d: &&NaiveDate| **d >= f && **d <= t;
    let free: f64 = excused.iter().filter(in_range).filter(|d| !done.contains(d)).map(|d| excused_weight(h, *d)).sum();
    let expected = (h.schedule().expected(f, t) - free).max(0.0);
    let voided = void.iter().filter(in_range).filter(|d| done.contains(d)).count() as u32;
    let got = done.iter().filter(in_range).filter(|d| !void.contains(d)).count() as f64;
    (got.min(expected), expected, voided)
}

async fn member_score(db: &SqlitePool, crew_id: i64, others: i64, uid: i64, from: NaiveDate, to: NaiveDate) -> AppResult<(f64, f64, u32)> {
    let hs: Vec<Habit> = habits::list_habits(db, uid, false).await?;
    let proof_ids: Vec<i64> = sqlx::query_scalar("SELECT p.habit_id FROM habit_proof p JOIN habits h ON h.id = p.habit_id WHERE h.user_id = ?").bind(uid).fetch_all(db).await?;
    let pauses = habits::pause_days(db, uid).await?;
    let rows: Vec<(i64, String, String)> = sqlx::query_as("SELECT c.habit_id, c.day, c.status FROM checks c JOIN habits h ON h.id = c.habit_id WHERE h.user_id = ? AND c.day >= ? AND c.day <= ?")
        .bind(uid).bind(habits::fmt(from)).bind(habits::fmt(to)).fetch_all(db).await?;
    let voided: Vec<(i64, String)> = sqlx::query_as(
        "SELECT p.habit_id, p.day FROM proofs p WHERE p.user_id = ?1 AND p.day >= ?2 AND p.day <= ?3
         AND (SELECT COUNT(*) FROM proof_flags f JOIN crew_members fm ON fm.user_id = f.user_id AND fm.crew_id = ?4 WHERE f.proof_id = p.id) * 2 > ?5",
    )
    .bind(uid).bind(habits::fmt(from)).bind(habits::fmt(to)).bind(crew_id).bind(others)
    .fetch_all(db)
    .await?;
    let mut done: HashMap<i64, BTreeSet<NaiveDate>> = HashMap::new();
    let mut skip: HashMap<i64, BTreeSet<NaiveDate>> = HashMap::new();
    for (hid, day, st) in rows {
        let Ok(d) = habits::parse_day(&day) else { continue };
        match st.as_str() {
            "done" => { done.entry(hid).or_default().insert(d); }
            "skip" => { skip.entry(hid).or_default().insert(d); }
            _ => {}
        }
    }
    let mut void: HashMap<i64, BTreeSet<NaiveDate>> = HashMap::new();
    for (hid, day) in voided {
        if let Ok(d) = habits::parse_day(&day) {
            void.entry(hid).or_default().insert(d);
        }
    }
    let empty = BTreeSet::new();
    let (mut got, mut exp, mut vd) = (0.0, 0.0, 0);
    for h in hs.iter().filter(|h| proof_ids.contains(&h.id)) {
        let mut excused = skip.get(&h.id).cloned().unwrap_or_default();
        if let Some(p) = pauses.get(&h.id) {
            excused.extend(p);
        }
        let (g, e, v) = habit_score(h, from, to, done.get(&h.id).unwrap_or(&empty), &excused, void.get(&h.id).unwrap_or(&empty));
        got += g;
        exp += e;
        vd += v;
    }
    Ok((got, exp, vd))
}

#[derive(Deserialize)]
pub struct MonthQ {
    month: Option<String>,
}

fn parse_month(m: Option<&str>) -> AppResult<NaiveDate> {
    match m {
        None => Ok(habits::month_bounds(habits::today()).0),
        Some(m) => NaiveDate::parse_from_str(&format!("{m}-01"), "%Y-%m-%d").map_err(|_| AppError::BadRequest("Der Monat muss JJJJ-MM sein.".into())),
    }
}

/// Wertung eines Monats. Wer die niedrigste Quote hat, schuldet die Strafe; bei Gleichstand aller niemand.
pub async fn ranking(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>, Query(q): Query<MonthQ>) -> AppResult<Json<serde_json::Value>> {
    let c = load(&s.db, id, u.id).await?;
    let from = parse_month(q.month.as_deref())?;
    let (_, month_end) = habits::month_bounds(from);
    let today = habits::today();
    if from > today {
        return Err(AppError::BadRequest("Dieser Monat liegt in der Zukunft.".into()));
    }
    let to = month_end.min(today);
    let members: Vec<(i64, Option<String>, String)> = sqlx::query_as("SELECT u.id, u.display_name, u.username FROM crew_members m JOIN users u ON u.id = m.user_id WHERE m.crew_id = ? ORDER BY m.joined_at, u.id")
        .bind(id).fetch_all(&s.db).await?;
    let mut scores = Vec::new();
    for (uid, display, username) in members {
        let (done, expected, voided) = member_score(&s.db, id, (c.members - 1).max(1), uid, from, to).await?;
        if expected <= 0.0 {
            continue;
        }
        scores.push(Score { name: display.filter(|d| !d.is_empty()).unwrap_or_else(|| username.clone()), username, me: uid == u.id, done, expected, rate: done / expected, voided });
    }
    scores.sort_by(|a, b| b.rate.total_cmp(&a.rate).then(b.done.total_cmp(&a.done)));
    let losers = pick_losers(&scores.iter().map(|x| (x.username.clone(), x.rate, x.done)).collect::<Vec<_>>());
    let month = from.format("%Y-%m").to_string();
    let paid: Vec<String> = sqlx::query_scalar("SELECT u.username FROM crew_paid p JOIN users u ON u.id = p.user_id WHERE p.crew_id = ? AND p.month = ?").bind(id).bind(&month).fetch_all(&s.db).await?;
    Ok(Json(json!({
        "month": month, "final": month_end < today, "penalty": c.penalty, "scores": scores, "losers": losers, "paid": paid, "owner": c.owner_id == u.id,
    })))
}

/// Niedrigste Quote verliert, bei gleicher Quote die mit weniger Erledigtem. Haben alle dasselbe, verliert niemand.
pub fn pick_losers(scores: &[(String, f64, f64)]) -> Vec<String> {
    if scores.len() < 2 {
        return vec![];
    }
    let eq = |a: f64, b: f64| (a - b).abs() < 1e-9;
    let min_rate = scores.iter().map(|s| s.1).fold(f64::MAX, f64::min);
    let max_rate = scores.iter().map(|s| s.1).fold(f64::MIN, f64::max);
    if eq(min_rate, max_rate) {
        return vec![];
    }
    let low: Vec<_> = scores.iter().filter(|s| eq(s.1, min_rate)).collect();
    let min_done = low.iter().map(|s| s.2).fold(f64::MAX, f64::min);
    low.into_iter().filter(|s| eq(s.2, min_done)).map(|s| s.0.clone()).collect()
}

#[derive(Deserialize)]
pub struct PaidInput {
    username: String,
    paid: bool,
}

/// Der Gründer hält fest, wer die Strafe eines abgeschlossenen Monats bezahlt hat.
pub async fn mark_paid(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path((id, month)): Path<(i64, String)>, Json(i): Json<PaidInput>) -> AppResult<StatusCode> {
    let c = load(&s.db, id, u.id).await?;
    if c.owner_id != u.id {
        return Err(AppError::Forbidden("Nur wer die Gruppe gegründet hat, hakt Strafen ab.".into()));
    }
    parse_month(Some(&month))?;
    let uid: Option<i64> = sqlx::query_scalar("SELECT u.id FROM crew_members m JOIN users u ON u.id = m.user_id WHERE m.crew_id = ? AND u.username = ?").bind(id).bind(&i.username).fetch_optional(&s.db).await?;
    let Some(uid) = uid else { return Err(AppError::NotFound("Die Person ist nicht in der Gruppe.".into())) };
    if i.paid {
        sqlx::query("INSERT OR IGNORE INTO crew_paid (crew_id, month, user_id) VALUES (?, ?, ?)").bind(id).bind(&month).bind(uid).execute(&s.db).await?;
    } else {
        sqlx::query("DELETE FROM crew_paid WHERE crew_id = ? AND month = ? AND user_id = ?").bind(id).bind(&month).bind(uid).execute(&s.db).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}
