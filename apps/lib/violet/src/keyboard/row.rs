//! The words over the keys: up to three, on the tray itself, with a short line between them and no box round any. At the left stands what was typed, in quotes if a space would change it; in the middle what a space writes then, in all of the
//! ink; the others are paler. Where nothing is to be changed the word that was typed has the ink, and beside it stands what it may become. After a space all three are what may come next, the likeliest in the middle.
//!
//! A key is never late for it: a letter is on the glass before anything is thought about it (`Row::due`), and what a space writes is in the same picture as the space.
use super::guess::{self, At, For, Grid, Mind, Thought};
use super::learned::Learned;
use super::lexicon::{self, Lexicon};
use super::liquid::{Liquid, Word};
use super::said::{self, Said};
use crate::faceplate::{self as fp, spring::{spring, Motion}, tokens::{device, Spring}, Typography};
use crate::{Canvas, Color};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// From the tray's upper edge to the first row of keys: the iPhone's row, scaled as all of the keyboard is (52 of 402), and so that the tray begins on a whole point. Its words stand in the middle of that. (It was 40.5 for a morning. The owner,
/// 28 December: "also more top and bottom spacing for these, they have a bit too tight spacing now".)
pub(super) const ROOM: f32 = 46.5;
/// So far over the first row of keys the row ends for a finger: a thumb that lands high on a letter means the letter.
const ENDS: f32 = 5.0;
const STYLE: fp::Style = fp::Style { mono: false, size: 16.0, line: 24.0, weight: 400, tracking_em: 0.0, uppercase: false };
/// A long word is a little smaller before it is cut.
const LONG: fp::Style = fp::Style { size: super::WORD, ..STYLE };
/// How much of the ink a word has that is only offered, one under a finger, and the line between two.
const PALE: f32 = 0.62;
const DOWN: f32 = 0.36;
const LINE: f32 = 0.20;
const LINE_H: f32 = 24.0;
/// The two lines go over into the one on this.
const LINES: Spring = spring(0.34, 1.0);
/// Room beside a word, to the line.
const BESIDE: f32 = 6.0;
/// It is thought about so long after the letter: whoever types on meanwhile sees the next one first.
const AFTER: Duration = Duration::from_millis(28);
/// And no longer than this, if an application draws nothing.
const AT_LAST: Duration = Duration::from_millis(90);
/// Somebody who types a letter in less than this types fast.
const FAST: Duration = Duration::from_millis(170);
/// So much of what stands before the caret is looked at (bytes).
const LOOKS: usize = 240;
/// What it learned is kept after so many words, if the keyboard does not go before that.
const KEEPS: u32 = 30;
/// None of its places.
const NONE: u8 = u8::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum What {
    /// As it was typed.
    Typed,
    /// What a space writes.
    Writes,
    Offers,
}
#[derive(Clone, Debug, PartialEq)]
struct Slot {
    word: String,
    quoted: bool,
    /// So many bytes before the caret make room for it.
    back: usize,
    what: What,
}
/// What it wrote instead of what was typed, as long as that can be taken back.
#[derive(Clone, Debug)]
struct Done {
    typed: String,
    word: String,
    trail: Vec<At>,
}

pub(super) struct Row {
    lex: &'static Lexicon,
    mind: Mind,
    learned: Learned,
    place: Option<PathBuf>,
    forgot: u32,
    how: For,
    /// What stands before the caret, and right behind it.
    text: String,
    after: Option<char>,
    /// Where the fingers were for the last letters of it.
    trail: Vec<At>,
    /// Letters that are written, and not yet in the text (`press`).
    landed: Vec<(char, At)>,
    thought: Thought,
    /// The text that was thought about.
    of: Option<String>,
    due: Option<(Instant, Instant)>,
    slots: [Option<Slot>; 3],
    /// What each place shows of that by now, letter by letter; and when that was last brought on, while any of it is on its way.
    said: [Said; 3],
    /// How much there is of the one line in the middle, where there is room for two words only, instead of the two at the thirds.
    halves: Motion,
    moves: Option<Instant>,
    /// The time of its picture.
    now: Instant,
    typed_at: Option<Instant>,
    /// A letter comes every so many seconds, about.
    pace: f32,
    /// What the likely word lies in, where that look is on (`fp.words`), and the word a finger is on.
    liquid: Option<Liquid>,
    down: Option<u8>,
    /// The word of this place was written (`NONE`: one that did not stand here yet), and is to go up; and until it was thought again no word here is the likely one.
    taken: Option<u8>,
    spent: bool,
    /// It has shown nothing yet: what it has to say is there with its first picture, and as it is.
    new: bool,
    done: Option<Done>,
    /// The space at the end is its own: it came with a word that was tapped.
    pub(super) spaced: bool,
    /// What was heard last, for the case that it is taken away again.
    heard: Option<(String, String)>,
    count: u32,
    /// Each picture of it has another number.
    pub(super) turn: u32,
}

