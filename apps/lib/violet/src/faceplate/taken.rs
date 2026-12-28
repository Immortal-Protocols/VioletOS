//! What is thrown away goes into the edge of the glass, and for seven seconds the edge keeps it: touched, or pulled out again, it is back. One way for every list (820 of the canvas).
//!
//! The owner, 27 December 2026, late: "when you throw something away, it gets saved on the liquid edge, and then to undo that you can click on that and pull it back … that's what I want
//! to use across all of these throw-away things where you slide something away." And of what was here before, where black ran along the row in five pictures: "the transition from them
//! swiping to the black edge is a bit unsmooth and glitchy, from grey to black."
//!
//! So a row never changes its colour: **it goes under the edge.** It is pushed to the left, for to the right is the way back everywhere, and goes with the finger, one to one. The edge comes to
//! meet it, one soft hill that gets deeper with the push; what of the row lies under the hill is hidden by it, and that is all there is. Let go far enough (`TAKES`), or thrown, the row goes
//! on under the hill at the speed of the hand; the hill gives a little, once, and becomes what the edge keeps; the others close up in one movement. A small bin stands in the
//! middle of the black and grows with it (taken/sign.rs); as the row is swallowed it is drawn over into our arrow back. Touched, or pulled to the right, the row comes out from under it as it went in, the others make room, and the hill sinks as it gets to its place.
//!
//! **Everything is said by where the row is** (`Thing::hill`): how deep the hill is and how long. So it is the same picture at the same place whether the row goes slowly, is thrown, is caught
//! again or comes back, and nothing can jump. The row itself is one picture, of how the application drew it in its place; a finger has it on whole pixels, as a list; by itself it goes between
//! them as well (carried.rs), so that it does not step as it comes to rest, and at rest it is what the application draws there, to the bit.
//!
//! **The row is still in its place, only under the edge.** So when the list scrolls, the hill goes along the edge with it (`scrolled`), as something does that lies under a cloth, and pulled out the
//! row comes into its own room. (It stayed where it was on the glass until 27 December. Pulled out there after the list had gone on, the row came over the words of others, and flew to a place one
//! did not see.) Where that place goes out of sight at the head or the foot, the hill stands at the end of what is seen, and sinks as it goes on; scrolled back, it is there again.
//!
//! An application does this:
//!
//! ```ignore
//! let mut swipe = Taken::default();                              // on her black pages: Taken::on_black()
//! // a finger comes down, goes on, lifts (device pixels, and the touch's own time, `scroll::stamp`)
//! if swipe.grabs(x, y, t) { … }                                  // before anybody else is asked: all of this finger is its own then (`has_finger`)
//! swipe.begin(row_under_the_finger, x, y, t);                    // (its id, and its place as if nothing were pushed); `stays` if that one cannot go
//! if swipe.follow(x, y, t) { /* the push is this one's: whatever the finger was on lets go of it */ }
//! if swipe.release(x, y, t) { /* that was no tap */ }
//! // once for each picture while it is `animating`, or `due`
//! match swipe.advance() { Did::Takes(id) => …, Did::Brings => …, Did::Gone => …, Did::Nothing => {} }
//! // as it lays out its rows
//! swipe.scrolled(off);                                           // how far the page is scrolled
//! let (there, up) = swipe.row(id, place, pitch);                 // whether it is to be drawn, and how far what follows it has come up by now
//! y += pitch - up;  cv.shift_by(-px(up));                        // (whole pixels: the words go with their boxes)
//! swipe.draw(cv);                                                // over the rows, before the soft edges of the page
//! swipe.edge(cv);                                                // and after those: the glass's edge is not the page
//! ```
//!
//! **One black has one sign** (28 December, the owner: "once you have swiped one and it shows the return icon, when you then continue swiping more into it, it overlays the two icons"). A row that is pulled where undo stands goes into that same
//! black, which grows by a little; the arrow goes back into the can it was, by the finger's way, and is there again if the row is not let go of (`One`). One that is farther away than a row is high has a black of its own.
//!
//! **What was thrown away before it can be had back as well**, where the application says that it keeps it (`stacks`): each touch of the arrow brings one, the last one first, and with it everybody has seven seconds more. Elsewhere it is gone for
//! good as soon as another one goes.
//!
//! An id is the row's own for as long as it lives (when a note was made, not where it stands): several can be on their way at once, and the list is shorter by one in the middle of it.
//!
//! **Under an edge that is not the glass's**, to either side: `Taken::at(Side::Right, 348.0)`. The hill comes out of that line, nothing of the thing is seen beyond it, and all else is as
//! above, mirrored. In the control center: the black body's own edge, `.on_black()` (the hill is black as everywhere, with a fine line along it), and `.round(corner)`
//! with the tile's corner. What is as narrow as a tile goes under it as a row does.
mod sign;
use super::{
    back::{touch_time, LOOKS_BACK},
    px, snap,
    spring::{rubberband, smoothstep as smooth, spring, Motion, Tracker, RESTS},
    SCALE,
};
use crate::{canvas::mix_w, corner, dusk::own, mix, Canvas, Color, Rect};
use std::{
    cell::{Cell, RefCell},
    time::{Duration, Instant},
};

/// A finger that has gone so far means the row, if it went so much more across than up or down.
const MEANS: (f32, f32) = (8.0, 1.2);
/// As far as it is ahead of the row then, the row takes up in about three times this (s).
const CATCHES_UP: f32 = 0.040;
/// Pushed so far, letting go sends the row on; and so does a hand this fast that has gone a little. A hand that goes back this fast has thought better of it.
const TAKES: f32 = 104.0;
const FLICK: (f32, f32) = (620.0, 20.0);
const BACK: f32 = 200.0;
/// What cannot go gives by less than this, and so does a row that is pulled past its place.
const GIVES: f32 = 44.0;
/// So long one can have it back.
pub const STAYS: Duration = Duration::from_secs(7);

