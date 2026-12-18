use std::collections::HashMap;
use std::sync::LazyLock;

use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use regex::Regex;
use serde::{Deserialize, Serialize};
use unicode_segmentation::UnicodeSegmentation;

use super::data::{emoji_data, normalize_unicode_sequence};
use crate::discord::models::PartialEmoji;

static CUSTOM_EMOJI_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"<(a)?:([A-Za-z0-9_~]+):(\d+)>").expect("valid custom emoji regex")
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmojiKind {
    Custom,
    Unicode,
}

impl EmojiKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Custom => "custom",
            Self::Unicode => "unicode",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedEmoji {
    pub key: String,
    pub kind: EmojiKind,
    pub custom_emoji_id: Option<String>,
    /// Custom emoji name, or the CLDR name for Unicode emoji.
    pub name: Option<String>,
    /// Custom emoji name, or the rendered Unicode glyph sequence.
    pub display: String,
    pub animated: bool,
    pub occurrences: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReactionEmojiInfo {
    pub key: String,
    pub kind: EmojiKind,
    pub custom_emoji_id: Option<String>,
    pub name: Option<String>,
    pub display: String,
    pub animated: bool,
}

fn is_escaped(bytes: &[u8], pos: usize) -> bool {
    let mut backslashes = 0usize;
    let mut i = pos;
    while i > 0 && bytes[i - 1] == b'\\' {
        backslashes += 1;
        i -= 1;
    }
    backslashes % 2 == 1
}

fn find_closing_fence(bytes: &[u8], from: usize, min_run: usize) -> Option<usize> {
    let mut i = from;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            let start = i;
            while i < bytes.len() && bytes[i] == b'`' {
                i += 1;
            }
            if i - start >= min_run {
                return Some(i);
            }
        } else {
            i += 1;
        }
    }
    None
}

fn find_closing_inline(bytes: &[u8], from: usize, exact_run: usize) -> Option<usize> {
    let mut i = from;
    while i < bytes.len() {
        if bytes[i] == b'`' {
            let start = i;
            while i < bytes.len() && bytes[i] == b'`' {
                i += 1;
            }
            if i - start == exact_run {
                return Some(i);
            }
        } else {
            i += 1;
        }
    }
    None
}

/// Byte ranges covered by fenced or inline Markdown code, where custom emoji
/// markup is displayed literally instead of rendering as an emoji.
fn code_ranges(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut ranges = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] != b'`' || is_escaped(bytes, i) {
            i += 1;
            continue;
        }
        let start = i;
        let mut j = i;
        while j < bytes.len() && bytes[j] == b'`' {
            j += 1;
        }
        let run = j - start;
        if run >= 3 {
            let end = find_closing_fence(bytes, j, run).unwrap_or(bytes.len());
            ranges.push((start, end));
            i = end;
        } else if let Some(end) = find_closing_inline(bytes, j, run) {
            ranges.push((start, end));
            i = end;
        } else {
            i = j;
        }
    }
    ranges
}

fn in_ranges(ranges: &[(usize, usize)], start: usize, end: usize) -> bool {
    ranges.iter().any(|(a, b)| start < *b && end > *a)
}

fn add_emoji(
    order: &mut Vec<String>,
    map: &mut HashMap<String, ParsedEmoji>,
    emoji: ParsedEmoji,
    occurrences: i64,
) {
    if let Some(existing) = map.get_mut(&emoji.key) {
        existing.occurrences += occurrences;
        return;
    }
    let mut emoji = emoji;
    emoji.occurrences = occurrences;
    order.push(emoji.key.clone());
    map.insert(emoji.key.clone(), emoji);
}

fn scan_unicode_segment(
    text: &str,
    order: &mut Vec<String>,
    map: &mut HashMap<String, ParsedEmoji>,
) {
    let data = emoji_data();
    for grapheme in text.graphemes(true) {
        if let Some(info) = data.lookup_unicode(grapheme) {
            let parsed = ParsedEmoji {
                key: format!("unicode:{}", info.key),
                kind: EmojiKind::Unicode,
                custom_emoji_id: None,
                name: Some(info.name.clone()),
                display: info.display.clone(),
                animated: false,
                occurrences: 0,
            };
            add_emoji(order, map, parsed, 1);
        }
    }
}

