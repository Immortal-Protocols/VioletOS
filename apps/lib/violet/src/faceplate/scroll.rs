//! A list that scrolls the way a list on a phone does: one shared physics for every window
//! of rows (Settings, Notes, the Store, Music, Recorder, Icons, Maps' tray).
//!
//! Measured on UIScrollView (iOS 27 simulator probe) and written in closed form, so the motion
//! is the same whatever the frame rate:
//!
//! - **Track.** While the finger is down the list is the finger, one to one, from the point the
//!   touch became a scroll: the slop (10) is taken out, so the list does not jump when it starts.
//!   Past either end it gives like rubber, `f(x) = x·d·c / (d + c·x)` with c 0.55 and d the
//!   window's height (UIKit's, exactly). The finger is tracked in "raw" offset, and the drawn
//!   offset is the rubber band of it, so going back retraces.
//! - **Throw.** Let go moving, the list coasts and slows by UIScrollView's normal deceleration,
//!   0.998 of its speed a millisecond: `x(t) = x0 + v·τ·(1 − e^(−t/τ))`, τ = 0.4995 s.
//! - **Speed.** Read from the touch's own times (`Event::t_us`), not the times the samples were
//!   handled: the last samples resampled every 16.7 ms, weighted 0.6 / 0.35 / 0.05 from the
//!   oldest pair (Flutter's model of iOS); none if the finger was still 40 ms before it lifted;
//!   under 100 pt/s no throw, at most 8000.
//! - **Bounce.** A throw that reaches an end is handed over at the moment it crosses (solved,
//!   not found a frame late) and goes on past it and back on UIKit's own two rates, 0.99 and
//!   0.998·0.99 a millisecond: `s(t) = s0·e^(−k1 t) + u0·(e^(−k1 t) − e^(−k2 t)) / (k2 − k1)`.
//!   It is not a spring and never swings. A list let go past an end comes back the same way,
//!   leaving at full speed.
//! - **Catch.** A finger that comes down on a moving list stops it where it is drawn (no jump,
//!   also mid-bounce): where the last step left it, which is the frame on the glass, not where
//!   the clock says it would be by now; that touch presses nothing (`down` says so).
//! - **A hard start** (`hard_start`, Home's tiles: the top is the way to search). The start is
//!   a stop: no rubber band above it, and a throw that reaches it stops there on the frame it
//!   arrives, still, instead of bouncing out of sight (a hidden bounce kept the list "moving",
//!   so the next touch was a catch that pressed nothing and could not pull search down). The
//!   finger's travel past it is kept (`past_start`), so a drag can hand it on to something
//!   else (Home's pull to search) from exactly where the finger is.
//!
//! Offsets are logical pixels, 0 at the top; `max` is how far the list scrolls at most.
use super::tokens::gesture;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// The rubber band past an end (UIKit 0.55).
const RUBBER: f32 = gesture::RUBBER_BAND;
/// Coasting: τ = −1 / (1000 · ln 0.998) s.
fn tau() -> f32 {
    -1.0 / (1000.0 * gesture::DECELERATION.ln())
}
/// The bounce's two rates (1/s): its offset falls at 0.99 a ms, its speed at 0.99 · 0.998.
fn k1() -> f32 {
    -1000.0 * 0.99f32.ln()
}
fn k2() -> f32 {
    -1000.0 * (0.99f32 * gesture::DECELERATION).ln()
}
/// Below this speed (pt/s) a throw has stopped.
const REST: f32 = 10.0;
/// Slower than this at the lift, no throw (pt/s); faster than the other, held to it.
const MIN_FLING: f32 = 100.0;
const MAX_FLING: f32 = 8000.0;
/// The finger still this long before it lifted: no throw.
const STALE_US: u64 = 40_000;
/// The speed is read from samples 16.7 ms apart.
const STEP_US: f64 = 16_667.0;
/// A bounce is over within a quarter of a point of the end, slower than REST.
const SETTLED: f32 = 0.25;
/// How many of the finger's last samples are kept.
const TRAIL: usize = 20;

/// The touch's time in microseconds: the runtime's own stamp, or, where there is none (an event
/// made in the application, the Mac host), the time it is handled.
pub fn stamp(t_us: u64, now: Instant) -> u64 {
    if t_us != 0 {
        return t_us;
    }
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    let epoch = *EPOCH.get_or_init(|| now - Duration::from_secs(1));
    now.saturating_duration_since(epoch).as_micros() as u64
}

#[derive(Clone, Copy, Debug)]
enum Phase {
    Still,
    /// A finger is down; the touch is not (yet) the list's.
    Pressed,
    /// The list is the finger: raw offset `from` when the finger was at `y`.
    Tracking { y: f32, from: f32 },
    /// Thrown, inside the list: from `x0` at `v` pt/s since `at`.
    Coast { x0: f32, v: f32, at: Instant },
    /// Past an end (`edge`, 0 or max), on the side `side` (+1 below max, −1 above 0): `s` is how
    /// far past it, outward positive, `u` its velocity term (pt/s), since `at`.
    Edge { edge: f32, side: f32, s0: f32, u0: f32, at: Instant },
}

