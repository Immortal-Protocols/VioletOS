//! What one writes, by hand or by voice: the field at the foot with its keys, and the keyboard, which is only its keys. What comes
//! out of the field's keys is in menus.rs.
//!
//! Dictating changes nothing on the page but what is said (version 12, 321): what was written stands where it is, the words come
//! after it one at a time, the last ones pale until they are sure, and the field grows by whole lines from its foot. No key moves: in the
//! microphone's the sign becomes five bars that follow the voice, and the white key stays white, only its sign turns into another one (lines.rs).
use super::*;
use crate::wish::About;
use fp::{spring::{bezier, spring, Motion}, tokens::Spring, words::Words};
use violet::keyboard as kb;

/// The field: 8 from the screen's sides and 12 from its foot, always two rows. What one writes, and under it the keys: the plus, who answers with how hard
/// it thinks, the microphone, and the round one that talks, sends or stops.
///
/// (28 December, the owner: "the agent's chat box slightly larger and more padding inside, because the voice button is too close to the chat box's edge".) The round keys are 44 across and 10 in, so
/// the field's corner is theirs and those 10 (22 + 10 = 32), and the distance is the same along the whole bend. The one that is 36 high lies in their middle. Two keys are 4 apart. The words are 22 in
/// from both sides and 16 from the top, however many lines they are.
const TOP: f32 = 16.;
const ROW: f32 = 24.;
const KEYS: f32 = 68.;
/// Its round keys.
const SIDE: f32 = 44.;
const IN: f32 = 10.;
const X: f32 = 8.;
const W: f32 = 344.;
pub(super) const CORNER: f32 = SIDE / 2. + IN;
/// Words begin this far in.
const WORDS: f32 = 22.;
pub const WRITTEN_W: f32 = W - 2. * WORDS;
/// Between two keys, and how high the lower ones are.
const APART_KEYS: f32 = 4.;
const LOWER: f32 = 36.;
const PLUS: f32 = 16.;
const PLUS_X: f32 = X + IN + SIDE / 2.;
/// What goes with the words stands over them, so far. A box (a picture; when it is to be told) lies so far in from the field's edges, and from another one.
const OVER_WORDS: f32 = 12.;
const OVER_IN: f32 = IN;
const PICTURE: f32 = 56.;
/// What the words are about is the field's first line, with no ground of its own (27 December, the owner of the box it had: "with the app selected it's good but kind of crowded"): its sign, the
/// name, and a cross that takes it out over the white key.
const ABOUT: f32 = 20.;
/// So much higher the field is with all that.
fn over_words(about: bool, picture: bool, choice: bool) -> f32 {
    let boxes: Vec<f32> = [(picture, PICTURE), (choice, LOWER)].into_iter().filter(|b| b.0).map(|b| b.1).collect();
    let line = if about { ABOUT + OVER_WORDS } else { 0. };
    // (over a box is less room than over a line of words)
    let stands = boxes.iter().sum::<f32>() + OVER_IN * boxes.len() as f32 + OVER_WORDS - TOP;
    line + if boxes.is_empty() { 0. } else { stands }
}
/// Rows of the field that are seen, the last ones.
const ROWS: usize = 5;
/// The field has room for so many as soon as one dictates.
const SAID_IN: usize = 3;
/// The search over the chats is one row: low, and round at its ends. Its sign has a third of that to the end (what one sees of it), and the words 8 to the sign.
pub const LOW: f32 = 56.;
const SOUGHT: (f32, f32) = (16., 44.);
/// So long one hint takes to turn into another (s).
pub const HINTS: f32 = 0.24;
/// The cross that clears it: 18 from the field's end, a third of its height.
const CLEARS: f32 = X + W - 18. - 20.;
/// The key that says who answers and, softer, how hard it thinks: where it begins, how high it is, and where it ends at the latest. The list comes out of it (menus.rs), and in that one sets both. (811 of the
/// canvas; the owner, 28 December: "In the list, under its model: this is really good." Until then they were two keys, and the second one was the slider.)
pub(super) const PILL: (f32, f32) = (PLUS_X + LOWER / 2. + APART_KEYS, LOWER);
const PILL_END: f32 = MIC - APART_KEYS;
/// Round its words: left of them, up to the arrow that says that a list comes out of it, that arrow (as wide as one sees it), and right of it: as far from the one end as the words from the other, which is half of
/// the key's height, where its round end begins. (28 December, the owner: "more left and right padding inside, definitely more on the right side".) Between the name and the level is a space.
const ROUND_WORD: (f32, f32, f32, f32) = (LOWER / 2., 8., 8., LOWER / 2.);
const SPACE: f32 = 4.;
/// The microphone's left, and the round key's: 4 between them, as between all of these.
const MIC: f32 = GO - APART_KEYS - SIDE;
const GO: f32 = X + W - IN - SIDE;

/// Where the keyboard's own ground begins, as far up as it is.
pub fn keys_top(up: f32) -> f32 {
    kb::TOP as f32 / fp::SCALE + (1. - up) * kb::HEIGHT
}
/// Where the keyboard's tray begins, standing.
pub fn keys_from() -> f32 {
    kb::TOP as f32 / fp::SCALE
}
/// How far the keyboard and the field go, from where they rest to where one writes: both as far, so they are one thing (canvas 907). That is as far as the tray is high: it is just off the glass at rest.
pub fn keys_go() -> f32 {
    FLOOR + 12. - keys_from()
}
/// Where the field ends: over the screen's foot, or 12 over the tray with the keyboard up. (On whole pixels of the glass, on its way too: what stands in it goes with it dot for dot.)
pub fn floor(up: f32) -> f32 {
    keys_from() - 12. + fp::snap((1. - up) * keys_go())
}

/// What the field's round key does now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GoKey {
    Talk,
    Send,
    Stop,
}

