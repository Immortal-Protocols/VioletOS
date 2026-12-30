//! The loops over pixels: what the runtime does to rows of the glass while windows move
//! (motion_draw.rs) and the top edge lies over a page (toplayer.rs).
//!
//! **Compiled by itself.** The runtime is built small (`-Copt-level=z`) and for memory in which an
//! access across a boundary faults (`strict-align`: the devices' registers). For these loops both are
//! ruin: a store of four pixels became four stores of one, by way of the stack, and the middle of a
//! loop calls to pieces shared with other code. On AArch64 image/packages/build.py therefore compiles
//! this file once more, for speed (`pixels_alone`), and links it to the runtime, which then only calls
//! it (`pixels_apart`). Everything here works on ordinary memory, never on a device's.
//! On the Moto G Play a frame of an opening took 12 to 14 ms, the first 21, and a refresh has 16.7
//! (25 December, the owner: "it is not really smooth"); now 7, the first 8.
//!
//! **One truth.** `scalar` says what each loop does, pixel by pixel; it is what 32-bit builds run and
//! what every other version is held to, to the bit (the tests below).

/// `a` toward `b` by `w` 256ths (0xff alpha).
#[inline(always)]
pub fn mix(a: u32, b: u32, w: u32) -> u32 {
    let v = 256 - w;
    let rb = (((a & 0x00ff_00ff) * v + (b & 0x00ff_00ff) * w) >> 8) & 0x00ff_00ff;
    let g = (((a & 0x0000_ff00) * v + (b & 0x0000_ff00) * w) >> 8) & 0x0000_ff00;
    0xff00_0000 | rb | g
}

/// `a` toward `b` by `w` of `1 << shift`, rounded (for pictures read larger than they are).
#[inline(always)]
pub fn between(a: u32, b: u32, w: u32, shift: u32) -> u32 {
    let v = (1 << shift) - w;
    let half = 1u32 << (shift - 1);
    let at = |s: u32| (((a >> s & 255) * v + (b >> s & 255) * w + half) >> shift) << s;
    at(0) | at(8) | at(16) | at(24)
}

/// The mean of four.
#[inline(always)]
fn four(p: u32, q: u32, s: u32, t: u32) -> u32 {
    let rb = (((p & 0x00ff_00ff) + (q & 0x00ff_00ff) + (s & 0x00ff_00ff) + (t & 0x00ff_00ff) + 0x0002_0002) >> 2) & 0x00ff_00ff;
    let g = (((p & 0x0000_ff00) + (q & 0x0000_ff00) + (s & 0x0000_ff00) + (t & 0x0000_ff00) + 0x0000_0200) >> 2) & 0x0000_ff00;
    0xff00_0000 | rb | g
}

/// `keep` 256ths of a pixel's light.
#[inline(always)]
fn back(p: u32, keep: u32) -> u32 {
    let rb = ((p & 0x00ff_00ff) * keep >> 8) & 0x00ff_00ff;
    let g = ((p & 0x0000_ff00) * keep >> 8) & 0x0000_ff00;
    0xff00_0000 | rb | g
}

/// `s`, multiplied by its opacity already, over `d`.
#[inline(always)]
fn over(d: u32, s: u32) -> u32 {
    let a = s >> 24;
    if a == 0 {
        return d;
    }
    let left = 256 - a - (a >> 7);
    let rb = ((d & 0x00ff_00ff) * left >> 8) & 0x00ff_00ff;
    let g = ((d & 0x0000_ff00) * left >> 8) & 0x0000_ff00;
    0xff00_0000 | ((s & 0x00ff_ffff) + (rb | g))
}

/// Each channel of a pixel into its sum, out of it, and the mean of what the sum has.
#[inline(always)]
unsafe fn mean_one(sums: *mut u16, come: u32, go: u32, r: i16) -> u32 {
    let mut px = 0;
    for c in 0..4 {
        let s = sums.add(c);
        *s = (*s).wrapping_add((come >> (8 * c) & 255) as u16).wrapping_sub((go >> (8 * c) & 255) as u16);
        px |= (((2 * *s as u32 * r as u32 + 0x8000) >> 16) & 255) << (8 * c);
    }
    px
}

/// Pixel by pixel.
#[cfg(not(pixels_alone))]
#[cfg_attr(pixels_apart, allow(dead_code))]
pub mod scalar {
    use super::*;

