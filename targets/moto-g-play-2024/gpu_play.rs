//! Temporary boot only. Serialized queue with a service-owned immutable
//! Vulkan draw and a distinct ASID. Only compiler-signed AOT programs load.
use super::*;
#[path = "gpu_play_map.rs"]
pub(super) mod map;
#[path = "gpu_program.rs"]
pub(super) mod program;
#[cfg(test)]
use super::TEST_PUBLIC as PUBLIC;
#[cfg(not(test))]
pub(super) use crate::shader_key::PUBLIC;
const CB: usize = SMMU_CB0_FSR_OFF - 0x58;
/// Return whether the grant was needed. This lets the runtime revoke
/// developer clients without interrupting distribution-signed games.
pub(super) fn authenticate<T>(
    production: &[u8; 65], developer: Option<&[u8; 65]>, verify: impl Fn(&[u8; 65]) -> Option<T>,
) -> Option<(T, bool)> {
    verify(production).map(|v| (v, false))
        .or_else(|| verify(developer?).map(|v| (v, true)))
}

pub(super) const COUNT: u32 = HANDOFF_PA + 256;
pub(super) const STAGE: u32 = COUNT + 4;

pub(super) fn root() -> u64 {
    dsb_sy();
    mmio_byte_r64(CB + 0x20)
}

pub(super) fn activate(gpu: &mut Gpu, from: u64, to: u64) -> bool {
    if root() != from || mmio_byte_r32(CB) & 1 == 0 {
        return false;
    }
    dsb_sy();
    mmio_byte_w64(CB + 0x20, to);
    dsb_sy();
    forget(gpu, to) && root() == to
}
/// Drop every translation cached for the address space of `root`.
pub(super) fn forget(gpu: &mut Gpu, root: u64) -> bool {
    mmio_byte_w32(CB + 0x610, (root >> 48) as u32);
    mmio_byte_w32(CB + 0x7f0, 0);
    gpu.wait_tlb_idle(CB + 0x7f4)
}

fn prepare(q: usize, program: usize) -> bool {
    if !loader_root_verified() {
        return false;
    }
    let base = pa_to_va(map::private(q) as u32) as *mut u64;
    for i in 0..map::WORDS {
        unsafe {
            base.add(i).write_volatile(map::entry(q, program, i));
        }
    }
    dsb_sy();
    (0..map::WORDS).all(|i| unsafe { base.add(i).read_volatile() } == map::entry(q, program, i))
}

// Access device mappings only with naturally aligned volatile loads/stores.
// Both regions are absent from the system GPU map. Never dereference a
// client-supplied pointer or use a previous renderer as the template.
fn reset_data(q: usize, program: Option<usize>) {
    let data = pa_to_va(map::DATA + map::data_offset(q)) as *mut u64;
    unsafe {
        for i in 0..map::STRIDE as usize / 8 {
            data.add(i).write_volatile(0);
        }
        if let Some(program) = program {
            let seed = pa_to_va(map::SEEDS + program as u32 * 0x20000) as *const u64;
            for i in 0..0xc000 / 8 {
                data.add(i).write_volatile(seed.add(i).read_volatile());
                data.add(0xa0000 / 8 + i)
                    .write_volatile(seed.add(0x10000 / 8 + i).read_volatile());
            }
        }
    }
    dsb_sy();
}

pub(super) fn clear_code(q: usize) {
    let code = pa_to_va(map::code(q)) as *mut u64;
    for i in 0..0x20000 / 8 {
        unsafe { code.add(i).write_volatile(0) };
    }
    dsb_sy();
}

