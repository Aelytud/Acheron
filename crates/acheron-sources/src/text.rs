//! Text helpers for URLs and messages.

use url::form_urlencoded;

const MAX_MESSAGE_CHARS: usize = 300;
/// Longer words are tokens or hashes, not language.
const MAX_WORD_CHARS: usize = 48;

/// Percent-encodes one path segment or extra value like `encodeURIComponent`.
pub fn encode(value: &str) -> String {
    form_urlencoded::byte_serialize(value.as_bytes())
        .collect::<String>()
        .replace('+', "%20")
}

/// URL-safe base64 without padding.
pub fn base64_url(value: &str) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(value.len().div_ceil(3) * 4);
    for chunk in value.as_bytes().chunks(3) {
        let group = chunk
            .iter()
            .chain(std::iter::repeat(&0))
            .take(3)
            .fold(0_usize, |acc, byte| acc << 8 | usize::from(*byte));
        for position in 0..=chunk.len() {
            out.push(char::from(ALPHABET[group >> (18 - 6 * position) & 63]));
        }
    }
    out
}

/// Replaces typographic dashes, which upstream names and years are full of.
pub fn plain_dashes(value: &str) -> String {
    value.replace(['\u{2013}', '\u{2014}'], "-")
}

/// Makes an upstream message safe to show: no URLs, no tokens, limited length.
pub fn message(value: &str) -> String {
    let words: Vec<&str> = value
        .split_whitespace()
        .map(|word| {
            if word.contains("://") || word.chars().count() > MAX_WORD_CHARS {
                "[removed]"
            } else {
                word
            }
        })
        .filter(|word| *word != "[\u{274c}]")
        .collect();
    plain_dashes(&words.join(" "))
        .chars()
        .take(MAX_MESSAGE_CHARS)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_like_a_browser() {
        assert_eq!(
            encode("Sci-Fi & Fantasy/ü+"),
            "Sci-Fi%20%26%20Fantasy%2F%C3%BC%2B"
        );
        assert_eq!(encode("kitsu:1"), "kitsu%3A1");
    }

    #[test]
    fn base64_matches_known_vectors() {
        for (plain, encoded) in [
            ("", ""),
            ("f", "Zg"),
            ("fo", "Zm8"),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg"),
            ("??>>", "Pz8-Pg"),
        ] {
            assert_eq!(base64_url(plain), encoded);
        }
    }

    #[test]
    fn messages_lose_urls_and_tokens() {
        let token = "a".repeat(60);
        assert_eq!(
            message(&format!("[❌] Get \"https://u:p@host/x\" failed – {token}")),
            "Get [removed] failed - [removed]"
        );
    }
}
