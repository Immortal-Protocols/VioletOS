//! The grille (round 20; os/tape.js in the Faceplate reference): the agent's own screen shows
//! its voice and yours in a field of dots 8 apart, every one of them there, faint, as the
//! grille of a loudspeaker. The two voices run through it from its middle outward, the
//! agent's to the left in accent, yours to the right in ink-1: a column `k` columns from the
//! middle shows the level as it was `k / 14` seconds ago. The middle row is always lit
//! softly: the line the voices stand on. While the agent thinks a bead runs along the middle
//! row from your margin to the agent's, 30 columns a second.
//!
//! Two sizes of the one thing: large (88 high: eleven rows) over an empty conversation,
//! small (the height of the keys at the top: five rows) between the two keys once there is
//! one.
use super::edge::{disc, smooth, Memory, Phase};
use super::SCALE;
use crate::{Canvas, Color};

/// From dot to dot.
const PITCH: f32 = 8.0;
/// Columns a second: how fast a level travels from the middle outward.
const PACE: f32 = 14.0;

pub struct Tape {
    cols: usize,
    rows: usize,
    x0: f32,
    y0: f32,
    /// The agent's voice (0) and yours (1); a level here falls quicker than at the edge, so a
    /// syllable is seen as a syllable.
    voice: [Memory; 2],
    lit: Vec<f32>,
    /// What each dot is going to (drawn as it is when motion is reduced).
    want: Vec<f32>,
    t: f32,
    born: f32,
    pub phase: Phase,
    pub reduced: bool,
}

impl Tape {
    /// A grille `w` × `h` (logical pixels).
    pub fn new(w: f32, h: f32) -> Self {
        let cols = (((w / PITCH).floor() as usize) & !1).max(2);
        let mut rows = ((h / PITCH).floor() as usize).max(1);
        if rows % 2 == 0 {
            rows -= 1;
        }
        let rows = rows.max(1);
        let x0 = (w - (cols - 1) as f32 * PITCH) / 2.0;
        let y0 = (h - (rows - 1) as f32 * PITCH) / 2.0;
        Tape {
            cols,
            rows,
            x0,
            y0,
            voice: [Memory::new(40.0, 16.0), Memory::new(40.0, 16.0)],
            lit: vec![0.0; cols * rows],
            want: vec![0.0; cols * rows],
            t: 0.0,
            born: 0.0,
            phase: Phase::Idle,
            reduced: false,
        }
    }

    /// The grille comes into view again (it is shown over half a second).
    pub fn start(&mut self) {
        self.born = 0.0;
    }

    /// The two voices' levels now, 0 to 1: the agent's and yours.
    pub fn push(&mut self, agent: f32, you: f32) {
        let clean = |v: f32| if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        self.voice[0].level = clean(agent);
        self.voice[1].level = clean(you);
    }

    pub fn step(&mut self, dt: f32) {
        let dt = dt.min(0.05);
        self.t += dt;
        self.born = (self.born + dt / 0.5).min(1.0);
        for v in &mut self.voice {
            v.step(dt);
        }
        let (cols, rows) = (self.cols, self.rows);
        let half = cols / 2;
        let mid = (rows - 1) / 2;
        let reach = mid.max(1) as f32;
        for c in 0..cols {
            let side = if c < half { 0 } else { 1 };
            let k = if side == 0 { half - 1 - c } else { c - half };
            let out = k as f32 / (half.max(2) - 1) as f32;
            let level = if self.phase == Phase::Idle { 0.0 } else { self.voice[side].ago(k as f32 / PACE) };
            let along = (cols - 1 - c) as f32;
            let bead = if self.phase == Phase::Thinking {
                let at = (self.t * 30.0) % (cols as f32 + 12.0) - 6.0;
                ((along - at) * 0.42).cos().max(0.0).powi(6)
            } else {
                0.0
            };
            for r in 0..rows {
                let off = (r as f32 - mid as f32).abs();
                let i = r * cols + c;
                let mut want = smooth(level.powf(1.3) * (reach + 0.5) - off + 0.5) * (1.0 - 0.45 * out);
                if off < 0.5 {
                    want = want.max(if self.phase == Phase::Idle { 0.0 } else { 0.2 * (1.0 - out) + bead });
                }
                self.want[i] = want;
                let rate = if want > self.lit[i] { 30.0 } else { 12.0 };
                self.lit[i] += (want - self.lit[i]) * (1.0 - (-dt * rate).exp());
            }
        }
    }

