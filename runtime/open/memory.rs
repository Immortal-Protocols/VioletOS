//! The Open Runtime's side of the process manager (component 27,
//! system/procmgr): app address spaces, their pages and kernel memory, as
//! requests (proto.rs) to the process that holds them.
//!
//! This process holds no capability to any pool page, page directory or
//! app kernel memory. It names an app by its slot and asks: map the page a
//! fault needs, copy these bytes in or out of the app (the process manager
//! checks them against the app's own regions and rights), load this
//! program, give this app a thread, fork this space. What it sees of the
//! pool is its own heap, its unpacked /apps image and each app's screen
//! surface, which it shares with that app on purpose.
//!
//! `Space` keeps a copy of each app's regions, break and layout, made by the
//! same vma.rs functions the process manager applies, so the system call
//! code can ask `find`, `refuses` or `free_range` without a request; the
//! process manager's copy is the one memory follows. The method names and
//! arguments are procmgr.rs's (the kernel and pool arguments are unused
//! here), so syscall.rs calls them as it did when the process manager was
//! part of this process.
use super::vma::{self, Access};
#[allow(unused_imports)]
pub use super::vma::{Layout, Va, Vma, MMAP_BASE, MMAP_TOP, PROT_EXEC, PROT_READ, PROT_WRITE, STACK_SIZE, USER_TOP};
use crate::protocol::Message;
use alloc::string::String;
use alloc::vec::Vec;
pub use super::elf;

#[path = "../../system/procmgr/proto.rs"]
pub mod proto;
use proto::*;

/// The 64 KiB unit of app address-space layout (procmgr.rs WINDOW).
pub const WINDOW: Va = 0x1_0000;

/// How requests travel: the process manager's endpoint and the shared
/// window on the phone, the process manager's own code in memory on the
/// host (tests/integration).
pub trait Link {
    #[cfg(target_os = "none")]
    fn call(&mut self, m: super::services::Call) -> Message;
    /// On a host, a link takes the message itself (`raw`), and the tests that
    /// play a runtime that ignores services.rs send through that.
    #[cfg(not(target_os = "none"))]
    fn call(&mut self, m: super::services::Call) -> Message {
        self.raw(m.m())
    }
    #[cfg(not(target_os = "none"))]
    fn raw(&mut self, m: Message) -> Message;

    fn window(&mut self) -> &mut [u8];
    /// A word of the status page (proto.rs ST_*).
    fn status(&self, word: usize) -> u32;
}

#[cfg(target_os = "none")]
mod wire {
    use super::super::services::{self, Service};
    use super::proto::WINDOW;
    use crate::protocol::Message;
    /// supervisor.c OPEN_PM_WINDOW, OPEN_PM_STATUS. (The endpoint: services.rs.)
    const WINDOW_VA: usize = 0x0918_0000;
    const STATUS_VA: usize = 0x0917_0000;
    pub struct Wire;
    impl super::Link for Wire {
        // Inlined into `call` below: the runtime is built for size, and
        // left alone this is one more call on every request.
        #[inline(always)]
        fn call(&mut self, m: super::super::services::Call) -> Message {
            services::call(m)
        }
        fn window(&mut self) -> &mut [u8] {
            unsafe { core::slice::from_raw_parts_mut(WINDOW_VA as *mut u8, WINDOW) }
        }
        fn status(&self, word: usize) -> u32 {
            unsafe { core::ptr::read_volatile((STATUS_VA as *const u32).add(word)) }
        }
    }
    /// One thread asks at a time (the serve loop).
    pub fn with<R>(f: impl FnOnce(&mut dyn super::Link) -> R) -> R {
        f(&mut Wire)
    }
}
#[cfg(target_os = "none")]
use wire::with;

#[cfg(not(target_os = "none"))]
pub mod host {
    use std::cell::RefCell;
    std::thread_local!(static LINK: RefCell<Option<Box<dyn super::Link>>> = RefCell::new(None));
    /// This thread's process manager (each host test has its own phone).
    pub fn set(link: Box<dyn super::Link>) {
        LINK.with(|l| *l.borrow_mut() = Some(link));
        // A new process manager: the page cache and fills of the last are forgotten.
        super::pagein::reset();
    }
    pub fn with<R>(f: impl FnOnce(&mut dyn super::Link) -> R) -> R {
        LINK.with(|l| f(l.borrow_mut().as_mut().expect("no process manager on this thread").as_mut()))
    }
}
#[cfg(not(target_os = "none"))]
use host::with;

use super::services::pm as q;
/// A request of this link, by its name in services.rs.
fn request(r: super::services::Req, slot: usize, value: u32, arg: u32, w: &[u64]) -> super::services::Call {
    // Built in place: proto.rs `request` and `with_words`, without a message to copy.
    let mut c = r.with(slot as u32, value).with_arg(arg);
    for (i, word) in w.iter().take(4).enumerate() {
        c.data_mut()[8 * i..8 * i + 8].copy_from_slice(&word.to_le_bytes());
    }
    c
}
fn call(m: super::services::Call) -> Message {
    let t = super::sys::now_ns();
    let r = with(|l| l.call(m));
    super::meter::PROCMGR.add(super::sys::now_ns().wrapping_sub(t));
    r
}
fn status_word(word: usize) -> u32 {
    with(|l| l.status(word))
}

// ---- boot ----

pub struct Boot {
    /// App slots with kernel memory.
    pub slots: usize,
    pub heap_pages: usize,
    pub app_pages: usize,
    pub total: usize,
}

/// The first request: the process manager maps this process's heap (the
/// first pool pages, at POOL_VA) and says how many app slots it made.
pub fn boot() -> Result<Boot, i32> {
    let r = call(request(q::BOOT, 0, 0, 0, &[]));
    status(&r)?;
    let w = words(&r);
    Ok(Boot { slots: r.value as usize, heap_pages: w[0] as usize, app_pages: w[1] as usize, total: w[2] as usize })
}
/// `pages` pages at the pool's top for the unpacked /apps image: their
/// address in this process (contiguous), or None.
pub fn image(pages: usize) -> Option<usize> {
    let r = call(request(q::IMAGE, 0, pages as u32, 0, &[]));
    status(&r).ok()?;
    Some(words(&r)[0] as usize)
}
/// Boot is over: the image's pages are taken for good and apps' can map.
pub fn seal() {
    call(request(q::SEAL, 0, 0, 0, &[]));
}
/// Slot `j` is free: its kernel memory revoked (every thread the process
/// manager made there, this process's copies of them included), its pages
/// and screen surface back in the pool.
pub fn drop_slot(j: usize) {
    call(request(q::DROP, j, 0, 0, &[]));
}
/// The screen surface for slot `j`: `pages` pool pages this process sees
/// at their pool addresses and the app may map (`Space::map_surface`), plus
/// whether the surface was recycled from `procmgr`'s prepared surface pool
/// (in which case the caller must zero all `pages * PAGE` bytes before exposing
/// them to the new app).
pub fn surface_with_recycled(j: usize, pages: usize) -> Result<(Vec<u32>, bool), i32> {
    let r = call(request(q::SURFACE, j, pages as u32, 0, &[]));
    status(&r)?;
    let list = with(|l| l.window()[..4 * pages].chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect());
    Ok((list, r.value != 0))
}
pub fn surface(j: usize, pages: usize) -> Result<Vec<u32>, i32> {
    surface_with_recycled(j, pages).map(|(p, _)| p)
}
/// Drain all prepared screen surfaces from `procmgr`'s surface pool back to the pool.
pub fn surface_trim() {
    let _ = call(request(q::SURFACE_TRIM, 0, 0, 0, &[]));
}
/// Optionally pre-warm 1 prepared screen surface of `pages` pages into `procmgr`'s
/// surface pool when empty and at least `pages + reserve_margin` pages are free.
pub fn surface_prewarm(pages: usize, reserve_margin: usize) -> bool {
    let r = call(request(q::SURFACE_PREWARM, 0, pages as u32, 0, &[reserve_margin as u64]));
    status(&r).is_ok() && r.value != 0
}
/// The process manager's free heap, KiB (its page records and ledger).
pub fn manager_heap_free() -> u32 {
    status_word(ST_HEAP_FREE)
}
/// Requests the process manager answered and refused since it started.
pub fn served() -> (u32, u32) {
    (status_word(ST_SERVED), status_word(ST_DENIED))
}

