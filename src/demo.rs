//! Öffentliche Demo (`AUTH_MODE=demo`). Wer die Seite öffnet, bekommt per Cookie ein eigenes Konto mit
//! Beispieldaten. Die Konten sind voneinander getrennt, leben nur `DEMO_TTL_HOURS` Stunden und werden
//! automatisch gelöscht. Alles, was nach außen spricht (Kalender, ntfy, Push, Bibliothek, Kalender-Abos,
//! Tokens, Import, Gruppen, öffentliche Profile), ist gesperrt, und die Zugänge des Betreibers
//! (CALDAV_*, NTFY_*, ADMIN_USERS, BACKUP_DIR) werden in dieser Betriebsart gar nicht erst gelesen.

use axum::{
    extract::{Request, State},
    http::{header, HeaderValue, Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;

use crate::{
    error::{AppError, AppResult},
    habits::{fmt, today},
    ratelimit::{self, Class},
    state::AppState,
};

const COOKIE: &str = "habits_demo";
const PREFIX: &str = "demo-";

fn cookie_token(req: &Request) -> Option<String> {
    let raw = req.headers().get(header::COOKIE)?.to_str().ok()?;
    raw.split(';')
        .filter_map(|p| p.trim().strip_prefix(COOKIE)?.strip_prefix('='))
        .map(str::to_string)
        .find(|t| t.len() == 52 && t.chars().all(|c| c.is_ascii_alphanumeric()))
}

fn cookie_header(token: &str, ttl_hours: i64, https: bool) -> HeaderValue {
    let secure = if https { "; Secure" } else { "" };
    HeaderValue::from_str(&format!("{COOKIE}={token}; Path=/; Max-Age={}; HttpOnly; SameSite=Lax{secure}", ttl_hours * 3600)).expect("cookie")
}

/// Benutzername aus dem Cookie, sonst ein neues Konto mit Beispieldaten. Das zweite Ergebnis ist ein neues Set-Cookie.
pub fn identify(s: &AppState, req: &Request) -> Visitor {
    // Aus der Anfrage nur Kopien nehmen: Request ist nicht Sync und darf nicht über ein await gehalten werden.
    Visitor {
        token: cookie_token(req),
        ip: ratelimit::client_ip(&s.config.trusted_proxies, req.extensions(), req.headers()),
        https: req.headers().get("x-forwarded-proto").and_then(|v| v.to_str().ok()) == Some("https"),
    }
}

pub struct Visitor {
    token: Option<String>,
    ip: Option<std::net::IpAddr>,
    https: bool,
}

pub async fn session(s: &AppState, v: Visitor) -> AppResult<(String, Option<HeaderValue>)> {
    let Visitor { token, ip, https } = v;
    if let Some(t) = token {
        let name = format!("{PREFIX}{t}");
        let known = s.user_cache.read().await.contains_key(&name)
            || sqlx::query_scalar::<_, i64>("SELECT id FROM users WHERE username = ?").bind(&name).fetch_optional(&s.db).await?.is_some();
        if known {
            return Ok((name, None));
        }
    }
    if !s.limiter.allow(Class::DemoNew, ip) {
        return Err(AppError::TooManyRequests("Zu viele neue Demo-Sitzungen von dieser Adresse. Bitte gleich noch einmal versuchen.".into()));
    }
    let used: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM users WHERE username LIKE 'demo-%'").fetch_one(&s.db).await?;
    if used >= s.config.demo_max_users {
        return Err(AppError::Unavailable("Die Demo ist gerade ausgelastet. Bitte in ein paar Minuten noch einmal versuchen.".into()));
    }
    let token = format!("{}{}", ulid::Ulid::new(), &ulid::Ulid::new().to_string()[..26]).to_ascii_lowercase();
    let name = format!("{PREFIX}{token}");
    let id: i64 = sqlx::query_scalar("INSERT INTO users (username, display_name) VALUES (?, 'Demo') RETURNING id").bind(&name).fetch_one(&s.db).await?;
    seed(s, id).await?;
    s.user_cache.write().await.insert(name.clone(), id);
    Ok((name, Some(cookie_header(&token, s.config.demo_ttl_hours, https))))
}

/// Beispieldaten: ein paar Habits mit etwa vier Monaten Verlauf, damit Serien, Statistik und Heatmap etwas zeigen.
async fn seed(s: &AppState, user: i64) -> AppResult<()> {
    let mut tx = crate::state::begin_write(&s.db).await?;
    sqlx::query("UPDATE users SET onboarding_done_at = datetime('now'), tour_done_at = datetime('now') WHERE id = ?").bind(user).execute(&mut *tx).await?;
    let mut cats = Vec::new();
    for (i, (name, color)) in [("Bewegung", "green"), ("Kopf", "blue"), ("Alltag", "yellow")].into_iter().enumerate() {
        cats.push(sqlx::query_scalar::<_, i64>("INSERT INTO categories (user_id, name, color, sort) VALUES (?, ?, ?, ?) RETURNING id").bind(user).bind(name).bind(color).bind(i as i64).fetch_one(&mut *tx).await?);
    }
    let goal: i64 = sqlx::query_scalar("INSERT INTO goals (user_id, title, color) VALUES (?, 'Halbmarathon im Herbst', 'red') RETURNING id").bind(user).fetch_one(&mut *tx).await?;
    let start = fmt(today() - chrono::Duration::days(120));
    // (Titel, Symbol, Farbe, Kategorie, Ziel, freq, pro Woche, Art, Zielwert, Einheit, Trefferquote in Prozent)
    type Row = (&'static str, &'static str, &'static str, usize, bool, &'static str, i64, &'static str, f64, &'static str, u64);
    let rows: [Row; 6] = [
        ("Laufen", "🏃", "green", 0, true, "weekly", 3, "check", 1.0, "", 62),
        ("Meditieren", "🧘", "blue", 1, false, "daily", 1, "check", 1.0, "", 78),
        ("Lesen", "📖", "blue", 1, false, "daily", 1, "count", 20.0, "Seiten", 70),
        ("Wasser trinken", "💧", "teal", 2, false, "daily", 1, "count", 8.0, "Gläser", 85),
        ("Gitarre üben", "🎸", "red", 1, false, "weekly", 4, "check", 1.0, "", 55),
        ("Tagebuch schreiben", "✍️", "yellow", 2, false, "daily", 1, "check", 1.0, "", 66),
    ];
    let mut seed = ulid::Ulid::new().random() as u64 | 1;
    let mut rnd = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % 10_000) as f64 / 10_000.0
    };
    for (i, (title, icon, color, cat, g, freq, pw, kind, target, unit, rate)) in rows.into_iter().enumerate() {
        let hid: i64 = sqlx::query_scalar(
            "INSERT INTO habits (user_id, uid, title, icon, color, category_id, goal_id, freq, per_week, start_date, sort, kind, target, unit)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) RETURNING id",
        )
        .bind(user).bind(ulid::Ulid::new().to_string().to_ascii_lowercase()).bind(title).bind(icon).bind(color).bind(cats[cat])
        .bind(g.then_some(goal)).bind(freq).bind(pw).bind(&start).bind(i as i64).bind(kind).bind(target).bind(unit)
        .fetch_one(&mut *tx).await?;
        // Heute bleibt offen, damit man gleich etwas abhaken kann.
        for d in 1..=119i64 {
            if rnd() * 100.0 >= rate as f64 {
                continue;
            }
            let day = fmt(today() - chrono::Duration::days(d));
            let value = (kind == "count").then(|| (target * (0.6 + rnd() * 0.7)).round());
            sqlx::query("INSERT INTO checks (habit_id, day, status, value) VALUES (?, ?, 'done', ?)").bind(hid).bind(day).bind(value).execute(&mut *tx).await?;
        }
    }
    tx.commit().await?;
    Ok(())
}

