//! Keep the ground in device pixels at one scale. A pan copies rows of the same
//! tiles. A zoom samples them until the new scale is ready. Names never enter a tile.
use super::camera::{self, Camera};
use super::draw::Mask;
use super::ground::{self, Ground, Tones};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::time::Instant;
use violet::faceplate as fp;
use violet::{Canvas, Rect};

const SIDE: i32 = 256;
// A screen and this much spare on either side round out to at most 5 × 8
// tiles (10 MiB). Only a change of scale or a long jump needs a whole second set.
const MARGIN: i32 = 80;

fn map() -> Rect {
    fp::bounds(0.0, camera::TOP, camera::WIDTH, camera::HEIGHT)
}

/// World pixels east and south of the origin at scale z. The screen point (0, 0)
/// is here, independent of which tile was painted first.
fn corner(cam: &Camera, z: f64) -> (f64, f64) {
    let k = f64::from(fp::SCALE) * z;
    let (x, y) = cam.ground(0.0, 0.0);
    (x * k, -y * k)
}

/// Use the same rounding on both sides of a shared edge, even when it is
/// exactly half a pixel west of the screen.
fn project(area: Rect, (x, y): (f64, f64), scale: f64) -> Rect {
    if scale == 1.0 {
        return area.offset(-x.round() as i32, -y.round() as i32);
    }
    let edge = |n: i32, start: f64| ((f64::from(n) - start) * scale + 0.5).floor() as i32;
    Rect::new(edge(area.x0, x), edge(area.y0, y), edge(area.x1, x), edge(area.y1, y))
}

struct Tile {
    at: Rect,
    image: Canvas,
}

impl Tile {
    fn paint(at: Rect, z: f64, ground: &Ground, tones: &Tones) -> Self {
        let area = Rect::new(0, 0, at.width(), at.height());
        Self::paint_with(at, z, ground, tones, &mut Mask::new(area), None)
    }

    fn paint_with(at: Rect, z: f64, ground: &Ground, tones: &Tones, mask: &mut Mask, spare: Option<Canvas>) -> Self {
        // paint_masked starts by filling the complete cell with opaque land.
        let mut image = spare.unwrap_or_else(|| Canvas::new(at.width() as usize, at.height() as usize));
        let k = f64::from(fp::SCALE) * z;
        let cam = Camera {
            x: (f64::from(at.x0) + f64::from(camera::MIDDLE.0 * fp::SCALE)) / k,
            y: -(f64::from(at.y0) + f64::from(camera::MIDDLE.1 * fp::SCALE)) / k,
            z,
        };
        let area = image.bounds();
        ground::paint_masked(&mut image, ground, &cam, tones, area, mask);
        Self { at, image }
    }

    fn show(&self, cv: &mut Canvas, origin: (f64, f64), scale: f64) {
        let x = (f64::from(self.at.x0) - origin.0) * scale;
        let y = (f64::from(self.at.y0) - origin.1) * scale;
        let w = self.image.w;
        let h = self.image.h;
        let bounds = project(self.at, origin, scale);
        let dst = bounds.intersect(map()).intersect(cv.clip());
        if dst.is_empty() {
            return;
        }
        let len = dst.width() as usize;
        if scale == 1.0 {
            for row in dst.y0..dst.y1 {
                let from = (row - bounds.y0) as usize * w + (dst.x0 - bounds.x0) as usize;
                let to = row as usize * cv.w + dst.x0 as usize;
                violet::canvas::copy_u32(&mut cv.px[to..to + len], &self.image.px[from..from + len]);
            }
        } else {
            // Round shared edges once and sample at pixel centres, including at a
            // fractional zoom. The source column is the same on every scanline.
            let mut columns = [0u16; violet::device::W];
            for (i, col) in columns[..len].iter_mut().enumerate() {
                *col = (((f64::from(dst.x0) + i as f64 + 0.5 - x) / scale) as usize).min(w - 1) as u16;
            }
            for row in dst.y0..dst.y1 {
                let from = (((f64::from(row) + 0.5 - y) / scale) as usize).min(h - 1) * w;
                let src = &self.image.px[from..from + w];
                let to = row as usize * cv.w + dst.x0 as usize;
                for (p, &col) in cv.px[to..to + len].iter_mut().zip(&columns) {
                    *p = src[usize::from(col)];
                }
            }
        }
    }
}

struct Request {
    z: f64,
    area: Rect,
    missing: Vec<Rect>,
    retained: Vec<Tile>,
}

