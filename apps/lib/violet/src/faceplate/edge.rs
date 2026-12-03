//! Edge (round 19 as corrected the same evening; os/edge.js in the Faceplate reference,
//! ported as written): the agent's two sides as the system's own dots, set along the edge of
//! the screen in each top corner. The agent at the left in accent, you at the right in the
//! softer ink (`ink-2`), in a field the height of `HEIGHT` that follows the screen's corners.
//!
//! Three rows of dots follow the edge: down the side a little way, round the corner, along
//! the top toward the middle. In every row the dots are six apart along the row's own line,
//! so round the corner an inner row has fewer dots and never closer ones. At rest the outer
//! row is lit faintly near the corner. A voice runs along the rows from the corner outward:
//! a dot is lit as far as the level, as it was when it left the corner, reaches it. While
//! the agent thinks, beads of light run outward along its rows. It does not answer a touch.
use super::SCALE;
use crate::{Canvas, Color};

const HIST: usize = 128;
/// The height of the field.
pub const HEIGHT: f32 = 128.0;
/// The radius of the screen's corners the field follows.
pub const RADIUS: f32 = 24.0;

/// What the agent is doing: what the edge, the grille and the island show.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    Idle,
    Listening,
    Thinking,
    Speaking,
}

/// One side's voice: its level, the level followed (up at `rise` a second, down at `fall`),
/// and what that was over the last frames.
#[derive(Clone)]
pub(super) struct Side {
    pub level: f32,
    pub eased: f32,
    hist: [f32; HIST],
    at: usize,
}

impl Side {
    pub fn new() -> Self {
        Side { level: 0.0, eased: 0.0, hist: [0.0; HIST], at: 0 }
    }
    pub fn follow(&mut self, dt: f32, rise: f32, fall: f32) {
        self.eased += (self.level - self.eased) * (1.0 - (-dt * if self.level > self.eased { rise } else { fall }).exp());
        self.at = (self.at + 1) % HIST;
        self.hist[self.at] = self.eased;
    }
    /// The level as it was when it left the corner: it runs along the edge at about 300 px a second.
    pub fn heard(&self, along: f32) -> f32 {
        self.hist[(self.at + HIST - ((along * 0.2) as usize).min(HIST - 1)) % HIST]
    }
}

/// How many of a voice's past levels are kept, and how many a second (`memory` in os/edge.js).
const MEMORY: usize = 256;
const RATE: f32 = 120.0;

/// A voice remembered: its level followed (up at `up` a second, down at `down`) and what that
/// was, 120 times a second, so that a dot can read the level as it was some time ago.
#[derive(Clone, Copy, Debug)]
pub struct Memory {
    pub level: f32,
    e: f32,
    hist: [f32; MEMORY],
    at: usize,
    acc: f32,
    up: f32,
    down: f32,
}

impl Memory {
    pub fn new(up: f32, down: f32) -> Self {
        Memory { level: 0.0, e: 0.0, hist: [0.0; MEMORY], at: 0, acc: 0.0, up, down }
    }

    pub fn step(&mut self, dt: f32) {
        let rate = if self.level > self.e { self.up } else { self.down };
        self.e += (self.level - self.e) * (1.0 - (-dt * rate).exp());
        self.acc += dt * RATE;
        while self.acc >= 1.0 {
            self.acc -= 1.0;
            self.at = (self.at + 1) % MEMORY;
            self.hist[self.at] = self.e;
        }
    }

    /// The level as it was `s` seconds ago.
    pub fn ago(&self, s: f32) -> f32 {
        let f = (s * RATE).clamp(0.0, (MEMORY - 2) as f32);
        let i = f.floor() as usize;
        let a = self.hist[(self.at + MEMORY - i) % MEMORY];
        let b = self.hist[(self.at + MEMORY - i - 1) % MEMORY];
        a + (b - a) * (f - i as f32)
    }

    pub fn now(&self) -> f32 {
        self.e
    }

    pub fn clear(&mut self) {
        self.hist = [0.0; MEMORY];
        self.e = 0.0;
        self.level = 0.0;
    }
}

