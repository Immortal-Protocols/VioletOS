//! **Violet's ring**: dust on a circle, dense on the line and thinning away from it, each grain on its own slow orbit. It is the ring of Violet OS (Faceplate os/ring.js, a port of the Mac
//! companion's RingEngine), everywhere the same one: large on her page, in a talk, in a key, at the top edge. (26 December, the owner, of twelve even dots in a key: "it's not the real Violet
//! OS ring". 27 December, of three new ones: "all rigid, not nice looking, not sophisticated. I like the ring we always had, that is definitely better".)
//!
//! **And it is a system** (27 December, late: "create a working system for the ring"). The same dots in every state, each state one way of moving, told apart at a glance even at 22 points, and
//! going over into each other without a cut:
//!
//! | She | What the dots do | [`Mode`] |
//! | --- | --- | --- |
//! | rests | a calm circle, hardly turning; at the thumb, where one is to see that she is there, turning so that one sees it | `Idle`, `Hand` in a key, `Sits` |
//! | listens | they gather to the line, and part from it all round as loud as one speaks; how loud that is runs down both sides of it from the top, as light | `Listen` |
//! | thinks | a light goes round in it, once in 2.4 s. How hard she thinks ([`Ring::hard`]) is how long its tail is and how many of them follow each other, one to three | `Think` |
//! | speaks | the circle breathes with her voice, all of it at once, outwards | `Speak` |
//! | makes something | where its light has been they lie on the line, close and bright, and further back they come loose again. Where one knows how far it is the circle closes with that, as below | `Build`; made.rs |
//! | fetches something | the circle closes to a line, in the same way ([`Ring::fetched`]). Where nobody knows how much is there yet a light goes round, as when she thinks a little | `Fetch`; small, made.rs; `Load` |
//! | waits for you | all of it calm at a quarter of its light, and one soft light that comes and goes at one place, at the top | `Ask` |
//! | is done | what is open closes, the light runs round once, and the outline becomes the thing itself | made.rs |
//! | failed, or was stopped | they fall a few points apart, get pale and stand still | `Stopped`; made.rs |
//!
//! **It is a circle, always** (28 December, the owner, three times in one message: "why is the agent ring wobbling around like an egg"). Until then the small one was tipped over in space, so it was up to a fifth wider one way than the
//! other, and that turned; a voice bent one side of its line; three slow waves went round it while she thought; and its dust, which lay by chance, was heavier on one side than on the other. Now nothing moves the line but what moves all
//! of it: her voice, her breath, and drawing together from one thing to the next. The dust goes round in rounds of nine to thirteen alike ones, evenly apart, so no side is ever heavier (`grains`), and what chance is left in how far
//! out it lies is taken out of every picture (`even`). Whatever tells one side from another, a light, a voice, what is nearer, is light, and never a place. `it_is_a_circle_always` measures the pictures.
//!
//! **Small it is lit as if it stood in space** (28 December, the owner, of the one at the top edge: "sometimes looking a bit flat, not feeling alive"). At 22 to 34 points one hardly saw a dot move. So there, and less and less up to 76,
//! one side of it is nearer, which is brighter, and that turns against the dust; the dust goes round its line as well as along it. At rest a soft light goes round in it and it breathes; while she listens a small light runs down both sides
//! now and then when nobody speaks. And from one thing to the next it draws together and lets go. Large, it is what it was.
//!
//! No dot ever draws a letter or a sign. Small, there are fewer of them and each is thicker. Somebody who wants no motion sees one picture of each state, which says the same.
//!
//! The grains are small discs drawn straight into the canvas (an area-true square when a grain is under two device pixels, a disc with a soft edge above), and none leaves the ring's box: a
//! few hundred of them, a few device pixels each, so a whole ring costs a fraction of a millisecond.
//!
//! Two ways to use it:
//! - [`draw`]: stateless for the caller (a dark key's ring): the ring is a function of its mode and `t` while the mode stays, and a ring whose mode changes goes over as every ring does (each
//!   one on the screen keeps its own state here, found again by its size and place).
//! - [`Ring`]: an engine the caller owns, for a ring that hears a voice (`push`), as the agent's own screen has.
use super::{
    spring::{spring, Motion},
    tokens::Spring,
    SCALE,
};
use crate::{Canvas, Color};
use std::cell::RefCell;
use std::f32::consts::{PI, TAU};

/// What she does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Idle,
    Listen,
    Think,
    Speak,
    /// She makes something, and here nobody says how far it is.
    Build,
    /// Something is on its way, and so much of it is there (`fetched`).
    Fetch,
    /// Something is on its way, and nobody knows how much of it is there.
    Load,
    /// At rest, in a key: calmer still.
    Hand,
    /// She sits somewhere small and waits to be touched (at the thumb): at rest, and one sees that she is there.
    Sits,
    /// She waits for you.
    Ask,
    /// It failed, or was stopped.
    Stopped,
}

/// The ways the dots have of moving. (Some of what she does looks the same.)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Way {
    Rests,
    Listens,
    Thinks,
    Speaks,
    Makes,
    Fetches,
    Waits,
    Fell,
}
const WAYS: usize = 8;
impl Mode {
    fn way(self) -> Way {
        match self {
            Mode::Idle | Mode::Hand | Mode::Sits => Way::Rests,
            Mode::Listen => Way::Listens,
            Mode::Think | Mode::Load => Way::Thinks,
            Mode::Speak => Way::Speaks,
            Mode::Build => Way::Makes,
            Mode::Fetch => Way::Fetches,
            Mode::Ask => Way::Waits,
            Mode::Stopped => Way::Fell,
        }
    }
    /// How fast it turns, with so much of a voice in it; and how fast all in it goes by itself.
    fn turns(self, voice: f32) -> f32 {
        match self {
            Mode::Think | Mode::Load | Mode::Build | Mode::Fetch => 1.3,
            Mode::Idle => 0.25,
            Mode::Sits => 0.9,
            Mode::Hand | Mode::Ask => 0.12,
            Mode::Listen | Mode::Speak => 0.45 + voice * 1.2,
            Mode::Stopped => 0.,
        }
    }
    /// Small, how much of what it does there it does (`SMALL`, `TIPPED`). In a key it stands on one line with a word: there it is only a calm circle.
    fn tips(self) -> f32 {
        if self == Mode::Hand { 0. } else { 1. }
    }
    fn pace(self) -> f32 {
        match self {
            Mode::Ask => 0.6,
            Mode::Stopped => 0.,
            _ => 1.,
        }
    }
}

