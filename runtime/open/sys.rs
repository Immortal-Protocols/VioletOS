//! seL4 invocations (through sel4.c), the capability layout the supervisor
//! hands the Open Runtime, and its fixed virtual memory map.

extern "C" {
    fn open_retype(untyped: u32, kind: u32, bits: u32, root: u32, slot: u32) -> i32;
    fn open_object_type(which: u32) -> u32;
    fn open_page_map(frame: u32, pd: u32, va: usize, writable: i32, cached: i32, exec: i32) -> i32;
    fn open_page_unmap(frame: u32) -> i32;
    fn open_page_unify(frame: u32, bytes: u32) -> i32;
    fn open_pt_map(pt: u32, pd: u32, va: usize) -> i32;
    fn open_pt_unmap(pt: u32) -> i32;
    fn open_asid_assign(pool: u32, pd: u32) -> i32;
    fn open_cnode_copy(root: u32, dest: u32, bits: u32, src_root: u32, src: u32, src_bits: u32) -> i32;
    fn open_cnode_mint(root: u32, dest: u32, bits: u32, src_root: u32, src: u32, src_bits: u32, rights: u32, badge: u32) -> i32;
    fn open_cnode_delete(root: u32, slot: u32, bits: u32) -> i32;
    fn open_cnode_revoke(root: u32, slot: u32, bits: u32) -> i32;
    fn open_save_caller(root: u32, slot: u32, bits: u32) -> i32;
    fn open_cnode_move(root: u32, dest: u32, bits: u32, src: u32, src_bits: u32) -> i32;
    fn open_is_mcs() -> i32;
    fn open_tcb_schedule(tcb: u32, authority: u32, priority: u32, sc: u32, fault_ep: u32, control: u32, budget_us: u32, period_us: u32, core: u32) -> i32;
    fn open_cores() -> u32;
    fn open_tcb_configure(tcb: u32, fault_ep: u32, cspace: u32, cspace_bits: u32, vspace: u32) -> i32;
    fn open_tcb_priority(tcb: u32, authority: u32, priority: u32) -> i32;
    fn open_tcb_write(tcb: u32, resume: i32, regs: *const u32) -> i32;
    fn open_tcb_read(tcb: u32, regs: *mut u32) -> i32;
    fn open_tcb_set_tls(tcb: u32, base: usize) -> i32;
    fn open_tcb_suspend(tcb: u32) -> i32;
    fn open_tcb_resume(tcb: u32) -> i32;
    fn open_receive(ep: u32, block: i32, badge: *mut u32, mrs: *mut u32) -> u32;
    fn open_reply(mrs: *const u32, length: u32);
    fn open_send(cap: u32, mrs: *const u32, length: u32);
    fn open_yield();
    fn open_copy(dst: *mut u8, src: *const u8, n: u32);
    fn open_timer_arm(ticks: u32);
    fn open_timer_stop();
    fn open_irq_ack(handler: u32) -> i32;
    fn open_wait(notification: u32) -> u32;
    fn open_poll(notification: u32) -> u32;
    fn open_build_epoch() -> u64;
}

/// Seconds since 1970 when this image was built.
pub fn build_epoch() -> u64 {
    unsafe { open_build_epoch() }
}

/// The timer the supervisor wires to a notification bound to this thread
/// (supervisor.c, open_runtime): an IRQ handler and that notification.
pub const SLOT_TIMER: u32 = 10;
pub const SLOT_WAKE: u32 = 11;
const SLOT_PROBE: u32 = 12;
/// The badge a timer expiry arrives with (fault badges are below 0x8000).
pub const TIMER_BADGE: u32 = 1 << 27;
/// The badge Display signals with when Touch has put a report in the ring
/// that may be this process's (handset).
pub const TOUCH_BADGE: u32 = 1 << 26;
/// The badge Touch signals on QEMU VSHM command/bulk doorbells (0xA5).
pub const SHM_BADGE: u32 = 1 << 25;
/// The badge the GPU service signals with when a mesh draw retired or failed (gpu.rs `collect`).
pub const GPU_BADGE: u32 = 1 << 24;
pub const NOTIFY_BADGES: u32 = TIMER_BADGE | TOUCH_BADGE | SHM_BADGE | GPU_BADGE;
/// Above the 100 every process runs at, while the timer works: the Open
/// Runtime then sleeps between events and wakes ahead of polling services.
pub const EVENT_PRIORITY: u32 = 150;

static TIMER: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

pub fn timer_ready() -> bool {
    TIMER.load(core::sync::atomic::Ordering::Relaxed)
}

