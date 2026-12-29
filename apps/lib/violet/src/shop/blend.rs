//! Rows of pixels laid on each other, for what moves over a whole page: a million pixels a frame. By hand sixteen bytes at a
//! time (the applications are built small, so the compiler does not do it): a page that fades takes a quarter of the time.
//! The top byte goes along: where a picture has a share the pixel is a picture's (crate::canvas::PICTURE).
use crate::{canvas::copy_u32, Color};

const TOP: u32 = 0xFF00_0000;

/// One pixel: `wa` of 256 of `a` and `wb` of `b`.
#[inline(always)]
fn one(a: Color, wa: u32, b: Color, wb: u32) -> Color {
    let two = ((a & 0xFF_00FF) * wa + (b & 0xFF_00FF) * wb) >> 8 & 0xFF_00FF;
    let green = ((a >> 8 & 0xFF) * wa + (b >> 8 & 0xFF) * wb) & 0xFF00;
    a & b & TOP | two | green
}

/// `wa` of 256 of `a` and `wb` of `b`. Together they make 256, or it goes into the dark.
pub(super) fn both(out: &mut [Color], a: &[Color], wa: u32, b: &[Color], wb: u32) {
    let n = out.len();
    assert!(a.len() >= n && b.len() >= n && wa + wb <= 256);
    if wa == 256 {
        return copy_u32(out, &a[..n]);
    } else if wb == 256 {
        return copy_u32(out, &b[..n]);
    }
    // (each of the three is `n` long, and both weights fit into a byte)
    let done = unsafe { fours::both(out.as_mut_ptr(), a.as_ptr(), wa as u8, b.as_ptr(), wb as u8, n) };
    for i in done..n {
        out[i] = one(a[i], wa, b[i], wb);
    }
}

/// `w` of 256 of `b` over what is there.
pub(super) fn onto(out: &mut [Color], b: &[Color], w: u32) {
    let n = out.len();
    assert!(b.len() >= n && w <= 256);
    if w == 0 {
        return;
    } else if w == 256 {
        return copy_u32(out, &b[..n]);
    }
    let done = unsafe { fours::both(out.as_mut_ptr(), out.as_ptr(), (256 - w) as u8, b.as_ptr(), w as u8, n) };
    for i in done..n {
        out[i] = one(out[i], 256 - w, b[i], w);
    }
}

/// One colour, `w` of 256 of it, over what is there.
pub(super) fn into(out: &mut [Color], c: Color, w: u32) {
    if w >= 256 {
        return crate::canvas::fill_u32(out, c | TOP);
    }
    let done = unsafe { fours::into(out.as_mut_ptr(), c, w as u16, out.len()) };
    out[done..].iter_mut().for_each(|o| *o = one(*o, 256 - w, c | TOP, w));
}

/// A row as it is, or `w` of 256 into the dark.
pub(super) fn darker(out: &mut [Color], row: &[Color], w: u32) {
    both(out, row, 256 - w, row, 0);
}

/// `f` of 256 on the way from one row or column to the next, `by` times as steep: whether it is the next one, and how far from there.
pub(super) fn steeper(f: f32, by: f32) -> (u32, u32) {
    let f = (f - 128.0) * by + 128.0;
    if f <= 0.0 { (0, 0) } else if f >= 255.0 { (1, 0) } else { (0, f as u32) }
}

/// A row in another size: for each of its columns the pixel it begins with, and how far it is on its way to the next one (256ths, the
/// same in all four bytes). Worked out once for all rows.
pub(super) struct Across {
    at: Vec<u32>,
    far: Vec<Color>,
    wide: usize,
}

