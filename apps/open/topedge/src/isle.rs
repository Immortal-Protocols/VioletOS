//! The island opened (901 of the canvas): what is being built, with its steps under it.
//!
//! It is one shape from the word beside the camera to **the card that hangs there with a question or a message** (card.rs `CARD`: as wide, with the same round shoulders into the glass's edge and the same corners, 28 of the page free at both
//! sides), and one number says where it is on that way, `k`: a finger has it one to one, at any moment, and let go of it goes on by itself on one spring that does not swing. **It gets wider and lower together, all the way.** Closing is the
//! same way back. At 0 it is the very shape of the word (`shape` gives that back as it is), so nothing jumps at either end.
//!
//! (28 December 2026, the owner, of one 8 from the glass with a hill at its foot: "too wide ... no nice smoothed corners falling off at the edge the way I like it, also the left and right side now have no space, I want this card to have the
//! same width as the other pop ups"; "curve doesn't look nice at the bottom"; and of her ring: "why is it off balance". So there is no hill, and she stands there once: her ring at the end of the first row, as far from the card's side as
//! the word at its beginning. Touched it leads to her page.)
//!
//! The word and her ring go to the two ends of their row as it gets wider. What else stands in it is carried by the black, about the middle of the room under that row and as large as that is by now (carried.rs), and gets its light on the way.
use crate::{
    card::CARD,
    card::ring_first,
    carried::Carried,
    draw::{Tones, BLACK, T14, WHITE},
    her,
    liquid::{Shape, CAMERA_Y, HALF_W, PACE},
};
use violet::{
    faceplate::{afar, dark, glint, parts::wrap, spring::{bezier, spring, Motion}, tokens::Spring, Typography, SCALE},
    top::{Say, Step, What},
    Canvas, Rect,
};

pub mod speech;
use speech::Speech;

/// So much of its width comes softly, the rest in step with its depth.
const SOFTLY: f32 = 0.35;
/// From where to where of the way what stands in it gets its light.
const LIGHTS: (f32, f32) = (0.25, 0.9);
/// Where the first step stands; a line of one; what is between two of them; and what is under the last one.
const FIRST: f32 = 56.0;
const LINE: f32 = 20.0;
const APART: f32 = 16.0;
const UNDER: f32 = 20.0;
/// How far in from the card's sides everything stands, as in every card there; where a row begins, where its words do and how wide they may be.
const INSET: f32 = 20.0;
pub const IN: f32 = HALF_W - CARD.w + INSET;
const WORDS: f32 = IN + 30.0;
const ROOM: f32 = HALF_W + CARD.w - INSET - WORDS;
/// The middle of her ring at the other end of the first row: what is seen of it ends where the row does. (The word at the beginning and the marks under it begin 1 in from there.)
pub const SIGN: f32 = HALF_W + CARD.w - INSET - 1.0 - crate::cloth::LINE * her::RING;
/// A step is on so many lines at the most.
const LINES: usize = 3;
const OPENS: Spring = spring(0.50, 1.0);
const CLOSES: Spring = spring(0.44, 1.0);
/// All of the glass is hers: it is as wide as this then (its corners are beyond the glass), and so deep.
const HERS: Spring = spring(0.59, 1.0);
const BEYOND: f32 = 240.0;
const DEEPEST: f32 = 880.0;
/// Pulled past its place it gives by no more than this share of the way; let go it goes where the finger would have been so long after that (s), if that is more than half of it.
const GIVES: f32 = 0.05;
const GOES_ON: f32 = 0.12;
/// A mark of a step, how thick its line is, and the check that draws itself.
const MARK: f32 = 18.0;
const THICK: f32 = 1.7;
const CHECKS: Spring = spring(0.34, 1.0);
/// So many steps are said of a work at the most (violet::top `Say::steps`).
pub const MOST: usize = 4;
/// As many rows (device pixels) as its picture has at the most.
pub const ROWS: usize = ((FIRST + MOST as f32 * (LINES as f32 * LINE + APART) - APART + UNDER) * SCALE) as usize + 1;

/// A step: its words, on one line or more, how it stands, and how much of its check is drawn.
struct Row {
    word: String,
    lines: Vec<String>,
    step: Step,
    done: Motion,
}
impl Row {
    fn high(&self) -> f32 {
        LINE * self.lines.len() as f32
    }
}

/// Where her ring stands in it once it is open: at its right end, or, where it is first beside the camera too (card.rs `ring_first`), at its left.
pub fn sign() -> f32 {
    if ring_first() { 2.0 * HALF_W - SIGN } else { SIGN }
}

