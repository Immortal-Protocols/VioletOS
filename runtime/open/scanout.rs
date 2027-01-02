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
//! There are two surfaces, or three (flip.rs): each frame is drawn into the back one
//! (`target`) and handed over whole (`show`). When Display shows the front
//! surface as the handset's hardware layer, the panel reads the surface
//! itself and Display changes surfaces between two of the panel's frames:
//! a SHOW then need not wait for the beam, but the next frame waits until
//! the old front is the runtime's again (`ready`).
use super::flip::{Area, Flip, Told, SURFACES};
use super::services::{self, Service};
use super::sys;
use crate::protocol::*;
use alloc::vec::Vec;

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
            self.period_ns = seed_period;
            self.frame_ns = self.vsync_at(now).unwrap_or(now);
            self.line = line;
            self.raw_line = raw;
            self.moved_ns = now;
            return Some(line);
        }
        let df = hw_frame.wrapping_sub(self.hw_frame);
        if df != 0 {
            let hw_vsync = self.vsync_at(now).unwrap_or(now);
            if df == 1 && self.frame_ns != 0 {
                let p = hw_vsync.saturating_sub(self.frame_ns);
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
            self.frame_ns = hw_vsync;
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
        (raw <= v_total).then(|| now.saturating_sub(u64::from(raw.min(v_total)) * period / u64::from(v_total)))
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

    /// Next panel VSync wakeup deadline (plus 200 us guard), phase-locked to `vsync_at`.
    pub fn next_vsync_ns(&self, now: u64) -> u64 {
        let period = u64::from(self.period_us()) * 1000;
        if let Some(vsync) = self.vsync_at(now) {
            let elapsed = now.saturating_sub(vsync);
            let step = if elapsed >= period { elapsed / period + 1 } else { 1 };
            vsync + step * period + 200_000
        } else {
            self.frame_ns + period + 200_000
        }
    }
}

/// A frame of the phone's top edge (topedge.rs): pool pages of its application's surface, whose
/// pixels carry their opacity and are multiplied by it already.
pub struct TopFrame {
    pub pages: Vec<u32>,
    /// Where the buffer on show begins in them (bytes).
    pub base: usize,
    /// Rows from the top that hold anything, and the first one from which on something stands at the foot (`LINES`: nothing).
    pub rows: u32,
    pub foot: u32,
    /// How bright all the rest stays, of 256; and how much lighter it is (toplayer.rs `lighten`).
    pub keep: u32,
    pub lighter: u32,
    /// What Display does with the time and the charge (topedge.rs `BAND_*`).
    pub band: u16,
    /// Where what lies under it is out of focus.
    pub fog: Option<super::fog::Fog>,
}
impl TopFrame {
    /// Row `y` is black from column `x0` to `x1`: nothing of what lies under it is seen.
    fn black(&self, y: usize, x0: usize, x1: usize) -> bool {
        let (mut at, end) = (self.base + (y * 720 + x0) * 4, self.base + (y * 720 + x1) * 4);
        while at < end {
            let bytes = (sys::PAGE - at % sys::PAGE).min(end - at);
            let Some(&page) = self.pages.get(at / sys::PAGE) else { return false };
            // SAFETY: as in `compose_top`.
            let src = unsafe { core::slice::from_raw_parts((super::pool::page_va(page) + at % sys::PAGE) as *const u32, bytes / 4) };
            if src.iter().any(|c| c >> 24 != 255) {
                return false;
            }
            at += bytes;
        }
        true
    }
}
static mut TOP: Option<TopFrame> = None;
/// The page Violet looks at, small and soft, for as long as she does.
static mut HAZE: Option<super::fog::Haze> = None;
/// She looks at `page` (its application, and the how manyeth of its frames): the next part of it is read. None: she does no more.
pub fn haze(page: Option<(&dyn super::motion_draw::Frame, (u32, u32))>) {
    let haze = unsafe { &mut *core::ptr::addr_of_mut!(HAZE) };
    match page {
        Some((page, of)) => haze.get_or_insert_with(Default::default).reads(page, of),
        None => {
            *haze = None;
            haze_turns(None);
        }
    }
}
/// The same page in the look it turns into (turning.rs), how much of that is there, of 256, and how much milk was in the page as it was (the edge says from now on how much is in the new one). And
/// a row of it (not on the stack, which is small here, nor in the image, whose window is nearly full).
static mut HAZE_NEXT: Option<(super::fog::Haze, u32, u32, Vec<u32>)> = None;
/// Two more parts of it are made. True: it is there, or nothing is out of focus. None: it does not turn (any more).
pub fn haze_turns(page: Option<(&dyn super::motion_draw::Frame, (u32, u32))>) -> bool {
    let next = unsafe { &mut *core::ptr::addr_of_mut!(HAZE_NEXT) };
    let Some((page, of)) = page.filter(|_| unsafe { (*core::ptr::addr_of!(HAZE)).is_some() }) else {
        *next = None;
        return true;
    };
    let milk = top().as_ref().and_then(|t| t.fog).map_or(0, |f| f.milk);
    let (haze, ..) = next.get_or_insert_with(|| (Default::default(), 0, milk, alloc::vec![0; 720]));
    (0..2).for_each(|_| haze.reads(page, of));
    haze.ready()
}
pub fn haze_there(there: u32) {
    if let Some(next) = unsafe { (*core::ptr::addr_of_mut!(HAZE_NEXT)).as_mut() } {
        next.1 = there;
    }
}
/// It has turned: only the new one is seen from now on.
pub fn haze_turned() {
    let (haze, next) = unsafe { (&mut *core::ptr::addr_of_mut!(HAZE), &mut *core::ptr::addr_of_mut!(HAZE_NEXT)) };
    if let Some((next, ..)) = next.take().filter(|n| haze.is_some() && n.0.ready()) {
        *haze = Some(next);
    }
}
fn top() -> &'static mut Option<TopFrame> {
    unsafe { &mut *core::ptr::addr_of_mut!(TOP) }
}
/// Whether the edge runs: at rest it has no frame, and Display draws the black round the camera (`BAND_REST`).
static mut TOP_RUNS: bool = false;
/// Whose page the frames show from now on, for Display (SCREEN_SHOW data[3]): 1 the agent's, 2 another app's or Home's.
static mut PAGE: u8 = 0;
pub fn page_is_the_agents(yes: bool) {
    unsafe { PAGE = if yes { 1 } else { 2 } };
}
/// What the runtime drew since it was last shown is a movement's frame: a page and Home beside it, and so nobody's page (Display takes the
/// colour of the agent's from the frames that are its own).
static mut MOVES: bool = false;
/// What stands over every frame from now on; the caller has the rows it concerns composed again.
pub fn set_top(frame: Option<TopFrame>, runs: bool) {
    *top() = frame;
    unsafe { TOP_RUNS = runs };
}

