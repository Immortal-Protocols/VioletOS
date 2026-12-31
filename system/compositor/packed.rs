//! Pictures of ink, kept with their runs of nothing and of whole ink folded, and unfolded once when they are first drawn.
//! The fold is made at compile time, so the picture's own file stays the only source and is not in the service itself.
use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicU8, Ordering::{Acquire, Relaxed, Release}};

/// A byte below 0x80: so many bytes and one more follow, as they are. From 0x80: two runs of the same byte, 0x00 or (0x40) 0xff, one longer than its low six bits.
const RUN: usize = 64;
const KEPT: usize = 128;

const fn run(raw: &[u8], at: usize) -> usize {
    if raw[at] != 0 && raw[at] != 255 { return 0; }
    let mut n = 1;
    while n < RUN && at + n < raw.len() && raw[at + n] == raw[at] { n += 1; }
    if n > 1 { n } else { 0 }
}

/// How long `raw` is, folded.
pub const fn folded(raw: &[u8]) -> usize { fold::<0>(raw).1 }

const fn fold<const M: usize>(raw: &[u8]) -> ([u8; M], usize) {
    let (mut out, mut n, mut at) = ([0; M], 0, 0);
    while at < raw.len() {
        let same = run(raw, at);
        if same > 0 {
            if M > 0 { out[n] = 0x80 | raw[at] & 0x40 | (same - 1) as u8; }
            n += 1;
            at += same;
            continue;
        }
        let (head, from) = (n, at);
        n += 1;
        while at < raw.len() && at - from < KEPT && run(raw, at) == 0 {
            if M > 0 { out[n] = raw[at]; }
            n += 1;
            at += 1;
        }
        if M > 0 { out[head] = (at - from - 1) as u8; }
    }
    (out, n)
}

/// `N` bytes, folded into `M`.
pub struct Packed<const N: usize, const M: usize> {
    folded: &'static [u8; M],
    whole: &'static Whole<N>,
}

/// Where a picture is unfolded: 0 not yet, 1 somebody is at it, 2 it is there.
pub struct Whole<const N: usize>(UnsafeCell<[u8; N]>, AtomicU8);
// SAFETY: only who takes it from 0 to 1 writes it, and nobody reads it before 2.
unsafe impl<const N: usize> Sync for Whole<N> {}
impl<const N: usize> Whole<N> {
    pub const fn new() -> Self { Self(UnsafeCell::new([0; N]), AtomicU8::new(0)) }
}

/// `raw` folded into `M` bytes (`folded(raw)`).
pub const fn pack<const M: usize>(raw: &[u8]) -> [u8; M] {
    let (out, n) = fold::<M>(raw);
    assert!(n == M);
    out
}

impl<const N: usize, const M: usize> Packed<N, M> {
    pub const fn new(folded: &'static [u8; M], whole: &'static Whole<N>) -> Self { Self { folded, whole } }

    /// The picture. (Display draws on more than one core: whoever comes while another unfolds it waits those few microseconds.)
    pub fn get(&self) -> &'static [u8; N] {
        let Whole(bytes, state) = self.whole;
        if state.load(Acquire) != 2 {
            if state.compare_exchange(0, 1, Acquire, Relaxed).is_ok() {
                // SAFETY: from 0 to 1 only once, so nobody else writes, and the others wait for 2.
                unfold(self.folded, unsafe { &mut *bytes.get() });
                state.store(2, Release);
            }
            while state.load(Acquire) != 2 { core::hint::spin_loop(); }
        }
        // SAFETY: it is never written again.
        unsafe { &*bytes.get() }
    }
}

fn unfold(mut from: &[u8], mut to: &mut [u8]) {
    while let Some((&head, rest)) = from.split_first() {
        let n = if head < 0x80 { head as usize + 1 } else { (head & 0x3f) as usize + 1 };
        let (here, on) = to.split_at_mut(n);
        if head < 0x80 {
            here.copy_from_slice(&rest[..n]);
            from = &rest[n..];
        } else {
            here.fill(if head & 0x40 != 0 { 255 } else { 0 });
            from = rest;
        }
        to = on;
    }
}

/// A picture's file, folded: `packed!("file")` is a `&'static [u8; its length]`.
macro_rules! packed {
    ($file:literal) => {{
        const RAW: &[u8] = include_bytes!($file);
        static FOLDED: [u8; packed::folded(RAW)] = packed::pack(RAW);
        static WHOLE: packed::Whole<{ RAW.len() }> = packed::Whole::new();
        packed::Packed::new(&FOLDED, &WHOLE).get()
    }};
}
pub(crate) use packed;

#[cfg(test)]
mod tests {
    use super::super::packed::{self, packed};

    #[test]
    fn it_comes_out_as_it_went_in() {
        // from many threads at once, as Display's cores may
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    assert!(packed!("faceplate-band.alpha") == include_bytes!("faceplate-band.alpha"));
                    assert!(packed!("lock-tip.alpha") == include_bytes!("lock-tip.alpha"));
                });
            }
        });
        // runs and kept bytes at, below and above the longest a head can say
        for n in [1, 2, 63, 64, 65, 127, 128, 129, 300] {
            for byte in [0u8, 7, 255] {
                let mut raw = vec![9u8; 3];
                raw.extend((0..n).map(|_| byte));
                raw.extend([0, 9, 255]);
                let (out, len) = super::fold::<1024>(&raw);
                let mut back = vec![1u8; raw.len()];
                super::unfold(&out[..len], &mut back);
                assert_eq!(back, raw);
            }
        }
    }
}
