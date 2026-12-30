//! Violet's liquid at the edge of the glass, beside the power key (or, where the look puts it there, over the camera). Display draws it, over
//! whatever application is in front.
//!
//! It is two things, and where they touch they are one (`Outline::at`):
//!
//! * **What stands at the key** while she listens: a drop that looks fifteen points out of the edge. It breathes, and now and then it bulges
//!   once, to say that it can be pulled.
//! * **The body** that comes in over the glass, and goes back. It is the liquid's one shape (belly.rs): a tongue with a full round head and wide
//!   shoulders. How far in its tip is (`tip`) and how fast that goes (`more`) say all of it. So whatever happens to it, it is never one big arc,
//!   never a point, and there is no form it turns over into another from. (26 December, the owner: "too point, not enough falloff",
//!   "sometimes it still glitches from one state to another"; of one arc from end to end: "I don't want it to feel like a big circle".)
//!
//! **In a hand** its head is where the finger is, wherever along the edge that is, and its line goes through the fingertip, from the first moment
//! on, carried on to the refresh the picture is for. A finger from the edge has come a little way before it is known to be one: the body comes out to it over seventy
//! milliseconds, starting from nothing and with the finger's own speed, so there is no seam.
//!
//! **By itself** it goes on the liquid's one law (`Glide`), from where it is and as fast as it is: over all of the glass, or into the edge. Both
//! ways it aims past where it is seen to go, so it is there at a pace and nothing of it creeps.
//!
//! **Her page** is never cut by it. Coming, the black lies over all of the glass first, and she comes up in it; going, she sinks into it, and
//! then it goes. What the glass shows round it all that time is the server's (`Compositor::held`).
use super::super::belly::{self, smax, smooth, Belly, Edge, Glide};
use super::super::{expf, sinf};

const SCALE: f32 = 2.0;
const W: f32 = 360.0;
const H: f32 = 800.0;

// ---- the body

/// How quick it goes by itself (`Glide`, 1/s): over all of the glass; and into the edge, or back over the glass out of a hand from below.
pub const POURS: f32 = 12.0;
pub const CLOSES: f32 = belly::GOES_BACK;
/// How far in it is as a share of all its way, 0 the edge, 1 as far as it goes: from the share `COVERS` on all of the glass is under it, the rest is
/// out of sight. (The runtime counts a finger from below in these shares: device.rs `LIP_COVER`.)
pub use belly::COVERS;
/// Into the edge it aims past that by so much (points).
pub const PAST: f32 = 44.0;
/// Over so long (s) it comes out to a finger that came in from the edge, and over so long one that a new finger takes leans to that one.
const COMES: f32 = 0.07;
const TURNS: f32 = 0.2;
/// Its head is where the finger is, all but (`Edge::lean`), so that it is something in the hand wherever that takes hold; drawn from so far in to
/// so far (points) it leans to the middle of the edge, down to this share of that.
const LEANS: (f32, f32, f32) = (60.0, 360.0, 0.7);
/// Beside its head the finger has the line itself at its tip, and the head is ahead of it by no more than this (points).
const LEADS: f32 = 44.0;
/// The finger is where its line has brought it since its last report (that is up to a report old, now less, now more: an even way has to be even
/// in the pictures too), and so much further on (s) toward the refresh the picture is for. A finger that has said nothing for this long stands,
/// and over so much longer the body comes back under it.
const AHEAD: f32 = 0.010;
const STANDS: f32 = 0.014;
const SETTLES: f32 = 0.03;
/// How fast it goes is a mean of its reports over so long (s).
const SPEEDS: f32 = 0.02;
/// Let go it opens her page where the finger has it so far in (points), or would have a moment later at its speed; thrown in it opens, drawn back
/// it goes back, wherever it is.
pub const COMMIT: f32 = 96.0;
const CARRIES: f32 = 0.1;
const FLICK: f32 = 550.0;
const DRAWN_BACK: f32 = -300.0;
/// A finger that says nothing any more has stopped: after IDLE_GRACE s its speed is forgotten on IDLE_TAU (a pull held still and then let go is
/// no throw).
const IDLE_GRACE: f32 = 0.03;
const IDLE_TAU: f32 = 0.03;
/// Her page comes up in the black, and sinks into it, over so long (s).
const PAGE_COMES: f32 = 0.24;
const PAGE_GOES: f32 = 0.1;
/// Under a finger from the bottom edge her page is seen from the first of these shares of the way on and whole from the second.
pub const SEEN_FROM: f32 = 0.88;
const WHOLE_AT: f32 = 0.995;
/// Such a finger has it between these two.
const LIP: (f32, f32) = (0.02, 1.02);
/// The drop at the key and the body are one within so many points of each other.
const JOIN: f32 = 26.0;

// ---- the drop at the key: its resting form, as it was

/// The power key on the Moto G Play 2024: rows 261 to 334 at the right edge (points, measured from Motorola's renders, ±5).
pub const KEY_Y: f32 = 297.5;
pub const KEY_LEN: f32 = 72.0;
/// interactions::droplet (round 32): a liquid, not a box with fillets. From the edge an S to a flat middle, the middle, an S back. Each shoulder
/// is one cubic with its first handle on the edge EASE.0 of the shoulder before its end and its second on the plateau's line EASE.1 before its
/// end (tangent at both ends: no corner).
const EASE: (f32, f32) = (0.42, 0.62);
/// Alive: it breathes, and every BECKON_EVERY s it bulges once (a kick of BECKON points a second on the wobble spring).
const BREATH: f32 = 1.6;
const BREATH_RATE: f32 = 2.1;
const BECKON_EVERY: f32 = 3.2;
const BECKON: f32 = 150.0;
const WOBBLE: (f32, f32) = (0.5, 0.42);
/// The first beckon comes this long after it appears.
const FIRST_BECKON: f32 = 1.4;
/// Its own shape's spring (it comes, it returns); with the liquid round the screen as its form, critically damped.
const SHAPE: (f32, f32) = (0.34, 0.62);
const CALM: (f32, f32) = (0.6, 1.0);
/// When she has answered and her page is closed it swells by HINT_BY and back, with a beckon.
const HINT: (f32, f32) = (0.4, 1.0);
const HINT_BY: f32 = 10.0;
/// How quick it leaves into the edge (`Glide`).
const LEAVES: f32 = 22.0;
/// A press that moved less than this is a tap: it opens her page (the owner, 8 December).
const TAP_SLOP: f32 = 3.0;
/// Pushed this far back into the edge, she goes.
pub const PUSH_AWAY: f32 = 14.0;
/// Pulled, it comes along for the first of the way, and the body comes up out of the edge under it (points of the pull).
const ALONG: (f32, f32) = (20.0, 60.0);
const RISES: f32 = 40.0;
/// Springs come to rest within these of their place (points, points a second).
const PX: (f32, f32) = (0.01, 0.1);
/// Three dots on the black while she is there, GAP apart along the liquid, radius R: one after another swells from LOW of that to all of it, a
/// round every PERIOD s. They go as it is pulled (gone at GONE_AT points).
const DOT_R: f32 = 1.7;
const DOT_GAP: f32 = 7.0;
const DOT_LOW: f32 = 0.5;
const DOT_PERIOD: f32 = 1.2;
const DOT_GONE_AT: f32 = 22.0;

/// The drop's numbers on one edge.
#[derive(Clone, Copy)]
struct Shape {
    out: f32,
    plateau: f32,
    shoulder: f32,
    grows: f32,
    /// its middle along the edge
    mid: f32,
}
/// Beside the power key.
const SIDE: Shape = Shape { out: 15.0, plateau: 46.0, shoulder: 30.0, grows: 0.9, mid: KEY_Y };
/// Hanging from the middle of the top edge over the front camera (`agentDrop`: top), pulled down. The camera's hole is NOT measured on the phone:
/// middle 180 across and 18 down, radius 10, is the design's estimate; OUT reaches 39 down, past it.
const TOP: Shape = Shape { out: 39.0, plateau: 34.0, shoulder: 12.0, grows: 0.55, mid: 180.0 };
/// On the top one the dots lie this far down (under the camera), as it stands at rest.
const TOP_DOTS_AT: f32 = 33.5;

pub const HIDDEN: u8 = 0;
/// It stands at the key. (In these two the body may still be on its way back into the edge, out of a hand that let it go.)
pub const SHOWN: u8 = 1;
/// A finger has it.
pub const HELD: u8 = 2;
/// Over all of the glass, on its way there or waiting there for her page.
pub const LAUNCH: u8 = 3;
/// Her page comes up in it.
pub const FADE: u8 = 4;
/// Her page has left: it sinks into the black, and that goes back into the edge.
pub const CLOSING: u8 = 5;
/// Her page is held by a finger from the bottom edge: the body is where that finger has it.
pub const TRACK: u8 = 6;
/// Let go there short of closing: back over all of the glass.
pub const BACK: u8 = 7;

/// What a release did.
pub const NOTHING: u8 = 0;
pub const OPEN: u8 = 1;
pub const AWAY: u8 = 2;

#[derive(Clone, Copy, Default)]
struct Spr {
    x: f32,
    v: f32,
    to: f32,
    /// How hard it is pushed: that takes a moment to build up, so it sets off from nothing (the law of
    /// apps/lib/violet/src/faceplate/spring.rs, which says why; `LAW` is so much stiffer that it is there as soon as before).
    push: f32,
}

const LAW: f32 = 1.368;
const LAW_SWINGS: f32 = 1.28;

