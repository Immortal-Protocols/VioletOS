//! The Display process: the system compositor and the trusted system UI
//! (system/compositor/README.md) over the real framebuffer. It alone maps
//! scanout. Built-in apps draw into private 240x400 surfaces and the Open
//! Runtime into a 720x1600 one, both mapped here read-only; a present names
//! the rows that changed, and only the rows that are the client's are
//! composed. The band, the lock screen, the passcode pad and the prompts are
//! drawn here, and touches are read here first. The requests themselves are
//! system/compositor/server.rs; this file is the board under it.
use crate::protocol::*;
#[path = "../../system/compositor/blit.rs"]
mod blit;
#[path = "../../system/compositor/display.rs"]
mod display;
#[path = "../../system/compositor/planes.rs"]
mod planes;
#[path = "../../system/compositor/scene.rs"]
mod scene;
#[path = "../../system/compositor/server.rs"]
mod server;
#[path = "../../system/compositor/trusted.rs"]
mod trusted;
#[path = "../../system/compositor/ui.rs"]
mod ui;
/// The Moto G Play 2024's beam (the DSI timing engine's line counter).
#[cfg(fogona_beam)]
#[path = "../../targets/moto-g-play-2024/intf_beam.rs"]
mod intf_beam;
/// Which rows of the Moto G Play 2024's cached scanout Display's cache may hold.
#[cfg(fogona_board)]
#[path = "../../targets/moto-g-play-2024/scanout_cache.rs"]
mod scanout_cache;
use display::{Hardware, CLASSIC_W, PIXELS, TAIL_WORDS};
use scene::{Rect, W};

/// Scanout (cached), each built-in app's surface, the Open Runtime's two
/// surfaces (read-only), Touch's interrupt ring (handset, read-only) and the
/// page shared with Storage for the key block, where the supervisor maps them.
/// The Moto G Play 2024 maps scanout cached too (fogona_supervisor.h
/// FOGONA_CACHED_SCANOUT: the build gives `fogona_cached_scanout`); it was
/// Device memory, where every store waited for the bus (about 230 MB/s).
const SCANOUT: usize = 0x0800_0000;
const SURFACES: usize = 0x0600_0000;
const SURFACE_STEP: usize = 0x10_0000;
const OPEN_SURFACE: [usize; 2] = [0x0a20_0000, 0x0aa0_0000];
const RING: usize = 0x0980_7000;
const KEY_WINDOW: usize = 0x0981_0000;
/// Handset: Display's status page, which USB Diagnostics reads
/// (`moto-package display-status`), and the display engine's registers:
/// DISP_OVL0 (0x1400b000; writable only in a `display_overlay` build on
/// the AArch64 handset, and only once the M4U confines it: `M4U_RECORD`)
/// and SMI larb0 (0x14003000, read-only), the display's port to memory.
const STATUS: usize = 0x0981_1000;
const OVL: usize = 0x0982_0000;
const LARB0: usize = 0x0982_1000;
/// The M4U (0x10205000, read-only): the IOMMU on larb0's way to memory,
/// which the supervisor programs (system/supervisor/m4u.rs).
const M4U: usize = 0x0982_2000;
/// Handset: MIPI DSI0 (0x14014000), for panel backlight DCS 0x51 (WRDISBV)
/// during video-mode VFP blanking (`DSI_VM_CMD_CON`).
const DSI0: usize = 0x0982_3000;
/// Moto G Play 2024: the display engine's DSI timing engine (MDSS INTF_1's
/// page, 0x05e6b000), read-only, for the beam (intf_beam.rs).
#[cfg(fogona_beam)]
const INTF: usize = 0x0982_4000;
const DSI_START: usize = 0x000;
const DSI_VM_CMD_CON: usize = 0x130;
const DSI_VM_CMD_DATA0: usize = 0x134;
const DSI_VM_CMD_START: u32 = 1 << 16;
/// Motorola ellis (`djn_nt36525b_a`) factory max-brightness cap from DTBO.
const PANEL_MAX_BRIGHTNESS: u32 = 0x666;
/// The supervisor's record of the M4U, read-only (supervisor.c `m4u_state`):
/// PT_BASE, the protect page, the display ports translated, then the faults
/// since boot.
const M4U_RECORD: usize = 0x0981_2000;
/// Where scanout and the Open Runtime's surfaces are (supervisor.c): 8 MiB
/// each, one after the other.
const SCANOUT_PA: u32 = 0x7945_0000;
const OPEN_SURFACE_PA: [u32; 2] = [0xc600_0000, 0xc680_0000];
const OPEN_SURFACES_BYTES: u32 = 0x0100_0000;
/// The status page: "VDS1" (written last), then what `publish` says.
const STATUS_MAGIC: u32 = 0x3153_4456;
const PUBLISH_NS: u64 = 100_000_000;
/// Capability slots (supervisor.c, Display's block in `wire` and the
/// handset's touch wiring): Touch's endpoint, Storage's, this process's own
/// VSpace (to clean scanout on AArch32), and the Open Runtime's notification
/// (to wake it for a touch on its rows, handset).
const SLOT_TOUCH: u32 = 4;
const SLOT_STORAGE: u32 = 5;
const SLOT_VSPACE: u32 = 6;
const SLOT_OPEN_WAKE: u32 = 7;
/// Handset: the display engine's end-of-frame interrupt (DISP_OVL0's, GIC
/// 249), for putting a surface on the hardware layer between frames.
const SLOT_FRAME_IRQ: u32 = 8;
/// Optional isolated GPU service endpoint (Fogona --gpu-firmware, supervisor.c DISPLAY_SLOT_GPU).
const SLOT_GPU: u32 = 9;
/// What wakes this thread besides a request, on the notification the
/// supervisor binds to it: its timekeeper deadline, Touch's signal that a
/// report is in the ring, and the end of the display engine's frame (handset).
const TOUCH_SIGNAL: u32 = 1 << 26;
const FRAME_SIGNAL: u32 = 1 << 25;
/// DISP_OVL0's interrupt enable and status: bit 1, a frame completed.
const OVL_INTEN: usize = 0x004;
const OVL_INTSTA: usize = 0x008;
const OVL_FRAME_DONE: u32 = 1 << 1;

