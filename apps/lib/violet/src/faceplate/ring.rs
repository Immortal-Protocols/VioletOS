//! (8 Dec) The agent's ring (faceplate os/ring.js, itself a port of the Mac companion's
//! RingEngine in Ring.swift): dust on a circle, dense on the line and thinning away from it,
//! each grain on its own slow orbit. It breathes on two slow rhythms; a voice runs round both
//! sides from the top; thinking (and building), three comets chase round; loading, one arc
//! sweeps and stretches; in a key (`Hand`), one soft bright arc goes round once every 2.6 s
//! while the rest of the ring rests at a quarter of its light. Modes blend over about 0.4 s, so
//! nothing in it ever jumps.
//!
//! Ported number for number from `ringEngine` (the same seed, the same grains, the same
//! motion). The grains are small discs drawn straight into the canvas (an area-true square
//! when a grain is under two device pixels, a disc with a soft edge above), cut to the ring's
//! box as the reference's canvas cuts them: 522 grains at 90 points, 870 at 150, a few device
//! pixels each, so a whole ring costs a fraction of a millisecond.
//!
//! Two ways to use it:
//! - [`draw`]: stateless for the caller (a dark key's ring, `Mode::Hand` at ~28 points): the ring
//!   is a function of its mode and `t` while the mode stays, and a ring whose mode changes
//!   blends as the reference does (each ring on the screen keeps its own state here, found
//!   again by its size and place).
//! - [`Ring`]: an engine the caller owns, for a ring that hears a voice (`push`), as the agent's
//!   own screen has.
use super::SCALE;
use crate::{Canvas, Color};
use std::cell::RefCell;
use std::f32::consts::{PI, TAU};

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

/// Points of a ring (`ringEngine(points = 90)`): 3.4 grains a point on the line, 2.4 of the
/// finer dust that gathers in while it thinks or listens.
pub const POINTS: usize = 90;
/// The ring over the agent's first words (agent.js `drawLog`: `createRing(first, { points: 150 })`).
pub const FIRST_POINTS: usize = 150;
/// The ring while you talk to the agent on its screen (`data-orb3`: 120).
pub const TALK_POINTS: usize = 120;
/// The level of the last two thirds of a second, sampled 60 times a second.
const HIST: usize = 40;

#[derive(Clone, Copy)]
struct Grain {
    a: f32,
    o: f32,
    s: f32,
    v: f32,
    ph: f32,
    k: f32,
    faint: f32,
    rate: f32,
    extra: bool,
}

/// The reference's seeded random numbers (mulberry32 as ring.js writes it), so the dust lies as
/// it does there.
fn seeded(points: usize) -> impl FnMut() -> f32 {
    let mut state = (points as u32).wrapping_mul(7).wrapping_add(3);
    move || {
        state = state.wrapping_add(0x6d2b_79f5);
        let mut x = (state ^ (state >> 15)).wrapping_mul(1 | state);
        x = x.wrapping_add((x ^ (x >> 7)).wrapping_mul(61 | x)) ^ x;
        ((x ^ (x >> 14)) as f64 / 4_294_967_296.0) as f32
    }
}

fn grains(points: usize) -> Vec<Grain> {
    let mut rnd = seeded(points);
    let main = (points as f64 * 3.4).floor() as usize;
    let fine = (points as f64 * 2.4).floor() as usize;
    let mut out = Vec::with_capacity(main + fine);
    for _ in 0..main {
        let stray = rnd() < 0.2;
        let o = if stray {
            (if rnd() < 0.72 { 1. } else { -0.7 }) * (0.07 + rnd().powi(2) * 0.3)
        } else {
            (rnd() + rnd() + rnd() - 1.5) * 0.085
        };
        let a = rnd() * TAU;
        let s = 0.55 + rnd().powi(2) * 1.3;
        let v = (0.35 + rnd() * 0.9) * if rnd() < 0.85 { 1. } else { -0.5 };
        let ph = rnd() * TAU;
        let k = 0.35 + rnd() * 0.9;
        out.push(Grain { a, o, s, v, ph, k, faint: if stray { 0.55 } else { 1. }, rate: 0.7 + 0.9 * (ph % 1.).abs(), extra: false });
    }
    // finer dust close to the line that gathers in while it thinks or listens
    for _ in 0..fine {
        let o = (rnd() + rnd() + rnd() - 1.5) * 0.06;
        let ph = rnd() * TAU;
        let a = rnd() * TAU;
        let s = 0.4 + rnd().powi(2) * 0.9;
        let v = 0.3 + rnd() * 0.8;
        let k = 0.4 + rnd() * 0.9;
        let rate = 0.7 + 0.9 * rnd();
        out.push(Grain { a, o, s, v, ph, k, faint: 1., rate, extra: true });
    }
    out
}