/// Whether the supervisor granted a GPU service capability in `SLOT_GPU`.
pub fn gpu_probe() -> bool {
    if copy(SLOT_PROBE, SLOT_GPU).is_err() {
        return false;
    }
    delete(SLOT_PROBE);
    true
}

/// The supervisor's mark that it mapped the hot-swap window (`HOTSWAP`): a
/// read-only copy of its first frame here (supervisor.c `open_runtime`,
/// clear of timekeeper slots 29/30 and reply slot 31, below `SLOT_DYNAMIC = 64`).
pub const SLOT_HOTSWAP: u32 = 32;

/// Whether the hot-swap window is mapped: the window is touched only then,
/// so a runtime on an older supervisor never faults on it.
pub fn hotswap_probe() -> bool {
    if copy(SLOT_PROBE, SLOT_HOTSWAP).is_err() {
        return false;
    }
    delete(SLOT_PROBE);
    true
}

/// Whether the supervisor gave us the timer and it fires: arm it for a
/// millisecond and watch the notification for up to 50.
pub fn timer_selftest() -> bool {
    for slot in [SLOT_TIMER, SLOT_WAKE] {
        // An empty slot fails the copy; invoking it directly would fault.
        if copy(SLOT_PROBE, slot).is_err() {
            return false;
        }
        delete(SLOT_PROBE);
    }
    unsafe {
        open_poll(SLOT_WAKE);
        open_irq_ack(SLOT_TIMER);
    }
    let start = now_ns();
    timer_arm(1_000_000);
    let mut fired = false;
    while now_ns() - start < 50_000_000 {
        if unsafe { open_poll(SLOT_WAKE) } & TIMER_BADGE != 0 {
            fired = true;
            break;
        }
    }
    timer_disarm();
    TIMER.store(fired, core::sync::atomic::Ordering::Relaxed);
    fired
}

/// Fire the timer `ns` from now (at most a second).
pub fn timer_arm(ns: u64) {
    let ticks = (ns.min(1_000_000_000) * counter_hz() / 1_000_000_000).max(1);
    unsafe { open_timer_arm(ticks as u32) }
}

/// Stop the timer and take its interrupt again.
pub fn timer_disarm() {
    unsafe {
        open_timer_stop();
        open_irq_ack(SLOT_TIMER);
    }
}

/// Let lower-priority threads run for a moment (half a millisecond with the
/// timer: only it wakes this wait, app calls stay queued), so a Runtime
/// worker can finish a request. Without the timer, yield.
pub fn pause() {
    pause_us(500)
}
/// The same for so many microseconds.
pub fn pause_us(us: u32) {
    if !timer_ready() {
        return yield_now();
    }
    timer_arm(u64::from(us) * 1000);
    unsafe { open_wait(SLOT_WAKE) };
    timer_disarm();
}

/// Step down to the priority every process has for one turn, so services
/// on this core run (mod.rs `run`, cores.rs `relief_due`).
pub fn relieve() {
    let _lowered = Lowered::new();
    yield_now();
}

/// Long work (starting an app, a USB install) runs at the priority every
/// process has, so it cannot hold up Audio or Radio; restored on drop.
pub struct Lowered(bool);
impl Lowered {
    pub fn new() -> Lowered {
        let raised = timer_ready();
        if raised {
            set_own_priority(PRIORITY);
        }
        Lowered(raised)
    }
}
impl Drop for Lowered {
    fn drop(&mut self) {
        if self.0 {
            set_own_priority(EVENT_PRIORITY);
        }
    }
}

/// Set this thread's priority (EVENT_PRIORITY or PRIORITY).
pub fn set_own_priority(priority: u32) {
    unsafe { open_tcb_priority(SLOT_AUTHORITY, SLOT_AUTHORITY, priority) };
}

/// Copy n bytes between 4-byte aligned addresses (n a multiple of 4), 32
/// bytes per load/store-multiple: several times the size-optimised memcpy.
pub fn copy_words(dst: *mut u8, src: *const u8, n: usize) {
    unsafe { open_copy(dst, src, n as u32) }
}