    pub fn copy(dst: &mut [u32], src: &[u32]) {
        let n = dst.len().min(src.len());
        dst[..n].copy_from_slice(&src[..n]);
    }
    pub fn fill(dst: &mut [u32], c: u32) {
        for p in dst.iter_mut() {
            *p = c;
        }
    }
    pub fn dim(px: &mut [u32], keep: u32) {
        for p in px.iter_mut() {
            *p = mix(0, *p, keep);
        }
    }
    pub fn toward(px: &mut [u32], c: u32, w: u32) {
        for p in px.iter_mut() {
            *p = mix(*p, c, w);
        }
    }
    pub fn mix_rows(a: &[u32], b: &[u32], w: u32, out: &mut [u32]) {
        for ((o, &a), &b) in out.iter_mut().zip(a).zip(b) {
            *o = mix(a, b, w);
        }
    }
    pub fn blend(px: &mut [u32], other: &[u32], w: u32) {
        for (p, &o) in px.iter_mut().zip(other) {
            *p = mix(*p, o, w);
        }
    }
    pub fn unlike(a: &[u32], b: &[u32], most: u8) -> u64 {
        let differs = |(a, b): (&u32, &u32)| (0..4).any(|c| (a >> (8 * c) & 255).abs_diff(b >> (8 * c) & 255) > u32::from(most));
        a.chunks_exact(16).zip(b.chunks_exact(16)).take(64).enumerate().fold(0, |bits, (k, (a, b))| bits | u64::from(a.iter().zip(b).any(differs)) << k)
    }
    pub fn stretch(row: &[u32], at: &[u16], toward: &[u8], left: usize, right: usize, out: &mut [u32]) {
        for (dst, x) in out.iter_mut().zip(left..right) {
            let c = at[x] as usize;
            *dst = mix(row[c], row[c + 1], toward[x] as u32);
        }
    }
    pub fn halve_row(a: &[u32], b: &[u32], out: &mut [u32]) {
        for (c, o) in out.iter_mut().enumerate() {
            *o = four(a[2 * c], a[2 * c + 1], b[2 * c], b[2 * c + 1]);
        }
    }
    pub fn rows_between(a: &[u32], b: &[u32], w: u32, shift: u32, out: &mut [u32]) {
        for ((o, &a), &b) in out.iter_mut().zip(a).zip(b) {
            *o = between(a, b, w, shift);
        }
    }
    pub fn four_fold(row: &[u32], pairs: usize, out: &mut [u32]) {
        for k in 0..pairs {
            for i in 0..4 {
                out[4 * k + i] = between(row[k], row[k + 1], 1 + 2 * i as u32, 3);
            }
        }
    }
    pub fn two_fold(row: &[u32], pairs: usize, out: &mut [u32]) {
        for k in 0..pairs {
            out[2 * k] = between(row[k], row[k + 1], 1, 2);
            out[2 * k + 1] = between(row[k], row[k + 1], 3, 2);
        }
    }
    pub fn mean_step(sums: &mut [u16], come: &[u32], go: &[u32], r: i16, out: &mut [u32]) {
        for ((s, o), (&come, &go)) in sums.chunks_exact_mut(4).zip(out.iter_mut()).zip(come.iter().zip(go)) {
            // SAFETY: a chunk of four.
            *o = unsafe { mean_one(s.as_mut_ptr(), come, go, r) };
        }
    }
    pub fn turn(from: &[u32], to: &mut [u32], w: usize, h: usize) {
        for y in 0..h {
            for x in 0..w {
                to[x * h + y] = from[y * w + x];
            }
        }
    }
    pub fn step_back(px: &mut [u32], keep: u32) {
        for p in px.iter_mut() {
            *p = back(*p, keep);
        }
    }
    pub fn lay_over(dst: &mut [u32], src: &[u32]) {
        for (d, &s) in dst.iter_mut().zip(src) {
            *d = over(*d, s);
        }
    }
    pub fn sink(px: &mut [u32], deep: &[i16], y: i32, by: &[u16], c: u32) {
        for (p, &deep) in px.iter_mut().zip(deep) {
            if let Some(&w) = by.get((i32::from(deep) - y).max(0) as usize) {
                *p = mix(*p, c, u32::from(w));
            }
        }
    }
}

/// The same for the phone's processor. Not one access here may be out of bounds: the functions that
/// call them (below) see to it. No bounds are checked and nothing here can panic: compiled alone there
/// is nobody to tell.
#[cfg(all(target_arch = "aarch64", target_feature = "neon", not(pixels_apart)))]
mod neon {
    use super::*;
    use core::arch::aarch64::*;
    use core::arch::asm;

    const WHOLE: u32 = 0xff00_0000;

    /// The upper byte of each of sixteen sums: what is left of them after a division by 256.
    #[inline(always)]
    unsafe fn upper(lo: uint16x8_t, hi: uint16x8_t) -> uint8x16_t {
        vuzp2q_u8(vreinterpretq_u8_u16(lo), vreinterpretq_u8_u16(hi))
    }
    #[inline(always)]
    unsafe fn whole(px: uint8x16_t) -> uint32x4_t {
        vorrq_u32(vreinterpretq_u32_u8(px), vdupq_n_u32(WHOLE))
    }
    #[inline(always)]
    unsafe fn get(p: *const u32) -> uint8x16_t {
        vreinterpretq_u8_u32(vld1q_u32(p))
    }

    #[cfg_attr(pixels_alone, export_name = "px_copy")]
    pub unsafe extern "C" fn copy(mut d: *mut u32, mut s: *const u32, n: usize) {
        if n >= 16 {
            asm!(
                "2:",
                "prfm pldl1keep, [{s}, #384]",
                "ldp {a:q}, {b:q}, [{s}], #32",
                "ldp {c:q}, {e:q}, [{s}], #32",
                "subs {k}, {k}, #1",
                "stp {a:q}, {b:q}, [{d}], #32",
                "stp {c:q}, {e:q}, [{d}], #32",
                "b.ne 2b",
                s = inout(reg) s, d = inout(reg) d, k = inout(reg) n / 16 => _,
                a = out(vreg) _, b = out(vreg) _, c = out(vreg) _, e = out(vreg) _,
                options(nostack),
            );
        }
        for _ in 0..n % 16 / 4 {
            vst1q_u32(d, vld1q_u32(s));
            (d, s) = (d.add(4), s.add(4));
        }
        // (volatile: or the compiler makes a call to memcpy of three pixels)
        for i in 0..n % 4 {
            d.add(i).write_volatile(*s.add(i));
        }
    }

    #[cfg_attr(pixels_alone, export_name = "px_fill")]
    pub unsafe extern "C" fn fill(mut d: *mut u32, n: usize, c: u32) {
        let v = vdupq_n_u32(c);
        if n >= 16 {
            asm!(
                "2:",
                "subs {k}, {k}, #1",
                "stp {v:q}, {v:q}, [{d}], #32",
                "stp {v:q}, {v:q}, [{d}], #32",
                "b.ne 2b",
                d = inout(reg) d, k = inout(reg) n / 16 => _, v = in(vreg) v,
                options(nostack),
            );
        }
        for i in 0..n % 16 {
            d.add(i).write_volatile(c);
        }
    }