impl Request {
    fn new(cam: &Camera, z: f64, tiles: &[Tile]) -> Self {
        let (x, y) = corner(cam, cam.z);
        let view = map().offset(x.round() as i32, y.round() as i32).inset(-MARGIN);
        let down = |n: i32| n.div_euclid(SIDE) * SIDE;
        let up = |n: i32| -down(-n);
        let area = Rect::new(down(view.x0), down(view.y0), up(view.x1), up(view.y1));
        let mut missing = Vec::new();
        for y in (area.y0..area.y1).step_by(SIDE as usize) {
            for x in (area.x0..area.x1).step_by(SIDE as usize) {
                let at = Rect::new(x, y, x + SIDE, y + SIDE);
                if z != cam.z || !tiles.iter().any(|tile| tile.at == at) {
                    missing.push(at);
                }
            }
        }
        Self { z: cam.z, area, missing, retained: Vec::new() }
    }
}

struct Layer {
    z: f64,
    area: Rect,
    tiles: Vec<Tile>,
}

impl Layer {
    fn show(&self, cv: &mut Canvas, cam: &Camera) {
        let origin = corner(cam, self.z);
        for tile in &self.tiles {
            tile.show(cv, origin, cam.z / self.z);
        }
    }

    fn bounds(&self, cam: &Camera) -> Rect {
        project(self.area, corner(cam, self.z), cam.z / self.z)
    }
}

// Only the painter frees pixel allocations. Up to 16 ordinary cells (4 MiB)
// can be carried into the next job, never a full-screen opening frame.
const SPARES: usize = 16;
enum Work {
    Paint(Request, Arc<Ground>),
    Recycle(Vec<Tile>),
}

/// The worker belongs to one loaded scene and one sheet. Dropping the cache also
/// drops its reply channel, so an old location or look can never reappear.
pub struct Cache {
    send: Sender<Work>,
    // The ground of the last submitted grid and the newest source snapshot.
    submitted: Arc<Ground>,
    latest: Arc<Ground>,
    receive: Receiver<Layer>,
    fallback: Receiver<Layer>,
    first: Option<Request>,
    pending: bool,
    last_scale: f64,
    settle: Option<Instant>,
    tones: Arc<Tones>,
    front: Layer,
    overview: Option<Layer>,
}

impl Cache {
    pub fn new(ground: &Arc<Ground>, tones: &Tones, cam: &Camera, region: (f64, f64, f64)) -> Option<Self> {
        let (send, jobs) = mpsc::channel::<Work>();
        let (done, receive) = mpsc::channel();
        let (early, fallback) = mpsc::channel();
        let tones = Arc::new(tones.clone());
        let client = Arc::downgrade(&tones);
        std::thread::Builder::new().name("map tiles".into()).spawn(move || {
            let mut first = true;
            let mut mask = Mask::new(Rect::new(0, 0, SIDE, SIDE));
            let mut spares = Vec::with_capacity(SPARES);
            while let Ok(work) = jobs.recv() {
                let (job, data) = match work {
                    Work::Paint(job, data) => (job, data),
                    Work::Recycle(tiles) => {
                        for t in tiles {
                            if spares.len() < SPARES && t.at.width() == SIDE && t.at.height() == SIDE {
                                spares.push(t.image);
                            }
                        }
                        continue;
                    }
                };
                let mut layer = Layer { z: job.z, area: job.area, tiles: job.retained };
                // Make the wide fallback available before rasterising the margins.
                if first {
                    let Some(inks) = client.upgrade() else { return };
                    first = false;
                    if early.send(overview(&data, &inks, region)).is_err() { return; }
                }
                for at in job.missing {
                    // A change of region, sheet, or permission drops the owner.
                    let Some(inks) = client.upgrade() else { return };
                    layer.tiles.push(Tile::paint_with(at, job.z, &data, &inks, &mut mask, spares.pop()));
                }
                if done.send(layer).is_err() {
                    return;
                }
            }
        }).ok()?;
        // Open with one sharp frame at the original scale, including while
        // the worker fills the margins. The regular grid replaces it as a unit.
        let (x, y) = corner(cam, cam.z);
        let area = map().offset(x.round() as i32, y.round() as i32);
        let front = Layer { z: cam.z, area, tiles: vec![Tile::paint(area, cam.z, ground, &tones)] };
        let first = Some(Request::new(cam, cam.z, &[]));
        Some(Self { send, submitted: ground.clone(), latest: ground.clone(), receive, fallback, first, pending: false, last_scale: cam.z, settle: None, tones, front, overview: None })
    }

