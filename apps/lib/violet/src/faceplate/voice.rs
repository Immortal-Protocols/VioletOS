//! A voice made visible (`fp-voice`, src/components/voice.js). It moves only with real
//! sound, or while the system is really working. Four drawings, one behaviour: bars (twelve
//! small rounded bars that rise with the level and scroll with time), wave (one travelling
//! wave under a bell, with two fainter lines of the same wave), gauge (a short trough whose
//! fill is the level) and lamp (one dot that swells). Where there is no sound nothing is
//! drawn: not a bar, not a point.
use super::tokens::{size, space};
use super::{bounds, look, Roles, SCALE};
use crate::{Canvas, Color};
use std::f32::consts::TAU;

pub const BARS: usize = 12;
/// The box of the bars: twelve bars 3 wide, 2 apart.
pub const BARS_W: f32 = BARS as f32 * 3.0 + (BARS as f32 - 1.0) * space::S2;
pub const HEIGHT: f32 = space::S20;
/// The box of the line.
pub const WAVE_W: f32 = space::S96 - space::S24;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Idle,
    /// Follows the levels given to `push`.
    Wave,
    /// Travels back and forth: understanding, working.
    Think,
}

pub struct Voice {
    pub mode: Mode,
    hist: [f32; BARS],
    level: f32,
    /// The line: how high it swings, its phase, the level it follows.
    amp: f32,
    phase: f32,
    target: f32,
    t: f32,
}

impl Default for Voice {
    fn default() -> Self {
        Self { mode: Mode::Idle, hist: [0.0; BARS], level: 0.0, amp: 0.0, phase: 0.0, target: 0.0, t: 0.0 }
    }
}

impl Voice {
    /// The newest level, 0 to 1. Call it thirty times a second while there is sound.
    pub fn push(&mut self, level: f32) {
        let level = level.clamp(0.0, 1.0);
        self.target = level;
        // the level is eased before it is drawn, so the bars swell and sink instead of flickering
        self.level += (level - self.level) * 0.35;
        self.hist.rotate_left(1);
        self.hist[BARS - 1] = self.level;
    }

    pub fn clear(&mut self) {
        *self = Self { mode: self.mode, ..Self::default() };
    }

