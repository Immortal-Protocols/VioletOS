//! After a job on the GPU failed: stop the GPU, prove that it stopped, reset
//! it and prove that it works, so that the next app can draw without a restart
//! of the phone. The failed job stays failed: its caller is told OFFLINE, the
//! service's generation has moved on, and every client from before may only be
//! destroyed (services/gpu/lifetime.rs, runtime/open/ownership.rs).
//!
//! No memory changes hands here. Each client's memory is still its own when
//! this ends, and is wiped when the runtime destroys it (gpu_mesh.rs
//! `mesh_close`), which needs the GPU back at work and at rest.
//!
//! The order is what makes it safe:
//!   1. Halt: the command processor, then the GPU's way to memory, and wait
//!      until both halves of that way say that nothing is under way.
//!   2. Behind the halt, give the GPU an address space without a single page.
//!      Whatever the reset does to the halt, a unit that still has work can no
//!      longer reach memory: it faults, and that is seen.
//!   3. Clock down to 320 MHz, reset, lift the halts. Nothing may fault and
//!      every unit must be at rest.
//!   4. Only then the ordinary address space, the ordinary start, and a small
//!      job of our own whose fence and pixels are checked.
//! Any step that does not end as it must leaves the GPU halted and offline
//! until the phone restarts, as every failure did before: `hold`.
use super::gpu_play::{map, root};
use super::*;

const CB: usize = SMMU_CB0_FSR_OFF - 0x58;
const SQE_HALT: u32 = 3;
const RBBM_STATUS3: usize = 0x213;
/// RBBM_STATUS3: the GPU stands still in an address fault.
const STALLED_ON_FAULT: u32 = 1 << 24;
/// FSR: a fault, more than one, or an access held back. The rest of it is not
/// about faults, and 0x400 of that always reads as set on a phone.
const FAULTS: u32 = 0xc000_01fe;
const CP_SCRATCH: usize = 0x883;
/// The address space without a page. Its table is the unused staging area of
/// gpu_address_space.rs: no root maps it, only this service writes it.
const EMPTY_PA: u32 = 0xf100_4000;
const EMPTY_ROOT: u64 = (0x203 << 48) | EMPTY_PA as u64;

/// How often in a row (`GPU_LIVES`). `EARNED` fences between two failures start
/// it again, and each `REGAIN` of time gives one back. An app has fewer of its
/// own, which come back later: no single one turns the GPU off for the others.
const EARNED: u32 = 600;
/// (The counter runs at 19.2 MHz.)
const REGAIN: u64 = proto::GPU_REGAIN_MS * 19_200;

/// What came of it, for the status text (fogona_supervisor.h `vk_recover`).
const WORDS: u32 = HANDOFF_PA + 0x600;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub enum Step {
    Begun = 1,
    Halted,
    Isolated,
    Slowed,
    Reset,
    Quiet,
    Mapped,
    Started,
    Proven,
}
#[derive(Clone, Copy)]
pub struct Recovery {
    /// Its waits work although the GPU is not `ready`.
    pub active: bool,
    /// When all that was spent will be regained, by the counter.
    spent: u64,
    /// The last fence when it last recovered.
    since: u32,
    tried: u32,
    done: u32,
    /// The client whose job is being served or looked at. 0: the system's.
    pub(super) serving: u32,
    /// Whose job ended a generation, until the runtime has been told.
    blamed: u32,
}
impl Recovery {
    pub const NEW: Self = Self { active: false, spent: 0, since: 0, tried: 0, done: 0, serving: 0, blamed: 0 };
    /// Whether one more is allowed `now`, after `fence` jobs since the boot.
    fn allowed(&mut self, fence: u32, now: u64) -> bool {
        if fence.wrapping_sub(self.since) >= EARNED {
            self.spent = 0;
        }
        self.since = fence;
        self.spent = self.spent.max(now).saturating_add(REGAIN);
        self.spent - now <= proto::GPU_LIVES * REGAIN
    }
}

fn faulted() -> bool {
    mmio_byte_r32(CB + 0x58) & FAULTS != 0
}

