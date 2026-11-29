//! /data: files that survive a restart. They are kept by the Storage
//! service in a filesystem of its own (services/storage/vfs.rs on VioletFS):
//! folders, names of up to 255 bytes, files as large as memory holds. The runtime loads
//! them at startup and writes a file back after it changes: whole, so a
//! power cut leaves the old file or the new one. fsync, fdatasync and sync
//! write back and commit at once and say whether it worked (`fsync`). A
//! rename is the new name first, then the old one goes: a cut between them
//! leaves both names.
//!
//! What is sent when, what happens when a save fails and what a sync
//! reports is decided in services/storage/writeback.rs, which the host tests
//! run against the real Storage server; this file is its link to the runtime.
use crate::log;
use crate::protocol::*;
use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;

use super::fs::Fs;

#[path = "../../services/storage/writeback.rs"]
mod writeback;
use writeback::proto::{answer_raw, encode_raw, KeyInfo, Req, ENTROPY, REPLY, UNLOCK, VFS};
use writeback::proto::{APPS_CHECK, APPS_SEAL, DISK_INFO};
use writeback::{Limiter, Port, Reply, Saver, View, Why};

pub const DIR: &str = "/data";
/// The 64 KiB window shared with Storage (also appstore.rs's; one at a time).
const WINDOW: *mut u8 = 0x0913_0000 as *mut u8;

// The runtime is one thread; these are touched only from its loop.
static mut SAVER: Saver = Saver::new();
static mut LIMIT: Limiter = Limiter::new();
fn saver() -> &'static mut Saver {
    unsafe { &mut *core::ptr::addr_of_mut!(SAVER) }
}

/// The background write-back's request on its way to Storage (its
/// Runtime ticket: Runtime's Storage lane makes the call while this
/// process's loop goes on serving apps), and its answer once Storage gave
/// it, kept until the write-back takes it. The window is that request's
/// until then: every other user of it waits first (`settle`).
static mut TICKET: Option<u32> = None;
static mut LANDED: Option<Reply> = None;

/// The answer to a request through the window, from Runtime's answer `p`.
fn reply_of(p: &Message, len: &mut usize) -> Reply {
    let mut a = unsafe { answer_raw(WINDOW) };
    match p.op {
        OK => *len = a.len,
        // Storage has no disk at all (a disk with no room for a data
        // volume, or whose volume is not where it was made, is ENODEV).
        OFFLINE => a.status = writeback::ENXIO,
        _ => a.status = super::syscall::EIO,
    }
    Reply { status: a.status, epoch: a.epoch, value: a.value, more: a.more }
}

/// Wait for the background write-back's request on its way, if there is
/// one, and keep its answer for the write-back: the window is free after.
/// Everything else that uses the window calls this first (appstore.rs,
/// update.rs, the synchronous requests here).
pub fn settle() {
    let Some(ticket) = (unsafe { TICKET.take() }) else { return };
    let p = loop {
        let p = Message::new(POLL, 0, ticket).call(super::sys::SLOT_RUNTIME);
        if p.op != BUSY {
            break p;
        }
        super::sys::pause();
    };
    let r = reply_of(&p, &mut 0);
    unsafe { LANDED = Some(r) };
}

