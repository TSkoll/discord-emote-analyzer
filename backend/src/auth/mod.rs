pub mod crypto;
pub mod oauth;

use axum::extract::{FromRequestParts, Query, State};
use axum::http::StatusCode;
use axum::http::header::{self, HeaderMap, HeaderValue, SET_COOKIE};
use axum::http::request::Parts;
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

use crate::db::now_ms;
use crate::discord::models::PartialGuild;
use crate::error::AppError;
use crate::models::UserProfile;
use crate::state::AppState;

use self::crypto::{
    constant_time_eq, decrypt_secret, encrypt_secret, pkce_challenge, random_token, sha256_hex,
};
use self::oauth::token_scopes;

pub const SESSION_COOKIE: &str = "eva_session";
const DISCORD_ISSUER: &str = "https://discord.com";
const OAUTH_STATE_TTL_MS: i64 = 10 * 60 * 1000;

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub user: UserProfile,
    pub session_hash: String,
    pub csrf_token: String,
    pub is_admin: bool,
    pub session_expires_at: i64,
}

impl AuthUser {
    pub fn require_admin(&self) -> Result<(), AppError> {
        if self.is_admin {
            Ok(())
        } else {
            Err(AppError::Forbidden(
                "Admin access is required for this action.".to_string(),
            ))
        }
    }