impl Spr {
    const fn at(x: f32) -> Self {
        Spr { x, v: 0.0, to: x, push: 0.0 }
    }
    fn step(&mut self, dt: f32, (response, ratio): (f32, f32), (near, slow): (f32, f32)) -> bool {
        if self.x == self.to && self.v == 0.0 {
            return false;
        }
        let w = core::f32::consts::TAU / response * if ratio < 1.0 { LAW_SWINGS } else { LAW };
        let h = dt / 8.0;
        for _ in 0..8 {
            let less = (1.0 + 2.0 * ratio) * w * self.push + (1.0 + 2.0 * ratio) * w * w * self.v + w * w * w * (self.x - self.to);
            self.push -= less * h;
            self.v += self.push * h;
            self.x += self.v * h;
        }
        if (self.x - self.to).abs() < near && self.v.abs() < slow {
            (self.x, self.v, self.push) = (self.to, 0.0, 0.0);
        }
        true
    }
    fn moving(&self) -> bool {
        self.x != self.to || self.v != 0.0
    }
}

/// The liquid's line at one moment: the drop at the key (how far out, half its plateau, its middle along the edge, its shoulder; points) and
/// the body.
#[derive(Clone, Copy, PartialEq)]
pub struct Outline {
    guide: f32,
    o: f32,
    half: f32,
    cy: f32,
    sh: f32,
    edge: Edge,
    belly: Belly,
    /// The body's own, worked out once.
    line: belly::Line,
}

/// Two bodies that touch are one, without a crease; where one of them is not there it is the other.
fn joined(a: f32, b: f32) -> f32 {
    let (least, most) = if a < b { (a, b) } else { (b, a) };
    if least <= 0.0 { most } else { smax(a, b, JOIN.min(1.5 * least)) }
}

impl Outline {
    /// Nowhere.
    pub const ZERO: Outline = Outline { guide: 0., o: 0.0, half: 0.0, cy: 0.0, sh: 0.0, edge: belly::SIDE, belly: Belly { tip: 0.0, off: 0.0, more: 0.0 }, line: belly::Line::NONE };

    /// How far in from its edge it reaches at `a` along it (points; 0: not there).
    pub fn at(&self, a: f32) -> f32 {
        joined(self.drop_at(a), self.line.at(a))
    }

    /// The drop at the key alone.
    fn drop_at(&self, a: f32) -> f32 {
        if self.o < 0.3 {
            return 0.0;
        }
        let d = (a - self.cy).abs();
        if d <= self.half {
            return self.o;
        }
        let u = (d - self.half) / self.sh.max(0.01);
        let shoulder = self.o * shoulder_at(1.0 - u);
        if self.guide == 0. || u >= 1. {
            return shoulder;
        }
        // A long drop needs a level edge along the words. Round its head
        // and its join to the bezel with opposing quarter circles.
        let radius = (self.sh * 0.5).min(self.o * 0.5);
        let t = 2. * u.min(1. - u);
        let inset = radius * (1. - super::super::sqrtf(1. - t * t));
        let extended = if u < 0.5 { self.o - inset } else { inset };
        shoulder + (extended - shoulder) * self.guide
    }

    /// The same with its shoulders `k` × longer, carried on smoothly under the edge past its foot (os/edge.js, round 37 p and q): what the
    /// liquid edge joins.
    pub fn profile(&self, a: f32, k: f32) -> f32 {
        if self.o < 0.3 {
            return -1e3;
        }
        let (r, sh) = ((a - self.cy).abs() - self.half, self.sh * k);
        if r < sh {
            return Outline { sh, ..*self }.drop_at(a);
        }
        let e = r - sh;
        if e < 20.0 { -0.015 * e * e } else { -6.0 - 0.6 * (e - 20.0) }
    }

    /// From where to where along the edge there is anything of it, and how far in it is at the most. None: nowhere.
    fn reaches(&self) -> Option<(f32, f32, f32)> {
        let drop = (self.o >= 0.3).then(|| (self.cy - self.half - self.sh, self.cy + self.half + self.sh, self.o));
        let body = (self.belly.tip > 0.0).then(|| {
            let (from, to) = self.edge.reach(&self.belly);
            // (the page's corners at the ends of the edge may be further in than the tip is)
            (from, to, self.belly.tip.max(self.edge.at(&self.belly, 0.0)).max(self.edge.at(&self.belly, 2.0 * self.edge.half)))
        });
        match (drop, body) {
            (Some(a), Some(b)) => Some((a.0.min(b.0), a.1.max(b.1), joined(a.2, b.2))),
            (one, None) | (None, one) => one,
        }
    }
}

/// The finger that has it, in the edge's terms: along it, and in from it (points; times in s since it took hold).
#[derive(Clone, Copy)]
struct Finger {
    /// Where it was at its last report, and when that was; and the report its speed was last measured from.
    at: (f32, f32),
    t: f32,
    mark: (f32, f32),
    speed: (f32, f32),
    /// (The first speed it shows is all there is to go by.)
    told: bool,
    /// Where it took hold, and how far from there it has been at the most.
    from: (f32, f32),
    moved: f32,
    /// The line is so much further in than the finger: what is taken on its way stays in the hand as it was taken ...
    own: f32,
    /// ... or so much behind it as it took hold: it comes out to it (COMES). And its middle the same along the edge (TURNS).
    behind: f32,
    beside: f32,
    /// It pulls the drop at the key, which stood so far out.
    drop: Option<f32>,
    /// When the last picture was made; and for when the last one was before the finger had hold: what comes out to it sets out from there.
    clock: f32,
    since: Option<f32>,
}

impl Finger {
    const NONE: Finger = Finger { at: (0.0, 0.0), t: 0.0, mark: (0.0, 0.0), speed: (0.0, 0.0), told: false, from: (0.0, 0.0), moved: 0.0, own: 0.0, behind: 0.0, beside: 0.0, drop: None, clock: 0.0, since: None };

    /// Where it will be at `due`, as far as is known `now`.
    fn place(&self, now: f32, due: f32) -> (f32, f32) {
        let quiet = (now - self.t).max(0.0);
        let on = (quiet.min(STANDS) + (due - now).clamp(0.0, AHEAD)) * (1.0 - smooth(STANDS, STANDS + SETTLES, quiet));
        (self.at.0 + self.speed.0 * on, self.at.1 + self.speed.1 * on)
    }
    /// The first picture with it in hand, `dt` after the one before. That showed the liquid where it was, and the finger has gone on since it took
    /// hold: the liquid is so much further behind it, and comes out to it from that picture on.
    fn begins(&mut self, dt: f32, now: f32, due: f32) {
        if self.since.is_none() {
            self.behind += self.place(now, due).1 - self.speed.1 * dt - self.from.1;
            self.since = Some(due - dt);
        }
    }
    /// How far in it has the line at `t`, being at `d`; and how fast that comes out to it.
    fn line(&self, d: f32, t: f32) -> f32 {
        d + self.own - self.behind * (1.0 - smooth(0.0, COMES, t - self.since.unwrap_or(0.0)))
    }
    fn comes(&self, t: f32) -> f32 {
        let x = ((t - self.since.unwrap_or(0.0)) / COMES).clamp(0.0, 1.0);
        self.behind * 6.0 * x * (1.0 - x) / COMES
    }
}

/// How much of her page is under the black: from one share to another, softly.
#[derive(Clone, Copy)]
struct Veil {
    from: f32,
    to: f32,
    t: f32,
    takes: f32,
}

/// (Copied as it was printed: Display gives back what that print covered as it moves.)
#[derive(Clone, Copy)]
pub struct Droplet {
    /// The two power-key actions, drawn inside the drop. Only the painted
    /// outline expands. Hit testing and the pull keep their usual geometry.
    pub guide: u16,
    pub phase: u8,
    /// At the top edge rather than beside the power key.
    top: bool,
    // the drop at the key: whether it is to stand there; its place, its form, and how it leaves
    key: bool,
    out: Spr,
    plateau: Spr,
    cy: Spr,
    wobble: Spr,
    hint: Spr,
    leaves: Option<Glide>,
    answered: bool,
    t: f32,
    beckon_in: f32,
    // the body: how far in its tip is; how far beside the middle of the edge that stood in the hand, and how far in it was there; how fast it
    // goes (belly.rs `more`), and how while nothing holds it
    tip: f32,
    aside: f32,
    let_go: f32,
    more: f32,
    glide: Option<Glide>,
    finger: Finger,
    /// Taken on its way, what speed it had goes out in this (points off its place).
    swing: Option<(Glide, f32)>,
    // her page: how much of the black lies over it, and how that changes; whether it is on the glass under the black; how long the black has
    // been on its way or waiting
    alpha: f32,
    veil: Option<Veil>,
    arrived: bool,
    waits: f32,
    /// Going back into the edge it does not uncover the glass before the application under her has handed over a frame (`hold`, `go`).
    waiting: bool,
    /// Held from the bottom edge: the share of the way the finger counts from, the share it has it at, and how much more of the black there was
    /// as it was taken (and how long ago that was).
    lip: (f32, f32),
    unseen: (f32, f32),
    /// Going back over the glass while that still shows the application under her: her page is not seen before it is there (`page_in`).
    page_wait: bool,
    /// Her page's ground, which the liquid's black gives way to as it takes all of the glass.
    pub tone: u32,
    /// The liquid round the screen is its form: it does not beckon, and it comes and settles critically damped, at its own length.
    pub calm: bool,
    /// Its three dots' ink: the accent, or white in Studio.
    pub dots_ink: u32,
}

/// One shoulder's curve at parameter `u` (0 at the edge, 1 at the plateau): how far out it stands (a share of `out`) and how far along it is (a
/// share of the shoulder).
const fn cubic(u: f32) -> (f32, f32) {
    let (a, b) = (1.0 - u, u);
    let out = 3.0 * a * b * b + b * b * b;
    let along = 3.0 * a * a * b * EASE.0 + 3.0 * a * b * b * (1.0 - (1.0 - EASE.1)) + b * b * b;
    (out, along)
}

