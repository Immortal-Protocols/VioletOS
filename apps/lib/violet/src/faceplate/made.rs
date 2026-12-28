//! What one sees while Violet makes something, or fetches it. An app is her ring, which closes as far as the work is (`made/closes.rs`); or, for whoever put that on in the OS Store, a hand-drawn flower that grows, or a blossom that opens (`made/plant.rs`, `flower.rs`), or her dots, which make its tile (`Dust`).
//! (The owner, 28 December: "I don't want the flower as the base, the flower will be in the OS Store, but as the base our well designed, not wobbly ring for all the screens where you used the flower".) Which of them it is is asked
//! in here and nowhere else (`flower`, `dots`), so whoever shows an app that is made shows the right one. The phone's own system, or a change of it, and what is only fetched are her ring, which goes over into the outline of what it will be (the table in ring.rs,
//! "makes", "fetches", "is done", "failed"); that is told here.
//!
//! (27 December, the owner, of the dots: "good idea that the dots of the ring form something", of the phone they make: "I like the animation, that's cool", and of signs made of them: "never".)
//!
//! One thought carries all of it: **a light goes round in her ring, and what it touches lets go.** Such a dot runs along the ring for a moment, leans into a bend of its own, brakes for most
//! of the way and sets down on the outline, always at its end: so that closes from the middle of its top, clockwise, and how far it is closed is how far the work is. Those that are left close
//! up and go on round it: the ring gets wider and thinner, it never has a hole. When the work says nothing for a minute what is there lives: a slow light goes along the outline, and each dot is
//! a hair in motion.
//!
//! - **It is done**: the light runs round once more, fast, and takes all with it that are left. Once the outline is whole it runs round that, and where it was the dust lies on the line. Then
//!   the outline becomes the thing itself ([`Made::becomes`]): the phone. Nothing moves in that: what comes gets
//!   clear where it will stand, and what goes gets pale.
//! - **It waits** (it asks something, or its Mac is away): all of it calm and paler, and one soft light that comes and goes at its top.
//! - **It failed**, or was stopped: they let go all at once, fall apart by a few points, get pale, and stay so.
//!
//! In two forms, for the sizes there are:
//! - `Large`, from about 100 points: the few hundred dots of her ring, and the outline inside of it.
//! - `Small`, under 50: her ring is the outline. What of it is closed is a line, the rest is dust on its way round. (What is only fetched has no outline of its own: it is always this, and large
//!   it is a state of the ring itself, `ring::Mode::Fetch`.)
//!
//! Nothing in it is by chance: it is a function of the seconds that have passed and of what it was told in them, however often it is drawn. `step` brings it on, `draw` only looks at it, and
//! `moves` says when it wants to be drawn again. Whoever uses it knows what is made, how far that is and how it stands, and nothing of dots.
use super::{
    flower::Film,
    ring::{self, waiting, Grain, Mode, Ring},
    spring::{spring, Motion},
    tokens::Spring,
    SCALE,
};
use crate::{Canvas, Color};
use std::cell::RefCell;
use std::f32::consts::{PI, TAU};

mod closes;
pub mod outline;
mod plant;
mod small;
#[cfg(test)]
mod tests;
mod thing;
use outline::Outline;
pub use plant::{Blooms, Made};
pub use small::small;
pub use thing::{stands, Thing};

/// What it will be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum What {
    App,
    /// The phone's system, or a change of it.
    Phone,
    /// Something that is only fetched.
    Copy,
}
impl What {
    fn outline(self) -> Outline {
        match self {
            What::App => Outline::Tile,
            What::Phone => Outline::Phone,
            What::Copy => Outline::Circle,
        }
    }
}
/// How large it is seen, and so what it is made of.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Form {
    Large,
    Small,
}
/// How the work stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stands {
    Goes,
    /// It asks something, or its Mac is away.
    Waits,
    /// Nothing comes of it.
    Failed,
    /// It is there.
    Done,
}
/// When it wants to be drawn again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Moves {
    /// Something is on its way: with every picture of the panel.
    Flies,
    /// It grows, all of it slowly: thirty pictures a second.
    Grows,
    /// It only lives.
    Lives,
    /// It is drawn as a film is, twelve drawings a second, and nothing is another between two of them (flower.rs).
    Drawn,
    Still,
}
impl Moves {
    /// How long until the next picture of it (ms); None: this one stays.
    pub fn every(self) -> Option<u64> {
        match self {
            Moves::Flies => Some(0),
            Moves::Grows => Some(33),
            Moves::Lives => Some(40),
            Moves::Drawn => Some((1000. / super::flower::DRAWN) as u64),
            Moves::Still => None,
        }
    }
}

// Lengths are of a field of 100 whose middle is 0, 0, where nothing else is said.

/// Her ring as it is everywhere, and as wide as it gets while it gives its dots away. What is in it grows with it.
const RING: (f32, f32) = (33., 44.);
/// So high is a tile in the end, and a phone.
const TILE: f32 = 58.;
const PHONE: f32 = 64.;
/// The drop at a phone's camera is there first: so many dots; so far down it reaches and so wide it is, of how high the phone is (larger than it really is: it says that this is a phone).
const DROP: (usize, f32, f32) = (18, 0.092, 0.060);
/// Its clocks go on in steps of this (s).
const TICK: f32 = 1. / 120.;
/// The light goes round once in so long; and in that when the work is done, while everything flies so much faster.
const LIGHT: f32 = 2.6;
const LAST_LIGHT: f32 = 0.60;
const HASTE: f32 = 1.75;
/// Then it runs round the outline once in this, and after so long that is the thing itself.
const LAP: f32 = 0.72;
const IS_IT: f32 = 0.66;
/// Her ring is seen for so long before the first dot goes.
const FIRST: f32 = 0.45;
/// Where some have gone the others close up, but never faster than this (1 / s): one does not see them do it.
const CLOSES: f32 = 0.30;
/// So far on its way a dot is in its place, but for the last of its braking.
const THERE: f32 = 0.80;
/// How much slower all of it goes while it waits, and how much of the ring's light and of the outline's there is then.
const CALM: f32 = 0.4;
const WAITS: (f32, f32) = (0.30, 0.55);
/// How far a dot moves while it only lives (points), and how long the light takes along all of them.
const LIVES: f32 = 0.4;
const WAVE: f32 = 3.8;
/// They fall apart in this long, and so much is left of them.
const FALLS: f32 = 1.3;
const PALE: f32 = 0.35;
const NEVER: f32 = f32::INFINITY;

fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}
fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
/// From one angle to another, the short way.
fn between(from: f32, to: f32) -> f32 {
    (to - from + PI).rem_euclid(TAU) - PI
}
/// A number of 0 to 1 that is dot `i`'s own, always the same.
fn own(i: usize, what: u32) -> f32 {
    let mut z = (i as u32).wrapping_mul(0x9e37_79b9) ^ what.wrapping_mul(0x85eb_ca6b) ^ 0x5bd1_e995;
    z = (z ^ (z >> 15)).wrapping_mul(0x2c1b_3c6d);
    z = (z ^ (z >> 12)).wrapping_mul(0x297a_2d39);
    (z ^ (z >> 15)) as f32 / 4_294_967_296.
}
/// The two courses of a flight, each from rest to rest: how fast it goes round is u(1 - u)³, how fast inwards u²(1 - u)³. So it runs along her ring first and then leans into its bend.
fn round(u: f32) -> f32 {
    let u = u.clamp(0., 1.);
    u * u * (10. + u * (-20. + u * (15. - 4. * u)))
}
fn inwards(u: f32) -> f32 {
    let u = u.clamp(0., 1.);
    u * u * u * (20. + u * (-45. + u * (36. - 10. * u)))
}

/// Whether an app that is made is seen as a flower (the setting `work`): one that grows out of a seed, or a blossom that opens (../flower.rs); both are in the OS Store. Else it is her ring, or her dots.
pub fn flower() -> bool {
    matches!(super::look().settings.get("work"), "flower" | "blossom")
}
/// How far beside the middle of its box a flower reaches in bloom, and how far under it it stands, of its side: for whoever puts it beside something else.
pub fn flower_reaches() -> (f32, f32) {
    match film() {
        Film::Seed => (0.25, 0.495),
        Film::Day => (0.40, 0.41),
    }
}
/// So far under the middle of a box of `side` points it begins: there her dots fall together.
pub fn flower_begins(side: f32) -> f32 {
    super::flower::begins(film(), side)
}
/// How often (s) what is made of this is another picture, for whoever only knows how far it is.
pub fn beats(what: What) -> f64 {
    1. / if what == What::App && flower() && film() == Film::Seed { f64::from(super::flower::DRAWN) } else { 30. }
}
/// Which of the two films that is.
fn film() -> Film {
    if super::look().is("work", "blossom") { Film::Day } else { Film::Seed }
}

/// Whether it is her dots, which leave her ring one after the other and set down on the outline of the app's tile (752 of the canvas, the owner: "good idea that the dots of the ring form something"): that is in the OS Store as well. They
/// make a tile or a phone, never a sign or a letter.
pub fn dots() -> bool {
    super::look().settings.get("work") == "dots"
}

/// Whether anything moves by itself: always, unless motion is reduced.
pub fn moving() -> bool {
    !super::look().is("reduce", "on")
}

/// How far it is seen to be. It goes after the work on a spring, so it neither starts nor stops; it is never over it, and never goes back.
#[derive(Clone, Copy, Debug)]
pub struct Growing(Motion);
const GOES_AFTER: Spring = spring(2.6, 1.);
/// One that begins is on its way already: of the whole in a second.
const PUSH: f32 = 0.16;

impl Growing {
    /// It stands there, as far as this.
    pub fn at(share: f32) -> Self {
        Growing(Motion::at(share.clamp(0., 1.)))
    }
    /// It begins now.
    pub fn begins() -> Self {
        let mut begins = Motion::at(0.);
        begins.velocity = PUSH;
        Growing(begins)
    }
    pub fn is(&self) -> f32 {
        self.0.value.clamp(0., 1.)
    }
    /// Towards `share`, `dt` seconds on. True while it still grows.
    pub fn step(&mut self, share: f32, dt: f32) -> bool {
        self.0.target = share.clamp(0., 1.).max(self.0.target).max(self.0.value);
        self.0.step(dt.clamp(0., 10.), &GOES_AFTER, 1e-4);
        self.grows()
    }
    /// How fast it is seen to grow: of the whole in a second.
    pub(crate) fn fast(&self) -> f32 {
        if self.grows() { self.0.velocity.abs().max(f32::MIN_POSITIVE) } else { 0. }
    }
    fn grows(&self) -> bool {
        self.0.value != self.0.target
    }
}

/// A place on the outline.
#[derive(Clone, Copy, Debug)]
struct Seat {
    x: f32,
    y: f32,
    /// How far beside it the dot lies, as the dust of her ring lies beside its line.
    ox: f32,
    oy: f32,
    size: f32,
    /// How far round the outline it is.
    round: f32,
}

/// One of her dots.
#[derive(Clone, Copy, Debug)]
struct Dot {
    /// Where on the ring it is, or was as it let go; how it looked there (how far out, how large, how bright); how far round it goes from there, and to which angle.
    a: f32,
    had: [f32; 3],
    turn: f32,
    to: f32,
    /// When it lets go (by the clock of what flies) and how long it is on its way; which place it has, and how far from that it stops first.
    left: f32,
    takes: f32,
    seat: usize,
    short: [f32; 2],
    /// When it sat down.
    sits: f32,
    /// How far it has been pushed aside, and how fast it goes.
    off: [f32; 2],
    speed: [f32; 2],
}
impl Dot {
    fn at(a: f32) -> Dot {
        Dot { a, had: [RING.0, 1., 1.], turn: 0., to: 0., left: NEVER, takes: 1., seat: 0, short: [0.; 2], sits: NEVER, off: [0.; 2], speed: [0.; 2] }
    }
}

