//! Kani harnesses for runtime/open/inflate.rs (G4 of
//! docs/open-runtime-provable.md).
//!
//! What Kani covers here, and what it does not.
//!
//! `Out` has private fields and no constructor, so `inflate()` cannot be
//! called from outside its file. Every harness goes through `gunzip()`, the
//! entry the runtime uses.
//!
//! Kani covers the gzip header, the trailer and stored blocks, for every
//! input up to the stated size. It does not cover Huffman blocks (fixed or
//! dynamic). Building one fixed table is a loop of 288 steps, and one unwind
//! bound applies to every loop, so the bit reader and the block loop are
//! unwound 288 times too. A trial with 20 free bytes and unwind 321 was still
//! unwinding after 400 s. Huffman blocks are covered by the plain tests in
//! tests/formal/tests/open_inflate.rs, which run the same shipped file:
//! every 1, 2 and 3 byte body, every single bit flip and every truncation of
//! real fixed and dynamic streams, and round trips through a test encoder.
//!
//! Kani checks arithmetic overflow, slice bounds and panics on every path it
//! explores. The unwind bound is also asserted, so a pass shows the loops end
//! within it.

use crate::inflate::{gunzip, gzip_size};

/// The mark an untouched byte of the output buffer keeps.
const MARK: u8 = 0xa5;

/// True when a byte, read as a block header, cannot start a Huffman block:
/// bits 1 and 2 (BTYPE) are 00 (stored) or 11 (reserved, refused).
fn not_huffman(b: u8) -> bool {
    b & 6 == 0 || b & 6 == 6
}

// Bound: any slice of 0 to 12 bytes, any content.
// Covers: gzip_size() on every such input. No Huffman code is involved.
#[kani::proof]
#[kani::unwind(6)]
fn kani_inflate_gzip_size_is_trailer() {
    let bytes: [u8; 12] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= 12);
    let data = &bytes[..len];
    match gzip_size(data) {
        None => assert!(len < 4),
        Some(n) => {
            assert!(len >= 4);
            let t = [data[len - 4], data[len - 3], data[len - 2], data[len - 1]];
            assert!(n == u32::from_le_bytes(t) as usize);
        }
    }
}

// Bound: any slice of 0 to 22 bytes that is not a gzip header (shorter than
// 18 bytes, or a wrong magic or method byte), any output buffer of 0 to 3
// bytes.
// Covers: the refusal leaves the output buffer as it was. The assume is the
// hypothesis of the property, it selects the inputs gunzip must refuse.
// No loop runs on these inputs, so the unwind bound is the smallest one.
#[kani::proof]
#[kani::unwind(2)]
fn kani_inflate_gunzip_not_gzip_refused_untouched() {
    let bytes: [u8; 22] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= 22);
    kani::assume(len < 18 || bytes[0] != 0x1f || bytes[1] != 0x8b || bytes[2] != 8);
    let mut dest = [MARK; 3];
    let dlen: usize = kani::any();
    kani::assume(dlen <= 3);
    let r = gunzip(&bytes[..len], &mut dest[..dlen]);
    assert!(r.is_err());
    assert!(dest[0] == MARK && dest[1] == MARK && dest[2] == MARK);
}

/// Assume that each listed byte cannot start a Huffman block. Written out
/// byte by byte, so no harness loop adds to the unwind bound.
macro_rules! no_huffman_from_10 {
    ($bytes:ident, $($i:literal)*) => { $( kani::assume(not_huffman($bytes[$i])); )* };
}

