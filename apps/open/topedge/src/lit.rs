//! **Her own light on the black she sits in** (972 of the canvas; the owner, 28 December: "the ring is good, but the black circle it sits on ... just adding some drop shadow is not the way. I don't really want it to wobble either, but the button
//! feels a bit 2D flat"; and that evening: "the agent button with its glow is good, still give me some more variants of that"). In the OS Store as "Her own light" and five more (`fp.button`, 1019 to 1029); as the phone comes the black is black.
//!
//! Nothing shines on it but she: her ring of dust, and the soft light that goes round in it (ring.rs, at rest). What is another one from look to look is only where that light goes: round her, out at the edge, to the side across from her. It is one
//! function (`Light::parts`), and a row of numbers for each (`LOOKS`). None of it is outside of the black. Her ring is untouched, but for the look in which only its light is seen.
//!
//! **It costs no picture more.** It is laid into the picture of her ring, as often as that is made; what it is at each pixel is worked out once, and only how much of her light is there is new in every picture. Pressed it gets brighter, and as she
//! opens it goes out: what stands in her body then stands on plain black, as ever.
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
    /// How much of her dust one sees.
    pub ring: f32,
    /// Pressed there is so much more of what is on the black, and of the rim.
    pressed: [f32; 2],
    /// By day the black is grey, she is black, and her light on it is white.
    day: bool,
}
const NONE: Light = Light { pool: [1.0, 1.0, 0.0, 0.0], rim: [0.0, 1.0, 0.0, 0.0], brim: [0.0; 2], across: [1.0, 0.0, 0.0], turn: [0.0; 2], ring: 1.0, pressed: [0.7, 0.4], day: false };
/// Each as it is called in `fp.button` (faceplate/look.rs), the first one first; `plain` is none of them.
pub const LOOKS: [(&str, Light); 6] = [
    ("lit", Light { pool: [7.0, 4.6, 0.055, 0.125], rim: [1.15, 0.5, 0.05, 0.42], ..NONE }),
    ("glow", Light { pool: [3.4, 3.4, 0.10, 0.62], ring: 0.22, pressed: [0.4, 0.4], ..NONE }),
    ("brim", Light { brim: [0.085, 0.15], rim: [0.9, 0.45, 0.03, 0.16], pressed: [0.8, 0.6], ..NONE }),
    ("turn", Light { turn: [0.80, 2.2], pool: [5.0, 5.0, 0.02, 0.05], pressed: [0.6, 0.15], ..NONE }),
    ("across", Light { across: [9.0, 0.34, 0.62], pool: [4.0, 4.0, 0.02, 0.06], pressed: [0.6, 0.3], ..NONE }),
    ("day", Light { pool: [8.0, 5.2, 0.10, 0.30], rim: [1.0, 0.5, 0.10, 0.55], day: true, pressed: [0.4, 0.3], ..NONE }),
];
/// The look of that name; None: plain black.
pub fn of(name: &str) -> Option<&'static Light> {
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
    light: &'static Light,
    dots: Vec<Dot>,
}
/// How it is while it is on its way: how far she is pressed, how much of the light on the black and of the rim is there, and the shape of the black by now.
pub struct Moves<'a> {
    pub pressed: f32,
    pub pool: f32,
    pub rim: f32,
    pub black: &'a Liquid,
}

