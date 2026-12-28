//! Dictating: what is said becomes a message in the field, after what was written there. The Mac turns the sound into words and
//! sends them as they come, all of them each time; the last ones can still change. Whatever ends it, no word that stood there is
//! ever lost: a second touch, the key that sends, a key of the keyboard, another application, a Mac that goes away.
//!
//! (476 of the canvas, 26 December, the owner: "the dictation is not really consistent yet".) What one dictates is one thing to whoever speaks. To the Mac it may be
//! several parts, one after the other, and everything here is about what can go wrong between them:
//!
//! - **Before the Mac hears** the sound is kept, half a minute of it, and it is told that nobody speaks any more only when it has had all of that. (A stop that came
//!   before the Mac was ready made it write down nothing at all.)
//! - **The last words**: the microphone stays open for a moment after the touch, and the Mac has nearly three seconds to understand them.
//! - **After a silence** the Mac's recogniser can begin its text anew, and what it said before is gone from it. Such a text goes on from what stood there.
//! - **A Mac that ends it by itself**, after a minute and a half or because it heard nothing for a while, gets the next part, with the sound it had not come to. So
//!   nobody has to notice: a part that has become long is ended at the next silence already.
//! - **A Mac that goes away** has some seconds to come back; the sound is kept for it.
//! - **A second start** while the last words are on their way does not take them away: they come first, and what is said meanwhile after them.
//! - **Somebody who types** goes on at once, and the words that were still on their way come in at their place (`Late`).
//!
//! This file only knows what is said and when; faceplate.rs sends what it says is to be sent.
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// 16 kHz, 16 bits.
const SECOND: usize = 32_000;
/// What is said before the Mac hears is kept for it, so much of it. It goes in pieces of this size.
const EARLY: usize = 30 * SECOND;
const PIECE: usize = SECOND;
/// The microphone stays open for so long after the touch that ends it: the last word is not over when the finger comes down.
const TAIL: Duration = Duration::from_millis(260);
/// The Mac answers a start within this, and is back within this.
const OPENS: Duration = Duration::from_secs(8);
/// It has the last words after so long, or never. (Violet Agent 1.4.12 waits two seconds for its recogniser.) If nothing comes it is told once more in between.
const LAST: Duration = Duration::from_millis(2_800);
const AGAIN: Duration = Duration::from_millis(1_000);
/// A part that is this old ends at the next silence, and at this age whatever is said: a Mac from before December 2026 ends it by itself after 90 s, in the middle of
/// a word.
const LONG: Duration = Duration::from_secs(55);
const LONGEST: Duration = Duration::from_secs(84);
const SILENCE: Duration = Duration::from_millis(450);
/// Nobody speaks: no sample is louder than this.
const QUIET: u16 = 700;
/// After so long without a new word a text that has little of the old one is a new beginning.
const PAUSE: Duration = Duration::from_millis(700);
/// The sound of the last moments, which the Mac may not have come to: what was said so shortly before its last word is in that.
const HEARD_BY: Duration = Duration::from_millis(500);
/// It is that much at the most, whatever the Mac says.
const UNHEARD: Duration = Duration::from_secs(6);
/// So many parts in a row may end with nothing before it is said that it does not work.
const IN_VAIN: u8 = 3;

/// Something the Mac is to be told of a part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tell {
    Start(u32),
    Sound(u32, Vec<u8>),
    /// Nobody speaks any more; true: once more, on every way there is.
    Finish(u32, bool),
    Cancel(u32),
}

/// What becomes of a dictation.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Now {
    GoesOn,
    /// What is there is all of it.
    Take,
    /// It cannot go on: what is there stays, and this is why.
    Broke(&'static str),
}
pub const SILENT: &str = "Your Mac does not write it down. Try again.";
pub const GONE: &str = "Your Mac went away.";

/// How far the Mac is with a part.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Part {
    /// It has to be asked, as soon as it is there.
    Waits,
    Asked,
    Hears,
    /// It has all of the sound, and may still have words.
    Ends,
}

pub struct Dictation {
    pub token: u32,
    /// The Mac has heard something of it, or does.
    pub ready: bool,
    /// Nobody listens any more; the last words may still come.
    pub finishing: bool,
    /// All that was understood so far, and since when it has not changed.
    pub heard: String,
    pub changed: Instant,
    /// It goes as a message as soon as its last word is there.
    pub sends: bool,
    /// Since when nobody listens any more.
    pub ended: Option<Instant>,
    // ---- the part that goes on
    part: Part,
    since: Instant,
    /// What the parts before said; what of this one the recogniser has left behind; what it says now.
    before: String,
    settled: String,
    says: String,
    /// Sound it is still to have; and the last of what it had, since its last word.
    waits: Vec<u8>,
    had: VecDeque<(Instant, Vec<u8>)>,
    /// The part began with sound the one before may have understood already.
    twice: bool,
    quiet: Option<Instant>,
    again: bool,
    in_vain: u8,
}

