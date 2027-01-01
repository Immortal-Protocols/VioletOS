//! Keep the ground in device pixels at one scale. A pan copies rows of the same
//! tiles. A zoom samples them until the new scale is ready. Names never enter a tile.
mod pacing;
mod pool;

use super::camera::{self, Camera};
use super::draw::Mask;
use super::ground::{self, Ground, Tones};
use pacing::Budget;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};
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
    fn camera(at: Rect, z: f64) -> Camera {
        let k = f64::from(fp::SCALE) * z;
        Camera {
            x: (f64::from(at.x0) + f64::from(camera::MIDDLE.0 * fp::SCALE)) / k,
            y: -(f64::from(at.y0) + f64::from(camera::MIDDLE.1 * fp::SCALE)) / k,
            z,
        }
    }

    fn paint(at: Rect, z: f64, ground: &Ground, tones: &Tones) -> Self {
        let area = Rect::new(0, 0, at.width(), at.height());
        Self::paint_with(at, z, ground, tones, &mut Mask::new(area), None)
    }

    fn paint_with(at: Rect, z: f64, ground: &Ground, tones: &Tones, mask: &mut Mask, spare: Option<Canvas>) -> Self {
        // paint_masked starts by filling the complete cell with opaque land.
        let mut image = spare.unwrap_or_else(|| Canvas::new(at.width() as usize, at.height() as usize));
        let cam = Self::camera(at, z);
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

/// Camera motion in physical viewport pixels per second.
pub struct Pan {
    pub camera: Camera,
    pub velocity: (f32, f32),
}

struct Request {
    z: f64,
    area: Rect,
    missing: Vec<Rect>,
    retained: Vec<Tile>,
}

impl Request {
    fn budget(&self, elapsed: Duration, front: &Layer, pan: Option<Pan>) -> Budget {
        let Some(Pan { camera, velocity }) = pan else { return Budget::Immediate };
        if self.z != camera.z || front.z != camera.z {
            return Budget::Immediate;
        }
        let (x, y) = corner(&camera, camera.z);
        let visible = map().offset(x.round() as i32, y.round() as i32);
        if self.missing.iter().any(|at| at.touches(visible)) {
            return Budget::Immediate;
        }
        Budget::pan(elapsed, visible, front.area, velocity, self.missing.len())
    }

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

enum GridJob {
    Opening(Request),
    Idle,
    Staged(Request),
    Painting,
    Stopped,
}

enum Work {
    Paint(Request, Budget),
    Recycle(Vec<Tile>),
}

/// The worker belongs to one loaded scene and one sheet. Dropping the cache also
/// drops its reply channel, so an old location or look can never reappear.
pub struct Cache {
    send: Sender<Work>,
    recent: Arc<AtomicBool>,
    pace: Arc<pacing::Pace>,
    receive: Receiver<(Request, Option<Layer>)>,
    grid: GridJob,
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
        let data = ground.clone();
        let tones = Arc::new(tones.clone());
        let client = Arc::downgrade(&tones);
        let recent = Arc::new(AtomicBool::new(false));
        let frames = recent.clone();
        let pace = Arc::new(pacing::Pace::default());
        let painter = pace.clone();
        std::thread::Builder::new().name("map tiles".into()).spawn(move || {
            let mut first = true;
            let mut mask = Mask::new(Rect::new(0, 0, SIDE, SIDE));
            let mut pool = pool::Pool::default();
            while let Some(work) = pool.next(&jobs, &frames) {
                let (mut job, budget) = match work {
                    Work::Paint(job, budget) => (job, budget),
                    Work::Recycle(tiles) => {
                        pool.recycle(tiles);
                        continue;
                    }
                };
                let start = Instant::now();
                let mut since = start;
                let mut painted = 0;
                for &at in &job.missing {
                    if painted > 0 {
                        if budget.spent(painted, start.elapsed()) {
                            break;
                        }
                        painter.between_cells(&mut since);
                    }
                    // A change of region, sheet, or permission drops the owner.
                    let Some(inks) = client.upgrade() else { return };
                    job.retained.push(Tile::paint_with(at, job.z, &data, &inks, &mut mask, pool.take()));
                    painted += 1;
                }
                job.missing.drain(..painted);
                let overview = if first {
                    let Some(inks) = client.upgrade() else { return };
                    first = false;
                    Some(overview(&data, &inks, region))
                } else {
                    None
                };
                if done.send((job, overview)).is_err() {
                    return;
                }
            }
        }).ok()?;
        // Open with one sharp frame at the original scale, including while
        // the worker fills the margins. The regular grid replaces it as a unit.
        let (x, y) = corner(cam, cam.z);
        let area = map().offset(x.round() as i32, y.round() as i32);
        let front = Layer { z: cam.z, area, tiles: vec![Tile::paint(area, cam.z, ground, &tones)] };
        let grid = GridJob::Opening(Request::new(cam, cam.z, &[]));
        Some(Self { send, receive, grid, pace, recent, last_scale: cam.z, settle: None, tones, front, overview: None })
    }

    fn pending(&self) -> bool {
        matches!(self.grid, GridJob::Staged(_) | GridJob::Painting)
    }

    pub fn wake(&self) -> Option<Instant> {
        if matches!(self.grid, GridJob::Stopped) {
            None
        } else if matches!(self.grid, GridJob::Opening(_)) {
            Some(Instant::now())
        } else if self.pending() {
            Some(Instant::now() + violet::frame::PERIOD)
        } else {
            self.settle
        }
    }

    fn submit(&mut self, pan: Option<Pan>, elapsed: Duration) {
        let job = match std::mem::replace(&mut self.grid, GridJob::Idle) {
            GridJob::Opening(job) | GridJob::Staged(job) => job,
            state => { self.grid = state; return; }
        };
        let budget = job.budget(elapsed, &self.front, pan);
        // The worker owns both endpoints. Even if it has already exited,
        // ready() observes the disconnected reply and schedules a redraw.
        self.grid = GridJob::Painting;
        let _ = self.send.send(Work::Paint(job, budget));
    }

    /// The frame loop calls this after presentation, also on a wake with
    /// no redraw. Continue an unfinished margin using the latest camera.
    pub fn finish_frame(&mut self, elapsed: Duration, moving: bool, pan: Option<Pan>) {
        self.pace.finish(elapsed, moving);
        if matches!(self.grid, GridJob::Staged(_)) {
            self.submit(pan, elapsed);
        }
    }

    /// Take a complete set together so a zoom never mixes two stroke widths.
    pub fn ready(&mut self, now: Instant) -> bool {
        if matches!(self.grid, GridJob::Stopped) { return false; }
        self.pace.begin();
        // Wait until the opening frame has reached the display.
        if matches!(self.grid, GridJob::Opening(_)) {
            self.submit(None, Duration::ZERO);
            return false;
        }
        if !matches!(self.grid, GridJob::Painting) {
            return self.settle.is_some_and(|at| now >= at);
        }
        let (batch, overview) = match self.receive.try_recv() {
            Ok(reply) => reply,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => {
                self.grid = GridJob::Stopped;
                return true;
            }
        };
        if let Some(layer) = overview {
            self.overview = Some(layer);
        }
        if !batch.missing.is_empty() {
            self.grid = GridJob::Staged(batch);
            return false;
        }
        self.grid = GridJob::Idle;
        let front = &mut self.front;
        let mut retired = Vec::new();
        for i in (0..front.tiles.len()).rev() {
            let at = front.tiles[i].at;
            if front.z != batch.z || at.width() != SIDE || !batch.area.contains(at.x0, at.y0) {
                retired.push(front.tiles.swap_remove(i));
            }
        }
        front.tiles.extend(batch.retained);
        if !retired.is_empty() {
            let _ = self.send.send(Work::Recycle(retired));
        }
        front.area = batch.area;
        front.z = batch.z;
        true
    }

    pub fn show(&mut self, cv: &mut Canvas, cam: &Camera, now: Instant) -> bool {
        if matches!(self.grid, GridJob::Stopped) { return false; }
        self.recent.store(true, Relaxed);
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
        if matches!(self.grid, GridJob::Idle) && self.settle.is_none() {
            let job = Request::new(cam, self.front.z, &self.front.tiles);
            if !job.missing.is_empty() {
                self.grid = GridJob::Staged(job);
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

    fn finish(cache: &mut Cache) {
        let until = Instant::now() + Duration::from_secs(5);
        cache.finish_frame(Duration::ZERO, false, None);
        while !cache.ready(Instant::now()) {
            assert!(Instant::now() < until, "no tile reply");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn a_margin_waits_for_presentation_and_rechecks_speed_between_slices() {
        let _look = crate::worn();
        let data = Arc::new(Ground::default());
        let cam = Camera { x: 0., y: 0., z: 0.5 };
        let mut cache = Cache::new(&data, &Tones::now(), &cam, (0., 0., 5000.)).unwrap();
        finish(&mut cache);
        let area = cache.front.area;
        let pan = Camera { x: 90., ..cam };
        let mut cv = Canvas::new(violet::device::W, violet::device::H);
        cache.show(&mut cv, &pan, Instant::now());
        let GridJob::Staged(job) = &cache.grid else { panic!("no staged margin") };
        let total = job.missing.len();
        assert!(total > 2 && job.retained.is_empty());
        assert!(matches!(cache.receive.try_recv(), Err(TryRecvError::Empty)));

        let frame = |cache: &mut Cache, speed| {
            cache.finish_frame(Duration::ZERO, true, Some(Pan { camera: pan, velocity: (speed, 0.) }));
            let until = Instant::now() + Duration::from_secs(5);
            while matches!(cache.grid, GridJob::Painting) {
                assert!(Instant::now() < until, "no slice reply");
                std::thread::sleep(Duration::from_millis(1));
                cache.ready(Instant::now());
            }
        };
        frame(&mut cache, 240.);
        let GridJob::Staged(job) = &cache.grid else { panic!("expected partial margin") };
        assert!((1..=2).contains(&job.retained.len()));
        assert_eq!(job.retained.len() + job.missing.len(), total);
        assert!(cache.front.area == area);
        assert!(cache.wake().is_some());

        // A faster drag needs the full remaining column immediately.
        frame(&mut cache, 4000.);
        assert!(matches!(cache.grid, GridJob::Idle));
        assert!(cache.front.area.x1 > area.x1);
    }

    #[test]
    fn only_a_hidden_margin_can_wait_for_another_frame() {
        let camera = Camera { x: 0., y: 0., z: 0.5 };
        let (x, y) = corner(&camera, camera.z);
        let visible = map().offset(x.round() as i32, y.round() as i32);
        let front = Layer { z: camera.z, area: visible.inset(-MARGIN), tiles: Vec::new() };
        let pan = || Some(Pan { camera, velocity: (240., 0.) });
        let hidden = visible.offset(visible.width() + MARGIN, 0);
        let mut job = Request { z: camera.z, area: front.area, missing: vec![hidden], retained: Vec::new() };
        assert!(matches!(job.budget(Duration::ZERO, &front, None), Budget::Immediate));
        assert!(matches!(job.budget(Duration::ZERO, &front, pan()), Budget::Margin { .. }));
        job.z *= 2.;
        assert!(matches!(job.budget(Duration::ZERO, &front, pan()), Budget::Immediate));
        job.z = camera.z;
        job.missing.push(visible);
        assert!(matches!(job.budget(Duration::ZERO, &front, pan()), Budget::Immediate));
    }

    #[test]
    fn losing_the_painter_after_presentation_falls_back_to_direct_drawing() {
        let _look = crate::worn();
        let data = Arc::new(Ground::default());
        let cam = Camera { x: 0., y: 0., z: 0.5 };
        let mut cache = Cache::new(&data, &Tones::now(), &cam, (0., 0., 5000.)).unwrap();
        finish(&mut cache);
        let pan = Camera { x: 90., ..cam };
        let mut cv = Canvas::new(violet::device::W, violet::device::H);
        assert!(cache.show(&mut cv, &pan, Instant::now()));
        cache.send = mpsc::channel().0;
        cache.receive = mpsc::channel().1;
        cache.finish_frame(Duration::ZERO, true, None);
        assert!(cache.wake().is_some() && cache.ready(Instant::now()));
        assert!(!cache.show(&mut cv, &pan, Instant::now()));
        assert!(cache.wake().is_none());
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
        assert!(!cache.pending(), "show the first frame before the worker starts");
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
            assert!(!cache.pending());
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
