use std::net::SocketAddr;

use axum::{
    extract::{ConnectInfo, Request, State},
    http::HeaderMap,
    middleware::Next,
    response::Response,
};

use crate::{
    config::AuthMode,
    error::{AppError, AppResult},
    state::AppState,
};

/// The authenticated user, inserted into request extensions by [`require_user`].
#[derive(Debug, Clone)]
pub struct CurrentUser {
    pub id: i64,
    pub username: String,
    pub display_name: Option<String>,
}

fn header_value(headers: &HeaderMap, name: &axum::http::HeaderName) -> Option<String> {
    headers
        .get(name)
        .map(|v| String::from_utf8_lossy(v.as_bytes()).trim().to_string())
        .filter(|v| !v.is_empty())
}

/// Resolves the user for every protected request.
///
/// In `authelia` mode the reverse proxy sets `Remote-User`, `Remote-Name` and `Remote-Email`.
/// The container must only be reachable through that proxy; `TRUSTED_PROXIES` enforces this
/// at the application level (fail closed).
pub async fn require_user(State(state): State<AppState>, mut req: Request, next: Next) -> AppResult<Response> {
    let cfg = &state.config;
    let (username, display_name, email) = match cfg.auth_mode {
        AuthMode::None => (cfg.default_user.clone(), None, None),
        AuthMode::Demo => {
            let (user, set_cookie) = crate::demo::session(&state, crate::demo::identify(&state, &req)).await?;
            let id = user_id(&state, &user, Some("Demo"), None).await?;
            req.extensions_mut().insert(CurrentUser { id, username: user, display_name: Some("Demo".into()) });
            let mut resp = next.run(req).await;
            resp.headers_mut().insert("x-kit-user", axum::http::HeaderValue::from(id));
            if let Some(c) = set_cookie {
                resp.headers_mut().append(axum::http::header::SET_COOKIE, c);
            }
            return Ok(resp);
        }
        AuthMode::Authelia => {
            let peer = req
                .extensions()
                .get::<ConnectInfo<SocketAddr>>()
                .map(|c| c.0)
                .ok_or_else(|| AppError::Forbidden("Keine Peer-Adresse.".into()))?;
            let ip = peer.ip().to_canonical();
            if cfg.trusted_proxies.is_empty() || !cfg.trusted_proxies.iter().any(|net| net.contains(&ip)) {
                tracing::warn!(%ip, "request from untrusted address rejected");
                return Err(AppError::Forbidden("Zugriff nur über den Reverse Proxy erlaubt.".into()));
            }
            let headers = req.headers();
            let user = header_value(headers, &cfg.header_user).ok_or_else(|| {
                AppError::Unauthorized(format!(
                    "Kein Benutzer-Header ({}) gefunden. Läuft die Anfrage über Authelia?",
                    cfg.header_user
                ))
            })?;
            (user, header_value(headers, &cfg.header_name), header_value(headers, &cfg.header_email))
        }
    };

    let id = user_id(&state, &username, display_name.as_deref(), email.as_deref()).await?;
    req.extensions_mut().insert(CurrentUser { id, username, display_name });
    let mut resp = next.run(req).await;
    // Der Service Worker erkennt daran einen Nutzerwechsel und leert seinen Datenspeicher.
    resp.headers_mut().insert("x-kit-user", axum::http::HeaderValue::from(id));
    Ok(resp)
}

async fn user_id(state: &AppState, username: &str, display_name: Option<&str>, email: Option<&str>) -> AppResult<i64> {
    if let Some(id) = state.user_cache.read().await.get(username) {
        return Ok(*id);
    }
    let id: i64 = sqlx::query_scalar(
        "INSERT INTO users (username, display_name, email) VALUES (?, ?, ?)
         ON CONFLICT(username) DO UPDATE SET
            display_name = COALESCE(excluded.display_name, users.display_name),
            email = COALESCE(excluded.email, users.email)
         RETURNING id",
    )
    .bind(username)
    .bind(display_name)
    .bind(email)
    .fetch_one(&state.db)
    .await?;
    state.user_cache.write().await.insert(username.to_string(), id);
    Ok(id)
}

/// Kommt die Anfrage von einer angemeldeten Person? Ohne Fehler und ohne Seiteneffekt, für die Startseite:
/// Angemeldete bekommen die App, alle anderen die öffentliche Übersicht.
pub fn is_signed_in(state: &AppState, peer: Option<SocketAddr>, headers: &HeaderMap) -> bool {
    let cfg = &state.config;
    match cfg.auth_mode {
        AuthMode::None | AuthMode::Demo => true,
        AuthMode::Authelia => {
            let Some(peer) = peer else { return false };
            let ip = peer.ip().to_canonical();
            !cfg.trusted_proxies.is_empty() && cfg.trusted_proxies.iter().any(|net| net.contains(&ip)) && header_value(headers, &cfg.header_user).is_some()
        }
    }
}
