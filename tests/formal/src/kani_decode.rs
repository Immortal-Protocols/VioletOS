//! Kani harnesses for runtime/open/decode.rs.
//!
//! decode.rs holds the fixed byte layouts the system calls read from and
//! write to app memory. The shipped file is included by path below, so the
//! proofs run over the code that ships.
//!
//! Guarantee G4 (docs/open-runtime-provable.md): for any bytes no panic, no
//! arithmetic overflow and no read out of bounds. Kani checks those three in
//! every harness here, on top of the asserts.
//!
//! The bound all decoder harnesses share: the input is any prefix (length 0
//! to 32) of 32 arbitrary bytes. No decoder reads past byte 24 and none but
//! `sigset` and `one_core` loops, so a longer slice takes the same path as a
//! 32-byte one. That last step is an argument from the code, not a proof.
//! `sigset` and `one_core` loop over the whole slice and have their own
//! smaller bounds, stated above them.
//!
//! Harnesses marked KNOWN FAILURE fail on the shipped decoder. The class
//! word after the mark says what kind each is (the list is in lib.rs).
//! - LINUX: the harness states what Linux does. decode.rs says at its top
//!   that sums and products wrap and that an absurd time is the app's own
//!   trouble, and its `timespec` says 12 bytes are enough. So these are the
//!   file's stated contract, not coding faults. They stay as a record of
//!   the difference.
//! - FAULT: the itimerval layout for AArch64 apps. No conversion is made
//!   on the way in (syscall.rs `itimer` reads 16 bytes, enter64.rs only
//!   lists the pointers). They stay until the code is fixed.
//! - LATENT: put_stat's block count, wrong only for a size no file has.

/// The shipped decoders (`runtime/open/decode.rs`).
#[path = "../../../runtime/open/decode.rs"]
pub mod decode;

use decode::{QueuedInfo, SigEvent};

const NS: u64 = 1_000_000_000;
const MAX: usize = 32;

