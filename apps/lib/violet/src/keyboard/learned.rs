//! What the keyboard has learned from whoever writes here: words that are in no list, which word goes with which, and what it wrote that was taken back.
//!
//! Every application keeps its own (`/data/NAME.kb`, which no other one can read: runtime/open/README.md, Policy), so nothing that was typed in one is ever proposed in another. It is small and has an end: the oldest and
//! rarest goes first. Fields for passwords, codes, addresses and keys teach it nothing (keyboard.rs `thinks`). Settings says "Forget learned words" with a number that goes up (`fp.forgot`): what was learned under
//! another number is dropped as soon as it is read, or while it is in use.
use super::lexicon::typed_as;
use std::path::{Path, PathBuf};

/// So much is kept.
const WORDS: usize = 500;
const PAIRS: usize = 900;
const UNDONE: usize = 100;
/// A word is one after it was written so often. (A mistake nobody mended is written once.)
const SURE: u16 = 2;
/// Longer ones are none.
const LONG: usize = 40;

#[derive(Clone, Debug, Default)]
struct Word {
    word: String,
    often: u16,
    /// When it was written last, counted in words.
    last: u32,
    letters: Vec<u8>,
}
/// One word after another.
#[derive(Clone, Debug)]
struct Pair {
    before: String,
    word: String,
    often: u16,
    last: u32,
}
#[derive(Default, Debug)]
pub struct Learned {
    /// By the alphabet, both.
    words: Vec<Word>,
    pairs: Vec<Pair>,
    /// (typed, written instead)
    undone: Vec<(String, String)>,
    /// How many words were written.
    turn: u32,
    /// How much of it is German, 0 to 1, slowly. None: nobody has written here yet.
    pub lean: Option<f32>,
    /// It is not yet as it lies in its file.
    pub fresh: bool,
    /// Words an application knows, the names of others and the like: nothing of them is kept.
    given: Vec<Word>,
}

/// Where a word stands among those, or would.
fn place(all: &[Word], word: &str) -> Result<usize, usize> {
    all.binary_search_by(|w| w.word.as_str().cmp(word))
}
fn letters(word: &str) -> Vec<u8> {
    word.chars().filter_map(typed_as).flatten().flatten().collect()
}

