//! A sphere as round 29 has it (interactions.meld.colours, .look): a plain circle, matt, one
//! linear gradient along its diagonal (the kind's first tone at the upper left, `ACROSS` radii
//! before the centre, its second at the centre, its third at the lower right), which does not
//! turn; over it a grain that is barely there (a speck every `grain::CELL` px, at most
//! `grain::LIGHT` lighter or `grain::DARK` darker), which turns with the sphere; a glow out to
//! `GLOW` radii only on the kinds that have one (Moonstone faintly, Solaris).
//!
//! What is drawn is made once for each look of a sphere (its kind, its size, how far it has
//! turned, how it is flattened) and kept while the sphere stays as it is: a sphere at rest is a
//! copy of pixels, one that rolls is made again only when it has turned by a quarter of a
//! device pixel at its rim.
use std::collections::HashMap;

use violet::{
    canvas::mix_w,
    faceplate::{interactions::meld as M, SCALE},
    Canvas, Color,
};

use crate::game::{KINDS, TOP};

/// A hex digit's value.
const fn digit(c: u8) -> u32 {
    match c {
        b'0'..=b'9' => (c - b'0') as u32,
        b'a'..=b'f' => (c - b'a' + 10) as u32,
        b'A'..=b'F' => (c - b'A' + 10) as u32,
        _ => 0,
    }
}

/// "#RRGGBB" as an opaque colour.
pub const fn hex(s: &str) -> Color {
    let b = s.as_bytes();
    let mut v = 0u32;
    let mut i = 1;
    while i < 7 {
        v = v << 4 | digit(b[i]);
        i += 1;
    }
    0xff00_0000 | v
}

/// A kind's three tones: the light, the body, the shade.
pub fn tones(tier: usize) -> [Color; 3] {
    let c = M::COLOURS[tier.min(TOP)];
    [hex(c.0), hex(c.1), hex(c.2)]
}

fn rgb(c: Color) -> [f32; 3] {
    [((c >> 16) & 0xff) as f32, ((c >> 8) & 0xff) as f32, (c & 0xff) as f32]
}

/// What is the same for every sphere of a kind.
struct Kind {
    /// The diagonal gradient, 256 steps from the upper left to the lower right.
    lut: [[f32; 3]; 256],
    /// The grain: n × n cells over [-half, half]² (logical px of the sphere at its size), with
    /// a cell of nothing all round (so a cell's four neighbours are always there): how much
    /// white and how much black each lays on, out of 255.
    grain: Vec<[f32; 2]>,
    n: usize,
    half: f32,
    light: [f32; 3],
    glow: f32,
}

impl Kind {
    fn new(tier: usize, k: f32) -> Self {
        let [hi, base, lo] = tones(tier).map(rgb);
        let mut lut = [[0.0; 3]; 256];
        for (i, c) in lut.iter_mut().enumerate() {
            let t = i as f32 / 255.0;
            let (a, b, u) = if t < 0.5 { (hi, base, t * 2.0) } else { (base, lo, t * 2.0 - 1.0) };
            *c = [0, 1, 2].map(|j| a[j] + (b[j] - a[j]) * u);
        }
        // the grain, as meld.js makes it: a speck for every cell, lighter or darker by chance
        // (the chance raised to 1.5), cut round; its chances are the kind's own
        let r = crate::game::radius(tier) * k;
        let cell = M::look::grain::CELL;
        let half = r.ceil() + 1.0;
        let n = ((half * 2.0 / cell).round() as usize).max(4);
        let mut sd: u32 = ((tier as u64 + 1) * 2_654_435_761 % (1u64 << 32)) as u32;
        let rr = (r / cell - 0.5).powi(2);
        let mid = (n as f32 - 1.0) / 2.0;
        let mut grain = vec![[0.0f32; 2]; (n + 2) * (n + 2)];
        for y in 0..n {
            for x in 0..n {
                sd ^= sd << 13;
                sd ^= sd >> 17;
                sd ^= sd << 5;
                let v = sd as f64 / 4_294_967_296.0 * 2.0 - 1.0;
                let inside = (x as f32 - mid).powi(2) + (y as f32 - mid).powi(2) <= rr;
                if inside {
                    let most = if v > 0.0 { M::look::grain::LIGHT } else { M::look::grain::DARK } as f64;
                    let a = (v.abs().powf(1.5) * most * 255.0).round() as f32;
                    grain[(y + 1) * (n + 2) + x + 1] = if v > 0.0 { [a, 0.0] } else { [0.0, a] };
                }
            }
        }
        Kind { lut, grain, n, half, light: hi, glow: M::COLOURS[tier.min(TOP)].3 }
    }
}

