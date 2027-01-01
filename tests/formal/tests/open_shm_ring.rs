//! Plain tests over the shipped runtime/open/shm_ring.rs for what Kani does
//! not reach in its time limit: string code, and the real payload size.
//! The Kani harnesses are in tests/formal/src/kani_shm_ring.rs.

use violetos_formal::shm_ring::{
    json_escape_into, ring_read_wrapped, ring_write_wrapped, split_nul_pair, ShmCmdRaw,
    ShmEventRaw, BULK_RING_BYTES, CMD_BYTES, CMD_PAYLOAD_MAX, EVENT_BYTES, EVENT_PAYLOAD_MAX,
    LOG_RING_BYTES,
};

/// Reads the body of a JSON string (the text between the quotes) the way a
/// JSON parser would. None when the body is not valid: a raw quote, a raw
/// control character below U+0020, or an escape JSON does not have.
fn json_body(text: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => return None,
            c if (c as u32) < 0x20 => return None,
            '\\' => out.push(match chars.next()? {
                '"' => '"',
                '\\' => '\\',
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                _ => return None,
            }),
            c => out.push(c),
        }
    }
    Some(out)
}

/// What the escape is allowed to lose: control characters other than the
/// three it writes as escapes.
fn kept(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\t') || !c.is_control()
}

fn check(s: &str) {
    let mut out = String::from("{\"k\":\"");
    let prefix = out.len();
    json_escape_into(&mut out, s);
    // It only appends.
    assert_eq!(&out[..prefix], "{\"k\":\"");
    let body = &out[prefix..];
    let back = json_body(body).unwrap_or_else(|| panic!("not a JSON string body: {body:?} from {s:?}"));
    let want: String = s.chars().filter(|&c| kept(c)).collect();
    assert_eq!(back, want, "from {s:?}");
    // At most two bytes out for each byte in.
    assert!(body.len() <= 2 * s.len());
}

/// Every Unicode scalar value, alone: the output is a valid JSON string
/// body that reads back as the input, less the dropped control characters.
/// Exhaustive over single characters (1,112,064 inputs).
#[test]
fn json_escape_every_single_character_reads_back() {
    let mut buf = [0u8; 4];
    for cp in 0..=0x10_ffffu32 {
        if let Some(c) = char::from_u32(cp) {
            check(c.encode_utf8(&mut buf));
        }
    }
}

/// Every string of one to three characters over an alphabet that holds each
/// class the escape tells apart (quote, backslash, the three named escapes,
/// a dropped control, the letters an escape ends in, plain and wide
/// characters). Covers one escape followed by another and a backslash
/// before a quote. Enumerated: 14 + 14^2 + 14^3 = 2,954 strings.
#[test]
fn json_escape_every_short_string_reads_back() {
    const ALPHABET: [char; 14] =
        ['"', '\\', '\n', '\r', '\t', '\u{1}', '\u{7f}', '\u{85}', 'n', 'r', 't', 'a', '\u{e9}', '\u{1f600}'];
    for a in ALPHABET {
        check(&String::from(a));
        for b in ALPHABET {
            check(&[a, b].iter().collect::<String>());
            for c in ALPHABET {
                check(&[a, b, c].iter().collect::<String>());
            }
        }
    }
}

/// `split_nul_pair` at the shipped payload sizes. The answer depends only on
/// where the first two NUL bytes are, so every placement of the first two
/// NULs (and none, and one) is run for every length from 0 to 40 and for
/// the full 484 bytes, with a third NUL and filler after it to show later
/// bytes are ignored.
#[test]
fn split_nul_pair_every_placement_of_the_first_two_nuls() {
    let lens: Vec<usize> = (0..=40).chain([CMD_PAYLOAD_MAX - 1, CMD_PAYLOAD_MAX]).collect();
    for n in lens {
        let plain: Vec<u8> = (0..n).map(|i| 1 + (i % 255) as u8).collect();
        // No NUL.
        let (a, b) = split_nul_pair(&plain);
        assert_eq!((a, b), (&plain[..], &[][..]));
        for p in 0..n {
            // One NUL at p.
            let mut one = plain.clone();
            one[p] = 0;
            let (a, b) = split_nul_pair(&one);
            assert_eq!((a, b), (&one[..p], &one[p + 1..]));
            for q in p + 1..n {
                // A second NUL at q, and a third right after when it fits.
                let mut two = one.clone();
                two[q] = 0;
                if q + 2 < n {
                    two[q + 2] = 0;
                }
                let (a, b) = split_nul_pair(&two);
                assert_eq!((a, b), (&two[..p], &two[p + 1..q]));
                // Both fields are views into the payload itself.
                assert_eq!(a.as_ptr(), two.as_ptr());
                assert_eq!(b.as_ptr(), two[p + 1..].as_ptr());
            }
        }
    }
}

