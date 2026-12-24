//! select and pselect6, served as a poll: the three sets of descriptors a
//! program gives, its time limit, and the sets it gets back. No kernel calls,
//! so tests/abi_host.rs runs this on the host.
use alloc::vec::Vec;

/// What poll calls the sets for reading, writing and exceptions: POLLIN, POLLOUT, POLLPRI.
const ASKED: [i16; 3] = [1, 4, 2];
/// The poll bits that put a descriptor in each set of the answer: also POLLERR
/// and POLLHUP for reading, POLLERR for writing, and POLLNVAL (closed while
/// the call waited) for all.
const ANSWER: [u32; 3] = [0x39, 0x2c, 0x22];

/// The bytes of a set for descriptors below `n`: whole longs of the app.
pub fn bytes(n: usize, wide: bool) -> usize {
    let long = if wide { 8 } else { 4 };
    n.div_ceil(long * 8) * long
}
/// The descriptors below `n` in the sets, each with the poll events they ask for.
pub fn asked(sets: &[Vec<u8>; 3], n: usize) -> Vec<(i32, i16)> {
    let of = |fd: usize| (0..3).filter(|&k| sets[k].get(fd / 8).is_some_and(|b| b >> (fd % 8) & 1 != 0)).fold(0, |e, k| e | ASKED[k]);
    (0..n).map(|fd| (fd as i32, of(fd))).filter(|f| f.1 != 0).collect()
}
/// The sets of `len` bytes for the poll bits of each descriptor asked for, and
/// how many bits are set in them. With no poll bits: empty sets, for a time-out.
pub fn answer(asked: &[(i32, i16)], ready: &[u32], len: usize) -> ([Vec<u8>; 3], i32) {
    let (mut sets, mut n) = ([(); 3].map(|_| alloc::vec![0u8; len]), 0);
    for (&(fd, events), &bits) in asked.iter().zip(ready) {
        for k in (0..3).filter(|&k| events & ASKED[k] != 0 && bits & ANSWER[k] != 0) {
            if let Some(b) = sets[k].get_mut(fd as usize / 8) {
                *b |= 1 << (fd % 8);
                n += 1;
            }
        }
    }
    (sets, n)
}
/// A time limit in ns: seconds and nanoseconds, or microseconds (`micro`),
/// which may be more than a second's. None for one Linux refuses (EINVAL).
pub fn limit(sec: i64, part: i64, micro: bool) -> Option<u64> {
    let (sec, ns) = if micro { (sec.checked_add(part / 1_000_000)?, part % 1_000_000 * 1000) } else { (sec, part) };
    let (sec, ns) = (u64::try_from(sec).ok()?, u64::try_from(ns).ok().filter(|&ns| ns < 1_000_000_000)?);
    Some(sec.saturating_mul(1_000_000_000).saturating_add(ns))
}
