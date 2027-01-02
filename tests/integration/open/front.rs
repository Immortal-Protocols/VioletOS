//! The stand-in for runtime/open/syscall.rs's dispatch and device.rs's
//! /dev/violet/sys: the Linux ARM system call numbers a scripted app issues,
//! each calling the same shipped decisions in the same order as the phone
//! (the comments name the line of syscall.rs they follow). Arguments are
//! read from the app's own memory through the shipped address space
//! (procmgr.rs `Space`), so a pointer the app may not read is EFAULT here too.
//!
//! Every refusal comes from policy.rs, manifest.rs, shield.rs, sysui.rs,
//! vma.rs, procmgr.rs, slots.rs or fs.rs. What joins them is copied from the
//! shipped glue (guard.rs `gate_open`, `fd_write_error`, `gate_rename`;
//! syscall.rs `open`, `kill`, `mmap`, `ftruncate`, `fault_signal`'s
//! classification): a change to the shipped copy is not seen here, and
//! docs/test-map.md marks the properties that rest on it as stand-in.
use super::policy::{AccessMode, Action, Cap};
use super::shield::{self, ShieldVerdict};
use super::syscall::*;
use super::vma::{self, Access};
use super::{lifecycle, signal, trusted_ui, File, Runtime};
use crate::kernel::{clock, sys};
use alloc::string::String;
use alloc::vec::Vec;

/// A socket an app holds: its slot in the table Radio serves (slots.rs).
#[derive(Clone)]
pub struct Sock {
    pub slot: usize,
    pub udp: bool,
}
pub struct Listening;

/// The Shield's say (guard.rs `gate`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gate {
    Allow,
    Deny,
    Frozen,
    Killed,
}

/// What an access to app memory ended as.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Touched {
    /// The hardware mapping serves it (after a fault the runtime resolved, or without one).
    Ok,
    /// A handler for the signal runs: (signal, si_code).
    Signal(u32, i32),
    /// No handler: the app was ended with this status.
    Ended(i32),
}

