use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;

use crate::analytics::details::{
    ChannelDetailResponse, InventoryEmojiDetailResponse, MemberDetailResponse, MyStatsResponse,
    channel_detail, inventory_emoji_detail, member_detail, my_stats,
};
use crate::analytics::leaderboards::{
    ChannelListResponse, EmojiDetailResponse, EmojiListResponse, InventoryResponse,
    MemberListResponse, StickerDetailResponse, StickerListResponse, channel_breakdown,
    emoji_detail, emoji_leaderboard, inventory, inventory_sticker_detail, member_leaderboard,
    sticker_detail, sticker_leaderboard,
};
use crate::analytics::summary::{
    SnapshotSummaryResponse, TimeseriesResponse, snapshot_summary, snapshot_timeseries,
};
use crate::analytics::{RawQuery, parse_filter};
use crate::auth::AuthUser;
use crate::error::AppError;
use crate::scanner::{self, ScanRecord};
use crate::state::AppState;

#[derive(Debug, Clone, Serialize)]
pub struct SnapshotListItem {
    pub id: String,
    pub guild_id: String,
    pub guild_name: String,
    pub guild_icon: Option<String>,
    pub completed_at: Option<i64>,
    pub cutoff_at: i64,
    pub date_from: Option<i64>,
    pub date_to: Option<i64>,
    pub messages_included: i64,
    pub message_emoji_occurrences: i64,
    pub reaction_adds: i64,
    pub stickers_sent: i64,
    pub channels_done: i64,
    pub channels_total: i64,
}

#[derive(Debug, Serialize)]
pub struct SnapshotListResponse {
    pub snapshots: Vec<SnapshotListItem>,
}

fn required_param<'a>(value: Option<&'a str>, name: &str) -> Result<&'a str, AppError> {
    value
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::Unprocessable(format!("{name} is required.")))
}

fn snapshot_list_item(scan: ScanRecord) -> SnapshotListItem {
    SnapshotListItem {
        id: scan.id,
        guild_id: scan.guild_id,
        guild_name: scan.guild_name,
        guild_icon: scan.guild_icon,
        completed_at: scan.finished_at,
        cutoff_at: scan.cutoff_at,
        date_from: scan.date_from,
        date_to: scan.date_to,
        messages_included: scan.messages_included,
        message_emoji_occurrences: scan.emoji_occurrences,
        reaction_adds: scan.reaction_adds,
        stickers_sent: scan.stickers_sent,
        channels_done: scan.channels_done,
        channels_total: scan.channels_total,
    }
}

