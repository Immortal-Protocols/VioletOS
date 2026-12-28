//! What stands on the page of a conversation, one under the other: your words in tiles at the right, its words over the
//! whole width with the ring over the newest of them, what goes on, what was done and how long it took.
use super::grows::{self, doing, Grows, Says};
use fp::made::What;
use super::*;
use crate::work::{long, Steps};
use fp::{spring::Motion, words::Words};
use std::{collections::VecDeque, rc::Rc};

/// Your words: at most 276 wide with 10 over and under them and 16 beside, their right edge at 348, on the field's. (27 December: the owner, "refine spacing, padding etc. on messages in the
/// agent". What was measured and every distance on this page: docs/design/os-store/v22.md, the rules of space.)
const YOU_RIGHT: f32 = 348.;
const YOU_MOST: f32 = 276.;
const YOU_IN: (f32, f32) = (16., 10.);
const YOU_CORNER: f32 = 22.;
/// What a wish is for stands over it, a line as in the field (`select::named`): so high with the room under it.
const FOR_H: f32 = 24.;
/// Its words: 24 in at both sides.
pub const LEFT: f32 = 24.;
pub const WIDE: f32 = 312.;
/// The ring over them, its dust as far left as the words are, and the words 10 under it.
pub const RING: f32 = 30.;
pub const RING_X: f32 = LEFT - 5.;
pub const UNDER: f32 = 10.;
/// What belongs together is nearer than what does not: two things you said one after the other; what you said and its answer; an answer and what you say next.
const YOURS: f32 = 4.;
const ANSWERED: f32 = 20.;
const APART: f32 = 24.;
/// In an answer: between two paragraphs, and between a list's lines (the one before them belongs to them).
const PARAGRAPHS: f32 = 12.;
const LISTED: f32 = 12.;
/// The number of a list's line, and the words after it.
const NUMBER: f32 = 28.;

/// A line of words where it stands in its block.
pub struct Row {
    x: f32,
    y: f32,
    text: String,
    number: String,
    /// Addresses in your own words are softer.
    soft: bool,
}
/// A paragraph of an answer, or a line of a list in it: where it begins, the words of it, and which rows they take.
pub struct Part {
    x: f32,
    y: f32,
    number: String,
    soft: bool,
    words: String,
    rows: std::ops::Range<usize>,
    /// Its line as it was written, and how many empty ones stand before it.
    line: String,
    empty: usize,
}
/// Words set in lines, and how much room they take.
pub struct Set {
    rows: Vec<Row>,
    /// (of an answer; of your own words what was written)
    parts: Vec<Part>,
    words: String,
    w: f32,
    h: f32,
    /// The same as one text, for a finger that takes hold of it.
    plain: std::cell::OnceCell<super::hold::Plain>,
}
impl Set {
    pub fn plain(&self) -> &super::hold::Plain {
        self.plain.get_or_init(|| {
            if self.parts.is_empty() {
                // (your own words: pieces of a line that stand side by side are one)
                let mut lines: Vec<(f32, f32, String)> = Vec::new();
                for r in &self.rows {
                    match lines.last_mut().filter(|l| l.1 == r.y) {
                        Some(l) => l.2.push_str(&r.text),
                        None => lines.push((r.x, r.y, r.text.clone())),
                    }
                }
                return super::hold::plain([(String::new(), self.words.as_str(), lines.iter().map(|l| (l.0, l.1, l.2.as_str())).collect())].into_iter());
            }
            super::hold::plain(self.parts.iter().enumerate().map(|(n, p)| {
                let number = match p.number.as_str() { "" => String::new(), "•" => "• ".into(), n => format!("{n}. ") };
                let before = "\n".repeat(p.empty + usize::from(n > 0)) + &number;
                (before, p.words.as_str(), self.rows[p.rows.clone()].iter().map(|r| (r.x, r.y, r.text.as_str())).collect())
            }))
        })
    }
}

/// Words that were set before: a conversation is drawn in every frame while something in it moves; and the paragraphs of an
/// answer that grows, of which only the last one is new.
#[derive(Default)]
pub struct Rows(VecDeque<(u64, Rc<Set>)>, VecDeque<(u64, Rc<Vec<String>>)>);

impl Rows {
    /// An answer, set.
    pub fn answer(&mut self, f: &Typography, text: &str) -> Rc<Set> {
        let mut lines = std::mem::take(&mut self.1);
        let set = self.get(text, 1, || its(f, text, &mut lines));
        lines.truncate(120);
        self.1 = lines;
        set
    }
    fn get(&mut self, text: &str, kind: u8, set: impl FnOnce() -> Set) -> Rc<Set> {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut h = DefaultHasher::new();
        (text, kind).hash(&mut h);
        let key = h.finish();
        if let Some(hit) = self.0.iter().find(|r| r.0 == key) {
            return hit.1.clone();
        }
        let new = Rc::new(set());
        if self.0.len() >= 40 {
            self.0.pop_front();
        }
        self.0.push_back((key, new.clone()));
        new
    }
}