impl Default for Memory {
    fn default() -> Self {
        Memory::new(30.0, 7.0)
    }
}

/// `x²(3 − 2x)` on 0 … 1 (`smooth` in os/edge.js).
pub fn smooth(x: f32) -> f32 {
    super::spring::smoothstep(0.0, 1.0, x)
}

/// From dot to dot along a row, and from row to row.
const PITCH: f64 = 6.0;
const ROWS: usize = 3;
/// The outer row, in from the edge.
const FIRST: f64 = 5.0;
/// How far the rows run along the top and down the side, from the middle of the corner.
const TOP: f64 = 150.0;
const SIDE: f64 = 66.0;

#[derive(Clone, Copy, Debug)]
struct Dot {
    /// Its place measured on the outer edge: what the voice's delay and reach are counted by.
    s: f32,
    row: usize,
    x: f32,
    y: f32,
}

pub struct Edge {
    dots: Vec<Dot>,
    lit: [Vec<f32>; 2],
    side: [Side; 2],
    t: f32,
    born: f32,
    width: f32,
    pub phase: Phase,
    /// How far the island is pulled down (0 to 1).
    pub pull: f32,
    /// With reduced motion a dot is lit and goes out without easing.
    pub reduced: bool,
}

impl Edge {
    /// The rows for a screen this wide (logical pixels).
    pub fn new(width: f32) -> Self {
        Self::with(width, RADIUS)
    }

    pub fn with(width: f32, radius: f32) -> Self {
        let r_screen = (radius as f64).max(FIRST + PITCH * ROWS as f64);
        let arc = r_screen * core::f64::consts::FRAC_PI_4;
        let mut dots = Vec::new();
        for row in 0..ROWS {
            // the row's own radius round the corner, and half its arc
            let d = FIRST + row as f64 * PITCH;
            let r = r_screen - d;
            let half = r * core::f64::consts::FRAC_PI_4;
            let mut u = -(SIDE - arc + half);
            while u <= TOP - arc + half {
                // the middle of the arc is a dot's place in every row
                let n = (u / PITCH + 0.5).floor() * PITCH;
                let (x, y, s) = if n > half {
                    (r_screen + (n - half), d, arc + (n - half))
                } else if n < -half {
                    (d, r_screen + (-n - half), -(arc + (-n - half)))
                } else {
                    let th = core::f64::consts::FRAC_PI_4 + n / r;
                    (r_screen - th.cos() * r, r_screen - th.sin() * r, n / r * r_screen)
                };
                dots.push(Dot { s: s as f32, row, x: x as f32, y: y as f32 });
                u += PITCH;
            }
        }
        let n = dots.len();
        Self { dots, lit: [vec![0.0; n], vec![0.0; n]], side: [Side::new(), Side::new()], t: 0.0, born: 0.0, width, phase: Phase::Idle, pull: 0.0, reduced: false }
    }

    /// Dots to a corner.
    pub fn count(&self) -> usize {
        self.dots.len()
    }

    /// The strip has come into view.
    pub fn start(&mut self) {
        self.born = 0.0;
        self.lit.iter_mut().for_each(|l| l.iter_mut().for_each(|v| *v = 0.0));
        self.side = [Side::new(), Side::new()];
    }

    /// The two levels of this moment, 0 to 1: the agent's voice and yours.
    pub fn push(&mut self, agent: f32, you: f32) {
        self.side[0].level = if agent.is_finite() { agent.clamp(0.0, 1.0) } else { 0.0 };
        self.side[1].level = if you.is_finite() { you.clamp(0.0, 1.0) } else { 0.0 };
    }

