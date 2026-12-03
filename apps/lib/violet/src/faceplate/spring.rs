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

    /// Go to a target from where it is, with a velocity in units a second.
    pub fn to(&mut self, target: f32, velocity: f32) {
        self.target = target;
        self.velocity = velocity;
        self.at = Some(Instant::now());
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

/// The one movement of everything that opens or closes (round 27, `glideTo()` in
/// src/motion/spring.js; tokens `glide`): x(t) = 1 − e^(−t / tau), full speed at the first
/// frame, a long soft end, never past its place. tau is `glide::OPEN` (0.085 s) opening and
/// `glide::CLOSE` (0.07 s) closing. Let go by a hand faster than the curve begins (the way to
/// go / tau), tau is shortened to way / speed, never under `glide::LEAST`: no jump in speed and
/// no bounce. An application out of its tile, a page from the right, a sheet, a menu, the
/// keyboard, search, a notice, the agent's strip and screen all move on it; a key going down,
/// a thing carried and let go, and the power key's bar keep their own springs.
#[derive(Clone, Copy, Default, Debug)]
pub struct Glide {
    pub value: f32,
    pub target: f32,
    from: f32,
    tau: f32,
    at: Option<Instant>,
}

/// The tau of a glide over `way` (any unit) when a hand lets go at `speed` (the same unit a
/// second, in the direction of the way; 0 or against it: none), from the base `tau`.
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
        Self { value, target: value, from: value, tau: super::tokens::glide::OPEN, at: None }
    }

    /// Stand still at a value.
    pub fn set(&mut self, value: f32) {
        *self = Self::at(value);
    }

    /// Glide to `target` from where it is now: opening (tau 0.085 s) or closing (0.07 s),
    /// `speed` the hand's in units a second (signed; 0 when nothing threw it). Caught mid-way,
    /// it goes on from where it is with the speed it had, if that is the faster.
    pub fn to(&mut self, target: f32, opening: bool, speed: f32, now: Instant) {
        self.advance(now);
        let base = if opening { super::tokens::glide::OPEN } else { super::tokens::glide::CLOSE };
        let way = target - self.value;
        let along = |v: f32| if way >= 0.0 { v } else { -v };
        let fastest = along(speed).max(along(self.velocity()));
        self.tau = glide_tau(way, fastest, base);
        self.from = self.value;
        self.target = target;
        self.at = Some(now);
        if way.abs() <= f32::EPSILON {
            self.set(target);
        }
    }

    /// Its speed now, units a second (the curve's: the way left / tau).
    pub fn velocity(&self) -> f32 {
        if self.at.is_none() { 0.0 } else { (self.target - self.value) / self.tau }
    }

    pub fn moving(&self) -> bool {
        self.at.is_some()
    }

    /// Where it is at `now`; it comes to rest once less than half a thousandth of the way is
    /// left, whatever the unit (a 0-to-1 value as much as px), so the end is never a jump.
    pub fn advance(&mut self, now: Instant) -> f32 {
        let Some(t0) = self.at else { return self.value };
        let t = now.saturating_duration_since(t0).as_secs_f32();
        let left = (-t / self.tau).exp();
        self.value = self.target - (self.target - self.from) * left;
        if left < 0.0005 {
            self.set(self.target);
        }
        self.value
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

/// The standard easing of the design, cubic-bezier(0.2, 0, 0, 1), for colour and opacity.
pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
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
    fn a_glide_is_the_exponential_never_passes_and_a_fast_hand_shortens_it() {
        use std::time::Duration;
        let t0 = Instant::now();
        let mut g = Glide::at(0.0);
        g.to(100.0, true, 0.0, t0);
        // 63 % after tau, 95 % after three
        assert!((g.advance(t0 + Duration::from_millis(85)) - 63.2).abs() < 0.5);
        assert!((g.advance(t0 + Duration::from_millis(255)) - 95.0).abs() < 0.5);
        let mut most: f32 = 0.0;
        for ms in (0..2000).step_by(8) {
            most = most.max(g.advance(t0 + Duration::from_millis(ms)));
        }
        assert!(most <= 100.0 && !g.moving());
        // a 0-to-1 value comes to rest without a jump: the last step is under a thousandth
        let mut g = Glide::at(0.0);
        g.to(1.0, false, 0.0, t0);
        let mut last = 0.0f32;
        for ms in (0..1500).step_by(16) {
            let v = g.advance(t0 + Duration::from_millis(ms));
            if !g.moving() {
                assert!(v - last < 0.001, "the end jumped {}", v - last);
                break;
            }
            last = v;
        }
        // closing is quicker; a hand slower than the curve's start leaves tau as it is, a
        // faster one shortens it to way / speed, never under LEAST
        assert_eq!(glide_tau(100.0, 500.0, 0.07), 0.07);
        assert!((glide_tau(100.0, 2000.0, 0.07) - 0.05).abs() < 1e-6);
        assert_eq!(glide_tau(100.0, 100_000.0, 0.07), crate::faceplate::tokens::glide::LEAST);
        assert_eq!(glide_tau(100.0, -5000.0, 0.085), 0.085);
    }

    #[test]
    fn a_glide_caught_mid_way_keeps_its_speed() {
        use std::time::Duration;
        let t0 = Instant::now();
        let mut g = Glide::at(0.0);
        g.to(100.0, true, 0.0, t0);
        let t1 = t0 + Duration::from_millis(40);
        g.advance(t1);
        let v = g.velocity();
        g.to(200.0, true, 0.0, t1);
        assert!(g.velocity() >= v * 0.999, "{} < {v}", g.velocity());
    }

    #[test]
    fn the_rubber_band_and_the_easing_are_those_of_the_design() {
        assert!((rubberband(100.0, 260.0) - 100.0 * 260.0 * 0.55 / (260.0 + 55.0)).abs() < 1e-3);
        assert!(ease(0.0) < 1e-3 && (ease(1.0) - 1.0).abs() < 1e-3 && ease(0.5) > 0.8);
    }
}
