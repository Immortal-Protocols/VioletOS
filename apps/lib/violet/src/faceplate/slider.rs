//! The slider (25 December, the owner: "I want them first of all to have more physicality to them, but also have the same corner
//! radius and padding like the others have"; companion/mac/taste/os-store/v13/sliders.js, 364).
//!
//! It is the box of what stands beside it: a row of Settings (`ROW`), a card in the liquid (`CARD`), with the same height, corner
//! and margins. What is full is that box itself, coloured from its left end up to the level: no second, smaller box lies in it.
//! The end that moves is upright and has a grip on it. Where much stands close together it is a line between its sign and its figure (`LINE`; 26 December, of the control
//! center: "too big, I preferred 365, a line that gets thick, maybe a bit thicker, and better spacing"; 454 of the canvas): 12 thick, 18 under a finger.
//!
//! **It is one soft body with weight** (27 December: "I want the brightness and sound slider to have some overshoot and physical to the sliders"):
//!
//! - Under a finger the end of what is full is where the finger is, one to one, from where it was taken hold of.
//! - Let go with speed it runs on as a list does, but a little way only, and settles: it passes its place once, by five points at the most. A key, or whoever else sets it,
//!   pushes it there in the same way. Its figure counts along, and is where it goes before the end has come back.
//! - Past either end it stretches: it gets longer there, less and less, and slimmer, and its other end stays where it is. **It is never larger for it**: a line that is 18 thick under a finger is 12 again a third of the way on, as at rest,
//!   and 10 as far as it goes, 13 points longer (`SLIMS`, `LOOSENS`). Let go it springs back in one soft movement, a point past its length, and is not thick once more on the way (`GIVES`). What stands beside a line stays where it is. A box is slimmer by
//!   as much as it is longer. (28 December: "on the overshoot, instead of like on the iPhone it overshoots and gets larger, which doesn't make sense: it needs to extend and get slimmer"; and of a line that was 17 thick and longer: larger
//!   than ever, to the eye.)
//! - A step of the volume, and either end, is felt, once.
//!
//! **A key of the volume is a hand that pulls it on by itself** (`key_down`; the owner, 27 December, of one that was held and went from step to step: "it has no overshoot, it doesn't grow smoothly but in increments, no nice
//! feel to it"; and 28 December, of single presses: "when clicking it, it jumps unsmoothly"). A press sends it on by a step, from where it is at that moment and as fast as it goes, in one soft movement of a quarter of a second (`PRESS`)
//! that passes nothing; the next press takes that up. It gets no thicker for it: each press had pushed two thirds of the step into one picture, and blown the line up by a quarter. Held, it does not stop there: from 0.28 s on its end runs
//! on evenly, first half of the way a second, 0.6 s later all of it, as the loudness does (services/audio/keys.rs has the same law; apps/open/topedge/src/tests.rs holds the two together). Let go of after that it passes where it stops by the
//! speed it has, 4 points at the most, and comes back to it once. At either end a press stretches it by a third of what a finger can (`KEY_GIVES`).
//! **As long as a key is held the line is drawn along** (`KEY_DRAWS`; 28 December: "good, but when you keep the button pressed the slider should get slightly slimmer and overshoot more, like on the iPhone"): 4 points longer the way it goes, and
//! 11 thick; at an end 9 to 10 longer, and 9.5; let go it springs back.
//!
//! (For two days it had firm ends and held on to each step: "the physical wiggle at the end I don't really like", of a box that bent under the finger and swung for long. This does neither: no one spot of it
//! bends, and it swings once.) `Slider` is that movement, without a screen; `draw` how it looks.
//!
//! **Firm** (28 December: whoever has "Firm sliders" from the OS Store, `fp.sliders` = `firm`; the owner on 25 December: "no wiggle at the end"). The same line, held and pulled the same way, with nothing past its place:
//! an end stops it, what is let go of or pushed goes to its place and stands, and a key that is held stops where it stops. Asked where a movement begins (`takes_the_look`), so one that is under way ends as it began.
//!
//! Lengths are points (360 x 800), times seconds.
use super::{
    carried::Mask,
    spring::{project, rubberband, spring, Motion},
    studio,
    tokens::{gesture::RUBBER_BAND, Spring},
    Style, Typography, SCALE,
};
use crate::{corner, mix, Canvas, Color, Rect};
use std::cell::RefCell;

/// The box of what stands beside it: how high, its corner (as round as it looks), where the middle of its icon or the beginning
/// of its name is, and how far its number ends before the right side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Kind {
    pub h: f32,
    pub corner: f32,
    pub at: f32,
    pub end: f32,
    /// The full part at 0: its left end, with the grip on it. (0: it has no grip.)
    least: f32,
    /// Held, it is this much larger to each side, and above and below.
    grows: [f32; 2],
    /// Pulled past an end it gets longer there by less than this.
    gives: f32,
}
impl Kind {
    /// How much thicker it is under a finger.
    pub const fn thicker(&self) -> f32 {
        2.0 * self.grows[1]
    }
}
/// A row of a page. (It stands 8 from the glass.)
pub const ROW: Kind = Kind { h: 60.0, corner: studio::ROW_RADIUS, at: 20.0, end: 20.0, least: LEAST, grows: [GROWS; 2], gives: 4.0 };
/// The same as high as a row of one line in Studio (`studio::LINE_H`), its words as far in as that row's: a page of Settings.
pub const LINE_ROW: Kind = Kind { h: studio::LINE_H, at: studio::IN, end: studio::IN, ..ROW };
/// A card in the phone's top edge.
pub const CARD: Kind = Kind { h: 66.0, corner: 27.0, at: 33.0, end: 20.0, least: LEAST, grows: [GROWS; 2], gives: 6.0 };
/// A line, 18 thick under a finger. What belongs to it stands beside it: whoever draws it puts it there (`beside`).
pub const LINE: Kind = Kind { h: 12.0, corner: 6.0, at: 0.0, end: 0.0, least: 0.0, grows: [0.0, 3.0], gives: 14.0 };
/// The same in the control center, for a thumb: by two fifths thicker, at rest and under a finger (28 December, the owner: "the display brightness and sound slider can be slightly thicker so they are easier to touch").
pub const THICK: Kind = Kind { h: 17.0, corner: 8.5, grows: [0.0, 4.25], ..LINE };
/// What switches the phone off when it is pulled to its end (apps/open/topedge/src/power.rs): a round thing that lies in a bed as high as it is.
pub const OFF: Kind = Kind { h: 72.0, corner: 36.0, at: 36.0, end: 36.0, least: 72.0, grows: [0.0; 2], gives: 12.0 };

/// The volume's own steps.
pub const STEPS: u32 = 15;

const LEAST: f32 = 20.0;
/// (4 stand between two of them)
pub const GROWS: f32 = 1.0;
/// Taken hold of, and let go.
const HELD: Spring = spring(0.30, 0.80);
/// Stretched, a line is slimmer by this share at the most, most of it within so many points; and by so many what a finger has made it thicker is gone.
const SLIMS: (f32, f32) = (0.217, 9.0);
const LOOSENS: f32 = 5.8;
/// How its end goes by itself; and by how much it passes its place at the most. A long way swings less, a fast hand is quicker, down to this response.
const SETTLES: (f32, f32) = (0.34, 0.72);
const PASSES: f32 = 5.0;
const QUICKEST: f32 = 0.10;
/// One that nobody pulls only fills, and passes nothing.
const FILLS: (f32, f32) = (0.34, 1.0);
/// Let go while moving it runs on as a list does that slows down so fast, and no farther than this share of its way.
const SLOWS: f32 = 0.99;
const RUNS_ON: f32 = 0.12;
/// Whoever sets it pushes it: as fast as this at the most (points a second), and for a short way so much for each point of it.
const PUSHED: (f32, f32) = (400.0, 27.0);
/// What was stretched springs back: past its rest by a twelfth of what it was, a point or less, and softly to it, once. (28 December, the owner: "overshoot more, like on the iPhone, smooth spring back".)
const GIVES: Spring = spring(0.46, 0.50);
/// A key's press: one soft movement, nine tenths of it in a fifth of a second. At an end it pulls so far beyond that; and a key can stretch the line by this share of what a finger can, at the most.
const PRESS: Spring = spring(0.32, 1.0);
const PRESS_KNOCKS: f32 = 26.0;
const KEY_GIVES: f32 = 0.42;
/// Held it draws the line along: longer the way it goes, by this share more of what a finger can, and slimmer than the length alone makes it, by so much for each point of it, squared: 11 thick on its way, and 9.5 at an end.
const KEY_DRAWS: f32 = 0.27;
const DRAWS: Spring = spring(0.40, 1.0);
const DRAWN_SLIMS: f32 = 0.0009;
/// Held for so long (s) it runs: so much of the way a second at first, and twice as much once it has run for so long. Before that it leans on it already: by so much of a step, or so many points, in the end.
const HOLDS: f32 = 0.28;
const RUNS: f32 = 0.5;
const FASTER: f32 = 0.6;
const LEANS: (f32, f32) = (0.5, 5.0);
/// Let go of after that it passes its place by so much at the least, if it can, and at the most, and is damped for that between these two.
const LETS_GO: (f32, f32) = (0.50, 0.55);
const DAMPED: (f32, f32) = (0.42, 0.78);
const LET_GO_PASSES: (f32, f32) = (1.5, 4.0);
/// The line on its end: 3 wide, 10 before it; how high at rest and held.
const GRIP: (f32, f32) = (20.0, 28.0);
const GRIP_IN: f32 = 10.0;
/// It makes room for a word: nearer than this to a letter it is not there, from here on all of it is.
const GRIP_FREE: (f32, f32) = (3.0, 7.0);
const END_ROUND: f32 = 6.0;
/// The motor turns a weight and has to run down before the next click is one of its own.
const CLICK_EVERY: f32 = 0.085;
/// An end is felt again once the finger was this far from it.
const LEFT_IT: f32 = 6.0;

/// Its two ends, and which way is out of each.
const OUT: [f32; 2] = [-1.0, 1.0];

#[derive(Clone)]
struct Finger {
    /// Where the end was when it came down, and where that was on its way to.
    from: f32,
    was: f32,
    x0: f32,
    /// Where the finger wants it, past its ends too.
    all: f32,
}

/// A key that is down.
#[derive(Clone)]
struct Key {
    /// Which way it pulls (1 to the right), and for how long it has been down.
    out: f32,
    t: f32,
    /// Where its press sent the end (beyond where that can go, if it was there already), and how far that is from there, and from what it has run since, at this moment: it sets off from where it was, at the speed it had.
    to: f32,
    off: Motion,
}
impl Key {
    /// Where it pulls the end to `ran` after that, going at `speed`; and how fast that is.
    fn pulls(&self, (ran, speed): (f32, f32)) -> (f32, f32) {
        (self.to + self.out * ran + self.off.value, self.out * speed + self.off.velocity)
    }
}
/// Pulled `past` its end by a key it gives so much, and by what share of the key's speed: as fast as that at first, then less and less, never `most`.
fn gives_to_a_key(past: f32, most: f32) -> (f32, f32) {
    let k = most / (most + past);
    (past * k, k * k)
}

/// One slider: where its end is, and how the box moves with it. x is counted from the box's left side.
#[derive(Clone)]
pub struct Slider {
    pub kind: Kind,
    pub w: f32,
    steps: u32,
    least: f32,
    held: Motion,
    /// A finger is on it: its figure is lit by as much.
    lit: Motion,
    /// Where what is full ends. By itself it passes its place, and at one of the line's ends that is the line that gives (`out`).
    end: Motion,
    /// On which spring it goes there (its response, its damping), and that it has been there: what comes then is only its weight.
    by: (f32, f32),
    /// It sets off softly (nobody's hand pushes it).
    soft: bool,
    came: bool,
    /// How much longer it is at its left and at its right, of a pull or a key there.
    gives: [Motion; 2],
    /// How much a key that is held draws it along, 0 to 1, to its left and to its right.
    drawn: [Motion; 2],
    n: i32,
    finger: Option<Finger>,
    key: Option<Key>,
    quiet: f32,
    /// The end it is at was felt; and a hand threw it, so that it is felt where it arrives.
    felt: bool,
    thrown: bool,
    /// It only says how full something is.
    bar: bool,
    /// It moved in the last step.
    moved: bool,
    /// It passes nothing and gives nothing.
    firm: bool,
}

/// Whether the sliders of this phone are firm.
#[cfg(not(test))]
fn firm() -> bool {
    super::look().is("sliders", "firm")
}
#[cfg(test)]
use tests::firm;

