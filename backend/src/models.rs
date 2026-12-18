use serde::{Deserialize, Serialize};

use crate::discord::models::DiscordUser;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserProfile {
    pub id: String,
    pub username: String,
    pub global_name: Option<String>,
    pub avatar: Option<String>,
}

impl UserProfile {
    pub fn display_name(&self) -> String {
        self.global_name
            .clone()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| self.username.clone())
    }
}

impl From<DiscordUser> for UserProfile {
    fn from(user: DiscordUser) -> Self {
        Self {
            id: user.id,
            username: user.username,
            global_name: user.global_name,
            avatar: user.avatar,
        }
    }
}

/// Snowflakes are unsigned 64-bit IDs represented as decimal strings. Validate before using
/// request-supplied IDs in outbound Discord API paths.
pub fn is_snowflake(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 21
        && value.bytes().all(|b| b.is_ascii_digit())
        && value.parse::<u64>().map(|v| v > 0).unwrap_or(false)
}
