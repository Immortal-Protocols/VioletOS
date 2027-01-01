//! One foreground mesh lease on the serialized hardware queue. Compiler-signed
//! constants, commands and code are installed once. Only declared vertex,
//! uniform and texture spans accept per-frame updates from the owning client.
use super::*;
use gpu_flight::{Done, Flight, Phase, Step};
use gpu_play::{activate, clear_code, map, root, COUNT, PUBLIC, STAGE};
#[path = "gpu_mesh_layout.rs"]
mod layout;
use layout::{Layout, Lease, BASE, STRIDE};
// Isolated W4 trial. Extra code page extent for the sole signed foreground
// owner. Outside page tables, upload staging, client data, and legacy code.
const EXTENSION: u32 = 0xf33e_0000;
const _: () = assert!(EXTENSION >= LEGACY + 12*4096 && EXTENSION + 0x20000 <= map::LIMIT);
const PRIVATE: u32 = 0xf330_0000;
#[path="gpu_world_memory.rs"]
mod memory;
#[path="gpu_atlas.rs"]
mod atlas;
#[path = "gpu_direct.rs"]
pub(super) mod direct;
const _: () = assert!(OPEN_SURF_PA[0] % 4096 == direct::START && OPEN_SURF_PA[1] % 4096 == direct::START && OPEN_SURF_PA[2] % 4096 == direct::START);
/// The mesh's own table, then the leaves of the screen surfaces.
const SURFACES: u32 = memory::TABLE_BYTES;
const TABLES: u32 = SURFACES + direct::TABLE_BYTES;
const _: () = assert!(layout::MAX_WORLD == memory::SIZE);
fn cpu_address(pa:u32)->usize{
    // (A host has the whole address space behind pa_to_va.)
    #[cfg(test)]
    return pa_to_va(pa);
    #[cfg(not(test))]
    memory::cpu_address(pa).unwrap_or_else(|| pa_to_va(pa))
}
const _: () = assert!(
    PRIVATE >= map::code(7) + 0x20000
        && PRIVATE + TABLES <= map::LIMIT
        && map::DATA == BASE
        && STRIDE == map::STRIDE
);
const MESH: u32 = 6;
// The GPU service runs one IPC loop. Never expose the staging area to
// apps or the GPU. Verify the complete object before installing any byte.
const CAP: usize = 256 * 1024;
const STAGING: u32 = 0xf336_0000;
const _: () = assert!(PRIVATE + TABLES <= STAGING && STAGING + CAP as u32 <= map::LIMIT);
static mut PROGRESS: (u32, u32, usize) = (0, 0, 0);
const MESH_ROOT: u64 = (0x201u64 << 48) | PRIVATE as u64;
const RES_PRIVATE: u8 = 4;
#[path="gpu_mesh_signature.rs"]
mod signature;
include!("gpu_context.rs");
impl Context {
    fn backing(&self, addr:u32) -> (u32,u32) {
        if self.layout.is_world() {
            memory::backing(addr-BASE,self.layout.size,self.layout.out-BASE,self.target.start,self.target.len)
        } else {
            self.layout.backing(addr,self.target,self.lease,self.pa)
        }
    }
    fn loc(&self, addr: u32) -> u32 {self.backing(addr).0}
    fn pte(&self, i: usize) -> u64 {
        if i<1024 {return memory::table_descriptor(i,self.layout.size,PRIVATE);}
        if let Some(k) = i.checked_sub(SURFACES as usize / 8) {
            let n = direct::LEAVES * 512;
            return direct::page(OPEN_SURF_PA[k / n], self.top, k % n);
        }
        if (1024..1536).contains(&i) {
            if self.layout.is_world() && (1312..1344).contains(&i) {
                // 0xf1120000..0xf1140000. Privately tagged RX, no write access.
                return u64::from(EXTENSION) + ((i-1312) as u64)*4096 | 0xfc3;
            }
            return map::entry(self.q, map::PIPELINES, i);
        }

        let offset = (i - 1536) as u32 * 4096;
        if offset >= self.layout.size {
            return 0;
        }
        let va = BASE + offset;
        let readonly = self
            .layout
            .ib
            .iter()
            .any(|s| s.len > 0 && va < s.start + s.len && s.start < va + 4096);
        self.loc(va) as u64 | (3u64 << 53) | if readonly { 0xfc3 } else { 0xf43 }
    }
    fn pages(&self) -> bool {
        let table = pa_to_va(PRIVATE) as *mut u64;
        for i in 0..TABLES as usize / 8 {
            unsafe { table.add(i).write_volatile(self.pte(i)) }
        }
        dsb_sy();
        (0..TABLES as usize / 8).all(|i| unsafe { table.add(i).read_volatile() } == self.pte(i))
    }
    /// The next draw's picture goes to `surface` (1 to 3), or to the target
    /// (0): two words of the installed commands, and the one surface's pages.
    /// Only between draws.
    fn aim(&mut self, surface: u32) {
        if self.surface == surface {
            return;
        }
        let pa = (surface as usize).checked_sub(1).map(|n| OPEN_SURF_PA[n]);
        let to = pa.and_then(|pa| Some((pa, self.top?)));
        for (at, v) in direct::aim(self.store, self.layout.out, to) {
            unsafe { (cpu_address(self.loc(at)) as *mut u32).write_volatile(v) }
        }
        self.unlink();
        if let Some(pa) = pa {
            for (i, page) in direct::links(surface as usize - 1, pa) {
                let leaf = u64::from(PRIVATE + SURFACES + page * 4096) + 3;
                unsafe { (pa_to_va(PRIVATE) as *mut u64).add(i).write_volatile(leaf) }
            }
        }
        dsb_sy();
        self.surface = surface;
    }
    /// No surface can be reached through the private table.
    fn unlink(&self) {
        for (n, pa) in OPEN_SURF_PA.into_iter().enumerate() {
            for (i, _) in direct::links(n, pa) {
                unsafe { (pa_to_va(PRIVATE) as *mut u64).add(i).write_volatile(0) }
            }
        }
        dsb_sy();
    }
    fn wipe(&self) {
        zero_device_words(pa_to_va(self.target.start), self.target.len);
        if self.layout.is_world() {
            zero_device_words(cpu_address(memory::LOW), self.layout.size);
            zero_device_words(pa_to_va(EXTENSION),0x20000);
            dsb_sy();
        }
        for slot in 0..8 {
            if self.lease.slots & (1 << slot) != 0 {
                zero_device_words(pa_to_va(BASE + slot * STRIDE), STRIDE);
            }
        }
        if self.lease.pool != 0 {
            zero_device_words(pa_to_va(self.pa), self.lease.pool);
        }
        clear_code(self.q);
    }
}
/// The flight's CP counter at the kick and at the first sight of the fence,
/// and the clock rate at the kick.
#[cfg(fogona_gpu_rate_diag)]
type CpSample = Result<gpu_rate::Sample, gpu_rate::Error>;
#[cfg(fogona_gpu_rate_diag)]
static mut CP: (CpSample, CpSample, u32) = (Err(gpu_rate::Error::Duration), Err(gpu_rate::Error::Duration), 0);
impl Gpu {
    pub fn mesh_reserved(&self, client: u32) -> bool {
        self.mesh.owner == client
            || self
                .clients
                .iter()
                .position(|&c| c == client)
                .is_some_and(|q| {
                    self.mesh.lease.slots & (1 << q) != 0 || self.legacy_slots() & (1 << q) != 0
                })
    }
    pub(super) fn mesh_idle(&mut self) -> bool {
        self.ready
            && !self.is_wedged()
            && self.poll_rb_idle_ms(100)
            && self.smmu_fsr() == 0
            && root() == map::NORMAL
            && dram_r32(FENCE_TS_PA) >= self.next_seqno
    }
    pub fn mesh_chunk(
        &mut self,
        client: u32,
        handle: u32,
        off: u32,
        data: &[u8],
    ) -> Result<(), u32> {
        let dest = self.get_res(client, handle)?;
        if dest.kind != RES_TARGET
            || off >= CAP as u32
            || data.len() > CAP - off as usize
            || data.is_empty()
        {
            return Err(INVALID);
        }
        unsafe {
            if off != 0 && PROGRESS != (client, handle, off as usize) {
                return Err(DENIED);
            }
            if off & 7 != 0 || data.len() & 7 != 0 {
                return Err(INVALID);
            }
            copy_to_device(pa_to_va(STAGING + off), data);
            PROGRESS = (client, handle, off as usize + data.len());
        }
        Ok(())
    }
    pub fn mesh_open(&mut self, client: u32, handle: u32, header: &[u8], developer: Option<&[u8; 65]>) -> Result<bool, u32> {
        if header.len() != 16 {
            return Err(INVALID);
        }
        let len = layout::word(&header[8..]) as usize;
        unsafe {
            if len > CAP || PROGRESS != (client, handle, len) {
                return Err(DENIED);
            }
            PROGRESS = (0, 0, 0);
            let ptr = pa_to_va(STAGING) as *const u8;
            let result = self.mesh_install(client, handle, core::slice::from_raw_parts(ptr, len), developer);
            zero_device_words(pa_to_va(STAGING), len as u32);
            result
        }
    }
    fn mesh_install(&mut self, client: u32, handle: u32, data: &[u8], developer: Option<&[u8; 65]>) -> Result<bool, u32> {
        let dst = self.get_res(client, handle)?;
        if self.mesh.owner != 0 {
            return Err(BUSY);
        }
        if dst.kind != RES_TARGET || dst.has_depth != 0 || data.len() < 144 || data.len() > CAP {
            return Err(INVALID);
        }
        let q = self
            .clients
            .iter()
            .position(|&c| c == client && client != 0)
            .ok_or(DENIED)?;
        if self.play_programs[q] != 0 {
            return Err(BUSY);
        }
        let Some((payload, local)) = gpu_play::authenticate(&PUBLIC, developer, |key| signature::verified(data, key)) else {
            dram_w32(COUNT + 36, dram_r32(COUNT + 36).saturating_add(1));
            return Err(DENIED);
        };
        self.mesh_place(client, handle, dst, q, payload)?;
        Ok(local)
    }
    /// A program of any size, for a test that has no key to sign it with.
    #[cfg(test)]
    pub(super) fn mesh_unsigned(&mut self, client: u32, handle: u32, payload: &[u8]) -> Result<(), u32> {
        let q = self.clients.iter().position(|&c| c == client).ok_or(DENIED)?;
        self.mesh_place(client, handle, self.get_res(client, handle)?, q, payload)
    }
    fn mesh_place(&mut self, client: u32, handle: u32, dst: ResSlot, q: usize, payload: &[u8]) -> Result<(), u32> {
        let (layout, words) =
            Layout::decode(payload, dst.w_or_usage as u32, dst.h as u32).ok_or(INVALID)?;
        if !self.mesh_idle() || !loader_root_verified() {
            return Err(BUSY);
        }
        // Keep all memory out of the normal address space when possible. Other
        // active renderers are excluded from the lease until their last close.
        if dst.pitch() != layout.pitch
            || dst.size != (dst.pitch() * dst.h as u32 + 4095) & !4095
            || dst.pa % 4096 != 0
        {
            return Err(INVALID);
        }
        let needed = layout.size.checked_sub(dst.size).ok_or(INVALID)?;
        let lease = if layout.is_world() {
            // A verified foreground owner uses the two dedicated extents.
            // Keep legacy scratch slots and the normal GEM allocator untouched.
            Lease {slots:0,pool:0,borrowed:0}
        } else {
            let live = self.unavailable_slots();
            let spare = live.iter().filter(|&&c| c == 0).count() as u32 * STRIDE;
            Lease::plan(needed, &live, needed.saturating_sub(spare)).ok_or(BUSY)?
        };
        let (hidden, pa) = if lease.pool > 0 {
            self.alloc_res(
                client,
                lease.pool,
                ResSlot {
                    kind: RES_PRIVATE,
                    ..ResSlot::EMPTY
                },
            )?
        } else {
            (0, 0)
        };
        let mut m = Context {
            owner: client,
            handle,
            hidden,
            q,
            pa,
            target: layout::Span {
                start: dst.pa,
                len: dst.size,
            },
            lease,
            layout,
            atlas:atlas::Atlas::EMPTY,
            store: 0,
            top: direct::top(dst.h as u32),
            surface: 0,
            lost: false,
        };
        self.mesh = m;
        m.wipe();
        if !m.pages() {
            self.ready = false;
            return Err(OFFLINE);
        }
        for pair in words.chunks_exact(8) {
            let addr = layout::word(pair);
            let dst = if (0xf112_0000..0xf114_0000).contains(&addr) {
                EXTENSION + (addr-0xf112_0000)
            } else if addr < BASE {
                map::code(q) + (addr - 0xf110_0000)
            } else {
                m.loc(addr)
            };
            unsafe { (cpu_address(dst) as *mut u32).write_volatile(layout::word(&pair[4..])); }
        }
        dsb_sy();
        m.store = direct::store(words, layout.out, layout.pitch, dst.w_or_usage as u32, dst.h as u32).unwrap_or(0);
        self.mesh = m;
        dram_w32(COUNT + 40, dram_r32(COUNT + 40).saturating_add(1));
        Ok(())
    }
    pub fn mesh_write(
        &mut self,
        client: u32,
        handle: u32,
        mut va: u32,
        mut bytes: &[u8],
    ) -> Result<(), u32> {
        let m = &mut self.mesh;
        if !self.ready || !m.owns(client,handle) {
            return Err(DENIED);
        }
        if !m.stage(va,bytes) {return Err(INVALID);}
        while !bytes.is_empty() {
            let (pa, avail) = m.backing(va);
            let n = bytes.len().min(avail as usize);
            copy_to_device(cpu_address(pa), &bytes[..n]);
            va += n as u32;
            bytes = &bytes[n..];
        }
        Ok(())
    }
    pub(super) fn mesh_close(&mut self) -> Result<(), u32> {
        if !self.mesh_idle() {
            return Err(BUSY);
        }
        let m = self.mesh;
        zero_device_words(pa_to_va(PRIVATE), TABLES);
        m.wipe();
        if m.hidden != 0 {
            self.res[(m.hidden - 1) as usize] = ResSlot::EMPTY;
            self.pool_used = self.pool_used.saturating_sub(m.lease.pool);
        }
        self.legacy_map = 0;
        self.mesh.release_after_wipe();
        Ok(())
    }
    /// Start a draw and return at the kick, with its fence. From here until
    /// `flight_step` retires or fails it, the GPU owns everything it uses.
    pub fn mesh_submit(&mut self, client: u32, handle: u32) -> Result<u32, u32> {
        self.mesh_submit_to(client, handle, 0).map(|r| r.0)
    }
    /// The same, with the picture put straight into screen surface 1 to 3 if
    /// the program allows it (true), else into the client's target.
    pub fn mesh_submit_to(&mut self, client: u32, handle: u32, surface: u32) -> Result<(u32, bool), u32> {
        let started = unsafe { ticks() };
        if self.flight.is_some() {
            return Err(BUSY);
        }
        if surface as usize > OPEN_SURF_PA.len() {
            return Err(INVALID);
        }
        let m = self.mesh;
        if !m.owns(client,handle) {
            return Err(DENIED);
        }
        self.get_res(client, handle)?;
        if !self.mesh_idle() {
            return Err(BUSY);
        }
        let first=m.first_command().ok_or(INVALID)?;
        // Without the timer nothing would end a draw whose interrupt is lost.
        if !self.flight_timer_live() {
            return Err(OFFLINE);
        }
        let seq = gpu_address_space::reserve_fence(&mut self.next_seqno).ok_or(OFFLINE)?;
        let direct = surface != 0 && m.store != 0;
        if direct {
            self.mesh.aim(surface);
        }
        #[cfg(fogona_gpu_rate_diag)]
        rate_diag::begin(seq);
        dram_w32(STAGE, 2);
        if !activate(self, map::NORMAL, MESH_ROOT) {
            #[cfg(fogona_gpu_rate_diag)]
            rate_diag::abort(seq);
            let _ = self.stop_play();
            return Err(OFFLINE);
        }
        dram_w32(STAGE, 3);
        self.comp_3d_static_ready = false;
        self.rb_emit(pm4_pkt7(CP_EVENT_WRITE, 1));
        self.rb_emit(0x31);
        self.rb_emit(pm4_pkt7(CP_WAIT_FOR_IDLE, 0));
        #[cfg(gpu_fault_test)]
        self.inject_first();
        for s in &m.layout.ib[first..] {
            if s.len == 0 {
                break;
            }
            self.rb_emit(pm4_pkt7(CP_INDIRECT_BUFFER, 3));
            self.rb_emit(s.start);
            self.rb_emit(0);
            self.rb_emit(s.len / 4);
        }
        #[cfg(gpu_fault_test)]
        self.inject_last();
        self.emit_fence_and_kick(seq);
        #[cfg(gpu_fault_test)]
        self.inject_exit();
        // Nothing may wait between the kick and this record.
        let kicked = unsafe { ticks() };
        self.last = None;
        self.flight = Some(Flight {
            client,
            handle,
            seq,
            generation: self.lifetime_generation(),
            started,
            kicked,
            fence_seen: kicked,
            phase: Phase::Fence,
            wakes: 0,
            irq_wakes: 0,
            timer_wakes: 0,
        });
        #[cfg(fogona_gpu_rate_diag)]
        unsafe {
            CP = (
                // Never turn an already-complete draw into an idle-clock sample.
                if dram_r32(FENCE_TS_PA)==seq {Err(gpu_rate::Error::Duration)} else {rate_diag::sample()},
                Err(gpu_rate::Error::Duration),
                ticks_per_ms,
            );
        }
        // The first look arms the timer. It may already find the draw done,
        // or fail it; only a failure is the caller's to know now.
        self.flight_step(0);
        if self.flight.is_none() && self.last.is_none() {
            return Err(OFFLINE);
        }
        Ok((seq, direct))
    }
    /// Look at the hardware once and move the draw in flight on. Called on
    /// every wake: a badge proves nothing (the thermal gate shares the
    /// timer's), and a caller may come before the interrupt.
    pub fn flight_step(&mut self, badge: u32) {
        // Taken before anything that can wait: retiring syncs the TLB, and no
        // wait may use up the timer or interrupt of a recorded flight.
        let Some(mut f) = self.flight.take() else { return };
        f.woke(badge);
        // The clock first. If the hardware is then not done, it was not done
        // at this time either, however long the reads were held up.
        let (now, tpm) = unsafe { (ticks(), ticks_per_ms) };
        let seen = self.flight_seen(f.seq);
        #[cfg(fogona_gpu_rate_diag)]
        let before = f.phase;
        let step = f.step(now, tpm, seen);
        #[cfg(gpu_fault_test)]
        self.inject_exit_later(now.wrapping_sub(f.kicked), tpm);
        #[cfg(gpu_fault_test)]
        let step = match (step, self.inject_cut(now.wrapping_sub(f.kicked), tpm)) {
            (_, Some(0)) => Step::Fail,
            (Step::Wait(t), Some(left)) => Step::Wait(t.min(left)),
            (step, _) => step,
        };
        #[cfg(fogona_gpu_rate_diag)]
        if f.phase != before {
            unsafe { CP.1 = rate_diag::sample(); }
        }
        let retired = match step {
            Step::Wait(t) => {
                if self.flight_timer(t) {
                    self.flight = Some(f);
                    return;
                }
                false
            }
            Step::Retire => self.mesh_retire(&f, tpm),
            Step::Fail => false,
        };
        if !retired {
            #[cfg(fogona_gpu_rate_diag)]
            rate_diag::abort(f.seq);
            let serving = core::mem::replace(&mut self.recovery.serving, f.client);
            let _ = self.stop_play();
            self.recovery.serving = serving;
        }
        self.flight_timer(0);
        self.flight_signal();
    }
    /// The GPU may still be drawing into a surface, and did not say that it
    /// stopped (gpu_recover.rs `halt`). Take the surface's pages from it: what
    /// it still writes then faults. This waits until the cached translations
    /// are gone. It may fail all the same. So the runtime does not use the
    /// surface again before a later draw has ended (flip.rs `lose`).
    pub(super) fn mesh_cut(&mut self) {
        if self.mesh.surface != 0 || root() == MESH_ROOT {
            self.mesh.unlink();
            let _ = gpu_play::forget(self, MESH_ROOT);
        }
    }
    /// Clear in-memory upload progress after a service fault, and wipe stale
    /// private SMMU tables and upload staging only once GPU quiescence and
    /// recovery are proven.
    pub(super) fn clear_private_state(&mut self, recovered: bool) {
        unsafe { PROGRESS = (0, 0, 0); }
        if !recovered {
            return;
        }
        zero_device_words(pa_to_va(PRIVATE), TABLES);
        zero_device_words(pa_to_va(LEGACY), 12 * 4096);
        zero_device_words(pa_to_va(map::ROOT), (map::QUEUES * map::WORDS * 8) as u32);
        zero_device_words(pa_to_va(STAGING), CAP as u32);
        dsb_sy();
    }
    fn mesh_retire(&mut self, f: &Flight, tpm: u32) -> bool {
        dram_w32(STAGE, 4);
        if !activate(self, MESH_ROOT, map::NORMAL) {
            return false;
        }
        #[cfg(fogona_gpu_rate_diag)]
        unsafe { rate_diag::finish(f.seq, CP.0, CP.1, CP.2); }
        self.mesh.completed();
        dram_w32(STAGE, 5);
        let dst = self.res[(f.handle - 1) as usize];
        let w = dst.w_or_usage as u32;
        // vkCmdCopyImageToBuffer wrote the target through its private mapping.
        // The fence completed before switching to the presentation address space.
        dsb_sy();
        // (A surface is not mapped here: the runtime reads the pixel of a
        // picture that went there itself.)
        let direct = self.mesh.surface != 0;
        self.mesh.aim(0);
        let m = &self.mesh;
        let sample = if direct { 0 } else { dram_r32(m.loc(m.layout.out + dst.pitch() * (dst.h as u32 / 2) + 4 * (w / 2))) };
        for (i, v) in [
            (8, sample),
            (16, f.seq),
            (20, MESH),
            (24, (MESH_ROOT >> 48) as u32),
            (28, f.client),
            (32, m.layout.tag),
        ] {
            dram_w32(COUNT + i, v);
        }
        self.res[(f.handle - 1) as usize].last_fence = f.seq;
        dram_w32(COUNT, dram_r32(COUNT).saturating_add(1));
        dram_w32(STAGE, 6);
        let end = unsafe { ticks() };
        self.last = Some(Done {
            client: f.client,
            seq: f.seq,
            sample,
            gpu_us: gpu_flight::us(f.fence_seen.wrapping_sub(f.kicked), tpm),
            retire_us: gpu_flight::us(end.wrapping_sub(f.fence_seen), tpm),
        });
        // Seen by the interrupt, or by a call that came first: that is when it
        // ended. By the lost-interrupt look alone it ended some time before.
        #[cfg(fogona_gpu_governor)]
        self.governor_worked(f.client, f.fence_seen.wrapping_sub(f.kicked), tpm, f.irq_wakes != 0 || f.timer_wakes == 0);
        #[cfg(fogona_gpu_rate_diag)]
        gpu_meter::flight(end.wrapping_sub(f.started), f.fence_seen.wrapping_sub(f.kicked), [f.wakes, f.irq_wakes, f.timer_wakes]);
        true
    }
    /// The same draw, answered at retirement. Sleeps on the notification, not
    /// the endpoint: a receive there would delete the caller's reply.
    pub fn mesh_draw_sync(&mut self, client: u32, handle: u32) -> Result<(u32, u32), u32> {
        let seq = self.mesh_submit(client, handle)?;
        while self.flight.is_some() {
            let badge = self.flight_wait();
            self.flight_step(badge);
        }
        self.mesh_poll(client, seq).map(|d| (seq, d.sample)).map_err(|_| OFFLINE)
    }
    /// Never waits, and does not look at the hardware: the service loop has.
    pub fn mesh_poll(&self, client: u32, seq: u32) -> Result<Done, u32> {
        if self.flight.is_some_and(|f| f.client == client && f.seq == seq) {
            return Err(BUSY);
        }
        self.last.filter(|d| d.client == client && d.seq == seq).ok_or(INVALID)
    }
}