#[derive(Clone, Debug)]
pub struct Scroller {
    /// The offset as drawn at the last `step` (or move).
    offset: f32,
    max: f32,
    view: f32,
    phase: Phase,
    /// The finger's last samples, (µs, y).
    trail: Vec<(u64, f32)>,
    /// Where the finger came down, and the raw offset then.
    down_y: f32,
    down_raw: f32,
    /// A throw handed to the bounce ahead of time: the coast it is until it reaches the end
    /// (from `x0` at `v`, since the instant).
    coast_until: Option<(f32, f32, Instant)>,
    /// The start is a stop (see the module's notes).
    hard_start: bool,
    /// While the finger leads: its raw offset (negative past a hard start).
    raw_now: f32,
}

impl Scroller {
    /// A window `view` high over a list that scrolls `max` at most.
    pub fn new(view: f32, max: f32) -> Self {
        Self { offset: 0.0, max: max.max(0.0), view: view.max(1.0), phase: Phase::Still, trail: Vec::new(), down_y: 0.0, down_raw: 0.0, coast_until: None, hard_start: false, raw_now: 0.0 }
    }

    /// The start is a stop: nothing past it, and a throw ends there (Home's tiles).
    pub fn hard_start(mut self, on: bool) -> Self {
        self.hard_start = on;
        self
    }

    /// How far the finger has gone past a hard start while it leads (logical px, 0 when it
    /// has not): what it would have pulled the list past its top.
    pub fn past_start(&self) -> f32 {
        if self.hard_start && matches!(self.phase, Phase::Tracking { .. }) {
            (-self.raw_now).max(0.0)
        } else {
            0.0
        }
    }

    /// Where the list stands now (as of the last step or move).
    pub fn offset(&self) -> f32 {
        self.offset
    }

    /// Where the list is drawn now: `offset` on the nearest whole device pixel. Everything in
    /// the list then moves by whole device pixels together, frame after frame (a list moved
    /// by the strip that comes into view, Home's tiles, is the same picture as one drawn
    /// whole); the physics keeps the exact offset (diag-perf perf-2/perf-3).
    pub fn shown(&self) -> f32 {
        (self.offset * super::SCALE).round() / super::SCALE
    }

    /// Take hold of something another movement was moving, drawn at `offset` now, with a
    /// finger at `y` (at `t_us`): the list is the finger from here, with no slop and no jump
    /// (inside the rubber band too: the finger's travel there is read back through it). A
    /// pull of Home's that was still opening is caught this way as search's own stretch.
    pub fn grab(&mut self, offset: f32, y: f32, t_us: u64) {
        self.offset = offset;
        self.coast_until = None;
        self.down_y = y;
        self.down_raw = self.raw(offset);
        self.raw_now = self.down_raw;
        self.trail.clear();
        self.trail.push((t_us, y));
        self.phase = Phase::Tracking { y, from: self.down_raw };
    }

    /// The finger leads the list now.
    pub fn tracking(&self) -> bool {
        matches!(self.phase, Phase::Tracking { .. })
    }

    /// How far the list has left its start, 0 to 1 over the first 24 (round 23's measure of
    /// the window's soft edge, which round 27 withdrew: nothing is drawn by it).
    pub fn edge(&self) -> f32 {
        super::window::amount(self.offset)
    }

    /// Put the list somewhere at once (a page opened, its own scroll restored).
    pub fn set(&mut self, offset: f32) {
        self.offset = offset;
        self.raw_now = offset;
        self.phase = Phase::Still;
        self.trail.clear();
        self.coast_until = None;
    }

    /// The list or its window changed size.
    pub fn resize(&mut self, view: f32, max: f32) {
        self.view = view.max(1.0);
        self.max = max.max(0.0);
        if matches!(self.phase, Phase::Still) && (self.offset < 0.0 || self.offset > self.max) {
            self.offset = self.offset.clamp(0.0, self.max);
        }
    }

    /// Thrown or coming back from past an end.
    pub fn moving(&self) -> bool {
        matches!(self.phase, Phase::Coast { .. } | Phase::Edge { .. })
    }

    /// The rubber band: `x` past an end drawn as this much.
    fn band(&self, x: f32) -> f32 {
        let d = self.view;
        x * d * RUBBER / (d + RUBBER * x)
    }

    /// The finger's travel that draws `s` past an end.
    fn unband(&self, s: f32) -> f32 {
        let d = self.view;
        let s = s.min(d * 0.999);
        s * d / (RUBBER * (d - s))
    }

    /// Raw (the finger's) offset to drawn.
    fn drawn(&self, raw: f32) -> f32 {
        if raw > self.max {
            self.max + self.band(raw - self.max)
        } else if raw < 0.0 {
            if self.hard_start {
                return 0.0;
            }
            -self.band(-raw)
        } else {
            raw
        }
    }

    /// Drawn offset to raw.
    fn raw(&self, drawn: f32) -> f32 {
        if drawn > self.max {
            self.max + self.unband(drawn - self.max)
        } else if drawn < 0.0 {
            -self.unband(-drawn)
        } else {
            drawn
        }
    }

