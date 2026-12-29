//! A 720x1600 canvas of 0xAARRGGBB pixels (the screen's BGRA8888 in memory).
//!
//! Drawing is clipped to `clip` (the whole canvas unless set), so an app can
//! redraw only what changed: set the clip to the damaged rectangle, draw the
//! scene as usual, and present that rectangle. Every primitive skips work
//! outside the clip, and anti-aliasing is computed per row: shapes fill their
//! solid spans directly and evaluate the exact edge coverage only for the few
//! pixels on their boundary (see docs/8ms-frame-pipeline-rfc.md).
use crate::dusk::Dusk;

pub type Color = u32;
/// The top byte of a pixel that belongs to a picture (a photo, another phone's screen) and not to Violet's own
/// page; every other pixel has 0xFF there. The glass shows both the same. A look that exchanges Violet's greys
/// for others on their way to the glass (the OS Store has some) leaves a picture as it is.
pub const PICTURE: Color = 0xFE00_0000;

pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
    0xff00_0000 | (r as u32) << 16 | (g as u32) << 8 | b as u32
}

/// Blend two colours: t = 0 gives a, 1 gives b.
#[inline]
pub fn mix(a: Color, b: Color, t: f32) -> Color {
    mix_w(a, b, (t.clamp(0.0, 1.0) * 256.0) as u32)
}

/// Blend with an integer weight w in 0..=256 (256 is all b). Red and blue
/// together, then green: two multiplies per channel pair, no floats.
#[inline(always)]
pub fn mix_w(a: Color, b: Color, w: u32) -> Color {
    let v = 256 - w;
    let rb = ((a & 0x00ff_00ff) * v + (b & 0x00ff_00ff) * w + 0x0080_0080) >> 8 & 0x00ff_00ff;
    let g = ((a & 0x0000_ff00) * v + (b & 0x0000_ff00) * w + 0x0000_8000) >> 8 & 0x0000_ff00;
    0xff00_0000 | rb | g
}

/// Fill `dst` with uniform color `c`, using 64-byte NEON stores on Arm and AArch64.
pub fn fill_u32(dst: &mut [u32], c: Color) {
    #[cfg(target_arch = "arm")]
    {
        let blocks = dst.len() / 16;
        if blocks != 0 {
            unsafe {
                core::arch::asm!(
                    ".fpu neon",
                    "vdup.32 q0, {c}",
                    "vmov q1, q0",
                    "2:",
                    "vst1.32 {{d0-d3}}, [{d}]!",
                    "vst1.32 {{d0-d3}}, [{d}]!",
                    "subs {n}, {n}, #1",
                    "bne 2b",
                    d = inout(reg) dst.as_mut_ptr() => _,
                    c = in(reg) c,
                    n = inout(reg) blocks => _,
                    out("q0") _,
                    out("q1") _,
                    options(nostack),
                );
            }
        }
        dst[blocks * 16..].fill(c);
        return;
    }
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    {
        let lead = ((16 - (dst.as_ptr() as usize & 15)) & 15) >> 2;
        if dst.len() >= lead + 16 {
            if lead != 0 {
                dst[..lead].fill(c);
            }
            let blocks = (dst.len() - lead) / 16;
            unsafe {
                core::arch::asm!(
                    "dup v0.4s, {c:w}",
                    "mov v1.16b, v0.16b",
                    "mov v2.16b, v0.16b",
                    "mov v3.16b, v0.16b",
                    "2:",
                    "st1 {{v0.4s, v1.4s, v2.4s, v3.4s}}, [{d}], #64",
                    "subs {n}, {n}, #1",
                    "b.ne 2b",
                    d = inout(reg) dst.as_mut_ptr().add(lead) => _,
                    c = in(reg) c,
                    n = inout(reg) blocks => _,
                    out("v0") _,
                    out("v1") _,
                    out("v2") _,
                    out("v3") _,
                    options(nostack),
                );
            }
            let done = lead + blocks * 16;
            if done < dst.len() {
                dst[done..].fill(c);
            }
            return;
        }
    }
    #[cfg(not(target_arch = "arm"))]
    dst.fill(c);
}

/// Copy `src` into `dst`, using 64-byte NEON preloaded transfers on Arm and AArch64.
pub fn copy_u32(dst: &mut [u32], src: &[u32]) {
    assert_eq!(dst.len(), src.len());
    #[cfg(target_arch = "arm")]
    {
        let blocks = dst.len() / 16;
        if blocks != 0 {
            unsafe {
                core::arch::asm!(
                    ".fpu neon",
                    "2:",
                    "pld [{s}, #256]",
                    "vld1.32 {{d0-d3}}, [{s}]!",
                    "vld1.32 {{d4-d7}}, [{s}]!",
                    "vst1.32 {{d0-d3}}, [{d}]!",
                    "vst1.32 {{d4-d7}}, [{d}]!",
                    "subs {n}, {n}, #1",
                    "bne 2b",
                    d = inout(reg) dst.as_mut_ptr() => _,
                    s = inout(reg) src.as_ptr() => _,
                    n = inout(reg) blocks => _,
                    out("q0") _,
                    out("q1") _,
                    out("q2") _,
                    out("q3") _,
                    options(nostack),
                );
            }
        }
        dst[blocks * 16..].copy_from_slice(&src[blocks * 16..]);
        return;
    }
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    {
        let lead = ((16 - (dst.as_ptr() as usize & 15)) & 15) >> 2;
        if dst.len() >= lead + 16 {
            if lead != 0 {
                dst[..lead].copy_from_slice(&src[..lead]);
            }
            let blocks = (dst.len() - lead) / 16;
            unsafe {
                core::arch::asm!(
                    "2:",
                    "prfm pldl1keep, [{s}, #256]",
                    "ld1 {{v0.4s, v1.4s, v2.4s, v3.4s}}, [{s}], #64",
                    "st1 {{v0.4s, v1.4s, v2.4s, v3.4s}}, [{d}], #64",
                    "subs {n}, {n}, #1",
                    "b.ne 2b",
                    d = inout(reg) dst.as_mut_ptr().add(lead) => _,
                    s = inout(reg) src.as_ptr().add(lead) => _,
                    n = inout(reg) blocks => _,
                    out("v0") _,
                    out("v1") _,
                    out("v2") _,
                    out("v3") _,
                    options(nostack),
                );
            }
            let done = lead + blocks * 16;
            if done < dst.len() {
                dst[done..].copy_from_slice(&src[done..]);
            }
            return;
        }
    }
    #[cfg(not(target_arch = "arm"))]
    dst.copy_from_slice(src);
}

