//! The box that asks before something goes that somebody may miss: one for the whole system (version 12, piece 341; Home, the App
//! Store, Settings and My Violet put it up).
//!
//! It comes from the foot of the glass and floats 8 from it, as every pop-up. What it is about stands in it as its sign, then the
//! question, one or two lines that are true, and two keys side by side: the one that changes nothing at the left, the one that does it
//! at the right. Said yes to, the key answers as every key does and the box goes, with its sign in it; then what is under it closes: whoever
//! put it up begins that when `falls` says so. Nothing in it flies anywhere (the sign sank into the key; 25 December, the owner: "when
//! deleting we don't need to see the icon move into the remove button"). If it could not be done the box says why.
//!
//! The same box holds what else can be done with something, each in a row (`list`): the rest behind a round key with three dots. The rows are words on the box, 52 high and nothing round them (version 23:
//! a box in a box is one too many); under a finger one gets a ground. A row that leads to a question becomes that in the box as it stands there (`turns`): what it said goes, the box is as high as the question
//! needs, and that comes.
//!
//! Such a list may also be one of a few things to choose from (what the sound plays on): then quiet words over the rows say what is chosen (`over`), a check stands at the one that is, and what it is told
//! while it stands there (`says`) is written in it at once, or, where there are other rows now, it becomes that list as it becomes a question.
//!
//! What is written in it is on it from its first picture to its last and rides on it to the pixel, and it gets there evenly (`EVENLY`): nothing in it takes its place with a step at the end. (28 December: it
//! came up empty, and what it asks came when it was nearly there; and it got wider on the way by a spring of its own.) Where something else takes the place of what it said, that goes while the other comes:
//! no picture of it is empty.
//!
//! ```ignore
//! let mut ask = Ask::new(&f, dark, "Delete Tide Table?", "What you saved in it goes with it.", "Keep", "Delete").sign(|cv, x, y, side, ink| …);
//! if ask.touch(kind, x, y, t_us) == Some(Said::Yes) { … }  // points
//! ask.busy(); … ask.done();                                // what takes a moment: the box stays until it is done
//! ask.failed(&f, "Could not delete it", "The phone's storage did not answer.");
//! let mut ask = Ask::list(dark, vec![Row::new("Rename").at("Tide Table"), Row::new("On Home").switch(true), Row::new("Delete")]);
//! match ask.touch(kind, x, y, t_us) { Some(Said::Row(1)) => ask.switched(1, false), Some(Said::Row(2)) => ask.turns(Ask::new(…)), … }
//! let on = ask.step(frame::time());                        // once a frame; false: it stands still
//! ask.draw(&mut cv, &f);                                   // over the page as it stood, which goes out of focus
//! if ask.gone() { … }
//! ```
use super::{
    afar::Afar,
    dark, focus, parts,
    spring::{spring, Motion, Tracker},
    studio as st,
    tokens::{gesture, Spring},
    touch::Touch,
    Style, Typography, SCALE,
};
use crate::device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};
use crate::top::{self, Say};
use crate::{mix, Canvas, Color, Rect};
use std::{rc::Rc, time::Instant};

const X: f32 = st::POP_IN;
const W: f32 = 360.0 - 2.0 * st::POP_IN;
/// From the box's top to the sign, the sign, to the question, to its lines, to the keys.
const TOP: f32 = 28.0;
pub const SIGN: f32 = 72.0;
const NAME: f32 = 16.0;
const LINES: f32 = 6.0;
const KEYS: f32 = 24.0;
/// A third way, in words between the lines and the keys: from the lines, its own line, and how far a finger may miss it.
const ALSO: f32 = 14.0;
const ALSO_LINE: f32 = 20.0;
const ALSO_REACH: f32 = 12.0;
/// The keys: as far from the box and from each other as the box is from the glass.
const GAP: f32 = st::POP_IN;
const KEY_H: f32 = st::KEY_H;

/// Its place; how high it is; how it goes.
const RISE: Spring = spring(0.30, 1.0);
const SIZE: Spring = spring(0.38, 1.0);
const FALL: Spring = spring(0.26, 1.0);
/// Where something else takes the place of what stood in it (`turns`): that goes in this time, the grounds of the keys that come are there in the same, and what is written comes so long after that began to go (no
/// two words are read over each other), in this time, out of focus by so much and so much smaller.
const LEAVES_S: f32 = 0.10;
const COMES_AFTER: f32 = 0.05;
const COMES_S: f32 = 0.26;
const BLUR: f32 = 6.0;
const SMALLER: f32 = 0.92;
/// So much of it is there before a finger can mean it.
const READ: f32 = 0.5;
/// It never comes slower than this (points a second), which is a pixel in every picture, and then it is there: it does not creep to its place (`Motion::step_evenly`).
const EVENLY: f32 = 30.0;
/// Yes: so long the box still stands there, so that one sees the key answer (seconds).
const ANSWERS: f32 = 0.09;
/// The page under it goes out of focus (27 December, as behind the control center: "I don't think we need the black shadow"), and a light one gets only
/// so much darker that the white box is told from it; a dark one by so much.
pub const VEIL: (f32, f32) = super::afar::UNDER;
/// Whoever tapped twice has not answered: the key that does it takes nothing before this (seconds).
const TOO_SOON: f32 = 0.35;
/// It stands there when so much of its way up is done.
const STANDS: f32 = 0.9;
/// What is being done is told by three dots in the key once it takes longer than this.
const DOTS_AFTER: f32 = 0.5;
/// Pulled down so far, or thrown so fast (points a second), it goes, and nothing was done.
const PULLED: f32 = 90.0;
const THROWN: f32 = 700.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Said {
    No,
    Yes,
    /// The third way, where there is one (`also`).
    Also,
    /// A row of a list, by its place. The box goes with that, unless it is a switch (`switched`) or something else is asked (`turns`).
    Row(usize),
}

