//! Tear-free presents and VSync (docs/8ms-frame-pipeline-rfc.md, phase 1),
//! and how the rows drawn reach the screen.
//!
//! This process draws into its own surface (sys.rs FRAMEBUFFER), which the
//! panel never reads; Display composes the rows it names into scanout
//! (`show`, system/compositor). An app's present is copied into the surface
//! at once (device.rs `present`), and only the `show` waits for the beam.
//! On the handset the panel scans scanout top to bottom 60 times a second,
//! and DISP_RDMA0 reports the line it is reading (display.rs). Display
//! copies the rows at about 500 lines a millisecond, cleaning each band of
//! 16 to memory as it goes, while the panel reads about 96: a `show` asked
//! for while the beam is below the rows, or above them, finishes before the
//! beam reaches anything it changed. Only one that would start inside the
//! damaged rows waits, and the presenting thread waits for it
//! (Wait::Present), not the Open Runtime. The call to Display adds a few
//! microseconds between the check and the first row written, well inside
//! MARGIN.
//!
//! In QEMU there is no beam: presents never wait and VSync is a 60 Hz clock
//! (Display tells the Mac viewer which rows changed).
//!
//! The Moto G Play 2024 (`fogona_beam`): the DSI timing engine's line
//! counter (targets/moto-g-play-2024/intf_beam.rs, MDSS INTF_1 mapped
//! read-only at 0x09804000). Its frame is 1600 rows and then a long blanking
//! (about 2900 lines a frame at 60 Hz): a present whose rows contain the beam
//! waits, as on the Pure, by the same rule with the margins of that engine
//! (intf_beam.rs `clear`). The counter is believed only after it checked out
//! (a burst at the first read, three later reads); until then, or if it is
//! refused, presents never wait and VSync is the 60 Hz clock, as before. One
//! log line says which ("scanout: beam ..."). There Display copies the rows
//! with the GPU, so the surface's rows not yet in memory are cleaned here,
//! before the beam is read (`clear_of`), and Display is told it need not
//! (only when every row of the surface is in memory: `UNCLEAN`).
//!
//! There are two surfaces (flip.rs): each frame is drawn into the back one
//! (`target`) and handed over whole (`show`). When Display shows the front
//! surface as the handset's hardware layer, the panel reads the surface
//! itself and Display changes surfaces between two of the panel's frames:
//! a SHOW then need not wait for the beam, but the next frame waits until
//! the old front is the runtime's again (`ready`).
use super::flip::{Area, Flip};
use super::sys;
use crate::protocol::*;

/// The Moto G Play 2024's beam (the timing engine's line counter).
#[cfg(fogona_beam)]
#[path = "../../targets/moto-g-play-2024/intf_beam.rs"]
mod intf;

/// Which rows of the two surfaces may not be in memory yet (Display's GPU
/// copy reads memory).
#[cfg(fogona_beam)]
#[path = "../../targets/moto-g-play-2024/surface_clean.rs"]
mod surface_clean;

/// Where the supervisor maps INTF_1's page, read-only (fogona_supervisor.h).
#[cfg(fogona_beam)]
const INTF: usize = 0x0980_4000 + intf::INTF_IN_PAGE;

#[cfg(fogona_beam)]
fn intf_reg(off: usize) -> u32 {
    unsafe { ((INTF + off) as *const u32).read_volatile() }
}

/// Rows ahead of the scan line the display engine has already fetched.
#[cfg(not(fogona_beam))]
const MARGIN: u32 = 32;
/// A scan line that has not moved for this long means the panel is off.
#[cfg(not(fogona_beam))]
const STALLED_NS: u64 = 5_000_000;
/// A present never waits longer than this, whatever the beam says.
pub const MAX_WAIT_NS: u64 = 40_000_000;
pub const LINES: u32 = 1600;
const QEMU_PERIOD_NS: u64 = 16_666_667;