/// Overlap-safe copy within `buf` from `src..end` to `dst..`, using 64-byte NEON transfers
/// on Arm and AArch64 instead of single-word `memmove`.
pub fn copy_within_u32(buf: &mut [u32], src: usize, end: usize, dst: usize) {
    let len = end.checked_sub(src).expect("copy_within_u32: src > end");
    assert!(end <= buf.len() && dst.checked_add(len).is_some_and(|e| e <= buf.len()));
    if len == 0 || src == dst {
        return;
    }
    #[cfg(target_arch = "arm")]
    {
        let blocks = len / 16;
        if blocks != 0 {
            if dst < src && src - dst >= 16 {
                let ptr = buf.as_mut_ptr();
                unsafe {
                    core::arch::asm!(
                        ".fpu neon",
                        "2:",
                        "pld [{s}, #256]",
                        "vld1.32 {{d0-d3}}, [{s}]!",
                        "vld1.32 {{d4-d7}}, [{s}]!",
                        "vst1.32 {{d0-d3}}, [{d}]!",
                        "vst1.32 {{d4-d7}}, [{d}]!",
                        "subs {n}, {n}, #1",
                        "bne 2b",
                        d = inout(reg) ptr.add(dst) => _,
                        s = inout(reg) ptr.add(src) => _,
                        n = inout(reg) blocks => _,
                        out("q0") _,
                        out("q1") _,
                        out("q2") _,
                        out("q3") _,
                        options(nostack),
                    );
                }
                let done = blocks * 16;
                if done < len {
                    buf.copy_within(src + done..end, dst + done);
                }
                return;
            }
            if dst > src && dst - src >= 16 {
                let ptr = buf.as_mut_ptr();
                unsafe {
                    core::arch::asm!(
                        ".fpu neon",
                        "2:",
                        "sub {s}, {s}, #64",
                        "sub {d}, {d}, #64",
                        "pld [{s}, #-256]",
                        "vld1.32 {{d0-d3}}, [{s}]",
                        "add {t}, {s}, #32",
                        "vld1.32 {{d4-d7}}, [{t}]",
                        "vst1.32 {{d0-d3}}, [{d}]",
                        "add {t}, {d}, #32",
                        "vst1.32 {{d4-d7}}, [{t}]",
                        "subs {n}, {n}, #1",
                        "bne 2b",
                        d = inout(reg) ptr.add(dst + len) => _,
                        s = inout(reg) ptr.add(src + len) => _,
                        n = inout(reg) blocks => _,
                        t = out(reg) _,
                        out("q0") _,
                        out("q1") _,
                        out("q2") _,
                        out("q3") _,
                        options(nostack),
                    );
                }
                let rem = len - blocks * 16;
                if rem != 0 {
                    buf.copy_within(src..src + rem, dst);
                }
                return;
            }
        }
    }
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    {
        if dst < src && src - dst >= 16 {
            let lead = ((16 - (buf[dst..].as_ptr() as usize & 15)) & 15) >> 2;
            if len >= lead + 16 {
                if lead != 0 {
                    buf.copy_within(src..src + lead, dst);
                }
                let blocks = (len - lead) / 16;
                let ptr = buf.as_mut_ptr();
                unsafe {
                    core::arch::asm!(
                        "2:",
                        "prfm pldl1keep, [{s}, #256]",
                        "ld1 {{v0.4s, v1.4s, v2.4s, v3.4s}}, [{s}], #64",
                        "st1 {{v0.4s, v1.4s, v2.4s, v3.4s}}, [{d}], #64",
                        "subs {n}, {n}, #1",
                        "b.ne 2b",
                        d = inout(reg) ptr.add(dst + lead) => _,
                        s = inout(reg) ptr.add(src + lead) => _,
                        n = inout(reg) blocks => _,
                        out("v0") _,
                        out("v1") _,
                        out("v2") _,
                        out("v3") _,
                        options(nostack),
                    );
                }
                let done = lead + blocks * 16;
                if done < len {
                    buf.copy_within(src + done..end, dst + done);
                }
                return;
            }
        }
        if dst > src && dst - src >= 16 {
            let tail = ((buf[dst + len..].as_ptr() as usize) & 15) >> 2;
            if len >= tail + 16 {
                if tail != 0 {
                    buf.copy_within(end - tail..end, dst + len - tail);
                }
                let rem_len = len - tail;
                let blocks = rem_len / 16;
                let ptr = buf.as_mut_ptr();
                unsafe {
                    core::arch::asm!(
                        "2:",
                        "sub {s}, {s}, #64",
                        "sub {d}, {d}, #64",
                        "prfum pldl1keep, [{s}, #-256]",
                        "ld1 {{v0.4s, v1.4s, v2.4s, v3.4s}}, [{s}]",
                        "st1 {{v0.4s, v1.4s, v2.4s, v3.4s}}, [{d}]",
                        "subs {n}, {n}, #1",
                        "b.ne 2b",
                        d = inout(reg) ptr.add(dst + rem_len) => _,
                        s = inout(reg) ptr.add(src + rem_len) => _,
                        n = inout(reg) blocks => _,
                        out("v0") _,
                        out("v1") _,
                        out("v2") _,
                        out("v3") _,
                        options(nostack),
                    );
                }
                let rem = rem_len - blocks * 16;
                if rem != 0 {
                    buf.copy_within(src..src + rem, dst);
                }
                return;
            }
        }
    }
    buf.copy_within(src..end, dst);
}

/// Blend uniform color `c` over every pixel in `dst` with integer weight `w` in `0..=256`.
#[inline]
pub fn blend_slice_w(dst: &mut [u32], c: Color, w: u32) {
    if w == 0 {
        return;
    }
    if w >= 256 {
        fill_u32(dst, c | 0xff00_0000);
        return;
    }
    let v = 256 - w;
    let c_rb = (c & 0x00ff_00ff) * w + 0x0080_0080;
    let c_g = (c & 0x0000_ff00) * w + 0x0000_8000;
    // (each channel is a * v + c * w + 128, over 256: sixteen bits hold it. The compiler leaves this loop a pixel at a time in
    // the small builds the phone gets, and every veil, foot and soft edge runs through it)
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    let dst = {
        use core::arch::aarch64::*;
        let (eights, rest) = dst.split_at_mut(dst.len() & !7);
        let of = |shift: u32| ((c >> shift & 255) * w + 128) as u16;
        let four = [of(0), of(8), of(16), 0, of(0), of(8), of(16), 0];
        // SAFETY: NEON is there by the cfg; every load and store is within a chunk of eight pixels.
        unsafe {
            let (k, v, alpha) = (vld1q_u16(four.as_ptr()), vdup_n_u8(v as u8), vdupq_n_u32(0xff00_0000));
            for eight in eights.chunks_exact_mut(8) {
                let at = eight.as_mut_ptr();
                for half in [at, at.add(4)] {
                    let p = vreinterpretq_u8_u32(vld1q_u32(half));
                    let lo = vshrn_n_u16::<8>(vaddq_u16(vmull_u8(vget_low_u8(p), v), k));
                    let hi = vshrn_n_u16::<8>(vaddq_u16(vmull_high_u8(p, vcombine_u8(v, v)), k));
                    vst1q_u32(half, vorrq_u32(vreinterpretq_u32_u8(vcombine_u8(lo, hi)), alpha));
                }
            }
        }
        rest
    };
    for p in dst.iter_mut() {
        let a = *p;
        let rb = (((a & 0x00ff_00ff) * v + c_rb) >> 8) & 0x00ff_00ff;
        let g = (((a & 0x0000_ff00) * v + c_g) >> 8) & 0x0000_ff00;
        *p = 0xff00_0000 | rb | g;
    }
}