/// Storage's filesystem server, through Runtime and the window.
struct Storage(usize);
impl Port for Storage {
    fn call(&mut self, r: &Req, path: &[u8], data: &[u8]) -> Reply {
        settle();
        self.0 = 0;
        let n = unsafe { encode_raw(WINDOW, r, path, data) };
        let mut p = Message::new(EXECUTE, APPSTORE, VFS).with_arg(n as u32).call(super::sys::SLOT_RUNTIME);
        if p.op == OK {
            let ticket = p.value;
            loop {
                p = Message::new(POLL, 0, ticket).call(super::sys::SLOT_RUNTIME);
                if p.op != BUSY {
                    break;
                }
                super::sys::pause();
            }
        }
        reply_of(&p, &mut self.0)
    }
    /// The background pass: hand the request to Runtime and return; the
    /// answer is polled once per pass (`answer`).
    fn send(&mut self, r: &Req, path: &[u8], data: &[u8]) -> bool {
        settle();
        if unsafe { LANDED.is_some() } {
            return false; // an answer the write-back has not taken: it asks synchronously
        }
        self.0 = 0;
        let n = unsafe { encode_raw(WINDOW, r, path, data) };
        let p = Message::new(EXECUTE, APPSTORE, VFS).with_arg(n as u32).call(super::sys::SLOT_RUNTIME);
        if p.op == OK {
            unsafe { TICKET = Some(p.value) };
        } else {
            let r = reply_of(&p, &mut 0);
            unsafe { LANDED = Some(r) };
        }
        true
    }
    fn answer(&mut self) -> Option<Reply> {
        if let Some(r) = unsafe { LANDED.take() } {
            return Some(r);
        }
        let ticket = unsafe { TICKET }?;
        let p = Message::new(POLL, 0, ticket).call(super::sys::SLOT_RUNTIME);
        if p.op == BUSY {
            return None;
        }
        unsafe { TICKET = None };
        Some(reply_of(&p, &mut 0))
    }
    fn finish(&mut self) -> Reply {
        settle();
        unsafe { LANDED.take() }.unwrap_or(Reply { status: super::syscall::EIO, epoch: 0, value: 0, more: false })
    }
    fn data(&self) -> &[u8] {
        unsafe { core::slice::from_raw_parts(WINDOW.add(REPLY), self.0) }
    }
}
/// The installed apps' extent (appstore.rs `Medium`): its sectors through
/// the same window, moved by Storage (mount.rs `apps`), and the directory's
/// tag (APPS_SEAL, APPS_CHECK) as filesystem requests.
pub struct AppWindow;
const APP_WINDOW_SECTORS: u32 = super::appstore::WINDOW_SECTORS;
/// One request to Storage through Runtime, waiting for its answer.
fn app_call(op: u32, first: u32, count: u32) -> Message {
    settle();
    let m = Message::new(op, APPSTORE, first).with_arg(count);
    let r = m.call(super::sys::SLOT_RUNTIME);
    if r.op != OK {
        return r;
    }
    loop {
        let p = Message::new(POLL, 0, r.value).call(super::sys::SLOT_RUNTIME);
        if p.op != BUSY {
            return p;
        }
        super::sys::pause();
    }
}
impl super::appstore::Medium for AppWindow {
    fn sectors(&mut self) -> u32 {
        let r = app_call(GET, 0, 0);
        if r.op == OK { r.value } else { 0 }
    }
    fn read(&mut self, first: u32, count: u32, out: &mut Vec<u8>) -> bool {
        let mut at = 0;
        while at < count {
            let n = (count - at).min(APP_WINDOW_SECTORS);
            if app_call(GET, first + at, n).op != OK {
                return false;
            }
            let bytes = unsafe { core::slice::from_raw_parts(WINDOW, n as usize * 512) };
            out.extend_from_slice(bytes);
            at += n;
        }
        true
    }
    fn write(&mut self, first: u32, data: &[u8]) -> bool {
        // The window is free of the background write-back's request first.
        settle();
        for (k, chunk) in data.chunks(APP_WINDOW_SECTORS as usize * 512).enumerate() {
            let n = ((chunk.len() + 511) / 512) as u32;
            unsafe {
                core::ptr::copy_nonoverlapping(chunk.as_ptr(), WINDOW, chunk.len());
                core::ptr::write_bytes(WINDOW.add(chunk.len()), 0, n as usize * 512 - chunk.len());
            }
            if app_call(EXECUTE, first + k as u32 * APP_WINDOW_SECTORS, n).op != OK {
                return false;
            }
        }
        true
    }
    fn flush(&mut self) -> bool {
        app_call(EXECUTE, 0, 0).op == OK
    }
    fn seal(&mut self, generation: u32, digest: &[u8; 32]) -> Option<[u8; 32]> {
        let mut d = [0u8; 36];
        d[..4].copy_from_slice(&generation.to_le_bytes());
        d[4..].copy_from_slice(digest);
        let mut port = Storage(0);
        let a = port.call(&Req { op: APPS_SEAL, ..Req::default() }, b"", &d);
        (a.status == 0).then(|| port.data().get(..32).and_then(|t| t.try_into().ok())).flatten()
    }
    fn check(&mut self, generation: u32, digest: &[u8; 32], tag: Option<&[u8; 32]>) -> Option<(u64, u32, bool)> {
        let mut d = [0u8; 68];
        d[..4].copy_from_slice(&generation.to_le_bytes());
        d[4..36].copy_from_slice(digest);
        let n = match tag {
            Some(t) => {
                d[36..].copy_from_slice(t);
                68
            }
            None => 36,
        };
        let mut port = Storage(0);
        let a = port.call(&Req { op: APPS_CHECK, ..Req::default() }, b"", &d[..n]);
        let r = port.data();
        (a.status == 0 && r.len() >= 8).then(|| (a.value, u32::from_le_bytes(r[..4].try_into().unwrap()), r[4] != 0))
    }
}

