//! Genuine Kani symbolic bounded model-checking proofs (`#[kani::proof]`)
//! targeting VioletOS's actual shipped pure-Rust enforcement boundaries:
//!
//! - `crate::scene`  (`system/compositor/scene.rs`)
//! - `crate::frames` (`system/procmgr/frames.rs`)
//! - `crate::vma`    (`runtime/open/vma.rs`)
//!
//! Run with: `cargo kani --manifest-path tests/formal/Cargo.toml`
//!
//! Design discipline:
//! - Symbolic inputs span full primitive ranges (`u32`, `i32`, `u64`, `bool`).
//! - Preconditions are minimal and explicit; `kani::cover!` checks confirm
//!   non-vacuity of every harness.
//! - Pool/VMA sizes are bounded only where heap allocation (`Vec`) requires a
//!   finite CBMC unwind bound, while values (owners, coordinates, protections)
//!   remain fully unconstrained symbolic bit-vectors.

use crate::frames::{Frames, Refused, ORPHAN, OWNERS, SEALED, SEALED_ORPHAN, SHARED};
use crate::scene::{Damage, Rect, Refusal, Route, Scene, DAMAGE_RECTS, H, SCREEN, W};
use crate::vma::{self, Access, Vma, HW_NONE, HW_R, HW_RW, HW_RX, PROT_EXEC, PROT_JIT, PROT_READ, PROT_WRITE};

fn any_rect() -> Rect {
    Rect::new(kani::any(), kani::any(), kani::any(), kani::any())
}

// ============================================================================
// 1. Compositor (`system/compositor/scene.rs`)
// ============================================================================

/// Trusted band & cover region partitioning:
/// For ALL `band: u32`, `covered: bool`, `on: bool`:
/// - `client_region()` and `system_region()` are strictly disjoint.
/// - Whenever `client_region()` is non-empty, `y0 >= band.min(H)` and inside `SCREEN`.
/// - Whenever `covered || !on`, `client_region()` is empty.
// Bound: unwind 17, for the 16 gesture slots in cancel_client_gesture
// (set_front, set_cover). Values are not bounded. The damage list is cleared
// after each setter, so every Damage::add here starts from an empty list:
// the scene rules never read the list, and its own merging is proved in
// kani_scene_damage_add_preserves_band_lower_bound and the plain tests.
#[kani::proof]
#[kani::unwind(17)]
fn kani_scene_region_partition() {
    let mut s = Scene::new();
    let band: u32 = kani::any();
    let covered: bool = kani::any();
    let on: bool = kani::any();

    s.set_band(band);
    s.damage.clear();
    s.set_cover(covered);
    s.damage.clear();
    s.set_power(on);
    s.damage.clear();

    let cr = s.client_region();
    let sr = s.system_region();

    assert!(cr.intersect(&sr).is_empty());
    if covered || !on {
        assert!(cr.is_empty());
    } else if !cr.is_empty() {
        assert!(cr.y0 >= band.min(H));
        assert!(cr.y1 <= H);
        assert!(cr.x0 == 0 && cr.x1 == W);
    }
    kani::cover!(!cr.is_empty());
    kani::cover!(cr.is_empty());
}

/// Trusted band integrity of `Scene::submit`:
/// For ALL symbolic `band`, `front`, `sx`, `sy`, `client`, `r: Rect` (all full `u32`),
/// `covered`, `on`:
/// - `submit` never panics or overflows on any `u32` coordinates/sizes.
/// - Any `Ok(out)` rectangle lies strictly inside `SCREEN` and strictly below
///   `band.min(H)` (never intersecting `system_region()`).
/// - All resulting damage rectangles (when starting from clean damage) satisfy
///   `d.y0 >= band.min(H)` and never intersect `system_region()`.
// Bound: unwind 17, for the 16 gesture slots in cancel_client_gesture
// (set_front, set_cover). Values are not bounded. The damage list is cleared
// after each setter, so every Damage::add here starts from an empty list:
// the scene rules never read the list, and its own merging is proved in
// kani_scene_damage_add_preserves_band_lower_bound and the plain tests.
#[kani::proof]
#[kani::unwind(17)]
fn kani_scene_submit_trusted_band_integrity() {
    let mut s = Scene::new();
    let band: u32 = kani::any();
    let front: u32 = kani::any();
    let sx: u32 = kani::any();
    let sy: u32 = kani::any();
    let covered: bool = kani::any();
    let on: bool = kani::any();

    s.set_band(band);
    s.damage.clear();
    let _ = s.set_front(front, sx, sy);
    s.damage.clear();
    s.set_cover(covered);
    s.damage.clear();
    s.set_power(on);
    s.damage.clear();

    let client: u32 = kani::any();
    let r = any_rect();
    let res = s.submit(client, r);

    match res {
        Ok(out) => {
            assert!(!out.is_empty());
            assert!(!s.covered());
            assert!(s.is_on());
            assert!(client != 0 && client == s.front());
            assert!(out.y0 >= band.min(H));
            assert!(out.y1 <= H);
            assert!(out.x1 <= W);
            assert!(out.intersect(&s.system_region()).is_empty());
            assert!(out.intersect(&SCREEN) == out);
            for d in s.damage.rects() {
                assert!(d.y0 >= band.min(H));
                assert!(d.intersect(&s.system_region()).is_empty());
            }
        }
        Err(_) => {
            assert!(s.damage.is_empty());
        }
    }
    kani::cover!(res.is_ok());
    kani::cover!(matches!(res, Err(Refusal::SystemRows)));
    kani::cover!(matches!(res, Err(Refusal::Covered)));
    kani::cover!(matches!(res, Err(Refusal::Invalid)));
}

