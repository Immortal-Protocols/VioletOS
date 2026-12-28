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
//! What is written in it rides on it to the pixel while it comes and goes, and gets there evenly (`EVENLY`): nothing in it takes its place with a step at the end.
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
use std::time::Instant;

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

/// Its place, then its size; how it goes; what stands in it.
const RISE: Spring = spring(0.30, 1.0);
const SIZE: Spring = spring(0.38, 1.0);
const FALL: Spring = spring(0.26, 1.0);
/// What stands in it comes when it is so far up, in this time, out of focus by so much and so much smaller; it leaves in this time.
const COMES_AT: f32 = 0.6;
const COMES_S: f32 = 0.26;
const LEAVES_S: f32 = 0.12;
/// Where something else takes its place in the same box it leaves faster: the box is never seen empty.
const TURNS_S: f32 = 0.06;
const BLUR: f32 = 6.0;
const SMALLER: f32 = 0.92;
/// The box itself is so much smaller on the way.
const NARROWER: f32 = 0.05;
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
    sign: Option<Mask>,
    /// What can be done, in a box that is a list of that; and how each switch among them stands.
    rows: Vec<Row>,
    knobs: Vec<Motion>,
    /// What they are, in quiet words over them.
    over: String,
    /// What stands in it next (`turns`), and how high it is on the way there.
    next: Option<Box<Ask>>,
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
    size: Motion,
    /// How much of what stands in it is there, 0 to 1, by the time.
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
            next: None,
            high: Motion::at(0.0),
            touch: Touch::default(),
            held: None,
            from: (0.0, 0.0),
            pull: None,
            down: 0.0,
            way: Way::Asks,
            rise: Motion::at(0.0),
            size: Motion::at(0.0),
            there: 0.0,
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
        let mut ask = Ask { dark, name: String::new(), lines: Vec::new(), words: Vec::new(), also: None, sign: None, knobs: rows.iter().map(|r| Motion::at(if r.switch == Some(true) { 1.0 } else { 0.0 })).collect(), rows, over: String::new(), next: None, high: Motion::at(0.0), touch: Touch::default(), held: None, from: (0.0, 0.0), pull: None, down: 0.0, way: Way::Asks, rise: Motion::at(0.0), size: Motion::at(0.0), there: 0.0, busy: false, waits: 0.0, born: Instant::now(), stands: None, last: None };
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
        match &mut self.next {
            _ if self.way != Way::Asks => {}
            Some(next) if same(&next.rows) => next.rows = rows,
            None if same(&self.rows) => self.rows = rows,
            _ => {
                let to = Ask::list(self.dark, rows).over(self.over.clone());
                self.turns(to);
            }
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
        self.as_high_as(to.height());
        self.next = Some(Box::new(to));
        self.way = Way::Asks;
        self.go_there(1.0);
        if reduced() {
            self.turn();
        }
    }
    fn turn(&mut self) {
        let Some(to) = self.next.take() else { return };
        let to = *to;
        (self.name, self.lines, self.words, self.also, self.sign, self.rows, self.knobs, self.over) = (to.name, to.lines, to.words, to.also, to.sign, to.rows, to.knobs, to.over);
        (self.held, self.touch, self.born, self.stands) = (None, Touch::default(), Instant::now(), None);
        self.there = if reduced() { 1.0 } else { 0.0 };
    }
    fn as_high_as(&mut self, h: f32) {
        if reduced() { self.high.set(h) } else { self.high.aim(h) }
    }
    fn set(f: &Typography, text: &str) -> Vec<String> {
        if text.trim().is_empty() { Vec::new() } else { parts::balanced(f, line_style(), text, W - 2.0 * GAP - 48.0) }
    }
    /// What it is about: `draw(canvas, x, y, side, ink)` draws it once, in one colour.
    pub fn sign(mut self, draw: impl FnOnce(&mut Canvas, f32, f32, f32, Color)) -> Ask {
        self.sign = Some(Mask::of(draw));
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
        self.go_there(to);
        if reduced() {
            self.there = to;
        }
    }
    fn go_there(&mut self, to: f32) {
        if reduced() {
            self.rise.set(to);
            self.size.set(to);
        } else {
            self.rise.aim(to);
            self.size.aim(to);
        }
    }
    fn fall(&mut self) {
        self.way = Way::Falls;
        self.held = None;
        self.go(0.0);
    }

    /// It could not be done: the box says why, with one key.
    pub fn failed(&mut self, f: &Typography, name: &str, why: &str) {
        self.name = name.into();
        self.lines = Self::set(f, why);
        self.words = vec!["OK".into()];
        self.also = None;
        self.way = Way::Asks;
        (self.busy, self.waits, self.there) = (false, 0.0, 0.0);
        self.as_high_as(self.height());
        self.go(1.0);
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
        [&self.rise, &self.size, &self.high].into_iter().chain(&self.knobs).any(Motion::moving) || self.next.is_some() || self.way != Way::Asks || self.there < 1.0 || self.pull.is_some()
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
        if self.way != Way::Asks || self.next.is_some() {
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
                    self.rise = Motion::at(1.0 - self.down / h);
                    self.down = 0.0;
                    self.rise.to(if goes { 0.0 } else { 1.0 }, -speed / h);
                    if goes {
                        self.way = Way::Falls;
                        self.size.aim(0.0);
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
        for (m, way, far) in [(&mut self.rise, &RISE, far), (&mut self.size, &SIZE, NARROWER * far)] {
            if m.moving() {
                m.step_evenly(dt, if falls { &FALL } else { way }, EVENLY / far);
            }
        }
        if self.high.moving() {
            self.high.step_evenly(dt, &SIZE, EVENLY);
        }
        self.knobs.iter_mut().filter(|k| k.moving()).for_each(|k| k.step(dt, &KNOB, 0.004));
        if self.next.is_none() && self.stands.is_none() && self.rise.value >= STANDS {
            self.stands = Some(crate::device::monotonic_us());
        }
        if self.next.is_some() {
            self.there = (self.there - dt / TURNS_S).max(0.0);
            if self.there == 0.0 {
                self.turn();
            }
        } else if falls {
            self.there = (self.there - dt / LEAVES_S).max(0.0);
        } else if self.rise.value >= COMES_AT {
            self.there = if reduced() { 1.0 } else { (self.there + dt / COMES_S).min(1.0) };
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
        // its size comes after its place: a little narrower on the way, and rounder
        let grown = self.size.value.clamp(0.0, 1.0);
        let k = 1.0 - NARROWER * (1.0 - grown);
        let (bw, bh) = (w * k, h * k);
        let (bx, by) = (x + (w - bw) / 2.0, y + off + (h - bh));
        st::soft(cv, bx, by, bw, bh, st::POP_CORNER + 11.0 * (1.0 - grown), t.ground);
        if self.dark {
            // (told from a black page by a line of one device pixel)
            edge(cv, bx, by, bw, bh);
        }
        let seen = settles(self.there);
        if !self.over.is_empty() {
            // (it rides with the rows)
            self.text(cv, f, line_style(), &self.over, X + OVER_AT, self.row(0).1 + off - GAP - OVER + OVER_AT, seen, t.second);
        }
        for (n, row) in self.rows.iter().enumerate().filter(|_| seen > 0.0) {
            // (it has a ground under a finger alone, and stays as large)
            let ((rx, ry, rw, rh), press) = (self.row(n), self.touch.of(&(ROWS + n)));
            let (y, fill) = (ry + off, mix(t.ground, t.key, press.tone * seen));
            if press.tone > 0.0 {
                st::soft_key(cv, rx, y, rw, rh, st::POP_KEY_CORNER, fill);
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
                    check(cv, right - CHECK + 2.0, top, mix(fill, t.ink, seen));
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
            if press.tone > 0.0 && seen > 0.0 {
                let (px, py, pw, ph) = press.rect(ax, ay + off, aw, ah);
                st::soft_key(cv, px, py, pw, ph, ph / 2.0, mix(t.ground, t.key, press.tone * seen));
            }
            self.word(cv, f, line_style(), words, 180.0, ay + 8.0 + off, seen, t.ink);
        }
        for (n, word) in self.words.iter().enumerate() {
            let main = n == 1;
            if seen <= 0.0 {
                continue;
            }
            let (kx, ky, kw, kh) = self.key(n);
            let press = self.touch.of(&n);
            let (px, py, pw, ph) = press.rect(kx, ky + off, kw, kh);
            let (paint, ink) = if main { (mix(t.full, t.full_down, press.tone), t.on) } else { (mix(t.key, t.down, press.tone), t.ink) };
            st::soft_key(cv, px, py, pw, ph, st::POP_KEY_CORNER + press.over(kw, kh), mix(t.ground, paint, seen));
            // (what takes a moment is told in the key, in its word's place)
            let dots = if main && self.way == Way::Does { ((self.waits - DOTS_AFTER) / 0.2).clamp(0.0, 1.0) } else { 0.0 };
            self.word(cv, f, key_style(), word, px + pw / 2.0, py + (ph - 20.0) / 2.0, seen * (1.0 - dots), ink);
            for k in 0..3 {
                if dots > 0.0 {
                    // (one after the other)
                    let lit = 0.35 + 0.65 * (0.5 + 0.5 * (std::f32::consts::TAU * (self.waits / 1.2 - k as f32 * 0.16)).sin());
                    cv.circle((px + pw / 2.0 + 9.0 * (k as f32 - 1.0)) * SCALE, (py + ph / 2.0) * SCALE, 2.5 * SCALE, mix(paint, ink, lit * dots));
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

/// The check of the one that is chosen, its box's left top at (x, y): as it stands on a page (shop/parts.rs "check").
fn check(cv: &mut Canvas, x: f32, y: f32, ink: Color) {
    let ((x, y), k) = (((x * SCALE).round(), (y * SCALE).round()), CHECK * SCALE / 24.0);
    for [a, b] in [[(5.0, 12.5), (9.7, 17.2)], [(9.7, 17.2), (19.0, 7.5)]] {
        cv.line(x + a.0 * k, y + a.1 * k, x + b.0 * k, y + b.1 * k, 1.8 * SCALE, ink);
    }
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
mod tests {
    use super::*;
    use crate::faceplate::look;
    use std::time::Duration;

    fn ask(f: &Typography, dark: bool) -> Ask {
        Ask::new(f, dark, "Delete Tide Table?", "What you saved in it goes with it.", "Keep", "Delete").sign(|cv, x, y, side, ink| signed(cv, x, y, side, ink))
    }
    /// The sign it is asked about: the stores' where they are built in, else a ring.
    fn signed(cv: &mut Canvas, x: f32, y: f32, side: f32, ink: Color) {
        #[cfg(feature = "net")]
        crate::shop::parts::sign(cv, "arcade", x, y, side, 0.0, true, ink);
        #[cfg(not(feature = "net"))]
        cv.arc((x + side / 2.0) * SCALE, (y + side / 2.0) * SCALE, side * 0.4 * SCALE, 3.0 * SCALE, 0.0, std::f32::consts::TAU, ink);
    }
    /// Frames of 8 ms, `ms` of them.
    fn run(a: &mut Ask, from: Instant, ms: u64) -> Instant {
        let mut now = from;
        for _ in 0..ms / 8 {
            now += Duration::from_millis(8);
            a.step(now);
        }
        now
    }
    fn tap(a: &mut Ask, n: usize) -> Option<Said> {
        let (x, y, w, h) = a.key(n);
        a.born -= Duration::from_secs(1);
        assert_eq!(a.touch(TOUCH_DOWN, x + w / 2.0, y + h / 2.0, 0), None);
        a.touch(TOUCH_UP, x + w / 2.0, y + h / 2.0, 20_000)
    }

    /// Yes: the key answers, then the box falls with all that stands in it, then it is gone; no: it falls at once.
    #[test]
    fn yes_and_the_box_falls_with_its_sign() {
        let _held = look::hold_worn();
        look::wear(look::settings_from(&[("form", "studio")]));
        let f = Typography::load();
        let mut a = ask(&f, false);
        let now = run(&mut a, crate::frame::time(), 800);
        assert!(!a.moving() && (a.veil() - VEIL.0).abs() < 0.001);
        assert_eq!(tap(&mut a, 1), Some(Said::Yes));
        let now = run(&mut a, now, 64);
        assert!(!a.falls() && a.there == 1.0, "one sees the key answer, and the sign is where it was");
        assert_eq!(a.touch(TOUCH_DOWN, 60.0, 740.0, 0), None, "and nothing else is answered");
        let now = run(&mut a, now, 64);
        assert!(a.falls() && !a.gone());
        run(&mut a, now, 800);
        assert!(a.gone() && a.veil() == 0.0);

        let mut a = ask(&f, true);
        let now = run(&mut a, crate::frame::time(), 800);
        assert_eq!(tap(&mut a, 0), Some(Said::No));
        assert!(a.falls());
        run(&mut a, now, 800);
        assert!(a.gone());
        look::wear(look::Settings::default());
    }

    /// The page laid there first, or taken from the picture it is: the same to the pixel in every picture of the way, and within what may be drawn on.
    #[test]
    fn over_a_picture_it_is_the_same_as_over_the_page() {
        let _held = look::hold_worn();
        look::wear(look::settings_from(&[("form", "studio")]));
        let f = Typography::load();
        let mut page = Canvas::new(crate::W, crate::H);
        page.fill(page.bounds(), 0xFFFF_FFFF);
        page.fill(crate::Rect::new(100, 300, 460, 700), 0xFF00_0000);
        let [mut one, mut other] = [0, 1].map(|_| ask(&f, false));
        let (mut laid, mut over) = (Canvas::new(crate::W, crate::H), Canvas::new(crate::W, crate::H));
        let mut now = crate::frame::time();
        for n in 0..24 {
            run(&mut other, now, 16);
            now = run(&mut one, now, 16);
            laid.copy_rows(&page, 0, crate::H as i32);
            one.draw(&mut laid, &f);
            other.draw_over(&page, &mut over, &f);
            assert!(laid.px[..] == over.px[..], "picture {n}");
        }
        assert!(one.up() > 0.9);
        look::wear(look::Settings::default());
    }

    /// The tap that put it up, made twice, does not say yes; beside it is no; a finger that leaves a key says nothing; pulled down it goes.
    #[test]
    fn only_a_finger_that_means_it_says_yes() {
        let _held = look::hold_worn();
        look::wear(look::settings_from(&[("form", "studio")]));
        let f = Typography::load();
        let mut a = ask(&f, false);
        let (x, y, w, h) = a.key(1);
        let at = (x + w / 2.0, y + h / 2.0);
        a.touch(TOUCH_DOWN, at.0, at.1, 0);
        assert_eq!(a.touch(TOUCH_UP, at.0, at.1, 0), None, "too soon");
        run(&mut a, crate::frame::time(), 800);
        a.born -= Duration::from_secs(1);
        a.touch(TOUCH_DOWN, at.0, at.1, 0);
        a.touch(TOUCH_MOVE, 180.0, 300.0, 0);
        assert_eq!(a.touch(TOUCH_UP, 180.0, 300.0, 0), None, "it left the key");
        // the phone was slow and the finger was there before the box
        let before = a.stands.unwrap() - 40_000;
        a.touch(TOUCH_DOWN, at.0, at.1, before);
        assert_eq!(a.touch(TOUCH_UP, at.0, at.1, before + 60_000), None, "it was not there to be read");
        // a little down and slowly: it comes back; far: it goes, and nothing was said yes to
        let top = a.place().1 + 10.0;
        a.touch(TOUCH_DOWN, 180.0, top, 0);
        for i in 1..=20u64 {
            a.touch(TOUCH_MOVE, 180.0, top + 2.0 * i as f32, i * 40_000);
        }
        assert_eq!(a.touch(TOUCH_UP, 180.0, top + 40.0, 21 * 40_000), None);
        assert!(!a.falls());
        a.touch(TOUCH_DOWN, 180.0, top, 0);
        for i in 1..=20u64 {
            a.touch(TOUCH_MOVE, 180.0, top + 8.0 * i as f32, i * 20_000);
        }
        assert_eq!(a.touch(TOUCH_UP, 180.0, top + 160.0, 21 * 20_000), Some(Said::No));
        let mut a = ask(&f, false);
        a.born -= Duration::from_secs(1);
        a.touch(TOUCH_DOWN, 180.0, 200.0, 0);
        assert_eq!(a.touch(TOUCH_UP, 180.0, 200.0, 0), Some(Said::No), "beside it");
        look::wear(look::Settings::default());
    }

    /// What could not be done is said in the same box, with one key that only closes it.
    #[test]
    fn it_says_when_it_could_not_be_done() {
        let _held = look::hold_worn();
        look::wear(look::settings_from(&[("form", "studio")]));
        let f = Typography::load();
        let mut a = ask(&f, false);
        let now = run(&mut a, crate::frame::time(), 800);
        assert_eq!(tap(&mut a, 1), Some(Said::Yes));
        a.busy();
        let now = run(&mut a, now, 160);
        a.failed(&f, "Could not delete it", "The phone's storage did not answer.");
        let now = run(&mut a, now, 800);
        assert!(!a.falls() && a.words == ["OK"] && a.there == 1.0);
        assert_eq!(tap(&mut a, 0), Some(Said::No));
        run(&mut a, now, 800);
        assert!(a.gone());
        look::wear(look::Settings::default());
    }

    /// What takes a moment keeps the box there, three dots in its key, until it is done.
    #[test]
    fn it_stays_until_it_is_done() {
        let _held = look::hold_worn();
        look::wear(look::settings_from(&[("form", "studio")]));
        let f = Typography::load();
        let mut a = ask(&f, false);
        let now = run(&mut a, crate::frame::time(), 800);
        assert_eq!(tap(&mut a, 1), Some(Said::Yes));
        a.busy();
        let now = run(&mut a, now, 2000);
        assert!(a.waits > 1.5 && !a.falls() && a.moving());
        a.done();
        let now = run(&mut a, now, 16);
        assert!(a.falls());
        run(&mut a, now, 800);
        assert!(a.gone());
        look::wear(look::Settings::default());
    }

    /// The third way has its own words and its own answer, and moves nothing else in the box.
    #[test]
    fn a_third_way_is_told_apart() {
        let _held = look::hold_worn();
        look::wear(look::settings_from(&[("form", "studio")]));
        let f = Typography::load();
        let plain = ask(&f, false).height();
        let mut a = ask(&f, false).also(&f, "Only take it off Home");
        assert_eq!(a.height(), plain + ALSO + ALSO_LINE);
        run(&mut a, crate::frame::time(), 800);
        let (x, y, w, h) = a.also_at().unwrap();
        let (x, y) = (x + w / 2.0, y + h / 2.0);
        a.touch(TOUCH_DOWN, x, y, 0);
        assert_eq!(a.touch(TOUCH_UP, x, y, 0), None, "not with the tap that put it up");
        a.born -= Duration::from_secs(1);
        a.touch(TOUCH_DOWN, x, y, 0);
        assert_eq!(a.touch(TOUCH_UP, x, y, 0), Some(Said::Also));
        assert!(a.falls());
        // it lies between the lines and the keys, and meets neither
        assert!(y + h / 2.0 <= a.key(0).1 - 8.0 && a.on(x, a.key(0).1) != Some(THIRD));
        look::wear(look::Settings::default());
    }

    /// A list of what can be done: a row says which, a switch stays where it is, a finger that goes down takes the box along from any row, and a row that has to be asked about
    /// becomes the question in the same box, which is then as high as that.
    #[test]
    fn what_can_be_done_is_a_list_that_can_become_a_question() {
        let _held = look::hold_worn();
        look::wear(look::settings_from(&[("form", "studio")]));
        let f = Typography::load();
        let list = || Ask::list(false, vec![Row::new("Rename").at("Tide Table"), Row::new("On Home").switch(false), Row::new("Delete")]);
        let at = |a: &Ask, n: usize| { let (x, y, w, h) = a.row(n); (x + w / 2.0, y + h / 2.0) };
        let mut a = list();
        assert_eq!((a.height(), a.row(0).1 - a.place().1, a.place().1 + a.place().3), (172.0, 8.0, 792.0));
        let mut now = run(&mut a, crate::frame::time(), 800);
        let tap = |a: &mut Ask, n: usize| { let (x, y) = at(a, n); a.touch(TOUCH_DOWN, x, y, 0); a.touch(TOUCH_UP, x, y, 60_000) };
        assert_eq!(tap(&mut a, 1), Some(Said::Row(1)));
        a.switched(1, true);
        now = run(&mut a, now, 600);
        assert!(!a.falls() && !a.moving() && a.knobs[1].value == 1.0);
        // pulled a little from a row it comes back, and no row was meant; far, it goes
        for (far, goes) in [(30.0, false), (150.0, true)] {
            let mut a = list();
            run(&mut a, now, 800);
            let (x, y) = at(&a, 0);
            a.touch(TOUCH_DOWN, x, y, 0);
            (1..=20u64).for_each(|i| assert_eq!(a.touch(TOUCH_MOVE, x, y + far * i as f32 / 20.0, i * 30_000), None));
            assert_eq!((a.touch(TOUCH_UP, x, y + far, 21 * 30_000), a.falls()), (goes.then_some(Said::No), goes));
        }
        // the question, where the list was: never away, never lower than either, and as high as it needs in the end
        assert_eq!(tap(&mut a, 2), Some(Said::Row(2)));
        a.turns(ask(&f, false));
        let (mut heights, to) = (Vec::new(), ask(&f, false).height());
        for _ in 0..100 {
            now = run(&mut a, now, 8);
            assert!(!a.falls() && a.rise.value == 1.0);
            heights.push(a.place().3);
        }
        assert!(heights.windows(2).all(|w| (-0.6..16.0).contains(&(w[1] - w[0]))) && heights[0] < 174.0 && a.place().3 == to, "{heights:?}");
        assert!(a.rows.is_empty() && a.name == "Delete Tide Table?" && a.there == 1.0);
        assert_eq!(super::tests::tap(&mut a, 1), Some(Said::Yes));
        look::wear(look::Settings::default());
    }

    /// One of a few is chosen in such a list: quiet words over it, a check at the one that is. What becomes of it is written in it where it stands; other rows come in the same box, and one that goes is left alone.
    #[test]
    fn one_of_a_few_is_chosen_in_a_list() {
        let _held = look::hold_worn();
        look::wear(look::settings_from(&[("form", "studio")]));
        let f = Typography::load();
        let rows = |phone: bool, value: &str| vec![Row::new("This phone").check(phone), Row::new("Studio Headphones").check(!phone).at(value)];
        let mut a = Ask::list(false, rows(true, "")).over("Play sound on");
        assert_eq!((a.height(), a.row(0).1 - a.place().1, a.row(1).1 + ROW), (160.0, 48.0, 784.0));
        let mut now = run(&mut a, crate::frame::time(), 800);
        let ink = |a: &Ask, n: usize| {
            let mut cv = Canvas::new(crate::W, crate::H);
            let all = cv.bounds();
            cv.fill(all, st::GROUND);
            a.draw_box(&mut cv, &f);
            let (x, y, w, h) = a.row(n);
            // (where its check stands, up to where words end)
            let at = st::rect(x + w - ROW_IN - 20.0, y, 20.0, h);
            (at.y0..at.y1).flat_map(|y| (at.x0..at.x1).map(move |x| (x, y))).filter(|(x, y)| cv.px[*y as usize * cv.w + *x as usize] & 255 < 64).count()
        };
        assert!(ink(&a, 0) > 40 && ink(&a, 1) == 0);
        a.says(rows(false, ""));
        assert!(!a.moving() && ink(&a, 0) == 0 && ink(&a, 1) > 40, "at once, and nothing else moves");
        // more rows than before
        let more = |n: usize| (0..n).map(|n| Row::new(format!("Headphones {n}")).check(n == 1)).collect::<Vec<_>>();
        a.says(more(3));
        a.says(more(3));
        now = run(&mut a, now, 800);
        assert!((a.rows.len(), a.over.as_str(), a.place().3) == (3, "Play sound on", 212.0) && !a.moving() && !a.falls());
        let (x, y, w, h) = a.row(2);
        a.touch(TOUCH_DOWN, x + w / 2.0, y + h / 2.0, 0);
        assert_eq!(a.touch(TOUCH_UP, x + w / 2.0, y + h / 2.0, 60_000), Some(Said::Row(2)));
        a.says(more(5));
        assert!(a.falls() && a.rows.len() == 3);
        run(&mut a, now, 800);
        assert!(a.gone());
        look::wear(look::Settings::default());
    }

    /// A list that became a question, and one that could not be done, are in the end the same picture as if that had been asked at once: the page under the box is whole wherever the box
    /// had been higher.
    #[test]
    fn the_page_is_whole_where_the_box_was_higher() {
        let _held = look::hold_worn();
        look::wear(look::settings_from(&[("form", "studio")]));
        let f = Typography::load();
        for dark in [false, true] {
            let page = || {
                let mut cv = Canvas::new(crate::W, crate::H);
                cv.fill(cv.bounds(), if dark { 0xFF00_0000 } else { 0xFFFF_FFFF });
                (0..10).for_each(|n| cv.round_rect(st::rect(8.0, 100.0 + 68.0 * n as f32, 344.0, 64.0), 46.0, if dark { 0xFF90_9090 } else { 0xFF30_3030 }));
                cv.round_rect(st::rect(12.0, 725.0, 336.0, 63.0), 54.0, if dark { 0xFFFF_FFFF } else { 0xFF00_0000 });
                cv
            };
            let at_rest = |mut a: Ask, then: &dyn Fn(&mut Ask)| {
                let now = run(&mut a, crate::frame::time(), 900);
                let mut cv = page();
                a.draw(&mut cv, &f);
                then(&mut a);
                run(&mut a, now, 1600);
                let mut cv = page();
                a.draw(&mut cv, &f);
                cv
            };
            let list = Ask::list(dark, (0..5).map(|n| Row::new(&format!("Row {n}"))).collect());
            let (turned, at_once) = (at_rest(list, &|a| a.turns(ask(&f, dark))), at_rest(ask(&f, dark), &|_| ()));
            assert_eq!(crate::still::differs(&turned, turned.bounds(), &at_once, (0, 0)), None);
        }
        look::wear(look::Settings::default());
    }

    /// (The owner, 27 December: "before settling, icons and text shift position by a few pixels".) As it comes, picture by picture: the keys and their words are one picture that goes up by whole pixels, never
    /// down and never after it had stood; and so do the rows of a list. The last picture of the way is the one at rest.
    #[test]
    fn nothing_in_it_shifts_as_it_comes() {
        let _held = look::hold_worn();
        look::wear(look::settings_from(&[("form", "studio")]));
        let f = Typography::load();
        // (the keys, or the last row, with what is written there; from 8 under their top, for they are round)
        let choice = Ask::list(false, vec![Row::new("This phone").check(true), Row::new("Studio Headphones").check(true)]).over("Play sound on");
        let lists = [ask(&f, false), Ask::list(false, vec![Row::new("Copy link"), Row::new("Delete")]), choice];
        for (mut a, x0, x1) in lists.into_iter().zip([(30, 690), (40, 600), (40, 680)]).map(|(a, (x0, x1))| (a, x0, x1)) {
            let page = || {
                let mut cv = Canvas::new(crate::W, crate::H);
                cv.fill(cv.bounds(), 0xFFFF_FFFF);
                cv
            };
            let mut rest = page();
            let mut end = if a.rows.is_empty() { ask(&f, false) } else { Ask::list(false, a.rows.clone()).over(a.over.clone()) };
            run(&mut end, crate::frame::time(), 1200);
            end.draw(&mut rest, &f);
            let (y, h) = if a.rows.is_empty() { (a.key(0).1, KEY_H) } else { (a.row(1).1, ROW) };
            let (y0, y1) = ((y * SCALE) as i32 + 40, ((y + h) * SCALE) as i32 - 36);
            // (and all from the words over them on, where there are such)
            let y0 = if a.over.is_empty() { y0 } else { ((a.row(0).1 - 26.0) * SCALE) as i32 };
            let (mut now, mut at, mut stood, mut asked) = (crate::frame::time(), None::<i32>, 0, Vec::new());
            a.step(now);
            for n in 0..80 {
                now += Duration::from_micros(16_667);
                let moves = a.step(now);
                let mut cv = page();
                a.draw(&mut cv, &f);
                // (as soon as all of it is clear and on the glass)
                let off = ((a.height() + st::POP_IN) * (1.0 - a.rise.value) * SCALE).round() as i32;
                if a.there >= 1.0 {
                    let on = |y: i32, cv: &Canvas| (x0..x1).map(|x| cv.get(x, y)).collect::<Vec<_>>();
                    assert!((y0..y1).filter(|y| y + off < crate::H as i32).all(|y| on(y, &rest) == on(y + off, &cv)), "picture {n}, {off} from its place: it is another picture");
                    let goes = at.map_or(1, |at| at - off);
                    assert!(goes >= 0 && (goes == 0 || stood < 2), "picture {n}: it had stood, and goes on by {goes}");
                    stood = if goes == 0 { stood + 1 } else { 0 };
                    at = Some(off);
                }
                if !moves {
                    assert!(cv.px[..] == rest.px[..], "the last picture of the way is the one at rest");
                    assert!(asked[..] == rest.px[..], "and whoever draws only while it says that it moves has drawn that");
                    break;
                }
                asked = cv.px.to_vec();
                assert!(n < 79, "it comes to rest");
            }
            assert!(at == Some(0));
        }
        look::wear(look::Settings::default());
    }

    /// Under Reduce motion it is there, and away, at once.
    #[test]
    fn it_does_not_move_for_somebody_who_wants_none() {
        let _held = look::hold_worn();
        look::wear(look::settings_from(&[("form", "studio"), ("reduce", "on")]));
        let f = Typography::load();
        let mut a = ask(&f, false);
        let now = run(&mut a, crate::frame::time(), 16);
        assert!(!a.moving());
        assert_eq!(tap(&mut a, 1), Some(Said::Yes));
        run(&mut a, now, 16);
        assert!(a.gone());
        look::wear(look::Settings::default());
    }

    /// ASK_SHOTS=dir writes the box at rest and on its way, light and dark (PPM), for the eye.
    #[test]
    fn pictures() {
        let Ok(dir) = std::env::var("ASK_SHOTS") else { return };
        let _held = look::hold_worn();
        look::wear(look::settings_from(&[("form", "studio")]));
        let f = Typography::load();
        for dark in [false, true] {
            let mut a = ask(&f, dark);
            if std::env::var("ASK_ALSO").is_ok() {
                a = a.also(&f, "Only take it off Home");
            }
            let shot = |a: &Ask, name: &str| {
                let mut cv = Canvas::new(crate::W, crate::H);
                let all = cv.bounds();
                cv.fill(all, if dark { dark::BLACK } else { st::GROUND });
                for n in 0..12 {
                    st::tile(&mut cv, 12.0 + 170.0 * (n % 2) as f32, 100.0 + 116.0 * (n / 2) as f32, 166.0, 112.0, if dark { dark::BOX } else { st::TILE });
                }
                a.draw(&mut cv, &f);
                let mut out = format!("P6 {} {} 255\n", cv.w, cv.h).into_bytes();
                out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
                std::fs::write(format!("{dir}/ask-{name}{}.ppm", if dark { "-dark" } else { "" }), out).expect("a picture");
            };
            let mut now = crate::frame::time();
            let mut l = Ask::list(dark, vec![Row::new("Rename"), Row::new("On Home").switch(true), Row::new("Permissions"), Row::new("In the App Store").at("Since Sunday"), Row::new("Delete")]);
            run(&mut l, now, 800);
            shot(&l, "list");
            l.turns(ask(&f, dark));
            for n in 1..=5 {
                now = run(&mut l, now, 40);
                shot(&l, &format!("turns-{n}"));
            }
            for (ms, name) in [(96, "comes-1"), (96, "comes-2"), (96, "comes-3"), (600, "rests")] {
                now = run(&mut a, now, ms);
                shot(&a, name);
            }
            tap(&mut a, 1);
            for name in ["yes", "falls-1", "falls-2", "falls-3"] {
                now = run(&mut a, now, 80);
                shot(&a, name);
            }
        }
        look::wear(look::Settings::default());
    }
}