#[derive(Default)]
pub struct Beam {
    line: u32,
    raw_line: u32,
    moved_ns: u64,
    hw_frame: u32,
    have_hw_frame: bool,
    v_total: u32,
    /// Frames scanned since start: the VSync sequence.
    pub frame: u64,
    pub frame_ns: u64,
    /// Measured frame period.
    pub period_ns: u64,
    /// Fogona: the counter (believed or not yet), the frame's lines and a
    /// line's length once believed, and whether the clock counted the last
    /// frames (the beam's next frame then takes over from it).
    #[cfg(fogona_beam)]
    scan: intf::Scanner,
    #[cfg(fogona_beam)]
    vtotal: u32,
    #[cfg(fogona_beam)]
    line_ps: u64,
    /// Fogona: lines before row 0 the engine starts fetching a frame.
    #[cfg(fogona_beam)]
    lead: u32,
    #[cfg(fogona_beam)]
    clocked: bool,
    /// Fogona: VSync timestamp (`Pos::frame_start()`) of the last believed beam read.
    #[cfg(fogona_beam)]
    last_vsync: Option<u64>,
}

impl Beam {
    /// The line the panel reads now, or None without a readable beam (QEMU,
    /// or a panel that is off).
    #[cfg(moto_board)]
    fn read(&mut self, now: u64) -> Option<u32> {
        let line = super::display::scan_line();
        if line != self.line {
            if line + 200 < self.line {
                if self.frame_ns != 0 {
                    let p = now - self.frame_ns;
                    // A missed frame (the Open Runtime was busy) is not a period.
                    if p < 25_000_000 {
                        self.period_ns = if self.period_ns == 0 { p } else { (self.period_ns * 7 + p) / 8 };
                    }
                }
                self.frame += 1;
                self.frame_ns = now;
            }
            self.line = line;
            self.moved_ns = now;
        }
        (now - self.moved_ns < STALLED_NS).then_some(line)
    }
    /// Fogona: the line since row 0 began (rows 0..1600, then the blanking
    /// up to `vtotal`), once the counter is believed and moving; otherwise
    /// None and the frames counted from the clock, as in QEMU.
    #[cfg(all(fogona_beam, not(moto_board)))]
    fn read(&mut self, now: u64) -> Option<u32> {
        let (pos, event) = self.scan.step(&mut intf_reg, &mut sys::now_ns);
        match event {
            intf::Event::Nothing => {}
            intf::Event::On { t, line_ps, c } => {
                let period = t.period_ns(line_ps);
                crate::log!(
                    "scanout: beam on: INTF_1 line counter at 0x5e6b800, {} lines a frame (row 0 on line {}, {} clocks a line), {}.{:03} ms a frame ({}.{:02} Hz), line {}.{:03} us, count_en {:#x}, fetch {} (start {:#x}: from {} lines before row 0), burst {} lines in {} reads, {} wraps, frame counter {}; presents now wait for the beam",
                    t.vtotal, t.vstart, t.htotal, period / 1_000_000, period / 1000 % 1000,
                    100_000_000_000u64 / period.max(1) / 100, 100_000_000_000u64 / period.max(1) % 100,
                    line_ps / 1_000_000, line_ps / 1000 % 1000, self.scan.regs.count_en, t.fetch as u8,
                    self.scan.regs.fetch_start, t.lead,
                    c.lines, c.samples, c.wraps, match (t.frames, c.wraps, c.frames) {
                        (false, ..) => "off",
                        (_, 0, _) => "not seen to wrap",
                        (_, _, true) => "counts",
                        _ => "still",
                    },
                );
            }
            intf::Event::Off(why) => {
                let g = self.scan.regs;
                crate::log!(
                    "scanout: beam refused: {}; INTF_1 en {:#x} config {:#x} hsync {:#x} vperiod {:#x} vpulse {:#x} vstart {:#x} vend {:#x} skew {:#x} count_en {:#x} frame {} line {} fetch_start {:#x}; presents keep the 60 Hz clock and never wait",
                    why, g.en, g.config, g.hsync, g.vperiod, g.vpulse, g.vstart, g.vend, g.skew, g.count_en, g.frame, g.line, g.fetch_start,
                );
            }
        }
        match pos {
            Some(p) => {
                let fresh = core::mem::replace(&mut self.clocked, false);
                self.period_ns = p.period_ns();
                self.vtotal = p.vtotal;
                self.line_ps = p.line_ps;
                self.lead = p.lead;
                intf::frame_step(&mut self.frame, &mut self.frame_ns, &p, fresh);
                self.last_vsync = Some(p.frame_start());
                self.line = p.line;
                self.moved_ns = p.at;
                Some(p.line)
            }
            None => {
                // Not believed (yet), or stopped: the clock keeps VSync going,
                // at the measured period once there is one.
                self.clocked = true;
                self.last_vsync = None;
                if !self.scan.on() || self.period_ns == 0 {
                    self.period_ns = QEMU_PERIOD_NS;
                }
                intf::clock_step(&mut self.frame, &mut self.frame_ns, self.period_ns, now);
                None
            }
        }
    }
    #[cfg(all(fogona_board, not(fogona_beam)))]
    fn read(&mut self, now: u64) -> Option<u32> {
        let (v_total, seed_period) = super::display::timings();
        self.v_total = v_total;
        let raw = super::display::raw_line();
        let line = super::display::scan_line();
        let hw_frame = super::display::frame_count();
        if !self.have_hw_frame {
            self.have_hw_frame = true;
            self.hw_frame = hw_frame;
            self.frame_ns = now;
            self.period_ns = seed_period;
            self.line = line;
            self.raw_line = raw;
            self.moved_ns = now;
            return Some(line);
        }
        let df = hw_frame.wrapping_sub(self.hw_frame);
        if df != 0 {
            if df == 1 && self.frame_ns != 0 {
                let p = now.saturating_sub(self.frame_ns);
                if (8_000_000..=25_000_000).contains(&p) {
                    self.period_ns = if self.period_ns == 0 || (self.period_ns > 13_500_000 && p < 12_500_000) {
                        p
                    } else {
                        (self.period_ns * 7 + p) / 8
                    };
                }
            }
            self.hw_frame = hw_frame;
            self.frame = self.frame.wrapping_add(u64::from(df));
            self.frame_ns = now;
        } else if self.period_ns == 0 {
            self.period_ns = seed_period;
        }
        if raw != self.raw_line || df != 0 {
            self.raw_line = raw;
            self.line = line;
            self.moved_ns = now;
        }
        (now.saturating_sub(self.moved_ns) < STALLED_NS).then_some(line)
    }
    #[cfg(not(any(moto_board, fogona_board, fogona_beam)))]
    fn read(&mut self, now: u64) -> Option<u32> {
        let frame = now / QEMU_PERIOD_NS;
        if frame != self.frame {
            self.frame = frame;
            self.frame_ns = frame * QEMU_PERIOD_NS;
            self.period_ns = QEMU_PERIOD_NS;
        }
        None
    }