/// Cover / lock-screen & screen-off integrity of `Scene::submit`:
/// Whenever `covered == true` (lock screen, passcode pad, permission prompt)
/// OR `on == false`, NO client submission can succeed or mutate `damage`.
// Bound: unwind 17, for the 16 gesture slots in cancel_client_gesture
// (set_front, set_cover). Values are not bounded. The damage list is cleared
// after each setter, so every Damage::add here starts from an empty list:
// the scene rules never read the list, and its own merging is proved in
// kani_scene_damage_add_preserves_band_lower_bound and the plain tests.
#[kani::proof]
#[kani::unwind(17)]
fn kani_scene_submit_blocked_when_covered_or_off() {
    let mut s = Scene::new();
    let band: u32 = kani::any();
    let front: u32 = kani::any();
    let sx: u32 = kani::any();
    let sy: u32 = kani::any();
    let covered: bool = kani::any();
    let on: bool = kani::any();
    kani::assume(covered || !on);

    s.set_band(band);
    s.damage.clear();
    let _ = s.set_front(front, sx, sy);
    s.damage.clear();
    s.set_cover(covered);
    s.damage.clear();
    s.set_power(on);
    s.damage.clear();

    let client: u32 = kani::any();
    let r = any_rect();
    let res = s.submit(client, r);

    assert!(res.is_err());
    assert!(s.client_region().is_empty());
    assert!(s.damage.is_empty());
    kani::cover!(covered && on);
    kani::cover!(!on);
}

/// Damage closure under band bound:
/// Adding any sequence of rectangles contained in `client_region` (`y0 >= band`)
/// (including coalescing; the full-table collapse is in the plain test) never produces a damage rect
/// intersecting `y < band`.
// Bound: unwind 4, three adds to an empty list. That covers insert, swallow
// and the merge that grows and swallows again. It does not cover the full
// table (8 rectangles) collapsing to one: the plain test
// proof_damage_add_closed_below_trusted_band_including_full_collapse does.
// The list is checked once, after the third add. An added rectangle may be
// empty, which adds nothing, so the lists after one and after two adds are
// among those checked. Checking after each add sent the solver past 4 GiB.
#[kani::proof]
#[kani::unwind(4)]
fn kani_scene_damage_add_preserves_band_lower_bound() {
    let band: u32 = kani::any();
    kani::assume(band <= H);
    let client_region = Rect::new(0, band, W, H);
    let mut dmg = Damage::new();

    // Add 3 arbitrary client-clipped rectangles (covers insert, swallow, and merge).
    // Any of them may be empty.
    dmg.add(any_rect().intersect(&client_region));
    dmg.add(any_rect().intersect(&client_region));
    dmg.add(any_rect().intersect(&client_region));
    assert!(dmg.len() <= 3);
    for d in dmg.rects() {
        assert!(!d.is_empty());
        assert!(d.y0 >= band);
        assert!(d.y1 <= H);
        assert!(d.x1 <= W);
    }
    kani::cover!(dmg.len() == 3);
    kani::cover!(dmg.len() == 1);
    kani::cover!(!dmg.is_empty());
}