/// The hill under a row that is pushed as far as letting go takes it: so far in, and so much longer than the row at both ends, from foot to foot. (Its feet run out flat: one sees 14 of that.)
/// (28 December: it was 26 and has a bin in it now, which stands in the middle of it with 14 free on every side.)
const MEETS: f32 = 43.0;
const BEYOND: f32 = 20.0;
/// It stands beside what is seen of its row where that is half out of sight, and sinks as the row's middle gets from so far to so far beyond (points).
const LEAVES: (f32, f32) = (76.0, 120.0);
/// How much deeper it gets, once, while so much of the row is still to be seen.
const DEEPER: (f32, f32, f32) = (3.0, 170.0, -10.0);
/// What the edge keeps: so far in and so long: 14 from its sign to the glass's edge, to its own, and above and under it as well (28 December, the owner: "the undo icon has too little right side padding, so the liquid edge is too
/// close to it"; it was 22 by 84, and 3 from its sign). It is that as soon as the row's end has gone so far past the edge, and begins to be while so much of it is still to be seen.
const KEEPS: (f32, f32) = (44.0, 124.0);
const GONE: f32 = 20.0;
const WHOLE: f32 = 16.0;
/// Its line, against a cosine's, which has 1 for both: how soon it leaves its head (less is fuller: one twice as deep as it was needs that, or it is a tip), and how steeply it comes to its foot (less runs out softer).
const HEAD: f32 = 0.45;
const FOOT: f32 = 0.80;
/// Two hills that are as near as this in how far they come in run into one another.
const MELTS: f32 = 6.0;
/// The sign in it (taken/sign.rs), a bin until the row is swallowed and then the arrow back. It is part of the black: always in its middle, as large as that has room for, so it grows with the way of the finger and not with a clock; and it is
/// seen as soon as the black goes round it, from so far in to so far.
const SIGN: f32 = 20.0;
const SEEN: (f32, f32) = (17.0, 31.0);
/// Where another one's sign stands already the finger's way from here to there turns that back into the can, and the black grows by so much; as long as the two are no farther apart than the first of these (a row's height), and from the second
/// on each has its own.
const GIVES_WAY: (f32, f32) = (8.0, 64.0);
const GROWS: f32 = 6.0;
const NEAR: (f32, f32) = (80.0, 84.0);
const PLACES: (f32, f32) = (6.0, 26.0);
/// It becomes the arrow as so much of the row is still to be seen.
const SWALLOWED: f32 = 110.0;
/// A finger has it from here: so far in, and so far over and under its middle.
const GRIP: (f32, f32) = (62.0, 44.0);
/// Touched it rises, and the end of the row comes so far to meet the finger. Pulled out so far the others make room; let go from so far on it goes to its place.
const RISES: f32 = 4.0;
const ROOM: f32 = 6.0;
const OUT: f32 = 90.0;
/// As long as the others have its room a row stays so much further under the edge: it comes out into a place that is there.
const WAITS: f32 = 56.0;

/// (response in s, damping)
type By = (f32, f32);
const GOES: By = (0.44, 1.0);
const CLOSES: By = (0.42, 1.0);
const LETS_GO: By = (0.38, 1.0);
const COMES: By = (0.46, 1.0);
const MAKES_ROOM: By = (0.28, 1.0);
const MEETS_FINGER: By = (0.16, 1.0);
const SINKS: By = (0.50, 1.0);
const SIGN_GOES: By = (0.12, 1.0);
/// The lid lifts where letting go sends the row on, at once and without a swing: that short a spring keeps its two poles (spring.rs `QUICK`), it is an answer to a finger. The change into the arrow has three: it sets off from nothing while the
/// row still runs, has nine tenths of its way behind it after 0.29 s, and brakes steadily.
const LIFTS: By = (0.18, 1.0);
const TURNS: By = (0.46, 1.0);
/// A hand can make it quicker than that, but not quicker than this.
const QUICKEST: f32 = 0.16;
/// The others go by whole pixels, so they never go slower than one in every picture (points a second), and then they are there: by itself a spring creeps over the last of them in single steps, and what
/// stood goes on by a pixel (spring.rs).
const EVENLY: f32 = 30.0;
/// The others close up so long after the row was let go of; and one that was only touched comes so long after they began to make room.
const AFTER: f32 = 0.10;
const THEN: f32 = 0.05;

const BLACK: Color = 0xFF00_0000;
const WHITE: Color = 0xFFFF_FFFF;

/// To which side things go.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Side {
    #[default]
    Left,
    Right,
}

/// The edge they go under.
#[derive(Clone, Copy, Debug)]
struct Edge {
    side: Side,
    /// Where it is (points from the left of the glass).
    at: f32,
    /// What it comes out of is black, whatever the look says.
    black: bool,
    /// How round the things are (points); None: as the rows of the look.
    corner: Option<f32>,
    /// Between which heights the hills may stand (points).
    room: (f32, f32),
    /// What was thrown away before the last one can be had back as well.
    stacks: bool,
}
impl Default for Edge {
    fn default() -> Edge {
        Edge { side: Side::Left, at: 0.0, black: false, corner: None, room: (0.0, 800.0), stacks: false }
    }
}
impl Edge {
    /// Which way it is.
    fn to(&self) -> f32 {
        if self.side == Side::Left { -1.0 } else { 1.0 }
    }
    /// How far from it column `x` is (points).
    fn from(&self, x: f32) -> f32 {
        (self.at - x) * self.to()
    }
    /// How far from it the end of `r` is that goes under it last.
    fn end(&self, r: Rect) -> f32 {
        self.from(if self.side == Side::Left { r.x1 } else { r.x0 } as f32 / SCALE)
    }
    /// The `n`th column of the glass from it on.
    fn column(&self, n: i32) -> i32 {
        if self.side == Side::Left { px(self.at) + n } else { px(self.at) - 1 - n }
    }
    /// Where the middle of a hill `long` long stands for something whose own middle is at `y`, and how much of it there is: all of it while any of the thing is to be seen.
    fn stands(&self, y: f32, long: f32) -> (f32, f32) {
        let (top, foot) = (self.room.0 + long / 2.0, self.room.1 - long / 2.0);
        let at = if top < foot { y.clamp(top, foot) } else { y };
        (at, 1.0 - smooth(LEAVES.0, LEAVES.1, (y - at).abs()))
    }
    /// The columns on which things are seen.
    fn seen(&self) -> (i32, i32) {
        if self.side == Side::Left { (px(self.at), i32::MAX) } else { (i32::MIN, px(self.at)) }
    }
    fn corner(&self) -> f32 {
        self.corner.unwrap_or_else(|| if super::studio::on() { super::studio::ROW_RADIUS } else { super::look().corner.key })
    }
    /// What the edge is made of, how much of a white line runs along it, and what the ground is that things lie on.
    fn tones(&self, cv: &Canvas) -> (Color, f32, Color) {
        let ground = if self.black { BLACK } else { cv.toned(super::g().chassis | 0xff00_0000) | 0xff00_0000 };
        if self.black || cv.is_dark() || ground & 0xff < 0x60 { (BLACK, ON_BLACK, ground) } else { (BLACK, 0.0, ground) }
    }
}

/// Something on its way, and the spring it is on.
#[derive(Clone, Copy, Debug)]
struct Go {
    m: Motion,
    by: By,
}
impl Go {
    fn at(v: f32) -> Go {
        Go { m: Motion::at(v), by: GOES }
    }
    fn v(&self) -> f32 {
        self.m.value
    }
    /// It is there and stands still.
    fn set(&mut self, v: f32) {
        self.m.set(v);
    }
    /// It goes there from where it is, at the speed it has. (For somebody who wants nothing to move by itself it is there.)
    fn to(&mut self, target: f32, by: By, now: Instant) {
        if still() {
            self.set(target);
        } else if self.m.target != target {
            self.by = by;
            self.m.aim_at(target, now);
        }
    }
    /// A hand lets go of it at `speed`, and it goes there: on `by`, or as quickly as the hand would have it. It never passes its place. `since`: when it was seen last.
    fn thrown(&mut self, target: f32, by: By, speed: f32, since: Instant) {
        use std::f32::consts::TAU;
        if still() {
            return self.set(target);
        }
        let way = target - self.m.value;
        let along = speed * way.signum();
        let quick = if along * by.0 > TAU * way.abs() { (TAU * way.abs() / along).max(QUICKEST) } else { by.0 };
        self.by = (quick, by.1);
        self.m = Motion::at(self.m.value);
        self.m.velocity = along.min(TAU / quick * way.abs()) * way.signum();
        self.m.aim_at(target, since);
    }
    fn step(&mut self, now: Instant, fine: f32) {
        self.m.advance(now, &spring(self.by.0, self.by.1), fine);
    }
    /// The same for a way of `far` points that is gone by whole pixels.
    fn step_evenly(&mut self, now: Instant, far: f32) {
        self.m.advance_evenly(now, &spring(self.by.0, self.by.1), EVENLY / far.max(1.0));
    }
    fn moves(&self) -> bool {
        self.m.moving()
    }
}