fn bump(v: f32, w: f32) -> f32 {
    (-(v / w).powi(2)).exp()
}
impl Light {
    /// What of it is `r` out from her middle and `edge` inside the edge of the black. `on`, `rim`: how much there is of what is on the black, and of the rim.
    fn parts(&self, r: f32, edge: f32, on: f32, rim: f32) -> Parts {
        let mut p = [0.0; 6];
        let mut adds = |i: usize, much: f32, k: f32| if k != 0.0 { p[i] += much * k };
        let [inwards, outwards, all, hers] = self.pool;
        if hers > 0.0 {
            let there = bump(r - LINE, if r < LINE { inwards } else { outwards }) * on;
            adds(0, there, all);
            adds(1, there, hers);
        }
        if self.brim[1] > 0.0 {
            let there = smoothstep(LINE - 0.8, LINE + 1.1, r) * on;
            adds(0, there, self.brim[0]);
            adds(1, there, self.brim[1]);
        }
        let near = |inside: f32, wide: f32| if (edge - inside).abs() < 4.0 { bump(edge - inside, wide) * rim } else { 0.0 };
        if self.rim[3] > 0.0 {
            let there = near(self.rim[0], self.rim[1]);
            adds(0, there, self.rim[2]);
            adds(2, there, self.rim[3]);
        }
        if self.across[1] > 0.0 {
            adds(3, (-(edge.max(0.0) / self.across[0]).powf(1.3)).exp() * on, self.across[1]);
            let there = near(1.0, 0.5);
            adds(0, there, 0.03);
            adds(4, there, self.across[2]);
        }
        if self.turn[0] > 0.0 {
            adds(5, near(1.15, 0.62), self.turn[0]);
            adds(5, bump(edge - 1.5, 2.6) * rim, 0.13);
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
impl Lit {
    /// `r`: half the drop's width (points).
    pub fn new(light: &'static Light, r: f32) -> Lit {
        let dots = (0..4 * HALF * HALF).map(|i| {
            let (x, y) = ((i % (2 * HALF) - HALF) as f32 + 0.5, (i / (2 * HALF) - HALF) as f32 + 0.5);
            let far = x.hypot(y);
            let own = ((i as u32).wrapping_mul(0x9e37_79b9) ^ (i as u32).wrapping_mul(0x85eb_ca6b).rotate_left(13)) >> 16;
            let at = far / SCALE;
            let parts = if at < r + 1.0 { light.parts(at, r - at, 1.0, 1.0) } else { [0.0; 6] };
            Dot { parts, way: (x / far, y / far), round: round(x, y), own: own as f32 / 65_535.0 - 0.5 }
        });
        Lit { light, dots: dots.collect() }
    }
    pub fn is(&self, light: &Light) -> bool {
        self.light == light
    }
    /// Into the picture `cv`, which is `ground` there, her middle at `mid` in it (device pixels); `lamp`: where on her ring her soft light is (rad); `up`: how far down on the glass the picture begins (device pixels). On her way she is given as she `moves`.
    pub fn draw(&self, cv: &mut Canvas, mid: (f32, f32), lamp: f32, up: f32, ground: f32, moves: Option<Moves>) {
        let (s, c) = lamp.sin_cos();
        let head = lamp / std::f32::consts::TAU;
        let half = if moves.is_some() { GROWN } else { HALF };
        let (x0, y0) = (mid.0.round() as i32 - half, mid.1.round() as i32 - half);
        let r = cv.clip().intersect(cv.bounds());
        let turns = self.light.turn[0] > 0.0;
        // (from its grey to white)
        let room = (1.0 - ground) * if ground > 0.5 { BY_DAY } else { 1.0 };
        for y in y0.max(r.y0)..(y0 + 2 * half).min(r.y1) {
            for x in x0.max(r.x0)..(x0 + 2 * half).min(r.x1) {
                let mut d = self.dots[(((y - y0) * 2 * half + x - x0) % (4 * HALF * HALF)) as usize];
                let mut closes = 0.0;
                if let Some(m) = &moves {
                    let (dx, dy) = (x as f32 + 0.5 - mid.0, y as f32 + 0.5 - mid.1);
                    let far = dx.hypot(dy).max(0.01);
                    let edge = -m.black.at((x as f32 + 0.5) / SCALE, (y as f32 + 0.5 + up) / SCALE);
                    d.parts = if edge > -1.0 { self.light.parts(far / SCALE, edge, m.pool * (1.0 + self.light.pressed[0] * m.pressed), m.rim * (1.0 + self.light.pressed[1] * m.pressed)) } else { [0.0; 6] };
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
                    let tail = if behind > 0.9 { smoothstep(0.9, 1.0, behind) } else { (1.0 - behind).powf(self.light.turn[1]) };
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