/// What the lifecycle asks of the pool, read from the status page.
pub struct Pool {
    pub total: usize,
    pub app_pages: usize,
}
impl Pool {
    pub fn available(&self) -> usize {
        status_word(ST_AVAILABLE) as usize
    }
    /// Give-backs the pool refused since boot.
    pub fn refused(&self) -> u32 {
        status_word(ST_REFUSED)
    }
    pub fn app_cap(&self) -> u32 {
        status_word(ST_CAP)
    }
}

pub struct Loaded {
    pub entry: Va,
    pub sp: Va,
    /// Load bias, linked start and file length of the main executable segment.
    pub text: Option<(Va, Va, Va)>,
}

fn text_range(plan: &elf::Plan, layout: Layout) -> Option<(Va, Va, Va)> {
    let s = plan.segs.iter().find(|s| s.flags & 1 != 0 && plan.entry.checked_sub(s.vaddr).is_some_and(|d| d < s.filesz))?;
    Some((if plan.pie { layout.pie_base } else { 0 }, s.vaddr, s.filesz))
}

/// The dynamic loader a program needs (procmgr.rs `interp`).
pub fn interp(image: &[u8]) -> Option<&'static str> {
    elf::plan(image).ok().filter(|p| p.interp).map(|_| elf::LOADER)
}

/// An app's address space, as the process manager keeps it in `index`.
/// What a small read fetched with it (`Space::read`): the bytes around it,
/// in one request, so the next small reads of the same call (a msghdr and
/// its iovec, a pollfd array and its timeout, all on the caller's stack)
/// need none. It is good only for the call it was read in: the serve loop
/// starts a new one (`new_call`) before each event and each look at a
/// waiting thread, and any write to app memory ends it too.
#[derive(Default)]
pub struct Near {
    call: u32,
    start: Va,
    bytes: Vec<u8>,
}
/// Reads of at most this many bytes fetch what is around them.
const NEAR_READ: usize = 256;
/// What is fetched: up to this many bytes from 192 bytes below the read
/// (a caller's iovec may sit below its msghdr), within the read's page.
const NEAR_BYTES: Va = 512;
static CALL: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(1);
/// The serve loop starts serving another event: what was read before may
/// have changed.
pub fn new_call() {
    CALL.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
}
fn this_call() -> u32 {
    CALL.load(core::sync::atomic::Ordering::Relaxed)
}

pub struct Space {
    /// Bytes read around the last small read of this call.
    pub near: Near,
    pub index: usize,
    pub vmas: Vec<Vma>,
    pub brk_start: Va,
    pub brk: Va,
    pub layout: Layout,
    /// This process's capability slots holding copies of the app's threads
    /// (and scheduling contexts): empty once the slot is dropped.
    pub object_slots: Vec<u32>,
    /// Which addresses are file-backed and demand-paged from a sealed file
    /// object (`FileObj`): kept by the same changes as `vmas`.
    pub files: Vec<FileMap>,
}