#[cfg(test)]
thread_local!(pub static CLOCK: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) });
/// The moment it is. (The tests have a clock of their own.)
pub fn now() -> Instant {
    #[cfg(test)]
    if let Some(at) = CLOCK.get() {
        return at;
    }
    Instant::now()
}

impl Dictation {
    pub fn new(token: u32, now: Instant) -> Dictation {
        Dictation {
            token,
            ready: false,
            finishing: false,
            heard: String::new(),
            changed: now,
            sends: false,
            ended: None,
            part: Part::Waits,
            since: now,
            before: String::new(),
            settled: String::new(),
            says: String::new(),
            waits: Vec::new(),
            had: VecDeque::new(),
            twice: false,
            quiet: None,
            again: false,
            in_vain: 0,
        }
    }
    /// One the Mac hears already, with what it has understood so far (for pictures, and for tests).
    #[cfg(any(test, target_os = "macos"))]
    pub fn under_way(token: u32, heard: &str, now: Instant) -> Dictation {
        let mut d = Dictation::new(token, now);
        d.step(true, now, || token);
        d.opens(now);
        d.hears(heard, false, now);
        d
    }
    /// The microphone is to be open: nobody has ended it, or only just.
    pub fn listens(&self, now: Instant) -> bool {
        self.ended.is_none_or(|at| now.saturating_duration_since(at) < TAIL)
    }
    /// Sound from the microphone, its loudest sample `loud`: what the Mac is to have of it now.
    pub fn sound(&mut self, pcm: Vec<u8>, loud: u16, now: Instant) -> Option<Tell> {
        if !self.listens(now) {
            return None;
        }
        if loud > QUIET {
            self.quiet = None;
        } else {
            self.quiet.get_or_insert(now);
        }
        if self.part == Part::Hears {
            self.keep(&pcm, now);
            return Some(Tell::Sound(self.token, pcm));
        }
        self.waits.extend(pcm);
        let over = self.waits.len().saturating_sub(EARLY);
        self.waits.drain(..over);
        None
    }
    fn keep(&mut self, pcm: &[u8], now: Instant) {
        self.had.push_back((now, pcm.to_vec()));
        while self.had.front().is_some_and(|h| now.saturating_duration_since(h.0) > UNHEARD) {
            self.had.pop_front();
        }
    }
    /// Nobody listens any more.
    pub fn finish(&mut self, now: Instant) {
        self.finishing = true;
        self.ended.get_or_insert(now);
    }
    /// The microphone was touched again before the last word was there: it goes on, and that word comes first.
    pub fn goes_on(&mut self) {
        (self.finishing, self.ended, self.sends, self.quiet) = (false, None, false, None);
    }
    /// The Mac hears: what was said until now goes to it.
    pub fn opens(&mut self, now: Instant) -> Vec<Tell> {
        if self.part != Part::Asked {
            return Vec::new();
        }
        (self.part, self.since, self.ready) = (Part::Hears, now, true);
        let sound = std::mem::take(&mut self.waits);
        sound.chunks(PIECE).for_each(|piece| self.keep(piece, now));
        sound.chunks(PIECE).map(|piece| Tell::Sound(self.token, piece.to_vec())).collect()
    }
    /// The Mac's words for all of the part so far; `last`: there will be no others.
    pub fn hears(&mut self, text: &str, last: bool, now: Instant) {
        let text = text.trim();
        // (that nothing was understood takes nothing away; nor is anything said of a part that is over)
        if text.is_empty() || text == self.says || !matches!(self.part, Part::Hears | Part::Ends) {
            return;
        }
        match becomes(&self.settled, &self.says, text, now.saturating_duration_since(self.changed) >= PAUSE, last) {
            Is::Other => self.says = text.into(),
            Is::More => {
                let left = if std::mem::take(&mut self.twice) { goes_over(&self.before, &self.says, true) } else { &self.says };
                self.settled = joined(&self.settled, left, usize::MAX);
                self.says = text.into();
            }
            Is::All => (self.settled, self.says) = (String::new(), text.into()),
            Is::Less => {}
        }
        // (what was said until just now is in these words)
        while self.had.front().is_some_and(|h| now.saturating_duration_since(h.0) > HEARD_BY) {
            self.had.pop_front();
        }
        self.in_vain = 0;
        self.tell(last, now);
    }
    fn tell(&mut self, last: bool, now: Instant) {
        let stood = joined(&self.before, &self.settled, usize::MAX);
        let says = if self.twice { goes_over(&self.before, &self.says, last) } else { &self.says };
        let heard = joined(&stood, says, usize::MAX);
        if heard != self.heard {
            (self.heard, self.changed) = (heard, now);
        }
    }
    /// The Mac's last word on the part: its text. True: with it all is there.
    pub fn ends(&mut self, text: &str, now: Instant) -> bool {
        if self.part == Part::Waits {
            return false;
        }
        self.hears(text, true, now);
        self.part_ends(now)
    }
    /// The part is over, whoever ended it. True: with it all is there. Else the next one is asked for (`step`).
    fn part_ends(&mut self, now: Instant) -> bool {
        self.before = self.heard.clone();
        (self.settled, self.says) = (String::new(), String::new());
        if self.finishing && self.part == Part::Ends {
            return true;
        }
        // (what it had and did not come to goes with the next one, before what was said since. A part that was ended here has had its time.)
        // (One that was only asked for has heard nothing: all of its sound is still to come.)
        match self.part {
            Part::Hears => {
                self.in_vain += 1;
                let had: Vec<u8> = self.had.iter().flat_map(|h| h.1.iter().copied()).collect();
                self.twice = !had.is_empty();
                self.waits.splice(0..0, had);
            }
            Part::Ends => self.twice = false,
            Part::Waits | Part::Asked => {}
        }
        self.had.clear();
        (self.part, self.since, self.again) = (Part::Waits, now, false);
        false
    }
    /// Once a pass: what the Mac is to be told, and what becomes of it all. `here`: the Mac is there; `token`: a number for the next part.
    pub fn step(&mut self, here: bool, now: Instant, token: impl FnOnce() -> u32) -> (Vec<Tell>, Now) {
        if !here && self.part != Part::Waits {
            // (what was on its way is lost with the line; it is said again when that is back)
            if self.finishing && self.part == Part::Ends {
                return (Vec::new(), Now::Take);
            }
            if self.part == Part::Ends {
                self.part = Part::Hears;
            }
            self.part_ends(now);
            self.in_vain = 0;
        }
        let age = now.saturating_duration_since(self.since);
        match self.part {
            // (nothing was said that it does not have)
            Part::Waits if self.finishing && self.ready && self.waits.iter().all(|b| *b == 0) => (Vec::new(), Now::Take),
            Part::Waits if self.in_vain >= IN_VAIN => (Vec::new(), Now::Broke(SILENT)),
            Part::Waits if here => {
                if self.ready {
                    self.token = token();
                }
                (self.part, self.since) = (Part::Asked, now);
                (vec![Tell::Start(self.token)], Now::GoesOn)
            }
            Part::Waits => (Vec::new(), if age > OPENS { Now::Broke(GONE) } else { Now::GoesOn }),
            Part::Asked => (Vec::new(), if age > OPENS { Now::Broke(SILENT) } else { Now::GoesOn }),
            Part::Hears => {
                let quiet = self.quiet.is_some_and(|at| now.saturating_duration_since(at) >= SILENCE);
                let ends = if self.finishing { !self.listens(now) } else { age > LONG && quiet || age > LONGEST };
                if !ends {
                    return (Vec::new(), Now::GoesOn);
                }
                (self.part, self.since, self.again) = (Part::Ends, now, false);
                (vec![Tell::Finish(self.token, false)], Now::GoesOn)
            }
            Part::Ends if age > LAST => (Vec::new(), if self.part_ends(now) { Now::Take } else { Now::GoesOn }),
            Part::Ends if age > AGAIN && !self.again => {
                self.again = true;
                (vec![Tell::Finish(self.token, true)], Now::GoesOn)
            }
            Part::Ends => (Vec::new(), Now::GoesOn),
        }
    }
    /// It is not wanted any more.
    pub fn cancel(&self) -> Option<Tell> {
        (self.part != Part::Waits).then_some(Tell::Cancel(self.token))
    }
    /// The Mac has sound of it whose words have not come, or will have some.
    pub fn owes(&self) -> bool {
        self.part != Part::Waits || self.waits.iter().any(|b| *b != 0)
    }
}

