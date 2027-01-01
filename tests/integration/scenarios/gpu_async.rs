//! What a GPU draw costs everybody else today: the Open Runtime serves every
//! app's system calls and page faults from one loop, and that loop is inside
//! a synchronous call to the GPU service until the draw's fence retires.
//!
//! BASELINE tests: each `baseline_...` test records the behaviour of the
//! sources as shipped and passes because of the serialization. The assertion
//! to flip once draws are submitted asynchronously is marked `FLIP`.
//!
//! Shipped and unchanged on the path of a draw:
//!   runtime/open/gpu.rs                      `GpuClient::ioctl` -> `Link::call`
//!   targets/moto-g-play-2024/gpu_mesh.rs     `mesh_open`, `mesh_draw_sync`
//!   targets/moto-g-play-2024/gpu_play.rs     `activate`, `stop_play`
//!   targets/moto-g-play-2024/gpu_wait.rs     `until`, the blocking wait
//!   runtime/open/sender.rs                   the badge of a caller
//!
//! What is assumed (a stand-in, not the phone's code):
//!   1. `Loop` copies the receive loop of runtime/open/mod.rs `run`: one
//!      thread, one endpoint in order of arrival, each message handled to its
//!      end before the next receive. mod.rs does not build for a host;
//!      `the_stand_ins_match_the_shipped_glue` checks the lines it copies.
//!   2. `Link::call` returns when the service replies, as seL4_Call does.
//!      The runtime's side is a plain Rust call on the loop's only thread.
//!   3. The GPU raises its fence, and the interrupt, `DRAW_NS` after the kick.
//!      The wait glue of gpu.rs (`wait_condition`, `WaitHardware`) is copied.
//!   4. CPU work takes no virtual time. Only a blocked wait moves the clock,
//!      so every latency here is waiting, never the cost of the work.
//! Nothing here says when a caller is served: that is only recorded.
//!
//! A host build has the 0x8a draw ioctl only with `--cfg fogona_vulkan`.
//! Without it the draw enters as SUBMIT_PASS, through the same
//! `with_link(|l| l.call(..))`, and the link gives it to `mesh_draw_sync` too.
#![allow(dead_code, unused_unsafe)]
use crate::kernel::clock;
use crate::open::gpu::{self, proto};
use crate::open::sender::{fault_badge, fault_sender};
use crate::open::vma::Access;
use crate::protocol::{Message, BUSY, DENIED, INVALID, OFFLINE, OK};
use crate::world::*;
use std::cell::RefCell;
use std::rc::Rc;

#[path = "../../../targets/moto-g-play-2024/gpu_address_space.rs"]
mod gpu_address_space;
#[path = "../../../targets/moto-g-play-2024/gpu_flight.rs"]
mod gpu_flight;
#[path = "../../../targets/moto-g-play-2024/gpu_mesh.rs"]
mod gpu_mesh;
#[path = "../../../targets/moto-g-play-2024/gpu_play.rs"]
mod play_source;
/// gpu_play.rs as gpu_mesh.rs names it: a test build keeps its key import private.
mod gpu_play {
    pub(super) use super::play_source::{authenticate, activate, clear_code, forget, map, root, COUNT, STAGE};
    pub(super) use super::TEST_PUBLIC as PUBLIC;
}
#[path = "../../../targets/moto-g-play-2024/gpu_pool.rs"]
mod gpu_pool;
#[cfg(gpu_fault_test)]
#[path = "../../../targets/moto-g-play-2024/gpu_fault.rs"]
mod gpu_fault;
#[path = "../../../targets/moto-g-play-2024/gpu_recover.rs"]
mod gpu_recover;
#[path = "../../../targets/moto-g-play-2024/gpu_wait.rs"]
mod gpu_wait;

/// The service's side of a draw it answers at the kick.
#[path = "gpu_retire.rs"]
mod retire;
/// The whole of it: apps, the runtime's half and the service's loop.
#[cfg(fogona_vulkan)]
#[path = "gpu_joined.rs"]
mod joined;
#[cfg(any(fogona_gpu_rate_diag, fogona_gpu_governor))]
#[path = "../../../targets/moto-g-play-2024/gpu_rate.rs"]
mod gpu_rate;
#[cfg(fogona_gpu_rate_diag)]
#[path = "../../../targets/moto-g-play-2024/gpu_meter.rs"]
mod gpu_meter;
#[cfg(fogona_gpu_governor)]
#[path = "../../../services/gpu/governor.rs"]
mod governor;
#[cfg(fogona_gpu_governor)]
#[path = "../../../targets/moto-g-play-2024/gpu_clock.rs"]
mod gpu_clock;
#[cfg(fogona_gpu_governor)]
#[path = "../../../targets/moto-g-play-2024/gpu_ceiling.rs"]
mod gpu_ceiling;
#[cfg(fogona_gpu_governor)]
#[path = "../../../targets/moto-g-play-2024/gpu_governor.rs"]
mod gpu_governor;

const MS: u64 = 1_000_000;
const DRAW_NS: u64 = 20 * MS;
#[cfg(fogona_vulkan)]
const DRAW_OP: u32 = proto::OP_VK_PLAY;
#[cfg(not(fogona_vulkan))]
const DRAW_OP: u32 = proto::OP_3D_SUBMIT_PASS;

// ---- the hardware edge that gpu_mesh.rs and gpu_play.rs name in gpu.rs ----

const SMMU_CB0_FSR_OFF: usize = 0x58;
const FENCE_TS_PA: u32 = 0xf102_8040;
const CCU_TS_PA: u32 = 0xf102_8048;
const CCU_DEPTH_TS_PA: u32 = 0xf102_8050;
const HANDOFF_PA: u32 = 0xf103_f000;
const HANDOFF_MAGIC: u32 = 0x4750_5531;
const PASS3D_TEXDESC_PA: u32 = 0xf1f6_0000;
/// gpu_recover.rs: the address space without a page.
const EMPTY: u64 = 0x0203_0000_f100_4000;
const A6XX_RBBM_GBIF_HALT: usize = 0x16;
const A6XX_RBBM_GBIF_HALT_ACK: usize = 0x17;
const A6XX_RBBM_INT_CLEAR_CMD: usize = 0x37;
const A6XX_RBBM_INT_0_MASK: usize = 0x38;
const A6XX_RBBM_SW_RESET_CMD: usize = 0x43;
const A6XX_RBBM_INT_0_STATUS: usize = 0x201;
const A6XX_RBBM_STATUS: usize = 0x210;
const A6XX_CP_RB_RPTR: usize = 0x806;
const A6XX_CP_RB_WPTR: usize = 0x807;
const A6XX_CP_SQE_CNTL: usize = 0x808;
const A6XX_GBIF_HALT: usize = 0x3c45;
const A6XX_GBIF_HALT_ACK: usize = 0x3c46;
const DATA_PA: u32 = 0xf2c0_0000;
const GEM_POOL_PA: u32 = 0xf340_0000;
const GEM_POOL_END: u32 = 0xf400_0000;
/// Where a world's own arena starts (gpu_world_memory.rs `LOW`).
const WORLD_PA: u32 = 0xce00_0000;
/// gpu.rs, and as much of the DRAM there as a surface takes.
const OPEN_SURF_PA: [u32; 3] = [0xd600_0600, 0xd660_0600, 0xd6b0_0600];
const NORMAL: u64 = 0x0100_0000_f100_0000;
const RES_EMPTY: u8 = 0;
const RES_BUF: u8 = 1;
const RES_TEX: u8 = 2;
const RES_TARGET: u8 = 3;
const CP_EVENT_WRITE: u32 = 0x46;
const CP_WAIT_FOR_IDLE: u32 = 0x26;
const CP_INDIRECT_BUFFER: u32 = 0x3f;
/// process.rs `window` in a test build.
#[cfg(fogona_vulkan)]
fn window() -> &'static mut [u8] {
    joined::window()
}
/// Virtual microseconds as the service's tick.
const TICKS_PER_MS: u32 = 1000;
#[allow(non_upper_case_globals)]
static ticks_per_ms: u32 = TICKS_PER_MS;