/// Little-endian 32-bit word at byte `at`, read the plain way.
fn w32(b: &[u8; MAX], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// Little-endian 64-bit word at byte `at`, read the plain way.
fn w64(b: &[u8; MAX], at: usize) -> u64 {
    u64::from(w32(b, at)) | u64::from(w32(b, at + 4)) << 32
}

/// Any length from 0 to 32.
fn any_len() -> usize {
    let n: usize = kani::any();
    kani::assume(n <= MAX);
    n
}

// ---------------------------------------------------------------------------
// Plain words
// ---------------------------------------------------------------------------

/// u64le answers exactly when there are 8 bytes, with the first 8 bytes.
/// Bound: any prefix of 32 arbitrary bytes.
#[kani::proof]
fn kani_decode_u64le_total_and_exact() {
    let b: [u8; MAX] = kani::any();
    let n = any_len();
    let r = decode::u64le(&b[..n]);
    assert_eq!(r.is_some(), n >= 8);
    if let Some(v) = r {
        assert_eq!(v, w64(&b, 0));
    }
    kani::cover!(r.is_some());
    kani::cover!(r.is_none());
}

/// sigset is the first eight bytes, little-endian, absent bytes being zero.
/// Bytes past the eighth change nothing.
/// Bound: any prefix (0 to 12 bytes) of 12 arbitrary bytes. The callers pass
/// 4 or 8. Longer slices are not covered.
#[kani::proof]
#[kani::unwind(14)]
fn kani_decode_sigset_first_eight_bytes() {
    let b: [u8; 12] = kani::any();
    let n: usize = kani::any();
    kani::assume(n <= 12);
    let got = decode::sigset(&b[..n]);
    let mut want = 0u64;
    let mut k = 0;
    while k < 8 {
        if k < n {
            want |= u64::from(b[k]) << (8 * k);
        }
        k += 1;
    }
    assert_eq!(got, want);
    kani::cover!(n == 4);
    kani::cover!(n == 12 && got != 0);
}

// ---------------------------------------------------------------------------
// timespec
// ---------------------------------------------------------------------------

/// The 32-bit timespec: answers exactly when there are 8 bytes. The value is
/// the seconds (below zero counting as zero) times a second plus the
/// nanoseconds word, and that sum cannot wrap.
/// Bound: any prefix of 32 arbitrary bytes.
#[kani::proof]
fn kani_decode_timespec32_total_and_exact() {
    let b: [u8; MAX] = kani::any();
    let n = any_len();
    let r = decode::timespec(&b[..n], false);
    assert_eq!(r.is_some(), n >= 8);
    if let Some(v) = r {
        let sec = (w32(&b, 0) as i32).max(0) as u64;
        let want = sec.checked_mul(NS).and_then(|x| x.checked_add(u64::from(w32(&b, 4))));
        assert_eq!(Some(v), want);
    }
    kani::cover!(r.is_some());
    kani::cover!(r.is_none());
}

/// The time64 timespec as shipped: answers exactly when there are 12 bytes,
/// with the wrapping sum decode.rs documents. This pins what the code does;
/// the three harnesses after it state what it should do.
/// Bound: any prefix of 32 arbitrary bytes.
#[kani::proof]
fn kani_decode_timespec64_total_as_shipped() {
    let b: [u8; MAX] = kani::any();
    let n = any_len();
    let r = decode::timespec(&b[..n], true);
    assert_eq!(r.is_some(), n >= 12);
    if let Some(v) = r {
        let sec = (w64(&b, 0) as i64).max(0) as u64;
        assert_eq!(v, sec.wrapping_mul(NS).wrapping_add(u64::from(w32(&b, 8))));
    }
    kani::cover!(r.is_some());
    kani::cover!(r.is_none());
}

/// A timespec whose nanoseconds are a second or more is not a time: Linux
/// answers EINVAL. The correct decoder refuses it.
/// Bound: every 8-byte record of the 32-bit form.
// KNOWN FAILURE: LINUX: nanoseconds are not checked; sec 0, nsec 1,000,000,000 is accepted.
#[kani::proof]
fn kani_decode_timespec32_refuses_nanoseconds_of_a_second_or_more() {
    let b: [u8; MAX] = kani::any();
    let r = decode::timespec(&b[..8], false);
    if u64::from(w32(&b, 4)) >= NS {
        assert!(r.is_none());
    }
}

/// The time64 timespec is 16 bytes in both app ABIs (two 64-bit fields). A
/// record cut short of 16 bytes is not a whole record, so the correct decoder
/// refuses it. syscall.rs reads only 12 bytes of app memory for it, so the
/// last four may be unmapped where Linux answers EFAULT.
/// Bound: every prefix of 12 to 15 bytes of 32 arbitrary bytes.
// KNOWN FAILURE: LINUX: 12 bytes are accepted as a time64 timespec of 16.
#[kani::proof]
fn kani_decode_timespec64_wants_all_sixteen_bytes() {
    let b: [u8; MAX] = kani::any();
    let n = any_len();
    kani::assume(n >= 12 && n < 16);
    assert!(decode::timespec(&b[..n], true).is_none());
}

/// An AArch64 app's nanoseconds are a 64-bit field. Whatever is accepted has
/// that whole field below a second, so the high word is zero.
/// The assume holds the low word below a second, so this harness fails only
/// for the high word and not for the unchecked low word above.
/// Bound: every 16-byte record.
// KNOWN FAILURE: LINUX: bytes 12..16 are never read; nsec 0x1_0000_0000 decodes as 0.
#[kani::proof]
fn kani_decode_timespec64_reads_the_high_word_of_nanoseconds() {
    let b: [u8; MAX] = kani::any();
    kani::assume(u64::from(w32(&b, 8)) < NS);
    let r = decode::timespec(&b[..16], true);
    if r.is_some() {
        assert!(w64(&b, 8) < NS);
    }
}

/// A time the 64 bits of nanoseconds cannot hold is refused, and every other
/// time is exact: no accepted time is silently smaller than the app's.
/// Bound: every 16-byte record of the time64 form.
// KNOWN FAILURE: LINUX: the product wraps; sec 18,446,744,074 decodes as about 0.29 s.
#[kani::proof]
fn kani_decode_timespec64_does_not_wrap() {
    let b: [u8; MAX] = kani::any();
    let r = decode::timespec(&b[..16], true);
    let sec = (w64(&b, 0) as i64).max(0) as u64;
    let want = sec.checked_mul(NS).and_then(|x| x.checked_add(u64::from(w32(&b, 8))));
    assert_eq!(r, want);
}

/// put_timespec with time64 writes 16 bytes, the last four zero, with
/// nanoseconds below a second, and timespec accepts what it wrote.
/// Bound: none on `ns`.
#[kani::proof]
fn kani_decode_put_timespec64_layout() {
    let ns: u64 = kani::any();
    let (b, n) = decode::put_timespec(ns, true);
    assert_eq!(n, 16);
    assert!(u32::from_le_bytes([b[8], b[9], b[10], b[11]]) < NS as u32);
    assert_eq!(b[12..16], [0u8; 4]);
    assert!(decode::timespec(&b[..n], true).is_some());
}

/// decode(encode(ns)) == ns for the time64 timespec.
/// Bound: ns below 2^40 (about 18 minutes). Over every u64 the solver
/// passed 4 GiB, and below 2^52 it ran past two minutes. Larger times are
/// not covered here: tests/open_decode.rs tries them by enumeration.
#[kani::proof]
fn kani_decode_put_timespec64_round_trips() {
    let ns: u64 = kani::any();
    kani::assume(ns < 1 << 40);
    let (b, n) = decode::put_timespec(ns, true);
    assert_eq!(decode::timespec(&b[..n], true), Some(ns));
}

/// put_timespec in the 32-bit form writes 8 bytes with nanoseconds below a
/// second, leaves the rest zero, and timespec accepts what it wrote.
/// Bound: none on `ns`.
#[kani::proof]
fn kani_decode_put_timespec32_layout() {
    let ns: u64 = kani::any();
    let (b, n) = decode::put_timespec(ns, false);
    assert_eq!(n, 8);
    assert!(u32::from_le_bytes([b[4], b[5], b[6], b[7]]) < NS as u32);
    assert_eq!(b[8..16], [0u8; 8]);
    assert!(decode::timespec(&b[..n], false).is_some());
}

/// decode(encode(ns)) == ns for the 32-bit timespec.
/// Bound: ns below 2^40, as above. Seconds past 2038 are not covered here.
#[kani::proof]
fn kani_decode_put_timespec32_round_trips() {
    let ns: u64 = kani::any();
    kani::assume(ns < 1 << 40);
    let (b, n) = decode::put_timespec(ns, false);
    assert_eq!(decode::timespec(&b[..n], false), Some(ns));
}

// ---------------------------------------------------------------------------
// timeval
// ---------------------------------------------------------------------------

/// The 32-bit timeval: answers exactly when there are 8 bytes, and the sum
/// (fields below zero counting as zero) cannot wrap.
/// Bound: any prefix of 32 arbitrary bytes.
#[kani::proof]
fn kani_decode_timeval32_total_and_exact() {
    let b: [u8; MAX] = kani::any();
    let n = any_len();
    let r = decode::timeval(&b[..n], false);
    assert_eq!(r.is_some(), n >= 8);
    if let Some(v) = r {
        let sec = (w32(&b, 0) as i32).max(0) as u64;
        let usec = (w32(&b, 4) as i32).max(0) as u64;
        let want = sec.checked_mul(NS).and_then(|x| x.checked_add(usec.checked_mul(1000)?));
        assert_eq!(Some(v), want);
    }
    kani::cover!(r.is_some());
    kani::cover!(r.is_none());
}

/// The 64-bit timeval as shipped: answers exactly when there are 16 bytes,
/// with the wrapping sum decode.rs documents.
/// Bound: any prefix of 32 arbitrary bytes.
#[kani::proof]
fn kani_decode_timeval64_total_as_shipped() {
    let b: [u8; MAX] = kani::any();
    let n = any_len();
    let r = decode::timeval(&b[..n], true);
    assert_eq!(r.is_some(), n >= 16);
    if let Some(v) = r {
        let sec = (w64(&b, 0) as i64).max(0) as u64;
        let usec = (w64(&b, 8) as i64).max(0) as u64;
        assert_eq!(v, sec.wrapping_mul(NS).wrapping_add(usec.wrapping_mul(1000)));
    }
    kani::cover!(r.is_some());
    kani::cover!(r.is_none());
}

/// A 64-bit timeval the nanoseconds cannot hold is refused and every other
/// one is exact.
/// Bound: every 16-byte record.
// KNOWN FAILURE: LINUX: the products and the sum wrap; a huge SO_RCVTIMEO becomes a short one.
#[kani::proof]
fn kani_decode_timeval64_does_not_wrap() {
    let b: [u8; MAX] = kani::any();
    let r = decode::timeval(&b[..16], true);
    let sec = (w64(&b, 0) as i64).max(0) as u64;
    let usec = (w64(&b, 8) as i64).max(0) as u64;
    let want = sec.checked_mul(NS).and_then(|x| x.checked_add(usec.checked_mul(1000)?));
    assert_eq!(r, want);
}

/// A timeval whose microseconds are a second or more is refused (Linux
/// answers EDOM for SO_RCVTIMEO).
/// Bound: every 8-byte record of the 32-bit form.
// KNOWN FAILURE: LINUX: microseconds are not checked; usec 1,000,000 is accepted.
#[kani::proof]
fn kani_decode_timeval32_refuses_microseconds_of_a_second_or_more() {
    let b: [u8; MAX] = kani::any();
    let r = decode::timeval(&b[..8], false);
    if w32(&b, 4) as i32 >= 1_000_000 {
        assert!(r.is_none());
    }
}

/// put_timeval32 writes microseconds below a second, and timeval accepts
/// what it wrote.
/// Bound: none on `ns`.
#[kani::proof]
fn kani_decode_put_timeval32_layout() {
    let ns: u64 = kani::any();
    let b = decode::put_timeval32(ns);
    assert!(u32::from_le_bytes([b[4], b[5], b[6], b[7]]) < 1_000_000);
    assert!(decode::timeval(&b, false).is_some());
}

// The timeval and itimerval round trips (to the microsecond) are plain tests
// in tests/open_decode.rs. As Kani harnesses, even with times below 2^40 and
// 2^36, the solver passed 4 GiB.

// ---------------------------------------------------------------------------
// itimerval
// ---------------------------------------------------------------------------

/// itimerval as shipped (four 32-bit words): answers exactly when there are
/// 16 bytes, the unchecked `*` and `+` in it cannot overflow, and each time
/// is seconds plus microseconds capped at 999,999.
/// Bound: any prefix of 32 arbitrary bytes.
#[kani::proof]
fn kani_decode_itimerval_total_and_exact() {
    let b: [u8; MAX] = kani::any();
    let n = any_len();
    let r = decode::itimerval(&b[..n]);
    assert_eq!(r.is_some(), n >= 16);
    if let Some((every, first)) = r {
        let t = |at: usize| u64::from(w32(&b, at)) * NS + u64::from(w32(&b, at + 4).min(999_999)) * 1000;
        assert_eq!(every, t(0));
        assert_eq!(first, t(8));
        let most = u64::from(u32::MAX) * NS + 999_999_000;
        assert!(every <= most && first <= most);
    }
    kani::cover!(r.is_some());
    kani::cover!(r.is_none());
}

/// An AArch64 app's struct itimerval is 32 bytes: four 64-bit fields
/// (interval seconds, interval microseconds, value seconds, value
/// microseconds). runtime/arch does not convert it, so the decoder gets it as
/// the app wrote it. The correct decoder answers the app's two times.
/// The whole 32-byte record is passed, which is more than syscall.rs reads
/// (16 bytes); the decoder is wrong either way.
/// Bound: seconds up to u32::MAX and microseconds below a second, so the
/// right answer always fits and no other fault is mixed in.
// KNOWN FAILURE: FAULT: read as 4 x 32-bit; {1 s, 0 us, 5 s, 0 us} decodes as (1 s, 0), a disarm.
#[kani::proof]
fn kani_decode_itimerval_aarch64_layout() {
    let f: [u64; 4] = kani::any();
    kani::assume(f[0] <= u32::MAX as u64 && f[2] <= u32::MAX as u64);
    kani::assume(f[1] < 1_000_000 && f[3] < 1_000_000);
    let mut b = [0u8; 32];
    let mut k = 0;
    while k < 4 {
        b[k * 8..k * 8 + 8].copy_from_slice(&f[k].to_le_bytes());
        k += 1;
    }
    let r = decode::itimerval(&b);
    assert_eq!(r, Some((f[0] * NS + f[1] * 1000, f[2] * NS + f[3] * 1000)));
}

/// What getitimer and setitimer's old value write for an AArch64 app must be
/// the same 64-bit fields: seconds at byte 0, microseconds at byte 8 of the
/// interval. The encoder writes 16 bytes of 32-bit fields for every app.
/// Bound: interval and time left with seconds up to u32::MAX.
// KNOWN FAILURE: FAULT: bytes 8..16 hold the time left, not the interval's microseconds.
#[kani::proof]
fn kani_decode_put_itimerval_aarch64_layout() {
    let every: u64 = kani::any();
    let left: u64 = kani::any();
    kani::assume(every / NS <= u32::MAX as u64 && left / NS <= u32::MAX as u64);
    let b = decode::put_itimerval(every, left);
    let sec = u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
    let usec = u64::from_le_bytes([b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]]);
    assert_eq!(sec, every / NS);
    assert_eq!(usec, every % NS / 1000);
}

