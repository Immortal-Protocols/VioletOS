//! The magnifier over a finger, as the iPhone's is (measured in its own pictures at 3 pixels a point, docs/design/os-store/v28.md; what was measured is behaviour, and all of this is worked out anew).
//!
//! It is a drop of glass, longer than high, nowhere straight. What is under the finger is 1.27 times as large in it, sharp, and stands straight over the finger, wherever the glass is: that may be a little behind. In the outer 12 points the picture
//! bends. Going outwards one looks at the page more and more slowly, stands still some 6 points from the edge, and then goes back, faster and faster: so a letter closes on itself there and is pressed flat along the edge, and red, green and blue, which bend
//! a little differently, come apart. Nothing of that is painted. A field's edge under it runs round its foot as a pale lip; that is the field's own line, bent.
//!
//! Its own is very little: it is a hair lighter than the page, a breath of shade towards its side, one fine line along its edge. No shadow (the owner, 28 December: "it looks weird with the drop shadow"; and of the flat pill with a grey line that this one
//! follows: "it looks a bit weird, a bit fake").
//!
//! What it costs: only the rim is worked out three times, for the three colours. (`glass::tests::how_long_glass_takes`.)
use super::glass::{between, covers, At, Under, P};
use super::SCALE;
use crate::{canvas::mix_w, Canvas, Color, Rect};

/// How large it is (points): the iPhone's 117.5 by 84 on a glass that is 402 wide.
pub const SIZE: (f32, f32) = (106.0, 75.0);
/// How many times as large everything is in it.
pub const TIMES: f32 = 1.27;
/// Its outline is one curve: |x/a|^n + |y/b|^n = 1, a and b the halves of its size. (On the iPhone every point of the line that was measured lies on that to a point. The one before was a pill, with straight sides.)
const BENDS: f32 = 2.4;
/// The rim (points): so wide, and so much further in one looks at the very edge; how fast that gets less from there.
const RIM: f32 = 12.4;
const IN: f32 = 20.0;
const FALLS: f32 = 4.2;
/// So much less red is bent, and more blue.
const APART: f32 = 0.07;
/// How much lighter it is than what is under it (256ths of white), on a light page and on a dark one.
const LIGHTER: [u32; 2] = [15, 12];
/// The shade towards its side, as wide as the rim, and the line along its edge: how much of it, and in which tone.
const SHADE: [f32; 2] = [0.050, 0.045];
const LINE: [(f32, Color); 2] = [(0.27, 0xFF50_5050), (0.34, 0xFFFF_FFFF)];

/// It: where it is on the glass (device pixels: left, top, right, bottom), and which place of the page (`of`) is seen at which place of it (`on`), how many times as large.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Loupe {
    pub at: At,
    pub on: P,
    pub of: P,
    pub times: f32,
}

/// The curve by how far a place is out along the one axis to how far along the other (each as a share of that half, the less by the more, 0 to 1): how far out both together are, what the less adds to the way out, and how fast that grows.
fn curve() -> &'static [[f32; 3]; 130] {
    static CURVE: std::sync::OnceLock<[[f32; 3]; 130]> = std::sync::OnceLock::new();
    CURVE.get_or_init(|| std::array::from_fn(|i| {
        let t = (i as f32 / 128.0).min(1.0);
        let both = (1.0 + t.powf(BENDS)).powf(1.0 / BENDS);
        [both, t.powf(BENDS - 1.0), both.powf(BENDS - 1.0)]
    }))
}
/// How far a place is outside of a drop that is half `a` by half `b` (from its middle), and which way is out.
#[inline(always)]
fn far(curve: &[[f32; 3]; 130], x: f32, y: f32, a: f32, b: f32) -> (f32, f32, f32) {
    let (u, v) = (x.abs() / a, y.abs() / b);
    let (long, short) = if u > v { (u, v) } else { (v, u.max(1e-6)) };
    let t = short / long * 128.0;
    let (i, k) = (t as usize, t.fract());
    let [both, less, grows] = std::array::from_fn(|n| curve[i][n] + (curve[i + 1][n] - curve[i][n]) * k);
    let (gx, gy) = if u > v { (1.0 / a, less / b) } else { (less / a, 1.0 / b) };
    let m = (gx * gx + gy * gy).sqrt();
    ((long * both - 1.0) * grows / m, gx / m * x.signum(), gy / m * y.signum())
}

