pub mod details;
pub mod leaderboards;
pub mod summary;

use std::collections::HashMap;

use serde::Deserialize;
use sqlx::{FromRow, QueryBuilder, Sqlite, SqlitePool};

use crate::error::AppError;
use crate::models::is_snowflake;

pub const DAY_MS: i64 = 86_400_000;

#[derive(Debug, Clone, Deserialize, Default)]
pub struct RawQuery {
    #[serde(default)]
    pub from: Option<i64>,
    #[serde(default)]
    pub to: Option<i64>,
    #[serde(default)]
    pub channels: Option<String>,
    #[serde(default)]
    pub author_scope: Option<String>,
    #[serde(default)]
    pub reaction_kind: Option<String>,
    #[serde(default)]
    pub emoji_source: Option<String>,
    #[serde(default)]
    pub q: Option<String>,
    #[serde(default)]
    pub sort: Option<String>,
    #[serde(default)]
    pub sort_dir: Option<String>,
    #[serde(default)]
    pub user_id: Option<String>,
    #[serde(default)]
    pub channel_id: Option<String>,
    #[serde(default)]
    pub limit: Option<i64>,
    #[serde(default)]
    pub offset: Option<i64>,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub emoji_key: Option<String>,
    #[serde(default)]
    pub sticker_id: Option<String>,
    #[serde(default)]
    pub granularity: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EmojiSourceFilter {
    #[default]
    All,
    /// Custom emoji and stickers owned by the scanned server.
    Server,
    /// Custom emoji from other servers and non-inventory/standard stickers.
    External,
    /// Unicode emoji only (stickers never match).
    Unicode,
}

impl EmojiSourceFilter {
    pub fn parse(value: Option<&str>) -> Result<Self, AppError> {
        match value.unwrap_or("all") {
            "all" => Ok(Self::All),
            "server" => Ok(Self::Server),
            "external" => Ok(Self::External),
            "unicode" => Ok(Self::Unicode),
            _ => Err(AppError::Unprocessable(
                "emoji_source must be 'all', 'server', 'external', or 'unicode'.".to_string(),
            )),
        }
    }

    /// Value stored in `scan_emojis.source` for message emoji and reaction emoji.
    pub fn emoji_source_value(self) -> Option<&'static str> {
        match self {
            Self::All => None,
            Self::Server => Some("guild"),
            Self::External => Some("external"),
            Self::Unicode => Some("unicode"),
        }
    }
}

/// Sort direction for analytics leaderboard `sort` keys. Defaults to descending so
/// existing callers keep their "most first" ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SortDirection {
    Asc,
    #[default]
    Desc,
}

impl SortDirection {
    pub fn parse(value: Option<&str>) -> Result<Self, AppError> {
        match value.unwrap_or("desc") {
            "desc" => Ok(Self::Desc),
            "asc" => Ok(Self::Asc),
            _ => Err(AppError::Unprocessable(
                "sort_dir must be 'asc' or 'desc'.".to_string(),
            )),
        }
    }
}

/// Which fact table a filter clause is being applied to. This determines the author/reactor
/// flag columns, whether reaction-kind applies, and how the emoji source filter is expressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FactTable {
    MessageEmoji,
    Reaction,
    Sticker,
}

#[derive(Debug, Clone)]
pub struct AnalyticsFilter {
    pub scan_id: String,
    pub from: Option<i64>,
    pub to: Option<i64>,
    pub channel_ids: Option<Vec<String>>,
    pub channels_json: Option<String>,
    pub members_only: bool,
    /// None = all reaction types, Some(0) = normal, Some(1) = super.
    pub reaction_type: Option<i64>,
    pub emoji_source: EmojiSourceFilter,
    pub q: Option<String>,
    pub sort: Option<String>,
    pub sort_dir: SortDirection,
    pub limit: i64,
    pub offset: i64,
}

impl AnalyticsFilter {
    /// Copy of the filter with the emoji source restriction removed (used by the server
    /// inventory tab, which always describes server-owned assets).
    pub fn without_emoji_source(&self) -> Self {
        let mut clone = self.clone();
        clone.emoji_source = EmojiSourceFilter::All;
        clone
    }

    /// Copy of the filter for message-volume queries (`scan_messages`): date range, channel
    /// selection and author scope apply, while emoji source and reaction kind do not (they
    /// restrict emote/reaction facts, not whether a message was sent).
    pub fn for_messages(&self) -> Self {
        let mut clone = self.without_emoji_source();
        clone.reaction_type = None;
        clone
    }

    pub fn like_pattern(&self) -> Option<String> {
        self.q.as_deref().map(like_pattern)
    }

