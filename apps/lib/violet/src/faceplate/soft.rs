//! Home's top edge: glass (round 26, `.os-soft` in os/os.css, `interactions.softEdge`, the
//! setting `topEdge`: glass · frost) as round 27 has it ("Home's top blur, and why it failed").
//!
//! What passes under the status bar is blurred, strongly under the bar and less and less below
//! it, with a fifth more colour, and nothing is laid over it (glass). Frost is the same glass
//! with the ground's tone thinly over it toward the top.
//!
//! Round 27: the edge is **never faded in**. It is always there on Home and its height follows
//! the scrolling: `soft_edge::REST` (36, the status bar alone, where no tile is at rest) at rest,
//! growing to `soft_edge::HEIGHT` (64) over the first `soft_edge::APPEARS` (24) of scrolling.
//! The radius of a row is `radiusAt(row × 80 / the height now)`.
//!
//! The phone's recipe (HANDOFF round 26, "How to afford it"): take the strip of the composed
//! Home under the edge, reduce it to a quarter, blur it there with three passes of a box of 7,
//! and draw each row as a mix of the sharp strip and the blurred one enlarged again, the
//! blurred one's share being `radius / 24`. Like a backdrop filter, the blur reads only what is
//! inside the strip (its edges held beyond it), so the top of the screen does not darken.
//!
//! Round 23's soft edge of a window is withdrawn (round 27): it lived in `window.rs`, not here.
use super::interactions::soft_edge;
use super::{px, SCALE};
use crate::Color;

/// Pixels of the panel, each way, to one pixel of the small picture the blur works on.
pub const QUARTER: usize = 4;
/// The box of the blur: half its width in pixels of the small picture (a box of 7 each side
/// of the middle; three passes of it are about the 30 of the top at full size).
pub const BOX: usize = 7;
/// Passes of the box, each way.
pub const PASSES: usize = 3;

/// The edge's whole height in device rows (80 logical): the most it can have.
pub fn rows() -> usize {
    px(soft_edge::HEIGHT) as usize
}

/// The edge's height (logical) when Home has scrolled `scroll` (logical): the status bar's own
/// 36 at rest, 80 once Home has scrolled 24, straight between.
pub fn height(scroll: f32) -> f32 {
    let grown = (scroll / soft_edge::APPEARS).clamp(0.0, 1.0);
    soft_edge::REST + (soft_edge::HEIGHT - soft_edge::REST) * grown
}

/// The edge's height in device rows when Home has scrolled `scroll`.
pub fn rows_at(scroll: f32) -> usize {
    (px(height(scroll)) as usize).min(rows())
}

/// How far the edge has grown from its rest (0 at rest, 1 at its whole height): what frost's
/// tone is faded by (os/shell.js `through()`: the tone's layer has the opacity `grown`; the
/// blurs never do).
pub fn grown(scroll: f32) -> f32 {
    (scroll / soft_edge::APPEARS).clamp(0.0, 1.0)
}

/// The blur's radius (logical) at `d` (logical) from the top edge of the whole 80
/// (`softEdge.radiusAt`: 30 to 32, then 22 at 42, 14 at 50, 8 at 60, 3 at 70, 0 at 80).
pub fn radius_at(d: f32) -> f32 {
    let stops = soft_edge::RADIUS_AT;
    if d <= stops[0][0] {
        return stops[0][1];
    }
    for pair in stops.windows(2) {
        let ([d0, r0], [d1, r1]) = (pair[0], pair[1]);
        if d <= d1 {
            return r0 + (r1 - r0) * ((d - d0) / (d1 - d0)).clamp(0.0, 1.0);
        }
    }
    stops[stops.len() - 1][1]
}

/// The radius of the row at `y` (logical, from the top) of an edge that is `h` high now: the
/// layers keep their shares of whatever height it has.
pub fn row_radius(y: f32, h: f32) -> f32 {
    if h <= 0.0 {
        return 0.0;
    }
    radius_at(y * soft_edge::HEIGHT / h)
}

/// The blurred picture's share of a row whose radius is `r`: `r / 30`.
pub fn share(r: f32) -> f32 {
    (r / soft_edge::RADIUS_AT[0][1]).clamp(0.0, 1.0)
}

/// How much of the ground's tone lies over the row at `t` of the edge's height with frost
/// (`softEdge.tint`: 0.46 at the top, 0.3 at 0.36, nothing from 0.78).
pub fn frost(t: f32) -> f32 {
    let stops = soft_edge::TINT;
    for pair in stops.windows(2) {
        let ([t0, a0], [t1, a1]) = (pair[0], pair[1]);
        if t <= t1 {
            return a0 + (a1 - a0) * ((t - t0) / (t1 - t0)).clamp(0.0, 1.0);
        }
    }
    0.0
}

