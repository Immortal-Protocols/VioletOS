//! How well the keyboard understands two fast thumbs, counted: a model of them types the lines of tools/words/bench.txt, and the keyboard writes what it writes at each space. Runs as a test, and by itself.
use super::guess::{last_word, At, For, Grid, Mind, Thought};
use super::learned::Learned;
use super::lexicon::{self, typed_as, Lexicon};
use std::fmt::Write;
use std::time::{Duration, Instant};

const LINES: &str = include_str!("../../../../../tools/words/bench.txt");

/// The phone's own keys (keyboard.rs `OWN`): the middle of each letter, in points.
pub fn grid() -> Grid {
    let (key, gap, high) = (29.985, 5.35, 48.5);
    let mut at = [(0.0, 0.0); 26];
    for (row, line) in ["qwertyuiop", "asdfghjkl", "zxcvbnm"].iter().enumerate() {
        let left = (360.0 - line.len() as f32 * key - (line.len() - 1) as f32 * gap) / 2.0;
        for (n, c) in line.bytes().enumerate() {
            at[(c - b'a') as usize] = (left + n as f32 * (key + gap) + key / 2.0, 600.0 + row as f32 * high);
        }
    }
    Grid { at, wide: key + gap, high }
}
/// The middle of the space bar.
const SPACE: (f32, f32) = (180.0, 600.0 + 3.0 * 48.5);