/// put_itimerval writes microseconds below a second in both timevals, so
/// itimerval's cap at 999,999 changes nothing, and itimerval accepts it.
/// Bound: none on the two times.
#[kani::proof]
fn kani_decode_put_itimerval_layout_32bit() {
    let every: u64 = kani::any();
    let left: u64 = kani::any();
    let b = decode::put_itimerval(every, left);
    assert!(u32::from_le_bytes([b[4], b[5], b[6], b[7]]) < 1_000_000);
    assert!(u32::from_le_bytes([b[12], b[13], b[14], b[15]]) < 1_000_000);
    assert!(decode::itimerval(&b).is_some());
}

// ---------------------------------------------------------------------------
// Records of words
// ---------------------------------------------------------------------------

/// queued_info answers exactly when there are 24 bytes, with words 2 to 5.
/// Bound: any prefix of 32 arbitrary bytes.
#[kani::proof]
fn kani_decode_queued_info_total_and_exact() {
    let b: [u8; MAX] = kani::any();
    let n = any_len();
    let r = decode::queued_info(&b[..n]);
    assert_eq!(r.is_some(), n >= 24);
    if let Some(q) = r {
        assert_eq!(q, QueuedInfo { code: w32(&b, 8) as i32, a: w32(&b, 12), b: w32(&b, 16), c: w32(&b, 20) });
    }
    kani::cover!(r.is_some());
    kani::cover!(r.is_none());
}

