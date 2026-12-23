//! The page cache of sealed files (memory.rs `FileObj`: `/lib` and sealed
//! bundle files) kept across app launches, and its fills read while the
//! loop serves on.
//!
//! Kept: every object the runtime makes is listed here (`object`), found
//! by its key, and kept after its last mapping goes, so a launch maps the
//! pages the last one filled instead of reading ~100 MB of Ladybird again.
//! Objects no app maps are let go, least recently used first, past a bound
//! on the pages they hold (`set_limit`, `trim`), when the process manager's
//! page cache is full (memory.rs `FileObj::fill`), and when memory runs
//! short (mod.rs: pressure, a fault or mmap out of pages, either heap low:
//! `release`). A bundle installed over or removed (appstore.rs) forgets its
//! objects (`forget`): a later mapping makes a new one, so pages of what was
//! there are never mapped again. (An app still running keeps the object it
//! maps until it exits, as before.)
//!
//! Off the loop: a thread's first touch of a sealed bundle page no app
//! filled yet (memory.rs `fault_or_wait`) does not wait in the serve loop
//! for the eMMC and the decryption. Its window of the file becomes a job
//! here, the thread waits (mod.rs Wait::Page), and the request goes to
//! Storage, which reads and decrypts on its own core (data.rs `app_send`
//! on AArch32; on AArch64 the file bridge makes it: datalink.rs). Each pass
//! of the loop asks for the answer once (`poll`); when it has landed, the
//! loop copies it into the object (FILE_FILL, a memory copy) and names the
//! threads that waited, which are answered and fault again: their pages are
//! filled now, and FILE_MAP maps them as for any filled page. A fault on a
//! page whose fill is under way joins it. One request is with Storage at a
//! time (the window); fills go first, then the background check of a large
//! bundle (appstore.rs `verify_next`), one window at a time (`raw_send`).
//! A failed read or fill is remembered on the object (`FileObj::fail`): the
//! waiting threads' next fault reads it at once and falls back as before
//! (memory.rs `private_page`, mod.rs's out-of-memory path). A job holds its
//! object: an app that exits while its fill is with Storage leaves a job
//! that lands into the object as usual, and mod.rs passes over a waiter
//! whose app or wait is gone.
//!
//! What still waits in the loop: copies for system calls (memory.rs
//! `populate`) and pages of `/lib` (the image is in memory already).
use super::{FileObj, Source};
use alloc::rc::Rc;
use alloc::string::String;
use alloc::vec::Vec;

/// A thread waiting for a fill: app slot, its pid (a slot used again by
/// another app is not it) and thread slot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Waiter {
    pub app: usize,
    pub pid: u32,
    pub slot: usize,
}

/// Sectors of the installed apps' extent, as page-ins read them: now
/// (`read`), or sent to Storage and taken later (`send`, `take`; one at a
/// time). The kernel's edge, which a host test replaces (`host::set`).
pub trait Sectors {
    /// `count` sectors from `first` (at most appstore.rs WINDOW_SECTORS), waited for.
    fn read(&mut self, first: u32, count: u32, out: &mut Vec<u8>) -> bool;
    /// Ask for them and return; false if the request could not be made.
    fn send(&mut self, first: u32, count: u32) -> bool;
    /// The answer to the request sent: None while Storage works on it;
    /// Some(true) with the sectors in `out`; Some(false) if it failed (or
    /// none was sent).
    fn take(&mut self, out: &mut Vec<u8>) -> Option<bool>;
}

#[cfg(target_os = "none")]
mod wire {
    use super::super::super::data;
    use alloc::vec::Vec;
    pub struct Extent;
    impl super::Sectors for Extent {
        fn read(&mut self, first: u32, count: u32, out: &mut Vec<u8>) -> bool {
            super::super::super::appstore::Medium::read(&mut data::AppWindow, first, count, out)
        }
        fn send(&mut self, first: u32, count: u32) -> bool {
            data::app_send(first, count)
        }
        fn take(&mut self, out: &mut Vec<u8>) -> Option<bool> {
            data::app_take(out)
        }
    }
    pub fn with<R>(f: impl FnOnce(&mut Extent) -> R) -> R {
        f(&mut Extent)
    }
}
#[cfg(target_os = "none")]
use wire::with;