/// Points of a ring (`ringEngine(points = 90)`): 3.4 grains a point on the line, 2.4 of the
/// finer dust that gathers in while she does something.
pub const POINTS: usize = 90;
/// The ring over the agent's first words (agent.js `drawLog`: `createRing(first, { points: 150 })`).
pub const FIRST_POINTS: usize = 150;
/// The ring while you talk to the agent on its screen (`data-orb3`: 120).
pub const TALK_POINTS: usize = 120;
/// So loud is a room in which nobody speaks: below it hardly anything of a sound is seen in the ring.
const HEARS: f32 = 0.10;
/// The level of the last two thirds of a second, sampled 60 times a second.
const HIST: usize = 40;
/// From one way of moving to another: it sets off softly, and is there after half a second.
const GOES_OVER: Spring = spring(0.48, 1.);
/// Her light: so far it goes in a second.
const LIGHT: f32 = 2.6;
/// How hard she thinks where nobody says it; and it goes over to another level like this.
const HARD: f32 = 0.5;
const GETS_HARD: Spring = spring(1.0, 1.);
/// What is fetched comes in steps; the line grows after it like this.
const COMES: Spring = spring(0.9, 1.);
/// How fast a tail ends (1 / rad) when she thinks a little, and when as hard as she can: a tenth of the ring is seen of it, and a third. And that of the light while she makes something.
const TAIL: (f32, f32) = (3.2, 0.9);
const MAKES_TAIL: f32 = 2.;
/// While she waits: so long the light at the top takes to come and go (s), and so wide it is (rad).
const COMES_AND_GOES: f32 = 2.8;
const AT_THE_TOP: f32 = 0.55;
/// Up to this size it is a small one, of so many of its dots, each so much larger; from the other on it has all of them.
const SMALL: (f32, f32) = (34., 76.);
const FEW: f32 = 0.72;
const THICK: f32 = 1.2;
/// Small, it is lit as if it turned in space: so much nearer one side of it is in each way of moving, rests to fell; and what is nearer is so much larger and brighter, what is farther smaller and paler. (It stays where it is.)
const TIPPED: [f32; WAYS] = [0.40, 0.14, 0.50, 0.26, 0.12, 0.20, 0.30, 0.];
const NEARER: (f32, f32) = (0.10, 0.80);
/// From one thing to the next it draws together and lets go again, once, and turns a little with that: so much narrower, so much brighter.
const PASSES: Spring = spring(0.9, 1.);
const PASSES_AT: f32 = 19.;
const DRAWS_IN: f32 = 0.15;
/// The light that goes round it at rest takes so long (s); one breath; and how often something runs down both sides of it while she listens and nobody speaks.
const ROUND_AT_REST: f32 = 4.8;
const BREATH: f32 = 4.4;
const LISTENS_EVERY: f32 = 1.9;

/// One grain: where on the circle it is and how far beside it, how large, how fast it goes round, and what is its own in how it breathes. (Its dots put together
/// what she makes, too: made.rs.)
#[derive(Clone, Copy)]
pub(crate) struct Grain {
    pub a: f32,
    o: f32,
    s: f32,
    pub v: f32,
    ph: f32,
    k: f32,
    faint: f32,
    rate: f32,
    pub extra: bool,
    /// Where its round stands among all of them, 0 to 1: a small ring leaves out the last ones, each round whole.
    place: f32,
}

/// So many alike ones go round together, evenly apart: they are as heavy on every side of the ring, wherever they are by now. (Three numbers, so nothing of it is seen as a pattern.)
const ROUNDS: [usize; 3] = [11, 13, 9];
/// And so far beside its even place one of them may lie (of the way to the next).
const LOOSE: f32 = 0.24;

/// The reference's seeded random numbers (mulberry32 as ring.js writes it), so the dust lies as
/// it does there.
fn seeded(points: usize) -> impl FnMut() -> f32 {
    let mut state = (points as u32).wrapping_mul(7).wrapping_add(3);
    move || {
        state = state.wrapping_add(0x6d2b_79f5);
        let mut x = (state ^ (state >> 15)).wrapping_mul(1 | state);
        x = x.wrapping_add((x ^ (x >> 7)).wrapping_mul(61 | x)) ^ x;
        ((x ^ (x >> 14)) as f64 / 4_294_967_296.0) as f32
    }
}

pub(crate) fn grains(points: usize) -> Vec<Grain> {
    let mut rnd = seeded(points);
    let main = (points as f64 * 3.4).floor() as usize;
    // finer dust close to the line that gathers in while she does something
    let fine = (points as f64 * 2.4).floor() as usize;
    let mut out = Vec::with_capacity(main + fine);
    for (all, extra) in [(main, false), (fine, true)] {
        let (mut i, mut n) = (0, 0);
        while i < all {
            // (the last round takes what would be too few for one)
            let of = match ROUNDS[n % 3] {
                k if all - i < k + 6 => all - i,
                k => k,
            };
            // what those of one round have in common: how fast they go, how large they are, how far beside the line they lie, but for a hair, and how much of a voice they hear
            // (every fifth of them strays, and three of four of those outside)
            let stray = !extra && n % 5 == 3;
            let side = if n / 5 % 4 == 2 { -0.7 } else { 1. };
            let first = rnd() * TAU;
            let (s, v) = if extra { (0.4 + rnd().powi(2) * 0.9, 0.3 + rnd() * 0.8) } else { (0.55 + rnd().powi(2) * 1.3, (0.35 + rnd() * 0.9) * if rnd() < 0.85 { 1. } else { -0.5 }) };
            let beside = if stray { side * (0.07 + rnd().powi(2) * 0.3) } else { (rnd() + rnd() + rnd() - 1.5) * if extra { 0.06 } else { 0.085 } };
            let hears = 0.35 + rnd() * 0.9;
            for k in 0..of {
                let o = beside * (0.78 + 0.44 * rnd());
                let a = first + (k as f32 + LOOSE * (rnd() - 0.5)) / of as f32 * TAU;
                let ph = rnd() * TAU;
                let rate = 0.7 + 0.9 * if extra { rnd() } else { (ph % 1.).abs() };
                out.push(Grain { a, o, s, v, ph, k: hears, faint: if stray { 0.55 } else { 1. }, rate, extra, place: i as f32 / all as f32 });
            }
            (i, n) = (i + of, n + 1);
        }
    }
    out
}

