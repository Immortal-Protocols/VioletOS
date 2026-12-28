//! The island opened (892 of the canvas): what is being built, with its steps under it.
//!
//! (28 December 2026, the owner, of a card that came down: "it just looks like a block coming down. I want to be able to close and open it, it should have no space on the edge left and right and should be more like 590 with the agent
//! button; when pulling down it has the full edge left and right, and when closing it goes to the dynamic island on top".) So it is one shape from the word beside the camera to all of the glass's edge, and one number says where it is
//! on that way, `k`: a finger has it one to one, at any moment, and let go of it goes on by itself on one spring that does not swing. It gets wider and lower together, reaches both sides of the glass a little before half of the way,
//! and gets its hill from there on; closing is the same way back. At 0 it is the very shape of the word (`shape` gives that back as it is), so nothing jumps at either end.
//!
//! The word and the sign beside it go to the two ends of their row as it gets wider. What else stands in it lies still in its place, is uncovered by the edge, and gets its light as one.
use crate::{
    draw::{words, Tones, BLACK, T14, WHITE},
    liquid::{Shape, HALF_W},
};
use violet::{
    faceplate::{afar, dark, glint, ring, spring::{bezier, spring, Motion}, tokens::Spring, Typography, SCALE},
    top::{Say, Step, What},
    Canvas,
};

/// Where the first step stands, how far it is from one to the next, and how much there is under the last: her ring, and the hill.
const FIRST: f32 = 66.0;
const PITCH: f32 = 36.0;
const UNDER: f32 = 72.0;
/// How far in from the glass a row begins, where its words do, and where the middle of the sign at the other end is.
pub const IN: f32 = 24.0;
const WORDS: f32 = IN + 32.0;
pub const SIGN: f32 = 2.0 * HALF_W - 38.0;
/// Her ring: its box, and how far over the lowest point its middle is.
const RING: f32 = 44.0;
const RING_UP: f32 = 60.0;
/// It is as wide as this then (so that its round corners are beyond the glass), its corners, and how softly it runs into the edge; the hill, how deep and how far to each side.
const HALF: f32 = 230.0;
const CORNER: f32 = 48.0;
const RUNS: f32 = 2.0;
const HILL: (f32, f32) = (30.0, 150.0);
/// From where to where of the way it gets as wide as the glass, gets its hill, and what stands in it gets its light.
const WIDENS: (f32, f32) = (0.0, 0.46);
const BOWS: (f32, f32) = (0.22, 0.95);
const LIGHTS: (f32, f32) = (0.35, 0.78);
const OPENS: Spring = spring(0.46, 1.0);
/// All of the glass is hers.
const HERS: Spring = spring(0.52, 1.0);
const DEEPEST: f32 = 880.0;
/// Pulled past its place it gives by no more than this share of the way; let go it goes where the finger would have been so long after that (s), if that is more than half of it.
const GIVES: f32 = 0.05;
const GOES_ON: f32 = 0.12;
/// A mark of a step, how thick its line is, and the check that draws itself.
const MARK: f32 = 18.0;
const THICK: f32 = 1.7;
const CHECKS: Spring = spring(0.34, 1.0);
pub const MOST: usize = 5;

pub struct Isle {
    k: Motion,
    open: bool,
    held: bool,
    /// How far on its way over all of the glass it is.
    all: Motion,
    /// So far down it reaches when it is open.
    full: Motion,
    /// The steps there are, by their words, and how much of each one's check is drawn.
    steps: Vec<(String, Step, Motion)>,
    /// How deep the word's own black is.
    bead: f32,
}
impl Default for Isle {
    fn default() -> Self {
        Isle { k: Motion::at(0.0), open: false, held: false, all: Motion::at(0.0), full: Motion::at(FIRST + PITCH + UNDER), steps: Vec::new(), bead: 44.0 }
    }
}