    /// Reuse the old grid under a new streamed view. Only a source tile
    /// that was added or removed can change its clipped rectangle. Moving
    /// pixels through the first job leaves the opening frame intact.
    pub fn reuse(&mut self, old: Cache, before: &Ground, after: &Ground) {
        let Some(job) = &mut self.first else { return };
        if old.front.z != job.z || self.tones.sheet != old.tones.sheet || before.parts.is_empty() || after.parts.is_empty() {
            return;
        }
        let dirty = Self::changed(before, after, job.z);
        self.overview = old.overview;
        let mut retired = Vec::new();
        for tile in old.front.tiles {
            if dirty.iter().any(|area| area.touches(tile.at)) {
                retired.push(tile);
                continue;
            }
            if let Some(i) = job.missing.iter().position(|at| *at == tile.at) {
                job.missing.swap_remove(i);
                job.retained.push(tile);
            } else {
                retired.push(tile);
            }
        }
        let _ = self.send.send(Work::Recycle(retired));
    }

    fn changed(before: &Ground, after: &Ground, z: f64) -> Vec<Rect> {
        let k = z * f64::from(fp::SCALE);
        let mut dirty = Vec::new();
        for (a, b) in [(before, after), (after, before)] {
            for ([w, s, e, n], part) in &a.parts {
                if !b.parts.iter().any(|(_, peer)| Arc::ptr_eq(part, peer)) {
                    dirty.push(Rect::new((w*k).floor() as i32, (-n*k).floor() as i32,
                                         (e*k).ceil() as i32, (-s*k).ceil() as i32).inset(-2));
                }
            }
        }
        dirty
    }

    /// Keep the front grid visible while the worker fills changed cells.
    /// Multiple arrivals during a paint collapse into one new request.
    pub fn revise(&mut self, ground: &Arc<Ground>) {
        self.latest = ground.clone();
    }

    pub fn covers(&self, cam: &Camera, style: usize) -> bool {
        self.tones.sheet == super::sheets::STYLES[style].sheet.as_ref()
            && self.overview.as_ref().is_some_and(|o| o.bounds(cam).intersect(map()) == map())
    }

    pub fn settled(&self) -> bool {
        !self.pending && self.first.is_none() && Arc::ptr_eq(&self.submitted, &self.latest)
    }

    pub fn wake(&self) -> Option<Instant> {
        if self.first.is_some() {
            Some(Instant::now())
        } else if self.pending {
            Some(Instant::now() + violet::frame::PERIOD)
        } else {
            self.settle
        }
    }

    /// Take a complete set together so a zoom never mixes two stroke widths.
    pub fn ready(&mut self, now: Instant) -> bool {
        // The worker can share the drawing thread's core. Let the opening
        // frame reach the display before asking it to fill the grid.
        if let Some(first) = self.first.take() {
            self.pending = self.send.send(Work::Paint(first, self.submitted.clone())).is_ok();
            return !self.pending;
        }
        if !self.pending {
            return self.settle.is_some_and(|at| now >= at);
        }
        let early = self.fallback.try_recv().ok();
        let fresh = early.is_some();
        if fresh { self.overview = early; }
        let batch = match self.receive.try_recv() {
            Ok(batch) => batch,
            Err(TryRecvError::Empty) => return fresh && !self.latest.parts.is_empty(),
            Err(TryRecvError::Disconnected) => {
                self.pending = false;
                return true;
            }
        };
        self.pending = false;
        let front = &mut self.front;
        let mut retired = Vec::new();
        for i in (0..front.tiles.len()).rev() {
            let at = front.tiles[i].at;
            if front.z != batch.z || at.width() != SIDE || !batch.area.contains(at.x0, at.y0)
                || batch.tiles.iter().any(|new| new.at == at)
            {
                retired.push(front.tiles.swap_remove(i));
            }
        }
        front.tiles.extend(batch.tiles);
        if !retired.is_empty() {
            let _ = self.send.send(Work::Recycle(retired));
        }
        front.area = batch.area;
        front.z = batch.z;
        true
    }