/// The byte offsets shm.rs reads a command slot at (`read_cmd_slot`: 0x04,
/// 0x06, 0x08, 0x0c, 0x10, 0x18, 0x1a, payload at 0x1c) are the offsets of
/// the shipped `ShmCmdRaw`, and the payload ends where the slot ends. So a
/// payload length clamped to CMD_PAYLOAD_MAX never reads past its slot.
/// The literals are from shm.rs, which this crate cannot include (it is
/// built for the QEMU board only).
#[test]
fn command_and_event_slots_hold_their_payloads() {
    use core::mem::offset_of;
    assert_eq!(offset_of!(ShmCmdRaw, req_id), 0x00);
    assert_eq!(offset_of!(ShmCmdRaw, op), 0x04);
    assert_eq!(offset_of!(ShmCmdRaw, flags), 0x06);
    assert_eq!(offset_of!(ShmCmdRaw, arg0), 0x08);
    assert_eq!(offset_of!(ShmCmdRaw, arg1), 0x0c);
    assert_eq!(offset_of!(ShmCmdRaw, arg2), 0x10);
    assert_eq!(offset_of!(ShmCmdRaw, payload_len), 0x18);
    assert_eq!(offset_of!(ShmCmdRaw, reserved), 0x1a);
    assert_eq!(offset_of!(ShmCmdRaw, payload), 0x1c);
    assert_eq!(offset_of!(ShmCmdRaw, payload) + CMD_PAYLOAD_MAX, CMD_BYTES);
    // u16::MAX is the largest length a slot can claim; the clamp holds it.
    assert!((u16::MAX as usize).min(CMD_PAYLOAD_MAX) + offset_of!(ShmCmdRaw, payload) <= CMD_BYTES);

    assert_eq!(offset_of!(ShmEventRaw, payload) + EVENT_PAYLOAD_MAX, EVENT_BYTES);
    assert!(EVENT_PAYLOAD_MAX <= u16::MAX as usize);
}

/// The ring functions at every ring size from 0 to 64 bytes, every head
/// position inside two laps, every data length up to twice the ring plus
/// one: a write followed by a read of the newest bytes gives them back, and
/// sizes that are not a power of two are refused without a change.
/// Enumerated with concrete values (Kani covers all cursor values on rings
/// up to 16 bytes; this goes to 64 and past one lap).
#[test]
fn ring_write_then_read_at_every_small_size() {
    for cap in 0usize..=64 {
        for head in 0u64..(2 * cap as u64 + 2) {
            for n in 0usize..=(2 * cap + 1) {
                let data: Vec<u8> = (0..n).map(|i| (i as u8) ^ 0xa5).collect();
                let mut ring = vec![0x11u8; cap];
                let new_head = ring_write_wrapped(&mut ring, head, &data);
                if cap == 0 || !cap.is_power_of_two() || n == 0 {
                    assert_eq!(new_head, head);
                    assert!(ring.iter().all(|&b| b == 0x11));
                    continue;
                }
                assert_eq!(new_head, head + n as u64);
                let keep = n.min(cap);
                let mut out = vec![0u8; keep];
                let from = new_head - keep as u64;
                assert_eq!(ring_read_wrapped(&ring, new_head, from, from, keep, &mut out), Ok(()));
                assert_eq!(out, data[n - keep..]);
                // One byte before the published window is refused.
                if from > 0 {
                    let mut one = [0u8; 1];
                    assert_eq!(ring_read_wrapped(&ring, new_head, from, from - 1, 1, &mut one), Err(-22));
                    assert_eq!(one, [0]);
                }
            }
        }
    }
}