#[cfg(not(target_os = "none"))]
pub mod host {
    use alloc::boxed::Box;
    use alloc::vec::Vec;
    use std::cell::RefCell;
    std::thread_local!(static SECTORS: RefCell<Option<Box<dyn super::Sectors>>> = RefCell::new(None));
    /// This thread's apps extent (none: every read fails).
    pub fn set(s: Box<dyn super::Sectors>) {
        SECTORS.with(|x| *x.borrow_mut() = Some(s));
    }
    struct None_;
    impl super::Sectors for None_ {
        fn read(&mut self, _: u32, _: u32, _: &mut Vec<u8>) -> bool {
            false
        }
        fn send(&mut self, _: u32, _: u32) -> bool {
            false
        }
        fn take(&mut self, _: &mut Vec<u8>) -> Option<bool> {
            Some(false)
        }
    }
    pub fn with<R>(f: impl FnOnce(&mut dyn super::Sectors) -> R) -> R {
        SECTORS.with(|x| match x.borrow_mut().as_mut() {
            Some(s) => f(s.as_mut()),
            None => f(&mut None_),
        })
    }
}
#[cfg(not(target_os = "none"))]
use host::with;

/// appstore.rs WINDOW_SECTORS: one request's sectors (64 KiB).
const WINDOW_SECTORS: u32 = 128;
/// Kept objects no app maps, at most (each costs the process manager a
/// page list and this process a bitmap and a key).
const MAX_IDLE: usize = 128;
/// Fills queued at once; past it a fault reads at once, as before.
const MAX_JOBS: usize = 32;

/// A window of an object's file, asked of Storage for the threads waiting.
struct Job {
    object: Rc<FileObj>,
    first: u64,
    count: u64,
    sector: u32,
    sectors: u32,
    skip: usize,
    want: usize,
    sent: bool,
    waiters: Vec<Waiter>,
}

struct Pager {
    /// Every object made, least recently looked up first.
    cache: Vec<Rc<FileObj>>,
    /// Pages the objects no app maps may hold.
    limit: u64,
    /// Fills, in order; the first is with Storage once `sent`.
    jobs: Vec<Job>,
    /// The background check's request (first, count, sent) and its answer.
    raw: Option<(u32, u32, bool)>,
    landed: Option<Option<Vec<u8>>>,
    /// Threads to answer (`poll`).
    woken: Vec<Waiter>,
    buf: Vec<u8>,
}
impl Pager {
    const fn new() -> Pager {
        Pager { cache: Vec::new(), limit: 16384, jobs: Vec::new(), raw: None, landed: None, woken: Vec::new(), buf: Vec::new() }
    }
}
// The serve loop is the only thread here (the phone); each host test its own.
#[cfg(target_os = "none")]
static mut PAGER: Pager = Pager::new();
#[cfg(target_os = "none")]
fn pager() -> &'static mut Pager {
    unsafe { &mut *core::ptr::addr_of_mut!(PAGER) }
}
#[cfg(not(target_os = "none"))]
std::thread_local!(static PAGER: core::cell::UnsafeCell<core::mem::ManuallyDrop<Pager>> = const { core::cell::UnsafeCell::new(core::mem::ManuallyDrop::new(Pager::new())) });
#[cfg(not(target_os = "none"))]
fn pager() -> &'static mut Pager {
    PAGER.with(|p| unsafe { &mut **p.get() })
}

/// A new process manager (host tests): what was kept and asked is forgotten,
/// not freed (its objects were the last one's).
#[cfg(not(target_os = "none"))]
pub fn reset() {
    core::mem::forget(core::mem::replace(pager(), Pager::new()));
}

