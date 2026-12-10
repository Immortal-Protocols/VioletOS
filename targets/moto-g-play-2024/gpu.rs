//! Fogona (Moto G Play 2024 / SM6225 Adreno 610) hardware backend for the
//! isolated EL0 GPU service (`services/gpu/process.rs`).
//!
//! Takes over the active SQE + RB0 + kgsl-smmu CB0 initialized by the boot
//! loader (`targets/moto-g-play-2024/loader/gpu.c`) via `FgGpuHandoff` at
//! `0xf103_f000`, manages a 20 MiB 1:1 IOVA GEM BO pool (`0xf2c0_0000..0xf400_0000`),
//! validates IB1 bounds against allocated BOs, submits PM4 indirect buffers
//! through RB0, and synchronizes fences via `CACHE_FLUSH_TS` + GIC SPI 209.

use crate::process::proto;
use crate::protocol::{ticks, ticks_per_ms, BUSY, INVALID, OFFLINE};

extern "C" {
    fn irq_ack(cap: u32) -> i32;
    fn yield_cpu();
}

/// Supervisor-mapped VAs in `services/gpu` (supervisor.c).
const MMIO_BASE: usize = 0x0a00_0000;
const DRAM_BASE: usize = 0x1000_0000;
const GPU_SLOT_IRQ: u32 = 2;

/// Physical address layout shared 1:1 with kgsl-smmu CB0.
const DRAM_PA_BASE: u32 = 0xf100_0000;
const DRAM_SIZE: u32 = 0x0300_0000; // 48 MiB (0xf100_0000..0xf400_0000), less Fingerprint's 0xf200_0000..0xf2c0_0000
const RB_PA: u32 = 0xf102_0000;
const RB_DWORDS: u32 = 8192;
const RB_MASK: u32 = RB_DWORDS - 1;
const FENCE_TS_PA: u32 = 0xf102_8040;
const CCU_TS_PA: u32 = 0xf102_8048;
const HANDOFF_PA: u32 = 0xf103_f000;
const HANDOFF_MAGIC: u32 = 0x4750_5531; // "GPU1"
const GPU_PERF_PA: u32 = HANDOFF_PA + 0x80;
const GPU_PERF_MAGIC: u32 = 0x4750_4631; // "GPF1"

/// 20 MiB GEM BO pool mapped 1:1 in CB0 (`0xf2c0_0000..0xf3ff_ffff`). The
/// 12 MiB below it (`0xf200_0000..0xf2bf_ffff`) is the Fingerprint service's
/// TA and SHMBridge (fogona_supervisor.h): neither this service nor CB0 maps it.
const GEM_POOL_PA: u32 = 0xf2c0_0000;
const GEM_POOL_END: u32 = 0xf400_0000;
const PAGE_SIZE: u32 = 4096;
const MAX_BOS: usize = 64;

/// Adreno 610 MMIO register dword offsets (from `0x0590_0000`).
const A6XX_RBBM_INT_CLEAR_CMD: usize = 0x00037;
const A6XX_RBBM_INT_0_MASK: usize = 0x00038;
const A6XX_RBBM_INT_0_STATUS: usize = 0x00201;
const A6XX_RBBM_STATUS: usize = 0x00210;
const A6XX_CP_RB_RPTR: usize = 0x00806;
const A6XX_CP_RB_WPTR: usize = 0x00807;
const A6XX_GMU_AO_COUNTER_L: usize = 0x1f888;
const A6XX_GMU_AO_COUNTER_H: usize = 0x1f889;

/// `kgsl-smmu@59a0000` CB0 fault status register byte offset from `0x0590_0000`.
const SMMU_CB0_FSR_OFF: usize = 0x000a_8058;
const SMMU_FSR_FAULT_MASK: u32 = 0x0000_01fe;

/// `RBBM_INT_0` bit 20 = `CP_CACHE_FLUSH_TS`.
#[allow(dead_code)]
const RBBM_INT_CP_CACHE_FLUSH_TS: u32 = 1 << 20;

