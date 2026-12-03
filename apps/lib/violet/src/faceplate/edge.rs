//! Edge (round 20, with round 21's listening and round 27's rows; os/edge.js at a445383,
//! ported as written): the agent's two sides as the system's own dots, set along the edge of
//! the screen in each top corner. The agent at the left in accent, you at the right in the
//! print of what lies under them (`ink-1`, round 27), in a field the height of `HEIGHT` that
//! follows the screen's corners.
//!
//! Two rows of fine dots follow the edge (`interactions::edge_rows::two`: 4 and 8.5 in from
//! it), or three of slightly smaller dots (`three`: 3.2, 6.7 and 10.2 in; the setting
//! `edgeRows`): down the side a little way, round the corner, along the top toward the middle.
//! In every row the dots are a pitch apart along the row's own line, so round the corner an
//! inner row has fewer dots and never closer ones. Light is what changes a dot, and its size
//! with it (0.6 to 1.15 in two rows). Every row's dots are `INNER` (0.8) the size of the row
//! outside it, lit or not. A voice runs along the rows from the corner outward at 320 px a
//! second, read from a history kept in time. While it only listens the outer row alone is lit
//! (bright 0.94 over 0.8 of its reach, breathing once in five seconds) and the rows further in
//! are only marked; your side is there in the same way, in ink (0.72; marked 0.2 and 0.12).
//! It does not move with sound until someone speaks (`interactions::edge_listening`). While
//! the agent thinks, beads of light run outward along its rows. It does not answer a touch.
use super::interactions::{edge_listening, edge_rows};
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

/// The rows of the edge (`interactions.edgeRows`): how many, from dot to dot along the edge,
/// the outer row in from the edge, from row to row, and a dot's radius at rest and fully lit.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rows {
    pub rows: usize,
    pub pitch: f32,
    pub first: f32,
    pub gap: f32,
    pub rest: f32,
    pub lit: f32,
}

impl Rows {
    /// Two rows: the form in use.
    pub const TWO: Rows = Rows { rows: edge_rows::two::ROWS as usize, pitch: edge_rows::two::PITCH, first: edge_rows::two::FIRST, gap: edge_rows::two::GAP, rest: edge_rows::two::REST, lit: edge_rows::two::LIT };
    /// Three rows of slightly smaller dots, to try (round 27).
    pub const THREE: Rows = Rows { rows: edge_rows::three::ROWS as usize, pitch: edge_rows::three::PITCH, first: edge_rows::three::FIRST, gap: edge_rows::three::GAP, rest: edge_rows::three::REST, lit: edge_rows::three::LIT };

    /// The rows the look in use asks for (the setting `edgeRows`).
    pub fn chosen() -> Rows {
        if super::look().is("edgeRows", "three") { Rows::THREE } else { Rows::TWO }
    }
}

