//! Reuse grid cells and the opening frame. Only the worker trims idle storage.
use super::{corner, map, Camera, Canvas, Ground, Layer, Mask, Rect, Tile, Tones, Work, MARGIN, SIDE};
use std::sync::{
    atomic::{AtomicBool, Ordering::Relaxed},
    mpsc::{Receiver, RecvTimeoutError},
    Arc, Mutex,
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

/// One screen-sized image and its coverage mask. The UI takes ownership
/// for painting. Only the worker frees idle storage, outside the lock.
#[derive(Clone, Default)]
pub(super) struct Opening(Arc<Mutex<Scratch>>);

#[derive(Default)]
struct Scratch {
    image: Option<Canvas>,
    mask: Option<Mask>,
}

impl Opening {
    pub fn paint(&self, ground: &Ground, tones: &Tones, cam: &Camera, image: Option<Canvas>) -> Layer {
        let (x, y) = corner(cam, cam.z);
        let area = map().offset(x.round() as i32, y.round() as i32);
        let (image, mask) = {
            let mut spare = self.0.lock().unwrap();
            (image.or_else(|| spare.image.take()), spare.mask.take())
        };
        let mut mask = mask.unwrap_or_else(|| Mask::new(Rect::new(0, 0, area.width(), area.height())));
        let tile = Tile::paint_with(area, cam.z, ground, tones, &mut mask, image);
        self.0.lock().unwrap().mask = Some(mask);
        Layer { z: cam.z, area, tiles: vec![tile] }
    }

    fn keep_image(&self, image: Canvas) {
        let previous = self.0.lock().unwrap().image.replace(image);
        drop(previous);
    }

    fn occupied(&self) -> bool {
        let spare = self.0.lock().unwrap();
        spare.image.is_some() || spare.mask.is_some()
    }

    fn trim(&self) -> bool {
        let mut spare = self.0.lock().unwrap();
        if let Some(image) = spare.image.take() {
            drop(spare);
            drop(image);
            return true;
        }
        let mask = spare.mask.take();
        drop(spare);
        mask.is_some()
    }
}

#[derive(Default)]
pub(super) struct Pool {
    cells: Vec<Canvas>,
    pub opening: Opening,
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
                self.opening.keep_image(tile.image);
            }
        }
        debug_assert!(self.cells.len() <= 2 * GRID);
    }

    fn has_excess(&self) -> bool {
        self.opening.occupied() || self.cells.len() > GRID
    }

    fn trim_one(&mut self, recent: &AtomicBool) -> bool {
        // Any frame, even a cache hit with no paint job, restarts the
        // quiet period. Never wait for the worker on the display thread.
        if recent.swap(false, Relaxed) {
            return false;
        }
        if !self.opening.trim() {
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
    fn opening_storage_is_reused_then_trimmed_one_buffer_at_a_time() {
        let _look = crate::worn();
        let mut pool = Pool::default();
        let opening = pool.opening.clone();
        let recent = AtomicBool::new(true);
        let cam = Camera { x: 0., y: 0., z: 0.5 };
        let paint = || opening.paint(&Ground::default(), &Tones::now(), &cam, None);
        let first = paint();
        let pixels = first.tiles[0].image.px.as_ptr();
        pool.recycle(first.tiles);
        let next = paint();
        assert_eq!(next.tiles[0].image.px.as_ptr(), pixels);
        pool.recycle(next.tiles);
        assert!(!pool.trim_one(&recent));
        assert!(pool.trim_one(&recent));
        assert!(pool.has_excess());
        assert!(pool.trim_one(&recent));
        assert!(!pool.has_excess());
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