/// A finger that has it, or may have it soon.
#[derive(Clone, Copy, Debug)]
struct Finger {
    trail: Tracker,
    from: (f32, f32),
    /// How far the row was pushed as it came down.
    start: f32,
    /// When it was clear that it means the row (the touches' own time), and how far it was ahead of that then.
    since: Option<u64>,
    ahead: f32,
    /// It has gone somewhere: that is no tap.
    moved: bool,
    /// It has not moved since the last picture.
    rests: bool,
}
impl Finger {
    fn down(at: (f32, f32), t_us: u64, start: f32) -> Finger {
        let mut trail = Tracker::default();
        trail.start(t_us, at.0, at.1);
        Finger { trail, from: at, start, since: None, ahead: 0.0, moved: false, rests: true }
    }
    /// How far it has gone to the right at the moment of the picture of `now`.
    fn gone(&self, now: Instant) -> f32 {
        self.trail.at(touch_time(now).saturating_sub(LOOKS_BACK)).map_or(0.0, |p| p.0 - self.from.0)
    }
    /// How much of what it was ahead is not taken up yet.
    fn lags(&self, now: Instant) -> f32 {
        let since = touch_time(now).saturating_sub(LOOKS_BACK).saturating_sub(self.since.unwrap_or(u64::MAX));
        self.ahead * (-(since as f32) / (CATCHES_UP * 1e6)).exp()
    }
    fn comes_to_rest(&self, now: Instant) -> bool {
        let t = touch_time(now).saturating_sub(LOOKS_BACK);
        self.trail.last().is_none_or(|last| t > last + RESTS) && self.since.is_none_or(|s| self.ahead == 0.0 || t > s + 5 * (CATCHES_UP * 1e6) as u64)
    }
    fn speed(&self) -> f32 {
        self.trail.lifts_at().unwrap_or_else(|| self.trail.velocity().0)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    /// A finger is on it, or pushes it; it was let go of too early, and goes back; it goes under the edge.
    Held,
    LetGo,
    Goes,
    /// The edge keeps it; a finger pulls it out of there; it goes to its place.
    Kept,
    /// It can be had back too, once the one that lies over it was.
    Under,
    Pulled,
    Back,
    /// It is gone for good, and its hill sinks.
    Sinks,
}

/// What the application was told of it: it is in its list; it is not, and can be had back; it is gone for good.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Told {
    Has,
    HasNot,
    Never,
}

/// How a row looks: its dots as the application drew them, and which of them are known (what was clipped away is not).
#[derive(Clone, Default)]
struct Picture {
    w: usize,
    px: Vec<Color>,
    known: Rect,
}

/// A row that is on its way, or that the edge keeps.
struct Thing {
    id: usize,
    /// Where the application has it, or would (device pixels), and how far it is from there to the next one (points).
    place: Cell<Rect>,
    pitch: Cell<f32>,
    stage: Stage,
    since: Instant,
    finger: Option<Finger>,
    /// It cannot go.
    stays: bool,
    /// Pushed so far that letting go sends it on.
    far: bool,
    /// It is the one that was thrown away last; and the how manieth it was (0: never). What lies under others: by whom its place was moved, and how far (device pixels).
    last: bool,
    thrown: usize,
    moved: Vec<(usize, i32)>,
    told: Told,
    /// How far it is pushed towards the edge (points); how much of its room the others have (0 to 1); how far its end has come to meet a finger.
    x: Go,
    closed: Go,
    lift: Go,
    /// How much there is of its hill, and of the sign on that.
    much: Go,
    sign: Go,
    /// How far the lid of the bin in it is lifted, and how far that is the arrow back.
    lid: Go,
    back: Go,
    /// So long one can have it back.
    until: Instant,
    looks: RefCell<Picture>,
}
impl Thing {
    fn new(id: usize, place: Rect, stage: Stage) -> Thing {
        let now = crate::frame::time();
        let at = |v| Go::at(v);
        Thing {
            id,
            place: Cell::new(place),
            pitch: Cell::new(place.height() as f32 / SCALE),
            stage,
            since: now,
            finger: None,
            stays: false,
            far: false,
            last: false,
            thrown: 0,
            moved: Vec::new(),
            told: Told::Has,
            x: at(0.0),
            closed: at(0.0),
            lift: at(0.0),
            much: at(1.0),
            sign: at(1.0),
            lid: at(0.0),
            back: at(0.0),
            until: now,
            looks: RefCell::default(),
        }
    }
    /// How much of it is on this side of the edge (points; less than nothing: its end is so far past that).
    fn seen(&self, edge: &Edge) -> f32 {
        edge.end(self.place.get()) - self.x.v()
    }
    /// So far it is pushed when it is out of sight.
    fn away(&self, edge: &Edge) -> f32 {
        edge.end(self.place.get()) + GONE
    }
    /// By so much the others have come up (points, whole pixels).
    fn up(&self) -> f32 {
        snap(self.closed.v().clamp(0.0, 1.0) * self.pitch.get())
    }
    /// The application is still to hear of this.
    fn owes(&self) -> Option<Did> {
        match (self.stage, self.told) {
            (Stage::Kept | Stage::Under | Stage::Sinks, Told::Has) => Some(Did::Takes(self.id)),
            (Stage::Sinks, Told::HasNot) => Some(Did::Gone),
            (Stage::Pulled | Stage::Back, Told::HasNot) if self.closed.m.target == 0.0 => Some(Did::Brings),
            _ => None,
        }
    }
    fn moves(&self) -> bool {
        matches!(self.stage, Stage::LetGo | Stage::Goes | Stage::Back | Stage::Sinks)
            || self.finger.is_some_and(|f| !f.rests)
            || [&self.x, &self.closed, &self.lift, &self.lid, &self.back, &self.much, &self.sign].iter().any(|g| g.moves())
    }

