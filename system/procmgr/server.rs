//! The process manager's answers (proto.rs): every open app's address
//! space, its pages and its kernel memory, outside the Open Runtime.
//!
//! The Open Runtime asks; this decides and does. It holds the capabilities
//! to every pool page, the apps' page directories, CNodes and kernel memory
//! slices; the Open Runtime holds none of them, so it cannot map a page into
//! an app, join two apps' memory, or read an app's pages except by asking
//! here, where every copy is checked against that app's own regions and
//! rights (procmgr.rs `read`, `write`) and every mapping against the frame
//! ledger (frames.rs). What the Open Runtime sees of the pool is its own
//! heap, its /apps image and each app's screen surface, which it shares
//! with that app on purpose (`SURFACE`, `MAP`).
//!
//! Plain logic over `sys` and `pool`: on the phone they are seL4 and the
//! pool's frames (process.rs), on the host the fakes tests/integration
//! builds this file against.
use super::pool::{page_va, Kernel, Pool};
use super::procmgr::{self, Access, Layout, Loading, Space, Va, Vma, PROT_EXEC, PROT_READ, PROT_WRITE, WINDOW as REGION_WINDOW};
use super::proto::{self, *};
use super::sys::{self, Object};
use super::vdso64;
use super::vma;

// The vDSO and its data fit in the gate's page, before the gate.
const _: () = assert!(vdso64::OFFSET as usize + vdso64::LEN <= super::signal64::GATE_OFFSET as usize);
const _: () = assert!(vdso64::VVAR & !0xfff == super::signal64::GATE_OFFSET & !0xfff);
use crate::protocol::Message;
use super::small::Small;
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::Cell;

/// A shared memory object's page that has no pool page yet.
const NO_PAGE: u32 = u32::MAX;

/// Kernel objects: each app's CNode holds one badged fault endpoint per thread.
pub const APP_CNODE_BITS: u32 = 8;

/// What a request answers besides OK: a value, an argument and a word.
#[derive(Default, Clone, Copy)]
struct Ans {
    value: u32,
    arg: u32,
    word: u64,
}

/// The Open Runtime a request comes from: 0 is the first (OPEN_SYS), the
/// only one today (sys.rs CLIENTS). process.rs tells it by the badge.
pub type Client = usize;
/// The client that may take back any other's slot.
pub const SYSTEM: Client = 0;
/// The clients that may make JIT memory (vma.rs PROT_JIT), one bit each:
/// the system runtime, which keeps every right until apps move out of it,
/// and OPEN_JIT (process.rs `client`). Never OPEN_APP, whatever it asks.
pub const JIT_CLIENTS: u32 = 1 << SYSTEM | 1 << 2;

/// A program part way through LOAD.
struct Load {
    heads: [Option<(Vec<u8>, u64)>; 2],
    plan: Option<Loading>,
    args: Vec<u8>,
}

pub struct Server {
    pub k: Kernel,
    pub pool: Pool,
    pub spaces: Vec<Option<Space>>,
    /// The space that last ended in each slot: an in-place execve's new
    /// space joins its family (JOIN with key == value).
    retired: Vec<Option<Space>>,
    /// Each slot's CNode (0: none).
    cnodes: Vec<u32>,
    /// Each slot's kernel memory.
    pub slices: Vec<u32>,
    /// Each slot's screen surface: pool pages the Open Runtime sees too.
    pub surfaces: Vec<Vec<u32>>,
    /// Prepared screen surfaces kept mapped in their runtime's VSpace after an
    /// app exits so the next cold launch skips 4,608 `runtime_show`/`runtime_hide`
    /// syscalls. Each is reused only by the runtime that sees it.
    pub surface_pool: Vec<(Client, Vec<u32>)>,
    /// Maximum prepared surfaces retained in `surface_pool` (scaled by RAM).
    pub surface_pool_max: usize,
    /// Each slot's load in progress: runtimes load into their own slots at
    /// the same time (docs/open-runtime-instances.md).
    loads: Vec<Option<Load>>,
    /// The runtime each slot belongs to, from its NEW to its DROP. A request
    /// about another runtime's slot is answered as one about an empty slot.
    owners: Vec<Option<Client>>,
    /// Each slot's space is new (NEW) and no program was loaded into it
    /// yet: LOAD is taken only then, so a running app never gets code or a
    /// layout from it, and the trampoline region only after it.
    loadable: Vec<bool>,
    /// One app's most pages (procmgr.rs `Space::cap`).
    pub app_cap: u32,
    /// Shared memory objects (SHM_*): each one's pool pages, NO_PAGE for a
    /// page not written or mapped yet. Their pages belong to no space; all of
    /// them together hold at most `shm_cap` pages.
    shm: Small<Vec<u32>, u32>,
    /// The family a memfd object's pages count in, and its maker's cap,
    /// which bounds them with the family's own pages: the app that made
    /// it, wherever it is passed.
    shm_family: Small<(Rc<Cell<u32>>, u32), u32>,
    next_shm: u32,
    pub shm_cap: u32,
    /// The objects of `shm` that are sealed file objects (FILE_*): the page
    /// cache of `/lib` and sealed bundle files, written once per page and
    /// never mapped writable. Their pages (frames.rs `sealed`) are bounded
    /// by `file_cap` apart from the memfd objects' `shm_cap`.
    files: Small<(), u32>,
    pub file_cap: u32,
    pub served: u32,
    pub denied: u32,
}

impl Server {
    /// A process manager over `pool` with one kernel memory slice per app slot.
    pub fn new(k: Kernel, pool: Pool, slices: Vec<u32>, app_pages: usize) -> Server {
        let n = slices.len().min(SLOTS);
        let ram_bytes = app_pages.saturating_mul(sys::PAGE);
        let surface_pool_max = if ram_bytes < (48 << 20) {
            0
        } else if ram_bytes < (128 << 20) {
            1
        } else {
            2
        };
        Server {
            k,
            pool,
            spaces: (0..n).map(|_| None).collect(),
            retired: (0..n).map(|_| None).collect(),
            cnodes: alloc::vec![0; n],
            slices,
            surfaces: (0..n).map(|_| Vec::new()).collect(),
            surface_pool: Vec::new(),
            surface_pool_max,
            loads: (0..n).map(|_| None).collect(),
            owners: alloc::vec![None; n],
            loadable: alloc::vec![false; n],
            app_cap: (app_pages - app_pages / 8) as u32,
            shm: Small::new(),
            shm_family: Small::new(),
            next_shm: 1,
            shm_cap: (app_pages / 4) as u32,
            files: Small::new(),
            file_cap: (app_pages / 4) as u32,
            served: 0,
            denied: 0,
        }
    }

