//! Kani harnesses for runtime/open/shm_ring.rs.
//!
//! The shipped file is `crate::shm_ring`, included by `#[path]` in lib.rs.
//! Nothing here copies it.
//!
//! What the other side controls. The ring cursors (`head`, `tail`), the
//! offset and length of a bulk read, and every payload byte come from memory
//! the other side of the ring can write at any time. The harnesses therefore
//! leave every such value unconstrained: all 2^64 heads, tails and offsets,
//! every `usize` length, every byte.
//!
//! What is bounded. Only the sizes of the buffers handed to the functions.
//! The small harnesses use rings of 0 to 16 bytes, so every power of two up
//! to 16 and every size that is not a power of two up to 16 is covered, with
//! the full property (which bytes are copied where). The `wide_ring`
//! harnesses go to 256 bytes, and the `bulk_ring` and `log_ring` harnesses
//! use the shipped sizes (256 KiB, 32 KiB); those prove memory safety and
//! the accept rule with zero contents. The plain tests in
//! tests/formal/tests/open_shm_ring.rs check the copied bytes at the shipped
//! sizes on every edge value of the cursors.
//!
//! Not covered. A 32-bit `usize` (Kani runs with a 64-bit one; shm.rs, the
//! only caller, is built for AArch64 only). The code in shm.rs that turns a
//! cursor into a slot address (`read_cmd_slot`, `write_event_slot`) is not a
//! function this crate can include. `json_escape_into` is string code and is
//! tested by enumeration in tests/formal/tests/open_shm_ring.rs.
//!
//! Run one harness:
//! `cargo kani --harness kani_shm_ring_read_never_leaves_the_ring`

use crate::shm_ring::{
    install_in_progress, ring_read_wrapped, ring_write_wrapped, split_nul_pair, LargeResponse,
};

/// Largest ring of the small harnesses.
const SMALL: usize = 16;
/// Largest ring of the wide harnesses.
const WIDE: usize = 256;

/// A length from 0 to `max`, both included. This is the buffer size bound of
/// a harness and nothing else.
fn any_len(max: usize) -> usize {
    let n: usize = kani::any();
    kani::assume(n <= max);
    n
}

/// The rule `ring_read_wrapped` documents, written out once.
fn read_should_pass(cap: usize, head: u64, tail: u64, offset: u64, len: usize, out_len: usize) -> bool {
    cap.is_power_of_two()
        && len <= cap
        && out_len >= len
        && head >= tail
        && head - tail <= cap as u64
        && offset >= tail
        && match offset.checked_add(len as u64) {
            Some(end) => end <= head,
            None => false,
        }
}

// ============================================================================
// ring_read_wrapped
// ============================================================================

/// For ANY head, tail, offset (u64) and ANY len (usize), over a ring of 0 to
/// 16 bytes and an output buffer of 0 to 16 bytes, with any contents:
/// - no panic, no overflow, no read or write outside either slice;
/// - the answer is Ok exactly when the documented rule holds, and the only
///   errors are -22 and -5;
/// - on Ok, the span lies inside what the writer published (tail..head) and
///   that window is no wider than the ring;
/// - on Ok, out[i] is the ring byte at (offset + i) mod cap for every i < len,
///   and bytes of out past len are untouched;
/// - on Err, out is untouched (no partial copy).
/// Bound: ring and out sizes up to 16. Cursor and length values are unbounded.
#[kani::proof]
fn kani_shm_ring_read_never_leaves_the_ring() {
    let ring_buf: [u8; SMALL] = kani::any();
    let cap = any_len(SMALL);
    let ring = &ring_buf[..cap];

    let before: [u8; SMALL] = kani::any();
    let mut out_buf = before;
    let out_len = any_len(SMALL);

    let head: u64 = kani::any();
    let tail: u64 = kani::any();
    let offset: u64 = kani::any();
    let len: usize = kani::any();

    let r = ring_read_wrapped(ring, head, tail, offset, len, &mut out_buf[..out_len]);

    let want = read_should_pass(cap, head, tail, offset, len, out_len);
    assert_eq!(r.is_ok(), want);
    assert!(matches!(r, Ok(()) | Err(-22) | Err(-5)));

    let i = any_len(SMALL - 1);
    if r.is_ok() {
        // The span the caller asked for was published and fits the ring.
        assert!(tail <= offset && offset + len as u64 <= head && head - tail <= cap as u64);
        if i < len {
            let at = (offset.wrapping_add(i as u64) as usize) & (cap - 1);
            assert_eq!(out_buf[i], ring_buf[at]);
        } else {
            assert_eq!(out_buf[i], before[i]);
        }
    } else {
        assert_eq!(out_buf[i], before[i]);
    }

    // The harness reaches the interesting cases.
    kani::cover!(r.is_ok() && len == cap && cap == SMALL);
    kani::cover!(r.is_ok() && len > 1 && (offset as usize & (cap - 1)) + len > cap); // wrapped copy
    kani::cover!(r == Err(-5));
    kani::cover!(r == Err(-22) && cap.is_power_of_two());
    kani::cover!(r.is_ok() && head == u64::MAX);
}