/// How far out the shoulder stands at `along` (0 to 1 of its length from the edge), a share of the drop's out.
fn shoulder_at(along: f32) -> f32 {
    if along <= 0.0 {
        return 0.0;
    }
    if along >= 1.0 {
        return 1.0;
    }
    // (from the table: a print asks at every row, and the halving was most of its time)
    let f = along * SHOULDER_STEPS as f32;
    let i = (f as usize).min(SHOULDER_STEPS - 1);
    let (a, b) = (SHOULDER[i], SHOULDER[i + 1]);
    a + (b - a) * (f - i as f32)
}

/// The same by halving, exact (the table is made from it at compile time).
const fn shoulder_halved(along: f32) -> f32 {
    if along <= 0.0 {
        return 0.0;
    }
    if along >= 1.0 {
        return 1.0;
    }
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    let mut k = 0;
    while k < 24 {
        let mid = (lo + hi) * 0.5;
        if cubic(mid).1 < along { lo = mid } else { hi = mid }
        k += 1;
    }
    cubic((lo + hi) * 0.5).0
}

const SHOULDER_STEPS: usize = 256;
/// `shoulder_halved` at every 256th of the shoulder: read between two by a straight line, it is within 1/10 000 of the curve.
static SHOULDER: [f32; SHOULDER_STEPS + 1] = {
    let mut t = [0.0f32; SHOULDER_STEPS + 1];
    let mut i = 0;
    while i <= SHOULDER_STEPS {
        t[i] = shoulder_halved(i as f32 / SHOULDER_STEPS as f32);
        i += 1;
    }
    t
};

/// How much of her page is seen at this share of the way, under a finger from the bottom edge.
fn seen(p: f32) -> f32 {
    ((p - SEEN_FROM) / (WHOLE_AT - SEEN_FROM)).clamp(0.0, 1.0)
}

impl Droplet {
    pub const fn new() -> Self {
        Droplet {
            phase: HIDDEN, top: false, guide: 0,
            key: false, out: Spr::at(0.0), plateau: Spr::at(SIDE.plateau), cy: Spr::at(KEY_Y), wobble: Spr::at(0.0), hint: Spr::at(0.0), leaves: None,
            answered: false, t: 0.0, beckon_in: BECKON_EVERY,
            tip: 0.0, aside: 0.0, let_go: 0.0, more: 0.0, glide: None, finger: Finger::NONE, swing: None,
            alpha: 1.0, veil: None, arrived: false, waits: 0.0, waiting: false, lip: (1.0, 1.0), unseen: (0.0, 0.0), page_wait: false,
            tone: 0xff00_0000, calm: false, dots_ink: super::DOTS_ACCENT,
        }
    }

    fn g(&self) -> Shape {
        if self.top { TOP } else { SIDE }
    }
    fn edge(&self) -> Edge {
        if self.top { belly::TOP } else { belly::SIDE }
    }
    /// As far in as it goes.
    pub fn reach(&self) -> f32 {
        self.edge().all() / COVERS
    }
    /// All of the glass is under it.
    pub fn whole(&self) -> bool {
        self.tip >= self.edge().all()
    }
    /// The edge's length and the glass's depth from it (points).
    fn along(&self) -> f32 {
        if self.top { W } else { H }
    }
    fn depth(&self) -> f32 {
        if self.top { H } else { W }
    }
    /// A point of the glass in the edge's terms: (along it, in from it).
    fn edge_xy(&self, x: f32, y: f32) -> (f32, f32) {
        if self.top { (x, y) } else { (y, W - x) }
    }

    /// A new one that keeps what is not its own movement: the tone, the edge it is on, its clock and whether she had answered.
    fn fresh(&self) -> Droplet {
        let mut d = Droplet::new();
        (d.tone, d.top, d.t, d.answered, d.calm, d.dots_ink) = (self.tone, self.top, self.t, self.answered, self.calm, self.dots_ink);
        let g = d.g();
        (d.plateau, d.cy) = (Spr::at(g.plateau), Spr::at(g.mid));
        d
    }
    /// What it is with no hand on it and nothing of her page.
    fn rest(&self) -> u8 {
        if self.key { SHOWN } else { HIDDEN }
    }
    /// The drop stands at the key, still: under the body, where it is not seen to come.
    fn put_drop(&mut self, on: bool) {
        let g = self.g();
        self.key = on;
        self.leaves = None;
        (self.out, self.plateau, self.cy) = (Spr::at(if on { g.out } else { 0.0 }), Spr::at(g.plateau), Spr::at(g.mid));
        (self.wobble, self.hint) = (Spr::at(0.0), Spr::at(0.0));
    }

    /// At the top edge or beside the power key (`agentDrop`): taken at once, unless something of the body is there (then when it is gone).
    pub fn set_top(&mut self, top: bool) {
        if top == self.top || self.leaves.is_some() || self.tip > 0.0 || !matches!(self.phase, HIDDEN | SHOWN) {
            return;
        }
        let key = self.key;
        *self = self.fresh();
        self.top = top;
        self.put_drop(false);
        if key {
            self.show();
        }
    }

    pub fn top(&self) -> bool {
        self.top
    }

    /// The drop comes out of the edge (she has come): a wide, shallow bulge that gathers into its shape on its own spring. Called back while it
    /// is still leaving, it turns round from where it is.
    pub fn show(&mut self) {
        if self.key {
            return;
        }
        let g = self.g();
        self.key = true;
        if self.leaves.take().is_none() {
            // (with the liquid edge it comes out at its own length on the calm spring: no bulge gathering in)
            self.plateau = if self.calm { Spr::at(g.plateau) } else { Spr { x: g.plateau * 1.7, v: 0.0, to: g.plateau, push: 0.0 } };
            self.cy = Spr::at(g.mid);
        }
        (self.out.to, self.plateau.to, self.cy.to) = (g.out, g.plateau, g.mid);
        self.beckon_in = FIRST_BECKON;
        if self.phase == HIDDEN {
            self.phase = SHOWN;
        }
    }

    /// It goes back into the edge. (The body, if any of it is there, is not the drop's.)
    pub fn hide(&mut self) {
        if self.key {
            self.leave(0.0);
        }
    }

    /// Into the edge from where it stands: what shows of the wobble, the breath and the answered swell is folded into the start, so nothing
    /// jumps. `push`: the finger's speed toward the edge.
    fn leave(&mut self, push: f32) {
        let (o, half, _, _) = self.drop_shape();
        self.key = false;
        (self.wobble, self.hint) = (Spr::at(0.0), Spr::at(0.0));
        self.plateau = Spr { x: half * 2.0, v: 0.0, to: self.g().plateau * 0.6, push: 0.0 };
        if o > 0.3 && !self.whole() {
            self.out = Spr::at(o);
            self.leaves = Some(Glide::new(o, -3.0, -push, 0.0, LEAVES));
        } else {
            self.out = Spr::at(0.0);
        }
        if self.phase == SHOWN {
            self.phase = HIDDEN;
        }
    }

    /// Nothing of it can be seen now (system UI is over it, the screen is off): the body is gone, the drop as it is.
    pub fn cut(&mut self) {
        if self.tip > 0.0 || !matches!(self.phase, HIDDEN | SHOWN) {
            let key = self.key;
            *self = self.fresh();
            self.put_drop(key);
            self.phase = self.rest();
        }
    }

    // ---- her page

    /// Her page has left: it sinks into the black, and that goes back into the edge, from wherever it is and as fast as it is. `going`: she has
    /// gone too, and there is no drop at the key for it to leave there.
    pub fn close(&mut self, going: bool) {
        let v = self.glide.map_or(0.0, |g| g.speed);
        self.close_at(going, v);
    }
    fn close_at(&mut self, going: bool, v: f32) {
        // (nothing of it there: she filled the glass)
        let there = self.tip > 0.0;
        let push = self.glide.map_or(0.0, |g| g.push);
        let (tip, aside, let_go, more, alpha) = if there { (self.tip, self.aside, self.let_go, self.more, self.alpha) } else { (self.reach(), 0.0, 0.0, 0.0, 0.0) };
        *self = self.fresh();
        self.put_drop(!going);
        self.phase = CLOSING;
        (self.tip, self.aside, self.let_go, self.more, self.alpha) = (tip, aside, let_go, more, alpha);
        self.veil = Some(Veil { from: alpha, to: 1.0, t: 0.0, takes: PAGE_GOES });
        self.glide = Some(Glide::new(tip, -PAST, v, push, CLOSES));
    }

    /// The glass still shows her page: what is under her has not handed over a frame yet.
    pub fn hold(&mut self) {
        if self.phase == CLOSING {
            self.waiting = true;
        }
    }
    pub fn go(&mut self) {
        self.waiting = false;
    }
    pub fn waiting(&self) -> bool {
        self.phase == CLOSING && self.waiting
    }
    /// Going, she has sunk into the black: what is under her may be put on the glass.
    pub fn sunk(&self) -> bool {
        self.phase == CLOSING && self.alpha >= 1.0
    }

    /// She has gone while her page runs back: the drop goes with it.
    pub fn go_too(&mut self) {
        if self.phase == CLOSING {
            self.hide();
        }
    }

    /// Her page is on the glass, under the black: it comes up in it as soon as that lies over all of it.
    pub fn fade(&mut self) {
        if self.phase == LAUNCH {
            self.arrived = true;
        }
    }
    /// How long it has been on its way over the glass, or waiting there for her page (s).
    pub fn waits(&self) -> f32 {
        if self.phase == LAUNCH { self.waits } else { 0.0 }
    }

    // ---- held from the bottom edge

