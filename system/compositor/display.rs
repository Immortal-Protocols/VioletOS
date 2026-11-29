//! The compositor: the one process that writes scanout for clients. The
//! Display process (services/display/process.rs) is this code over the real
//! framebuffer; the host tests run it over arrays.
//!
//! A client's present goes scene.rs `submit` (which rows may change), then
//! one composition: every damaged rectangle is drawn from the client's
//! surface with the blits in blit.rs, the rows written are cleaned to memory
//! for the display engine, the changed rows are published for the QEMU
//! viewer, and the time it took is recorded against the frame budget. The
//! clients are the built-in apps (240 x 400, scaled) and the Open Runtime
//! (a full 720 x 1600 surface, `present_open`); the system's own drawing
//! (the band and the trusted UI, ui.rs) goes through `finish` too.
use super::blit;
use super::planes;
use super::scene::{Budget, Rect, Refusal, Scene, H, SCREEN, STATS_WORDS, W};

/// Visible pixels, and the words after them that the panel never shows (the
/// last scanout frame is mapped whole).
pub const PIXELS: usize = (W * H) as usize;
pub const TAIL_WORDS: usize = 32;
/// In the tail: the QEMU viewer's dirty record (magic, first and last changed
/// row, a sequence number and the sequence the viewer has copied; the Open
/// Runtime keeps the same one, runtime/open/scanout.rs), then the frame
/// budget record (scene.rs `Budget::words`).
const DIRTY_MAGIC: u32 = 0x5452_4944; // "DIRT"
pub const STATS_AT: usize = 16;

/// A built-in app's surface, in its own pixels.
pub const CLASSIC_W: usize = 240;
pub const CLASSIC_H: usize = 400;
/// Each of its pixels is three screen pixels wide and four high.
const CLASSIC_SX: u32 = W / CLASSIC_W as u32;
const CLASSIC_SY: u32 = H / CLASSIC_H as u32;

pub trait Hardware {
    /// Row `y` of built-in app `client`'s surface.
    fn classic_row(&mut self, client: u32, y: usize, out: &mut [u32; CLASSIC_W]);
    /// Scanout: PIXELS pixels, then TAIL_WORDS words.
    fn scanout(&mut self) -> &mut [u32];
    /// A wrapping counter and its rate.
    fn ticks(&mut self) -> u32;
    fn ticks_per_ms(&mut self) -> u32;
    /// Copy rectangle `r` of the Open Runtime's surface (720 x 1600, the
    /// same coordinates) to scanout.
    fn open_rows(&mut self, _r: Rect) {}
    /// Rows y0..y1 of scanout were written: write them back to memory, where
    /// the display engine reads them (scanout is mapped cached).
    fn clean(&mut self, _y0: u32, _y1: u32) {}
    /// The system font's columns for a character (src/glyphs.h), if it has one.
    fn glyph(&self, _c: u8) -> Option<[u8; 5]> {
        None
    }
    /// The board can show the Open Runtime's surface as a hardware layer
    /// over scanout (planes.rs). Without one, its rows are copied.
    fn has_open_layer(&mut self) -> bool {
        false
    }
    /// Show the Open Runtime's surface on rows `rows` of the screen as that
    /// layer (Some), or stop showing it (None). False: it did not happen.
    fn open_layer(&mut self, _rows: Option<Rect>) -> bool {
        false
    }
    /// Rectangle `r` of the Open Runtime's surface (mapped cached) back to
    /// memory, where the layer reads it.
    fn clean_open(&mut self, _r: Rect) {}
}

/// The Open Runtime's rows are copied and cleaned to memory this many at a
/// time: it checked the beam just before it asked (runtime/open/scanout.rs),
/// and each band must reach DRAM well ahead of the panel.
pub const OPEN_BAND: u32 = 16;

pub struct Compositor {
    pub scene: Scene,
    pub budget: Budget,
    /// The rows the Open Runtime's surface is shown on as a hardware layer
    /// (planes.rs), or None: its rows are copied into scanout.
    pub layer: Option<Rect>,
    layer_client: u32,
    /// Compositions that cleaned the surface for the layer instead of
    /// copying it.
    pub layer_frames: u32,
}

impl Compositor {
    pub const fn new() -> Compositor {
        Compositor { scene: Scene::new(), budget: Budget::new(), layer: None, layer_client: 0, layer_frames: 0 }
    }