struct Hardware {
    /// (first address, words): fence page, handoff page, GPU data and pool.
    memory: Vec<(u32, Vec<u64>)>,
    root: u64,
    packets: Vec<u32>,
    /// The submitted fence and when the GPU will write it.
    pending: Option<(u32, u64)>,
    kicks: Vec<u64>,
    /// The packets of each kick.
    kicked: Vec<Vec<u32>>,
    /// What the GPU draws: the address and the pixel it writes with its fence.
    paints: Option<(u32, u32)>,
    /// The same for a whole picture, by the installed commands (gpu_direct.rs).
    #[cfg(fogona_vulkan)]
    draws: Option<joined::direct::Drawing>,
    /// All memory a mesh draw may use (arena, tables, code, staging, target,
    /// pool) as it was at the kick. Kept until the root is given back.
    guard: Option<Vec<Vec<u64>>>,
    trouble: Trouble,
    /// gpu_fault.rs: what the cable asked for.
    asked: u32,
    /// What gpu_recover.rs drives, as it left it.
    reset: Reset,
    /// The clock controller (its failures: test_gpu_clock.rs), the page the
    /// supervisor writes, and a game's work: fixed and scaling microseconds.
    clocks: Clocks,
    ceiling: [u32; 16],
    work: Option<(u64, u64)>,
    /// How long the CPU takes to switch the root: once before a kick, once
    /// at the retirement.
    switch_ns: u64,
    /// How long a draw takes.
    draw_ns: u64,
    /// How long the MMU takes to drop its cached translations, and until when.
    tlb_ns: u64,
    tlb_until: u64,
    /// The pages a mesh draw found (gpu_direct.rs `reach`).
    tlb: Vec<(u32, u32)>,
    invalidated: Vec<(usize, u32)>,
}
#[derive(Clone, Copy)]
struct Clocks {
    l: u32,
    alpha: u32,
    cfg: u32,
    /// The branches to the core: always-on side, core (gpu_clock.rs `feed`).
    fed: [u32; 2],
    /// The CP's cycles up to `since`, in thousandths.
    cycles: u64,
    since: u64,
}
impl Clocks {
    fn khz(&self) -> u64 {
        if self.cfg == 0x501 { 600_000 } else { (u64::from(self.l) * 65_536 + u64::from(self.alpha)) * 9_600 / 65_536 }
    }
    /// Counts the cycles so far at the present rate.
    fn count(&mut self) {
        let now = clock::now_ns() / 1000;
        self.cycles += now.saturating_sub(self.since) * self.khz();
        self.since = now;
    }
}
#[derive(Clone, Copy, Default)]
struct Reset {
    sqe: u32,
    units: u32,
    bus: u32,
    /// Both ways to memory were halted and said so.
    halted: bool,
    /// The bus said that its clients stopped.
    clients: bool,
    pulses: u32,
    /// Started after the reset, before it was told where its program is.
    astray: bool,
    scratch: u32,
    /// The proof job: where, how many pixels, which.
    fill: Option<(u32, u32, u32)>,
}
/// What goes wrong with the hardware (gpu_retire.rs).
#[derive(Clone, Copy, Default)]
struct Trouble {
    /// The GPU never says that it stopped: no reset, offline for good.
    halt_stuck: bool,
    /// The bus's arbiter alone does not.
    arbiter_stuck: bool,
    /// The fault does not clear.
    fault_stays: bool,
    /// The MMU would hold a faulting access back.
    stalls: bool,
    /// The reset does not bring a hung unit to rest.
    reset_dead: bool,
    /// The GPU reaches for memory once the halts are lifted.
    restless: bool,
    /// The reset does not reach the command processor.
    reset_deaf: bool,
    /// It does not start again.
    no_start: bool,
    /// The proof job never ends, or leaves a wrong pixel.
    proof_lost: bool,
    proof_wrong: bool,
    lost_irq: bool,
    hang: bool,
    never_idle: bool,
    fault: bool,
    /// The next draw faults as it starts.
    fault_at_kick: bool,
    stuck_restore: bool,
    no_timer: bool,
}
thread_local! {
    static HW: RefCell<Hardware> = RefCell::new(Hardware::new());
}
impl Hardware {
    fn new() -> Self {
        let block = |base: u32, bytes: usize| (base, vec![0u64; bytes / 8]);
        let mut h = Self {
            memory: vec![
                block(0xf102_8000, 0x1000),
                block(HANDOFF_PA, 0x1000),
                block(DATA_PA, (GEM_POOL_END - DATA_PA) as usize),
                block(WORLD_PA, 0x20_0000),
                block(EMPTY as u32, 0x1000),
                block(PASS3D_TEXDESC_PA, 0x1000),
            ],
            root: NORMAL,
            packets: vec![],
            pending: None,
            kicks: vec![],
            kicked: vec![],
            paints: None,
            #[cfg(fogona_vulkan)]
            draws: None,
            guard: None,
            trouble: Trouble::default(),
            asked: 0,
            reset: Reset { sqe: 1, ..Reset::default() },
            clocks: Clocks { l: 33, alpha: 0x5555, cfg: 0x101, fed: [1; 2], cycles: 1 << 50, since: 0 },
            ceiling: [0; 16],
            work: None,
            switch_ns: 0,
            draw_ns: DRAW_NS,
            tlb_ns: 0,
            tlb_until: 0,
            tlb: vec![],
            invalidated: vec![],
        };
        unsafe {
            (h.address(HANDOFF_PA) as *mut u32).write_volatile(HANDOFF_MAGIC);
            (h.address(HANDOFF_PA + 12) as *mut u32).write_volatile(1);
        }
        h
    }
    /// When the service's notification is signalled for the draw, if it is.
    fn irq_at(&self) -> Option<u64> {
        self.pending.filter(|_| !self.trouble.lost_irq && !self.trouble.hang).map(|(_, at)| at)
    }
    /// The GPU's own progress: it writes the fence when its time has come.
    fn progress(&mut self) {
        if let Some((seq, at)) = self.pending {
            if clock::now_ns() >= at && !self.trouble.hang {
                self.pending = None;
                self.untouched();
                if let Some((pa, n, color)) = self.reset.fill.take() {
                    for i in 0..n {
                        let wrong = self.trouble.proof_wrong && i == n - 1;
                        unsafe { (self.address(pa + 4 * i) as *mut u32).write_volatile(if wrong { 0 } else { color }) };
                    }
                    let p = self.address(FENCE_TS_PA) as *mut u32;
                    return unsafe { p.write_volatile(seq) };
                }
                if let Some((pa, pixel)) = self.paints {
                    unsafe { (self.address(pa) as *mut u32).write_volatile(pixel) };
                    if self.guard.is_some() {
                        self.guard();
                    }
                }
                #[cfg(fogona_vulkan)]
                self.draw_rows(0..joined::direct::rows());
                let p = self.address(FENCE_TS_PA) as *mut u32;
                unsafe { p.write_volatile(seq) };
            }
        }
    }
    /// The memory is the GPU's from here on.
    fn guard(&mut self) {
        self.guard = Some(self.memory[2..4].iter().map(|(_, words)| words.clone()).collect());
    }
    /// Nobody wrote to what the draw owns since its kick.
    fn untouched(&self) {
        let Some(guard) = &self.guard else { return };
        for ((base, now), then) in self.memory[2..4].iter().zip(guard) {
            if now != then {
                let at = now.iter().zip(then).position(|(a, b)| a != b).unwrap();
                panic!("{:#x} was written while the draw owned it", *base as usize + at * 8);
            }
        }
    }
    fn address(&mut self, pa: u32) -> usize {
        for (base, words) in &mut self.memory {
            if pa >= *base && ((pa - *base) as usize) < words.len() * 8 {
                return words.as_mut_ptr() as usize + (pa - *base) as usize;
            }
        }
        panic!("unexpected device address {pa:x}");
    }
}
fn hw<T>(f: impl FnOnce(&mut Hardware) -> T) -> T {
    HW.with(|h| f(&mut h.borrow_mut()))
}
fn pa_to_va(pa: u32) -> usize {
    hw(|h| h.address(pa))
}
fn dram_r32(pa: u32) -> u32 {
    hw(|h| h.progress());
    unsafe { (pa_to_va(pa) as *const u32).read_volatile() }
}
fn dram_w32(pa: u32, v: u32) {
    unsafe { (pa_to_va(pa) as *mut u32).write_volatile(v) }
}
fn dram_w32_raw(pa: u32, v: u32) {
    dram_w32(pa, v)
}
fn dsb_sy() {}
fn ticks() -> u32 {
    (clock::now_ns() / 1000) as u32
}
fn mmio_byte_r64(_: usize) -> u64 {
    hw(|h| h.root)
}
fn mmio_byte_w64(_: usize, v: u64) {
    hw(|h| {
        assert!(h.guard.is_none() || h.pending.is_none(), "the root is switched under a running draw");
        h.untouched();
        // Leaving a private root under a job that was given up takes the proof
        // that it stopped, and the one way from there is the empty root.
        if h.reset.sqe == 3 {
            assert!(h.reset.halted || h.root == EMPTY, "the root is switched under a GPU that did not stop");
            assert!(v == EMPTY || h.root == EMPTY && h.reset.pulses > 0 && h.reset.units | h.reset.bus == 0);
        }
        h.guard = None;
        h.root = v
    });
    clock::advance_ns(hw(|h| h.switch_ns));
}
#[cfg(gpu_fault_test)]
fn fault_word() -> u32 {
    hw(|h| h.asked)
}
#[cfg(gpu_fault_test)]
fn exits() -> &'static std::sync::atomic::AtomicU32 {
    thread_local!(static EXITS: &'static std::sync::atomic::AtomicU32 = Box::leak(Box::default()));
    EXITS.with(|e| *e)
}
/// The kernel tells the supervisor of the address.
#[cfg(gpu_fault_test)]
fn exit_at(address: u32) -> ! {
    std::panic::panic_any(address)
}
/// The CP's own counter (gpu_rate.rs), the clock controller, and what
/// gpu_recover.rs asks.
fn mmio_r32(register: usize) -> u32 {
    let c = hw(|h| {
        h.progress();
        h.clocks.count();
        h.clocks
    });
    assert!(register >= 0x24000 || c.fed == [1; 2], "a read of {register:#x} with the core's clock closed");
    match register {
        0x24429 => c.fed[0],
        0x24415 => c.fed[1],
        #[cfg(any(fogona_gpu_rate_diag, fogona_gpu_governor))]
        gpu_rate::LOW => (c.cycles / 1000) as u32,
        #[cfg(any(fogona_gpu_rate_diag, fogona_gpu_governor))]
        gpu_rate::HIGH => (c.cycles / 1000 >> 32) as u32,
        #[cfg(any(fogona_gpu_rate_diag, fogona_gpu_governor))]
        gpu_rate::CONTROL => 1,
        0x24000 => 1 << 31,
        0x24001 => c.l,
        0x24002 => c.alpha,
        0x24003 => 0x0100_0101,
        0x24408 => c.cfg,
        0x24449 => 0x505,
        0x883 => hw(|h| h.reset.scratch),
        A6XX_CP_SQE_CNTL => hw(|h| h.reset.sqe),
        A6XX_RBBM_GBIF_HALT => hw(|h| h.reset.units),
        A6XX_GBIF_HALT => hw(|h| h.reset.bus),
        A6XX_RBBM_GBIF_HALT_ACK => hw(|h| if h.trouble.halt_stuck { 0 } else { h.reset.units }),
        A6XX_GBIF_HALT_ACK => hw(|h| {
            if h.trouble.halt_stuck || h.trouble.arbiter_stuck && h.reset.bus == 2 || h.reset.units == 0 {
                return 0;
            }
            h.reset.clients |= h.reset.bus == 1;
            if h.reset.bus == 2 && h.reset.clients && h.reset.sqe == 3 {
                // Whatever ran runs no more, and no byte of it follows.
                h.reset.halted = true;
                h.pending = None;
            }
            h.reset.bus
        }),
        A6XX_RBBM_STATUS => hw(|h| if h.pending.is_some() || h.trouble.hang || h.trouble.never_idle { 0xff0 } else { 0 }),
        _ => 0,
    }
}
fn mmio_w32(register: usize, v: u32) {
    hw(|h| {
        h.clocks.count();
        match register {
            0x24429 | 0x24415 => {
                assert!(v & 1 != 0 || h.pending.is_none(), "the clock closes under a running job");
                h.clocks.fed[usize::from(register == 0x24415)] = v;
                return;
            }
            _ => assert!(register >= 0x24000 || h.clocks.fed == [1; 2], "a write of {register:#x} with the core's clock closed"),
        }
        match register {
            0x24001 | 0x24002 | 0x24408 | 0x24407 => {
                // Down under one that will never end is all right (gpu_clock.rs `go`).
                assert!(h.pending.is_none() || h.trouble.hang, "the clock moves under a running job");
            }
            _ => {}
        }
        match register {
            0x24001 | 0x24002 => {
                assert_eq!(h.clocks.cfg, 0x501, "the PLL is retuned under the GPU");
                if register == 0x24001 { h.clocks.l = v } else { h.clocks.alpha = v }
            }
            0x24408 => h.clocks.cfg = v,
            0x24407 => assert_eq!(v, 1),
            A6XX_CP_SQE_CNTL => {
                // As a phone does it: an instruction read at 0, and no start later.
                h.reset.astray |= h.reset.sqe & 1 == 0 && v & 1 != 0;
                h.trouble.fault |= h.reset.astray;
                h.reset.sqe = v;
            }
            A6XX_RBBM_GBIF_HALT => {
                assert!(v != 0 || h.root == EMPTY, "the halt is lifted onto mapped memory");
                h.reset.units = v;
            }
            A6XX_GBIF_HALT => {
                assert!(v != 0 || h.root == EMPTY, "the halt is lifted onto mapped memory");
                h.reset.bus = v;
                if v == 0 && h.trouble.restless { h.trouble.fault = true }
            }
            A6XX_RBBM_SW_RESET_CMD => {
                assert!(h.reset.halted && h.root == EMPTY && (h.reset.sqe == 3 || v == 0), "a reset before the GPU stopped");
                #[cfg(fogona_gpu_governor)]
                assert!(h.clocks.khz() <= 320_000);
                h.reset.pulses += v;
                if v == 1 && !h.trouble.reset_deaf { (h.reset.scratch, h.reset.sqe) = (0, 0) }
                if v == 1 && !h.trouble.reset_dead { (h.trouble.hang, h.trouble.never_idle) = (false, false) }
            }
            0x883 => h.reset.scratch = v,
            A6XX_RBBM_INT_0_MASK | A6XX_RBBM_INT_CLEAR_CMD => {}
            _ => panic!("write of {register:#x}"),
        }
    })
}
#[cfg(fogona_gpu_governor)]
fn relax() {
    clock::advance_ns(1000);
}
fn counter() -> u64 {
    clock::now_ns() * 192 / 10_000
}
#[cfg(fogona_gpu_governor)]
fn ceiling_page() -> [u32; 16] {
    hw(|h| h.ceiling)
}
#[cfg(fogona_gpu_rate_diag)]
const GPU_IRQ_BADGE: u32 = 1 << 24;
#[cfg(fogona_gpu_rate_diag)]
fn worker_wait_badge(_: u32) -> u32 {
    panic!("the stand-in's waits are not metered")
}
/// Translation on (offset 0); the fault; TLB sync (0x7f4) done.
fn mmio_byte_r32(off: usize) -> u32 {
    match off {
        0 if hw(|h| h.trouble.stalls) => return 0x81,
        0x58 => return hw(|h| if h.trouble.fault { 0x402 } else { 0x400 }),
        _ => {}
    }
    let syncing = |h: &mut Hardware| clock::now_ns() < h.tlb_until || h.trouble.stuck_restore && h.root == NORMAL;
    (off == 0 || off == 0x7f4 && hw(syncing)) as u32
}
fn mmio_byte_w32(off: usize, v: u32) {
    hw(|h| h.invalidated.push((off, v)));
    if off == 0x58 && v != 0 {
        hw(|h| h.trouble.fault &= h.trouble.fault_stays);
    }
    if off == 0x7f0 {
        hw(|h| {
            h.tlb_until = clock::now_ns() + h.tlb_ns;
            if h.tlb_ns == 0 {
                h.tlb.clear();
            }
        });
    }
}
fn loader_root_verified() -> bool {
    hw(|h| h.root == NORMAL)
}
fn pm4_pkt7(op: u32, count: u32) -> u32 {
    0x7000_0000 | (op << 16) | count
}
fn copy_to_device(va: usize, src: &[u8]) {
    unsafe { core::ptr::copy_nonoverlapping(src.as_ptr(), va as *mut u8, src.len()) }
}
fn zero_device_words(va: usize, bytes: u32) {
    unsafe { core::ptr::write_bytes(va as *mut u8, 0, bytes as usize) }
}

