//! Terminals among the rest of the runtime: the nodes /dev/ptmx, /dev/pts/N
//! and /dev/tty, reads, writes and ioctls on them, which processes their
//! signals reach, and the reads that end by time. What a terminal does is in
//! pty.rs.
use super::device::{Kind, OpenFile};
use super::fs::{self, Stat, S_IFCHR};
use super::pty::{self, Answer, Behind, Caller, End, Over, PairRef, To};
use super::signal::{self, Info};
use super::syscall::{Outcome, EAGAIN, EBADF, EFAULT, EIO, EISDIR, ENOENT, ENOMEM, ENOTDIR, O_ACCMODE, O_CLOEXEC, O_DIRECTORY, O_NONBLOCK};
use super::vma::{self, Va};
use super::{lifecycle, sys, waitset, App, FileRef, Runtime, Wait};
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

const TIOCSPGRP: u32 = 0x5410;
const ENOTTY: i32 = -25;

/// The terminal a descriptor is of, its end and the flags it was opened with.
fn terminal(f: &FileRef) -> Option<(PairRef, End, u32)> {
    let f = f.borrow();
    match &f.kind {
        Kind::Tty { pair, end } => Some((pair.clone(), *end, f.flags)),
        _ => None,
    }
}
/// Whether descriptor `fd` is one.
pub fn is_terminal(fds: &[Option<FileRef>], fd: i32) -> bool {
    fds.get(fd as usize).is_some_and(|f| f.as_ref().is_some_and(|f| matches!(f.borrow().kind, Kind::Tty { .. })))
}
/// What waits on either end are filed under (waitset.rs).
pub fn key(pair: &PairRef) -> waitset::Key {
    Rc::as_ptr(pair) as *const u8 as usize as u64
}
/// The name /dev has for it.
pub fn name(pair: &PairRef, end: End) -> String {
    match end {
        End::Master => String::from("/dev/ptmx"),
        End::Slave => alloc::format!("/dev/pts/{}", pair.borrow().number),
        End::Current => String::from("/dev/tty"),
    }
}
/// What readlink says of its descriptor (ttyname): the slave's name goes with the master.
pub fn link(pair: &PairRef, end: End) -> String {
    let gone = end == End::Slave && pair.borrow().hung;
    name(pair, end) + if gone { " (deleted)" } else { "" }
}
/// How much the app may still write to a slave: what its reader has not
/// taken is on the runtime's heap, bounded as a pipe's is.
pub fn room(app: &App, pair: &PairRef) -> usize {
    let held = pair.borrow().held_by(End::Slave);
    lifecycle::pipe_room(held, super::pipe_bytes(app), usize::MAX)
}

impl Runtime {
    /// Process (k, s) as pty.rs asks about it.
    pub(super) fn tty_caller(&self, k: usize, s: Option<usize>) -> Caller {
        let p = self.process(k, s);
        Caller { pid: p.pid, group: p.kin.group, session: p.kin.session, apart: p.kin.apart }
    }
    fn tty_me(&self, i: usize) -> Caller {
        self.tty_caller(i, self.swapped_slot(i))
    }
    /// The caller's process tree, by its first ancestor that still runs
    /// (`root_of`, but a vfork child in its own call has its place too).
    fn tty_tree(&self, pid: u32) -> u32 {
        let mut top = pid;
        for _ in 0..super::MAX_APPS * 2 {
            let up = self.ppid_of(top);
            if up == 0 || self.find_pid(up).is_none() {
                break;
            }
            top = up;
        }
        top
    }
    /// The pair that /dev/pts/`name` is for the caller.
    fn tty_named(&self, i: usize, name: &str) -> Option<PairRef> {
        let n: u32 = name.parse().ok()?;
        let me = self.tty_me(i);
        // ("01" and "+1" are no names there.)
        self.ptys.seen(n as usize, self.tty_tree(me.pid), &me).filter(|_| alloc::format!("{n}") == name)
    }

