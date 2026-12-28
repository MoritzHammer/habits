//! Beweisfotos: Bei Habits mit Beweis-Modus gehört ein Foto zum Erledigen. Das Foto sehen nur
//! Mitglieder der gemeinsamen Crews, eine KI-Prüfung ist optional und gibt nur eine Einschätzung ab.
//! Nach der Aufbewahrungszeit der Crew wird das Bild gelöscht (die Zeile bleibt für die Wertung).

use axum::{
    body::Bytes,
    extract::{Path, Query, State},
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Extension, Json,
};
use base64ct::{Base64, Encoding};
use chrono::Duration;
use serde::Deserialize;
use serde_json::json;
use sqlx::SqlitePool;

use crate::{
    auth::CurrentUser,
    error::{AppError, AppResult},
    habits::{self, CheckChange, Habit},
    state::AppState,
};

pub const MAX_BYTES: usize = 4 * 1024 * 1024;
const DEFAULT_KEEP_DAYS: i64 = 30;
/// Beweisfotos gibt es für heute und die zwei Tage davor, später nachreichen geht nicht.
const BACKDATE_DAYS: i64 = 2;

/// Beweis-Modus des Habits (`photo`, `photo_ai`) oder None.
pub async fn mode(db: &SqlitePool, habit_id: i64) -> AppResult<Option<String>> {
    Ok(sqlx::query_scalar("SELECT mode FROM habit_proof WHERE habit_id = ?").bind(habit_id).fetch_optional(db).await?)
}

/// Erkennt das Bildformat an den ersten Bytes. Nur JPEG, PNG und WebP werden gespeichert.
pub fn sniff(b: &[u8]) -> Option<&'static str> {
    if b.len() > 12 && b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if b.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some("image/png")
    } else if b.len() > 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        Some("image/webp")
    } else {
        None
    }
}

/// Gate für `apply_check`: ein Eintrag als erledigt braucht bei Beweis-Habits ein Foto für den Tag.
pub async fn require_for_done(db: &SqlitePool, habit: &Habit, day: &str) -> AppResult<()> {
    if mode(db, habit.id).await?.is_none() {
        return Ok(());
    }
    // Ein schon erledigter Tag (z. B. von vor dem Einschalten) darf weiter bearbeitet werden.
    let n: i64 = sqlx::query_scalar(
        "SELECT (SELECT COUNT(*) FROM proofs WHERE habit_id = ?1 AND day = ?2) + (SELECT COUNT(*) FROM checks WHERE habit_id = ?1 AND day = ?2 AND status IN ('done', 'part'))",
    )
    .bind(habit.id)
    .bind(day)
    .fetch_one(db)
    .await?;
    if n == 0 {
        return Err(AppError::BadRequest("Für dieses Habit brauchst du ein Beweisfoto.".into()));
    }
    Ok(())
}

/// Wird ein Eintrag zurückgenommen, geht auch das Foto des Tages.
pub async fn drop_for_day(db: &SqlitePool, habit_id: i64, day: &str) -> AppResult<()> {
    sqlx::query("DELETE FROM proofs WHERE habit_id = ? AND day = ?").bind(habit_id).bind(day).execute(db).await?;
    Ok(())
}

#[derive(Deserialize)]
pub struct ModeInput {
    mode: String,
}