/// A line that belongs to a list: its number (or a dot) and its words.
fn listed(line: &str) -> Option<(String, &str)> {
    let line = line.trim_start();
    if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")).or_else(|| line.strip_prefix("• ")) {
        return Some(("•".into(), rest));
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    let rest = line[digits..].strip_prefix(['.', ')'])?.strip_prefix(' ')?;
    (1..=3).contains(&digits).then(|| (line[..digits].into(), rest))
}

/// One line of an answer in rows `w` wide, as it was set before.
fn wrapped(f: &Typography, words: &str, w: f32, known: &mut VecDeque<(u64, Rc<Vec<String>>)>) -> Rc<Vec<String>> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    (words, w.to_bits()).hash(&mut h);
    let key = h.finish();
    if let Some(hit) = known.iter().find(|k| k.0 == key) {
        return hit.1.clone();
    }
    let rows = Rc::new(wrap(f, said(), words, w));
    known.push_front((key, rows.clone()));
    rows
}

/// The words of a list's lines in an answer, one after the other.
pub fn steps(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split('\n').filter_map(|l| listed(l).map(|(_, words)| words.trim().to_string()))
}

/// What it said, as the page sets it: paragraphs, and lists with their numbers standing out to the left.
fn its(f: &Typography, text: &str, known: &mut VecDeque<(u64, Rc<Vec<String>>)>) -> Set {
    let text = text.replace("**", "").replace('`', "");
    let (mut rows, mut y, mut list): (Vec<Row>, f32, bool) = (Vec::new(), 0., false);
    let (mut parts, mut empty): (Vec<Part>, usize) = (Vec::new(), 0);
    for line in text.trim_end().split('\n') {
        // (an empty line is no line: it says that another paragraph begins)
        if line.trim().is_empty() {
            empty += 1;
            continue;
        }
        let whole = line;
        let line = line.trim_start_matches('#');
        let item = listed(line);
        if y > 0. {
            y += match (list, item.is_some()) {
                (_, true) => LISTED,
                (true, false) => PARAGRAPHS,
                _ => if empty > 0 { PARAGRAPHS } else { 0. },
            };
        }
        let item_before = list;
        list = item.is_some();
        let (mut number, words, x) = item.map_or((String::new(), line, 0.), |(n, rest)| (n, rest, NUMBER));
        // (how long it takes is said softly under the steps)
        let soft = item_before && !list && words.starts_with("About ") && words.len() < 40;
        let set = wrapped(f, words, WIDE - x, known);
        parts.push(Part { x, y, number: number.clone(), soft, words: words.into(), rows: rows.len()..rows.len() + set.len(), line: whole.into(), empty: std::mem::take(&mut empty) });
        for text in set.iter() {
            rows.push(Row { x, y, text: text.clone(), number: std::mem::take(&mut number), soft });
            y += said().line;
        }
    }
    Set { rows, parts, words: String::new(), w: WIDE, h: y, plain: Default::default() }
}

/// An answer that comes: its words one after the other, however fast they were written. Only the last paragraph is words that move;
/// all before it is the page's own, and so is all of it once the last word is there, dot for dot.
pub struct Coming {
    set: Rc<Set>,
    /// The paragraph that comes, its words, and since when; the one before while its last words are still on their way.
    at: usize,
    words: Option<(Words, Instant)>,
    before: Option<(usize, Words)>,
    /// How high it is, on its way: a new line lifts what is above it.
    high: Motion,
    whole: bool,
    /// It says why there is no answer.
    pub why: bool,
}
/// How much of words that are still being written is words already: the last of them may be half of one, but for a stop or a comma after it.
/// (A Mac that reads an answer aloud says that all of it is there when it has been spoken: "forty." was missing for a minute.)
fn written(words: &str) -> &str {
    let at = words.rfind(char::is_whitespace).unwrap_or(0);
    let last = words[at..].trim();
    let over = match last.chars().last() {
        Some(',' | ';' | ':' | '!' | '?' | '…' | ')' | '”') => true,
        // (not that of a number, an address or an abbreviation, which may go on)
        Some('.') => last.trim_end_matches('.').chars().all(|c| c.is_alphabetic() || matches!(c, '-' | '’' | '\'')) && last.chars().count() > 2,
        _ => false,
    };
    if over { words } else { &words[..at] }
}
/// What is new lifts what stands above it, in one movement.
pub const LIFT: fp::tokens::Spring = fp::spring::spring(0.42, 1.);
/// The room of a ring that has gone on to something new goes in the same movement: what stood under it goes one way, whichever way the page goes. How much of it is left after `t` seconds,
/// and how long that takes.
fn room_left(t: f32) -> f32 {
    let w = std::f32::consts::TAU / LIFT.response;
    motion::evenly(t, |t| (RING + UNDER) * (1. + w * t) * (-w * t).exp()) / (RING + UNDER)
}
pub const ROOM_GOES: f32 = 0.65;