impl Space {
    /// A new address space in app slot `slot` (the runtime's `untypeds`
    /// entries are slot numbers now).
    pub fn new<K>(_k: &mut K, slot: u32) -> Result<Space, i32> {
        status(&call(request(q::NEW, slot as usize, 0, 0, &[])))?;
        Ok(Space { near: Near::default(), index: slot as usize, vmas: Vec::new(), brk_start: 0, brk: 0, layout: Layout::native(), object_slots: Vec::new(), files: Vec::new() })
    }
    /// Read the process manager's regions, break and layout (after a load
    /// or fork): as many requests as the regions take windows.
    pub fn refresh(&mut self) -> bool {
        let mut vmas = Vec::new();
        loop {
            let r = call(request(q::REGIONS, self.index, 0, 0, &[vmas.len() as u64]));
            if status(&r).is_err() {
                return false;
            }
            let Some((bs, b, layout, total, page)) = with(|l| decode_regions(l.window(), r.value as usize)) else { return false };
            vmas.extend(page);
            if vmas.len() > total || (r.value == 0 && vmas.len() < total) {
                return false;
            }
            if vmas.len() == total {
                (self.brk_start, self.brk, self.layout, self.vmas) = (bs, b, layout, vmas);
                return true;
            }
        }
    }
    /// Whether [start, end) may change with `adds` new regions within the
    /// bound on an app's regions (vma.rs MAX_REGIONS): mmap, munmap and
    /// mprotect answer ENOMEM otherwise, as the process manager would.
    pub fn room(&self, start: Va, end: Va, adds: usize) -> bool {
        vma::room(&self.vmas, start, end, adds)
    }
    /// A thread: its TCB (and with MCS its scheduling context) made in the
    /// app's kernel memory and copied into slots of this process, with
    /// `badge` on its fault endpoint. (TCB slot, scheduling context slot or 0.)
    pub fn thread(&mut self, k: &mut super::pool::Kernel, slot: usize, badge: u32, mcs: bool) -> Result<(u32, u32), i32> {
        let tcb = k.slot();
        let sc = if mcs { k.slot() } else { 0 };
        let r = call(request(q::THREAD, self.index, slot as u32, badge, &[u64::from(tcb), u64::from(sc)]));
        if let Err(e) = status(&r) {
            k.release(tcb);
            if sc != 0 {
                k.release(sc);
            }
            return Err(e);
        }
        self.object_slots.push(tcb);
        if sc != 0 {
            self.object_slots.push(sc);
        }
        Ok((tcb, sc))
    }
    fn slot_word(&self, n: usize) -> u32 {
        status_word(ST_SLOTS + 4 * self.index + n)
    }
    /// Pool pages owned, and page tables made.
    pub fn usage(&self) -> (usize, usize) {
        (self.slot_word(0) as usize, self.slot_word(1) as usize)
    }
    /// Pool pages its family (the app's processes) owns.
    pub fn family(&self) -> usize {
        self.slot_word(2) as usize
    }
    /// At its family's cap: no new page.
    pub fn capped(&self) -> bool {
        self.slot_word(2) >= status_word(ST_CAP)
    }
    pub fn starved(&self, va: Va, access: Access) -> bool {
        self.find(va).is_some_and(|v| access.allowed(v.prot)) && !self.holds(va)
    }
    pub fn holds(&self, va: Va) -> bool {
        call(request(q::HOLDS, self.index, 0, 0, &[va])).value == 1
    }
    /// execve: this new space counts with `old`'s family.
    pub fn join(&mut self, old: &Space) {
        call(request(q::JOIN, self.index, old.index as u32, 0, &[]));
    }
    pub fn find(&self, va: Va) -> Option<&Vma> {
        vma::find(&self.vmas, va)
    }
    pub fn pinned(&self, start: Va, end: Va) -> bool {
        let stubs = self.layout.stubs;
        start < end && start < stubs.saturating_add(WINDOW) && end > stubs
    }
    /// Thread `slot`'s trampoline to `target`, written by the process manager.
    pub fn stub<K, P>(&mut self, _k: &mut K, _p: &mut P, slot: usize, target: u32) -> Option<Va> {
        let r = call(request(q::STUB, self.index, slot as u32, 0, &[u64::from(target)]));
        status(&r).ok()?;
        Some(words(&r)[0])
    }
    pub fn gate(&self) -> Va {
        self.layout.stubs + Va::from(super::signal::GATE_OFFSET)
    }
    /// New clock data for this app's vDSO (procmgr server.rs `clock64`):
    /// false if it has none (an AArch32 app, or one not started yet).
    pub fn clock64(&self, hz: u64, wall: u64) -> bool {
        status(&call(request(q::CLOCK64, self.index, 0, 0, &[hz, wall]))).is_ok()
    }
    /// fork: `child` (a new, empty space) gets a copy of this one.
    pub fn fork_into<K, P>(&self, child: &mut Space, _k: &mut K, _p: &mut P) -> Result<(), i32> {
        status(&call(request(q::FORK, self.index, child.index as u32, 0, &[])))?;
        // The child maps the same files (its pages so far are the parent's, shared or copied).
        child.files = self.files.clone();
        if child.refresh() { Ok(()) } else { Err(ENOMEM) }
    }
    pub fn resolve<K, P>(&mut self, _k: &mut K, _p: &mut P, va: Va) -> Option<usize> {
        (call(request(q::RESOLVE, self.index, 0, 0, &[va])).value == 1).then_some(1)
    }
    /// A page fault: whether the page is now mapped to serve `access`.
    /// Where file-backed pages follow closely, only the page itself comes
    /// (the process manager's read-ahead would put zero pages there).
    pub fn fault<K, P>(&mut self, _k: &mut K, _p: &mut P, va: Va, access: Access) -> bool {
        self.fault_or_wait(va, access, None).unwrap_or(false)
    }
    /// A thread's page fault, which may wait (mod.rs Wait::Page): a page of
    /// a sealed bundle file that no app filled yet is read while the loop
    /// serves on (pagein.rs), and None says so: thread `waiter` waits, and
    /// `pagein::poll` names it when the fill has landed (or failed), to
    /// fault again. Otherwise as `fault`. With no waiter, never None.
    pub fn fault_or_wait(&mut self, va: Va, access: Access, waiter: Option<pagein::Waiter>) -> Option<bool> {
        // A file-backed page the region allows the access to: from its file.
        if let Some(m) = self.file_at(va).filter(|_| self.find(va).is_some_and(|v| access.allowed(v.prot))).cloned() {
            match self.file_fault(&m, va, access, waiter) {
                Some(Step::Done(done, _)) => return Some(done),
                Some(Step::Parked) => return None,
                None => {}
            }
        }
        Some(self.anon_fault(va, access))
    }
    fn anon_fault(&mut self, va: Va, access: Access) -> bool {
        let page = sys_page();
        let near = va & !(page - 1);
        let alone = if self.files.iter().any(|f| f.end > near && f.start < near.saturating_add(8 * page)) { FAULT_ALONE } else { 0 };
        call(request(q::FAULT, self.index, access_code(access) | alone, 0, &[va])).value == 1
    }
    /// A fault at `va` in file mapping `m`: the pages around it filled from
    /// the file where no app filled them yet, those the space lacks mapped
    /// (shared, or a copy of its own for a writable mapping), then the fault
    /// served. None for a page past the file's end (zeros, as anonymous
    /// memory). Done(false) when memory ran out (mod.rs closes an app and
    /// asks again) or the file could not be read; with the answer, the end
    /// of the addresses it brought in.
    /// With a `waiter`, a sealed bundle's page no app filled yet is not
    /// read here: its fill goes to pagein.rs (or joins the one under way
    /// for it) and the answer is Parked. Pages already filled are mapped,
    /// and no other page of the cluster is read now. A page whose fill
    /// failed is read here, as before (and private_page past that).
    fn file_fault(&mut self, m: &FileMap, va: Va, access: Access, waiter: Option<pagein::Waiter>) -> Option<Step> {
        let o = &m.object;
        let page = o.page;
        let n = m.page + (va - m.start) / page;
        if n >= o.pages {
            return None;
        }
        // The file pages this mapping covers, and a cluster of one window's
        // worth around the fault (one page when memory is short).
        let (lo, hi) = (m.page, (m.page + (m.end - m.start) / page).min(o.pages));
        let most = (proto::WINDOW as u64 / page).max(1);
        let (c0, c1) = if (status_word(ST_AVAILABLE) as u64) < CLUSTER_FLOOR / page {
            (n, n + 1)
        } else {
            let at = n - n % most;
            (at.max(lo), (at + most).min(hi))
        };
        let mut read_now = true;
        if let Some(w) = waiter.filter(|_| matches!(o.source, Source::Bundle(_)) && !o.take_failure(n)) {
            if pagein::wait_for(&m.object, n, c0, c1, w) {
                return Some(Step::Parked);
            }
            // Its page is filled: the rest of the cluster is not read now.
            // (Refused, as with a full queue: read now, as before.)
            read_now = !o.filled(n);
        }
        let mut p = c0;
        while p < c1 && read_now {
            if o.filled(p) {
                p += 1;
                continue;
            }
            let mut q = p;
            while q < c1 && !o.filled(q) {
                q += 1;
            }
            let bytes = o.source.read(p * page, ((q - p) * page) as usize);
            let filled = bytes.and_then(|mut b| {
                b.resize(((q - p) * page) as usize, 0);
                o.fill(p, &b).ok()
            });
            if filled.is_none() && (p..q).contains(&n) {
                let end = (va & !(page - 1)) + page;
                return Some(Step::Done(self.private_page(m, n, va, access), end));
            }
            p = q;
        }
        let at = m.start + (c0 - m.page) * page;
        Some(Step::Done(self.map_file(o, c0, c1 - c0, at, va, access), m.start + (c1 - m.page) * page))
    }
    /// The page cache could not take page `n` (its bound, or no memory):
    /// the space gets a page of its own with the file's bytes, as an eager
    /// mmap gave it, unless the pool is empty.
    fn private_page(&mut self, m: &FileMap, n: u64, va: Va, access: Access) -> bool {
        let page = m.object.page;
        if status_word(ST_AVAILABLE) == 0 {
            return false;
        }
        let Some(mut bytes) = m.object.source.read(n * page, page as usize) else { return false };
        bytes.resize(page as usize, 0);
        let at = va & !(page - 1);
        let code = self.find(va).is_some_and(|v| v.prot & 7 == vma::PROT_READ | vma::PROT_EXEC);
        let op = if code { q::POKE_CODE } else { q::POKE };
        if !self.copy(op, at, bytes.len(), |w, off| w.copy_from_slice(&bytes[off..off + w.len()])) {
            return false;
        }
        if code {
            self.sync_code(at, at + page);
        }
        self.anon_fault(va, access)
    }
    /// Every file-backed page of [va, va + len) brought in, before a copy
    /// for a system call reads or writes them (the process manager would
    /// give an untouched page zeros).
    fn populate(&mut self, va: Va, len: usize, access: Access) -> bool {
        let Some(end) = va.checked_add(len as Va) else { return false };
        if len == 0 || !self.files.iter().any(|f| f.end > va && f.start < end) {
            return true;
        }
        let page = sys_page();
        let mut at = va & !(page - 1);
        while at < end {
            // One request maps a cluster: on to the page after it.
            // (A system call's copy waits for nothing: its pages are read now.)
            let next = match self.file_at(at).cloned().and_then(|m| self.file_fault(&m, at, access, None)) {
                Some(Step::Done(false, _)) | Some(Step::Parked) => return false,
                Some(Step::Done(true, done)) => done,
                None => at + page,
            };
            at = next.max(at + page);
        }
        true
    }
    /// The file-backed range holding `va`, if any.
    pub fn file_at(&self, va: Va) -> Option<&FileMap> {
        self.files.iter().find(|f| f.start <= va && va < f.end)
    }
    /// [start, end) is file-backed from now on: `object`'s page `page` at `start`.
    pub fn back(&mut self, start: Va, end: Va, object: alloc::rc::Rc<FileObj>, page: u64) {
        new_call(); // the pages there change: bytes read before may no longer be there
        self.unback(start, end);
        self.files.push(FileMap { start, end, object, page });
    }
    /// [start, end) is not file-backed any more (munmap, a new mapping over it).
    fn unback(&mut self, start: Va, end: Va) {
        if start >= end || !self.files.iter().any(|f| f.end > start && f.start < end) {
            return;
        }
        let page = sys_page();
        let mut kept = Vec::with_capacity(self.files.len() + 1);
        for f in self.files.drain(..) {
            if f.end <= start || f.start >= end {
                kept.push(f);
                continue;
            }
            if f.start < start {
                kept.push(FileMap { start: f.start, end: start, object: f.object.clone(), page: f.page });
            }
            if f.end > end {
                kept.push(FileMap { start: end, end: f.end, object: f.object.clone(), page: f.page + (end - f.start) / page });
            }
        }
        self.files = kept;
    }
    /// Pages [first, first + count) of `object` mapped from `va` on, where
    /// there are regions and no page yet, then the fault at `at` served from
    /// them (FILE_MAP): whether the page is now mapped to serve `access`.
    pub fn map_file(&mut self, object: &FileObj, first: u64, count: u64, va: Va, at: Va, access: Access) -> bool {
        let word = (at & !(object.page - 1)) | Va::from(access_code(access));
        call(request(q::FILE_MAP, self.index, object.id, 0, &[first, count, va, word])).value == 1
    }
    /// Copy app memory in pieces of the window; the whole range is checked
    /// against the app's regions with every piece. All or nothing, as far
    /// as the regions go (memory running out part way stops it there).
    fn copy(&self, op: super::services::Req, va: Va, len: usize, mut piece: impl FnMut(&mut [u8], usize)) -> bool {
        // One word says it: every request here is the process manager's.
        let reads = op.code() == q::READ.code();
        let mut off = 0usize;
        loop {
            let n = (len - off).min(proto::WINDOW);
            if !reads {
                with(|l| piece(&mut l.window()[..n], off));
            }
            let r = call(request(op, self.index, 0, 0, &[va, len as u64, off as u64, n as u64]));
            if status(&r).is_err() {
                return false;
            }
            if reads {
                with(|l| piece(&mut l.window()[..n], off));
            }
            off += n;
            if off >= len {
                return true;
            }
        }
    }
    pub fn read<K, P>(&mut self, _k: &mut K, _p: &mut P, va: Va, out: &mut [u8]) -> bool {
        if !vma::permits(&self.vmas, va, out.len(), 7) || !self.populate(va, out.len(), Access::Read) {
            return false;
        }
        let len = out.len();
        if len <= NEAR_READ {
            let n = &self.near;
            if n.call == this_call() && va >= n.start && va - n.start + len as Va <= n.bytes.len() as Va {
                let o = (va - n.start) as usize;
                out.copy_from_slice(&n.bytes[o..o + len]);
                return true;
            }
            // Within the read's page (not past it: a page the app has not
            // touched is not made for bytes it did not ask for).
            let start = (va & !63).saturating_sub(192).max(va & !0xfff);
            let end = (start + NEAR_BYTES).min((va | 0xfff) + 1).max(va + len as Va);
            let whole = (end - start) as usize;
            if vma::permits(&self.vmas, start, whole, 7) {
                let mut bytes = alloc::vec![0u8; whole];
                if self.copy(q::READ, start, whole, |w, off| bytes[off..off + w.len()].copy_from_slice(w)) {
                    let o = (va - start) as usize;
                    out.copy_from_slice(&bytes[o..o + len]);
                    self.near = Near { call: this_call(), start, bytes };
                    return true;
                }
            }
        }
        self.copy(q::READ, va, len, |w, off| out[off..off + w.len()].copy_from_slice(w))
    }
    pub fn write<K, P>(&mut self, _k: &mut K, _p: &mut P, va: Va, data: &[u8]) -> bool {
        if !vma::permits(&self.vmas, va, data.len(), PROT_WRITE) || !self.populate(va, data.len(), Access::Write) {
            return false;
        }
        // What was read before may be what this changes (in this app or one sharing the page).
        new_call();
        self.copy(q::WRITE, va, data.len(), |w, off| w.copy_from_slice(&data[off..off + w.len()]))
    }
    pub fn writable(&self, va: Va, len: usize) -> bool {
        vma::permits(&self.vmas, va, len, PROT_WRITE)
    }
    /// File contents for mmap (procmgr.rs `poke`).
    pub fn poke<K, P>(&mut self, _k: &mut K, _p: &mut P, va: Va, data: &[u8]) -> bool {
        new_call();
        self.copy(q::POKE, va, data.len(), |w, off| w.copy_from_slice(&data[off..off + w.len()]))
    }
    /// Write immutable shared-library code into a `PROT_READ | PROT_EXEC` region.
    pub fn poke_code<K, P>(&mut self, _k: &mut K, _p: &mut P, va: Va, data: &[u8]) -> bool {
        self.copy(q::POKE_CODE, va, data.len(), |w, off| w.copy_from_slice(&data[off..off + w.len()]))
    }
    /// Add a read+exec (never writable) code region for a verified immutable `.so`.
    pub fn add_code(&mut self, start: Va, end: Va) -> Result<(), i32> {
        status(&call(request(q::ADD_CODE, self.index, 0, 0, &[start, end])))?;
        vma::insert(&mut self.vmas, start, end, vma::PROT_READ | vma::PROT_EXEC);
        self.unback(start, end);
        Ok(())
    }
    pub fn read_u32<K, P>(&mut self, k: &mut K, p: &mut P, va: Va) -> Option<u32> {
        let mut b = [0u8; 4];
        self.read(k, p, va, &mut b).then(|| u32::from_le_bytes(b))
    }
    pub fn write_u32<K, P>(&mut self, k: &mut K, p: &mut P, va: Va, v: u32) -> bool {
        self.write(k, p, va, &v.to_le_bytes())
    }
    /// A NUL-terminated string of at most `limit` bytes.
    pub fn read_string<K, P>(&mut self, _k: &mut K, _p: &mut P, va: Va, limit: usize) -> Option<String> {
        let mut bytes = Vec::new();
        loop {
            let at = va.checked_add(bytes.len() as Va)?;
            let within = (sys_page() - (at & (sys_page() - 1))) as usize;
            if !self.populate(at, (limit + 1 - bytes.len()).min(within), Access::Read) {
                return None;
            }
            let r = call(request(q::READ_STRING, self.index, 0, 0, &[at, (limit + 1 - bytes.len()).min(proto::WINDOW) as u64]));
            status(&r).ok()?;
            let n = r.value as usize;
            with(|l| bytes.extend_from_slice(&l.window()[..n]));
            if bytes.len() > limit {
                return None;
            }
            if r.arg == 1 {
                return String::from_utf8(bytes).ok();
            }
            if n == 0 {
                return None;
            }
        }
    }
    /// A region, by the W^X policy (the process manager refuses what
    /// `refuses` would, except the trampoline region after a load).
    pub fn add(&mut self, start: Va, end: Va, prot: u32) {
        new_call(); // the regions change: bytes read before may no longer be there
        if status(&call(request(q::ADD, self.index, prot, 0, &[start, end]))).is_ok() {
            vma::insert(&mut self.vmas, start, end, prot);
            self.unback(start, end);
        }
    }
    pub fn refuses(&self, start: Va, end: Va, prot: u32) -> bool {
        self.pinned(start, end) || vma::refuses(&self.vmas, start, end, prot, true)
    }
    pub fn remove<K, P>(&mut self, _k: &mut K, _p: &mut P, start: Va, end: Va) {
        new_call(); // the regions change: bytes read before may no longer be there
        if start >= end {
            return;
        }
        // Refused only past the bound on regions (`room`), which callers check first.
        if status(&call(request(q::REMOVE, self.index, 0, 0, &[start, end]))).is_ok() {
            self.carve(start, end);
        }
    }
    /// The regions `remove` leaves (procmgr.rs `remove`: the trampoline stays).
    fn carve(&mut self, start: Va, end: Va) {
        if start >= end {
            return;
        }
        if self.pinned(start, end) {
            let stubs = self.layout.stubs;
            self.carve(start, stubs);
            return self.carve(stubs.saturating_add(WINDOW), end);
        }
        vma::carve(&mut self.vmas, start, end);
        self.unback(start, end);
    }
    /// madvise(MADV_DONTNEED, MADV_FREE): this app's own pages in
    /// [start, end) go back to the pool, its regions stay (procmgr.rs `discard`).
    pub fn discard(&mut self, start: Va, end: Va) {
        if start < end {
            // What was read around here may read differently now (`Near`).
            new_call();
            call(request(q::DISCARD, self.index, 0, 0, &[start, end]));
        }
    }
    /// mprotect.
    pub fn protect(&mut self, start: Va, end: Va, prot: u32) -> Result<(), i32> {
        new_call(); // the regions change: bytes read before may no longer be there
        status(&call(request(q::PROTECT, self.index, prot, 0, &[start, end])))?;
        // As the process manager: a JIT region stays one (vma.rs PROT_JIT).
        let prot = if vma::jit_only(&self.vmas, start, end) { prot | vma::PROT_JIT } else { prot };
        let mut pieces = Vec::new();
        for v in self.vmas.iter() {
            if v.end > start && v.start < end {
                pieces.push(Vma { start: v.start.max(start), end: v.end.min(end), prot });
            }
        }
        for piece in pieces {
            vma::insert(&mut self.vmas, piece.start, piece.end, piece.prot);
        }
        vma::merge(&mut self.vmas);
        Ok(())
    }
    pub fn free_range(&self, len: Va) -> Option<Va> {
        elf::free_in(&self.vmas, self.layout.mmap_base, self.layout.mmap_top, len)
    }
    pub fn overlaps(&self, start: Va, end: Va) -> bool {
        vma::union(&self.vmas, start, end) != 0
    }
    /// brk(2): the process manager moves the break; the copy follows.
    pub fn set_brk<K, P>(&mut self, _k: &mut K, _p: &mut P, want: Va) -> Va {
        new_call(); // the regions change: bytes read before may no longer be there
        let r = call(request(q::BRK, self.index, 0, 0, &[want]));
        if status(&r).is_err() {
            return self.brk;
        }
        let brk = words(&r)[0];
        if brk == want && want != self.brk {
            let up = |v: Va| v.wrapping_add(4095) & !4095;
            let (old_end, new_end) = (up(self.brk), up(want));
            if new_end > old_end {
                vma::insert(&mut self.vmas, old_end, new_end, PROT_READ | PROT_WRITE);
                vma::merge(&mut self.vmas);
            } else if new_end < old_end {
                self.carve(new_end, old_end);
            }
        }
        self.brk = brk;
        brk
    }
    pub fn destroy<K, P>(&mut self, _k: &mut K, _p: &mut P) {
        call(request(q::DESTROY, self.index, 0, 0, &[]));
        self.vmas.clear();
        self.files.clear();
    }
    pub fn sync_code(&self, start: Va, end: Va) {
        if start < end {
            call(request(q::SYNC_CODE, self.index, 0, 0, &[start, end]));
        }
    }
    /// Map surface page `index` (one of this app's: `surface`) at `va`.
    pub fn map<K, P>(&mut self, _k: &mut K, _p: &P, va: Va, index: u32, _owned: bool) -> Result<(), i32> {
        status(&call(request(q::MAP, self.index, index, 0, &[va])))
    }
    /// Batch-map surface pages `[first, first + count)` (of this app's `surface`) at `va`.
    pub fn map_surface(&mut self, va: Va, first: usize, count: usize) -> Result<(), i32> {
        new_call();
        status(&call(request(q::SURFACE_MAP, self.index, 0, 0, &[va, first as u64, count as u64])))
    }
}

