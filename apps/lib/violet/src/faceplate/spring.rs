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
    fn the_rubber_band_and_the_easing_are_those_of_the_design() {
        assert!((rubberband(100.0, 260.0) - 100.0 * 260.0 * 0.55 / (260.0 + 55.0)).abs() < 1e-3);
        assert!(ease(0.0) < 1e-3 && (ease(1.0) - 1.0).abs() < 1e-3 && ease(0.5) > 0.8);
    }
}
