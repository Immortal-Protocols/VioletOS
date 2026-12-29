//! **Her own light on the black she sits in** (972 of the canvas; the owner, 28 December: "the ring is good, but the black circle it sits on ... just adding some drop shadow is not the way. I don't really want it to wobble either, but the button
//! feels a bit 2D flat"; and that evening: "the agent button with its glow is good, still give me some more variants of that"). In the OS Store as "Her own light" and five more (`fp.button`, 1019 to 1029); as the phone comes the black is black.
//!
//! Nothing shines on it but she: her ring of dust, and the soft light that goes round in it (ring.rs, at rest). What is another one from look to look is only where that light goes: round her, out at the edge, to the side across from her. It is one
//! function (`Light::parts`), and a row of numbers for each (`LOOKS`). None of it is outside of the black. Her ring is untouched.
//!
//! **And what the button is** (`Is`; 1058 to 1062; the owner, that night: "for the ring button at the bottom, find some new variants too"): a black round; a drop that is one with the glass's lower edge; only her dust, on the page itself; a tile as
//! Home's are; or a hole in the page. Each is that at rest and turns into her own body as she opens (thumb.rs `liquid`), before there is anything else in it.
//!
//! **It costs no picture more.** It is laid into the picture of her ring, as often as that is made; what it is at each pixel is worked out once, and only how much of her light is there is new in every picture. Pressed it gets brighter, and as she
//! opens it goes out: what stands in her body then stands on plain black, as ever.
use crate::Rect;
use violet::{faceplate::{branch::Liquid, spring::smoothstep, SCALE}, Canvas, Color};

/// Half of the square it is in (device pixels): the drop is 48 points across, and a little more.
pub const HALF: i32 = 50;
/// And while the black grows, so that the rim is whole for as long as it is seen.
const GROWN: i32 = 76;
/// How far out her line is (points).
const LINE: f32 = 13.5;

/// Where her light goes. How light the black gets there (1 is white): everywhere, and so much more where all of her soft light is. All in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    /// Round her line: how far it reaches inwards and outwards; how light.
    pool: [f32; 4],
    /// A rim: so far inside the edge of the black, and half as wide; how light.
    rim: [f32; 4],
    /// All that is outside her line, the same everywhere; how light.
    brim: [f32; 2],
    /// It falls on the side across from her soft light: how far in from the edge; how light, and how light the rim is there.
    across: [f32; 3],
    /// It runs along the rim with a tail behind it: how light, and how soon that gets less.
    turn: [f32; 2],
    /// Pressed there is so much more of what is on the black, and of the rim.
    pressed: [f32; 2],
    /// By day the black is grey, she is black, and her light on it is white.
    day: bool,
}
const NONE: Light = Light { pool: [1.0, 1.0, 0.0, 0.0], rim: [0.0, 1.0, 0.0, 0.0], brim: [0.0; 2], across: [1.0, 0.0, 0.0], turn: [0.0; 2], pressed: [0.7, 0.4], day: false };
/// Each as it is called in `fp.button` (faceplate/look.rs), the first one first; `plain` is none of them.
pub const LOOKS: [(&str, Look); 9] = [
    ("lit", Look { is: Is::Round, light: HERS }),
    ("brim", Look { is: Is::Round, light: Light { brim: [0.085, 0.15], rim: [0.9, 0.45, 0.03, 0.16], pressed: [0.8, 0.6], ..NONE } }),
    ("turn", Look { is: Is::Round, light: Light { turn: [0.80, 2.2], pool: [5.0, 5.0, 0.02, 0.05], pressed: [0.6, 0.15], ..NONE } }),
    ("across", Look { is: Is::Round, light: Light { across: [9.0, 0.34, 0.62], pool: [4.0, 4.0, 0.02, 0.06], pressed: [0.6, 0.3], ..NONE } }),
    ("day", Look { is: Is::Round, light: Light { pool: [8.0, 5.2, 0.10, 0.30], rim: [1.0, 0.5, 0.10, 0.55], day: true, pressed: [0.4, 0.3], ..NONE } }),
    ("drop", Look { is: Is::Drop, light: HERS }),
    ("bare", Look { is: Is::Bare, light: NONE }),
    ("tile", Look { is: Is::Tile, light: NONE }),
    ("hole", Look { is: Is::Hole, light: NONE }),
];
const HERS: Light = Light { pool: [7.0, 4.6, 0.055, 0.125], rim: [1.15, 0.5, 0.05, 0.42], ..NONE };

