//! Kani harnesses for runtime/open/cmsg.rs.
//!
//! The shipped file is included by lib.rs as `crate::cmsg`, not copied.
//! The app supplies the control bytes of sendmsg. The runtime decodes them
//! with `decode_rights` and answers recvmsg with `encode_rights`. The word
//! size is 8 for an AArch64 app and 4 for an AArch32 app. No other word size
//! reaches the parser, so the harnesses use those two.
//!
//! Bounds. Kani checks every input up to the stated size, not beyond it.
//! The parser walks the buffer one control message at a time and has no
//! state besides its position and the descriptors found so far. Larger
//! bounds passed 4 GiB of solver memory, so the work is split:
//! 1. decode_any_bytes: every buffer of 0 to 24 bytes, all bytes free.
//!    Verdict and number of descriptors against the first header.
//! 2. decode_values_inside_message: the descriptor values of one message.
//! 3. decode_second_message: 32 or 40 bytes, first length field fixed,
//!    the second header free. The step from one message to the next.
//! 4. round_trip and two_messages_join: encoded lists decode to themselves.
//! What no harness reaches is the limit of 253 descriptors (SCM_MAX_FD),
//! which needs about 1 KiB of input, and three or more messages. The plain
//! test tests/formal/tests/open_cmsg.rs covers those on the same shipped
//! function.
//!
//! Kani models a 64-bit host. On a 32-bit runtime `decode_rights(8, ..)`
//! would cut a 64-bit cmsg_len to 32 bits. The 32-bit runtime runs only
//! 32-bit apps (word size 4), so that path is not reachable and not proved.

use crate::cmsg::{
    align_up, decode_rights, encode_rights, header_len, max_fds, same_carrier, EINVAL, EOPNOTSUPP,
    SCM_MAX_FD, SCM_RIGHTS, SOL_SOCKET,
};

fn le32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

/// The length field of the header at the start of `bytes`, read by the
/// harness on its own, byte by byte.
fn first_len(word: usize, bytes: &[u8]) -> u64 {
    let low = le32(bytes, 0) as u64;
    if word == 8 {
        low | ((le32(bytes, 4) as u64) << 32)
    } else {
        low
    }
}

/// Write the length field of the first header, without a loop so that the
/// unwind bound of a harness is spent on the parser only.
fn set_first_len(word: usize, bytes: &mut [u8], len: u32) {
    let le = len.to_le_bytes();
    bytes[0] = le[0];
    bytes[1] = le[1];
    bytes[2] = le[2];
    bytes[3] = le[3];
    if word == 8 {
        bytes[4] = 0;
        bytes[5] = 0;
        bytes[6] = 0;
        bytes[7] = 0;
    }
}

/// Decode any buffer of up to MAX bytes and check the answer against what
/// the header of the first message says. This checks the verdict and the
/// number of descriptors. It does not read the descriptor values: with a
/// length the solver chooses, that passed 4 GiB of solver memory. The values
/// are checked by check_decode_values on buffers of fixed length.
fn check_decode_any<const MAX: usize>(word: usize) {
    let buf: [u8; MAX] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= MAX);
    let control = &buf[..len];
    let hdr = header_len(word);

    let result = decode_rights(word, control);

    // The only two refusals. A refusal returns no descriptors at all,
    // because the list is dropped with the error.
    if let Err(e) = &result {
        assert!(*e == EINVAL || *e == EOPNOTSUPP);
    }
    // Never more descriptors than the bytes can hold, nor than the limit.
    if let Ok(fds) = &result {
        assert!(fds.len() <= max_fds(word, len));
        assert!(fds.len() <= SCM_MAX_FD);
        assert!(fds.len() * 4 <= len);
    }

    if len < hdr {
        // Too short for one header: nothing to pass, not an error.
        assert!(matches!(&result, Ok(fds) if fds.is_empty()));
        return;
    }
    let cmsg_len = first_len(word, control);
    if cmsg_len < hdr as u64 || cmsg_len > len as u64 {
        // A length that is shorter than a header or runs past the buffer.
        assert!(matches!(result, Err(EINVAL)));
        return;
    }
    let cmsg_len = cmsg_len as usize;
    if le32(control, word) != SOL_SOCKET || le32(control, word + 4) != SCM_RIGHTS {
        assert!(matches!(result, Err(EOPNOTSUPP)));
        return;
    }
    let count = (cmsg_len - hdr) / 4;
    if (cmsg_len - hdr) % 4 != 0 {
        // A payload that is not whole descriptors.
        assert!(matches!(result, Err(EINVAL)));
        return;
    }
    // The first message is good. An accepted buffer holds at least its
    // descriptors, and exactly those when no second header fits after it.
    if let Ok(fds) = &result {
        assert!(fds.len() >= count);
        if align_up(cmsg_len, word) + hdr > len {
            assert!(fds.len() == count);
        }
    }
}