/// The field grows by whole lines; the plus turns into the cross that takes back what is dictated.
const GROWS: Spring = spring(0.42, 1.);
const TURNS: Spring = spring(0.32, 1.);
/// The microphone as it hears: five bars (how much of the voice each of them has), and how far it is from one to the next. As long as nobody
/// says anything they are dots, so large; with the loudest voice the middle one is so high, and one that gets longer gets this much of it
/// thinner.
const BARS: [f32; 5] = [0.5, 0.8, 1., 0.8, 0.5];
const APART: f32 = 6.5;
const DOT: f32 = 4.;
const HIGHEST: f32 = 14.;
const THINNER: f32 = 0.1;
/// They follow it softly and never beyond it; and it is this much of its way out from the middle to the ends when it comes to the outer ones.
const FOLLOWS: Spring = spring(0.16, 1.);
const OUT: f32 = 0.35;
/// The key that says who answers gets as wide as other words take.
const WIDENS: Spring = spring(0.20, 1.);
/// The words understood last can still turn out to be others: so many of them, for so long.
const UNSURE: usize = 2;
const SURE_AFTER: Duration = Duration::from_millis(700);
/// The sign in the white key: how large its box is, and how thick its lines.
pub(super) const SIGN: (f32, f32) = (22., 1.8);
/// One word of a key turns into another in this long.
const SWAPS: f32 = 0.2;
const SWAP_EASE: [f32; 4] = [0.3, 0.6, 0.2, 1.];

/// How much there is of what has come in another one's place since then.
fn turned(since: Option<Instant>, now: Instant) -> f32 {
    since.map_or(1., |at| bezier(SWAP_EASE, (now.saturating_duration_since(at).as_secs_f32() / SWAPS).min(1.)))
}

/// What the key says: who answers, and how hard that one thinks. (Empty: there is nothing to choose there, or nobody has said it yet.)
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Face {
    pub name: String,
    pub level: String,
}
impl Face {
    /// Where the level stands behind the name, from where that begins.
    fn level_at(&self, f: &Typography) -> f32 {
        fp::snap(f.width(super::pen::small(), &self.name) + SPACE)
    }
    fn words(&self, f: &Typography) -> f32 {
        if self.level.is_empty() { f.width(super::pen::small(), &self.name) } else { self.level_at(f) + f.width(super::pen::small(), &self.level) }
    }
    /// How wide its key is.
    fn wide(&self, f: &Typography) -> f32 {
        fp::snap(self.words(f) + ROUND_WORD.0 + ROUND_WORD.1 + ROUND_WORD.2 + ROUND_WORD.3)
    }
}
/// A name without the letters that hang on its number ("GPT-6.2 Sol": "6.2 Sol"), as ChatGPT's own app has it. One in which nothing would follow the number stays whole.
fn short(name: &str) -> &str {
    let Some((letters, rest)) = name.split_once('-') else { return name };
    let after = rest.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
    let hangs = !letters.is_empty() && letters.bytes().all(|b| b.is_ascii_alphabetic()) && rest.starts_with(|c: char| c.is_ascii_digit()) && after.starts_with(' ');
    if hangs && after.trim_start().starts_with(char::is_alphabetic) { rest } else { name }
}
/// The same without its number, where a word is left that says which one it is ("6.1 Terra": "Terra").
fn bare(name: &str) -> String {
    let words: Vec<&str> = short(name).split_whitespace().filter(|w| !w.starts_with(|c: char| c.is_ascii_digit())).collect();
    if words.is_empty() { name.into() } else { words.join(" ") }
}
/// What the key says: the name in its short form, also where there is no level behind it, so that it is not another name as soon as the Mac says how hard; without its number where it has no room beside
/// the level, and cut where even that has none. The longest of the levels counts, so with another level nothing changes its form.
pub fn face(f: &Typography, name: &str, hard: Option<&(Vec<String>, usize)>) -> Face {
    let level = hard.map(|(all, at)| all[*at].clone()).unwrap_or_default();
    let longest = hard.map_or(&[][..], |h| &h.0).iter().map(|l| SPACE + f.width(super::pen::small(), l)).fold(0., f32::max);
    let room = PILL_END - PILL.0 - ROUND_WORD.0 - ROUND_WORD.1 - ROUND_WORD.2 - ROUND_WORD.3 - longest;
    let names = [short(name).to_string(), bare(name)];
    let name = names.iter().find(|n| f.width(super::pen::small(), n) <= room).cloned().unwrap_or_else(|| f.fit(super::pen::small(), &names[1], room));
    Face { name, level }
}

/// The key as it changes: other words come in the place of the old ones as those go, and it gets as wide as they take. A name that stays stands still while another level comes behind it.
#[derive(Default)]
pub struct Named {
    is: Face,
    was: Face,
    at: Option<Instant>,
    pub wide: Motion,
    /// What it says was worked out with.
    of: (String, Option<(Vec<String>, usize)>),
}
impl Named {
    /// One frame further. True while something of it changes. `under`: nobody sees it, for the list lies over it: it has its new words and its width at once. `comes`: a box is on its way back into it, and goes
    /// where it is; how hard one thinks of whom that was not known yet comes behind the name once that is there. (The key got wider under the box, whose edge jumped to there and turned back.)
    pub fn step(&mut self, a: &Agent, f: &Typography, now: Instant, stands: bool, under: bool, comes: bool) -> bool {
        let of = (a.models.name(), a.models.hard());
        let new = self.is.name.is_empty();
        let waits = comes && !stands && of.0 == self.of.0;
        if of != self.of && !waits || new {
            let face = face(f, &of.0, of.1.as_ref());
            self.of = of;
            if face != self.is {
                self.was = std::mem::replace(&mut self.is, face);
                self.at = Some(now);
                self.wide.aim_at(self.is.wide(f), now);
            }
        }
        self.wide.advance(now, &WIDENS, 0.05);
        if stands || under || new {
            self.wide.set(self.wide.target);
        }
        if stands || under || new || self.at.is_some_and(|at| now.saturating_duration_since(at).as_secs_f32() >= SWAPS) {
            self.at = None;
        }
        self.changes()
    }
    fn changes(&self) -> bool {
        self.at.is_some() || self.wide.moving()
    }
    /// How hard it thinks, 0 to 1 of what it can.
    pub fn how_hard(&self) -> Option<f32> {
        self.of.1.as_ref().map(|(all, at)| *at as f32 / (all.len() - 1).max(1) as f32)
    }
    #[cfg(test)]
    pub fn is(&self) -> (&Face, f32) {
        (&self.is, self.wide.value)
    }
}

