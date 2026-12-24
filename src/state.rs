use std::{collections::HashMap, sync::Arc};

use sqlx::SqlitePool;
use tokio::sync::RwLock;

use crate::config::Config;

#[derive(Clone)]
pub struct AppState {
    pub db: SqlitePool,
    pub config: Arc<Config>,
    pub http: reqwest::Client,
    /// Zähler für die öffentlichen Endpunkte, je Klasse und Client-IP.
    pub limiter: Arc<crate::ratelimit::Limiter>,
    /// Erlaubte Ausnahmen für serverseitige Abrufe (siehe netguard).
    pub allow: Arc<crate::netguard::Allow>,
    pub user_cache: Arc<RwLock<HashMap<String, i64>>>,
    pub stats_cache: Arc<RwLock<HashMap<(i64, i32, String), serde_json::Value>>>,
}

impl AppState {
    pub fn new(db: SqlitePool, config: Config) -> Self {
        crate::secrets::init(&config).expect("Schlüssel für Geheimnisse");
        let allow = Arc::new(crate::netguard::Allow::from_config(&config));
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .redirect(crate::netguard::redirect_policy(allow.clone()))
            .dns_resolver(Arc::new(crate::netguard::GuardedResolver(allow.clone())))
            .user_agent("habits/0.1")
            .build()
            .expect("http client");
        Self { db, config: Arc::new(config), http, user_cache: Default::default(), stats_cache: Default::default(), limiter: Default::default(), allow }
    }
}

/// Beginnt eine Schreibtransaktion und holt die Schreibsperre sofort. Eine normale Transaktion, die
/// erst liest und dann schreibt, scheitert bei gleichzeitigen Zugriffen mit "database is locked".
pub async fn begin_write(db: &SqlitePool) -> sqlx::Result<sqlx::Transaction<'static, sqlx::Sqlite>> {
    db.begin_with("BEGIN IMMEDIATE").await
}