    /// How far a dot wants to be lit: the level has to reach it, and further along the edge
    /// and further in asks for more.
    fn want(&self, side: usize, dot: &Dot) -> f32 {
        let along = dot.s.abs();
        let far = along / if dot.s > 0.0 { TOP as f32 } else { SIDE as f32 };
        if side == 0 && self.phase == Phase::Thinking {
            (self.t * 5.4 - along / 11.0 - dot.row as f32 * 0.5).sin().max(0.0).powi(3) * (1.0 - far) * if dot.row == 2 { 0.5 } else { 1.0 }
        } else {
            ((self.side[side].heard(along) * 1.3 - far * 0.9 - dot.row as f32 * 0.2) * 3.4).clamp(0.0, 1.0)
        }
    }

    pub fn step(&mut self, dt: f32) {
        self.t += dt;
        self.born = (self.born + dt / 0.5).min(1.0);
        if self.phase == Phase::Idle {
            return;
        }
        for side in 0..2 {
            self.side[side].follow(dt, 40.0, 9.0);
            for i in 0..self.dots.len() {
                let want = self.want(side, &self.dots[i]);
                // lit at once, going out a little slower
                let lit = &mut self.lit[side][i];
                *lit += (want - *lit) * (1.0 - (-dt * if want > *lit { 34.0 } else { 10.0 }).exp());
            }
        }
    }

    /// Draw the rows with the field's top left at (0, top) in logical pixels: filled circles,
    /// `accent` at the left, `ink` (the softer ink of the ground, `ink-2`) at the right.
    pub fn draw(&self, cv: &mut Canvas, top: f32, accent: Color, ink: Color) {
        if self.phase == Phase::Idle {
            return;
        }
        let fade = 1.0 - ((self.pull - 0.3) * 3.2).clamp(0.0, 1.0);
        for side in 0..2 {
            let color = if side == 0 { accent } else { ink };
            for (i, dot) in self.dots.iter().enumerate() {
                let far = dot.s.abs() / if dot.s > 0.0 { TOP as f32 } else { SIDE as f32 };
                let on = if self.reduced { self.want(side, dot) } else { self.lit[side][i] };
                // the edge is marked: the outer row faintly, the others barely
                let rest = if dot.row == 0 { 0.34 * (1.0 - far).max(0.0).powf(1.4) } else { 0.1 * (1.0 - far).max(0.0).powi(2) };
                let foot = if dot.y > HEIGHT - 16.0 { ((HEIGHT - dot.y) / 16.0).max(0.0) } else { 1.0 };
                let alpha = (rest + on).min(1.0) * fade * self.born * foot;
                if alpha < 0.02 {
                    continue;
                }
                let x = if side == 1 { self.width - dot.x } else { dot.x };
                disc(cv, x * SCALE, (top + dot.y) * SCALE, (0.75 + 1.15 * on) * SCALE, color, alpha);
            }
        }
    }
}

