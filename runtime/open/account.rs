//! Who pays for the runtime's heap (heap.rs). A block carries the number of
//! the account that paid when it was made, so whatever an app makes the
//! runtime keep counts against that app until it is freed, in any form: bytes
//! in a pipe nobody reads, the names of an open folder, a descriptor on its
//! way in a message. The account is the app's (App::owner), whichever of its
//! processes made the call and whether the one that started it still runs.
//! Plain data with no kernel calls: tests/tcb_host.rs.
use core::sync::atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed};

/// The runtime's own work.
pub const PHONE: u32 = 0;
/// Files that apps wrote (/tmp, on AArch32 /data): they stay when the app ends.
pub const FILES: u32 = 1;
/// The first of the apps' accounts: as many as may run (mod.rs MAX_APPS).
pub const APPS: u32 = 2;
const COUNT: usize = 40;
/// An account's number is in the top bits of a block's size.
const SHIFT: u32 = usize::BITS - 6;
const _: () = assert!(COUNT <= 1 << 6);

pub struct Accounts {
    paying: AtomicU32,
    used: [AtomicUsize; COUNT],
    /// What was left of an earlier app when the account was opened for another.
    old: [AtomicUsize; COUNT],
}
impl Accounts {
    pub const fn new() -> Accounts {
        const ZERO: AtomicUsize = AtomicUsize::new(0);
        Accounts { paying: AtomicU32::new(PHONE), used: [ZERO; COUNT], old: [ZERO; COUNT] }
    }
    /// `who` pays from now on; the answer is who did.
    pub fn pay(&self, who: u32) -> u32 {
        self.paying.swap(who.min(COUNT as u32 - 1), Relaxed)
    }
    /// A new app gets account `who`.
    pub fn open(&self, who: u32) {
        self.old[who as usize].store(self.used[who as usize].load(Relaxed), Relaxed);
    }
    /// A block of `size` bytes is made: the word to keep in it.
    pub fn charge(&self, size: usize) -> usize {
        let who = self.paying.load(Relaxed) as usize;
        self.used[who].fetch_add(size, Relaxed);
        size | who << SHIFT
    }
    /// The block with that word is freed: its size.
    pub fn credit(&self, word: usize) -> usize {
        let (size, who) = (word & ((1 << SHIFT) - 1), word >> SHIFT);
        let used = self.used[who].fetch_sub(size, Relaxed) - size;
        self.old[who].fetch_min(used, Relaxed);
        size
    }
    pub fn held(&self, who: u32) -> usize {
        self.used[who as usize].load(Relaxed) - self.old[who as usize].load(Relaxed)
    }
    /// Whether whoever pays now may make the runtime keep no more, on a heap
    /// of `total` bytes: a quarter for an app, half for the files.
    pub fn full(&self, total: usize) -> bool {
        match self.paying.load(Relaxed) {
            PHONE => false,
            who => self.held(who) > if who == FILES { total / 2 } else { total / 4 },
        }
    }
}