/// Capability slots the supervisor fills (see open_runtime() in supervisor.c).
pub const SLOT_RUNTIME: u32 = 2;
pub const SLOT_CNODE: u32 = 3;
pub const SLOT_PD: u32 = 4;
pub const SLOT_ASID: u32 = 5;
pub const SLOT_KERNEL: u32 = 6;
pub const SLOT_AUTHORITY: u32 = 7;
pub const SLOT_POOL: u32 = 16;
/// Display's endpoint (system/compositor/server.rs): presents, touches and
/// the trusted UI (trusted_ui.rs).
pub const SLOT_DISPLAY: u32 = 14;
/// Optional isolated GPU service endpoint (services/gpu, component 30).
pub const SLOT_GPU: u32 = 28;
/// Slots this process fills itself.
pub const SLOT_FAULT_EP: u32 = 8;
// The CSpace's size (CNODE_BITS, SLOTS: one capability for every pool
// page, one for every page an app has mapped, and the apps' kernel objects:
// 2^18 slots for the emulator's 384 MiB pool, 2^17 for the handset's 256 MiB),
// the pool untypeds (POOL_BITS), the page size (PAGE_BITS, PAGE_OBJECT) and
// SLOT_DYNAMIC, the first slot handed out dynamically: pages.rs.
#[path = "pages.rs"]
mod pages;
pub use pages::*;

/// Virtual memory map of the Open Runtime itself. FRAMEBUFFER and
/// FRAMEBUFFER1 are its two screen surfaces (720 x 1600, then a page, each;
/// flip.rs): ordinary memory Display reads, copying it into scanout or
/// showing it as the display engine's layer. This process does not map
/// scanout.
pub const FRAMEBUFFER: usize = 0x0800_0000;
/// The Moto G Play 2024 has three, in the same 16 MiB (supervisor.c `open_surface`).
pub const FRAMEBUFFER1: usize = if cfg!(fogona_board) { 0x0860_0000 } else { 0x0880_0000 };
pub const FRAMEBUFFER2: usize = 0x08b0_0000;
/// Where a surface begins in its first page (services/display/process.rs `OPEN_SURFACE`).
pub const SURFACE_START: usize = if cfg!(fogona_board) { 1536 } else { 0 };
pub const LOG_PAGE: usize = 0x0900_0000;
/// The 64 KiB window shared with Storage (data.rs): AArch32 only. On
/// AArch64 the file bridge (services/files) maps it, not this process, and
/// its own window with this process is FILES_WINDOW (datalink.rs).
pub const STORAGE_WINDOW: usize = 0x0913_0000;
pub const FILES_WINDOW: usize = 0x091b_0000;
pub const GPU_WINDOW: usize = 0x091d_0000;
pub const INITFS: usize = 0x1000_0000;
pub const INITFS_BYTES: usize = 0x0600_0000;
/// The emulator's hot-swap window (hotswap.rs, supervisor.c `open_runtime`):
/// 16 MiB of guest RAM the Mac writes, cached and never executable. Mapped
/// on the AArch64 emulator only.
pub const HOTSWAP: usize = 0x1800_0000;
pub const HOTSWAP_BYTES: usize = 0x0100_0000;
pub const POOL_VA: usize = 0x2000_0000;

/// Where the pool is mapped in this process (pool.rs `page_va`).
#[inline(always)]
pub fn pool_base() -> usize {
    POOL_VA
}

pub const PRIORITY: u32 = 100;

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
    /// MCS only: a pending reply, and a thread's share of the CPU.
    Reply,
    SchedContext,
}
pub fn object_type(o: Object) -> u32 {
    unsafe { open_object_type(o as u32) }
}