extern "C" {
    fn vspace_clean(cap: u32, start: usize, end: usize) -> i32;
    /// The supervisor's timekeeper (runtime/transport.c): whether it serves
    /// this process, and a signal `ms` from now on the bound notification.
    fn timekeeper_live() -> u32;
    fn timekeeper_arm_ms(ms: u32);
    fn worker_signal(cap: u32);
    fn irq_ack(cap: u32) -> i32;
}

mod font {
    include!(env!("VIOLET_GLYPHS_RS"));
    pub fn tables() -> (&'static [u8], &'static [[u8; 5]]) {
        (ALPHABET, GLYPHS)
    }
}

/// Touch's ring (services/touch/events.c): word 1 is "LIVE" once its
/// interrupt runs, word 2 counts reports; from word 4, four words a report.
const RING_LIVE: u32 = 0x4556_494c;
const RING_CAP: u32 = 64;

struct Board {
    /// Reports of the ring read so far (None: not looked at yet).
    read: Option<u32>,
    /// DISP_OVL0 as the bootloader left it, and the layer the Open
    /// Runtime's surface may use (planes.rs), in a `display_overlay` build
    /// where the engine is as expected; None: its rows are copied.
    engine: Option<(planes::Engine, usize)>,
    layer: Option<Rect>,
    /// The layers `probe` found left on over the Open Runtime's surface and
    /// turned off (a mask, for the status page).
    reclaimed: u32,
    /// The end-of-frame interrupt: asked for now; delivered and not yet
    /// acknowledged (the kernel holds it masked); how many came, and how many
    /// without a completed frame in OVL0's status.
    frame_wanted: bool,
    frame_masked: bool,
    frame_irqs: u32,
    frame_strays: u32,
    /// The M4U's fault registers (FAULT_ST1, FAULT_VA, FAULT_PA, INT_ID)
    /// before and after `probe` had a transparent pixel read an address
    /// outside its table, and that address.
    confined: [u32; 9],
    /// DISP_OVL0 is this process's to write: the supervisor says the M4U
    /// confines the display engine and larb0's display ports read so
    /// (planes::confined). Otherwise it is mapped read-only and never written.
    writable: bool,
    /// The status page: when it was written last, and how often.
    published_ns: u64,
    sequence: u32,
    /// Optional GPU BLIT_2D offload state (0 = unprobed, 1 = active, 2 = unavailable).
    gpu_state: u8,
    /// Whether Open surface 0/1 was written directly to DRAM by GPU DMA.
    gpu_dma: [bool; 2],
    /// Moto G Play 2024: the rows of cached scanout Display touched since
    /// its cache was last swept over them (scanout_cache.rs).
    #[cfg(fogona_board)]
    touched: scanout_cache::Touched,
}

/// Clean (and with `invalidate`, also invalidate) the data cache over
/// [a, end) by address, then wait for it. EL0 may (the kernel sets
/// SCTLR_EL1.UCI, CONFIG_AARCH64_USER_CACHE_ENABLE), on a read-only mapping
/// too: neither throws data away.
#[cfg(target_arch = "aarch64")]
unsafe fn dcache(mut a: usize, end: usize, invalidate: bool) {
    let ctr: u64;
    core::arch::asm!("mrs {0}, ctr_el0", out(reg) ctr);
    let line = 4usize << ((ctr >> 16) & 0xf);
    a &= !(line - 1);
    if invalidate {
        while a < end {
            core::arch::asm!("dc civac, {0}", in(reg) a);
            a += line;
        }
    } else {
        while a < end {
            core::arch::asm!("dc cvac, {0}", in(reg) a);
            a += line;
        }
    }
    core::arch::asm!("dsb sy");
}