pub async fn put_mode(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>, Json(i): Json<ModeInput>) -> AppResult<StatusCode> {
    habits::get_habit(&s.db, u.id, id).await?;
    match i.mode.as_str() {
        "off" => {
            sqlx::query("DELETE FROM habit_proof WHERE habit_id = ?").bind(id).execute(&s.db).await?;
        }
        "photo" | "photo_ai" => {
            if i.mode == "photo_ai" && s.config.ai_key.is_none() {
                return Err(AppError::BadRequest("Die KI-Prüfung ist auf diesem Server nicht eingerichtet (PROOF_AI_KEY).".into()));
            }
            sqlx::query("INSERT INTO habit_proof (habit_id, mode) VALUES (?, ?) ON CONFLICT(habit_id) DO UPDATE SET mode = excluded.mode").bind(id).bind(&i.mode).execute(&s.db).await?;
        }
        _ => return Err(AppError::BadRequest("Unbekannter Modus.".into())),
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Eigene Habits mit ihrem Beweis-Modus, dazu ob die KI-Prüfung auf dem Server möglich ist.
pub async fn settings(State(s): State<AppState>, Extension(u): Extension<CurrentUser>) -> AppResult<Json<serde_json::Value>> {
    let rows: Vec<(i64, String, String, Option<String>)> = sqlx::query_as(
        "SELECT h.id, h.title, h.icon, p.mode FROM habits h LEFT JOIN habit_proof p ON p.habit_id = h.id WHERE h.user_id = ? AND h.archived = 0 ORDER BY h.sort, h.id",
    )
    .bind(u.id)
    .fetch_all(&s.db)
    .await?;
    let list: Vec<_> = rows.into_iter().map(|(id, title, icon, mode)| json!({ "id": id, "title": title, "icon": icon, "mode": mode.unwrap_or_else(|| "off".into()) })).collect();
    Ok(Json(json!({ "habits": list, "ai": s.config.ai_key.is_some() })))
}

#[derive(Deserialize)]
pub struct DateQ {
    date: Option<String>,
}

/// Lädt das Foto hoch und hakt das Habit für den Tag ab.
pub async fn upload(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>, Query(q): Query<DateQ>, body: Bytes) -> AppResult<Json<habits::Today>> {
    let habit = habits::get_habit(&s.db, u.id, id).await?;
    let Some(mode) = mode(&s.db, id).await? else {
        return Err(AppError::BadRequest("Dieses Habit braucht kein Beweisfoto.".into()));
    };
    let day = habits::checked_day(q.date.as_deref())?;
    if day < habits::today() - Duration::days(BACKDATE_DAYS) {
        return Err(AppError::BadRequest("Ein Beweisfoto gibt es nur für heute und die letzten zwei Tage.".into()));
    }
    if body.len() > MAX_BYTES {
        return Err(AppError::BadRequest("Das Foto ist zu groß (höchstens 4 MB).".into()));
    }
    let Some(mime) = sniff(&body) else {
        return Err(AppError::BadRequest("Das ist kein Foto (JPEG, PNG oder WebP).".into()));
    };
    let day_s = habits::fmt(day);
    let proof_id: i64 = sqlx::query_scalar(
        "INSERT INTO proofs (habit_id, user_id, day, mime, data) VALUES (?, ?, ?, ?, ?)
         ON CONFLICT(habit_id, day) DO UPDATE SET mime = excluded.mime, data = excluded.data, created_at = datetime('now'), ai_verdict = NULL, ai_note = ''
         RETURNING id",
    )
    .bind(id)
    .bind(u.id)
    .bind(&day_s)
    .bind(mime)
    .bind(body.as_ref())
    .fetch_one(&s.db)
    .await?;
    sqlx::query("DELETE FROM proof_flags WHERE proof_id = ?").bind(proof_id).execute(&s.db).await?;
    habits::apply_check(&s.db, &habit, day, CheckChange { done: true, ..Default::default() }).await?;
    crate::api::invalidate_stats(&s, u.id).await;
    if mode == "photo_ai" && s.config.ai_key.is_some() {
        let (st, title, data) = (s.clone(), habit.title.clone(), body.to_vec());
        tokio::spawn(async move {
            if let Err(e) = ai_check(&st, proof_id, &title, mime, &data).await {
                tracing::warn!("KI-Prüfung fehlgeschlagen: {e:#}");
            }
        });
    }
    Ok(Json(habits::today_view(&s.db, u.id, day).await?))
}

/// Darf `viewer` das Foto sehen? Der Besitzer und alle, die mit ihm in einer Crew sind.
pub async fn can_view(db: &SqlitePool, viewer: i64, owner: i64) -> AppResult<bool> {
    if viewer == owner {
        return Ok(true);
    }
    let n: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM crew_members a JOIN crew_members b ON a.crew_id = b.crew_id WHERE a.user_id = ? AND b.user_id = ?")
        .bind(viewer)
        .bind(owner)
        .fetch_one(db)
        .await?;
    Ok(n > 0)
}

pub async fn image(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>) -> AppResult<Response> {
    let row: Option<(i64, String, Option<Vec<u8>>)> = sqlx::query_as("SELECT user_id, mime, data FROM proofs WHERE id = ?").bind(id).fetch_optional(&s.db).await?;
    let Some((owner, mime, data)) = row else { return Err(AppError::NotFound("Foto nicht gefunden.".into())) };
    if !can_view(&s.db, u.id, owner).await? {
        return Err(AppError::NotFound("Foto nicht gefunden.".into()));
    }
    let Some(data) = data else { return Err(AppError::NotFound("Das Foto ist abgelaufen und gelöscht.".into())) };
    let mut res = data.into_response();
    let h = res.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_str(&mime).unwrap_or(HeaderValue::from_static("application/octet-stream")));
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, max-age=3600"));
    Ok(res)
}

#[derive(Deserialize)]
pub struct FlagInput {
    flag: bool,
}

/// Zweifel an einem Foto eines anderen Crew-Mitglieds setzen oder zurücknehmen.
pub async fn flag(State(s): State<AppState>, Extension(u): Extension<CurrentUser>, Path(id): Path<i64>, Json(i): Json<FlagInput>) -> AppResult<StatusCode> {
    let owner: Option<i64> = sqlx::query_scalar("SELECT user_id FROM proofs WHERE id = ?").bind(id).fetch_optional(&s.db).await?;
    let Some(owner) = owner else { return Err(AppError::NotFound("Foto nicht gefunden.".into())) };
    if owner == u.id {
        return Err(AppError::BadRequest("An deinem eigenen Foto kannst du nicht zweifeln.".into()));
    }
    if !can_view(&s.db, u.id, owner).await? {
        return Err(AppError::NotFound("Foto nicht gefunden.".into()));
    }
    if i.flag {
        sqlx::query("INSERT OR IGNORE INTO proof_flags (proof_id, user_id) VALUES (?, ?)").bind(id).bind(u.id).execute(&s.db).await?;
    } else {
        sqlx::query("DELETE FROM proof_flags WHERE proof_id = ? AND user_id = ?").bind(id).bind(u.id).execute(&s.db).await?;
    }
    Ok(StatusCode::NO_CONTENT)
}

/// Löscht Bilder, die älter sind als die kürzeste Aufbewahrung der Crews ihres Besitzers (ohne Crew 30 Tage).
pub async fn sweep(db: &SqlitePool) -> AppResult<u64> {
    let r = sqlx::query(
        "UPDATE proofs SET data = NULL WHERE data IS NOT NULL AND created_at < datetime('now', '-' || COALESCE(
            (SELECT MIN(c.keep_days) FROM crew_members m JOIN crews c ON c.id = m.crew_id WHERE m.user_id = proofs.user_id), ?) || ' days')",
    )
    .bind(DEFAULT_KEEP_DAYS)
    .execute(db)
    .await?;
    Ok(r.rows_affected())
}

