//! How an application's window moves: out of its sign on Home, back into it, and under the finger
//! that swipes it home (motion_draw.rs draws it, moving.rs has when).
//!
//! **One shape.** The window is four numbers: its middle (x and y), its width and its height. Each
//! is a `Part` on a critically damped spring of its own, from where it is and at the speed it has:
//! the middle's answers in 0.18 s, width and height share one of 0.30 s, so the place is there
//! first and the size follows (iOS 27, measured frame by frame on 25 December;
//! companion/mac/taste/os-store, 349 and 350). An opening nobody's hand is on sets off as softly as it arrives and takes a third longer
//! (`OPENS_PLACE`, `OPENS_SIZE`). Nothing passes its place. A spring alone never
//! arrives: the last thousandths of a way are taken on a curve that ends exactly there (`land`), so
//! a movement ends as the page itself, or as the sign itself, and nothing steps when the
//! application's own frames, or Home's, take over.
//!
//! **Between pixels.** The window stands where its numbers say, not on whole pixels: its edges
//! cover a part of a pixel, and its page is read from there. (Rounded to whole pixels, a page of
//! 1600 rows whose width went from 718 to 719 moved its foot by two rows at once, and back when the
//! top was rounded the other way: the last ten frames of every opening went back and forth by up to
//! two pixels. The owner, 25 December: "at the last few frames it weirdly jumps".)
//!
//! **What stands in it** follows from its shape alone (`turned`): the sign, then nothing but the
//! page's ground, then the page, one at a time and never two over each other; the same way back.
//! An application that draws its first frame late finds the window waiting as its ground, and its
//! page comes in by itself (`PAGE_COMES`).
//!
//! **Behind it** all stands still, and only gets out of focus and darker: by as much as the window is on its way (`out`), whether a hand has it
//! or its springs. (On a spring of its own it stayed dark for as long as a hand held the window, and all of the light came back at once, in the
//! last sixth of a second.)
//!
//! **Up.** What came out of the phone's top edge (places.rs) is no window: its page goes up into the edge as a curtain, and comes down out
//! of it (curtain.rs). Its numbers are the column a finger has it by and how far down its tip is, on the same springs, caught and
//! thrown and turned round by the same hands.
//!
//! **Caught.** Everything here can be caught and turned round at any moment and goes on from where
//! it is drawn, at the speed it has: an opening swiped up, a closing whose sign is touched again.
//!
//! The finger's part is iPhone's, read out of the iOS 27 simulator's SpringBoard and UIKit: when a
//! contact in the edge strip becomes the gesture, how the window follows the finger while it is
//! held (a scaled screen whose foot stays under it) and how the release is decided (in the finger's
//! own space, the same for every app and the agent).
#[allow(dead_code)]
#[path = "../../system/compositor/motion_math.rs"]
mod math;
#[allow(dead_code)]
#[path = "../../apps/lib/violet/src/faceplate/tokens.rs"]
mod tokens;
#[allow(dead_code)]
#[path = "curtain.rs"]
pub mod curtain;
use curtain::{Curtain, Glide, COVERS, GOES_BACK, SIDE, WHOLE};
use tokens::gesture;

pub const W: i32 = 720;
pub const H: i32 = 1600;
const SCALE: f32 = tokens::device::HANDSET.scale;

// ---- the movement

/// How the middle of the window answers, and its size (1/s; the spring's 2π / response).
const PLACE: f32 = core::f32::consts::TAU / 0.18;
const SIZE: f32 = core::f32::consts::TAU / 0.30;
/// Out of its sign by itself it goes on springs of three poles (1/s): its place, its speed and its push all begin at nothing, so the first frames
/// are small steps, the middle of the way is even, and it comes to rest as slowly as it left. Half of the size's way is done after 0.14 s, all but
/// 2 % after 0.38. (26 December, the owner, of springs with two poles, whose push is all there in the first frame, on a glass of 60 frames a
/// second: "still slightly too fast and not great easing, like not really smooth".) So much of the speed they get to is there at once: the
/// window answers with the first frame.
const OPENS_PLACE: f32 = 29.0;
const OPENS_SIZE: f32 = 19.5;
const SETS_OFF: f32 = 0.05;
/// A hand's throw faster than such a spring could take without passing its place goes on one that
/// can, no stiffer than this.
const STIFFEST: f32 = core::f32::consts::TAU / 0.09;
/// The last part of a way, as a share of it, that is taken on the curve that ends (`land`): the
/// size is there after 0.34 s, the place after 0.20.
const LAND: f32 = 0.008;
/// How a curtain goes by itself, into the edge or back down over the glass: on the liquid's one law of motion (belly.rs `Glide`), so quick (1/s).
/// Its speed and its push go on from what they were: it sets out as softly as it arrives. (On a spring all of the push is there in the first
/// picture. 26 December, the owner: "rigid".) It aims past where it is going by so much (device px), and is there when nothing of it is seen
/// any more, or nothing else: it goes in at a pace, and no line of it creeps along the edge at the end.
const RISES: f32 = 16.0;
const PAST: f32 = 88.0;
/// And what it leaned to the finger goes (the spring's 2 pi / response).
const LEANS: f32 = core::f32::consts::TAU / 0.44;
/// Its tip is out of the glass at first, and catches up with the finger over so much of that one's way (device px).
const CATCHES: f32 = 520.0;
/// A finger takes one that is still on its way up while there is more of it than this (device px): what is less is the edge's.
const TAKEN: f32 = 120.0;
/// The first and the last of the window's way what is behind it does not take, and from there on it begins slowly (`veiled`): an opening's
/// first frame is its window alone, and is there that much sooner after the finger; and coming home it is sharp a little before the window has
/// landed: from then on only the window is drawn.
const VEIL_FROM: f32 = 0.05;
/// What stood in the window as it was turned round goes over into what stands there on the new way
/// (1/s).
const TURN: f32 = core::f32::consts::TAU / 0.15;
/// The corner of the glass (device px; studio.rs `GLASS`): the window's at full size.
const GLASS: f32 = 39.0 * SCALE;
/// On its way onto another application's page a window has its own page until it is so far there.
const ONTO: f32 = 0.72;
/// On its way the window is rounder than at either end: by this much (device px) for all of the
/// size's way still to go, but never more than this part of half its shorter side, all but a
/// capsule (measured: 950 pt times what is left to go, on a glass 402 pt wide).
const SWELL: f32 = 2.36 * W as f32;
const CAPSULE: f32 = 0.97;
/// What stands in the window (`turned`: 0 the page's shape, 1 the sign's): the page is whole up to
/// the first, there is nothing but its ground at the second, the sign is whole from the third.
/// Opening, the sign is gone after 40 ms and the page whole after 65; closing, the page stays until
/// the window is half as high (90 ms) and the sign is whole after 160.
const OPENS: [f32; 3] = [0.24, 0.46, 0.76];
const CLOSES: [f32; 3] = [0.20, 0.36, 0.55];
/// How long a page takes to come in whose first frame was late (ns).
const PAGE_COMES: u64 = 160_000_000;
/// A sign pressed on Home stands this much within its place on every side of its shorter length, at most (device px).
const PRESSED: i32 = 5;
/// Going home by itself the window's place is there before it is small, which would take it out
/// over the edge of the glass on the side its sign stands on: there it gives way, never further
/// out than this (device px).
const OVER: f32 = 12.0;
/// The gap round every sign on Home (device px): the window takes it along while it is its sign,
/// so that it is seen among signs of the same tone.
pub const GAP: f32 = 4.0 * SCALE;
/// How light the line round a dark window is (white; one device px wide).
const LINE: f32 = 0.09;
/// The page is read from a copy of it half its size where that is not seen: in a window smaller
/// than this (its lines would crawl, read from the whole one), and in one whose width changes this
/// fast by itself (device px a second; twelve a frame).
const SMALL: f32 = 0.6;
const QUICK: f32 = 700.0;

// ---- the finger

/// The pace of the touch controller's reports (ns, about 250 a second): a batch of them taken
/// together is spread back from the moment it was taken at this pace (`report_time`).
const REPORT_GAP: u64 = 4_000_000;
/// Where a swipe Home may begin: the bottom 56 logical px. The design's strip is 20
/// (gesture::EDGE_WIDTH), made for a mouse; on the glass the owner found 20 and then 34
/// hard to aim at ("very finicky to hit that sweet spot ... there should be more allowance").
/// A tap there that does not become the gesture is the application's all the same
/// (moving.rs `home_contact` hands it back), and so is a drag sideways or down.
pub const EDGE: i32 = (56.0 * tokens::device::HANDSET.scale) as i32;
/// Device px a millimetre on the Moto G Play 2024's glass (6.5 in, 720 x 1600: 269.9 an inch).
/// SpringBoard measures the home gesture's distances and speeds in millimetres
/// (`_SBMainScreenPointsPerMillimeter`), so iPhone's numbers come over as they are.
const PX_MM: f32 = 10.63;

// ---- recognition (UIKit _UIScreenEdgePanRecognizer, SpringBoard SBHomeGestureSettings)

/// Above the strip, a margin (28 logical px) where a contact may still become the gesture: a
/// flick whose first report came late. Its first move carried back (2·p0 − p1, UIKit's initial
/// back projection, `_incorporateIncrementalSample`) must land in the strip; anything else
/// there is the app's at its first move.
pub const MARGIN: i32 = 56;
/// How long a contact in the margin waits for that first move before it is the app's (ns): a
/// press there reaches the app this much later, nothing more.
const MARGIN_WAIT: u64 = 12_000_000;
/// Moved this far, and upward (rising at least half as much as it goes across: within 63.4°
/// of straight up, the owner's slant), the contact is the gesture at once: os/shell.js's 4
/// logical px, close to iPhone's 5 pt `hysteresis` on a phone without a home button.
const SLOP: i32 = (4.0 * tokens::device::HANDSET.scale) as i32;
/// That is for the lowest part of the strip (20 logical px, the design's own): nobody presses anything there. Over it there are keys, the model's in the
/// agent's field or a keyboard's last row, and a thumb that presses one rolls a little up: the higher it came down, the further it has to rise, to
/// 3 mm at the strip's upper end. (26 December, the owner: "there is a bug, whenever I click model select it exits the agent": a tap that
/// rolled 9 px was a swipe that was let go too soon, and one that rolled 42 px quickly went Home.)
const LOWEST: i32 = (20.0 * tokens::device::HANDSET.scale) as i32;
const RISES_MORE: i32 = 24;
fn slop(y: i32) -> i32 {
    SLOP + (H - LOWEST - y).clamp(0, EDGE - LOWEST) * RISES_MORE / (EDGE - LOWEST)
}
/// A swipe let go again so soon and so near where it began was a key that was pressed: the application gets its tap (ns, device px).
const TAPPED: u64 = 350_000_000;
const TAPPED_RISE: f32 = 40.0;
/// Moved this far it is decided whatever its way (`hysteresis` 10 pt): upward within the edge
/// angle window it is the gesture, otherwise the app's. Between SLOP and this a contact that is
/// not yet clearly upward waits and is looked at again on every report (a thumb flattening as
/// it lands moves the point a little sideways or down before it rises).
const HYSTERESIS: i32 = (10.0 * tokens::device::HANDSET.scale) as i32;
/// SpringBoard's `edgeAngleWindow`, 2.70526 rad: within 77.5° of straight up (tan 4.51).
const WIDE: f32 = 4.51;
/// A contact resting undecided this long is a press, the app's (ns). UIKit gives an edge swipe
/// 0.25 s (`maximumSwipeDuration`); a swipe has passed the slop by its second or third report,
/// and a key in the strip should not wait a quarter of a second for its press.
const PENDING_MAX: u64 = 120_000_000;
/// A report this far from the last, faster than JUMP_SPEED, is another finger (a palm, the other
/// hand): the gesture's finger let go where it was last seen (UIKit fails an edge pan on a jump
/// of more than 100 pt, 16.6 mm).
const JUMP: i32 = 176;
const JUMP_SPEED: f32 = 20_000.0;
/// The finger's speed: a least-squares line through its reports over the last 1/24 s
/// (SpringBoard `averageTouchVelocityOverTimeDuration`), at least 8 ms of them.
const WINDOW: u64 = 41_666_667;
const MIN_SPAN: u64 = 8_000_000;
/// A lift reported this long after the last move means the finger stood still before it
/// lifted (the controller reports changes only): it counts, a point where the finger stopped.
/// One sooner is the controller's next report: the finger was moving as it lifted.
const STILL: u64 = REPORT_GAP * 3 / 2;
/// How long the samples are kept (ns).
const KEEP: u64 = (gesture::VELOCITY_WINDOW * 1_000_000.0) as u64;

// ---- the release (SBHomeGestureFinalDestinationSwitcherModifier, in the finger's own space)

/// Up faster than this it goes home (`velocityYThresholdForUnconditionalHome` 204 mm/s).
const V_HOME: f32 = 204.0 * PX_MM;
/// Risen this far it goes home whatever it does at the end (`unconditionalDistanceThresholdForHome`:
/// 0.6 of the screen less 50 pt).
const D_HOME: f32 = 0.6 * H as f32 - 50.0 * tokens::device::HANDSET.scale;
/// Coming back down faster than this (`pauseVelocityThresholdForAppSwitcher` 51 mm/s), mostly
/// down (`velocitySlopeThresholdForCurrentLayout` 1), and fallen back FELL from its highest: it
/// goes back. (A thumb rolling a few px down as it lifts has not turned back.)
const V_BACK: f32 = 51.0 * PX_MM;
const FELL: f32 = 24.0;
/// A flick up: faster than this, within 63.4° of straight up, risen 4 mm.
const FLICK: f32 = 280.0;
const FLICK_RISE: f32 = 4.0 * PX_MM;
/// Risen this far, with what the throw would carry it (a paging deceleration, 0.99 a ms:
/// v · 0.099 s), it goes home (64 logical px, the owner's 3 December rule).
const FAR: f32 = 64.0 * tokens::device::HANDSET.scale;
const CARRY: f32 = 0.099;

// ---- the window held (SBHomeGestureSwitcherModifier, from an app)

/// The finger's travel for the whole of the scale (`_distanceYToMaxTranslation`: H/2 −
/// round(−0.2·H) = 0.7·H): the window's scale is 1 − rise / TRAVEL.
pub const TRAVEL: f32 = 0.7 * H as f32;
/// `homeGestureCenterZoomDownCenterYOffsetFactor`: the window's middle rises 0.2·H over TRAVEL,
/// so its foot stays exactly under the finger while it is no smaller than LEAST_SCALE.
const CENTRE_Y: f32 = -0.2;
/// `homeGestureMinimumCardScale` 0.4, rubber-banded below it over a range of 0.4; above the
/// glass (pushed down) over 0.05.
const LEAST_SCALE: f32 = 0.4;
const LEAST_BAND: f32 = 0.4;
const MOST_BAND: f32 = 0.05;
/// Sideways the window follows the finger one to one when it goes slowly, and only 0.3 of it at
/// 6000 pt/s up (`_updateFrameOffsetForXRubberbandingForTranslation:`).
const X_FAST: f32 = 12_000.0;
const X_LOSS: f32 = 0.7;
/// The window is drawn where the finger is at the refresh it is shown on: the finger's line
/// carried on from its last report, at most this far ahead (ns).
const AHEAD: u64 = 8_000_000;
/// No report this long after the last (the controller reports only changes; a moving finger
/// reports every 4 ms): the finger has stood still since. The line is carried on less and less
/// from then, none after SETTLE more, so the window comes back under a finger that stopped
/// rather than staying where the line would have taken it.
const STOPPED: u64 = AHEAD + 2 * REPORT_GAP;
const SETTLE: u64 = 2 * AHEAD;
/// A refresh of the panel (ns, 60 a second), at most: frames go on this long past the settling.
const A_REFRESH: u64 = 17_000_000;
/// A window caught moving (an opening, a swipe going back) is taken to the finger on a
/// critically damped spring of this response (s, iPhone's tracking response 0.145), from the
/// speed it had: no jump, no stop.
const CATCH: f32 = 0.145;

/// How many times slower than the glass's own time the openings and closings run: 1 on every
/// phone; 12 in an image built with VIOLET_MOTION_SLOW=1 (image/packages/build.py), only to look
/// at their frames one by one over the cable, whose screenshot reads a row at a time.
const SLOW: f32 = if cfg!(motion_slow) { 12.0 } else { 1.0 };

/// The way from nothing to all of it, soft at both ends.
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A share as the painter counts it, of 256.
fn of256(t: f32) -> u32 {
    (t.clamp(0.0, 1.0) * 256.0 + 0.5) as u32
}

// ---- one number on its spring

/// How far from its place a number is drawn whose spring still has `d` to go: nothing within `e`,
/// 2 e less from 3 e on, a parabola between, so neither its place nor its speed steps.
fn land(d: f32, e: f32) -> f32 {
    let far = d.abs();
    let drawn = if far <= e {
        0.0
    } else if far < 3.0 * e {
        (far - e) * (far - e) / (4.0 * e)
    } else {
        far - 2.0 * e
    };
    if d < 0.0 { -drawn } else { drawn }
}

/// How far what is behind the window is out of focus and dark where that is at `x` of its way (0 in its sign, 1 all of the glass): as evenly
/// as the window goes, and without a step at either end.
fn veiled(x: f32) -> f32 {
    (land(x.clamp(0.0, 1.0), VEIL_FROM) / (1.0 - 2.0 * VEIL_FROM)).min(1.0)
}

/// One of the window's numbers, on a critically damped spring to `to`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Part {
    to: f32,
    /// What its spring still has to go, and how fast that changes (a second).
    d: f32,
    v: f32,
    /// The spring (1/s), and where its curve to the end begins (`land`).
    w: f32,
    e: f32,
    /// What changes its speed, on a spring of three poles (`sets_off`).
    push: Option<f32>,
}

impl Part {
    const fn at(x: f32) -> Part {
        Part { to: x, d: 0.0, v: 0.0, w: SIZE, e: 0.0, push: None }
    }

    fn value(&self) -> f32 {
        self.to + land(self.d, self.e)
    }

    fn speed(&self) -> f32 {
        let far = self.d.abs();
        if far <= self.e {
            0.0
        } else if far < 3.0 * self.e {
            self.v * (far - self.e) / (2.0 * self.e)
        } else {
            self.v
        }
    }

    /// From where it is, going `v`, to `to`, without ever passing it: a speed the spring `w` would
    /// carry it past with takes the spring that just does not (its way then dies out evenly).
    fn aim(&mut self, to: f32, w: f32, v: f32, last: f32) {
        let d = self.value() - to;
        let way = d.abs();
        *self = Part { to, w, ..Part::at(to) };
        if way < 0.01 {
            return;
        }
        let toward = if d > 0.0 { -v } else { v };
        self.w = if toward > w * way { (toward / way).min(STIFFEST.max(w)) } else { w };
        let v = if toward > self.w * way { if d > 0.0 { -self.w * way } else { self.w * way } } else { v };
        // (going away from it, its way is as long as that takes it)
        let reach = way + (-toward).max(0.0) / (w * core::f32::consts::E);
        self.e = (last * reach).min(way);
        self.d = if d > 0.0 { way + 2.0 * self.e } else { -way - 2.0 * self.e };
        self.v = v;
    }

    /// From where it is to `to` by itself, on a spring of three poles: at the speed it has (None: all of it is at rest, and sets off).
    fn sets_off(&mut self, to: f32, w: f32, v: Option<f32>, last: f32) {
        let v = v.unwrap_or(SETS_OFF * w * (to - self.value()));
        self.aim(to, w, v, last);
        // (faster than this it would pass its place)
        if self.v.abs() <= 0.5 * self.w * self.d.abs() {
            self.push = Some(0.0);
        }
    }

    /// `t` seconds on. (Exact for any `t`: two steps are one twice as long, so it does not depend
    /// on how often a frame is drawn.)
    fn on(&mut self, t: f32) {
        if let Some(push) = self.push {
            let (w, b) = (self.w, self.v + self.w * self.d);
            let c = 0.5 * (push + 2.0 * w * self.v + w * w * self.d);
            let left = math::expf(-w * t);
            let (p, q) = (self.d + (b + c * t) * t, b + 2.0 * c * t);
            (self.d, self.v, self.push) = (left * p, left * (q - w * p), Some(left * (2.0 * c - 2.0 * w * q + w * w * p)));
            return;
        }
        let c = self.v + self.w * self.d;
        let left = math::expf(-self.w * t);
        (self.d, self.v) = ((self.d + c * t) * left, (self.v - self.w * c * t) * left);
    }

    /// It is in its place, and nothing takes it away from there.
    fn there(&self) -> bool {
        self.d.abs() <= self.e && self.d * self.v <= 0.0
    }
}

/// How far down a curtain's tip is for a finger at row `y` that has gone `way` up: at first so far that all of the page is there, and
/// after the first of its way right under it. (Where the finger came down makes no jump, and nothing of it stays behind.)
fn under(y: f32, way: f32) -> f32 {
    y + (WHOLE - y - way) * (1.0 - smooth(way / CATCHES))
}