/// The counter's time in ns (as `server::Board::now_ns`).
fn clock_ns() -> u64 {
    let (count, freq) = counter();
    (count / freq) * 1_000_000_000 + (count % freq) * 1_000_000_000 / freq
}

#[cfg(fogona_beam)]
fn intf(off: usize) -> u32 {
    unsafe { ((INTF + intf_beam::INTF_IN_PAGE + off) as *const u32).read_volatile() }
}

/// Moto G Play 2024: the beam (believed once it checked out), in static
/// memory rather than on Display's two pages of stack (Display is one thread).
#[cfg(fogona_beam)]
static mut SCAN: intf_beam::Scanner = intf_beam::Scanner::new();

#[cfg(fogona_beam)]
fn scan() -> &'static mut intf_beam::Scanner {
    unsafe { &mut *core::ptr::addr_of_mut!(SCAN) }
}

fn ovl(reg: usize) -> u32 {
    if cfg!(moto_board) {
        unsafe { ((OVL + reg) as *const u32).read_volatile() }
    } else {
        0
    }
}

impl Board {
    /// The engine, read once at start; a layer for the Open Runtime only in
    /// a `display_overlay` build on the AArch64 handset.
    /// A layer an earlier Display left on over the Open Runtime's surface (the
    /// supervisor restarts every process and leaves the engine as it was) is
    /// turned off first, before anything is drawn: it would show the surface
    /// over the lock screen and the prompts.
    fn probe(&mut self) {
        if !cfg!(moto_board) {
            return;
        }
        // Start at 100% brightness on boot (DCS 0x51 = 0x666).
        self.set_brightness(100);
        let mut e = planes::Engine::read(&mut |r| ovl(r));
        if cfg!(all(display_overlay, target_arch = "aarch64")) {
            let record = |i: usize| unsafe { ((M4U_RECORD + 4 * i) as *const u32).read_volatile() };
            let larb = |n: usize| unsafe { ((LARB0 + 0x380 + 4 * n) as *const u32).read_volatile() };
            self.writable = planes::confined([record(0), record(1), record(2)], [larb(0), larb(1), larb(2), larb(3)]);
            // Not confined: DISP_OVL0 is read-only here, and the rows are copied.
            if !self.writable {
                return;
            }
            let (after, writes) = e.reclaim(OPEN_SURFACE_PA[0], OPEN_SURFACES_BYTES);
            self.reclaimed = e.left_on(OPEN_SURFACE_PA[0], OPEN_SURFACES_BYTES);
            for &(reg, value) in writes.iter() {
                unsafe { ((OVL + reg) as *mut u32).write_volatile(value) };
            }
            #[cfg(target_arch = "aarch64")]
            unsafe {
                core::arch::asm!("dsb sy");
            }
            e = after;
            self.engine = e.free_layer(SCANOUT_PA, W, scene::H).map(|n| (e, n));
            unsafe {
                // The end-of-frame interrupt only when asked for (want_frame_done).
                ((OVL + OVL_INTEN) as *mut u32).write_volatile(0);
                ((OVL + OVL_INTSTA) as *mut u32).write_volatile(0);
            }
            if let Some((e, n)) = self.engine {
                self.probe_confinement(&e, n);
            }
        }
    }

    /// Have the free layer read one transparent pixel at PROBE_ADDRESS, the
    /// first page of the kernel's memory, for two of the panel's frames: with
    /// the M4U confining the display (supervisor.c display_iommu) that is a
    /// translation fault and the pixel comes from its zeroed page; without,
    /// it is read. The M4U's fault registers before and after go on the
    /// status page.
    fn probe_confinement(&mut self, e: &planes::Engine, n: usize) {
        const PROBE_ADDRESS: u32 = 0x4000_0000;
        let m4u = |r: usize| unsafe { ((M4U + r) as *const u32).read_volatile() };
        let faults = |c: &mut [u32]| {
            for (i, r) in [0x134, 0x13c, 0x140, 0x150].into_iter().enumerate() {
                c[i] = m4u(r);
            }
        };
        let mut c = [0u32; 9];
        faults(&mut c[..4]);
        let write = |p: planes::Program| {
            for &(reg, value) in p.iter() {
                unsafe { ((OVL + reg) as *mut u32).write_volatile(value) };
            }
            #[cfg(target_arch = "aarch64")]
            unsafe {
                core::arch::asm!("dsb sy");
            }
        };
        write(e.probe(n, PROBE_ADDRESS, ovl(planes::ovl::SRC_CON)));
        let (start, freq) = counter();
        while counter().0.wrapping_sub(start) < freq / 25 {}
        write(e.program(n, None, 0, ovl(planes::ovl::SRC_CON)));
        faults(&mut c[4..8]);
        c[8] = PROBE_ADDRESS;
        self.confined = c;
    }