// Bound: every buffer of 0 to 24 bytes, AArch64 layout (16-byte header).
// Covers one message with up to 2 descriptors. Proves no panic, no
// overflow, no read out of bounds, that the loop ends, and the result
// properties in check_decode_any. Does not cover longer buffers: 32 and 40
// bytes passed 4 GiB of solver memory. The second_message harness covers
// the step to a second header.
#[kani::proof]
#[kani::unwind(4)]
fn kani_cmsg_decode_any_bytes_word8() {
    check_decode_any::<24>(8);
}

// Bound: every buffer of 0 to 24 bytes, AArch32 layout (12-byte header).
// Covers one message with up to 3 descriptors, and two messages without
// descriptors. Same properties as the AArch64 harness. Does not cover
// longer buffers.
#[kani::proof]
#[kani::unwind(5)]
fn kani_cmsg_decode_any_bytes_word4() {
    check_decode_any::<24>(4);
}

/// Decode a buffer of exactly LEN bytes whose first length field says
/// `count` descriptors. Every other byte is any value: level, kind, the
/// descriptors and what follows the message. The length field is written
/// as a constant because with a length the solver chooses, reading the
/// descriptor values back passed 4 GiB of solver memory. Calling this for
/// each count that fits covers every buffer of LEN bytes that can be
/// accepted, since the decode_any harness proves the other lengths refused.
fn check_decode_values<const LEN: usize>(word: usize, count: usize) {
    let mut control: [u8; LEN] = kani::any();
    let hdr = header_len(word);
    let cmsg_len = hdr + 4 * count;
    assert!(cmsg_len <= LEN);
    set_first_len(word, &mut control, cmsg_len as u32);

    let result = decode_rights(word, &control);

    if le32(&control, word) != SOL_SOCKET || le32(&control, word + 4) != SCM_RIGHTS {
        assert!(matches!(result, Err(EOPNOTSUPP)));
        return;
    }
    // No second header fits after the message, so it must be accepted.
    if align_up(cmsg_len, word) + hdr > LEN {
        assert!(matches!(&result, Ok(fds) if fds.len() == count));
    }
    // The descriptors of the first message come first, in order, each
    // equal to the four bytes at its place inside that message.
    if let Ok(fds) = &result {
        assert!(fds.len() >= count);
        let mut k = 0;
        while k < count {
            assert!(fds[k] == le32(&control, hdr + k * 4) as i32);
            k += 1;
        }
    }
}

// Bound: every buffer of exactly 24 bytes whose first length field is 16,
// 20 or 24, AArch64 layout: one message of 0, 1 or 2 descriptors with any
// values and any bytes after it. Does not cover other buffer lengths or a
// second message; the round trip and two-message harnesses and the plain
// test do.
#[kani::proof]
#[kani::unwind(4)]
fn kani_cmsg_decode_values_inside_message_word8() {
    check_decode_values::<24>(8, 0);
    check_decode_values::<24>(8, 1);
    check_decode_values::<24>(8, 2);
}

// Bound: every buffer of exactly 20 bytes whose first length field is 12,
// 16 or 20, AArch32 layout: one message of 0, 1 or 2 descriptors with any
// values and any bytes after it. Same limits as the AArch64 harness.
#[kani::proof]
#[kani::unwind(4)]
fn kani_cmsg_decode_values_inside_message_word4() {
    check_decode_values::<20>(4, 0);
    check_decode_values::<20>(4, 1);
    check_decode_values::<20>(4, 2);
}

/// Decode a buffer of exactly LEN bytes whose first message has `count`
/// descriptors and leaves room for a second header. The first length field
/// is a constant, as in check_decode_values. Every other byte is any value,
/// the whole second header included. LEN is chosen so that no third header
/// fits. The verdict must be the one the second header calls for.
fn check_second_message<const LEN: usize>(word: usize, count: usize) {
    let mut control: [u8; LEN] = kani::any();
    let hdr = header_len(word);
    let cmsg_len = hdr + 4 * count;
    set_first_len(word, &mut control, cmsg_len as u32);
    let at = align_up(cmsg_len, word);
    assert!(at + hdr <= LEN && at + 2 * hdr > LEN);

    let result = decode_rights(word, &control);

    if le32(&control, word) != SOL_SOCKET || le32(&control, word + 4) != SCM_RIGHTS {
        assert!(matches!(result, Err(EOPNOTSUPP)));
        return;
    }
    let len2 = first_len(word, &control[at..]);
    if len2 < hdr as u64 || len2 > (LEN - at) as u64 {
        assert!(matches!(result, Err(EINVAL)));
        return;
    }
    let len2 = len2 as usize;
    if le32(&control, at + word) != SOL_SOCKET || le32(&control, at + word + 4) != SCM_RIGHTS {
        assert!(matches!(result, Err(EOPNOTSUPP)));
        return;
    }
    if (len2 - hdr) % 4 != 0 {
        assert!(matches!(result, Err(EINVAL)));
        return;
    }
    // Both messages are good: the descriptors of both, and no more.
    // The cover shows that this point is reached, so the assert is live.
    kani::cover!(true, "a buffer with two good messages exists");
    assert!(matches!(&result, Ok(fds) if fds.len() == count + (len2 - hdr) / 4));
}