/// PM4 Type-7 packet opcodes.
const CP_WAIT_FOR_IDLE: u32 = 0x26;
const CP_BLIT: u32 = 0x2c;
const CP_INDIRECT_BUFFER: u32 = 0x3f;
const CP_EVENT_WRITE: u32 = 0x46;
const CP_SET_MODE: u32 = 0x63;
const CP_SET_MARKER: u32 = 0x65;

/// Verified A610 A2D register dword offsets.
const A6XX_GRAS_A2D_BLT_CNTL: u32 = 0x08400;
const A6XX_RB_A2D_BLT_CNTL: u32 = 0x08c00;
const A6XX_RB_A2D_DEST_BUFFER_INFO: u32 = 0x08c17;
const A6XX_RB_CCU_CNTL: u32 = 0x08e07;
const A6XX_SP_A2D_OUTPUT_INFO: u32 = 0x0acc0;
const A6XX_TPL1_A2D_SRC_TEXTURE_INFO: u32 = 0x0b4c0;
const A6XX_TPL1_A2D_SRC_FLAG_BASE: u32 = 0x0b4ca;

/// Fogona display & Open Runtime compositor surface physical addresses (mapped 1:1 in CB0).
const SCREEN_W: u32 = 720;
const SCREEN_H: u32 = 1600;
const SCREEN_STRIDE: u32 = SCREEN_W * 4; // 2880 B = 45 * 64 B (64-byte aligned per row!)
const OPEN_SURF_PA: [u32; 2] = [0xd600_0000, 0xd680_0000];
const SCANOUT_FB_PA: [u32; 2] = [0x5c00_0000, 0x5c60_0000];

/// Adreno 610 hardware parameters reported via `DRM_IOCTL_MSM_GET_PARAM`.
const A610_CHIP_ID: u64 = 0x0601_0001;
const A610_GPU_ID: u64 = 610;
const A610_GMEM_SIZE: u64 = 132 * 1024;
const A610_GMEM_BASE: u64 = 0x0010_0000;
const A610_MAX_FREQ: u64 = 320_000_000;

#[inline(always)]
fn dsb_sy() {
    unsafe { core::arch::asm!("dsb sy", options(nostack, preserves_flags)) };
}

#[inline(always)]
fn mmio_r32(reg_dw: usize) -> u32 {
    let v = unsafe { ((MMIO_BASE + reg_dw * 4) as *const u32).read_volatile() };
    dsb_sy();
    v
}

#[inline(always)]
fn mmio_w32(reg_dw: usize, val: u32) {
    dsb_sy();
    unsafe { ((MMIO_BASE + reg_dw * 4) as *mut u32).write_volatile(val) };
    dsb_sy();
}

#[inline(always)]
fn mmio_byte_r32(byte_off: usize) -> u32 {
    let v = unsafe { ((MMIO_BASE + byte_off) as *const u32).read_volatile() };
    dsb_sy();
    v
}

#[inline(always)]
fn pa_to_va(pa: u32) -> usize {
    DRAM_BASE + (pa - DRAM_PA_BASE) as usize
}

#[inline(always)]
fn dram_r32(pa: u32) -> u32 {
    dsb_sy();
    unsafe { (pa_to_va(pa) as *const u32).read_volatile() }
}

#[inline(always)]
fn dram_w32(pa: u32, val: u32) {
    unsafe { (pa_to_va(pa) as *mut u32).write_volatile(val) };
    dsb_sy();
}

/// Even-parity helper matching `fg_pm4_pkt7` in `targets/moto-g-play-2024/gpu_handoff.h`.
#[inline(always)]
const fn pm4_parity(v: u32) -> u32 {
    (v.count_ones() ^ 1) & 1
}

#[inline(always)]
const fn pm4_pkt4(reg: u32, cnt: u32) -> u32 {
    (4u32 << 28)
        | (pm4_parity(reg) << 27)
        | ((reg & 0x3_ffff) << 8)
        | (pm4_parity(cnt) << 7)
        | (cnt & 0x7f)
}

#[inline(always)]
const fn pm4_pkt7(opcode: u32, cnt: u32) -> u32 {
    (7u32 << 28)
        | (pm4_parity(opcode) << 23)
        | ((opcode & 0x7f) << 16)
        | (pm4_parity(cnt) << 15)
        | (cnt & 0x7fff)
}