fn thinking(m: Mode) -> bool {
    matches!(m, Mode::Think | Mode::Build)
}
fn joins(m: Mode) -> bool {
    matches!(m, Mode::Think | Mode::Listen | Mode::Build | Mode::Load)
}
fn spin_for(m: Mode, eased: f32) -> f32 {
    match m {
        Mode::Think | Mode::Build => 1.3,
        Mode::Hand => 0.12,
        Mode::Idle | Mode::Load => 0.25,
        Mode::Listen | Mode::Speak => 0.45 + eased * 1.2,
    }
}
fn one(on: bool) -> f32 {
    if on { 1. } else { 0. }
}

/// One ring: its grains and where its motion stands (ring.js `ringEngine`).
pub struct Ring {
    points: usize,
    grains: Vec<Grain>,
    mode: Mode,
    level: f32,
    eased: f32,
    spin: f32,
    acc: f32,
    t: f32,
    think_mix: f32,
    idle_mix: f32,
    spin_rate: f32,
    join_mix: f32,
    load_mix: f32,
    hand_mix: f32,
    hist: [f32; HIST],
    head: usize,
}

impl Ring {
    /// A new ring of `points`, at rest as ring.js makes it (idle, its time at 0).
    pub fn new(points: usize) -> Self {
        Ring {
            points,
            grains: grains(points),
            mode: Mode::Idle,
            level: 0.,
            eased: 0.,
            spin: 0.,
            acc: 0.,
            t: 0.,
            think_mix: 0.,
            idle_mix: 1.,
            spin_rate: 0.2,
            join_mix: 0.,
            load_mix: 0.,
            hand_mix: 0.,
            hist: [0.; HIST],
            head: 0,
        }
    }

    /// A ring that has been in `mode` for ever, at `t` seconds: every blend done, its spin as
    /// far round as that mode's rate takes it by `t`. (A ring in one mode is then a function of
    /// `t` alone: drawn afresh or stepped on from earlier, it stands the same.)
    pub fn settled(points: usize, mode: Mode, t: f64) -> Self {
        let mut r = Ring::new(points);
        r.settle(mode, t);
        r
    }

    fn settle(&mut self, mode: Mode, t: f64) {
        let t = t.rem_euclid(3600.);
        self.mode = mode;
        self.level = 0.;
        self.eased = 0.;
        self.hist = [0.; HIST];
        self.think_mix = one(thinking(mode));
        self.idle_mix = one(mode == Mode::Idle);
        self.load_mix = one(mode == Mode::Load);
        self.hand_mix = one(mode == Mode::Hand);
        self.join_mix = one(joins(mode));
        self.spin_rate = spin_for(mode, 0.);
        self.spin = (t * self.spin_rate as f64) as f32;
        self.t = t as f32;
    }

    pub fn points(&self) -> usize {
        self.points
    }
    pub fn mode(&self) -> Mode {
        self.mode
    }
    /// Change what it does: it blends over about 0.4 s.
    pub fn set(&mut self, mode: Mode) {
        self.mode = mode;
    }
    /// The voice it hears, 0 … 1 (the loudest since it last fell back).
    pub fn push(&mut self, level: f32) {
        self.level = self.level.max(level.clamp(0., 1.));
    }
    /// No voice in it and nothing of one left to fall back (it is off the screen).
    pub fn rest(&mut self) {
        self.level = 0.;
        self.eased = 0.;
        self.hist = [0.; HIST];
    }