fn idle(o: &Rc<FileObj>) -> bool {
    Rc::strong_count(o) == 1
}

/// The page cache of the file `key` names: the object kept for it, or a
/// new one of `len` bytes from `source` (None: the process manager has no
/// room for one even with idle objects let go).
/// The page cache's object for bundle file `b`, if there is one (nothing
/// made): a read(2) of the file is served from its filled pages.
pub fn cached_bundle(b: &super::super::fs::BundleBacking) -> Option<Rc<FileObj>> {
    pager().cache.iter().find(|o| matches!(o.source, Source::Bundle(c) if c.first_sector == b.first_sector && c.offset == b.offset && c.len == b.len)).cloned()
}

pub fn object(key: String, len: u64, source: Source) -> Option<Rc<FileObj>> {
    let p = pager();
    if let Some(i) = p.cache.iter().position(|o| o.key == key) {
        let o = p.cache.remove(i);
        p.cache.push(o.clone());
        return Some(o);
    }
    let made = match FileObj::new(key.clone(), len, source) {
        Err(_) if release_all() > 0 => FileObj::new(key, len, source),
        r => r,
    };
    let o = Rc::new(made.ok()?);
    pager().cache.push(o.clone());
    trim();
    Some(o)
}

/// Objects no app maps let go, least recently used first, while they hold
/// more than the bound or are too many.
pub fn trim() {
    let p = pager();
    let (mut pages, mut n) = p.cache.iter().filter(|o| idle(o)).fold((0, 0), |(s, n), o| (s + o.filled_pages(), n + 1));
    while pages > p.limit || n > MAX_IDLE {
        let Some(i) = p.cache.iter().position(idle) else { break };
        let o = p.cache.remove(i);
        pages -= o.filled_pages();
        n -= 1;
        drop(o); // SHM_FREE: its pages go back to the pool
    }
}

/// Let go of objects no app maps, least recently used first, until `pages`
/// pages are freed: the pages freed.
pub fn release(pages: u64) -> u64 {
    let p = pager();
    let mut freed = 0;
    while freed < pages {
        let Some(i) = p.cache.iter().position(idle) else { break };
        freed += p.cache.remove(i).filled_pages();
    }
    freed
}

/// Let go of every object no app maps: how many.
pub fn release_all() -> usize {
    let p = pager();
    let before = p.cache.len();
    p.cache.retain(|o| !idle(o));
    before - p.cache.len()
}

/// The bound on pages kept by objects no app maps.
pub fn set_limit(pages: u64) {
    pager().limit = pages;
    trim();
}

/// Forget every object of files under `prefix` (`/apps/NAME/`: a bundle
/// installed over or removed): later mappings make new ones. Apps that map
/// one keep it until they let go.
pub fn forget(prefix: &str) {
    pager().cache.retain(|o| !o.key.starts_with(prefix));
}

/// Objects listed, objects no app maps and the pages those hold.
pub fn kept() -> (usize, usize, u64) {
    let p = pager();
    let idle: Vec<&Rc<FileObj>> = p.cache.iter().filter(|o| idle(o)).collect();
    (p.cache.len(), idle.len(), idle.iter().map(|o| o.filled_pages()).sum())
}

/// The pages of files in memory, and those of them no app maps (/proc/meminfo).
pub fn held() -> (u64, u64) {
    (pager().cache.iter().map(|o| o.filled_pages()).sum(), kept().2)
}