/// The end of a text, from a letter on.
pub(super) fn end_of(text: &str) -> &str {
    let mut from = text.len().saturating_sub(LOOKS);
    while !text.is_char_boundary(from) {
        from += 1;
    }
    &text[from..]
}
/// Whether such a letter ends the word before it.
pub(super) fn ends(c: char) -> bool {
    matches!(c, '.' | ',' | '!' | '?' | ';' | ':' | ')' | '"')
}

impl Row {
    /// None: this phone has no words.
    /// `only`: German alone, or English; None: both at once.
    pub(super) fn new(grid: Grid, how: For, only: Option<bool>) -> Option<Row> {
        let lex = lexicon::get()?;
        let place = Learned::place();
        let forgot = forgot();
        let learned = place.as_deref().map(|p| Learned::open(p, forgot)).unwrap_or_default();
        let mut mind = Mind::new(grid);
        mind.lean = learned.lean.unwrap_or(mind.lean);
        let mind = mind.writes(only);
        Some(Row { lex, mind, learned, place, forgot, how, text: String::new(), after: None, trail: Vec::new(), landed: Vec::new(), thought: Thought::default(), of: None, due: Some((Instant::now(), Instant::now())), slots: [None, None, None], said: Default::default(), halves: Motion::at(0.0), moves: None, now: Instant::now(),
            typed_at: None, pace: 0.16, liquid: None, down: None, taken: None, spent: false, new: true, done: None, spaced: false, heard: None, count: 0, turn: 0 })
    }
    /// This stands before the caret now, and `after` right behind it. False: it knew.
    pub(super) fn sees(&mut self, text: &str, after: Option<char>, now: Instant) -> bool {
        let end = end_of(text);
        if self.text == end && self.after == after {
            return false;
        }
        // (somebody else changed it: where fingers were says nothing about that)
        self.trail.clear();
        self.landed.clear();
        (self.done, self.spaced, self.heard) = (None, false, None);
        self.text = end.into();
        self.after = after;
        self.of = None;
        if self.new { self.due = Some((now, now)) } else { self.asks(now) }
        true
    }
    fn asks(&mut self, now: Instant) {
        self.due = Some((now + AFTER, now + AT_LAST));
    }
    pub(super) fn next(&self, drawn: bool, down: Option<u8>) -> Option<Instant> {
        let think = self.due.map(|d| if drawn { d.0 } else { d.1 });
        let moves = self.moves.is_some() || self.liquid.as_ref().is_some_and(Liquid::moving);
        let clears = moves.then(|| Instant::now() + crate::frame::due().max(Duration::from_millis(2)));
        let lies = self.liquid.as_ref().and_then(|l| if self.taken.is_some() || self.down != down { Some(self.now) } else { l.due() });
        think.into_iter().chain(clears).chain(lies).min()
    }
    /// True: it is to be drawn again. `held`: a finger came down on one of its words, which stay as they are; `down`: the one it is on now.
    pub(super) fn tick(&mut self, f: &Typography, now: Instant, drawn: bool, held: bool, down: Option<u8>) -> bool {
        let mut again = false;
        self.now = now;
        let liquid = fp::look().is("words", "liquid");
        let mut lays = self.down != down || liquid != self.liquid.is_some();
        self.down = down;
        if liquid != self.liquid.is_some() {
            self.liquid = liquid.then(|| Liquid::new(now));
            again = !self.new;
        }
        // (what it has to say as it comes is there with it)
        let still = self.new || fp::look().is("reduce", "on");
        if let Some((n, liquid)) = self.taken.take().zip(self.liquid.as_mut()) {
            if let Some(said) = self.said.get_mut(n as usize).filter(|_| !still) {
                said.takes(now);
                // (a word that has the room of two goes up over the third place as well)
                if self.halves.target > 0.5 {
                    self.said.iter_mut().for_each(|s| s.waits(now));
                }
                self.slots[n as usize] = None;
                self.moves.get_or_insert(now);
            }
            liquid.takes(now);
            self.spent = true;
            again = true;
        }
        if self.due.is_some_and(|d| now >= if drawn { d.0 } else { d.1 }) && !held {
            self.due = None;
            self.think();
            again |= self.sets(f, now);
            (lays, self.spent) = (true, false);
        }
        if lays && !self.spent {
            self.lays(f, now, still);
        }
        again |= self.liquid.as_mut().is_some_and(|l| l.tick(now));
        if let Some(last) = self.moves {
            let dt = now.saturating_duration_since(last).as_secs_f32().min(0.05);
            again |= self.said.iter_mut().fold(self.halves.moving(), |is, s| s.step(now, dt) | is);
            self.halves.step(dt, &LINES, 0.01);
            self.moves = (self.halves.moving() || self.said.iter().any(|s| s.moves(now, 0.0))).then_some(now);
        }
        self.turn = self.turn.wrapping_add(u32::from(again));
        again
    }

