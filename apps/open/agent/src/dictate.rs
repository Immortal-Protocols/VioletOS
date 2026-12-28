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
mod tests {
    use super::*;

    #[test]
    fn what_is_said_goes_on_where_the_writing_ended() {
        let j = |a, b| joined(a, b, 4096);
        assert_eq!(j("", "Make a tea timer"), "Make a tea timer");
        assert_eq!(j("Make a tea timer", "That rings twice"), "Make a tea timer that rings twice");
        assert_eq!(j("Make a tea timer ", "Mara likes tea"), "Make a tea timer Mara likes tea", "a name stays one");
        assert_eq!(j("Call me.", "And then Mara"), "Call me. And then Mara");
        assert_eq!(j("One\n", "Two"), "One\nTwo");
        assert_eq!(j("As before", "   "), "As before", "nothing was said: nothing changes, not even a space");
        assert_eq!(joined("ab", "cdefg", 6), "ab cde");
        assert_eq!(joined("a", "ééé", 6), "a éé", "never half a letter");
        assert_eq!([between("tea", "please"), between("tea", " please"), between("tea ", "please"), between("tea", "."), between("tea", "")], [" ", "", "", "", ""]);
    }

    /// A Mac with a recogniser, and a phone somebody speaks into: a word every 400 ms, each of them as 40 ms of sound with its number in it.
    struct Desk {
        d: Dictation,
        now: Instant,
        /// What the Mac has: which part, since when it hears it, and the words it has in it.
        part: Option<(u32, Instant, Vec<u8>)>,
        /// It is ready after so long (ms) and answers after so long; it ends a part after so long; it begins its text anew after a silence.
        starts: u64,
        slow: u64,
        most: Duration,
        forgets: bool,
        due: Vec<(Instant, Answer)>,
        next: u32,
        here: bool,
        said: Vec<Tell>,
        over: Option<Now>,
        silent: Instant,
        from: usize,
    }
    #[derive(Clone, Debug)]
    enum Answer {
        Ready(u32),
        Text(u32, String),
        Final(u32, String),
    }
    /// The word a sound with this number is: each number another one.
    fn word(n: u8) -> String {
        const PARTS: [&str; 16] = ["ba", "de", "fi", "go", "hu", "ja", "ke", "li", "mo", "nu", "pa", "re", "si", "to", "vu", "wa"];
        format!("{}{}", PARTS[n as usize / 16], PARTS[n as usize % 16])
    }
    impl Desk {
        fn new() -> Desk {
            let now = Instant::now();
            Desk { d: Dictation::new(1, now), now, part: None, starts: 250, slow: 120, most: Duration::from_secs(90), forgets: false, due: Vec::new(), next: 1, here: true, said: Vec::new(), over: None, silent: now, from: 0 }
        }
        fn text(&self) -> String {
            self.part.as_ref().map_or(String::new(), |p| p.2[self.from.min(p.2.len())..].iter().map(|n| word(*n)).collect::<Vec<_>>().join(" "))
        }
        fn told(&mut self, all: Vec<Tell>) {
            for t in all {
                if self.here {
                    let at = self.now + Duration::from_millis(self.slow);
                    match &t {
                        Tell::Start(id) => {
                            let at = self.now + Duration::from_millis(self.starts);
                            self.part = Some((*id, at, Vec::new()));
                            self.from = 0;
                            self.due.push((at, Answer::Ready(*id)));
                        }
                        Tell::Sound(id, pcm) => {
                            let now = self.now;
                            if let Some(p) = self.part.as_mut().filter(|p| p.0 == *id && now >= p.1) {
                                for n in pcm.iter().copied().filter(|n| *n != 0) {
                                    if self.forgets && now.saturating_duration_since(self.silent) > Duration::from_millis(900) {
                                        self.from = p.2.len();
                                    }
                                    self.silent = now;
                                    p.2.push(n);
                                }
                                let text = self.text();
                                self.due.push((at, Answer::Text(*id, text)));
                            }
                        }
                        // (Violet Agent 1.4.12: told before it was ready it never begins, and says so with nothing)
                        Tell::Finish(id, _) if self.part.as_ref().is_some_and(|p| p.0 == *id) => {
                            let text = self.text();
                            self.part = None;
                            self.due.push((at, Answer::Final(*id, text)));
                        }
                        Tell::Finish(..) => {}
                        Tell::Cancel(_) => self.part = None,
                    }
                }
                self.said.push(t);
            }
        }
        /// So long passes, with `says` spoken in it, a word every 400 ms.
        fn go(&mut self, ms: u64, says: &[u8]) {
            for i in 0..ms / 40 {
                self.now += Duration::from_millis(40);
                let n = if i % 10 == 2 { says.get(i as usize / 10).copied().unwrap_or(0) } else { 0 };
                let mut pcm = vec![0; 1280];
                pcm[0] = n;
                let loud = if says.get(i as usize / 10).is_some() { 9000 } else { 60 };
                let sound = self.d.sound(pcm, loud, self.now);
                self.told(sound.into_iter().collect());
                if let Some(p) = &self.part {
                    if self.now.saturating_duration_since(p.1) > self.most {
                        let (id, text) = (p.0, self.text());
                        self.part = None;
                        self.due.push((self.now, Answer::Final(id, text)));
                    }
                }
                let due: Vec<Answer> = self.due.iter().filter(|d| d.0 <= self.now).map(|d| d.1.clone()).collect();
                self.due.retain(|d| d.0 > self.now);
                for answer in due {
                    match answer {
                        Answer::Ready(id) if id == self.d.token => {
                            let all = self.d.opens(self.now);
                            self.told(all);
                        }
                        Answer::Text(id, text) if id == self.d.token => self.d.hears(&text, false, self.now),
                        Answer::Final(id, text) if id == self.d.token && self.over.is_none() => {
                            if self.d.ends(&text, self.now) {
                                self.over = Some(Now::Take);
                            }
                        }
                        _ => {}
                    }
                }
                let next = &mut self.next;
                let (all, now) = self.d.step(self.here, self.now, || {
                    *next += 1;
                    *next
                });
                self.told(all);
                if now != Now::GoesOn {
                    self.over.get_or_insert(now);
                }
                if self.over.is_some() {
                    return;
                }
            }
        }
        fn heard(&self) -> Vec<u8> {
            self.d.heard.split_whitespace().map(|w| (1..=255).find(|n| word(*n) == w).unwrap()).collect()
        }
    }
    fn all(n: u8) -> Vec<u8> {
        (1..=n).collect()
    }

