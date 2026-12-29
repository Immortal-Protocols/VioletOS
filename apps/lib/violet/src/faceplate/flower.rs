//! The flower one sees while Violet makes an app, for whoever has it from the OS Store (`made.rs` asks `work`). Two films, drawn by hand: a seed that becomes a flower and a seed again (`Film::Seed`), and a blossom that opens with the day and
//! closes with the night (`Film::Day`).
//!
//! (28 December 2026, the owner: "it should grow as a growing flower, from basically very small to becoming a full blooming flower, visually stimulating … beautiful, hand drawn". Of the first ones: "very sloppy, not hand drawn", "no different falloff
//! on the line, no taper", no lines of impact. Of the next, a slow time-lapse, which `Film::Day` still is: "no character, weird slow easing, no emotion, no hand-drawn feel"; and of its blossom that it was too big, fat and flat.)
//!
//! It was drawn on the canvas (companion/mac/taste/os-store/v26/flower26.js: `live` and `day`), and is the same here, number for number: whoever changes one changes the other, and holds them beside each other (`the_same_as_on_the_canvas`).
//!
//! - **The seed acts.** It hops into the ground, peeps out and looks round, crouches and jumps up, stretches its leaves, holds its breath, and bursts open petal by petal; it sways, sighs, lets its petals go one by one, and hops on as a seed. Quick
//!   where it goes, still where it waits: that is in keys (`keys`, `F3`), not in one long curve.
//! - **Twelve drawings a second, each held till the next**, as a drawn film is. Between two of them nothing is another, so nothing is drawn. Every line has three sheets (`Hand`), changed six times a second: one sees a hand, and no trembling.
//! - **One even line, with round ends.** No two petals or leaves are alike and no line is quite straight: the hand's way (`stray`) belongs to the leaf and grows with it.
//! - **The blossom is a body.** Petals stand round the stem's end, each a blade that is bent along its way, closed over each other as a bud. How it is built is a table (`Shape`): a cup of five for the one that acts, a plate for the day's.
//! - **What is in front hides what is behind.** A blade takes away what was drawn where it is, and then has its line. That is done in the picture of the line alone (how much ink a pixel gets), so it needs to know nothing of what it stands on:
//!   on one tone it is the same as filling the blade with that.
//!
//! A picture is a function of its clocks ([`Moment`]); `made/plant.rs` has them.
use super::SCALE;
use crate::{Canvas, Color, Rect};
use std::cell::RefCell;
use std::f32::consts::{PI, TAU};

const DEG: f32 = PI / 180.;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Film {
    Seed,
    Day,
}
impl Film {
    /// It begins again after so long (s).
    pub fn long(self) -> f32 {
        match self {
            Film::Seed => DRAWINGS as f32 / DRAWN,
            Film::Day => 9.,
        }
    }
    /// When all of it is open. What has a share goes as far as this and stays.
    pub fn bloom(self) -> f32 {
        match self {
            Film::Seed => 60.5 / DRAWN,
            Film::Day => 5.2,
        }
    }
    /// And until when it stands so, before it goes back.
    pub fn stands(self) -> f32 {
        match self {
            Film::Seed => 78.5 / DRAWN,
            Film::Day => 6.1,
        }
    }
    /// So many of its own lengths are as high as its box.
    fn high(self) -> f32 {
        match self {
            Film::Seed => 182.,
            Film::Day => 172.,
        }
    }
}
/// So many drawings a second the seed's film has, and so many are all of it.
pub const DRAWN: f32 = 12.;
pub const DRAWINGS: i32 = 100;
/// How far the film is (s), and for how long it has stood somewhere: it sways and breathes on; the seed's changes its sheets.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Moment {
    pub t: f32,
    pub lives: f32,
    /// Of the seed's: it stands, and sways as it does in bloom, so many drawings of that by now; and how much.
    pub sways: f32,
    pub much: f32,
}
impl Moment {
    /// Which drawing of the seed's film that is, and which sheet.
    fn drawing(&self) -> (i32, i32) {
        let of = |t: f32| (t * DRAWN + 1e-3).floor() as i32;
        let f = of(self.t).rem_euclid(DRAWINGS);
        (f, (f + of(self.lives.max(0.))).div_euclid(2).rem_euclid(3))
    }
}
/// How much each line of a drawing is another than on the sheet before, and which of the three sheets it is. (Nothing: it is drawn once.)
#[derive(Clone, Copy)]
struct Hand {
    lives: f32,
    sheet: i32,
}
impl Hand {
    const ONCE: Hand = Hand { lives: 0., sheet: 0 };
    fn again(&self, at: (i32, f32), n: i32) -> f32 {
        if self.lives == 0. { 0. } else { self.lives * on_its_way(at, n + 500 + self.sheet * 131) }
    }
}
/// Keys: a drawing and what is there, one after the other; between two of them soft, and never past one that turns.
fn keys(k: &[(f32, f32)], f: f32) -> f32 {
    let last = k.len() - 1;
    if f <= k[0].0 {
        return k[0].1;
    }
    if f >= k[last].0 {
        return k[last].1;
    }
    let i = (0..last).find(|&i| k[i + 1].0 >= f).unwrap_or(0);
    let (a, b, c, d) = (k[i.saturating_sub(1)], k[i], k[i + 1], k[(i + 2).min(last)]);
    let t = (f - b.0) / (c.0 - b.0);
    let way = |p: (f32, f32), q: (f32, f32), r: (f32, f32)| if (q.1 - p.1) * (r.1 - q.1) <= 0. { 0. } else { (r.1 - p.1) / if r.0 == p.0 { 1. } else { r.0 - p.0 } * (c.0 - b.0) };
    let (m, n) = (way(a, b, c), way(b, c, d));
    b.1 + t * m + t * t * (3. * (c.1 - b.1) - 2. * m - n) + t * t * t * (2. * (b.1 - c.1) + m + n)
}

