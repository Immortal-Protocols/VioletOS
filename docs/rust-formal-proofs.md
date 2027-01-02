# Formal Verification of VioletOS Pure-Rust Enforcement Boundaries

`tests/formal/` is a Cargo crate of proofs over shipped Rust. Every proof names the shipped file by `#[path = "..."]`. Nothing is copied, except where a file says so and says why.

It began with three modules: `system/compositor/scene.rs`, `system/procmgr/frames.rs` and `runtime/open/vma.rs`. Their theorems are [further down](#summary-of-proved-properties). On December 31, 2026 it grew to cover the Open Runtime's parsers and rule modules, for the nine guarantees of [open-runtime-provable.md](open-runtime-provable.md). What those proofs found is in [tests/formal/KNOWN-FAILURES.md](../tests/formal/KNOWN-FAILURES.md).

## What the crate holds

There are two kinds of proof, over the same shipped files.

- **Kani harnesses** (`#[kani::proof]`, in `tests/formal/src/`). Kani checks a harness for every value of its inputs, up to the bound the harness states.
- **Plain tests** (`#[test]`, in `tests/formal/tests/`). These walk every state of a small machine, or every input of a small domain, or compare the shipped function with a second one written from the specification. They need only Cargo.

The counts are taken from the files as they stand. A number in brackets is how many of them are marked as known failures.

| Proof file (`src/`) | Shipped code | Kani harnesses | Plain test file (`tests/`) | Plain tests |
| --- | --- | ---: | --- | ---: |
| `kani_proofs.rs` | `scene.rs`, `frames.rs`, `vma.rs` | 15 | `scene_proofs.rs`, `frames_proofs.rs`, `vma_wx_proofs.rs` | 6, 3, 5 |
| `kani_sockaddr.rs` | `runtime/open/sockaddr.rs` | 7 | none: Kani covers the whole input | |
| `kani_cmsg.rs` | `runtime/open/cmsg.rs` | 15 | `open_cmsg.rs` | 6 |
| `kani_shm_ring.rs` | `runtime/open/shm_ring.rs` | 10 | `open_shm_ring.rs` | 6 |
| `kani_decode.rs` | `runtime/open/decode.rs` | 30 (2) | `open_decode.rs` | 15 (2) |
| `kani_elf.rs` | `runtime/open/elf.rs` | 16 | `open_elf.rs` | 15 |
| `kani_inflate.rs` | `runtime/open/inflate.rs` | 12 | `open_inflate.rs` | 16 |
| `kani_bundle.rs` | `runtime/open/bundle.rs`, and `bundle_sealed.rs` in the plain tests only | 5 | `open_bundle.rs` | 19 |
| `rules_commands.rs` | `runtime/open/sysui.rs` (`Command::parse`, `may`), `policy.rs` `sys_cap_of` | 5 | `open_commands.rs` | 17 |
| `rules_services.rs` | `runtime/open/services.rs` | 8 | `open_services.rs` | 12 |
| `rules_paths.rs` | `runtime/open/manifest.rs`, `paths.rs`, `policy.rs`, `fs.rs` `normalize`, the Sentinel's `decide.rs` | 2 | `open_paths.rs` | 18 (1) |
| `rules_channels.rs` | `runtime/open/channels.rs`, `loopback.rs`, `signal.rs` | 9 (1) | `open_channels.rs` | 9 |
| `rules_states.rs` | `runtime/open/mic_policy.rs`, `sysui.rs` (`Consent`, `SystemAsk`), `lock.rs`, and `Pass`, `Ui` and `Taps` of `system/compositor/trusted.rs` | 6 | `open_states.rs` | 16 |
| `rules_limits.rs` | `runtime/open/limits.rs`, `tmpquota.rs`, `signal.rs`, with `fs.rs` and `fileops.rs` under the quota walk | 7 | `open_limits.rs` | 22 (2) |
| **Total** | | **147 (3)** | | **185 (5)** |

Cargo reports 205 plain tests, not 185: `open_decode.rs` and `open_bundle.rs` include `decode.rs` and `bundle.rs` by `#[path]`, so the 16 and 4 unit tests of those two shipped files run too.

What each area covers, and for which guarantee:

- **Parsers and decoders (G4, and the bundle half of G8).** No panic, overflow or read out of bounds for bytes an app supplies, and for most of them that the answer equals a specification written apart from the code.
  - `sockaddr`: every input of 0 to 32 bytes, both socket families.
  - `cmsg`: every control buffer of 0 to 24 bytes, and the descriptor values for fixed sizes.
  - `shm_ring`: every cursor value. Ring contents are free on rings up to 16 bytes and zero at the real sizes.
  - `decode`: every decoder is total on slices up to 32 bytes (12 and 8 for two small records), and the layouts it writes.
  - `elf`: the plans for images of 64, 84, 116, 120, 140, 176 and 202 bytes and every length below the header. `check` is in the plain tests only.
  - `inflate`: gzip files of up to 24 bytes with stored blocks, and that a file of stored blocks is accepted by `gunzip` exactly when its trailer records the length of its bytes, and by `gunzip_checked` exactly when it records the length and the CRC-32. (`gunzip_checked` is called for a package handed to an install with no verified hash. A stored package at boot and the boot image go through `gunzip`.) Huffman blocks are in the plain tests only: every body of 0 to 3 bytes (50.6 million runs) against a second decoder written from RFC 1951, which also says where a table is over-subscribed and must be refused.
  - `bundle`: the header, `chunk_of` and the guard of `check_chunk`. The index walk and all of `bundle_sealed.rs` are in the plain tests only.
- **Commands (G2).** `may` for every listed verb against every installed caller and the plain image app, and that an unlisted verb is refused. Kani takes fixed command words with a free caller.
- **Service calls (G2).** The table of `services.rs` against a plain scan of it, for every tier; that a named request sends its own row whatever payload it is given; and the slot numbers against `supervisor.c`. That only a named request can be sent is the compiler's: the type has private fields and only `services.rs` makes one.
- **Paths (G1, G8).** No app but the image's Home, Settings and Agent gets a token to read another app's program files. No owner gets a token over another owner's `/data` name, no path leaves its root by `..`, a repeated slash or a trailing dot, and no app changes a program file. `Runtime`, `App` and `Store` are stand-ins written in `rules_paths.rs`: the rule files are shipped, the values handed to them are the test's.
- **Channels (G1).** What each gate of `channels.rs` asks. The two loopback gates allow a crossing only with the receiver's manifest entry. `kill` and `wait4` are judged on a model of four processes written in the proof file.
- **State machines (G5, G6, G7).** Every state and event of `Consent` and `SystemAsk`, the lock and passcode machine `Pass` against a model of Storage's key block, every sequence of `Ui` events up to a depth, and the single-step rules of the microphone, the power key and the tap timer.
- **Limits and cleanup (G3, G9).** `limits::take` against the table, the order of the steps that end an app, and the `/tmp` quota walked over the shipped `Quota` and `Fs`. Some of the tests are scans of `syscall.rs` and `sockets.rs` as text, because those files do not build here.

What could not be proved, by shipped file, is the last section of [KNOWN-FAILURES.md](../tests/formal/KNOWN-FAILURES.md).

## How to run

```bash
# Plain tests. Cargo alone.
cargo test --manifest-path tests/formal/Cargo.toml
cargo test --manifest-path tests/formal/Cargo.toml --test open_limits   # one file

# Kani proofs, checked against the marks in the sources. Needs cargo-kani.
tests/formal/run.sh            # all
tests/formal/run.sh parsers    # src/kani_*.rs
tests/formal/run.sh parsers-a  # a third of them, as CI runs them (also -b and -c)
tests/formal/run.sh rules      # src/rules_*.rs
KANI_JOBS=3 tests/formal/run.sh rules   # three proofs at a time (default 1)
```

`run.sh` takes the harness names from the sources, runs them, and compares. A harness passes, unless the line above its `#[kani::proof]` says `// KNOWN FAILURE`, and then it must fail. It exits with an error for a failure that is not marked, for a marked harness that passes, and when Kani ran a different number of proofs than the sources hold. `KANI_TARGET_DIR` sets the build folder.

`make test-unit` runs the plain tests too, with `cargo test --release --tests` (`tools/run_unit_tests.py`). CI runs `make test-unit`. The Kani proofs are not in any workflow yet.

What was run, on a Mac with Kani 0.68.0 and Rust 1.91.1 on December 31, 2026:

- Each Kani harness was run on its own by the session that wrote its file, through a wrapper that stops the solver at 4 GiB, and gave the outcome its mark states. The files were tidied after those runs: class words were added to the marks, and a few harnesses were removed or merged. The one harness written in that tidy, `kani_channels_exec_inherit_refuses_another_owner`, was run and fails as marked. Then `run.sh all` was run over the whole crate, three proofs at a time with the same 4 GiB stop: 144 harnesses, 128 pass and 16 fail as marked. Two harnesses that had passed only before the stop existed (`kani_limits_pending_queue_never_passes_max`, `kani_shm_ring_write_wide_ring_is_memory_safe`) were made smaller first; each states its new bound.
- Every plain test file passes in a debug build as the files stand: 204 tests, about 3 minutes, of which `open_inflate` takes 78 s, `open_bundle` 37 s and `open_states` 22 s.
- In a release build, which is what `make test-unit` uses, the twelve new files take about 25 s and all pass but one test. `sealed_widen_does_not_overflow` in `open_bundle.rs` expected the overflow panic of a debug build, and a release build wraps, so the test did not panic and failed. The third pull request settled it: `widen` no longer overflows, and the test states that in both builds.

## Known failures

A proof that fails on shipped code is kept. It states what the guarantee needs, so it passes on the day the code is fixed.

- A Kani harness expected to fail has the line `// KNOWN FAILURE: CLASS: text` between the harness before it and its `#[kani::proof]`.
- A plain test expected to fail has the same line and `#[should_panic(expected = "...")]`. The two in `open_decode.rs` have no `expected` text: each is a single assert, and `itimerval_is_the_aarch32_record_only` pins the values.
- CLASS is FAULT, GAP, GLUE or LATENT, defined in `tests/formal/src/lib.rs`. Only FAULT is a bug an app can reach. A place where shipped code differs from Linux on purpose has no mark: its proof states what the code does and passes (`KNOWN-FAILURES.md`, "Differences from Linux kept on purpose").
- Where a failure would hide a later change, a second test that passes pins today's answer exactly (for example `itimerval_is_the_aarch32_record_only`). The ones that pinned what `may` alone permitted are gone with their rows: `moved_conditions_answer_as_the_arms_did` now holds `may` to the answers the Sentinel's check and the arms gave.
- When a fix lands, remove the mark and the `should_panic`. `run.sh` reports a marked harness that passes.

The list, with a counterexample and a line of shipped code for each, is [tests/formal/KNOWN-FAILURES.md](../tests/formal/KNOWN-FAILURES.md).

## Bounds

Kani is bounded. Each harness states its own bound in a comment above it, and says what the bound leaves out. There is no bound for the crate as a whole. The ones that matter most:

- **Memory.** Every run had 4 GiB for the solver. A harness that passed it was made smaller, not given more. Vectors whose length depends on a free value, and the string searchers of `core::str`, are what passed it.
- **Input sizes.** 32 bytes for `sockaddr` and the decoders, 24 for `cmsg` and gzip, 16 for ring contents, the listed lengths for ELF images. That longer inputs behave the same is an argument from the code, not a proof.
- **Time values.** The two `put_timespec` round trips are proved for times below 2^40 ns, about 18 minutes. Larger times are enumerated in `open_decode.rs`.
- **Names and processes.** Owner names are up to 4 ASCII bytes in the channel harnesses, and the process table has 4 entries.
- **Word size.** Kani and the plain tests ran with a 64-bit `usize`. The 32-bit runtime is not modelled.
- **Walks.** The `Ui` walk stops at a depth. The `Pass` walk tells states apart by their public fields and a shadow of the last two codes typed. The `/tmp` walks are a few steps deep with small rooms.
- **Models.** Three things are written in a proof file and are not shipped code, each stated there: the stand-in `Runtime`, `App` and `Store` of `rules_paths.rs`, the exec rule of `rules_channels.rs`, and the order of calls of `rename` in `open_limits.rs`.

## The first run of the 15 earlier harnesses

The 15 harnesses of `kani_proofs.rs` had only been type-checked before. They ran for the first time on December 31, 2026. None failed on shipped code. 8 passed as written, in 2 to 8 s each. The other 7 sent the solver past 4 GiB, all for one cause: a `Vec` whose length or position depends on a free value (`Vec::resize` in `frames.rs` `claim` and `share_as`, `carve` and `Vec::insert` in `vma.rs`). Those 7 were made smaller until they passed, each in under 50 s. This is what was given up:

| Harness | As it was | As it is | Given up |
| --- | --- | --- | --- |
| `kani_scene_damage_add_preserves_band_lower_bound` | Checked after each of three adds | Checked once, after the third | Nothing: an add may be empty, so the lists after one and two adds are among those checked. The collapse of a full list of 8 was never in it and is in the plain test |
| `kani_frames_strict_ownership_partitioning` | Free `lo` up to 4, `hi` up to 8, 8 pages | 60 rounds of plain `lo` up to 2, `hi` up to 4, 4 pages, with free owners. The ledger is grown first by owner 1 | The larger grid, and a free owner's first claim past the ledger's length |
| `kani_frames_shared_and_sealed_isolation` | A free page number | Pages 0 to 5, each as a plain number on a fresh ledger. Owner and sealed stay free | Only that the page is no longer one free value |
| `kani_frames_bounded_sequence_accounting_and_uaf` | 5 free operations on 3 pages | The same, with the ledger grown to 3 entries first and the page chosen as a plain number at each step | An operation on a page past the ledger's length |
| `kani_vma_refuses_wx_and_fresh_exec` | A `Vec` of free length, five calls to `refuses` | Up to 3 sorted regions in an array, one call | The other four calls |
| `kani_vma_fresh_mapping_into_empty_table_preserves_wx_and_non_mixed` | Named `kani_vma_fresh_mapping_preserves_wx_and_non_mixed`: a mapping into a table with a region | An empty table only | Every table that holds a region |
| `kani_vma_mprotect_never_adds_exec_or_wx` | Named `kani_vma_mprotect_preserves_wx_and_non_mixed`: the table after `insert` and `merge` has no W^X page and no mixed window | The decision only: an accepted `mprotect` is never W^X, and one that is not JIT touches only regions that already had `PROT_EXEC` | The table after the change |

So for `vma.rs`, the step "a change to a table that holds regions keeps W^X and keeps windows unmixed" no longer rests on Kani. It rests on the two complete state walks in `tests/vma_wx_proofs.rs` (Theorems 3.2 and 3.3), which pass. The review added a cover statement to `kani_frames_strict_ownership_partitioning` to show that a free owner's claim is sometimes accepted.

---

## Summary of Proved Properties

These are the theorems of the three first modules. Each names its plain test and, after the slash, its Kani harness. The plain tests are the stronger half: they are complete over their domains, and the Kani harnesses are bounded as the table above says.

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
- **Theorem 3.3 — JIT-Capable W^X and Unconditional 64 KiB Non-Mixing (`proof_vma_wx_with_jit_complete_state_space_bfs`, `proof_vma_mprotect_cannot_strip_jit_to_mix_window`; by Kani the decision only, `kani_vma_mprotect_never_adds_exec_or_wx`):**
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
- **Formal proof after fix:** `proof_vma_wx_with_jit_complete_state_space_bfs` (**5,913 reachable states, 1,478,250 transitions, `mixed_window_transitions == 0`**), and `proof_vma_mprotect_cannot_strip_jit_to_mix_window`. (The Kani harness that checked the table after the change, `kani_vma_mprotect_preserves_wx_and_non_mixed`, was too large to run and is now `kani_vma_mprotect_never_adds_exec_or_wx`, which checks the decision only.)

### Documented Boundary Notes (Not Bugs in Production)

- **`vma::page_up` near `u64::MAX`** (`witness_vma_documented_boundaries`): `u64::MAX.saturating_add(0xFFFF) & !0xFFFF` yields `0xFFFF_FFFF_FFFF_0000 < u64::MAX`. Harmless for all VioletOS user addresses (`<= USER_TOP64 = 0x8000_0000_0000`).
- **`vma::refuses(..., PROT_EXEC, false)` on empty/unmapped holes** (`witness_vma_documented_boundaries`): Returns `false` if no VMA overlaps `[start, end)`; safely guarded in `procmgr.rs::Space::protect`, which returns `ENOMEM` when `pieces.is_empty()` and only updates intersecting existing VMA pieces.

---

## Other host tests of the same modules

The commands for this crate are under [How to run](#how-to-run). The compositor, the frame ledger and `vma.rs` also have host unit tests of their own:

```bash
rustc --edition=2021 --test -O system/compositor/tests/host.rs -o build/tests/display/host && build/tests/display/host
rustc --edition=2021 --test -O runtime/open/tests/tcb_host.rs -o build/tests/tcbsplit/tcb_host && build/tests/tcbsplit/tcb_host
rustc --edition=2021 --test -O runtime/open/tests/memprot_host.rs -o build/tests/memprot/host && build/tests/memprot/host
rustc --edition=2021 --test -O runtime/open/tests/memres_host.rs -o build/tests/memprot/memres_host && build/tests/memprot/memres_host
rustc --edition=2021 --test -O runtime/open/tests/paging_host.rs -o build/tests/scale/paging4 && build/tests/scale/paging4
rustc --edition=2021 --test -O --cfg page64 runtime/open/tests/paging_host.rs -o build/tests/scale/paging64 && build/tests/scale/paging64
```