/// A dot as it is to be seen, in points from the middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Mark {
    pub at: (f32, f32),
    pub size: f32,
    /// How much of it is there.
    pub light: f32,
    /// Where it was a moment ago, if it is fast.
    pub tail: Option<(f32, f32)>,
}

/// Her ring while it gives: how far out its line is (points) and how much wider than hers, how close to the line the dust lies, how heavy and how bright that is; where the light is, and how
/// strong; and how strong the one at its top is, with which she waits.
struct Around {
    line: f32,
    wide: f32,
    close: f32,
    heavy: f32,
    quiet: f32,
    light: f32,
    lamp: f32,
    waits: f32,
}
impl Around {
    /// The dot at the angle `a` as it is in here, which in her own ring is this one.
    fn mark(&self, a: f32, d: &ring::Seen) -> Mark {
        let r = self.line + (d.r * self.wide - self.line) * self.close;
        let behind = (self.light - a).rem_euclid(TAU);
        let lit = self.lamp * (behind / 0.12).min(1.) * smooth(1.9, 0., behind) + self.waits * smooth(0.9, 0., between(-PI / 2., a).abs());
        Mark { at: (d.at.1 * r, d.at.0 * r), size: d.size * self.heavy * (1. + 0.4 * lit), light: (d.light * self.quiet + 0.42 * lit).min(1.), tail: None }
    }
}

/// What is made of her dots: the phone's outline, and what is only fetched.
#[derive(Clone)]
pub(crate) struct Dust {
    form: Form,
    what: What,
    /// For how large a picture it was made (points).
    side: f32,
    seats: Vec<Seat>,
    taken: Vec<bool>,
    dots: Vec<Dot>,
    ring: Ring,
    /// Those that are still in the ring, one after the other round it; how many are not, and when the last one went.
    round: Vec<usize>,
    gone: usize,
    last: f32,
    /// Where on the ring the light is, and whether it has gone round for the last time.
    light: f32,
    lapped: bool,
    /// How far it is seen to be, and how far it is.
    far: Growing,
    share: f32,
    stands: Stands,
    since: f32,
    /// Its clock, and what of that is less than a tick. What lives and what flies have clocks of their own, which go faster or slower.
    t: f32,
    rest: f32,
    lives: f32,
    pace: f32,
    flies: f32,
    haste: f32,
    /// It came in front of somebody; something of it is on its way.
    comes: bool,
    busy: bool,
    /// How long all of them have been in their places.
    whole: f32,
    /// How much of the circle has gone over into the outline, where her ring is that itself.
    over: Motion,
    becomes: Option<Thing>,
}

/// The large one's places: one after the other round it, clockwise from the middle of its top; as dust beside its line.
fn seats(what: What, n: usize, side: f32) -> Vec<Seat> {
    let (line, high) = (what.outline(), high(what));
    let first = if what == What::Phone { DROP.0.min(n / 4) } else { 0 };
    // (larger, there is more way between two of them: then each is larger, too)
    let size = |k: usize| (0.92 + 0.8 * own(k, 6).powi(2)) * (side / 132.).max(1.).powf(0.6) * 100. / side;
    let beside = |k: usize| own(k, 1) + own(k, 2) + own(k, 3) - 1.5;
    // (down one side of it, round, and up the other: it hangs from the edge)
    let drop = (0..first).map(|k| {
        let (r, down) = (DROP.2 / 2., DROP.1 - DROP.2 / 2.);
        let at = (k as f32 + 0.5) / first as f32 * (2. * down + PI * r);
        let (x, y) = if at < down {
            (r, at)
        } else if at < down + PI * r {
            let (s, c) = ((at - down) / r).sin_cos();
            (r * c, down + r * s)
        } else {
            (-r, 2. * down + PI * r - at)
        };
        Seat { x: x * high, y: (y - 0.5) * high, ox: 0., oy: 0., size: size(k), round: 0. }
    });
    let all = (n - first).max(1) as f32;
    let on = (0..n - first).map(|k| {
        let round = (k as f32 + 0.5 + 0.5 * (own(k, 5) - 0.5)) / all;
        let p = line.at(round);
        let off = beside(k) * 3.;
        Seat { x: p.x * high, y: p.y * high, ox: p.nx * off, oy: p.ny * off, size: size(k), round }
    });
    drop.chain(on).collect()
}
fn high(what: What) -> f32 {
    match what {
        What::App => TILE,
        What::Phone => PHONE,
        What::Copy => 2. * RING.0,
    }
}
/// How wide what it becomes is in a picture of `side` points, and how high.
pub fn stands_in(what: What, side: f32) -> (f32, f32) {
    let high = high(what) * side / 100.;
    (high * what.outline().wide(), high)
}

impl Dust {
    /// It begins in front of somebody: her ring comes softly, whole, and then gives.
    pub fn begins(what: What, form: Form, side: f32) -> Dust {
        let mut circle = Motion::at(0.);
        circle.target = 1.;
        Dust { comes: true, far: Growing::begins(), over: circle, ..Dust::new(what, form, side, Dust::own_ring(form)) }
    }
    /// The same out of a ring that stands there already: it is that one's dots, from where they are, and one of the lights that went round in it goes on.
    pub fn begins_in(ring: &Ring, what: What, side: f32) -> Dust {
        let mut m = Dust { far: Growing::begins(), light: ring.turned().1, ..Dust::new(what, Form::Large, side, ring.clone()) };
        m.ring.set(Mode::Idle);
        m
    }
    /// It stands there, as far as `share`.
    pub fn at(what: What, form: Form, side: f32, share: f32) -> Dust {
        let mut m = Dust::new(what, form, side, Dust::own_ring(form));
        m.stand(share);
        m
    }