    /// A finger came down at `y` (at `t_us`, see `stamp`). True when the list was moving: it is
    /// caught where it is drawn, and this touch only stops it (it presses nothing); the list is
    /// the finger from now on, with no slop.
    pub fn down(&mut self, y: f32, t_us: u64, now: Instant) -> bool {
        let _ = now;
        let was = self.moving();
        // (where the last step left it is the frame on the glass: `at(now)` would be up to a
        // frame further on, a jump the moment the finger lands)
        self.coast_until = None;
        self.down_y = y;
        self.down_raw = self.raw(self.offset);
        self.raw_now = self.down_raw;
        self.trail.clear();
        self.trail.push((t_us, y));
        self.phase = if was { Phase::Tracking { y, from: self.down_raw } } else { Phase::Pressed };
        was
    }

    /// A sample of the finger that is not (yet) the list's: its speed needs every one.
    pub fn sample(&mut self, y: f32, t_us: u64) {
        if self.trail.last().is_some_and(|&(t, _)| t_us < t) {
            return;
        }
        if self.trail.len() == TRAIL {
            self.trail.remove(0);
        }
        self.trail.push((t_us, y));
    }

    /// The finger moved to `y`: once the application has taken the touch for a scroll, the list
    /// follows it. The first call takes the slop out, so the list starts where the finger is.
    pub fn moved(&mut self, y: f32, t_us: u64) {
        self.sample(y, t_us);
        let (fy, from) = match self.phase {
            Phase::Tracking { y, from } => (y, from),
            Phase::Pressed | Phase::Still => {
                let dy = y - self.down_y;
                let slop = gesture::SLOP;
                let fy = if dy.abs() > slop { self.down_y + dy.signum() * slop } else { y };
                self.phase = Phase::Tracking { y: fy, from: self.down_raw };
                (fy, self.down_raw)
            }
            _ => return,
        };
        self.raw_now = from + (fy - y);
        self.offset = self.drawn(self.raw_now);
    }

    /// The finger's speed at the lift, in offset pt/s (positive when the list goes down).
    fn release_speed(&self, t_up: u64) -> f32 {
        let Some(&(t_last, _)) = self.trail.last() else { return 0.0 };
        if t_up.saturating_sub(t_last) > STALE_US || self.trail.len() < 2 {
            return 0.0;
        }
        let first = self.trail[0].0;
        let y_at = |t: f64| -> Option<f32> {
            if t < first as f64 {
                return None;
            }
            let i = self.trail.iter().rposition(|&(ts, _)| (ts as f64) <= t)?;
            let (ta, ya) = self.trail[i];
            match self.trail.get(i + 1) {
                Some(&(tb, yb)) if tb > ta => Some(ya + (yb - ya) * ((t - ta as f64) / (tb - ta) as f64) as f32),
                _ => Some(ya),
            }
        };
        let ys: Vec<Option<f32>> = (0..4).map(|k| y_at(t_last as f64 - k as f64 * STEP_US)).collect();
        let h = (STEP_US / 1e6) as f32;
        // newest pair 0.05, then 0.35, the oldest 0.6; a pair from before the finger came down
        // is left out and the rest weighed as a whole (a short flick still has a speed)
        let (mut v, mut w) = (0.0f32, 0.0f32);
        for (k, weight) in [(0usize, 0.05f32), (1, 0.35), (2, 0.6)] {
            if let (Some(a), Some(b)) = (ys[k], ys[k + 1]) {
                v += weight * (a - b) / h;
                w += weight;
            }
        }
        if w == 0.0 {
            // a touch shorter than one step: its first and last sample
            let (t0, y0) = self.trail[0];
            let span = (t_last - t0) as f32 / 1e6;
            if span <= 0.0 {
                return 0.0;
            }
            v = (self.trail[self.trail.len() - 1].1 - y0) / span;
            w = 1.0;
        }
        let finger = v / w;
        let v = -finger;
        if v.abs() < MIN_FLING {
            0.0
        } else {
            v.clamp(-MAX_FLING, MAX_FLING)
        }
    }

    /// The finger lifted (at `t_us`): the list goes on with its speed, or comes back from past
    /// an end.
    pub fn up(&mut self, t_us: u64, now: Instant) {
        let tracking = matches!(self.phase, Phase::Tracking { .. });
        let v = if tracking { self.release_speed(t_us) } else { 0.0 };
        self.trail.clear();
        if !tracking {
            self.phase = Phase::Still;
            return;
        }
        self.release(v, now);
    }

    /// The touch was taken away (the Home gesture took it): as a lift with no speed.
    pub fn cancel(&mut self, now: Instant) {
        self.trail.clear();
        if matches!(self.phase, Phase::Tracking { .. }) {
            self.release(0.0, now);
        } else if matches!(self.phase, Phase::Pressed) {
            self.phase = Phase::Still;
        }
    }

    fn release(&mut self, v: f32, now: Instant) {
        let x = self.offset;
        if self.hard_start && x <= 0.0 && v <= 0.0 {
            // at a hard start, let go toward it: it stays
            self.offset = 0.0;
            self.phase = Phase::Still;
            return;
        }
        if x > self.max || x < 0.0 {
            let (edge, side) = if x > self.max { (self.max, 1.0) } else { (0.0, -1.0) };
            let s0 = (x - edge) * side;
            // the finger's speed outward, as it is drawn at this stretch
            let d = self.view;
            let over = (self.raw(x) - edge) * side;
            let slope = RUBBER * d * d / ((d + RUBBER * over) * (d + RUBBER * over));
            let u0 = v * side * slope;
            self.phase = Phase::Edge { edge, side, s0, u0, at: now };
        } else if v != 0.0 {
            self.phase = Phase::Coast { x0: x, v, at: now };
            self.hand_over(now);
        } else {
            self.phase = Phase::Still;
        }
    }

