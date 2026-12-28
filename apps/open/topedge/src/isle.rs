//! The island opened (901 of the canvas): what is being built, with its steps under it.
//!
//! (28 December 2026, the owner, of one that ran to all of the glass's edge: "easing and animation not smooth here ... with some edge space left and right it would be superior, and then when a text line is too long to work with ... also agent
//! ring too close to the plan text".) So it is one shape from the word beside the camera to one that stands 8 from the glass at each side and hangs from its upper edge, and one number says where it is on that way, `k`: a finger has it one
//! to one, at any moment, and let go of it goes on by itself on one spring that does not swing. **It gets wider and lower together, all the way**: what came first wide and then low, then got a hill and then its light, was four movements
//! one after the other. Closing is the same way back. At 0 it is the very shape of the word (`shape` gives that back as it is), so nothing jumps at either end.
//!
//! The word and the sign beside it go to the two ends of their row as it gets wider. What else stands in it goes along with its left edge, and gets its light on the way.
use crate::{
    draw::{carry_part, Tones, BLACK, T14, WHITE},
    liquid::{Shape, HALF_W, PACE, SQ},
};
use violet::{
    faceplate::{afar, dark, glint, parts::wrap, ring, spring::{bezier, spring, Motion}, tokens::Spring, Typography, SCALE},
    top::{Say, Step, What},
    Canvas, Rect,
};

/// It stands so far from the glass at each side; its lower corners go round the same middle as the glass's own (39), and so softly it runs into the upper edge.
const HALF: f32 = HALF_W - 8.0;
const CORNER: f32 = 31.0 * SQ;
const RUNS: f32 = 10.0;
/// The hill in the middle of its foot, for her ring: how deep, and how far to each side; never nearer to its corners than this.
const HILL: (f32, f32) = (22.0, 122.0);
const BESIDE_HILL: f32 = 40.0;
/// So much of its width comes softly, the rest in step with its depth.
const SOFTLY: f32 = 0.35;
/// From where to where of the way it gets its hill, and what stands in it gets its light; that comes down with it by so much.
const BOWS: (f32, f32) = (0.2, 1.0);
const LIGHTS: (f32, f32) = (0.25, 0.9);
const DOWN: f32 = 10.0;
/// Where the first step stands; a line of one; what is between two of them.
const FIRST: f32 = 64.0;
const LINE: f32 = 20.0;
const APART: f32 = 16.0;
/// Her ring: its box, so far under the last line, and how far over the lowest point its middle is.
const RING: f32 = 40.0;
const UNDER: f32 = 28.0;
const RING_UP: f32 = 36.0;
/// How far in from the glass a row begins, where its words do and how wide they may be, and where the middle of the sign at the other end is.
pub const IN: f32 = 28.0;
const WORDS: f32 = IN + 32.0;
const ROOM: f32 = 260.0;
pub const SIGN: f32 = HALF_W + HALF - 30.0;
const OPENS: Spring = spring(0.50, 1.0);
const CLOSES: Spring = spring(0.44, 1.0);
/// All of the glass is hers: it is as wide as this then (its corners are beyond the glass), and so deep.
const HERS: Spring = spring(0.52, 1.0);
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
/// As many rows (device pixels) as its picture has at the most: every step there can be on two lines.
pub const ROWS: usize = ((FIRST + MOST as f32 * (2.0 * LINE + APART) - APART + UNDER + RING / 2.0 + RING_UP) * SCALE) as usize;

/// A step: its words, on one line or two, how it stands, and how much of its check is drawn.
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