/// The three stronger layers of `softEdge.layers` (4, 10 and 22 over what is behind them: about
/// 4.3, 10.9 and 24.5 in all), each made from the one before so that their spreads add: the
/// half-width of the box in pixels of the small picture, and its passes (spreads 4.0, 11.3 and
/// 25.6 logical). The lightest (1.5) is finer than a small pixel: it is made at full size
/// (`fine_row`).
pub const LEVELS: [(usize, usize); 3] = [(2, 2), (6, 2), (BOX_STRONG, PASSES)];
/// The strong blur's box at a quarter.
pub const BOX_STRONG: usize = 11;

/// The spread (logical) of the blur `LEVELS[k]` with the ones before it.
pub fn level_radius(k: usize) -> f32 {
    let mut v = 0.0;
    for &(r, passes) in LEVELS.iter().take(k + 1) {
        let w = (2 * r + 1) as f32;
        v += passes as f32 * (w * w - 1.0) / 12.0;
    }
    v.sqrt() * QUARTER as f32 / SCALE
}

/// The buffers of the glass, kept from frame to frame.
#[derive(Default)]
pub struct Glass {
    /// The small picture, one plane a colour, each pixel the sum of its 4 × 4 (× 16).
    planes: [Vec<u32>; 3],
    /// The blurs of the small picture, weakest first.
    levels: Vec<[Vec<u32>; 3]>,
    tmp: Vec<u32>,
    /// A row with its ends held out beyond it; the sums of the columns.
    line: Vec<u32>,
    sums: Vec<u32>,
    /// One row of a blur between two of its rows, its colours packed as a pixel's; for the
    /// two pictures a row mixes.
    packed: [Vec<u32>; 3],
    /// The sums of the sharp strip from the top-left (one plane a colour, a row and a column of
    /// zeros first), over the rows where the blur is smaller than the small picture can hold.
    sat: [Vec<u32>; 3],
    /// One row of the sharp strip blurred at full size by a box of its own radius.
    fine: Vec<u32>,
}

impl Glass {
    pub fn new() -> Self {
        Glass::default()
    }

    /// The glass over Home scrolled by `scroll`: the sharp strip `src` (the composed Home, `w`
    /// wide, at least `rows_at(scroll)` rows) is drawn blurred into `dst`'s first
    /// `rows_at(scroll)` rows, and with frost (`tint`, the ground's tone) the tone thinly over
    /// it. Returns the rows drawn.
    pub fn draw(&mut self, src: &[u32], dst: &mut [u32], w: usize, scroll: f32, tint: Option<Color>) -> usize {
        let n = rows_at(scroll).min(src.len() / w.max(1)).min(dst.len() / w.max(1));
        if n == 0 || w < QUARTER {
            return 0;
        }
        let h = height(scroll);
        if plain(&src[..n * w]) {
            // nothing but one tone under the edge (Home at rest, search, a pull whose field is
            // below the status bar): the glass of it is that tone, exactly. Blurred, the
            // integer sums and the saturation moved it a level (e0dfd8 to e0dfd7 on half the
            // strip, a faint step at its foot), and it cost the whole blur for nothing.
            dst[..n * w].copy_from_slice(&src[..n * w]);
        } else {
            self.shrink(src, w, n);
            self.blur(w / QUARTER, n.div_ceil(QUARTER));
            self.saturate();
            self.compose(src, dst, w, n, h);
        }
        if let Some(c) = tint {
            let fade = grown(scroll);
            let solid = c | 0xff00_0000;
            for y in 0..n {
                let a = fade * frost((y as f32 + 0.5) / n as f32);
                if a <= 0.0 {
                    continue;
                }
                let wt = (a.clamp(0.0, 1.0) * 256.0) as u32;
                for p in &mut dst[y * w..(y + 1) * w] {
                    *p = crate::canvas::mix_w(*p, solid, wt);
                }
            }
        }
        n
    }

    /// The strip reduced to a quarter each way: a small pixel is the sum of its 4 × 4.
    fn shrink(&mut self, src: &[u32], w: usize, n: usize) {
        let (qw, qh) = (w / QUARTER, n.div_ceil(QUARTER));
        for p in self.planes.iter_mut() {
            p.clear();
            p.resize(qw * qh, 0);
        }
        for j in 0..qh {
            for dy in 0..QUARTER {
                // the last small row may reach past the strip: its last row stands in
                let row = (j * QUARTER + dy).min(n - 1) * w;
                let [pr, pg, pb] = &mut self.planes;
                for i in 0..qw {
                    // red and blue side by side in one word, green in another
                    let (mut rb, mut g) = (0u32, 0u32);
                    for &p in &src[row + i * QUARTER..row + i * QUARTER + QUARTER] {
                        rb += p & 0x00ff_00ff;
                        g += (p >> 8) & 0xff;
                    }
                    pr[j * qw + i] += rb >> 16;
                    pg[j * qw + i] += g;
                    pb[j * qw + i] += rb & 0xffff;
                }
            }
        }
    }