/// The night light, where Display cannot do it (night.rs): what every pixel keeps of its three colours.
static mut WARM: Option<super::night::Gains> = None;
/// From the next frame on. The caller has the whole screen composed again.
pub fn set_warm(gains: Option<super::night::Gains>) -> bool {
    unsafe { core::mem::replace(&mut *core::ptr::addr_of_mut!(WARM), gains) != gains }
}

/// The edge over the pixels the frame's writer has just put into the back surface, x0..x1 of rows
/// y0..y1, and over no others: every pixel gets it once. And the night light over all of them.
fn compose_top(x0: u32, y0: u32, x1: u32, y1: u32) {
    let warm = unsafe { *core::ptr::addr_of!(WARM) };
    let none = TopFrame { pages: Vec::new(), base: 0, rows: 0, foot: LINES, keep: 256, lighter: 0, band: 0, fog: None };
    let t = match top().as_ref() {
        Some(t) => t,
        None if warm.is_some() => &none,
        None => return,
    };
    let (x0, x1, y1) = (x0.min(720) as usize, x1.min(720) as usize, y1.min(LINES));
    // (a page that is out of focus is made lighter with that, for nothing more)
    let at_once = t.fog.and_then(|f| f.lighter(t.lighter));
    let mut haze = unsafe { (*core::ptr::addr_of_mut!(HAZE)).as_mut() }.filter(|h| h.ready()).zip(at_once.or(t.fog));
    let lighter = if haze.is_some() && at_once.is_some() { 0 } else { t.lighter };
    // (light turns into dark under it: the page out of focus as it was goes into the one it will be)
    let mut next = unsafe { (*core::ptr::addr_of_mut!(HAZE_NEXT)).as_mut() }.filter(|n| n.0.ready());
    let hazy = haze.as_ref().map_or([0; 2], |(_, fog)| fog.rows());
    let deepest = t.rows.max(hazy[1]);
    let everywhere = t.keep < 256 || t.lighter > 0 || warm.is_some() || deepest >= t.foot;
    if x0 >= x1 || y0 >= y1 || !everywhere && y0 >= deepest && y1 <= t.foot {
        return;
    }
    let buf = flip().back;
    let gpu = unsafe { (*core::ptr::addr_of!(GPU_OWNED))[buf] };
    // SAFETY: the back surface was acquired by target/target_gpu_rect, its writer is done, and
    // Display does not get it before `show`.
    let screen = unsafe { core::slice::from_raw_parts_mut(surface(buf) as *mut u32, 720 * LINES as usize) };
    // (what lies between its head and its foot is the page's alone, and is not even looked at)
    let parts = if everywhere { [(y0, y1), (y1, y1)] } else { [(y0, y1.min(deepest)), (y0.max(t.foot), y1)] };
    let maintain = || parts.iter().filter(|(a, b)| gpu && a < b).for_each(|&(a, b)| maintain_rows(buf, a, b, true));
    // (the edge is mixed with what the GPU wrote to memory: nothing older of these rows may be read from a cache)
    maintain();
    for y in parts.iter().flat_map(|&(a, b)| a..b).map(|y| y as usize) {
        let row = &mut screen[y * 720 + x0..y * 720 + x1];
        let on = (y as u32) < t.rows || y as u32 >= t.foot;
        // (of a page that is out of focus only what is seen: with all of the control center down two fifths of it are under the black)
        if let Some((haze, fog)) = haze.as_mut().filter(|_| (hazy[0]..hazy[1]).contains(&(y as u32)) && !(on && t.black(y, x0, x1))) {
            match next.as_mut() {
                Some((next, there, milk, turned)) => {
                    let new = &mut turned[..row.len()];
                    new.copy_from_slice(row);
                    let was = super::fog::Fog { milk: *milk, ..*fog };
                    haze.lay(&was.lighter(t.lighter).unwrap_or(was), y, x0, row);
                    next.lay(fog, y, x0, new);
                    super::motion_draw::pixels::blend(row, new, *there);
                }
                None => haze.lay(fog, y, x0, row),
            }
        }
        if t.keep < 256 {
            super::toplayer::step_back(row, t.keep);
        }
        super::toplayer::lighten(row, lighter);
        if on {
            let (mut at, end) = (t.base + (y * 720 + x0) * 4, t.base + (y * 720 + x1) * 4);
            let mut to = 0;
            while at < end {
                let bytes = (sys::PAGE - at % sys::PAGE).min(end - at);
                let Some(&page) = t.pages.get(at / sys::PAGE) else { return };
                // SAFETY: a page of the pool, mapped here for as long as the surface lives
                // (topedge.rs takes the frame away when its application ends).
                let src = unsafe { core::slice::from_raw_parts((super::pool::page_va(page) + at % sys::PAGE) as *const u32, bytes / 4) };
                super::toplayer::lay_over(&mut row[to..to + bytes / 4], src);
                at += bytes;
                to += bytes / 4;
            }
        }
        if let Some(gains) = warm {
            super::night::tint(row, gains);
        }
    }
    // (the GPU and Display's GPU copy read memory: what the processor added goes there)
    maintain();
}