    #[cfg_attr(pixels_alone, export_name = "px_toward")]
    pub unsafe extern "C" fn toward(px: *mut u32, n: usize, c: u32, w: u32) {
        let v = vdupq_n_u8((256 - w).min(255) as u8);
        // (what `c` adds is the same for every pixel)
        let add = vmull_u8(vreinterpret_u8_u32(vdup_n_u32(c)), vdup_n_u8(w as u8));
        let one = |p: *mut u32| {
            let a = get(p);
            vst1q_u32(p, whole(upper(vmlal_u8(add, vget_low_u8(a), vget_low_u8(v)), vmlal_high_u8(add, a, v))));
        };
        let mut i = 0;
        while i + 8 <= n {
            one(px.add(i));
            one(px.add(i + 4));
            i += 8;
        }
        while i < n {
            *px.add(i) = mix(*px.add(i), c, w);
            i += 1;
        }
    }

    #[cfg_attr(pixels_alone, export_name = "px_mix_rows")]
    pub unsafe extern "C" fn mix_rows(a: *const u32, b: *const u32, w: u32, out: *mut u32, n: usize) {
        let (v, u) = (vdupq_n_u8((256 - w).min(255) as u8), vdupq_n_u8(w as u8));
        let one = |i: usize| {
            let (x, y) = (get(a.add(i)), get(b.add(i)));
            let lo = vmlal_u8(vmull_u8(vget_low_u8(x), vget_low_u8(v)), vget_low_u8(y), vget_low_u8(u));
            let hi = vmlal_high_u8(vmull_high_u8(x, v), y, u);
            vst1q_u32(out.add(i), whole(upper(lo, hi)));
        };
        let mut i = 0;
        while i + 8 <= n {
            one(i);
            one(i + 4);
            i += 8;
        }
        while i < n {
            *out.add(i) = mix(*a.add(i), *b.add(i), w);
            i += 1;
        }
    }

    /// (`mix_rows` where the one is `out` too: no two slices of a caller's may be the same memory)
    #[cfg_attr(pixels_alone, export_name = "px_blend")]
    pub unsafe extern "C" fn blend(px: *mut u32, other: *const u32, w: u32, n: usize) {
        mix_rows(px, other, w, px, n);
    }

    /// Of the first 64 runs of sixteen pixels.
    #[cfg_attr(pixels_alone, export_name = "px_unlike")]
    pub unsafe extern "C" fn unlike(a: *const u32, b: *const u32, n: usize, most: u8) -> u64 {
        let mut bits = 0;
        let mut k = 0;
        while k < 64 && 16 * (k + 1) <= n {
            let (a, b) = (a.add(16 * k), b.add(16 * k));
            let far = |i: usize| vabdq_u8(get(a.add(i)), get(b.add(i)));
            let all = vmaxq_u8(vmaxq_u8(far(0), far(4)), vmaxq_u8(far(8), far(12)));
            bits |= ((vmaxvq_u8(all) > most) as u64) << k;
            k += 1;
        }
        bits
    }

    #[cfg_attr(pixels_alone, export_name = "px_stretch")]
    pub unsafe extern "C" fn stretch(row: *const u32, at: *const u16, toward: *const u8, out: *mut u32, n: usize) {
        const EACH: [u8; 32] = [0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 6, 6, 6, 6, 7, 7, 7, 7];
        let (first, second) = (vld1q_u8(EACH.as_ptr()), vld1q_u8(EACH.as_ptr().add(16)));
        // two neighbours in one load, and beside them the next pixel's two
        let two = |x: usize| {
            let of = |x: usize| row.add(*at.add(x) as usize) as *const u64;
            vreinterpretq_u32_u64(vld1q_lane_u64::<1>(of(x + 1), vcombine_u64(vld1_u64(of(x)), vdup_n_u64(0))))
        };
        let one = |x: usize, w: uint8x16_t| {
            let (p, q) = (two(x), two(x + 2));
            let (a, b) = (vreinterpretq_u8_u32(vuzp1q_u32(p, q)), vreinterpretq_u8_u32(vuzp2q_u32(p, q)));
            // a (256 - w) + b w = 256 a + (b - a) w; what runs over on the way comes back
            let lo = vmlaq_u16(vshll_n_u8::<8>(vget_low_u8(a)), vsubl_u8(vget_low_u8(b), vget_low_u8(a)), vmovl_u8(vget_low_u8(w)));
            let hi = vmlaq_u16(vshll_high_n_u8::<8>(a), vsubl_high_u8(b, a), vmovl_high_u8(w));
            vst1q_u32(out.add(x), whole(upper(lo, hi)));
        };
        let mut x = 0;
        while x + 8 <= n {
            let w = vcombine_u8(vld1_u8(toward.add(x)), vdup_n_u8(0));
            one(x, vqtbl1q_u8(w, first));
            one(x + 4, vqtbl1q_u8(w, second));
            x += 8;
        }
        while x < n {
            let c = *at.add(x) as usize;
            *out.add(x) = mix(*row.add(c), *row.add(c + 1), *toward.add(x) as u32);
            x += 1;
        }
    }