/// sigevent answers exactly when there are 16 bytes, with its four words.
/// Bound: any prefix of 32 arbitrary bytes.
#[kani::proof]
fn kani_decode_sigevent_total_and_exact() {
    let b: [u8; MAX] = kani::any();
    let n = any_len();
    let r = decode::sigevent(&b[..n]);
    assert_eq!(r.is_some(), n >= 16);
    if let Some(e) = r {
        assert_eq!(e, SigEvent { value: w32(&b, 0), signo: w32(&b, 4), notify: w32(&b, 8), tid: w32(&b, 12) });
    }
    kani::cover!(r.is_some());
    kani::cover!(r.is_none());
}

/// pollfd answers exactly when there are 6 bytes (the descriptor and the
/// events; the two bytes of revents are not read), with those two fields.
/// Bound: any prefix of 32 arbitrary bytes.
#[kani::proof]
fn kani_decode_pollfd_total_and_exact() {
    let b: [u8; MAX] = kani::any();
    let n = any_len();
    let r = decode::pollfd(&b[..n]);
    assert_eq!(r.is_some(), n >= 6);
    if let Some((fd, events)) = r {
        assert_eq!(fd, w32(&b, 0) as i32);
        assert_eq!(events, i16::from_le_bytes([b[4], b[5]]));
    }
    kani::cover!(r.is_some());
    kani::cover!(r.is_none());
}

