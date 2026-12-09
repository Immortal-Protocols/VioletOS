//! The closed-form spring of the design (src/motion/spring.js › springAt): position, size,
//! rotation and scale move on it, start from where they are with the speed they have, and
//! can be caught mid-flight. It does not depend on the frame rate.
use super::tokens::Spring;
use std::time::Instant;

/// A spring by its response (seconds) and damping ratio, like the named ones of tokens.rs.
pub const fn spring(response: f32, damping_ratio: f32) -> Spring {
    Spring { response, damping_ratio, stiffness: 0.0, damping: 0.0 }
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Motion {
    pub value: f32,
    pub velocity: f32,
    pub target: f32,
    at: Option<Instant>,
}

impl Motion {
    pub fn at(value: f32) -> Self {
        Self { value, target: value, ..Self::default() }
    }

    /// Stand still at a value.
    pub fn set(&mut self, value: f32) {
        *self = Self::at(value);
    }

    /// Go to a target from where it is, with a velocity in units a second, from the frame
    /// being drawn (`frame::time`: it is advanced on the same clock).
    pub fn to(&mut self, target: f32, velocity: f32) {
        self.target = target;
        self.velocity = velocity;
        self.at = Some(crate::frame::time());
    }

    /// Go to a target, keeping the velocity it has.
    pub fn aim(&mut self, target: f32) {
        if self.target != target || self.at.is_none() {
            let velocity = self.velocity;
            self.to(target, velocity);
        }
    }

    pub fn moving(&self) -> bool {
        self.at.is_some()
    }

    /// Where it is `dt` seconds on.
    pub fn step(&mut self, dt: f32, preset: &Spring, precision: f32) {
        let w = std::f32::consts::TAU / preset.response;
        let d = self.value - self.target;
        let a = w * preset.damping_ratio;
        let decay = (-a * dt).exp();
        let (x, v) = if preset.damping_ratio < 1. {
            let b = w * (1. - preset.damping_ratio.powi(2)).sqrt();
            let coeff = (self.velocity + a * d) / b;
            let (s, c) = (b * dt).sin_cos();
            (d * c + coeff * s, (coeff * b - a * d) * c - (a * coeff + d * b) * s)
        } else {
            let coeff = self.velocity + w * d;
            (d + coeff * dt, coeff - w * (d + coeff * dt))
        };
        self.value = self.target + x * decay;
        self.velocity = v * decay;
        if (self.value - self.target).abs() < precision && self.velocity.abs() < precision * 10. {
            self.set(self.target);
        }
    }

    pub fn advance(&mut self, now: Instant, preset: &Spring, precision: f32) {
        let Some(last) = self.at else { return };
        let dt = now.saturating_duration_since(last).as_secs_f32();
        self.at = Some(now);
        self.step(dt, preset, precision);
    }
}

/// The one movement of everything that opens or closes: a page from the right, a sheet, a menu,
/// the keyboard, search, a notice, the agent's strip and screen. Round 27 made it the
/// exponential 1 − e^(−t / tau), full speed at the first frame; on the phone the owner found
/// every movement "less smooth ... worse easing" with it (3 December), so here it is again
/// what it was before that round: a critically damped spring of 0.35 s opening (0.32 s
/// closing) that starts from rest, or from the hand's speed when a hand threw it. It never
/// passes its place and it has no bounce. A hand faster than the spring could take without
/// passing its place shortens the response for that one movement (as the design's glideTo
/// shortens tau, never under `glide::LEAST`), so it sets off at the hand's speed and decays
/// exponentially into its place. Sent back the other way mid-flight it keeps the speed it has,
/// carries on a little, turns and comes back, still without passing its new place. A key
/// going down, a thing carried and let go, and the power key's bar keep their own springs.
#[derive(Clone, Copy, Default, Debug)]
pub struct Glide {
    pub value: f32,
    pub target: f32,
    /// where it stood, less the target, and its speed, when it set off
    d: f32,
    v0: f32,
    /// the spring's angular frequency, 2π / response (or shorter, for a fast hand)
    w: f32,
    /// the farthest it gets from its place on this movement (|d|, or more when it set off
    /// going the other way), and the side of its place it stays on (+1 or −1)
    reach: f32,
    side: f32,
    at: Option<Instant>,
}

/// The response of the glide, seconds: opening and closing (the design's interactions.glide, the
/// owner's choice on the phone, 3 December).
pub const GLIDE_OPEN: f32 = super::interactions::glide::OPEN.response;
pub const GLIDE_CLOSE: f32 = super::interactions::glide::CLOSE.response;

/// The tau a hand's throw would give round 27's exponential (kept for callers that time
/// something else by it): the base `tau`, shortened when the hand is faster than the curve
/// begins, never under `glide::LEAST`.
pub fn glide_tau(way: f32, speed: f32, tau: f32) -> f32 {
    let least = super::tokens::glide::LEAST;
    let way = way.abs();
    if way <= f32::EPSILON || speed <= 0.0 || speed <= way / tau {
        return tau;
    }
    (way / speed).clamp(least, tau)
}

impl Glide {
    pub fn at(value: f32) -> Self {
        Self {
            value,
            target: value,
            d: 0.0,
            v0: 0.0,
            w: std::f32::consts::TAU / GLIDE_OPEN,
            reach: 0.0,
            side: 1.0,
            at: None,
        }
    }

    /// Stand still at a value.
    pub fn set(&mut self, value: f32) {
        *self = Self::at(value);
    }

    /// Glide to `target` from where it is now, opening or closing; `speed` the hand's in units
    /// a second (signed; 0 when nothing threw it). Caught mid-way it goes on from where it is
    /// with the speed it has (or the hand's, if that is faster toward the target), even when
    /// that speed points away from the new target. A hand's speed away from the target is not
    /// taken here: a part a finger let go goes on `release`.
    pub fn to(&mut self, target: f32, opening: bool, speed: f32, now: Instant) {
        self.advance(now);
        let own = self.speed_now(now);
        self.go(target, opening, speed, own, now);
    }

    /// Let go by a hand at `speed` (units a second, signed) and sent to `target`, as a page or a
    /// sheet is when the finger lifts: it sets off at the hand's speed whichever way that goes,
    /// so there is no stopped frame and no jump in speed at the release. Toward its place it is
    /// `to` (a hand faster than the spring takes shortens the response); away from it (iOS: a
    /// cancelled swipe back goes on with the hand) the hand's speed becomes its own, and it
    /// carries on, turns and comes back without passing its place. With no hand (0) it keeps
    /// the speed it has. (It was home/pull.rs's `glide_to`, 9 Dec: Settings' pages, the Store's
    /// page and sheet, Maps' tray and Music's player stopped dead when let go moving away.)
    pub fn release(&mut self, target: f32, opening: bool, speed: f32, now: Instant) {
        self.advance(now);
        let d = self.value - target;
        if speed != 0.0 && (d.abs() <= f32::EPSILON || speed.signum() == d.signum()) {
            self.go(target, opening, 0.0, speed, now);
        } else {
            let own = self.speed_now(now);
            self.go(target, opening, speed, own, now);
        }
    }

    /// Set off for `target` from where it is, with `now_speed` its own speed (kept whichever way
    /// it goes) and `speed` a hand's (taken only toward the target).
    fn go(&mut self, target: f32, opening: bool, speed: f32, now_speed: f32, now: Instant) {
        let d = self.value - target;
        if d.abs() <= f32::EPSILON && now_speed.abs() <= f32::EPSILON {
            self.set(target);
            return;
        }
        let mut w = std::f32::consts::TAU / if opening { GLIDE_OPEN } else { GLIDE_CLOSE };
        let way = d.abs();
        // (an f32 hair from its place counts as at it: the side it stays on is then the one its
        // speed carries it to, never the hair's, which would hold it still while it moves)
        let d = if way <= f32::EPSILON { 0.0 } else { d };
        let v0 = if way <= f32::EPSILON {
            // already at its place but moving: it carries on, turns and comes back
            now_speed
        } else {
            // +1 when a positive speed goes toward the target
            let toward = if d < 0.0 { 1.0 } else { -1.0 };
            let (hand, own) = (speed * toward, now_speed * toward);
            // a hand helps only toward the target; its own speed is kept either way
            let mut along = if hand > 0.0 { hand.max(own) } else { own };
            if along > w * way {
                // faster than the spring takes without passing its place: shorten the response
                // for this movement so the curve begins at that speed (x = d·e^(−w·t)), with
                // the design's floor (glideTo: ω ≤ 1 / interactions.glide.least)
                w = (along / way).min(1.0 / super::interactions::glide::LEAST).max(w);
                along = along.min(w * way);
            }
            along * toward
        };
        self.d = d;
        self.v0 = v0;
        self.w = w;
        self.side = if d > 0.0 || (d == 0.0 && v0 > 0.0) { 1.0 } else { -1.0 };
        // a speed away from the place (in the frame where x keeps the sign of `side`) carries
        // it out to a peak before it turns: x(t) = (|d| + c·t)·e^(−w·t), c = s + w·|d|
        let s = v0 * self.side;
        self.reach = if s > 0.0 {
            let c = s + w * way;
            let t = s / (w * c);
            (way + c * t) * (-w * t).exp()
        } else {
            way
        };
        self.target = target;
        self.at = Some(now);
    }

    /// Its speed at `now`, units a second.
    pub fn speed_now(&self, now: Instant) -> f32 {
        let Some(t0) = self.at else { return 0.0 };
        self.speed_at(now.saturating_duration_since(t0).as_secs_f32())
    }

    /// Its speed now (at the frame being drawn), units a second.
    pub fn velocity(&self) -> f32 {
        let Some(t0) = self.at else { return 0.0 };
        let t = crate::frame::time().saturating_duration_since(t0).as_secs_f32();
        self.speed_at(t)
    }

    fn speed_at(&self, t: f32) -> f32 {
        let (w, d, v0) = (self.w, self.d, self.v0);
        let c = v0 + w * d;
        (c - w * (d + c * t)) * (-w * t).exp()
    }

    pub fn moving(&self) -> bool {
        self.at.is_some()
    }

    /// Where it is at `now`; it comes to rest once less than half a thousandth of its way is
    /// left and it has all but stopped, whatever the unit, so the end is never a jump.
    pub fn advance(&mut self, now: Instant) -> f32 {
        let Some(t0) = self.at else { return self.value };
        let t = now.saturating_duration_since(t0).as_secs_f32();
        let (w, d, v0) = (self.w, self.d, self.v0);
        let x = (d + (v0 + w * d) * t) * (-w * t).exp();
        // (never past its place, nor farther out than its peak: an f32 ulp of the closed
        // form in the first microseconds would otherwise be)
        let x = self.side * (x * self.side).clamp(0.0, self.reach);
        self.value = self.target + x;
        let way = self.reach.max(1e-6);
        if x.abs() < 0.0005 * way && self.speed_at(t).abs() < 0.01 * way * w {
            self.set(self.target);
        }
        self.value
    }
}

/// The release speed of a finger, as gesture.js's Tracker: the samples of the last
/// `gesture::VELOCITY_WINDOW` ms (always at least two), stamped with the touch's own time
/// (`scroll::stamp(e.t_us, now)`, microseconds), and the speed is (last − first) / time
/// between them. It keeps a fixed number of samples and never allocates.
///
/// (9 Dec) It also keeps what iOS keeps of a swipe to decide on it (faceplate os/pane.js ›
/// backStats; `back::release` reads it): the last samples along x with the speed at each, and
/// the slowest the finger went since it got going, for the swipe back's flick.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tracker {
    s: [(u64, f32, f32); 32],
    first: usize,
    len: usize,
    /// (time µs, x, speed along x) of the last `HIST` samples that moved, oldest first in the ring
    hist: [(u64, f32, f32); HIST],
    hist_first: usize,
    hist_len: usize,
    /// when the finger came down (µs), and the slowest mean speed along x (of the last three
    /// samples) since `GOING` after that; None until then
    began: u64,
    slowest: Option<f32>,
}

