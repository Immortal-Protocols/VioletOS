//! The soft edge at the top of Home (Round 22: `.os-soft` in os/os.css, `interactions.softEdge`).
//!
//! In the reference it is six layers over one another, each blurring what is behind it and
//! masked so that it is solid from the top edge to `solid_to` of the height and gone at
//! `gone_at`; nothing is laid over the blur. Its opacity is `clamp(scrollTop / appears, 0, 1)`.
//!
//! Here one blur does the six: at a row the layers that reach it add their spread (variances
//! add when blurs are stacked), so each row is blurred by its own amount. It is done at half
//! the resolution (a logical pixel), two box passes each way with a fractional radius (about a
//! Gaussian), and laid over the sharp picture as much as the row's blur is wide, so the
//! slightest rows at the foot stay as sharp as they are in the reference.
use super::interactions::soft_edge;
use super::{px, SCALE};
use crate::Color;

/// The edge's height in device rows, and the rows under it its blur reads.
pub fn rows() -> usize {
    px(soft_edge::HEIGHT) as usize
}
pub const PAD: usize = 16;

/// How strong the edge is when the content has scrolled `scroll` (logical px).
pub fn amount(scroll: f32) -> f32 {
    (scroll / soft_edge::APPEARS).clamp(0.0, 1.0)
}

/// The spread (logical px) the layers give the row at `t` of the edge's height.
pub fn sigma(t: f32) -> f32 {
    let mut v = 0.0;
    for l in soft_edge::LAYERS.iter() {
        let a = if t <= l.solid_to {
            1.0
        } else if t >= l.gone_at {
            0.0
        } else {
            1.0 - (t - l.solid_to) / (l.gone_at - l.solid_to)
        };
        v += a * l.blur * l.blur;
    }
    v.sqrt()
}

/// Buffers kept from frame to frame.
#[derive(Default)]
pub struct Soft {
    planes: [Vec<u32>; 3],
    tmp: Vec<u32>,
    prefix: Vec<u32>,
}

impl Soft {
    pub fn new() -> Self {
        Soft::default()
    }

    /// Blur the top of the picture `src` (`w` wide, at least `rows() + PAD` rows) into `dst`'s
    /// first `rows()` rows, the blur laid over by `amount` (0: a copy), and over it the ground's
    /// tone `tint` as round 24 lays it (topEdge "frost"; None for blur alone).
    pub fn apply(&mut self, src: &[u32], dst: &mut [u32], w: usize, amount: f32, tint: Option<Color>) {
        self.blur(src, dst, w, amount);
        let (Some(c), true) = (tint, amount > 0.0) else { return };
        let rows = rows();
        for y in 0..rows {
            let a = amount.clamp(0.0, 1.0) * frost((y as f32 + 0.5) / rows as f32);
            if a <= 0.0 {
                continue;
            }
            for px in &mut dst[y * w..(y + 1) * w] {
                *px = crate::mix(*px, c | 0xff00_0000, a);
            }
        }
    }

