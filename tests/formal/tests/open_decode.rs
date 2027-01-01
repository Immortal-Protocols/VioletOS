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
//! After the round trips come the differences from Linux that decode.rs
//! keeps on purpose. Each test states what the shipped code answers, with
//! the concrete case of its harness in src/kani_decode.rs, and passes.
//!
//! The two tests at the end marked KNOWN FAILURE are the concrete
//! counterexamples of the two failing harnesses in src/kani_decode.rs. Each
//! asserts the answer its harness wants and panics on the shipped code. The
//! class word after each mark is explained at the top of that file.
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

// ---------------------------------------------------------------------------
// Differences from Linux kept on purpose. decode.rs says at its top that sums
// and products wrap and that a time an app made absurd stays the app's own
// trouble. Each test states the shipped answer exactly.
// ---------------------------------------------------------------------------

/// 18,446,744,074 s is the first whole second whose nanoseconds pass 2^64.
const WRAPS: u64 = 18_446_744_074;

/// Linux answers EINVAL. Here the nanoseconds are added as written.
#[test]
fn timespec32_takes_a_whole_second_of_nanoseconds_as_written() {
    assert_eq!(decode::timespec(&le([0, 1_000_000_000])[..8], false), Some(NS));
    assert_eq!(decode::timespec(&le([3, 1_000_000_001])[..8], false), Some(4 * NS + 1));
    assert_eq!(decode::timespec(&le([0, u32::MAX])[..8], false), Some(u64::from(u32::MAX)));
}

/// Linux reads 16 bytes. Here 12 are enough, and they are the same time as
/// the whole record.
#[test]
fn timespec64_twelve_bytes_are_enough() {
    assert_eq!(decode::timespec(&[0u8; 12], true), Some(0));
    let b = le([3, 0, 500, 0xdead_beef]);
    for n in 12..=16 {
        assert_eq!(decode::timespec(&b[..n], true), Some(3 * NS + 500), "{n} bytes");
    }
    assert_eq!(decode::timespec(&b[..11], true), None);
}

/// Linux answers EINVAL for an AArch64 app. Here bytes 12..16 are never
/// read, so nanoseconds of 2^32 are nanoseconds of 0.
#[test]
fn timespec64_ignores_the_high_word_of_nanoseconds() {
    assert_eq!(decode::timespec(&le([0, 0, 0, 1])[..16], true), Some(0));
    assert_eq!(decode::timespec(&le([2, 0, 7, u32::MAX])[..16], true), Some(2 * NS + 7));
}

/// Linux clamps. Here the result is the wrapping sum: the app's own time
/// while it fits 64 bits of nanoseconds, and that time modulo 2^64 past it.
#[test]
fn timespec64_is_the_wrapping_sum() {
    let at = |sec: u64, nsec: u32| {
        let mut b = [0u8; 16];
        b[..8].copy_from_slice(&sec.to_le_bytes());
        b[8..12].copy_from_slice(&nsec.to_le_bytes());
        decode::timespec(&b, true)
    };
    // The last second that fits is exact, to the last nanosecond that fits.
    assert_eq!(at(WRAPS - 1, 0), Some((WRAPS - 1) * NS));
    assert_eq!(at(WRAPS - 1, 709_551_615), Some(u64::MAX));
    // One nanosecond more wraps to 0, and the next whole second to 290,448,384 ns.
    assert_eq!(at(WRAPS - 1, 709_551_616), Some(0));
    assert_eq!(at(WRAPS, 0), Some(290_448_384));
    for (sec, nsec) in [(WRAPS, 5), (i64::MAX as u64, u32::MAX), (1 << 40, 999_999_999)] {
        let sum = u128::from(sec) * u128::from(NS) + u128::from(nsec);
        assert_eq!(at(sec, nsec), Some(sum as u64), "{sec} s {nsec} ns");
    }
}