/// How many samples along x a Tracker keeps for the swipe back's decision.
pub const HIST: usize = 8;
/// After touch-down, how long (µs) before the speed counts for the flick (the speed of the first
/// samples is still being found; iOS recognises its swipe about this far in).
const GOING: u64 = 40_000;
/// The span (µs) a sample's own speed is measured over (interactions::swipe_back::RECENT).
const RECENT: u64 = (super::interactions::swipe_back::RECENT * 1e6) as u64;

impl Tracker {
    /// Start over at a touch-down.
    pub fn start(&mut self, t_us: u64, x: f32, y: f32) {
        self.first = 0;
        self.len = 0;
        self.add(t_us, x, y);
    }

    pub fn clear(&mut self) {
        self.len = 0;
    }

    pub fn add(&mut self, t_us: u64, x: f32, y: f32) {
        if self.len == 0 {
            self.hist_len = 0;
            self.hist_first = 0;
            self.began = t_us;
            self.slowest = None;
        }
        self.add_sample(t_us, x, y);
        self.note(t_us, x);
    }

    /// The samples along x as iOS counts them (UIKit _updateStatistics): one that did not move,
    /// or came within a millisecond of the last, is not counted; nor is the first, whose speed
    /// is not yet known.
    fn note(&mut self, t_us: u64, x: f32) {
        if self.len < 3 {
            return;
        }
        if self.hist_len > 0 {
            let (lt, lx, _) = self.hist[(self.hist_first + self.hist_len - 1) % HIST];
            if x == lx || t_us.saturating_sub(lt) < (super::interactions::swipe_back::GAP * 1e6) as u64 {
                return;
            }
        }
        // the speed at this sample over the last `RECENT` (at least the sample before): what
        // UIKit's pan reports at each touch, near the finger's speed of the moment, where the
        // velocity window's 100 ms would still remember a run the finger has ended
        let v = match (0..self.hist_len).map(|i| self.hist[(self.hist_first + i) % HIST]).find(|h| t_us.saturating_sub(h.0) <= RECENT).or_else(|| (self.hist_len > 0).then(|| self.hist[(self.hist_first + self.hist_len - 1) % HIST])) {
            Some((pt, px, _)) if t_us > pt => (x - px) / (t_us - pt) as f32 * 1e6,
            _ => self.velocity().0,
        };
        if self.hist_len == HIST {
            self.hist_first = (self.hist_first + 1) % HIST;
            self.hist_len -= 1;
        }
        self.hist[(self.hist_first + self.hist_len) % HIST] = (t_us, x, v);
        self.hist_len += 1;
        if t_us.saturating_sub(self.began) >= GOING {
            let n = self.hist_len.min(3);
            let mean = (0..n).map(|i| self.hist[(self.hist_first + self.hist_len - 1 - i) % HIST].2).sum::<f32>() / n as f32;
            self.slowest = Some(self.slowest.map_or(mean.abs(), |s| s.min(mean.abs())));
        }
    }