    /// Let `dt` seconds pass. Steps of at most a twentieth of a second, as ring.js clamps a
    /// frame's; after a second or more away it stands as if it had been in its mode all along.
    pub fn step(&mut self, dt: f32) {
        if dt >= 1. {
            let t = self.t as f64 + dt as f64;
            self.settle(self.mode, t);
            return;
        }
        let mut left = dt.max(0.);
        while left > 0. {
            let d = left.min(0.05);
            self.tick(d);
            left -= d;
        }
    }

    /// Move it on to `t` seconds (a clock that only goes forward; a step back starts afresh).
    pub fn advance_to(&mut self, t: f64) {
        let t = t.rem_euclid(3600.) as f32;
        if t < self.t - 0.001 {
            self.settle(self.mode, t as f64);
        } else {
            self.step(t - self.t);
        }
    }

    fn tick(&mut self, dt: f32) {
        self.t += dt;
        let rate = if self.level > self.eased { 14. } else { 4.5 };
        self.eased += (self.level - self.eased) * (1. - (-dt * rate).exp());
        self.level *= (-dt * 2.6).exp();
        self.acc += dt;
        while self.acc > 1. / 60. {
            self.hist[self.head] = self.eased;
            self.head = (self.head + 1) % HIST;
            self.acc -= 1. / 60.;
        }
        let blend = 1. - (-dt * 5.).exp();
        let m = self.mode;
        self.think_mix += (one(thinking(m)) - self.think_mix) * blend;
        self.idle_mix += (one(m == Mode::Idle) - self.idle_mix) * blend;
        self.load_mix += (one(m == Mode::Load) - self.load_mix) * blend;
        self.hand_mix += (one(m == Mode::Hand) - self.hand_mix) * blend;
        let want = one(joins(m));
        self.join_mix += (want - self.join_mix) * (1. - (-dt * if want > self.join_mix { 3. } else { 2. }).exp());
        self.spin_rate += (spin_for(m, self.eased) - self.spin_rate) * blend;
        self.spin += dt * self.spin_rate;
    }

    /// It moves without news: in every mode but at rest under reduced motion (`moving`), while a
    /// voice is in it, or while a blend between two modes is still under way.
    pub fn lively(&self) -> bool {
        moving(self.mode) || self.eased > 0.004 || self.level > 0.004 || !self.blended()
    }

    fn blended(&self) -> bool {
        let m = self.mode;
        (self.think_mix - one(thinking(m))).abs() < 0.01
            && (self.idle_mix - one(m == Mode::Idle)).abs() < 0.01
            && (self.load_mix - one(m == Mode::Load)).abs() < 0.01
            && (self.hand_mix - one(m == Mode::Hand)).abs() < 0.01
            && (self.join_mix - one(joins(m))).abs() < 0.01
    }

    /// u: 0 now … 1 the oldest.
    fn past(&self, u: f32) -> f32 {
        let back = (u * (HIST as f32 - 1.)).round().clamp(0., HIST as f32 - 1.) as usize;
        self.hist[(self.head + 2 * HIST - 1 - back) % HIST]
    }

    /// Draw it centred on (cx, cy), `size` across (points), in `ink`, with the grain and fineness
    /// createRing gives a ring of that size on the phone's pixels (heavier grains when small, so
    /// it weighs what the Mac's does).
    pub fn draw(&self, cv: &mut Canvas, cx: f32, cy: f32, size: f32, ink: Color) {
        let fine = if size <= 44. { 0.8 } else { (0.8 + 0.2 * (size - 44.) / 46.).min(1.) };
        let grain = if size <= 48. { 2.1 } else { 1.45 };
        self.draw_with(cv, cx, cy, size, ink, 1., grain, fine);
    }

