//! Edge (round 20, with round 21's listening; os/edge.js at ba503af, ported as written): the
//! agent's two sides as the system's own dots, set along the edge of the screen in each top
//! corner. The agent at the left in accent, you at the right in the softer ink (`ink-2`), in a
//! field the height of `HEIGHT` that follows the screen's corners.
//!
//! Two rows of fine dots follow the edge, 4 and 8.5 in from it: down the side a little way,
//! round the corner, along the top toward the middle. In every row the dots are five apart
//! along the row's own line, so round the corner the inner row has fewer dots and never closer
//! ones. A dot at rest is 1.2 across, a lit one 2.3: light is what changes. At rest the outer
//! row is marked faintly near the corner. A voice runs along the rows from the corner outward
//! at 320 px a second, read from a history kept in time. While it listens the agent's side is
//! lit softly near the corner and breathes, once in five seconds; it does not move with sound
//! (round 21, `interactions::edge_listening`). While the agent thinks, beads of light run
//! outward along its rows. It does not answer a touch.
use super::interactions::edge_listening;
use super::SCALE;
use crate::{Canvas, Color};

/// The height of the field (the reference's canvas, `os-sides`, is 64 high).
pub const HEIGHT: f32 = 64.0;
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

/// From dot to dot along the edge · rows · the outer row, in from the edge · from row to row.
const PITCH: f64 = 5.0;
const ROWS: usize = 2;
const FIRST: f64 = 4.0;
const GAP: f64 = 4.5;
/// How far the rows run along the top and down the side, from the middle of the corner.
const TOP: f64 = 104.0;
const SIDE: f64 = 50.0;
/// The radius of a dot at rest and fully lit.
const REST: f32 = 0.6;
const LIT: f32 = 1.15;
/// How fast a voice runs along the edge (px a second).
const SPEED: f32 = 320.0;

#[derive(Clone, Copy, Debug)]
struct Dot {
    /// How far along the outer edge from the middle of the corner (what the voice's delay is
    /// counted by), and that as a share of the row's run.
    a: f32,
    far: f32,
    row: usize,
    x: f32,
    y: f32,
    /// The row fades out over its last fifth.
    end: f32,
}

pub struct Edge {
    dots: Vec<Dot>,
    lit: [Vec<f32>; 2],
    /// What each dot asks for at this moment, and its glow (for reduced motion and the draw).
    want: [Vec<f32>; 2],
    glow: [Vec<f32>; 2],
    side: [Memory; 2],
    t: f32,
    born: f32,
    width: f32,
    pub phase: Phase,
    /// With reduced motion a dot is lit and goes out without easing.
    pub reduced: bool,
}

impl Edge {
    /// The rows for a screen this wide (logical pixels).
    pub fn new(width: f32) -> Self {
        Self::with(width, RADIUS)
    }

    pub fn with(width: f32, radius: f32) -> Self {
        let r_screen = (radius as f64).max(FIRST + GAP * ROWS as f64 + 2.0);
        let arc = r_screen * core::f64::consts::FRAC_PI_4;
        let mut dots = Vec::new();
        for row in 0..ROWS {
            // the row's own radius round the corner, and half its arc
            let d = FIRST + row as f64 * GAP;
            let r = r_screen - d;
            let half = r * core::f64::consts::FRAC_PI_4;
            let mut u = -(SIDE - arc + half);
            while u <= TOP - arc + half {
                // the middle of the arc is a dot's place in every row
                let n = (u / PITCH).round() * PITCH;
                let (x, y, s) = if n > half {
                    (r_screen + (n - half), d, arc + (n - half))
                } else if n < -half {
                    (d, r_screen + (-n - half), -(arc + (-n - half)))
                } else {
                    let th = core::f64::consts::FRAC_PI_4 + n / r;
                    (r_screen - th.cos() * r, r_screen - th.sin() * r, n / r * r_screen)
                };
                let a = s.abs() as f32;
                let far = a / if s > 0.0 { TOP as f32 } else { SIDE as f32 };
                dots.push(Dot { a, far, row, x: x as f32, y: y as f32, end: ((1.0 - far) / 0.2).min(1.0) });
                u += PITCH;
            }
        }
        let n = dots.len();
        let zero = || [vec![0.0; n], vec![0.0; n]];
        Self { dots, lit: zero(), want: zero(), glow: [vec![1.0; n], vec![1.0; n]], side: [Memory::default(), Memory::default()], t: 0.0, born: 0.0, width, phase: Phase::Idle, reduced: false }
    }