    /// The counted samples along x, oldest first: (time µs, x, speed along x).
    pub fn history(&self) -> impl Iterator<Item = (u64, f32, f32)> + '_ {
        (0..self.hist_len).map(move |i| self.hist[(self.hist_first + i) % HIST])
    }

    /// The slowest mean speed along x since the finger got going (None before then).
    pub fn slowest(&self) -> Option<f32> {
        self.slowest
    }

    fn add_sample(&mut self, t_us: u64, x: f32, y: f32) {
        const N: usize = 32;
        let window = (super::tokens::gesture::VELOCITY_WINDOW * 1000.0) as u64;
        if self.len == N {
            self.first = (self.first + 1) % N;
            self.len -= 1;
        }
        self.s[(self.first + self.len) % N] = (t_us, x, y);
        self.len += 1;
        while self.len > 2 && t_us.saturating_sub(self.s[self.first].0) > window {
            self.first = (self.first + 1) % N;
            self.len -= 1;
        }
    }

    /// The time of the last sample, microseconds.
    pub fn last(&self) -> Option<u64> {
        (self.len > 0).then(|| self.s[(self.first + self.len - 1) % self.s.len()].0)
    }

    /// (vx, vy) in units a second; 0 with fewer than two samples or no time between them.
    pub fn velocity(&self) -> (f32, f32) {
        if self.len < 2 {
            return (0.0, 0.0);
        }
        let a = self.s[self.first];
        let b = self.s[(self.first + self.len - 1) % self.s.len()];
        let dt = b.0.saturating_sub(a.0) as f32 / 1e6;
        if dt <= 0.0 {
            return (0.0, 0.0);
        }
        ((b.1 - a.1) / dt, (b.2 - a.2) / dt)
    }
}