    #[cfg_attr(pixels_alone, export_name = "px_halve_row")]
    pub unsafe extern "C" fn halve_row(a: *const u32, b: *const u32, out: *mut u32, n: usize) {
        let mut c = 0;
        while c + 4 <= n {
            let pair = |p: *const u32| {
                let (x, y) = (vld1q_u32(p), vld1q_u32(p.add(4)));
                (vreinterpretq_u8_u32(vuzp1q_u32(x, y)), vreinterpretq_u8_u32(vuzp2q_u32(x, y)))
            };
            let ((p, q), (s, t)) = (pair(a.add(2 * c)), pair(b.add(2 * c)));
            let lo = vaddq_u16(vaddl_u8(vget_low_u8(p), vget_low_u8(q)), vaddl_u8(vget_low_u8(s), vget_low_u8(t)));
            let hi = vaddq_u16(vaddl_high_u8(p, q), vaddl_high_u8(s, t));
            vst1q_u32(out.add(c), whole(vrshrn_high_n_u16::<2>(vrshrn_n_u16::<2>(lo), hi)));
            c += 4;
        }
        while c < n {
            *out.add(c) = four(*a.add(2 * c), *a.add(2 * c + 1), *b.add(2 * c), *b.add(2 * c + 1));
            c += 1;
        }
    }

    #[cfg_attr(pixels_alone, export_name = "px_rows_between")]
    pub unsafe extern "C" fn rows_between(a: *const u32, b: *const u32, w: u32, shift: u32, out: *mut u32, n: usize) {
        let (v, u) = (vdupq_n_u8(((1 << shift) - w) as u8), vdupq_n_u8(w as u8));
        let down = vdupq_n_s16(-(shift as i16));
        let mut i = 0;
        while i + 4 <= n {
            let (x, y) = (get(a.add(i)), get(b.add(i)));
            let lo = vrshlq_u16(vmlal_u8(vmull_u8(vget_low_u8(x), vget_low_u8(v)), vget_low_u8(y), vget_low_u8(u)), down);
            let hi = vrshlq_u16(vmlal_high_u8(vmull_high_u8(x, v), y, u), down);
            vst1q_u32(out.add(i), vreinterpretq_u32_u8(vuzp1q_u8(vreinterpretq_u8_u16(lo), vreinterpretq_u8_u16(hi))));
            i += 4;
        }
        while i < n {
            *out.add(i) = between(*a.add(i), *b.add(i), w, shift);
            i += 1;
        }
    }

    /// `w` eighths of the way from `a` to `b`.
    #[inline(always)]
    unsafe fn eighths(a: uint8x16_t, b: uint8x16_t, w: u8) -> uint32x4_t {
        let (v, u) = (vdupq_n_u8(8 - w), vdupq_n_u8(w));
        let lo = vmlal_u8(vmull_u8(vget_low_u8(a), vget_low_u8(v)), vget_low_u8(b), vget_low_u8(u));
        let hi = vmlal_high_u8(vmull_high_u8(a, v), b, u);
        vreinterpretq_u32_u8(vrshrn_high_n_u16::<3>(vrshrn_n_u16::<3>(lo), hi))
    }

    #[cfg_attr(pixels_alone, export_name = "px_four_fold")]
    pub unsafe extern "C" fn four_fold(row: *const u32, pairs: usize, out: *mut u32) {
        let mut k = 0;
        while k + 4 <= pairs {
            let (a, b) = (get(row.add(k)), get(row.add(k + 1)));
            vst4q_u32(out.add(4 * k), uint32x4x4_t(eighths(a, b, 1), eighths(a, b, 3), eighths(a, b, 5), eighths(a, b, 7)));
            k += 4;
        }
        while k < pairs {
            for i in 0..4 {
                *out.add(4 * k + i) = between(*row.add(k), *row.add(k + 1), 1 + 2 * i as u32, 3);
            }
            k += 1;
        }
    }

    #[cfg_attr(pixels_alone, export_name = "px_two_fold")]
    pub unsafe extern "C" fn two_fold(row: *const u32, pairs: usize, out: *mut u32) {
        let mut k = 0;
        // (quarters are eighths twice over: the same rounding)
        while k + 4 <= pairs {
            let (a, b) = (get(row.add(k)), get(row.add(k + 1)));
            vst2q_u32(out.add(2 * k), uint32x4x2_t(eighths(a, b, 2), eighths(a, b, 6)));
            k += 4;
        }
        while k < pairs {
            *out.add(2 * k) = between(*row.add(k), *row.add(k + 1), 1, 2);
            *out.add(2 * k + 1) = between(*row.add(k), *row.add(k + 1), 3, 2);
            k += 1;
        }
    }

    #[cfg_attr(pixels_alone, export_name = "px_mean_step")]
    pub unsafe extern "C" fn mean_step(sums: *mut u16, come: *const u32, go: *const u32, r: i16, out: *mut u32, n: usize) {
        let mut x = 0;
        while x + 4 <= n {
            let (c, g) = (get(come.add(x)), get(go.add(x)));
            let (sl, sh) = (sums.add(4 * x), sums.add(4 * x + 8));
            let lo = vsubw_u8(vaddw_u8(vld1q_u16(sl), vget_low_u8(c)), vget_low_u8(g));
            let hi = vsubw_high_u8(vaddw_high_u8(vld1q_u16(sh), c), g);
            vst1q_u16(sl, lo);
            vst1q_u16(sh, hi);
            let mean = |s: uint16x8_t| vreinterpretq_u8_s16(vqrdmulhq_n_s16(vreinterpretq_s16_u16(s), r));
            vst1q_u32(out.add(x), vreinterpretq_u32_u8(vuzp1q_u8(mean(lo), mean(hi))));
            x += 4;
        }
        while x < n {
            *out.add(x) = mean_one(sums.add(4 * x), *come.add(x), *go.add(x), r);
            x += 1;
        }
    }

