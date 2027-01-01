//! The process manager's seL4 calls (sel4.c beside this file), the
//! capability layout the supervisor hands it (supervisor.c `procmgr`) and
//! its memory map. procmgr.rs and pool.rs call these by the names
//! runtime/open/sys.rs gives the Open Runtime's.
extern "C" {
    fn pm_retype(untyped: u32, kind: u32, bits: u32, root: u32, slot: u32) -> i32;
    fn pm_object_type(which: u32) -> u32;
    fn pm_page_map(frame: u32, pd: u32, va: usize, writable: i32, cached: i32, exec: i32) -> i32;
    fn pm_page_unmap(frame: u32) -> i32;
    fn pm_page_unify(frame: u32, bytes: u32) -> i32;
    fn pm_pt_map(pt: u32, pd: u32, va: usize) -> i32;
    fn pm_pt_unmap(pt: u32) -> i32;
    fn pm_asid_assign(pool: u32, pd: u32) -> i32;
    fn pm_cnode_copy(root: u32, dest: u32, bits: u32, src_root: u32, src: u32, src_bits: u32) -> i32;
    fn pm_cnode_mint(root: u32, dest: u32, bits: u32, src_root: u32, src: u32, src_bits: u32, rights: u32, badge: u32) -> i32;
    fn pm_cnode_delete(root: u32, slot: u32, bits: u32) -> i32;
    fn pm_cnode_revoke(root: u32, slot: u32, bits: u32) -> i32;
    fn pm_cnode_move(root: u32, dest: u32, bits: u32, src: u32, src_bits: u32) -> i32;
    fn pm_is_mcs() -> i32;
    fn pm_tcb_configure(tcb: u32, fault_ep: u32, cspace: u32, cspace_bits: u32, vspace: u32, authority: u32, priority: u32) -> i32;
    fn pm_yield();
}

/// Capability slots the supervisor fills (supervisor.c, PM_SLOT_*).
pub const SLOT_SERVER: u32 = 1;
pub const SLOT_CNODE: u32 = 3;
pub const SLOT_PD: u32 = 4;
pub const SLOT_ASID: u32 = 5;
pub const SLOT_KERNEL: u32 = 6;
pub const SLOT_AUTHORITY: u32 = 7;
/// The Open Runtime's fault endpoint: each app thread's fault endpoint is
/// a badged copy of it, in the app's CNode.
pub const SLOT_FAULT_EP: u32 = 8;
/// The Open Runtime's CSpace and VSpace: copies of app threads go into the
/// one, its heap, image and the screen surfaces are mapped in the other.
pub const SLOT_RT_CNODE: u32 = 9;
pub const SLOT_RT_PD: u32 = 10;
/// The file bridge's VSpace (AArch64), where its heap is mapped.
pub const SLOT_FILES_PD: u32 = 11;
/// Dedicated 8 MiB untyped for pool/view page tables when provided by supervisor.
pub const SLOT_TABLES: u32 = 12;
/// Additional app-slice kernel untypeds on Fogona (32 + 16 + 16 MiB = 16 more 4 MiB slices).
/// Slot 15 is FAULT_SLOT in supervisor.c, so KERNEL4 uses free slot 24 (clear of POOL 16..21 and REPLY 31).
pub const SLOT_KERNEL2: u32 = 13;
pub const SLOT_KERNEL3: u32 = 14;
pub const SLOT_KERNEL4: u32 = 24;
/// The pool untypeds, one slot each: from 16, or on the 64-bit handset,
/// whose 21 pieces would reach SLOT_REPLY, from 32 (supervisor.c PM_SLOT_POOL).
pub const SLOT_POOL: u32 = if cfg!(all(moto_board, target_arch = "aarch64")) { 32 } else { 16 };
pub const SLOT_REPLY: u32 = 31;