    /// ring.js `draw(g, cx, cy, size, colour, { alpha, grain, fine })`, in points.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_with(&self, cv: &mut Canvas, cx: f32, cy: f32, size: f32, ink: Color, alpha: f32, grain: f32, fine: f32) {
        let t = self.t;
        let breathe = 1. + 0.028 * (t * 0.82).sin() + 0.011 * (t * 1.93 + 1.3).sin();
        let big_r = size * 0.33 * (1. + 0.08 * self.eased) * breathe;
        let px = (size / 170. * grain).max(1.) * fine;
        let heads = [t * 2.6, t * 2.6 + TAU / 3., t * 2.6 + 2. * TAU / 3.];
        let every = if size < 48. { 2 } else { 1 };
        let (think_mix, load_mix, hand_mix, join_mix, idle_mix, eased) = (self.think_mix, self.load_mix, self.hand_mix, self.join_mix, self.idle_mix, self.eased);
        // the box the reference's canvas is (what is thrown past it is cut there), device px
        let half = size / 2.;
        let frame = [(cx - half) * SCALE, (cy - half) * SCALE, (cx + half) * SCALE, (cy + half) * SCALE];
        let clip = cv.clip();
        if frame[2] <= clip.x0 as f32 || frame[0] >= clip.x1 as f32 || frame[3] <= clip.y0 as f32 || frame[1] >= clip.y1 as f32 {
            return;
        }
        // (the voice's history is looked up round the ring only when there is one)
        let voiced = think_mix < 0.999 && self.hist.iter().any(|&h| h > 0.0005);
        // the load's sweeping arc and the key's calm one, per frame
        let load_head = t * 3.6 + 0.7 * (t * 2.1).sin();
        let load_len = 1.25 + 0.95 * (t * 2.1 + 1.4).sin();
        let hand_head = t * TAU / 2.6;
        let (hand_len, edge) = (2.1, TAU / 3.);
        let other = load_mix + hand_mix * 0.85;
        for (i, d) in self.grains.iter().enumerate() {
            if d.extra && (join_mix < 0.01 || i % every != 0) {
                continue;
            }
            let a = d.a + self.spin * d.v * 0.5;
            let (s, c) = a.sin_cos();
            let l = if voiced {
                let from = c.atan2(-s).abs() / PI;
                self.past(from) * (1. - think_mix) * if d.extra { 0.45 } else { 1. }
            } else {
                0.
            };
            let mut near = 0f32;
            if think_mix > 0.001 {
                for h in heads {
                    let behind = (h - a).rem_euclid(TAU);
                    let n = if behind < PI { (-behind * 1.25).exp() } else { (-(TAU - behind).powi(2) * 22.).exp() };
                    near = near.max(n);
                }
                near *= think_mix;
            }
            let breath = 0.02 * (t * 1.3 * d.rate + d.ph).sin() + 0.008 * (t * 0.6 + d.ph * 2.).sin();
            let wave = if think_mix > 0.001 { 0.016 * (3. * a - t * 2.2).sin() * think_mix } else { 0. };
            let mut gather = 1. - 0.6 * near + 0.2 * think_mix * (1. - near);
            let mut lit = 0.;
            if load_mix > 0.001 {
                let behind = (load_head - a).rem_euclid(TAU);
                if behind <= load_len {
                    lit += (behind / 0.1).min(1.) * ((load_len - behind) / 0.4).min(1.) * load_mix;
                }
            }
            if hand_mix > 0.001 {
                // the calm arc of a key: once round every 2.6 s, ends fading over a third of a turn
                let behind = (hand_head - a).rem_euclid(TAU);
                if behind <= hand_len {
                    let u = behind / hand_len;
                    let s1 = (behind / (edge * 0.35)).min(1.);
                    let s2 = ((hand_len - behind) / edge).min(1.);
                    lit += s1 * s2 * s2 * (3. - 2. * s2) * hand_mix * (0.85 + 0.15 * (u * PI).cos());
                }
            }
            let on = lit / other.max(0.001);
            gather = gather * (1. - other) + (1.3 - 1.05 * on) * other;
            let r = big_r * (1. + d.o * gather * (1. + 2.4 * l * d.k + 0.5 * eased) + 0.18 * l + breath + wave);
            let sz = (px * 2.6).min(px * d.s * (0.85 + 0.28 * l + 0.45 * near + 0.35 * on * other) * (1. + 0.06 * (t * 1.1 * d.rate + d.ph).sin()));
            let quiet = 0.8 + 0.2 * l - 0.08 * idle_mix;
            let mut base = quiet * (1. - think_mix) + (0.28 + (0.72 * near) / think_mix.max(0.001)) * think_mix;
            base = base * (1. - other) + (0.12 + 0.88 * on) * other;
            let shimmer = 0.94 + 0.06 * (t * 0.9 * d.rate + d.ph * 3.).sin();
            let join = if d.extra { join_mix * 0.85 } else { 1. };
            let op = alpha * (base * shimmer * if d.faint < 1. { 0.7 } else { 1. } * (1. - (d.o.abs() * 1.2).min(0.45))).min(1.) * join;
            if op <= 0.004 {
                continue;
            }
            dot(cv, frame, (cx + c * r) * SCALE, (cy + s * r) * SCALE, sz / 2. * SCALE, ink, op);
        }
    }
}

