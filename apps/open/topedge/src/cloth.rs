//! What is pulled down, as a shape (454 of the canvas, and how it moves: 590 and 592).
//!
//! A thick liquid comes out of the glass's top edge with the finger that pulls it, and goes back into it. Its form is the liquid's one form
//! (system/compositor/belly.rs, which says why): a head, and wide shoulders that come after; when the hand holds still it settles into a calm wide hill.
//! How far down the tip is and how fast it goes say everything: how deep it is at every column, how much of what stands in it is seen. So up is
//! down backwards, from wherever a finger catches it.
//!
//! **What stands in it lies still**, and comes into focus all at once: the search, the keys, the two lines and what lies under them are in the black from the first moment on, each in its place, and none
//! of them ever moves; with how far it is pulled all of it together gets clear and gets its light (`clear`; 591 of the canvas, chosen over 590, where the edge left it out of focus behind it). So one
//! thing moves and nothing else. **Violet's small ring** is as it is, white and sharp, from the moment the edge has uncovered it ("seems like the agent button is in blur, not what I want", 27 December, of
//! both). One movement goes from the edge to the keys and on to Violet: nothing holds it on the way; pulled on, her ring goes with
//! the hand, and all of the glass is hers: what stood there and the ring go out in the black, and her own page comes out of it, with its own large ring
//! where that stands. A word of hers at the top that is touched or pulled flows open the same way (`pours`); nothing travels.
//!
//! 26 December 2026, in the evening, the owner, of the edge that uncovers it: "is good, but let's make that a bit smoother, still feels very fast and
//! hectic". Before that it hung on the shoulders and came down with them (459), and her ring rode in the head, over the keys; earlier still the rows came one after the
//! other: "I don't like how the individual elements appear as you pull down, yes they can slightly fade in but not like this and not this late"; of a
//! first stop one could feel: "it doesn't go smooth in one motion but in two"; of her ring that rose to its place and grew there: "I'd rather have the
//! larger agent ring appear smoothly"; and of a bell in a straight line on four springs: "is fast, rigid, and the thing you pull is too point".
//!
//! **The slim one** is the other form one can have from the OS Store (`fp.control`): it hangs from the edge, 298 wide, with 31 of the page free at both its sides
//! (391 of the canvas, with what stands in it now: 592). It grows out of the drop round the camera, stays joined to the glass by two small rounds, ends in one curve from side to side with her ring in its
//! belly (`Sheet`), and pulled on past the keys it becomes all of the glass. (The owner: "having space left and right, and then when pulling on the agent it goes full
//! screen smoothly"; and of the card that stood there first, 8 from the glass: "I want the other variant, with more edge space, that we liked, like 391".)
//!
//! **The wave** is the third (436 of the canvas, "I like 436, a wide wave, for the edge of the control center, make that also available in the OS Store but with our control center design, just talking about the edge", 28 December): from side
//! to side as the hill, with all that stands in it as it is, but its lower end is one wave as wide as the glass, highest at both sides, where it runs out level, and there are no round corners of the page under it (`Wave`).
//!
//! **Pulled on to Violet it comes down as a page does**, both of them. Within a finger's breadth or two (`TURNS`) the lower end is one straight line from side to side, and stays that until all of the glass is hers, also under a
//! hand that goes, wherever that is: the slim one with the glass's own round corners, its sides out at the glass's; the wide one with the page's corners under it, as it has them at rest. Her ring goes with it in the middle, and
//! goes out. (Its belly had become as wide as the glass, one arch from side to side: "I don't like the big arch, it doesn't look neat and smooth", 27 December, late. Then a low tongue hung under the hand: "I don't like the
//! bottom edge of the agent, this round thing", 28 December.)
use crate::liquid::{Shape, HALF_W, REST, SQ};
use violet::faceplate::{
    spring::{spring, Motion},
    tokens::Spring,
};

#[path = "../../../../system/compositor/belly.rs"]
#[allow(dead_code)]
pub mod belly;
use belly::{smax, smooth, Belly, Edge, Glide, Line, HILL};

/// The slim one: how long its tongue is, calm and under a hand that goes, and how far it leans; and half its width.
const SLIM: Edge = Edge { calm: (40.0, 118.0), pulled: (84.0, 142.0), bows: 0.0, tilt: 0.0, skew: 0.6, leans: (16.0, 90.0), ..HILL };
pub const SLIM_HALF: f32 = 149.0;
/// The wave: so far its sides are over its lowest point, calm and under a hand that goes. All else is the hill's.
const WAVE: Edge = Edge { calm: (58.0, 180.0), pulled: (86.0, 180.0), bows: 0.0, tilt: 0.0, ..HILL };
/// Its lower end at rest (`Sheet`): so far over its lowest point its sides end, how softly, and how full its belly is. By how much more it hangs, and is fuller, under a hand that goes.
const FOOT: (f32, f32, f32) = (118.0, 3.4, 1.2);
const FOOT_PULLED: (f32, f32) = (44.0, 0.8);
/// Pulled on it is a page over so long a way from the first stop: its corner (the glass's own: how large it is on that curve, and the curve).
const TURNS: f32 = 96.0;
const PAGE: (f32, f32) = (39.0 * SQ, 2.64);
/// (its sides are aimed past the glass's, so that the last of the page beside it is gone at a pace)
const PAGE_HALF: f32 = 186.0;
/// How far over the glass's edge it begins, out of sight.
const OVER: f32 = 60.0;

/// Under the last of what stands in it: room (so much that the page's own edge, which is higher at both sides, is as far from it as the glass's
/// sides are: "the edge sits too close to the volume slider and brightness slider"), her ring's line, and room under that down to the tip. Then the slim one's: so much that its bend begins only where the last row ends, and that
/// has as much room to it, at right angles, as every row has to the side (it was 22: "the last row stands much nearer to the bend than the row over it does to the side"). And the wave's, whose sides are a little higher than the hill's.
const ROOM: [(f32, f32); 3] = [(27.0, 18.0), (34.0, 20.0), (31.0, 18.0)];
/// Her ring: its box, and which share of that its line is (half of it).
pub const RING: f32 = 52.0;
pub const LINE: f32 = 0.33;
/// All of the glass is hers.
pub const HERS: f32 = HILL.all();
/// Pulled on, her ring goes from so far under the first stop on.
const RING_GOES: (f32, f32) = (30.0, 190.0);
/// Which share of the way from there to all of the glass what stands in it takes to go.
const GOES: (f32, f32) = (0.02, 0.30);
/// A word of hers and the ring beside it go as the black runs over them.
const WORD_GOES: (f32, f32) = (6.0, 40.0);
/// From this share of the way to the first stop to that one all that stands in it gets its light and gets clear.
const CLEARS: (f32, f32) = (0.34, 0.92);