    /// Total pages currently held in `surface_pool` (reclaimable on demand).
    pub fn surface_pool_pages(&self) -> usize {
        self.surface_pool.iter().map(|(_, v)| v.len()).sum()
    }

    /// Return prepared surfaces from `surface_pool` back to `self.pool` until
    /// `self.pool.available() >= need_pages` (or `need_pages == usize::MAX` to
    /// drain unconditionally). Returns the number of pages returned.
    pub fn drain_surface_pool(&mut self, need_pages: usize) -> usize {
        let mut freed = 0usize;
        while let Some((c, pages)) = self.surface_pool.pop() {
            for p in pages {
                sys::runtime_hide(&self.pool, c, p);
                self.pool.give_back(p);
                freed += 1;
            }
            if need_pages != usize::MAX && self.pool.available() >= need_pages {
                break;
            }
        }
        freed
    }

    /// The status page's words (proto.rs ST_*).
    pub fn status(&self, out: &mut [u32]) {
        out[ST_MAGIC] = STATUS_MAGIC;
        out[ST_AVAILABLE] = (self.pool.available() + self.surface_pool_pages()) as u32;
        out[ST_CAP] = self.app_cap;
        out[ST_SERVED] = self.served;
        out[ST_DENIED] = self.denied;
        for j in 0..SLOTS {
            let at = ST_SLOTS + 4 * j;
            let (owned, tables, family, present) = match self.spaces.get(j).and_then(|s| s.as_ref()) {
                Some(s) => {
                    let (o, t) = s.usage();
                    (o as u32, t as u32, s.family() as u32, 1)
                }
                None => (0, 0, 0, 0),
            };
            out[at..at + 4].copy_from_slice(&[owned, tables, family, present]);
        }
    }

    /// Whether slot `j` is runtime `c`'s.
    fn owns(&self, c: Client, j: usize) -> bool {
        self.owners.get(j).is_some_and(|o| *o == Some(c))
    }

    /// Answer one request from runtime `c`. `window` is its data window.
    pub fn handle(&mut self, c: Client, m: &Message, window: &mut [u8]) -> Message {
        self.served = self.served.wrapping_add(1);
        // LOAD answers with a reason for a refusal (proto.rs LOAD_ERRORS).
        if m.op == LOAD && (m.key as usize) < self.spaces.len() {
            // Its buffers (a window each) are not taken at the heap's margin.
            let r = if !self.owns(c, m.key as usize) {
                Message::new(EINVAL as u32, 0, 0)
            } else if sys::heap_low() && matches!(m.value, LOAD_HEAD | LOAD_ARGS) {
                Message::new(ENOMEM as u32, 0, 1)
            } else {
                self.load(m.key as usize, m.value, m.arg, words(m), window)
            };
            if r.op != 0 {
                self.denied = self.denied.wrapping_add(1);
            }
            return r;
        }
        match self.serve(c, m, window) {
            Ok(a) => with_words(Message::new(0, 0, a.value).with_arg(a.arg), &[a.word]),
            Err(e) => {
                self.denied = self.denied.wrapping_add(1);
                answer(Err(e))
            }
        }
    }

    fn space(&mut self, j: usize) -> Result<&mut Space, i32> {
        self.spaces.get_mut(j).and_then(|s| s.as_mut()).ok_or(EINVAL)
    }

