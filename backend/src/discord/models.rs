use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DiscordUser {
    pub id: String,
    pub username: String,
    #[serde(default)]
    pub global_name: Option<String>,
    #[serde(default)]
    pub avatar: Option<String>,
    #[serde(default)]
    pub bot: Option<bool>,
}

impl DiscordUser {
    pub fn is_bot(&self) -> bool {
        self.bot.unwrap_or(false)
    }

    pub fn display_name(&self) -> String {
        self.global_name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| self.username.clone())
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct PartialGuild {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub icon: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DiscordGuild {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub icon: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct ThreadMetadata {
    #[serde(default)]
    pub archived: Option<bool>,
    #[serde(default)]
    pub archive_timestamp: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct DiscordChannel {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: i64,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub parent_id: Option<String>,
    #[serde(default)]
    pub position: Option<i64>,
    #[serde(default)]
    pub thread_metadata: Option<ThreadMetadata>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct DiscordEmoji {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub animated: Option<bool>,
    #[serde(default)]
    pub available: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct DiscordSticker {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub format_type: Option<i64>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub available: Option<bool>,
    #[serde(default, rename = "type")]
    pub kind: Option<i64>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct ActiveThreadsResponse {
    #[serde(default)]
    pub threads: Vec<DiscordChannel>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct ArchivedThreadsResponse {
    #[serde(default)]
    pub threads: Vec<DiscordChannel>,
    #[serde(default)]
    pub has_more: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct StickerItem {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub format_type: Option<i64>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct ReactionCountDetails {
    #[serde(default)]
    pub burst: i64,
    #[serde(default)]
    pub normal: i64,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct PartialEmoji {
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub animated: Option<bool>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct MessageReaction {
    #[serde(default)]
    pub count: i64,
    #[serde(default)]
    pub count_details: Option<ReactionCountDetails>,
    pub emoji: PartialEmoji,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct DiscordMessage {
    pub id: String,
    #[serde(default)]
    pub channel_id: Option<String>,
    pub author: DiscordUser,
    #[serde(default)]
    pub content: String,
    pub timestamp: String,
    #[serde(default)]
    pub sticker_items: Vec<StickerItem>,
    #[serde(default)]
    pub stickers: Vec<DiscordSticker>,
    #[serde(default)]
    pub reactions: Option<Vec<MessageReaction>>,
    #[serde(default)]
    pub webhook_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct OAuthTokenResponse {
    pub access_token: String,
    #[serde(default)]
    pub token_type: String,
    #[serde(default)]
    pub expires_in: i64,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub scope: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct DiscordErrorBody {
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub code: Option<i64>,
    #[serde(default)]
    pub retry_after: Option<f64>,
    #[serde(default)]
    pub global: Option<bool>,
}

pub const CHANNEL_GUILD_TEXT: i64 = 0;
pub const CHANNEL_GUILD_VOICE: i64 = 2;
pub const CHANNEL_GUILD_CATEGORY: i64 = 4;
pub const CHANNEL_GUILD_ANNOUNCEMENT: i64 = 5;
pub const CHANNEL_ANNOUNCEMENT_THREAD: i64 = 10;
pub const CHANNEL_PUBLIC_THREAD: i64 = 11;
pub const CHANNEL_PRIVATE_THREAD: i64 = 12;
pub const CHANNEL_GUILD_STAGE_VOICE: i64 = 13;
pub const CHANNEL_GUILD_FORUM: i64 = 15;
pub const CHANNEL_GUILD_MEDIA: i64 = 16;

pub fn channel_kind_name(kind: i64) -> &'static str {
    match kind {
        CHANNEL_GUILD_TEXT => "text",
        CHANNEL_GUILD_VOICE => "voice",
        CHANNEL_GUILD_CATEGORY => "category",
        CHANNEL_GUILD_ANNOUNCEMENT => "announcement",
        CHANNEL_ANNOUNCEMENT_THREAD => "thread",
        CHANNEL_PUBLIC_THREAD => "thread",
        CHANNEL_PRIVATE_THREAD => "thread",
        CHANNEL_GUILD_STAGE_VOICE => "stage",
        CHANNEL_GUILD_FORUM => "forum",
        CHANNEL_GUILD_MEDIA => "media",
        _ => "other",
    }
}

pub fn is_message_root_channel(kind: i64) -> bool {
    matches!(
        kind,
        CHANNEL_GUILD_TEXT
            | CHANNEL_GUILD_VOICE
            | CHANNEL_GUILD_ANNOUNCEMENT
            | CHANNEL_GUILD_STAGE_VOICE
            | CHANNEL_GUILD_FORUM
            | CHANNEL_GUILD_MEDIA
    )
}

/// Root channels that never hold messages themselves and are only scanned through their threads.
pub fn is_thread_container(kind: i64) -> bool {
    matches!(kind, CHANNEL_GUILD_FORUM | CHANNEL_GUILD_MEDIA)
}

pub fn is_thread(kind: i64) -> bool {
    matches!(
        kind,
        CHANNEL_ANNOUNCEMENT_THREAD | CHANNEL_PUBLIC_THREAD | CHANNEL_PRIVATE_THREAD
    )
}