/// The surfaces: which one is drawn into (flip.rs).
static mut FLIP: Flip = Flip::new();
/// The runtime drew rows itself (the app list, a black screen) since they
/// were last shown.
static mut DRAWN: bool = false;
/// When `DRAWN` was first marked for the current unshown frame (ns), so
/// `show_drawn` never waits on the beam longer than `MAX_WAIT_NS`.
static mut DRAWN_SINCE: u64 = 0;
/// Whether each compositor surface was last written by GPU DMA (`target_gpu`)
/// rather than the CPU (`target`), so CPU<->GPU transitions clean/invalidate once.
static mut GPU_OWNED: [bool; SURFACES] = [false; SURFACES];

/// Identity `(pid, presents, shown)` of the full-frame image currently held in
/// each `OPEN_SURFACE`, cleared whenever that buffer becomes a draw
/// target or receives partial writes. Allows GPU staging directly from DRAM.
static mut OPEN_CLEAN: [Option<(u32, u32, u32)>; SURFACES] = [None; SURFACES];
/// True when CPU writes on `OPEN_SURFACE[buf]` have already been flushed to
/// DRAM (`dc cvac` / `dc civac`) so GPU reads see current pixels.
static mut OPEN_FLUSHED: [bool; SURFACES] = [false; SURFACES];

