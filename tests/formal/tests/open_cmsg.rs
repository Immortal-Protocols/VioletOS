//! Plain tests for the shipped runtime/open/cmsg.rs, for what the Kani
//! harnesses in src/kani_cmsg.rs cannot reach in their time limit.
//!
//! Kani proves the parser for every buffer up to 24 bytes, and for some
//! buffers of 32 and 40 bytes. The limit
//! of 253 descriptors (SCM_MAX_FD) needs about 1 KiB of control bytes, and
//! so do long runs of messages. These tests call the same shipped functions
//! at those sizes:
//! 1. The limit, at its edge, in one message and across messages.
//! 2. A round trip for every count from 0 to 253, both word sizes.
//! 3. The parser against a second decoder written here from the Linux
//!    layout, on every buffer built from an enumerated set of header values
//!    and on generated buffers up to about 1.2 KiB.
//!
//! These are enumerations and samples, not proofs for all inputs.

use violetos_formal::cmsg::{
    align_up, decode_rights, encode_rights, header_len, max_fds, EINVAL, EOPNOTSUPP, SCM_MAX_FD,
    SCM_RIGHTS, SOL_SOCKET,
};

const WORDS: [usize; 2] = [4, 8];

/// One control message with any header values, padded to the word.
fn message(word: usize, cmsg_len: u64, level: u32, kind: u32, payload: &[u8], pad: bool) -> Vec<u8> {
    let mut out = Vec::new();
    if word == 8 {
        out.extend_from_slice(&cmsg_len.to_le_bytes());
    } else {
        out.extend_from_slice(&(cmsg_len as u32).to_le_bytes());
    }
    out.extend_from_slice(&level.to_le_bytes());
    out.extend_from_slice(&kind.to_le_bytes());
    out.extend_from_slice(payload);
    while pad && out.len() % word != 0 {
        out.push(0xAA);
    }
    out
}

/// A second decoder, written from the layout of Linux `struct cmsghdr` and
/// not from the shipped code. It works in u128 so it has no overflow of its
/// own. It reads one field at a time and answers as the shipped parser
/// promises: EINVAL for a bad length or payload, EOPNOTSUPP for a message
/// that is not SOL_SOCKET / SCM_RIGHTS, the descriptors otherwise.
fn reference(word: usize, control: &[u8]) -> Result<Vec<i32>, i32> {
    let total = control.len() as u128;
    let hdr = word as u128 + 8;
    let field = |at: u128, width: usize| -> u128 {
        let mut value = 0u128;
        for i in 0..width {
            value |= (control[at as usize + i] as u128) << (8 * i);
        }
        value
    };
    let mut fds = Vec::new();
    let mut at = 0u128;
    while at + hdr <= total {
        let len = field(at, word);
        let level = field(at + word as u128, 4);
        let kind = field(at + word as u128 + 4, 4);
        if len < hdr || at + len > total {
            return Err(EINVAL);
        }
        if level != SOL_SOCKET as u128 || kind != SCM_RIGHTS as u128 {
            return Err(EOPNOTSUPP);
        }
        let bytes = len - hdr;
        if bytes % 4 != 0 || fds.len() as u128 + bytes / 4 > SCM_MAX_FD as u128 {
            return Err(EINVAL);
        }
        for k in 0..bytes / 4 {
            fds.push(field(at + hdr + 4 * k, 4) as u32 as i32);
        }
        let word = word as u128;
        at += (len + word - 1) / word * word;
    }
    Ok(fds)
}

fn numbered(count: usize) -> Vec<i32> {
    (0..count).map(|k| (k as i32).wrapping_mul(0x0101_0101) ^ if k % 3 == 0 { -1 } else { 0 }).collect()
}

#[test]
fn limit_of_253_descriptors_in_one_message() {
    for word in WORDS {
        let most = numbered(SCM_MAX_FD);
        assert_eq!(decode_rights(word, &encode_rights(word, &most)), Ok(most));
        // One more is refused, with no descriptors returned.
        let over = numbered(SCM_MAX_FD + 1);
        assert_eq!(decode_rights(word, &encode_rights(word, &over)), Err(EINVAL));
    }
}

#[test]
fn limit_of_253_descriptors_across_messages() {
    for word in WORDS {
        for first in [1usize, 2, 126, 127, 200, 252] {
            let a = numbered(first);
            let b = numbered(SCM_MAX_FD - first);
            let mut control = encode_rights(word, &a);
            control.extend_from_slice(&encode_rights(word, &b));
            let mut joined = a.clone();
            joined.extend_from_slice(&b);
            assert_eq!(decode_rights(word, &control), Ok(joined));

            // The same with one more descriptor in the second message.
            let b = numbered(SCM_MAX_FD - first + 1);
            let mut control = encode_rights(word, &a);
            control.extend_from_slice(&encode_rights(word, &b));
            assert_eq!(decode_rights(word, &control), Err(EINVAL));
        }
        // 254 messages of one descriptor each: the limit counts descriptors
        // over the whole buffer, not per message.
        let mut control = Vec::new();
        for k in 0..SCM_MAX_FD {
            control.extend_from_slice(&encode_rights(word, &[k as i32]));
        }
        assert_eq!(decode_rights(word, &control).map(|fds| fds.len()), Ok(SCM_MAX_FD));
        control.extend_from_slice(&encode_rights(word, &[7]));
        assert_eq!(decode_rights(word, &control), Err(EINVAL));
    }
}