/// One thing that can be done, in its row of a box of them (`Ask::list`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub word: String,
    /// How it is now, at the row's end.
    pub value: String,
    /// It is a switch, and stands so.
    pub switch: Option<bool>,
    /// It is one of those to choose from, and the chosen one: a check stands at its end, whose place is kept on the others.
    pub check: Option<bool>,
}
impl Row {
    pub fn new(word: impl Into<String>) -> Row {
        Row { word: word.into(), ..Row::default() }
    }
    pub fn at(self, value: impl Into<String>) -> Row {
        Row { value: value.into(), ..self }
    }
    pub fn switch(self, on: bool) -> Row {
        Row { switch: Some(on), ..self }
    }
    pub fn check(self, on: bool) -> Row {
        Row { check: Some(on), ..self }
    }
}
/// A row: how high, and how far what stands in it is from where its ground is under a finger; from the box's side that is as far as in any box (the rules of room, studio.rs).
const ROW: f32 = 52.0;
const ROW_IN: f32 = st::IN - GAP;
/// The quiet words over a list: from the box's top, as far in as every word of it, and the room they take of the box.
const OVER_AT: f32 = st::IN;
const OVER: f32 = 40.0;
const CHECK: f32 = 20.0;
/// The rows' places among what a finger may be on: after the keys.
const ROWS: usize = 10;
const KNOB: Spring = spring(0.28, 0.78);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Asks,
    /// Yes: it is being done.
    Does,
    Falls,
}

/// The colours of such a box. (The card that pairs the phone, which the agent draws itself, has them, too: apps/open/agent/src/pairsheet.rs.)
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tones {
    pub ground: Color,
    pub ink: Color,
    pub second: Color,
    /// A quiet key, and one with a finger on it.
    pub key: Color,
    pub down: Color,
    full: Color,
    full_down: Color,
    on: Color,
    slot: Color,
    knob: Color,
}
impl Tones {
    pub fn of(dark: bool) -> Tones {
        if dark { DARK } else { LIGHT.by_day() }
    }
    /// In the look that is worn: beside ivory boxes its keys are ivory.
    fn by_day(self) -> Tones {
        let of = super::look::of_day;
        Tones { ground: of(self.ground), second: of(self.second), key: of(self.key), down: of(self.down), ..self }
    }
}
const LIGHT: Tones = Tones { ground: st::GROUND, ink: st::INK, second: 0xFF70_7070, key: st::TILE, down: 0xFFE2_E2E2, full: st::KEY, full_down: 0xFF2E_2E2E, on: st::ON_KEY, slot: 0xFFD2_D2D2, knob: 0xFFFF_FFFF };
const DARK: Tones = Tones { ground: dark::BOX, ink: dark::WORDS, second: dark::SECOND, key: dark::KEY, down: dark::DOWN, full: dark::WHITE, full_down: dark::WHITE_DOWN, on: dark::BLACK, slot: dark::DOWN, knob: dark::SECOND };

fn name_style() -> Style {
    super::t().title
}
fn line_style() -> Style {
    st::text_style()
}
fn key_style() -> Style {
    Style { size: 15.0, line: 20.0, ..st::text_style() }
}

/// A sign as it is, before it is a colour: how much of each pixel it covers.
struct Mask {
    side: usize,
    px: Vec<u8>,
}
impl Mask {
    /// Drawn in white on nothing, with a margin of an eighth all round for a line that reaches over its box.
    fn of(draw: impl FnOnce(&mut Canvas, f32, f32, f32, Color)) -> Mask {
        let over = SIGN / 8.0;
        let side = ((SIGN + 2.0 * over) * SCALE).round() as usize;
        let mut cv = Canvas::new(side, side);
        draw(&mut cv, over, over, SIGN, 0xFFFF_FFFF);
        Mask { side, px: cv.px.iter().map(|p| (*p & 255) as u8).collect() }
    }
    /// With its middle at (cx, cy) (device pixels), `k` of its size, in white: a pixel takes the four it lies between, or, much
    /// smaller, all it covers.
    fn draw(&self, cv: &mut Canvas, cx: f32, cy: f32, k: f32) {
        let half = self.side as f32 * k / 2.0;
        let (x0, y0) = (cx - half, cy - half);
        let r = Rect::new(x0.floor() as i32, y0.floor() as i32, (cx + half).ceil() as i32, (cy + half).ceil() as i32).intersect(cv.bounds());
        let step = 1.0 / k.max(0.01);
        // (so many samples a side: one while it is about its own size)
        let n = (step.round() as usize).clamp(1, 6);
        let at = |x: i32, y: i32| if x < 0 || y < 0 || x >= self.side as i32 || y >= self.side as i32 { 0.0 } else { f32::from(self.px[y as usize * self.side + x as usize]) };
        let mut row = vec![0u8; r.width().max(0) as usize];
        for y in r.y0..r.y1 {
            for (i, out) in row.iter_mut().enumerate() {
                let mut sum = 0.0;
                for sy in 0..n {
                    for sx in 0..n {
                        let u = ((r.x0 + i as i32) as f32 + (sx as f32 + 0.5) / n as f32 - x0) * step - 0.5;
                        let v = (y as f32 + (sy as f32 + 0.5) / n as f32 - y0) * step - 0.5;
                        let (fx, fy) = (u.floor(), v.floor());
                        let (a, b) = (u - fx, v - fy);
                        let (ix, iy) = (fx as i32, fy as i32);
                        sum += (at(ix, iy) * (1.0 - a) + at(ix + 1, iy) * a) * (1.0 - b) + (at(ix, iy + 1) * (1.0 - a) + at(ix + 1, iy + 1) * a) * b;
                    }
                }
                *out = (sum / (n * n) as f32).round().clamp(0.0, 255.0) as u8;
            }
            cv.blend_row(r.x0, y, &row, 0xFFFF_FFFF);
        }
    }
}