/// Rows y0..y1 of surface `buf` cleaned to memory (whole rows), and with
/// `invalidate` out of every cache too (Display's included: by address, the
/// clean reaches every core).
// (The cache is the phone's: a host has nothing to clean.)
#[cfg(all(target_arch = "aarch64", target_os = "none"))]
fn maintain_rows(buf: usize, y0: u32, y1: u32, invalidate: bool) {
    let base = surface(buf);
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
}
#[cfg(not(all(target_arch = "aarch64", target_os = "none")))]
fn maintain_rows(_buf: usize, _y0: u32, _y1: u32, _invalidate: bool) {}

fn clean_invalidate_surface(buf: usize) {
    clean_invalidate(surface(buf), surface(buf) + 720 * 1600 * 4);
}
// (The cache is the phone's: a host has nothing to clean.)
#[cfg(all(target_arch = "aarch64", target_os = "none"))]
fn clean_invalidate(base: usize, end: usize) {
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
#[cfg(not(all(target_arch = "aarch64", target_os = "none")))]
fn clean_invalidate(_base: usize, _end: usize) {}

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
/// When it was last asked for. A frame that was given up (its app lost the
/// screen or went away) left its wait behind: the next one's is its own, or it
/// would draw at once into what the panel still shows.
static mut WAITING_LAST: u64 = 0;
const FLIP_WAIT_NS: u64 = 100_000_000;
/// Display's mark on an answer that says where to draw (data[3]).
const ANSWERED: u8 = 0x5f;

fn flip() -> &'static mut Flip {
    unsafe { &mut *core::ptr::addr_of_mut!(FLIP) }
}

/// Surface `n`'s address here.
pub fn surface(n: usize) -> usize {
    let mapped = match n {
        1 => sys::FRAMEBUFFER1,
        2 => sys::FRAMEBUFFER2,
        _ => sys::FRAMEBUFFER,
    };
    sys::fixed(mapped + sys::SURFACE_START, super::device::BUFFER_BYTES)
}

/// The surface with the latest frame handed over (screenshots).
pub fn latest() -> usize {
    surface(flip().latest.unwrap_or(0))
}

/// Nothing lies over what the application in front hands over: not the top edge, not the night light.
pub fn bare() -> bool {
    top().is_none() && unsafe { (*core::ptr::addr_of!(WARM)).is_none() }
}
/// The same, if it is as the application in front handed it over: nothing lies over it, nor is it the GPU's.
pub fn plain() -> Option<usize> {
    let n = flip().latest.unwrap_or(0);
    (bare() && !unsafe { (*core::ptr::addr_of!(GPU_OWNED))[n] }).then(|| surface(n))
}

/// Which one that is. None: nothing was handed over yet.
#[cfg(fogona_vulkan)]
pub fn latest_index() -> Option<usize> {
    flip().latest
}

/// The front surface is the hardware layer (a SHOW need not wait for the beam).
pub fn layered() -> bool {
    flip().layer
}

/// The back surface may be written now (or the wait for it has run out).
pub fn ready() -> bool {
    flip().ready
}