    /// A coast that will cross an end becomes a bounce at the moment it crosses.
    fn hand_over(&mut self, _now: Instant) {
        let Phase::Coast { x0, v, at } = self.phase else { return };
        if self.hard_start && v < 0.0 {
            // a hard start is not bounced against: the coast stops there (`step`)
            return;
        }
        let tau = tau();
        let edge = if v > 0.0 { self.max } else { 0.0 };
        let q = (edge - x0) / (v * tau);
        if (0.0..1.0).contains(&q) {
            let tc = -tau * (1.0 - q).ln();
            let ve = v - (edge - x0) / tau;
            let side = if v > 0.0 { 1.0 } else { -1.0 };
            let at = at + Duration::from_secs_f32(tc.max(0.0));
            self.phase = Phase::Edge { edge, side, s0: 0.0, u0: ve.abs(), at };
            // until `at` it still coasts: `at()` reads the coast for times before the crossing
            self.coast_until = Some((x0, v, at - Duration::from_secs_f32(tc.max(0.0))));
        }
    }

    /// Where the list is drawn at `now` (a pure function of the phase).
    pub fn at(&self, now: Instant) -> f32 {
        match self.phase {
            Phase::Coast { x0, v, at } => {
                let x = coast(x0, v, now.saturating_duration_since(at).as_secs_f32()).0;
                if self.hard_start { x.max(0.0) } else { x }
            }
            Phase::Edge { edge, side, s0, u0, at } => {
                if now < at {
                    if let Some((x0, v, from)) = self.coast_until {
                        return coast(x0, v, now.saturating_duration_since(from).as_secs_f32()).0;
                    }
                }
                edge + side * bounce(s0, u0, now.saturating_duration_since(at).as_secs_f32()).0
            }
            _ => self.offset,
        }
    }

    /// One frame. True while the list still moves.
    pub fn step(&mut self, now: Instant) -> bool {
        match self.phase {
            Phase::Coast { x0, v, at } => {
                let (x, speed) = coast(x0, v, now.saturating_duration_since(at).as_secs_f32());
                self.offset = x.clamp(0.0, self.max);
                if self.hard_start && x <= 0.0 {
                    // it has reached a hard start: it stops there, on this frame
                    self.phase = Phase::Still;
                    return false;
                }
                if speed.abs() < REST {
                    self.phase = Phase::Still;
                    return false;
                }
                true
            }
            Phase::Edge { edge, side, s0, u0, at } => {
                if now < at {
                    self.offset = self.at(now);
                    return true;
                }
                self.coast_until = None;
                let t = now.saturating_duration_since(at).as_secs_f32();
                let (s, speed) = bounce(s0, u0, t);
                // The rubber band returns through one slop distance. A small
                // stretch, a coast still going out, or a hard stop stays quiet.
                if (self.offset - edge) * side >= gesture::SLOP && s < gesture::SLOP {
                    super::feel::haptic("tick");
                }
                if s < 0.0 {
                    // a list let go moving inward past its end: it comes back in, and coasts on
                    // from the end with the speed it has there
                    let tx = crossing(s0, u0, t);
                    let (_, vx) = bounce(s0, u0, tx);
                    let from = at + Duration::from_secs_f32(tx);
                    self.phase = Phase::Coast { x0: edge, v: side * vx, at: from };
                    self.hand_over(from);
                    return self.step(now);
                }
                self.offset = edge + side * s;
                if s < SETTLED && speed.abs() < REST {
                    self.offset = edge;
                    self.phase = Phase::Still;
                    return false;
                }
                true
            }
            _ => false,
        }
    }
}

/// A coast from `x0` at `v` after `t` s: where, and how fast.
fn coast(x0: f32, v: f32, t: f32) -> (f32, f32) {
    let tau = tau();
    let e = (-t / tau).exp();
    (x0 + v * tau * (1.0 - e), v * e)
}

/// Past an end: how far (outward positive) and how fast (ds/dt), `t` s after it was `s0` with
/// velocity term `u0` (pt and pt/s). UIKit's own way back, which leaves at full speed and
/// never swings: shared with what else comes back from a rubber band the way a list does
/// (Home's pull to search let go past the field).
pub fn bounce(s0: f32, u0: f32, t: f32) -> (f32, f32) {
    let (k1, k2) = (k1(), k2());
    let (e1, e2) = ((-k1 * t).exp(), (-k2 * t).exp());
    let s = s0 * e1 + u0 * (e1 - e2) / (k2 - k1);
    let ds = -k1 * s0 * e1 + u0 * (-k1 * e1 + k2 * e2) / (k2 - k1);
    (s, ds)
}

/// A bounce `s` past its end moving at `speed` (pt, pt/s) has come back: within a quarter of
/// a point, slower than a throw that has stopped.
pub fn bounced(s: f32, speed: f32) -> bool {
    s < SETTLED && speed.abs() < REST
}

