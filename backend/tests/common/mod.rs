#![allow(dead_code)]

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::extract::{Form, Path, Query, State};
use axum::http::{HeaderMap, Method, Request, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tempfile::TempDir;
use tower::ServiceExt;
use url::Url;

use emote_analyzer::auth::oauth::OAuthClient;
use emote_analyzer::build_app;
use emote_analyzer::config::AppConfig;
use emote_analyzer::db;
use emote_analyzer::discord::DiscordApi;
use emote_analyzer::discord::models::*;
use emote_analyzer::state::AppState;

// ---------------------------------------------------------------------------
// Mock Discord API + OAuth server
// ---------------------------------------------------------------------------

#[derive(Default)]
pub struct MockData {
    pub bot_token: String,
    pub bot_user: Option<DiscordUser>,
    pub oauth_scope: String,
    pub bot_guilds: Vec<PartialGuild>,
    pub oauth_users: HashMap<String, DiscordUser>,
    pub user_guilds: HashMap<String, Vec<PartialGuild>>,
    pub auth_codes: HashMap<String, String>,
    pub access_tokens: HashMap<String, String>,
    pub refresh_tokens: HashMap<String, String>,
    pub revoked_tokens: Vec<String>,
    pub token_counter: u64,
    pub code_counter: u64,
    pub guilds: HashMap<String, DiscordGuild>,
    pub channels: HashMap<String, Vec<DiscordChannel>>,
    pub emojis: HashMap<String, Vec<DiscordEmoji>>,
    pub stickers: HashMap<String, Vec<DiscordSticker>>,
    pub active_threads: HashMap<String, Vec<DiscordChannel>>,
    pub archived_threads: HashMap<String, Vec<DiscordChannel>>,
    pub messages: HashMap<String, Vec<DiscordMessage>>,
    pub reaction_users: HashMap<String, Vec<DiscordUser>>,
}

#[derive(Clone)]
pub struct MockState {
    pub inner: Arc<Mutex<MockData>>,
    pub message_delay_ms: Arc<AtomicU64>,
    pub rate_limit_messages: Arc<AtomicUsize>,
    pub forbidden_channels: Arc<Mutex<HashSet<String>>>,
}

#[derive(Clone)]
pub struct MockHandle {
    pub base_url: String,
    pub state: MockState,
}

fn reaction_map_key(channel_id: &str, message_id: &str, emoji: &str, reaction_type: u8) -> String {
    format!("{channel_id}|{message_id}|{emoji}|{reaction_type}")
}

impl MockHandle {
    pub fn reset_limits(&self) {
        self.state.message_delay_ms.store(0, Ordering::SeqCst);
        self.state.rate_limit_messages.store(0, Ordering::SeqCst);
        self.state.forbidden_channels.lock().unwrap().clear();
    }

    pub fn set_message_delay_ms(&self, ms: u64) {
        self.state.message_delay_ms.store(ms, Ordering::SeqCst);
    }

    pub fn set_rate_limit_messages(&self, times: usize) {
        self.state
            .rate_limit_messages
            .store(times, Ordering::SeqCst);
    }

    pub fn forbid_channel(&self, channel_id: &str) {
        self.state
            .forbidden_channels
            .lock()
            .unwrap()
            .insert(channel_id.to_string());
    }

    pub fn set_oauth_scope(&self, scope: &str) {
        self.state.inner.lock().unwrap().oauth_scope = scope.to_string();
    }

    pub fn add_oauth_user(&self, user: &DiscordUser) {
        let mut data = self.state.inner.lock().unwrap();
        data.oauth_users.insert(user.id.clone(), user.clone());
        data.user_guilds.entry(user.id.clone()).or_default();
    }

    pub fn set_user_guilds(&self, user_id: &str, guild_ids: &[&str]) {
        let mut data = self.state.inner.lock().unwrap();
        let guilds: Vec<PartialGuild> = guild_ids
            .iter()
            .map(|id| {
                data.bot_guilds
                    .iter()
                    .find(|g| g.id == *id)
                    .cloned()
                    .unwrap_or_else(|| PartialGuild {
                        id: id.to_string(),
                        name: format!("Guild {id}"),
                        icon: None,
                    })
            })
            .collect();
        data.user_guilds.insert(user_id.to_string(), guilds);
    }

    pub fn issue_code(&self, user_id: &str) -> String {
        let mut data = self.state.inner.lock().unwrap();
        if !data.oauth_users.contains_key(user_id) {
            data.oauth_users.insert(
                user_id.to_string(),
                DiscordUser {
                    id: user_id.to_string(),
                    username: format!("user-{user_id}"),
                    global_name: None,
                    avatar: None,
                    bot: None,
                },
            );
            data.user_guilds.entry(user_id.to_string()).or_default();
        }
        data.code_counter += 1;
        let code = format!("code-{}-{}", user_id, data.code_counter);
        data.auth_codes.insert(code.clone(), user_id.to_string());
        code
    }

    pub fn add_guild(&self, guild: &DiscordGuild) {
        let mut data = self.state.inner.lock().unwrap();
        data.guilds.insert(guild.id.clone(), guild.clone());
        if !data.bot_guilds.iter().any(|g| g.id == guild.id) {
            data.bot_guilds.push(PartialGuild {
                id: guild.id.clone(),
                name: guild.name.clone(),
                icon: guild.icon.clone(),
            });
        }
        data.channels.entry(guild.id.clone()).or_default();
    }

    pub fn add_channel(&self, guild_id: &str, channel: &DiscordChannel) {
        let mut data = self.state.inner.lock().unwrap();
        data.channels
            .entry(guild_id.to_string())
            .or_default()
            .push(channel.clone());
        if !is_thread(channel.kind) {
            data.messages.entry(channel.id.clone()).or_default();
        }
    }

    pub fn add_active_thread(&self, guild_id: &str, thread: &DiscordChannel) {
        let mut data = self.state.inner.lock().unwrap();
        data.active_threads
            .entry(guild_id.to_string())
            .or_default()
            .push(thread.clone());
        data.messages.entry(thread.id.clone()).or_default();
    }

    pub fn add_archived_thread(&self, parent_id: &str, thread: &DiscordChannel) {
        let mut data = self.state.inner.lock().unwrap();
        data.archived_threads
            .entry(parent_id.to_string())
            .or_default()
            .push(thread.clone());
        data.messages.entry(thread.id.clone()).or_default();
    }

    pub fn set_emojis(&self, guild_id: &str, emojis: Vec<DiscordEmoji>) {
        self.state
            .inner
            .lock()
            .unwrap()
            .emojis
            .insert(guild_id.to_string(), emojis);
    }

    pub fn set_stickers(&self, guild_id: &str, stickers: Vec<DiscordSticker>) {
        self.state
            .inner
            .lock()
            .unwrap()
            .stickers
            .insert(guild_id.to_string(), stickers);
    }

    pub fn add_message(&self, channel_id: &str, message: DiscordMessage) {
        let mut data = self.state.inner.lock().unwrap();
        data.messages
            .entry(channel_id.to_string())
            .or_default()
            .push(message);
    }

    pub fn remove_messages_channel(&self, channel_id: &str) {
        self.state.inner.lock().unwrap().messages.remove(channel_id);
    }

    /// `emoji` is the decoded reaction lookup segment (`name:id` or the Unicode glyph).
    pub fn set_reaction_users(
        &self,
        channel_id: &str,
        message_id: &str,
        emoji: &str,
        reaction_type: u8,
        users: Vec<DiscordUser>,
    ) {
        self.state.inner.lock().unwrap().reaction_users.insert(
            reaction_map_key(channel_id, message_id, emoji, reaction_type),
            users,
        );
    }

    pub fn expire_access_tokens_for(&self, user_id: &str) {
        self.state
            .inner
            .lock()
            .unwrap()
            .access_tokens
            .retain(|_, uid| uid != user_id);
    }
}

fn mock_error(status: StatusCode, code: i64, message: &str) -> Response {
    (status, Json(json!({ "message": message, "code": code }))).into_response()
}

enum MockAuth {
    Bot,
    Bearer(String),
}

fn mock_auth(state: &MockState, headers: &HeaderMap) -> Option<MockAuth> {
    let raw = headers.get("authorization")?.to_str().ok()?;
    let data = state.inner.lock().ok()?;
    if let Some(token) = raw.strip_prefix("Bot ") {
        if token == data.bot_token {
            return Some(MockAuth::Bot);
        }
        return None;
    }
    if let Some(token) = raw.strip_prefix("Bearer ") {
        return Some(MockAuth::Bearer(token.to_string()));
    }
    None
}

fn bearer_user(state: &MockState, token: &str) -> Option<(String, DiscordUser)> {
    let data = state.inner.lock().ok()?;
    let uid = data.access_tokens.get(token)?.clone();
    let user = data.oauth_users.get(&uid)?.clone();
    Some((uid, user))
}

async fn api_me(State(state): State<MockState>, headers: HeaderMap) -> Response {
    match mock_auth(&state, &headers) {
        Some(MockAuth::Bot) => {
            let user = state
                .inner
                .lock()
                .unwrap()
                .bot_user
                .clone()
                .unwrap_or_else(|| DiscordUser {
                    id: "999".into(),
                    username: "bot".into(),
                    global_name: None,
                    avatar: None,
                    bot: Some(true),
                });
            Json(user).into_response()
        }
        Some(MockAuth::Bearer(token)) => match bearer_user(&state, &token) {
            Some((_, user)) => Json(user).into_response(),
            None => mock_error(StatusCode::UNAUTHORIZED, 0, "401: Unauthorized"),
        },
        None => mock_error(StatusCode::UNAUTHORIZED, 0, "401: Unauthorized"),
    }
}

async fn api_me_guilds(State(state): State<MockState>, headers: HeaderMap) -> Response {
    match mock_auth(&state, &headers) {
        Some(MockAuth::Bot) => {
            let guilds = state.inner.lock().unwrap().bot_guilds.clone();
            Json(guilds).into_response()
        }
        Some(MockAuth::Bearer(token)) => match bearer_user(&state, &token) {
            Some((uid, _)) => {
                let guilds = state
                    .inner
                    .lock()
                    .unwrap()
                    .user_guilds
                    .get(&uid)
                    .cloned()
                    .unwrap_or_default();
                Json(guilds).into_response()
            }
            None => mock_error(StatusCode::UNAUTHORIZED, 0, "401: Unauthorized"),
        },
        None => mock_error(StatusCode::UNAUTHORIZED, 0, "401: Unauthorized"),
    }
}

fn require_bot(state: &MockState, headers: &HeaderMap) -> Option<Response> {
    match mock_auth(state, headers) {
        Some(MockAuth::Bot) => None,
        _ => Some(mock_error(StatusCode::UNAUTHORIZED, 0, "401: Unauthorized")),
    }
}

async fn api_get_guild(
    State(state): State<MockState>,
    headers: HeaderMap,
    Path(guild_id): Path<String>,
) -> Response {
    if let Some(resp) = require_bot(&state, &headers) {
        return resp;
    }
    let data = state.inner.lock().unwrap();
    match data.guilds.get(&guild_id) {
        Some(g) => Json(g.clone()).into_response(),
        None => mock_error(StatusCode::NOT_FOUND, 10004, "Unknown Guild"),
    }
}

async fn api_guild_channels(
    State(state): State<MockState>,
    headers: HeaderMap,
    Path(guild_id): Path<String>,
) -> Response {
    if let Some(resp) = require_bot(&state, &headers) {
        return resp;
    }
    let data = state.inner.lock().unwrap();
    if !data.guilds.contains_key(&guild_id) {
        return mock_error(StatusCode::NOT_FOUND, 10004, "Unknown Guild");
    }
    Json(data.channels.get(&guild_id).cloned().unwrap_or_default()).into_response()
}

async fn api_guild_emojis(
    State(state): State<MockState>,
    headers: HeaderMap,
    Path(guild_id): Path<String>,
) -> Response {
    if let Some(resp) = require_bot(&state, &headers) {
        return resp;
    }
    let data = state.inner.lock().unwrap();
    Json(data.emojis.get(&guild_id).cloned().unwrap_or_default()).into_response()
}

async fn api_guild_stickers(
    State(state): State<MockState>,
    headers: HeaderMap,
    Path(guild_id): Path<String>,
) -> Response {
    if let Some(resp) = require_bot(&state, &headers) {
        return resp;
    }
    let data = state.inner.lock().unwrap();
    Json(data.stickers.get(&guild_id).cloned().unwrap_or_default()).into_response()
}

async fn api_active_threads(
    State(state): State<MockState>,
    headers: HeaderMap,
    Path(guild_id): Path<String>,
) -> Response {
    if let Some(resp) = require_bot(&state, &headers) {
        return resp;
    }
    let data = state.inner.lock().unwrap();
    let threads = data
        .active_threads
        .get(&guild_id)
        .cloned()
        .unwrap_or_default();
    Json(json!({ "threads": threads, "members": [] })).into_response()
}

async fn api_archived_threads(
    State(state): State<MockState>,
    headers: HeaderMap,
    Path(channel_id): Path<String>,
) -> Response {
    if let Some(resp) = require_bot(&state, &headers) {
        return resp;
    }
    let data = state.inner.lock().unwrap();
    let threads = data
        .archived_threads
        .get(&channel_id)
        .cloned()
        .unwrap_or_default();
    Json(json!({ "threads": threads, "members": [], "has_more": false })).into_response()
}

#[derive(Debug, serde::Deserialize, Default)]
struct MessagesQuery {
    before: Option<String>,
    limit: Option<usize>,
}

async fn api_channel_messages(
    State(state): State<MockState>,
    headers: HeaderMap,
    Path(channel_id): Path<String>,
    Query(query): Query<MessagesQuery>,
) -> Response {
    if let Some(resp) = require_bot(&state, &headers) {
        return resp;
    }

    // Simulate a one-off 429 so tests can exercise retry handling.
    let remaining = state.rate_limit_messages.load(Ordering::SeqCst);
    if remaining > 0 {
        state
            .rate_limit_messages
            .store(remaining - 1, Ordering::SeqCst);
        let mut resp = (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({ "message": "You are being rate limited.", "retry_after": 0.05, "global": false })),
        )
            .into_response();
        resp.headers_mut()
            .insert("x-ratelimit-remaining", "0".parse().unwrap());
        return resp;
    }

    let delay = state.message_delay_ms.load(Ordering::SeqCst);
    if delay > 0 {
        tokio::time::sleep(Duration::from_millis(delay)).await;
    }

    if state
        .forbidden_channels
        .lock()
        .unwrap()
        .contains(&channel_id)
    {
        return mock_error(StatusCode::FORBIDDEN, 50001, "Missing Access");
    }

    let data = state.inner.lock().unwrap();
    let Some(messages) = data.messages.get(&channel_id) else {
        return mock_error(StatusCode::NOT_FOUND, 10003, "Unknown Channel");
    };

    let before: Option<u64> = query.before.as_deref().and_then(|s| s.parse().ok());
    let limit = query.limit.unwrap_or(50).clamp(1, 100);

    let mut filtered: Vec<DiscordMessage> = messages
        .iter()
        .filter(|m| match before {
            Some(b) => m.id.parse::<u64>().map(|id| id < b).unwrap_or(false),
            None => true,
        })
        .cloned()
        .collect();
    filtered.sort_by(|a, b| {
        b.id.parse::<u64>()
            .unwrap_or(0)
            .cmp(&a.id.parse::<u64>().unwrap_or(0))
    });
    filtered.truncate(limit);
    Json(filtered).into_response()
}