/// What chance leaves of a side in how far out the dust lies: how far out it is in each direction, as one sees it, and of that everything that is no circle, up to four waves round it. Every dot is moved by that much, a
/// hair, and the ring is round. (It is the picture that is evened, so whatever they do in it, in a new way of moving too, it stays a circle.)
fn even(seen: &mut [(usize, Seen)], line: f32) {
    const N: usize = 24;
    const WAVES: usize = 4;
    // (one alone has no sides)
    if seen.len() < 2 * N {
        return;
    }
    let turn: [(f32, f32); N] = std::array::from_fn(|k| (k as f32 / N as f32 * TAU).sin_cos());
    let at = |a: f32| {
        let at = (a / TAU).rem_euclid(1.) * N as f32;
        (at as usize % N, (at as usize + 1) % N, at.fract())
    };
    // (close to the line they lie on each other, most of all in a small one and where a light is, and one sees less of each: how much lies there, by how far out it is and by the direction)
    const B: usize = 24;
    let bin = |r: f32| ((r / line - 0.64) / 0.03).clamp(0., B as f32 - 1.) as usize;
    let (mut out, mut round) = ([0f32; B], [1e-6f32; N]);
    for (_, d) in seen.iter() {
        let covers = d.light * d.size * d.size * PI / 4.;
        out[bin(d.r)] += covers;
        round[at(d.a).0] += covers;
    }
    let all = round.iter().sum::<f32>();
    out.iter_mut().enumerate().for_each(|(b, o)| *o /= TAU * line * (0.655 + 0.03 * b as f32) * 0.03 * line);
    let seen_of = |r: f32, k: usize| {
        let crowd = out[bin(r)] * round[k] * N as f32 / all;
        if crowd > 0.01 { (1. - (-crowd).exp()) / crowd } else { 1. }
    };
    // (what is moved is seen a little otherwise: the second time it is right)
    for _ in 0..3 {
        let mut all = [(0f32, 0f32); N];
        for (_, d) in seen.iter() {
            let (k, next, f) = at(d.a);
            let (off, weighs) = (d.r - line, d.light * d.size * d.size * seen_of(d.r, k));
            for (k, much) in [(k, weighs * (1. - f)), (next, weighs * f)] {
                all[k] = (all[k].0 + off * much, all[k].1 + much);
            }
        }
        // (where hardly any lie nothing is known)
        let sum = all.iter().fold((0., 1e-6), |s, d| (s.0 + d.0, s.1 + d.1));
        let (mean, few) = (sum.0 / sum.1, 0.02 * sum.1 / N as f32);
        // (a direction is what lies in it and beside it, as an eye takes it: with a few dots in each it would be chance again)
        let out: [f32; N] = std::array::from_fn(|k| {
            let s = [(0, 3.), (1, 2.), (N - 1, 2.), (2, 1.), (N - 2, 1.)].iter().fold((mean * few, few), |s, (d, much)| { let o = all[(k + d) % N]; (s.0 + o.0 * much, s.1 + o.1 * much) });
            s.0 / s.1
        });
        let mut sides = [0f32; N];
        for n in 1..=WAVES {
            let (a, b) = out.iter().enumerate().fold((0., 0.), |s, (k, o)| (s.0 + o * turn[k * n % N].1, s.1 + o * turn[k * n % N].0));
            sides.iter_mut().enumerate().for_each(|(k, side)| *side += (a * turn[k * n % N].1 + b * turn[k * n % N].0) * 2. / N as f32);
        }
        for (_, d) in seen.iter_mut() {
            let (k, next, f) = at(d.a);
            d.r -= sides[k] + (sides[next] - sides[k]) * f;
        }
    }
}

/// How far each of her lights is behind the first of them when she thinks so hard, 0 to 1. One is always there; the second falls back from it until it is across, and from there on, while that
/// makes room, the third.
fn behind_the_first(hard: f32) -> [f32; 3] {
    let (second, third) = (hard.clamp(0., 0.5), (hard.clamp(0., 1.) - 0.5).max(0.));
    [0., TAU * (second + third / 3.), TAU * third * 2. / 3.]
}
/// How much of a light is seen at `a`, whose head is at `head` and whose tail ends as fast as that: all of it at its head, and a little before it.
fn lit(head: f32, a: f32, tail: f32) -> f32 {
    let behind = (head - a).rem_euclid(TAU);
    if behind < PI { (-behind * tail).exp() } else { (-(TAU - behind).powi(2) * 14.).exp() }
}

/// How much there is of the light that comes and goes at the top while she waits, at `t` seconds.
pub(crate) fn waiting(t: f32) -> f32 {
    0.5 - 0.5 * (t / COMES_AND_GOES * TAU).cos()
}

/// Where one dot is, and how it looks: the sine and the cosine of its angle and that itself, how far from the middle it is, how large, and how much of it is there. In points.
#[derive(Clone, Copy)]
pub(crate) struct Seen {
    pub at: (f32, f32),
    pub a: f32,
    pub r: f32,
    pub size: f32,
    pub light: f32,
}