// Bound: every buffer of exactly 40 bytes whose first length field is 16,
// 20 or 24, AArch64 layout. The second header starts at 16 or 24 and all
// of its bytes are any value, so every refusal of a second message and its
// acceptance with 0, 1 or 2 descriptors are covered. Checks the verdict
// and the count, not the values of the second message. Does not cover a
// third message or other buffer lengths.
#[kani::proof]
#[kani::unwind(4)]
fn kani_cmsg_decode_second_message_word8() {
    check_second_message::<40>(8, 0);
    check_second_message::<40>(8, 1);
    check_second_message::<40>(8, 2);
}

// Bound: every buffer of exactly 32 bytes whose first length field is 12,
// AArch32 layout. The second header starts at 12 and all of its bytes are
// any value; it can hold 0, 1 or 2 descriptors. Same properties and limits
// as the AArch64 harness. The three first lengths are three harnesses
// because together they passed 4 GiB of solver memory.
#[kani::proof]
#[kani::unwind(4)]
fn kani_cmsg_decode_second_message_word4_after_0() {
    check_second_message::<32>(4, 0);
}

// Bound: as above with a first length field of 16 (one descriptor). The
// second header starts at 16 and can hold 0 or 1 descriptors.
#[kani::proof]
#[kani::unwind(4)]
fn kani_cmsg_decode_second_message_word4_after_1() {
    check_second_message::<32>(4, 1);
}

// Bound: as above with a first length field of 20 (two descriptors). The
// second header starts at 20 and can hold no descriptor.
#[kani::proof]
#[kani::unwind(4)]
fn kani_cmsg_decode_second_message_word4_after_2() {
    check_second_message::<32>(4, 2);
}

/// Encode any list of exactly N descriptors (N at least 1) and decode it.
fn check_round_trip<const N: usize>(word: usize) {
    let fds: [i32; N] = kani::any();
    let hdr = header_len(word);

    let encoded = encode_rights(word, &fds);
    let cmsg_len = hdr + N * 4;
    // The size is the message padded to the word, and the header says the
    // unpadded length, the level and the kind.
    assert!(encoded.len() == align_up(cmsg_len, word));
    assert!(encoded.len() % word == 0);
    assert!(first_len(word, &encoded) == cmsg_len as u64);
    assert!(le32(&encoded, word) == SOL_SOCKET);
    assert!(le32(&encoded, word + 4) == SCM_RIGHTS);
    // Padding is zero, so no stale byte reaches the app.
    let mut p = cmsg_len;
    while p < encoded.len() {
        assert!(encoded[p] == 0);
        p += 1;
    }

    // It decodes to the same descriptors, in the same order.
    let back = decode_rights(word, &encoded);
    assert!(back.is_ok());
    let back = back.unwrap();
    assert!(back.len() == N);
    let mut k = 0;
    while k < N {
        assert!(back[k] == fds[k]);
        k += 1;
    }

    // recvmsg may hand over the message without its padding, when the
    // app's buffer ends there. That still decodes to the same list.
    let cut = decode_rights(word, &encoded[..cmsg_len]);
    assert!(cut.is_ok());
    let cut = cut.unwrap();
    assert!(cut.len() == N);
    let mut k = 0;
    while k < N {
        assert!(cut[k] == fds[k]);
        k += 1;
    }
}

/// No descriptors: no control message, and nothing decodes to nothing.
fn check_round_trip_empty(word: usize) {
    let encoded = encode_rights(word, &[]);
    assert!(encoded.is_empty());
    assert!(matches!(decode_rights(word, &encoded), Ok(fds) if fds.is_empty()));
}

// Bound: every list of 0, 1, 2 or 3 descriptors with any values, AArch64
// layout. Odd counts need padding and even counts do not, so both are
// covered. Does not cover longer lists; the plain test goes to 253.
#[kani::proof]
#[kani::unwind(6)]
fn kani_cmsg_encode_decode_round_trip_word8() {
    check_round_trip_empty(8);
    check_round_trip::<1>(8);
    check_round_trip::<2>(8);
    check_round_trip::<3>(8);
}

