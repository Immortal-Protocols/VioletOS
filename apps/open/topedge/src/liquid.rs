//! The black of the phone's edge as a liquid (companion/mac/taste/os-store/liquid.js, version 8).
//!
//! It is one field of distances, in points on the 360 x 800 screen: the glass's top edge, out of which a finger pulls something to take hold of
//! (cloth.rs), what hangs from it by itself, and beside that the drop of what else goes on (420), all joined by smooth minimums. Necks and shoulders are never drawn,
//! they come out of the shapes standing near each other. The glass is round at its corners, and what is wide flows into that round: from a
//! straight line it would meet it in a tip (25 December, the owner: "you can see a hard edge corner on the liquid design"). Its left and
//! right are no part of it: the page is free there ("why is there the liquid edge right and left, I don't like that"). A row of the screen is walked along that field in steps as long as the field says the
//! outline is away, so a whole frame asks for it some ten thousand times, not a million.
use crate::{
    cloth::{Cloth, Foot, Hangs},
    isle::Isle,
};
use violet::faceplate::{
    spring::{smoothstep, spring, Motion},
    tokens::Spring,
};

/// What turns a corner as it looks into the radius of the curve (violet::corner).
pub const SQ: f32 = 1.268;
pub const HALF_W: f32 = 180.0;
/// `x` its middle, `w` half the width, `h` how deep, `r` the lower corners, `k` how wide it runs out to the sides.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub x: f32,
    pub w: f32,
    pub h: f32,
    pub r: f32,
    pub k: f32,
}
/// The front camera of the Moto G Play 2024: how far its middle lies under the glass's edge, and how large it is. Measured
/// on 25 December 2026 from a photo of the glass laid over the phone's own picture of the page it showed (they fit to an
/// eighth of a device pixel: middle 359.7, 43.7, radius 24.5).
pub const CAMERA_X: f32 = HALF_W;
pub const CAMERA_Y: f32 = 21.85;
pub const CAMERA_R: f32 = 12.25;
/// Round the camera, when nothing is said: its round end has the camera's own middle, so the black is as wide all round it
/// (2), and it ends where the band does. Display draws it itself (system/compositor/drop.alpha), so at rest there is no
/// frame of the edge at all.
pub const REST: Shape = Shape { x: HALF_W, w: 14.2, h: 36.0, r: 14.2, k: 22.0 };
/// The volume: low and narrow, for one row (card.rs `ROW_OF_SOUND`), 20 from what stands in that to every side; its corner is that and half the row. (The others are measured by what stands in them: card.rs. It was a white box
/// in a card twice as large: "the sound slider ... new version for that since we now have the new design", 27 December.)
pub const SLIDER: Shape = Shape { x: HALF_W, w: 118.0, h: 90.0, r: 32.0 * SQ, k: JOIN };
/// So much wider the drop round the camera runs out into what is pulled down behind it.
const MEET: f32 = 58.0;
/// How wide something large runs out into the edge: a small round, so that the page ends beside it as it does everywhere.
pub const JOIN: f32 = 34.0;
/// The glass's own corner: 39 as it looks, on the curve the phone's windows have (violet::faceplate::studio `GLASS`).
const GLASS: f32 = 39.0 * SQ;
const GLASS_BEND: f32 = 2.64;
/// What else goes on hangs beside the first thing as a drop: half as wide as this, twice as deep, as deep as a bead; joined to the edge so.
pub const DROP: f32 = CAMERA_Y;
const DROP_JOIN: f32 = 22.0;

/// The depth first, the width a little later, the shoulders last.
/// (response in seconds, damping)
/// They hardly swing, and the underside gives once and is still. (26 December, the owner: "I love the liquid stuff but we need to refine it",
/// "kinda wiggly".)
const OWN: [(f32, f32); 5] = [(0.40, 0.95), (0.45, 0.92), (0.43, 0.86), (0.40, 1.0), (0.58, 1.0)];
const BOW: Spring = spring(0.36, 0.68);
/// The volume comes in 0.28 s: somebody presses its key and looks. It is low, so its sides go ahead: what stands in it is a line from one to the other.
const QUICK: [(f32, f32); 5] = [(0.28, 0.95), (0.24, 0.94), (0.28, 0.90), (0.24, 1.0), (0.34, 1.0)];
/// The drop parts from the bead and goes back into it: where it is, how large it is.
const PARTS: [Spring; 2] = [spring(0.46, 0.94), spring(0.40, 1.0)];
const JOINS: [Spring; 2] = [spring(0.22, 1.0), spring(0.24, 1.0)];

/// What moves by points says so to its spring, which then brakes over the last of them and ends without a pause (faceplate/spring.rs `step_evenly`).
pub const PACE: f32 = 30.0;

pub struct Liquid {
    pub x: Motion,
    pub w: Motion,
    pub h: Motion,
    pub r: Motion,
    pub k: Motion,
    pub bow: Motion,
    with: [(f32, f32); 5],
    /// By how much longer it is at its left and at its right, because the line in it is pulled there (the volume's): by so much it is less deep, and there is never more of it.
    pub leans: [f32; 2],
    /// The drop beside it: its middle, and half its width (0: there is none).
    drop: [Motion; 2],
    /// It hangs over a dark page. (Nothing runs along its edge there: a fine line did, and black over black has none; the owner, 28 December.)
    pub night: bool,
    /// What is pulled down (cloth.rs). While it is no lower than what hangs from the edge by itself both are one liquid; further down it is all.
    pub cloth: Cloth,
    /// The word beside the camera, opened (isle.rs): as far as that is, what hangs here is on its way to beside the glass.
    pub isle: Isle,
}