/// How quick it goes by itself (1 / s; it is all but there after six of these: 0.6, 0.67 and 0.52 seconds). It sets off as softly as it arrives, at the finger's own
/// speed when it is let go: neither its speed nor its push ever changes at once (`belly::Glide`). (15, 11.8 and 16 of these before: "still feels very fast and hectic".)
const TO_KEYS: f32 = 10.0;
const TO_HER: f32 = 9.0;
const CLOSES: f32 = 11.5;
/// A hand that throws it is faster than it goes by itself. Of what is over this (points a second) it takes a part only: a flick brings it as calmly as a slow pull does.
const EASY: f32 = 700.0;
const OVER_EASY: f32 = 0.3;
const LEANS: Spring = spring(0.40, 1.0);
/// Let go on its way to the keys its head and its shoulders both go on to where they stand there, each on a way of its own; the tongue is what lies
/// between them. (Only its head was sent there: thrown it ran on further down, the shoulders waited for it to come back up, and all of it stopped for a
/// moment and went on.) Near the keys or under them its head runs on no faster than this (points a second).
const RUNS_ON: f32 = 300.0;
/// What lies under the keys gets less, or more, while it stands: its lower end goes there on the spring what lies there goes on, so both are one movement.
pub const CLOSES_UP: Spring = spring(0.42, 1.0);
/// It is aimed so far past the edge: what creeps at a spring's end is not seen. (A thin black line stayed along the glass for a quarter of
/// a second: "when swiping up at the top the line glitches".)
const PAST: f32 = 26.0;
/// And so far past all of the glass: its shoulders come after the tip, and would linger at the glass's foot.
const PAST_HERS: f32 = 40.0;

/// Where it is, or is on its way to.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Stop {
    #[default]
    Up,
    /// The keys, with her ring in the belly under them.
    Keys,
    /// Only the search is left in it, on its way to Home's (find.rs): it stands as low as that needs until Home has its own.
    Field,
    /// Pulled on: all of it is hers.
    Hers,
}

pub struct Cloth {
    /// It is the slim one, or the wave (else the hill).
    pub slim: bool,
    pub wave: bool,
    /// How far down its tip is.
    pub tip: f32,
    /// It is on its way by itself; and on the way to the keys where its shoulders are, and their own way.
    way: Option<Glide>,
    back: Option<(f32, Glide)>,
    /// How far it leans, and how fast it is (`belly::Pace`).
    x: Motion,
    more: f32,
    was: f32,
    pub stop: Stop,
    on: bool,
    /// A finger has it.
    held: bool,
    /// Where the last of the keys ends, or of what lies under them.
    base: Motion,
    /// It flows out of a word of hers: where her ring stands in that (its middle, its box).
    from: Option<[f32; 3]>,
}

impl Default for Cloth {
    fn default() -> Self {
        Cloth { slim: false, wave: false, tip: 0.0, way: None, back: None, x: Motion::at(0.0), more: 0.0, was: 0.0, stop: Stop::Up, on: false, held: false, base: Motion::at(236.0), from: None }
    }
}

/// A finger that came down at `y0` has pulled `dy` down: how far down the tip is. It comes out of the edge, is under the finger
/// soon, and stays a finger's width under it.
pub fn pulled(y0: f32, dy: f32) -> f32 {
    dy + (y0.clamp(0.0, 60.0) + 22.0) * smooth(0.0, 80.0, dy)
}
/// What of a hand's speed it goes on with.
fn eased(speed: f32) -> f32 {
    let v = speed.abs();
    speed.signum() * (v.min(EASY) + (v - EASY).max(0.0) * OVER_EASY)
}
fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

/// The line of the wide one at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hangs {
    Hill(Line),
    Wave(Wave),
}
impl Hangs {
    pub fn at(&self, x: f32) -> f32 {
        match self {
            Hangs::Hill(l) => l.at(x),
            Hangs::Wave(w) => w.at(x),
        }
    }
    pub fn tip(&self) -> f32 {
        match self {
            Hangs::Hill(l) => l.tip,
            Hangs::Wave(w) => w.tip,
        }
    }
}
/// The wave: half a cosine from its lowest point to each side of the glass, `high` high. So it is level in its middle and where it ends, and bends the most between the two and there no more than a circle of 113 does; and it is the same
/// wave wherever it is on its way. As it comes out of the edge it runs out into that over `runs`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wave {
    pub tip: f32,
    middle: f32,
    high: f32,
    runs: f32,
}
impl Wave {
    pub fn at(&self, x: f32) -> f32 {
        if self.tip <= 0.0 {
            return 0.0;
        }
        let u = ((x - self.middle) / HALF_W).clamp(-1.0, 1.0);
        smax(self.tip - 0.5 * self.high * (1.0 - (std::f32::consts::PI * u).cos()), 0.0, self.runs).max(0.0)
    }
}

/// The slim one at one moment: its middle and half its width, its head (over the glass) and its lowest point, how softly it hangs on the edge; and its lower end.
///
/// **That is one curve** from the one side to the other: a drop that hangs from two straight sides. Its curvature begins at nothing where a side ends, is most where the side goes over into the belly, gets less, and is a
/// little more again under her ring; nowhere does it jump, and nowhere is there a straight piece (`its_side_goes_over_into_its_belly_in_one_curve` looks at every moment). Before, it was a corner of 43, a flat piece and a
/// hill: "on the slim control the edges at the bottom are weird looking, not smooth" (the owner, 27 December).
///
/// Pulled on the same curve gets a straight piece in its middle, and what is left beside that is its two corners (`flat`, `turn`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sheet {
    pub x: f32,
    pub half: f32,
    pub head: f32,
    pub low: f32,
    pub k: f32,
    /// So far over its lowest point its sides end.
    pub deep: f32,
    /// How softly they do (2: at once, as a circle's; more: from nothing), how full its belly is, and how far beside the middle that hangs (a share of `half`).
    pub bend: f32,
    pub full: f32,
    pub aside: f32,
    /// So much of the way from its lowest place to a side it is straight, and how softly it leaves that (2: as a circle does; more: from nothing).
    pub flat: f32,
    pub turn: f32,
}
impl Sheet {
    /// How far down its lower end is, `u` of the way from its lowest place to a side (of `deep`).
    fn down(&self, u: f32) -> f32 {
        let v = ((u - self.flat) / (1.0 - self.flat)).clamp(0.0, 1.0);
        let w = if self.turn == 2.0 { v * v } else { v.powf(self.turn) };
        (1.0 - w * (1.0 + self.full) / (1.0 + self.full * w)).max(0.0).powf(1.0 / self.bend)
    }
    /// And how wide it is, `v` of the way down it: where on the way to a side its edge is.
    fn wide(&self, v: f32) -> f32 {
        let g = 1.0 - v.clamp(0.0, 1.0).powf(self.bend);
        let w = (g / (1.0 + self.full - self.full * g)).max(0.0);
        self.flat + (1.0 - self.flat) * if self.turn == 2.0 { w.sqrt() } else { w.powf(1.0 / self.turn) }
    }
    /// Where a column is between its lowest place (0) and its sides (1 and -1).
    fn along(&self, x: f32) -> f32 {
        let s = (x - self.x) / self.half;
        s - self.aside * (1.0 - s * s)
    }
    /// The column that is there.
    fn column(&self, u: f32) -> f32 {
        // (`along` the other way round, written so that it is as exact where it hangs all but in the middle)
        let a = self.aside;
        self.x + self.half * 2.0 * (a + u) / ((1.0 + 4.0 * a * (a + u)).max(0.0).sqrt() + 1.0)
    }
    /// How deep it is in a column. (0: it is not there.)
    pub fn at(&self, x: f32) -> f32 {
        if (x - self.x).abs() >= self.half {
            return 0.0;
        }
        self.low - self.deep * (1.0 - self.down(self.along(x).abs()))
    }
}
/// Its lower end for whoever asks in every row how wide it is: a table for each side, by the root of how far that row is over its lowest place. (So it is all but a straight line there; by the row itself it was steepest in its last
/// step, and the edge had a notch of a pixel beside its lowest place, and one where each side ends.)
#[derive(Clone, Copy)]
pub struct Foot {
    pub of: Sheet,
    left: [f32; Foot::STEPS + 2],
    right: [f32; Foot::STEPS + 2],
}
impl Foot {
    const STEPS: usize = 128;
    pub fn new(of: Sheet) -> Self {
        let up = |i: usize| (i as f32 / Self::STEPS as f32).min(1.0);
        let wide: [f32; Self::STEPS + 2] = std::array::from_fn(|i| of.wide(1.0 - up(i) * up(i)));
        Foot { of, left: wide.map(|u| of.column(-u)), right: wide.map(|u| of.column(u)) }
    }
    /// From where to where it goes in a row.
    pub fn ends(&self, y: f32) -> (f32, f32) {
        let t = ((self.of.low - y) / self.of.deep).clamp(0.0, 1.0).sqrt() * Self::STEPS as f32;
        let i = t as usize;
        let at = |side: &[f32; Self::STEPS + 2]| side[i] + (side[i + 1] - side[i]) * (t - i as f32);
        (at(&self.left), at(&self.right))
    }
    /// How far a place is from its outline, under 0 within. `foot`: how deep it is in that column. Along a row it is never more than that far.
    ///
    /// (From a place within a round shape the nearest of its edge is no nearer than the line between what lies beside it and what lies under it; and as near as that where it matters, at the edge.)
    pub fn away(&self, x: f32, y: f32, foot: f32) -> f32 {
        let s = &self.of;
        let side = (x - s.x).abs() - s.half;
        if y <= s.low - s.deep {
            return side;
        }
        if y >= s.low {
            // (beside it there is no corner to be near to: it bent away from there long before. A single dark dot lay there for a picture)
            return if side < 0.0 { y - foot } else { side.hypot(y - s.low + s.deep) };
        }
        let (left, right) = self.ends(y);
        let beside = (x - right).max(left - x);
        if side >= 0.0 {
            return beside;
        }
        let under = y - foot;
        beside * under.abs() / beside.hypot(under).max(1e-6)
    }
}

