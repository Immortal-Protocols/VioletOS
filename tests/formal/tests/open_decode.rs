//! Plain tests over the shipped runtime/open/decode.rs: the round trips of
//! its encoders through its decoders.
//!
//! The round trips are here because each needs the 64-bit identity
//! (ns / NS) * NS + ns % NS == ns, which Kani finishes only for small times:
//! src/kani_decode.rs proves the two timespec round trips below 2^40 ns, and
//! the solver passed 4 GiB on the rest. They are enumerated, not exhaustive:
//! every value within three of each edge below, and four million values from
//! a fixed generator. Kani proves the layouts the encoders write and the
//! decoders read (kani_decode_put_*_layout and kani_decode_*_total_*).
//!
//! The tests at the end marked KNOWN FAILURE are the concrete counterexamples
//! of the failing harnesses in src/kani_decode.rs. Each asserts the answer
//! its harness wants and panics on the shipped code. The class word after
//! each mark is explained at the top of src/kani_decode.rs: for LINUX the
//! wanted answer is Linux's, and decode.rs documents its own as intended.
//!
//! The file is included by path, so its own unit tests run here too.

#[path = "../../../runtime/open/decode.rs"]
mod decode;

const NS: u64 = 1_000_000_000;

/// The values tried: around every edge, then a fixed pseudo-random run.
fn values() -> impl Iterator<Item = u64> {
    let edges = [
        0u64,
        1000,
        999_999_000,
        NS,
        (i32::MAX as u64) * NS,
        (i32::MAX as u64 + 1) * NS,
        (u32::MAX as u64) * NS,
        (u32::MAX as u64 + 1) * NS,
        u64::MAX / NS * NS,
        u64::MAX,
        1 << 32,
        1 << 63,
    ];
    let near = edges.into_iter().flat_map(|e| (0..7u64).map(move |d| e.wrapping_add(d).wrapping_sub(3)));
    let mut x = 0x9e37_79b9_7f4a_7c15u64;
    let random = (0..4_000_000u32).map(move |k| {
        // splitmix64, then a shift so that small and large times both occur.
        x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = x;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (z ^ (z >> 31)) >> (k % 64)
    });
    near.chain(random)
}

#[test]
fn put_timespec64_round_trips() {
    for ns in values() {
        let (b, n) = decode::put_timespec(ns, true);
        assert_eq!(n, 16);
        assert_eq!(decode::timespec(&b[..n], true), Some(ns), "{ns}");
    }
}

/// While the seconds fit the signed 32-bit field (to the year 2038).
#[test]
fn put_timespec32_round_trips_to_2038() {
    let mut tried = 0u32;
    for ns in values().filter(|ns| ns / NS <= i32::MAX as u64) {
        let (b, n) = decode::put_timespec(ns, false);
        assert_eq!(n, 8);
        assert_eq!(decode::timespec(&b[..n], false), Some(ns), "{ns}");
        tried += 1;
    }
    assert!(tried > 1_000_000);
}

/// Past 2038 the 32-bit form does not hold the time. This pins what comes
/// back: the seconds' low 32 bits, read as signed, below zero counting as 0.
#[test]
fn put_timespec32_past_2038_is_the_low_word() {
    for ns in values().filter(|ns| ns / NS > i32::MAX as u64) {
        let (b, n) = decode::put_timespec(ns, false);
        let sec = ((ns / NS) as u32 as i32).max(0) as u64;
        assert_eq!(decode::timespec(&b[..n], false), Some(sec * NS + ns % NS), "{ns}");
    }
}

/// To the microsecond, while the seconds fit the signed 32-bit field.
#[test]
fn put_timeval32_round_trips_to_2038() {
    for ns in values().filter(|ns| ns / NS <= i32::MAX as u64) {
        assert_eq!(decode::timeval(&decode::put_timeval32(ns), false), Some(ns - ns % 1000), "{ns}");
    }
}

/// To the microsecond, while the seconds fit the unsigned 32-bit field that
/// itimerval reads.
#[test]
fn put_itimerval_round_trips() {
    let fits = |ns: &u64| ns / NS <= u32::MAX as u64;
    let lefts: Vec<u64> = values().filter(fits).take(4096).collect();
    for (k, every) in values().filter(fits).enumerate() {
        let left = lefts[k % lefts.len()];
        let b = decode::put_itimerval(every, left);
        assert_eq!(decode::itimerval(&b), Some((every - every % 1000, left - left % 1000)), "{every} {left}");
    }
}