fn smooth((a, b): (f32, f32), x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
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
        self.k.moving() || self.all.moving() || self.full.moving() || self.held || self.steps.iter().any(|s| s.2.moving())
    }
    pub fn open(&self) -> bool {
        self.open
    }
    /// What it is about is so now.
    pub fn says(&mut self, s: &Say, bead: f32) {
        self.bead = bead;
        let there = self.k.value > 0.3;
        let was = std::mem::take(&mut self.steps);
        self.steps = steps_of(s).into_iter().map(|(word, step)| {
            let to = if step == Step::Done { 1.0 } else { 0.0 };
            let mut done = was.iter().find(|w| w.0 == word).map_or(Motion::at(to), |w| w.2);
            if !there { done.set(to) } else if done.target != to { done.aim(to) }
            (word, step, done)
        }).collect();
        let full = FIRST + PITCH * self.steps.len().max(1) as f32 + UNDER;
        if !there { self.full.set(full) } else if self.full.target != full { self.full.aim(full) }
    }
    fn way(&self) -> f32 {
        self.full.value - self.bead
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
            self.k.step(dt, &OPENS, 0.0004);
            // (back at the word it is that: past it there is nothing)
            if self.k.value < 0.0 || !self.open && self.k.value < 0.002 {
                self.k.set(0.0);
            }
        }
        self.all.step(dt, &HERS, 0.001);
        self.full.step(dt, &OPENS, 0.05);
        for s in &mut self.steps {
            s.2.step(dt, &CHECKS, 0.004);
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
    /// All that its picture is made of, but for the light and her ring.
    pub fn made_of(&self) -> String {
        format!("{:?} {:.2}", self.steps.iter().map(|s| (&s.0, s.1, (s.2.value * 100.0) as i32)).collect::<Vec<_>>(), self.full.value)
    }
    /// How much of the way to both sides of the glass it has gone.
    pub fn wide(&self) -> f32 {
        smooth(WIDENS, self.k.value)
    }
    /// How far its middle hangs under the straight part of its edge, and so far to each side of that.
    pub fn hill(&self) -> (f32, f32) {
        (HILL.0 * smooth(BOWS, self.k.value) * (1.0 - self.all.value.clamp(0.0, 1.0)), HILL.1)
    }
    /// How much of its light what stands in it has.
    pub fn light(&self) -> f32 {
        smooth(LIGHTS, self.k.value) * (1.0 - smooth((0.0, 0.35), self.all.value))
    }
    /// What of its light the page behind it keeps, of 256.
    pub fn keeps(&self, night: bool) -> i32 {
        256 - (256.0 * if night { afar::UNDER.1 } else { afar::UNDER.0 } * self.k.value.clamp(0.0, 1.0)).round() as i32
    }
    /// The shape of the word's black, as far as it is on its way from there. (The hill hangs under it: `hill`.)
    pub fn shape(&self, s: Shape) -> Shape {
        if self.k.value <= 0.0 {
            return s;
        }
        let (k, wide) = (self.k.value, self.wide());
        let foot = mix(mix(s.h, self.full.value, k), DEEPEST, self.all.value.max(0.0));
        Shape { x: mix(s.x, HALF_W, wide), w: mix(s.w, HALF, wide), h: foot - self.hill().0, r: mix(s.r, CORNER, wide), k: mix(s.k, RUNS, wide) }
    }
    /// How deep it is in a column when it is open.
    fn foot(&self, x: f32) -> f32 {
        let (hill, far) = self.hill();
        self.full.value - hill + hill * bow((x - HALF_W) / far)
    }
    /// A touch there is on her ring, in the black, or beside it.
    pub fn hit(&self, x: f32, y: f32) -> Hit {
        let ring = (HALF_W, self.full.value - RING_UP);
        if (x - ring.0).abs() < 60.0 && (y - ring.1).abs() < 30.0 { Hit::Ring } else if y > self.foot(x) + 6.0 { Hit::Beside } else { Hit::Within }
    }

    /// What else stands in it: the steps, and her ring in the hill. `t`: the light's clock.
    pub fn draw(&self, cv: &mut Canvas, f: &Typography, t: &Tones, her: &ring::Ring, clock: f64) {
        let rows = (((self.full.value.max(self.full.target)) * SCALE) as i32).min(cv.h as i32);
        cv.fill(violet::Rect::new(0, 0, cv.w as i32, rows), BLACK);
        for (i, (word, step, done)) in self.steps.iter().enumerate() {
            let (y, done) = (FIRST + PITCH * i as f32, done.value.clamp(0.0, 1.0));
            mark(cv, IN, y + 10.0 - MARK / 2.0, done, *step == Step::Now);
            let room = 2.0 * HALF_W - IN - WORDS;
            match step {
                Step::Now => glint::draw(cv, f, T14, &f.fit(T14, word, room), WORDS, y, dark::SECOND, WHITE, clock),
                _ => words(cv, f, T14, word, WORDS, y, room, violet::mix(WHITE, t.soft, done)),
            }
        }
        her.draw(cv, HALF_W, self.full.value - RING_UP, RING, WHITE);
    }
}
/// What a touch meets.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hit {
    Ring,
    Within,
    Beside,
}
/// The hill's own form: 1 in its middle, 0 from its ends on, flat at both.
pub fn bow(u: f32) -> f32 {
    let u = u.abs().min(1.0);
    1.0 - u * u * (3.0 - 2.0 * u)
}
/// A circle for what comes, with a dot in it where she is, and the check it becomes, which draws itself as the circle goes. (As in the talk: apps/open/agent/src/pages/steps.rs.)
fn mark(cv: &mut Canvas, x: f32, y: f32, done: f32, here: bool) {
    let (cx, cy, s) = (x + MARK / 2.0, y + MARK / 2.0, SCALE);
    let circle = 1.0 - (done * 2.0).min(1.0);
    if circle > 0.0 {
        cv.ring(cx * s, cy * s, 7.2 * s, THICK * s, violet::mix(BLACK, dark::HINT, circle));
        if here {
            cv.circle(cx * s, cy * s, 2.6 * s, violet::mix(BLACK, WHITE, circle));
        }
    }
    let way = [(4.2f32, 9.6f32), (7.6, 12.8), (14.0, 5.6)];
    let long: [f32; 2] = std::array::from_fn(|i| (way[i + 1].0 - way[i].0).hypot(way[i + 1].1 - way[i].1));
    let mut left = bezier([0.3, 0.0, 0.2, 1.0], done) * (long[0] + long[1]);
    for i in 0..2 {
        let k = (left / long[i]).clamp(0.0, 1.0);
        if k > 0.0 {
            let (a, b) = (way[i], way[i + 1]);
            cv.line((x + a.0) * s, (y + a.1) * s, (x + a.0 + (b.0 - a.0) * k) * s, (y + a.1 + (b.1 - a.1) * k) * s, THICK * s, dark::WORDS);
        }
        left -= long[i];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opened(steps: usize) -> Isle {
        let all: Vec<(String, Step)> = (0..steps).map(|i| (format!("Step {i}"), if i == 0 { Step::Done } else if i == 1 { Step::Now } else { Step::Next })).collect();
        let all: Vec<(&str, Step)> = all.iter().map(|(w, s)| (w.as_str(), *s)).collect();
        let mut isle = Isle::default();
        isle.says(&Say::note("Birdsong", "Violet makes it").share(30, "Building").steps(&all), 44.0);
        isle
    }
    const WORD: Shape = Shape { x: HALF_W, w: 101.0, h: 44.0, r: 22.0, k: 28.0 };

    /// One shape all the way: it begins as the word's own, only gets wider and lower, is at both sides of the glass before half of it, and nothing of it ever jumps. Up is down backwards.
    #[test]
    fn it_is_one_shape_from_the_word_to_the_whole_edge() {
        let mut isle = opened(4);
        assert_eq!(isle.shape(WORD), WORD);
        let way = isle.way();
        let mut was = (WORD, 0.0);
        let mut down = Vec::new();
        for i in 1..=way as i32 {
            isle.follows(0.0, i as f32);
            let (s, hill) = (isle.shape(WORD), isle.hill().0);
            // (the finger has it: its lowest point goes one to one)
            assert!((s.h + hill - 44.0 - i as f32).abs() < 0.01, "{i}: {} and {hill}", s.h);
            assert!(s.w >= was.0.w && s.w - was.0.w < 2.6 && s.h >= was.0.h - 0.01 && hill >= was.1 && hill - was.1 < 0.6, "{i}: from {was:?} to {s:?} {hill}");
            assert!(isle.at() < 0.46 || s.w - s.r >= HALF_W, "{i}: at {} it is {} wide", isle.at(), s.w);
            was = (s, hill);
            down.push(s);
        }
        for i in (1..=way as i32).rev() {
            isle.follows(0.0, i as f32);
            assert_eq!(isle.shape(WORD), down[i as usize - 1]);
        }
    }

    /// Let go it goes on by itself, at the hand's speed, and does not swing; caught on its way it is where it is. At the end it is the word again, and nothing of it moves.
    #[test]
    fn let_go_it_opens_or_closes_and_does_not_swing() {
        for (from, speed, opens) in [(60.0, 900.0, true), (60.0, 0.0, false), (170.0, 0.0, true), (170.0, -1200.0, false), (200.0, 400.0, true)] {
            let mut isle = opened(4);
            isle.follows(0.0, from);
            assert_eq!(isle.lets_go(speed), opens, "{from} {speed}");
            let (mut was, mut frames) = (isle.at(), 0);
            while isle.moving() {
                isle.step(1.0 / 60.0);
                let now = isle.at();
                assert!(if opens { now >= was - 0.02 && now < 1.06 } else { now <= was + 0.09 && now >= 0.0 }, "{from} {speed}: {now} after {was}");
                assert!((now - was).abs() < 0.12, "{from} {speed}: {now} after {was}");
                (was, frames) = (now, frames + 1);
                assert!(frames < 90);
            }
            assert_eq!((isle.at(), isle.is()), if opens { (1.0, true) } else { (0.0, false) });
            assert!(opens || isle.shape(WORD) == WORD);
        }
    }

    /// A step that is done gets its check while one looks, and one more step makes all of it longer, softly.
    #[test]
    fn a_step_is_ticked_off_where_it_stands() {
        let mut isle = opened(2);
        isle.goes(true, 0.0, true);
        let full = isle.full.value;
        isle.says(&Say::note("Birdsong", "").share(60, "Building").steps(&[("Step 0", Step::Done), ("Step 1", Step::Done), ("Step 2", Step::Now)]), 44.0);
        assert!(isle.steps[0].2.value == 1.0 && isle.steps[1].2.value == 0.0 && isle.full.value == full && isle.moving());
        (0..60).for_each(|_| isle.step(1.0 / 60.0));
        assert!(isle.steps[1].2.value == 1.0 && isle.full.value == full + PITCH && !isle.moving());
        assert_eq!([isle.hit(180.0, isle.full.value - 60.0), isle.hit(80.0, 90.0), isle.hit(80.0, isle.full.value + 20.0)], [Hit::Ring, Hit::Within, Hit::Beside]);
    }
}