/// A wider ring, for ANY head, tail, offset and len: no panic, no overflow,
/// no access outside the ring or the output buffer, and Ok exactly when the
/// documented rule holds.
/// Bound: ring sizes 0 to 256 bytes (so the powers of two 32, 64, 128 and
/// 256 that the small harness lacks), output 0 to 256 bytes. Ring contents
/// are zero, so this harness says nothing about which bytes are copied; the
/// small harness does.
#[kani::proof]
fn kani_shm_ring_read_wide_ring_is_memory_safe() {
    let ring_buf = [0u8; WIDE];
    let cap = any_len(WIDE);
    let mut out_buf = [0u8; WIDE];
    let out_len = any_len(WIDE);

    let head: u64 = kani::any();
    let tail: u64 = kani::any();
    let offset: u64 = kani::any();
    let len: usize = kani::any();

    let r = ring_read_wrapped(&ring_buf[..cap], head, tail, offset, len, &mut out_buf[..out_len]);
    assert_eq!(r.is_ok(), read_should_pass(cap, head, tail, offset, len, out_len));
    kani::cover!(r.is_ok() && len == WIDE);
    kani::cover!(r.is_ok() && cap == 64 && (offset as usize & 63) + len > 64);
}

/// The shipped bulk ring (256 KiB), for ANY head, tail, offset and len:
/// no panic, no overflow, no access outside the ring or the scratch buffer,
/// and Ok exactly when the documented rule holds.
/// Bound: none on the values. The ring is the real size and the scratch
/// buffer is any length up to it (shm.rs sizes it to `len`). Contents are
/// zero, so this says nothing about which bytes are copied.
#[kani::proof]
fn kani_shm_ring_read_bulk_ring_is_memory_safe() {
    use crate::shm_ring::BULK_RING_BYTES;
    let ring = [0u8; BULK_RING_BYTES];
    let mut scratch = [0u8; BULK_RING_BYTES];
    let out_len = any_len(BULK_RING_BYTES);

    let head: u64 = kani::any();
    let tail: u64 = kani::any();
    let offset: u64 = kani::any();
    let len: usize = kani::any();

    let r = ring_read_wrapped(&ring, head, tail, offset, len, &mut scratch[..out_len]);
    assert_eq!(r.is_ok(), read_should_pass(BULK_RING_BYTES, head, tail, offset, len, out_len));
    kani::cover!(r.is_ok() && len == BULK_RING_BYTES);
    kani::cover!(r.is_ok() && len > 0 && (offset as usize & (BULK_RING_BYTES - 1)) + len > BULK_RING_BYTES);
}

// ============================================================================
// ring_write_wrapped
// ============================================================================

/// For ANY head (u64), a ring of 0 to 16 bytes and data of 0 to 40 bytes
/// (so data longer than the ring, and longer than twice the ring, is in):
/// - no panic, no overflow, no write outside the ring;
/// - a ring that is empty or not a power of two, or empty data, changes
///   nothing and returns head;
/// - otherwise the new head is head + data.len() (wrapping), the newest
///   min(len, cap) bytes of data sit at their positions mod cap, and every
///   other ring byte is untouched.
/// Bound: ring up to 16 bytes, data up to 40 bytes. Head is unbounded.
#[kani::proof]
fn kani_shm_ring_write_never_leaves_the_ring() {
    const DATA: usize = 40;
    let before: [u8; SMALL] = kani::any();
    let mut ring_buf = before;
    let cap = any_len(SMALL);

    let data_buf: [u8; DATA] = kani::any();
    let n = any_len(DATA);
    let data = &data_buf[..n];
    let head: u64 = kani::any();

    let new_head = ring_write_wrapped(&mut ring_buf[..cap], head, data);

    let p = any_len(SMALL - 1);
    if cap == 0 || !cap.is_power_of_two() || n == 0 {
        assert_eq!(new_head, head);
        assert_eq!(ring_buf[p], before[p]);
    } else {
        assert_eq!(new_head, head.wrapping_add(n as u64));
        let mask = cap as u64 - 1;
        if p >= cap {
            // Past the slice handed in.
            assert_eq!(ring_buf[p], before[p]);
        } else {
            // How far position p is behind the new head, 1 to cap.
            let back = (new_head.wrapping_sub(1).wrapping_sub(p as u64) & mask) + 1;
            if back as usize <= n {
                assert_eq!(ring_buf[p], data_buf[n - back as usize]);
            } else {
                assert_eq!(ring_buf[p], before[p]);
            }
        }
    }

    kani::cover!(n > 2 * cap && cap == 8);
    kani::cover!(n > 1 && n < cap && (head as usize & (cap - 1)) + n > cap); // wrapped copy
    kani::cover!(cap == SMALL && n == SMALL);
    kani::cover!(cap == 12 && n > 0); // refused size
    kani::cover!(n > 0 && cap > 0 && cap.is_power_of_two() && new_head < head); // head wraps u64
}