    /// One picture on. False: there is nothing of it any more.
    fn step(&mut self, edge: &Edge, now: Instant) -> bool {
        for (g, fine) in [(&mut self.x, 0.05), (&mut self.lift, 0.05), (&mut self.much, 0.004), (&mut self.sign, 0.01), (&mut self.lid, 0.01), (&mut self.back, 0.004)] {
            g.step(now, fine);
        }
        self.closed.step_evenly(now, self.pitch.get());
        // (what cannot be had back stays a bin, and goes with the black)
        match self.stage {
            Stage::LetGo => self.lid.to(0.0, LIFTS, now),
            Stage::Goes | Stage::Kept if self.last => {
                self.lid.to(1.0, LIFTS, now);
                if self.seen(edge) < SWALLOWED {
                    self.back.to(1.0, TURNS, now);
                }
            }
            _ => {}
        }
        if matches!(self.stage, Stage::Held | Stage::LetGo) {
            self.back.to(0.0, TURNS, now);
        }
        let on = now.saturating_duration_since(self.since).as_secs_f32();
        match self.stage {
            Stage::Held => self.held(edge, now),
            Stage::LetGo => return self.x.moves(),
            Stage::Goes => {
                if on >= AFTER {
                    self.closed.to(1.0, CLOSES, now);
                }
                if self.closed.m.target == 1.0 && !self.closed.moves() && self.seen(edge) < 1.0 - GONE {
                    self.kept(edge, now);
                }
            }
            Stage::Kept if now >= self.until => self.sinks(now),
            Stage::Pulled => self.pulled(edge, now),
            Stage::Back => {
                if on >= THEN {
                    self.x.to(0.0, COMES, now);
                } else if self.x.m.target != 0.0 {
                    self.x.set(edge.end(self.place.get()) - self.lift.v());
                }
                return on < THEN || self.told != Told::Has || self.x.moves() || self.closed.moves();
            }
            Stage::Sinks => return self.much.moves() || self.told != Told::Never,
            Stage::Kept | Stage::Under => {}
        }
        true
    }
    /// It is where the finger was at the moment of this picture.
    fn held(&mut self, edge: &Edge, now: Instant) {
        let Some(f) = self.finger.as_mut().filter(|f| f.since.is_some()) else { return };
        f.rests = f.comes_to_rest(now);
        let to = edge.to();
        let gone = to * f.gone(now) - f.lags(now);
        // (the first picture may look for the finger before it was clear that it means the row: that lies where it lay then)
        let forth = f.trail.at(u64::MAX).is_some_and(|p| to * (p.0 - f.from.0) >= 0.0);
        let at = f.start + if forth { gone.max(0.0) } else { gone };
        let at = match at {
            ..0.0 => -rubberband(-at, GIVES),
            _ if self.stays => rubberband(at, GIVES),
            _ => at,
        };
        self.x.set(at);
        let far = at > TAKES && !self.stays;
        if std::mem::replace(&mut self.far, far) != far {
            super::feel::haptic(if far { "commit" } else { "tick" });
            // (as of the picture before: it is seen with what is felt)
            self.lid.to(f32::from(u8::from(far)), LIFTS, self.since);
            self.lid.step(now, 0.01);
        }
        self.since = now;
    }
    /// The end of it comes out from under the hill with the finger; and as soon as it does, the others make room.
    fn pulled(&mut self, edge: &Edge, now: Instant) {
        let Some(f) = self.finger.as_mut() else { return };
        f.rests = f.comes_to_rest(now);
        let out = (self.lift.v() - edge.to() * f.gone(now)).max(-GONE);
        let at = edge.end(self.place.get()) - out;
        self.x.set(if at < 0.0 { -rubberband(-at, GIVES) } else { at });
        if out > ROOM && self.closed.m.target != 0.0 {
            super::feel::haptic("tick");
            self.closed.to(0.0, MAKES_ROOM, now);
        }
        self.since = now;
    }
    /// The others have closed up, and it is out of sight.
    fn kept(&mut self, edge: &Edge, now: Instant) {
        self.x.set(self.away(edge));
        (self.closed, self.lift) = (Go::at(1.0), Go::at(-GONE));
        self.stage = Stage::Kept;
        if !self.last {
            if edge.stacks { self.goes_under(now) } else { self.sinks(now) }
        }
    }
    /// Another one lies over it: its hill sinks, and it is still there.
    fn goes_under(&mut self, now: Instant) {
        self.stage = Stage::Under;
        self.sign.to(0.0, SIGN_GOES, now);
        self.much.to(0.0, SINKS, now);
    }
    /// That one is out of the way: the edge keeps this one, and for as long as any.
    fn is_next(&mut self, now: Instant) {
        (self.stage, self.last, self.until) = (Stage::Kept, true, now + STAYS);
        self.sign.to(1.0, SIGN_GOES, now);
        self.much.to(1.0, SINKS, now);
    }
    fn sinks(&mut self, now: Instant) {
        self.stage = Stage::Sinks;
        self.sign.to(0.0, SIGN_GOES, now);
        self.much.to(0.0, SINKS, now);
    }
    /// The finger is off it: how fast that went towards the edge. (What follows goes on from where, and as of when, the row was seen last.)
    fn let_go(&mut self, edge: &Edge) -> Option<f32> {
        let f = self.finger.take()?;
        if f.rests {
            self.since = crate::frame::time();
        }
        Some(if f.moved { edge.to() * f.speed() } else { 0.0 })
    }
    fn goes_back(&mut self, speed: f32) {
        self.stage = Stage::LetGo;
        self.x.thrown(0.0, LETS_GO, speed, self.since);
    }
    fn goes(&mut self, edge: &Edge, by: By, speed: f32) {
        self.stage = Stage::Goes;
        self.x.thrown(self.away(edge), by, speed, self.since);
        self.until = crate::frame::time() + STAYS;
    }

    /// The hill of the edge it is under, by where it is. None: there is none.
    /// `up`: so far its place will still go up, for others over it are closing.
    fn hill(&self, edge: &Edge, up: f32) -> Option<Hill> {
        let (r, seen) = (self.place.get(), self.seen(edge));
        let under = 1.0 - smooth(-GONE, WHOLE, seen);
        let (more, from, to) = DEEPER;
        let gives = more * (std::f32::consts::PI * ((from - seen) / (from - to)).clamp(0.0, 1.0)).sin().powi(2);
        let long = between((r.height() as f32 / SCALE + 2.0 * BEYOND).max(KEEPS.1), KEEPS.1, under);
        let (y, there) = edge.stands(middle(r) - up * under, long);
        let deep = (between(MEETS, KEEPS.0, under) + gives) * smooth(0.0, TAKES, self.x.v()) * self.much.v() * there;
        (!self.stays && deep > 0.02).then_some(Hill { y, deep, long })
    }
    /// How far a sign that stands there already gives way to its own.
    fn takes_over(&self) -> f32 {
        let k = ((self.x.v() - GIVES_WAY.0) / (GIVES_WAY.1 - GIVES_WAY.0)).clamp(0.0, 1.0);
        k * k * k * (k * (k * 6.0 - 15.0) + 10.0)
    }
    /// How much of its height there is room for (device pixels): all of it, unless the others have come up already.
    fn room(&self) -> i32 {
        (self.place.get().height() - px(self.up())).max(0)
    }

    fn draw(&self, cv: &mut Canvas, edge: &Edge) {
        let r = self.place.get();
        if matches!(self.stage, Stage::Kept | Stage::Under | Stage::Sinks) || r.is_empty() || self.x.v() == 0.0 && self.closed.v() == 0.0 {
            return;
        }
        let ground = edge.tones(cv).2;
        if self.closed.v() <= 0.0 && self.told == Told::Has {
            self.looks.borrow_mut().takes(cv, r, ground);
        }
        let by = edge.to() * (self.x.v() + WAITS * self.closed.v().clamp(0.0, 1.0)) * SCALE;
        // (a finger has it on whole pixels)
        let by = if self.finger.is_some() { by.round() } else { by };
        self.looks.borrow().lay(cv, r, by, self.room(), edge, ground);
    }
}