    fn heard(text: &str) -> Dictation {
        Dictation::under_way(1, text, Instant::now())
    }

    /// Stopped before the Mac was ready: it hears all of it, and is told only then that there is no more.
    #[test]
    fn a_short_word_is_heard_though_it_was_over_before_the_mac_was_ready() {
        for starts in [60, 400, 1_500, 4_000] {
            let mut k = Desk { starts, ..Desk::new() };
            k.go(1_200, &all(3));
            k.d.finish(k.now);
            k.go(9_000, &[]);
            assert_eq!((k.heard(), k.over), (all(3), Some(Now::Take)), "{starts} ms: {:?}", k.said.iter().filter(|t| !matches!(t, Tell::Sound(..))).collect::<Vec<_>>());
            let finish = k.said.iter().position(|t| matches!(t, Tell::Finish(..))).unwrap();
            assert!(k.said[..finish].iter().any(|t| matches!(t, Tell::Sound(..))), "it had the sound first");
        }
        // half a minute is kept, and no more than that
        let mut d = Dictation::new(1, Instant::now());
        for _ in 0..1_000 {
            assert_eq!(d.sound(vec![1; 1280], 9_000, Instant::now()), None);
        }
        assert_eq!(d.waits.len(), EARLY);
    }

    /// The finger comes down while the last word is still being said: that is heard, too.
    #[test]
    fn the_last_word_is_heard_though_the_finger_was_quicker() {
        let mut k = Desk::new();
        k.go(2_000, &all(5));
        k.d.finish(k.now);
        k.go(200, &[6]);
        k.go(4_000, &[]);
        assert_eq!((k.heard(), k.over), (all(6), Some(Now::Take)));
        // but nobody listens on
        let mut k = Desk::new();
        k.go(2_000, &all(5));
        k.d.finish(k.now);
        k.go(400, &[]);
        assert!(!k.d.listens(k.now) && k.d.sound(vec![7; 4], 9_000, k.now).is_none());
    }