/// One ring: its grains and where its motion stands.
#[derive(Clone)]
pub struct Ring {
    points: usize,
    grains: Vec<Grain>,
    mode: Mode,
    /// How much of each way there is in how they move now. All of them together are always one.
    ways: [Motion; WAYS],
    /// The voice in it: as it was said last, and as it is seen.
    level: f32,
    eased: f32,
    /// How far round it has turned, and how fast it does; the clock of what goes by itself in it, and how fast that goes; the clock of its lights.
    spin: f32,
    turns: f32,
    lives: f32,
    pace: f32,
    tips: f32,
    t: f32,
    acc: f32,
    /// How hard she thinks: as it was said, and as it is seen.
    asked: f32,
    hard: Motion,
    /// How much is there of what she fetches.
    there: Motion,
    hist: [f32; HIST],
    head: usize,
    /// It goes over into something else, 0 to 1 and back.
    passes: Motion,
}

impl Ring {
    /// A new ring of `points`, at rest.
    pub fn new(points: usize) -> Self {
        Ring::settled(points, Mode::Idle, 0.)
    }

    /// A ring that has been in `mode` for ever, at `t` seconds: gone over into it, turned as far as it turns by `t`. (A ring in one mode is then a function of
    /// `t` alone: drawn afresh or stepped on from earlier, it stands the same.)
    pub fn settled(points: usize, mode: Mode, t: f64) -> Self {
        let mut r = Ring {
            points,
            grains: grains(points),
            mode,
            ways: [Motion::at(0.); WAYS],
            level: 0.,
            eased: 0.,
            spin: 0.,
            turns: 0.,
            lives: 0.,
            pace: 1.,
            tips: 1.,
            t: 0.,
            acc: 0.,
            asked: HARD,
            hard: Motion::at(HARD),
            there: Motion::at(0.),
            hist: [0.; HIST],
            head: 0,
            passes: Motion::at(0.),
        };
        r.settle(mode, t);
        r
    }

    fn settle(&mut self, mode: Mode, t: f64) {
        let t = t.rem_euclid(3600.);
        self.mode = mode;
        self.rest();
        self.ways = std::array::from_fn(|w| Motion::at(f32::from(u8::from(w == mode.way() as usize))));
        self.turns = mode.turns(0.);
        self.spin = (t * f64::from(self.turns)) as f32;
        self.pace = mode.pace();
        self.tips = mode.tips();
        self.lives = (t * f64::from(self.pace)) as f32;
        self.t = t as f32;
        self.hard.set(self.goes_to());
        self.there.set(self.there.target);
        self.passes.set(0.);
    }

    pub fn points(&self) -> usize {
        self.points
    }
    pub fn mode(&self) -> Mode {
        self.mode
    }
    /// Change what she does: from where every dot is they go over into it.
    pub fn set(&mut self, mode: Mode) {
        if mode.way() != self.mode.way() {
            self.passes.velocity = PASSES_AT;
        }
        self.mode = mode;
    }
    /// How hard she thinks, from 0 (a little) to 1 (as hard as she can). It is only seen while she does, and goes over to that softly, from where it is by now: whoever pulls at her level can
    /// say it in every picture.
    pub fn hard(&mut self, hard: f32) {
        self.asked = hard.clamp(0., 1.);
    }
    /// So much is there of what she fetches, 0 to 1: as far the circle is closed to a line, once she is seen to fetch.
    pub fn fetched(&mut self, share: f32) {
        self.there.target = share.clamp(0., 1.);
    }
    /// The same for whoever says it in every picture, and softly: it is seen as far as that at once.
    pub(crate) fn closes(&mut self, share: f32) {
        self.there.set(share.clamp(0., 1.));
    }
    /// It is on its way from one thing she does to another.
    pub(crate) fn goes_over(&self) -> bool {
        !self.over()
    }
    fn goes_to(&self) -> f32 {
        if self.mode == Mode::Load { 0. } else { self.asked }
    }
    /// The voice it hears, 0 … 1 (the loudest since it last fell back).
    pub fn push(&mut self, level: f32) {
        let l = level.clamp(0., 1.);
        // (softly: what is as loud as the room is a third of itself, a voice all of it)
        self.level = self.level.max(l * l / (l + HEARS) * (1. + HEARS));
    }
    /// No voice in it and nothing of one left to fall back (it is off the screen).
    pub fn rest(&mut self) {
        self.level = 0.;
        self.eased = 0.;
        self.hist = [0.; HIST];
    }

    /// Let `dt` seconds pass. Steps of at most a twentieth of a second, as ring.js clamps a
    /// frame's; after a second or more away it stands as if it had been in its mode all along. For somebody who wants no motion it stands (`STILL`).
    pub fn step(&mut self, dt: f32) {
        if !moving(self.mode) {
            self.settle(self.mode, STILL);
            if self.mode == Mode::Speak {
                (self.eased, self.hist) = (STILL_SPEAKS, [STILL_SPEAKS; HIST]);
            }
            return;
        }
        if dt >= 1. {
            let t = self.t as f64 + dt as f64;
            self.settle(self.mode, t);
            return;
        }
        let mut left = dt.max(0.);
        while left > 0. {
            let d = left.min(0.05);
            self.tick(d);
            left -= d;
        }
    }

    /// Move it on to `t` seconds (a clock that only goes forward; a step back starts afresh).
    pub fn advance_to(&mut self, t: f64) {
        let t = t.rem_euclid(3600.) as f32;
        if t < self.t - 0.001 {
            self.settle(self.mode, t as f64);
        } else {
            self.step(t - self.t);
        }
    }

