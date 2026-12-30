//! Logical character boundaries: the one place that decides where one character
//! ends and the next begins, for caret movement, selection, deletion and
//! truncation. Font fallback and emoji drawing keep their own units; this is
//! about the text itself, not how it is pictured.
//!
//! A character here is a base with the marks that join it (accents, dakuten,
//! variation selectors, skin tones, keycaps), a ZWJ-joined picture sequence, a
//! flag pair, or CRLF. A space, a break and a control are each a character of
//! their own, and marks after one stand alone. This is a small, deliberate
//! subset of UAX #29: Hangul Jamo sequences, Indic conjuncts and Prepend are
//! not joined (some Indic marks are in the joining table, as before), and no
//! claim of full grapheme clusters is made.

/// What goes with the letter before it: accents, the tone of a skin, what makes one picture out of several.
pub(crate) fn joins(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{483}'..='\u{489}' | '\u{591}'..='\u{5bd}' | '\u{610}'..='\u{61a}' | '\u{64b}'..='\u{65f}' | '\u{93c}' | '\u{93e}'..='\u{94d}'
        | '\u{e31}' | '\u{e34}'..='\u{e3a}' | '\u{e47}'..='\u{e4e}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}' | '\u{200d}' | '\u{20d0}'..='\u{20ff}' | '\u{3099}' | '\u{309a}'
        | '\u{fe00}'..='\u{fe0f}' | '\u{fe20}'..='\u{fe2f}' | '\u{ff9e}'..='\u{ff9f}' | '\u{1f3fb}'..='\u{1f3ff}' | '\u{e0020}'..='\u{e007f}' | '\u{e0100}'..='\u{e01ef}')
}
/// Half of a flag.
pub(crate) fn flag(c: char) -> bool {
    matches!(c, '\u{1f1e6}'..='\u{1f1ff}')
}
/// It can be joined to the picture before it.
pub(crate) fn picture(c: char) -> bool {
    matches!(c, '\u{2190}'..='\u{2bff}' | '\u{1f000}'..='\u{1faff}')
}
/// Nothing joins over one of these, and each stands as a character of its own
/// (CRLF together). A mark after one is a character by itself.
fn alone(c: char) -> bool {
    c.is_whitespace() || c.is_control()
}

/// Where the character that begins at `at` ends. `at` is a boundary; a place
/// inside a character is rounded down to a char boundary first, so use
/// `place` to round an arbitrary byte place onto a boundary. At or past the
/// end, the end.
pub fn next(text: &str, at: usize) -> usize {
    let at = text.floor_char_boundary(at.min(text.len()));
    let mut chars = text[at..].char_indices();
    let Some((_, first)) = chars.next() else { return at };
    if alone(first) {
        // CRLF is one character; every other space, break or control stands alone.
        let end = at + first.len_utf8();
        return if first == '\r' && text[end..].starts_with('\n') { end + 1 } else { end };
    }
    let (mut last, mut half) = (first, flag(first));
    for (i, c) in chars {
        if !(joins(c) || last == '\u{200d}' && picture(c) && !flag(c) || half && flag(c)) {
            return at + i;
        }
        half = false;
        last = c;
    }
    text.len()
}

/// Where the character that ends at `at` begins. `at` is a boundary; a place
/// inside a character is rounded down to a char boundary first, so use
/// `place` to round an arbitrary byte place onto a boundary. At the start, 0.
///
/// The walk goes back to an anchor that cannot be absorbed into the character
/// before it, then forward with `next`, so the two agree by construction.
pub fn prev(text: &str, at: usize) -> usize {
    let at = text.floor_char_boundary(at.min(text.len()));
    if at == 0 {
        return 0;
    }
    if text[..at].ends_with("\r\n") {
        return at - 2;
    }
    let mut anchor = 0;
    let mut scan = at;
    while scan > 0 {
        let (start, c) = text[..scan].char_indices().next_back().unwrap();
        if alone(c) {
            if scan == at {
                return start;
            }
            anchor = scan;
            break;
        }
        let attached = picture(c) && !flag(c) && text[..start].ends_with('\u{200d}');
        if !joins(c) && !flag(c) && !attached {
            anchor = start;
            break;
        }
        scan = start;
    }
    let mut pos = anchor;
    while pos < at {
        let end = next(text, pos);
        if end >= at {
            return pos;
        }
        pos = end;
    }
    pos
}

/// The boundary at `at`, or the one before it: for truncation and for
/// rounding a caret onto a boundary. Any byte place is accepted.
pub fn place(text: &str, at: usize) -> usize {
    let at = text.floor_char_boundary(at.min(text.len()));
    if at == 0 || at == text.len() {
        return at;
    }
    let from = prev(text, at);
    if next(text, from) == at { at } else { from }
}

/// Every boundary of the text, in order, ending with its length.
pub fn ends(text: &str) -> impl Iterator<Item = usize> + '_ {
    let mut at = 0;
    std::iter::from_fn(move || {
        if at >= text.len() {
            return None;
        }
        at = next(text, at);
        Some(at)
    })
}