    pub fn show(&mut self, cv: &mut Canvas, cam: &Camera, now: Instant) -> bool {
        // Keep a continuous zoom on the same set of tiles. After two frames at
        // the same scale, replace it once, at exactly the scale we came to.
        if self.last_scale != cam.z {
            self.settle = Some(now + 2 * violet::frame::PERIOD);
        }
        self.last_scale = cam.z;
        if self.front.z == cam.z || self.settle.is_some_and(|at| now >= at) {
            self.settle = None;
        }
        let before = cv.clip();
        let visible = before.intersect(map());
        let covered = self.front.bounds(cam).intersect(visible);
        if covered != visible {
            if let Some(overview) = &self.overview {
                // Sample the overview only where it will be seen. In a zoom
                // out, most of the screen still has full-detail tiles.
                if overview.bounds(cam).intersect(visible) != visible {
                    cv.fill(visible, self.tones.land);
                }
                for strip in exposed(visible, covered) {
                    if !strip.is_empty() {
                        cv.set_clip(strip);
                        overview.show(cv, cam);
                    }
                }
                cv.set_clip(before);
            } else {
                cv.fill(visible, self.tones.land);
            }
        }
        self.front.show(cv, cam);
        // There is at most one job. When it finishes we ask for the camera's
        // current view, skipping every intermediate request during a gesture.
        if self.first.is_none() && !self.pending && self.settle.is_none() {
            let mut job = Request::new(cam, self.front.z, &self.front.tiles);
            if !Arc::ptr_eq(&self.submitted, &self.latest) {
                if self.front.z == job.z {
                    let dirty = Self::changed(&self.submitted, &self.latest, job.z);
                    for t in &self.front.tiles {
                        if job.area.contains(t.at.x0, t.at.y0) && dirty.iter().any(|r| r.touches(t.at)) {
                            job.missing.push(t.at);
                        }
                    }
                }
                self.submitted = self.latest.clone();
            }
            if !job.missing.is_empty() {
                if self.send.send(Work::Paint(job, self.latest.clone())).is_err() {
                    return false;
                }
                self.pending = true;
            }
        }
        true
    }
}

/// Disjoint strips of the viewport outside the cached layer.
fn exposed(view: Rect, covered: Rect) -> [Rect; 4] {
    if covered.is_empty() {
        return [view, Rect::default(), Rect::default(), Rect::default()];
    }
    [
        Rect::new(view.x0, view.y0, view.x1, covered.y0),
        Rect::new(view.x0, covered.y1, view.x1, view.y1),
        Rect::new(view.x0, covered.y0, covered.x0, covered.y1),
        Rect::new(covered.x1, covered.y0, view.x1, covered.y1),
    ]
}