#[derive(Debug, serde::Deserialize, Default)]
struct ReactionQuery {
    #[serde(rename = "type")]
    reaction_type: Option<u8>,
    after: Option<String>,
    limit: Option<usize>,
}

async fn api_reaction_users(
    State(state): State<MockState>,
    headers: HeaderMap,
    Path((channel_id, message_id, emoji)): Path<(String, String, String)>,
    Query(query): Query<ReactionQuery>,
) -> Response {
    if let Some(resp) = require_bot(&state, &headers) {
        return resp;
    }
    let data = state.inner.lock().unwrap();
    let reaction_type = query.reaction_type.unwrap_or(0);
    let key = reaction_map_key(&channel_id, &message_id, &emoji, reaction_type);
    let mut users = data.reaction_users.get(&key).cloned().unwrap_or_default();
    let after = query.after.as_deref().and_then(|s| s.parse::<u64>().ok());
    users.retain(|u| match after {
        Some(a) => u.id.parse::<u64>().map(|id| id > a).unwrap_or(false),
        None => true,
    });
    users.sort_by(|a, b| {
        a.id.parse::<u64>()
            .unwrap_or(0)
            .cmp(&b.id.parse::<u64>().unwrap_or(0))
    });
    users.truncate(query.limit.unwrap_or(25).clamp(1, 100));
    Json(users).into_response()
}