#[derive(Clone, Copy)]
struct ResSlot {
    owner: u32,
    pa: u32,
    size: u32,
    last_fence: u32,
    w_or_usage: u16,
    h: u16,
    pitch_u64: u16,
    kind: u8,
    has_depth: u8,
}
impl ResSlot {
    const EMPTY: Self =
        Self { owner: 0, pa: 0, size: 0, last_fence: 0, w_or_usage: 0, h: 0, pitch_u64: 0, kind: RES_EMPTY, has_depth: 0 };
    fn in_use(&self) -> bool {
        self.owner != 0 && self.kind != RES_EMPTY
    }
    fn pitch(&self) -> u32 {
        u32::from(self.pitch_u64) << 6
    }
}
fn kind_is_target(slot: &ResSlot) -> bool {
    slot.kind == RES_TARGET
}
pub struct Gpu {
    ready: bool,
    next_seqno: u32,
    comp_3d_static_ready: bool,
    pool_used: u32,
    legacy_map: u32,
    clients: [u32; 8],
    play_tags: [u32; 8],
    play_programs: [u32; 8],
    res: [ResSlot; 8],
    mesh: gpu_mesh::Context,
    generation: u32,
    flight: Option<gpu_flight::Flight>,
    last: Option<gpu_flight::Done>,
    /// The service's one timer, when `flight_timer` armed it: its expiry.
    timer: Option<u64>,
    signals: u32,
    refused_blits: u32,
    err_masked: u32,
    recovery: gpu_recover::Recovery,
    #[cfg(fogona_gpu_governor)]
    err_irq_count: u64,
    resets: u32,
    #[cfg(fogona_gpu_governor)]
    governor: gpu_governor::Board,
    #[cfg(gpu_fault_test)]
    injected: gpu_fault::Injected,
}
#[derive(Clone, Copy)]
enum WaitCondition {
    Idle,
    Fence(u32, bool),
    Register(usize),
    Answer(usize, u32),
    Rest,
    Delay(u64),
}
struct WaitHardware {
    condition: WaitCondition,
    armed: u32,
}
impl gpu_wait::Edge for WaitHardware {
    fn now(&mut self) -> u32 {
        ticks()
    }
    fn poll(&mut self) -> gpu_wait::State {
        let ready = match self.condition {
            WaitCondition::Idle => hw(|h| {
                h.progress();
                h.pending.is_none()
            }),
            WaitCondition::Fence(seq, true) => dram_r32(FENCE_TS_PA) == seq,
            WaitCondition::Fence(seq, false) => dram_r32(FENCE_TS_PA) >= seq,
            WaitCondition::Register(reg) => mmio_byte_r32(reg) & 1 == 0,
            WaitCondition::Answer(reg, bit) => mmio_r32(reg) & bit != 0,
            WaitCondition::Rest => mmio_r32(A6XX_RBBM_STATUS) & !1 == 0,
            WaitCondition::Delay(until) => clock::now_ns() >= until,
        };
        if ready { gpu_wait::State::Ready } else { gpu_wait::State::Pending }
    }
    fn arm(&mut self, ticks: u32) -> bool {
        self.armed = ticks;
        !hw(|h| h.trouble.no_timer)
    }
    fn cancel(&mut self) {
        self.armed = 0;
    }
    /// The service sleeps on its notification: until the fence interrupt or
    /// the armed timer, whichever is first. Time passes nowhere else.
    fn wait(&mut self) -> u32 {
        let now = clock::now_ns();
        let timer = now + u64::from(self.armed) * 1000;
        let irq = hw(|h| h.irq_at()).filter(|&at| at <= timer);
        clock::set_ns(irq.unwrap_or(timer).max(now));
        if irq.is_some() { 1 << 24 } else { 1 << 25 }
    }
    fn woke(&mut self, _: u32) {}
}
impl Gpu {
    fn new() -> Self {
        hw(|h| *h = Hardware::new());
        Self { ready: true, generation: 1, ..Self::uninit_const() }
    }
    const fn uninit_const() -> Self {
        Self {
            ready: false,
            next_seqno: 0,
            comp_3d_static_ready: true,
            pool_used: 0,
            legacy_map: 0,
            clients: [0; 8],
            play_tags: [0; 8],
            play_programs: [0; 8],
            res: [ResSlot::EMPTY; 8],
            mesh: gpu_mesh::Context::EMPTY,
            generation: 0,
            flight: None,
            last: None,
            timer: None,
            signals: 0,
            refused_blits: 0,
            err_masked: 0,
            recovery: gpu_recover::Recovery::NEW,
            #[cfg(fogona_gpu_governor)]
            err_irq_count: 0,
            resets: 0,
            #[cfg(fogona_gpu_governor)]
            governor: gpu_governor::Board::new(),
            #[cfg(gpu_fault_test)]
            injected: gpu_fault::Injected::NEW,
        }
    }
    fn invalidate_lifetime(&mut self) {
        self.ready = false;
        self.generation += 1;
    }
    fn lifetime_generation(&self) -> u32 {
        self.generation
    }
    // gpu.rs: read once, not waited for.
    #[cfg(fogona_gpu_governor)]
    fn at_rest(&self) -> bool {
        mmio_r32(A6XX_RBBM_STATUS) & !1 == 0
    }
    // gpu.rs, "What the draw in flight asks of the hardware".
    fn flight_seen(&mut self, seq: u32) -> gpu_flight::Seen {
        let fence = dram_r32(FENCE_TS_PA) == seq;
        let (idle, fault) = hw(|h| (h.pending.is_none() && !h.trouble.never_idle, h.trouble.fault));
        gpu_flight::Seen { generation: self.generation, fault: fault || !self.ready, fence, idle }
    }
    fn flight_timer_live(&self) -> bool {
        !hw(|h| h.trouble.no_timer)
    }
    fn flight_timer(&mut self, ticks: u32) -> bool {
        self.timer = (ticks != 0).then(|| clock::now_ns() + u64::from(ticks) * 1000);
        self.flight_timer_live()
    }
    fn flight_wait(&mut self) -> u32 {
        let timer = self.timer.expect("no sleep without a timer");
        let irq = hw(|h| h.irq_at()).filter(|&at| at <= timer);
        clock::set_ns(irq.unwrap_or(timer).max(clock::now_ns()));
        if irq.is_some() { 1 << 24 } else { 1 << 25 }
    }
    fn flight_signal(&mut self) {
        self.signals += 1;
    }
    fn is_wedged(&mut self) -> bool {
        self.err_masked != 0
    }
    fn smmu_fsr(&mut self) -> u32 {
        mmio_byte_r32(SMMU_CB0_FSR_OFF) & 0x1fe
    }
    // What gpu_recover.rs calls in gpu.rs.
    fn recovery_delay_us(&mut self, us: u32) -> bool {
        self.wait_condition(WaitCondition::Delay(clock::now_ns() + u64::from(us) * 1000), 5)
    }
    fn restart(&mut self) -> bool {
        hw(|h| {
            assert!(h.root == NORMAL && h.reset.units | h.reset.bus == 0 && h.pending.is_none() && !h.trouble.hang);
            h.packets.clear();
            h.reset.sqe = 1;
            !h.trouble.no_start && !h.reset.astray
        })
    }
    fn serve_again(&mut self) -> bool {
        self.err_masked = 0;
        self.comp_3d_static_ready = false;
        self.resets += 1;
        hw(|h| h.reset = Reset { sqe: 1, pulses: h.reset.pulses, ..Reset::default() });
        true
    }
    fn rb_emit_a2d_solid_fill(&mut self, pa: u32, w: u32, h: u32, pitch: u32, color: u32) {
        assert_eq!((self.ready, pitch), (false, w * 4));
        hw(|hw| hw.reset.fill = Some((pa, w * h, color)));
    }
    fn get_res(&self, client: u32, handle: u32) -> Result<ResSlot, u32> {
        let r = *self.res.get(handle.wrapping_sub(1) as usize).ok_or(INVALID)?;
        if client == 0 || !r.in_use() {
            Err(INVALID)
        } else if r.owner != client {
            Err(DENIED)
        } else {
            Ok(r)
        }
    }
    fn alloc_res(&mut self, _: u32, _: u32, _: ResSlot) -> Result<(u32, u32), u32> {
        panic!("this mesh fits the scratch slots")
    }
    /// gpu.rs `create_target`, in a pool of 64 KiB places.
    fn create_target(&mut self, client: u32, w: u32, h: u32, flags: u32) -> Result<u32, u32> {
        let align = if flags & 2 != 0 { 256 } else { 64 }; // TARGET_FLAG_LINEAR
        let pitch = (w * 4).next_multiple_of(align);
        let slot = ResSlot { w_or_usage: w as u16, h: h as u16, pitch_u64: (pitch / 64) as u16, kind: RES_TARGET, ..ResSlot::EMPTY };
        self.place(client, (pitch * h + 4095) & !4095, slot)
    }
    fn place(&mut self, client: u32, size: u32, slot: ResSlot) -> Result<u32, u32> {
        // One target of the size of the screen lies behind the small places.
        let screen = size > 0x1_0000;
        assert!(!screen || kind_is_target(&slot) && self.res.iter().all(|r| r.size <= 0x1_0000));
        if !self.clients.contains(&client) {
            *self.clients.iter_mut().find(|c| **c == 0).ok_or(BUSY)? = client;
        }
        let n = self.res.iter().position(|r| !r.in_use()).ok_or(BUSY)?;
        self.res[n] = ResSlot { owner: client, pa: GEM_POOL_PA + if screen { 0x10_0000 } else { n as u32 * 0x1_0000 }, size, ..slot };
        Ok(n as u32 + 1)
    }
    /// gpu.rs `wait_condition`, with its quanta.
    fn wait_condition(&mut self, condition: WaitCondition, timeout_ms: u32) -> bool {
        assert!(self.flight.is_none(), "a wait would use up the flight's timer and interrupt");
        if !self.ready && !self.recovery.active {
            return false; // (gpu.rs `WaitHardware::poll`)
        }
        let quantum = match condition {
            WaitCondition::Fence(..) => TICKS_PER_MS * 16,
            WaitCondition::Register(_) => TICKS_PER_MS / 10,
            _ => TICKS_PER_MS,
        };
        gpu_wait::until(&mut WaitHardware { condition, armed: 0 }, timeout_ms * TICKS_PER_MS, quantum)
    }
    fn poll_rb_idle_ms(&mut self, timeout_ms: u32) -> bool {
        self.wait_condition(WaitCondition::Idle, timeout_ms)
    }
    fn wait_fence_blocking(&mut self, seq: u32, timeout_ms: u32, exact: bool) -> bool {
        #[cfg(fogona_gpu_governor)]
        let start = { self.governor.guessed = false; ticks() };
        let done = self.wait_condition(WaitCondition::Fence(seq, exact), timeout_ms);
        #[cfg(fogona_gpu_governor)]
        self.governor_waited(ticks().wrapping_sub(start), TICKS_PER_MS);
        done
    }
    fn wait_tlb_idle(&mut self, register: usize) -> bool {
        self.wait_condition(WaitCondition::Register(register), 10)
    }
    fn rb_emit(&mut self, v: u32) {
        hw(|h| {
            assert!(h.guard.is_none(), "a packet is emitted while a draw has the ring");
            h.packets.push(v)
        })
    }
    /// The GPU has the work and runs by itself from here.
    fn emit_fence_and_kick(&mut self, seq: u32) {
        let now = clock::now_ns();
        if hw(|h| h.reset.fill.is_some()) {
            return hw(|h| {
                h.packets.clear();
                h.pending = (!h.trouble.proof_lost).then_some((seq, now + 50_000));
            });
        }
        hw(|h| {
            assert!(h.packets.contains(&pm4_pkt7(CP_INDIRECT_BUFFER, 3)), "the mesh's command buffer is submitted");
            assert!(h.pending.is_none(), "one draw at a time");
            let packets = std::mem::take(&mut h.packets);
            h.kicked.push(packets);
            h.kicks.push(now);
            if h.root != NORMAL {
                h.guard();
            }
            let khz = h.clocks.khz();
            let work = h.work.map_or(h.draw_ns, |(a, b)| (a + b * 320_000 / khz) * 1000);
            h.pending = Some((seq, now + work));
            h.trouble.fault |= std::mem::take(&mut h.trouble.fault_at_kick);
        });
    }
}

