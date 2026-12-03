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
//! (two full 720 x 1600 surfaces, `present_open`); the system's own drawing
//! (the band and the trusted UI, ui.rs) goes through `finish` too.
//!
//! The Open Runtime's two surfaces. It draws a frame into one (its back
//! surface) and hands it over with SHOW; that one becomes the front surface,
//! which Display copies into scanout or shows as the hardware layer
//! (planes.rs), and the runtime draws its next frame into the other. With the
//! layer on, the handed-over surface waits (`pending`) until the display
//! engine has finished reading the frame (`frame_done`, the end-of-frame
//! interrupt), and only then is the layer pointed at it and the old front
//! given back: the panel never reads a surface the runtime is drawing into.
//! `back` says which surface the runtime may draw into and whether it may
//! now (runtime/open/flip.rs keeps its side).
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
    /// Copy rectangle `r` of the Open Runtime's surface `buf` (0 or 1;
    /// 720 x 1600, the same coordinates) to scanout.
    fn open_rows(&mut self, _buf: usize, _r: Rect) {}
    /// Record whether Open Runtime surface `buf` was written directly in DRAM
    /// by GPU DMA (skipping CPU cache clean before hardware A2D blit).
    fn set_open_gpu_dma(&mut self, _buf: usize, _gpu_dma: bool) {}
    /// Optional hardware 2D blit of rectangle `r` from Open surface `buf`
    /// directly to scanout. Returns true if handled; false falls back to CPU.
    fn blit_open(&mut self, _buf: usize, _r: Rect) -> bool {
        false
    }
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
    /// Show the Open Runtime's surface `buf` on rows `rows` of the screen as
    /// that layer (Some), or stop showing it (None). With the layer on
    /// already, only its surface changes: called at the end of a frame.
    /// False: it did not happen.
    fn open_layer(&mut self, _rows: Option<Rect>, _buf: usize) -> bool {
        false
    }
    /// Rectangle `r` of the Open Runtime's surface `buf` (mapped cached) back
    /// to memory, where the layer reads it.
    fn clean_open(&mut self, _buf: usize, _r: Rect) {}
    /// Signal the end of the display engine's next frame (`frame_done`), or
    /// stop: asked for only while a surface waits to be shown.
    fn want_frame_done(&mut self, _on: bool) {}
    /// Set panel backlight brightness (0..=100 percent; 0 turns backlight off).
    fn set_brightness(&mut self, _percent: u8) {}
}

/// What the Open Runtime may draw into: its back surface, and whether
/// Display reads it in no way now (false: the frame before waits for the
/// end of the panel's frame; ask again). `layer`: the front surface is the
/// hardware layer (the runtime need not wait for the beam before SHOW).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Back {
    pub buf: usize,
    pub ready: bool,
    pub layer: bool,
}

/// A surface handed over with the layer on waits this many counter ticks
/// per millisecond (two frames) at most for the end of the panel's frame:
/// without it (no interrupt), it is shown at the next request anyway.
pub const FLIP_LATE_MS: u32 = 34;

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
    /// The Open Runtime's surface with its latest frame shown (copied, or on
    /// the layer); None until it hands one over.
    pub front: Option<usize>,
    /// A surface handed over while the layer shows `front`, and the counter
    /// when it was: shown at the end of the panel's frame.
    pub pending: Option<(usize, u32)>,
    /// Surfaces put on the layer at the end of a frame, and those put on it
    /// late, without the end-of-frame signal (FLIP_LATE_MS).
    pub flips: u32,
    pub late_flips: u32,
    /// The client's rows under the band changed and wait for the band to be printed over
    /// them (`recopy_top`, then the band, at once: never one without the other).
    pub top_wanted: bool,
    /// How far down the band's print reaches over the app (the band, or the agent's edge).
    pub top_rows: u32,
    /// Rows and columns the system draws over the app (the power key's droplet): the app's
    /// pixels there are copied by the processor and the droplet drawn over them at once.
    pub overlay: Rect,
    pub overlay_wanted: bool,
    /// The overlay's own print gives its pixels back (the agent's screen as the liquid's
    /// outline): the composition leaves them to it rather than copying them bare first.
    pub overlay_own: bool,
}

impl Compositor {
    pub const fn new() -> Compositor {
        Compositor {
            scene: Scene::new(),
            budget: Budget::new(),
            layer: None,
            layer_client: 0,
            layer_frames: 0,
            front: None,
            pending: None,
            flips: 0,
            late_flips: 0,
            top_wanted: false,
            top_rows: 0,
            overlay: Rect::new(0, 0, 0, 0),
            overlay_wanted: false,
            overlay_own: false,
        }
    }

