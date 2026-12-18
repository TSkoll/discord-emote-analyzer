use std::sync::Arc;

use sqlx::SqlitePool;

use crate::auth::oauth::OAuthClient;
use crate::config::AppConfig;
use crate::discord::DiscordApi;
use crate::scanner::manager::ScanManager;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<AppConfig>,
    pub db: SqlitePool,
    pub discord: DiscordApi,
    pub oauth: Option<OAuthClient>,
    pub scans: ScanManager,
    /// Serializes scanner writes so per-message progress/cursor transactions do not contend.
    pub scan_write_lock: Arc<tokio::sync::Mutex<()>>,
}

impl AppState {
    pub fn new(
        config: AppConfig,
        db: SqlitePool,
        discord: DiscordApi,
        oauth: Option<OAuthClient>,
    ) -> Self {
        Self {
            config: Arc::new(config),
            db,
            discord,
            oauth,
            scans: ScanManager::new(),
            scan_write_lock: Arc::new(tokio::sync::Mutex::new(())),
        }
    }
}