/// `project` of the design: how far a released part travels before it stops.
pub fn project(velocity: f32, deceleration: f32) -> f32 {
    super::tokens::project(velocity, deceleration)
}

/// `rubberband(x, dim)` of the design: resistance past an edge.
pub fn rubberband(x: f32, dim: f32) -> f32 {
    let k = super::tokens::gesture::RUBBER_BAND;
    x * dim * k / (dim + k * x.abs())
}

pub fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A CSS cubic-bezier(x1, y1, x2, y2) at `t` (0 to 1): the curve's x solved by bisection.
pub fn bezier(c: [f32; 4], t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let bez = |s: f32, a: f32, b: f32| 3.0 * (1.0 - s) * (1.0 - s) * s * a + 3.0 * (1.0 - s) * s * s * b + s * s * s;
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bez(mid, c[0], c[2]) < t { lo = mid } else { hi = mid }
    }
    bez((lo + hi) / 2.0, c[1], c[3])
}

/// The standard easing of the design, cubic-bezier(0.2, 0, 0, 1), for colour and opacity.
pub fn ease(t: f32) -> f32 {
    // (its ends exactly: nothing at the start, all at the end)
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    // solve the bezier's x(s) = t by bisection, then return y(s)
    let bez = |s: f32, a: f32, b: f32| 3.0 * (1.0 - s) * (1.0 - s) * s * a + 3.0 * (1.0 - s) * s * s * b + s * s * s;
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if bez(mid, 0.2, 0.0) < t { lo = mid } else { hi = mid }
    }
    bez((lo + hi) / 2.0, 0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faceplate::tokens::spring as named;

    #[test]
    fn a_critically_damped_spring_arrives_without_passing() {
        let mut m = Motion::at(0.0);
        m.to(1.0, 0.0);
        let mut most: f32 = 0.0;
        for _ in 0..120 {
            m.step(1.0 / 60.0, &named::MOVE, 0.0005);
            most = most.max(m.value);
        }
        assert!(most <= 1.0 && (m.value - 1.0).abs() < 0.001 && !m.moving());
    }

    #[test]
    fn snap_runs_past_once_and_the_step_size_does_not_matter() {
        let (mut a, mut b) = (Motion::at(0.0), Motion::at(0.0));
        a.to(1.0, 0.0);
        b.to(1.0, 0.0);
        for _ in 0..6 {
            a.step(0.02, &named::SNAP, 0.0);
        }
        for _ in 0..12 {
            b.step(0.01, &named::SNAP, 0.0);
        }
        assert!((a.value - b.value).abs() < 1e-4);
        let mut most: f32 = 0.0;
        for _ in 0..100 {
            a.step(0.01, &named::SNAP, 0.0);
            most = most.max(a.value);
        }
        assert!(most > 1.0 && most < 1.05);
    }

    #[test]
    fn a_glide_eases_in_and_out_never_passes_and_ends_without_a_jump() {
        use std::time::Duration;
        let t0 = Instant::now();
        let mut g = Glide::at(0.0);
        g.to(100.0, true, 0.0, t0);
        // from rest it starts gently: a sixtieth of a second in, it has gone under a tenth
        let early = g.advance(t0 + Duration::from_millis(17));
        assert!(early > 0.0 && early < 10.0, "{early}");
        // half the way in about a fifth of the response, nearly all of it in one response
        assert!(g.advance(t0 + Duration::from_millis(350)) > 95.0);
        let mut g = Glide::at(0.0);
        g.to(100.0, true, 0.0, t0);
        let (mut most, mut last): (f32, f32) = (0.0, 0.0);
        for ms in (0..2000).step_by(8) {
            let v = g.advance(t0 + Duration::from_millis(ms));
            most = most.max(v);
            if !g.moving() {
                assert!(v - last < 0.2, "the end jumped {}", v - last);
                break;
            }
            last = v;
        }
        assert!(most <= 100.0 && !g.moving());
        // a hand faster than would carry it past is held: it still never passes its place
        let mut g = Glide::at(0.0);
        g.to(1.0, false, 1_000.0, t0);
        let mut most: f32 = 0.0;
        for ms in (0..1500).step_by(4) {
            most = most.max(g.advance(t0 + Duration::from_millis(ms)));
        }
        assert!(most <= 1.0 + 1e-4, "{most}");
        // ... and it ends without a jump there too
        let mut g = Glide::at(0.0);
        g.to(1.0, false, 1_000.0, t0);
        let mut last = 0.0;
        for ms in (0..1500).step_by(4) {
            let v = g.advance(t0 + Duration::from_millis(ms));
            if !g.moving() {
                assert!(v - last < 0.01, "the end jumped {}", v - last);
                break;
            }
            last = v;
        }
        assert!(!g.moving());
        assert_eq!(glide_tau(100.0, 500.0, 0.07), 0.07);
        assert!((glide_tau(100.0, 2000.0, 0.07) - 0.05).abs() < 1e-6);
    }

    #[test]
    fn a_fast_throw_sets_off_at_the_hands_speed_and_never_passes() {
        use std::time::Duration;
        let t0 = Instant::now();
        // drawn back to 300 of 360 and flicked home at 1400 a second: more than the spring's
        // w·|d| (19.6·60 = 1178) but under the design's floor (60 / 0.04 = 1500)
        let mut g = Glide::at(300.0);
        g.to(360.0, false, 1400.0, t0);
        assert!((g.speed_now(t0) - 1400.0).abs() < 1.0, "{}", g.speed_now(t0));
        let first = g.advance(t0 + Duration::from_micros(500)) - 300.0;
        assert!((first / 0.0005 - 1400.0).abs() < 20.0, "{}", first / 0.0005);
        let mut most: f32 = 0.0;
        for ms in 0..1500 {
            most = most.max(g.advance(t0 + Duration::from_millis(ms)));
        }
        assert!(most <= 360.0 + 1e-3 && !g.moving() && g.value == 360.0, "{most}");
        // faster than the floor allows, it sets off at the floor's speed (tau 0.04 s), no more
        let mut g = Glide::at(300.0);
        g.to(360.0, false, 4000.0, t0);
        assert!((g.speed_now(t0) - 60.0 / crate::faceplate::interactions::glide::LEAST).abs() < 1.0);
        // a hand slower than the spring's limit is kept as it is
        let mut g = Glide::at(0.0);
        g.to(360.0, true, 900.0, t0);
        assert!((g.speed_now(t0) - 900.0).abs() < 1e-3);
        // and from rest the 0.35 s spring is what it was
        let mut g = Glide::at(0.0);
        g.to(360.0, true, 0.0, t0);
        assert!((g.w - std::f32::consts::TAU / GLIDE_OPEN).abs() < 1e-4 && g.speed_now(t0) == 0.0);
    }

    #[test]
    fn sent_back_mid_flight_it_keeps_its_speed_turns_and_never_passes() {
        use std::time::Duration;
        let t0 = Instant::now();
        let mut g = Glide::at(0.0);
        g.to(100.0, true, 0.0, t0);
        let t1 = t0 + Duration::from_millis(100);
        let at = g.advance(t1);
        let before = g.speed_now(t1);
        assert!(before > 100.0, "{before}");
        g.to(0.0, false, 0.0, t1);
        // no hard stop: the speed it had is the speed it goes on with
        assert!((g.speed_now(t1) - before).abs() < 0.5, "{} {before}", g.speed_now(t1));
        let (mut most, mut least, mut last) = (at, at, at);
        for ms in 1..2000 {
            let v = g.advance(t1 + Duration::from_millis(ms));
            // no step bigger than a thousand a second allows in a millisecond
            assert!((v - last).abs() < 1.0, "jumped {} at {ms}", v - last);
            most = most.max(v);
            least = least.min(v);
            last = v;
            if !g.moving() {
                break;
            }
        }
        // it carried on a little past where it was sent back, turned, and came home to 0
        // without going under it
        assert!(most > at && most < 100.0, "{most} {at}");
        assert!(least >= 0.0 && g.value == 0.0 && !g.moving());
        // sent elsewhere while exactly at its new place but still moving, it does not stop dead
        let mut g = Glide::at(0.0);
        g.to(100.0, true, 0.0, t0);
        let v = g.advance(t1);
        let s = g.speed_now(t1);
        g.to(v, true, 0.0, t1);
        assert!((g.speed_now(t1) - s).abs() < 0.5);
        assert!(g.advance(t1 + Duration::from_millis(20)) > v);
        // ... nor when sent to a place a hair (under an f32 epsilon) ahead of where it is, on
        // the side its speed leaves behind
        let mut g = Glide::at(0.0);
        g.to(1.0, true, 0.0, t0);
        let t2 = t0 + Duration::from_micros(10);
        let v = g.advance(t2);
        let s = g.speed_now(t2);
        assert!(v > 0.0 && v < 1e-7 && s > 1e-3, "{v} {s}");
        g.to(v + 5e-8, true, 0.0, t2);
        assert!(g.advance(t2 + Duration::from_millis(20)) > v + 5e-8 + 1e-5, "it stood still");
    }

    /// (9 Dec) A page or a sheet a finger lets go: it sets off at the hand's speed whichever way
    /// that goes. Let go still moving away from its place, it goes on with the hand, turns and
    /// comes back (it stopped dead: `to` takes a hand only toward the target); no frame at 60 a
    /// second stands still until it rests, there is no jump in speed at the release, and it
    /// never passes its place.
    #[test]
    fn let_go_it_keeps_the_hands_speed_either_way_and_no_frame_stands_still() {
        use std::time::Duration;
        let t0 = Instant::now();
        // (from, the hand's speed, its place, opening): drawn back to 120 of 360 and let go still
        // going right, slowly and fast; a sheet let go going down when it goes back up; a
        // page leaving let go going left; toward its place; let go at its place but moving
        for (from, hand, place, opening) in [
            (120.0, 400.0, 0.0, true),
            (120.0, 2500.0, 0.0, true),
            (40.0, 300.0, 0.0, true),
            (300.0, -250.0, 360.0, false),
            (200.0, -900.0, 0.0, true),
            (0.0, 500.0, 0.0, true),
        ] {
            let mut g = Glide::at(from);
            g.release(place, opening, hand, t0);
            // the speed it sets off at is the hand's: no jump
            assert!((g.speed_now(t0) - hand).abs() < 1e-3 * hand.abs(), "{from} {hand}: {}", g.speed_now(t0));
            // and the first instant after it the hand's still (a tenth of a millisecond)
            let early = (g.advance(t0 + Duration::from_micros(100)) - from) / 1e-4;
            assert!((early - hand).abs() < 0.05 * hand.abs(), "{from} {hand}: {early}");
            let mut g = Glide::at(from);
            g.release(place, opening, hand, t0);
            let away = (from - place) * hand > 0.0 || from == place;
            let (mut last, mut peak) = (from, from);
            for k in 1..=120 {
                let v = g.advance(t0 + Duration::from_secs_f32(k as f32 / 60.0));
                if k == 1 {
                    // the first frame goes the way the hand went
                    assert!((v - from) * hand > 0.0, "{from} {hand}: the first frame went {}", v - from);
                }
                // never past its place
                assert!((v - place) * (from - place) >= 0.0 || from == place, "{from} {hand}: past its place at {v}");
                if from == place {
                    assert!((v - place) * hand >= 0.0, "{hand}: past its place at {v}");
                }
                if !g.moving() {
                    assert_eq!(v, place);
                    break;
                }
                assert!(v != last, "{from} {hand}: frame {k} stood still at {v}");
                if (v - place).abs() > (peak - place).abs() {
                    peak = v;
                }
                last = v;
            }
            assert!(!g.moving() && g.value == place, "{from} {hand}: it rests at its place");
            // moving away, it went further out than where it was let go before it turned
            assert_eq!(away, (peak - place).abs() > (from - place).abs(), "{from} {hand}: peak {peak}");
        }
        // `to` keeps its rule: a hand away from the target is not taken (what keeps its own
        // speed is a glide caught mid-way)
        let mut g = Glide::at(120.0);
        g.to(0.0, true, 400.0, t0);
        assert_eq!(g.speed_now(t0), 0.0);
    }

    #[test]
    fn the_rubber_band_and_the_easing_are_those_of_the_design() {
        assert!((rubberband(100.0, 260.0) - 100.0 * 260.0 * 0.55 / (260.0 + 55.0)).abs() < 1e-3);
        assert!(ease(0.0) < 1e-3 && (ease(1.0) - 1.0).abs() < 1e-3 && ease(0.5) > 0.8);
    }
}