    /// Turn the hardware layer on or off as the scene now allows
    /// (planes::open_layer_rows for the Open Runtime, `open`; 0 when the
    /// caller knows it is not in front: the layer goes). Before
    /// anything is drawn for a change of scene: off before a built-in app,
    /// the lock screen or the pad is drawn in scanout under it, and on only
    /// once what the panel will read of the surface is in memory.
    pub fn sync_layer(&mut self, hw: &mut impl Hardware, open: u32) {
        let want = if hw.has_open_layer() { planes::open_layer_rows(&self.scene, open) } else { None };
        if want == self.layer {
            return;
        }
        if let Some(old) = self.layer.take() {
            hw.open_layer(None);
            // Scanout under the layer was not kept up: it holds whatever was
            // drawn there before (the lock screen, another app). While the
            // client is still in front and the screen on, its rows get what
            // the layer showed an instant ago, from its surface, so scanout
            // is what the copy would have left. Also when system UI is about
            // to cover them: a prompt over an app draws only its box, and
            // around it the panel shows scanout.
            let rows = old.intersect(&self.scene.client_rows());
            if want.is_none() && self.scene.front() == self.layer_client && self.scene.is_on() && !rows.is_empty() {
                let t0 = hw.ticks();
                copy_open(hw, rows);
                self.record(hw, t0, rows.area(), rows.y0, rows.y1, false);
            }
        }
        if let Some(r) = want {
            hw.clean_open(r);
            if hw.open_layer(Some(r)) {
                self.layer = Some(r);
                self.layer_client = open;
                // What was damaged in the client's rows is now read from the
                // surface itself; nothing else in `damage` is the client's to
                // compose.
                self.scene.damage.clear();
            }
        }
    }

    /// Built-in app `client` (in front: Runtime forwards a present from no
    /// other, runtime/process.rs) changed rows first..end of its surface.
    pub fn present_classic(&mut self, hw: &mut impl Hardware, client: u32, first: u32, end: u32) -> Result<Rect, Refusal> {
        // A built-in app repaints itself when it comes to the front, so the
        // rows it did not name stay as they are.
        if self.scene.front() != client || self.scene.scale() != (CLASSIC_SX, CLASSIC_SY) {
            self.scene.set_front(client, CLASSIC_SX, CLASSIC_SY)?;
            self.scene.damage.clear();
        }
        // The Open Runtime's layer goes before the app's rows are drawn under it.
        if let Some(_) = self.layer {
            hw.open_layer(None);
            self.layer = None;
        }
        let shown = self.scene.submit(client, Rect::new(0, first, CLASSIC_W as u32, end))?;
        let t0 = hw.ticks();
        let sy = CLASSIC_SY;
        let allowed = self.scene.client_region();
        let mut src = [0u32; CLASSIC_W];
        let mut line = [0u32; W as usize];
        let mut pixels = 0;
        for i in 0..self.scene.damage.len() {
            let r = self.scene.damage.rect(i).intersect(&allowed);
            // The surface row on screen row y, and how many more screen
            // rows show it.
            let (mut row, mut left) = (r.y0 / sy, 0);
            for y in r.y0..r.y1 {
                if left == 0 {
                    hw.classic_row(client, row as usize, &mut src);
                    blit::widen3(&mut line, &src);
                    left = (row + 1) * sy - y;
                    row += 1;
                }
                left -= 1;
                draw(hw, y, r.x0, r.x1, &line);
            }
            pixels += r.area();
        }
        self.scene.damage.clear();
        self.finish(hw, t0, pixels, shown.y0, shown.y1);
        Ok(shown)
    }

    /// The Open Runtime (`client`, with its full-size surface) changed `r`
    /// of it. Who is in front is not the client's to say: `scene.set_front`
    /// is called for it when Runtime has put it there (server.rs).
    pub fn present_open(&mut self, hw: &mut impl Hardware, client: u32, r: Rect) -> Result<Rect, Refusal> {
        if client == 0 || self.scene.front() != client {
            return Err(Refusal::NotFront);
        }
        if self.scene.scale() != (1, 1) {
            return Err(Refusal::Invalid);
        }
        let shown = self.scene.submit(client, r)?;
        self.sync_layer(hw, client);
        self.compose_open(hw);
        Ok(shown)
    }

    /// Draw every damaged client row from the Open Runtime's surface (never
    /// a system row: each rectangle is cut to the client's region first).
    pub fn compose_open(&mut self, hw: &mut impl Hardware) {
        let t0 = hw.ticks();
        let allowed = self.scene.client_region();
        let (mut pixels, mut lo, mut hi) = (0, H, 0);
        // The layer shows the surface itself: its changed rows need only
        // reach memory (Display's clean), and scanout is not written.
        let layer = self.layer.filter(|l| *l == allowed);
        for i in 0..self.scene.damage.len() {
            let r = self.scene.damage.rect(i).intersect(&allowed);
            if r.is_empty() {
                continue;
            }
            if layer.is_some() {
                hw.clean_open(r);
                pixels += r.area();
                continue;
            }
            copy_open(hw, r);
            pixels += r.area();
            lo = lo.min(r.y0);
            hi = hi.max(r.y1);
        }
        self.scene.damage.clear();
        if layer.is_some() {
            self.layer_frames = self.layer_frames.wrapping_add(1);
        }
        // Cleaned band by band above.
        self.record(hw, t0, pixels, lo, hi, false);
    }