fn issue_tokens(data: &mut MockData, user_id: &str) -> OAuthTokenResponse {
    data.token_counter += 1;
    let n = data.token_counter;
    let access = format!("access-{user_id}-{n}");
    let refresh = format!("refresh-{user_id}-{n}");
    data.access_tokens
        .insert(access.clone(), user_id.to_string());
    data.refresh_tokens
        .insert(refresh.clone(), user_id.to_string());
    OAuthTokenResponse {
        access_token: access,
        token_type: "Bearer".to_string(),
        expires_in: 604_800,
        refresh_token: Some(refresh),
        scope: Some(data.oauth_scope.clone()),
    }
}

async fn oauth_token(
    State(state): State<MockState>,
    Form(form): Form<HashMap<String, String>>,
) -> Response {
    let mut data = state.inner.lock().unwrap();
    match form.get("grant_type").map(String::as_str) {
        Some("authorization_code") => {
            let Some(code) = form.get("code") else {
                return mock_error(StatusCode::BAD_REQUEST, 0, "missing code");
            };
            if form
                .get("code_verifier")
                .map(|s| s.is_empty())
                .unwrap_or(true)
            {
                return mock_error(StatusCode::BAD_REQUEST, 0, "missing code_verifier");
            }
            let Some(user_id) = data.auth_codes.remove(code) else {
                return mock_error(StatusCode::BAD_REQUEST, 0, "Invalid OAuth2 code");
            };
            Json(issue_tokens(&mut data, &user_id)).into_response()
        }
        Some("refresh_token") => {
            let Some(refresh) = form.get("refresh_token") else {
                return mock_error(StatusCode::BAD_REQUEST, 0, "missing refresh_token");
            };
            let Some(user_id) = data.refresh_tokens.remove(refresh) else {
                return mock_error(StatusCode::BAD_REQUEST, 0, "Invalid refresh token");
            };
            Json(issue_tokens(&mut data, &user_id)).into_response()
        }
        _ => mock_error(StatusCode::BAD_REQUEST, 0, "unsupported grant_type"),
    }
}