// Bound: any slice of 0 to 24 bytes, any output buffer of 0 to 2 bytes.
// FLAGS has no FNAME and no FCOMMENT bit (the next harness has them), every
// other header byte is free, so FEXTRA and FHCRC are exercised. Every byte
// from offset 10 on has BTYPE bits 00 or 11 when read as a block header (64
// of the 256 values). Block headers of a chain of stored blocks are whole
// bytes, so this keeps the decoder out of the Huffman paths without modelling
// where the blocks start. Lengths, payloads and the trailer are drawn from
// the same 64 values, so the only sizes an accepted input can have are 0 and
// 1 (a size byte of 2 is not among the 64).
// Unwind 4: at most 2 whole stored blocks fit in 14 bytes, a third turn of
// the block loop fails, and the copy loop stops at the third byte.
// Covers: no panic, overflow or out of bounds access, and termination, for
// the header, the trailer and any chain of stored and reserved blocks. An
// accepted input returns the trailer's size, the size fits the buffer, and
// nothing past it is written.
// Does not cover: Huffman blocks (see the file comment), inputs above 24
// bytes, payload bytes outside the 64 values (the round trip harnesses below
// cover those).
#[kani::proof]
#[kani::unwind(4)]
fn kani_inflate_gunzip_stored_chain_safe() {
    const N: usize = 24;
    let bytes: [u8; N] = kani::any();
    kani::assume(bytes[3] & 0x18 == 0);
    no_huffman_from_10!(bytes, 10 11 12 13 14 15 16 17 18 19 20 21 22 23);
    let len: usize = kani::any();
    kani::assume(len <= N);
    let data = &bytes[..len];
    let mut dest = [MARK; 3];
    let dlen: usize = kani::any();
    kani::assume(dlen <= 2);
    let r = gunzip(data, &mut dest[..dlen]);
    if let Ok(n) = r {
        assert!(len >= 18);
        assert!(Some(n) == gzip_size(data));
        assert!(n <= dlen);
        // Nothing past the returned size is written, inside the buffer too.
        assert!(n > 0 || dest[0] == MARK);
        assert!(n > 1 || dest[1] == MARK);
    }
    // No call writes past the buffer it was handed, accepted or not.
    assert!(dlen > 0 || dest[0] == MARK);
    assert!(dlen > 1 || dest[1] == MARK);
    assert!(dest[2] == MARK);
    // The proof is not vacuous: stored data is accepted with and without
    // optional header fields, with one block and with two.
    kani::cover!(matches!(r, Ok(1)));
    kani::cover!(matches!(r, Ok(1)) && bytes[3] & 4 != 0);
    kani::cover!(matches!(r, Ok(0)) && bytes[3] & 2 != 0);
    kani::cover!(matches!(r, Ok(1)) && bytes[10] & 1 == 0);
    // Error texts are not compared here: comparing strings is a loop of
    // their length, above the unwind bound. A refusal after a good first
    // stored block stands for the later checks.
    kani::cover!(r.is_err() && len >= 18 && bytes[3] == 0 && bytes[10] == 0 && bytes[11] == 1 && bytes[13] == 0xfe);
    kani::cover!(r.is_err() && len >= 18 && bytes[3] == 0 && bytes[10] == 1 && bytes[11] == 6 && bytes[13] == 0xf9 && bytes[14] == 0xff);
}

/// Assume a zero byte in each listed window of three bytes.
macro_rules! zero_in_each_three {
    ($bytes:ident, $($i:literal)*) => { $( kani::assume($bytes[$i] == 0 || $bytes[$i + 1] == 0 || $bytes[$i + 2] == 0); )* };
}