/// epoll_event answers exactly when there are 16 bytes, with the mask and
/// the data at byte 8. Bytes 4..8 change nothing.
/// Bound: any prefix of 32 arbitrary bytes.
#[kani::proof]
fn kani_decode_epoll_event_total_and_exact() {
    let b: [u8; MAX] = kani::any();
    let n = any_len();
    let r = decode::epoll_event(&b[..n]);
    assert_eq!(r.is_some(), n >= 16);
    if let Some((mask, data)) = r {
        assert_eq!(mask, w32(&b, 0));
        assert_eq!(data, w64(&b, 8));
    }
    kani::cover!(r.is_some());
    kani::cover!(r.is_none());
}

/// present_rect answers exactly when there are 24 bytes, with the six words
/// in order.
/// Bound: any prefix of 32 arbitrary bytes.
#[kani::proof]
fn kani_decode_present_rect_total_and_exact() {
    let b: [u8; MAX] = kani::any();
    let n = any_len();
    let r = decode::present_rect(&b[..n]);
    assert_eq!(r.is_some(), n >= 24);
    if let Some(w) = r {
        assert_eq!(w, [w32(&b, 0), w32(&b, 4), w32(&b, 8), w32(&b, 12), w32(&b, 16), w32(&b, 20)]);
    }
    kani::cover!(r.is_some());
    kani::cover!(r.is_none());
}