async fn oauth_revoke(
    State(state): State<MockState>,
    Form(form): Form<HashMap<String, String>>,
) -> Response {
    let mut data = state.inner.lock().unwrap();
    if let Some(token) = form.get("token") {
        data.access_tokens.remove(token);
        data.refresh_tokens.remove(token);
        data.revoked_tokens.push(token.clone());
    }
    Json(json!({})).into_response()
}

pub async fn spawn_mock() -> MockHandle {
    let state = MockState {
        inner: Arc::new(Mutex::new(MockData {
            bot_token: "test-bot-token".to_string(),
            bot_user: Some(DiscordUser {
                id: "900000000000000001".to_string(),
                username: "emote-analyzer".to_string(),
                global_name: Some("Emote Analyzer".to_string()),
                avatar: None,
                bot: Some(true),
            }),
            oauth_scope: "identify guilds".to_string(),
            ..Default::default()
        })),
        message_delay_ms: Arc::new(AtomicU64::new(0)),
        rate_limit_messages: Arc::new(AtomicUsize::new(0)),
        forbidden_channels: Arc::new(Mutex::new(HashSet::new())),
    };

    let router = Router::new()
        .route("/api/v10/users/@me", get(api_me))
        .route("/api/v10/users/@me/guilds", get(api_me_guilds))
        .route("/api/v10/guilds/{guild_id}", get(api_get_guild))
        .route(
            "/api/v10/guilds/{guild_id}/channels",
            get(api_guild_channels),
        )
        .route("/api/v10/guilds/{guild_id}/emojis", get(api_guild_emojis))
        .route(
            "/api/v10/guilds/{guild_id}/stickers",
            get(api_guild_stickers),
        )
        .route(
            "/api/v10/guilds/{guild_id}/threads/active",
            get(api_active_threads),
        )
        .route(
            "/api/v10/channels/{channel_id}/threads/archived/public",
            get(api_archived_threads),
        )
        .route(
            "/api/v10/channels/{channel_id}/messages",
            get(api_channel_messages),
        )
        .route(
            "/api/v10/channels/{channel_id}/messages/{message_id}/reactions/{emoji}",
            get(api_reaction_users),
        )
        .route("/api/oauth2/token", post(oauth_token))
        .route("/api/oauth2/token/revoke", post(oauth_revoke))
        .with_state(state.clone());

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });

    MockHandle {
        base_url: format!("http://{addr}"),
        state,
    }
}