impl Learned {
    /// How often this word was written that is in no list. (0: once at most.)
    pub fn count(&self, word: &str) -> u16 {
        let given = if place(&self.given, word).is_ok() { SURE } else { 0 };
        (place(&self.words, word).map_or(0, |n| self.words[n].often) + given).saturating_sub(SURE - 1)
    }
    /// All such words, how often each was written, and its letters.
    pub fn words(&self) -> impl Iterator<Item = (&str, u16, &[u8])> {
        self.words.iter().filter(|w| w.often >= SURE).chain(&self.given).map(|w| (w.word.as_str(), (w.often + 1).saturating_sub(SURE).max(1), w.letters.as_slice()))
    }
    pub fn given(&mut self, words: impl IntoIterator<Item = String>) {
        self.given.clear();
        for word in words.into_iter().flat_map(|w| w.split_whitespace().map(String::from).collect::<Vec<_>>()).filter(|w| (2..=LONG).contains(&w.len()) && w.chars().all(|c| typed_as(c).is_some())).take(200) {
            if let Err(n) = place(&self.given, &word) {
                self.given.insert(n, Word { letters: letters(&word), word, ..Word::default() });
            }
        }
    }
    fn paired(&self, before: &str, word: &str) -> Result<usize, usize> {
        self.pairs.binary_search_by(|p| p.before.as_str().cmp(before).then_with(|| p.word.as_str().cmp(word)))
    }
    pub fn pair(&self, before: &str, word: &str) -> u16 {
        self.paired(before, word).map_or(0, |n| self.pairs[n].often)
    }
    pub fn after<'l>(&'l self, before: &'l str) -> impl Iterator<Item = (&'l str, u16)> {
        self.pairs[self.pairs.partition_point(|p| p.before.as_str() < before)..].iter().take_while(move |p| p.before == before).map(|p| (p.word.as_str(), p.often))
    }
    /// `typed` was made `word`, and that was taken back: it is not done again.
    pub fn undone(&self, typed: &str, word: &str) -> bool {
        self.undone.iter().any(|u| u.0.eq_ignore_ascii_case(typed) && u.1.eq_ignore_ascii_case(word))
    }
    /// What was made of it was taken back.
    pub fn stands(&self, typed: &str) -> bool {
        self.undone.iter().any(|u| u.0 == typed)
    }

    /// `word` was written after `before` ("": at the beginning, or after one nobody knows), and stays. `known`: it is in the lists.
    pub fn hears(&mut self, before: &str, word: &str, known: bool) {
        if word.len() > LONG || word.chars().count() < 2 || !word.chars().all(|c| typed_as(c).is_some()) {
            return;
        }
        self.turn += 1;
        self.fresh = true;
        let turn = self.turn;
        if !known {
            let n = place(&self.words, word).unwrap_or_else(|n| {
                self.words.insert(n, Word { word: word.into(), letters: letters(word), ..Word::default() });
                n
            });
            let w = &mut self.words[n];
            (w.often, w.last) = (w.often.saturating_add(1).min(500), turn);
        }
        if !before.is_empty() && before.len() <= LONG {
            let n = self.paired(before, word).unwrap_or_else(|n| {
                self.pairs.insert(n, Pair { before: before.into(), word: word.into(), often: 0, last: 0 });
                n
            });
            let p = &mut self.pairs[n];
            (p.often, p.last) = (p.often.saturating_add(1).min(500), turn);
        }
        self.ends();
    }
    /// It was written on purpose: tapped in quotes, or typed again after it had been changed. It is a word from now on.
    pub fn keeps(&mut self, word: &str) {
        self.hears("", word, false);
        if let Ok(n) = place(&self.words, word) {
            self.words[n].often = self.words[n].often.max(SURE);
        }
    }
    /// What was heard last was taken away again: it was a mistake.
    pub fn unhears(&mut self, before: &str, word: &str) {
        if let Ok(n) = place(&self.words, word) {
            self.words[n].often -= 1;
            if self.words[n].often == 0 {
                self.words.remove(n);
            }
        }
        if let Ok(n) = self.paired(before, word) {
            self.pairs[n].often -= 1;
            if self.pairs[n].often == 0 {
                self.pairs.remove(n);
            }
        }
        self.fresh = true;
    }
    pub fn takes_back(&mut self, typed: &str, word: &str) {
        if !self.undone(typed, word) {
            self.undone.push((typed.into(), word.into()));
            if self.undone.len() > UNDONE {
                self.undone.remove(0);
            }
            self.fresh = true;
        }
    }

    /// What is too much goes: the rarest first, of those the oldest.
    fn ends(&mut self) {
        // (a word counts for less the longer ago it was)
        let turn = self.turn;
        let worth = |often: u16, last: u32| f32::from(often) / (1.0 + turn.saturating_sub(last) as f32 / 400.0);
        fn least(all: impl Iterator<Item = f32>) -> usize {
            all.enumerate().fold((0, f32::MAX), |a, w| if w.1 < a.1 { w } else { a }).0
        }
        if self.words.len() > WORDS {
            self.words.remove(least(self.words.iter().map(|w| worth(w.often, w.last))));
        }
        if self.pairs.len() > PAIRS {
            self.pairs.remove(least(self.pairs.iter().map(|p| worth(p.often, p.last))));
        }
    }

    // ---- where it lies

    /// The file of this program. None: it is not one of the phone's.
    pub fn place() -> Option<PathBuf> {
        if !cfg!(target_env = "musl") {
            return None;
        }
        // (/apps/NAME, or what is in that folder: such a program may write /data/NAME and /data/NAME.*, and Storage takes names of up to sixteen letters)
        let path = std::env::args().next()?;
        let name = path.strip_prefix("/apps/")?.split('/').next().filter(|n| !n.is_empty() && n.len() <= 12)?;
        Some(PathBuf::from(format!("/data/{name}.kb")))
    }
    fn written(&self, forgot: u32) -> String {
        // (how much German: in thousands, and one more; 0: nobody knows)
        let mut out = format!("words 1 {forgot} {} {}\n", self.turn, self.lean.map_or(0, |l| (l * 1000.0) as u32 + 1));
        for w in &self.words {
            out += &format!("w {} {} {}\n", w.often, w.last, w.word);
        }
        for p in &self.pairs {
            out += &format!("p {} {} {} {}\n", p.often, p.last, p.before, p.word);
        }
        for (t, w) in self.undone.iter().filter(|u| !u.0.contains(' ') && !u.1.contains(' ')) {
            out += &format!("u {t} {w}\n");
        }
        out + "end\n"
    }
    fn read(text: &str, forgot: u32) -> Option<Learned> {
        let body = text.strip_suffix("end\n")?;
        let mut lines = body.lines();
        let head: Vec<&str> = lines.next()?.split(' ').collect();
        let [_, "1", number, turn, lean] = head[..] else { return None };
        if number.parse() != Ok(forgot) {
            return None;
        }
        let mut me = Learned { turn: turn.parse().ok()?, lean: lean.parse::<u32>().ok().filter(|l| (1..=1001).contains(l)).map(|l| (l - 1) as f32 / 1000.0), ..Learned::default() };
        for l in lines {
            match l.split(' ').collect::<Vec<_>>()[..] {
                ["w", often, last, word] => {
                    let n = place(&me.words, word).unwrap_or_else(|n| n);
                    me.words.insert(n, Word { word: word.into(), often: often.parse().ok()?, last: last.parse().ok()?, letters: letters(word) });
                }
                ["p", often, last, before, word] => {
                    let n = me.paired(before, word).unwrap_or_else(|n| n);
                    me.pairs.insert(n, Pair { before: before.into(), word: word.into(), often: often.parse().ok()?, last: last.parse().ok()? });
                }
                ["u", typed, word] => me.undone.push((typed.into(), word.into())),
                _ => return None,
            }
        }
        Some(me)
    }
    /// What lies there, if it was learned since `forgot`. What was learned before that goes at once.
    pub fn open(path: &Path, forgot: u32) -> Learned {
        let Ok(text) = std::fs::read_to_string(path) else { return Learned::default() };
        Learned::read(&text, forgot).unwrap_or_else(|| {
            let _ = std::fs::remove_file(path);
            Learned::default()
        })
    }
    pub fn save(&mut self, path: &Path, forgot: u32) {
        if std::mem::take(&mut self.fresh) {
            if let Err(e) = std::fs::write(path, self.written(forgot)) {
                println!("keyboard: what it learned was not kept: {e}");
            }
        }
    }
    /// All of it goes; what the application knows itself stays.
    pub fn forget(&mut self) {
        *self = Learned { given: std::mem::take(&mut self.given), ..Learned::default() };
    }
    pub fn is_empty(&self) -> bool {
        self.words.is_empty() && self.pairs.is_empty() && self.undone.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_is_one_after_it_was_written_twice_and_not_if_it_was_taken_away() {
        let mut l = Learned::default();
        l.hears("", "Kowalczyk", false);
        assert_eq!(l.count("Kowalczyk"), 0, "once may be a mistake");
        l.hears("Herr", "Kowalczyk", false);
        assert_eq!((l.count("Kowalczyk"), l.pair("Herr", "Kowalczyk"), l.words().count()), (1, 1, 1));
        l.unhears("Herr", "Kowalczyk");
        assert_eq!((l.count("Kowalczyk"), l.pair("Herr", "Kowalczyk")), (0, 0));
        l.keeps("Fehmarn");
        assert_eq!(l.count("Fehmarn"), 1, "said on purpose, once is enough");
        // what is no word teaches nothing
        for no in ["x", "a1b2", "me@home", "https://x", &"a".repeat(60)] {
            l.hears("ich", no, false);
            assert_eq!((l.count(no), l.pair("ich", no)), (0, 0), "{no}");
        }
        l.takes_back("hab", "habe");
        assert!(l.undone("hab", "habe") && l.undone("Hab", "Habe") && !l.undone("hab", "halb"));
    }

    #[test]
    fn it_has_an_end_and_what_is_used_stays() {
        let mut l = Learned::default();
        for _ in 0..5 {
            l.hears("ich", "bleibt", false);
        }
        let name = |n: u32| format!("w{}{}{}{}", (b'a' + (n / 676 % 26) as u8) as char, (b'a' + (n / 26 % 26) as u8) as char, (b'a' + (n % 26) as u8) as char, "x");
        for n in 0..3000 {
            l.hears("und", &name(n), false);
        }
        assert!(l.words.len() <= WORDS && l.pairs.len() <= PAIRS);
        assert!(place(&l.words, &name(2999)).is_ok() && place(&l.words, "bleibt").is_ok(), "the newest is there, and what was written often");
        assert!(l.written(0).len() < 60_000, "{}", l.written(0).len());
    }

    #[test]
    fn it_comes_back_as_it_was_and_forgets_when_it_is_told() {
        let dir = std::env::temp_dir().join(format!("violet-kb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("notes.kb");
        let mut l = Learned { lean: Some(0.75), ..Learned::default() };
        for _ in 0..2 {
            l.hears("mit", "Özdemir", false);
        }
        l.takes_back("ate", "are");
        l.save(&path, 3);
        assert!(!l.fresh);
        let again = Learned::open(&path, 3);
        assert_eq!((again.count("Özdemir"), again.pair("mit", "Özdemir"), again.undone("ate", "are"), again.lean), (1, 2, true, Some(0.75)));
        // told to forget: it is gone, from its place as well
        let none = Learned::open(&path, 4);
        assert!(none.is_empty() && !path.exists());
        // half a file is none
        l.fresh = true;
        l.save(&path, 4);
        let text = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, &text[..text.len() / 2]).unwrap();
        assert!(Learned::open(&path, 4).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
