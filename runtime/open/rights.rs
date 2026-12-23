//! Descriptors on their way over AF_UNIX sockets (SCM_RIGHTS), until the other
//! end takes them. No kernel calls: tests/abi_host.rs runs this on the host.
//!
//! What a socket holds goes with it (device.rs). But a socket may be on its way
//! too, in its own connection or in one that is on its way in it, and then no
//! program can take it any more and it is never closed: a terminal that is in
//! there with it, or the writing end of a pipe, would stay for good. `lost`
//! finds those, as Linux's garbage collector for these sockets does: a queue
//! lives if something other than a queue holds the socket that reads it, or if
//! that socket is in a queue that lives.
use alloc::collections::VecDeque;
use alloc::rc::{Rc, Weak};
use alloc::vec::Vec;
use core::cell::RefCell;

/// The descriptors of one message, and the account (account.rs) that sent them.
pub struct Batch<F> {
    pub files: Vec<Rc<F>>,
    pub payer: u32,
}
type Cell<F> = RefCell<VecDeque<Batch<F>>>;
/// One direction of a connection.
pub type Queue<F> = Rc<Cell<F>>;

/// Every queue that has something in it.
pub struct Queues<F>(Vec<Weak<Cell<F>>>);
impl<F> Default for Queues<F> {
    fn default() -> Queues<F> {
        Queues(Vec::new())
    }
}
/// A socket on its way: how many queues hold it, and the queue it reads.
struct Socket<F> {
    at: *const F,
    held: usize,
    all: usize,
    reads: Queue<F>,
    lives: bool,
}
impl<F> Queues<F> {
    pub fn iter(&self) -> impl Iterator<Item = Queue<F>> + '_ {
        self.0.iter().filter_map(Weak::upgrade)
    }
    pub fn send(&mut self, to: &Queue<F>, files: Vec<Rc<F>>, payer: u32) {
        if to.borrow().is_empty() {
            self.0.retain(|q| q.as_ptr() != Rc::as_ptr(to) && q.upgrade().is_some_and(|q| !q.borrow().is_empty()));
            self.0.push(Rc::downgrade(to));
        }
        to.borrow_mut().push_back(Batch { files, payer });
    }
    /// How many descriptors that `payer` sent are on their way.
    pub fn count(&self, payer: u32) -> usize {
        self.iter().map(|q| q.borrow().iter().filter(|b| b.payer == payer).map(|b| b.files.len()).sum::<usize>()).sum()
    }
    /// Takes out what nobody can take any more, for the caller to drop.
    /// `reads`: the queue that a file reads, if it is such a socket.
    pub fn lost(&mut self, reads: impl Fn(&Rc<F>) -> Option<Queue<F>>) -> Vec<Batch<F>> {
        let mut sockets: Vec<Socket<F>> = Vec::new();
        for q in self.iter() {
            for f in q.borrow().iter().flat_map(|b| &b.files) {
                if let Some(reads) = reads(f) {
                    sockets.push(Socket { at: Rc::as_ptr(f), held: 1, all: Rc::strong_count(f), reads, lives: false });
                }
            }
        }
        if sockets.is_empty() {
            return Vec::new();
        }
        sockets.sort_unstable_by_key(|s| s.at);
        sockets.dedup_by(|s, first| s.at == first.at && { first.held += 1; true });
        // Alive from the start: what a program's socket reads, and the sockets that a program has too.
        let mut read: Vec<_> = sockets.iter().map(|s| Rc::as_ptr(&s.reads)).collect();
        read.sort_unstable();
        let mut alive: Vec<Queue<F>> = self.iter().filter(|q| read.binary_search(&Rc::as_ptr(q)).is_err()).collect();
        for s in sockets.iter_mut().filter(|s| s.all > s.held) {
            s.lives = true;
            alive.push(s.reads.clone());
        }
        while let Some(q) = alive.pop() {
            for f in q.borrow().iter().flat_map(|b| &b.files) {
                if let Ok(k) = sockets.binary_search_by_key(&Rc::as_ptr(f), |s| s.at) {
                    if !core::mem::replace(&mut sockets[k].lives, true) {
                        alive.push(sockets[k].reads.clone());
                    }
                }
            }
        }
        sockets.iter().filter(|s| !s.lives).flat_map(|s| s.reads.take()).collect()
    }
}

/// Close what the socket that read `queue` leaves there. Sockets among it may
/// hold more: one is closed after the other, for the runtime's stack is small
/// and a program can put many into each other.
pub fn close<F>(queue: &Queue<F>, reads: impl Fn(&Rc<F>) -> Option<Queue<F>>) {
    let take = |q: &Queue<F>| q.try_borrow_mut().map(|mut q| core::mem::take(&mut *q)).unwrap_or_default();
    let mut left = take(queue);
    while let Some(batch) = left.pop_front() {
        for f in batch.files {
            if Rc::strong_count(&f) == 1 {
                if let Some(q) = reads(&f) {
                    left.append(&mut take(&q));
                }
            }
        }
    }
}