/// Safe aligned copy to uncached Device-nGnRnE GPU DRAM (no unaligned accesses!).
fn copy_to_device(dst_va: usize, src: &[u8]) {
    let len = src.len();
    let mut i = 0usize;
    if (dst_va & 7) == 0 && (src.as_ptr() as usize & 7) == 0 {
        while i + 8 <= len {
            let w = u64::from_le_bytes([
                src[i], src[i + 1], src[i + 2], src[i + 3],
                src[i + 4], src[i + 5], src[i + 6], src[i + 7],
            ]);
            unsafe { ((dst_va + i) as *mut u64).write_volatile(w) };
            i += 8;
        }
    }
    if ((dst_va + i) & 3) == 0 && ((src.as_ptr() as usize + i) & 3) == 0 {
        while i + 4 <= len {
            let w = u32::from_le_bytes([src[i], src[i + 1], src[i + 2], src[i + 3]]);
            unsafe { ((dst_va + i) as *mut u32).write_volatile(w) };
            i += 4;
        }
    }
    while i < len {
        unsafe { ((dst_va + i) as *mut u8).write_volatile(src[i]) };
        i += 1;
    }
    dsb_sy();
}

/// Safe aligned copy from uncached Device-nGnRnE GPU DRAM (no unaligned accesses!).
fn copy_from_device(dst: &mut [u8], src_va: usize) {
    dsb_sy();
    let len = dst.len();
    let mut i = 0usize;
    if (src_va & 7) == 0 && (dst.as_mut_ptr() as usize & 7) == 0 {
        while i + 8 <= len {
            let w = unsafe { ((src_va + i) as *const u64).read_volatile() };
            dst[i..i + 8].copy_from_slice(&w.to_le_bytes());
            i += 8;
        }
    }
    if ((src_va + i) & 3) == 0 && ((dst.as_mut_ptr() as usize + i) & 3) == 0 {
        while i + 4 <= len {
            let w = unsafe { ((src_va + i) as *const u32).read_volatile() };
            dst[i..i + 4].copy_from_slice(&w.to_le_bytes());
            i += 4;
        }
    }
    while i < len {
        dst[i] = unsafe { ((src_va + i) as *const u8).read_volatile() };
        i += 1;
    }
}

/// Zero a 4-byte-aligned range in uncached GPU DRAM.
fn zero_device_words(dst_va: usize, bytes: u32) {
    let words = (bytes / 4) as usize;
    let p = dst_va as *mut u32;
    for i in 0..words {
        unsafe { p.add(i).write_volatile(0) };
    }
    dsb_sy();
}

#[derive(Clone, Copy)]
struct BoSlot {
    in_use: bool,
    pa: u32,
    size: u32,
}

impl BoSlot {
    const EMPTY: Self = Self { in_use: false, pa: 0, size: 0 };
}

pub struct Gpu {
    ready: bool,
    wptr: u32,
    next_seqno: u32,
    faults: u64,
    bos: [BoSlot; MAX_BOS],
    perf_ops: u32,
    perf_blits: u32,
    perf_blit_us_sum: u32,
    perf_blit_us_max: u32,
    perf_submits: u32,
    perf_waits: u32,
    perf_wait_us_sum: u32,
    perf_wait_us_max: u32,
    perf_irqs: u32,
    perf_yields: u32,
}

impl Gpu {
    #[inline(always)]
    fn us_from_ticks(dt: u32) -> u32 {
        let tpm = unsafe { ticks_per_ms }.max(1) as u64;
        ((dt as u64).saturating_mul(1000) / tpm) as u32
    }

    fn flush_perf(&self) {
        let tpm = unsafe { ticks_per_ms }.max(1);
        dram_w32(GPU_PERF_PA + 4, self.perf_ops);
        dram_w32(GPU_PERF_PA + 8, self.perf_blits);
        dram_w32(GPU_PERF_PA + 12, self.perf_blit_us_sum);
        dram_w32(GPU_PERF_PA + 16, self.perf_blit_us_max);
        dram_w32(GPU_PERF_PA + 20, self.perf_submits);
        dram_w32(GPU_PERF_PA + 24, self.perf_waits);
        dram_w32(GPU_PERF_PA + 28, self.perf_wait_us_sum);
        dram_w32(GPU_PERF_PA + 32, self.perf_wait_us_max);
        dram_w32(GPU_PERF_PA + 36, self.perf_irqs);
        dram_w32(GPU_PERF_PA + 40, self.perf_yields);
        dram_w32(GPU_PERF_PA + 44, self.faults as u32);
        dram_w32(GPU_PERF_PA + 48, tpm);
        dram_w32(GPU_PERF_PA, GPU_PERF_MAGIC);
    }

