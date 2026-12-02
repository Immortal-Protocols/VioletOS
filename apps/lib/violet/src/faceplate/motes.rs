//! Motes (round 19 as corrected the same evening; os/motes.js in the Faceplate reference,
//! ported as written): dust that lies along the edge of the screen in each top corner. The
//! agent at the left in accent, you at the right in the ink of the ground. One field for
//! both: the width of the screen, 128 high from the top edge, over whatever is under it.
//!
//! Every grain belongs to the edge: its home is a place along it (`s`: counted from the
//! middle of the corner's arc, positive along the top, negative down the side) and a depth
//! in from it (`d`), both drawn from exponential laws when the field is made, so the edge
//! itself is always the densest place. A grain sways about its home by itself; the band's
//! depth rises and falls like dunes; a voice runs along the edge from the corner outward
//! and swells the band. The dust keeps to the edge's own room (26 in from the top, 8 in
//! from the side, between the two round the corner) and goes out toward that limit, so it
//! never lies over what an application shows. It does not answer a touch.
//!
//! Drawn point by point: each grain adds a little of its colour where it lies, shared
//! between the four device pixels it lies between. Two flat colours.
use super::SCALE;
use crate::{Canvas, Color};

/// Grains to a corner in the reference.
pub const PER: usize = 14_000;
/// How far along the top edge and down the side the grains lie (the mean of an exponential law).
const TOP: f32 = 54.0;
const SIDE: f32 = 30.0;
/// Their depth in from the edge: four in five in a skin, one in five in a haze behind it.
const SKIN: f32 = 2.3;
const HAZE: f32 = 8.5;
/// The deepest a grain may lie: in from the top edge, in from the side.
pub const ROOM_TOP: f32 = 26.0;
pub const ROOM_SIDE: f32 = 8.0;
/// What a full voice adds to the lightest grains beyond the swelling of the band.
const LIFT: f32 = 5.0;
const HIST: usize = 128;
/// The height of the field.
pub const HEIGHT: f32 = 128.0;
/// The radius of the screen's corners the field follows.
pub const RADIUS: f32 = 24.0;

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

pub struct Motes {
    per: usize,
    /// Per grain: its home along the edge and in from it, where it is now, its share of a
    /// voice, its brightness, the pace and the phase of its sway.
    s0: Vec<f32>,
    d0: Vec<f32>,
    s: Vec<f32>,
    dp: Vec<f32>,
    u: Vec<f32>,
    b: Vec<f32>,
    w: Vec<f32>,
    ph: Vec<f32>,
    lattice: Vec<f32>,
    side: [Side; 2],
    t: f32,
    born: f32,
    width: f32,
    radius: f32,
    pub phase: Phase,
    /// How far the island is pulled down (0 to 1) and where the middle of its foot is.
    pub pull: (f32, f32, f32),
    /// With reduced motion the sway and the dunes run at a quarter.
    pub reduced: bool,
    /// What the grains have added to each device pixel (0 to 255), and whose colour it has.
    sum: Vec<f32>,
    whose: Vec<u8>,
}

struct Random(u32);
impl Random {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }
    fn expo(&mut self, mean: f32) -> f32 {
        -(1.0 - self.next() * 0.97).ln() * mean
    }
}

impl Motes {
    /// A field as wide as the screen (logical pixels), with the reference's number of grains.
    pub fn new(width: f32) -> Self {
        Self::with(width, RADIUS, PER, 0x9e37_79b9)
    }