type P2 = [f32; 2];
type P3 = [f32; 3];
fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}
fn within(t: f32, a: f32, b: f32) -> f32 {
    ((t - a) / (b - a)).clamp(0., 1.)
}
/// How far something is that begins at a and has come to rest at b: no speed at either end, most of it before the middle, a long rest.
fn grows(t: f32, a: f32, b: f32) -> f32 {
    1. - (1. - within(t, a, b).powf(1.9)).powf(3.1)
}
/// The same, evener: for what turns.
fn turns(t: f32, a: f32, b: f32) -> f32 {
    let x = within(t, a, b);
    x * x * x * (10. - 15. * x + 6. * x * x)
}
/// Between -1 and 1, for each number always the same.
fn rnd(n: i32) -> f32 {
    let mut h = (n as u32 ^ 0x9e37_79b9).wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    (f64::from(h) / 2_147_483_648. - 1.) as f32
}
/// The hand's own way: at `s` along the line `n`, always the same there.
fn stray(s: f32, n: i32) -> f32 {
    on_its_way(way(s), n)
}
/// Between which two places of it that is, and how far.
fn way(s: f32) -> (i32, f32) {
    let t = s - s.floor();
    (s.floor() as i32, t * t * (3. - 2. * t))
}
fn on_its_way((i, u): (i32, f32), n: i32) -> f32 {
    rnd(n * 977 + i) * (1. - u) + rnd(n * 977 + i + 1) * u
}
fn add<const N: usize>(p: P3, more: [(P3, f32); N]) -> P3 {
    more.into_iter().fold(p, |o, (v, k)| [o[0] + v[0] * k, o[1] + v[1] * k, o[2] + v[2] * k])
}
fn unit(v: P3) -> P3 {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    v.map(|x| x / if l > 0. { l } else { 1. })
}
fn cross(a: P3, b: P3) -> P3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// So many pieces a blade is long.
const N: usize = 20;
const LINE: usize = 2 * (N + 1);
/// A piece of the drawing: a line, and whether it is open, or goes round something that hides what is behind it. (In its own lengths, its ground at 0, 0; up is up.)
#[derive(Clone, Copy)]
struct Piece {
    line: [P2; LINE],
    n: usize,
    open: bool,
    /// Its rib, and how much of that is drawn.
    rib: [P2; N + 1],
    ribs: f32,
    /// A dot instead: how large, and how flat it is pressed.
    dot: Option<(f32, f32)>,
    /// How near to us it is.
    z: f32,
}
impl Piece {
    const NONE: Piece = Piece { line: [[0.; 2]; LINE], n: 0, open: false, rib: [[0.; 2]; N + 1], ribs: 0., dot: None, z: 0. };
    fn open(line: impl IntoIterator<Item = P2>) -> Piece {
        let mut is = Piece { open: true, ..Piece::NONE };
        for p in line {
            is.line[is.n] = p;
            is.n += 1;
        }
        is
    }
    fn dot(at: P2, r: f32, flat: f32) -> Piece {
        let mut is = Piece { n: 1, dot: Some((r, flat)), ..Piece::NONE };
        is.line[0] = at;
        is
    }
    fn line(&self) -> &[P2] {
        &self.line[..self.n]
    }
}

/// A petal, a leaf, a sepal: a blade that comes out of `base` between the way `up` and the way `out` (`side`: across it), so long and so wide.
struct Blade {
    base: P3,
    up: P3,
    out: P3,
    side: P3,
    long: f32,
    wide: f32,
    /// Its angle from `up` at its foot and at its tip.
    bend: [f32; 2],
    /// Where it is widest, and how round its end is.
    full: f32,
    round: f32,
    /// How much its sides come in.
    cup: f32,
    /// Which one it is: that is its hand's way; and what of that is another on each sheet.
    n: i32,
    hand: Hand,
}
/// What of each place of a blade is the same in all of them: how far along it is, and how much further the next one; the logarithms of how far it is from its foot and from its tip; how much of the hand's way there is; and where on that it is,
/// along the sides and as a wave of their edge.
#[derive(Clone, Copy)]
struct Place {
    s: f32,
    on: f32,
    ln: [f32; 2],
    hand: f32,
    ways: [(i32, f32); 2],
}
fn places() -> &'static [Place; N + 1] {
    static ALL: std::sync::OnceLock<[Place; N + 1]> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let along = |i: usize| 1. - (1. - i as f32 / N as f32).max(0.).powf(1.9);
        std::array::from_fn(|i| {
            let s = along(i);
            Place { s, on: if i < N { along(i + 1) - s } else { 0. }, ln: [s.ln(), (1. - s).ln()], hand: (PI * (s * 1.15 + 0.08).min(1.)).sin().max(0.).sqrt(), ways: [s * 2.6, s * 2.2].map(way) }
        })
    })
}
impl Blade {
    /// Its outline, from its foot over its tip and back, its rib, and how near to us it is.
    fn piece(&self) -> Piece {
        let Blade { base, up, out, side, long, wide, bend, full, round, cup, n, hand: sheet } = *self;
        let top = (full / (full + round)).powf(full) * (round / (full + round)).powf(round);
        let mut is = Piece { n: LINE, ..Piece::NONE };
        let (mut a, mut r) = (0., 0.);
        let hand = (long / 26.).min(1.);
        for (i, at) in places().iter().enumerate() {
            let s = at.s;
            let (sin, cos) = mix(bend[0], bend[1], s).sin_cos();
            let w = if i == 0 || i == N { 0. } else { wide * (full * at.ln[0] + round * at.ln[1]).exp() / top };
            let p = add(base, [(up, a), (out, r)]);
            let inn = add([0.; 3], [(out, -cos), (up, sin)]);
            let c = cup * w * w / if wide == 0. { 1. } else { wide };
            let (h, [side_way, edge]) = (hand * at.hand, at.ways);
            let l = add(p, [(side, w + h * (1.5 * on_its_way(side_way, n) + sheet.again(side_way, n))), (inn, c), (out, h * (0.7 * on_its_way(edge, n + 40) + sheet.again(side_way, n + 3)))]);
            let q = add(p, [(side, -w - h * (1.5 * on_its_way(side_way, n + 7) + sheet.again(side_way, n + 5))), (inn, c), (up, h * (0.7 * on_its_way(edge, n + 50) + sheet.again(side_way, n + 9)))]);
            (is.line[i], is.line[LINE - 1 - i], is.rib[i]) = ([l[0], l[1]], [q[0], q[1]], [p[0], p[1]]);
            if i == 8 {
                is.z = p[2] + inn[2] * c;
            }
            (a, r) = (a + cos * long * at.on, r + sin * long * at.on);
        }
        is
    }
}