    /// Her page held by a finger from the bottom edge: the body is at the share 1 + `way` of its way (the finger's way since the drag began, a
    /// share of its span; up is negative). Taken while it goes back, it counts from where it is. The share it is at.
    pub fn track(&mut self, way: f32, going: bool) -> f32 {
        if self.phase != TRACK {
            let back = self.phase == BACK;
            let base = if back { self.tip / self.reach() } else { 1.0 };
            let (page_wait, going) = (back && self.page_wait, going || back && !self.key);
            // (what is there of the black over her page, and how fast it was, go out softly)
            let alpha = if self.tip > 0.0 { self.alpha } else { 0.0 };
            let swing = self.glide.filter(|_| back).map(|g| (Glide::new(0.0, 0.0, g.speed, g.push, CLOSES), 0.0));
            let more = self.more;
            *self = self.fresh();
            self.put_drop(!going);
            self.phase = TRACK;
            (self.page_wait, self.swing, self.more) = (page_wait, swing, more);
            self.lip.0 = base;
            self.unseen = (alpha - (1.0 - seen(base)), 0.0);
        }
        self.lip.1 = (self.lip.0 + way).clamp(LIP.0, LIP.1);
        self.tracks();
        self.lip.1
    }
    fn tracks(&mut self) {
        let p = self.lip.1;
        self.tip = (p * self.reach() + self.swing.map_or(0.0, |(_, at)| at)).max(0.0);
        // (short of where her page is seen it is the black alone: the glass shows the application under her)
        self.alpha = if self.page_wait || p < SEEN_FROM { 1.0 } else { (1.0 - seen(p) + self.unseen.0 * (1.0 - smooth(0.0, 0.12, self.unseen.1))).clamp(0.0, 1.0) };
    }

    /// Held from the bottom edge or going back from there: the share it is at and its speed.
    pub fn tracked(&self) -> Option<(f32, f32)> {
        match self.phase {
            TRACK => Some((self.lip.1, 0.0)),
            BACK => Some((self.tip / self.reach(), self.glide.map_or(0.0, |g| g.speed) / self.reach())),
            _ => None,
        }
    }

    /// Let go short of closing: back over all of the glass, at the hand's speed `v` (shares a second), and her page comes up in it. `page`: it
    /// is on the glass already; else it is not seen before it is (`page_in`).
    pub fn track_back(&mut self, v: f32, page: bool) {
        if self.phase == TRACK {
            self.phase = BACK;
            self.page_wait = !page;
            self.swing = None;
            self.glide = Some(Glide::new(self.tip, self.reach(), v.clamp(-40.0, 40.0) * self.reach(), 0.0, CLOSES));
        }
    }
    pub fn page_in(&mut self) {
        self.page_wait = false;
    }
    /// Let go to close: from where it is, at the hand's speed `v` (shares a second).
    pub fn track_close(&mut self, v: f32) {
        if self.tracked().is_some() {
            let going = !self.key;
            self.close_at(going, v.clamp(-40.0, 40.0) * self.reach());
        }
    }

    /// The share of its way it is at while it goes back into the edge or is held from the bottom edge (None: neither).
    pub fn lip_p(&self) -> Option<f32> {
        matches!(self.phase, CLOSING | TRACK | BACK).then(|| self.tip / self.reach())
    }

    /// Whether she has answered. When she has, with her page closed, the drop swells once by HINT_BY and back and beckons.
    pub fn set_answered(&mut self, on: bool) {
        if on && !self.answered && self.key && matches!(self.phase, SHOWN | HELD) {
            self.hint = Spr { to: HINT_BY, ..self.hint };
            self.wobble.v += BECKON;
        }
        self.answered = on;
    }

    // ---- its line

    /// The drop at the key now: out, half its plateau, its middle along the edge, its shoulder.
    fn drop_shape(&self) -> (f32, f32, f32, f32) {
        let g = self.g();
        let alive = if self.key && !self.pulled() && self.out.x > 0.5 { BREATH * sinf(self.t * BREATH_RATE) } else { 0.0 };
        let o = (self.out.x + self.wobble.x + alive).max(0.0);
        (o, (self.plateau.x + self.hint.x) / 2.0, self.cy.x, g.shoulder + g.grows * o)
    }
    /// A finger pulls the drop at the key itself.
    fn pulled(&self) -> bool {
        self.phase == HELD && self.finger.drop.is_some()
    }

    /// The body with its tip `tip` in. In a hand it stands where that has it, and so it does on its way back into the edge. On its way over the
    /// glass it goes to the middle, so that both ends of the edge are under it together: `Edge::all` is all of it then.
    fn belly(&self, tip: f32) -> Belly {
        let all = self.edge().all();
        Belly { tip, off: self.aside * (1.0 - smooth(self.let_go.min(all - 60.0), all, tip)), more: self.more }
    }

    /// Where its head stands for a finger at `a` along the edge that has the line so far in (points beside the middle).
    fn stands(&self, a: f32, line: f32) -> f32 {
        let e = self.edge();
        e.lean(a - e.half) * (1.0 - (1.0 - LEANS.2) * smooth(LEANS.0, LEANS.1, line))
    }

    /// How far ahead of the finger at `a` its tip is, all of what its line hangs less there and no more than `LEADS`; the first of it is not
    /// under a finger beside it yet.
    fn leads(&self, tip: f32, a: f32, line: f32) -> f32 {
        let b = Belly { tip, off: self.aside, more: self.more };
        -belly::smax(-self.edge().hangs(&b, a), -LEADS, 0.5 * LEADS) * smooth(0.0, 20.0, line)
    }
    /// How far in its tip is when a finger at `a` has its line so far in; and how far in that has it, as it is.
    fn tip_for(&self, line: f32, a: f32) -> f32 {
        let mut tip = line;
        for _ in 0..if line > 0.0 { 12 } else { 0 } {
            tip = line + self.leads(tip, a, line);
        }
        tip
    }
    fn line_for(&self, a: f32) -> f32 {
        let now = Droplet { aside: self.belly(self.tip).off, ..*self };
        let (mut least, mut most) = (0.0, self.tip);
        for _ in 0..if self.tip > 0.0 { 16 } else { 0 } {
            let line = 0.5 * (least + most);
            if line + now.leads(self.tip, a, line) < self.tip { least = line } else { most = line }
        }
        most
    }

    /// How far in from its edge it reaches at `a` along it (points; 0: not there): rows down the right edge, columns across the top.
    pub fn reach_at(&self, a: f32) -> f32 {
        self.outline().at(a)
    }

    /// Its line as it is now, worked out once (a print asks how far it reaches at every row).
    pub fn outline(&self) -> Outline {
        let (o, half, cy, sh) = self.drop_shape();
        let (edge, belly) = (self.edge(), self.belly(self.tip));
        let mut outline = Outline { guide: 0., o, half, cy, sh, edge, belly, line: edge.line(&belly) };
        if self.guide != 0 {
            let t = (self.guide as u8) as f32 / 255.0;
            // Leave the dots where the key is. Make space for both lines
            // next to them, or under them on a top-edge drop.
            outline.guide = t;
            let (depth, span, shoulder) = if self.top { (93., 74., 36.) } else { (193., 9., 42.) };
            outline.o += (depth - o) * t;
            outline.half += (span - half) * t;
            outline.sh += (shoulder - sh) * t;
        }
        outline
    }

    /// The colour it is drawn in now: black, and her page's ground where it takes all of the glass.
    pub fn colour(&self) -> u32 {
        if self.tone & 0x00ff_ffff == 0 {
            return 0xff00_0000;
        }
        let e = self.edge();
        let k = smooth(0.5 * e.depth, e.all(), self.tip);
        let ch = |s: u32| (((self.tone >> s) & 255) as f32 * k) as u32;
        0xff00_0000 | ch(16) << 16 | ch(8) << 8 | ch(0)
    }

    // ---- in a hand

    /// It goes back into the edge by itself, and a hand may take it again.
    fn free(&self) -> bool {
        self.tip > 0.0 && match self.phase {
            SHOWN | HIDDEN => true,
            CLOSING => self.alpha >= 1.0 && !self.waiting,
            _ => false,
        }
    }

    /// A finger lands at (x, y), points: true if it takes the drop at the key.
    pub fn press(&mut self, x: f32, y: f32) -> bool {
        if self.phase != SHOWN || self.tip > 0.0 {
            return false;
        }
        let (a, d) = self.edge_xy(x, y);
        let (o, half, cy, sh) = self.drop_shape();
        if d > o + 30.0 || (a - cy).abs() > half + sh * 0.5 + 24.0 {
            return false;
        }
        self.take(a, d, 0.0, true);
        true
    }

    /// The same for the body on its way back into the edge: true if the finger landed on it, and has it again.
    pub fn catch(&mut self, x: f32, y: f32) -> bool {
        let (a, d) = self.edge_xy(x, y);
        let on = self.free() && d <= self.edge().at(&self.belly(self.tip), a) + 12.0;
        if on {
            self.take(a, d, 0.0, false);
        }
        on
    }

    /// (25 Dec, the owner: "whenever I'm swiping from the right side edge of the screen I should be able to activate the agent and get to the
    /// agent screen, wherever") A finger has come in from the edge, now at (x, y), points, and so fast (points a second, in): the body comes
    /// out of the edge under it and is in its hand at once. One on its way back is taken as it is. True: it is held.
    pub fn draw_out(&mut self, x: f32, y: f32, v: f32) -> bool {
        if !self.free() && !matches!(self.phase, SHOWN | HIDDEN) {
            return false;
        }
        let (a, d) = self.edge_xy(x, y);
        self.take(a, d, v, false);
        true
    }