// ---- a signed mesh: synthetic, never submitted to hardware, its key discarded ----

pub(super) const TEST_PUBLIC: [u8; 65] = [
    0x04, 0x60, 0xc5, 0x01, 0xb8, 0x30, 0x44, 0xab, 0x9e, 0xca, 0x0e, 0xef, 0xce, 0x63, 0x8e, 0x74, 0x3a, 0x45, 0x72, 0x27,
    0xe5, 0xcb, 0x21, 0x7b, 0x37, 0x2c, 0x19, 0x6c, 0x18, 0xdf, 0x20, 0xca, 0x3b, 0x21, 0x1b, 0xc9, 0xfa, 0x92, 0x77, 0xfd,
    0x6b, 0xa4, 0x59, 0xf7, 0x15, 0xa8, 0x0f, 0x03, 0x62, 0x6a, 0xa1, 0x6f, 0x81, 0x17, 0xff, 0xa4, 0xec, 0x0a, 0xc0, 0x8d,
    0x19, 0xde, 0x8d, 0x9f, 0x29,
];
const SIGNATURE: [u32; 16] = [
    0x71AD5A6E, 0xC57DB10F, 0xDB1EF800, 0x6A403B92, 0x29A09693, 0x4064F967, 0x28F5A692, 0x320E0352,
    0x3DFB942C, 0xE5EF3753, 0xFD1A1482, 0xDC7D047E, 0x2FF288BC, 0x613BC10D, 0x538FC770, 0x0C9C6248,
];
#[cfg(fogona_vulkan)]
const WORLD_SIGNATURE: [u32; 16] = [
    0x370537DF, 0x8C83AEBB, 0xFE794994, 0x2C7F077A, 0x7EDA81E3, 0x3229EC70, 0x4AC2F8E2, 0xB042AD77,
    0xF94D239C, 0x3A89B65C, 0xB46F0B84, 0xA6A185F4, 0xB7267976, 0xBF680CFE, 0x173DA15A, 0x1EE1CEBD,
];
const SIDE: u32 = 16;