    fn own_ring(form: Form) -> Ring {
        Ring::settled(if form == Form::Small { 0 } else { ring::TALK_POINTS }, Mode::Idle, 0.)
    }
    fn new(what: What, form: Form, side: f32, ring: Ring) -> Dust {
        let form = if what == What::Copy { Form::Small } else { form };
        let grains: Vec<Grain> = ring::grains(ring.points()).into_iter().filter(|g| !g.extra).collect();
        let (n, spin) = (grains.len(), ring.turned().0);
        let mut m = Dust {
            form,
            what,
            side,
            seats: seats(what, n, side),
            taken: vec![false; n],
            dots: grains.iter().map(|g| Dot::at(g.a + spin * g.v * 0.5)).collect(),
            ring,
            round: (0..n).collect(),
            gone: 0,
            last: -1.,
            // (at one o'clock)
            light: -1.2,
            lapped: false,
            far: Growing::at(0.),
            share: 0.,
            stands: Stands::Goes,
            since: 0.,
            t: 0.,
            rest: 0.,
            lives: 0.,
            pace: 1.,
            flies: 0.,
            haste: 1.,
            comes: false,
            busy: false,
            whole: 0.,
            over: Motion::at(1.),
            becomes: None,
        };
        m.sort();
        m
    }
    /// How far it is seen to be.
    pub fn far(&self) -> f32 {
        self.far.is()
    }
    /// The work is done, and the outline is closed.
    pub fn whole(&self) -> bool {
        self.far() >= 1. && self.dots.iter().all(|d| d.sits != NEVER)
    }
    /// What the outline becomes in the end: told once, as soon as it is known.
    pub fn becomes(&mut self, thing: Thing) {
        self.becomes = Some(thing);
        if !moving() {
            self.stand(self.far());
        }
    }
    /// So long ago (s) it began to be the thing itself. None: it has not yet.
    pub fn is_it(&self) -> Option<f32> {
        let t = self.whole + self.rest - IS_IT;
        (self.stands == Stands::Done && self.lapped && t >= 0.).then_some(t)
    }

    // ------------------------------------------------------------ its time

    /// `dt` seconds on. `share`: how far the work is by now.
    pub fn step(&mut self, share: f32, stands: Stands, dt: f32) {
        if stands != self.stands {
            (self.stands, self.since) = (stands, self.t);
        }
        // (one that nobody saw for a while stands where it is by now, and so does all of it for somebody who wants no motion)
        if dt > 1.5 || !moving() {
            return self.stand(match stands {
                Stands::Done => 1.,
                Stands::Failed => self.far(),
                _ => share.max(self.far()),
            });
        }
        self.share = share;
        // (what is over stands, whoever asks)
        if self.moves() == Moves::Still && self.t > self.since {
            return;
        }
        self.rest += dt.max(0.);
        while self.rest >= TICK {
            self.rest -= TICK;
            self.tick();
        }
    }

    /// As far as `share`, and nothing of it on its way.
    fn stand(&mut self, share: f32) {
        let n = self.dots.len();
        (self.far, self.share, self.comes, self.busy, self.haste, self.since) = (Growing::at(share), share, false, false, 1., self.t - 99.);
        self.over.set(1.);
        self.pace = if self.stands == Stands::Waits { CALM } else { 1. };
        let gone = (self.far() * n as f32).round() as usize;
        if gone != self.gone || self.dots.iter().any(|d| d.left != NEVER && d.sits == NEVER) {
            self.dots.iter_mut().for_each(|d| *d = Dot::at(d.a));
            self.taken.fill(false);
            self.round = (0..n).collect();
            self.sort();
            for seat in 0..gone {
                // (from all round it, evenly)
                let i = self.round.remove(((seat as f32 * 0.618_034).fract() * self.round.len() as f32) as usize);
                self.taken[seat] = true;
                self.dots[i] = Dot { seat, left: -99., sits: -99., ..self.dots[i] };
            }
            self.gone = gone;
            (0..40).for_each(|_| self.closes_up(0.5, PI, 0.));
        }
        self.lapped = gone == n;
        self.whole = if self.lapped { 99. } else { 0. };
    }

    fn tick(&mut self) {
        self.t += TICK;
        let (pace, haste) = match self.stands {
            Stands::Goes => (1., 1.),
            Stands::Waits => (CALM, 1.),
            Stands::Done => (1., HASTE),
            // (what flew comes to a stop where it is)
            Stands::Failed => (0., 0.),
        };
        self.pace += (pace - self.pace) * (1. - (-TICK * 3.2).exp());
        self.haste += (haste - self.haste) * (1. - (-TICK * 9.).exp());
        self.lives += TICK * self.pace;
        self.flies += TICK * self.haste;
        self.ring.step(TICK * self.pace);
        self.over.step(TICK, &small::GOES_OVER, 0.001);
        match self.stands {
            Stands::Failed => return,
            Stands::Done if self.form == Form::Large => self.far = Growing::at(1.),
            Stands::Done => {
                self.far.step(1., TICK * 4.);
                // (the round ends of the line have met by then)
                if self.far() > 0.992 {
                    self.far = Growing::at(1.);
                }
            }
            // (her ring is seen before it gives; and while it waits it goes no further, whatever is told)
            _ if self.comes && self.t < FIRST || self.stands == Stands::Waits => {}
            _ => _ = self.far.step(self.share, TICK),
        }
        if self.form == Form::Small {
            self.lapped = self.stands == Stands::Done && self.far() >= 1.;
            self.whole = if self.lapped { self.whole + TICK } else { 0. };
            return;
        }
        // (behind the last light there is nobody to close up to)
        let dt = TICK * self.pace;
        self.closes_up(if self.lapped { 0. } else { dt * mix(0.25, 2.45, self.even()) }, dt * CLOSES, dt);
        self.gives();
        self.arrives();
        self.whole = if self.whole() { self.whole + TICK } else { 0. };
    }