impl Default for Liquid {
    fn default() -> Self {
        Liquid {
            x: Motion::at(HALF_W),
            w: Motion::at(REST.w),
            h: Motion::at(REST.h),
            r: Motion::at(REST.r),
            k: Motion::at(REST.k),
            bow: Motion::at(0.0),
            with: OWN,
            leans: [0.0; 2],
            drop: [Motion::at(HALF_W), Motion::at(0.0)],
            night: false,
            cloth: Cloth::default(),
            isle: Isle::default(),
        }
    }
}

impl Liquid {
    fn each(&mut self) -> [&mut Motion; 5] {
        [&mut self.x, &mut self.w, &mut self.h, &mut self.r, &mut self.k]
    }
    /// The shape it goes to.
    pub fn aims_at(&self) -> Shape {
        Shape { x: self.x.target, w: self.w.target, h: self.h.target, r: self.r.target, k: self.k.target }
    }
    /// Go to a shape, each of its measures on its own spring, or all on one.
    pub fn to(&mut self, s: Shape, by: Option<Spring>) {
        self.with = by.map_or(OWN, |b| [(b.response, b.damping_ratio); 5]);
        for (m, v) in self.each().into_iter().zip([s.x, s.w, s.h, s.r, s.k]) {
            m.aim(v);
        }
    }
    /// It goes there in less time.
    pub fn quickly(&mut self) {
        self.with = QUICK;
    }
    /// The lower corners come back slowly, so that what goes back up stays round.
    pub fn slow_corner(&mut self) {
        self.with[3] = (0.95, 1.0);
    }
    pub fn set(&mut self, s: Shape) {
        for (m, v) in self.each().into_iter().zip([s.x, s.w, s.h, s.r, s.k]) {
            m.set(v);
        }
        self.bow.set(0.0);
    }
    /// Something else goes on: its drop parts from the body's right end and hangs with its middle at `x`; or it goes back into the body.
    pub fn beside(&mut self, x: Option<f32>, at_once: bool) {
        let (now, then) = (self.x.value + self.w.value, self.x.target + self.w.target);
        let (to, r) = x.map_or((then - 12.0, 0.0), |x| (x, DROP));
        let [at, size] = &mut self.drop;
        if at_once {
            (at.set(to), size.set(r));
            return;
        }
        if size.target == r && (r == 0.0 || at.target == to) {
            return;
        }
        if size.value < 1.0 {
            // (it begins inside: what is seen of it first is the body's end that swells)
            at.set(now.min(to) - 12.0);
            size.set(if r > 0.0 { 11.0 } else { 0.0 });
        }
        at.aim(to);
        size.aim(r);
    }
    /// Where it goes to, if there is to be one; and it is there at once.
    pub fn drop_aims_at(&self) -> Option<(f32, f32)> {
        let [x, r] = [self.drop[0].target, self.drop[1].target];
        (r > 1.0).then_some((x, r))
    }
    pub fn drop_is_there(&mut self) {
        self.drop.iter_mut().for_each(|m| m.set(m.target));
    }
    /// The drop as it is now, if there is one: its middle, and half its width.
    pub fn drop(&self) -> Option<(f32, f32)> {
        let [x, r] = [self.drop[0].value, self.drop[1].value];
        (r > 1.0).then_some((x, r))
    }
    /// How far from the camera's middle it goes to the side, the drop beside it too: now, and where it is on its way to.
    pub fn reaches(&self) -> (f32, f32) {
        let far = |x: f32, w: f32, at: f32, r: f32| (x + w).max(if r > 1.0 { at + r } else { 0.0 }).max(2.0 * CAMERA_X - x + w) - CAMERA_X;
        let [at, r] = &self.drop;
        let (now, to) = (self.shape(), if self.isle.open() || self.isle.held() { 2.0 * HALF_W } else { self.w.target });
        (far(now.x, now.w, at.value, r.value), far(self.x.target, to, at.target, r.target))
    }
    pub fn kick(&mut self, speed: f32) {
        let v = self.bow.velocity + speed;
        self.bow.to(0.0, v);
    }
    pub fn moving(&self) -> bool {
        self.cloth.moving() || self.isle.moving() || self.x.moving() || self.w.moving() || self.h.moving() || self.r.moving() || self.k.moving() || self.bow.moving() || self.drop.iter().any(Motion::moving)
    }

    pub fn step(&mut self, dt: f32) {
        self.cloth.step(dt);
        self.isle.step(dt);
        // (as many small steps as the drawing's own: a spring's end does not depend on them)
        let was = self.h.value;
        let with = self.with;
        for (m, (response, damping)) in self.each().into_iter().zip(with) {
            if m.moving() {
                m.step_evenly(dt, &spring(response, damping), PACE);
            }
        }
        if self.bow.moving() {
            self.bow.step(dt, &BOW, 0.02);
        }
        let by = if self.drop[1].target > 0.0 { &PARTS } else { &JOINS };
        for (m, s) in self.drop.iter_mut().zip(by) {
            if m.moving() {
                m.step_evenly(dt, s, PACE);
            }
        }
        // the underside is heavy: it runs ahead when the body falls and stays behind when it rises, so it is always round
        let ran = (self.h.value - was).abs() * 3.2;
        if ran > 0.05 {
            self.kick(ran);
        }
    }

    /// How deep the underside hangs. It swings freely up to half of what a body so wide can carry; beyond that it gives less and less, so
    /// that what shoots back up is as round below as a drop, however narrow it is by then, and never runs out into a point.
    fn hangs(&self, w: f32) -> f32 {
        let (bow, half) = (self.bow.value.max(-3.0), (4.0 + 0.36 * w) / 2.0);
        if bow <= half { bow } else { half * (1.0 + (bow / half - 1.0).tanh()) }
    }

    /// What hangs from the edge by itself, as it is at this moment.
    pub fn shape(&self) -> Shape {
        self.isle.shape(self.word())
    }
    /// The same before any of it is opened.
    pub fn word(&self) -> Shape {
        let ([left, right], w) = (self.leans, self.w.value);
        let more = 0.5 * (left + right);
        Shape { x: self.x.value + 0.5 * (right - left), w: w + more, h: self.h.value * w / (w + more), r: self.r.value, k: self.k.value }
    }

