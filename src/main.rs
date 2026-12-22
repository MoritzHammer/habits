mod account;
mod achievements;
mod api;
mod assets;
mod auth;
mod backfill;
mod caldav;
mod goals;
mod calsub;
mod datacare;
mod daytypes;
mod effort;
mod config;
mod error;
mod habits;
mod healthsync;
mod hooks;
mod library;
mod mood;
mod motivation;
mod netguard;
mod ntfy;
mod onboarding;
mod pauses;
mod public;
mod ratelimit;
mod portability;
mod secrets;
mod push;
mod review;
mod routine;
mod schedule;
mod sharing;
mod state;
mod widget;

#[cfg(test)]
mod tests;

use std::{net::SocketAddr, str::FromStr};

use anyhow::Context;
use axum::{extract::Request, http::HeaderValue, middleware::Next, response::Response, Router};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use tower_http::{compression::CompressionLayer, trace::TraceLayer};

use crate::state::AppState;

pub async fn open_db(path: &str) -> anyhow::Result<sqlx::SqlitePool> {
    let opts = SqliteConnectOptions::from_str(path)?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .foreign_keys(true)
        .busy_timeout(std::time::Duration::from_secs(5));
    let pool = SqlitePoolOptions::new().max_connections(8).connect_with(opts).await?;
    sqlx::migrate!("./migrations").run(&pool).await.context("Migrationen fehlgeschlagen")?;
    Ok(pool)
}

pub fn build_app(state: AppState) -> Router {
    api::router(state.clone())
        .fallback(assets::handler)
        .layer(axum::middleware::from_fn(security_headers))
        .layer(CompressionLayer::new())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn security_headers(req: Request, next: Next) -> Response {
    let path = req.uri().path().to_string();
    let is_widget = path.starts_with("/widget/");
    let no_store = path.starts_with("/api/") && path != "/api/health";
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert("x-content-type-options", HeaderValue::from_static("nosniff"));
    h.insert("referrer-policy", HeaderValue::from_static("same-origin"));
    h.insert("permissions-policy", HeaderValue::from_static("camera=(), microphone=(), geolocation=(), payment=()"));
    h.insert("cross-origin-opener-policy", HeaderValue::from_static("same-origin"));
    if no_store {
        h.insert("cache-control", HeaderValue::from_static("no-store"));
    }
    if !is_widget {
        h.insert("cross-origin-resource-policy", HeaderValue::from_static("same-origin"));
        h.insert("x-frame-options", HeaderValue::from_static("DENY"));
        h.insert(
            "content-security-policy",
            HeaderValue::from_static(
                "default-src 'self'; img-src 'self' data:; style-src 'self'; script-src 'self'; \
                 connect-src 'self'; frame-src 'self'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'",
            ),
        );
    }
    res
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "habits=info,tower_http=info".into()))
        .init();
    let config = config::Config::from_env()?;
    std::fs::create_dir_all(&config.data_dir).context("DATA_DIR nicht anlegbar")?;
    let db_path = format!("sqlite://{}", config.data_dir.join("habits.sqlite").display());
    let db = open_db(&db_path).await?;
    let addr = config.bind_addr.clone();
    if config.auth_mode == config::AuthMode::None {
        tracing::warn!("AUTH_MODE=none: keine Anmeldung, nur für lokale Tests");
    }
    let state = AppState::new(db, config);
    secrets::migrate(&state.db).await.context("Geheimnisse konnten nicht verschlüsselt werden")?;
    push::spawn_scheduler(state.clone());
    calsub::spawn_scheduler(state.clone());
    library::spawn_scheduler(state.clone());
    caldav::spawn_pull_scheduler(state.clone());
    let app = build_app(state);
    let listener = tokio::net::TcpListener::bind(&addr).await.with_context(|| format!("Bind auf {addr} fehlgeschlagen"))?;
    tracing::info!("habits läuft auf {addr}");
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await?;
    Ok(())
}