    fn serve(&mut self, c: Client, m: &Message, window: &mut [u8]) -> Result<Ans, i32> {
        let j = m.key as usize;
        let w = words(m);
        if j >= self.spaces.len() {
            return Err(EINVAL);
        }
        // Another runtime's slot is an empty one to this runtime: nothing in
        // it, nothing to drop. A free slot is anyone's to make (NEW); the
        // system runtime may also drop or destroy another's.
        let others = self.owners[j].is_some_and(|o| o != c);
        // (Requests about no slot carry 0 in its place; SHM_MAP and FILE_MAP
        // map into the slot named.)
        let slotless = matches!(m.op, SURFACE_TRIM | SURFACE_PREWARM)
            || ((SHM_NEW..=SHM_FREE).contains(&m.op) || (FILE_NEW..=FILE_MAP).contains(&m.op) || m.op == FILE_READ) && !matches!(m.op, SHM_MAP | FILE_MAP);
        if others && !slotless && !(c == SYSTEM && matches!(m.op, DROP | DESTROY)) {
            return match m.op {
                DROP | DESTROY => Ok(Ans::default()),
                NEW => Err(EBUSY),
                _ => Err(EINVAL),
            };
        }
        let none = Ans::default();
        let value = |v: u32| Ans { value: v, ..Ans::default() };
        let word = |v: u64| Ans { word: v, ..Ans::default() };
        // At the heap's margin (sys.rs `heap_low`) nothing that allocates is
        // taken: a new space, thread, region, object or fork. What lets
        // memory go (DROP, DESTROY, SHM_FREE, DISCARD) always is; faults
        // and copies are refused page by page where a page record would be
        // added (procmgr.rs `map`, `map_shared`).
        if sys::heap_low() && matches!(m.op, NEW | THREAD | ADD | ADD_CODE | REMOVE | PROTECT | BRK | FORK | SHM_NEW | SHM_SIZE | FILE_NEW) {
            return Err(ENOMEM);
        }
        if m.op == SURFACE_TRIM {
            self.drain_surface_pool(usize::MAX);
            return Ok(none);
        }
        if m.op == SURFACE_PREWARM {
            return self.surface_prewarm(c, m.value as usize, w[0] as usize);
        }
        if (SHM_NEW..=SHM_FREE).contains(&m.op) || (FILE_NEW..=FILE_MAP).contains(&m.op) || m.op == FILE_READ {
            // The maker an object counts against (value: its slot + 1) is not another runtime's.
            if matches!(m.op, SHM_NEW | FILE_NEW) && m.value != 0 && self.owners.get(m.value as usize - 1).is_some_and(|o| o.is_some_and(|o| o != c)) {
                return Err(EINVAL);
            }
            if !self.surface_pool.is_empty() && self.pool.available() < 64 {
                self.drain_surface_pool(64);
            }
            let r = self.shared(j, m.op, m.value, w, window);
            if r.as_ref().is_err_and(|&e| e == ENOMEM) && !self.surface_pool.is_empty() {
                self.drain_surface_pool(usize::MAX);
                return self.shared(j, m.op, m.value, w, window);
            }
            return r;
        }
        // FORK's child and JOIN's family are slots of this runtime's too.
        if matches!(m.op, FORK | JOIN) && !self.owns(c, m.value as usize) {
            return Err(EINVAL);
        }
        // Requests about an address space need one in the slot.
        let present = self.spaces[j].is_some();
        if !present && !matches!(m.op, NEW | DROP | DESTROY) {
            return Err(EINVAL);
        }
        let (k, pool) = (&mut self.k, &mut self.pool);
        let s = self.spaces[j].as_mut();
        match m.op {
            NEW => self.new_space(j).map(|()| {
                self.owners[j] = Some(c);
                none
            }),
            DROP => {
                self.drop_slot(j);
                Ok(none)
            }
            DESTROY => {
                if let Some(s) = s {
                    s.destroy(k, pool);
                }
                Ok(none)
            }
            THREAD => self.thread(c, j, m.value, m.arg, w[0] as u32, w[1] as u32).map(|()| none),
            STUB => u32::try_from(w[0]).ok().and_then(|t| s?.stub(k, pool, m.value as usize, t)).map(word).ok_or(ENOMEM),
            FAULT => {
                if !self.surface_pool.is_empty() && self.pool.available() < 16 {
                    self.drain_surface_pool(16);
                }
                let access = match m.value & 3 {
                    0 => Access::Read,
                    1 => Access::Write,
                    _ => Access::Exec,
                };
                let alone = m.value & FAULT_ALONE == 0;
                let mut ok = self.spaces[j].as_mut().ok_or(EINVAL)?.fault_ahead(&mut self.k, &mut self.pool, w[0], access, alone);
                if !ok && !self.surface_pool.is_empty() {
                    self.drain_surface_pool(usize::MAX);
                    ok = self.spaces[j].as_mut().ok_or(EINVAL)?.fault_ahead(&mut self.k, &mut self.pool, w[0], access, alone);
                }
                Ok(value(ok as u32))
            }
            HOLDS => Ok(value(s.ok_or(EINVAL)?.holds(w[0]) as u32)),
            READ | WRITE | POKE | POKE_CODE => {
                if !self.surface_pool.is_empty() && self.pool.available() < 16 {
                    self.drain_surface_pool(16);
                }
                self.copy(j, m.op, w, window).map(|()| none)
            }
            READ_STRING => self.read_string(j, w[0], w[1] as usize, window).map(|(n, ended)| Ans { value: n as u32, arg: ended as u32, word: 0 }),
            ADD if m.value & vma::PROT_JIT != 0 && (c >= 32 || JIT_CLIENTS >> c & 1 == 0) => Err(-13), // EACCES
            ADD => self.add(j, w[0], w[1], m.value).map(|()| none),
            ADD_CODE => self.add_code(j, w[0], w[1]).map(|()| none),
            // Each app's regions are bounded (vma.rs MAX_REGIONS), so this
            // process's heap holds every app's at once: a split that would
            // pass the bound is ENOMEM, as Linux's vm.max_map_count.
            REMOVE if w[0] <= w[1] => {
                let s = s.ok_or(EINVAL)?;
                if !vma::room(&s.vmas, w[0], w[1], 0) {
                    return Err(ENOMEM);
                }
                s.remove(k, pool, w[0], w[1]);
                Ok(none)
            }
            PROTECT => {
                let s = s.ok_or(EINVAL)?;
                if !vma::room(&s.vmas, w[0], w[1], 0) {
                    return Err(ENOMEM);
                }
                s.protect(w[0], w[1], m.value & 7).map(|()| none)
            }
            BRK => {
                let s = s.ok_or(EINVAL)?;
                if w[0] > s.brk && !vma::room(&s.vmas, s.brk, w[0], 1) {
                    return Ok(word(s.brk));
                }
                Ok(word(s.set_brk(k, pool, w[0])))
            }
            DISCARD if w[0] <= w[1] => {
                s.ok_or(EINVAL)?.discard(k, pool, w[0], w[1]);
                Ok(none)
            }
            SYNC_CODE => {
                s.ok_or(EINVAL)?.sync_code(w[0], w[1]);
                Ok(none)
            }
            FORK => {
                if !self.surface_pool.is_empty() {
                    let need = self.spaces[j].as_ref().map_or(16, |s| s.usage().0 as usize + 16);
                    if self.pool.available() < need {
                        self.drain_surface_pool(need);
                    }
                }
                self.fork(j, m.value as usize).map(|()| none)
            }
            JOIN => self.join(j, m.value as usize).map(|()| none),
            GATE64 => {
                if !self.surface_pool.is_empty() && self.pool.available() < 8 {
                    self.drain_surface_pool(8);
                }
                self.gate64(j, w[0], w[1]).map(|()| none)
            }
            CLOCK64 => self.clock64(j, w[0], w[1]).map(|()| none),
            RESOLVE => {
                if !self.surface_pool.is_empty() && self.pool.available() < 4 {
                    self.drain_surface_pool(4);
                }
                Ok(value(self.spaces[j].as_mut().ok_or(EINVAL)?.resolve(&mut self.k, &mut self.pool, w[0]).is_some() as u32))
            }
            SURFACE => self.surface(c, j, m.value as usize, window),
            MAP => self.map(j, m.value, w[0]).map(|()| none),
            SURFACE_MAP => self.surface_map(j, w[0], w[1], w[2]).map(|()| none),
            REGIONS => {
                let s = s.ok_or(EINVAL)?;
                let from = usize::try_from(w[0]).map_err(|_| EINVAL)?;
                if from > s.vmas.len() {
                    return Err(EINVAL);
                }
                Ok(value(encode_regions(s.brk_start, s.brk, &s.layout, &s.vmas, from, window) as u32))
            }
            _ => Err(EINVAL),
        }
    }

    fn new_space(&mut self, j: usize) -> Result<(), i32> {
        if self.spaces[j].is_some() {
            return Err(EBUSY);
        }
        let mut s = Space::new(&mut self.k, self.slices[j])?;
        s.cap = self.app_cap;
        match s.object(&mut self.k, Object::CNode, APP_CNODE_BITS) {
            Ok(c) => self.cnodes[j] = c,
            Err(e) => {
                self.release(j, &mut s);
                return Err(e);
            }
        }
        self.spaces[j] = Some(s);
        self.loadable[j] = true;
        Ok(())
    }