    /// A silence in the middle, after which the recogniser begins its text anew.
    #[test]
    fn what_was_said_before_a_silence_stays() {
        let mut k = Desk { forgets: true, ..Desk::new() };
        k.go(2_000, &all(5));
        k.go(3_000, &[]);
        k.go(2_800, &[6, 7, 8, 9, 10, 11, 12]);
        k.go(2_000, &[]);
        k.go(400, &[13]);
        k.d.finish(k.now);
        k.go(4_000, &[]);
        assert_eq!((k.heard(), k.over), (all(13), Some(Now::Take)), "{}", k.d.heard);
        // it is a dictation in one part all the same
        assert_eq!(k.said.iter().filter(|t| matches!(t, Tell::Start(_))).count(), 1);
    }

    /// Whoever speaks for four minutes, with hardly a breath in it, has all of it: the Mac ends its parts after 90 s, and before that the phone does, in a silence.
    #[test]
    fn a_long_dictation_goes_on_in_parts() {
        let mut k = Desk::new();
        let (mut said, mut n) = (Vec::new(), 0u8);
        for _ in 0..12 {
            let part: Vec<u8> = (0..20).map(|_| { n = n % 240 + 1; n }).collect();
            k.go(20 * 400, &part);
            said.extend(part);
            k.go(800, &[]);
        }
        k.d.finish(k.now);
        k.go(4_000, &[]);
        assert_eq!((k.heard(), k.over), (said, Some(Now::Take)));
        assert!(k.said.iter().filter(|t| matches!(t, Tell::Start(_))).count() >= 2);
        // and a Mac that ends it much sooner, while somebody speaks, loses nothing either
        let mut k = Desk { most: Duration::from_secs(4), ..Desk::new() };
        k.go(24 * 400, &all(24));
        k.d.finish(k.now);
        k.go(4_000, &[]);
        assert_eq!((k.heard(), k.over), (all(24), Some(Now::Take)), "{}", k.d.heard);
    }

    /// The line breaks while somebody speaks, and is back after a while: what was said meanwhile is heard then.
    #[test]
    fn a_mac_that_comes_back_hears_what_was_said_meanwhile() {
        let mut k = Desk::new();
        k.go(2_000, &all(5));
        k.here = false;
        k.part = None;
        k.due.clear();
        k.go(1_600, &[6, 7, 8, 9]);
        k.here = true;
        k.go(1_200, &[10, 11, 12]);
        k.d.finish(k.now);
        k.go(4_000, &[]);
        assert_eq!((k.heard(), k.over), (all(12), Some(Now::Take)), "{}", k.d.heard);
        // one that does not come back: what was understood stays
        let mut k = Desk::new();
        k.go(2_000, &all(5));
        k.go(400, &[]);
        k.here = false;
        k.go(20_000, &[]);
        assert_eq!((k.heard(), k.over), (all(5), Some(Now::Broke(GONE))));
    }

    /// Touched again while the last words are on their way: they come first, and then what was said meanwhile.
    #[test]
    fn a_second_start_takes_nothing_away() {
        for wait in [80, 400, 700] {
            let mut k = Desk { slow: 500, ..Desk::new() };
            k.go(2_000, &all(5));
            k.d.finish(k.now);
            k.go(wait, &[]);
            assert!(k.over.is_none());
            k.d.goes_on();
            k.go(2_800, &[6, 7, 8, 9, 10, 11, 12]);
            k.d.finish(k.now);
            k.go(6_000, &[]);
            assert_eq!((k.heard(), k.over), (all(12), Some(Now::Take)), "after {wait} ms: {}", k.d.heard);
        }
    }