/// Two thumbs. Each comes down around the middle of its key and a little under it; now and then two letters change places, one is left out or comes twice.
struct Thumbs(u64);
impl Thumbs {
    fn any(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
    fn round(&mut self) -> f32 {
        let (a, b) = (self.any().max(1e-7), self.any());
        (-2.0 * a.ln()).sqrt() * (std::f32::consts::TAU * b).cos()
    }
    fn lands(&mut self, on: (f32, f32), wide: f32) -> (f32, f32) {
        (on.0 + 8.2 * wide * self.round(), on.1 + 2.0 + 9.2 * wide * self.round())
    }
    /// The key it is, and where the finger was. None: the space bar.
    fn key(&mut self, g: &Grid, on: (f32, f32), wide: f32) -> (Option<u8>, (f32, f32)) {
        let at = self.lands(on, wide);
        // (the letter whose key is nearest; from half way down to the last row it is the space bar, if that is over it)
        if at.1 > SPACE.1 - g.high / 2.0 && (at.0 - SPACE.0).abs() < 92.0 {
            return (None, at);
        }
        let far = |m: (f32, f32)| (((at.0 - m.0) / g.wide).powi(2) + ((at.1 - m.1) / g.high).powi(2)) as f64;
        let l = (0..26).min_by(|a, b| far(g.at[*a]).total_cmp(&far(g.at[*b]))).unwrap();
        (Some(l as u8), at)
    }
    /// What comes of a word: its letters (small ones) and where the fingers were.
    fn word(&mut self, g: &Grid, word: &str, slips: f32, wide: f32) -> Vec<(char, At)> {
        let mut want: Vec<u8> = word.chars().filter_map(typed_as).flatten().flatten().collect();
        let mut i = 0;
        while i < want.len() {
            let luck = self.any() / slips.max(1e-6);
            if luck < 0.007 && i + 1 < want.len() {
                want.swap(i, i + 1);
                i += 1;
            } else if luck < 0.013 && want.len() > 2 {
                want.remove(i);
                continue;
            } else if luck < 0.017 {
                want.insert(i, want[i]);
                i += 1;
            }
            i += 1;
        }
        want.into_iter().map(|l| match self.key(g, g.at[l as usize], wide) {
            (Some(k), at) => ((b'a' + k) as char, Some(at)),
            (None, at) => (' ', Some(at)),
        }).collect()
    }
}

/// What a space makes of the text: as keyboard.rs does it.
pub fn space(text: &mut String, thought: &Thought) {
    if let Some(s) = &thought.swaps {
        text.truncate(text.len() - s.back);
        text.push_str(&s.word);
    }
    text.push(' ');
}
fn plain(w: &str) -> String {
    w.chars().filter_map(typed_as).flatten().flatten().map(|l| (b'a' + l) as char).collect()
}

#[derive(Default, Clone, Debug)]
pub struct Count {
    pub words: usize,
    /// Right with nothing done: all letters, whatever their dress; and right to the last accent.
    pub typed: usize,
    pub right: usize,
    /// Right letters, and only a large letter or an accent is another.
    pub nearly: usize,
    /// Words typed without a mistake, and those of them that were made another word.
    pub clean: usize,
    pub spoiled: usize,
    /// Keys, without and with what is shown.
    pub keys: usize,
    pub saved: usize,
    pub wrong: Vec<String>,
    pub bad: Vec<String>,
}
impl Count {
    pub fn share(n: usize, of: usize) -> f64 {
        100.0 * n as f64 / of.max(1) as f64
    }
    fn say(&self) -> String {
        format!("{:4} words: typed right {:5.1} %, right after the space {:5.1} % (to the last accent {:5.1} %); of {:4} typed right made wrong {} ({:.2} %); keys saved {:4.1} %", self.words, Self::share(self.typed, self.words),
            Self::share(self.right + self.nearly, self.words), Self::share(self.right, self.words), self.clean, self.spoiled, Self::share(self.spoiled, self.clean), Self::share(self.keys - self.saved.min(self.keys), self.keys))
    }
    fn add(&mut self, o: &Count) {
        for (a, b) in [(&mut self.words, o.words), (&mut self.typed, o.typed), (&mut self.right, o.right), (&mut self.nearly, o.nearly), (&mut self.clean, o.clean), (&mut self.spoiled, o.spoiled), (&mut self.keys, o.keys), (&mut self.saved, o.saved)] {
            *a += b;
        }
        self.wrong.extend(o.wrong.iter().cloned());
        self.bad.extend(o.bad.iter().cloned());
    }
}

/// The words of a line, and what stands behind each.
fn words_of(line: &str) -> Vec<(&str, &str)> {
    line.split_whitespace().map(|w| {
        let end = w.trim_end_matches(['.', ',', '!', '?', ';', ':']).len();
        w.split_at(end)
    }).collect()
}

/// A line, typed. `slips`: how many mistakes, `wide`: how far the fingers miss (1 and 1: fast; 0 and 0.4: with care).
pub fn line(lex: &Lexicon, mind: &mut Mind, learned: &Learned, meant: &str, seed: u64, slips: f32, wide: f32, c: &mut Count) {
    let (g, mut thumbs) = (grid(), Thumbs(seed));
    let mut text = String::new();
    for (word, end) in words_of(meant) {
        let keys = thumbs.word(&g, word, slips, wide);
        let (was, mut trail) = (text.clone(), Vec::new());
        // (a finger for a letter that fell on the space bar writes what stands there so far)
        for (k, at) in &keys {
            if *k == ' ' {
                let t = mind.think(lex, learned, &text, &trail, For::Talk);
                space(&mut text, &t);
                trail.clear();
            } else {
                text.push(*k);
                trail.push(*at);
            }
        }
        let typed: String = keys.iter().map(|k| k.0).collect();
        let t = mind.think(lex, learned, &text, &trail, For::Talk);
        space(&mut text, &t);
        let got = text[was.len()..].trim().to_string();
        c.words += 1;
        let clean = typed == plain(word);
        c.typed += usize::from(clean);
        c.clean += usize::from(clean);
        // (a sentence begins with a large letter, whatever the word; the line has that)
        if got == word {
            c.right += 1;
        } else if plain(&got) == plain(word) {
            c.nearly += 1;
            c.wrong.push(format!("{word} < {typed} = {got}"));
        } else {
            c.wrong.push(format!("{word} < {typed} = {got} !"));
            if clean {
                c.spoiled += 1;
                c.bad.push(format!("{word} = {got}   ({})", was.trim()));
            }
        }
        // from here on it goes as it was meant
        text = format!("{was}{word}{end} ");
        // how many keys it takes with what is shown (typed with care)
        let letters: Vec<char> = plain(word).chars().collect();
        let mut taps = letters.len() + 1;
        let mut so_far = was.clone();
        for n in 0..letters.len() {
            let shown = mind.think(lex, learned, &so_far, &[], For::Talk);
            if shown.swaps.iter().chain(&shown.more).take(if n == 0 { 3 } else { 2 + usize::from(shown.swaps.is_none()) }).any(|s| s.word == word) {
                taps = n + 1;
                break;
            }
            so_far.push(letters[n]);
        }
        c.keys += letters.len() + 1;
        c.saved += taps;
    }
}

/// The lines of one kind: (seen while it was set, only counted).
fn lines(kind: &str, held: bool) -> impl Iterator<Item = &'static str> + '_ {
    let want = if held { format!("+{kind} ") } else { format!("{kind} ") };
    LINES.lines().filter_map(move |l| l.strip_prefix(want.as_str()))
}

/// Lines with their mistakes in them, the first one as the owner typed it on the phone and the others as such mistakes are: how many of their words come out right.
pub fn real(lex: &Lexicon, mind: &mut Mind) -> (usize, usize, Vec<String>) {
    let (mut n, mut right, mut wrong) = (0, 0, Vec::new());
    for l in lines("real", false) {
        let (typed, meant) = l.split_once(" > ").unwrap();
        let mut text = String::new();
        for w in typed.split(' ') {
            text.push_str(w);
            let t = mind.think(lex, &Learned::default(), &text, &[], For::Talk);
            space(&mut text, &t);
        }
        let got = text.trim_end();
        n += meant.split(' ').count();
        right += meant.split(' ').zip(got.split(' ')).filter(|(a, b)| a == b).count();
        if got != meant {
            wrong.push(format!("{typed}  ->  {got}  (meant: {meant})"));
        }
    }
    (n, right, wrong)
}

pub fn measure(lex: &Lexicon, held: bool, slips: f32, wide: f32, times: u64) -> Vec<(&'static str, Count)> {
    let mut mind = Mind::new(grid());
    ["de", "en", "mix", "name", "rare"].map(|kind| {
        let mut c = Count::default();
        for (n, l) in lines(kind, held).enumerate() {
            for t in 0..times {
                line(lex, &mut mind, &Learned::default(), l, 0x9E37_79B9_7F4A_7C15 ^ ((n as u64 + 1) * 7919 + t * 104_729), slips, wide, &mut c);
            }
        }
        (kind, c)
    }).into()
}

/// How long one thought takes: (in the middle, the longest of a hundred), the last letter only.
pub fn speed(lex: &Lexicon) -> (Duration, Duration) {
    let mut mind = Mind::new(grid());
    let learned = Learned::default();
    let mut all = Vec::new();
    for l in lines("de", false).chain(lines("en", false)) {
        let mut text = String::new();
        for c in l.to_lowercase().chars() {
            text.push(c);
            let at = Instant::now();
            std::hint::black_box(mind.think(lex, &learned, &text, &[], For::Talk));
            all.push(at.elapsed());
        }
    }
    all.sort();
    (all[all.len() / 2], all[all.len() * 99 / 100])
}

pub fn report(loud: bool) -> String {
    let mut out = String::new();
    let Some(lex) = lexicon::get() else { return "there are no words".into() };
    let (n, right, wrong) = real(lex, &mut Mind::new(grid()));
    let _ = writeln!(out, "lines with their mistakes in them: {right} of {n} words right");
    wrong.iter().for_each(|w| { let _ = writeln!(out, "    {w}"); });
    for (name, slips, wide) in [("two fast thumbs", 1.0, 1.0), ("with care", 0.0, 0.45)] {
        for held in [false, true] {
            let all = measure(lex, held, slips, wide, if loud { 1 } else { 3 });
            let mut sum = Count::default();
            let _ = writeln!(out, "{name}, {}", if held { "lines only counted" } else { "lines it was set with" });
            for (kind, c) in &all {
                let _ = writeln!(out, "  {kind:4} {}", c.say());
                sum.add(c);
            }
            let _ = writeln!(out, "  all  {}", sum.say());
            if loud && !held {
                for w in &sum.wrong { let _ = writeln!(out, "      {w}"); }
            }
            if !held || wide < 1.0 {
                sum.bad.sort();
                sum.bad.dedup();
                for w in sum.bad.iter().filter(|_| !held) { let _ = writeln!(out, "      MADE WRONG {w}"); }
            }
        }
    }
    let (mid, most) = speed(lex);
    let _ = writeln!(out, "one thought: {mid:?} in the middle, 1 in 100 longer than {most:?}");
    let _ = last_word("");
    out
}

/// One line for whoever sets the numbers in guess.rs: only of the lines that are there for that.
pub fn tune(lex: &Lexicon) -> String {
    let sum = |slips: f32, wide: f32, times: u64| measure(lex, false, slips, wide, times).into_iter().fold(Count::default(), |mut a, (_, c)| { a.add(&c); a });
    let (fast, wild, care) = (sum(1.0, 1.0, 4), sum(1.6, 1.25, 2), sum(0.0, 0.45, 2));
    let share = |c: &Count| (Count::share(c.right + c.nearly, c.words), Count::share(c.right, c.words), Count::share(c.spoiled, c.clean));
    let (f, w, c) = (share(&fast), share(&wild), share(&care));
    // (a word made wrong that was right weighs as much as eight that stay wrong)
    let all = f.0 + 0.5 * f.1 + 0.5 * w.0 + c.1 - 4.0 * (f.2 + c.2) - 2.0 * w.2;
    format!("{all:7.2}  fast {:.2} {:.2} spoiled {:.2} | wild {:.2} {:.2} spoiled {:.2} | care {:.2} {:.2} spoiled {:.2}", f.0, f.1, f.2, w.0, w.1, w.2, c.0, c.1, c.2)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lex() -> &'static Lexicon {
        lexicon::get().expect("apps/lib/violet/words/words.bin: python3 tools/build_words.py")
    }