    /// Open a terminal's node. None: `path` is no such node, or it is
    /// /dev/tty of a process that has no terminal (then it is the log).
    pub(super) fn tty_open(&mut self, i: usize, path: &str, flags: u32) -> Option<Result<Kind, i32>> {
        if !matches!(path, "/dev/ptmx" | "/dev/tty" | "/dev/pts") && !path.starts_with("/dev/pts/") {
            return None;
        }
        let me = self.tty_me(i);
        let (pair, end) = match path {
            "/dev/pts" if flags & O_ACCMODE != 0 => return Some(Err(EISDIR)),
            "/dev/pts" => {
                let entries = self.ptys.list(self.tty_tree(me.pid), &me).into_iter().map(|n| (alloc::format!("{n}"), false)).collect();
                return Some(Ok(Kind::Dir { path: String::from(path), entries, pos: 0 }));
            }
            "/dev/ptmx" => {
                let made = self.ptys.make(self.tty_tree(me.pid));
                return Some(made.map(|pair| Kind::Tty { pair, end: End::Master }));
            }
            "/dev/tty" => (self.ptys.terminal(&me)?, End::Current),
            _ => match self.tty_named(i, &path[9..]) {
                Some(pair) => (pair, End::Slave),
                None => return Some(Err(ENOENT)),
            },
        };
        if flags & O_DIRECTORY != 0 {
            return Some(Err(ENOTDIR));
        }
        Some(self.ptys.open(&pair, &me, flags).map(|()| Kind::Tty { pair, end }))
    }
    /// stat of a path below /dev/pts. (fs.rs knows the other nodes: they are always there.)
    pub(super) fn tty_stat(&self, i: usize, path: &str) -> Option<Result<Stat, i32>> {
        let pair = self.tty_named(i, path.strip_prefix("/dev/pts/")?);
        Some(pair.map(|p| slave_stat(&p)).ok_or(ENOENT))
    }
    /// fstat: what stat says of the node, so that ttyname finds the one it is.
    pub(super) fn tty_fstat(&self, pair: &PairRef, end: End) -> Option<Stat> {
        if end == End::Slave { Some(slave_stat(pair)) } else { self.fs.stat(&name(pair, end)) }
    }

    /// Job control, before call `n` on `fd` does anything (read, write, ioctl
    /// `request`, and a readv or writev that has a byte to move): of a program
    /// behind in its terminal a read, a write with TOSTOP and what changes the
    /// terminal wait until its group has taken SIGTTIN or SIGTTOU, by which it
    /// stops as a rule, and are then made again. None: the call goes on.
    pub(super) fn tty_behind(&mut self, i: usize, slot: usize, n: u32, fd: i32, request: u32) -> Option<Outcome> {
        let (pair, end, flags) = terminal(&self.file(i, fd)?)?;
        let (slave, mode) = (end != End::Master, flags & O_ACCMODE);
        let signo = match n {
            3 | 145 if slave && mode != 1 => pty::SIGTTIN,
            4 | 146 if slave && mode != 0 && pair.borrow().quiet_behind() => pty::SIGTTOU,
            54 if pty::for_front(request, end) => pty::SIGTTOU,
            _ => return None,
        };
        let me = self.tty_me(i);
        if !self.ptys.is_behind(&pair, &me) {
            return None;
        }
        let app = self.apps[i].as_ref()?;
        let deaf = app.threads.get(slot)?.sig.blocked & signal::bit(signo) != 0 || app.sig.action(signo).handler == signal::SIG_IGN;
        Some(match pty::behind(signo, deaf, signal::orphaned(&self.process_table(), me.group)) {
            Behind::GoesOn => return None,
            Behind::Refused => Outcome::Done(if request == TIOCSPGRP && n == 54 { ENOTTY } else { EIO }),
            Behind::Signal => {
                // (`tty_pass` sends it once this call has been looked at.)
                pair.borrow_mut().signal(To::Group(me.group), signo);
                Outcome::Block(Wait::Again, Some(sys::now_ns()))
            }
        })
    }