// ---------------------------------------------------------------------------
// Test application environment
// ---------------------------------------------------------------------------

pub struct TestEnvOptions {
    pub admins: Vec<String>,
    pub membership_refresh_secs: i64,
    pub scan_concurrency: usize,
}

impl Default for TestEnvOptions {
    fn default() -> Self {
        Self {
            admins: Vec::new(),
            membership_refresh_secs: 300,
            scan_concurrency: 2,
        }
    }
}

pub struct TestEnv {
    pub app: Router,
    pub state: AppState,
    pub mock: MockHandle,
    pub _tempdir: TempDir,
}

#[derive(Clone, Debug)]
pub struct Session {
    pub cookie: String,
    pub csrf: String,
    pub user_id: String,
}

pub struct TestResponse {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub json: Value,
    pub body: String,
}

impl TestResponse {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|v| v.to_str().ok())
    }
}

impl TestEnv {
    pub async fn request(
        &self,
        method: Method,
        uri: &str,
        body: Option<Value>,
        cookie: Option<&str>,
        csrf: Option<&str>,
        origin: Option<&str>,
    ) -> TestResponse {
        let mut builder = Request::builder().method(method).uri(uri);
        if let Some(cookie) = cookie {
            builder = builder.header("cookie", cookie);
        }
        if let Some(csrf) = csrf {
            builder = builder.header("x-csrf-token", csrf);
        }
        if let Some(origin) = origin {
            builder = builder.header("origin", origin);
        }
        let body = match body {
            Some(value) => {
                builder = builder.header("content-type", "application/json");
                Body::from(value.to_string())
            }
            None => Body::empty(),
        };
        let request = builder.body(body).unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let text = String::from_utf8_lossy(&bytes).to_string();
        let json = serde_json::from_str(&text).unwrap_or(Value::Null);
        TestResponse {
            status,
            headers,
            json,
            body: text,
        }
    }