/// How a blossom is built.
struct Shape {
    /// How many petals stand in its ring, and within that.
    outer: usize,
    inner: usize,
    /// How long one is as a bud and open, and how much shorter the inner ones are; how wide as a bud, open, and an inner one open.
    long: [f32; 2],
    short: f32,
    wide: [f32; 3],
    /// How far they fold (degrees): at the foot closed and open, the inner ones closed and open; at the tip closed, open, and an inner one open.
    foot: [f32; 4],
    tip: [f32; 3],
    /// Open: where a petal is widest, how round its end is, and how much its sides come in.
    full: f32,
    round: f32,
    cup: f32,
    /// How far it turns to us as a bud and open (degrees).
    turn: [f32; 2],
    /// In its middle: a line that goes round and round, so large, or so many threads.
    heart: f32,
    threads: usize,
    sepal: [f32; 2],
}
/// Six petals and five within them, turned to us as a plate.
const PLATE: Shape = Shape { outer: 6, inner: 5, long: [31., 56.], short: 0.74, wide: [11.5, 21.5, 17.], foot: [40., 66., 24., 50.], tip: [-34., 101., 78.], full: 1.02, round: 0.42, cup: 0.1, turn: [6., 74.], heart: 9.4, threads: 0, sepal: [21., 5.6] };
/// Five petals that stand as a cup, looked into from above its rim: half as wide as the stem is high, and fine threads in its middle.
const CUP: Shape = Shape { outer: 5, inner: 0, long: [19., 35.], short: 0.7, wide: [7., 12.6, 7.], foot: [34., 46., 20., 30.], tip: [-30., 88., 52.], full: 0.95, round: 0.58, cup: 0.34, turn: [4., 46.], heart: 0., threads: 3, sepal: [11.5, 3.1] };
/// The blossom at the end of a stem.
struct Blossom {
    shape: &'static Shape,
    hand: Hand,
    base: P2,
    /// How large its bud is, how far each petal is (the outer ones, the inner ones), how far it has turned to us, and how far it leans to the side.
    size: f32,
    open: [[f32; 6]; 2],
    face: f32,
    lean: f32,
    /// Only the outer ones, for the smallest sizes.
    few: bool,
    /// How much of its heart is there, and of its sepals; and whether its petals are.
    heart: f32,
    sepals: f32,
    petals: bool,
}
/// What a petal does once it has let go: where it is, how far it has turned, how much is left of it.
struct Off {
    at: P2,
    turn: f32,
    size: f32,
}
impl Blossom {
    fn put(&self, all: &mut Vec<Piece>, off: Option<&dyn Fn(i32, P3, P2) -> Off>) {
        let (first, size, base, is, hand) = (all.len(), self.size, [self.base[0], self.base[1], 0.], self.shape, self.hand);
        let ((sl, cl), (sg, cg)) = (self.lean.sin_cos(), (mix(is.turn[0], is.turn[1], self.face) * DEG).sin_cos());
        let a = unit([sl, cl * cg, cl * sg]);
        let b = unit(add([1., 0., 0.], [(a, -a[0])]));
        let c = cross(b, a);
        let round = |psi: f32| {
            let (s, co) = psi.sin_cos();
            (add([0.; 3], [(b, co), (c, s)]), add([0.; 3], [(b, -s), (c, co)]))
        };
        let mut ring = |count: usize, inner: bool| {
            for i in 0..count {
                let n = i as i32 + if inner { 20 } else { 0 };
                let o = self.open[usize::from(inner)][i];
                let (out, side) = round((i as f32 + if inner { 0.5 } else { 0. }) * TAU / count as f32 + 0.1 * rnd(n + 3) + 0.35);
                let l = if inner { is.short } else { 1. } * (1. + 0.07 * rnd(n + 11));
                let or = |a: f32, b: f32| if inner { a } else { b };
                let mut p = Blade {
                    base: add(base, [(out, size * mix(1.5, or(4., 5.), o)), (a, or(2. * size, 0.))]),
                    up: a, out, side, n: n * 3 + 5, hand,
                    long: size * l * mix(is.long[0], is.long[1], o),
                    wide: size * l * mix(is.wide[0], or(is.wide[2], is.wide[1]), o) * (1. + 0.08 * rnd(n + 17)),
                    bend: [mix(or(is.foot[2], is.foot[0]), or(is.foot[3], is.foot[1]), o) * DEG, mix(is.tip[0], or(is.tip[2], is.tip[1]), o) * DEG],
                    full: mix(0.72, is.full, o), round: mix(0.86, is.round, o), cup: mix(0.62, is.cup, o),
                }.piece();
                if let Some(off) = off {
                    let m = p.line().iter().fold([0.; 2], |s, q| [s[0] + q[0] / LINE as f32, s[1] + q[1] / LINE as f32]);
                    let d = off(n, out, m);
                    if d.size < 0.02 {
                        continue;
                    }
                    let (s, co) = d.turn.sin_cos();
                    for q in &mut p.line {
                        let (x, y) = ((q[0] - m[0]) * d.size, (q[1] - m[1]) * d.size);
                        *q = [m[0] + d.at[0] + x * co - y * s, m[1] + d.at[1] + x * s + y * co];
                    }
                }
                p.z += or(0.01, 0.);
                all.push(p);
            }
        };
        if self.petals && !self.few && self.open[0][0] > 0.02 {
            ring(is.inner, true);
        }
        if self.petals {
            ring(is.outer, false);
        }
        let heart = self.heart * turns(self.open[usize::from(!self.few)][3], if self.few { 0.3 } else { 0.06 }, 0.85) * turns(self.face, 0.5, 0.92);
        if heart > 0.04 && !self.few {
            for i in 0..is.threads as i32 {
                // (each a little different, and a hand's)
                let (out, _) = round((i as f32 + 0.2) * TAU / is.threads as f32 + 0.25 * rnd(i + 31 + hand.sheet * 9));
                let (r, high) = ((5.4 + 1.2 * rnd(i + 41)) * size, (12.5 + 2. * rnd(i + 51) + 0.5 * rnd(i + hand.sheet * 7)) * size * heart);
                let line = [0f32, 0.35, 0.7, 1.].map(|k| add(base, [(a, 2. * size + high * k), (out, r * k.powf(1.5))]));
                all.push(Piece { z: line[1][2] + 1., ..Piece::open(line.map(|p| [p[0], p[1]])) });
            }
        }
        if is.heart * heart > 0.04 {
            // (round and round, on the ground of the blossom)
            let r = size * is.heart * heart;
            let mut p = Piece::open((0..=34).map(|i| {
                let k = i as f32 / 34.;
                let (q, (s, co)) = (r * (1. - 0.8 * k) * (1. + 0.06 * rnd(i + 70)), (k * 2.1 * TAU + 0.8).sin_cos());
                let at = add(base, [(b, q * co), (c, q * s), (a, size * if self.few { 3. } else { 4. })]);
                [at[0], at[1]]
            }));
            (p.open, p.z) = (false, 999.);
            all.push(p);
        }
        let sepals = self.sepals * turns(size, 0.2, 0.75);
        if sepals > 0.04 {
            for i in 0..5 {
                let o = (self.open[0][i] * 1.5).clamp(0., 1.);
                let (out, side) = round((i as f32 + 0.5) * TAU / 5. + 0.35);
                let mut p = Blade { base: add(base, [(a, -1.5 * size)]), up: a, out, side, n: 90 + i as i32, hand, long: size * is.sepal[0] * sepals, wide: size * is.sepal[1] * sepals, bend: [mix(52., 84., o) * DEG, mix(-14., 128., o) * DEG], full: 0.7, round: 0.95, cup: 0.3 }.piece();
                p.z += mix(2.5, -14., o);
                all.push(p);
            }
        }
        all[first..].sort_by(|p, q| p.z.total_cmp(&q.z));
    }
}