/// Row `out`, `w` of 256 of the way from `a` to `b` (each a row as long).
#[inline]
pub fn mix_slices(out: &mut [u32], a: &[u32], b: &[u32], w: u32) {
    let n = out.len().min(a.len()).min(b.len());
    match w {
        0 => copy_u32(&mut out[..n], &a[..n]),
        // SAFETY: all three rows have `n` pixels.
        1..=255 => unsafe { mix_rows(out.as_mut_ptr(), a.as_ptr(), b.as_ptr(), n, w) },
        _ => copy_u32(&mut out[..n], &b[..n]),
    }
}

/// `to` goes `w` of 256 of the way to `b`.
#[inline]
pub fn mix_toward(to: &mut [u32], b: &[u32], w: u32) {
    let n = to.len().min(b.len());
    match w {
        0 => {}
        // SAFETY: both rows have `n` pixels, and each is read before it is written.
        1..=255 => unsafe { mix_rows(to.as_mut_ptr(), to.as_ptr(), b.as_ptr(), n, w) },
        _ => copy_u32(&mut to[..n], &b[..n]),
    }
}

/// `n` pixels, `w` of 256 (1 to 255) of the way from `a` to `b`.
///
/// # Safety
/// `out`, `a` and `b` have `n` pixels each; `out` may be `a`.
unsafe fn mix_rows(out: *mut u32, a: *const u32, b: *const u32, n: usize, w: u32) {
    let v = 256 - w;
    #[cfg(not(all(target_arch = "aarch64", target_feature = "neon")))]
    let from = 0;
    // (as in `blend_slice_w`: by itself this is a pixel at a time in the small builds)
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    let from = {
        use core::arch::aarch64::*;
        let from = n & !3;
        let (v, w, half, alpha) = (vdupq_n_u8(v as u8), vdupq_n_u8(w as u8), vdupq_n_u16(128), vdupq_n_u32(0xff00_0000));
        for i in (0..from).step_by(4) {
            let (p, q) = (vreinterpretq_u8_u32(vld1q_u32(a.add(i))), vreinterpretq_u8_u32(vld1q_u32(b.add(i))));
            let lo = vmlal_u8(vmlal_u8(half, vget_low_u8(p), vget_low_u8(v)), vget_low_u8(q), vget_low_u8(w));
            let hi = vmlal_high_u8(vmlal_high_u8(half, p, v), q, w);
            vst1q_u32(out.add(i), vorrq_u32(vreinterpretq_u32_u8(vcombine_u8(vshrn_n_u16::<8>(lo), vshrn_n_u16::<8>(hi))), alpha));
        }
        from
    };
    for i in from..n {
        let (p, q) = (*a.add(i), *b.add(i));
        let rb = ((p & 0x00ff_00ff) * v + (q & 0x00ff_00ff) * w + 0x0080_0080) >> 8 & 0x00ff_00ff;
        let g = ((p & 0x0000_ff00) * v + (q & 0x0000_ff00) * w + 0x0000_8000) >> 8 & 0x0000_ff00;
        *out.add(i) = 0xff00_0000 | rb | g;
    }
}

/// The weight `mix` uses for an 8-bit coverage a (exactly (a / 255 * 256) as u32).
const fn coverage_weights() -> [u16; 256] {
    let mut t = [0u16; 256];
    let mut a = 0;
    while a < 256 {
        // (a * 256) / 255 rounded down, which is what the float path produces.
        t[a] = ((a * 256) / 255) as u16;
        a += 1;
    }
    t
}
static WEIGHT: [u16; 256] = coverage_weights();

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rect {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl Rect {
    pub const fn new(x0: i32, y0: i32, x1: i32, y1: i32) -> Rect {
        Rect { x0, y0, x1, y1 }
    }
    pub fn width(&self) -> i32 {
        self.x1 - self.x0
    }
    pub fn height(&self) -> i32 {
        self.y1 - self.y0
    }
    pub fn is_empty(&self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x0 && x < self.x1 && y >= self.y0 && y < self.y1
    }
    pub fn inset(&self, d: i32) -> Rect {
        Rect::new(self.x0 + d, self.y0 + d, self.x1 - d, self.y1 - d)
    }
    pub fn offset(&self, dx: i32, dy: i32) -> Rect {
        Rect::new(self.x0 + dx, self.y0 + dy, self.x1 + dx, self.y1 + dy)
    }
    pub fn intersect(&self, o: Rect) -> Rect {
        Rect::new(self.x0.max(o.x0), self.y0.max(o.y0), self.x1.min(o.x1), self.y1.min(o.y1))
    }
    /// The smallest rectangle holding both (an empty one adds nothing).
    pub fn union(&self, o: Rect) -> Rect {
        if self.is_empty() {
            return o;
        }
        if o.is_empty() {
            return *self;
        }
        Rect::new(self.x0.min(o.x0), self.y0.min(o.y0), self.x1.max(o.x1), self.y1.max(o.y1))
    }
    /// Whether the two overlap.
    pub fn touches(&self, o: Rect) -> bool {
        !self.intersect(o).is_empty()
    }
}

/// A canvas's pixels: its own memory, or memory it borrows (the app's mapped
/// screen surface, so drawing needs no copy before presenting).
pub struct Pixels {
    ptr: *mut Color,
    len: usize,
    _owned: Option<Vec<Color>>,
}

// The pointer is either into `_owned` or into a mapping that lives as long as
// the process; a canvas moves between threads like the Vec it replaced.
unsafe impl Send for Pixels {}

/// What a page needs is asked for once and kept, two such buffers at most. For a whole page (4.6 MB) the system maps 1,125 pages, fills each at
/// its first touch and takes them back in the end: 5 ms, 6 and 9 on the Moto G Play, in the one loop that serves every application and draws a
/// window that opens. An application that made a picture of a page while it came in lost its own frame, and the window's.
static KEPT: std::sync::Mutex<Vec<Vec<Color>>> = std::sync::Mutex::new(Vec::new());
const LARGE: usize = 1 << 18;
const KEEPS: usize = 2;

/// `len` pixels of `tone`.
fn buffer(len: usize, tone: Color) -> Vec<Color> {
    let kept = (len >= LARGE).then(|| KEPT.lock().ok()).flatten().and_then(|mut kept| {
        let n = kept.iter().position(|v| (len..=2 * len).contains(&v.capacity()))?;
        Some(kept.swap_remove(n))
    });
    match kept {
        Some(mut v) => {
            v.clear();
            v.resize(len, tone);
            v
        }
        None => vec![tone; len],
    }
}

impl Drop for Pixels {
    fn drop(&mut self) {
        let Some(v) = self._owned.take().filter(|v| v.capacity() >= LARGE) else { return };
        if let Ok(mut kept) = KEPT.lock() {
            if kept.len() < KEEPS {
                kept.push(v);
            }
        }
    }
}

impl std::ops::Deref for Pixels {
    type Target = [Color];
    fn deref(&self) -> &[Color] {
        unsafe { std::slice::from_raw_parts(self.ptr, self.len) }
    }
}
// `for p in &canvas.px`, as with the Vec it replaced.
impl<'a> IntoIterator for &'a Pixels {
    type Item = &'a Color;
    type IntoIter = std::slice::Iter<'a, Color>;
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}
impl std::ops::DerefMut for Pixels {
    fn deref_mut(&mut self) -> &mut [Color] {
        unsafe { std::slice::from_raw_parts_mut(self.ptr, self.len) }
    }
}

pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub px: Pixels,
    clip: Rect,
    /// How far what is drawn now stands from where its layout puts it, in whole device pixels
    /// down (a list scrolled by a whole number of device pixels, a sheet on its way): text is
    /// set where it would be set at rest and moved by exactly this, so it keeps its distance
    /// to its box however far the list has moved (`shifted`).
    shift_y: i32,
    /// Light greys are exchanged for the dark's as they come (dusk.rs).
    dusk: Dusk,
}