    pub async fn get_anon(&self, uri: &str) -> TestResponse {
        self.request(Method::GET, uri, None, None, None, None).await
    }

    pub async fn get_with_cookie(&self, uri: &str, cookie: &str) -> TestResponse {
        self.request(Method::GET, uri, None, Some(cookie), None, None)
            .await
    }

    pub async fn get(&self, uri: &str, session: &Session) -> TestResponse {
        self.request(Method::GET, uri, None, Some(&session.cookie), None, None)
            .await
    }

    pub async fn post_admin(&self, uri: &str, body: Value, session: &Session) -> TestResponse {
        self.request(
            Method::POST,
            uri,
            Some(body),
            Some(&session.cookie),
            Some(&session.csrf),
            Some("http://localhost:5173"),
        )
        .await
    }

    pub async fn post_viewer(&self, uri: &str, body: Value, session: &Session) -> TestResponse {
        self.post_admin(uri, body, session).await
    }

    pub async fn delete_admin(&self, uri: &str, session: &Session) -> TestResponse {
        self.request(
            Method::DELETE,
            uri,
            None,
            Some(&session.cookie),
            Some(&session.csrf),
            Some("http://localhost:5173"),
        )
        .await
    }

    /// Start an OAuth login and return `(state, cookie-pair)` for the browser-bound state.
    pub async fn start_oauth(&self) -> (String, String) {
        let login = self.get_anon("/api/auth/login").await;
        assert!(
            login.status.is_redirection(),
            "login should redirect, got {}: {}",
            login.status,
            login.body
        );
        let location = login.header("location").expect("login Location header");
        let url = Url::parse(location).expect("valid authorize URL");
        let params: HashMap<String, String> = url.query_pairs().into_owned().collect();
        assert_eq!(
            params.get("response_type").map(String::as_str),
            Some("code")
        );
        assert_eq!(
            params.get("scope").map(String::as_str),
            Some("identify guilds")
        );
        assert_eq!(
            params.get("code_challenge_method").map(String::as_str),
            Some("S256")
        );
        assert!(params.contains_key("code_challenge"));
        assert_eq!(
            params.get("client_id").map(String::as_str),
            Some("client-id")
        );
        assert_eq!(
            params.get("redirect_uri").map(String::as_str),
            Some("http://localhost:5173/api/auth/callback")
        );
        let state = params.get("state").expect("state param").clone();

        let state_cookie = find_cookie(&login, "eva_oauth_state").expect("OAuth state cookie");
        let set_cookie =
            find_set_cookie_header(&login, "eva_oauth_state").expect("OAuth state Set-Cookie");
        assert!(set_cookie.contains("HttpOnly"));
        assert!(set_cookie.contains("Path=/api/auth/callback"));
        (state, state_cookie)
    }

    /// Complete the authorization-code + PKCE flow against the mock Discord server.
    pub async fn login_user(&self, user_id: &str) -> Session {
        let (state, state_cookie) = self.start_oauth().await;
        let code = self.mock.issue_code(user_id);
        let callback_uri = format!(
            "/api/auth/callback?code={}&state={}&iss=https%3A%2F%2Fdiscord.com",
            code, state
        );
        let callback = self.get_with_cookie(&callback_uri, &state_cookie).await;
        assert!(
            callback.status.is_redirection(),
            "callback should redirect, got {}: {}",
            callback.status,
            callback.body
        );
        let location = callback.header("location").unwrap_or("");
        assert_eq!(
            location, "/",
            "callback should land on the app; body: {}",
            callback.body
        );
        let cookie_pair = find_cookie(&callback, "eva_session").expect("session cookie");
        let set_cookie =
            find_set_cookie_header(&callback, "eva_session").expect("session Set-Cookie");
        assert!(cookie_pair.starts_with("eva_session="));
        assert!(set_cookie.contains("HttpOnly"));
        assert!(set_cookie.contains("SameSite=Lax"));
        let cleared_state = find_set_cookie_header(&callback, "eva_oauth_state")
            .expect("cleared OAuth state cookie");
        assert!(cleared_state.contains("Max-Age=0"));
        assert!(find_cookie(&callback, "eva_oauth_state").is_none());

        let me = self
            .request(
                Method::GET,
                "/api/auth/me",
                None,
                Some(&cookie_pair),
                None,
                None,
            )
            .await;
        assert_eq!(me.status, StatusCode::OK, "me failed: {}", me.body);
        let csrf = me.json["csrf_token"]
            .as_str()
            .expect("csrf token")
            .to_string();
        assert_eq!(me.json["user"]["id"].as_str(), Some(user_id));

        Session {
            cookie: cookie_pair,
            csrf,
            user_id: user_id.to_string(),
        }
    }
}

