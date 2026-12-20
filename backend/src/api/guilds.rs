use std::collections::HashMap;

use axum::extract::{Path, State};
use axum::routing::get;
use axum::{Json, Router};
use serde::Serialize;
use sqlx::FromRow;

use crate::auth::AuthUser;
use crate::db::now_ms;
use crate::discord::DiscordError;
use crate::discord::models::{
    DiscordChannel, DiscordGuild as DiscordGuildModel, PartialGuild, channel_kind_name,
    is_message_root_channel, is_thread_container,
};
use crate::error::AppError;
use crate::models::is_snowflake;
use crate::state::AppState;

#[derive(Debug, Clone, FromRow)]
struct GuildListRow {
    id: String,
    name: String,
    icon: Option<String>,
    snapshot_count: i64,
    latest_snapshot_id: Option<String>,
    active_scan_id: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct GuildListItem {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
    pub role: &'static str,
    pub snapshot_count: i64,
    pub latest_snapshot_id: Option<String>,
    pub active_scan_id: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct GuildListResponse {
    pub guilds: Vec<GuildListItem>,
}

/// Sync the bot's installed guilds into the local cache. Guilds the bot has left are kept
/// (with `bot_installed = 0`) so existing snapshots remain accessible to server members.
pub async fn sync_bot_guilds(state: &AppState) -> Result<(), DiscordError> {
    let guilds: Vec<PartialGuild> = state.discord.bot_guilds().await?;
    let now = now_ms();
    let mut tx = state.db.begin().await.map_err(|e| {
        DiscordError::Transport(format!("database error while syncing guilds: {e}"))
    })?;
    sqlx::query("UPDATE guilds SET bot_installed = 0")
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            DiscordError::Transport(format!("database error while syncing guilds: {e}"))
        })?;
    for guild in &guilds {
        sqlx::query(
            r#"
            INSERT INTO guilds (id, name, icon, bot_installed, updated_at)
            VALUES (?, ?, ?, 1, ?)
            ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                icon = excluded.icon,
                bot_installed = 1,
                updated_at = excluded.updated_at
            "#,
        )
        .bind(&guild.id)
        .bind(&guild.name)
        .bind(&guild.icon)
        .bind(now)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            DiscordError::Transport(format!("database error while syncing guilds: {e}"))
        })?;
    }
    tx.commit().await.map_err(|e| {
        DiscordError::Transport(format!("database error while syncing guilds: {e}"))
    })?;
    Ok(())
}

pub async fn upsert_known_guild(
    state: &AppState,
    guild: &DiscordGuildModel,
) -> Result<(), AppError> {
    let now = now_ms();
    sqlx::query(
        r#"
        INSERT INTO guilds (id, name, icon, bot_installed, updated_at)
        VALUES (?, ?, ?, 1, ?)
        ON CONFLICT(id) DO UPDATE SET
            name = excluded.name,
            icon = excluded.icon,
            bot_installed = 1,
            updated_at = excluded.updated_at
        "#,
    )
    .bind(&guild.id)
    .bind(&guild.name)
    .bind(&guild.icon)
    .bind(now)
    .execute(&state.db)
    .await?;
    Ok(())
}

pub fn map_bot_discord_error(err: DiscordError) -> AppError {
    match &err {
        DiscordError::NotConfigured(_) => AppError::ServiceUnavailable(
            "The Discord bot token is not configured on the server.".to_string(),
        ),
        DiscordError::Api { status: 401, .. } => AppError::Upstream(
            "Discord rejected the bot token. Check DISCORD_BOT_TOKEN.".to_string(),
        ),
        DiscordError::Api { status: 403, .. } => {
            AppError::Forbidden("The bot cannot access that server.".to_string())
        }
        DiscordError::Api { status: 404, .. } => AppError::NotFound(
            "The bot is not in that server, or the server does not exist.".to_string(),
        ),
        other => AppError::Upstream(format!("Discord request failed: {}", other.summary())),
    }
}

