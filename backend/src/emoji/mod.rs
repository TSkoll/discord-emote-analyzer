pub mod data;
pub mod parser;

pub use data::{EmojiInfo, emoji_data, normalize_unicode_sequence};
pub use parser::{
    EmojiKind, ParsedEmoji, ReactionEmojiInfo, parse_message_emojis, reaction_lookup_segment,
    resolve_reaction_emoji,
};