    /// Each blur of `LEVELS` over the one before, its passes of the box each way over the
    /// small picture, its edges held beyond it.
    fn blur(&mut self, qw: usize, qh: usize) {
        let Glass { planes, levels, tmp, line, sums, .. } = self;
        levels.resize_with(LEVELS.len(), Default::default);
        tmp.resize(qw * qh, 0);
        for (k, &(r, passes)) in LEVELS.iter().enumerate() {
            let (done, rest) = levels.split_at_mut(k);
            let level = &mut rest[0];
            for c in 0..3 {
                let from = if k == 0 { &planes[c] } else { &done[k - 1][c] };
                let plane = &mut level[c];
                plane.clear();
                plane.extend_from_slice(&from[..qw * qh]);
                for j in 0..qh {
                    let row = &mut plane[j * qw..(j + 1) * qw];
                    for _ in 0..passes {
                        across(row, line, r);
                    }
                }
                for _ in 0..passes {
                    down(plane, &mut tmp[..qw * qh], sums, qw, qh, r);
                    plane.copy_from_slice(&tmp[..qw * qh]);
                }
            }
        }
    }

    /// A fifth more colour (`softEdge.saturate`, CSS `saturate(1.2)` on the strongest layer of
    /// the reference) on the strong blur: it comes with that blur's share.
    fn saturate(&mut self) {
        let s = soft_edge::SATURATE;
        let most = 255.0 * (QUARTER * QUARTER) as f32;
        let Some([r, g, b]) = self.levels.last_mut() else { return };
        for ((r, g), b) in r.iter_mut().zip(g.iter_mut()).zip(b.iter_mut()) {
            let (fr, fg, fb) = (*r as f32, *g as f32, *b as f32);
            let l = 0.2126 * fr + 0.7152 * fg + 0.0722 * fb;
            *r = (l + (fr - l) * s).clamp(0.0, most) as u32;
            *g = (l + (fg - l) * s).clamp(0.0, most) as u32;
            *b = (l + (fb - l) * s).clamp(0.0, most) as u32;
        }
    }

    /// Every row of the edge as the reference's four layers make it (`softEdge.layers`, each a
    /// blur over what is behind it, masked from the top: solid to `solid_to` of the height, gone
    /// at `gone_at`, every layer keeping its share of whatever height the edge has): the sharp
    /// strip, then the lightest blur (made at full size) faded over it, then the three stronger
    /// ones (the small pictures enlarged again) each faded over what is under it. So the light
    /// haze reaches all the way down and each stronger blur only as far as its own mask: what
    /// comes in at the foot goes out of focus little by little (round 30; the single radius per
    /// row before it erased detail above a line and left it crisp just under it, the owner's
    /// "hard edge", 3 December).
    fn compose(&mut self, src: &[u32], dst: &mut [u32], w: usize, n: usize, h: f32) {
        let (qw, qh) = (w / QUARTER, n.div_ceil(QUARTER));
        // the four columns of the panel over a small column i lie 0.375 and 0.125 before its
        // middle and 0.125 and 0.375 after it: between i − 1 and i, then between i and i + 1
        // (at the ends the small column itself stands in for the one beyond)
        const TOWARD: [u32; QUARTER] = [160, 224, 32, 96];
        for p in self.packed.iter_mut() {
            p.resize(qw, 0);
        }
        let layers = soft_edge::LAYERS;
        let fine_sigma = layers[0].blur * SCALE;
        let fine_pad = box_half(fine_sigma.max(0.0)).ceil() as usize;
        let mut sat_top: Option<usize> = None;
        self.fine.resize(w, 0);
        // a small pixel holds 16 pixels' sum and the weight between two rows is in 256ths
        let shift = 4 + 8;
        for y in 0..n {
            let line = y * w;
            let t = (y as f32 + 0.5) / SCALE / h.max(1.0);
            let weight = |l: &soft_edge::Layer| -> u32 {
                let a = if t <= l.solid_to { 1.0 } else if t >= l.gone_at { 0.0 } else { (l.gone_at - t) / (l.gone_at - l.solid_to) };
                (a * 256.0).round() as u32
            };
            let a = [weight(&layers[0]), weight(&layers[1]), weight(&layers[2]), weight(&layers[3])];
            if a == [0; 4] {
                dst[line..line + w].copy_from_slice(&src[line..line + w]);
                continue;
            }
            // the strongest layer that covers the row whole: nothing under it is seen
            let from = (0..4).rev().find(|&k| a[k] >= 256).unwrap_or(0);
            if from == 0 && a[0] > 0 {
                let top = *sat_top.get_or_insert_with(|| {
                    let top = y.saturating_sub(fine_pad);
                    self.sums(src, w, n, top);
                    top
                });
                self.fine_row(w, n, top, y, fine_sigma);
            }
            let fy = ((y as f32 + 0.5) / QUARTER as f32 - 0.5).max(0.0);
            let j0 = (fy as usize).min(qh - 1);
            let j1 = (j0 + 1).min(qh - 1);
            let wy = ((fy - j0 as f32) * 256.0) as u32;
            // the row of each small picture seen in it, between its two small rows, packed
            for k in 1..4 {
                if k < from || a[k] == 0 {
                    continue;
                }
                let [pr, pg, pb] = &self.levels[k - 1];
                let (ja, jb) = (j0 * qw, j1 * qw);
                let between = |p: &[u32], i: usize| ((p[ja + i] * (256 - wy) + p[jb + i] * wy + (1 << (shift - 1))) >> shift).min(255);
                for (i, out) in self.packed[k - 1].iter_mut().enumerate() {
                    *out = (between(pr, i) << 16) | (between(pg, i) << 8) | between(pb, i);
                }
            }
            let fine = &self.fine;
            let packed = &self.packed;
            let (row_out, row_in) = (&mut dst[line..line + qw * QUARTER], &src[line..line + qw * QUARTER]);
            for (i, (outs, sharps)) in row_out.chunks_exact_mut(QUARTER).zip(row_in.chunks_exact(QUARTER)).enumerate() {
                let (before, after) = (i.saturating_sub(1), (i + 1).min(qw - 1));
                for d in 0..QUARTER {
                    let (pa, pb) = if d < QUARTER / 2 { (before, i) } else { (i, after) };
                    let mut px = if from == 0 {
                        let sharp = sharps[d] & 0x00ff_ffff;
                        if a[0] > 0 { lerp(sharp, fine[i * QUARTER + d], a[0].min(256)) } else { sharp }
                    } else {
                        0
                    };
                    for k in from.max(1)..4 {
                        if a[k] == 0 {
                            continue;
                        }
                        let up = lerp(packed[k - 1][pa], packed[k - 1][pb], TOWARD[d]);
                        px = if a[k] >= 256 { up } else { lerp(px, up, a[k]) };
                    }
                    outs[d] = 0xff00_0000 | px;
                }
            }
            // (a width that is not four times the small one keeps its last columns sharp)
            dst[line + qw * QUARTER..line + w].copy_from_slice(&src[line + qw * QUARTER..line + w]);
        }
    }
}


