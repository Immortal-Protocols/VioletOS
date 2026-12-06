//! The agent on its own screen (round 25): always the ring of fine dust, whatever form stands
//! at the top edge. os/orb.js at a4d9ef6, `createOrb(…, { form: 'ring', fine: true })`, ported
//! number for number: many small squares, dense on the line and thinning away from it, each on
//! its own slow orbit. A voice enters at the top and runs round both sides to the bottom; where
//! it is, the ring bulges and its dust is thrown outward, and falls back. While the agent thinks
//! a brighter part runs round it (the comet, 4.2 rad a second).
//!
//! (The violet library's `faceplate::orb` has the ring without `fine`; this is the fine one,
//! kept here so the library's own figure is left as it is.)
use std::f32::consts::{PI, TAU};
use violet::{faceplate::SCALE, Canvas, Color};

/// What the agent is doing, as the ring shows it (orb.js `set`: idle · listen · think · speak).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Idle,
    Listen,
    Think,
    Speak,
}

/// Points of the ring over the first words of an empty conversation (agent.js `drawLog`):
/// 640, so 2,176 grains, 128 across.
pub const FIRST_POINTS: usize = 640;
/// Points of the ring where the answer will stand while it thinks (agent.js `wait`): 300, so
/// 1,020 grains, 48 across.
pub const PENDING_POINTS: usize = 300;
/// Points of the ring in the plate while the phone pairs (handset.js `pairing`: 640, 96 across).
pub const PAIRING_POINTS: usize = 640;
/// How many grains a point makes (orb.js: `points * 3.4`).
const GRAINS: f32 = 3.4;
/// The ring's radius, of the side (orb.js `side * 0.33`).
const RADIUS: f32 = 0.33;
/// How much the voice swells the whole ring (orb.js `1 + 0.08 * eased`).
const SWELL: f32 = 0.08;
/// A grain's unit size, of the side, when fine (orb.js `side / 170`, at least 0.5).
const FINE: f32 = 170.;
const LEAST: f32 = 0.5;
/// The comet: radians a second (orb.js `t * 4.2`) and how narrow it is (`exp(-dd² · 1.6)`).
pub const COMET: f32 = 4.2;
const COMET_NARROW: f32 = 1.6;
/// The level follows the voice: up with a rate of 20 a second, down with 6.
const RISE: f32 = 20.;
const FALL: f32 = 6.;
/// The level of the last two thirds of a second (40 samples at 60 a second).
const HIST: usize = 40;
const HIST_RATE: f32 = 60.;

struct Grain {
    a: f32,
    o: f32,
    s: f32,
    v: f32,
    ph: f32,
    k: f32,
    faint: f32,
}

/// The reference's seeded random numbers (mulberry32), so the dust lies as it does there.
fn seeded(seed: u32) -> impl FnMut() -> f32 {
    let mut a = seed;
    move || {
        a = a.wrapping_add(0x6d2b_79f5);
        let mut t = (a ^ (a >> 15)).wrapping_mul(1 | a);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        (t ^ (t >> 14)) as f32 / 4_294_967_296.0
    }
}

pub struct Dust {
    pub mode: Mode,
    level: f32,
    eased: f32,
    spin: f32,
    hist: [f32; HIST],
    head: usize,
    acc: f32,
    t: f32,
    grains: Vec<Grain>,
}

impl Dust {
    pub fn new(points: usize) -> Self {
        // most of it lies close to the line; a fifth strays, more outward than inward
        let mut rnd = seeded(points as u32 * 7 + 3);
        let mut grains = Vec::new();
        let mut i = 0.;
        while i < points as f32 * GRAINS {
            let stray = rnd() < 0.2;
            let o = if stray { (if rnd() < 0.72 { 1. } else { -0.7 }) * (0.07 + rnd().powi(2) * 0.3) } else { (rnd() + rnd() + rnd() - 1.5) * 0.085 };
            grains.push(Grain {
                a: rnd() * TAU,
                o,
                s: 0.55 + rnd().powi(2) * 1.3,
                v: (0.35 + rnd() * 0.9) * (if rnd() < 0.85 { 1. } else { -0.5 }),
                ph: rnd() * TAU,
                k: 0.35 + rnd() * 0.9,
                faint: if stray { 0.55 } else { 1. },
            });
            i += 1.;
        }
        Dust { mode: Mode::Idle, level: 0., eased: 0., spin: 0., hist: [0.; HIST], head: 0, acc: 0., t: 0., grains }
    }

    /// The level of the voice it moves with, 0 to 1.
    pub fn push(&mut self, level: f32) {
        self.level = level.clamp(0., 1.);
    }