    /// It is a finger's from here on.
    fn take(&mut self, a: f32, d: f32, v: f32, drop: bool) {
        let there = self.line_for(a);
        let stood = self.drop_shape().0;
        let off = if drop { stood - d } else { there - d };
        // (what speed it had goes out while it is in the hand already)
        self.swing = self.glide.take().filter(|_| self.tip > 0.0).map(|g| (Glide::new(0.0, 0.0, g.speed - v, g.push, CLOSES), 0.0));
        self.finger = Finger {
            at: (a, d), mark: (a, d), from: (a, d), speed: (0.0, v), told: v != 0.0,
            own: if drop { off } else { off.max(0.0) },
            behind: if drop { 0.0 } else { (-off).max(0.0) },
            beside: if self.tip > 0.0 { self.belly(self.tip).off - self.stands(a, there) } else { 0.0 },
            drop: drop.then_some(stood),
            ..Finger::NONE
        };
        if drop {
            // (held it does not breathe: it is as it stood)
            self.out = Spr::at(stood);
            self.wobble = Spr::at(0.0);
        }
        self.phase = HELD;
        (self.veil, self.waiting, self.alpha) = (None, false, 1.0);
    }

    /// The finger moved: it is at (x, y) at `t` (s since it took hold). The next picture has the body there.
    pub fn drag(&mut self, x: f32, y: f32, t: f32) {
        if self.phase != HELD {
            return;
        }
        let at = self.edge_xy(x, y);
        let f = &mut self.finger;
        f.at = at;
        f.moved = f.moved.max((at.0 - f.from.0).abs()).max((at.1 - f.from.1).abs());
        let dt = t - f.t;
        // (several reports of one moment: only where it is by the last of them)
        if dt > 0.0005 {
            let k = if f.told { 1.0 - expf(-dt / SPEEDS) } else { 1.0 };
            f.speed.0 += ((at.0 - f.mark.0) / dt - f.speed.0) * k;
            f.speed.1 += ((at.1 - f.mark.1) / dt - f.speed.1) * k;
            (f.t, f.mark, f.told) = (t, at, true);
        }
    }

    /// Where the finger has it, in the picture for `due`.
    fn follow(&mut self, dt: f32, now: f32, due: f32) {
        self.finger.clock = now;
        self.finger.begins(dt, now, due);
        let f = self.finger;
        let (a, d) = f.place(now, due);
        let mut line = f.line(d, due) + self.swing.map_or(0.0, |(_, at)| at);
        if let Some(stood) = f.drop {
            // (out of the drop's own form: that comes along for the first of the way, and the body comes up out of the edge under it. Pushed back
            // it gives half as much, and keeps 3)
            let pull = line - stood;
            self.out = Spr::at(if pull >= 0.0 { stood + pull * (1.0 - smooth(ALONG.0, ALONG.1, pull)) } else { (stood + pull * 0.5).max(3.0) });
            line = if pull > 0.0 { pull + stood * smooth(0.0, RISES, pull) } else { 0.0 };
        }
        let line = line.max(0.0);
        self.aside = self.stands(a, line) + f.beside * (1.0 - smooth(0.0, TURNS, due));
        self.tip = self.tip_for(line, a);
        self.let_go = self.tip;
    }

    /// The finger let go at `t`: OPEN if her page is to open, AWAY if she was pushed back into the edge, else NOTHING (the body goes back into
    /// the edge, the drop to its place).
    pub fn release(&mut self, t: f32) -> u8 {
        if self.phase != HELD {
            return NOTHING;
        }
        let f = self.finger;
        let idle = t - f.t - IDLE_GRACE;
        let v = if idle > 0.0 { f.speed.1 * expf(-idle / IDLE_TAU) } else { f.speed.1 };
        let line = f.line(f.at.1, t);
        let pull = f.drop.map(|stood| line - stood);
        // (as fast as it was drawn: with what it came out to the finger by, and with what it had as it was taken)
        let fast = v + f.comes(t) + self.swing.take().map_or(0.0, |(g, _)| g.speed);
        self.beckon_in = BECKON_EVERY;
        let tap = f.drop.is_some() && f.moved < TAP_SLOP;
        let opens = v >= FLICK || v > DRAWN_BACK && line + v * CARRIES >= COMMIT;
        if let Some(pull) = pull {
            if !tap && !opens && pull <= 0.5 - PUSH_AWAY {
                // into the edge at the speed it was pushed (it moved at half the finger's)
                self.phase = HIDDEN;
                self.leave((-v * 0.5).max(0.0));
                return AWAY;
            }
            self.out.to = self.g().out;
            self.out.v = if pull < 0.0 { v * 0.5 } else { v * (1.0 - smooth(ALONG.0, ALONG.1, pull)) }.clamp(-2000.0, 2000.0);
        }
        if tap || opens {
            self.phase = LAUNCH;
            (self.arrived, self.waits) = (false, 0.0);
            self.glide = Some(Glide::new(self.tip, self.reach(), if tap { 0.0 } else { fast }, 0.0, POURS));
            return OPEN;
        }
        self.phase = self.rest();
        if self.tip > 0.0 {
            self.glide = Some(Glide::new(self.tip, -PAST, fast, 0.0, CLOSES));
        }
        NOTHING
    }

    // ---- a picture

    /// One picture, `dt` s after the last; true while there is anything to draw.
    pub fn step(&mut self, dt: f32) -> bool {
        let now = self.finger.clock + dt.clamp(0.0, 0.05);
        self.step_for(dt, now, now)
    }

    /// The same; in a hand, `now` is when it is made and `due` when it is seen (s since the finger took hold).
    pub fn step_for(&mut self, dt: f32, now: f32, due: f32) -> bool {
        let dt = dt.clamp(0.0, 0.05);
        self.t += dt;
        let drop = self.step_drop(dt);
        let was = (self.tip, self.aside, self.more, self.alpha, self.phase);
        if let Some((g, at)) = self.swing.as_mut() {
            *at = g.step(*at, dt);
        }
        self.swing = self.swing.filter(|(g, at)| !g.over(*at));
        match self.phase {
            HELD => self.follow(dt, now, due),
            TRACK => {
                self.unseen.1 += dt;
                self.tracks();
            }
            _ => self.goes(dt),
        }
        // by its speed it is a tongue, and that forms and settles softly
        if dt > 0.0 {
            self.more = if self.tip <= 0.0 { 0.0 } else { belly::follows(self.more, (self.tip - was.0) / dt, dt, self.phase == HELD) };
        }
        drop || was != (self.tip, self.aside, self.more, self.alpha, self.phase)
    }

    fn step_drop(&mut self, dt: f32) -> bool {
        if let Some(mut g) = self.leaves.take() {
            let o = g.step(self.out.x, dt);
            self.out = Spr::at(o.max(0.0));
            self.plateau.step(dt, CALM, PX);
            if o >= 0.3 {
                self.leaves = Some(g);
            } else {
                self.out = Spr::at(0.0);
            }
            return true;
        }
        if !self.key {
            return false;
        }
        let shape = if self.calm { CALM } else { SHAPE };
        if !self.pulled() {
            self.out.step(dt, shape, PX);
        }
        self.plateau.step(dt, shape, PX);
        self.cy.step(dt, SHAPE, PX);
        self.wobble.step(dt, WOBBLE, PX);
        self.hint.step(dt, HINT, PX);
        if self.hint.to > 0.0 && !self.hint.moving() {
            // swelled: and back
            self.hint.to = 0.0;
        }
        if self.phase == SHOWN && self.tip <= 0.0 {
            // it says it can be pulled: once every few seconds it bulges in
            self.beckon_in -= dt;
            if self.beckon_in <= 0.0 && !self.calm {
                self.beckon_in = BECKON_EVERY;
                self.wobble.v += BECKON;
            }
        }
        // it breathes while it is out: always a picture, but for where the body lies over it
        self.edge().at(&self.belly(self.tip), self.g().mid) < self.out.x + BREATH + JOIN
    }

    /// The body by itself.
    fn goes(&mut self, dt: f32) {
        if let Some(v) = self.veil.as_mut() {
            v.t += dt;
            self.alpha = v.from + (v.to - v.from) * smooth(0.0, v.takes, v.t);
            if v.t >= v.takes {
                self.veil = None;
            }
        }
        if let Some(mut g) = self.glide.take() {
            let all = self.edge().all();
            let mut tip = g.step(self.tip, dt);
            if self.phase == CLOSING && tip < all && self.tip >= all && (self.alpha < 1.0 || self.waiting) {
                // (she has not sunk into it yet, or what is under her is not there yet: it sets out as soon as that is so, from here)
                tip = all;
                g = Glide::new(all, -PAST, 0.0, 0.0, CLOSES);
            }
            self.tip = tip.max(0.0);
            // (it is where it goes, or in the edge)
            if tip > 0.0 && !g.over(tip) {
                self.glide = Some(g);
            }
        }
        match self.phase {
            LAUNCH => {
                self.waits += dt;
                if self.arrived && self.whole() {
                    self.phase = FADE;
                    self.veil = Some(Veil { from: self.alpha, to: 0.0, t: 0.0, takes: PAGE_COMES });
                }
            }
            BACK if self.veil.is_none() && self.alpha > 0.0 && self.whole() && !self.page_wait => {
                self.veil = Some(Veil { from: self.alpha, to: 0.0, t: 0.0, takes: PAGE_COMES });
            }
            FADE | BACK if self.alpha <= 0.0 && self.whole() => {
                // her page alone, nothing over it
                *self = self.fresh();
            }
            CLOSING if self.tip <= 0.0 => self.phase = self.rest(),
            _ => {}
        }
    }

    /// It moves on its own (another picture would show it differently).
    pub fn animates(&self) -> bool {
        self.visible() && !(self.phase == TRACK && self.swing.is_none() && self.more == 0.0 && self.unseen.1 >= 0.12)
    }

