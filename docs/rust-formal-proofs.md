# Formal Verification of VioletOS Pure-Rust Enforcement Boundaries

This document describes the formal verification suite in `tests/formal/` targeting VioletOS's **actual shipped** pure-Rust security-enforcement modules—imported directly via `#[path = "..."]` in `tests/formal/src/lib.rs` with zero copied or simplified models:

1. **`system/compositor/scene.rs`** — Trusted UI band (`BAND_H = 72` in `system/compositor/trusted.rs`, parameterized over arbitrary `band: u32`), lock-screen / passcode-pad / permission-prompt `cover` isolation, damage-list closure, and touch-routing confidentiality.
2. **`system/procmgr/frames.rs`** — Process-manager physical frame ledger: strict single-owner partitioning across app address spaces, `SHARED` / `ORPHAN` / `SEALED` / `SEALED_ORPHAN` isolation, 12-bit mapping refcount non-overflow/non-underflow, use-after-free prevention, and `shared`/`sealed` accounting.
3. **`runtime/open/vma.rs`** (enforced by `system/procmgr/procmgr.rs`) — W^X hardware backstop (`vma::hardware`), VMA W^X transition rules (`vma::refuses`, `vma::insert`, `vma::carve`, `vma::merge`, `vma::jit_only`), and 64 KiB code-window non-mixing (`vma::mixed`).

---

## Verification Methods & Tooling Honesty

Tooling checked on the verification host (macOS arm64):
- **Installed:** `rustc 1.100.1`, `cargo 1.100.1` (`/Users/bigdaddy/Documents/Codex/2026-11-23/ok-x20/work/host-tools/cargo/bin`).
- **Not installed on this host:** `cargo-kani` / `kani`, `z3`, `cbmc`, `cvc5`, `miri`, Homebrew.

To provide **real mathematical guarantees runnable today** while staying 100% ready for symbolic CBMC/SMT checking via Kani, `tests/formal/` ships two complementary layers over the exact same shipped source files:

| Layer | Location | What Was Executed on This Host | Proof Strength |
| :--- | :--- | :--- | :--- |
| **Exhaustive finite-domain proofs & unbounded-depth BFS state-space model checks** | `tests/formal/tests/{scene_proofs,frames_proofs,vma_wx_proofs}.rs` | **Executed and passing** (`cargo test` & `cargo test --release`, 14/14 passed, 0 warnings) | **Deterministic & complete** over exact finite domains, equivalence-class partitions, and 100% of reachable states of the finite bisimulation quotients (arbitrary path depth, zero randomness). |
| **Symbolic bit-vector bounded model checking (`#[cfg(kani)] #[kani::proof]`)** | `tests/formal/src/kani_proofs.rs` (15 harnesses) | **Not executed by CBMC on this host** (Kani not installed); **type-checked cleanly (`-D warnings`)** against `scene.rs`, `frames.rs`, and `vma.rs` | Ready for `cargo kani --manifest-path tests/formal/Cargo.toml` on any Kani-equipped host; uses full symbolic `u32`/`i32`/`u64`/`bool` inputs and `kani::cover!` non-vacuity checks. |

---

## Summary of Proved Properties

### 1. Compositor (`system/compositor/scene.rs`)

> **Note on band height:** `scene.rs` parameterizes the trusted band via `set_band(rows: u32)` (clamped to `H = 1600`). In shipped VioletOS, `system/compositor/trusted.rs` defines `BAND_H = 72`. All proofs cover **all** `band: u32` (specifically including both `32` and shipped `72`, plus `0`, `H`, and `u32::MAX`).

- **Theorem 1.1 — Region Partition (`proof_scene_client_and_system_region_partition_exhaustive` / `kani_scene_region_partition`):**
  - *Checked:* All 1,601 canonical values `band ∈ 0..=1600` plus boundary values up to `u32::MAX` × all 4 `(covered, on)` combinations (6,428 states).
  - *Proved:* `client_region()` and `system_region()` are strictly disjoint (`intersect().is_empty()`); `covered || !on ==> client_region().is_empty()`; whenever non-empty, `client_region() == Rect::new(0, band.min(H), W, H)`.