/// A VKM2 mesh of 16 x 16: one command buffer, one upload span, two words.
fn signed_mesh() -> Vec<u8> {
    let mut b = b"VKM2A610".to_vec();
    let put = |b: &mut Vec<u8>, words: &[u32]| words.iter().for_each(|w| b.extend_from_slice(&w.to_le_bytes()));
    put(&mut b, &[SIDE, SIDE, 0x4000, DATA_PA + 0x3000, 1, 1]);
    b.extend_from_slice(&0x5734_4153u32.to_be_bytes());
    b.extend_from_slice(&[0; 28]);
    put(&mut b, &[DATA_PA + 0x1000, 0x80, DATA_PA + 0x2000, 0x80, 0xf110_0000, 1, DATA_PA + 0x1000, 1]);
    SIGNATURE.iter().for_each(|w| b.extend_from_slice(&w.to_be_bytes()));
    b
}
/// A VKM6 world, the profile of the W4 image: its own arena, two command
/// buffers (upload the atlas and draw; draw), six upload spans.
#[cfg(fogona_vulkan)]
fn signed_world() -> Vec<u8> {
    let mut b = b"VKM6A610".to_vec();
    let put = |b: &mut Vec<u8>, words: &[u32]| words.iter().for_each(|w| b.extend_from_slice(&w.to_le_bytes()));
    put(&mut b, &[SIDE, SIDE, 0x17e000, DATA_PA + 0x3000, 2, 6]);
    b.extend_from_slice(&0x5734_4136u32.to_be_bytes());
    b.extend_from_slice(&[0; 28]);
    put(&mut b, &[DATA_PA + 0x1000, 0x80, DATA_PA + 0x2000, 0x80]);
    put(&mut b, &[DATA_PA + 0x4000, 1 << 20, DATA_PA + 0x10_4000, 0x3_0000, DATA_PA + 0x13_4000, 0x8000]);
    put(&mut b, &[DATA_PA + 0x13_c000, 928, ATLAS, ATLAS_BYTES, DATA_PA + 0x17_d000, 960]);
    put(&mut b, &[0xf110_0000, 1, DATA_PA + 0x1000, 1, DATA_PA + 0x2000, 1]);
    WORLD_SIGNATURE.iter().for_each(|w| b.extend_from_slice(&w.to_be_bytes()));
    b
}
#[cfg(fogona_vulkan)]
const ATLAS: u32 = DATA_PA + 0x13_d000;
#[cfg(fogona_vulkan)]
const ATLAS_BYTES: u32 = 256 * 256 * 4;
/// gpu_mesh.rs keeps an upload's progress in a static of the service process.
static ONE_SERVICE: std::sync::Mutex<()> = std::sync::Mutex::new(());