    /// The status page for USB Diagnostics, at most every PUBLISH_NS:
    /// the frame budget record, the layer, and the display engine's
    /// registers as they read now.
    fn publish(&mut self, d: &server::Display, now: u64) {
        if !cfg!(moto_board) || (self.published_ns != 0 && now.wrapping_sub(self.published_ns) < PUBLISH_NS) {
            return;
        }
        self.published_ns = now;
        self.sequence = self.sequence.wrapping_add(1);
        let page = STATUS as *mut u32;
        let put = |i: usize, v: u32| unsafe { page.add(i).write_volatile(v) };
        put(0, 0);
        put(1, self.sequence);
        let n = self.engine.map_or(0, |(_, n)| n as u32);
        put(
            2,
            cfg!(display_overlay) as u32
                | (self.engine.is_some() as u32) << 1
                | (self.layer.is_some() as u32) << 2
                | (self.writable as u32) << 3
                | n << 8
                | self.reclaimed << 16,
        );
        put(3, self.layer.map_or(0, |r| r.y0 << 16 | r.y1));
        put(4, d.comp.layer_frames);
        // Words 13-15 (after the budget record's eight): flips at the end of a
        // frame and late ones, the interrupts and the stray ones, the front surface.
        put(13, d.comp.flips & 0xffff | d.comp.late_flips << 16);
        put(14, self.frame_irqs & 0xffff | self.frame_strays << 16);
        put(15, d.comp.front.map_or(0xff, |b| b as u32) | d.comp.pending.map_or(0xff, |(b, _)| b as u32) << 8);
        // Words 432-440: the confinement probe (`probe_confinement`).
        for (i, w) in self.confined.iter().enumerate() {
            put(432 + i, *w);
        }
        for (i, w) in d.comp.budget.words().iter().enumerate() {
            put(5 + i, *w);
        }
        let larb = |r: usize| unsafe { ((LARB0 + r) as *const u32).read_volatile() };
        // Words 16-143 DISP_OVL0 0x000-0x1ff, 144-175 0xf40-0xfbf (the
        // layers' addresses), 176-239 0x200-0x2ff (its debug state), 240-255
        // larb0 0x000-0x03f, 256-271 larb0 0x380-0x3bf (its ports' IOMMU bits).
        for i in 0..128 {
            put(16 + i, ovl(4 * i));
        }
        for i in 0..32 {
            put(144 + i, ovl(0xf40 + 4 * i));
        }
        for i in 0..64 {
            put(176 + i, ovl(0x200 + 4 * i));
        }
        for i in 0..16 {
            put(240 + i, larb(4 * i));
            put(256 + i, larb(0x380 + 4 * i));
        }
        // Words 272-335 the M4U's 0x000-0x0ff, 336-367 its 0x100-0x17f.
        let m4u = |r: usize| unsafe { ((M4U + r) as *const u32).read_volatile() };
        for i in 0..64 {
            put(272 + i, m4u(4 * i));
        }
        for i in 0..32 {
            put(336 + i, m4u(0x100 + 4 * i));
        }
        core::sync::atomic::fence(core::sync::atomic::Ordering::Release);
        put(0, STATUS_MAGIC);
    }
}

fn ring(i: usize) -> u32 {
    if cfg!(moto_board) {
        unsafe { (RING as *const u32).add(i).read_volatile() }
    } else {
        0
    }
}

/// The counter (64 bits) and its rate.
fn counter() -> (u64, u64) {
    let (count, freq): (u64, u64);
    #[cfg(target_arch = "aarch64")]
    unsafe {
        core::arch::asm!("isb; mrs {0}, cntvct_el0", out(reg) count);
        core::arch::asm!("mrs {0}, cntfrq_el0", out(reg) freq);
    }
    #[cfg(target_arch = "arm")]
    unsafe {
        let (lo, hi, f): (u32, u32, u32);
        core::arch::asm!("isb; mrrc p15, 1, {0}, {1}, c14", out(reg) lo, out(reg) hi);
        core::arch::asm!("mrc p15, 0, {0}, c14, c0, 0", out(reg) f);
        count = (hi as u64) << 32 | lo as u64;
        freq = f as u64;
    }
    (count, freq.max(1))
}