/// What the button is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Is {
    /// A black round.
    Round,
    /// A drop that stands on the glass's lower edge, one liquid with it; it lets go of that as she opens.
    Drop,
    /// Only her: her dust, in the page's own ink. Touched, the black fills her ring and opens.
    Bare,
    /// One of Home's tiles, in their tone and with their corner, and a gap round it as there is between them.
    Tile,
    /// The page is cut open: one sees how thick it is, and her deep down in there. Touched she comes up.
    Hole,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub is: Is,
    light: Light,
}
/// What the page is made of: its ground, its tiles, what is written on it; and whether it is dark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Page {
    pub ground: Color,
    pub tile: Color,
    pub ink: Color,
    pub night: bool,
}
/// How thick the page is where it is cut open (points), and how light it is there, by day and in the dark.
const THICK: f32 = 3.0;
const CUT: (f32, f32) = (0.62, 0.30);

/// The look of that name; None: plain black. (One that is no more is the phone's own.)
pub fn of(name: &str) -> Option<&'static Look> {
    LOOKS.iter().find(|l| l.0 == name).map(|l| &l.1)
}

/// The grey of the one by day, and in the dark; and her dust on the first. On that grey there is little room to white: so much more of the light is there.
const GREY: (f32, f32) = (0xE2 as f32 / 255.0, 0x16 as f32 / 255.0);
const INK: f32 = 0x0F as f32 / 255.0;
const BY_DAY: f32 = 2.2;

/// How much light there is at one place: always; and with her soft light there, with that twice over (what is seen only close to it), with that across from there, that twice over, and with the light that turns.
type Parts = [f32; 6];
/// One pixel of it at rest: that, the way out to it from her middle, how far round it is (of one), and a hair of its own in how light it is, or a dark so soft would show steps.
#[derive(Clone, Copy)]
struct Dot {
    parts: Parts,
    way: (f32, f32),
    round: f32,
    own: f32,
}
pub struct Lit {
    look: &'static Look,
    night: bool,
    half: i32,
    dots: Vec<Dot>,
    /// For while it moves: `from_her` and `from_the_edge` at every step of the way (that from a point outside of it on), and how far each pixel is inside the edge now.
    out: Vec<Parts>,
    inside: Vec<Parts>,
    field: Field,
}
/// So many steps a point has in those two, and how deep in there is anything that comes from the edge.
const STEPS: f32 = 32.0;
const DEEP: f32 = 34.0;
const NOTHING: Parts = [0.0; 6];
fn there(run: &[Parts], at: f32) -> Parts {
    let at = at.max(0.0) * STEPS;
    let (i, k) = (at as usize, at.fract());
    match run.get(i..i + 2) {
        Some([a, b]) => std::array::from_fn(|n| a[n] + (b[n] - a[n]) * k),
        _ => NOTHING,
    }
}