/// The third way, beside the keys' 0 and 1.
const THIRD: usize = 2;

/// A finger on the box, beside its keys.
struct Pull {
    from: f32,
    trail: Tracker,
}

pub struct Ask {
    dark: bool,
    name: String,
    lines: Vec<String>,
    /// What the keys say, the one that changes nothing first; one alone once it could not be done.
    words: Vec<String>,
    /// The third way's words, and how wide they are.
    also: Option<(String, f32)>,
    sign: Option<Rc<Mask>>,
    /// What can be done, in a box that is a list of that; and how each switch among them stands.
    rows: Vec<Row>,
    knobs: Vec<Motion>,
    /// What they are, in quiet words over them; and if these are the same as before, how much of them is there then (as `same_sign`).
    over: String,
    same_over: Option<f32>,
    /// What stood in it before (`turns`), and since when that goes; and how high it is on the way.
    was: Option<Box<Ask>>,
    since: f32,
    /// Its sign is the same as before: how much of it is there then, whatever else comes and goes.
    same_sign: Option<f32>,
    high: Motion,
    touch: Touch<usize>,
    /// The key the finger came down on, and where.
    held: Option<usize>,
    from: (f32, f32),
    pull: Option<Pull>,
    /// How far a finger has it down (points).
    down: f32,
    way: Way,
    rise: Motion,
    /// How much of what stands in it is there, 0 to 1, by the time: all of it, but where it takes the place of something else.
    there: f32,
    /// What was said yes to is being done, and for how long the key has stood there with it.
    busy: bool,
    waits: f32,
    /// When it was put up, and stepped last.
    born: Instant,
    /// Since when it stands there, by the clock a touch carries (microseconds); None: it is still on its way.
    stands: Option<u64>,
    last: Option<Instant>,
}

/// A browser's cubic-bezier(0.2, 0.8, 0.2, 1): fast, then it settles.
fn settles(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let at = |a: f32, b: f32, u: f32| 3.0 * a * u * (1.0 - u) * (1.0 - u) + 3.0 * b * u * u * (1.0 - u) + u * u * u;
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..18 {
        let u = (lo + hi) / 2.0;
        if at(0.2, 0.2, u) < t { lo = u } else { hi = u }
    }
    at(0.8, 1.0, (lo + hi) / 2.0)
}

fn reduced() -> bool {
    super::look().settings.is("reduce", "on")
}