    /// Tells the liquid where to lie: at the word a finger is on, or at the one a space would write.
    fn lays(&mut self, f: &Typography, now: Instant, still: bool) {
        let Some(liquid) = &mut self.liquid else { return };
        let at = self.down.map(usize::from).or_else(|| self.slots.iter().position(|s| s.as_ref().is_some_and(|s| s.what == What::Writes)));
        let word = at.and_then(|n| {
            let ((middle, half), slot) = (self.said.get(n)?.stands(f)?, self.slots[n].as_ref()?);
            Some(Word { at: n as u8, word: slot.word.clone(), middle, half, finger: self.down.is_some() })
        });
        liquid.goes(word, now, self.pace, still);
    }
    fn think(&mut self) {
        if self.of.as_deref() == Some(self.text.as_str()) {
            return;
        }
        // (with letters right behind the caret one is in the middle of a word)
        self.thought = if self.after.is_some_and(char::is_alphanumeric) { Thought::default() } else { self.mind.think(self.lex, &self.learned, &self.text, &self.trail, self.how) };
        self.of = Some(self.text.clone());
    }
    /// What it thinks, in its three places. True: one of them is another.
    fn sets(&mut self, f: &Typography, now: Instant) -> bool {
        let t = &self.thought;
        let offers = |s: &guess::Swap| Slot { word: s.word.clone(), quoted: false, back: s.back, what: What::Offers };
        let mut more = t.more.iter().map(offers);
        let next: [Option<Slot>; 3] = if t.typed.is_empty() {
            let (first, second, third) = (more.next(), more.next(), more.next());
            [second, first, third]
        } else if let Some(s) = &t.swaps {
            let typed = Slot { word: t.typed.clone(), quoted: true, back: t.typed.len(), what: What::Typed };
            [Some(typed), Some(Slot { what: What::Writes, ..offers(s) }), more.next()]
        } else if more.len() > 0 {
            let typed = Slot { word: t.typed.clone(), quoted: false, back: t.typed.len(), what: What::Typed };
            [Some(typed), more.next(), more.next()]
        } else {
            [None, None, None]
        };
        if next == self.slots {
            return false;
        }
        self.slots = next;
        // (what it has to say as it comes is there with it)
        let still = std::mem::take(&mut self.new) || fp::look().is("reduce", "on");
        let fast = self.typed_at.is_some_and(|at| now.saturating_duration_since(at) < FAST);
        let mut says = [const { None }; 3];
        for (n, from, to) in self.places(f) {
            let Some(s) = &self.slots[n as usize] else { continue };
            let (text, room) = (quote(s, self.mind.lean), to - from - 2.0 * BESIDE);
            let style = if f.width(STYLE, &text) <= room { STYLE } else { LONG };
            let whole = f.fit(style, &text, room);
            let writes = s.what == What::Writes || s.what == What::Typed && !s.quoted;
            says[n as usize] = Some(said::What { quoted: s.quoted && whole == text, text: whole, style, middle: (from + to) / 2.0, top: super::tray_top() + super::board().over / 2.0 - style.line / 2.0, ink: if writes { 1.0 } else { PALE } });
        }
        let halves = f32::from(u8::from(self.halved(f)));
        if still { self.halves.set(halves) } else { self.halves.aim(halves) }
        for (said, what) in self.said.iter_mut().zip(says) {
            said.says(f, what, now, still, fast);
        }
        self.moves = Some(now);
        true
    }

    // ---- what fingers do