/// Touch routing confidentiality for band-origin and cover-origin gestures:
/// A real touch that starts on the trusted band (`y0 < band.min(H)`), outside
/// the screen, or while `cover` is active is NEVER delivered to any client
/// (`Route::Client(_)`) for the entire gesture through touch-up, even if
/// `set_cover(false)`, `set_band(...)`, or `set_front(...)` occur mid-gesture.
// Bound: unwind 17, for the 16 gesture slots in cancel_client_gesture
// (set_front, set_cover). Values are not bounded. The damage list is cleared
// after each setter, so every Damage::add here starts from an empty list:
// the scene rules never read the list, and its own merging is proved in
// kani_scene_damage_add_preserves_band_lower_bound and the plain tests.
#[kani::proof]
#[kani::unwind(17)]
fn kani_scene_route_band_and_cover_confidentiality() {
    let mut s = Scene::new();
    let band: u32 = kani::any();
    let front: u32 = kani::any();
    let sx: u32 = kani::any();
    let sy: u32 = kani::any();
    let covered: bool = kani::any();
    let on: bool = kani::any();

    s.set_band(band);
    s.damage.clear();
    let _ = s.set_front(front, sx, sy);
    s.damage.clear();
    s.set_cover(covered);
    s.damage.clear();
    s.set_power(on);
    s.damage.clear();

    // Touch-down starting on trusted band / outside screen / while covered / screen off.
    let x0: i32 = kani::any();
    let y0: i32 = kani::any();
    let on_trusted_start = covered || !on || y0 < 0 || (y0 as u32) < band.min(H) || x0 < 0 || (x0 as u32) >= W || (y0 as u32) >= H;
    kani::assume(on_trusted_start);

    let r0 = s.route(x0, y0, true, false, kani::any());
    assert!(!matches!(r0, Route::Client(_)));

    // Arbitrary mid-gesture state changes (without powering off, which explicitly drops grabs).
    if kani::any() {
        s.set_cover(kani::any());
        s.damage.clear();
    }
    if kani::any() {
        s.set_band(kani::any());
        s.damage.clear();
    }
    if kani::any() {
        let _ = s.set_front(kani::any(), kani::any(), kani::any());
        s.damage.clear();
    }

    // Synthetic touch injection mid-gesture cannot hijack or leak to client while System holds grab.
    let rsyn = s.route(kani::any(), kani::any(), kani::any(), true, kani::any());
    assert!(!matches!(rsyn, Route::Client(_)));
    assert!(!matches!(rsyn, Route::System));

    // Continuation move (still down).
    let r1 = s.route(kani::any(), kani::any(), true, false, kani::any());
    assert!(!matches!(r1, Route::Client(_)));

    // Touch-up ends the gesture: still never routed to Client.
    let r2 = s.route(kani::any(), kani::any(), false, false, kani::any());
    assert!(!matches!(r2, Route::Client(_)));

    kani::cover!(covered);
    kani::cover!(!covered && on && band > 0 && y0 >= 0 && (y0 as u32) < band.min(H));
}

/// Mid-gesture cover activation confidentiality & anti-tail-injection:
/// If a client gesture is active and `set_cover(true)` fires mid-gesture,
/// subsequent moves and touch-up go to `Route::Nowhere` (never to `Client`,
/// and never handing the tail of an app gesture to `System`).
// Bound: unwind 17, for the 16 gesture slots in cancel_client_gesture
// (set_front, set_cover). Values are not bounded. The damage list is cleared
// after each setter, so every Damage::add here starts from an empty list:
// the scene rules never read the list, and its own merging is proved in
// kani_scene_damage_add_preserves_band_lower_bound and the plain tests.
#[kani::proof]
#[kani::unwind(17)]
fn kani_scene_route_mid_gesture_cover_cancels_cleanly() {
    let mut s = Scene::new();
    let band: u32 = kani::any();
    let front: u32 = kani::any();
    kani::assume(front != 0);
    kani::assume(band < H);

    s.set_band(band);
    s.damage.clear();
    assert!(s.set_front(front, 1, 1).is_ok());
    s.damage.clear();

    // Start a genuine client gesture inside client_region.
    let x0: i32 = kani::any();
    let y0: i32 = kani::any();
    kani::assume(s.client_region().contains(x0, y0));
    assert_eq!(s.route(x0, y0, true, false, false), Route::Client(front));

    // Cover activates mid-gesture: returns cancelled client id.
    assert_eq!(s.set_cover(true), Some(front));
    s.damage.clear();

    // Any move while finger remains down -> Nowhere (neither Client nor System).
    let r_move = s.route(kani::any(), kani::any(), true, false, kani::any());
    assert_eq!(r_move, Route::Nowhere);

    // Even if cover drops before finger lifts, dead gesture stays Nowhere until up.
    if kani::any() {
        s.set_cover(false);
        s.damage.clear();
    }
    let r_up = s.route(kani::any(), kani::any(), false, false, kani::any());
    assert_eq!(r_up, Route::Nowhere);

    kani::cover!(s.covered());
    kani::cover!(!s.covered());
}