impl Loupe {
    /// What of the page has to be kept for it (`Under::keep`): it never looks further than it reaches.
    pub fn looks(&self) -> Rect {
        let ([l, t, r, b], (x, y), (ox, oy)) = (self.at, self.on, self.of);
        let to = |v: f32, on: f32, of: f32| of + (v - on) / self.times;
        Rect::new((to(l, x, ox) - 2.0).floor() as i32, (to(t, y, oy) - 2.0).floor() as i32, (to(r, x, ox) + 2.0).ceil() as i32, (to(b, y, oy) + 2.0).ceil() as i32)
    }
    /// It over the page that is kept.
    pub fn draw(&self, cv: &mut Canvas, under: &Under, dark: bool) {
        let (Some((page, px)), all) = (under.kept(), covers(self.at).intersect(cv.clip())) else { return };
        let (wide, high) = (page.width(), page.height());
        let [l, t, r, b] = self.at;
        let (a, h) = ((r - l) / 2.0, (b - t) / 2.0);
        if all.is_empty() || wide < 2 || high < 2 || a < 1.0 || h < 1.0 {
            return;
        }
        let (curve, n) = (curve(), usize::from(dark));
        // (a small one has a small rim)
        let small = (a.min(h) / (SIZE.1 / 2.0 * SCALE)).min(1.0);
        let (rim, inwards) = (RIM * SCALE * small, IN * SCALE * small);
        let bent = |deep: f32| inwards * (1.0 - deep / rim).clamp(0.0, 1.0).powf(FALLS);
        // by how deep a pixel is, each quarter of one: how far it is bent, and its shade (256ths)
        const FINE: f32 = 4.0;
        let steps: Vec<[f32; 2]> = (0..=(rim * FINE) as usize + 5).map(|i| { let deep = i as f32 / FINE - 0.5; [bent(deep), SHADE[n] * (1.0 - deep / rim).clamp(0.0, 1.0).powf(1.5) * 256.0] }).collect();
        let (ox, oy) = (self.of.0 - page.x0 as f32 - 0.5, self.of.1 - page.y0 as f32 - 0.5);
        let sharp = |x: f32, y: f32| {
            let (u, v) = ((x.clamp(0.0, (wide - 1) as f32) * 128.0) as i32, (y.clamp(0.0, (high - 1) as f32) * 128.0) as i32);
            let (i, j) = ((u >> 7).min(wide - 2), (v >> 7).min(high - 2));
            let rows = &px[(j * wide + i) as usize..][..wide as usize + 2];
            between([rows[0], rows[1]], [rows[wide as usize], rows[wide as usize + 1]], (u - i * 128) as u32, (v - j * 128) as u32)
        };
        let (line, line_tone) = LINE[n];
        for y in all.y0..all.y1 {
            let fy = y as f32 + 0.5;
            let (cy, sy) = (fy - (t + b) / 2.0, oy + (fy - self.on.1) / self.times);
            let row = &mut cv.px[y as usize * cv.w..][..cv.w];
            // (inside its rim it is flat: so far to either side of its middle nobody has to ask where the edge is)
            let deep = |x: f32| far(curve, x, cy, a, h).0 < -rim;
            let mut flat = if deep(0.0) { (0.0, a) } else { (-1.0, -1.0) };
            for _ in 0..if flat.1 > 0.0 { 9 } else { 0 } {
                let mid = (flat.0 + flat.1) / 2.0;
                if deep(mid) { flat.0 = mid } else { flat.1 = mid }
            }
            for x in all.x0..all.x1 {
                let fx = x as f32 + 0.5;
                if (fx - (l + r) / 2.0).abs() < flat.0 {
                    row[x as usize] = mix_w(sharp(ox + (fx - self.on.0) / self.times, sy), 0xFFFF_FFFF, LIGHTER[n]);
                    continue;
                }
                let (d, nx, ny) = far(curve, fx - (l + r) / 2.0, cy, a, h);
                if d >= 0.5 {
                    continue;
                }
                let sx = ox + (fx - self.on.0) / self.times;
                let at = ((0.5 - d) * FINE) as usize;
                let mut c = if d < -rim {
                    sharp(sx, sy)
                } else {
                    // the three colours, each as it is bent; where many pixels of the page are pressed into one it is of two of them
                    let of = |deep: f32| {
                        let by = bent_at(&steps, deep, FINE) / self.times;
                        let one = |k: f32| sharp(sx - nx * by * k, sy - ny * by * k);
                        // (where they are not a seventh of a pixel apart they are one)
                        if by * APART < 0.14 {
                            return one(1.0);
                        }
                        one(1.0 - APART) & 0xFF_0000 | one(1.0) & 0xFF00_FF00 | one(1.0 + APART) & 0xFF
                    };
                    if d > -rim * 0.32 { mix_w(of(-d - 0.25), of(-d + 0.25), 128) } else { of(-d) }
                };
                c = mix_w(c, 0xFFFF_FFFF, LIGHTER[n]);
                // (most of it at its head, where the light does not come from below)
                let shade = steps.get(at).map_or(0.0, |s| s[1]) * (0.65 - 0.35 * ny);
                if shade >= 1.0 {
                    c = mix_w(c, if dark { 0xFFFF_FFFF } else { 0xFF00_0000 }, shade as u32);
                }
                // (its line is a little lighter at the upper left)
                if d > -2.5 {
                    let near = (d + 0.6) / 0.75;
                    let much = line * (-near * near).exp() * (1.0 + 0.22 * (nx + ny) * if dark { -1.0 } else { 1.0 });
                    c = mix_w(c, line_tone, (much * 256.0) as u32);
                }
                let cover = (0.5 - d).min(1.0);
                row[x as usize] = if cover >= 1.0 { c } else { mix_w(row[x as usize], c, (cover * 256.0) as u32) };
            }
        }
    }
}
/// Between two of the steps.
#[inline(always)]
fn bent_at(steps: &[[f32; 2]], deep: f32, fine: f32) -> f32 {
    let at = ((deep + 0.5) * fine).clamp(0.0, (steps.len() - 2) as f32);
    let (i, k) = (at as usize, at.fract());
    steps[i][0] + (steps[i + 1][0] - steps[i][0]) * k
}

#[cfg(test)]
mod tests;
