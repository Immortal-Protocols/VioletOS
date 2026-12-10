//! Software blits: the compositor has no GPU to hand pixels to (README.md),
//! so these loops are the whole rendering path.
//!
//! On the phone and in QEMU (32-bit Arm) the inner loops are NEON: 64 bytes a
//! pass for copies and fills, four source pixels a pass for the 3x widening
//! of a built-in app's row. The components are built without floating point
//! (armv7a-none-eabi), so the compiler itself never touches a NEON register
//! and the loops need not save any; the kernel is built with CONFIG_HAVE_FPU
//! and switches the registers with the thread. Everywhere else (the host
//! tests) the plain loops below run, and tests/neon/ runs the NEON loops
//! against them on an emulated Arm core.

/// Copy `src` over `dst` (as many pixels as the shorter holds).
pub fn copy(dst: &mut [u32], src: &[u32]) {
    let n = dst.len().min(src.len());
    let (Some(dst), Some(src)) = (dst.get_mut(..n), src.get(..n)) else { return };
    let done = neon::copy(dst, src);
    // Written so that nothing here can panic (the components carry no
    // panic messages, and their formatting code would triple Display's size).
    if let (Some(d), Some(s)) = (dst.get_mut(done..), src.get(done..)) {
        plain::copy(d, s);
    }
}

pub fn fill(dst: &mut [u32], color: u32) {
    let done = neon::fill(dst, color);
    if let Some(d) = dst.get_mut(done..) {
        plain::fill(d, color);
    }
}

/// Each pixel of `src` three times: `dst` holds three pixels for each.
pub fn widen3(dst: &mut [u32], src: &[u32]) {
    let n = src.len().min(dst.len() / 3);
    let (Some(dst), Some(src)) = (dst.get_mut(..3 * n), src.get(..n)) else { return };
    let done = neon::widen3(dst, src);
    if let (Some(d), Some(s)) = (dst.get_mut(3 * done..), src.get(done..)) {
        plain::widen3(d, s);
    }
}

/// The plain loops alone, to check the NEON ones against. On Arm they only
/// finish what the NEON loops left (under 16 pixels), so there they are
/// kept as loops: the compiler would otherwise call a general memcpy and
/// memset, which cost Display more code than everything else here.
pub mod plain {
    // On a 64-bit Arm device (aarch64-unknown-none) these loops are the
    // whole path, and they stay one 32-bit store a pixel too: the compiler
    // would otherwise widen them to 16-byte vector stores or memset, which
    // fault on a surface the kernel maps as device memory, where every access
    // must be aligned to its own size.
    #[inline(always)]
    fn put(d: &mut u32, p: u32) {
        #[cfg(any(target_arch = "arm", all(target_arch = "aarch64", target_os = "none")))]
        unsafe {
            core::ptr::write_volatile(d, p)
        }
        #[cfg(not(any(target_arch = "arm", all(target_arch = "aarch64", target_os = "none"))))]
        {
            *d = p;
        }
    }
    pub fn copy(dst: &mut [u32], src: &[u32]) {
        for (d, s) in dst.iter_mut().zip(src) {
            put(d, *s);
        }
    }
    pub fn fill(dst: &mut [u32], color: u32) {
        for d in dst {
            put(d, color);
        }
    }
    pub fn widen3(dst: &mut [u32], src: &[u32]) {
        for (d, s) in dst.chunks_exact_mut(3).zip(src) {
            for d in d {
                put(d, *s);
            }
        }
    }
}

// The loops below use d0-d7 without declaring them: they cannot be named as
// operands in this soft-float build (no `vfp2` feature, so the compiler
// itself never uses those registers; rustc refuses `out("d0")` here). A build
// with hardware float would have to declare them, so it is refused instead
// of silently corrupting the caller's floating-point registers. (Stable
// rustc does not expose Arm's float features to cfg; the hard-float ABI it
// does. Turning them on by -Ctarget-feature alone is unstable and not done.)
#[cfg(all(target_arch = "arm", any(target_abi = "eabihf", target_feature = "vfp2", target_feature = "neon")))]
compile_error!("blit.rs: declare d0-d7 as clobbers of the NEON loops before building with hardware float");
/// Each returns how many pixels (of the source, for `widen3`) it handled;
/// the caller finishes the rest.
#[cfg(target_arch = "arm")]
mod neon {
    use core::arch::asm;