/// The stem: `long`, hooked over at its end by `hook`, leaning by `lean`; the places along it, each with the way it goes there.
struct Stem([P3; 41]);
impl Stem {
    fn new(long: f32, hook: f32, lean: f32, hand: Hand) -> Stem {
        let (mut x, mut y) = (0., 0.);
        Stem(std::array::from_fn(|i| {
            let s = i as f32 / 40.;
            let t = 90. * DEG - lean * (0.35 + s) - hook * ((s - 0.45) / 0.55).clamp(0., 1.).powf(1.6) - 0.05 * (stray(s * 3.1, 8) + hand.again(way(s * 2.6), 8)) * (long / 60.).min(1.);
            let is = [x, y, t];
            (x, y) = (x + t.cos() * long / 40., y + t.sin() * long / 40.);
            is
        }))
    }
    fn on(&self, s: f32) -> P3 {
        let f = s.clamp(0., 1.) * 40.;
        let i = (f as usize).min(39);
        std::array::from_fn(|j| mix(self.0[i][j], self.0[i + 1][j], f - i as f32))
    }
    fn line(&self) -> Piece {
        Piece::open(self.0.iter().map(|p| [p[0], p[1]]))
    }
    /// A leaf on it, `at` so far up: it lies along the shoot first, then folds away from it, and hangs a little at its end.
    #[allow(clippy::too_many_arguments)]
    fn leaf(&self, long: f32, at: f32, way: f32, big: f32, o: f32, n: i32) -> Piece {
        let [x, y, t] = self.on((at / long.max(1.)).min(0.93));
        let a = t + way * mix(10., 50., o) * DEG;
        let (up, out) = ([a.cos(), a.sin(), 0.], [(a - way * 90. * DEG).cos(), (a - way * 90. * DEG).sin(), 0.]);
        let k = mix(0.35, 1., o);
        Blade { base: [x, y, 0.], up, out, side: unit([out[0] * k, out[1] * k, 1. - 0.6 * o]), long: big * o.powf(0.8), wide: big * 0.25 * k, bend: [-14. * DEG * o, 30. * DEG * o], full: 0.8, round: 0.62, cup: 0., n, hand: Hand::ONCE }.piece()
    }
}

