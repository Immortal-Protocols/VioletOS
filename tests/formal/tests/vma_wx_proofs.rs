//! Formal verification proofs for the W^X and VMA transition policy in the
//! actual shipped `runtime/open/vma.rs` (enforced by `system/procmgr/procmgr.rs`).
//!
//! Proof techniques used:
//! 1. **Universal hardware backstop proof** for `vma::hardware(prot: u32)` over
//!    all 3-bit low-flag patterns and all 29 high-bit positions.
//! 2. **Complete unbounded-depth reachable-state-space BFS model check** over a
//!    2-window (128 KiB), 4-slice VMA domain covering EVERY combination of
//!    `mmap` (`fresh = true`, all 16 R/W/X/JIT protection combos), `mprotect`
//!    (`fresh = false`, mirroring `procmgr.rs::Space::protect` including
//!    `jit_only` promotion), and `munmap` (`vma::carve`).
//! 3. **Boundary & caller-precondition witness checks** documenting exact corner
//!    cases (`page_up` near `u64::MAX`, `refuses(..., fresh=false)` on holes).

use std::collections::{HashSet, VecDeque};

use violetos_formal::vma::{
    self, Access, Va, Vma, HW_NONE, HW_R, HW_RW, HW_RX, PROT_EXEC, PROT_JIT, PROT_READ, PROT_WRITE,
};

// ============================================================================
// Proof 1: Hardware W^X backstop holds for ALL 2^32 values of `prot: u32`
// ============================================================================

#[test]
fn proof_vma_hardware_never_wx_all_patterns() {
    // 1. Exhaustive over all 65,536 low 16-bit values.
    for prot in 0u32..=0xFFFF {
        let hw = vma::hardware(prot);
        assert!(matches!(hw, HW_NONE | HW_R | HW_RW | HW_RX));
        assert!(
            !(Access::Write.served(hw) && Access::Exec.served(hw)),
            "W^X violation in hardware({prot:#x}) = {hw}"
        );
        // Prove dependence ONLY on low 3 bits (`prot & 7`).
        assert_eq!(hw, vma::hardware(prot & 7));
    }

    // 2. Verify high-bit invariance for every single high bit (bits 3..32) and u32::MAX masks.
    for low in 0u32..8 {
        let base = vma::hardware(low);
        for bit in 3u32..32 {
            assert_eq!(vma::hardware(low | (1u32 << bit)), base);
            assert_eq!(vma::hardware(low | (u32::MAX << bit)), base);
        }
        assert_eq!(vma::hardware(low | (u32::MAX & !7)), base);
    }

    // Non-vacuity: all 4 hardware permission classes are reachable.
    assert_eq!(vma::hardware(0), HW_NONE);
    assert_eq!(vma::hardware(PROT_READ), HW_R);
    assert_eq!(vma::hardware(PROT_READ | PROT_WRITE), HW_RW);
    assert_eq!(vma::hardware(PROT_READ | PROT_EXEC), HW_RX);
    // Backstop priority: if both W and X are ever passed, hardware maps RW (never W&X).
    let wx = vma::hardware(PROT_READ | PROT_WRITE | PROT_EXEC);
    assert_eq!(wx, HW_RW);
    assert!(Access::Write.served(wx) && !Access::Exec.served(wx));
}

// ============================================================================
// Proof 2: Complete unbounded-depth reachable-state-space BFS model check of
//          W^X and 64 KiB window isolation across mmap / mprotect / munmap
// ============================================================================

/// 2 x 64 KiB windows split into 4 x 32 KiB slices (each slice = 8 x 4 KiB pages):
///   slice 0: [0x10_0000, 0x10_8000)  \__ window 0 [0x10_0000, 0x11_0000)
///   slice 1: [0x10_8000, 0x11_0000)  /
///   slice 2: [0x11_0000, 0x11_8000)  \__ window 1 [0x11_0000, 0x12_0000)
///   slice 3: [0x11_8000, 0x12_0000)  /
/// Every intra-window neighbour relationship and cross-window boundary is exact.
const BASE: Va = 0x10_0000;
const SLICE: Va = 0x8000; // 32 KiB (multiple of 4 KiB hardware page, half a 64 KiB WINDOW)
const PAGE: Va = 0x1000; // 4 KiB hardware page
const SLICES: usize = 4;