impl View for Fs {
    fn changed(&self) -> &BTreeSet<String> {
        &self.changed
    }
    fn set_changed(&mut self, path: &str, on: bool) {
        if on {
            self.changed.insert(String::from(path));
        } else {
            self.changed.remove(path);
        }
    }
    fn contents(&self, path: &str) -> Option<&[u8]> {
        Fs::contents(self, path)
    }
    fn is_dir(&self, path: &str) -> bool {
        Fs::is_dir(self, path)
    }
    fn mtime(&self, path: &str) -> u32 {
        self.stat(path).map_or(0, |s| s.mtime)
    }
    fn stored(&self, path: &str) -> Option<&[u8]> {
        self.stored.get(path).map(|d| &d[..])
    }
    fn renamed(&self, path: &str) -> bool {
        self.moved.contains(path)
    }
    fn removed(&mut self, path: &str) {
        self.moved.remove(path);
    }
    fn set_stored(&mut self, path: &str, data: Option<Vec<u8>>) {
        match data {
            Some(d) => self.stored.insert(String::from(path), d),
            None => self.stored.remove(path),
        };
    }
    fn loaded(&mut self, path: &str, file: Option<Vec<u8>>, mtime: u32) {
        match file {
            None => drop(self.mkdir(path)),
            Some(data) => {
                if let Some(f) = self.writable(path, true, true, mtime) {
                    *f = data;
                }
            }
        }
    }
}

/// Put everything Storage keeps into /data. True if all of it was read (or
/// Storage has no data volume at all): only then does a missing file mean
/// it is not stored, which the passcode depends on (trusted_ui.rs `boot`).
/// False: the volume is there and could not be read whole. /data then
/// holds what was read, and nothing is written back this run, so that the
/// volume is not written over with less than it has.
pub fn load(fs: &mut Fs) -> bool {
    let _ = fs.mkdir(DIR);
    let mut found = Err(0);
    // An error is tried again (Storage may be starting), unless it has no volume.
    for _ in 0..3 {
        found = saver().load(fs, &mut Storage(0));
        if !matches!(found, Err(e) if e != writeback::ENXIO) {
            break;
        }
        super::sys::pause();
    }
    fs.changed.clear();
    // Status -6: Storage has no data volume and nothing is kept. Any other
    // but 0: /data could not be read whole and nothing is written back.
    let status = found.err().unwrap_or(0);
    log!("/data: {} saved files, status {}", found.unwrap_or(0), status);
    status == 0 || status == writeback::ENXIO
}

