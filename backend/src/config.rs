use std::collections::HashSet;
use std::path::PathBuf;

use base64::Engine;

#[derive(Clone, Debug)]
pub struct AppConfig {
    pub bind_addr: String,
    pub database_url: String,
    pub frontend_dir: PathBuf,
    pub app_base_url: String,
    pub discord_redirect_uri: String,
    pub discord_client_id: Option<String>,
    pub discord_client_secret: Option<String>,
    pub discord_bot_token: Option<String>,
    pub admin_user_ids: HashSet<String>,
    pub token_encryption_key: Option<[u8; 32]>,
    pub cookie_secure: bool,
    pub session_ttl_secs: i64,
    pub membership_refresh_secs: i64,
    pub scan_concurrency: usize,
    pub discord_api_base: String,
    pub discord_oauth_authorize_url: String,
    pub discord_oauth_token_url: String,
    pub discord_oauth_revoke_url: String,
}

fn env_opt(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn parse_encryption_key(raw: &str) -> Result<[u8; 32], String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(raw.trim())
        .map_err(|_| "TOKEN_ENCRYPTION_KEY is not valid base64".to_string())?;
    bytes
        .try_into()
        .map_err(|_| "TOKEN_ENCRYPTION_KEY must decode to exactly 32 bytes".to_string())
}

impl AppConfig {
    pub fn from_env() -> Result<Self, String> {
        let _ = dotenvy::dotenv();

        let app_base_url = env_opt("APP_BASE_URL")
            .unwrap_or_else(|| "http://localhost:5173".to_string())
            .trim_end_matches('/')
            .to_string();

        let discord_redirect_uri = env_opt("DISCORD_REDIRECT_URI")
            .unwrap_or_else(|| format!("{app_base_url}/api/auth/callback"));

        let cookie_secure = match env_opt("COOKIE_SECURE") {
            Some(v) => matches!(v.to_ascii_lowercase().as_str(), "1" | "true" | "yes"),
            None => app_base_url.starts_with("https://"),
        };

        let token_encryption_key = match env_opt("TOKEN_ENCRYPTION_KEY") {
            Some(raw) => Some(parse_encryption_key(&raw)?),
            None => None,
        };

        let admin_user_ids: HashSet<String> = env_opt("ADMIN_USER_IDS")
            .map(|raw| {
                raw.split(|c: char| c == ',' || c.is_whitespace())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(ToOwned::to_owned)
                    .collect()
            })
            .unwrap_or_default();

        let session_ttl_secs = env_opt("SESSION_TTL_SECS")
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|v| *v >= 300)
            .unwrap_or(7 * 24 * 60 * 60);

        let membership_refresh_secs = env_opt("MEMBERSHIP_REFRESH_SECS")
            .and_then(|v| v.parse::<i64>().ok())
            .filter(|v| *v >= 0)
            .unwrap_or(300);

        let scan_concurrency = env_opt("SCAN_CONCURRENCY")
            .and_then(|v| v.parse::<usize>().ok())
            .map(|v| v.clamp(1, 8))
            .unwrap_or(2);

        Ok(Self {
            bind_addr: env_opt("BIND_ADDR").unwrap_or_else(|| "127.0.0.1:3000".to_string()),
            database_url: env_opt("DATABASE_URL")
                .unwrap_or_else(|| "sqlite://data/analyzer.sqlite3".to_string()),
            frontend_dir: PathBuf::from(
                env_opt("FRONTEND_DIR").unwrap_or_else(|| "frontend/dist".to_string()),
            ),
            app_base_url,
            discord_redirect_uri,
            discord_client_id: env_opt("DISCORD_CLIENT_ID"),
            discord_client_secret: env_opt("DISCORD_CLIENT_SECRET"),
            discord_bot_token: env_opt("DISCORD_BOT_TOKEN"),
            admin_user_ids,
            token_encryption_key,
            cookie_secure,
            session_ttl_secs,
            membership_refresh_secs,
            scan_concurrency,
            discord_api_base: env_opt("DISCORD_API_BASE")
                .unwrap_or_else(|| "https://discord.com/api/v10".to_string())
                .trim_end_matches('/')
                .to_string(),
            discord_oauth_authorize_url: env_opt("DISCORD_OAUTH_AUTHORIZE_URL")
                .unwrap_or_else(|| "https://discord.com/oauth2/authorize".to_string()),
            discord_oauth_token_url: env_opt("DISCORD_OAUTH_TOKEN_URL")
                .unwrap_or_else(|| "https://discord.com/api/oauth2/token".to_string()),
            discord_oauth_revoke_url: env_opt("DISCORD_OAUTH_REVOKE_URL")
                .unwrap_or_else(|| "https://discord.com/api/oauth2/token/revoke".to_string()),
        })
    }

    /// Returns a human-readable configuration problem when OAuth login cannot be used.
    pub fn oauth_config_error(&self) -> Option<String> {
        if self.discord_client_id.is_none() {
            return Some("DISCORD_CLIENT_ID is not configured".to_string());
        }
        if self.discord_client_secret.is_none() {
            return Some("DISCORD_CLIENT_SECRET is not configured".to_string());
        }
        if self.token_encryption_key.is_none() {
            return Some("TOKEN_ENCRYPTION_KEY is not configured".to_string());
        }
        if self.discord_redirect_uri.trim().is_empty() {
            return Some("DISCORD_REDIRECT_URI is not configured".to_string());
        }
        None
    }

    pub fn bot_configured(&self) -> bool {
        self.discord_bot_token.is_some()
    }

    /// `scheme://host[:port]` for the public app origin, used for Origin checks.
    pub fn app_origin(&self) -> Option<String> {
        url::Url::parse(&self.app_base_url)
            .ok()
            .map(|u| u.origin().ascii_serialization())
    }
}