pub fn retype(untyped: u32, o: Object, bits: u32, slot: u32) -> Result<(), i32> {
    check(unsafe { open_retype(untyped, object_type(o), bits, SLOT_CNODE, slot) })
}
/// seL4_FailedLookup: a mapping found no page table at some level.
pub const FAILED_LOOKUP: i32 = 6;
fn check(e: i32) -> Result<(), i32> {
    if e == 0 { Ok(()) } else { Err(e) }
}
/// Map a page of memory, or change the rights of one mapped at `va` already.
/// It is read-only unless `writable` and Execute-Never unless `exec`; asking
/// for both gives a writable page that cannot be executed.
pub fn page_map(frame: u32, pd: u32, va: u64, writable: bool, exec: bool) -> Result<(), i32> {
    check(unsafe { open_page_map(frame, pd, word(va)?, writable as i32, 1, exec as i32) })
}
pub fn device_map(frame: u32, pd: u32, va: u64) -> Result<(), i32> {
    check(unsafe { open_page_map(frame, pd, word(va)?, 1, 0, 0) })
}
/// seL4_RangeError.
pub const RANGE_ERROR: i32 = 4;
/// An app address as the kernel's word: an address a 32-bit kernel cannot
/// name is refused, never cut.
fn word(va: u64) -> Result<usize, i32> {
    usize::try_from(va).map_err(|_| RANGE_ERROR)
}
pub fn page_unmap(frame: u32) {
    unsafe { open_page_unmap(frame) };
}
/// Make instructions written through another mapping visible to execution.
pub fn page_unify(frame: u32) {
    unsafe { open_page_unify(frame, PAGE as u32) };
}
pub fn pt_map(pt: u32, pd: u32, va: u64) -> Result<(), i32> {
    check(unsafe { open_pt_map(pt, pd, word(va)?) })
}
pub fn pt_unmap(pt: u32) -> Result<(), i32> {
    check(unsafe { open_pt_unmap(pt) })
}
pub fn asid_assign(pd: u32) -> Result<(), i32> {
    check(unsafe { open_asid_assign(SLOT_ASID, pd) })
}
pub fn copy(dest: u32, src: u32) -> Result<(), i32> {
    check(unsafe { open_cnode_copy(SLOT_CNODE, dest, CNODE_BITS, SLOT_CNODE, src, CNODE_BITS) })
}
/// Copy into another CNode (an app's), at `slot` of `bits` depth.
pub fn mint_into(cnode: u32, slot: u32, bits: u32, src: u32, badge: u32, rights: u32) -> Result<(), i32> {
    check(unsafe { open_cnode_mint(cnode, slot, bits, SLOT_CNODE, src, CNODE_BITS, rights, badge) })
}
pub fn delete(slot: u32) {
    unsafe { open_cnode_delete(SLOT_CNODE, slot, CNODE_BITS) };
}
pub fn revoke(slot: u32) {
    unsafe { open_cnode_revoke(SLOT_CNODE, slot, CNODE_BITS) };
}
pub fn save_caller(slot: u32) -> Result<(), i32> {
    check(unsafe { open_save_caller(SLOT_CNODE, slot, CNODE_BITS) })?;
    // AArch64: the caller's whole registers go with its reply (`send`).
    #[cfg(target_arch = "aarch64")]
    calls::keep(slot);
    Ok(())
}
pub fn tcb_configure(tcb: u32, fault_ep: u32, cspace: u32, cspace_bits: u32, vspace: u32) -> Result<(), i32> {
    check(unsafe { open_tcb_configure(tcb, fault_ep, cspace, cspace_bits, vspace) })?;
    if mcs() {
        return Ok(()); // priority comes with the scheduling context (tcb_schedule)
    }
    check(unsafe { open_tcb_priority(tcb, SLOT_AUTHORITY, PRIORITY) })
}

/// The kernel has MCS scheduling contexts (kernel/sel4/build.py).
pub fn mcs() -> bool {
    unsafe { open_is_mcs() != 0 }
}

/// The supervisor's SchedControl capability (MCS).
pub const SLOT_SCHED_CONTROL: u32 = 13;
/// Size of a scheduling context object (bits; seL4's minimum is 7).
pub const SCHED_CONTEXT_BITS: u32 = 8;

/// A share of the CPU for an app thread (MCS): `budget` of every `period`
/// microseconds at `priority`. Equal budget and period is round robin.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Tier {
    pub priority: u32,
    pub budget_us: u32,
    pub period_us: u32,
    /// The core it runs on (docs/8ms-frame-pipeline-rfc.md): 0 holds the
    /// services and this process, 1 the app in front, the rest as cores.rs
    /// places them.
    pub core: u32,
}
/// Apps in the background: round robin at 100, 10 ms slices, spread over the
/// cores from 2 up (cores.rs).
pub fn tier_background(app: usize) -> Tier {
    Tier { priority: PRIORITY, budget_us: 10_000, period_us: 10_000, core: super::cores::background(app, cores()) }
}
/// The app in front's other processes: as the background, but on core 1
/// with it (cores.rs `family`).
pub fn tier_family(app: usize) -> Tier {
    Tier { core: super::cores::family(app, cores()), ..tier_background(app) }
}
/// The app in front, on its own core (cores.rs `front`). With MCS also above the services, but
/// at most 6 ms of every 8, so a busy app cannot starve Audio, Radio or Touch
/// when cores are short (the RFC's MCS budget). Without MCS budgets nothing
/// bounds it, so it keeps the services' priority and relies on its own core.
pub fn tier_foreground() -> Tier {
    let priority = if mcs() { 120 } else { PRIORITY };
    Tier { priority, budget_us: 6_000, period_us: 8_000, core: super::cores::front(cores()) }
}
/// (10 Dec: Home's Edit mode drew a frame every 25 ms on its one core while the two big cores beside
/// it stood idle) thread `slot` of an app in `tier`: the app in front's first thread on its core, its
/// other threads on the big cores of its family (cores.rs `family`), so work it splits runs side by side.
/// With fewer cores all of them share the one of the app in front (the emulator, the Moto G Pure): there its first thread, which draws and
/// takes the touches, goes before the others by one step, and they have what it leaves: a list that is read or a download that is unpacked
/// beside it does not hold a frame up. (Only with budgets: without them they would be under the apps behind.)
pub fn tier_thread(tier: Tier, slot: usize) -> Tier {
    let front = super::cores::front(cores());
    if slot == 0 || tier.core != front {
        return tier;
    }
    if cores() < 8 {
        return if mcs() { Tier { priority: tier.priority - 1, ..tier } } else { tier };
    }
    Tier { core: super::cores::family(slot - 1, cores()), ..tier }
}
/// SchedControl capabilities for cores 1-7 (supervisor.c): slots 20 to 26.
const SLOT_SCHED_CORES: u32 = 20;

