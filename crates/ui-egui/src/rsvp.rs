// SPDX-FileCopyrightText: 88
// SPDX-License-Identifier: MIT OR Apache-2.0
//! RSVP Speed Reader (ORP-focused word-by-word reader, 150–900 WPM) ported from MailWing.

/// Optimal Recognition Point character index for a word of length `char_len`.
pub fn orp_index(char_len: usize) -> usize {
    match char_len {
        0 | 1 => 0,
        2..=5 => 1,
        6..=9 => 2,
        10..=13 => 3,
        _ => 4,
    }
}

/// Splits a word into `(prefix, pivot, suffix)` around its Optimal Recognition Point.
pub fn split_orp(word: &str) -> (String, String, String) {
    let chars: Vec<char> = word.chars().collect();
    if chars.is_empty() {
        return (String::new(), String::new(), String::new());
    }
    let idx = orp_index(chars.len()).min(chars.len() - 1);
    let prefix: String = chars[..idx].iter().collect();
    let pivot: String = chars[idx..=idx].iter().collect();
    let suffix: String = chars[idx + 1..].iter().collect();
    (prefix, pivot, suffix)
}

/// Delay in milliseconds for one word at `wpm` (clamped 150..=900), with natural punctuation pauses.
pub fn word_delay_ms(word: &str, wpm: u32) -> u64 {
    let clamped = u64::from(wpm.clamp(150, 900));
    let base = 60_000 / clamped;
    if word.ends_with(['.', '!', '?']) {
        base.saturating_mul(2)
    } else if word.ends_with([',', ';', ':']) {
        (base.saturating_mul(3)) / 2
    } else {
        base
    }
}

/// Tokenizes plain email text into words ready for RSVP playback.
pub fn tokenize(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_russian_and_english_orp() {
        let (pre, piv, suf) = split_orp("привет");
        assert_eq!(format!("{pre}{piv}{suf}"), "привет");
        assert_eq!(piv, "и");
        assert_eq!(word_delay_ms("hello.", 300), 400);
        assert_eq!(word_delay_ms("hello", 300), 200);
    }
}