    /// The owner, 28 December, on the phone: "leandef geht navh hajsd", and meant "Leander geht nach Hause".
    #[test]
    fn what_the_owner_typed_comes_out_right() {
        let mut mind = Mind::new(grid());
        let mut text = String::new();
        for w in ["leandef", "geht", "navh", "hajsd"] {
            text.push_str(w);
            let t = mind.think(lex(), &Learned::default(), &text, &[], For::Talk);
            space(&mut text, &t);
        }
        assert_eq!(text, "Leander geht nach Hause ");
        let (n, right, wrong) = real(lex(), &mut mind);
        assert!(right * 100 >= n * 94, "{right} of {n}: {wrong:#?}");
    }

    /// Of a hundred words two fast thumbs type about 77 right; right after the space are 95 of the lines nothing was ever set with, and of a thousand that were typed right at most five are made another word. (KEYBOARD_BENCH=FILE writes all of the count there.)
    #[test]
    fn of_a_hundred_words_typed_fast_ninety_five_are_right_after_the_space_and_what_was_right_stays() {
        for (slips, wide, least) in [(1.0, 1.0, 95.0), (0.0, 0.45, 99.4)] {
            let mut sum = Count::default();
            measure(lex(), true, slips, wide, 1).iter().for_each(|(_, c)| sum.add(c));
            assert!(sum.words > 800, "{}", sum.words);
            assert!(Count::share(sum.right + sum.nearly, sum.words) >= least, "{}", sum.say());
            assert!(Count::share(sum.spoiled, sum.clean) <= 0.5, "{}\n{:?}", sum.say(), sum.bad);
        }
        if let Ok(to) = std::env::var("KEYBOARD_BENCH") {
            std::fs::write(to, report(false)).unwrap();
        }
    }