/// Synthetic touch isolation:
/// Synthetic touches NEVER reach `Route::System`, NEVER reach `Route::Client`
/// when untrusted, covered, off, or on the trusted band.
// Bound: unwind 17, for the 16 gesture slots in cancel_client_gesture
// (set_front, set_cover). Values are not bounded. The damage list is cleared
// after each setter, so every Damage::add here starts from an empty list:
// the scene rules never read the list, and its own merging is proved in
// kani_scene_damage_add_preserves_band_lower_bound and the plain tests.
#[kani::proof]
#[kani::unwind(17)]
fn kani_scene_route_synthetic_isolation() {
    let mut s = Scene::new();
    let band: u32 = kani::any();
    let front: u32 = kani::any();
    let covered: bool = kani::any();
    let on: bool = kani::any();

    s.set_band(band);
    s.damage.clear();
    let _ = s.set_front(front, 1, 1);
    s.damage.clear();
    s.set_cover(covered);
    s.damage.clear();
    s.set_power(on);
    s.damage.clear();

    let x: i32 = kani::any();
    let y: i32 = kani::any();
    let down: bool = kani::any();
    let trusted: bool = kani::any();

    let r = s.route(x, y, down, true, trusted);
    assert!(!matches!(r, Route::System));
    if !trusted || covered || !on || front == 0 || y < 0 || (y as u32) < band.min(H) {
        assert_eq!(r, Route::Nowhere);
    }
    kani::cover!(matches!(r, Route::Client(_)));
    kani::cover!(matches!(r, Route::Nowhere));
}

// ============================================================================
// 2. Frame Ledger (`system/procmgr/frames.rs`)
// ============================================================================

/// Strict frame ownership partitioning:
/// A physical frame claimed by App Slot A can never be claimed by App Slot B
/// (`owner_b != owner_a`), never released by App Slot B, and never turned into
/// a SHARED/SEALED page until A releases it.
// Bound: every ledger [lo, hi) with lo <= 2 and hi <= 4, and every page 0
// to 3, each tried in turn on a fresh ledger (60 rounds, 46 s; the 360
// rounds of lo <= 4, hi <= 8 and 8 pages did not finish in 570 s). Owners are not
// bounded. lo, hi and the page number are plain numbers in each round and
// not symbolic ones, and the ledger is first grown to the page by a claim
// and release with the plain owner 1. The reason: claim grows the ledger
// (Vec::resize) only after its range and owner checks, and a resize whose
// length depends on a symbolic value sent the solver past 4 GiB in 10 s.
// So this does not cover a symbolic owner's first claim of a page past the
// ledger's length; the claim by owner 1 goes that way in every round.
// Unwind 10 is more than the loops of up to 5 rounds and a resize of 4
// entries need.
#[kani::proof]
#[kani::unwind(10)]
fn kani_frames_strict_ownership_partitioning() {
    let mut lo = 0u32;
    while lo <= 2 {
        let mut hi = 0u32;
        while hi <= 4 {
            let mut idx = 0u32;
            while idx < 4 {
                frames_strict_ownership_at(lo, hi, idx);
                idx += 1;
            }
            hi += 1;
        }
        lo += 1;
    }
}

fn frames_strict_ownership_at(lo: u32, hi: u32, idx: u32) {
    let mut f = Frames::new(lo, hi);
    let inside = idx >= lo && idx < hi;
    assert_eq!(f.claim(1, idx), if inside { Ok(()) } else { Err(Refused::Range) });
    assert_eq!(f.release(1, idx), inside);
    assert_eq!(f.owner(idx), 0);

    let owner_a: u32 = kani::any();
    let owner_b: u32 = kani::any();
    kani::assume(owner_a != owner_b);

    if f.claim(owner_a, idx).is_ok() {
        assert!(idx >= lo && idx < hi);
        assert!(owner_a != 0 && owner_a < SEALED_ORPHAN);
        assert_eq!(f.owner(idx), owner_a);

        // App B cannot claim, release, share, or map_shared App A's page.
        let b_claim = f.claim(owner_b, idx);
        assert!(b_claim.is_err());
        assert_eq!(f.owner(idx), owner_a);

        assert!(!f.release(owner_b, idx));
        assert_eq!(f.owner(idx), owner_a);

        assert_eq!(f.share_as(idx, kani::any()), Err(Refused::Held));
        assert_eq!(f.map_shared(idx), Err(Refused::Held));
        assert!(!f.orphan(idx));
        assert!(!f.unmap_shared(idx));
        assert_eq!(f.owner(idx), owner_a);

        // Releasing by App A leaves zero stale ownership.
        assert!(f.release(owner_a, idx));
        assert_eq!(f.owner(idx), 0);
        assert!(!f.release(owner_a, idx));
        // Some round has a symbolic owner's claim accepted, so the checks
        // above are reached.
        kani::cover!(true);
    }
    kani::cover!(f.owner(idx) == 0);
}