    /// How empty her ring is by now.
    fn empty(&self) -> f32 {
        self.gone as f32 / self.dots.len().max(1) as f32
    }
    /// The fewer they are the more evenly those stand that are left, and the more they go round together.
    fn even(&self) -> f32 {
        smooth(0.15, 0.7, self.empty())
    }
    fn sort(&mut self) {
        self.dots.iter_mut().for_each(|d| d.a = d.a.rem_euclid(TAU));
        // (they hardly ever change places: this is one pass over them)
        for i in 1..self.round.len() {
            let mut j = i;
            while j > 0 && self.dots[self.round[j - 1]].a > self.dots[self.round[j]].a {
                self.round.swap(j - 1, j);
                j -= 1;
            }
        }
    }
    /// Each of those in the ring goes on round it for `dt`, and by such a part of the way towards the middle between the two beside it, but no further than `most`.
    fn closes_up(&mut self, by: f32, most: f32, dt: f32) {
        let n = self.round.len();
        if n < 2 {
            return;
        }
        let (even, mut before, first) = (self.even(), self.dots[self.round[n - 1]].a - TAU, self.dots[self.round[0]].a);
        for k in 0..n {
            let i = self.round[k];
            let (is, after) = (self.dots[i].a, if k + 1 < n { self.dots[self.round[k + 1]].a } else { first + TAU });
            self.dots[i].a += dt * 0.125 * mix(0.35 + 0.9 * own(i, 11), 0.8, even) + (by * ((before + after) / 2. - is)).clamp(-most, most);
            before = is;
        }
        self.sort();
    }

    /// How fast the light goes (1 / s).
    fn lights(&self) -> f32 {
        if self.stands == Stands::Done { self.haste * TAU / LAST_LIGHT } else { self.pace * TAU / LIGHT }
    }
    /// The light goes round, and as many as are due let go as it touches them.
    fn gives(&mut self) {
        let n = self.dots.len();
        if self.stands == Stands::Done {
            if !self.lapped {
                self.gives_all();
            }
            let (now, stay): (Vec<usize>, Vec<usize>) = self.round.iter().partition(|&&i| self.dots[i].left <= self.flies);
            now.into_iter().for_each(|i| self.leaves(i));
            self.round = stay;
            self.gone = n - self.round.len();
            self.light = (self.light + TICK * self.lights()).rem_euclid(TAU);
            return;
        }
        let want = (self.far() * n as f32).round() as usize;
        let due = if self.stands == Stands::Goes { want.saturating_sub(self.gone) } else { 0 };
        // (faster, the more it has to give)
        let goes = TICK * self.lights() * (1. + 1.2 * due as f32 / self.round.len().max(1) as f32);
        let was = self.light;
        self.light = (was + goes).rem_euclid(TAU);
        if due == 0 {
            return;
        }
        let apart = (0.9 / due as f32).clamp(0.004, 0.12);
        // (all go to one place, the end of what is closed, and from some of the ring none has a way there: the more there is to give the wider the light is that touches them)
        let wide = goes + TAU * 0.6 * (due as f32 / n as f32 - 0.02).max(0.);
        let mut k = 0;
        while k < self.round.len() && self.gone < want && self.t - self.last >= apart {
            let touched = (was + goes - self.dots[self.round[k]].a).rem_euclid(TAU) <= wide;
            if !(touched && self.lets_go(k, due)) {
                k += 1;
            }
        }
    }
    /// The `k`th of those in the ring lets go, for a place that is free: of the next few that one it comes to on a bend of its own liking. False: it stays until the light comes by again,
    /// for there is no such place, or there are so few beside it already that the ring would have a hole.
    fn lets_go(&mut self, k: usize, due: usize) -> bool {
        let (i, n) = (self.round[k], self.round.len());
        let at = |k: usize| self.dots[self.round[k % n]].a;
        let room = (at(k + 1) - at(k + n - 1)).rem_euclid(TAU) / 2.;
        if n > 3 && room > TAU / n as f32 * (1.5 + 0.03 * due as f32) {
            return false;
        }
        let (a, zoom) = (self.dots[i].a, self.zoom());
        let mut best = (NEVER, 0, 0.);
        for (n, s) in (0..self.seats.len()).filter(|&s| !self.taken[s]).take(8).enumerate() {
            let (x, y) = self.place(s, zoom);
            // (all go the way of the light, not straight and not all the way round)
            let turn = (y.atan2(x) - a).rem_euclid(TAU);
            let off = (turn - mix(1.4, 2.4, own(i, 21))).abs() / 1.4 + 0.03 * n as f32;
            if off < best.0 {
                best = (off, s, turn);
            }
        }
        let (off, seat, turn) = best;
        // (the more there is to give the less choosy it is)
        if off > 1. + due as f32 * 0.03 {
            return false;
        }
        self.taken[seat] = true;
        let mut takes = 1.2 + 0.3 * own(i, 22) + 0.24 * turn;
        let mut short = [0.; 2];
        if own(i, 23) < 0.34 {
            let s = &self.seats[seat];
            let (sin, cos) = (s.y.atan2(s.x) + mix(-0.9, 0.2, own(i, 24))).sin_cos();
            let far = mix(4., 7.5, own(i, 25));
            (short, takes) = ([cos * far, sin * far], takes * 1.18);
        }
        self.dots[i] = Dot { seat, turn, takes, short, left: self.flies, ..self.dots[i] };
        self.leaves(i);
        self.round.remove(k);
        self.gone += 1;
        self.last = self.t;
        true
    }
    /// It goes now, from where it is and as it looks there.
    fn leaves(&mut self, i: usize) {
        let (how, mut had) = (self.as_a_ring(self.side), None);
        self.ring.each(self.side, |j, _| (j == i).then(|| self.dots[i].a), |_, d| had = Some(how.mark(self.dots[i].a, &d)));
        let (x, y) = self.place(self.dots[i].seat, self.zoom());
        let d = &mut self.dots[i];
        if let Some(had) = had {
            d.had = [had.at.0.hypot(had.at.1) * 100. / self.side, had.size, had.light];
        }
        // (the ring has gone on since it was said how far round it goes)
        d.to = y.atan2(x);
        d.turn += between(d.a + d.turn, d.to);
    }
    /// The work is done: the light runs round once more and takes all with it that are left. They follow it round the ring to where the outline is still open: who is nearest comes first.
    fn gives_all(&mut self) {
        self.lapped = true;
        let (light, zoom) = (self.light, self.zoom());
        let free: Vec<usize> = (0..self.seats.len()).filter(|&s| !self.taken[s]).collect();
        let Some(&first) = free.first() else { return };
        let (x, y) = self.place(first, zoom);
        let to = y.atan2(x) - 0.5;
        let mut left = self.round.clone();
        left.sort_by(|&a, &b| (to - self.dots[a].a).rem_euclid(TAU).total_cmp(&(to - self.dots[b].a).rem_euclid(TAU)));
        for (&i, &seat) in left.iter().zip(&free) {
            self.taken[seat] = true;
            let (x, y) = self.place(seat, zoom);
            let way = (to - self.dots[i].a).rem_euclid(TAU);
            let turn = way + between(to, y.atan2(x)).rem_euclid(TAU);
            let after = LAST_LIGHT * (self.dots[i].a - light).rem_euclid(TAU) / TAU;
            self.dots[i] = Dot { seat, turn, left: self.flies + after, takes: 1. + 0.26 * turn + 0.1 * own(i, 22), ..self.dots[i] };
        }
    }

