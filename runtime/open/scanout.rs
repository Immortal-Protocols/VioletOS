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
    moved_ns: u64,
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
    #[cfg(not(moto_board))]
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
        // About 1640 lines a frame, counting the blanking.
        let per_line = if self.period_ns == 0 { 10_200 } else { self.period_ns / 1640 };
        u64::from(leave - line) * per_line
    }

    pub fn period_us(&self) -> u32 {
        (if self.period_ns == 0 { QEMU_PERIOD_NS } else { self.period_ns } / 1000) as u32
    }
}

/// Rows the runtime drew itself (the app list, a black screen) since they
/// were last shown: y0..y1 (empty when y0 >= y1).
static mut DRAWN: (u32, u32) = (LINES, 0);

/// Rows y0..y1 of the surface were drawn: show them on the next `show_drawn`.
pub fn mark_dirty(y0: u32, y1: u32) {
    let d = unsafe { &mut *core::ptr::addr_of_mut!(DRAWN) };
    if y0 < y1 {
        *d = (d.0.min(y0), d.1.max(y1.min(LINES)));
    }
}

/// Show what the runtime drew since the last call (once a pass of the loop).
pub fn show_drawn() {
    let (y0, y1) = core::mem::replace(unsafe { &mut *core::ptr::addr_of_mut!(DRAWN) }, (LINES, 0));
    if y0 < y1 {
        show(0, y0, 720, y1);
    }
}

/// Ask Display to compose x0..x1 of rows y0..y1 of the surface into
/// scanout. Some(microseconds Display took) if it did; None if it showed
/// nothing (system UI covers the screen, or the runtime is not in front).
pub fn show(x0: u32, y0: u32, x1: u32, y1: u32) -> Option<u32> {
    let mut m = Message::new(EXECUTE, SCREEN_SHOW, x0 | y0 << 16);
    m.arg = x1 | y1 << 16;
    let r = m.call(sys::SLOT_DISPLAY);
    super::trusted_ui::note_word(r.value);
    (r.op == OK).then_some(r.arg)
}