    /// Revoke slot `j`'s kernel memory: every object made from it goes, the
    /// Open Runtime's copies of its threads included.
    fn release(&mut self, j: usize, s: &mut Space) {
        sys::revoke(self.slices[j]);
        for slot in core::mem::take(&mut s.object_slots) {
            self.k.release(slot);
        }
        self.cnodes[j] = 0;
    }

    fn drop_slot(&mut self, j: usize) {
        // The runtime that saw its surface: the owner, or (a slot half made
        // before any owner) the system runtime.
        let c = self.owners[j].take().unwrap_or(SYSTEM);
        self.loads[j] = None;
        self.loadable[j] = false;
        match self.spaces[j].take() {
            Some(mut s) => {
                // Its kernel objects first (threads, page tables, the address
                // space and its ASID): each page's cap then goes without
                // unmapping it from a live space, so no TLB maintenance on
                // every core for each of a browser's ~100,000 pages, which
                // held the Open Runtime for seconds when Ladybird ended.
                self.release(j, &mut s);
                s.destroy(&mut self.k, &mut self.pool);
                // Kept for its family's count only (JOIN): no regions, no pages.
                s.vmas = Vec::new();
                s.object_slots = Vec::new();
                self.retired[j] = Some(s);
            }
            // A slot half built when the Open Runtime faulted (contain.rs):
            // its kernel memory may still hold objects.
            None => sys::revoke(self.slices[j]),
        }
        // Screen pages only now, when no mapping holds them (frames.rs).
        // Retain up to `surface_pool_max` prepared surfaces still mapped in
        // their runtime's VSpace when every page is unowned (`owner == 0`).
        let pages = core::mem::take(&mut self.surfaces[j]);
        if !pages.is_empty()
            && self.surface_pool.len() < self.surface_pool_max
            && pages.iter().all(|&p| procmgr::ledger().owner(p) == 0)
        {
            self.surface_pool.push((c, pages));
        } else {
            for p in pages {
                sys::runtime_hide(&self.pool, c, p);
                self.pool.give_back(p);
            }
        }
    }

    fn thread(&mut self, c: Client, j: usize, slot: u32, badge: u32, rt_tcb: u32, rt_sc: u32) -> Result<(), i32> {
        // The badge names this slot and thread and no other: a fault from
        // here is never taken for another app's.
        if slot >= (1 << APP_CNODE_BITS) - 2 || badge != proto::fault_badge(j, slot as usize) {
            return Err(proto::EINVAL);
        }
        let cnode = self.cnodes[j];
        let k = &mut self.k;
        let s = self.spaces[j].as_mut().ok_or(EINVAL)?;
        let tcb = s.object(k, Object::Tcb, 0)?;
        let ep_slot = slot + 1;
        // Its faults go to its own runtime, which holds its only copy.
        sys::mint_fault_ep(c, cnode, ep_slot, APP_CNODE_BITS, badge, proto::FAULT_EP_RIGHTS)?;
        sys::tcb_configure(tcb, ep_slot, cnode, APP_CNODE_BITS, s.pd)?;
        sys::give_runtime(c, rt_tcb, tcb)?;
        if sys::mcs() && rt_sc != 0 {
            let sc = s.object(k, Object::SchedContext, sys::SCHED_CONTEXT_BITS)?;
            sys::give_runtime(c, rt_sc, sc)?;
        }
        Ok(())
    }

    /// READ, WRITE and POKE: piece [off, off + n) of the range [start,
    /// start + len), all of which must be the app's to read (or write).
    fn copy(&mut self, j: usize, op: u32, w: [u64; 4], window: &mut [u8]) -> Result<(), i32> {
        let (start, len, off, n) = (w[0], w[1], w[2], w[3] as usize);
        if n > WINDOW || off.checked_add(n as u64).map_or(true, |e| e > len) || start.checked_add(len).is_none() {
            return Err(EINVAL);
        }
        let (k, pool) = (&mut self.k, &mut self.pool);
        let s = self.spaces[j].as_mut().ok_or(EINVAL)?;
        let whole = usize::try_from(len).map_err(|_| EFAULT)?;
        let at = start + off;
        let done = match op {
            READ => vma::permits(&s.vmas, start, whole, 7) && s.read(k, pool, at, &mut window[..n]),
            WRITE => vma::permits(&s.vmas, start, whole, PROT_WRITE) && s.write(k, pool, at, &window[..n]),
            POKE_CODE => s.poke_code(k, pool, at, &window[..n]),
            _ => !vma::near_code(&s.vmas, start, start + len) && s.poke(k, pool, at, &window[..n]),
        };
        if done { Ok(()) } else { Err(EFAULT) }
    }

    fn read_string(&mut self, j: usize, va: Va, max: usize, window: &mut [u8]) -> Result<(usize, bool), i32> {
        let (k, pool) = (&mut self.k, &mut self.pool);
        let s = self.spaces[j].as_mut().ok_or(EINVAL)?;
        let max = max.min(WINDOW);
        for n in 0..max {
            let mut b = [0u8];
            if !s.read(k, pool, va.wrapping_add(n as Va), &mut b) {
                return Err(EFAULT);
            }
            if b[0] == 0 {
                return Ok((n, true));
            }
            window[n] = b[0];
        }
        Ok((max, false))
    }

    /// A region the Open Runtime adds: by the W^X policy, as mmap must
    /// (procmgr.rs `refuses`), except the trampoline region itself, which
    /// only the runtime maps (once a program is loaded).
    fn add(&mut self, j: usize, start: Va, end: Va, prot: u32) -> Result<(), i32> {
        let loaded = !self.loadable[j];
        let s = self.spaces[j].as_mut().ok_or(EINVAL)?;
        if start >= end || end > s.layout.user_top {
            return Err(EINVAL);
        }
        if !vma::room(&s.vmas, start, end, 1) {
            return Err(ENOMEM);
        }
        // The trampoline region: once, where the loaded program's layout put it.
        let stubs = s.layout.stubs;
        let trampoline = loaded && start == stubs && end == stubs + REGION_WINDOW && prot == PROT_READ | PROT_EXEC && s.find(stubs).is_none();
        // vma::PROT_JIT: a JIT region, which the runtime asks for only for
        // an app holding the `jit` permission (runtime/open/syscall.rs `mmap`).
        let prot = prot & (7 | vma::PROT_JIT);
        if !trampoline && s.refuses(start, end, prot) {
            return Err(-13); // EACCES
        }
        s.add(start, end, prot);
        Ok(())
    }