/// How one sphere is drawn now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub tier: usize,
    /// Its radius as drawn (logical px): its size times the spring it is born on.
    pub r: f32,
    pub angle: f32,
    /// Wider and flatter when it lands (1 + sq, 1 − sq).
    pub sx: f32,
    pub sy: f32,
    /// The white it is born with.
    pub hot: f32,
}

impl Pose {
    pub fn rest(tier: usize, r: f32) -> Self {
        Pose { tier, r, angle: 0.0, sx: 1.0, sy: 1.0, hot: 0.0 }
    }

    /// Would it look the same as `o`: its size within a quarter of a device pixel, turned by
    /// less than a speck of its grain at the rim?
    fn same(&self, o: &Pose) -> bool {
        let rim = self.r * SCALE;
        let speck = M::look::grain::CELL * SCALE;
        self.tier == o.tier
            && (self.r - o.r).abs() * SCALE < 0.25
            && (self.angle - o.angle).abs() * rim < speck
            && (self.sx - o.sx).abs() * rim < 0.25
            && (self.sy - o.sy).abs() * rim < 0.25
            && ((self.hot <= 0.02 && o.hot <= 0.02) || (self.hot - o.hot).abs() < 0.01)
    }
}

/// A sphere made: straight-alpha pixels, the sphere's centre at (ox, oy) in them.
pub struct Picture {
    w: usize,
    h: usize,
    ox: i32,
    oy: i32,
    px: Vec<u32>,
}

/// A sphere as last made: how it stood, whether its grain was laid on smoothed (a sphere on
/// the move is made quickly, with the nearest speck; once it holds still it is made smooth).
struct Kept {
    pose: Pose,
    smooth: bool,
    picture: Picture,
}

pub struct Spheres {
    kinds: Vec<Kind>,
    k: f32,
    /// What each sphere in the vessel looked like when it was last made, by its id.
    kept: HashMap<u32, Kept>,
    /// The sphere in the hand of each kind (it does not turn).
    held: HashMap<usize, Kept>,
    /// The glow of a kind, at the radius it was last made for.
    glows: HashMap<usize, (f32, Picture)>,
}

impl Spheres {
    pub fn new(k: f32) -> Self {
        Spheres { kinds: (0..KINDS).map(|t| Kind::new(t, k)).collect(), k, kept: HashMap::new(), held: HashMap::new(), glows: HashMap::new() }
    }

    /// Forget the spheres that are no longer there.
    pub fn keep_only(&mut self, ids: impl Iterator<Item = u32>) {
        let alive: std::collections::HashSet<u32> = ids.collect();
        self.kept.retain(|id, _| alive.contains(id));
    }

    /// Draw a sphere in the vessel (`id`: what was made for it is kept while it looks the
    /// same) with its centre at device pixel (cx, cy), at `alpha`.
    pub fn draw(&mut self, cv: &mut Canvas, id: u32, pose: Pose, cx: i32, cy: i32, alpha: f32) {
        if alpha <= 0.004 || pose.r <= 0.0 {
            return;
        }
        self.glow(cv, pose, cx, cy, alpha);
        let remake = match self.kept.get(&id) {
            Some(k) if k.pose.same(&pose) => (!k.smooth).then_some(true),
            Some(_) | None => Some(false),
        };
        if let Some(smooth) = remake {
            let picture = self.make(pose, smooth);
            self.kept.insert(id, Kept { pose, smooth, picture });
        }
        blit(cv, &self.kept[&id].picture, cx, cy, alpha);
    }

    /// The sphere in the hand: at its size, not turned.
    pub fn draw_held(&mut self, cv: &mut Canvas, tier: usize, cx: i32, cy: i32, alpha: f32) {
        let pose = Pose::rest(tier, crate::game::radius(tier) * self.k);
        self.glow(cv, pose, cx, cy, alpha);
        if !self.held.contains_key(&tier) {
            let picture = self.make(pose, true);
            self.held.insert(tier, Kept { pose, smooth: true, picture });
        }
        blit(cv, &self.held[&tier].picture, cx, cy, alpha);
    }