    pub fn init() -> Self {
        let magic = dram_r32(HANDOFF_PA);
        let sqe_ok = dram_r32(HANDOFF_PA + 12);
        let ready = magic == HANDOFF_MAGIC && sqe_ok == 1;
        let mut wptr = 0u32;
        if ready {
            wptr = mmio_r32(A6XX_CP_RB_WPTR) & RB_MASK;
            dram_w32(FENCE_TS_PA, 0);
            dram_w32(CCU_TS_PA, 0);
            mmio_w32(A6XX_RBBM_INT_CLEAR_CMD, 0xffff_ffff);
            // Fences poll FENCE_TS_PA in DRAM synchronously; keep RBBM INT_0 masked
            // so polled completion never raises level-sensitive SPI 209 to race wait_fence.
            mmio_w32(A6XX_RBBM_INT_0_MASK, 0);
            unsafe { irq_ack(GPU_SLOT_IRQ) };
        }
        let g = Self {
            ready,
            wptr,
            next_seqno: 0,
            faults: 0,
            bos: [BoSlot::EMPTY; MAX_BOS],
            perf_ops: 0,
            perf_blits: 0,
            perf_blit_us_sum: 0,
            perf_blit_us_max: 0,
            perf_submits: 0,
            perf_waits: 0,
            perf_wait_us_sum: 0,
            perf_wait_us_max: 0,
            perf_irqs: 0,
            perf_yields: 0,
        };
        if ready {
            g.flush_perf();
        }
        g
    }

    pub fn on_irq(&mut self) {
        if !self.ready {
            return;
        }
        self.perf_irqs = self.perf_irqs.wrapping_add(1);
        let st = mmio_r32(A6XX_RBBM_INT_0_STATUS);
        if st != 0 {
            mmio_w32(A6XX_RBBM_INT_CLEAR_CMD, st);
        }
        unsafe { irq_ack(GPU_SLOT_IRQ) };
        self.flush_perf();
    }

    fn smmu_fsr(&mut self) -> u32 {
        let fsr = mmio_byte_r32(SMMU_CB0_FSR_OFF) & SMMU_FSR_FAULT_MASK;
        if fsr != 0 {
            self.faults = self.faults.saturating_add(1);
        }
        fsr
    }

    pub fn get_param(&mut self, param: u32) -> Option<u64> {
        if !self.ready {
            return None;
        }
        match param {
            proto::MSM_PARAM_GPU_ID => Some(A610_GPU_ID),
            proto::MSM_PARAM_GMEM_SIZE => Some(A610_GMEM_SIZE),
            proto::MSM_PARAM_CHIP_ID => Some(A610_CHIP_ID),
            proto::MSM_PARAM_MAX_FREQ => Some(A610_MAX_FREQ),
            proto::MSM_PARAM_TIMESTAMP => {
                let lo = mmio_r32(A6XX_GMU_AO_COUNTER_L) as u64;
                let hi = mmio_r32(A6XX_GMU_AO_COUNTER_H) as u64;
                Some((hi << 32) | lo)
            }
            proto::MSM_PARAM_GMEM_BASE => Some(A610_GMEM_BASE),
            proto::MSM_PARAM_NR_RINGS => Some(1),
            proto::MSM_PARAM_PP_PGTABLE => Some(0),
            proto::MSM_PARAM_FAULTS => Some(self.faults),
            proto::MSM_PARAM_SUSPENDS => Some(0),
            proto::MSM_PARAM_SYSPROF => Some(0),
            proto::MSM_PARAM_VA_START => Some(GEM_POOL_PA as u64),
            proto::MSM_PARAM_VA_SIZE => Some((GEM_POOL_END - GEM_POOL_PA) as u64),
            proto::MSM_PARAM_HIGHEST_BANK_BIT => Some(14),
            proto::MSM_PARAM_RAYTRACING => Some(0),
            proto::MSM_PARAM_UBWC_SWIZZLE => Some(0),
            proto::MSM_PARAM_MACROTILE_MODE => Some(0),
            _ => None,
        }
    }

