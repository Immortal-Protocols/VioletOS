//! `confine` in /dev/violet/sys: a process gives up everything but its own
//! memory and the pipes it was started with, for good.
//!
//! For a helper that takes apart bytes from strangers (Ladybird's video
//! decoder, apps/open/ladybird/src/decoder.rs). It says `confine` before it
//! reads the first of them. From then on:
//!   - it holds descriptors 0, 1 and 2 only, each of them a pipe, a socket
//!     pair, a shared memory object, the log or nothing (`keeps`; anything
//!     else there refuses the request); every other descriptor is closed;
//!   - it may make only the calls `permits` lists: read and write what it
//!     holds, its own memory, threads, time, random numbers, its end. No
//!     open, socket, ioctl, exec, fork or signal to another process, so its
//!     app's manifest (net, audio, /data/NAME) is worth nothing to it;
//!   - /dev/violet/sys answers it nothing more.
//! There is no way back and nothing to inherit it: a confined process cannot
//! start another. A call that is not listed answers EPERM, so what is new in
//! the runtime is refused until it is named here.
//!
//! Pure, for the host tests (tests/integration/scenarios/policy.rs); mod.rs
//! `App::confined` holds it and syscall.rs `syscall` asks it first.

/// clone's flags of a thread: the same memory, the same process.
const THREAD: u32 = 0x100 | 0x1_0000;
const PROT_EXEC: u32 = 4;
const MAP_ANONYMOUS: u32 = 0x20;

/// May a confined process `pid` make call `n` (ARM numbers, as the dispatch
/// has them) with the arguments `a`?
pub fn permits(n: u32, a: &[u32], pid: u32) -> bool {
    match n {
        // read, write, close, readv, writev, poll, ppoll (both time widths)
        3 | 4 | 6 | 145 | 146 | 168 | 336 | 414 => true,
        // exit, exit_group, getpid, gettid, set_tid_address, set_robust_list, sched_yield, sched_getaffinity
        1 | 248 | 20 | 224 | 256 | 338 | 158 | 242 => true,
        // futex, both time widths
        240 | 422 => true,
        // A thread of its own, never a process (fork, vfork, posix_spawn).
        120 => a[0] & THREAD == THREAD,
        // Its own signals: sigreturn, rt_sigreturn, rt_sigaction, rt_sigprocmask, sigaltstack; tgkill to itself.
        119 | 173 | 174 | 175 | 186 => true,
        268 => a[0] == pid,
        // brk, munmap, mremap, madvise
        45 | 91 | 163 | 220 => true,
        // mmap2 of fresh memory, mprotect: never code, never a descriptor.
        192 => a[2] & PROT_EXEC == 0 && a[3] & MAP_ANONYMOUS != 0,
        125 => a[2] & PROT_EXEC == 0,
        // clock_gettime, clock_nanosleep (both time widths), nanosleep, gettimeofday
        263 | 403 | 265 | 407 | 162 | 78 => true,
        // getrandom
        384 => true,
        _ => false,
    }
}

/// What the descriptors 0 to 2 of a process that asks may be.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Held {
    /// A pipe or a socket pair, a memfd, the log, /dev/null.
    Plain,
    /// The descriptor of /dev/violet/sys it asked through (or another): kept
    /// so that it can read the answer; it says nothing more (`permits` has no
    /// open, and device.rs refuses a confined process every line).
    Sys,
    /// A file, a device, a network socket.
    Other,
}

/// Which of its descriptors a process keeps: (fd, what it is) of all it has.
/// None: it may not be confined, one of its first three is more than a pipe.
pub fn keeps(held: impl Iterator<Item = (usize, Held)>) -> Option<alloc::vec::Vec<usize>> {
    let mut kept = alloc::vec::Vec::new();
    for (fd, what) in held {
        match what {
            Held::Sys => kept.push(fd),
            Held::Plain if fd <= 2 => kept.push(fd),
            Held::Other if fd <= 2 => return None,
            _ => {}
        }
    }
    Some(kept)
}

#[cfg(not(test))]
impl super::Runtime {
    /// "confine": from the end of this call app `i` is a confined process.
    /// Not one with a window or a file mapped, and not a vfork child, which
    /// is a thread in its parent's memory.
    pub(super) fn confine(&mut self, i: usize) -> bool {
        use super::device::Kind;
        let Some(app) = self.apps[i].as_mut() else { return false };
        if app.surface.is_some() || !app.shared_files.is_empty() || app.threads.iter().any(|t| t.sig.vfork.is_some()) {
            return false;
        }
        let what = |f: &super::FileRef| {
            let f = f.borrow();
            match &f.kind {
                Kind::Pipe { .. } | Kind::Seqpacket(_) | Kind::MemFd { .. } | Kind::Log | Kind::Null => Held::Plain,
                // An AF_UNIX pair (sockets.rs `socketpair`); a loopback connection has no queues.
                Kind::Tcp { slot: None, lo: Some(super::loopback::Lo::Conn(_)), .. } if f.unix_fds.is_some() => Held::Plain,
                Kind::Sys { .. } => Held::Sys,
                _ => Held::Other,
            }
        };
        let Some(kept) = keeps(app.fds.iter().enumerate().filter_map(|(n, f)| f.as_ref().map(|f| (n, what(f))))) else { return false };
        for (n, f) in app.fds.iter_mut().enumerate() {
            if !kept.contains(&n) {
                *f = None;
            }
        }
        app.confined = true;
        self.waits.full(); // descriptors closed in bulk
        crate::log!("{} (pid {}) is confined", self.apps[i].as_ref().unwrap().name, self.apps[i].as_ref().unwrap().pid);
        true
    }
}