impl Coming {
    /// `stands`: what is known of it by now is there already.
    pub fn new(set: Rc<Set>, stands: bool, f: &Typography) -> Coming {
        let at = if stands { set.parts.len().saturating_sub(1) } else { 0 };
        let mut it = Coming { at, words: None, before: None, high: Motion::at(0.), whole: false, why: false, set };
        if stands {
            let now = violet::frame::time();
            it.step(f, it.set.clone(), false, now);
            if let Some((words, _)) = &mut it.words {
                words.settle();
            }
            it.high.set(it.goal());
        }
        it
    }
    /// One frame further, with what is known by now; `whole`: that is all of it. True while something of it moves.
    pub fn step(&mut self, f: &Typography, set: Rc<Set>, whole: bool, now: Instant) -> bool {
        (self.set, self.whole) = (set, whole);
        self.at = self.at.min(self.set.parts.len().saturating_sub(1));
        let mut moves = false;
        while let Some(part) = self.set.parts.get(self.at) {
            let last = self.at + 1 == self.set.parts.len();
            // (a word that is still being written waits until it is one)
            let known = if last && !whole { written(&part.words) } else { &part.words };
            let room = WIDE - part.x;
            // (an address no line has room for is broken by the page, and stands there at once)
            if !last && part.words.split_whitespace().any(|w| w.len() > 24 && f.width(said(), w) > room) {
                self.at += 1;
                continue;
            }
            let (words, _) = self.words.get_or_insert_with(|| (Words::new(said(), room), now));
            words.say(f, known, now);
            moves |= words.step(now);
            let (all, begun) = words.count();
            if last || begun < all || all == 0 && !known.is_empty() {
                break;
            }
            // (its last words are on their way while the next paragraph begins)
            self.before = self.words.take().map(|w| (self.at, w.0));
            self.at += 1;
        }
        if let Some((_, words)) = &mut self.before {
            if words.step(now) { moves = true } else { self.before = None }
        }
        self.high.aim_at(self.goal(), now);
        self.high.advance_evenly(now, &LIFT, motion::EVENLY);
        moves || self.lifts()
    }
    /// How high it is with the lines that have begun.
    fn goal(&self) -> f32 {
        let rows = self.words.as_ref().map_or(0, |w| w.0.rows()).max(1);
        self.set.parts.get(self.at).map_or(0., |p| p.y) + said().line * rows as f32
    }
    pub fn lifts(&self) -> bool {
        self.high.moving()
    }
    /// All of it is there.
    pub fn done(&self) -> bool {
        self.whole && self.at + 1 >= self.set.parts.len() && self.before.is_none() && !self.lifts() && self.words.as_ref().is_none_or(|w| !w.0.moving() && w.0.count().0 == w.0.count().1)
    }
    /// The line it is at, over all of them.
    pub fn line(&self) -> usize {
        self.set.parts.get(self.at).map_or(0, |p| p.rows.start) + self.words.as_ref().map_or(0, |w| w.0.rows())
    }
    /// What of it has been seen, as it was written.
    pub fn so_far(&self) -> String {
        let mut out = String::new();
        let begun = self.words.as_ref().map_or(0, |w| w.0.count().1);
        for (n, part) in self.set.parts.iter().enumerate().take(self.at + usize::from(begun > 0)) {
            for _ in 0..part.empty + usize::from(n > 0) {
                out.push('\n');
            }
            if n < self.at {
                out.push_str(&part.line);
            } else {
                out.push_str(&part.line[..part.line.len() - part.words.len()]);
                out.push_str(&part.words.split_whitespace().take(begun).collect::<Vec<_>>().join(" "));
            }
        }
        out.trim_start_matches('\n').into()
    }
    /// Where something of it moves: from which height on, and how high.
    fn stir(&self) -> (f32, f32) {
        let line = said().line;
        let end = self.goal();
        let from = match &self.before {
            Some((n, words)) => self.set.parts[*n].y + line * words.rows().saturating_sub(4) as f32,
            None => (end - 4. * line).max(self.set.parts.get(self.at).map_or(0., |p| p.y)),
        };
        (from, end - from)
    }
    fn draw(&self, p: &mut Pen, top: f32) {
        let first = self.before.as_ref().map_or(self.at, |b| b.0);
        let stands = self.set.parts.get(first).map_or(self.set.rows.len(), |q| q.rows.start);
        set_rows(p, &self.set.rows[..stands], top);
        for (n, words, began) in self.before.iter().map(|(n, w)| (*n, w, None)).chain(self.words.iter().map(|(w, t)| (self.at, w, Some(*t)))) {
            let Some(part) = self.set.parts.get(n) else { continue };
            if !part.number.is_empty() && words.count().1 > 0 {
                let k = began.map_or(1., |t| super::talk::comes(p.now.saturating_duration_since(t).as_secs_f32()));
                p.faded(k, |p| p.text(said(), &part.number, LEFT, top + part.y, SOFT));
            }
            words.draw(p.cv, p.f, LEFT + part.x, top + part.y + p.down, if part.soft { SOFT } else { INK }, p.seen);
        }
    }
}