    /// The lowest point it reaches.
    pub fn low(&self) -> f32 {
        let body = self.shape().h + self.hangs(self.w.value).max(0.0);
        // (where the two are as deep as each other they are deeper together, by a sixth of how wide they run into each other)
        let (tip, k) = (self.cloth.lowest(), self.joins().max(self.cloth.sheet().map_or(0.0, |s| s.k)));
        let more = if (tip - body).abs() < k { k / 6.0 } else { 0.0 };
        if self.cloth.on() { (tip.max(body) + more + 2.0).min(800.0) } else { body.clamp(0.0, if self.isle.is() { 800.0 } else { 798.0 }) }
    }

    /// How wide what hangs there runs out into the edge now. (As what is pulled comes down behind the drop the two run into each other over a wide
    /// round, or the drop would stand out of it as a beak.)
    fn joins(&self) -> f32 {
        let meet = if self.cloth.on() { MEET * smoothstep(4.0, 30.0, self.cloth.tip) * (1.0 - smoothstep(20.0, 60.0, self.w.value)) } else { 0.0 };
        self.isle.shape(Shape { k: self.k.value.max(1.0), ..REST }).k + meet
    }
    /// What is pulled down is all there is to be seen.
    fn is_all(&self) -> bool {
        self.cloth.on() && self.drop().is_none() && self.cloth.clears(&Shape { k: self.joins(), ..self.shape() })
    }

    pub fn field(&self) -> Field {
        let sheet = self.cloth.sheet();
        if let Some(sheet) = sheet.filter(|_| self.w.value <= REST.w + 0.01 && self.drop().is_none()) {
            // (the drop round the camera is what it grows out of: there is nothing beside it)
            let still = Curve([1.0; Curve::STEPS + 2]);
            return Field { x: sheet.x, w: sheet.half, h: sheet.low, r: 0.0, k: sheet.k, bow: 0.0, cy: 0.0, hh: 0.0, curve: still, belly: None, glass: still, corners: false, drop: None, sheet: Some(Foot::new(sheet)), both: false };
        }
        let s = self.shape();
        let (h, w) = (s.h, s.w.max(2.0));
        Field {
            // (a word that stands there is there while the slim one comes down over it, and goes up again)
            both: sheet.is_some(),
            sheet: sheet.map(Foot::new),
            x: s.x,
            w,
            h,
            r: s.r.max(2.0).min(w),
            k: self.joins(),
            // (opened its underside does not swing)
            bow: self.hangs(self.w.value) * (1.0 - self.isle.wide()),
            cy: (h - 120.0) / 2.0,
            hh: (h + 120.0) / 2.0,
            curve: Curve::new(2.05 + 0.65 * ((w - 18.0) / 70.0).clamp(0.0, 1.0)),
            belly: (self.cloth.on() && sheet.is_none()).then(|| self.cloth.hangs()),
            glass: Curve::new(GLASS_BEND),
            // (narrower than that nothing of it reaches the glass's corners)
            corners: s.x - w < GLASS + s.k || s.x + w > 2.0 * HALF_W - GLASS - s.k || self.drop().is_some(),
            drop: self.drop(),
        }
    }
}

/// One frame's field.
#[derive(Clone, Copy)]
pub struct Field {
    x: f32,
    w: f32,
    h: f32,
    r: f32,
    k: f32,
    bow: f32,
    cy: f32,
    hh: f32,
    /// The curve of the body's corners.
    curve: Curve,
    /// What a finger pulls out of the edge.
    belly: Option<Hangs>,
    /// The glass's corner, and whether anything here is near enough to one.
    glass: Curve,
    corners: bool,
    /// What else goes on: the drop's middle and half its width.
    drop: Option<(f32, f32)>,
    /// What is pulled down is the slim one: it is the body (cloth.rs).
    sheet: Option<Foot>,
    /// And something else hangs there beside it: the body is that, and the two are one liquid.
    both: bool,
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    let (low, d) = if a < b { (a, b - a) } else { (b, a - b) };
    if d >= k {
        return low;
    }
    let h = (k - d) / k;
    low - h * h * h * k / 6.0
}
/// What of the field belongs to a column of pixels and is the same in every row of a frame.
#[derive(Clone, Copy, Default)]
struct Column {
    /// How far past the straight part of the body's side.
    body: f32,
    /// The body's middle here, and half its height. (Its underside sags. Of the slim one: where the column is, and how deep that is there.)
    mid: f32,
    half: f32,
    /// How deep what is pulled down is here, and how much of a depth is a distance.
    deep: f32,
    lean: f32,
    /// How far it is within the round of the glass's corner (0 or less: beside it), and how far from the drop's middle.
    round: f32,
    drop: f32,
    /// Of the slim one, where something else hangs there as well: where the column is, and how deep that is there.
    sheet: (f32, f32),
}

/// The curve |x|^n + |y|^n = 1 of a corner, as a table: how long (1, t) is on it, for t from 0 to 1. A row asks at a hundred places, and
/// three powers at each were most of a frame (11 of 16 ms on the Moto G Play); between two of the table's a pixel of the largest corner is
/// a five-hundredth off.
#[derive(Clone, Copy)]
struct Curve([f32; Curve::STEPS + 2]);
impl Curve {
    const STEPS: usize = 128;
    fn new(n: f32) -> Self {
        Curve(std::array::from_fn(|i| (1.0 + (i as f32 / Self::STEPS as f32).min(1.0).powf(n)).powf(1.0 / n)))
    }
    /// How long (a, b) is on it; both at least 0.
    #[inline(always)]
    fn length(&self, a: f32, b: f32) -> f32 {
        let (long, short) = if a > b { (a, b) } else { (b, a) };
        if short <= 0.0 {
            return long;
        }
        let t = short / long * Self::STEPS as f32;
        let i = (t as usize).min(Self::STEPS);
        long * (self.0[i] + (self.0[i + 1] - self.0[i]) * (t - i as f32))
    }
}
/// A distance from the straight parts, each side of a corner given: `r` its radius.
#[inline(always)]
fn corner(qx: f32, qy: f32, r: f32, curve: &Curve) -> f32 {
    if qx > 0.0 && qy > 0.0 { curve.length(qx, qy) - r } else { qx.max(qy) - r }
}