    /// Add a read+exec (never writable) code region for a verified immutable
    /// shared library (`.so` from `/lib` or a sealed VBDL1 bundle).
    fn add_code(&mut self, j: usize, start: Va, end: Va) -> Result<(), i32> {
        let loaded = !self.loadable[j];
        let s = self.spaces[j].as_mut().ok_or(EINVAL)?;
        if !loaded || start >= end || end > s.layout.user_top || start & 0xfff != 0 || end & 0xfff != 0 {
            return Err(EINVAL);
        }
        if s.pinned(start, end) || s.overlaps(start, end) {
            return Err(-13); // EACCES
        }
        // Keep the 64 KiB page-granularity W^X invariant: never share a page
        // window with writable or non-exec mappings.
        let win_lo = vma::page_down(start);
        let win_hi = vma::page_up(end);
        let around = vma::union(&s.vmas, win_lo, start) | vma::union(&s.vmas, end, win_hi);
        if around & PROT_WRITE != 0 || (around != 0 && around & PROT_EXEC == 0) {
            return Err(-13);
        }
        if !vma::room(&s.vmas, start, end, 1) {
            return Err(ENOMEM);
        }
        s.add(start, end, PROT_READ | PROT_EXEC);
        Ok(())
    }

    fn fork(&mut self, parent: usize, child: usize) -> Result<(), i32> {
        if parent == child || child >= self.spaces.len() || self.spaces[parent].is_none() {
            return Err(EINVAL);
        }
        // Only into a new space: the child's memory is the copy and nothing else.
        if !self.loadable[child] || !self.spaces[child].as_ref().is_some_and(|c| c.vmas.is_empty()) {
            return Err(EINVAL);
        }
        let mut c = self.spaces[child].take().ok_or(EINVAL)?;
        let r = self.spaces[parent].as_ref().unwrap().fork_into(&mut c, &mut self.k, &mut self.pool);
        self.spaces[child] = Some(c);
        self.loadable[child] = false;
        r
    }

    fn join(&mut self, j: usize, old: usize) -> Result<(), i32> {
        if old >= self.spaces.len() {
            return Err(EINVAL);
        }
        let mut s = self.spaces[j].take().ok_or(EINVAL)?;
        let from = if old == j { self.retired[j].as_ref() } else { self.spaces[old].as_ref() };
        let r = match from {
            Some(o) => {
                s.join(o);
                Ok(())
            }
            None => Err(EINVAL),
        };
        self.spaces[j] = Some(s);
        r
    }

    fn load(&mut self, j: usize, step: u32, arg: u32, w: [u64; 4], window: &mut [u8]) -> Message {
        let refused = |code: u32| Message::new(EINVAL as u32, 0, code);
        // Into a new space only (NEW, nothing loaded or added since): a
        // running app's regions and layout are never the loader's to change.
        if !self.loadable[j] || !self.spaces[j].as_ref().is_some_and(|s| s.vmas.is_empty() || self.loads[j].as_ref().is_some_and(|l| l.plan.is_some())) {
            return refused(0);
        }
        if step == LOAD_HEAD {
            let n = w[1] as usize;
            if arg > 1 || n > WINDOW || n as u64 > w[0] {
                return refused(0);
            }
            let l = self.loads[j].get_or_insert_with(|| Load { heads: [None, None], plan: None, args: Vec::new() });
            if l.plan.is_some() {
                return refused(0); // its plan is made: no new headers
            }
            // Copied out of the window before anything reads it.
            l.heads[arg as usize] = Some((window[..n].to_vec(), w[0]));
            return Message::new(0, 0, 0);
        }
        let Some(mut l) = self.loads[j].take() else { return refused(0) };
        if !self.surface_pool.is_empty() && matches!(step, LOAD_DATA | LOAD_FINISH) {
            let need = (w[1] as usize / sys::PAGE + 16).max(16);
            if self.pool.available() < need {
                self.drain_surface_pool(need);
            }
        }
        let (k, pool) = (&mut self.k, &mut self.pool);
        let s = self.spaces[j].as_mut().unwrap();
        let r: Result<Option<Message>, u32> = match step {
            // One plan per load: the layout is set once.
            LOAD_BEGIN if l.plan.is_some() || !s.vmas.is_empty() => Err(0),
            LOAD_BEGIN => (|| {
                let layout = decode_layout(&window[..LAYOUT_BYTES]).ok_or(0u32)?;
                let (head, len) = l.heads[0].as_ref().ok_or(0u32)?;
                let plan = super::procmgr::elf::plan_head(head, *len).map_err(|_| 0u32)?;
                let ld = match (&l.heads[1], plan.interp) {
                    (Some((h, n)), true) => Some(super::procmgr::elf::plan_head(h, *n).map_err(|_| 3u32)?),
                    _ => None,
                };
                l.plan = Some(procmgr::load_begin(s, plan, ld, layout).map_err(|_| 0u32)?);
                Ok(None)
            })(),
            LOAD_DATA => match l.plan.as_ref() {
                Some(p) if (w[1] as usize) <= WINDOW => procmgr::load_place(s, k, pool, p, arg as usize, w[0], &window[..w[1] as usize]).map(|()| None).map_err(|_| 1),
                _ => Err(0),
            },
            LOAD_ARGS => {
                let n = w[1] as usize;
                if n > WINDOW || w[0] != l.args.len() as u64 || l.args.len() + n > super::signal::ARG_BYTES * 2 + 64 * 1024 {
                    Err(0)
                } else {
                    l.args.extend_from_slice(&window[..n]);
                    Ok(None)
                }
            }
            LOAD_FINISH => match (l.plan.take(), decode_args(&l.args)) {
                (Some(p), Some((argv, envp, random))) => match procmgr::load_finish(s, k, pool, p, &argv, &envp, random) {
                    Ok(loaded) => {
                        self.loadable[j] = false;
                        Ok(Some(with_words(Message::new(0, 0, 0), &[loaded.entry, loaded.sp])))
                    }
                    Err(_) => Err(2),
                },
                _ => Err(0),
            },
            _ => Err(0),
        };
        match r {
            Ok(Some(done)) => done,
            Ok(None) => {
                self.loads[j] = Some(l);
                Message::new(0, 0, 0)
            }
            Err(code) => refused(code),
        }
    }