    /// Shown at all (or on its way in or out).
    pub fn visible(&self) -> bool {
        self.key || self.leaves.is_some() || self.tip > 0.0 || !matches!(self.phase, HIDDEN | SHOWN)
    }

    /// Something of the body is there.
    pub fn body(&self) -> bool {
        self.tip > 0.0 || !matches!(self.phase, HIDDEN | SHOWN)
    }

    /// It goes over all of the glass: what the application under it does with a finger is over.
    pub fn covers(&self) -> bool {
        self.phase == LAUNCH
    }

    /// Ranges along the edge and in from it (points) to device (x0, y0, x1, y1).
    fn device(&self, a0: f32, a1: f32, d: f32) -> (u32, u32, u32, u32) {
        let (a0, a1) = (a0.max(0.0), a1.min(self.along()));
        let d = d.min(self.depth());
        if self.top {
            ((a0 * SCALE) as u32, 0, (a1 * SCALE) as u32, (d * SCALE) as u32)
        } else {
            (((W - d) * SCALE) as u32, (a0 * SCALE) as u32, (W * SCALE) as u32, (a1 * SCALE) as u32)
        }
    }

    /// The device rows and columns it can reach in this picture (x0, y0, x1, y1).
    pub fn bounds(&self) -> (u32, u32, u32, u32) {
        let Some((a0, a1, d)) = self.outline().reaches() else { return (0, 0, 0, 0) };
        let (x0, y0, x1, y1) = self.device(a0 - 1.0, a1 + 1.0, d + 2.0);
        (x0, y0, x1.max(x0), y1.max(y0))
    }

    /// Where a finger takes the drop at the key, device px (x0, y0, x1, y1), while it can be taken.
    pub fn hit(&self) -> Option<(u32, u32, u32, u32)> {
        if self.phase != SHOWN || self.tip > 0.0 {
            return None;
        }
        let (o, half, cy, sh) = self.drop_shape();
        let half = half + sh * 0.5 + 24.0;
        Some(self.device(cy - half, cy + half, o + 30.0))
    }

    /// How much of the device pixel (px, py) it covers, 0 to 1.
    pub fn cover(&self, px: u32, py: u32) -> f32 {
        let (a, d) = if self.top { (px, py) } else { (py, (W * SCALE) as u32 - 1 - px) };
        let reach = self.reach_at((a as f32 + 0.5) / SCALE) * SCALE;
        ((reach - d as f32).clamp(0.0, 1.0)) * self.alpha
    }

    pub fn alpha(&self) -> f32 {
        self.alpha
    }

    /// How far in the body is (points).
    pub fn tip(&self) -> f32 {
        self.tip
    }

