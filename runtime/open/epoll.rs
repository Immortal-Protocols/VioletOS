//! epoll's sets: what one watches, and when it speaks of it. No kernel calls,
//! so tests/abi_host.rs runs this on the host.
//!
//! An entry is a descriptor's number and the open file it had, as on Linux: it
//! stays while the file is open anywhere, and a copy of the descriptor, or of
//! the set in another process, finds the same file.
//!
//! With EPOLLET an entry speaks once and again only after something happened.
//! Linux hears of that from the file itself; here a file is looked at, and says
//! how much ever came to it and how often a read or a write found it wanting
//! (`Look`): one that was told EAGAIN, or took less than it was given, is told
//! when that has changed. A hangup that lasts is told once.
use alloc::rc::{Rc, Weak};
use alloc::vec::Vec;

const EEXIST: i32 = -17;
const ENOENT: i32 = -2;
const EINVAL: i32 = -22;
const ENOMEM: i32 = -12;
pub const OUT: u32 = 4;
/// Told whether asked or not: EPOLLERR, EPOLLHUP.
const ALWAYS: u32 = 0x18;
const ET: u32 = 1 << 31;
const ONESHOT: u32 = 1 << 30;
/// Bits that say how an entry speaks, not of what: EPOLLET, EPOLLONESHOT, EPOLLWAKEUP, EPOLLEXCLUSIVE.
const HOW: u32 = 0xf << 28;

/// A file as it is now. All but `ready` only count up, or change after a read.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Look {
    /// poll's bits.
    pub ready: u32,
    /// What came to be read since it was opened.
    pub came: u64,
    /// Reads that found nothing.
    pub dry: u32,
    /// Writes that found no room for all they had.
    pub full: u32,
}

struct Entry<F> {
    fd: i32,
    file: Weak<F>,
    mask: u32,
    data: u64,
    told: Look,
}
impl<F> Entry<F> {
    /// What it says of its file, which is as `now`; 0: nothing.
    fn speaks(&mut self, now: Look) -> u32 {
        let was = core::mem::replace(&mut self.told, now);
        let ready = now.ready & self.mask;
        if self.mask & ET != 0 {
            // (Bits it did not ask for count too: the end of the input is more input.)
            let rose = now.ready & !was.ready;
            let input = rose & !OUT != 0 || (now.came, now.dry) != (was.came, was.dry);
            let output = rose & OUT != 0 || now.full != was.full;
            if !(input && ready & !OUT != 0 || output && ready & OUT != 0) {
                return 0;
            }
        }
        if ready != 0 && self.mask & ONESHOT != 0 {
            self.mask &= HOW;
        }
        ready
    }
}

pub struct Set<F>(Vec<Entry<F>>);
impl<F> Default for Set<F> {
    fn default() -> Set<F> {
        Set(Vec::new())
    }
}
impl<F> Set<F> {
    /// epoll_ctl: 1 adds, 2 removes, 3 changes; `full`: there is no room for more.
    pub fn control(&mut self, op: u32, fd: i32, file: &Rc<F>, mask: u32, data: u64, full: bool) -> Result<(), i32> {
        self.0.retain(|e| e.file.strong_count() > 0);
        let at = self.0.iter().position(|e| e.fd == fd && e.file.as_ptr() == Rc::as_ptr(file));
        let entry = Entry { fd, file: Rc::downgrade(file), mask: mask | ALWAYS, data, told: Look::default() };
        match (op, at) {
            (1, Some(_)) => return Err(EEXIST),
            (1, None) if full => return Err(ENOMEM),
            (1, None) => self.0.push(entry),
            (2 | 3, None) => return Err(ENOENT),
            (2, Some(k)) => drop(self.0.remove(k)),
            (3, Some(k)) => self.0[k] = entry,
            _ => return Err(EINVAL),
        }
        Ok(())
    }
    pub fn files(&self) -> impl Iterator<Item = Rc<F>> + '_ {
        self.0.iter().filter_map(|e| e.file.upgrade())
    }
    /// At most `max` events, each with its entry's data. Those it did not come
    /// to are the first of the next call.
    pub fn collect(&mut self, max: usize, mut look: impl FnMut(&Rc<F>) -> Look) -> Vec<(u32, u64)> {
        let mut out = Vec::new();
        for k in 0..self.0.len() {
            if out.len() >= max {
                self.0.rotate_left(k);
                break;
            }
            let Some(file) = self.0[k].file.upgrade() else { continue };
            let events = self.0[k].speaks(look(&file));
            if events != 0 {
                out.push((events, self.0[k].data));
            }
        }
        out
    }
}