    /// The AArch64 signal gate (and fork helper) in the trampoline page,
    /// which the app has read-execute and cannot change (abi64.rs).
    /// The AArch64 signal gate and, in the same page before it, the vDSO and
    /// its clock data (vdso64.rs), counter frequency `hz` and wall-clock base
    /// `wall`: AT_SYSINFO_EHDR (procmgr.rs `vdso_ehdr`) points at the image.
    fn gate64(&mut self, j: usize, hz: u64, wall: u64) -> Result<(), i32> {
        let (k, pool) = (&mut self.k, &mut self.pool);
        let s = self.spaces[j].as_mut().ok_or(EINVAL)?;
        let stubs = s.layout.stubs;
        let at = s.resolve(k, pool, stubs + super::signal64::GATE_OFFSET).ok_or(ENOMEM)?;
        for (n, word) in super::signal64::GATE.iter().enumerate() {
            unsafe { ((at + 4 * n) as *mut u32).write_volatile(*word) };
        }
        let image = s.resolve(k, pool, stubs + vdso64::OFFSET).ok_or(ENOMEM)?;
        for (n, byte) in vdso64::IMAGE.iter().enumerate() {
            unsafe { ((image + n) as *mut u8).write_volatile(*byte) };
        }
        let data = s.resolve(k, pool, stubs + vdso64::VVAR).ok_or(ENOMEM)?;
        unsafe { vdso64::publish(data as *mut u8, hz, wall) };
        s.sync_code(stubs, stubs + REGION_WINDOW);
        Ok(())
    }

    /// New clock data for slot `j`'s vDSO, only into the runtime's whole
    /// trampoline region (as `stub` asks) and only where its page is there
    /// already (written by `gate64`): no page is taken for it.
    fn clock64(&mut self, j: usize, hz: u64, wall: u64) -> Result<(), i32> {
        let s = self.spaces[j].as_mut().ok_or(EINVAL)?;
        let stubs = s.layout.stubs;
        let whole = Vma { start: stubs, end: stubs + REGION_WINDOW, prot: PROT_READ | PROT_EXEC };
        if s.find(stubs) != Some(&whole) || !s.holds(stubs + vdso64::VVAR) {
            return Err(EINVAL);
        }
        let data = s.resolve(&mut self.k, &mut self.pool, stubs + vdso64::VVAR).ok_or(ENOMEM)?;
        unsafe { vdso64::publish(data as *mut u8, hz, wall) };
        Ok(())
    }

    /// The screen surface: `n` pool pages that slot `j`'s app and the Open
    /// Runtime both see (at their pool addresses in the runtime). The only
    /// pool pages besides its own heap and image that the runtime sees.
    /// Returns `Ans { value: 1, .. }` when recycled from `surface_pool` (caller
    /// must zero all `n * PAGE` bytes before exposing to the app) and `0` when
    /// freshly allocated.
    fn surface(&mut self, c: Client, j: usize, n: usize, window: &mut [u8]) -> Result<Ans, i32> {
        if self.spaces[j].is_none() || !self.surfaces[j].is_empty() || n == 0 || 4 * n > WINDOW {
            return Err(if self.spaces[j].is_none() || n == 0 || 4 * n > WINDOW { EINVAL } else { ENOMEM });
        }
        // Fast path: pop a prepared surface of matching page count (`n`),
        // verifying every page is unowned (`ledger().owner(p) == 0`).
        while let Some(pos) = self.surface_pool.iter().position(|(o, v)| *o == c && v.len() == n) {
            let (_, pages) = self.surface_pool.swap_remove(pos);
            if pages.iter().all(|&p| procmgr::ledger().owner(p) == 0) {
                for (i, p) in pages.iter().enumerate() {
                    window[4 * i..4 * i + 4].copy_from_slice(&p.to_le_bytes());
                }
                self.surfaces[j] = pages;
                return Ok(Ans { value: 1, ..Ans::default() });
            }
            // Unexpectedly owned page: drain this entry and keep looking.
            for p in pages {
                sys::runtime_hide(&self.pool, c, p);
                self.pool.give_back(p);
            }
        }
        if n > self.pool.available() {
            self.drain_surface_pool(n);
        }
        if n > self.pool.available() {
            return Err(ENOMEM);
        }
        let mut pages = Vec::with_capacity(n);
        for _ in 0..n {
            match self.pool.take() {
                Some(p) if super::procmgr::ledger().owner(p) == 0 && sys::runtime_show(&mut self.k, &self.pool, c, p) => pages.push(p),
                Some(p) => {
                    self.pool.give_back(p);
                    for q in pages {
                        sys::runtime_hide(&self.pool, c, q);
                        self.pool.give_back(q);
                    }
                    return Err(ENOMEM);
                }
                None => {
                    for q in pages {
                        sys::runtime_hide(&self.pool, c, q);
                        self.pool.give_back(q);
                    }
                    return Err(ENOMEM);
                }
            }
        }
        for (i, p) in pages.iter().enumerate() {
            window[4 * i..4 * i + 4].copy_from_slice(&p.to_le_bytes());
        }
        self.surfaces[j] = pages;
        Ok(Ans { value: 0, ..Ans::default() })
    }

    /// Pre-warm 1 prepared surface of `n` pages into `surface_pool` when empty
    /// and `pool.available() >= n + reserve_margin`. Non-slot-bound.
    fn surface_prewarm(&mut self, c: Client, n: usize, reserve_margin: usize) -> Result<Ans, i32> {
        if n == 0 || 4 * n > WINDOW {
            return Err(EINVAL);
        }
        if self.surface_pool_max == 0 || self.surface_pool.iter().any(|(o, _)| *o == c) || self.surface_pool.len() >= self.surface_pool_max {
            return Ok(Ans { value: 0, ..Ans::default() });
        }
        let need = n.saturating_add(reserve_margin);
        if self.pool.available() < need {
            return Ok(Ans { value: 0, ..Ans::default() });
        }
        let mut pages = Vec::with_capacity(n);
        for _ in 0..n {
            match self.pool.take() {
                Some(p) if super::procmgr::ledger().owner(p) == 0 && sys::runtime_show(&mut self.k, &self.pool, c, p) => pages.push(p),
                Some(p) => {
                    self.pool.give_back(p);
                    for q in pages {
                        sys::runtime_hide(&self.pool, c, q);
                        self.pool.give_back(q);
                    }
                    return Ok(Ans { value: 0, ..Ans::default() });
                }
                None => {
                    for q in pages {
                        sys::runtime_hide(&self.pool, c, q);
                        self.pool.give_back(q);
                    }
                    return Ok(Ans { value: 0, ..Ans::default() });
                }
            }
        }
        self.surface_pool.push((c, pages));
        Ok(Ans { value: 1, ..Ans::default() })
    }

