use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use reqwest::{Client, RequestBuilder, StatusCode};
use serde::de::DeserializeOwned;
use tokio::sync::Mutex;

use super::error::DiscordError;
use super::models::{
    ActiveThreadsResponse, ArchivedThreadsResponse, DiscordChannel, DiscordEmoji, DiscordErrorBody,
    DiscordGuild, DiscordMessage, DiscordSticker, DiscordUser, PartialGuild,
};

const USER_AGENT: &str =
    "DiscordEmoteAnalyzer/0.1 (+https://github.com/local/discord-emote-analyzer)";
const MAX_ATTEMPTS: u32 = 8;

#[derive(Debug, Default)]
struct BucketState {
    remaining: Option<u32>,
    reset_at: Option<Instant>,
}

#[derive(Clone, Default)]
struct RateLimiter {
    buckets: Arc<Mutex<HashMap<String, Arc<Mutex<BucketState>>>>>,
    global_reset_at: Arc<Mutex<Option<Instant>>>,
}

impl RateLimiter {
    async fn bucket(&self, key: &str) -> Arc<Mutex<BucketState>> {
        let mut map = self.buckets.lock().await;
        map.entry(key.to_string())
            .or_insert_with(|| Arc::new(Mutex::new(BucketState::default())))
            .clone()
    }

    async fn wait_global(&self) {
        loop {
            let until = *self.global_reset_at.lock().await;
            match until {
                Some(t) if t > Instant::now() => {
                    tokio::time::sleep(t - Instant::now()).await;
                }
                Some(_) => {
                    let mut guard = self.global_reset_at.lock().await;
                    if guard.map(|t| t <= Instant::now()).unwrap_or(false) {
                        *guard = None;
                    }
                    return;
                }
                None => return,
            }
        }
    }

    async fn pause_global(&self, delay: Duration) {
        let until = Instant::now() + delay;
        let mut guard = self.global_reset_at.lock().await;
        if guard.map(|t| t < until).unwrap_or(true) {
            *guard = Some(until);
        }
    }
}

#[derive(Clone)]
enum AuthHeader {
    Bot(String),
    Bearer(String),
}

impl AuthHeader {
    fn value(&self) -> String {
        match self {
            Self::Bot(token) => format!("Bot {token}"),
            Self::Bearer(token) => format!("Bearer {token}"),
        }
    }
}

#[derive(Clone)]
pub struct DiscordApi {
    http: Client,
    base_url: String,
    bot_token: Option<String>,
    limiter: RateLimiter,
}

fn parse_header_u32(resp: &reqwest::Response, name: &str) -> Option<u32> {
    resp.headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u32>().ok())
}

fn parse_header_f64(resp: &reqwest::Response, name: &str) -> Option<f64> {
    resp.headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<f64>().ok())
}