impl Across {
    /// `n` columns of a row `wide` pixels wide, the first `from` 65536ths of a pixel into it, each `step` further.
    pub fn new(n: usize, from: i64, step: i64, wide: usize) -> Across {
        let u = |x: usize| (from + step * x as i64).clamp(0, (wide as i64 - 1) << 16);
        Across { at: (0..n).map(|x| (u(x) >> 16) as u32).collect(), far: (0..n).map(|x| (u(x) >> 8 & 255) as u32 * 0x0101_0101).collect(), wide }
    }
    /// The same close to its own size: the nearer that is, the more of the columns are one of the row's, whole, and only where one is left out it is between two. (Read evenly it is soft in bands that wander over it as it gets as large as
    /// it is, and sharp at once when it is there: runtime/open/motion_draw.rs has the same for an application's window.)
    pub fn steep(n: usize, from: i64, step: i64, wide: usize, by: f32) -> Across {
        let mut all = Across::new(n, from, step, wide);
        for (at, far) in all.at.iter_mut().zip(&mut all.far) {
            let (on, f) = steeper((*far & 255) as f32, by);
            *at = (*at + on).min(wide as u32 - 1);
            *far = f * 0x0101_0101;
        }
        all
    }
    /// The columns from `x` on as `row` shows in them. (It has one pixel more at its end.)
    pub fn draw(&self, out: &mut [Color], x: usize, row: &[Color]) {
        let n = out.len();
        let (at, far) = (&self.at[x..x + n], &self.far[x..x + n]);
        assert!(row.len() > self.wide);
        // (`new` lets none of them begin after the last pixel, and there is one more behind it)
        let done = unsafe { fours::across(out.as_mut_ptr(), at.as_ptr(), far.as_ptr(), row.as_ptr(), n) };
        for i in done..n {
            let (a, w) = (at[i] as usize, far[i] & 255);
            out[i] = one(row[a], 256 - w, row[a + 1], w);
        }
    }
}

/// The whole fours of `n` pixels at once, and how many that were: none where there is nothing to do it with.
#[cfg(not(all(target_arch = "aarch64", target_feature = "neon")))]
mod fours {
    use crate::Color;
    pub unsafe fn both(_: *mut Color, _: *const Color, _: u8, _: *const Color, _: u8, _: usize) -> usize {
        0
    }
    pub unsafe fn into(_: *mut Color, _: Color, _: u16, _: usize) -> usize {
        0
    }
    pub unsafe fn across(_: *mut Color, _: *const u32, _: *const Color, _: *const Color, _: usize) -> usize {
        0
    }
}
#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
mod fours {
    use crate::Color;
    use core::arch::aarch64::*;

    /// `both`: the three may be the same row.
    pub unsafe fn both(out: *mut Color, a: *const Color, wa: u8, b: *const Color, wb: u8, n: usize) -> usize {
        let n = n & !3;
        let (wa, wb, top) = (vdupq_n_u8(wa), vdupq_n_u8(wb), vdupq_n_u32(super::TOP));
        for i in (0..n).step_by(4) {
            let (p, q) = (vld1q_u32(a.add(i)), vld1q_u32(b.add(i)));
            let (x, y) = (vreinterpretq_u8_u32(p), vreinterpretq_u8_u32(q));
            let low = vmlal_u8(vmull_u8(vget_low_u8(x), vget_low_u8(wa)), vget_low_u8(y), vget_low_u8(wb));
            let high = vmlal_high_u8(vmull_high_u8(x, wa), y, wb);
            let mixed = vreinterpretq_u32_u8(vshrn_high_n_u16::<8>(vshrn_n_u16::<8>(low), high));
            vst1q_u32(out.add(i), vbslq_u32(top, vandq_u32(p, q), mixed));
        }
        n
    }

    /// `into`.
    pub unsafe fn into(out: *mut Color, c: Color, w: u16, n: usize) -> usize {
        let n = n & !3;
        let (left, top) = (vdupq_n_u16(256 - w), vdupq_n_u32(super::TOP));
        let c = vmulq_n_u16(vmovl_u8(vreinterpret_u8_u32(vdup_n_u32(c))), w);
        for i in (0..n).step_by(4) {
            let p = vld1q_u32(out.add(i));
            let x = vreinterpretq_u8_u32(p);
            let (low, high) = (vmlaq_u16(c, vmovl_u8(vget_low_u8(x)), left), vmlaq_u16(c, vmovl_high_u8(x), left));
            let mixed = vreinterpretq_u32_u8(vshrn_high_n_u16::<8>(vshrn_n_u16::<8>(low), high));
            vst1q_u32(out.add(i), vbslq_u32(top, p, mixed));
        }
        n
    }