fn wait_back_ready(log_timeout: bool) -> Option<&'static mut Flip> {
    let f = flip();
    if !f.ready {
        ask();
    }
    if !f.ready {
        let now = sys::now_ns();
        let since = unsafe { &mut *core::ptr::addr_of_mut!(WAITING_SINCE) };
        let last = unsafe { core::ptr::replace(core::ptr::addr_of_mut!(WAITING_LAST), now) };
        if *since == 0 || now.saturating_sub(last) > FLIP_WAIT_NS {
            *since = now;
        }
        if now - *since < FLIP_WAIT_NS {
            return None;
        }
        if log_timeout {
            // Display never said it was free (no end of the panel's frame):
            // drawn into anyway, as with one surface.
            crate::log!("screen: the back surface was not given back in {} ms", FLIP_WAIT_NS / 1_000_000);
        }
        f.force();
    }
    unsafe { *core::ptr::addr_of_mut!(WAITING_SINCE) = 0 };
    Some(f)
}

fn copy_carried_area(from: usize, to: usize, a: Area) {
    let owned = unsafe { &*core::ptr::addr_of!(GPU_OWNED) };
    if owned[from] {
        maintain_rows(from, a.y0, a.y1, true);
    }
    if owned[to] {
        maintain_rows(to, a.y0, a.y1, true);
    }
    let n = (a.x1 - a.x0) as usize * 4;
    for y in a.y0..a.y1 {
        let at = (y as usize * 720 + a.x0 as usize) * 4;
        sys::copy_words((surface(to) + at) as *mut u8, (surface(from) + at) as *const u8, n);
    }
}

/// Before writing x0..x1 of rows y0..y1 (and perhaps more) of a frame: the
/// back surface's address, with what it lacked of the latest frame carried
/// over from the other; None while Display still reads it (ask again later).
pub fn target(x0: u32, y0: u32, x1: u32, y1: u32) -> Option<usize> {
    wait_back_ready(true)?;
    settle_back();
    let f = flip();
    let idx = f.begin(Area::new(x0, y0, x1, y1), |from, to, a| {
        copy_carried_area(from, to, a);
        dirtied(to, a.y0, a.y1);
    })?;
    unsafe {
        (*core::ptr::addr_of_mut!(OPEN_CLEAN))[idx] = None;
        (*core::ptr::addr_of_mut!(OPEN_FLUSHED))[idx] = false;
    }
    let owned = unsafe { &mut *core::ptr::addr_of_mut!(GPU_OWNED) };
    if owned[idx] {
        clean_invalidate_surface(idx);
        owned[idx] = false;
        all_clean(idx);
    }
    Some(surface(idx))
}

/// Acquire the back surface index for a zero-copy GPU DMA write
/// covering `x0..x1`, rows `y0..y1`, managing CPU/GPU cache handoff safely.
pub fn target_gpu_rect(x0: u32, y0: u32, x1: u32, y1: u32) -> Option<usize> {
    wait_back_ready(false)?;
    settle_back();
    let mut carried = Area::EMPTY;
    let idx = flip().begin(Area::new(x0, y0, x1, y1), |from, to, a| {
        copy_carried_area(from, to, a);
        carried = carried.union(a);
    })?;
    gpu_owned(idx, y0, y1, carried);
    Some(idx)
}

/// The back surface is about to be drawn into: a picture of a game there goes
/// back to its target (gpu.rs `settle`).
fn settle_back() {
    let b = flip().back;
    super::gpu::settle(b);
    // (Its draw failed, and the surface is left alone: another one then.)
    if flip().back != b {
        super::gpu::settle(flip().back);
    }
}

