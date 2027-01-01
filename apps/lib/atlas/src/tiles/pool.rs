//! Worker-owned pixel storage. Reuse complete cells, release excess storage only at rest.
use super::{Canvas, Tile, Work, MARGIN, SIDE};
use std::sync::{
    atomic::{AtomicBool, Ordering::Relaxed},
    mpsc::{Receiver, RecvTimeoutError},
};
use std::time::Duration;
use violet::device;

// Allow for a partially covered cell at each end of an unaligned view.
const fn span(pixels: usize) -> usize {
    (pixels + 2 * MARGIN as usize).div_ceil(SIDE as usize) + 1
}
const GRID: usize = span(device::W) * span(device::H);
// One front grid and at most one replacement. Returns precede the next
// paint on the same FIFO. The opening frame is a single, non-grid image.
const DELAY: Duration = Duration::from_secs(2);
const STEP: Duration = Duration::from_millis(100);

#[derive(Default)]
pub(super) struct Pool {
    cells: Vec<Canvas>,
    opening: Option<Canvas>,
}

impl Pool {
    pub fn take(&mut self) -> Option<Canvas> {
        self.cells.pop()
    }

    pub fn recycle(&mut self, tiles: Vec<Tile>) {
        for tile in tiles {
            if tile.at.width() == SIDE && tile.at.height() == SIDE {
                self.cells.push(tile.image);
            } else {
                debug_assert!(self.opening.is_none());
                self.opening = Some(tile.image);
            }
        }
        debug_assert!(self.cells.len() <= 2 * GRID);
    }

    fn has_excess(&self) -> bool {
        self.opening.is_some() || self.cells.len() > GRID
    }

    fn trim_one(&mut self, recent: &AtomicBool) -> bool {
        // Any frame, even a cache hit with no paint job, restarts the
        // quiet period. Never wait for the worker on the display thread.
        if recent.swap(false, Relaxed) {
            return false;
        }
        if self.opening.take().is_none() {
            if self.cells.len() <= GRID {
                return false;
            }
            self.cells.pop();
        }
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
    fn retired_grids_survive_motion_and_shrink_one_cell_at_a_time() {
        let mut pool = Pool::default();
        let recent = AtomicBool::new(true);
        for n in [GRID, GRID] {
            pool.recycle((0..n).map(|_| cell(SIDE)).collect());
        }
        let total = 2 * GRID;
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
    fn opening_frame_is_not_reused_as_a_cell() {
        let mut pool = Pool::default();
        let recent = AtomicBool::new(true);
        pool.recycle(vec![cell(SIDE + 1)]);
        assert!(pool.take().is_none());
        assert!(!pool.trim_one(&recent));
        assert!(pool.has_excess());
        assert!(pool.trim_one(&recent));
        assert!(!pool.has_excess());
    }
}