    /// Is anything moving that must be drawn again without news: while it thinks or speaks, or
    /// while a voice is in it. At rest or listening to silence it barely turns (0.2 and 0.45 rad
    /// a second, slower still for each grain), so it is moved on whenever the screen is drawn.
    pub fn lively(&self) -> bool {
        matches!(self.mode, Mode::Think | Mode::Speak) || self.eased > 0.004 || self.level > 0.
    }

    /// It is off the screen: no voice in it and nothing of one left to fall back. (A ring put
    /// away while its voice still eased off kept `eased` over the mark, since nothing moved it on
    /// while it was away: it asked for frames forever, round 4.)
    pub fn rest(&mut self) {
        self.mode = Mode::Idle;
        self.level = 0.;
        self.eased = 0.;
        self.hist = [0.; HIST];
    }

    /// Let `dt` seconds pass (at most a twentieth, as orb.js).
    pub fn advance(&mut self, dt: f32) {
        let dt = dt.clamp(0., 0.05);
        let rate = if self.level > self.eased { RISE } else { FALL };
        self.eased += (self.level - self.eased) * (1. - (-dt * rate).exp());
        self.acc += dt;
        while self.acc > 1. / HIST_RATE {
            self.hist[self.head] = self.eased;
            self.head = (self.head + 1) % HIST;
            self.acc -= 1. / HIST_RATE;
        }
        self.spin += dt * match self.mode {
            Mode::Think => 2.2,
            Mode::Idle => 0.2,
            _ => 0.45 + self.eased * 1.2,
        };
        self.t += dt;
    }

    /// u: 0 now … 1 the oldest.
    fn past(&self, u: f32) -> f32 {
        let back = (u * (HIST as f32 - 1.)).round().clamp(0., HIST as f32 - 1.) as usize;
        self.hist[(self.head + 2 * HIST - 1 - back) % HIST]
    }

    /// Where the comet is now (radians, the canvas's own: 0 at the right, turning clockwise).
    pub fn comet(&self) -> f32 {
        self.t * COMET
    }

    /// Draw the ring in a box `side` across whose top left is (x, y), logical pixels. Dust
    /// thrown past the box is cut at its edge, as the reference's canvas cuts it.
    pub fn draw(&self, cv: &mut Canvas, x: f32, y: f32, side: f32, color: Color) {
        let frame = (x * SCALE, y * SCALE, (x + side) * SCALE, (y + side) * SCALE);
        let (cx, cy) = (x + side / 2., y + side / 2.);
        let (t, think, eased) = (self.t, self.mode == Mode::Think, self.eased);
        let radius = side * RADIUS * (1. + SWELL * eased);
        let px = (side / FINE).max(LEAST);
        let comet = self.comet();
        for d in &self.grains {
            let a = d.a + self.spin * d.v * 0.5;
            let (s, c) = a.sin_cos();
            // how far round from the top: 0 at the top, 1 at the bottom
            let from = c.atan2(-s).abs() / PI;
            let level = if think { 0. } else { self.past(from) };
            let near = if think {
                let mut dd = (a - comet).rem_euclid(TAU);
                if dd > PI {
                    dd = TAU - dd;
                }
                (-dd * dd * COMET_NARROW).exp()
            } else {
                0.
            };
            let breath = 0.014 * (t * 1.3 + d.ph).sin();
            let r = radius * (1. + d.o * (1. + 2.4 * level * d.k + 0.5 * eased + 0.8 * near) + 0.18 * level + breath);
            let size = px * d.s * (0.8 + 0.9 * level + 0.7 * near);
            let base = if think { 0.3 + 0.7 * near } else { 0.55 + 0.45 * level + if self.mode == Mode::Idle { -0.1 } else { 0. } };
            let alpha = (base * d.faint * (1. - (d.o.abs() * 1.6).min(0.6))).min(1.);
            square(cv, frame, cx + c * r, cy + s * r, size, color, alpha);
        }
    }
}