impl Field {
    fn column(&self, px: f32) -> Column {
        let u = (px - self.x) / self.w;
        let sag = (1.0 - u * u).max(0.0);
        let (deep, lean) = self.belly.map_or((0.0, 1.0), |b| {
            let slope = b.at(px + 0.5) - b.at(px - 0.5);
            (b.at(px), 1.0 / (1.0 + slope * slope).sqrt())
        });
        let round = if self.corners { GLASS - px.min(2.0 * HALF_W - px) } else { 0.0 };
        let sheet = self.sheet.as_ref().map_or((0.0, 0.0), |c| (px, c.of.at(px)));
        let (mid, half) = self.sheet.as_ref().filter(|_| !self.both).map_or((self.cy + self.bow * sag, self.hh), |_| sheet);
        Column { body: (px - self.x).abs() - self.w + self.r, mid, half, deep, lean, round, drop: self.drop.map_or(0.0, |d| (px - d.0).abs()), sheet }
    }

    /// What hangs there: the body, and the drop beside it.
    fn hung(&self, c: &Column, py: f32) -> (f32, Option<(f32, f32)>) {
        if let Some(sheet) = self.sheet.as_ref().filter(|_| !self.both) {
            return (sheet.away(c.mid, py, c.half), None);
        }
        let body = corner(c.body, (py - c.mid).abs() - c.half + self.r, self.r, &self.curve);
        // (a drop: straight down from the edge, and a half round at its foot)
        let drop = self.drop.map(|(_, r)| (if py > r { c.drop.hypot(py - r) } else { c.drop } - r, DROP_JOIN * (r / DROP).min(1.0)));
        (body, drop)
    }
    /// How far from the edge of the glass itself. Its corner is only there for what hangs near it: far from that nothing is drawn in it.
    fn edge(&self, c: &Column, py: f32, body: f32, drop: Option<(f32, f32)>) -> f32 {
        let top = (py - c.deep) * c.lean;
        if c.round <= 0.0 || py >= GLASS {
            return top;
        }
        let near = drop.map_or(body - self.k, |(d, k)| (d - k).min(body - self.k));
        let near = self.slim(c, py).map_or(near, |(d, k)| near.min(d - k));
        // (it leaves the round softly: a bend in this would be one in the edge)
        let far = near.max(0.0);
        top.min(GLASS - self.glass.length(c.round, GLASS - py) + 0.3 * far * far / (far + 12.0))
    }
    /// The slim one where it comes down over something else, or goes up from it, and how softly it runs into that and the edge. (Less and less as it gets as small as the camera: when it is gone nothing is another.)
    fn slim(&self, c: &Column, py: f32) -> Option<(f32, f32)> {
        let sheet = self.sheet.as_ref().filter(|_| self.both)?;
        Some((sheet.away(c.sheet.0, py, c.sheet.1), (sheet.of.k * smoothstep(REST.h, 90.0, sheet.of.low)).max(0.5)))
    }
    /// Under 0: inside the black.
    fn at(&self, c: &Column, py: f32) -> f32 {
        let (body, drop) = self.hung(c, py);
        let d = smin(self.edge(c, py, body, drop), body, self.k);
        let d = self.slim(c, py).map_or(d, |(own, k)| smin(d, own, k));
        drop.map_or(d, |(own, k)| smin(d, own, k))
    }
    /// How far from the glass's own edge (for a test).
    #[cfg(test)]
    fn own(&self, c: &Column, py: f32) -> f32 {
        let (body, drop) = self.hung(c, py);
        self.edge(c, py, body, drop)
    }

    /// How long a step along a row may be, as a share of what the field says: it is a distance, but steeper where the underside slopes,
    /// and along what is pulled down. A step too long lands beyond the outline, and the row ends in a tooth.
    fn stride(&self) -> f32 {
        let slope = 2.0 * self.bow.abs() / self.w;
        (if self.belly.is_some() || self.both { 0.5 } else if self.corners { 0.8 } else if self.sheet.is_some() { 0.6 } else { 1.0 }) / (1.0 + slope * slope).sqrt()
    }

    /// Rows from here to there (points) all look the same: the straight part of the body.
    fn straight(&self) -> (f32, f32) {
        if let Some(Foot { of, .. }) = &self.sheet {
            let from = if self.both { self.h.max(if self.drop.is_some() { 2.0 * DROP } else { 0.0 }).max(self.k) + of.k } else { of.k };
            return (from + 6.0, of.low - of.deep - 1.0);
        }
        let from = self.k + 6.0;
        let from = self.belly.map_or(from, |b| from.max(b.tip().max(b.at(0.0)) + self.k + 6.0));
        let from = if self.corners { from.max(GLASS) } else { from };
        let from = if self.drop.is_some() { from.max(2.0 * DROP + 1.0) } else { from };
        (from, self.h - self.r - self.bow.abs() - 2.0)
    }