/// What a new text of the Mac's is to the one before.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Is {
    /// The same words, understood better, or more of them.
    Other,
    /// It begins anew, and goes on from what stood there.
    More,
    /// Everything there is, also what had been left behind.
    All,
    /// A part of what stood there, and the last word on it: that is less than was heard.
    Less,
}
/// `settled` and `says` stood there, `text` comes; `pause`: after a silence.
fn becomes(settled: &str, says: &str, text: &str, pause: bool, last: bool) -> Is {
    let (left, old, new) = (words(settled), words(says), words(text));
    if !left.is_empty() {
        // (it begins with what had been left behind, and is about as long as all there was)
        let begins = in_order(&left, &new[..(left.len() + 2).min(new.len())]);
        if begins * 10 >= left.len() * 7 && new.len() * 5 >= (left.len() + old.len()) * 4 {
            return Is::All;
        }
    }
    let found = in_order(&old, &new);
    // (a recogniser changes its mind about words; it does not forget most of a sentence)
    if new.len() * 2 < old.len() && old.len() >= 4 {
        return if last && found == new.len() && !pause { Is::Less } else { Is::More };
    }
    if found * 2 >= old.len() || !pause { Is::Other } else { Is::More }
}
/// What of `says` is new after `stood`: the sound they share can hold some words, which then stand at the end of the one and at the beginning of the other.
/// As long as `says` may be nothing but those, none of it is new, unless it is the last word on it.
fn goes_over<'a>(stood: &str, says: &'a str, last: bool) -> &'a str {
    const MOST: usize = 24;
    let (end, new) = (words(stood), words(says));
    let again = |n: &usize| {
        let tail = &end[end.len() - n..];
        if new.len() >= *n { *tail == new[..*n] } else { !last && tail.starts_with(&new) }
    };
    let Some(n) = (1..=MOST.min(end.len())).rev().find(again) else { return says };
    // (as many words as that, with what stands between them)
    let mut left = n;
    let at = says.split_inclusive(char::is_whitespace).take_while(|w| {
        let word = !words(w).is_empty();
        let own = left > 0;
        left -= usize::from(word && own);
        own
    }).map(str::len).sum();
    says[at..].trim_start()
}
/// The words of a text, without what a recogniser changes about them most: capitals and stops.
fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(|w| w.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()).filter(|w: &String| !w.is_empty()).collect()
}
/// How many of the words of `a` are in `b`, in the same order.
fn in_order(a: &[String], b: &[String]) -> usize {
    let mut row = vec![0usize; b.len() + 1];
    for x in a {
        let mut corner = 0;
        for (j, y) in b.iter().enumerate() {
            let up = row[j + 1];
            row[j + 1] = if x == y { corner + 1 } else { up.max(row[j]) };
            corner = up;
        }
    }
    row[b.len()]
}

