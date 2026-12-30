//! Letters, words and paragraphs of a text, by the places between them (bytes). A letter is what one sees as one: an accent goes with
//! its letter, and a face of seven signs is a single one.
use std::ops::Range;

/// What goes with the letter before it: accents, the tone of a skin, what makes one picture out of several.
fn joins(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{483}'..='\u{489}' | '\u{591}'..='\u{5bd}' | '\u{610}'..='\u{61a}' | '\u{64b}'..='\u{65f}' | '\u{93c}' | '\u{93e}'..='\u{94d}'
        | '\u{e31}' | '\u{e34}'..='\u{e3a}' | '\u{e47}'..='\u{e4e}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}' | '\u{200d}' | '\u{20d0}'..='\u{20ff}' | '\u{3099}' | '\u{309a}'
        | '\u{fe00}'..='\u{fe0f}' | '\u{fe20}'..='\u{fe2f}' | '\u{1f3fb}'..='\u{1f3ff}' | '\u{e0020}'..='\u{e007f}')
}
/// Half of a flag.
fn flag(c: char) -> bool {
    matches!(c, '\u{1f1e6}'..='\u{1f1ff}')
}
/// It can be joined to the picture before it.
fn picture(c: char) -> bool {
    matches!(c, '\u{2190}'..='\u{2bff}' | '\u{1f000}'..='\u{1faff}')
}

/// Where the letter that begins at `at` ends.
pub fn next(text: &str, at: usize) -> usize {
    let mut chars = text[at..].char_indices();
    let Some((_, first)) = chars.next() else { return at };
    let (mut last, mut half) = (first, flag(first));
    for (i, c) in chars {
        if !(joins(c) || last == '\u{200d}' && picture(c) || half && flag(c) || last == '\r' && c == '\n') {
            return at + i;
        }
        half &= !flag(c);
        last = c;
    }
    text.len()
}
/// Where the letter that ends at `at` begins.
pub fn prev(text: &str, at: usize) -> usize {
    // (from a space on: nothing is joined over one)
    let mut from = text[..at].char_indices().rev().skip(1).find(|(_, c)| c.is_whitespace()).map_or(0, |(i, _)| i);
    while from < at {
        let end = next(text, from);
        if end >= at {
            break;
        }
        from = end;
    }
    from
}
/// The place between two letters that is `at`, or the one before it.
pub fn place(text: &str, at: usize) -> usize {
    let mut at = at.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    let from = prev(text, at);
    if next(text, from) == at { at } else { from }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Letter,
    /// A sign that is a word by itself.
    Alone,
    Space,
    Break,
    Other(char),
}
fn kind(letter: &str) -> Option<Kind> {
    let c = letter.chars().next()?;
    Some(match c {
        '\n' | '\r' => Kind::Break,
        _ if c.is_whitespace() => Kind::Space,
        '\u{3400}'..='\u{9fff}' | '\u{20000}'..='\u{3ffff}' => Kind::Alone,
        _ if letter.chars().any(|c| picture(c) || flag(c) || c == '\u{20e3}') => Kind::Alone,
        _ if c.is_alphanumeric() || c == '_' || joins(c) => Kind::Letter,
        _ => Kind::Other(c),
    })
}
fn after(text: &str, at: usize) -> &str {
    &text[at..next(text, at)]
}
fn before(text: &str, at: usize) -> &str {
    &text[prev(text, at)..at]
}
/// The letter that begins at `at` belongs to a word: it is one, or it stands between two that hold it (don’t, 3.14, 12:30).
fn of_word(text: &str, at: usize) -> bool {
    let end = next(text, at);
    let sides = |yes: fn(char) -> bool| {
        let (l, r) = (before(text, at), after(text, end));
        [l, r].iter().all(|s| kind(s) == Some(Kind::Letter) && s.chars().next().is_some_and(yes))
    };
    match kind(&text[at..end]) {
        Some(Kind::Letter) => true,
        Some(Kind::Other('\'' | '’' | '.')) => sides(char::is_alphanumeric),
        Some(Kind::Other(',' | ':')) => sides(char::is_numeric),
        _ => false,
    }
}
/// A web address or one for mail, taken as a whole.
fn address(word: &str) -> bool {
    let host = |s: &str| s.split_once('.').is_some_and(|(a, b)| !a.is_empty() && b.len() >= 2) && s.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '-')) && s.chars().any(char::is_alphabetic);
    word.contains("://") || word.starts_with("www.") || word.split_once('@').is_some_and(|(a, b)| !a.is_empty() && host(b)) || word.split_once('/').is_some_and(|(a, _)| host(a))
}