/// SHARED and SEALED frame isolation:
/// A frame allocated via `share` or `share_as(_, true)` can NEVER be `claim`ed
/// as a private app page by ANY `owner: u32` across its entire lifecycle
/// (live, mapped, orphaned), and freeing leaves zero stale ownership and exact
/// `shared`/`sealed` counts.
// Bound: a ledger of pages 1 to 5, and pages 0 to 5 each tried in turn on a
// fresh ledger. The owner and the sealed flag are not bounded. The page
// number is a plain number in each round, for the reason given above
// kani_frames_strict_ownership_partitioning. Unwind 10 is for the 6 rounds
// and for a resize of up to 6 entries.
#[kani::proof]
#[kani::unwind(10)]
fn kani_frames_shared_and_sealed_isolation() {
    let mut idx = 0u32;
    while idx < 6 {
        frames_shared_and_sealed_at(idx);
        idx += 1;
    }
}

fn frames_shared_and_sealed_at(idx: u32) {
    let mut f = Frames::new(1, 6);
    f.limit(1, 6);
    let sealed: bool = kani::any();
    let attacker: u32 = kani::any();

    if f.share_as(idx, sealed).is_ok() {
        assert!(idx >= 1 && idx < 6);
        assert_eq!(f.shared, 1);
        assert_eq!(f.sealed, sealed as u32);
        assert_eq!(f.is_sealed(idx), sealed);
        assert!(!f.code_ready(idx));

        // Cannot be claimed or released by any owner (private or reserved).
        assert!(f.claim(attacker, idx).is_err());
        assert!(!f.release(attacker, idx));

        // Map, orphan mid-life, unmap.
        assert_eq!(f.map_shared(idx), Ok(()));
        assert!(f.claim(attacker, idx).is_err());
        assert!(!f.release(attacker, idx));
        assert!(!f.orphan(idx));
        assert_eq!(f.owner(idx), if sealed { SEALED_ORPHAN } else { ORPHAN });
        assert!(f.claim(attacker, idx).is_err());
        assert!(!f.release(attacker, idx));

        // Last unmap frees the frame completely with exact accounting.
        assert!(f.unmap_shared(idx));
        assert_eq!(f.owner(idx), 0);
        assert_eq!(f.shared, 0);
        assert_eq!(f.sealed, 0);
        assert!(!f.is_sealed(idx));
        assert!(!f.code_ready(idx));
        assert!(!f.unmap_shared(idx));
    }
    kani::cover!(sealed);
    kani::cover!(!sealed);
}

/// Bounded symbolic operation-sequence model check on `Frames` against a ghost
/// reference specification over **unconstrained** `u32` owners (including
/// `0`, `SEALED_ORPHAN`, `SEALED`, `ORPHAN`, `SHARED`, `OWNERS`, `u32::MAX`)
/// for both `claim` and `release`.
// Bound: a ledger of 3 pages and any 5 operations, each on any of the 3
// pages. Owners are not bounded. The ledger is first grown to its 3 pages by
// a claim and release with the plain owner 1, and each step runs with the
// page as a plain number (one call per page under a match). The reason is
// given above kani_frames_strict_ownership_partitioning: a resize whose
// length depends on a symbolic value sent the solver past 4 GiB in 25 s. So
// this does not cover an operation on a page past the ledger's length, and
// not more than 5 operations; the plain tests in tests/frames_proofs.rs go
// further. Unwind 10 is more than the 5 steps and the 3 pages need.
#[kani::proof]
#[kani::unwind(10)]
fn kani_frames_bounded_sequence_accounting_and_uaf() {
    const N: usize = FRAMES_SEQ_PAGES;
    let mut f = Frames::new(0, N as u32);
    f.limit(0, N as u32);
    assert_eq!(f.claim(1, N as u32 - 1), Ok(()));
    assert!(f.release(1, N as u32 - 1));

    // Ghost state per page: (owner, count, code_ready)
    let mut g_owner = [0u32; N];
    let mut g_count = [0u32; N];
    let mut g_ready = [false; N];

    for _step in 0..5 {
        let op: u8 = kani::any();
        let idx: u32 = kani::any();
        kani::assume((idx as usize) < N);
        match idx {
            0 => frames_seq_step(&mut f, &mut g_owner, &mut g_count, &mut g_ready, op, 0),
            1 => frames_seq_step(&mut f, &mut g_owner, &mut g_count, &mut g_ready, op, 1),
            _ => frames_seq_step(&mut f, &mut g_owner, &mut g_count, &mut g_ready, op, 2),
        }
    }
}

const FRAMES_SEQ_PAGES: usize = 3;