static CORES: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
/// Cores apps can run on, 1 to cores::MAX (8): under MCS those the supervisor gave
/// SchedControl capabilities for, otherwise those the kernel was built for.
pub fn cores() -> u32 {
    let known = CORES.load(core::sync::atomic::Ordering::Relaxed);
    if known != 0 {
        return known;
    }
    if !mcs() {
        let n = unsafe { open_cores() }.clamp(1, super::cores::MAX);
        CORES.store(n, core::sync::atomic::Ordering::Relaxed);
        return n;
    }
    let mut n = 1;
    while n < super::cores::MAX && copy(SLOT_PROBE, SLOT_SCHED_CORES + n - 1).is_ok() {
        delete(SLOT_PROBE);
        n += 1;
    }
    CORES.store(n, core::sync::atomic::Ordering::Relaxed);
    n
}

/// Put `tcb` on scheduling context `sc` in `tier`; with `fault_ep` (a
/// capability in this CSpace) the first time, 0 to change tier later. A
/// tier's core that does not exist folds onto the ones that do.
pub fn tcb_schedule(tcb: u32, sc: u32, fault_ep: u32, tier: Tier) -> Result<(), i32> {
    let core = tier.core % cores();
    let control = if core == 0 { SLOT_SCHED_CONTROL } else { SLOT_SCHED_CORES + core - 1 };
    check(unsafe { open_tcb_schedule(tcb, SLOT_AUTHORITY, tier.priority, sc, fault_ep, control, tier.budget_us, tier.period_us, core) })
}

/// Move a capability within this CSpace.
pub fn move_cap(dest: u32, src: u32) -> Result<(), i32> {
    check(unsafe { open_cnode_move(SLOT_CNODE, dest, CNODE_BITS, src, CNODE_BITS) })
}
/// Where the next receive's Reply object lives (MCS; see sel4.c).
pub const SLOT_REPLY: u32 = 31;

/// seL4_UserContext on AArch32.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Regs {
    pub pc: u32,
    pub sp: u32,
    pub cpsr: u32,
    pub r0: u32,
    pub r1: u32,
    pub r8: u32,
    pub r9: u32,
    pub r10: u32,
    pub r11: u32,
    pub r12: u32,
    pub r2: u32,
    pub r3: u32,
    pub r4: u32,
    pub r5: u32,
    pub r6: u32,
    pub r7: u32,
    pub r14: u32,
    pub tpidrurw: u32,
    pub tpidruro: u32,
}
pub fn tcb_write(tcb: u32, resume: bool, regs: &Regs) -> Result<(), i32> {
    check(unsafe { open_tcb_write(tcb, resume as i32, regs as *const Regs as *const u32) })
}
pub fn tcb_read(tcb: u32) -> Result<Regs, i32> {
    let mut r = Regs::default();
    check(unsafe { open_tcb_read(tcb, &mut r as *mut Regs as *mut u32) })?;
    Ok(r)
}
pub fn tcb_set_tls(tcb: u32, base: u64) -> Result<(), i32> {
    check(unsafe { open_tcb_set_tls(tcb, word(base)?) })
}
pub fn tcb_suspend(tcb: u32) {
    unsafe { open_tcb_suspend(tcb) };
}
pub fn tcb_resume(tcb: u32) {
    unsafe { open_tcb_resume(tcb) };
}