    /// Those that come to their place sit down, and those beside it make room for a moment.
    fn arrives(&mut self) {
        let zoom = self.zoom();
        self.busy = false;
        for i in 0..self.dots.len() {
            let d = self.dots[i];
            self.busy |= d.left <= self.flies && self.flies < d.left + d.takes;
            if d.sits != NEVER || self.flies < d.left + d.takes * THERE {
                continue;
            }
            let at = self.place(d.seat, zoom);
            // (it comes in with what is left of its way, goes a hair too far, and comes back)
            let before = self.way(&d, self.flies - 0.05, zoom);
            (self.dots[i].sits, self.dots[i].speed) = (self.t, [(at.0 - before.0) * 9., (at.1 - before.1) * 9.]);
            for j in 0..self.dots.len() {
                if j == i || self.dots[j].sits == NEVER {
                    continue;
                }
                let to = self.place(self.dots[j].seat, zoom);
                let (dx, dy) = (to.0 - at.0, to.1 - at.1);
                let far = dx.hypot(dy);
                if far < 7. {
                    let push = (1. - far / 7.).powi(2) * 14. / far.max(0.6);
                    self.dots[j].speed[0] += dx * push;
                    self.dots[j].speed[1] += dy * push;
                }
            }
        }
        // (a spring of half a second that swings once or twice)
        const W: f32 = TAU / 0.5;
        for d in self.dots.iter_mut().filter(|d| d.off != [0.; 2] || d.speed != [0.; 2]) {
            for a in 0..2 {
                d.speed[a] += TICK * (-W * W * d.off[a] - 2. * 0.42 * W * d.speed[a]);
                d.off[a] = (d.off[a] + TICK * d.speed[a]).clamp(-1.4, 1.4);
            }
            if d.off.iter().all(|o| o.abs() < 0.003) && d.speed.iter().all(|v| v.abs() < 0.03) {
                (d.off, d.speed) = ([0.; 2], [0.; 2]);
            }
            self.busy = true;
        }
    }

    // ------------------------------------------------------------ where everything is

    fn radius(&self) -> f32 {
        mix(RING.0, RING.1, smooth(0., 1., self.empty()))
    }
    fn zoom(&self) -> f32 {
        self.radius() / RING.1
    }
    /// Where a place is by now: the dust lies loosely about the line at first, then closer; and where the light ran along it at the end it lies on it.
    fn place(&self, seat: usize, zoom: f32) -> (f32, f32) {
        let s = &self.seats[seat];
        let loose = mix(1.25, 0.55, smooth(0.1, 0.95, self.empty())) * mix(0.7, 1., self.pace.min(1.)) * (1. - 0.9 * self.passed(s.round));
        ((s.x + s.ox * loose) * zoom, (s.y + s.oy * loose) * zoom)
    }
    /// How far the last light, which runs along the whole outline, has gone past this place of it.
    fn passed(&self, round: f32) -> f32 {
        if self.whole <= 0. || self.stands != Stands::Done { 0. } else { smooth(0., 0.16, (self.whole + self.rest) / LAP * 1.1 - round) }
    }
    /// Where a dot that let go is as the clock of what flies is at `t`, and how far on its way (0 to 1).
    fn way(&self, d: &Dot, t: f32, zoom: f32) -> (f32, f32, f32) {
        let u = ((t - d.left) / d.takes).clamp(0., 1.);
        let (x, y) = self.place(d.seat, zoom);
        if u >= 1. {
            return (x, y, 1.);
        }
        // (one that stops short is over its place before it stands still, and goes down from there)
        let (v, down) = if d.short == [0.; 2] { (u, 0.) } else { (u / 0.80, smooth(0.52, 1., u)) };
        let (tx, ty) = (x + d.short[0], y + d.short[1]);
        // (it swings out a little as it lets go)
        let w = (u * 2.).min(1.);
        let r = mix(d.had[0], tx.hypot(ty), inwards(v)) + 24. * w * w * (1. - w) * (1. - w);
        let (sin, cos) = (d.a + (d.turn + between(d.to, ty.atan2(tx))) * round(v)).sin_cos();
        (cos * r - d.short[0] * down, sin * r - d.short[1] * down, u)
    }
    /// How much of it waits: that is seen in what goes slower.
    fn waits(&self) -> f32 {
        if self.stands == Stands::Failed { 0. } else { ((1. - self.pace) / (1. - CALM)).clamp(0., 1.) }
    }