impl DiscordApi {
    pub fn new(
        base_url: impl Into<String>,
        bot_token: Option<String>,
    ) -> Result<Self, DiscordError> {
        let http = Client::builder()
            .user_agent(USER_AGENT)
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(45))
            .build()
            .map_err(|e| DiscordError::Transport(format!("failed to build HTTP client: {e}")))?;
        Ok(Self {
            http,
            base_url: base_url.into().trim_end_matches('/').to_string(),
            bot_token,
            limiter: RateLimiter::default(),
        })
    }

    pub fn http(&self) -> &Client {
        &self.http
    }

    pub fn bot_configured(&self) -> bool {
        self.bot_token.is_some()
    }

    fn require_bot(&self) -> Result<String, DiscordError> {
        self.bot_token.clone().ok_or_else(|| {
            DiscordError::NotConfigured("DISCORD_BOT_TOKEN is not configured".into())
        })
    }

    async fn execute<F>(
        &self,
        bucket_key: &str,
        mut build: F,
    ) -> Result<reqwest::Response, DiscordError>
    where
        F: FnMut() -> RequestBuilder,
    {
        let bucket = self.limiter.bucket(bucket_key).await;
        let mut state = bucket.lock().await;
        let mut attempts: u32 = 0;

        loop {
            self.limiter.wait_global().await;

            if let Some(reset_at) = state.reset_at {
                if state.remaining == Some(0) {
                    let now = Instant::now();
                    if reset_at > now {
                        tokio::time::sleep(reset_at - now).await;
                    }
                }
                state.remaining = None;
                state.reset_at = None;
            }

            let response = build()
                .send()
                .await
                .map_err(|e| DiscordError::Transport(e.to_string()))?;
            let status = response.status();

            if status == StatusCode::TOO_MANY_REQUESTS {
                let body: Option<DiscordErrorBody> = response.json().await.ok();
                let retry_after = body
                    .as_ref()
                    .and_then(|b| b.retry_after)
                    .unwrap_or(1.0)
                    .clamp(0.05, 120.0);
                let is_global = body.as_ref().and_then(|b| b.global).unwrap_or(false);
                let delay = Duration::from_secs_f64(retry_after) + Duration::from_millis(60);
                state.remaining = Some(0);
                state.reset_at = Some(Instant::now() + delay);
                if is_global {
                    self.limiter.pause_global(delay).await;
                }
                attempts += 1;
                if attempts >= MAX_ATTEMPTS {
                    return Err(DiscordError::Api {
                        status: 429,
                        code: None,
                        message: "rate limited repeatedly by Discord".to_string(),
                    });
                }
                continue;
            }

            if status.is_server_error() {
                attempts += 1;
                if attempts >= 4 {
                    return Err(DiscordError::Api {
                        status: status.as_u16(),
                        code: None,
                        message: format!("Discord server error ({})", status.as_u16()),
                    });
                }
                let base = 250u64.saturating_mul(1u64 << (attempts - 1));
                let jitter = rand::random::<u64>() % 150;
                tokio::time::sleep(Duration::from_millis(base + jitter)).await;
                continue;
            }

            // Track the route bucket from Discord's headers. A remaining count of zero
            // makes the next request on this logical bucket wait for the reset window.
            let remaining = parse_header_u32(&response, "x-ratelimit-remaining");
            let reset_after = parse_header_f64(&response, "x-ratelimit-reset-after");
            if remaining == Some(0) && reset_after.is_some() {
                state.remaining = Some(0);
                state.reset_at = Some(
                    Instant::now()
                        + Duration::from_secs_f64(reset_after.unwrap_or(0.0).max(0.0))
                        + Duration::from_millis(15),
                );
            } else {
                state.remaining = remaining;
                state.reset_at = None;
            }

            if status.is_success() {
                return Ok(response);
            }

            let body = response.text().await.unwrap_or_default();
            let parsed: DiscordErrorBody = serde_json::from_str(&body).unwrap_or_default();
            return Err(DiscordError::Api {
                status: status.as_u16(),
                code: parsed.code,
                message: parsed.message.unwrap_or_else(|| {
                    status
                        .canonical_reason()
                        .unwrap_or("Discord request failed")
                        .to_string()
                }),
            });
        }
    }

    async fn get_json<T: DeserializeOwned>(
        &self,
        bucket_key: &str,
        path: &str,
        query: &[(String, String)],
        auth: AuthHeader,
    ) -> Result<T, DiscordError> {
        let url = format!("{}{}", self.base_url, path);
        let auth_value = auth.value();
        let response = self
            .execute(bucket_key, || {
                let mut req = self
                    .http
                    .get(&url)
                    .header(reqwest::header::AUTHORIZATION, &auth_value)
                    .header(reqwest::header::ACCEPT, "application/json");
                if !query.is_empty() {
                    req = req.query(query);
                }
                req
            })
            .await?;

        let bytes = response
            .bytes()
            .await
            .map_err(|e| DiscordError::Transport(e.to_string()))?;
        serde_json::from_slice::<T>(&bytes)
            .map_err(|e| DiscordError::Decode(format!("could not parse Discord JSON: {e}")))
    }

    async fn get_bot_json<T: DeserializeOwned>(
        &self,
        bucket_key: &str,
        path: &str,
        query: &[(String, String)],
    ) -> Result<T, DiscordError> {
        let token = self.require_bot()?;
        self.get_json(bucket_key, path, query, AuthHeader::Bot(token))
            .await
    }

    pub async fn get_bearer_json<T: DeserializeOwned>(
        &self,
        access_token: &str,
        bucket_key: &str,
        path: &str,
        query: &[(String, String)],
    ) -> Result<T, DiscordError> {
        self.get_json(
            bucket_key,
            path,
            query,
            AuthHeader::Bearer(access_token.to_string()),
        )
        .await
    }

    // ---- Bot endpoints ----

    pub async fn bot_current_user(&self) -> Result<DiscordUser, DiscordError> {
        self.get_bot_json("bot:users:@me", "/users/@me", &[]).await
    }

    pub async fn bot_guilds(&self) -> Result<Vec<PartialGuild>, DiscordError> {
        self.get_bot_json("bot:users:@me:guilds", "/users/@me/guilds", &[])
            .await
    }

    pub async fn get_guild(&self, guild_id: &str) -> Result<DiscordGuild, DiscordError> {
        self.get_bot_json(
            &format!("bot:guild:{guild_id}"),
            &format!("/guilds/{guild_id}"),
            &[],
        )
        .await
    }

    pub async fn get_guild_channels(
        &self,
        guild_id: &str,
    ) -> Result<Vec<DiscordChannel>, DiscordError> {
        self.get_bot_json(
            &format!("bot:guild:{guild_id}"),
            &format!("/guilds/{guild_id}/channels"),
            &[],
        )
        .await
    }

    pub async fn get_guild_emojis(
        &self,
        guild_id: &str,
    ) -> Result<Vec<DiscordEmoji>, DiscordError> {
        self.get_bot_json(
            &format!("bot:guild_emojis:{guild_id}"),
            &format!("/guilds/{guild_id}/emojis"),
            &[],
        )
        .await
    }

    pub async fn get_guild_stickers(
        &self,
        guild_id: &str,
    ) -> Result<Vec<DiscordSticker>, DiscordError> {
        self.get_bot_json(
            &format!("bot:guild_stickers:{guild_id}"),
            &format!("/guilds/{guild_id}/stickers"),
            &[],
        )
        .await
    }

    pub async fn get_active_threads(
        &self,
        guild_id: &str,
    ) -> Result<ActiveThreadsResponse, DiscordError> {
        self.get_bot_json(
            &format!("bot:threads:{guild_id}"),
            &format!("/guilds/{guild_id}/threads/active"),
            &[],
        )
        .await
    }

    pub async fn get_archived_public_threads(
        &self,
        channel_id: &str,
        before: Option<&str>,
    ) -> Result<ArchivedThreadsResponse, DiscordError> {
        let mut query = vec![("limit".to_string(), "100".to_string())];
        if let Some(before) = before {
            query.push(("before".to_string(), before.to_string()));
        }
        self.get_bot_json(
            &format!("bot:archived_threads:{channel_id}"),
            &format!("/channels/{channel_id}/threads/archived/public"),
            &query,
        )
        .await
    }

    pub async fn get_channel_messages(
        &self,
        channel_id: &str,
        before: Option<&str>,
        limit: u8,
    ) -> Result<Vec<DiscordMessage>, DiscordError> {
        let mut query = vec![("limit".to_string(), limit.to_string())];
        if let Some(before) = before {
            query.push(("before".to_string(), before.to_string()));
        }
        self.get_bot_json(
            &format!("messages:{channel_id}"),
            &format!("/channels/{channel_id}/messages"),
            &query,
        )
        .await
    }

    /// `emoji_encoded` must already be percent-encoded and in the form `name:id` or the Unicode glyph.
    pub async fn get_reaction_users(
        &self,
        channel_id: &str,
        message_id: &str,
        emoji_encoded: &str,
        reaction_type: u8,
        after: Option<&str>,
        limit: u8,
    ) -> Result<Vec<DiscordUser>, DiscordError> {
        let mut query = vec![
            ("limit".to_string(), limit.to_string()),
            ("type".to_string(), reaction_type.to_string()),
        ];
        if let Some(after) = after {
            query.push(("after".to_string(), after.to_string()));
        }
        self.get_bot_json(
            &format!("reactions:{channel_id}"),
            &format!("/channels/{channel_id}/messages/{message_id}/reactions/{emoji_encoded}"),
            &query,
        )
        .await
    }

    // ---- OAuth user endpoints ----

    pub async fn bearer_current_user(
        &self,
        access_token: &str,
    ) -> Result<DiscordUser, DiscordError> {
        self.get_bearer_json(access_token, "oauth:users:@me", "/users/@me", &[])
            .await
    }

    pub async fn bearer_user_guilds(
        &self,
        access_token: &str,
    ) -> Result<Vec<PartialGuild>, DiscordError> {
        self.get_bearer_json(
            access_token,
            "oauth:users:@me:guilds",
            "/users/@me/guilds",
            &[],
        )
        .await
    }
}