    /// A letter is written that a finger came down for at `at`.
    pub(super) fn lands(&mut self, c: char, at: At) {
        self.landed.push((c, at));
        self.landed.drain(..self.landed.len().saturating_sub(8));
    }
    /// Every letter of it can be read by itself now.
    #[cfg(test)]
    pub(super) fn reads_apart(&self, now: Instant) -> bool {
        self.said.iter().all(|s| !s.over_each_other(now))
    }
    /// How likely each letter is to come next.
    pub(super) fn letters(&self, text: &str) -> Option<[f32; 26]> {
        self.mind.letters(self.lex, end_of(text))
    }
    /// The place a finger is on, if there is a word (points, counted from the tray's upper edge).
    pub(super) fn hit(&self, f: &Typography, x: f32, y: f32) -> Option<u8> {
        if !(0.0..ROOM - ENDS).contains(&y) {
            return None;
        }
        self.places(f).into_iter().find(|p| (p.1..p.2).contains(&x)).map(|p| p.0)
    }

    /// Before the text gets a space, a full stop, or is sent: what is written for the word at its end. True: it was changed.
    pub(super) fn settles(&mut self, text: &mut String, most: usize) -> bool {
        self.reads(text);
        self.think();
        self.due = None;
        let Some(s) = self.thought.swaps.clone().filter(|s| text.len() - s.back.min(text.len()) + s.word.len() < most && text.ends_with(&self.thought.typed)) else { return false };
        text.truncate(text.len() - s.back);
        text.push_str(&s.word);
        self.taken = Some(if self.slots[1].as_ref().is_some_and(|n| n.word == s.word) { 1 } else { NONE });
        self.done = Some(Done { typed: self.thought.typed.clone(), word: s.word, trail: self.trail.clone() });
        true
    }
    /// What is being written is sent now: a space would write another word for its last one.
    pub(super) fn changes(&mut self, text: &str) -> bool {
        self.reads(text);
        self.think();
        self.thought.swaps.is_some()
    }
    /// It is sent as it is: its last word stays, and what was learned is kept.
    pub(super) fn sent(&mut self, text: &str) {
        self.wrote(text);
        self.keeps();
    }
    /// A word in the row was tapped. `n`: which place. False: there is none any more.
    pub(super) fn writes(&mut self, n: u8, text: &mut String, most: usize) -> bool {
        let Some(s) = self.slots.get(n as usize).cloned().flatten() else { return false };
        let typed = &text[text.len() - s.back.min(text.len())..];
        if text.len() - typed.len() + s.word.len() + 1 > most || s.back > 0 && typed != self.thought.typed {
            return false;
        }
        if s.what == What::Typed && s.quoted {
            // (whoever takes it out of its quotes means it)
            self.learned.keeps(&s.word);
            if let Some(w) = &self.thought.swaps {
                self.learned.takes_back(&s.word, &w.word);
            }
        }
        text.truncate(text.len() - s.back);
        text.push_str(&s.word);
        self.taken = Some(n);
        self.done = None;
        self.wrote(text);
        text.push(' ');
        true
    }
    /// The word at the end of `text` stays: it is learned.
    pub(super) fn wrote(&mut self, text: &str) {
        let (word, plain) = guess::last_word(text);
        if !plain || word.is_empty() || self.after.is_some_and(char::is_alphanumeric) {
            return;
        }
        let before = &text[..text.len() - word.len()];
        let (before, one) = if guess::begins(before) || !before.ends_with(' ') { ("", false) } else { guess::last_word(before.trim_end()) };
        let known = self.mind.knows(self.lex, word);
        let before = if one { before } else { "" };
        self.learned.hears(before, word, known);
        self.heard = Some((before.to_string(), word.to_string()));
        if let Some(german) = self.mind.tongue(self.lex, word).filter(|_| self.mind.only.is_none()) {
            let lean = self.mind.lean * 0.985 + german * 0.015;
            (self.mind.lean, self.learned.lean) = (lean, Some(lean));
        }
        self.count += 1;
        if self.count >= KEEPS {
            self.keeps();
        }
    }
    /// Delete, right after it wrote something else than what was typed: that comes back, and stays. True: it did.
    pub(super) fn brings_back(&mut self, text: &mut String) -> bool {
        if !self.can_bring_back(text) {
            return false;
        }
        let Some(d) = self.done.take() else { return false };
        text.truncate(text.trim_end_matches(' ').len() - d.word.len());
        text.push_str(&d.typed);
        self.learned.takes_back(&d.typed, &d.word);
        if let Some((before, word)) = self.heard.take() {
            self.learned.unhears(&before, &word);
        }
        self.trail = d.trail;
        self.of = None;
        true
    }
    pub(super) fn can_bring_back(&self, text: &str) -> bool {
        self.done.as_ref().is_some_and(|d| text.strip_suffix(' ').unwrap_or(text).ends_with(&d.word))
    }