async fn list_guilds(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<GuildListResponse>, AppError> {
    // Best-effort refresh so names/icons and bot installation state stay current.
    if let Err(err) = sync_bot_guilds(&state).await {
        tracing::warn!(error = %err.summary(), "Bot guild sync failed while listing guilds");
    }

    let rows: Vec<GuildListRow> = if auth.is_admin {
        sqlx::query_as::<_, GuildListRow>(
            r#"
            SELECT g.id, g.name, g.icon,
                (SELECT COUNT(*) FROM scans s WHERE s.guild_id = g.id AND s.status = 'completed') AS snapshot_count,
                (SELECT s.id FROM scans s WHERE s.guild_id = g.id AND s.status = 'completed'
                    ORDER BY COALESCE(s.finished_at, s.created_at) DESC, s.created_at DESC LIMIT 1) AS latest_snapshot_id,
                (SELECT s.id FROM scans s WHERE s.guild_id = g.id AND s.status IN ('queued', 'running')
                    ORDER BY s.created_at DESC LIMIT 1) AS active_scan_id
            FROM guilds g
            WHERE g.bot_installed = 1
            ORDER BY g.name COLLATE NOCASE, g.id
            "#,
        )
        .fetch_all(&state.db)
        .await?
    } else {
        sqlx::query_as::<_, GuildListRow>(
            r#"
            SELECT g.id, g.name, g.icon,
                (SELECT COUNT(*) FROM scans s WHERE s.guild_id = g.id AND s.status = 'completed'
                    AND EXISTS (
                        SELECT 1 FROM scan_users su
                        WHERE su.scan_id = s.id AND su.user_id = ?
                    )) AS snapshot_count,
                (SELECT s.id FROM scans s WHERE s.guild_id = g.id AND s.status = 'completed'
                    AND EXISTS (
                        SELECT 1 FROM scan_users su
                        WHERE su.scan_id = s.id AND su.user_id = ?
                    )
                    ORDER BY COALESCE(s.finished_at, s.created_at) DESC, s.created_at DESC, s.id DESC LIMIT 1) AS latest_snapshot_id,
                NULL AS active_scan_id
            FROM guilds g
            JOIN user_guild_memberships m ON m.guild_id = g.id AND m.user_id = ?
            WHERE g.bot_installed = 1
               OR EXISTS (
                   SELECT 1 FROM scans s2 WHERE s2.guild_id = g.id AND s2.status = 'completed'
                     AND EXISTS (
                         SELECT 1 FROM scan_users su2
                         WHERE su2.scan_id = s2.id AND su2.user_id = ?
                     )
               )
            ORDER BY g.name COLLATE NOCASE, g.id
            "#,
        )
        .bind(&auth.user.id)
        .bind(&auth.user.id)
        .bind(&auth.user.id)
        .bind(&auth.user.id)
        .fetch_all(&state.db)
        .await?
    };

    let guilds = rows
        .into_iter()
        .map(|row| GuildListItem {
            id: row.id,
            name: row.name,
            icon: row.icon,
            role: if auth.is_admin { "admin" } else { "viewer" },
            snapshot_count: row.snapshot_count,
            latest_snapshot_id: row.latest_snapshot_id,
            active_scan_id: if auth.is_admin {
                row.active_scan_id
            } else {
                None
            },
        })
        .collect();

    Ok(Json(GuildListResponse { guilds }))
}

#[derive(Debug, Serialize)]
pub struct SetupGuild {
    pub id: String,
    pub name: String,
    pub icon: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct SetupChannel {
    pub id: String,
    pub name: String,
    pub kind: &'static str,
    pub parent_id: Option<String>,
    pub parent_name: Option<String>,
    pub position: i64,
    pub is_thread_container: bool,
}

#[derive(Debug, Serialize)]
pub struct ScanSetupResponse {
    pub guild: SetupGuild,
    pub channels: Vec<SetupChannel>,
    pub emoji_count: Option<i64>,
    pub sticker_count: Option<i64>,
    pub warnings: Vec<String>,
}

fn setup_channel(channel: &DiscordChannel, categories: &HashMap<String, String>) -> SetupChannel {
    let kind = channel_kind_name(channel.kind);
    SetupChannel {
        id: channel.id.clone(),
        name: channel
            .name
            .clone()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| format!("channel-{}", channel.id)),
        kind,
        parent_id: channel.parent_id.clone(),
        parent_name: channel
            .parent_id
            .as_ref()
            .and_then(|id| categories.get(id).cloned()),
        position: channel.position.unwrap_or(0),
        is_thread_container: is_thread_container(channel.kind),
    }
}

async fn scan_setup(
    State(state): State<AppState>,
    auth: AuthUser,
    Path(guild_id): Path<String>,
) -> Result<Json<ScanSetupResponse>, AppError> {
    auth.require_admin()?;
    if !is_snowflake(&guild_id) {
        return Err(AppError::BadRequest("Invalid server ID.".to_string()));
    }

    let guild = state
        .discord
        .get_guild(&guild_id)
        .await
        .map_err(map_bot_discord_error)?;
    let channels = state
        .discord
        .get_guild_channels(&guild_id)
        .await
        .map_err(map_bot_discord_error)?;

    upsert_known_guild(&state, &guild).await?;

    let categories: HashMap<String, String> = channels
        .iter()
        .filter(|c| c.kind == crate::discord::models::CHANNEL_GUILD_CATEGORY)
        .map(|c| {
            (
                c.id.clone(),
                c.name
                    .clone()
                    .filter(|n| !n.trim().is_empty())
                    .unwrap_or_else(|| "Category".to_string()),
            )
        })
        .collect();

    let mut setup_channels: Vec<SetupChannel> = channels
        .iter()
        .filter(|c| is_message_root_channel(c.kind))
        .map(|c| setup_channel(c, &categories))
        .collect();
    setup_channels.sort_by(|a, b| {
        (
            a.parent_name.as_deref().unwrap_or(""),
            a.position,
            a.name.as_str(),
        )
            .cmp(&(
                b.parent_name.as_deref().unwrap_or(""),
                b.position,
                b.name.as_str(),
            ))
    });

    let mut warnings: Vec<String> = Vec::new();
    let emoji_count = match state.discord.get_guild_emojis(&guild_id).await {
        Ok(items) => Some(items.len() as i64),
        Err(err) => {
            warnings.push("Could not load the server emoji inventory right now.".to_string());
            tracing::warn!(error = %err.summary(), "Failed to load emoji inventory for scan setup");
            None
        }
    };
    let sticker_count = match state.discord.get_guild_stickers(&guild_id).await {
        Ok(items) => Some(items.len() as i64),
        Err(err) => {
            warnings.push("Could not load the server sticker inventory right now.".to_string());
            tracing::warn!(error = %err.summary(), "Failed to load sticker inventory for scan setup");
            None
        }
    };

    Ok(Json(ScanSetupResponse {
        guild: SetupGuild {
            id: guild.id,
            name: guild.name,
            icon: guild.icon,
        },
        channels: setup_channels,
        emoji_count,
        sticker_count,
        warnings,
    }))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/guilds", get(list_guilds))
        .route("/guilds/{guild_id}/scan-setup", get(scan_setup))
}