/// How the field stands: all of it that moves by itself, a frame further each time (`Fields::step`).
pub struct Fields {
    /// What is dictated, until its last word is there and the field's own lines take over.
    said: Option<Dictated>,
    /// The text as a dictation left it.
    left: Option<String>,
    /// What stands after what is said: all of the text in its lines, and where in it that begins.
    after: Option<(String, std::rc::Rc<Vec<String>>, usize)>,
    /// How many lines are seen, and which is the first of them. For what is dictated there is room before it is said (`room`), so no line that comes lifts what
    /// stands there; and it stays as long as the words do.
    pub lines: Motion,
    room: usize,
    pub first: Motion,
    turn: Motion,
    /// How far the microphone has turned into the bars that hear, the voice in them, and how high they stand.
    hears: Motion,
    voice: bar::Voice,
    bars: [Motion; 5],
    /// Where the next letter goes, and what was written when it went there; how much there is of the line that says so.
    caret: violet::select::Caret,
    wrote: String,
    shown: f32,
    pub go: lines::Turning,
    at: Option<Instant>,
}
impl Default for Fields {
    fn default() -> Fields {
        let still = Motion::at(0.);
        Fields { said: None, left: None, after: None, lines: Motion::at(1.), room: 1, first: still, turn: still, hears: still, voice: Default::default(), bars: [Motion::at(DOT); 5], caret: Default::default(), wrote: String::new(), shown: 0., go: lines::Turning::of("", SIGN), at: None }
    }
}

/// Where in the text each of its lines begins. (A line ends where a space or a line's end was taken out, or in a word no line has
/// room for.)
fn starts(text: &str, rows: &[String]) -> Vec<usize> {
    let mut at = 0;
    rows.iter().map(|row| {
        let from = at;
        at += row.len();
        if text[at.min(text.len())..].starts_with([' ', '\n']) {
            at += 1;
        }
        from
    }).collect()
}
/// The line in which the letter `at` stands, and how far into it.
pub fn stands_in(text: &str, rows: &[String], at: usize) -> (usize, usize) {
    let starts = starts(text, rows);
    let row = starts.iter().rposition(|s| *s <= at).unwrap_or(0);
    (row, (at - starts.get(row).copied().unwrap_or(0)).min(rows.get(row).map_or(0, String::len)))
}
/// What is said, in the field: the lines before the one it goes on in are the field's own.
struct Dictated {
    words: Words,
    /// Where in the text the line begins that is gone on in, and how many lines stand before it.
    from: usize,
    lines: usize,
    text: String,
    /// How much of the text was there before.
    before: usize,
}

/// What is said into the field: as much of it as is understood, since when that has not changed, and whether somebody still listens.
fn said_here(a: &Agent, now: Instant) -> Option<(&str, Instant, bool)> {
    match &a.composer.dictation {
        Some(d) => Some((&d.heard, d.changed, !d.finishing)),
        // (a talk that is read along in the chat: what is understood of it can change until it stands in a tile of its own)
        None => a.reads_along().then_some((&a.hearing, now, true)),
    }
}

