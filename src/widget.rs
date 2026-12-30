//! Read-only widgets for embedding (iframe or homepage dashboards).
//! Access works with a personal widget key, without Authelia.

use axum::{
    extract::{Query, State},
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;

use crate::{
    assets,
    error::{AppError, AppResult},
    habits,
    state::AppState,
};

pub fn new_key() -> anyhow::Result<String> {
    use std::io::Read;
    let mut buf = [0u8; 24];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut buf)?;
    Ok(hex::encode(buf))
}

#[derive(Deserialize)]
pub struct KeyQuery {
    key: Option<String>,
}

pub async fn widget_json(
    State(s): State<AppState>,
    headers: axum::http::HeaderMap,
    Query(q): Query<KeyQuery>,
) -> AppResult<Json<habits::WidgetData>> {
    let key = q
        .key
        .or_else(|| headers.get("x-widget-key").and_then(|v| v.to_str().ok()).map(str::to_string))
        .filter(|k| k.len() >= 16)
        .ok_or_else(|| AppError::Unauthorized("Widget-Schlüssel fehlt.".into()))?;
    let row: Option<(i64, String, Option<String>)> =
        sqlx::query_as("SELECT id, username, display_name FROM users WHERE widget_key = ?").bind(&key).fetch_optional(&s.db).await?;
    match row {
        Some((id, username, display)) => {
            Ok(Json(habits::widget_data(&s.db, id, display.unwrap_or(username)).await?))
        }
        _ => Err(AppError::Unauthorized("Widget-Schlüssel ungültig.".into())),
    }
}

/// `widget.html` steht in der Dateiliste des Service Workers und muss deshalb erreichbar sein.
/// `/widget/<art>` is the page, `/widget/*.js|css` and `/widget/fonts/*` are its assets.
pub async fn widget_route(State(s): State<AppState>, axum::extract::Path(rest): axum::extract::Path<String>) -> Response {
    let path = if let Some(font) = rest.strip_prefix("fonts/") {
        format!("kit/fonts/{font}")
    } else if matches!(rest.as_str(), "widget.js" | "widget.css" | "render.js" | "boot.js" | "habits-widget.js") {
        format!("widget/{rest}")
    } else if matches!(rest.as_str(), "heute" | "streak" | "heatmap" | "woche" | "widget.html") {
        "widget/widget.html".to_string()
    } else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mut res = assets::serve(&path).await;
    if path.ends_with(".html") {
        let csp = format!(
            "default-src 'none'; script-src 'self'; style-src 'self'; font-src 'self'; connect-src 'self'; \
             base-uri 'none'; frame-ancestors {}",
            s.config.widget_frame_ancestors
        );
        if let Ok(v) = HeaderValue::from_str(&csp) {
            res.headers_mut().insert(header::CONTENT_SECURITY_POLICY, v);
        }
    }
    res
}