/// A colour without an opacity of its own. (One that is meant as it stands says so there: it goes on saying it.)
#[inline]
pub(crate) fn whole(c: Color) -> Color {
    if c >> 24 == PICTURE >> 24 { c } else { c | 0xff00_0000 }
}

fn coverage(d: f32) -> f32 {
    (0.5 - d).clamp(0.0, 1.0)
}

/// Rows [y0, y1) of the pixel centres within `half` of `c` (empty when half < 0).
fn span(c: f32, half: f32) -> (i32, i32) {
    if !(half >= 0.0) {
        return (0, 0);
    }
    // Pixel x has its centre at x + 0.5: |x + 0.5 - c| <= half.
    ((c - half - 0.5).ceil() as i32, (c + half - 0.5).floor() as i32 + 1)
}

impl Canvas {
    pub fn new(w: usize, h: usize) -> Canvas {
        let mut v = buffer(w * h, rgb(0, 0, 0));
        let ptr = v.as_mut_ptr();
        Canvas { w, h, px: Pixels { ptr, len: w * h, _owned: Some(v) }, clip: Rect::new(0, 0, w as i32, h as i32), shift_y: 0, dusk: Default::default() }
    }

    /// A canvas drawing straight into `w * h` pixels at `ptr`.
    ///
    /// # Safety
    /// The memory must stay mapped and writable for the canvas's lifetime.
    pub unsafe fn from_raw(ptr: *mut Color, w: usize, h: usize) -> Canvas {
        Canvas { w, h, px: Pixels { ptr, len: w * h, _owned: None }, clip: Rect::new(0, 0, w as i32, h as i32), shift_y: 0, dusk: Default::default() }
    }

    /// From now on what is drawn in the light's greys comes in the dark's (dusk.rs), or by day; how it was before.
    pub fn in_the_dark(&mut self, on: bool) -> bool {
        std::mem::replace(&mut self.dusk, if on { Dusk::Page } else { Dusk::Light }) != Dusk::Light
    }
    /// What is drawn here comes in the tones it has on `other`: for a picture that is made beside it and laid there.
    pub(crate) fn toned_as(&mut self, other: &Canvas) {
        self.dusk = other.dusk;
    }
    pub fn is_dark(&self) -> bool {
        self.dusk != Dusk::Light
    }
    /// Greys come as others here, in the dark or in the tones of the look: what is a picture has to say so (`dusk::own`).
    pub fn exchanges(&self) -> bool {
        self.is_dark() || crate::dusk::day_is_worn()
    }
    /// What `draw` draws lies over the page, a pop-up: in the dark its ground and its keys are a step lighter than the page's.
    pub fn above<R>(&mut self, draw: impl FnOnce(&mut Canvas) -> R) -> R {
        let was = self.dusk;
        if was != Dusk::Light {
            self.dusk = Dusk::Above;
        }
        let out = draw(self);
        self.dusk = was;
        out
    }
    /// What `draw` draws comes as it is said, in the dark too: it lies on something that was worked out from the page's own pixels (glass).
    pub(crate) fn as_it_is<R>(&mut self, draw: impl FnOnce(&mut Canvas) -> R) -> R {
        let was = std::mem::replace(&mut self.dusk, Dusk::Light);
        let out = draw(self);
        self.dusk = was;
        out
    }
    /// What a colour is on this canvas: for whoever writes its pixels by hand.
    #[inline(always)]
    pub fn toned(&self, c: Color) -> Color {
        crate::dusk::taken(c, self.dusk)
    }

    /// The whole device pixels what is drawn now stands below its layout (see `shifted`).
    pub fn shift_y(&self) -> i32 {
        self.shift_y
    }

    /// Draw with what follows standing `dy` whole device pixels below (or, negative, above)
    /// where its layout puts it: a list scrolled by a snapped offset (`faceplate::snap`), a
    /// sheet or a panel on its way. Boxes and dots drawn at the moved place move by exactly
    /// `dy` already; text, whose lines are set on whole logical pixels as the browser sets them,
    /// is set where it stands at rest and moved by `dy`, so nothing shimmers or steps against
    /// its box as it moves (diag-look: text stepped 2 device px against boxes that moved 1).
    /// Shifts nest.
    pub fn shifted<R>(&mut self, dy: i32, draw: impl FnOnce(&mut Canvas) -> R) -> R {
        let was = self.shift_y;
        self.shift_y += dy;
        let out = draw(self);
        self.shift_y = was;
        out
    }

    /// `shifted` for drawing that a closure cannot hold: the shift is set to `dy` more than it
    /// is, and what it was is returned, to be given back with `set_shift_y` when done.
    pub fn shift_by(&mut self, dy: i32) -> i32 {
        let was = self.shift_y;
        self.shift_y += dy;
        was
    }

    /// Give back the shift `shift_by` returned.
    pub fn set_shift_y(&mut self, shift: i32) {
        self.shift_y = shift;
    }