    /// A row of the slim one's lower end: from where on there is anything of it, from where to where all is black, and where it ends (device pixels). Only what lies between is asked pixel by pixel. (Asked from side to side
    /// it was a third of a picture.)
    fn spans(&self, y: f32) -> [i32; 4] {
        const EDGE: f32 = 1.25;
        let Some(foot) = self.sheet.as_ref().filter(|f| y > f.of.k + 6.0 && y > f.of.low - f.of.deep && (!self.both || y > self.straight().0)) else { return [0, WIDE, WIDE, WIDE] };
        // (under its lowest row nothing is black, however wide it is there)
        let (out, in_) = (foot.ends(y - EDGE), if y + EDGE < foot.of.low { foot.ends(y + EDGE) } else { (foot.of.x, foot.of.x) });
        [out.0 - EDGE, in_.0 + EDGE, in_.1 - EDGE, out.1 + EDGE].map(|x| ((2.0 * x) as i32).clamp(0, WIDE))
    }
}

/// Pixels of a row from `x0` to `x1`: all of each covered, or as much as `Rows::cover` says from `at` on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Run {
    pub x0: i32,
    pub x1: i32,
    at: Option<usize>,
}

/// The rows a shape covers, in device pixels (two to the point).
#[derive(Default)]
pub struct Rows {
    lines: Vec<(usize, usize)>,
    runs: Vec<Run>,
    cover: Vec<u8>,
    columns: Vec<Column>,
    /// What is pulled down: how deep it is at every column, and the least and the most of eight of them.
    depths: Vec<(f32, f32)>,
    eights: Vec<(f32, f32)>,
}

const WIDE: i32 = 720;

impl Rows {
    /// The rows of whatever hangs from the edge now.
    pub fn of(&mut self, l: &Liquid, rows: usize) {
        // (once it is lower than all that hangs there by itself, one line from side to side is all there is)
        if l.cloth.on() {
            l.cloth.line(&mut self.depths);
        }
        if l.is_all() { self.cloth(rows) } else { self.trace(&l.field(), rows) }
    }