/// When a bounce that is past zero at `t` crossed it (bisection).
pub fn crossing(s0: f32, u0: f32, t: f32) -> f32 {
    let (mut lo, mut hi) = (0.0f32, t);
    for _ in 0..30 {
        let mid = (lo + hi) / 2.0;
        if bounce(s0, u0, mid).0 > 0.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    hi
}

/// A press on something in a list that scrolls, held back as UIScrollView holds one
/// (`delaysContentTouches`; Faceplate gesture.js `pressable`, 9 Dec). A finger that comes down
/// in a list may be the start of a scroll, so what it came down on shows its press only once it
/// has stayed still for `gesture::SCROLL_TOUCH_DELAY` (150 ms, measured on iOS 27): a touch that
/// becomes a scroll before then never shows one (no grey flash at the start of every scroll).
/// A quick tap, lifted before then, shows its press as it lifts, for `duration::FLASH` (80 ms),
/// and is acted on once that has passed, so the press is seen (and a page that opens slides over
/// the row as it was pressed). What is not in a list (the back key, a key at the foot) is not
/// held back: it shows its press on the frame the finger lands.
///
/// `T` is what can be pressed (a row, a key); the caller draws `shown()` and acts on what
/// `lift` or `due` hands back.
#[derive(Clone, Copy, Debug)]
pub struct Held<T> {
    /// what the finger came down on in a list, not shown yet, and when it came down
    waiting: Option<(T, Instant)>,
    /// what is shown pressed now
    shown: Option<T>,
    /// a quick tap shown pressed as it lifted: acted on at this instant
    tap: Option<Instant>,
}

impl<T> Default for Held<T> {
    fn default() -> Self {
        Self { waiting: None, shown: None, tap: None }
    }
}

/// What a lift asks of the one who drew the press.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lift<T> {
    /// Nothing was pressed.
    Nothing,
    /// It was shown pressed: act on it now.
    Now(T),
    /// A quick tap: it is shown pressed now, and acted on when `due` hands it back.
    Flash(T),
}

/// How long a finger stays still in a list before its press is shown.
pub const HOLD_BACK: Duration = Duration::from_millis(gesture::SCROLL_TOUCH_DELAY as u64);
/// How long a quick tap in a list shows its press before it is acted on.
pub const FLASH: Duration = Duration::from_millis(super::tokens::duration::FLASH as u64);

impl<T: Copy> Held<T> {
    /// The finger comes down on `what` (None: on nothing that presses). In a list it waits;
    /// elsewhere it is shown at once, and handed back so a key felt as it goes down is felt now.
    /// A quick tap still showing its flash is forgotten: act on it first (`due` with `force`).
    pub fn down(&mut self, what: Option<T>, in_list: bool, now: Instant) -> Option<T> {
        *self = Self::default();
        let what = what?;
        if in_list {
            self.waiting = Some((what, now));
            None
        } else {
            self.shown = Some(what);
            Some(what)
        }
    }

    /// What is drawn pressed now.
    pub fn shown(&self) -> Option<T> {
        self.shown
    }

    /// The finger has stayed still long enough: what it came down on is shown pressed from now,
    /// handed back once (the caller draws it, and fires its signal).
    pub fn step(&mut self, now: Instant) -> Option<T> {
        let (what, since) = self.waiting?;
        if now.saturating_duration_since(since) < HOLD_BACK {
            return None;
        }
        self.waiting = None;
        self.shown = Some(what);
        Some(what)
    }

    /// The touch became a scroll, or slid off: nothing is pressed. True when a press that was
    /// shown is taken away (a frame is needed).
    pub fn cancel(&mut self) -> bool {
        let shown = self.shown.is_some();
        *self = Self::default();
        shown
    }

    /// The finger lifts as a tap (still within the slop of where it came down).
    pub fn lift(&mut self, now: Instant) -> Lift<T> {
        if let Some((what, _)) = self.waiting.take() {
            self.shown = Some(what);
            self.tap = Some(now + FLASH);
            return Lift::Flash(what);
        }
        match self.shown.take() {
            Some(what) => Lift::Now(what),
            None => Lift::Nothing,
        }
    }

    /// A quick tap whose flash is over (or, with `force`, at once): its press is let go and
    /// it is handed back to be acted on, once.
    pub fn due(&mut self, now: Instant, force: bool) -> Option<T> {
        let at = self.tap?;
        if now < at && !force {
            return None;
        }
        self.tap = None;
        self.shown.take()
    }

    /// Something waits on the clock: a press to be shown, or a tap to be acted on.
    pub fn pending(&self) -> bool {
        self.waiting.is_some() || self.tap.is_some()
    }

    /// How long until it changes by itself (to wake for), if it will.
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        let at = self.waiting.map(|(_, since)| since + HOLD_BACK).or(self.tap)?;
        Some(at.saturating_duration_since(now))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: u64 = 1000;