    /// (`w` and `h` by fours)
    #[cfg_attr(pixels_alone, export_name = "px_turn")]
    pub unsafe extern "C" fn turn(from: *const u32, to: *mut u32, w: usize, h: usize) {
        let mut y = 0;
        while y < h {
            let mut x = 0;
            while x < w {
                let (f, t) = (from.add(y * w + x), to.add(x * h + y));
                let (a, b, c, d) = (vld1q_u32(f), vld1q_u32(f.add(w)), vld1q_u32(f.add(2 * w)), vld1q_u32(f.add(3 * w)));
                let (p, q, r, s) = (vtrn1q_u32(a, b), vtrn2q_u32(a, b), vtrn1q_u32(c, d), vtrn2q_u32(c, d));
                let lo = |x, y| vreinterpretq_u32_u64(vtrn1q_u64(vreinterpretq_u64_u32(x), vreinterpretq_u64_u32(y)));
                let hi = |x, y| vreinterpretq_u32_u64(vtrn2q_u64(vreinterpretq_u64_u32(x), vreinterpretq_u64_u32(y)));
                vst1q_u32(t, lo(p, r));
                vst1q_u32(t.add(h), lo(q, s));
                vst1q_u32(t.add(2 * h), hi(p, r));
                vst1q_u32(t.add(3 * h), hi(q, s));
                x += 4;
            }
            y += 4;
        }
    }

    #[cfg_attr(pixels_alone, export_name = "px_step_back")]
    pub unsafe extern "C" fn step_back(px: *mut u32, n: usize, keep: u32) {
        let v = vdupq_n_u8(keep as u8);
        let one = |p: *mut u32| {
            let a = get(p);
            vst1q_u32(p, whole(vshrn_high_n_u16::<8>(vshrn_n_u16::<8>(vmull_u8(vget_low_u8(a), vget_low_u8(v))), vmull_high_u8(a, v))));
        };
        let mut i = 0;
        while i + 8 <= n {
            one(px.add(i));
            one(px.add(i + 4));
            i += 8;
        }
        while i < n {
            *px.add(i) = back(*px.add(i), keep);
            i += 1;
        }
    }

    #[cfg_attr(pixels_alone, export_name = "px_lay_over")]
    pub unsafe extern "C" fn lay_over(d: *mut u32, s: *const u32, n: usize) {
        const OF: [u8; 16] = [3, 3, 3, 3, 7, 7, 7, 7, 11, 11, 11, 11, 15, 15, 15, 15];
        let (of, all) = (vld1q_u8(OF.as_ptr()), vdupq_n_u16(256));
        let mut i = 0;
        while i + 16 <= n {
            let v = [vld1q_u32(s.add(i)), vld1q_u32(s.add(i + 4)), vld1q_u32(s.add(i + 8)), vld1q_u32(s.add(i + 12))];
            // most of the edge is black through and through, and most of what is round it nothing
            if vminvq_u32(vandq_u32(vandq_u32(v[0], v[1]), vandq_u32(v[2], v[3]))) >= WHOLE {
                for (k, v) in v.into_iter().enumerate() {
                    vst1q_u32(d.add(i + 4 * k), v);
                }
            } else if vmaxvq_u32(vorrq_u32(vorrq_u32(v[0], v[1]), vorrq_u32(v[2], v[3]))) > 0xff_ffff {
                for (k, v) in v.into_iter().enumerate() {
                    let (at, v) = (d.add(i + 4 * k), vreinterpretq_u8_u32(v));
                    let (a, below) = (vqtbl1q_u8(v, of), get(at));
                    let more = vshrq_n_u8::<7>(a);
                    let lo = vmulq_u16(vmovl_u8(vget_low_u8(below)), vsubq_u16(all, vaddl_u8(vget_low_u8(a), vget_low_u8(more))));
                    let hi = vmulq_u16(vmovl_high_u8(below), vsubq_u16(all, vaddl_high_u8(a, more)));
                    vst1q_u32(at, whole(vaddq_u8(v, upper(lo, hi))));
                }
            }
            i += 16;
        }
        while i < n {
            *d.add(i) = over(*d.add(i), *s.add(i));
            i += 1;
        }
    }

    #[cfg_attr(pixels_alone, export_name = "px_sink")]
    pub unsafe extern "C" fn sink(px: *mut u32, deep: *const i16, n: usize, y: i32, by: *const u16, len: usize, c: u32) {
        for i in 0..n {
            let k = (i32::from(*deep.add(i)) - y).max(0) as usize;
            if k < len {
                *px.add(i) = mix(*px.add(i), c, u32::from(*by.add(k)));
            }
        }
    }
}

/// The fast ones, linked to the runtime.
#[cfg(pixels_apart)]
mod neon {
    extern "C" {
        #[link_name = "px_copy"]
        pub fn copy(d: *mut u32, s: *const u32, n: usize);
        #[link_name = "px_fill"]
        pub fn fill(d: *mut u32, n: usize, c: u32);
        #[link_name = "px_toward"]
        pub fn toward(px: *mut u32, n: usize, c: u32, w: u32);
        #[link_name = "px_mix_rows"]
        pub fn mix_rows(a: *const u32, b: *const u32, w: u32, out: *mut u32, n: usize);
        #[link_name = "px_blend"]
        pub fn blend(px: *mut u32, other: *const u32, w: u32, n: usize);
        #[link_name = "px_unlike"]
        pub fn unlike(a: *const u32, b: *const u32, n: usize, most: u8) -> u64;
        #[link_name = "px_stretch"]
        pub fn stretch(row: *const u32, at: *const u16, toward: *const u8, out: *mut u32, n: usize);
        #[link_name = "px_halve_row"]
        pub fn halve_row(a: *const u32, b: *const u32, out: *mut u32, n: usize);
        #[link_name = "px_rows_between"]
        pub fn rows_between(a: *const u32, b: *const u32, w: u32, shift: u32, out: *mut u32, n: usize);
        #[link_name = "px_four_fold"]
        pub fn four_fold(row: *const u32, pairs: usize, out: *mut u32);
        #[link_name = "px_two_fold"]
        pub fn two_fold(row: *const u32, pairs: usize, out: *mut u32);
        #[link_name = "px_mean_step"]
        pub fn mean_step(sums: *mut u16, come: *const u32, go: *const u32, r: i16, out: *mut u32, n: usize);
        #[link_name = "px_turn"]
        pub fn turn(from: *const u32, to: *mut u32, w: usize, h: usize);
        #[link_name = "px_step_back"]
        pub fn step_back(px: *mut u32, n: usize, keep: u32);
        #[link_name = "px_lay_over"]
        pub fn lay_over(d: *mut u32, s: *const u32, n: usize);
        #[link_name = "px_sink"]
        pub fn sink(px: *mut u32, deep: *const i16, n: usize, y: i32, by: *const u16, len: usize, c: u32);
    }
}