impl Fields {
    /// How far along its line the caret stands.
    #[cfg(test)]
    pub fn caret_x(&self) -> f32 {
        self.caret.x()
    }
    /// A dictation ended and left this text.
    pub fn left(&mut self, text: &str) {
        self.left = Some(text.into());
    }
    /// What was dictated was thrown away, and this text is what stood there before.
    pub fn undone(&mut self, text: &str) {
        (self.left, self.room) = (Some(text.into()), 1);
    }
    /// One frame further. `rows`: all that is written, in its lines. True while something of it moves, or somebody is heard.
    pub fn step(&mut self, a: &Agent, f: &Typography, rows: &[String], now: Instant, stands: bool) -> bool {
        let edit = &a.composer;
        let dt = self.at.replace(now).map_or(0., |at| now.saturating_duration_since(at).as_secs_f32());
        let mut moves = false;
        // ---- the words
        let here = said_here(a, now);
        match here {
            Some((heard, changed, listens)) => {
                let text = crate::dictate::joined(&edit.draft, heard, crate::chat::MOST_WRITTEN);
                let begin = || {
                    let (row, into) = stands_in(&edit.whole(), rows, edit.draft.len());
                    let from = edit.draft.len() - into;
                    let mut words = Words::new(written(), WRITTEN_W);
                    words.say(f, &edit.draft[from..], now);
                    words.settle();
                    Dictated { words, from, lines: row, text: String::new(), before: edit.draft.len() }
                };
                // (one right after the other: the text before is another one)
                if self.said.as_ref().is_some_and(|s| s.before != edit.draft.len()) {
                    self.said = None;
                }
                let said = self.said.get_or_insert_with(begin);
                said.text = text;
                let hears = listens && now.saturating_duration_since(changed) < SURE_AFTER;
                let all = &said.text[said.from..];
                let sure = if hears { super::talk::last_words(all, UNSURE).max(said.before.saturating_sub(said.from).min(all.len())) } else { all.len() };
                let sure = (0..=sure).rev().find(|&i| all.is_char_boundary(i)).unwrap_or(0);
                said.words.hear(f, &all[..sure], &all[sure..], now);
                self.left = None;
            }
            None => {
                // it is over: its words stay as they stand, or go, and then the lines are the field's own
                let over = self.left.as_deref() == Some(edit.draft.as_str());
                if let Some(said) = self.said.as_mut().filter(|_| over) {
                    if said.text != edit.draft {
                        said.text = edit.draft.clone();
                        said.from = said.from.min(said.text.len());
                    }
                    said.words.hear(f, said.text.get(said.from..).unwrap_or(""), "", now);
                } else {
                    self.said = None;
                }
            }
        }
        if let Some(said) = &mut self.said {
            if said.words.step(now) {
                moves = true;
            } else if here.is_none() {
                self.said = None;
            }
        }
        // ---- what stands after it, set as if all of it were there already
        self.after = match &self.said {
            Some(said) if !edit.rest.is_empty() => {
                let gap = if said.text.len() > said.before { crate::dictate::between(&said.text, &edit.rest) } else { "" };
                let text = format!("{}{gap}{}", said.text, edit.rest);
                let from = said.text.len() + gap.len();
                match self.after.take() {
                    Some(was) if was.0 == text => Some((was.0, was.1, from)),
                    _ => {
                        let rows = std::rc::Rc::new(set(f, &text));
                        Some((text, rows, from))
                    }
                }
            }
            _ => None,
        };
        // ---- the lines
        let count = self.count(rows);
        let (x, line) = self.end(a, f, rows);
        let goes = |m: &mut Motion, to: f32, by: &Spring, near: f32| {
            if stands {
                m.set(to);
            } else {
                m.aim_at(to, now);
                m.advance(now, by, near);
            }
            m.moving()
        };
        // (lines are drawn on whole pixels: they do not creep into their places)
        let lifts = |m: &mut Motion, to: f32| {
            if stands {
                m.set(to);
            } else {
                m.aim_at(to, now);
                m.advance_evenly(now, &GROWS, motion::EVENLY / ROW);
            }
        };
        self.room = match () {
            _ if edit.dictation.is_some() => self.room.max(if count > SAID_IN { ROWS } else { SAID_IN }),
            _ if edit.draft.is_empty() && edit.rest.is_empty() => 1,
            _ => self.room,
        };
        lifts(&mut self.lines, count.clamp(self.room, ROWS.max(self.room)) as f32);
        // (the line one writes in is always seen, and as much as there is under it)
        let least = (line + 1).saturating_sub(ROWS);
        let first = (self.first.target as usize).clamp(least, line.max(least)).min(count.saturating_sub(ROWS));
        lifts(&mut self.first, first as f32);
        // ---- the keys
        let on = here.is_some_and(|s| s.2);
        let takes_back = edit.dictation.as_ref().is_some_and(|d| !d.finishing);
        moves |= goes(&mut self.turn, f32::from(u8::from(takes_back)), &TURNS, 0.002);
        moves |= goes(&mut self.hears, f32::from(u8::from(on)), &lines::TURNS, 0.002);
        if on || self.hears.value > 0. {
            moves |= self.voice.step(if on { a.level } else { 0. }, dt);
            for (i, bar) in self.bars.iter_mut().enumerate() {
                let out = (i as f32 - 2.).abs() / 2.;
                moves |= goes(bar, DOT + (HIGHEST - DOT) * BARS[i] * self.voice.at(OUT * out), &FOLLOWS, 0.05);
            }
        } else {
            (self.voice, self.bars) = (Default::default(), [Motion::at(DOT); 5]);
        }
        // ---- where the next letter goes (in an empty field it stands before the hint, and touches no letter of that)
        let whole = edit.whole();
        // (beside letters it keeps clear of the one it follows, or of the word it stands before)
        let (before, after) = (self.said.as_ref().map_or(&edit.draft, |s| &s.text).chars().last(), edit.rest.chars().next());
        let x = if whole.is_empty() && self.said.is_none() { -violet::select::BEFORE } else { x.min(WRITTEN_W) + violet::select::clear(before, after) };
        if whole != self.wrote || stands {
            self.wrote = whole;
            self.caret.stands(x, line, now);
        } else {
            self.caret.goes(x, line, now);
        }
        moves |= self.caret.step(now);
        // (who dictates sees the words come: nothing has to say where)
        let there = f32::from(u8::from(edit.typing && !on));
        self.shown = if stands { there } else { self.shown + (there - self.shown).clamp(-dt / 0.15, dt / 0.15) };
        moves |= self.shown != there;
        moves | self.go.step(now) || on
    }
    /// All the lines there are.
    fn count(&self, rows: &[String]) -> usize {
        let said = self.said.as_ref().map_or(rows.len(), |s| s.lines + s.words.rows().max(1));
        self.after.as_ref().map_or(said, |a| a.1.len().max(said))
    }
    /// Where one writes, behind the last word that is there: how far along its line, and which line of all.
    fn end(&self, a: &Agent, f: &Typography, rows: &[String]) -> (f32, usize) {
        match &self.said {
            Some(s) => {
                let (x, y) = s.words.end(f);
                (x, s.lines + (y / written().line).round() as usize)
            }
            None => {
                let (row, into) = stands_in(&a.composer.whole(), rows, a.composer.draft.len());
                (rows.get(row).map_or(0., |r| f.width(written(), &r[..into])), row)
            }
        }
    }
    /// The field's height changes: what stands over it does, too.
    pub fn grows(&self) -> bool {
        self.lines.moving() || self.first.moving()
    }
    /// It is not on the page: it stands as it will.
    pub fn stand(&mut self) {
        self.lines.set(self.lines.target);
        self.first.set(self.first.target);
        self.said = None;
    }
    #[cfg(test)]
    pub fn words(&self) -> Option<(usize, usize)> {
        self.said.as_ref().map(|s| s.words.count())
    }
}

pub struct Field<'a> {
    pub hint: &'a str,
    pub go: GoKey,
    /// Something goes on that an answer is written for: what is typed can be told at once or after it.
    pub choice: bool,
    /// What the words are about.
    pub about: Option<&'a About>,
}

/// How high the field is with what is written in it. It grows and shrinks smoothly, from its foot.
pub fn height(p: &Pen, a: &Agent, choice: bool, about: bool) -> f32 {
    let v = &a.composer.view;
    let more = over_words(about, v.picture.is_some(), choice && has_words(a));
    let mut tall = v.tall.get();
    if !v.settled.get() || motion::reduced() {
        tall.set(more);
    } else if tall.target != more {
        tall.to(more, more > tall.value, 0., p.now);
    }
    let more = tall.advance(p.now);
    v.tall.set(tall);
    v.slid.set(v.slid.get() | FIELD);
    fp::snap(TOP + KEYS + ROW * v.field.borrow().lines.value + more)
}
/// Something is written, or was said.
pub fn has_words(a: &Agent) -> bool {
    !a.composer.view.aside.get() && has_own_words(a)
}
fn has_own_words(a: &Agent) -> bool {
    !a.composer.draft.trim().is_empty() || !a.composer.rest.trim().is_empty() || a.composer.dictation.as_ref().is_some_and(|d| !d.heard.trim().is_empty())
}