/// Copy `n` pixels, 32 bytes a pass (as runtime/open/sel4.c `open_copy`).
#[cfg(target_arch = "aarch64")]
unsafe fn copy64(mut dst: *mut u32, mut src: *const u32, mut n: usize) {
    // Both surfaces start on page boundaries and use the same row offset.
    // Align the pair transfers even when a dirty rectangle starts partway
    // through a row (fogona scanout was Device memory, which needs it; built
    // without FOGONA_CACHED_SCANOUT it still is).
    while n != 0 && (dst as usize & 15) != 0 {
        dst.write_volatile(src.read_volatile());
        dst = dst.add(1);
        src = src.add(1);
        n -= 1;
    }
    let blocks = n / 8;
    if blocks > 0 {
        core::arch::asm!(
            "1:",
            "prfm pldl1keep, [{s}, #256]",
            "ldp {a}, {b}, [{s}], #16",
            "ldp {c}, {d}, [{s}], #16",
            "stp {a}, {b}, [{t}], #16",
            "stp {c}, {d}, [{t}], #16",
            "subs {k}, {k}, #1",
            "b.ne 1b",
            s = inout(reg) src,
            t = inout(reg) dst,
            k = inout(reg) blocks => _,
            a = out(reg) _, b = out(reg) _, c = out(reg) _, d = out(reg) _,
            options(nostack),
        );
    }
    for _ in 0..n % 8 {
        dst.write_volatile(src.read_volatile());
        dst = dst.add(1);
        src = src.add(1);
    }
}