impl Ask {
    /// `text`: one or two lines, set evenly. `no` changes nothing, `yes` does it.
    pub fn new(f: &Typography, dark: bool, name: impl Into<String>, text: &str, no: &str, yes: &str) -> Ask {
        let mut ask = Ask {
            dark,
            name: name.into(),
            lines: Self::set(f, text),
            words: vec![no.into(), yes.into()],
            also: None,
            sign: None,
            rows: Vec::new(),
            knobs: Vec::new(),
            over: String::new(),
            same_over: None,
            was: None,
            since: 0.0,
            same_sign: None,
            high: Motion::at(0.0),
            touch: Touch::default(),
            held: None,
            from: (0.0, 0.0),
            pull: None,
            down: 0.0,
            way: Way::Asks,
            rise: Motion::at(0.0),
            there: 1.0,
            busy: false,
            waits: 0.0,
            born: Instant::now(),
            stands: None,
            last: None,
        };
        ask.high.set(ask.height());
        ask.go(1.0);
        ask
    }
    /// What can be done, each in a row.
    pub fn list(dark: bool, rows: Vec<Row>) -> Ask {
        let mut ask = Ask { dark, name: String::new(), lines: Vec::new(), words: Vec::new(), also: None, sign: None, over: String::new(), same_over: None, knobs: rows.iter().map(|r| Motion::at(if r.switch == Some(true) { 1.0 } else { 0.0 })).collect(), rows, was: None, since: 0.0, same_sign: None, high: Motion::at(0.0), touch: Touch::default(), held: None, from: (0.0, 0.0), pull: None, down: 0.0, way: Way::Asks, rise: Motion::at(0.0), there: 1.0, busy: false, waits: 0.0, born: Instant::now(), stands: None, last: None };
        ask.high.set(ask.height());
        ask.go(1.0);
        ask
    }
    /// What its rows are, in quiet words over them.
    pub fn over(mut self, words: impl Into<String>) -> Ask {
        self.over = words.into();
        self.high.set(self.height());
        self
    }
    /// This is what can be chosen now, and how it is. Where the same rows stand there it is written in them; else the box becomes this list (`turns`). One that goes is left as it is.
    pub fn says(&mut self, rows: Vec<Row>) {
        let same = |a: &[Row]| a.len() == rows.len() && a.iter().zip(&rows).all(|(a, b)| a.word == b.word);
        if self.way != Way::Asks {
            return;
        }
        if same(&self.rows) {
            self.rows = rows;
        } else {
            self.turns(Ask::list(self.dark, rows).over(self.over.clone()));
        }
    }
    /// A switch in it stands so now.
    pub fn switched(&mut self, n: usize, on: bool) {
        let (Some(row), Some(knob)) = (self.rows.get_mut(n), self.knobs.get_mut(n)) else { return };
        row.switch = Some(on);
        let to = if on { 1.0 } else { 0.0 };
        if reduced() { knob.set(to) } else { knob.aim(to) }
    }
    /// The box goes over into `to`, where it stands. (Said to a box that has just been answered: it does not go.)
    pub fn turns(&mut self, to: Ask) {
        self.turn(to, false);
    }
    fn turn(&mut self, mut to: Ask, same_sign: bool) {
        use std::mem::swap;
        swap(&mut self.name, &mut to.name);
        swap(&mut self.lines, &mut to.lines);
        swap(&mut self.words, &mut to.words);
        swap(&mut self.also, &mut to.also);
        swap(&mut self.rows, &mut to.rows);
        swap(&mut self.over, &mut to.over);
        swap(&mut self.knobs, &mut to.knobs);
        swap(&mut self.touch, &mut to.touch);
        if same_sign {
            to.sign = self.sign.clone();
        } else {
            swap(&mut self.sign, &mut to.sign);
        }
        (self.same_sign, to.same_sign) = if same_sign { (Some(1.0), Some(0.0)) } else { (None, None) };
        // (the same words over other rows stay where they are, too)
        (self.same_over, to.same_over) = if !self.over.is_empty() && self.over == to.over { (Some(1.0), Some(0.0)) } else { (None, None) };
        (to.way, to.waits) = (self.way, self.waits);
        (self.held, self.born, self.stands, self.way) = (None, Instant::now(), None, Way::Asks);
        if reduced() {
            (self.was, self.there) = (None, 1.0);
        } else {
            // (turned again before that had come: what is seen more of is what goes)
            if self.was.is_none() || self.there > READ {
                (self.was, self.since) = (Some(Box::new(to)), 0.0);
            }
            self.there = 0.0;
        }
        self.as_high_as(self.height());
        self.go(1.0);
    }
    fn as_high_as(&mut self, h: f32) {
        if reduced() { self.high.set(h) } else { self.high.aim(h) }
    }
    fn set(f: &Typography, text: &str) -> Vec<String> {
        if text.trim().is_empty() { Vec::new() } else { parts::balanced(f, line_style(), text, W - 2.0 * GAP - 48.0) }
    }
    /// What it is about: `draw(canvas, x, y, side, ink)` draws it once, in one colour.
    pub fn sign(mut self, draw: impl FnOnce(&mut Canvas, f32, f32, f32, Color)) -> Ask {
        self.sign = Some(Rc::new(Mask::of(draw)));
        self.high.set(self.height());
        self
    }

    /// A third way, quieter than the two keys: "Only take it off Home".
    pub fn also(mut self, f: &Typography, words: &str) -> Ask {
        self.also = Some((words.into(), f.width(line_style(), words)));
        self.high.set(self.height());
        self
    }

    fn go(&mut self, to: f32) {
        if reduced() { self.rise.set(to) } else { self.rise.aim(to) }
    }
    fn fall(&mut self) {
        self.way = Way::Falls;
        self.held = None;
        self.go(0.0);
    }

    /// It could not be done: the box says why, with one key.
    pub fn failed(&mut self, f: &Typography, name: &str, why: &str) {
        let mut to = Ask::list(self.dark, Vec::new());
        (to.name, to.lines, to.words) = (name.into(), Self::set(f, why), vec!["OK".into()]);
        self.turn(to, true);
        (self.busy, self.waits) = (false, 0.0);
    }
    /// What was said yes to takes a moment: the box does not go before `done` (or `failed`).
    pub fn busy(&mut self) {
        self.busy = true;
    }
    pub fn done(&mut self) {
        self.busy = false;
    }

    /// The box goes: what is under it may close.
    pub fn falls(&self) -> bool {
        self.way == Way::Falls
    }
    /// It is away: the glass is the page's again.
    pub fn gone(&self) -> bool {
        self.way == Way::Falls && !self.rise.moving()
    }
    /// It wants every frame.
    pub fn moving(&self) -> bool {
        [&self.rise, &self.high].into_iter().chain(&self.knobs).any(Motion::moving) || self.was.is_some() || self.way != Way::Asks || self.there < 1.0 || self.pull.is_some()
    }

    // ------------------------------------------------------------ where it is