    /// Nobody says anything for a while, and the Mac's recogniser gives up: the next one listens. One that never works is not tried for ever.
    #[test]
    fn a_silence_at_the_beginning_ends_nothing() {
        let mut k = Desk { most: Duration::from_secs(3), ..Desk::new() };
        k.go(7_000, &[]);
        k.go(1_200, &all(3));
        k.d.finish(k.now);
        k.go(4_000, &[]);
        assert_eq!((k.heard(), k.over), (all(3), Some(Now::Take)));
        let mut k = Desk { most: Duration::from_millis(200), ..Desk::new() };
        k.go(10_000, &[]);
        assert_eq!(k.over, Some(Now::Broke(SILENT)));
        assert_eq!(k.said.iter().filter(|t| matches!(t, Tell::Start(_))).count(), IN_VAIN as usize);
        // nor is a Mac waited for that says nothing at all
        let mut k = Desk { starts: 60_000, ..Desk::new() };
        k.go(20_000, &all(3));
        assert_eq!(k.over, Some(Now::Broke(SILENT)));
    }

    /// All of it together, as it comes: slow and quick Macs, recognisers that begin anew, silences, a finger that stops and starts, a line that breaks. Not one word
    /// is lost, twice there or in another place.
    #[test]
    fn whatever_comes_between_no_word_is_lost() {
        for seed in 0..600u64 {
            let mut dice = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
            let mut roll = |n: u64| {
                dice ^= dice << 13;
                dice ^= dice >> 7;
                dice ^= dice << 17;
                (dice >> 20) % n
            };
            let mut k = Desk { starts: 80 + roll(1_800), slow: 40 + roll(240), most: Duration::from_millis(if roll(3) == 0 { 2_500 + roll(9_000) } else { 90_000 }), forgets: roll(2) == 0, ..Desk::new() };
            let (mut said, mut story) = (0u8, format!("ready after {} ms, answers after {}, ends after {:?}, forgets {}", k.starts, k.slow, k.most, k.forgets));
            for _ in 0..3 + roll(6) {
                let n = 1 + roll(6) as u8;
                k.go(400 * u64::from(n), &(said + 1..=said + n).collect::<Vec<_>>());
                said += n;
                let quiet = [0, 0, 400, 1_200, 3_000][roll(5) as usize];
                match roll(5) {
                    0 => {
                        k.d.finish(k.now);
                        k.go(roll(900), &[]);
                        // (over already: that is a dictation of its own)
                        if k.over.is_some() {
                            break;
                        }
                        k.d.goes_on();
                        story += &format!(", {said} stops and starts");
                    }
                    1 => {
                        k.go(400, &[]);
                        (k.here, k.part) = (false, None);
                        k.due.clear();
                        k.go(200 + roll(4_000), &[]);
                        k.here = true;
                        story += &format!(", {said} the line breaks");
                    }
                    _ => story += &format!(", {said} silent for {quiet}"),
                }
                k.go(quiet, &[]);
            }
            k.d.finish(k.now);
            k.go(12_000, &[]);
            assert_eq!((k.heard(), k.over), (all(said), Some(Now::Take)), "{seed}: {story}: {}", k.d.heard);
        }
    }