/// The word at a place. Letters and figures, with an apostrophe or a point between them; a hyphen ends it. An address is one, a picture is
/// one, and so is a row of the same sign. Between words it is the nearer one of the line; in an empty line nothing.
pub fn word(text: &str, at: usize) -> Range<usize> {
    let at = place(text, at);
    let blank = |k: Option<Kind>| matches!(k, None | Some(Kind::Space | Kind::Break));
    let (left, right) = (kind(before(text, at)), kind(after(text, at)));
    // the letter that is meant: the one after the place; at the end of a word the last one of it
    let ends = left == Some(Kind::Letter) && !(right == Some(Kind::Letter) || of_word(text, at));
    let from = if !blank(right) && !ends {
        at
    } else if !blank(left) {
        prev(text, at)
    } else {
        let line = paragraph(text, at);
        let a = text[line.start..at].trim_end().len() + line.start;
        let b = line.end - text[at..line.end].trim_start().len();
        return match (a > line.start, b < line.end) {
            (true, true) if b - at < at - a => word(text, b),
            (true, _) => word(text, a),
            (false, true) => word(text, b),
            _ => line.start..line.end,
        };
    };
    word_of(text, from)
}
/// The letter a finger means that is on the one at `at`: a sign that ends a word or begins one is narrower than any finger, and the word is meant that it stands at. (Two taps at the end of a line took
/// its full stop.)
pub fn meant(text: &str, at: usize) -> usize {
    let (sign, end) = (after(text, at), next(text, at));
    let letter = |s: &str| kind(s) == Some(Kind::Letter);
    if of_word(text, at) {
        at
    } else if matches!(sign, "." | "," | ";" | ":" | "!" | "?" | "…" | ")" | "]" | "}" | "”" | "’" | "\"" | "'") && letter(before(text, at)) {
        prev(text, at)
    } else if matches!(sign, "(" | "[" | "{" | "“" | "‘" | "\"" | "'") && letter(after(text, end)) {
        end
    } else {
        at
    }
}
/// The word the letter is in that begins at `from`. None for a space and an end of a line.
pub fn word_on(text: &str, from: usize) -> Option<Range<usize>> {
    (!matches!(kind(after(text, from)), None | Some(Kind::Space | Kind::Break))).then(|| word_of(text, from))
}
fn word_of(text: &str, from: usize) -> Range<usize> {
    let token = text[..from].rfind(char::is_whitespace).map_or(0, |i| i + text[i..].chars().next().map_or(1, char::len_utf8))..text[from..].find(char::is_whitespace).map_or(text.len(), |i| from + i);
    let whole = &text[token.clone()];
    let bare = whole.trim_start_matches(['(', '[', '<', '"', '\'', '“', '‘']).trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '>', '"', '\'', '”', '’']);
    if address(bare) {
        let start = token.start + (bare.as_ptr() as usize - whole.as_ptr() as usize);
        return start..start + bare.len();
    }
    let (mut a, mut b) = (from, next(text, from));
    let (own, letters) = (kind(&text[a..b]), of_word(text, from));
    let same = |x: usize| if letters { of_word(text, x) } else { matches!(own, Some(Kind::Other(_))) && kind(after(text, x)) == own };
    while a > 0 && same(prev(text, a)) {
        a = prev(text, a);
    }
    while b < text.len() && same(b) {
        b = next(text, b);
    }
    a..b
}

/// All between two ends of a line, without them.
pub fn paragraph(text: &str, at: usize) -> Range<usize> {
    let at = place(text, at);
    text[..at].rfind('\n').map_or(0, |i| i + 1)..text[at..].find('\n').map_or(text.len(), |i| at + i)
}

