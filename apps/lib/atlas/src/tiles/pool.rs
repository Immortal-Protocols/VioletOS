//! Worker-owned pixel storage. Admission is bounded before painting, so
//! returning a layer never has to unmap its pixels during a frame.
use super::{ground, Canvas, Ground, Mask, Tile, Tones, Work, MARGIN, SIDE};
use std::sync::{
    atomic::{AtomicBool, Ordering::Relaxed},
    mpsc::{Receiver, RecvTimeoutError},
};
use std::time::Duration;
use violet::{device, Rect};

pub(super) const WIDE: i32 = SIDE * 3;

// Allow for a partially covered cell at each end of an unaligned view.
const fn span(pixels: usize) -> usize {
    (pixels + 2 * MARGIN as usize).div_ceil(SIDE as usize) + 1
}
const GRID: usize = span(device::W) * span(device::H);
// Current scale, previous scale and one replacement job. Fades borrow
// unused slots. All returns precede the next paint on the same FIFO, so
// the worker can always spend returned cells before allocating more.
pub(super) const CELL_BUDGET: usize = 3 * GRID;
const DELAY: Duration = Duration::from_secs(2);
const STEP: Duration = Duration::from_millis(100);

#[derive(Default)]
pub(super) struct Pool {
    cells: Vec<Canvas>,
    wide_mask: Option<Mask>,
    wide: Vec<Canvas>,
    // The opening frame (and possibly one inherited from the old cache)
    // is screen-sized. It cannot be reused as a grid cell.
    opening: Vec<Canvas>,
}

impl Pool {
    // Reuse a returned image and the wide work surface. The visible image
    // stays owned by the UI until its replacement has been accepted.
    pub fn wide(
        &mut self,
        area: Rect,
        z: f64,
        ground: &Ground,
        tones: &Tones,
        mut proceed: impl FnMut() -> bool,
    ) -> Option<Tile> {
        if !proceed() {
            return None;
        }
        let mask = self
            .wide_mask
            .get_or_insert_with(|| Mask::new(Rect::new(0, 0, WIDE, WIDE)));
        let spare = self.wide.pop();
        #[cfg(feature = "atlas-perf")]
        if spare.is_some() {
            count!(WIDE_REUSE, 1);
        } else {
            count!(WIDE_ALLOCATE, 1);
        }
        let mut image = spare.unwrap_or_else(|| Canvas::new(WIDE as usize, WIDE as usize));
        let bounds = image.bounds();
        let cam = Tile::camera(area, z);
        if !ground::paint_checked(&mut image, ground, &cam, tones, bounds, mask, &mut proceed) {
            // The next pass fills the entire image before painting features.
            self.wide.push(image);
            return None;
        }
        Some(Tile { at: area, image })
    }

    pub fn take(&mut self) -> Option<Canvas> {
        let cell = self.cells.pop();
        #[cfg(feature = "atlas-perf")]
        if cell.is_some() {
            count!(REUSE, 1);
        } else {
            count!(ALLOCATE, 1);
        }
        cell
    }

    pub fn recycle(&mut self, tiles: Vec<Tile>) {
        for tile in tiles {
            match (tile.at.width(), tile.at.height()) {
                (SIDE, SIDE) => self.cells.push(tile.image),
                (WIDE, WIDE) => self.wide.push(tile.image),
                _ => self.opening.push(tile.image),
            }
        }
        debug_assert!(self.cells.len() <= CELL_BUDGET);
    }

    fn warm_limit(&self) -> usize {
        // Keep one wide spare and charge both it and the mask to the reserve.
        GRID - 9 * (self.wide_mask.is_some() as usize + usize::from(!self.wide.is_empty()))
    }

    fn has_excess(&self) -> bool {
        !self.opening.is_empty() || self.wide.len() > 1 || self.cells.len() > self.warm_limit()
    }

    fn trim_one(&mut self, recent: &AtomicBool) -> bool {
        // Any frame, even a cache hit with no paint job, restarts the
        // quiet period. Never wait for the worker on the display thread.
        if recent.swap(false, Relaxed) {
            return false;
        }
        let buffer = if !self.opening.is_empty() {
            self.opening.pop()
        } else if self.wide.len() > 1 {
            self.wide.pop()
        } else if self.cells.len() > self.warm_limit() {
            self.cells.pop()
        } else {
            return false;
        };
        measure!(TRIM, drop(buffer));
        true
    }