    /// The text as it is before a key is written into it.
    fn reads(&mut self, text: &str) {
        let end = end_of(text);
        if self.text != end {
            self.text = end.into();
            self.trail.clear();
            self.of = None;
        }
    }
    /// A key was written: `was` is the text before it.
    pub(super) fn pressed(&mut self, key: super::Key, was_long: usize, text: &str, now: Instant) {
        use super::Key;
        if let Some(at) = self.typed_at.replace(now) {
            self.pace += (now.saturating_duration_since(at).as_secs_f32().min(0.3) - self.pace) * 0.4;
        }
        match key {
            // (one with a mark was meant as it is: where its finger was says nothing about the letter under it)
            Key::Char(c) if c.is_alphabetic() && text.len() > was_long => {
                let at = self.landed.iter().position(|l| l.0 == c).and_then(|n| self.landed.drain(..=n).last()).and_then(|l| l.1);
                // (the fingers of a word that was begun somewhere else are not known: only those of its last letters count)
                if guess::last_word(&self.text).0.is_empty() {
                    self.trail.clear();
                }
                self.trail.push(at);
                self.done = None;
            }
            Key::Back => {
                self.trail.pop();
                // (letters of a word that was learned are taken away again: it was none)
                if let Some((before, word)) = self.heard.take_if(|h| !text.ends_with(' ') && !text.ends_with(h.1.as_str())) {
                    self.learned.unhears(&before, &word);
                }
            }
            _ => self.trail.clear(),
        }
        if !matches!(key, Key::Back | Key::Space | Key::Char(_)) {
            self.done = None;
        }
        self.text = end_of(text).into();
        self.asks(now);
    }
    /// It goes, or what was written is sent: what was learned lies in its file from now on.
    pub(super) fn keeps(&mut self) {
        self.count = 0;
        if self.forgets() {
            return;
        }
        if let Some(p) = &self.place {
            self.learned.save(p, self.forgot);
        }
    }
    /// All that was learned goes, here and from its file, if Settings has said so since. True: it had.
    pub(super) fn forgets(&mut self) -> bool {
        let forgot = forgot();
        if forgot == self.forgot {
            return false;
        }
        self.forgot = forgot;
        self.learned.forget();
        self.of = None;
        if let Some(p) = &self.place {
            let _ = std::fs::remove_file(p);
        }
        true
    }
    /// Words somebody else knows: the applications of the phone, the names of whoever one writes to. They are words, and nothing about them is kept.
    pub(super) fn knows(&mut self, words: &[String]) {
        self.learned.given(words.iter().cloned().chain(applications()));
        self.of = None;
    }
    /// The liquid is at a word, or on its way there.
    #[cfg(test)]
    pub(super) fn lies(&self) -> bool {
        self.liquid.as_ref().is_some_and(|l| l.place().is_some())
    }
    #[cfg(test)]
    pub(super) fn sees_liquid(&self) -> Option<[f32; 3]> {
        self.liquid.as_ref().and_then(|l| l.seen())
    }
    #[cfg(test)]
    pub(super) fn shows(&self) -> [String; 3] {
        [0, 1, 2].map(|n| self.slots[n].as_ref().map_or(String::new(), |s| format!("{}{}", quote(s, self.mind.lean), if s.what == What::Writes || s.what == What::Typed && !s.quoted { "*" } else { "" })))
    }

    // ---- how it looks

    /// Which place goes from where to where (points). A long word gets the room of two, and there are two words then.
    fn places(&self, f: &Typography) -> Vec<(u8, f32, f32)> {
        let (from, to) = (super::SIDE, device::HANDSET.width - super::SIDE);
        let long = |n: usize, wide: f32| self.slots[n].as_ref().is_some_and(|s| f.width(STYLE, &quote(s, self.mind.lean)) > wide - 2.0 * BESIDE);
        let third = (to - from) / 3.0;
        if (0..3).any(|n| long(n, third)) && self.slots[1].is_some() {
            let half = (to - from) / 2.0;
            let two = if self.slots[0].is_some() { [0, 1] } else { [1, 2] };
            return two.iter().enumerate().filter(|(_, n)| self.slots[**n].is_some()).map(|(i, n)| (*n as u8, from + half * i as f32, from + half * (i + 1) as f32)).collect();
        }
        (0..3).filter(|n| self.slots[*n].is_some()).map(|n| (n as u8, from + third * n as f32, from + third * (n + 1) as f32)).collect()
    }

