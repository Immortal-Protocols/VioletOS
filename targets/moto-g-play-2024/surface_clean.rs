//! Which rows of the Open Runtime's two surfaces may not be in memory yet
//! (runtime/open/scanout.rs, Moto G Play 2024 with the beam).
//!
//! Display copies a frame into scanout with the GPU (gpu.rs
//! blit_surface_to_scanout), which reads memory, not the processors' caches.
//! The runtime cleans a frame's rows before it reads the beam (`clean_back`)
//! and then tells Display, with SCREEN_SHOW's data[1], that the surface is in
//! memory, so Display copies at once without a clean of its own. Display
//! keeps that word for the surface while it is the front one and copies any
//! of its rows with the GPU on it, not only the frame's: the whole screen when
//! a cover or the agent's pour goes. So the word may be said only when every
//! row of the surface is in memory: every row the processor wrote since the
//! surface was last cleaned whole, of any earlier frame too (one copied by
//! Display's processor, narrow or short, and so never cleaned; one drawn
//! before the beam was believed; the runtime's own drawing shown without a
//! beam check), is kept here until it is cleaned.

/// The rows of each surface the processor wrote that may still be only in a
/// cache: y0..y1 (empty when y0 >= y1). At start all of them: nothing says
/// how the surfaces were first written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unclean {
    rows: [(u32, u32); 2],
}

impl Unclean {
    pub const fn new(lines: u32) -> Unclean {
        Unclean { rows: [(0, lines); 2] }
    }

    /// Rows y0..y1 of surface `buf` were written by the processor.
    pub fn dirtied(&mut self, buf: usize, y0: u32, y1: u32) {
        if y0 >= y1 {
            return;
        }
        let r = &mut self.rows[buf & 1];
        *r = if r.0 >= r.1 { (y0, y1) } else { (r.0.min(y0), r.1.max(y1)) };
    }

    /// Every row of surface `buf` is in memory (cleaned whole, or written
    /// only by the GPU since).
    pub fn all_clean(&mut self, buf: usize) {
        self.rows[buf & 1] = (0, 0);
    }

    /// The rows of surface `buf` to clean now (None: none); from then on
    /// they count as clean.
    pub fn take(&mut self, buf: usize) -> Option<(u32, u32)> {
        let r = core::mem::replace(&mut self.rows[buf & 1], (0, 0));
        (r.0 < r.1).then_some(r)
    }

    /// No row of surface `buf` may be only in a cache.
    pub fn is_clean(&self, buf: usize) -> bool {
        let r = self.rows[buf & 1];
        r.0 >= r.1
    }
}

/// Display copies a rectangle narrower than the screen, or shorter than
/// this, with the processor (services/display/process.rs `blit_open`), which
/// reads the surface through its cache: no clean is needed for it.
pub const GPU_ROWS: u32 = 64;

/// A frame that wrote columns x0..x1 of rows y0..y1 is one Display copies
/// with the GPU (the runtime cleans what is left of the surface first).
pub fn gpu_sized(x0: u32, y0: u32, x1: u32, y1: u32, width: u32) -> bool {
    x0 == 0 && x1 >= width && y1 >= y0 + GPU_ROWS
}
