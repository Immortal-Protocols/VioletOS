//! The wide raster has its own lifecycle, independent of detail grid swaps.
//! One worker job at a time. New snapshots coalesce while a job is running.
use super::{Camera, Ground, Layer, Work};
use std::sync::{
    atomic::{AtomicBool, Ordering::Relaxed},
    mpsc::Sender,
    Arc,
};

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

// A speculative refresh can always wait. A hole in the visible map or
// a flight without its corridor has a consumer waiting for the result.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Purpose {
    Refresh,
    Coverage,
    Flight,
}

struct Pending {
    purpose: Purpose,
    cancelled: Arc<AtomicBool>,
    coverage: Vec<[f64; 4]>,
}

impl Pending {
    fn cancel(&self) {
        self.cancelled.store(true, Relaxed);
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.cancel();
    }
}

#[derive(Default)]
pub struct Backdrop {
    pub route: Option<Camera>,
    pub ready: bool,
    moving: bool,
    dirty: bool,
    // Preserve only the coverage metadata, never a second decoded scene.
    painted: Vec<[f64; 4]>,
    pending: Option<Pending>,
}

impl Backdrop {
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    pub fn inherit(&mut self, old: &mut Self) {
        self.painted = std::mem::take(&mut old.painted);
        self.revise();
    }

    fn interrupt_refresh(&mut self) {
        if let Some(job) = &self.pending {
            if job.purpose == Purpose::Refresh {
                job.cancel();
                self.dirty = true;
            }
        }
    }

    pub fn motion(&mut self, moving: bool) {
        self.moving = moving;
        if moving {
            self.interrupt_refresh();
        }
    }

    pub fn revise(&mut self) {
        self.interrupt_refresh();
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
            if let Some(job) = &self.pending {
                job.cancel();
            }
            self.route = route;
            self.ready = route.is_some_and(|cam| self.supports(cam, current));
            self.dirty = true;
        }
    }

    pub fn open(&mut self, send: &Sender<Work>, data: &Arc<Ground>, area: Region) {
        if self.route.is_none() && !self.busy() {
            self.start(send, data, area, Purpose::Coverage);
        }
    }

    pub fn request(&mut self, send: &Sender<Work>, data: &Arc<Ground>, camera: Camera, gap: bool) {
        if self.ready || data.parts.is_empty() {
            return;
        }
        if let Some(route) = self.route {
            if !self.busy() && covers(data, route) {
                self.start(send, data, region(route), Purpose::Flight);
            }
            return;
        }
        let purpose = if gap && covers(data, camera) {
            self.interrupt_refresh();
            Purpose::Coverage
        } else if self.dirty && !self.moving {
            Purpose::Refresh
        } else {
            return;
        };
        if !self.busy() {
            // Warm a city-scale fallback even at street zoom.
            let area = (camera.x, camera.y, (4000. / camera.z).max(10_000.));
            self.start(send, data, area, purpose);
        }
    }

    fn start(&mut self, send: &Sender<Work>, data: &Arc<Ground>, area: Region, purpose: Purpose) {
        let cancelled = Arc::new(AtomicBool::new(false));
        if send
            .send(Work::Backdrop(cancelled.clone(), area, data.clone()))
            .is_ok()
        {
            self.pending = Some(Pending {
                purpose,
                cancelled,
                coverage: data.parts.iter().map(|(b, _)| *b).collect(),
            });
            self.dirty = false;
        }
    }

    // One reply per job, including cancellations. Hold the slot until its
    // acknowledgement so rapid direction changes never queue obsolete work.
    pub fn accept(&mut self, layer: Option<Layer>, overview: &mut Option<Layer>) -> Option<Layer> {
        let Some(mut job) = self.pending.take() else {
            return layer;
        };
        if job.cancelled.load(Relaxed) {
            return layer;
        }
        let Some(layer) = layer else {
            self.dirty = true;
            return None;
        };
        self.ready = job.purpose == Purpose::Flight;
        self.painted = std::mem::take(&mut job.coverage);
        overview.replace(layer)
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use violet::Rect;

    const VIEW: Camera = Camera {
        x: 0.,
        y: 0.,
        z: 0.24,
    };

    fn scene() -> Arc<Ground> {
        let mut data = Ground::default();
        data.parts
            .push(([-5000., -5000., 5000., 5000.], Arc::default()));
        Arc::new(data)
    }

    fn raster(z: f64) -> Layer {
        Layer {
            area: Rect::new(-2000, -2000, 2000, 2000),
            z,
            tiles: vec![],
        }
    }

    #[test]
    fn drag_coalesces_updates_and_rejects_a_late_refresh() {
        let (send, jobs) = mpsc::channel();
        let mut state = Backdrop::default();
        let mut current = Some(raster(0.1));
        state.motion(true);
        for _ in 0..3 {
            state.revise();
            state.request(&send, &scene(), VIEW, false);
        }
        assert!(jobs.try_recv().is_err());
        let latest = scene();
        state.motion(false);
        state.request(&send, &latest, VIEW, false);
        let Work::Backdrop(cancel, _, data) = jobs.try_recv().unwrap() else {
            panic!()
        };
        assert!(Arc::ptr_eq(&data, &latest));
        state.motion(true);
        assert!(cancel.load(Relaxed));
        // A worker can finish before observing the cancellation.
        let retired = state.accept(Some(raster(0.2)), &mut current).unwrap();
        assert_eq!(retired.z, 0.2);
        assert_eq!(current.as_ref().unwrap().z, 0.1);
        state.motion(false);
        state.request(&send, &latest, VIEW, false);
        assert!(matches!(jobs.try_recv(), Ok(Work::Backdrop(..))));
        assert_eq!(
            state.accept(Some(raster(0.3)), &mut current).unwrap().z,
            0.1
        );
        state.request(&send, &latest, VIEW, false);
        assert!(jobs.try_recv().is_err());
    }

    #[test]
    fn an_exposed_edge_and_then_a_flight_take_priority_during_motion() {
        let (send, jobs) = mpsc::channel();
        let mut state = Backdrop::default();
        let data = scene();
        state.motion(true);
        state.request(&send, &data, VIEW, true);
        let Work::Backdrop(cancel, _, _) = jobs.try_recv().unwrap() else {
            panic!()
        };
        let route = Camera { x: 1300., ..VIEW };
        state.plan(Some(route), None);
        assert!(cancel.load(Relaxed));
        state.request(&send, &data, VIEW, true);
        assert!(jobs.try_recv().is_err());
        let mut current = None;
        state.accept(None, &mut current);
        state.request(&send, &data, VIEW, false);
        let Work::Backdrop(cancel, area, _) = jobs.try_recv().unwrap() else {
            panic!()
        };
        assert_eq!(area, region(route));
        state.motion(true);
        state.revise();
        assert!(!cancel.load(Relaxed));
        state.accept(Some(raster(VIEW.z)), &mut current);
        assert!(state.ready);
        assert!(state.supports(route, current.as_ref()));
    }
}
