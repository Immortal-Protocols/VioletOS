//! What is thrown away goes into the edge of the glass, and for seven seconds the edge keeps it: touched, or pulled out again, it is back. One way for every list (820 of the canvas).
//!
//! The owner, 27 December 2026, late: "when you throw something away, it gets saved on the liquid edge, and then to undo that you can click on that and pull it back … that's what I want
//! to use across all of these throw-away things where you slide something away." And of what was here before, where black ran along the row in five pictures: "the transition from them
//! swiping to the black edge is a bit unsmooth and glitchy, from grey to black."
//!
//! So a row never changes its colour: **it goes under the edge.** It is pushed to the left, for to the right is the way back everywhere, and goes with the finger, one to one. The edge comes to
//! meet it, one soft hill that gets deeper with the push; what of the row lies under the hill is hidden by it, and that is all there is. Let go far enough (`TAKES`), or thrown, the row goes
//! on under the hill at the speed of the hand; the hill gives a little, once, and gets as small as what the edge keeps; the others close up in one movement. What it keeps has a sign on it, our
//! arrow back. Touched, or pulled to the right, the row comes out from under it as it went in, the others make room, and the hill sinks as it gets to its place.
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
//! An id is the row's own for as long as it lives (when a note was made, not where it stands): several can be on their way at once, and the list is shorter by one in the middle of it.
//!
//! **Under an edge that is not the glass's**, to either side: `Taken::at(Side::Right, 348.0)`. The hill comes out of that line, nothing of the thing is seen beyond it, and all else is as
//! above, mirrored. In the control center: the black body's own edge, `.on_black()` (the hill is black as everywhere, with a fine line along it), and `.round(corner)`
//! with the tile's corner. What is as narrow as a tile goes under it as a row does.
use super::{
    back::{touch_time, LOOKS_BACK},
    focus, px, snap,
    spring::{rubberband, smoothstep as smooth, spring, Motion, Tracker, RESTS},
    SCALE,
};
use crate::{canvas::mix_w, corner, dusk::own, mix, shop::parts, Canvas, Color, Rect};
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
const MEETS: f32 = 26.0;
const BEYOND: f32 = 20.0;
/// It stands beside what is seen of its row where that is half out of sight, and sinks as the row's middle gets from so far to so far beyond (points).
const LEAVES: (f32, f32) = (56.0, 100.0);
/// How much deeper it gets, once, while so much of the row is still to be seen.
const DEEPER: (f32, f32, f32) = (3.0, 170.0, -10.0);
/// What the edge keeps: so far in and so long. (One sees 76 of that.) It is that as soon as the row's end has gone so far past the edge, and begins to be while so much of it is still to be seen.
const KEEPS: (f32, f32) = (22.0, 84.0);
const GONE: f32 = 20.0;
const WHOLE: f32 = 16.0;
/// Its line, against a cosine's, which has 1 for both: how soon it leaves its head (less is fuller), and how steeply it comes to its foot (less runs out softer).
const HEAD: f32 = 0.62;
const FOOT: f32 = 0.80;
/// Two hills that are as near as this in how far they come in run into one another.
const MELTS: f32 = 6.0;
/// The sign on it, how thick its line is, and how far out of focus it begins. It gets clear in its place over the last bit of the row's way, and goes with the first bit of the way back.
const SIGN: (f32, f32, f32) = (16.0, 1.6, 2.6);
const SIGNED: f32 = 10.0;
/// A finger has it from here: so far in, and so far over and under its middle.
const GRIP: (f32, f32) = (52.0, 36.0);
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
}
impl Default for Edge {
    fn default() -> Edge {
        Edge { side: Side::Left, at: 0.0, black: false, corner: None, room: (0.0, 800.0) }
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
    /// It is the one that was thrown away last.
    last: bool,
    told: Told,
    /// How far it is pushed towards the edge (points); how much of its room the others have (0 to 1); how far its end has come to meet a finger.
    x: Go,
    closed: Go,
    lift: Go,
    /// How much there is of its hill, and of the sign on that.
    much: Go,
    sign: Go,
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
            told: Told::Has,
            x: at(0.0),
            closed: at(0.0),
            lift: at(0.0),
            much: at(1.0),
            sign: at(1.0),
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
            (Stage::Kept | Stage::Sinks, Told::Has) => Some(Did::Takes(self.id)),
            (Stage::Sinks, Told::HasNot) => Some(Did::Gone),
            (Stage::Pulled | Stage::Back, Told::HasNot) if self.closed.m.target == 0.0 => Some(Did::Brings),
            _ => None,
        }
    }
    fn moves(&self) -> bool {
        matches!(self.stage, Stage::LetGo | Stage::Goes | Stage::Back | Stage::Sinks)
            || self.finger.is_some_and(|f| !f.rests)
            || [&self.x, &self.closed, &self.lift].iter().any(|g| g.moves())
    }

    /// One picture on. False: there is nothing of it any more.
    fn step(&mut self, edge: &Edge, now: Instant) -> bool {
        for (g, fine) in [(&mut self.x, 0.05), (&mut self.lift, 0.05), (&mut self.much, 0.004), (&mut self.sign, 0.01)] {
            g.step(now, fine);
        }
        self.closed.step_evenly(now, self.pitch.get());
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
            Stage::Kept => {}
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
            self.sinks(now);
        }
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
        let long = between(r.height() as f32 / SCALE + 2.0 * BEYOND, KEEPS.1, under);
        let (y, there) = edge.stands(middle(r) - up * under, long);
        let deep = (between(MEETS, KEEPS.0, under) + gives) * smooth(0.0, TAKES, self.x.v()) * self.much.v() * there;
        (!self.stays && deep > 0.02).then_some(Hill { y, deep, long })
    }
    /// How much of the sign on it is there, and at what height.
    fn signed(&self, edge: &Edge, up: f32) -> (f32, f32) {
        let (y, there) = edge.stands(middle(self.place.get()) - up, KEEPS.1);
        let own = !matches!(self.stage, Stage::Held | Stage::LetGo);
        (if own { (1.0 - smooth(-GONE, SIGNED - GONE, self.seen(edge))) * self.sign.v() * smooth(0.6, 1.0, there) } else { 0.0 }, y)
    }
    /// How much of its height there is room for (device pixels): all of it, unless the others have come up already.
    fn room(&self) -> i32 {
        (self.place.get().height() - px(self.up())).max(0)
    }

    fn draw(&self, cv: &mut Canvas, edge: &Edge) {
        let r = self.place.get();
        if matches!(self.stage, Stage::Kept | Stage::Sinks) || r.is_empty() || self.x.v() == 0.0 && self.closed.v() == 0.0 {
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
        self.things.iter().any(|t| t.moves() || t.finger.is_some_and(|f| f.since.is_some()) || !matches!(t.stage, Stage::Held | Stage::Kept))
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
        self.things.iter().map(|t| {
            let r = t.place.get();
            let long = r.height() as f32 / SCALE + 2.0 * BEYOND;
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
        // (one that another has followed is finished with first: so what the application can have back is always the one the edge keeps, however long it was between two pictures)
        let Some((t, did)) = self.things.iter_mut().filter_map(|t| t.owes().map(|did| (t, did))).min_by_key(|(t, _)| t.last) else { return Did::Nothing };
        t.told = match did {
            Did::Takes(_) => Told::HasNot,
            Did::Brings => Told::Has,
            _ => Told::Never,
        };
        did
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
                t.goes(&edge, MAKES_ROOM, speed);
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
            t.sign.set(0.0);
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
        for t in &mut self.things {
            if t.finger.is_some() {
                t.let_go(&edge);
                if t.stage == Stage::Pulled { t.goes(&edge, MAKES_ROOM, 0.0) } else { t.goes_back(0.0) }
            }
        }
        self.things.retain(|t| t.stage != Stage::LetGo || t.x.moves());
    }
    /// The one at `at` goes under the edge: that keeps the last one, and what it kept before is gone for good.
    fn goes(&mut self, at: usize, by: By, speed: f32) {
        let now = crate::frame::time();
        for t in &mut self.things {
            t.last = false;
            match t.stage {
                Stage::Kept => t.sinks(now),
                Stage::Goes => t.sign.set(0.0),
                _ => {}
            }
        }
        let edge = self.edge.get();
        let t = &mut self.things[at];
        t.last = true;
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
                    t.kept(&edge, crate::frame::time());
                    t.last
                }
                (Stage::Pulled | Stage::Back, Told::HasNot) => {
                    t.kept(&edge, crate::frame::time());
                    true
                }
                _ => false,
            }
        });
        out
    }

    /// The rows that are on their way, laid over the others. (Whoever clips lets it have all of the width: a row goes to the edge.)
    pub fn draw(&self, cv: &mut Canvas) {
        self.things.iter().for_each(|t| t.draw(cv, &self.edge.get()));
    }
    /// The edge itself, over all that scrolls and over how that goes out of sight at the head and the foot: it is not the page's.
    pub fn edge(&self, cv: &mut Canvas) {
        let edge = self.edge.get();
        let hills: Vec<Hill> = self.things.iter().filter_map(|t| t.hill(&edge, self.goes_up(t))).collect();
        if hills.is_empty() {
            return;
        }
        let (ink, line, _) = edge.tones(cv);
        pour(cv, &edge, &hills, ink, line);
        for t in &self.things {
            let (there, y) = t.signed(&edge, self.goes_up(t));
            if there > 0.01 {
                sign(cv, edge.at - edge.to() * KEEPS.0 / 2.0, y, there);
            }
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
/// Our arrow back, in the middle of what the edge keeps: it does not move, it only gets clear.
fn sign(cv: &mut Canvas, x: f32, y: f32, there: f32) {
    let (side, width, soft) = SIGN;
    let (x, y) = (x - side / 2.0, y - side / 2.0);
    let room = Rect::new(px(x) - 4, px(y) - 4, px(x + side) + 4, px(y + side) + 4);
    focus::soft(cv, room, soft * (1.0 - there), there, own(WHITE), |cv, dx, dy| parts::icon(cv, "undo", x + dx as f32 / SCALE, y + dy as f32 / SCALE, side, width, WHITE));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faceplate::{feel, kit, look, studio as st, Typography};

    /// On the test's own clock.
    fn on<T>(now: Instant, f: impl FnOnce() -> T) -> T {
        crate::frame::stands_at(Some(now));
        let out = f();
        crate::frame::stands_at(None);
        out
    }
    fn dressed() -> std::sync::MutexGuard<'static, ()> {
        let lock = look::hold_worn();
        look::wear(look::settings_from(&look::PHONE_BASE));
        lock
    }

    const PICTURE: Duration = Duration::from_micros(16_667);
    const PITCH: f32 = st::ROW_H + st::GAP;
    const TOP: f32 = 180.0;
    const WORDS: [[&str; 3]; 8] = [
        ["Water", "Pump behind the school works again", "Today"],
        ["Radio", "News on 102.4 at seven and at nineteen", "Yesterday"],
        ["Tape for Sunday", "Side A, Grey room, Line out", "21 December"],
        ["Shopping", "Milk, bread, two lemons", "20 December"],
        ["Ideas", "A clock that shows the tide", "18 December"],
        ["Letter", "Dear all, it was a long summer", "11 December"],
        ["Packing", "Boots, rope, the small stove", "3 December"],
        ["Songs", "Two for the road", "1 December"],
    ];

    /// A list on a phone in a hand: what an application does with this.
    struct List {
        taken: Taken,
        f: Typography,
        rows: Vec<usize>,
        /// What can be had back: where it stood, and which it was.
        gone: Option<(usize, usize)>,
        said: Vec<Did>,
        off: f32,
        now: Instant,
        cv: Canvas,
        y: f32,
        shots: Option<(String, usize)>,
    }
    impl List {
        fn new() -> List {
            List::with(Taken::default(), false)
        }
        fn with(taken: Taken, night: bool) -> List {
            let mut l = List { taken, f: Typography::load(), rows: (0..8).collect(), gone: None, said: Vec::new(), off: 0.0, now: Instant::now(), cv: Canvas::new(crate::W, crate::H), y: 0.0, shots: None };
            l.cv.in_the_dark(night);
            l.draw();
            l
        }
        fn place(&self, id: usize) -> Rect {
            let n = self.rows.iter().position(|r| *r == id).unwrap() as f32;
            kit::place([st::EDGE, TOP + n * PITCH - self.off, kit::W, st::ROW_H])
        }
        fn row(cv: &mut Canvas, f: &Typography, id: usize, y: f32) {
            let [name, line, day] = WORDS[id];
            kit::tile(cv, [st::EDGE, y, kit::W, st::ROW_H], st::TILE);
            kit::lines(cv, f, [y, st::ROW_H], st::COLUMN, 270.0, &[(name, st::INK), (line, parts::SOFT_TILE)]);
            f.label_end(cv, parts::body(), day, kit::LINE_END, y + 20.0, parts::SOFT_TILE);
        }
        fn draw(&mut self) {
            let (cv, taken, off) = (&mut self.cv, &self.taken, snap(self.off));
            st::page(cv);
            taken.scrolled(off);
            cv.shifted(-px(off), |cv| {
                kit::name(cv, &self.f, "Notes", 0.0, st::NAME_TOP - off);
                let mut y = TOP - off;
                for &id in &self.rows {
                    let (there, up) = taken.row(id, kit::place([st::EDGE, y, kit::W, st::ROW_H]), PITCH);
                    if there {
                        List::row(cv, &self.f, id, y);
                    }
                    y += PITCH - up;
                    cv.shift_by(-px(up));
                }
            });
            taken.draw(cv);
            taken.edge(cv);
            if let Some((dir, n)) = &mut self.shots {
                let mut out = format!("P6 {} {} 255\n", cv.w, cv.h).into_bytes();
                out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
                std::fs::write(format!("{dir}/{n:03}.ppm"), out).unwrap();
                *n += 1;
            }
        }
        /// The next picture.
        fn frame(&mut self) -> Did {
            self.now += PICTURE;
            let did = on(self.now, || self.taken.advance());
            match did {
                Did::Takes(id) => {
                    let at = self.rows.iter().position(|r| *r == id).unwrap();
                    self.gone = Some((at, self.rows.remove(at)));
                }
                Did::Brings => {
                    let (at, id) = self.gone.take().unwrap();
                    self.rows.insert(at, id);
                }
                Did::Gone => self.gone = None,
                Did::Nothing => {}
            }
            if did != Did::Nothing {
                self.said.push(did);
            }
            self.draw();
            did
        }
        fn frames(&mut self, n: usize) {
            (0..n).for_each(|_| {
                self.frame();
            });
        }
        fn heard(&mut self) -> Vec<Did> {
            std::mem::take(&mut self.said)
        }
        /// A finger comes down at `x` on the middle of a row.
        fn down(&mut self, id: usize, x: f32) {
            let r = self.place(id);
            self.y = middle(r);
            on(self.now, || self.taken.begin(Some((id, r)), px(x), px(self.y), touch_time(self.now)));
        }
        fn grabs(&mut self, x: f32, y: f32) -> bool {
            self.y = y;
            on(self.now, || self.taken.grabs(px(x), px(y), touch_time(self.now)))
        }
        /// It goes from x to x in so many pictures, twice as many touches as pictures (one that rests says nothing); `look`: at each picture, with where the finger is by then.
        fn drag(&mut self, from: f32, to: f32, pictures: usize, mut look: impl FnMut(&List, f32)) {
            for i in 0..pictures {
                for (part, ms) in [(0.45, 7.5), (1.0, 16.0)] {
                    let x = from + (to - from) * (i as f32 + part) / pictures as f32;
                    let at = self.now + Duration::from_secs_f32(ms / 1000.0);
                    if from != to {
                        on(at, || self.taken.follow(px(x), px(self.y), touch_time(at)));
                    }
                }
                self.frame();
                look(self, from + (to - from) * (i as f32 + 1.0) / pictures as f32);
            }
        }
        fn lift(&mut self, x: f32) -> bool {
            let at = self.now + Duration::from_millis(3);
            on(at, || self.taken.release(px(x), px(self.y), touch_time(at)))
        }
        /// A push from the right to so far to the left, and let go.
        fn throws(&mut self, id: usize, by: f32, pictures: usize) {
            self.down(id, 320.0);
            self.drag(320.0, 320.0 - by, pictures, |_, _| {});
            self.lift(320.0 - by);
        }
        fn x(&self, id: usize) -> f32 {
            self.taken.things.iter().find(|t| t.id == id).map_or(0.0, |t| t.x.v())
        }
    }

    /// Where the row begins in the canvas's rows, and a strip of it over its words, where there is nothing but its own ground.
    fn strip(r: Rect) -> std::ops::Range<i32> {
        r.y0 + 8..r.y0 + 30
    }
    fn is(c: &Canvas, x: i32, y: i32) -> u32 {
        c.get(x, y) & 0xff
    }

    /// Pushed a little and let go, the row is where it was, dot for dot, and nobody hears of it.
    #[test]
    fn a_row_pushed_a_little_comes_back() {
        let _look = dressed();
        let mut l = List::new();
        let was = l.cv.px.to_vec();
        l.down(2, 320.0);
        l.drag(320.0, 240.0, 14, |_, _| {});
        l.drag(240.0, 240.0, 8, |_, _| {});
        assert!(l.taken.engaged() && (l.x(2) - 80.0).abs() < 0.02 && !l.taken.animating(), "it is with the finger, and rests as that does: {}", l.x(2));
        assert!(l.lift(240.0) && l.taken.animating());
        let mut at = vec![l.x(2)];
        while l.taken.animating() {
            l.frame();
            at.push(l.x(2));
        }
        assert!(at.windows(2).all(|w| w[1] <= w[0]) && at.iter().all(|x| *x >= 0.0), "one way, and never past its place: {at:?}");
        assert!(l.cv.px[..] == was[..] && l.heard().is_empty() && !l.taken.engaged() && l.taken.due().is_none() && l.rows.len() == 8);
    }

    /// The row is under the finger, to the pixel, and stays as light as it is: what can be seen of it is what it was, only farther to the left. (Black ran along it before.)
    #[test]
    fn a_row_goes_with_the_finger_and_never_changes_its_colour() {
        let _look = dressed();
        let mut l = List::new();
        let (was, r) = (l.cv.px.to_vec(), l.place(2));
        l.down(2, 330.0);
        let mut n = 0;
        l.drag(330.0, 130.0, 40, |l, finger| {
            n += 1;
            let x = px(l.x(2));
            // (what the finger was ahead of it is taken up by now)
            assert!(n < 14 || (330.0 - finger - l.x(2)).abs() < 2.5, "picture {n}: the finger at {}, the row at {}", 330.0 - finger, l.x(2));
            let hill = px(MEETS + DEEPER.0) + 2;
            for y in (r.y0..r.y1).step_by(3) {
                for x1 in hill.max(r.x0 - x)..crate::W as i32 - x {
                    assert_eq!(l.cv.get(x1, y), was[y as usize * crate::W + (x1 + x) as usize], "picture {n}: at {x1} {y}");
                }
            }
        });
        // by itself it goes between the pixels as well, and is still nothing but itself
        l.lift(130.0);
        for _ in 0..12 {
            l.frame();
            let end = px(352.0 - l.x(2) - WAITS * l.taken.things[0].closed.v()) - 40;
            for y in strip(r).filter(|y| *y < r.y0 + l.taken.things[0].room() - 40) {
                for x in px(MEETS + DEEPER.0) + 2..end {
                    assert_eq!(is(&l.cv, x, y), st::TILE & 0xff, "{x} {y}");
                }
            }
        }
    }

    /// With a finger that goes evenly it goes evenly; let go it goes on at that finger's speed, never stops and never turns until it is out of sight.
    #[test]
    fn let_go_it_goes_on_as_it_went() {
        let _look = dressed();
        for (by, pictures) in [(150.0, 30), (150.0, 12), (80.0, 5)] {
            let mut l = List::new();
            let mut at = Vec::new();
            l.down(2, 330.0);
            l.drag(330.0, 330.0 - by, pictures, |l, _| at.push(l.x(2)));
            let own = by / pictures as f32;
            let steps: Vec<f32> = at.windows(2).map(|w| w[1] - w[0]).collect();
            assert!(steps.iter().skip(10).all(|s| (s - own).abs() < 0.8), "{own} a picture: {steps:?}");
            l.lift(330.0 - by);
            let held = at.len();
            while l.x(2) < 330.0 && at.len() < held + 60 {
                l.frame();
                at.push(l.x(2));
            }
            let steps: Vec<f32> = at.windows(2).map(|w| w[1] - w[0]).collect();
            let first = steps[held - 1];
            assert!(first > 0.7 * own && first < own + 12.0, "it sets off as it went, {own} a picture: {:?}", &steps[held - 3..held + 6]);
            assert!(steps[held - 1..].iter().all(|s| *s > 0.0) && steps[held..].windows(2).all(|w| (w[1] - w[0]).abs() < 13.0), "{:?}", &steps[held - 1..]);
            assert!(at.len() - held < 30, "half a second at the most: {}", at.len() - held);
        }
    }

    /// Pushed far enough it goes under the edge and the others close up, as one and in one movement; the edge keeps it for seven seconds, and then it is as if it had never been there.
    #[test]
    fn it_goes_under_the_edge_and_the_others_close_up() {
        let _look = dressed();
        feel::record(true);
        let mut l = List::new();
        let r = l.place(2);
        l.throws(2, 150.0, 18);
        assert_eq!(feel::take(), ["commit"], "it is felt where letting go sends it on");
        feel::record(false);
        let (mut up, mut n) = (vec![0.0], 0);
        while l.rows.len() == 8 {
            l.frame();
            n += 1;
            up.push(l.taken.things[0].up());
            assert!(n < 60);
        }
        assert!(l.heard() == [Did::Takes(2)] && (24..46).contains(&n), "{n} pictures");
        let steps: Vec<f32> = up.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(steps.iter().all(|s| (0.0..9.0).contains(s) && (s * SCALE).fract() == 0.0) && *up.last().unwrap() == PITCH, "one way, calmly, by whole pixels: {steps:?}");
        l.frames(20);
        assert!(l.taken.due().is_some() && !l.taken.animating() && !l.taken.engaged());
        // what the edge keeps: black at the glass, so far in, and flat into it over and under it; the sign in it is white
        let (x, y) = (px(KEEPS.0), (r.y0 + r.y1) / 2);
        assert!(is(&l.cv, x - 3, y) < 8 && is(&l.cv, x + 3, y) == st::TILE & 0xff, "{:x} {:x}", l.cv.get(x - 3, y), l.cv.get(x + 3, y));
        let long = (0..crate::H as i32).filter(|y| is(&l.cv, 0, *y) < 100).count() as f32 / SCALE;
        assert!((74.0..79.0).contains(&long), "so long one sees it: {long}");
        assert!((y - 16..y + 16).flat_map(|y| (4..40).map(move |x| (x, y))).filter(|(x, y)| is(&l.cv, *x, *y) > 240).count() > 60, "its sign");
        // it is so for seven seconds
        l.frames(330);
        assert!(l.taken.due().is_some() && l.heard().is_empty());
        l.frames(110);
        assert!(l.taken.due().is_none() && !l.taken.animating() && l.heard() == [Did::Gone] && l.taken.things.is_empty());
        let mut never = List::new();
        never.rows.remove(2);
        never.draw();
        assert!(l.cv.px[..] == never.cv.px[..], "as if it had never been there");
    }

    /// Touched, or pulled out: the others make room, and the row is in its place again, dot for dot.
    #[test]
    fn what_the_edge_keeps_can_be_had_back() {
        let _look = dressed();
        for pull in [None, Some(12), Some(30)] {
            let mut l = List::new();
            let (was, y) = (l.cv.px.to_vec(), middle(l.place(3)));
            l.throws(3, 150.0, 14);
            l.frames(60);
            assert_eq!(l.heard(), [Did::Takes(3)]);
            assert!(!l.grabs(60.0, y) && !l.grabs(20.0, y + 40.0) && l.grabs(48.0, y + 33.0) && l.taken.has_finger(), "a finger has it 52 in and 72 high");
            if let Some(pictures) = pull {
                let mut at = Vec::new();
                l.drag(20.0, 210.0, pictures, |l, _| at.push(l.x(3)));
                let steps: Vec<f32> = at.windows(2).map(|w| w[0] - w[1]).collect();
                let own = 190.0 / pictures as f32;
                assert!(steps.iter().skip(8).all(|s| (s - own).abs() < 0.6), "one to one, {own} a picture: {steps:?}");
            }
            assert!(l.lift(if pull.is_some() { 210.0 } else { 20.0 }));
            let mut n = 0;
            while l.taken.animating() {
                l.frame();
                n += 1;
            }
            assert!(l.heard() == [Did::Brings] && n < 75, "{pull:?}: {n} pictures");
            assert!(l.rows == (0..8).collect::<Vec<_>>() && !l.taken.engaged() && l.taken.due().is_none() && !l.taken.has_finger());
            assert!(l.cv.px[..] == was[..], "it is where it was ({pull:?})");
        }
    }

    /// Pulled out a little and let go of, it goes back under the edge, and can be had for another seven seconds.
    #[test]
    fn pulled_a_little_it_stays_under_the_edge() {
        let _look = dressed();
        let mut l = List::new();
        let y = middle(l.place(1));
        l.throws(1, 150.0, 14);
        l.frames(300);
        assert!(l.grabs(16.0, y));
        l.drag(16.0, 70.0, 12, |_, _| {});
        l.drag(70.0, 70.0, 8, |_, _| {});
        assert!(l.rows.len() == 8 && l.lift(70.0));
        l.frames(60);
        assert!(l.heard() == [Did::Takes(1), Did::Brings, Did::Takes(1)] && l.rows.len() == 7);
        l.frames(300);
        assert!(l.taken.due().is_some());
        // and let go of with a throw it is enough
        assert!(l.grabs(16.0, y));
        l.drag(16.0, 76.0, 4, |_, _| {});
        l.lift(76.0);
        l.frames(80);
        assert!(l.heard() == [Did::Brings] && l.rows.len() == 8 && !l.taken.engaged());
    }

    /// A short, quick push is enough; one that ends with the hand going back is not; one to the right, or up and down, is somebody else's.
    #[test]
    fn a_throw_is_enough_and_other_ways_are_not_its_own() {
        let _look = dressed();
        let mut l = List::new();
        l.throws(4, 58.0, 4);
        l.frames(60);
        assert_eq!(l.heard(), [Did::Takes(4)]);
        let mut l = List::new();
        l.down(4, 320.0);
        l.drag(320.0, 150.0, 14, |_, _| {});
        l.drag(150.0, 190.0, 5, |_, _| {});
        l.lift(190.0);
        l.frames(60);
        assert!(l.heard().is_empty() && l.rows.len() == 8 && !l.taken.engaged(), "it thought better of it");
        for (dx, dy) in [(60, 0), (0, 60), (30, -50), (-30, 40)] {
            let mut l = List::new();
            l.down(2, 200.0);
            let y = px(l.y);
            assert!(!l.taken.follow(400 + dx, y + dy, touch_time(l.now)) && !l.taken.engaged(), "{dx} {dy}");
            assert!(!l.taken.release(400 + dx, y + dy, touch_time(l.now)));
            // (a tap is no push)
            l.down(2, 200.0);
            l.frame();
            assert!(!l.lift(203.0) && l.taken.things.is_empty());
        }
        // one that is still a hair from its place leaves a finger to the right to the page as well, and goes there
        let mut l = List::new();
        let was = l.cv.px.to_vec();
        l.throws(4, 60.0, 12);
        while l.x(4) > 5.0 {
            l.frame();
        }
        assert!(l.x(4) > 0.5, "{}", l.x(4));
        l.down(4, 100.0);
        assert!(!on(l.now, || l.taken.follow(px(130.0), px(l.y), touch_time(l.now))) && !l.lift(130.0));
        l.frames(60);
        assert!(l.heard().is_empty() && l.cv.px[..] == was[..] && !l.taken.animating());
    }

    /// What cannot go gives a little under the finger, the edge does not come to meet it, and it comes back.
    #[test]
    fn what_cannot_go_gives_and_comes_back() {
        let _look = dressed();
        let mut l = List::new();
        let (was, r) = (l.cv.px.to_vec(), l.place(2));
        l.down(2, 330.0);
        l.taken.stays();
        l.drag(330.0, 60.0, 16, |_, _| {});
        assert!((20.0..GIVES).contains(&l.x(2)), "{}", l.x(2));
        assert_eq!(is(&l.cv, 0, (r.y0 + r.y1) / 2), st::TILE & 0xff, "no hill");
        l.lift(60.0);
        l.frames(50);
        assert!(l.cv.px[..] == was[..] && l.heard().is_empty());
    }

    /// Several in a row, each before the one before it is out of the way: the edge keeps the last one, at the height where they all went in; those before it are gone for good, and each is heard of.
    #[test]
    fn several_go_one_after_the_other() {
        let _look = dressed();
        let mut l = List::new();
        let y = middle(l.place(2));
        l.throws(2, 110.0, 6);
        l.frames(7);
        l.throws(3, 110.0, 6);
        l.frames(7);
        l.throws(4, 110.0, 6);
        l.frames(80);
        assert_eq!(l.heard(), [Did::Takes(2), Did::Gone, Did::Takes(3), Did::Gone, Did::Takes(4)]);
        assert!(l.rows == [0, 1, 5, 6, 7] && l.gone == Some((2, 4)));
        let hills: Vec<Hill> = l.taken.things.iter().filter_map(|t| t.hill(&l.taken.edge.get(), 0.0)).collect();
        assert_eq!(hills, [Hill { y, deep: KEEPS.0, long: KEEPS.1 }]);
        assert!(l.grabs(16.0, y) && l.lift(16.0));
        l.frames(80);
        assert!(l.heard() == [Did::Brings] && l.rows == [0, 1, 4, 5, 6, 7]);
        // one that is let go of early goes back in peace while the next one is pushed
        let mut l = List::new();
        l.throws(1, 60.0, 12);
        l.frames(3);
        let at = l.x(1);
        l.down(5, 320.0);
        assert!(at > 5.0 && l.x(1) == at);
        l.drag(320.0, 150.0, 10, |_, _| {});
        l.lift(150.0);
        l.frames(60);
        assert!(l.heard() == [Did::Takes(5)] && l.x(1) == 0.0);
    }

    /// What can be had back is always what the edge keeps, whichever of them a finger had first, and if there is no picture for a second just as both of them go.
    #[test]
    fn the_last_one_is_the_one_that_can_be_had_back() {
        let _look = dressed();
        let mut l = List::new();
        // (4 is pushed a little and let go of, 2 is thrown, and 4 is caught again and thrown as well)
        l.throws(4, 60.0, 8);
        l.throws(2, 150.0, 4);
        l.throws(4, 150.0, 4);
        l.now += Duration::from_millis(1500);
        l.frames(60);
        assert_eq!(l.heard(), [Did::Takes(2), Did::Gone, Did::Takes(4)]);
        let y = middle(l.taken.things.iter().find(|t| t.last).unwrap().place.get());
        assert!(l.grabs(16.0, y) && l.lift(16.0));
        l.frames(60);
        assert!(l.heard() == [Did::Brings] && l.rows == [0, 1, 3, 4, 5, 6, 7]);
    }

    /// Caught again, wherever it is, it goes on from there: on its way back, on its way under the edge, on its way to its place.
    #[test]
    fn it_can_be_caught_on_its_way() {
        let _look = dressed();
        // let go of early, and caught
        let mut l = List::new();
        let was = l.cv.px.to_vec();
        l.throws(2, 90.0, 14);
        l.frames(4);
        let at = l.x(2);
        l.down(2, 220.0);
        l.frame();
        assert!((10.0..90.0).contains(&at) && l.x(2) == at, "{at}");
        l.drag(220.0, 100.0, 20, |_, _| {});
        assert!((l.x(2) - at - 120.0).abs() < 2.0);
        // let go, and caught by its end as it goes under the edge
        l.lift(100.0);
        l.frames(4);
        let (at, y) = (l.x(2), middle(l.place(2)));
        let seen = 352.0 - at;
        assert!(seen > 40.0 && !l.grabs(seen + 20.0, y) && l.grabs(seen - 10.0, y));
        l.frame();
        assert!((l.x(2) - at).abs() < 0.5, "it stops in the hand: {at}, {}", l.x(2));
        l.drag(seen - 10.0, 300.0, 16, |_, _| {});
        l.lift(300.0);
        l.frames(80);
        assert!(l.heard().is_empty() && l.cv.px[..] == was[..], "the application has not lost it, and hears of nothing");
    }

    /// The hill is where the row is, so it goes along with the list; out of sight it is not there, and scrolled back it is; the row comes into its own room.
    #[test]
    fn it_goes_along_with_the_list() {
        let _look = dressed();
        let mut l = List::new();
        l.taken.between(90.0, 700.0);
        let y = middle(l.place(2));
        l.throws(2, 150.0, 10);
        l.frames(60);
        let hill = |l: &List| l.taken.things[0].hill(&l.taken.edge.get(), 0.0);
        for (off, want) in [(0.0, Some(y)), (77.5, Some(y - 77.5)), (300.0, Some(132.0)), (400.0, None), (120.0, Some(y - 120.0)), (-300.0, Some(658.0))] {
            l.off = off;
            l.frame();
            let is = hill(&l);
            assert!(is.map(|h| h.y) == want && is.is_none_or(|h| h.deep == KEEPS.0), "scrolled by {off}: {is:?}");
            assert_eq!(l.grabs(10.0, want.unwrap_or(y - off)), want.is_some());
            l.taken.close();
        }
        l.taken.clear();
        // (from its own place, in the list as it is by then)
        let mut l = List::new();
        l.throws(2, 150.0, 10);
        l.frames(60);
        l.off = 100.0;
        l.frame();
        assert!(l.grabs(16.0, y - 100.0) && l.lift(16.0));
        l.frames(80);
        let mut never = List::new();
        never.off = 100.0;
        never.draw();
        assert!(l.cv.px[..] == never.cv.px[..]);
    }

    /// The application leaves the glass in the middle of it: what goes is gone, what comes back is there, and what the edge keeps stays there.
    #[test]
    fn whoever_leaves_is_told_what_is_gone() {
        let _look = dressed();
        let mut l = List::new();
        l.throws(1, 150.0, 14);
        l.frames(4);
        l.throws(2, 150.0, 5);
        l.frames(2);
        assert_eq!(on(l.now, || l.taken.leaves()), [1, 2]);
        l.rows.remove(1);
        l.gone = Some((1, l.rows.remove(1)));
        l.frames(20);
        assert!(l.heard().is_empty() && l.taken.due().is_some() && !l.taken.animating() && l.taken.leaves().is_empty() && l.taken.due().is_some());
        let y = middle(l.place(3));
        assert!(l.grabs(16.0, y) && l.lift(8.0));
        l.frames(10);
        assert!(l.heard() == [Did::Brings] && on(l.now, || l.taken.leaves()).is_empty() && l.taken.due().is_none());
        l.frame();
        assert!(l.rows == [0, 2, 3, 4, 5, 6, 7] && l.taken.things.is_empty());
        // the list is another one: what is kept is gone for good, and its hill sinks
        l.throws(2, 150.0, 14);
        l.frames(60);
        l.taken.forgets();
        l.frames(50);
        assert!(l.heard() == [Did::Takes(2), Did::Gone] && l.taken.things.is_empty());
    }

    /// For somebody who wants nothing to move by itself (Settings, `reduce`) it goes with the finger as ever, and is then where it goes to at once; it can be had back as by everybody.
    #[test]
    fn with_less_motion_it_is_simply_there() {
        let _look = look::hold_worn();
        look::wear(look::settings_from(&[&look::PHONE_BASE[..], &[("reduce", "on")]].concat()));
        // (how many different pictures there are of it)
        let changes = |l: &mut List, n: usize| {
            let mut last = l.cv.px.to_vec();
            (0..n).filter(|_| { l.frame(); let new = l.cv.px[..] != last[..]; last = l.cv.px.to_vec(); new }).count()
        };
        let mut l = List::new();
        let was = l.cv.px.to_vec();
        l.down(2, 320.0);
        l.drag(320.0, 170.0, 14, |_, _| {});
        // (where the finger was five milliseconds ago)
        assert!((l.x(2) - 147.0).abs() < 2.0, "the finger has it: {}", l.x(2));
        l.lift(170.0);
        assert!((1..=3).contains(&changes(&mut l, 30)) && l.taken.due().is_some() && !l.taken.animating());
        let y = middle(l.place(3));
        assert!(l.grabs(16.0, y) && l.lift(16.0));
        assert!((1..=3).contains(&changes(&mut l, 30)) && l.cv.px[..] == was[..]);
        l.throws(2, 150.0, 14);
        l.frames(30);
        l.now += STAYS;
        assert!(changes(&mut l, 5) == 1 && l.taken.things.is_empty());
        assert_eq!(l.heard(), [Did::Takes(2), Did::Brings, Did::Takes(2), Did::Gone]);
    }

    /// **No pixel shift.** Every movement is gone through picture by picture: its steps only get smaller as it comes to rest, the last of them is a small part of a pixel, and what is seen then is
    /// what is seen at rest. What goes by whole pixels, the others as they close up and make room, goes on by at least one in every picture until it is there: it never stands and then goes on.
    #[test]
    fn nothing_jumps_as_it_comes_to_rest() {
        let _look = dressed();
        // where the middle of what is dark lies in a box
        let ink = |c: &Canvas, r: Rect| {
            let (mut all, mut at) = (0.0f64, 0.0f64);
            for y in r.y0..r.y1 {
                for x in r.x0..r.x1 {
                    let d = f64::from(0xf0u32.saturating_sub(is(c, x, y)));
                    (all, at) = (all + d, at + d * f64::from(x));
                }
            }
            at / all
        };
        for (what, id) in [("let go of early", 2), ("pulled out again", 3)] {
            let mut l = List::new();
            let r = l.place(id);
            if id == 2 {
                l.throws(2, 90.0, 16);
            } else {
                l.throws(3, 150.0, 14);
                l.frames(60);
                assert!(l.grabs(16.0, middle(r)) && l.lift(16.0));
                l.frames(12);
            }
            let words = Rect::new(px(10.0), r.y0, px(215.0), r.y1);
            let mut at = Vec::new();
            while l.taken.animating() {
                l.frame();
                if l.x(id) < 20.0 {
                    at.push(ink(&l.cv, words));
                }
            }
            let end = at.len();
            at.push({ l.draw(); ink(&l.cv, words) });
            let steps: Vec<f64> = at.windows(2).map(|w| w[1] - w[0]).collect();
            assert!(end > 10 && steps[steps.len() - 1].abs() < 0.12 && steps.iter().rev().take(12).all(|s| *s > -0.05), "{what}: {steps:?}");
            assert!(steps[2..].windows(2).all(|w| w[1] < w[0] + 0.12), "{what}: each is no more than the one before it: {steps:?}");
        }
        // the others close up: whole pixels, box and words together, so that every picture is the last one, moved
        let mut l = List::new();
        l.throws(2, 150.0, 14);
        let mut last = List::new();
        last.rows.remove(2);
        last.draw();
        let (mut seen, mut ways) = (0, vec![px(PITCH)]);
        while l.rows.len() == 8 {
            l.frame();
            let Some(up) = l.taken.things.first().map(|t| px(PITCH - t.up())).filter(|_| l.rows.len() == 8) else { break };
            ways.push(up);
            for y in (px(TOP + 2.0 * PITCH)..crate::H as i32 - up).step_by(7) {
                let row = |c: &Canvas, y: i32| c.px[y as usize * c.w + 60..(y as usize + 1) * c.w].to_vec();
                assert!(row(&l.cv, y + up) == row(&last.cv, y), "{up} over the end of it, row {y}");
            }
            seen += 1;
        }
        assert!(seen > 20);
        // (and then they stand there as the application's own)
        ways.push(0);
        let y = middle(l.place(3));
        assert!(l.grabs(16.0, y) && l.lift(16.0));
        let mut back = vec![0];
        while l.taken.animating() {
            l.frame();
            back.push(l.taken.things.first().map_or(back[back.len() - 1], |t| px(PITCH - t.up())));
        }
        for (what, ways, to) in [("they close up", ways, 0), ("they make room", back, px(PITCH))] {
            // (it slows down for its last pixels, and never stands for two pictures before it is there)
            let mut steps: Vec<i32> = ways.windows(2).map(|w| (w[1] - w[0]).abs()).skip_while(|s| *s == 0).collect();
            while steps.pop_if(|s| *s == 0).is_some() {}
            assert!(steps.windows(2).all(|w| w[0] + w[1] > 0) && steps.iter().sum::<i32>() == px(PITCH) && ways[ways.len() - 1] == to && steps[steps.len() - 1] <= 2, "{what}: {ways:?}");
        }
    }

    /// The hill is one curve: it has no corner anywhere, not where it runs out into the edge either, whatever is pushed and however many there are.
    #[test]
    fn a_hill_is_one_curve_and_runs_out_flat() {
        let bends = |f: &dyn Fn(f32) -> f32, from: f32, to: f32| -> (f32, f32) {
            let at: Vec<f32> = (0..=((to - from) * 4.0) as usize).map(|i| f(from + i as f32 / 4.0)).collect();
            let slope: Vec<f32> = at.windows(2).map(|w| (w[1] - w[0]) * 4.0).collect();
            (slope.iter().fold(0.0, |a: f32, s| a.max(s.abs())), slope.windows(2).fold(0.0, |a: f32, w| a.max((w[1] - w[0]).abs() * 4.0)))
        };
        for h in [Hill { y: 100.0, deep: MEETS + DEEPER.0, long: 120.0 }, Hill { y: 100.0, deep: KEEPS.0, long: KEEPS.1 }] {
            let (steep, bent) = bends(&|y| h.at(y), 0.0, 200.0);
            // (nowhere steeper than 45 degrees, and no bend tighter than one 14 across)
            assert!(steep < 1.0 && bent < 0.14, "{h:?}: {steep}, {bent}");
            assert!(h.at(h.y - h.long / 2.0 + 2.0) < 0.2 && h.at(h.y) == h.deep && h.at(h.y + h.long / 2.0) == 0.0);
        }
        for apart in [0.0, 13.0, 40.0, 84.0] {
            let two = [Hill { y: 100.0, deep: 22.0, long: 88.0 }, Hill { y: 100.0 + apart, deep: 17.0, long: 120.0 }];
            let (steep, bent) = bends(&|y| deep(&two, y), 0.0, 300.0);
            assert!(steep < 1.0 && bent < 0.6, "{apart} apart: {steep}, {bent}");
        }
    }

    /// On a dark page the edge is black too, with a fine line along it by which it is seen, and its sign is white. On hers as well, whatever the look.
    #[test]
    fn on_a_dark_page_the_edge_can_be_seen() {
        let _look = dressed();
        for night in [true, false] {
            let mut l = if night { List::with(Taken::default(), true) } else { List::with(Taken::on_black(), false) };
            let r = l.place(2);
            l.throws(2, 150.0, 14);
            l.frames(60);
            let y = (r.y0 + r.y1) / 2;
            // (under the sign; the rows of the test itself are light on the second page)
            let line = (6..if night { 50 } else { 30 }).flat_map(|x| (20..34).map(move |by| (x, by))).map(|(x, by)| is(&l.cv, x, y + by)).max().unwrap();
            assert!(is(&l.cv, 3, y + 24) == 0 && (!night || (0x38..=0x40).contains(&line)), "the edge, and the line along it: {line:x}");
            assert!((4..40).any(|x| is(&l.cv, x, y) > 0xF0), "the sign is white");
        }
    }

    /// Under an edge that is not the glass's, and to the other side: the same, mirrored, and nothing is seen beyond that edge.
    #[test]
    fn it_goes_to_either_side_under_any_edge() {
        let _look = dressed();
        let play = |mut taken: Taken, side: Side, at: f32, look: &mut dyn FnMut(&Canvas)| {
            let (mut c, to, now) = (Canvas::new(crate::W, crate::H), if side == Side::Left { -1.0 } else { 1.0 }, Instant::now());
            let r = kit::place([if side == Side::Left { at + 8.0 } else { at - 8.0 - 160.0 }, 300.0, 160.0, 72.0]);
            for i in 0..70 {
                let (picture, touch) = (now + PICTURE * i, now + PICTURE * i - Duration::from_millis(2));
                let x = px(180.0 + to * 9.0 * i as f32);
                on(touch, || match i {
                    0 => taken.begin(Some((1, r)), x, px(336.0), touch_time(touch)),
                    1..=14 => { taken.follow(x, px(336.0), touch_time(touch)); }
                    15 => { taken.release(x, px(336.0), touch_time(touch)); }
                    _ => {}
                });
                on(picture, || taken.advance());
                c.fill(c.bounds(), WHITE);
                let (there, _) = taken.row(1, r, 80.0);
                if there {
                    c.soft_rect(r, 46.0, st::TILE);
                    let word = if side == Side::Left { Rect::new(r.x0 + 40, r.y0 + 40, r.x0 + 120, r.y0 + 60) } else { Rect::new(r.x1 - 120, r.y0 + 40, r.x1 - 40, r.y0 + 60) };
                    c.fill(word, st::INK);
                }
                taken.draw(&mut c);
                taken.edge(&mut c);
                look(&c);
            }
        };
        let mut left = Vec::new();
        play(Taken::at(Side::Left, 20.0), Side::Left, 20.0, &mut |c| {
            assert!((0..crate::H as i32).step_by(5).all(|y| (0..px(20.0)).all(|x| is(c, x, y) == 255)), "nothing is seen beyond it");
            left.push(c.px.to_vec());
        });
        let (mut n, mut most) = (0, 0);
        play(Taken::at(Side::Right, 340.0), Side::Right, 340.0, &mut |c| {
            assert!((0..crate::H as i32).step_by(5).all(|y| (px(340.0)..720).all(|x| is(c, x, y) == 255)));
            // (the sign is not mirrored)
            for y in (560..780).filter(|y| !(650..694).contains(y)) {
                for x in 0..720usize {
                    most = most.max((left[n][y * 720 + x] & 0xff).abs_diff(c.px[y * 720 + 719 - x] & 0xff));
                }
            }
            n += 1;
        });
        assert!(n == 70 && most <= 3, "mirrored it is the same: {most}");
    }

    /// Not a test of anything but time: `cargo test --release -p violet taken_time -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn taken_time() {
        let _look = dressed();
        let mut l = List::new();
        l.down(2, 330.0);
        l.drag(330.0, 200.0, 10, |_, _| {});
        let mut time = |l: &mut List, what: &str| {
            let (mut page, mut own) = (Duration::ZERO, Duration::ZERO);
            for _ in 0..200 {
                let at = Instant::now();
                l.draw();
                page += at.elapsed();
                let at = Instant::now();
                l.taken.draw(&mut l.cv);
                l.taken.edge(&mut l.cv);
                own += at.elapsed();
            }
            println!("{what}: {:?} a picture, of which {:?} what is taken", page / 200, own / 200);
        };
        time(&mut l, "under a finger");
        l.lift(200.0);
        l.frames(11);
        time(&mut l, "the others close up");
        l.frames(60);
        time(&mut l, "kept");
    }

    /// All of it for the eye: TAKEN_SHOTS=DIR, ONLY_SHOT=light (or dark, thrown …): every picture of that, as DIR/light/000.ppm. (Without ONLY_SHOT all of them: that is three gigabytes.)
    #[test]
    fn preview() {
        let Ok(dir) = std::env::var("TAKEN_SHOTS") else { return };
        let _look = dressed();
        let on = |name: &str, night: bool, play: &dyn Fn(&mut List)| {
            if std::env::var("ONLY_SHOT").is_ok_and(|w| !w.is_empty() && w != name) {
                return;
            }
            let dir = format!("{dir}/{name}");
            std::fs::create_dir_all(&dir).unwrap();
            let mut l = List::with(Taken::default(), night);
            l.shots = Some((dir, 0));
            play(&mut l);
        };
        let all = |l: &mut List| {
            let y = middle(l.place(2));
            l.down(2, 320.0);
            l.drag(320.0, 184.0, 24, |_, _| {});
            l.lift(184.0);
            l.frames(46);
            assert!(l.grabs(16.0, y));
            l.drag(16.0, 220.0, 24, |_, _| {});
            l.lift(220.0);
            l.frames(50);
        };
        on("light", false, &all);
        on("dark", true, &all);
        on("thrown", false, &|l| { l.throws(2, 60.0, 4); l.frames(60) });
        on("touched", false, &|l| { let y = middle(l.place(2)); l.throws(2, 150.0, 10); l.frames(60); l.grabs(20.0, y); l.frames(4); l.lift(20.0); l.frames(50) });
        on("back", false, &|l| { l.down(2, 320.0); l.drag(320.0, 240.0, 16, |_, _| {}); l.drag(240.0, 240.0, 6, |_, _| {}); l.lift(240.0); l.frames(40) });
        on("several", false, &|l| { l.throws(2, 90.0, 6); l.frames(12); l.throws(3, 90.0, 6); l.frames(30); l.throws(1, 90.0, 6); l.frames(60) });
        on("scrolled", false, &|l| {
            l.taken.between(90.0, 700.0);
            let y = middle(l.place(2));
            l.throws(2, 150.0, 10);
            l.frames(40);
            let mut to = |l: &mut List, off: f32| { let from = l.off; for i in 1..=20 { l.off = from + (off - from) * i as f32 / 20.0; l.frame(); } };
            to(l, 120.0);
            to(l, 380.0);
            to(l, 120.0);
            assert!(l.grabs(16.0, y - 120.0));
            l.drag(16.0, 220.0, 24, |_, _| {});
            l.lift(220.0);
            l.frames(50);
        });
        on("sinks", false, &|l| { l.throws(2, 150.0, 10); l.frames(400); l.shots.as_mut().unwrap().1 = 900; l.frames(60) });
    }
}