    fn blur(&mut self, src: &[u32], dst: &mut [u32], w: usize, amount: f32) {
        let rows = rows();
        let amount = amount.clamp(0.0, 1.0);
        if amount <= 0.0 {
            dst[..rows * w].copy_from_slice(&src[..rows * w]);
            return;
        }
        let half = (SCALE as usize).max(1);
        let (hw, hh) = (w / half, (rows + PAD) / half);
        for p in self.planes.iter_mut() {
            p.clear();
            p.resize(hw * hh, 0);
        }
        // a logical pixel is the sum of its device pixels
        for j in 0..hh {
            for i in 0..hw {
                let mut acc = [0u32; 3];
                for dy in 0..half {
                    let row = (j * half + dy) * w;
                    for dx in 0..half {
                        let p = src[row + i * half + dx];
                        acc[0] += (p >> 16) & 0xff;
                        acc[1] += (p >> 8) & 0xff;
                        acc[2] += p & 0xff;
                    }
                }
                for c in 0..3 {
                    self.planes[c][j * hw + i] = acc[c];
                }
            }
        }
        // each logical row's radius: two box passes of width 2r + 1 have a variance of (w² - 1) / 6
        let radius: Vec<u32> = (0..hh)
            .map(|j| {
                let s = sigma((j as f32 + 0.5) * half as f32 / rows as f32);
                ((((6.0 * s * s + 1.0).sqrt() - 1.0) / 2.0) * 256.0) as u32
            })
            .collect();
        let Soft { planes, tmp, prefix } = self;
        tmp.resize(hw * hh, 0);
        for plane in planes.iter_mut() {
            // down the columns first, every row by its own radius from the sharp picture, then
            // along the row: each row is blurred as a whole picture would be by its own spread
            down(plane, tmp, prefix, hw, hh, &radius);
            for j in 0..hh {
                let row = j * hw;
                across(&tmp[row..row + hw], &mut plane[row..row + hw], radius[j]);
                across(&plane[row..row + hw], &mut tmp[row..row + hw], radius[j]);
            }
            core::mem::swap(plane, tmp);
        }
        // laid over the sharp picture, as much as the row is blurred and the edge is there
        let norm = (half * half) as u32;
        let cols: Vec<(usize, usize, u32)> = (0..w)
            .map(|x| {
                let fx = ((x as f32 + 0.5) / half as f32 - 0.5).max(0.0);
                let i0 = (fx as usize).min(hw - 1);
                (i0, (i0 + 1).min(hw - 1), ((fx - i0 as f32) * 256.0) as u32)
            })
            .collect();
        let mut mixed = [vec![0u32; hw], vec![0u32; hw], vec![0u32; hw]];
        for y in 0..rows {
            let s = sigma((y as f32 + 0.5) / rows as f32) * SCALE;
            let k = (amount * s.min(1.0) * 256.0) as u32;
            let line = y * w;
            if k == 0 {
                dst[line..line + w].copy_from_slice(&src[line..line + w]);
                continue;
            }
            // where the row stands between two logical rows
            let fy = ((y as f32 + 0.5) / half as f32 - 0.5).max(0.0);
            let j0 = (fy as usize).min(hh - 1);
            let j1 = (j0 + 1).min(hh - 1);
            let wy = ((fy - j0 as f32) * 256.0) as u32;
            // the row between its two logical rows, once for the three colours
            for c in 0..3 {
                let p = &planes[c];
                let (r0, r1) = (&p[j0 * hw..j0 * hw + hw], &p[j1 * hw..j1 * hw + hw]);
                for (i, m) in mixed[c].iter_mut().enumerate() {
                    *m = (r0[i] * (256 - wy) + r1[i] * wy) / norm;
                }
            }
            for x in 0..w {
                let (i0, i1, wx) = cols[x];
                let orig = src[line + x];
                let mut out = 0xff00_0000u32;
                for (c, m) in mixed.iter().enumerate() {
                    let blur = ((m[i0] * (256 - wx) + m[i1] * wx) >> 16).min(255);
                    let shift = 16 - 8 * c as u32;
                    let o = (orig >> shift) & 0xff;
                    out |= ((o * (256 - k) + blur * k) >> 8) << shift;
                }
                dst[line + x] = out;
            }
        }
    }
}

/// How much of the ground's tone lies over the row at `t` of the edge's height (round 24,
/// `softEdge.tint`: 0.88 at the top, 0.66 at 0.3, 0.24 at 0.62, nothing at the foot).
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

/// A box blur of radius `r` (in 256ths, a fraction at its ends) along a row, the row's ends
/// held beyond it.
fn across(src: &[u32], dst: &mut [u32], r: u32) {
    let n = src.len() as i32;
    let (whole, frac) = ((r >> 8) as i32, r & 0xff);
    let at = |i: i32| src[i.clamp(0, n - 1) as usize];
    let den = (2 * whole as u32 + 1) * 256 + 2 * frac;
    let mut sum: u32 = (-whole..=whole).map(at).sum();
    for i in 0..n {
        let ends = at(i - whole - 1) + at(i + whole + 1);
        dst[i as usize] = (sum * 256 + ends * frac) / den;
        sum = sum + at(i + whole + 1) - at(i - whole);
    }
}