    /// A sphere seen for a moment only (the trace of two that met).
    pub fn draw_once(&mut self, cv: &mut Canvas, pose: Pose, cx: i32, cy: i32, alpha: f32) {
        if alpha <= 0.004 || pose.r <= 0.0 {
            return;
        }
        self.glow(cv, pose, cx, cy, alpha);
        let picture = self.make(pose, false);
        blit(cv, &picture, cx, cy, alpha);
    }

    /// The glow of the kinds that have one: the light, full to 0.9 radii and gone at `GLOW`
    /// radii, round (it neither turns nor is flattened), under the sphere.
    fn glow(&mut self, cv: &mut Canvas, pose: Pose, cx: i32, cy: i32, alpha: f32) {
        let kind = &self.kinds[pose.tier.min(TOP)];
        if kind.glow <= 0.0 {
            return;
        }
        let fresh = !matches!(self.glows.get(&pose.tier), Some((r, _)) if (r - pose.r).abs() * SCALE < 0.25);
        if fresh {
            let strength = (kind.glow * 1.6).min(1.0);
            let r = pose.r * SCALE;
            let reach = r * M::look::GLOW;
            let e = reach.ceil() as i32 + 1;
            let w = (e * 2) as usize;
            let byte = |v: f32| (v + 0.5).clamp(0.0, 255.0) as u32;
            let colour = byte(kind.light[0]) << 16 | byte(kind.light[1]) << 8 | byte(kind.light[2]);
            let mut px = vec![0u32; w * w];
            for j in 0..w {
                for i in 0..w {
                    let d = (i as f32 + 0.5 - e as f32).hypot(j as f32 + 0.5 - e as f32);
                    if d >= reach {
                        continue;
                    }
                    let a = strength * (1.0 - (d - 0.9 * r) / ((M::look::GLOW - 0.9) * r)).clamp(0.0, 1.0);
                    px[j * w + i] = byte(a * 255.0) << 24 | colour;
                }
            }
            self.glows.insert(pose.tier, (pose.r, Picture { w, h: w, ox: e, oy: e, px }));
        }
        blit(cv, &self.glows[&pose.tier].1, cx, cy, alpha);
    }