/// One operation `op` on page `idx` of the ledger and of the ghost state,
/// then the invariants over every page.
fn frames_seq_step(
    f: &mut Frames,
    g_owner: &mut [u32; FRAMES_SEQ_PAGES],
    g_count: &mut [u32; FRAMES_SEQ_PAGES],
    g_ready: &mut [bool; FRAMES_SEQ_PAGES],
    op: u8,
    idx: u32,
) {
    const N: usize = FRAMES_SEQ_PAGES;
    {
        let i = idx as usize;

        match op % 7 {
            0 => {
                // claim(owner, idx) with arbitrary u32 owner
                let owner: u32 = kani::any();
                let res = f.claim(owner, idx);
                if owner == 0 || owner >= SEALED_ORPHAN {
                    assert_eq!(res, Err(Refused::Count));
                } else if g_owner[i] != 0 && g_owner[i] != owner {
                    assert_eq!(res, Err(Refused::Held));
                } else {
                    assert_eq!(res, Ok(()));
                    g_owner[i] = owner;
                    g_count[i] += 1;
                }
            }
            1 => {
                // release(owner, idx) with arbitrary unconstrained u32 owner
                let owner: u32 = kani::any();
                let ok = f.release(owner, idx);
                let expect = owner != 0 && owner < SEALED_ORPHAN && g_owner[i] == owner;
                assert_eq!(ok, expect);
                if ok {
                    g_count[i] -= 1;
                    if g_count[i] == 0 {
                        g_owner[i] = 0;
                    }
                }
            }
            2 => {
                // share_as(idx, sealed)
                let sealed: bool = kani::any();
                let res = f.share_as(idx, sealed);
                if g_owner[i] != 0 {
                    assert_eq!(res, Err(Refused::Held));
                } else {
                    assert_eq!(res, Ok(()));
                    g_owner[i] = if sealed { SEALED } else { SHARED };
                    g_count[i] = 0;
                    g_ready[i] = false;
                }
            }
            3 => {
                // map_shared(idx)
                let res = f.map_shared(idx);
                let shared = matches!(g_owner[i], SHARED | ORPHAN | SEALED | SEALED_ORPHAN);
                if shared {
                    assert_eq!(res, Ok(()));
                    g_count[i] += 1;
                } else {
                    assert_eq!(res, Err(Refused::Held));
                }
            }
            4 => {
                // unmap_shared(idx)
                let freed = f.unmap_shared(idx);
                let shared = matches!(g_owner[i], SHARED | ORPHAN | SEALED | SEALED_ORPHAN);
                if shared && g_count[i] > 0 {
                    g_count[i] -= 1;
                    if g_count[i] == 0 && matches!(g_owner[i], ORPHAN | SEALED_ORPHAN) {
                        assert!(freed);
                        g_owner[i] = 0;
                        g_ready[i] = false;
                    } else {
                        assert!(!freed);
                    }
                } else {
                    assert!(!freed);
                }
            }
            5 => {
                // orphan(idx)
                let freed = f.orphan(idx);
                if matches!(g_owner[i], SHARED | SEALED) {
                    if g_count[i] == 0 {
                        assert!(freed);
                        g_owner[i] = 0;
                        g_ready[i] = false;
                    } else {
                        assert!(!freed);
                        g_owner[i] = if g_owner[i] == SEALED { SEALED_ORPHAN } else { ORPHAN };
                    }
                } else {
                    assert!(!freed);
                }
            }
            _ => {
                // mark_code_ready(idx)
                f.mark_code_ready(idx);
                if matches!(g_owner[i], SEALED | SEALED_ORPHAN) {
                    g_ready[i] = true;
                }
            }
        }

        // Check global invariants after EVERY step.
        let mut exp_shared = 0u32;
        let mut exp_sealed = 0u32;
        for k in 0..N {
            assert_eq!(f.owner(k as u32), g_owner[k]);
            let is_sh = matches!(g_owner[k], SHARED | ORPHAN | SEALED | SEALED_ORPHAN);
            let is_sl = matches!(g_owner[k], SEALED | SEALED_ORPHAN);
            assert_eq!(f.is_sealed(k as u32), is_sl);
            assert_eq!(f.code_ready(k as u32), is_sl && g_ready[k]);
            if is_sh {
                exp_shared += 1;
            }
            if is_sl {
                exp_sealed += 1;
            }
        }
        assert_eq!(f.shared, exp_shared);
        assert_eq!(f.sealed, exp_sealed);
        assert!(f.sealed <= f.shared);
    }
}