    /// Numbers, addresses, links, code, names with an @, words with a large letter inside: they stay as they are.
    #[test]
    fn what_is_no_word_is_left_alone() {
        let mut mind = Mind::new(grid());
        for text in ["12.5", "a1", "me@hom", "www.exampl", "https://violt", "foo_ba", "/apps/not", "@leandr", "#schoen", "iPhne", "x=y", "C:\\dat", "8kg", "v26", "let mut ab.lenn"] {
            let t = mind.think(lex(), &Learned::default(), text, &[], For::Talk);
            assert_eq!(t.swaps, None, "{text}: {t:?}");
        }
    }

    #[test]
    fn capitals_umlauts_and_apostrophes_come_by_themselves() {
        let mut mind = Mind::new(grid());
        for (typed, meant) in [
            ("das haus", "Das Haus"), ("ich gehe nach hause", "Ich gehe nach Hause"), ("fur dich", "Für dich"), ("das ist sehr schon", "Das ist sehr schön"), ("das weiss ich", "Das weiß ich"), ("ich dont know", "Ich don't know"),
            ("i dont know", "I don't know"), ("we cant wait", "We can't wait"), ("am montag", "Am Montag"), ("on monday", "On Monday"), ("leander und anna", "Leander und Anna"), ("die strasse ist gross", "Die Straße ist groß"),
            ("ich hatte gerne tee", "Ich hatte gerne Tee"), ("der haustürschlüssel", "Der Haustürschlüssel"), ("Das wochenende. ich komme", "Das Wochenende. Ich komme"), ("and i think", "And I think"),
        ] {
            let mut text = String::new();
            for w in typed.split(' ') {
                let word = w.trim_end_matches('.');
                text.push_str(word);
                let t = mind.think(lex(), &Learned::default(), &text, &[], For::Talk);
                space(&mut text, &t);
                if w.ends_with('.') {
                    text.insert(text.len() - 1, '.');
                }
            }
            assert_eq!(text.trim_end(), meant);
        }
    }