    pub(crate) fn pixels_ptr(&self) -> *const Color {
        self.px.ptr
    }

    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.w as i32, self.h as i32)
    }
    /// Where drawing lands; everything outside is left alone.
    pub fn clip(&self) -> Rect {
        self.clip
    }
    pub fn set_clip(&mut self, r: Rect) {
        self.clip = r.intersect(self.bounds());
    }
    pub fn reset_clip(&mut self) {
        self.clip = self.bounds();
    }
    pub fn get(&self, x: i32, y: i32) -> Color {
        self.px[y as usize * self.w + x as usize]
    }

    pub fn fill(&mut self, r: Rect, c: Color) {
        let r = r.intersect(self.clip);
        if r.is_empty() {
            return;
        }
        let (w, x0, x1, c) = (self.w, r.x0 as usize, r.x1 as usize, self.toned(c));
        for y in r.y0..r.y1 {
            let row = y as usize * w;
            fill_u32(&mut self.px[row + x0..row + x1], c);
        }
    }

    /// Blend uniform color `c` with integer weight `w` (`0..=256`) across row `y` within `x0..x1`
    /// clipped to `self.clip` (pixel-exact with `blend_w` without per-pixel bounds/branch checks).
    pub fn blend_span_weight(&mut self, y: i32, x0: i32, x1: i32, c: Color, w: u32) {
        if w == 0 || y < self.clip.y0 || y >= self.clip.y1 {
            return;
        }
        let lo = x0.max(self.clip.x0);
        let hi = x1.min(self.clip.x1);
        if lo >= hi {
            return;
        }
        let (row, c) = (y as usize * self.w, self.toned(c));
        blend_slice_w(&mut self.px[row + lo as usize..row + hi as usize], c, w);
    }

    /// Blend uniform color `c` with 8-bit coverage `a` (`0..=255`) across row `y` within `x0..x1`
    /// clipped to `self.clip` (pixel-exact with `blend8`).
    pub fn blend_span8(&mut self, y: i32, x0: i32, x1: i32, c: Color, a: u8) {
        if a == 0 {
            return;
        }
        let w = if a == 255 { 256 } else { WEIGHT[a as usize] as u32 };
        self.blend_span_weight(y, x0, x1, c, w);
    }

    /// Draw c over a pixel with coverage a (0..1).
    pub fn blend(&mut self, x: i32, y: i32, c: Color, a: f32) {
        if a <= 0.0 {
            return;
        }
        if a >= 1.0 {
            self.blend_w(x, y, c, 256)
        } else {
            self.blend_w(x, y, c, (a * 256.0) as u32)
        }
    }

    /// Draw c over a pixel with 8-bit coverage (255 is opaque).
    #[inline]
    pub fn blend8(&mut self, x: i32, y: i32, c: Color, a: u8) {
        if a != 0 {
            self.blend_w(x, y, c, if a == 255 { 256 } else { WEIGHT[a as usize] as u32 });
        }
    }

    /// Draw c over a pixel with weight w in 0..=256 (256 replaces it).
    #[inline(always)]
    fn blend_w(&mut self, x: i32, y: i32, c: Color, w: u32) {
        if !self.clip.contains(x, y) {
            return;
        }
        let (i, c) = (y as usize * self.w + x as usize, self.toned(c));
        self.px[i] = if w >= 256 { c | 0xff00_0000 } else { mix_w(self.px[i], c, w) };
    }

    /// One row of 8-bit coverage `mask`, its first value at (x, y), in colour c.
    pub fn blend_row(&mut self, x: i32, y: i32, mask: &[u8], c: Color) {
        if y < self.clip.y0 || y >= self.clip.y1 {
            return;
        }
        let from = (self.clip.x0 - x).max(0) as usize;
        let to = ((self.clip.x1 - x).max(0) as usize).min(mask.len());
        if from >= to {
            return;
        }
        let (row, c) = (y as usize * self.w + (x + from as i32) as usize, self.toned(c));
        let dst = &mut self.px[row..row + (to - from)];
        let solid = c | 0xff00_0000;
        // (9 Dec) a colour with its own opacity (Studio's soft and faint inks, black at 56 % and 44 %)
        // covers by that share; 0 and 255 are both read as opaque, as every colour was before
        let alpha = c >> 24;
        if alpha != 0 && alpha < 254 {
            for (d, &a) in dst.iter_mut().zip(&mask[from..to]) {
                if a != 0 {
                    let a = (a as u32 * alpha + 127) / 255;
                    *d = mix_w(*d, c, WEIGHT[a.min(255) as usize] as u32);
                }
            }
            return;
        }
        for (d, &a) in dst.iter_mut().zip(&mask[from..to]) {
            match a {
                0 => {}
                255 => *d = solid,
                a => *d = mix_w(*d, c, WEIGHT[a as usize] as u32),
            }
        }
    }

    /// The same, each pixel in a colour of its own (`inks`, one for each of `mask`): colours of this canvas already (`toned`).
    pub(crate) fn blend_row_in(&mut self, x: i32, y: i32, mask: &[u8], inks: &[Color]) {
        let from = (self.clip.x0 - x).max(0) as usize;
        let to = ((self.clip.x1 - x).max(0) as usize).min(mask.len());
        if y < self.clip.y0 || y >= self.clip.y1 || from >= to {
            return;
        }
        let row = y as usize * self.w + (x + from as i32) as usize;
        for ((d, &a), &c) in self.px[row..row + (to - from)].iter_mut().zip(&mask[from..to]).zip(&inks[from..to]) {
            let a = match c >> 24 {
                0 | 254.. => a as u32,
                own => (a as u32 * own + 127) / 255,
            };
            *d = if a == 255 { c | 0xff00_0000 } else if a > 0 { mix_w(*d, c, WEIGHT[a as usize] as u32) } else { *d };
        }
    }

    /// A vertical gradient from top to bottom.
    pub fn gradient(&mut self, r: Rect, top: Color, bottom: Color) {
        let r = r.intersect(self.bounds());
        let visible = r.intersect(self.clip);
        for y in visible.y0..visible.y1 {
            let t = (y - r.y0) as f32 / (r.height() - 1).max(1) as f32;
            self.fill(Rect::new(r.x0, y, r.x1, y + 1), mix(top, bottom, t));
        }
    }

    /// A rectangle with anti-aliased rounded corners, drawn with opacity alpha.
    pub fn round_rect_alpha(&mut self, r: Rect, radius: f32, c: Color, alpha: f32) {
        if !r.touches(self.clip) || alpha <= 0.0 {
            return;
        }
        let ri = (radius.ceil() as i32).min(r.width() / 2).min(r.height() / 2).max(0);
        let radius = radius.min(ri as f32);
        // (`fill` exchanges it itself)
        let (as_it_came, c) = (c, self.toned(c));
        let solid_c = c | 0xff00_0000;
        let alpha_w = if alpha >= 1.0 { 256 } else { (alpha * 256.0) as u32 };
        let solid = |s: &mut Canvas, q: Rect| {
            if alpha >= 1.0 {
                s.fill(q, as_it_came);
            } else {
                let q = q.intersect(s.clip);
                if q.is_empty() {
                    return;
                }
                let (stride, x0, x1) = (s.w, q.x0 as usize, q.x1 as usize);
                for y in q.y0..q.y1 {
                    let row = y as usize * stride;
                    let dst = &mut s.px[row + x0..row + x1];
                    blend_slice_w(dst, c, alpha_w);
                }
            }
        };
        solid(self, Rect::new(r.x0 + ri, r.y0, r.x1 - ri, r.y1));
        solid(self, Rect::new(r.x0, r.y0 + ri, r.x0 + ri, r.y1 - ri));
        solid(self, Rect::new(r.x1 - ri, r.y0 + ri, r.x1, r.y1 - ri));
        // The four corners: per row, the pixels well inside the arc are solid
        // and only the edge pixels need their distance to the centre.
        let stride = self.w;
        for (cx, cy, xs, ys) in [
            (r.x0 as f32 + radius, r.y0 as f32 + radius, r.x0, r.y0),
            (r.x1 as f32 - radius, r.y0 as f32 + radius, r.x1 - ri, r.y0),
            (r.x0 as f32 + radius, r.y1 as f32 - radius, r.x0, r.y1 - ri),
            (r.x1 as f32 - radius, r.y1 as f32 - radius, r.x1 - ri, r.y1 - ri),
        ] {
            let corner = Rect::new(xs, ys, xs + ri, ys + ri).intersect(self.clip);
            if corner.x0 >= corner.x1 || corner.y0 >= corner.y1 {
                continue;
            }
            for y in corner.y0..corner.y1 {
                let dy = y as f32 + 0.5 - cy;
                let (in0, in1) = span(cx, inner_half(radius, dy));
                let (in0, in1) = (in0.clamp(corner.x0, corner.x1), in1.clamp(corner.x0, corner.x1));
                let row = &mut self.px[y as usize * stride..y as usize * stride + stride];
                if in0 < in1 {
                    let dst = &mut row[in0 as usize..in1 as usize];
                    let w = if alpha >= 1.0 { 256 } else { alpha_w };
                    blend_slice_w(dst, c, w);
                }
                for x in (corner.x0..in0.max(corner.x0)).chain(in1.max(in0)..corner.x1) {
                    let d = ((x as f32 + 0.5 - cx).powi(2) + dy.powi(2)).sqrt() - radius;
                    let a = alpha * coverage(d);
                    if a > 0.0 {
                        let p = &mut row[x as usize];
                        if a >= 1.0 {
                            *p = solid_c;
                        } else {
                            let w = (a * 256.0) as u32;
                            *p = if w >= 256 { solid_c } else { mix_w(*p, c, w) };
                        }
                    }
                }
            }
        }
    }

    pub fn round_rect(&mut self, r: Rect, radius: f32, c: Color) {
        self.round_rect_alpha(r, radius, c, 1.0)
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, c: Color) {
        let area = Rect::new((cx - r - 1.0) as i32, (cy - r - 1.0) as i32, (cx + r + 1.0) as i32 + 1, (cy + r + 1.0) as i32 + 1)
            .intersect(self.clip);
        for y in area.y0..area.y1 {
            let dy = y as f32 + 0.5 - cy;
            // Pixels whose centre is within r - 0.5 are fully covered; beyond
            // r + 0.5 not at all. Only the ones between get a square root.
            let (out0, out1) = span(cx, ((r + 0.5) * (r + 0.5) - dy * dy).max(-1.0).sqrt() + 1.0);
            let (out0, out1) = (out0.max(area.x0), out1.min(area.x1));
            if out0 >= out1 {
                continue;
            }
            let (in0, in1) = span(cx, inner_half(r, dy));
            let (in0, in1) = (in0.clamp(out0, out1), in1.clamp(out0, out1));
            if in0 < in1 {
                self.fill(Rect::new(in0, y, in1, y + 1), whole(c));
            }
            for x in (out0..in0.max(out0)).chain(in1.max(in0)..out1) {
                let d = ((x as f32 + 0.5 - cx).powi(2) + dy.powi(2)).sqrt() - r;
                self.blend(x, y, c, coverage(d));
            }
        }
    }

    /// A circle's outline of the given width.
    pub fn ring(&mut self, cx: f32, cy: f32, r: f32, width: f32, c: Color) {
        self.arc(cx, cy, r, width, -std::f32::consts::PI, std::f32::consts::PI, c)
    }

    /// Part of a ring between two angles (radians; 0 is right, positive is up).
    pub fn arc(&mut self, cx: f32, cy: f32, r: f32, width: f32, from: f32, to: f32, c: Color) {
        let e = r + width;
        let area = Rect::new((cx - e) as i32, (cy - e) as i32, (cx + e) as i32 + 1, (cy + e) as i32 + 1).intersect(self.clip);
        let whole = from <= -std::f32::consts::PI && to >= std::f32::consts::PI;
        // Coverage is non-zero only within width / 2 + 0.5 of the radius.
        let (outer, inner) = (r + width / 2.0 + 0.5, r - width / 2.0 - 0.5);
        for y in area.y0..area.y1 {
            let fy = y as f32 + 0.5 - cy;
            let (o0, o1) = span(cx, (outer * outer - fy * fy).max(-1.0).sqrt() + 1.0);
            let (o0, o1) = (o0.max(area.x0), o1.min(area.x1));
            if o0 >= o1 {
                continue;
            }
            // The hole in the middle, shrunk by a pixel so no edge is skipped.
            let hole = if inner > 0.0 { inner * inner - fy * fy } else { -1.0 };
            let (h0, h1) = span(cx, if hole > 0.0 { hole.sqrt() - 1.0 } else { -1.0 });
            let (h0, h1) = (h0.clamp(o0, o1), h1.clamp(o0, o1));
            for x in (o0..h0.max(o0)).chain(h1.max(h0)..o1) {
                let fx = x as f32 + 0.5 - cx;
                let d = ((fx * fx + fy * fy).sqrt() - r).abs() - width / 2.0;
                let cov = coverage(d);
                if cov <= 0.0 {
                    continue;
                }
                if !whole {
                    let a = (-fy).atan2(fx);
                    if a < from || a > to {
                        continue;
                    }
                }
                self.blend(x, y, c, cov);
            }
        }
    }

    /// A segment with round ends.
    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, c: Color) {
        let area = Rect::new(
            (x0.min(x1) - width) as i32,
            (y0.min(y1) - width) as i32,
            (x0.max(x1) + width) as i32 + 1,
            (y0.max(y1) + width) as i32 + 1,
        )
        .intersect(self.clip);
        let (dx, dy) = (x1 - x0, y1 - y0);
        let l2 = dx * dx + dy * dy;
        for y in area.y0..area.y1 {
            for x in area.x0..area.x1 {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let t = if l2 > 0.0 { (((px - x0) * dx + (py - y0) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
                let d = ((px - x0 - t * dx).powi(2) + (py - y0 - t * dy).powi(2)).sqrt() - width / 2.0;
                self.blend(x, y, c, coverage(d));
            }
        }
    }

    /// A filled triangle, anti-aliased by 4x4 supersampling.
    pub fn triangle(&mut self, p: [[f32; 2]; 3], c: Color) {
        let edge = |a: [f32; 2], b: [f32; 2], x: f32, y: f32| (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]);
        let (minx, maxx) = (p[0][0].min(p[1][0]).min(p[2][0]), p[0][0].max(p[1][0]).max(p[2][0]));
        let (miny, maxy) = (p[0][1].min(p[1][1]).min(p[2][1]), p[0][1].max(p[1][1]).max(p[2][1]));
        let area = Rect::new(minx as i32 - 1, miny as i32 - 1, maxx as i32 + 2, maxy as i32 + 2).intersect(self.clip);
        for y in area.y0..area.y1 {
            for x in area.x0..area.x1 {
                let mut hits = 0;
                for sy in 0..4 {
                    for sx in 0..4 {
                        let (fx, fy) = (x as f32 + (sx as f32 + 0.5) / 4.0, y as f32 + (sy as f32 + 0.5) / 4.0);
                        let (e0, e1, e2) = (edge(p[0], p[1], fx, fy), edge(p[1], p[2], fx, fy), edge(p[2], p[0], fx, fy));
                        if (e0 >= 0.0 && e1 >= 0.0 && e2 >= 0.0) || (e0 <= 0.0 && e1 <= 0.0 && e2 <= 0.0) {
                            hits += 1;
                        }
                    }
                }
                self.blend(x, y, c, hits as f32 / 16.0);
            }
        }
    }

    /// Copy rows y0..y1 from another canvas of the same size (within the clip).
    pub fn copy_rows(&mut self, from: &Canvas, y0: i32, y1: i32) {
        let r = Rect::new(0, y0, self.w as i32, y1).intersect(self.clip);
        if r.is_empty() {
            return;
        }
        for y in r.y0..r.y1 {
            let (a, b) = (y as usize * self.w + r.x0 as usize, y as usize * self.w + r.x1 as usize);
            copy_u32(&mut self.px[a..b], &from.px[a..b]);
        }
    }
}

/// Half-width, at height dy from a circle's centre, of the pixels that are
/// fully covered (coverage exactly 1): those within radius - 0.5, less a
/// margin so float rounding never promotes an edge pixel.
fn inner_half(radius: f32, dy: f32) -> f32 {
    let r = radius - 0.5 - 0.01;
    if r <= 0.0 {
        return -1.0;
    }
    let h = r * r - dy * dy;
    if h <= 0.0 { -1.0 } else { h.sqrt() - 0.01 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The per-pixel reference the row-based shapes must match exactly.
    fn reference_circle(c: &mut Canvas, cx: f32, cy: f32, r: f32, col: Color) {
        for y in (cy - r - 1.0) as i32..=(cy + r + 1.0) as i32 {
            for x in (cx - r - 1.0) as i32..=(cx + r + 1.0) as i32 {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt() - r;
                c.blend(x, y, col, coverage(d));
            }
        }
    }
    fn reference_arc(c: &mut Canvas, cx: f32, cy: f32, r: f32, width: f32, from: f32, to: f32, col: Color) {
        let e = r + width;
        for y in (cy - e) as i32..=(cy + e) as i32 {
            for x in (cx - e) as i32..=(cx + e) as i32 {
                let (fx, fy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                let a = (-fy).atan2(fx);
                if a < from || a > to {
                    continue;
                }
                let d = ((fx * fx + fy * fy).sqrt() - r).abs() - width / 2.0;
                c.blend(x, y, col, coverage(d));
            }
        }
    }
    fn reference_round_rect(c: &mut Canvas, r: Rect, radius: f32, col: Color, alpha: f32) {
        let ri = (radius.ceil() as i32).min(r.width() / 2).min(r.height() / 2).max(0);
        let radius = radius.min(ri as f32);
        let solid = |s: &mut Canvas, q: Rect| {
            let q = q.intersect(s.bounds());
            for y in q.y0..q.y1 {
                for x in q.x0..q.x1 {
                    s.blend(x, y, col, alpha);
                }
            }
        };
        solid(c, Rect::new(r.x0 + ri, r.y0, r.x1 - ri, r.y1));
        solid(c, Rect::new(r.x0, r.y0 + ri, r.x0 + ri, r.y1 - ri));
        solid(c, Rect::new(r.x1 - ri, r.y0 + ri, r.x1, r.y1 - ri));
        for (cx, cy, xs, ys) in [
            (r.x0 as f32 + radius, r.y0 as f32 + radius, r.x0, r.y0),
            (r.x1 as f32 - radius, r.y0 as f32 + radius, r.x1 - ri, r.y0),
            (r.x0 as f32 + radius, r.y1 as f32 - radius, r.x0, r.y1 - ri),
            (r.x1 as f32 - radius, r.y1 as f32 - radius, r.x1 - ri, r.y1 - ri),
        ] {
            for y in ys..ys + ri {
                for x in xs..xs + ri {
                    let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt() - radius;
                    c.blend(x, y, col, alpha * coverage(d));
                }
            }
        }
    }
    fn pair() -> (Canvas, Canvas) {
        let mut a = Canvas::new(200, 200);
        a.gradient(a.bounds(), rgb(10, 20, 30), rgb(200, 100, 50));
        let mut b = Canvas::new(200, 200);
        b.px.copy_from_slice(&a.px);
        (a, b)
    }

    /// Eight at a time it gives what one at a time gives, at every weight, wherever the row begins and ends.
    /// A page's picture is made in memory that is there already, black as a new one, and no more than two are kept.
    #[test]
    fn the_memory_of_a_page_is_kept_for_the_next() {
        let mut a = Canvas::new(720, 1600);
        a.fill(a.bounds(), 0xFF12_3456);
        let at = a.px.as_ptr();
        // (the tests of this library run side by side, and others make pages as well: whoever took it, one that is given back is black again)
        drop(a);
        let b = Canvas::new(720, 1600);
        assert!(b.px.len() == 720 * 1600 && b.px.iter().all(|p| *p == rgb(0, 0, 0)), "{:?} {:?}", at, b.px.as_ptr());
        let many: Vec<Canvas> = (0..5).map(|_| Canvas::new(720, 1600)).collect();
        drop((b, many));
        assert!(KEPT.lock().unwrap().len() <= KEEPS);
        // a small one is not worth it, and a page is not taken for one
        drop(Canvas::new(40, 40));
        assert!(KEPT.lock().unwrap().iter().all(|v| v.capacity() >= LARGE));
    }

    #[test]
    fn a_row_blended_at_once_is_what_each_pixel_gives() {
        let mut q = 0x2545_f491u32;
        let mut rnd = || {
            q ^= q << 13;
            q ^= q >> 17;
            q ^= q << 5;
            q
        };
        for w in 0..=256u32 {
            let c = rnd();
            let row: Vec<u32> = (0..37).map(|k| if k % 5 == 0 { 0xffff_ffff } else if k % 7 == 0 { 0 } else { rnd() }).collect();
            for (from, to) in [(0, 37), (1, 9), (3, 36), (5, 5), (8, 16)] {
                let mut got = row.clone();
                blend_slice_w(&mut got[from..to], c, w);
                for (k, (g, a)) in got.iter().zip(&row).enumerate() {
                    let one = |s: u32| ((a >> s & 255) * (256 - w) + (c >> s & 255) * w + 128) >> 8;
                    let want = if !(from..to).contains(&k) || w == 0 { *a } else if w == 256 { c | 0xff00_0000 } else { 0xff00_0000 | one(16) << 16 | one(8) << 8 | one(0) };
                    assert_eq!(*g, want, "{k} of {from}..{to} at {w}");
                }
            }
        }
    }

    #[test]
    fn circles_match_reference() {
        for &(cx, cy, r) in &[(100.0, 100.0, 66.0), (50.3, 61.7, 4.0), (120.5, 80.25, 0.7), (0.0, 0.0, 30.0), (100.0, 100.0, 5.0)] {
            let (mut a, mut b) = pair();
            a.circle(cx, cy, r, rgb(255, 200, 10));
            reference_circle(&mut b, cx, cy, r, rgb(255, 200, 10));
            assert!(a.px[..] == b.px[..], "circle {cx} {cy} {r}");
        }
    }

    #[test]
    fn arcs_match_reference() {
        use std::f32::consts::PI;
        for &(cx, cy, r, w, from, to) in &[
            (100.0, 100.0, 40.0, 5.0, PI / 4.0, 3.0 * PI / 4.0),
            (100.0, 100.0, 24.0, 5.0, -PI, PI),
            (90.5, 99.5, 3.0, 4.0, -PI, PI),
            (100.0, 100.0, 60.0, 12.0, -PI / 2.0, PI),
        ] {
            let (mut a, mut b) = pair();
            a.arc(cx, cy, r, w, from, to, rgb(5, 250, 100));
            reference_arc(&mut b, cx, cy, r, w, from, to, rgb(5, 250, 100));
            assert!(a.px[..] == b.px[..], "arc {r} {w}");
        }
    }

    #[test]
    fn round_rects_match_reference() {
        for &(r, radius, alpha) in &[
            (Rect::new(10, 20, 180, 150), 30.0, 1.0),
            (Rect::new(10, 20, 180, 150), 22.0, 0.5),
            (Rect::new(0, 0, 200, 200), 0.0, 0.18),
            (Rect::new(40, 40, 50, 46), 9.0, 1.0),
            (Rect::new(-10, -5, 60, 70), 38.0, 1.0),
            (Rect::new(-10, -5, 60, 70), 38.0, 0.42),
        ] {
            let (mut a, mut b) = pair();
            a.round_rect_alpha(r, radius, rgb(90, 80, 200), alpha);
            reference_round_rect(&mut b, r, radius, rgb(90, 80, 200), alpha);
            assert!(a.px[..] == b.px[..], "round rect {r:?} {radius} {alpha}");
        }
    }

    #[test]
    fn round_rect_alpha_clipped_matches_reference() {
        let clips = [
            Rect::new(0, 0, 200, 200),
            Rect::new(15, 25, 160, 130),
            Rect::new(10, 20, 35, 45),
            Rect::new(155, 125, 195, 175),
            Rect::new(185, 185, 200, 200),
        ];
        for &clip in &clips {
            for &(r, radius, alpha) in &[
                (Rect::new(10, 20, 180, 150), 26.0, 0.37),
                (Rect::new(10, 20, 180, 150), 0.0, 0.18),
                (Rect::new(-12, 8, 170, 210), 34.0, 0.73),
                (Rect::new(10, 20, 180, 150), 26.0, 1.0),
            ] {
                let (mut a, mut b) = pair();
                a.set_clip(clip);
                b.set_clip(clip);
                a.round_rect_alpha(r, radius, rgb(90, 80, 200), alpha);
                reference_round_rect(&mut b, r, radius, rgb(90, 80, 200), alpha);
                assert!(a.px[..] == b.px[..], "clipped round rect clip={clip:?} r={r:?} radius={radius} alpha={alpha}");
            }
        }
    }

    #[test]
    fn clip_limits_drawing() {
        let (mut a, b) = pair();
        a.set_clip(Rect::new(50, 50, 60, 60));
        a.fill(a.bounds(), 0xff123456);
        a.circle(55.0, 55.0, 40.0, 0xff00ff00);
        for y in 0..200 {
            for x in 0..200 {
                let inside = (50..60).contains(&x) && (50..60).contains(&y);
                assert_eq!(a.get(x, y) == b.get(x, y), !inside, "pixel {x},{y}");
            }
        }
    }

    #[test]
    fn coverage_weights_match_float_path() {
        for a in 0..=255u8 {
            let float = (a as f32 / 255.0 * 256.0) as u32;
            assert_eq!(WEIGHT[a as usize] as u32, float, "coverage {a}");
        }
    }

    #[test]
    fn fast_span_and_copy_match_scalar() {
        for off in 0usize..5 {
            for len in [0usize, 1, 15, 16, 17, 19, 20, 63, 64, 65, 259] {
                let mut got = vec![0xdead_beefu32; off + len + 4];
                fill_u32(&mut got[off..off + len], 0x1234_5678);
                assert!(got[..off].iter().all(|&p| p == 0xdead_beef));
                assert!(got[off..off + len].iter().all(|&p| p == 0x1234_5678));
                assert!(got[off + len..].iter().all(|&p| p == 0xdead_beef));

                let src: Vec<u32> = (0..len)
                    .map(|i| 0xff00_0000 | ((i as u32).wrapping_mul(1103515245) & 0x00ff_ffff))
                    .collect();
                copy_u32(&mut got[off..off + len], &src);
                assert_eq!(&got[off..off + len], &src[..]);
                assert!(got[..off].iter().all(|&p| p == 0xdead_beef));
                assert!(got[off + len..].iter().all(|&p| p == 0xdead_beef));
            }
        }
        for &(total, src, len, dst) in &[
            (128usize, 40usize, 64usize, 0usize),
            (128, 0, 64, 40),
            (128, 10, 100, 12),
            (128, 12, 100, 10),
            (128, 20, 77, 3),
            (128, 3, 77, 20),
            (128, 19, 69, 3),
            (128, 3, 69, 19),
            (128, 21, 69, 6),
            (128, 6, 69, 21),
            (128, 18, 69, 3),
            (128, 3, 69, 18),
        ] {
            for base_off in 0usize..4 {
                let init: Vec<u32> = (0..base_off + total).map(|i| i as u32 + 1).collect();
                let mut a = init.clone();
                let mut b = init;
                copy_within_u32(&mut a[base_off..], src, src + len, dst);
                b[base_off..].copy_within(src..src + len, dst);
                assert_eq!(a, b, "copy_within_u32 mismatch ({base_off}, {total}, {src}, {len}, {dst})");
            }
        }
        let mut c1 = Canvas::new(40, 10);
        let mut c2 = Canvas::new(40, 10);
        for (i, p) in c1.px.iter_mut().enumerate() {
            let v = 0xff00_0000 | ((i as u32 * 97) & 0x00ff_ffff);
            *p = v;
            c2.px[i] = v;
        }
        c1.set_clip(Rect::new(3, 2, 35, 8));
        c2.set_clip(Rect::new(3, 2, 35, 8));
        for y in 0..10 {
            c1.blend_span8(y, 1, 38, rgb(240, 238, 230), (y * 27) as u8);
            for x in 1..38 {
                c2.blend8(x, y, rgb(240, 238, 230), (y * 27) as u8);
            }
        }
        assert_eq!(c1.px[..], c2.px[..]);
    }
}