impl Hardware for Board {
    fn classic_row(&mut self, client: u32, y: usize, out: &mut [u32; CLASSIC_W]) {
        // The app may be drawing: read each pixel once, as it is now.
        let row = (SURFACES + (client as usize - 1) * SURFACE_STEP + y * CLASSIC_W * 4) as *const u32;
        for (x, p) in out.iter_mut().enumerate() {
            *p = unsafe { row.add(x).read_volatile() };
        }
    }
    fn scanout(&mut self) -> &mut [u32] {
        unsafe { core::slice::from_raw_parts_mut(SCANOUT as *mut u32, PIXELS + TAIL_WORDS) }
    }
    fn ticks(&mut self) -> u32 {
        unsafe { ticks() }
    }
    fn ticks_per_ms(&mut self) -> u32 {
        unsafe { ticks_per_ms }
    }
    fn open_rows(&mut self, buf: usize, r: Rect) {
        let n = (r.x1 - r.x0) as usize;
        let surface = OPEN_SURFACE[buf & 1];
        for y in r.y0..r.y1 {
            let at = (y * W + r.x0) as usize * 4;
            let (src, dst) = ((surface + at) as *const u32, (SCANOUT + at) as *mut u32);
            // NEON on AArch32 (blit.rs), and
            // 32 bytes a pass with load/store pairs on AArch64.
            #[cfg(target_arch = "arm")]
            unsafe {
                blit::copy(core::slice::from_raw_parts_mut(dst, n), core::slice::from_raw_parts(src, n));
            }
            #[cfg(not(target_arch = "arm"))]
            unsafe {
                copy64(dst, src, n);
            }
        }
    }
    fn set_open_gpu_dma(&mut self, buf: usize, gpu_dma: bool) {
        self.gpu_dma[buf & 1] = gpu_dma;
    }
    fn open_surface(&mut self, buf: usize) -> Option<&[u32]> {
        // Mapped here read-only and cached on every board (supervisor.c
        // `open_surface`). Its lines in this cache are never stale: the
        // runtime cleans and invalidates the rows it has the GPU write
        // before it hands them to the GPU (runtime/open/scanout.rs
        // `target_gpu`), and Display reads only the surface shown, which
        // the runtime does not write (flip.rs).
        Some(unsafe { core::slice::from_raw_parts(OPEN_SURFACE[buf & 1] as *const u32, PIXELS) })
    }
    fn put_row(&mut self, y: u32, x0: u32, px: &[u32]) {
        // 32 bytes a pass, stores aligned (copy64: Device memory needs it).
        if y >= scene::H || x0 >= W || px.len() > (W - x0) as usize {
            return;
        }
        let dst = (SCANOUT + (y * W + x0) as usize * 4) as *mut u32;
        #[cfg(target_arch = "arm")]
        unsafe {
            blit::copy(core::slice::from_raw_parts_mut(dst, px.len()), px);
        }
        #[cfg(not(target_arch = "arm"))]
        unsafe {
            copy64(dst, px.as_ptr(), px.len());
        }
    }
    fn blit_open(&mut self, buf: usize, r: Rect) -> bool {
        if !cfg!(fogona_gpu) {
            return false;
        }
        if self.gpu_state == 0 {
            let rep = Message::new(0x01, 0x03, 0).call(SLOT_GPU); // OP_GET_PARAM(CHIP_ID)
            self.gpu_state = if rep.op == OK && rep.value == 0x0601_0001 { 1 } else { 2 };
        }
        if self.gpu_state != 1 || r.x0 != 0 || r.x1 != W || r.y0 >= r.y1 || (r.y1 - r.y0) < 64 {
            return false;
        }
        let idx = buf & 1;
        if !self.gpu_dma[idx] {
            #[cfg(target_arch = "aarch64")]
            {
                let surface = OPEN_SURFACE[idx];
                let (mut a, end) = (surface + (r.y0 * W) as usize * 4, surface + (r.y1 * W) as usize * 4);
                unsafe {
                    let ctr: u64;
                    core::arch::asm!("mrs {0}, ctr_el0", out(reg) ctr);
                    let line = 4usize << ((ctr >> 16) & 0xf);
                    a &= !(line - 1);
                    while a < end {
                        core::arch::asm!("dc cvac, {0}", in(reg) a);
                        a += line;
                    }
                    core::arch::asm!("dsb sy");
                }
            }
        }
        let h = r.y1 - r.y0;
        let rep = Message::new(0x10, idx as u32, 2).with_arg((r.y0 << 16) | h).call(SLOT_GPU);
        let ok = rep.op == OK;
        // Cached scanout: the GPU wrote these rows in memory behind this
        // cache (the call returns once its fence passed). Lines it may still
        // hold of them, strays next to rows it drew, go now: read back they
        // would be stale, and written back over the GPU's pixels.
        #[cfg(all(fogona_board, target_arch = "aarch64"))]
        if ok && cfg!(fogona_cached_scanout) {
            for (s0, s1) in self.touched.swept(r.y0, r.y1) {
                unsafe { dcache(SCANOUT + (s0 * W) as usize * 4, SCANOUT + (s1 * W) as usize * 4, true) };
            }
        }
        ok
    }
    fn clean(&mut self, y0: u32, y1: u32) {
        // Moto G Play 2024, scanout cached: the rows to memory, where the
        // display engine reads them, and out of this cache (the GPU writes
        // the same memory behind it: scanout_cache.rs). (The tail words, the
        // QEMU viewer's record and the budget, nothing reads here: they may
        // stay in the cache.)
        #[cfg(fogona_board)]
        if cfg!(fogona_cached_scanout) && y0 < y1 {
            #[cfg(target_arch = "aarch64")]
            unsafe {
                dcache(SCANOUT + (y0 * W) as usize * 4, SCANOUT + (y1.min(scene::H) * W) as usize * 4, true);
            }
            self.touched.add(y0, y1);
        }
        // QEMU models no cache: its viewer reads guest memory as written.
        if !cfg!(moto_board) {
            return;
        }
        let (mut a, end) = (SCANOUT + (y0 * W) as usize * 4, SCANOUT + (y1 * W) as usize * 4);
        #[cfg(target_arch = "aarch64")]
        unsafe {
            // EL0 may clean by address (the kernel sets SCTLR_EL1.UCI,
            // CONFIG_AARCH64_USER_CACHE_ENABLE): no system call a line.
            let ctr: u64;
            core::arch::asm!("mrs {0}, ctr_el0", out(reg) ctr);
            let line = 4usize << ((ctr >> 16) & 0xf);
            a &= !(line - 1);
            while a < end {
                core::arch::asm!("dc cvac, {0}", in(reg) a);
                a += line;
            }
            core::arch::asm!("dsb sy");
        }
        #[cfg(not(target_arch = "aarch64"))]
        while a < end {
            // One 64 KiB frame at a time (the kernel refuses a range across one).
            let next = ((a & !0xffff) + 0x10000).min(end);
            unsafe { vspace_clean(SLOT_VSPACE, a, next) };
            a = next;
        }
    }
    fn glyph(&self, c: u8) -> Option<[u8; 5]> {
        let (alphabet, glyphs) = font::tables();
        alphabet.iter().position(|&a| a == c).and_then(|i| glyphs.get(i)).copied()
    }
    fn has_open_layer(&mut self) -> bool {
        self.engine.is_some()
    }
    fn open_layer(&mut self, rows: Option<Rect>, buf: usize) -> bool {
        let Some((e, n)) = self.engine else { return false };
        // DISP_OVL0 is writable only in a display_overlay build, once the M4U
        // confines it (supervisor.c); `probe` leaves `engine` None otherwise.
        if !cfg!(all(moto_board, display_overlay)) || !self.writable {
            return false;
        }
        for &(reg, value) in e.program(n, rows, OPEN_SURFACE_PA[buf & 1], ovl(planes::ovl::SRC_CON)).iter() {
            unsafe { ((OVL + reg) as *mut u32).write_volatile(value) };
        }
        #[cfg(target_arch = "aarch64")]
        unsafe {
            core::arch::asm!("dsb sy");
        }
        self.layer = rows;
        true
    }
    fn clean_open(&mut self, buf: usize, r: Rect) {
        // The Open Runtime writes its surfaces cached; the layer reads memory.
        // Display maps them read-only, which a clean by address needs (EL0, as
        // for scanout in `clean`). Whole rows: one contiguous range.
        #[cfg(target_arch = "aarch64")]
        if cfg!(moto_board) && self.engine.is_some() && r.y0 < r.y1 {
            let surface = OPEN_SURFACE[buf & 1];
            let (mut a, end) = (surface + (r.y0 * W) as usize * 4, surface + (r.y1 * W) as usize * 4);
            unsafe {
                let ctr: u64;
                core::arch::asm!("mrs {0}, ctr_el0", out(reg) ctr);
                let line = 4usize << ((ctr >> 16) & 0xf);
                a &= !(line - 1);
                while a < end {
                    core::arch::asm!("dc cvac, {0}", in(reg) a);
                    a += line;
                }
                core::arch::asm!("dsb sy");
            }
        }
        let _ = (buf, r);
    }
    fn want_frame_done(&mut self, on: bool) {
        if !cfg!(all(moto_board, display_overlay)) || !self.writable || on == self.frame_wanted {
            return;
        }
        self.frame_wanted = on;
        let reg = |r: usize| (OVL + r) as *mut u32;
        unsafe {
            if on {
                reg(OVL_INTSTA).write_volatile(0);
                reg(OVL_INTEN).write_volatile(ovl(OVL_INTEN) | OVL_FRAME_DONE);
            } else {
                reg(OVL_INTEN).write_volatile(ovl(OVL_INTEN) & !OVL_FRAME_DONE);
            }
        }
        // Delivered before and held masked by the kernel: the next one may come.
        if on && self.frame_masked && self.frame_strays < 16 {
            self.frame_masked = unsafe { irq_ack(SLOT_FRAME_IRQ) } != 0;
        }
    }
    fn set_brightness(&mut self, percent: u8) {
        if !cfg!(moto_board) {
            return;
        }
        let p = (percent.min(100)) as u32;
        let lvl = (p * PANEL_MAX_BRIGHTNESS + 50) / 100;
        let hi = (lvl >> 8) & 0x07;
        let lo = lvl & 0xff;
        // MIPI DCS Long Write (0x39), 3 payload bytes [0x51, hi, lo], injected in VFP blanking.
        let data0 = 0x51 | (hi << 8) | (lo << 16);
        let con = (3 << 16) | (0x39 << 8) | (1 << 5) | (1 << 2) | (1 << 1) | 1;
        unsafe {
            ((DSI0 + DSI_VM_CMD_DATA0) as *mut u32).write_volatile(data0);
            ((DSI0 + DSI_VM_CMD_CON) as *mut u32).write_volatile(con);
            #[cfg(target_arch = "aarch64")]
            core::arch::asm!("dsb sy");
            let start = ((DSI0 + DSI_START) as *const u32).read_volatile();
            ((DSI0 + DSI_START) as *mut u32).write_volatile(start & !DSI_VM_CMD_START);
            #[cfg(target_arch = "aarch64")]
            core::arch::asm!("dsb sy");
            ((DSI0 + DSI_START) as *mut u32).write_volatile(start | DSI_VM_CMD_START);
            #[cfg(target_arch = "aarch64")]
            core::arch::asm!("dsb sy");
        }
    }
}