// ---- the sign on Home

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tile {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Tile {
    pub fn read(words: &mut core::str::SplitWhitespace<'_>) -> Option<Self> {
        let mut next = || words.next()?.parse().ok();
        let tile = Self {
            x: next()?,
            y: next()?,
            w: next()?,
            h: next()?,
        };
        (tile.x >= 0
            && tile.x < W
            && tile.y > -H
            && tile.y < H
            && tile.w > 0
            && tile.w <= W - tile.x
            && tile.h > 0
            && tile.h <= H)
            .then_some(tile)
    }
    /// The tile Home shows now for the application the `is_owner` path names, from Home's
    /// list of its tiles (/tmp/.home-tiles, written by Home whenever something comes in front
    /// of it: "/apps/NAME x y w h" a line, device pixels, where each tile stands with Home
    /// scrolled as it is). None when Home shows no tile for it, or its tile is mostly off the
    /// glass (scrolled away): the app then goes to the middle (`fallback`), never off screen.
    pub fn from_home(list: &str, is_owner: impl Fn(&str) -> bool) -> Option<Self> {
        list.lines().find_map(|line| {
            let mut words = line.split_whitespace();
            let path = words.next()?;
            if !is_owner(path) {
                return None;
            }
            Self::read(&mut words).filter(|t| t.on_glass())
        })
    }

    /// Enough of it is on the glass to be seen as itself: a quarter. (Home's last row shows a little
    /// less than half of its signs: an application opened from there went home into the middle.)
    pub fn on_glass(self) -> bool {
        let seen = (self.y + self.h).min(H) - self.y.max(0);
        seen * 4 >= self.h
    }

    /// Where an application comes from, and goes, that has no sign on the glass: the middle of it.
    pub const fn fallback() -> Self {
        Self {
            x: W / 2 - 80,
            y: H / 2 - 80,
            w: 160,
            h: 160,
        }
    }

    /// `by` larger on every side.
    fn grown(self, by: i32) -> Self {
        Self { x: self.x - by, y: self.y - by, w: self.w + 2 * by, h: self.h + 2 * by }
    }

    /// The place of a sign that stands pressed in it as `self`. It is smaller by one part of its size (Home's press.rs `rest`), so one that is twice as wide as high stands in twice as far at its sides: what was left of it there was seen beside
    /// the empty place. (No longer row than that is a tile of Home's.)
    fn let_go(self) -> Self {
        let short = self.w.min(self.h).max(1);
        let by = |len: i32| if 4 * len <= 9 * short { ((PRESSED - 1) * len + short - 1) / short + 1 } else { PRESSED };
        let (x, y) = (by(self.w), by(self.h));
        Self { x: self.x - x, y: self.y - y, w: self.w + 2 * x, h: self.h + 2 * y }
    }

    /// The rows from its top that hold its name: a sign two rows high has its name over its
    /// picture; in one of a single row they stand side by side, and come and go together.
    pub fn name_rows(self) -> i32 {
        if self.h * 2 > self.w && self.h >= 240 { self.h * 2 / 5 } else { 0 }
    }
}

/// The corner of Home's tiles (device px), from its list's line "corner N" (an older Home's list
/// has none).
pub fn corner_of(list: &str) -> Option<i32> {
    list.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        (words.next()? == "corner").then(|| words.next()?.parse().ok()).flatten().filter(|c: &i32| (0..=200).contains(c))
    })
}

/// Home's ground (0xAARRGGBB), from the first line of its list of tiles: "ground 0xAARRGGBB".
/// The place of the tile the window goes into is filled with it while the window is away, so
/// the tile is not seen twice.
pub fn ground_of(list: &str) -> Option<u32> {
    let line = list.lines().next()?;
    let mut words = line.split_whitespace();
    if words.next()? != "ground" {
        return None;
    }
    let word = words.next()?;
    let hex = word.strip_prefix("0x").or_else(|| word.strip_prefix("0X"))?;
    u32::from_str_radix(hex, 16).ok()
}

// ---- the window

/// The window: its middle, its width and its height (device px); or how fast each changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Window {
    pub cx: f32,
    pub cy: f32,
    pub w: f32,
    pub h: f32,
}

impl Window {
    pub const FULL: Window = Window { cx: W as f32 / 2.0, cy: H as f32 / 2.0, w: W as f32, h: H as f32 };
    const ZERO: Window = Window { cx: 0.0, cy: 0.0, w: 0.0, h: 0.0 };

    /// The window exactly in `tile`.
    pub fn of(tile: Tile) -> Window {
        Window { cx: tile.x as f32 + tile.w as f32 / 2.0, cy: tile.y as f32 + tile.h as f32 / 2.0, w: tile.w as f32, h: tile.h as f32 }
    }

    fn plus(self, o: Window, k: f32) -> Window {
        Window { cx: self.cx + o.cx * k, cy: self.cy + o.cy * k, w: self.w + o.w * k, h: self.h + o.h * k }
    }

    fn less(self, o: Window) -> Window {
        self.plus(o, -1.0)
    }

    fn scaled(self, k: f32) -> Window {
        Window::ZERO.plus(self, k)
    }

    fn tiny(self) -> bool {
        self.cx.abs() < 0.25 && self.cy.abs() < 0.25 && self.w.abs() < 0.25 && self.h.abs() < 0.25
    }
}

/// How far a window `w` by `h` has turned from the glass's proportions (0) into `tile`'s (1).
fn turned(tile: Tile, w: f32, h: f32) -> f32 {
    let glass = W as f32 / H as f32;
    let sign = tile.w as f32 / tile.h.max(1) as f32;
    if (sign - glass).abs() < 0.05 {
        // (a sign as high as the glass is: by its size)
        return ((H as f32 - h) / (H - tile.h).max(1) as f32).clamp(0.0, 1.0);
    }
    ((w / h.max(1.0) - glass) / (sign - glass)).clamp(0.0, 1.0)
}

/// What stands in a window that has turned so far (`OPENS`, `CLOSES`): from -1, the page, over 0,
/// nothing but its ground, to 1, the sign.
fn stands(turned: f32, [page, ground, sign]: [f32; 3]) -> f32 {
    if turned < ground {
        ((turned - ground) / (ground - page)).max(-1.0)
    } else {
        ((turned - ground) / (sign - ground)).min(1.0)
    }
}

/// Whether a page's ground is dark.
fn dark(paper: u32) -> bool {
    (paper >> 16 & 255) * 3 + (paper >> 8 & 255) * 6 + (paper & 255) < 640
}

/// A span `size` long about `middle`, kept from leaving `from..to` by more than `OVER`: where its
/// middle is then.
fn kept(middle: f32, size: f32, from: f32, to: f32) -> f32 {
    let give = |out: f32| if out > 0.0 { out - out / (1.0 + out / OVER) } else { 0.0 };
    middle + give(from - (middle - size / 2.0)) - give(middle + size / 2.0 - to)
}

/// `x` as long as there is `room` for it, never more than that, with no edge between the two.
fn within(x: f32, room: f32) -> f32 {
    if room < 0.01 {
        return 0.0;
    }
    let q = x / room;
    x / math::sqrtf(math::sqrtf(1.0 + q * q * q * q))
}

/// The rubber band (BaseBoardUI `BSUIConstrainValueWithRubberBand`): `x` beyond the limit gives
/// way less and less, never more than `d`.
fn band(x: f32, d: f32) -> f32 {
    (1.0 - 1.0 / (0.55 * x / d + 1.0)) * d
}

/// `band` undone: how far beyond the limit gives `y`.
fn unband(y: f32, d: f32) -> f32 {
    let y = y.clamp(0.0, d * 0.999);
    d / 0.55 * (1.0 / (1.0 - y / d) - 1.0)
}

/// The window's scale at progress `p` (the finger's rise over TRAVEL): SpringBoard's
/// `_scaleForTranslation:` from an app.
pub fn scale_for(p: f32) -> f32 {
    let lin = (1.0 - p).max(0.0);
    if lin > 1.0 {
        1.0 + band(lin - 1.0, MOST_BAND)
    } else if lin >= LEAST_SCALE {
        lin
    } else {
        LEAST_SCALE - band(LEAST_SCALE - lin, LEAST_BAND)
    }
}

/// The progress whose scale is `s` (as near as the curve comes).
fn progress_for(s: f32) -> f32 {
    if s > 1.0 {
        -unband(s - 1.0, MOST_BAND)
    } else if s >= LEAST_SCALE {
        1.0 - s
    } else {
        1.0 - (LEAST_SCALE - unband(LEAST_SCALE - s, LEAST_BAND)).max(0.0)
    }
}

/// How much of the finger's sideways way the window follows, going up at `up` px a second.
fn follow(up: f32) -> f32 {
    1.0 - X_LOSS * up.clamp(0.0, X_FAST) / X_FAST
}

/// A critically damped spring of response `response`, left `d` from rest at `v`: where it is
/// `t` s later.
fn settle(d: f32, v: f32, response: f32, t: f32) -> f32 {
    let w = core::f32::consts::TAU / response;
    (d + (v + w * d) * t) * math::expf(-w * t)
}

#[derive(Clone, Copy)]
enum Drag {
    Pending,
    Across,
    /// The gesture: where its rise counts from (the slop taken off, so nothing jumps), and its
    /// highest point so far.
    Vertical { from_y: i32, peak: i32 },
}

#[derive(Clone, Copy)]
struct Contact {
    origin: (i32, i32),
    /// When it came down.
    since: u64,
    last: (i32, i32),
    last_t: u64,
    drag: Drag,
    /// It came down in the margin above the strip.
    margin: bool,
    /// It came down on a window on its way home, and holds it since (`Motion::take`).
    took: bool,
    /// How many moves it reported (for the log).
    moves: u32,
    samples: [(i32, i32, u64); 48],
    count: usize,
}

impl Contact {
    fn new(x: i32, y: i32, now: u64, margin: bool) -> Self {
        let mut contact = Self {
            origin: (x, y),
            since: now,
            last: (x, y),
            last_t: now,
            drag: Drag::Pending,
            margin,
            took: false,
            moves: 0,
            samples: [(0, 0, 0); 48],
            count: 0,
        };
        contact.add(x, y, now);
        contact
    }

    fn add(&mut self, x: i32, y: i32, now: u64) {
        // (never before the report before it: batches are stamped back from when they were
        // taken, `report_time`, and the line through them reads time forward)
        let now = if self.count > 0 { now.max(self.samples[self.count - 1].2) } else { now };
        if self.count == self.samples.len() {
            self.samples.copy_within(1.., 0);
            self.count -= 1;
        }
        self.samples[self.count] = (x, y, now);
        self.count += 1;
        let mut first = 0;
        while self.count - first > 2 && now.saturating_sub(self.samples[first].2) > KEEP {
            first += 1;
        }
        if first != 0 {
            self.samples.copy_within(first..self.count, 0);
            self.count -= first;
        }
    }

    /// The finger at its last report, time and place.
    fn moved(&mut self, x: i32, y: i32, now: u64) {
        let now = now.max(self.last_t);
        self.last = (x, y);
        self.last_t = now;
        self.moves += 1;
        self.add(x, y, now);
    }

    /// A report too far from the last, too soon: another finger.
    fn jumped(&self, x: i32, y: i32, now: u64) -> bool {
        let (dx, dy) = ((x - self.last.0) as f32, (y - self.last.1) as f32);
        let d = math::sqrtf(dx * dx + dy * dy);
        d > JUMP as f32 && d * 1e9 > JUMP_SPEED * now.saturating_sub(self.last_t) as f32
    }

    /// The finger's speed (device px a second, x and y, down positive): the least-squares line
    /// through its reports over the last 1/24 s, at least 8 ms of them. `lift`: it let go then,
    /// counted where it was last if it had stood still before (STILL).
    fn velocity(&self, lift: Option<u64>) -> (f32, f32) {
        let lift = lift.filter(|&t| t > self.last_t + STILL);
        let n = self.count + lift.is_some() as usize;
        let at = |k: usize| if k < self.count { self.samples[k] } else { (self.last.0, self.last.1, lift.unwrap_or(0)) };
        let newest = at(n - 1).2;
        let mut first = n - 1;
        while first > 0 {
            let (span, before) = (newest.saturating_sub(at(first).2), newest.saturating_sub(at(first - 1).2));
            if before <= WINDOW || span < MIN_SPAN {
                first -= 1;
            } else {
                break;
            }
        }
        if first + 1 >= n {
            return (0.0, 0.0);
        }
        let m = (n - first) as f32;
        let t = |k: usize| newest.saturating_sub(at(k).2) as f32 * -1e-6;
        let (mut st, mut sx, mut sy) = (0.0f32, 0.0f32, 0.0f32);
        for k in first..n {
            st += t(k);
            sx += at(k).0 as f32;
            sy += at(k).1 as f32;
        }
        let (tm, xm, ym) = (st / m, sx / m, sy / m);
        let (mut stt, mut stx, mut sty) = (0.0f32, 0.0f32, 0.0f32);
        for k in first..n {
            let dt = t(k) - tm;
            stt += dt * dt;
            stx += dt * (at(k).0 as f32 - xm);
            sty += dt * (at(k).1 as f32 - ym);
        }
        if stt < 1e-6 {
            return (0.0, 0.0);
        }
        (stx / stt * 1000.0, sty / stt * 1000.0)
    }
}

/// How a swipe let go was decided (and, for the log, what it was read from).
#[derive(Clone, Copy, Debug)]
pub struct Decision {
    pub home: bool,
    pub why: &'static str,
    /// How far the finger rose (device px) and its speed (device px a second, down positive).
    pub rise: f32,
    pub vx: f32,
    pub vy: f32,
    /// The moves it reported, and the time from the last of them to the lift (ms).
    pub moves: u32,
    pub quiet_ms: u32,
    /// It was a tap that rolled a little, on what stands over the lowest part of the strip: where it came down (`TAPPED`).
    pub tap: Option<(i32, i32)>,
}

/// Where a swipe let go at `now` goes: home, or back to its app. In the finger's own space (its
/// whole rise from where it came down), the same for every app wherever its tile is, and for the
/// agent (iPhone's order: home by speed or by distance first, then back if it is coming down,
/// then home if it flicked or went far).
fn decide(c: &Contact, peak: i32, now: u64) -> Decision {
    let (vx, vy) = c.velocity(Some(now));
    let rise = (c.origin.1 - c.last.1) as f32;
    let fell = (c.last.1 - peak) as f32;
    let (home, why) = if vy <= -V_HOME {
        (true, "fast")
    } else if rise >= D_HOME {
        (true, "far up")
    } else if vy >= V_BACK && vy >= vx.abs() && fell >= FELL {
        (false, "coming back down")
    } else if vy <= -FLICK && -vy >= 0.5 * vx.abs() && rise >= FLICK_RISE + (slop(c.origin.1) - SLOP) as f32 {
        (true, "flick")
    } else if rise - CARRY * vy >= FAR {
        (true, "far")
    } else {
        (false, "short")
    };
    let quiet_ms = (now.saturating_sub(c.last_t) / 1_000_000) as u32;
    let key = !home && !c.margin && c.origin.1 < H - LOWEST && (c.origin.1 - peak) as f32 <= TAPPED_RISE && now.saturating_sub(c.since) <= TAPPED;
    Decision { home, why, rise, vx, vy, moves: c.moves, quiet_ms, tap: key.then_some(c.origin) }
}

/// Where a window goes that a finger took on its way home (`Motion::take`) and lets go at `now`: a
/// finger that stayed where it came down wants its application, as one that taps its sign does; one
/// that moved it says where by its way, or by its speed if it threw it.
fn decide_taken(c: &Contact, now: u64) -> Decision {
    let (vx, vy) = c.velocity(Some(now));
    let (across, rise) = ((c.last.0 - c.origin.0).abs(), (c.origin.1 - c.last.1) as f32);
    let (home, why) = if across.max(rise.abs() as i32) <= 2 * SLOP {
        (false, "a tap on it")
    } else if vy.abs() >= FLICK {
        (vy < 0.0, "thrown")
    } else {
        (rise > 0.0, "taken along")
    };
    let quiet_ms = (now.saturating_sub(c.last_t) / 1_000_000) as u32;
    Decision { home, why, rise, vx, vy, moves: c.moves, quiet_ms, tap: None }
}

/// What the shell does with a report of a contact that came down in the edge strip (device.rs
/// `home_contact`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edge {
    /// The system keeps it: nothing for the app.
    Kept,
    /// It became the gesture on this report (the agent's screen: its lip begins here).
    Began,
    /// It is not the gesture: the app's, from its start. The app gets a DOWN at `origin`, then
    /// this report as a MOVE (a finger still down) or an UP (a tap).
    Hand { origin: (i32, i32) },
    /// Let go as the gesture: home, or back to the app.
    Let { home: bool },
    /// Another finger took over: the gesture let go where it was last seen (`home` as `Let`),
    /// and this report is a new contact.
    Jumped { home: bool },
}

/// The window held by the finger.
#[derive(Clone, Copy)]
struct Track {
    from_y: f32,
    /// The finger's column when it took the window: the window scales about it.
    x0: f32,
    /// The progress the window had when it was taken (0 for an app at rest): it goes on from
    /// that scale, its foot under the finger.
    p0: f32,
    /// How far the window has followed the finger sideways.
    off_x: f32,
    /// One taken in the middle of the glass hangs on the finger from where it was then, as large as
    /// it was: the window, and the finger's row.
    taken: Option<(Window, f32)>,
    /// A curtain: its tip goes with the finger (`under`).
    up: bool,
    /// The finger's last report and its speed then.
    last: (f32, f32),
    last_t: u64,
    v: (f32, f32),
    /// A window caught moving: how far it was from where the finger holds it, and how fast that
    /// changed, at `since`: it settles (`CATCH`).
    catch: Window,
    catch_v: Window,
    since: u64,
}

impl Track {
    /// The window held at `at` by the finger at (fx, fy).
    fn window(&self, fx: f32, fy: f32, at: u64) -> Window {
        let p = (self.p0 + (self.from_y - fy) / TRAVEL).clamp(-0.5, 1.5);
        let s = scale_for(p);
        let off = self.off_x + (fx - self.last.0) * follow(-self.v.1);
        let held = match self.taken {
            _ if self.up => {
                let tip = self.taken.map_or_else(|| under(fy, self.from_y - fy), |(at, y0)| at.cy + fy - y0);
                Window { cx: fx, cy: tip.clamp(0.0, WHOLE), ..Window::FULL }
            }
            Some((at, y0)) => Window { cx: at.cx + fx - self.x0, cy: at.cy + fy - y0, ..at },
            None => Window {
                cx: W as f32 / 2.0 + off + (1.0 - s) * (self.x0 - W as f32 / 2.0),
                cy: H as f32 / 2.0 + CENTRE_Y * H as f32 * p + TRAVEL * self.p0,
                w: W as f32 * s,
                h: H as f32 * s,
            },
        };
        let t = at.saturating_sub(self.since) as f32 * 1e-9;
        let k = |d: f32, v: f32| if d == 0.0 && v == 0.0 { 0.0 } else { settle(d, v, CATCH, t) };
        let (d, v) = (self.catch, self.catch_v);
        let mut shown = held.plus(Window { cx: k(d.cx, v.cx), cy: k(d.cy, v.cy), w: k(d.w, v.w), h: k(d.h, v.h) }, 1.0);
        (shown.w, shown.h) = (shown.w.max(0.05 * W as f32), shown.h.max(0.05 * H as f32));
        shown
    }

    /// How far past its last report the finger's line is carried at `at` (s): at most AHEAD, and
    /// once no report came for STOPPED (it stood still), less and less, none after SETTLE more.
    fn ahead(&self, at: u64) -> f32 {
        let since = at.saturating_sub(self.last_t);
        let fade = if since <= STOPPED { 1.0 } else { (1.0 - (since - STOPPED) as f32 / SETTLE as f32).max(0.0) };
        since.min(AHEAD) as f32 * 1e-9 * fade
    }

    /// The window drawn at the refresh `at`: the finger's line carried on from its last report.
    fn shown(&self, at: u64) -> Window {
        let ahead = self.ahead(at);
        self.window(self.last.0 + self.v.0 * ahead, self.last.1 + self.v.1 * ahead, at)
    }

    /// The finger's line is still being let go of after its last report (frames go on until the
    /// window is under the finger that stopped).
    fn settling(&self, now: u64) -> bool {
        (self.v.0 != 0.0 || self.v.1 != 0.0) && now.saturating_sub(self.last_t) < STOPPED + SETTLE + A_REFRESH
    }

    /// Its speed at `at` (each part a second) with the finger going at `v`.
    fn speed(&self, at: u64, v: (f32, f32)) -> Window {
        let ahead = self.ahead(at);
        let (fx, fy) = (self.last.0 + self.v.0 * ahead, self.last.1 + self.v.1 * ahead);
        let h = 0.002;
        let a = self.window(fx, fy, at);
        let b = self.window(fx + v.0 * h, fy + v.1 * h, at + 2_000_000);
        b.less(a).scaled(1.0 / h)
    }

    /// Still settling a window caught moving.
    fn catching(&self, at: u64) -> bool {
        if self.catch.tiny() && self.catch_v.tiny() {
            return false;
        }
        let t = at.saturating_sub(self.since) as f32 * 1e-9;
        let w = core::f32::consts::TAU / CATCH;
        // (the settling is under a quarter pixel by then)
        t * w < 12.0
    }
}

/// What a frame of the movement shows (stage.rs makes it into windows to draw).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// The window's edges (device px, between pixels), and how round its corners look
    /// (motion_draw.rs `Cut`).
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub corner: f32,
    /// How much of the way its corners are from the sign's circle to the phone's own curve.
    pub soft: f32,
    /// How much of the window is its page and how much the sign (of 256; never both). The rest is
    /// the page's ground. (Of one that goes onto another application's page both: its page lies so far over the picture of its place.)
    pub page: u32,
    pub sign: u32,
    /// And of the sign, its name: it goes first and comes last.
    pub name: u32,
    /// The page may be read from its half-size copy.
    pub half: bool,
    /// How much of the window is there at all, over what is under it (of 256; less than all of it
    /// only for one with no sign to come out of), and of the gap round it (`GAP`).
    pub there: u32,
    pub gap: u32,
    /// And, where the page's ground is dark, of the thin line round it (it would be lost on a dark
    /// Home): none of it in the sign nor at rest.
    pub line: u32,
    /// How far what is behind the window has gone out of focus and dark: 0 to 1.
    pub veil: f32,
    /// Its place on Home, or on the page it came out of: empty while the window is away from it.
    pub hole: Option<Tile>,
    /// How wide what stands round it goes along with it now (a phone's body, `Motion::body`).
    pub body: f32,
    /// It is a curtain: this, over all of the glass above its foot (`y1`).
    pub curtain: Option<Curtain>,
}

impl Look {
    pub const NONE: Look = Look { x0: 0.0, y0: 0.0, x1: 0.0, y1: 0.0, corner: 0.0, soft: 0.0, page: 0, sign: 0, name: 0, half: false, there: 0, gap: 0, line: 0, veil: 0.0, hole: None, body: 0.0, curtain: None };
    pub fn w(&self) -> f32 {
        self.x1 - self.x0
    }
    pub fn h(&self) -> f32 {
        self.y1 - self.y0
    }
}