/// The sign in one black, whoever is under that: at what height, how much of it is there but for the room it has, how far the can's lid is lifted, and how far it is the arrow back.
#[derive(Clone, Copy, Debug, PartialEq)]
struct One {
    y: f32,
    there: f32,
    lid: f32,
    back: f32,
}
impl One {
    /// How far in its middle is, how large it is, and how much of it is there, in a black that is so deep at its height.
    fn stands(&self, deep: f32) -> (f32, f32, f32) {
        (deep / 2.0, SIGN * (deep / MEETS).min(1.0), smooth(SEEN.0, SEEN.1, deep) * self.there)
    }
}
/// How much two that are so far apart are in one black.
fn near(apart: f32) -> f32 {
    1.0 - smooth(NEAR.0, NEAR.1, apart.abs())
}

/// Motion is reduced (Settings).
fn still() -> bool {
    super::look().is("reduce", "on")
}
fn middle(r: Rect) -> f32 {
    (r.y0 + r.y1) as f32 / 2.0 / SCALE
}
fn between(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

impl Picture {
    /// The application has just drawn it at `r`: that is how it looks, and it is not there any more. (Where only a part of it is drawn, what is known of the rest stays.)
    fn takes(&mut self, cv: &mut Canvas, r: Rect, ground: Color) {
        let (w, seen) = (r.width() as usize, r.intersect(cv.clip()).intersect(cv.bounds()));
        if seen.is_empty() {
            return;
        }
        let known = seen.offset(-r.x0, -r.y0);
        let more = self.w != w || self.px.len() != w * r.height() as usize || known.intersect(self.known) == self.known;
        if more {
            (self.w, self.known) = (w, known);
            self.px.clear();
            self.px.resize(w * r.height() as usize, ground);
        }
        for y in seen.y0..seen.y1 {
            let (from, to) = (y as usize * cv.w + seen.x0 as usize, (y - r.y0) as usize * w + (seen.x0 - r.x0) as usize);
            let n = seen.width() as usize;
            if more {
                self.px[to..to + n].copy_from_slice(&cv.px[from..from + n]);
            }
            cv.px[from..from + n].fill(ground);
        }
    }
    /// It, `by` device pixels to the right of `r` (between two of them it is in both), the upper `high` rows of it; what is as light as the ground is open.
    fn lay(&self, cv: &mut Canvas, r: Rect, by: f32, high: i32, edge: &Edge, ground: Color) {
        if self.w != r.width() as usize || self.px.len() != self.w * r.height() as usize || high <= 0 {
            return;
        }
        let (whole, part) = (by.floor() as i32, ((by - by.floor()) * 256.0).round() as u32);
        let at = Rect::new(r.x0 + whole, r.y0, r.x1 + whole + i32::from(part > 0), r.y0 + high);
        let clip = cv.clip().intersect(cv.bounds());
        let on = Rect::new(at.x0.max(edge.seen().0), at.y0, at.x1.min(edge.seen().1), at.y1).intersect(clip);
        // (cut short it has its corners all the same)
        let cut = (high < r.height()).then(|| corner::Cut::new(at, edge.corner() * SCALE, corner::CURVE));
        for y in on.y0..on.y1 {
            let row = &self.px[(y - r.y0) as usize * self.w..][..self.w];
            let whole = cut.as_ref().filter(|_| y >= at.y1 - r.height() / 2).map_or((at.x0, at.x1), |c| c.whole(y));
            let to = y as usize * cv.w;
            for x in on.x0..on.x1 {
                let d = &mut cv.px[to + x as usize];
                let of = |u: i32| row.get(u as usize).copied().filter(|c| u >= 0 && c | 0xff00_0000 != ground);
                let (a, b) = (of(x - at.x0), if part == 0 { None } else { of(x - at.x0 - 1) });
                let c = match (a, b, part) {
                    (None, None, _) => continue,
                    (Some(a), _, 0) => a | 0xff00_0000,
                    _ => mix_w(a.unwrap_or(*d), b.unwrap_or(*d), part),
                };
                *d = if (whole.0..whole.1).contains(&x) { c } else { mix(*d, c, f32::from(cut.as_ref().map_or(255, |k| k.at(x, y))) / 255.0) };
            }
        }
    }
}

/// On a black page the edge is black as everywhere (the owner, 28 December: "I don't want that edge to be grey, it should be the black liquid"): what is seen of it there is this line along it, so
/// much of white.
const ON_BLACK: f32 = 0.24;
/// A hill of the edge: its middle, how far in it comes there, and how long it is from foot to foot (points).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Hill {
    y: f32,
    deep: f32,
    long: f32,
}
impl Hill {
    fn at(&self, y: f32) -> f32 {
        self.deep * rise(2.0 * (y - self.y) / self.long)
    }
}
/// Its line, 1 high, from -1 to 1: one curve, round and full at its head, that runs out flat into the edge. (The control center's edge, system/compositor/belly.rs, is a cosine with a fuller head.
/// These are a tenth as long: a cosine as short as that looks like a triangle, a fuller one has a corner at its foot, and what is flat on top is a tab.)
fn rise(u: f32) -> f32 {
    let u = u.abs().min(1.0);
    let gone = u * (HEAD + u * (3.0 - 2.0 * HEAD - FOOT + u * (HEAD + FOOT - 2.0)));
    ((1.0 - gone) * std::f32::consts::FRAC_PI_2).sin().powi(2)
}
/// How far in the edge is at `y`. Where two hills meet they are one, without a crease.
fn deep(hills: &[Hill], y: f32) -> f32 {
    hills.iter().map(|h| h.at(y)).fold(0.0f32, |a, b| {
        let near = MELTS.min(a).min(b);
        let h = if near > 0.0 { (1.0 - (a - b).abs() / near).max(0.0) } else { 0.0 };
        a.max(b) + h * h * h * near / 6.0
    })
}

/// What became of a row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Did {
    Nothing,
    /// The others have closed up: the application has it no more. What was thrown away before that is gone for good.
    Takes(usize),
    /// The others are to make room: the application has it again, the one that was thrown away last.
    Brings,
    /// Nobody can have it back any more: the seven seconds are over, or another one was thrown away.
    Gone,
}

#[derive(Default)]
pub struct Taken {
    edge: Cell<Edge>,
    things: Vec<Thing>,
    /// How far the page was scrolled in the last picture (points).
    off: Cell<f32>,
    /// The finger that is down came down on what the edge keeps.
    grabbed: bool,
    /// How many were thrown away.
    thrown: usize,
}

impl Taken {
    /// Under an edge that is not the glass's: `at` points from the left of the glass, and what is thrown away goes to that side.
    pub fn at(side: Side, at: f32) -> Taken {
        Taken { edge: Cell::new(Edge { side, at, ..Edge::default() }), ..Taken::default() }
    }
    /// The page is black, whatever the look says (Violet's own, the control center).
    pub fn on_black() -> Taken {
        Taken::default().black()
    }
    pub fn black(mut self) -> Taken {
        self.edge.get_mut().black = true;
        self
    }
    /// How round the things are, if not as rows.
    pub fn round(mut self, corner: f32) -> Taken {
        self.edge.get_mut().corner = Some(corner);
        self
    }
    /// Whoever keeps what was thrown away one after the other can have all of it back: it is told `Brings` for the last one first, and `Gone` for the oldest first.
    pub fn stacks(mut self) -> Taken {
        self.edge.get_mut().stacks = true;
        self
    }
    /// The hills stand between these heights of the glass, clear of what stands at the head and at the foot.
    pub fn between(&self, top: f32, foot: f32) {
        self.edge.set(Edge { room: (top, foot), ..self.edge.get() });
    }