    fn tick(&mut self, dt: f32) {
        self.t += dt;
        let rate = if self.level > self.eased { 14. } else { 4.5 };
        self.eased += (self.level - self.eased) * (1. - (-dt * rate).exp());
        self.level *= (-dt * 2.6).exp();
        self.acc += dt;
        while self.acc > 1. / 60. {
            self.hist[self.head] = self.eased;
            self.head = (self.head + 1) % HIST;
            self.acc -= 1. / 60.;
        }
        // (as long as nobody sees her lights they are where they will be)
        self.hard.target = self.goes_to();
        if self.ways[Way::Thinks as usize].value < 0.01 {
            self.hard.set(self.hard.target);
        }
        self.there.step(dt, &COMES, 0.0005);
        for (w, way) in self.ways.iter_mut().enumerate() {
            way.target = f32::from(u8::from(w == self.mode.way() as usize));
            way.step(dt, &GOES_OVER, 0.001);
        }
        // (what is to come to a stop does)
        let goes_to = |is: f32, to: f32| if (to - is).abs() < 0.002 { to } else { is + (to - is) * (1. - (-dt * 5.).exp()) };
        self.turns = goes_to(self.turns, self.mode.turns(self.eased));
        self.pace = goes_to(self.pace, self.mode.pace());
        self.tips = goes_to(self.tips, self.mode.tips());
        self.spin += dt * self.turns;
        self.lives += dt * self.pace;
        self.hard.step(dt, &GETS_HARD, 0.002);
        self.passes.step(dt, &PASSES, 0.002);
    }

    /// It moves without news: always, unless motion is reduced or everything in it has come to a stop.
    pub fn lively(&self) -> bool {
        moving(self.mode) && (self.mode != Mode::Stopped || !self.over() || self.pace > 0. || self.turns > 0.)
    }
    /// It has gone over into what she does now.
    fn over(&self) -> bool {
        self.ways.iter().all(|w| w.value == w.target) && self.passes.value == 0. && (self.mode.way() != Way::Thinks || self.hard.value == self.goes_to())
    }

    /// u: 0 now … 1 the oldest.
    fn past(&self, u: f32) -> f32 {
        let back = (u * (HIST as f32 - 1.)).round().clamp(0., HIST as f32 - 1.) as usize;
        self.hist[(self.head + 2 * HIST - 1 - back) % HIST]
    }