/// What the seed does, drawing by drawing.
struct Acts {
    /// Its stem: how long, how far hooked over, how far leaning.
    long: &'static [(f32, f32)],
    hook: &'static [(f32, f32)],
    lean: &'static [(f32, f32)],
    /// Its leaves: how far they are out, from when they come on; how high they are held, as arms; and how they wilt.
    leaf: &'static [(f32, f32)],
    arm: &'static [(f32, f32)],
    wilt: &'static [(f32, f32)],
    /// Its bud; how far a petal is open, from when it lets go on; how far the blossom has turned to us.
    bud: &'static [(f32, f32)],
    open: &'static [(f32, f32)],
    face: &'static [(f32, f32)],
    /// The seed that falls out of it, and how it hops into the ground; how flat it is pressed there.
    falls: &'static [(f32, f32)],
    hops: &'static [(f32, f32)],
    flat: [f32; 6],
}
const F3: Acts = Acts {
    long: &[(5., 0.), (6., 7.), (7., 19.), (8., 23.), (9., 21.), (21., 21.), (22., 17.), (24., 12.5), (25., 13.), (26., 40.), (27., 84.), (28., 118.), (29., 131.), (30., 128.), (32., 119.), (34., 121.), (37., 121.), (38., 118.), (40., 129.),
        (42., 130.), (44., 121.), (47., 119.), (48., 116.), (49., 127.), (50., 133.), (52., 128.), (54., 130.), (78., 130.), (80., 134.), (81., 134.), (84., 126.), (88., 106.), (91., 62.), (93., 24.), (95., 4.), (96., 0.)],
    hook: &[(5., 2.7), (8., 2.3), (21., 2.2), (24., 2.7), (26., 2.4), (28., 1.2), (29., 0.2), (30., -0.35), (32., 0.3), (34., 0.12), (39., -0.12), (42., -0.14), (44., 0.3), (47., 0.42), (48., 0.5), (49., 0.05), (51., -0.12), (54., 0.),
        (56., 0.02), (78., 0.), (80., -0.1), (82., 0.05), (85., 0.8), (88., 1.5), (92., 2.1)],
    lean: &[(8., 0.), (9., -0.1), (10., -0.62), (11., -0.7), (14., -0.7), (15., -0.55), (16., 0.5), (17., 0.68), (20., 0.68), (21., 0.3), (23., 0.), (26., 0.), (28., 0.1), (30., -0.09), (32., 0.05), (34., 0.), (48., 0.), (50., 0.05),
        (52., -0.03), (56., 0.), (60., 0.17), (62., 0.19), (66., -0.13), (68., -0.16), (72., 0.1), (74., 0.11), (78., 0.), (84., 0.05), (90., 0.2)],
    leaf: &[(0., 0.), (1., 0.35), (2., 0.95), (3., 1.22), (4., 1.12), (5., 0.93), (6., 0.97), (7., 1.02), (9., 1.)],
    arm: &[(34., 0.), (37., -0.15), (40., 0.85), (42., 0.95), (44., 0.1), (46., -0.12), (48., -0.25), (50., 0.5), (52., 0.1), (56., 0.), (61., -0.25), (67., 0.25), (73., -0.15), (78., 0.), (80., 0.3), (84., -0.35), (92., -0.6)],
    wilt: &[(84., 1.), (87., 0.92), (91., 0.4), (93., 0.)],
    bud: &[(8., 0.13), (21., 0.13), (25., 0.12), (28., 0.2), (32., 0.26), (35., 0.36), (36., 0.5), (37., 0.47), (39., 0.56), (41., 0.7), (42., 0.66), (44., 0.8), (45., 0.86), (46., 0.87), (47., 0.8), (48., 0.74), (49., 0.95), (50., 1.12),
        (51., 1.08), (53., 0.98), (55., 1.), (78., 1.), (80., 1.05), (82., 1.03), (86., 0.9)],
    open: &[(0., 0.), (1., 0.3), (2., 0.86), (3., 1.2), (4., 1.14), (5., 0.95), (6., 0.96), (7., 1.03), (9., 1.)],
    face: &[(47., 0.), (49., 0.3), (51., 0.78), (53., 1.04), (55., 0.97), (58., 1.), (80., 1.02), (84., 0.92), (88., 0.7)],
    falls: &[(89., 104.), (91., 88.), (93., 66.), (95., 41.), (97., 17.), (98., 7.), (99., 3.4), (100., 3.4)],
    hops: &[(0., 3.), (1., 9.), (2., 12.), (3., 7.), (4., 2.6), (5., -1.), (6., -5.)],
    flat: [1.35, 0.92, 0.96, 1., 1.2, 1.1],
};
/// The drawings in which it stands in bloom and sways: at both ends of them it is the same.
pub const SWAYS: (f32, f32) = (56., 78.);
/// When each petal lets go, after the first.
const AFTER: [f32; 6] = [0., 2.2, 0.7, 3., 1.5, 3.6];
/// A seed; it peeps out, looks round, jumps up, stretches, holds its breath and bursts open; it sways, sighs, lets its petals go, and its heart is the next seed.
fn seed(m: Moment, few: bool, all: &mut Vec<Piece>) {
    let (f, sheet) = m.drawing();
    let hand = Hand { lives: if few { 0.35 } else { 0.62 }, sheet };
    let (n, f) = (f, f as f32);
    // (where it only stands it has something of how it sways in bloom)
    let sway = |k: &[(f32, f32)]| if m.much > 0. { m.much * keys(k, SWAYS.0 + (m.sways + 1e-3).floor()) } else { 0. };
    let ground = |i: i32| {
        let dent = if !(2..99).contains(&n) { 1.8 } else if n == 4 || n == 5 { -2.4 } else { 0. };
        let (x, y, i) = ((i as f32 - 4.) * 10.5, -dent * (1. - (i as f32 - 4.).abs() / 1.6).max(0.), i as f32);
        [x + 0.55 * stray(i * 0.5, 3 + sheet * 71) + 0.5 * stray(i * 0.4, 10), y + 0.55 * stray(i * 0.5, 36 + sheet * 71)]
    };
    all.push(Piece::open((0..9).map(ground)));
    let (long, hook, lean) = (keys(F3.long, f), keys(F3.hook, f), keys(F3.lean, f) + sway(F3.lean));
    let stem = Stem::new(long, hook, lean, hand);
    let [x, y, a] = stem.on(1.);
    if long > 1.5 {
        all.push(stem.line());
    }
    let leaves: [(f32, f32, f32, f32, i32); 2] = if few { [(34., 1., 46., 28., 61), (62., -1., 40., 30., 62)] } else { [(27., 1., 46., 28., 61), (52., -1., 38., 30., 62)] };
    for (at, way, big, from, n) in leaves {
        // (the second does everything a drawing later)
        let own = f - if way < 0. { 1. } else { 0. };
        let (o, arm) = (keys(F3.leaf, f - from) * keys(F3.wilt, own), keys(F3.arm, own) + sway(F3.arm) + lean * way * 1.2);
        if o < 0.03 || long < at * 0.5 {
            continue;
        }
        let [x, y, t] = stem.on((at / long.max(1.)).min(0.93));
        let a = t + way * (50. - 34. * arm) * DEG;
        let (up, out) = ([a.cos(), a.sin(), 0.], [(a - way * 90. * DEG).cos(), (a - way * 90. * DEG).sin(), 0.]);
        let leaf = Blade { base: [x, y, 0.], up, out, side: unit([out[0], out[1], 0.4]), long: big * o, wide: big * if few { 0.22 } else { 0.165 } * o.min(1.1), bend: [(-22. - 14. * arm) * DEG, (46. + 20. * arm) * DEG], full: 0.86, round: 0.74, cup: 0., n, hand };
        all.push(Piece { ribs: 0.6 * o.min(1.), ..leaf.piece() });
    }
    if (long > 9. || n > 82) && n < 99 {
        let open = [47.6, 51.4].map(|from| AFTER.map(|d| if n < 47 { 0. } else { keys(F3.open, f - from - d * 0.8) }));
        let breath = if n > 56 && n < 80 { 1. + 0.02 * ((f + m.sways.floor()) * TAU / 11.).sin() } else { 1. };
        let whole = Blossom { shape: &CUP, hand, base: [x, y], size: keys(F3.bud, f) * breath, open, face: keys(F3.face, f), lean: PI / 2. - a, few, heart: 1., sepals: 1., petals: true };
        if n < 83 {
            whole.put(all, None);
        } else {
            // (the petals let go where they are, one after the other, and sail to the ground each its own way; what they stood on goes back with the stem)
            let off = |n: i32, out: P3, m: P2| {
                let go = 83. + ((n * 7) % 11) as f32 * 0.62;
                let k = ((f - go) / 6.5).clamp(0., 1.);
                let (e, side) = (1. - (1. - k) * (1. - k), if n % 2 == 1 { 1. } else { -1. });
                let (to, w) = ((((n * 4) % 11) as f32 - 5.) * 9.5 - m[0], (k * 7. + n as f32).sin() * 13. * k * (1. - k) * 2.2);
                let lie = ((f - go - 7.5) / 3.).clamp(0., 1.);
                Off { at: [out[0] * 9. * e * (1. - k) + to * k.powf(1.4) + w, (4.5 * (1. - lie) - m[1]) * k.powf(1.7)], turn: side * (0.9 * e + 0.5 * (k * 7.).sin()), size: ((1. - 0.62 * k.powf(1.6)) * (1. - lie)).max(0.) }
            };
            let [hx, hy, ha] = Stem::new(keys(F3.long, 83.), keys(F3.hook, 83.), keys(F3.lean, 83.), hand).on(1.);
            if long > 9. {
                Blossom { petals: false, heart: if n < 90 { 1. } else { 0. }, ..whole }.put(all, None);
            }
            Blossom { base: [hx, hy], size: 1., face: 0.95, lean: PI / 2. - ha, heart: 0., sepals: 0., ..whole }.put(all, Some(&off));
        }
    }
    // (its heart is the seed: it drops, and hops twice where it falls)
    if n >= 90 {
        let q = Stem::new(keys(F3.long, 89.), keys(F3.hook, 89.), keys(F3.lean, 89.), hand).on(1.)[0];
        all.push(Piece::dot([q * (100. - f) / 10., keys(F3.falls, f)], 3.6, if n > 98 { 1.2 } else { 0.93 }));
    }
    if n < 6 {
        all.push(Piece::dot([0., keys(F3.hops, f)], if n < 5 { 3.6 } else { 2.4 }, F3.flat[n as usize]));
    }
}
/// Only the blossom: it opens with the day and closes with the night.
fn day(Moment { t, lives, .. }: Moment, few: bool, all: &mut Vec<Piece>) {
    let open = [false, true].map(|late| [0., 0.3, 0.1, 0.44, 0.2, 0.36].map(|d: f32| {
        let d = d + if late { 0.7 } else { 0. };
        grows(t, 0.3 + d, 3.9 + d) * (1. - turns(t, 6. + if late { 0. } else { 0.5 } + d * 0.5, 8.4 + d * 0.3))
    }));
    let face = turns(t, 0.1, 3.4) * (1. - turns(t, 6.1, 8.8));
    let stem = Stem::new(62., 0.16 * (1. - face), 0.03 * ((t + lives) * TAU / 9.).sin(), Hand::ONCE);
    let [x, y, a] = stem.on(1.);
    all.push(stem.line());
    all.push(Piece { ribs: 0.5, ..stem.leaf(62., 20., 1., 33., 0.9 + 0.1 * face, 61) });
    // (it breathes only where the film stands)
    let breath = 1. + 0.012 * (lives * TAU / 3.).sin();
    Blossom { shape: &PLATE, hand: Hand::ONCE, base: [x, y], size: 1.12 * breath, open, face, lean: PI / 2. - a, few, heart: 1., sepals: 1., petals: true }.put(all, None);
}