    #[test]
    fn a_rebound_ticks_once_on_the_way_in_at_either_end() {
        use super::super::feel;
        let now = Instant::now();
        feel::record(true);
        for (start, speed) in [(25.0, -1400.0), (275.0, 1400.0)] {
            let mut list = Scroller::new(500.0, 300.0);
            list.set(start);
            list.release(speed, now);
            run(&mut list, now, 100, 8);
            assert!(feel::take().is_empty(), "nothing on the way out");
            run(&mut list, now + Duration::from_millis(100), 1200, 8);
            assert_eq!(feel::take(), ["tick"]);
        }
        let mut list = Scroller::new(500.0, 300.0);
        list.set(-1.0);
        list.release(0.0, now);
        run(&mut list, now, 1200, 16);
        assert!(feel::take().is_empty());
        feel::record(false);
    }

    /// A finger from `y` moving `dy` every 8 ms (120 a second) `n` times, lifted 8 ms after the
    /// last move: the times are the touch's own.
    fn flick(s: &mut Scroller, t0: Instant, y: f32, dy: f32, n: u64) -> (Instant, u64) {
        s.down(y, 1_000_000, t0);
        for k in 1..=n {
            s.moved(y + dy * k as f32, 1_000_000 + 8 * MS * k);
        }
        let t_up = 1_000_000 + 8 * MS * (n + 1);
        let now = t0 + Duration::from_micros(8 * MS * (n + 1));
        s.up(t_up, now);
        (now, t_up)
    }

    fn run(s: &mut Scroller, from: Instant, ms: u64, every: u64) -> Instant {
        let mut now = from;
        for _ in 0..ms / every {
            now += Duration::from_millis(every);
            s.step(now);
        }
        now
    }

    #[test]
    fn a_throw_rests_where_ios_rests_it() {
        // 2000 pt/s coasts v·τ ≈ 999 pt
        let t0 = Instant::now();
        let mut s = Scroller::new(800.0, 5000.0);
        s.set(1000.0);
        s.down(500.0, 1_000_000, t0);
        // 16 pt every 8 ms = 2000 pt/s upward finger = the list goes down
        for k in 1..=12u64 {
            s.moved(500.0 - 16.0 * k as f32, 1_000_000 + 8 * MS * k);
        }
        let at = s.offset();
        s.up(1_000_000 + 8 * MS * 12 + 2 * MS, t0 + Duration::from_millis(100));
        assert!(s.moving());
        run(&mut s, t0 + Duration::from_millis(100), 6000, 16);
        assert!(!s.moving());
        assert!((s.offset() - (at + 999.0)).abs() < 5.0, "{} vs {}", s.offset(), at + 999.0);
    }

    #[test]
    fn the_list_does_not_jump_when_the_drag_begins() {
        let t0 = Instant::now();
        let mut s = Scroller::new(800.0, 2000.0);
        s.set(300.0);
        s.down(400.0, 1_000_000, t0);
        // the first move the application gives the list is 11 past the touch: 1 of travel
        s.moved(389.0, 1_016_000);
        assert!((s.offset() - 301.0).abs() < 0.01, "{}", s.offset());
    }

    #[test]
    fn a_still_release_past_an_end_comes_back_at_ioss_rate() {
        // drawn 100 past the top, let go still: 36.6 after 100 ms, at the edge by 0.6 s
        let t0 = Instant::now();
        let mut s = Scroller::new(800.0, 1000.0);
        s.down(100.0, 1_000_000, t0);
        let mut y = 100.0;
        while s.offset() > -100.0 {
            y += 1.0;
            s.moved(y, 1_000_000);
        }
        let over = -s.offset();
        s.up(1_200_000, t0 + Duration::from_millis(200));
        run(&mut s, t0 + Duration::from_millis(200), 100, 100);
        let expect = over * (-k1() * 0.1).exp();
        assert!((-s.offset() - expect).abs() < 0.5, "{} vs {}", -s.offset(), expect);
        run(&mut s, t0 + Duration::from_millis(300), 1000, 16);
        assert!(!s.moving() && s.offset() == 0.0, "{}", s.offset());
    }

    #[test]
    fn a_throw_into_an_end_peaks_where_ios_peaks() {
        // reaching the end at 2000 pt/s it goes 67 past it near 90 ms, and back
        let (mut peak, mut peak_at) = (0.0f32, 0.0f32);
        let t = 0.0907f32;
        let (s, _) = bounce(0.0, 2000.0, t);
        assert!((s - 67.4).abs() < 2.0, "{s}");
        for i in 0..400 {
            let (s, _) = bounce(0.0, 2000.0, i as f32 / 1000.0);
            if s > peak {
                peak = s;
                peak_at = i as f32;
            }
        }
        assert!((peak - 0.0337 * 2000.0).abs() < 0.03 * 67.4, "{peak}");
        assert!((80.0..100.0).contains(&peak_at), "{peak_at}");
    }

    #[test]
    fn a_coast_crosses_into_the_bounce_at_the_moment_it_reaches_the_end() {
        let t0 = Instant::now();
        let mut s = Scroller::new(800.0, 300.0);
        s.set(250.0);
        flick(&mut s, t0, 500.0, -24.0, 8);
        let mut beyond = 0.0f32;
        let mut now = t0 + Duration::from_millis(72);
        let mut last = s.offset();
        let mut biggest_step = 0.0f32;
        for _ in 0..200 {
            now += Duration::from_millis(16);
            s.step(now);
            beyond = beyond.max(s.offset() - 300.0);
            biggest_step = biggest_step.max((s.offset() - last).abs());
            last = s.offset();
        }
        assert!(beyond > 5.0, "it went past the end: {beyond}");
        assert!(!s.moving() && (s.offset() - 300.0).abs() < 0.01, "{}", s.offset());
        assert!(biggest_step < 60.0, "no jump at the end: {biggest_step}");
    }