pub struct Isle {
    k: Motion,
    open: bool,
    held: bool,
    /// How far on its way over all of the glass it is.
    all: Motion,
    /// So far down it reaches when it is open.
    full: Motion,
    steps: Vec<Row>,
    /// It is what she says in a talk that stands in it: it opens by itself, takes no more of the glass than it is, and the page stays as light as it is.
    speech: Option<Speech>,
    /// Half the width of the word's own black, and how deep that is.
    word: (f32, f32),
}
impl Default for Isle {
    fn default() -> Self {
        Isle { k: Motion::at(0.0), open: false, held: false, all: Motion::at(0.0), full: Motion::at(foot_of(FIRST + LINE)), steps: Vec::new(), speech: None, word: (100.0, 44.0) }
    }
}

fn smooth((a, b): (f32, f32), x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}
/// How far down it reaches when its last line ends there.
fn foot_of(last: f32) -> f32 {
    last + UNDER
}
/// The words of a step: on the next line what the one before has no room for. (Only of what is longer than three lines something is left out, and says so.)
fn lines_of(f: &Typography, word: &str) -> Vec<String> {
    let mut all = wrap(f, T14, word, ROOM);
    if all.len() > LINES {
        let rest = all[LINES - 1..].join(" ");
        all.truncate(LINES - 1);
        all.push(rest);
    }
    all.iter().map(|l| f.fit(T14, l, ROOM)).collect()
}
/// What it shows of `s`: its steps, or where nobody told any, what it says of itself.
fn steps_of(s: &Say) -> Vec<(String, Step)> {
    let What::Note { steps, line, .. } = &s.what else { return Vec::new() };
    if steps.is_empty() { vec![(line.clone(), Step::Now)] } else { steps[steps.len().saturating_sub(MOST)..].to_vec() }
}

impl Isle {
    /// More of it is there than the word.
    pub fn is(&self) -> bool {
        self.k.value > 0.0 || self.open || self.held
    }
    pub fn moving(&self) -> bool {
        self.k.moving() || self.all.moving() || self.full.moving() || self.held || self.steps.iter().any(|s| s.done.moving()) || self.speech.as_ref().is_some_and(Speech::moving)
    }
    pub fn open(&self) -> bool {
        self.open
    }
    /// A finger has it, and it is more than the word: it may go anywhere. (The time and the charge step aside for that as for one that opens by itself. They stood there until the finger let go, and the black ran over them.)
    pub fn held(&self) -> bool {
        self.held && self.k.value > 0.0
    }
    /// What it is about is so now. `word`: half the width and the depth of the word it comes out of.
    pub fn says(&mut self, s: &Say, word: (f32, f32), f: &Typography) {
        self.word = word;
        let there = self.k.value > 0.3;
        let was = std::mem::take(&mut self.steps);
        self.steps = steps_of(s).into_iter().map(|(word, step)| {
            let to = if step == Step::Done { 1.0 } else { 0.0 };
            let mut done = was.iter().find(|w| w.word == word).map_or(Motion::at(to), |w| w.done);
            if !there { done.set(to) } else if done.target != to { done.aim(to) }
            Row { lines: lines_of(f, &word), word, step, done }
        }).collect();
        let full = foot_of(self.rows().last().map_or(FIRST + LINE, |(y, row)| y + row.high()));
        if !there { self.full.set(full) } else if self.full.target != full { self.full.aim(full) }
    }
    /// The same of a talk: what she says at this moment.
    pub fn speaks(&mut self, s: &violet::top::Says, word: (f32, f32), f: &Typography, now: std::time::Instant) {
        self.word = word;
        let there = self.k.value > 0.3;
        let speech = self.speech.get_or_insert_with(Speech::default);
        speech.says(s, f, now);
        let full = foot_of(speech.low());
        if !there { self.full.set(full) } else if self.full.target != full { self.full.aim(full) }
    }
    /// It is open for that.
    pub fn is_speech(&self) -> bool {
        self.speech.is_some()
    }
    /// All of the glass is its own while it is there: a touch beside it closes it.
    pub fn takes_all(&self) -> bool {
        self.is() && self.speech.is_none()
    }
    /// Where a finger is its own (device pixels), as long as that is not all of the glass.
    pub fn grip(&self) -> [i32; 4] {
        [(HALF_W - CARD.w) * SCALE, 0.0, (HALF_W + CARD.w) * SCALE, (self.full.value + 8.0) * SCALE].map(|v| v as i32)
    }
    pub fn speech_goes_on(&mut self, now: std::time::Instant, still: bool) {
        if self.k.value <= 0.0 && !self.open && !self.held {
            self.speech = None;
        } else if let Some(speech) = &mut self.speech {
            speech.step(now, still);
        }
    }
    /// The first row (device pixels) in which what stands in it is another one.
    pub fn first_row(&self) -> i32 {
        if self.speech.is_some() { speech::first_row() } else { (2.0 * CAMERA_Y * SCALE) as i32 }
    }
    /// Every step, and where it stands.
    fn rows(&self) -> impl Iterator<Item = (f32, &Row)> {
        self.steps.iter().scan(FIRST, |y, row| {
            let at = *y;
            *y += row.high() + APART;
            Some((at, row))
        })
    }
    fn way(&self) -> f32 {
        self.full.value - self.word.1
    }
    /// A finger takes it where it is, and pulls it so many points from there. (`from`: where that was, as `at` said it.)
    pub fn at(&self) -> f32 {
        self.k.value
    }
    pub fn follows(&mut self, from: f32, dy: f32) {
        self.held = true;
        let k = from + dy / self.way();
        self.k.set(if k > 1.0 { 1.0 + GIVES * (1.0 - (-(k - 1.0) / GIVES * 0.5).exp()) } else { k.max(0.0) });
    }
    /// It is let go of, at so many points a second: whether it opens.
    pub fn lets_go(&mut self, speed: f32) -> bool {
        let v = (speed / self.way()).clamp(-6.0, 6.0);
        self.held = false;
        self.goes(self.k.value + GOES_ON * v > 0.5, speed, false);
        self.open
    }
    pub fn goes(&mut self, open: bool, speed: f32, still: bool) {
        (self.open, self.held) = (open, false);
        let to = if open { 1.0 } else { 0.0 };
        if still { self.k.set(to) } else { self.k.to(to, (speed / self.way()).clamp(-6.0, 6.0)) }
    }
    /// All of the glass is hers: it goes on down.
    pub fn hers(&mut self) {
        self.all.aim(1.0);
    }
    pub fn covers(&self) -> bool {
        self.all.value > 0.985
    }
    pub fn gone(&mut self) {
        *self = Isle::default();
    }
    pub fn step(&mut self, dt: f32) {
        if !self.held && self.k.moving() {
            self.k.step_evenly(dt, if self.open { &OPENS } else { &CLOSES }, PACE / self.way());
            // (back at the word it is that: past it there is nothing)
            if self.k.value < 0.0 {
                self.k.set(0.0);
            }
        }
        self.all.step_evenly(dt, &HERS, PACE / (DEEPEST - self.full.value));
        self.full.step_evenly(dt, &OPENS, PACE);
        for s in &mut self.steps {
            s.done.step(dt, &CHECKS, 0.004);
        }
    }