    /// The Mac's last word may never come: it is asked once more, and then what is there is all of it.
    #[test]
    fn a_mac_that_does_not_end_it_keeps_nobody_waiting() {
        let now = Instant::now();
        let at = |ms| now + Duration::from_millis(ms);
        let mut d = Dictation::new(1, now);
        assert_eq!(d.step(true, now, || 2), (vec![Tell::Start(1)], Now::GoesOn));
        d.opens(now);
        d.hears("Dim the light", false, at(900));
        d.finish(at(1_000));
        assert_eq!(d.step(true, at(1_100), || 2).0, []);
        assert_eq!(d.step(true, at(1_300), || 2).0, [Tell::Finish(1, false)]);
        assert_eq!(d.step(true, at(2_000), || 2).0, []);
        assert_eq!(d.step(true, at(2_400), || 2).0, [Tell::Finish(1, true)]);
        assert_eq!(d.step(true, at(4_000), || 2), (vec![], Now::GoesOn));
        assert_eq!((d.step(true, at(4_200), || 2), d.heard.as_str()), ((vec![], Now::Take), "Dim the light"));
    }

    #[test]
    fn a_text_is_the_same_better_or_a_new_beginning() {
        let is = |settled: &str, old: &str, new: &str, pause: bool, last: bool| becomes(settled, old, new, pause, last);
        // understood better, with or without a pause
        for (old, new) in [("make a tea", "Make a tea timer"), ("make a tee timer that", "Make a tea timer that rings"), ("may", "Make a"), ("to eggs", "Two eggs, please"), ("make a tea timer that rings twice", "Make a tea timer that rings twice.")] {
            assert_eq!(is("", old, new, false, false), Is::Other, "{old} / {new}");
        }
        assert_eq!(is("", "make a tea timer that rings", "Make a tea timer that rings twice.", true, false), Is::Other);
        // begun anew after a silence, also with the word it had begun with before
        for (old, new) in [("make a tea timer", "it"), ("make a tea timer", "Make"), ("yes", "Make a timer"), ("make a tea timer that rings twice", "And it")] {
            assert_eq!(is("", old, new, true, false), Is::More, "{old} / {new}");
        }
        assert_eq!(is("", "make a tea timer that rings twice", "And it", false, false), Is::More, "most of a sentence is not forgotten");
        // all of it after all
        assert_eq!(is("make a tea timer", "it rings", "Make a tea timer. It rings twice.", false, true), Is::All);
        assert_eq!(is("make a tea timer", "it rings", "it rings twice", false, false), Is::Other);
        // the last word on it has less than was there
        assert_eq!(is("", "make a tea timer that rings twice", "Make a", false, true), Is::Less);
        // the sound two parts share holds a word or two
        for (stood, says, new) in [("until somebody comes", "comes home", "home"), ("Until somebody.", "Until somebody comes", "comes"), ("until", "somebody comes", "somebody comes"), ("until", "Until, ", ""), ("", "comes", "comes"), ("a b", "a b a", "a")] {
            assert_eq!(goes_over(stood, says, true), new, "{stood} / {says}");
        }
        assert_eq!([goes_over("make a tea timer", "make a", false), goes_over("make a tea timer", "make a tea timer that", false), goes_over("make a tea timer", "make a cup", false)], ["", "that", "make a cup"]);
        let mut d = heard("Dim the light");
        d.hears("  ", true, Instant::now());
        assert_eq!(d.heard, "Dim the light");
    }

    /// Words that come while somebody types already go to their place, if it is still there.
    #[test]
    fn late_words_come_in_where_they_belong() {
        let now = Instant::now();
        let late = |with: &str, heard: &str| {
            let mut it = self::heard(heard);
            it.finish(now);
            Late { it, before: "Tea".into(), with: with.into() }
        };
        let l = late("Tea for", "for two");
        assert_eq!(l.put("Tea for", 100).as_deref(), Some("Tea for two"));
        assert_eq!(l.put("Tea for, please", 100).as_deref(), Some("Tea for two, please"));
        assert_eq!(l.put("Tea forx", 100).as_deref(), Some("Tea for two x"));
        assert_eq!(l.put("Tea fo", 100), None, "somebody took something away: that is how it is wanted");
        assert_eq!(late("Tea for two", "for two").put("Tea for two s", 100), None, "nothing new");
        assert_eq!(late("Tea for two cups", "for").put("Tea for two cups", 100), None, "never less");
    }
}