    #[test]
    fn a_finger_on_a_bouncing_list_catches_it_where_it_is_drawn() {
        let t0 = Instant::now();
        let mut s = Scroller::new(800.0, 300.0);
        s.set(250.0);
        flick(&mut s, t0, 500.0, -24.0, 8);
        let mut now = t0 + Duration::from_millis(72);
        while s.offset() <= 320.0 && s.moving() {
            now += Duration::from_millis(8);
            s.step(now);
        }
        let drawn = s.at(now);
        assert!(s.down(400.0, 2_000_000, now), "it was moving: this touch only stops it");
        assert!(!s.moving() && (s.offset() - drawn).abs() < 0.01);
        // the first move after the catch moves it by the finger's travel through the rubber
        s.moved(399.0, 2_008_000);
        assert!((s.offset() - drawn).abs() < 1.0, "{} vs {}", s.offset(), drawn);
    }

    #[test]
    fn a_finger_still_before_it_lifts_throws_nothing() {
        let t0 = Instant::now();
        let mut s = Scroller::new(800.0, 2000.0);
        s.set(500.0);
        s.down(500.0, 1_000_000, t0);
        for k in 1..=6u64 {
            s.moved(500.0 - 20.0 * k as f32, 1_000_000 + 8 * MS * k);
        }
        s.up(1_000_000 + 8 * MS * 6 + 60 * MS, t0 + Duration::from_millis(120));
        assert!(!s.moving());
    }

    #[test]
    fn the_frame_rate_does_not_change_the_motion() {
        let t0 = Instant::now();
        let (mut a, mut b) = (Scroller::new(800.0, 400.0), Scroller::new(800.0, 400.0));
        for s in [&mut a, &mut b] {
            s.set(100.0);
            flick(s, t0, 600.0, -20.0, 10);
        }
        let from = t0 + Duration::from_millis(88);
        let (mut na, mut nb) = (from, from);
        for _ in 0..60 {
            na += Duration::from_micros(16_667);
            a.step(na);
        }
        for _ in 0..125 {
            nb += Duration::from_millis(8);
            b.step(nb);
        }
        let end = from + Duration::from_millis(1000);
        assert!((a.at(end) - b.at(end)).abs() < 0.5, "{} vs {}", a.at(end), b.at(end));
    }

    /// A catch stops the list on the frame that is on the glass: where the last step left it,
    /// not where the clock says it would be a moment later (home-9).
    #[test]
    fn a_catch_keeps_the_frame_on_the_glass() {
        let t0 = Instant::now();
        let mut s = Scroller::new(800.0, 5000.0);
        s.set(1000.0);
        let (lift, _) = flick(&mut s, t0, 600.0, -20.0, 10);
        let drawn_at = lift + Duration::from_millis(50);
        s.step(drawn_at);
        let drawn = s.offset();
        // the finger lands 15 ms after that frame: the list would be some way further by now
        let later = drawn_at + Duration::from_millis(15);
        assert!((s.at(later) - drawn).abs() > 5.0);
        assert!(s.down(400.0, 3_000_000, later));
        assert_eq!(s.offset(), drawn);
    }

    /// Home's tiles: the top is a stop. A throw toward it ends there, still, on the frame it
    /// arrives (no bounce out of sight that would keep it "moving"); the next touch is a touch.
    #[test]
    fn a_throw_into_a_hard_start_stops_there_still() {
        let t0 = Instant::now();
        let mut s = Scroller::new(800.0, 3000.0).hard_start(true);
        s.set(600.0);
        // the finger goes down fast: the list coasts toward its start and reaches it
        let (lift, t_up) = flick(&mut s, t0, 300.0, 24.0, 8);
        assert!(s.offset() > 300.0 && s.moving());
        let mut now = lift;
        let mut frames = 0;
        while s.moving() && frames < 400 {
            now += Duration::from_micros(16_667);
            s.step(now);
            assert!(s.offset() >= 0.0 && s.at(now) >= 0.0, "never past the start: {}", s.offset());
            frames += 1;
        }
        assert!(!s.moving() && s.offset() == 0.0, "{}", s.offset());
        // it came to rest on the frame it reached the top, not half a second later
        assert!(frames < 30, "{frames}");
        assert!(!s.down(400.0, t_up + 1_000_000, now + Duration::from_millis(5)), "a touch, not a catch");
        // pulled down past the start the list stays at 0 and the finger's travel past it is kept
        s.moved(400.0 + 40.0, t_up + 1_016_000);
        assert_eq!(s.offset(), 0.0);
        assert!((s.past_start() - 30.0).abs() < 1e-3, "{}", s.past_start());
        // let go there: it stays
        s.up(t_up + 1_030_000, now + Duration::from_millis(40));
        assert!(!s.moving() && s.offset() == 0.0);
    }