    /// Something on it still moves by itself (it needs frames).
    pub fn lively(&self) -> bool {
        self.born < 1.0
            || self.phase == Phase::Thinking
            || self.voice.iter().any(|v| v.level > 0.0 || v.now() > 0.001)
            || self.want.iter().zip(&self.lit).any(|(w, l)| (w - l).abs() > 0.004)
    }

    /// Draw it with its top left at `x`, `y`: the grille in `ink` at 0.13, your side in `ink`,
    /// the agent's in `accent`.
    pub fn draw(&self, cv: &mut Canvas, x: f32, y: f32, ink: Color, accent: Color) {
        let show = smooth(self.born);
        let half = self.cols / 2;
        for c in 0..self.cols {
            let side = if c < half { 0 } else { 1 };
            for r in 0..self.rows {
                let (cx, cy) = ((x + self.x0 + PITCH * c as f32) * SCALE, (y + self.y0 + PITCH * r as f32) * SCALE);
                disc(cv, cx, cy, 0.7 * SCALE, ink, 0.13 * show);
                let i = r * self.cols + c;
                let on = if self.reduced { self.want[i] } else { self.lit[i] };
                if on > 0.02 {
                    disc(cv, cx, cy, (0.7 + 0.8 * on) * SCALE, if side == 0 { accent } else { ink }, on.min(1.0) * show);
                }
            }
        }
    }

    #[cfg(test)]
    fn at(&self, r: usize, c: usize) -> f32 {
        self.lit[r * self.cols + c]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(t: &mut Tape, s: f32) {
        for _ in 0..(s * 60.0) as usize {
            t.step(1.0 / 60.0);
        }
    }

    #[test]
    fn the_two_sizes_count_their_dots_as_the_reference() {
        let large = Tape::new(336.0, 88.0);
        assert_eq!((large.cols, large.rows, large.x0, large.y0), (42, 11, 4.0, 4.0));
        let small = Tape::new(224.0, 48.0);
        assert_eq!((small.cols, small.rows, small.x0, small.y0), (28, 5, 4.0, 8.0));
    }

    #[test]
    fn at_rest_the_middle_row_is_the_soft_line_and_the_rest_is_grille() {
        let mut t = Tape::new(336.0, 88.0);
        t.phase = Phase::Listening;
        run(&mut t, 2.0);
        assert!((t.at(5, 20) - 0.5).abs() < 0.01, "{}", t.at(5, 20));
        assert!((t.at(5, 0) - 0.275).abs() < 0.01, "{}", t.at(5, 0));
        assert!(t.at(4, 20) < 0.001 && t.at(0, 0) < 0.001);
        assert!(!t.lively(), "nothing moves at rest: no frames asked for");
    }

    #[test]
    fn your_voice_lights_the_right_half_and_leaves_the_left_at_rest() {
        let mut t = Tape::new(336.0, 88.0);
        t.phase = Phase::Listening;
        for _ in 0..120 {
            t.push(0.0, 1.0);
            t.step(1.0 / 60.0);
        }
        for r in 0..11 {
            assert!(t.at(r, 21) > 0.95, "row {r} of the first column of your side: {}", t.at(r, 21));
        }
        assert!((t.at(5, 20) - 0.5).abs() < 0.02, "the agent's side keeps its line: {}", t.at(5, 20));
        assert!(t.at(4, 20) < 0.01 && t.at(6, 0) < 0.01);
    }

    #[test]
    fn while_the_agent_thinks_a_bead_runs_toward_its_margin() {
        let mut t = Tape::new(336.0, 88.0);
        t.phase = Phase::Thinking;
        run(&mut t, 0.5);
        let peak = |t: &Tape| (0..42).max_by(|&a, &b| t.at(5, a).total_cmp(&t.at(5, b))).unwrap();
        let before = peak(&t);
        run(&mut t, 0.1);
        let after = peak(&t);
        assert!(after < before, "it moves left: {before} -> {after}");
    }
}