/// Surface `idx` is the GPU's to write, rows y0..y1: the processor wrote the
/// rows `carried`.
fn gpu_owned(idx: usize, y0: u32, y1: u32, carried: Area) {
    unsafe {
        (*core::ptr::addr_of_mut!(OPEN_CLEAN))[idx] = None;
        (*core::ptr::addr_of_mut!(OPEN_FLUSHED))[idx] = false;
    }
    let owned = unsafe { &mut *core::ptr::addr_of_mut!(GPU_OWNED) };
    if !owned[idx] {
        clean_invalidate_surface(idx);
        owned[idx] = true;
        all_clean(idx);
    } else if cfg!(fogona_board) {
        // The GPU's already. Carried rows written by the processor are cleaned
        // + invalidated to memory, and Display may have cached rows GPU will
        // overwrite (`services/display/process.rs` `open_surface`).
        if !carried.is_empty() {
            maintain_rows(idx, carried.y0, carried.y1, true);
        }
        maintain_rows(idx, y0, y1, true);
        all_clean(idx);
    }
}

/// Acquire the back surface index for a zero-copy GPU DMA blit into
/// rows `y0..y1`, cleaning+invalidating once when transitioning from CPU draws.
pub fn target_gpu(y0: u32, y1: u32) -> Option<usize> {
    target_gpu_rect(0, y0, 720, y1)
}

/// The back surface, for a picture the GPU draws straight into it (gpu.rs
/// `ioctl_play`): only if a new frame may be started there now. Never waits,
/// and never takes one that Display reads. It may be handed over later only
/// (`may_show`).
#[cfg(fogona_vulkan)]
pub fn free() -> Option<usize> {
    if !flip().ready {
        ask();
    }
    flip().free()
}
/// The frame of rows y0..y1 begun in the surface that `free` named.
#[cfg(fogona_vulkan)]
pub fn target_early(y0: u32, y1: u32) -> Option<usize> {
    let mut carried = Area::EMPTY;
    let idx = flip().begin_early(Area::new(0, y0, 720, y1), |from, to, a| {
        copy_carried_area(from, to, a);
        carried = carried.union(a);
    })?;
    gpu_owned(idx, y0, y1, carried);
    Some(idx)
}
/// Whether the open frame may be handed over now.
#[cfg(fogona_vulkan)]
pub fn may_show() -> bool {
    wait_back_ready(false).is_some()
}
#[cfg(fogona_vulkan)]
pub fn back() -> usize {
    flip().back
}
/// Another free surface; `take_spare` draws the next frame into it.
#[cfg(fogona_vulkan)]
pub fn spare() -> Option<usize> {
    if !flip().ready {
        ask();
    }
    flip().spare()
}
#[cfg(fogona_vulkan)]
pub fn take_spare() {
    flip().take_spare();
}
/// The GPU failed in the open frame's surface (flip.rs `lose`), or finished a
/// later draw.
#[cfg(fogona_vulkan)]
pub fn failed(failed: bool) {
    if failed { flip().lose() } else { flip().found() }
}
/// The frame begun for rows y0..y1 by `target_gpu` will not be shown.
#[cfg(fogona_vulkan)]
pub fn abandon(y0: u32, y1: u32) {
    flip().abandon(Area::new(0, y0, 720, y1));
}
/// What surface `buf`'s first and last page have besides its rows is zero, in
/// memory. Before a game's GPU gets those pages: nobody else's bytes are there.
#[cfg(fogona_vulkan)]
pub fn clear_edges(buf: usize) {
    const PAGE: usize = 4096;
    let (first, end) = (surface(buf), surface(buf) + 720 * LINES as usize * 4);
    for (a, b) in [(first & !(PAGE - 1), first), (end, end.next_multiple_of(PAGE))] {
        unsafe { core::ptr::write_bytes(a as *mut u8, 0, b - a) };
        clean_invalidate(a, b);
    }
}
/// A pixel the GPU wrote.
#[cfg(fogona_vulkan)]
pub fn pixel(buf: usize, x: u32, y: u32) -> u32 {
    maintain_rows(buf, y, y + 1, true);
    unsafe { ((surface(buf) + (y * 720 + x) as usize * 4) as *const u32).read_volatile() }
}

/// Record that `flip().back` holds the complete frame of `(pid, presents, shown)`.
pub fn mark_clean_current(pid: u32, presents: u32, shown: u32) {
    // (with the edge over it, it is not the app's frame: never the picture of an app on its way)
    if top().is_some() {
        return;
    }
    let b = flip().back;
    unsafe {
        (*core::ptr::addr_of_mut!(OPEN_CLEAN))[b] = Some((pid, presents, shown));
    }
}