    /// `Across::draw`: of `row` those at `at` and the ones after them, `far` of 256 on the way from the one to the other.
    pub unsafe fn across(out: *mut Color, at: *const u32, far: *const Color, row: *const Color, n: usize) -> usize {
        let n = n & !3;
        let two = |i: usize| vld1_u32(row.add(*at.add(i) as usize));
        for i in (0..n).step_by(4) {
            let (p, q) = (vcombine_u32(two(i), two(i + 1)), vcombine_u32(two(i + 2), two(i + 3)));
            let (x, y) = (vreinterpretq_u8_u32(vuzp1q_u32(p, q)), vreinterpretq_u8_u32(vuzp2q_u32(p, q)));
            let w = vreinterpretq_u8_u32(vld1q_u32(far.add(i)));
            // (256 of the one, less its share, and as much of the next: what runs over on the way comes back)
            let low = vmlsl_u8(vmlal_u8(vshll_n_u8::<8>(vget_low_u8(x)), vget_low_u8(y), vget_low_u8(w)), vget_low_u8(x), vget_low_u8(w));
            let high = vmlsl_high_u8(vmlal_high_u8(vshll_high_n_u8::<8>(x), y, w), x, w);
            vst1q_u32(out.add(i), vreinterpretq_u32_u8(vshrn_high_n_u16::<8>(vshrn_n_u16::<8>(low), high)));
        }
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::PICTURE;

    #[test]
    fn two_rows_make_one_and_a_picture_stays_a_picture() {
        let (white, black, pic) = ([0xFFFFFFFF; 37], [0xFF000000; 37], [PICTURE | 0x204060; 37]);
        let mut out = [0; 37];
        both(&mut out, &white, 256, &black, 0);
        assert_eq!(out, white);
        both(&mut out, &white, 128, &black, 128);
        assert!(out.iter().all(|p| *p == 0xFF7F7F7F), "{:x}", out[0]);
        both(&mut out, &white, 100, &pic, 156);
        assert!(out.iter().all(|p| *p >> 24 == 0xFE && (*p >> 16 & 255) == (255 * 100 + 0x20 * 156) >> 8));
        // under a veil, and whole fours come out as what is left of them does
        both(&mut out, &pic, 64, &white, 128);
        assert!(out.iter().all(|p| *p == PICTURE | 0x87_8F_97), "{:x}", out[0]);
        darker(&mut out, &white, 64);
        assert!(out.iter().all(|p| *p == 0xFFBFBFBF));
        darker(&mut out, &pic, 128);
        assert!(out.iter().all(|p| *p == PICTURE | 0x102030));
        let odd: Vec<Color> = (0..37).map(|i| if i % 3 == 0 { PICTURE } else { TOP } | (i * 0x07_1D35) & 0xFF_FFFF).collect();
        both(&mut out, &odd, 77, &white, 150);
        assert!(out.iter().zip(&odd).all(|(o, p)| *o == one(*p, 77, 0xFFFFFFFF, 150)));
        let mut out = white;
        onto(&mut out, &black, 0);
        assert_eq!(out, white);
        onto(&mut out, &black, 64);
        assert!(out.iter().all(|p| *p == 0xFFBFBFBF));
        onto(&mut out, &pic, 256);
        assert_eq!(out, pic);
        // one colour as a row of it
        for w in [0, 1, 90, 255, 256] {
            let (mut out, mut row): ([Color; 37], [Color; 37]) = (odd[..].try_into().unwrap(), odd[..].try_into().unwrap());
            into(&mut out, 0xFFF0_8001, w);
            onto(&mut row, &[0xFFF0_8001; 37], w);
            assert_eq!(out, row, "{w}");
        }
    }

    #[test]
    fn a_row_in_another_size_is_between_its_pixels() {
        let row: Vec<Color> = (0..101).map(|i| 0xFF00_0000 | (i.min(99) * 2) * 0x01_0101).collect();
        // as it is
        let mut out = [0; 100];
        Across::new(100, 0, 65536, 100).draw(&mut out, 0, &row);
        assert_eq!(out[..], row[..100]);
        // twice as wide: every second one is half way
        let wide = Across::new(200, 0, 32768, 100);
        let mut out = [0; 60];
        wide.draw(&mut out, 20, &row);
        for (i, p) in out.iter().enumerate() {
            assert_eq!(p & 255, 20 + i as u32, "{i}");
            assert_eq!(p >> 24, 255);
        }
        // past its ends it is its last pixel
        let mut out = [0; 8];
        Across::new(8, -300_000, 65536, 100).draw(&mut out, 0, &row);
        assert_eq!((out[0], out[4], out[7]), (row[0], row[0], row[2]));
        Across::new(8, 97 << 16, 65536, 100).draw(&mut out, 0, &row);
        assert_eq!((out[0], out[2], out[7]), (row[97], row[99], row[99]));
        // the largest leap there is does not run over
        let (mut out, row) = ([0; 512], [0xFFFFFFFF, 0xFF000000, 0xFF000000]);
        Across::new(512, 0, 256, 2).draw(&mut out, 0, &row);
        assert!(out.windows(2).all(|w| w[1] & 255 <= w[0] & 255) && out[0] == 0xFFFFFFFF && out[511] == 0xFF000000);
        assert!(out[..256].iter().enumerate().all(|(i, p)| (p & 255) as i32 - (255 - i as i32) <= 1));
    }
}