/// The half-width (device px, fractional) of the box whose spread is `sigma` (device px): a box
/// 2b + 1 wide has a variance of ((2b + 1)² − 1) / 12.
fn box_half(sigma: f32) -> f32 {
    ((12.0 * sigma * sigma + 1.0).sqrt() - 1.0) / 2.0
}

impl Glass {
    /// The sums of the sharp strip `src` (`w` wide, `n` rows) from row `top` down.
    fn sums(&mut self, src: &[u32], w: usize, n: usize, top: usize) {
        let rows = n.saturating_sub(top);
        for plane in self.sat.iter_mut() {
            plane.clear();
            plane.resize((rows + 1) * (w + 1), 0);
        }
        let stride = w + 1;
        for j in 0..rows {
            let line = &src[(top + j) * w..(top + j + 1) * w];
            let (mut r, mut g, mut b) = (0u32, 0u32, 0u32);
            for (i, &p) in line.iter().enumerate() {
                r += (p >> 16) & 0xff;
                g += (p >> 8) & 0xff;
                b += p & 0xff;
                let at = (j + 1) * stride + i + 1;
                let above = j * stride + i + 1;
                let [sr, sg, sb] = &mut self.sat;
                sr[at] = sr[above] + r;
                sg[at] = sg[above] + g;
                sb[at] = sb[above] + b;
            }
        }
    }

    /// Row `y` of the strip blurred at full size with a spread of `sigma` device px: the box of
    /// that spread (between the two whole boxes about it), clamped to the strip, into `fine`.
    fn fine_row(&mut self, w: usize, n: usize, top: usize, y: usize, sigma: f32) {
        let half = box_half(sigma.max(0.0));
        let b0 = half.floor() as usize;
        let t = ((half - b0 as f32) * 256.0) as u32;
        let stride = w + 1;
        let [sr, sg, sb] = &self.sat;
        let box_at = |x: usize, b: usize| -> u32 {
            let (x0, x1) = (x.saturating_sub(b), (x + b + 1).min(w));
            let (y0, y1) = (y.saturating_sub(b).max(top) - top, (y + b + 1).min(n) - top);
            let count = ((x1 - x0) * (y1 - y0)) as u32;
            let sum = |p: &[u32]| p[y1 * stride + x1] + p[y0 * stride + x0] - p[y0 * stride + x1] - p[y1 * stride + x0];
            let ch = |p: &[u32]| (sum(p) + count / 2) / count;
            0xff00_0000 | (ch(sr) << 16) | (ch(sg) << 8) | ch(sb)
        };
        for x in 0..w {
            let a = box_at(x, b0);
            self.fine[x] = if t == 0 { a } else { lerp(a, box_at(x, b0 + 1), t) };
        }
    }
}

