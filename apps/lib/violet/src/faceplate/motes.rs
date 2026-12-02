//! Motes (round 17; os/motes.js in the Faceplate reference, ported as written): the two
//! sides of the two voices, said with dust. The agent at the left in accent, you at the
//! right in ink. One field for both sides: the width of the screen, 96 high from the top
//! edge. One loop over one array of at most 900 motes (about 200 most of the time), each a
//! small filled square, two flat colours.
//!
//! At rest each corner keeps a slow swirl; a voice blows its corner out along the top edge
//! (a syllable a puff, a pause a gap); while the agent thinks its corner turns as a vortex;
//! while the island is pulled every mote is drawn toward it; a finger parts them.
use super::SCALE;
use crate::{Canvas, Color};

const N: usize = 900;
/// Motes a second kept in a corner at rest, and while thinking; the swirl's middle, from the corner.
const REST: f32 = 16.0;
const THINK: f32 = 64.0;
const HOME: f32 = 19.0;
/// The height of the field.
pub const HEIGHT: f32 = 96.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    Idle,
    Listening,
    Thinking,
    Speaking,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Rest,
    Blown,
    Turning,
}

#[derive(Clone, Copy)]
struct Mote {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    age: f32,
    life: f32,
    size: f32,
    kind: Kind,
    /// 0 the agent, at the left · 1 you, at the right.
    side: usize,
    alive: bool,
}

#[derive(Clone, Copy, Default)]
struct Source {
    level: f32,
    eased: f32,
    blown: f32,
    rest: f32,
}

pub struct Motes {
    motes: Vec<Mote>,
    src: [Source; 2],
    cursor: usize,
    t: f32,
    width: f32,
    pub phase: Phase,
    /// How far the island is pulled down (0 to 1) and where the middle of its foot is.
    pub pull: (f32, f32, f32),
    /// A finger on the strip, or none.
    pub touch: Option<(f32, f32)>,
    /// With reduced motion no motes are blown: the two swirls stand for the two sides.
    pub reduced: bool,
    seed: u32,
}

impl Motes {
    /// A field as wide as the screen (logical pixels).
    pub fn new(width: f32) -> Self {
        let none = Mote { x: 0.0, y: 0.0, vx: 0.0, vy: 0.0, age: 0.0, life: 1.0, size: 1.0, kind: Kind::Rest, side: 0, alive: false };
        Self { motes: vec![none; N], src: [Source::default(); 2], cursor: 0, t: 0.0, width, phase: Phase::Idle, pull: (0.0, 0.0, 0.0), touch: None, reduced: false, seed: 0x9e37_79b9 }
    }