    /// How her ring looks by now.
    fn as_a_ring(&self, side: f32) -> Around {
        let (now, empty, waits) = (self.t + self.rest, self.empty(), self.waits());
        let fell = if self.stands == Stands::Failed { now - self.since } else { 0. };
        Around {
            line: side * self.radius() / 100. * if self.comes { mix(0.93, 1., round(now / 0.8)) } else { 1. },
            wide: self.radius() / RING.0,
            close: mix(1., 0.4, empty) * mix(1., 0.65, waits),
            heavy: mix(1., 1.2, empty),
            quiet: mix(1., 0.92, empty) * mix(1., WAITS.0, waits),
            light: self.light + self.rest * self.lights(),
            lamp: (1. - waits) * (1. - smooth(0., 0.32, fell)) * smooth(0., 0.6, now) * mix(1., 0.7, empty),
            waits: waits * waiting(now) * mix(1.3, 0.8, empty),
        }
    }

    /// Every dot as it is to be seen in a picture of `side` points: which one, and how. (After her own comes the finer dust there is in a ring that thought until now.)
    pub(crate) fn each(&self, side: f32, mut put: impl FnMut(usize, Mark)) {
        let (k, zoom) = (side / 100., self.zoom());
        let now = self.t + self.rest;
        let (flies, lives) = (self.flies + self.rest * self.haste, self.lives + self.rest * self.pace);
        // ---- they let go all at once
        let fell = if self.stands == Stands::Failed { ((now - self.since) / FALLS).min(1.) } else { 0. };
        let falls = round(fell);
        let fallen = |i: usize| {
            let (x, y) = ring::fallen(i, side);
            (x * falls, y * falls)
        };
        // ---- those in the ring
        let how = self.as_a_ring(side);
        let (spin, n) = (self.ring.turned().0, self.dots.len());
        let where_it_is = |i: usize, g: &Grain| if i < n { (self.dots[i].left > self.flies).then(|| self.dots[i].a) } else { g.extra.then_some(g.a + spin * g.v * 0.5) };
        self.ring.each(side, where_it_is, |i, d| {
            let mut mark = if i < n { how.mark(self.dots[i].a, &d) } else { Mark { at: (d.at.1 * d.r, d.at.0 * d.r), size: d.size, light: d.light, tail: None } };
            let (fx, fy) = fallen(i);
            mark.at = (mark.at.0 + fx, mark.at.1 + fy);
            put(i, mark);
        });
        // ---- those that let go
        let waits = self.waits();
        let calm = mix(1., WAITS.1, waits);
        let lap = if self.stands == Stands::Done && self.whole > 0. { (self.whole + self.rest) / LAP * 1.1 } else { NEVER };
        for (i, d) in self.dots.iter().enumerate().filter(|(_, d)| d.left <= self.flies) {
            let (x, y, u) = self.way(d, flies, zoom);
            let seat = &self.seats[d.seat];
            // (a slow light goes along what is there, and each is a hair in motion)
            let behind = (lives / WAVE - seat.round).rem_euclid(1.);
            let lit = 0.82 + 0.18 * (behind / 0.04).min(1.) * smooth(0.42, 0., behind);
            // (and the last one, once all of them are)
            let last = lap - seat.round;
            let last = if last > 0. && last < 1. { (last / 0.05).min(1.) * smooth(0.36, 0., last) } else { 0. };
            let top = waits * waiting(now) * smooth(0.16, 0., (seat.round + 0.5).fract() - 0.5).min(smooth(-0.16, 0., (seat.round + 0.5).fract() - 0.5));
            let (phase, beat) = (own(i, 31) * TAU, (0.7 + 0.6 * own(i, 32)) * lives);
            let stirs = LIVES * smooth(0.5, 1., u) * (1. - self.passed(seat.round));
            let fresh = if d.sits == NEVER { 0. } else { (-(now - d.sits) / 0.35).exp() };
            let (fx, fy) = fallen(i);
            let mut mark = Mark {
                at: ((x + d.off[0]) * k + stirs * (1.1 * beat + phase).sin() + fx, (y + d.off[1]) * k + stirs * (0.8 * beat + 2. * phase).cos() + fy),
                size: mix(d.had[1], seat.size * k, smooth(0., 0.6, u)) * (1. + 0.45 * smooth(0., 0.2, u) * smooth(0.75, 0.4, u) + 0.3 * fresh + 0.5 * last + 0.3 * top),
                light: (mix(mix(d.had[2], 0.95, smooth(0., 0.15, u)), lit, smooth(0.55, 1., u)).max(0.98 * fresh) * calm + 0.45 * top).max(last).min(1.),
                tail: None,
            };
            if u < THERE && fell == 0. {
                let (bx, by, _) = self.way(d, (flies - 0.013 * self.haste).max(d.left), zoom);
                mark.tail = Some((bx * k, by * k));
            }
            put(i, mark);
        }
    }

    /// How much of all of it is there: it comes softly, and what failed is pale.
    /// Her ring as it stands, on its way together into one place, so far beside and under its middle (points): `t` of that is over. Each dot in its own time, the last of them small.
    #[allow(clippy::too_many_arguments)]
    fn falls_in(&self, cv: &mut Canvas, mid: (f32, f32), side: f32, (aside, down): (f32, f32), t: f32, ink: Color, there: f32) {
        self.each(side, |i, m| {
            let late = 0.35 * own(i, 71);
            let u = smooth(0., 1., (t - late) / (1. - late));
            // (it falls: down first, and in as it goes)
            let (x, y) = (m.at.0 * (1. - u * u) + aside * u * u, m.at.1 + (down - m.at.1) * u);
            let m = Mark { at: (x, y), size: m.size, light: m.light * (1. - smooth(0.82, 1., u)) * there, tail: None };
            if m.light > 0.004 {
                m.covers(mid, |x, y, c| cv.blend(x, y, ink, c));
            }
        });
    }
    fn seen(&self) -> f32 {
        let now = self.t + self.rest;
        let comes = if self.comes { smooth(0., 0.45, now) } else { 1. };
        comes * if self.stands == Stands::Failed { mix(1., PALE, smooth(0., 0.75, now - self.since)) } else { 1. }
    }