    /// Expected value for `kind`: "messages" (default) or "reactions".
    pub fn emoji_kind(&self, raw_kind: Option<&str>) -> Result<&'static str, AppError> {
        match raw_kind.unwrap_or("messages") {
            "messages" => Ok("messages"),
            "reactions" => Ok("reactions"),
            _ => Err(AppError::Unprocessable(
                "kind must be 'messages' or 'reactions'.".to_string(),
            )),
        }
    }

    pub fn granularity(&self, raw: Option<&str>) -> Result<&'static str, AppError> {
        match raw.unwrap_or("day") {
            "day" => Ok("day"),
            "week" => Ok("week"),
            "month" => Ok("month"),
            _ => Err(AppError::Unprocessable(
                "granularity must be 'day', 'week', or 'month'.".to_string(),
            )),
        }
    }
}

pub fn like_pattern(q: &str) -> String {
    let escaped = q
        .to_lowercase()
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    format!("%{escaped}%")
}

pub fn parse_filter(scan_id: &str, raw: &RawQuery) -> Result<AnalyticsFilter, AppError> {
    if let (Some(from), Some(to)) = (raw.from, raw.to)
        && from > to
    {
        return Err(AppError::Unprocessable(
            "The start of the date range must be before the end.".to_string(),
        ));
    }

    let members_only = match raw.author_scope.as_deref().unwrap_or("members") {
        "members" => true,
        "all" => false,
        _ => {
            return Err(AppError::Unprocessable(
                "author_scope must be 'members' or 'all'.".to_string(),
            ));
        }
    };

    let reaction_type = match raw.reaction_kind.as_deref().unwrap_or("all") {
        "all" => None,
        "normal" => Some(0),
        "super" => Some(1),
        _ => {
            return Err(AppError::Unprocessable(
                "reaction_kind must be 'all', 'normal', or 'super'.".to_string(),
            ));
        }
    };

    let emoji_source = EmojiSourceFilter::parse(raw.emoji_source.as_deref())?;

    let mut channel_ids: Vec<String> = Vec::new();
    if let Some(raw_channels) = &raw.channels {
        for part in raw_channels.split(',') {
            let id = part.trim();
            if id.is_empty() {
                continue;
            }
            if !is_snowflake(id) {
                return Err(AppError::Unprocessable(
                    "One or more channel filters are invalid.".to_string(),
                ));
            }
            if !channel_ids.iter().any(|existing| existing == id) {
                channel_ids.push(id.to_string());
            }
        }
    }
    let (channel_ids, channels_json) = if channel_ids.is_empty() {
        (None, None)
    } else {
        let json = serde_json::to_string(&channel_ids).map_err(AppError::internal)?;
        (Some(channel_ids), Some(json))
    };

    let q = raw
        .q
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    let sort = raw
        .sort
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase());
    let sort_dir = SortDirection::parse(raw.sort_dir.as_deref())?;
    let limit = raw.limit.unwrap_or(50).clamp(1, 200);
    let offset = raw.offset.unwrap_or(0).max(0);

    Ok(AnalyticsFilter {
        scan_id: scan_id.to_string(),
        from: raw.from,
        to: raw.to,
        channel_ids,
        channels_json,
        members_only,
        reaction_type,
        emoji_source,
        q,
        sort,
        sort_dir,
        limit,
        offset,
    })
}

