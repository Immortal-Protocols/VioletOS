//! Which waiting threads the serve loop looks at in a pass (mod.rs
//! `check_waiters`). Plain data: the host tests below run it.
//!
//! Before this, every pass looked at every waiting thread of every app, so
//! a pass cost as much as there were threads waiting (82 under a
//! browser-shaped load, tools/loop_bench.py). Now a thread is looked at only
//! when something it waits on may have changed:
//!
//!   - *Keys.* A waiting thread is filed under the objects its wait depends
//!     on (a pipe's buffer, a socket pair's queues, an eventfd: mod.rs
//!     `wait_keys`). A system call that may change an object touches its
//!     key (mod.rs `touch_args`); the next pass looks at the threads filed
//!     under the keys touched since.
//!   - *Always.* A wait whose readiness changes outside this loop's calls
//!     (a network socket, the audio ring, the panel, a prompt) has no keys:
//!     it is looked at every pass, as before.
//!   - *Deadlines.* A wait with a timeout is looked at once it is due.
//!   - *Nothing.* A futex, a sleep or a wait for a signal never ends by
//!     being looked at (syscall.rs wakes it): only its deadline counts.
//!
//! The index is only a hint. A thread found here that no longer waits is
//! skipped, and every FULL_NS (and whenever something the index cannot
//! follow happened: an app ended or froze or thawed) the loop looks at
//! every waiting thread and files them all again. A key the code forgets to
//! touch costs a waiter at most FULL_NS of latency, never a hang.

use alloc::vec::Vec;

/// While the phone dozes (power.rs `dozes`) the loop looks after its apps' timeouts and
/// sockets this often, all of them on one pass.
const DOZE_NS: u64 = 20_000_000;

/// When a dozing phone gets round to what is due at `due`: the next of the
/// moments all of them share, at most `DOZE_NS` late and never early.
pub fn doze(due: u64) -> u64 {
    due.div_ceil(DOZE_NS).saturating_mul(DOZE_NS)
}

/// An object a wait depends on: an address that identifies it.
pub type Key = u64;
/// A thread: (app, slot).
pub type Who = (usize, usize);

/// How often every waiting thread is looked at anyway (ns).
pub const FULL_NS: u64 = 50_000_000;

/// Plain vectors: a phone has at most a few hundred waiting threads, a
/// pass scans them as integers, and the code stays small (the runtime's
/// package window).
pub struct WaitSet {
    filed: Vec<(Key, Who)>,
    always: Vec<Who>,
    deadlines: Vec<(u64, Who)>,
    touched: Vec<Key>,
    last_full: u64,
    full_asked: bool,
}

impl Default for WaitSet {
    /// Empty, with a full look first.
    fn default() -> WaitSet {
        WaitSet { filed: Vec::new(), always: Vec::new(), deadlines: Vec::new(), touched: Vec::new(), last_full: 0, full_asked: true }
    }
}

/// What to look at this pass.
pub enum Due {
    /// These threads (sorted, no repeats).
    Some(Vec<Who>),
    /// Every waiting thread: file each again with `park`.
    All,
}

impl WaitSet {
    /// File a waiting thread: under `keys` (None: look at it every pass),
    /// and its deadline.
    pub fn park(&mut self, who: Who, keys: Option<&[Key]>, deadline: Option<u64>) {
        match keys {
            None if !self.always.contains(&who) => self.always.push(who),
            None => {}
            Some(keys) => {
                for &k in keys {
                    if !self.filed.contains(&(k, who)) {
                        self.filed.push((k, who));
                    }
                }
            }
        }
        if let Some(d) = deadline {
            self.deadlines.push((d, who));
        }
    }

    /// An object may have changed.
    pub fn touch(&mut self, key: Key) {
        self.touched.push(key);
    }

    /// Something the keys cannot follow happened: look at everyone next pass.
    pub fn full(&mut self) {
        self.full_asked = true;
    }

    /// The threads to look at now. With `Due::All` the index is emptied
    /// and the caller files every waiting thread again.
    pub fn due(&mut self, now: u64) -> Due {
        if self.full_asked || now.wrapping_sub(self.last_full) >= FULL_NS {
            self.full_asked = false;
            self.last_full = now;
            self.filed.clear();
            self.always.clear();
            self.deadlines.clear();
            self.touched.clear();
            return Due::All;
        }
        let mut out = self.always.clone();
        if !self.touched.is_empty() {
            let mut t = core::mem::take(&mut self.touched);
            super::sort::small(&mut t);
            t.dedup();
            // Taken off once looked at; a thread still waiting is filed again (`refile`).
            self.filed.retain(|&(k, who)| {
                let hit = t.binary_search(&k).is_ok();
                if hit {
                    out.push(who);
                }
                !hit
            });
        }
        self.deadlines.retain(|&(d, who)| {
            if d <= now {
                out.push(who);
            }
            d > now
        });
        super::sort::small(&mut out);
        out.dedup();
        Due::Some(out)
    }