#[derive(Clone, Copy)]
pub struct Motion {
    pub owner: u32,
    /// The sign it comes out of and goes into, and that sign's whole place on Home (one pressed as
    /// it was opened stands a little within it).
    pub tile: Tile,
    place: Tile,
    /// It goes into its sign; else to the glass.
    pub home: bool,
    /// It is a curtain: it goes up into the phone's top edge and comes out of there. (`cx` is the column a finger has it by, `cy` how far
    /// down its tip is; `w` and `h` rest. `upward` and `falling` put them there with it.)
    up: bool,
    /// How it goes while nothing holds it (points), and how fast it is (belly.rs `more`).
    glide: Option<Glide>,
    more: f32,
    /// Caught on its way by a hand: how far it still is from where that has it, and how it gets there (points).
    comes: Option<(Glide, f32)>,
    pub dirty: bool,
    cx: Part,
    cy: Part,
    w: Part,
    h: Part,
    /// What is behind it goes out of focus and dark with the window's own way (`out`), in a hand and by itself. This is how much further it is
    /// than that: nothing, but where another movement left it so (`behind_as`).
    veil: Part,
    /// How much of the roundness of its way it takes (`SWELL`): all of it by itself, none in or
    /// from a hand, where it stays a screen.
    round: Part,
    /// What stood in it as it was last turned round, less what would stand there on the new way.
    turn: Part,
    /// No hand has moved it: it keeps to the glass (`kept`).
    alone: bool,
    hold: Option<Track>,
    next_draw: Option<u64>,
    /// One of the panel's refreshes (ns), taken at the movement's first frame: every frame of
    /// it is read on this grid (`frame_at`).
    phase: Option<u64>,
    /// Display still held the buffer: the same frame is tried again then.
    retry: Option<u64>,
    contact: Option<Contact>,
    stepped: u64,
    /// A finger let the app go (a swipe), rather than a tap opening it.
    released: bool,
    /// The tile is the one Home shows for the app (its own list, or the tile it was opened from).
    pub at_home: bool,
    /// The app has a frame to show; since when its page comes in by itself, the first having
    /// been late.
    ready: bool,
    page_from: Option<u64>,
    /// The app drawn round the movement (its pid): the one that opened this one, so it does not
    /// vanish while the new one grows over it. None: Home.
    pub under: Option<u32>,
    /// Its place is one on that app's page (`put_on`): it goes back in there, and that page stays round it both ways.
    pub onto: bool,
    /// What stands round it in that place and goes along with it: how wide it is there, and its colour.
    body: (i32, u32),
    /// Home's ground, or that page's beside its place (0xAARRGGBB): its place is filled with it while the window is away.
    pub ground: Option<u32>,
    /// The corner of Home's tiles (device px), from its list (`corner_of`).
    pub corner: Option<i32>,
    /// The page's own ground: what the window is until the page comes.
    pub paper: u32,
    /// As it was last read.
    look: Look,
    /// How the last release was decided (for the log).
    pub decided: Option<Decision>,
}

impl Motion {
    fn new(owner: u32, tile: Tile, window: Window, now: u64) -> Self {
        Self {
            owner,
            tile,
            place: tile,
            home: false,
            up: false,
            glide: None,
            more: 0.0,
            comes: None,
            dirty: false,
            cx: Part::at(window.cx),
            cy: Part::at(window.cy),
            w: Part::at(window.w),
            h: Part::at(window.h),
            veil: Part::at(0.0),
            round: Part::at(1.0),
            turn: Part::at(0.0),
            alone: true,
            hold: None,
            next_draw: None,
            phase: None,
            retry: None,
            contact: None,
            stepped: now,
            released: false,
            at_home: false,
            ready: false,
            page_from: None,
            under: None,
            onto: false,
            body: (0, 0),
            ground: None,
            corner: None,
            paper: 0xffff_ffff,
            look: Look::NONE,
            decided: None,
        }
    }

    /// A tap on its sign: out of it, from rest.
    pub fn opening(owner: u32, tile: Tile, now: u64) -> Self {
        let mut m = Self::new(owner, tile, Window::of(tile), now);
        m.place = tile.let_go();
        m.go(false, Window::ZERO);
        m.dirty = true;
        m
    }

    /// Out of the phone's top edge, from rest.
    pub fn falling(owner: u32, now: u64) -> Self {
        let mut m = Self { up: true, ..Self::new(owner, Tile::fallback(), Window { cy: 0.0, ..Window::FULL }, now) };
        m.go(false, Window::ZERO);
        m
    }

    /// The app at rest on the glass, whole.
    pub fn opened(owner: u32, tile: Tile, now: u64) -> Self {
        Self { ready: true, ..Self::new(owner, tile, Window::FULL, now) }
    }

    /// The app at rest on the glass that came out of the phone's top edge (places.rs): it goes back up there.
    pub fn upward(owner: u32, now: u64) -> Self {
        Self { up: true, cy: Part::at(WHOLE), ..Self::opened(owner, Tile::fallback(), now) }
    }

    /// Its place is on the page of the application `of` (places.rs `Place::Page`). The window has the picture of what stands there, as large as it
    /// is itself, and the page of its own application comes in over that as it begins to grow, or as soon as there is one, and goes out into it
    /// again as it comes to rest. What stands round it there, `edge` wide, a phone's body of the colour `body`, goes along with it, so it is out of
    /// the glass as the window fills that. As long as the window is away there is only the `ground` of that page. (26 December: there were two phones,
    /// the one on the page and the one that came back to it.)
    pub fn put_on(&mut self, of: u32, corner: i32, edge: i32, ground: Option<u32>, body: u32) {
        (self.under, self.onto, self.at_home, self.ground) = (Some(of), true, false, ground);
        (self.corner, self.body) = (Some(corner), (edge, body));
        // (and the pixel its outline takes a part of)
        self.place = self.tile.grown(edge + 1);
    }
    /// The colour of what goes round it.
    pub fn body_tone(&self) -> u32 {
        self.body.1
    }

    /// It is a curtain, on its way up into the top edge or out of it.
    pub fn is_curtain(&self) -> bool {
        self.up
    }

    /// The app in front sent home without a finger (the band held for a second, `home`): into its
    /// sign, from rest.
    pub fn closing(owner: u32, tile: Tile, now: u64) -> Self {
        let mut m = Self::opened(owner, tile, now);
        m.go(true, Window::ZERO);
        m
    }

    /// Set out for the sign or for the glass from where it is drawn, going `v`.
    fn go(&mut self, home: bool, v: Window) {
        if self.up {
            // (what it leaned to the finger goes with it)
            self.cx.aim(W as f32 / 2.0, LEANS, v.cx, LAND);
            // (what pushed it on its way before goes on into this one; a hand that let go of it pushes no more)
            let push = self.glide.map_or(0.0, |g| g.push);
            let to = if home { -PAST } else { WHOLE + PAST };
            let mut g = Glide::new(self.cy.value() / 2.0, to / 2.0, v.cy / 2.0, push, RISES);
            if self.glide.is_some() {
                // (turned round in flight, with no hand on it: it keeps all of its speed, and brakes from there)
                g.speed = v.cy / 2.0;
            }
            self.glide = Some(g);
            self.set_out(home);
            return;
        }
        let to = if home { Window::of(self.tile) } else { Window::FULL };
        if home || self.released || self.contact.is_some() {
            self.cx.aim(to.cx, PLACE, v.cx, LAND);
            self.cy.aim(to.cy, PLACE, v.cy, LAND);
            self.w.aim(to.w, SIZE, v.w, LAND);
            self.h.aim(to.h, SIZE, v.h, LAND);
        } else {
            let v = |of: fn(&Window) -> f32| (v != Window::ZERO).then(|| of(&v));
            self.cx.sets_off(to.cx, OPENS_PLACE, v(|v| v.cx), LAND);
            self.cy.sets_off(to.cy, OPENS_PLACE, v(|v| v.cy), LAND);
            self.w.sets_off(to.w, OPENS_SIZE, v(|v| v.w), LAND);
            self.h.sets_off(to.h, OPENS_SIZE, v(|v| v.h), LAND);
        }
        let was = self.stands();
        self.home = home;
        self.turn = Part::at(was - stands(self.turned(), self.ways()));
        self.turn.aim(0.0, TURN, 0.0, LAND);
        self.set_out(home);
    }

    fn set_out(&mut self, home: bool) {
        self.home = home;
        self.hold = None;
        self.dirty = true;
    }

    /// Turn the movement round from where it is, at the speed it has now: an app still closing
    /// that is opened again, one still opening that is sent home. `released`: a hand let it go.
    pub fn retarget(&mut self, home: bool, released: bool, now: u64) {
        self.on(now);
        let v = self.speed();
        self.contact = None;
        self.released = released;
        let speed = self.round.speed();
        self.round.aim(if released { 0.0 } else { 1.0 }, SIZE, speed, LAND);
        self.go(home, v);
    }

    /// Its sign stands at `tile` on Home (None: Home shows none for it). On its way there it turns
    /// to it from where it is.
    pub fn sign_at(&mut self, tile: Option<Tile>) {
        let to = tile.unwrap_or(Tile::fallback());
        if self.up || (self.tile, self.at_home) == (to, tile.is_some()) {
            return;
        }
        let behind = self.behind();
        (self.tile, self.place, self.at_home) = (to, to, tile.is_some());
        self.behind_from(behind);
        if self.home && self.hold.is_none() {
            let v = self.speed();
            self.go(true, v);
        }
    }

    /// What is behind it goes on from how `other` leaves it: one opened while another closes.
    pub fn behind_as(&mut self, other: &Motion) {
        self.behind_from(other.behind());
    }

    /// How much of its way the window is out of its sign, or a curtain out of the edge (0 to 1), and how fast that changes (a second).
    fn out(&self) -> (f32, f32) {
        let (at, speed, from, to) = if self.up { (self.cy.value(), self.speed().cy, 0.0, WHOLE) } else { (self.h.value(), self.speed().h, self.tile.h as f32, H as f32) };
        let way = (to - from).max(1.0);
        let out = (at - from) / way;
        (out.clamp(0.0, 1.0), if (0.0..1.0).contains(&out) { speed / way } else { 0.0 })
    }

    /// How far what is behind it is out of focus and dark (`veiled` says how that is seen), and how fast that changes.
    fn behind(&self) -> (f32, f32) {
        let (out, speed) = self.out();
        (out + self.veil.value(), speed + self.veil.speed())
    }

    /// It is as far as `was` says, and from there on goes with the window.
    fn behind_from(&mut self, was: (f32, f32)) {
        let (out, speed) = self.out();
        self.veil = Part::at(was.0 - out);
        self.veil.aim(0.0, SIZE, was.1 - speed, LAND);
    }

    /// The window, and how fast each of its numbers changes (a second).
    fn window(&self) -> Window {
        let mut at = Window { cx: self.cx.value(), cy: self.cy.value(), w: self.w.value(), h: self.h.value() };
        if self.alone && !self.up {
            // (a sign scrolled part way off the glass takes it there)
            let t = self.tile;
            at.cx = kept(at.cx, at.w, 0.0, W as f32);
            at.cy = kept(at.cy, at.h, t.y.min(0) as f32, (t.y + t.h).max(H) as f32);
        }
        at
    }

    fn speed(&self) -> Window {
        match self.hold {
            Some(t) => {
                let mut v = t.speed(self.stepped, t.v);
                v.cy += self.comes.map_or(0.0, |(g, _)| g.speed * 2.0);
                v
            }
            None => Window { cx: self.cx.speed(), cy: self.glide.map_or(self.cy.speed(), |g| g.speed * 2.0), w: self.w.speed(), h: self.h.speed() },
        }
    }

    /// The window stands there, going nowhere.
    fn put(&mut self, at: Window) {
        (self.cx, self.cy, self.w, self.h) = (Part::at(at.cx), Part::at(at.cy), Part::at(at.w), Part::at(at.h));
    }

    fn turned(&self) -> f32 {
        turned(self.tile, self.w.value(), self.h.value())
    }

    fn ways(&self) -> [f32; 3] {
        if self.home { CLOSES } else { OPENS }
    }

    /// What stands in it now (`stands`).
    fn stands(&self) -> f32 {
        (stands(self.turned(), self.ways()) + self.turn.value()).clamp(-1.0, 1.0)
    }

    /// Whether the app has a frame to show. Until its first the window is the page's ground; one
    /// that comes after its page should have begun brings it in by itself, never at once.
    pub fn surface(&mut self, ready: bool) {
        // (over the picture of its place it comes in so however early it is, but for one that was there from the beginning)
        if ready && !self.ready && (self.stands() < 0.0 || self.onto && self.next_draw.is_some()) {
            self.page_from = Some(self.stepped);
            self.dirty = true;
        }
        self.ready = ready;
    }

    /// When a contact resting undecided in the strip becomes a press (ns).
    fn press_at(&self) -> Option<u64> {
        let c = self.contact?;
        matches!(c.drag, Drag::Pending).then(|| c.since + if c.margin { MARGIN_WAIT } else { PENDING_MAX })
    }

    /// The runtime must wake for the next display frame independently of its service poll, and
    /// when a contact resting in the strip becomes a press.
    pub fn draw_deadline(&self, now: u64) -> Option<u64> {
        let held_still = self.hold.is_some_and(|t| !t.catching(now) && !t.settling(now) && self.comes.is_none() && self.veil.there() && self.round.there() && self.turn.there());
        let idle = self.shows_app() && self.retry.is_none();
        let frame = ((!held_still || self.dirty) && !idle).then_some(self.retry.or(self.next_draw).unwrap_or(now));
        match (frame, self.press_at()) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// The refresh a frame drawn at `now` is shown on, the time the movement is read at: the
    /// first of the panel's refreshes at least `least` (the least time to draw it and for
    /// Display's copy) after `now`. The grid is the panel's (`vsync`, one of its refreshes, when
    /// it is known), taken at the first frame and kept: however late the loop wakes within a
    /// frame, the positions stand an even period apart, as the panel shows them.
    pub fn frame_at(&mut self, now: u64, period: u64, least: u64, vsync: Option<u64>) -> u64 {
        let period = period.max(1);
        let ready = now + least;
        let phase = *self.phase.get_or_insert(vsync.unwrap_or(ready));
        if ready <= phase {
            phase - (phase - ready) / period * period
        } else {
            phase + (ready - phase).div_ceil(period) * period
        }
    }

    /// The frame for the refresh `at` is drawn: the next is drawn `budget` before the refresh
    /// after it.
    pub fn painted(&mut self, at: u64, period: u64, budget: u64) {
        self.next_draw = Some(at + period - budget.min(period));
        self.retry = None;
    }

    pub fn retry_at(&mut self, now: u64) {
        self.retry = Some(now + 1_000_000);
    }

    pub fn clear_retry(&mut self) {
        self.retry = None;
    }

    /// A finger came down in the strip (or the margin above it): undecided until it moves.
    pub fn grab(&mut self, x: i32, y: i32, now: u64) {
        if self.hold.is_some() {
            // a contact whose lift never came: the window goes back from where it is (and this
            // contact may catch it)
            self.retarget(false, true, now);
        }
        self.contact = Some(Contact::new(x, y, now, y < H - EDGE));
    }

    /// A finger comes down at (x, y) while Home is in front: on the window still on its way home, or
    /// on the sign it goes to, it takes the window from where it is, at once. (One that is as good as
    /// its sign already is Home's to press.)
    pub fn take(&mut self, x: i32, y: i32, now: u64) -> bool {
        self.on(now);
        let flies = if self.up { self.cy.value() > TAKEN } else { self.stands() < 1.0 || self.w.value() > 1.1 * self.tile.w as f32 };
        if !self.home || self.contact.is_some() || !flies {
            return false;
        }
        let (l, t, (x, y)) = (self.look(), self.tile, (x as f32, y as f32));
        let on_it = x >= l.x0 && x < l.x1 && y >= l.y0 && y < l.curtain.map_or(l.y1, |c| c.deep(x));
        let on_sign = self.at_home && x >= t.x as f32 && x < (t.x + t.w) as f32 && y >= t.y as f32 && y < (t.y + t.h) as f32;
        if !on_it && !on_sign {
            return false;
        }
        let mut c = Contact::new(x as i32, y as i32, now, false);
        (c.took, c.drag) = (true, Drag::Vertical { from_y: y as i32, peak: y as i32 });
        self.contact = Some(c);
        self.hold(&c, now);
        true
    }

    /// Everything of the window is in its place: of a curtain that goes up nothing is left on the glass, of one that comes down all of the page
    /// is there.
    fn there(&self) -> bool {
        let place = match (self.up, self.home) {
            (true, true) => self.cy.value() <= 0.0,
            (true, false) => self.curtain().whole(),
            _ => [self.cx, self.cy, self.w, self.h].iter().all(Part::there),
        };
        self.hold.is_none() && place && [self.veil, self.turn].iter().all(Part::there)
    }

    /// The app stands whole in its place: nothing of the movement is drawn (a finger waiting
    /// in the edge strip, before it is the gesture), so the app's own frames reach the screen.
    pub fn shows_app(&self) -> bool {
        !self.home && self.ready && self.page_from.is_none() && !self.dragging() && self.there()
    }

    /// A movement that ends here without landing (its app exited, say) left its last drawing
    /// on the screen: Home small and dim round the window. Home is in front from the moment a
    /// close is decided (moving.rs `hand_to_home`), so nothing else brings it there again, and
    /// what it draws next may be one tile's picture. Whether it must be shown again whole.
    pub fn leaves_home_undrawn(&self, home_in_front: bool) -> bool {
        home_in_front && !self.shows_app()
    }

    /// The window stands whole in its place and waits for its application's first frame: its page's ground is all one sees.
    pub fn waiting_for_frame(&self) -> bool {
        !self.home && !self.ready && !self.has_contact() && self.there()
    }

    pub fn has_contact(&self) -> bool {
        self.contact.is_some()
    }

    pub fn dragging(&self) -> bool {
        self.contact.is_some_and(|c| matches!(c.drag, Drag::Vertical { .. }))
    }

    /// Where a contact began, while it has not become the Home gesture.
    pub fn pending_origin(&self) -> Option<(i32, i32)> {
        self.contact.filter(|c| matches!(c.drag, Drag::Pending)).map(|c| c.origin)
    }

    /// A contact rests undecided in the strip past its time (PENDING_MAX; MARGIN_WAIT above the
    /// strip): it is a press, the app's. Where it came down and where it is now: the app gets a
    /// DOWN at the first, and a MOVE to the second if it moved.
    pub fn press_due(&mut self, now: u64) -> Option<((i32, i32), (i32, i32))> {
        let due = self.press_at()?;
        if now < due {
            return None;
        }
        let c = self.contact.take()?;
        Some((c.origin, c.last))
    }

    /// The system lost the finger (its lift never came, Display took the touch away): a held
    /// window goes back to its app, never home; nothing else of the contact happens.
    pub fn cancel(&mut self, now: u64) {
        if self.contact.take().is_some() && self.hold.is_some() {
            self.retarget(false, true, now);
        }
    }

    /// The finger moved (device.rs: `touch` with a finger down).
    pub fn moved(&mut self, x: i32, y: i32, now: u64) -> Edge {
        self.touch(x, y, true, now)
    }

    /// A report of the contact that came down in the strip (`down`: the finger is on the glass;
    /// a lift's own place is not read, the controller's release need not carry one).
    pub fn touch(&mut self, x: i32, y: i32, down: bool, now: u64) -> Edge {
        let Some(mut c) = self.contact else { return Edge::Kept };
        if !down {
            if matches!(c.drag, Drag::Vertical { .. }) {
                let home = self.release(now);
                return Edge::Let { home };
            }
            // a tap: the app's, a DOWN where it began and the lift
            self.contact = None;
            return Edge::Hand { origin: c.origin };
        }
        if c.last == (x, y) {
            return Edge::Kept;
        }
        if matches!(c.drag, Drag::Vertical { .. }) && c.jumped(x, y, now) {
            let lift = now.min(c.last_t + REPORT_GAP).max(c.last_t);
            let home = self.release(lift);
            return Edge::Jumped { home };
        }
        let was_x = c.last.0;
        c.moved(x, y, now);
        let (dx, dy) = (x - c.origin.0, y - c.origin.1);
        let mut began = false;
        if let Drag::Pending = c.drag {
            let d2 = dx * dx + dy * dy;
            let up = dy < 0 && 2 * -dy >= dx.abs();
            let (slop, rises) = (slop(c.origin.1), dy < 0 && dx.abs() as f32 <= WIDE * -dy as f32);
            let gesture = if c.margin {
                // above the strip: only a flick whose first move, carried back, began in it
                Some(d2 >= SLOP * SLOP && up && 2 * c.origin.1 - y >= H - EDGE)
            } else if d2 >= slop * slop && up {
                Some(true)
            } else if d2 >= HYSTERESIS * HYSTERESIS && (!rises || d2 >= slop * slop) {
                Some(rises)
            } else {
                None
            };
            match gesture {
                Some(true) => {
                    let slop = if c.margin { SLOP } else { slop };
                    c.drag = Drag::Vertical { from_y: c.origin.1 + dy.clamp(-slop, slop), peak: y };
                    began = true;
                }
                Some(false) => {
                    c.drag = Drag::Across;
                    self.contact = None;
                    return Edge::Hand { origin: c.origin };
                }
                None => {}
            }
        }
        if let Drag::Vertical { peak, .. } = &mut c.drag {
            *peak = (*peak).min(y);
        }
        self.contact = Some(c);
        if began {
            self.hold(&c, now);
            return Edge::Began;
        }
        if let Some(t) = self.hold.as_mut() {
            t.off_x += (x - was_x) as f32 * follow(-t.v.1);
            t.last = (x as f32, y as f32);
            t.last_t = c.last_t;
            t.v = c.velocity(None);
            self.dirty = true;
        }
        Edge::Kept
    }

    /// The contact became the gesture: the finger holds the window from where it is drawn. One
    /// still moving (an opening, a swipe going back) is caught: it settles under the finger from
    /// the speed it had (CATCH).
    fn hold(&mut self, c: &Contact, now: u64) {
        let Drag::Vertical { from_y, .. } = c.drag else { return };
        self.on(now);
        let moving = self.home || !self.there();
        let (was, was_v) = (self.window(), self.speed());
        let (x, y) = (c.last.0 as f32, c.last.1 as f32);
        let mut t = Track {
            from_y: from_y as f32,
            x0: x,
            p0: if moving { progress_for(was.w / W as f32) } else { 0.0 },
            off_x: 0.0,
            taken: c.took.then_some((was, y)),
            up: self.up,
            last: (x, y),
            last_t: c.last_t,
            v: (0.0, 0.0),
            catch: Window::ZERO,
            catch_v: Window::ZERO,
            since: self.stepped,
        };
        if moving {
            t.catch = was.less(t.window(x, y, self.stepped));
            t.catch_v = was_v;
        }
        self.comes = None;
        if self.up {
            // (on the same law as it goes by itself: with the speed and the push it had)
            let (push, from) = (self.glide.map_or(0.0, |g| g.push), t.catch.cy / 2.0);
            self.comes = moving.then(|| (Glide::new(from, 0.0, was_v.cy / 2.0, push, RISES), from));
            (t.catch.cy, t.catch_v.cy) = (0.0, 0.0);
        }
        self.go(false, was_v);
        self.alone = false;
        self.put(t.window(x, y, self.stepped));
        self.cy.to += self.comes.map_or(0.0, |(_, at)| at * 2.0);
        self.glide = None;
        self.hold = Some(t);
        if moving {
            let speed = self.round.speed();
            self.round.aim(0.0, SIZE, speed, LAND);
        } else {
            self.round = Part::at(0.0);
        }
        self.released = false;
        self.dirty = true;
    }

    /// The finger let go of the gesture at `now`: home or back (`decide`), and the window goes
    /// there from where it is, at the finger's speed. True: home.
    pub fn release(&mut self, now: u64) -> bool {
        let Some(c) = self.contact.take() else { return false };
        let Drag::Vertical { peak, .. } = c.drag else { return false };
        let Some(t) = self.hold else { return false };
        let d = if c.took { decide_taken(&c, now) } else { decide(&c, peak, now) };
        self.decided = Some(d);
        self.on(now);
        let mut v = t.speed(self.stepped, (d.vx, d.vy));
        v.cy += self.comes.take().map_or(0.0, |(g, _)| g.speed * 2.0);
        self.released = true;
        self.go(d.home, v);
        // the movement after the finger has its own grid, from the release's frame: the drag's
        // frames came only as the finger moved, and on their grid the first frames after the
        // release stood up to a refresh and a half apart (25 ms on the phone)
        self.phase = None;
        self.next_draw = None;
        d.home
    }

    /// The swipe let go and the app is going back to fill the glass (for the log: "back").
    pub fn went_back(&self) -> bool {
        self.released && !self.home
    }

    /// The app is in its sign (the closing is over).
    pub fn landed(&self) -> bool {
        self.home && self.there()
    }

    fn curtain(&self) -> Curtain {
        Curtain::at(self.cx.value(), self.cy.value(), self.more)
    }

    /// What is drawn now of a curtain. (No sign is away from Home, and there is none in it.)
    fn curtain_look(&self) -> Look {
        let c = self.curtain();
        let late = self.page_from.map_or(1.0, |at| smooth(self.stepped.saturating_sub(at) as f32 / PAGE_COMES as f32 / SLOW));
        // (none of the line at rest, nor in the edge)
        let line = LINE * smooth((WHOLE - c.tip) / 48.0) * smooth(c.tip / 240.0);
        Look {
            x1: W as f32,
            y1: c.tip,
            page: if self.ready { of256(c.page() * late) } else { 0 },
            there: 256,
            line: if dark(self.paper) { of256(line) } else { 0 },
            veil: veiled(self.behind().0),
            curtain: Some(c),
            ..Look::NONE
        }
    }

    /// What is drawn now.
    pub fn look(&self) -> Look {
        if self.up {
            return self.curtain_look();
        }
        let s = self.window();
        let (w, h) = (s.w.max(1.0), s.h.max(1.0));
        let t = self.tile;
        // how much of the size's way to the glass is still to go: all of it in the sign
        let left = ((H as f32 - h) / (H - t.h).max(1) as f32).clamp(0.0, 1.0);
        let sign = self.corner.unwrap_or(16) as f32;
        let ends = GLASS + (sign - GLASS) * left;
        let own = sign / (t.w.min(t.h).max(2) as f32 / 2.0);
        let most = w.min(h) / 2.0 * (own + (CAPSULE - own).max(0.0) * (1.0 - left * left));
        // (a phone with its body round it stays one on all of its way)
        let swell = if self.body.0 > 0 { 0.0 } else { self.round.value().clamp(0.0, 1.0) * SWELL * left };
        // (at full size the window is not cut: the glass itself is round, and the last frame is the
        // app's own)
        let corner = (ends + within(swell, most - ends)) * smooth((W as f32 - w) / W as f32 / 0.006);
        let stands = self.stands();
        let share = if self.at_home { of256(smooth(stands)) } else { 0 };
        let late = self.page_from.map_or(1.0, |at| smooth(self.stepped.saturating_sub(at) as f32 / PAGE_COMES as f32 / SLOW));
        let away = Window::of(t) != s;
        let page = match (self.ready, self.onto) {
            (false, _) => 0,
            (_, true) => of256((1.0 - smooth((left - ONTO) / (1.0 - ONTO))) * late),
            _ => of256(smooth(-stands) * late),
        };
        Look {
            x0: s.cx - w / 2.0,
            y0: s.cy - h / 2.0,
            x1: s.cx + w / 2.0,
            y1: s.cy + h / 2.0,
            corner: corner.max(0.0),
            soft: if self.at_home { 1.0 - smooth(stands) } else { 1.0 },
            page,
            sign: if self.onto && page < 256 { 256 } else { share },
            name: of256(smooth((stands - 0.45) / 0.55)),
            half: w < SMALL * W as f32 || (self.hold.is_none() && self.w.speed().abs() > QUICK),
            there: if self.at_home || self.onto { 256 } else { of256(1.0 - smooth((self.turned() - 0.3) / 0.45)) },
            gap: share,
            line: if dark(self.paper) { of256(LINE * smooth(left / 0.03) * (1.0 - smooth(stands)).min(1.0)) } else { 0 },
            veil: veiled(self.behind().0),
            hole: ((self.at_home || self.onto) && self.ground.is_some() && away).then_some(self.place),
            body: self.body.0 as f32 * w / t.w.max(1) as f32,
            curtain: None,
        }
    }

    /// The movement at `now`. (Never back in time: a frame is read at the refresh it is shown on,
    /// which may be ahead of the loop's clock, and what turns it round before then starts there.)
    fn on(&mut self, now: u64) {
        let now = now.max(self.stepped);
        let t = (now - self.stepped) as f32 * 1e-9 / SLOW;
        self.stepped = now;
        if let Some(held) = self.hold {
            self.put(held.shown(now));
            if let Some((g, at)) = self.comes.as_mut() {
                *at = g.step(*at, t);
                self.cy.to = (self.cy.to + *at * 2.0).clamp(0.0, WHOLE);
            }
            self.comes = self.comes.filter(|(g, at)| !g.over(*at));
        }
        for part in [&mut self.cx, &mut self.cy, &mut self.w, &mut self.h, &mut self.veil, &mut self.round, &mut self.turn] {
            part.on(t);
        }
        if self.up {
            if let Some(g) = self.glide.as_mut().filter(|_| self.hold.is_none()) {
                self.cy = Part::at(g.step(self.cy.value() / 2.0, t) * 2.0);
            }
            self.more = curtain::follows(self.more, self.speed().cy, t, self.hold.is_some());
        }
        let comes = (PAGE_COMES as f32 * SLOW) as u64;
        if self.page_from.is_some_and(|at| now >= at + comes) {
            self.page_from = None;
        }
    }

    /// The frame shown at `now`: whether the movement is over. (An app that has not drawn yet
    /// waits whole, its ground filling the glass; a finger waiting to cross the edge slop still
    /// owns its contact when the app settles.)
    pub fn advance(&mut self, now: u64) -> bool {
        self.on(now);
        let look = self.look();
        self.dirty |= look != self.look;
        self.look = look;
        self.there() && !self.has_contact() && (self.home || (self.ready && self.page_from.is_none()))
    }

    /// The Home gesture recognised on the agent's own screen: its finger, as the agent's lip
    /// (None while the contact is not a drag up).
    pub fn lip(&self) -> Option<Lip> {
        let contact = self.contact?;
        let Drag::Vertical { from_y, .. } = contact.drag else { return None };
        Some(Lip { contact, from: from_y, p: 1.0 })
    }
}

/// How long before its refresh a frame is begun with two surfaces to draw into, and the least time
/// before one that it is still read for it (ns), where the last frame took `takes`, to draw and for
/// Display to show. The other
/// surface is free as soon as the last frame shows, and near its full size a window's frame takes
/// most of a refresh on the Moto G Play (about 13 of 16.7 ms): begun 12.5 ms ahead, as all once
/// were, such a frame missed its refresh every time and the end of an opening ran at half the rate.
/// So by itself a window's frame is begun at once; under a finger (`held`) as late as its own time
/// allows, from where the finger is by then, and one may take 2 ms longer than the one before (Violet's
/// page as it begins to sink: that one came a refresh late).
pub fn pace(period: u64, takes: u64, held: bool) -> (u64, u64) {
    let soonest = period.saturating_sub(400_000);
    let begun = if held { (takes + 2_500_000).clamp(period / 2, soonest) } else { soonest };
    (begun, (takes + 800_000).clamp(period / 4, begun - 1_000_000))
}

/// The agent's screen is left from the bottom edge as any application is (Faceplate round 35),
/// but it is no app shrinking into a tile: it IS the liquid's outline at p, which follows the
/// finger (os/agent.js `lip`: `p.set(clamp(1 + dy / span(), 0.02, 1.02))`, span the screen less
/// 30 logical px; here in device px). Display draws the outline (droplet.rs `track`).
pub const LIP_SPAN: f32 = (H - 60) as f32;

/// A finger holding the agent's screen from the bottom edge.
#[derive(Clone, Copy)]
pub struct Lip {
    contact: Contact,
    /// The row its way counts from: where it came down, and the slop taken off, so the screen
    /// does not jump as the drag is recognised (gesture.js `oy`).
    from: i32,
    /// The p the screen stands at (Display's answer to the finger's last move: it counts from
    /// where a screen still going back to 1 was caught).
    pub p: f32,
}

impl Lip {
    /// The finger's way since the drag began, a share of the span (up is negative).
    pub fn way(&self) -> f32 {
        (self.contact.last.1 - self.from) as f32 / LIP_SPAN
    }