    fn make(&self, pose: Pose, smooth: bool) -> Picture {
        let kind = &self.kinds[pose.tier.min(TOP)];
        let r = pose.r * SCALE;
        let (sx, sy) = (pose.sx.max(0.05), pose.sy.max(0.05));
        let ex = (r * sx).ceil() as i32 + 2;
        let ey = (r * sy).ceil() as i32 + 2;
        let (w, h) = ((ex * 2) as usize, (ey * 2) as usize);
        let mut px = vec![0u32; w * h];
        // the gradient: t = 0.5 + (u + v) / (4 o), o the diagonal's half reach; in steps of
        // the lookup table
        let o = r * M::look::ACROSS * std::f32::consts::FRAC_1_SQRT_2;
        let t_per = 255.0 / (4.0 * o);
        let (sin, cos) = pose.angle.sin_cos();
        // grain cells per device px of the drawn sphere; the grain's middle (in its padded table)
        let q = pose.r / (crate::game::radius(pose.tier) * self.k);
        let to_cell = kind.n as f32 / (2.0 * kind.half * q * SCALE);
        let side = kind.n as i32 + 2;
        let mid = kind.n as f32 / 2.0 + 1.0 - if smooth { 0.5 } else { 0.0 };
        let most = (kind.n + 1) as f32 - 1e-3;
        let heat = if pose.hot > 0.02 { (pose.hot * 0.3).min(0.3) } else { 0.0 };
        // (in the sphere's own round frame u, v: wholly inside within `inner`, outside past
        // `outer`; only the rim between needs a square root)
        let thin = sx.min(sy);
        let (inner, outer) = ((r - 0.5 / thin).max(0.0), r + 0.5 / thin);
        let (in2, out2) = (inner * inner, outer * outer);
        let (dx_u, dg_x, dg_y) = (1.0 / sx, cos / sx * to_cell, -sin / sx * to_cell);
        let byte = |v: f32| (v + 0.5).clamp(0.0, 255.0) as u32;
        for j in 0..h {
            let py = j as f32 + 0.5 - ey as f32;
            let v = py / sy;
            let v2 = v * v;
            if v2 > out2 {
                continue;
            }
            // the pixels of this row the body reaches
            let half = (out2 - v2).sqrt() * sx + 1.0;
            let (i0, i1) = (((ex as f32 - half).floor() as i32).max(0), ((ex as f32 + half).ceil() as i32).min(w as i32));
            let mut u = (i0 as f32 + 0.5 - ex as f32) * dx_u;
            let mut gx = (u * cos + v * sin) * to_cell + mid;
            let mut gy = (-u * sin + v * cos) * to_cell + mid;
            let row = j * w;
            for i in i0..i1 {
                let (uu, ggx, ggy) = (u, gx.clamp(0.0, most), gy.clamp(0.0, most));
                u += dx_u;
                gx += dg_x;
                gy += dg_y;
                let d2 = uu * uu + v2;
                let cov = if d2 <= in2 {
                    1.0
                } else if d2 >= out2 {
                    continue;
                } else {
                    (0.5 - (d2.sqrt() - r) * thin).clamp(0.0, 1.0)
                };
                if cov <= 0.0 {
                    continue;
                }
                let base = kind.lut[(127.5 + (uu + v) * t_per).clamp(0.0, 255.0) as usize];
                // the grain turns with the sphere; at rest it is laid on smoothed, as a picture
                // drawn turned and scaled is (bilinear, its white and its black apart)
                let [light, dark] = if smooth {
                    let (ix, iy) = (ggx as i32, ggy as i32);
                    let (wx, wy) = (ggx - ix as f32, ggy - iy as f32);
                    let at = (iy * side + ix) as usize;
                    let (a, b) = (kind.grain[at], kind.grain[at + 1]);
                    let (c, d) = (kind.grain[at + side as usize], kind.grain[at + side as usize + 1]);
                    let top = [a[0] + (b[0] - a[0]) * wx, a[1] + (b[1] - a[1]) * wx];
                    let low = [c[0] + (d[0] - c[0]) * wx, c[1] + (d[1] - c[1]) * wx];
                    [top[0] + (low[0] - top[0]) * wy, top[1] + (low[1] - top[1]) * wy]
                } else {
                    kind.grain[(ggy as i32 * side + ggx as i32) as usize]
                };
                let keep = 1.0 - (light + dark) / 255.0;
                let mut c = base.map(|ch| ch * keep + light);
                if heat > 0.0 {
                    c = c.map(|ch| ch + (255.0 - ch) * heat);
                }
                px[row + i as usize] = byte(cov * 255.0) << 24 | byte(c[0]) << 16 | byte(c[1]) << 8 | byte(c[2]);
            }
        }
        Picture { w, h, ox: ex, oy: ey, px }
    }
}

/// A picture laid over the canvas with its centre at device pixel (cx, cy).
fn blit(cv: &mut Canvas, p: &Picture, cx: i32, cy: i32, alpha: f32) {
    let clip = cv.clip();
    let (x0, y0) = (cx - p.ox, cy - p.oy);
    let (a0, a1) = (x0.max(clip.x0), (x0 + p.w as i32).min(clip.x1));
    let (b0, b1) = (y0.max(clip.y0), (y0 + p.h as i32).min(clip.y1));
    if a0 >= a1 || b0 >= b1 {
        return;
    }
    let scale = (alpha.clamp(0.0, 1.0) * 256.0) as u32;
    let cw = cv.w;
    for y in b0..b1 {
        let src = ((y - y0) as usize) * p.w;
        let dst = y as usize * cw;
        for x in a0..a1 {
            let s = p.px[src + (x - x0) as usize];
            let a = s >> 24;
            if a == 0 {
                continue;
            }
            let w = (a + (a >> 7)) * scale >> 8;
            let d = &mut cv.px[dst + x as usize];
            *d = if w >= 256 { 0xff00_0000 | s } else { mix_w(*d, s, w) };
        }
    }
}