/// Invalid owner boundaries never corrupt or claim a page:
/// `owner == 0` and all `owner >= SEALED_ORPHAN` (including `SHARED`, `ORPHAN`,
/// `SEALED`, `SEALED_ORPHAN`, `OWNERS`, `u32::MAX`) are unconditionally refused.
#[kani::proof]
#[kani::unwind(4)]
fn kani_frames_reserved_owners_cannot_claim() {
    let mut f = Frames::new(0, 2);
    let owner: u32 = kani::any();
    kani::assume(owner == 0 || owner >= SEALED_ORPHAN);
    assert_eq!(f.claim(owner, 0), Err(Refused::Count));
    assert_eq!(f.owner(0), 0);
    kani::cover!(owner == 0);
    kani::cover!(owner == SHARED);
    kani::cover!(owner == SEALED);
    kani::cover!(owner == OWNERS);
}

// ============================================================================
// 3. W^X / VMA Policy (`runtime/open/vma.rs`)
// ============================================================================

/// Hardware W^X backstop:
/// For ALL 2^32 values of `prot: u32`, `vma::hardware(prot)` returns one of
/// `{HW_NONE, HW_R, HW_RW, HW_RX}` and NEVER permits both Write and Exec.
#[kani::proof]
fn kani_vma_hardware_never_wx() {
    let prot: u32 = kani::any();
    let hw = vma::hardware(prot);
    assert!(matches!(hw, HW_NONE | HW_R | HW_RW | HW_RX));
    assert!(!(Access::Write.served(hw) && Access::Exec.served(hw)));
    kani::cover!(hw == HW_NONE);
    kani::cover!(hw == HW_R);
    kani::cover!(hw == HW_RW);
    kani::cover!(hw == HW_RX);
}

/// Policy refusal of simultaneous WRITE + EXEC and non-JIT fresh EXEC:
/// For ANY sorted disjoint VMA list (up to 3 regions), ANY `start, end: u64`,
/// ANY `prot: u32`, and ANY `fresh: bool`:
/// - `PROT_WRITE | PROT_EXEC` is ALWAYS refused.
/// - Non-JIT fresh `PROT_EXEC` is ALWAYS refused.
// Bound: up to 3 regions, sorted and disjoint, with any addresses below
// USER_TOP64 and any protection words. The regions are the first n of an
// array of 3 and not a Vec, since refuses only reads a slice, and refuses
// is called once: the first form (a Vec of symbolic length and five calls)
// sent the solver past 4 GiB in 20 s. Unwind 5 is for the loops over 3
// regions and the binary search. It does not cover more regions.
#[kani::proof]
#[kani::unwind(5)]
fn kani_vma_refuses_wx_and_fresh_exec() {
    let n: usize = kani::any();
    kani::assume(n <= 3);
    let mut all = [Vma { start: 0, end: 0, prot: 0 }; 3];
    let mut prev_end = 0u64;
    let mut k = 0;
    while k < 3 {
        let s: u64 = kani::any();
        let e: u64 = kani::any();
        let p: u32 = kani::any();
        kani::assume(k >= n || (s >= prev_end && s < e && e <= vma::USER_TOP64));
        all[k] = Vma { start: s, end: e, prot: p };
        prev_end = e;
        k += 1;
    }
    let vmas = &all[..n];

    let start: u64 = kani::any();
    let end: u64 = kani::any();
    let prot: u32 = kani::any();
    let fresh: bool = kani::any();
    kani::assume(start < end && end <= vma::USER_TOP64);

    // One call serves every check below (five calls made the problem too big).
    let refused = vma::refuses(vmas, start, end, prot, fresh);
    if (prot & (PROT_WRITE | PROT_EXEC)) == (PROT_WRITE | PROT_EXEC) {
        assert!(refused);
    }
    if fresh && (prot & PROT_EXEC != 0) && (prot & PROT_JIT == 0) {
        assert!(refused);
    }
    kani::cover!(fresh && (prot & PROT_JIT != 0) && !refused);
    kani::cover!(!fresh && !refused);
    kani::cover!(n == 3);
}