    /// One line from side to side: every column is black down to its own depth.
    fn cloth(&mut self, rows: usize) {
        let Rows { lines, runs, cover, depths, eights, .. } = self;
        lines.clear();
        runs.clear();
        cover.clear();
        eights.clear();
        eights.extend(depths.chunks(8).map(|c| c.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.0), b.max(p.0)))));
        let highest = eights.iter().fold(f32::MAX, |a, p| a.min(p.0));
        let part = |d: f32| ((0.5 - d).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        runs.push(Run { x0: 0, x1: WIDE, at: None });
        for y in 0..rows {
            let p = (y as f32 + 0.5) / 2.0;
            if p < highest - 1.0 {
                lines.push((0, 1));
                continue;
            }
            let first = runs.len();
            let whole = |runs: &mut Vec<Run>, x: i32, n: i32| match runs[first..].last_mut() {
                Some(r) if r.at.is_none() && r.x1 == x => r.x1 = x + n,
                _ => runs.push(Run { x0: x, x1: x + n, at: None }),
            };
            for (i, (least, most)) in eights.iter().enumerate() {
                let x0 = i as i32 * 8;
                if p < least - 1.0 {
                    whole(runs, x0, 8);
                    continue;
                }
                if p > most + 1.0 {
                    continue;
                }
                for x in x0..x0 + 8 {
                    let (depth, lean) = depths[x as usize];
                    // (in device pixels)
                    let d = (p - depth) * lean * 2.0;
                    if d <= -0.5 {
                        whole(runs, x, 1);
                        continue;
                    }
                    let a = part(d);
                    if a == 0 {
                        continue;
                    }
                    match runs[first..].last_mut() {
                        Some(r) if r.at.is_some() && r.x1 == x => r.x1 = x + 1,
                        _ => runs.push(Run { x0: x, x1: x + 1, at: Some(cover.len()) }),
                    }
                    cover.push(a);
                }
            }
            lines.push((first, runs.len()));
        }
    }

    pub fn trace(&mut self, f: &Field, rows: usize) {
        self.lines.clear();
        self.runs.clear();
        self.cover.clear();
        self.columns.clear();
        self.columns.extend((0..=WIDE).map(|x| f.column((x as f32 + 0.5) / 2.0)));
        let (from, to) = f.straight();
        let mut same: Option<(usize, usize)> = None;
        for y in 0..rows {
            let p = (y as f32 + 0.5) / 2.0;
            let flat = p > from && p < to;
            if let Some(line) = same.filter(|_| flat) {
                self.lines.push(line);
                continue;
            }
            let first = self.runs.len();
            self.walk(f, p);
            let line = (first, self.runs.len());
            same = flat.then_some(line);
            self.lines.push(line);
        }
    }

    fn walk(&mut self, f: &Field, y: f32) {
        let Rows { runs, cover, columns, .. } = self;
        let deep = -0.5;
        // the field in device pixels
        let at = |x: i32, y: f32| f.at(&columns[x as usize], y) * 2.0;
        let far = f.stride();
        let first = runs.len();
        let whole = |runs: &mut Vec<Run>, x: i32, n: i32| {
            let x1 = (x + n).min(WIDE);
            match runs[first..].last_mut() {
                Some(r) if r.at.is_none() && r.x1 == x => r.x1 = x1,
                _ => runs.push(Run { x0: x, x1, at: None }),
            }
        };
        let [mut x, black, on, end] = f.spans(y);
        while x < end {
            if x >= black && x < on {
                whole(runs, x, on - x);
                x = on;
                continue;
            }
            let d = at(x, y);
            if d <= deep {
                let n = 1 + ((deep - d) * far) as i32;
                whole(runs, x, n);
                x += n;
            } else if d >= 0.5 {
                x += 1 + ((d - 0.5) * far) as i32;
            } else {
                // (where two edges meet the field is flatter than a distance is: by its slope the rim is as sharp there)
                let (gx, gy) = (at(x + 1, y) - d, at(x, y + 0.5) - d);
                let slope = (gx * gx + gy * gy).sqrt().clamp(0.35, 1.0);
                let part = |d: f32| ((0.5 - d / slope).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                match part(d) {
                    0 => {}
                    255 => whole(runs, x, 1),
                    a => {
                        match runs[first..].last_mut() {
                            Some(r) if r.at.is_some() && r.x1 == x => r.x1 = x + 1,
                            _ => runs.push(Run { x0: x, x1: x + 1, at: Some(cover.len()) }),
                        }
                        cover.push(a);
                    }
                }
                x += 1;
            }
        }
    }

    /// What is pulled down, column by column (`Cloth::line`).
    pub fn depths(&self) -> &[(f32, f32)] {
        &self.depths
    }
    pub fn line(&self, y: usize) -> &[Run] {
        self.lines.get(y).map_or(&[], |&(a, b)| &self.runs[a..b])
    }
    /// Is it only partly covered?
    pub fn partly(&self, r: &Run) -> bool {
        r.at.is_some()
    }
    /// How much of pixel `x` of a run is covered.
    pub fn cover(&self, r: &Run, x: i32) -> u8 {
        r.at.map_or(255, |a| self.cover[a + (x - r.x0) as usize])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cloth;

    const WORD: Shape = Shape { x: 170.0, w: 90.0, h: REST.h, r: 18.0, k: 24.0 };
    const MESSAGE: Shape = Shape { x: HALF_W, w: 149.0, h: 74.0, r: 34.0 * SQ, k: 48.0 };
    const ASK: Shape = Shape { h: 210.0, k: 62.0, ..MESSAGE };

    /// How much each pixel is covered, by the walk and by asking at every one.
    fn rows_are_the_field(l: &Liquid) -> usize {
        let f = l.field();
        let rows = (l.low() * 2.0) as usize + 4;
        let mut walked = Rows::default();
        walked.trace(&f, rows);
        let columns: Vec<Column> = (0..720).map(|x| f.column((x as f32 + 0.5) / 2.0)).collect();
        // (and nothing of it is any lower than it says: that would be cut off)
        let mut wrong = 0;
        for y in (rows..(rows + 60).min(1600)).step_by(2) {
            wrong += columns.iter().filter(|c| f.at(c, (y as f32 + 0.5) / 2.0) < 0.2).count();
        }
        for y in 0..rows {
            let mut line = [0u8; 720];
            for r in walked.line(y) {
                (r.x0..r.x1).for_each(|x| line[x as usize] = walked.cover(r, x));
            }
            for (x, c) in columns.iter().enumerate() {
                let d = f.at(c, (y as f32 + 0.5) / 2.0) * 2.0;
                wrong += usize::from(if d <= -0.5 { line[x] != 255 } else if d >= 0.5 { line[x] != 0 } else { false });
            }
        }
        wrong
    }

    #[test]
    fn the_walk_along_a_row_misses_nothing() {
        let _look = violet::faceplate::look::hold_worn();
        let mut l = Liquid::default();
        assert_eq!(rows_are_the_field(&l), 0, "at rest");
        for s in [WORD, MESSAGE, SLIDER, ASK] {
            l.to(s, None);
            for i in 0..50 {
                l.step(1.0 / 60.0);
                assert!(rows_are_the_field(&l) == 0, "{s:?} on its way, frame {i}");
            }
        }
        // pulled, anywhere, slowly and far, with something hanging there and without
        for s in [REST, WORD, MESSAGE] {
            for x in [-160.0, 0.0, 120.0] {
                l.set(s);
                l.cloth.begins();
                for deep in 0..120 {
                    l.cloth.follows(deep as f32 * 2.0, x);
                    l.step(1.0 / 60.0);
                    let wrong = rows_are_the_field(&l);
                    assert!(wrong == 0, "{s:?} pulled at {x} to {deep}: {wrong} pixels");
                }
                l.cloth.goes(cloth::Stop::Up, 0.0, true);
            }
        }
        // the slim one, on a light page and on a dark one
        for (x, night) in [(-160.0, false), (0.0, true), (120.0, false)] {
            let mut l = Liquid { night, ..Liquid::default() };
            l.cloth.slim = true;
            l.cloth.begins();
            for deep in 0..150 {
                l.cloth.follows(deep as f32 * 3.0, x);
                l.step(1.0 / 60.0);
                let wrong = rows_are_the_field(&l);
                assert!(wrong == 0, "slim, pulled at {x} to {deep}: {wrong} pixels");
            }
        }
        // the slim one over a word that stands there, and over two things, down and up again
        for (x, w, drop) in [(HALF_W, 101.0, None), (148.0, 112.0, Some(148.0 + 112.0 + 15.0 + DROP))] {
            let mut l = Liquid::default();
            l.cloth.slim = true;
            l.set(Shape { x, w, h: 2.0 * CAMERA_Y, r: CAMERA_Y, k: 28.0 });
            l.beside(drop, true);
            l.cloth.begins();
            for i in 0..140 {
                if i < 100 { l.cloth.follows(i as f32 * 4.6, 60.0) } else if i == 100 { l.cloth.goes(cloth::Stop::Up, 0.0, false) }
                l.step(1.0 / 60.0);
                let wrong = rows_are_the_field(&l);
                assert!(wrong == 0, "slim over a word, {drop:?}, frame {i}, {}: {wrong} pixels", l.cloth.tip);
            }
        }
        // beside something else that goes on: how its drop parts from the bead, and goes back into it
        let two = Shape { x: 148.0, w: 112.0, h: 2.0 * CAMERA_Y, r: CAMERA_Y, k: 28.0 };
        l.set(Shape { x: HALF_W, ..two });
        for i in 0..90 {
            match i {
                0 => (l.to(two, None), l.beside(Some(two.x + two.w + 15.0 + DROP), false)),
                50 => (l.to(REST, None), l.beside(None, false)),
                _ => ((), ()),
            };
            l.step(1.0 / 60.0);
            assert!(rows_are_the_field(&l) == 0, "two at once, frame {i}");
        }
        assert!(l.drop().is_none());
    }

    /// Pulled down and gone up again: every pixel is as its line says, and where the one way of drawing it takes over from the other nothing
    /// is another one. (The drop round the camera was drawn a little otherwise as soon as a finger pulled: "sometimes it still glitches from
    /// one state to another".)
    #[test]
    fn what_is_pulled_down_has_a_whole_outline() {
        let _look = violet::faceplate::look::hold_worn();
        let covers = |rows: &Rows, y: usize| {
            let mut at = [0u8; 720];
            rows.line(y).iter().for_each(|r| (r.x0..r.x1).for_each(|x| at[x as usize] = rows.cover(r, x)));
            at
        };
        let mut l = Liquid::default();
        l.cloth.begins();
        let (mut line, mut both) = (Vec::new(), 0);
        for i in 0..190 {
            match i {
                0..70 => l.cloth.follows(cloth::pulled(8.0, i as f32 * 4.2), 30.0),
                70 => l.cloth.goes(cloth::Stop::Keys, 250.0, false),
                140 => l.cloth.goes(cloth::Stop::Up, 0.0, false),
                _ => {}
            }
            l.step(1.0 / 60.0);
            if !l.cloth.on() {
                break;
            }
            if !l.is_all() {
                continue;
            }
            let rows = (l.low() * 2.0) as usize;
            let mut walked = Rows::default();
            walked.of(&l, rows);
            l.cloth.line(&mut line);
            for y in 0..rows {
                let (p, at) = ((y as f32 + 0.5) / 2.0, covers(&walked, y));
                for x in 0..720 {
                    let d = (p - line[x].0) * line[x].1 * 2.0;
                    assert!(if d <= -0.5 { at[x] == 255 } else if d >= 0.5 { at[x] == 0 } else { true }, "frame {i}, row {y}, column {x}: {} at {d}", at[x]);
                }
            }
            if l.cloth.tip < 150.0 {
                both += 1;
                let mut field = Rows::default();
                field.trace(&l.field(), rows);
                for y in 0..rows {
                    let (a, b) = (covers(&walked, y), covers(&field, y));
                    // (at the glass's very sides the page's corner is as steep as a wall)
                    let worst = (6..714).max_by_key(|&x| a[x].abs_diff(b[x])).unwrap_or(6);
                    assert!(a[worst].abs_diff(b[worst]) < 14, "frame {i}, row {y}: the two ways of drawing it differ at {worst}: {} and {}, {:?}", a[worst], b[worst], &line[worst.max(3) - 3..(worst + 4).min(720)]);
                }
            }
        }
        assert!(both > 2, "{both}");
    }

    /// The outline of what hangs there has no corner anywhere, at rest, under a finger and beside a drop: along it the direction never
    /// changes by more than a round of its size does. What is wide flows into the glass's own round corner; from a straight edge it met it
    /// in a tip. (The owner had found one with the eye: "you can see a hard edge corner on the liquid design".)
    #[test]
    fn its_edge_has_no_corner() {
        let _look = violet::faceplate::look::hold_worn();
        let bead = |w: f32| Shape { x: HALF_W, w, h: 2.0 * CAMERA_Y, r: CAMERA_Y, k: 28.0 };
        let bar = Shape { x: HALF_W, w: 152.0, h: 106.0, r: 38.0 * SQ, k: JOIN };
        for (what, s, drop) in [("a timer", bead(78.0), None), ("a word", bead(134.0), None), ("a longer one", bead(146.0), None), ("a bar", bar, None), ("a question", Shape { h: 230.0, ..bar }, None), ("two at once", Shape { x: 148.0, ..bead(112.0) }, Some(148.0 + 112.0 + 15.0 + DROP))] {
            for held in [0.0, 1.0] {
                let mut l = Liquid::default();
                l.set(Shape { w: s.w + held, h: s.h + held, ..s });
                l.beside(drop, true);
                let f = l.field();
                let at = |x: f32, y: f32| f.at(&f.column(x), y);
                // along the zero line in steps of half a point, from the glass's left side to its right: always at a right angle to the slope
                let slope = |x: f32, y: f32| {
                    let g = (at(x + 0.05, y) - at(x - 0.05, y), at(x, y + 0.05) - at(x, y - 0.05));
                    let n = g.0.hypot(g.1).max(1e-6);
                    (g.0 / n, g.1 / n, n / 0.1)
                };
                let near = |mut x: f32, mut y: f32| {
                    for _ in 0..4 {
                        let (gx, gy, n) = slope(x, y);
                        let d = at(x, y) / n.max(0.3);
                        (x, y) = (x - gx * d, y - gy * d);
                    }
                    (x, y)
                };
                // from the middle of its foot to both sides, until it is the glass's own edge
                let on_glass = |x: f32, y: f32| f.own(&f.column(x), y) > 0.12;
                let (mut sharpest, mut far) = (0.0f32, 0.0f32);
                for to in [1.0f32, -1.0] {
                    let (mut x, mut y) = near(s.x, s.h + held);
                    let mut last: Option<f32> = None;
                    let mut steps = 0;
                    while on_glass(x, y) && steps < 4000 {
                        let (gx, gy, _) = slope(x, y);
                        let way = (gy * to, -gx * to);
                        let turn = way.1.atan2(way.0);
                        if let Some(was) = last {
                            let by = (turn - was + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
                            sharpest = sharpest.max(by.abs() / 0.5);
                        }
                        last = Some(turn);
                        (x, y) = near(x + way.0 * 0.5, y + way.1 * 0.5);
                        far = far.max((x - HALF_W).abs());
                        steps += 1;
                    }
                    assert!(steps < 4000 && y < GLASS, "{what}: it goes up to the glass's edge, and ends at {x}, {y}");
                }
                assert!(far > s.w * 0.9, "{what}: {far}");
                // (the arch between two that stand 15 apart is as tight as anything gets, and the page's own tongue beside a wide bead)
                let most = 1.0 / if drop.is_some() { 3.8 } else { 5.5 };
                assert!(sharpest < most, "{what}, held {held}: a round of {:.1} is the sharpest", 1.0 / sharpest);
            }
        }
    }

    /// How much the outline of everything turns along its length, for the eye: TOPEDGE_CURVES=DIR writes it for each size (x, y, 1 / its round there), half a point apart, from its foot's middle to the glass's right side.
    #[test]
    fn how_the_outlines_bend() {
        let _look = violet::faceplate::look::hold_worn();
        let Ok(dir) = std::env::var("TOPEDGE_CURVES") else { return };
        let bead = |w: f32| Shape { x: HALF_W, w, h: 2.0 * CAMERA_Y, r: CAMERA_Y, k: 28.0 };
        let bar = Shape { x: HALF_W, w: 152.0, h: 106.0, r: 38.0 * SQ, k: JOIN };
        let mut hill = Liquid::default();
        hill.cloth.stands_on(260.0);
        hill.cloth.goes(cloth::Stop::Keys, 0.0, true);
        let mut all = vec![("hill", hill)];
        for (what, s) in [("word", bead(110.0)), ("bar", bar), ("question", Shape { h: 230.0, ..bar })] {
            let mut l = Liquid::default();
            l.set(s);
            all.push((what, l));
        }
        for (what, l) in all {
            let f = l.field();
            let at = |x: f32, y: f32| f.at(&f.column(x), y);
            let slope = |x: f32, y: f32| {
                let g = (at(x + 0.05, y) - at(x - 0.05, y), at(x, y + 0.05) - at(x, y - 0.05));
                let n = g.0.hypot(g.1).max(1e-6);
                (g.0 / n, g.1 / n, n / 0.1)
            };
            let near = |mut x: f32, mut y: f32| {
                for _ in 0..4 {
                    let (gx, gy, n) = slope(x, y);
                    let d = at(x, y) / n.max(0.3);
                    (x, y) = (x - gx * d, y - gy * d);
                }
                (x, y)
            };
            let (mut x, mut y) = near(HALF_W, l.low() - 2.0);
            let mut out = String::new();
            let mut turns: Vec<(f32, f32, f32)> = Vec::new();
            while x < 359.5 && y > 0.3 && turns.len() < 3000 {
                let (gx, gy, _) = slope(x, y);
                let way = (gy, -gx);
                turns.push((x, y, way.1.atan2(way.0)));
                (x, y) = near(x + way.0 * 0.5, y + way.1 * 0.5);
            }
            for w in turns.windows(5) {
                let by = (w[4].2 - w[0].2 + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
                out += &format!("{:.3} {:.3} {:.6}\n", w[2].0, w[2].1, -by / 2.0);
            }
            std::fs::write(format!("{dir}/{what}.txt"), out).unwrap();
        }
    }

    /// Going home is the fastest it moves: the underside hangs far behind, while the body is hardly wider than the camera.
    #[test]
    fn what_closes_fast_keeps_a_whole_outline() {
        let _look = violet::faceplate::look::hold_worn();
        let mut l = Liquid::default();
        for s in [WORD, MESSAGE, SLIDER, ASK] {
            for by in [(0.44, 0.80), (0.42, 0.92), (0.42, 0.62), (0.24, 0.9)] {
                l.set(s);
                l.to(REST, Some(spring(by.0, by.1)));
                l.slow_corner();
                for i in 0..40 {
                    l.step(1.0 / 60.0);
                    let wrong = rows_are_the_field(&l);
                    assert!(wrong == 0, "{s:?} home by {by:?}, frame {i}: {wrong} pixels");
                }
            }
        }
        l.set(REST);
        l.kick(700.0);
        for i in 0..40 {
            l.step(1.0 / 60.0);
            assert!(rows_are_the_field(&l) == 0, "a tap on the drop, frame {i}");
        }
        // a pull that is let go while the body still swings
        for (s, x) in [(REST, 180.0), (REST, 96.0), (MESSAGE, 250.0)] {
            l.set(s);
            l.kick(700.0);
            l.cloth.begins();
            l.cloth.follows(150.0, x - HALF_W);
            l.cloth.goes(cloth::Stop::Up, 0.0, false);
            for i in 0..40 {
                l.step(1.0 / 60.0);
                let wrong = rows_are_the_field(&l);
                assert!(wrong == 0, "let go at {x}, frame {i}: {wrong} pixels");
            }
        }
    }

    /// What it costs, for the eye: run with --nocapture.
    #[test]
    fn a_frame_costs_little() {
        let _look = violet::faceplate::look::hold_worn();
        let mut l = Liquid::default();
        let mut rows = Rows::default();
        for (what, s, pull) in [("a message", MESSAGE, false), ("a word", WORD, false), ("all of it", REST, false), ("the first of a pull", REST, true)] {
            l.set(s);
            l.cloth.goes(if what.contains("all") { cloth::Stop::Keys } else { cloth::Stop::Up }, 0.0, true);
            if pull {
                l.cloth.begins();
                l.cloth.follows(56.0, 20.0);
            }
            let t = std::time::Instant::now();
            for _ in 0..50 {
                rows.of(&l, (l.low() * 2.0) as usize + 3);
            }
            println!("{what}: {:.2} ms a frame", t.elapsed().as_secs_f64() * 20.0);
        }
        for (what, word) in [("the slim one goes up", false), ("the same over a word", true)] {
            let mut l = Liquid::default();
            l.cloth.slim = true;
            l.set(if word { WORD } else { REST });
            l.cloth.begins();
            l.cloth.follows(150.0, 0.0);
            let t = std::time::Instant::now();
            for _ in 0..50 {
                rows.of(&l, (l.low() * 2.0) as usize + 3);
            }
            println!("{what}: {:.2} ms a frame", t.elapsed().as_secs_f64() * 20.0);
        }
    }
}