fn access_code(access: Access) -> u32 {
    match access {
        Access::Read => 0,
        Access::Write => 1,
        Access::Exec => 2,
    }
}
/// Free pool memory below which a file fault brings in its own page only.
const CLUSTER_FLOOR: u64 = 8 << 20;
/// What a file fault did (`Space::file_fault`): the answer and the end of
/// the addresses it brought in, or the thread waits for a fill (pagein.rs).
pub enum Step {
    Done(bool, Va),
    Parked,
}
/// Where a sealed file object's bytes come from: an immutable file of the
/// system image (`/lib`), or a sealed bundle's file on Storage.
#[derive(Clone, Copy)]
pub enum Source {
    Bytes(&'static [u8]),
    Bundle(super::fs::BundleBacking),
}
impl Source {
    /// At most `len` bytes at `off` (fewer at the end of the file), read now.
    pub fn read(&self, off: u64, len: usize) -> Option<Vec<u8>> {
        match self {
            Source::Bytes(b) => {
                let start = usize::try_from(off).ok()?.min(b.len());
                Some(b[start..start.saturating_add(len).min(b.len())].to_vec())
            }
            Source::Bundle(backing) => pagein::read_now(backing, off, len),
        }
    }
}
/// The page apps' memory comes in (procmgr.rs, sys::PAGE).
pub fn sys_page() -> Va {
    1 << super::sys::PAGE_BITS
}

#[path = "pagein.rs"]
pub mod pagein;

/// A sealed file object of the process manager's (proto.rs FILE_*): the
/// page cache of one immutable file (`/lib`, a sealed bundle's), which every
/// app mapping that file shares. This process fills a page
/// the first time any app touches it, and only then; it remembers which it
/// filled, as nothing else writes the object. The spaces mapping it hold it
/// (their `files`), and pagein.rs keeps it after the last of them, so the
/// next launch of the app maps the pages already filled, until memory runs
/// short or its bound (`pagein::trim`). Its pages go when it is let go
/// (SHM_FREE) and no app maps them.
pub struct FileObj {
    pub id: u32,
    /// The process manager's page size.
    pub page: u64,
    /// Logical file bytes; the last cached page includes zero padding.
    bytes: u64,
    /// The file's length in pages.
    pub pages: u64,
    /// Which file it holds (syscall.rs `file_object`): later mappings of
    /// the same file find it by this.
    pub key: String,
    pub source: Source,
    filled: core::cell::RefCell<Vec<u64>>,
    /// Pages filled so far.
    count: core::cell::Cell<u64>,
    /// Page ranges whose fill off the loop failed (pagein.rs): the next
    /// fault in one reads it at once, as before (`take_failure`).
    failed: core::cell::RefCell<Vec<(u64, u64)>>,
}
impl FileObj {
    pub fn new(key: String, len: u64, source: Source) -> Result<FileObj, i32> {
        let pages = len.div_ceil(sys_page());
        let r = call(request(q::FILE_NEW, 0, 0, 0, &[pages]));
        status(&r)?;
        let page = words(&r)[0].max(1);
        let filled = core::cell::RefCell::new(alloc::vec![0; pages.div_ceil(64) as usize]);
        Ok(FileObj { id: r.value, page, pages, bytes: len, key, source, filled, count: core::cell::Cell::new(0), failed: Default::default() })
    }
    /// `len` bytes at `off` from the page cache (FILE_READ), if every page
    /// they lie in is filled already: a read(2) of the file costs no Storage
    /// read then. None: some page is not, or the process manager refused.
    pub fn read_cached(&self, off: u64, len: usize) -> Option<Vec<u8>> {
        let end = off.saturating_add(len as u64).min(self.bytes);
        if off >= end {
            return Some(Vec::new());
        }
        let (first, last) = (off / self.page, (end - 1) / self.page);
        if (first..=last).any(|n| !self.filled(n)) {
            return None;
        }
        let mut out = Vec::with_capacity((end - off) as usize);
        let per = (proto::WINDOW as u64 / self.page).max(1);
        let mut n = first;
        while n <= last {
            let count = per.min(last + 1 - n);
            status(&call(request(q::FILE_READ, 0, self.id, 0, &[n, count]))).ok()?;
            let from = if n == first { (off - n * self.page) as usize } else { 0 };
            let upto = ((count * self.page).min(end - n * self.page)) as usize;
            with(|l| out.extend_from_slice(&l.window()[from..upto]));
            n += count;
        }
        Some(out)
    }
    pub fn filled(&self, n: u64) -> bool {
        self.filled.borrow().get((n / 64) as usize).is_some_and(|w| w >> (n % 64) & 1 != 0)
    }
    /// Pages filled so far (what keeping the object holds of the pool).
    pub fn filled_pages(&self) -> u64 {
        self.count.get()
    }
    /// Pages from `first` on with `bytes` (whole pages, at most the window).
    /// The page cache at its bound: objects no app maps let go first
    /// (pagein.rs `release`), then once more.
    pub fn fill(&self, first: u64, bytes: &[u8]) -> Result<(), i32> {
        let n = bytes.len() / self.page as usize;
        let mut tried = false;
        loop {
            with(|l| l.window()[..bytes.len()].copy_from_slice(bytes));
            match status(&call(request(q::FILE_FILL, 0, self.id, 0, &[first, n as u64]))) {
                Err(ENOMEM) if !tried && pagein::release(n as u64) > 0 => tried = true,
                r => break r?,
            }
        }
        let mut f = self.filled.borrow_mut();
        for p in first..first + n as u64 {
            if let Some(w) = f.get_mut((p / 64) as usize) {
                if *w >> (p % 64) & 1 == 0 {
                    *w |= 1 << (p % 64);
                    self.count.set(self.count.get() + 1);
                }
            }
        }
        Ok(())
    }
    /// Pages [first, first + count) could not be filled off the loop.
    fn fail(&self, first: u64, count: u64) {
        let mut f = self.failed.borrow_mut();
        if f.len() >= 8 {
            f.remove(0);
        }
        f.push((first, count));
    }
    /// Whether page `n`'s last fill off the loop failed (forgotten now: the
    /// fault reads it at once).
    fn take_failure(&self, n: u64) -> bool {
        let mut f = self.failed.borrow_mut();
        let Some(i) = f.iter().position(|&(a, c)| a <= n && n < a + c) else { return false };
        f.remove(i);
        true
    }
}
impl Drop for FileObj {
    fn drop(&mut self) {
        call(request(q::SHM_FREE, 0, self.id, 0, &[]));
    }
}
/// Addresses [start, end) of a space, backed by `object` from its page
/// `page` on.
#[derive(Clone)]
pub struct FileMap {
    pub start: Va,
    pub end: Va,
    pub object: alloc::rc::Rc<FileObj>,
    pub page: u64,
}

/// A memfd_create file: a shared memory object of the process manager's
/// (proto.rs SHM_*), whose pages any number of apps map at once with
/// MAP_SHARED and which read, write and ftruncate reach through the window.
/// Its descriptors (dup, fork, posix_spawn, SCM_RIGHTS) share one `Shm`;
/// the object goes when the last one closes, its pages when no app maps
/// them any more.
pub struct Shm {
    pub id: u32,
    /// The process manager's page size: offsets of shared mappings.
    pub page: u64,
    size: core::cell::Cell<u64>,
}
impl Shm {
    /// One of the runtime's own (its pages count in no app's family).
    pub fn new() -> Result<Shm, i32> {
        Shm::made_by(None)
    }
    /// Keep a file whose name is about to disappear. Prepare the complete
    /// object first, using one window of temporary memory. On any failure
    /// Drop releases the pages and the caller keeps the original name.
    pub fn preserve(size: u64, mut read: impl FnMut(u64, usize) -> Option<Vec<u8>>) -> Result<Shm, i32> {
        let shm = Self::new()?;
        shm.resize(size)?;
        let mut at = 0;
        while at < size {
            let want = (size - at).min(proto::WINDOW as u64) as usize;
            let bytes = read(at, want).filter(|b| b.len() == want).ok_or(super::syscall::EIO)?;
            // Unallocated pages already read as zero.
            if bytes.iter().any(|&b| b != 0) {
                shm.write(at, &bytes)?;
            }
            at += want as u64;
        }
        Ok(shm)
    }
    /// One app `slot` makes (memfd_create): its pages count in that app's
    /// family, under the same cap as the rest of its memory.
    pub fn made_by(slot: Option<usize>) -> Result<Shm, i32> {
        let r = call(request(q::SHM_NEW, 0, slot.map_or(0, |s| s as u32 + 1), 0, &[]));
        status(&r)?;
        Ok(Shm { id: r.value, page: words(&r)[0].max(1), size: core::cell::Cell::new(0) })
    }
    pub fn size(&self) -> u64 {
        self.size.get()
    }
    /// ftruncate: the bytes past a shorter length read as zeros if it grows again.
    pub fn resize(&self, len: u64) -> Result<(), i32> {
        let old = self.size.get();
        status(&call(request(q::SHM_SIZE, 0, self.id, 0, &[len.div_ceil(self.page)])))?;
        if len < old && len % self.page != 0 {
            let tail = (self.page - len % self.page).min(old - len) as usize;
            if !self.write_at(len, &alloc::vec![0u8; tail]) {
                return Err(ENOMEM);
            }
        }
        self.size.set(len);
        Ok(())
    }
    fn write_at(&self, off: u64, data: &[u8]) -> bool {
        let mut done = 0;
        while done < data.len() {
            let n = (data.len() - done).min(proto::WINDOW);
            with(|l| l.window()[..n].copy_from_slice(&data[done..done + n]));
            if status(&call(request(q::SHM_WRITE, 0, self.id, 0, &[off + done as u64, n as u64]))).is_err() {
                return false;
            }
            done += n;
        }
        true
    }
    /// pwrite: the file grows to hold it.
    pub fn write(&self, off: u64, data: &[u8]) -> Result<(), i32> {
        let end = off.checked_add(data.len() as u64).ok_or(EFBIG)?;
        if end > self.size.get() {
            self.resize(end)?;
        }
        if self.write_at(off, data) { Ok(()) } else { Err(ENOMEM) }
    }
    /// pread: at most `max` bytes, none past the end.
    pub fn read(&self, off: u64, max: usize) -> Vec<u8> {
        let end = off.saturating_add(max as u64).min(self.size.get());
        let mut out = alloc::vec![0u8; end.saturating_sub(off) as usize];
        let mut done = 0;
        while done < out.len() {
            let n = (out.len() - done).min(proto::WINDOW);
            if status(&call(request(q::SHM_READ, 0, self.id, 0, &[off + done as u64, n as u64]))).is_err() {
                out.truncate(done);
                break;
            }
            with(|l| out[done..done + n].copy_from_slice(&l.window()[..n]));
            done += n;
        }
        out
    }
}
impl Drop for Shm {
    fn drop(&mut self) {
        call(request(q::SHM_FREE, 0, self.id, 0, &[]));
    }
}
impl Space {
    /// mmap(MAP_SHARED) of `shm`: `count` of its pages from page `first`,
    /// at `va`, inside a region mmap has added.
    pub fn map_shm(&mut self, va: Va, shm: &Shm, first: u64, count: u64) -> Result<(), i32> {
        new_call(); // the pages there change: bytes read before may no longer be there
        status(&call(request(q::SHM_MAP, self.index, shm.id, 0, &[va, first, count])))
    }
}

/// Load an ELF program into `space` (procmgr.rs `load`, done by the process
/// manager from the bytes sent here): its first window, its loader's, the
/// layout, every segment's file bytes, then argv and envp.
pub fn load<K, P>(space: &mut Space, _k: &mut K, _p: &mut P, image: &[u8], interp: Option<&[u8]>, argv: &[String], envp: &[String], random: [u8; 16], layout: Layout) -> Result<Loaded, &'static str> {
    // The headers' own checks, here first, for their reasons in the log.
    let plan = elf::plan(image)?;
    let ld = match (plan.interp, interp) {
        (true, Some(i)) => Some((elf::plan(i)?, i)),
        (true, None) => return Err(elf::NO_LOADER),
        _ => None,
    };
    let j = space.index;
    let refused = |r: &Message| LOAD_ERRORS.get(r.value as usize).copied().unwrap_or(LOAD_ERRORS[0]);
    let step = |value: u32, arg: u32, w: &[u64]| call(request(q::LOAD, j, value, arg, w));
    let files: Vec<(&[u8], &elf::Plan)> = core::iter::once((image, &plan)).chain(ld.as_ref().map(|(p, i)| (*i, p))).collect();
    for (which, (file, _)) in files.iter().enumerate() {
        let n = file.len().min(proto::WINDOW);
        with(|l| l.window()[..n].copy_from_slice(&file[..n]));
        let r = step(LOAD_HEAD, which as u32, &[file.len() as u64, n as u64]);
        status(&r).map_err(|_| refused(&r))?;
    }
    with(|l| encode_layout(&layout, &mut l.window()[..LAYOUT_BYTES]));
    let r = step(LOAD_BEGIN, 0, &[]);
    status(&r).map_err(|_| refused(&r))?;
    for (which, (file, p)) in files.iter().enumerate() {
        for s in &p.segs {
            let (mut at, end) = (s.offset as usize, (s.offset + s.filesz) as usize);
            while at < end {
                let n = (end - at).min(proto::WINDOW);
                with(|l| l.window()[..n].copy_from_slice(&file[at..at + n]));
                let r = step(LOAD_DATA, which as u32, &[at as u64, n as u64]);
                status(&r).map_err(|_| refused(&r))?;
                at += n;
            }
        }
    }
    let args = encode_args(argv, envp, &random);
    let mut at = 0;
    while at < args.len() {
        let n = (args.len() - at).min(proto::WINDOW);
        with(|l| l.window()[..n].copy_from_slice(&args[at..at + n]));
        let r = step(LOAD_ARGS, 0, &[at as u64, n as u64]);
        status(&r).map_err(|_| refused(&r))?;
        at += n;
    }
    let r = step(LOAD_FINISH, 0, &[]);
    status(&r).map_err(|_| refused(&r))?;
    let w = words(&r);
    if !space.refresh() {
        return Err(LOAD_ERRORS[0]);
    }
    Ok(Loaded { entry: w[0], sp: w[1], text: text_range(&plan, layout) })
}