    /// The finger moved: true if its way changed.
    pub fn moved(&mut self, x: i32, y: i32, now: u64) -> bool {
        if self.contact.last == (x, y) {
            return false;
        }
        let was = self.contact.last.1;
        self.contact.moved(x, y, now);
        if let Drag::Vertical { peak, .. } = &mut self.contact.drag {
            *peak = (*peak).min(y);
        }
        y != was
    }

    /// How a lift at `now` is decided: as any app's swipe is (`decide`), the same rule.
    pub fn decision(&self, now: u64) -> Decision {
        let peak = match self.contact.drag {
            Drag::Vertical { peak, .. } => peak,
            _ => self.contact.last.1,
        };
        decide(&self.contact, peak, now)
    }

    /// The finger let go at `now`: whether the screen closes, and the hand's speed in p a
    /// second (the closing and the return keep it).
    pub fn release(&mut self, now: u64) -> (bool, f32) {
        let d = self.decision(now);
        (d.home, d.vy / LIP_SPAN)
    }

    /// How many moves it reported, and its last row (for the log).
    pub fn moves(&self) -> (u32, i32) {
        (self.contact.moves, self.contact.last.1)
    }

    /// Where the finger was last reported.
    pub fn last(&self) -> (i32, i32) {
        self.contact.last
    }

    /// A report at (x, y) is another finger (as for any app's swipe, `Contact::jumped`): when the
    /// swipe's own finger let go (its next report's time at the latest).
    pub fn jumped(&self, x: i32, y: i32, now: u64) -> Option<u64> {
        self.contact.jumped(x, y, now).then(|| now.min(self.contact.last_t + REPORT_GAP).max(self.contact.last_t))
    }