// Legacy geometry uses the same idle scratch pages. Its ordinary render
// target stays in the presentation pool. The loader never maps scratch.
// Install this separate root only for a validated, synchronous 3D pass.
const LEGACY: u32 = 0xf33b_0000;
const LEGACY_ROOT: u64 = (0x202u64 << 48) | LEGACY as u64;
const _: () = assert!(LEGACY >= STAGING + CAP as u32 && LEGACY + 12 * 4096 <= map::LIMIT);
impl Gpu {
    fn legacy_slots(&self) -> u32 {
        let mut used = 0;
        for r in self
            .res
            .iter()
            .filter(|r| r.in_use() && r.pa >= BASE && r.pa < map::SEEDS)
        {
            used |= layout::slot_mask(r.pa, r.size);
        }
        used
    }
    fn unavailable_slots(&self) -> [u32; 8] {
        let mut live = self.play_programs;
        let used = self.legacy_slots() | self.mesh.lease.slots;
        for (i, id) in live.iter_mut().enumerate() {
            if used & (1 << i) != 0 {
                *id = u32::MAX;
            }
        }
        live
    }
    pub(super) fn legacy_space(&self, size: u32) -> Option<u32> {
        let occupied = self
            .res
            .iter()
            .filter(|r| r.in_use())
            .map(|r| r.pa..r.pa + r.size);
        let private = self
            .play_programs
            .iter()
            .enumerate()
            .filter_map(|(i, &id)| {
                let start = BASE + i as u32 * STRIDE;
                (id != 0 || self.mesh.lease.slots & (1 << i) != 0).then_some(start..start + STRIDE)
            });
        gpu_pool::find_space(BASE..map::SEEDS, size, true, occupied.chain(private))
    }
    pub(super) fn enter_legacy(&mut self, client: u32) -> Result<bool, u32> {
        if !self
            .res
            .iter()
            .any(|r| r.owner == client && r.in_use() && r.pa < GEM_POOL_PA)
        {
            return Ok(false);
        }
        if self.next_seqno == u32::MAX || !self.mesh_idle() {
            return Err(BUSY);
        }
        if self.legacy_map != client {
            self.legacy_map = 0;
            zero_device_words(pa_to_va(LEGACY), 12 * 4096);
            let table = pa_to_va(LEGACY) as *mut u64;
            let set = |i: usize, v: u64| unsafe { table.add(i).write_volatile(v) };
            // Fixed service code, ring, fence and generated, read-only draw list.
            set(3, LEGACY as u64 + 4099);
            set(904, 0xf100_3003);
            set(911, 0xf1e0_0000 | (3u64 << 53) | 0xfc1);
            for i in 0..10 {
                set(918 + i, LEGACY as u64 + ((i + 2) * 4096) as u64 + 3);
            }
            for r in self
                .res
                .iter()
                .filter(|r| r.owner == client && matches!(r.kind, RES_BUF | RES_TEX | RES_TARGET))
            {
                if r.pa < BASE
                    || r.pa >= GEM_POOL_END
                    || r.size > GEM_POOL_END - r.pa
                    || (r.pa | r.size) & 4095 != 0
                    || (r.pa < GEM_POOL_PA && r.pa + r.size > map::SEEDS)
                {
                    return Err(INVALID);
                }
                let flags = if r.kind == RES_TARGET { 0xf43 } else { 0xfc3 };
                for a in (r.pa..r.pa + r.size).step_by(4096) {
                    set(
                        1024 + ((a - BASE) >> 12) as usize,
                        a as u64 | (3u64 << 53) | flags,
                    );
                }
            }
            dsb_sy();
            self.legacy_map = client;
        }
        if !activate(self, map::NORMAL, LEGACY_ROOT) {
            let _ = self.stop_play();
            return Err(OFFLINE);
        }
        Ok(true)
    }
    /// Whether `root` is one that this service gives the GPU for a job.
    pub(super) fn private_root(&self, root: u64) -> bool {
        root == MESH_ROOT || root == LEGACY_ROOT || (0..map::QUEUES).any(|q| root == map::private(q))
    }
    pub(super) fn leave_legacy(&mut self) -> bool {
        self.poll_rb_idle_ms(100) && self.smmu_fsr() == 0 && activate(self, LEGACY_ROOT, map::NORMAL)
    }
}

