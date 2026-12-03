//! Display's cached view of the Moto G Play 2024's scanout (FOGONA_CACHED_SCANOUT,
//! fogona_supervisor.h): which rows may still have lines in Display's data
//! cache when the GPU writes scanout behind it (services/display/process.rs).
//!
//! Display writes scanout through its cache and cleans and invalidates every
//! row it wrote (`clean`, DC CIVAC): afterwards no line of them is left. The
//! GPU's copy of the Open Runtime's rows (gpu.rs blit_surface_to_scanout)
//! writes memory directly. A line the cache still held over those rows, by
//! a speculative or prefetched read next to rows Display just drew, would be
//! read back stale (the band blends over what is there) or, half rewritten,
//! written back over the GPU's pixels. So after each GPU copy Display cleans
//! and invalidates the copied rows near the ones it touched since the last
//! such sweep: STRAY rows either side, more than a prefetch reaches (a 4 KiB
//! page is 1.4 rows). Kept as bands of BAND rows, so that rows touched far
//! apart (the band at the top, a print at the bottom) are swept apart, never
//! with every row between them; and only rows of the screen (a touch near
//! its foot is never kept as rows past it that no copy ever sweeps).

/// Rows either side of those Display touched that a stray line may sit in.
pub const STRAY: u32 = 16;
/// Rows of scanout (the GPU copies only these).
pub const ROWS: u32 = 1600;
/// Rows a band.
pub const BAND: u32 = 16;
const BANDS: u32 = ROWS.div_ceil(BAND);
const _: () = assert!(BANDS <= 128);

/// The bands of rows that may have lines in Display's cache: those it
/// touched (wrote or read) since its cache was last swept over them, STRAY
/// rows wider.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Touched {
    bands: u128,
}

/// The bands holding rows y0..y1 of the screen.
fn bands(y0: u32, y1: u32) -> u128 {
    let y1 = y1.min(ROWS);
    if y0 >= y1 {
        return 0;
    }
    run(y0 / BAND, (y1 - 1) / BAND + 1)
}

/// Bands b0..b1.
fn run(b0: u32, b1: u32) -> u128 {
    if b0 >= b1 {
        return 0;
    }
    let n = b1 - b0;
    (if n >= 128 { !0 } else { (1u128 << n) - 1 }) << b0
}

impl Touched {
    pub const fn new() -> Touched {
        Touched { bands: 0 }
    }

    pub fn is_empty(&self) -> bool {
        self.bands == 0
    }

    /// Whether row y may have lines in the cache.
    pub fn holds(&self, y: u32) -> bool {
        y < ROWS && self.bands >> (y / BAND) & 1 != 0
    }

    /// Display touched rows y0..y1.
    pub fn add(&mut self, y0: u32, y1: u32) {
        if y0 < y1 {
            self.bands |= bands(y0.saturating_sub(STRAY), y1.saturating_add(STRAY));
        }
    }

    /// The GPU wrote rows y0..y1: the runs of them to clean and invalidate
    /// now (none: no line of them can be in the cache). Bands wholly among
    /// them are forgotten; one they only part cover stays.
    pub fn swept(&mut self, y0: u32, y1: u32) -> Sweep {
        let y1 = y1.min(ROWS);
        let hit = self.bands & bands(y0, y1);
        if y0 < y1 {
            self.bands &= !(hit & run(y0.div_ceil(BAND), y1 / BAND));
        }
        Sweep { bands: hit, y0, y1 }
    }
}

/// Runs of rows to sweep, top down: (first row, end row), within the rows
/// the GPU wrote.
#[derive(Clone, Copy, Debug)]
pub struct Sweep {
    bands: u128,
    y0: u32,
    y1: u32,
}

impl Iterator for Sweep {
    type Item = (u32, u32);
    fn next(&mut self) -> Option<(u32, u32)> {
        if self.bands == 0 {
            return None;
        }
        let b0 = self.bands.trailing_zeros();
        let n = (!(self.bands >> b0)).trailing_zeros();
        self.bands &= !run(b0, b0 + n);
        Some(((b0 * BAND).max(self.y0), ((b0 + n) * BAND).min(self.y1)))
    }
}
