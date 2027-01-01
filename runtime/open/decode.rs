//! The fixed-layout records an app hands the system calls (syscall.rs,
//! sockets.rs), decoded from bytes the caller has already read, and the
//! records written back, as bytes for the caller to write. Nothing here
//! touches app memory, the runtime or the clock, so the host tests it (the
//! tests below) and a short or odd record is None, never a panic.
//! Records whose layout differs between the app ABIs (sigaction, stack_t,
//! msghdr, iovec) are in ../arch/compat.rs; socket addresses in sockaddr.rs;
//! control messages in cmsg.rs.
//!
//! Sums and products wrap, as they do in the shipped build (it has no
//! overflow checks): a time an app made absurd stays the app's own trouble.

const NS: u64 = 1_000_000_000;

/// Little-endian 32-bit word `k` of `b`.
#[inline]
fn word(b: &[u8], k: usize) -> Option<u32> {
    let at = k.checked_mul(4)?;
    Some(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

/// The first 8 bytes of `b`, little-endian: a 64-bit word of an AArch64
/// app, a signal set, an eventfd's addend.
#[inline]
pub fn u64le(b: &[u8]) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(..8)?.try_into().ok()?))
}

/// A signal set of 4 bytes (the old calls) or 8, little-endian. Bytes past
/// the eighth are not part of it.
#[inline]
pub fn sigset(b: &[u8]) -> u64 {
    b.iter().rev().fold(0u64, |v, x| v << 8 | u64::from(*x))
}

/// struct timespec as nanoseconds: 32-bit seconds and nanoseconds (8 bytes),
/// or with `time64` 64-bit seconds and the low word of the nanoseconds (12
/// bytes are enough). Seconds before zero count as zero.
#[inline]
pub fn timespec(b: &[u8], time64: bool) -> Option<u64> {
    let (sec, nsec) = if time64 {
        (i64::from_le_bytes(b.get(..8)?.try_into().ok()?), word(b, 2)?)
    } else {
        (i64::from(word(b, 0)? as i32), word(b, 1)?)
    };
    Some((sec.max(0) as u64).wrapping_mul(NS).wrapping_add(u64::from(nsec)))
}

/// struct timespec for `ns`: the bytes and how many of them to write (8, or
/// 16 with `time64`).
#[inline]
pub fn put_timespec(ns: u64, time64: bool) -> ([u8; 16], usize) {
    let (sec, nsec) = (ns / NS, (ns % NS) as u32);
    let mut b = [0u8; 16];
    if time64 {
        b[..8].copy_from_slice(&(sec as i64).to_le_bytes());
        b[8..12].copy_from_slice(&nsec.to_le_bytes());
        (b, 16)
    } else {
        b[..4].copy_from_slice(&(sec as i32).to_le_bytes());
        b[4..8].copy_from_slice(&nsec.to_le_bytes());
        (b, 8)
    }
}

/// struct timeval as nanoseconds: two 32-bit fields (8 bytes), or with
/// `time64` two 64-bit ones (16). A field below zero counts as zero.
#[inline]
pub fn timeval(b: &[u8], time64: bool) -> Option<u64> {
    let (sec, usec) = if time64 {
        (i64::from_le_bytes(b.get(..8)?.try_into().ok()?), i64::from_le_bytes(b.get(8..16)?.try_into().ok()?))
    } else {
        (i64::from(word(b, 0)? as i32), i64::from(word(b, 1)? as i32))
    };
    Some((sec.max(0) as u64).wrapping_mul(NS).wrapping_add((usec.max(0) as u64).wrapping_mul(1000)))
}

/// struct timeval with 32-bit fields for `ns`.
#[inline]
pub fn put_timeval32(ns: u64) -> [u8; 8] {
    let mut b = [0u8; 8];
    b[..4].copy_from_slice(&((ns / NS) as u32).to_le_bytes());
    b[4..].copy_from_slice(&(((ns % NS) / 1000) as u32).to_le_bytes());
    b
}