    /// The surface the Open Runtime may draw into (the one Display neither
    /// copies from nor shows), and whether it may now.
    pub fn back(&self) -> Back {
        let shown = self.pending.map(|(b, _)| b).or(self.front).unwrap_or(1);
        Back { buf: 1 - shown, ready: self.pending.is_none(), layer: self.layer.is_some() }
    }

    /// The Open Runtime handed over surface `buf` with its next frame.
    fn hand_over(&mut self, hw: &mut impl Hardware, buf: usize) {
        match self.layer {
            // On the layer at the end of the panel's frame; the layer reads
            // the front surface until then.
            Some(_) if self.front != Some(buf) => {
                self.pending = Some((buf, hw.ticks()));
                hw.want_frame_done(true);
            }
            // Copied (or a client that drew into the surface on the layer).
            _ => {
                self.front = Some(buf);
                if self.pending.take().is_some() {
                    hw.want_frame_done(false);
                }
            }
        }
    }

    /// The display engine finished reading a frame (its interrupt), or
    /// `late`: a surface waited FLIP_LATE_MS without one. The surface handed
    /// over goes on the layer now and the old front is the runtime's again.
    /// True if one did.
    pub fn frame_done(&mut self, hw: &mut impl Hardware, late: bool) -> bool {
        let Some((buf, since)) = self.pending else { return false };
        if late && hw.ticks().wrapping_sub(since) < FLIP_LATE_MS * hw.ticks_per_ms() {
            return false;
        }
        self.pending = None;
        if let Some(r) = self.layer {
            hw.open_layer(Some(r), buf);
        }
        hw.want_frame_done(false);
        self.front = Some(buf);
        self.flips = self.flips.wrapping_add(1);
        if late {
            self.late_flips = self.late_flips.wrapping_add(1);
        }
        true
    }