fn set_cookie_headers(resp: &TestResponse) -> Vec<String> {
    resp.headers
        .get_all("set-cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .map(ToOwned::to_owned)
        .collect()
}

fn find_set_cookie_header(resp: &TestResponse, name: &str) -> Option<String> {
    let prefix = format!("{name}=");
    set_cookie_headers(resp)
        .into_iter()
        .find(|c| c.starts_with(&prefix))
}

fn find_cookie(resp: &TestResponse, name: &str) -> Option<String> {
    let prefix = format!("{name}=");
    set_cookie_headers(resp).into_iter().find_map(|header| {
        let first = header.split(';').next()?.trim().to_string();
        if first.starts_with(&prefix) && first.len() > prefix.len() {
            Some(first)
        } else {
            None
        }
    })
}

pub async fn spawn_env(options: TestEnvOptions) -> TestEnv {
    let mock = spawn_mock().await;
    let tempdir = tempfile::tempdir().unwrap();
    let pool = db::connect_file(&tempdir.path().join("test.sqlite3"))
        .await
        .unwrap();

    let bot_token = mock.state.inner.lock().unwrap().bot_token.clone();
    let config = AppConfig {
        bind_addr: "127.0.0.1:0".to_string(),
        database_url: String::new(),
        frontend_dir: PathBuf::from("does-not-exist"),
        app_base_url: "http://localhost:5173".to_string(),
        discord_redirect_uri: "http://localhost:5173/api/auth/callback".to_string(),
        discord_client_id: Some("client-id".to_string()),
        discord_client_secret: Some("client-secret".to_string()),
        discord_bot_token: Some(bot_token),
        admin_user_ids: options.admins.into_iter().collect(),
        token_encryption_key: Some([42u8; 32]),
        cookie_secure: false,
        session_ttl_secs: 3600,
        membership_refresh_secs: options.membership_refresh_secs,
        scan_concurrency: options.scan_concurrency,
        discord_api_base: format!("{}/api/v10", mock.base_url),
        discord_oauth_authorize_url: format!("{}/oauth2/authorize", mock.base_url),
        discord_oauth_token_url: format!("{}/api/oauth2/token", mock.base_url),
        discord_oauth_revoke_url: format!("{}/api/oauth2/token/revoke", mock.base_url),
    };

    let discord = DiscordApi::new(
        config.discord_api_base.clone(),
        config.discord_bot_token.clone(),
    )
    .unwrap();
    let oauth = OAuthClient::from_config(discord.http().clone(), &config).ok();
    let state = AppState::new(config, pool, discord, oauth);
    let app = build_app(state.clone(), None);
    TestEnv {
        app,
        state,
        mock,
        _tempdir: tempdir,
    }
}

// ---------------------------------------------------------------------------
// Fixture helpers
// ---------------------------------------------------------------------------

pub fn human_user(id: &str, username: &str) -> DiscordUser {
    DiscordUser {
        id: id.to_string(),
        username: username.to_string(),
        global_name: Some(username.to_string()),
        avatar: None,
        bot: None,
    }
}

pub fn bot_user(id: &str, username: &str) -> DiscordUser {
    DiscordUser {
        id: id.to_string(),
        username: username.to_string(),
        global_name: None,
        avatar: None,
        bot: Some(true),
    }
}

pub fn category_channel(id: &str, name: &str, position: i64) -> DiscordChannel {
    DiscordChannel {
        id: id.to_string(),
        kind: CHANNEL_GUILD_CATEGORY,
        name: Some(name.to_string()),
        parent_id: None,
        position: Some(position),
        thread_metadata: None,
    }
}

pub fn guild_channel(
    id: &str,
    kind: i64,
    name: &str,
    parent_id: Option<&str>,
    position: i64,
) -> DiscordChannel {
    DiscordChannel {
        id: id.to_string(),
        kind,
        name: Some(name.to_string()),
        parent_id: parent_id.map(ToOwned::to_owned),
        position: Some(position),
        thread_metadata: None,
    }
}

pub fn thread_channel(
    id: &str,
    kind: i64,
    name: &str,
    parent_id: &str,
    archive_timestamp: &str,
) -> DiscordChannel {
    DiscordChannel {
        id: id.to_string(),
        kind,
        name: Some(name.to_string()),
        parent_id: Some(parent_id.to_string()),
        position: None,
        thread_metadata: Some(ThreadMetadata {
            archived: Some(kind == CHANNEL_PUBLIC_THREAD),
            archive_timestamp: Some(archive_timestamp.to_string()),
        }),
    }
}

pub fn guild_emoji(id: &str, name: &str, animated: bool, available: bool) -> DiscordEmoji {
    DiscordEmoji {
        id: Some(id.to_string()),
        name: Some(name.to_string()),
        animated: Some(animated),
        available: Some(available),
    }
}

pub fn guild_sticker(id: &str, name: &str, format_type: i64) -> DiscordSticker {
    DiscordSticker {
        id: id.to_string(),
        name: name.to_string(),
        format_type: Some(format_type),
        description: None,
        available: Some(true),
        kind: Some(2),
    }
}

pub fn custom_emoji(name: &str, id: &str) -> PartialEmoji {
    PartialEmoji {
        id: Some(id.to_string()),
        name: Some(name.to_string()),
        animated: None,
    }
}

pub fn unicode_emoji(glyph: &str) -> PartialEmoji {
    PartialEmoji {
        id: None,
        name: Some(glyph.to_string()),
        animated: None,
    }
}

pub fn reaction(emoji: PartialEmoji, count: i64, normal: i64, burst: i64) -> MessageReaction {
    MessageReaction {
        count,
        count_details: Some(ReactionCountDetails { burst, normal }),
        emoji,
    }
}

pub fn message(
    id: &str,
    author: DiscordUser,
    content: &str,
    timestamp: &str,
    sticker_items: Vec<StickerItem>,
    reactions: Option<Vec<MessageReaction>>,
) -> DiscordMessage {
    DiscordMessage {
        id: id.to_string(),
        channel_id: None,
        author,
        content: content.to_string(),
        timestamp: timestamp.to_string(),
        sticker_items,
        stickers: Vec::new(),
        reactions,
        webhook_id: None,
    }
}

pub fn sticker_item(id: &str, name: &str, format_type: i64) -> StickerItem {
    StickerItem {
        id: id.to_string(),
        name: name.to_string(),
        format_type: Some(format_type),
    }
}

pub async fn seed_snapshot(
    env: &TestEnv,
    scan_id: &str,
    guild_id: &str,
    guild_name: &str,
    creator_id: &str,
    status: &str,
) {
    let now = emote_analyzer::db::now_ms();
    let db = &env.state.db;
    sqlx::query(
        "INSERT OR IGNORE INTO users (id, username, global_name, avatar, created_at, updated_at) VALUES (?, ?, ?, NULL, ?, ?)",
    )
    .bind(creator_id)
    .bind("admin")
    .bind("Admin")
    .bind(now)
    .bind(now)
    .execute(db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT OR IGNORE INTO guilds (id, name, icon, bot_installed, updated_at) VALUES (?, ?, NULL, 1, ?)",
    )
    .bind(guild_id)
    .bind(guild_name)
    .bind(now)
    .execute(db)
    .await
    .unwrap();
    sqlx::query(
        r#"
        INSERT INTO scans (id, guild_id, guild_name, guild_icon, created_by_user_id, status, cutoff_at,
                           include_threads, created_at, finished_at, channels_total, channels_done)
        VALUES (?, ?, ?, NULL, ?, ?, ?, 1, ?, ?, 1, 1)
        "#,
    )
    .bind(scan_id)
    .bind(guild_id)
    .bind(guild_name)
    .bind(creator_id)
    .bind(status)
    .bind(now)
    .bind(now)
    .bind(if status == "completed" { Some(now) } else { None })
    .execute(db)
    .await
    .unwrap();
    sqlx::query(
        "INSERT OR IGNORE INTO scan_channels (scan_id, channel_id, name, kind, is_thread, position, status) VALUES (?, ?, ?, 'text', 0, 0, 'done')",
    )
    .bind(scan_id)
    .bind(format!("ch-{scan_id}"))
    .bind("general")
    .execute(db)
    .await
    .unwrap();
}

/// Mark a user as having captured data in a seeded snapshot (`scan_users` row), which is
/// what grants a non-admin viewer access to that snapshot when they are a current guild member.
pub async fn seed_snapshot_user(env: &TestEnv, scan_id: &str, user_id: &str, username: &str) {
    sqlx::query(
        "INSERT OR IGNORE INTO scan_users (scan_id, user_id, username, global_name, avatar, is_bot, is_webhook) VALUES (?, ?, ?, ?, NULL, 0, 0)",
    )
    .bind(scan_id)
    .bind(user_id)
    .bind(username)
    .bind(username)
    .execute(&env.state.db)
    .await
    .unwrap();
}
