//! How long a message is, the way the place it is sent to counts it.
//!
//! The chat's counter trims the message and counts extended grapheme clusters
//! (`Intl.Segmenter(undefined, { granularity: "grapheme" })`), falling back to codepoints where
//! `Intl.Segmenter` is missing. The long-form TTS counts codepoints. [`count`] applies the same
//! trim in both modes, so a codepoint count is also the chat's fallback.
//!
//! Graphemes follow `unicode-segmentation`'s Unicode version, which can differ from a browser's
//! `Intl.Segmenter` for characters added since.

use unicode_segmentation::UnicodeSegmentation;

/// The unit a budget is counted in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CountMode {
    /// Extended grapheme clusters (UAX #29), as the chat counts: a combining mark or a
    /// conjoining Hangul jamo that joins the character before it costs nothing. The default.
    #[default]
    Graphemes,
    /// Unicode codepoints, as the long-form TTS counts.
    Codepoints,
}

impl CountMode {
    pub const ALL: [CountMode; 2] = [CountMode::Graphemes, CountMode::Codepoints];

    /// The mode's name for options and flags, which is also its unit in messages.
    pub fn name(self) -> &'static str {
        match self {
            CountMode::Graphemes => "graphemes",
            CountMode::Codepoints => "codepoints",
        }
    }

    pub fn from_name(name: &str) -> Result<CountMode, String> {
        CountMode::ALL
            .into_iter()
            .find(|m| m.name().eq_ignore_ascii_case(name.trim()))
            .ok_or_else(|| {
                let names: Vec<_> = CountMode::ALL.iter().map(|m| m.name()).collect();
                format!(
                    "unknown count mode `{name}`; modes are: {}",
                    names.join(", ")
                )
            })
    }
}

/// The long-form TTS's limit, which holds in both modes ([`crate::search::SearchConfig`]).
pub const MAX_CODEPOINTS: usize = 500;

/// Whitespace that JavaScript's `String.prototype.trim` removes: WhiteSpace (tab, vertical tab,
/// form feed, U+FEFF and the `Zs` spaces) and LineTerminator. Unlike Rust's `char::is_whitespace`,
/// it includes U+FEFF and leaves U+0085.
pub fn is_js_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{B}' | '\u{C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

/// `text` trimmed the way JavaScript's `trim()` does.
pub fn js_trim(text: &str) -> &str {
    text.trim_matches(is_js_whitespace)
}

/// The length of `text` in `mode`'s unit, after trimming it as JavaScript does.
pub fn count(text: &str, mode: CountMode) -> usize {
    let text = js_trim(text);
    match mode {
        CountMode::Graphemes => text.graphemes(true).count(),
        CountMode::Codepoints => text.chars().count(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Messages made by hand for Turbo v2.5, each 6 graphemes in the chat's counter. (Two more
    /// of the user's examples are left out of the public repo; their pieces are tested below.)
    const EXAMPLES: [(&str, usize); 2] = [
        // "let it ride 17 black"
        ("ꇌͭ ͥͭ ͬͥͩͤSͤͮͤᄂ테ᅦᆫᇣͣͨk", 22),
        // "where is the skip button", sent with a leading space that the trim removes
        (" wͪͤͬͤI恖ͭͪͤ ᄉ키ᇳͧͭͭ온", 18),
    ];

    #[test]
    fn examples_are_six_graphemes() {
        for (text, codepoints) in EXAMPLES {
            assert_eq!(count(text, CountMode::Graphemes), 6, "{text:?}");
            assert_eq!(count(text, CountMode::Codepoints), codepoints, "{text:?}");
        }
    }

    #[test]
    fn a_jamo_run_is_one_grapheme() {
        // L, LV syllable, V, T, T (GB6–GB8).
        assert_eq!(count("ᄂ테ᅦᆫᇣ", CountMode::Graphemes), 1);
        // V V T T after a space: the space is its own grapheme.
        assert_eq!(count("a ᅦᅡᇀᆺ b", CountMode::Graphemes), 5);
    }

    #[test]
    fn a_mark_on_a_space_joins_the_space() {
        assert_eq!(count("a \u{365}\u{36D}", CountMode::Graphemes), 2);
        assert_eq!(count("a \u{365}\u{36D}", CountMode::Codepoints), 4);
    }

    #[test]
    fn trims_as_javascript_does() {
        for mode in CountMode::ALL {
            assert_eq!(count(" \t\nab\u{3000}\u{FEFF}", mode), 2, "{mode:?}");
            assert_eq!(count("", mode), 0);
            assert_eq!(count(" \u{A0}\r\n", mode), 0);
            // Inner whitespace counts.
            assert_eq!(count(" a b ", mode), 3);
        }
        // NEL is White_Space in Rust but not whitespace to JavaScript.
        assert_eq!(count("\u{85}a", CountMode::Codepoints), 2);
        assert_eq!(js_trim("\u{85}a "), "\u{85}a");
    }

    #[test]
    fn names_round_trip() {
        for mode in CountMode::ALL {
            assert_eq!(CountMode::from_name(mode.name()), Ok(mode));
        }
        assert_eq!(CountMode::from_name("Graphemes"), Ok(CountMode::Graphemes));
        let e = CountMode::from_name("bytes").unwrap_err();
        assert_eq!(
            e,
            "unknown count mode `bytes`; modes are: graphemes, codepoints"
        );
    }
}