/// What is written, in the lines it takes. (A long text is set anew only when it changed.)
pub fn rows(view: &View, f: &Typography, draft: &str) -> std::rc::Rc<Vec<String>> {
    let mut last = view.written.borrow_mut();
    if last.0 != draft {
        *last = (draft.into(), std::rc::Rc::new(set(f, draft)));
    }
    last.1.clone()
}
fn set(f: &Typography, draft: &str) -> Vec<String> {
    let (style, mut rows, mut row) = (written(), Vec::new(), String::new());
    for ch in draft.chars() {
        if ch == '\n' {
            rows.push(std::mem::take(&mut row));
            continue;
        }
        row.push(ch);
        if row.len() > ch.len_utf8() && f.width(style, row.trim_end()) > WRITTEN_W {
            // the word that no longer fits goes to the next line; one that never would is broken
            match row.trim_end().rfind(' ') {
                Some(space) => {
                    let tail = row.split_off(space + 1);
                    row.truncate(space);
                    rows.push(std::mem::replace(&mut row, tail));
                }
                None => {
                    row.pop();
                    rows.push(std::mem::replace(&mut row, ch.to_string()));
                }
            }
        }
    }
    rows.push(row);
    rows
}

/// The plus as a key: what its menu comes out of. `floor`: where the field ends.
pub fn plus_key(floor: f32) -> menus::Out {
    menus::Out { at: (PLUS_X - LOWER / 2., floor - IN - (SIDE + LOWER) / 2., LOWER, LOWER), corner: LOWER / 2., fill: BOX, said: true }
}
/// The key the list of who answers comes out of, where it stands and as wide as it will be. (It may still be on its way there: `Named`.)
pub fn pill(p: &Pen, floor: f32) -> menus::Out {
    menus::Out { at: (PILL.0, floor - IN - (SIDE + PILL.1) / 2., p.view.named.borrow().wide.target, PILL.1), corner: PILL.1 / 2., fill: KEY, said: true }
}

/// Where the field is, its foot at `foot`; and the white key in it.
pub(super) fn boxed(p: &Pen, a: &Agent, foot: f32, what: &Field) -> Box4 {
    let h = height(p, a, what.choice, what.about.is_some());
    (X, foot - h, W, h)
}
pub(super) fn go_at(foot: f32) -> Box4 {
    (GO, foot - IN - SIDE, SIDE, SIDE)
}

/// The field, its foot at `foot`. How high it is.
pub fn field(p: &mut Pen, a: &Agent, foot: f32, what: &Field) -> f32 {
    let (_, top, _, h) = boxed(p, a, foot, what);
    p.soft(X, top, W, h, CORNER, BOX);
    p.hit(Hit::Field, X, top, W, h);
    // all of it stands on the field, from its foot up: what is new comes from behind its upper edge
    p.within((X, top, W, h), |p| p.on(BOX, |p| inside(p, a, foot, what)));
    if p.view.stirs.get() & FIELDS != 0 {
        // (the lines, and the keys)
        let text = ROW * p.view.field.borrow().lines.value;
        p.lives(X + WORDS - 10., foot - KEYS - text - 6., WRITTEN_W + 20., text + 16., 0);
        p.lives(PLUS_X - LOWER / 2. - 2., foot - IN - SIDE - 2., LOWER + 4., SIDE + 4., 0);
        p.lives(MIC - 2., foot - IN - SIDE - 2., GO + SIDE - MIC + 4., SIDE + 4., 0);
        if p.view.named.borrow().changes() {
            p.lives(PILL.0 - 2., foot - IN - (SIDE + PILL.1) / 2. - 2., MIC - PILL.0, PILL.1 + 4., 0);
        }
    }
    h
}