    /// Nothing of it is there any more, at once.
    pub fn clear(&mut self) {
        self.things.clear();
        self.grabbed = false;
    }
    /// Nothing is pushed, on its way or kept.
    pub fn is_empty(&self) -> bool {
        self.things.is_empty()
    }
    /// A row is under a finger, on its way out or back, or its hill sinks: what is seen of the list may change with any touch or picture.
    pub fn engaged(&self) -> bool {
        self.things.iter().any(|t| t.moves() || t.finger.is_some_and(|f| f.since.is_some()) || !matches!(t.stage, Stage::Held | Stage::Kept | Stage::Under))
    }
    /// The next picture is another. (Not under a finger that rests.)
    pub fn animating(&self) -> bool {
        self.things.iter().any(|t| t.moves() || t.owes().is_some())
    }
    /// The others are on their way as well: more changes than the row and the edge beside it.
    pub fn closing(&self) -> bool {
        self.things.iter().any(|t| t.closed.moves() || t.owes().is_some())
    }
    /// The rows the others close up over, or make room for: by how much they have come up over each of them (points, whole pixels).
    pub fn ups(&self) -> impl Iterator<Item = (usize, f32)> + '_ {
        self.things.iter().filter(|t| t.told == Told::Has).map(|t| (t.id, t.up())).filter(|t| t.1 > 0.0)
    }
    /// How far the words are there that stand in the place of a list whose only row is `id` once that is gone (0 to 1): `kit::empty_comes`.
    pub fn clears(&self, id: usize) -> f32 {
        self.things.iter().find(|t| t.id == id).map_or(0.0, |t| smooth(0.4, 1.0, t.closed.v()))
    }
    /// When it has something to do although nobody touches it: what the edge keeps sinks.
    pub fn due(&self) -> Option<Instant> {
        self.things.iter().find(|t| t.stage == Stage::Kept).map(|t| t.until)
    }
    /// The finger that is down is this one's from the first moment on (`grabs`).
    pub fn has_finger(&self) -> bool {
        self.grabbed
    }
    /// The strip of the glass a row and its hill can be on while only they move (device pixels): for whoever draws no more than that.
    pub fn strips(&self) -> impl Iterator<Item = Rect> + '_ {
        self.things.iter().filter(|t| t.stage != Stage::Under || t.moves()).map(|t| {
            let r = t.place.get();
            let long = (r.height() as f32 / SCALE + 2.0 * BEYOND).max(KEEPS.1);
            let y = self.edge.get().stands(middle(r), long).0;
            Rect::new(0, r.y0.min(px(y - long / 2.0)), crate::W as i32, r.y1.max(px(y + long / 2.0)))
        })
    }

    /// The page is scrolled by `off` now (points): what is under the edge goes with it. (To be said before the rows are laid out. Whoever does not say it has hills that stay where they are.)
    pub fn scrolled(&self, off: f32) {
        let by = px(self.off.replace(off)) - px(off);
        for t in self.things.iter().filter(|t| t.told != Told::Has) {
            t.place.set(t.place.get().offset(0, by));
        }
    }
    /// The application lays its row `id` out at `place` (device pixels, as if all of it were there), `pitch` points from the next one: whether it is to be drawn there, and how far what follows
    /// it has come up (points, whole pixels).
    pub fn row(&self, id: usize, place: Rect, pitch: f32) -> (bool, f32) {
        let Some(t) = self.things.iter().find(|t| t.id == id && t.stage != Stage::Sinks) else { return (true, 0.0) };
        t.place.set(place);
        t.pitch.set(pitch);
        (t.closed.v() <= 0.0, t.up())
    }

    /// One picture on: what became of a row, once.
    pub fn advance(&mut self) -> Did {
        self.advance_at(crate::frame::time())
    }
    /// The same for whoever knows the moment of the picture.
    pub fn advance_at(&mut self, now: Instant) -> Did {
        let edge = self.edge.get();
        self.things.retain_mut(|t| t.step(&edge, now));
        // (nothing lies over them any more that can be had back: neither can they)
        if !self.things.iter().any(|t| t.last && t.stage != Stage::Sinks) {
            self.things.iter_mut().filter(|t| t.stage == Stage::Under).for_each(|t| t.stage = Stage::Sinks);
        }
        // (one that another has followed is finished with first: so what the application can have back is always the one the edge keeps, however long it was between two pictures)
        let Some((at, did)) = self.things.iter().enumerate().filter_map(|(i, t)| t.owes().map(|did| (i, did))).min_by_key(|(i, _)| (self.things[*i].last, self.things[*i].thrown)) else { return Did::Nothing };
        self.things[at].told = match did {
            Did::Takes(_) => Told::HasNot,
            Did::Brings => Told::Has,
            _ => Told::Never,
        };
        self.shifts(at, did, now);
        did
    }

    /// What lies under others comes up as one over it goes, and goes down again as that one is brought back; and then it is the next.
    fn shifts(&mut self, at: usize, did: Did, now: Instant) {
        let (own, pitch, y) = (self.things[at].thrown, px(self.things[at].pitch.get()), self.things[at].place.get().y0);
        if !self.edge.get().stacks || !matches!(did, Did::Takes(_) | Did::Brings) {
            return;
        }
        for t in self.things.iter_mut().filter(|t| t.stage == Stage::Under) {
            let by = match did {
                Did::Takes(_) if t.place.get().y0 > y => -pitch,
                Did::Brings => t.moved.pop_if(|m| m.0 == own).map_or(0, |m| -m.1),
                _ => 0,
            };
            if by < 0 {
                t.moved.push((own, by));
            }
            t.place.set(t.place.get().offset(0, by));
        }
        if did == Did::Brings {
            self.things[at].last = false;
            if let Some(next) = self.things.iter_mut().filter(|t| t.stage == Stage::Under).max_by_key(|t| t.thrown) {
                next.is_next(now);
            }
        }
    }

    fn held(&mut self) -> Option<&mut Thing> {
        self.things.iter_mut().find(|t| t.finger.is_some())
    }
    /// A finger comes down at (x, y) (device pixels) at `t_us` (the touch's own time, `scroll::stamp`), on the row `target` or on none.
    pub fn begin(&mut self, target: Option<(usize, Rect)>, x: i32, y: i32, t_us: u64) {
        self.close();
        self.grabbed = false;
        let Some((id, place)) = target else { return };
        let finger = |start| Some(Finger::down((x as f32 / SCALE, y as f32 / SCALE), t_us, start));
        match self.things.iter_mut().find(|t| t.id == id && t.stage != Stage::Sinks) {
            // (one that goes back is caught where it is: one of the application's own again)
            Some(t) if t.told == Told::Has && (t.stage == Stage::LetGo || t.stage == Stage::Back && t.closed.v() == 0.0) => {
                let at = t.x.v();
                t.x.set(at);
                (t.stage, t.finger) = (Stage::Held, finger(at));
            }
            Some(_) => {}
            None => self.things.push(Thing { finger: finger(0.0), ..Thing::new(id, place, Stage::Held) }),
        }
    }
    /// The row the finger came down on cannot go: pushed, it gives a little, and comes back.
    pub fn stays(&mut self) {
        if let Some(t) = self.held().filter(|t| t.stage == Stage::Held) {
            t.stays = true;
        }
    }
    /// The finger goes on. True: the push is this one's, and nobody else's.
    pub fn follow(&mut self, x: i32, y: i32, t_us: u64) -> bool {
        let (to, x, y) = (self.edge.get().to(), x as f32 / SCALE, y as f32 / SCALE);
        let Some(t) = self.held() else { return false };
        let pulls = t.stage == Stage::Pulled;
        let Some(f) = t.finger.as_mut() else { return false };
        f.trail.add(t_us, x, y);
        f.rests = false;
        let (dx, dy) = (to * (x - f.from.0), y - f.from.1);
        f.moved |= dx.abs().max(dy.abs()) >= if pulls { MEANS.0 / 2.0 } else { MEANS.0 };
        if f.since.is_none() {
            // (one that is on its way back can be taken home by hand. Nearer to its place than a finger has to go before it means something it is as good as there: to the right that finger is
            // the page's)
            let across = if f.start > MEANS.0 { dx.abs() } else { dx };
            if !f.moved {
                f.rests = true;
                return false;
            }
            if across < dy.abs() * MEANS.1 {
                // (the list scrolls, or it is somebody else's way)
                self.close();
                return false;
            }
            (f.since, f.ahead) = (Some(t_us), dx);
        }
        true
    }
    /// The finger is lifted. True: that was this one's.
    pub fn release(&mut self, x: i32, y: i32, t_us: u64) -> bool {
        let edge = self.edge.get();
        self.grabbed = false;
        let Some(at) = self.things.iter().position(|t| t.finger.is_some()) else { return false };
        let (x, y) = (x as f32 / SCALE, y as f32 / SCALE);
        let t = &mut self.things[at];
        let Some(mut f) = t.finger else { return false };
        f.trail.add(t_us, x, y);
        t.finger = Some(f);
        let (speed, now) = (t.let_go(&edge).unwrap_or(0.0), crate::frame::time());
        if t.stage == Stage::Pulled {
            let seen = t.seen(&edge);
            if !f.moved {
                // (touched: the others make room, then it comes)
                (t.stage, t.since) = (Stage::Back, now);
                t.closed.to(0.0, MAKES_ROOM, now);
            } else if seen > OUT || speed < -FLICK.0 && seen > FLICK.1 {
                t.stage = Stage::Back;
                t.closed.to(0.0, MAKES_ROOM, now);
                t.x.thrown(0.0, COMES, speed, t.since);
            } else {
                self.goes(at, MAKES_ROOM, speed);
            }
            return true;
        }
        let pushed = f.start + edge.to() * (x - f.from.0);
        let goes = f.since.is_some() && !t.stays && speed > -BACK && (pushed > TAKES || speed > FLICK.0 && pushed > FLICK.1);
        if goes {
            if !t.far {
                super::feel::haptic("commit");
            }
            self.goes(at, GOES, speed);
        } else {
            t.goes_back(speed);
            self.things.retain(|t| t.stage != Stage::LetGo || t.x.moves());
        }
        f.since.is_some()
    }
    /// Row `id` is under a finger, on its way, or kept.
    pub fn has(&self, id: usize) -> bool {
        self.things.iter().any(|t| t.id == id)
    }
    /// The row that was let go of last, and goes under the edge now (`release`, `sends`), as long as the application has it still.
    pub fn going(&self) -> Option<usize> {
        self.things.iter().find(|t| t.last && t.stage == Stage::Goes && t.told == Told::Has).map(|t| t.id)
    }
    /// Row `id` can be had back: the edge keeps it, or it is on its way there, or out of there again.
    pub fn gives_back(&self, id: usize) -> bool {
        self.things.iter().any(|t| t.last && t.id == id)
    }
    /// How much of the room of row `id` the others have by now (0 to 1), as long as the application has it: for whoever moves them between two pixels as well (`row` says it in whole ones).
    pub fn closed(&self, id: usize) -> f32 {
        self.things.iter().find(|t| t.id == id && t.told == Told::Has).map_or(0.0, |t| t.closed.v().clamp(0.0, 1.0))
    }
    /// The one that is `going` cannot be had back, for what it said is over with it: the edge closes behind it, and keeps nothing.
    pub fn for_good(&mut self) {
        for t in self.things.iter_mut().filter(|t| t.last && t.stage == Stage::Goes) {
            t.last = false;
        }
    }
    /// The application has row `id` no more, for a reason of its own: nothing of it is left here.
    pub fn drops(&mut self, id: usize) {
        self.things.retain(|t| t.id != id);
        self.grabbed &= self.things.iter().any(|t| t.finger.is_some());
    }

    /// Everything that is under a finger is let go of: somebody else has it, or the list scrolls.
    pub fn close(&mut self) {
        let edge = self.edge.get();
        self.grabbed = false;
        for at in 0..self.things.len() {
            let t = &mut self.things[at];
            if t.finger.is_some() {
                t.let_go(&edge);
                if t.stage == Stage::Pulled { self.goes(at, MAKES_ROOM, 0.0) } else { t.goes_back(0.0) }
            }
        }
        self.things.retain(|t| t.stage != Stage::LetGo || t.x.moves());
    }
    /// The one at `at` goes under the edge: that keeps the last one, and what it kept before is gone for good.
    fn goes(&mut self, at: usize, by: By, speed: f32) {
        let (now, edge) = (crate::frame::time(), self.edge.get());
        for t in &mut self.things {
            t.last = false;
            if t.stage == Stage::Kept {
                if edge.stacks { t.goes_under(now) } else { t.sinks(now) }
            }
        }
        self.thrown += 1;
        let t = &mut self.things[at];
        t.last = true;
        // (one that was only pulled out a little is still the one it was)
        if t.told == Told::Has {
            t.thrown = self.thrown;
        }
        t.goes(&edge, by, speed);
    }
    /// So far the place of `t` will still go up (points; down is less than nothing): others over it are closing, or make room.
    fn goes_up(&self, t: &Thing) -> f32 {
        let over = |o: &&Thing| o.told == Told::Has && o.id != t.id && o.place.get().y0 < t.place.get().y0;
        if t.told == Told::Has { self.things.iter().filter(over).map(|o| o.closed.m.target * o.pitch.get() - o.up()).sum() } else { 0.0 }
    }
    /// What the edge keeps is gone for good now, and sinks: the list is another one.
    pub fn forgets(&mut self) {
        self.close();
        for t in &mut self.things {
            t.last = false;
            if t.stage == Stage::Kept {
                t.sinks(crate::frame::time());
            }
        }
    }

    /// The row `id` at `place` goes under the edge without a finger: a key said so (the bin on its own page). It can be had back as one that was pushed.
    pub fn sends(&mut self, id: usize, place: Rect) {
        if self.things.iter().any(|t| t.id == id && t.stage != Stage::Sinks) {
            return;
        }
        self.things.push(Thing::new(id, place, Stage::Held));
        self.goes(self.things.len() - 1, GOES, 0.0);
    }

    /// A finger comes down on the glass, before anybody else is asked: true if it is on what the edge keeps, or on that as it goes there. Then all of it is this one's, until it is lifted.
    pub fn grabs(&mut self, x: i32, y: i32, t_us: u64) -> bool {
        let edge = self.edge.get();
        let at = (x as f32 / SCALE, y as f32 / SCALE);
        let far = edge.from(at.0);
        let on = |t: &Thing| {
            let (y, there) = edge.stands(middle(t.place.get()), KEEPS.1);
            there > 0.5 && far >= 0.0 && far < t.seen(&edge).max(GRIP.0) && (at.1 - y).abs() < GRIP.1
        };
        let Some(i) = self.things.iter().position(|t| t.last && matches!(t.stage, Stage::Kept | Stage::Goes) && on(t)) else { return false };
        self.close();
        let t = &mut self.things[i];
        // (it comes from where it is to meet the finger, and if it is not in there yet it stops)
        let seen = t.seen(&edge);
        t.lift = Go::at(seen);
        if seen < RISES {
            t.lift.to(RISES, MEETS_FINGER, crate::frame::time());
        }
        t.x.set(t.x.v());
        (t.stage, t.since) = (Stage::Pulled, crate::frame::time());
        t.finger = Some(Finger { since: Some(t_us), ..Finger::down(at, t_us, 0.0) });
        self.grabbed = true;
        true
    }

    /// The application leaves the glass, or the page this is on. What is under a finger or on its way back is in its place; a row that is on its way out is gone: these are the ones the
    /// application takes away now. What the edge keeps stays there.
    pub fn leaves(&mut self) -> Vec<usize> {
        let (edge, mut out) = (self.edge.get(), Vec::new());
        self.grabbed = false;
        // (what was still on its way is there now: the place of what stays under the edge, too)
        let ups: Vec<f32> = self.things.iter().map(|t| self.goes_up(t)).collect();
        let mut ups = ups.into_iter();
        self.things.retain_mut(|t| {
            t.place.set(t.place.get().offset(0, -px(ups.next().unwrap_or(0.0))));
            t.finger = None;
            match (t.stage, t.told) {
                (Stage::Goes | Stage::Kept, had) => {
                    if had == Told::Has {
                        out.push(t.id);
                    }
                    t.told = Told::HasNot;
                    t.back.set(1.0);
                    t.kept(&edge, crate::frame::time());
                    t.last || edge.stacks
                }
                (Stage::Pulled | Stage::Back, Told::HasNot) => {
                    t.kept(&edge, crate::frame::time());
                    true
                }
                (Stage::Under, _) => true,
                _ => false,
            }
        });
        out
    }

    /// The rows that are on their way, laid over the others. (Whoever clips lets it have all of the width: a row goes to the edge.)
    pub fn draw(&self, cv: &mut Canvas) {
        self.things.iter().for_each(|t| t.draw(cv, &self.edge.get()));
    }
    /// All the hills there are now, and the signs in them: one in each black. Where a row is pulled into one that has a sign already, that gives way to the row's own.
    fn blacks(&self) -> (Vec<Hill>, Vec<One>) {
        let edge = self.edge.get();
        let mut all: Vec<(&Thing, Hill)> = self.things.iter().filter_map(|t| Some((t, t.hill(&edge, self.goes_up(t))?))).collect();
        // (one after the other as they were thrown, and those that are not yet at the end)
        all.sort_by_key(|(t, _)| if t.thrown == 0 || matches!(t.stage, Stage::Held | Stage::LetGo) { usize::MAX } else { t.thrown });
        let mut signs: Vec<One> = Vec::new();
        for i in 0..all.len() {
            let (t, mut hill) = all[i];
            let (over, mut own) = (t.takes_over(), One { y: hill.y, there: t.sign.v(), lid: t.lid.v(), back: t.back.v() });
            let meets = all[..i].iter().map(|(o, h)| near(h.y - hill.y) * o.much.v()).fold(0.0, f32::max);
            hill.deep += GROWS * meets * smooth(0.0, TAKES, t.x.v()) * smooth(-GONE, WHOLE, t.seen(&edge)) * t.much.v();
            all[i].1 = hill;
            for s in std::mem::take(&mut signs) {
                let one = near(s.y - hill.y);
                if one >= 1.0 {
                    // (the same sign goes on: from what that one's was to what this one's is. As long as the two places are not one it does not run from here to there: it goes where it stands, and comes where it will)
                    let to = |a: f32, b: f32| between(a, b, over);
                    let two = smooth(PLACES.0, PLACES.1, (s.y - own.y).abs());
                    let y = between(s.y, own.y, between(over, f32::from(u8::from(over > 0.5)), two));
                    own = One { y, there: to(s.there, own.there) * (1.0 - two * (1.0 - (2.0 * over - 1.0).abs())), lid: to(s.lid, own.lid), back: to(s.back, own.back) };
                } else {
                    own.there *= 1.0 - one * (1.0 - over);
                    signs.push(One { there: s.there * (1.0 - one * over), ..s });
                }
            }
            signs.push(own);
        }
        (all.into_iter().map(|a| a.1).collect(), signs)
    }
    /// The edge itself, over all that scrolls and over how that goes out of sight at the head and the foot: it is not the page's.
    pub fn edge(&self, cv: &mut Canvas) {
        let edge = self.edge.get();
        let (hills, signs) = self.blacks();
        if hills.is_empty() {
            return;
        }
        let (ink, line, _) = edge.tones(cv);
        pour(cv, &edge, &hills, ink, line);
        for s in signs {
            let (far, side, there) = s.stands(deep(&hills, s.y));
            sign::draw(cv, (edge.at - edge.to() * far, s.y), side, s.lid, s.back, there, own(WHITE));
        }
    }
}