impl Board {
    /// The end-of-frame interrupt arrived (or a stray one: OVL0 says no frame
    /// completed, as with the wrong polarity). True: a surface went on the
    /// layer, and the Open Runtime may draw into the other.
    fn frame_signal(&mut self, d: &mut server::Display) -> bool {
        self.frame_masked = true;
        self.frame_irqs = self.frame_irqs.wrapping_add(1);
        let status = ovl(OVL_INTSTA);
        if cfg!(all(moto_board, display_overlay)) && self.writable {
            unsafe { ((OVL + OVL_INTSTA) as *mut u32).write_volatile(0) };
        }
        let done = status & OVL_FRAME_DONE != 0;
        if !done {
            self.frame_strays = self.frame_strays.wrapping_add(1);
        }
        let flipped = done && d.comp.frame_done(self, false);
        // Nothing waits for it (the check at start, `run`): no more.
        if d.comp.pending.is_none() {
            self.want_frame_done(false);
        }
        // Still waiting (a stray signal): the next end of frame. After many
        // strays the interrupt stays masked and late flips take over.
        if self.frame_wanted && self.frame_strays < 16 {
            self.frame_masked = unsafe { irq_ack(SLOT_FRAME_IRQ) } != 0;
        }
        flipped
    }

    /// The beam (Moto G Play 2024): the line since row 0 of the panel's
    /// frame began (rows 0..1600 are sent on lines 0..1600, then the
    /// blanking up to the second number, the lines a frame: about 2900 at
    /// 60 Hz, 1940 at 90 Hz) and the lines a frame. None until the counter
    /// checked out (intf_beam.rs: a burst at start, three later reads), if
    /// it was refused, while it stands still (the engine stopped), and on
    /// every other board. One read of a register (about 0.2 us); never the
    /// checks themselves (`beam_check`, between requests: a burst spins 4 ms,
    /// never in the middle of a print).
    fn beam_line(&mut self) -> Option<(u32, u32)> {
        #[cfg(fogona_beam)]
        if scan().on() {
            return scan().step(&mut intf, &mut clock_ns).0.map(|p| (p.line, p.vtotal));
        }
        None
    }