pub const FAULT_UNKNOWN_SYSCALL: u32 = 2;
pub const FAULT_USER_EXCEPTION: u32 = 3;
pub const FAULT_VM: u32 = 5;
/// MCS: a thread ran out of budget with a timeout handler (none are set).
pub const FAULT_TIMEOUT: u32 = 0x105;
/// MR layout of an unknown-syscall fault: r0..r7, FaultIP, SP, LR, CPSR, number.
pub const MR_FAULT_IP: usize = 8;
pub const MR_SP: usize = 9;
pub const MR_LR: usize = 10;
pub const MR_CPSR: usize = 11;
pub const MR_SYSCALL: usize = 12;

pub struct Received {
    pub label: u32,
    pub length: u32,
    pub badge: u32,
    pub mrs: [u32; 16],
}
#[cfg(target_arch = "aarch64")]
pub fn receive(block: bool) -> Received {
    calls::receive(block)
}
#[cfg(not(target_arch = "aarch64"))]
pub fn receive(block: bool) -> Received {
    let mut r = Received { label: 0, length: 0, badge: 0, mrs: [0; 16] };
    let info = unsafe { open_receive(SLOT_FAULT_EP, block as i32, &mut r.badge, r.mrs.as_mut_ptr()) };
    r.label = info >> 16;
    // MCS adds a Timeout fault (5) before VMFault, which becomes 6; keep the
    // labels this file names (FAULT_VM is the VMFault of the kernel without MCS).
    if r.badge != 0 && mcs() {
        r.label = match r.label {
            6 => FAULT_VM,
            5 => FAULT_TIMEOUT,
            l => l,
        };
    }
    r.length = info & 0xffff;
    r
}
#[cfg(not(target_arch = "aarch64"))]
pub fn reply(mrs: &[u32]) {
    unsafe { open_reply(mrs.as_ptr(), mrs.len() as u32) }
}
#[cfg(not(target_arch = "aarch64"))]
pub fn send(cap: u32, mrs: &[u32]) {
    unsafe { open_send(cap, mrs.as_ptr(), mrs.len() as u32) }
}
#[cfg(target_arch = "aarch64")]
pub use calls::{reply, send, set_result, show, wide, widened};

/// AArch64: the runtime answers calls in 32-bit words, but a thread's
/// registers are 64-bit, and Linux returns from a call with every register
/// but x0 as it was. So each fault is received whole and kept: what the
/// dispatcher was shown (`show`, the call translated by ../arch/enter64.rs)
/// and the 64-bit words it came from. An answer word the runtime left as
/// shown goes back as the thread had it; one it changed goes back as that
/// 32-bit value. x0 of an answered system call is always its result
/// (enter64::widen): the whole address for a call that answers one
/// (`set_result`: mmap, brk). A saved reply keeps its call's words until it
/// is sent.
#[cfg(target_arch = "aarch64")]
mod calls {
    use super::{receive64, reply64, send64, Received, SLOT_FAULT_EP};
    use alloc::vec::Vec;