/// struct itimerval of an AArch32 app (two 32-bit timevals, 16 bytes): the
/// interval and the time until the first expiry, in nanoseconds.
/// Microseconds past 999,999 count as 999,999. An AArch64 app's record
/// (four 64-bit fields) never comes here: ../arch/enter64.rs answers its
/// getitimer and setitimer ENOSYS.
#[inline]
pub fn itimerval(b: &[u8]) -> Option<(u64, u64)> {
    let w = |k: usize| word(b, k).map(u64::from);
    Some((w(0)? * NS + w(1)?.min(999_999) * 1000, w(2)? * NS + w(3)?.min(999_999) * 1000))
}

/// struct itimerval of an AArch32 app for an interval and a time left, in
/// nanoseconds.
#[inline]
pub fn put_itimerval(every: u64, left: u64) -> [u8; 16] {
    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&put_timeval32(every));
    b[8..].copy_from_slice(&put_timeval32(left));
    b
}

/// What rt_sigqueueinfo takes from the app's siginfo (24 bytes of it): its
/// code and the three words after it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct QueuedInfo {
    pub code: i32,
    pub a: u32,
    pub b: u32,
    pub c: u32,
}

#[inline]
pub fn queued_info(b: &[u8]) -> Option<QueuedInfo> {
    Some(QueuedInfo { code: word(b, 2)? as i32, a: word(b, 3)?, b: word(b, 4)?, c: word(b, 5)? })
}

/// struct sigevent's first 16 bytes, as timer_create reads them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SigEvent {
    pub value: u32,
    pub signo: u32,
    pub notify: u32,
    pub tid: u32,
}

#[inline]
pub fn sigevent(b: &[u8]) -> Option<SigEvent> {
    Some(SigEvent { value: word(b, 0)?, signo: word(b, 1)?, notify: word(b, 2)?, tid: word(b, 3)? })
}

/// struct pollfd (8 bytes): the descriptor and the events asked for.
#[inline]
pub fn pollfd(b: &[u8]) -> Option<(i32, i16)> {
    Some((word(b, 0)? as i32, i16::from_le_bytes(b.get(4..6)?.try_into().ok()?)))
}

/// struct epoll_event (16 bytes in both app ABIs): the mask, and the data
/// at byte 8.
#[inline]
pub fn epoll_event(b: &[u8]) -> Option<(u32, u64)> {
    Some((word(b, 0)?, u64::from_le_bytes(b.get(8..16)?.try_into().ok()?)))
}

/// The six words that open a write to /dev/violet/screen (abi.rs
/// PresentRect, in its order): x, y, width, height, buffer index, flags.
#[inline]
pub fn present_rect(b: &[u8]) -> Option<[u32; 6]> {
    Some([word(b, 0)?, word(b, 1)?, word(b, 2)?, word(b, 3)?, word(b, 4)?, word(b, 5)?])
}

/// AUDIO_IOC_CONFIG's record (16 bytes): rate, channels, format.
#[inline]
pub fn audio_config(b: &[u8]) -> Option<(u32, u32, u32)> {
    if b.len() < 16 {
        return None;
    }
    Some((word(b, 0)?, word(b, 1)?, word(b, 2)?))
}

/// The one core a CPU mask names: its first byte a single bit and the rest
/// zero. None for no core, several, or one above core 7.
#[inline]
pub fn one_core(mask: &[u8]) -> Option<u32> {
    let (first, rest) = mask.split_first()?;
    if !first.is_power_of_two() || rest.iter().any(|b| *b != 0) {
        return None;
    }
    Some(first.trailing_zeros())
}