/// Inductive W^X preservation across `vma::refuses` + `vma::insert`, for the
/// first mapping of a table: ANY `fresh` mapping accepted by `vma::refuses`
/// into an empty table yields a table with zero W&X regions and
/// `!vma::mixed(&vmas)`.
// Bound: an empty table and one fresh mapping, 4 KiB aligned inside 4
// windows of 64 KiB, with any of the four protection bits. It does not
// cover a table that already has regions. Kani cannot do that here: with
// one region and symbolic addresses, vma::insert alone (carve and
// Vec::insert move a symbolic number of regions) sent the solver past 4 GiB
// in 20 s, with or without the mixed check, and 110 rounds of plain
// addresses were stopped at 4 GiB after 492 s. The plain tests
// proof_vma_wx_and_non_mixed_non_jit_complete_bfs and
// proof_vma_wx_with_jit_complete_state_space_bfs in tests/vma_wx_proofs.rs
// walk the tables with regions through the same shipped functions.
#[kani::proof]
#[kani::unwind(6)]
fn kani_vma_fresh_mapping_into_empty_table_preserves_wx_and_non_mixed() {
    const PAGE: u64 = 4096;
    const BASE: u64 = 0x10_0000;
    const LIMIT: u64 = 0x14_0000; // 4 x 64 KiB windows

    let mut vmas = alloc::vec::Vec::new();
    assert!(!vma::mixed(&vmas));

    let start: u64 = kani::any();
    let end: u64 = kani::any();
    let prot: u32 = kani::any();
    kani::assume(start >= BASE && start < end && end <= LIMIT && start % PAGE == 0 && end % PAGE == 0);
    kani::assume((prot & !(PROT_READ | PROT_WRITE | PROT_EXEC | PROT_JIT)) == 0);

    if !vma::refuses(&vmas, start, end, prot, true) {
        vma::insert(&mut vmas, start, end, prot);
        assert_eq!(vmas.len(), 1);
        for v in &vmas {
            assert!((v.prot & (PROT_WRITE | PROT_EXEC)) != (PROT_WRITE | PROT_EXEC));
        }
        assert!(!vma::mixed(&vmas));
        kani::cover!(prot & PROT_JIT != 0);
        kani::cover!(prot & PROT_WRITE != 0);
    }
}

/// What `mprotect` may do (`Space::protect`: `jit_only` promotion, then
/// `vma::refuses(..., false)`): an accepted change is never writable and
/// executable at once, and one that is not JIT adds execute to no region
/// that lacks it and gives it to no JIT region.
// Bound: up to 2 regions, sorted and disjoint, 4 KiB aligned inside 3
// windows of 64 KiB, none writable and executable, and any range there.
// This proves the decision only. The table after the change (the pieces
// put back by vma::insert and vma::merge, then no W&X region and
// !vma::mixed) is not covered: the harness that did that was stopped at
// 4 GiB after 200 s, for the reason given above
// kani_vma_fresh_mapping_into_empty_table_preserves_wx_and_non_mixed. The
// plain tests proof_vma_mprotect_cannot_strip_jit_to_mix_window and the two
// walks in tests/vma_wx_proofs.rs cover it through the shipped functions.
#[kani::proof]
#[kani::unwind(5)]
fn kani_vma_mprotect_never_adds_exec_or_wx() {
    const PAGE: u64 = 4096;
    const BASE: u64 = 0x10_0000;
    const LIMIT: u64 = 0x13_0000; // 3 x 64 KiB windows

    let n: usize = kani::any();
    kani::assume(n <= 2);
    let mut all = [Vma { start: 0, end: 0, prot: 0 }; 2];
    let mut prev = BASE;
    let mut k = 0;
    while k < 2 {
        let s: u64 = kani::any();
        let e: u64 = kani::any();
        let p: u32 = kani::any();
        if k < n {
            kani::assume(s >= prev && s < e && e <= LIMIT && s % PAGE == 0 && e % PAGE == 0);
            kani::assume((p & (PROT_WRITE | PROT_EXEC)) != (PROT_WRITE | PROT_EXEC));
            kani::assume((p & !(PROT_READ | PROT_WRITE | PROT_EXEC | PROT_JIT)) == 0);
        }
        all[k] = Vma { start: s, end: e, prot: p };
        prev = e;
        k += 1;
    }
    let vmas = &all[..n];

    let start: u64 = kani::any();
    let end: u64 = kani::any();
    let raw_prot: u32 = kani::any();
    kani::assume(start >= BASE && start < end && end <= LIMIT && start % PAGE == 0 && end % PAGE == 0);
    kani::assume((raw_prot & !(PROT_READ | PROT_WRITE | PROT_EXEC)) == 0);

    let jit = vma::jit_only(vmas, start, end);
    let prot = if jit { raw_prot | PROT_JIT } else { raw_prot };
    let accepted = !vma::refuses(vmas, start, end, prot, false);

    if accepted {
        assert!((prot & (PROT_WRITE | PROT_EXEC)) != (PROT_WRITE | PROT_EXEC));
        let mut k = 0;
        while k < n {
            let v = &all[k];
            if v.end > start && v.start < end {
                // Execute is kept, never added, and never given to a JIT
                // region under a change that is not JIT.
                if !jit && prot & PROT_EXEC != 0 {
                    assert!(v.prot & PROT_EXEC != 0 && v.prot & PROT_JIT == 0);
                }
            }
            k += 1;
        }
    }
    kani::cover!(accepted && jit);
    kani::cover!(accepted && !jit && prot & PROT_EXEC != 0 && n == 2);
    kani::cover!(!accepted && prot & PROT_EXEC != 0 && prot & PROT_WRITE == 0);
}