    /// 0 … 1, as Math.random in the reference (which is not seeded either).
    fn random(&mut self) -> f32 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 17;
        self.seed ^= self.seed << 5;
        (self.seed >> 8) as f32 / 16_777_216.0
    }

    /// The two levels of this moment, 0 to 1: the agent's voice and yours.
    pub fn push(&mut self, agent: f32, you: f32) {
        self.src[0].level = if agent.is_finite() { agent.clamp(0.0, 1.0) } else { 0.0 };
        self.src[1].level = if you.is_finite() { you.clamp(0.0, 1.0) } else { 0.0 };
    }

    /// Let go of every mote.
    pub fn clear(&mut self) {
        for m in &mut self.motes {
            m.alive = false;
        }
    }

    pub fn count(&self) -> usize {
        self.motes.iter().filter(|m| m.alive).count()
    }

    fn spawn(&mut self, side: usize, kind: Kind, e: f32) {
        let mut found = None;
        for _ in 0..N {
            self.cursor = (self.cursor + 1) % N;
            if !self.motes[self.cursor].alive {
                found = Some(self.cursor);
                break;
            }
        }
        let Some(i) = found else { return };
        let (dir, cx) = if side == 0 { (1.0, 0.0) } else { (-1.0, self.width) };
        let mut m = Mote { x: 0.0, y: 0.0, vx: 0.0, vy: 0.0, age: 0.0, life: 1.0, size: 1.0, kind, side, alive: true };
        if kind == Kind::Blown {
            // blown out of the corner: mostly along the edge, a few a little downward
            let a = self.random().powf(1.7) * 0.6;
            let sp = (50.0 + 430.0 * e) * (0.5 + 0.5 * self.random());
            m.x = cx + dir * (8.0 + self.random() * 12.0);
            m.y = 7.0 + self.random() * 12.0;
            m.vx = dir * a.cos() * sp;
            m.vy = a.sin() * sp * 0.9;
            m.life = 0.65 + self.random() * 0.8 + e * 0.5;
            m.size = 0.8 + self.random() * (0.5 + e * 0.9);
        } else {
            // on a small circle in the corner
            let r = if kind == Kind::Turning { 6.0 + self.random() * 10.0 } else { 3.0 + self.random() * 12.0 };
            let a = self.random() * 6.283;
            m.x = cx + dir * HOME + a.cos() * r;
            m.y = HOME + a.sin() * r;
            m.life = if kind == Kind::Turning { 0.9 + self.random() * 0.9 } else { 1.6 + self.random() * 1.6 };
            m.size = 0.8 + self.random() * 0.6;
        }
        self.motes[i] = m;
    }

    /// Let `dt` seconds pass.
    pub fn step(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.05);
        self.t += dt;
        for s in 0..2 {
            let thinking = s == 0 && self.phase == Phase::Thinking;
            let src = &mut self.src[s];
            // up at once, down slowly: a beat reads as a beat
            src.eased += (src.level - src.eased) * (1.0 - (-dt * if src.level > src.eased { 34.0 } else { 7.0 }).exp());
            let e = src.eased;
            let mut born = Vec::new();
            if self.phase != Phase::Idle {
                src.rest += dt * if thinking { THINK } else { REST };
                while src.rest >= 1.0 {
                    src.rest -= 1.0;
                    born.push((if thinking { Kind::Turning } else { Kind::Rest }, 0.0));
                }
            }
            if e > 0.04 && !self.reduced {
                src.blown += dt * (50.0 + 820.0 * e * e);
                while src.blown >= 1.0 {
                    src.blown -= 1.0;
                    born.push((Kind::Blown, e));
                }
            }
            for (kind, e) in born {
                self.spawn(s, kind, e);
            }
        }
        let drag = (-dt * 2.3).exp();
        let (pull, px, py) = self.pull;
        let near = (pull * 3.0).min(1.0);
        let (t, width, touch) = (self.t, self.width, self.touch);
        let eased = [self.src[0].eased, self.src[1].eased];
        for (i, m) in self.motes.iter_mut().enumerate() {
            if !m.alive {
                continue;
            }
            m.age += dt;
            if m.age >= m.life {
                m.alive = false;
                continue;
            }
            let (dir, cx) = if m.side == 0 { (1.0, 0.0) } else { (-1.0, width) };
            let (mut vx, mut vy) = (m.vx, m.vy);
            if m.kind == Kind::Blown {
                // smoke: a slow field turns each mote a little, differently in each place and at each moment
                let f = ((m.x * 0.045 + t * 1.3 + m.side as f32 * 2.0).sin() + (m.y * 0.11 - t * 0.9).cos()) * 1.6;
                vx += f.cos() * 46.0 * dt * dir;
                vy += f.sin() * 46.0 * dt;
                vy -= (m.y - 16.0) * 1.6 * dt; // it keeps to the edge: what sinks is drawn back up
                vx *= drag;
                vy *= drag;
            } else {
                // the swirl: round the corner's point and held to its circle. The thinking vortex turns faster and breathes
                let (ox, turning) = (cx + dir * HOME, m.kind == Kind::Turning);
                let (rx, ry) = (m.x - ox, m.y - HOME);
                let r = rx.hypot(ry).max(1e-6);
                let want = if turning { 9.0 + 3.5 * (t * 3.0 + i as f32).sin() } else { 9.0 };
                let om = (if turning { 5.2 } else { 0.9 }) * dir;
                vx = -ry * om + (rx / r) * (want - r) * 2.2;
                vy = rx * om + (ry / r) * (want - r) * 2.2;
                if m.kind == Kind::Rest && eased[m.side] > 0.08 {
                    vx += dir * eased[m.side] * 160.0; // a voice from this corner takes its resting motes along
                }
            }
            // (a blown mote has a speed that these change; a mote at rest is simply moved)
            let gain = if m.kind == Kind::Blown { dt * 8.5 } else { 1.0 };
            if near > 0.0 {
                // pulled: into the island, and down with it
                vx += (px - m.x) * 3.6 * near * gain;
                vy += (py - m.y) * 3.6 * near * gain;
            }
            if let Some((tx, ty)) = touch {
                // a finger parts them
                let (dx, dy) = (m.x - tx, m.y - ty);
                let d2 = dx * dx + dy * dy;
                if d2 < 1600.0 {
                    let d = d2.sqrt().max(1e-6);
                    let k = (1.0 - d / 40.0) * 420.0 * gain;
                    vx += dx / d * k;
                    vy += dy / d * k;
                }
            }
            m.x += vx * dt;
            m.y += vy * dt;
            if m.y < 1.0 {
                m.y = 1.0;
                vy = vy.abs() * 0.3;
            }
            if m.kind != Kind::Blown {
                // a mote at rest has no speed of its own: it is placed anew each moment
                vx = 0.0;
                vy = 0.0;
            }
            m.vx = vx;
            m.vy = vy;
        }
    }

    /// Draw the field with its top left at (0, top) in logical pixels, over whatever is there.
    pub fn draw(&self, cv: &mut Canvas, top: f32, accent: Color, ink: Color) {
        for m in self.motes.iter().filter(|m| m.alive) {
            let u = m.age / m.life;
            let blown = m.kind == Kind::Blown;
            // it comes quickly and goes slowly
            let a = if u < 0.12 { u / 0.12 } else { 1.0 - (u - 0.12) / 0.88 };
            // nothing is cut at the foot of the field: it thins out
            let foot = if m.y > HEIGHT - 24.0 { ((HEIGHT - m.y) / 24.0).max(0.0) } else { 1.0 };
            let z = m.size * if blown { 0.75 + 0.5 * (1.0 - u) } else { 1.0 };
            let alpha = (a * if blown { 0.95 } else { 0.62 } * foot).clamp(0.0, 1.0);
            if alpha <= 0.0 {
                continue;
            }
            let color = if m.side == 0 { accent } else { ink };
            let (l, t, r, b) = ((m.x - z / 2.0) * SCALE, (top + m.y - z / 2.0) * SCALE, (m.x + z / 2.0) * SCALE, (top + m.y + z / 2.0) * SCALE);
            for py in t.floor() as i32..b.ceil() as i32 {
                let cover_y = ((py as f32 + 1.0).min(b) - (py as f32).max(t)).clamp(0.0, 1.0);
                for px in l.floor() as i32..r.ceil() as i32 {
                    let cover_x = ((px as f32 + 1.0).min(r) - (px as f32).max(l)).clamp(0.0, 1.0);
                    cv.blend(px, py, color, cover_x * cover_y * alpha);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(m: &mut Motes, seconds: f32) {
        for _ in 0..(seconds * 60.0) as usize {
            m.step(1.0 / 60.0);
        }
    }

    #[test]
    fn at_rest_each_corner_keeps_a_slow_swirl() {
        let mut m = Motes::new(360.0);
        run(&mut m, 2.0);
        assert_eq!(m.count(), 0, "idle: the agent is not there");
        m.phase = Phase::Listening;
        run(&mut m, 4.0);
        // 16 a second in each corner, living 1.6 to 3.2 s: about 38 a corner
        assert!((50..110).contains(&m.count()), "{}", m.count());
        // every one within reach of its corner's point
        assert!(m.motes.iter().filter(|x| x.alive).all(|x| {
            let ox = if x.side == 0 { HOME } else { 360.0 - HOME };
            (x.x - ox).hypot(x.y - HOME) < 17.0
        }));
    }

    #[test]
    fn a_voice_blows_its_corner_out_along_the_top_edge() {
        let mut m = Motes::new(360.0);
        m.phase = Phase::Speaking;
        m.push(0.8, 0.0);
        run(&mut m, 1.0);
        let blown: Vec<_> = m.motes.iter().filter(|x| x.alive && x.kind == Kind::Blown).collect();
        assert!(blown.len() > 150 && blown.iter().all(|x| x.side == 0), "{}", blown.len());
        assert!(blown.iter().any(|x| x.x > 100.0), "it travels along the edge");
        assert!(blown.iter().all(|x| x.y >= 1.0 && x.y < HEIGHT));
        // with reduced motion nothing is blown
        let mut still = Motes::new(360.0);
        still.reduced = true;
        still.phase = Phase::Speaking;
        still.push(0.8, 0.0);
        run(&mut still, 1.0);
        assert!(still.motes.iter().all(|x| !x.alive || x.kind != Kind::Blown));
    }

    #[test]
    fn there_are_never_more_than_nine_hundred_and_they_draw_in_two_colours() {
        let mut m = Motes::new(360.0);
        m.phase = Phase::Speaking;
        m.push(1.0, 1.0);
        run(&mut m, 3.0);
        assert!(m.count() <= N);
        let mut cv = Canvas::new(720, 200);
        m.draw(&mut cv, 0.0, 0xffe0_683a, 0xff1f_1d1c);
        let (mut warm, mut dark) = (0, 0);
        for (i, p) in cv.px.iter().enumerate() {
            if *p & 0x00ff_ffff != 0 {
                if i % 720 < 360 { warm += 1 } else { dark += 1 }
            }
        }
        assert!(warm > 100 && dark > 100);
    }
}