/// A square of fractional place and size with an opacity, centred on (cx, cy) in logical
/// pixels, cut to `frame` (device pixels: left, top, right, bottom).
fn square(cv: &mut Canvas, frame: (f32, f32, f32, f32), cx: f32, cy: f32, size: f32, color: Color, alpha: f32) {
    let l = ((cx - size / 2.) * SCALE).max(frame.0);
    let t = ((cy - size / 2.) * SCALE).max(frame.1);
    let r = ((cx + size / 2.) * SCALE).min(frame.2);
    let b = ((cy + size / 2.) * SCALE).min(frame.3);
    if r <= l || b <= t {
        return;
    }
    for py in t.floor() as i32..b.ceil() as i32 {
        let cover_y = ((py as f32 + 1.).min(b) - (py as f32).max(t)).clamp(0., 1.);
        for qx in l.floor() as i32..r.ceil() as i32 {
            let cover_x = ((qx as f32 + 1.).min(r) - (qx as f32).max(l)).clamp(0., 1.);
            cv.blend(qx, py, color, cover_x * cover_y * alpha);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grains_are_those_of_round_25() {
        // 128 across over the first words: 2,176 grains; 48 across while it thinks
        assert_eq!(Dust::new(FIRST_POINTS).grains.len(), 2176);
        assert_eq!(Dust::new(PENDING_POINTS).grains.len(), 1020);
    }

    #[test]
    fn the_dust_lies_close_to_the_line() {
        // four fifths lie within ± 0.085 · 1.5 of the line, the rest stray
        let d = Dust::new(FIRST_POINTS);
        let near = d.grains.iter().filter(|g| g.faint == 1.).count() as f32 / d.grains.len() as f32;
        assert!((0.76..0.84).contains(&near), "{near}");
        assert!(d.grains.iter().filter(|g| g.faint == 1.).all(|g| g.o.abs() <= 0.1275));
        // the same seed lays the same dust
        let again = Dust::new(FIRST_POINTS);
        assert!(d.grains.iter().zip(&again.grains).all(|(a, b)| a.a == b.a && a.o == b.o));
    }

    /// The pixels the ring lit, their weighted middle angle from the box's middle, and how far
    /// from the box's middle the furthest lies along either axis (logical pixels).
    fn lit(d: &Dust, side: f32) -> (usize, f32, f32) {
        let n = (side * SCALE) as usize + 40;
        let mut cv = Canvas::new(n, n);
        d.draw(&mut cv, 10., 10., side, 0xffff_ffff);
        let mid = (10. + side / 2.) * SCALE;
        let (mut count, mut sx, mut sy, mut rmax) = (0, 0., 0., 0f32);
        for py in 0..n {
            for qx in 0..n {
                let v = (cv.px[py * n + qx] & 0xff) as f32;
                if v > 0. {
                    count += 1;
                    let (dx, dy) = (qx as f32 + 0.5 - mid, py as f32 + 0.5 - mid);
                    sx += v * dx;
                    sy += v * dy;
                    rmax = rmax.max(dx.abs().max(dy.abs()));
                }
            }
        }
        (count, sy.atan2(sx), rmax / SCALE)
    }

    #[test]
    fn it_is_fine_and_stays_in_its_box() {
        let mut d = Dust::new(FIRST_POINTS);
        d.mode = Mode::Speak;
        d.push(1.);
        for _ in 0..60 {
            d.advance(1. / 60.);
        }
        let (count, _, reach) = lit(&d, 128.);
        assert!(count > 2000, "{count}");
        // at full voice the dust is thrown past the box and cut at its edge
        assert!(reach <= 64., "the ring reaches {reach}");
        assert!(reach > 63., "full voice throws dust to the edge: {reach}");
        // the largest grain, at full voice: 128 / 170 · 1.85 · 1.7, about 2.4 points
        assert!(d.grains.iter().all(|g| 128. / FINE * g.s * 1.7 < 2.4));
    }

    #[test]
    fn the_comet_runs_round_while_it_thinks() {
        let mut d = Dust::new(PENDING_POINTS);
        d.mode = Mode::Think;
        d.advance(0.05);
        let (_, first, _) = lit(&d, 48.);
        // a quarter of a second later it has gone on by 4.2 · 0.25 rad (the dust itself turns
        // at most 2.2 · 0.6 rad a second, much slower), clockwise on the screen
        for _ in 0..5 {
            d.advance(0.05);
        }
        let (_, then, _) = lit(&d, 48.);
        let moved = (then - first).rem_euclid(TAU);
        assert!((0.7..1.4).contains(&moved), "the bright part moved {moved}");
        assert!((d.comet() - 0.3 * COMET).abs() < 1e-4);
    }

    #[test]
    fn at_rest_it_is_quiet_with_a_voice_it_moves() {
        let mut d = Dust::new(PENDING_POINTS);
        assert!(!d.lively());
        d.mode = Mode::Listen;
        assert!(!d.lively(), "listening to silence it is drawn with the screen");
        d.push(1.);
        assert!(d.lively());
        for _ in 0..6 {
            d.advance(1. / 60.);
        }
        // the top hears it now, the bottom not yet
        assert!(d.past(0.) > 0.5 && d.past(1.) == 0.);
        // put away with its voice still in it: it asks for nothing more
        d.rest();
        assert!(!d.lively());
        assert_eq!(d.past(0.), 0.);
    }
}