/// Edge values of a 64-bit cursor for a ring of `cap` bytes: around zero,
/// around one and two laps, around 2^32, and around the top of u64.
fn edge_cursors(cap: u64) -> Vec<u64> {
    let mut v = Vec::new();
    for base in [0u64, cap, 2 * cap, 1 << 32, (1 << 32) + cap, u64::MAX - cap, u64::MAX] {
        for d in [0u64, 1, 2, 7, cap / 2] {
            v.push(base.saturating_add(d));
            v.push(base.saturating_sub(d));
        }
    }
    v.sort_unstable();
    v.dedup();
    v
}

/// The shipped bulk ring size (256 KiB) and log ring size (32 KiB), which
/// Kani proves memory safe only with zero contents. For every edge value of
/// head, tail and offset and a set of edge lengths: no panic (this build
/// checks overflow and bounds), the answer follows the documented rule, an
/// accepted read returns the ring bytes at (offset + i) mod cap (checked at
/// both ends, the middle and the wrap point), and a
/// refused read leaves the output untouched. Enumerated, not exhaustive.
#[test]
fn ring_real_sizes_at_every_edge_cursor() {
    for cap in [LOG_RING_BYTES, BULK_RING_BYTES] {
        let ring: Vec<u8> = (0..cap).map(|i| (i as u32).wrapping_mul(2_654_435_761).to_le_bytes()[3]).collect();
        let cursors = edge_cursors(cap as u64);
        let lens = [0usize, 1, 2, 7, cap / 2, cap - 1, cap, cap + 1, usize::MAX];
        let mut out = vec![0xeeu8; cap];
        let mut accepted = 0u32;
        for &head in &cursors {
            for &tail in &cursors {
                for &offset in &cursors {
                    for &len in &lens {
                        let want = len <= cap
                            && head >= tail
                            && head - tail <= cap as u64
                            && offset >= tail
                            && offset.checked_add(len as u64).is_some_and(|end| end <= head);
                        let r = ring_read_wrapped(&ring, head, tail, offset, len, &mut out);
                        assert_eq!(r.is_ok(), want, "head {head} tail {tail} offset {offset} len {len}");
                        if r.is_ok() {
                            accepted += 1;
                            // Bytes at both ends, the middle, and both sides of
                            // the point where the span wraps to the ring start.
                            let to_wrap = cap - (offset % cap as u64) as usize;
                            for i in [0, 1, len / 2, len.wrapping_sub(2), len.wrapping_sub(1), to_wrap.wrapping_sub(1), to_wrap] {
                                if i < len {
                                    let at = (offset.wrapping_add(i as u64) % cap as u64) as usize;
                                    assert_eq!(out[i], ring[at], "head {head} tail {tail} offset {offset} len {len} i {i}");
                                }
                            }
                            // The byte after the span is untouched.
                            if len < cap {
                                assert_eq!(out[len], 0xee);
                            }
                            out[..len].fill(0xee);
                        } else {
                            assert_eq!((out[0], out[cap / 2], out[cap - 1]), (0xee, 0xee, 0xee));
                        }
                    }
                }
            }
        }
        assert!(accepted > 100, "the edge set reaches accepted reads");

        // Writes at every edge head: the newest bytes read back.
        let mut ring = vec![0u8; cap];
        for &head in &cursors {
            for n in [1usize, 2, 7, cap / 2, cap - 1, cap, cap + 1, 2 * cap + 3] {
                let data: Vec<u8> = (0..n).map(|i| (i as u8).wrapping_mul(31).wrapping_add(head as u8)).collect();
                let new_head = ring_write_wrapped(&mut ring, head, &data);
                assert_eq!(new_head, head.wrapping_add(n as u64));
                let keep = n.min(cap);
                for back in [1usize, 2, keep / 2 + 1, keep] {
                    if back > keep {
                        continue;
                    }
                    let at = (new_head.wrapping_sub(back as u64) % cap as u64) as usize;
                    assert_eq!(ring[at], data[n - back], "head {head} n {n} back {back}");
                }
            }
        }
    }
}