/// Parse custom and Unicode emoji from message content, counting occurrences.
/// Custom emoji inside inline/fenced code or escaped with a backslash are ignored.
pub fn parse_message_emojis(content: &str) -> Vec<ParsedEmoji> {
    let ranges = code_ranges(content);
    let bytes = content.as_bytes();

    let mut accepted: Vec<(usize, usize, ParsedEmoji)> = Vec::new();
    for caps in CUSTOM_EMOJI_RE.captures_iter(content) {
        let whole = caps.get(0).expect("group 0");
        if in_ranges(&ranges, whole.start(), whole.end()) || is_escaped(bytes, whole.start()) {
            continue;
        }
        let animated = caps.get(1).is_some();
        let name = caps.get(2).expect("name group").as_str().to_string();
        let id = caps.get(3).expect("id group").as_str().to_string();
        let parsed = ParsedEmoji {
            key: format!("custom:{id}"),
            kind: EmojiKind::Custom,
            custom_emoji_id: Some(id),
            name: Some(name.clone()),
            display: name,
            animated,
            occurrences: 0,
        };
        accepted.push((whole.start(), whole.end(), parsed));
    }

    let mut order: Vec<String> = Vec::new();
    let mut map: HashMap<String, ParsedEmoji> = HashMap::new();
    let mut cursor = 0usize;

    for (start, end, emoji) in accepted {
        if start > cursor {
            scan_unicode_segment(&content[cursor..start], &mut order, &mut map);
        }
        add_emoji(&mut order, &mut map, emoji, 1);
        cursor = end;
    }
    if cursor < content.len() {
        scan_unicode_segment(&content[cursor..], &mut order, &mut map);
    }

    order.into_iter().filter_map(|k| map.remove(&k)).collect()
}

/// Resolve a reaction emoji object from Discord into our stable emoji key.
pub fn resolve_reaction_emoji(emoji: &PartialEmoji) -> Option<ReactionEmojiInfo> {
    if let Some(id) = emoji.id.as_deref().filter(|s| !s.is_empty()) {
        let name = emoji.name.clone().unwrap_or_default();
        let display = if name.is_empty() {
            format!("emoji:{id}")
        } else {
            name.clone()
        };
        return Some(ReactionEmojiInfo {
            key: format!("custom:{id}"),
            kind: EmojiKind::Custom,
            custom_emoji_id: Some(id.to_string()),
            name: if name.is_empty() { None } else { Some(name) },
            display,
            animated: emoji.animated.unwrap_or(false),
        });
    }

    let name = emoji.name.as_deref().filter(|s| !s.is_empty())?;
    let data = emoji_data();
    if let Some(info) = data.lookup_unicode(name) {
        Some(ReactionEmojiInfo {
            key: format!("unicode:{}", info.key),
            kind: EmojiKind::Unicode,
            custom_emoji_id: None,
            name: Some(info.name.clone()),
            display: info.display.clone(),
            animated: false,
        })
    } else {
        let key = normalize_unicode_sequence(name);
        Some(ReactionEmojiInfo {
            key: format!("unicode:{key}"),
            kind: EmojiKind::Unicode,
            custom_emoji_id: None,
            name: Some(name.to_string()),
            display: name.to_string(),
            animated: false,
        })
    }
}