    /// Track the beam (call often: every pass of the main loop).
    pub fn tick(&mut self) {
        let now = sys::now_ns();
        self.read(now);
    }

    /// Whether Display may replace rows y0..y1 of scanout now without the
    /// panel showing half of the change: the beam is above them (Display's
    /// copy, top down, stays ahead of it), or near enough their end that it
    /// leaves them before the copy, at about five times its speed, reaches
    /// the rows it has left. Call it just before `show`, with nothing slow
    /// in between (the copy to the surface comes first). Fogona: the frame's
    /// rows go to memory first (`clean_back`), so Display's copy starts at
    /// once after the check.
    pub fn clear_of(&mut self, y0: u32, y1: u32) -> bool {
        #[cfg(fogona_beam)]
        if self.scan.on() {
            clean_back();
        }
        match self.read(sys::now_ns()) {
            Some(line) => self.clear(line, y0, y1),
            None => true,
        }
    }

    #[cfg(not(fogona_beam))]
    fn clear(&self, line: u32, y0: u32, y1: u32) -> bool {
        line >= Self::leave_line(y0, y1) || line + MARGIN < y0
    }
    #[cfg(fogona_beam)]
    fn clear(&self, line: u32, y0: u32, y1: u32) -> bool {
        intf::clear(line, self.vtotal, self.lead, y0, y1)
    }

    /// The line from which a copy of y0..y1 may start behind the beam.
    #[cfg(not(fogona_beam))]
    fn leave_line(y0: u32, y1: u32) -> u32 {
        y1 - (y1 - y0) * 3 / 20
    }