#[cfg(all(not(pixels_alone), any(pixels_apart, all(target_arch = "aarch64", target_feature = "neon"))))]
pub use fast::*;
#[cfg(not(any(pixels_alone, pixels_apart, all(target_arch = "aarch64", target_feature = "neon"))))]
pub use scalar::*;

/// What is called: every length is looked at here, once, and never again in a loop.
#[cfg(all(not(pixels_alone), any(pixels_apart, all(target_arch = "aarch64", target_feature = "neon"))))]
mod fast {
    use super::neon;

    /// `src` into `dst`, as many as both have.
    pub fn copy(dst: &mut [u32], src: &[u32]) {
        // SAFETY: as many as both have.
        unsafe { neon::copy(dst.as_mut_ptr(), src.as_ptr(), dst.len().min(src.len())) }
    }
    pub fn fill(dst: &mut [u32], c: u32) {
        // SAFETY: all of `dst`.
        unsafe { neon::fill(dst.as_mut_ptr(), dst.len(), c) }
    }
    /// Each pixel with `keep` 256ths of its light (keep under 256; 0xff alpha).
    pub fn dim(px: &mut [u32], keep: u32) {
        toward(px, 0, 256 - keep)
    }
    /// Each pixel `w` 256ths of the way to `c` (w in 1..=255).
    pub fn toward(px: &mut [u32], c: u32, w: u32) {
        // SAFETY: all of `px`.
        unsafe { neon::toward(px.as_mut_ptr(), px.len(), c, w) }
    }
    /// `out` is `a` toward `b` by `w` 256ths (w in 1..=255).
    pub fn mix_rows(a: &[u32], b: &[u32], w: u32, out: &mut [u32]) {
        // SAFETY: as many as all three have.
        unsafe { neon::mix_rows(a.as_ptr(), b.as_ptr(), w, out.as_mut_ptr(), out.len().min(a.len()).min(b.len())) }
    }
    /// `px` toward `other` by `w` 256ths (w in 1..=255).
    pub fn blend(px: &mut [u32], other: &[u32], w: u32) {
        // SAFETY: as many as both have.
        unsafe { neon::blend(px.as_mut_ptr(), other.as_ptr(), w, px.len().min(other.len())) }
    }
    /// In which runs of sixteen pixels (a bit each, the first the lowest; 64 of them at most) a channel of `a` is more than `most` from
    /// that of `b`.
    pub fn unlike(a: &[u32], b: &[u32], most: u8) -> u64 {
        // SAFETY: as many as both have.
        unsafe { neon::unlike(a.as_ptr(), b.as_ptr(), a.len().min(b.len()), most) }
    }
    /// `row` read between its pixels: pixel x of `left..right` from `at[x]`, `toward[x]` 256ths of
    /// the way to the next.
    pub fn stretch(row: &[u32], at: &[u16], toward: &[u8], left: usize, right: usize, out: &mut [u32]) {
        if left >= right {
            return;
        }
        // (`at` never goes back: the last of them is the farthest)
        assert!(right <= at.len() && right <= toward.len() && right - left <= out.len() && (at[right - 1] as usize) < row.len() - 1);
        debug_assert!(at[left..right].windows(2).all(|w| w[0] <= w[1]));
        // SAFETY: every `at` and the pixel after it lie in `row`, the columns in `at`, `toward` and `out`.
        unsafe { neon::stretch(row.as_ptr(), at.as_ptr().add(left), toward.as_ptr().add(left), out.as_mut_ptr(), right - left) }
    }
    /// Two rows made one of half the width: each pixel the mean of the four under it.
    pub fn halve_row(a: &[u32], b: &[u32], out: &mut [u32]) {
        // SAFETY: as many as there are pairs for in both.
        unsafe { neon::halve_row(a.as_ptr(), b.as_ptr(), out.as_mut_ptr(), out.len().min(a.len() / 2).min(b.len() / 2)) }
    }
    /// `a` toward `b` by `w` of `1 << shift`, rounded.
    pub fn rows_between(a: &[u32], b: &[u32], w: u32, shift: u32, out: &mut [u32]) {
        // SAFETY: as many as all three have.
        unsafe { neon::rows_between(a.as_ptr(), b.as_ptr(), w, shift, out.as_mut_ptr(), out.len().min(a.len()).min(b.len())) }
    }
    /// Four pixels for every one of `pairs`: the ones between it and the next, at 1, 3, 5 and 7
    /// eighths of the way. `row` has one pixel more than there are pairs.
    pub fn four_fold(row: &[u32], pairs: usize, out: &mut [u32]) {
        assert!(row.len() > pairs && out.len() >= 4 * pairs);
        // SAFETY: the pairs lie in `row`, their pixels in `out`.
        unsafe { neon::four_fold(row.as_ptr(), pairs, out.as_mut_ptr()) }
    }
    /// The same, two for one: at 1 and 3 quarters.
    pub fn two_fold(row: &[u32], pairs: usize, out: &mut [u32]) {
        assert!(row.len() > pairs && out.len() >= 2 * pairs);
        // SAFETY: as `four_fold`.
        unsafe { neon::two_fold(row.as_ptr(), pairs, out.as_mut_ptr()) }
    }
    /// A step of a running mean down a picture: the sums take in the row `come` and let `go` go;
    /// `out` is their mean (`r`: 32768 over how many rows they are of).
    pub fn mean_step(sums: &mut [u16], come: &[u32], go: &[u32], r: i16, out: &mut [u32]) {
        let n = out.len();
        assert!(sums.len() >= 4 * n && come.len() >= n && go.len() >= n);
        // SAFETY: `n` pixels lie in all of them.
        unsafe { neon::mean_step(sums.as_mut_ptr(), come.as_ptr(), go.as_ptr(), r, out.as_mut_ptr(), n) }
    }
    /// A picture `w` wide and `h` high (both by fours) turned on its side: its rows become columns.
    pub fn turn(from: &[u32], to: &mut [u32], w: usize, h: usize) {
        assert!(w % 4 == 0 && h % 4 == 0 && from.len() >= w * h && to.len() >= w * h);
        // SAFETY: both pictures are that large.
        unsafe { neon::turn(from.as_ptr(), to.as_mut_ptr(), w, h) }
    }
    /// Every channel `keep` of 256 (keep under 256).
    pub fn step_back(px: &mut [u32], keep: u32) {
        // SAFETY: all of `px`.
        unsafe { neon::step_back(px.as_mut_ptr(), px.len(), keep) }
    }
    /// `src`, multiplied by its opacity already, over `dst`.
    pub fn lay_over(dst: &mut [u32], src: &[u32]) {
        // SAFETY: as many as both have.
        unsafe { neon::lay_over(dst.as_mut_ptr(), src.as_ptr(), dst.len().min(src.len())) }
    }
    /// Row `y` of what sinks into a line that lies `deep` under the glass's edge at each of its pixels: so many rows over the line a pixel goes
    /// `by` of 256 to `c` (0 to 256; as at the line itself under it), and further over it than there are of these it stays.
    pub fn sink(px: &mut [u32], deep: &[i16], y: i32, by: &[u16], c: u32) {
        debug_assert!(by.iter().all(|w| *w <= 256));
        // SAFETY: as many as both have; `by` is read within its length only.
        unsafe { neon::sink(px.as_mut_ptr(), deep.as_ptr(), px.len().min(deep.len()), y, by.as_ptr(), by.len(), c) }
    }
}