/// By how much a spring passes its place, first and most, that sets off `way` before it at `speed` towards it.
fn passes(way: f32, speed: f32, (response, damping): (f32, f32)) -> f32 {
    let w = std::f32::consts::TAU / response;
    let (a, b) = (w * damping, w * (1.0 - damping * damping).max(1e-6).sqrt());
    let (x, y) = (-way, (speed - a * way) / b);
    // (where it turns round for the first time beyond its place)
    let turns = speed.atan2(a * y + b * x);
    let t = if speed == 0.0 { std::f32::consts::PI } else { turns.rem_euclid(std::f32::consts::TAU) } / b;
    (-a * t).exp() * (x * (b * t).cos() + y * (b * t).sin())
}
/// The spring for a way so long and a hand so fast (towards it; else less than nothing), and the speed it sets off with: it passes its place by `most` at the most.
fn settles(way: f32, speed: f32, most: f32) -> ((f32, f32), f32) {
    settles_on(SETTLES, way, speed, most)
}
fn settles_on(spring: (f32, f32), way: f32, speed: f32, most: f32) -> ((f32, f32), f32) {
    let (mut s, mut v) = (spring, speed);
    while passes(way, 0.0, s) > most && s.1 < 0.95 {
        s.1 += 0.01;
    }
    while passes(way, v, s) > most && s.0 > QUICKEST {
        s.0 *= 0.96;
    }
    while passes(way, v, s) > most && v > 1.0 {
        v *= 0.96;
    }
    (s, v)
}
/// As fast as that towards a place `way` off, or as fast as it can be and still stand there without passing it (`FILLS`).
fn stops_at(way: f32, speed: f32) -> f32 {
    speed.min(way.max(0.0) * std::f32::consts::TAU / FILLS.0)
}
/// How far one runs on that is let go of at `speed`.
fn runs_on(speed: f32, way: f32) -> f32 {
    let most = RUNS_ON * way;
    speed.signum() * most * (1.0 - (-project(speed.abs(), SLOWS) / most).exp())
}

impl Slider {
    /// `steps`: 0 for one that has none.
    pub fn new(kind: Kind, w: f32, steps: u32, level: f32) -> Self {
        let still = Motion::at(0.0);
        let mut s = Slider { kind, w, steps, least: kind.least, held: still, lit: still, end: still, by: SETTLES, soft: false, came: true, gives: [still; 2], drawn: [still; 2], n: -1, finger: None, key: None, quiet: 0.0, felt: false, thrown: false, bar: false, moved: false, firm: false };
        s.put(level);
        s
    }
    /// Nothing to pull: how full something is (the storage), as the same box, without a grip.
    pub fn bar(kind: Kind, w: f32, share: f32) -> Self {
        let mut s = Slider::new(kind, w, 0, 0.0);
        (s.least, s.bar) = (0.0, true);
        s.put(share);
        s
    }

