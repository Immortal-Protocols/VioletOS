//! Kani harnesses for runtime/open/inflate.rs (G4 of
//! docs/open-runtime-provable.md).
//!
//! What Kani covers here, and what it does not.
//!
//! `Out` has private fields and no constructor, so `inflate()` cannot be
//! called from outside its file. Every harness goes through one of the two
//! entries the runtime uses: `gunzip()`, which compares the length of the
//! trailer and reads no CRC-32, and `gunzip_checked()`, which is `gunzip()`
//! and then the CRC-32. Each property is stated of both, in two harnesses:
//! `kani_inflate_gunzip_...` is about `gunzip`, and
//! `kani_inflate_gunzip_checked_...` about `gunzip_checked`. Only the second
//! kind says anything of the CRC-32.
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

use crate::inflate::{gunzip, gunzip_checked, gzip_size};

/// One of the two entries, by a constant: the harness that calls says which.
fn unzip(checked: bool, data: &[u8], dest: &mut [u8]) -> Result<usize, &'static str> {
    if checked { gunzip_checked(data, dest) } else { gunzip(data, dest) }
}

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
// Covers: the refusal leaves the output buffer as it was, for `gunzip` and
// for `gunzip_checked`. The assume is the hypothesis of the property, it
// selects the inputs both must refuse.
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
    let r = gunzip_checked(&bytes[..len], &mut dest[..dlen]);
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
// nothing past it is written. (What `gunzip_checked` accepts also has the
// trailer's CRC-32: the covers show some of the 64 values do. The round trip
// harnesses below state it.)
// Does not cover: Huffman blocks (see the file comment), inputs above 24
// bytes, payload bytes outside the 64 values (the round trip harnesses below
// cover those).
fn stored_chain_safe(checked: bool) {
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
    let r = unzip(checked, data, &mut dest[..dlen]);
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
    // The proof is not vacuous: stored data is accepted, with one byte.
    // (Kani reports the covers of the other entry as unreachable, here and
    // in header_fields_safe.)
    kani::cover!(matches!(r, Ok(1)));
    if checked {
        // And with no byte. Where the CRC-32 is checked, the block and the
        // trailer cannot share bytes, so an accepted file with an optional
        // field, or with two blocks and a byte, is longer than 24 bytes (29
        // free bytes passed 4 GiB). Those are accepted in the round trip
        // harnesses below, which fix the layout:
        // kani_inflate_gunzip_checked_header_fields_round_trip and
        // kani_inflate_gunzip_checked_stored_pair_round_trip.
        kani::cover!(matches!(r, Ok(0)));
    } else {
        // `gunzip` reads no CRC-32, so the trailer can share bytes with the
        // block: it accepts with optional header fields, and with two blocks.
        kani::cover!(matches!(r, Ok(1)) && bytes[3] & 4 != 0);
        kani::cover!(matches!(r, Ok(0)) && bytes[3] & 2 != 0);
        kani::cover!(matches!(r, Ok(1)) && bytes[10] & 1 == 0);
    }
    // Error texts are not compared here: comparing strings is a loop of
    // their length, above the unwind bound. A refusal after a good first
    // stored block stands for the later checks.
    kani::cover!(r.is_err() && len >= 18 && bytes[3] == 0 && bytes[10] == 0 && bytes[11] == 1 && bytes[13] == 0xfe);
    kani::cover!(r.is_err() && len >= 18 && bytes[3] == 0 && bytes[10] == 1 && bytes[11] == 6 && bytes[13] == 0xf9 && bytes[14] == 0xff);
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_inflate_gunzip_stored_chain_safe() {
    stored_chain_safe(false);
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_inflate_gunzip_checked_stored_chain_safe() {
    stored_chain_safe(true);
}

/// Assume a zero byte in each listed window of three bytes.
macro_rules! zero_in_each_three {
    ($bytes:ident, $($i:literal)*) => { $( kani::assume($bytes[$i] == 0 || $bytes[$i + 1] == 0 || $bytes[$i + 2] == 0); )* };
}

// Bound: any slice of 0 to 24 bytes, an empty output buffer. All of FLAGS is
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
// Does not cover: Huffman blocks, inputs above 24 bytes, names or comments
// of 3 bytes or more (the plain tests have those), a non-empty output.
// A file `gunzip_checked` accepts is 23 bytes or more (the header, an empty
// stored block and the trailer, which cannot share bytes where the CRC-32
// is checked), so it accepts only an empty name or an empty comment here.
// The other fields and their combinations are accepted in
// kani_inflate_gunzip_checked_header_fields_round_trip below. `gunzip`
// reads no CRC-32 and accepts them here.
fn header_fields_safe(checked: bool) {
    const N: usize = 24;
    let bytes: [u8; N] = kani::any();
    no_huffman_from_10!(bytes, 10 11 12 13 14 15 16 17 18 19 20 21 22 23);
    zero_in_each_three!(bytes, 10 11 12 13 14 15 16 17 18 19 20 21);
    let len: usize = kani::any();
    kani::assume(len <= N);
    let data = &bytes[..len];
    let mut dest = [MARK; 1];
    let r = unzip(checked, data, &mut dest[..0]);
    if let Ok(n) = r {
        assert!(len >= 18);
        assert!(n == 0);
        assert!(gzip_size(data) == Some(0));
    }
    assert!(dest[0] == MARK);
    // Not vacuous: accepted with no field, with a name, with a comment,
    // and refused with a name.
    kani::cover!(r.is_ok() && bytes[3] & 0x1e == 0);
    kani::cover!(r.is_ok() && bytes[3] & 8 != 0);
    kani::cover!(r.is_ok() && bytes[3] & 16 != 0);
    kani::cover!(r.is_err() && len == N && bytes[3] & 8 != 0);
    if !checked {
        // `gunzip` alone: with a name and a comment, with a name beside each
        // other field, and with a name of two bytes.
        kani::cover!(r.is_ok() && bytes[3] & 0x18 == 0x18);
        kani::cover!(r.is_ok() && bytes[3] & 0x0c == 0x0c);
        kani::cover!(r.is_ok() && bytes[3] & 0x0a == 0x0a);
        kani::cover!(r.is_ok() && bytes[3] == 8 && bytes[10] != 0 && bytes[11] != 0);
    }
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_inflate_gunzip_header_fields_safe() {
    header_fields_safe(false);
}

#[kani::proof]
#[kani::unwind(4)]
fn kani_inflate_gunzip_checked_header_fields_safe() {
    header_fields_safe(true);
}

/// One bit of the CRC-32 of RFC 1952.
fn crc_bit(c: u32) -> u32 {
    if c & 1 != 0 { c >> 1 ^ 0xedb8_8320 } else { c >> 1 }
}

/// The CRC-32 of RFC 1952 of the first `n` bytes, a bit at a time and
/// written out, so it adds no loop of 8 to the unwind bound. The shipped
/// one goes four bits at a time through a table: this is the other form.
fn crc_spec(bytes: &[u8], n: usize) -> u32 {
    let mut c = !0u32;
    let mut i = 0;
    while i < n {
        c ^= bytes[i] as u32;
        c = crc_bit(crc_bit(crc_bit(crc_bit(crc_bit(crc_bit(crc_bit(crc_bit(c))))))));
        i += 1;
    }
    !c
}

/// One stored block of `plen` payload bytes, `plen` a constant. Every index
/// written is then a constant, the block's header byte stays the constant 1,
/// and the model checker drops the Huffman paths without unwinding them.
fn stored_round_trip(plen: usize, checked: bool) {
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
    let r = unzip(checked, &file[..total], &mut dest[..dlen]);

    let good = nlen == !(plen as u16) && size as usize == plen && dlen >= plen && (!checked || u32::from_le_bytes(crc) == crc_spec(&payload, plen));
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
// Covers: the round trip for stored data. `gunzip` accepts the file exactly
// when NLEN is the complement of LEN, the trailer's size is the payload's
// length and the buffer holds it, whatever the CRC field is.
// `gunzip_checked` accepts it exactly when those hold and the trailer's CRC
// field is the CRC-32 of the payload. Then the buffer starts with the
// payload and the rest is untouched. So the shipped CRC-32 is the standard
// one on every input of 0 to 4 bytes.
// Does not cover: payloads above 4 bytes, chains of blocks, Huffman blocks.
#[kani::proof]
#[kani::unwind(8)]
fn kani_inflate_gunzip_stored_round_trip() {
    stored_round_trip(0, false);
    stored_round_trip(1, false);
    stored_round_trip(2, false);
    stored_round_trip(3, false);
    stored_round_trip(4, false);
}

#[kani::proof]
#[kani::unwind(8)]
fn kani_inflate_gunzip_checked_stored_round_trip() {
    stored_round_trip(0, true);
    stored_round_trip(1, true);
    stored_round_trip(2, true);
    stored_round_trip(3, true);
    stored_round_trip(4, true);
}

/// A file whose FLAGS byte is the constant `flags`, with each optional field
/// those bits ask for, then one stored block of one byte. The layout is
/// constant, as above.
fn header_fields_round_trip(flags: u8, checked: bool) {
    let mut file = [0u8; 10 + 3 + 3 + 2 + 2 + 6 + 8];
    file[0] = 0x1f;
    file[1] = 0x8b;
    file[2] = 8;
    file[3] = flags;
    let mut at = 10;
    if flags & 4 != 0 {
        // FEXTRA: a length of 1, then one free byte.
        file[at] = 1;
        file[at + 2] = kani::any();
        at += 3;
    }
    if flags & 8 != 0 {
        // FNAME: two bytes, then the zero. Constants: with free bytes the
        // search for the zero can end anywhere, the body's place is no
        // longer a constant, and the Huffman paths are unwound.
        file[at] = b'n';
        file[at + 1] = 0xff;
        at += 3;
    }
    if flags & 16 != 0 {
        // FCOMMENT: one byte, then the zero.
        file[at] = b'c';
        at += 2;
    }
    if flags & 2 != 0 {
        // FHCRC: two free bytes, which the decoder skips.
        file[at] = kani::any();
        file[at + 1] = kani::any();
        at += 2;
    }
    // BFINAL = 1, BTYPE = 00, LEN = 1 and its complement, one free byte.
    let payload: [u8; 1] = kani::any();
    file[at] = 1;
    file[at + 1] = 1;
    file[at + 3] = 0xfe;
    file[at + 4] = 0xff;
    file[at + 5] = payload[0];
    let crc: [u8; 4] = kani::any();
    let size: u32 = kani::any();
    let s = size.to_le_bytes();
    let end = at + 6;
    file[end] = crc[0];
    file[end + 1] = crc[1];
    file[end + 2] = crc[2];
    file[end + 3] = crc[3];
    file[end + 4] = s[0];
    file[end + 5] = s[1];
    file[end + 6] = s[2];
    file[end + 7] = s[3];
    let total = end + 8;

    let mut dest = [MARK; 2];
    let dlen: usize = kani::any();
    kani::assume(dlen <= 2);
    let r = unzip(checked, &file[..total], &mut dest[..dlen]);

    let good = size == 1 && dlen >= 1 && (!checked || u32::from_le_bytes(crc) == crc_spec(&payload, 1));
    if good {
        assert!(matches!(r, Ok(1)));
        assert!(dest[0] == payload[0] && dest[1] == MARK);
    } else {
        assert!(r.is_err());
    }
    kani::cover!(good);
}

// Bound: a gzip file with each optional header field alone, a name with a
// comment, a name with each other field, all four fields, and a reserved
// FLAGS bit: FEXTRA of one byte, a name of two bytes, a comment of one, the
// two bytes of FHCRC, then one final stored block of one byte. The byte of
// FEXTRA, the bytes of FHCRC, the payload, the CRC field, the trailer's size
// and the output buffer's length (0 to 2) are free. The name and the comment
// are constants.
// Covers: the body is found after every such header. `gunzip` accepts the
// file exactly when the trailer's size is 1 and the buffer holds it,
// whatever the CRC field is. `gunzip_checked` accepts it exactly when those
// hold and the trailer's CRC field is the CRC-32 of the payload. Then the
// buffer holds the payload and the rest is untouched.
// Does not cover: longer fields (the plain tests have those), Huffman
// blocks.
fn header_fields_round_trips(checked: bool) {
    header_fields_round_trip(0x04, checked);
    header_fields_round_trip(0x08, checked);
    header_fields_round_trip(0x10, checked);
    header_fields_round_trip(0x02, checked);
    header_fields_round_trip(0x18, checked);
    header_fields_round_trip(0x0c, checked);
    header_fields_round_trip(0x0a, checked);
    header_fields_round_trip(0x1e, checked);
    header_fields_round_trip(0xe0, checked);
}

#[kani::proof]
#[kani::unwind(8)]
fn kani_inflate_gunzip_header_fields_round_trip() {
    header_fields_round_trips(false);
}

#[kani::proof]
#[kani::unwind(8)]
fn kani_inflate_gunzip_checked_header_fields_round_trip() {
    header_fields_round_trips(true);
}

/// Two stored blocks of `a` and `b` payload bytes, both constants, the first
/// not final and the second final. The layout is constant, as above.
fn stored_pair_round_trip(a: usize, b: usize, checked: bool) {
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
    let r = unzip(checked, &file[..total], &mut dest[..dlen]);

    let both = [if a > 0 { pa[0] } else { pb[0] }, if a > 1 { pa[1] } else if a == 1 { pb[0] } else { pb[1] }, pb[0], pb[1]];
    let good = size as usize == a + b && dlen >= a + b && (!checked || u32::from_le_bytes(crc) == crc_spec(&both, a + b));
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
// one block to the next. `gunzip` accepts the file exactly when the
// trailer's size is a + b and the buffer holds it, whatever the CRC field
// is. `gunzip_checked` accepts it exactly when those hold and the trailer's
// CRC field is the CRC-32 of the first payload followed by the second. Then
// the buffer holds the first payload, then the second, and the rest is
// untouched.
// Does not cover: three blocks or more, payloads above 2 bytes, Huffman
// blocks.
fn stored_pair_round_trips(checked: bool) {
    stored_pair_round_trip(0, 0, checked);
    stored_pair_round_trip(0, 2, checked);
    stored_pair_round_trip(1, 1, checked);
    stored_pair_round_trip(2, 0, checked);
    stored_pair_round_trip(2, 2, checked);
}

#[kani::proof]
#[kani::unwind(8)]
fn kani_inflate_gunzip_stored_pair_round_trip() {
    stored_pair_round_trips(false);
}

#[kani::proof]
#[kani::unwind(8)]
fn kani_inflate_gunzip_checked_stored_pair_round_trip() {
    stored_pair_round_trips(true);
}