    /// A drag from part way down, past the hard start: the finger's travel beyond it is the
    /// travel less what it took to reach the top and the slop (Home hands exactly that on).
    #[test]
    fn past_a_hard_start_the_fingers_travel_is_kept() {
        let t0 = Instant::now();
        let mut s = Scroller::new(800.0, 3000.0).hard_start(true);
        s.set(30.0);
        assert!(!s.down(200.0, 1_000_000, t0));
        s.moved(230.0, 1_016_000);
        assert_eq!(s.offset(), 10.0, "the slop is taken out");
        assert_eq!(s.past_start(), 0.0);
        s.moved(260.0, 1_032_000);
        assert_eq!(s.offset(), 0.0);
        assert!((s.past_start() - (60.0 - 10.0 - 30.0)).abs() < 1e-3, "{}", s.past_start());
    }

    /// Where a list is drawn is its offset on a whole device pixel; the physics keeps the exact
    /// one (a coast is the same coast).
    #[test]
    fn a_list_is_drawn_on_whole_device_pixels() {
        let t0 = Instant::now();
        let mut s = Scroller::new(800.0, 5000.0);
        s.set(1000.0);
        flick(&mut s, t0, 600.0, -20.0, 10);
        let mut now = t0 + Duration::from_millis(88);
        for _ in 0..40 {
            now += Duration::from_micros(16_667);
            s.step(now);
            let px = s.shown() * super::super::SCALE;
            assert_eq!(px, px.round());
            assert!((s.shown() - s.offset()).abs() <= 0.25 + 1e-4);
        }
    }

    /// Taken hold of where something else was moving it, inside the rubber band too: the list
    /// is the finger from there, no slop, no jump.
    #[test]
    fn a_grab_leads_from_where_it_is_drawn() {
        let mut s = Scroller::new(260.0, 0.0);
        for at in [-30.0f32, -4.0, 0.0, 12.0] {
            s.grab(at, 400.0, 1_000_000);
            assert!(s.tracking() && s.offset() == at);
            s.moved(400.0, 1_008_000);
            assert!((s.offset() - at).abs() < 1e-3, "{at}: {}", s.offset());
            s.moved(401.0, 1_016_000);
            assert!((s.offset() - at).abs() < 1.0 && s.offset() < at, "{at}: {}", s.offset());
            s.up(1_100_000, Instant::now());
            assert!(s.moving() || s.offset() == 0.0);
        }
    }

    /// The bounce shared with Home's pull: let go still it leaves at once, never past its end.
    #[test]
    fn the_shared_bounce_leaves_at_once_and_never_swings() {
        let (s0, frame) = (30.0f32, 1.0 / 60.0);
        let (s, _) = bounce(s0, 0.0, frame);
        assert!(1.0 - s / s0 > 0.15, "{}", 1.0 - s / s0);
        let mut t = 0.0;
        while t < 2.0 {
            let (s, ds) = bounce(s0, 0.0, t);
            assert!(s >= 0.0);
            if bounced(s, ds) {
                break;
            }
            t += frame;
        }
        assert!(t < 0.8, "{t}");
    }

    #[test]
    fn a_tap_on_a_still_list_is_a_tap() {
        let t0 = Instant::now();
        let mut s = Scroller::new(800.0, 2000.0);
        assert!(!s.down(300.0, 1_000_000, t0));
        s.up(1_050_000, t0 + Duration::from_millis(50));
        assert!(!s.moving() && s.offset() == 0.0);
    }

    /// A touch in a list that moves past the slop within 150 ms never shows its press; a still
    /// one shows it at 150 ms and is acted on at the lift; a quick tap shows it as it lifts and
    /// is acted on after the flash; outside a list it is shown at once.
    #[test]
    fn a_press_in_a_list_waits_for_a_still_finger() {
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        let mut h: Held<u8> = Held::default();
        // a scroll: moved past the slop at 60 ms, nothing ever shown
        assert_eq!(h.down(Some(1), true, t0), None);
        assert_eq!(h.step(ms(60)), None);
        assert!(!h.cancel(), "nothing had been shown");
        assert_eq!(h.step(ms(400)), None);
        assert_eq!(h.shown(), None);
        // still: shown at 150, acted on as it lifts
        h.down(Some(2), true, t0);
        assert_eq!(h.step(ms(149)), None);
        assert_eq!(h.wait(ms(100)), Some(Duration::from_millis(50)));
        assert_eq!(h.step(ms(150)), Some(2));
        assert_eq!(h.shown(), Some(2));
        assert_eq!(h.lift(ms(300)), Lift::Now(2));
        assert_eq!(h.shown(), None);
        // a quick tap: shown as it lifts, acted on after the flash
        h.down(Some(3), true, t0);
        assert_eq!(h.lift(ms(40)), Lift::Flash(3));
        assert_eq!(h.shown(), Some(3));
        assert_eq!(h.due(ms(40) + FLASH - Duration::from_millis(1), false), None);
        assert_eq!(h.due(ms(40) + FLASH, false), Some(3));
        assert_eq!(h.shown(), None);
        assert!(!h.pending());
        // outside a list: at once
        assert_eq!(h.down(Some(4), false, t0), Some(4));
        assert_eq!(h.shown(), Some(4));
        assert_eq!(h.lift(ms(10)), Lift::Now(4));
    }
}