/// Sector span of `len` bytes at `off` of a bundle file: (first sector,
/// sectors, bytes to skip in the first, bytes wanted).
fn span(b: &super::super::fs::BundleBacking, off: u64, len: usize) -> (u32, u32, usize, usize) {
    let file_len = u64::from(b.len);
    let want = if off >= file_len { 0 } else { (file_len - off).min(len as u64) as usize };
    let abs = u64::from(b.offset) + off;
    // A chunked bundle is read in whole chunks, each checked (`land`).
    if let Some((a, z)) = super::super::bundle::sealed::widen(b.first_sector, abs, want as u64) {
        return (b.first_sector + (a / 512) as u32, ((z - a) / 512) as u32, (abs - a) as usize, want);
    }
    let skip = (abs % 512) as usize;
    (b.first_sector + (abs / 512) as u32, (skip + want).div_ceil(512) as u32, skip, want)
}

/// At most `len` bytes at `off` of a bundle file, read now (the phone:
/// appstore.rs's, which open files read with too).
#[cfg(target_os = "none")]
pub fn read_now(b: &super::super::fs::BundleBacking, off: u64, len: usize) -> Option<Vec<u8>> {
    super::super::appstore::read_bundle_slice(&mut super::super::data::AppWindow, b, off, len)
}
/// The same over the host's `Sectors`.
#[cfg(not(target_os = "none"))]
pub fn read_now(b: &super::super::fs::BundleBacking, off: u64, len: usize) -> Option<Vec<u8>> {
    let (first, sectors, skip, want) = span(b, off, len);
    let mut out = Vec::new();
    let mut at = 0;
    while at < sectors {
        let n = (sectors - at).min(WINDOW_SECTORS);
        let mut piece = Vec::new();
        if !with(|s| s.read(first + at, n, &mut piece)) {
            return None;
        }
        out.extend_from_slice(&piece);
        at += n;
    }
    let abs = u64::from(first - b.first_sector) * 512;
    if super::super::bundle::sealed::checked(b.first_sector) && !super::super::bundle::sealed::check(b.first_sector, abs, &out) {
        return None;
    }
    out.get(skip..skip + want).map(|b| b.to_vec())
}

fn in_flight(p: &Pager, o: &Rc<FileObj>, n: u64) -> bool {
    p.jobs.iter().any(|j| Rc::ptr_eq(&j.object, o) && j.first <= n && n < j.first + j.count)
}

/// Thread `w` faulted at page `n` of `o` (a sealed bundle file's), in
/// cluster [c0, c1): whether it waits for a fill, which it joins if one
/// covering `n` is under way, or which is queued now for the pages around
/// `n` that are neither filled nor under way (one window of sectors at
/// most). False when the page is filled already, or the queue is full.
pub fn wait_for(o: &Rc<FileObj>, n: u64, c0: u64, c1: u64, w: Waiter) -> bool {
    if o.filled(n) {
        return false;
    }
    let p = pager();
    if let Some(j) = p.jobs.iter_mut().find(|j| Rc::ptr_eq(&j.object, o) && j.first <= n && n < j.first + j.count) {
        if !j.waiters.contains(&w) {
            j.waiters.push(w);
        }
        return true;
    }
    let Source::Bundle(b) = o.source else { return false };
    if p.jobs.len() >= MAX_JOBS {
        return false;
    }
    let page = o.page;
    let (mut a, mut z) = (n, n + 1);
    while a > c0 && !o.filled(a - 1) && !in_flight(p, o, a - 1) {
        a -= 1;
    }
    while z < c1 && !o.filled(z) && !in_flight(p, o, z) {
        z += 1;
    }
    // One request's sectors: drop pages at the far side from the fault.
    let fits = |a: u64, z: u64| span(&b, a * page, ((z - a) * page) as usize).1 <= WINDOW_SECTORS;
    while !fits(a, z) {
        if z - 1 > n {
            z -= 1;
        } else if a < n {
            a += 1;
        } else {
            return false;
        }
    }
    let (sector, sectors, skip, want) = span(&b, a * page, ((z - a) * page) as usize);
    p.jobs.push(Job { object: o.clone(), first: a, count: z - a, sector, sectors, skip, want, sent: false, waiters: alloc::vec![w] });
    start();
    true
}