/// Write back every changed file now, however long it takes (the runtime's
/// own saves: settings, grants). True if all of them are on the volume and
/// committed when it returns.
pub fn sync(fs: &mut Fs) -> bool {
    loop {
        match saver().sync(fs, &mut Storage(0), None).0 {
            Err(Why::Later) => {}
            r => return r.is_ok(),
        }
    }
}

/// fsync and fdatasync of the file or directory at `scope`, or sync (None),
/// for app `app`: write back what is in scope and changed, and commit.
/// `Now(result)` is the call's answer at once; `Later(id)`: the thread waits
/// (mod.rs Wait::Sync) and `answer(id, app)` has its result after a pass of
/// the loop heard Storage commit it, while the loop serves every other call.
///   0        every file in scope is on the volume as it is now, durably
///   EIO      Storage failed, or /data could not be read at startup
///   ENOSPC   the volume is full; EDQUOT: the file's owner is at its quota.
///            The file is not stored (an older version may be), and a
///            failed save is tried again.
///   EINTR    not finished: one call sends a bounded number of requests, and
///            an app that has used up its allowance is not served until it is
///            back within it. Call again.
/// The allowance (writeback::Limiter) keeps one app's syncs from taking
/// more than a part of Storage's time.
pub enum Sync {
    Now(i32),
    Later(u32),
}
static mut NEXT_WANT: u32 = 0;
pub fn fsync(fs: &mut Fs, scope: Option<&str>, app: usize, now_ns: u64) -> Sync {
    if scope.is_some_and(|s| s != DIR && !s.starts_with("/data/")) {
        return Sync::Now(0); // nothing outside /data is ever stored
    }
    let limit = unsafe { &mut *core::ptr::addr_of_mut!(LIMIT) };
    if !limit.ready(app, now_ns) {
        return Sync::Now(Why::Later as i32);
    }
    let id = unsafe {
        NEXT_WANT = NEXT_WANT.wrapping_add(1);
        NEXT_WANT
    };
    match saver().want(fs, id, scope) {
        Some(a) => Sync::Now(result(a, app, limit)),
        None => Sync::Later(id),
    }
}
/// The answer to the sync `id` of app `app`, once the write-back has it.
pub fn answer(id: u32, app: usize) -> Option<i32> {
    let a = saver().take_answer(id)?;
    let limit = unsafe { &mut *core::ptr::addr_of_mut!(LIMIT) };
    Some(result(a, app, limit))
}
fn result((r, used): writeback::Synced, app: usize, limit: &mut Limiter) -> i32 {
    limit.charge(app, used);
    // Why's numbers are the errors: EIO, ENOSPC, EDQUOT and EINTR.
    match r {
        Ok(()) => 0,
        Err(why) => why as i32,
    }
}
/// A sync waits for its answer: the loop runs the write-back every pass
/// and wakes soon.
pub fn wanted() -> bool {
    saver().wanted()
}

/// Is what changes in /data written back? (It was loaded whole and
/// Storage is well; false with no data volume.)
pub fn kept() -> bool {
    saver().ready()
}

/// Is something on its way to Storage? The loop should come round again soon.
pub fn busy() -> bool {
    saver().busy()
}
/// Is a write-back request with Storage now, its answer not yet heard? The
/// loop then asks for it every pass and wakes within a millisecond.
pub fn waiting() -> bool {
    saver().waiting()
}

/// One pass of the runtime's loop: one piece of the file being written
/// back (or a folder, or a removal), so a save never holds the runtime for
/// long, and the commit when the last has gone. The request goes to
/// Runtime's Storage lane and this returns at once; a later pass hears the
/// answer (writeback.rs `Port::send`), so apps' calls are served while
/// Storage writes.
pub fn flush(fs: &mut Fs) {
    saver().pass(fs, &mut Storage(0));
}

// ---- the volume key (services/storage/mount.rs) ----