// ---- the GPU service behind the link ----

#[derive(Clone, Copy, PartialEq)]
enum Answer {
    /// The synchronous request: `mesh_draw_sync`'s own return is the reply.
    MeshDraw,
    /// NOT shipped: replies at the kick. Shows the harness has no delay of its own.
    AtKick,
}
struct Service {
    gpu: Gpu,
    answer: Answer,
    /// (request received, reply sent, fence) of each draw.
    draws: Vec<(u64, u64, u32)>,
}
struct GpuLink {
    service: Rc<RefCell<Service>>,
    window: Vec<u8>,
}
impl gpu::Link for GpuLink {
    fn probe(&mut self) -> bool {
        true
    }
    fn window(&mut self) -> &mut [u8] {
        &mut self.window
    }
    fn target_gpu(&mut self, _: u32, _: u32) -> Option<usize> {
        None
    }
    fn wrote(&mut self, _: u32, _: u32, _: u32, _: u32) {}
    fn show_gpu(&mut self) -> Option<u32> {
        None
    }
    /// services/gpu/process.rs `run`: receive, dispatch, reply.
    fn raw(&mut self, m: Message) -> Message {
        let s = &mut *self.service.borrow_mut();
        match m.op {
            proto::OP_GET_PARAM => Message::new(OK, 0, 0x0601_0001),
            proto::OP_3D_CREATE_TARGET => Message::new(OK, s.gpu.create_target(m.key, m.value >> 16, m.value & 0xffff, 0).unwrap(), 0),
            DRAW_OP => {
                let received = clock::now_ns();
                let result = match s.answer {
                    Answer::MeshDraw => s.gpu.mesh_draw_sync(m.key, m.value),
                    Answer::AtKick => {
                        s.gpu.next_seqno += 1;
                        let seq = s.gpu.next_seqno;
                        s.gpu.rb_emit(pm4_pkt7(CP_INDIRECT_BUFFER, 3));
                        s.gpu.emit_fence_and_kick(seq);
                        Ok((seq, 0))
                    }
                };
                match result {
                    Ok((seq, sample)) => {
                        s.draws.push((received, clock::now_ns(), seq));
                        Message::new(OK, seq, sample)
                    }
                    Err(code) => Message::error(code),
                }
            }
            proto::OP_3D_DESTROY_CLIENT => Message::new(OK, 0, 0),
            _ => Message::error(INVALID),
        }
    }
}