impl Gpu {
    /// Whose job the service works on from here. 0: the system's.
    pub fn serving(&mut self, client: u32) {
        self.recovery.serving = client;
    }
    /// A generation ends with a job of the client served, if any.
    pub(super) fn blame(&mut self) {
        if self.recovery.serving != 0 {
            self.recovery.blamed = self.recovery.serving;
        }
    }
    /// For the runtime, once (services/gpu/lifetime.rs).
    pub fn take_blamed(&mut self) -> u32 {
        core::mem::take(&mut self.recovery.blamed)
    }
    /// Before each call: a fault or an error that no job reported. Every call
    /// would be told BUSY from here on. The GPU gets a moment to come to rest,
    /// which clears an error whose work has ended (`is_wedged`).
    pub fn mend(&mut self) {
        if !self.ready || self.flight.is_some() {
            return;
        }
        let faulted = self.smmu_fsr() != 0;
        if faulted || self.is_wedged() && (!self.poll_rb_idle_ms(100) || self.is_wedged()) {
            let _ = self.stop_play();
        }
    }
    /// Hardware recovery when the service starts again after a fault
    /// (supervisor.c `gpu_warm_restart`, services/gpu/process.rs).
    /// Halts and isolates any work the lost predecessor left behind, resets
    /// and proves the GPU at 320 MHz, and wipes stale private tables only once
    /// quiescence and recovery are proven. If recovery cannot be proven, leaves
    /// the GPU halted/isolated and offline (`ready == false`).
    #[inline(never)]
    pub fn init_after_fault(&mut self) {
        self.invalidate_lifetime();
        #[cfg(gpu_fault_test)]
        self.injected.skip(fault_word());
        let magic = dram_r32(HANDOFF_PA);
        let sqe_ok = dram_r32(HANDOFF_PA + 12);
        if magic != HANDOFF_MAGIC || sqe_ok != 1 {
            self.clear_private_state(false);
            self.ready = false;
            self.flight_signal();
            return;
        }
        let recovered = self.recover();
        self.clear_private_state(recovered);
        #[cfg(fogona_gpu_governor)]
        self.governor_after_fault();
        self.flight_signal();
    }
    /// True: the GPU serves again, in a new generation. The caller has already
    /// ended the old one and taken the flight.
    #[inline(never)]
    pub(super) fn recover(&mut self) -> bool {
        self.ready = false;
        if self.flight.is_some() {
            return false;
        }
        let began = unsafe { ticks() };
        self.recovery.tried = self.recovery.tried.saturating_add(1);
        self.recovery.active = true;
        self.recovery_seen();
        let allowed = self.recovery.allowed(self.next_seqno, counter()) && self.lifetime_generation() != 0;
        let halted = self.halt();
        #[cfg(gpu_fault_test)]
        self.inject_exit_again();
        if !halted {
            // It may still be writing. Take the screen's surface from it; what
            // it writes from then on faults.
            self.mesh_cut();
        }
        let done = halted && self.isolate() && allowed && self.revive();
        if !done {
            self.hold();
        }
        self.recovery.active = false;
        #[cfg(gpu_fault_test)]
        self.injected.done();
        if done {
            self.recovery.done = self.recovery.done.saturating_add(1);
            self.ready = true;
            self.recovery_reached(Step::Proven);
        }
        for (i, v) in [self.recovery.tried, self.recovery.done, unsafe { ticks() }.wrapping_sub(began)].into_iter().enumerate() {
            dram_w32(WORDS + 4 + 4 * i as u32, v);
        }
        done
    }
    fn recovery_reached(&self, step: Step) {
        dram_w32(WORDS, step as u32);
    }
    /// The hardware as the failure left it.
    fn recovery_seen(&mut self) {
        let root = root();
        for (i, v) in [
            mmio_r32(A6XX_RBBM_STATUS),
            mmio_r32(RBBM_STATUS3),
            mmio_r32(A6XX_RBBM_INT_0_STATUS),
            mmio_byte_r32(CB + 0x58),
            mmio_byte_r32(CB + 0x60),
            mmio_byte_r32(CB + 0x68),
            (root >> 32) as u32,
            mmio_r32(A6XX_CP_RB_RPTR),
            mmio_r32(A6XX_CP_RB_WPTR),
        ]
        .into_iter()
        .enumerate()
        {
            dram_w32(WORDS + 16 + 4 * i as u32, v);
        }
        self.recovery_reached(Step::Begun);
    }
    /// 1. True once nothing of the GPU's is on its way to or from memory.
    fn halt(&mut self) -> bool {
        mmio_w32(A6XX_RBBM_INT_0_MASK, 0);
        mmio_w32(A6XX_CP_SQE_CNTL, SQE_HALT);
        let _ = mmio_r32(A6XX_CP_SQE_CNTL);
        #[cfg(gpu_fault_test)]
        if self.injected.is(gpu_fault::NO_HALT) {
            return false;
        }
        // The units' side, then the memory bus's: its clients, its arbiter.
        for (register, bit, answer) in [
            (A6XX_RBBM_GBIF_HALT, 1, A6XX_RBBM_GBIF_HALT_ACK),
            (A6XX_GBIF_HALT, 1, A6XX_GBIF_HALT_ACK),
            (A6XX_GBIF_HALT, 2, A6XX_GBIF_HALT_ACK),
        ] {
            mmio_w32(register, bit);
            let _ = mmio_r32(register);
            if !self.wait_condition(WaitCondition::Answer(answer, bit), 100) {
                return false;
            }
        }
        self.recovery_reached(Step::Halted);
        true
    }
    /// 2. Halted, so no table is in use: the empty address space.
    fn isolate(&mut self) -> bool {
        // A fault that holds its access back until someone resumes it would
        // still be under way. The loader's setting ends them all at once.
        if mmio_byte_r32(CB) & 0x181 != 1
            || mmio_byte_r32(CB + 0x58) & (1 << 30) != 0
            || mmio_r32(RBBM_STATUS3) & STALLED_ON_FAULT != 0
        {
            return false;
        }
        let from = root();
        if ![map::NORMAL, EMPTY_ROOT].contains(&from) && !self.private_root(from) {
            return false;
        }
        zero_device_words(pa_to_va(EMPTY_PA), 4096);
        dsb_sy();
        let table = pa_to_va(EMPTY_PA) as *const u64;
        if (0..512).any(|i| unsafe { table.add(i).read_volatile() } != 0) || !self.recovery_root(EMPTY_ROOT) {
            return false;
        }
        // The failed draw's way to a screen surface, for good.
        self.mesh.lose();
        self.recovery_reached(Step::Isolated);
        true
    }
    /// Another root, with every cached translation of any address space gone.
    fn recovery_root(&mut self, to: u64) -> bool {
        dsb_sy();
        mmio_byte_w64(CB + 0x20, to);
        dsb_sy();
        mmio_byte_w32(CB + 0x618, 0);
        mmio_byte_w32(CB + 0x7f0, 0);
        self.wait_tlb_idle(CB + 0x7f4) && root() == to && self.recovery_clean()
    }
    /// No fault is recorded, once the old ones are cleared.
    fn recovery_clean(&mut self) -> bool {
        let old = mmio_byte_r32(CB + 0x58);
        if old != 0 {
            mmio_byte_w32(CB + 0x58, old);
        }
        !faulted()
    }
    /// 3 and 4.
    fn revive(&mut self) -> bool {
        #[cfg(fogona_gpu_governor)]
        if !self.recovery_slow() {
            return false;
        }
        self.recovery_reached(Step::Slowed);
        mmio_w32(CP_SCRATCH, 0x5649_4f4c);
        mmio_w32(A6XX_RBBM_SW_RESET_CMD, 1);
        let _ = mmio_r32(A6XX_RBBM_SW_RESET_CMD);
        if !self.recovery_delay_us(100) {
            return false;
        }
        mmio_w32(A6XX_RBBM_SW_RESET_CMD, 0);
        let _ = mmio_r32(A6XX_RBBM_SW_RESET_CMD);
        if !self.recovery_delay_us(10) {
            return false;
        }
        // The reset reached the command processor: it cleared this.
        let scratch = mmio_r32(CP_SCRATCH);
        dram_w32(WORDS + 52, scratch);
        if scratch == 0x5649_4f4c {
            return false;
        }
        self.recovery_reached(Step::Reset);
        // The command processor stays as the reset leaves it, not started, while
        // the way to memory opens onto nothing. A unit that still has work faults
        // here. (SQE_HALT has the start bit: written now, it starts it at 0.)
        mmio_w32(A6XX_CP_SQE_CNTL, 0);
        for register in [A6XX_GBIF_HALT, A6XX_RBBM_GBIF_HALT] {
            mmio_w32(register, 0);
            if mmio_r32(register) != 0 {
                return false;
            }
        }
        if !self.recovery_delay_us(1000)
            || !self.wait_condition(WaitCondition::Rest, 10)
            || faulted()
            || root() != EMPTY_ROOT
        {
            return false;
        }
        self.recovery_reached(Step::Quiet);
        if !self.recovery_root(map::NORMAL) || !loader_root_verified() {
            return false;
        }
        self.recovery_reached(Step::Mapped);
        if !self.restart() || self.smmu_fsr() != 0 {
            return false;
        }
        self.recovery_reached(Step::Started);
        // Whatever error the failure left is the failure's, not the next job's.
        mmio_w32(A6XX_RBBM_INT_CLEAR_CMD, 0xffff_ffff);
        self.err_masked = 0;
        // The GPU is at rest with nothing queued: no older job can still end.
        for fence in [FENCE_TS_PA, CCU_TS_PA, CCU_DEPTH_TS_PA] {
            dram_w32(fence, self.next_seqno);
        }
        self.last = None;
        self.legacy_map = 0;
        self.recovery_proof() && self.serve_again()
    }
    /// A job of our own, on scratch memory that every pass writes anew.
    fn recovery_proof(&mut self) -> bool {
        const SIDE: u32 = 16;
        let Some(seq) = gpu_address_space::reserve_fence(&mut self.next_seqno) else { return false };
        let color = 0xff00_0000 | seq.wrapping_mul(0x9e37_79b1) >> 8;
        let at = |i: u32| PASS3D_TEXDESC_PA + 4 * i;
        for i in 0..SIDE * SIDE {
            dram_w32_raw(at(i), !color);
        }
        self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 1));
        self.rb_emit(0x31); // CACHE_INVALIDATE
        self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 1));
        self.rb_emit(0x19); // PC_CCU_INVALIDATE_COLOR
        // (Were the reset to leave a line of the failed draw's, the next game's
        // memory at the same address would get it.)
        self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 1));
        self.rb_emit(0x18); // PC_CCU_INVALIDATE_DEPTH
        self.rb_emit(pm4_pkt7(CP_WAIT_FOR_IDLE, 0));
        self.rb_emit_a2d_solid_fill(PASS3D_TEXDESC_PA, SIDE, SIDE, SIDE * 4, color);
        self.emit_fence_and_kick(seq);
        let ended = self.wait_condition(WaitCondition::Fence(seq, true), 100)
            && self.poll_rb_idle_ms(100)
            && self.smmu_fsr() == 0;
        dsb_sy();
        let drawn = ended && (0..SIDE * SIDE).all(|i| dram_r32(at(i)) == color);
        if ended {
            zero_device_words(pa_to_va(PASS3D_TEXDESC_PA), SIDE * SIDE * 4);
        }
        #[cfg(gpu_fault_test)]
        if self.injected.is(gpu_fault::NO_PROOF) {
            return false;
        }
        drawn
    }
    /// It failed: stopped, without a page if that can be had, and offline.
    fn hold(&mut self) {
        // What the step that failed saw, for people.
        for (i, v) in [
            mmio_r32(A6XX_RBBM_STATUS),
            mmio_r32(RBBM_STATUS3),
            mmio_r32(A6XX_RBBM_INT_0_STATUS),
            mmio_byte_r32(CB + 0x58),
            mmio_byte_r32(CB + 0x60),
            mmio_byte_r32(CB + 0x68),
            (root() >> 32) as u32,
            mmio_r32(A6XX_GBIF_HALT) << 16 | mmio_r32(A6XX_RBBM_GBIF_HALT) & 0xffff,
        ]
        .into_iter()
        .enumerate()
        {
            dram_w32(WORDS + 56 + 4 * i as u32, v);
        }
        mmio_w32(A6XX_RBBM_INT_0_MASK, 0);
        // (After a reset it is not running, and this would start it.)
        if mmio_r32(A6XX_CP_SQE_CNTL) & 1 != 0 {
            mmio_w32(A6XX_CP_SQE_CNTL, SQE_HALT);
        }
        mmio_w32(A6XX_RBBM_GBIF_HALT, 1);
        mmio_w32(A6XX_GBIF_HALT, 1);
        let quiet = [A6XX_RBBM_GBIF_HALT_ACK, A6XX_GBIF_HALT_ACK]
            .into_iter()
            .all(|answer| self.wait_condition(WaitCondition::Answer(answer, 1), 10));
        if quiet && root() == map::NORMAL {
            let _ = self.recovery_root(EMPTY_ROOT);
        }
        dsb_sy();
    }
}