    /// Let `dt` seconds pass (the line runs on time, the thinking swell too).
    pub fn advance(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.05);
        self.t += dt;
        let to = match self.mode {
            Mode::Idle => 0.0,
            Mode::Think => 0.36,
            Mode::Wave => self.target,
        };
        self.amp += (to - self.amp) * (1.0 - (-dt * if to > self.amp { 14.0 } else { 4.5 }).exp());
        self.phase += dt * if self.mode == Mode::Think { 5.0 } else { 6.5 + 6.0 * self.amp };
        if self.mode == Mode::Think {
            let at = 0.5 - 0.5 * (self.t / 1.4 * TAU).cos();
            for (i, h) in self.hist.iter_mut().enumerate() {
                *h = 0.75 * (-(i as f32 - at * (BARS as f32 - 1.0)).powi(2) / 3.0).exp();
            }
            self.level = 0.25 + 0.25 * (self.t / 1.4 * TAU * 2.0).sin();
        }
    }

    /// Is anything to be seen or moving.
    pub fn lively(&self) -> bool {
        self.mode != Mode::Idle || self.amp > 0.004 || self.hist.iter().any(|h| *h > 0.004)
    }

    /// Draw it as the system is set (`agentLook`) in a box `HEIGHT` high whose top left is
    /// (x, y). `mirror`: the newest level enters at the left (the voice at the right of a pair).
    pub fn draw(&self, cv: &mut Canvas, x: f32, y: f32, color: Color, mirror: bool, on: &Roles) {
        match look().settings.get("agentLook") {
            "wave" => self.wave(cv, x, y, WAVE_W, color, mirror),
            "gauge" => {
                let (w, h) = (size::CONTROL_LG, space::S12);
                let top = y + (HEIGHT - h) / 2.0;
                super::inner(cv, bounds(x, top, w, h), on.recess);
                let (from, len) = if self.mode == Mode::Think { ((0.5 - 0.5 * (self.t / 1.4 * TAU).cos()) * 0.7, 0.3) } else { (0.0, self.level) };
                if len > 0.004 {
                    let left = if mirror { x + w * (1.0 - from - len) } else { x + w * from };
                    super::inner(cv, bounds(left, top, w * len, h), color);
                }
            }
            "lamp" => {
                if self.lively() {
                    let r = size::LAMP_MD / 2.0 * (0.7 + self.level * 1.3);
                    cv.circle((x + space::S4 + size::LAMP_MD / 2.0) * SCALE, (y + HEIGHT / 2.0) * SCALE, r * SCALE, color);
                }
            }
            _ => self.bars(cv, x, y, color, mirror),
        }
    }

    /// Twelve bars 3 wide, 2 apart, each as high as the level it holds.
    pub fn bars(&self, cv: &mut Canvas, x: f32, y: f32, color: Color, mirror: bool) {
        for (i, level) in self.hist.iter().enumerate() {
            let h = level * HEIGHT;
            if h < 0.5 {
                continue;
            }
            let slot = if mirror { BARS - 1 - i } else { i };
            let left = x + slot as f32 * (3.0 + space::S2);
            cv.round_rect(bounds(left, y + (HEIGHT - h) / 2.0, 3.0, h), space::S2 * SCALE, color);
        }
    }

    /// One travelling wave under a bell that pins both ends to the middle line; the voice
    /// sets how high it swings, never its shape. Two fainter lines of the same wave run with
    /// it. (The "classic" curve of the open-source siriwave.) At rest: one straight line.
    pub fn wave(&self, cv: &mut Canvas, x: f32, y: f32, w: f32, color: Color, mirror: bool) {
        let stroke = size::STROKE_ICON * SCALE;
        let unit = w / 72.0;
        let mid = y + HEIGHT / 2.0;
        if self.amp < 0.004 {
            cv.line(x * SCALE, mid * SCALE, (x + w) * SCALE, mid * SCALE, stroke, color);
            return;
        }
        let at = if self.mode == Mode::Think { 0.85 * (self.t / 1.9 * TAU).sin() } else { 0.0 };
        let under = cv.get(((x + w / 2.0) * SCALE) as i32, (y * SCALE) as i32);
        for (n, (k, opacity)) in [(0.34, 0.2), (-0.6, 0.45), (1.0, 1.0)].into_iter().enumerate() {
            let tone = crate::mix(under, color, opacity);
            let point = |px: f32| {
                let u = px / 18.0 - 2.0;
                let bell = (4.0 / (4.0 + (u - at).powi(4))).powi(4);
                let dy = 8.6 * self.amp * k * bell * (4.4 * u - self.phase - n as f32 * 0.5).sin();
                let px = if mirror { 72.0 - px } else { px };
                ((x + px * unit) * SCALE, (mid - dy * HEIGHT / 20.0) * SCALE)
            };
            let mut px = 0.0;
            let mut last = point(0.0);
            while px < 72.0 {
                px += 1.5;
                let next = point(px);
                cv.line(last.0, last.1, next.0, next.1, stroke, tone);
                last = next;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_draws_nothing_at_all() {
        let voice = Voice::default();
        let mut cv = Canvas::new(200, 80);
        voice.bars(&mut cv, 10.0, 10.0, 0xffff_ffff, false);
        assert!(cv.px.iter().all(|p| *p & 0x00ff_ffff == 0));
        assert!(!voice.lively());
    }

    #[test]
    fn bars_swell_and_scroll_with_time() {
        let mut voice = Voice { mode: Mode::Wave, ..Voice::default() };
        voice.push(1.0);
        assert!((voice.hist[BARS - 1] - 0.35).abs() < 1e-6, "eased, not at once");
        voice.push(0.0);
        assert!(voice.hist[BARS - 2] > voice.hist[BARS - 1], "the older level moved one place on");
        assert_eq!(BARS_W, 58.0);
    }

    #[test]
    fn the_line_rises_quickly_and_falls_slowly() {
        let mut voice = Voice { mode: Mode::Wave, ..Voice::default() };
        voice.push(1.0);
        voice.advance(0.05);
        let up = voice.amp;
        voice.push(0.0);
        voice.advance(0.05);
        assert!(up > 0.45 && up - voice.amp < up * 0.25);
    }
}