    /// Shared memory objects (proto.rs SHM_*), for the Open Runtime's memfd
    /// descriptors. Their pages are frames.rs SHARED: no space holds them,
    /// so only SHM_MAP maps them, and only into the slot the runtime names.
    fn shared(&mut self, j: usize, op: u32, id: u32, w: [u64; 4], window: &mut [u8]) -> Result<Ans, i32> {
        if op == SHM_NEW || op == FILE_NEW {
            // SHM_NEW's value: the maker's slot + 1 (0: the runtime's own).
            let maker = (id as usize).checked_sub(1).and_then(|o| self.spaces.get(o)?.as_ref()).map(|s| (s.family_count(), s.cap));
            // A file object is its file's length in pages from the start (at most one app's share).
            let n = if op == FILE_NEW { usize::try_from(w[0]).ok().filter(|&n| n <= self.app_cap as usize).ok_or(EFBIG)? } else { 0 };
            if self.shm.len() >= SHM_OBJECTS {
                return Err(ENOMEM);
            }
            let id = self.next_shm;
            self.next_shm = self.next_shm.checked_add(1).unwrap_or(1);
            if self.shm.contains_key(&id) {
                return Err(ENOMEM);
            }
            self.shm.insert(id, alloc::vec![NO_PAGE; n]);
            if op == FILE_NEW {
                self.files.insert(id, ());
            } else if let Some(f) = maker {
                self.shm_family.insert(id, f);
            }
            return Ok(Ans { value: id, arg: 0, word: sys::PAGE as u64 });
        }
        // memfd requests take memfd objects only, FILE_* sealed file objects only (SHM_FREE either).
        let sealed = self.files.contains_key(&id);
        if op != SHM_FREE && sealed != ((FILE_NEW..=FILE_MAP).contains(&op) || op == FILE_READ) {
            return Err(-13); // EACCES
        }
        if sealed && op != SHM_FREE {
            return self.file(j, op, id, w, window);
        }
        let cap = self.shm_cap;
        let family = self.shm_family.get(&id).cloned();
        let fam = (family.as_ref().map(|f| &f.0), family.as_ref().map_or(0, |f| f.1));
        let Some(pages) = self.shm.get_mut(&id) else { return Err(EINVAL) };
        let pool = &mut self.pool;
        // A page of the object, taken from the pool the first time it is
        // needed, and counted in its maker's family (`fam`: its count and cap).
        fn page(pool: &mut Pool, pages: &mut [u32], n: usize, cap: u32, fam: (Option<&Rc<Cell<u32>>>, u32)) -> Result<u32, i32> {
            if pages[n] == NO_PAGE {
                let ledger = procmgr::ledger();
                if ledger.shared - ledger.sealed >= cap || fam.0.is_some_and(|f| f.get() >= fam.1) {
                    return Err(ENOMEM);
                }
                let index = loop {
                    let index = pool.take().ok_or(ENOMEM)?;
                    if procmgr::ledger().owner(index) == 0 {
                        break index;
                    }
                };
                if procmgr::ledger().share(index).is_err() {
                    pool.give_back(index);
                    return Err(ENOMEM);
                }
                if let Some(f) = fam.0 {
                    f.set(f.get() + 1);
                }
                pages[n] = index;
            }
            Ok(pages[n])
        }
        let none = Ans::default();
        match op {
            SHM_SIZE => {
                let n = usize::try_from(w[0]).map_err(|_| EFBIG)?;
                if n > cap as usize {
                    return Err(EFBIG);
                }
                if n < pages.len() {
                    for index in pages.drain(n..) {
                        if index != NO_PAGE {
                            if let Some(f) = fam.0 {
                                f.set(f.get().saturating_sub(1));
                            }
                            if procmgr::ledger().orphan(index) {
                                pool.give_back(index);
                            }
                        }
                    }
                } else {
                    pages.resize(n, NO_PAGE);
                }
                Ok(none)
            }
            SHM_READ | SHM_WRITE => {
                let (off, len) = (w[0], w[1] as usize);
                let end = off.checked_add(len as u64).ok_or(EINVAL)?;
                if len > WINDOW || end > (pages.len() * sys::PAGE) as u64 {
                    return Err(EINVAL);
                }
                let mut done = 0;
                while done < len {
                    let at = off as usize + done;
                    let (n, within) = (at / sys::PAGE, at % sys::PAGE);
                    let piece = (sys::PAGE - within).min(len - done);
                    let buf = &mut window[done..done + piece];
                    if op == SHM_WRITE {
                        let index = page(pool, pages, n, cap, fam)?;
                        unsafe { core::ptr::copy_nonoverlapping(buf.as_ptr(), (page_va(index) + within) as *mut u8, piece) };
                    } else if pages[n] == NO_PAGE {
                        buf.fill(0);
                    } else {
                        unsafe { core::ptr::copy_nonoverlapping((page_va(pages[n]) + within) as *const u8, buf.as_mut_ptr(), piece) };
                    }
                    done += piece;
                }
                Ok(none)
            }
            SHM_MAP => {
                let (va, first, count) = (w[0], w[1] as usize, w[2] as usize);
                let s = self.spaces.get_mut(j).and_then(|s| s.as_mut()).ok_or(EINVAL)?;
                let page_bytes = sys::PAGE as Va;
                if va % page_bytes != 0 || first.checked_add(count).map_or(true, |e| e > pages.len()) {
                    return Err(EINVAL);
                }
                let end = va.checked_add(count as Va * page_bytes).ok_or(EINVAL)?;
                // Only into the app's own regions, as mmap placed them.
                if end > s.layout.user_top || (0..count).any(|n| s.find(va + n as Va * page_bytes).is_none()) {
                    return Err(EFAULT);
                }
                for n in 0..count {
                    let index = page(pool, pages, first + n, cap, fam)?;
                    s.map_shared(&mut self.k, pool, va + n as Va * page_bytes, index)?;
                }
                Ok(none)
            }
            SHM_FREE => {
                self.files.remove(&id);
                let family = self.shm_family.remove(&id);
                for index in self.shm.remove(&id).unwrap_or_default() {
                    if index == NO_PAGE {
                        continue;
                    }
                    if let Some((f, _)) = &family {
                        f.set(f.get().saturating_sub(1));
                    }
                    if procmgr::ledger().orphan(index) {
                        self.pool.give_back(index);
                    }
                }
                Ok(none)
            }
            _ => Err(EINVAL),
        }
    }