    /// Turn the hardware layer on or off as the scene now allows
    /// (planes::open_layer_rows for the Open Runtime, `open`; 0 when the
    /// caller knows it is not in front: the layer goes). Before
    /// anything is drawn for a change of scene: off before a built-in app,
    /// the lock screen or the pad is drawn in scanout under it, and on only
    /// once what the panel will read of the surface is in memory.
    pub fn sync_layer(&mut self, hw: &mut impl Hardware, open: u32) {
        let shown = self.front.is_some() || self.pending.is_some();
        let want = if hw.has_open_layer() && shown { planes::open_layer_rows(&self.scene, open) } else { None };
        if want == self.layer {
            return;
        }
        if let Some(old) = self.layer.take() {
            hw.open_layer(None, 0);
            // A surface waiting for the end of the frame is the latest: it is
            // what is copied now, and the runtime may draw into the other.
            if let Some((buf, _)) = self.pending.take() {
                hw.want_frame_done(false);
                self.front = Some(buf);
            }
            // Scanout under the layer was not kept up: it holds whatever was
            // drawn there before (the lock screen, another app). While the
            // client is still in front and the screen on, its rows get what
            // the layer showed an instant ago, from its surface, so scanout
            // is what the copy would have left. Also when system UI is about
            // to cover them: a prompt over an app draws only its box, and
            // around it the panel shows scanout.
            let rows = old.intersect(&self.scene.client_rows());
            let still = want.is_none() && self.scene.front() == self.layer_client && self.scene.is_on() && !rows.is_empty();
            if let (true, Some(buf)) = (still, self.front) {
                let t0 = hw.ticks();
                copy_open(hw, buf, rows);
                self.record(hw, t0, rows.area(), rows.y0, rows.y1, false);
            }
        }
        if let (Some(r), Some(buf)) = (want, self.front) {
            hw.clean_open(buf, r);
            if hw.open_layer(Some(r), buf) {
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
        if self.layer.take().is_some() {
            hw.open_layer(None, 0);
            if let Some((buf, _)) = self.pending.take() {
                hw.want_frame_done(false);
                self.front = Some(buf);
            }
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

    /// The Open Runtime (`client`, with its full-size surfaces) drew a frame
    /// into surface `buf`, of which `r` changed, and hands it over (whether
    /// or not anything of it may be shown now: it is the latest, and the
    /// rows come from it when they may). Who is in front is not the client's
    /// to say: `scene.set_front` is called for it when Runtime has put it
    /// there (server.rs).
    pub fn present_open(&mut self, hw: &mut impl Hardware, client: u32, r: Rect, buf: usize) -> Result<Rect, Refusal> {
        if buf > 1 {
            return Err(Refusal::Invalid);
        }
        if client == 0 || self.scene.front() != client {
            self.hand_over(hw, buf);
            return Err(Refusal::NotFront);
        }
        if self.scene.scale() != (1, 1) {
            return Err(Refusal::Invalid);
        }
        self.hand_over(hw, buf);
        let shown = self.scene.submit(client, r)?;
        self.sync_layer(hw, client);
        self.compose_open(hw);
        Ok(shown)
    }

    /// Draw every damaged client row from the Open Runtime's front surface
    /// (never a system row: each rectangle is cut to the client's region
    /// first). With the layer on, the rows of the surface waiting to go on
    /// it are cleaned to memory instead.
    pub fn compose_open(&mut self, hw: &mut impl Hardware) {
        let Some(buf) = self.pending.map(|(b, _)| b).or(self.front) else {
            // Nothing handed over yet: scanout keeps what it shows.
            self.scene.damage.clear();
            return;
        };
        let t0 = hw.ticks();
        let allowed = self.scene.client_region();
        let (mut pixels, mut lo, mut hi) = (0, H, 0);
        // The layer shows the surface itself: its changed rows need only
        // reach memory (Display's clean), and scanout is not written.
        let layer = self.layer.filter(|l| *l == allowed);
        // under the band the rows are left for the band's own step (`recopy_top`), which
        // copies them and prints the band over them at once
        let under = layer.is_none() && self.scene.under();
        let band = self.scene.band_rows().max(self.top_rows);
        for i in 0..self.scene.damage.len() {
            let mut r = self.scene.damage.rect(i).intersect(&allowed);
            if under && r.y0 < band {
                self.top_wanted |= !r.is_empty();
                r = r.intersect(&Rect::new(0, band, W, H));
            }
            if r.is_empty() {
                continue;
            }
            // the rows the droplet stands on are copied by the processor (never the GPU's copy:
            // the droplet is drawn over them by the processor right after)
            let ov = self.overlay;
            if layer.is_none() && !ov.is_empty() && r.y0 < ov.y1 && ov.y0 < r.y1 {
                self.overlay_wanted = true;
                let mid = Rect::new(r.x0, r.y0.max(ov.y0), r.x1, r.y1.min(ov.y1));
                for part in [Rect::new(r.x0, r.y0, r.x1, mid.y0), Rect::new(r.x0, mid.y1, r.x1, r.y1)] {
                    if !part.is_empty() {
                        copy_open(hw, buf, part);
                    }
                }
                if self.overlay_own {
                    // only beside it: under it the overlay's print gives the pixels back
                    for side in [Rect::new(mid.x0, mid.y0, mid.x1.min(ov.x0), mid.y1), Rect::new(mid.x0.max(ov.x1), mid.y0, mid.x1, mid.y1)] {
                        if side.x0 < side.x1 {
                            copy_rows(hw, buf, side);
                        }
                    }
                } else {
                    copy_rows(hw, buf, mid);
                }
                pixels += r.area();
                lo = lo.min(r.y0);
                hi = hi.max(r.y1);
                continue;
            }
            if layer.is_some() {
                hw.clean_open(buf, r);
                pixels += r.area();
                continue;
            }
            copy_open(hw, buf, r);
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

    /// The app's own pixels on rows `0..rows` again, from its surface (the band is drawn
    /// over them anew: what was drawn there before must not show through twice).
    pub fn recopy_top(&mut self, hw: &mut impl Hardware, rows: u32) -> bool {
        let Some(buf) = self.pending.map(|(b, _)| b).or(self.front) else { return false };
        let r = Rect::new(0, 0, W, rows.min(H));
        let t0 = hw.ticks();
        // by the processor, never the GPU's copy: the band is printed over these rows by the
        // processor right after, reading what is under it
        copy_rows(hw, buf, r);
        self.top_wanted = false;
        self.finish(hw, t0, r.area(), 0, r.y1);
        true
    }

    /// There is a surface of the app's to give rows back from.
    pub fn has_surface(&self) -> bool {
        self.pending.is_some() || self.front.is_some()
    }

    /// The app's own pixels in `r` again, by the processor (the droplet is drawn over them).
    pub fn recopy(&mut self, hw: &mut impl Hardware, r: Rect) -> bool {
        let Some(buf) = self.pending.map(|(b, _)| b).or(self.front) else { return false };
        let r = r.intersect(&SCREEN);
        if r.is_empty() {
            return false;
        }
        copy_rows(hw, buf, r);
        true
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
            hw.open_layer(None, 0);
            if let Some((buf, _)) = self.pending.take() {
                hw.want_frame_done(false);
                self.front = Some(buf);
            }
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

/// Rectangle `r` of the Open Runtime's surface `buf` into scanout and to
/// memory, OPEN_BAND rows at a time.
fn copy_open(hw: &mut impl Hardware, buf: usize, r: Rect) {
    if hw.blit_open(buf, r) {
        return;
    }
    copy_rows(hw, buf, r);
}

/// The same by the processor, OPEN_BAND rows at a time.
fn copy_rows(hw: &mut impl Hardware, buf: usize, r: Rect) {
    let mut y = r.y0;
    while y < r.y1 {
        let end = (y + OPEN_BAND).min(r.y1);
        hw.open_rows(buf, Rect::new(r.x0, y, r.x1, end));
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