/// audio_config answers exactly when there are 16 bytes, with the first
/// three words.
/// Bound: any prefix of 32 arbitrary bytes.
#[kani::proof]
fn kani_decode_audio_config_total_and_exact() {
    let b: [u8; MAX] = kani::any();
    let n = any_len();
    let r = decode::audio_config(&b[..n]);
    assert_eq!(r.is_some(), n >= 16);
    if let Some(c) = r {
        assert_eq!(c, (w32(&b, 0), w32(&b, 4), w32(&b, 8)));
    }
    kani::cover!(r.is_some());
    kani::cover!(r.is_none());
}

/// one_core names core c exactly when the first byte is the single bit c and
/// every other byte is zero. So the core is below 8, and no mask of two
/// cores, of none, or of a core past 7 gets an answer.
/// Bound: any prefix (0 to 8 bytes) of 8 arbitrary bytes. The one caller
/// passes 8. Longer masks are not covered.
#[kani::proof]
#[kani::unwind(10)]
fn kani_decode_one_core_exactly_one_bit() {
    let b: [u8; 8] = kani::any();
    let n: usize = kani::any();
    kani::assume(n <= 8);
    let r = decode::one_core(&b[..n]);
    let mut rest_zero = true;
    let mut k = 1;
    while k < n {
        rest_zero &= b[k] == 0;
        k += 1;
    }
    let one_bit = n > 0 && b[0].count_ones() == 1;
    assert_eq!(r.is_some(), one_bit && rest_zero);
    if let Some(c) = r {
        assert!(c < 8);
        assert_eq!(b[0], 1u8 << c);
    }
    kani::cover!(r == Some(7));
    kani::cover!(r.is_none() && n == 8);
}

// ---------------------------------------------------------------------------
// stat
// ---------------------------------------------------------------------------

/// put_stat never panics or overflows for any values, writes every field
/// where struct stat64 has it, and leaves every other byte zero.
/// Bound: none on the four values.
#[kani::proof]
#[kani::unwind(105)]
fn kani_decode_put_stat_layout() {
    let inode: u64 = kani::any();
    let mode: u32 = kani::any();
    let size: u64 = kani::any();
    let mtime: u32 = kani::any();
    let b = decode::put_stat(inode, mode, size, mtime);
    let mut want = [0u8; 104];
    want[0] = 1;
    want[12..16].copy_from_slice(&(inode as u32).to_le_bytes());
    want[16..20].copy_from_slice(&mode.to_le_bytes());
    want[20] = 1;
    want[48..56].copy_from_slice(&size.to_le_bytes());
    want[56..60].copy_from_slice(&4096u32.to_le_bytes());
    want[72..76].copy_from_slice(&mtime.to_le_bytes());
    want[80..84].copy_from_slice(&mtime.to_le_bytes());
    want[88..92].copy_from_slice(&mtime.to_le_bytes());
    want[96..104].copy_from_slice(&inode.to_le_bytes());
    // The block count is checked apart from the rest.
    let blocks = u64::from_le_bytes([b[64], b[65], b[66], b[67], b[68], b[69], b[70], b[71]]);
    want[64..72].copy_from_slice(&blocks.to_le_bytes());
    assert!(b == want);
    // Blocks of 512 bytes, rounded up, while the sum does not wrap.
    if size <= u64::MAX - 511 {
        assert!(blocks * 512 >= size && blocks * 512 - size < 512);
    }
}

/// The block count stat answers covers the file: a file of `size` bytes
/// never reports fewer 512-byte blocks than hold it.
/// Bound: none on `size`.
// KNOWN FAILURE: LATENT: size + 511 wraps; a size above u64::MAX - 511 reports 0 blocks.
#[kani::proof]
fn kani_decode_put_stat_blocks_cover_the_size() {
    let size: u64 = kani::any();
    let b = decode::put_stat(0, 0, size, 0);
    let blocks = u64::from_le_bytes([b[64], b[65], b[66], b[67], b[68], b[69], b[70], b[71]]);
    assert!(u128::from(blocks) * 512 >= u128::from(size));
}