- **Theorem 1.2 — Trusted Band Integrity & Overflow Freedom of `Scene::submit` (`proof_scene_submit_trusted_band_integrity_all_scales_and_boundaries`, `proof_scene_submit_exhaustive_all_row_pairs_for_openruntime` / `kani_scene_submit_trusted_band_integrity`):**
  - *Checked:*
    - All 64 valid scales `(sx, sy) ∈ [1..=8] × [1..=8]` × 12 `band` values (`0, 1, 31, 32, 33, 71, 72, 73, H-1, H, H+1, u32::MAX`) × `(covered, on)` × `client` × full hostile boundary grids including `u32::MAX / s`, `u32::MAX - 1`, `u32::MAX`.
    - 100% exhaustive sweep over all 1,282,401 valid row pairs `(y0, y1)` with `0 <= y0 <= y1 <= 1600` at 1×1 scale (OpenRuntime's native scale) for both `band = 32` and shipped `BAND_H = 72`.
  - *Proved:* Zero panics or integer overflows (`r.x1 > W` and `r.y1 > H` guard `r.x1 * sx` / `r.y1 * sy` for `sx, sy <= 8`); every `Ok(out)` satisfies `out.y0 >= band.min(H)`, `out.y1 <= H`, `out.x1 <= W`, and `out.intersect(&system_region()).is_empty()`; every `Err(_)` leaves `damage` untouched; all 6 outcomes (`Ok` and all 5 `Refusal` variants) are non-vacuously reached.
- **Theorem 1.3 — Cover / Lock-Screen Blocking (`proof_scene_cover_blocks_every_submission_preserving_damage` / `kani_scene_submit_blocked_when_covered_or_off`):**
  - *Proved:* Whenever `covered == true` (lock screen, passcode pad, permission prompt) or `!on`, `submit` unconditionally returns `Err(_)` and preserves existing `damage.rects()` byte-for-byte.
- **Theorem 1.4 — `Damage::add` Band Lower-Bound Closure (`proof_damage_add_closed_below_trusted_band_including_full_collapse` / `kani_scene_damage_add_preserves_band_lower_bound`):**
  - *Proved:* `Rect::bound` preserves `y0 >= band`, and sequences of 16+ disjoint client submissions that overflow `DAMAGE_RECTS = 8` and trigger full-table bounding-box collapse never produce a damage rectangle intersecting `y < band.min(H)`.
  - *Scope note:* System-initiated operations (`set_band`, `set_power`) intentionally add system rows to `Scene::damage` so Display redraws them; client-only damage remains strictly below `band.min(H)`.
- **Theorem 1.5 — Touch Routing Confidentiality (`proof_scene_route_complete_state_space_bfs_confidentiality` / `kani_scene_route_*`):**
  - *Checked:* Complete unbounded-depth BFS over the exact finite bisimulation quotient of `Scene` (**128 reachable states, 10,880 transitions** across `route` with all coordinate equivalence classes × `down` × `synthetic` × `trusted`, plus `set_cover`, `set_front`, `set_band`, `set_power`).
  - *Proved across all reachable paths of arbitrary length:*
    1. A real touch that starts on the trusted band (`y < band.min(H)`), outside the screen, while `covered == true`, while `!on`, or with `front == 0` routes to `Route::System` and **never** delivers any event to `Route::Client(_)` through touch-up, even if `set_cover(false)`, `set_band(...)`, or `set_front(...)` occur mid-gesture.
    2. Whenever `covered == true`, `route` **never** returns `Route::Client(_)` for any `(x, y, down, synthetic, trusted)`.
    3. If `set_cover(true)` or `set_front(...)` interrupts an active client gesture, `grab` transitions to `Grab::Dead` and all remaining events until touch-up return `Route::Nowhere` (neither leaking to `Client` nor handing the tail of an app gesture to `System`).
    4. Synthetic touches (`synthetic == true`) **never** reach `Route::System`, never reach `Route::Client(_)` if `!trusted || covered || !on || front == 0 || grab == Grab::System || y < band.min(H)`, and never mutate `grab`.
  - *Documented precondition:* `set_power(false)` explicitly drops any active gesture (`self.grab = Grab::None`). In VioletOS Display, screen-off also engages the lock screen (`set_cover(true)`), so waking while a finger stays down remains covered.

---

### 2. Frame Ledger (`system/procmgr/frames.rs`)

- **Theorem 2.1 — Unconditional Ownership Partitioning, Shared/Sealed Isolation & Accounting (`proof_frames_complete_state_space_bfs_ownership_and_accounting`, `proof_frames_release_rejects_reserved_shared_owners` / `kani_frames_*`):**
  - *Checked:* Complete unbounded-depth BFS over a 2-in-range-page + 2-out-of-range-sentinel-page pool (`[lo=1, hi=3)`) with multiple private app slots (`1`, `2`), **unconstrained owner arguments on both `claim` and `release`** (including `0`, `SEALED_ORPHAN`, `SEALED`, `ORPHAN`, `SHARED`, `OWNERS`, `u32::MAX`), and full `SHARED` / `ORPHAN` / `SEALED` / `SEALED_ORPHAN` / `code_ready` lifecycles (**400/400 reachable states, 28,400 transitions**), verified step-by-step against an independent ghost model.
  - *Proved unconditionally (no caller precondition on `release` required):*
    1. A frame held by App A can never be `claim`ed, `release`d, `share`d, `map_shared`, `unmap_shared`, or `orphan`ed by App B or any other caller.
    2. `SHARED`, `ORPHAN`, `SEALED`, and `SEALED_ORPHAN` frames can never be `claim`ed or `release`d by any `owner: u32` (including reserved shared owner tags) and remain isolated until both orphaned and unmapped to zero.
    3. Releasing the last private mapping or unmapping the last mapping of an orphaned shared/sealed page restores `owner == 0`, clears `is_sealed` and `code_ready`, and leaves zero stale claims.
    4. Exact accounting invariants hold at every reachable state: `f.shared == |{p : is_shared(owner(p))}|`, `f.sealed == |{p : is_sealed(owner(p))}|`, `f.sealed <= f.shared`, and `f.held_by(a)` matches the ghost model.
    5. `share_as(idx, true)` always clears `code_ready(idx)` so stale icache readiness can never persist across page reuse.
- **Theorem 2.2 — Exact 12-Bit Count Saturation & Owner Bit Non-Interference (`proof_frames_bitpacking_and_count_saturation_exact`):**
  - *Checked:* Full `0..=4095` refcount fill and drain for private owners (`1` and max private owner `OWNERS - 5`), `SHARED`/`ORPHAN`, and `SEALED`/`SEALED_ORPHAN`, plus inverted and shrinking `limit(lo, hi)` ranges.
  - *Proved:* The 4096th `claim` or `map_shared` returns `Err(Refused::Count)` without carrying into the upper 20-bit owner field; draining to 0 never underflows; shrinking `hi` refuses new claims above `hi` while allowing existing holders to release cleanly.
- **Residual Notes:**
  - `Frames::refused += 1` uses checked addition in debug builds (wrapping in release) rather than `saturating_add(1)`; bounded sequences cannot overflow it, though `u32::MAX` refused claims would.

---

### 3. W^X / VMA Policy (`runtime/open/vma.rs` & `procmgr.rs::Space::protect`)

- **Theorem 3.1 — Hardware W^X Backstop (`proof_vma_hardware_never_wx_all_patterns` / `kani_vma_hardware_never_wx`):**
  - *Proved for all $2^{32}$ `u32` inputs:* `vma::hardware(prot)` depends solely on `prot & 7`, returns strictly `{HW_NONE, HW_R, HW_RW, HW_RX}`, and never permits `Access::Write.served(hw) && Access::Exec.served(hw)`.
- **Theorem 3.2 — Non-JIT W^X and 64 KiB Non-Mixing (`proof_vma_wx_and_non_mixed_non_jit_complete_bfs`):**
  - *Checked:* Complete unbounded-depth BFS over a 2-window (128 KiB), 4-slice VMA domain seeded from empty and static-ELF layouts (**825 reachable states, 140,250 transitions** across `mmap`, `mprotect`, and `munmap`).
  - *Proved:* Zero reachable VMAs or 4 KiB hardware pages ever hold `PROT_WRITE | PROT_EXEC`; non-JIT `mmap` never creates `PROT_EXEC`; non-JIT `mprotect` never adds `PROT_EXEC` to any non-exec byte; `!vma::mixed(&vmas)` holds in **100%** of reachable non-JIT states.
- **Theorem 3.3 — JIT-Capable W^X and Unconditional 64 KiB Non-Mixing (`proof_vma_wx_with_jit_complete_state_space_bfs`, `proof_vma_mprotect_cannot_strip_jit_to_mix_window` / `kani_vma_mprotect_preserves_wx_and_non_mixed`):**
  - *Checked:* Complete unbounded-depth BFS with `PROT_JIT` enabled across all 16 `mmap` flag combos, all 8 `mprotect` combos (with `Space::protect`'s `jit_only` promotion), and `munmap` (**5,913 reachable states, 1,478,250 transitions**).
  - *Proved:*
    1. **Strict 4 KiB W^X holds unconditionally** across all 5,913 reachable states and 1,478,250 transitions—no VMA and no 4 KiB hardware page ever has simultaneous `PROT_WRITE` and `PROT_EXEC`.
    2. **Unconditional 64 KiB non-mixing (`!vma::mixed(&vmas)`) holds across 100% of reachable states** (`mixed_window_transitions == 0`, down from 1,344 before the fix).
    3. Non-vacuity verified: legitimate RELRO (`RW -> RO`), JIT `RW <-> RX` page toggles, and intra-window `JIT|RW + JIT|RX` coexistence are all still reached.

---

## Bugs Discovered on `origin/main` and Fixed on This Branch

Both bugs below were discovered automatically by our formal verification suite on `origin/main`, fixed cleanly in production sources, and are now **formally proved absent** across 100% of reachable states:

### Fixed Bug 1 — `system/procmgr/frames.rs`: `Frames::release` Missing Reserved Shared Owner Guard

- **Original bug on `origin/main`:** `Frames::claim` rejected `owner == 0 || owner >= SEALED_ORPHAN` (`frames.rs:104`), but `Frames::release` omitted that guard. Calling `release(SHARED, idx)` or `release(SEALED, idx)` at count `0` underflowed the 12-bit count into the owner bits (`SHARED|0 -> ORPHAN|4095`, `SEALED|0 -> SEALED_ORPHAN|4095`); at count `1` it cleared `held[idx] = 0` without decrementing `shared`/`sealed`, desyncing accounting and allowing a private app to `claim` a live shared/sealed frame.
- **Fix applied (`system/procmgr/frames.rs:124-127`):** Added `if owner == 0 || owner >= SEALED_ORPHAN { return false; }` at entry to `Frames::release`. Verified all callers in `system/procmgr/` (`procmgr.rs:286, 367`) only ever pass real page-directory slots `self.pd < SEALED_ORPHAN`.
- **Formal proof after fix:** `proof_frames_complete_state_space_bfs_ownership_and_accounting` (400 states, 28,400 transitions—now testing all reserved owners on `release` in every state), `proof_frames_release_rejects_reserved_shared_owners`, and `kani_frames_bounded_sequence_accounting_and_uaf` (no `owner < SEALED_ORPHAN` assumption).

### Fixed Bug 2 — `runtime/open/vma.rs`: `vma::refuses` Allowed Non-JIT `mprotect(PROT_EXEC)` to Strip `PROT_JIT`

- **Original bug on `origin/main`:** Calling `mprotect(PROT_READ | PROT_EXEC)` over an existing `PROT_JIT | PROT_EXEC` region when `vma::jit_only(...)` returned `false` (e.g., straddling into an adjacent unmapped window or after partially unmapping the JIT window) caused `Space::protect` to omit `PROT_JIT`, and `vma::refuses` permitted it because its loop only checked `v.prot & PROT_EXEC == 0`. That stripped `PROT_JIT` from the executable half while leaving `PROT_JIT | PROT_WRITE` in the same 64 KiB window, breaking `!vma::mixed(&vmas)` (1,344 transitions and 2,736 reachable mixed states in the 2-window BFS).
- **Fix applied (`runtime/open/vma.rs:267`):** Changed `if v.prot & PROT_EXEC == 0` to `if v.prot & PROT_EXEC == 0 || v.prot & PROT_JIT != 0` in the non-JIT `PROT_EXEC` branch of `vma::refuses`. Legitimate JIT `mprotect` transitions (`jit_only == true`) take the `if prot & PROT_JIT != 0` branch and remain completely unchanged.
- **Formal proof after fix:** `proof_vma_wx_with_jit_complete_state_space_bfs` (**5,913 reachable states, 1,478,250 transitions, `mixed_window_transitions == 0`**), `proof_vma_mprotect_cannot_strip_jit_to_mix_window`, and `kani_vma_mprotect_preserves_wx_and_non_mixed`.

### Documented Boundary Notes (Not Bugs in Production)

- **`vma::page_up` near `u64::MAX`** (`witness_vma_documented_boundaries`): `u64::MAX.saturating_add(0xFFFF) & !0xFFFF` yields `0xFFFF_FFFF_FFFF_0000 < u64::MAX`. Harmless for all VioletOS user addresses (`<= USER_TOP64 = 0x8000_0000_0000`).
- **`vma::refuses(..., PROT_EXEC, false)` on empty/unmapped holes** (`witness_vma_documented_boundaries`): Returns `false` if no VMA overlaps `[start, end)`; safely guarded in `procmgr.rs::Space::protect`, which returns `ENOMEM` when `pieces.is_empty()` and only updates intersecting existing VMA pieces.

---

## How to Run

```bash
# 1. Run all deterministic exhaustive proofs & complete state-space BFS model checks
cargo test --manifest-path tests/formal/Cargo.toml
cargo test --release --manifest-path tests/formal/Cargo.toml -- --nocapture

# 2. Run symbolic Kani proofs (requires cargo-kani installed)
cargo kani --manifest-path tests/formal/Cargo.toml

# 3. Verify existing VioletOS compositor & procmgr/frames/vma host unit tests
rustc --edition=2021 --test -O system/compositor/tests/host.rs -o build/tests/display/host && build/tests/display/host
rustc --edition=2021 --test -O runtime/open/tests/tcb_host.rs -o build/tests/tcbsplit/tcb_host && build/tests/tcbsplit/tcb_host
rustc --edition=2021 --test -O runtime/open/tests/memprot_host.rs -o build/tests/memprot/host && build/tests/memprot/host
rustc --edition=2021 --test -O runtime/open/tests/memres_host.rs -o build/tests/memprot/memres_host && build/tests/memprot/memres_host
rustc --edition=2021 --test -O runtime/open/tests/paging_host.rs -o build/tests/scale/paging4 && build/tests/scale/paging4
rustc --edition=2021 --test -O --cfg page64 runtime/open/tests/paging_host.rs -o build/tests/scale/paging64 && build/tests/scale/paging64
```