    /// ioctl on a terminal. None: the descriptor is of something else, or the
    /// request is one that all descriptors have (FIONBIO).
    pub(super) fn tty_ioctl(&mut self, i: usize, f: &FileRef, request: u32, arg: u32, ptr: Va) -> Option<Outcome> {
        let (pair, end, flags) = terminal(f).filter(|_| request != 0x5421)?;
        let me = self.tty_me(i);
        let data = match pty::reads(request) {
            0 => None,
            n => self.rd(i, ptr, n),
        };
        // A group whose processes have all ended, but not been waited for, counts too.
        let table = if request == TIOCSPGRP { self.table_with_ended() } else { Vec::new() };
        let session_of = |group: u32| table.iter().find(|p| p.kin.group == group).map(|p| p.kin.session);
        let answer = self.ptys.ioctl(&pair, end, &me, flags & O_ACCMODE != 1, request, arg, data.as_deref(), &session_of);
        Some(Outcome::Done(match answer {
            Answer::Value(v) => v,
            Answer::Bytes(b) => if self.wr(i, ptr, &b) { 0 } else { EFAULT },
            Answer::Apart => {
                if let Some(app) = self.apps[i].as_mut() {
                    app.sig.kin.apart = true;
                }
                0
            }
            Answer::Peer(flags) => match self.ptys.open(&pair, &me, flags) {
                Ok(()) => {
                    let fd = self.install(i, OpenFile::new(Kind::Tty { pair, end: End::Slave }, flags), 0);
                    if fd >= 0 {
                        self.set_cloexec(i, fd, flags & O_CLOEXEC != 0);
                    }
                    fd
                }
                Err(e) => e,
            },
        }))
    }

    /// Write to a terminal, as far as there is room; EAGAIN: none yet. A
    /// blocking write of the size a pipe takes whole goes whole here too.
    pub(super) fn tty_write(&mut self, i: usize, f: &FileRef, buf: Va, len: u32) -> Option<i32> {
        let (pair, end, flags) = terminal(f)?;
        if flags & O_ACCMODE == 0 {
            return Some(EBADF);
        }
        if end != End::Master && pair.borrow().hung {
            return Some(EIO);
        }
        if len == 0 {
            return Some(0);
        }
        let blocks = flags & O_NONBLOCK == 0;
        let (len, room) = if end == End::Master {
            let len = (len as usize).min(pty::SLICE);
            (len, if blocks && !pair.borrow().takes_whole(len) { 0 } else { len })
        } else {
            ((len as usize).min(pty::OUT_CAP), room(self.apps[i].as_ref()?, &pair))
        };
        if room == 0 {
            return Some(EAGAIN);
        }
        let Some(data) = self.rd(i, buf, len) else {
            // (As `write`: a buffer that is there, but not enough of the heap.)
            let there = self.apps[i].as_ref().is_some_and(|a| vma::permits(&a.space.vmas, buf, len, 7));
            return Some(if there { ENOMEM } else { EFAULT });
        };
        let mut p = pair.borrow_mut();
        let taken = match end {
            End::Master => p.type_in(&data, sys::now_ns()),
            _ => p.write(&data, room, blocks && len <= lifecycle::PIPE_BUF),
        };
        Some(if taken == 0 { EAGAIN } else { taken as i32 })
    }

    /// readv: one read over all the buffers, for a line ends it where read
    /// ends. None: not a terminal, or nothing to read yet (iov.rs then says
    /// which buffer to wait with).
    pub(super) fn tty_readv(&mut self, i: usize, fd: i32, buffers: &[(Va, u32)]) -> Option<i32> {
        let f = self.file(i, fd)?;
        let (pair, end, flags) = terminal(&f)?;
        if flags & O_ACCMODE == 1 {
            return Some(EBADF);
        }
        let len = buffers.iter().fold(0usize, |n, b| n.saturating_add(b.1 as usize));
        let got = match tty_read(&pair, end, flags, len) {
            Ok(got) => got,
            Err(EAGAIN) => return None,
            Err(e) => return Some(e),
        };
        let mut rest = &got[..];
        for &(base, len) in buffers {
            let (now, later) = rest.split_at(rest.len().min(len as usize));
            if !now.is_empty() && !self.wr(i, base, now) {
                return Some(EFAULT);
            }
            rest = later;
        }
        Some(got.len() as i32)
    }