    /// How long until rows y0..y1 are clear (0 if they are now): the time
    /// the beam needs to reach their leave line.
    pub fn wait_ns(&mut self, y0: u32, y1: u32) -> u64 {
        let Some(line) = self.read(sys::now_ns()) else { return 0 };
        #[cfg(fogona_beam)]
        {
            u64::from(intf::wait_lines(line, self.vtotal, self.lead, y0, y1)) * self.line_ps / 1000
        }
        #[cfg(not(fogona_beam))]
        {
            let leave = Self::leave_line(y0, y1);
            if line >= leave || line + MARGIN < y0 {
                return 0;
            }
            let total = u64::from(if self.v_total > 0 { self.v_total } else { 1640 });
            let per_line = if self.period_ns == 0 { 10_200 } else { self.period_ns / total };
            u64::from(leave - line) * per_line
        }
    }

    /// When the panel's last frame began (its VSync), from the line it is on now: with
    /// page-flipped scanout a frame shows from the VSync after its present, so the movements'
    /// frames are timed on these (device.rs `motion_tick`). None: no line to read.
    #[cfg(all(fogona_beam, not(moto_board)))]
    pub fn vsync_at(&self, _now: u64) -> Option<u64> {
        self.scan.on().then_some(self.last_vsync).flatten()
    }
    #[cfg(all(fogona_board, not(fogona_beam)))]
    pub fn vsync_at(&self, now: u64) -> Option<u64> {
        let (v_total, seed) = super::display::timings();
        let raw = super::display::raw_line();
        let period = if self.period_ns != 0 { self.period_ns } else { seed };
        (raw < v_total).then(|| now.saturating_sub(u64::from(raw) * period / u64::from(v_total)))
    }
    #[cfg(not(any(all(fogona_board, not(fogona_beam)), all(fogona_beam, not(moto_board)))))]
    pub fn vsync_at(&self, _now: u64) -> Option<u64> {
        None
    }

    pub fn period_us(&self) -> u32 {
        let ns = if self.period_ns != 0 {
            self.period_ns
        } else {
            #[cfg(fogona_board)]
            { super::display::timings().1 }
            #[cfg(not(fogona_board))]
            { QEMU_PERIOD_NS }
        };
        (ns / 1000) as u32
    }
}

/// The two surfaces: which one is drawn into (flip.rs).
static mut FLIP: Flip = Flip::new();
/// The runtime drew rows itself (the app list, a black screen) since they
/// were last shown.
static mut DRAWN: bool = false;
/// When `DRAWN` was first marked for the current unshown frame (ns), so
/// `show_drawn` never waits on the beam longer than `MAX_WAIT_NS`.
static mut DRAWN_SINCE: u64 = 0;
/// Whether each compositor surface was last written by GPU DMA (`target_gpu`)
/// rather than the CPU (`target`), so CPU<->GPU transitions clean/invalidate once.
static mut GPU_OWNED: [bool; 2] = [false, false];

/// Rows y0..y1 of surface `buf` cleaned to memory (whole rows), and with
/// `invalidate` out of every cache too (Display's included: by address, the
/// clean reaches every core).
#[derive(Default, Clone, Copy)]
pub struct StageSnap {
    pub clean_count: u64,
    pub clean_ns: u64,
    pub ipc_count: u64,
    pub ipc_ns: u64,
    pub compose_count: u64,
    pub compose_us: u64,
    pub beam_wait_count: u64,
    pub beam_wait_ns: u64,
}

impl StageSnap {
    pub fn since(self, earlier: Self) -> Self {
        Self {
            clean_count: self.clean_count.wrapping_sub(earlier.clean_count),
            clean_ns: self.clean_ns.wrapping_sub(earlier.clean_ns),
            ipc_count: self.ipc_count.wrapping_sub(earlier.ipc_count),
            ipc_ns: self.ipc_ns.wrapping_sub(earlier.ipc_ns),
            compose_count: self.compose_count.wrapping_sub(earlier.compose_count),
            compose_us: self.compose_us.wrapping_sub(earlier.compose_us),
            beam_wait_count: self.beam_wait_count.wrapping_sub(earlier.beam_wait_count),
            beam_wait_ns: self.beam_wait_ns.wrapping_sub(earlier.beam_wait_ns),
        }
    }
}