/// How far the pixels of a part of the glass are inside a black. Its shape is asked at every fourth of them each way and a curve laid through that, as branch.rs has it for the outline (`cells`): asked at each, one picture of the closing took the
/// phone 14 ms, and two of them came too late every time.
#[derive(Default)]
struct Field {
    w: usize,
    h: usize,
    all: Vec<f32>,
    asked: Vec<f32>,
}
const FINE: usize = 4;
const THROUGH: [[f32; 4]; FINE] = {
    let mut out = [[0.0; 4]; FINE];
    let mut i = 0;
    while i < FINE {
        let t = (i as f32 + 0.5) / FINE as f32;
        out[i] = [((2.0 - t) * t - 1.0) * t / 2.0, ((3.0 * t - 5.0) * t * t + 2.0) / 2.0, ((4.0 - 3.0 * t) * t + 1.0) * t / 2.0, (t - 1.0) * t * t / 2.0];
        i += 1;
    }
    out
};
#[cfg(test)]
thread_local! { pub static ASKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }
impl Field {
    /// `on`: device pixels of the glass.
    fn of(&mut self, black: &Liquid, on: Rect) {
        (self.w, self.h) = (on.width().max(0) as usize, on.height().max(0) as usize);
        let (wide, high) = (self.w.div_ceil(FINE) + 3, self.h.div_ceil(FINE) + 3);
        self.asked.clear();
        for j in 0..high {
            let y = (on.y0 + (j as i32 - 1) * FINE as i32) as f32 / SCALE;
            self.asked.extend((0..wide).map(|i| -black.at((on.x0 + (i as i32 - 1) * FINE as i32) as f32 / SCALE, y)));
        }
        #[cfg(test)]
        ASKS.with(|n| n.set(n.get() + self.asked.len()));
        self.all.clear();
        self.all.reserve(self.h * self.w + FINE);
        let mut row = vec![0.0; wide];
        for y in 0..self.h {
            let (from, k) = (y / FINE * wide, THROUGH[y % FINE]);
            let four: [&[f32]; 4] = std::array::from_fn(|n| &self.asked[from + n * wide..from + (n + 1) * wide]);
            for (i, to) in row.iter_mut().enumerate() {
                *to = four[0][i] * k[0] + four[1][i] * k[1] + four[2][i] * k[2] + four[3][i] * k[3];
            }
            for q in row.windows(4) {
                self.all.extend(THROUGH.map(|k| q[0] * k[0] + q[1] * k[1] + q[2] * k[2] + q[3] * k[3]));
            }
            self.all.truncate((y + 1) * self.w);
        }
    }
    fn at(&self, x: usize, y: usize) -> f32 {
        self.all[y * self.w + x]
    }
    /// Between two rows.
    fn between(&self, x: usize, y: f32) -> f32 {
        let (i, k) = (y as usize, y.fract());
        let a = self.at(x, i);
        a + (self.at(x, (i + 1).min(self.h - 1)) - a) * k
    }
}
/// How it is while it is on its way: how far she is pressed, how much of the light on the black and of the rim is there, and the shape of the black by now.
pub struct Moves<'a> {
    pub pressed: f32,
    pub pool: f32,
    pub rim: f32,
    /// How much of the page's thickness is seen, where it is cut open.
    pub cut: f32,
    pub black: &'a Liquid,
}