    // A job interrupts either timeout. The first wait after a job is
    // always a full grace period, even if a trim was just in progress.
    pub fn next(&mut self, jobs: &Receiver<Work>, recent: &AtomicBool) -> Option<Work> {
        let mut delay = DELAY;
        recent.store(false, Relaxed);
        while self.has_excess() {
            match jobs.recv_timeout(delay) {
                Ok(job) => return Some(job),
                Err(RecvTimeoutError::Disconnected) => return None,
                Err(RecvTimeoutError::Timeout) => {
                    delay = if self.trim_one(recent) { STEP } else { DELAY };
                }
            }
        }
        jobs.recv().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use violet::Rect;
    fn cell(side: i32) -> Tile {
        Tile {
            at: Rect::new(0, 0, side, SIDE),
            image: Canvas::new(side as usize, SIDE as usize),
        }
    }
    #[test]
    fn overview_storage_is_separate_and_charged_to_the_warm_reserve() {
        let _look = crate::worn();
        let mut pool = Pool::default();
        let area = Rect::new(0, 0, WIDE, WIDE);
        let tones = Tones::now();
        let mut first = pool
            .wide(area, 0.1, &Ground::default(), &tones, || true)
            .unwrap();
        let addr = first.image.px.as_ptr();
        first.image.px.fill(!tones.land);
        pool.recycle(vec![first]);
        assert_eq!(pool.warm_limit(), 22);
        assert!(pool.take().is_none());
        let next = pool
            .wide(area, 0.1, &Ground::default(), &tones, || true)
            .unwrap();
        assert_eq!(next.image.px.as_ptr(), addr);
        assert!(next.image.px.iter().all(|&pixel| pixel == tones.land));
    }

    #[test]
    fn interrupted_overview_returns_its_pixels_and_restores_the_clip() {
        let _look = crate::worn();
        let mut pool = Pool::default();
        let area = Rect::new(0, 0, WIDE, WIDE);
        let tones = Tones::now();
        let mut data = Ground::default();
        data.parts
            .push(([-500., -500., 500., 500.], Default::default()));
        let mut checks = 0;
        assert!(pool
            .wide(area, 0.1, &data, &tones, || {
                checks += 1;
                checks < 4
            })
            .is_none());
        assert_eq!(pool.wide.len(), 1);
        let spare = &mut pool.wide[0];
        assert_eq!(spare.clip(), area);
        let ptr = spare.px.as_ptr();
        spare.px.fill(!tones.land);
        let next = pool
            .wide(area, 0.1, &Ground::default(), &tones, || true)
            .unwrap();
        assert_eq!(next.image.px.as_ptr(), ptr);
        assert!(next.image.px.iter().all(|&pixel| pixel == tones.land));
    }

    #[test]
    fn retired_grids_survive_motion_and_shrink_one_cell_at_a_time() {
        let mut pool = Pool::default();
        let recent = AtomicBool::new(true);
        // Returning a third partial grid used to synchronously drop four
        // 256 KiB allocations on the worker, blocking display syscalls.
        for n in [GRID, GRID, 4] {
            pool.recycle((0..n).map(|_| cell(SIDE)).collect());
        }
        let total = 2 * GRID + 4;
        assert_eq!(pool.cells.len(), total);
        assert!(!pool.trim_one(&recent));
        assert_eq!(pool.cells.len(), total);
        let pixels = pool.cells.last().unwrap().px.as_ptr();
        assert_eq!(pool.take().unwrap().px.as_ptr(), pixels);
        assert!(pool.trim_one(&recent));
        recent.store(true, Relaxed);
        assert!(!pool.trim_one(&recent));
        assert_eq!(pool.cells.len(), total - 2);
        for n in (GRID..total - 2).rev() {
            assert!(pool.trim_one(&recent));
            assert_eq!(pool.cells.len(), n);
        }
        assert!(!pool.has_excess());
        assert!(!pool.trim_one(&recent));
    }

    #[test]
    fn opening_and_duplicate_overviews_are_also_released_only_when_idle() {
        let mut pool = Pool::default();
        let recent = AtomicBool::new(true);
        pool.recycle(vec![cell(SIDE + 1)]);
        pool.recycle(
            (0..2)
                .map(|_| Tile {
                    at: Rect::new(0, 0, WIDE, WIDE),
                    image: Canvas::new(WIDE as usize, WIDE as usize),
                })
                .collect(),
        );
        assert!(pool.take().is_none());
        assert!(!pool.trim_one(&recent));
        assert_eq!((pool.opening.len(), pool.wide.len()), (1, 2));
        assert!(pool.trim_one(&recent));
        assert_eq!((pool.opening.len(), pool.wide.len()), (0, 2));
        assert!(pool.trim_one(&recent));
        assert_eq!(pool.wide.len(), 1);
        assert!(!pool.has_excess());
    }
}