    /// Dots to a corner.
    pub fn count(&self) -> usize {
        self.dots.len()
    }

    /// The edge has come into view.
    pub fn start(&mut self) {
        self.born = 0.0;
        self.lit.iter_mut().for_each(|l| l.iter_mut().for_each(|v| *v = 0.0));
        self.side.iter_mut().for_each(Memory::clear);
    }

    /// The two levels of this moment, 0 to 1: the agent's voice and yours.
    pub fn push(&mut self, agent: f32, you: f32) {
        self.side[0].level = if agent.is_finite() { agent.clamp(0.0, 1.0) } else { 0.0 };
        self.side[1].level = if you.is_finite() { you.clamp(0.0, 1.0) } else { 0.0 };
    }

    /// One frame of `dt` seconds (at most 0.05 is counted, as the reference does).
    pub fn step(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.05);
        self.t += dt;
        self.born = (self.born + dt / 0.45).min(1.0);
        if self.phase == Phase::Idle {
            return;
        }
        // the agent is there while it listens: lit softly near the corner, breathing
        let breath = edge_listening::REACH + edge_listening::BREATH * (self.t * core::f32::consts::TAU / edge_listening::PERIOD).sin();
        for sd in 0..2 {
            self.side[sd].step(dt);
            let thinking = sd == 0 && self.phase == Phase::Thinking;
            for i in 0..self.dots.len() {
                let Dot { a, far, row, .. } = self.dots[i];
                let row_f = row as f32;
                let (mut want, mut glow) = if thinking {
                    let wave = 0.5 + 0.5 * (((a - self.t * 84.0) / 44.0 - row_f * 0.12) * core::f32::consts::TAU).cos();
                    (wave.powi(5) * (1.0 - far).max(0.0).powf(0.7) * if row > 0 { 0.7 } else { 1.0 }, 1.0)
                } else {
                    // what the voice was when it left the corner; the inner row a moment later
                    let lv = self.side[sd].ago(a / SPEED + row_f * 0.02);
                    (smooth((lv * 1.3 - far - row_f * 0.12) / 0.2), 0.62 + 0.38 * (lv * 1.4).min(1.0))
                };
                // round 27: while it listens only the outer row is lit, on its side and on yours
                // (yours in ink, at you::BRIGHT); the rows further in are only marked
                if row == 0 {
                    let bright = if sd == 0 { edge_listening::BRIGHT } else { edge_listening::you::BRIGHT };
                    let here = bright * smooth((breath - far) / edge_listening::SOFT);
                    if here > want * glow {
                        want = here;
                        glow = 1.0;
                    }
                }
                self.want[sd][i] = want;
                self.glow[sd][i] = glow;
                let lit = &mut self.lit[sd][i];
                *lit += (want - *lit) * (1.0 - (-dt * if want > *lit { 28.0 } else { 9.0 }).exp());
            }
        }
    }

    /// Draw the rows with the field's top left at (0, top) in logical pixels: filled circles,
    /// `accent` at the left, `ink` (the softer ink of what lies under them, `ink-2`) at the right.
    pub fn draw(&self, cv: &mut Canvas, top: f32, accent: Color, ink: Color) {
        if self.phase == Phase::Idle {
            return;
        }
        let show = smooth(self.born);
        for sd in 0..2 {
            let color = if sd == 0 { accent } else { ink };
            for (i, dot) in self.dots.iter().enumerate() {
                let on = if self.reduced { self.want[sd][i] } else { self.lit[sd][i] };
                // the agent's side at rest is marked more strongly than yours (round 24)
                let f1 = (1.0 - dot.far).max(0.0);
                let rest = match (sd, dot.row) {
                    (0, 0) => edge_listening::MARKED[0] * f1.powf(0.9),
                    (0, _) => edge_listening::MARKED[1] * f1.powf(1.2),
                    (_, 0) => 0.36 * f1.powf(1.2),
                    _ => 0.18 * f1.powf(1.6),
                };
                let alpha = (rest + on * self.glow[sd][i]).min(1.0) * show * dot.end;
                if alpha < 0.02 {
                    continue;
                }
                let x = if sd == 1 { self.width - dot.x } else { dot.x };
                disc(cv, x * SCALE, (top + dot.y) * SCALE, (REST + (LIT - REST) * on) * SCALE, color, alpha);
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
    fn two_rows_five_apart_along_their_own_line() {
        let e = Edge::new(360.0);
        for row in 0..ROWS {
            let dots: Vec<&Dot> = e.dots.iter().filter(|d| d.row == row).collect();
            assert!(dots.len() > 25, "{}", dots.len());
            for pair in dots.windows(2) {
                let gap = (pair[1].x - pair[0].x).hypot(pair[1].y - pair[0].y);
                // five along the row's own line (round the corner the chord is a hair shorter)
                assert!((4.7..=5.01).contains(&gap), "row {row}: {gap}");
            }
            // the row keeps its depth: straight down the side and straight along the top
            let depth = 4.0 + 4.5 * row as f32;
            assert!((dots[0].x - depth).abs() < 0.01 && (dots[dots.len() - 1].y - depth).abs() < 0.01);
        }
        let per_row: Vec<usize> = (0..ROWS).map(|r| e.dots.iter().filter(|d| d.row == r).count()).collect();
        assert!(per_row[0] > per_row[1], "{per_row:?}");
        // nothing reaches 10 in from the top edge along the top, or below the field
        assert!(e.dots.iter().all(|d| d.y < HEIGHT && (d.x < 24.0 || d.y < 10.0)));
    }

    #[test]
    fn idle_draws_nothing() {
        let mut e = Edge::new(360.0);
        let mut cv = Canvas::new(720, 128);
        run(&mut e, 1.0);
        e.draw(&mut cv, 0.0, ACCENT, INK2);
        assert!(cv.px.iter().all(|p| p & 0x00ff_ffff == 0));
    }

    #[test]
    fn listening_the_agents_side_is_lit_softly_and_breathes_without_sound() {
        let mut e = Edge::new(360.0);
        e.phase = Phase::Listening;
        e.start();
        run(&mut e, 3.0);
        // the agent's side, silent: at least 0.58 · smooth((0.5 + breath − far − 0.1 row) / 0.3)
        let near = e.dots.iter().position(|d| d.row == 0 && d.a < 1.0).unwrap();
        assert!(e.lit[0][near] > 0.5 && e.lit[0][near] <= edge_listening::BRIGHT + 0.001, "{}", e.lit[0][near]);
        let far = e.dots.iter().position(|d| d.row == 0 && d.far > 0.7).unwrap();
        assert!(e.lit[0][far] < 0.01);
        // your side is only marked
        assert!(e.lit[1].iter().all(|v| *v < 0.01));
        // it breathes: the reach moves with sin(1.25 t)
        let lit_now: f32 = e.lit[0].iter().sum();
        run(&mut e, 2.5);
        let lit_later: f32 = e.lit[0].iter().sum();
        assert!((lit_now - lit_later).abs() > 0.05, "{lit_now} {lit_later}");
        // sound on your side does not move the agent's
        let before = e.lit[0].clone();
        e.push(0.0, 1.0);
        run(&mut e, 0.02);
        let moved = e.lit[0].iter().zip(&before).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(moved < 0.05, "{moved}");
    }

    #[test]
    fn a_voice_runs_along_the_edge_and_wins_where_it_asks_for_more() {
        let reach = |level: f32| {
            let mut e = Edge::new(360.0);
            e.phase = Phase::Speaking;
            e.start();
            e.push(level, 0.0);
            run(&mut e, 2.0);
            e.dots.iter().zip(&e.lit[0]).filter(|(d, l)| d.row == 0 && **l > 0.62).map(|(d, _)| d.a).fold(0.0, f32::max)
        };
        // the soft floor reaches about half way; a full voice lights the row further out
        assert!(reach(1.0) > reach(0.0) + 20.0, "{} {}", reach(1.0), reach(0.0));
    }

    #[test]
    fn thinking_runs_beads_outward_on_the_agents_side_only() {
        let mut e = Edge::new(360.0);
        e.phase = Phase::Thinking;
        e.start();
        run(&mut e, 1.5);
        // beyond the listening floor (which ends about half way) a bead is lit
        assert!(e.dots.iter().zip(&e.lit[0]).any(|(d, v)| d.far > 0.5 && *v > 0.2) && e.lit[1].iter().all(|v| *v < 0.01));
        let mut cv = Canvas::new(720, 128);
        e.draw(&mut cv, 0.0, ACCENT, INK2);
        assert!(cv.px.iter().any(|p| p & 0x00ff_ffff != 0));
    }
}
