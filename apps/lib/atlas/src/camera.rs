//! The camera of the map (HANDOFF 7.1): metres east and north of the map's origin under the
//! middle of the open map, and the scale in pixels per metre. Screen measures are logical
//! pixels of the whole screen.
use violet::faceplate::{spring::{spring, Motion}, tokens::Spring};
use std::time::Instant;

/// The map lies under the band and runs to the foot of the application's area.
pub const TOP: f32 = 36.0;
pub const BOTTOM: f32 = 796.0;
pub const WIDTH: f32 = 360.0;
pub const HEIGHT: f32 = BOTTOM - TOP;
/// The tray's closed height: the map is centred in what it leaves free.
pub const PEEK: f32 = 148.0;
/// The point of the screen the camera stands over.
pub const MIDDLE: (f32, f32) = (WIDTH / 2.0, TOP + (HEIGHT - PEEK) / 2.0);

/// The scale the map opens at, and comes back to with the first key.
pub const FIRST: f64 = 0.24;
/// The nearest: the street.
pub const NEAREST: f64 = 3.2;
/// The farthest this port goes: the height at which the town has wholly come in. (The
/// reference goes on from here to the whole Earth; see the notes on what is not built.)
pub const FARTHEST: f64 = 0.06;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Camera {
    /// Where a point of the ground stands on the screen.
    pub fn to_px(&self, x: f64, y: f64) -> (f32, f32) {
        (MIDDLE.0 + ((x - self.x) * self.z) as f32, MIDDLE.1 - ((y - self.y) * self.z) as f32)
    }
    /// The point of the ground under a point of the screen.
    pub fn ground(&self, px: f32, py: f32) -> (f64, f64) {
        (self.x + f64::from(px - MIDDLE.0) / self.z, self.y - f64::from(py - MIDDLE.1) / self.z)
    }
    /// Where the camera must stand at the scale `z` so that the ground now under a point of
    /// the screen is still under it (`zoomAt` in os/apps/maps.js, near the ground). (Only the
    /// tests use it now: the map comes closer on `Closer` in maps.rs.)
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn about(&self, px: f32, py: f32, z: f64) -> (f64, f64) {
        let (ox, oy) = (f64::from(px - MIDDLE.0), f64::from(py - MIDDLE.1));
        (self.x + (ox / self.z - ox / z), self.y - (oy / self.z - oy / z))
    }
    /// The ground in view: west, south, east, north, with `pad` pixels to spare.
    pub fn bounds(&self, pad: f32) -> [f64; 4] {
        let (w, n) = self.ground(-pad, TOP - pad);
        let (e, s) = self.ground(WIDTH + pad, BOTTOM + pad);
        [w, s, e, n]
    }
}

/// A scale within what the map has ground for. A gesture may pass the limits a little
/// (the map gives and springs back); a flight may not.
pub fn limited(z: f64, flight: bool) -> f64 {
    if flight { z.clamp(FARTHEST, NEAREST) } else { z.clamp(FARTHEST * 0.8, NEAREST * 1.3) }
}

/// A value on a spring that may be a different one each time it is sent somewhere.
#[derive(Clone, Copy, Debug)]
pub struct Sprung {
    pub motion: Motion,
    /// The spring in use: its response in seconds and its damping ratio.
    spring: (f32, f32),
    pub precision: f32,
}

impl Sprung {
    pub fn at(value: f32, spring: &Spring, precision: f32) -> Self {
        Self { motion: Motion::at(value), spring: (spring.response, spring.damping_ratio), precision }
    }
    pub fn value(&self) -> f32 {
        self.motion.value
    }
    pub fn target(&self) -> f32 {
        self.motion.target
    }
    pub fn set(&mut self, value: f32) {
        self.motion.set(value);
    }
    /// Go there on a spring, with the speed it has.
    pub fn to(&mut self, target: f32, spring: &Spring) {
        let velocity = self.motion.velocity;
        self.thrown(target, velocity, spring);
    }
    /// Go there on a spring, thrown with a speed.
    pub fn thrown(&mut self, target: f32, velocity: f32, spring: &Spring) {
        self.spring = (spring.response, spring.damping_ratio);
        self.motion.to(target, velocity);
    }
    pub fn advance(&mut self, now: Instant) -> bool {
        if !self.motion.moving() {
            return false;
        }
        self.motion.advance(now, &spring(self.spring.0, self.spring.1), self.precision);
        true
    }
}

/// The last moments of a finger's way, for the speed it leaves with.
#[derive(Clone, Debug, Default)]
pub struct Trail {
    points: Vec<(Instant, f32, f32)>,
}

impl Trail {
    pub fn push(&mut self, at: Instant, x: f32, y: f32) {
        self.points.push((at, x, y));
        if self.points.len() > 6 {
            self.points.remove(0);
        }
    }
    /// Pixels a second, if the finger was still moving when it lifted (within 80 ms).
    pub fn speed(&self, now: Instant) -> Option<(f32, f32)> {
        let (first, last) = (self.points.first()?, self.points.last()?);
        if self.points.len() < 2 || now.saturating_duration_since(last.0).as_millis() >= 80 {
            return None;
        }
        let dt = last.0.saturating_duration_since(first.0).as_secs_f32().max(0.016);
        Some(((last.1 - first.1) / dt, (last.2 - first.2) / dt))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_camera_stands_over_the_middle_of_the_open_map() {
        let cam = Camera { x: 100.0, y: -50.0, z: 0.24 };
        assert_eq!(MIDDLE, (180.0, 342.0));
        assert_eq!(cam.to_px(100.0, -50.0), MIDDLE);
        // north is up, east is right
        let (px, py) = cam.to_px(200.0, 50.0);
        assert!((px - 204.0).abs() < 1e-4 && (py - 318.0).abs() < 1e-4);
        let (x, y) = cam.ground(px, py);
        assert!((x - 200.0).abs() < 1e-3 && (y - 50.0).abs() < 1e-3);
    }

    #[test]
    fn coming_closer_keeps_the_ground_under_the_finger() {
        let cam = Camera { x: 0.0, y: 0.0, z: 0.24 };
        let finger = (250.0, 200.0);
        let under = cam.ground(finger.0, finger.1);
        let (x, y) = cam.about(finger.0, finger.1, 0.24 * 2.4);
        let nearer = Camera { x, y, z: 0.24 * 2.4 };
        let (px, py) = nearer.to_px(under.0, under.1);
        assert!((px - finger.0).abs() < 1e-3 && (py - finger.1).abs() < 1e-3);
    }

    #[test]
    fn the_scale_stays_within_what_there_is_ground_for() {
        assert_eq!(limited(10.0, true), NEAREST);
        assert_eq!(limited(0.001, true), FARTHEST);
        assert!(limited(10.0, false) > NEAREST && limited(0.001, false) < FARTHEST);
        assert_eq!(limited(0.5, false), 0.5);
    }
}