    pub fn gem_new(&mut self, req_size: u32, _flags: u32) -> Option<(u32, u64, u32)> {
        if !self.ready || req_size == 0 || req_size > proto::MAX_BO_BYTES {
            return None;
        }
        let size = req_size.checked_add(PAGE_SIZE - 1)? & !(PAGE_SIZE - 1);
        if size == 0 || size > proto::MAX_BO_BYTES {
            return None;
        }
        let slot_idx = self.bos.iter().position(|b| !b.in_use)?;

        // First-fit interval search in [GEM_POOL_PA, GEM_POOL_END).
        let mut cand = GEM_POOL_PA;
        loop {
            let end = cand.checked_add(size)?;
            if end > GEM_POOL_END {
                return None;
            }
            let mut bumped = false;
            for b in &self.bos {
                if !b.in_use {
                    continue;
                }
                let b_end = b.pa + b.size;
                if cand < b_end && end > b.pa {
                    cand = b_end;
                    bumped = true;
                    break;
                }
            }
            if !bumped {
                break;
            }
        }

        zero_device_words(pa_to_va(cand), size);
        self.bos[slot_idx] = BoSlot { in_use: true, pa: cand, size };
        let handle = (slot_idx as u32) + 1;
        Some((handle, cand as u64, size))
    }

    fn find_bo(&self, handle: u32) -> Option<BoSlot> {
        if handle == 0 || (handle as usize) > MAX_BOS {
            return None;
        }
        let b = self.bos[(handle - 1) as usize];
        if b.in_use { Some(b) } else { None }
    }

    pub fn gem_close(&mut self, handle: u32) -> bool {
        if handle == 0 || (handle as usize) > MAX_BOS {
            return false;
        }
        let slot = &mut self.bos[(handle - 1) as usize];
        if !slot.in_use {
            return false;
        }
        *slot = BoSlot::EMPTY;
        true
    }

    pub fn bo_write(&self, handle: u32, offset: u32, data: &[u8]) -> bool {
        if !self.ready {
            return false;
        }
        let Some(bo) = self.find_bo(handle) else { return false };
        let Some(end) = offset.checked_add(data.len() as u32) else { return false };
        if end > bo.size {
            return false;
        }
        copy_to_device(pa_to_va(bo.pa + offset), data);
        true
    }

    pub fn bo_read(&self, handle: u32, offset: u32, out: &mut [u8]) -> bool {
        if !self.ready {
            return false;
        }
        let Some(bo) = self.find_bo(handle) else { return false };
        let Some(end) = offset.checked_add(out.len() as u32) else { return false };
        if end > bo.size {
            return false;
        }
        copy_from_device(out, pa_to_va(bo.pa + offset));
        true
    }

    fn range_in_allocated_bo(&self, iova: u32, byte_len: u32) -> bool {
        let Some(end) = iova.checked_add(byte_len) else { return false };
        if iova < GEM_POOL_PA || end > GEM_POOL_END {
            return false;
        }
        self.bos.iter().any(|b| b.in_use && iova >= b.pa && end <= b.pa + b.size)
    }

    #[inline(always)]
    fn rb_emit(&mut self, word: u32) {
        let va = pa_to_va(RB_PA) + (self.wptr as usize) * 4;
        unsafe { (va as *mut u32).write_volatile(word) };
        self.wptr = (self.wptr + 1) & RB_MASK;
    }

    fn rb_free_dwords(&self) -> u32 {
        let rptr = mmio_r32(A6XX_CP_RB_RPTR) & RB_MASK;
        let used = self.wptr.wrapping_sub(rptr) & RB_MASK;
        RB_DWORDS - 1 - used
    }