/// Whether an edge of a word lies on the way from one place to another (the place one comes to counts, the one one leaves does not).
pub fn passes(text: &str, from: usize, to: usize) -> bool {
    let (low, high) = (from.min(to), from.max(to));
    let mut at = place(text, low);
    while at <= high {
        let here = at != from && kind(before(text, at)).map(is_letter) != kind(after(text, at)).map(is_letter);
        if here {
            return true;
        }
        let further = next(text, at);
        if further == at {
            break;
        }
        at = further;
    }
    false
}
fn is_letter(k: Kind) -> bool {
    k == Kind::Letter
}

/// Where a tap puts the caret whose finger means the place `at`: to an end of the word it touches. Its beginning within the first letter,
/// else its end; beside words where it is.
pub fn landing(text: &str, at: usize) -> usize {
    let at = place(text, at);
    let w = word(text, at);
    if at <= w.start || at >= w.end {
        at
    } else if next(text, w.start) >= at {
        w.start
    } else {
        w.end
    }
}

/// A word that is put between others gets the room it needs: whether a space has to stand before it, and after it. Inside a word none.
pub fn room(before_it: &str, put: &str, after_it: &str) -> (bool, bool) {
    let letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    let (l, r) = (before_it.chars().next_back(), after_it.chars().next());
    if letter(l) && letter(r) {
        return (false, false);
    }
    let ends = |c: Option<char>| letter(c) || matches!(c, Some('.' | ',' | ';' | ':' | '!' | '?' | ')' | '”' | '’' | '"'));
    (ends(l) && letter(put.chars().next()), letter(r) && letter(put.chars().next_back()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str, what: &str) -> usize {
        text.find(what).unwrap()
    }
    fn taken<'a>(text: &'a str, what: &str) -> &'a str {
        &text[word(text, at(text, what))]
    }

    #[test]
    fn a_letter_is_what_one_sees_as_one() {
        for whole in ["a", "ä", "e\u{301}", "👍", "👍🏽", "👨‍👩‍👧‍👦", "🇩🇪", "❤️", "1️⃣", "\r\n", "🏴\u{e0067}\u{e0062}\u{e007f}", "が"] {
            let text = format!("x{whole}y");
            assert_eq!((next(&text, 1), prev(&text, 1 + whole.len())), (1 + whole.len(), 1), "{whole:?}");
            for inside in 1..1 + whole.len() {
                assert_eq!(place(&text, inside), 1, "{whole:?} is not opened");
            }
            assert_eq!(place(&text, 1 + whole.len()), 1 + whole.len());
        }
        // two flags are two, though all four halves stand side by side; and two faces are two
        assert_eq!((next("🇩🇪🇫🇷", 0), prev("🇩🇪🇫🇷", 16), next("👍👍", 0)), (8, 8, 4));
        assert_eq!((next("", 0), prev("", 0), place("", 9), next("a", 1)), (0, 0, 0, 1));
    }

    #[test]
    fn a_word_as_a_finger_takes_it() {
        let t = "It’s a well-known fact, isn't it? The one-eyed cat (Tom) paid 3.14, at 12:30.";
        for (on, want) in [("s a", "It’s"), ("ell", "well"), ("nown", "known"), ("n't", "isn't"), ("eyed", "eyed"), ("om)", "Tom"), (".14", "3.14"), ("30", "12:30"), ("act", "fact")] {
            assert_eq!(taken(t, on), want, "{on}");
        }
        // its end belongs to it, what stands after it does not
        assert_eq!((&t[word(t, at(t, ",") )], taken(t, "(")), ("fact", "("));
        assert_eq!((taken("Well … then", "…"), &"no---yes"[word("no---yes", 3)], taken("a & b", "&")), ("…", "---", "&"));
        // a picture is a word, whatever stands beside it
        for face in ["👨‍👩‍👧‍👦", "👍🏽", "🇩🇪", "❤️"] {
            let t = format!("so{face}{face} good");
            assert_eq!(&t[word(&t, 2)], "so", "at its end it is still the word before");
            assert_eq!(&t[word(&t, 2 + face.len())], face);
            assert_eq!(word_on(&t, 2), Some(2..2 + face.len()), "and a finger on it means it");
        }
        assert_eq!((word_on("a b", 1), word_on("a", 1), word_on("a\n", 1), word_on("don’t", 3)), (None, None, None, Some(0..7)));
        assert_eq!(taken("日本語", "本"), "本");
        assert_eq!(taken("Übergröße, naïve", "größe"), "Übergröße");
    }

    #[test]
    fn a_finger_on_a_sign_beside_a_word_means_the_word() {
        let t = "Go home. (Tom said “no”) … well-known, 3.14!";
        for (on, want) in [(". (", "home"), ("(T", "Tom"), ("“", "no"), ("”", "no"), ("…", "…"), ("-", "-"), (", 3", "known"), (".14", "3.14"), ("!", "3.14"), ("ome", "home")] {
            let at = meant(t, at(t, on));
            assert_eq!(&t[word_on(t, at).unwrap()], want, "{on}");
        }
        // (of two signs beside each other the first one is at the word)
        assert_eq!((meant("a.)", 2), meant("", 0), meant(".", 0)), (2, 0, 0));
    }

    #[test]
    fn an_edge_of_a_word_is_passed_or_not() {
        let t = "one two";
        assert_eq!([passes(t, 0, 2), passes(t, 0, 3), passes(t, 3, 3), passes(t, 3, 4), passes(t, 4, 5), passes(t, 5, 4), passes(t, 7, 5), passes(t, 7, 0)], [false, true, false, true, false, true, false, true]);
        assert!(!passes("👨‍👩‍👧‍👦👍🏽", 0, 25) && passes("so 👍🏽 it", 3, 2));
    }

    #[test]
    fn an_address_is_one_word_without_what_ends_the_sentence() {
        let t = "Look at www.violet.example/one. Or (https://a.b/c?d=e-f), or mara@quay.example! Not and/or, nor 1/2.";
        for (on, want) in [("violet", "www.violet.example/one"), ("d=e", "https://a.b/c?d=e-f"), ("quay", "mara@quay.example"), ("or,", "or"), ("and", "and")] {
            assert_eq!(taken(t, on), want);
        }
        assert_eq!(taken("github.com/Leanderlorenzo/violet", "lorenzo"), "github.com/Leanderlorenzo/violet");
    }

    #[test]
    fn between_words_it_is_the_nearer_one_and_in_an_empty_line_nothing() {
        let t = "one    two\n\n   \nthree ";
        assert_eq!((&t[word(t, 4)], &t[word(t, 6)], &t[word(t, 5)]), ("one", "two", "one"));
        assert_eq!((word(t, 11), word(t, 13)), (11..11, 12..15), "an empty line, and one of spaces");
        assert_eq!((&t[word(t, t.len())], word("", 0), &"  a"[word("  a", 0)]), ("three", 0..0, "a"));
        assert_eq!((paragraph(t, 3), paragraph(t, 10), paragraph(t, 11), paragraph(t, t.len())), (0..10, 0..10, 11..11, 16..22));
    }

    #[test]
    fn a_tap_puts_the_caret_to_an_end_of_the_word() {
        let t = "A second paragraph, with 👍🏽 it";
        let w = at(t, "paragraph");
        assert_eq!([w, w + 1, w + 2, w + 5, w + 9].map(|p| landing(t, p)), [w, w, w + 9, w + 9, w + 9]);
        assert_eq!((landing(t, 8), landing(t, 1), landing(t, t.len())), (8, 1, t.len()));
        assert_eq!((landing("", 0), landing("a", 1), landing("ab", 1)), (0, 1, 0));
    }

    #[test]
    fn what_is_put_between_words_gets_its_room() {
        assert_eq!((room("top edge", "the one", ""), room("", "the one", "top"), room("a ", "b", " c")), ((true, false), (false, true), (false, false)));
        assert_eq!((room("re", "ad", "ing"), room("Yes.", "No", ""), room("(", "a", ")"), room("a", "!", "")), ((false, false), (true, false), (false, false), (false, false)));
    }
}