/// A wider ring with ANY head: no panic, no overflow, no write outside the
/// ring, the new head is head + len, and the last byte written is where a
/// reader will look for it. shm.rs reads the log head back from a header
/// page the host can write, so head is unconstrained.
/// Bound: ring sizes 0 to 64 bytes, data 0 to 24 bytes of any value. With
/// 256 and 32 the solver passed 4 GiB.
#[kani::proof]
fn kani_shm_ring_write_wide_ring_is_memory_safe() {
    const RING: usize = 64;
    const DATA: usize = 24;
    let mut ring_buf = [0u8; RING];
    let cap = any_len(RING);
    let data_buf: [u8; DATA] = kani::any();
    let n = any_len(DATA);
    let head: u64 = kani::any();

    let new_head = ring_write_wrapped(&mut ring_buf[..cap], head, &data_buf[..n]);

    if cap.is_power_of_two() && n > 0 {
        assert_eq!(new_head, head.wrapping_add(n as u64));
        let last = (new_head.wrapping_sub(1) as usize) & (cap - 1);
        assert_eq!(ring_buf[last], data_buf[n - 1]);
    } else {
        assert_eq!(new_head, head);
    }
    kani::cover!(cap == RING && n == DATA && (head as usize & (RING - 1)) + n > RING);
    kani::cover!(cap == 16 && n == DATA); // data longer than the ring
}

/// The shipped log ring (32 KiB) with ANY head and 0 to 64 bytes of data:
/// no panic, no overflow, no write outside the ring, and the new head is
/// head + len.
/// Bound: data up to 64 bytes, and the data and ring contents are zero (with
/// symbolic data bytes CBMC ran out of memory at this ring size), so this
/// says nothing about which bytes land where; the small harness does.
#[kani::proof]
fn kani_shm_ring_write_log_ring_is_memory_safe() {
    use crate::shm_ring::LOG_RING_BYTES;
    const DATA: usize = 64;
    let mut ring = [0u8; LOG_RING_BYTES];
    let data_buf = [0u8; DATA];
    let n = any_len(DATA);
    let head: u64 = kani::any();

    let new_head = ring_write_wrapped(&mut ring, head, &data_buf[..n]);
    assert_eq!(new_head, head.wrapping_add(n as u64));
    kani::cover!(n == DATA && (head as usize & (LOG_RING_BYTES - 1)) + n > LOG_RING_BYTES);
}

/// Round trip: what `ring_write_wrapped` accepts, `ring_read_wrapped` gives
/// back. For ANY head, a ring of 0 to 16 bytes and data that fits the ring:
/// reading [head, head + len) with tail = head and the new head returns Ok
/// and the same bytes. The one exception is stated, not assumed away: when
/// head + len passes u64::MAX the new head wraps below the tail and the read
/// answers -5 (2^64 bytes through one ring; not reachable in practice).
/// Bound: ring and data up to 16 bytes. Head is unbounded.
#[kani::proof]
fn kani_shm_ring_write_then_read_round_trips() {
    let mut ring_buf: [u8; SMALL] = kani::any();
    let cap = any_len(SMALL);
    let data_buf: [u8; SMALL] = kani::any();
    let n = any_len(SMALL);
    let head: u64 = kani::any();

    let new_head = ring_write_wrapped(&mut ring_buf[..cap], head, &data_buf[..n]);

    let mut out = [0u8; SMALL];
    let r = ring_read_wrapped(&ring_buf[..cap], new_head, head, head, n, &mut out[..n]);

    if cap.is_power_of_two() && n <= cap {
        if head.checked_add(n as u64).is_some() {
            assert_eq!(r, Ok(()));
            let i = any_len(SMALL - 1);
            if i < n {
                assert_eq!(out[i], data_buf[i]);
            }
        } else {
            assert_eq!(r, Err(-5));
        }
    } else {
        // A ring the writer refused, or data that overran it, is never
        // handed back as if it were whole.
        assert!(r.is_err());
    }

    kani::cover!(r.is_ok() && n == SMALL);
    kani::cover!(r.is_ok() && n > 1 && (head as usize & (cap - 1)) + n > cap);
    kani::cover!(r == Err(-5) && cap.is_power_of_two() && n <= cap);
}