pub struct Isle {
    k: Motion,
    open: bool,
    held: bool,
    /// How far on its way over all of the glass it is.
    all: Motion,
    /// So far down it reaches when it is open.
    full: Motion,
    steps: Vec<Row>,
    /// Half the width of the word's own black, and how deep that is.
    word: (f32, f32),
}
impl Default for Isle {
    fn default() -> Self {
        Isle { k: Motion::at(0.0), open: false, held: false, all: Motion::at(0.0), full: Motion::at(foot_of(FIRST + LINE)), steps: Vec::new(), word: (100.0, 44.0) }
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
    last + UNDER + RING / 2.0 + RING_UP
}
/// The words of a step: on a second line what the first has no room for, and no more than that.
fn lines_of(f: &Typography, word: &str) -> Vec<String> {
    let all = wrap(f, T14, word, ROOM);
    let rest = all[1..].join(" ");
    [all[0].as_str(), &rest].into_iter().filter(|l| !l.is_empty()).map(|l| f.fit(T14, l, ROOM)).collect()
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
        self.k.moving() || self.all.moving() || self.full.moving() || self.held || self.steps.iter().any(|s| s.done.moving())
    }
    pub fn open(&self) -> bool {
        self.open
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
    /// All that its picture is made of, but for the light and her ring.
    pub fn made_of(&self) -> String {
        format!("{:?} {:.2}", self.steps.iter().map(|s| (&s.word, s.step, (s.done.value * 100.0) as i32)).collect::<Vec<_>>(), self.full.value)
    }
    /// How much of the way to both sides it has gone.
    pub fn wide(&self) -> f32 {
        let k = self.k.value.clamp(0.0, 1.0);
        SOFTLY * smooth((0.0, 1.0), k) + (1.0 - SOFTLY) * k
    }
    /// How far its middle hangs under the straight part of its edge, and so far to each side of that.
    pub fn hill(&self) -> (f32, f32) {
        (HILL.0 * smooth(BOWS, self.k.value) * (1.0 - self.all.value.clamp(0.0, 1.0)), HILL.1.min(mix(self.word.0, HALF, self.wide()) - BESIDE_HILL).max(20.0))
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
        let (k, wide, all) = (self.k.value, self.wide(), self.all.value.max(0.0));
        let (on, foot) = (k.min(1.0), mix(mix(s.h, self.full.value, k), DEEPEST, all));
        Shape { x: mix(s.x, HALF_W, wide), w: mix(mix(s.w, HALF, wide), BEYOND, smooth((0.0, 0.5), all)), h: foot - self.hill().0, r: mix(s.r, CORNER, on), k: mix(s.k, RUNS, on) }
    }
    /// How far what stands in it is from its place: it goes along with the left edge, and comes down a little with the foot.
    pub fn off(&self, s: Shape) -> [f32; 2] {
        let k = self.k.value.clamp(0.0, 1.0);
        [mix(s.x - s.w - (HALF_W - HALF), 0.0, self.wide()), -DOWN * (1.0 - k)]
    }
    /// How deep it is in a column when it is open.
    fn foot(&self, x: f32) -> f32 {
        let (hill, far) = self.hill();
        self.full.value - hill + hill * bow((x - HALF_W) / far)
    }
    /// A touch there is on her ring, in the black, or beside it.
    pub fn hit(&self, x: f32, y: f32) -> Hit {
        let ring = (HALF_W, self.full.value - RING_UP);
        if (x - ring.0).abs() < 60.0 && (y - ring.1).abs() < 30.0 { Hit::Ring } else if y > self.foot(x) + 6.0 || y > 48.0 && (x - HALF_W).abs() > HALF { Hit::Beside } else { Hit::Within }
    }

    /// What else stands in it, all of it in its place: the steps, and her ring in the hill. `t`: the light's clock.
    pub fn draw(&self, cv: &mut Canvas, f: &Typography, t: &Tones, her: &ring::Ring, clock: f64) {
        let rows = (((self.full.value.max(self.full.target)) * SCALE) as i32).min(cv.h as i32);
        cv.fill(Rect::new(0, 0, cv.w as i32, rows), BLACK);
        for (y, row) in self.rows() {
            // (one that comes while it is open gets its light as her ring makes room for it)
            let there = smooth((4.0, UNDER - 2.0), self.ring_top() - y - row.high());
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
        her.draw(cv, HALF_W, self.full.value - RING_UP, RING, WHITE);
    }
    fn ring_top(&self) -> f32 {
        self.full.value - RING_UP - RING / 2.0
    }
    /// From this row of its picture on there is only what hangs in the hill (device pixels).
    pub fn hangs_from(&self) -> i32 {
        ((self.ring_top() - DOWN - 4.0) * SCALE) as i32
    }
    /// The same picture while it is on its way, `off` its place: the steps go along with the edge, her ring stays in the middle. It is carried, between two dots.
    pub fn carried(&self, cv: &mut Canvas, from: &Canvas, [x, y]: [f32; 2]) {
        let rows = (((self.full.value.max(self.full.target)) * SCALE) as i32).min(cv.h as i32);
        cv.fill(Rect::new(0, 0, cv.w as i32, rows), BLACK);
        let part = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::new((x0 * SCALE) as i32, (y0 * SCALE) as i32, (x1 * SCALE) as i32, (y1 * SCALE) as i32).intersect(from.bounds());
        let (top, half) = (self.ring_top() - 1.0, RING / 2.0 + 1.0);
        for (r, x) in [(part(IN - 1.0, FIRST - 1.0, WORDS + ROOM + 2.0, top), x), (part(HALF_W - half, top, HALF_W + half, top + 2.0 * half), 0.0)] {
            carry_part(cv, from, r, [r.x0 as f32 + x * SCALE, r.y0 as f32 + y * SCALE], 256);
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
/// The hill's own form: 1 in its middle, 0 from its ends on, flat at both.
pub fn bow(u: f32) -> f32 {
    let u = u.abs().min(1.0);
    1.0 - u * u * u * (u * (6.0 * u - 15.0) + 10.0)
}
/// The steepest it is.
pub const STEEPEST: f32 = 1.875;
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
mod tests {
    use super::*;

    fn opened(steps: usize) -> Isle {
        let all: Vec<(String, Step)> = (0..steps).map(|i| (format!("Step {i}"), if i == 0 { Step::Done } else if i == 1 { Step::Now } else { Step::Next })).collect();
        let all: Vec<(&str, Step)> = all.iter().map(|(w, s)| (w.as_str(), *s)).collect();
        let mut isle = Isle::default();
        isle.says(&Say::note("Birdsong", "Violet makes it").share(30, "Building").steps(&all), (WORD.w, WORD.h), &Typography::load());
        isle
    }
    const WORD: Shape = Shape { x: HALF_W, w: 101.0, h: 44.0, r: 22.0, k: 28.0 };

    /// One shape all the way: it begins as the word's own and gets wider and lower together, neither before the other, and nothing of it ever jumps. At the end it stands 8 from the glass. Up is down backwards.
    #[test]
    fn it_is_one_shape_from_the_word_to_beside_the_glass() {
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
            assert!(s.w > was.0.w && s.w - was.0.w < 0.5 && s.h > was.0.h && hill >= was.1 && hill - was.1 < 0.3, "{i}: from {was:?} to {s:?} {hill}");
            let (wide, low) = ((s.w - WORD.w) / (HALF - WORD.w), i as f32 / way);
            assert!((wide - low).abs() < 0.04, "{i}: {wide} of its width at {low} of its depth");
            assert!((isle.off(WORD)[0] - (s.x - s.w - 8.0)).abs() < 0.01, "what stands in it goes along with its edge");
            was = (s, hill);
            down.push(s);
        }
        for i in (1..=way as i32).rev() {
            isle.follows(0.0, i as f32);
            assert_eq!(isle.shape(WORD), down[i as usize - 1]);
        }
        isle.goes(true, 0.0, true);
        let s = isle.shape(WORD);
        assert_eq!((s.x - s.w, s.x + s.w, isle.off(WORD)), (8.0, 352.0, [0.0, 0.0]));
    }

    /// A step has one line or two, and what is too long for those ends with an ellipsis; those under it stand so much lower, and her ring is as far under the last line whatever that is.
    #[test]
    fn a_long_step_has_two_lines() {
        let f = Typography::load();
        let long = "Choose one die or two, and keep that for the next time";
        let longer = format!("{long}, whoever throws it and wherever it falls down");
        let mut isle = Isle::default();
        isle.says(&Say::note("Dice", "").share(30, "Building").steps(&[("One", Step::Done), (long, Step::Now), (&longer, Step::Next), ("Last", Step::Next)]), (WORD.w, WORD.h), &f);
        assert_eq!(isle.steps.iter().map(|s| s.lines.len()).collect::<Vec<_>>(), [1, 2, 2, 1]);
        assert_eq!(isle.steps[1].lines.join(" "), long);
        assert!(isle.steps[2].lines[1].ends_with('…') && isle.steps.iter().flat_map(|s| &s.lines).all(|l| f.width(T14, l) <= ROOM), "{:?}", isle.steps[2].lines);
        assert_eq!(isle.rows().map(|r| r.0).collect::<Vec<_>>(), [64.0, 100.0, 156.0, 212.0]);
        assert_eq!((isle.full.value, isle.ring_top() - 232.0), (316.0, UNDER));
        // (one word that never ends; and as much as there can be has room in its picture)
        assert_eq!(lines_of(&f, &"a".repeat(200)).len(), 1);
        let all: Vec<(&str, Step)> = vec![(longer.as_str(), Step::Next); MOST + 2];
        isle.says(&Say::note("Dice", "").share(30, "Building").steps(&all), (WORD.w, WORD.h), &f);
        assert!(isle.steps.len() == MOST && isle.full.value * SCALE <= ROWS as f32);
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
        isle.says(&Say::note("Birdsong", "").share(60, "Building").steps(&[("Step 0", Step::Done), ("Step 1", Step::Done), ("Step 2", Step::Now)]), (WORD.w, WORD.h), &Typography::load());
        assert!(isle.steps[0].done.value == 1.0 && isle.steps[1].done.value == 0.0 && isle.full.value == full && isle.moving());
        (0..60).for_each(|_| isle.step(1.0 / 60.0));
        assert!(isle.steps[1].done.value == 1.0 && isle.full.value == full + LINE + APART && !isle.moving());
        assert_eq!([isle.hit(180.0, isle.full.value - RING_UP), isle.hit(80.0, 90.0), isle.hit(80.0, isle.full.value - 4.0), isle.hit(3.0, 120.0)], [Hit::Ring, Hit::Within, Hit::Beside, Hit::Beside]);
    }
}
