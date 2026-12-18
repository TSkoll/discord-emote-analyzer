use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, SqlitePool};
use uuid::Uuid;

use crate::auth::AuthUser;
use crate::db::now_ms;
use crate::error::AppError;
use crate::models::{UserProfile, is_snowflake};
use crate::scanner::{self, ScanRecord};
use crate::state::AppState;

use super::guilds::{map_bot_discord_error, upsert_known_guild};

#[derive(Debug, Deserialize, Default)]
pub struct CreateScanRequest {
    #[serde(default)]
    pub date_from: Option<i64>,
    #[serde(default)]
    pub date_to: Option<i64>,
    #[serde(default)]
    pub include_threads: Option<bool>,
    #[serde(default)]
    pub channel_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScanProgress {
    pub channels_total: i64,
    pub channels_done: i64,
    pub channels_skipped: i64,
    pub channels_failed: i64,
    pub channels_remaining: i64,
    pub messages_scanned: i64,
    pub messages_included: i64,
    pub emoji_occurrences: i64,
    pub reaction_adds: i64,
    pub stickers_sent: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScanSummary {
    pub id: String,
    pub guild_id: String,
    pub guild_name: String,
    pub guild_icon: Option<String>,
    pub status: String,
    pub created_at: i64,
    pub started_at: Option<i64>,
    pub finished_at: Option<i64>,
    pub cutoff_at: i64,
    pub date_from: Option<i64>,
    pub date_to: Option<i64>,
    pub include_threads: bool,
    pub channel_ids: Option<Vec<String>>,
    pub created_by: UserProfile,
    pub error: Option<String>,
    pub progress: ScanProgress,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ScanChannelItem {
    pub channel_id: String,
    pub name: String,
    pub kind: String,
    pub parent_id: Option<String>,
    pub parent_name: Option<String>,
    pub is_thread: bool,
    pub status: String,
    pub skip_reason: Option<String>,
    pub messages_scanned: i64,
    pub messages_included: i64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ScanWarningItem {
    pub channel_id: Option<String>,
    pub code: String,
    pub message: String,
    pub created_at: i64,
}

#[derive(Debug, Serialize)]
pub struct ScanDetailResponse {
    pub scan: ScanSummary,
    pub channels: Vec<ScanChannelItem>,
    pub warnings: Vec<ScanWarningItem>,
}

#[derive(Debug, Serialize)]
pub struct ScanListResponse {
    pub scans: Vec<ScanSummary>,
}

pub async fn build_scan_summary(
    pool: &SqlitePool,
    scan: ScanRecord,
) -> Result<ScanSummary, AppError> {
    let creator: Option<(String, String, Option<String>, Option<String>)> =
        sqlx::query_as("SELECT id, username, global_name, avatar FROM users WHERE id = ?")
            .bind(&scan.created_by_user_id)
            .fetch_optional(pool)
            .await?;
    let (id, username, global_name, avatar) = creator.ok_or_else(|| {
        AppError::internal(anyhow::anyhow!(
            "scan creator {} is missing",
            scan.created_by_user_id
        ))
    })?;
    let channel_ids = match scan.channel_ids_json.as_deref() {
        Some(raw) => Some(serde_json::from_str::<Vec<String>>(raw).map_err(AppError::internal)?),
        None => None,
    };
    let remaining =
        (scan.channels_total - scan.channels_done - scan.channels_skipped - scan.channels_failed)
            .max(0);

    Ok(ScanSummary {
        id: scan.id,
        guild_id: scan.guild_id,
        guild_name: scan.guild_name,
        guild_icon: scan.guild_icon,
        status: scan.status,
        created_at: scan.created_at,
        started_at: scan.started_at,
        finished_at: scan.finished_at,
        cutoff_at: scan.cutoff_at,
        date_from: scan.date_from,
        date_to: scan.date_to,
        include_threads: scan.include_threads,
        channel_ids,
        created_by: UserProfile {
            id,
            username,
            global_name,
            avatar,
        },
        error: scan.error,
        progress: ScanProgress {
            channels_total: scan.channels_total,
            channels_done: scan.channels_done,
            channels_skipped: scan.channels_skipped,
            channels_failed: scan.channels_failed,
            channels_remaining: remaining,
            messages_scanned: scan.messages_scanned,
            messages_included: scan.messages_included,
            emoji_occurrences: scan.emoji_occurrences,
            reaction_adds: scan.reaction_adds,
            stickers_sent: scan.stickers_sent,
        },
    })
}

async fn fetch_scan_detail(
    state: &AppState,
    scan_id: &str,
) -> Result<ScanDetailResponse, AppError> {
    let scan = scanner::load_scan(&state.db, scan_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Scan not found.".to_string()))?;
    let summary = build_scan_summary(&state.db, scan).await?;
    let channels = sqlx::query_as::<_, ScanChannelItem>(
        r#"
        SELECT channel_id, name, kind, parent_id, parent_name, is_thread, status, skip_reason,
               messages_scanned, messages_included, error
        FROM scan_channels
        WHERE scan_id = ?
        ORDER BY position, channel_id
        "#,
    )
    .bind(scan_id)
    .fetch_all(&state.db)
    .await?;
    let warnings = sqlx::query_as::<_, ScanWarningItem>(
        "SELECT channel_id, code, message, created_at FROM scan_warnings WHERE scan_id = ? ORDER BY id",
    )
    .bind(scan_id)
    .fetch_all(&state.db)
    .await?;
    Ok(ScanDetailResponse {
        scan: summary,
        channels,
        warnings,
    })
}

async fn create_scan(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Path(guild_id): Path<String>,
    Json(body): Json<CreateScanRequest>,
) -> Result<(StatusCode, Json<ScanDetailResponse>), AppError> {
    auth.require_admin()?;
    auth.require_csrf(&headers, &state)?;

    if !is_snowflake(&guild_id) {
        return Err(AppError::BadRequest("Invalid server ID.".to_string()));
    }
    if let (Some(from), Some(to)) = (body.date_from, body.date_to)
        && from > to
    {
        return Err(AppError::Unprocessable(
            "The start of the date range must be before the end.".to_string(),
        ));
    }
    if let Some(ids) = &body.channel_ids {
        if ids.is_empty() {
            return Err(AppError::Unprocessable(
                "Select at least one channel, or leave the channel list empty to scan all accessible channels."
                    .to_string(),
            ));
        }
        if ids.iter().any(|id| !is_snowflake(id)) {
            return Err(AppError::Unprocessable(
                "One or more selected channel IDs are invalid.".to_string(),
            ));
        }
    }

    let guild = state
        .discord
        .get_guild(&guild_id)
        .await
        .map_err(map_bot_discord_error)?;
    upsert_known_guild(&state, &guild).await?;

    let scan_id = Uuid::new_v4().to_string();
    let Some(token) = state.scans.try_begin(&scan_id) else {
        return Err(AppError::Conflict(
            "Another scan is already running. Wait for it to finish or cancel it first."
                .to_string(),
        ));
    };

    let now = now_ms();
    let include_threads = body.include_threads.unwrap_or(true);
    let channel_ids_json = match &body.channel_ids {
        Some(ids) => match serde_json::to_string(ids) {
            Ok(raw) => Some(raw),
            Err(err) => {
                state.scans.release(&scan_id);
                return Err(AppError::internal(err));
            }
        },
        None => None,
    };

    let insert = sqlx::query(
        r#"
        INSERT INTO scans
            (id, guild_id, guild_name, guild_icon, created_by_user_id, status, cutoff_at,
             date_from, date_to, include_threads, channel_ids_json, created_at)
        VALUES (?, ?, ?, ?, ?, 'queued', ?, ?, ?, ?, ?, ?)
        "#,
    )
    .bind(&scan_id)
    .bind(&guild.id)
    .bind(&guild.name)
    .bind(&guild.icon)
    .bind(&auth.user.id)
    .bind(now)
    .bind(body.date_from)
    .bind(body.date_to)
    .bind(include_threads)
    .bind(&channel_ids_json)
    .bind(now)
    .execute(&state.db)
    .await;

    if let Err(err) = insert {
        state.scans.release(&scan_id);
        return Err(AppError::from(err));
    }

    tokio::spawn(scanner::run_scan(state.clone(), scan_id.clone(), token));

    let detail = fetch_scan_detail(&state, &scan_id).await?;
    Ok((StatusCode::CREATED, Json(detail)))
}

async fn list_scans(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<ScanListResponse>, AppError> {
    auth.require_admin()?;
    let scans =
        sqlx::query_as::<_, ScanRecord>("SELECT * FROM scans ORDER BY created_at DESC, id DESC")
            .fetch_all(&state.db)
            .await?;
    let mut items = Vec::with_capacity(scans.len());
    for scan in scans {
        items.push(build_scan_summary(&state.db, scan).await?);
    }
    Ok(Json(ScanListResponse { scans: items }))
}

async fn get_scan(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(scan_id): Path<String>,
) -> Result<Json<ScanDetailResponse>, AppError> {
    auth.require_admin()?;
    Ok(Json(fetch_scan_detail(&state, &scan_id).await?))
}

async fn cancel_scan(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Path(scan_id): Path<String>,
) -> Result<Json<ScanDetailResponse>, AppError> {
    auth.require_admin()?;
    auth.require_csrf(&headers, &state)?;

    let scan = scanner::load_scan(&state.db, &scan_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Scan not found.".to_string()))?;
    if scan.status != "queued" && scan.status != "running" {
        return Err(AppError::Conflict(
            "This scan is not currently running.".to_string(),
        ));
    }
    if !state.scans.cancel(&scan_id) {
        return Err(AppError::Conflict(
            "This scan is not currently active.".to_string(),
        ));
    }
    Ok(Json(fetch_scan_detail(&state, &scan_id).await?))
}

async fn resume_scan(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Path(scan_id): Path<String>,
) -> Result<Json<ScanDetailResponse>, AppError> {
    auth.require_admin()?;
    auth.require_csrf(&headers, &state)?;

    let scan = scanner::load_scan(&state.db, &scan_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Scan not found.".to_string()))?;
    if scan.status != "interrupted" && scan.status != "cancelled" {
        return Err(AppError::Conflict(
            "Only interrupted or cancelled scans can be resumed.".to_string(),
        ));
    }
    let Some(token) = state.scans.try_begin(&scan_id) else {
        return Err(AppError::Conflict(
            "Another scan is already running. Wait for it to finish or cancel it first."
                .to_string(),
        ));
    };

    let update = sqlx::query(
        "UPDATE scans SET status = 'queued', error = NULL, finished_at = NULL WHERE id = ? AND status IN ('interrupted', 'cancelled')",
    )
    .bind(&scan_id)
    .execute(&state.db)
    .await;
    match update {
        Ok(result) if result.rows_affected() == 1 => {}
        Ok(_) => {
            state.scans.release(&scan_id);
            return Err(AppError::Conflict(
                "This scan can no longer be resumed.".to_string(),
            ));
        }
        Err(err) => {
            state.scans.release(&scan_id);
            return Err(AppError::from(err));
        }
    }

    tokio::spawn(scanner::run_scan(state.clone(), scan_id.clone(), token));
    Ok(Json(fetch_scan_detail(&state, &scan_id).await?))
}

async fn delete_scan(
    State(state): State<AppState>,
    auth: AuthUser,
    headers: HeaderMap,
    Path(scan_id): Path<String>,
) -> Result<StatusCode, AppError> {
    auth.require_admin()?;
    auth.require_csrf(&headers, &state)?;

    let scan = scanner::load_scan(&state.db, &scan_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Scan not found.".to_string()))?;
    if (scan.status == "queued" || scan.status == "running") || state.scans.is_active(&scan_id) {
        return Err(AppError::Conflict(
            "Cancel the active scan before deleting it.".to_string(),
        ));
    }
    sqlx::query("DELETE FROM scans WHERE id = ?")
        .bind(&scan_id)
        .execute(&state.db)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/guilds/{guild_id}/scans", post(create_scan))
        .route("/scans", get(list_scans))
        .route("/scans/{scan_id}", get(get_scan).delete(delete_scan))
        .route("/scans/{scan_id}/cancel", post(cancel_scan))
        .route("/scans/{scan_id}/resume", post(resume_scan))
}
