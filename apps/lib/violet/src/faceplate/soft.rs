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
    /// 4-row-packed horizontal box scratch buffers for NEON `across_4rows`.
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    pad4: Vec<[u32; 4]>,
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    out4: Vec<[u32; 4]>,
    /// One row of a blur between two of its rows, its colours packed as a pixel's; for the
    /// two pictures a row mixes.
    packed: [Vec<u32>; 3],
    /// The sums of the sharp strip from the top-left (one plane a colour, a row and a column of
    /// zeros first), over the rows where the blur is smaller than the small picture can hold.
    sat: [Vec<u32>; 3],
    /// Rolling column sums `(R << 16) | B` and `G` for the fine box pass (L1-resident).
    col0_rb: Vec<u32>,
    col0_g: Vec<u32>,
    col1_rb: Vec<u32>,
    col1_g: Vec<u32>,
    /// Interior rolling box sums staged for vectorized reciprocal averaging.
    roll0_rb: Vec<u32>,
    roll0_g: Vec<u32>,
    roll1_rb: Vec<u32>,
    roll1_g: Vec<u32>,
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
            if let Some(c) = tint {
                let first = src[0];
                let fade = grown(scroll);
                let solid = c | 0xff00_0000;
                for y in 0..n {
                    let wt = frost_weight(fade, y, n);
                    let px = if wt == 0 { first } else { crate::canvas::mix_w(first, solid, wt) };
                    crate::canvas::fill_u32(&mut dst[y * w..(y + 1) * w], px);
                }
            } else {
                crate::canvas::copy_u32(&mut dst[..n * w], &src[..n * w]);
            }
            return n;
        }
        self.shrink(src, w, n);
        self.blur(w / QUARTER, n.div_ceil(QUARTER));
        self.saturate();
        let tint_fade = tint.map(|c| (c | 0xff00_0000, grown(scroll)));
        self.compose_with_tint(src, dst, w, n, h, tint_fade);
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
            let [pr, pg, pb] = &mut self.planes;
            let dst_base = j * qw;
            for dy in 0..QUARTER {
                // the last small row may reach past the strip: its last row stands in
                let row = (j * QUARTER + dy).min(n - 1) * w;
                let src_row = &src[row..row + qw * QUARTER];
                let mut r_row = &mut pr[dst_base..dst_base + qw];
                let mut g_row = &mut pg[dst_base..dst_base + qw];
                let mut b_row = &mut pb[dst_base..dst_base + qw];
                for ((r_out, (g_out, b_out)), chunk) in r_row
                    .iter_mut()
                    .zip(g_row.iter_mut().zip(b_row.iter_mut()))
                    .zip(src_row.chunks_exact(QUARTER))
                {
                    let (mut rb, mut g) = (0u32, 0u32);
                    for &p in chunk {
                        rb += p & 0x00ff_00ff;
                        g += (p >> 8) & 0xff;
                    }
                    *r_out += rb >> 16;
                    *g_out += g;
                    *b_out += rb & 0xffff;
                }
                let _ = (&mut r_row, &mut g_row, &mut b_row);
            }
        }
    }

    /// Each blur of `LEVELS` over the one before, its passes of the box each way over the
    /// small picture, its edges held beyond it.
    fn blur(&mut self, qw: usize, qh: usize) {
        #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
        let Glass { planes, levels, tmp, line, sums, pad4, out4, .. } = self;
        #[cfg(not(all(target_arch = "aarch64", target_feature = "neon")))]
        let Glass { planes, levels, tmp, line, sums, .. } = self;
        levels.resize_with(LEVELS.len(), Default::default);
        tmp.resize(qw * qh, 0);
        for (k, &(r, passes)) in LEVELS.iter().enumerate() {
            let (done, rest) = levels.split_at_mut(k);
            let level = &mut rest[0];
            let need_pad = qw + 2 * (r + 1);
            if line.len() < need_pad {
                line.resize(need_pad, 0);
            }
            for c in 0..3 {
                let from = if k == 0 { &planes[c] } else { &done[k - 1][c] };
                let plane = &mut level[c];
                plane.clear();
                plane.extend_from_slice(&from[..qw * qh]);
                #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
                {
                    let aligned = qh & !3;
                    for j in (0..aligned).step_by(4) {
                        across_4rows_neon(&mut plane[j * qw..(j + 4) * qw], qw, r, passes, pad4, out4);
                    }
                    for j in aligned..qh {
                        let row = &mut plane[j * qw..(j + 1) * qw];
                        for _ in 0..passes {
                            across(row, line, r);
                        }
                    }
                }
                #[cfg(not(all(target_arch = "aarch64", target_feature = "neon")))]
                for j in 0..qh {
                    let row = &mut plane[j * qw..(j + 1) * qw];
                    for _ in 0..passes {
                        across(row, line, r);
                    }
                }
                for _ in 0..passes {
                    down(plane, &mut tmp[..qw * qh], sums, qw, qh, r);
                    std::mem::swap(plane, tmp);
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
    #[cfg(test)]
    fn compose(&mut self, src: &[u32], dst: &mut [u32], w: usize, n: usize, h: f32) {
        self.compose_with_tint(src, dst, w, n, h, None);
    }

    fn compose_with_tint(&mut self, src: &[u32], dst: &mut [u32], w: usize, n: usize, h: f32, tint: Option<(u32, f32)>) {
        let (qw, qh) = (w / QUARTER, n.div_ceil(QUARTER));
        let layers = soft_edge::LAYERS;
        let fine_sigma = layers[0].blur * SCALE;
        let fine_pad = box_half(fine_sigma.max(0.0)).ceil() as usize;
        for p in self.packed.iter_mut() {
            p.resize(qw, 0);
        }
        let mut sat_top: Option<usize> = None;
        let mut fine_win: Option<(usize, usize, usize, usize, usize)> = None;
        let fine_half = box_half(fine_sigma.max(0.0));
        let fine_b0 = fine_half.floor() as usize;
        let fine_b1 = fine_b0 + 1;
        let fine_t = ((fine_half - fine_b0 as f32) * 256.0) as u32;
        let use_rolling = fine_b1 <= 7;
        self.fine.resize(w, 0);
        // a small pixel holds 16 pixels' sum and the weight between two rows is in 256ths
        let tail = w - qw * QUARTER;
        for y in 0..n {
            let line = y * w;
            let t = (y as f32 + 0.5) / SCALE / h.max(1.0);
            let weight = |l: &soft_edge::Layer| -> u32 {
                let a = if t <= l.solid_to { 1.0 } else if t >= l.gone_at { 0.0 } else { (l.gone_at - t) / (l.gone_at - l.solid_to) };
                (a * 256.0).round() as u32
            };
            let a = [weight(&layers[0]), weight(&layers[1]), weight(&layers[2]), weight(&layers[3])];
            let wt = tint.map_or(0, |(_, fade)| frost_weight(fade, y, n));
            if a == [0; 4] {
                if let (Some((solid, _)), true) = (tint, wt > 0) {
                    crate::canvas::copy_u32(&mut dst[line..line + w], &src[line..line + w]);
                    crate::canvas::blend_slice_w(&mut dst[line..line + w], solid, wt);
                } else {
                    crate::canvas::copy_u32(&mut dst[line..line + w], &src[line..line + w]);
                }
                continue;
            }
            // the strongest layer that covers the row whole: nothing under it is seen
            let from = (0..4).rev().find(|&k| a[k] >= 256).unwrap_or(0);
            if from == 0 && a[0] > 0 {
                if use_rolling {
                    fine_win = Some(self.fine_row_rolling(src, w, n, fine_win, fine_pad, y, fine_b0, fine_b1, fine_t));
                } else {
                    let top = *sat_top.get_or_insert_with(|| {
                        let top = y.saturating_sub(fine_pad);
                        self.sums(src, w, n, top);
                        top
                    });
                    self.fine_row(w, n, top, y, fine_sigma);
                }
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
                pack_vertical_row(pr, pg, pb, j0 * qw, j1 * qw, wy, &mut self.packed[k - 1][..qw]);
            }
            let (row_out, row_in) = (&mut dst[line..line + qw * QUARTER], &src[line..line + qw * QUARTER]);
            let a0 = a[0].min(256);
            match from {
                3 if a[3] >= 256 => {
                    upscale_4x::<false>(&self.packed[2][..qw], row_out, 256);
                }
                2 => {
                    upscale_4x::<false>(&self.packed[1][..qw], row_out, 256);
                    if a[3] > 0 {
                        upscale_4x::<true>(&self.packed[2][..qw], row_out, a[3]);
                    }
                }
                1 => {
                    upscale_4x::<false>(&self.packed[0][..qw], row_out, 256);
                    if a[2] > 0 {
                        upscale_4x::<true>(&self.packed[1][..qw], row_out, a[2]);
                    }
                    if a[3] > 0 {
                        upscale_4x::<true>(&self.packed[2][..qw], row_out, a[3]);
                    }
                }
                _ => {
                    compose_fine_base(row_out, row_in, &self.fine[..qw * QUARTER], from, a0);
                    for k in from.max(1)..4 {
                        if a[k] > 0 {
                            upscale_4x::<true>(&self.packed[k - 1][..qw], row_out, a[k]);
                        }
                    }
                }
            }
            if let (Some((solid, _)), true) = (tint, wt > 0) {
                crate::canvas::blend_slice_w(row_out, solid, wt);
            }
            if tail > 0 {
                let off = line + qw * QUARTER;
                crate::canvas::copy_u32(&mut dst[off..line + w], &src[off..line + w]);
                if let (Some((solid, _)), true) = (tint, wt > 0) {
                    crate::canvas::blend_slice_w(&mut dst[off..line + w], solid, wt);
                }
            }
        }
    }
}

#[inline]
fn pack_vertical_row(pr: &[u32], pg: &[u32], pb: &[u32], ja: usize, jb: usize, wy: u32, out: &mut [u32]) {
    const SHIFT: u32 = 12;
    const HALF: u32 = 1 << (SHIFT - 1);
    let qw = out.len();
    let wy_u = 256 - wy;
    let pra = &pr[ja..ja + qw];
    let prb = &pr[jb..jb + qw];
    let pga = &pg[ja..ja + qw];
    let pgb = &pg[jb..jb + qw];
    let pba = &pb[ja..ja + qw];
    let pbb = &pb[jb..jb + qw];
    for i in 0..qw {
        let r = ((pra[i] * wy_u + prb[i] * wy + HALF) >> SHIFT).min(255);
        let g = ((pga[i] * wy_u + pgb[i] * wy + HALF) >> SHIFT).min(255);
        let b = ((pba[i] * wy_u + pbb[i] * wy + HALF) >> SHIFT).min(255);
        out[i] = (r << 16) | (g << 8) | b;
    }
}

#[inline(always)]
fn add_row_rb_g(row: &[u32], col_rb: &mut [u32], col_g: &mut [u32]) {
    for ((crb, cg), &p) in col_rb.iter_mut().zip(col_g.iter_mut()).zip(row) {
        *crb += p & 0x00ff_00ff;
        *cg += (p >> 8) & 0xff;
    }
}

#[inline(always)]
fn sub_row_rb_g(row: &[u32], col_rb: &mut [u32], col_g: &mut [u32]) {
    for ((crb, cg), &p) in col_rb.iter_mut().zip(col_g.iter_mut()).zip(row) {
        *crb -= p & 0x00ff_00ff;
        *cg -= (p >> 8) & 0xff;
    }
}

#[inline(always)]
fn step_row_rb_g(add: &[u32], sub: &[u32], col_rb: &mut [u32], col_g: &mut [u32]) {
    for (((crb, cg), &pa), &ps) in col_rb.iter_mut().zip(col_g.iter_mut()).zip(add).zip(sub) {
        *crb = crb.wrapping_sub(ps & 0x00ff_00ff).wrapping_add(pa & 0x00ff_00ff);
        *cg = cg.wrapping_sub((ps >> 8) & 0xff).wrapping_add((pa >> 8) & 0xff);
    }
}

fn update_col_window(src: &[u32], w: usize, old0: usize, old1: usize, new0: usize, new1: usize, col_rb: &mut [u32], col_g: &mut [u32]) {
    let mut c0 = old0;
    let mut c1 = old1;
    while c0 < new0 && c1 < new1 {
        step_row_rb_g(&src[c1 * w..(c1 + 1) * w], &src[c0 * w..(c0 + 1) * w], col_rb, col_g);
        c0 += 1;
        c1 += 1;
    }
    while c1 < new1 {
        add_row_rb_g(&src[c1 * w..(c1 + 1) * w], col_rb, col_g);
        c1 += 1;
    }
    while c0 < new0 {
        sub_row_rb_g(&src[c0 * w..(c0 + 1) * w], col_rb, col_g);
        c0 += 1;
    }
}

/// Vectorizable 32-bit reciprocal averaging for `fine_row_rolling` when `t == 0`.
fn fine_pass_1(dst: &mut [u32], s0rb: &[u32], s0g: &[u32], h0: u32, inv0: u32) {
    let n = dst.len().min(s0rb.len()).min(s0g.len());
    for i in 0..n {
        let rb = s0rb[i];
        let g = ((s0g[i] + h0) * inv0) >> BOX_RECIP_SHIFT;
        let r = ((rb >> 16) + h0) * inv0 >> BOX_RECIP_SHIFT;
        let b = ((rb & 0xffff) + h0) * inv0 >> BOX_RECIP_SHIFT;
        dst[i] = 0xff00_0000 | (r << 16) | (g << 8) | b;
    }
}

/// Vectorizable 32-bit reciprocal averaging + box lerp for `fine_row_rolling` when `t != 0`.
#[allow(clippy::too_many_arguments)]
fn fine_pass_2(dst: &mut [u32], s0rb: &[u32], s0g: &[u32], s1rb: &[u32], s1g: &[u32], h0: u32, inv0: u32, h1: u32, inv1: u32, t: u32) {
    let n = dst.len().min(s0rb.len()).min(s0g.len()).min(s1rb.len()).min(s1g.len());
    let u = 256 - t;
    for i in 0..n {
        let rb0 = s0rb[i];
        let a_r = (((rb0 >> 16) + h0) * inv0) >> BOX_RECIP_SHIFT;
        let a_g = ((s0g[i] + h0) * inv0) >> BOX_RECIP_SHIFT;
        let a_b = (((rb0 & 0xffff) + h0) * inv0) >> BOX_RECIP_SHIFT;

        let rb1 = s1rb[i];
        let b_r = (((rb1 >> 16) + h1) * inv1) >> BOX_RECIP_SHIFT;
        let b_g = ((s1g[i] + h1) * inv1) >> BOX_RECIP_SHIFT;
        let b_b = (((rb1 & 0xffff) + h1) * inv1) >> BOX_RECIP_SHIFT;

        let r = (a_r * u + b_r * t) >> 8;
        let g = (a_g * u + b_g * t) >> 8;
        let b = (a_b * u + b_b * t) >> 8;
        dst[i] = 0xff00_0000 | (r << 16) | (g << 8) | b;
    }
}

#[inline(always)]
fn unpack_avg_count(rb_sum: u32, g_sum: u32, count: u32) -> u32 {
    let r = div_round_count(rb_sum >> 16, count);
    let g = div_round_count(g_sum, count);
    let b = div_round_count(rb_sum & 0xffff, count);
    (r << 16) | (g << 8) | b
}

impl Glass {
    #[allow(clippy::too_many_arguments)]
    fn fine_row_rolling(
        &mut self,
        src: &[u32],
        w: usize,
        n: usize,
        state: Option<(usize, usize, usize, usize, usize)>,
        fine_pad: usize,
        y: usize,
        b0: usize,
        b1: usize,
        t: u32,
    ) -> (usize, usize, usize, usize, usize) {
        let top = state.map_or_else(|| y.saturating_sub(fine_pad), |(top, _, _, _, _)| top);
        let new_y0_0 = y.saturating_sub(b0).max(top);
        let new_y1_0 = (y + b0 + 1).min(n);
        let row_h0 = (new_y1_0 - new_y0_0) as u32;
        if let Some((_, c0a, c1a, c0b, c1b)) = state {
            update_col_window(src, w, c0a, c1a, new_y0_0, new_y1_0, &mut self.col0_rb[..w], &mut self.col0_g[..w]);
            if t != 0 {
                let new_y0_1 = y.saturating_sub(b1).max(top);
                let new_y1_1 = (y + b1 + 1).min(n);
                update_col_window(src, w, c0b, c1b, new_y0_1, new_y1_1, &mut self.col1_rb[..w], &mut self.col1_g[..w]);
            }
        } else {
            self.col0_rb.clear();
            self.col0_rb.resize(w, 0);
            self.col0_g.clear();
            self.col0_g.resize(w, 0);
            update_col_window(src, w, new_y0_0, new_y0_0, new_y0_0, new_y1_0, &mut self.col0_rb[..w], &mut self.col0_g[..w]);
            if t != 0 {
                self.col1_rb.clear();
                self.col1_rb.resize(w, 0);
                self.col1_g.clear();
                self.col1_g.resize(w, 0);
                let new_y0_1 = y.saturating_sub(b1).max(top);
                let new_y1_1 = (y + b1 + 1).min(n);
                update_col_window(src, w, new_y0_1, new_y0_1, new_y0_1, new_y1_1, &mut self.col1_rb[..w], &mut self.col1_g[..w]);
            }
        }
        let (new_y0_1, new_y1_1) = if t != 0 {
            (y.saturating_sub(b1).max(top), (y + b1 + 1).min(n))
        } else {
            (0, 0)
        };
        let row_h1 = (new_y1_1 - new_y0_1) as u32;
        let Glass { col0_rb, col0_g, col1_rb, col1_g, roll0_rb, roll0_g, roll1_rb, roll1_g, fine, .. } = self;
        let col0_rb = &col0_rb[..w];
        let col0_g = &col0_g[..w];
        let sum_slice = |rb: &[u32], g: &[u32], x0: usize, x1: usize| -> (u32, u32) {
            let mut srb = 0u32;
            let mut sg = 0u32;
            for (&a, &b) in rb[x0..x1].iter().zip(&g[x0..x1]) {
                srb += a;
                sg += b;
            }
            (srb, sg)
        };
        if t == 0 {
            let edge_lo = b0.min(w);
            let edge_hi = w.saturating_sub(b0).max(edge_lo);
            for (x, slot) in fine[..edge_lo].iter_mut().enumerate() {
                let (x0, x1) = (x.saturating_sub(b0), (x + b0 + 1).min(w));
                let (srb, sg) = sum_slice(col0_rb, col0_g, x0, x1);
                *slot = 0xff00_0000 | unpack_avg_count(srb, sg, (x1 - x0) as u32 * row_h0);
            }
            if edge_lo < edge_hi {
                let c0 = (2 * b0 + 1) as u32 * row_h0;
                let (mut srb, mut sg) = sum_slice(col0_rb, col0_g, edge_lo - b0, edge_lo + b0 + 1);
                if (c0 as usize) < BOX_RECIPS.len() {
                    let span_len = edge_hi - edge_lo;
                    if roll0_rb.len() < span_len {
                        roll0_rb.resize(span_len, 0);
                        roll0_g.resize(span_len, 0);
                    }
                    roll0_rb[0] = srb;
                    roll0_g[0] = sg;
                    let (sub_rb, add_rb) = (&col0_rb[edge_lo - b0..edge_hi - b0 - 1], &col0_rb[edge_lo + b0 + 1..edge_hi + b0]);
                    let (sub_g, add_g) = (&col0_g[edge_lo - b0..edge_hi - b0 - 1], &col0_g[edge_lo + b0 + 1..edge_hi + b0]);
                    for k in 0..(span_len - 1) {
                        srb = srb.wrapping_sub(sub_rb[k]).wrapping_add(add_rb[k]);
                        sg = sg.wrapping_sub(sub_g[k]).wrapping_add(add_g[k]);
                        roll0_rb[k + 1] = srb;
                        roll0_g[k + 1] = sg;
                    }
                    fine_pass_1(&mut fine[edge_lo..edge_hi], &roll0_rb[..span_len], &roll0_g[..span_len], c0 / 2, BOX_RECIPS[c0 as usize]);
                } else {
                    fine[edge_lo] = 0xff00_0000 | unpack_avg_count(srb, sg, c0);
                    for x in (edge_lo + 1)..edge_hi {
                        srb = srb.wrapping_sub(col0_rb[x - b0 - 1]).wrapping_add(col0_rb[x + b0]);
                        sg = sg.wrapping_sub(col0_g[x - b0 - 1]).wrapping_add(col0_g[x + b0]);
                        fine[x] = 0xff00_0000 | unpack_avg_count(srb, sg, c0);
                    }
                }
            }
            for x in edge_hi..w {
                let (x0, x1) = (x.saturating_sub(b0), (x + b0 + 1).min(w));
                let (srb, sg) = sum_slice(col0_rb, col0_g, x0, x1);
                fine[x] = 0xff00_0000 | unpack_avg_count(srb, sg, (x1 - x0) as u32 * row_h0);
            }
            return (top, new_y0_0, new_y1_0, new_y0_1, new_y1_1);
        }
        let col1_rb = &col1_rb[..w];
        let col1_g = &col1_g[..w];
        let edge_lo = b1.min(w);
        let edge_hi = w.saturating_sub(b1).max(edge_lo);
        let at_slow = |x: usize| -> u32 {
            let (x0_0, x1_0) = (x.saturating_sub(b0), (x + b0 + 1).min(w));
            let (s0rb, s0g) = sum_slice(col0_rb, col0_g, x0_0, x1_0);
            let a = unpack_avg_count(s0rb, s0g, (x1_0 - x0_0) as u32 * row_h0);
            let (x0_1, x1_1) = (x.saturating_sub(b1), (x + b1 + 1).min(w));
            let (s1rb, s1g) = sum_slice(col1_rb, col1_g, x0_1, x1_1);
            let b = unpack_avg_count(s1rb, s1g, (x1_1 - x0_1) as u32 * row_h1);
            0xff00_0000 | lerp(a, b, t)
        };
        for (x, slot) in fine[..edge_lo].iter_mut().enumerate() {
            *slot = at_slow(x);
        }
        if edge_lo < edge_hi {
            let c0 = (2 * b0 + 1) as u32 * row_h0;
            let c1 = (2 * b1 + 1) as u32 * row_h1;
            let (s0rb, s0g) = sum_slice(col0_rb, col0_g, edge_lo - b0, edge_lo + b0 + 1);
            let (s1rb, s1g) = sum_slice(col1_rb, col1_g, edge_lo - b1, edge_lo + b1 + 1);
            if (c0 as usize) < BOX_RECIPS.len() && (c1 as usize) < BOX_RECIPS.len() {
                let span_len = edge_hi - edge_lo;
                if roll0_rb.len() < span_len {
                    roll0_rb.resize(span_len, 0);
                    roll0_g.resize(span_len, 0);
                    roll1_rb.resize(span_len, 0);
                    roll1_g.resize(span_len, 0);
                }
                roll0_rb[0] = s0rb;
                roll0_g[0] = s0g;
                roll1_rb[0] = s1rb;
                roll1_g[0] = s1g;
                let (sub0_rb, add0_rb) = (&col0_rb[edge_lo - b0..edge_hi - b0 - 1], &col0_rb[edge_lo + b0 + 1..edge_hi + b0]);
                let (sub0_g, add0_g) = (&col0_g[edge_lo - b0..edge_hi - b0 - 1], &col0_g[edge_lo + b0 + 1..edge_hi + b0]);
                let (sub1_rb, add1_rb) = (&col1_rb[edge_lo - b1..edge_hi - b1 - 1], &col1_rb[edge_lo + b1 + 1..edge_hi + b1]);
                let (sub1_g, add1_g) = (&col1_g[edge_lo - b1..edge_hi - b1 - 1], &col1_g[edge_lo + b1 + 1..edge_hi + b1]);
                #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
                roll_prefix_2_neon(
                    s0rb, sub0_rb, add0_rb, &mut roll0_rb[..span_len],
                    s0g, sub0_g, add0_g, &mut roll0_g[..span_len],
                    s1rb, sub1_rb, add1_rb, &mut roll1_rb[..span_len],
                    s1g, sub1_g, add1_g, &mut roll1_g[..span_len],
                );
                #[cfg(not(all(target_arch = "aarch64", target_feature = "neon")))]
                {
                    let (mut s0rb, mut s0g, mut s1rb, mut s1g) = (s0rb, s0g, s1rb, s1g);
                    for k in 0..(span_len - 1) {
                        s0rb = s0rb.wrapping_sub(sub0_rb[k]).wrapping_add(add0_rb[k]);
                        s0g = s0g.wrapping_sub(sub0_g[k]).wrapping_add(add0_g[k]);
                        s1rb = s1rb.wrapping_sub(sub1_rb[k]).wrapping_add(add1_rb[k]);
                        s1g = s1g.wrapping_sub(sub1_g[k]).wrapping_add(add1_g[k]);
                        roll0_rb[k + 1] = s0rb;
                        roll0_g[k + 1] = s0g;
                        roll1_rb[k + 1] = s1rb;
                        roll1_g[k + 1] = s1g;
                    }
                }
                fine_pass_2(
                    &mut fine[edge_lo..edge_hi],
                    &roll0_rb[..span_len],
                    &roll0_g[..span_len],
                    &roll1_rb[..span_len],
                    &roll1_g[..span_len],
                    c0 / 2,
                    BOX_RECIPS[c0 as usize],
                    c1 / 2,
                    BOX_RECIPS[c1 as usize],
                    t,
                );
            } else {
                for (i, slot) in fine[edge_lo..edge_hi].iter_mut().enumerate() {
                    *slot = at_slow(edge_lo + i);
                }
            }
        }
        for x in edge_hi..w {
            fine[x] = at_slow(x);
        }
        (top, new_y0_0, new_y1_0, new_y0_1, new_y1_1)
    }
}

fn compose_fine_base(row_out: &mut [u32], row_in: &[u32], fine: &[u32], from: usize, a0: u32) {
    if from != 0 {
        return;
    }
    if a0 >= 256 {
        crate::canvas::copy_u32(row_out, fine);
    } else if a0 == 0 {
        for (dst, &s) in row_out.iter_mut().zip(row_in) {
            *dst = 0xff00_0000 | (s & 0x00ff_ffff);
        }
    } else {
        let u = 256 - a0;
        for ((dst, &s), &f) in row_out.iter_mut().zip(row_in).zip(fine) {
            let arb = s & 0x00ff_00ff;
            let brb = f & 0x00ff_00ff;
            let ag = s & 0x0000_ff00;
            let bg = f & 0x0000_ff00;
            let rb = ((arb * u + brb * a0) >> 8) & 0x00ff_00ff;
            let g = ((ag * u + bg * a0) >> 8) & 0x0000_ff00;
            *dst = 0xff00_0000 | rb | g;
        }
    }
}

/// 4x horizontal bilinear upscale (`TOWARD = [160, 224, 32, 96]`), optionally blended over `out`
/// with `alpha` (`0..=256`). Interior 4-quad batches auto-vectorize across 16 pixels on Arm NEON.
fn upscale_4x<const BLEND: bool>(p: &[u32], out: &mut [u32], alpha: u32) {
    let qw = p.len();
    if qw == 0 || out.len() < qw * QUARTER {
        return;
    }
    let write_quad = |outs: &mut [u32], l: u32, c: u32, r: u32| {
        let qs = [lerp(l, c, 160), lerp(l, c, 224), lerp(c, r, 32), lerp(c, r, 96)];
        for (dst, up) in outs.iter_mut().zip(qs) {
            let px = if BLEND { lerp(*dst, up, alpha) } else { up };
            *dst = 0xff00_0000 | px;
        }
    };
    write_quad(&mut out[..QUARTER], p[0], p[0], p[1.min(qw - 1)]);
    if qw > 2 {
        const U: [u32; 16] = [96, 32, 224, 160, 96, 32, 224, 160, 96, 32, 224, 160, 96, 32, 224, 160];
        const T: [u32; 16] = [160, 224, 32, 96, 160, 224, 32, 96, 160, 224, 32, 96, 160, 224, 32, 96];
        let u_a = 256 - alpha;
        let mut i = 1usize;
        while i + 3 < qw - 1 {
            let (p0, p1, p2, p3, p4, p5) = (p[i - 1], p[i], p[i + 1], p[i + 2], p[i + 3], p[i + 4]);
            let la = [p0, p0, p1, p1, p1, p1, p2, p2, p2, p2, p3, p3, p3, p3, p4, p4];
            let rb = [p1, p1, p2, p2, p2, p2, p3, p3, p3, p3, p4, p4, p4, p4, p5, p5];
            let dst = &mut out[i * QUARTER..i * QUARTER + 16];
            for k in 0..16 {
                let (a, b) = (la[k], rb[k]);
                let ups_rb = (((a & 0x00ff_00ff) * U[k] + (b & 0x00ff_00ff) * T[k]) >> 8) & 0x00ff_00ff;
                let ups_g = (((a & 0x0000_ff00) * U[k] + (b & 0x0000_ff00) * T[k]) >> 8) & 0x0000_ff00;
                if BLEND {
                    let cur = dst[k];
                    let fin_rb = (((cur & 0x00ff_00ff) * u_a + ups_rb * alpha) >> 8) & 0x00ff_00ff;
                    let fin_g = (((cur & 0x0000_ff00) * u_a + ups_g * alpha) >> 8) & 0x0000_ff00;
                    dst[k] = 0xff00_0000 | fin_rb | fin_g;
                } else {
                    dst[k] = 0xff00_0000 | ups_rb | ups_g;
                }
            }
            i += 4;
        }
        while i < qw - 1 {
            write_quad(&mut out[i * QUARTER..i * QUARTER + QUARTER], p[i - 1], p[i], p[i + 1]);
            i += 1;
        }
    }
    if qw > 1 {
        let last = qw - 1;
        write_quad(&mut out[last * QUARTER..], p[last - 1], p[last], p[last]);
    }
}

/// Frost overlay blend weight (in 0..=256) for row `y` of an `n`-row strip.
#[inline(always)]
fn frost_weight(fade: f32, y: usize, n: usize) -> u32 {
    let a = fade * frost((y as f32 + 0.5) / n as f32);
    if a <= 0.0 { 0 } else { (a.clamp(0.0, 1.0) * 256.0) as u32 }
}

/// Exact 23-bit fixed-point reciprocal table for `(n + d/2) / d` (1 <= d <= 128), keeping
/// `(sum + d/2) * BOX_RECIPS[d]` strictly within 31 bits (`<= 0x7fc0_73c6`).
const BOX_RECIP_SHIFT: u32 = 23;
const fn box_recips() -> [u32; 129] {
    let mut t = [0u32; 129];
    let mut d = 1usize;
    while d <= 128 {
        t[d] = (((1u64 << BOX_RECIP_SHIFT) + d as u64 - 1) / d as u64) as u32;
        d += 1;
    }
    t
}
static BOX_RECIPS: [u32; 129] = box_recips();

#[inline(always)]
fn div_round_count(sum: u32, count: u32) -> u32 {
    let num = sum + count / 2;
    if (count as usize) < BOX_RECIPS.len() {
        (num * BOX_RECIPS[count as usize]) >> BOX_RECIP_SHIFT
    } else {
        num / count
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
        let b1 = b0 + 1;
        let t = ((half - b0 as f32) * 256.0) as u32;
        let stride = w + 1;
        let Glass { sat: [sr, sg, sb], fine, .. } = self;
        let (y0_0, y1_0) = (y.saturating_sub(b0).max(top) - top, (y + b0 + 1).min(n) - top);
        let (r0a, r0b) = (y0_0 * stride, y1_0 * stride);
        let row_h0 = (y1_0 - y0_0) as u32;
        if t == 0 {
            for (x, slot) in fine[..w].iter_mut().enumerate() {
                let (x0, x1) = (x.saturating_sub(b0), (x + b0 + 1).min(w));
                let count = (x1 - x0) as u32 * row_h0;
                let r = div_round_count(sr[r0b + x1] + sr[r0a + x0] - sr[r0a + x1] - sr[r0b + x0], count);
                let g = div_round_count(sg[r0b + x1] + sg[r0a + x0] - sg[r0a + x1] - sg[r0b + x0], count);
                let b = div_round_count(sb[r0b + x1] + sb[r0a + x0] - sb[r0a + x1] - sb[r0b + x0], count);
                *slot = 0xff00_0000 | (r << 16) | (g << 8) | b;
            }
            return;
        }
        let (y0_1, y1_1) = (y.saturating_sub(b1).max(top) - top, (y + b1 + 1).min(n) - top);
        let (r1a, r1b) = (y0_1 * stride, y1_1 * stride);
        let row_h1 = (y1_1 - y0_1) as u32;
        let edge_lo = b1.min(w);
        let edge_hi = w.saturating_sub(b1).max(edge_lo);
        let at = |x: usize| -> u32 {
            let (x0_0, x1_0) = (x.saturating_sub(b0), (x + b0 + 1).min(w));
            let c0 = (x1_0 - x0_0) as u32 * row_h0;
            let a_r = div_round_count(sr[r0b + x1_0] + sr[r0a + x0_0] - sr[r0a + x1_0] - sr[r0b + x0_0], c0);
            let a_g = div_round_count(sg[r0b + x1_0] + sg[r0a + x0_0] - sg[r0a + x1_0] - sg[r0b + x0_0], c0);
            let a_b = div_round_count(sb[r0b + x1_0] + sb[r0a + x0_0] - sb[r0a + x1_0] - sb[r0b + x0_0], c0);
            let a = (a_r << 16) | (a_g << 8) | a_b;
            let (x0_1, x1_1) = (x.saturating_sub(b1), (x + b1 + 1).min(w));
            let c1 = (x1_1 - x0_1) as u32 * row_h1;
            let b_r = div_round_count(sr[r1b + x1_1] + sr[r1a + x0_1] - sr[r1a + x1_1] - sr[r1b + x0_1], c1);
            let b_g = div_round_count(sg[r1b + x1_1] + sg[r1a + x0_1] - sg[r1a + x1_1] - sg[r1b + x0_1], c1);
            let b_b = div_round_count(sb[r1b + x1_1] + sb[r1a + x0_1] - sb[r1a + x1_1] - sb[r1b + x0_1], c1);
            let b = (b_r << 16) | (b_g << 8) | b_b;
            0xff00_0000 | lerp(a, b, t)
        };
        for (x, slot) in fine[..edge_lo].iter_mut().enumerate() {
            *slot = at(x);
        }
        let c0 = (2 * b0 + 1) as u32 * row_h0;
        let c1 = (2 * b1 + 1) as u32 * row_h1;
        if (c0 as usize) < BOX_RECIPS.len() && (c1 as usize) < BOX_RECIPS.len() {
            let inv0 = BOX_RECIPS[c0 as usize];
            let inv1 = BOX_RECIPS[c1 as usize];
            let h0 = c0 / 2;
            let h1 = c1 / 2;
            let span0 = 2 * b0 + 1;
            let span1 = 2 * b1 + 1;
            for x in edge_lo..edge_hi {
                let x0_0 = x - b0;
                let x1_0 = x0_0 + span0;
                let a_r = ((sr[r0b + x1_0] + sr[r0a + x0_0] - sr[r0a + x1_0] - sr[r0b + x0_0] + h0) * inv0) >> BOX_RECIP_SHIFT;
                let a_g = ((sg[r0b + x1_0] + sg[r0a + x0_0] - sg[r0a + x1_0] - sg[r0b + x0_0] + h0) * inv0) >> BOX_RECIP_SHIFT;
                let a_b = ((sb[r0b + x1_0] + sb[r0a + x0_0] - sb[r0a + x1_0] - sb[r0b + x0_0] + h0) * inv0) >> BOX_RECIP_SHIFT;
                let a = (a_r << 16) | (a_g << 8) | a_b;
                let x0_1 = x - b1;
                let x1_1 = x0_1 + span1;
                let b_r = ((sr[r1b + x1_1] + sr[r1a + x0_1] - sr[r1a + x1_1] - sr[r1b + x0_1] + h1) * inv1) >> BOX_RECIP_SHIFT;
                let b_g = ((sg[r1b + x1_1] + sg[r1a + x0_1] - sg[r1a + x1_1] - sg[r1b + x0_1] + h1) * inv1) >> BOX_RECIP_SHIFT;
                let b_b = ((sb[r1b + x1_1] + sb[r1a + x0_1] - sb[r1a + x1_1] - sb[r1b + x0_1] + h1) * inv1) >> BOX_RECIP_SHIFT;
                let b = (b_r << 16) | (b_g << 8) | b_b;
                fine[x] = 0xff00_0000 | lerp(a, b, t);
            }
        } else {
            for (i, slot) in fine[edge_lo..edge_hi].iter_mut().enumerate() {
                *slot = at(edge_lo + i);
            }
        }
        for (i, slot) in fine[edge_hi..w].iter_mut().enumerate() {
            *slot = at(edge_hi + i);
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
/// pre-sized scratch for the row with its ends).
fn across(row: &mut [u32], pad: &mut [u32], r: usize) {
    let n = row.len();
    if n == 0 {
        return;
    }
    pad[..r + 1].fill(row[0]);
    pad[r + 1..r + 1 + n].copy_from_slice(row);
    pad[r + 1 + n..n + 2 * (r + 1)].fill(row[n - 1]);
    let inv = reciprocal(r);
    // pad[k + 1 ..= k + 2r + 1] is the box round row[k]
    let mut sum: u32 = pad[1..2 * r + 2].iter().sum();
    for (k, out) in row.iter_mut().enumerate() {
        *out = ((sum as u64 * inv + (1 << 23)) >> 24) as u32;
        sum = sum + pad[k + 2 * r + 2] - pad[k + 1];
    }
}

/// Vectorized 4-row parallel horizontal box blur across `passes` passes using NEON `ST4`/`LD4`
/// transpose and 4-lane `umull`/`shrn` fixed-point division, bit-exact with `across`.
#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
fn across_4rows_neon(plane: &mut [u32], qw: usize, r: usize, passes: usize, pad4: &mut Vec<[u32; 4]>, out4: &mut Vec<[u32; 4]>) {
    if qw == 0 || passes == 0 {
        return;
    }
    let pad_len = qw + 2 * (r + 1);
    pad4.resize(pad_len, [0; 4]);
    out4.resize(pad_len, [0; 4]);
    let inv = reciprocal(r) as u32;
    let half = 1u64 << 23;
    let span = 2 * r + 1;
    let (r0, rest) = plane.split_at_mut(qw);
    let (r1, rest) = rest.split_at_mut(qw);
    let (r2, rest) = rest.split_at_mut(qw);
    let r3 = &mut rest[..qw];
    let q_chunks = qw / 4;
    if q_chunks != 0 {
        unsafe {
            let p0 = r0.as_ptr();
            let p1 = r1.as_ptr();
            let p2 = r2.as_ptr();
            let p3 = r3.as_ptr();
            let pd = pad4.as_mut_ptr().add(r + 1) as *mut u32;
            core::arch::asm!(
                "2:",
                "ld1 {{v0.4s}}, [{p0}], #16",
                "ld1 {{v1.4s}}, [{p1}], #16",
                "ld1 {{v2.4s}}, [{p2}], #16",
                "ld1 {{v3.4s}}, [{p3}], #16",
                "st4 {{v0.4s, v1.4s, v2.4s, v3.4s}}, [{pd}], #64",
                "subs {n}, {n}, #1",
                "b.ne 2b",
                p0 = inout(reg) p0 => _,
                p1 = inout(reg) p1 => _,
                p2 = inout(reg) p2 => _,
                p3 = inout(reg) p3 => _,
                pd = inout(reg) pd => _,
                n = inout(reg) q_chunks => _,
                out("v0") _, out("v1") _, out("v2") _, out("v3") _,
                options(nostack),
            );
        }
    }
    for c in (q_chunks * 4)..qw {
        pad4[r + 1 + c] = [r0[c], r1[c], r2[c], r3[c]];
    }
    for _ in 0..passes {
        let first = pad4[r + 1];
        let last = pad4[r + qw];
        pad4[..r + 1].fill(first);
        pad4[r + 1 + qw..pad_len].fill(last);
        let mut s = [0u32; 4];
        for p in &pad4[1..1 + span] {
            s[0] += p[0];
            s[1] += p[1];
            s[2] += p[2];
            s[3] += p[3];
        }
        unsafe {
            let sum_ptr = s.as_ptr();
            let p_sub = pad4.as_ptr().add(1) as *const u32;
            let p_add = pad4.as_ptr().add(span + 1) as *const u32;
            let p_out = out4.as_mut_ptr().add(r + 1) as *mut u32;
            core::arch::asm!(
                "ld1 {{v0.4s}}, [{sum_p}]",
                "dup v1.4s, {inv:w}",
                "dup v2.2d, {half}",
                "2:",
                "umull v4.2d, v0.2s, v1.2s",
                "umull2 v5.2d, v0.4s, v1.4s",
                "ld1 {{v6.4s}}, [{p_add}], #16",
                "ld1 {{v7.4s}}, [{p_sub}], #16",
                "add v4.2d, v4.2d, v2.2d",
                "add v5.2d, v5.2d, v2.2d",
                "shrn v3.2s, v4.2d, #24",
                "shrn2 v3.4s, v5.2d, #24",
                "add v0.4s, v0.4s, v6.4s",
                "st1 {{v3.4s}}, [{p_out}], #16",
                "sub v0.4s, v0.4s, v7.4s",
                "subs {n}, {n}, #1",
                "b.ne 2b",
                sum_p = in(reg) sum_ptr,
                inv = in(reg) inv,
                half = in(reg) half,
                p_add = inout(reg) p_add => _,
                p_sub = inout(reg) p_sub => _,
                p_out = inout(reg) p_out => _,
                n = inout(reg) qw => _,
                out("v0") _, out("v1") _, out("v2") _, out("v3") _,
                out("v4") _, out("v5") _, out("v6") _, out("v7") _,
                options(nostack),
            );
        }
        std::mem::swap(pad4, out4);
    }
    if q_chunks != 0 {
        unsafe {
            let ps = pad4.as_ptr().add(r + 1) as *const u32;
            let p0 = r0.as_mut_ptr();
            let p1 = r1.as_mut_ptr();
            let p2 = r2.as_mut_ptr();
            let p3 = r3.as_mut_ptr();
            core::arch::asm!(
                "2:",
                "ld4 {{v0.4s, v1.4s, v2.4s, v3.4s}}, [{ps}], #64",
                "st1 {{v0.4s}}, [{p0}], #16",
                "st1 {{v1.4s}}, [{p1}], #16",
                "st1 {{v2.4s}}, [{p2}], #16",
                "st1 {{v3.4s}}, [{p3}], #16",
                "subs {n}, {n}, #1",
                "b.ne 2b",
                ps = inout(reg) ps => _,
                p0 = inout(reg) p0 => _,
                p1 = inout(reg) p1 => _,
                p2 = inout(reg) p2 => _,
                p3 = inout(reg) p3 => _,
                n = inout(reg) q_chunks => _,
                out("v0") _, out("v1") _, out("v2") _, out("v3") _,
                options(nostack),
            );
        }
    }
    for c in (q_chunks * 4)..qw {
        let p = pad4[r + 1 + c];
        r0[c] = p[0];
        r1[c] = p[1];
        r2[c] = p[2];
        r3[c] = p[3];
    }
}

/// 4-stream parallel Hillis-Steele NEON rolling prefix scan for `fine_row_rolling` (`t != 0`),
/// removing the scalar loop-carried dependency while staying bit-exact mod 2^32.
#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
#[allow(clippy::too_many_arguments)]
fn roll_prefix_2_neon(
    s0rb: u32, sub0_rb: &[u32], add0_rb: &[u32], roll0_rb: &mut [u32],
    s0g: u32, sub0_g: &[u32], add0_g: &[u32], roll0_g: &mut [u32],
    s1rb: u32, sub1_rb: &[u32], add1_rb: &[u32], roll1_rb: &mut [u32],
    s1g: u32, sub1_g: &[u32], add1_g: &[u32], roll1_g: &mut [u32],
) {
    let n = roll0_rb.len().saturating_sub(1);
    if n == 0 {
        return;
    }
    let chunks = n / 4;
    if chunks != 0 {
        let p_s0rb = sub0_rb.as_ptr();
        let p_a0rb = add0_rb.as_ptr();
        let p_s0g = sub0_g.as_ptr();
        let p_a0g = add0_g.as_ptr();
        let p_s1rb = sub1_rb.as_ptr();
        let p_a1rb = add1_rb.as_ptr();
        let p_s1g = sub1_g.as_ptr();
        let p_a1g = add1_g.as_ptr();
        unsafe {
            let p_o0rb = roll0_rb.as_mut_ptr().add(1);
            let p_o0g = roll0_g.as_mut_ptr().add(1);
            let p_o1rb = roll1_rb.as_mut_ptr().add(1);
            let p_o1g = roll1_g.as_mut_ptr().add(1);
            core::arch::asm!(
                "movi v0.4s, #0",
                "dup v1.4s, {i0rb:w}",
                "dup v2.4s, {i0g:w}",
                "dup v3.4s, {i1rb:w}",
                "dup v4.4s, {i1g:w}",
                "2:",
                "ld1 {{v16.4s}}, [{a0rb}], #16",
                "ld1 {{v17.4s}}, [{s0rb}], #16",
                "ld1 {{v18.4s}}, [{a0g}], #16",
                "ld1 {{v19.4s}}, [{s0g}], #16",
                "ld1 {{v20.4s}}, [{a1rb}], #16",
                "ld1 {{v21.4s}}, [{s1rb}], #16",
                "ld1 {{v22.4s}}, [{a1g}], #16",
                "ld1 {{v23.4s}}, [{s1g}], #16",
                "sub v16.4s, v16.4s, v17.4s",
                "sub v18.4s, v18.4s, v19.4s",
                "sub v20.4s, v20.4s, v21.4s",
                "sub v22.4s, v22.4s, v23.4s",
                "ext v24.16b, v0.16b, v16.16b, #12",
                "ext v25.16b, v0.16b, v18.16b, #12",
                "ext v26.16b, v0.16b, v20.16b, #12",
                "ext v27.16b, v0.16b, v22.16b, #12",
                "add v16.4s, v16.4s, v24.4s",
                "add v18.4s, v18.4s, v25.4s",
                "add v20.4s, v20.4s, v26.4s",
                "add v22.4s, v22.4s, v27.4s",
                "ext v24.16b, v0.16b, v16.16b, #8",
                "ext v25.16b, v0.16b, v18.16b, #8",
                "ext v26.16b, v0.16b, v20.16b, #8",
                "ext v27.16b, v0.16b, v22.16b, #8",
                "add v16.4s, v16.4s, v24.4s",
                "add v18.4s, v18.4s, v25.4s",
                "add v20.4s, v20.4s, v26.4s",
                "add v22.4s, v22.4s, v27.4s",
                "add v16.4s, v16.4s, v1.4s",
                "add v18.4s, v18.4s, v2.4s",
                "add v20.4s, v20.4s, v3.4s",
                "add v22.4s, v22.4s, v4.4s",
                "st1 {{v16.4s}}, [{o0rb}], #16",
                "st1 {{v18.4s}}, [{o0g}], #16",
                "st1 {{v20.4s}}, [{o1rb}], #16",
                "st1 {{v22.4s}}, [{o1g}], #16",
                "dup v1.4s, v16.s[3]",
                "dup v2.4s, v18.s[3]",
                "dup v3.4s, v20.s[3]",
                "dup v4.4s, v22.s[3]",
                "subs {cnt}, {cnt}, #1",
                "b.ne 2b",
                i0rb = in(reg) s0rb,
                i0g = in(reg) s0g,
                i1rb = in(reg) s1rb,
                i1g = in(reg) s1g,
                a0rb = inout(reg) p_a0rb => _,
                s0rb = inout(reg) p_s0rb => _,
                o0rb = inout(reg) p_o0rb => _,
                a0g = inout(reg) p_a0g => _,
                s0g = inout(reg) p_s0g => _,
                o0g = inout(reg) p_o0g => _,
                a1rb = inout(reg) p_a1rb => _,
                s1rb = inout(reg) p_s1rb => _,
                o1rb = inout(reg) p_o1rb => _,
                a1g = inout(reg) p_a1g => _,
                s1g = inout(reg) p_s1g => _,
                o1g = inout(reg) p_o1g => _,
                cnt = inout(reg) chunks => _,
                out("v0") _, out("v1") _, out("v2") _, out("v3") _, out("v4") _,
                out("v16") _, out("v17") _, out("v18") _, out("v19") _,
                out("v20") _, out("v21") _, out("v22") _, out("v23") _,
                out("v24") _, out("v25") _, out("v26") _, out("v27") _,
                options(nostack),
            );
        }
    }
    let done = chunks * 4;
    if done < n {
        let (mut a, mut b, mut c, mut d) = (roll0_rb[done], roll0_g[done], roll1_rb[done], roll1_g[done]);
        for k in done..n {
            a = a.wrapping_sub(sub0_rb[k]).wrapping_add(add0_rb[k]);
            b = b.wrapping_sub(sub0_g[k]).wrapping_add(add0_g[k]);
            c = c.wrapping_sub(sub1_rb[k]).wrapping_add(add1_rb[k]);
            d = d.wrapping_sub(sub1_g[k]).wrapping_add(add1_g[k]);
            roll0_rb[k + 1] = a;
            roll0_g[k + 1] = b;
            roll1_rb[k + 1] = c;
            roll1_g[k + 1] = d;
        }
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
        let r_in = row(j);
        for c in 0..w {
            sums[c] += r_in[c];
        }
    }
    let sums = &mut sums[..w];
    for j in 0..h as isize {
        let out = &mut dst[j as usize * w..(j as usize + 1) * w];
        for c in 0..w {
            out[c] = ((sums[c] as u64 * inv + (1 << 23)) >> 24) as u32;
        }
        let (add, take) = (row(j + r + 1), row(j - r));
        for c in 0..w {
            sums[c] = sums[c] + add[c] - take[c];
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

    #[test]
    fn reciprocal_division_is_exact_over_full_box_range() {
        for count in 1u32..=128 {
            let half = count / 2;
            for sum in 0..=(255 * count) {
                assert_eq!(div_round_count(sum, count), (sum + half) / count, "count={count} sum={sum}");
            }
        }
    }

    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    #[test]
    fn neon_across_matches_scalar_over_sizes_and_passes() {
        for &qw in &[1usize, 3, 4, 13, 180] {
            let qh = 8usize;
            let orig: Vec<u32> = (0..qw * qh).map(|i| ((i * 73) % 4080) as u32).collect();
            for &(r, passes) in &[(2usize, 1usize), (2, 2), (6, 2), (11, 3)] {
                let mut sc = orig.clone();
                let mut pad = vec![0u32; qw + 2 * (r + 1)];
                for j in 0..qh {
                    let row = &mut sc[j * qw..(j + 1) * qw];
                    for _ in 0..passes {
                        across(row, &mut pad, r);
                    }
                }
                let mut ne = orig.clone();
                let mut pad4 = Vec::new();
                let mut out4 = Vec::new();
                for j in (0..qh).step_by(4) {
                    across_4rows_neon(&mut ne[j * qw..(j + 4) * qw], qw, r, passes, &mut pad4, &mut out4);
                }
                assert_eq!(sc, ne, "across_4rows_neon mismatch qw={qw} r={r} passes={passes}");
            }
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
        each("sums alone", &mut || glass.sums(&src, w, n, 40));
        each("fine_row x50", &mut || {
            for y in 40..90 {
                glass.fine_row(w, n, 40, y, 6.0);
            }
        });
        each("enlarged and mixed", &mut || glass.compose(&src, &mut dst, w, n, 80.0));
    }
}