#[cfg(all(test, not(pixels_alone)))]
mod tests {
    use super::scalar;
    use alloc::vec;
    use alloc::vec::Vec;

    /// Any pixels, all of them whole.
    fn noise(seed: u32, n: usize) -> Vec<u32> {
        (0..n as u32).map(|i| 0xff00_0000 | (i.wrapping_mul(2_654_435_761).wrapping_add(seed) & 0x00ff_ffff)).collect()
    }
    const LENGTHS: [usize; 22] = [0, 1, 2, 3, 4, 5, 7, 8, 9, 12, 15, 16, 17, 20, 31, 32, 33, 63, 180, 360, 719, 720];

    /// Both of a loop from the same row, and from one that begins between two boundaries of memory.
    fn both(what: &str, len: usize, fast: impl Fn(&mut [u32]), plain: impl Fn(&mut [u32])) {
        for aside in 0..4 {
            let (mut got, mut want) = (noise(7, len + 8), noise(7, len + 8));
            fast(&mut got[aside..aside + len]);
            plain(&mut want[aside..aside + len]);
            assert_eq!(got, want, "{what}: {len} pixels, {aside} aside (and none beside them)");
        }
    }

    #[test]
    fn every_loop_is_exact_to_the_pixel() {
        let (a, b) = (noise(101, 3000), noise(202, 3000));
        for len in LENGTHS {
            // (the second of them never begins where the first does)
            let (x, y) = (&a[1..1 + len], &b[2..2 + len]);
            both("copy", len, |o| super::copy(o, x), |o| scalar::copy(o, x));
            both("fill", len, |o| super::fill(o, 0xff12_3456), |o| scalar::fill(o, 0xff12_3456));
            for w in [1u32, 17, 128, 200, 255] {
                both("dim", len, |o| super::dim(o, w), |o| scalar::dim(o, w));
                both("toward", len, |o| super::toward(o, 0xff40_80ff, w), |o| scalar::toward(o, 0xff40_80ff, w));
                both("mix_rows", len, |o| super::mix_rows(x, y, w, o), |o| scalar::mix_rows(x, y, w, o));
                both("blend", len, |o| super::blend(o, y, w), |o| scalar::blend(o, y, w));
            }
            for keep in [64u32, 72, 168, 228, 255] {
                both("step_back", len, |o| super::step_back(o, keep), |o| scalar::step_back(o, keep));
            }
            let (p, q) = (&a[3..3 + 2 * len], &b[1..1 + 2 * len]);
            both("halve_row", len, |o| super::halve_row(p, q, o), |o| scalar::halve_row(p, q, o));
            for (w, shift) in [(1u32, 2u32), (3, 2), (1, 3), (5, 3), (7, 3)] {
                both("rows_between", len, |o| super::rows_between(x, y, w, shift, o), |o| scalar::rows_between(x, y, w, shift, o));
            }
            let pairs = len / 4;
            both("four_fold", len, |o| super::four_fold(&a[1..pairs + 2], pairs, o), |o| scalar::four_fold(&a[1..pairs + 2], pairs, o));
            let pairs = len / 2;
            both("two_fold", len, |o| super::two_fold(&a[1..pairs + 2], pairs, o), |o| scalar::two_fold(&a[1..pairs + 2], pairs, o));
            for over in [3i32, 5, 11] {
                let r = (32768 / over + (32768 % over * 2 / over)) as i16;
                let sums: Vec<u16> = a[..4 * len].iter().map(|p| (p & 0x7ff) as u16 + 512).collect();
                let (mut s, mut t, mut o, mut u) = (sums.clone(), sums, vec![0u32; len], vec![0u32; len]);
                super::mean_step(&mut s, x, y, r, &mut o);
                scalar::mean_step(&mut t, x, y, r, &mut u);
                assert_eq!((o, s), (u, t), "mean_step: {len} pixels, and the sums go on");
            }
        }
    }