    /// It goes from the word to where it is open, or back, or over all of the glass.
    pub fn on_its_way(&self) -> bool {
        self.k.moving() || self.held || self.all.moving()
    }
    /// How far the word and its sign have gone out, as all of it becomes hers.
    pub fn goes_out(&self) -> f32 {
        smooth((0.0, 0.35), self.all.value)
    }
    /// All that its picture is made of, but for the light.
    pub fn made_of(&self) -> String {
        if let Some(speech) = &self.speech {
            return format!("says {} {:.2}", speech.picture(), self.full.value);
        }
        format!("{:?} {:.2}", self.steps.iter().map(|s| (&s.word, s.step, (s.done.value * 100.0) as i32)).collect::<Vec<_>>(), self.full.value)
    }
    /// How much of the way to both sides it has gone.
    pub fn wide(&self) -> f32 {
        let k = self.k.value.clamp(0.0, 1.0);
        SOFTLY * smooth((0.0, 1.0), k) + (1.0 - SOFTLY) * k
    }
    /// How much of its light what stands in it has.
    pub fn light(&self) -> f32 {
        smooth(LIGHTS, self.k.value) * (1.0 - smooth((0.0, 0.35), self.all.value))
    }
    /// What of its light the page behind it keeps, of 256.
    pub fn keeps(&self, night: bool) -> i32 {
        // (under what she says it is as light as it was, until all of the glass becomes hers)
        afar::keeps(if self.speech.is_some() { smooth((0.0, 0.5), self.all.value) } else { self.k.value }, night)
    }
    /// The shape of the word's black, as far as it is on its way from there.
    pub fn shape(&self, s: Shape) -> Shape {
        if self.k.value <= 0.0 {
            return s;
        }
        let (k, wide, all) = (self.k.value, self.wide(), self.all.value.max(0.0));
        let (on, foot) = (k.min(1.0), mix(mix(s.h, self.full.value, k), DEEPEST, all));
        Shape { x: mix(s.x, HALF_W, wide), w: mix(mix(s.w, CARD.w, wide), BEYOND, smooth((0.0, 0.5), all)), h: foot, r: mix(s.r, CARD.r, on), k: mix(s.k, CARD.k, on) }
    }
    /// Where the black (`now`) has what stands in it, as long as it is on its way: it goes with that, under the word (carried.rs). The steps, and what she says.
    pub fn by(&self, now: &Shape) -> Option<Carried> {
        let first = if self.speech.is_some() { speech::TOP } else { FIRST };
        Carried::by(now, &Shape { h: self.full.value, ..CARD }, 2.0 * CAMERA_Y, (first, self.full.value - UNDER))
    }
    /// So many rows of its picture are its own.
    pub fn rows_of_it(&self) -> usize {
        ((self.full.value.max(self.full.target) * SCALE) as usize).min(ROWS)
    }
    /// A touch there is on her ring, in the black, or beside it.
    pub fn hit(&self, x: f32, y: f32) -> Hit {
        if (x - sign()).abs() < 30.0 && (y - CAMERA_Y).abs() < 28.0 { Hit::Ring } else if y > self.full.value + 6.0 || y > 48.0 && (x - HALF_W).abs() > CARD.w { Hit::Beside } else { Hit::Within }
    }