    /// Validate the per-session CSRF header and, when present, the Origin header.
    pub fn require_csrf(&self, headers: &HeaderMap, state: &AppState) -> Result<(), AppError> {
        let token = headers
            .get("x-csrf-token")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if !constant_time_eq(token.as_bytes(), self.csrf_token.as_bytes()) {
            return Err(AppError::Forbidden(
                "Invalid or missing CSRF token.".to_string(),
            ));
        }
        let expected_origin = state.config.app_origin();
        if let Some(origin) = headers.get(header::ORIGIN) {
            let Ok(origin) = origin.to_str() else {
                return Err(AppError::Forbidden(
                    "Request origin is not allowed.".to_string(),
                ));
            };
            if expected_origin.as_deref() != Some(origin) {
                return Err(AppError::Forbidden(
                    "Request origin is not allowed.".to_string(),
                ));
            }
        } else if let Some(referer) = headers.get(header::REFERER) {
            // Fallback for clients that omit Origin: validate the Referer origin when present.
            let referer_origin = referer
                .to_str()
                .ok()
                .and_then(|raw| url::Url::parse(raw).ok())
                .map(|url| url.origin().ascii_serialization());
            if expected_origin.is_none() || referer_origin.as_deref() != expected_origin.as_deref()
            {
                return Err(AppError::Forbidden(
                    "Request origin is not allowed.".to_string(),
                ));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, FromRow)]
struct SessionRow {
    id_hash: String,
    user_id: String,
    csrf_token: String,
    access_token_enc: String,
    refresh_token_enc: Option<String>,
    token_expires_at: i64,
    expires_at: i64,
    username: String,
    global_name: Option<String>,
    avatar: Option<String>,
}

impl SessionRow {
    fn profile(&self) -> UserProfile {
        UserProfile {
            id: self.user_id.clone(),
            username: self.username.clone(),
            global_name: self.global_name.clone(),
            avatar: self.avatar.clone(),
        }
    }
}

fn parse_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    for value in headers.get_all(header::COOKIE) {
        let Ok(raw) = value.to_str() else { continue };
        for part in raw.split(';') {
            let Some((key, val)) = part.trim().split_once('=') else {
                continue;
            };
            if key.trim() == name {
                let v = val.trim();
                if !v.is_empty() {
                    return Some(v.to_string());
                }
            }
        }
    }
    None
}

fn session_cookie_header(token: &str, max_age_secs: i64, secure: bool) -> String {
    let mut cookie =
        format!("{SESSION_COOKIE}={token}; Path=/; HttpOnly; SameSite=Lax; Max-Age={max_age_secs}");
    if secure {
        cookie.push_str("; Secure");
    }
    cookie
}

fn clear_session_cookie_header(secure: bool) -> String {
    let mut cookie = format!("{SESSION_COOKIE}=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0");
    if secure {
        cookie.push_str("; Secure");
    }
    cookie
}

fn add_set_cookie(resp: &mut Response, cookie: &str) {
    if let Ok(value) = HeaderValue::from_str(cookie) {
        resp.headers_mut().append(SET_COOKIE, value);
    }
}

fn redirect_with_cookie(location: &str, cookie: Option<String>) -> Response {
    let mut response = Redirect::to(location).into_response();
    if let Some(cookie) = cookie {
        add_set_cookie(&mut response, &cookie);
    }
    response
}

async fn delete_session(state: &AppState, session_hash: &str) {
    let _ = sqlx::query("DELETE FROM sessions WHERE id_hash = ?")
        .bind(session_hash)
        .execute(&state.db)
        .await;
}

async fn load_session_by_token(
    state: &AppState,
    raw_token: &str,
) -> Result<Option<SessionRow>, AppError> {
    let hash = sha256_hex(raw_token);
    let row = sqlx::query_as::<_, SessionRow>(
        r#"
        SELECT s.id_hash, s.user_id, s.csrf_token, s.access_token_enc, s.refresh_token_enc,
               s.token_expires_at, s.expires_at, u.username, u.global_name, u.avatar
        FROM sessions s
        JOIN users u ON u.id = s.user_id
        WHERE s.id_hash = ?
        "#,
    )
    .bind(&hash)
    .fetch_optional(&state.db)
    .await?;
    Ok(row)
}

/// Exchange the stored refresh token for a fresh access token and persist the rotated pair.
async fn refresh_session_tokens(
    state: &AppState,
    session: &SessionRow,
) -> Result<String, AppError> {
    let oauth = state.oauth.as_ref().ok_or_else(|| {
        AppError::ServiceUnavailable("Discord OAuth is not configured on the server.".to_string())
    })?;
    let key = state.config.token_encryption_key.as_ref().ok_or_else(|| {
        AppError::ServiceUnavailable("OAuth token encryption is not configured.".to_string())
    })?;
    let refresh_enc = session.refresh_token_enc.as_deref().ok_or_else(|| {
        AppError::Unauthorized("Discord session expired. Please sign in again.".to_string())
    })?;
    let refresh_token = decrypt_secret(key, refresh_enc).map_err(AppError::internal)?;

    let token = match oauth.refresh_token(&refresh_token).await {
        Ok(token) => token,
        Err(err) => {
            if matches!(err.status(), Some(400) | Some(401)) {
                delete_session(state, &session.id_hash).await;
                return Err(AppError::Unauthorized(
                    "Discord session expired. Please sign in again.".to_string(),
                ));
            }
            tracing::warn!(error = %err.summary(), "Discord OAuth refresh failed");
            return Err(AppError::Upstream(
                "Could not verify your Discord session with Discord right now.".to_string(),
            ));
        }
    };

    let access_enc = encrypt_secret(key, &token.access_token).map_err(AppError::internal)?;
    let next_refresh_enc = match token.refresh_token.as_deref() {
        Some(rt) => encrypt_secret(key, rt).map_err(AppError::internal)?,
        None => refresh_enc.to_string(),
    };
    let token_expires_at = now_ms() + token.expires_in.max(60) * 1000;

    sqlx::query(
        "UPDATE sessions SET access_token_enc = ?, refresh_token_enc = ?, token_expires_at = ? WHERE id_hash = ?",
    )
    .bind(&access_enc)
    .bind(&next_refresh_enc)
    .bind(token_expires_at)
    .bind(&session.id_hash)
    .execute(&state.db)
    .await?;

    Ok(token.access_token)
}

async fn fetch_user_guilds(
    state: &AppState,
    session: &SessionRow,
) -> Result<Vec<PartialGuild>, AppError> {
    let key = state.config.token_encryption_key.as_ref().ok_or_else(|| {
        AppError::ServiceUnavailable("OAuth token encryption is not configured.".to_string())
    })?;

    let now = now_ms();
    let mut access_token = if session.token_expires_at <= now + 30_000 {
        refresh_session_tokens(state, session).await?
    } else {
        decrypt_secret(key, &session.access_token_enc).map_err(AppError::internal)?
    };

    let first = state.discord.bearer_user_guilds(&access_token).await;
    let guilds = match first {
        Ok(guilds) => guilds,
        Err(err) if err.is_unauthorized() => {
            access_token = refresh_session_tokens(state, session).await?;
            match state.discord.bearer_user_guilds(&access_token).await {
                Ok(guilds) => guilds,
                Err(err) if err.is_unauthorized() => {
                    delete_session(state, &session.id_hash).await;
                    return Err(AppError::Unauthorized(
                        "Discord session expired. Please sign in again.".to_string(),
                    ));
                }
                Err(err) => {
                    tracing::warn!(error = %err.summary(), "Failed to refresh Discord guild memberships");
                    return Err(AppError::Upstream(
                        "Could not verify your Discord server membership right now.".to_string(),
                    ));
                }
            }
        }
        Err(err) => {
            tracing::warn!(error = %err.summary(), "Failed to fetch Discord guild memberships");
            return Err(AppError::Upstream(
                "Could not verify your Discord server membership right now.".to_string(),
            ));
        }
    };

    Ok(guilds)
}

async fn store_memberships(
    state: &AppState,
    user_id: &str,
    guilds: &[PartialGuild],
) -> Result<(), AppError> {
    let now = now_ms();
    let mut tx = state.db.begin().await?;
    sqlx::query("DELETE FROM user_guild_memberships WHERE user_id = ?")
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    for guild in guilds {
        sqlx::query(
            "INSERT INTO user_guild_memberships (user_id, guild_id, refreshed_at) VALUES (?, ?, ?)",
        )
        .bind(user_id)
        .bind(&guild.id)
        .bind(now)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query(
        "INSERT INTO membership_syncs (user_id, refreshed_at) VALUES (?, ?) ON CONFLICT(user_id) DO UPDATE SET refreshed_at = excluded.refreshed_at",
    )
    .bind(user_id)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

async fn ensure_memberships_fresh(state: &AppState, session: &SessionRow) -> Result<(), AppError> {
    let ttl_ms = state.config.membership_refresh_secs.saturating_mul(1000);
    let refreshed_at: Option<i64> =
        sqlx::query_scalar("SELECT refreshed_at FROM membership_syncs WHERE user_id = ?")
            .bind(&session.user_id)
            .fetch_optional(&state.db)
            .await?;

    if let Some(refreshed_at) = refreshed_at
        && now_ms() - refreshed_at < ttl_ms
    {
        return Ok(());
    }

    let guilds = fetch_user_guilds(state, session).await?;
    store_memberships(state, &session.user_id, &guilds).await?;
    Ok(())
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let raw_token = parse_cookie(&parts.headers, SESSION_COOKIE).ok_or_else(|| {
            AppError::Unauthorized("Sign in with Discord to continue.".to_string())
        })?;
        let session = load_session_by_token(state, &raw_token)
            .await?
            .ok_or_else(|| {
                AppError::Unauthorized(
                    "Your session is no longer valid. Please sign in again.".to_string(),
                )
            })?;

        let now = now_ms();
        if session.expires_at <= now {
            delete_session(state, &session.id_hash).await;
            return Err(AppError::Unauthorized(
                "Your session has expired. Please sign in again.".to_string(),
            ));
        }

        let is_admin = state.config.admin_user_ids.contains(&session.user_id);
        if !is_admin {
            ensure_memberships_fresh(state, &session).await?;
        }

        // Best-effort touch for auditing; never fail a request if this update fails.
        let _ = sqlx::query("UPDATE sessions SET last_seen_at = ? WHERE id_hash = ?")
            .bind(now)
            .bind(&session.id_hash)
            .execute(&state.db)
            .await;

        Ok(Self {
            user: session.profile(),
            session_hash: session.id_hash,
            csrf_token: session.csrf_token,
            is_admin,
            session_expires_at: session.expires_at,
        })
    }
}

#[derive(Debug, Serialize)]
pub struct MeResponse {
    pub user: UserProfile,
    pub is_admin: bool,
    pub csrf_token: String,
    pub session_expires_at: i64,
}

async fn me(auth: AuthUser) -> Json<MeResponse> {
    Json(MeResponse {
        user: auth.user,
        is_admin: auth.is_admin,
        csrf_token: auth.csrf_token,
        session_expires_at: auth.session_expires_at,
    })
}

#[derive(Debug, Deserialize, Default)]
struct CallbackParams {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
    iss: Option<String>,
}

pub const OAUTH_STATE_COOKIE: &str = "eva_oauth_state";

fn redirect_error(code: &str) -> Response {
    Redirect::to(&error_location(code)).into_response()
}

fn error_location(code: &str) -> String {
    format!("/login?error={code}")
}

fn oauth_state_cookie_header(value: &str, max_age_secs: i64, secure: bool) -> String {
    let mut cookie = format!(
        "{OAUTH_STATE_COOKIE}={value}; Path=/api/auth/callback; HttpOnly; SameSite=Lax; Max-Age={max_age_secs}"
    );
    if secure {
        cookie.push_str("; Secure");
    }
    cookie
}

type CallbackOutcome = (String, Option<String>);

fn callback_error(code: &str) -> CallbackOutcome {
    (error_location(code), None)
}

async fn login(State(state): State<AppState>) -> Response {
    if state.config.oauth_config_error().is_some() {
        tracing::warn!("OAuth login requested but server OAuth configuration is incomplete");
        return redirect_error("server_config");
    }
    let Some(oauth) = state.oauth.as_ref() else {
        return redirect_error("server_config");
    };
    let Some(key) = state.config.token_encryption_key.as_ref() else {
        return redirect_error("server_config");
    };

    let now = now_ms();
    let _ = sqlx::query("DELETE FROM oauth_states WHERE expires_at <= ?")
        .bind(now)
        .execute(&state.db)
        .await;

    let state_token = random_token(32);
    let code_verifier = random_token(48);
    let challenge = pkce_challenge(&code_verifier);
    let verifier_enc = match encrypt_secret(key, &code_verifier) {
        Ok(v) => v,
        Err(err) => {
            tracing::error!(error = ?err, "failed to encrypt PKCE verifier");
            return redirect_error("server_config");
        }
    };
    let state_hash = sha256_hex(&state_token);

    if let Err(err) = sqlx::query(
        "INSERT INTO oauth_states (state_hash, code_verifier_enc, created_at, expires_at) VALUES (?, ?, ?, ?)",
    )
    .bind(&state_hash)
    .bind(&verifier_enc)
    .bind(now)
    .bind(now + OAUTH_STATE_TTL_MS)
    .execute(&state.db)
    .await
    {
        tracing::error!(error = ?err, "failed to persist OAuth state");
        return redirect_error("server_config");
    }

    match oauth.authorization_url(&state_token, &challenge) {
        Ok(url) => {
            // Bind the single-use state to this browser with a short-lived cookie. The
            // callback only accepts a state value that matches both the DB row and cookie.
            let cookie = oauth_state_cookie_header(
                &state_token,
                OAUTH_STATE_TTL_MS / 1000,
                state.config.cookie_secure,
            );
            redirect_with_cookie(&url, Some(cookie))
        }
        Err(err) => {
            tracing::error!(error = %err.summary(), "failed to build Discord authorization URL");
            redirect_error("server_config")
        }
    }
}

async fn callback(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(params): Query<CallbackParams>,
) -> Response {
    let (location, session_cookie) = handle_callback(&state, &headers, params).await;
    let mut response = Redirect::to(&location).into_response();
    if let Some(cookie) = session_cookie {
        add_set_cookie(&mut response, &cookie);
    }
    // The short-lived OAuth state cookie is consumed (or stale) after every callback hit.
    add_set_cookie(
        &mut response,
        &oauth_state_cookie_header("", 0, state.config.cookie_secure),
    );
    response
}

async fn handle_callback(
    state: &AppState,
    headers: &HeaderMap,
    params: CallbackParams,
) -> CallbackOutcome {
    if params.error.is_some() {
        return callback_error("access_denied");
    }
    if state.config.oauth_config_error().is_some() {
        return callback_error("server_config");
    }
    let (Some(oauth), Some(key)) = (
        state.oauth.as_ref(),
        state.config.token_encryption_key.as_ref(),
    ) else {
        return callback_error("server_config");
    };
    let (Some(code), Some(state_token)) = (params.code.as_deref(), params.state.as_deref()) else {
        return callback_error("oauth_failed");
    };

    // Require the state to match the browser-bound cookie before doing anything else.
    let Some(cookie_state) = parse_cookie(headers, OAUTH_STATE_COOKIE) else {
        return callback_error("invalid_state");
    };
    if !constant_time_eq(cookie_state.as_bytes(), state_token.as_bytes()) {
        return callback_error("invalid_state");
    }

    let Some(iss) = params.iss.as_deref() else {
        return callback_error("oauth_failed");
    };
    if iss.trim_end_matches('/') != DISCORD_ISSUER {
        return callback_error("oauth_failed");
    }

    let state_hash = sha256_hex(state_token);
    let now = now_ms();
    // Single-use state: consume it atomically regardless of the result.
    let stored: Result<Option<(String, i64)>, _> = sqlx::query_as(
        "DELETE FROM oauth_states WHERE state_hash = ? RETURNING code_verifier_enc, expires_at",
    )
    .bind(&state_hash)
    .fetch_optional(&state.db)
    .await;

    let (verifier_enc, expires_at) = match stored {
        Ok(Some(row)) => row,
        Ok(None) => return callback_error("invalid_state"),
        Err(err) => {
            tracing::error!(error = ?err, "failed to consume OAuth state");
            return callback_error("server_config");
        }
    };
    if expires_at <= now {
        return callback_error("invalid_state");
    }
    let code_verifier = match decrypt_secret(key, &verifier_enc) {
        Ok(v) => v,
        Err(_) => return callback_error("server_config"),
    };

    let token = match oauth.exchange_code(code, &code_verifier).await {
        Ok(token) => token,
        Err(err) => {
            tracing::warn!(error = %err.summary(), "Discord OAuth code exchange failed");
            return callback_error("oauth_failed");
        }
    };
    let scopes = token_scopes(&token);
    if !scopes.contains(&"identify") || !scopes.contains(&"guilds") {
        let _ = oauth.revoke_token(&token.access_token).await;
        return callback_error("missing_scope");
    }

    let user = match state.discord.bearer_current_user(&token.access_token).await {
        Ok(user) => user,
        Err(err) => {
            tracing::warn!(error = %err.summary(), "Failed to fetch Discord user during login");
            let _ = oauth.revoke_token(&token.access_token).await;
            return callback_error("oauth_failed");
        }
    };
    let guilds = match state.discord.bearer_user_guilds(&token.access_token).await {
        Ok(guilds) => guilds,
        Err(err) => {
            tracing::warn!(error = %err.summary(), "Failed to fetch Discord guilds during login");
            let _ = oauth.revoke_token(&token.access_token).await;
            return callback_error("oauth_failed");
        }
    };

    let profile = UserProfile::from(user);
    if let Err(err) = upsert_user_and_memberships(state, &profile, &guilds).await {
        tracing::error!(error = ?err, "Failed to persist user during login");
        return callback_error("server_config");
    }

    let access_enc = match encrypt_secret(key, &token.access_token) {
        Ok(v) => v,
        Err(err) => {
            tracing::error!(error = ?err, "Failed to encrypt Discord access token");
            return callback_error("server_config");
        }
    };
    let refresh_enc = match token.refresh_token.as_deref() {
        Some(rt) => match encrypt_secret(key, rt) {
            Ok(v) => Some(v),
            Err(err) => {
                tracing::error!(error = ?err, "Failed to encrypt Discord refresh token");
                return callback_error("server_config");
            }
        },
        None => None,
    };

    let session_token = random_token(32);
    let session_hash = sha256_hex(&session_token);
    let csrf_token = random_token(24);
    let ttl = state.config.session_ttl_secs;
    let expires_at = now_ms() + ttl * 1000;
    let token_expires_at = now_ms() + token.expires_in.max(60) * 1000;

    let insert = sqlx::query(
        r#"
        INSERT INTO sessions (id_hash, user_id, csrf_token, access_token_enc, refresh_token_enc,
                              token_expires_at, created_at, last_seen_at, expires_at)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&session_hash)
    .bind(&profile.id)
    .bind(&csrf_token)
    .bind(&access_enc)
    .bind(&refresh_enc)
    .bind(token_expires_at)
    .bind(now_ms())
    .bind(now_ms())
    .bind(expires_at)
    .execute(&state.db)
    .await;
    if let Err(err) = insert {
        tracing::error!(error = ?err, "Failed to create session");
        return callback_error("server_config");
    }

    let _ = sqlx::query("DELETE FROM sessions WHERE expires_at <= ?")
        .bind(now_ms())
        .execute(&state.db)
        .await;

    // Best-effort sync so guild lists work immediately after login.
    if let Err(err) = crate::api::guilds::sync_bot_guilds(state).await {
        tracing::warn!(error = %err.summary(), "Bot guild sync after login failed");
    }

    let cookie = session_cookie_header(&session_token, ttl, state.config.cookie_secure);
    ("/".to_string(), Some(cookie))
}

async fn upsert_user_and_memberships(
    state: &AppState,
    profile: &UserProfile,
    guilds: &[PartialGuild],
) -> Result<(), AppError> {
    let now = now_ms();
    let mut tx = state.db.begin().await?;
    sqlx::query(
        r#"
        INSERT INTO users (id, username, global_name, avatar, created_at, updated_at)
        VALUES (?, ?, ?, ?, ?, ?)
        ON CONFLICT(id) DO UPDATE SET
            username = excluded.username,
            global_name = excluded.global_name,
            avatar = excluded.avatar,
            updated_at = excluded.updated_at
        "#,
    )
    .bind(&profile.id)
    .bind(&profile.username)
    .bind(&profile.global_name)
    .bind(&profile.avatar)
    .bind(now)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    store_memberships(state, &profile.id, guilds).await
}

async fn logout(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    auth.require_csrf(&headers, &state)?;

    // Revoke the Discord token server-side before removing the local session.
    if let (Some(oauth), Some(key)) = (
        state.oauth.as_ref(),
        state.config.token_encryption_key.as_ref(),
    ) {
        let row: Option<(String, Option<String>)> = sqlx::query_as(
            "SELECT access_token_enc, refresh_token_enc FROM sessions WHERE id_hash = ?",
        )
        .bind(&auth.session_hash)
        .fetch_optional(&state.db)
        .await?;
        if let Some((access_enc, _)) = row
            && let Ok(access_token) = decrypt_secret(key, &access_enc)
            && let Err(err) = oauth.revoke_token(&access_token).await
        {
            tracing::warn!(error = %err.summary(), "Discord token revocation failed during logout");
        }
    }

    delete_session(&state, &auth.session_hash).await;

    let mut response = (StatusCode::OK, Json(serde_json::json!({ "ok": true }))).into_response();
    add_set_cookie(
        &mut response,
        &clear_session_cookie_header(state.config.cookie_secure),
    );
    Ok(response)
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/auth/login", get(login))
        .route("/auth/callback", get(callback))
        .route("/auth/logout", post(logout))
        .route("/auth/me", get(me))
}