/// How wide its line is in a box `side` points high, all the way.
fn pen(side: f32) -> f32 {
    let at = |(a, from): (f32, f32), (b, to): (f32, f32)| mix(from, to, within(side, a, b));
    if side < 72. { at((32., 1.35), (72., 1.7)) } else { at((72., 1.7), (372., 3.)) }
}
/// Smaller than this it is drawn in its simple form: without the inner petals and the ribs.
const FEW: f32 = 90.;
/// So far under the middle of its box its ground is (points): in bloom it has as much room over it as under it.
pub fn foot(film: Film, side: f32) -> f32 {
    side * match film { Film::Seed => 0.48, Film::Day => 0.40 }
}
/// And so far where it begins: the seed, or the bud.
pub fn begins(film: Film, side: f32) -> f32 {
    foot(film, side) - match film { Film::Seed => 3., Film::Day => 76. } * side / film.high()
}

thread_local! {
    static ROOM: RefCell<Room> = const { RefCell::new(Room { cover: Sheet::NONE, line: Sheet::NONE, cuts: Vec::new(), pieces: Vec::new(), flat: Vec::new() }) };
}
/// What one picture of it is made in, kept for the next one.
struct Room {
    /// How much ink each pixel gets, and how much of that is of the line that is being drawn.
    cover: Sheet,
    line: Sheet,
    cuts: Vec<u32>,
    pieces: Vec<Piece>,
    flat: Vec<P2>,
}
const EIGHT: usize = 8;
/// A byte for each pixel, its rows a multiple of eight long; and of each row, which of its (at most 64) blocks there may be anything in: a petal is a line round much that is empty, and nobody goes over that.
struct Sheet {
    px: Vec<u8>,
    w: usize,
    block: usize,
    rows: Vec<u64>,
}
impl Sheet {
    const NONE: Sheet = Sheet { px: Vec::new(), w: 0, block: 8, rows: Vec::new() };
    /// So large, and empty. (Only what was drawn on is wiped.)
    fn clear(&mut self, w: usize, h: usize) {
        let w = w.next_multiple_of(EIGHT);
        if self.w != w || self.px.len() < w * h {
            self.px.clear();
            self.px.resize(w * h, 0);
        } else {
            for y in 0..self.rows.len() {
                let mut some = self.rows[y];
                while some != 0 {
                    let at = y * w + some.trailing_zeros() as usize * self.block;
                    some &= some - 1;
                    self.px[at..(at + self.block).min((y + 1) * w)].fill(0);
                }
            }
        }
        (self.w, self.block) = (w, w.div_ceil(64).next_multiple_of(EIGHT));
        self.rows.clear();
        self.rows.resize(h, 0);
    }
    /// Those from x0 on that begin before x1.
    fn blocks(&self, x0: usize, x1: usize) -> u64 {
        let (a, b) = (x0 / self.block, (x1 - 1) / self.block);
        (u64::MAX >> (63 - (b - a))) << a
    }
}
/// It at this moment of the film, in the box of `side` points round (cx, cy), in `ink`, so much of it `there`.
#[allow(clippy::too_many_arguments)]
pub fn draw(cv: &mut Canvas, film: Film, at: Moment, (cx, cy): (f32, f32), side: f32, ink: Color, there: f32) {
    if there < 0.004 {
        return;
    }
    let (few, k, wide) = (side < FEW, side / film.high() * SCALE, pen(side) * SCALE);
    // (nothing of it is ever further beside its middle, or higher: `it_stays_in_its_box`)
    let (reach, up) = (side * 0.46 + 2., side * 0.5 + 2.);
    let px = |v: f32| (v * SCALE).floor() as i32;
    let b = Rect::new(px(cx - reach), px(cy - up), px(cx + reach) + 1, px(cy + up) + 1).intersect(cv.clip()).intersect(cv.bounds());
    if b.is_empty() {
        return;
    }
    let (w, h) = (b.width() as usize, b.height() as usize);
    let (ox, oy) = (cx * SCALE - b.x0 as f32, (cy + foot(film, side)) * SCALE - b.y0 as f32);
    let on = |p: &P2| [ox + p[0] * k, oy - p[1] * k];
    ROOM.with_borrow_mut(|Room { cover, line, cuts, pieces, flat }| {
        cover.clear(w, h);
        line.clear(w, h);
        pieces.clear();
        match film {
            Film::Seed => seed(at, few, pieces),
            Film::Day => day(at, few, pieces),
        }
        for p in pieces.iter() {
            if let Some((r, pressed)) = p.dot {
                if r > 0.15 {
                    let ([x, y], r) = (on(&p.line[0]), r * k);
                    flat.clear();
                    flat.extend((0..=24).map(|i| { let (s, c) = (i as f32 / 24. * TAU).sin_cos(); [x + r * pressed * c, y + r / pressed * s] }));
                    hides(cover, flat, cuts);
                    inks(cover, line, flat, wide / 2.);
                }
                continue;
            }
            soft(p.line().iter().map(on), flat);
            if !p.open {
                hides(cover, flat, cuts);
            }
            inks(cover, line, flat, wide / 2.);
            if p.ribs > 0.03 && !few {
                let e = (p.ribs * N as f32).max(2.);
                if e > 2. {
                    soft(p.rib[1..=e as usize].iter().map(on), flat);
                    inks(cover, line, flat, wide / 2.);
                }
            }
        }
        let there = (there.clamp(0., 1.) * 256.) as u32;
        for (y, &has) in cover.rows.iter().enumerate() {
            let mut some = has;
            while some != 0 {
                // (blocks beside each other are laid at once)
                let first = some.trailing_zeros();
                let n = (!(some >> first)).trailing_zeros();
                some &= if first + n >= 64 { 0 } else { u64::MAX << (first + n) };
                let (from, to) = (first as usize * cover.block, ((first + n) as usize * cover.block).min(w));
                let row = &mut cover.px[y * cover.w + from..y * cover.w + to.max(from)];
                if there < 256 {
                    row.iter_mut().for_each(|c| *c = (u32::from(*c) * there >> 8) as u8);
                }
                cv.blend_row(b.x0 + from as i32, b.y0 + y as i32, row, ink);
            }
        }
    });
}
/// A soft line through places: from the middle between two of them to the middle of the next two, in a bend about the one between. As short straight pieces, none of them further from it than one could see.
fn soft(all: impl Iterator<Item = P2>, out: &mut Vec<P2>) {
    out.clear();
    let mut put = |p: P2, last: bool| {
        // (what is shorter than about half a pixel is left out)
        if last || out.last().is_none_or(|q: &P2| (p[0] - q[0]).abs().max((p[1] - q[1]).abs()) > 0.6) {
            out.push(p);
        }
    };
    let mut all = all.peekable();
    let Some(mut from) = all.next() else { return };
    put(from, true);
    while let Some(by) = all.next() {
        let Some(next) = all.peek() else {
            put(by, true);
            break;
        };
        let to = [(by[0] + next[0]) / 2., (by[1] + next[1]) / 2.];
        let bends = (from[0] - 2. * by[0] + to[0]).hypot(from[1] - 2. * by[1] + to[1]) / 4.;
        let n = (bends / 0.1).sqrt().ceil().clamp(1., 12.);
        for i in 1..=n as usize {
            let (t, u) = (i as f32 / n, 1. - i as f32 / n);
            put([u * u * from[0] + 2. * u * t * by[0] + t * t * to[0], u * u * from[1] + 2. * u * t * by[1] + t * t * to[1]], false);
        }
        from = to;
    }
}
/// What the line goes round hides what was there. (Its edge lies under the line itself, so whole pixels do. One that crosses itself goes round both parts.)
fn hides(cover: &mut Sheet, p: &[P2], cuts: &mut Vec<u32>) {
    let (w, h) = (cover.w, cover.rows.len() as i32);
    cuts.clear();
    // (each place where it crosses the middle of a row, in one number, so that they are put in their order fast: the row, how far along that in 64ths of a pixel, and whether it goes down or up there)
    const FINE: f32 = 64.;
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        let (up, a, b) = if a[1] <= b[1] { (0, a, b) } else { (1, b, a) };
        let (from, to) = ((a[1] - 0.5).ceil().max(0.) as i32, ((b[1] - 0.5).ceil() as i32).min(h));
        if from < to {
            let on = (b[0] - a[0]) / (b[1] - a[1]);
            cuts.extend((from..to).map(|y| (y as u32) << 20 | ((a[0] + (y as f32 + 0.5 - a[1]) * on).max(0.) * FINE).min(524_287.) as u32 * 2 | up));
        }
    }
    cuts.sort_unstable();
    let mut round = 0;
    for two in cuts.windows(2) {
        round += if two[0] & 1 == 0 { 1 } else { -1 };
        if two[0] >> 20 != two[1] >> 20 {
            round = 0;
        } else if round != 0 {
            let y = (two[0] >> 20) as usize;
            let along = |cut: u32| (((cut >> 1 & 0x7_ffff) as f32 / FINE - 0.5).ceil().max(0.) as usize).min(w);
            let (from, to) = (along(two[0]), along(two[1]));
            if from < to && cover.rows[y] & cover.blocks(from, to) != 0 {
                cover.px[y * w + from..y * w + to].fill(0);
            }
        }
    }
}
/// The line itself, over what is there. Of what covers a pixel twice the stronger counts, so no joint is seen.
fn inks(cover: &mut Sheet, line: &mut Sheet, p: &[P2], r: f32) {
    let (w, h) = (line.w, line.rows.len());
    let (mut top, mut foot) = (h, 0);
    let reach = r + 0.5;
    for s in p.windows(2) {
        let ([ax, ay], [bx, by]) = (s[0], s[1]);
        let (dx, dy) = (bx - ax, by - ay);
        let over = 1. / (dx * dx + dy * dy).max(1e-6);
        let (y0, y1) = ((ay.min(by) - reach).max(0.) as usize, ((ay.max(by) + reach).ceil().max(0.) as usize).min(h));
        let (x0, x1) = ((ax.min(bx) - reach).max(0.) as usize, ((ax.max(bx) + reach).ceil().max(0.) as usize).min(w));
        if x0 >= x1 || y0 >= y1 {
            continue;
        }
        (top, foot) = (top.min(y0), foot.max(y1));
        // (eight pixels at once, always: a row of it is so short that nothing would be gained from taking them as they come)
        let on = line.blocks(x0, x1);
        let (from, to) = (x0 / EIGHT, x1.div_ceil(EIGHT));
        let first: [f32; EIGHT] = std::array::from_fn(|i| (from * EIGHT + i) as f32 + 0.5 - ax);
        for y in y0..y1 {
            let py = y as f32 + 0.5 - ay;
            let along = py * dy;
            let mut px = first;
            for eight in line.px[y * w + from * EIGHT..y * w + to * EIGHT].chunks_exact_mut(EIGHT) {
                let mut has = [0i32; EIGHT];
                for i in 0..EIGHT {
                    let u = ((px[i] * dx + along) * over).max(0.).min(1.);
                    let (fx, fy) = (px[i] - u * dx, py - u * dy);
                    has[i] = ((reach - (fx * fx + fy * fy).sqrt()).max(0.).min(1.) * 255.) as i32;
                }
                for i in 0..EIGHT {
                    eight[i] = eight[i].max(has[i] as u8);
                    px[i] += EIGHT as f32;
                }
            }
            line.rows[y] |= on;
        }
    }
    for y in top..foot {
        let mut some = std::mem::take(&mut line.rows[y]);
        cover.rows[y] |= some;
        while some != 0 {
            let at = y * w + some.trailing_zeros() as usize * line.block;
            some &= some - 1;
            let end = (at + line.block).min((y + 1) * w);
            for (c, l) in cover.px[at..end].iter_mut().zip(&mut line.px[at..end]) {
                let l = u32::from(std::mem::take(l));
                *c = (l + ((255 - l) * u32::from(*c) * 257 + 32_768 >> 16)) as u8;
            }
        }
    }
}
/// A piece of a line in a sheet of anybody's (marks.rs), round at both ends. Of what covers a pixel twice the stronger counts, so no joint is seen.
pub(super) fn stroke(cover: &mut [u8], w: usize, a: (f32, f32), b: (f32, f32), r: f32) {
    let (h, reach) = ((cover.len() / w) as i32, r + 0.5);
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let over = 1. / (dx * dx + dy * dy).max(1e-6);
    let (y0, y1) = ((a.1.min(b.1) - reach).floor().max(0.) as i32, ((a.1.max(b.1) + reach).ceil() as i32).min(h));
    let (x0, x1) = ((a.0.min(b.0) - reach).floor().max(0.) as i32, ((a.0.max(b.0) + reach).ceil() as i32).min(w as i32));
    for y in y0..y1 {
        for x in x0..x1 {
            let (px, py) = (x as f32 + 0.5 - a.0, y as f32 + 0.5 - a.1);
            let u = ((px * dx + py * dy) * over).clamp(0., 1.);
            let far = (px - u * dx).hypot(py - u * dy);
            if far < reach {
                let c = &mut cover[y as usize * w + x as usize];
                *c = (*c).max(((reach - far).min(1.) * 255.) as u8);
            }
        }
    }
}

#[cfg(test)]
mod tests;