/// Every pixel of `strip` is the same (an empty strip is).
pub fn plain(strip: &[u32]) -> bool {
    let Some(&first) = strip.first() else { return true };
    // (eight at a time: the strip is 52 thousand pixels at rest, and most strips that are not
    // plain differ early)
    let mut chunks = strip.chunks_exact(8);
    for c in &mut chunks {
        if c.iter().fold(0, |acc, &p| acc | (p ^ first)) != 0 {
            return false;
        }
    }
    chunks.remainder().iter().all(|&p| p == first)
}

/// Between two pixels' colours, `t` of the way (in 256ths): red and blue at once, then green.
#[inline]
fn lerp(a: u32, b: u32, t: u32) -> u32 {
    let u = 256 - t;
    let rb = (((a & 0x00ff_00ff) * u + (b & 0x00ff_00ff) * t) >> 8) & 0x00ff_00ff;
    let g = (((a & 0x0000_ff00) * u + (b & 0x0000_ff00) * t) >> 8) & 0x0000_ff00;
    rb | g
}

/// What a box of half-width `r` divides by, as a multiplier of 2^24 (a division a pixel cost
/// most of the blur's time).
fn reciprocal(r: usize) -> u64 {
    (1u64 << 24) / (2 * r as u64 + 1)
}

/// One pass of a box of half-width `r` along `row`, in place, its ends held beyond it (`pad`:
/// room for the row with its ends).
fn across(row: &mut [u32], pad: &mut Vec<u32>, r: usize) {
    let n = row.len();
    if n == 0 {
        return;
    }
    pad.clear();
    pad.extend(std::iter::repeat_n(row[0], r + 1));
    pad.extend_from_slice(row);
    pad.extend(std::iter::repeat_n(row[n - 1], r + 1));
    let inv = reciprocal(r);
    // pad[k + 1 ..= k + 2r + 1] is the box round row[k]
    let mut sum: u32 = pad[1..2 * r + 2].iter().sum();
    for (k, out) in row.iter_mut().enumerate() {
        *out = ((sum as u64 * inv + (1 << 23)) >> 24) as u32;
        sum = sum + pad[k + 2 * r + 2] - pad[k + 1];
    }
}