    fn height(&self) -> f32 {
        if !self.rows.is_empty() {
            return 2.0 * GAP + ROW * self.rows.len() as f32 + if self.over.is_empty() { 0.0 } else { OVER };
        }
        let sign = if self.sign.is_some() { SIGN + NAME } else { 0.0 };
        let also = if self.also.is_some() { ALSO + ALSO_LINE } else { 0.0 };
        TOP + sign + 22.0 + self.lines_height() + also + KEYS + KEY_H + GAP
    }
    fn lines_height(&self) -> f32 {
        if self.lines.is_empty() { 0.0 } else { LINES + 20.0 * self.lines.len() as f32 }
    }
    /// The box where it rests, points.
    fn place(&self) -> (f32, f32, f32, f32) {
        let h = self.high.value;
        (X, 800.0 - st::POP_IN - h, W, h)
    }
    /// The row `n` where it rests: from the left, from the top, how wide, how high (points).
    pub fn row(&self, n: usize) -> (f32, f32, f32, f32) {
        let under = (self.rows.len() - n) as f32;
        (X + GAP, 800.0 - st::POP_IN - GAP - ROW * under, W - 2.0 * GAP, ROW)
    }
    /// The key `n` where it rests.
    fn key(&self, n: usize) -> (f32, f32, f32, f32) {
        let all = self.words.len() as f32;
        let w = (W - 2.0 * GAP - GAP * (all - 1.0)) / all;
        (X + GAP + (w + GAP) * n as f32, 800.0 - st::POP_IN - GAP - KEY_H, w, KEY_H)
    }
    /// The third way's words where they rest, with the ground that shows under a finger.
    fn also_at(&self) -> Option<(f32, f32, f32, f32)> {
        let w = self.also.as_ref()?.1 + 32.0;
        let top = 800.0 - st::POP_IN - GAP - KEY_H - KEYS - ALSO_LINE;
        Some((180.0 - w / 2.0, top - 8.0, w, ALSO_LINE + 16.0))
    }
    /// What its rows say.
    pub fn words_of_rows(&self) -> impl Iterator<Item = &str> {
        self.rows.iter().map(|r| r.word.as_str())
    }
    fn on(&self, x: f32, y: f32) -> Option<usize> {
        let within = |n: &usize| {
            let (rx, ry, w, h) = self.row(*n);
            (rx - GAP..rx + w + GAP).contains(&x) && (ry..ry + h).contains(&y)
        };
        if let Some(n) = (0..self.rows.len()).find(within) {
            return Some(ROWS + n);
        }
        let key = (0..self.words.len()).find(|&n| {
            let (kx, ky, w, h) = self.key(n);
            // (half the gap belongs to each)
            (kx - GAP / 2.0..kx + w + GAP / 2.0).contains(&x) && (ky - GAP / 2.0..ky + h + GAP).contains(&y)
        });
        let also = || self.also_at().is_some_and(|(ax, ay, w, h)| (ax - ALSO_REACH..ax + w + ALSO_REACH).contains(&x) && (ay..ay + h).contains(&y));
        key.or_else(|| also().then_some(THIRD))
    }

    // ------------------------------------------------------------ a finger

    /// A touch at (x, y), points. What was said, once: `Yes` starts the sign on its way, `No` lets the box go.
    pub fn touch(&mut self, kind: u16, x: f32, y: f32, t_us: u64) -> Option<Said> {
        if self.way != Way::Asks || self.there < READ {
            return None;
        }
        match kind {
            TOUCH_DOWN => {
                self.from = (x, y);
                self.held = self.on(x, y).filter(|n| *n == 0 || (*n >= ROWS || self.settled()) && self.seen_before(t_us));
                if let Some(n) = self.held {
                    self.touch.down(n);
                    if n < ROWS {
                        super::feel::haptic("press");
                    }
                } else if y >= self.place().1 {
                    let mut trail = Tracker::default();
                    trail.start(t_us, x, y);
                    self.pull = Some(Pull { from: y, trail });
                }
                None
            }
            TOUCH_MOVE => {
                // (rows are all there is of a list: a finger that goes down on one takes the box along)
                if self.held.is_some_and(|n| n >= ROWS) && (y - self.from.1).abs().max((x - self.from.0).abs()) > gesture::SLOP {
                    self.held = None;
                    self.touch.up();
                    let mut trail = Tracker::default();
                    trail.start(t_us, x, y);
                    self.pull = Some(Pull { from: y, trail });
                }
                if let Some(p) = &mut self.pull {
                    p.trail.add(t_us, x, y);
                    let by = y - p.from;
                    // (up it gives a little, and holds)
                    self.down = if by > 0.0 { by } else { super::spring::rubberband(by, 60.0).max(-14.0) };
                }
                None
            }
            TOUCH_UP => {
                self.touch.up();
                if let Some(mut p) = self.pull.take() {
                    p.trail.add(t_us, x, y);
                    let speed = p.trail.velocity().1;
                    let goes = self.down > 6.0 && (self.down > PULLED || speed > THROWN);
                    // (from where the hand left it, at the hand's speed)
                    let h = self.height() + st::POP_IN;
                    self.rise = Motion::at(self.rise.value - self.down / h);
                    self.down = 0.0;
                    self.rise.to(if goes { 0.0 } else { 1.0 }, -speed / h);
                    if goes {
                        self.way = Way::Falls;
                        return Some(Said::No);
                    }
                    return None;
                }
                let over = self.on(x, y);
                let Some(n) = self.held.take() else {
                    // beside the box: never mind
                    return (y < self.place().1 && self.settled()).then(|| self.say(Said::No));
                };
                if over != Some(n) {
                    return None;
                }
                Some(self.say(match n {
                    n if n >= ROWS => Said::Row(n - ROWS),
                    0 => Said::No,
                    1 => Said::Yes,
                    _ => Said::Also,
                }))
            }
            _ => None,
        }
    }
    /// It stood there when the finger came down (`t_us`; 0: not known). On a phone with much to do the box may be late, and a tap that
    /// was meant for what was there before must not delete something.
    fn seen_before(&self, t_us: u64) -> bool {
        self.stands.is_some_and(|since| t_us == 0 || t_us >= since)
    }
    /// It has been there long enough to be read.
    fn settled(&self) -> bool {
        self.born.elapsed().as_secs_f32() > TOO_SOON
    }
    fn say(&mut self, said: Said) -> Said {
        match said {
            Said::Yes => {
                super::feel::haptic("commit");
                (self.way, self.waits) = (Way::Does, if reduced() { ANSWERS } else { 0.0 });
            }
            Said::Row(n) if self.rows[n].switch.is_some() => {
                super::feel::haptic("commit");
            }
            Said::Row(_) => {
                super::feel::haptic("tick");
                self.fall();
            }
            _ => self.fall(),
        }
        said
    }
    /// The finger belongs to something else now.
    pub fn cancel(&mut self) {
        self.touch.up();
        self.held = None;
        if self.pull.take().is_some() {
            self.down = 0.0;
        }
    }