/// Whether the surface that `target()` will build upon already holds a
/// complete, unmodified frame of `(pid, shown)` (either the currently open
/// back surface, or `flip().latest` when starting a fresh frame).
pub fn carried_clean_for(pid: u32, shown: u32) -> bool {
    let f = flip();
    let clean = unsafe { &*core::ptr::addr_of!(OPEN_CLEAN) };
    let src = if f.is_open() { Some(f.back) } else { f.latest };
    src.is_some_and(|b| b < SURFACES && matches!(clean[b], Some((p, _, s)) if p == pid && s == shown))
}

/// Return the `OPEN_SURFACE` index already holding a complete,
/// unmodified copy of `(pid, presents, shown)` if still intact.
pub fn find_clean_surface(pid: u32, presents: u32, shown: u32) -> Option<usize> {
    let clean = unsafe { &*core::ptr::addr_of!(OPEN_CLEAN) };
    (0..SURFACES).find(|&i| clean[i] == Some((pid, presents, shown)))
}

/// Push any pending CPU writes on `OPEN_SURFACE[buf]` out to DRAM before the
/// GPU stages directly from `OPEN_SURF_PA[buf]`.
pub fn clean_for_gpu_read(buf: usize) {
    let b = buf;
    let owned = unsafe { &*core::ptr::addr_of!(GPU_OWNED) };
    let flushed = unsafe { &mut *core::ptr::addr_of_mut!(OPEN_FLUSHED) };
    if !owned[b] && !flushed[b] {
        maintain_rows(b, 0, LINES, false);
        flushed[b] = true;
    }
}

/// Clean and invalidate CPU cache lines for `buf` after using the GPU-owned
/// back surface as a temporary CPU bounce buffer before GPU staging/draw.
pub fn clean_invalidate_back(buf: usize) {
    clean_invalidate_surface(buf);
    unsafe {
        (*core::ptr::addr_of_mut!(OPEN_FLUSHED))[buf] = true;
    }
}

/// Transition an already-acquired GPU back buffer (`target_gpu_rect`) to CPU
/// ownership if GPU compositing falls back to CPU `render_motion`.
pub fn fallback_cpu_target(buf: usize) -> usize {
    let owned = unsafe { &mut *core::ptr::addr_of_mut!(GPU_OWNED) };
    if owned[buf] {
        clean_invalidate_surface(buf);
        owned[buf] = false;
        all_clean(buf);
    }
    unsafe {
        (*core::ptr::addr_of_mut!(OPEN_CLEAN))[buf] = None;
        (*core::ptr::addr_of_mut!(OPEN_FLUSHED))[buf] = false;
    }
    surface(buf)
}

/// x0..x1 of rows y0..y1 of the back surface were written (after `target`;
/// or by the GPU, after `target_gpu`: those rows are in memory).
pub fn wrote(x0: u32, y0: u32, x1: u32, y1: u32) {
    // Everything that is ever written ends here: apps' frames, the GPU's, a movement's. The top
    // edge goes over it last.
    compose_top(x0, y0, x1, y1);
    record(x0, y0, x1, y1);
}