    /// The same with another corner radius or fewer grains (the handset draws as many as it
    /// can at 60 frames a second; the look needs thousands, not hundreds).
    pub fn with(width: f32, radius: f32, per: usize, seed: u32) -> Self {
        let mut r = Random(seed | 1);
        let n = per * 2;
        let lattice = (0..64 * 64).map(|_| r.next()).collect();
        let (mut s0, mut d0, mut u, mut b, mut w, mut ph) = (Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n));
        for _ in 0..n {
            // shared out so the field is as dense on both sides of the corner's middle
            let s = if r.next() < TOP / (TOP + SIDE) { r.expo(TOP) } else { -r.expo(SIDE) };
            let mean = if r.next() < 0.8 { SKIN } else { HAZE };
            // a little deeper where the corner is
            d0.push(0.35 + r.expo(mean) * (1.0 + 1.1 * (-s.abs() / 38.0).exp()));
            s0.push(s);
            u.push(r.next().powf(2.4));
            b.push(0.35 + 0.65 * r.next().powf(1.5));
            w.push(0.35 + r.next() * 0.9);
            ph.push(r.next() * 6.2832);
        }
        let (pw, phh) = ((width * SCALE).round() as usize, (HEIGHT * SCALE).round() as usize);
        Self {
            per,
            s: s0.clone(),
            dp: d0.clone(),
            s0,
            d0,
            u,
            b,
            w,
            ph,
            lattice,
            side: [Side::new(), Side::new()],
            t: 0.0,
            born: 0.0,
            width,
            radius: radius.max(1.0),
            phase: Phase::Idle,
            pull: (0.0, 0.0, 0.0),
            reduced: false,
            sum: vec![0.0; pw * phh],
            whose: vec![0; pw * phh],
        }
    }

    /// The strip has come into view: the dust comes out of the corners and spreads along the edge.
    pub fn start(&mut self) {
        self.s.copy_from_slice(&self.s0);
        self.dp.copy_from_slice(&self.d0);
        self.born = 0.0;
        self.side = [Side::new(), Side::new()];
    }

    /// The two levels of this moment, 0 to 1: the agent's voice and yours.
    pub fn push(&mut self, agent: f32, you: f32) {
        self.side[0].level = if agent.is_finite() { agent.clamp(0.0, 1.0) } else { 0.0 };
        self.side[1].level = if you.is_finite() { you.clamp(0.0, 1.0) } else { 0.0 };
    }

    /// Smooth value noise between 0 and 1, repeating every 64.
    fn noise(&self, x: f32, y: f32) -> f32 {
        let (xi, yi) = (x.floor(), y.floor());
        let (fx, fy) = (x - xi, y - yi);
        let (u, v) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
        let (xi, yi) = (xi as i32, yi as i32);
        let (x0, x1) = ((xi & 63) as usize, ((xi + 1) & 63) as usize);
        let (y0, y1) = (((yi & 63) as usize) << 6, (((yi + 1) & 63) as usize) << 6);
        let (a, b, c, d) = (self.lattice[y0 | x0], self.lattice[y0 | x1], self.lattice[y1 | x0], self.lattice[y1 | x1]);
        a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v
    }

    pub fn step(&mut self, dt: f32) {
        self.t += dt;
        self.born = (self.born + dt / 0.8).min(1.0);
        let calm = if self.reduced { 0.25 } else { 1.0 };
        let t = self.t;
        for side in 0..2 {
            let thinking = side == 0 && self.phase == Phase::Thinking;
            self.side[side].follow(dt, 34.0, 7.0);
            let eased = self.side[side].eased;
            let off = side as f32 * 9.1;
            let (up, down) = (1.0 - (-dt * 26.0).exp(), 1.0 - (-dt * 5.5).exp());
            for k in 0..self.per {
                let i = side * self.per + k;
                let along = self.s[i].abs();
                let level = if self.phase == Phase::Idle {
                    0.0
                } else if thinking {
                    0.5 + 0.5 * (t * 5.2 - along / 13.0).sin()
                } else {
                    self.side[side].heard(along)
                };
                // along the edge: each grain sways about its home at its own pace, so the field
                // stays exactly as it was laid out; a voice draws it out a little
                let s = self.s0[i] * (1.0 + 0.22 * eased) + (2.0 + 7.0 * self.u[i]) * (t * self.w[i] + self.ph[i]).sin() * calm * (1.0 + 0.8 * level);
                self.s[i] = s;
                // in from the edge: the band rises and falls like dunes, and the whole band
                // swells with the voice, each grain by its own depth
                let dune = 1.0 + (self.noise(s / 18.0 - t * 0.3 + off, 7.7) - 0.5) * 0.9 * calm;
                let want = self.d0[i] * dune * (1.0 + if thinking { 0.8 } else { 2.4 } * level) + level * LIFT * self.u[i] * if thinking { 0.4 } else { 1.0 };
                // thrown at once, sinking back slowly
                self.dp[i] += (want - self.dp[i]) * if want > self.dp[i] { up } else { down };
            }
        }
    }

    /// Where a grain at `s` along the edge and `d` in from it lies, from the left corner.
    fn place(&self, s: f32, d: f32) -> (f32, f32) {
        let r = self.radius;
        let arc = r * core::f32::consts::FRAC_PI_4;
        if s > arc {
            (r + (s - arc), d)
        } else if s < -arc {
            (d, r + (-s - arc))
        } else {
            let th = core::f32::consts::FRAC_PI_4 + s / r;
            (r - th.cos() * (r - d), r - th.sin() * (r - d))
        }
    }

    /// The deepest a grain at `s` may lie: deeper along the top than down the side, and
    /// between the two round the corner.
    fn room(&self, s: f32) -> f32 {
        let arc = self.radius * core::f32::consts::FRAC_PI_4;
        if s > arc {
            ROOM_TOP
        } else if s < -arc {
            ROOM_SIDE
        } else {
            ROOM_SIDE + (ROOM_TOP - ROOM_SIDE) * ((s + arc) / (2.0 * arc))
        }
    }

    /// Draw the field with its top left at (0, top) in logical pixels, over whatever is there.
    pub fn draw(&mut self, cv: &mut Canvas, top: f32, accent: Color, ink: Color) {
        if self.phase == Phase::Idle {
            return;
        }
        let (w, h) = ((self.width * SCALE).round() as usize, (HEIGHT * SCALE).round() as usize);
        self.sum.iter_mut().for_each(|v| *v = 0.0);
        let near = (self.pull.0 * 3.0).min(1.0);
        let fade = 1.0 - ((self.pull.0 - 0.45) * 3.0).clamp(0.0, 1.0);
        let foot = h as f32 - 24.0 * SCALE;
        let out = 0.15 + 0.85 * self.born;
        let t = self.t;
        for side in 0..2 {
            let thinking = side == 0 && self.phase == Phase::Thinking;
            for k in 0..self.per {
                let i = side * self.per + k;
                let sv = self.s[i] * out;
                let along = sv.abs();
                // its room: the depth closes in on a limit and never passes it
                let room = self.room(sv);
                let d = room * (1.0 - (-(self.dp[i] * out) / room).exp());
                let (mut x, mut y) = self.place(sv, d);
                if side == 1 {
                    x = self.width - x;
                }
                if near > 0.0 {
                    // pulled: toward the island
                    let k = near * 0.6 * (0.35 + 0.65 * self.u[i]);
                    x += (self.pull.1 - x) * k;
                    y += (self.pull.2 - y) * k;
                }
                let (fx, fy) = (x * SCALE, y * SCALE);
                if fx < 0.0 || fy < 0.0 {
                    continue;
                }
                let (xi, yi) = (fx as usize, fy as usize);
                if xi + 1 >= w || yi + 1 >= h {
                    continue;
                }
                let level = if thinking { 0.5 + 0.5 * (t * 5.2 - along / 13.0).sin() } else { self.side[side].heard(along) };
                // a grain that comes near the limit of its room goes out: the field ends softly
                let near_limit = d / room;
                let mut alpha = 80.0 * self.b[i] * (0.7 + 0.6 * level) * fade * self.born * (1.0 - near_limit * near_limit * near_limit);
                if fy > foot {
                    alpha *= ((h as f32 - fy) / (24.0 * SCALE)).max(0.0);
                }
                let (ux, uy) = (fx - xi as f32, fy - yi as f32);
                let p = yi * w + xi;
                // shared between the four points it lies between
                for (o, share) in [(p, (1.0 - ux) * (1.0 - uy)), (p + 1, ux * (1.0 - uy)), (p + w, (1.0 - ux) * uy), (p + w + 1, ux * uy)] {
                    let add = alpha * share;
                    if add < 1.0 {
                        continue;
                    }
                    self.whose[o] = side as u8;
                    self.sum[o] = (self.sum[o] + add).min(255.0);
                }
            }
        }
        let top = (top * SCALE).round() as i32;
        for y in 0..h {
            let row = y * w;
            for x in 0..w {
                let a = self.sum[row + x];
                if a >= 1.0 {
                    cv.blend8(x as i32, top + y as i32, if self.whose[row + x] == 0 { accent } else { ink }, a as u8);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ACCENT: Color = 0xffe0_683a;
    const INK: Color = 0xff1f_1d1c;

    fn run(m: &mut Motes, seconds: f32) {
        for _ in 0..(seconds * 60.0) as usize {
            m.step(1.0 / 60.0);
        }
    }

    fn lit(cv: &Canvas, x: usize, y: usize) -> bool {
        cv.px[y * 720 + x] & 0x00ff_ffff != 0
    }

    #[test]
    fn most_grains_lie_at_the_edge_itself() {
        let m = Motes::new(360.0);
        let n = m.d0.len() as f32;
        // four in five in a skin of mean 2.3 (a little deeper at the corner): well over half within 4
        let skin = m.d0.iter().filter(|d| **d < 4.0).count() as f32 / n;
        assert!(skin > 0.55, "{skin}");
        // as dense on both sides of the corner's middle: the shares are 54 and 30 of 84
        let top = m.s0.iter().filter(|s| **s > 0.0).count() as f32 / n;
        assert!((top - 54.0 / 84.0).abs() < 0.02, "{top}");
        // fewer and fewer along the edge: more within the first 54 than in all the rest of the top
        let near = m.s0.iter().filter(|s| **s > 0.0 && **s < 54.0).count();
        let far = m.s0.iter().filter(|s| **s >= 54.0).count();
        assert!(near > far);
    }

    #[test]
    fn idle_draws_nothing_and_a_side_has_its_own_colour() {
        let mut m = Motes::new(360.0);
        let mut cv = Canvas::new(720, 256);
        run(&mut m, 1.0);
        m.draw(&mut cv, 0.0, ACCENT, INK);
        assert!(cv.px.iter().all(|p| p & 0x00ff_ffff == 0), "idle: the agent is not there");
        m.phase = Phase::Listening;
        m.start();
        run(&mut m, 2.0);
        m.draw(&mut cv, 0.0, ACCENT, INK);
        let (mut warm, mut dark) = (0, 0);
        for y in 0..256 {
            for x in 0..720 {
                let p = cv.px[y * 720 + x];
                if p & 0x00ff_ffff != 0 {
                    // the agent's dust is orange (more red than blue), yours is ink
                    if x < 360 { warm += ((p >> 16 & 0xff) > (p & 0xff) + 20) as usize } else { dark += 1 }
                }
            }
        }
        assert!(warm > 2000 && dark > 2000, "{warm} {dark}");
    }

    #[test]
    fn the_dust_keeps_to_the_room_of_the_edge_however_loud_the_voice() {
        let mut m = Motes::new(360.0);
        m.phase = Phase::Speaking;
        m.start();
        m.push(1.0, 1.0);
        run(&mut m, 3.0);
        let mut cv = Canvas::new(720, 256);
        m.draw(&mut cv, 0.0, ACCENT, INK);
        // along the top never deeper than 26 (the status bar's room is 36); down the side never
        // further in than 8 (the margin is 12): nothing lies over what an application shows
        for y in 0..256 {
            for x in 0..720 {
                let (lx, ly) = (x as f32 / 2.0, y as f32 / 2.0);
                let inside = ly > ROOM_TOP + 1.0 && lx > ROOM_SIDE + 1.0 && lx < 360.0 - ROOM_SIDE - 1.0;
                let corner = lx < RADIUS + 2.0 && ly < RADIUS + 2.0 || lx > 360.0 - RADIUS - 2.0 && ly < RADIUS + 2.0;
                assert!(!(inside && !corner && lit(&cv, x, y)), "a grain at {lx} {ly}");
            }
        }
        // and in silence the edge is never empty: the first rows under the top edge are lit near both corners
        let mut m = Motes::new(360.0);
        m.phase = Phase::Listening;
        m.start();
        run(&mut m, 3.0);
        let mut cv = Canvas::new(720, 256);
        m.draw(&mut cv, 0.0, ACCENT, INK);
        assert!((60..200).filter(|x| lit(&cv, *x, 1) || lit(&cv, *x, 2) || lit(&cv, *x, 3)).count() > 100);
        assert!((520..660).filter(|x| lit(&cv, *x, 1) || lit(&cv, *x, 2) || lit(&cv, *x, 3)).count() > 100);
    }

    #[test]
    fn a_voice_swells_the_band_and_every_grain_stays_about_its_home() {
        let mut quiet = Motes::new(360.0);
        quiet.phase = Phase::Listening;
        quiet.start();
        run(&mut quiet, 2.0);
        let mut loud = Motes::new(360.0);
        loud.phase = Phase::Listening;
        loud.start();
        loud.push(0.0, 1.0);
        run(&mut loud, 2.0);
        let mean = |m: &Motes, side: usize| m.dp[side * PER..(side + 1) * PER].iter().sum::<f32>() / PER as f32;
        assert!(mean(&loud, 1) > mean(&quiet, 1) * 2.0, "{} {}", mean(&loud, 1), mean(&quiet, 1));
        // the agent's side heard nothing
        assert!((mean(&loud, 0) - mean(&quiet, 0)).abs() < 0.2);
        // a grain sways about its home by at most 2 + 7 u, times 1.8 with a full voice
        for i in 0..loud.s.len() {
            let home = loud.s0[i] * (1.0 + 0.22 * loud.side[i / PER].eased);
            assert!((loud.s[i] - home).abs() <= (2.0 + 7.0 * loud.u[i]) * 1.8 + 0.01);
        }
    }

    #[test]
    fn the_dust_comes_out_of_the_corner_and_goes_when_the_island_is_pulled() {
        let mut m = Motes::new(360.0);
        m.phase = Phase::Listening;
        m.start();
        m.step(1.0 / 60.0);
        let mut cv = Canvas::new(720, 256);
        m.draw(&mut cv, 0.0, ACCENT, INK);
        // just arrived: scaled to 0.15, nothing as far as 120 along the top yet
        assert!((0..256).all(|y| !lit(&cv, 2 * 120, y)));
        run(&mut m, 2.0);
        m.pull = (0.8, 180.0, 60.0);
        let mut cv = Canvas::new(720, 256);
        m.draw(&mut cv, 0.0, ACCENT, INK);
        assert!(cv.px.iter().all(|p| p & 0x00ff_ffff == 0), "gone from 0.78");
    }
}