mod stage_stat {
    use core::sync::atomic::{AtomicU64, Ordering::Relaxed};
    pub static CLEAN_COUNT: AtomicU64 = AtomicU64::new(0);
    pub static CLEAN_NS: AtomicU64 = AtomicU64::new(0);
    pub static IPC_COUNT: AtomicU64 = AtomicU64::new(0);
    pub static IPC_NS: AtomicU64 = AtomicU64::new(0);
    pub static COMPOSE_COUNT: AtomicU64 = AtomicU64::new(0);
    pub static COMPOSE_US: AtomicU64 = AtomicU64::new(0);
    pub static BEAM_WAIT_COUNT: AtomicU64 = AtomicU64::new(0);
    pub static BEAM_WAIT_NS: AtomicU64 = AtomicU64::new(0);
    pub static BEAM_BLOCK_AT: AtomicU64 = AtomicU64::new(0);
    pub static LAST_CLEAN_NS: AtomicU64 = AtomicU64::new(0);
    pub static LAST_IPC_NS: AtomicU64 = AtomicU64::new(0);

    pub fn snap() -> super::StageSnap {
        super::StageSnap {
            clean_count: CLEAN_COUNT.load(Relaxed),
            clean_ns: CLEAN_NS.load(Relaxed),
            ipc_count: IPC_COUNT.load(Relaxed),
            ipc_ns: IPC_NS.load(Relaxed),
            compose_count: COMPOSE_COUNT.load(Relaxed),
            compose_us: COMPOSE_US.load(Relaxed),
            beam_wait_count: BEAM_WAIT_COUNT.load(Relaxed),
            beam_wait_ns: BEAM_WAIT_NS.load(Relaxed),
        }
    }
}

pub fn stage_snap() -> StageSnap {
    stage_stat::snap()
}

pub fn take_last_clean_ns() -> u64 {
    stage_stat::LAST_CLEAN_NS.swap(0, core::sync::atomic::Ordering::Relaxed)
}

pub fn take_last_ipc_ns() -> u64 {
    stage_stat::LAST_IPC_NS.swap(0, core::sync::atomic::Ordering::Relaxed)
}

#[cfg(target_arch = "aarch64")]
fn maintain_rows(buf: usize, y0: u32, y1: u32, invalidate: bool) {
    let t0 = sys::now_ns();
    let base = surface(buf & 1);
    let (mut a, end) = (base + y0.min(LINES) as usize * 720 * 4, base + y1.min(LINES) as usize * 720 * 4);
    unsafe {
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
    let dt = sys::now_ns().saturating_sub(t0);
    stage_stat::CLEAN_COUNT.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    stage_stat::CLEAN_NS.fetch_add(dt, core::sync::atomic::Ordering::Relaxed);
    stage_stat::LAST_CLEAN_NS.fetch_add(dt, core::sync::atomic::Ordering::Relaxed);
}
#[cfg(not(target_arch = "aarch64"))]
fn maintain_rows(_buf: usize, _y0: u32, _y1: u32, _invalidate: bool) {}

#[cfg(target_arch = "aarch64")]
fn clean_invalidate_surface(buf: usize) {
    let t0 = sys::now_ns();
    let base = surface(buf & 1);
    let end = base + 720 * 1600 * 4;
    unsafe {
        let ctr: u64;
        core::arch::asm!("mrs {0}, ctr_el0", out(reg) ctr);
        let line = 4usize << ((ctr >> 16) & 0xf);
        let mut a = base & !(line - 1);
        while a < end {
            core::arch::asm!("dc civac, {0}", in(reg) a);
            a += line;
        }
        core::arch::asm!("dsb sy");
    }
    let dt = sys::now_ns().saturating_sub(t0);
    stage_stat::CLEAN_COUNT.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    stage_stat::CLEAN_NS.fetch_add(dt, core::sync::atomic::Ordering::Relaxed);
    stage_stat::LAST_CLEAN_NS.fetch_add(dt, core::sync::atomic::Ordering::Relaxed);
}
#[cfg(not(target_arch = "aarch64"))]
fn clean_invalidate_surface(_buf: usize) {}

/// Fogona: the rows of each surface the processor wrote that may not be in
/// memory yet (surface_clean.rs). Only when none are may SCREEN_SHOW tell
/// Display the surface is in memory (data[1], `show_with_flags`): Display
/// keeps that word and copies any of the surface's rows by the GPU on it.
#[cfg(fogona_beam)]
static mut UNCLEAN: surface_clean::Unclean = surface_clean::Unclean::new(LINES);

#[cfg(fogona_beam)]
fn unclean() -> &'static mut surface_clean::Unclean {
    unsafe { &mut *core::ptr::addr_of_mut!(UNCLEAN) }
}