/// Send the next request if none is with Storage: whether one is now. A
/// request that cannot be made fails its job (its waiters fault again and
/// read at once).
fn start() -> bool {
    loop {
        let p = pager();
        if p.jobs.first().is_some_and(|j| j.sent) || p.raw.is_some_and(|r| r.2) {
            return true;
        }
        if let Some(j) = p.jobs.first() {
            let (s, c) = (j.sector, j.sectors);
            if with(|x| x.send(s, c)) {
                pager().jobs[0].sent = true;
                return true;
            }
            let job = pager().jobs.remove(0);
            job.object.fail(job.first, job.count);
            pager().woken.extend(job.waiters.iter().copied());
            continue;
        }
        if let Some((s, c, false)) = p.raw {
            if with(|x| x.send(s, c)) {
                pager().raw = Some((s, c, true));
                return true;
            }
            let p = pager();
            p.raw = None;
            p.landed = Some(None);
        }
        return false;
    }
}

/// One pass of the loop: the answer to the request with Storage, if it
/// has landed, into its object (or for the background check), and the next
/// request sent. The threads whose fill landed or failed: mod.rs answers
/// each one still waiting (Wait::Page), and it faults again.
pub fn poll() -> Vec<Waiter> {
    // A few at most: a host's Storage (or a fast one) answers at once.
    for _ in 0..4 {
        let p = pager();
        let fill = p.jobs.first().is_some_and(|j| j.sent);
        if !fill && !p.raw.is_some_and(|r| r.2) {
            if !start() {
                break;
            }
            continue;
        }
        let mut buf = core::mem::take(&mut p.buf);
        let Some(ok) = with(|s| s.take(&mut buf)) else {
            pager().buf = buf;
            break;
        };
        if fill {
            let job = pager().jobs.remove(0);
            let done = ok && land(&job, &mut buf);
            if !done {
                job.object.fail(job.first, job.count);
            }
            let p = pager();
            p.woken.extend(job.waiters.iter().copied());
            buf.clear();
            p.buf = buf;
        } else {
            let p = pager();
            p.raw = None;
            p.landed = Some(ok.then_some(buf));
        }
        start();
    }
    core::mem::take(&mut pager().woken)
}

/// A job's sectors in `buf` into its object.
fn land(j: &Job, buf: &mut Vec<u8>) -> bool {
    if buf.len() < j.skip + j.want {
        return false;
    }
    // A chunked bundle's chunks are checked against its table before any
    // byte of them reaches an app (bundle.rs `sealed`).
    if let Source::Bundle(b) = &j.object.source {
        let read = (j.sectors as usize * 512).min(buf.len());
        let at = u64::from(j.sector - b.first_sector) * 512;
        if super::super::bundle::sealed::checked(b.first_sector) && !super::super::bundle::sealed::check(b.first_sector, at, &buf[..read]) {
            return false;
        }
    }
    buf.truncate(j.skip + j.want);
    buf.drain(..j.skip);
    buf.resize((j.count * j.object.page) as usize, 0);
    j.object.fill(j.first, buf).is_ok()
}

/// Whether a request is with Storage or queued: the loop comes round soon.
pub fn busy() -> bool {
    let p = pager();
    !p.jobs.is_empty() || p.raw.is_some()
}

/// The background check's next window: sectors [first, first + count),
/// read when no fill is queued. False while its last one is not taken.
pub fn raw_send(first: u32, count: u32) -> bool {
    let p = pager();
    if p.raw.is_some() || p.landed.is_some() {
        return false;
    }
    p.raw = Some((first, count, false));
    start();
    true
}
/// Its answer, once landed: the sectors, or None if the read failed.
pub fn raw_take() -> Option<Option<Vec<u8>>> {
    pager().landed.take()
}
/// Whether its request is queued, with Storage or landed and not taken.
pub fn raw_busy() -> bool {
    let p = pager();
    p.raw.is_some() || p.landed.is_some()
}