/// Linux clamps a socket timeout. Here the result is the wrapping sum.
#[test]
fn timeval64_is_the_wrapping_sum() {
    let at = |sec: u64, usec: u64| {
        let mut b = [0u8; 16];
        b[..8].copy_from_slice(&sec.to_le_bytes());
        b[8..].copy_from_slice(&usec.to_le_bytes());
        decode::timeval(&b, true)
    };
    assert_eq!(at(WRAPS - 1, 0), Some((WRAPS - 1) * NS));
    assert_eq!(at(WRAPS - 1, 709_551), Some((WRAPS - 1) * NS + 709_551_000));
    assert_eq!(at(WRAPS, 0), Some(290_448_384));
    for (sec, usec) in [(WRAPS, 5), (i64::MAX as u64, i64::MAX as u64), (1 << 40, 999_999), (0, 1 << 62)] {
        let sum = u128::from(sec) * u128::from(NS) + u128::from(usec) * 1000;
        assert_eq!(at(sec, usec), Some(sum as u64), "{sec} s {usec} us");
    }
}

/// Linux answers EDOM for a socket timeout. Here the microseconds are added
/// as written.
#[test]
fn timeval32_takes_a_whole_second_of_microseconds_as_written() {
    assert_eq!(decode::timeval(&le([0, 1_000_000])[..8], false), Some(NS));
    assert_eq!(decode::timeval(&le([3, 1_000_001])[..8], false), Some(4 * NS + 1000));
    assert_eq!(decode::timeval(&le([0, i32::MAX as u32])[..8], false), Some(i32::MAX as u64 * 1000));
}

// ---------------------------------------------------------------------------
// stat
// ---------------------------------------------------------------------------

/// The 512-byte blocks stat answers hold the file, with less than a block to
/// spare, up to the largest size. The count used to wrap to 0 there.
#[test]
fn put_stat_blocks_cover_the_largest_size() {
    let edges = [0u64, 1, 511, 512, 513, 1 << 32, u64::MAX - 512, u64::MAX - 511, u64::MAX - 510, u64::MAX - 1, u64::MAX];
    for size in edges.into_iter().chain(values().take(100_000)) {
        let b = decode::put_stat(0, 0, size, 0);
        let held = u128::from(u64::from_le_bytes(b[64..72].try_into().unwrap())) * 512;
        assert!(held >= u128::from(size) && held - u128::from(size) < 512, "{size}");
    }
    assert_eq!(decode::put_stat(0, 0, u64::MAX, 0)[64..72], (1u64 << 55).to_le_bytes());
}

// ---------------------------------------------------------------------------
// itimerval of an AArch64 app: no decoder exists. No app reaches these two:
// runtime/arch/enter64.rs answers an AArch64 app's getitimer and setitimer
// ENOSYS (tests/integration/scenarios/abi.rs pins that).
// ---------------------------------------------------------------------------

// KNOWN FAILURE: GAP: no AArch64 itimerval decoder exists; an AArch64 {1 s, 0 us, 5 s, 0 us} decodes as (1 s, 0). enter64.rs answers that app's setitimer ENOSYS, so none is reached.
#[test]
#[should_panic]
fn itimerval_reads_the_aarch64_record() {
    // Four 64-bit fields: interval 1 s, first expiry in 5 s.
    let b = le([1, 0, 0, 0, 5, 0, 0, 0]);
    assert_eq!(decode::itimerval(&b), Some((NS, 5 * NS)));
}

// KNOWN FAILURE: GAP: no AArch64 itimerval encoder exists; bytes 8..16 hold the time left, not the interval's microseconds. enter64.rs answers that app's getitimer ENOSYS, so none is reached.
#[test]
#[should_panic]
fn put_itimerval_writes_the_aarch64_record() {
    let b = decode::put_itimerval(NS + 500_000_000, 5 * NS);
    assert_eq!(b[..8], 1u64.to_le_bytes());
    assert_eq!(b[8..16], 500_000u64.to_le_bytes());
}

/// What the two marked cases above come back with: the AArch32 record, which
/// is the only one the decoder has.
#[test]
fn itimerval_is_the_aarch32_record_only() {
    assert_eq!(decode::itimerval(&le([1, 0, 0, 0, 5, 0, 0, 0])), Some((NS, 0)));
    let b = decode::put_itimerval(NS + 500_000_000, 5 * NS);
    assert_eq!(b, le([1, 500_000, 5, 0])[..16]);
}