impl Gpu {
    // OPEN_RT snapshots app bytes before synchronous IPC. No client mapping
    // of this window exists. Never retain a pointer after returning.
    pub fn load_program(&mut self, client: u32, handle: u32, blob: &[u8], developer: Option<&[u8; 65]>) -> Result<bool, u32> {
        if !self.ready {
            return Err(OFFLINE);
        }
        let dst = self.get_res(client, handle)?;
        if dst.kind != RES_TARGET
            || dst.w_or_usage != 192
            || dst.h != 384
            || dst.pitch() != 768
            || dst.has_depth != 0
            || dst.size != map::SIZE
            || dst.pa < GEM_POOL_PA
            || dst.pa > GEM_POOL_END - map::SIZE
        {
            return Err(INVALID);
        }
        let q = self
            .clients
            .iter()
            .position(|&id| id == client && client != 0)
            .ok_or(DENIED)?;
        let Some((program, local)) = authenticate(&PUBLIC, developer, |key| program::Program::parse(blob, key)) else {
            dram_w32(COUNT + 36, dram_r32(COUNT + 36).saturating_add(1));
            return Err(DENIED);
        };
        if self.is_wedged()
            || !self.poll_rb_idle_ms(100)
            || self.smmu_fsr() != 0
            || root() != map::NORMAL
            || dram_r32(FENCE_TS_PA) < self.next_seqno
        {
            return Err(BUSY);
        }
        if !prepare(q, map::PIPELINES) {
            self.ready = false;
            return Err(OFFLINE);
        }
        reset_data(q, None);
        clear_code(q);
        program.install(q);
        self.play_tags[q] = program.tag;
        self.play_programs[q] = map::APP;
        dram_w32(COUNT + 40, dram_r32(COUNT + 40).saturating_add(1));
        Ok(local)
    }

    // Only last-close tears down a context. Frozen clients keep their slot.
    // Failed retirement quarantines the slot and keeps its resources owned.
    pub(super) fn release_play(&mut self, client: u32) -> Result<(), u32> {
        let Some(q) = self
            .clients
            .iter()
            .position(|&id| id == client && client != 0)
        else {
            return Ok(());
        };
        if self.play_programs[q] == 0 {
            return Ok(());
        }
        if !self.ready
            || self.is_wedged()
            || !self.poll_rb_idle_ms(100)
            || self.smmu_fsr() != 0
            || !loader_root_verified()
            || dram_r32(FENCE_TS_PA) < self.next_seqno
        {
            return Err(BUSY);
        }
        let base = pa_to_va(map::private(q) as u32) as *mut u64;
        unsafe {
            base.add(3).write_volatile(0);
            dsb_sy();
            if base.add(3).read_volatile() != 0 {
                return Err(OFFLINE);
            }
        }
        // Incoming ASID is invalidated and synchronized again on activation.
        reset_data(q, None);
        if self.play_programs[q] == map::APP {
            clear_code(q);
        }
        self.play_tags[q] = 0;
        self.play_programs[q] = 0;
        Ok(())
    }

    /// A job failed. Its generation ends, whatever comes of the GPU: no work
    /// of it is ever reported as done. The GPU is back at work only if
    /// gpu_recover.rs proved that it stopped and that it works.
    #[inline(never)]
    pub(super) fn stop_play(&mut self) -> Result<(u32, u32), u32> {
        self.blame();
        self.invalidate_lifetime();
        self.ready = false;
        dram_w32(COUNT + 12, mmio_byte_r32(CB + 0x58));
        self.recover();
        Err(OFFLINE)
    }
    /// The service's own tables did not read back as written. That is not the
    /// GPU's failure, and no reset of it helps.
    fn close_play(&mut self) -> Result<(u32, u32), u32> {
        self.invalidate_lifetime();
        Err(OFFLINE)
    }

