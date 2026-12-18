use std::{collections::HashMap, sync::Arc};

use sqlx::SqlitePool;
use tokio::sync::RwLock;

use crate::config::Config;

#[derive(Clone)]
pub struct AppState {
    pub db: SqlitePool,
    pub config: Arc<Config>,
    pub http: reqwest::Client,
    /// Fenster-Zähler für die öffentlichen Endpunkte (Start, Anfragen).
    pub public_hits: Arc<std::sync::Mutex<(std::time::Instant, u32)>>,
    pub user_cache: Arc<RwLock<HashMap<String, i64>>>,
}

impl AppState {
    pub fn new(db: SqlitePool, config: Config) -> Self {
        crate::secrets::init(&config).expect("Schlüssel für Geheimnisse");
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .user_agent("habits/0.1")
            .build()
            .expect("http client");
        Self { db, config: Arc::new(config), http, user_cache: Default::default(), public_hits: Arc::new(std::sync::Mutex::new((std::time::Instant::now(), 0))) }
    }
}