/// Whether a static ELF (`!plan.interp`) from an immutable sealed bundle can
/// be demand-paged via `FileObj` + `pagein.rs` on the current page size
/// (`sys_page()`): every `PT_LOAD` segment must be page-congruent
/// (`offset % page == vaddr % page`), in bounds, and have mutually disjoint
/// page ranges `[align_down(vaddr, page), align_up(vaddr + memsz, page))`.
pub fn static_backed_ok(plan: &elf::Plan, file_len: u64) -> bool {
    if plan.interp || plan.segs.is_empty() {
        return false;
    }
    let page = sys_page();
    let mut ranges: Vec<(Va, Va)> = Vec::with_capacity(plan.segs.len());
    for s in &plan.segs {
        if s.filesz > s.memsz {
            return false;
        }
        if s.offset.checked_add(s.filesz).map_or(true, |e| e > file_len) {
            return false;
        }
        if s.offset % page != s.vaddr % page {
            return false;
        }
        let start = s.vaddr & !(page - 1);
        let Some(end_raw) = s.vaddr.checked_add(s.memsz) else { return false };
        let Some(end) = end_raw.checked_add(page - 1).map(|v| v & !(page - 1)) else { return false };
        if ranges.iter().any(|&(a, b)| a < end && start < b) {
            return false;
        }
        ranges.push((start, end));
    }
    true
}