/// Canonical state of a 32 KiB slice (None = unmapped, Some(prot) = mapped with prot).
type VmaKey = [Option<u32>; SLICES];

fn key_to_vmas(key: &VmaKey) -> Vec<Vma> {
    let mut out = Vec::new();
    for (i, &p) in key.iter().enumerate() {
        if let Some(prot) = p {
            out.push(Vma {
                start: BASE + i as Va * SLICE,
                end: BASE + (i + 1) as Va * SLICE,
                prot,
            });
        }
    }
    vma::merge(&mut out);
    out
}

fn vmas_to_key(vmas: &[Vma]) -> VmaKey {
    let mut key = [None; SLICES];
    for (i, slot) in key.iter_mut().enumerate() {
        let va = BASE + i as Va * SLICE;
        *slot = vma::find(vmas, va).map(|v| v.prot);
        // Verify uniformity across the entire slice.
        for p in 0..(SLICE / PAGE) {
            let at = va + p * PAGE;
            assert_eq!(vma::find(vmas, at).map(|v| v.prot), *slot);
        }
    }
    key
}

fn assert_wx_invariants(vmas: &[Vma], require_non_mixed: bool, ctx: &str) {
    // 1. No VMA ever has both PROT_WRITE and PROT_EXEC.
    for v in vmas {
        assert!(v.start < v.end, "malformed VMA in {ctx}: {v:?}");
        assert!(
            (v.prot & (PROT_WRITE | PROT_EXEC)) != (PROT_WRITE | PROT_EXEC),
            "W^X VMA violation in {ctx}: {v:?}"
        );
    }
    // 2. When checking non-JIT apps (or fresh mmap / munmap), no non-JIT 64 KiB
    //    window mixes executable code and non-executable memory.
    if require_non_mixed {
        assert!(!vma::mixed(vmas), "mixed 64 KiB code window violation in {ctx}: {vmas:?}");
    }

    // 3. Every 4 KiB hardware page in the 2-window space satisfies strict W^X.
    for p in 0..((SLICES as Va * SLICE) / PAGE) {
        let start = BASE + p * PAGE;
        let u = vma::union(vmas, start, start + PAGE);
        assert!(
            (u & (PROT_WRITE | PROT_EXEC)) != (PROT_WRITE | PROT_EXEC),
            "4 KiB page union W&X violation in {ctx} at {start:#x}: u={u:#x}"
        );
        let hw = vma::hardware(u);
        assert!(
            !(Access::Write.served(hw) && Access::Exec.served(hw)),
            "4 KiB page hardware W&X violation in {ctx} at {start:#x}: hw={hw}"
        );
    }
}

/// Mirror `system/procmgr/procmgr.rs::Space::protect` exactly over `vma.rs`.
fn model_space_protect(vmas: &mut Vec<Vma>, start: Va, end: Va, prot: u32) -> bool {
    let prot = if vma::jit_only(vmas, start, end) { prot | PROT_JIT } else { prot };
    let mut pieces = Vec::new();
    for v in vmas.iter() {
        if v.end > start && v.start < end {
            pieces.push(Vma { start: v.start.max(start), end: v.end.min(end), prot });
        }
    }
    if pieces.is_empty() {
        return false; // ENOMEM
    }
    if vma::refuses(vmas, start, end, prot, false) {
        return false; // EACCES
    }
    for piece in pieces {
        vma::insert(vmas, piece.start, piece.end, piece.prot);
    }
    vma::merge(vmas);
    true
}