    pub fn copy(dst: &mut [u32], src: &[u32]) -> usize {
        let blocks = dst.len() / 16;
        if blocks != 0 {
            unsafe {
                asm!(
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
                    options(nostack),
                );
            }
        }
        blocks * 16
    }

    pub fn fill(dst: &mut [u32], color: u32) -> usize {
        let blocks = dst.len() / 16;
        if blocks != 0 {
            unsafe {
                asm!(
                    ".fpu neon",
                    "vdup.32 q0, {c}",
                    "vmov q1, q0",
                    "2:",
                    "vst1.32 {{d0-d3}}, [{d}]!",
                    "vst1.32 {{d0-d3}}, [{d}]!",
                    "subs {n}, {n}, #1",
                    "bne 2b",
                    d = inout(reg) dst.as_mut_ptr() => _,
                    c = in(reg) color,
                    n = inout(reg) blocks => _,
                    options(nostack),
                );
            }
        }
        blocks * 16
    }

    pub fn widen3(dst: &mut [u32], src: &[u32]) -> usize {
        let blocks = src.len() / 4;
        if blocks != 0 {
            unsafe {
                asm!(
                    ".fpu neon",
                    "2:",
                    "vld1.32 {{d0-d1}}, [{s}]!",
                    "vmov q1, q0",
                    "vmov q2, q0",
                    // Element by element from three registers: p0 p0 p0 p1 p1 p1.
                    "vst3.32 {{d0, d2, d4}}, [{d}]!",
                    "vst3.32 {{d1, d3, d5}}, [{d}]!",
                    "subs {n}, {n}, #1",
                    "bne 2b",
                    d = inout(reg) dst.as_mut_ptr() => _,
                    s = inout(reg) src.as_ptr() => _,
                    n = inout(reg) blocks => _,
                    options(nostack),
                );
            }
        }
        blocks * 4
    }
}

/// AArch64 NEON blits: 64 bytes a pass for copies and fills, 4 source pixels
/// (48 bytes) a pass for 3x widening. Destination pointers are aligned to 16
/// bytes via the scalar loop first so every vector store is 16-byte aligned
/// and safe on both Normal memory and Device-mapped scanout surfaces.
#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
mod neon {
    use core::arch::asm;