/// The Open Runtimes this process serves (docs/open-runtime-split.md), each
/// a client with its own CSpace, VSpace and fault endpoint. Client 0 is the
/// first (OPEN_SYS), in SLOT_RT_CNODE, SLOT_RT_PD and SLOT_FAULT_EP. One
/// until the supervisor starts more and gives this process their slots.
pub const CLIENTS: usize = 1;
/// Client `c`'s (CSpace, VSpace, fault endpoint) slots; None past CLIENTS.
pub const fn client_slots(c: usize) -> Option<(u32, u32, u32)> {
    match c {
        0 => Some((SLOT_RT_CNODE, SLOT_RT_PD, SLOT_FAULT_EP)),
        _ => None,
    }
}
#[path = "../../runtime/open/pages.rs"]
mod pages;
pub use pages::*;

/// The pool's pages, at POOL_VA + index * PAGE in this process (the apps'
/// pages and this process's heap) and, for its heap, image and screen
/// surfaces, at the same address in the Open Runtime.
pub const POOL_VA: usize = 0x2000_0000;
#[inline(always)]
pub fn pool_base() -> usize {
    POOL_VA
}
/// The window shared with the Open Runtime, and the status page only this
/// process writes.
pub const WINDOW_VA: usize = 0x0930_0000;
pub const STATUS_VA: usize = 0x0931_0000;
pub const PRIORITY: u32 = 100;

/// Whether this process's heap is down to its margin (a sixteenth, pages.rs
/// `manager_heap_bytes`): requests that would add page records, regions or
/// objects are refused with ENOMEM from there, as a full pool refuses a
/// page. An allocation that fails is a fault of this process, which resets
/// the whole phone.
pub fn heap_low() -> bool {
    super::heap::HEAP.free() < MANAGER_HEAP_PAGES * PAGE / 16
}
pub const SCHED_CONTEXT_BITS: u32 = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Object {
    Untyped,
    Tcb,
    Endpoint,
    CNode,
    PageDirectory,
    PageTable,
    LargePage,
    SmallPage,
    Notification,
    Reply,
    SchedContext,
}
pub fn object_type(o: Object) -> u32 {
    unsafe { pm_object_type(o as u32) }
}
pub const FAILED_LOOKUP: i32 = 6;
pub const RANGE_ERROR: i32 = 4;
fn check(e: i32) -> Result<(), i32> {
    if e == 0 { Ok(()) } else { Err(e) }
}
fn word(va: u64) -> Result<usize, i32> {
    usize::try_from(va).map_err(|_| RANGE_ERROR)
}
pub fn retype(untyped: u32, o: Object, bits: u32, slot: u32) -> Result<(), i32> {
    check(unsafe { pm_retype(untyped, object_type(o), bits, SLOT_CNODE, slot) })
}
pub fn page_map(frame: u32, pd: u32, va: u64, writable: bool, exec: bool) -> Result<(), i32> {
    check(unsafe { pm_page_map(frame, pd, word(va)?, writable as i32, 1, exec as i32) })
}
pub fn page_unmap(frame: u32) {
    unsafe { pm_page_unmap(frame) };
}
pub fn page_unify(frame: u32) {
    unsafe { pm_page_unify(frame, PAGE as u32) };
}
pub fn pt_map(pt: u32, pd: u32, va: u64) -> Result<(), i32> {
    check(unsafe { pm_pt_map(pt, pd, word(va)?) })
}
/// Unmap a page table (no page is mapped through it), to map it elsewhere.
pub fn pt_unmap(pt: u32) -> Result<(), i32> {
    check(unsafe { pm_pt_unmap(pt) })
}
pub fn asid_assign(pd: u32) -> Result<(), i32> {
    check(unsafe { pm_asid_assign(SLOT_ASID, pd) })
}
pub fn copy(dest: u32, src: u32) -> Result<(), i32> {
    check(unsafe { pm_cnode_copy(SLOT_CNODE, dest, CNODE_BITS, SLOT_CNODE, src, CNODE_BITS) })
}
pub fn delete(slot: u32) {
    unsafe { pm_cnode_delete(SLOT_CNODE, slot, CNODE_BITS) };
}
pub fn revoke(slot: u32) {
    unsafe { pm_cnode_revoke(SLOT_CNODE, slot, CNODE_BITS) };
}
pub fn move_cap(dest: u32, src: u32) -> Result<(), i32> {
    check(unsafe { pm_cnode_move(SLOT_CNODE, dest, CNODE_BITS, src, CNODE_BITS) })
}
pub fn mcs() -> bool {
    unsafe { pm_is_mcs() != 0 }
}
pub fn yield_now() {
    unsafe { pm_yield() };
}
/// The app thread's fault endpoint: its Open Runtime's (client `c`), badged,
/// at `slot` of the app's CNode, with `rights` (proto.rs FAULT_EP_RIGHTS).
pub fn mint_fault_ep(c: usize, cnode: u32, slot: u32, bits: u32, badge: u32, rights: u32) -> Result<(), i32> {
    let (_, _, ep) = client_slots(c).ok_or(RANGE_ERROR)?;
    check(unsafe { pm_cnode_mint(cnode, slot, bits, SLOT_CNODE, ep, CNODE_BITS, rights, badge) })
}
pub fn tcb_configure(tcb: u32, fault_ep: u32, cspace: u32, cspace_bits: u32, vspace: u32) -> Result<(), i32> {
    check(unsafe { pm_tcb_configure(tcb, fault_ep, cspace, cspace_bits, vspace, SLOT_AUTHORITY, PRIORITY) })
}
/// A copy of `src` (a thread of an app) into Open Runtime `c`'s CSpace at `dest`.
pub fn give_runtime(c: usize, dest: u32, src: u32) -> Result<(), i32> {
    let (cnode, _, _) = client_slots(c).ok_or(RANGE_ERROR)?;
    if dest < SLOT_DYNAMIC || dest >= 1 << RUNTIME_CNODE_BITS {
        return Err(RANGE_ERROR);
    }
    check(unsafe { pm_cnode_copy(cnode, dest, RUNTIME_CNODE_BITS, SLOT_CNODE, src, CNODE_BITS) })
}