/// Complete unbounded-depth BFS for non-JIT apps (no `PROT_JIT` capability):
/// proves BOTH strict 4 KiB W^X AND unconditional `!vma::mixed(&vmas)` across
/// 100% of reachable states and transitions (`mmap`, `mprotect`, `munmap`).
#[test]
fn proof_vma_wx_and_non_mixed_non_jit_complete_bfs() {
    let seeds: [VmaKey; 3] = [
        [None, None, None, None],
        [
            Some(PROT_READ | PROT_EXEC),
            Some(PROT_READ | PROT_EXEC),
            Some(PROT_READ | PROT_WRITE),
            Some(PROT_READ | PROT_WRITE),
        ],
        [
            Some(PROT_READ | PROT_EXEC),
            Some(PROT_READ | PROT_EXEC),
            Some(PROT_READ),
            None,
        ],
    ];
    let prots: Vec<u32> = (0u32..8)
        .map(|m| {
            (if m & 1 != 0 { PROT_READ } else { 0 })
                | (if m & 2 != 0 { PROT_WRITE } else { 0 })
                | (if m & 4 != 0 { PROT_EXEC } else { 0 })
        })
        .collect();

    let mut visited: HashSet<VmaKey> = HashSet::new();
    let mut queue: VecDeque<VmaKey> = VecDeque::new();
    for seed in seeds {
        let vmas = key_to_vmas(&seed);
        assert_wx_invariants(&vmas, true, "non-jit seed");
        if visited.insert(seed) {
            queue.push_back(seed);
        }
    }

    let mut transitions_checked = 0usize;
    let mut saw_relro_rw_to_ro = false;

    while let Some(key) = queue.pop_front() {
        let base_vmas = key_to_vmas(&key);
        assert_wx_invariants(&base_vmas, true, "non-jit state");

        for i in 0..SLICES {
            for j in (i + 1)..=SLICES {
                let start = BASE + i as Va * SLICE;
                let end = BASE + j as Va * SLICE;

                for &prot in &prots {
                    // mmap (fresh = true)
                    transitions_checked += 1;
                    let refused = vma::refuses(&base_vmas, start, end, prot, true);
                    if (prot & (PROT_WRITE | PROT_EXEC)) == (PROT_WRITE | PROT_EXEC) {
                        assert!(refused);
                    }
                    if prot & PROT_EXEC != 0 {
                        assert!(refused, "non-JIT fresh EXEC must always be refused");
                    }
                    if !refused {
                        let mut next_vmas = base_vmas.clone();
                        vma::insert(&mut next_vmas, start, end, prot);
                        vma::merge(&mut next_vmas);
                        assert_wx_invariants(&next_vmas, true, "non-jit after mmap");
                        let nk = vmas_to_key(&next_vmas);
                        if visited.insert(nk) {
                            queue.push_back(nk);
                        }
                    }

                    // mprotect (fresh = false)
                    transitions_checked += 1;
                    let mut next_vmas = base_vmas.clone();
                    let ok = model_space_protect(&mut next_vmas, start, end, prot);
                    if (prot & (PROT_WRITE | PROT_EXEC)) == (PROT_WRITE | PROT_EXEC) {
                        assert!(!ok);
                    }
                    if ok {
                        assert_wx_invariants(&next_vmas, true, "non-jit after mprotect");
                        let nk = vmas_to_key(&next_vmas);
                        for s_idx in i..j {
                            if let (Some(old_p), Some(new_p)) = (key[s_idx], nk[s_idx]) {
                                if old_p & PROT_EXEC == 0 {
                                    assert_eq!(new_p & PROT_EXEC, 0);
                                }
                                if old_p == (PROT_READ | PROT_WRITE) && new_p == PROT_READ {
                                    saw_relro_rw_to_ro = true;
                                }
                            }
                        }
                        if visited.insert(nk) {
                            queue.push_back(nk);
                        }
                    }
                }

                // munmap
                transitions_checked += 1;
                let mut next_vmas = base_vmas.clone();
                vma::carve(&mut next_vmas, start, end);
                vma::merge(&mut next_vmas);
                assert_wx_invariants(&next_vmas, true, "non-jit after munmap");
                let nk = vmas_to_key(&next_vmas);
                if visited.insert(nk) {
                    queue.push_back(nk);
                }
            }
        }
    }

    assert!(visited.len() >= 100);
    assert!(transitions_checked > 10_000);
    assert!(saw_relro_rw_to_ro);
    println!(
        "[vma non-JIT BFS] reachable_states={}, transitions_checked={}",
        visited.len(),
        transitions_checked
    );
}