/// A grain: a disc of radius `r` centred on (x, y), device pixels, at opacity `op`, cut to
/// `frame` (left, top, right, bottom). Under two device pixels across it is a square of the
/// same area with its coverage per pixel (closely the disc's own at that size, for a third of
/// the work); larger, a disc with a soft edge.
fn dot(cv: &mut Canvas, frame: [f32; 4], x: f32, y: f32, r: f32, ink: Color, op: f32) {
    if r < 1. {
        let h = r * 0.886_226_9; // half the side of a square of the disc's area (√π / 2)
        let (l, t, rr, b) = ((x - h).max(frame[0]), (y - h).max(frame[1]), (x + h).min(frame[2]), (y + h).min(frame[3]));
        if rr <= l || b <= t {
            return;
        }
        for py in t.floor() as i32..b.ceil() as i32 {
            let cy = ((py as f32 + 1.).min(b) - (py as f32).max(t)).clamp(0., 1.);
            for qx in l.floor() as i32..rr.ceil() as i32 {
                let cx = ((qx as f32 + 1.).min(rr) - (qx as f32).max(l)).clamp(0., 1.);
                cv.blend(qx, py, ink, cx * cy * op);
            }
        }
        return;
    }
    let (x0, y0) = ((x - r - 0.5).max(frame[0]).floor() as i32, (y - r - 0.5).max(frame[1]).floor() as i32);
    let (x1, y1) = ((x + r + 0.5).min(frame[2]).ceil() as i32, (y + r + 0.5).min(frame[3]).ceil() as i32);
    for py in y0..y1 {
        let dy = py as f32 + 0.5 - y;
        for qx in x0..x1 {
            let dx = qx as f32 + 0.5 - x;
            let cover = (r + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0., 1.);
            if cover > 0. {
                cv.blend(qx, py, ink, cover * op);
            }
        }
    }
}

/// A ring drawn by [`draw`]: where it stood, how large, and when it was last drawn.
struct Kept {
    cx: f32,
    cy: f32,
    size: f32,
    t: f64,
    ring: Ring,
}

thread_local! {
    static KEPT: RefCell<Vec<Kept>> = const { RefCell::new(Vec::new()) };
}

/// The points a ring of `size` is made of: the agent's large ring is 150, every other 90.
fn points_for(size: f32) -> usize {
    if size >= 120. { FIRST_POINTS } else { POINTS }
}

/// Draw the ring centred at (cx, cy) points, `size` points across, at `t` seconds, in `ink`.
///
/// While its mode stays, the ring is a function of `t` alone. Each ring on the screen keeps its
/// own state here (found again by its size and the nearest place, so one that moves, as a key
/// riding on the keyboard does, is the same ring), and a mode that changes blends over 0.4 s
/// as ring.js blends it. A ring not drawn for two seconds is forgotten.
pub fn draw(cv: &mut Canvas, cx: f32, cy: f32, size: f32, mode: Mode, t: f64, ink: Color) {
    KEPT.with(|kept| {
        let mut kept = kept.borrow_mut();
        kept.retain(|k| t >= k.t - 0.5 && t - k.t < 2.);
        // the same ring: the same size, the nearest that has not been drawn at this `t` yet (or
        // the very one at this place, drawn again in the same frame)
        let mut best: Option<(usize, f32)> = None;
        for (i, k) in kept.iter().enumerate() {
            if (k.size - size).abs() > 0.5 {
                continue;
            }
            let far = (k.cx - cx).abs() + (k.cy - cy).abs();
            if (k.t - t).abs() < 1e-6 && far > 0.5 {
                continue;
            }
            if best.is_none_or(|(_, f)| far < f) {
                best = Some((i, far));
            }
        }
        let i = match best {
            Some((i, _)) => i,
            None => {
                if kept.len() >= 12 {
                    kept.remove(0);
                }
                kept.push(Kept { cx, cy, size, t, ring: Ring::settled(points_for(size), mode, t) });
                kept.len() - 1
            }
        };
        let k = &mut kept[i];
        k.ring.set(mode);
        k.ring.advance_to(t);
        k.cx = cx;
        k.cy = cy;
        k.t = t;
        k.ring.draw(cv, cx, cy, size, ink);
    })
}