    pub fn play(
        &mut self,
        client: u32,
        handle: u32,
        pipeline: u32,
        push: &[u8],
    ) -> Result<(u32, u32), u32> {
        if !self.ready {
            return Err(OFFLINE);
        }
        let dst = self.get_res(client, handle)?;
        if !map::accepted(pipeline, push)
            || dst.kind != RES_TARGET
            || dst.w_or_usage != 192
            || dst.h != 384
            || dst.pitch() != 768
            || dst.has_depth != 0
            || dst.size != map::SIZE
            || dst.pa < GEM_POOL_PA
            || dst.pa > GEM_POOL_END - map::SIZE
        {
            return Err(INVALID);
        }
        if self.next_seqno == u32::MAX {
            return Err(OFFLINE);
        }
        if self.is_wedged() || !self.poll_rb_idle_ms(100) || self.smmu_fsr() != 0 {
            return Err(BUSY);
        }

        let q = self
            .clients
            .iter()
            .position(|&id| id == client && client != 0)
            .ok_or(DENIED)?;
        if pipeline == map::APP && self.play_programs[q] != map::APP {
            return Err(DENIED);
        }
        let frames = dram_r32(COUNT);
        dram_w32(STAGE, 1);
        let private = map::private(q);
        let offset = map::data_offset(q);
        if root() != map::NORMAL {
            return self.stop_play();
        }
        if self.play_programs[q] != pipeline {
            if dram_r32(FENCE_TS_PA) < self.next_seqno {
                return Err(BUSY);
            }
            let program = (pipeline - 1) as usize;
            if !prepare(q, program) {
                return self.close_play();
            }
            if self.play_programs[q] == map::APP {
                clear_code(q);
            }
            self.play_tags[q] = 0;
            reset_data(q, Some(program));
            self.play_programs[q] = pipeline;
        }
        let seq = gpu_address_space::reserve_fence(&mut self.next_seqno).ok_or(OFFLINE)?;
        for (i, p) in push.chunks_exact(4).enumerate() {
            dram_w32_raw(
                map::PUSH + offset + 4 * i as u32,
                u32::from_le_bytes([p[0], p[1], p[2], p[3]]),
            );
        }
        // Poison the output before every frame. This also clears any earlier
        // caller's output on a switch, even if the next draw does nothing.
        let src = pa_to_va(map::SAMPLE + offset) as *mut u64;
        for i in 0..map::SIZE as usize / 8 {
            unsafe {
                src.add(i).write_volatile(0);
            }
        }
        dsb_sy();
        dram_w32(STAGE, 2);
        if !activate(self, map::NORMAL, private) {
            return self.stop_play();
        }
        dram_w32(STAGE, 3);
        self.comp_3d_static_ready = false;
        self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 1));
        self.rb_emit(0x31);
        self.rb_emit(pm4_pkt7(CP_WAIT_FOR_IDLE, 0));
        self.rb_emit(pm4_pkt7(CP_INDIRECT_BUFFER, 3));
        self.rb_emit(0xf2ca_0000);
        self.rb_emit(0);
        self.rb_emit(992 / 4);
        self.emit_fence_and_kick(seq);
        if !self.wait_fence_blocking(seq, 250, true) { return self.stop_play(); }
        dram_w32(STAGE, 4);
        if !self.poll_rb_idle_ms(100) || self.smmu_fsr() != 0 || !activate(self, private, map::NORMAL) {
            return self.stop_play();
        }
        dram_w32(STAGE, 5);
        let sample = dram_r32(map::SAMPLE + offset + 4 * (192 * 192 + 96));
        // A fragment's alpha is app content, not a service health check.
        if pipeline != map::APP && sample >> 24 != 255 {
            return self.stop_play();
        }
        let out = pa_to_va(dst.pa) as *mut u64;
        for i in 0..map::SIZE as usize / 8 {
            let rgba = unsafe { src.add(i).read_volatile() };
            let bgra = (rgba & 0xff00_ff00_ff00_ff00)
                | ((rgba & 0x00ff_0000_00ff_0000) >> 16)
                | ((rgba & 0x0000_00ff_0000_00ff) << 16);
            unsafe {
                out.add(i).write_volatile(bgra);
            }
        }
        dsb_sy();
        self.res[(handle - 1) as usize].last_fence = seq;
        dram_w32(COUNT + 8, sample);
        dram_w32(COUNT + 16, seq);
        dram_w32(COUNT + 20, pipeline);
        dram_w32(COUNT + 24, (private >> 48) as u32);
        dram_w32(COUNT + 28, client);
        dram_w32(COUNT + 32, self.play_tags[q]);
        dram_w32(COUNT, frames.saturating_add(1));
        dram_w32(STAGE, 6);
        Ok((seq, sample))
    }
}