/// Map page `cap` at `va` in address space `pd`, making the page tables
/// it needs from `tables` (AArch64: up to three levels; AArch32: one per MiB).
pub fn map_making_tables(k: &mut super::pool::Kernel, tables: u32, cap: u32, pd: u32, va: u64) -> Result<(), i32> {
    let mut levels = 0;
    loop {
        match page_map(cap, pd, va, true, false) {
            Err(e) if e == FAILED_LOOKUP && levels < 3 => {
                let pt = k.object(tables, Object::PageTable, 0)?;
                pt_map(pt, pd, va)?;
                levels += 1;
            }
            r => return r,
        }
    }
}

/// Untyped memory for the Open Runtime's page tables (its heap, image and
/// the screen surfaces it sees), set once at boot (process.rs).
static mut VIEW_TABLES: u32 = 0;
pub fn set_view_tables(u: u32) {
    unsafe { VIEW_TABLES = u };
}
/// Show pool page `index` to Open Runtime `c` at its pool address (the
/// screen surfaces; process.rs maps its heap and image the same way):
/// it leaves this process's view, since a page capability maps once.
pub fn runtime_show(k: &mut super::pool::Kernel, pool: &super::pool::Pool, c: usize, index: u32) -> bool {
    let Some((_, pd, _)) = client_slots(c) else { return false };
    let cap = pool.cap(index);
    let va = (POOL_VA + index as usize * PAGE) as u64;
    page_unmap(cap);
    if map_making_tables(k, unsafe { VIEW_TABLES }, cap, pd, va).is_ok() {
        return true;
    }
    let _ = page_map(cap, SLOT_PD, va, true, false);
    false
}
/// Take pool page `index` back from Open Runtime `c` into this process's
/// view. (A page maps once, so unmapping it needs no VSpace.)
pub fn runtime_hide(pool: &super::pool::Pool, _c: usize, index: u32) {
    let cap = pool.cap(index);
    page_unmap(cap);
    let _ = page_map(cap, SLOT_PD, (POOL_VA + index as usize * PAGE) as u64, true, false);
}