/// What stands in it.
pub(super) fn inside(p: &mut Pen, a: &Agent, foot: f32, what: &Field) {
    let (edit, v) = (&a.composer, &a.composer.view);
    let keys = foot - IN - SIDE;
    let all = if v.aside.get() { std::rc::Rc::new(vec![String::new()]) } else { rows(v, p.f, &edit.whole()) };
    let field = v.field.borrow();
    let words = fp::snap(foot - KEYS - ROW * field.lines.value);
    let x = X + WORDS;
    let dictates = edit.dictation.as_ref().is_some_and(|d| !d.finishing);
    // ---- what is written, and what is said after it. The line that comes is seen as far as the field has grown: down to the keys
    // (over it there is a little room for what reaches out of a line, but not for the line above)
    let over = if field.first.value > 0. { 0. } else { 3. };
    p.within((X, words - over, W, keys - 3. - words + over), |p| {
        let y = |row: usize| words + fp::snap(ROW * (row as f32 - field.first.value));
        let own = field.said.as_ref().map_or(all.len(), |s| s.lines.min(all.len()));
        let seen = |i: &usize| (field.first.value - 1. ..field.first.value + field.lines.value + 0.99).contains(&(*i as f32));
        for (i, row) in all[..own].iter().enumerate().filter(|(i, _)| seen(i)) {
            p.text(written(), row, x, y(i), INK);
        }
        if let Some((text, rows, from)) = &field.after {
            let ink = p.ink(INK);
            for (i, (row, start)) in rows.iter().zip(starts(text, rows)).enumerate().filter(|(i, _)| seen(i)) {
                if start + row.len() > *from {
                    let before = row[..from.saturating_sub(start).min(row.len())].chars().count();
                    p.f.label_part(p.cv, written(), row, before..usize::MAX, x, y(i) + p.down, ink);
                }
            }
        }
        if let Some(said) = &field.said {
            said.words.draw(p.cv, p.f, x, y(said.lines) + p.down, INK, p.seen);
        }
        // (a line that goes out over the first one goes softly: into the field, not under a knife)
        let rolls = field.first.value.fract();
        if rolls > 0. {
            // (only as wide as the words: beside them are the field's round corners)
            let (r, k) = (p.rect(x - 4., words, WRITTEN_W + 12., 10.), (6. * rolls * (1. - rolls)).min(1.));
            let c = p.ink(BOX);
            for y in r.y0..r.y1 {
                let there = 1. - (y - r.y0) as f32 / r.height() as f32;
                p.cv.blend_span_weight(y, r.x0, r.x1, c, (k * there * 256.) as u32);
            }
        }
        let said = a.reads_along() && !v.aside.get();
        // (nor does a hint stand under words that are on their way out)
        let free = field.said.as_ref().is_none_or(|s| s.words.rows_seen() == 0);
        if !has_words(a) && free {
            let hint = if dictates || said { "Say it" } else if v.picture.is_some() { "Ask something about it" } else { what.hint };
            // (another one comes where the one before it stood, once that has gone. Of two pages under a finger each has its own)
            let mut is = v.hint.borrow_mut();
            if v.pulled() || v.on_its_way() {
                *is = (hint.into(), None);
            } else if is.0 != hint && p.whole {
                let was = std::mem::replace(&mut is.0, hint.into());
                is.1 = Some((was, p.now)).filter(|w| !w.0.is_empty() && v.settled.get() && !motion::reduced());
            }
            let k = is.1.as_ref().map_or(1., |w| p.now.saturating_duration_since(w.1).as_secs_f32() / HINTS);
            if k >= 1. {
                is.1 = None;
            }
            match &is.1 {
                Some((was, _)) if k < 0.4 => p.faded(1. - k / 0.4, |p| {
                    p.line(written(), was, x, words, WRITTEN_W, HINT);
                }),
                _ => p.faded(((k - 0.4) / 0.6).min(1.), |p| {
                    p.line(written(), hint, x, words, WRITTEN_W, HINT);
                }),
            }
        } else if p.whole {
            *v.hint.borrow_mut() = Default::default();
        }
        // (nor does a new line come under one: as long as the field has no room for all of it, it ends softly. The line over it
        // is not touched)
        let last = field.first.target + field.lines.target;
        let short = (last - field.first.value - field.lines.value).clamp(0., 1.);
        super::hold::field(p, a, all.iter().zip(starts(&edit.whole(), &all)).enumerate().map(|(i, (row, from))| violet::select::Line { from, to: from + row.len(), x, y: y(i) + p.down }).collect());
        let own = if v.hold.borrow().has_caret() { 0. } else { field.shown };
        let seen = own * if field.caret.line() as f32 + 1. < last { 1. } else { (1.4 - 1.6 * short).clamp(0., 1.) };
        if seen > 0. {
            p.caret(written(), x + field.caret.x(), y(field.caret.line()), field.caret, seen);
        }
        if short > 0.01 {
            let from = words + ROW * (last - 1. - field.first.value);
            let r = p.rect(x - 4., from, WRITTEN_W + 12., keys - 3. - from);
            let c = p.ink(BOX);
            for y in r.y0..r.y1 {
                let down = (y - r.y0 + 1) as f32 / r.height() as f32;
                p.cv.blend_span_weight(y, r.x0, r.x1, c, ((short * 2.5).min(1.) * down.sqrt() * 256.) as u32);
            }
        }
    });
    // ---- what goes with it, over the words: the application, the picture, when it is to be told
    let mut over = words - OVER_WORDS;
    if let Some(about) = what.about {
        over -= ABOUT;
        about_line(p, about, over, about_there(v, p.now));
        p.hit(Hit::Untag, GO, over + ABOUT / 2. - SIDE / 2., SIDE, SIDE);
        over -= OVER_WORDS;
    }
    if let Some(picture) = v.picture.as_ref() {
        over -= PICTURE;
        let (x, y) = (X + OVER_IN, over);
        thumb(p, &picture.thumb, x, y);
        // (its cross stands in its corner, 4 from both edges: over them it stood in the field's own)
        p.round_key(&Hit::NoPicture, x + PICTURE - 24., y + 4., 20., BOX, "x", 12., 2., INK);
        p.hit(Hit::NoPicture, x + PICTURE - 40., y - 8., 52., 52.);
        over -= OVER_IN;
    }
    if what.choice && has_words(a) {
        over -= LOWER;
        let mut x = X + OVER_IN;
        for (word, at_once) in [("Now", true), ("After this", false)] {
            let chosen = v.at_once == at_once;
            let w = p.width(super::pen::small(), word) + LOWER;
            let how = p.feels(&Hit::When(at_once), (x, over, w, LOWER));
            let at = how.rect(x, over, w, LOWER);
            p.blob(at, at.3 / 2., lit(if chosen { WHITE } else { KEY }, how.tone));
            p.text(super::pen::small(), word, x + LOWER / 2., over + 8., if chosen { BLACK } else { INK });
            p.hit(Hit::When(at_once), x, over - 8., w, LOWER + 12.);
            x += w + APART_KEYS;
        }
    }
    // ---- the keys. The plus turns into the cross that takes back what was dictated, and closes its menu
    // (they stand on the foot of the box, wherever that is: bar.rs `foot`)
    let (foot, keys) = (foot - v.keys_up.get(), keys - v.keys_up.get());
    let menu = v.menu_in.get().at_now(p.now) * if v.menu_was.get() == Menu::Plus { 1. } else { 0. };
    let left = if dictates { Hit::Drop } else { Hit::Plus };
    // (its ground comes with the finger)
    let down = v.alive.borrow().of(&left).down;
    let (dx, dy) = p.alive(&left, (PLUS_X - LOWER / 2., keys + (SIDE - LOWER) / 2., LOWER, LOWER), violet::mix(BOX, WHITE, 0.07 * down.clamp(0., 1.)) | 0xff00_0000);
    plus(p, PLUS_X + dx, keys + 22. + dy, PLUS, field.turn.value.max(menu));
    p.hit(left, X, keys - 6., PILL.0 - X - 2., 60.);
    who(p, a, foot);
    // ---- the microphone: while it hears its ground is a step lighter, and its sign is five bars
    // (a list lies over it: it goes under that, and nothing of its round is seen beside the corner of the box)
    let hears = field.hears.value;
    let fill = violet::mix(KEY, DOWN, hears.clamp(0., 1.)) | 0xff00_0000;
    let under = if menus::lists(v.menu_was.get()) { v.menu_in.get().at_now(p.now) } else { 0. };
    p.faded(1. - under, |p| {
        let (dx, dy) = p.alive(&Hit::Mic, (MIC, keys, SIDE, SIDE), fill);
        lines::hears(p, (MIC + dx, keys + dy, SIDE, SIDE), hears, field.bars.map(|b| (DOT - THINNER * (b.value - DOT), b.value)), APART, INK);
        p.hit(Hit::Mic, MIC - 2., keys - 6., 48., 60.);
    });
    // ---- the round one: always white. (On its way to the bar of the page one talks on, and back, it is one with the key there: bar.rs `foot`)
    drop(field);
    if v.voice.get().value() <= 0. {
        go_key(p, keys, go_says(p, a, what));
        p.hit(Hit::Go, GO - 2., keys - 6., X + W - GO + 2., 60.);
    }
}
/// The sign in the white key. None: the last word is still on its way.
pub(super) fn go_says(p: &Pen, a: &Agent, what: &Field) -> &'static str {
    let edit = &a.composer;
    let waits = edit.dictation.as_ref().or(edit.late.as_ref().map(|l| &l.it)).filter(|d| d.sends).and_then(|d| d.ended).map_or(0., |at| p.now.saturating_duration_since(at).as_secs_f32());
    match what.go {
        _ if waits > 0.25 => "",
        GoKey::Talk => "voice",
        GoKey::Send => "up",
        GoKey::Stop => "stop",
    }
}
/// Who answers, and how hard it thinks: the list of both comes out of it.
fn who(p: &mut Pen, a: &Agent, foot: f32) {
    // (on whole pixels as it gets wider: the arrow goes with it)
    let at = (PILL.0, foot - IN - (SIDE + PILL.1) / 2., fp::snap(p.view.named.borrow().wide.value), PILL.1);
    let how = p.feels(&Hit::Pick, at);
    let ground = how.rect(at.0, at.1, at.2, at.3);
    p.blob(ground, ground.3 / 2., lit(KEY, how.tone));
    p.on(KEY, |p| who_words(p, a, at));
    p.hit(Hit::Pick, at.0 - APART_KEYS / 2., foot - IN - SIDE - 6., at.2 + APART_KEYS, 60.);
}
/// What stands in it. (The list that comes out of it has it once more, on the very same spot: menus.rs `listed`.)
pub fn who_words(p: &mut Pen, a: &Agent, (x, y, w, h): Box4) {
    let named = p.view.named.borrow();
    let (ink, soft) = if a.session.is_some() { (INK, SOFT) } else { (HINT, HINT) };
    let (k, stays) = (turned(named.at, p.now), named.was.name == named.is.name);
    p.within((x + 8., y, (w - 8. - ROUND_WORD.1 / 2. - ROUND_WORD.2 - ROUND_WORD.3).max(0.), h), |p| {
        let (x, y) = (x + ROUND_WORD.0, y + 8.);
        for (face, k, is) in [(&named.was, 1. - k, false), (&named.is, k, true)] {
            if is || !stays {
                p.text_soft(super::pen::small(), &face.name, x, y, ink, if stays { 1. } else { k });
            }
            if !face.level.is_empty() {
                let at = x + face.level_at(p.f);
                p.text_soft(super::pen::small(), &face.level, at, y, soft, k);
            }
        }
    });
    let (cx, cy) = (x + w - ROUND_WORD.3 - ROUND_WORD.2 / 2., y + 18.);
    let (s, c) = (fp::SCALE, p.ink(SOFT));
    // (8 across with its round ends)
    for dx in [-3.2, 3.2] {
        p.cv.line((cx + dx) * s, (cy + p.down - 1.6) * s, cx * s, (cy + p.down + 1.6) * s, 1.6 * s, c);
    }
}