    /// How long (s) a screen let go at `p` with `v` (p a second) takes on its way back to 1 to
    /// reach `to`: on the liquid's one law, as Display's body goes there (droplet.rs `track_back`;
    /// scenarios/places.rs holds the two together). 0 if it is there already; None if it never gets
    /// there.
    pub fn back_after(p: f32, v: f32, to: f32) -> Option<f32> {
        if p >= to {
            return Some(0.0);
        }
        let way = SIDE.all() / COVERS;
        let (mut g, mut at) = (Glide::new(p * way, way, v.clamp(-40.0, 40.0) * way, 0.0, GOES_BACK), p * way);
        (1..=2000).find(|_| {
            at = g.step(at, 0.001);
            at >= to * way
        }).map(|ms| ms as f32 / 1000.0)
    }
}

/// When the `k`th of `n` touch reports taken together at `now` was most likely made: the ring
/// carries no time, and a batch waits while a frame is drawn, so its reports are spread back
/// from `now` at the controller's pace, never before the batch before it (`prev`). Read with
/// one time for all, the finger's speed at the release was misjudged by the wait.
pub fn report_time(prev: u64, now: u64, k: usize, n: usize) -> u64 {
    if n <= 1 || k + 1 >= n {
        return now;
    }
    let step = (now.saturating_sub(prev) / n as u64).min(REPORT_GAP);
    now - (n - 1 - k) as u64 * step
}

/// Every touch report waiting, in order, into `out`: `take(sample)` asks for the next batch
/// (`sample`: and the controller's state now, only the first time) and gives its reports and how
/// many. Display answers at most `full` a time (one slot kept for a band press handed over): a
/// full batch is followed by another, at most eight. How many there were, and whether they were
/// all taken. (They are one run: the caller spreads them back together, `report_time`, from
/// when the last was taken.)
pub fn drain_reports<T: Copy, const N: usize>(
    full: usize,
    out: &mut [T],
    mut take: impl FnMut(bool) -> ([T; N], usize),
) -> (usize, bool) {
    let mut count = 0;
    for k in 0..8 {
        let (reports, n) = take(k == 0);
        for &r in &reports[..n.min(N)] {
            if count < out.len() {
                out[count] = r;
                count += 1;
            }
        }
        if n + 1 < full {
            return (count, true);
        }
    }
    (count, false)
}

/// A report of a contact the system ended while the finger was still down (`swallow`): it is no
/// one's until the finger lifts. False: the report goes on as any other.
pub fn swallowed(swallow: &mut bool, down: bool) -> bool {
    if !*swallow {
        return false;
    }
    if !down {
        *swallow = false;
    }
    true
}

/// A spring of `s`'s response and damping ratio, let go `d` from its rest at speed `v` (toward
/// rest is the sign that takes `d` to 0): where it is and how fast it goes `t` s later.
fn spring_at(s: &tokens::Spring, d: f32, v: f32, t: f32) -> (f32, f32) {
    let w = core::f32::consts::TAU / s.response;
    let z = s.damping_ratio;
    if z < 0.999 {
        let a = z * w;
        let wd = w * math::sqrtf(1.0 - z * z);
        let c = (v + a * d) / wd;
        let e = math::expf(-a * t);
        let cos = math::sinf(wd * t + core::f32::consts::FRAC_PI_2);
        let sin = math::sinf(wd * t);
        (e * (d * cos + c * sin), e * ((c * wd - a * d) * cos - (a * c + d * wd) * sin))
    } else if z <= 1.001 {
        let c = v + w * d;
        let e = math::expf(-w * t);
        (e * (d + c * t), e * (c - w * (d + c * t)))
    } else {
        let root = w * math::sqrtf(z * z - 1.0);
        let (r1, r2) = (-z * w + root, -z * w - root);
        let c2 = (v - r1 * d) / (r2 - r1);
        let c1 = d - c2;
        let (e1, e2) = (math::expf(r1 * t), math::expf(r2 * t));
        (c1 * e1 + c2 * e2, c1 * r1 * e1 + c2 * r2 * e2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PERIOD: u64 = 16_666_667;
    const MS: u64 = 1_000_000;
    /// Signs all over Home: at the top, in the middle, at the foot, one across, a row, one scrolled
    /// half under the top of the glass, search's key, and one of the last row, half under the foot.
    const TILES: [Tile; 8] = [
        Tile { x: 364, y: 80, w: 332, h: 332 },
        Tile { x: 24, y: 760, w: 332, h: 332 },
        Tile { x: 364, y: 1240, w: 332, h: 332 },
        Tile { x: 24, y: 160, w: 672, h: 330 },
        Tile { x: 368, y: 1300, w: 328, h: 160 },
        Tile { x: 24, y: -120, w: 332, h: 332 },
        Tile { x: 24, y: 1450, w: 560, h: 104 },
        Tile { x: 364, y: 1440, w: 332, h: 332 },
    ];
    /// And no sign at all.
    fn all_tiles() -> Vec<Tile> {
        TILES.iter().copied().chain([Tile::fallback()]).collect()
    }
    fn round(x: f32) -> i32 {
        x.round() as i32
    }

    fn opened() -> Motion {
        Motion::opened(1, Tile::fallback(), 0)
    }
    /// As device.rs dresses one whose sign stands on Home.
    fn on_home(mut m: Motion) -> Motion {
        (m.at_home, m.ground, m.corner) = (true, Some(0xff10_1010), Some(46));
        m
    }
    /// What each frame shows from `from` on, 60 a second, until the movement is over.
    fn frames(m: &mut Motion, from: u64) -> Vec<Look> {
        let mut out = Vec::new();
        for k in 1..200 {
            let done = m.advance(from + k * PERIOD);
            out.push(m.look());
            if done {
                return out;
            }
        }
        panic!("it never arrives: {:?}", out.last());
    }
    fn edges(l: &Look) -> [f32; 4] {
        [l.x0, l.y0, l.x1, l.y1]
    }
    /// The furthest any edge went from one to the other.
    fn step(a: &Look, b: &Look) -> f32 {
        edges(a).iter().zip(edges(b)).map(|(p, q)| (p - q).abs()).fold(0.0, f32::max)
    }
    /// The window's four numbers as their springs have them.
    fn numbers(m: &Motion) -> [f32; 4] {
        [m.cx, m.cy, m.w, m.h].map(|p| p.value())
    }
    fn goals(m: &Motion) -> [f32; 4] {
        [m.cx, m.cy, m.w, m.h].map(|p| p.to)
    }
    /// A swipe up from the foot: `steps` moves of `dy` device px, `dt` ns apart, then let go.
    fn swipe(m: &mut Motion, steps: u64, dy: i32, dt: u64) -> u64 {
        m.grab(360, 1590, 0);
        for k in 1..=steps {
            m.moved(360, 1590 - k as i32 * dy, k * dt);
        }
        let at = steps * dt + 4 * MS;
        m.release(at);
        at
    }
    const FULL: [f32; 4] = [0.0, 0.0, W as f32, H as f32];

    // ---- opening and closing by itself

    #[test]
    fn no_number_goes_back_passes_its_place_or_steps_further_than_its_spring() {
        // (the window was rounded to whole pixels, its page scaled by its rounded width: the foot of
        // the page went back and forth by up to 3.7 px in the last frames of every opening)
        for tile in all_tiles() {
            for (home, hz) in [(false, 60.0f32), (true, 60.0), (false, 90.0), (true, 90.0)] {
                let mut m = if home { Motion::closing(1, tile, 0) } else { Motion::opening(1, tile, 0) };
                m.surface(true);
                let (from, to) = (numbers(&m), goals(&m));
                let mut was = from;
                let mut steps: Vec<[f32; 4]> = Vec::new();
                let period = (1e9 / hz) as u64;
                for k in 1.. {
                    assert!(k < 60, "{tile:?}: it never arrives");
                    let done = m.advance(k * period);
                    let now = numbers(&m);
                    steps.push(core::array::from_fn(|i| (now[i] - was[i]) * (to[i] - from[i]).signum()));
                    for i in 0..4 {
                        let way = (to[i] - from[i]).abs();
                        let most = way * (1.0 + 2.0 * LAND) * if i < 2 { PLACE } else { SIZE } / core::f32::consts::E / hz;
                        let step = steps[steps.len() - 1][i];
                        assert!(step >= -1e-3 && step <= most + 0.01, "{tile:?} home {home}, frame {k}, number {i}: {step} of {most}");
                        assert!((to[i] - now[i]) * (to[i] - from[i]).signum() >= -1e-3, "{tile:?}, frame {k}: number {i} passed its place");
                    }
                    was = now;
                    if done {
                        assert_eq!(now, to, "it ends exactly there");
                        break;
                    }
                }
                // from its longest step on every one is shorter than the one before, to the last
                for i in 0..4 {
                    let longest = (0..steps.len()).max_by(|&a, &b| steps[a][i].total_cmp(&steps[b][i])).unwrap();
                    assert!(steps[longest..].windows(2).all(|s| s[1][i] <= s[0][i] + 1e-3), "{tile:?}, number {i}: {steps:?}");
                    assert!(steps[steps.len() - 1][i] < 0.25, "{tile:?}: no step at the end: {steps:?}");
                }
            }
        }
    }

    #[test]
    fn no_edge_turns_round_twice_nor_near_the_end() {
        // (the place is there before the size, so an edge may first go a little the other way: once)
        for tile in all_tiles() {
            for home in [false, true] {
                let mut m = if home { Motion::closing(1, tile, 0) } else { Motion::opening(1, tile, 0) };
                m.surface(true);
                let mut fr = vec![m.look()];
                fr.extend(frames(&mut m, 0));
                for i in 0..4 {
                    let ways: Vec<f32> = fr.windows(2).map(|w| edges(&w[1])[i] - edges(&w[0])[i]).collect();
                    let going: Vec<f32> = ways.iter().copied().filter(|d| d.abs() > 0.02).map(f32::signum).collect();
                    let turns = going.windows(2).filter(|g| g[0] != g[1]).count();
                    assert!(turns <= 1, "{tile:?} home {home}, edge {i}: {ways:?}");
                    let end = &ways[ways.len() - 7..];
                    assert!(end.iter().all(|d| d * end[0] >= -1e-3), "{tile:?} home {home}, edge {i} goes back at the end: {end:?}");
                    // (by itself it keeps to the glass)
                    let (least, most) = if i % 2 == 0 { (0.0, W as f32) } else { (tile.y.min(0) as f32, (tile.y + tile.h).max(H) as f32) };
                    assert!(fr.iter().all(|l| edges(l)[i] >= least - OVER && edges(l)[i] <= most + OVER), "{tile:?} home {home}, edge {i} leaves the glass");
                }
            }
        }
    }

    #[test]
    fn the_place_is_there_before_the_size_and_it_sets_off_as_softly_as_it_arrives() {
        let there = |k: usize| {
            let mut m = Motion::opening(1, TILES[1], 0);
            let (from, to) = (numbers(&m)[k], goals(&m)[k]);
            (1..400).find(|&ms| {
                m.advance(ms * MS);
                (to - numbers(&m)[k]).abs() <= 0.01 * (to - from).abs()
            })
        };
        assert!((235..=255).contains(&there(1).unwrap()), "the place: {:?} ms", there(1));
        assert!((355..=385).contains(&there(3).unwrap()), "the size: {:?} ms", there(3));
        assert_eq!(there(2), there(3), "width and height are one spring");
        let mut m = Motion::opening(1, TILES[1], 0);
        m.surface(true);
        let mut high = vec![numbers(&m)[3]];
        for k in 1..60 {
            let done = m.advance(k * PERIOD);
            high.push(numbers(&m)[3]);
            if done {
                break;
            }
        }
        assert!((24..=28).contains(&high.len()), "over within half a second: {}", high.len());
        // (of all of its way: a fiftieth in the first frame, never more than an eleventh in one, and from one to the next never much more or less)
        let step: Vec<f32> = high.windows(2).map(|w| (w[1] - w[0]) / (H as f32 - high[0])).collect();
        assert!((0.01..0.03).contains(&step[0]) && step.iter().all(|s| (0.0..0.09).contains(s)), "{step:?}");
        assert!(step.windows(2).all(|w| (w[1] - w[0]).abs() < 0.02), "{step:?}");
    }

    #[test]
    fn it_is_in_the_same_place_however_often_it_is_drawn() {
        for home in [false, true] {
            let new = || if home { Motion::closing(1, TILES[2], 0) } else { Motion::opening(1, TILES[2], 0) };
            let (mut a, mut b, mut c) = (new(), new(), new());
            for k in 1..=9u64 {
                let at = k * 33_333_333;
                a.advance(at);
                for part in [3, 11, 20, 27] {
                    b.advance(at - 33_333_333 + part * MS);
                }
                b.advance(at);
                (0..3).for_each(|n| {
                    c.advance(at - 33_333_333 + n * 11_111_111);
                });
                c.advance(at);
                for (x, y) in numbers(&a).iter().zip(numbers(&b)).chain(numbers(&a).iter().zip(numbers(&c))) {
                    assert!((x - y).abs() < 0.02, "after {k} thirtieths: {:?} {:?} {:?}", numbers(&a), numbers(&b), numbers(&c));
                }
            }
        }
    }

    #[test]
    fn one_picture_at_a_time_stands_in_it() {
        for tile in TILES {
            // out of its sign: the sign goes, its name first; then the page comes
            let mut m = on_home(Motion::opening(1, tile, 0));
            m.surface(true);
            let first = m.look();
            assert_eq!((first.sign, first.name, first.page), (256, 256, 0), "{tile:?}: it begins as its sign");
            let fr = frames(&mut m, 0);
            assert!(fr.iter().all(|l| l.sign == 0 || l.page == 0), "{tile:?}: never the two over each other");
            assert!(fr.iter().all(|l| l.name <= l.sign), "{tile:?}: the name goes first");
            assert!(fr.windows(2).all(|w| w[1].sign <= w[0].sign && w[1].page >= w[0].page), "{tile:?}: never back");
            assert!(fr[4].sign == 0 && fr[7].page == 256, "{tile:?}: no sign after 85 ms, the page whole after 135: {:?}", fr.iter().map(|l| (l.sign, l.page)).collect::<Vec<_>>());
            // into it: the page goes, the sign comes, its name last
            let mut m = on_home(Motion::closing(1, tile, 0));
            let fr = frames(&mut m, 0);
            assert!(fr.iter().all(|l| l.sign == 0 || l.page == 0) && fr.iter().all(|l| l.name <= l.sign), "{tile:?}");
            assert!(fr.windows(2).all(|w| w[1].sign >= w[0].sign && w[1].page <= w[0].page), "{tile:?}: never back");
            let last = fr[fr.len() - 1];
            assert_eq!((last.sign, last.name, last.page), (256, 256, 0), "{tile:?}: it ends as its sign");
        }
    }

    #[test]
    fn a_page_that_comes_late_comes_in_by_itself_and_never_at_once() {
        // `late` frames before the application has drawn its first
        for late in [0u64, 2, 5, 9, 18, 40] {
            let (mut m, mut warm) = (on_home(Motion::opening(1, TILES[1], 0)), on_home(Motion::opening(1, TILES[1], 0)));
            warm.surface(true);
            let (mut was, mut n) = (0, 0);
            loop {
                n += 1;
                m.surface(n > late);
                let done = m.advance(n * PERIOD);
                warm.advance(n * PERIOD);
                let l = m.look();
                assert_eq!(edges(&l), edges(&warm.look()), "the window waits for nothing");
                assert!(l.page >= was && (n > late || l.page == 0), "{late}: {was} then {}", l.page);
                // (160 ms from nothing to all: a tenth a frame, half as much again in the middle)
                assert!(late < 5 || l.page - was <= 44, "{late}: the page pops: {was} then {}", l.page);
                was = l.page;
                assert!(!done || l.page == 256, "it is over once the page is whole");
                if done {
                    break;
                }
            }
            assert!(m.shows_app() && n <= 28.max(late + 11), "{late}: {n} frames");
        }
    }

    // ---- turned round

    #[test]
    fn turned_round_it_goes_on_from_where_it_is_at_the_speed_it_has() {
        for tile in all_tiles() {
            for home in [false, true] {
                for at in [1u64, 3, 5, 8, 12, 17] {
                    let mut m = on_home(if home { Motion::closing(1, tile, 0) } else { Motion::opening(1, tile, 0) });
                    m.surface(true);
                    (1..=at).for_each(|k| {
                        m.advance(k * PERIOD);
                    });
                    let (was, v) = (m.look(), m.speed());
                    m.retarget(!home, false, at * PERIOD);
                    let (is, w) = (m.look(), m.speed());
                    assert!(step(&was, &is) < 0.02, "{tile:?}, frame {at}: {was:?} then {is:?}");
                    for (a, b) in [(v.cx, w.cx), (v.cy, w.cy), (v.w, w.w), (v.h, w.h)] {
                        assert!((a - b).abs() <= 0.01 * a.abs() + 0.5, "{tile:?}, frame {at}: its speed {v:?} then {w:?}");
                    }
                    // nor does what stands in it, or behind it, change at once
                    assert!(was.sign.abs_diff(is.sign) <= 3 && was.page.abs_diff(is.page) <= 3 && was.name.abs_diff(is.name) <= 6, "{tile:?}, frame {at}: {was:?} then {is:?}");
                    assert!((was.veil - is.veil).abs() < 0.07, "{tile:?}, frame {at}: {} then {}", was.veil, is.veil);
                    // and it arrives
                    let fr = frames(&mut m, at * PERIOD);
                    assert!(fr.len() <= if home { 34 } else { 24 }, "{tile:?}, frame {at}: {} more", fr.len());
                    let to = if home { FULL } else { [tile.x, tile.y, tile.x + tile.w, tile.y + tile.h].map(|v| v as f32) };
                    assert_eq!(edges(&fr[fr.len() - 1]), to, "{tile:?}, frame {at}");
                }
            }
        }
    }

    #[test]
    fn a_turn_between_frames_starts_from_the_last_frames_time() {
        // A frame is read at the refresh it is shown on, ahead of the loop's clock: a turn taken
        // before that refresh starts the new way from it, exactly as one taken at it would.
        let shown = 5 * PERIOD;
        let mut a = Motion::opening(1, TILES[2], 0);
        a.advance(shown);
        let mut b = a;
        a.retarget(true, true, shown - 12 * MS);
        b.retarget(true, true, shown);
        for k in 1..=4u64 {
            a.advance(shown + k * PERIOD);
            b.advance(shown + k * PERIOD);
            assert_eq!(a.look(), b.look(), "frame {k}");
        }
    }

    #[test]
    fn a_sign_that_moves_on_home_is_gone_to_without_a_jump() {
        let mut m = on_home(Motion::closing(1, TILES[1], 0));
        (1..=6).for_each(|k| {
            m.advance(k * PERIOD);
        });
        let was = m.look();
        // (Home scrolled a little, then the sign was taken away)
        m.sign_at(Some(TILES[0]));
        assert!(m.at_home && step(&was, &m.look()) < 0.02 && (was.veil - m.look().veil).abs() < 1e-3);
        m.advance(7 * PERIOD);
        let was = m.look();
        m.sign_at(None);
        assert!(!m.at_home && step(&was, &m.look()) < 0.02 && (was.veil - m.look().veil).abs() < 1e-3);
        assert_eq!(frames(&mut m, 7 * PERIOD).last().unwrap().there, 0, "none to go into: it goes out in the middle");
        // at rest under a finger it is only noted
        let mut m = on_home(Motion::opened(1, TILES[1], 0));
        m.sign_at(Some(TILES[0]));
        assert!(m.shows_app() && m.tile == TILES[0]);
    }

    // ---- how it looks on its way

    #[test]
    fn its_corner_is_the_signs_then_rounder_then_none() {
        for tile in TILES {
            let mut m = on_home(Motion::opening(1, tile, 0));
            m.surface(true);
            let own = m.look();
            assert!((own.corner - 46.0).abs() < 0.01 && own.soft == 0.0, "{tile:?}: a sign's own circle: {}", own.corner);
            let fr = frames(&mut m, 0);
            let most = fr.iter().map(|l| l.corner).fold(0.0, f32::max);
            assert!(most > 2.0 * GLASS, "{tile:?}: rounder on its way than at either end: {most}");
            assert!(fr.iter().all(|l| l.corner <= CAPSULE * l.w().min(l.h()) / 2.0 + 0.01), "{tile:?}: never all of a capsule");
            assert_eq!(fr[fr.len() - 1].corner, 0.0, "{tile:?}: the page itself is not cut");
            // (the last before that is under a pixel round: nothing of it is seen to go)
            assert!(fr[fr.len() - 2].corner < 1.0, "{tile:?}: {}", fr[fr.len() - 2].corner);
            let mut m = on_home(Motion::closing(1, tile, 0));
            let last = *frames(&mut m, 0).last().unwrap();
            assert!((last.corner - 46.0).abs() < 0.01 && last.soft == 0.0, "{tile:?}: it lands as its sign");
        }
        // Home's list says how round its signs are
        let list = "ground 0xFFFFFFFF\ncorner 46\n/apps/settings 24 1270 332 162\n";
        assert_eq!(corner_of(list), Some(46));
        assert_eq!(corner_of("ground 0xFFFFFFFF\n/apps/settings 24 1270 332 162\n"), None, "an older Home's list");
        assert_eq!(Tile::from_home(list, |p| p == "/apps/settings"), Some(Tile { x: 24, y: 1270, w: 332, h: 162 }));
    }

    /// The place of a pressed tile is empty as far as the tile was, however wide it is, and nothing of what stands beside it is taken: Home's are a quarter, a half and all of its width, and stand eight px apart.
    #[test]
    fn the_place_a_pressed_tile_leaves_is_all_of_its_place_and_no_more() {
        for (w, h) in [(162, 332), (332, 332), (672, 332)] {
            // (press.rs `rest`: two points off each edge of the shorter side)
            let k = 1.0 - 8.0 / w.min(h) as f32;
            let within = |len: i32| ((len as f32 * (1.0 - k)) / 2.0).round() as i32;
            let (x, y) = (within(w), within(h));
            let mut m = on_home(Motion::opening(1, Tile { x: 24 + x, y: 400 + y, w: w - 2 * x, h: h - 2 * y }, 0));
            m.surface(true);
            for hole in frames(&mut m, 0).iter().filter_map(|l| l.hole) {
                let round = [24 - hole.x, 400 - hole.y, hole.x + hole.w - 24 - w, hole.y + hole.h - 400 - h];
                assert!(round.iter().all(|by| (0..=4).contains(by)), "{w} x {h}: {round:?}");
            }
        }
    }

    #[test]
    fn home_goes_out_of_focus_and_comes_back_and_the_sign_is_never_there_twice() {
        let mut m = on_home(Motion::opening(1, TILES[1], 0));
        m.surface(true);
        let fr = frames(&mut m, 0);
        assert_eq!(fr[0].veil, 0.0, "an opening's first frame is its window alone");
        assert!(fr[4].veil > 0.1 && fr.windows(2).all(|w| w[1].veil >= w[0].veil) && fr[fr.len() - 1].veil == 1.0);
        // (as evenly as the window goes, slowly at both ends: never a sixth of it at once)
        let even = |from: f32, fr: &[Look]| {
            let at: Vec<f32> = core::iter::once(from).chain(fr.iter().map(|l| l.veil)).collect();
            let steps: Vec<f32> = at.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
            assert!(steps.iter().all(|s| *s < 0.155) && steps[0] < 0.06 && steps[steps.len() - 5..].iter().all(|s| *s < 0.02), "{steps:?}");
        };
        even(0.0, &fr);
        assert!(fr.iter().all(|l| l.hole.is_some_and(|h| h.x <= 24 && h.y <= 760 && h.x + h.w >= 356)), "its place is empty");
        let mut m = on_home(Motion::closing(1, TILES[1], 0));
        let fr = frames(&mut m, 0);
        assert!(fr.windows(2).all(|w| w[1].veil <= w[0].veil) && fr[fr.len() - 1].veil == 0.0);
        // (sharp again between 100 and 250 ms)
        assert!(fr[5].veil > 0.25 && fr[14].veil < 0.02, "{} {}", fr[5].veil, fr[14].veil);
        // it is the window's own way, not a time of its own: as far out of focus as the window is out of its sign
        assert!(fr.iter().all(|l| (l.veil - veiled((l.h() - 332.0) / (H - 332) as f32)).abs() < 1e-3));
        even(1.0, &fr);
        let (last, before) = fr.split_last().unwrap();
        assert!(last.hole.is_none() && before.iter().all(|l| l.hole == Some(TILES[1])), "its place is empty until it is there");
        // one with no sign on Home comes out of nothing, and nothing of Home is empty
        let mut m = Motion::opening(1, Tile::fallback(), 0);
        (m.ground, m.corner) = (Some(0xff10_1010), Some(46));
        m.surface(true);
        assert_eq!(m.look().there, 0);
        let fr = frames(&mut m, 0);
        assert!(fr.iter().all(|l| l.hole.is_none() && l.sign == 0 && l.gap == 0) && fr.windows(2).all(|w| w[1].there >= w[0].there) && fr[4].there == 256);
    }

    #[test]
    fn one_opened_while_another_closes_finds_home_as_that_one_left_it() {
        let mut a = on_home(Motion::closing(1, TILES[0], 0));
        (1..=8).for_each(|k| {
            a.advance(k * PERIOD);
        });
        let mut b = on_home(Motion::opening(2, TILES[1], 8 * PERIOD));
        b.behind_as(&a);
        assert!((b.look().veil - a.look().veil).abs() < 1e-3 && (b.behind().1 - a.behind().1).abs() < 0.1, "{:?} {:?}", b.behind(), a.behind());
        let was = b.look().veil;
        let fr = frames(&mut { b.surface(true); b }, 8 * PERIOD);
        assert_eq!(fr[fr.len() - 1].veil, 1.0);
        assert!((fr[0].veil - was).abs() < 0.1 && fr.windows(2).all(|w| (w[1].veil - w[0].veil).abs() < 0.155));
    }

    // ---- under a finger

    #[test]
    fn the_foot_is_under_the_finger_wherever_the_sign_is() {
        for tile in all_tiles() {
            let mut m = Motion::opened(1, tile, 0);
            m.grab(360, 1590, 0);
            m.moved(360, 1582, 4 * MS);
            let (mut t, mut y) = (4 * MS, 1582);
            let mut was = m.look();
            while y > 182 {
                y -= 2;
                t += 4 * MS;
                m.moved(360, y, t);
                m.advance(t);
                let l = m.look();
                if (1582 - y) as f32 <= 0.6 * TRAVEL {
                    assert!((l.y1 - (y + H - 1582) as f32).abs() < 0.6, "{tile:?}: foot {} for the finger at {y}", l.y1);
                }
                assert!(step(&was, &l) <= 3.0, "{tile:?}: no jump at {y}: {was:?} then {l:?}");
                was = l;
            }
        }
    }

    #[test]
    fn the_first_move_counts_from_the_slop_and_the_speed_survives_the_release() {
        let mut m = opened();
        m.grab(359, 1590, 0);
        m.moved(359, 1584, MS);
        assert!(!m.dragging(), "inside the slop");
        m.moved(359, 1580, 2 * MS);
        m.advance(2 * MS);
        // past the slop, 2 rows of rise: the foot is 2 rows up
        assert!((m.look().y1 - (H - 2) as f32).abs() < 0.01, "{}", m.look().y1);
        m.moved(359, 1460, 16 * MS);
        m.advance(16 * MS);
        assert!((m.look().y1 - (H - 122)  as f32).abs() < 0.01, "{}", m.look().y1);
        assert!(m.release(18 * MS) && m.home);
        // no jump at recognition, a slanted one's either
        let mut m = opened();
        m.grab(359, 1580, 0);
        assert_eq!(m.moved(365, 1574, 10 * MS), Edge::Began);
        m.advance(10 * MS);
        assert_eq!(edges(&m.look()), FULL, "no jump at recognition");
        m.moved(365, 1571, 14 * MS);
        m.advance(14 * MS);
        assert!((m.look().y1 - (H - 3) as f32).abs() < 0.01, "a slant adds no travel: {}", m.look().y1);
    }

    #[test]
    fn the_point_under_the_finger_stays_under_it() {
        for x0 in [60, 360, 660] {
            let mut m = opened();
            m.grab(x0, 1590, 0);
            m.moved(x0, 1580, 4 * MS);
            for (k, y) in [1500, 1300, 1000, 900].iter().enumerate() {
                let t = (k as u64 + 2) * 40 * MS;
                m.moved(x0, *y, t);
                m.advance(t);
                let l = m.look();
                let column = (x0 as f32 - l.x0) * W as f32 / l.w();
                assert!((column - x0 as f32).abs() <= 0.1, "{x0} at {y}: column {column}");
            }
        }
    }

    #[test]
    fn the_window_follows_the_finger_sideways() {
        let cx = |m: &Motion| (m.look().x0 + m.look().x1) / 2.0;
        // slowly: one to one
        let mut m = opened();
        m.grab(360, 1590, 0);
        m.moved(360, 1500, 400 * MS);
        m.advance(400 * MS);
        let was = cx(&m);
        for k in 1..=20 {
            m.moved(360 + 5 * k, 1500, 400 * MS + k as u64 * 40 * MS);
        }
        m.advance(1300 * MS);
        assert!((cx(&m) - was - 100.0).abs() <= 1.0, "{}", cx(&m) - was);
        // during a flick up at 12000 px a second: 0.3 of it
        let mut m = opened();
        m.grab(360, 1590, 0);
        let (mut t, mut y) = (0, 1590);
        for _ in 0..6 {
            t += 4 * MS;
            y -= 48;
            m.moved(360, y, t);
        }
        m.advance(t);
        let was = cx(&m);
        t += 4 * MS;
        m.moved(460, y - 48, t);
        m.advance(t);
        assert!((cx(&m) - was - 30.0).abs() <= 2.0, "{}", cx(&m) - was);
    }

    #[test]
    fn pushed_down_it_grows_a_little_about_its_middle() {
        let mut m = opened();
        m.grab(360, 1390 + EDGE, 0);
        m.moved(360, 1390 + EDGE - 30, 4 * MS);
        m.moved(360, 1390 + EDGE + 190, 200 * MS);
        m.advance(200 * MS);
        let l = m.look();
        assert!(l.w() > W as f32 && l.w() <= 1.05 * W as f32 && l.y1 > H as f32, "{l:?}");
        assert!(((l.x0 + l.x1) / 2.0 - 360.0).abs() <= 1.0);
        // let go, it comes back to its place, never smaller than the glass
        assert!(!m.release(220 * MS));
        let fr = frames(&mut m, 220 * MS);
        assert!(fr.iter().all(|l| l.w() >= W as f32 - 1e-3), "{fr:?}");
        assert!(m.shows_app());
    }

    #[test]
    fn held_it_is_a_screen_with_the_glasss_corner() {
        let mut m = on_home(opened());
        m.grab(360, 1590, 0);
        m.moved(360, 1582, 4 * MS);
        m.advance(4 * MS);
        assert_eq!(m.look().corner, 0.0, "none at full size: nothing pops on the first frame of a drag");
        let (mut t, mut behind) = (4 * MS, 1.0);
        for y in (300..1500).rev().step_by(37) {
            t += 8 * MS;
            m.moved(360, y, t);
            m.advance(t);
            let l = m.look();
            assert!(l.corner <= GLASS + 0.01 && l.corner >= 46.0, "{l:?}");
            assert_eq!((l.page, l.sign, l.hole), (256, 0, Some(m.tile)), "the page");
            // over a Home that comes back as far as the hand has the window on its way there: the light is not kept for when it is let go
            assert!(l.veil <= behind && (l.veil - veiled((l.h() - m.tile.h as f32) / (H - m.tile.h) as f32)).abs() < 1e-3, "{l:?}");
            behind = l.veil;
        }
        assert!(behind < 0.6, "{behind}");
    }

    #[test]
    fn the_window_is_drawn_where_the_finger_is_at_the_refresh() {
        // a finger at a steady 2000 px a second, its reports 4 ms apart give or take a ms and a half,
        // drawn at 60 a second: every frame the same step (drawn at the reports' times it stepped by up
        // to a report's way more or less)
        let mut m = opened();
        m.grab(360, 1590, 0);
        let jitter = [0i64, 1_500_000, -1_200_000, 800_000, -1_500_000, 300_000];
        let report = |k: u64| (k as i64 * 4_000_000 + jitter[k as usize % jitter.len()]) as u64;
        let (mut k, mut at, mut feet) = (0u64, 20 * MS, Vec::new());
        while at < 300 * MS {
            while report(k + 1) + 2 * MS <= at {
                k += 1;
                m.moved(360, (1590.0 - 2000.0 * report(k) as f32 * 1e-9) as i32, report(k));
            }
            m.advance(at);
            feet.push(m.look().y1);
            at += PERIOD;
        }
        let steps: Vec<f32> = feet.windows(2).map(|w| w[0] - w[1]).skip(3).collect();
        let mean = steps.iter().sum::<f32>() / steps.len() as f32;
        assert!((mean - 33.3).abs() < 1.5 && steps.iter().all(|s| (s - mean).abs() <= 1.5), "{steps:?}");
    }

    #[test]
    fn a_window_drawn_ahead_comes_back_under_a_finger_that_stopped() {
        // a finger at 2000 px a second stops dead (the controller then reports nothing): the window,
        // drawn where the finger's line would have taken it, comes back under the finger within a few
        // frames, frames are asked for until it has, and none after
        let mut m = opened();
        m.grab(360, 1590, 0);
        let (mut t, mut y) = (0, 1590);
        for _ in 0..40 {
            t += 4 * MS;
            y -= 8;
            m.moved(360, y, t);
        }
        let stop = t;
        // (the rise counts from 1582: the slop of the first move is taken off)
        let finger = (y + H - 1582) as f32;
        let (mut at, mut ahead, mut drawn) = (stop + 2 * MS, 0.0f32, 0);
        while at < stop + 200 * MS {
            if m.draw_deadline(at).is_some_and(|due| due <= at) {
                m.advance(at + PERIOD / 2);
                m.dirty = false;
                m.painted(at + PERIOD / 2, PERIOD, PERIOD / 2);
                ahead = ahead.max(finger - m.look().y1);
                drawn += 1;
            }
            at += MS;
        }
        assert!(ahead >= 10.0, "drawn ahead while it moved: {ahead}");
        assert!((m.look().y1 - finger).abs() <= 1.0, "back under the finger: {} for {finger}", m.look().y1);
        assert!(drawn <= 5, "a few frames, then none: {drawn}");
        assert!(m.draw_deadline(stop + 300 * MS).is_none(), "held still: no frames");
    }

    // ---- let go

    #[test]
    fn thrown_by_a_hand_it_goes_on_at_the_hands_speed_and_never_past_its_place() {
        for tile in all_tiles() {
            for (steps, dy, dt) in [(4u64, 60, 12 * MS), (20, 14, 16 * MS), (40, 12, 30 * MS), (10, 30, 8 * MS), (6, 90, 8 * MS)] {
                let mut m = on_home(Motion::opened(1, tile, 0));
                m.grab(360, 1590, 0);
                for k in 1..=steps {
                    m.moved(360, 1590 - k as i32 * dy, k * dt);
                }
                let at = steps * dt + 4 * MS;
                m.advance(at);
                let (was, held) = (m.look(), m.hold.unwrap());
                assert!(m.release(at), "{tile:?}");
                assert!(step(&was, &m.look()) < 0.05, "{tile:?}: from where it was");
                // the hand's speed, or as much of it as its place allows it to take
                let d = m.decided.unwrap();
                let (hand, is) = (held.speed(at, (d.vx, d.vy)), m.speed());
                assert!(is.cy == 0.0 || (is.cy - hand.cy).abs() <= 0.02 * hand.cy.abs() + 2.0 || is.cy.abs() < hand.cy.abs(), "{tile:?}: {is:?} for {hand:?}");
                if (goals(&m)[1] - numbers(&m)[1]) * hand.cy <= 0.0 {
                    assert!((is.cy - hand.cy).abs() <= 0.02 * hand.cy.abs() + 2.0, "{tile:?}: thrown away from its place it keeps all of it: {is:?} for {hand:?}");
                }
                let (from, to) = (numbers(&m), goals(&m));
                // (its own speed and its spring's together: no number goes faster than that)
                let most: Vec<f32> = [m.cx, m.cy, m.w, m.h].iter().map(|p| (p.v.abs() + p.d.abs() * p.w / core::f32::consts::E) / 60.0 + 0.1).collect();
                let mut prev = from;
                let mut t = at;
                let mut n = 0;
                loop {
                    t += PERIOD;
                    n += 1;
                    let done = m.advance(t);
                    for (i, x) in numbers(&m).into_iter().enumerate() {
                        assert!((x - to[i]) * (from[i] - to[i]).signum() >= -1e-3, "{tile:?}, {steps} by {dy}: number {i} passed its place: {x} for {}", to[i]);
                    }
                    let is = numbers(&m);
                    assert!((0..4).all(|i| (is[i] - prev[i]).abs() <= most[i]), "{tile:?}: a jump: {prev:?} then {is:?}, at most {most:?}");
                    prev = is;
                    if done {
                        break;
                    }
                }
                assert!(m.landed() && n <= 26, "{tile:?}: {n} frames");
                assert_eq!(edges(&m.look()), [tile.x, tile.y, tile.x + tile.w, tile.y + tile.h].map(|v| v as f32), "{tile:?}: it lands in its sign");
            }
        }
    }

    #[test]
    fn a_cancelled_swipe_goes_back_without_a_jump_or_a_swing() {
        for tile in all_tiles() {
            // up, then back down before the finger lifts
            let mut m = Motion::opened(1, tile, 0);
            m.grab(360, 1590, 0);
            let (mut was, mut last) = (m.look(), 0.0);
            let ys = [1560, 1480, 1380, 1300, 1340, 1420, 1500];
            for (k, y) in ys.iter().enumerate() {
                let t = PERIOD * (k as u64 + 1);
                m.moved(360, *y, t);
                m.advance(t);
                last = step(&was, &m.look());
                was = m.look();
            }
            let at = PERIOD * ys.len() as u64 + 3 * MS;
            assert!(!m.release(at) && m.went_back());
            let fr = frames(&mut m, at);
            assert!(step(&was, &fr[0]) <= last + 6.0, "{tile:?}: {was:?} then {:?} (the finger's step {last})", fr[0]);
            assert!(fr.windows(2).all(|w| w[1].w() >= w[0].w() - 1e-3 && w[1].w() <= W as f32 + 1e-3), "{tile:?}: straight back: {fr:?}");
            assert!(fr.len() <= 22 && m.shows_app(), "{tile:?}: {} frames", fr.len());
        }
        // held still, then let go short: back as well
        let mut m = opened();
        m.grab(359, 1590, 0);
        m.moved(359, 1500, 20 * MS);
        assert_eq!(m.touch(359, 1500, false, 220 * MS), Edge::Let { home: false });
        assert!(!m.home);
        frames(&mut m, 220 * MS);
        assert!(m.shows_app());
    }

    /// Keys stand in the strip too (the model's in the agent's field, 1484 to 1556). A thumb that presses one and rolls up a little presses it: the
    /// application hears of a tap, and stays where it is. From the glass's very edge the same way is the gesture.
    #[test]
    fn a_key_in_the_strip_is_pressed_by_a_thumb_that_rolls() {
        for y0 in [1490, 1520, 1550] {
            for rolls in [0, 4, 9, 16, 20, 26, 34] {
                for ms in [60u64, 140, 240] {
                    let mut m = opened();
                    m.grab(300, y0, 0);
                    let (mut heard, steps) = (None, ms / 8);
                    for k in 1..=steps {
                        let y = y0 - (rolls as u64 * k / steps) as i32;
                        if let Some(at) = m.press_due(k * 8 * MS) {
                            heard = Some(at.0);
                            break;
                        }
                        let edge = m.moved(300, y, k * 8 * MS);
                        assert!(matches!(edge, Edge::Kept | Edge::Began), "{y0} {rolls} {ms}: {edge:?}");
                    }
                    let tap = match m.touch(300, y0 - rolls, false, ms * MS + 4 * MS) {
                        Edge::Hand { origin } => Some(origin),
                        Edge::Let { home } => {
                            assert!(!home, "{y0}: rolled {rolls} in {ms} ms it is no swipe Home");
                            m.decided.and_then(|d| d.tap)
                        }
                        _ => heard,
                    };
                    assert_eq!(tap, Some((300, y0)), "{y0}: rolled {rolls} in {ms} ms");
                }
            }
        }
        // a swipe is one from there as well, once it goes further
        for y0 in [1490, 1520, 1550, 1598] {
            let mut m = opened();
            m.grab(300, y0, 0);
            let began = (1..=12).filter(|k| m.moved(300, y0 - 12 * k, *k as u64 * 8 * MS) == Edge::Began).count();
            assert_eq!((began, m.touch(300, y0 - 144, false, 100 * MS)), (1, Edge::Let { home: true }), "from {y0}");
            assert_eq!(m.decided.unwrap().tap, None);
        }
        // and at the very edge 4 px are enough to be it, 43 to go Home
        let mut m = opened();
        m.grab(300, 1590, 0);
        assert_eq!(m.moved(300, 1582, 8 * MS), Edge::Began);
        (1..=5).for_each(|k| {
            m.moved(300, 1582 - 7 * k, (8 + 8 * k as u64) * MS);
        });
        assert_eq!(m.touch(300, 1547, false, 50 * MS), Edge::Let { home: true });
    }

    #[test]
    fn an_opening_caught_by_the_edge_is_held_from_where_it_is_and_goes_home() {
        for tile in all_tiles() {
            let mut m = on_home(Motion::opening(1, tile, 0));
            m.surface(true);
            let mut was = m.look();
            let mut last = 0.0;
            for k in 1..=5u64 {
                m.advance(k * PERIOD);
                last = step(&was, &m.look());
                was = m.look();
            }
            // a finger comes down in the strip and goes up: the window is caught where it is
            let t = 5 * PERIOD + 2 * MS;
            m.grab(360, 1590, t);
            assert_eq!(m.moved(360, 1580, t + 4 * MS), Edge::Began);
            m.advance(6 * PERIOD);
            let first = step(&was, &m.look());
            assert!(first <= last * 1.5 + 3.0, "{tile:?}: the opening stepped {last}, the catch {first}");
            // and it settles under the finger
            let mut t = t + 4 * MS;
            for k in 1..=30 {
                t += 8 * MS;
                m.moved(360, 1580 - k, t);
            }
            m.advance(t);
            assert!((m.look().y1 - (1580 - 30 + 8 + H - 1590) as f32).abs() <= 2.0, "{tile:?}: {}", m.look().y1);
            // thrown up from there: home, into the sign it came out of
            for k in 1..=6 {
                t += 8 * MS;
                m.moved(360, 1550 - k * 40, t);
            }
            assert!(m.release(t + 4 * MS));
            let fr = frames(&mut m, t + 4 * MS);
            assert!(m.landed() && fr[fr.len() - 1].hole.is_none(), "{tile:?}");
        }
        // a tap's opening is not a swipe going back
        let mut m = Motion::opening(1, TILES[1], 0);
        m.surface(true);
        frames(&mut m, 0);
        assert!(!m.went_back() && !m.landed() && m.shows_app());
    }

    #[test]
    fn a_finger_that_comes_down_on_a_window_on_its_way_home_takes_it() {
        // thrown home from the foot; `at` frames later a finger comes down on it
        let flying = |tile: Tile, at: u64| {
            let mut m = on_home(Motion::opened(1, tile, 0));
            let let_go = swipe(&mut m, 10, 30, 8 * MS);
            let mut was = m.look();
            let mut last = 0.0;
            for k in 1..=at {
                m.advance(let_go + k * PERIOD);
                last = step(&was, &m.look());
                was = m.look();
            }
            (m, was, last, let_go + at * PERIOD)
        };
        for tile in TILES {
            for at in [1u64, 3, 5] {
                let (free, was, last, t) = flying(tile, at);
                let middle = (((was.x0 + was.x1) / 2.0) as i32, ((was.y0 + was.y1) / 2.0) as i32);
                let mut m = free;
                assert!(m.take(middle.0, middle.1, t) && m.dragging() && !m.home, "{tile:?}, {at}");
                assert!(step(&was, &m.look()) < 0.05, "from where it is");
                // it comes to rest under the finger, going on a little at the speed it had
                m.advance(t + PERIOD);
                assert!(step(&was, &m.look()) <= last * 1.05 + 1.0, "{tile:?}, {at}: {} after {last}", step(&was, &m.look()));
                (2..=30).for_each(|k| {
                    m.advance(t + k * PERIOD);
                });
                assert!(step(&was, &m.look()) < 1.0, "{tile:?}, {at}: held where it was taken: {was:?} then {:?}", m.look());
                m.dirty = false; // (painted)
                assert!(m.draw_deadline(t + 40 * PERIOD).is_none(), "and no frame is drawn for a finger that rests");
                // moved, it goes along one to one
                let mut moved = m;
                let t2 = t + 40 * PERIOD;
                (1..=20).for_each(|k| {
                    moved.moved(middle.0 + 2 * k, middle.1 - 3 * k, t2 + k as u64 * 8 * MS);
                });
                moved.advance(t2 + 400 * MS);
                let l = moved.look();
                assert!((l.x0 - was.x0 - 40.0).abs() < 1.5 && (l.y0 - was.y0 + 60.0).abs() < 1.5, "{tile:?}: {was:?} then {l:?}");
                // let go there it goes home; drawn down, or let go where it was taken, it opens again
                assert_eq!(moved.touch(0, 0, false, t2 + 500 * MS), Edge::Let { home: true });
                frames(&mut moved, t2 + 500 * MS);
                assert!(moved.landed());
                let mut down = m;
                (1..=20).for_each(|k| {
                    down.moved(middle.0, middle.1 + 3 * k, t2 + k as u64 * 8 * MS);
                });
                assert_eq!(down.touch(0, 0, false, t2 + 500 * MS), Edge::Let { home: false });
                assert_eq!(m.touch(0, 0, false, t2), Edge::Let { home: false });
                let fr = frames(&mut m, t2);
                assert!(edges(&fr[fr.len() - 1]) == FULL && m.shows_app(), "{tile:?}: a tap on it opens it again");
            }
            // on its sign, while the window is still on its way there
            let (mut m, was, _, t) = flying(tile, 1);
            let on = (tile.x + 20, tile.y.max(0) + 60);
            assert!(m.take(on.0, on.1, t) && step(&was, &m.look()) < 0.05, "{tile:?}: its sign is the same");
        }
        // another sign is Home's, and so is this one once the window is as good as it; an opening is not taken
        let (mut m, _, _, t) = flying(TILES[1], 5);
        assert!(!m.take(700, 100, t) && m.home && !m.has_contact());
        let (mut m, l, _, t) = flying(TILES[1], 14);
        assert!(l.sign == 256 && !m.take(TILES[1].x + 100, TILES[1].y + 100, t) && m.home);
        let mut m = on_home(Motion::opening(1, TILES[1], 0));
        m.advance(3 * PERIOD);
        assert!(!m.take(200, 900, 3 * PERIOD));
    }

    #[test]
    fn a_window_whose_application_has_not_drawn_is_held_and_goes_home_as_any() {
        // opened, whole, and no page yet for two seconds: the finger moves its ground at once
        let mut m = on_home(Motion::opening(1, TILES[1], 0));
        for k in 1..=120u64 {
            m.surface(false);
            assert!(!m.advance(k * PERIOD), "it waits whole");
        }
        let (mut t, mut warm) = (120 * PERIOD, on_home(Motion::opened(1, TILES[1], 120 * PERIOD)));
        for m in [&mut m, &mut warm] {
            m.grab(360, 1590, t);
        }
        for k in 1..=20 {
            t += 8 * MS;
            for m in [&mut m, &mut warm] {
                m.moved(360, 1590 - 20 * k, t);
                m.surface(m.look().page > 0 || k > 30);
                m.advance(t);
            }
            assert_eq!(edges(&m.look()), edges(&warm.look()), "move {k}: as one that has drawn");
            assert_eq!(m.look().page, 0);
        }
        assert!(m.release(t + 4 * MS));
        frames(&mut m, t + 4 * MS);
        assert!(m.landed());
    }

    // ---- up into the top edge

    fn up() -> Motion {
        Motion { paper: 0xff00_0000, ..Motion::upward(1, 0) }
    }
    /// How far down it hangs in every tenth column.
    fn line(l: &Look) -> Vec<f32> {
        let c = l.curtain.expect("a curtain");
        (0..=W / 10).map(|k| c.deep((k * 10) as f32)).collect()
    }
    /// The furthest any column of it went.
    fn goes(a: &Look, b: &Look) -> f32 {
        line(a).iter().zip(line(b)).map(|(p, q)| (p - q).abs()).fold(0.0, f32::max)
    }

    /// It begins as the whole page, its lower corners come free first, and after 260 points of the finger's way its tip is right under
    /// that and stays there: no jump at the start, and nothing that comes behind.
    #[test]
    fn a_curtain_begins_whole_and_comes_under_the_finger() {
        for x in [40, 300, 690] {
            let mut m = up();
            m.surface(true);
            m.grab(x, 1590, 0);
            m.advance(MS);
            assert!(m.shows_app(), "undecided, it is the page itself");
            assert_eq!(m.moved(x, 1580, 4 * MS), Edge::Began);
            m.advance(4 * MS);
            // (the slop is taken off)
            assert!((m.look().curtain.unwrap().tip - WHOLE).abs() < 3.0, "{x}: {:?}", m.look().curtain);
            let (mut was, mut t) = (m.look(), 4 * MS);
            for y in (60..1578).rev().step_by(6) {
                t += 40 * MS;
                m.moved(x, y, t);
                m.advance(t);
                let (l, c, way) = (m.look(), m.look().curtain.unwrap(), 1582 - y);
                // (a finger this slow is where it was last seen)
                assert!(c.tip >= y as f32 - 1.0, "{x}: it is past the finger at {y}: {}", c.tip);
                assert!(way < CATCHES as i32 || c.tip - (y as f32) < 1.5, "{x}: {} for the finger at {y}", c.tip);
                assert!((c.middle() - 360.0).abs() <= 48.0, "it leans to it, no more");
                // no part of it goes back, and none much faster than the finger, also while it catches up
                assert!(line(&was).iter().zip(line(&l)).all(|(a, b)| a - b > -0.05 && a - b < 11.0), "{x}, {y}: {}", goes(&was, &l));
                assert_eq!((l.hole, l.sign, l.gap), (None, 0, 0), "over a Home with every sign of it");
                assert!((l.veil - veiled(c.tip / WHOLE)).abs() < 1e-3 && l.veil <= was.veil, "which comes back as far as the hand has it up");
                was = l;
            }
            // drawn down again, past where it began, it is the page
            for y in (60..1600).step_by(20).chain([1599]) {
                t += 8 * MS;
                assert_eq!(m.moved(x, y, t), Edge::Kept);
            }
            m.advance(t + 400 * MS);
            assert!(m.look().curtain.unwrap().whole());
        }
    }

    /// The frames in which there is less of it to see than twelve points, or less of the page to come than that: it goes in, and comes, at a pace.
    fn creeps(fr: &[Look]) -> usize {
        fr.iter().filter(|l| { let c = l.curtain.unwrap(); (0.5..24.0).contains(&c.tip) || !c.whole() && WHOLE - c.tip < 24.0 }).count()
    }

    #[test]
    fn let_go_it_is_in_the_edge_in_a_third_of_a_second_and_does_not_creep() {
        for (steps, dy, dt) in [(4u64, 60, 12 * MS), (20, 14, 16 * MS), (40, 12, 30 * MS), (10, 30, 8 * MS), (6, 90, 8 * MS), (60, 22, 16 * MS)] {
            let mut m = up();
            m.surface(true);
            m.grab(500, 1590, 0);
            (1..=steps).for_each(|k| {
                m.moved(500 + k as i32, 1590 - k as i32 * dy, k * dt);
            });
            let at = steps * dt + 4 * MS;
            m.advance(at);
            let (was, held) = (m.look(), m.hold.unwrap());
            assert!(m.release(at) && goes(&was, &m.look()) < 0.05, "from where it was");
            let hand = held.speed(at, (m.decided.unwrap().vx, m.decided.unwrap().vy)).cy;
            assert!((m.speed().cy - hand).abs() < 1.0, "at the hand's speed: {} for {hand}", m.speed().cy);
            let fr = frames(&mut m, at);
            assert!(m.landed() && fr.len() <= 25, "{steps} by {dy}: {} frames", fr.len());
            let mut was = was;
            for l in &fr {
                // every column of it only up, and none of it further than the glass is high in six pictures
                assert!(line(&was).iter().zip(line(l)).all(|(a, b)| a - b > -0.05 && a - b < 270.0), "{steps} by {dy}: {:?}", l.curtain);
                assert!(l.veil <= was.veil && l.page <= was.page, "{steps} by {dy}");
                was = *l;
            }
            let end = fr[fr.len() - 1];
            assert_eq!((end.curtain.unwrap().tip, end.page, end.line, end.veil, end.hole), (0.0, 0, 0, 0.0, None), "nothing of it is left");
            assert!(creeps(&fr) <= 2, "{steps} by {dy}: a line of it stays along the edge: {:?}", fr.iter().map(|l| l.curtain.unwrap().tip).collect::<Vec<_>>());
        }
    }

    #[test]
    fn without_a_finger_it_goes_up_from_rest() {
        let mut m = up();
        m.surface(true);
        assert!(m.look().curtain.unwrap().whole() && m.shows_app(), "at rest it is all of the glass");
        let mut was = m.look();
        m.retarget(true, false, 0);
        assert!(goes(&was, &m.look()) < 0.05, "from where it stands");
        let fr = frames(&mut m, 0);
        for l in &fr {
            assert!(goes(&was, l) < 200.0 && line(&was).iter().zip(line(l)).all(|(a, b)| a - b > -0.05), "{:?}", l.curtain);
            was = *l;
        }
        assert!(m.landed() && fr.len() <= 26 && fr[0].curtain.unwrap().tip > WHOLE - 12.0, "from rest, softly: {:?}", fr[0].curtain);
        assert!(creeps(&fr[4..]) <= 3 && fr[fr.len() - 1].curtain.unwrap().tip == 0.0, "{:?}", fr.iter().map(|l| l.curtain.unwrap().tip).collect::<Vec<_>>());
    }

    #[test]
    fn let_go_too_early_it_comes_down_the_same_way() {
        let mut m = up();
        m.surface(true);
        m.grab(200, 1590, 0);
        (1..=40u64).for_each(|k| {
            m.moved(200, 1590 - 2 * k as i32, k * 20 * MS);
        });
        m.advance(800 * MS);
        let mut was = m.look();
        assert!(!was.curtain.unwrap().whole() && !m.release(804 * MS) && m.went_back());
        let fr = frames(&mut m, 804 * MS);
        for l in &fr {
            // (it was on its way up: it gives by a hair, and turns round)
            assert!(line(&was).iter().zip(line(l)).all(|(a, b)| b - a > -4.0), "only down: {:?}", l.curtain);
            was = *l;
        }
        assert!(m.shows_app() && fr.len() <= 24 && fr[fr.len() - 1].curtain.unwrap().whole(), "the page itself, after {}", fr.len());
    }

    /// Out of the edge it comes the way it goes, backwards: from rest, and it does not creep at the foot of the glass either.
    #[test]
    fn it_comes_down_as_it_goes_up() {
        let mut m = Motion::falling(1, 0);
        m.surface(true);
        let mut was = m.look();
        let fr = frames(&mut m, 0);
        for l in &fr {
            assert!(goes(&was, l) < 200.0 && line(&was).iter().zip(line(l)).all(|(a, b)| b - a > -0.05), "{:?}", l.curtain);
            was = *l;
        }
        assert!(m.shows_app() && fr.len() <= 26 && fr[0].curtain.unwrap().tip < 12.0 && creeps(&fr[2..]) <= 3, "{:?}", fr.iter().map(|l| l.curtain.unwrap().tip).collect::<Vec<_>>());
    }

    #[test]
    fn a_curtain_is_caught_and_turned_round_like_any_window() {
        // it falls out of the edge; a finger at the foot takes it on its way, and throws it up again
        let mut m = Motion::falling(1, 0);
        m.surface(true);
        let mut last = 0.0;
        for k in 1..=5u64 {
            let was = m.look();
            m.advance(k * PERIOD);
            last = goes(&was, &m.look());
        }
        let (t, was) = (5 * PERIOD, m.look());
        m.grab(360, 1590, t);
        assert_eq!(m.moved(360, 1580, t + 4 * MS), Edge::Began);
        m.advance(6 * PERIOD);
        assert!(goes(&was, &m.look()) <= last * 1.5 + 3.0, "{last}, then {}", goes(&was, &m.look()));
        m.advance(60 * PERIOD);
        assert!((m.look().curtain.unwrap().tip - WHOLE).abs() < 3.0, "it comes to where that finger has it: {:?}", m.look().curtain);
        (1..=6).for_each(|k| {
            m.moved(360, 1580 - 40 * k, 60 * PERIOD + k as u64 * 8 * MS);
        });
        assert!(m.release(60 * PERIOD + 52 * MS));
        // thrown up, a finger comes down on it: it is taken from where it is, and moves with that
        let from = 60 * PERIOD + 52 * MS;
        (1..=4).for_each(|k| {
            m.advance(from + k * PERIOD);
        });
        let (t, was) = (from + 4 * PERIOD, m.look());
        let tip = was.curtain.unwrap().tip;
        assert!(tip > 300.0 && tip < H as f32 - 60.0, "{tip}");
        let mut beside = m;
        assert!(!beside.take(360, tip as i32 + 40, t) && beside.home, "under it the finger is Home's");
        assert!(m.take(360, tip as i32 / 2, t) && !m.home && goes(&was, &m.look()) < 0.1);
        m.advance(t + 60 * PERIOD);
        let held = m.look().curtain.unwrap().tip;
        assert!((held - tip).abs() < 1.0, "it stays where it was taken: {held} for {tip}");
        m.moved(360, tip as i32 / 2 + 100, t + 61 * PERIOD);
        m.advance(t + 80 * PERIOD);
        assert!((m.look().curtain.unwrap().tip - held - 100.0).abs() < 1.0, "one to one");
        assert_eq!(m.touch(0, 0, false, t + 81 * PERIOD), Edge::Let { home: false });
        frames(&mut m, t + 81 * PERIOD);
        assert!(m.shows_app());
        // turned round by a tap on what it is of, at any moment: no jump, its speed goes on, and it arrives
        for at in [1u64, 3, 6, 10, 14] {
            for home in [true, false] {
                let mut m = if home { let mut m = up(); m.surface(true); m.retarget(true, false, 0); m } else { let mut m = Motion::falling(1, 0); m.surface(true); m };
                (1..=at).for_each(|k| {
                    m.advance(k * PERIOD);
                });
                let (was, v) = (m.look(), m.speed().cy);
                m.retarget(!home, false, at * PERIOD);
                assert!(goes(&was, &m.look()) < 0.1 && (m.speed().cy - v).abs() < 0.01 * v.abs() + 1.0, "{at} {home}");
                let fr = frames(&mut m, at * PERIOD);
                let end = fr[fr.len() - 1].curtain.unwrap();
                assert!(fr.len() <= 38 && if home { end.whole() } else { end.tip == 0.0 }, "{at} {home}: {}", fr.len());
            }
        }
        // the sign Home may have for it is not where it goes
        let mut m = up();
        m.sign_at(Some(TILES[1]));
        assert!(!m.at_home && m.look().hole.is_none());
    }

    /// At speed it is more of a tongue, softly: that never steps, and there is nothing of it at rest.
    #[test]
    fn at_speed_it_is_more_of_a_tongue() {
        let mut m = up();
        m.surface(true);
        m.retarget(true, false, 0);
        let more: Vec<f32> = frames(&mut m, 0).iter().map(|l| l.curtain.unwrap().more).collect();
        assert!(more.iter().fold(0.0f32, |a, b| a.max(*b)) > 6.0 && more.iter().all(|m| *m < 20.0), "{more:?}");
        assert!(more[0] < 3.0 && more.windows(2).all(|w| (w[1] - w[0]).abs() < 3.0), "{more:?}");
        let mut still = up();
        still.advance(500 * MS);
        assert_eq!(still.look().curtain.unwrap().more, 0.0);
    }

    // ---- when its frames are drawn

    #[test]
    fn frames_are_read_on_the_panels_grid_however_late_the_loop_wakes() {
        let (budget, least, vsync) = (PERIOD / 2, PERIOD / 4, 3 * MS);
        let (mut steady, mut jittery) = (Motion::opening(1, TILES[4], MS), Motion::opening(1, TILES[4], MS));
        // woken up to 4 ms late (poll_runtime, the touches, the band before motion_tick)
        let jitter = [0u64, 3_100_000, 700_000, 3_900_000, 1_200_000, 2_400_000, 0, 4_000_000];
        let mut shown = Vec::new();
        for k in 0..18usize {
            let due = |m: &Motion| m.draw_deadline(MS).unwrap();
            let (a, b) = (due(&steady), due(&jittery));
            let at_a = steady.frame_at(a, PERIOD, least, Some(vsync));
            let at_b = jittery.frame_at(b + jitter[k % jitter.len()], PERIOD, least, Some(vsync + 7 * PERIOD));
            assert_eq!(at_a, at_b, "frame {k}: the same refresh");
            assert_eq!((at_a - vsync) % PERIOD, 0, "on the panel's refreshes");
            steady.advance(at_a);
            jittery.advance(at_b);
            assert_eq!(steady.look(), jittery.look(), "frame {k}: the same place");
            steady.painted(at_a, PERIOD, budget);
            jittery.painted(at_b, PERIOD, budget);
            shown.push(at_a);
        }
        assert!(shown.windows(2).all(|w| w[1] - w[0] == PERIOD), "an even period apart: {shown:?}");
        let last = shown[shown.len() - 1];
        // the next frame is drawn the budget before the refresh after it
        assert_eq!(steady.draw_deadline(0), Some(last + PERIOD - budget));
        // a frame the loop reaches too late for its refresh is read at the next, still on the grid
        assert_eq!(steady.frame_at(last + PERIOD - least + 1, PERIOD, least, None), last + 2 * PERIOD);
        // Display held the buffer: tried again a millisecond later, for the same refresh
        steady.retry_at(last + PERIOD - budget);
        assert_eq!(steady.draw_deadline(0), Some(last + PERIOD - budget + MS));
        assert_eq!(steady.frame_at(last + PERIOD - budget + MS, PERIOD, least, None), last + PERIOD);
        // the first frame of an open already moves: it is read at the refresh it is shown on
        let mut m = Motion::opening(1, TILES[4], 10 * MS);
        let at = m.frame_at(10 * MS, PERIOD, least, Some(vsync));
        assert!(at >= 10 * MS + least && at < 10 * MS + least + PERIOD);
        m.advance(at);
        assert!(m.look().w() > TILES[4].w as f32);
        // an app standing whole needs no frame (a finger resting in the strip): only its press
        let mut m = opened();
        assert_eq!(m.draw_deadline(0), None);
        m.grab(300, 1580, 5 * MS);
        assert_eq!(m.draw_deadline(6 * MS), Some(5 * MS + PENDING_MAX));
    }

    #[test]
    fn the_movement_after_a_release_keeps_a_frame_a_refresh() {
        let mut m = Motion::opened(1, TILES[4], 0);
        m.grab(360, 1590, 0);
        // the drag draws on its own grid, from its first frame
        m.moved(360, 1500, 3 * MS);
        let first = m.frame_at(3 * MS, PERIOD, PERIOD / 8, None);
        m.advance(first);
        m.painted(first, PERIOD, PERIOD / 2);
        // let go 87 ms later, at no particular point of that grid
        m.release(90_300_000);
        let due = m.draw_deadline(90_300_000).unwrap();
        assert_eq!(due, 90_300_000, "drawn at once");
        let at = m.frame_at(due, PERIOD, PERIOD / 8, None);
        assert!(at - due <= PERIOD / 8 + 1, "read where it is shown: {}", at - due);
        m.advance(at);
        m.painted(at, PERIOD, PERIOD / 2);
        let next = m.frame_at(m.draw_deadline(0).unwrap(), PERIOD, PERIOD / 8, None);
        assert_eq!(next - at, PERIOD, "a refresh apart");
    }

    #[test]
    fn a_frame_that_takes_most_of_a_refresh_still_makes_every_one() {
        // the runtime's loop with two surfaces (moving.rs `motion_tick`): a frame is begun when it is
        // due and the other surface is free, which it is once the last one shows; it takes its `cost`, the
        // first `first`, and Display 2 ms more to have it ready for the refresh. The refreshes they are shown
        // on, the first of them begun at any moment of one:
        const SHOWS: u64 = 2 * MS;
        let shown = |first: u64, cost: u64, held: bool, from: u64, pace: &dyn Fn(u64, u64, bool) -> (u64, u64)| -> Vec<u64> {
            let mut m = Motion::opening(1, TILES[1], 0);
            let (mut now, mut free, mut takes, mut out) = (from, 0, 8 * MS, Vec::new());
            for n in 0..12 {
                now = m.draw_deadline(now).unwrap().max(now).max(free) + 200_000;
                let at = m.frame_at(now, PERIOD, pace(PERIOD, takes + SHOWS, held).1, Some(PERIOD));
                takes = if n == 0 { first } else { cost };
                now += takes;
                let done = now + SHOWS;
                let real = if done <= at { at } else { at + (done - at).div_ceil(PERIOD) * PERIOD };
                m.painted(real, PERIOD, pace(PERIOD, takes + SHOWS, held).0);
                free = real;
                out.push(real / PERIOD);
            }
            out
        };
        let every = |s: &[u64]| s.windows(2).all(|w| w[1] - w[0] == 1);
        for from in (0..16).map(|k| k * MS) {
            for cost in [2 * MS, 7 * MS, 8 * MS + 600_000, 11 * MS, 13 * MS] {
                for first in [cost, 11 * MS] {
                    for held in [false, true] {
                        let s = shown(first, cost, held, from, &pace);
                        assert!(every(&s), "{first}, then {cost} ns, under a finger {held}, begun at {from}: {s:?}");
                    }
                }
            }
        }
        let shown = |cost: u64, held: bool, pace: &dyn Fn(u64, u64, bool) -> (u64, u64)| shown(cost, cost, held, 0, pace);
        // (as it was: 12.5 ms ahead, whatever it takes)
        let was = |period: u64, _: u64, _: bool| (period * 3 / 4, period / 4);
        assert!(every(&shown(9 * MS, false, &was)[1..]) && shown(13 * MS, false, &was).windows(2).skip(1).all(|w| w[1] - w[0] == 2));
        // under a finger a cheap frame is begun late, from the finger's newest place
        assert!(pace(PERIOD, 3 * MS, true).0 < pace(PERIOD, 3 * MS, false).0);
        assert!([0, 5 * MS, 40 * MS].iter().all(|&t| [true, false].iter().all(|&h| { let (b, l) = pace(PERIOD, t, h); l < b && b < PERIOD })));
    }

    // ---- the sign on Home

    #[test]
    fn the_sign_home_shows_now_is_the_one_the_app_goes_to() {
        let list = "ground 0xff1b1a1f\n/apps/notes 24 160 672 330\n/apps/music 368 1300 328 160\n/apps/maps 24 -400 328 330\n/apps/bad 1 2 three 4\n";
        let music = Tile::from_home(list, |p| p == "/apps/music").unwrap();
        assert_eq!((music.x, music.y, music.w, music.h), (368, 1300, 328, 160));
        // scrolled away: not off the glass, to the middle
        assert!(Tile::from_home(list, |p| p == "/apps/maps").is_none());
        assert!(Tile::from_home(list, |p| p == "/apps/bad").is_none());
        // Home's last row, 160 of its 332 px to be seen: into it, not into the middle
        assert_eq!(Tile::from_home("/apps/last 364 1440 332 332\n", |_| true), Some(Tile { x: 364, y: 1440, w: 332, h: 332 }));
        assert!(Tile::from_home("/apps/gone 364 1530 332 332\n", |_| true).is_none());
        assert!(Tile::from_home(list, |p| p == "/apps/compass").is_none());
        assert!(Tile::from_home("", |_| true).is_none());
        // Home's ground, from the first line
        assert_eq!(ground_of(list), Some(0xff1b1a1f));
        assert_eq!(ground_of("/apps/notes 24 160 672 330\n"), None);
        assert_eq!(ground_of("ground nothing\n"), None);
    }

    // ---- recognition: what is a swipe, and where it goes

    #[test]
    fn a_batch_of_touches_is_spread_back_at_the_controllers_pace() {
        assert_eq!(report_time(0, 100_000_000, 0, 1), 100_000_000);
        // three reports waiting behind a frame: 4 ms apart, the last now
        let t: Vec<u64> = (0..3).map(|k| report_time(80_000_000, 100_000_000, k, 3)).collect();
        assert_eq!(t, [92_000_000, 96_000_000, 100_000_000]);
        // never before the batch before
        let t: Vec<u64> = (0..4).map(|k| report_time(98_000_000, 100_000_000, k, 4)).collect();
        assert!(t[0] > 98_000_000 && t.windows(2).all(|w| w[0] < w[1]) && t[3] == 100_000_000, "{t:?}");
        // a finger going up 3750 px a second, reported every 4 ms, read three at a time every
        // 12 ms (the loop drawing meanwhile): its speed is the finger's, not a third more
        let speed = |spread: bool| {
            let mut m = opened();
            m.grab(360, 1590, 0);
            let mut y = 1590;
            for batch in 1..=6u64 {
                let now = batch * 12_000_000;
                for k in 0..3 {
                    y -= 15;
                    m.moved(360, y, if spread { report_time(now - 12_000_000, now, k, 3) } else { now });
                }
            }
            m.contact.unwrap().velocity(None).1
        };
        assert!((speed(true) + 3750.0).abs() < 50.0, "{}", speed(true));
        // (read with one time for all, a speed from two of them was a third off; the line through
        // all of them in the window is not fooled, but each report keeps its own time all the same)
        assert!((speed(false) + 3750.0).abs() < 100.0, "(read at once: {})", speed(false));
    }

    #[test]
    fn every_report_waiting_is_taken_in_one_pass_four_ms_apart() {
        // ten reports behind a long frame, the lift the last: Display gives six at a time (one
        // slot kept for a band press): both batches in one pass, in order, at the controller's pace
        let ring: Vec<(i32, i32, bool)> = (0..10).map(|k| (360, 1590 - 20 * k, k < 9)).collect();
        let mut at = 0;
        let mut calls = 0;
        let mut samples = Vec::new();
        let mut got = [(0, 0, false); 48];
        let (n, all) = drain_reports(6, &mut got, |sample| {
            calls += 1;
            samples.push(sample);
            let mut out = [(0, 0, false); 6];
            let n = (ring.len() - at).min(5);
            out[..n].copy_from_slice(&ring[at..at + n]);
            at += n;
            (out, n)
        });
        assert!(all && n == 10 && calls == 3, "{calls} {n}");
        assert_eq!(samples, [true, false, false], "the controller sampled once");
        assert!(got[..n].iter().zip(&ring).all(|(g, r)| g == r), "in order");
        // one run, spread back from when the last batch was taken (the batch before at 50 ms)
        let times: Vec<u64> = (0..n).map(|k| report_time(50 * MS, 100 * MS, k, n)).collect();
        assert!(times.windows(2).all(|w| w[1] - w[0] == REPORT_GAP) && times[9] == 100 * MS, "{times:?}");
    }

    #[test]
    fn crossing_the_hysteresis_sideways_refuses_the_gesture() {
        // (was crossing_slop_horizontally_refuses_the_gesture: 18 px across is now still
        // undecided, as a thumb rolling before it rises; past 20 px flat it is the app's)
        let mut m = opened();
        m.grab(359, 1580, 0);
        assert_eq!(m.moved(377, 1578, 10_000_000), Edge::Kept, "18 px across: still undecided");
        assert_eq!(m.moved(382, 1578, 14_000_000), Edge::Hand { origin: (359, 1580) });
        assert!(!m.has_contact() && m.shows_app() && !m.home);
        // a rolled thumb, 18 px across and then up at 70 degrees from straight up: the gesture
        let mut m = opened();
        m.grab(359, 1580, 0);
        m.moved(377, 1578, 10_000_000);
        assert_eq!(m.moved(392, 1572, 14_000_000), Edge::Began, "within the edge angle window");
    }

    #[test]
    fn a_tap_in_the_edge_strip_is_the_apps() {
        // a key in the keyboard's bottom padding: down and up without leaving the slop
        let mut m = opened();
        m.grab(300, 1580, 0);
        assert_eq!(m.moved(302, 1582, 8_000_000), Edge::Kept);
        assert_eq!(m.pending_origin(), Some((300, 1580)));
        assert_eq!(m.touch(302, 1582, false, 16_000_000), Edge::Hand { origin: (300, 1580) });
        assert!(!m.has_contact() && !m.home && m.shows_app());
    }

    #[test]
    fn a_finger_resting_in_the_strip_is_a_press() {
        let mut m = opened();
        m.grab(300, 1580, 10 * MS);
        m.moved(302, 1582, 50 * MS);
        assert_eq!(m.press_due(10 * MS + PENDING_MAX - 1), None);
        assert_eq!(m.press_due(10 * MS + PENDING_MAX), Some(((300, 1580), (302, 1582))));
        assert!(!m.has_contact() && m.shows_app());
        // above the strip, in the margin: a press as soon as no flick came
        let mut m = opened();
        m.grab(300, H - EDGE - 10, 0);
        assert_eq!(m.press_due(MARGIN_WAIT), Some(((300, H - EDGE - 10), (300, H - EDGE - 10))));
    }

    #[test]
    fn a_drag_sideways_or_down_from_the_edge_is_the_apps() {
        for (x, y) in [(330, 1575), (300, 1595)] {
            let mut m = opened();
            m.grab(300, 1570, 0);
            assert_eq!(m.moved(x, y, 16_000_000), Edge::Hand { origin: (300, 1570) });
            assert!(!m.dragging() && !m.has_contact() && m.shows_app());
        }
        // up is the Home gesture, and it is not let go
        let mut m = opened();
        m.grab(300, 1580, 0);
        assert_eq!(m.moved(300, 1560, 16_000_000), Edge::Began);
        assert!(m.dragging() && !m.shows_app());
    }

    #[test]
    fn a_short_flick_up_closes_and_a_slow_short_drag_does_not() {
        // 60 px up in 80 ms (750 px a second): closes
        let mut m = opened();
        m.grab(360, 1590, 0);
        for k in 1..=8u64 {
            m.moved(360, 1590 - (k as i32) * 8, k * 10_000_000);
        }
        m.release(80_000_000);
        assert!(m.home, "a flick closes");
        // 40 px up over a second: goes back
        let mut m = opened();
        m.grab(360, 1590, 0);
        for k in 1..=20u64 {
            m.moved(360, 1590 - (k as i32) * 2, k * 50_000_000);
        }
        m.release(1_000_000_000);
        assert!(!m.home, "a slow short drag goes back");
    }

    #[test]
    fn the_scale_curve_is_springboards() {
        // rise in points, scale: SpringBoard's own table
        for (pt, s) in [(0.0f32, 1.0f32), (80.0, 0.857), (160.0, 0.714), (280.0, 0.5), (360.0, 0.378), (440.0, 0.319), (600.0, 0.258)] {
            let got = scale_for(pt * 2.0 / TRAVEL);
            assert!((got - s).abs() < 0.002, "{pt} pt: {got} for {s}");
        }
        // pushed down it grows only a little
        assert!(scale_for(-0.5) < 1.05 && scale_for(-0.5) > 1.0);
        // and the curve undone gives the progress back
        for k in 0..=100 {
            let p = -0.3 + k as f32 * 0.012;
            assert!((progress_for(scale_for(p)) - p.min(1.0)).abs() < 2e-3, "{p}");
        }
    }

    #[test]
    fn a_thumbs_swipe_that_slows_before_it_lifts_closes() {
        // 140 logical px in 300 ms, easing out to a stop: closes
        let mut m = opened();
        m.grab(360, 1590, 0);
        for k in 1..=37u64 {
            let f = k as f32 / 37.0;
            let f = 1.0 - (1.0 - f) * (1.0 - f);
            m.moved(360, 1590 - (280.0 * f) as i32, k * 8_000_000);
        }
        m.release(380_000_000);
        assert!(m.home);
        // up, then back down on the way out: stays
        let mut m = opened();
        m.grab(360, 1590, 0);
        for (k, y) in [1560, 1480, 1400, 1380, 1420, 1470].iter().enumerate() {
            m.moved(360, *y, 16_000_000 * (k as u64 + 1));
        }
        m.release(110_000_000);
        assert!(!m.home);
    }

    #[test]
    fn a_swipe_can_begin_34_points_above_the_bottom() {
        assert_eq!(EDGE, 112);
    }

    #[test]
    fn the_spring_matches_its_equation_at_every_damping() {
        // against a fine numerical integration of x'' = -w^2 x - 2 z w x'
        for z in [0.8f32, 1.0, 1.1] {
            let s = tokens::Spring { response: 0.4, damping_ratio: z, stiffness: 0.0, damping: 0.0 };
            let w = core::f32::consts::TAU / s.response;
            let (mut x, mut v) = (1.0f64, -3.0f64);
            let dt = 1e-5f64;
            for i in 1..=30_000 {
                let a = -(w as f64).powi(2) * x - 2.0 * z as f64 * w as f64 * v;
                v += a * dt;
                x += v * dt;
                if i % 5_000 == 0 {
                    let (p, q) = spring_at(&s, 1.0, -3.0, i as f32 * dt as f32);
                    assert!((p as f64 - x).abs() < 2e-3 && (q as f64 - v).abs() < 2e-2, "z {z} t {}: {p} {q} vs {x} {v}", i as f64 * dt);
                }
            }
        }
    }

    #[test]
    fn a_report_stamped_before_the_last_never_runs_time_backward() {
        // (a batch spread back from when it was taken can start a hair before the last report of
        // the batch before: the line through them must not read that as a jump in time)
        let mut m = opened();
        m.grab(360, 1590, 0);
        for k in 1..=10u64 {
            m.moved(360, 1590 - 12 * k as i32, k * 4 * MS);
        }
        // the newest report stamped 0.3 ms before the one before it
        m.moved(360, 1590 - 132, 40 * MS - 300_000);
        let (vx, vy) = m.contact.unwrap().velocity(None);
        assert!(vx.abs() < 1.0 && (vy + 3000.0).abs() < 600.0, "{vx} {vy}");
        assert!(m.release(44 * MS), "a 3000 px a second flick goes home");
        assert!((m.decided.unwrap().vy + 3000.0).abs() < 600.0, "{:?}", m.decided);
    }

    #[test]
    fn a_lift_display_owes_passes_through_the_drain_in_its_place() {
        // (touch.rs `Report`: x, y, down, cancel; Display says the cancelled lift first)
        let ring = [(360, 1500, false, true), (300, 1590, true, false), (300, 1580, true, false)];
        let mut got = [(0, 0, false, false); 48];
        let mut first = true;
        let (n, all) = drain_reports(6, &mut got, |_| {
            let mut out = [(0, 0, false, false); 6];
            if core::mem::take(&mut first) {
                out[..3].copy_from_slice(&ring);
                (out, 3)
            } else {
                (out, 0)
            }
        });
        assert!(all && n == 3 && got[..3] == ring);
    }

    #[derive(Clone, Copy)]
    struct Finger {
        x0: f32,
        y0: f32,
        /// travel (device px) and duration (ms)
        travel: f32,
        ms: f32,
        /// degrees from straight up
        angle: f32,
        /// 0: steady; 1: easing out to a stop (a thumb that slows)
        shape: u8,
        /// held still this long (ms) before the lift
        hold: f32,
        /// the last report before the lift this many px lower (the finger rolling as it lifts)
        roll: i32,
        /// the first report this late (ms): the finger has moved by then
        late: f32,
        /// the first move after the down, before the swipe (a finger flattening as it lands)
        jitter: (i32, i32),
        /// the reports taken three at a time, every 12 ms, spread back (`report_time`)
        batched: bool,
    }

    const fn finger(travel: f32, ms: f32) -> Finger {
        Finger { x0: 360.0, y0: 1596.0, travel, ms, angle: 0.0, shape: 0, hold: 0.0, roll: 0, late: 0.0, jitter: (0, 0), batched: false }
    }

    fn place(f: &Finger, t: f32) -> (i32, i32) {
        let u = (t / f.ms).clamp(0.0, 1.0);
        let k = if f.shape == 1 { 1.0 - (1.0 - u) * (1.0 - u) } else { u };
        let d = f.travel * k;
        let a = f.angle.to_radians();
        (round(f.x0 - d * a.sin()) + f.jitter.0, round(f.y0 - d * a.cos()) + f.jitter.1)
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Out {
        Home,
        Back,
        App,
    }

    /// moving.rs `home_contact`'s order: a down in reach grabs; every report goes through
    /// `touch`; one resting undecided past its time is the app's (motion_tick's `press_due`).
    /// `tile`: None is the agent (its lip, Lip::release). `opening`: the finger lands 100 ms
    /// into a tap's opening.
    fn run(f: &Finger, tile: Option<Tile>, opening: bool) -> Out {
        run_as(f, tile, opening, false)
    }
    /// The same; `up`: it came out of the top edge, and goes back there.
    fn run_as(f: &Finger, tile: Option<Tile>, opening: bool, up: bool) -> Out {
        let t0 = 100 * MS;
        let mut m = match (opening, up) {
            (true, true) => Motion::falling(1, 0),
            (false, true) => Motion::upward(1, 0),
            (true, false) => Motion::opening(1, tile.unwrap_or(Tile::fallback()), 0),
            (false, false) => Motion::opened(1, tile.unwrap_or(Tile::fallback()), 0),
        };
        if opening {
            let mut t = 0;
            while t + PERIOD <= t0 {
                t += PERIOD;
                m.advance(t);
            }
        }
        // the reports: (x, y, down, ms)
        let mut reports = Vec::new();
        let first = place(f, f.late);
        let first = if f.jitter != (0, 0) { (first.0 - f.jitter.0, first.1 - f.jitter.1) } else { first };
        reports.push((first.0, first.1, true, 0.0f32));
        let mut t = f.late;
        if f.jitter != (0, 0) {
            t += 4.0;
            reports.push((first.0 + f.jitter.0, first.1 + f.jitter.1, true, t - f.late));
        }
        let mut last = reports.last().map(|r| (r.0, r.1)).unwrap();
        while t + 4.0 <= f.ms + f.late {
            t += 4.0;
            let (x, y) = place(f, t);
            reports.push((x, y, true, t - f.late));
            last = (x, y);
        }
        if f.roll != 0 {
            t += 4.0;
            reports.push((last.0, last.1 + f.roll, true, t - f.late));
        }
        reports.push((0, 0, false, t + 4.0 + f.hold - f.late));
        // the times they are read at: each at once, or three at a time spread back
        let times: Vec<u64> = if f.batched {
            let n = reports.len();
            let mut out = vec![0u64; n];
            let mut prev = t0;
            for c in (0..n).step_by(3) {
                let end = (c + 3).min(n);
                let now = t0 + ((reports[end - 1].3 * 1e6) as u64).div_ceil(12 * MS) * 12 * MS;
                for k in c..end {
                    out[k] = report_time(prev, now, k - c, end - c);
                }
                prev = now;
            }
            out
        } else {
            reports.iter().map(|r| t0 + (r.3 * 1e6) as u64).collect()
        };
        let (x, y, _, _) = reports[0];
        if y < H - EDGE - MARGIN {
            return Out::App;
        }
        m.grab(x, y, times[0]);
        let mut lip: Option<Lip> = None;
        for (k, &(x, y, down, _)) in reports.iter().enumerate().skip(1) {
            let now = times[k];
            if let Some(l) = lip.as_mut() {
                if down {
                    l.moved(x, y, now);
                    continue;
                }
                return if l.release(now).0 { Out::Home } else { Out::Back };
            }
            if m.press_due(now).is_some() {
                return Out::App;
            }
            match m.touch(x, y, down, now) {
                Edge::Hand { .. } => return Out::App,
                Edge::Began if tile.is_none() => lip = m.lip(),
                Edge::Let { home } | Edge::Jumped { home } => return if home { Out::Home } else { Out::Back },
                _ => {}
            }
        }
        unreachable!("no lift");
    }

    fn every(f: &Finger, want: Out, what: &str) {
        for tile in all_tiles() {
            assert_eq!(run(f, Some(tile), false), want, "{what} on {tile:?}");
        }
        assert_eq!(run(f, None, false), want, "{what} on the agent");
        assert_eq!(run_as(f, Some(Tile::fallback()), false, true), want, "{what} on what goes up");
    }

    #[test]
    fn every_swipe_is_decided_the_same_for_every_app_and_the_agent() {
        // a thumb that slows to a stop: short ones go back, from 64 logical px they go home
        for (travel, ms, want) in [(60.0, 400.0, Out::Back), (100.0, 400.0, Out::Back), (128.0, 500.0, Out::Home), (140.0, 300.0, Out::Home), (200.0, 600.0, Out::Home), (400.0, 800.0, Out::Home), (800.0, 900.0, Out::Home)] {
            every(&Finger { shape: 1, ..finger(travel, ms) }, want, &format!("ease-out {travel}/{ms}"));
        }
        // flicks at a steady speed
        for (travel, ms, want) in [(40.0, 60.0, Out::Back), (60.0, 80.0, Out::Home), (80.0, 50.0, Out::Home), (150.0, 80.0, Out::Home), (300.0, 120.0, Out::Home), (600.0, 150.0, Out::Home)] {
            every(&finger(travel, ms), want, &format!("flick {travel}/{ms}"));
        }
        // slanted (a thumb): within the edge angle window, 77.5 degrees from straight up
        for angle in [30.0, 45.0, 55.0, 62.0, 65.0, 70.0, -70.0] {
            every(&Finger { angle, ..finger(300.0, 120.0) }, Out::Home, &format!("slanted {angle}"));
        }
        every(&Finger { angle: 82.0, ..finger(300.0, 120.0) }, Out::App, "nearly flat");
        // a long swipe with a roll down as the finger lifts
        for roll in [4, 8, 10, 12, 20] {
            every(&Finger { roll, shape: 1, ..finger(400.0, 500.0) }, Out::Home, &format!("lift roll {roll}"));
        }
        // a lift read late (the finger still meanwhile)
        for hold in [20.0, 40.0, 60.0, 200.0] {
            every(&Finger { hold, ..finger(150.0, 80.0) }, Out::Home, &format!("150/80 held {hold}"));
        }
        every(&Finger { hold: 20.0, ..finger(100.0, 60.0) }, Out::Home, "100/60 held 20");
        for hold in [40.0, 60.0, 200.0] {
            every(&Finger { hold, ..finger(100.0, 60.0) }, Out::Back, &format!("100/60 held {hold}"));
        }
        // where it comes down: in the strip; just above it, a flick (carried back into it)
        for y0 in [1599.0, 1560.0, 1500.0, 1489.0, 1480.0] {
            every(&Finger { y0, ..finger(300.0, 120.0) }, Out::Home, &format!("from {y0}"));
        }
        every(&Finger { y0: 1440.0, ..finger(300.0, 120.0) }, Out::App, "from 1440");
        every(&Finger { y0: 1480.0, shape: 1, ..finger(200.0, 600.0) }, Out::App, "a slow one from 1480");
        every(&Finger { y0: 1599.0, late: 8.0, ..finger(600.0, 60.0) }, Out::Home, "first report 8 ms late");
        // a finger flattening as it lands, then up
        for jitter in [(9, 0), (6, 6), (8, 2), (-9, -3), (12, 4), (14, 0), (0, 3)] {
            every(&Finger { jitter, ..finger(300.0, 120.0) }, Out::Home, &format!("landing {jitter:?}"));
        }
        // the reports read three at a time behind long frames
        for (travel, ms, shape, want) in [(150.0, 80.0, 0, Out::Home), (40.0, 60.0, 0, Out::Back), (128.0, 500.0, 1, Out::Home), (60.0, 400.0, 1, Out::Back)] {
            every(&Finger { batched: true, shape, ..finger(travel, ms) }, want, &format!("batched {travel}/{ms}"));
        }
    }

    #[test]
    fn a_swipe_during_an_opening_goes_home() {
        for f in [finger(150.0, 80.0), Finger { shape: 1, ..finger(200.0, 600.0) }] {
            for tile in all_tiles() {
                assert_eq!(run(&f, Some(tile), true), Out::Home, "{tile:?}");
            }
            assert_eq!(run_as(&f, Some(Tile::fallback()), true, true), Out::Home, "one that comes down out of the edge");
        }
    }

    /// Up `up` px in 8 px steps 4 ms apart, then down `down` at 800 px a second, and let go.
    fn up_then_down(up: i32, down: i32) -> (Out, Out) {
        let drive = |agent: bool| {
            let mut m = opened();
            m.grab(360, 1596, 0);
            let (mut t, mut y) = (0u64, 1596);
            let mut lip: Option<Lip> = None;
            let mut feed = |m: &mut Motion, y: i32, t: u64| {
                if let Some(l) = lip.as_mut() {
                    l.moved(360, y, t);
                } else if m.moved(360, y, t) == Edge::Began && agent {
                    lip = m.lip();
                }
            };
            for _ in 0..up / 8 {
                t += 4 * MS;
                y -= 8;
                feed(&mut m, y, t);
            }
            for _ in 0..down / 4 {
                t += 5 * MS;
                y += 4;
                feed(&mut m, y, t);
            }
            let home = match lip {
                Some(mut l) => l.release(t + 4 * MS).0,
                None => m.release(t + 4 * MS),
            };
            if home { Out::Home } else { Out::Back }
        };
        (drive(false), drive(true))
    }

    #[test]
    fn a_finger_that_turns_back_goes_back_unless_it_went_most_of_the_way() {
        assert_eq!(up_then_down(400, 200), (Out::Back, Out::Back));
        assert_eq!(up_then_down(200, 30), (Out::Back, Out::Back));
        assert_eq!(up_then_down(1000, 30), (Out::Home, Out::Home), "past 0.6 of the glass less 50 pt");
        // 65 px in 20 ms
        let mut m = opened();
        m.grab(360, 1596, 0);
        for k in 1..=5u64 {
            m.moved(360, 1596 - k as i32 * 13, k * 4 * MS);
        }
        assert!(m.release(24 * MS));
        // the thresholds: down 541 px a second is no turn back, 543 with as much across is
        let back = |vy: f32, vx: f32| {
            // (risen 560 px, then turned: far enough to go home unless it is coming back down)
            let mut c = Contact::new(360, 1560, 0, false);
            c.moved(360, 1000, 4 * MS);
            for k in 1..=10u64 {
                let t = k * 4 * MS;
                c.moved(360 + (vx * t as f32 * 1e-9) as i32, 1000 + (vy * t as f32 * 1e-9) as i32, 4 * MS + t);
            }
            !decide(&c, 1000, 44 * MS).home
        };
        assert!(!back(500.0, 0.0) && back(600.0, 0.0) && back(600.0, 590.0) && !back(600.0, 700.0));
    }

    #[test]
    fn another_finger_is_a_new_contact_not_a_turn_back() {
        let mut m = opened();
        m.grab(360, 1590, 0);
        for k in 1..=10u64 {
            m.moved(360, 1590 - k as i32 * 30, k * 4 * MS);
        }
        // a palm comes down 300 px lower, 4 ms later: the swipe let go where it was (home: it
        // rose 290 px), and the report is a new contact
        assert_eq!(m.moved(360, 1590, 44 * MS), Edge::Jumped { home: true });
        // a fast finger is no jump: 120 px in 4 ms
        let mut m = opened();
        m.grab(360, 1590, 0);
        m.moved(360, 1570, 4 * MS);
        assert_eq!(m.moved(360, 1450, 8 * MS), Edge::Kept);
    }

    #[test]
    fn the_cable_swipe_on_the_agent_is_read_from_what_reached_it() {
        // the evidence (3 December): two positions 200 ms apart, the lift 1.2 s later: it stood
        // still; 42 px up is short of FAR, back
        let mut m = opened();
        m.grab(360, 1592, 0);
        m.moved(360, 1542, 200 * MS);
        let mut l = m.lip().unwrap();
        let d = l.decision(1400 * MS);
        assert!(!d.home && d.vy == 0.0 && d.rise == 50.0 && d.quiet_ms == 1200, "{d:?}");
        assert!(!l.release(1400 * MS).0);
        // all 21 of its steps seen, 60 ms apart: home
        let mut m = opened();
        m.grab(360, 1592, 0);
        let mut lip: Option<Lip> = None;
        for k in 1..=20u64 {
            let y = 1592 - round(k as f32 * 49.6);
            match lip.as_mut() {
                Some(l) => {
                    l.moved(360, y, k * 60 * MS);
                }
                None => {
                    m.moved(360, y, k * 60 * MS);
                    lip = m.lip();
                }
            }
        }
        assert!(lip.unwrap().release(21 * 60 * MS).0);
    }

    #[test]
    fn the_fingers_speed_is_its_own() {
        // 150 px in 80 ms, the lift 4 ms after the last move: 1875 px a second within a tenth
        let mut c = Contact::new(360, 1596, 0, false);
        for k in 1..=20u64 {
            c.moved(360, 1596 - round(k as f32 * 7.5), k * 4 * MS);
        }
        let (_, vy) = c.velocity(Some(84 * MS));
        assert!((vy + 1875.0).abs() < 187.5, "{vy}");
        // at 45 degrees x as much as y
        let mut c = Contact::new(360, 1596, 0, false);
        for k in 1..=20u64 {
            c.moved(360 - k as i32 * 6, 1596 - k as i32 * 6, k * 4 * MS);
        }
        let (vx, vy) = c.velocity(None);
        assert!((vx - vy).abs() < 0.05 * vy.abs(), "{vx} {vy}");
        // one report 6 px off does not change much
        let mut c = Contact::new(360, 1596, 0, false);
        for k in 1..=20u64 {
            c.moved(360, 1596 - k as i32 * 12 + if k == 17 { 6 } else { 0 }, k * 4 * MS);
        }
        assert!((c.velocity(None).1 + 3000.0).abs() < 300.0, "{:?}", c.velocity(None));
    }

    #[test]
    fn a_contact_the_system_ended_is_no_ones_until_the_lift() {
        let mut swallow = false;
        assert!(!swallowed(&mut swallow, true), "nothing to swallow");
        swallow = true;
        // (the agent's lip refused at recognition: ten more moves and the lift reach no one)
        for _ in 0..10 {
            assert!(swallowed(&mut swallow, true));
        }
        assert!(swallowed(&mut swallow, false));
        assert!(!swallow && !swallowed(&mut swallow, true), "the next contact is a new one");
        // a held window whose lift was lost goes back to its app, never home
        let mut m = opened();
        m.grab(360, 1590, 0);
        for k in 1..=10u64 {
            m.moved(360, 1590 - k as i32 * 40, k * 4 * MS);
        }
        m.cancel(44 * MS);
        assert!(!m.has_contact() && !m.home);
        frames(&mut m, 44 * MS);
        assert!(m.shows_app());
    }

    #[test]
    fn the_agents_lip_follows_the_finger_from_where_the_drag_began() {
        let mut m = opened();
        m.grab(360, 1580, 0);
        assert!(m.lip().is_none(), "not a drag yet");
        // up past the slop (8): the Home gesture, and the lip's way counts from the slop on
        m.moved(361, 1570, 8_000_000);
        let mut lip = m.lip().expect("a drag up");
        assert!((lip.way() - (-2.0 / LIP_SPAN)).abs() < 1e-6, "no jump at the slop: {}", lip.way());
        // one to one: a tenth of the span up is p 0.9 (agent.js 1 + dy / span)
        assert!(lip.moved(361, 1572 - 154, 16_000_000));
        assert!((lip.way() + 0.1).abs() < 1e-6, "{}", lip.way());
        assert!(!lip.moved(361, 1572 - 154, 20_000_000), "the same place is no move");
        // (span: the screen less 30 logical px, in device px)
        assert_eq!(LIP_SPAN, 1540.0);
        // a contact that went sideways is not the lip
        let mut m = opened();
        m.grab(360, 1580, 0);
        m.moved(390, 1578, 8_000_000);
        assert!(m.lip().is_none());
    }

    #[test]
    fn another_finger_on_the_agents_screen_lets_its_swipe_go_as_any_apps() {
        let mut m = opened();
        m.grab(360, 1590, 0);
        m.moved(360, 1580, 4 * MS);
        let mut lip = m.lip().unwrap();
        for k in 1..=20u64 {
            lip.moved(360, 1580 - 12 * k as i32, 4 * MS + k * 4 * MS);
        }
        // a fast finger is no jump (120 px in 4 ms)
        assert_eq!(lip.jumped(360, 1340 - 120, 88 * MS), None);
        // a palm at the other side of the glass, the next report: the swipe let go at its last
        // place by its next report's time, and decided as any app's would be (3000 px a second up)
        let lift = lip.jumped(60, 1500, 90 * MS).unwrap();
        assert!(lift == 88 * MS && lip.last() == (360, 1340));
        assert!(lip.release(lift).0, "a 3000 px a second swipe closes");
    }

    #[test]
    fn the_agents_lip_closes_as_any_app_closes() {
        // (was the_agents_lip_closes_where_the_throw_would_carry_it_short_of_072: 431 px at rest,
        // against 128 for any app; now the same rule decides both)
        let mut m = opened();
        m.grab(360, 1590, 0);
        m.moved(360, 1580, 4 * MS);
        let mut lip = m.lip().unwrap();
        let mut y = 1580;
        for k in 1..=37u64 {
            let f = k as f32 / 37.0;
            let f = 1.0 - (1.0 - f) * (1.0 - f);
            y = 1580 - (280.0 * f) as i32;
            lip.moved(360, y, 4 * MS + k * 8 * MS);
        }
        let _ = y;
        let (closes, v) = lip.release(4 * MS + 300 * MS + 4 * MS);
        assert!(closes, "a 140 pt thumb swipe that slows closes the agent too ({v})");
        // through the finger's own samples: up 20 px every 8 ms (2500 px/s) and let go
        let flick = |hold: u64| {
            let mut m = opened();
            m.grab(360, 1590, 0);
            let mut y = 1590;
            let mut t = 0;
            m.moved(360, y - 10, 4_000_000);
            let mut lip = m.lip().unwrap();
            for _ in 0..12 {
                y -= 20;
                t += 8_000_000;
                lip.moved(360, y, t);
            }
            lip.release(t + hold)
        };
        let (closes, v) = flick(4 * MS);
        assert!(closes, "flicked up: it closes");
        assert!((v - (-2500.0 / LIP_SPAN)).abs() < 0.2, "the hand's speed in p a second: {v}");
        // the same, held still a tenth of a second before it lifts: no throw, but 250 px risen
        let (closes, v) = flick(100_000_000);
        assert!(closes && v.abs() < 1e-3, "{closes} {v}");
        // drawn up, then pushed back down and let go moving down: it goes back with the hand's
        // (downward) speed
        let mut m = opened();
        m.grab(360, 1590, 0);
        m.moved(360, 1580, 4_000_000);
        let mut lip = m.lip().unwrap();
        let (mut y, mut t) = (1580, 4_000_000u64);
        for _ in 0..20 {
            y -= 30;
            t += 8_000_000;
            lip.moved(360, y, t);
        }
        for _ in 0..6 {
            y += 25;
            t += 8_000_000;
            lip.moved(360, y, t);
        }
        let (closes, v) = lip.release(t + 4 * MS);
        assert!(!closes && v > 1.5, "pushed back down: it goes back ({closes} {v})");
        // a move along the edge only is no change of its way (device.rs keeps its sample)
        let mut m = opened();
        m.grab(360, 1590, 0);
        m.moved(360, 1580, 4_000_000);
        let mut lip = m.lip().unwrap();
        assert!(!lip.moved(370, 1580, 8_000_000));
        assert!(lip.moved(370, 1560, 12_000_000));
    }

    #[test]
    fn the_agents_screen_let_go_short_is_known_on_its_way_back() {
        // on the liquid's one law from 0.75 at rest: 1 − 0.25 e^(−x)(1 + x + x²/2), x = 15 t
        let t = Lip::back_after(0.75, 0.0, 0.865).unwrap();
        let at = |t: f32| { let x = GOES_BACK * t; 1.0 - 0.25 * (-x).exp() * (1.0 + x + 0.5 * x * x) };
        assert!(at(t + 2e-4) >= 0.865 && at(t - 0.0012) < 0.865, "{t}");
        assert!((0.15..0.18).contains(&t), "about a sixth of a second: {t}");
        // thrown up it gets there sooner; already there: at once
        assert!(Lip::back_after(0.75, 2.0, 0.865).unwrap() < t);
        assert_eq!(Lip::back_after(0.9, 0.0, 0.865), Some(0.0));
        // thrown down hard it still comes back (critically damped, from below 0.02 it does)
        assert!(Lip::back_after(0.75, -5.0, 0.865).is_some());
    }
}