/// Rows y0..y1 of surface `buf` were written by the processor.
fn dirtied(buf: usize, y0: u32, y1: u32) {
    #[cfg(fogona_beam)]
    unclean().dirtied(buf, y0, y1.min(LINES));
    let _ = (buf, y0, y1);
}

/// Every row of surface `buf` is in memory (cleaned whole, or written only
/// by the GPU since).
fn all_clean(buf: usize) {
    #[cfg(fogona_beam)]
    unclean().all_clean(buf);
    let _ = buf;
}

/// Fogona: before a frame Display will copy with the GPU, the surface's rows
/// not yet in memory (this frame's, and any an earlier frame left), cleaned
/// to memory. Done before the beam is read, so Display's copy (told the
/// surface is in memory, `show_with_flags`) starts right after the check
/// instead of after a clean of up to 4.6 MB; at most once a frame (a check
/// again finds nothing left). A frame Display copies by the processor is
/// left to it: its rows stay counted (and Display is not told).
#[cfg(fogona_beam)]
fn clean_back() {
    let f = flip();
    let w = f.written();
    if w.is_empty() || !surface_clean::gpu_sized(w.x0, w.y0, w.x1, w.y1.min(LINES), 720) {
        return;
    }
    if let Some((y0, y1)) = unclean().take(f.back) {
        maintain_rows(f.back, y0, y1, false);
    }
}
/// The back surface was not ready since then (ns): a frame waits no longer
/// than FLIP_WAIT_NS for it.
static mut WAITING_SINCE: u64 = 0;
const FLIP_WAIT_NS: u64 = 100_000_000;
/// Display's mark on an answer that says where to draw (data[3]).
const ANSWERED: u8 = 0x5f;

fn flip() -> &'static mut Flip {
    unsafe { &mut *core::ptr::addr_of_mut!(FLIP) }
}

/// Surface `n`'s address here.
pub fn surface(n: usize) -> usize {
    if n == 1 { sys::FRAMEBUFFER1 } else { sys::FRAMEBUFFER }
}

/// The surface with the latest frame handed over (screenshots).
pub fn latest() -> usize {
    surface(flip().latest.unwrap_or(0))
}

/// The front surface is the hardware layer (a SHOW need not wait for the beam).
pub fn layered() -> bool {
    flip().layer
}

/// The back surface may be written now (or the wait for it has run out).
pub fn ready() -> bool {
    flip().ready
}

/// Before writing x0..x1 of rows y0..y1 (and perhaps more) of a frame: the
/// back surface's address, with what it lacked of the latest frame carried
/// over from the other; None while Display still reads it (ask again later).
pub fn target(x0: u32, y0: u32, x1: u32, y1: u32) -> Option<usize> {
    let f = flip();
    if !f.ready {
        ask();
    }
    if !f.ready {
        let now = sys::now_ns();
        let since = unsafe { &mut *core::ptr::addr_of_mut!(WAITING_SINCE) };
        if *since == 0 {
            *since = now;
        }
        if now - *since < FLIP_WAIT_NS {
            return None;
        }
        // Display never said it was free (no end of the panel's frame):
        // drawn into anyway, as with one surface.
        crate::log!("screen: the back surface was not given back in {} ms", FLIP_WAIT_NS / 1_000_000);
        f.force();
    }
    unsafe { *core::ptr::addr_of_mut!(WAITING_SINCE) = 0 };
    let idx = f.begin(Area::new(x0, y0, x1, y1), |from, to, a| {
        let n = (a.x1 - a.x0) as usize * 4;
        for y in a.y0..a.y1 {
            let at = (y as usize * 720 + a.x0 as usize) * 4;
            sys::copy_words((surface(to) + at) as *mut u8, (surface(from) + at) as *const u8, n);
        }
        dirtied(to, a.y0, a.y1);
    })?;
    let owned = unsafe { &mut *core::ptr::addr_of_mut!(GPU_OWNED) };
    if owned[idx & 1] {
        clean_invalidate_surface(idx);
        owned[idx & 1] = false;
        all_clean(idx);
    }
    Some(surface(idx))
}

