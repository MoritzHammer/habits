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
mod demo;
mod effort;
mod config;
mod crew;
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
mod proof;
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

use std::net::SocketAddr;

use anyhow::Context;
use axum::{extract::Request, http::HeaderValue, middleware::Next, response::Response, Router};
use tower_http::{compression::CompressionLayer, trace::TraceLayer};

use crate::state::AppState;

static MIGRATIONS: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// Öffnet `<data_dir>/habits.sqlite` über das Kit: WAL, Fremdschlüssel und vor jeder ausstehenden
/// Migration eine Sicherung unter `<data_dir>/backups`. Die Tabelle `users` legt Migration 0001 an.
pub async fn open_db(data_dir: &std::path::Path) -> anyhow::Result<sqlx::SqlitePool> {
    let kit = bauhaus_kit::KitConfig {
        app: "habits",
        bind_addr: String::new(),
        data_dir: data_dir.to_path_buf(),
        auth_mode: bauhaus_kit::AuthMode::None,
        trusted_proxies: Vec::new(),
        default_user: String::new(),
        admin_user: String::new(),
        logout_url: None,
        nightly_time: None,
        public_url: None,
        ntfy_url: None,
        lan_services: Vec::new(),
        img_sources: Vec::new(),
        own_users_table: true,
    };
    bauhaus_kit::db::open(&kit, &MIGRATIONS).await
}

fn config_is_demo(state: &AppState) -> bool {
    state.config.auth_mode == config::AuthMode::Demo
}

pub fn build_app(state: AppState) -> Router {
    api::router(state.clone())
        .fallback(assets::handler)
        .layer(axum::middleware::from_fn_with_state(state.clone(), demo::guard))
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
    let db = open_db(&config.data_dir).await?;
    let addr = config.bind_addr.clone();
    if config.auth_mode == config::AuthMode::None {
        tracing::warn!("AUTH_MODE=none: keine Anmeldung, nur für lokale Tests");
    }
    let state = AppState::new(db, config);
    secrets::migrate(&state.db).await.context("Geheimnisse konnten nicht verschlüsselt werden")?;
    if config_is_demo(&state) {
        tracing::warn!("AUTH_MODE=demo: öffentliche Demo mit Beispieldaten, Hintergrunddienste und Zugänge nach außen sind aus");
        demo::spawn_cleanup(state.clone());
    } else {
        push::spawn_scheduler(state.clone());
        proof::spawn_sweeper(state.clone());
        calsub::spawn_scheduler(state.clone());
        library::spawn_scheduler(state.clone());
        caldav::spawn_pull_scheduler(state.clone());
    }
    let app = build_app(state);
    let listener = tokio::net::TcpListener::bind(&addr).await.with_context(|| format!("Bind auf {addr} fehlgeschlagen"))?;
    tracing::info!("habits läuft auf {addr}");
    axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await?;
    Ok(())
}
