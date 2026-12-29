//! A picture made small and soft: a quarter each way, filtered so that nothing in it is as fine as its cells, and drawn out again row by row. What lies under smoke is seen through it (glass.rs).
//! All of it is whole numbers: a part is exactly the whole.
use crate::{Color, Rect};

/// The size of a cell (device pixels).
const EACH: i32 = 4;

/// A row, and which one it is.
#[derive(Default)]
pub(super) struct Turn {
    pub(super) of: Option<i32>,
    pub(super) px: Vec<Color>,
}
impl Turn {
    /// It is to be row `of` from now on, `long` pixels. False: it is that already.
    fn takes(&mut self, of: i32, long: usize) -> bool {
        self.px.resize(long, 0);
        self.of.replace(of) != Some(of)
    }
}

/// The rows a row is mixed from, and how much of each (256ths).
pub(super) struct From<'a> {
    of: [(&'a [Color], u32); 4],
    n: usize,
}
impl<'a> From<'a> {
    pub(super) fn none() -> Self {
        From { of: [(&[], 0); 4], n: 0 }
    }
    pub(super) fn add(&mut self, row: &'a [Color], share: u32) {
        // (a share is a byte)
        if share == 256 {
            self.add(row, 128);
            return self.add(row, 128);
        }
        if share > 0 {
            self.of[self.n] = (row, share);
            self.n += 1;
        }
    }
    pub(super) fn all(&self) -> &[(&'a [Color], u32)] {
        &self.of[..self.n]
    }
}

/// A small picture: four values a cell, each a colour's 8 bits and 8 finer ones, over the cells from `x0` and `y0` on.
#[derive(Default)]
pub(super) struct Small {
    pub(super) v: Vec<u16>,
    pub(super) x0: i32,
    pub(super) y0: i32,
    pub(super) w: usize,
    pub(super) h: usize,
}
impl Small {
    /// All of a picture `size` wide and high, and `more` cells round it. (Beyond its sides it goes on as it is there.)
    pub(super) fn take_of(&mut self, px: &[Color], [wide, high]: [usize; 2], more: i32) {
        let each = EACH;
        let ((x0, x1), (y0, y1)) = ((-more, (wide as i32 + each - 1) / each + more), (-more, (high as i32 + each - 1) / each + more));
        *self = Small { v: std::mem::take(&mut self.v), x0, y0, w: (x1 - x0) as usize, h: (y1 - y0) as usize };
        let long = self.w * 4;
        self.v.resize(long * self.h, 0);
        let (across, down) = ((wide as i32 - 1) / each, (high as i32 - 1) / each);
        // (whole cells of the page, and the last one, which may be cut)
        let (a, b) = (x0.max(0), x1.min(wide as i32 / each));
        for j in y0.max(0)..y1.min(down + 1) {
            let rows: [&[Color]; 4] = std::array::from_fn(|k| &px[(j * each + k as i32).min(high as i32 - 1) as usize * wide..][..wide]);
            let out = &mut self.v[(j - y0) as usize * long..][..long];
            let inner = &mut out[(a - x0) as usize * 4..(b - x0) as usize * 4];
            sums_4(rows, a as usize * 4, inner);
            if b <= across && b < x1 {
                let mut cell = [0u32; 4];
                for row in &rows[..each as usize] {
                    for k in 0..each {
                        let p = row[(b * each + k).min(wide as i32 - 1) as usize].to_le_bytes();
                        cell.iter_mut().zip(p).for_each(|(c, v)| *c += v as u32);
                    }
                }
                let finer = 256 / (each * each) as u32;
                out[(b - x0) as usize * 4..][..4].iter_mut().zip(cell).for_each(|(o, c)| *o = (c * finer) as u16);
            }
            let (first, last) = ((a - x0) as usize * 4, (across.min(x1 - 1) - x0) as usize * 4);
            let (l, r) = ([out[first], out[first + 1], out[first + 2], out[first + 3]], [out[last], out[last + 1], out[last + 2], out[last + 3]]);
            out[..first].chunks_exact_mut(4).for_each(|c| c.copy_from_slice(&l));
            out[last + 4..].chunks_exact_mut(4).for_each(|c| c.copy_from_slice(&r));
        }
        for j in y0..0.min(y1) {
            self.v.copy_within((0 - y0) as usize * long..(1 - y0) as usize * long, (j - y0) as usize * long);
        }
        for j in down + 1..y1 {
            self.v.copy_within((down - y0) as usize * long..(down + 1 - y0) as usize * long, (j - y0) as usize * long);
        }
    }
    /// Each cell a half of itself and a quarter of the two beside it, from side to side and then up and down. (Twice with the next ones: what is as fine as the cells, and would flicker, is
    /// gone.) The outermost cells stay: nobody looks at them.
    pub(super) fn soft(&mut self, other: &mut Vec<u16>) {
        let (long, by) = (self.w * 4, 4);
        other.resize(self.v.len(), 0);
        for (row, out) in self.v.chunks_exact(long).zip(other.chunks_exact_mut(long)) {
            out[..by].copy_from_slice(&row[..by]);
            out[long - by..].copy_from_slice(&row[long - by..]);
            between_16(&row[..long - 2 * by], &row[2 * by..], &row[by..long - by], &mut out[by..long - by]);
        }
        let end = self.v.len();
        self.v[..long].copy_from_slice(&other[..long]);
        self.v[end - long..].copy_from_slice(&other[end - long..]);
        between_16(&other[..end - 2 * long], &other[2 * long..], &other[long..end - long], &mut self.v[long..end - long]);
    }
    /// The two rows of cells a row of the page lies between, and how much of the first (8ths).
    pub(super) fn rows_of(&self, y: i32) -> [(i32, u32); 2] {
        let (j, at) = (y.div_euclid(EACH), y.rem_euclid(EACH));
        let (of, up) = [(5, true), (7, true), (7, false), (5, false)][at as usize];
        [(j, of), (if up { j - 1 } else { j + 1 }, 8 - of)]
    }
    /// The first pixel of what is drawn out for a part.
    pub(super) fn left(&self, part: Rect) -> i32 {
        part.x0 / EACH * EACH
    }
    pub(super) fn draw_out(&self, to: &mut Turn, j: i32, part: Rect) {
        let left = self.left(part);
        let cells = ((part.x1 - left + EACH - 1) / EACH) as usize;
        if !to.takes(j, cells * EACH as usize) {
            return;
        }
        let from = ((j - self.y0) as usize * self.w + (left / EACH - self.x0) as usize) * 4;
        let row = &self.v[from - 4..from + cells * 4 + 4];
        fourfold(row, &mut to.px);
    }
}

// What is done to every pixel. The means of two are taken without a bit more than they have: `a & b` is what both have, `a ^ b` what one of them has.

#[inline(always)]
fn mean(a: u16, b: u16) -> u16 {
    (a & b) + ((a ^ b) >> 1)
}
fn between_16(a: &[u16], b: &[u16], c: &[u16], out: &mut [u16]) {
    for (((a, b), c), out) in a.iter().zip(b).zip(c).zip(out) {
        let ends = mean(*a, *b);
        *out = (ends | c) - ((ends ^ c) >> 1);
    }
}

#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
pub(super) use neon::mix;
#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
use neon::{fourfold, sums_4};
#[cfg(not(all(target_arch = "aarch64", target_feature = "neon")))]
pub(super) use plain::mix;
#[cfg(not(all(target_arch = "aarch64", target_feature = "neon")))]
use plain::{fourfold, sums_4};

/// The three that need more than one pixel for one: as they are meant …
#[cfg(any(test, not(all(target_arch = "aarch64", target_feature = "neon"))))]
mod plain {
    use super::*;

    fn sums(rows: &[&[Color]], x: usize, out: &mut [u16]) {
        let each = rows.len();
        for (i, cell) in out.chunks_exact_mut(4).enumerate() {
            let mut sum = [0u32; 4];
            for row in rows {
                for p in &row[x + i * each..x + (i + 1) * each] {
                    sum.iter_mut().zip(p.to_le_bytes()).for_each(|(s, v)| *s += v as u32);
                }
            }
            cell.iter_mut().zip(sum).for_each(|(c, s)| *c = (s * (256 / (each * each) as u32)) as u16);
        }
    }
    pub fn sums_4(rows: [&[Color]; 4], x: usize, out: &mut [u16]) {
        sums(&rows, x, out);
    }
    fn pixel(of: impl Fn(usize) -> u16) -> Color {
        u32::from_le_bytes(std::array::from_fn(|c| ((of(c) as u32 + 128) >> 8) as u8))
    }
    /// A row of cells drawn out, straight between their middles. `row` has a cell more at either end.
    pub fn fourfold(row: &[u16], out: &mut [Color]) {
        for (i, px) in out.chunks_exact_mut(4).enumerate() {
            let at = |n: usize, c: usize| row[(i + n) * 4 + c];
            for (px, (side, far)) in px.iter_mut().zip([(0, true), (0, false), (2, false), (2, true)]) {
                *px = pixel(|c| mean(at(1, c), mean(if far { at(side, c) } else { at(1, c) }, mean(at(1, c), at(side, c)))));
            }
        }
    }
    /// `own` of itself, `over` of the ground, and the rest from other rows.
    pub fn mix(row: &mut [Color], own: u32, from: &[(&[Color], u32)], ground: Color, over: u32) {
        let halves = |p: Color| [p & 0x00FF_00FF, (p >> 8) & 0x00FF_00FF];
        let g = halves(ground).map(|v| v * over + 0x0080_0080);
        for (x, p) in row.iter_mut().enumerate() {
            let mut sum = g;
            for (px, share) in std::iter::once((*p, own)).chain(from.iter().map(|(r, share)| (r[x], *share))) {
                sum.iter_mut().zip(halves(px)).for_each(|(s, v)| *s += v * share);
            }
            *p = 0xFF00_0000 | ((sum[0] >> 8) & 0x00FF_00FF) | (sum[1] & 0xFF00_FF00);
        }
    }
}

/// … and as the phone's processor does them, several pixels at once.
#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
mod neon {
    use super::*;
    use std::arch::aarch64::*;

    pub fn sums_4(rows: [&[Color]; 4], x: usize, out: &mut [u16]) {
        let cells = out.len() / 4;
        let rows = rows.map(|r| r[x..x + cells * 4].as_ptr() as *const u8);
        // SAFETY: every row has 16 bytes for each of the cells from `x` on (sliced above), `out` 8.
        unsafe {
            for i in 0..cells {
                let [a, b, c, d] = rows.map(|r| vld1q_u8(r.add(i * 16)));
                let low = vaddq_u16(vaddl_u8(vget_low_u8(a), vget_low_u8(b)), vaddl_u8(vget_low_u8(c), vget_low_u8(d)));
                let high = vaddq_u16(vaddl_high_u8(a, b), vaddl_high_u8(c, d));
                let two = vaddq_u16(low, high);
                vst1_u16(out.as_mut_ptr().add(i * 4), vshl_n_u16::<4>(vadd_u16(vget_low_u16(two), vget_high_u16(two))));
            }
        }
    }
    pub fn fourfold(row: &[u16], out: &mut [Color]) {
        let cells = out.len() / 4;
        assert!(row.len() >= (cells + 2) * 4);
        // SAFETY: a cell and the two beside it are in `row` (there is one more at either end), its four pixels in `out`.
        unsafe {
            for i in 0..cells {
                let at = |n: usize| vld1_u16(row.as_ptr().add((i + n) * 4));
                let (l, c, r) = (at(0), at(1), at(2));
                let own = vcombine_u16(c, c);
                // (the middle between it and the one to its left, and to its right)
                let ends = vcombine_u16(l, r);
                let half = vhaddq_u16(own, ends);
                let (far, near) = (vhaddq_u16(own, vhaddq_u16(ends, half)), vhaddq_u16(own, vhaddq_u16(own, half)));
                let (left, right) = (vcombine_u16(vget_low_u16(far), vget_low_u16(near)), vcombine_u16(vget_high_u16(near), vget_high_u16(far)));
                vst1q_u8(out.as_mut_ptr().add(i * 4) as *mut u8, vcombine_u8(vrshrn_n_u16::<8>(left), vrshrn_n_u16::<8>(right)));
            }
        }
    }
    pub fn mix(row: &mut [Color], own: u32, from: &[(&[Color], u32)], ground: Color, over: u32) {
        let rows: [*const Color; 4] = std::array::from_fn(|k| from.get(k).map_or(std::ptr::null(), |f| f.0[..row.len()].as_ptr()));
        let shares: [u8; 4] = std::array::from_fn(|k| from.get(k).map_or(0, |f| f.1 as u8));
        // SAFETY: each of the rows counted is as long as `row` (sliced above).
        unsafe {
            let done = match (own > 0, from.len()) {
                (true, 0) => of::<true, 0>(row, own, rows, shares, ground, over),
                (true, 1) => of::<true, 1>(row, own, rows, shares, ground, over),
                (false, 1) => of::<false, 1>(row, own, rows, shares, ground, over),
                (false, 2) => of::<false, 2>(row, own, rows, shares, ground, over),
                (false, 3) => of::<false, 3>(row, own, rows, shares, ground, over),
                (false, 4) => of::<false, 4>(row, own, rows, shares, ground, over),
                _ => 0,
            };
            let left: [(&[Color], u32); 4] = std::array::from_fn(|k| from.get(k).map_or((&[][..], 0), |f| (&f.0[done..], f.1)));
            the_rest(&mut row[done..], own, &left[..from.len()], ground, over);
        }
    }
    /// The last pixels of a row, fewer than are done at once.
    fn the_rest(row: &mut [Color], own: u32, from: &[(&[Color], u32)], ground: Color, over: u32) {
        let halves = |p: Color| [p & 0x00FF_00FF, (p >> 8) & 0x00FF_00FF];
        for (x, p) in row.iter_mut().enumerate() {
            let mut sum = halves(ground).map(|v| v * over + 0x0080_0080);
            for (px, share) in std::iter::once((*p, own)).chain(from.iter().map(|(r, share)| (r[x], *share))) {
                sum.iter_mut().zip(halves(px)).for_each(|(s, v)| *s += v * share);
            }
            *p = 0xFF00_0000 | ((sum[0] >> 8) & 0x00FF_00FF) | (sum[1] & 0xFF00_FF00);
        }
    }
    /// How many pixels are done. (`own` is less than all of it: a row that is only itself is not touched.)
    #[inline(always)]
    unsafe fn of<const OWN: bool, const N: usize>(row: &mut [Color], own: u32, rows: [*const Color; 4], shares: [u8; 4], ground: Color, over: u32) -> usize {
        let done = row.len() & !3;
        let ground = vmlaq_n_u16(vdupq_n_u16(128), vmovl_u8(vreinterpret_u8_u32(vdup_n_u32(ground))), over as u16);
        let (own, shares, whole) = (vdup_n_u8(own as u8), shares.map(|s| vdup_n_u8(s)), vdupq_n_u32(0xFF00_0000));
        let to = row.as_mut_ptr();
        let mut x = 0;
        while x < done {
            let (mut low, mut high) = (ground, ground);
            if OWN {
                let p = vld1q_u8(to.add(x) as *const u8);
                (low, high) = (vmlal_u8(low, vget_low_u8(p), own), vmlal_u8(high, vget_high_u8(p), own));
            }
            for k in 0..N {
                let p = vld1q_u8(rows[k].add(x) as *const u8);
                (low, high) = (vmlal_u8(low, vget_low_u8(p), shares[k]), vmlal_u8(high, vget_high_u8(p), shares[k]));
            }
            let p = vcombine_u8(vshrn_n_u16::<8>(low), vshrn_n_u16::<8>(high));
            vst1q_u32(to.add(x), vorrq_u32(vreinterpretq_u32_u8(p), whole));
            x += 4;
        }
        done
    }
}

#[cfg(all(test, target_arch = "aarch64", target_feature = "neon"))]
mod tests {
    use super::*;

    /// What is done with several pixels at once is what is meant.
    #[test]
    fn several_at_once_are_the_same_as_one_by_one() {
        // (a picture nobody could draw: every pixel is another colour)
        let px: Vec<Color> = (0..720 * 8).scan(0x9E37_79B9u32, |n, _| { *n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); Some(0xFF00_0000 | (*n >> 8)) }).collect();
        let row = |y: usize| &px[y * 720..(y + 1) * 720];
        let (mut a, mut b) = (vec![0u16; 720], vec![0u16; 720]);
        neon::sums_4([row(0), row(1), row(2), row(3)], 0, &mut a);
        plain::sums_4([row(0), row(1), row(2), row(3)], 0, &mut b);
        assert_eq!(a, b);
        let (mut e, mut f) = (vec![0; 178 * 4], vec![0; 178 * 4]);
        neon::fourfold(&a, &mut e);
        plain::fourfold(&a, &mut f);
        assert_eq!(e, f);
        for long in [720, 719, 5, 3] {
            for (own, shares, over) in [(200, vec![], 56), (100, vec![90], 66), (0, vec![255], 1), (0, vec![128, 128], 0), (0, vec![90, 20, 100], 46), (0, vec![60, 40, 50, 30], 76)] {
                let from: Vec<(&[Color], u32)> = shares.iter().enumerate().map(|(k, s)| (row(k + 2), *s)).collect();
                let (mut e, mut f) = (row(1)[..long].to_vec(), row(1)[..long].to_vec());
                neon::mix(&mut e, own, &from, 0xFFF4_F0E1, over);
                plain::mix(&mut f, own, &from, 0xFFF4_F0E1, over);
                assert_eq!(e, f, "{long} pixels, {own} {shares:?} {over}");
            }
        }
    }
}