    /// A word is so long that there is room for two only.
    fn halved(&self, f: &Typography) -> bool {
        self.places(f).first().is_some_and(|p| p.2 - p.1 > (device::HANDSET.width - 2.0 * super::SIDE) * 0.4)
    }

    /// It, on the tray whose upper edge is at `top`; `stays` says how much is to be seen of what lies at a place (left, top, width, height), while that is where it rests.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw(&self, c: &mut Canvas, f: &Typography, top: f32, (tone, key): (Color, Color), ink: Color, down: Option<u8>, stays: &dyn Fn([f32; 4]) -> f32) {
        let rest = super::tray_top() + super::board().over / 2.0;
        let gone: [f32; 3] = std::array::from_fn(|n| self.said[n].stands(f).map_or(0.0, |(m, half)| 1.0 - stays([m - half, rest - 9.0, 2.0 * half, 18.0])));
        if let Some(l) = &self.liquid {
            l.draw(c, fp::px(top), (tone, key, ink), gone[usize::from(l.place().unwrap_or(1)).min(2)]);
        }
        // (the lines between its places stand there whatever is said in them)
        let middle = top + super::board().over / 2.0;
        let (from, wide) = (super::SIDE, device::HANDSET.width - 2.0 * super::SIDE);
        let k = self.halves.value.clamp(0.0, 1.0);
        for (x, k) in [(1.0 / 3.0, 1.0 - k), (0.5, k), (2.0 / 3.0, 1.0 - k)].into_iter().filter(|l| l.1 > 0.0) {
            let k = k * self.liquid.as_ref().map_or(1.0, |l| l.line(from + wide * x));
            if k < 0.002 {
                continue;
            }
            let k = k * stays([from + wide * x, rest - LINE_H / 2.0, 0.5, LINE_H]);
            let x = fp::px(from + wide * x);
            c.fill(crate::Rect::new(x, fp::px(middle - LINE_H / 2.0), x + 1, fp::px(middle + LINE_H / 2.0)), crate::mix(tone, ink, LINE * k) | 0xFF00_0000);
        }
        // (on a page the tray's ink cannot be read on, the word has another one there)
        let other = self.liquid.as_ref().and_then(|l| l.ink(ink).map(|own| (l, own, l.under(c))));
        for (n, said) in self.said.iter().enumerate() {
            // (the word under a finger is paler, or has the liquid under it and all of its ink)
            let under = if self.liquid.is_some() { 1.0 } else { DOWN };
            said.draw(c, f, self.now, top - super::tray_top(), (tone, ink), (down == Some(n as u8)).then_some(under), gone[n]);
        }
        if let Some((l, own, was)) = other.filter(|o| !o.2.0.is_empty()) {
            let mut words = Canvas::new(c.w, l.rows());
            words.fill(words.bounds(), 0xFF00_0000);
            for (n, said) in self.said.iter().enumerate() {
                said.draw(&mut words, f, self.now, -super::tray_top(), (0xFF00_0000, 0xFFFF_FFFF), (down == Some(n as u8)).then_some(1.0), gone[n]);
            }
            l.writes(c, &words, [c.toned(ink), own], was);
        }
    }
}

/// What was typed stands in quotes where something else is to be written for it: in those of the language it is typed in.
fn quote(s: &Slot, lean: f32) -> String {
    match (s.quoted, lean > 0.5) {
        (false, _) => s.word.clone(),
        (true, true) => format!("„{}“", s.word),
        (true, false) => format!("“{}”", s.word),
    }
}
/// What the applications of this phone are called ("id, tab, name" a line: what Home reads as well).
fn applications() -> Vec<String> {
    let all = if cfg!(target_env = "musl") { std::fs::read_to_string("/apps/.home").unwrap_or_default() } else { String::new() };
    all.lines().filter_map(|l| l.split_once('\t')).map(|(id, name)| crate::phone::app_name(id, name)).collect()
}
/// The number Settings puts up when all is to be forgotten.
fn forgot() -> u32 {
    if cfg!(target_env = "musl") { crate::sys("get fp.forgot").trim().parse().unwrap_or(0) } else { 0 }
}