    /// What else stands in it, all of it in its place: the steps. `clock`: the light's.
    pub fn draw(&self, cv: &mut Canvas, f: &Typography, t: &Tones, clock: f64) {
        let rows = (((self.full.value.max(self.full.target)) * SCALE) as i32).min(cv.h as i32);
        cv.fill(Rect::new(0, 0, cv.w as i32, rows), BLACK);
        if let Some(speech) = &self.speech {
            return speech.draw(cv, f, self.full.value - UNDER);
        }
        for (y, row) in self.rows() {
            // (one that comes while it is open gets its light as there is room for it)
            let there = smooth((4.0, UNDER - 2.0), self.full.value - y - row.high());
            if there <= 0.0 {
                continue;
            }
            let ink = |c| violet::mix(BLACK, c, there);
            let done = row.done.value.clamp(0.0, 1.0);
            mark(cv, IN, y + (LINE - MARK) / 2.0, done, row.step == Step::Now, there);
            // (one light goes through both lines, first the one and then the other)
            let long: f32 = row.lines.iter().map(|l| f.width(T14, l)).sum();
            let mut before = 0.0;
            for (i, line) in row.lines.iter().enumerate() {
                let y = y + LINE * i as f32;
                match row.step {
                    Step::Now => glint::draw_part(cv, f, T14, line, WORDS, y, ink(dark::SECOND), ink(WHITE), clock, (WORDS - before, long)),
                    _ => f.label(cv, T14, line, WORDS, y, ink(violet::mix(WHITE, t.soft, done))),
                }
                before += f.width(T14, line);
            }
        }
    }
}
/// What a touch meets.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hit {
    Ring,
    Within,
    Beside,
}
/// A circle for what comes, with a dot in it where she is, and the check it becomes, which draws itself as the circle goes. (As in the talk: apps/open/agent/src/pages/steps.rs.)
fn mark(cv: &mut Canvas, x: f32, y: f32, done: f32, here: bool, there: f32) {
    let (cx, cy, s) = (x + MARK / 2.0, y + MARK / 2.0, SCALE);
    let circle = 1.0 - (done * 2.0).min(1.0);
    if circle > 0.0 {
        cv.ring(cx * s, cy * s, 7.2 * s, THICK * s, violet::mix(BLACK, dark::HINT, circle * there));
        if here {
            cv.circle(cx * s, cy * s, 2.6 * s, violet::mix(BLACK, WHITE, circle * there));
        }
    }
    let way = [(4.2f32, 9.6f32), (7.6, 12.8), (14.0, 5.6)];
    let long: [f32; 2] = std::array::from_fn(|i| (way[i + 1].0 - way[i].0).hypot(way[i + 1].1 - way[i].1));
    let mut left = bezier([0.3, 0.0, 0.2, 1.0], done) * (long[0] + long[1]);
    for i in 0..2 {
        let k = (left / long[i]).clamp(0.0, 1.0);
        if k > 0.0 {
            let (a, b) = (way[i], way[i + 1]);
            cv.line((x + a.0) * s, (y + a.1) * s, (x + a.0 + (b.0 - a.0) * k) * s, (y + a.1 + (b.1 - a.1) * k) * s, THICK * s, violet::mix(BLACK, dark::WORDS, there));
        }
        left -= long[i];
    }
}

#[cfg(test)]
mod tests;