    /// Draw it centred on (cx, cy), `size` across (points), in `ink`, with the grain and fineness
    /// a ring of that size has on the phone's pixels (heavier grains when small, so
    /// it weighs what the Mac's does).
    pub fn draw(&self, cv: &mut Canvas, cx: f32, cy: f32, size: f32, ink: Color) {
        self.draw_faint(cv, cx, cy, size, ink, 1.);
    }
    /// The same at `alpha`.
    pub fn draw_faint(&self, cv: &mut Canvas, cx: f32, cy: f32, size: f32, ink: Color, alpha: f32) {
        // the box it never leaves, device px
        let half = size / 2.;
        let frame = [(cx - half) * SCALE, (cy - half) * SCALE, (cx + half) * SCALE, (cy + half) * SCALE];
        let clip = cv.clip();
        if frame[2] <= clip.x0 as f32 || frame[0] >= clip.x1 as f32 || frame[3] <= clip.y0 as f32 || frame[1] >= clip.y1 as f32 {
            return;
        }
        self.dots(size, |_, (x, y), large, light| {
            let light = light * alpha;
            if light > 0.004 {
                dot(cv, frame, (cx + x) * SCALE, (cy + y) * SCALE, large / 2. * SCALE, ink, light);
            }
        });
    }
    /// The same on its way together into one place, `down` points under its middle (a flower's seed): `t` of that is over. Each dot in its own time, down first and in as it goes.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_falling(&self, cv: &mut Canvas, (cx, cy): (f32, f32), size: f32, ink: Color, alpha: f32, down: f32, t: f32) {
        let half = size / 2.;
        let frame = [(cx - half) * SCALE, (cy - half) * SCALE, (cx + half) * SCALE, (cy + half) * SCALE];
        self.dots(size, |i, (x, y), large, light| {
            let late = 0.35 * (i as f32 * 0.618_034).fract();
            let u = smooth(0., 1., (t - late) / (1. - late));
            let light = light * alpha * (1. - smooth(0.80, 1., u));
            if light > 0.004 {
                dot(cv, frame, (cx + x * (1. - u * u)) * SCALE, (cy + y + (down - y) * u) * SCALE, large / 2. * SCALE, ink, light);
            }
        });
    }
    /// Every dot of a ring of `size` as it is to be seen: which one, where it is from the middle, how large, and how much of it is there.
    fn dots(&self, size: f32, mut put: impl FnMut(usize, (f32, f32), f32, f32)) {
        self.each(size, |_, g| Some(self.turned_to(g)), |i, d| put(i, (d.at.1 * d.r, d.at.0 * d.r), d.size, d.light));
    }

    /// Where on the circle a grain is by now.
    fn turned_to(&self, g: &Grain) -> f32 {
        g.a + self.spin * g.v * 0.5
    }
    /// Where the soft light is that goes round in a small one at rest (rad, clockwise from the right): for what she lights.
    pub fn lamp(&self) -> f32 {
        (self.lives * TAU / ROUND_AT_REST).rem_euclid(TAU)
    }
    /// How far round it has gone, and the angle of the first of her lights.
    pub(crate) fn turned(&self) -> (f32, f32) {
        (self.spin, (self.t * LIGHT).rem_euclid(TAU))
    }

    /// Every grain that is seen, in a ring of `size`: which one it is, and how. `turned`: the angle it is at; None: this one is not in it.
    pub(crate) fn each(&self, size: f32, turned: impl Fn(usize, &Grain) -> Option<f32>, mut put: impl FnMut(usize, Seen)) {
        let (t, lives) = (self.t, self.lives);
        let [rests, listens, thinks, speaks, makes, fetches, waits, fell] = self.ways.map(|w| w.value.clamp(0., 1.));
        let (small, alive) = (small_is(size), small_is(size) * self.tips);
        let breathe = 1. + self.pace.min(1.) * (0.028 * (lives * 0.82).sin() + 0.011 * (lives * 1.93 + 1.3).sin());
        // (a voice moves all of the circle, hers much and one's own a little. One hears a low voice as half as loud as a loud one, and so it is seen)
        let line = size * LINE * breathe * (1. + self.eased.powf(0.7) * ((0.20 + 0.10 * alive) * speaks + (0.05 + 0.05 * alive) * listens));
        // (small, it breathes so that one sees it, stands closer while it listens, and draws together as it goes over into something else)
        let passes = self.passes.value.clamp(0., 1.);
        let line = line * (1. + alive * (0.045 * rests * (lives * TAU / BREATH).sin() - 0.06 * listens - DRAWS_IN * passes));
        // (beyond half of the room there is to the edge of its box they come ever nearer to it, and never there)
        let half = (size / 2. - line - 1.).max(0.5) / 2.;
        let (ring, px) = (size, grain_of(size, small));
        // ---- her lights
        let heads = behind_the_first(self.hard.value).map(|behind| t * LIGHT - behind);
        let tail = TAIL.0 + (TAIL.1 - TAIL.0) * self.hard.value.clamp(0., 1.);
        // ---- the one at the top, while she waits
        let comes = waiting(t);
        // (the voice's history is looked up round the ring only when there is one)
        let voiced = listens + speaks > 0.001 && self.hist.iter().any(|&h| h > 0.0005);
        // (what of a voice is louder or lower than all of it lately: that is what one sees run round)
        let mean = if voiced { self.hist.iter().sum::<f32>() / HIST as f32 } else { 0. };
        let (joins, share) = (listens + thinks + makes + fetches, self.there.value);
        // (small, how much nearer one side of it is, and which: that turns, against the dust)
        let tipped = alive * self.ways.iter().zip(TIPPED).map(|(w, t)| w.value * t).sum::<f32>();
        let turns = -0.9 * self.spin - 0.35 * lives;
        let mut seen = Vec::with_capacity(self.grains.len());
        for (i, d) in self.grains.iter().enumerate() {
            // (small, only the first rounds of them, so what is left lies as evenly)
            let few = if small > 0. { ((1. - small * (1. - FEW) - d.place) * 12.).clamp(0., 1.) } else { 1. };
            let there = few * if d.extra { joins * 0.85 } else { 1. };
            if there < 0.01 {
                continue;
            }
            let Some(a) = turned(i, d) else { continue };
            let (s, c) = a.sin_cos();
            // how close to the line they lie, how large they are, how bright: each way has its own of these. (None of them says how far out: that is the line, for all of them.)
            // (small, a soft light goes round in it at rest; but in a key, where it is a sign among signs, all of it is as strong as those)
            let calm = small - alive;
            let lamp = alive * (0.5 + 0.5 * (a - lives * TAU / ROUND_AT_REST).cos()).powi(2);
            let mut look = [(1. + 0.2 * alive) * rests + fell, 0.85 * fell + (0.85 + 0.22 * lamp + 0.12 * calm) * rests, (0.72 - 0.25 * alive + 0.55 * lamp + 0.24 * calm) * rests + 0.26 * fell];
            let mut way = |much: f32, own: [f32; 3]| look.iter_mut().zip(own).for_each(|(l, o)| *l += much * o);
            if listens > 0.001 {
                // (from the top down both sides, in two thirds of a second)
                let down = c.atan2(-s).abs() / PI;
                let l = if voiced { self.past(down) } else { 0. };
                // (small, the light runs in how much louder that is than all of it; and while nobody speaks something runs down it now and then: she is all ears)
                let ears = 0.30 * (-((down - (t / LISTENS_EVERY).fract() * 1.5 + 0.25) / 0.17).powi(2)).exp() * (1. - (self.eased * 5.).min(1.));
                let runs = alive * (0.45 * l + 1.5 * (l - mean) + ears).clamp(-0.35, 1.);
                // (all round it they part as loud as it is: what lies far from the line already goes less far, or it would be flung away)
                let part = 3.1 * mean * d.k * (1. - (d.o.abs() - 0.08).clamp(0., 0.2) * 3.2);
                way(listens, [0.42 + part * (1. - 0.4 * alive), 0.84 + 0.36 * l + 0.12 * runs.max(0.), 0.62 + 0.38 * l + 0.30 * runs]);
            }
            if thinks > 0.001 {
                let near = heads.iter().map(|&head| lit(head, a, tail)).fold(0., f32::max);
                way(thinks, [1.15 - 0.70 * near, 0.80 + (0.52 + 0.12 * alive) * near, 0.19 + 0.81 * near]);
            }
            if speaks > 0.001 {
                // (what lies farther out hears it a little later, and it goes outwards)
                let l = if voiced { self.past((d.o.abs() * 1.3).min(1.)).powf(0.7) } else { 0. };
                way(speaks, [if d.o > 0. { 1. + (2.2 - 0.6 * alive) * l * d.k * (1. - (d.o - 0.08).clamp(0., 0.2) * 2.4) } else { 1. - 0.5 * l }, 0.85 + 0.30 * l, 0.72 + 0.28 * l]);
            }
            if makes > 0.001 {
                let near = lit(heads[0], a, MAKES_TAIL);
                // (they are laid one after the other, a line behind the light: what lay there longest comes loose, and is laid again where the light is)
                let since = (heads[0] - a).rem_euclid(TAU) / TAU;
                let loose = smooth(0.44, 0.78, since) * (1. - smooth(0.93, 1., since));
                way(makes, [0.08 + 1.05 * loose, 0.90 + 0.40 * near - 0.12 * loose, (0.80 + 0.20 * near) * (1. - 0.76 * loose)]);
            }
            if fetches > 0.001 {
                // (what is there is a line, from the top on; in the rest of it the light goes round)
                let at = (a / TAU + 0.25).rem_euclid(1.);
                let line = if share > 0.998 { 1. } else { ((share - at) / 0.03 + 0.5).clamp(0., 1.) * (at / 0.02).min(1.) };
                let near = lit(heads[0], a, MAKES_TAIL) * (1. - 0.8 * line);
                let (dust, line) = ([1. - 0.3 * near, 0.82 + 0.4 * near, (0.25 + 0.75 * near) * if d.extra { 0.5 } else { 1. }], [[0.08, 1. + 0.2 * near, 0.95], [line; 3]]);
                way(fetches, std::array::from_fn(|k| dust[k] + (line[0][k] - dust[k]) * line[1][k]));
            }
            if waits > 0.001 {
                let off = (a + PI / 2. + PI).rem_euclid(TAU) - PI;
                let near = comes * (-(off / AT_THE_TOP).powi(2)).exp();
                way(waits, [0.85 - 0.35 * near, 0.85 + 0.35 * near, 0.18 + alive * (0.02 + 0.07 * comes) + (0.82 - 0.09 * alive) * near]);
            }
            let [gather, large, bright] = look;
            let bright = bright * (1. + 0.35 * alive * passes);
            let own = self.pace.min(1.) * (0.02 * (lives * 1.3 * d.rate + d.ph).sin() + 0.008 * (lives * 0.6 + d.ph * 2.).sin());
            // (small, the dust goes round the line as well: out, near, in, far)
            let (rises, beside) = if alive > 0. { (lives * 1.5 * d.rate + d.ph * 5.).sin_cos() } else { (0., 1.) };
            let gather = gather * (1. - 0.4 * alive * passes);
            // (small, what strays far from the line does not stray as far: there it is no dust, but a ragged edge)
            let o = d.o - d.o.signum() * 0.6 * small * (d.o.abs() - 0.10).max(0.);
            let mut off = line * (o * gather * (1. + alive * (0.55 * beside.max(0.) - 0.45 * (-beside).max(0.) + 0.05)) + own);
            if off > half {
                off = half + (off - half) / (1. + (off - half) / half);
            }
            let size = (px * 2.6).min(px * d.s * large * (1. + 0.06 * (lives * 1.1 * d.rate + d.ph).sin()));
            let shimmer = 0.94 + 0.06 * (lives * 0.9 * d.rate + d.ph * 3.).sin();
            let light = (bright * shimmer * if d.faint < 1. { 0.7 } else { 1. } * (1. - (d.o.abs() * 1.2).min(0.45))).min(1.) * there;
            let (mut a, mut at) = (a, (s, c));
            if fell > 0.001 {
                // (they fall apart, out and in and along it, on every side alike)
                let (dx, dy) = fallen(i, ring);
                (off, a) = (off + dx * fell, a + dy * fell / line);
                at = a.sin_cos();
            }
            let near = tipped * (a - turns).sin() + alive * d.o.abs() * gather * rises;
            let (size, light) = if alive > 0. { (size * (1. + NEARER.0 * near).max(0.5), (light * (1. + NEARER.1 * near)).clamp(0., 1.)) } else { (size, light) };
            seen.push((i, Seen { at, a, r: line + off, size, light }));
        }
        even(&mut seen, line);
        seen.into_iter().for_each(|(i, d)| put(i, d));
    }
}