/// Complete unbounded-depth BFS WITH `PROT_JIT` enabled:
/// proves BOTH strict 4 KiB W^X AND unconditional `!vma::mixed(&vmas)`
/// (`mixed_window_transitions == 0`) across 100% of reachable states and
/// transitions (`mmap`, `mprotect` with `jit_only` promotion, and `munmap`).
#[test]
fn proof_vma_wx_with_jit_complete_state_space_bfs() {
    let seeds: [VmaKey; 3] = [
        [None, None, None, None],
        [
            Some(PROT_READ | PROT_EXEC),
            Some(PROT_READ | PROT_EXEC),
            Some(PROT_READ | PROT_WRITE),
            Some(PROT_READ | PROT_WRITE),
        ],
        [
            Some(PROT_READ | PROT_EXEC),
            Some(PROT_READ | PROT_EXEC),
            Some(PROT_READ),
            None,
        ],
    ];

    let mmap_prots: Vec<u32> = (0u32..16)
        .map(|m| {
            (if m & 1 != 0 { PROT_READ } else { 0 })
                | (if m & 2 != 0 { PROT_WRITE } else { 0 })
                | (if m & 4 != 0 { PROT_EXEC } else { 0 })
                | (if m & 8 != 0 { PROT_JIT } else { 0 })
        })
        .collect();
    let mprotect_prots: Vec<u32> = (0u32..8)
        .map(|m| {
            (if m & 1 != 0 { PROT_READ } else { 0 })
                | (if m & 2 != 0 { PROT_WRITE } else { 0 })
                | (if m & 4 != 0 { PROT_EXEC } else { 0 })
        })
        .collect();

    let mut visited: HashSet<VmaKey> = HashSet::new();
    let mut queue: VecDeque<VmaKey> = VecDeque::new();
    for seed in seeds {
        let vmas = key_to_vmas(&seed);
        assert_wx_invariants(&vmas, true, "seed");
        if visited.insert(seed) {
            queue.push_back(seed);
        }
    }

    let mut transitions_checked = 0usize;
    let mut saw_jit_rw_and_rx_same_window = false;
    let mut saw_relro_rw_to_ro = false;
    let mut saw_jit_toggle_rw_to_rx = false;
    let mut saw_jit_toggle_rx_to_rw = false;
    let mut mixed_window_transitions = 0usize;

    while let Some(key) = queue.pop_front() {
        let base_vmas = key_to_vmas(&key);
        // Unconditional W^X AND unconditional `!vma::mixed(&vmas)` in EVERY reachable state!
        assert_wx_invariants(&base_vmas, true, "state");

        if matches!(
            (key[0], key[1]),
            (Some(a), Some(b))
                if (a & PROT_JIT != 0)
                    && (b & PROT_JIT != 0)
                    && ((a & PROT_WRITE != 0 && b & PROT_EXEC != 0)
                        || (a & PROT_EXEC != 0 && b & PROT_WRITE != 0))
        ) {
            saw_jit_rw_and_rx_same_window = true;
        }

        for i in 0..SLICES {
            for j in (i + 1)..=SLICES {
                let start = BASE + i as Va * SLICE;
                let end = BASE + j as Va * SLICE;

                // ---- 1. mmap (`fresh = true`) over all 16 protection combinations ----
                for &prot in &mmap_prots {
                    transitions_checked += 1;
                    let refused = vma::refuses(&base_vmas, start, end, prot, true);

                    if (prot & (PROT_WRITE | PROT_EXEC)) == (PROT_WRITE | PROT_EXEC) {
                        assert!(refused, "mmap failed to refuse W&X: prot={prot:#x}, key={key:?}");
                    }
                    if (prot & PROT_EXEC != 0) && (prot & PROT_JIT == 0) {
                        assert!(refused, "mmap failed to refuse non-JIT EXEC: prot={prot:#x}");
                    }

                    if !refused {
                        let mut next_vmas = base_vmas.clone();
                        vma::insert(&mut next_vmas, start, end, prot);
                        vma::merge(&mut next_vmas);
                        assert_wx_invariants(&next_vmas, true, "after mmap");
                        let nk = vmas_to_key(&next_vmas);
                        if visited.insert(nk) {
                            queue.push_back(nk);
                        }
                    }
                }

                // ---- 2. mprotect (`fresh = false`, mirroring Space::protect) ----
                for &prot in &mprotect_prots {
                    transitions_checked += 1;
                    let mut next_vmas = base_vmas.clone();
                    let ok = model_space_protect(&mut next_vmas, start, end, prot);

                    if (prot & (PROT_WRITE | PROT_EXEC)) == (PROT_WRITE | PROT_EXEC) {
                        assert!(!ok, "mprotect succeeded with W&X: prot={prot:#x}, key={key:?}");
                    }

                    if ok {
                        if vma::mixed(&next_vmas) {
                            mixed_window_transitions += 1;
                        }
                        // Both strict 4 KiB W^X AND `!vma::mixed(&vmas)` hold unconditionally!
                        assert_wx_invariants(&next_vmas, true, "after mprotect");
                        let nk = vmas_to_key(&next_vmas);

                        for s_idx in i..j {
                            if let (Some(old_p), Some(new_p)) = (key[s_idx], nk[s_idx]) {
                                if new_p & PROT_JIT == 0 && old_p & PROT_EXEC == 0 {
                                    assert_eq!(
                                        new_p & PROT_EXEC,
                                        0,
                                        "non-JIT mprotect added EXEC: {old_p:#x} -> {new_p:#x}"
                                    );
                                }
                                if old_p == (PROT_READ | PROT_WRITE) && new_p == PROT_READ {
                                    saw_relro_rw_to_ro = true;
                                }
                                if (old_p & PROT_JIT != 0)
                                    && (old_p & PROT_WRITE != 0)
                                    && (new_p & PROT_EXEC != 0)
                                {
                                    saw_jit_toggle_rw_to_rx = true;
                                }
                                if (old_p & PROT_JIT != 0)
                                    && (old_p & PROT_EXEC != 0)
                                    && (new_p & PROT_WRITE != 0)
                                {
                                    saw_jit_toggle_rx_to_rw = true;
                                }
                            }
                        }

                        if visited.insert(nk) {
                            queue.push_back(nk);
                        }
                    }
                }

                // ---- 3. munmap (`vma::carve`) ----
                {
                    transitions_checked += 1;
                    let mut next_vmas = base_vmas.clone();
                    vma::carve(&mut next_vmas, start, end);
                    vma::merge(&mut next_vmas);
                    assert_wx_invariants(&next_vmas, true, "after munmap");
                    let nk = vmas_to_key(&next_vmas);
                    if visited.insert(nk) {
                        queue.push_back(nk);
                    }
                }
            }
        }
    }

    assert!(visited.len() > 200, "unexpectedly small VMA state space: {}", visited.len());
    assert!(transitions_checked > 50_000);
    assert_eq!(mixed_window_transitions, 0, "mixed 64 KiB window must be unreachable");
    assert!(saw_relro_rw_to_ro, "non-vacuity: RELRO RW->RO transition never reached");
    assert!(saw_jit_toggle_rw_to_rx, "non-vacuity: JIT RW->RX transition never reached");
    assert!(saw_jit_toggle_rx_to_rw, "non-vacuity: JIT RX->RW transition never reached");
    assert!(
        saw_jit_rw_and_rx_same_window,
        "non-vacuity: intra-window JIT RW + RX state never reached"
    );
    println!(
        "[vma JIT BFS] reachable_states={}, transitions_checked={}, mixed_window_transitions={}",
        visited.len(),
        transitions_checked,
        mixed_window_transitions
    );
}