async fn list_snapshots(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<SnapshotListResponse>, AppError> {
    let scans: Vec<ScanRecord> = if auth.is_admin {
        sqlx::query_as::<_, ScanRecord>(
            "SELECT * FROM scans WHERE status = 'completed' ORDER BY COALESCE(finished_at, created_at) DESC, created_at DESC, id DESC",
        )
        .fetch_all(&state.db)
        .await?
    } else {
        sqlx::query_as::<_, ScanRecord>(
            r#"
            SELECT s.* FROM scans s
            JOIN user_guild_memberships m ON m.guild_id = s.guild_id AND m.user_id = ?
            WHERE s.status = 'completed'
              AND EXISTS (
                  SELECT 1 FROM scan_users su
                  WHERE su.scan_id = s.id AND su.user_id = ?
              )
            ORDER BY COALESCE(s.finished_at, s.created_at) DESC, s.created_at DESC, s.id DESC
            "#,
        )
        .bind(&auth.user.id)
        .bind(&auth.user.id)
        .fetch_all(&state.db)
        .await?
    };
    Ok(Json(SnapshotListResponse {
        snapshots: scans.into_iter().map(snapshot_list_item).collect(),
    }))
}

/// Completed snapshots are readable by allowlisted admins, and by viewers who are current
/// members of the snapshot's guild *and* appear in the snapshot's captured users (for example,
/// as an author of an included message or a reaction reactor). Incomplete scans, non-member
/// reads, and snapshots without data related to the viewer are all reported as not found so
/// snapshot IDs and unrelated servers cannot be enumerated.
async fn accessible_completed_snapshot(
    state: &AppState,
    auth: &AuthUser,
    snapshot_id: &str,
) -> Result<ScanRecord, AppError> {
    let scan = scanner::load_scan(&state.db, snapshot_id)
        .await?
        .ok_or_else(|| AppError::NotFound("Snapshot not found.".to_string()))?;
    if scan.status != "completed" {
        return Err(AppError::NotFound("Snapshot not found.".to_string()));
    }
    if auth.is_admin {
        return Ok(scan);
    }
    let is_member: Option<i64> = sqlx::query_scalar(
        "SELECT 1 FROM user_guild_memberships WHERE user_id = ? AND guild_id = ? LIMIT 1",
    )
    .bind(&auth.user.id)
    .bind(&scan.guild_id)
    .fetch_optional(&state.db)
    .await?;
    if is_member.is_none() {
        return Err(AppError::NotFound("Snapshot not found.".to_string()));
    }
    let has_snapshot_data: Option<i64> =
        sqlx::query_scalar("SELECT 1 FROM scan_users WHERE scan_id = ? AND user_id = ? LIMIT 1")
            .bind(&scan.id)
            .bind(&auth.user.id)
            .fetch_optional(&state.db)
            .await?;
    if has_snapshot_data.is_none() {
        return Err(AppError::NotFound("Snapshot not found.".to_string()));
    }
    Ok(scan)
}

async fn summary(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(snapshot_id): Path<String>,
    Query(raw): Query<RawQuery>,
) -> Result<Json<SnapshotSummaryResponse>, AppError> {
    let scan = accessible_completed_snapshot(&state, &auth, &snapshot_id).await?;
    let filter = parse_filter(&scan.id, &raw)?;
    Ok(Json(snapshot_summary(&state.db, &scan, &filter).await?))
}

async fn timeseries(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(snapshot_id): Path<String>,
    Query(raw): Query<RawQuery>,
) -> Result<Json<TimeseriesResponse>, AppError> {
    let scan = accessible_completed_snapshot(&state, &auth, &snapshot_id).await?;
    let filter = parse_filter(&scan.id, &raw)?;
    let granularity = filter.granularity(raw.granularity.as_deref())?;
    Ok(Json(
        snapshot_timeseries(&state.db, &scan, &filter, granularity).await?,
    ))
}

async fn emojis(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(snapshot_id): Path<String>,
    Query(raw): Query<RawQuery>,
) -> Result<Json<EmojiListResponse>, AppError> {
    let scan = accessible_completed_snapshot(&state, &auth, &snapshot_id).await?;
    let filter = parse_filter(&scan.id, &raw)?;
    let usage = filter.emoji_kind(raw.kind.as_deref())?;
    Ok(Json(
        emoji_leaderboard(&state.db, &scan, &filter, usage).await?,
    ))
}

async fn emoji_detail_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(snapshot_id): Path<String>,
    Query(raw): Query<RawQuery>,
) -> Result<Json<EmojiDetailResponse>, AppError> {
    let scan = accessible_completed_snapshot(&state, &auth, &snapshot_id).await?;
    let filter = parse_filter(&scan.id, &raw)?;
    let usage = filter.emoji_kind(raw.kind.as_deref())?;
    let emoji_key = raw
        .emoji_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::Unprocessable("emoji_key is required.".to_string()))?;
    Ok(Json(
        emoji_detail(&state.db, &scan, &filter, emoji_key, usage).await?,
    ))
}

async fn stickers(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(snapshot_id): Path<String>,
    Query(raw): Query<RawQuery>,
) -> Result<Json<StickerListResponse>, AppError> {
    let scan = accessible_completed_snapshot(&state, &auth, &snapshot_id).await?;
    let filter = parse_filter(&scan.id, &raw)?;
    Ok(Json(sticker_leaderboard(&state.db, &scan, &filter).await?))
}

async fn sticker_detail_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(snapshot_id): Path<String>,
    Query(raw): Query<RawQuery>,
) -> Result<Json<StickerDetailResponse>, AppError> {
    let scan = accessible_completed_snapshot(&state, &auth, &snapshot_id).await?;
    let filter = parse_filter(&scan.id, &raw)?;
    let sticker_id = raw
        .sticker_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AppError::Unprocessable("sticker_id is required.".to_string()))?;
    Ok(Json(
        sticker_detail(&state.db, &scan, &filter, sticker_id).await?,
    ))
}

async fn members(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(snapshot_id): Path<String>,
    Query(raw): Query<RawQuery>,
) -> Result<Json<MemberListResponse>, AppError> {
    let scan = accessible_completed_snapshot(&state, &auth, &snapshot_id).await?;
    let filter = parse_filter(&scan.id, &raw)?;
    Ok(Json(member_leaderboard(&state.db, &scan, &filter).await?))
}

