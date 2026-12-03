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

/// The one movement of everything that opens or closes: a page from the right, a sheet, a menu,
/// the keyboard, search, a notice, the agent's strip and screen. Round 27 made it the
/// exponential 1 − e^(−t / tau), full speed at the first frame; on the phone the owner found
/// every movement "less smooth ... worse easing" with it (3 December), so here it is again
/// what it was before that round: a critically damped spring of 0.35 s opening (0.32 s
/// closing) that starts from rest, or from the hand's speed when a hand threw it. It never
/// passes its place (the hand's speed is held under what would carry it past) and it has no
/// bounce. A key going down, a thing carried and let go, and the power key's bar keep their
/// own springs.
#[derive(Clone, Copy, Default, Debug)]
pub struct Glide {
    pub value: f32,
    pub target: f32,
    /// where it stood, less the target, and its speed, when it set off
    d: f32,
    v0: f32,
    /// the spring's angular frequency, 2π / response
    w: f32,
    at: Option<Instant>,
}

/// The response of the glide, seconds: opening and closing.
pub const GLIDE_OPEN: f32 = 0.35;
pub const GLIDE_CLOSE: f32 = 0.32;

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
        Self { value, target: value, d: 0.0, v0: 0.0, w: std::f32::consts::TAU / GLIDE_OPEN, at: None }
    }

    /// Stand still at a value.
    pub fn set(&mut self, value: f32) {
        *self = Self::at(value);
    }

    /// Glide to `target` from where it is now, opening or closing; `speed` the hand's in units
    /// a second (signed; 0 when nothing threw it). Caught mid-way it goes on from where it is
    /// with the speed it has (or the hand's, if that is faster the right way).
    pub fn to(&mut self, target: f32, opening: bool, speed: f32, now: Instant) {
        self.advance(now);
        let now_speed = self.velocity();
        let d = self.value - target;
        if d.abs() <= f32::EPSILON && now_speed.abs() <= f32::EPSILON {
            self.set(target);
            return;
        }
        let w = std::f32::consts::TAU / if opening { GLIDE_OPEN } else { GLIDE_CLOSE };
        // the way is −d: a speed along it helps; the most that never carries it past is w·|d|
        let along = |v: f32| if d <= 0.0 { v } else { -v };
        let fastest = along(speed).max(along(now_speed)).clamp(0.0, w * d.abs());
        self.v0 = if d <= 0.0 { fastest } else { -fastest };
        self.d = d;
        self.w = w;
        self.target = target;
        self.at = Some(now);
    }

    /// Its speed now, units a second.
    pub fn velocity(&self) -> f32 {
        let Some(t0) = self.at else { return 0.0 };
        let t = Instant::now().saturating_duration_since(t0).as_secs_f32();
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
        // (never past where it set off nor past its place: an f32 ulp of the closed form in
        // the first microseconds would otherwise be)
        let x = if d >= 0.0 { x.clamp(0.0, d) } else { x.clamp(d, 0.0) };
        self.value = self.target + x;
        let way = d.abs().max(1e-6);
        if x.abs() < 0.0005 * way && self.speed_at(t).abs() < 0.01 * way * w {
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
        assert_eq!(glide_tau(100.0, 500.0, 0.07), 0.07);
        assert!((glide_tau(100.0, 2000.0, 0.07) - 0.05).abs() < 1e-6);
    }

    #[test]
    fn the_rubber_band_and_the_easing_are_those_of_the_design() {
        assert!((rubberband(100.0, 260.0) - 100.0 * 260.0 * 0.55 / (260.0 + 55.0)).abs() < 1e-3);
        assert!(ease(0.0) < 1e-3 && (ease(1.0) - 1.0).abs() < 1e-3 && ease(0.5) > 0.8);
    }
}