    // ------------------------------------------------------------ time

    /// One frame further; true while anything of it moves, and in the frame in which it comes to rest: that one is still to be drawn (it goes over its last pixel at once, `EVENLY`).
    pub fn step(&mut self, now: Instant) -> bool {
        let moves = self.moving();
        let dt = self.last.map_or(0.0, |at| now.saturating_duration_since(at).as_secs_f32()).min(0.05);
        self.last = Some(now);
        let falls = self.way == Way::Falls;
        // (by its own clock: it may be sent another way between two frames)
        let far = self.height() + st::POP_IN;
        if self.rise.moving() {
            self.rise.step_evenly(dt, if falls { &FALL } else { &RISE }, EVENLY / far);
        }
        if self.high.moving() {
            self.high.step_evenly(dt, &SIZE, EVENLY);
        }
        self.knobs.iter_mut().filter(|k| k.moving()).for_each(|k| k.step(dt, &KNOB, 0.004));
        if self.there >= READ && self.stands.is_none() && self.rise.value >= STANDS {
            self.stands = Some(crate::device::monotonic_us());
        }
        if self.there < 1.0 || self.was.is_some() {
            self.since += dt;
            self.there = ((self.since - COMES_AFTER) / COMES_S).clamp(0.0, 1.0);
            if self.since >= LEAVES_S {
                self.was = None;
            }
        }
        if self.way == Way::Does {
            self.waits += dt;
            if !self.busy && self.waits >= ANSWERS {
                self.fall();
            }
        }
        let keys = self.touch.step(now);
        !self.gone() && (keys || moves || self.moving())
    }

    // ------------------------------------------------------------ how it looks