/// Words that were still on their way as somebody began to type, or something else ended a dictation: they come in at their place.
pub struct Late {
    pub it: Dictation,
    /// What stood in the field before it, and with it as far as it was understood.
    pub before: String,
    pub with: String,
}
impl Late {
    /// The text as it is with all that was understood, if the place is still there.
    pub fn put(&self, draft: &str, most: usize) -> Option<String> {
        let after = draft.strip_prefix(&self.with)?;
        let whole = joined(&self.before, &self.it.heard, most.saturating_sub(after.len() + 1));
        (whole != self.with && whole.len() >= self.with.len()).then(|| format!("{whole}{}{after}", if after.is_empty() { "" } else { between(&whole, after) }))
    }
}

/// Words a sentence goes on with, never the name of somebody. (The Mac writes every dictation as a sentence of its own.)
const SMALL: [&str; 74] = [
    "a", "about", "after", "again", "all", "also", "an", "and", "are", "as", "at", "be", "because", "before", "but", "by", "can", "do", "each", "every", "for", "from", "he", "her", "his", "how", "if", "in", "into", "is", "it",
    "it’s", "it's", "its", "just", "make", "more", "my", "no", "not", "of", "on", "one", "only", "or", "our", "please", "put", "she", "so", "that", "the", "then", "there", "they", "this", "to", "too", "until", "we", "what", "when",
    "where", "which", "while", "who", "with", "without", "you", "your", "und", "oder", "mit", "aber",
];

/// What was written and what was said after it, as one text of at most `most` bytes.
pub fn joined(before: &str, heard: &str, most: usize) -> String {
    let heard = heard.trim();
    if heard.is_empty() {
        return before.into();
    }
    let mut out = before.to_string();
    if !out.is_empty() && !out.ends_with(char::is_whitespace) {
        out.push(' ');
    }
    // in the middle of a sentence it goes on small
    let goes_on = before.trim_end_matches(' ').chars().last().is_some_and(|c| !matches!(c, '.' | '!' | '?' | '…' | ':' | '\n'));
    let first = heard.split_whitespace().next().unwrap_or("");
    let small = first.trim_end_matches([',', ';', '.', '!', '?']).to_lowercase();
    let mut chars = heard.chars();
    if goes_on && SMALL.contains(&small.as_str()) {
        out.extend(chars.next().into_iter().flat_map(char::to_lowercase));
    }
    for ch in chars {
        if out.len() + ch.len_utf8() > most {
            break;
        }
        out.push(ch);
    }
    out
}

/// What stands between what was said and the words after it.
pub fn between(before: &str, after: &str) -> &'static str {
    let space = |c: Option<char>| c.is_none_or(char::is_whitespace);
    if space(before.chars().last()) || space(after.chars().next()) || after.starts_with(['.', ',', '!', '?', ';', ':', ')']) { "" } else { " " }
}

#[cfg(test)]
mod tests;