/// Acquire the back surface index (0 or 1) for a zero-copy GPU DMA blit into
/// rows `y0..y1`, cleaning+invalidating once when transitioning from CPU draws.
pub fn target_gpu(y0: u32, y1: u32) -> Option<usize> {
    let f = flip();
    if !f.ready {
        ask();
    }
    if !f.ready {
        let now = sys::now_ns();
        let since = unsafe { &mut *core::ptr::addr_of_mut!(WAITING_SINCE) };
        if *since == 0 {
            *since = now;
        }
        if now - *since < FLIP_WAIT_NS {
            return None;
        }
        f.force();
    }
    unsafe { *core::ptr::addr_of_mut!(WAITING_SINCE) = 0 };
    let mut carried = Area::EMPTY;
    let idx = f.begin(Area::new(0, y0, 720, y1), |from, to, a| {
        let n = (a.x1 - a.x0) as usize * 4;
        for y in a.y0..a.y1 {
            let at = (y as usize * 720 + a.x0 as usize) * 4;
            sys::copy_words((surface(to) + at) as *mut u8, (surface(from) + at) as *const u8, n);
        }
        carried = carried.union(a);
    })?;
    let owned = unsafe { &mut *core::ptr::addr_of_mut!(GPU_OWNED) };
    if !owned[idx & 1] {
        clean_invalidate_surface(idx);
        owned[idx & 1] = true;
        all_clean(idx);
    } else if cfg!(fogona_board) {
        // The GPU's already. The rows carried over by the processor go to
        // memory (Display, told the frame is in DRAM, has the GPU copy them
        // without a clean); and Display read the rows the GPU is about to
        // write two frames ago (the band's, a copy by the processor): its
        // cache must not keep them, or it reads them back stale
        // (services/display/process.rs `open_surface`).
        if !carried.is_empty() {
            maintain_rows(idx, carried.y0, carried.y1, false);
        }
        maintain_rows(idx, y0, y1, true);
        all_clean(idx);
    }
    Some(idx)
}

/// x0..x1 of rows y0..y1 of the back surface were written (after `target`;
/// or by the GPU, after `target_gpu`: those rows are in memory).
pub fn wrote(x0: u32, y0: u32, x1: u32, y1: u32) {
    let f = flip();
    if !unsafe { (*core::ptr::addr_of!(GPU_OWNED))[f.back & 1] } {
        dirtied(f.back, y0, y1);
    }
    f.wrote(Area::new(x0, y0, x1, y1.min(LINES)));
}

/// What the frame being drawn has written so far: x0, y0, x1, y1 (None: nothing).
pub fn drawn() -> Option<[u32; 4]> {
    let a = flip().written();
    (!a.is_empty()).then_some([a.x0, a.y0, a.x1, a.y1])
}

/// The runtime drew rows itself: show them on the next `show_drawn`.
pub fn mark_dirty(x0: u32, y0: u32, x1: u32, y1: u32) {
    if y0 < y1 {
        wrote(x0, y0, x1, y1);
        unsafe {
            let d = &mut *core::ptr::addr_of_mut!(DRAWN);
            if !*d {
                *d = true;
                *core::ptr::addr_of_mut!(DRAWN_SINCE) = sys::now_ns();
            }
        }
    }
}

/// Discard any pending `show_drawn` flag (e.g. when `flush_present` takes
/// over the back surface on a landing frame).
pub fn clear_drawn() {
    unsafe {
        *core::ptr::addr_of_mut!(DRAWN) = false;
        *core::ptr::addr_of_mut!(DRAWN_SINCE) = 0;
    }
}

/// What `show_drawn` still has waiting for the beam (x0, y0, x1, y1).
pub fn drawn_pending() -> Option<[u32; 4]> {
    if unsafe { *core::ptr::addr_of!(DRAWN) } {
        drawn()
    } else {
        None
    }
}