/// Whether the ring moves at `t` (it always does unless motion is reduced, when an idle ring
/// stands): the caller keeps drawing frames while this is true. ring.js stops its frames only
/// for an idle ring under reduced motion.
pub fn moving(mode: Mode) -> bool {
    !(mode == Mode::Idle && super::look().is("reduce", "on"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grains_are_those_of_ring_js() {
        // 90 points: 306 grains on the line and 216 of the finer dust; 150: 510 and 360
        assert_eq!(grains(90).len(), 522);
        assert_eq!(grains(150).len(), 870);
        assert_eq!(grains(90).iter().filter(|g| g.extra).count(), 216);
        let g = grains(90);
        let near = g.iter().filter(|g| !g.extra && g.faint == 1.).count() as f32 / 306.;
        assert!((0.72..0.88).contains(&near), "{near}");
        assert!(g.iter().filter(|g| !g.extra && g.faint == 1.).all(|g| g.o.abs() <= 0.1275));
    }

    fn lit(ring: &Ring, size: f32) -> (usize, f32) {
        let n = (size * SCALE) as usize + 8;
        let mut cv = Canvas::new(n, n);
        let mid = n as f32 / 2. / SCALE;
        ring.draw(&mut cv, mid, mid, size, 0xffff_ffff);
        let mut count = 0;
        let mut sum = 0.;
        for v in cv.px.iter() {
            let v = (v & 0xff) as f32;
            if v > 0. {
                count += 1;
                sum += v;
            }
        }
        (count, sum)
    }

    #[test]
    fn a_ring_in_one_mode_is_a_function_of_its_time() {
        // stepped there frame by frame, or made at that time: the same ring
        let mut stepped = Ring::settled(POINTS, Mode::Hand, 3.0);
        for _ in 0..30 {
            stepped.step(1. / 60.);
        }
        let fresh = Ring::settled(POINTS, Mode::Hand, 3.5);
        assert!((stepped.spin - fresh.spin).abs() < 1e-3, "{} {}", stepped.spin, fresh.spin);
        assert_eq!(lit(&stepped, 28.).0, lit(&fresh, 28.).0);
    }

    #[test]
    fn the_hand_arc_goes_round_once_every_two_point_six_seconds() {
        // its light is gathered where the arc is; 2.6 s later it is there again, half a period
        // later across the ring
        let bright_at = |t: f64| {
            let r = Ring::settled(POINTS, Mode::Hand, t);
            let n = (60. * SCALE) as usize;
            let mut cv = Canvas::new(n, n);
            r.draw(&mut cv, 30., 30., 60., 0xffff_ffff);
            let (mut sx, mut sy) = (0., 0.);
            for y in 0..n {
                for x in 0..n {
                    let v = (cv.px[y * n + x] & 0xff) as f32;
                    sx += v * (x as f32 - n as f32 / 2.);
                    sy += v * (y as f32 - n as f32 / 2.);
                }
            }
            sy.atan2(sx)
        };
        let (a, b) = (bright_at(10.), bright_at(12.6));
        let d = (a - b).rem_euclid(TAU);
        assert!(!(0.35..TAU - 0.35).contains(&d), "{a} {b}");
        let c = bright_at(11.3);
        let half = (a - c).rem_euclid(TAU);
        assert!((PI - half).abs() < 0.6, "half a period later it is across: {a} {c}");
    }

    #[test]
    fn modes_blend_and_do_not_jump() {
        let mut r = Ring::settled(POINTS, Mode::Idle, 1.);
        let (before, _) = lit(&r, 90.);
        r.set(Mode::Think);
        r.step(1. / 60.);
        let (after, _) = lit(&r, 90.);
        // the fine dust has only begun to gather in: almost the same pixels are lit
        assert!((after as f32 - before as f32).abs() / (before as f32) < 0.25, "{before} → {after}");
        assert!(r.lively());
        r.step(0.9);
        r.step(0.9);
        r.step(0.9);
        assert!(r.blended());
    }

    #[test]
    fn a_voice_swells_it_and_it_falls_back() {
        let mut r = Ring::settled(POINTS, Mode::Speak, 1.);
        let (_, quiet) = lit(&r, 90.);
        for _ in 0..20 {
            r.push(1.);
            r.step(1. / 60.);
        }
        let (_, loud) = lit(&r, 90.);
        assert!(loud > quiet * 1.05, "{quiet} → {loud}");
        r.step(0.9);
        r.step(0.9);
        assert!(r.eased < 0.05);
    }

    #[test]
    fn the_kept_ring_follows_a_moving_key() {
        let mut cv = Canvas::new(200, 200);
        draw(&mut cv, 20., 20., 28., Mode::Hand, 5.0, 0xffff_ffff);
        draw(&mut cv, 20., 24., 28., Mode::Hand, 5.016, 0xffff_ffff);
        assert_eq!(KEPT.with(|k| k.borrow().len()), 1);
        // two keys in one frame: two rings
        draw(&mut cv, 70., 24., 28., Mode::Hand, 5.016, 0xffff_ffff);
        assert_eq!(KEPT.with(|k| k.borrow().len()), 2);
    }

    #[test]
    fn what_a_ring_costs() {
        // (`cargo test -p violet --release ring -- --nocapture` prints it)
        let mut cv = Canvas::new(720, 1600);
        let mut r = Ring::settled(FIRST_POINTS, Mode::Think, 2.);
        let n = 200;
        let start = std::time::Instant::now();
        for _ in 0..n {
            r.step(1. / 60.);
            r.draw(&mut cv, 180., 250., 166., 0xffff_ffff);
        }
        eprintln!("ring 166 thinking: {:.3} ms a frame", start.elapsed().as_secs_f64() / n as f64 * 1000.);
        let mut r = Ring::settled(FIRST_POINTS, Mode::Idle, 2.);
        let start = std::time::Instant::now();
        for _ in 0..n {
            r.step(1. / 60.);
            r.draw(&mut cv, 180., 250., 166., 0xffff_ffff);
        }
        eprintln!("ring 166 idle: {:.3} ms a frame", start.elapsed().as_secs_f64() / n as f64 * 1000.);
        let mut k = Ring::settled(POINTS, Mode::Hand, 2.);
        let start = std::time::Instant::now();
        for _ in 0..n {
            k.step(1. / 60.);
            k.draw(&mut cv, 60., 60., 28., 0xffff_ffff);
        }
        eprintln!("ring 28 hand: {:.3} ms a frame", start.elapsed().as_secs_f64() / n as f64 * 1000.);
    }
}

#[cfg(test)]
mod shot {
    use super::*;
    /// `RING_SHOT=dir cargo test -p violet ring::shot -- --nocapture`: pictures of the ring in
    /// each mode, 180 points across, white on black (PGM), for a look by eye.
    #[test]
    fn pictures() {
        let Ok(dir) = std::env::var("RING_SHOT") else { return };
        for (name, mode, size, points) in [("idle", Mode::Idle, 166., FIRST_POINTS), ("listen", Mode::Listen, 166., FIRST_POINTS), ("think", Mode::Think, 166., FIRST_POINTS), ("hand", Mode::Hand, 28., POINTS), ("load", Mode::Load, 90., POINTS), ("pend", Mode::Think, 32., POINTS)] {
            let n = (size * SCALE) as usize + 20;
            let mut cv = Canvas::new(n, n);
            let r = Ring::settled(points, mode, 4.0);
            r.draw(&mut cv, n as f32 / 2. / SCALE, n as f32 / 2. / SCALE, size, 0xffff_ffff);
            let mut out = format!("P5 {n} {n} 255\n").into_bytes();
            out.extend(cv.px.iter().map(|p| (p & 0xff) as u8));
            std::fs::write(format!("{dir}/ring-{name}.pgm"), out).unwrap();
        }
    }
}