impl Cloth {
    fn edge(&self) -> &'static Edge {
        match self.from {
            None if self.slim => &SLIM,
            None if self.wave => &WAVE,
            _ => &HILL,
        }
    }
    /// The wide one's form as it is now: pulled on its hill sinks into the straight line it hangs from.
    fn hill(&self) -> Edge {
        let k = 1.0 - self.is_a_page();
        Edge { calm: (HILL.calm.0 * k, HILL.calm.1), pulled: (HILL.pulled.0 * k, HILL.pulled.1), bows: HILL.bows * k, tilt: HILL.tilt * k, ..HILL }
    }
    fn room(&self) -> (f32, f32) {
        ROOM[if self.slim { 1 } else if self.wave { 2 } else { 0 }]
    }
    /// Put away: only what does not change with a pull is kept.
    fn anew(&self) -> Self {
        Cloth { slim: self.slim, wave: self.wave, base: Motion::at(self.base.target), ..Cloth::default() }
    }
    /// It is there: the liquid is not drawn by itself.
    pub fn on(&self) -> bool {
        self.on
    }
    /// Where it stops first: the tip under the keys.
    pub fn first(&self) -> f32 {
        let (over, under) = self.room();
        self.base.value + over + 2.0 * LINE * RING + under
    }
    /// Where the middle of her ring is there.
    pub fn ring_rests(&self) -> f32 {
        self.first() - self.room().1 - LINE * RING
    }
    /// What lies under the keys gets longer or shorter by itself.
    pub fn settles(&self) -> bool {
        self.base.moving()
    }
    pub fn stands_on(&mut self, base: f32) {
        self.base.set(base);
    }
    /// How far down what stands in it goes by now.
    pub fn base(&self) -> f32 {
        self.base.value
    }
    /// What lies under the keys gets longer by so much in this picture (or shorter), in a movement of its own: the edge goes along.
    pub fn goes_along(&mut self, more: f32) {
        self.base.value += more;
        self.base.target += more;
        if self.stop == Stop::Keys && !self.held {
            self.gets_longer(more);
        }
    }
    /// How far down anything of it is: its tip, or where the wide one goes on beside the page's round corners (pulled on it is straight, and lower there than anywhere).
    pub fn lowest(&self) -> f32 {
        if self.on && self.sheet().is_none() { self.tip.max(self.at(0.0)) } else { self.tip }
    }
    /// The wide one's line now.
    pub fn hangs(&self) -> Hangs {
        let b = self.belly();
        if !self.wave || self.from.is_some() {
            return Hangs::Hill(self.hill().line(&b));
        }
        // (pulled on it sinks into the straight line it hangs from, as the hill does)
        let high = WAVE.tongue(self.more) * (1.0 - self.is_a_page());
        Hangs::Wave(Wave { tip: b.tip, middle: HALF_W + b.off, high, runs: WAVE.runs.min(0.8 * b.tip) })
    }
    pub fn belly(&self) -> Belly {
        Belly { tip: self.tip.max(0.0), off: self.x.value, more: self.more }
    }
    /// How deep the black is at a column.
    pub fn at(&self, x: f32) -> f32 {
        match self.sheet() {
            Some(s) => s.at(x),
            None if self.on => self.hangs().at(x),
            None => 0.0,
        }
    }
    /// The slim one as it is now. None: it is the hill, or nothing of it is there.
    pub fn sheet(&self) -> Option<Sheet> {
        if !self.on || !self.slim || self.from.is_some() {
            return None;
        }
        let (t, off) = (self.tip.max(0.0), self.x.value);
        let (comes, page) = (smooth(14.0, 150.0, t), self.is_a_page());
        let half = mix(mix(REST.w, SLIM_HALF, comes), PAGE_HALF, page).min(HALF_W);
        // (at first it is the drop round the camera, a half circle. A hand that goes pulls more of it out)
        let (grows, pull) = (smooth(20.0, 150.0, t), SLIM.pace.pull(self.more) * SLIM.free(t) * smooth(30.0, 130.0, t));
        let deep = mix(mix(REST.w, FOOT.0, grows) + FOOT_PULLED.0 * pull * (1.0 - page), PAGE.0, page);
        let full = (FOOT.2 * grows + FOOT_PULLED.1 * pull) * (1.0 - page);
        let bend = mix(mix(2.0, FOOT.1, smooth(20.0, 60.0, t)), PAGE.1, page);
        let k = mix(mix(REST.k, 34.0, smooth(40.0, 150.0, t)), 8.0, page);
        // (it leaves the straight piece softly before there is much of that)
        let (turn, flat) = (mix(2.0, PAGE.1, smooth(0.0, 0.14, page)), (1.0 - PAGE.0 / HALF_W) * smooth(0.1, 1.0, page));
        let aside = 1.0 - page;
        Some(Sheet { x: HALF_W + 0.3 * off * aside, half, head: -OVER, low: t.max(REST.h), k, deep, bend, full, aside: 0.7 * off * aside / half, flat, turn })
    }
    /// How far it is on its way from what hangs there to a page, 0 to 1. (What flows out of a word has no keys on its way.)
    fn is_a_page(&self) -> f32 {
        if self.from.is_some() {
            return 0.0;
        }
        smooth(self.first(), self.first() + TURNS, self.tip)
    }
    /// A finger takes hold of the edge.
    pub fn begins(&mut self) {
        *self = Cloth { on: true, held: true, ..self.anew() };
    }
    /// A word of hers is touched, or pulled, her ring beside it: there are no keys on the way.
    pub fn pours(&mut self, ring: [f32; 3]) {
        *self = Cloth { on: true, from: Some(ring), ..self.anew() };
    }
    /// The finger that has it: the tip goes with it, one to one. `t`: how far down that would be, `dx`: how far beside the middle the finger is.
    pub fn follows(&mut self, t: f32, dx: f32) {
        (self.held, self.way, self.back) = (true, None, None);
        self.tip = t.max(0.0);
        self.x.aim(self.edge().lean(dx));
    }
    /// It goes there by itself, with the speed it has.
    pub fn goes(&mut self, stop: Stop, speed: f32, at_once: bool) {
        let (held, speed) = (self.held, if self.held { eased(speed) } else { self.way.map_or(eased(speed), |w| w.speed) });
        self.stop = stop;
        self.on |= stop != Stop::Up;
        self.held = false;
        let (to, quick) = match stop {
            Stop::Up => (-PAST, CLOSES),
            Stop::Keys => (self.first(), TO_KEYS),
            Stop::Field => (crate::find::HEAD.min(self.first()), CLOSES),
            Stop::Hers => (HERS + PAST_HERS, TO_HER),
        };
        if at_once {
            self.tip = if stop == Stop::Hers { HERS } else { to.max(0.0) };
            self.x.set(0.0);
            (self.way, self.back, self.more, self.was, self.on) = (None, None, 0.0, self.tip, stop != Stop::Up);
            return;
        }
        // (caught by itself on another way it goes on from there, its push too)
        let push = self.way.filter(|_| !held).map_or(0.0, |w| w.push);
        self.back = (stop == Stop::Keys).then(|| {
            let e = self.edge();
            let at = self.back.map_or(self.tip - e.tongue(self.more) * (1.0 - self.is_a_page()), |b| b.0);
            let (speed, push) = self.back.map_or((speed, push), |b| (b.1.speed, b.1.push));
            (at, Glide::new(at, to - e.calm.0, speed, push, quick))
        });
        let speed = if stop == Stop::Keys && self.tip > to - 24.0 { speed.min(RUNS_ON) } else { speed };
        self.way = Some(Glide::new(self.tip, to, speed, push, quick));
        self.x.aim(0.0);
    }
    /// What lies under the keys got more or less.
    pub fn fits(&mut self, base: f32, at_once: bool) {
        if self.base.target == base {
            return;
        }
        if self.stop != Stop::Keys || self.held {
            return self.base.set(base);
        }
        self.base.aim(base);
        if at_once {
            let more = base - self.base.value;
            self.base.set(base);
            self.gets_longer(more);
        }
    }
    /// All of it goes along with what lies in it, wherever it is on a way of its own.
    fn gets_longer(&mut self, more: f32) {
        self.tip += more;
        self.was += more;
        if let Some(way) = &mut self.way {
            way.to += more;
        } else if !self.base.moving() {
            (self.tip, self.was) = (self.first(), self.first());
        }
        if let Some((at, way)) = &mut self.back {
            *at += more;
            way.to += more;
        }
    }

    pub fn step(&mut self, dt: f32) {
        if !self.on {
            return;
        }
        if self.base.moving() {
            let was = self.base.value;
            self.base.step_evenly(dt, &CLOSES_UP, crate::liquid::PACE);
            if self.stop == Stop::Keys && !self.held {
                self.gets_longer(self.base.value - was);
            }
        }
        if let Some(way) = &mut self.way {
            self.tip = way.step(self.tip, dt);
            let mut there = way.over(self.tip);
            if let Some((at, way)) = &mut self.back {
                *at = way.step(*at, dt);
                there &= way.over(*at);
            }
            if there {
                (self.tip, self.way, self.back) = (way.to, None, None);
            }
        }
        if self.x.moving() {
            self.x.step(dt, &LEANS, 0.02);
        }
        // (its own speed, however it came to it)
        let speed = (self.tip - self.was) / dt.max(0.001);
        self.was = self.tip;
        let e = self.edge();
        self.more = match self.back {
            // (as much of a tongue as there would be if it hung there already)
            Some((at, _)) => e.more_of((self.tip - at) / (1.0 - self.is_a_page()).max(0.05)),
            None if self.stop == Stop::Keys && !self.held => 0.0,
            None => e.pace.follows(self.more, speed, dt, self.held),
        };
        match self.stop {
            // (up again only the drop is left, and that is not drawn here)
            Stop::Up if !self.held && self.tip <= 0.3 => *self = self.anew(),
            // (all of the glass is under it: how it would settle is not to be seen)
            Stop::Hers if !self.held && self.all() => {
                self.tip = self.tip.max(HERS);
                (self.was, self.more, self.way) = (self.tip, 0.0, None);
            }
            _ => {}
        }
    }
    pub fn moving(&self) -> bool {
        self.on && (self.way.is_some() || self.x.moving() || self.more > 0.0 || self.base.moving())
    }
    /// It flows out of a word of hers.
    pub fn poured(&self) -> bool {
        self.on && self.from.is_some()
    }
    /// All of the glass is under it, and there is nothing in the black any more. (Its corners are out of sight by then.)
    pub fn all(&self) -> bool {
        match self.sheet() {
            Some(s) => s.at(0.25).min(s.at(2.0 * HALF_W - 0.25)) >= HILL.depth,
            None if self.wave && self.from.is_none() => self.on && self.at(0.25).min(self.at(2.0 * HALF_W - 0.25)) >= HILL.depth - 0.5,
            None => self.on && self.hill().ends(&self.belly()) >= HILL.depth - 0.5,
        }
    }

    /// How far down it is, 0 to 1: how much of the page's light it takes.
    pub fn depth(&self) -> f32 {
        if self.on { smooth(30.0, self.first(), self.tip) } else { 0.0 }
    }
    /// How far it is on its way from the first stop to all of it.
    fn on_her_way(&self) -> f32 {
        ((self.tip - self.first()) / (HERS - self.first())).clamp(0.0, 1.0)
    }
    /// How clear what stands in it is, 0 to 1, and as much of its light it has: all of it together, with how far it is pulled; and it goes the same way on the way to Violet.
    pub fn clear(&self) -> f32 {
        if !self.on || self.from.is_some() {
            return 0.0;
        }
        smooth(CLEARS.0 * self.first(), CLEARS.1 * self.first(), self.tip) * (1.0 - smooth(GOES.0, GOES.1, self.on_her_way()))
    }
    /// It is on its way to the keys, or back: what stands in it is out of focus, or is soon.
    pub fn soft(&self) -> bool {
        self.on && self.from.is_none() && self.tip < CLEARS.1 * self.first()
    }
    /// Her ring: its middle, its box, how much of it is there. It lies in its place like all the rest, and goes with the hand that pulls it on; in a word it stands where it stands.
    pub fn ring(&self) -> (f32, f32, f32, f32) {
        if let Some([x, y, size]) = self.from {
            return (x, y, size, 1.0 - smooth(WORD_GOES.0, WORD_GOES.1, self.tip));
        }
        let (far, under) = (self.tip - self.first(), self.room().1);
        let (x, y) = (HALF_W, self.first() - under - LINE * RING + far.max(0.0));
        // (all of it, from where the edge first comes to it: what of it is seen is the edge's to say, draw.rs `lights`)
        let there = if self.on && self.tip > y - LINE * RING { 1.0 - smooth(RING_GOES.0, RING_GOES.1, far) } else { 0.0 };
        (x, y, RING, there)
    }

    /// It is lower than all that hangs from the edge by itself, everywhere: then it is all there is to be seen (liquid.rs `Rows::of`).
    pub fn clears(&self, s: &Shape) -> bool {
        if self.sheet().is_some() {
            return false;
        }
        let line = self.hangs();
        [s.x - s.w, s.x, s.x + s.w].iter().all(|x| line.at(*x) > s.h + s.k + 6.0)
    }

    /// How far in from its sides a column is (device pixels), where it has sides: the slim one.
    pub fn sides(&self) -> Option<impl Fn(f32) -> f32> {
        let s = self.sheet()?;
        Some(move |x: f32| (2.0 * (s.half - (x - s.x).abs())).max(0.0))
    }

    /// The line itself: how deep the black is at every column of the glass (its middle, in points), and how much of a depth is a distance
    /// there.
    pub fn line(&self, out: &mut Vec<(f32, f32)>) {
        out.clear();
        if let Some(s) = self.sheet() {
            out.extend((0..720).map(|i| (s.at((i as f32 + 0.5) / 2.0), 1.0)));
            for i in 1..719 {
                let (a, b) = (out[i - 1].0, out[i + 1].0);
                if a > 0.0 && b > 0.0 {
                    out[i].1 = 1.0 / (1.0 + (b - a) * (b - a)).sqrt();
                }
            }
            return;
        }
        let line = self.hangs();
        out.extend((0..720).map(|i| (line.at((i as f32 + 0.5) / 2.0), 1.0)));
        for i in 0..720 {
            let (a, b) = (i.max(1) - 1, (i + 1).min(719));
            let slope = (out[b].0 - out[a].0) / ((b - a) as f32 / 2.0);
            out[i].1 = 1.0 / (1.0 + slope * slope).sqrt();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f32 = 1.0 / 60.0;
    /// What `hangAt21` says: how far down, half its width, and how it is joined to the edge. (Its lower end is another one since, `Sheet`, and its first stop 12 further down: from there on all of it is.)
    const SLIM_AT: [(f32, f32, f32); 8] = [(60.00, 50.03, 23.05), (90.00, 93.44, 27.18), (140.00, 146.92, 33.72), (200.00, 149.00, 34.00), (324.32, 149.00, 34.00), (420.32, 180.00, 8.00), (506.32, 180.00, 8.00), (712.00, 180.00, 8.00)];
    fn at(c: &Cloth) -> Vec<f32> {
        let mut l = Vec::new();
        c.line(&mut l);
        l.into_iter().map(|p| p.0).collect()
    }
    /// One liquid: from its head it only rises, to both shoulders, and has no corner but the page's own round ones at the glass's sides.
    fn is_one_liquid(c: &Cloth, when: &str) {
        let l = at(c);
        let low = (112..608).max_by(|a, b| l[*a].total_cmp(&l[*b])).unwrap_or(0);
        for i in 112..608 {
            let up = if i <= low { l[i] - l[i - 1] } else { l[i - 1] - l[i] };
            assert!(up > -0.07, "{when}: it turns round at column {i}: {} {}", l[i - 1], l[i]);
        }
        if c.tip > 60.0 {
            assert!((l[low] - c.tip).abs() < 0.3 && (low as f32 / 2.0 - HALF_W).abs() < 26.0, "{when}: its tip is {} at {low}", l[low]);
            for i in 112..608 {
                assert!((l[i + 1] - 2.0 * l[i] + l[i - 1]).abs() < 0.03, "{when}: a corner at {i}");
            }
        }
    }

    /// Pulled at any place of the edge, slow or fast, let go and caught again, up and all the way down: one soft arc at every moment, near
    /// the middle, that never jumps; and up it stands as it stood at the same place on the way down.
    #[test]
    fn it_is_one_liquid_all_the_way() {
        for (x, per_frame) in [(180.0, 4.0), (24.0, 2.0), (336.0, 22.0)] {
            let mut c = Cloth::default();
            c.begins();
            let (mut dy, mut was, mut down, mut let_go) = (0.0, at(&c), Vec::new(), 0);
            for n in 0..420 {
                match n {
                    _ if dy < c.first() - 30.0 && n < 200 => {
                        dy += per_frame;
                        c.follows(pulled(8.0, dy), x - 180.0);
                    }
                    n if c.held => {
                        assert!(n < 200);
                        let_go = n - 1;
                        c.goes(Stop::Keys, per_frame * 60.0, false);
                    }
                    280 => c.goes(Stop::Up, -900.0, false),
                    _ => {}
                }
                c.step(FRAME);
                let when = format!("from {x}, {per_frame} a frame, frame {n}, tip {}", c.tip);
                is_one_liquid(&c, &when);
                let now = at(&c);
                let most = now[8..712].iter().zip(&was[8..712]).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
                assert!(most < 60.0, "{when}: it jumps by {most}");
                if n < 280 { down.push(c.tip) }
                was = now;
            }
            assert!(!c.on() && down[let_go..].iter().all(|t| *t <= down[let_go].max(c.first()) + 15.0), "it hardly goes past its place, and up again only the drop is left: {} {:?}", down[let_go], &down[let_go..let_go + 20]);
        }
    }

    /// It is over when nothing of it is seen any more: no thin line that creeps along the glass's edge. And it takes its time: "still feels very fast and hectic".
    #[test]
    fn it_ends_without_creeping_and_takes_its_time() {
        for slim in [false, true] {
            let mut c = Cloth { slim, ..Cloth::default() };
            c.goes(Stop::Keys, 0.0, true);
            c.goes(Stop::Up, 0.0, false);
            let (mut frames, mut thin) = (0, 0);
            while c.on() {
                thin += usize::from(c.tip < 6.0);
                frames += 1;
                c.step(FRAME);
                assert!(frames < 200);
            }
            assert!((24..38).contains(&frames) && thin <= 4, "{frames} frames, {thin} of them a thin line");
            c.goes(Stop::Keys, 0.0, true);
            c.goes(Stop::Hers, 0.0, false);
            let mut frames = 0;
            while !c.all() {
                frames += 1;
                c.step(FRAME);
                assert!(frames < 70);
            }
            assert!((28..52).contains(&frames), "{frames}");
            for _ in 0..30 {
                c.step(FRAME);
            }
            assert!(!c.moving() && c.all(), "all of the glass, and at rest");
            // thrown, it is as calm as by itself
            for speed in [0.0, 900.0, 2600.0] {
                c = Cloth { slim, ..Cloth::default() };
                c.begins();
                c.follows(120.0, 0.0);
                c.step(FRAME);
                c.goes(Stop::Keys, speed, false);
                let mut frames = 0;
                while (c.tip - c.first()).abs() > 2.0 {
                    frames += 1;
                    c.step(FRAME);
                    assert!(frames < 200);
                }
                assert!((24..56).contains(&frames), "let go at {speed}: {frames} frames");
            }
        }
    }

    /// At the first stop: her ring lies in the belly, in the middle, with room over it and under it; and what stands in it is as far from
    /// the page's edge, all along it, as it is from the glass's sides.
    #[test]
    fn there_is_room_round_what_stands_in_it() {
        for slim in [false, true] {
            let mut c = Cloth { slim, ..Cloth::default() };
            c.stands_on(236.0);
            c.goes(Stop::Keys, 0.0, true);
            let (x, y, size, there) = c.ring();
            assert_eq!((x, size, there), (180.0, RING, 1.0));
            let (over, under) = c.room();
            let line = LINE * size;
            assert!((y - line - 236.0 - over).abs() < 0.01 && (c.tip - y - line - under).abs() < 0.01);
            assert_eq!(c.clear(), 1.0);
            if !slim {
                let least = (0..=154).map(|i| c.at(26.0 + 2.0 * i as f32) - 236.0).fold(f32::MAX, f32::min);
                assert!((25.0..29.0).contains(&least), "{least} under the last line");
            }
        }
    }

    /// The wave is number 436 of the canvas (`wave16`): half a cosine, 58 high, from its lowest point to each side, from the glass's one side to its other, the same on both, and wherever it is on its way the same wave. It has no corner
    /// and nowhere a straight piece but where it is level. What stands in it has as much room to it as to the hill. Pulled on to Violet it is one straight line, and all of the glass in the end.
    #[test]
    fn the_wave_is_one_wave_from_side_to_side() {
        let mut c = Cloth { wave: true, ..Cloth::default() };
        c.stands_on(236.0);
        c.goes(Stop::Keys, 0.0, true);
        let line = at(&c);
        for (i, y) in line.iter().enumerate() {
            let u = ((i as f32 + 0.5) / 2.0 - 180.0).abs() / 180.0;
            assert!((c.tip - 58.0 * (1.0 - (std::f32::consts::PI * u).cos()) / 2.0 - y).abs() < 0.05, "at {i}: {y}");
            assert!((y - line[719 - i]).abs() < 0.01 && (i == 0 || i == 719 || (line[i + 1] - 2.0 * y + line[i - 1]).abs() < 0.0023), "at {i}");
        }
        let least = (0..=154).map(|i| c.at(26.0 + 2.0 * i as f32) - 236.0).fold(f32::MAX, f32::min);
        assert!((25.0..29.0).contains(&least), "{least} under the last line");
        // (calm it is the same one higher up, too: only out of the edge it comes softly)
        c.goes(Stop::Up, 0.0, false);
        c.tip = 200.0;
        let higher = at(&c);
        assert!(line.iter().zip(&higher).all(|(a, b)| (a - b - (line[360] - higher[360])).abs() < 0.05));
        c.goes(Stop::Keys, 0.0, true);
        c.goes(Stop::Hers, 0.0, false);
        while !c.all() {
            c.step(FRAME);
            let l = at(&c);
            assert!(c.tip < c.first() + TURNS || l.iter().all(|y| (y - l[360]).abs() < 0.05), "a straight line at {}", c.tip);
        }
        (0..30).for_each(|_| c.step(FRAME));
        assert!(!c.moving() && c.all());
    }

    /// Pulled at any place of the edge, slow or fast, held or let go, and thrown up again: her ring lies still, and is all there is of it from the moment the edge comes to it, never pale; what else stands
    /// there comes once, with the way, is clear before the edge is at rest, and goes the way it came.
    #[test]
    fn what_stands_in_it_lies_still() {
        for slim in [false, true] {
            for x in [8.0f32, 58.0, 180.0, 250.0, 352.0] {
                for per_frame in [2.0f32, 6.0, 14.0, 34.0] {
                    let mut c = Cloth { slim, ..Cloth::default() };
                    c.stands_on(236.0);
                    c.begins();
                    let (mut t, mut was, mut seen, mut clear) = (0.0f32, 0.0f32, false, false);
                    for n in 0..400 {
                        if t < c.first() - 4.0 && n < 300 {
                            t += per_frame;
                            c.follows(t, x - 180.0);
                        } else if c.held {
                            c.goes(Stop::Keys, per_frame * 60.0, false);
                        } else if n == 330 {
                            c.goes(Stop::Up, -1800.0, false);
                        }
                        c.step(FRAME);
                        if !c.on() {
                            break;
                        }
                        let when = format!("slim {slim}, from {x}, {per_frame} a frame, frame {n}, tip {}", c.tip);
                        let (rx, ry, size, there) = c.ring();
                        let place = c.first() - c.room().1 - LINE * RING;
                        assert!((ry - place - (c.tip - c.first()).max(0.0)).abs() < 0.01 && size == RING && (rx - 180.0).abs() < 14.0, "{when}: her ring lies in its place");
                        assert!(there == if c.tip > ry - LINE * RING { 1.0 } else { 0.0 } || c.tip > c.first() + RING_GOES.0, "{when}: her ring is pale, {there}");
                        let now = c.clear();
                        if n < 330 {
                            assert!(now >= was - 1e-3 || c.tip > c.first(), "{when}: it goes again, {now} after {was}");
                            assert!((now == 1.0) == (c.tip >= CLEARS.1 * c.first()) || c.tip > c.first(), "{when}: {now}");
                        } else {
                            assert!(now <= was + 1e-3, "{when}: it comes again, {now} after {was}");
                        }
                        assert!((now - was).abs() < 0.5 && (now == 0.0 || c.tip > CLEARS.0 * c.first()), "{when}: {now} after {was}");
                        (seen, clear) = (seen || there == 1.0, clear || now == 1.0);
                        was = now;
                    }
                    assert!(seen && clear, "all of it is there in the end");
                }
            }
        }
    }

    /// Pulled on to Violet it goes out on the way, and her ring too, which goes with the hand: by the time all of it is hers there is nothing in the black.
    #[test]
    fn on_the_way_to_her_it_goes_out() {
        for slim in [false, true] {
            let mut c = Cloth { slim, ..Cloth::default() };
            c.stands_on(236.0);
            c.goes(Stop::Keys, 0.0, true);
            c.goes(Stop::Hers, 0.0, false);
            let (mut was, mut frames) = ((1.0, 1.0), 0);
            while !c.all() {
                c.step(FRAME);
                frames += 1;
                assert!(frames < 200);
                let (there, (x, y, size, seen)) = (c.clear(), c.ring());
                assert!(x == 180.0 && size == RING && (y - (c.tip - c.room().1 - LINE * RING)).abs() < 0.01);
                assert!(there <= was.0 && seen <= was.1 && was.0 - there < 0.3 && was.1 - seen < 0.3, "{there} {seen} after {was:?}");
                was = (there, seen);
            }
            assert_eq!(was, (0.0, 0.0));
        }
    }

    /// Let go, or touched, it never jerks: from one frame to the next its step changes by a little, from the first to the last, whatever the
    /// finger did; and it goes past nothing.
    #[test]
    fn it_never_jerks() {
        for (from, stop, speed) in [(0.0, Stop::Hers, 0.0), (322.0, Stop::Hers, 0.0), (420.0, Stop::Hers, 1600.0), (180.0, Stop::Keys, 900.0), (300.0, Stop::Keys, 2400.0), (400.0, Stop::Keys, -300.0), (322.0, Stop::Up, 0.0), (250.0, Stop::Up, -2200.0), (640.0, Stop::Up, -700.0)] {
            let mut c = Cloth::default();
            c.begins();
            c.tip = from;
            c.was = from;
            c.goes(stop, speed, false);
            let to = match stop { Stop::Up => 0.0, Stop::Keys => c.first(), Stop::Field => crate::find::HEAD, Stop::Hers => HERS };
            let (mut tip, mut step, mut frames) = (c.tip, c.way.unwrap().speed * FRAME, 0);
            while c.moving() && frames < 130 {
                c.step(FRAME);
                frames += 1;
                // (all of the glass is under it: nothing more of its line is seen)
                if !c.on() || c.all() {
                    break;
                }
                let now = c.tip - tip;
                assert!((now - step).abs() < 6.5 + 0.12 * speed.abs() * FRAME, "{from} to {stop:?} at {speed}, frame {frames}: a step of {now} after one of {step}");
                assert!(if to > from { c.tip <= to + PAST_HERS && (stop == Stop::Hers || c.tip <= to + 0.05) } else { c.tip >= to - 0.05 }, "{from} to {stop:?} at {speed}: it goes past its place, {}", c.tip);
                (tip, step) = (c.tip, now);
            }
            // (with the time it takes to settle)
            assert!(frames < 128, "{from} to {stop:?}: {frames} frames");
        }
    }

    /// One way from the edge to Violet: nothing on it holds the finger, or lets go of it.
    #[test]
    fn it_goes_with_the_finger() {
        let mut c = Cloth::default();
        c.begins();
        let mut was = 0.0;
        for dy in 0..700 {
            let t = pulled(12.0, dy as f32);
            c.follows(t, 0.0);
            c.step(FRAME);
            let step = c.tip - was;
            assert!((0.99..1.7).contains(&step) || dy == 0, "{dy}: it goes {step} for one");
            assert!(dy < 82 || (step - 1.0).abs() < 0.01 && t == c.tip);
            was = c.tip;
        }
    }

    /// A word that is touched flows open: it begins as the word and only gets more; the ring beside the word stays where it is and goes out. With the slim one too: the black comes
    /// out of the glass's edge there, from side to side.
    #[test]
    fn a_word_of_hers_flows_open() {
        for slim in [false, true] {
            let mut c = Cloth { slim, ..Cloth::default() };
            c.pours([292.0, 21.8, 30.0]);
            assert_eq!(c.ring(), (292.0, 21.8, 30.0, 1.0));
            let first = at(&c);
            assert!(first.iter().all(|y| *y == 0.0));
            c.goes(Stop::Hers, 0.0, false);
            let (mut was, mut seen, mut frames) = (first, 1.0, 0);
            while !c.all() {
                c.step(FRAME);
                frames += 1;
                assert!(frames < 200);
                let now = at(&c);
                assert!(was.iter().zip(&now).all(|(a, b)| *b >= a.min(HILL.depth) - 0.05), "it only gets more");
                assert_eq!(c.clear(), 0.0);
                let r = c.ring();
                assert!((r.0, r.1, r.2) == (292.0, 21.8, 30.0) && r.3 <= seen, "{r:?}");
                (was, seen) = (now, r.3);
            }
            assert_eq!(seen, 0.0);
        }
    }

    /// The slim one as the canvas draws it (v21/top21.js `hangAt21`): out of the drop, 31 of the page free at its sides at the keys, and all of the glass in the end; no measure of it ever jumps.
    #[test]
    fn the_slim_one_grows_out_of_the_drop_and_becomes_all_of_the_glass() {
        let mut c = Cloth { slim: true, ..Cloth::default() };
        c.stands_on(236.0);
        assert!((c.first() - 324.32).abs() < 0.01);
        c.begins();
        for (t, half, k) in SLIM_AT {
            c.follows(t, 0.0);
            let s = c.sheet().unwrap();
            for (name, is, want) in [("half", s.half, half), ("k", s.k, k)] {
                assert!((is - want).abs() < 0.3, "{t}: {name} {is}, drawn {want}");
            }
        }
        c.follows(0.0, 0.0);
        let s = c.sheet().unwrap();
        assert!((s.half, s.low, s.k, s.deep, s.bend, s.full) == (REST.w, REST.h, REST.k, REST.r, 2.0, 0.0), "at first it is the drop round the camera: {s:?}");
        let mut was = s;
        for t in 0..=(HERS as i32 * 2) {
            c.follows(t as f32 / 2.0, 0.0);
            let s = c.sheet().unwrap();
            for (a, b) in [(was.half, s.half), (was.deep, s.deep), (was.k, s.k), (was.low, s.low), (20.0 * was.bend, 20.0 * s.bend), (20.0 * was.full, 20.0 * s.full)] {
                assert!((a - b).abs() < 1.3, "{t}: from {was:?} to {s:?}");
            }
            was = s;
        }
        assert!(c.all());
        // at the keys the page is free on both sides, as wide as it was in 391
        c.goes(Stop::Keys, 0.0, true);
        let s = c.sheet().unwrap();
        assert_eq!((s.x - s.half, 360.0 - s.x - s.half), (31.0, 31.0));
    }

    /// Pulled on to Violet it comes down as a page does, the slim one and the wide one ("I don't like the big arch, it doesn't look neat and smooth", the owner, 27 December, late; and of the tongue that hung under the hand
    /// after that: "I don't like the bottom edge of the agent, this round thing", 28 December): soon its lower end is one straight line from side to side, under a hand that goes slowly or fast and far at the side, held still and
    /// let go of, until all of the glass is hers. The slim one has the glass's own round corners there. Up it stands as it stood there on the way down.
    #[test]
    fn pulled_on_it_comes_down_as_a_page() {
        for slim in [true, false] {
            let begin = || {
                let mut c = Cloth { slim, ..Cloth::default() };
                c.stands_on(260.0);
                c.goes(Stop::Keys, 0.0, true);
                c
            };
            let first = begin().first();
            let straight = |c: &Cloth, when: &str| {
                let line: Vec<f32> = (56..=304).map(|x| c.at(x as f32)).collect();
                assert!(line.iter().all(|y| (y - c.tip).abs() < 0.3), "slim {slim}, {when}: {} down it goes from {:?} to {:?}", c.tip, line.iter().copied().reduce(f32::min), line.iter().copied().reduce(f32::max));
            };
            // (the glass's own corner, on its own curve)
            let corner = PAGE.0;
            let round = |x: f32| corner * (1.0 - (1.0 - ((corner - x) / corner).clamp(0.0, 1.0).powf(PAGE.1)).powf(1.0 / PAGE.1));
            let (mut c, mut before) = (begin(), Vec::new());
            let all = |c: &mut Cloth, t: f32| {
                c.follows(t, 0.0);
                (c.more, c.x) = (0.0, Motion::at(0.0));
                at(c)
            };
            for t in first as i32..HERS as i32 {
                before.push(all(&mut c, t as f32));
                if t as f32 >= first + TURNS {
                    straight(&c, "calm");
                    if let Some(s) = c.sheet() {
                        assert_eq!((s.x, s.half), (HALF_W, HALF_W), "its sides are the glass's");
                        for x in 1..360 {
                            let (x, want) = (x as f32, s.low - round((x as f32).min(360.0 - x as f32)));
                            assert!((s.at(x) - want).abs() < 0.12, "{t} at {x}: {} for {want}", s.at(x));
                        }
                    }
                }
            }
            for t in (first as i32..HERS as i32).rev() {
                assert!(all(&mut c, t as f32) == before[(t - first as i32) as usize], "up is down backwards");
            }
            for (per_frame, dx) in [(2.0f32, 0.0f32), (6.0, 120.0), (12.0, -150.0), (24.0, 40.0)] {
                for holds in [0, 30] {
                    let mut c = begin();
                    let (mut t, when) = (first, format!("{per_frame} a frame, {dx} beside, held for {holds}"));
                    while t < 520.0 {
                        t += per_frame;
                        c.follows(t, dx);
                        c.step(FRAME);
                        if t > first + TURNS {
                            straight(&c, &when);
                        }
                        assert_eq!(c.ring().0, HALF_W, "her ring stays in the middle of it");
                    }
                    for _ in 0..holds {
                        c.follows(t, dx);
                        c.step(FRAME);
                        straight(&c, &when);
                    }
                    c.goes(Stop::Hers, if holds > 0 { 0.0 } else { per_frame / FRAME }, false);
                    let (mut last, mut frames) = (c.tip, 0);
                    while !c.all() {
                        c.step(FRAME);
                        frames += 1;
                        assert!(c.tip >= last && frames < 60, "{when}: {frames}");
                        straight(&c, &when);
                        last = c.tip;
                    }
                }
            }
            // pushed back to the keys it hangs there as it did, and nothing of its line jumps on the way (between the slim one's sides, which come in again)
            let mut c = begin();
            let rests = at(&c);
            c.follows(first + 160.0, 0.0);
            c.step(FRAME);
            c.goes(Stop::Keys, -300.0, false);
            let mut was = at(&c);
            for i in 0..90 {
                c.step(FRAME);
                let now = at(&c);
                let most = was[80..640].iter().zip(&now[80..640]).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
                assert!(most < 22.0, "slim {slim}, back, picture {i}: a part of it goes {most} at once");
                was = now;
            }
            assert!(was.iter().zip(&rests).all(|(a, b)| (a - b).abs() < 0.2), "slim {slim}: it hangs as it did");
        }
    }

    /// Its outline from the one side to the other, a point for each point of its length.
    fn outline(s: &Sheet) -> Vec<(f64, f64)> {
        // (near a side by how far down it is, near its lowest place by how far beside that)
        let on = |x: f32, down: f32| (f64::from(x), f64::from(s.low - s.deep * (1.0 - down)));
        let at = |a: f64| on(s.column(a.cos() as f32), s.down(a.cos().abs() as f32));
        let mut fine: Vec<(f64, f64)> = (0..=1000).map(|i| i as f32 / 1250.0).map(|v| on(s.column(s.wide(v)), v)).collect();
        let (from, to) = (f64::from(s.wide(0.8)).acos(), std::f64::consts::PI - f64::from(s.wide(0.8)).acos());
        fine.extend((1..2000).map(|i| at(from + (to - from) * i as f64 / 2000.0)));
        fine.extend((0..=1000).rev().map(|i| i as f32 / 1250.0).map(|v| on(s.column(-s.wide(v)), v)));
        let (mut out, mut far, mut next) = (vec![fine[0]], 0.0, 1.0);
        for w in fine.windows(2) {
            let long = (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1);
            while far + long >= next {
                let k = (next - far) / long;
                out.push((w[0].0 + (w[1].0 - w[0].0) * k, w[0].1 + (w[1].1 - w[0].1) * k));
                next += 1.0;
            }
            far += long;
        }
        out
    }
    /// How much an outline turns at each of its points (1 / its round there, in points).
    fn turns(l: &[(f64, f64)]) -> Vec<f64> {
        let way: Vec<f64> = l.windows(2).map(|w| (w[1].1 - w[0].1).atan2(w[1].0 - w[0].0)).collect();
        way.windows(2).map(|w| (w[1] - w[0] + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI).collect()
    }

    /// "On the slim control the edges at the bottom are weird looking, not smooth" (the owner, 27 December): each side came down, turned in a tight corner, ran flat, and then began a belly. Now one curve goes from side
    /// to side, at rest and at every moment on the way down and up, whatever the hand does: it always turns the same way, begins to turn at nothing where a side ends, and how much it turns never jumps. And so it is all the way on
    /// to Violet. (TOPEDGE_CURVES=DIR writes it down, for a graph.)
    #[test]
    fn its_side_goes_over_into_its_belly_in_one_curve() {
        let dir = std::env::var("TOPEDGE_CURVES").ok();
        let mut c = Cloth { slim: true, ..Cloth::default() };
        c.stands_on(260.0);
        c.begins();
        let mut looked = 0;
        for t in (60..=860).step_by(4) {
            for (more, off) in [(0.0, 0.0), (3.2, 0.0), (14.0, 14.0), (6.0, -14.0)] {
                c.follows(t as f32, 0.0);
                (c.more, c.x) = (more, Motion::at(off));
                let s = c.sheet().unwrap();
                let (when, l) = (format!("{t} down, {more} fast, {off} beside: {s:?}"), outline(&s));
                let k = turns(&l);
                let most = k.iter().fold(0.0f64, |a, b| a.max(*b));
                assert!(k.iter().all(|k| *k > -1e-3), "{when}: it turns the other way, {:?}", k.iter().fold(0.0f64, |a, b| a.min(*b)));
                // (nowhere tighter than half as round as it is large)
                assert!(most < 2.5 / f64::from(s.deep.min(s.half)) && k[0] < 0.12 * most + 0.002 && k[k.len() - 1] < 0.12 * most + 0.002, "{when}: it begins to turn at once, {} of {most}", k[0]);
                let at = (0..k.len() - 1).max_by(|a, b| (k[a + 1] - k[*a]).abs().total_cmp(&(k[b + 1] - k[*b]).abs())).unwrap();
                let jump = (k[at + 1] - k[at]).abs();
                assert!(jump < 0.12 * most, "{when}: how much it turns jumps by {jump} of {most}, at {:?}: {:.5?}", l[at + 1], &k[at.saturating_sub(4)..(at + 6).min(k.len())]);
                // (from where it turns most to its lowest place: nowhere straight)
                if t >= 150 && t <= 336 {
                    let at = (0..k.len() / 2).max_by(|a, b| k[*a].total_cmp(&k[*b])).unwrap();
                    let least = k[at..k.len() - at].iter().fold(f64::MAX, |a, b| a.min(*b));
                    assert!(least > 1.0 / 400.0, "{when}: a straight piece, {least}");
                }
                looked += 1;
                if let Some(dir) = dir.as_ref().filter(|_| off == 0.0) {
                    let text: String = l.iter().zip(&k).map(|(p, k)| format!("{:.3} {:.3} {:.6}\n", p.0, p.1, k)).collect();
                    std::fs::write(format!("{dir}/slim-{t:03}-{more}.txt"), text).unwrap();
                }
            }
        }
        assert!(looked > 400);
        // what stands in it has room all along the bend: the last row, or the last box, with none of them, and with five
        for tiles in 0..=5 {
            let plan = crate::panel::plan(true);
            c.stands_on(plan.base(tiles as f32));
            c.goes(Stop::Keys, 0.0, true);
            let l = outline(&c.sheet().unwrap());
            // (the round sign at the row's left, the figure's corner at its right; or a box's own corners)
            let (left, right) = if tiles == 0 { ((plan.x + 10.0, plan.lines[1].unwrap(), 10.0), (plan.x + plan.w, plan.lines[1].unwrap() + 6.0, 0.0)) } else { ((plan.x + 27.0, plan.base(tiles as f32) - 27.0, 27.0), (plan.x + plan.w - 27.0, plan.base(tiles as f32) - 27.0, 27.0)) };
            for (x, y, r) in [left, right] {
                let least = l.iter().map(|p| (p.0 - f64::from(x)).hypot(p.1 - f64::from(y)) - f64::from(r)).fold(f64::MAX, f64::min);
                assert!((12.0..19.0).contains(&least), "{tiles} boxes: {least} round what stands at {x} {y}");
            }
        }
    }
}
