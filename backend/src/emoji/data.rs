use std::collections::HashMap;
use std::sync::OnceLock;

use unicode_normalization::UnicodeNormalization;

const EMOJI_TEST_DATA: &str = include_str!("../../data/emoji-test.txt");

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmojiInfo {
    /// Normalized key with U+FE0F removed (used after the `unicode:` prefix).
    pub key: String,
    /// Fully-qualified display sequence, preferring emoji presentation.
    pub display: String,
    /// CLDR short name from Unicode emoji-test.txt.
    pub name: String,
}

#[derive(Debug)]
pub struct EmojiData {
    by_key: HashMap<String, EmojiInfo>,
}

static EMOJI_DATA: OnceLock<EmojiData> = OnceLock::new();

pub fn emoji_data() -> &'static EmojiData {
    EMOJI_DATA.get_or_init(|| EmojiData::from_test_data(EMOJI_TEST_DATA))
}

/// Remove emoji variation selectors and apply NFC so equivalent presentations map
/// to the same identity. Skin-tone modifiers, ZWJ sequences, flags, and keycaps
/// remain part of the sequence.
pub fn normalize_unicode_sequence(seq: &str) -> String {
    let stripped: String = seq.chars().filter(|c| *c != '\u{FE0F}').collect();
    stripped.nfc().collect()
}

impl EmojiData {
    pub fn from_test_data(raw: &str) -> Self {
        let mut by_key: HashMap<String, EmojiInfo> = HashMap::new();
        let mut fully_qualified: HashMap<String, EmojiInfo> = HashMap::new();

        for line in raw.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((left, right)) = line.split_once('#') else {
                continue;
            };
            let Some((codes_part, status_part)) = left.split_once(';') else {
                continue;
            };
            let status = status_part.trim();
            if status == "component" {
                continue;
            }
            if !matches!(
                status,
                "fully-qualified" | "minimally-qualified" | "unqualified"
            ) {
                continue;
            }

            let mut sequence = String::new();
            let mut valid = true;
            for cp in codes_part.split_whitespace() {
                match u32::from_str_radix(cp, 16).ok().and_then(char::from_u32) {
                    Some(ch) => sequence.push(ch),
                    None => {
                        valid = false;
                        break;
                    }
                }
            }
            if !valid || sequence.is_empty() {
                continue;
            }

            // Comment format: "<glyph> E<version> <name>"
            let comment = right.trim();
            let mut parts = comment.splitn(3, ' ');
            let _glyph = parts.next();
            let _version = parts.next();
            let name = parts.next().unwrap_or("").trim().to_string();

            let key = normalize_unicode_sequence(&sequence);
            let info = EmojiInfo {
                key: key.clone(),
                display: sequence.clone(),
                name: if name.is_empty() { key.clone() } else { name },
            };

            if status == "fully-qualified" {
                fully_qualified.insert(key.clone(), info.clone());
            }
            by_key.entry(key).or_insert(info);
        }

        // Prefer fully-qualified presentations whenever available.
        for (key, info) in fully_qualified {
            by_key.insert(key, info);
        }

        Self { by_key }
    }

    pub fn lookup_unicode(&self, glyph: &str) -> Option<&EmojiInfo> {
        let key = normalize_unicode_sequence(glyph);
        self.by_key.get(&key)
    }

    pub fn len(&self) -> usize {
        self.by_key.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_key.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_unicode_emoji_data() {
        let data = emoji_data();
        assert!(
            data.len() > 3000,
            "expected thousands of emoji sequences, got {}",
            data.len()
        );
        let fire = data.lookup_unicode("🔥").expect("fire emoji");
        assert_eq!(fire.name, "fire");
        assert!(data.lookup_unicode("❤️").is_some());
        assert!(data.lookup_unicode("👩🏽‍💻").is_some());
        assert!(data.lookup_unicode("🏳️‍🌈").is_some());
        assert!(data.lookup_unicode("1️⃣").is_some());
        assert!(data.lookup_unicode("🏴󠁧󠁢󠁳󠁣󠁴󠁿").is_some());
    }

    #[test]
    fn variation_selector_normalizes_to_same_key() {
        let data = emoji_data();
        let heart_plain = data.lookup_unicode("❤").expect("heart text form");
        let heart_emoji = data.lookup_unicode("❤️").expect("heart emoji form");
        assert_eq!(heart_plain.key, heart_emoji.key);
        assert_eq!(heart_plain.key, normalize_unicode_sequence("❤️"));
    }
}
