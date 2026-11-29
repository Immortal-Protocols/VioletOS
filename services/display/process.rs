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
use display::{Hardware, CLASSIC_W, PIXELS, TAIL_WORDS};
use scene::{Rect, W};

/// Scanout (cached), each built-in app's surface, the Open Runtime's surface
/// (read-only), Touch's interrupt ring (handset, read-only) and the page
/// shared with Storage for the key block, where the supervisor maps them.
const SCANOUT: usize = 0x0800_0000;
const SURFACES: usize = 0x0600_0000;
const SURFACE_STEP: usize = 0x10_0000;
const OPEN_SURFACE: usize = 0x0a20_0000;
const RING: usize = 0x0980_7000;
const KEY_WINDOW: usize = 0x0981_0000;
/// Handset: Display's status page, which USB Diagnostics reads
/// (`moto-package display-status`), and the display engine's registers:
/// DISP_OVL0 (0x1400b000; writable only in a `display_overlay` build) and
/// SMI larb0 (0x14003000, read-only), the display's port to memory.
const STATUS: usize = 0x0981_1000;
const OVL: usize = 0x0982_0000;
const LARB0: usize = 0x0982_1000;
/// The M4U (0x10205000, read-only): the IOMMU on larb0's way to memory,
/// which the supervisor programs (system/supervisor/m4u.rs).
const M4U: usize = 0x0982_2000;
/// Where scanout and the Open Runtime's surface are (supervisor.c).
const SCANOUT_PA: u32 = 0x7945_0000;
const OPEN_SURFACE_PA: u32 = 0xc600_0000;
const OPEN_SURFACE_BYTES: u32 = 720 * 1600 * 4 + 4096;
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
/// What wakes this thread besides a request, on the notification the
/// supervisor binds to it: its timekeeper deadline, and Touch's signal that
/// a report is in the ring (handset).
const TOUCH_SIGNAL: u32 = 1 << 26;

extern "C" {
    fn vspace_clean(cap: u32, start: usize, end: usize) -> i32;
    /// The supervisor's timekeeper (runtime/transport.c): whether it serves
    /// this process, and a signal `ms` from now on the bound notification.
    fn timekeeper_live() -> u32;
    fn timekeeper_arm_ms(ms: u32);
    fn worker_signal(cap: u32);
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
    /// The status page: when it was written last, and how often.
    published_ns: u64,
    sequence: u32,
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
        let mut e = planes::Engine::read(&mut |r| ovl(r));
        if cfg!(all(display_overlay, target_arch = "aarch64")) {
            let (after, writes) = e.reclaim(OPEN_SURFACE_PA, OPEN_SURFACE_BYTES);
            self.reclaimed = e.left_on(OPEN_SURFACE_PA, OPEN_SURFACE_BYTES);
            for &(reg, value) in writes.iter() {
                unsafe { ((OVL + reg) as *mut u32).write_volatile(value) };
            }
            #[cfg(target_arch = "aarch64")]
            unsafe {
                core::arch::asm!("dsb sy");
            }
            e = after;
            self.engine = e.free_layer(SCANOUT_PA, W, scene::H).map(|n| (e, n));
        }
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
        put(2, cfg!(display_overlay) as u32 | (self.engine.is_some() as u32) << 1 | (self.layer.is_some() as u32) << 2 | n << 8 | self.reclaimed << 16);
        put(3, self.layer.map_or(0, |r| r.y0 << 16 | r.y1));
        put(4, d.comp.layer_frames);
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
unsafe fn copy64(mut dst: *mut u32, mut src: *const u32, n: usize) {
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
        dst.write(src.read());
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
    fn open_rows(&mut self, r: Rect) {
        let n = (r.x1 - r.x0) as usize;
        for y in r.y0..r.y1 {
            let at = (y * W + r.x0) as usize * 4;
            let (src, dst) = ((OPEN_SURFACE + at) as *const u32, (SCANOUT + at) as *mut u32);
            // Both cached, ordinary memory: NEON on AArch32 (blit.rs), and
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
    fn clean(&mut self, y0: u32, y1: u32) {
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
    fn open_layer(&mut self, rows: Option<Rect>) -> bool {
        let Some((e, n)) = self.engine else { return false };
        // Only a display_overlay build maps DISP_OVL0 writable (supervisor.c).
        if !cfg!(all(moto_board, display_overlay)) {
            return false;
        }
        for &(reg, value) in e.program(n, rows, OPEN_SURFACE_PA, ovl(planes::ovl::SRC_CON)).iter() {
            unsafe { ((OVL + reg) as *mut u32).write_volatile(value) };
        }
        #[cfg(target_arch = "aarch64")]
        unsafe {
            core::arch::asm!("dsb sy");
        }
        self.layer = rows;
        true
    }
    fn clean_open(&mut self, r: Rect) {
        // The Open Runtime writes its surface cached; the layer reads memory.
        // Display maps it read-only, which a clean by address needs (EL0, as
        // for scanout in `clean`). Whole rows: one contiguous range.
        #[cfg(target_arch = "aarch64")]
        if cfg!(moto_board) && self.engine.is_some() && r.y0 < r.y1 {
            let (mut a, end) = (OPEN_SURFACE + (r.y0 * W) as usize * 4, OPEN_SURFACE + (r.y1 * W) as usize * 4);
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
        let _ = r;
    }
}

impl server::Board for Board {
    fn now_ns(&mut self) -> u64 {
        let (count, freq) = counter();
        (count / freq) * 1_000_000_000 + (count % freq) * 1_000_000_000 / freq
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
    let mut board = Board { read: None, engine: None, layer: None, reclaimed: 0, published_ns: 0, sequence: 0 };
    board.probe();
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
        if badge & (TIMER_BADGE | TOUCH_SIGNAL) != 0 {
            // A signal, not a message: nobody waits for a reply. Touch's,
            // while nothing covers the Open Runtime's rows, is passed on to
            // it (it asks for its touches); otherwise the reports are read here.
            if badge & TOUCH_SIGNAL != 0 && d.touch_arrived(&mut board) {
                unsafe { worker_signal(SLOT_OPEN_WAKE) };
            }
            if badge & TIMER_BADGE != 0 {
                d.tick(&mut board);
            }
            let now = board.now_ns();
            board.publish(&d, now);
            continue;
        }
        d.call(&mut board, badge, m).reply();
        // After the answer: the caller does not wait for the status page.
        let now = board.now_ns();
        board.publish(&d, now);
    }
}