    fn way(&self) -> f32 {
        self.w - self.least
    }
    fn takes_the_look(&mut self) {
        self.firm = firm();
    }
    /// It gets longer than it is by less than this.
    fn most(&self) -> f32 {
        if self.firm { 0.0 } else { self.kind.gives }
    }
    fn gap(&self) -> f32 {
        self.way() / self.steps.max(1) as f32
    }
    fn at_rest(&self, x: f32) -> f32 {
        let x = x.clamp(0.0, self.way());
        // (a last step that is a hair short of the end would not be at it)
        if self.steps == 0 { x } else { self.way().min((x / self.gap()).round() * self.gap() * (1.0 + 1e-6)) }
    }
    fn step_of(&self, level: f32) -> i32 {
        if self.steps > 0 { (level * self.steps as f32).round() as i32 } else { -1 }
    }
    fn at_an_end(&self, x: f32) -> bool {
        x <= 0.0 || x >= self.way()
    }
    /// It is at `x` under a finger, or goes there: which step that is, and what is felt of it.
    fn note(&mut self, x: f32) -> Option<&'static str> {
        let n = self.step_of(x / self.way());
        let other = std::mem::replace(&mut self.n, n) != n;
        if self.at_an_end(x) {
            return (!std::mem::replace(&mut self.felt, true)).then(|| {
                self.quiet = CLICK_EVERY;
                "tick"
            });
        }
        self.felt &= x < LEFT_IT || x > self.way() - LEFT_IT;
        // (the last step is felt at the end; and they come as close together as the motor can say them)
        if !other || n == 0 || n == self.steps as i32 || self.quiet > 0.0 {
            return None;
        }
        self.quiet = CLICK_EVERY;
        Some("tick")
    }

    /// What it is set to, 0 to 1.
    pub fn level(&self) -> f32 {
        if self.steps > 0 { self.n as f32 / self.steps as f32 } else { (self.end.target / self.way()).clamp(0.0, 1.0) }
    }
    /// What its figure says at this moment, 0 to 1: it counts along with its end, and does not go back with it once that has passed its place.
    pub fn shown(&self) -> f32 {
        let (at, to) = (self.end.value, self.end.target);
        let at = match &self.key {
            // (the end is a little ahead of what the key has run, and of what it is set to, now and then: its figure is not, or it would have to go back as that is let go of)
            Some(k) => {
                let ran = k.to + k.out * self.runs(k.t).0;
                if k.out > 0.0 { at.min(ran).min(to) } else { at.max(ran).max(to) }
            }
            None if self.came => to,
            None => at,
        };
        (at / self.way()).clamp(0.0, 1.0)
    }
    /// Where its end is at this moment (points from its left; for whoever looks how it moves).
    pub fn reaches(&self) -> f32 {
        self.end.value
    }
    /// It stands in a wider or narrower place now: as full as it was.
    pub fn wide(&mut self, w: f32) {
        self.stands(self.kind, w);
    }
    /// The same, and it looks another way there.
    pub fn stands(&mut self, kind: Kind, w: f32) {
        if (w - self.w).abs() > 0.01 || kind != self.kind {
            let k = (w - kind.least) / self.way();
            (self.kind, self.least, self.w) = (kind, kind.least, w);
            for v in [&mut self.end.value, &mut self.end.target, &mut self.end.velocity] {
                *v *= k;
            }
            if let Some(Key { to, off, .. }) = &mut self.key {
                (*to, off.value, off.velocity) = (*to * k, off.value * k, off.velocity * k);
            }
        }
    }
    /// It is so, at once.
    pub fn put(&mut self, level: f32) {
        self.end.set(level.clamp(0.0, 1.0) * self.way());
        self.came = true;
        self.key = None;
        self.gives.iter_mut().chain(&mut self.drawn).for_each(|g| g.set(0.0));
        self.n = self.step_of(level);
    }
    /// Something else set it: it is pushed there. (Not while a finger is on it, or one of its keys.)
    pub fn set(&mut self, level: f32) {
        let x = level.clamp(0.0, 1.0) * self.way();
        if self.finger.is_none() && self.key.is_none() && (x - self.end.target).abs() > 0.5 {
            self.n = self.step_of(level);
            self.pushed(x);
        }
    }
    pub fn held(&self) -> bool {
        self.finger.is_some()
    }

    // ------------------------------------------------------------ a key of its own (the volume's)

    /// How far a key that has been down for `t` seconds has pulled it on, and how fast it does (points). While nobody knows yet whether it is held it only leans on it, and begins to run at the speed it has then.
    fn runs(&self, t: f32) -> (f32, f32) {
        let (way, lean) = (self.way(), (LEANS.0 * self.gap()).min(LEANS.1));
        if t < HOLDS {
            let (u, n) = (t / HOLDS, RUNS * way * HOLDS / lean);
            return (lean * u.powf(n), n * lean / HOLDS * u.powf(n - 1.0));
        }
        let t = t - HOLDS;
        let f = t.min(FASTER);
        (lean + way * RUNS * (f + f * f / (2.0 * FASTER) + 2.0 * (t - f)), way * RUNS * (1.0 + f / FASTER))
    }
    /// It is where the key pulls it: up to an end, and from there the line gives.
    fn is_pulled(&mut self, (all, speed): (f32, f32)) {
        let (way, most, to) = (self.way(), self.most() * KEY_GIVES, self.end.target);
        let at = all.clamp(0.0, way);
        self.end.set(at);
        (self.end.target, self.end.velocity) = (to, if at == all { speed } else { 0.0 });
        for ((g, past), out) in self.gives.iter_mut().zip([-all, all - way]).zip(OUT) {
            if past > 0.0 {
                let (much, k) = gives_to_a_key(past, most);
                // (what a finger has stretched further is on its way back, and is taken up where the key holds it)
                if !g.moving() || g.value <= much {
                    g.set(much);
                    g.velocity = speed * out * k;
                }
            }
        }
    }
    /// A key goes down, `out` 1 for more and -1 for less: it set it to `level`, and has been down for `since` seconds. Until `key_up` it pulls. (Not while a finger is on it.)
    pub fn key_down(&mut self, out: f32, level: f32, since: f32) {
        if self.finger.is_some() {
            return;
        }
        self.takes_the_look();
        self.end_is_within();
        let (way, i) = (self.way(), usize::from(out > 0.0));
        let to = self.at_rest(level.clamp(0.0, 1.0) * way);
        // (it cannot go on: it pulls all the same. What gives there still is where it sets off from)
        let (end, most) = (if out > 0.0 { way } else { 0.0 }, self.most() * KEY_GIVES);
        let stuck = to == end && (self.end.target - to).abs() < 0.5;
        // (its movement goes on in this one: where it is, how fast that goes and how hard it is pushed)
        let mut off = self.end;
        let mut from = self.end.value;
        if stuck {
            let g = self.gives[i];
            off = Motion::at(0.0);
            if g.value > 0.0 && most > 0.0 {
                let k = 1.0 - (g.value / most).min(0.9);
                (from, off.velocity) = (end + out * g.value / k, out * (g.velocity / (k * k)).clamp(-PUSHED.0, PUSHED.0));
            }
        }
        let place = if stuck && most > 0.0 { end + out * PRESS_KNOCKS } else { to };
        if self.firm {
            off.velocity = stops_at((place - from) * out, off.velocity * out) * out;
        }
        let (ran, runs) = self.runs(since);
        (off.value, off.target) = (from - place - out * ran, 0.0);
        if since >= HOLDS {
            off.velocity -= out * runs;
        }
        let key = Key { out, t: since, to: place, off };
        self.is_pulled(key.pulls((ran, runs)));
        (self.end.target, self.n, self.key) = (to, self.step_of(level), Some(key));
        (self.thrown, self.felt) = (false, self.at_an_end(to));
    }
    /// The key that is down has set it to `level` by now, `since` seconds after it was pressed. (Less than it was down already: it was let go of and pressed again, and nobody heard of the one between.)
    pub fn key_runs(&mut self, level: f32, since: f32) {
        if let Some(k) = self.key.as_ref().filter(|k| since + 0.05 < k.t) {
            let out = k.out;
            self.leaves_the_key();
            return self.key_down(out, level, since);
        }
        (self.end.target, self.n) = (self.at_rest(level.clamp(0.0, 1.0) * self.way()), self.step_of(level));
        let Some(mut k) = self.key.take() else { return };
        // (pictures were left out: it catches up, and does not jump)
        if (since - k.t).abs() > 0.05 {
            let (was, is) = (self.runs(k.t), self.runs(since));
            k.off.value += k.out * (was.0 - is.0);
            k.off.velocity += k.out * (was.1 - is.1);
            k.t = since;
        }
        self.key = Some(k);
    }
    /// It is let go of, and `level` is what it is set to: it passes that by the speed it has, and comes back to it, once; what gave at an end swings back.
    pub fn key_up(&mut self, level: f32) {
        let Some(k) = self.leaves_the_key() else { return };
        let to = self.at_rest(level.clamp(0.0, 1.0) * self.way());
        self.n = self.step_of(level);
        if k.t < HOLDS && to == k.to {
            // (a press: its one movement goes on to its end)
            let mut goes = k.off;
            goes.value = self.end.value;
            // (one that has leaned on it already, a little longer, is as fast as that; a firm one only comes back)
            let past = (to - goes.value) * k.out <= 0.0;
            goes.to(to, if self.firm && past { 0.0 } else if !self.firm && k.t > 0.5 * HOLDS { self.end.velocity } else { goes.velocity });
            (self.end, self.by, self.soft, self.came, self.thrown) = (goes, (PRESS.response, PRESS.damping_ratio), true, past, self.at_an_end(to) && !past);
            if goes.value == to && goes.velocity == 0.0 {
                (self.came, self.thrown) = (true, false);
                self.end.set(to);
            }
            return;
        }
        let (gap, speed) = ((to - self.end.value) * k.out, (self.end.velocity * k.out).max(0.0));
        if self.firm {
            // (from where it was let go of to the step it is set to; past that it only goes back)
            self.goes(to, if gap > 0.0 { speed * k.out } else { 0.0 });
            (self.came, self.thrown) = (gap <= 0.0, self.at_an_end(to) && gap != 0.0);
            return;
        }
        if gap == 0.0 && speed == 0.0 {
            self.came = true;
            return self.end.set(to);
        }
        let (mut spring, least, most) = if k.t < HOLDS { ((PRESS.response, PRESS.damping_ratio), 0.0, 0.5) } else { (LETS_GO, LET_GO_PASSES.0, LET_GO_PASSES.1) };
        let most = if self.at_an_end(to) { most.min(self.kind.gives) } else { most };
        while passes(gap, speed, spring) < least && spring.1 > DAMPED.0 {
            spring.1 -= 0.01;
        }
        // (fast, it swings less before it is any quicker)
        while passes(gap, speed, spring) > most && spring.1 < DAMPED.1 {
            spring.1 += 0.01;
        }
        let (by, speed) = settles_on(spring, gap, speed, most);
        // (one that comes to an end only now is felt there)
        (self.by, self.soft, self.came, self.thrown) = (by, false, gap <= 0.0, self.at_an_end(to));
        self.end.to(to, speed * k.out);
    }
    /// No key has it any more, and what gave to that goes back by itself.
    fn leaves_the_key(&mut self) -> Option<Key> {
        let key = self.key.take()?;
        for g in self.gives.iter_mut().filter(|g| g.value > 0.0 && !g.moving()) {
            g.lets_go(0.0, g.velocity);
        }
        self.drawn.iter_mut().filter(|d| d.target != 0.0).for_each(|d| d.aim(0.0));
        Some(key)
    }
    /// One of its keys is down.
    pub fn key_is_down(&self) -> bool {
        self.key.is_some()
    }
    /// By how much it is longer at its left and at its right than it is (points), of a pull or a key: what holds it goes along. (Springing back it is shorter for a moment, by a point or less.)
    pub fn stretch(&self) -> [f32; 2] {
        self.out()
    }
    fn is_a_line(&self) -> bool {
        2.0 * self.kind.corner >= self.kind.h
    }
    /// How slim it is for how long it is stretched, of what it is at rest: what holds a line goes along in this.
    pub fn slim(&self) -> f32 {
        let (long, drawn) = (self.stretch().iter().sum::<f32>(), self.drawn.iter().map(|d| d.value).sum::<f32>());
        (1.0 - SLIMS.0 * (1.0 - (-long / SLIMS.1).exp())) * (1.0 - DRAWN_SLIMS * long * long * drawn.max(0.0))
    }
    /// How thick a line is at this moment (points).
    pub fn thickness(&self) -> f32 {
        self.kind.h * self.slim() + self.kind.thicker() * self.held.value
    }
    /// Pulled past an end it is no thicker than this lets it be, of what a finger makes it.
    fn loosens(&mut self) {
        if self.finger.is_some() && self.is_a_line() {
            let t = (self.gives.iter().map(|g| g.value.max(0.0)).sum::<f32>() / LOOSENS).min(1.0);
            let most = 1.0 - t * t * (3.0 - 2.0 * t);
            if self.held.value > most {
                self.held.set(most);
            }
            if self.held.target != most {
                self.held.aim(most);
            }
        }
    }
    /// How far it has come up under a finger, 0 to 1.
    pub fn thick(&self) -> f32 {
        self.held.value.clamp(0.0, 1.0)
    }
    /// How much a finger is on it, 0 to 1, however slim that has pulled it.
    pub fn lit(&self) -> f32 {
        self.lit.value.clamp(0.0, 1.0)
    }

    // ------------------------------------------------------------ a finger. What each answers is felt ("tick")

    pub fn down(&mut self, x: f32) {
        self.takes_the_look();
        self.leaves_the_key();
        let was = self.end.target;
        // (caught on its way it is where it is)
        self.end_is_within();
        let from = self.end.value;
        self.end.set(from);
        self.came = true;
        self.felt = self.at_an_end(from);
        self.finger = Some(Finger { from, was, x0: x, all: from });
        self.held.aim(1.0);
        self.lit.aim(1.0);
    }
    /// (once it is known that it pulls the slider and nothing else: from here on, without a jump by what it took to know)
    pub fn begins(&mut self, x: f32) {
        if let Some(f) = &mut self.finger {
            f.x0 = x;
        }
    }
    pub fn pull(&mut self, x: f32) -> Option<&'static str> {
        let (way, most) = (self.way(), self.most());
        let f = self.finger.as_mut()?;
        f.all = f.from + x - f.x0;
        let (all, at) = (f.all, f.all.clamp(0.0, way));
        self.end.set(at);
        for (g, past) in self.gives.iter_mut().zip([-all, all - way]) {
            // (what still swings there of before goes on to swing)
            if past > 0.0 || !g.moving() {
                g.set(if most > 0.0 { rubberband(past.max(0.0), most) } else { 0.0 });
            }
        }
        self.loosens();
        self.note(at)
    }
    /// Lifted, `speed` points a second.
    pub fn up(&mut self, speed: f32) -> Option<&'static str> {
        let f = self.finger.take()?;
        let (way, most) = (self.way(), self.most());
        self.held.aim(0.0);
        for ((g, past), out) in self.gives.iter_mut().zip([-f.all, f.all - way]).zip(OUT) {
            if past > 0.0 && most > 0.0 {
                // (the hand's speed, by as much less as it gives less there)
                let k = most / (most + RUBBER_BAND * past);
                g.lets_go(0.0, speed * out * RUBBER_BAND * k * k);
            }
        }
        let to = self.at_rest(f.all + runs_on(speed, way));
        self.goes(to, if (0.0..=way).contains(&f.all) { speed } else { 0.0 });
        self.thrown = self.at_an_end(to) && self.end.value != to;
        if self.thrown {
            self.n = self.step_of(to / way);
            return None;
        }
        self.note(to)
    }
    /// Let go without having set anything (the list moved instead).
    pub fn leave(&mut self) {
        if let Some(f) = self.finger.take() {
            self.goes(self.at_rest(f.was), 0.0);
            self.held.aim(0.0);
        }
    }
    /// A touch without a pull: its end goes there.
    pub fn tap(&mut self, x: f32) -> Option<&'static str> {
        self.finger = None;
        self.held.aim(0.0);
        let to = self.at_rest(x - (self.least - GRIP_IN).max(0.0));
        self.pushed(to);
        self.note(to)
    }

    /// It goes to `to` by itself, `speed` fast at first (points a second, to the right).
    fn goes(&mut self, to: f32, speed: f32) {
        self.end_is_within();
        let way = to - self.end.value;
        (self.came, self.thrown) = (way == 0.0, false);
        if way == 0.0 && speed == 0.0 {
            return self.end.set(to);
        }
        let on = if way == 0.0 { speed.signum() } else { way.signum() };
        // (at an end it is the line that gives by what it passes that)
        let most = if self.at_an_end(to) { PASSES.min(self.kind.gives) } else { PASSES };
        let (by, speed) = if self.bar { (FILLS, 0.0) } else if self.firm { (FILLS, stops_at(way.abs(), speed * on)) } else { settles(way.abs(), speed * on, most) };
        (self.by, self.soft) = (by, false);
        self.end.to(to, speed * on);
    }
    /// The same, as if a hand gave it a push.
    fn pushed(&mut self, to: f32) {
        self.takes_the_look();
        let way = to - self.end.value;
        let on = way.signum();
        let push = (way.abs() * PUSHED.1).min(PUSHED.0);
        self.goes(to, on * push.max(self.end.velocity * on));
    }
    /// What it has passed an end of the line by is what the line gives there, from now on by itself.
    fn end_is_within(&mut self) {
        let at = self.end.value.clamp(0.0, self.way());
        let past = self.end.value - at;
        if past != 0.0 {
            let (g, out) = (&mut self.gives[usize::from(past > 0.0)], past.signum());
            g.value += past * out;
            g.to(0.0, g.velocity + self.end.velocity * out);
            (self.end.value, self.end.velocity) = (at, 0.0);
        }
    }
    /// How much longer it is at its left and at its right.
    fn out(&self) -> [f32; 2] {
        let (x, along) = (self.end.value, KEY_DRAWS * self.most());
        [self.gives[0].value + (-x).max(0.0) + along * self.drawn[0].value, self.gives[1].value + (x - self.way()).max(0.0) + along * self.drawn[1].value]
    }
    /// How far what stands in a box at its left and at its right goes with its ends: by half of what they give. (What stands beside a line stays.) (Between two pixels, too: words are carried there, `carried::Mask`.)
    pub fn beside(&self) -> [f32; 2] {
        if self.is_a_line() {
            return [0.0; 2];
        }
        let [l, r] = self.out();
        [-0.5 * l, 0.5 * r]
    }

    // ------------------------------------------------------------ time

    pub fn moving(&self) -> bool {
        self.finger.is_some() || self.key.is_some() || self.held.moving() || self.lit.moving() || self.end.moving() || self.gives.iter().chain(&self.drawn).any(Motion::moving)
    }
    /// It is another picture than one frame ago: on its way, or just come to rest.
    pub fn changed(&self) -> bool {
        self.moved || self.moving()
    }
    /// One frame of `dt` seconds, and what is felt in it: a hand threw it at an end, and it is there. `still`: motion is reduced, and it is where it goes.
    pub fn step(&mut self, dt: f32, still: bool) -> Option<&'static str> {
        self.quiet -= dt;
        self.moved = self.moving();
        if still {
            // (a key that is held sets it, step by step)
            for m in [&mut self.held, &mut self.lit, &mut self.end].into_iter().chain(&mut self.gives) {
                m.set(m.target);
            }
            if let Some(k) = &mut self.key {
                (k.to, k.t) = (self.end.target, 0.0);
                k.off.set(0.0);
            }
            self.drawn.iter_mut().for_each(|d| d.set(0.0));
        } else if let Some(mut k) = self.key.take() {
            k.t += dt;
            k.off.step(dt, &PRESS, 0.002);
            let at = self.runs(k.t);
            self.is_pulled(k.pulls(at));
            let there = k.t >= HOLDS && (self.gives.iter().any(|g| g.value > 0.0) || self.firm && self.at_an_end(self.end.value));
            self.key = Some(k);
            if there && !std::mem::replace(&mut self.felt, true) {
                return self.steps_rest(dt).or(Some("tick"));
            }
        }
        self.steps_rest(dt)
    }
    /// Everything of it that goes by itself.
    fn steps_rest(&mut self, dt: f32) -> Option<&'static str> {
        let by = spring(self.by.0, self.by.1);
        let before = self.end.value - self.end.target;
        if self.finger.is_none() && self.lit.target != 0.0 {
            self.lit.aim(0.0);
        }
        for m in [&mut self.held, &mut self.lit].into_iter().filter(|m| m.moving()) {
            m.step_loose(dt, &HELD, 0.003);
        }
        if self.end.moving() {
            if self.soft { self.end.step(dt, &by, 0.004) } else { self.end.step_loose(dt, &by, 0.02) }
        }
        if let Some(k) = self.key.as_ref().filter(|k| k.t >= HOLDS) {
            for (d, out) in self.drawn.iter_mut().zip(OUT) {
                let to = if k.out == out { 1.0 } else { 0.0 };
                if d.target != to {
                    d.aim(to);
                }
            }
        }
        for d in self.drawn.iter_mut().filter(|d| d.moving()) {
            d.step(dt, if d.target > 0.0 { &DRAWS } else { &GIVES }, 0.001);
        }
        for g in self.gives.iter_mut().filter(|g| g.moving()) {
            g.step(dt, &GIVES, 0.004);
        }
        self.came |= before * (self.end.value - self.end.target) <= 0.0;
        // (past an end it is the line that gives, and that comes back: there is nothing on the near side of it)
        let within = (self.end.value - self.end.value.clamp(0.0, self.way())) == 0.0;
        if self.came && self.at_an_end(self.end.target) && within && self.end.moving() {
            let to = self.end.target;
            self.end.set(to);
        }
        if self.thrown && self.at_an_end(self.end.value) {
            self.thrown = false;
            return (!std::mem::replace(&mut self.felt, true)).then_some("tick");
        }
        None
    }

    // ------------------------------------------------------------ how it looks

    /// The box and its end at this moment, its left top at (x, y) while nothing moves.
    fn body(&self, x: f32, y: f32) -> Body {
        let k = self.held.value;
        let [more, tall] = self.kind.grows.map(|g| g * k * SCALE);
        let [l, r] = self.out().map(|v| v * SCALE);
        let d = |v: f32| (v * SCALE).round();
        let (x0, y0, x1, y1) = (d(x), d(y), d(x + self.w), d(y + self.kind.h));
        let own = x1 - x0 + 2.0 * more;
        let wide = own + l + r;
        // (longer it is slimmer)
        let high = if self.is_a_line() { self.thickness() * SCALE } else { (y1 - y0 + 2.0 * tall) * own / wide };
        let (left, mid) = (x0 - more - l, 0.5 * (y0 + y1));
        // (full it is the box itself, with no end to be seen; and with nothing in it, too)
        let full = self.end.value.clamp(0.0, self.way());
        let end = if full >= self.way() - 0.01 { wide + 80.0 } else if self.least + full < 0.01 { -80.0 } else { (more + (self.least + full) * SCALE) * wide / own };
        let line = self.is_a_line();
        Body {
            at: [left, mid - 0.5 * high, left + wide, mid + 0.5 * high],
            corner: if line { 0.5 * high } else { self.kind.corner * SCALE + 0.6 * more },
            line,
            end: left + end,
            grip: (self.least > 0.0).then(|| ((left + end.min(wide)) / SCALE - GRIP_IN, GRIP.0 + (GRIP.1 - GRIP.0) * k)),
        }
    }

    /// Only its line, from side to side of `at` (left, top, right and foot, in device pixels and between them) however long and thick that is: for whoever holds it and says how large it is.
    pub fn draw_in(&self, cv: &mut Canvas, f: &Typography, at: [f32; 4], t: &Tones) {
        let (wide, full) = (at[2] - at[0], self.end.value.clamp(0.0, self.way()) / self.way());
        let end = if full > 0.9999 { wide + 80.0 } else if full < 0.0001 { -80.0 } else { full * wide };
        self.draw_body(cv, f, Body { at, corner: 0.5 * (at[3] - at[1]), line: true, end: at[0] + end, grip: None }, [at[0], at[1]].map(|v| v / SCALE), t, Head::Nothing, "");
    }
    /// Draw it, its box's left top at (x, y): its icon or name at its left, `value` at its right, both in the other ink exactly
    /// where the full part lies under them.
    pub fn draw(&self, cv: &mut Canvas, f: &Typography, x: f32, y: f32, t: &Tones, head: Head, value: &str) {
        self.draw_body(cv, f, self.body(x, y), [x, y], t, head, value);
    }
    #[allow(clippy::too_many_arguments)]
    fn draw_body(&self, cv: &mut Canvas, f: &Typography, b: Body, [x, y]: [f32; 2], t: &Tones, head: Head, value: &str) {
        let clip = cv.clip();
        let area = b.round().intersect(clip).intersect(cv.bounds());
        if area.is_empty() {
            return;
        }
        let mid = y + self.kind.h / 2.0;
        let [l, r] = self.beside();
        let (head_x, value_x) = (x + self.kind.at + l, x + self.w - self.kind.end + r);
        let words = |cv: &mut Canvas, ink: Color, number: Color| {
            match &head {
                Head::Name(name) => beside(cv, (head_x - l - 1.0, mid - 11.0, f.width(text(), name) + 2.0), l, ink, |cv, dx, dy, ink| f.label(cv, text(), name, head_x - l + dx, mid - 10.0 + dy, ink)),
                Head::Icon(icon) => icon(cv, head_x - 10.0, mid - 10.0, ink),
                Head::Nothing => {}
            }
            let wide = figure_width(f, value);
            beside(cv, (value_x - r - wide - 1.0, mid - 11.0, wide + 2.0), r, number, |cv, dx, dy, ink| figure(cv, f, value, value_x - r + dx, mid - 10.0 + dy, ink));
        };
        // between these columns the two parts meet; left of them it is full, right of them empty
        let (lo, hi) = ((b.end - END_ROUND * SCALE).floor() as i32 - 1, b.end.ceil() as i32 + 1);
        let band = Rect::new(lo, area.y0, hi, area.y1).intersect(area);
        ROOM.with(|room| {
            let (under, empty) = &mut *room.borrow_mut();
            take(cv, band, under);
            cv.set_clip(area.intersect(Rect::new(lo, area.y0, i32::MAX, area.y1)));
            b.fill(cv, t.empty);
            words(cv, t.ink, t.soft);
            take(cv, band, empty);
            give(cv, band, under);
            cv.set_clip(area.intersect(Rect::new(i32::MIN, area.y0, hi, area.y1)));
            if !cv.clip().is_empty() {
                b.fill(cv, t.full);
                words(cv, t.on, t.on);
                if let Some((gx, gh)) = b.grip {
                    let name = match &head {
                        Head::Name(name) => (head_x, head_x + f.width(text(), name)),
                        Head::Icon(_) => (head_x - 10.0, head_x + 10.0),
                        Head::Nothing => (x, x),
                    };
                    let number = (value_x - figure_width(f, value), value_x);
                    let away = |(l, r): (f32, f32)| (l - gx - 1.5).max(gx - 1.5 - r);
                    let free = ((away(name).min(away(number)) - GRIP_FREE.0) / (GRIP_FREE.1 - GRIP_FREE.0)).clamp(0.0, 1.0);
                    if free > 0.0 {
                        cv.round_rect_alpha(super::bounds(gx - 1.5, mid - gh / 2.0, 3.0, gh), 1.5 * SCALE, t.grip, free);
                    }
                }
            }
            cv.set_clip(clip);
            if !band.is_empty() {
                for (row, py) in empty.chunks_exact(band.width() as usize).zip(band.y0..) {
                    let ends = b.ends(py);
                    let at = py as usize * cv.w + band.x0 as usize;
                    for ((e, p), px) in row.iter().zip(&mut cv.px[at..at + row.len()]).zip(band.x0..) {
                        let q = ends.iter().map(|x| (x - px as f32).clamp(0.0, 1.0)).sum::<f32>() / ends.len() as f32;
                        *p = mix(*e, *p, q);
                    }
                }
            }
        });
    }
}