/// How far the rows run along the top and down the side, from the middle of the corner.
const TOP: f64 = 104.0;
const SIDE: f64 = 50.0;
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
    rows: Rows,
    radius: f32,
    /// Made with `new`: the rows follow the setting, read again each time the edge comes into
    /// view.
    follows: bool,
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
    /// The rows for a screen this wide (logical pixels), as many as the setting `edgeRows`
    /// asks for each time the edge comes into view (`start`).
    pub fn new(width: f32) -> Self {
        Self { follows: true, ..Self::with_rows(width, RADIUS, Rows::chosen()) }
    }

    /// Two rows, whatever the setting.
    pub fn with(width: f32, radius: f32) -> Self {
        Self::with_rows(width, radius, Rows::TWO)
    }

    pub fn with_rows(width: f32, radius: f32, rows: Rows) -> Self {
        let dots = Self::lay(radius, rows);
        let n = dots.len();
        let zero = || [vec![0.0; n], vec![0.0; n]];
        Self { dots, rows, radius, follows: false, lit: zero(), want: zero(), glow: [vec![1.0; n], vec![1.0; n]], side: [Memory::default(), Memory::default()], t: 0.0, born: 0.0, width, phase: Phase::Idle, reduced: false }
    }

    /// The rows it has.
    pub fn rows(&self) -> Rows {
        self.rows
    }

    /// The dots of one corner. Each row is laid out along its own line: straight down the
    /// side, round the corner on its own radius, straight along the top, counted from the
    /// middle of its arc, the same pitch from dot to dot in every row.
    fn lay(radius: f32, rows: Rows) -> Vec<Dot> {
        let (pitch, first, gap) = (rows.pitch as f64, rows.first as f64, rows.gap as f64);
        let r_screen = (radius as f64).max(first + gap * rows.rows as f64 + 2.0);
        let arc = r_screen * core::f64::consts::FRAC_PI_4;
        let mut dots = Vec::new();
        for row in 0..rows.rows {
            // the row's own radius round the corner, and half its arc
            let d = first + row as f64 * gap;
            let r = r_screen - d;
            let half = r * core::f64::consts::FRAC_PI_4;
            let mut u = -(SIDE - arc + half);
            while u <= TOP - arc + half {
                // the middle of the arc is a dot's place in every row
                let n = (u / pitch).round() * pitch;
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
                u += pitch;
            }
        }
        dots
    }

    /// Dots to a corner.
    pub fn count(&self) -> usize {
        self.dots.len()
    }

    /// The edge has come into view.
    pub fn start(&mut self) {
        if self.follows && Rows::chosen() != self.rows {
            *self = Self { follows: true, phase: self.phase, reduced: self.reduced, ..Self::with_rows(self.width, self.radius, Rows::chosen()) };
        }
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
        for sd in 0..2 {
            // the agent is there while it listens: its outer row lit softly near the corner,
            // breathing slowly, and yours the same (round 27); the two sides out of step
            let reach = if sd == 0 { edge_listening::REACH } else { edge_listening::you::REACH };
            let breath = reach + edge_listening::BREATH * (self.t * core::f32::consts::TAU / edge_listening::PERIOD + sd as f32 * 1.6).sin();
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
                    // round 29: the inner rows reach nearly as far (0.04 less a row; was 0.12)
                    let lv = self.side[sd].ago(a / SPEED + row_f * 0.02);
                    (smooth((lv * 1.3 - far - row_f * 0.04) / 0.2), 0.62 + 0.38 * (lv * 1.4).min(1.0))
                };
                // round 27: while it listens only the outer row is lit, on its side and on yours
                // (yours in ink, at you::BRIGHT); the rows further in are only marked. Round 29:
                // while the agent speaks every row of its side is lit, the voice running through
                if (row as f32) < edge_listening::ROWS || (sd == 0 && self.phase == Phase::Speaking) {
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
    /// `accent` at the left, `ink` (the print of what lies under them, `ink-1`) at the right.
    pub fn draw(&self, cv: &mut Canvas, top: f32, accent: Color, ink: Color) {
        if self.phase == Phase::Idle {
            return;
        }
        let show = smooth(self.born);
        let Rows { rest: small, lit: large, .. } = self.rows;
        for sd in 0..2 {
            let color = if sd == 0 { accent } else { ink };
            let marked = if sd == 0 { edge_listening::MARKED } else { edge_listening::you::MARKED };
            for (i, dot) in self.dots.iter().enumerate() {
                let on = if self.reduced { self.want[sd][i] } else { self.lit[sd][i] };
                // every row is marked, fading along the edge, an inner row less and sooner
                let f1 = (1.0 - dot.far).max(0.0);
                let rest = marked[dot.row.min(marked.len() - 1)] * f1.powf(0.9 + dot.row as f32 * 0.3);
                let alpha = (rest + on * self.glow[sd][i]).min(1.0) * show * dot.end;
                if alpha < 0.02 {
                    continue;
                }
                let x = if sd == 1 { self.width - dot.x } else { dot.x };
                // every row's dots 0.8 the size of the row outside it, lit or not
                let r = (small + (large - small) * on) * edge_listening::INNER.powi(dot.row as i32);
                disc(cv, x * SCALE, (top + dot.y) * SCALE, r * SCALE, color, alpha);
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
    const INK: Color = 0xff1f_1d1c;

    fn run(e: &mut Edge, seconds: f32) {
        for _ in 0..(seconds * 60.0) as usize {
            e.step(1.0 / 60.0);
        }
    }

    #[test]
    fn rows_a_pitch_apart_along_their_own_line() {
        for rows in [Rows::TWO, Rows::THREE] {
            let e = Edge::with_rows(360.0, RADIUS, rows);
            assert_eq!(e.rows(), rows);
            for row in 0..rows.rows {
                let dots: Vec<&Dot> = e.dots.iter().filter(|d| d.row == row).collect();
                assert!(dots.len() > 25, "{}", dots.len());
                for pair in dots.windows(2) {
                    let gap = (pair[1].x - pair[0].x).hypot(pair[1].y - pair[0].y);
                    // a pitch along the row's own line (round the corner the chord is a hair shorter)
                    assert!((rows.pitch * 0.93..=rows.pitch + 0.01).contains(&gap), "row {row}: {gap}");
                }
                // the row keeps its depth: straight down the side and straight along the top
                let depth = rows.first + rows.gap * row as f32;
                assert!((dots[0].x - depth).abs() < 0.01 && (dots[dots.len() - 1].y - depth).abs() < 0.01);
            }
            let per_row: Vec<usize> = (0..rows.rows).map(|r| e.dots.iter().filter(|d| d.row == r).count()).collect();
            assert!(per_row.windows(2).all(|p| p[0] > p[1]), "{per_row:?}");
            // nothing reaches 12 in from the top edge along the top, even lit, or below the field
            assert!(e.dots.iter().all(|d| d.y < HEIGHT && (d.x < 24.0 || d.y + rows.lit < 12.0)), "{rows:?}");
        }
        // the numbers of round 27: two rows 4 and 8.5 in, three 3.2, 6.7 and 10.2
        assert_eq!((Rows::TWO.rows, Rows::TWO.pitch, Rows::TWO.first, Rows::TWO.gap, Rows::TWO.rest, Rows::TWO.lit), (2, 5.0, 4.0, 4.5, 0.6, 1.15));
        assert_eq!((Rows::THREE.rows, Rows::THREE.pitch, Rows::THREE.first, Rows::THREE.gap, Rows::THREE.rest, Rows::THREE.lit), (3, 4.2, 3.2, 3.5, 0.5, 0.95));
        // with the default look, two
        assert_eq!(Edge::with(360.0, RADIUS).rows(), Rows::TWO);
    }

    #[test]
    fn an_edge_made_with_new_follows_the_setting_each_time_it_comes_into_view() {
        use crate::faceplate::look::{hold_look, settings_from, wear};
        let _look = hold_look();
        wear(settings_from(&[]));
        let mut e = Edge::new(360.0);
        assert_eq!(e.rows(), Rows::TWO);
        // the owner chooses three rows: the edge takes them when it next comes into view, and
        // keeps what it is doing
        wear(settings_from(&[("edgeRows", "three")]));
        e.phase = Phase::Listening;
        e.start();
        assert_eq!((e.rows(), e.phase), (Rows::THREE, Phase::Listening));
        assert_eq!(e.dots.iter().map(|d| d.row).max(), Some(2));
        assert!(e.lit.iter().chain(&e.want).chain(&e.glow).all(|v| v.len() == e.dots.len()));
        run(&mut e, 0.5);
        // one made with `with` stays at two whatever the setting
        let mut fixed = Edge::with(360.0, RADIUS);
        fixed.start();
        assert_eq!(fixed.rows(), Rows::TWO);
        wear(settings_from(&[]));
        e.start();
        assert_eq!(e.rows(), Rows::TWO);
    }

    #[test]
    fn idle_draws_nothing() {
        let mut e = Edge::with(360.0, RADIUS);
        let mut cv = Canvas::new(720, 128);
        run(&mut e, 1.0);
        e.draw(&mut cv, 0.0, ACCENT, INK);
        assert!(cv.px.iter().all(|p| p & 0x00ff_ffff == 0));
    }

    #[test]
    fn listening_only_the_outer_row_is_lit_on_both_sides_and_breathes_without_sound() {
        for rows in [Rows::TWO, Rows::THREE] {
            let mut e = Edge::with_rows(360.0, RADIUS, rows);
            e.phase = Phase::Listening;
            e.start();
            run(&mut e, 3.0);
            let near = |row: usize| e.dots.iter().position(|d| d.row == row && d.a < 1.0).unwrap();
            // the agent's outer row, silent: bright near the corner, at most BRIGHT
            assert!(e.lit[0][near(0)] > 0.8 && e.lit[0][near(0)] <= edge_listening::BRIGHT + 0.001, "{}", e.lit[0][near(0)]);
            // yours the same, at you::BRIGHT
            assert!(e.lit[1][near(0)] > 0.6 && e.lit[1][near(0)] <= edge_listening::you::BRIGHT + 0.001, "{}", e.lit[1][near(0)]);
            // the rows further in are not lit, only marked
            for sd in 0..2 {
                assert!(e.dots.iter().zip(&e.lit[sd]).filter(|(d, _)| d.row > 0).all(|(_, v)| *v < 0.01));
            }
            // and beyond its reach the outer row is dark
            let far = e.dots.iter().position(|d| d.row == 0 && d.far > 0.95).unwrap();
            assert!(e.lit[0][far] < 0.05, "{}", e.lit[0][far]);
            // it breathes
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
    }

    /// The largest radius drawn (device px) and the strongest alpha of a dot's middle, by row,
    /// on one side.
    fn drawn(e: &Edge, sd: usize) -> Vec<(f32, f32)> {
        let mut cv = Canvas::new(720, 128);
        e.draw(&mut cv, 0.0, 0xffff_ffff, 0xffff_ffff);
        let mut out = vec![(0.0f32, 0.0f32); e.rows.rows];
        for (i, d) in e.dots.iter().enumerate() {
            if d.a > 2.0 || d.x > 30.0 {
                continue;
            }
            let x = if sd == 1 { e.width - d.x } else { d.x };
            let (cx, cy) = ((x * SCALE) as usize, (d.y * SCALE) as usize);
            let alpha = (cv.px[cy * 720 + cx] & 0xff) as f32 / 255.0;
            let on = e.lit[sd][i];
            let r = (e.rows.rest + (e.rows.lit - e.rows.rest) * on) * edge_listening::INNER.powi(d.row as i32);
            let o = &mut out[d.row];
            *o = (o.0.max(r), o.1.max(alpha));
        }
        out
    }

    #[test]
    fn inner_rows_are_marked_and_their_dots_smaller_than_the_row_outside() {
        let mut e = Edge::with_rows(360.0, RADIUS, Rows::THREE);
        e.phase = Phase::Listening;
        e.start();
        run(&mut e, 3.0);
        for sd in 0..2 {
            let rows = drawn(&e, sd);
            let marked = if sd == 0 { edge_listening::MARKED } else { edge_listening::you::MARKED };
            // the outer row lit, the inner ones at their marks near the corner
            assert!(rows[0].1 > 0.7, "{sd} {rows:?}");
            for (row, (r, alpha)) in rows.iter().enumerate().skip(1) {
                assert!((alpha - marked[row]).abs() < 0.04, "{sd} row {row}: {alpha} (marked {})", marked[row]);
                assert!((r / rows[row - 1].0) < 0.81, "{sd} row {row}: {r} after {}", rows[row - 1].0);
            }
        }
    }

    /// The top of a screen with the edge listening (two rows, or three with `VIOLET_EDGE_ROWS`
    /// = three; your voice at `VIOLET_EDGE_YOU`, 0 to 1), on the ivory ground, drawn into
    /// `VIOLET_DRAW_TO` (720 × 160, 0xAARRGGBB, little-endian).
    #[test]
    #[ignore]
    fn draw_the_edge_listening() {
        let Ok(out) = std::env::var("VIOLET_DRAW_TO") else { return };
        let rows = if std::env::var("VIOLET_EDGE_ROWS").as_deref() == Ok("three") { Rows::THREE } else { Rows::TWO };
        let you: f32 = std::env::var("VIOLET_EDGE_YOU").ok().and_then(|v| v.parse().ok()).unwrap_or(0.0);
        let mut e = Edge::with_rows(360.0, RADIUS, rows);
        e.phase = Phase::Listening;
        e.start();
        e.push(0.0, you);
        run(&mut e, 3.0);
        let mut cv = Canvas::new(720, 160);
        cv.fill(cv.bounds(), 0xffe0_dfd8);
        e.draw(&mut cv, 0.0, 0xffff_5a1f, 0xff1f_1d1c);
        let bytes: Vec<u8> = cv.px.iter().flat_map(|p| p.to_le_bytes()).collect();
        std::fs::write(out, bytes).unwrap();
    }

    #[test]
    fn a_voice_runs_along_the_edge_and_wins_where_it_asks_for_more() {
        let reach = |level: f32| {
            let mut e = Edge::with(360.0, RADIUS);
            e.phase = Phase::Speaking;
            e.start();
            e.push(level, 0.0);
            run(&mut e, 2.0);
            e.dots.iter().zip(&e.lit[0]).filter(|(d, l)| d.row == 1 && **l > 0.62).map(|(d, _)| d.a).fold(0.0, f32::max)
        };
        // silent, the inner row is not lit at all; a full voice lights it far out
        assert!(reach(1.0) > reach(0.0) + 20.0, "{} {}", reach(1.0), reach(0.0));
    }

    #[test]
    fn thinking_runs_beads_outward_on_the_agents_side_only() {
        let mut e = Edge::with(360.0, RADIUS);
        e.phase = Phase::Thinking;
        e.start();
        run(&mut e, 1.5);
        // a bead is lit on an inner row, where nothing listens; your side has only its
        // listening floor (the outer row)
        assert!(e.dots.iter().zip(&e.lit[0]).any(|(d, v)| d.row == 1 && d.far > 0.3 && *v > 0.2));
        assert!(e.dots.iter().zip(&e.lit[1]).all(|(d, v)| d.row == 0 || *v < 0.01));
        let mut cv = Canvas::new(720, 128);
        e.draw(&mut cv, 0.0, ACCENT, INK);
        assert!(cv.px.iter().any(|p| p & 0x00ff_ffff != 0));
    }
}