    /// How much of it is there for the page under it.
    fn up(&self) -> f32 {
        (self.rise.value - self.down.max(0.0) / (self.height() + st::POP_IN)).clamp(0.0, 1.0)
    }
    /// How much darker the page under it is now (0 to 1 of black).
    pub fn veil(&self) -> f32 {
        self.up() * if self.dark { VEIL.1 } else { VEIL.0 }
    }
    /// Over the page as it stood before it came, which is in `cv`: that out of focus and a little darker, and the box.
    pub fn draw(&self, cv: &mut Canvas, f: &Typography) {
        self.shade().over(cv, self.up());
        self.draw_box(cv, f);
    }
    /// The same where the page is a picture of its own: it need not be laid into `cv` first, only for all of it to be drawn over. (On the phone that is two milliseconds of each picture.)
    pub fn draw_over(&self, page: &Canvas, cv: &mut Canvas, f: &Typography) {
        self.shade().lay(page, cv, cv.clip(), self.up());
        self.draw_box(cv, f);
    }
    fn shade(&self) -> Afar {
        Afar::darker(if self.dark { VEIL.1 } else { VEIL.0 })
    }
    /// The box alone. (The veil lies there already.)
    pub fn draw_box(&self, cv: &mut Canvas, f: &Typography) {
        // (it has its own tones for either)
        let was = cv.in_the_dark(false);
        self.in_its_tones(cv, f);
        cv.in_the_dark(was);
    }
    fn in_its_tones(&self, cv: &mut Canvas, f: &Typography) {
        let t = Tones::of(self.dark);
        let (x, y, w, h) = self.place();
        let off = (h + st::POP_IN) * (1.0 - self.rise.value) + self.down;
        if off >= h + st::POP_IN {
            return;
        }
        st::soft(cv, x, y + off, w, h, st::POP_CORNER, t.ground);
        if self.dark {
            // (told from a black page by a line of one device pixel)
            edge(cv, x, y + off, w, h);
        }
        let k = if self.there >= 1.0 { 1.0 } else { (self.since / LEAVES_S).clamp(0.0, 1.0) };
        let turned = k * k * (3.0 - 2.0 * k);
        // (a box that gets lower takes its first rows off with it, and one that gets higher has them as it is so high)
        let clip = cv.clip();
        if self.high.moving() {
            cv.set_clip(clip.intersect(st::rect(x, y + off, w, h)));
        }
        if let Some(was) = &self.was {
            was.written(cv, f, &t, y + off, off, [1.0 - turned; 2]);
        }
        self.written(cv, f, &t, y + off, off, [settles(self.there), turned]);
        cv.set_clip(clip);
    }
    /// All that stands in it, so much of what is written there and so much of its keys' grounds; the box's top is at `by`, and it is `off` from its place.
    fn written(&self, cv: &mut Canvas, f: &Typography, t: &Tones, by: f32, off: f32, [seen, ground]: [f32; 2]) {
        if ground <= 0.0 && self.same_sign.or(self.same_over).is_none() {
            return;
        }
        // (what is under it may be what stood there before)
        let pale = |c: Color| c & 0xFF_FFFF | (((ground * 255.0).round() as u32).clamp(1, 255) << 24);
        if !self.over.is_empty() {
            // (from the box's top, wherever that is: as what a question says)
            self.text(cv, f, line_style(), &self.over, X + OVER_AT, by + OVER_AT, self.same_over.unwrap_or(seen), t.second);
        }
        for (n, row) in self.rows.iter().enumerate() {
            // (it has a ground under a finger alone, and stays as large)
            let ((rx, ry, rw, rh), press) = (self.row(n), self.touch.of(&(ROWS + n)));
            // (under words that stand at the box's top the rows ride with these: what there is more of comes out at its foot)
            let y = if self.over.is_empty() { ry + off } else { by + GAP + OVER + ROW * n as f32 };
            let fill = mix(t.ground, t.key, press.tone);
            if press.tone > 0.0 {
                st::soft_key(cv, rx, y, rw, rh, st::POP_KEY_CORNER, pale(fill));
            }
            let top = y + (rh - 20.0) / 2.0;
            self.text(cv, f, line_style(), &row.word, rx + ROW_IN, top, seen, t.ink);
            let mut right = rx + rw - ROW_IN;
            if row.switch.is_some() {
                st::switch(cv, right, y + rh / 2.0, self.knobs[n].value, press.tone, [t.slot, t.full, t.knob, t.on].map(|c| mix(fill, c, seen)));
                right -= st::SWITCH + 12.0;
            }
            if let Some(chosen) = row.check {
                if chosen {
                    check(cv, right - CHECK + 2.0, top, seen, t.ink);
                }
                right -= CHECK + 8.0;
            }
            let room = right - rx - ROW_IN - f.width(line_style(), &row.word) - 12.0;
            let value = f.fit(line_style(), &row.value, room.max(0.0));
            self.text(cv, f, line_style(), &value, right - f.width(line_style(), &value), top, seen, t.second);
        }
        if !self.rows.is_empty() {
            return;
        }
        let mut top = by + TOP;
        if let Some(sign) = &self.sign {
            let (cx, cy) = (180.0, top + SIGN / 2.0);
            let seen = self.same_sign.unwrap_or(seen);
            self.sign_at(cv, sign, cx, cy, SMALLER + (1.0 - SMALLER) * seen, BLUR * (1.0 - seen), seen, t.ink);
            top += SIGN + NAME;
        }
        self.word(cv, f, name_style(), &f.fit(name_style(), &self.name, W - 48.0), 180.0, top, seen, t.ink);
        top += 22.0 + LINES;
        for (n, line) in self.lines.iter().enumerate() {
            self.word(cv, f, line_style(), line, 180.0, top + 20.0 * n as f32, seen, t.second);
        }
        if let (Some((words, _)), Some((ax, ay, aw, ah))) = (&self.also, self.also_at()) {
            let press = self.touch.of(&THIRD);
            if press.tone > 0.0 {
                let (px, py, pw, ph) = press.rect(ax, ay + off, aw, ah);
                st::soft_key(cv, px, py, pw, ph, ph / 2.0, pale(mix(t.ground, t.key, press.tone)));
            }
            self.word(cv, f, line_style(), words, 180.0, ay + 8.0 + off, seen, t.ink);
        }
        for (n, word) in self.words.iter().enumerate() {
            let main = n == 1;
            let (kx, ky, kw, kh) = self.key(n);
            let press = self.touch.of(&n);
            let (px, py, pw, ph) = press.rect(kx, ky + off, kw, kh);
            let (paint, ink) = if main { (mix(t.full, t.full_down, press.tone), t.on) } else { (mix(t.key, t.down, press.tone), t.ink) };
            st::soft_key(cv, px, py, pw, ph, st::POP_KEY_CORNER + press.over(kw, kh), pale(paint));
            // (what takes a moment is told in the key, in its word's place)
            let dots = if main && self.way == Way::Does { ((self.waits - DOTS_AFTER) / 0.2).clamp(0.0, 1.0) } else { 0.0 };
            self.word(cv, f, key_style(), word, px + pw / 2.0, py + (ph - 20.0) / 2.0, seen * (1.0 - dots), ink);
            for k in 0..3 {
                if dots > 0.0 {
                    // (one after the other)
                    let lit = 0.35 + 0.65 * (0.5 + 0.5 * (std::f32::consts::TAU * (self.waits / 1.2 - k as f32 * 0.16)).sin());
                    cv.circle((px + pw / 2.0 + 9.0 * (k as f32 - 1.0)) * SCALE, (py + ph / 2.0) * SCALE, 2.5 * SCALE, mix(mix(t.ground, paint, ground), ink, lit * dots * seen));
                }
            }
        }
    }