fn record(x0: u32, y0: u32, x1: u32, y1: u32) {
    let f = flip();
    let b = f.back;
    let gpu = unsafe { (*core::ptr::addr_of!(GPU_OWNED))[b] };
    if !gpu {
        dirtied(f.back, y0, y1);
    }
    unsafe {
        (*core::ptr::addr_of_mut!(OPEN_CLEAN))[b] = None;
        (*core::ptr::addr_of_mut!(OPEN_FLUSHED))[b] = gpu;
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

/// A movement's frame: x0..x1 of rows y0..y1 are fresh. Strips of 64 rows and more are handed over
/// at full width, so Display can copy them with the GPU; what lies beside the fresh columns was
/// carried over from the other surface, the edge on it already.
pub fn mark_motion(x0: u32, y0: u32, x1: u32, y1: u32) {
    mark_dirty(x0, y0, x1, y1);
    unsafe { *core::ptr::addr_of_mut!(MOVES) = true };
    if y1 >= y0 + 64 {
        record(0, y0, 720, y1);
    }
}

/// How long Display takes with a movement's frame (ns): the most of the last ones. (It cleans all of it out of the cache and prints the band:
/// 2 ms on the Moto G Play 2024.)
static mut SHOWING: u64 = 2_000_000;
pub fn showing() -> u64 {
    unsafe { SHOWING }
}

/// Discard any pending `show_drawn` flag (e.g. when `flush_present` takes
/// over the back surface on a landing frame).
pub fn clear_drawn() {
    unsafe {
        *core::ptr::addr_of_mut!(DRAWN) = false;
        *core::ptr::addr_of_mut!(DRAWN_SINCE) = 0;
        *core::ptr::addr_of_mut!(MOVES) = false;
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
                return false;
            }
        }
    }
    let gpu_dma = unsafe { (*core::ptr::addr_of!(GPU_OWNED))[flip().back & 1] };
    let moves = unsafe { *core::ptr::addr_of!(MOVES) };
    let page = if moves { 2 } else { unsafe { PAGE } };
    clear_drawn();
    let began = sys::now_ns();
    show_with_flags(gpu_dma, page);
    if page == 2 {
        let took = sys::now_ns().saturating_sub(began).min(4_000_000);
        unsafe { SHOWING = took.max(SHOWING - SHOWING / 32) };
    }
    true
}

/// Whether Display double-buffers hardware scanout pages (`SCANOUT[0/1]`).
static mut DOUBLE_BUFFERED: bool = false;

pub fn double_buffered() -> bool {
    unsafe { DOUBLE_BUFFERED }
}

fn answered(r: &Message) {
    if r.data[3] == ANSWERED {
        flip().answered(Told::read(&r.data), r.data[2] != 0);
        unsafe { DOUBLE_BUFFERED = r.data[4] != 0 };
    }
}

/// Ask Display which surface to draw into next (SCREEN_BACK).
pub fn ask() {
    let r = services::call(services::display::EXECUTE_SCREEN_BACK.of(0));
    super::trusted_ui::note_word(r.value);
    answered(&r);
}

/// Hand the frame drawn into the back surface over to Display (SCREEN_SHOW,
/// naming every row written, carried ones included). Some(microseconds
/// Display took) if it showed it; None if it showed nothing (system UI
/// covers the screen, the runtime is not in front, or nothing was drawn).
/// Display keeps it either way: it is the latest frame.
pub fn show() -> Option<u32> {
    show_with_flags(false, unsafe { PAGE })
}

/// Hand a GPU-DMA-written back surface to Display (`m.data[1] = 1` tells
/// Display the rows are already in DRAM so it can skip CPU cache clean).
pub fn show_gpu() -> Option<u32> {
    show_with_flags(true, unsafe { PAGE })
}

fn show_with_flags(gpu_dma: bool, page: u8) -> Option<u32> {
    let (buf, a) = flip().commit()?;
    // Whatever the runtime drew itself goes with it. Were the mark left, the
    // next frame, a game's that the GPU still draws, would be shown for it.
    clear_drawn();
    // Fogona: a surface whose every row is in memory (`clean_back`) needs no
    // clean in Display either (the same word: its rows are in DRAM).
    #[cfg(fogona_beam)]
    let gpu_dma = gpu_dma || unclean().is_clean(buf);
    let mut m = super::services::display::EXECUTE_SCREEN_SHOW.of(a.x0 | a.y0 << 16);
    m.set_arg(a.x1 | a.y1 << 16);
    m.data_mut()[0] = buf as u8;
    m.data_mut()[1] = gpu_dma as u8;
    [m.data_mut()[2], m.data_mut()[4]] = top().as_ref().map_or(if unsafe { TOP_RUNS } { super::toplayer::BAND_REST } else { 0 }, |t| t.band).to_le_bytes();
    m.data_mut()[3] = page;
    let r = services::call(m);
    super::trusted_ui::note_word(r.value);
    answered(&r);
    (r.op == OK).then_some(r.arg)
}
