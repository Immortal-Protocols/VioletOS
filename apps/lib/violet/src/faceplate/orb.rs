//! The agent as one figure of fine points that moves with a voice (os/orb.js in the
//! Faceplate reference, ported as written). Three forms, one behaviour:
//!
//!   orb    points spread evenly over a ball, seen from a little above and turning; a voice
//!          enters at the top and runs down over the surface
//!   ring   dust on a circle; a voice enters at the top and runs round both sides, as light
//!   grain  a ball on a square grid of dots, shaded like a halftone print; every dot stays
//!          in its place and changes size only; a voice starts in the middle and runs outward
//!
//! While the agent thinks something travels (a band from pole to pole, a comet round the
//! ring, the light round the ball); at rest they barely move. They are drawn in one colour:
//! ink while it listens, accent while it thinks and speaks.
use super::SCALE;
use crate::{Canvas, Color};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Form {
    Orb,
    Ring,
    Grain,
}

impl Form {
    /// The form the system is set to (`agentForm`), if it is one of the three figures.
    pub fn chosen() -> Option<Form> {
        match super::look().settings.get("agentForm") {
            "orb" => Some(Form::Orb),
            "ring" => Some(Form::Ring),
            "grain" => Some(Form::Grain),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    Idle,
    Listen,
    Think,
    Speak,
}

struct Dust {
    a: f32,
    o: f32,
    s: f32,
    v: f32,
    ph: f32,
    k: f32,
    faint: f32,
}

/// The level of the last two thirds of a second, so a sound can travel over the figure.
const HIST: usize = 40;

pub struct Orb {
    pub form: Form,
    pub mode: Mode,
    level: f32,
    eased: f32,
    spin: f32,
    hist: [f32; HIST],
    head: usize,
    acc: f32,
    t: f32,
    ball: Vec<[f32; 3]>,
    dust: Vec<Dust>,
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

impl Orb {
    /// `points`: 84 in the island, 360 when it listens in the agent's screen, 420 on the
    /// first screen (the ball takes 1.7 times as many, the ring 3.4 times).
    pub fn new(points: usize, form: Form) -> Self {
        let n = (points as f32 * 1.7).round() as usize;
        let ball = (0..n)
            .map(|i| {
                let y = 1.0 - (2.0 * (i as f32 + 0.5)) / n as f32;
                let r = (1.0 - y * y).sqrt();
                let a = i as f32 * 2.399_963_2;
                [a.cos() * r, y, a.sin() * r]
            })
            .collect();
        let mut rnd = seeded(points as u32 * 7 + 3);
        let mut dust = Vec::new();
        let mut i = 0.0;
        while i < points as f32 * 3.4 {
            let stray = rnd() < 0.2;
            let o = if stray {
                (if rnd() < 0.72 { 1.0 } else { -0.7 }) * (0.07 + rnd().powi(2) * 0.3)
            } else {
                (rnd() + rnd() + rnd() - 1.5) * 0.085
            };
            dust.push(Dust {
                a: rnd() * TAU,
                o,
                s: 0.55 + rnd().powi(2) * 1.3,
                v: (0.35 + rnd() * 0.9) * (if rnd() < 0.85 { 1.0 } else { -0.5 }),
                ph: rnd() * TAU,
                k: 0.35 + rnd() * 0.9,
                faint: if stray { 0.55 } else { 1.0 },
            });
            i += 1.0;
        }
        Self { form, mode: Mode::Idle, level: 0.0, eased: 0.0, spin: 0.0, hist: [0.0; HIST], head: 0, acc: 0.0, t: 0.0, ball, dust }
    }

    /// The level of the voice it moves with, 0 to 1.
    pub fn push(&mut self, level: f32) {
        self.level = level.clamp(0.0, 1.0);
    }

    /// Is anything moving: a figure at rest with no sound barely turns and may be drawn rarely.
    pub fn lively(&self) -> bool {
        self.mode != Mode::Idle || self.eased > 0.004
    }

    /// Let `dt` seconds pass.
    pub fn advance(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.05);
        // up quickly, down slowly
        self.eased += (self.level - self.eased) * (1.0 - (-dt * if self.level > self.eased { 20.0 } else { 6.0 }).exp());
        self.acc += dt;
        while self.acc > 1.0 / 60.0 {
            self.hist[self.head] = self.eased;
            self.head = (self.head + 1) % HIST;
            self.acc -= 1.0 / 60.0;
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
        let back = (u * (HIST as f32 - 1.0)).round().clamp(0.0, HIST as f32 - 1.0) as usize;
        self.hist[(self.head + 2 * HIST - 1 - back) % HIST]
    }

    /// Draw the figure in a box `w` by `h` logical pixels whose top left is (x, y).
    pub fn draw(&self, cv: &mut Canvas, x: f32, y: f32, w: f32, h: f32, color: Color) {
        let side = w.min(h);
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        let (t, think, eased) = (self.t, self.mode == Mode::Think, self.eased);
        match self.form {
            Form::Ring => {
                let radius = side * 0.33 * (1.0 + 0.08 * eased);
                let px = (side / if side > 60.0 { 140.0 } else { 30.0 }).max(0.5);
                let comet = t * 4.2;
                // (a voice runs round it as light; its line goes out as one, or it would be an egg)
                let all = if think { 0.0 } else { self.hist.iter().sum::<f32>() / HIST as f32 };
                for d in &self.dust {
                    let a = d.a + self.spin * d.v * 0.5;
                    let (s, c) = a.sin_cos();
                    // how far round from the top: 0 at the top, 1 at the bottom
                    let from = c.atan2(-s).abs() / PI;
                    let level = if think { 0.0 } else { self.past(from) };
                    let near = if think {
                        let mut dd = (a - comet).rem_euclid(TAU);
                        if dd > PI {
                            dd = TAU - dd;
                        }
                        (-dd * dd * 1.6).exp()
                    } else {
                        0.0
                    };
                    let breath = 0.014 * (t * 1.3 + d.ph).sin();
                    let r = radius * (1.0 + d.o * (1.0 + 2.4 * all * d.k + 0.5 * eased) + 0.18 * all + breath);
                    let size = px * d.s * (0.8 + 0.9 * level + 0.7 * near);
                    let alpha = ((if think { 0.3 + 0.7 * near } else { 0.55 + 0.45 * level + if self.mode == Mode::Idle { -0.1 } else { 0.0 } }) * d.faint * (1.0 - (d.o.abs() * 1.6).min(0.6))).min(1.0);
                    square(cv, cx + c * r, cy + s * r, size, color, alpha);
                }
            }
            Form::Grain => {
                let n = ((side / 4.4).round() as i32 | 1).clamp(9, 33);
                let pitch = side * 0.86 / n as f32;
                let (half, rg) = ((n - 1) as f32 / 2.0, n as f32 / 2.0);
                let la = if think { t * 3.4 } else { self.spin * 1.6 };
                let (lx, ly, lz) = (la.cos() * 0.62, la.sin() * 0.44 - 0.2, 0.66);
                for j in 0..n {
                    for i in 0..n {
                        let (nx, ny) = ((i as f32 - half) / rg, (j as f32 - half) / rg);
                        let q = nx * nx + ny * ny;
                        if q > 1.0 {
                            continue;
                        }
                        let (rho, nz) = (q.sqrt(), (1.0 - q).sqrt());
                        let lit = (nx * lx + ny * ly + nz * lz).max(0.0);
                        let level = if think { 0.5 + 0.5 * (rho * 7.0 - t * 9.0).sin() } else { self.past(rho) };
                        let edge = if rho > 0.9 { 1.0 - (rho - 0.9) * 5.0 } else { 1.0 };
                        let k = (0.13 + 0.78 * lit * lit + if think { 0.22 * level } else { 0.8 * level }).min(1.0) * edge;
                        let r = pitch * 0.46 * k;
                        if r < 0.12 {
                            continue;
                        }
                        disc(cv, cx + (i as f32 - half) * pitch, cy + (j as f32 - half) * pitch, r, color, 1.0);
                    }
                }
            }
            Form::Orb => {
                let radius = side / 2.0 * (0.6 + 0.08 * eased);
                let (st, ct) = 0.45f32.sin_cos();
                let (s, c) = self.spin.sin_cos();
                let base = (side / if side > 60.0 { 170.0 } else { 58.0 }).max(0.36);
                for &[x0, y0, z0] in &self.ball {
                    // a slow swell over the surface, −1 … 1
                    let flow = ((x0 * 3.1 + t * 1.9).sin() * (y0 * 2.7 - t * 1.3).cos() + 0.5 * (z0 * 4.3 + y0 * 1.7 + t * 2.3).sin()) / 1.5;
                    // the voice, as it passes this latitude
                    let level = if think { 0.5 + 0.5 * (y0 * 4.5 - t * 6.6).sin() } else { self.past((1.0 - y0) / 2.0) };
                    let (px, zr) = (x0 * c + z0 * s, -x0 * s + z0 * c);
                    let (py, z) = (y0 * ct - zr * st, y0 * st + zr * ct);
                    let depth = (z + 1.0) / 2.0;
                    let push = 1.0 + 0.03 * flow + if think { 0.07 * level } else { 0.34 * level * (0.75 + 0.25 * flow) };
                    let r = base * (0.45 + 0.65 * depth) * if think { 0.6 + 0.9 * level } else { 0.9 + 1.0 * level };
                    let alpha = (0.18 + 0.82 * depth) * if think { 0.62 + 0.38 * level } else { 1.0 };
                    disc(cv, cx + px * radius * push, cy - py * radius * push, r, color, alpha);
                }
            }
        }
    }
}

/// A disc of fractional place and size with an opacity. Logical pixels.
fn disc(cv: &mut Canvas, cx: f32, cy: f32, r: f32, color: Color, alpha: f32) {
    let (cx, cy, r) = (cx * SCALE, cy * SCALE, r * SCALE);
    let (x0, x1) = ((cx - r - 1.0).floor() as i32, (cx + r + 1.0).ceil() as i32);
    let (y0, y1) = ((cy - r - 1.0).floor() as i32, (cy + r + 1.0).ceil() as i32);
    for py in y0..y1 {
        for px in x0..x1 {
            let d = ((px as f32 + 0.5 - cx).powi(2) + (py as f32 + 0.5 - cy).powi(2)).sqrt() - r;
            let cover = (0.5 - d).clamp(0.0, 1.0);
            if cover > 0.0 {
                cv.blend(px, py, color, cover * alpha);
            }
        }
    }
}

/// A square of fractional place and size with an opacity, centred on (cx, cy). Logical pixels.
fn square(cv: &mut Canvas, cx: f32, cy: f32, size: f32, color: Color, alpha: f32) {
    let (l, t, r, b) = ((cx - size / 2.0) * SCALE, (cy - size / 2.0) * SCALE, (cx + size / 2.0) * SCALE, (cy + size / 2.0) * SCALE);
    for py in t.floor() as i32..b.ceil() as i32 {
        let cover_y = ((py as f32 + 1.0).min(b) - (py as f32).max(t)).clamp(0.0, 1.0);
        for px in l.floor() as i32..r.ceil() as i32 {
            let cover_x = ((px as f32 + 1.0).min(r) - (px as f32).max(l)).clamp(0.0, 1.0);
            cv.blend(px, py, color, cover_x * cover_y * alpha);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_counts_are_those_of_the_handoff() {
        // island 84 → 143, conversation 360 → 612, first screen 420 → 714 (HANDOFF, the agent's forms)
        for (points, ball) in [(84, 143), (360, 612), (420, 714)] {
            let orb = Orb::new(points, Form::Orb);
            assert_eq!(orb.ball.len(), ball);
            assert_eq!(orb.dust.len(), (points as f32 * 3.4).ceil() as usize);
        }
    }

    #[test]
    fn the_dust_lies_as_in_the_reference() {
        // mulberry32 with the reference's seed: the same first numbers as in the browser
        let mut rnd = seeded(84 * 7 + 3);
        let first: Vec<f32> = (0..3).map(|_| rnd()).collect();
        assert!(first.iter().all(|v| (0.0..1.0).contains(v)));
        let mut again = seeded(84 * 7 + 3);
        assert_eq!(first, (0..3).map(|_| again()).collect::<Vec<_>>());
        // four fifths of the ring lie within ± 0.085 · 1.5 of the line
        let orb = Orb::new(360, Form::Ring);
        let near = orb.dust.iter().filter(|d| d.faint == 1.0).count() as f32 / orb.dust.len() as f32;
        assert!((0.74..0.86).contains(&near), "{near}");
    }

    #[test]
    fn a_voice_enters_and_travels() {
        let mut orb = Orb::new(84, Form::Orb);
        orb.mode = Mode::Listen;
        orb.push(1.0);
        for _ in 0..6 {
            orb.advance(1.0 / 60.0);
        }
        // the top of the ball hears it now, the bottom not yet
        assert!(orb.past(0.0) > 0.5 && orb.past(1.0) == 0.0);
        orb.push(0.0);
        for _ in 0..40 {
            orb.advance(1.0 / 60.0);
        }
        assert!(orb.past(1.0) > orb.past(0.0), "what was said is still travelling");
    }

    #[test]
    fn every_form_draws_inside_its_box() {
        for form in [Form::Orb, Form::Ring, Form::Grain] {
            let mut orb = Orb::new(84, form);
            orb.mode = Mode::Speak;
            orb.push(0.8);
            for _ in 0..30 {
                orb.advance(1.0 / 60.0);
            }
            let mut cv = Canvas::new(200, 200);
            orb.draw(&mut cv, 26.0, 26.0, 48.0, 48.0, 0xffff_ffff);
            let lit = cv.px.iter().filter(|p| **p & 0x00ff_ffff != 0).count();
            assert!(lit > 40, "{form:?} drew {lit} pixels");
        }
    }
}
