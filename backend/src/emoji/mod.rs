pub mod data;
pub mod parser;

pub use data::{emoji_data, normalize_unicode_sequence, EmojiInfo};
pub use parser::{
    parse_message_emojis, reaction_lookup_segment, resolve_reaction_emoji, EmojiKind, ParsedEmoji,
    ReactionEmojiInfo,
};