/// Alte Demo-Konten löschen, alle `ON DELETE CASCADE`-Daten gehen mit.
pub fn spawn_cleanup(state: AppState) {
    tokio::spawn(async move {
        loop {
            let hours = state.config.demo_ttl_hours;
            let res = sqlx::query("DELETE FROM users WHERE username LIKE 'demo-%' AND created_at < datetime('now', ?)").bind(format!("-{hours} hours")).execute(&state.db).await;
            match res {
                Ok(r) if r.rows_affected() > 0 => {
                    state.user_cache.write().await.clear();
                    tracing::info!(n = r.rows_affected(), "Demo-Konten aufgeräumt");
                }
                Err(e) => tracing::warn!("Demo-Aufräumen fehlgeschlagen: {e}"),
                _ => {}
            }
            tokio::time::sleep(std::time::Duration::from_secs(600)).await;
        }
    });
}

/// Pfade, die in der Demo gar nicht gehen (jede Methode).
const BLOCKED: &[&str] = &[
    "/api/library", "/api/calendar-subs", "/api/ntfy", "/api/push", "/api/tokens", "/api/account", "/api/import", "/api/backup", "/api/share", "/api/crews", "/api/proofs",
];

fn blocked(method: &Method, path: &str) -> bool {
    if !path.starts_with("/api/") {
        return false;
    }
    if BLOCKED.iter().any(|p| path == *p || path.starts_with(&format!("{p}/"))) {
        return true;
    }
    // Schreibend gesperrt: Einstellungen mit Kalenderzugang, öffentliche Profile, Gruppen und Anfeuern.
    let write = method != Method::GET && method != Method::HEAD;
    write && (path.starts_with("/api/settings") || path == "/api/public-settings" || path.ends_with("/public") || path.contains("/share") || path.contains("/members") || path.ends_with("/proof") || path.ends_with("/proof-mode") || path.ends_with("/cheer"))
}

/// Sperrt in der Demo alles, was nach außen wirkt, und bietet `POST /api/demo/reset` zum Neustart mit frischen Daten.
pub async fn guard(State(s): State<AppState>, req: Request, next: Next) -> Response {
    if s.config.auth_mode != crate::config::AuthMode::Demo {
        return next.run(req).await;
    }
    if req.method() == Method::POST && req.uri().path() == "/api/demo/reset" {
        if let Some(t) = cookie_token(&req) {
            let name = format!("{PREFIX}{t}");
            if let Err(e) = sqlx::query("DELETE FROM users WHERE username = ?").bind(&name).execute(&s.db).await {
                tracing::warn!("Demo-Konto konnte nicht gelöscht werden: {e}");
            }
            s.user_cache.write().await.remove(&name);
        }
        let expire = HeaderValue::from_str(&format!("{COOKIE}=; Path=/; Max-Age=0; HttpOnly; SameSite=Lax")).expect("cookie");
        return ([(header::SET_COOKIE, expire)], StatusCode::NO_CONTENT).into_response();
    }
    if blocked(req.method(), req.uri().path()) {
        return (StatusCode::FORBIDDEN, Json(json!({ "error": "Das gibt es in der Demo nicht. In einer eigenen Installation geht es." }))).into_response();
    }
    next.run(req).await
}