pub fn spawn_sweeper(state: AppState) {
    tokio::spawn(async move {
        loop {
            match sweep(&state.db).await {
                Ok(n) if n > 0 => tracing::info!(n, "abgelaufene Beweisfotos gelöscht"),
                Err(e) => tracing::warn!("Beweisfotos aufräumen fehlgeschlagen: {e}"),
                _ => {}
            }
            tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
        }
    });
}

/// Fragt die Anthropic API, ob das Foto zum Habit passt. Das Ergebnis ist nur eine Einschätzung.
async fn ai_check(s: &AppState, proof_id: i64, title: &str, mime: &str, data: &[u8]) -> anyhow::Result<()> {
    let Some(key) = &s.config.ai_key else { return Ok(()) };
    let prompt = format!(
        "Ein Freund behauptet, heute das Habit \"{title}\" erledigt zu haben, und schickt dieses Foto als Beweis. \
         Zeigt das Foto plausibel, dass das Habit gemacht wurde (Ort, Gegenstände, Tätigkeit)? \
         Antworte nur mit JSON: {{\"verdict\":\"ok\"|\"doubtful\"|\"no\",\"note\":\"kurzer deutscher Grund, höchstens 12 Wörter\"}}. \
         ok = passt, doubtful = unklar oder schwer zu sagen, no = passt erkennbar nicht oder ist offensichtlich ein Fake."
    );
    let body = json!({
        "model": s.config.ai_model,
        "max_tokens": 200,
        "messages": [{ "role": "user", "content": [
            { "type": "image", "source": { "type": "base64", "media_type": mime, "data": Base64::encode_string(data) } },
            { "type": "text", "text": prompt }
        ] }]
    });
    let res = s
        .http
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", key)
        .header("anthropic-version", "2023-06-01")
        .timeout(std::time::Duration::from_secs(60))
        .json(&body)
        .send()
        .await?;
    if !res.status().is_success() {
        anyhow::bail!("API antwortete {}", res.status());
    }
    let v: serde_json::Value = res.json().await?;
    let text = v["content"][0]["text"].as_str().unwrap_or_default();
    let (verdict, note) = parse_verdict(text).ok_or_else(|| anyhow::anyhow!("Antwort nicht lesbar"))?;
    sqlx::query("UPDATE proofs SET ai_verdict = ?, ai_note = ? WHERE id = ?").bind(verdict).bind(note).bind(proof_id).execute(&s.db).await?;
    Ok(())
}

/// Liest `{"verdict": ..., "note": ...}` aus der Modellantwort (auch mit Text drumherum).
pub fn parse_verdict(text: &str) -> Option<(&'static str, String)> {
    let (a, b) = (text.find('{')?, text.rfind('}')?);
    let v: serde_json::Value = serde_json::from_str(text.get(a..=b)?).ok()?;
    let verdict = match v["verdict"].as_str()? {
        "ok" => "ok",
        "doubtful" => "doubtful",
        "no" => "no",
        _ => return None,
    };
    let note: String = v["note"].as_str().unwrap_or_default().chars().take(120).collect();
    Some((verdict, note))
}

/// Beweis-Modus je Habit und Foto-ID je Habit für einen Tag (für die Heute-Ansicht).
pub async fn day_info(db: &SqlitePool, user_id: i64, day: chrono::NaiveDate) -> AppResult<(std::collections::HashMap<i64, String>, std::collections::HashMap<i64, i64>)> {
    let modes: Vec<(i64, String)> = sqlx::query_as("SELECT p.habit_id, p.mode FROM habit_proof p JOIN habits h ON h.id = p.habit_id WHERE h.user_id = ?").bind(user_id).fetch_all(db).await?;
    if modes.is_empty() {
        return Ok(Default::default());
    }
    let ids: Vec<(i64, i64)> = sqlx::query_as("SELECT habit_id, id FROM proofs WHERE user_id = ? AND day = ?").bind(user_id).bind(habits::fmt(day)).fetch_all(db).await?;
    Ok((modes.into_iter().collect(), ids.into_iter().collect()))
}