/// Show what the runtime drew since the last call (once a pass of the loop),
/// routing through `beam.clear_of()` (and `clean_back()` on `fogona_beam`) so
/// motion frames commit cleanly with `gpu_dma = true` instead of firing into
/// the active beam uncleaned. Returns `true` when nothing is left waiting.
pub fn show_drawn(beam: &mut Beam, covered: bool) -> bool {
    if !unsafe { *core::ptr::addr_of!(DRAWN) } {
        return true;
    }
    let Some([_, wy0, _, wy1]) = drawn() else {
        clear_drawn();
        return true;
    };
    let rows = super::sysui::app_rows(wy0, wy1, covered);
    if let Some((ry0, ry1)) = rows {
        if !layered() && !double_buffered() {
            let since = unsafe { *core::ptr::addr_of!(DRAWN_SINCE) };
            let now = sys::now_ns();
            if !beam.clear_of(ry0, ry1) && now.saturating_sub(since) < MAX_WAIT_NS {
                let _ = stage_stat::BEAM_BLOCK_AT.compare_exchange(
                    0,
                    now.max(1),
                    core::sync::atomic::Ordering::Relaxed,
                    core::sync::atomic::Ordering::Relaxed,
                );
                return false;
            }
        }
    }
    let blocked_at = stage_stat::BEAM_BLOCK_AT.swap(0, core::sync::atomic::Ordering::Relaxed);
    if blocked_at != 0 {
        let w = sys::now_ns().saturating_sub(blocked_at);
        stage_stat::BEAM_WAIT_COUNT.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        stage_stat::BEAM_WAIT_NS.fetch_add(w, core::sync::atomic::Ordering::Relaxed);
    }
    clear_drawn();
    show();
    true
}

/// Whether Display double-buffers hardware scanout pages (`SCANOUT[0/1]`).
static mut DOUBLE_BUFFERED: bool = false;

pub fn double_buffered() -> bool {
    unsafe { DOUBLE_BUFFERED }
}

fn answered(r: &Message) {
    if r.data[3] == ANSWERED {
        flip().answered(r.data[0] as usize, r.data[1] != 0, r.data[2] != 0);
        unsafe { DOUBLE_BUFFERED = r.data[4] != 0 };
    }
}

/// Ask Display which surface to draw into next (SCREEN_BACK).
pub fn ask() {
    let r = Message::new(EXECUTE, SCREEN_BACK, 0).call(sys::SLOT_DISPLAY);
    super::trusted_ui::note_word(r.value);
    answered(&r);
}

/// Hand the frame drawn into the back surface over to Display (SCREEN_SHOW,
/// naming every row written, carried ones included). Some(microseconds
/// Display took) if it showed it; None if it showed nothing (system UI
/// covers the screen, the runtime is not in front, or nothing was drawn).
/// Display keeps it either way: it is the latest frame.
pub fn show() -> Option<u32> {
    show_with_flags(false)
}

/// Hand a GPU-DMA-written back surface to Display (`m.data[1] = 1` tells
/// Display the rows are already in DRAM so it can skip CPU cache clean).
pub fn show_gpu() -> Option<u32> {
    show_with_flags(true)
}

fn show_with_flags(gpu_dma: bool) -> Option<u32> {
    let (buf, a) = flip().commit()?;
    // Fogona: a surface whose every row is in memory (`clean_back`) needs no
    // clean in Display either (the same word: its rows are in DRAM).
    #[cfg(fogona_beam)]
    let gpu_dma = gpu_dma || unclean().is_clean(buf);
    let mut m = Message::new(EXECUTE, SCREEN_SHOW, a.x0 | a.y0 << 16);
    m.arg = a.x1 | a.y1 << 16;
    m.data[0] = buf as u8;
    m.data[1] = gpu_dma as u8;
    let ipc0 = sys::now_ns();
    let r = m.call(sys::SLOT_DISPLAY);
    let ipc_dt = sys::now_ns().saturating_sub(ipc0);
    stage_stat::IPC_COUNT.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    stage_stat::IPC_NS.fetch_add(ipc_dt, core::sync::atomic::Ordering::Relaxed);
    stage_stat::LAST_IPC_NS.store(ipc_dt, core::sync::atomic::Ordering::Relaxed);
    if r.op == OK && r.arg != 0 {
        stage_stat::COMPOSE_COUNT.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        stage_stat::COMPOSE_US.fetch_add(r.arg as u64, core::sync::atomic::Ordering::Relaxed);
    }
    super::trusted_ui::note_word(r.value);
    answered(&r);
    (r.op == OK).then_some(r.arg)
}