/// The same two passes down the columns, at once (two boxes of width L are a tent of width
/// 2L - 1: a second difference of the sums of the sums of the column), each row by its own
/// radius, the column's ends held beyond it.
fn down(src: &[u32], dst: &mut [u32], sums: &mut Vec<u32>, w: usize, h: usize, radius: &[u32]) {
    let pad = radius.iter().map(|r| (r >> 8) as usize * 2 + 4).max().unwrap_or(4);
    let n = h + 2 * pad;
    sums.clear();
    sums.resize((n + 2) * w, 0);
    // sums[m] = Σ_{i<m} P1[i], P1[i] = Σ_{k<i} x[k]
    let mut p1 = vec![0u32; w];
    for m in 0..=n {
        let row = (m.saturating_sub(pad)).min(h - 1) * w;
        for i in 0..w {
            sums[(m + 1) * w + i] = sums[m * w + i].wrapping_add(p1[i]);
            p1[i] = p1[i].wrapping_add(src[row + i]);
        }
    }
    let tent = |at: usize, l: usize, i: usize| -> u64 {
        // the rows at - l + 1 ..= at + l - 1 weighed by a tent, of the padded column
        let (a, b, c) = (sums[(at + l + 1) * w + i], sums[(at + 1) * w + i], sums[(at + 1 - l) * w + i]);
        a.wrapping_sub(b).wrapping_sub(b.wrapping_sub(c)) as u64
    };
    for j in 0..h {
        let (whole, frac) = ((radius[j] >> 8) as usize, (radius[j] & 0xff) as u64);
        let (l0, l1) = (2 * whole + 1, 2 * whole + 3);
        let (q0, q1) = ((l0 * l0) as u64, (l1 * l1) as u64);
        let at = j + pad;
        for i in 0..w {
            let v = if frac == 0 {
                tent(at, l0, i) / q0
            } else {
                (tent(at, l0, i) * (256 - frac) * q1 + tent(at, l1, i) * frac * q0) / (256 * q0 * q1)
            };
            dst[j * w + i] = v as u32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_top_is_blurred_most_and_the_foot_hardly() {
        // round 23: six layers up to a blur of 10 (it was 24): √170.25 at the top
        assert!(sigma(0.0) > 12.5 && sigma(0.0) < 13.5, "all six layers at the top: {}", sigma(0.0));
        assert!(sigma(0.5) > 4.0 && sigma(0.5) < 4.7, "{}", sigma(0.5));
        assert!(sigma(0.95) < 0.4);
        assert_eq!(sigma(1.0), 0.0);
        assert_eq!(amount(0.0), 0.0);
        assert_eq!(amount(12.0), 0.5);
        assert_eq!(amount(100.0), 1.0);
    }

    #[test]
    fn a_sharp_line_spreads_at_the_top_and_stays_sharp_at_the_foot() {
        let w = 720;
        let h = rows() + PAD;
        // white columns 40 wide every 80 on black
        let src: Vec<u32> = (0..w * h).map(|k| if (k % w) / 40 % 2 == 0 { 0xffff_ffff } else { 0xff00_0000 }).collect();
        let mut dst = vec![0; w * rows()];
        Soft::new().apply(&src, &mut dst, w, 1.0, None);
        let grey = |p: u32| (p & 0xff) as i32;
        // at the top the stripes are one grey
        // (round 23's blur leaves them out of focus, not dissolved: well inside 255 apart)
        assert!((grey(dst[5 * w + 340]) - grey(dst[5 * w + 380])).abs() < 48, "{} {}", grey(dst[5 * w + 340]), grey(dst[5 * w + 380]));
        // at the foot they are as they were
        let foot = (rows() - 1) * w;
        assert!(grey(dst[foot + 20]) > 240 && grey(dst[foot + 60]) < 15);
        // nothing at all when the edge is not there
        let mut same = vec![0; w * rows()];
        Soft::new().apply(&src, &mut same, w, 0.0, None);
        assert_eq!(&same[..], &src[..w * rows()]);
    }
}

#[cfg(test)]
mod bench {
    use super::*;

    #[test]
    #[ignore]
    fn how_long_the_edge_takes() {
        let w = 720;
        let h = rows() + PAD;
        let src: Vec<u32> = (0..w * h).map(|k| 0xff00_0000 | (k as u32 * 2654435761)).collect();
        let mut dst = vec![0; w * rows()];
        let mut soft = Soft::new();
        let t0 = std::time::Instant::now();
        for _ in 0..100 {
            soft.apply(&src, &mut dst, w, 1.0, Some(0xffe0_dfd8));
        }
        println!("the soft edge: {:.3} ms", t0.elapsed().as_secs_f64() * 1000.0 / 100.0);
    }
}