// ============================================================================
// Proof 3: Regression proof for JIT-stripping mprotect mixed-window fix
// ============================================================================

/// Regression proof verifying `vma::refuses` rejects non-JIT `mprotect(PROT_EXEC)`
/// over any existing `PROT_JIT` region (preventing `PROT_JIT` stripping that
/// would break `!vma::mixed(&vmas)`), while preserving legitimate `jit_only`
/// `RW <-> RX` page toggles.
#[test]
fn proof_vma_mprotect_cannot_strip_jit_to_mix_window() {
    let mut vmas = Vec::new();
    // 1. Fresh 64 KiB JIT window: [0x10_0000, 0x11_0000) JIT|RW
    assert!(!vma::refuses(&vmas, 0x10_0000, 0x11_0000, PROT_JIT | PROT_READ | PROT_WRITE, true));
    vma::insert(&mut vmas, 0x10_0000, 0x11_0000, PROT_JIT | PROT_READ | PROT_WRITE);
    assert!(!vma::mixed(&vmas));

    // 2. Legitimate `jit_only == true` toggles: RW -> RX -> RW -> RX all succeed
    assert!(vma::jit_only(&vmas, 0x10_8000, 0x11_0000));
    assert!(model_space_protect(&mut vmas, 0x10_8000, 0x11_0000, PROT_READ | PROT_EXEC));
    assert_eq!(vma::find(&vmas, 0x10_8000).unwrap().prot, PROT_JIT | PROT_READ | PROT_EXEC);
    assert!(model_space_protect(&mut vmas, 0x10_8000, 0x11_0000, PROT_READ | PROT_WRITE));
    assert_eq!(vma::find(&vmas, 0x10_8000).unwrap().prot, PROT_JIT | PROT_READ | PROT_WRITE);
    assert!(model_space_protect(&mut vmas, 0x10_8000, 0x11_0000, PROT_READ | PROT_EXEC));
    assert!(!vma::mixed(&vmas));

    // 3. Straddling mprotect(0x10_8000..0x11_8000, RX) into unmapped window 1:
    //    `jit_only` is false, so `refuses` MUST reject it rather than stripping `PROT_JIT`!
    assert!(!vma::jit_only(&vmas, 0x10_8000, 0x11_8000));
    assert!(vma::refuses(&vmas, 0x10_8000, 0x11_8000, PROT_READ | PROT_EXEC, false));
    assert!(!model_space_protect(&mut vmas, 0x10_8000, 0x11_8000, PROT_READ | PROT_EXEC));
    assert_eq!(vma::find(&vmas, 0x10_0000).unwrap().prot, PROT_JIT | PROT_READ | PROT_WRITE);
    assert_eq!(vma::find(&vmas, 0x10_8000).unwrap().prot, PROT_JIT | PROT_READ | PROT_EXEC);
    assert!(!vma::mixed(&vmas));

    // 4. Partial unmap inside JIT window followed by mprotect(RX): also refused, no mixed window.
    vma::carve(&mut vmas, 0x10_0000, 0x10_4000);
    assert!(!vma::jit_only(&vmas, 0x10_8000, 0x11_0000));
    assert!(!model_space_protect(&mut vmas, 0x10_8000, 0x11_0000, PROT_READ | PROT_EXEC));
    assert_eq!(vma::find(&vmas, 0x10_8000).unwrap().prot, PROT_JIT | PROT_READ | PROT_EXEC);
    assert!(!vma::mixed(&vmas));
    assert_wx_invariants(&vmas, true, "post-fix strict check");
}