    /// Flush CCU color -> WFI -> polled `CACHE_FLUSH_TS` (no IRQ) and kick `WPTR`.
    fn emit_fence_and_kick(&mut self, seqno: u32) {
        self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 4));
        self.rb_emit(0x1d); // PC_CCU_FLUSH_COLOR_TS
        self.rb_emit(CCU_TS_PA);
        self.rb_emit(0);
        self.rb_emit(seqno);
        self.rb_emit(pm4_pkt7(CP_WAIT_FOR_IDLE, 0));
        self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 4));
        self.rb_emit(0x0000_0004); // CACHE_FLUSH_TS (polled via FENCE_TS_PA; no IRQ)
        self.rb_emit(FENCE_TS_PA);
        self.rb_emit(0);
        self.rb_emit(seqno);

        dsb_sy();
        mmio_w32(A6XX_CP_RB_WPTR, self.wptr);
    }

    pub fn submit(&mut self, cmd_bytes: &[u8], nr_cmds: usize) -> Result<(u32, u32, u32), u32> {
        if !self.ready {
            return Err(OFFLINE);
        }
        if nr_cmds == 0 || nr_cmds > proto::MAX_SUBMIT_CMDS {
            return Err(INVALID);
        }

        // Validate every IB1 buffer before touching RB0.
        let mut cmds = [(0u32, 0u32); proto::MAX_SUBMIT_CMDS];
        for i in 0..nr_cmds {
            let off = i * proto::SUBMIT_CMD_BYTES;
            let iova_lo = u32::from_le_bytes(cmd_bytes[off..off + 4].try_into().unwrap());
            let iova_hi = u32::from_le_bytes(cmd_bytes[off + 4..off + 8].try_into().unwrap());
            let dwords = u32::from_le_bytes(cmd_bytes[off + 8..off + 12].try_into().unwrap());
            if iova_hi != 0 || dwords == 0 || (iova_lo & 3) != 0 {
                return Err(INVALID);
            }
            let Some(byte_len) = dwords.checked_mul(4) else { return Err(INVALID) };
            if !self.range_in_allocated_bo(iova_lo, byte_len) {
                return Err(INVALID);
            }
            cmds[i] = (iova_lo, dwords);
        }

        // Wait briefly if ring is nearly full.
        let needed = (nr_cmds as u32) * 4 + 24;
        let start = unsafe { ticks() };
        let wait_ticks = 200u32.saturating_mul(unsafe { ticks_per_ms }.max(1));
        while self.rb_free_dwords() < needed {
            if unsafe { ticks() }.wrapping_sub(start) >= wait_ticks {
                return Err(BUSY);
            }
            self.perf_yields = self.perf_yields.wrapping_add(1);
            unsafe { yield_cpu() };
        }

        self.perf_ops = self.perf_ops.wrapping_add(1);
        self.perf_submits = self.perf_submits.wrapping_add(1);
        self.next_seqno = self.next_seqno.wrapping_add(1).max(1);
        let seqno = self.next_seqno;

        // Invalidate UCHE L2 (0x31 = CACHE_INVALIDATE) + CCU color/depth before user IB1s
        // so VFD/SP/TPL1 always see fresh CPU-written vertex, uniform, and shader BO data.
        self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 1));
        self.rb_emit(0x31); // CACHE_INVALIDATE (UCHE L2)
        self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 1));
        self.rb_emit(0x19); // PC_CCU_INVALIDATE_COLOR
        self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 1));
        self.rb_emit(0x18); // PC_CCU_INVALIDATE_DEPTH
        self.rb_emit(pm4_pkt7(CP_WAIT_FOR_IDLE, 0));

        // Execute each validated IB1.
        for &(iova, dwords) in &cmds[..nr_cmds] {
            self.rb_emit(pm4_pkt7(CP_INDIRECT_BUFFER, 3));
            self.rb_emit(iova);
            self.rb_emit(0);
            self.rb_emit(dwords);
        }

        self.emit_fence_and_kick(seqno);

        let rptr = mmio_r32(A6XX_CP_RB_RPTR) & RB_MASK;
        let fsr = self.smmu_fsr();
        self.flush_perf();
        Ok((seqno, (rptr << 16) | self.wptr, fsr))
    }

    pub fn wait_fence(&mut self, seqno: u32, timeout_ms: u32) -> (bool, u32, u32, u32) {
        if !self.ready {
            return (false, 0, 0, 0);
        }
        let clamp_ms = timeout_ms.clamp(1, 5000);
        let tpm = unsafe { ticks_per_ms }.max(1);
        let max_ticks = clamp_ms.saturating_mul(tpm);
        let start = unsafe { ticks() };

        loop {
            let done = dram_r32(FENCE_TS_PA);
            if done >= seqno {
                let us = Self::us_from_ticks(unsafe { ticks() }.wrapping_sub(start));
                self.perf_waits = self.perf_waits.wrapping_add(1);
                self.perf_wait_us_sum = self.perf_wait_us_sum.wrapping_add(us);
                self.perf_wait_us_max = self.perf_wait_us_max.max(us);
                let fsr = self.smmu_fsr();
                self.flush_perf();
                return (true, done, mmio_r32(A6XX_RBBM_STATUS), fsr);
            }
            if unsafe { ticks() }.wrapping_sub(start) >= max_ticks {
                let us = Self::us_from_ticks(unsafe { ticks() }.wrapping_sub(start));
                self.perf_waits = self.perf_waits.wrapping_add(1);
                self.perf_wait_us_sum = self.perf_wait_us_sum.wrapping_add(us);
                self.perf_wait_us_max = self.perf_wait_us_max.max(us);
                let fsr = self.smmu_fsr();
                self.flush_perf();
                return (false, done, mmio_r32(A6XX_RBBM_STATUS), fsr);
            }
            self.perf_yields = self.perf_yields.wrapping_add(1);
            unsafe { yield_cpu() };
        }
    }

    /// Blit rows `[y0, y0 + h)` from a validated GEM BO (`bo.pa`) -> Open compositor surface `0` or `1`.
    pub fn blit_bo_to_surface(&mut self, handle: u32, surf_idx: u32, y0: u32, h: u32) -> Result<u32, u32> {
        if !self.ready {
            return Err(OFFLINE);
        }
        if surf_idx > 1 || y0 >= SCREEN_H || h == 0 || y0.saturating_add(h) > SCREEN_H {
            return Err(INVALID);
        }
        let Some(bo) = self.find_bo(handle) else {
            return Err(INVALID);
        };
        let needed_bytes = (y0 + h).saturating_mul(SCREEN_STRIDE);
        if bo.size < needed_bytes {
            return Err(INVALID);
        }
        self.blit_a2d(bo.pa, OPEN_SURF_PA[surf_idx as usize], y0, h)
    }

    /// Blit rows `[y0, y0 + h)` from Open compositor surface `0` or `1` -> MDSS scanout FB (`0x5c00_0000`).
    pub fn blit_surface_to_scanout(&mut self, surf_idx: u32, fb_idx: u32, y0: u32, h: u32) -> Result<u32, u32> {
        if !self.ready {
            return Err(OFFLINE);
        }
        if surf_idx > 1 || fb_idx > 1 || y0 >= SCREEN_H || h == 0 || y0.saturating_add(h) > SCREEN_H {
            return Err(INVALID);
        }
        self.blit_a2d(OPEN_SURF_PA[surf_idx as usize], SCANOUT_FB_PA[fb_idx as usize], y0, h)
    }

    pub fn blit_scanout_to_scanout(&mut self, src_fb: u32, y0: u32, h: u32) -> Result<u32, u32> {
        if !self.ready {
            return Err(OFFLINE);
        }
        if src_fb > 1 || y0 >= SCREEN_H || h == 0 || y0.saturating_add(h) > SCREEN_H {
            return Err(INVALID);
        }
        let dst_fb = 1 - src_fb;
        self.blit_a2d(SCANOUT_FB_PA[src_fb as usize], SCANOUT_FB_PA[dst_fb as usize], y0, h)
    }

    /// Hardware A2D linear BGRA8888 copy of `720 x h` starting at row `y0` (every row is 64-byte aligned).
    fn blit_a2d(&mut self, src_base_pa: u32, dst_base_pa: u32, y0: u32, h: u32) -> Result<u32, u32> {
        let row_off = y0 * SCREEN_STRIDE;
        let src_pa = src_base_pa + row_off;
        let dst_pa = dst_base_pa + row_off;
        let pitch_units = SCREEN_STRIDE >> 6; // 2880 >> 6 = 45

        let start = unsafe { ticks() };
        let wait_ticks = 200u32.saturating_mul(unsafe { ticks_per_ms }.max(1));
        while self.rb_free_dwords() < 64 {
            if unsafe { ticks() }.wrapping_sub(start) >= wait_ticks {
                return Err(BUSY);
            }
            self.perf_yields = self.perf_yields.wrapping_add(1);
            unsafe { yield_cpu() };
        }

        self.perf_ops = self.perf_ops.wrapping_add(1);
        self.perf_blits = self.perf_blits.wrapping_add(1);
        self.next_seqno = self.next_seqno.wrapping_add(1).max(1);
        let seqno = self.next_seqno;

        // Invalidate UCHE L2 + CCU so A2D always reads fresh source pixels.
        self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 1));
        self.rb_emit(0x31); // CACHE_INVALIDATE
        self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 1));
        self.rb_emit(0x19); // PC_CCU_INVALIDATE_COLOR
        self.rb_emit(pm4_pkt7(CP_SET_MODE, 1));
        self.rb_emit(0);
        self.rb_emit(pm4_pkt7(CP_SET_MARKER, 1));
        self.rb_emit(12); // RM6_BLIT2DSCALE
        self.rb_emit(pm4_pkt7(CP_WAIT_FOR_IDLE, 0));
        self.rb_emit(pm4_pkt4(A6XX_RB_CCU_CNTL, 1));
        self.rb_emit(0x0100_0001);

        self.rb_emit(pm4_pkt4(A6XX_GRAS_A2D_BLT_CNTL, 7));
        self.rb_emit(0x00f0_3000); // solid_color=0, fmt=0x30, mask=0xf
        self.rb_emit(0);
        self.rb_emit((SCREEN_W - 1) << 8); // GRAS_A2D_SRC_XMAX (s16.8 fixed point)
        self.rb_emit(0);
        self.rb_emit((h - 1) << 8);        // GRAS_A2D_SRC_YMAX (s16.8 fixed point)
        self.rb_emit(0);
        self.rb_emit(((h - 1) << 16) | (SCREEN_W - 1));

        self.rb_emit(pm4_pkt4(A6XX_RB_A2D_BLT_CNTL, 2));
        self.rb_emit(0x00f0_3000);
        self.rb_emit(0);
        self.rb_emit(pm4_pkt4(A6XX_SP_A2D_OUTPUT_INFO, 1));
        self.rb_emit(0x0000_f180);

        self.rb_emit(pm4_pkt4(A6XX_RB_A2D_DEST_BUFFER_INFO, 4));
        self.rb_emit(0x0000_0430); // WXYZ | FMT6_8_8_8_8_UNORM | LINEAR
        self.rb_emit(dst_pa);
        self.rb_emit(0);
        self.rb_emit(pitch_units);

        self.rb_emit(pm4_pkt4(A6XX_TPL1_A2D_SRC_TEXTURE_INFO, 5));
        self.rb_emit(0x0050_0430);
        self.rb_emit((h << 15) | SCREEN_W);
        self.rb_emit(src_pa);
        self.rb_emit(0);
        self.rb_emit(pitch_units << 9);

        self.rb_emit(pm4_pkt4(A6XX_TPL1_A2D_SRC_FLAG_BASE, 3));
        self.rb_emit(0);
        self.rb_emit(0);
        self.rb_emit(0);

        self.rb_emit(pm4_pkt7(CP_BLIT, 1));
        self.rb_emit(3); // BLIT_OP_SCALE

        self.emit_fence_and_kick(seqno);

        let (ok, ..) = self.wait_fence(seqno, 500);
        let us = Self::us_from_ticks(unsafe { ticks() }.wrapping_sub(start));
        self.perf_blit_us_sum = self.perf_blit_us_sum.wrapping_add(us);
        self.perf_blit_us_max = self.perf_blit_us_max.max(us);
        self.flush_perf();
        if ok { Ok(seqno) } else { Err(BUSY) }
    }
}