/// `syscall`'s answer when the calling thread waits for the GPU: its place
/// is the last of `Runtime::gpu_parked`. (No system call result is this.)
pub const PARKED: i32 = i32::MIN;
/// A thread that waits in a GPU ioctl (mod.rs `Wait::GpuDraw`, `GpuTurn`, `Held`).
#[derive(Clone)]
pub struct GpuParked {
    pub thread: u32,
    pub app: usize,
    pub client: alloc::rc::Rc<core::cell::RefCell<super::gpu::GpuClient>>,
    /// The ioctl as made: command, argument.
    pub call: (u32, u32),
    pub wait: GpuWait,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GpuWait {
    Draw(u64),
    Turn(u64),
    Held(i32),
}

const MAP_FIXED: u32 = 0x10;
const MAP_ANONYMOUS: u32 = 0x20;
const USER_TOP: u32 = vma::USER_TOP as u32;

fn align_up(v: u32, a: u32) -> u32 {
    v.wrapping_add(a - 1) & !(a - 1)
}
fn setting_key(k: &str) -> bool {
    (1..=24).contains(&k.len()) && k.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

impl Runtime {
    fn rstr(&mut self, i: usize, ptr: u32) -> Option<String> {
        let app = self.apps[i].as_mut()?;
        app.space.read_string(&mut self.k, &mut self.pool, ptr.into(), 4096)
    }
    /// syscall.rs `at`.
    fn at(&mut self, i: usize, dirfd: i32, path_ptr: u32) -> Result<String, i32> {
        let path = self.rstr(i, path_ptr).ok_or(EFAULT)?;
        let base = if path.starts_with('/') || dirfd == AT_FDCWD {
            self.apps[i].as_ref().unwrap().cwd.clone()
        } else {
            match self.apps[i].as_ref().unwrap().fds.get(dirfd as usize).and_then(|f| f.as_ref()) {
                Some(File::Dir { path, .. }) | Some(File::Regular { path, .. }) => path.clone(),
                Some(_) => return Err(ENOTDIR),
                None => return Err(EBADF),
            }
        };
        // The shipped rule for the app's own /tmp (paths.rs `resolve_for`),
        // and its folder made as syscall.rs `own_tmp_made` makes it.
        let owner = self.apps[i].as_ref().unwrap().owner.clone();
        let path = super::paths::resolve_for(&owner, &base, &path, |p| p == trusted_ui::LOCK_FILE)?.into_string();
        if path.starts_with(super::paths::OWN_TMP) && !self.fs.is_dir(&super::paths::own_tmp(&owner)) {
            let _ = self.fs.mkdir(&super::paths::own_tmp(&owner));
        }
        Ok(path)
    }
    fn new_fd(&mut self, i: usize, f: File) -> i32 {
        self.install_ref(i, f, 0)
    }
    /// syscall.rs `install_ref`: the number is the shipped limits.rs `fd_number`'s.
    fn install_ref(&mut self, i: usize, f: File, from: usize) -> i32 {
        let fds = &mut self.apps[i].as_mut().unwrap().fds;
        let n = match super::limits::fd_number(fds, from) {
            Ok(n) => n,
            Err(e) => return e,
        };
        while fds.len() <= n {
            fds.push(None);
        }
        fds[n] = Some(f);
        n as i32
    }

    /// guard.rs `gate_with_flags`: the Shield's verdict on `action`.
    pub fn gate(&mut self, i: usize, action: &Action<'_>) -> Gate {
        let who = self.subject(i);
        match self.shield.evaluate(clock::now_ns(), &who, action) {
            ShieldVerdict::Allow | ShieldVerdict::LogAlert { .. } => Gate::Allow,
            ShieldVerdict::Deny { shield_id } => {
                crate::log!("shield {}: denied (pid {})", shield_id, who.app.0);
                Gate::Deny
            }
            ShieldVerdict::FreezeApp { shield_id } => {
                crate::log!("shield {}: froze pid {}", shield_id, who.app.0);
                Gate::Frozen
            }
            ShieldVerdict::KillApp { shield_id } => {
                crate::log!("shield {}: ended pid {}", shield_id, who.app.0);
                self.end(i, 137);
                Gate::Killed
            }
        }
    }
    fn gate_errno(&mut self, i: usize, path: &str, mode: AccessMode) -> Option<i32> {
        match self.gate(i, &Action::OpenPath { path, mode }) {
            Gate::Allow => None,
            _ => Some(EACCES),
        }
    }
    /// guard.rs `gate_open`.
    fn gate_open(&mut self, i: usize, path: &str, flags: u32) -> Gate {
        let exists = self.fs.stat(path).is_some();
        let mode = shield::open_mode(flags, exists);
        if mode != AccessMode::Read && shield::fd_reads(flags) && exists && shield::cross_app(path, self.subject(i).name()) {
            match self.gate(i, &Action::OpenPath { path, mode: AccessMode::Read }) {
                Gate::Allow => {}
                other => return other,
            }
        }
        self.gate(i, &Action::OpenPath { path, mode })
    }

    /// guard.rs `fd_write_error`: a write or truncate through a descriptor
    /// only if it was opened for writing, and the built-in rules are asked
    /// again (the file may be another app's program).
    fn fd_write_error(&mut self, i: usize, path: &str, flags: u32) -> Option<i32> {
        if !shield::fd_writes(flags) {
            return Some(EBADF);
        }
        let who = self.subject(i);
        if self.shield.write_refused(clock::now_ns(), &who, path) {
            crate::log!("shield: denied write to {} through an open file (pid {})", path, who.app.0);
            return Some(EACCES);
        }
        None
    }

    /// An app ends (mod.rs `reap`, the part the tests see).
    pub fn end(&mut self, i: usize, status: i32) {
        self.gpu_ended(i);
        let Some(app) = self.apps[i].as_mut() else { return };
        app.exit_code = Some(status);
        self.gpu_parked.retain(|p| p.app != i); // its saved replies go with it
        crate::log!("{} (pid {}) exited with status {}", app.name, app.pid, status);
        let pid = app.pid;
        app.space.destroy(&mut self.k, &mut self.pool);
        // powerctl.rs keeps its holders in a static (the runtime is one
        // thread): only the one scenario that serves Power touches it.
        if crate::kernel::ipc::served(sys::SLOT_RUNTIME) {
            super::powerctl::app_gone(pid);
        }
        if trusted_ui::screen_share_app_gone(pid) {
            let _ = self.fs.unlink("/tmp/.agent-screen", false);
        }
        if self.apps[i].as_ref().is_some_and(|app| !app.new_hash && app.path == super::INSTALLER) {
            trusted_ui::call(super::snapshot::process_ended(pid));
            let _ = self.fs.unlink(super::snapshot::PATH, false);
        }
        for s in 0..super::slots::SLOTS {
            if self.slots.owner(s) == Some(pid) {
                self.slots.free(s);
            }
        }
        self.names.purge(pid);
        if self.foreground == Some(i) {
            self.foreground = None;
        }
        // mod.rs `own_tmp_ends`: its own /tmp goes with the app's last process.
        let owner = self.apps[i].take().map(|a| a.owner).unwrap_or_default();
        if !self.apps.iter().flatten().any(|a| a.owner == owner) {
            self.fs.remove_tmp_tree(&super::paths::own_tmp(&owner));
            self.tmp.ended(&self.fs, &owner);
        }
    }

    /// One Linux ARM system call by app `i`: number `n`, arguments r0..r5.
    /// Returns what the app would see in r0.
    pub fn syscall(&mut self, i: usize, n: u32, a: [u32; 6]) -> i32 {
        if self.apps[i].is_none() {
            return ESRCH;
        }
        // A system call shows the program got past a fault (signal.rs `fault_reset`).
        if signal::fault_reset(n) {
            self.apps[i].as_mut().unwrap().thread.faults = 0;
        }
        // confine.rs, before anything else is asked (syscall.rs `syscall`)
        if self.apps[i].as_ref().is_some_and(|x| x.confined && !super::confine::permits(n, &a, x.pid)) {
            return EPERM;
        }
        match n {
            // open, openat (syscall.rs `open`)
            5 => self.open(i, AT_FDCWD, a[0], a[1]),
            322 => self.open(i, a[0] as i32, a[1], a[2]),
            6 => {
                let closed = {
                    let fds = &mut self.apps[i].as_mut().unwrap().fds;
                    fds.get_mut(a[0] as usize).and_then(|f| f.take())
                };
                match closed {
                    Some(File::Socket { kind }) => {
                        self.slots.free(kind.slot);
                        0
                    }
                    Some(File::Device { .. }) => {
                        self.refresh_reason(i);
                        0
                    }
                    Some(_) => 0,
                    None => EBADF,
                }
            }
            // dup, and fcntl F_DUPFD and F_DUPFD_CLOEXEC (syscall.rs `fcntl`; no other command here)
            41 | 55 => {
                let Some(Some(f)) = self.apps[i].as_ref().unwrap().fds.get(a[0] as usize).cloned() else { return EBADF };
                match (n, a[1]) {
                    (41, _) => self.install_ref(i, f, 0),
                    (_, 0 | 1030) if a[2] as usize >= super::limits::FDS => EINVAL,
                    (_, 0 | 1030) => self.install_ref(i, f, a[2] as usize),
                    _ => EINVAL,
                }
            }
            3 => self.read(i, a[0] as i32, a[1], a[2]),
            4 => self.write(i, a[0] as i32, a[1], a[2]),
            // access, faccessat, stat64, lstat64, fstatat64: seen only if the policy lets it be.
            33 | 334 | 195 | 196 | 327 => {
                let (dirfd, ptr) = if matches!(n, 334 | 327) { (a[0] as i32, a[1]) } else { (AT_FDCWD, a[0]) };
                let p = match self.at(i, dirfd, ptr) { Ok(p) => p, Err(e) => return e };
                if let Err(e) = self.see(i, &p) { return e; }
                if p == "/dev/violet/gpu" {
                    return if super::gpu::present() { 0 } else { ENOENT };
                }
                if self.fs.stat(&p).is_some() { 0 } else { ENOENT }
            }
            12 => {
                let p = match self.at(i, AT_FDCWD, a[0]) { Ok(p) => p, Err(e) => return e };
                if let Err(e) = self.see(i, &p) { return e; }
                match self.fs.stat(&p) {
                    Some(s) if s.mode & super::fs::S_IFMT == super::fs::S_IFDIR => {
                        self.apps[i].as_mut().unwrap().cwd = p;
                        0
                    }
                    Some(_) => ENOTDIR,
                    None => ENOENT,
                }
            }
            39 | 323 => {
                let (dirfd, ptr) = if n == 39 { (AT_FDCWD, a[0]) } else { (a[0] as i32, a[1]) };
                let p = match self.at(i, dirfd, ptr) { Ok(p) => p, Err(e) => return e };
                if self.fs.stat(&p).is_none() { if let Some(e) = self.gate_errno(i, &p, AccessMode::Write) { return e; } }
                let seen = self.fs.stat(&p).is_some() && self.see(i, &p).is_ok();
                if !seen { if let Err(e) = self.change(i, &p) { return e; } }
                if let Err(e) = self.tmp_grow(i, &p, 0) { return e; }
                match self.fs.mkdir(&p) { Ok(()) => 0, Err(e) => e }
            }
            40 | 10 | 328 => {
                let (dirfd, ptr, dir) = match n {
                    40 => (AT_FDCWD, a[0], true),
                    10 => (AT_FDCWD, a[0], false),
                    _ => (a[0] as i32, a[1], a[2] & 0x200 != 0),
                };
                let p = match self.at(i, dirfd, ptr) { Ok(p) => p, Err(e) => return e };
                if let Some(e) = self.gate_errno(i, &p, AccessMode::Write) { return e; }
                if let Err(e) = self.change(i, &p) { return e; }
                match self.fs.unlink(&p, dir) {
                    Ok(()) => {
                        0
                    }
                    Err(e) => e,
                }
            }
            38 | 329 | 382 => {
                let (fa, fp, ta, tp) = if n == 38 { (AT_FDCWD, a[0], AT_FDCWD, a[1]) } else { (a[0] as i32, a[1], a[2] as i32, a[3]) };
                let from = match self.at(i, fa, fp) { Ok(p) => p, Err(e) => return e };
                let to = match self.at(i, ta, tp) { Ok(p) => p, Err(e) => return e };
                // guard.rs `gate_rename`
                if shield::cross_app(&from, self.subject(i).name()) {
                    if let Some(e) = self.gate_errno(i, &from, AccessMode::Read) { return e; }
                }
                if let Some(e) = self.gate_errno(i, &from, AccessMode::Write) { return e; }
                if let Some(e) = self.gate_errno(i, &to, AccessMode::Write) { return e; }
                if let Err(e) = self.change(i, &from).and(self.change(i, &to)) { return e; }
                if to.starts_with("/tmp/") && !from.starts_with("/tmp/") {
                    // syscall.rs `tmp_take`
                    if let Some(s) = self.fs.stat(&from) {
                        if let Err(e) = self.tmp.moved_in(&self.fs, &self.apps[i].as_ref().unwrap().owner, &from, &to, s.size) { return e; }
                    }
                }
                match self.fs.rename(&from, &to) {
                    Ok(()) => {
                        self.tmp.renamed(&from, &to);
                        0
                    }
                    Err(e) => e,
                }
            }
            // truncate, ftruncate, truncate64, ftruncate64 (syscall.rs 92 | 93 | 193 | 194)
            92 | 93 | 193 | 194 => {
                let len = if matches!(n, 92 | 93) { u64::from(a[1]) } else { u64::from(a[2]) | u64::from(a[3]) << 32 };
                let (path, flags) = if matches!(n, 93 | 194) {
                    match self.apps[i].as_ref().unwrap().fds.get(a[0] as usize).and_then(|f| f.as_ref()) {
                        Some(File::Regular { path, flags, .. }) => (path.clone(), Some(*flags)),
                        Some(_) => return EINVAL,
                        None => return EBADF,
                    }
                } else {
                    match self.at(i, AT_FDCWD, a[0]) { Ok(p) => (p, None), Err(e) => return e }
                };
                match flags {
                    // By path: the Shield (guard.rs `gate_change`), then the policy.
                    None => {
                        if let Some(e) = self.gate_errno(i, &path, AccessMode::Write) { return e; }
                        if let Err(e) = self.change(i, &path) { return e; }
                    }
                    // By descriptor: only if it was opened for writing, and the rules are asked again.
                    Some(flags) => {
                        if let Some(e) = self.fd_write_error(i, &path, flags) { return e; }
                    }
                }
                if self.fs.stat(&path).is_some() { if let Err(e) = self.tmp_grow(i, &path, len) { return e; } }
                self.fs.resize(&path, len, 0).err().unwrap_or(0)
            }
            // socket: a network socket needs the Net capability, then a slot.
            281 => {
                if a[0] != 1 && !self.may(i, Cap::Net) {
                    return if trusted_ui::pending(self.apps[i].as_ref().unwrap().pid, Cap::Net) { EAGAIN } else { EACCES };
                }
                let pid = self.apps[i].as_ref().unwrap().pid;
                match self.slots.alloc(pid, super::slots::SLOTS, self.app_limit()) {
                    Ok(slot) => self.new_fd(i, File::Socket { kind: Sock { slot, udp: a[1] & 0xf == 2 } }),
                    Err(e) => e,
                }
            }
            // ---- memory (syscall.rs "memory") ----
            45 => {
                let app = self.apps[i].as_mut().unwrap();
                app.space.set_brk(&mut self.k, &mut self.pool, a[0].into()) as i32
            }
            192 => self.mmap(i, a[0], a[1], a[2], a[3], a[4] as i32, a[5].wrapping_mul(4096)),
            91 => {
                if a[0] & 0xfff != 0 || a[1] == 0 {
                    return EINVAL;
                }
                let end = a[0].saturating_add(align_up(a[1], 4096)).min(USER_TOP);
                let app = self.apps[i].as_mut().unwrap();
                if app.space.pinned(a[0].into(), end.into()) {
                    return EINVAL;
                }
                app.space.remove(&mut self.k, &mut self.pool, a[0].into(), end.into());
                0
            }
            125 => {
                if a[2] & 6 == 6 && self.gate(i, &Action::MapWriteExec { addr: a[0], len: a[1] }) != Gate::Allow {
                    return EACCES;
                }
                let end = a[0].saturating_add(align_up(a[1], 4096));
                match self.apps[i].as_mut().unwrap().space.protect(a[0].into(), end.into(), a[2] & 7) {
                    Ok(()) => 0,
                    Err(e) => e,
                }
            }
            // getrandom: all of it must be writable before any of it is
            // written; nothing unless the generator was seeded.
            384 => {
                let len = a[1].min(256 << 10);
                if !self.apps[i].as_ref().unwrap().space.writable(a[0].into(), len as usize) {
                    return EFAULT;
                }
                let mut b = alloc::vec![0u8; len as usize];
                if !self.entropy.fill(&mut b) {
                    return EIO;
                }
                let app = self.apps[i].as_mut().unwrap();
                if app.space.write(&mut self.k, &mut self.pool, a[0].into(), &b) { len as i32 } else { EFAULT }
            }
            // ioctl (syscall.rs `ioctl`)
            54 => self.ioctl(i, a[0] as i32, a[1], a[2]),
            // exit, exit_group
            1 | 248 => {
                self.end(i, a[0] as i32);
                0
            }
            20 => self.apps[i].as_ref().unwrap().pid as i32,
            37 => self.kill(i, a[0] as i32, a[1]),
            174 => self.sigaction(i, a[0], a[1], a[3]),
            _ => ENOSYS,
        }
    }

    /// syscall.rs `sigaction` (setting an action).
    fn sigaction(&mut self, i: usize, sig: u32, act: u32, size: u32) -> i32 {
        if signal::bit(sig) == 0 || size != 8 {
            return EINVAL;
        }
        if act == 0 {
            return 0;
        }
        let mut b = [0u8; 20];
        {
            let app = self.apps[i].as_mut().unwrap();
            if !app.space.read(&mut self.k, &mut self.pool, act.into(), &mut b) {
                return EFAULT;
            }
        }
        if signal::bit(sig) & signal::UNBLOCKABLE != 0 {
            return EINVAL;
        }
        let w = |k: usize| u32::from_le_bytes(b[k * 4..k * 4 + 4].try_into().unwrap());
        let action = signal::Action { handler: w(0).into(), flags: w(1), restorer: w(2).into(), mask: u64::from(w(3)) | u64::from(w(4)) << 32 };
        self.apps[i].as_mut().unwrap().sig.set_action(sig, action);
        0
    }
    /// syscall.rs `kill` and `descends`: an app may signal itself and its
    /// descendants, nothing else.
    fn kill(&mut self, i: usize, pid: i32, sig: u32) -> i32 {
        if sig > signal::NSIG {
            return EINVAL;
        }
        let me = self.apps[i].as_ref().unwrap().pid;
        let ppid_of = |rt: &Runtime, pid: u32| rt.index_of(pid).and_then(|k| rt.apps[k].as_ref()).map_or(0, |a| a.sig.ppid);
        let descends = |rt: &Runtime, pid: u32| {
            let (mut chain, mut p) = (Vec::new(), pid);
            for _ in 0..super::MAX_APPS * 2 {
                p = ppid_of(rt, p);
                if p == 0 {
                    break;
                }
                chain.push(p);
            }
            // The stand-in has no Shield: a core app here is one of the three by name.
            let owner = |p: u32| rt.index_of(p).and_then(|k| rt.apps[k].as_ref()).map_or("", |a| a.owner.as_str());
            let core = if matches!(owner(me), "home" | "settings" | "agent") { super::channels::Core::Yes } else { super::channels::Core::No };
            super::channels::signal(super::channels::Party { owner: owner(me), pid: me }, core, super::channels::Party { owner: owner(pid), pid }, &chain).is_some()
        };
        let targets: Vec<usize> = if pid > 0 {
            self.index_of(pid as u32).into_iter().collect()
        } else {
            (0..super::MAX_APPS).filter(|&k| self.apps[k].as_ref().is_some_and(|a| (k == i && pid != -1) || (k != i && descends(self, a.pid)))).collect()
        };
        if targets.is_empty() {
            return ESRCH;
        }
        if targets.iter().any(|&k| !descends(self, self.apps[k].as_ref().unwrap().pid)) {
            return EPERM;
        }
        if sig == 0 {
            return 0;
        }
        for k in targets {
            let app = self.apps[k].as_mut().unwrap();
            let action = app.sig.action(sig);
            match signal::disposition(&action, sig) {
                signal::Disposition::Handle => app.delivered.push((sig, action.handler as u32)),
                signal::Disposition::Terminate { core } => {
                    crate::log!("{} (pid {}) killed by signal {}", app.name, app.pid, sig);
                    let (pid, ppid, status) = (app.pid, app.sig.ppid, signal::signaled(sig, core));
                    // The parent finds the wait status (signal.rs `Child`).
                    if let Some(parent) = self.index_of(ppid).and_then(|p| self.apps[p].as_mut()) {
                        parent.sig.children.push(signal::Child { pid, status: Some(status), exit_signal: signal::SIGCHLD, other: false });
                    }
                    self.end(k, 128 + sig as i32);
                }
                _ => {}
            }
        }
        0
    }

    /// syscall.rs `ioctl`.
    fn ioctl(&mut self, i: usize, fd: i32, cmd: u32, arg: u32) -> i32 {
        let gpu_client = match self.apps[i].as_ref().unwrap().fds.get(fd as usize).and_then(|f| f.as_ref()) {
            Some(File::Gpu(c)) => Some(c.clone()),
            Some(_) => None,
            None => return EBADF,
        };
        if let Some(client) = gpu_client {
            let answer = client.borrow_mut().ioctl(self, i, cmd, u64::from(arg));
            let wait = match answer {
                super::gpu::Answer::Done(r) => return r,
                super::gpu::Answer::Vsync { .. } => {
                    self.gpu_vsync_paced += 1;
                    return 0;
                }
                #[cfg(fogona_vulkan)]
                super::gpu::Answer::Draw(token) => GpuWait::Draw(token),
                #[cfg(fogona_vulkan)]
                super::gpu::Answer::Turn(order) => GpuWait::Turn(order),
            };
            #[allow(unreachable_code)]
            {
                static THREAD: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(1);
                let thread = THREAD.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                self.gpu_parked.push(GpuParked { thread, app: i, client, call: (cmd, arg), wait });
                return PARKED;
            }
        }
        ENOTTY
    }

    /// syscall.rs `execve` in place, its point of no return: the GPU lease
    /// retires, and every thread of the old program goes with its saved reply.
    /// Of its descriptors only `cloexec` close.
    pub fn exec(&mut self, i: usize, cloexec: &[i32]) {
        super::gpu::close_owner(i);
        if !self.focused || !self.foreground.is_some_and(|f| self.root(f) == self.root(i)) {
            super::gpu::suspend_owner(i);
        }
        self.gpu_parked.retain(|p| p.app != i);
        for &fd in cloexec {
            self.apps[i].as_mut().unwrap().fds[fd as usize] = None;
        }
    }

    /// mod.rs `gpu_tick`: the thread whose draw ended, and its answer unless
    /// its app is frozen (`wake`). None: no draw ended, or nobody waits for it.
    #[cfg(fogona_vulkan)]
    pub fn gpu_tick(&mut self, serving: bool) -> Option<(u32, i32)> {
        let done = super::gpu::collect(clock::now_ns(), serving)?;
        let mut woken = None;
        if let Some(k) = self.gpu_parked.iter().position(|p| p.wait == GpuWait::Draw(done.token)) {
            let p = self.gpu_parked[k].clone();
            let result = match done.result {
                Ok(answer) if self.wr(p.app, u64::from(p.call.1) + super::gpu::DRAW_ANSWER, &answer) => 0,
                Ok(_) => EFAULT,
                Err(e) => e,
            };
            if self.gpu_held(p.app) {
                self.gpu_parked[k].wait = GpuWait::Held(result);
            } else {
                self.gpu_parked.remove(k);
                woken = Some((p.thread, result));
            }
        }
        super::gpu::retry_retirements();
        woken
    }
    #[cfg(fogona_vulkan)]
    fn gpu_held(&self, i: usize) -> bool {
        self.apps[i].as_ref().is_some_and(|a| lifecycle::held(false, &a.life))
    }

    /// The parked GPU ioctls' part of one pass, after motion: mod.rs
    /// `check_waiters` for an app that thawed, then `gpu_turns`. Answers what
    /// each call it made came to (PARKED: a draw, now on the GPU).
    #[cfg(fogona_vulkan)]
    pub fn gpu_pass(&mut self) -> Vec<(u32, i32)> {
        let mut out = Vec::new();
        let frozen = (0..self.apps.len()).fold(0, |m, i| m | u32::from(self.gpu_held(i)) << i);
        if core::mem::replace(&mut self.gpu_frozen, frozen) != frozen {
            super::gpu::hold();
        }
        for p in core::mem::take(&mut self.gpu_parked) {
            match p.wait {
                GpuWait::Held(r) if !self.gpu_held(p.app) => out.push((p.thread, r)),
                _ => self.gpu_parked.push(p),
            }
        }
        for _ in 0..8 {
            if !super::gpu::turns() {
                break;
            }
            let mut turns: Vec<(u64, usize)> = self.gpu_parked.iter().enumerate()
                .filter(|(_, p)| !self.gpu_held(p.app))
                .filter_map(|(k, p)| match p.wait { GpuWait::Turn(order) => Some((order, k)), _ => None })
                .collect();
            turns.sort();
            let Some(&(_, k)) = turns.first() else { break };
            let p = self.gpu_parked[k].clone();
            let answer = p.client.borrow_mut().ioctl(self, p.app, p.call.0, u64::from(p.call.1));
            out.push((p.thread, match answer {
                super::gpu::Answer::Done(r) => {
                    self.gpu_parked.remove(k);
                    r
                }
                super::gpu::Answer::Vsync { .. } => {
                    self.gpu_parked.remove(k);
                    self.gpu_vsync_paced += 1;
                    0
                }
                super::gpu::Answer::Draw(token) => {
                    self.gpu_parked[k].wait = GpuWait::Draw(token);
                    PARKED
                }
                super::gpu::Answer::Turn(_) => panic!("its turn, and it parked again"),
            }));
            if turns.len() > 1 {
                super::gpu::hold();
            }
        }
        out
    }

    /// syscall.rs `open`.
    fn open(&mut self, i: usize, dirfd: i32, path_ptr: u32, flags: u32) -> i32 {
        let path = match self.at(i, dirfd, path_ptr) { Ok(p) => p, Err(e) => return e };
        let mode = shield::open_mode(flags, self.fs.stat(&path).is_some());
        match self.gate_open(i, &path, flags) {
            Gate::Allow => {}
            Gate::Killed => return ESRCH,
            _ => return EACCES,
        }
        if let Err(e) = self.see_open(i, &path, mode == AccessMode::Write) {
            let asking = super::policy::device_cap(&path).ok().flatten().is_some_and(|c| trusted_ui::pending(self.apps[i].as_ref().unwrap().pid, c));
            return if asking { EAGAIN } else { e };
        }
        if path == "/dev/violet/gpu" {
            if !super::gpu::present() {
                return ENOENT;
            }
            let client = match super::gpu::GpuClient::new(i, &self.apps[i].as_ref().unwrap().owner) {
                Ok(client) => client,
                Err(e) => return e,
            };
            return self.new_fd(i, File::Gpu(alloc::rc::Rc::new(core::cell::RefCell::new(client))));
        }
        if let Some(node) = path.strip_prefix("/dev/violet/") {
            if matches!(node, "mic" | "camera" | "hci" | "bluetooth" | "audio") {
                self.apps[i].as_mut().unwrap().reason = true;
            }
            return self.new_fd(i, File::Device { node: String::from(node), answer: Vec::new(), revoked: false });
        }
        let st = self.fs.stat(&path);
        if st.is_some_and(|s| s.mode & super::fs::S_IFMT == super::fs::S_IFDIR) {
            let entries = self.visible(i, &path, self.fs.list(&path));
            return self.new_fd(i, File::Dir { path, entries });
        }
        let write = flags & 3 != O_RDONLY || flags & O_TRUNC != 0;
        if st.is_none() && flags & O_CREAT == 0 {
            return ENOENT;
        }
        if write || st.is_none() {
            if st.is_none() {
                if let Err(e) = self.tmp_grow(i, &path, 0) { return e; }
            }
            if self.fs.writable(&path, flags & O_CREAT != 0, flags & O_TRUNC != 0, 0).is_none() {
                return if st.is_none() { ENOENT } else { EACCES };
            }
        }
        self.new_fd(i, File::Regular { path, flags, pos: 0 })
    }

    fn read(&mut self, i: usize, fd: i32, buf: u32, len: u32) -> i32 {
        let mic_revoked = match self.apps[i].as_ref().unwrap().fds.get(fd as usize) {
            Some(Some(File::Device { node, revoked, .. })) if node == "mic" => Some(*revoked),
            _ => None,
        };
        if let Some(revoked) = mic_revoked {
            if super::mic_policy::mic_fd_revoked(revoked, self.holds(i, Cap::Mic)) {
                return EACCES;
            }
        }
        let Some(Some(f)) = self.apps[i].as_mut().unwrap().fds.get_mut(fd as usize) else { return EBADF };
        let data = match f {
            File::Regular { path, flags, pos } => {
                if !shield::fd_reads(*flags) {
                    return EBADF;
                }
                let all = self.fs.contents(path).unwrap_or(&[]);
                let part = all[(*pos).min(all.len())..(*pos + len as usize).min(all.len())].to_vec();
                *pos += part.len();
                part
            }
            File::Device { answer, .. } => {
                let n = answer.len().min(len as usize);
                answer.drain(..n).collect()
            }
            _ => return EINVAL,
        };
        let app = self.apps[i].as_mut().unwrap();
        // Copies into app memory go by the app's own regions (procmgr.rs `write`).
        if app.space.write(&mut self.k, &mut self.pool, buf.into(), &data) { data.len() as i32 } else { EFAULT }
    }

    /// syscall.rs `tmp_grow` (without its look at the heap, which the tests do not have).
    fn tmp_grow(&mut self, i: usize, path: &str, end: u64) -> Result<(), i32> {
        if !path.starts_with("/tmp/") {
            return Ok(());
        }
        self.tmp.grow(&self.fs, &self.apps[i].as_ref().unwrap().owner, path, end)
    }

    fn write(&mut self, i: usize, fd: i32, buf: u32, len: u32) -> i32 {
        let mut data = alloc::vec![0u8; len.min(64 << 10) as usize];
        {
            let app = self.apps[i].as_mut().unwrap();
            if !app.space.read(&mut self.k, &mut self.pool, buf.into(), &mut data) {
                return EFAULT;
            }
        }
        let Some(Some(f)) = self.apps[i].as_ref().unwrap().fds.get(fd as usize).cloned() else { return EBADF };
        match f {
            File::Regular { path, flags, pos } => {
                if let Some(e) = self.fd_write_error(i, &path, flags) {
                    return e;
                }
                let end = pos + data.len();
                if let Err(e) = self.tmp_grow(i, &path, end as u64) { return e; }
                if let Err(e) = self.fs.write_at(&path, pos as u64, false, &data, 0) { return e; }
                if let Some(Some(File::Regular { pos, .. })) = self.apps[i].as_mut().unwrap().fds.get_mut(fd as usize) {
                    *pos = end;
                }
                data.len() as i32
            }
            File::Device { node, .. } if node == "sys" => {
                let line = String::from_utf8_lossy(&data).trim().to_string();
                let answer = self.system_bytes(i, &line);
                if let Some(Some(File::Device { answer: a, .. })) = self.apps.get_mut(i).and_then(|a| a.as_mut()).and_then(|a| a.fds.get_mut(fd as usize)) {
                    *a = answer;
                }
                data.len() as i32
            }
            File::Device { .. } => data.len() as i32,
            _ => EINVAL,
        }
    }

    /// syscall.rs `mmap` (anonymous and file mappings).
    fn mmap(&mut self, i: usize, addr: u32, len: u32, prot: u32, flags: u32, fd: i32, offset: u32) -> i32 {
        if len == 0 || len > 0x8000_0000 {
            return EINVAL;
        }
        if prot & 6 == 6 && self.gate(i, &Action::MapWriteExec { addr, len }) != Gate::Allow {
            return EACCES;
        }
        let len = align_up(len, 4096);
        let (addr, len) = (u64::from(addr), u64::from(len));
        let fixed = flags & MAP_FIXED != 0;
        let app = self.apps[i].as_mut().unwrap();
        let start = if fixed {
            if addr & 0xfff != 0 || addr.checked_add(len).map_or(true, |e| e > u64::from(USER_TOP)) {
                return EINVAL;
            }
            addr
        } else {
            match app.space.free_range(len) {
                Some(a) => a,
                None => return ENOMEM,
            }
        };
        // The W^X policy (vma.rs).
        if app.space.refuses(start, start + len, prot & 7) {
            return EACCES;
        }
        if fixed {
            app.space.remove(&mut self.k, &mut self.pool, start, start + len);
        }
        app.space.add(start, start + len, prot & 7);
        if flags & MAP_ANONYMOUS == 0 {
            let (path, fflags) = match app.fds.get(fd as usize).and_then(|f| f.as_ref()) {
                Some(File::Regular { path, flags, .. }) => (path.clone(), *flags),
                Some(_) => {
                    app.space.remove(&mut self.k, &mut self.pool, start, start + len);
                    return ENODEV;
                }
                None => {
                    app.space.remove(&mut self.k, &mut self.pool, start, start + len);
                    return EBADF;
                }
            };
            if !shield::fd_reads(fflags) {
                return EACCES;
            }
            let data = self.fs.contents(&path).map(|c| {
                let s = (offset as usize).min(c.len());
                c[s..(s + len as usize).min(c.len())].to_vec()
            });
            if let Some(data) = data {
                let app = self.apps[i].as_mut().unwrap();
                if !app.space.poke(&mut self.k, &mut self.pool, start, &data) {
                    return ENOMEM;
                }
            }
        }
        start as i32
    }

    /// The app reads, writes or runs the byte at `va`: what the MMU and then
    /// the runtime's fault handler make of it (mod.rs, FAULT_VM). The fake
    /// hardware holds the mappings procmgr.rs made; an access they do not
    /// serve is a fault, which `Space::fault` resolves or refuses.
    pub fn touch(&mut self, i: usize, va: u32, access: Access) -> Touched {
        let va = u64::from(va);
        let (write, exec) = (access == Access::Write, access == Access::Exec);
        let pd = self.apps[i].as_ref().unwrap().space.pd;
        if sys::mmu(pd, va, write, exec).is_ok() {
            return Touched::Ok;
        }
        let mut resolved = self.apps[i].as_mut().unwrap().space.fault(&mut self.k, &mut self.pool, va, access);
        // Out of pages: close an app that matters less and try again
        // (lifecycle.rs `fault_victim`).
        let valid = self.apps[i].as_ref().unwrap().space.find(va).is_some_and(|v| access.allowed(v.prot));
        while !resolved && valid && self.pool.available() == 0 {
            match self.fault_victim_for(i) {
                Some(v) if v != i => self.close_for_memory(v),
                _ => break,
            }
            resolved = self.apps[i].as_mut().unwrap().space.fault(&mut self.k, &mut self.pool, va, access);
        }
        if !resolved && valid && self.pool.available() == 0 {
            self.close_for_memory(i);
            return Touched::Ended(lifecycle::EXIT_CLOSED);
        }
        if resolved {
            assert!(sys::mmu(pd, va, write, exec).is_ok(), "the fault handler said yes but the hardware would fault again at {va:#x}");
            return Touched::Ok;
        }
        // syscall.rs `fault_signal`, line for line (it is not host-buildable;
        // a copy, so docs/test-map.md lists what rests on it as stand-in only):
        // no region MAPERR, a region that refuses the access ACCERR, an
        // allowed access the hardware still refuses SIGBUS; caught only by a
        // handler (> SIG_IGN) the thread does not block, FAULT_LIMIT times.
        let (sig, code) = match self.apps[i].as_ref().unwrap().space.find(va) {
            None => (signal::SIGSEGV, signal::SEGV_MAPERR),
            Some(v) if !access.allowed(v.prot) => (signal::SIGSEGV, signal::SEGV_ACCERR),
            Some(_) => (signal::SIGBUS, signal::BUS_ADRERR),
        };
        let app = self.apps[i].as_mut().unwrap();
        let action = app.sig.action(sig);
        app.thread.faults += 1;
        if action.handler > signal::SIG_IGN && app.thread.blocked & signal::bit(sig) == 0 && app.thread.faults <= signal::FAULT_LIMIT {
            app.delivered.push((sig, action.handler as u32));
            return Touched::Signal(sig, code);
        }
        crate::log!("{} (pid {}): bad memory access ({:?}) at {:#x}", app.name, app.pid, access, va);
        self.end(i, 139);
        Touched::Ended(139)
    }

    /// device.rs `system`: a command written to /dev/violet/sys.
    fn host_twin_bundle(&self, name: &str) -> Option<&[u8]> {
        if !super::twin::is_mirrorable_bundle_name(name) {
            return None;
        }
        let e = self.store.entries.iter().find(|e| e.name == name)?;
        if e.package || !e.bundle {
            return None;
        }
        let raw = self.store.bundle_archives.iter().find(|(n, _)| n == name).map(|(_, b)| b.as_slice())?;
        if raw.is_empty() || raw.len() > super::twin::MAX_TWIN_BUNDLE_BYTES as usize {
            return None;
        }
        let path = super::appstore::app_path(name);
        if !self.fs.stat(&path).is_some_and(|st| st.mode & super::fs::S_IFMT == super::fs::S_IFDIR) {
            return None;
        }
        Some(raw)
    }

    /// Mirror of `device.rs::system_bytes`: serves binary `twin-apps read` frames
    /// for built-in `/apps/agent` and delegates all text commands to `system`.
    pub fn system_bytes(&mut self, i: usize, line: &str) -> Vec<u8> {
        if self.apps[i].as_ref().is_some_and(|a| a.confined) {
            return b"error confined\n".to_vec();
        }
        // confine.rs `confine`
        if line.trim() == "confine" {
            use super::confine::{keeps, Held};
            let app = self.apps[i].as_mut().unwrap();
            let what = |f: &File| if matches!(f, File::Device { node, .. } if node == "sys") { Held::Sys } else { Held::Other };
            let Some(kept) = keeps(app.fds.iter().enumerate().filter_map(|(n, f)| f.as_ref().map(|f| (n, what(f))))) else {
                return b"error holds more than pipes\n".to_vec();
            };
            for (_, f) in app.fds.iter_mut().enumerate().filter(|(n, _)| !kept.contains(n)) {
                *f = None;
            }
            app.confined = true;
            return b"ok\n".to_vec();
        }
        let Some(cmd) = super::sysui::Command::parse(line) else { return super::sysui::NO_WORD.as_bytes().to_vec() };
        let mut words = cmd.words();
        if cmd.verb == "twin-apps" && words.next() == Some("read") {
            let image_agent = self.apps[i].as_ref().is_some_and(|a| {
                !a.new_hash && !self.fs.from_layer(&a.path) && a.path == super::INSTALLER
            });
            if self.sys_refused(i, &cmd).is_err() || !image_agent {
                return b"ERR\n".to_vec();
            }
            let (Some(name), Some(off_s), Some(len_s), None) = (words.next(), words.next(), words.next(), words.next()) else {
                return b"ERR\n".to_vec();
            };
            let (Ok(offset), Ok(req_len)) = (off_s.parse::<usize>(), len_s.parse::<usize>()) else {
                return b"ERR\n".to_vec();
            };
            if req_len > super::twin::MAX_TWIN_BUNDLE_READ_BYTES {
                return b"ERR\n".to_vec();
            }
            let Some(raw) = self.host_twin_bundle(name) else {
                return b"ERR\n".to_vec();
            };
            if offset > raw.len() {
                return b"ERR\n".to_vec();
            }
            let end = (offset + req_len).min(raw.len());
            let bytes = &raw[offset..end];
            let mut out = Vec::with_capacity(8 + bytes.len());
            out.extend_from_slice(b"OK\0\0");
            out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            out.extend_from_slice(bytes);
            return out;
        }
        self.system(i, line).into_bytes()
    }

    pub fn system(&mut self, i: usize, line: &str) -> String {
        // device.rs `system`: the line's words, split once.
        let Some(cmd) = super::sysui::Command::parse(line) else { return String::from(super::sysui::NO_WORD) };
        // The capability each command needs (policy.rs `sys_cap`).
        let sys = match self.sys_refused(i, &cmd) {
            Ok(sys) => sys,
            Err(refused) => return refused,
        };
        // Who may give it, in front or not, locked or not (sysui.rs `may`).
        if let Err(refused) = self.ui_may(i, &cmd, sys) {
            return String::from(refused);
        }
        let mut words = cmd.words();
        let verb = cmd.verb;
        match verb {
            "home" => {
                if self.foreground == Some(i) {
                    // (device.rs: it wants something of Home, which has to be in front for it)
                    let pid = self.apps[i].as_ref().map_or(0, |a| a.pid);
                    if self.fs.stat("/tmp/.faceplate-open").is_some() {
                        self.places.over(pid);
                    }
                    // moving.rs `hand_to_home`, `moved`: back onto the page it came out of, or home
                    let page = if let super::places::Way::Page { of, .. } = self.way_of(i) { self.apps.iter().position(|a| a.as_ref().is_some_and(|a| a.pid == of)) } else { None };
                    if page.is_some() {
                        self.places.over(pid);
                    }
                    self.set_foreground(page.or(self.home.filter(|&h| h != i)));
                }
                String::from("ok\n")
            }
            // device.rs `picture_of`: the same tests; what the application looks like is one colour here.
            "picture" => {
                let (Some(name), None) = (words.next(), words.next()) else { return String::from("error usage: picture NAME\n") };
                let path = alloc::format!("/apps/{name}");
                let runs = (0..super::MAX_APPS).find(|&n| self.apps[n].as_ref().is_some_and(|a| a.path == path));
                // (`put_here`; no system brings an application of the image anew here)
                let put_here = |n: usize| self.apps[n].as_ref().is_some_and(|a| self.fs.from_layer(&a.path));
                if !self.holds_path(i, "/tmp/.app-picture", false) || runs.is_some_and(|n| !put_here(n)) {
                    return String::from("error not allowed\n");
                }
                let _ = self.fs.unlink("/tmp/.app-picture", false);
                match runs.map(|n| self.apps[n].as_ref().unwrap().frame_color) {
                    None => String::from("error it does not run\n"),
                    Some(None) => String::from("error it has drawn nothing\n"),
                    Some(Some(color)) => {
                        self.fs.replace("/tmp/.app-picture", &color.to_le_bytes().repeat(360 * 800), 0);
                        String::from("ok 360 800\n")
                    }
                }
            }
            // device.rs `open-here`: the same tests, and then as Home opens it.
            "open-here" => {
                let (name, here) = (words.next().unwrap_or(""), super::places::Spot::read(&mut words));
                let (Some(_), Some(here), None) = (self.home.filter(|&h| h != i), here, words.next()) else { return String::from("error usage: open-here NAME X Y W H CORNER EDGE\n") };
                let listed = String::from_utf8_lossy(self.fs.contents("/apps/.home").unwrap_or(&[])).lines().any(|l| l.split_once('\t').is_some_and(|(n, _)| n == name));
                if !self.holds_path(i, "/tmp/.faceplate-open", true) || !listed && name != "agent" {
                    return String::from("error not allowed\n");
                }
                let (path, of) = (alloc::format!("/apps/{name}"), self.apps[i].as_ref().map_or(0, |a| a.pid));
                let runs = (0..super::MAX_APPS).find(|&n| self.apps[n].as_ref().is_some_and(|a| a.path == path));
                match runs.map_or_else(|| self.launch(&path, None), Ok) {
                    Ok(n) => {
                        let owner = self.apps[n].as_ref().unwrap().pid;
                        self.places.opens(owner, super::places::Asks { pid: of, front: true, here: Some(here), ..Default::default() }, clock::now_ns());
                        self.set_foreground(Some(n));
                        String::from("ok\n")
                    }
                    Err(e) => alloc::format!("error {}\n", e),
                }
            }
            "open" | "launch" => match words.next() {
                Some(path) => {
                    // (device.rs: one that runs is only brought to the front)
                    let runs = (0..super::MAX_APPS).find(|&n| verb == "open" && self.apps[n].as_ref().is_some_and(|a| a.path == path));
                    let front = self.foreground == Some(i) && self.focused;
                    let sign = if self.home == Some(i) && front { super::app_motion::Tile::read(&mut words) } else { None };
                    let (pid, edge) = self.apps[i].as_ref().map_or((0, false), |a| (a.pid, a.path == "/apps/topedge"));
                    // (what is opened runs as itself, whoever asks: only an execve does not, manifest.rs `exec_identity`)
                    match runs.map_or_else(|| self.launch(path, None), Ok) {
                        Ok(n) if self.foreground == Some(n) => String::from("ok\n"),
                        Ok(n) => {
                            // moving.rs `bring_moving`
                            let owner = self.apps[n].as_ref().unwrap().pid;
                            if verb == "open" {
                                self.places.opens(owner, super::places::Asks { pid, front, edge, sign, here: None }, clock::now_ns());
                            }
                            self.set_foreground(Some(n));
                            String::from("ok\n")
                        }
                        Err(e) => alloc::format!("error {}\n", e),
                    }
                }
                None => String::from("error\n"),
            },
            // topedge.rs `top_command`: what is said there, and what a person answers to it.
            "top" if words.clone().next() == Some("copied") => {
                let pid = self.apps[i].as_ref().map_or(0, |a| a.pid);
                match self.said.copied(pid, &words.skip(1).collect::<Vec<_>>().join(" "), clock::now_ns()) {
                    Ok(line) => {
                        self.told.extend(line);
                        String::from("ok\n")
                    }
                    Err(e) => String::from(e),
                }
            }
            "top" if matches!(words.clone().next(), Some("say" | "tell")) => {
                let (say, text) = (words.next() == Some("say"), words.collect::<Vec<_>>().join(" "));
                let (pid, key) = (self.apps[i].as_ref().map_or(0, |a| a.pid), text.split(' ').next().unwrap_or(""));
                if say {
                    self.said.say(pid, key, &text);
                    return String::from("ok\n");
                }
                let Some(who) = self.said.of(key) else { return String::from("error nobody\n") };
                self.places.answered(who, text.split(' ').nth(1).unwrap_or(""), clock::now_ns());
                String::from("ok\n")
            }
            "get" => match words.next().filter(|k| setting_key(k)) {
                Some(key) => alloc::format!("{}\n", self.setting(key).unwrap_or_default()),
                None => String::from("error\n"),
            },
            "set" => match (words.next().filter(|k| setting_key(k)), words.next()) {
                (Some(key), Some(value)) if value.len() <= 64 && words.next().is_none() => {
                    let mut lines: Vec<String> = self.settings_text().lines().filter(|l| l.split_once('=').map_or(false, |(k, _)| k != key)).map(String::from).collect();
                    lines.push(alloc::format!("{}={}", key, value));
                    let text = lines.join("\n") + "\n";
                    match self.fs.writable(super::manifest::SETTINGS, true, true, 0) {
                        Some(f) if text.len() <= 4096 => {
                            f.extend_from_slice(text.as_bytes());
                            String::from("ok\n")
                        }
                        _ => String::from("error\n"),
                    }
                }
                _ => String::from("error\n"),
            },
            "front" => {
                let image_agent = self.apps[i].as_ref().is_some_and(|a| {
                    !a.new_hash && !self.fs.from_layer(&a.path) && a.path == super::INSTALLER
                });
                if !image_agent {
                    return String::from("error only the agent may query the foreground app\n");
                }
                if !self.focused || trusted_ui::locked() || trusted_ui::covers() || trusted_ui::with(|s| s.asleep) {
                    return String::from("error unavailable\n");
                }
                let front = self.foreground.and_then(|f| self.apps[f].as_ref()).map_or("apps", |a| a.name.as_str());
                if words.next() == Some("home-ready") {
                    return String::from(if front == "home" && self.fs.with("/tmp/.home-tiles", |d| !d.is_empty()) == Some(true) { "ok ready\n" } else { "pending\n" });
                }
                alloc::format!("ok {}\n", front)
            }
            // device.rs `system` ("ui-tree") + `sys_ui_tree`.
            "ui-tree" => {
                let image_agent = self.apps[i].as_ref().is_some_and(|a| {
                    !a.new_hash && !self.fs.from_layer(&a.path) && a.path == super::INSTALLER
                });
                if !image_agent {
                    return String::from("error only the agent may query ui-tree\n");
                }
                self.sys_ui_tree()
            }
            #[cfg(fogona_vulkan)]
            "game-trust" => self.game_trust_command(words),
            "screen-access" => {
                let app = self.apps[i].as_ref().unwrap();
                let image = !app.new_hash && !self.fs.from_layer(&app.path);
                self.screen_access_command(app.pid, [super::SETTINGS_APP, "/apps/myviolet", super::INSTALLER].map(|p| image && app.path == p), words)
            }
            "screen-share" => match words.next() {
                Some("stop") => {
                    trusted_ui::screen_share_revoke();
                    self.cancel_display_capture();
                    let _ = self.fs.unlink("/tmp/.agent-screen", false);
                    String::from("ok\n")
                }
                Some("status") => match trusted_ui::screen_share_active() {
                    Some((_, owner, one_shot)) => alloc::format!("active {} {}\n", owner, if one_shot { "once" } else { "app" }),
                    None => String::from("off\n"),
                },
                _ => String::from("error usage: screen-share stop|status\n"),
            },
            "screenshot" => {
                let image_agent = self.apps[i].as_ref().is_some_and(|a| {
                    !a.new_hash && !self.fs.from_layer(&a.path) && a.path == super::INSTALLER
                });
                if !image_agent {
                    return String::from("error only the agent sees and touches the screen\n");
                }
                if words.clone().next() == Some("display") {
                    words.next();
                    let requester = self.apps[i].as_ref().unwrap().pid;
                    return self.screenshot_display(requester, words);
                }
                let _ = self.fs.unlink("/tmp/.agent-screen", false);
                trusted_ui::screen_share_revoke();
                String::from("error denied\n")
            }
            "twin-apps" => {
                let image_agent = self.apps[i].as_ref().is_some_and(|a| {
                    !a.new_hash && !self.fs.from_layer(&a.path) && a.path == super::INSTALLER
                });
                if !image_agent {
                    return String::from("error only the agent may list twin apps\n");
                }
                if let Some(sub) = words.next() {
                    if sub == "stat" {
                        let (Some(name), None) = (words.next(), words.next()) else {
                            return String::from("error usage: twin-apps stat NAME\n");
                        };
                        let Some(raw) = self.host_twin_bundle(name) else {
                            return String::from("error not found\n");
                        };
                        return alloc::format!("ok {} 0\n", raw.len());
                    }
                    return String::from("error invalid twin-apps subcommand\n");
                }
                let mut paths: alloc::collections::BTreeSet<String> = alloc::collections::BTreeSet::new();
                for e in &self.store.entries {
                    if e.package {
                        continue;
                    }
                    if e.bundle {
                        if self.host_twin_bundle(&e.name).is_some() {
                            paths.insert(super::appstore::app_path(&e.name));
                        }
                        continue;
                    }
                    let p = super::appstore::app_path(&e.name);
                    if super::twin::is_mirrorable_app_path(&p) && self.fs.stat(&p).is_some() {
                        paths.insert(p);
                    }
                }
                for meta in [super::appstore::TITLES, super::manifest::MANIFESTS] {
                    if super::twin::is_mirrorable_app_path(meta)
                        && self.fs.stat(meta).is_some_and(|st| st.mode & super::fs::S_IFMT == super::fs::S_IFREG)
                    {
                        paths.insert(String::from(meta));
                    }
                }
                let mut out = String::new();
                for p in paths {
                    out.push_str(&p);
                    out.push('\n');
                }
                out
            }
            "auto-internet" => self.auto_internet(i, words.next()),
            "passcode" | "usb" | "lock" | "consent" | "notify" | "notifications" => self.ui_sys(i, verb, line),
            // device.rs: "shield-agent" is off unless the Mac link is on;
            // guard.rs `shield_link_sys` (the Sentinel's link is not here).
            "shield-agent" if !self.shield.link => String::from("error off"),
            "shield-link" => {
                let mut on = self.shield.link;
                let fs = &mut self.fs;
                let answer = super::shield::link_sys(&mut on, words.next(), |text| match fs.writable(super::shield::LINK_FILE, true, true, 0) {
                    Some(f) => {
                        f.extend_from_slice(text);
                        true
                    }
                    None => false,
                });
                self.shield.link = on;
                answer
            }
            "shield" => alloc::format!("on={} linked=0 rules={} frozen=- warnings=0\n", self.shield.link as u32, self.shield.active()),
            "wakelock" | "wakelocks" | "power" if crate::kernel::ipc::served(sys::SLOT_RUNTIME) => {
                let (pid, name) = self.apps[i].as_ref().map(|a| (a.pid, a.name.clone())).unwrap();
                super::powerctl::command(pid, &name, line)
            }
            "update" => {
                let path = self.apps[i].as_ref().map_or(String::new(), |a| a.path.clone());
                let replaced = self.fs.from_layer(&path);
                super::update::command(&path, replaced, &mut self.fs, words)
            }
            "diary" => self.diary_text(),
            "memory" => {
                let mut out = self.lifecycle_report((!self.holds(i, Cap::System)).then_some(i));
                out.push('\n');
                out
            }
            "api" => alloc::format!("level={}\n", super::abi::API_LEVEL),
            // A command the policy and the trusted UI let through and that
            // this stand-in does not carry out.
            _ => String::from("ok\n"),
        }
    }
    /// device.rs `sys_ui_tree`: aggregate live compositor/lock/foreground state with
    /// `/tmp/.ui-tree-<app>.json` (or `/tmp/.home-tiles` fallback for Home), omitting
    /// `"tree"` whenever locked, covered by trusted UI, asleep, or unfocused.
    pub fn sys_ui_tree(&self) -> String {
        use core::fmt::Write as _;
        const WIDTH: usize = crate::kernel::WIDTH;
        const HEIGHT: usize = crate::kernel::HEIGHT;
        const HOME_TILES: &str = "/tmp/.home-tiles";
        let fg_app = self
            .foreground
            .and_then(|f| self.apps[f].as_ref())
            .map_or("home", |a| a.name.as_str());
        let active_app = if fg_app.is_empty() || fg_app == "apps" { "home" } else { fg_app };
        let locked = trusted_ui::locked();
        let covers = trusted_ui::covers();
        let asleep = trusted_ui::with(|s| s.asleep);
        let focused = self.focused;
        let frame_seq = 0u32;
        let expose_tree = focused && !locked && !covers && !asleep;

        let app_tree: Option<String> = if expose_tree {
            let mut tree_path = String::with_capacity(24 + active_app.len());
            tree_path.push_str("/tmp/.ui-tree-");
            tree_path.push_str(active_app);
            tree_path.push_str(".json");

            self.fs.contents(&tree_path).and_then(|bytes| {
                if bytes.len() <= 24 * 1024 {
                    core::str::from_utf8(bytes)
                        .ok()
                        .map(|s| s.trim())
                        .filter(|s| is_valid_json_object(s))
                        .map(String::from)
                } else {
                    None
                }
            })
        } else {
            None
        };

        let mut out = String::with_capacity(256 + app_tree.as_ref().map_or(256, |s| s.len()));
        out.push_str("{\"ok\":true,\"schema\":\"violet.ui_tree.v1\",\"active_app\":\"");
        for ch in active_app.chars() {
            if ch == '"' || ch == '\\' { out.push('\\'); }
            out.push(ch);
        }
        let _ = core::write!(
            &mut out,
            "\",\"focused\":{},\"locked\":{},\"covers\":{},\"asleep\":{},\"frame_seq\":{},\"screen\":[{},{}]",
            focused, locked, covers, asleep, frame_seq, WIDTH, HEIGHT
        );
        if expose_tree {
            if let Some(raw_tree) = app_tree {
                out.push_str(",\"tree\":");
                out.push_str(&raw_tree);
            } else if active_app == "home" {
                let synth: Option<String> = self.fs.contents(HOME_TILES).and_then(|bytes| {
                    let text = core::str::from_utf8(bytes).ok()?;
                    let mut s = String::from("{\"schema\":\"violet.ui_tree.v1\",\"app\":\"home\",\"screen\":[720,1600],\"elements\":[");
                    let mut first = true;
                    for line in text.lines() {
                        let mut it = line.split_whitespace();
                        let Some(path) = it.next() else { continue };
                        let Some(pkg) = path.strip_prefix("/apps/") else { continue };
                        let (Some(x), Some(y), Some(w), Some(h)) = (
                            it.next().and_then(|v| v.parse::<i32>().ok()),
                            it.next().and_then(|v| v.parse::<i32>().ok()),
                            it.next().and_then(|v| v.parse::<i32>().ok()),
                            it.next().and_then(|v| v.parse::<i32>().ok()),
                        ) else { continue };
                        if !first { s.push(','); }
                        first = false;
                        let visible = w > 0 && h > 0 && x + w > 0 && x < WIDTH as i32 && y + h > 0 && y < HEIGHT as i32;
                        let _ = core::write!(
                            &mut s,
                            "{{\"id\":\"tile.{pkg}\",\"role\":\"app_tile\",\"package\":\"{pkg}\",\"label\":\"{pkg}\",\"rect\":[{x},{y},{w},{h}],\"visible\":{visible}}}"
                        );
                    }
                    s.push_str("]}");
                    Some(s)
                });
                if let Some(s) = synth {
                    out.push_str(",\"tree\":");
                    out.push_str(&s);
                }
            }
        }
        out.push_str("}\n");
        out
    }

    fn settings_text(&self) -> String {
        self.fs.contents(super::manifest::SETTINGS).map(|d| String::from_utf8_lossy(d).into_owned()).unwrap_or_default()
    }
    pub(super) fn setting(&self, key: &str) -> Option<String> {
        self.settings_text().lines().find_map(|l| l.split_once('=').filter(|(k, _)| *k == key).map(|(_, v)| String::from(v)))
    }
}

/// Mirror of `runtime/open/device.rs::is_valid_json_object`.
fn is_valid_json_object(s: &str) -> bool {
    const MAX_DEPTH: usize = 32;
    struct Parser<'a> {
        b: &'a [u8],
        i: usize,
        depth: usize,
    }
    fn hex_val(b: u8) -> Option<u16> {
        match b {
            b'0'..=b'9' => Some(u16::from(b - b'0')),
            b'a'..=b'f' => Some(u16::from(b - b'a' + 10)),
            b'A'..=b'F' => Some(u16::from(b - b'A' + 10)),
            _ => None,
        }
    }
    impl<'a> Parser<'a> {
        fn peek(&self) -> Option<u8> {
            self.b.get(self.i).copied()
        }
        fn next(&mut self) -> Option<u8> {
            let c = self.peek()?;
            self.i += 1;
            Some(c)
        }
        fn skip_ws(&mut self) {
            while self.peek() == Some(b' ') {
                self.i += 1;
            }
        }
        fn hex4(&mut self) -> Option<u16> {
            let mut v = 0u16;
            for _ in 0..4 {
                v = (v << 4) | hex_val(self.next()?)?;
            }
            Some(v)
        }
        fn eat(&mut self, lit: &[u8]) -> bool {
            if self.b[self.i..].starts_with(lit) {
                self.i += lit.len();
                true
            } else {
                false
            }
        }
        fn string(&mut self) -> bool {
            if self.next() != Some(b'"') {
                return false;
            }
            while let Some(c) = self.next() {
                match c {
                    b'"' => return true,
                    b'\\' => match self.next() {
                        Some(b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't') => {}
                        Some(b'u') => {
                            let Some(code) = self.hex4() else { return false };
                            if (0xD800..=0xDBFF).contains(&code) {
                                if self.next() != Some(b'\\') || self.next() != Some(b'u') {
                                    return false;
                                }
                                let Some(low) = self.hex4() else { return false };
                                if !(0xDC00..=0xDFFF).contains(&low) {
                                    return false;
                                }
                            } else if (0xDC00..=0xDFFF).contains(&code) {
                                return false;
                            }
                        }
                        _ => return false,
                    },
                    c if c < 0x20 => return false,
                    _ => {}
                }
            }
            false
        }
        fn number(&mut self) -> bool {
            if self.peek() == Some(b'-') {
                self.i += 1;
            }
            match self.next() {
                Some(b'0') => {}
                Some(b'1'..=b'9') => {
                    while matches!(self.peek(), Some(b'0'..=b'9')) {
                        self.i += 1;
                    }
                }
                _ => return false,
            }
            if self.peek() == Some(b'.') {
                self.i += 1;
                if !matches!(self.next(), Some(b'0'..=b'9')) {
                    return false;
                }
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.i += 1;
                }
            }
            if matches!(self.peek(), Some(b'e' | b'E')) {
                self.i += 1;
                if matches!(self.peek(), Some(b'+' | b'-')) {
                    self.i += 1;
                }
                if !matches!(self.next(), Some(b'0'..=b'9')) {
                    return false;
                }
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.i += 1;
                }
            }
            true
        }
        fn array(&mut self) -> bool {
            if self.next() != Some(b'[') || self.depth >= MAX_DEPTH {
                return false;
            }
            self.depth += 1;
            self.skip_ws();
            if self.peek() == Some(b']') {
                self.i += 1;
                self.depth -= 1;
                return true;
            }
            loop {
                if !self.value() {
                    return false;
                }
                self.skip_ws();
                match self.next() {
                    Some(b',') => self.skip_ws(),
                    Some(b']') => {
                        self.depth -= 1;
                        return true;
                    }
                    _ => return false,
                }
            }
        }
        fn object(&mut self) -> bool {
            if self.next() != Some(b'{') || self.depth >= MAX_DEPTH {
                return false;
            }
            self.depth += 1;
            self.skip_ws();
            if self.peek() == Some(b'}') {
                self.i += 1;
                self.depth -= 1;
                return true;
            }
            loop {
                if !self.string() {
                    return false;
                }
                self.skip_ws();
                if self.next() != Some(b':') {
                    return false;
                }
                self.skip_ws();
                if !self.value() {
                    return false;
                }
                self.skip_ws();
                match self.next() {
                    Some(b',') => self.skip_ws(),
                    Some(b'}') => {
                        self.depth -= 1;
                        return true;
                    }
                    _ => return false,
                }
            }
        }
        fn value(&mut self) -> bool {
            match self.peek() {
                Some(b'{') => self.object(),
                Some(b'[') => self.array(),
                Some(b'"') => self.string(),
                Some(b'-' | b'0'..=b'9') => self.number(),
                Some(b't') => self.eat(b"true"),
                Some(b'f') => self.eat(b"false"),
                Some(b'n') => self.eat(b"null"),
                _ => false,
            }
        }
    }
    if s.is_empty() || s.as_bytes().iter().any(|&b| b < 0x20) {
        return false;
    }
    let mut p = Parser { b: s.as_bytes(), i: 0, depth: 0 };
    p.object() && p.i == p.b.len()
}