    /// No word is proposed that nobody wants to read on their own keyboard; whoever writes one is not corrected.
    #[test]
    fn some_words_are_known_and_never_proposed() {
        let mut mind = Mind::new(grid());
        let never = ["shit", "fuck", "arsch", "fick", "bitch", "scheiße"];
        for word in never {
            for n in 1..word.chars().count() {
                let part: String = word.chars().take(n).collect();
                let t = mind.think(lex(), &Learned::default(), &part, &[], For::Careful);
                assert!(t.swaps.iter().chain(&t.more).all(|s| !never.contains(&s.word.to_lowercase().as_str())), "{part}: {t:?}");
            }
        }
        for word in ["shit", "fuck", "Arsch"] {
            assert_eq!(mind.think(lex(), &Learned::default(), &format!("so ein {word}"), &[], For::Talk).swaps, None, "{word}");
        }
        let fuel = mind.think(lex(), &Learned::default(), "what the fuvk", &[], For::Talk);
        assert!(fuel.swaps.iter().chain(&fuel.more).all(|s| !s.word.contains("fuck")), "{fuel:?}");
    }

    /// A word that was learned is one: it is not corrected, it is completed, and it is what a mistake in it is made into.
    #[test]
    fn a_word_it_has_learned_is_a_word() {
        let mut mind = Mind::new(grid());
        let mut l = Learned::default();
        let swap = |mind: &mut Mind, l: &Learned, text: &str| mind.think(lex(), l, text, &[], For::Talk).swaps.map(|s| s.word);
        l.keeps("Mogli");
        assert_eq!(swap(&mut mind, &l, "Das ist mogli").as_deref(), Some("Mogli"));
        assert_eq!(swap(&mut mind, &l, "Das ist Mogli"), None);
        assert_eq!(swap(&mut mind, &l, "Das ist mofli").as_deref(), Some("Mogli"));
        let t = mind.think(lex(), &l, "Das ist mog", &[], For::Talk);
        assert!(t.more.iter().chain(&t.swaps).any(|s| s.word == "Mogli"), "{t:?}");
        // what was taken back is not done again
        assert_eq!(swap(&mut mind, &l, "ich gehe navh").as_deref(), Some("nach"));
        l.takes_back("navh", "nach");
        assert_ne!(swap(&mut mind, &l, "ich gehe navh").as_deref(), Some("nach"));
    }