/// What stands at its left.
pub enum Head<'a> {
    Nothing,
    Name(&'a str),
    /// Draws 20 by 20 from the left top given, in that ink.
    Icon(&'a dyn Fn(&mut Canvas, f32, f32, Color)),
}

/// Its greys: the empty box, the full one, and what stands on each.
#[derive(Clone, Copy, Debug)]
pub struct Tones {
    pub empty: Color,
    pub full: Color,
    pub ink: Color,
    pub soft: Color,
    pub on: Color,
    pub grip: Color,
}
/// On a page of the phone's own applications.
pub const PAGE: Tones = Tones { empty: studio::TILE, full: studio::KEY, ink: studio::INK, soft: studio::SOFT, on: studio::ON_KEY, grip: 0xFF80_8080 };

fn text() -> Style {
    studio::text_style()
}
/// A line of words that stands at a place (its left, its top, how wide it is) and goes `by` so much aside with what it stands beside: at rest it is drawn there, on its way what is drawn there is carried. `draw` draws it, moved by
/// so much, in an ink.
pub fn beside(cv: &mut Canvas, (x, y, w): (f32, f32, f32), by: f32, ink: Color, draw: impl Fn(&mut Canvas, f32, f32, Color)) {
    if by == 0.0 {
        return draw(cv, 0.0, 0.0, ink);
    }
    Mask::of(super::bounds(x, y, w, 24.0), |own, dx, dy| draw(own, dx as f32 / SCALE, dy as f32 / SCALE, 0xFFFF_FFFF)).lay(cv, [by * SCALE, 0.0], 1.0, ink);
}

fn digit(f: &Typography) -> f32 {
    ('0'..='9').map(|c| f.width(text(), c.encode_utf8(&mut [0; 4]))).fold(0.0, f32::max)
}
fn figure_width(f: &Typography, value: &str) -> f32 {
    if is_a_word(value) {
        return f.width(text(), value);
    }
    let wide = digit(f);
    value.chars().map(|c| if c.is_ascii_digit() { wide } else { f.width(text(), c.encode_utf8(&mut [0; 4])) }).sum()
}
/// A slider with steps can say each by its word ("Medium"): that is set as a word is, not letter by letter.
fn is_a_word(value: &str) -> bool {
    !value.contains(|c: char| c.is_ascii_digit())
}
/// Figures that all take the same room, their right end at `right`: a number that runs does not shake.
fn figure(cv: &mut Canvas, f: &Typography, value: &str, right: f32, top: f32, ink: Color) {
    if is_a_word(value) {
        return f.label_end(cv, text(), value, right, top, ink);
    }
    let wide = digit(f);
    let mut at = right;
    for c in value.chars().rev() {
        let mut one = [0; 4];
        let one = c.encode_utf8(&mut one);
        let w = f.width(text(), one);
        let room = if c.is_ascii_digit() { wide } else { w };
        at -= room;
        f.label(cv, text(), one, at + (room - w) / 2.0, top, ink);
    }
}

thread_local! {
    /// What lies under where the two parts meet, and the empty part there.
    static ROOM: RefCell<(Vec<Color>, Vec<Color>)> = const { RefCell::new((Vec::new(), Vec::new())) };
}
fn take(cv: &Canvas, r: Rect, into: &mut Vec<Color>) {
    into.clear();
    if !r.is_empty() {
        for y in r.y0..r.y1 {
            into.extend_from_slice(&cv.px[y as usize * cv.w + r.x0 as usize..y as usize * cv.w + r.x1 as usize]);
        }
    }
}
fn give(cv: &mut Canvas, r: Rect, from: &[Color]) {
    if !r.is_empty() {
        for (row, y) in from.chunks_exact(r.width() as usize).zip(r.y0..) {
            cv.px[y as usize * cv.w + r.x0 as usize..y as usize * cv.w + r.x1 as usize].copy_from_slice(row);
        }
    }
}

/// The box at one moment, in device pixels.
struct Body {
    /// Its left, its top, its right and its foot. (On its way they lie between the pixels, or it would go from one to the next in steps.)
    at: [f32; 4],
    corner: f32,
    /// Its ends are half circles.
    line: bool,
    end: f32,
    /// The grip's middle and height, in points.
    grip: Option<(f32, f32)>,
}

impl Body {
    /// Every pixel it touches.
    fn round(&self) -> Rect {
        let [l, t, r, b] = self.at;
        Rect::new(l.floor() as i32, t.floor() as i32, r.ceil() as i32, b.ceil() as i32)
    }
    /// Where the full part ends in a row: at four heights of it, for a soft rim where its corners are round.
    fn ends(&self, y: i32) -> [f32; 4] {
        let [_, top, _, foot] = self.at;
        let h = (foot - top).max(1.0);
        let round = (END_ROUND * SCALE).min(0.2 * h);
        HEIGHTS.map(|k| {
            let d = y as f32 + k - top;
            let from_edge = d.min(h - d).clamp(0.0, round);
            let cut = round - (round * round - (round - from_edge) * (round - from_edge)).max(0.0).sqrt();
            self.end - cut
        })
    }

    /// The whole box in one colour, within the clip.
    fn fill(&self, cv: &mut Canvas, c: Color) {
        if self.at.iter().any(|v| v.fract() != 0.0) {
            return self.between(cv, c);
        }
        if self.line { cv.round_rect(self.round(), self.corner, c) } else { cv.soft_rect(self.round(), self.corner, c) }
    }
    /// The same where it does not lie on whole pixels: each row at four heights of what of it is covered.
    fn between(&self, cv: &mut Canvas, c: Color) {
        let ([left, top, right, foot], within) = (self.at, self.round().intersect(cv.clip()).intersect(cv.bounds()));
        let n = if self.line { 2.0 } else { corner::CURVE };
        let round = if self.line { self.corner } else { self.corner * corner::stretch(n) }.min(0.5 * (foot - top)).max(0.01);
        for y in within.y0..within.y1 {
            let (from, to) = ((y as f32).max(top), (y as f32 + 1.0).min(foot));
            let there = (to - from).max(0.0);
            let cuts = HEIGHTS.map(|k| {
                let p = from + there * k;
                let v = 1.0 - (p - top).min(foot - p) / round;
                if v <= 0.0 { 0.0 } else if self.line { round * (1.0 - (1.0 - v * v).max(0.0).sqrt()) } else { round * (1.0 - (1.0 - v.powf(n)).max(0.0).powf(1.0 / n)) }
            });
            let (least, most) = cuts.iter().fold((f32::MAX, 0f32), |(a, b), cut| (a.min(*cut), b.max(*cut)));
            // (from here to there each pixel is covered from side to side)
            let (a, z) = ((left + most).ceil() as i32, (right - most).floor() as i32);
            let edge = |x: i32| there * cuts.iter().map(|cut| ((right - cut).min(x as f32 + 1.0) - (left + cut).max(x as f32)).max(0.0)).sum::<f32>() / cuts.len() as f32;
            for x in ((left + least).floor() as i32).max(within.x0)..a.min(within.x1) {
                cv.blend(x, y, c, edge(x));
            }
            for x in z.max(a).max(within.x0)..((right - least).ceil() as i32).min(within.x1) {
                cv.blend(x, y, c, edge(x));
            }
            let mid = Rect::new(a, y, z, y + 1).intersect(within);
            if there >= 1.0 { cv.fill(mid, c) } else if !mid.is_empty() { cv.blend_span8(y, mid.x0, mid.x1, c, (there * 255.0 + 0.5) as u8) }
        }
    }
}
/// The four heights of a row of pixels it is asked at.
const HEIGHTS: [f32; 4] = [0.125, 0.375, 0.625, 0.875];

// ---------------------------------------------------------------- one of a few

/// How the chosen part goes over: the end ahead is quicker than the one behind it.
const AHEAD: Spring = spring(0.26, 0.86);
const BEHIND: Spring = spring(0.40, 0.88);

/// One of two, three or four (Light | Dark): the box of what stands beside it, and the chosen part of it is filled as a slider is.
/// A touch sends it to another place, and a finger can push it there. (companion/mac/taste/os-store/v11/slider.js › choice11)
pub struct Choice {
    pub kind: Kind,
    pub w: f32,
    n: usize,
    at: usize,
    /// Its left and its right end, counted from the box's left side.
    ends: [Motion; 2],
    /// Where the finger that pushes it came down, and where its left end was then.
    finger: Option<(f32, f32)>,
}

impl Choice {
    pub fn new(kind: Kind, w: f32, n: usize, at: usize) -> Self {
        let mut c = Choice { kind, w, n: n.max(1), at: 0, ends: [Motion::at(0.0); 2], finger: None };
        c.put(at);
        c
    }
    fn cell(&self) -> f32 {
        self.w / self.n as f32
    }
    /// Which one is chosen.
    pub fn at(&self) -> usize {
        self.at
    }
    /// The place under `x`.
    pub fn place(&self, x: f32) -> usize {
        ((x / self.cell()).max(0.0) as usize).min(self.n - 1)
    }
    /// It is so, at once.
    pub fn put(&mut self, at: usize) {
        self.at = at.min(self.n - 1);
        let x = self.cell() * self.at as f32;
        self.ends = [x, x + self.cell()].map(Motion::at);
    }
    /// It goes there. (Not while a finger pushes it.)
    pub fn set(&mut self, at: usize) {
        if self.finger.is_none() {
            self.at = at.min(self.n - 1);
            let x = self.cell() * self.at as f32;
            for (end, to) in self.ends.iter_mut().zip([x, x + self.w / self.n as f32]) {
                if end.target != to {
                    end.aim(to);
                }
            }
        }
    }

    /// A finger begins to push it (once it is clear that it does). False: it is not on the chosen part.
    pub fn grab(&mut self, x: f32) -> bool {
        let on = (self.ends[0].value..self.ends[1].value).contains(&x);
        if on {
            self.finger = Some((x, self.ends[0].value));
        }
        on
    }
    /// It is under the finger; "tick" as it comes to lie on another place.
    pub fn pull(&mut self, x: f32) -> Option<&'static str> {
        let (x0, from) = self.finger?;
        let cell = self.cell();
        let left = (from + x - x0).clamp(0.0, self.w - cell);
        self.ends[0].set(left);
        self.ends[1].set(left + cell);
        let at = (left / cell).round() as usize;
        (std::mem::replace(&mut self.at, at) != at).then_some("tick")
    }
    /// Let go: it goes where it is nearest to; which that is.
    pub fn up(&mut self) -> usize {
        self.finger = None;
        self.set(self.at);
        self.at
    }

    pub fn moving(&self) -> bool {
        self.finger.is_some() || self.ends.iter().any(Motion::moving)
    }
    /// One frame of `dt` seconds. `still`: motion is reduced.
    pub fn step(&mut self, dt: f32, still: bool) {
        if still {
            return self.ends.iter_mut().for_each(|m| m.set(m.target));
        }
        let right = self.ends.iter().map(|m| m.target - m.value).sum::<f32>() > 0.0;
        for (i, m) in self.ends.iter_mut().enumerate() {
            if m.moving() {
                m.step(dt, if (i == 1) == right { &AHEAD } else { &BEHIND }, 0.05);
            }
        }
    }

    /// Draw it, its box's left top at (x, y): a word turns to the other ink exactly where the chosen part lies under it.
    pub fn draw(&self, cv: &mut Canvas, f: &Typography, x: f32, y: f32, t: &Tones, words: &[&str]) {
        let d = |v: f32| (v * SCALE).round() as i32;
        let r = Rect::new(d(x), d(y), d(x + self.w), d(y + self.kind.h));
        let clip = cv.clip();
        let area = r.intersect(clip).intersect(cv.bounds());
        if area.is_empty() {
            return;
        }
        let cell = self.cell();
        let put = |cv: &mut Canvas, fill: Color, ink: Color| {
            cv.soft_rect(r, self.kind.corner * SCALE, fill);
            for (i, word) in words.iter().enumerate() {
                let left = x + cell * i as f32;
                f.label_mid(cv, text(), &f.fit(text(), word, cell - 16.0), left, left + cell, y + self.kind.h / 2.0 - 10.0, ink);
            }
        };
        // (at the box's own end the box is what cuts it)
        let [a, b] = self.ends.map(|m| m.value);
        let left = if a < 0.6 { f32::NEG_INFINITY } else { (x + a) * SCALE };
        let right = if b > self.w - 0.6 { f32::INFINITY } else { (x + b) * SCALE };
        let band = Rect::new((left - 1.0).floor() as i32, area.y0, (right + 1.0).ceil() as i32, area.y1).intersect(area);
        ROOM.with(|room| {
            let (under, empty) = &mut *room.borrow_mut();
            take(cv, band, under);
            cv.set_clip(area);
            put(cv, t.empty, t.soft);
            take(cv, band, empty);
            give(cv, band, under);
            cv.set_clip(band);
            if !band.is_empty() {
                put(cv, t.full, t.on);
                let (top, h) = (r.y0 as f32, r.height() as f32);
                for (row, py) in empty.chunks_exact(band.width() as usize).zip(band.y0..) {
                    // where it begins and ends in this row, at four heights of it: a soft rim where its corners are round
                    let sides = HEIGHTS.map(|k| {
                        let (at, round) = (py as f32 + k - top, END_ROUND * SCALE);
                        let from_edge = at.min(h - at).clamp(0.0, round);
                        let cut = round - (round * round - (round - from_edge) * (round - from_edge)).max(0.0).sqrt();
                        (left + cut, right - cut)
                    });
                    let at = py as usize * cv.w + band.x0 as usize;
                    for ((e, p), px) in row.iter().zip(&mut cv.px[at..at + row.len()]).zip(band.x0..) {
                        let px = px as f32;
                        let q = sides.iter().map(|(l, r)| ((r - px).clamp(0.0, 1.0) - (l - px).clamp(0.0, 1.0)).max(0.0)).sum::<f32>() / 4.0;
                        *p = mix(*e, *p, q);
                    }
                }
            }
            cv.set_clip(clip);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;
    // (what the look says is one for all tests: here each has its own)
    thread_local!(static FIRM: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    pub(super) fn firm() -> bool {
        FIRM.get()
    }
    /// "Firm sliders" out of the OS Store: under the finger they are as ever, and nothing of them passes its place: not pulled past an end, not thrown, not set, not by a key that is pressed or held.
    /// Put on while one stands there it holds from the next touch on, and so does taking it off.
    #[test]
    fn a_firm_one_passes_nothing_and_gives_nothing() {
        FIRM.set(true);
        for (kind, steps) in [(LINE, 0), (LINE, STEPS), (ROW, 0), (CARD, STEPS)] {
            // past an end
            for (i, level) in [(0usize, 0.0f32), (1, 1.0)] {
                let mut s = Slider::new(kind, 226.0, steps, level);
                s.down(100.0);
                for _ in 0..60 { s.step(DT, false); }
                let was = seen(&s).1;
                for pull in 1..=140 {
                    s.pull(100.0 + OUT[i] * pull as f32);
                    s.step(DT, false);
                    assert_eq!((seen(&s).1, s.beside()), (was, [0.0; 2]), "{pull}");
                }
                s.up(OUT[i] * 900.0);
                while s.moving() {
                    s.step(DT, false);
                    let b = seen(&s).1;
                    assert!(b[0] >= was[0] - 1e-3 && b[1] <= was[1] + 1e-3);
                }
            }
            // let go of in motion, and set by somebody else
            for speed in [0.0f32, 180.0, 900.0, 2400.0] {
                for on in OUT {
                    let mut s = Slider::new(kind, 226.0, steps, 0.5);
                    s.down(100.0);
                    s.pull(100.0 + on * 7.0);
                    s.step(DT, false);
                    s.up(on * speed);
                    let (to, forth) = (s.end.target, (s.end.target - s.end.value).signum());
                    let n = (0..120).take_while(|_| { s.step(DT, false); assert!((s.end.value - to) * forth <= 1e-3, "{speed}: {} is past {to}", s.end.value); s.moving() }).count();
                    assert!(n < 60 && s.end.value == to, "{speed}: {n} pictures");
                }
            }
            let mut s = Slider::new(kind, 226.0, steps, 0.2);
            s.set(0.8);
            let to = s.end.target;
            while s.moving() {
                s.step(DT, false);
                assert!(s.end.value <= to + 1e-3);
            }
        }
        for w in LINES {
            for (from, out) in [(7, 1.0), (7, -1.0), (13, 1.0), (2, -1.0)] {
                for pictures in [0, 6, 12, 30, 45, 110] {
                    let (all, to) = held(w, from, out, pictures);
                    let when = format!("{w} wide from {from}, {out}, held for {pictures} pictures");
                    assert!(all.iter().all(|a| a.gives == [0.0; 2] && a.end >= 0.0 && a.end <= w), "{when}");
                    // (let go of between two steps it goes to the one it is set to, and never swings about it)
                    let after = &all[pictures..];
                    assert!(after.windows(2).all(|p| (p[1].end - to).abs() <= (p[0].end - to).abs() + 1e-3), "{when}");
                    assert!(pictures > 12 || passed(&all, to, out).0 <= if pictures > 6 { LEANS.1 } else { 0.7 }, "{when}: {:?}", passed(&all, to, out));
                    assert!(all.windows(2).all(|p| (p[1].figure - p[0].figure) * out >= 0.0), "{when}: its figure goes back");
                    assert!(pictures < 110 || all.iter().filter(|a| a.felt.is_some()).count() == 1, "{when}: the end is felt");
                }
            }
        }
        // the other way round again
        let mut s = Slider::new(LINE, 226.0, 0, 1.0);
        for firm in [true, false, true] {
            FIRM.set(firm);
            s.down(100.0);
            s.pull(150.0);
            assert_eq!(s.out()[1] > 4.0, !firm);
            s.up(0.0);
            rests(&mut s);
        }
        FIRM.set(false);
    }

    fn volume(level: f32) -> Slider {
        Slider::new(CARD, 270.0, STEPS, level)
    }
    fn rests(s: &mut Slider) -> usize {
        (0..240).find(|_| {
            s.step(DT, false);
            !s.moving()
        }).expect("it comes to rest")
    }
    /// Where the full part ends, and the box: its left, its right, how high it is (points, the box's left side at 0).
    fn seen(s: &Slider) -> (f32, [f32; 3]) {
        let b = s.body(0.0, 0.0);
        (s.end.value, [b.at[0] / SCALE, b.at[2] / SCALE, (b.at[3] - b.at[1]) / SCALE])
    }

    /// What stands at its end is set as what it is: figures that take the same room each, and a word as it stands anywhere else on the page.
    #[test]
    fn a_word_at_its_end_is_set_as_a_word() {
        let f = Typography::load();
        let on = |draw: &dyn Fn(&mut Canvas)| {
            let mut cv = Canvas::new(400, 80);
            cv.fill(cv.bounds(), 0xFFFF_FFFF);
            draw(&mut cv);
            cv.px.to_vec()
        };
        for word in ["Medium", "Low", "High", "Silent"] {
            assert!(on(&|cv| figure(cv, &f, word, 180.0, 10.0, 0xFF00_0000)) == on(&|cv| f.label_end(cv, text(), word, 180.0, 10.0, 0xFF00_0000)), "{word}");
            assert_eq!(figure_width(&f, word), f.width(text(), word));
        }
        assert_eq!(figure_width(&f, "11"), figure_width(&f, "72"));
    }

    /// The end of what is full is where the finger is, one to one, on a step and between two; each of them is felt, and an end once.
    #[test]
    fn it_is_where_the_finger_is_and_each_step_of_a_volume_is_felt() {
        for (steps, wants) in [(STEPS, 15), (0, 1)] {
            let mut s = Slider::new(CARD, 270.0, steps, 0.0);
            s.down(20.0);
            let (mut felt, mut x) = (0, 20.0);
            while x < 300.0 {
                felt += usize::from(s.pull(x).is_some());
                assert!((s.end.value - (x - 20.0).min(250.0)).abs() < 0.01, "at {x} it is at {}", s.end.value);
                // (slowly: each of them is its own)
                for _ in 0..3 {
                    s.step(DT, false);
                }
                x += 0.5;
            }
            assert_eq!((felt, s.level()), (wants, 1.0));
        }
        // taken hold of anywhere, it goes on from where it is
        let mut s = Slider::new(LINE, 226.0, 0, 0.4);
        let at = s.end.value;
        s.down(200.0);
        s.pull(203.0);
        assert!((s.end.value - at - 3.0).abs() < 1e-3);
        // fast, the motor says no more than it can, and the end is always said
        let mut s = volume(0.0);
        s.down(0.0);
        let mut all = Vec::new();
        for i in 1..=6 {
            let felt = s.pull(i as f32 * 45.0);
            all.push((s.level(), felt));
            s.step(DT, false);
        }
        assert!(all.iter().filter(|a| a.1.is_some()).count() < 5 && all.last() == Some(&(1.0, Some("tick"))), "{all:?}");
        // one that is at its end already is not felt there, nor while the finger only trembles there; left and come back to, it is
        let mut s = Slider::new(LINE, 226.0, 0, 1.0);
        s.down(100.0);
        assert_eq!([110.0, 95.0, 110.0, 80.0, 130.0].map(|x| s.pull(x)), [None, None, None, None, Some("tick")]);
    }

    /// Pulled past either end all of it stretches: longer there, less and less, and slimmer; what stands in a box beside that end goes along by half. Let go it springs back, past its rest by a point or so, once, and is as it was.
    #[test]
    fn past_its_ends_all_of_it_stretches_and_goes_back_once() {
        for kind in [LINE, ROW, LINE_ROW, CARD] {
            for (i, level) in [(0usize, 0.0f32), (1, 1.0)] {
                let mut s = Slider::new(kind, 226.0, 0, level);
                let at_rest = seen(&s).1;
                s.down(100.0);
                for _ in 0..90 {
                    s.step(DT, false);
                }
                let (_, held) = seen(&s);
                assert_eq!([at_rest[0], at_rest[1], at_rest[2]].map(|v| v.fract()), [0.0; 3]);
                let out = |b: [f32; 3]| if i == 0 { held[0] - b[0] } else { b[1] - held[1] };
                let (mut was, mut slim) = ((0.0, 0.0), held[2]);
                for pull in 1..=140 {
                    s.pull(100.0 + OUT[i] * pull as f32);
                    s.step(DT, false);
                    let (end, now) = seen(&s);
                    let more = out(now);
                    assert!(end == if i == 0 { 0.0 } else { s.way() }, "it stays full, or empty");
                    assert!(more > was.0 && more < kind.gives && (pull < 3 || more - was.0 <= was.1 + 1e-3), "{pull}: {more} after {was:?}, less and less");
                    assert!((if i == 0 { now[1] - held[1] } else { now[0] - held[0] }).abs() < 1e-3, "its other end stays");
                    if kind == LINE {
                        // (from 18 under the finger to 12, as at rest, a third of the way on, and to 10; and nothing beside it moves)
                        let thick = now[2];
                        assert!(thick <= slim + 1e-3 && s.beside() == [0.0; 2], "{pull}: {thick} after {slim}");
                        assert!(more < 4.3 || thick < 12.1, "{pull}: {thick} thick and {more} longer");
                        slim = thick;
                    } else {
                        assert!(((now[1] - now[0]) * now[2] - (held[1] - held[0]) * held[2]).abs() < 0.2, "there is as much of it as before");
                        assert!((s.beside()[i] * OUT[i] - 0.5 * more).abs() < 0.26 && s.beside()[1 - i] == 0.0);
                    }
                    was = (more, more - was.0);
                }
                assert!(was.0 > 0.8 * kind.gives, "{}", was.0);
                assert!(kind != LINE || (held[2] - 18.0).abs() < 0.1 && (9.8..10.4).contains(&slim), "{} and {slim}", held[2]);
                s.up(OUT[i] * 600.0);
                // a little further with the hand, and back, softly: past its rest by a twelfth of what it was, once, and to it
                let (mut turns, mut last, mut way) = (0, was.0, 1.0f32);
                let mut least = 0.0f32;
                while s.moving() {
                    s.step(DT, false);
                    let b = seen(&s).1;
                    let more = if i == 0 { at_rest[0] - b[0] } else { b[1] - at_rest[1] };
                    if (more - last).abs() > 0.03 && (more - last).signum() != way {
                        (turns, way) = (turns + 1, (more - last).signum());
                    }
                    assert!(more < kind.gives + kind.grows[0], "{more}");
                    if kind == LINE {
                        assert!(b[2] >= slim - 0.3 && b[2] <= 12.35, "it is {} thick, and does not get thick once more", b[2]);
                    }
                    (last, least) = (more, least.min(more));
                }
                assert!((1..=3).contains(&turns) && least < -0.03 * kind.gives && least > -0.10 * kind.gives - kind.grows[0], "{turns} times, {least}");
                assert_eq!((seen(&s).1, s.beside()), (at_rest, [0.0, 0.0]));
            }
        }
    }

    /// Let go in motion it goes on as fast as the hand was, a little way, passes its place once by a few points, and is there; its figure only counts on, and is there before.
    #[test]
    fn let_go_it_runs_on_and_passes_its_place_once() {
        for (kind, steps) in [(LINE, 0), (LINE, STEPS), (ROW, 0), (LINE_ROW, 0), (CARD, STEPS)] {
            for speed in [0.0f32, 60.0, 180.0, 420.0, 900.0, 2400.0] {
                for on in OUT {
                    let mut s = Slider::new(kind, 226.0, steps, 0.5);
                    s.down(100.0);
                    let way = s.way();
                    // (up to where it is let go it was as fast as that)
                    let from = 0.5 * way + on * 7.0;
                    s.pull(100.0 + on * 7.0);
                    s.step(DT, false);
                    s.up(on * speed);
                    let to = s.end.target;
                    let gap = if steps > 0 { s.gap() } else { 0.0 };
                    assert!((to - from) * on <= RUNS_ON * way + 0.5 * gap + 0.01 && (to - from) * on >= -0.51 * gap, "{speed}: from {from} to {to}");
                    assert!(speed < 100.0 || (to - from) * on > 6.0 - 0.5 * gap, "it runs on");
                    let first = {
                        s.step(0.0005, false);
                        (s.end.value - from) * on / 0.0005
                    };
                    let slowed = speed > 2000.0;
                    assert!((first - speed).abs() < 30.0 + 0.04 * speed || slowed && first > 1200.0 && first <= speed, "it goes on at the hand's speed: {first} for {speed}");
                    let (mut past, mut figure) = (0.0f32, s.shown());
                    let forth = (to - from).signum();
                    for i in 0..120 {
                        s.step(DT, false);
                        past = past.max((s.end.value - to) * forth);
                        let now = s.shown();
                        // (a hand that was going the other way carries it on for a moment)
                        assert!((now - figure) * forth >= -1e-6 || (to - from) * on < 0.0 && i < 12, "{speed}: its figure goes back, {now} after {figure}, picture {i}, from {from} to {to}");
                        figure = now;
                    }
                    assert!(past <= PASSES + 0.02, "{speed}: it passes its place by {past}");
                    assert!(speed < 400.0 || past > 0.8, "{speed}: one sees that it has weight: {past}");
                    assert!(!s.moving() && s.end.value == to && s.shown() == (to / way), "{speed}");
                }
            }
        }
    }

    /// Thrown at an end it is felt as it arrives there, not when it was let go; the line gives by what is left of the throw, and comes back.
    #[test]
    fn thrown_at_an_end_it_is_felt_there() {
        for (steps, kind) in [(0, LINE), (STEPS, LINE), (0, ROW)] {
            let mut s = Slider::new(kind, 226.0, steps, 0.9);
            s.down(100.0);
            s.pull(103.0);
            assert_eq!(s.up(1100.0), None);
            assert_eq!(s.level(), 1.0);
            let (mut felt, mut most, mut was) = (Vec::new(), 0.0f32, seen(&s).1[1]);
            for i in 0..90 {
                if let Some(kind) = s.step(DT, false) {
                    felt.push((i, kind, s.end.value));
                }
                let right = seen(&s).1[1];
                assert!((right - was).abs() < 4.0, "its side goes there, it does not jump: {right} after {was}");
                (most, was) = (most.max(right - 226.0), right);
            }
            assert!(felt.len() == 1 && felt[0].0 > 0 && felt[0].1 == "tick" && felt[0].2 >= s.way(), "{felt:?}");
            assert!(most > 1.0 && most <= PASSES.min(kind.gives) + kind.grows[0] + 0.02, "{most}");
            assert!(!s.moving());
        }
    }

    /// Somebody else sets it: it is pushed there, a little past it, and there. Three on end are one movement that only gets on. What only says how full something is passes nothing.
    #[test]
    fn what_sets_it_pushes_it() {
        let mut s = Slider::new(LINE, 226.0, STEPS, 6.0 / 15.0);
        let (gap, from) = (s.gap(), s.end.value);
        let run = |s: &mut Slider, n: usize| (0..n).map(|_| { s.step(DT, false); s.end.value }).collect::<Vec<_>>();
        s.set(7.0 / 15.0);
        let way = run(&mut s, 40);
        let most = way.iter().fold(0.0f32, |a, b| a.max(*b));
        assert!((1.0..PASSES).contains(&(most - from - gap)) && !s.moving() && way[39] == from + gap, "{way:?}");
        // three, a tenth of a second apart
        let mut all = Vec::new();
        for n in 8..=10 {
            s.set(n as f32 / 15.0);
            all.extend(run(&mut s, 6));
        }
        all.extend(run(&mut s, 40));
        let place = 10.0 * gap;
        assert!(all[..18].windows(2).all(|w| w[1] > w[0] - 0.7), "it hardly comes back between them: {all:?}");
        assert!(all.iter().all(|x| *x <= place + PASSES + 0.02) && (all[57] - place).abs() < 1e-3);
        let mut b = Slider::bar(ROW, 344.0, 0.0);
        b.set(0.7);
        let mut was = 0.0;
        for _ in 0..80 {
            b.step(DT, false);
            assert!(b.end.value >= was && b.end.value <= 0.7 * 344.0 + 1e-3);
            was = b.end.value;
        }
    }

    /// The two lines a key of the volume moves: in its own card, and in the control center.
    const LINES: [f32; 2] = [114.0, 226.0];
    /// One moment of it: how long the key has been down, where the end is and past which end by how much, how thick the line is, what its figure says and what is felt.
    #[derive(Clone, Copy, Debug)]
    struct At {
        t: f32,
        end: f32,
        /// (what it is longer by at an end, and by being drawn along)
        gives: [f32; 2],
        drawn: [f32; 2],
        thick: f32,
        figure: f32,
        felt: Option<&'static str>,
    }
    /// The key for more (or for less, `out` -1) is pressed where it stands at step `from`, and is let go of after so many pictures: every picture until it rests, and what it was set to in the end. (Audio sets it step by step:
    /// services/audio/keys.rs.)
    fn held(w: f32, from: u32, out: f32, pictures: usize) -> (Vec<At>, f32) {
        let mut s = Slider::new(LINE, w, STEPS, from as f32 / 15.0);
        let level = |s: &Slider, t: f32| {
            let run = if t < HOLDS { 0.0 } else { 1.0 + ((s.runs(t).0 - s.runs(HOLDS).0) / s.gap() + 0.5).floor() };
            ((from as f32 + out * (1.0 + run)) / 15.0).clamp(0.0, 1.0)
        };
        let see = |s: &Slider, t: f32, felt| At { t, end: s.end.value, gives: s.gives.map(|g| g.value), drawn: s.drawn.map(|d| KEY_DRAWS * s.most() * d.value), thick: seen(s).1[2], figure: (s.shown() * 100.0).round(), felt };
        let first = level(&s, 0.0);
        s.key_down(out, first, 0.0);
        let mut all = vec![see(&s, 0.0, None)];
        for i in 1..=pictures {
            let t = i as f32 * DT;
            let to = level(&s, t);
            s.key_runs(to, t);
            let felt = s.step(DT, false);
            all.push(see(&s, t, felt));
        }
        let to = level(&s, pictures as f32 * DT);
        s.key_up(to);
        for i in 1..=120 {
            if !s.moving() {
                break;
            }
            let felt = s.step(DT, false);
            all.push(see(&s, (pictures + i) as f32 * DT, felt));
        }
        assert!(!s.moving() && s.level() == to && s.end.value == s.at_rest(to * s.way()) && s.out() == [0.0; 2] && !s.key_is_down());
        (all, s.end.value)
    }
    /// By how much it passes `to` at the most, and how often it turns round from then on (by more than anybody could not see).
    fn passed(all: &[At], to: f32, out: f32) -> (f32, usize) {
        let past = |a: &At| (a.end - to) * out + if out > 0.0 { a.gives[1] } else { a.gives[0] };
        let top = (0..all.len()).max_by(|a, b| past(&all[*a]).total_cmp(&past(&all[*b]))).unwrap();
        let (mut turns, mut way, mut last) = (0, -1.0f32, past(&all[top]));
        for a in &all[top..] {
            let now = past(a);
            if (now - last).abs() > 0.16 && (now - last).signum() != way {
                (turns, way) = (turns + 1, (now - last).signum());
            }
            last = now;
        }
        (past(&all[top]), turns)
    }

    /// A press of a key is one step, however shortly it is pressed, in one soft movement: it sets off softly, is there in a quarter of a second and passes nothing, and the line is as thick as ever. Its figure only goes on.
    #[test]
    fn a_press_of_a_key_pushes_it_by_a_step() {
        for w in LINES {
            for out in OUT {
                for pictures in [0, 3, 6, 9, 12, 16] {
                    let (all, to) = held(w, 7, out, pictures);
                    let (past, turns) = passed(&all, to, out);
                    let when = format!("{w} wide, {out}, held for {pictures} pictures");
                    assert!((to - w * (7.0 + out) / 15.0).abs() < 0.01, "{when}: {to}");
                    // (one that is pressed longer leans on it already)
                    assert!(past <= if pictures > 9 { LEANS.1 } else { 0.5 } && turns <= 1, "{when}: it passes its place by {past}, and turns {turns} times");
                    assert!(all.iter().all(|a| a.thick == 12.0), "{when}: it gets thicker");
                    let steps: Vec<f32> = all.windows(2).map(|p| (p[1].end - p[0].end) * out).collect();
                    let most = steps.iter().fold(0.0f32, |a, b| a.max(*b));
                    assert!(most < 0.25 * w / 15.0 && steps[0] < 0.6 * most, "{when}: {most} of {} in one picture, {} in the first", w / 15.0, steps[0]);
                    assert!(steps.windows(2).all(|s| (s[1] - s[0]).abs() < 0.11 * w / 15.0), "{when}: how fast it goes changes at once: {steps:?}");
                    assert!((all[15].end - to).abs() < if pictures > 9 { 2.2 } else { 0.9 }, "{when}: {} of {to} after a quarter of a second", all[15].end);
                    assert!(all.windows(2).all(|p| (p[1].figure - p[0].figure) * out >= 0.0), "{when}");
                    assert!(all.iter().all(|a| a.felt.is_none()) && all.len() < pictures + 45, "{when}: {} pictures", all.len());
                }
            }
        }
        // three on end are one movement that gets on
        let mut s = Slider::new(LINE, 114.0, STEPS, 0.2);
        let (mut was, mut all) = (s.end.value, Vec::new());
        for n in 4..=6 {
            s.key_down(1.0, n as f32 / 15.0, 0.0);
            for i in 0..9 {
                if i == 5 {
                    s.key_up(n as f32 / 15.0);
                }
                s.step(DT, false);
                assert!((s.end.value - was).abs() < 5.5, "it does not jump");
                was = s.end.value;
                all.push(was);
            }
        }
        rests(&mut s);
        assert!(s.end.value == s.at_rest(0.4 * 114.0) && all.windows(2).filter(|w| w[1] < w[0] - 0.4).count() < 5, "{all:?}");
    }

    /// Held, its end runs on evenly from 0.28 s on, from half of the way a second to all of it, never in steps and never back; the line is drawn along, 4 points longer that way and 11 thick, and its figure counts along. Let go at any
    /// moment it passes where it stops, by no more than four points, and comes back to that once.
    #[test]
    fn held_a_key_runs_on_evenly() {
        for w in LINES {
            for (from, out) in [(0, 1.0), (15, -1.0)] {
                let (all, _) = held(w, from, out, 72);
                let speed: Vec<f32> = all[..=72].windows(2).map(|p| (p[1].end - p[0].end) * out / DT).collect();
                assert!(speed.iter().all(|v| *v > -3.0), "it never goes back: {speed:?}");
                let ran = &speed[17..70];
                let mean = ran.iter().sum::<f32>() / ran.len() as f32;
                assert!(ran.iter().all(|v| *v > mean / 3.0), "it never waits: {mean}, {ran:?}");
                // (from picture to picture it gets faster by next to nothing)
                assert!(ran.windows(2).all(|v| (v[1] - v[0]).abs() < 0.06 * w), "{ran:?}");
                assert!((ran[1] / w - 0.55).abs() < 0.12 && (ran[50] / w - 1.0).abs() < 0.02, "half of it a second, and all of it: {} {}", ran[1] / w, ran[50] / w);
                assert!(all[..=16].iter().all(|a| a.drawn == [0.0; 2] && a.thick == 12.0), "one that is pressed once is not");
                let i = usize::from(out > 0.0);
                let along: Vec<f32> = all[16..=72].iter().map(|a| a.drawn[i]).collect();
                assert!(along.windows(2).all(|d| d[1] >= d[0] && d[1] - d[0] < 0.4) && (3.6..3.8).contains(&along[56]) && all.iter().all(|a| a.drawn[1 - i] == 0.0), "{along:?}");
                assert!(all[..=72].windows(2).all(|p| p[1].thick <= p[0].thick + 1e-3) && (10.8..11.1).contains(&all[72].thick), "{} thick", all[72].thick);
                let figures: Vec<f32> = all[17..70].windows(2).map(|p| (p[1].figure - p[0].figure) * out).collect();
                assert!(figures.iter().all(|f| (0.0..=4.0).contains(f)) && figures.windows(4).all(|f| f.iter().sum::<f32>() > 0.0), "it hardly waits: {figures:?}");
                assert!(all.iter().all(|a| a.felt.is_none()), "nothing is felt while it runs");
            }
            for (from, out) in [(1, 1.0), (14, -1.0)] {
                for pictures in 18..60 {
                    let (all, to) = held(w, from, out, pictures);
                    let (past, turns) = passed(&all, to, out);
                    let when = format!("{w} wide, {out}, held for {pictures} pictures");
                    assert!((0.0..=4.4).contains(&past) && turns <= 2, "{when}: it passes its place by {past}, and turns {turns} times");
                    assert!(all.windows(2).all(|p| (p[1].figure - p[0].figure) * out >= 0.0), "{when}: its figure goes back");
                    // (it goes on at the speed it had)
                    let v = |i: usize| (all[i + 1].end - all[i].end) * out / DT;
                    assert!((v(pictures) - v(pictures - 1)).abs() < 0.32 * w, "{when}: from {} to {}", v(pictures - 1), v(pictures));
                    assert!(all[(pictures + 40).min(all.len() - 1)..].iter().all(|a| (a.end - to).abs() < 0.4) && all.len() < pictures + 75, "{when}: and then it is there, after {} more", all.len() - pictures);
                }
            }
        }
    }

    /// At either end the line stretches to a key that goes on pulling: longer, more the longer it is held, 9 to 10 points in the end, and 9.5 thick; that it is there is felt once. Let go it springs back, past its rest by less than a
    /// point, once. A single press there does half of that.
    #[test]
    fn at_its_ends_it_gives_to_a_key() {
        for w in LINES {
            for (from, out, side) in [(12, 1.0, 1usize), (3, -1.0, 0)] {
                let (all, to) = held(w, from, out, 110);
                assert_eq!(to, if out > 0.0 { w } else { 0.0 });
                let more: Vec<f32> = all[..=110].iter().map(|a| a.gives[side]).collect();
                let first = more.iter().position(|m| *m > 0.0).unwrap();
                assert!(more[first..].windows(2).all(|p| p[1] > p[0]) && more[110] > 4.5 && more[110] < KEY_GIVES * LINE.gives, "{more:?}");
                // (the white goes on with it as fast as it came, and slower from there: there is no wall)
                let far = |i: usize| all[i].end * out + more[i];
                let speed: Vec<f32> = (first - 4..first + 30).map(|i| (far(i + 1) - far(i)) / DT).collect();
                assert!(speed.windows(2).all(|v| v[1] - v[0] < 0.05 * w && v[0] - v[1] < 0.3 * w), "{speed:?}");
                assert!(all.iter().all(|a| a.gives[1 - side].abs() < 1e-3));
                assert_eq!(all.iter().filter(|a| a.felt == Some("tick")).map(|a| all.iter().position(|b| b.t == a.t).unwrap() as i32 - first as i32).collect::<Vec<_>>(), [0], "felt as it comes there, once");
                let after: Vec<f32> = all[110..].iter().map(|a| a.gives[side]).collect();
                let least = after.iter().fold(0.0f32, |a, b| a.min(*b));
                let all_of_it: Vec<f32> = all[110..].iter().map(|a| a.gives[side] + a.drawn[side]).collect();
                let less = all_of_it.iter().fold(0.0f32, |a, b| a.min(*b));
                assert!((9.0..10.0).contains(&all_of_it[0]) && (-1.0..-0.4).contains(&less) && least > -0.6, "from {} it springs back past its rest: {less}", all_of_it[0]);
                let low = all_of_it.iter().position(|v| *v == less).unwrap();
                assert!((13..=20).contains(&low) && all_of_it[1..=low].windows(2).all(|p| p[1] <= p[0]) && all_of_it[low + 14..].iter().all(|v| v.abs() < 0.16), "once: {all_of_it:?}");
                assert!((9.35..9.7).contains(&all[110].thick) && all[110..].iter().all(|a| a.thick < 12.3), "{} thick", all[110].thick);
            }
            for (from, out, side) in [(15, 1.0, 1usize), (0, -1.0, 0)] {
                for pictures in [5, 9] {
                    let (all, _) = held(w, from, out, pictures);
                    let most = all.iter().fold(0.0f32, |a, b| a.max(b.gives[side]));
                    assert!((2.0..=5.6).contains(&most) && all.iter().all(|a| a.end.clamp(0.0, w) == all[0].end && a.figure == all[0].figure), "{w} wide, {out}, {pictures}: {most}, {all:?}");
                }
            }
        }
        // however many points a step has, the last one is at the end
        for w in [226.0, 250.0, 270.0, 171.0, 97.3] {
            let mut s = Slider::new(LINE, w, STEPS, 0.5);
            s.down(0.0);
            s.pull(0.5 * w - 1.0);
            s.up(0.0);
            rests(&mut s);
            s.key_down(1.0, 1.0, 0.0);
            s.step(DT, false);
            s.key_up(1.0);
            assert!(s.moving() && s.end.value == s.way(), "{w}");
        }
    }

    /// A finger takes it from a key wherever it is, also at its end, and nothing jumps; pictures that were left out are caught up with; and it can come to stand in another place while it runs.
    #[test]
    fn a_key_can_be_taken_over() {
        for (from, pictures) in [(4, 30), (13, 60)] {
            let mut s = Slider::new(LINE, 226.0, STEPS, from as f32 / 15.0);
            s.key_down(1.0, (from + 1) as f32 / 15.0, 0.0);
            for _ in 0..pictures {
                s.step(DT, false);
            }
            let (was, right) = (seen(&s), s.out()[1]);
            s.down(100.0);
            assert!(!s.key_is_down() && (seen(&s).0 - was.0).abs() < 1e-3 && s.out()[1] == right);
            s.step(DT, false);
            s.pull(90.0);
            assert!((seen(&s).0 - was.0 + 10.0).abs() < 1e-3 && (s.out()[1] - right).abs() < 1.6, "{} after {right}", s.out()[1]);
            s.up(0.0);
            rests(&mut s);
        }
        let mut s = Slider::new(LINE, 226.0, STEPS, 0.2);
        s.key_down(1.0, 4.0 / 15.0, 0.0);
        let mut was = s.end.value;
        for i in 1..70 {
            s.step(DT, false);
            // (from here on it has been down for a tenth of a second longer)
            s.key_runs(1.0, i as f32 * DT + if i > 30 { 0.1 } else { 0.0 });
            if i == 50 {
                s.wide(114.0);
                was *= 114.0 / 226.0;
            }
            assert!((s.end.value - was).abs() < 7.6, "{i}: {} after {was}", s.end.value);
            was = s.end.value;
        }
        // less movement: it is where it is set to, step by step
        let mut s = Slider::new(LINE, 114.0, STEPS, 0.2);
        s.key_down(1.0, 4.0 / 15.0, 0.0);
        s.step(DT, true);
        assert_eq!(s.end.value, s.at_rest(4.0 / 15.0 * 114.0));
        s.key_runs(5.0 / 15.0, 0.3);
        s.step(DT, true);
        assert_eq!((s.end.value, s.shown()), (s.at_rest(114.0 / 3.0), s.at_rest(114.0 / 3.0) / 114.0));
        s.key_up(5.0 / 15.0);
        s.step(DT, true);
        s.step(0.2, true);
        assert!(!s.moving());
    }

    /// Caught on its way it is under the finger where it was seen, and what it gave at an end goes back by itself; the list was meant, and it goes on to where it was going.
    #[test]
    fn it_can_be_caught_and_let_go_of() {
        let mut s = Slider::new(LINE, 226.0, 0, 0.2);
        s.set(1.0);
        for _ in 0..4 {
            s.step(DT, false);
        }
        let at = seen(&s);
        assert!(at.0 > 60.0 && at.0 < 220.0);
        s.down(20.0);
        assert_eq!(seen(&s).0, at.0);
        s.pull(30.0);
        assert!((seen(&s).0 - at.0 - 10.0).abs() < 1e-3);
        s.leave();
        rests(&mut s);
        assert_eq!(s.level(), 1.0);
        // over its end by a throw, and caught there: its side does not jump
        let mut s = Slider::new(LINE, 226.0, 0, 0.95);
        s.down(100.0);
        s.pull(104.0);
        s.up(900.0);
        while s.end.value < s.way() + 1.5 {
            s.step(DT, false);
        }
        let right = seen(&s).1[1];
        s.down(100.0);
        assert!((seen(&s).1[1] - right).abs() < 1e-3);
        s.step(DT, false);
        s.pull(102.0);
        s.up(0.0);
        rests(&mut s);
        assert_eq!((s.level(), seen(&s).1[1]), (1.0, 226.0));
        // a touch without a pull: its end goes there
        let mut s = Slider::new(ROW, 344.0, 0, 0.2);
        s.down(200.0);
        s.tap(200.0);
        rests(&mut s);
        assert!((s.level() - 190.0 / 324.0).abs() < 0.001);
        s.down(40.0);
        s.pull(60.0);
        s.leave();
        rests(&mut s);
        assert!((s.level() - 190.0 / 324.0).abs() < 0.001);
        // with less movement it is there at once
        s.set(0.9);
        s.step(DT, true);
        assert!(!s.moving() && (s.level() - 0.9).abs() < 1e-3);
    }

    fn drawn(s: &Slider, value: &str) -> Canvas {
        let _look = crate::faceplate::look::hold_worn();
        drawn_now(s, value)
    }
    /// The same for whoever holds the look: of two pictures that are to be the same nobody may wear another one between them.
    fn drawn_now(s: &Slider, value: &str) -> Canvas {
        let mut cv = Canvas::new(720, 200);
        cv.fill(Rect::new(0, 0, 720, 200), studio::GROUND);
        s.draw(&mut cv, &Typography::load(), 8.0, 20.0, &PAGE, Head::Name("Volume"), value);
        cv
    }

    /// The same box as the rows beside it, pixel for pixel; the full part is that box, coloured, up to an upright end.
    #[test]
    fn it_is_the_box_of_the_rows_beside_it() {
        let mut row = Canvas::new(720, 200);
        row.fill(Rect::new(0, 0, 720, 200), studio::GROUND);
        row.soft_rect(Rect::new(16, 40, 704, 160), studio::ROW_RADIUS * SCALE, studio::TILE);
        let mut black = Canvas::new(720, 200);
        black.fill(Rect::new(0, 0, 720, 200), studio::GROUND);
        black.soft_rect(Rect::new(16, 40, 704, 160), studio::ROW_RADIUS * SCALE, studio::KEY);
        let s = Slider::new(ROW, 344.0, 0, 0.5);
        let cv = drawn(&s, "");
        let end = (8.0 + 20.0 + 162.0) as usize * 2;
        for y in 0..200usize {
            let line = |c: &Canvas, a: usize, b: usize| c.px[y * 720 + a..y * 720 + b].to_vec();
            assert_eq!(line(&cv, end + 1, 720), line(&row, end + 1, 720), "row {y}, right of its end");
            // (left of its words, and between them and the grip)
            assert_eq!(line(&cv, 0, 54), line(&black, 0, 54), "row {y}, its left end");
            assert_eq!(line(&cv, end - 60, end - 34), line(&black, end - 60, end - 34), "row {y}, before its grip");
        }
        // full: all of the box, no end to be seen; empty: its left end, with the grip
        let full = drawn(&Slider::new(ROW, 344.0, 0, 1.0), "");
        assert_eq!(full.px[100 * 720 + 600], studio::KEY);
        let none = drawn(&Slider::new(ROW, 344.0, 0, 0.0), "");
        assert!(none.px[100 * 720 + 20] == studio::KEY && none.px[60 * 720 + 80] == studio::TILE);
        // a bar has no grip and is exactly as full as it says
        let bar = drawn(&Slider::bar(ROW, 344.0, 0.5), "");
        assert!(bar.px[100 * 720 + 358] == studio::KEY && bar.px[100 * 720 + 362] == studio::TILE && bar.px[100 * 720 + 340] == studio::KEY);
    }

    /// Words change their ink where the full part passes under them, and nothing is drawn outside the clip.
    #[test]
    fn its_words_change_their_ink_where_it_is_full() {
        let mut s = Slider::new(ROW, 344.0, 0, 0.0);
        let count = |cv: &Canvas, x: std::ops::Range<usize>, c: Color| (40..160).flat_map(|y| x.clone().map(move |x| (x, y))).filter(|&(x, y)| cv.px[y * 720 + x] == c).count();
        s.put(0.96);
        let cv = drawn(&s, "96");
        assert!(count(&cv, 640..670, studio::ON_KEY) > 20, "the number is white on black");
        s.put(0.2);
        let cv = drawn(&s, "20");
        assert!(count(&cv, 640..670, studio::KEY) == 0 && count(&cv, 56..100, studio::ON_KEY) > 60, "its name is white where it is full");
        s.down(90.0);
        for i in 0..5 {
            s.pull(90.0 + 9.0 * i as f32);
            s.step(DT, false);
        }
        let _look = crate::faceplate::look::hold_worn();
        let mut cv = Canvas::new(720, 200);
        cv.fill(Rect::new(0, 0, 720, 200), 0xFF12_3456);
        cv.set_clip(Rect::new(100, 60, 300, 120));
        s.draw(&mut cv, &Typography::load(), 8.0, 20.0, &PAGE, Head::Name("Volume"), "24");
        assert_eq!(cv.clip(), Rect::new(100, 60, 300, 120));
        for (i, &p) in cv.px.iter().enumerate() {
            let (x, y) = (i as i32 % 720, i as i32 / 720);
            assert!(Rect::new(100, 60, 300, 120).contains(x, y) || p == 0xFF12_3456, "{x}, {y}");
        }
    }

    /// The grip never lies on a letter or a digit: it goes as it comes near one, and is back behind it.
    #[test]
    fn its_grip_makes_room_for_its_words() {
        let grey = |level: f32, value: &str| {
            let s = Slider::new(ROW, 344.0, 0, level);
            let cv = drawn(&s, value);
            let end = ((8.0 + 20.0 + level * 324.0) * 2.0) as usize;
            (end - 23..end - 17).any(|x| cv.px[100 * 720 + x] == PAGE.grip)
        };
        // "Volume" stands 20 in and is some 50 wide
        assert!(grey(0.0, "0") && !grey(0.12, "12") && grey(0.4, "40") && !grey(0.95, "95"));
    }

    /// Held, all of it is larger by the same on every side, wherever the finger is, and full and empty alike; no spot of it is another one.
    #[test]
    fn it_answers_as_one() {
        for (level, at) in [(0.0, 172.0), (0.5, 60.0), (0.5, 300.0), (1.0, 172.0)] {
            let mut s = Slider::new(ROW, 344.0, 0, level);
            s.down(at);
            for _ in 0..90 {
                s.step(DT, false);
            }
            let cv = drawn(&s, "");
            let mut whole = Canvas::new(720, 200);
            whole.fill(Rect::new(0, 0, 720, 200), studio::GROUND);
            whole.soft_rect(Rect::new(14, 38, 706, 162), (studio::ROW_RADIUS + 0.6 * GROWS) * SCALE, if level == 1.0 { studio::KEY } else { studio::TILE });
            // (its outline is that of a box 2 larger all round, in every column that is not its end)
            let end = ((8.0 + 20.0 + level * 324.0) * 2.0) as usize;
            for y in 0..200 {
                // (beside its name and its grip)
                for x in (0..720).filter(|x| if level == 1.0 { *x < 50 || (180..670).contains(x) || *x > 700 } else { *x > 180 && *x > end + 6 }) {
                    assert_eq!(cv.px[y * 720 + x], whole.px[y * 720 + x], "{level} held at {at}: {x}, {y}");
                }
            }
            s.up(0.0);
            rests(&mut s);
            let _look = crate::faceplate::look::hold_worn();
            assert!(drawn_now(&s, "").px[..] == drawn_now(&Slider::new(ROW, 344.0, 0, level), "").px[..], "let go it is what it was");
        }
    }

    /// What a frame of it costs, for the eye: run with --nocapture.
    #[test]
    fn a_frame_costs_little() {
        let _look = crate::faceplate::look::hold_worn();
        let f = Typography::load();
        let mut cv = Canvas::new(720, 200);
        let mut s = volume(0.4);
        s.down(110.0);
        s.pull(130.0);
        s.step(DT, false);
        let t = std::time::Instant::now();
        for _ in 0..200 {
            s.draw(&mut cv, &f, 45.0, 20.0, &PAGE, Head::Nothing, "40");
        }
        println!("a slider held: {:.3} ms a frame", t.elapsed().as_secs_f64() * 5.0);
    }
}

#[cfg(test)]
mod choice_tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;
    fn drawn(c: &Choice, words: &[&str]) -> Canvas {
        let _look = crate::faceplate::look::hold_worn();
        let mut cv = Canvas::new(720, 200);
        cv.fill(Rect::new(0, 0, 720, 200), studio::GROUND);
        c.draw(&mut cv, &Typography::load(), 8.0, 20.0, &PAGE, words);
        cv
    }

    /// The row's box, filled where it is chosen: cut by the box on the outside, upright within.
    #[test]
    fn a_choice_is_the_box_of_the_rows_with_one_part_filled() {
        let boxed = |c: Color| {
            let mut cv = Canvas::new(720, 200);
            cv.fill(Rect::new(0, 0, 720, 200), studio::GROUND);
            cv.soft_rect(Rect::new(16, 40, 704, 160), studio::ROW_RADIUS * SCALE, c);
            cv
        };
        let (grey, black) = (boxed(studio::TILE), boxed(studio::KEY));
        let same = |a: &Canvas, b: &Canvas, x: std::ops::Range<usize>| (0..200).all(|y| a.px[y * 720 + x.start..y * 720 + x.end] == b.px[y * 720 + x.start..y * 720 + x.end]);
        let left = drawn(&Choice::new(ROW, 344.0, 2, 0), &["", ""]);
        assert!(same(&left, &black, 0..346) && same(&left, &grey, 361..720));
        assert_eq!((left.px[100 * 720 + 358], left.px[100 * 720 + 361]), (studio::KEY, studio::TILE), "its end stands upright in the middle");
        assert!(left.px[41 * 720 + 358] != studio::KEY, "with round corners");
        let right = drawn(&Choice::new(ROW, 344.0, 2, 1), &["", ""]);
        assert!(same(&right, &grey, 0..359) && same(&right, &black, 374..720));
        let middle = drawn(&Choice::new(ROW, 344.0, 3, 1), &["", "", ""]);
        assert!(same(&middle, &grey, 0..244) && same(&middle, &grey, 476..720) && middle.px[100 * 720 + 360] == studio::KEY);
        // the word on it is white, the other one soft
        let words = drawn(&Choice::new(ROW, 344.0, 2, 0), &["Light", "Dark"]);
        let count = |x: std::ops::Range<usize>, is: fn(u32) -> bool| (80..120).flat_map(|y| x.clone().map(move |x| (x, y))).filter(|&(x, y)| is(words.px[y * 720 + x] & 0xFF)).count();
        assert!(count(150..240, |g| g > 0xB0) > 60 && count(480..580, |g| g < 0xB0) > 60);
        assert_eq!((count(480..580, |g| g > 0xF0), count(480..580, |g| g < 0x60)), (0, 0));
    }

    #[test]
    fn it_goes_over_ahead_first_and_a_finger_pushes_it() {
        let mut c = Choice::new(ROW, 344.0, 2, 0);
        assert!(!c.moving());
        c.set(1);
        let mut wide = 0.0f32;
        let mut frames = 0;
        while c.moving() && frames < 200 {
            c.step(DT, false);
            wide = wide.max(c.ends[1].value - c.ends[0].value);
            frames += 1;
        }
        assert!((20..90).contains(&frames), "{frames} frames");
        assert!(wide > 200.0, "the end behind follows later: {wide}");
        assert_eq!((c.at(), c.ends[0].value, c.ends[1].value), (1, 172.0, 344.0));
        // beside the chosen part there is nothing to push
        assert!(!c.grab(40.0) && c.grab(300.0));
        assert_eq!((c.pull(260.0), c.at()), (None, 1));
        assert_eq!((c.pull(190.0), c.at()), (Some("tick"), 0));
        assert_eq!((c.pull(-400.0), c.ends[0].value), (None, 0.0));
        c.pull(80.0);
        assert_eq!(c.up(), 0);
        c.step(DT, true);
        assert!(!c.moving() && c.ends[1].value == 172.0);
        assert_eq!([c.place(-3.0), c.place(171.0), c.place(173.0), c.place(900.0)], [0, 0, 1, 1]);
    }
}
