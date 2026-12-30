// Private phone-voice trial. Keep up to four 16 KiB through 4 MiB
// blocks of each size for reuse. Never share allocations across processes.
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};
const N: usize = 9;
static FREE: [[AtomicPtr<u8>; 4]; N] =
    [const { [const { AtomicPtr::new(std::ptr::null_mut()) }; 4] }; N];
pub static REUSED: AtomicUsize = AtomicUsize::new(0);
pub static MISSED: AtomicUsize = AtomicUsize::new(0);
fn class(l: Layout) -> Option<(usize, Layout)> {
    if l.size() < 16384 || l.size() > 4194304 || l.align() > 64 {
        return None;
    }
    let n = l.size().next_power_of_two();
    Some((
        n.ilog2() as usize - 14,
        Layout::from_size_align(n, 64).ok()?,
    ))
}
struct Scratch;
#[global_allocator]
static ALLOC: Scratch = Scratch;
// Only cache live System allocations with the exact same rounded layout.
// A successful remove transfers sole ownership, as does a successful insert.
unsafe impl GlobalAlloc for Scratch {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let Some((i, r)) = class(l) else {
            return System.alloc(l);
        };
        for f in &FREE[i] {
            let p = f.swap(std::ptr::null_mut(), Ordering::AcqRel);
            if !p.is_null() {
                REUSED.fetch_add(l.size(), Ordering::Relaxed);
                return p;
            }
        }
        MISSED.fetch_add(l.size(), Ordering::Relaxed);
        System.alloc(r)
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        let Some((i, r)) = class(l) else {
            return System.dealloc(p, l);
        };
        for f in &FREE[i] {
            if f.compare_exchange(
                std::ptr::null_mut(),
                p,
                Ordering::Release,
                Ordering::Relaxed,
            )
            .is_ok()
            {
                return;
            }
        }
        System.dealloc(p, r)
    }
}

#[cfg(test)]
#[test]
fn reuse_across_workers_preserves_contents_and_zeroes() {
    let mut tasks = vec![];
    for t in 1u8..=6 {
        tasks.push(std::thread::spawn(move || {
            for i in 0..90 {
                let n = (1usize << (14 + i % 9)) + (i / 9);
                let mut b = Vec::with_capacity(n);
                b.resize(n, t);
                assert!(b.iter().all(|v| *v == t));
                drop(b);
                let zero = vec![0u8; n];
                assert!(zero.iter().all(|v| *v == 0));
            }
        }));
    }
    for t in tasks {
        t.join().unwrap();
    }
    assert!(REUSED.load(Ordering::Relaxed) > 0);
}