    /// What may come next, after a word and at the beginning; in the language that is being written.
    #[test]
    fn the_next_word_goes_with_what_was_written() {
        let mut mind = Mind::new(grid());
        for (text, one_of) in [("Guten ", &["Morgen", "Tag", "Abend"][..]), ("Ich gehe nach ", &["Hause"]), ("Happy ", &["birthday"]), ("Thank ", &["you"]), ("", &["Ich", "I", "Hallo", "Hey"])] {
            let t = mind.think(lex(), &Learned::default(), text, &[], For::Talk);
            assert!(t.more.iter().any(|s| one_of.contains(&s.word.as_str())) && t.swaps.is_none(), "{text:?}: {t:?}");
        }
    }

    /// All that is thought about one letter takes a millisecond of the Mac at most, for a word of any length and with all it can have learned. (Measured in the middle of a hundred: other tests run beside this one.)
    #[test]
    fn a_letter_takes_no_time() {
        let mut mind = Mind::new(grid());
        let mut l = Learned::default();
        for n in 0..500u32 {
            let w: String = (0..7).map(|i| (b'a' + ((n * 7 + i * i * 13 + n / 26) % 26) as u8) as char).collect();
            l.keeps(&w);
        }
        for text in ["ich habe die schreibtischsch", "we have an intern", "g"] {
            let mut all: Vec<Duration> = (0..60).map(|n| {
                // (one letter back and one on again: that is what a key costs)
                mind.think(lex(), &l, &text[..text.len() - 1], &[], For::Talk);
                let _ = n;
                let at = Instant::now();
                std::hint::black_box(mind.think(lex(), &l, text, &[], For::Talk));
                at.elapsed()
            }).collect();
            all.sort();
            assert!(all[all.len() / 2] < Duration::from_millis(if cfg!(debug_assertions) { 40 } else { 3 }), "{text}: {:?}", all[all.len() / 2]);
        }
    }

    #[test]
    fn the_file_is_what_its_makers_say() {
        let l = lex();
        let words = l.size();
        assert!((55_000..65_000).contains(&words), "{words}");
        // (it is carried by the image, and by the source the Mac has: small)
        assert!(std::fs::metadata(concat!(env!("CARGO_MANIFEST_DIR"), "/words/words.bin")).unwrap().len() < 600_000);
        // every word is found by what is typed for it, and is written as the lists have it
        for id in (0..words as u16).step_by(37) {
            let text = l.text(id);
            let letters: Vec<u8> = text.chars().filter_map(typed_as).flatten().flatten().collect();
            let node = l.walk(letters.into_iter()).unwrap_or_else(|| panic!("{text}"));
            assert!(l.words(node).any(|w| w.0 == id), "{text}");
        }
        for (word, class) in [("Haustür", 2), ("schön", 5), ("Straße", 2), ("don't", 0), ("iPhone", 18), ("Müßiggang", 99), ("Österreich", 18), ("weiß", 0)] {
            let node = l.walk(word.chars().filter_map(typed_as).flatten().flatten());
            let found = node.and_then(|n| l.words(n).find(|w| l.text(w.0) == word));
            assert_eq!(found.is_some(), class != 99, "{word}");
        }
    }
}