// Development-only observations of the existing draw. No selector, clock,
// voltage, command-stream, mapping or fence-policy writes are added.
#[cfg(fogona_gpu_rate_diag)]
mod rate_diag {
    use super::{gpu_rate as d, dram_w32, dram_w32_raw, dsb_sy, mmio_r32, ticks, ticks_per_ms, HANDOFF_PA};
    static mut SERIAL:u32=0;
    static mut VALID:u32=0;
    static mut REJECTED:u32=0;
    pub(super) fn sample()->Result<d::Sample,d::Error>{d::sample(mmio_r32,||unsafe{ticks()})}
    fn publish(fence:u32,result:Result<d::Rate,d::Error>){
        let (status,cycles,ticks,khz)=match result{Ok(r)=>{unsafe{VALID=VALID.saturating_add(1)};(1,r.cycles,r.ticks,r.khz)},Err(e)=>{if e!=d::Error::Pending{unsafe{REJECTED=REJECTED.saturating_add(1)}};(e as u32,0,0,0)}};
        let base=HANDOFF_PA+d::OFFSET;
        let serial=unsafe{SERIAL=SERIAL.wrapping_add(2).max(2);SERIAL};
        // Seqlock in the already-shared RO diagnostic handoff page. Invalidate
        // pending/failed samples, never leave an old rate marked current.
        dram_w32(base,serial|1);
        let words=[d::MAGIC,status,fence,cycles as u32,(cycles>>32)as u32,ticks,unsafe{ticks_per_ms},khz,unsafe{VALID},unsafe{REJECTED},0];
        for (i,v) in words.iter().enumerate(){dram_w32_raw(base+(i as u32+1)*4,*v)}
        dsb_sy();dram_w32(base,serial);
    }
    pub(super) fn begin(fence:u32){publish(fence,Err(d::Error::Pending))}
    pub(super) fn abort(fence:u32){publish(fence,Err(d::Error::Draw))}
    pub(super) fn finish(fence:u32,a:Result<d::Sample,d::Error>,b:Result<d::Sample,d::Error>,tpm:u32){
        let result=if tpm!=unsafe{ticks_per_ms}{Err(d::Error::Timer)}else{a.and_then(|a|b.and_then(|b|d::rate(a,b,tpm)))};
        publish(fence,result)
    }
    const _:()=assert!(d::OFFSET>=256+44 && d::OFFSET+d::WORDS as u32*4<=4096);
}