/// Load a static ELF program from a sealed bundle (`FileObj`) into `space`
/// without eagerly reading or copying its segments: `LOAD_HEAD` + `LOAD_BEGIN`
/// create the W^X VMAs, whole file pages are demand-backed via `space.back()`
/// (after `LOAD_FINISH` + `space.refresh()`), and only a partial BSS-tail page
/// (`memsz > filesz && file_end % page != 0`) is read and placed via `LOAD_DATA`
/// so trailing bytes `[file_end % page .. page)` are strictly zeroed.
#[allow(clippy::too_many_arguments)]
pub fn load_static_backed<K, P, F>(
    space: &mut Space,
    _k: &mut K,
    _p: &mut P,
    head: &[u8],
    file_len: u64,
    object: alloc::rc::Rc<FileObj>,
    argv: &[String],
    envp: &[String],
    random: [u8; 16],
    layout: Layout,
    mut read_tail: F,
) -> Result<Loaded, &'static str>
where
    F: FnMut(u64, usize) -> Option<Vec<u8>>,
{
    let plan = elf::plan_head(head, file_len)?;
    if !static_backed_ok(&plan, file_len) {
        return Err(LOAD_ERRORS[0]);
    }
    let j = space.index;
    let refused = |r: &Message| LOAD_ERRORS.get(r.value as usize).copied().unwrap_or(LOAD_ERRORS[0]);
    let step = |value: u32, arg: u32, w: &[u64]| call(request(q::LOAD, j, value, arg, w));
    let n = head.len().min(proto::WINDOW);
    with(|l| l.window()[..n].copy_from_slice(&head[..n]));
    let r = step(LOAD_HEAD, 0, &[file_len, n as u64]);
    status(&r).map_err(|_| refused(&r))?;

    with(|l| encode_layout(&layout, &mut l.window()[..LAYOUT_BYTES]));
    let r = step(LOAD_BEGIN, 0, &[]);
    status(&r).map_err(|_| refused(&r))?;

    let base = if plan.pie { layout.pie_base } else { 0 };
    let page = sys_page();
    let mut backings: Vec<(Va, Va, u64)> = Vec::with_capacity(plan.segs.len());
    for s in &plan.segs {
        if s.filesz == 0 {
            continue;
        }
        let va = base.wrapping_add(s.vaddr);
        let start = va & !(page - 1);
        let file_end = va + s.filesz;
        let whole_end = if s.memsz > s.filesz {
            file_end & !(page - 1)
        } else {
            (file_end + page - 1) & !(page - 1)
        };
        if whole_end > start {
            let file_page = (s.offset & !(page - 1)) / page;
            backings.push((start, whole_end, file_page));
        }
        // Partial BSS-tail page: place only [tail_va .. file_end) via LOAD_DATA
        // so [file_end % page .. page) remains strictly zeroed anonymous BSS.
        if s.memsz > s.filesz && file_end % page != 0 {
            let tail_va = va.max(whole_end);
            let tail_len = (file_end - tail_va) as usize;
            let tail_off = s.offset + (tail_va - va);
            let tail = read_tail(tail_off, tail_len).ok_or(LOAD_ERRORS[0])?;
            if tail.len() != tail_len {
                return Err(LOAD_ERRORS[0]);
            }
            let mut done = 0usize;
            while done < tail_len {
                let chunk = (tail_len - done).min(proto::WINDOW);
                with(|l| l.window()[..chunk].copy_from_slice(&tail[done..done + chunk]));
                let r = step(LOAD_DATA, 0, &[tail_off + done as u64, chunk as u64]);
                status(&r).map_err(|_| refused(&r))?;
                done += chunk;
            }
        }
    }

    let args = encode_args(argv, envp, &random);
    let mut at = 0;
    while at < args.len() {
        let n = (args.len() - at).min(proto::WINDOW);
        with(|l| l.window()[..n].copy_from_slice(&args[at..at + n]));
        let r = step(LOAD_ARGS, 0, &[at as u64, n as u64]);
        status(&r).map_err(|_| refused(&r))?;
        at += n;
    }
    let r = step(LOAD_FINISH, 0, &[]);
    status(&r).map_err(|_| refused(&r))?;
    let w = words(&r);
    if !space.refresh() {
        return Err(LOAD_ERRORS[0]);
    }
    // Attach FileObj backings ONLY after LOAD_FINISH + space.refresh() succeed.
    for (start, end, file_page) in backings {
        space.back(start, end, object.clone(), file_page);
    }
    Ok(Loaded { entry: w[0], sp: w[1], text: text_range(&plan, layout) })
}

/// AArch64: the A64 signal gate in the trampoline page (abi64.rs), and the
/// vDSO with its clock data before it: counter frequency `hz`, wall-clock
/// base `wall` (../arch/vdso64.rs).
pub fn install_gate<K, P>(space: &mut Space, _k: &mut K, _p: &mut P, hz: u64, wall: u64) -> bool {
    status(&call(request(q::GATE64, space.index, 0, 0, &[hz, wall]))).is_ok()
}