    /// The three dots, device px: their middles and radii, while it has not been pulled and the body is not over them.
    pub fn dots(&self, mut f: impl FnMut(f32, f32, f32)) {
        let g = self.g();
        if self.out.x <= 0.3 {
            return;
        }
        let (o, _, cy, _) = self.drop_shape();
        let pull = self.finger.drop.filter(|_| self.pulled()).map_or(0.0, |stood| (self.out.x - stood).max(self.tip));
        let under = self.edge().at(&self.belly(self.tip), cy);
        let seen = (1.0 - pull / DOT_GONE_AT).clamp(0.0, 1.0) * (1.0 - under / g.out).clamp(0.0, 1.0) * (self.out.x / g.out).clamp(0.0, 1.0);
        if seen < 0.02 {
            return;
        }
        // half way out beside the key; under the camera at the top
        let d = if self.top { TOP_DOTS_AT + (o - g.out) } else { (o / 2.0 + 0.5).max(5.0) };
        for i in 0..3 {
            let a = cy + (i as f32 - 1.0) * DOT_GAP;
            let u = 0.5 + 0.5 * sinf((self.t / DOT_PERIOD - i as f32 * 0.18) * core::f32::consts::TAU);
            let r = DOT_R * (DOT_LOW + (1.0 - DOT_LOW) * u) * seen;
            let (x, y) = if self.top { (a, d) } else { (W - d, a) };
            f(x * SCALE, y * SCALE, r * SCALE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f32 = 1.0 / 60.0;

    /// Its line, a point of the edge apart.
    fn line(d: &Droplet) -> Vec<f32> {
        let o = d.outline();
        (0..=(d.along() as usize)).map(|a| o.at(a as f32)).collect()
    }
    fn steps(d: &mut Droplet, ms: u32) {
        for _ in 0..ms / 4 {
            d.step(0.004);
        }
    }
    /// The drop at the key, out and at rest (before its first beckon at 1.4 s).
    fn rested() -> Droplet {
        let mut d = Droplet::new();
        d.show();
        steps(&mut d, 1300);
        d
    }
    /// How far a finger that sets out from rest has gone after `t`, `v` points a second fast a moment later.
    fn sets_out(v: f32, t: f32) -> f32 {
        v * (t - 0.05 * (1.0 - expf(-t.max(0.0) / 0.05)))
    }
    /// A hand on the glass: it is where `way(t)` says (points from the right edge, down the glass) and reports every eight milliseconds; each
    /// picture is made at a refresh for the one after it, as Display does, and handed to `see`.
    #[derive(Default)]
    struct Hand {
        t: f32,
        reported: f32,
    }
    impl Hand {
        fn moves(&mut self, d: &mut Droplet, until: f32, way: impl Fn(f32) -> (f32, f32), mut see: impl FnMut(&Droplet, f32)) {
            while self.t + FRAME <= until + 1e-4 {
                self.t += FRAME;
                while self.reported + 0.008 <= self.t {
                    self.reported += 0.008;
                    let (x, y) = way(self.reported);
                    d.drag(W - x, y, self.reported);
                }
                d.step_for(FRAME, self.t, self.t + FRAME);
                see(d, self.t);
            }
        }
    }
    /// Pulled in from the edge at `y`, `v` points a second fast, to `to` points in, and let go there. (It is known to be a pull 14 points in.)
    fn pulled(d: &mut Droplet, y: f32, v: f32, to: f32, see: impl FnMut(&Droplet, f32)) -> u8 {
        assert!(d.draw_out(W - 14.0, y, v));
        let (mut hand, end) = (Hand::default(), (to - 14.0) / v);
        hand.moves(d, end, |t| ((14.0 + v * t).min(to), y), see);
        d.release(end.max(hand.reported))
    }
    /// By itself until nothing of the body is there any more; how long that took.
    fn alone(d: &mut Droplet, mut see: impl FnMut(&Droplet, f32)) -> f32 {
        let mut t = 0.0;
        while d.body() {
            t += FRAME;
            assert!(t < 2.0, "it never arrives");
            d.step(FRAME);
            see(d, t);
        }
        t
    }

    /// Where on the edge the page has its own round corners under it (belly.rs `CORNER`).
    const CORNERS: usize = 56;
    /// One liquid line: from its tip it only gets less to both shoulders, is nowhere as steep as a wall and has no corner but those of the page.
    fn is_liquid(d: &Droplet, what: &str) {
        let l = line(d);
        let inside = CORNERS..l.len() - CORNERS;
        let low = inside.clone().max_by(|a, b| l[*a].total_cmp(&l[*b])).unwrap();
        for i in inside {
            let up = if i <= low { l[i] - l[i - 1] } else { l[i - 1] - l[i] };
            assert!((-0.14..1.9).contains(&up), "{what}: at {i} of a line whose tip is {} at {low}: {up}", l[low]);
            assert!((l[i + 1] - 2.0 * l[i] + l[i - 1]).abs() < 0.12, "{what}: a corner at {i}");
        }
    }

    /// From one picture to the next no place on it goes back while it comes, or runs ahead of its tip, which goes `by`. (Its head goes to the middle
    /// on its way over the glass, and the shoulders catch up; the page's own corners come and go as those do, faster; and a shoulder far from the
    /// head gives a little as that draws on it.)
    fn slides(was: &[f32], is: &[f32], by: f32, what: &str) {
        for (i, (a, b)) in was.iter().zip(is).enumerate() {
            let most = if (CORNERS..is.len() - CORNERS).contains(&i) { by.abs() * 3.0 + 0.8 } else { by.abs() * 3.6 + 7.0 };
            let on = if by < 0.0 { a - b } else { b - a };
            let gives = if (CORNERS..is.len() - CORNERS).contains(&i) { 0.3 } else { 7.0 };
            assert!((-gives - 0.25 * by.abs()..most).contains(&on), "{what}: {i} goes by {on}, its tip by {by}");
        }
    }

    /// Wherever along the edge it is pulled, slowly or fast, opened, let go short, sent back: at every moment it is the one liquid line.
    #[test]
    fn whatever_happens_to_it_is_one_liquid() {
        for y in [60.0, 240.0, 400.0, 610.0, 760.0] {
            for v in [150.0, 600.0, 1800.0] {
                for to in [60.0, 330.0] {
                    let what = format!("at {y}, {v} a second, to {to}");
                    let mut d = Droplet::new();
                    let (mut was, mut tip) = (line(&d), 0.0f32);
                    let mut see = |d: &Droplet, t: f32| {
                        is_liquid(d, &format!("{what}, {t} s"));
                        let (is, by) = (line(d), d.tip() - tip);
                        slides(&was, &is, by, &format!("{what}, {t} s, to {}", d.tip()));
                        (was, tip) = (is, d.tip());
                    };
                    let opens = pulled(&mut d, y, v, to, &mut see) == OPEN;
                    assert_eq!(opens, to > 100.0 || v > 500.0, "{what}");
                    d.fade();
                    let took = alone(&mut d, &mut see);
                    assert!(!d.visible() && took < if opens { 0.85 } else { 0.5 }, "{what}: {took}");
                    if opens {
                        // (she filled the glass: it is there again from one picture to the next, under her page)
                        d.close(true);
                        let (mut was, mut tip) = (line(&d), d.tip());
                        alone(&mut d, |d, t| {
                            is_liquid(d, &format!("{what}, back, {t} s"));
                            let (is, by) = (line(d), d.tip() - tip);
                            slides(&was, &is, by, &format!("{what}, back, {t} s"));
                            (was, tip) = (is, d.tip());
                        });
                    }
                }
            }
        }
    }

    /// The line goes through the fingertip as it is when the picture is seen, wherever on the edge that is, from a moment after the finger is known
    /// to pull on; it begins at nothing, and there is no jump in between.
    #[test]
    fn it_is_under_the_finger() {
        for y in [40.0, 120.0, 400.0, 610.0, 740.0] {
            // (far in at the end of the edge the finger is beside its head, and that is no further ahead than `LEADS`)
            let end = if (100.0..700.0).contains(&y) { 0.0 } else { 3.5 };
            for (v, near) in [(120.0, 1.5 + end), (500.0, 3.8 + end), (1100.0, 7.8 + end)] {
                let (mut d, mut was, mut by) = (Droplet::new(), 0.0f32, 0.0);
                pulled(&mut d, y, v, 300.0, |d, t| {
                    let (is, finger) = (d.reach_at(y), 14.0 + v * (t + FRAME));
                    assert!(d.tip < finger + LEADS, "{y}, {v}: at {t} its tip is at {}, ahead of the finger at {finger}", d.tip);
                    if t > COMES + 0.03 && finger < 300.0 {
                        assert!((is - finger).abs() < near, "{y}, {v}: at {t} the finger is seen at {finger}, the liquid at {is}");
                    }
                    // (out of nothing it comes as softly as it goes on, and an even way is even in the pictures)
                    let step = is - was;
                    if by == 0.0 {
                        assert!(step < v * FRAME + 4.0, "{y}, {v}: the first picture has it {step} in");
                    } else {
                        let end = if end > 0.0 { 1.0 + v * 0.01 } else { 0.0 };
                        let most = if t > COMES + 0.05 { 0.35 + end * 0.03 } else { 4.0 + v * 0.011 + end };
                        assert!((step - by).abs() < most || finger > 290.0, "{y}, {v}: at {t} from {by} to {step} in a picture");
                    }
                    (was, by) = (is, step);
                });
            }
        }
        // one that stops has it under it, not where its line would have taken it
        let (mut d, mut last) = (Droplet::new(), 0.0);
        d.draw_out(W - 14.0, 400.0, 900.0);
        Hand::default().moves(&mut d, 0.3, |t| (14.0 + 900.0 * t.min(0.15), 400.0), |d, _| last = d.reach_at(400.0));
        assert!((last - 149.0).abs() < 0.2, "{last}");
    }

    /// Let go it goes on as fast as it was, over all of the glass, and is there at a pace; nothing of her page is seen before the black lies over
    /// all of the glass and her page is there; then it comes up softly.
    #[test]
    fn let_go_it_goes_over_the_glass_and_she_comes_up_in_it() {
        for v in [250.0, 900.0, 2200.0] {
            for late in [false, true] {
                let (mut d, mut held) = (Droplet::new(), vec![0.0]);
                assert_eq!(pulled(&mut d, 500.0, v, 250.0, |d, _| held.push(d.tip())), OPEN);
                let by = held[held.len() - 1] - held[held.len() - 2];
                assert!(d.covers());
                if !late {
                    d.fade();
                }
                let (mut was, mut whole, mut alpha) = (d.tip(), 0.0, 1.0f32);
                for k in 1..200 {
                    let t = k as f32 * FRAME;
                    d.step(FRAME);
                    if d.phase == HIDDEN {
                        break;
                    }
                    if k == 1 {
                        assert!((d.tip() - was - by).abs() < 1.5 + 0.1 * by, "{v}: it went by {by}, and goes by {}", d.tip() - was);
                    }
                    assert!(d.tip() > was || d.tip() > d.reach() - 1.0, "{v}: it stops at {}", d.tip());
                    if whole == 0.0 && d.whole() {
                        whole = t;
                        assert!(d.tip() - was > 2.0, "{v}: it creeps over the last of the glass, by {}", d.tip() - was);
                    }
                    if late && t > 0.7 {
                        d.fade();
                    }
                    assert!(d.alpha() == 1.0 || whole > 0.0 && (!late || t > 0.7), "{v}: seen at {t}");
                    assert!(d.alpha() <= alpha && alpha - d.alpha() < 0.12, "{v}: her page comes at once, from {alpha} to {}", d.alpha());
                    (was, alpha) = (d.tip(), d.alpha());
                }
                assert!((0.12..0.5).contains(&whole), "{v}: all of the glass after {whole} s");
                assert!(d.phase == HIDDEN && !d.visible(), "her page alone");
            }
        }
    }

    /// Her page sinks into the black, and nothing is uncovered before it has and before what is under her is there. Then it goes into the edge at a
    /// pace: no line of it creeps along there. What stands at the key stays, if she does.
    #[test]
    fn she_sinks_into_it_and_it_goes_into_the_edge() {
        for (going, wait) in [(false, 0.0), (true, 0.0), (false, 0.2)] {
            let mut d = Droplet::new();
            d.close(going);
            if wait > 0.0 {
                d.hold();
            }
            assert_eq!((d.phase, d.alpha()), (CLOSING, 0.0), "her page, as it was");
            let (mut was, mut alpha, mut slow, mut uncovered, mut t) = (d.tip(), 0.0, 0, 0.0, 0.0);
            while d.body() {
                t += FRAME;
                if t >= wait {
                    d.go();
                }
                d.step(FRAME);
                assert!(d.alpha() >= alpha && d.alpha() - alpha < 0.3 && t < 1.0);
                if !d.whole() && uncovered == 0.0 {
                    uncovered = t;
                    assert!(d.alpha() == 1.0 && t >= wait, "uncovered at {t}, her page still there by {}", 1.0 - d.alpha());
                    assert!(was - d.tip() < 20.0, "it sets out softly: {}", was - d.tip());
                }
                assert!(d.tip() <= was);
                slow += (d.tip() > 0.0 && was - d.tip() < 5.0 && d.tip() < 60.0) as u32;
                (was, alpha) = (d.tip(), d.alpha());
            }
            assert!(slow == 0, "it creeps for {slow} pictures");
            assert!(t - uncovered < 0.42, "{}", t - uncovered);
            // (the drop was under it all the time: it is there, still, where it stands)
            assert_eq!(d.phase, if going { HIDDEN } else { SHOWN });
            assert!((d.reach_at(KEY_Y) - if going { 0.0 } else { SIDE.out }).abs() <= BREATH + 0.01);
        }
    }

    /// Caught again on its way back, by a finger from the edge or by one that lands on it, it stays in the hand where it was taken, and what speed it
    /// had goes out: no jump, no stop. On its way over the glass it is nobody's.
    #[test]
    fn it_is_caught_where_it_is() {
        for ms in [50, 100, 160] {
            for lands in [false, true] {
                let mut d = Droplet::new();
                assert_eq!(pulled(&mut d, 450.0, 160.0, 78.0, |_, _| {}), NOTHING);
                let mut tips = vec![d.tip()];
                for _ in 0..ms * 60 / 1000 {
                    d.step(FRAME);
                    tips.push(d.tip());
                }
                let (was, by) = (tips[tips.len() - 1], tips[tips.len() - 1] - tips[tips.len() - 2]);
                assert!(was > 4.0, "{ms} ms: {was} of it left");
                let from = if lands { was * 0.7 } else { 13.0 };
                assert!(if lands { d.catch(W - from, 500.0) } else { d.draw_out(W - from, 500.0, 300.0) });
                assert_eq!(d.phase, HELD);
                let (mut last, mut step, mut hand) = (was, by, Hand::default());
                hand.moves(&mut d, 0.5, |t| (from + if lands { sets_out(300.0, t) } else { 300.0 * t }, 500.0), |d, t| {
                    let by = d.tip() - last;
                    assert!((by - step).abs() < 6.0, "{ms} ms, {lands}: at {t} it went by {step}, and goes by {by}");
                    (last, step) = (d.tip(), by);
                });
                assert!(last > was + 60.0, "it comes along: from {was} to {last}");
                assert_eq!(d.release(0.5), OPEN);
            }
        }
        let mut d = Droplet::new();
        assert_eq!(pulled(&mut d, 450.0, 900.0, 200.0, |_, _| {}), OPEN);
        assert!(!d.catch(W - 100.0, 400.0) && !d.draw_out(W - 12.0, 400.0, 300.0));
        // (nor is a finger beside it on it)
        let mut d = Droplet::new();
        pulled(&mut d, 450.0, 160.0, 78.0, |_, _| {});
        d.step(FRAME);
        assert!(!d.catch(W - 200.0, 450.0) && !d.catch(W - 30.0, 5.0));
    }

    /// Which way it goes as it is let go: far enough in, or thrown; held still, a throw is none; drawn back it goes back, however far in it was.
    #[test]
    fn the_hand_says_where_it_goes() {
        let go = |v: f32, to: f32, still: f32, back: f32| {
            let (mut d, mut hand, there) = (Droplet::new(), Hand::default(), (to - 14.0) / v);
            d.draw_out(W - 14.0, 400.0, v);
            hand.moves(&mut d, there + still, |t| (14.0 + v * t.min(there), 400.0), |_, _| {});
            let from = hand.t;
            if back > 0.0 {
                hand.moves(&mut d, from + 0.06, |t| (to - back * (t - from).max(0.0), 400.0), |_, _| {});
            }
            d.release(hand.t)
        };
        assert_eq!(go(700.0, 60.0, 0.0, 0.0), OPEN, "thrown");
        assert_eq!(go(700.0, 60.0, 0.4, 0.0), NOTHING, "held still, then let go");
        assert_eq!(go(120.0, 70.0, 0.0, 0.0), NOTHING, "too short");
        assert_eq!(go(120.0, 120.0, 0.3, 0.0), OPEN, "far enough");
        assert_eq!(go(500.0, 300.0, 0.1, 700.0), NOTHING, "drawn back");
        assert_eq!(go(500.0, 300.0, 0.1, 100.0), OPEN, "a finger that rolls off the glass draws nothing back");
    }

    /// The drop at the key in a hand: it comes along from the first point on, and out of it the body; let go short it is as it was; a tap opens her
    /// page; pushed back into the edge she goes.
    #[test]
    fn the_drop_at_the_key_is_pulled_out_into_the_body() {
        let mut d = rested();
        let stood = d.reach_at(KEY_Y);
        assert!(d.press(W - 8.0, KEY_Y));
        let (mut hand, mut last) = (Hand::default(), stood);
        hand.moves(&mut d, 0.6, |t| (8.0 + sets_out(200.0, t), KEY_Y), |d, t| {
            let (is, finger) = (d.reach_at(KEY_Y), stood + sets_out(200.0, t + FRAME));
            assert!((is - finger).abs() < 5.5, "at {t}: it is to be at {finger}, and is at {is}");
            assert!(is - last > -0.1 && is - last < 6.0, "at {t} by {}", is - last);
            last = is;
        });
        d.put_drop(false);
        is_liquid(&d, "the body it was pulled out into");
        assert_eq!(d.release(0.6), OPEN);
        // short: back, and still
        let mut d = rested();
        assert!(d.press(W - 8.0, KEY_Y));
        d.drag(W - 30.0, KEY_Y, 0.2);
        d.step_for(FRAME, 0.2, 0.2);
        assert_eq!(d.release(0.5), NOTHING);
        steps(&mut d, 900);
        assert!(d.phase == SHOWN && !d.body() && (d.reach_at(KEY_Y) - SIDE.out).abs() <= BREATH + 0.3);
        // a tap
        let mut d = rested();
        assert!(d.press(W - 8.0, KEY_Y));
        assert_eq!(d.release(0.08), OPEN);
        let mut was = d.tip();
        for _ in 0..12 {
            d.step(FRAME);
            assert!(d.tip() > was);
            was = d.tip();
        }
        // pushed back it gives half as much
        let mut d = rested();
        assert!(d.press(W - 15.0, KEY_Y));
        Hand::default().moves(&mut d, 0.12, |t| (15.0 - sets_out(300.0, t).min(14.0), KEY_Y), |_, _| {});
        assert!((3.0..12.0).contains(&d.reach_at(KEY_Y)), "{}", d.reach_at(KEY_Y));
        assert_eq!(d.release(0.13), AWAY);
        steps(&mut d, 340);
        assert!(!d.visible());
        // beside it there is nothing to take
        assert!(!rested().press(W - 8.0, 600.0) && !rested().press(W - 90.0, KEY_Y));
    }

    /// Pulled in from anywhere else while the drop stands at the key: the body goes over it, and they are one where they touch.
    #[test]
    fn the_body_takes_the_drop_in() {
        let mut d = rested();
        let mut was = line(&d);
        pulled(&mut d, 560.0, 260.0, 220.0, |d, t| {
            let is = line(d);
            assert!(was.iter().zip(&is).all(|(a, b)| b - a > -2.0 && b - a < 16.0), "at {t}");
            assert!((CORNERS..is.len() - CORNERS).all(|i| (is[i + 1] - 2.0 * is[i] + is[i - 1]).abs() < 0.45), "a crease at {t}");
            was = is;
        });
        let mut body = d;
        body.put_drop(false);
        assert_eq!(line(&d), line(&body), "nothing of the drop is seen in it");
    }

    /// Held from the bottom edge the body is where that finger has it; all of the glass is under it where what the glass shows is changed (the
    /// runtime's `LIP_COVER`), and her page is not seen from there on.
    #[test]
    fn held_from_below_it_is_at_the_fingers_share() {
        for top in [false, true] {
            let mut d = Droplet::new();
            d.set_top(top);
            assert_eq!((d.track(0.0, true), d.alpha()), (1.0, 0.0), "her page whole under the finger");
            for p in [0.865, 0.872, 0.88] {
                d.track(p - 1.0, true);
                assert_eq!(d.alpha(), 1.0);
                for (x, y) in [(0, 0), (0, 1599), (719, 0), (719, 1599)] {
                    assert_eq!(d.cover(x, y), 1.0, "{top}, {p}: {x},{y}");
                }
            }
            for way in [-0.03, -0.25, -0.5, -0.8, -0.4] {
                assert!((d.track(way, true) - (1.0 + way)).abs() < 1e-6 && (d.tip() - (1.0 + way) * d.reach()).abs() < 1e-3);
            }
            assert_eq!((d.track(-3.0, true), d.track(0.5, true)), LIP);
            // held still nothing moves, and there is nothing to draw
            d.track(-0.3, true);
            steps(&mut d, 800);
            let was = line(&d);
            assert!(!d.animates() && !d.step(FRAME) && line(&d) == was && !d.covers() && d.hit().is_none());
        }
    }

    /// Let go there it goes on as fast as the hand: back over the glass, where her page comes up in it once it is there; or into the edge. Caught on
    /// its way back it is taken where it is.
    #[test]
    fn let_go_from_below_it_goes_on_with_the_hand() {
        for page in [true, false] {
            let mut d = Droplet::new();
            d.track(-0.3, false);
            d.track_back(1.5, page);
            assert_eq!(d.phase, BACK);
            let (was, mut t, mut alpha) = (d.tip(), 0.0, 1.0f32);
            d.step(0.002);
            assert!(((d.tip() - was) / 0.002 / d.reach() - 1.5).abs() < 0.1, "at the hand's speed");
            while d.phase == BACK {
                d.step(FRAME);
                t += FRAME;
                assert!(t < 1.6);
                if d.phase == BACK {
                    assert!(d.alpha() == 1.0 || page || t > 0.6, "not seen before it is there");
                    assert!(d.alpha() <= alpha && alpha - d.alpha() < 0.12);
                    alpha = d.alpha();
                }
                if t > 0.6 {
                    d.page_in();
                }
            }
            assert!(d.phase == HIDDEN && !d.visible(), "her page alone again");
        }
        let mut d = Droplet::new();
        d.track(-0.4, false);
        d.track_back(0.0, true);
        steps(&mut d, 80);
        let at = d.tracked().unwrap().0;
        assert!((d.track(0.0, false) - at).abs() < 1e-6 && (d.track(-0.1, false) - (at - 0.1)).abs() < 1e-6);
        for v in [-0.5, -6.0] {
            let mut d = Droplet::new();
            d.track(-0.4, true);
            let was = d.tip();
            d.track_close(v);
            d.step(0.002);
            assert!(((d.tip() - was) / 0.002 / d.reach() - v).abs() < 0.4, "{v}: {}", (d.tip() - was) / 0.002 / d.reach());
            let took = alone(&mut d, |_, _| {});
            assert!(!d.visible() && took < 0.45, "{v}: {took}");
        }
    }

    /// The drop at the key comes, breathes, beckons, swells once when she has answered, leaves without a wobble, and turns round where it is when it
    /// is called back: its resting form, as it was. At the top edge it hangs over the camera.
    #[test]
    fn the_drop_at_the_key_is_as_it_was() {
        let mut d = rested();
        let rest = d.reach_at(KEY_Y);
        assert!((rest - SIDE.out).abs() <= BREATH + 0.1 && d.reach_at(KEY_Y + 80.0) == 0.0);
        let mut dots: Vec<(f32, f32, f32)> = vec![];
        d.dots(|x, y, r| dots.push((x, y, r)));
        assert!(dots.len() == 3 && (dots[2].1 - dots[0].1 - 4.0 * DOT_GAP).abs() < 0.5);
        let mut most = 0.0f32;
        for _ in 0..50 {
            d.step(0.004);
            most = most.max(d.reach_at(KEY_Y));
        }
        assert!(most > rest + 3.0, "it beckons");
        d.hide();
        let mut was = d.reach_at(KEY_Y);
        for _ in 0..10 {
            d.step(0.004);
            assert!(d.reach_at(KEY_Y) <= was + 0.01);
            was = d.reach_at(KEY_Y);
        }
        let mut back = d;
        steps(&mut d, 400);
        assert!(!d.visible());
        back.show();
        back.step(0.004);
        assert!((back.reach_at(KEY_Y) - was).abs() < 1.5, "called back it turns round where it is");
        steps(&mut back, 1200);
        assert!((back.reach_at(KEY_Y) - SIDE.out).abs() < BREATH + 0.3);
        let (mut told, mut twin) = (rested(), rested());
        told.set_answered(true);
        let (edge, mut most) = (KEY_Y + 43.0, 0.0f32);
        for _ in 0..100 {
            told.step(0.004);
            twin.step(0.004);
            most = most.max(told.reach_at(edge) - twin.reach_at(edge));
        }
        assert!(most > 3.0, "it swells: {most}");
        let mut top = Droplet::new();
        top.set_top(true);
        top.show();
        steps(&mut top, 1300);
        assert!(top.reach_at(180.0) > 18.0 + 10.0 + 6.0 && top.cover(360, 40) > 0.99 && top.cover(80, 4) == 0.0);
        assert!(top.press(180.0, 20.0));
        for k in 1..=12 {
            top.drag(180.0, 20.0 + k as f32 * 8.0, k as f32 * 0.03);
        }
        assert_eq!(top.release(0.37), OPEN);
    }
}