fn info(k: &KeyInfo) -> super::sysui::Info {
    use super::sysui::State;
    let state = match k.state {
        writeback::proto::OPEN => State::Open,
        writeback::proto::LOCKED => State::Locked,
        writeback::proto::WRONG => State::Wrong,
        writeback::proto::WAIT => State::Wait,
        writeback::proto::UNSURE => State::Unsure,
        _ => State::Closed,
    };
    super::sysui::Info { state, pin_set: k.pin_set, alnum: k.alnum, failures: k.failures, iterations: k.iterations, wait: k.wait as u64, salt: k.salt }
}
fn closed() -> super::sysui::Info {
    super::sysui::Info { state: super::sysui::State::Closed, ..Default::default() }
}
fn key_call(op: u32, data: &[u8]) -> Option<super::sysui::Info> {
    let mut last = Err(0);
    // Tried again while Storage may be starting, as `load` does.
    for _ in 0..3 {
        last = writeback::key_call(&mut Storage(0), op, data);
        if !matches!(last, Err(e) if e != writeback::ENXIO) {
            break;
        }
        super::sys::pause();
    }
    match last {
        Ok((k, why)) => {
            if k.formatted {
                log!("/data: volume made");
            } else if k.state == writeback::proto::CLOSED {
                log!("/data: volume closed ({})", core::str::from_utf8(&why).unwrap_or("?"));
            }
            // The metadata check (services/storage/violetfs/seal.rs) when this opened it.
            match k.seal {
                1 => log!("/data: metadata checked against the integrity record"),
                2 => log!("/data: integrity record made (none was there)"),
                3 => log!("/data: integrity record made again: a build without integrity wrote /data since"),
                _ => {}
            }
            Some(info(&k))
        }
        // Storage has no disk at all: nothing was ever kept.
        Err(writeback::ENXIO) => None,
        Err(e) => {
            log!("/data: volume key request failed ({})", e);
            Some(closed())
        }
    }
}

/// Open the volume with the root key alone (the first call at boot): a
/// volume with no passcode opens, and a first boot makes one with these
/// random bytes (Storage has no generator: without a seeded one they are
/// zeros, and Storage makes no new volume with them). None: Storage has no
/// disk. The passcode's own requests (UNLOCK with a secret, SETPIN) are
/// Display's, where the passcode is typed; Storage refuses them from here
/// (services/storage/mount.rs `may`).
pub fn unlock(entropy: &mut super::entropy::Drbg) -> Option<super::sysui::Info> {
    let mut data = [0u8; ENTROPY];
    let _ = entropy.fill(&mut data);
    let r = key_call(UNLOCK, &data);
    wipe(&mut data);
    log_card();
    r
}

/// The eMMC's RPMB and boot partition facts, as the driver read them from
/// EXT_CSD at start (Storage's DISK_INFO; nothing on QEMU).
/// docs/hardware-root-of-trust.md reads this line.
fn log_card() {
    let mut port = Storage(0);
    let a = port.call(&Req { op: DISK_INFO, ..Req::default() }, b"", &[]);
    let c = port.data();
    if a.status != 0 || c.len() < 16 || c.iter().all(|b| *b == 0) {
        return;
    }
    log!(
        "storage: eMMC EXT_CSD rev {}, RPMB {} KiB (RPMB_SIZE_MULT {}), REL_WR_SEC_C {}, WR_REL_PARAM {:#04x}, PARTITION_SUPPORT {:#04x}, PARTITION_CONFIG {:#04x}, BOOT_SIZE_MULT {}, BOOT_WP {:#04x}, BOOT_WP_STATUS {:#04x}, PARTITION_SETTING_COMPLETED {}, USER_WP {:#04x}, PRE_EOL {}, life {}/{}",
        c[0], c[1] as u32 * 128, c[1], c[2], c[3], c[4], c[5], c[6], c[7], c[8], c[9], c[10], c[11], c[12], c[13]
    );
}

fn wipe(b: &mut [u8]) {
    for x in b.iter_mut() {
        unsafe { core::ptr::write_volatile(x, 0) };
    }
}