/// The same as it is carried by the body the key becomes (poured.rs): each in one colour.
pub(super) fn who_masks(p: &Pen, a: &Agent, (x, y, w, _): Box4) -> Vec<(fp::carried::Mask, u32)> {
    let (named, at) = (p.view.named.borrow(), y + 8.);
    let (ink, soft) = if a.session.is_some() { (INK, SOFT) } else { (HINT, HINT) };
    let mut all = vec![(super::poured::line(p, &named.is.name, x + ROUND_WORD.0, at), ink)];
    if !named.is.level.is_empty() {
        all.push((super::poured::line(p, &named.is.level, x + ROUND_WORD.0 + named.is.level_at(p.f), at), soft));
    }
    let (cx, cy, s) = (x + w - ROUND_WORD.3 - ROUND_WORD.2 / 2., y + 18. + p.down, fp::SCALE);
    all.push((fp::carried::Mask::of(fp::studio::rect(cx - 6., cy - 6., 12., 12.), |cv, dx, dy| {
        for side in [-3.2, 3.2] {
            cv.line((cx + side) * s + dx as f32, (cy - 1.6) * s + dy as f32, cx * s + dx as f32, (cy + 1.6) * s + dy as f32, 1.6 * s, WHITE);
        }
    }), SOFT));
    all
}

/// The plus, `side` across with its round ends, `turn` of the way to a cross.
fn plus(p: &mut Pen, cx: f32, cy: f32, side: f32, turn: f32) {
    let (s, c) = (fp::SCALE, p.ink(INK));
    let half = side / 2. - 0.8;
    for quarter in 0..2 {
        let a = (turn + 2. * quarter as f32) * std::f32::consts::FRAC_PI_4;
        let (dx, dy) = (half * a.cos(), half * a.sin());
        p.cv.line((cx - dx) * s, (cy + p.down - dy) * s, (cx + dx) * s, (cy + p.down + dy) * s, 1.6 * s, c);
    }
}