    /// A thread looked at whose wait goes on: file it again (keys are
    /// taken off when touched; `always` and deadlines stay).
    pub fn refile(&mut self, who: Who, keys: Option<&[Key]>) {
        if let Some(keys) = keys {
            self.park(who, Some(keys), None);
        }
    }

    /// A thread that no longer waits: off the every-pass list (its keys
    /// and deadline go when next looked at or at the next full pass).
    pub fn forget(&mut self, who: Who) {
        self.always.retain(|&w| w != who);
    }

    /// Touches or a full look are waiting for the next pass: the loop must not sleep.
    pub fn pending(&self) -> bool {
        self.full_asked || !self.touched.is_empty()
    }

    /// The earliest deadline filed.
    pub fn next_deadline(&self) -> Option<u64> {
        self.deadlines.iter().map(|d| d.0).min()
    }

    /// The threads looked at every pass.
    pub fn every_pass(&self) -> impl Iterator<Item = Who> + '_ {
        self.always.iter().copied()
    }

    /// How many entries are filed under keys, always, and by deadline (for tests).
    pub fn sizes(&self) -> (usize, usize, usize) {
        (self.filed.len(), self.always.len(), self.deadlines.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some(d: Due) -> Vec<Who> {
        match d {
            Due::Some(v) => v,
            Due::All => panic!("a full pass"),
        }
    }

    /// A set past its first full pass, at time `t`.
    fn ready(t: u64) -> WaitSet {
        let mut w = WaitSet::default();
        assert!(matches!(w.due(t), Due::All));
        w
    }

    #[test]
    fn a_touch_wakes_only_the_threads_filed_under_it() {
        let mut w = ready(0);
        // Ninety threads, each on its own pipe, as a browser's processes are.
        for n in 0..90 {
            w.park((n / 11, n % 11), Some(&[1000 + n as u64]), None);
        }
        assert!(some(w.due(1)).is_empty(), "nothing touched, nothing looked at");
        w.touch(1042);
        assert_eq!(some(w.due(2)), vec![(42 / 11, 42 % 11)]);
        // Taken off once looked at: a second pass looks at nobody.
        assert!(some(w.due(3)).is_empty());
    }

    #[test]
    fn a_pass_costs_the_same_however_many_threads_wait() {
        // The property the browser needs: look-ups per touch do not grow with waiters.
        for waiting in [2usize, 20, 200] {
            let mut w = ready(0);
            for n in 0..waiting {
                w.park((n, 0), Some(&[n as u64]), None);
            }
            w.touch(1);
            assert_eq!(some(w.due(1)).len(), 1, "{} waiting", waiting);
        }
    }

    #[test]
    fn both_sides_of_a_pipe_share_a_key() {
        let mut w = ready(0);
        w.park((1, 0), Some(&[7]), None); // a reader in one process
        w.park((2, 3), Some(&[7, 8]), None); // a poll in another on both queues
        w.touch(7);
        assert_eq!(some(w.due(1)), vec![(1, 0), (2, 3)]);
    }

    #[test]
    fn waits_without_keys_are_looked_at_every_pass() {
        let mut w = ready(0);
        w.park((3, 1), None, None);
        assert_eq!(some(w.due(1)), vec![(3, 1)]);
        assert_eq!(some(w.due(2)), vec![(3, 1)]);
    }

    #[test]
    fn a_futex_is_looked_at_only_at_its_deadline() {
        let mut w = ready(0);
        w.park((4, 2), Some(&[]), Some(10_000_000));
        assert!(some(w.due(9_999_999)).is_empty());
        assert_eq!(some(w.due(10_000_000)), vec![(4, 2)]);
        assert!(some(w.due(10_000_001)).is_empty());
    }

    #[test]
    fn a_refiled_thread_hears_the_next_touch() {
        let mut w = ready(0);
        w.park((1, 1), Some(&[5]), None);
        w.touch(5);
        assert_eq!(some(w.due(1)), vec![(1, 1)]);
        w.refile((1, 1), Some(&[5])); // still waiting
        w.touch(5);
        assert_eq!(some(w.due(2)), vec![(1, 1)]);
    }

    #[test]
    fn a_touch_or_a_full_look_keeps_the_loop_awake() {
        let mut w = ready(0);
        assert!(!w.pending());
        w.touch(3);
        assert!(w.pending());
        let _ = w.due(1);
        assert!(!w.pending());
        w.full();
        assert!(w.pending());
    }

    #[test]
    fn the_next_deadline_is_the_earliest() {
        let mut w = ready(0);
        w.park((1, 0), Some(&[]), Some(30));
        w.park((2, 0), Some(&[]), Some(20));
        assert_eq!(w.next_deadline(), Some(20));
    }

    #[test]
    fn everyone_is_looked_at_every_full_ns_and_when_asked() {
        let mut w = ready(0);
        w.park((1, 1), Some(&[5]), None);
        assert!(matches!(w.due(FULL_NS), Due::All), "the safety net");
        assert_eq!(w.sizes(), (0, 0, 0), "emptied for filing again");
        w.park((1, 1), Some(&[5]), None);
        w.full();
        assert!(matches!(w.due(FULL_NS + 1), Due::All));
    }
}