/// A filled circle with soft coverage at its rim, drawn over what is there at `alpha`.
pub(super) fn disc(cv: &mut Canvas, cx: f32, cy: f32, r: f32, color: Color, alpha: f32) {
    let (x0, x1) = ((cx - r - 1.0).floor() as i32, (cx + r + 1.0).ceil() as i32);
    let (y0, y1) = ((cy - r - 1.0).floor() as i32, (cy + r + 1.0).ceil() as i32);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
            let cover = (r - d + 0.5).clamp(0.0, 1.0);
            if cover > 0.0 {
                cv.blend(x, y, color, cover * alpha);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACCENT: Color = 0xffe0_683a;
    const INK2: Color = 0xff6b_6862;

    fn run(e: &mut Edge, seconds: f32) {
        for _ in 0..(seconds * 60.0) as usize {
            e.step(1.0 / 60.0);
        }
    }

    #[test]
    fn every_row_has_the_same_six_from_dot_to_dot() {
        let e = Edge::new(360.0);
        for row in 0..ROWS {
            let dots: Vec<&Dot> = e.dots.iter().filter(|d| d.row == row).collect();
            assert!(dots.len() > 25, "{}", dots.len());
            for pair in dots.windows(2) {
                let gap = (pair[1].x - pair[0].x).hypot(pair[1].y - pair[0].y);
                // six along the row's own line (round the corner the chord is a hair shorter)
                assert!((5.6..=6.01).contains(&gap), "row {row}: {gap}");
            }
            // the row keeps its depth: straight down the side and straight along the top
            let depth = 5.0 + 6.0 * row as f32;
            assert!((dots[0].x - depth).abs() < 0.01 && (dots[dots.len() - 1].y - depth).abs() < 0.01);
        }
        // an inner row has fewer dots round the corner, never closer ones
        let per_row: Vec<usize> = (0..ROWS).map(|r| e.dots.iter().filter(|d| d.row == r).count()).collect();
        assert!(per_row[0] > per_row[1] && per_row[1] > per_row[2], "{per_row:?}");
        // rows are six apart
        let on_top: Vec<f32> = (0..ROWS).map(|r| e.dots.iter().filter(|d| d.row == r).last().unwrap().y).collect();
        assert_eq!(on_top, [5.0, 11.0, 17.0]);
    }

    #[test]
    fn at_rest_the_outer_row_marks_the_edge_and_idle_draws_nothing() {
        let mut e = Edge::new(360.0);
        let mut cv = Canvas::new(720, 256);
        e.draw(&mut cv, 0.0, ACCENT, INK2);
        assert!(cv.px.iter().all(|p| p & 0x00ff_ffff == 0));
        e.phase = Phase::Listening;
        e.start();
        run(&mut e, 1.0);
        e.draw(&mut cv, 0.0, ACCENT, INK2);
        let strength = |x: f32, y: f32| (cv.px[(y * 2.0) as usize * 720 + (x * 2.0) as usize] >> 16 & 0xff) as i32;
        // near the corner the outer row is there, the inner ones barely; far along the top it fades out
        let near = e.dots.iter().find(|d| d.row == 0 && d.s > 20.0).unwrap();
        let inner = e.dots.iter().find(|d| d.row == 2 && d.s > 20.0).unwrap();
        let far = e.dots.iter().filter(|d| d.row == 0).last().unwrap();
        assert!(strength(near.x, near.y) > strength(inner.x, inner.y) && strength(inner.x, inner.y) > 0);
        assert!(strength(far.x, far.y) == 0, "the end of the row is gone");
    }

    #[test]
    fn a_voice_lights_the_dots_along_the_edge_as_far_as_it_reaches() {
        let reach = |level: f32| {
            let mut e = Edge::new(360.0);
            e.phase = Phase::Listening;
            e.start();
            e.push(0.0, level);
            run(&mut e, 2.0);
            // only your side
            assert!(e.lit[0].iter().all(|v| *v < 0.01));
            let far = e.dots.iter().zip(&e.lit[1]).filter(|(d, l)| d.row == 0 && d.s > 0.0 && **l > 0.5).map(|(d, _)| d.s).fold(0.0, f32::max);
            let rows = (0..ROWS).filter(|r| e.dots.iter().zip(&e.lit[1]).any(|(d, l)| d.row == *r && *l > 0.5)).count();
            (far, rows)
        };
        let (soft_far, soft_rows) = reach(0.25);
        let (full_far, full_rows) = reach(1.0);
        // a soft voice lights the outer row a short way, a full one all three rows far along the top
        assert!(soft_rows == 1 && soft_far > 0.0 && soft_far < 60.0, "{soft_far} {soft_rows}");
        assert!(full_rows == 3 && full_far > 120.0, "{full_far} {full_rows}");
    }

    #[test]
    fn thinking_runs_beads_outward_on_the_agents_side_only_and_a_pull_fades_the_rows() {
        let mut e = Edge::new(360.0);
        e.phase = Phase::Thinking;
        e.start();
        run(&mut e, 1.5);
        assert!(e.lit[0].iter().any(|v| *v > 0.3) && e.lit[1].iter().all(|v| *v < 0.01));
        e.pull = 0.62;
        let mut cv = Canvas::new(720, 256);
        e.draw(&mut cv, 0.0, ACCENT, INK2);
        assert!(cv.px.iter().all(|p| p & 0x00ff_ffff == 0), "gone at 0.61");
    }
}