    const WORDS: usize = 16;
    #[derive(Clone, Copy)]
    struct Call {
        syscall: bool,
        wide: [u64; WORDS],
        shown: [u32; WORDS],
        /// An address answer: its 32-bit form, and the whole value.
        result: Option<(u32, u64)>,
    }
    const NONE: Call = Call { syscall: true, wide: [0; WORDS], shown: [0; WORDS], result: None };
    // One thread serves every fault, and no caller keeps a reference.
    static mut CURRENT: Call = NONE;
    /// The calls whose threads wait, by the slot of their saved reply. One row
    /// per waiting thread, so a look through the slots is quick.
    struct Saved {
        slots: Vec<u32>,
        calls: Vec<Call>,
    }
    impl Saved {
        fn find(&self, slot: u32) -> Option<usize> {
            self.slots.iter().position(|&s| s == slot)
        }
    }
    static mut SAVED: Saved = Saved { slots: Vec::new(), calls: Vec::new() };
    fn current() -> &'static mut Call {
        unsafe { &mut *core::ptr::addr_of_mut!(CURRENT) }
    }
    fn saved() -> &'static mut Saved {
        unsafe { &mut *core::ptr::addr_of_mut!(SAVED) }
    }

    pub fn receive(block: bool) -> Received {
        let w = receive64(block);
        let mut r = Received { label: w.label, length: w.length, badge: w.badge as u32, mrs: [0; 16] };
        for (n, v) in r.mrs.iter_mut().enumerate() {
            *v = w.mrs[n] as u32;
        }
        *current() = Call { syscall: w.label == super::FAULT_UNKNOWN_SYSCALL, wide: w.mrs, shown: r.mrs, result: None };
        let _ = SLOT_FAULT_EP;
        r
    }
    /// The fault being served, in full.
    pub fn wide() -> [u64; WORDS] {
        current().wide
    }
    /// The 32-bit words the dispatcher is given for it.
    pub fn show(mrs: &[u32; 16]) {
        current().shown = *mrs;
    }
    /// The call being served answers the whole address `whole`, which the
    /// dispatcher's 32-bit words carry as `low`.
    pub fn set_result(low: u32, whole: u64) {
        current().result = Some((low, whole));
    }
    pub fn keep(slot: u32) {
        let s = saved();
        match s.find(slot) {
            Some(i) => s.calls[i] = *current(),
            None => {
                s.slots.push(slot);
                s.calls.push(*current());
            }
        }
    }
    fn widen(call: &Call, mrs: &[u32], out: &mut [u64; WORDS]) -> usize {
        super::super::arch::enter64::widen(call.syscall, &call.wide, &call.shown, mrs, call.result, out)
    }
    pub fn reply(mrs: &[u32]) {
        let mut out = [0u64; WORDS];
        let n = widen(current(), mrs, &mut out);
        reply64(&out[..n]);
    }
    /// The 64-bit words an answer of `mrs` would give the thread waiting on
    /// saved reply `cap` (None: the call being served), without sending it.
    pub fn widened(cap: Option<u32>, mrs: &[u32]) -> [u64; WORDS] {
        let call = match cap {
            Some(c) => saved().find(c).map_or(NONE, |i| saved().calls[i]),
            None => *current(),
        };
        let mut out = [0u64; WORDS];
        widen(&call, mrs, &mut out);
        out
    }
    pub fn send(cap: u32, mrs: &[u32]) {
        let s = saved();
        let call = s.find(cap).map_or(NONE, |i| {
            s.slots.swap_remove(i);
            s.calls.swap_remove(i)
        });
        let mut out = [0u64; WORDS];
        let n = widen(&call, mrs, &mut out);
        send64(cap, &out[..n]);
    }
}
/// AArch64: the kernel's whole thread context (runtime/arch `Context`, 36
/// words) and fault messages in full 64-bit words (sel4.c). The 32-bit
/// `Regs`, `receive` and `reply` forms cut addresses there, and sel4.c
/// refuses the `Regs` ones.
#[cfg(target_arch = "aarch64")]
mod wide {
    extern "C" {
        fn open_tcb_write64(tcb: u32, resume: i32, regs: *const u64) -> i32;
        fn open_tcb_read64(tcb: u32, regs: *mut u64) -> i32;
        fn open_receive64(ep: u32, block: i32, badge: *mut u64, mrs: *mut u64) -> u32;
        fn open_reply64(mrs: *const u64, length: u32);
        fn open_send64(cap: u32, mrs: *const u64, length: u32);
    }
    use super::super::arch::{Context, MAX_CONTEXT};
    use super::{check, mcs, FAULT_TIMEOUT, FAULT_VM, SLOT_FAULT_EP};
    pub fn tcb_read_context(tcb: u32) -> Result<Context, i32> {
        let mut c = Context { words: [0; MAX_CONTEXT] };
        check(unsafe { open_tcb_read64(tcb, c.words.as_mut_ptr()) })?;
        Ok(c)
    }
    pub fn tcb_write_context(tcb: u32, resume: bool, c: &Context) -> Result<(), i32> {
        check(unsafe { open_tcb_write64(tcb, resume as i32, c.words.as_ptr()) })
    }
    /// A fault or message with its words whole: label, length, badge, MRs.
    pub struct Received64 {
        pub label: u32,
        pub length: u32,
        pub badge: u64,
        pub mrs: [u64; 16],
    }
    pub fn receive64(block: bool) -> Received64 {
        let mut r = Received64 { label: 0, length: 0, badge: 0, mrs: [0; 16] };
        let info = unsafe { open_receive64(SLOT_FAULT_EP, block as i32, &mut r.badge, r.mrs.as_mut_ptr()) };
        r.label = info >> 16;
        // The same MCS label renumbering as `receive`.
        if r.badge != 0 && mcs() {
            r.label = match r.label {
                6 => FAULT_VM,
                5 => FAULT_TIMEOUT,
                l => l,
            };
        }
        r.length = info & 0xffff;
        r
    }
    pub fn reply64(mrs: &[u64]) {
        unsafe { open_reply64(mrs.as_ptr(), mrs.len() as u32) }
    }
    pub fn send64(cap: u32, mrs: &[u64]) {
        unsafe { open_send64(cap, mrs.as_ptr(), mrs.len() as u32) }
    }
}
#[cfg(target_arch = "aarch64")]
#[allow(unused_imports)]
pub use wide::*;
pub fn yield_now() {
    unsafe { open_yield() }
}