    /// Whether `fd` is of a terminal whose master is closed: a read that waited there ends with EIO.
    pub(super) fn tty_hung(&self, i: usize, fd: i32) -> bool {
        self.file(i, fd).and_then(|f| terminal(&f)).is_some_and(|(pair, end, _)| end != End::Master && pair.borrow().hung)
    }
    /// What a read that waits for VMIN bytes has already: its answer when a
    /// signal or a stop interrupts it. None: nothing.
    pub(super) fn tty_partly(&mut self, i: usize, wait: &Wait) -> Option<i32> {
        let &Wait::Read { fd, buf, len } = wait else { return None };
        let (pair, end, _) = terminal(&self.file(i, fd)?)?;
        if end == End::Master {
            return None;
        }
        let got = pair.borrow_mut().read(len as usize, Some(Over::NonBlocking)).ok().filter(|got| !got.is_empty())?;
        Some(if self.wr(i, buf, &got) { got.len() as i32 } else { EFAULT })
    }
    /// The process of app `i` stops (a vfork child waits for no terminal): a
    /// read that has some of its bytes is over with those. The others are made
    /// again when it goes on (syscall.rs `go_on`).
    pub(super) fn tty_stopped(&mut self, i: usize) {
        let Some(app) = self.apps[i].as_ref() else { return };
        let waits: Vec<_> = app.threads.iter().enumerate().filter_map(|(s, t)| Some((s, t.wait.clone()?))).collect();
        for (slot, wait) in waits {
            if let Some(result) = self.tty_partly(i, &wait) {
                let t = &mut self.apps[i].as_mut().unwrap().threads[slot];
                (t.wait, t.deadline) = (Some(Wait::Held { result }), None);
            }
        }
    }
    /// When a read that begins to wait is over by VTIME.
    pub(super) fn tty_deadline(&self, i: usize, fd: i32) -> Option<u64> {
        let (pair, end, _) = terminal(&self.file(i, fd)?)?;
        let p = pair.borrow();
        if end == End::Master { None } else { p.deadline(sys::now_ns(), None) }
    }
    /// The same for a read that waits already and still finds too little:
    /// VTIME counts from the last byte, and may have been changed. Its
    /// answer, if its time is over.
    pub(super) fn tty_timed(&mut self, i: usize, slot: usize, wait: &Wait, now: u64) -> Option<i32> {
        let &Wait::Read { fd, buf, len } = wait else { return None };
        let (pair, end, _) = terminal(&self.file(i, fd)?)?;
        if end == End::Master {
            return None;
        }
        let was = self.apps[i].as_ref()?.threads.get(slot)?.deadline;
        let deadline = pair.borrow().deadline(now, was);
        if deadline.is_some_and(|d| now >= d) {
            let got = pair.borrow_mut().read(len as usize, Some(Over::Time)).ok()?;
            return Some(if self.wr(i, buf, &got) { got.len() as i32 } else { EFAULT });
        }
        if deadline != was {
            self.apps[i].as_mut()?.threads[slot].deadline = deadline;
            if deadline.is_some() {
                self.waits.park((i, slot), Some(&[]), deadline);
            }
        }
        None
    }

    /// What happened at the terminals since the last look: waits on them are
    /// looked at again, and their signals go to whoever they are for, each
    /// process of a group wherever it stands.
    /// (No borrow is held here: a signal may end an app, which closes its descriptors.)
    pub(super) fn tty_pass(&mut self) {
        if self.ptys.idle() {
            return;
        }
        let (changed, signals) = self.ptys.settle();
        for pair in &changed {
            self.waits.touch(key(pair));
        }
        drop(changed);
        for (to, signo) in signals {
            let table = self.process_table();
            let meant = table.iter().filter(|p| match to {
                To::Group(group) => p.kin.group == group,
                To::Process(pid) => p.pid == pid,
            });
            let info = Info { signo, code: signal::SI_KERNEL, a: 0, b: 0, c: 0 };
            for pid in meant.map(|p| p.pid) {
                // (Looked up again each time: the one before may have ended it.)
                match self.find_pid(pid) {
                    Some((k, None)) => {
                        let child = self.swapped_slot(k);
                        self.unswapped(k, child, |rt| rt.raise(k, None, info));
                    }
                    Some((k, s)) => self.raise(k, s, info),
                    None => {}
                }
            }
        }
    }
}

/// Read without waiting; EAGAIN when there is nothing (or too little) yet.
pub fn tty_read(pair: &PairRef, end: End, flags: u32, len: usize) -> Result<Vec<u8>, i32> {
    let mut p = pair.borrow_mut();
    if end == End::Master {
        return p.read_master(len);
    }
    p.read(len, (flags & O_NONBLOCK != 0).then_some(Over::NonBlocking))
}
fn slave_stat(pair: &PairRef) -> Stat {
    Stat { mode: S_IFCHR | 0o620, size: 0, mtime: 0, inode: fs::inode(&name(pair, End::Slave)), rdev: pty::device(pair.borrow().number) }
}
