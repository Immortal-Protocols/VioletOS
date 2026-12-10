//! One frame of an app's movement (device.rs `render_motion`): the app's window over what is
//! round it, from a plan's numbers (app_motion.rs `Look`). It reads frames through `Frame`, so
//! the same code draws on the phone (the surfaces' pool pages) and in the host's tests and
//! timings (plain buffers).
//!
//! Round the window Home is copied, darkened by the plan's `keep` (a packed-channel multiply
//! in the same pass), with the tile's place filled with Home's ground while the window is away.
//! The window samples the app between its pixels (bilinear, from the app's frame or, when the
//! window is small, from that frame made half size by `halve`), so its text and lines move
//! smoothly with it instead of jumping a pixel from frame to frame as nearest sampling made
//! them (the owner, 4 December: "we still have pixel shift"); at its own size it is copied.
//! The tile's face is laid over it by `cover`; going home the app goes first into the tile's
//! plain box (`plain`, its tone `box_tone`), never under the face's name and picture.
pub const W: usize = 720;
pub const H: usize = 1600;

#[cfg(test)]
#[allow(dead_code)]
#[path = "../../services/gpu/proto.rs"]
mod gpu_proto_test;
/// The half-size frame: `halve` makes it, `draw` samples it.
pub const HW: usize = W / 2;
pub const HH: usize = H / 2;

/// A frame of W x H pixels, read a span of a row at a time.
pub trait Frame {
    /// `out.len()` pixels of row `y` from column `x0`.
    fn read(&self, y: usize, x0: usize, out: &mut [u32]);

    /// `out.len()` pixels of row `y` from column `x0`, dimmed by `keep` 32nds (0xff alpha).
    /// Implementations reading from separate memory can fuse the load and dim in a single pass
    /// so `out` is never read back from cache/RAM.
    fn read_dim(&self, y: usize, x0: usize, out: &mut [u32], keep: u32) {
        self.read(y, x0, out);
        if keep < 32 {
            simd::dim_slice(out, keep);
        }
    }
}