async fn channels(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(snapshot_id): Path<String>,
    Query(raw): Query<RawQuery>,
) -> Result<Json<ChannelListResponse>, AppError> {
    let scan = accessible_completed_snapshot(&state, &auth, &snapshot_id).await?;
    let filter = parse_filter(&scan.id, &raw)?;
    Ok(Json(channel_breakdown(&state.db, &scan, &filter).await?))
}

async fn member_detail_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(snapshot_id): Path<String>,
    Query(raw): Query<RawQuery>,
) -> Result<Json<MemberDetailResponse>, AppError> {
    let scan = accessible_completed_snapshot(&state, &auth, &snapshot_id).await?;
    let filter = parse_filter(&scan.id, &raw)?;
    let user_id = required_param(raw.user_id.as_deref(), "user_id")?;
    Ok(Json(
        member_detail(&state.db, &scan, &filter, user_id).await?,
    ))
}

async fn my_stats_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(snapshot_id): Path<String>,
    Query(raw): Query<RawQuery>,
) -> Result<Json<MyStatsResponse>, AppError> {
    let scan = accessible_completed_snapshot(&state, &auth, &snapshot_id).await?;
    let filter = parse_filter(&scan.id, &raw)?;
    Ok(Json(my_stats(&state.db, &scan, &filter, &auth.user).await?))
}

async fn channel_detail_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(snapshot_id): Path<String>,
    Query(raw): Query<RawQuery>,
) -> Result<Json<ChannelDetailResponse>, AppError> {
    let scan = accessible_completed_snapshot(&state, &auth, &snapshot_id).await?;
    let filter = parse_filter(&scan.id, &raw)?;
    let channel_id = required_param(raw.channel_id.as_deref(), "channel_id")?;
    Ok(Json(
        channel_detail(&state.db, &scan, &filter, channel_id).await?,
    ))
}

async fn inventory_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(snapshot_id): Path<String>,
    Query(raw): Query<RawQuery>,
) -> Result<Json<InventoryResponse>, AppError> {
    let scan = accessible_completed_snapshot(&state, &auth, &snapshot_id).await?;
    let filter = parse_filter(&scan.id, &raw)?;
    Ok(Json(inventory(&state.db, &scan, &filter).await?))
}

async fn inventory_emoji_detail_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(snapshot_id): Path<String>,
    Query(raw): Query<RawQuery>,
) -> Result<Json<InventoryEmojiDetailResponse>, AppError> {
    let scan = accessible_completed_snapshot(&state, &auth, &snapshot_id).await?;
    let filter = parse_filter(&scan.id, &raw)?;
    let emoji_key = required_param(raw.emoji_key.as_deref(), "emoji_key")?;
    Ok(Json(
        inventory_emoji_detail(&state.db, &scan, &filter, emoji_key).await?,
    ))
}

async fn inventory_sticker_detail_handler(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(snapshot_id): Path<String>,
    Query(raw): Query<RawQuery>,
) -> Result<Json<StickerDetailResponse>, AppError> {
    let scan = accessible_completed_snapshot(&state, &auth, &snapshot_id).await?;
    let filter = parse_filter(&scan.id, &raw)?;
    let sticker_id = required_param(raw.sticker_id.as_deref(), "sticker_id")?;
    Ok(Json(
        inventory_sticker_detail(&state.db, &scan, &filter, sticker_id).await?,
    ))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/snapshots", get(list_snapshots))
        .route("/snapshots/{snapshot_id}/summary", get(summary))
        .route("/snapshots/{snapshot_id}/me", get(my_stats_handler))
        .route("/snapshots/{snapshot_id}/timeseries", get(timeseries))
        .route("/snapshots/{snapshot_id}/emojis", get(emojis))
        .route(
            "/snapshots/{snapshot_id}/emojis/detail",
            get(emoji_detail_handler),
        )
        .route("/snapshots/{snapshot_id}/stickers", get(stickers))
        .route(
            "/snapshots/{snapshot_id}/stickers/detail",
            get(sticker_detail_handler),
        )
        .route("/snapshots/{snapshot_id}/members", get(members))
        .route(
            "/snapshots/{snapshot_id}/members/detail",
            get(member_detail_handler),
        )
        .route("/snapshots/{snapshot_id}/channels", get(channels))
        .route(
            "/snapshots/{snapshot_id}/channels/detail",
            get(channel_detail_handler),
        )
        .route("/snapshots/{snapshot_id}/inventory", get(inventory_handler))
        .route(
            "/snapshots/{snapshot_id}/inventory/emojis/detail",
            get(inventory_emoji_detail_handler),
        )
        .route(
            "/snapshots/{snapshot_id}/inventory/stickers/detail",
            get(inventory_sticker_detail_handler),
        )
}