/// Append the common time/channel/author/reaction-type/source predicates for a fact table alias.
pub fn push_filters(
    qb: &mut QueryBuilder<'_, Sqlite>,
    f: &AnalyticsFilter,
    alias: &str,
    table: FactTable,
) {
    let reaction = table == FactTable::Reaction;
    if let Some(from) = f.from {
        qb.push(format!(" AND {alias}.message_ts >= "))
            .push_bind(from);
    }
    if let Some(to) = f.to {
        qb.push(format!(" AND {alias}.message_ts <= "))
            .push_bind(to);
    }
    if f.members_only {
        let bot_col = if reaction {
            "reactor_is_bot"
        } else {
            "author_is_bot"
        };
        let webhook_col = if reaction {
            "reactor_is_webhook"
        } else {
            "author_is_webhook"
        };
        qb.push(format!(
            " AND {alias}.{bot_col} = 0 AND {alias}.{webhook_col} = 0"
        ));
    }
    if let Some(channels_json) = &f.channels_json {
        qb.push(format!(
            " AND {alias}.channel_id IN (SELECT value FROM json_each("
        ))
        .push_bind(channels_json.clone())
        .push("))");
    }
    if reaction && let Some(reaction_type) = f.reaction_type {
        qb.push(format!(" AND {alias}.reaction_type = "))
            .push_bind(reaction_type);
    }

    // Emoji/sticker source filter. EXISTS keeps the clause independent of joins already
    // present in a caller's query while using the (scan_id, key) primary keys.
    match table {
        FactTable::MessageEmoji | FactTable::Reaction => {
            if let Some(source) = f.emoji_source.emoji_source_value() {
                qb.push(format!(
                    " AND EXISTS (SELECT 1 FROM scan_emojis src_e WHERE src_e.scan_id = {alias}.scan_id AND src_e.emoji_key = {alias}.emoji_key AND src_e.source = "
                ))
                .push_bind(source.to_string())
                .push(")");
            }
        }
        FactTable::Sticker => match f.emoji_source {
            EmojiSourceFilter::All => {}
            EmojiSourceFilter::Server => {
                qb.push(format!(
                    " AND EXISTS (SELECT 1 FROM scan_stickers src_s WHERE src_s.scan_id = {alias}.scan_id AND src_s.sticker_id = {alias}.sticker_id AND src_s.source = 'guild')"
                ));
            }
            EmojiSourceFilter::External => {
                qb.push(format!(
                    " AND EXISTS (SELECT 1 FROM scan_stickers src_s WHERE src_s.scan_id = {alias}.scan_id AND src_s.sticker_id = {alias}.sticker_id AND src_s.source = 'other')"
                ));
            }
            EmojiSourceFilter::Unicode => {
                qb.push(" AND 1 = 0");
            }
        },
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct EmojiMetaRow {
    pub emoji_key: String,
    pub kind: String,
    pub custom_emoji_id: Option<String>,
    pub name: Option<String>,
    pub display: String,
    pub animated: bool,
    pub source: String,
    pub in_guild: bool,
    pub available: Option<bool>,
}

#[derive(Debug, Clone, FromRow)]
pub struct StickerMetaRow {
    pub sticker_id: String,
    pub name: String,
    pub format_type: i64,
    pub source: String,
    pub in_guild: bool,
    pub description: Option<String>,
    pub available: Option<bool>,
}

#[derive(Debug, Clone, FromRow)]
pub struct UserMetaRow {
    pub user_id: String,
    pub username: String,
    pub global_name: Option<String>,
    pub avatar: Option<String>,
    pub is_bot: bool,
    pub is_webhook: bool,
}

impl UserMetaRow {
    pub fn display_name(&self) -> String {
        self.global_name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| self.username.clone())
    }
}

#[derive(Debug, Clone, FromRow)]
pub struct ChannelMetaRow {
    pub channel_id: String,
    pub name: String,
    pub kind: String,
    pub parent_id: Option<String>,
    pub parent_name: Option<String>,
    pub is_thread: bool,
    pub status: String,
    pub position: i64,
}

pub async fn load_emoji_meta(
    pool: &SqlitePool,
    scan_id: &str,
) -> Result<HashMap<String, EmojiMetaRow>, sqlx::Error> {
    let rows = sqlx::query_as::<_, EmojiMetaRow>(
        r#"
        SELECT emoji_key, kind, custom_emoji_id, name, display, animated, source, in_guild, available
        FROM scan_emojis WHERE scan_id = ?
        "#,
    )
    .bind(scan_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|r| (r.emoji_key.clone(), r)).collect())
}

pub async fn load_sticker_meta(
    pool: &SqlitePool,
    scan_id: &str,
) -> Result<HashMap<String, StickerMetaRow>, sqlx::Error> {
    let rows = sqlx::query_as::<_, StickerMetaRow>(
        "SELECT sticker_id, name, format_type, source, in_guild, description, available FROM scan_stickers WHERE scan_id = ?",
    )
    .bind(scan_id)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| (r.sticker_id.clone(), r))
        .collect())
}

pub async fn load_user_meta(
    pool: &SqlitePool,
    scan_id: &str,
) -> Result<HashMap<String, UserMetaRow>, sqlx::Error> {
    let rows = sqlx::query_as::<_, UserMetaRow>(
        "SELECT user_id, username, global_name, avatar, is_bot, is_webhook FROM scan_users WHERE scan_id = ?",
    )
    .bind(scan_id)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|r| (r.user_id.clone(), r)).collect())
}

pub async fn load_channel_meta(
    pool: &SqlitePool,
    scan_id: &str,
) -> Result<Vec<ChannelMetaRow>, sqlx::Error> {
    sqlx::query_as::<_, ChannelMetaRow>(
        r#"
        SELECT channel_id, name, kind, parent_id, parent_name, is_thread, status, position
        FROM scan_channels WHERE scan_id = ? ORDER BY position, channel_id
        "#,
    )
    .bind(scan_id)
    .fetch_all(pool)
    .await
}