/// The circle's radius, of the ring's size.
const LINE: f32 = 0.33;
/// The moment a ring stands at for somebody who wants no motion: her light is between one and two o'clock, and the one she waits with is all there.
const STILL: f64 = 7.;
/// And so much of her voice is in it.
const STILL_SPEAKS: f32 = 0.6;

/// How much of a small one a ring of `size` is, 0 to 1.
fn small_is(size: f32) -> f32 {
    1. - ((size - SMALL.0) / (SMALL.1 - SMALL.0)).clamp(0., 1.)
}
fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// How large a grain is in a ring of `size`: heavier when that is small, so it weighs what the Mac's does.
fn grain_of(size: f32, small: f32) -> f32 {
    let fine = if size <= 44. { 0.8 } else { (0.8 + 0.2 * (size - 44.) / 46.).min(1.) };
    // (from a small one's grain to a large one's over some way: one that grows, as from a word at the top, must not jump)
    let heavy = 2.1 - 0.65 * ((size - 48.) / 42.).clamp(0., 1.);
    (size / 170. * heavy).max(1.) * fine * (1. + (THICK - 1.) * small)
}
/// How far dot `i` of a ring of `size` falls when it lets go of the line: a few points, any way.
pub(crate) fn fallen(i: usize, size: f32) -> (f32, f32) {
    let k = (size / 130.).clamp(0.22, 1.15);
    // (two numbers whose multiples lie evenly: as many of them go out as in, on every side)
    let (s, c) = ((i as f32 * 0.618_034).fract() * TAU).sin_cos();
    let far = (1.6 + 5.0 * (i as f32 * 0.754_878).fract()) * k;
    (c * far, s * far)
}

/// A grain: a disc of radius `r` centred on (x, y), device pixels, at opacity `op`, cut to
/// `frame` (left, top, right, bottom).
fn dot(cv: &mut Canvas, frame: [f32; 4], x: f32, y: f32, r: f32, ink: Color, op: f32) {
    covers(frame, x, y, r, |px, py, cover| cv.blend(px, py, ink, cover * op));
}

/// How much of each pixel a grain covers. Under two device pixels across it is a square of the
/// same area with its coverage per pixel (closely the disc's own at that size, for a third of
/// the work); larger, a disc with a soft edge.
#[inline(always)]
pub(crate) fn covers(frame: [f32; 4], x: f32, y: f32, r: f32, mut put: impl FnMut(i32, i32, f32)) {
    if r < 1. {
        let h = r * 0.886_226_9; // half the side of a square of the disc's area (√π / 2)
        let (l, t, rr, b) = ((x - h).max(frame[0]), (y - h).max(frame[1]), (x + h).min(frame[2]), (y + h).min(frame[3]));
        if rr <= l || b <= t {
            return;
        }
        for py in t.floor() as i32..b.ceil() as i32 {
            let cy = ((py as f32 + 1.).min(b) - (py as f32).max(t)).clamp(0., 1.);
            for qx in l.floor() as i32..rr.ceil() as i32 {
                let cx = ((qx as f32 + 1.).min(rr) - (qx as f32).max(l)).clamp(0., 1.);
                put(qx, py, cx * cy);
            }
        }
        return;
    }
    let (x0, y0) = ((x - r - 0.5).max(frame[0]).floor() as i32, (y - r - 0.5).max(frame[1]).floor() as i32);
    let (x1, y1) = ((x + r + 0.5).min(frame[2]).ceil() as i32, (y + r + 0.5).min(frame[3]).ceil() as i32);
    for py in y0..y1 {
        let dy = py as f32 + 0.5 - y;
        for qx in x0..x1 {
            let dx = qx as f32 + 0.5 - x;
            let cover = (r + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0., 1.);
            if cover > 0. {
                put(qx, py, cover);
            }
        }
    }
}