    #[test]
    fn where_two_rows_are_unlike_is_known_by_sixteens() {
        // one channel of one pixel, a little more than allowed: its run has the bit, and no other
        let (a, all) = (noise(3, 1100), |n: usize| (0..n / 16).take(64).fold(0u64, |b, k| b | 1 << k));
        for len in [0usize, 15, 16, 31, 720, 1024, 1090] {
            assert_eq!((super::unlike(&a[1..1 + len], &a[1..1 + len], 0), super::unlike(&a[1..1 + len], &a[2..2 + len], 0)), (0, all(len)), "{len}");
            for at in [0usize, 7, 16, 300, 719, 1023].into_iter().filter(|at| *at < len / 16 * 16) {
                for c in 0..4 {
                    let mut b = a.clone();
                    let was = b[1 + at] >> (8 * c) & 255;
                    b[1 + at] ^= (was ^ if was > 100 { was - 4 } else { was + 4 }) << (8 * c);
                    for most in [3u8, 4] {
                        let got = super::unlike(&a[1..1 + len], &b[1..1 + len], most);
                        assert_eq!(got, scalar::unlike(&a[1..1 + len], &b[1..1 + len], most));
                        assert_eq!(got, if most == 3 { 1 << (at / 16) } else { 0 }, "{len}, {at}, channel {c}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_row_read_between_its_pixels_is_the_same_wherever_it_is_cut() {
        let row = noise(5, 722);
        for scale in [0.31f32, 0.5, 0.93, 1.0, 1.743, 2.0] {
            let place = |x: usize| ((x as f32 + 0.5) * scale - 0.5).clamp(0.0, 719.0);
            let at: Vec<u16> = (0..720).map(|x| place(x) as u16).collect();
            let toward: Vec<u8> = (0..720).map(|x| ((place(x) - at[x] as f32) * 256.0) as u8).collect();
            for (left, right) in [(0usize, 0), (0, 1), (0, 3), (0, 4), (0, 8), (3, 19), (17, 413), (0, 720)] {
                let (mut got, mut want) = (vec![1u32; right - left + 2], vec![1u32; right - left + 2]);
                super::stretch(&row, &at, &toward, left, right, &mut got[1..1 + right - left]);
                scalar::stretch(&row, &at, &toward, left, right, &mut want[1..1 + right - left]);
                assert_eq!(got, want, "{left}..{right} at {scale}");
            }
        }
    }

    /// A line that hangs lowest in the middle: what is well over it stays, the nearer it is the more of it is gone, and under it all of it.
    #[test]
    fn what_sinks_into_a_line_is_the_same_pixel_by_pixel() {
        let deep: Vec<i16> = (0..720i32).map(|x| (900 - (x - 340) * (x - 340) / 160) as i16).collect();
        let by: Vec<u16> = (0..136).map(|k| 256 - (k * k * 256 / (135 * 135)) as u16).collect();
        for y in [0i32, 299, 700, 764, 850, 899, 901, 1599] {
            for len in LENGTHS {
                both("sink", len, |o| super::sink(o, &deep, y, &by, 0xff10_2030), |o| scalar::sink(o, &deep, y, &by, 0xff10_2030));
            }
            let (px, mut got) = (noise(3, 720), noise(3, 720));
            super::sink(&mut got, &deep, y, &by, 0xff10_2030);
            for x in 0..720 {
                let over = i32::from(deep[x]) - y;
                assert!(if over >= 136 { got[x] == px[x] } else { over > 0 || got[x] == 0xff10_2030 }, "{x}, {over} over it");
            }
        }
    }

    /// The edge as it is: nothing, a soft side, black, a soft side, and here and there one pixel of something.
    #[test]
    fn the_edge_lies_over_a_page_as_it_does_pixel_by_pixel() {
        let mut edge = Vec::new();
        for k in 0..720u32 {
            let alpha = match k % 97 {
                0..=30 => 0,
                31..=37 => (k % 97 - 30) * 32,
                38..=80 => 255,
                81..=84 => 255 - (k % 97 - 80) * 60,
                90 => 1,
                _ => 0,
            };
            // (multiplied by it already: no channel is more)
            let c = |by: u32| k.wrapping_mul(by) % 256 * alpha / 255;
            edge.push(alpha << 24 | c(7) << 16 | c(13) << 8 | c(29));
        }
        for len in LENGTHS {
            for from in [0usize, 1, 25, 33, 60].into_iter().filter(|f| f + len <= 720) {
                both("lay_over", len, |o| super::lay_over(o, &edge[from..from + len]), |o| scalar::lay_over(o, &edge[from..from + len]));
            }
        }
    }

    #[test]
    fn a_picture_turned_twice_is_itself() {
        let a = noise(9, 180 * 400);
        let (mut side, mut want, mut back) = (vec![0u32; a.len()], vec![0u32; a.len()], vec![0u32; a.len()]);
        super::turn(&a, &mut side, 180, 400);
        scalar::turn(&a, &mut want, 180, 400);
        assert!(side == want && side[5 * 400 + 9] == a[9 * 180 + 5]);
        super::turn(&side, &mut back, 400, 180);
        assert!(back == a);
    }
}