// ---- the Open Runtime's loop ----

#[derive(Clone, Copy)]
enum Fault {
    Syscall(u32, [u32; 6]),
    Page(u32),
}
/// A thread stopped in a fault since `at`, on the runtime's endpoint.
struct Arrival {
    who: &'static str,
    at: u64,
    badge: u32,
    fault: Fault,
}
#[derive(Debug)]
struct Served {
    who: &'static str,
    arrived: u64,
    began: u64,
    answered: u64,
    result: i32,
}
impl Served {
    fn waited(&self) -> u64 {
        self.began - self.arrived
    }
    fn latency(&self) -> u64 {
        self.answered - self.arrived
    }
}
struct Loop {
    w: World,
    service: Rc<RefCell<Service>>,
    game: usize,
    other: usize,
    draw: Fault,
    /// Pages mapped in the other app, the first of them not yet touched.
    fresh: std::cell::Cell<u32>,
    _one: std::sync::MutexGuard<'static, ()>,
}
/// A page of either build of these tests (4 KiB, and 64 KiB with `--cfg page64`).
const PAGE: u32 = 65536;
const GETPID: Fault = Fault::Syscall(20, [0; 6]);

impl Loop {
    fn new(answer: Answer) -> Loop {
        let one = ONE_SERVICE.lock().unwrap_or_else(|e| e.into_inner());
        let mut w = World::boot(Image::new());
        w.install("game", "");
        w.install("other", "");
        let service = Rc::new(RefCell::new(Service { gpu: Gpu::new(), answer, draws: vec![] }));
        assert!(gpu::host::set(Box::new(GpuLink { service: service.clone(), window: vec![0; proto::WINDOW_BYTES] })));
        let other = w.open_app("other");
        let fresh = std::cell::Cell::new(w.app(other).mmap(0, 4 * PAGE, 3, 0x22, -1).unwrap());
        let game = w.open_app("game");
        let fd = w.app(game).open("/dev/violet/gpu", 2).unwrap();
        let at = w.app(game).mmap(0, 4096, 3, 0x22, -1).unwrap();
        let words = |v: &[u32]| v.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<u8>>();

        w.app(game).write_mem(at, &words(&[SIDE, SIDE, 0, 0]));
        w.app(game).ioctl(fd, ioc(3, proto::VIOLET_GPU_IOC_NR_CREATE_TARGET, 16), at).unwrap();
        let target = u32::from_le_bytes(w.app(game).read_mem(at + 12, 4).try_into().unwrap());
        {
            // The driver's upload and open, straight to the shipped service code.
            let g = &mut service.borrow_mut().gpu;
            let (mesh, client) = (signed_mesh(), g.clients[0]);
            g.mesh_chunk(client, target, 0, &mesh).unwrap();
            let mut open = b"VKM2A610".to_vec();
            open.extend_from_slice(&(mesh.len() as u64).to_le_bytes());
            g.mesh_open(client, target, &open, None).unwrap();
        }
        let cmd = if cfg!(fogona_vulkan) {
            let mut play = vec![target, 6];
            play.resize(20, 0);
            w.app(game).write_mem(at, &words(&play));
            ioc(3, 0x8a, 80)
        } else {
            w.app(game).write_mem(at, &words(&[target, 32, 0, 0, 0, 0, at + 64, 0]));
            w.app(game).write_mem(at + 64, &words(&[proto::PASS_MAGIC, 0, 0, 0, 0, 0, 0, 0]));
            ioc(3, proto::VIOLET_GPU_IOC_NR_SUBMIT_PASS, 32)
        };
        clock::advance_ns(MS - clock::now_ns() % MS);
        Loop { w, service, game, other, draw: Fault::Syscall(54, [fd as u32, cmd, at, 0, 0, 0]), fresh, _one: one }
    }
    /// runtime/open/mod.rs `run`, its receive loop: take the next message,
    /// handle it to the end, take the next. With none waiting, sleep until
    /// one comes (`idle`).
    fn run(&mut self, mut arrivals: Vec<Arrival>) -> Vec<Served> {
        arrivals.sort_by_key(|a| a.at); // stable: the endpoint's queue
        let mut served = vec![];
        for a in arrivals {
            if a.at > clock::now_ns() {
                clock::set_ns(a.at);
            }
            let began = clock::now_ns();
            let result = self.handle_fault(&a);
            served.push(Served { who: a.who, arrived: a.at, began, answered: clock::now_ns(), result });
        }
        served
    }
    fn handle_fault(&mut self, a: &Arrival) -> i32 {
        let (index, _slot) = fault_sender(a.badge).expect("an app thread's badge");
        match a.fault {
            Fault::Syscall(n, args) => self.w.rt.syscall(index, n, args),
            Fault::Page(va) => {
                let pd = self.w.rt.apps[index].as_ref().unwrap().space.pd;
                assert!(crate::kernel::sys::mmu(pd, va.into(), true, false).is_err(), "the page is not there yet");
                assert!(matches!(self.w.rt.touch(index, va, Access::Write), crate::open::front::Touched::Ok));
                0
            }
        }
    }
    /// The three bystanders: a sibling thread, another app, another app's page fault.
    fn bystanders(&self, at: u64) -> Vec<Arrival> {
        let page = self.fresh.replace(self.fresh.get() + PAGE);
        vec![
            Arrival { who: "sibling", at, badge: fault_badge(self.game, 1), fault: GETPID },
            Arrival { who: "other app", at, badge: fault_badge(self.other, 0), fault: GETPID },
            Arrival { who: "page fault", at, badge: fault_badge(self.other, 1), fault: Fault::Page(page) },
        ]
    }
    fn draw_at(&self, at: u64) -> Arrival {
        Arrival { who: "draw", at, badge: fault_badge(self.game, 0), fault: self.draw }
    }
    fn check_answers(&mut self, served: &[Served]) {
        let (game, other) = (self.w.app(self.game).pid() as i32, self.w.app(self.other).pid() as i32);
        assert_ne!(game, other);
        for s in served {
            println!("{:<10} arrived {:>6} us, began {:>6} us, answered {:>6} us, waited {:>6} us -> {}",
                s.who, s.arrived / 1000, s.began / 1000, s.answered / 1000, s.waited() / 1000, s.result);
            let want = match s.who { "sibling" => game, "other app" => other, _ => 0 };
            assert_eq!(s.result, want, "{}", s.who);
        }
    }
}
const fn ioc(dir: u32, nr: u32, size: u32) -> u32 {
    (dir << 30) | (size << 16) | (proto::VIOLET_GPU_IOC_MAGIC << 8) | nr
}