    /// Until the beam is believed or refused, each pass of the loop reads it
    /// once more (the checks need reads 120 ms to 1 s after the burst; a
    /// burst the clock disturbed is tried again here a second later).
    fn beam_check(&mut self) {
        #[cfg(fogona_beam)]
        if scan().probing() {
            let _ = scan().step(&mut intf, &mut clock_ns);
        }
    }
}

impl server::Board for Board {
    fn now_ns(&mut self) -> u64 {
        clock_ns()
    }
    fn scan_line(&mut self) -> Option<(u32, u32)> {
        self.beam_line()
    }
    fn ring_live(&mut self) -> bool {
        ring(1) == RING_LIVE
    }
    fn ring_next(&mut self) -> Option<(i32, i32, bool)> {
        if !self.ring_live() {
            return None;
        }
        let written = ring(2);
        // Reports from before this process looked are stale.
        let mut read = *self.read.get_or_insert(written);
        if written.wrapping_sub(read) > RING_CAP {
            read = written.wrapping_sub(RING_CAP); // fell behind: the newest RING_CAP
        }
        if read == written {
            self.read = Some(read);
            return None;
        }
        core::sync::atomic::fence(core::sync::atomic::Ordering::Acquire);
        let at = 4 + 4 * (read % RING_CAP) as usize;
        self.read = Some(read.wrapping_add(1));
        Some((ring(at) as i32, ring(at + 1) as i32, ring(at + 2) != 0))
    }
    fn sample(&mut self) -> Option<(i32, i32, bool)> {
        // Touch's SAMPLE (events.c): valid | down << 1, x, y.
        let r = Message::new(1, 0, 0).call(SLOT_TOUCH);
        (r.op & 1 != 0).then(|| (r.key as i32, r.value as i32, r.op & 2 != 0))
    }
    fn key_window(&mut self) -> &mut [u8] {
        unsafe { core::slice::from_raw_parts_mut(KEY_WINDOW as *mut u8, 4096) }
    }
    fn key_send(&mut self, len: usize) -> u32 {
        Message::new(STORAGE_APPS + 1, 0, server::vfsproto::VFS).with_arg(len as u32).call(SLOT_STORAGE).op
    }
    fn kdf_iterations(&mut self) -> u32 {
        let t = self.now_ns();
        let _ = trusted::kdf::pbkdf2(b"calibrate", &[0x5a; 16], trusted::kdf::PROBE);
        trusted::kdf::iterations_for(self.now_ns() - t)
    }
}

pub fn run() -> ! {
    use server::Board as _;
    let mut d = server::Display::new();
    let mut board = Board {
        read: None,
        engine: None,
        layer: None,
        reclaimed: 0,
        frame_wanted: false,
        frame_masked: true,
        frame_irqs: 0,
        frame_strays: 0,
        confined: [0; 9],
        writable: false,
        published_ns: 0,
        sequence: 0,
        gpu_state: 0,
        gpu_dma: [false; 2],
        #[cfg(fogona_board)]
        touched: scanout_cache::Touched::new(),
    };
    board.probe();
    // The beam's registers and its burst (4 ms), once, before anything is
    // drawn; then checked on the loop's passes (`beam_check`).
    board.beam_check();
    // The end-of-frame interrupt once, to see it come (the status page's count).
    if board.engine.is_some() {
        board.want_frame_done(true);
    }
    let timer = unsafe { timekeeper_live() } != 0;
    // The deadline asked for last (a later one need not be asked for again:
    // an early pass costs nothing).
    let mut armed: Option<u64> = None;
    loop {
        if timer {
            let now = board.now_ns();
            if let Some(ms) = d.next_tick_ms(now, board.ring_live()) {
                let at = now + ms as u64 * 1_000_000;
                if armed.map_or(true, |a| at < a || a <= now) {
                    unsafe { timekeeper_arm_ms(ms) };
                    armed = Some(at);
                }
            }
        }
        let (badge, m) = Message::receive(SERVER);
        if badge & (TIMER_BADGE | TOUCH_SIGNAL | FRAME_SIGNAL) != 0 {
            // A signal, not a message: nobody waits for a reply. The end of
            // a frame first: a surface waiting for it goes on the layer, and
            // the Open Runtime is woken to draw into the other. Touch's,
            // while nothing covers the Open Runtime's rows, is passed on to
            // it (it asks for its touches); otherwise the reports are read here.
            let flipped = badge & FRAME_SIGNAL != 0 && board.frame_signal(&mut d);
            if (badge & TOUCH_SIGNAL != 0 && d.touch_arrived(&mut board)) || flipped {
                unsafe { worker_signal(SLOT_OPEN_WAKE) };
            }
            if badge & TIMER_BADGE != 0 {
                d.tick(&mut board);
            }
            let now = board.now_ns();
            board.publish(&d, now);
            board.beam_check();
            continue;
        }
        d.call(&mut board, badge, m).reply();
        // After the answer: the caller does not wait for the status page.
        let now = board.now_ns();
        board.publish(&d, now);
        board.beam_check();
    }
}