// ============================================================================
// split_nul_pair
// ============================================================================

/// For ANY payload of 0 to 24 bytes:
/// - no panic, no read outside the payload;
/// - the first field is a prefix of the payload and holds no NUL;
/// - with no NUL in the payload the first field is all of it and the second
///   is empty;
/// - otherwise the second field starts one byte after the first field's NUL,
///   lies inside the payload, holds no NUL, and ends at a NUL or at the end
///   of the payload.
/// Bound: 24 bytes, unwind 26. The shipped maximum is 484 bytes
/// (CMD_PAYLOAD_MAX); tests/formal/tests/open_shm_ring.rs runs the shipped
/// function at that size for every pair of NUL positions.
#[kani::proof]
#[kani::unwind(26)]
fn kani_shm_ring_split_nul_pair_stays_inside_the_payload() {
    const N: usize = 24;
    let buf: [u8; N] = kani::any();
    let n = any_len(N);
    let payload = &buf[..n];

    let (a, b) = split_nul_pair(payload);

    assert!(a.len() <= n);
    assert_eq!(a.as_ptr(), payload.as_ptr());
    let i = any_len(N - 1);
    if i < a.len() {
        assert!(a[i] != 0);
    }
    if i < b.len() {
        assert!(b[i] != 0);
    }
    if a.len() == n {
        // No NUL at all.
        assert!(b.is_empty());
    } else {
        assert_eq!(payload[a.len()], 0);
        let b_at = a.len() + 1;
        assert!(b_at + b.len() <= n);
        assert_eq!(b.as_ptr(), payload[b_at..].as_ptr());
        assert!(b_at + b.len() == n || payload[b_at + b.len()] == 0);
    }

    kani::cover!(a.len() == 3 && b.len() == 4 && n == N);
    kani::cover!(a.len() == n && n == N);
    kani::cover!(a.len() + 1 == n && n == N); // NUL is the last byte
}

// ============================================================================
// LargeResponse
// ============================================================================

/// For ANY starting sequence, ANY acknowledgement value and either kind of
/// host:
/// - `publish` never overflows and never hands out sequence 0 (0 means "no
///   large reply yet" in the header);
/// - the new sequence differs from the one before, so an acknowledgement of
///   the previous reply never unblocks the next one;
/// - after a publish that needs an acknowledgement the reader is blocked for
///   every value except the new sequence; after one that does not, never;
/// - a new session unblocks whatever the host wrote.
/// Bound: none.
#[kani::proof]
fn kani_shm_ring_large_response_blocks_until_its_own_ack() {
    let start: u32 = kani::any();
    let ack: u32 = kani::any();
    let requires_ack: bool = kani::any();

    let mut w = LargeResponse::new(start);
    // Nothing published yet: no header value blocks the reader.
    assert!(!w.blocked(ack));

    let seq = w.publish(requires_ack);
    assert!(seq != 0);
    assert!(seq != start);
    assert!(seq == start.wrapping_add(1) || (start == u32::MAX && seq == 1));
    assert_eq!(w.blocked(ack), requires_ack && ack != seq);
    assert!(!requires_ack || w.blocked(start));

    // A second publish moves on again.
    let seq2 = w.publish(kani::any());
    assert!(seq2 != 0 && seq2 != seq);

    w.reset_session();
    assert!(!w.blocked(ack));

    kani::cover!(start == u32::MAX);
    kani::cover!(requires_ack && ack == seq);
}

// ============================================================================
// install_in_progress
// ============================================================================

/// For ANY begin time, byte count and clock values (the byte count and the
/// begin time follow host commands):
/// - no overflow, also when the clock reads earlier than the begin time;
/// - an upload that has data never expires;
/// - one without data expires exactly 15 s after BEGIN and stays expired for
///   every later clock value (it cannot come back to life).
/// Bound: none.
#[kani::proof]
fn kani_shm_ring_install_deadline_is_monotonic() {
    const LIMIT: u64 = 15_000_000_000;
    let began: u64 = kani::any();
    let written: u32 = kani::any();
    let now: u64 = kani::any();
    let later: u64 = kani::any();

    let live = install_in_progress(began, written, now);
    if written != 0 {
        assert!(live);
    } else if now < began {
        assert!(live);
    } else {
        assert_eq!(live, now - began < LIMIT);
    }
    if !live && later >= now {
        assert!(!install_in_progress(began, written, later));
    }

    kani::cover!(!live);
    kani::cover!(live && written == 0 && now > began);
}