    /// When it wants to be drawn again.
    pub fn moves(&self) -> Moves {
        let now = self.t + self.rest;
        let while_it = |goes: bool, or: Moves| if goes { Moves::Flies } else { or };
        match self.stands {
            _ if !moving() => Moves::Still,
            Stands::Failed => while_it(now - self.since <= FALLS, Moves::Still),
            Stands::Done => while_it(self.whole + self.rest < LAP.max(if self.becomes.is_some() { IS_IT + thing::STANDS } else { 0. }) + 0.1, Moves::Still),
            _ => while_it(self.busy || self.far.grows() && self.stands != Stands::Waits || self.comes && now < 0.9 || self.form == Form::Small && self.over.value != 1., Moves::Lives),
        }
    }

    // ------------------------------------------------------------ drawn

    /// It, its middle at (cx, cy) and `side` across, in points.
    #[cfg(test)]
    pub fn draw(&self, cv: &mut Canvas, cx: f32, cy: f32, side: f32, ink: Color) {
        self.draw_faint(cv, cx, cy, side, ink, 1.);
    }
    /// The same of which only so much is there.
    pub fn draw_faint(&self, cv: &mut Canvas, cx: f32, cy: f32, side: f32, ink: Color, there: f32) {
        let (seen, mid) = (self.seen() * there, (cx * SCALE, cy * SCALE));
        if self.form == Form::Small {
            return self.draw_small(cv, mid, side, ink, seen);
        }
        // (the outline goes as what it becomes comes, in the same place)
        let is = self.becomes.as_ref().zip(self.is_it());
        let left = is.map_or(1., |(_, t)| 1. - smooth(0., thing::COMES, t));
        if let Some((thing, t)) = is {
            thing.draw(cv, self.what, (cx, cy), stands_in(self.what, side), t, ink, there);
        }
        let seen = seen * left;
        if seen > 0.999 {
            // (nothing is laid over anything: straight onto the glass)
            return self.each(side, |_, m| m.covers(mid, |x, y, c| cv.blend(x, y, ink, c)));
        }
        if seen > 0.002 {
            sheet(cv, mid, (side * 0.6 + 14.) * SCALE, ink, seen, |cover, w, corner| {
                self.each(side, |_, m| m.covers((mid.0 - corner.0 as f32, mid.1 - corner.1 as f32), |x, y, c| lay(cover, w, x, y, c, 0.)));
            });
        }
    }
}

impl Mark {
    /// How much of each pixel it covers, with the middle at `mid` (device pixels); one that is fast is a short stroke of the way it came, as a camera sees it.
    #[inline(always)]
    fn covers(&self, mid: (f32, f32), mut put: impl FnMut(i32, i32, f32)) {
        const FREE: [f32; 4] = [f32::MIN, f32::MIN, f32::MAX, f32::MAX];
        let (x, y, r) = (mid.0 + self.at.0 * SCALE, mid.1 + self.at.1 * SCALE, self.size / 2. * SCALE);
        let tail = self.tail.map(|t| (mid.0 + t.0 * SCALE - x, mid.1 + t.1 * SCALE - y)).filter(|t| t.0.hypot(t.1) > r * 0.5);
        let Some((dx, dy)) = tail else {
            return ring::covers(FREE, x, y, r, |px, py, c| put(px, py, c * self.light));
        };
        let long = dx.hypot(dy);
        // (the same light on a longer way)
        let light = self.light * (r / (r + long * 0.45)).sqrt() * (r * 2.).min(1.);
        let (reach, over) = (r.max(0.5) + 0.5, 1. / (long * long));
        for py in (y + dy.min(0.) - reach).floor() as i32..(y + dy.max(0.) + reach).ceil() as i32 {
            for px in (x + dx.min(0.) - reach).floor() as i32..(x + dx.max(0.) + reach).ceil() as i32 {
                let (ax, ay) = (px as f32 + 0.5 - x, py as f32 + 0.5 - y);
                let along = ((ax * dx + ay * dy) * over).clamp(0., 1.);
                let far = (ax - along * dx).hypot(ay - along * dy);
                if far < reach {
                    put(px, py, (reach - far).min(1.) * light * (1. - 0.75 * along));
                }
            }
        }
    }
}

thread_local! {
    static COVER: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}
/// Something drawn as what it covers, in a box `half` round `mid` (device pixels), and laid down in one go: `fill` has the box, how wide it is, and where its corner is.
fn sheet(cv: &mut Canvas, mid: (f32, f32), half: f32, ink: Color, seen: f32, fill: impl FnOnce(&mut [u8], usize, (i32, i32))) {
    let corner = ((mid.0 - half).floor() as i32, (mid.1 - half).floor() as i32);
    let w = (2. * half).ceil() as usize + 1;
    COVER.with_borrow_mut(|cover| {
        cover.clear();
        cover.resize(w * w, 0);
        fill(cover, w, corner);
        let seen = (seen.clamp(0., 1.) * 256.) as u32;
        for (y, row) in cover.chunks_exact_mut(w).enumerate() {
            if seen < 256 {
                row.iter_mut().for_each(|c| *c = (u32::from(*c) * seen >> 8) as u8);
            }
            cv.blend_row(corner.0, corner.1 + y as i32, row, ink);
        }
    });
}
/// What a dot covers on what is covered already. They add up as anything drawn does; `one`: as far as that says only the stronger of them counts, so many of them are one line.
#[inline(always)]
fn lay(cover: &mut [u8], w: usize, x: i32, y: i32, c: f32, one: f32) {
    if x < 0 || y < 0 || x as usize >= w || y as usize >= w {
        return;
    }
    let at = &mut cover[y as usize * w + x as usize];
    let (was, new) = (f32::from(*at), c * 255.);
    *at = mix(was + (255. - was) * new / 255., was.max(new), one).round() as u8;
}