    /// The system's own drawing: `r` filled with `color`, where it is the
    /// system's to draw (the band, or anywhere while the screen is covered).
    pub fn system_fill(&mut self, hw: &mut impl Hardware, r: Rect, color: u32) -> Rect {
        let r = self.scene.system_rect(r);
        if !r.is_empty() {
            let t0 = hw.ticks();
            for y in r.y0..r.y1 {
                if let Some(d) = hw.scanout().get_mut((y * W + r.x0) as usize..(y * W + r.x1) as usize) {
                    blit::fill(d, color);
                }
            }
            self.finish(hw, t0, r.area(), r.y0, r.y1);
        }
        r
    }

    /// The screen goes dark (the phone sleeps or wakes: the app in front
    /// draws again when it is shown).
    pub fn clear(&mut self, hw: &mut impl Hardware) {
        if self.layer.take().is_some() {
            hw.open_layer(None);
        }
        let t0 = hw.ticks();
        if let Some(d) = hw.scanout().get_mut(..PIXELS) {
            blit::fill(d, 0);
        }
        self.scene.damage.clear();
        self.finish(hw, t0, SCREEN.area(), 0, H);
    }

    /// A composition that began at counter reading t0 wrote `pixels` of
    /// rows y0..y1: clean them, tell the viewer, and record the cost.
    pub fn finish(&mut self, hw: &mut impl Hardware, t0: u32, pixels: u64, y0: u32, y1: u32) {
        self.record(hw, t0, pixels, y0, y1, true);
    }

    fn record(&mut self, hw: &mut impl Hardware, t0: u32, pixels: u64, y0: u32, y1: u32, clean: bool) {
        if y0 < y1 {
            if clean {
                hw.clean(y0, y1.min(H));
            }
            if let Some(tail) = hw.scanout().get_mut(PIXELS..) {
                mark_dirty(tail, y0, y1);
            }
        }
        let (t1, rate) = (hw.ticks(), hw.ticks_per_ms());
        self.budget.record(t0, t1, rate, pixels);
        let words = self.budget.words();
        if let Some(stats) = hw.scanout().get_mut(PIXELS + STATS_AT..PIXELS + STATS_AT + STATS_WORDS) {
            // The magic last: a reader that sees it sees a whole record.
            for (i, d) in stats.iter_mut().enumerate().skip(1) {
                unsafe { core::ptr::write_volatile(d, words[i % STATS_WORDS]) };
            }
            if let Some(d) = stats.first_mut() {
                unsafe { core::ptr::write_volatile(d, words[0]) };
            }
        }
    }
}

/// Rectangle `r` of the Open Runtime's surface into scanout and to memory,
/// OPEN_BAND rows at a time.
fn copy_open(hw: &mut impl Hardware, r: Rect) {
    let mut y = r.y0;
    while y < r.y1 {
        let end = (y + OPEN_BAND).min(r.y1);
        hw.open_rows(Rect::new(r.x0, y, r.x1, end));
        hw.clean(y, end);
        y = end;
    }
}

/// Columns x0..x1 of screen row `y`, from a row of 720 pixels.
fn draw(hw: &mut impl Hardware, y: u32, x0: u32, x1: u32, row: &[u32]) {
    let at = (y * W) as usize;
    if let (Some(d), Some(s)) = (hw.scanout().get_mut(at + x0 as usize..at + x1 as usize), row.get(x0 as usize..x1 as usize)) {
        blit::copy(d, s);
    }
}

/// Tell the QEMU viewer rows y0..y1 changed, merged with any it has not
/// copied yet. The viewer reads these words while they are written, so they
/// are written in this order and the sequence number last.
fn mark_dirty(tail: &mut [u32], y0: u32, y1: u32) {
    if tail.len() < 5 {
        return;
    }
    let dirty = tail.as_mut_ptr();
    unsafe {
        let (seq, seen) = (dirty.add(3).read_volatile(), dirty.add(4).read_volatile());
        let (mut a, mut b) = (y0, y1);
        if dirty.read_volatile() == DIRTY_MAGIC && seen != seq {
            a = a.min(dirty.add(1).read_volatile());
            b = b.max(dirty.add(2).read_volatile());
        }
        dirty.add(1).write_volatile(a);
        dirty.add(2).write_volatile(b.min(H));
        dirty.write_volatile(DIRTY_MAGIC);
        core::sync::atomic::fence(core::sync::atomic::Ordering::Release);
        dirty.add(3).write_volatile(seq.wrapping_add(1));
    }
}