/// Rows of an answer that stand, its first one at `top`.
fn set_rows(p: &mut Pen, rows: &[Row], top: f32) {
    for r in rows {
        if p.away(0., top + r.y, 360., said().line) {
            continue;
        }
        if !r.number.is_empty() {
            p.text(said(), &r.number, LEFT, top + r.y, SOFT);
        }
        p.text(said(), &r.text, LEFT + r.x, top + r.y, if r.soft { SOFT } else { INK });
    }
}

/// Your words, an address in them softer than the rest.
fn yours(f: &Typography, text: &str) -> Set {
    let room = YOU_MOST - 2. * YOU_IN.0;
    let address = |w: &str| w.contains("://") || w.starts_with("github.com/");
    let (mut rows, mut wide): (Vec<Row>, f32) = (Vec::new(), 0.);
    let lines = wrap(f, said(), text.trim(), room);
    let mut in_address = false;
    for (n, line) in lines.iter().enumerate() {
        let y = n as f32 * said().line;
        // (the box is as wide as its longest line: beside that it has the same room as on the other side)
        wide = wide.max(f.width(said(), line));
        let mut x = 0.;
        let mut run = String::new();
        let mut soft = in_address;
        for word in line.split_inclusive(' ') {
            // (an address that had to be broken goes on in the next line)
            let own = address(word) || (in_address && x == 0. && run.is_empty());
            if own != soft && !run.is_empty() {
                let text = std::mem::take(&mut run);
                let w = f.width(said(), &text);
                rows.push(Row { x, y, text, number: String::new(), soft });
                x += w;
            }
            soft = own;
            run.push_str(word);
        }
        in_address = soft && !line.ends_with(' ') && lines.get(n + 1).is_some() && line.ends_with(['/', '-', '_', '.', '?', '&', '=']);
        rows.push(Row { x, y, text: run, number: String::new(), soft });
    }
    Set { rows, parts: Vec::new(), words: text.trim().into(), w: wide, h: lines.len() as f32 * said().line, plain: Default::default() }
}

/// In how many lines these words stand in the middle.
pub fn even_rows(f: &Typography, style: fp::Style, text: &str, w: f32) -> usize {
    even(f, style, text, w).len()
}

