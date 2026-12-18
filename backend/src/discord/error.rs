#[derive(Debug, Clone, thiserror::Error)]
pub enum DiscordError {
    #[error("Discord API error {status}: {message}")]
    Api {
        status: u16,
        code: Option<i64>,
        message: String,
    },
    #[error("Discord request failed: {0}")]
    Transport(String),
    #[error("Discord API returned an invalid response: {0}")]
    Decode(String),
    #[error("Discord is not configured: {0}")]
    NotConfigured(String),
}

impl DiscordError {
    pub fn status(&self) -> Option<u16> {
        match self {
            Self::Api { status, .. } => Some(*status),
            _ => None,
        }
    }

    pub fn is_unauthorized(&self) -> bool {
        self.status() == Some(401)
    }

    pub fn is_forbidden(&self) -> bool {
        self.status() == Some(403)
    }

    pub fn is_not_found(&self) -> bool {
        self.status() == Some(404)
    }

    pub fn is_bad_request(&self) -> bool {
        self.status() == Some(400)
    }

    /// Safe, concise summary suitable for admin-facing scan errors.
    pub fn summary(&self) -> String {
        match self {
            Self::Api {
                status,
                code,
                message,
            } => match code {
                Some(c) => format!("Discord API error {status} (code {c}): {message}"),
                None => format!("Discord API error {status}: {message}"),
            },
            Self::Transport(_) => "Could not reach Discord".to_string(),
            Self::Decode(detail) => format!("Unexpected Discord response: {detail}"),
            Self::NotConfigured(detail) => detail.clone(),
        }
    }
}
