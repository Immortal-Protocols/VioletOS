//! (8 Dec) The agent's ring (faceplate os/ring.js, a port of the Mac companion's Ring.swift): grains on
//! a circle that breathe, listen, think, speak. Placeholder until the full port: a still ring of
//! grains, so the parts that carry it (the keys "Build with Violet", "Add a setting", "Make a
//! mixtape"; the agent's screen) can be built and placed now.
use super::SCALE;
use crate::{Canvas, Color};

/// What the ring is doing (os/ring.js modes).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Idle,
    Listen,
    Think,
    Speak,
    Build,
    Load,
    /// the calm ring inside a key (round 41: "too fast; do another custom animation for it")
    Hand,
}

/// Draw the ring centred at (cx, cy) points, `size` points across, at `t` seconds, in `ink`.
pub fn draw(cv: &mut Canvas, cx: f32, cy: f32, size: f32, mode: Mode, t: f64, ink: Color) {
    let _ = mode;
    let r = size * 0.42;
    let n = 28;
    for i in 0..n {
        let a = i as f32 / n as f32 * std::f32::consts::TAU + t as f32 * 0.6;
        let (x, y) = (cx + a.cos() * r, cy + a.sin() * r);
        cv.circle(x * SCALE, y * SCALE, (size * 0.03).max(0.6) * SCALE, ink);
    }
}

/// Whether the ring moves at `t` (it always does unless motion is reduced): the caller keeps
/// drawing frames while this is true.
pub fn moving(mode: Mode) -> bool {
    !matches!(mode, Mode::Idle) || true
}