// Bound: any slice of 0 to 22 bytes, an empty output buffer. All of FLAGS is
// free, so FNAME and FCOMMENT (a search for a zero byte through the rest of
// the file) are exercised with FEXTRA and FHCRC. Bytes from offset 10 on are
// limited as in the harness above, and every three bytes in a row from
// offset 10 on hold a zero, so a name or comment has 0 to 2 bytes before its
// end and a search runs 3 steps at most. A search can still run off the end
// of the file without finding a zero.
// Unwind 4. A trial without the three byte rule needed unwind 10 and the
// solver passed 4 GiB.
// Covers: no panic, overflow or out of bounds access, and termination, for
// every combination of optional header fields. An accepted input has 18
// bytes or more and a trailer size of 0.
// Does not cover: Huffman blocks, inputs above 22 bytes, names or comments
// of 3 bytes or more (the plain tests have those), a non-empty output.
#[kani::proof]
#[kani::unwind(4)]
fn kani_inflate_gunzip_header_fields_safe() {
    const N: usize = 22;
    let bytes: [u8; N] = kani::any();
    no_huffman_from_10!(bytes, 10 11 12 13 14 15 16 17 18 19 20 21);
    zero_in_each_three!(bytes, 10 11 12 13 14 15 16 17 18 19);
    let len: usize = kani::any();
    kani::assume(len <= N);
    let data = &bytes[..len];
    let mut dest = [MARK; 1];
    let r = gunzip(data, &mut dest[..0]);
    if let Ok(n) = r {
        assert!(len >= 18);
        assert!(n == 0);
        assert!(gzip_size(data) == Some(0));
    }
    assert!(dest[0] == MARK);
    // Not vacuous: accepted with a name, with a comment, with both, with
    // a name beside each other field, with a name of two bytes, and refused
    // with a name. Three fields or more at once need over 22 bytes to be
    // accepted, so those cases are shown safe, not shown accepted.
    kani::cover!(r.is_ok() && bytes[3] & 8 != 0);
    kani::cover!(r.is_ok() && bytes[3] & 16 != 0);
    kani::cover!(r.is_ok() && bytes[3] & 0x18 == 0x18);
    kani::cover!(r.is_ok() && bytes[3] & 0x0c == 0x0c);
    kani::cover!(r.is_ok() && bytes[3] & 0x0a == 0x0a);
    kani::cover!(r.is_ok() && bytes[3] == 8 && bytes[10] != 0 && bytes[11] != 0);
    kani::cover!(r.is_err() && len == N && bytes[3] & 8 != 0);
}

/// One stored block of `plen` payload bytes, `plen` a constant. Every index
/// written is then a constant, the block's header byte stays the constant 1,
/// and the model checker drops the Huffman paths without unwinding them.
fn stored_round_trip(plen: usize) {
    const P: usize = 4;
    let payload: [u8; P] = kani::any();
    let nlen: u16 = kani::any();
    let size: u32 = kani::any();

    let mut file = [0u8; 10 + 5 + P + 8];
    file[0] = 0x1f;
    file[1] = 0x8b;
    file[2] = 8;
    file[3] = 0;
    let free: [u8; 6] = kani::any();
    let mut i = 0;
    while i < 6 {
        file[4 + i] = free[i];
        i += 1;
    }
    // BFINAL = 1, BTYPE = 00.
    file[10] = 1;
    file[11] = plen as u8;
    file[12] = 0;
    file[13] = nlen as u8;
    file[14] = (nlen >> 8) as u8;
    let mut i = 0;
    while i < plen {
        file[15 + i] = payload[i];
        i += 1;
    }
    let crc: [u8; 4] = kani::any();
    let s = size.to_le_bytes();
    let mut i = 0;
    while i < 4 {
        file[15 + plen + i] = crc[i];
        file[15 + plen + 4 + i] = s[i];
        i += 1;
    }
    let total = 10 + 5 + plen + 8;

    let mut dest = [MARK; P + 1];
    let dlen: usize = kani::any();
    kani::assume(dlen <= P + 1);
    let r = gunzip(&file[..total], &mut dest[..dlen]);

    let good = nlen == !(plen as u16) && size as usize == plen && dlen >= plen;
    if good {
        assert!(matches!(r, Ok(n) if n == plen));
        let mut k = 0;
        while k < P + 1 {
            assert!(dest[k] == if k < plen { payload[k] } else { MARK });
            k += 1;
        }
    } else {
        assert!(r.is_err());
    }
    kani::cover!(good);
}