    /// A line of words with its middle at `cx`, `seen` of it there: out of focus while it comes and goes.
    #[allow(clippy::too_many_arguments)]
    fn word(&self, cv: &mut Canvas, f: &Typography, style: Style, text: &str, cx: f32, top: f32, seen: f32, ink: Color) {
        if seen <= 0.0 || text.is_empty() {
            return;
        }
        self.text(cv, f, style, text, (cx - f.width(style, text) / 2.0).round(), top, seen, ink);
    }
    /// The same, from `x` on.
    #[allow(clippy::too_many_arguments)]
    fn text(&self, cv: &mut Canvas, f: &Typography, style: Style, text: &str, x: f32, top: f32, seen: f32, ink: Color) {
        super::riding(cv, top, |cv| focus::line(cv, f, style, text, [x, top], (BLUR * (1.0 - seen), seen), ink));
    }
    /// The sign with its middle at (cx, cy), points, `k` of its size.
    #[allow(clippy::too_many_arguments)]
    fn sign_at(&self, cv: &mut Canvas, sign: &Mask, cx: f32, cy: f32, k: f32, blur: f32, seen: f32, ink: Color) {
        let half = sign.side as f32 * k / 2.0;
        let (px, py) = (cx * SCALE, cy * SCALE);
        let room = Rect::new((px - half).floor() as i32, (py - half).floor() as i32, (px + half).ceil() as i32, (py + half).ceil() as i32);
        focus::soft(cv, room, blur, seen, ink, |own, dx, dy| sign.draw(own, px + dx as f32, py + dy as f32, k));
    }
}

/// The check of the one that is chosen, its box's left top at (x, y): as it stands on a page (shop/parts.rs "check"), `seen` of it there, as the words beside it.
fn check(cv: &mut Canvas, x: f32, y: f32, seen: f32, ink: Color) {
    let ((x, y), side, k) = (((x * SCALE).round() as i32, (y * SCALE).round() as i32), (CHECK * SCALE) as i32, CHECK * SCALE / 24.0);
    focus::soft(cv, Rect::new(x, y, x + side, y + side), BLUR * (1.0 - seen), seen, ink, |own, dx, dy| {
        let (x, y) = ((x + dx) as f32, (y + dy) as f32);
        for [a, b] in [[(5.0, 12.5), (9.7, 17.2)], [(9.7, 17.2), (19.0, 7.5)]] {
            own.line(x + a.0 * k, y + a.1 * k, x + b.0 * k, y + b.1 * k, 1.8 * SCALE, 0xFFFF_FFFF);
        }
    });
}

/// The line along the edge of a dark box on a dark page.
pub fn edge(cv: &mut Canvas, x: f32, y: f32, w: f32, h: f32) {
    let r = st::rect(x, y, w, h);
    let c = (st::POP_CORNER * SCALE) as i32;
    let ink = mix(dark::BOX, dark::WHITE, dark::EDGE);
    // (the straight parts: its corners are told by the veil)
    cv.fill(Rect::new(r.x0 + c, r.y0, r.x1 - c, r.y0 + 1), ink);
    cv.fill(Rect::new(r.x0, r.y0 + c, r.x0 + 1, r.y1 - c), ink);
    cv.fill(Rect::new(r.x1 - 1, r.y0 + c, r.x1, r.y1 - c), ink);
}

// ---------------------------------------------------------------- what the top edge says of it then

/// The key what was deleted stands under at the top edge, whoever deleted it.
pub const EDGE: &str = "deleted";
/// So long it stands there with Undo (seconds).
const UNDO: u8 = 8;

/// "Tide Table deleted", with Undo if it can be taken back.
pub fn deleted(id: &str, title: &str, undo: bool) {
    let say = Say::note(&format!("{title} deleted"), "").sign(&format!("app:{id}"));
    tell(&if undo { say.undo("Undo", UNDO) } else { say });
}
pub fn is_back(id: &str, title: &str) {
    tell(&Say::note(&format!("{title} is back"), "").sign(&format!("app:{id}")));
}
pub fn too_late() {
    tell(&Say::note("It cannot be taken back any more", "The App Store may still have it.").sign("app:store"));
}
/// Only Home, Settings and the agent may say something there as the phone does; the App Store and My Violet say it under their own name.
fn tell(say: &Say) {
    if !top::say(EDGE, say) {
        top::live(Some(say));
    }
}
/// Whether an answer from the top edge (`top::answers`) is a touch on that Undo.
pub fn is_undo(key: &str, what: &str) -> bool {
    (key == EDGE || key.starts_with("live:")) && what == "key"
}

#[cfg(test)]
mod tests;