/// (562 of the canvas; the owner, 26 December: "I don't like how the icon flows over the screen to it, it should not move but appear".) So long after the step itself began to come,
/// and in so long, it comes into focus where it stands.
const ABOUT_WAITS: f32 = 0.12;
const ABOUT_COMES: f32 = 0.24;
/// How far what the words are about is there.
fn about_there(v: &View, now: Instant) -> f32 {
    let Some(at) = v.tagged.get() else { return 1. };
    let k = (now.saturating_duration_since(at).as_secs_f32() - PAGE_GOES - ABOUT_WAITS) / ABOUT_COMES;
    if k >= 1. {
        v.tagged.set(None);
    }
    fp::spring::bezier([0.3, 0.1, 0.3, 1.], k.clamp(0., 1.))
}
/// It, the upper edge of its line at `y`; `k` of it is there.
fn about_line(p: &mut Pen, about: &About, y: f32, k: f32) {
    let tone = p.tone(&Hit::Untag, (GO, y + ABOUT / 2. - SIDE / 2., SIDE, SIDE));
    if k <= 0.004 {
        return;
    }
    let (cross, x) = (violet::mix(SOFT, WHITE, tone) | 0xff00_0000, X + WORDS);
    p.sign_soft("x", (GO, y + ABOUT / 2. - SIDE / 2., SIDE, SIDE), 16., 1.8, cross, k, 1.);
    select::named(p, &about.name, &about.sign, &about.title, (x, y), GO - x, INK, k);
}

/// A picture 56 by 56, whose corners are the field's less the gap between them.
fn thumb(p: &mut Pen, px: &[u32], x: f32, y: f32) {
    const SIDE: usize = crate::look::THUMB;
    let r = p.rect(x, y, SIDE as f32 / fp::SCALE, SIDE as f32 / fp::SCALE);
    let cut = violet::corner::Cut::new(r, (CORNER - OVER_IN) * fp::SCALE, violet::corner::CURVE);
    let clip = r.intersect(p.cv.clip());
    for sy in clip.y0..clip.y1 {
        for sx in clip.x0..clip.x1 {
            let i = (sy - r.y0) as usize * SIDE + (sx - r.x0) as usize;
            p.cv.blend(sx, sy, px.get(i).copied().unwrap_or(BLACK), f32::from(cut.at(sx, sy)) / 255. * p.seen);
        }
    }
}

/// The white round key at the end of the field. Its ground never changes, only its sign turns into another one. No sign: the last word is still on its way.
fn go_key(p: &mut Pen, y: f32, sign: &'static str) {
    let how = p.feels(&Hit::Go, (GO, y, SIDE, SIDE));
    let at = how.rect(GO, y, SIDE, SIDE);
    p.blob(at, at.3 / 2., lit(WHITE, how.tone));
    let mut go = p.view.field.borrow().go;
    if go.is() != sign && p.whole {
        let moves = p.view.settled.get() && !motion::reduced();
        if moves { go.turn(sign, SIGN, p.now) } else { go = lines::Turning::of(sign, SIGN) }
        p.view.field.borrow_mut().go = go;
        if moves {
            // (it goes on by itself from the next frame on)
            p.view.stirs.set(p.view.stirs.get() | FIELDS);
            p.view.stirred.set(p.view.stirred.get() | FIELDS);
        }
    }
    lines::draw(p, &go, at, how.scale(SIDE, SIDE), BLACK);
    p.faded(go.waits(), |p| turning(p, GO + 11., y + 11., 22., BLACK));
}

/// The search over the chats: the same field, with its sign before the words. Its foot at `foot`.
pub fn search(p: &mut Pen, a: &Agent, foot: f32) {
    let v = &a.composer.view;
    let top = foot - LOW;
    p.round(X, top, W, LOW, LOW / 2., BOX);
    p.sign("search", X + SOUGHT.0, top + 18., 20., 1.6, HINT);
    let (x, y) = (X + SOUGHT.1, top + 18.);
    if v.search.is_empty() {
        p.text(super::pen::small(), "Search", x, y, HINT);
    } else {
        p.line(super::pen::small(), &v.search, x, y, CLEARS - x - 8., INK);
    }
    super::hold::sought(p, x, y, CLEARS - 36.);
    p.hit(Hit::Search, X, top, W, LOW);
    // what is looked for goes with one touch, and with another one the search (as in both stores)
    let there = if v.search.is_empty() { v.seeks.get().value() } else { 1. };
    if there > 0. {
        let (dx, dy) = p.alive(&Hit::Clear, (CLEARS + 10. - LOWER / 2., top + (LOW - LOWER) / 2., LOWER, LOWER), violet::mix(BOX, WHITE, 0.07 * v.alive.borrow().of(&Hit::Clear).down.clamp(0., 1.)) | 0xff00_0000);
        p.sign_soft("x", (CLEARS + dx, top + 18. + dy, 20., 20.), 20., 1.6, SOFT, there, 0.6);
        p.hit(Hit::Clear, CLEARS + 10. - 28., top, 56., LOW);
    }
}

/// The keyboard as far up as it is, on its tray; beside the round corners of that is the page (what scrolls has gone into the black by then: `Pen::scrolls`).
pub fn keyboard(p: &mut Pen, a: &Agent, keys: &Keyboard, up: f32) {
    if up <= 0. || !p.whole {
        return;
    }
    if a.composer.typing || p.view.seeking {
        // (and every touch there is, while a menu of it stands: those come from further down)
        p.hit(Hit::Keys, 0., keys_top(up), 360., kb::HEIGHT + kb::BELOW);
    }
    if up >= 1. {
        return keys.draw_dark_keys(p.cv);
    }
    // drawn as it stands into a canvas of its own, then put as far down as it still is
    // (what of the page is beside its corners there goes under them first)
    let down = fp::px((1. - up) * keys_go());
    let mut s = a.composer.scratch(p.cv.w, p.cv.h);
    motion::raised(&mut s, p.cv, kb::TOP, down, kb::TRAY_CORNER);
    keys.draw_dark_keys(&mut s);
    motion::lowered(p.cv, &s, kb::TOP, down);
}

/// The letter over a pressed key, large: over everything, the field above the keys too.
pub fn preview(p: &mut Pen, a: &Agent, keys: &Keyboard, up: f32) {
    if up >= 1. && p.whole && (a.composer.typing || p.view.seeking) {
        keys.draw_letter(p.cv, true);
    }
}
