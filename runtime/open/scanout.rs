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
//! There are two surfaces (flip.rs): each frame is drawn into the back one
//! (`target`) and handed over whole (`show`). When Display shows the front
//! surface as the handset's hardware layer, the panel reads the surface
//! itself and Display changes surfaces between two of the panel's frames:
//! a SHOW then need not wait for the beam, but the next frame waits until
//! the old front is the runtime's again (`ready`).
use super::flip::{Area, Flip};
use super::sys;
use crate::protocol::*;

/// Rows ahead of the scan line the display engine has already fetched.
const MARGIN: u32 = 32;
/// A scan line that has not moved for this long means the panel is off.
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
    #[cfg(fogona_board)]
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
    #[cfg(not(any(moto_board, fogona_board)))]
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
    /// in between (the copy to the surface comes first).
    pub fn clear_of(&mut self, y0: u32, y1: u32) -> bool {
        match self.read(sys::now_ns()) {
            Some(line) => line >= Self::leave_line(y0, y1) || line + MARGIN < y0,
            None => true,
        }
    }

    /// The line from which a copy of y0..y1 may start behind the beam.
    fn leave_line(y0: u32, y1: u32) -> u32 {
        y1 - (y1 - y0) * 3 / 20
    }

    /// How long until rows y0..y1 are clear (0 if they are now): the time
    /// the beam needs to reach their leave line.
    pub fn wait_ns(&mut self, y0: u32, y1: u32) -> u64 {
        let Some(line) = self.read(sys::now_ns()) else { return 0 };
        let leave = Self::leave_line(y0, y1);
        if line >= leave || line + MARGIN < y0 {
            return 0;
        }
        let total = u64::from(if self.v_total > 0 { self.v_total } else { 1640 });
        let per_line = if self.period_ns == 0 { 10_200 } else { self.period_ns / total };
        u64::from(leave - line) * per_line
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
/// Whether each compositor surface was last written by GPU DMA (`target_gpu`)
/// rather than the CPU (`target`), so CPU<->GPU transitions clean/invalidate once.
static mut GPU_OWNED: [bool; 2] = [false, false];

#[cfg(target_arch = "aarch64")]
fn clean_invalidate_surface(buf: usize) {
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
}
#[cfg(not(target_arch = "aarch64"))]
fn clean_invalidate_surface(_buf: usize) {}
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
    })?;
    let owned = unsafe { &mut *core::ptr::addr_of_mut!(GPU_OWNED) };
    if owned[idx & 1] {
        clean_invalidate_surface(idx);
        owned[idx & 1] = false;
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
    let idx = f.begin(Area::new(0, y0, 720, y1), |from, to, a| {
        let n = (a.x1 - a.x0) as usize * 4;
        for y in a.y0..a.y1 {
            let at = (y as usize * 720 + a.x0 as usize) * 4;
            sys::copy_words((surface(to) + at) as *mut u8, (surface(from) + at) as *const u8, n);
        }
    })?;
    let owned = unsafe { &mut *core::ptr::addr_of_mut!(GPU_OWNED) };
    if !owned[idx & 1] {
        clean_invalidate_surface(idx);
        owned[idx & 1] = true;
    }
    Some(idx)
}

/// x0..x1 of rows y0..y1 of the back surface were written (after `target`).
pub fn wrote(x0: u32, y0: u32, x1: u32, y1: u32) {
    flip().wrote(Area::new(x0, y0, x1, y1.min(LINES)));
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
        unsafe { *core::ptr::addr_of_mut!(DRAWN) = true };
    }
}

/// Show what the runtime drew since the last call (once a pass of the loop).
pub fn show_drawn() {
    if core::mem::replace(unsafe { &mut *core::ptr::addr_of_mut!(DRAWN) }, false) {
        show();
    }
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
    let mut m = Message::new(EXECUTE, SCREEN_SHOW, a.x0 | a.y0 << 16);
    m.arg = a.x1 | a.y1 << 16;
    m.data[0] = buf as u8;
    m.data[1] = gpu_dma as u8;
    let r = m.call(sys::SLOT_DISPLAY);
    super::trusted_ui::note_word(r.value);
    answered(&r);
    (r.op == OK).then_some(r.arg)
}