/// Build the percent-encoded `{emoji}` path segment used by Discord's reaction
/// endpoints: `name:id` for custom emoji, the glyph for Unicode emoji.
pub fn reaction_lookup_segment(emoji: &PartialEmoji) -> Option<String> {
    let raw = if let Some(id) = emoji.id.as_deref().filter(|s| !s.is_empty()) {
        let name = emoji.name.as_deref().filter(|s| !s.is_empty())?;
        format!("{name}:{id}")
    } else {
        emoji.name.as_deref().filter(|s| !s.is_empty())?.to_string()
    };
    Some(utf8_percent_encode(&raw, NON_ALPHANUMERIC).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_custom_unicode_and_multiple_occurrences() {
        let text = "hello <:pepe:123456789> world 🔥🔥 <a:party:987654321> ❤️ <:pepe:123456789>";
        let parsed = parse_message_emojis(text);
        let map: HashMap<_, _> = parsed.iter().map(|e| (e.key.as_str(), e)).collect();
        assert_eq!(map["custom:123456789"].occurrences, 2);
        assert_eq!(map["custom:123456789"].name.as_deref(), Some("pepe"));
        assert_eq!(map["custom:123456789"].kind, EmojiKind::Custom);
        assert!(!map["custom:123456789"].animated);

        assert_eq!(map["custom:987654321"].occurrences, 1);
        assert!(map["custom:987654321"].animated);
        assert_eq!(map["custom:987654321"].name.as_deref(), Some("party"));

        let fire_key = format!("unicode:{}", normalize_unicode_sequence("🔥"));
        assert_eq!(map[fire_key.as_str()].occurrences, 2);
        assert_eq!(map[fire_key.as_str()].display, "🔥");

        let heart_key = format!("unicode:{}", normalize_unicode_sequence("❤️"));
        assert_eq!(map[heart_key.as_str()].occurrences, 1);
        assert_eq!(heart_key, "unicode:❤");
    }

    #[test]
    fn ignores_custom_emoji_in_code_and_escaped_markup() {
        let text = "normal 🔥 `not <:pepe:111>` and `\\` <:ok:222> \\<:no:333> ```rust\n<:block:444> 🔥\n``` done <:yes:555>";
        let parsed = parse_message_emojis(text);
        let keys: Vec<&str> = parsed.iter().map(|e| e.key.as_str()).collect();
        assert!(keys.contains(&"custom:222"), "keys: {keys:?}");
        assert!(keys.contains(&"custom:555"), "keys: {keys:?}");
        assert!(!keys.contains(&"custom:111"), "keys: {keys:?}");
        assert!(!keys.contains(&"custom:333"), "keys: {keys:?}");
        assert!(!keys.contains(&"custom:444"), "keys: {keys:?}");
        let fire_key = format!("unicode:{}", normalize_unicode_sequence("🔥"));
        let fire = parsed.iter().find(|e| e.key == fire_key).unwrap();
        assert_eq!(
            fire.occurrences, 2,
            "unicode emoji still counted in code spans"
        );
    }

    #[test]
    fn handles_unicode_sequences() {
        let text = "👩🏽‍💻 🏳️‍🌈 1️⃣ 🇫🇮 👍🏽";
        let parsed = parse_message_emojis(text);
        assert_eq!(parsed.len(), 5, "{parsed:?}");
        for e in &parsed {
            assert_eq!(e.occurrences, 1);
            assert!(e.key.starts_with("unicode:"));
        }
        // skin tone variant stays distinct from base thumbs up
        let base = parse_message_emojis("👍");
        assert_ne!(base[0].key, parsed[4].key);
    }

    #[test]
    fn reaction_emoji_resolution_and_lookup_segment() {
        let custom = PartialEmoji {
            id: Some("42".into()),
            name: Some("party".into()),
            animated: Some(true),
        };
        let info = resolve_reaction_emoji(&custom).unwrap();
        assert_eq!(info.key, "custom:42");
        assert_eq!(info.display, "party");
        assert!(info.animated);
        assert_eq!(
            reaction_lookup_segment(&custom).as_deref(),
            Some("party%3A42")
        );

        let unicode = PartialEmoji {
            id: None,
            name: Some("🔥".into()),
            animated: None,
        };
        let info = resolve_reaction_emoji(&unicode).unwrap();
        assert_eq!(
            info.key,
            format!("unicode:{}", normalize_unicode_sequence("🔥"))
        );
        assert_eq!(info.display, "🔥");
        assert!(reaction_lookup_segment(&unicode).is_some());

        let missing_name = PartialEmoji {
            id: Some("42".into()),
            name: None,
            animated: None,
        };
        assert!(reaction_lookup_segment(&missing_name).is_none());
    }
}