/// Remove the last character. False on empty text.
pub fn pop(text: &mut String) -> bool {
    if text.is_empty() {
        return false;
    }
    let at = prev(text, text.len());
    text.truncate(at);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boundaries(text: &str) -> Vec<usize> {
        std::iter::once(0).chain(ends(text)).collect()
    }

    #[test]
    fn backspace_clears_over_spaces_and_breaks() {
        // The reported regression: "a b" and three Backspaces stuck at "a ".
        let mut text = "a b".to_string();
        assert!(pop(&mut text));
        assert_eq!(text, "a ");
        assert!(pop(&mut text));
        assert_eq!(text, "a");
        assert!(pop(&mut text));
        assert_eq!(text, "");
        assert!(!pop(&mut text));
        assert_eq!(prev("a ", 2), 1);
        assert_eq!(prev("a\n", 2), 1);
        assert_eq!(prev("a\r\n", 3), 1);
        assert_eq!(prev("a\r", 2), 1);
        assert_eq!(prev("a\t", 2), 1);
        assert_eq!(boundaries("a  b"), vec![0, 1, 2, 3, 4]);
        assert_eq!(boundaries("\r\n\r\n"), vec![0, 2, 4]);
    }

    #[test]
    fn marks_join_their_base_and_stand_alone_after_a_break() {
        assert_eq!(boundaries("cafe\u{301}"), vec![0, 1, 2, 3, 6]);
        assert_eq!(prev("cafe\u{301}", 6), 3);
        assert_eq!(boundaries("e\u{323}\u{301}"), vec![0, 5]);
        assert_eq!(boundaries("\u{301}"), vec![0, 2]);
        assert_eq!(boundaries("\u{301}\u{302}a"), vec![0, 4, 5]);
        assert_eq!(boundaries(" \u{301}"), vec![0, 1, 3]);
        assert_eq!(boundaries("a\n\u{301}\u{302}"), vec![0, 1, 2, 6]);
        // Japanese: combining dakuten, halfwidth dakuten, an IVS, and the
        // spacing dakuten and ZWSP, which do not join.
        assert_eq!(boundaries("か\u{3099}"), vec![0, 6]);
        assert_eq!(boundaries("ｶ\u{ff9e}"), vec![0, 6]);
        assert_eq!(boundaries("葛\u{e0100}"), vec![0, 7]);
        assert_eq!(boundaries("か\u{309b}"), vec![0, 3, 6]);
        assert_eq!(boundaries("a\u{200b}b"), vec![0, 1, 4, 5]);
        assert_eq!(boundaries("　"), vec![0, 3]);
    }

    #[test]
    fn joined_pictures_flags_and_keycaps_are_one_character() {
        assert_eq!(boundaries("👨\u{200d}👩\u{200d}👧"), vec![0, "👨\u{200d}👩\u{200d}👧".len()]);
        assert_eq!(boundaries("🏳\u{fe0f}\u{200d}🌈"), vec![0, "🏳\u{fe0f}\u{200d}🌈".len()]);
        assert_eq!(boundaries("🏃\u{200d}♂\u{fe0f}"), vec![0, "🏃\u{200d}♂\u{fe0f}".len()]);
        assert_eq!(boundaries("👋🏽"), vec![0, "👋🏽".len()]);
        assert_eq!(boundaries("1\u{fe0f}\u{20e3}"), vec![0, 7]);
        assert_eq!(boundaries("🇯🇵"), vec![0, 8]);
        assert_eq!(boundaries("🇯🇵🇺"), vec![0, 8, 12]);
        assert_eq!(boundaries("🇯🇵🇺🇸"), vec![0, 8, 16]);
        assert_eq!(prev("🇯🇵🇺", 12), 8);
        assert_eq!(prev("🇯🇵🇺🇸", 16), 8);
        // A dangling ZWJ stays with what precedes it; a ZWJ between letters
        // does not pull the next letter in.
        assert_eq!(boundaries("👨\u{200d}"), vec![0, 7]);
        assert_eq!(boundaries("a\u{200d}b"), vec![0, 4, 5]);
        assert_eq!(boundaries("\u{200d}"), vec![0, 3]);
    }

    #[test]
    fn place_rounds_down_and_ends_are_symmetric() {
        assert_eq!(place("", 0), 0);
        assert_eq!(place("ab", 99), 2);
        assert_eq!(place("\r\n", 1), 0);
        assert_eq!(place("cafe\u{301}", 4), 3);
        assert_eq!(place("cafe\u{301}", 5), 3);
        assert_eq!(place("🇯🇵", 4), 0);
        assert_eq!(prev("ab", 0), 0);
        assert_eq!(next("ab", 2), 2);
        for text in ["a b", "cafe\u{301} x", "か\u{3099}き", "👨\u{200d}👩\u{200d}👧!", "🇯🇵🇺🇸🇨", "a\r\nb\n", " \u{301}",
                     "\r\n\u{200d}👨", " \u{200d}👨", "👨\u{200d} \u{200d}👩", "👨\u{200d}🇯🇵", "🇯🇵\u{301}", "🇯🇵\u{fe0f}",
                     "🇯\u{301}🇵", "🇯\u{200d}👨🇵", "\r\r\n", "a\u{200b}\u{301}"] {
            let stops = boundaries(text);
            assert_eq!(stops.last(), Some(&text.len()), "{text:?}");
            for i in 0..=text.len() {
                assert!(stops.contains(&place(text, i)), "{text:?} place {i}");
            }
            for pair in stops.windows(2) {
                assert_eq!(next(text, pair[0]), pair[1], "{text:?}");
                assert_eq!(prev(text, pair[1]), pair[0], "{text:?}");
                assert_eq!(place(text, pair[1]), pair[1], "{text:?}");
            }
        }
    }
}