/// One pass of a box of half-width `r` down every column of `src` (`w` × `h`) into `dst` at
/// once, its ends held beyond it.
fn down(src: &[u32], dst: &mut [u32], sums: &mut Vec<u32>, w: usize, h: usize, r: usize) {
    if h == 0 {
        return;
    }
    let row = |j: isize| -> &[u32] {
        let j = j.clamp(0, h as isize - 1) as usize;
        &src[j * w..(j + 1) * w]
    };
    let inv = reciprocal(r);
    let r = r as isize;
    sums.clear();
    sums.resize(w, 0);
    for j in -r..=r {
        for (s, &v) in sums.iter_mut().zip(row(j)) {
            *s += v;
        }
    }
    for j in 0..h as isize {
        let out = &mut dst[j as usize * w..(j as usize + 1) * w];
        for (o, &s) in out.iter_mut().zip(sums.iter()) {
            *o = ((s as u64 * inv + (1 << 23)) >> 24) as u32;
        }
        let (add, take) = (row(j + r + 1), row(j - r));
        for ((s, &a), &t) in sums.iter_mut().zip(add).zip(take) {
            *s = *s + a - t;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn its_height_follows_the_scrolling_and_it_is_never_faded() {
        // round 30: the status bar's 36 at rest, 64 after 24 of scrolling, straight between
        assert_eq!(height(0.0), 36.0);
        assert_eq!(height(12.0), 50.0);
        assert_eq!(height(24.0), 64.0);
        assert_eq!(height(500.0), 64.0);
        assert_eq!(rows_at(0.0), 72);
        assert_eq!(rows_at(96.0), rows());
        // Home scrolled by 14 (home-scrolled-little): already there, 52.3 high
        assert!((height(14.0) - (36.0 + 28.0 * 14.0 / 24.0)).abs() < 1e-4);
    }

    #[test]
    fn a_row_has_the_radius_of_its_share_of_the_height() {
        // round 30 (the early builds' blur): [[0, 24], [8, 24], [18, 16], [29, 6.5], [41, 2.4],
        // [52, 0.7], [64, 0]]: strong only in the top 18, barely anything at the band's foot
        assert_eq!(radius_at(0.0), 24.0);
        assert_eq!(radius_at(8.0), 24.0);
        assert_eq!(radius_at(13.0), 20.0);
        assert_eq!(radius_at(29.0), 6.5);
        assert_eq!(radius_at(64.0), 0.0);
        assert_eq!(radius_at(90.0), 0.0);
        // the whole height: a row by its own distance
        assert_eq!(row_radius(41.0, 64.0), 2.4);
        // at rest (36 high) the middle of the band is where 32 of the 64 is
        assert!((row_radius(18.0, 36.0) - radius_at(32.0)).abs() < 1e-4);
        assert_eq!(row_radius(36.0, 36.0), 0.0);
        assert_eq!(share(24.0), 1.0);
        assert_eq!(share(12.0), 0.5);
        assert_eq!(share(0.0), 0.0);
    }

    #[test]
    fn frost_is_thin_and_gone_by_the_foot() {
        assert!((frost(0.0) - 0.46).abs() < 1e-6);
        assert!((frost(0.36) - 0.3).abs() < 1e-6);
        assert!((frost(0.57) - 0.15).abs() < 1e-6);
        assert_eq!(frost(0.78), 0.0);
        assert_eq!(frost(1.0), 0.0);
    }

    fn grey(p: u32) -> i32 {
        (p & 0xff) as i32
    }

    #[test]
    fn a_sharp_line_dissolves_at_the_top_and_stays_sharp_at_the_foot() {
        let w = 720;
        let n = rows();
        // white columns 40 wide every 80 on black
        let src: Vec<u32> = (0..w * n).map(|k| if (k % w) / 40 % 2 == 0 { 0xffff_ffff } else { 0xff00_0000 }).collect();
        let mut dst = vec![0; w * n];
        assert_eq!(Glass::new().draw(&src, &mut dst, w, 96.0, None), n);
        // at the top the stripes are one grey
        assert!((grey(dst[5 * w + 340]) - grey(dst[5 * w + 380])).abs() < 24, "{} {}", grey(dst[5 * w + 340]), grey(dst[5 * w + 380]));
        // at the foot they are as they were
        let foot = (n - 1) * w;
        assert!(grey(dst[foot + 20]) > 240 && grey(dst[foot + 60]) < 15);
    }

    #[test]
    fn a_flat_ground_stays_the_ground_to_its_edges() {
        // like a backdrop filter the blur reads only the strip, its edges held: no dark rim
        // at the top or the sides, and a grey keeps its colour
        let w = 720;
        let n = rows();
        for ground in [0xffe0_dfd8u32, 0xff1f_1d1c, 0xff80_8080] {
            let src = vec![ground; w * n];
            let mut dst = vec![0; w * n];
            Glass::new().draw(&src, &mut dst, w, 96.0, None);
            for &p in [dst[0], dst[w - 1], dst[(n / 2) * w + 360], dst[n * w - 1]].iter() {
                for s in [16, 8, 0] {
                    let (a, b) = ((p >> s) & 0xff, (ground >> s) & 0xff);
                    assert!((a as i32 - b as i32).abs() <= 2, "{p:08x} for {ground:08x}");
                }
            }
        }
    }

    /// One tone under the edge (Home at rest, search, a pull's field below the bar) is that
    /// tone exactly, every pixel: blurred it moved a level and showed a faint step at the
    /// edge's foot (diag-look look-2).
    #[test]
    fn a_plain_strip_is_left_exactly_as_it_is() {
        let w = 720;
        for (ground, scroll) in [(0xffe0_dfd8u32, 0.0f32), (0xff1f_1d1c, 0.0), (0xffe0_dfd8, 40.0)] {
            let src = vec![ground; w * rows()];
            let mut dst = vec![0; w * rows()];
            let n = Glass::new().draw(&src, &mut dst, w, scroll, None);
            assert!(dst[..n * w].iter().all(|&p| p == ground), "{ground:08x}");
        }
        assert!(plain(&[]) && plain(&[5; 37]) && !plain(&[5, 5, 5, 5, 5, 5, 5, 5, 5, 6]));
        // frost still lays its tone once Home has scrolled
        let src = vec![0xffff_ffffu32; w * rows()];
        let mut dst = vec![0; w * rows()];
        Glass::new().draw(&src, &mut dst, w, 96.0, Some(0xff00_0000));
        assert!(grey(dst[0]) < 200);
    }

    #[test]
    fn at_rest_it_is_the_status_bars_height_and_already_blurs() {
        // round 27: never faded; a Home that scrolls by less than 24 is blurred at once
        let w = 720;
        let src: Vec<u32> = (0..w * rows()).map(|k| if (k % w) / 40 % 2 == 0 { 0xffff_ffff } else { 0xff00_0000 }).collect();
        let mut dst = vec![0; w * rows()];
        let drawn = Glass::new().draw(&src, &mut dst, w, 4.0, None);
        assert_eq!(drawn, rows_at(4.0));
        assert!((grey(dst[4 * w + 340]) - grey(dst[4 * w + 380])).abs() < 40);
        // nothing below its height is touched
        assert_eq!(dst[drawn * w], 0);
    }

    #[test]
    fn frost_lays_the_ground_thinly_once_home_has_scrolled() {
        let w = 720;
        let white = vec![0xffff_ffffu32; w * rows()];
        let mut dst = vec![0; w * rows()];
        Glass::new().draw(&white, &mut dst, w, 96.0, Some(0xff00_0000));
        // 0.46 of black over white at the top, nothing at the foot
        assert!((grey(dst[0]) - 138).abs() <= 3, "{}", grey(dst[0]));
        assert_eq!(grey(dst[(rows() - 1) * w]), 255);
        // at rest the tone is not there yet (os/shell.js: the tone's opacity is `grown`)
        Glass::new().draw(&white, &mut dst, w, 0.0, Some(0xff00_0000));
        assert_eq!(grey(dst[0]), 255);
    }

    #[test]
    fn colour_is_stronger_under_the_bar() {
        let w = 720;
        let n = rows();
        // (one speck in a corner: a strip of one tone alone is left as it is, round 4)
        let mut src = vec![0xffc0_8080u32; w * n];
        src[w * n - 1] = 0xffc0_8081;
        let mut dst = vec![0; w * n];
        Glass::new().draw(&src, &mut dst, w, 96.0, None);
        let p = dst[10 * w + 360];
        let (r, g) = ((p >> 16) & 0xff, (p >> 8) & 0xff);
        // round 30's saturation, 1.1: luminance about 0x8d, red 0x8d + 1.1 × (0xc0 − 0x8d),
        // green 0x8d − 1.1 × (0x8d − 0x80)
        assert!(r > 0xc2 && g < 0x80, "{p:08x}");
        // and next to none at the foot
        let foot = dst[(n - 1) * w + 360];
        assert!(((foot >> 16) & 0xff) >= 0xbf && ((foot >> 8) & 0xff) <= 0x81, "{foot:08x}");
    }

    /// Reference implementation using full-strip `sums(..., 0)` and per-pixel `crate::mix` frost.
    fn reference_draw(src: &[u32], dst: &mut [u32], w: usize, scroll: f32, tint: Option<Color>) -> usize {
        let mut glass = Glass::new();
        let n = rows_at(scroll).min(src.len() / w.max(1)).min(dst.len() / w.max(1));
        if n == 0 || w < QUARTER {
            return 0;
        }
        let h = height(scroll);
        if plain(&src[..n * w]) {
            dst[..n * w].copy_from_slice(&src[..n * w]);
        } else {
            glass.shrink(src, w, n);
            glass.blur(w / QUARTER, n.div_ceil(QUARTER));
            glass.saturate();
            // Reference compose with full-strip SAT (top = 0).
            let (qw, qh) = (w / QUARTER, n.div_ceil(QUARTER));
            const TOWARD: [u32; QUARTER] = [160, 224, 32, 96];
            for p in glass.packed.iter_mut() {
                p.resize(qw, 0);
            }
            let layers = soft_edge::LAYERS;
            glass.sums(src, w, n, 0);
            glass.fine.resize(w, 0);
            let shift = 4 + 8;
            for y in 0..n {
                let line = y * w;
                let t = (y as f32 + 0.5) / SCALE / h.max(1.0);
                let weight = |l: &soft_edge::Layer| -> u32 {
                    let a = if t <= l.solid_to { 1.0 } else if t >= l.gone_at { 0.0 } else { (l.gone_at - t) / (l.gone_at - l.solid_to) };
                    (a * 256.0).round() as u32
                };
                let a = [weight(&layers[0]), weight(&layers[1]), weight(&layers[2]), weight(&layers[3])];
                if a == [0; 4] {
                    dst[line..line + w].copy_from_slice(&src[line..line + w]);
                    continue;
                }
                let from = (0..4).rev().find(|&k| a[k] >= 256).unwrap_or(0);
                if from == 0 && a[0] > 0 {
                    glass.fine_row(w, n, 0, y, layers[0].blur * SCALE);
                }
                let fy = ((y as f32 + 0.5) / QUARTER as f32 - 0.5).max(0.0);
                let j0 = (fy as usize).min(qh - 1);
                let j1 = (j0 + 1).min(qh - 1);
                let wy = ((fy - j0 as f32) * 256.0) as u32;
                for k in 1..4 {
                    if k < from || a[k] == 0 {
                        continue;
                    }
                    let [pr, pg, pb] = &glass.levels[k - 1];
                    let (ja, jb) = (j0 * qw, j1 * qw);
                    let between = |p: &[u32], i: usize| ((p[ja + i] * (256 - wy) + p[jb + i] * wy + (1 << (shift - 1))) >> shift).min(255);
                    for (i, out) in glass.packed[k - 1].iter_mut().enumerate() {
                        *out = (between(pr, i) << 16) | (between(pg, i) << 8) | between(pb, i);
                    }
                }
                let fine = &glass.fine;
                let packed = &glass.packed;
                let (row_out, row_in) = (&mut dst[line..line + qw * QUARTER], &src[line..line + qw * QUARTER]);
                for (i, (outs, sharps)) in row_out.chunks_exact_mut(QUARTER).zip(row_in.chunks_exact(QUARTER)).enumerate() {
                    let (before, after) = (i.saturating_sub(1), (i + 1).min(qw - 1));
                    for d in 0..QUARTER {
                        let (pa, pb) = if d < QUARTER / 2 { (before, i) } else { (i, after) };
                        let mut px = if from == 0 {
                            let sharp = sharps[d] & 0x00ff_ffff;
                            if a[0] > 0 { lerp(sharp, fine[i * QUARTER + d], a[0].min(256)) } else { sharp }
                        } else {
                            0
                        };
                        for k in from.max(1)..4 {
                            if a[k] == 0 {
                                continue;
                            }
                            let up = lerp(packed[k - 1][pa], packed[k - 1][pb], TOWARD[d]);
                            px = if a[k] >= 256 { up } else { lerp(px, up, a[k]) };
                        }
                        outs[d] = 0xff00_0000 | px;
                    }
                }
                dst[line + qw * QUARTER..line + w].copy_from_slice(&src[line + qw * QUARTER..line + w]);
            }
        }
        if let Some(c) = tint {
            let fade = grown(scroll);
            for y in 0..n {
                let a = fade * frost((y as f32 + 0.5) / n as f32);
                if a <= 0.0 {
                    continue;
                }
                for p in &mut dst[y * w..(y + 1) * w] {
                    *p = crate::mix(*p, c | 0xff00_0000, a);
                }
            }
        }
        n
    }

    /// Partial-strip SAT (`from == 0` rows only) and hoisted frost `mix_w` must be pixel-exact
    /// with the full-strip SAT + per-pixel `crate::mix` reference across scroll heights and tints.
    #[test]
    fn partial_sat_and_hoisted_frost_match_reference_pixel_exact() {
        let mut glass = Glass::new();
        for &(w, scroll, tint) in &[
            (720, 0.0, None),
            (720, 12.0, None),
            (720, 96.0, None),
            (720, 96.0, Some(0xffe0_dfd8)),
            (720, 14.0, Some(0xff1f_1d1c)),
            (131, 96.0, Some(0xff80_40c0)),
        ] {
            let n = rows();
            let src: Vec<u32> = (0..w * n)
                .map(|k| 0xff00_0000 | ((k as u32).wrapping_mul(2654435761) >> 8))
                .collect();
            let mut got = vec![0xdead_beef; w * n];
            let mut want = vec![0xdead_beef; w * n];
            let n_got = glass.draw(&src, &mut got, w, scroll, tint);
            let n_want = reference_draw(&src, &mut want, w, scroll, tint);
            assert_eq!(n_got, n_want, "rows w={w} scroll={scroll}");
            assert!(got == want, "pixel mismatch w={w} scroll={scroll} tint={tint:?}");
        }
    }
}

#[cfg(test)]
mod bench {
    use super::*;

    /// `cargo test -p violet --release -- --ignored --nocapture how_long_the_glass_takes`
    #[test]
    #[ignore]
    fn how_long_the_glass_takes() {
        let w = 720;
        let src: Vec<u32> = (0..w * rows()).map(|k| 0xff00_0000 | (k as u32).wrapping_mul(2654435761) >> 8).collect();
        let mut dst = vec![0; w * rows()];
        let mut glass = Glass::new();
        for (label, scroll, tint) in [("whole height, glass", 96.0, None), ("whole height, frost", 96.0, Some(0xffe0_dfd8)), ("at rest", 0.0, None)] {
            let t0 = std::time::Instant::now();
            for _ in 0..200 {
                glass.draw(&src, &mut dst, w, scroll, tint);
            }
            println!("the glass, {label}: {:.3} ms", t0.elapsed().as_secs_f64() * 1000.0 / 200.0);
        }
        // its parts, at the whole height
        let (n, qw) = (rows(), w / QUARTER);
        let each = |label: &str, f: &mut dyn FnMut()| {
            let t0 = std::time::Instant::now();
            for _ in 0..200 {
                f();
            }
            println!("  {label}: {:.3} ms", t0.elapsed().as_secs_f64() * 1000.0 / 200.0);
        };
        each("reduced to a quarter", &mut || glass.shrink(&src, w, n));
        each("blurred", &mut || glass.blur(qw, n.div_ceil(QUARTER)));
        each("coloured", &mut || glass.saturate());
        each("enlarged and mixed", &mut || glass.compose(&src, &mut dst, w, n, 80.0));
    }
}