/// The generic timer, which user mode may read directly.
#[cfg(all(target_os = "none", target_arch = "aarch64"))]
pub fn counter() -> u64 {
    super::arch::counter()
}
#[cfg(all(target_os = "none", target_arch = "aarch64"))]
pub fn counter_hz() -> u64 {
    super::arch::counter_frequency().max(1)
}
// On a host the test's kernel keeps the time, the memory the supervisor
// would map at fixed addresses, and the log (tests/integration/glue).
#[cfg(not(target_os = "none"))]
extern "C" {
    fn open_host_counter() -> u64;
    fn open_host_counter_hz() -> u64;
    fn open_host_fixed(addr: usize, len: usize) -> usize;
    fn open_host_log(bytes: *const u8, len: usize);
}
#[cfg(not(target_os = "none"))]
pub fn counter() -> u64 {
    unsafe { open_host_counter() }
}
#[cfg(not(target_os = "none"))]
pub fn counter_hz() -> u64 {
    unsafe { open_host_counter_hz() }.max(1)
}
/// A line for the log, where a host keeps it.
#[cfg(not(target_os = "none"))]
pub fn host_log(bytes: &[u8]) {
    unsafe { open_host_log(bytes.as_ptr(), bytes.len()) }
}

/// Where `len` bytes at `addr` of this process's fixed map (above) are.
/// On the phone that is `addr`: the supervisor mapped them there, and this
/// is no code at all. A host has no such map, so its test's kernel says
/// where it keeps them. Every use of a fixed address goes through here.
#[cfg(target_os = "none")]
#[inline(always)]
pub fn fixed(addr: usize, _len: usize) -> usize {
    addr
}
#[cfg(not(target_os = "none"))]
pub fn fixed(addr: usize, len: usize) -> usize {
    unsafe { open_host_fixed(addr, len) }
}
#[cfg(target_arch = "arm")]
pub fn counter() -> u64 {
    let (lo, hi): (u32, u32);
    unsafe {
        core::arch::asm!("isb", "mrrc p15, 1, {lo}, {hi}, c14", lo = out(reg) lo, hi = out(reg) hi);
    }
    (u64::from(hi) << 32) | u64::from(lo)
}
#[cfg(target_arch = "arm")]
pub fn counter_hz() -> u64 {
    let f: u32;
    unsafe { core::arch::asm!("mrc p15, 0, {f}, c14, c0, 0", f = out(reg) f) };
    u64::from(f.max(1))
}
#[path = "../../services/hwseed.rs"]
mod hwseed;
/// Seed the runtime's generator from timer jitter: the counter read after
/// each yield to the other processes (how long a round of them takes varies
/// with their work, interrupts, caches and the other cores). False, with a
/// log line, if the jitter found is not enough; then no app starts and
/// getrandom fails. Starting an app tries again.
pub fn entropy_collect(drbg: &mut super::entropy::Drbg) -> bool {
    let (samples, bits) = super::entropy::gather(drbg, &mut || {
        yield_now();
        counter() as u32
    });
    // "entropy: seeded from the hardware source and timer jitter", "entropy:
    // seeded from timer jitter" (the hardware gave nothing this boot), or
    // "entropy: too little timer jitter": no app will start.
    let how = match (drbg.seeded(), drbg.hardware) {
        (true, true) => "seeded from the hardware source and",
        (true, false) => "seeded from",
        _ => "too little",
    };
    crate::log!("entropy: {} timer jitter ({} bits credited to {} samples)", how, bits, samples);
    drbg.seeded()
}

/// The runtime's generator, seeded if `entropy_collect` could.
pub fn entropy_boot() -> super::entropy::Drbg {
    let mut drbg = super::entropy::Drbg::new(super::sentinel::sha256);
    if let Some(mut seed) = unsafe { hwseed::take(fixed(hwseed::OPEN as usize, 36) as *mut u32) } {
        drbg.mix_hardware(&seed);
        hwseed::wipe(&mut seed);
    }
    entropy_collect(&mut drbg);
    drbg
}

/// CLOCK_MONOTONIC. AArch64 apps' vDSO computes the same from the same
/// counter and frequency (arch/vdso64.rs `ns`), without a system call.
/// Called, not inlined: 18 instructions at about 160 places.
#[inline(never)]
pub fn now_ns() -> u64 {
    super::arch::vdso64::ns(counter(), counter_hz())
}