/// The hills in `ink`, a fine line of so much white along them.
fn pour(cv: &mut Canvas, edge: &Edge, hills: &[Hill], ink: Color, line: f32) {
    let clip = cv.clip().intersect(cv.bounds());
    let ends = |f: fn(&Hill) -> f32| hills.iter().map(f);
    let (top, foot) = (ends(|h| h.y - h.long / 2.0).fold(f32::MAX, f32::min), ends(|h| h.y + h.long / 2.0).fold(f32::MIN, f32::max));
    for y in px(top).max(clip.y0)..px(foot).min(clip.y1) {
        let at = (y as f32 + 0.5) / SCALE;
        let far = deep(hills, at) * SCALE;
        if far < 0.02 {
            continue;
        }
        // (how far from the line a pixel is, not how far along its row)
        let steep = (deep(hills, at + 0.25) - deep(hills, at - 0.25)) / 0.5;
        let lean = 1.0 / steep.hypot(1.0);
        let all = ((far - 0.5 - 2.0 / lean).floor() as i32).max(0);
        let (a, b) = (edge.column(0), edge.column(all));
        cv.blend_span8(y, a.min(b + 1), if a <= b { b } else { a + 1 }, own(ink), 255);
        let seen = (far / 3.0).min(1.0);
        for n in all..(far + 0.5 + 0.5 / lean).ceil() as i32 {
            let inside = (far - n as f32 - 0.5) * lean;
            let c = if line > 0.0 { mix(ink, WHITE, line * seen * (1.5 - inside).clamp(0.0, 1.0)) } else { ink };
            cv.blend(edge.column(n), y, own(c), (inside + 0.5).clamp(0.0, 1.0));
        }
    }
}
#[cfg(test)]
mod tests;