/// `words` as little-endian bytes.
fn le<const N: usize>(words: [u32; N]) -> [u8; 32] {
    let mut b = [0u8; 32];
    for (k, w) in words.iter().enumerate() {
        b[k * 4..k * 4 + 4].copy_from_slice(&w.to_le_bytes());
    }
    b
}

// KNOWN FAILURE: LINUX: nanoseconds are not checked; sec 0, nsec 1,000,000,000 is accepted.
#[test]
#[should_panic]
fn timespec32_refuses_a_whole_second_of_nanoseconds() {
    assert_eq!(decode::timespec(&le([0, 1_000_000_000])[..8], false), None);
}

// KNOWN FAILURE: LINUX: 12 bytes are accepted as a time64 timespec of 16.
#[test]
#[should_panic]
fn timespec64_refuses_twelve_bytes() {
    assert_eq!(decode::timespec(&[0u8; 12], true), None);
}

// KNOWN FAILURE: LINUX: bytes 12..16 are never read; nsec 0x1_0000_0000 decodes as 0.
#[test]
#[should_panic]
fn timespec64_refuses_nanoseconds_of_two_to_the_32() {
    assert_eq!(decode::timespec(&le([0, 0, 0, 1])[..16], true), None);
}

// KNOWN FAILURE: LINUX: the product wraps; sec 18,446,744,074 decodes as 290,448,384 ns.
#[test]
#[should_panic]
fn timespec64_refuses_seconds_that_wrap() {
    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&18_446_744_074u64.to_le_bytes());
    assert_eq!(decode::timespec(&b, true), None);
}

// KNOWN FAILURE: LINUX: the product wraps; a timeval of 18,446,744,074 s decodes as 290,448,384 ns.
#[test]
#[should_panic]
fn timeval64_refuses_seconds_that_wrap() {
    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&18_446_744_074u64.to_le_bytes());
    assert_eq!(decode::timeval(&b, true), None);
}

// KNOWN FAILURE: LINUX: microseconds are not checked; usec 1,000,000 is accepted.
#[test]
#[should_panic]
fn timeval32_refuses_a_whole_second_of_microseconds() {
    assert_eq!(decode::timeval(&le([0, 1_000_000])[..8], false), None);
}

// KNOWN FAILURE: FAULT: read as 4 x 32-bit; an AArch64 {1 s, 0 us, 5 s, 0 us} decodes as (1 s, 0), a disarm.
#[test]
#[should_panic]
fn itimerval_reads_the_aarch64_record() {
    // Four 64-bit fields: interval 1 s, first expiry in 5 s.
    let b = le([1, 0, 0, 0, 5, 0, 0, 0]);
    assert_eq!(decode::itimerval(&b), Some((NS, 5 * NS)));
}

// KNOWN FAILURE: FAULT: bytes 8..16 hold the time left, not the interval's microseconds.
#[test]
#[should_panic]
fn put_itimerval_writes_the_aarch64_record() {
    let b = decode::put_itimerval(NS + 500_000_000, 5 * NS);
    assert_eq!(b[..8], 1u64.to_le_bytes());
    assert_eq!(b[8..16], 500_000u64.to_le_bytes());
}

// KNOWN FAILURE: LATENT: size + 511 wraps; a size of u64::MAX reports 0 blocks.
#[test]
#[should_panic]
fn put_stat_blocks_cover_the_largest_size() {
    let b = decode::put_stat(0, 0, u64::MAX, 0);
    let blocks = u64::from_le_bytes(b[64..72].try_into().unwrap());
    assert!(u128::from(blocks) * 512 >= u128::from(u64::MAX));
}

/// The values the failing cases above come back with, pinned so the
/// counterexamples in the report are the shipped code's real answers.
#[test]
fn known_failures_answer_as_reported() {
    assert_eq!(decode::timespec(&le([0, 1_000_000_000])[..8], false), Some(NS));
    assert_eq!(decode::timespec(&[0u8; 12], true), Some(0));
    assert_eq!(decode::timespec(&le([0, 0, 0, 1])[..16], true), Some(0));
    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&18_446_744_074u64.to_le_bytes());
    assert_eq!(decode::timespec(&b, true), Some(290_448_384));
    assert_eq!(decode::timeval(&b, true), Some(290_448_384));
    assert_eq!(decode::timeval(&le([0, 1_000_000])[..8], false), Some(NS));
    assert_eq!(decode::itimerval(&le([1, 0, 0, 0, 5, 0, 0, 0])), Some((NS, 0)));
    let b = decode::put_itimerval(NS + 500_000_000, 5 * NS);
    assert_eq!(b, le([1, 500_000, 5, 0])[..16]);
    assert_eq!(decode::put_stat(0, 0, u64::MAX, 0)[64..72], [0u8; 8]);
}