    pub fn copy(dst: &mut [u32], src: &[u32]) -> usize {
        let lead = ((16 - (dst.as_ptr() as usize & 15)) & 15) >> 2;
        if dst.len() < lead + 16 {
            return 0;
        }
        if lead != 0 {
            if let (Some(d), Some(s)) = (dst.get_mut(..lead), src.get(..lead)) {
                super::plain::copy(d, s);
            }
        }
        let blocks = (dst.len() - lead) / 16;
        if blocks != 0 {
            unsafe {
                asm!(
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
        }
        lead + blocks * 16
    }

    pub fn fill(dst: &mut [u32], color: u32) -> usize {
        let lead = ((16 - (dst.as_ptr() as usize & 15)) & 15) >> 2;
        if dst.len() < lead + 16 {
            return 0;
        }
        if lead != 0 {
            if let Some(d) = dst.get_mut(..lead) {
                super::plain::fill(d, color);
            }
        }
        let blocks = (dst.len() - lead) / 16;
        if blocks != 0 {
            unsafe {
                asm!(
                    "dup v0.4s, {c:w}",
                    "mov v1.16b, v0.16b",
                    "mov v2.16b, v0.16b",
                    "mov v3.16b, v0.16b",
                    "2:",
                    "st1 {{v0.4s, v1.4s, v2.4s, v3.4s}}, [{d}], #64",
                    "subs {n}, {n}, #1",
                    "b.ne 2b",
                    d = inout(reg) dst.as_mut_ptr().add(lead) => _,
                    c = in(reg) color,
                    n = inout(reg) blocks => _,
                    out("v0") _,
                    out("v1") _,
                    out("v2") _,
                    out("v3") _,
                    options(nostack),
                );
            }
        }
        lead + blocks * 16
    }

    pub fn widen3(dst: &mut [u32], src: &[u32]) -> usize {
        // Advancing `lead` source pixels advances `dst` by `3 * lead` u32s.
        // Since `(r + 3 * r) % 4 == 0`, `lead = r` aligns `dst` to 16 bytes.
        let lead = ((dst.as_ptr() as usize) >> 2) & 3;
        if src.len() < lead + 4 {
            return 0;
        }
        if lead != 0 {
            if let (Some(d), Some(s)) = (dst.get_mut(..3 * lead), src.get(..lead)) {
                super::plain::widen3(d, s);
            }
        }
        let blocks = (src.len() - lead) / 4;
        if blocks != 0 {
            unsafe {
                asm!(
                    "2:",
                    "ld1 {{v0.4s}}, [{s}], #16",
                    "mov v1.16b, v0.16b",
                    "mov v2.16b, v0.16b",
                    "st3 {{v0.4s, v1.4s, v2.4s}}, [{d}], #48",
                    "subs {n}, {n}, #1",
                    "b.ne 2b",
                    d = inout(reg) dst.as_mut_ptr().add(3 * lead) => _,
                    s = inout(reg) src.as_ptr().add(lead) => _,
                    n = inout(reg) blocks => _,
                    out("v0") _,
                    out("v1") _,
                    out("v2") _,
                    options(nostack),
                );
            }
        }
        lead + blocks * 4
    }
}

#[cfg(not(any(target_arch = "arm", all(target_arch = "aarch64", target_feature = "neon"))))]
mod neon {
    pub fn copy(_: &mut [u32], _: &[u32]) -> usize {
        0
    }
    pub fn fill(_: &mut [u32], _: u32) -> usize {
        0
    }
    pub fn widen3(_: &mut [u32], _: &[u32]) -> usize {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pat(n: usize, seed: u32) -> std::vec::Vec<u32> {
        (0..n).map(|i| 0xff00_0000 | ((i as u32).wrapping_mul(2_654_435_761).wrapping_add(seed) & 0x00ff_ffff)).collect()
    }

    #[test]
    fn copy_matches_plain_across_alignments_and_lengths() {
        let src_buf = pat(96, 17);
        for d_off in 0..4usize {
            for s_off in 0..4usize {
                for len in 0..=80usize {
                    let mut got = vec![0xdead_beefu32; d_off + len + 4];
                    let mut want = got.clone();
                    copy(&mut got[d_off..d_off + len], &src_buf[s_off..s_off + len]);
                    plain::copy(&mut want[d_off..d_off + len], &src_buf[s_off..s_off + len]);
                    assert_eq!(got, want, "copy d_off={d_off} s_off={s_off} len={len}");
                }
            }
        }
    }

    #[test]
    fn fill_matches_plain_across_alignments_and_lengths() {
        let color = 0xff12_3456u32;
        for d_off in 0..4usize {
            for len in 0..=80usize {
                let mut got = vec![0xdead_beefu32; d_off + len + 4];
                let mut want = got.clone();
                fill(&mut got[d_off..d_off + len], color);
                plain::fill(&mut want[d_off..d_off + len], color);
                assert_eq!(got, want, "fill d_off={d_off} len={len}");
            }
        }
    }

    #[test]
    fn widen3_matches_plain_across_alignments_and_lengths() {
        let src_buf = pat(64, 99);
        for d_off in 0..4usize {
            for s_off in 0..4usize {
                for len in 0..=40usize {
                    let mut got = vec![0xdead_beefu32; d_off + 3 * len + 4];
                    let mut want = got.clone();
                    widen3(&mut got[d_off..d_off + 3 * len], &src_buf[s_off..s_off + len]);
                    plain::widen3(&mut want[d_off..d_off + 3 * len], &src_buf[s_off..s_off + len]);
                    assert_eq!(got, want, "widen3 d_off={d_off} s_off={s_off} len={len}");
                }
            }
        }
    }
}