/// In a key, before a word (28 December, the owner: "why so bad padding between the ring and text"): it is drawn in this box, and what one sees of it is so wide, as high as the words' own line. Whoever counts space counts it from that,
/// never from the box, which is wider and of which one sees nothing. So far from it the first letter is: as far as from every other sign in a key (they have 3.5 free beside them in a box of 22, and 8 after that).
pub const KEY_BOX: f32 = 26.;
pub const KEY_WIDE: f32 = 20.;
pub const KEY_APART: f32 = 11.5;
/// (A word is printed so far inside its own box, at either end.)
const LETTER: f32 = 1.;
/// So much of a key such a ring takes from its word.
pub const KEY_AHEAD: f32 = KEY_WIDE + KEY_APART - LETTER;
/// Where the two of them stand, in the middle of `x` to `x + w` together: the middle of the ring, and where a word `word` wide begins.
pub fn in_key(x: f32, w: f32, word: f32) -> (f32, f32) {
    let left = ((x + (w - (KEY_WIDE + KEY_APART + word - 2. * LETTER)) / 2.) * SCALE).round() / SCALE;
    (left + KEY_WIDE / 2., left + KEY_AHEAD)
}
/// It in such a key, its middle at (cx, cy).
pub fn draw_in_key(cv: &mut Canvas, cx: f32, cy: f32, t: f64, ink: Color) {
    draw(cv, cx, cy, KEY_BOX, Mode::Hand, t, ink);
}

/// The time a ring goes by that is to be the same in two programs (the top edge's grows into the one on Violet's page): the phone's clock,
/// in seconds.
pub fn clock() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// A ring drawn by [`draw`]: where it stood, how large, and when it was last drawn.
struct Kept {
    cx: f32,
    cy: f32,
    size: f32,
    t: f64,
    ring: Ring,
}

thread_local! {
    static KEPT: RefCell<Vec<Kept>> = const { RefCell::new(Vec::new()) };
}

/// The points a ring of `size` is made of: the agent's large ring is 150, every other 90.
fn points_for(size: f32) -> usize {
    if size >= 170. { FIRST_POINTS } else if size >= 120. { TALK_POINTS } else { POINTS }
}

/// Draw the ring centred at (cx, cy) points, `size` points across, at `t` seconds, in `ink`.
///
/// While its mode stays, the ring is a function of `t` alone. Each ring on the screen keeps its
/// own state here (found again by its size and the nearest place, so one that moves, as a key
/// riding on the keyboard does, is the same ring), and a mode that changes blends over 0.4 s
/// as ring.js blends it. A ring not drawn for two seconds is forgotten.
pub fn draw(cv: &mut Canvas, cx: f32, cy: f32, size: f32, mode: Mode, t: f64, ink: Color) {
    draw_heard(cv, (cx, cy), size, mode, 0., t, ink);
}
/// The same with a voice in it, so loud (0 to 1).
pub fn draw_heard(cv: &mut Canvas, at: (f32, f32), size: f32, mode: Mode, voice: f32, t: f64, ink: Color) {
    kept(cv, at, size, mode, t, ink, |ring| ring.push(voice));
}
/// The same while she makes or fetches something: closed to a line from its top, clockwise, as far as `share`.
pub fn draw_closing(cv: &mut Canvas, at: (f32, f32), size: f32, share: f32, t: f64, ink: Color) {
    kept(cv, at, size, Mode::Fetch, t, ink, |ring| ring.closes(share));
}
fn kept(cv: &mut Canvas, (cx, cy): (f32, f32), size: f32, mode: Mode, t: f64, ink: Color, told: impl FnOnce(&mut Ring)) {
    KEPT.with(|kept| {
        let mut kept = kept.borrow_mut();
        kept.retain(|k| t >= k.t - 0.5 && t - k.t < 2.);
        // the same ring: the same size, the nearest that has not been drawn at this `t` yet (or
        // the very one at this place, drawn again in the same frame)
        let mut best: Option<(usize, f32)> = None;
        for (i, k) in kept.iter().enumerate() {
            if (k.size - size).abs() > 0.5 {
                continue;
            }
            let far = (k.cx - cx).abs() + (k.cy - cy).abs();
            if (k.t - t).abs() < 1e-6 && far > 0.5 {
                continue;
            }
            if best.is_none_or(|(_, f)| far < f) {
                best = Some((i, far));
            }
        }
        let i = match best {
            Some((i, _)) => i,
            None => {
                if kept.len() >= 12 {
                    kept.remove(0);
                }
                kept.push(Kept { cx, cy, size, t, ring: Ring::settled(points_for(size), mode, t) });
                kept.len() - 1
            }
        };
        let k = &mut kept[i];
        k.ring.set(mode);
        told(&mut k.ring);
        k.ring.advance_to(t);
        k.cx = cx;
        k.cy = cy;
        k.t = t;
        k.ring.draw(cv, cx, cy, size, ink);
    })
}

/// Whether the ring moves (it always does unless motion is reduced: then there is one picture of each state): the caller keeps
/// drawing frames while this is true.
pub fn moving(_mode: Mode) -> bool {
    !super::look().is("reduce", "on")
}

#[cfg(test)]
mod tests;