/// struct stat64 as the stat calls answer it: one link, 4 KiB blocks, the
/// three times all `mtime`. The count of 512-byte blocks is rounded up and
/// does not wrap, so it covers any size.
#[inline]
pub fn put_stat(inode: u64, mode: u32, size: u64, mtime: u32) -> [u8; 104] {
    let mut b = [0u8; 104];
    b[..8].copy_from_slice(&1u64.to_le_bytes());
    b[12..16].copy_from_slice(&(inode as u32).to_le_bytes());
    b[16..20].copy_from_slice(&mode.to_le_bytes());
    b[20..24].copy_from_slice(&1u32.to_le_bytes());
    b[48..56].copy_from_slice(&size.to_le_bytes());
    b[56..60].copy_from_slice(&4096u32.to_le_bytes());
    b[64..72].copy_from_slice(&(size / 512 + u64::from(size % 512 != 0)).to_le_bytes());
    for at in [72usize, 80, 88] {
        b[at..at + 4].copy_from_slice(&mtime.to_le_bytes());
    }
    b[96..104].copy_from_slice(&inode.to_le_bytes());
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `words` as little-endian bytes.
    fn le<const N: usize>(words: [u32; N]) -> [u8; 64] {
        let mut b = [0u8; 64];
        for (k, w) in words.iter().enumerate() {
            b[k * 4..k * 4 + 4].copy_from_slice(&w.to_le_bytes());
        }
        b
    }

    /// Every length short of `need` is None for `f`.
    fn short<T>(need: usize, f: impl Fn(&[u8]) -> Option<T>) {
        let b = [0xa5u8; 64];
        for n in 0..need {
            assert!(f(&b[..n]).is_none(), "{n} bytes of {need}");
        }
        assert!(f(&b[..need]).is_some());
    }

    #[test]
    fn u64le_reads_eight_bytes() {
        assert_eq!(u64le(&0x0102_0304_0506_0708u64.to_le_bytes()), Some(0x0102_0304_0506_0708));
        assert_eq!(u64le(&[0xff; 9]), Some(u64::MAX));
        short(8, u64le);
    }

    #[test]
    fn sigset_is_little_endian_at_either_size() {
        assert_eq!(sigset(&[]), 0);
        assert_eq!(sigset(&[0x04, 0, 0, 0x80]), 0x8000_0004);
        assert_eq!(sigset(&0x8000_0000_0001_0002u64.to_le_bytes()), 0x8000_0000_0001_0002);
        assert_eq!(sigset(&[0xff; 8]), u64::MAX);
        // More than eight bytes: the first eight are the set.
        assert_eq!(sigset(&[1, 2, 2, 2, 2, 2, 2, 2, 9]), 0x0202_0202_0202_0201);
    }

    #[test]
    fn timespec_in_both_forms() {
        let b = le([3, 500]);
        assert_eq!(timespec(&b[..8], false), Some(3 * NS + 500));
        let b = le([3, 0, 500]);
        assert_eq!(timespec(&b[..12], true), Some(3 * NS + 500));
        // Longer than read is fine: the rest is not looked at.
        assert_eq!(timespec(&b, true), Some(3 * NS + 500));
        short(8, |b| timespec(b, false));
        short(12, |b| timespec(b, true));
    }

    #[test]
    fn timespec_extremes() {
        // Before zero is zero seconds; the nanoseconds still count.
        assert_eq!(timespec(&le([u32::MAX, 7])[..8], false), Some(7));
        assert_eq!(timespec(&le([0, 0x8000_0000, 7])[..12], true), Some(7));
        // Nanoseconds are not checked against a second.
        assert_eq!(timespec(&le([0, u32::MAX])[..8], false), Some(u64::from(u32::MAX)));
        assert_eq!(timespec(&le([0x7fff_ffff, u32::MAX])[..8], false), Some(0x7fff_ffff * NS + u64::from(u32::MAX)));
        // The largest 64-bit second wraps and does not panic.
        let wrapped = (i64::MAX as u64).wrapping_mul(NS).wrapping_add(u64::from(u32::MAX));
        assert_eq!(timespec(&le([u32::MAX, 0x7fff_ffff, u32::MAX])[..12], true), Some(wrapped));
    }

    #[test]
    fn put_timespec_in_both_forms() {
        let (b, n) = put_timespec(3 * NS + 500, false);
        assert_eq!((n, &b[..8]), (8, &le([3, 500])[..8]));
        assert_eq!(timespec(&b[..n], false), Some(3 * NS + 500));
        let (b, n) = put_timespec(3 * NS + 500, true);
        assert_eq!((n, &b[..]), (16, &le([3, 0, 500, 0])[..16]));
        assert_eq!(timespec(&b[..n], true), Some(3 * NS + 500));
        // Past what 32-bit seconds hold: the low word, as before.
        let (b, n) = put_timespec(u64::MAX, false);
        assert_eq!(&b[..n], &le([(u64::MAX / NS) as u32, (u64::MAX % NS) as u32])[..8]);
        let (b, n) = put_timespec(u64::MAX, true);
        assert_eq!(timespec(&b[..n], true), Some(u64::MAX));
        assert_eq!(put_timespec(0, true), ([0; 16], 16));
    }

    #[test]
    fn timeval_in_both_forms() {
        assert_eq!(timeval(&le([2, 250_000])[..8], false), Some(2 * NS + 250_000_000));
        assert_eq!(timeval(&le([2, 0, 250_000, 0])[..16], true), Some(2 * NS + 250_000_000));
        short(8, |b| timeval(b, false));
        short(16, |b| timeval(b, true));
        // Fields below zero are zero.
        assert_eq!(timeval(&le([u32::MAX, u32::MAX])[..8], false), Some(0));
        assert_eq!(timeval(&[0xff; 16], true), Some(0));
        assert_eq!(timeval(&le([u32::MAX, 5])[..8], false), Some(5000));
        // The largest fields wrap and do not panic.
        let b = le([u32::MAX, 0x7fff_ffff, u32::MAX, 0x7fff_ffff]);
        let wrapped = (i64::MAX as u64).wrapping_mul(NS).wrapping_add((i64::MAX as u64).wrapping_mul(1000));
        assert_eq!(timeval(&b[..16], true), Some(wrapped));
        assert_eq!(timeval(&le([0x7fff_ffff, 0x7fff_ffff])[..8], false), Some(0x7fff_ffff * NS + 0x7fff_ffff * 1000));
    }

    #[test]
    fn put_timeval32_and_itimerval() {
        assert_eq!(put_timeval32(2 * NS + 250_000_999), le([2, 250_000])[..8]);
        assert_eq!(put_timeval32(0), [0; 8]);
        assert_eq!(put_timeval32(u64::MAX), le([(u64::MAX / NS) as u32, ((u64::MAX % NS) / 1000) as u32])[..8]);
        let b = put_itimerval(NS, 2 * NS + 3000);
        assert_eq!(b, le([1, 0, 2, 3])[..16]);
        assert_eq!(itimerval(&b), Some((NS, 2 * NS + 3000)));
        assert_eq!(put_itimerval(u64::MAX, 0)[8..], [0; 8]);
    }

    #[test]
    fn itimerval_reads_two_timevals() {
        assert_eq!(itimerval(&le([1, 2, 3, 4])[..16]), Some((NS + 2000, 3 * NS + 4000)));
        short(16, itimerval);
        // Microseconds stop at 999,999; seconds are taken whole.
        let max = u64::from(u32::MAX) * NS + 999_999_000;
        assert_eq!(itimerval(&[0xff; 16]), Some((max, max)));
        assert_eq!(itimerval(&[0; 16]), Some((0, 0)));
    }

    #[test]
    fn queued_info_takes_words_two_to_five() {
        let b = le([9, 8, 0xffff_fffe, 11, 12, 13]);
        assert_eq!(queued_info(&b[..24]), Some(QueuedInfo { code: -2, a: 11, b: 12, c: 13 }));
        short(24, queued_info);
        assert_eq!(queued_info(&[0xff; 24]), Some(QueuedInfo { code: -1, a: u32::MAX, b: u32::MAX, c: u32::MAX }));
    }

    #[test]
    fn sigevent_takes_four_words() {
        assert_eq!(sigevent(&le([7, 14, 4, 99])[..16]), Some(SigEvent { value: 7, signo: 14, notify: 4, tid: 99 }));
        short(16, sigevent);
        assert_eq!(sigevent(&[0xff; 16]), Some(SigEvent { value: u32::MAX, signo: u32::MAX, notify: u32::MAX, tid: u32::MAX }));
    }

    #[test]
    fn pollfd_takes_fd_and_events() {
        let mut b = [0u8; 8];
        b[..4].copy_from_slice(&5i32.to_le_bytes());
        b[4..6].copy_from_slice(&0x0041i16.to_le_bytes());
        b[6..].copy_from_slice(&[0xee; 2]); // revents: not read
        assert_eq!(pollfd(&b), Some((5, 0x41)));
        short(6, pollfd);
        assert_eq!(pollfd(&[0xff; 8]), Some((-1, -1)));
        assert_eq!(pollfd(&le([0x8000_0000, 0x8000])[..8]), Some((i32::MIN, i16::MIN)));
    }

    #[test]
    fn epoll_event_skips_the_padding() {
        let b = le([0x8000_0001, 0xdead_beef, 0x1122_3344, 0x5566_7788]);
        assert_eq!(epoll_event(&b[..16]), Some((0x8000_0001, 0x5566_7788_1122_3344)));
        short(16, epoll_event);
        assert_eq!(epoll_event(&[0xff; 16]), Some((u32::MAX, u64::MAX)));
    }

    #[test]
    fn present_rect_takes_six_words() {
        assert_eq!(present_rect(&le([1, 2, 3, 4, 5, 6])[..24]), Some([1, 2, 3, 4, 5, 6]));
        assert_eq!(present_rect(&le([1, 2, 3, 4, 5, 6])), Some([1, 2, 3, 4, 5, 6]));
        short(24, present_rect);
        assert_eq!(present_rect(&[0xff; 24]), Some([u32::MAX; 6]));
    }

    #[test]
    fn audio_config_takes_three_words_of_sixteen_bytes() {
        assert_eq!(audio_config(&le([48000, 2, 1, 0xffff_ffff])[..16]), Some((48000, 2, 1)));
        short(16, audio_config);
        assert_eq!(audio_config(&[0xff; 16]), Some((u32::MAX, u32::MAX, u32::MAX)));
    }

    #[test]
    fn one_core_wants_exactly_one() {
        assert_eq!(one_core(&[0x04, 0, 0, 0, 0, 0, 0, 0]), Some(2));
        assert_eq!(one_core(&[0x80, 0, 0, 0, 0, 0, 0, 0]), Some(7));
        assert_eq!(one_core(&[0x01]), Some(0));
        assert_eq!(one_core(&[]), None);
        assert_eq!(one_core(&[0; 8]), None);
        assert_eq!(one_core(&[0x06, 0, 0, 0, 0, 0, 0, 0]), None);
        assert_eq!(one_core(&[0x04, 0, 0, 0, 0, 0, 0, 1]), None);
        assert_eq!(one_core(&[0, 1, 0, 0, 0, 0, 0, 0]), None);
        assert_eq!(one_core(&[0xff; 8]), None);
    }

    #[test]
    fn put_stat_lays_out_stat64() {
        let b = put_stat(0x1_0000_0007, 0o100644, 1025, 0x6000_0000);
        assert_eq!(b[..8], 1u64.to_le_bytes());
        assert_eq!(b[8..12], [0; 4]);
        assert_eq!(b[12..16], 7u32.to_le_bytes());
        assert_eq!(b[16..20], 0o100644u32.to_le_bytes());
        assert_eq!(b[20..24], 1u32.to_le_bytes());
        assert_eq!(b[24..48], [0; 24]);
        assert_eq!(b[48..56], 1025u64.to_le_bytes());
        assert_eq!(b[56..60], 4096u32.to_le_bytes());
        assert_eq!(b[64..72], 3u64.to_le_bytes());
        for at in [72, 80, 88] {
            assert_eq!(b[at..at + 4], 0x6000_0000u32.to_le_bytes());
            assert_eq!(b[at + 4..at + 8], [0; 4]);
        }
        assert_eq!(b[96..104], 0x1_0000_0007u64.to_le_bytes());
        // An empty file has no blocks, and one byte has one.
        assert_eq!(put_stat(0, 0, 0, 0)[64..72], [0; 8]);
        assert_eq!(put_stat(0, 0, 1, 0)[64..72], 1u64.to_le_bytes());
        assert_eq!(put_stat(0, 0, 512, 0)[64..72], 1u64.to_le_bytes());
        // The largest sizes are covered too: the count does not wrap.
        let b = put_stat(u64::MAX, u32::MAX, u64::MAX, u32::MAX);
        assert_eq!(b[48..56], [0xff; 8]);
        assert_eq!(b[64..72], (1u64 << 55).to_le_bytes());
        assert_eq!(put_stat(0, 0, u64::MAX - 511, 0)[64..72], ((1u64 << 55) - 1).to_le_bytes());
        assert_eq!(put_stat(0, 0, u64::MAX - 510, 0)[64..72], (1u64 << 55).to_le_bytes());
    }
}