impl Frame for [u32] {
    fn read(&self, y: usize, x0: usize, out: &mut [u32]) {
        let at = y * W + x0;
        out.copy_from_slice(&self[at..at + out.len()]);
    }
    fn read_dim(&self, y: usize, x0: usize, out: &mut [u32], keep: u32) {
        let at = y * W + x0;
        if keep < 32 {
            simd::dim_copy(out, &self[at..at + out.len()], keep);
        } else {
            out.copy_from_slice(&self[at..at + out.len()]);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

/// What one frame draws.
#[derive(Clone, Copy, Debug)]
pub struct Plan {
    /// The window, and the tile its face is read from.
    pub rect: Rect,
    pub tile: Rect,
    /// The window's corner (device px).
    pub corner: i32,
    /// The face over the app, 0 to 256 (256: the face alone).
    pub cover: u32,
    /// The tile's plain box between the app and the face, 0 to 256 (a closing: the app goes
    /// into the box's tone before the tile's name and picture come, so the two are never seen
    /// over each other). The app's share is what `cover` and `plain` leave.
    pub plain: u32,
    /// How much of Home's light is kept round the window, in 32nds.
    pub keep: u32,
    /// The tile's place on Home, and Home's ground to fill it with.
    pub hole: Option<(Rect, u32)>,
    /// No tile of its own: the face is what is under the window in place.
    pub in_place: bool,
    /// The rows round the window are drawn already (an app still closing under this one).
    pub over: bool,
    /// The first row drawn (the band's rows are Display's).
    pub band: usize,
    /// Sample the app from its half-size frame (`small` given to `draw`).
    pub small: bool,
    /// Home behind the window at this part of its size, in 1024ths, about the glass's middle
    /// (closeToTile.behind.scale: 0.95 behind a held window, whole as it lands); 1024: as it is.
    pub zoom: u32,
    /// Home's ground: what is round Home made smaller.
    pub ground: u32,
}

/// `a` toward `b` by `w` 256ths (0xff alpha).
#[inline(always)]
fn mix(a: u32, b: u32, w: u32) -> u32 {
    let v = 256 - w;
    let rb = (((a & 0x00ff_00ff) * v + (b & 0x00ff_00ff) * w) >> 8) & 0x00ff_00ff;
    let g = (((a & 0x0000_ff00) * v + (b & 0x0000_ff00) * w) >> 8) & 0x0000_ff00;
    0xff00_0000 | rb | g
}

/// Sample between pixels (`between`) whenever a motion frame scales away from
/// 1:1 (`rw != wi`), avoiding the 4/5 nearest-to-bilinear quality pop while
/// keeping exact 1:1 unscaled frames (`rw == wi`) on the fast copy path.

/// Where the middle of pixel `d` of a window `rw` wide falls in a frame `src` wide, in 256ths
/// of the frame's pixels: its column (at most `src` − 2) and how far toward the next.
#[inline(always)]
fn between(d: i32, src: i32, rw: i32) -> (usize, u32) {
    let f = ((2 * d + 1) as i64 * src as i64 * 128 / rw as i64 - 128).max(0) as i32;
    let i = (f >> 8).min(src - 2);
    let w = if f >> 8 > src - 2 { 255 } else { (f & 255) as u32 };
    (i as usize, w)
}

/// `between` for rows: the window's row `d` falls in the frame's rows by the same scale as its
/// columns (the window is the app at one scale), up to its last row but one (`src_h` − 2). (9
/// December: rows were held at the frame's width, 718: the lower half of every window drawn
/// between pixels repeated one row of the app, a grey box with two lines down it on the phone.)
#[inline(always)]
fn between_rows(d: i32, src_w: i32, rw: i32, src_h: i32) -> (usize, u32) {
    let f = ((2 * d + 1) as i64 * src_w as i64 * 128 / rw as i64 - 128).max(0) as i32;
    let i = (f >> 8).min(src_h - 2);
    let w = if f >> 8 > src_h - 2 { 255 } else { (f & 255) as u32 };
    (i as usize, w)
}

/// A pixel with `keep` 32nds of its light (0xff alpha).
#[inline(always)]
pub fn dim(px: u32, keep: u32) -> u32 {
    0xff00_0000 | ((((px & 0x00ff_00ff) * keep) >> 5) & 0x00ff_00ff) | ((((px & 0x0000_ff00) * keep) >> 5) & 0x0000_ff00)
}

/// Fused single-pass copy + dim (`keep` 32nds, 0xff alpha) from `src` into `dst`.
pub fn dim_copy(dst: &mut [u32], src: &[u32], keep: u32) {
    if keep < 32 {
        simd::dim_copy(dst, src, keep);
    } else {
        let n = dst.len().min(src.len());
        dst[..n].copy_from_slice(&src[..n]);
    }
}

mod scalar {
    use super::{dim, mix};

    #[inline(never)]
    pub fn dim_slice(span: &mut [u32], keep: u32) {
        for p in span.iter_mut() {
            *p = dim(*p, keep);
        }
    }

    #[inline(never)]
    pub fn dim_copy(dst: &mut [u32], src: &[u32], keep: u32) {
        for (d, &s) in dst.iter_mut().zip(src) {
            *d = dim(s, keep);
        }
    }

    #[inline(never)]
    pub fn halve_row(a: &[u32], b: &[u32], out: &mut [u32]) {
        for (c, o) in out.iter_mut().enumerate() {
            let (p, q, s, t) = (a[2 * c], a[2 * c + 1], b[2 * c], b[2 * c + 1]);
            let rb = (((p & 0x00ff_00ff) + (q & 0x00ff_00ff) + (s & 0x00ff_00ff) + (t & 0x00ff_00ff) + 0x0002_0002) >> 2) & 0x00ff_00ff;
            let g = (((p & 0x0000_ff00) + (q & 0x0000_ff00) + (s & 0x0000_ff00) + (t & 0x0000_ff00) + 0x0000_0200) >> 2) & 0x0000_ff00;
            *o = 0xff00_0000 | rb | g;
        }
    }

    /// Mix two packed ARGB rows (`top` toward `below` by `wy` 256ths, `wy` in 1..=255).
    #[inline(never)]
    pub fn mix_rows(top: &[u32], below: &[u32], wy: u32, out: &mut [u32]) {
        for i in 0..out.len() {
            out[i] = mix(top[i], below[i], wy);
        }
    }

    /// Horizontal bilinear sample of `app_row` at `(app_x[x], app_w[x])` for `x in left..right`.
    #[inline(never)]
    pub fn horiz_smooth(app_row: &[u32], app_x: &[u16], app_w: &[u8], left: usize, right: usize, out: &mut [u32]) {
        for (dst, x) in out.iter_mut().zip(left..right) {
            let c = app_x[x] as usize;
            *dst = mix(app_row[c], app_row[c + 1], app_w[x] as u32);
        }
    }

    /// Blend `app_px` (weight `inv`), `face_px` (weight `fw`), and constant `tone` (weight `plain`).
    #[inline(never)]
    pub fn blend_cover(dst: &mut [u32], app_px: &[u32], face_px: &[u32], fw: u32, inv: u32, plain: u32, tone: u32) {
        let (trb, tg) = ((tone & 0x00ff_00ff) * plain, (tone & 0x0000_ff00) * plain);
        for i in 0..dst.len() {
            let p = app_px[i];
            let face = if fw > 0 { face_px[i] } else { 0 };
            let rb = (((face & 0x00ff_00ff) * fw + (p & 0x00ff_00ff) * inv + trb) >> 8) & 0x00ff_00ff;
            let g = (((face & 0x0000_ff00) * fw + (p & 0x0000_ff00) * inv + tg) >> 8) & 0x0000_ff00;
            dst[i] = 0xff00_0000 | rb | g;
        }
    }
}

#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
mod simd {
    use core::arch::aarch64::*;

    #[inline(never)]
    pub fn dim_slice(span: &mut [u32], keep: u32) {
        let n = span.len();
        let mut i = 0usize;
        if n >= 4 {
            unsafe {
                let k = vdup_n_u8(keep as u8);
                let alpha = vdupq_n_u32(0xff00_0000);
                let ptr = span.as_mut_ptr();
                while i + 4 <= n {
                    let v = vld1q_u8(ptr.add(i) as *const u8);
                    let lo = vshrn_n_u16::<5>(vmull_u8(vget_low_u8(v), k));
                    let hi = vshrn_n_u16::<5>(vmull_u8(vget_high_u8(v), k));
                    let packed = vorrq_u32(vreinterpretq_u32_u8(vcombine_u8(lo, hi)), alpha);
                    vst1q_u32(ptr.add(i), packed);
                    i += 4;
                }
            }
        }
        if i < n {
            super::scalar::dim_slice(&mut span[i..], keep);
        }
    }

    /// Fused single-pass load + dim + store so `dst` is write-only.
    #[inline(never)]
    pub fn dim_copy(dst: &mut [u32], src: &[u32], keep: u32) {
        let n = dst.len().min(src.len());
        let mut i = 0usize;
        if n >= 4 {
            unsafe {
                let k = vdup_n_u8(keep as u8);
                let alpha = vdupq_n_u32(0xff00_0000);
                let sp = src.as_ptr();
                let dp = dst.as_mut_ptr();
                while i + 4 <= n {
                    let v = vld1q_u8(sp.add(i) as *const u8);
                    let lo = vshrn_n_u16::<5>(vmull_u8(vget_low_u8(v), k));
                    let hi = vshrn_n_u16::<5>(vmull_u8(vget_high_u8(v), k));
                    let packed = vorrq_u32(vreinterpretq_u32_u8(vcombine_u8(lo, hi)), alpha);
                    vst1q_u32(dp.add(i), packed);
                    i += 4;
                }
            }
        }
        if i < n {
            super::scalar::dim_copy(&mut dst[i..n], &src[i..n], keep);
        }
    }

    #[inline(never)]
    pub fn halve_row(a: &[u32], b: &[u32], out: &mut [u32]) {
        let n = out.len();
        let mut c = 0usize;
        if n >= 4 {
            unsafe {
                let alpha = vdupq_n_u32(0xff00_0000);
                let ap = a.as_ptr();
                let bp = b.as_ptr();
                let op = out.as_mut_ptr();
                while c + 4 <= n {
                    let ab = vld2q_u32(ap.add(2 * c));
                    let cd = vld2q_u32(bp.add(2 * c));
                    let p = vreinterpretq_u8_u32(ab.0);
                    let q = vreinterpretq_u8_u32(ab.1);
                    let s = vreinterpretq_u8_u32(cd.0);
                    let t = vreinterpretq_u8_u32(cd.1);
                    let sum_lo = vaddq_u16(vaddl_u8(vget_low_u8(p), vget_low_u8(q)), vaddl_u8(vget_low_u8(s), vget_low_u8(t)));
                    let sum_hi = vaddq_u16(vaddl_u8(vget_high_u8(p), vget_high_u8(q)), vaddl_u8(vget_high_u8(s), vget_high_u8(t)));
                    let res = vorrq_u32(
                        vreinterpretq_u32_u8(vcombine_u8(vrshrn_n_u16::<2>(sum_lo), vrshrn_n_u16::<2>(sum_hi))),
                        alpha,
                    );
                    vst1q_u32(op.add(c), res);
                    c += 4;
                }
            }
        }
        if c < n {
            super::scalar::halve_row(&a[2 * c..], &b[2 * c..], &mut out[c..]);
        }
    }

    #[inline(never)]
    pub fn mix_rows(top: &[u32], below: &[u32], wy: u32, out: &mut [u32]) {
        let n = out.len();
        let mut i = 0usize;
        if n >= 4 && wy > 0 && wy < 256 {
            unsafe {
                let w = vdup_n_u8(wy as u8);
                let v = vdup_n_u8((256 - wy) as u8);
                let alpha = vdupq_n_u32(0xff00_0000);
                let tp = top.as_ptr();
                let bp = below.as_ptr();
                let op = out.as_mut_ptr();
                while i + 4 <= n {
                    let tv = vld1q_u8(tp.add(i) as *const u8);
                    let bv = vld1q_u8(bp.add(i) as *const u8);
                    let lo = vshrn_n_u16::<8>(vmlal_u8(vmull_u8(vget_low_u8(tv), v), vget_low_u8(bv), w));
                    let hi = vshrn_n_u16::<8>(vmlal_u8(vmull_u8(vget_high_u8(tv), v), vget_high_u8(bv), w));
                    let res = vorrq_u32(vreinterpretq_u32_u8(vcombine_u8(lo, hi)), alpha);
                    vst1q_u32(op.add(i), res);
                    i += 4;
                }
            }
        }
        if i < n {
            super::scalar::mix_rows(&top[i..], &below[i..], wy, &mut out[i..]);
        }
    }

    #[inline(never)]
    pub fn horiz_smooth(app_row: &[u32], app_x: &[u16], app_w: &[u8], left: usize, right: usize, out: &mut [u32]) {
        let n = right - left;
        let mut i = 0usize;
        if n >= 4 {
            unsafe {
                let alpha = vdupq_n_u32(0xff00_0000);
                let c256 = vdupq_n_u16(256);
                let w_idx: uint8x16_t = vld1q_u8([0u8, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3].as_ptr());
                let rp = app_row.as_ptr();
                let wp = app_w.as_ptr();
                let op = out.as_mut_ptr();
                while i + 4 <= n {
                    let x = left + i;
                    let c0 = *app_x.get_unchecked(x) as usize;
                    let c1 = *app_x.get_unchecked(x + 1) as usize;
                    let c2 = *app_x.get_unchecked(x + 2) as usize;
                    let c3 = *app_x.get_unchecked(x + 3) as usize;
                    // Load each (app_row[c], app_row[c + 1]) pair in a single 64-bit load,
                    // then deinterleave into p0 = [p0_0..p0_3] and p1 = [p1_0..p1_3].
                    let ab01 = vreinterpretq_u32_u64(vcombine_u64(
                        vld1_u64(rp.add(c0) as *const u64),
                        vld1_u64(rp.add(c1) as *const u64),
                    ));
                    let ab23 = vreinterpretq_u32_u64(vcombine_u64(
                        vld1_u64(rp.add(c2) as *const u64),
                        vld1_u64(rp.add(c3) as *const u64),
                    ));
                    let p0 = vreinterpretq_u8_u32(vuzp1q_u32(ab01, ab23));
                    let p1 = vreinterpretq_u8_u32(vuzp2q_u32(ab01, ab23));
                    let w4 = core::ptr::read_unaligned(wp.add(x) as *const u32);
                    let w16 = vqtbl1q_u8(vreinterpretq_u8_u32(vdupq_n_u32(w4)), w_idx);
                    let w_lo = vmovl_u8(vget_low_u8(w16));
                    let w_hi = vmovl_u8(vget_high_u8(w16));
                    let v_lo = vsubq_u16(c256, w_lo);
                    let v_hi = vsubq_u16(c256, w_hi);
                    let lo = vshrn_n_u16::<8>(vmlaq_u16(vmulq_u16(vmovl_u8(vget_low_u8(p0)), v_lo), vmovl_u8(vget_low_u8(p1)), w_lo));
                    let hi = vshrn_n_u16::<8>(vmlaq_u16(vmulq_u16(vmovl_u8(vget_high_u8(p0)), v_hi), vmovl_u8(vget_high_u8(p1)), w_hi));
                    let res = vorrq_u32(vreinterpretq_u32_u8(vcombine_u8(lo, hi)), alpha);
                    vst1q_u32(op.add(i), res);
                    i += 4;
                }
            }
        }
        if i < n {
            super::scalar::horiz_smooth(app_row, app_x, app_w, left + i, right, &mut out[i..]);
        }
    }

    #[inline(never)]
    pub fn blend_cover(dst: &mut [u32], app_px: &[u32], face_px: &[u32], fw: u32, inv: u32, plain: u32, tone: u32) {
        let n = dst.len();
        let mut i = 0usize;
        if n >= 4 {
            unsafe {
                let alpha = vdupq_n_u32(0xff00_0000);
                let fw_v = vdupq_n_u16(fw as u16);
                let inv_v = vdupq_n_u16(inv as u16);
                let tone_u8 = vget_low_u8(vreinterpretq_u8_u32(vdupq_n_u32(tone)));
                let t_u16 = vmulq_u16(vmovl_u8(tone_u8), vdupq_n_u16(plain as u16));
                let ap = app_px.as_ptr();
                let fp = face_px.as_ptr();
                let dp = dst.as_mut_ptr();
                if fw > 0 {
                    while i + 4 <= n {
                        let av = vld1q_u8(ap.add(i) as *const u8);
                        let fv = vld1q_u8(fp.add(i) as *const u8);
                        let s_lo = vmlaq_u16(vmlaq_u16(t_u16, vmovl_u8(vget_low_u8(av)), inv_v), vmovl_u8(vget_low_u8(fv)), fw_v);
                        let s_hi = vmlaq_u16(vmlaq_u16(t_u16, vmovl_u8(vget_high_u8(av)), inv_v), vmovl_u8(vget_high_u8(fv)), fw_v);
                        let res = vorrq_u32(vreinterpretq_u32_u8(vcombine_u8(vshrn_n_u16::<8>(s_lo), vshrn_n_u16::<8>(s_hi))), alpha);
                        vst1q_u32(dp.add(i), res);
                        i += 4;
                    }
                } else {
                    while i + 4 <= n {
                        let av = vld1q_u8(ap.add(i) as *const u8);
                        let s_lo = vmlaq_u16(t_u16, vmovl_u8(vget_low_u8(av)), inv_v);
                        let s_hi = vmlaq_u16(t_u16, vmovl_u8(vget_high_u8(av)), inv_v);
                        let res = vorrq_u32(vreinterpretq_u32_u8(vcombine_u8(vshrn_n_u16::<8>(s_lo), vshrn_n_u16::<8>(s_hi))), alpha);
                        vst1q_u32(dp.add(i), res);
                        i += 4;
                    }
                }
            }
        }
        if i < n {
            super::scalar::blend_cover(&mut dst[i..], &app_px[i..], &face_px[i..], fw, inv, plain, tone);
        }
    }
}

#[cfg(not(all(target_arch = "aarch64", target_feature = "neon")))]
use scalar as simd;

/// Rows `rows` of the half-size frame `out` (HW x HH) from `src`: each pixel the mean of the
/// four under it. (Never inlined: its two scratch rows stay out of the caller's frame.)
#[inline(never)]
pub fn halve<F: Frame + ?Sized>(src: &F, out: &mut [u32], rows: core::ops::Range<usize>) {
    let mut a = [0u32; W];
    let mut b = [0u32; W];
    for r in rows {
        if r >= HH {
            break;
        }
        src.read(2 * r, 0, &mut a);
        src.read(2 * r + 1, 0, &mut b);
        let row = &mut out[r * HW..(r + 1) * HW];
        simd::halve_row(&a, &b, row);
    }
}

/// Which of an app's frames the half-size copy (`halve`) was made from, and how far: it is made a
/// part a frame while the window is on its way to small, and drawn from once whole.
#[derive(Clone, Copy, Debug, Default)]
pub struct HalfState {
    owner: u32,
    /// The app's present count when it was begun (the buffer index repeats every two presents).
    frame: u32,
    rows: usize,
    /// It may be drawn from: whole for this use. An app that drew a new frame while its window is
    /// small (a timer, a spinner) has it made again a part a frame while the window goes on
    /// drawing from it (half old, half new for a frame, unseen that small): never back to nearest
    /// sampling and again, which would make the small window flicker between the two.
    whole: bool,
    begun: bool,
}

impl HalfState {
    /// The next `rows` rows of `src` (app `owner`'s `frame`th frame) made half size into `px`
    /// (HW x HH). Whether `px` may be drawn from now.
    pub fn step<F: Frame + ?Sized>(&mut self, px: &mut [u32], owner: u32, frame: u32, src: &F, rows: usize) -> bool {
        if !self.begun || self.owner != owner {
            *self = HalfState { owner, frame, rows: 0, whole: false, begun: true };
        } else if self.frame != frame {
            self.frame = frame;
            self.rows = 0;
        }
        if self.rows < HH {
            let to = (self.rows + rows.max(1)).min(HH);
            halve(src, px, self.rows..to);
            self.rows = to;
        }
        self.whole |= self.rows >= HH;
        self.whole
    }

    /// The window is not small (or there is none): the next use draws from the copy only once it
    /// is whole for that use (made again if the app drew since; at once if it did not).
    pub fn rest(&mut self) {
        self.whole = false;
    }
}

/// Home made smaller behind the window: for each column of the glass the column of Home's frame
/// it shows (−1: round Home, the ground), contiguous run lengths for bulk copy, and the row span
/// Home's frame last read for it.
struct Behind {
    k: f32,
    cols: [i16; W],
    run_end: [u16; W],
    x_lo: usize,
    x_hi: usize,
    row: [u32; W],
    held: usize,
    held_x0: usize,
    held_x1: usize,
    ground: u32,
}

impl Behind {
    fn new(zoom: u32, ground: u32) -> Behind {
        let k = zoom.clamp(512, 1024) as f32 / 1024.0;
        let mut cols = [0i16; W];
        let c = W as f32 / 2.0;
        let mut x_lo = W;
        let mut x_hi = 0usize;
        for (x, col) in cols.iter_mut().enumerate() {
            let sx = c + (x as f32 + 0.5 - c) / k;
            if sx < 0.0 || sx >= W as f32 {
                *col = -1;
            } else {
                *col = sx as i16;
                if x_lo == W {
                    x_lo = x;
                }
                x_hi = x + 1;
            }
        }
        let mut run_end = [0u16; W];
        for x in (x_lo..x_hi).rev() {
            run_end[x] = if x + 1 < x_hi && cols[x + 1] == cols[x] + 1 {
                run_end[x + 1]
            } else {
                (x + 1) as u16
            };
        }
        Behind { k, cols, run_end, x_lo, x_hi, row: [0; W], held: usize::MAX, held_x0: 0, held_x1: 0, ground }
    }

    /// The row of Home's frame row `y` of the glass shows (None: round Home).
    fn source_row(&self, y: usize) -> Option<usize> {
        let c = H as f32 / 2.0;
        let sy = c + (y as f32 + 0.5 - c) / self.k;
        (sy >= 0.0 && sy < H as f32).then_some(sy as usize)
    }

    /// `home_span`, of Home made smaller: nearest pixels dimmed on load into L1-hot `self.row`
    /// and copied in contiguous runs into write-only `row`, with the hole filled pre-dimmed.
    #[inline(never)]
    fn span<F: Frame + ?Sized>(&mut self, home: &F, row: &mut [u32], y: usize, x0: usize, x1: usize, keep: u32, hole: Option<(Rect, u32)>) {
        if x0 >= x1 {
            return;
        }
        let ground_dim = if keep < 32 { dim(self.ground, keep) } else { self.ground };
        match self.source_row(y) {
            None => row[x0..x1].fill(ground_dim),
            Some(sy) => {
                let ix0 = x0.max(self.x_lo).min(x1);
                let ix1 = x1.min(self.x_hi).max(ix0);
                if x0 < ix0 {
                    row[x0..ix0].fill(ground_dim);
                }
                if ix1 < x1 {
                    row[ix1..x1].fill(ground_dim);
                }
                if ix0 >= ix1 {
                    return;
                }
                let sc0 = self.cols[ix0] as usize;
                let sc1 = self.cols[ix1 - 1] as usize + 1;
                if self.held != sy || sc0 < self.held_x0 || sc1 > self.held_x1 {
                    home.read_dim(sy, sc0, &mut self.row[sc0..sc1], keep);
                    self.held = sy;
                    self.held_x0 = sc0;
                    self.held_x1 = sc1;
                }
                let mut x = ix0;
                while x < ix1 {
                    let stop = ix1.min(self.run_end[x] as usize);
                    let sx = self.cols[x] as usize;
                    row[x..stop].copy_from_slice(&self.row[sx..sx + (stop - x)]);
                    x = stop;
                }
                if let Some((h, g)) = hole.filter(|(h, _)| (sy as i32) >= h.y && (sy as i32) < h.y + h.h) {
                    // Find glass columns in `ix0..ix1` whose source column falls inside `h.x..h.x+h.w`.
                    let (hx0, hx1) = (h.x, h.x + h.w);
                    if (self.cols[ix1 - 1] as i32) >= hx0 && (self.cols[ix0] as i32) < hx1 {
                        let a = ix0 + self.cols[ix0..ix1].partition_point(|&c| (c as i32) < hx0);
                        let b = a + self.cols[a..ix1].partition_point(|&c| (c as i32) < hx1);
                        if a < b {
                            row[a..b].fill(if keep < 32 { dim(g, keep) } else { g });
                        }
                    }
                }
            }
        }
    }
}

/// What the glass shows of Home on row `y` round a window drawn by `plan`, into `row` (for the
/// tests: the same rule as `draw`).
pub fn behind_row<F: Frame + ?Sized>(home: &F, plan: &Plan, y: usize, row: &mut [u32]) {
    let keep = plan.keep.min(32);
    if plan.zoom < 1024 {
        Behind::new(plan.zoom, plan.ground).span(home, row, y, 0, W, keep, plan.hole);
    } else {
        home_span(home, row, y, 0, W, keep, plan.hole.map(|(h, g)| (h, dim(g, keep))));
    }
}

/// Home's row `y` from `x0` to `x1` into `row`, with `keep` of its light, and the hole's span of
/// it filled with the ground (already dimmed).
#[inline(never)]
fn home_span<F: Frame + ?Sized>(home: &F, row: &mut [u32], y: usize, x0: usize, x1: usize, keep: u32, hole: Option<(Rect, u32)>) {
    if x0 >= x1 {
        return;
    }
    let span = &mut row[x0..x1];
    home.read_dim(y, x0, span, keep);
    if let Some((h, ground)) = hole {
        if (y as i32) >= h.y && (y as i32) < h.y + h.h {
            let a = (h.x.max(0) as usize).max(x0);
            let b = ((h.x + h.w).clamp(0, W as i32) as usize).min(x1);
            if a < b {
                row[a..b].fill(ground);
            }
        }
    }
}

/// The tone of the tile's own box: the commonest of 49 points inside it (a tile is its box
/// with a name and a picture on it), read from Home's frame.
pub fn box_tone<F: Frame + ?Sized>(home: &F, tile: Rect) -> u32 {
    let mut seen = [(0u32, 0u32); 49];
    let mut kinds = 0;
    let mut px = [0u32; 1];
    for j in 1..=7 {
        for i in 1..=7 {
            let x = (tile.x + tile.w * i / 8).clamp(0, W as i32 - 1) as usize;
            let y = (tile.y + tile.h * j / 8).clamp(0, H as i32 - 1) as usize;
            home.read(y, x, &mut px);
            match seen[..kinds].iter_mut().find(|(c, _)| *c == px[0]) {
                Some((_, n)) => *n += 1,
                None => {
                    seen[kinds] = (px[0], 1);
                    kinds += 1;
                }
            }
        }
    }
    seen[..kinds].iter().max_by_key(|(_, n)| *n).map_or(0xff00_0000, |(c, _)| *c | 0xff00_0000)
}

/// Draw one frame into `dst` (W x H). `app`: the app's frame, None before it has drawn (the face
/// alone); `small`: its half-size frame, when made; `face_row`: the tile's row the face shows at
/// a row of the window.
#[inline(never)]
pub fn draw<A: Frame + ?Sized, B: Frame + ?Sized>(
    dst: &mut [u32],
    plan: &Plan,
    app: Option<&A>,
    home: &B,
    small: Option<&[u32]>,
    face_row: impl Fn(i32) -> i32,
) {
    draw_clipped(dst, plan, None, app, home, small, face_row);
}

/// Draw one frame into `dst` (W x H), optionally restricted to dirty rectangle `clip`.
// (Its scratch rows are kept out of the caller's frame: never inlined.)
#[cfg(small_catalog)]
#[inline(never)]
pub fn draw_clipped<A: Frame + ?Sized, B: Frame + ?Sized>(
    dst: &mut [u32],
    plan: &Plan,
    clip: Option<Rect>,
    app: Option<&A>,
    home: &B,
    _small: Option<&[u32]>,
    _face_row: impl Fn(i32) -> i32,
) {
    let (wi, hi) = (W as i32, H as i32);
    let (cy0, cy1) = match clip {
        Some(c) => (c.y.max(plan.band as i32).clamp(0, hi), (c.y + c.h).clamp(0, hi)),
        None => (plan.band as i32, hi),
    };
    let r = plan.rect;
    let keep = plan.keep.min(32);
    let hole = plan.hole.map(|(h, g)| (h, dim(g, keep)));
    let start = r.x.clamp(0, wi) as usize;
    let end = (r.x + r.w).clamp(start as i32, wi) as usize;
    let rw = r.w.max(1);
    let mut app_row = [0u32; W];
    for y in cy0..cy1 {
        let row = &mut dst[y as usize * W..(y as usize + 1) * W];
        if !plan.over {
            home_span(home, row, y as usize, 0, W, keep, hole);
        }
        if y >= r.y && y < r.y + r.h && start < end {
            if let Some(app) = app {
                let sy = ((y - r.y) * wi / rw).clamp(0, hi - 1) as usize;
                app.read(sy, 0, &mut app_row);
                for x in start..end {
                    let sx = ((x as i32 - r.x) * wi / rw).clamp(0, wi - 1) as usize;
                    row[x] = app_row[sx];
                }
            }
        }
    }
}

/// Draw one frame into `dst` (W x H), optionally restricted to dirty rectangle `clip`.
// (Its scratch rows are kept out of the caller's frame: never inlined.)
#[cfg(not(small_catalog))]
#[inline(never)]
pub fn draw_clipped<A: Frame + ?Sized, B: Frame + ?Sized>(
    dst: &mut [u32],
    plan: &Plan,
    clip: Option<Rect>,
    app: Option<&A>,
    home: &B,
    small: Option<&[u32]>,
    face_row: impl Fn(i32) -> i32,
) {
    let (wi, hi) = (W as i32, H as i32);
    let (cy0, cy1, cx0, cx1) = match clip {
        Some(c) => {
            let y0 = c.y.max(plan.band as i32).clamp(0, hi);
            let y1 = (c.y + c.h).clamp(y0, hi);
            let x0 = c.x.clamp(0, wi) as usize;
            let x1 = (c.x + c.w).clamp(x0 as i32, wi) as usize;
            (y0, y1, x0, x1)
        }
        None => (plan.band as i32, hi, 0usize, W),
    };
    if cy0 >= cy1 || cx0 >= cx1 {
        return;
    }
    let r = plan.rect;
    let tile = plan.tile;
    let start = r.x.clamp(0, wi);
    let end = (r.x + r.w).clamp(start, wi);
    // (no app yet: its share is the face's, but the box keeps its own)
    let plain = plan.plain.min(256);
    let cover = if app.is_none() { 256 - plain } else { plan.cover.min(256 - plain) };
    // The face of a tile on Home grown past it is its box with its name and picture on it: what
    // the tile has no row for, and Home's ground round its corners, are the box's tone (while the
    // window is away from the tile, `hole`; in it, the tile exactly as Home draws it).
    let clean = if cover > 0 && !plan.in_place { plan.hole.map(|(_, g)| g) } else { None };
    // (the box's tone, its share of a pixel weighed once for the frame)
    let tone = if plain > 0 || clean.is_some() { box_tone(home, tile) } else { 0 };
    let keep = plan.keep.min(32);
    let hole = plan.hole.map(|(h, g)| (h, dim(g, keep)));
    // (Home made smaller behind the window: a column map for the frame; never inlined into the
    // rows' loop, Home's own rows read once a row)
    let mut behind = (plan.zoom < 1024 && !plan.over).then(|| Behind::new(plan.zoom, plan.ground));
    // What is under the window in place is its face: darkened as what is round it, or the window
    // would fade into a lighter box than what is round it. (Drawn over a closing below, what is
    // under it is that drawing, darkened already; a tile's face is the tile, which Home keeps
    // whole where it is.)
    let face_keep = if plan.in_place && !plan.over { keep } else { 32 };
    let small = small.filter(|s| plan.small && cover < 256 && s.len() >= HW * HH);
    let rw = r.w.max(1);
    // the frame the app is read from: its own, or half size
    let (src_w, src_h) = if small.is_some() { (HW as i32, HH as i32) } else { (wi, hi) };
    // Between pixels whenever the window is scaled away from 1:1 (or sampled
    // from the half frame), eliminating the 4/5 quality pop on motion frames.
    let smooth = small.is_some() || rw != wi;
    // The columns sampled: the app's (in its frame's pixels, and how far toward the next) and
    // the face's.
    let mut app_x = [0u16; W];
    let mut app_w = [0u8; W];
    let mut cover_x = [0u16; W];
    for x in start..end {
        let (i, w) = if smooth { between(x - r.x, src_w, rw) } else { (((x - r.x) * wi / rw).clamp(0, wi - 1) as usize, 0) };
        // (a weight of 255 is the next pixel's: 256ths kept in a byte)
        app_x[x as usize] = i as u16;
        app_w[x as usize] = w as u8;
        cover_x[x as usize] = if plan.in_place { x as u16 } else { (tile.x + (x - r.x) * tile.w / rw).clamp(0, wi - 1) as u16 };
    }
    // At the beginning of a swipe, most adjacent output pixels sample adjacent source pixels:
    // those runs are found once per frame and each row copied in runs.
    let bulk = cover == 0 && plain == 0 && !smooth && r.w >= wi * 7 / 8;
    let mut run_end = [0u16; W];
    if bulk {
        for x in (start as usize..end as usize).rev() {
            run_end[x] = if x + 1 < end as usize && app_x[x + 1] == app_x[x] + 1 { run_end[x + 1] } else { (x + 1) as u16 };
        }
    }
    let mut app_samples = [0u32; W];
    // The two packed ARGB rows of the app's frame the window's row lies between, kept from row
    // to row so a row read once serves two rows of the window.
    let mut rows = [[0u32; W]; 2];
    let mut held = [usize::MAX; 2];
    let (span0, span1) = if start < end { (app_x[start as usize] as usize, (app_x[end as usize - 1] as usize + 2).min(src_w as usize)) } else { (0, 0) };
    // the app's row of the moment (packed ARGB), plus gathered scratch for blended rows
    let mut app_row = [0u32; W];
    let mut app_out = [0u32; W];
    let mut face_samples = [0u32; W];
    let mut face_out = [0u32; W];
    let mut face_held_cy = usize::MAX;
    let mut face_held_c0 = 0usize;
    let mut face_held_c1 = 0usize;
    let rounded = plan.corner.max(0);
    for y in cy0..cy1 {
        let row = &mut dst[y as usize * W..(y as usize + 1) * W];
        if y < r.y || y >= r.y + r.h || start >= end {
            if !plan.over {
                match behind.as_mut() {
                    Some(b) => b.span(home, row, y as usize, cx0, cx1, keep, plan.hole),
                    None => home_span(home, row, y as usize, cx0, cx1, keep, hole),
                }
            }
            continue;
        }
        let dy = (y - r.y).min(r.y + r.h - 1 - y);
        let mut inset = 0;
        if dy < rounded {
            while inset < rounded && (rounded - inset) * (rounded - inset) + (rounded - dy) * (rounded - dy) > rounded * rounded {
                inset += 1;
            }
        }
        let left = (r.x + inset).clamp(start, end) as usize;
        let right = (r.x + r.w - inset).clamp(left as i32, end) as usize;
        if !plan.over {
            let l1 = left.min(cx1);
            let r0 = right.max(cx0);
            match behind.as_mut() {
                Some(b) => {
                    b.span(home, row, y as usize, cx0, l1, keep, plan.hole);
                    b.span(home, row, y as usize, r0, cx1, keep, plan.hole);
                }
                None => {
                    home_span(home, row, y as usize, cx0, l1, keep, hole);
                    home_span(home, row, y as usize, r0, cx1, keep, hole);
                }
            }
        }
        let wleft = left.max(cx0);
        let wright = right.min(cx1);
        if wleft >= wright {
            continue;
        }
        if !smooth {
            let sy = ((y - r.y) * wi / rw).clamp(0, hi - 1) as usize;
            if bulk {
                if let Some(app) = app {
                    let (a0, a1) = (app_x[wleft] as usize, app_x[wright - 1] as usize + 1);
                    if a1 - a0 == wright - wleft {
                        // 1:1 span: copy directly into `row` in a single read.
                        app.read(sy, a0, &mut row[wleft..wright]);
                    } else {
                        // Single read into L1-hot `app_samples`, then run-copy into `row`
                        // (avoids 60+ `Surface::copy_span` calls per row at s=0.90).
                        app.read(sy, a0, &mut app_samples[a0..a1]);
                        let mut x = wleft;
                        while x < wright {
                            let stop = wright.min(run_end[x] as usize);
                            let sx = app_x[x] as usize;
                            row[x..stop].copy_from_slice(&app_samples[sx..sx + (stop - x)]);
                            x = stop;
                        }
                    }
                }
                continue;
            }
            if cover < 256 {
                if let Some(app) = app {
                    let (a0, a1) = (app_x[wleft] as usize, app_x[wright - 1] as usize + 1);
                    app.read(sy, a0, &mut app_samples[a0..a1]);
                }
            }
        }
        // The two rows the window's row falls between, mixed by how far it lies toward the
        // second, over the columns sampled only (from the first to one past the last).
        let mut smooth_src: Option<usize> = None;
        if smooth && cover < 256 {
            let (sy, wy) = between_rows(y - r.y, src_w, rw, src_h);
            let (a0, a1) = (span0, span1);
            // rows sy and sy + 1 in `rows`, each read at most once while it is needed
            let fetch = |want: usize, rows: &mut [[u32; W]; 2], held: &mut [usize; 2]| -> usize {
                if let Some(k) = held.iter().position(|&h| h == want) {
                    return k;
                }
                // the slot not holding the other row wanted
                let k = if held[0] == want + 1 || held[0] + 1 == want { 1 } else { 0 };
                match small {
                    Some(h) => rows[k][a0..a1].copy_from_slice(&h[want * HW + a0..want * HW + a1]),
                    None => {
                        if let Some(app) = app {
                            app.read(want, a0, &mut rows[k][a0..a1]);
                        }
                    }
                }
                held[k] = want;
                k
            };
            let top = fetch(sy, &mut rows, &mut held);
            if wy > 0 {
                let below = fetch(sy + 1, &mut rows, &mut held);
                simd::mix_rows(&rows[top][a0..a1], &rows[below][a0..a1], wy, &mut app_row[a0..a1]);
            } else {
                smooth_src = Some(top);
            }
        }
        if cover > 0 {
            let (c0, c1) = (cover_x[wleft] as usize, cover_x[wright - 1] as usize + 1);
            if plan.in_place && plan.over {
                // what is under it in place is what the closing below drew into this row
                face_samples[c0..c1].copy_from_slice(&row[c0..c1]);
                face_held_cy = usize::MAX;
            } else if plan.in_place {
                home.read(y.clamp(0, hi - 1) as usize, c0, &mut face_samples[c0..c1]);
                face_held_cy = usize::MAX;
            } else {
                let fy = face_row(y);
                let outside = fy < tile.y || fy >= tile.y + tile.h;
                match clean {
                    Some(_) if outside => {
                        if face_held_cy != usize::MAX - 1 || c0 < face_held_c0 || c1 > face_held_c1 {
                            face_samples[c0..c1].fill(tone);
                            face_held_cy = usize::MAX - 1;
                            face_held_c0 = c0;
                            face_held_c1 = c1;
                        }
                    }
                    _ => {
                        let cy = fy.clamp(tile.y, tile.y + tile.h - 1).clamp(0, hi - 1) as usize;
                        if cy != face_held_cy || c0 < face_held_c0 || c1 > face_held_c1 {
                            home.read(cy, c0, &mut face_samples[c0..c1]);
                            if let Some(g) = clean {
                                let g_op = g | 0xff00_0000;
                                for p in face_samples[c0..c1].iter_mut() {
                                    if *p | 0xff00_0000 == g_op {
                                        *p = tone;
                                    }
                                }
                            }
                            face_held_cy = cy;
                            face_held_c0 = c0;
                            face_held_c1 = c1;
                        }
                    }
                }
            }
        }
        let wn = wright - wleft;
        let smooth_row: &[u32] = match smooth_src {
            Some(k) => &rows[k],
            None => &app_row,
        };
        if cover == 0 && plain == 0 {
            if smooth {
                simd::horiz_smooth(smooth_row, &app_x, &app_w, wleft, wright, &mut row[wleft..wright]);
            } else {
                for x in wleft..wright {
                    row[x] = app_samples[app_x[x] as usize];
                }
            }
        } else if cover == 256 {
            for x in wleft..wright {
                row[x] = face_samples[cover_x[x] as usize];
            }
            if face_keep < 32 {
                simd::dim_slice(&mut row[wleft..wright], face_keep);
            }
        } else if cover == 0 && plain == 256 {
            row[wleft..wright].fill(tone);
        } else {
            let inv = 256 - cover - plain;
            let fw = cover * face_keep / 32;
            if inv > 0 {
                if smooth {
                    simd::horiz_smooth(smooth_row, &app_x, &app_w, wleft, wright, &mut app_out[..wn]);
                } else {
                    for (dst, x) in app_out[..wn].iter_mut().zip(wleft..wright) {
                        *dst = app_samples[app_x[x] as usize];
                    }
                }
            }
            let face_slice: &[u32] = if fw > 0 {
                if plan.in_place {
                    &face_samples[wleft..wright]
                } else {
                    for (dst, x) in face_out[..wn].iter_mut().zip(wleft..wright) {
                        *dst = face_samples[cover_x[x] as usize];
                    }
                    &face_out[..wn]
                }
            } else {
                &face_out[..wn]
            };
            simd::blend_cover(&mut row[wleft..wright], &app_out[..wn], face_slice, fw, inv, plain, tone);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::vec::Vec;

    fn frame(seed: u32) -> Vec<u32> {
        (0..W * H).map(|i| 0xff00_0000 | ((i as u32).wrapping_mul(2_654_435_761).wrapping_add(seed) & 0x00ff_ffff)).collect()
    }
    fn plan(rect: Rect) -> Plan {
        Plan { rect, tile: Rect { x: 24, y: 700, w: 328, h: 330 }, corner: 0, cover: 0, plain: 0, keep: 32, hole: None, in_place: false, over: false, band: 0, small: false, zoom: 1024, ground: 0xff00_0000 }
    }

    #[test]
    fn round_the_window_home_is_kept_or_darkened_and_nothing_else_changes() {
        let (app, home) = (frame(1), frame(2));
        let rect = Rect { x: 100, y: 300, w: 400, h: 889 };
        let hole = Rect { x: 24, y: 1300, w: 328, h: 160 };
        // (under SMOOTH_BELOW: between pixels)
        let ground = 0xff20_3040;
        for keep in [32u32, 16, 26] {
            let mut dst = vec![0u32; W * H];
            let p = Plan { keep, hole: Some((hole, ground)), ..plan(rect) };
            draw(&mut dst, &p, Some(&app[..]), &home[..], None, |y| y);
            for y in 0..H as i32 {
                for x in 0..W as i32 {
                    let inside = x >= rect.x && x < rect.x + rect.w && y >= rect.y && y < rect.y + rect.h;
                    let at = y as usize * W + x as usize;
                    let in_hole = x >= hole.x && x < hole.x + hole.w && y >= hole.y && y < hole.y + hole.h;
                    if inside {
                        // between the four pixels round where its middle falls
                        let (sx, wx) = between(x - rect.x, W as i32, rect.w);
                        let (sy, wy) = between_rows(y - rect.y, W as i32, rect.w, H as i32);
                        let a = |c: usize, r: usize| app[r * W + c];
                        let left = mix(a(sx, sy), a(sx, sy + 1), wy);
                        let right = mix(a(sx + 1, sy), a(sx + 1, sy + 1), wy);
                        assert_eq!(dst[at], mix(left, right, wx), "the app at {x},{y}");
                    } else if in_hole {
                        assert_eq!(dst[at], dim(ground, keep), "the ground at {x},{y}");
                    } else {
                        assert_eq!(dst[at], dim(home[at], keep), "Home at {x},{y}");
                    }
                }
            }
        }
        assert_eq!(dim(0xffff_ffff, 32), 0xffff_ffff);
        assert_eq!(dim(0xff80_4020, 16), 0xff40_2010);
    }

    #[test]
    fn a_small_window_is_sampled_from_the_half_frame_and_holds_still_on_a_thin_line() {
        // a frame of one-pixel lines (text, rules): drawn small by nearest sampling, a line is
        // seen or not by where the window stands, and flickers as it moves a pixel; from the
        // half frame its light is shared with its neighbour and stays
        let mut app = vec![0xff00_0000u32; W * H];
        for y in (0..H).step_by(7) {
            app[y * W..(y + 1) * W].fill(0xffff_ffff);
        }
        let home = frame(3);
        let mut half = vec![0u32; HW * HH];
        halve(&app[..], &mut half, 0..HH);
        let light = |small: bool, top: i32| {
            let mut dst = vec![0u32; W * H];
            let rect = Rect { x: 180, y: top, w: 360, h: 800 };
            let p = Plan { small, ..plan(rect) };
            draw(&mut dst, &p, Some(&app[..]), &home[..], Some(&half), |y| y);
            // the light in a band of the window's rows, in its own place
            (0..40).map(|k| dst[(top as usize + 200 + k) * W + 360] & 0xff).sum::<u32>()
        };
        let swing = |small: bool| {
            let l: Vec<u32> = (0..8).map(|k| light(small, 300 + k)).collect();
            l.iter().max().unwrap() - l.iter().min().unwrap()
        };
        assert!(swing(true) * 3 < swing(false).max(1), "half frame {} against nearest {}", swing(true), swing(false));
    }

    /// A one-pixel line in the app, the window shrinking a pixel a frame: where the line is
    /// drawn (its weighted middle) moves on smoothly, never back and never by more than a
    /// little over the window's own change; nearest sampling made it stand still and then
    /// jump (the owner, 4 December: pixel shift).
    #[test]
    fn a_line_in_a_shrinking_window_glides() {
        let mut app = vec![0xff00_0000u32; W * H];
        for y in 0..H {
            app[y * W + 500] = 0xffff_ffff;
        }
        let home = vec![0xff00_0000u32; W * H];
        let mut was: Option<f32> = None;
        for w in (460..560).rev() {
            let rect = Rect { x: 0, y: 0, w, h: 1200 };
            let mut dst = vec![0u32; W * H];
            draw(&mut dst, &plan(rect), Some(&app[..]), &home[..], None, |y| y);
            let row = &dst[700 * W..701 * W];
            let (mut sum, mut at) = (0.0f32, 0.0f32);
            for (x, &p) in row.iter().enumerate() {
                let v = (p & 0xff) as f32;
                sum += v;
                at += v * x as f32;
            }
            let middle = at / sum;
            let exact = (500.5 * w as f32 / W as f32) - 0.5;
            assert!((middle - exact).abs() < 0.35, "w {w}: drawn at {middle}, belongs at {exact}");
            if let Some(m) = was {
                assert!(m - middle >= 0.0 && m - middle < 1.1, "w {w}: {m} to {middle}");
            }
            was = Some(middle);
        }
    }

    #[test]
    fn the_face_and_the_app_are_blended_by_the_cover() {
        let (app, home) = (frame(4), frame(5));
        let rect = Rect { x: 24, y: 700, w: 328, h: 330 };
        let mut dst = vec![0u32; W * H];
        draw(&mut dst, &Plan { cover: 256, ..plan(rect) }, Some(&app[..]), &home[..], None, |y| y);
        // at the tile, the face alone is Home's own tile: the frame is Home's, exactly
        assert!(dst == home, "the window in its tile is the tile");
        // with no app yet, the face whatever the cover
        let mut a = vec![0u32; W * H];
        draw(&mut a, &Plan { cover: 0, ..plan(rect) }, None::<&[u32]>, &home[..], None, |y| y);
        assert!(a == home);
    }

    /// Going home the app goes into the tile's plain box, and the face comes out of the box: the
    /// app is never under the face (9 December: Settings' name twice, offset, as it closed).
    #[test]
    fn the_app_goes_into_the_tiles_box_before_its_face_comes() {
        let tile = Rect { x: 24, y: 700, w: 328, h: 330 };
        // Home: the ground, the tile's box in its tone with a name on it; the app: blue 0xaa
        let tone = 0xffef_efef;
        let mut home = vec![0xffff_ffffu32; W * H];
        for y in tile.y..tile.y + tile.h {
            for x in tile.x..tile.x + tile.w {
                let name = y < tile.y + 40 && x < tile.x + 120 && (x + y) % 3 == 0;
                home[y as usize * W + x as usize] = if name { 0xff30_3030 } else { tone };
            }
        }
        assert_eq!(box_tone(&home[..], tile), tone);
        let app: Vec<u32> = (0..W * H).map(|i| 0xff00_0000 | ((i as u32 * 7) & 0xff) << 16 | 0xaa).collect();
        let rect = Rect { x: 20, y: 690, w: 340, h: 350 };
        let mut dst = vec![0u32; W * H];
        let at = |d: &[u32]| d[(rect.y + 100) as usize * W + (rect.x + 100) as usize];
        // all the box: its tone, nothing of the app nor the face
        draw(&mut dst, &Plan { cover: 0, plain: 256, ..plan(rect) }, Some(&app[..]), &home[..], None, |y| y);
        assert!((rect.y..rect.y + rect.h).all(|y| (rect.x..rect.x + rect.w).all(|x| dst[y as usize * W + x as usize] == tone)));
        // half the box, half the app: the app's blue goes toward the box's
        draw(&mut dst, &Plan { cover: 0, plain: 128, ..plan(rect) }, Some(&app[..]), &home[..], None, |y| y);
        assert_eq!(at(&dst) & 0xff, (0xaa + 0xef) / 2);
        // the face out of the box: what is not the name is the box's tone exactly
        draw(&mut dst, &Plan { cover: 128, plain: 128, ..plan(tile) }, Some(&app[..]), &home[..], None, |y| y);
        assert_eq!(dst[(tile.y + 200) as usize * W + (tile.x + 200) as usize], tone, "no app under the face");
    }

    /// A tile's face grown past the tile is its box with its name on it: no row of the tile's
    /// edge repeated down the window, no ground of its round corners inside the window; at the
    /// tile itself it is the tile exactly (9 December: notches of the ground down the window's
    /// sides as an app opened out of a short tile).
    #[test]
    fn a_grown_face_is_the_tiles_box_with_its_name_and_nothing_of_the_ground() {
        let (tile, ground, tone, name) = (Rect { x: 24, y: 1270, w: 332, h: 162 }, 0xffff_ffffu32, 0xffef_efef, 0xff30_3030);
        let mut home = vec![ground; W * H];
        for y in tile.y..tile.y + tile.h {
            for x in tile.x..tile.x + tile.w {
                let (dx, dy) = ((x - tile.x).min(tile.x + tile.w - 1 - x), (y - tile.y).min(tile.y + tile.h - 1 - y));
                // round corners of 40: the ground outside them
                let off = dx < 40 && dy < 40 && (40 - dx) * (40 - dx) + (40 - dy) * (40 - dy) > 1600;
                let label = (60..70).contains(&(y - tile.y)) && (48..140).contains(&(x - tile.x));
                home[y as usize * W + x as usize] = if off { ground } else if label { name } else { tone };
            }
        }
        let rect = Rect { x: 20, y: 1200, w: 380, h: 250 };
        let k = tile.w as f32 / rect.w as f32;
        let face = |y: i32| {
            let fy = ((y - rect.y) as f32 * k) as i32;
            let height = (rect.h as f32 * k) as i32;
            tile.y + fy - (height - tile.h) / 2
        };
        let mut dst = vec![0u32; W * H];
        let p = Plan { cover: 256, tile, hole: Some((tile, ground)), ..plan(rect) };
        draw(&mut dst, &p, None::<&[u32]>, &home[..], None, face);
        let mut named = 0;
        for y in rect.y..rect.y + rect.h {
            for x in rect.x..rect.x + rect.w {
                let px = dst[y as usize * W + x as usize];
                assert!(px == tone || px == name || (px & 0xff) < 0xff, "ground inside the grown face at {x},{y}: {px:08x}");
                assert_ne!(px, ground, "at {x},{y}");
                named += (px == name) as u32;
            }
        }
        assert!(named > 0, "its name is on it");
        // in its tile, the tile exactly as Home draws it, its corners' ground and all
        draw(&mut dst, &Plan { cover: 256, tile, ..plan(tile) }, None::<&[u32]>, &home[..], None, |y| y);
        assert!(dst == home);
    }

    #[test]
    fn the_half_frame_is_never_drawn_stale_and_never_toggles_while_in_use() {
        let (a, b) = (frame(10), frame(11));
        let (mut half, mut want) = (vec![0u32; HW * HH], vec![0u32; HW * HH]);
        let mut s = HalfState::default();
        // made in two parts: drawn from only once whole
        assert!(!s.step(&mut half, 7, 1, &a[..], HH / 2));
        assert!(s.step(&mut half, 7, 1, &a[..], HH / 2));
        halve(&a[..], &mut want, 0..HH);
        assert!(half == want);
        // the app draws a new frame while its window is small: made again, drawn from all along
        // (no frame goes back to nearest sampling)
        assert!(s.step(&mut half, 7, 2, &b[..], HH / 2));
        assert!(s.step(&mut half, 7, 2, &b[..], HH / 2));
        halve(&b[..], &mut want, 0..HH);
        assert!(half == want);
        // the window big again, then small in the next swipe: the same frame is drawn from at
        // once; one drawn since (even into the same buffer) only once made again whole
        s.rest();
        assert!(s.step(&mut half, 7, 2, &b[..], HH / 2), "nothing new: at once");
        s.rest();
        assert!(!s.step(&mut half, 7, 4, &a[..], HH / 2), "a later frame: not the old copy");
        assert!(s.step(&mut half, 7, 4, &a[..], HH / 2));
        halve(&a[..], &mut want, 0..HH);
        assert!(half == want);
        // another app: made from the start
        assert!(!s.step(&mut half, 8, 4, &b[..], HH / 2));
    }

    #[test]
    fn a_window_fading_into_what_is_under_it_in_place_is_no_lighter_than_round_it() {
        // (an app with no tile of its own goes home into the middle: its face is what is under
        // it, darkened as everything round it is, so no lighter box shows while it fades)
        let (app, home) = (frame(8), frame(9));
        let rect = Rect { x: 200, y: 600, w: 320, h: 400 };
        for keep in [32u32, 29, 20] {
            let mut dst = vec![0u32; W * H];
            let p = Plan { cover: 256, keep, in_place: true, ..plan(rect) };
            draw(&mut dst, &p, Some(&app[..]), &home[..], None, |y| y);
            assert!(dst.iter().zip(&home).all(|(d, h)| *d == dim(*h, keep)), "keep {keep}: the window is Home darkened as round it");
        }
    }

    #[test]
    fn neon_kernels_are_pixel_exact_with_scalar() {
        let a = frame(101);
        let b = frame(202);
        for len in [0usize, 1, 2, 3, 4, 5, 7, 8, 15, 16, 63, 720] {
            for keep in [0u32, 1, 15, 16, 21, 31, 32] {
                let mut got = a[..len].to_vec();
                let mut want = a[..len].to_vec();
                simd::dim_slice(&mut got, keep);
                scalar::dim_slice(&mut want, keep);
                assert_eq!(got, want, "dim_slice len={len} keep={keep}");
            }
            for wy in [1u32, 17, 128, 255] {
                let mut got = vec![0u32; len];
                let mut want = vec![0u32; len];
                simd::mix_rows(&a[..len], &b[..len], wy, &mut got);
                scalar::mix_rows(&a[..len], &b[..len], wy, &mut want);
                assert_eq!(got, want, "mix_rows len={len} wy={wy}");
            }
            for &(fw, inv, plain) in &[(0u32, 128u32, 128u32), (128, 128, 0), (96, 80, 80), (64, 0, 192), (0, 0, 256)] {
                let mut got = vec![0u32; len];
                let mut want = vec![0u32; len];
                let tone = 0xffef_e8dc;
                simd::blend_cover(&mut got, &a[..len], &b[..len], fw, inv, plain, tone);
                scalar::blend_cover(&mut want, &a[..len], &b[..len], fw, inv, plain, tone);
                assert_eq!(got, want, "blend_cover len={len} fw={fw} inv={inv} plain={plain}");
            }
        }
        for half_len in [0usize, 1, 3, 4, 5, 7, 360] {
            let mut got = vec![0u32; half_len];
            let mut want = vec![0u32; half_len];
            simd::halve_row(&a[..half_len * 2], &b[..half_len * 2], &mut got);
            scalar::halve_row(&a[..half_len * 2], &b[..half_len * 2], &mut want);
            assert_eq!(got, want, "halve_row len={half_len}");
        }
        // Horizontal bilinear smooth vs scalar
        let mut app_x = [0u16; W];
        let mut app_w = [0u8; W];
        for x in 0..W {
            let (i, w) = between(x as i32, W as i32, 413);
            app_x[x] = i as u16;
            app_w[x] = w as u8;
        }
        for (left, right) in [(0usize, 1), (0, 3), (0, 4), (3, 19), (17, 413)] {
            let mut got = vec![0u32; right - left];
            let mut want = vec![0u32; right - left];
            simd::horiz_smooth(&a[..W], &app_x, &app_w, left, right, &mut got);
            scalar::horiz_smooth(&a[..W], &app_x, &app_w, left, right, &mut want);
            assert_eq!(got, want, "horiz_smooth {left}..{right}");
        }
    }

    #[test]
    fn draw_clipped_union_matches_full_screen_draw() {
        let (app, home) = (frame(31), frame(32));
        let prev = Rect { x: 80, y: 240, w: 360, h: 780 };
        let curr = Rect { x: 40, y: 420, w: 330, h: 600 };
        let ux0 = prev.x.min(curr.x);
        let uy0 = prev.y.min(curr.y);
        let ux1 = (prev.x + prev.w).max(curr.x + curr.w);
        let uy1 = (prev.y + prev.h).max(curr.y + curr.h);
        let dirty = Rect { x: ux0, y: uy0, w: ux1 - ux0, h: uy1 - uy0 };

        let mut clipped = vec![0u32; W * H];
        let p_prev = Plan { corner: 28, cover: 64, keep: 32, hole: None, ..plan(prev) };
        let p_curr = Plan { corner: 24, cover: 128, keep: 32, hole: None, ..plan(curr) };
        draw(&mut clipped, &p_prev, Some(&app[..]), &home[..], None, |y| y);
        draw_clipped(&mut clipped, &p_curr, Some(dirty), Some(&app[..]), &home[..], None, |y| y);

        let mut full = vec![0u32; W * H];
        draw(&mut full, &p_curr, Some(&app[..]), &home[..], None, |y| y);
        assert_eq!(clipped, full, "dirty-rect draw must be pixel-identical to full-screen draw");

        // Also verify dirty-rect + zoomed/dimmed/hole background (SWIPE_CARD close path).
        let hole = Some((Rect { x: 24, y: 700, w: 328, h: 330 }, 0xff10_2030));
        let p_prev_z = Plan { corner: 28, cover: 64, keep: 21, zoom: 973, hole, ..plan(prev) };
        let p_curr_z = Plan { corner: 24, cover: 128, keep: 21, zoom: 973, hole, ..plan(curr) };
        let mut clipped_z = vec![0u32; W * H];
        draw(&mut clipped_z, &p_prev_z, Some(&app[..]), &home[..], None, |y| y);
        draw_clipped(&mut clipped_z, &p_curr_z, Some(dirty), Some(&app[..]), &home[..], None, |y| y);
        let mut full_z = vec![0u32; W * H];
        draw(&mut full_z, &p_curr_z, Some(&app[..]), &home[..], None, |y| y);
        assert_eq!(clipped_z, full_z, "dirty-rect draw with zoom+dim+hole must be pixel-identical");
    }

    #[test]
    fn behind_span_run_copy_matches_scalar_reference() {
        let home = frame(55);
        let hole = Some((Rect { x: 24, y: 700, w: 328, h: 330 }, 0xff11_2233));
        let ground = 0xff05_0607;
        for (zoom, keep) in [(973u32, 21u32), (998, 32), (960, 17)] {
            let mut b = Behind::new(zoom, ground);
            let k = zoom.clamp(512, 1024) as f32 / 1024.0;
            let (cx, cy) = (W as f32 / 2.0, H as f32 / 2.0);
            for y in [0usize, 15, 40, 700, 850, 1560, 1599] {
                let mut got = vec![0u32; W];
                // Split row into left and right spans as `draw` does around a window.
                b.span(&home[..], &mut got, y, 0, 123, keep, hole);
                b.span(&home[..], &mut got, y, 541, W, keep, hole);
                let sy_f = cy + (y as f32 + 0.5 - cy) / k;
                let sy = (sy_f >= 0.0 && sy_f < H as f32).then_some(sy_f as usize);
                for x in (0..123).chain(541..W) {
                    let want = match sy {
                        None => dim(ground, keep),
                        Some(sy) => {
                            let sx_f = cx + (x as f32 + 0.5 - cx) / k;
                            let px = if sx_f < 0.0 || sx_f >= W as f32 {
                                ground
                            } else {
                                let sx = sx_f as usize;
                                match hole {
                                    Some((h, g)) if (sy as i32) >= h.y && (sy as i32) < h.y + h.h && (sx as i32) >= h.x && (sx as i32) < h.x + h.w => g,
                                    _ => home[sy * W + sx],
                                }
                            };
                            if keep < 32 { dim(px, keep) } else { px }
                        }
                    };
                    assert_eq!(got[x], want, "Behind::span zoom={zoom} keep={keep} y={y} x={x}");
                }
            }
        }
    }

    /// Mac timings of one frame (`cargo`-less: rustc --test -O ... -- --ignored --nocapture).
    #[test]
    #[ignore]
    fn timings() {
        let (app, home) = (frame(6), frame(7));
        let mut half = vec![0u32; HW * HH];
        let mut dst = vec![0u32; W * H];
        let hole = Some((Rect { x: 24, y: 700, w: 328, h: 330 }, 0xff10_1010));
        let cases = [
            ("drag start s 0.95, no dim (bulk)", Plan { rect: Rect { x: 18, y: 0, w: 684, h: 1520 }, keep: 32, ..plan(Rect { x: 0, y: 0, w: 0, h: 0 }) }),
            ("drag start s 0.95, dimmed", Plan { rect: Rect { x: 18, y: 0, w: 684, h: 1520 }, keep: 17, ..plan(Rect { x: 0, y: 0, w: 0, h: 0 }) }),
            ("held s 0.7, dimmed, hole, corner", Plan { rect: Rect { x: 108, y: 224, w: 504, h: 1120 }, keep: 21, corner: 34, hole, ..plan(Rect { x: 0, y: 0, w: 0, h: 0 }) }),
            ("held s 0.45, half frame, hole", Plan { rect: Rect { x: 198, y: 400, w: 324, h: 720 }, keep: 25, corner: 22, hole, small: true, ..plan(Rect { x: 0, y: 0, w: 0, h: 0 }) }),
            ("held s 0.45, nearest", Plan { rect: Rect { x: 198, y: 400, w: 324, h: 720 }, keep: 25, corner: 22, hole, small: false, ..plan(Rect { x: 0, y: 0, w: 0, h: 0 }) }),
            ("flight, face blended", Plan { rect: Rect { x: 60, y: 500, w: 400, h: 600 }, keep: 28, corner: 20, cover: 128, hole, small: true, ..plan(Rect { x: 0, y: 0, w: 0, h: 0 }) }),
            ("flight into the middle, in place, dimmed", Plan { rect: Rect { x: 160, y: 500, w: 400, h: 890 }, keep: 28, corner: 20, cover: 128, in_place: true, small: true, ..plan(Rect { x: 0, y: 0, w: 0, h: 0 }) }),
        ];
        let n = 200;
        let t = std::time::Instant::now();
        for _ in 0..n {
            halve(&app[..], &mut half, 0..HH);
        }
        println!("halve, the whole frame: {:.3} ms", t.elapsed().as_secs_f64() * 1e3 / n as f64);
        for (name, p) in cases {
            let t = std::time::Instant::now();
            for _ in 0..n {
                draw(&mut dst, &p, Some(&app[..]), &home[..], Some(&half), |y| y);
            }
            println!("{name}: {:.3} ms a frame", t.elapsed().as_secs_f64() * 1e3 / n as f64);
        }
    }

    #[test]
    fn scaled_above_four_fifths_uses_bilinear_without_quality_pop() {
        let (app, home) = (frame(11), frame(12));
        // 600px > 576px (previously nearest under SMOOTH_BELOW = 4/5): now smoothly interpolated.
        let rect = Rect { x: 60, y: 100, w: 600, h: 1333 };
        let mut dst = vec![0u32; W * H];
        let p = Plan { rect, keep: 32, ..plan(rect) };
        draw(&mut dst, &p, Some(&app[..]), &home[..], None, |y| y);
        let y = 500;
        let x = 200;
        let (sx, wx) = between(x - rect.x, W as i32, rect.w);
        let (sy, wy) = between_rows(y - rect.y, W as i32, rect.w, H as i32);
        let a = |c: usize, r: usize| app[r * W + c];
        let want = mix(mix(a(sx, sy), a(sx, sy + 1), wy), mix(a(sx + 1, sy), a(sx + 1, sy + 1), wy), wx);
        assert_eq!(dst[y as usize * W + x as usize], want);
    }

    #[test]
    fn gpu_proto_fence_and_motion_cmd_bounds() {
        use super::gpu_proto_test;
        assert!(gpu_proto_test::fence_is_submitted(0, 0));
        assert!(gpu_proto_test::fence_is_submitted(5, 5));
        assert!(!gpu_proto_test::fence_is_submitted(6, 5));
        assert!(!gpu_proto_test::fence_is_submitted(u32::MAX, 10));
        assert!(core::mem::size_of::<gpu_proto_test::MotionGpuCmd>() <= gpu_proto_test::WINDOW_BYTES);
        assert_eq!(gpu_proto_test::COMP_MAX_QUADS, 64);
    }
}