    /// Sealed file objects (proto.rs FILE_*): the page cache of `/lib` and
    /// sealed bundle files that the Open Runtime fills as apps first touch
    /// their mappings (runtime/open/memory.rs FileObj). A page is written once,
    /// when it has no pool page yet, and never again: no request writes a
    /// filled page, and procmgr.rs maps one only read-only or read-execute
    /// (a writable private mapping gets a copy), so code shared between apps
    /// stays as immutable as POKE_CODE leaves it in one.
    fn file(&mut self, j: usize, op: u32, id: u32, w: [u64; 4], window: &mut [u8]) -> Result<Ans, i32> {
        let cap = self.file_cap;
        let Some(pages) = self.shm.get_mut(&id) else { return Err(EINVAL) };
        let page_bytes = sys::PAGE as Va;
        let (first, count) = (usize::try_from(w[0]).map_err(|_| EINVAL)?, usize::try_from(w[1]).map_err(|_| EINVAL)?);
        match op {
            FILE_FILL => {
                if count * sys::PAGE > WINDOW || first.checked_add(count).map_or(true, |e| e > pages.len()) {
                    return Err(EINVAL);
                }
                let mut filled = 0;
                for n in 0..count {
                    if pages[first + n] != NO_PAGE {
                        continue; // written once only
                    }
                    if procmgr::ledger().sealed >= cap {
                        return Err(ENOMEM);
                    }
                    let index = loop {
                        let index = self.pool.take().ok_or(ENOMEM)?;
                        if procmgr::ledger().owner(index) == 0 {
                            break index;
                        }
                    };
                    if procmgr::ledger().share_as(index, true).is_err() {
                        self.pool.give_back(index);
                        return Err(ENOMEM);
                    }
                    let bytes = &window[n * sys::PAGE..(n + 1) * sys::PAGE];
                    unsafe { core::ptr::copy_nonoverlapping(bytes.as_ptr(), page_va(index) as *mut u8, sys::PAGE) };
                    pages[first + n] = index;
                    filled += 1;
                }
                Ok(Ans { value: filled, ..Ans::default() })
            }
            FILE_READ => {
                if count * sys::PAGE > WINDOW || first.checked_add(count).map_or(true, |e| e > pages.len()) {
                    return Err(EINVAL);
                }
                if pages[first..first + count].iter().any(|&p| p == NO_PAGE) {
                    return Err(-2); // ENOENT: not all in the cache
                }
                for n in 0..count {
                    let bytes = &mut window[n * sys::PAGE..(n + 1) * sys::PAGE];
                    unsafe { core::ptr::copy_nonoverlapping(page_va(pages[first + n]) as *const u8, bytes.as_mut_ptr(), sys::PAGE) };
                }
                Ok(Ans { value: count as u32, ..Ans::default() })
            }
            FILE_MAP => {
                // words [first page, count, address of the first, the
                // faulting page's address | its access (0 read, 1 write, 2
                // execute)]. Pages not filled, or outside the app's regions,
                // are passed over; then the fault is answered as FAULT would
                // (`value` 1 if the page is mapped to serve it).
                let (va, at) = (w[2], w[3] & !(page_bytes - 1));
                let access = match w[3] & 3 {
                    0 => Access::Read,
                    1 => Access::Write,
                    _ => Access::Exec,
                };
                let s = self.spaces.get_mut(j).and_then(|s| s.as_mut()).ok_or(EINVAL)?;
                if va % page_bytes != 0 || first.checked_add(count).map_or(true, |e| e > pages.len()) {
                    return Err(EINVAL);
                }
                for n in 0..count {
                    let Some(page_va) = va.checked_add(n as Va * page_bytes).filter(|&a| a < s.layout.user_top) else { break };
                    let index = pages[first + n];
                    if index == NO_PAGE || s.find(page_va).is_none() {
                        continue;
                    }
                    // Out of memory for a page around the fault's only stops the read-around.
                    if s.map_file(&mut self.k, &mut self.pool, page_va, index).is_err() && page_va != at {
                        break;
                    }
                }
                // The faulting page itself comes from the object only: never a zero page in its place.
                let resolved = s.holds(at) && s.fault_ahead(&mut self.k, &mut self.pool, at, access, false);
                Ok(Ans { value: resolved as u32, ..Ans::default() })
            }
            _ => Err(EINVAL),
        }
    }

    /// mmap of /dev/violet/screen: one of slot `j`'s own surface pages, and
    /// no other page, mapped into it.
    fn map(&mut self, j: usize, index: u32, va: Va) -> Result<(), i32> {
        if !self.surfaces[j].contains(&index) {
            return Err(-13); // EACCES: not this app's window
        }
        let (k, pool) = (&mut self.k, &self.pool);
        let s = self.spaces[j].as_mut().ok_or(EINVAL)?;
        s.map(k, pool, va, index, false)
    }

    /// mmap of /dev/violet/screen: batch-map surface pages `[first, first + count)`
    /// of slot `j`'s own surface starting at `va`.
    fn surface_map(&mut self, j: usize, va: Va, first: u64, count: u64) -> Result<(), i32> {
        let page_bytes = sys::PAGE as Va;
        let first = usize::try_from(first).map_err(|_| EINVAL)?;
        let count = usize::try_from(count).map_err(|_| EINVAL)?;
        if va % page_bytes != 0 || first.checked_add(count).map_or(true, |e| e > self.surfaces[j].len()) {
            return Err(EINVAL);
        }
        let end = va.checked_add(count as Va * page_bytes).ok_or(EINVAL)?;
        let (k, pool) = (&mut self.k, &self.pool);
        let s = self.spaces[j].as_mut().ok_or(EINVAL)?;
        if end > s.layout.user_top {
            return Err(EFAULT);
        }
        for n in 0..count {
            let index = self.surfaces[j][first + n];
            s.map(k, pool, va + n as Va * page_bytes, index, false)?;
        }
        Ok(())
    }
}