fn bump(v: f32, w: f32) -> f32 {
    (-(v / w).powi(2)).exp()
}
impl Light {
    /// What of it is `r` out from her middle and `edge` inside the edge of the black: what comes from her line, and what comes from the edge.
    /// (`much`: of the second.)
    fn parts(&self, r: f32, edge: f32, much: f32) -> Parts {
        let (a, b) = (self.from_her(r), self.from_the_edge(edge));
        std::array::from_fn(|n| a[n] + b[n] * much)
    }
    fn from_her(&self, r: f32) -> Parts {
        let mut p = [0.0; 6];
        let [inwards, outwards, all, hers] = self.pool;
        if hers > 0.0 {
            let there = bump(r - LINE, if r < LINE { inwards } else { outwards });
            p[0] += there * all;
            p[1] += there * hers;
        }
        if self.brim[1] > 0.0 {
            let there = smoothstep(LINE - 0.8, LINE + 1.1, r);
            p[0] += there * self.brim[0];
            p[1] += there * self.brim[1];
        }
        p
    }
    fn from_the_edge(&self, edge: f32) -> Parts {
        let mut p = [0.0; 6];
        let near = |inside: f32, wide: f32| if (edge - inside).abs() < 4.0 { bump(edge - inside, wide) } else { 0.0 };
        if self.rim[3] > 0.0 {
            let there = near(self.rim[0], self.rim[1]);
            p[0] += there * self.rim[2];
            p[2] += there * self.rim[3];
        }
        if self.across[1] > 0.0 {
            p[3] += (-(edge.max(0.0) / self.across[0]).powf(1.3)).exp() * self.across[1];
            let there = near(1.0, 0.5);
            p[0] += there * 0.03;
            p[4] += there * self.across[2];
        }
        if self.turn[0] > 0.0 {
            p[5] += near(1.15, 0.62) * self.turn[0];
            p[5] += bump(edge - 1.5, 2.6) * 0.13;
        }
        p
    }
    /// How light the grey of the black is, and what she is drawn in there. `opens`: how far it is black by now.
    pub fn ground(&self, night: bool, opens: f32) -> (f32, f32) {
        if !self.day {
            return (0.0, 1.0);
        }
        let opens = opens.clamp(0.0, 1.0);
        let (grey, ink) = if night { (GREY.1, 1.0) } else { (GREY.0, INK) };
        (grey * (1.0 - opens), ink + (1.0 - ink) * opens)
    }
}
/// A grey, so light.
pub fn grey(v: f32) -> Color {
    0xff00_0000 | (v.clamp(0.0, 1.0) * 255.0 + 0.5) as Color * 0x0001_0101
}
/// The same for each look: a drop is wider at its foot.
pub fn half(is: Is) -> i32 {
    if is == Is::Drop { 72 } else { HALF }
}
/// And as it opens or closes. A drop's own is as wide already: were it a little more, a piece of the light at its foot would go out in the moment it comes to rest.
fn grown(is: Is) -> i32 {
    if is == Is::Drop { half(is) } else { GROWN }
}
impl Look {
    /// There is something to lay on the black.
    pub fn is_lit(&self) -> bool {
        self.light != NONE || self.is == Is::Hole
    }
    pub fn ground(&self, night: bool, opens: f32) -> (f32, f32) {
        self.light.ground(night, opens)
    }
    /// How much of the light on the edge is there, so far beside her middle: a drop's edge runs on along the glass's, and the light on it gets less there and is none where it ends. (It ended in a cut, as if a piece of the line had broken off.)
    fn runs_out(&self, x: f32) -> f32 {
        if self.is == Is::Drop { 1.0 - smoothstep(26.0, 35.0, x.abs()) } else { 1.0 }
    }
    /// How light the page's thickness is at a point of the black that lies so far under its middle, of its half; `inside`: so far that is within the black, which begins so much further down there.
    fn cut(&self, night: bool, up: f32, inside: f32) -> f32 {
        if self.is != Is::Hole { return 0.0 }
        (if night { CUT.1 } else { CUT.0 }) * (0.55 + 0.45 * up.clamp(0.0, 1.0)) * (0.5 - inside * SCALE).clamp(0.0, 1.0)
    }
}
impl Lit {
    /// `edge`: how far a point is inside the black at rest, from her middle (points).
    pub fn new(look: &'static Look, night: bool, edge: impl Fn(f32, f32) -> f32) -> Lit {
        let half = half(look.is);
        let dots: Vec<Dot> = (0..4 * half * half).map(|i| {
            let (x, y) = ((i % (2 * half) - half) as f32 + 0.5, (i / (2 * half) - half) as f32 + 0.5);
            let far = x.hypot(y);
            let own = ((i as u32).wrapping_mul(0x9e37_79b9) ^ (i as u32).wrapping_mul(0x85eb_ca6b).rotate_left(13)) >> 16;
            let at = far / SCALE;
            let inside = edge(x / SCALE, y / SCALE);
            let mut parts = if inside > -1.0 { look.light.parts(at, inside, look.runs_out(x / SCALE)) } else { [0.0; 6] };
            parts[0] += look.cut(night, -y / SCALE / 24.0, edge(x / SCALE, y / SCALE - THICK));
            Dot { parts, way: (x / far, y / far), round: round(x, y), own: own as f32 / 65_535.0 - 0.5 }
        }).collect();
        let light = &look.light;
        let far = grown(look.is) as f32 * std::f32::consts::SQRT_2 / SCALE + 1.0;
        let run = |to: f32, of: &dyn Fn(f32) -> Parts| {
            let mut all: Vec<Parts> = (0..(to * STEPS) as usize).map(|i| of(i as f32 / STEPS)).collect();
            // (up to where the last of it is a hundredth of one step of a grey)
            let seen = all.iter().rposition(|p| p.iter().any(|v| *v > 4e-5)).map_or(0, |n| n + 1);
            all.truncate(seen);
            all
        };
        let (out, inside) = (run(far, &|r| light.from_her(r)), run(DEEP, &|edge| light.from_the_edge(edge - 1.0)));
        Lit { look, night, half, dots, out, inside, field: Field::default() }
    }
    pub fn is(&self, look: &Look, night: bool) -> bool {
        self.look == look && self.night == night
    }
    /// Into the picture `cv`, which is `ground` there, her middle at `mid` in it (device pixels); `lamp`: where on her ring her soft light is (rad); `up`: how far down on the glass the picture begins (device pixels). On her way she is given as she `moves`.
    pub fn draw(&mut self, cv: &mut Canvas, mid: (f32, f32), lamp: f32, up: f32, ground: f32, moves: Option<Moves>) {
        let (s, c) = lamp.sin_cos();
        let head = lamp / std::f32::consts::TAU;
        let look = self.look;
        let (light_of, rests) = (&look.light, self.half);
        let half = if moves.is_some() { grown(self.look.is) } else { rests };
        let (x0, y0) = (mid.0.round() as i32 - half, mid.1.round() as i32 - half);
        let r = cv.clip().intersect(cv.bounds());
        let turns = light_of.turn[0] > 0.0;
        // (from its grey to white)
        let room = (1.0 - ground) * if ground > 0.5 { BY_DAY } else { 1.0 };
        let on = Rect::new(x0, y0, x0 + 2 * half, y0 + 2 * half).intersect(r);
        if on.is_empty() {
            return;
        }
        // (where nothing comes from the edge any more nobody asks where that is: what is beside the black is not laid on the glass. The page's thickness is seen from a little further up)
        let edges = moves.as_ref().is_some_and(|m| m.cut > 0.01 || m.rim > 0.002 && !self.inside.is_empty() || light_of.across[1] > 0.0);
        let over = 2 * FINE as i32;
        if let Some(m) = moves.as_ref().filter(|_| edges) {
            self.field.of(m.black, Rect::new(on.x0, on.y0 - over + up as i32, on.x1, on.y1 + up as i32));
        }
        for y in on.y0..on.y1 {
            for x in on.x0..on.x1 {
                let mut d = self.dots[(((y - y0) * 2 * half + x - x0) % (4 * rests * rests)) as usize];
                let mut closes = 0.0;
                if let Some(m) = &moves {
                    let (dx, dy) = (x as f32 + 0.5 - mid.0, y as f32 + 0.5 - mid.1);
                    let far = (dx * dx + dy * dy).sqrt().max(0.01);
                    let (fx, fy) = ((x - on.x0) as usize, (y - on.y0 + over) as usize);
                    let edge = if edges { self.field.at(fx, fy) } else { DEEP };
                    if edge <= -1.0 {
                        continue;
                    }
                    let (pool, rim) = (m.pool * (1.0 + light_of.pressed[0] * m.pressed), m.rim * (1.0 + light_of.pressed[1] * m.pressed) * look.runs_out(dx / SCALE));
                    let (a, b) = (there(&self.out, far / SCALE), if edges { there(&self.inside, edge + 1.0) } else { NOTHING });
                    d.parts = [a[0] * pool + b[0] * rim, a[1] * pool, b[2] * rim, b[3] * pool, b[4] * rim, b[5] * rim];
                    if m.cut > 0.01 {
                        d.parts[0] += look.cut(self.night, -dy / SCALE / 24.0, self.field.between(fx, fy as f32 - THICK * m.cut * SCALE)) * m.cut.min(1.0);
                    }
                    if d.parts == NOTHING {
                        continue;
                    }
                    (d.way, d.round, closes) = ((dx / far, dy / far), if turns { round(dx, dy) } else { 0.0 }, m.pressed);
                }
                // (as strong as in her ring: ring.rs, `lamp`)
                let to = d.way.0 * c + d.way.1 * s;
                let (hers, over) = ((0.5 + 0.5 * to).powi(2), (0.5 - 0.5 * to).powi(2));
                let p = d.parts;
                let mut light = p[0] + p[1] * hers + p[2] * hers * hers + p[3] * over + p[4] * over * over;
                if p[5] > 0.001 {
                    // (how far behind the head it is, of one round; just before it is the head's own soft end. Pressed the tail closes the round)
                    let behind = (head - d.round).rem_euclid(1.0);
                    let tail = if behind > 0.9 { smoothstep(0.9, 1.0, behind) } else { (1.0 - behind).powf(light_of.turn[1]) };
                    light += p[5] * (tail + (1.0 - tail) * closes.clamp(0.0, 1.0));
                }
                if light > 0.001 {
                    let v = ((ground + room * light) * 255.0 + d.own + 0.5).clamp(0.0, 255.0) as Color;
                    cv.px[y as usize * cv.w + x as usize] = 0xff00_0000 | v << 16 | v << 8 | v;
                }
            }
        }
    }
}
/// How far round from the right, clockwise, of one.
fn round(x: f32, y: f32) -> f32 {
    (y.atan2(x) / std::f32::consts::TAU).rem_euclid(1.0)
}