// Bound: every list of 0, 1, 2 or 3 descriptors with any values, AArch32
// layout. The AArch32 encoding never needs padding. Does not cover longer
// lists; the plain test goes to 253.
#[kani::proof]
#[kani::unwind(6)]
fn kani_cmsg_encode_decode_round_trip_word4() {
    check_round_trip_empty(4);
    check_round_trip::<1>(4);
    check_round_trip::<2>(4);
    check_round_trip::<3>(4);
}

/// Two messages one after the other decode to the two lists joined.
fn check_two_messages<const NA: usize, const NB: usize>(word: usize) {
    let a: [i32; NA] = kani::any();
    let b: [i32; NB] = kani::any();

    let mut control = encode_rights(word, &a);
    let second = encode_rights(word, &b);
    control.extend_from_slice(&second);

    let result = decode_rights(word, &control);
    assert!(result.is_ok());
    let fds = result.unwrap();
    assert!(fds.len() == NA + NB);
    let mut k = 0;
    while k < NA + NB {
        let want = if k < NA { a[k] } else { b[k - NA] };
        assert!(fds[k] == want);
        k += 1;
    }
}

// Bound: two messages of 1 or 2 descriptors each, any values, AArch64.
// With one descriptor the first message is padded, so this proves the
// decoder steps over padding to the next header. Does not cover three or
// more messages.
#[kani::proof]
#[kani::unwind(6)]
fn kani_cmsg_decode_two_messages_join_word8() {
    check_two_messages::<1, 1>(8);
    check_two_messages::<1, 2>(8);
    check_two_messages::<2, 1>(8);
    check_two_messages::<2, 2>(8);
}

// Bound: two messages of 1 or 2 descriptors each, any values, AArch32.
// Does not cover three or more messages.
#[kani::proof]
#[kani::unwind(6)]
fn kani_cmsg_decode_two_messages_join_word4() {
    check_two_messages::<1, 1>(4);
    check_two_messages::<1, 2>(4);
    check_two_messages::<2, 1>(4);
    check_two_messages::<2, 2>(4);
}

// Bound: none on the capacity, any usize, both word sizes. Proves that
// max_fds never promises more descriptors than fit: a message with that
// many descriptors is no longer than the capacity, and one more would not
// fit. This is what recvmsg relies on when it writes the encoding into the
// app's buffer.
#[kani::proof]
fn kani_cmsg_max_fds_fits_capacity() {
    let word: usize = if kani::any() { 8 } else { 4 };
    let capacity: usize = kani::any();
    let hdr = header_len(word);
    let n = max_fds(word, capacity);
    if capacity < hdr {
        assert!(n == 0);
    } else {
        assert!(hdr + n * 4 <= capacity);
        assert!(capacity - (hdr + n * 4) < 4);
    }
}

// Bound: any length up to the largest slice Rust allows (isize::MAX), both
// word sizes. decode_rights only calls align_up with a length that fits in
// the buffer, so this is the whole range it can pass. Proves the result is
// the next multiple of the word, and no overflow. A length within 7 of
// usize::MAX would overflow; no slice is that long.
#[kani::proof]
fn kani_cmsg_align_up_next_multiple() {
    let word: usize = if kani::any() { 8 } else { 4 };
    let len: usize = kani::any();
    kani::assume(len <= isize::MAX as usize);
    let up = align_up(len, word);
    assert!(up >= len);
    assert!(up - len < word);
    assert!(up % word == 0);
}

// No bound: the function has no loop and no input bytes. Proves the answer
// for each case of the carrier check: the same open file (also through a
// second reference) is the carrier, another open file or no file is not,
// and nothing is the carrier once the original is closed.
#[kani::proof]
#[kani::unwind(2)]
fn kani_cmsg_same_carrier_identity() {
    let value: u8 = kani::any();
    let original = alloc::rc::Rc::new(value);
    let carrier = alloc::rc::Rc::downgrade(&original);
    assert!(same_carrier(Some(&original), &carrier));
    let dup = alloc::rc::Rc::clone(&original);
    assert!(same_carrier(Some(&dup), &carrier));
    drop(dup);

    // Same content, different open file.
    let other = alloc::rc::Rc::new(value);
    assert!(!same_carrier(Some(&other), &carrier));
    assert!(!same_carrier(None, &carrier));

    drop(original);
    assert!(!same_carrier(Some(&other), &carrier));
    assert!(!same_carrier(None, &carrier));
}