/// One of the eleven small kinds in the ladder, reached: a disc of diameter `d` (device px)
/// with the design's own light (`radial-gradient(circle at 34% 30%, light, body 58%, shade
/// 130%)`), `on` of the way from `off` (what an unreached kind is drawn in).
pub fn ladder_dot(cv: &mut Canvas, cx: f32, cy: f32, d: f32, tier: usize, on: f32, off: Color, off_alpha: f32) {
    let [hi, base, lo] = tones(tier).map(rgb);
    let off_c = rgb(off);
    let r = d / 2.0;
    // the light's point and the reach of the gradient (to the farthest corner of the box)
    let (lx, ly) = (cx - r + 0.34 * d, cy - r + 0.30 * d);
    let reach = ((0.66f32).hypot(0.70)) * d;
    let clip = cv.clip();
    let (x0, x1) = (((cx - r - 1.0).floor() as i32).max(clip.x0), ((cx + r + 1.0).ceil() as i32).min(clip.x1));
    let (y0, y1) = (((cy - r - 1.0).floor() as i32).max(clip.y0), ((cy + r + 1.0).ceil() as i32).min(clip.y1));
    for y in y0..y1 {
        for x in x0..x1 {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let cov = (0.5 - ((fx - cx).hypot(fy - cy) - r)).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let s = (fx - lx).hypot(fy - ly) / reach;
            let lit = if s < 0.58 {
                let u = s / 0.58;
                [0, 1, 2].map(|n| hi[n] + (base[n] - hi[n]) * u)
            } else {
                let u = ((s - 0.58) / (1.30 - 0.58)).min(1.0);
                [0, 1, 2].map(|n| base[n] + (lo[n] - base[n]) * u)
            };
            let i = y as usize * cv.w + x as usize;
            let under = rgb(cv.px[i]);
            // unreached: the faint tone over the box; reached: the light, `on` of the way
            let faint = [0, 1, 2].map(|n| under[n] + (off_c[n] - under[n]) * off_alpha);
            let c = [0, 1, 2].map(|n| faint[n] + (lit[n] - faint[n]) * on);
            let c = [0, 1, 2].map(|n| under[n] + (c[n] - under[n]) * cov);
            let byte = |v: f32| (v.round().clamp(0.0, 255.0)) as u32;
            cv.px[i] = 0xff00_0000 | byte(c[0]) << 16 | byte(c[1]) << 8 | byte(c[2]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How long the largest kinds take to be made (run with --release --ignored to see).
    #[test]
    #[ignore]
    fn time_to_make() {
        let s = Spheres::new(336.0 / 314.0);
        for tier in [3, 6, 8, TOP] {
            let pose = Pose { angle: 0.7, sx: 1.05, sy: 0.95, ..Pose::rest(tier, crate::game::radius(tier) * s.k) };
            for smooth in [false, true] {
                let at = std::time::Instant::now();
                for _ in 0..50 {
                    std::hint::black_box(s.make(pose, smooth));
                }
                eprintln!("{} {}: {:.2} ms", crate::game::name(tier), if smooth { "smooth" } else { "quick" }, at.elapsed().as_secs_f64() * 1000.0 / 50.0);
            }
        }
    }

    #[test]
    fn the_tones_are_the_designs() {
        assert_eq!(hex("#F6F1E6"), 0xFFF6F1E6);
        assert_eq!(tones(TOP), [0xFFFFE08A, 0xFFFFA838, 0xFFFF5A14]);
        // only Moonstone and Solaris glow
        let glowing: Vec<usize> = (0..KINDS).filter(|t| M::COLOURS[*t].3 > 0.0).collect();
        assert_eq!(glowing, vec![TOP - 1, TOP]);
    }

    #[test]
    fn a_sphere_is_its_light_at_the_upper_left_and_its_shade_at_the_lower_right() {
        let s = Spheres::new(1.0);
        let p = s.make(Pose::rest(5, crate::game::radius(5)), true);
        let at = |x: i32, y: i32| rgb(p.px[((p.oy + y) as usize) * p.w + (p.ox + x) as usize]);
        let r = (crate::game::radius(5) * SCALE) as i32;
        let [hi, base, lo] = tones(5).map(rgb);
        let near = |a: [f32; 3], b: [f32; 3], by: f32| (0..3).all(|n| (a[n] - b[n]).abs() <= by);
        // the grain is barely there: within 6 % of the gradient
        assert!(near(at(0, 0), base, 0.07 * 255.0), "the body at the centre");
        let ul = at(-r / 2, -r / 2);
        let lr = at(r / 2, r / 2);
        let lum = |c: [f32; 3]| c[0] + c[1] + c[2];
        assert!(lum(ul) > lum(base) && lum(lr) < lum(base), "lighter to the upper left, darker to the lower right");
        assert!(lum(hi) > lum(lo));
        // outside the circle nothing (Lagoon has no glow)
        assert_eq!(p.px[0] >> 24, 0);
    }
}