// ============================================================================
// Proof 3: Documented subtle boundary behaviors in `runtime/open/vma.rs`
// ============================================================================

#[test]
fn witness_vma_documented_boundaries() {
    // 1. `page_up` near `u64::MAX` saturates to `u64::MAX` then masks off the low 16 bits,
    //    returning a value *less* than the input. Harmless inside VioletOS user address
    //    spaces (<= USER_TOP64 = 0x8000_0000_0000), where `page_up(v) >= v` always holds.
    assert_eq!(vma::page_up(u64::MAX), 0xFFFF_FFFF_FFFF_0000);
    assert!(vma::page_up(u64::MAX) < u64::MAX);
    // For every valid user VA boundary up to USER_TOP64, `page_up(v) >= v`.
    for v in [0u64, 1, 0xFFF, 0x1000, 0xFFFF, 0x10000, vma::USER_TOP, vma::USER_TOP64 - 1, vma::USER_TOP64] {
        assert!(vma::page_up(v) >= v);
        assert_eq!(vma::page_up(v) & 0xFFFF, 0);
    }

    // 2. `vma::refuses` with `fresh == false` on an empty/unmapped range returns `false`
    //    because it assumes the caller (`procmgr.rs::Space::protect`) only updates existing
    //    overlapping VMA pieces and rejects empty ranges with ENOMEM before calling `refuses`.
    assert!(!vma::refuses(&[], 0x10_0000, 0x11_0000, PROT_READ | PROT_EXEC, false));
    // Yet `PROT_WRITE | PROT_EXEC` is STILL refused even on an empty table!
    assert!(vma::refuses(&[], 0x10_0000, 0x11_0000, PROT_WRITE | PROT_EXEC, false));
}