// Bound: a gzip file with no optional header fields and one final stored
// block of 0, 1, 2, 3 or 4 payload bytes, each length in turn. The payload,
// the header's free bytes, NLEN, the CRC field, the trailer's size and the
// output buffer's length (0 to 5) are all free.
// Covers: the round trip for stored data. The file is accepted exactly when
// NLEN is the complement of LEN, the trailer's size is the payload's length
// and the buffer holds it. Then the buffer starts with the payload and the
// rest is untouched.
// Does not cover: payloads above 4 bytes, chains of blocks, Huffman blocks.
#[kani::proof]
#[kani::unwind(8)]
fn kani_inflate_gunzip_stored_round_trip() {
    stored_round_trip(0);
    stored_round_trip(1);
    stored_round_trip(2);
    stored_round_trip(3);
    stored_round_trip(4);
}

/// Two stored blocks of `a` and `b` payload bytes, both constants, the first
/// not final and the second final. The layout is constant, as above.
fn stored_pair_round_trip(a: usize, b: usize) {
    const P: usize = 2;
    let pa: [u8; P] = kani::any();
    let pb: [u8; P] = kani::any();
    let size: u32 = kani::any();
    let crc: [u8; 4] = kani::any();
    let s = size.to_le_bytes();

    let mut file = [0u8; 10 + 2 * (5 + P) + 8];
    file[0] = 0x1f;
    file[1] = 0x8b;
    file[2] = 8;
    // BFINAL = 0, BTYPE = 00, then LEN and its complement.
    file[10] = 0;
    file[11] = a as u8;
    file[13] = !(a as u8);
    file[14] = 0xff;
    if a > 0 {
        file[15] = pa[0];
    }
    if a > 1 {
        file[16] = pa[1];
    }
    let at = 15 + a;
    // BFINAL = 1, BTYPE = 00.
    file[at] = 1;
    file[at + 1] = b as u8;
    file[at + 3] = !(b as u8);
    file[at + 4] = 0xff;
    if b > 0 {
        file[at + 5] = pb[0];
    }
    if b > 1 {
        file[at + 6] = pb[1];
    }
    let end = at + 5 + b;
    file[end] = crc[0];
    file[end + 1] = crc[1];
    file[end + 2] = crc[2];
    file[end + 3] = crc[3];
    file[end + 4] = s[0];
    file[end + 5] = s[1];
    file[end + 6] = s[2];
    file[end + 7] = s[3];
    let total = end + 8;

    let mut dest = [MARK; 2 * P + 1];
    let dlen: usize = kani::any();
    kani::assume(dlen <= 2 * P + 1);
    let r = gunzip(&file[..total], &mut dest[..dlen]);

    let good = size as usize == a + b && dlen >= a + b;
    if good {
        assert!(matches!(r, Ok(n) if n == a + b));
        let mut k = 0;
        while k < 2 * P + 1 {
            let want = if k < a {
                pa[k]
            } else if k < a + b {
                pb[k - a]
            } else {
                MARK
            };
            assert!(dest[k] == want);
            k += 1;
        }
    } else {
        assert!(r.is_err());
    }
    kani::cover!(good);
}

// Bound: a gzip file with no optional header fields and two stored blocks,
// the first not final, of (a, b) payload bytes for (0, 0), (0, 2), (1, 1),
// (2, 0) and (2, 2). The payloads, the CRC field, the trailer's size and the
// output buffer's length (0 to 5) are free. LEN and NLEN are correct
// constants.
// Covers: the decoder carries its place in the input and in the output from
// one block to the next. The file is accepted exactly when the trailer's
// size is a + b and the buffer holds it. Then the buffer holds the first
// payload, then the second, and the rest is untouched.
// Does not cover: three blocks or more, payloads above 2 bytes, Huffman
// blocks.
#[kani::proof]
#[kani::unwind(8)]
fn kani_inflate_gunzip_stored_pair_round_trip() {
    stored_pair_round_trip(0, 0);
    stored_pair_round_trip(0, 2);
    stored_pair_round_trip(1, 1);
    stored_pair_round_trip(2, 0);
    stored_pair_round_trip(2, 2);
}