/// What one can answer: what it does, its word, a sign before that, and whether it is the white one.
pub type Key = (Hit, String, &'static str, bool);

/// One thing on the page.
pub enum Item<'a> {
    You(&'a str),
    /// Your wish for an app that is here: its name, sign and title over it.
    Wish { name: &'a str, sign: &'a str, title: &'a str, wish: &'a str },
    /// A mission that was taken on: its name, and where it stands.
    Mission(&'a str, String),
    /// A word under what you wrote: it waits.
    Waits(&'static str),
    /// Its words, with the ring over them when they are the newest.
    Its(std::borrow::Cow<'a, str>, Option<fp::ring::Mode>),
    /// It thinks, or does something nothing is made by yet: the ring, and under it what it does if anybody knows; a touch leads to all of it.
    Thinks(Option<std::borrow::Cow<'a, str>>, Hit),
    /// What was done before an answer, and how long that took: a touch shows the steps.
    Worked(Duration, Did),
    /// It is being made, and one watches (grows.rs): her large ring, and once there is something to make what its dots put together, as far as it is; how that stands, how many steps
    /// there were.
    Made { id: u64, what: What, share: Option<f32>, how: Grows, steps: String, did: Did },
    /// A build that goes on, in the talk: one line that opens to its steps (steps.rs). What she does, the steps, and how far it is.
    Works { id: u64, words: String, steps: super::steps::Steps, count: String },
    /// The same in the conversation (275, and 475 of the canvas), and one line says what is done now. How it ended stands in the same place. A touch leads to the steps.
    Grows { id: u64, what: What, share: f32, how: Grows, hit: Hit },
    /// What one can answer with: the first is the white one.
    Keys(Vec<Key>),
    /// What one can do with the newest answer: copy it, ask the same again, have it read out. The answer, and whether the last two can be.
    Acts(&'a str, bool, bool),
    /// A soft line of the page's own.
    Note(&'static str),
}

impl Item<'_> {
    /// You said it.
    pub fn yours(&self) -> bool {
        matches!(self, Item::You(_) | Item::Wish { .. } | Item::Mission(..))
    }
    /// What it is known by from one picture to the next: what was said by its words, everything else by its kind, for what that says goes on. Never by its place: the talk keeps its last
    /// lines only, so with every new one the oldest goes, and all the others have another number. `comes`: it is still being written.
    pub fn key(&self, comes: bool) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut h = DefaultHasher::new();
        std::mem::discriminant(self).hash(&mut h);
        match self {
            Item::You(text) => text.hash(&mut h),
            Item::Wish { wish, title, .. } => (wish, title).hash(&mut h),
            Item::Mission(title, _) => title.hash(&mut h),
            Item::Its(text, _) if !comes => text.hash(&mut h),
            Item::Grows { id, .. } | Item::Made { id, .. } | Item::Works { id, .. } => id.hash(&mut h),
            _ => {}
        }
        h.finish()
    }
    /// How far under the one before it stands.
    fn after(&self, before: Option<&Item>) -> f32 {
        match (before, self) {
            (None, _) => 0.,
            (_, Item::Waits(_)) => 4.,
            // (the field of its signs begins where the last line ends: what one sees of them is 8 under it)
            (_, Item::Acts(..)) => 0.,
            (Some(Item::Grows { .. }), Item::Keys(..)) => 24.,
            (_, Item::Keys(..)) => 16.,
            (Some(Item::Worked(..)), _) => 12.,
            (Some(before), _) if before.yours() => if self.yours() { YOURS } else { ANSWERED },
            (Some(Item::Waits(_)), _) => ANSWERED,
            _ => APART,
        }
    }
}

/// An item where it stands, the first one at 0.
pub struct Placed<'a> {
    n: usize,
    pub y: f32,
    pub h: f32,
    pub item: Item<'a>,
    set: Option<Rc<Set>>,
    /// The room over its words: the ring's, or what is left of it when the ring has gone on to something new.
    over: f32,
    /// Its words are still on their way (`Coming`).
    comes: bool,
    /// How much of it is there: what one can do with an answer comes when the answer is.
    pub seen: f32,
}

impl Placed<'_> {
    /// So far under its upper edge its words begin: under her ring, or what is left of the room of that.
    pub fn words(&self) -> f32 {
        self.over
    }
    /// Her ring has gone on from these words, and this is what is left of its room.
    pub fn closes(&self) -> Option<f32> {
        (matches!(self.item, Item::Its(_, None)) && self.over > 0.).then_some(self.over)
    }
}

/// Set the items one under the other in a window `room` high; `up`: how far up the keyboard is, `small`: how far one writes. All
/// of their height, too. `comes`: which one is on its way; `after`: how far what stands under an answer has come after it.
pub fn placed<'a>(p: &Pen, items: Vec<Item<'a>>, room: f32, up: f32, small: f32, comes: Option<usize>, after: f32) -> (Vec<Placed<'a>>, f32) {
    let mut out: Vec<Placed> = Vec::with_capacity(items.len());
    let mut y = 0.;
    // the ring goes on to what is new, and the words it stood over take its place
    let v = p.view;
    let without = |key: u64| items.iter().rposition(|i| matches!(i, Item::Its(_, None)) && i.key(false) == key);
    if p.whole {
        let ringed = items.iter().rposition(|i| matches!(i, Item::Its(_, Some(_)) | Item::Thinks(..) | Item::Grows { .. } | Item::Works { .. }));
        let is = ringed.map(|n| (items[n].key(comes == Some(n)), comes == Some(n)));
        // (over words that are still there, and something new under them has it now. An answer that was still being written is the last one of hers)
        let last = items.iter().rposition(|i| matches!(i, Item::Its(..)));
        let was = v.crowned.replace(is).filter(|w| is != Some(*w)).and_then(|(key, wrote)| if wrote { last.filter(|&n| matches!(items[n], Item::Its(_, None))) } else { without(key) });
        if let Some(n) = was.filter(|&n| ringed.is_some_and(|r| r > n) && v.settled.get() && !motion::reduced()) {
            v.leaves.set(Some((items[n].key(false), p.now)));
            let mut g = v.glow.borrow_mut();
            g.out = g.was.map(|w| (w.1, p.now));
        }
    }
    let leaves = v.leaves.get().and_then(|(key, at)| Some((without(key)?, room_left(p.now.saturating_duration_since(at).as_secs_f32()))));
    let left = |n: usize| leaves.filter(|l| l.0 == n).map_or(0., |l| l.1);
    let keys_h = |n: usize| ANSWER_H * n as f32 + GAP * n.saturating_sub(1) as f32;
    // (what is being made has the page for itself, but for the keys under it)
    let under: f32 = items.iter().map(|i| if let Item::Keys(keys) = i { 16. + keys_h(keys.len()) } else { 0. }).sum();
    let count = items.len();
    // (what grows in the talk makes room for itself as it comes, and so do the keys under it once it has ended: what stands over them glides)
    let mut bloomed = None;
    for (n, item) in items.into_iter().enumerate() {
        let mut seen = if n + 1 == count && matches!(item, Item::Acts(..) | Item::Keys(_)) { after } else { 1. };
        let mut roomy = None;
        let apart = item.after(out.last().map(|p| &p.item)) * if matches!(item, Item::Acts(..)) { 1. - up } else { 1. };
        let mut grows = None;
        y += match &item {
            Item::Grows { id, how, .. } => {
                let (h, over, keys) = grows::room(p, *id, how, apart);
                (grows, bloomed) = (Some(h), Some(keys));
                over
            }
            Item::Made { id, how, share: Some(_), .. } => {
                let there = grows::keys(p, *id, how);
                bloomed = Some((there, there));
                apart
            }
            Item::Keys(_) => {
                // (their room, and how much of them is there)
                let (room, there) = bloomed.unwrap_or((1., 1.));
                let room = room * seen;
                roomy = Some(room);
                seen *= there;
                apart * room
            }
            _ => apart * seen,
        };
        let mut rows = p.view.rows.borrow_mut();
        let set = match &item {
            Item::You(text) | Item::Wish { wish: text, .. } => Some(rows.get(text, 0, || yours(p.f, text))),
            Item::Its(text, _) => Some(rows.answer(p.f, text)),
            _ => None,
        };
        let words = match p.view.coming.borrow().as_ref().filter(|_| comes == Some(n)) {
            Some(it) => it.high.value,
            None => set.as_ref().map_or(0., |s| s.h),
        };
        let over = match &item {
            Item::Its(_, ring) => (RING + UNDER) * if ring.is_some() { 1. } else { left(n) },
            _ => 0.,
        };
        let h = match &item {
            Item::You(_) => words + 2. * YOU_IN.1,
            Item::Wish { .. } => words + 2. * YOU_IN.1 + FOR_H,
            Item::Mission(..) => 2. * YOU_IN.1 + said().line + small_line(),
            Item::Waits(_) => small_line(),
            Item::Its(..) => words + over,
            Item::Thinks(words, _) => RING + if words.is_some() { UNDER + said().line } else { 0. },
            Item::Worked(..) | Item::Note(_) => small_line(),
            Item::Made { .. } => (room - under).max(300. * (1. - small) + 200. * small),
            Item::Works { id, steps, .. } => super::steps::high(p, *id, steps),
            Item::Grows { .. } => grows.unwrap_or(0.),
            Item::Keys(keys) => keys_h(keys.len()),
            // (while one writes there is no asking again)
            Item::Acts(..) => ACTS_H * (1. - up),
        } * roomy.unwrap_or(seen);
        if let (Some(_), Some(Placed { item: Item::Grows { .. }, y: top, h: high, .. })) = (roomy, out.last()) {
            grows::keyed(p.view, y + h - top - high);
        }
        out.push(Placed { n, y, h, item, set, over, comes: comes == Some(n), seen });
        y += h;
    }
    (out, y)
}

fn small_line() -> f32 {
    super::pen::small().line
}
/// The words of what was done: "Worked for 3 minutes".
pub fn worked(took: Duration) -> String {
    format!("Worked for {}", long(took))
}

/// How many steps there were, as the line under the ring says it.
pub fn counted(steps: &Steps, of: Option<usize>) -> String {
    match (steps.len(), of) {
        (0, _) => String::new(),
        (n, Some(of)) => format!("Step {} of {of}", n.min(of)),
        (n, None) => format!("Step {n}"),
    }
}

/// The signs under an answer (27 December, the owner: "I don't like the return and copy icon and the spacing and layout size below the response"): copy it, have it read out, ask again. One
/// family (signs.rs), 20 across, of which one sees 16; 40 from one middle to the next, what one sees of the first on the column of the words, 8 under the last line. A finger has 44 by 36.
const ACTS_H: f32 = 36.;
const SIGN: f32 = 20.;
const SIGNS: (f32, f32) = (LEFT + 8., 40.);
/// Those of an answer that is not the newest lie over what follows it, in a box of their own: so far round what one sees of them.
const SIGNS_IN: f32 = 12.;

/// Draw them, their fields' upper edge at `y`: whether one can ask again and have it read out, and which answer is being read out. `ground`: the colour they stand on.
fn signs(p: &mut Pen, text: &str, (again, aloud): (bool, bool), y: f32, saying: Option<&str>, ground: u32) {
    let all = [(true, Hit::Copy(text.into()), "copy"), (aloud, Hit::Say(text.into()), if saying == Some(text) { "stop" } else { "sound" }), (again, Hit::Again, "turn")];
    for (n, (_, hit, sign)) in all.into_iter().filter(|s| s.0).enumerate() {
        let middle = SIGNS.0 + SIGNS.1 * n as f32;
        // (at rest they have no ground of their own: one comes with the finger, as the plus has it in the field)
        let how = p.view.alive.borrow().of(&hit);
        let (dx, dy) = if how.rests() { (0., 0.) } else { p.alive(&hit, (middle - ACTS_H / 2., y, ACTS_H, ACTS_H), violet::mix(ground, DOWN, how.down.clamp(0., 1.)) | 0xff00_0000) };
        p.sign_in(sign, (middle - SIGN / 2. + dx, y + (ACTS_H - SIGN) / 2. + dy, SIGN, SIGN), SIGN, 1.6, violet::mix(SOFT, WHITE, how.down.clamp(0., 1.)) | 0xff00_0000);
        p.hit(hit, middle - 22., y, 44., ACTS_H);
    }
}
/// The signs of an answer further up, over what stands under it: its last line ends at `y`, and `k` of them is there. (They come only where one touches it. Their room is not kept free, or every
/// answer would stand further from what one says next than from what was asked; and nothing is pushed down for them.)
pub fn signs_over(p: &mut Pen, text: &str, aloud: bool, y: f32, k: f32, saying: Option<&str>) {
    let w = SIGNS.1 * f32::from(u8::from(aloud)) + 16. + 2. * SIGNS_IN;
    // (nothing is laid round it. 28 December, the owner: "the grey pills, the black edge around the container pill, I don't like that")
    let (x, y) = (SIGNS.0 - 8. - SIGNS_IN, y + GAP);
    p.faded(k, |p| {
        p.round(x, y, w, ACTS_H, ACTS_H / 2., KEY);
        p.on(KEY, |p| signs(p, text, (false, aloud), y, saying, KEY));
    });
}

/// Draw one, its top at `y`. `level`: the voice the ring over its words hears; `small`: how far one writes, 0 to 1; `here`: the
/// ring is drawn here and not elsewhere. `saying`: the answer that is being read out.
pub fn draw(p: &mut Pen, it: &Placed, y: f32, level: f32, small: f32, here: bool, saying: Option<&str>) {
    match &it.item {
        Item::You(_) | Item::Wish { .. } => {
            let Some(set) = &it.set else { return };
            let room = YOU_MOST - 2. * YOU_IN.0;
            let over = if let Item::Wish { title, .. } = &it.item { select::NAMED + p.width(super::pen::small(), title).min(room - select::NAMED) } else { 0. };
            let w = (set.w.max(over) + 2. * YOU_IN.0).ceil().min(YOU_MOST);
            let x = YOU_RIGHT - w;
            p.soft(x, y, w, it.h, YOU_CORNER, BOX);
            let mut y = y;
            if let Item::Wish { name, sign, title, .. } = &it.item {
                p.on(BOX, |p| select::named(p, name, sign, title, (x + YOU_IN.0, y + YOU_IN.1), room, SOFT, 1.));
                y += FOR_H;
            }
            for r in &set.rows {
                p.text(said(), &r.text, x + YOU_IN.0 + r.x, y + YOU_IN.1 + r.y, if r.soft { SOFT } else { INK });
            }
            super::hold::stands(p, it.n, set.plain(), x + YOU_IN.0, y + YOU_IN.1);
        }
        Item::Mission(title, status) => {
            let room = YOU_MOST - 2. * YOU_IN.0;
            let title = p.f.fit(said(), title, room);
            let w = (p.width(said(), &title).max(p.width(super::pen::small(), status)) + 2. * YOU_IN.0).ceil().min(YOU_MOST);
            let x = YOU_RIGHT - w;
            p.soft(x, y, w, it.h, YOU_CORNER, BOX);
            p.text(said(), &title, x + YOU_IN.0, y + YOU_IN.1, INK);
            p.line(super::pen::small(), status, x + YOU_IN.0, y + YOU_IN.1 + said().line, room, SOFT);
        }
        Item::Waits(text) => {
            p.end(super::pen::small(), text, YOU_RIGHT - YOU_IN.0, y, SOFT);
        }
        Item::Its(_, mode) => {
            if let Some(mode) = mode.filter(|_| here) {
                ring(p, Spot::Line, RING_X, y, RING, mode, level);
            }
            let top = y + it.over;
            let Some(set) = &it.set else { return };
            if let Some(coming) = p.view.coming.borrow().as_ref().filter(|_| it.comes) {
                coming.draw(p, top);
                if p.view.stirs.get() & COMING != 0 {
                    let (from, h) = coming.stir();
                    p.lives(LEFT - 8., top + from - 8., WIDE + 16., h + 20., 0);
                }
                return;
            }
            set_rows(p, &set.rows, top);
            super::hold::stands(p, it.n, set.plain(), LEFT, top);
        }
        Item::Thinks(words, hit) => {
            if here {
                ring(p, Spot::Line, RING_X, y, RING, fp::ring::Mode::Think, 0.);
            }
            if let Some(words) = words {
                doing(p, Says::Ring, words, y + RING + UNDER);
                p.hit(hit.clone(), 0., y - 6., 360., it.h + 12.);
            }
        }
        Item::Worked(took, did) => {
            let hit = Hit::Steps(did.clone());
            let tone = p.tone(&hit, (LEFT, y, WIDE, 20.));
            let c = violet::mix(SOFT, WHITE, tone) | 0xff00_0000;
            let w = p.line(super::pen::small(), &worked(*took), LEFT, y, WIDE - 24., c);
            p.sign("right", LEFT + w + 5., y + 2.5, 15., 1.8, c);
            p.hit(hit, LEFT - 12., y - 12., w + 48., 44.);
        }
        // (the page's own places: the talk begins at `TOP`, this at the screen's upper edge)
        Item::Made { id, what, share, how, steps, did } => grows::page(p, y - super::talk::TOP, small, *id, *what, *share, how, (steps, did), here),
        Item::Works { id, words, steps, count } => super::steps::draw(p, y, *id, words, steps, count, here),
        Item::Grows { id, what, share, how, hit } => {
            grows::draw(p, y, *id, *what, *share, how);
            p.hit(hit.clone(), 40., y, 280., it.h.max(0.));
        }
        Item::Keys(keys) => p.faded(it.seen, |p| p.answers(keys, y)),
        Item::Acts(text, again, aloud) => {
            p.faded((it.h / it.seen.max(0.01) / ACTS_H * 2. - 1.) * it.seen, |p| signs(p, text, (*again, *aloud), y, saying, BLACK));
        }
        Item::Note(text) => {
            p.line(super::pen::small(), text, LEFT, y, WIDE, SOFT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_is_one_when_something_stands_after_it() {
        for (words, are) in [
            ("Maps was ope", "Maps was"),
            ("thirty-nine, forty.", "thirty-nine, forty."),
            ("Yes, of cour", "Yes, of"),
            ("Is it open?", "Is it open?"),
            ("don’t.", "don’t."),
            // a number, an address and an abbreviation may go on
            ("It costs 3.", "It costs"),
            ("See www.violet.", "See"),
            ("as a sign, e.g.", "as a sign,"),
            ("half", ""),
            ("", ""),
        ] {
            assert_eq!(written(words), are, "{words:?}");
        }
        let f = Typography::load();
        let from = violet::frame::time();
        let set = Rc::new(its(&f, "thirty-nine, forty.", &mut VecDeque::new()));
        let mut it = Coming::new(set.clone(), false, &f);
        let moves = (0..90).map(|n| it.step(&f, set.clone(), false, from + Duration::from_millis(n * 16))).last();
        assert_eq!((it.so_far().trim(), moves, it.done()), ("thirty-nine, forty.", Some(false), false), "it is there though nobody has said that it is all");
    }

    #[test]
    fn a_plan_is_set_as_a_list_and_a_long_address_is_broken() {
        let f = Typography::load();
        let plan = its(&f, "I would do this:\n\n1. Make each drop twice as large\n2. Bring them in from the left\n\nAbout **three** minutes.", &mut VecDeque::new());
        let at: Vec<(f32, f32, &str)> = plan.rows.iter().map(|r| (r.x, r.y, r.number.as_str())).collect();
        // (12 between a list's lines, over them and under it)
        assert_eq!(at, [(0., 0., ""), (28., 36., "1"), (28., 72., "2"), (0., 108., "")]);
        // two paragraphs are 12 apart, however many empty lines stand between them, and a line that only ends is no paragraph
        let two = its(&f, "One.\n\n\nTwo.\nThree.", &mut VecDeque::new());
        assert_eq!(two.rows.iter().map(|r| r.y).collect::<Vec<_>>(), [0., 36., 60.]);
        assert_eq!((plan.rows[3].text.as_str(), plan.rows[3].soft, plan.rows[0].soft), ("About three minutes.", true, false));
        assert_eq!(listed("12) twelve"), Some(("12".into(), "twelve")));
        assert!(listed("2026 was long").is_none() && listed("3.5 of them").is_none() && listed("-5 degrees").is_none());
        let you = yours(&f, "Mod github.com/Leanderlorenzo/violet-droplet-volume for me and change this: bigger drops");
        assert!(you.w <= YOU_MOST - 2. * YOU_IN.0, "{}", you.w);
        let soft: String = you.rows.iter().filter(|r| r.soft).map(|r| r.text.trim()).collect();
        assert_eq!(soft, "github.com/Leanderlorenzo/violet-droplet-volume");
        assert!(you.rows.iter().any(|r| !r.soft && r.text.contains("for me")));
    }
}
