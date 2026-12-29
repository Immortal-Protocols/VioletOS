//! The wide raster has its own lifecycle, independent of detail grid swaps.
//! One worker job at a time. New snapshots coalesce while a job is running.
use super::{Camera, Ground, Layer, Work};
use std::sync::{mpsc::Sender, Arc};

pub type Region = (f64, f64, f64);

pub fn region(cam: Camera) -> Region {
    let [w, s, e, n] = cam.bounds(2.);
    ((w + e) / 2., (s + n) / 2., (e - w).max(n - s) / 2.)
}

// Sweep the union of decoded rectangles, including mixed zoom levels.
// Corners alone miss holes. Adjacent projected tile edges can differ by
// floating point roundoff. Only tolerate sub-millimetre gaps.
pub fn covers(data: &Ground, cam: Camera) -> bool {
    contains(data.parts.iter().map(|(b, _)| *b), cam)
}

fn contains(rects: impl Iterator<Item = [f64; 4]> + Clone, cam: Camera) -> bool {
    let [w, s, e, n] = cam.bounds(0.);
    let mut x = w;
    const EPS: f64 = 0.0001;
    while x < e - EPS {
        let mut y = s;
        let mut right = e;
        while y < n - EPS {
            let Some([_, _, r, t]) = rects
                .clone()
                .filter(|[l, b, r, t]| {
                    *l <= x + EPS && *r > x + EPS && *b <= y + EPS && *t > y + EPS
                })
                .max_by(|a, b| a[3].total_cmp(&b[3]))
            else {
                return false;
            };
            right = right.min(r);
            y = t;
        }
        x = right;
    }
    true
}

#[derive(Default)]
pub struct Backdrop {
    pub route: Option<Camera>,
    pub ready: bool,
    pub busy: bool,
    dirty: bool,
    generation: u64,
    // Preserve only the coverage metadata, never a second decoded scene.
    painted: Vec<[f64; 4]>,
    pending: Vec<[f64; 4]>,
}

impl Backdrop {
    pub fn revise(&mut self) {
        self.dirty = true;
    }

    pub fn supports(&self, cam: Camera, current: Option<&Layer>) -> bool {
        current.is_some_and(|raster| {
            let view = super::map();
            raster.bounds(&cam).intersect(view) == view
                && contains(self.painted.iter().copied(), cam)
        })
    }

    pub fn plan(&mut self, route: Option<Camera>, current: Option<&Layer>) {
        if self.route != route {
            self.generation += 1;
            self.route = route;
            self.ready = route.is_some_and(|cam| self.supports(cam, current));
            self.dirty = true;
        }
    }

    pub fn request(&mut self, send: &Sender<Work>, data: &Arc<Ground>, camera: Camera) {
        if self.busy || !self.dirty || self.ready || data.parts.is_empty() {
            return;
        }
        let area = if let Some(route) = self.route {
            if !covers(data, route) {
                return;
            }
            region(route)
        } else {
            // Warm a city-scale fallback even at street zoom. The raster
            // stays 768 square and uses only already decoded source tiles.
            (camera.x, camera.y, (4000. / camera.z).max(10_000.))
        };
        self.pending.clear();
        self.pending.extend(data.parts.iter().map(|(b, _)| *b));
        self.busy = send
            .send(Work::Backdrop(self.generation, area, data.clone()))
            .is_ok();
        self.dirty = false;
    }

    pub fn accept(&mut self, id: u64, layer: Layer, overview: &mut Option<Layer>) -> Option<Layer> {
        self.busy = false;
        if id == self.generation {
            self.ready = self.route.is_some();
            std::mem::swap(&mut self.painted, &mut self.pending);
            overview.replace(layer)
        } else {
            Some(layer)
        }
    }
}

#[test]
fn missing_interior_is_not_coverage() {
    let cam = Camera {
        x: 0.,
        y: 0.,
        z: 1.,
    };
    let mut data = Ground::default();
    for b in [
        [-200., -500., -10., 350.],
        [10., -500., 200., 350.],
        [-10., 0., 10., 350.],
    ] {
        data.parts.push((b, Arc::default()));
    }
    assert!(!covers(&data, cam));
    data.parts.push(([-10., -500., 10., 0.], Arc::default()));
    assert!(covers(&data, cam));
}