#[test]
fn round_trip_for_every_count_up_to_the_limit() {
    for word in WORDS {
        let hdr = header_len(word);
        for count in 0..=SCM_MAX_FD {
            let fds = numbered(count);
            let encoded = encode_rights(word, &fds);
            if count == 0 {
                assert!(encoded.is_empty());
            } else {
                assert_eq!(encoded.len(), align_up(hdr + 4 * count, word));
                // Padding is zero.
                assert!(encoded[hdr + 4 * count..].iter().all(|&b| b == 0));
                // Without its padding the message decodes the same.
                assert_eq!(decode_rights(word, &encoded[..hdr + 4 * count]), Ok(fds.clone()));
                // The encoding fits a buffer that max_fds says holds it.
                assert!(max_fds(word, hdr + 4 * count) == count);
            }
            assert_eq!(decode_rights(word, &encoded), Ok(fds.clone()));
            assert_eq!(reference(word, &encoded), Ok(fds));
        }
    }
}

#[test]
fn length_field_with_high_bits_is_refused() {
    // A 64-bit length whose low 32 bits look valid. On this 64-bit host the
    // parser sees the whole value and refuses it.
    let control = message(8, (1u64 << 32) | 20, SOL_SOCKET, SCM_RIGHTS, &[1, 0, 0, 0], true);
    assert_eq!(decode_rights(8, &control), Err(EINVAL));
    for huge in [u64::MAX, u64::MAX - 7, 1u64 << 63, u32::MAX as u64] {
        for word in WORDS {
            let control = message(word, huge, SOL_SOCKET, SCM_RIGHTS, &[1, 0, 0, 0], true);
            assert_eq!(decode_rights(word, &control), Err(EINVAL));
        }
    }
}

#[test]
fn enumerated_headers_agree_with_the_reference() {
    // Every buffer of two messages where each header field takes each value
    // of a small set around the edges, cut at every length.
    let payloads: [&[u8]; 4] = [&[], &[9, 0, 0, 0], &[1, 2, 3, 4, 5, 6, 7, 0x80], &[1, 2, 3]];
    let mut cases = 0u64;
    for word in WORDS {
        let hdr = header_len(word) as u64;
        for payload in payloads {
            let honest = hdr + payload.len() as u64;
            let lens = [0, 1, hdr - 1, hdr, hdr + 1, honest, honest + 1, honest + 4, honest + 8, u32::MAX as u64];
            for len1 in lens {
                for (level, kind) in [(1u32, 1u32), (0, 1), (1, 0), (1, 2), (u32::MAX, 1)] {
                    let first = message(word, len1, level, kind, payload, true);
                    for len2 in [0, hdr - 1, hdr, hdr + 4, hdr + 5, hdr + 8] {
                        for kind2 in [1u32, 2] {
                            let mut control = first.clone();
                            control.extend_from_slice(&message(word, len2, 1, kind2, &[3, 0, 0, 0], true));
                            for cut in 0..=control.len() {
                                let got = decode_rights(word, &control[..cut]);
                                assert_eq!(got, reference(word, &control[..cut]), "word {word} bytes {:?}", &control[..cut]);
                                cases += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    assert!(cases > 50_000);
}

/// A small fixed generator, so the test is the same on every run.
struct Gen(u64);
impl Gen {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

#[test]
fn generated_buffers_agree_with_the_reference() {
    let mut gen = Gen(0x9E37_79B9_7F4A_7C15);
    let (mut accepted, mut einval, mut eopnotsupp) = (0u32, 0u32, 0u32);
    for round in 0..60_000u32 {
        let word = WORDS[(round % 2) as usize];
        let hdr = header_len(word) as u64;
        let mut control = Vec::new();
        for _ in 0..1 + gen.below(6) {
            // Mostly well formed messages, so long buffers get past the
            // first header; one field in a while is broken.
            let count = match gen.below(8) {
                0 => gen.below(260),
                1 => 0,
                _ => gen.below(60),
            } as usize;
            let mut payload: Vec<u8> = (0..count * 4).map(|_| gen.next() as u8).collect();
            if gen.below(40) == 0 {
                payload.truncate(payload.len().saturating_sub(1 + gen.below(3) as usize));
            }
            let mut len = hdr + payload.len() as u64;
            match gen.below(40) {
                0 => len = gen.below(hdr),
                1 => len += 1 + gen.below(9),
                2 => len = gen.next(),
                _ => {}
            }
            let level = if gen.below(60) == 0 { gen.next() as u32 } else { SOL_SOCKET };
            let kind = if gen.below(60) == 0 { gen.next() as u32 } else { SCM_RIGHTS };
            control.extend_from_slice(&message(word, len, level, kind, &payload, gen.below(10) != 0));
        }
        if gen.below(6) == 0 {
            let cut = gen.below(control.len() as u64 + 1) as usize;
            control.truncate(cut);
        }
        let got = decode_rights(word, &control);
        assert_eq!(got, reference(word, &control), "round {round} word {word}");
        match got {
            Ok(fds) => {
                assert!(fds.len() <= SCM_MAX_FD && fds.len() <= max_fds(word, control.len()));
                accepted += 1;
            }
            Err(EINVAL) => einval += 1,
            Err(EOPNOTSUPP) => eopnotsupp += 1,
            Err(other) => panic!("unexpected errno {other}"),
        }
    }
    // The generator reaches all three answers in number.
    assert!(accepted > 5_000 && einval > 5_000 && eopnotsupp > 1_000, "{accepted} {einval} {eopnotsupp}");
}
