//! **Her own light on the black she sits in** (972 of the canvas; the owner, 28 December: "the ring is good, but the black circle it sits on ... just adding some drop shadow is not the way. I don't really want it to wobble either, but the button
//! feels a bit 2D flat"). In the OS Store as "Her own light" (`fp.button` = `lit`); as the phone comes the black is black.
//!
//! Nothing shines on it but she. Her grains light the black round them, more where her soft light is on its way round (ring.rs, at rest); and close to the edge of the black runs a rim that one only sees where that light passes. So it has a body
//! without a shadow, and on a black page one sees where it ends. Her ring is untouched.
//!
//! **It costs no picture more.** It is laid into the picture of her ring, as often as that is made; what it is at each pixel is worked out once, and only how much of her light is there is new in every picture. Pressed it gets brighter, and as she
//! opens it goes out: what stands in her body then stands on plain black, as ever.
use violet::{faceplate::{branch::Liquid, SCALE}, Canvas, Color};

/// Half of the square it is in (device pixels): the drop is 48 points across, and a little more.
pub const HALF: i32 = 50;
/// And while the black grows, so that the rim is whole for as long as it is seen.
const GROWN: i32 = 76;
/// How far out her line is, and how far her light reaches inwards and outwards from it (points).
const LINE: f32 = 13.5;
const REACHES: (f32, f32) = (7.0, 4.6);
/// The rim: so far inside the edge of the black, and half as wide.
const RIM: f32 = 1.15;
const WIDE: f32 = 0.5;
/// How light the black gets round her and at the rim (1 is white): where none of her soft light is, and so much more where all of it is.
const POOL: (f32, f32) = (0.055, 0.125);
const EDGE: (f32, f32) = (0.05, 0.42);
/// Pressed there is so much more of both.
const PRESSED: (f32, f32) = (0.7, 0.4);

/// One pixel of it at rest: how much of the light round her line and of the rim there is, the way out to it from her middle, and a hair of its own in how light it is, or a dark so soft would show steps.
#[derive(Clone, Copy)]
struct Dot {
    pool: f32,
    rim: f32,
    way: (f32, f32),
    own: f32,
}
pub struct Lit {
    dots: Vec<Dot>,
}
/// How it is while it is on its way: how far she is pressed, how much of the light round her and of the rim is there, and the shape of the black by now.
pub struct Moves<'a> {
    pub pressed: f32,
    pub pool: f32,
    pub rim: f32,
    pub black: &'a Liquid,
}

fn bump(v: f32, w: f32) -> f32 {
    (-(v / w).powi(2)).exp()
}
fn pool(r: f32) -> f32 {
    bump(r - LINE, if r < LINE { REACHES.0 } else { REACHES.1 })
}
impl Lit {
    /// `r`: half the drop's width (points).
    pub fn new(r: f32) -> Lit {
        let dots = (0..4 * HALF * HALF).map(|i| {
            let (x, y) = ((i % (2 * HALF) - HALF) as f32 + 0.5, (i / (2 * HALF) - HALF) as f32 + 0.5);
            let far = x.hypot(y);
            let own = ((i as u32).wrapping_mul(0x9e37_79b9) ^ (i as u32).wrapping_mul(0x85eb_ca6b).rotate_left(13)) >> 16;
            let (at, there) = (far / SCALE, if far / SCALE < r + 1.0 { 1.0 } else { 0.0 });
            Dot { pool: pool(at) * there, rim: bump(at - (r - RIM), WIDE) * there, way: (x / far, y / far), own: own as f32 / 65_535.0 - 0.5 }
        });
        Lit { dots: dots.collect() }
    }
    /// Into the picture `cv`, her middle at `mid` there (device pixels); `lamp`: where on her ring her soft light is (rad); `up`: how far down on the glass the picture begins (device pixels). On her way she is given as she `moves`.
    pub fn draw(&self, cv: &mut Canvas, mid: (f32, f32), lamp: f32, up: f32, moves: Option<Moves>) {
        let (s, c) = lamp.sin_cos();
        let half = if moves.is_some() { GROWN } else { HALF };
        let (x0, y0) = (mid.0.round() as i32 - half, mid.1.round() as i32 - half);
        let r = cv.clip().intersect(cv.bounds());
        for y in y0.max(r.y0)..(y0 + 2 * half).min(r.y1) {
            for x in x0.max(r.x0)..(x0 + 2 * half).min(r.x1) {
                let mut d = self.dots[(((y - y0) * 2 * half + x - x0) % (4 * HALF * HALF)) as usize];
                if let Some(m) = &moves {
                    let (dx, dy) = (x as f32 + 0.5 - mid.0, y as f32 + 0.5 - mid.1);
                    let far = dx.hypot(dy).max(0.01);
                    let edge = m.black.at((x as f32 + 0.5) / SCALE, (y as f32 + 0.5 + up) / SCALE);
                    d.pool = pool(far / SCALE) * m.pool * (1.0 + PRESSED.0 * m.pressed);
                    d.rim = if edge.abs() < 4.0 { bump(edge + RIM, WIDE) * m.rim * (1.0 + PRESSED.1 * m.pressed) } else { 0.0 };
                    d.way = (dx / far, dy / far);
                }
                // (as strong as in her ring: ring.rs, `lamp`)
                let hers = (0.5 + 0.5 * (d.way.0 * c + d.way.1 * s)).powi(2);
                let light = d.pool * (POOL.0 + POOL.1 * hers) + d.rim * (EDGE.0 + EDGE.1 * hers * hers);
                if light > 0.001 {
                    let v = (light * 255.0 + d.own + 0.5).clamp(0.0, 255.0) as Color;
                    cv.px[y as usize * cv.w + x as usize] = 0xff00_0000 | v << 16 | v << 8 | v;
                }
            }
        }
    }
}