/// A small-scale map of the whole loaded region, for a zoom out or a pan
/// beyond the tiles before their replacements arrive.
fn overview(ground: &Ground, tones: &Tones, (x, y, reach): (f64, f64, f64)) -> Layer {
    let half = 384;
    let k = f64::from(half) / reach;
    let z = k / f64::from(fp::SCALE);
    let area = Rect::new(-half, -half, half, half).offset((x * k).round() as i32, (-y * k).round() as i32);
    Layer { z, area, tiles: vec![Tile::paint(area, z, ground, tones)] }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::ground::Feature;
    use std::time::Duration;

    fn finish(cache: &mut Cache) {
        let until = Instant::now() + Duration::from_secs(5);
        while !cache.ready(Instant::now()) || cache.pending {
            assert!(Instant::now() < until, "no tile reply");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn new_source_data_repaints_only_the_changed_side() {
        let _look = crate::worn();
        let tones = Tones::now();
        let left = ([-1000., -1000., 0., 1000.], Arc::new(Ground::default()));
        let right = ([0., -1000., 1000., 1000.], Arc::new(Ground::default()));
        let before = Arc::new(Ground { parts: vec![left.clone()], ..Ground::default() });
        let after = Arc::new(Ground { parts: vec![left, right], ..Ground::default() });
        let cam = Camera { x: 0., y: 0., z: 0.5 };
        let mut old = Cache::new(&before, &tones, &cam, (0.,0.,1000.)).unwrap();
        finish(&mut old);
        let mut next = Cache::new(&after, &tones, &cam, (0.,0.,1000.)).unwrap();
        next.reuse(old, &before, &after);
        let job = next.first.as_ref().unwrap();
        assert!(!job.retained.is_empty() && !job.missing.is_empty());
        assert!(job.retained.iter().all(|tile| tile.at.x1 < 0));
        let total = job.retained.len() + job.missing.len();
        finish(&mut next);
        assert_eq!(next.front.tiles.len(), total);

        let mut cv = Canvas::new(violet::device::W, violet::device::H);
        next.revise(&before);
        assert!(next.show(&mut cv, &cam, Instant::now()));
        assert!(next.pending);
        next.revise(&after);
        finish(&mut next);
        assert!(!next.settled());
        assert!(next.show(&mut cv, &cam, Instant::now()));
        finish(&mut next);
        assert!(next.settled());
        assert_eq!(next.front.tiles.len(), total);
    }

    #[test]
    fn pan_reuses_pixels_and_zoom_replaces_them_once_at_the_final_scale() {
        let _look = crate::worn();
        let tones = Tones::now();
        let ground = Arc::new(Ground {
            water: vec![Feature {
                bounds: [-255.0, -340.0, 40.0, 440.0],
                points: vec![(-255.0, -340.0), (40.0, -340.0), (40.0, 440.0), (-255.0, 440.0)],
                name: String::new(),
                class: 0,
            }],
            ..Ground::default()
        });
        let mut cv = Canvas::new(violet::device::W, violet::device::H);
        let mut cam = Camera { x: 0.0, y: 0.0, z: 0.5 };
        let mut cache = Cache::new(&ground, &tones, &cam, (0.0, 0.0, 2000.0)).unwrap();
        let now = Instant::now();
        assert!(cache.show(&mut cv, &cam, now));
        assert!(!cache.pending, "show the first frame before the worker starts");
        finish(&mut cache);
        assert!(cache.show(&mut cv, &cam, now));
        assert!(cache.wake().is_none());
        let first = cache.front.tiles.len();
        assert!(first <= 40);
        let pan = Camera { x: -256.0, ..cam };
        let job = Request::new(&pan, cache.front.z, &cache.front.tiles);
        assert_eq!(job.missing.len(), job.area.height() as usize / SIDE as usize, "one column");
        assert!(cache.show(&mut cv, &pan, now));
        finish(&mut cache);
        assert!(cache.show(&mut cv, &pan, now));
        assert_eq!(first, cache.front.tiles.len());
        let mut reference = Canvas::new(cv.w, cv.h);
        ground::paint(&mut reference, &ground, &pan, &tones);
        assert!(cv.px.iter().eq(reference.px.iter()));
        for i in 1..=4 {
            cam.z += 0.125;
            assert!(cache.show(&mut cv, &cam, now + i * violet::frame::PERIOD));
            assert!(!cache.pending);
            assert_eq!(cache.front.z, 0.5);
        }
        let due = cache.wake().unwrap();
        assert!(cache.ready(due));
        assert!(cache.show(&mut cv, &cam, due));
        finish(&mut cache);
        assert!(cache.show(&mut cv, &cam, due));
        assert_eq!(cache.front.z, cam.z);
        assert!(cache.wake().is_none());
        ground::paint(&mut reference, &ground, &cam, &tones);
        assert!(cv.px.iter().eq(reference.px.iter()));
    }

    #[test]
    fn recycled_pixels_are_fully_repainted() {
        let _look = crate::worn();
        let tones = Tones::now();
        let at = Rect::new(0, 0, SIDE, SIDE);
        let mut image = Canvas::new(SIDE as usize, SIDE as usize);
        image.px.fill(!tones.land);
        let address = image.px.as_ptr();
        let tile = Tile::paint_with(at, 0.5, &Ground::default(), &tones, &mut Mask::new(at), Some(image));
        assert_eq!(tile.image.px.as_ptr(), address);
        assert!(tile.image.px.iter().all(|&pixel| pixel == tones.land));
    }

    #[test]
    fn overview_only_fills_uncovered_pixels_even_after_a_long_jump() {
        let view = Rect::new(1, 2, 9, 15);
        for layer in [view, view.inset(2), view.offset(3, -5), view.offset(-30, 0)] {
            let strips = exposed(view, view.intersect(layer));
            for y in 0..16 {
                for x in 0..10 {
                    let count = strips.iter().filter(|r| r.contains(x, y)).count();
                    assert_eq!(count, usize::from(view.contains(x, y) && !layer.contains(x, y)));
                }
            }
        }
    }

    #[test]
    fn adjacent_tiles_share_an_edge_at_every_scale_and_half_pixel() {
        let a = Rect::new(-SIDE, -SIDE, 0, 0);
        let b = a.offset(SIDE, 0);
        for scale in [0.25, 0.999, 1.0, 1.25, 4.0] {
            for x in [-42.5, 0.0, 100.25] {
                let left = project(a, (x, x), scale);
                let right = project(b, (x, x), scale);
                assert_eq!(left.x1, right.x0);
                if scale == 1.0 {
                    assert_eq!((left.width(), right.width()), (SIDE, SIDE));
                }
            }
        }
    }
}