/// The draw is on the GPU, the CPU has nothing to do, and still a getpid of
/// the same app, a getpid of another app and another app's page fault wait
/// for the fence.
#[test]
fn baseline_a_call_made_during_a_draw_waits_until_the_draw_ends() {
    let mut l = Loop::new(Answer::MeshDraw);
    let start = clock::now_ns();
    let mut arrivals = vec![l.draw_at(start)];
    arrivals.extend(l.bystanders(start + MS));
    let served = l.run(arrivals);
    l.check_answers(&served);

    // The bystanders did arrive after the kick and before the fence.
    let (received, replied, seq) = l.service.borrow().draws[0];
    assert_eq!((received, seq), (start, 1));
    assert_eq!(hw(|h| h.kicks.clone()), [start], "the GPU had the work at once");
    assert_eq!(replied, start + DRAW_NS, "the service replies at the fence, not at the kick");
    assert_eq!(served[0].latency(), DRAW_NS, "the drawing thread waits for its draw");
    for s in &served[1..] {
        assert!(received < s.arrived && s.arrived < replied);
        // FLIP: once draws are asynchronous, `s.waited() == 0`.
        assert_eq!(s.waited(), DRAW_NS - MS, "{}: the rest of somebody else's draw", s.who);
        assert_eq!(s.answered, s.began, "{}: its own service took no time", s.who);
    }
}

/// The same three calls with no draw active, before one and after one, are
/// served as they arrive. This stays as it is once draws are asynchronous.
#[test]
fn a_call_made_while_no_draw_is_active_is_served_at_once() {
    let mut l = Loop::new(Answer::MeshDraw);
    let start = clock::now_ns();
    let mut arrivals = l.bystanders(start + MS);
    arrivals.push(l.draw_at(start + 2 * MS));
    arrivals.extend(l.bystanders(start + 2 * MS + DRAW_NS + MS));
    let served = l.run(arrivals);
    l.check_answers(&served);
    assert_eq!(l.service.borrow().draws.len(), 1);
    for s in served.iter().filter(|s| s.who != "draw") {
        assert_eq!(s.latency(), 0, "{}", s.who);
    }
}

/// Not the shipped service: with a reply at the kick, the same loop, runtime
/// code and arrivals show no wait. So the wait above comes from when the
/// service replies, and the baseline assertion can flip. (This alone is no
/// fix: the thread here is told its draw is done while it still runs.)
#[test]
fn control_with_a_reply_at_the_kick_the_same_calls_do_not_wait() {
    let mut l = Loop::new(Answer::AtKick);
    let start = clock::now_ns();
    let mut arrivals = vec![l.draw_at(start)];
    arrivals.extend(l.bystanders(start + MS));
    let served = l.run(arrivals);
    l.check_answers(&served);
    assert!(served.iter().all(|s| s.latency() == 0));
    assert!(hw(|h| h.pending.is_some()), "the draw still runs");
}

/// The glue this file copies, as the phone's sources have it. If this fails
/// the loop or the call to the service changed: change `Loop` with it, then
/// see whether the baseline above still holds.
#[test]
fn the_stand_ins_match_the_shipped_glue() {
    let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let between = |s: &str, from: &str, to: &str| {
        let s = &s[s.find(from).unwrap_or_else(|| panic!("{from}"))..];
        s[..s.find(to).unwrap_or_else(|| panic!("{to}"))].to_string()
    };
    // One receive, handled on this thread before the next one.
    let run = flat(&between(include_str!("../../../runtime/open/mod.rs"), "fn run(&mut self) -> !", "fn on_wake_badge"));
    assert_eq!(run.matches("sys::receive(").count(), 1);
    assert_eq!(run.matches("self.handle_fault(r);").count(), 1);
    assert!(run.find("let r = sys::receive(false);") < run.find("self.handle_fault(r);"));
    // The GPU ioctl, its client's borrow over before the thread may wait.
    let ioctl = flat(include_str!("../../../runtime/open/syscall.rs"));
    assert!(ioctl.contains("let answer = client.borrow_mut().ioctl(self, i, cmd, ptr); return match answer {"));
    // The link is the synchronous IPC.
    assert!(include_str!("../../../runtime/open/gpu.rs").contains("fn call(&mut self, m: super::Call) -> crate::protocol::Message {\n            services::call(m)"));
    assert!(include_str!("../../../runtime/open/services.rs").contains("pub fn call(c: Call) -> Message {\n    c.m().call(c.req.op.service.slot())"));
    assert!(include_str!("../../../runtime/transport.c").contains("seL4_Call(ep, send_words(words))"));
    // The service replies only after the dispatch returned.
    let service = flat(&between(include_str!("../../../services/gpu/process.rs"), "pub fn run() -> !", "fn dispatch_display"));
    assert!(service.find("let (badge, req) = Message::receive(SLOT_SERVER);") < service.find("turns.turn(gpu, badge, &req)"));
    assert!(service.find("turns.turn(gpu, badge, &req)") < service.find("reply.reply();"));
    assert_eq!(service.matches("self.lifetime.dispatch(gpu, req, |gpu, req|").count(), 1);
    assert_eq!(service.matches("dispatch_open(gpu, req, developer)").count(), 1);
    // The gate the backend answers for (`Gpu::refuses` in gpu_joined.rs).
    let gate = "fn refuses(&self, op: u32) -> bool { self.flight.is_some() && !gpu_flight::allowed(op) }";
    assert!(flat(include_str!("../../../targets/moto-g-play-2024/gpu.rs")).contains(gate));
    assert!(flat(include_str!("gpu_joined.rs")).contains(gate));
    // The fence's wait quantum.
    assert!(include_str!("../../../targets/moto-g-play-2024/gpu.rs").contains("WaitCondition::Fence(..) => tpm.saturating_mul(16)"));
}
