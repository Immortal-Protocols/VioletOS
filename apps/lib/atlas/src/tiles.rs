//! Keep the ground in device pixels at one scale. A pan copies rows of the same
//! tiles. A zoom samples them until the new scale is ready. Names never enter a tile.
mod composite;
mod fade;
mod pool;
mod pacing;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
mod backdrop;
use super::camera::{self, Camera};
use super::draw::Mask;
use super::ground::{self, Ground, Tones};
use pacing::Budget;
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

    fn show(&self, cv: &mut Canvas, origin: (f64, f64), scale: f64, weight: u32) {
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
                violet::canvas::mix_toward(&mut cv.px[to..to + len], &self.image.px[from..from + len], weight);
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
                let dst = &mut cv.px[to..to + len];
                if weight == 256 {
                    for (p, &col) in dst.iter_mut().zip(&columns) {
                        *p = src[usize::from(col)];
                    }
                } else {
                    for (p, &col) in dst.iter_mut().zip(&columns) {
                        *p = violet::canvas::mix_w(*p, src[usize::from(col)], weight);
                    }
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
    fn paint(&self, cv: &mut Canvas, cam: &Camera, weight: u32) {
        let origin = corner(cam, self.z);
        for tile in &self.tiles {
            tile.show(cv, origin, cam.z / self.z, weight);
        }
    }

    fn bounds(&self, cam: &Camera) -> Rect {
        project(self.area, corner(cam, self.z), cam.z / self.z)
    }
}

// A partial grid has exactly one owner. The UI holds it between
// frames, the painter during a slice. Only a complete grid can swap.
enum GridJob {
    Opening(Request),
    Idle,
    Staged(Request),
    Painting,
    Stopped,
}

enum Work {
    Backdrop(Arc<AtomicBool>, backdrop::Region, Arc<Ground>),
    Paint(Request, Arc<Ground>, Budget),
    Recycle(Vec<Tile>),
}

/// The worker belongs to one loaded scene and one sheet. Dropping the cache also
/// drops its reply channel, so an old location or look can never reappear.
pub struct Cache {
    send: Sender<Work>,
    recent: Arc<AtomicBool>,
    pace: Arc<pacing::Pace>,
    // The ground of the last submitted grid and the newest source snapshot.
    submitted: Arc<Ground>,
    latest: Arc<Ground>,
    departure: Option<Arc<Ground>>,
    receive: Receiver<Request>,
    opening: backdrop::Region,
    backdrop: backdrop::Backdrop,
    wide: Receiver<Option<Layer>>,
    grid: GridJob,
    last_scale: f64,
    settle: Option<Instant>,
    tones: Arc<Tones>,
    front: Layer,
    overview: Option<Layer>,
    // Keep at most one previous scale, using the pixels already painted.
    previous: Option<Layer>,
    destination: Option<Camera>,
    switched: Option<Instant>,
    fades: fade::Fades,
}

impl Cache {
    pub fn new(ground: &Arc<Ground>, tones: &Tones, cam: &Camera, region: (f64, f64, f64)) -> Option<Self> {
        let (send, jobs) = mpsc::channel::<Work>();
        let (done, receive) = mpsc::channel();
        let (painted, wide) = mpsc::channel();
        let tones = Arc::new(tones.clone());
        let client = Arc::downgrade(&tones);
        let recent = Arc::new(AtomicBool::new(false));
        let frames = recent.clone();
        let pace = Arc::new(pacing::Pace::default());
        let painter = pace.clone();
        std::thread::Builder::new().name("map tiles".into()).spawn(move || {
            let mut mask = Mask::new(Rect::new(0, 0, SIDE, SIDE));
            let mut pool = pool::Pool::default();
            while let Some(work) = pool.next(&jobs, &frames) {
                let (mut job, data, budget) = match work {
                    Work::Backdrop(cancelled, area, data) => {
                        let Some(inks) = client.upgrade() else { return };
                        let mut since = Instant::now();
                        let layer = measure!(BACKDROP, overview(&mut pool, &data, &inks, area, || {
                            if cancelled.load(Relaxed) { return false; }
                            painter.between_cells(&mut since);
                            !cancelled.load(Relaxed)
                        }));
                        if layer.is_none() { count!(INTERRUPTED, 1); }
                        if painted.send(layer).is_err() { return; }
                        continue;
                    }
                    Work::Paint(job, data, budget) => (job, data, budget),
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
                            count!(SPLIT, 1);
                            break;
                        }
                        painter.between_cells(&mut since);
                    }
                    // A change of region, sheet, or permission drops the owner.
                    let Some(inks) = client.upgrade() else { return };
                    job.retained.push(measure!(RASTER, Tile::paint_with(at, job.z, &data, &inks, &mut mask, pool.take())));
                    painted += 1;
                }
                job.missing.drain(..painted);
                if done.send(job).is_err() {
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
        Some(Self { send, recent, pace, submitted: ground.clone(), latest: ground.clone(), departure: None, receive, opening: region, wide, backdrop: Default::default(), grid, last_scale: cam.z, settle: None, tones, front, overview: None, previous: None, destination: None, switched: None, fades: fade::Fades::default() })
    }

    /// Reuse the old grid under a new streamed view. Only a source tile
    /// that was added or removed can change its clipped rectangle. Moving
    /// pixels through the first job leaves the opening frame intact.
    pub fn reuse(&mut self, mut old: Cache, before: &Ground, after: &Ground) {
        let GridJob::Opening(job) = &mut self.grid else { return };
        if self.tones.sheet != old.tones.sheet || before.parts.is_empty() || after.parts.is_empty() {
            return;
        }
        self.overview = old.overview;
        self.backdrop.inherit(&mut old.backdrop);
        if old.front.z != job.z {
            self.previous = Some(old.front);
            self.switched = Some(Instant::now());
            return;
        }
        let dirty = Self::changed(before, after, job.z);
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

    /// Prime the existing border cells only if the visible scene is intact.
    /// Pointer identity also rejects a re-decode from a different revision.
    /// Keep the wide backdrop and the active search area unchanged.
    pub fn extend_margin(&mut self, visible: &Ground, next: Arc<Ground>) -> bool {
        if visible.parts.is_empty() || next.parts.len() <= visible.parts.len()
            || !visible.parts.iter().all(|(area, part)| {
                next.parts.iter().any(|(b, other)| b == area && Arc::ptr_eq(part, other))
            })
        {
            return false;
        }
        self.latest = next;
        true
    }

    /// Keep the front grid visible while the worker fills changed cells.
    /// Multiple arrivals during a paint collapse into one new request.
    pub fn revise(&mut self, ground: &Arc<Ground>) {
        self.latest = ground.clone();
        self.backdrop.revise();
    }

    // A streaming preview is cumulative only within its own request.
    // Replacing a complete departure or arrival with its first tile would
    // bake opaque land into the next grid, even after the flight has ended.
    pub fn loses_coverage(&self, cam: Camera, next: &Ground) -> bool {
        self.backdrop.supports(cam, self.overview.as_ref()) && !backdrop::covers(next, cam)
    }

    pub fn motion(&mut self, moving: bool) {
        self.backdrop.motion(moving);
    }

    pub fn prepare(&mut self, route: Option<Camera>) -> bool {
        if self.backdrop.route != route {
            self.departure = route.map(|_| self.latest.clone());
        }
        self.backdrop.plan(route, self.overview.as_ref());
        if let Some(cam) = route {
            self.backdrop.request(&self.send, &self.latest, cam, false);
        }
        self.backdrop.ready
    }

    // Slow only while the worker is actually preparing a replacement.
    // Once that job finishes, never wait on a network or coverage miss.
    pub fn outruns_grid(&self, cam: &Camera) -> bool {
        if !self.pending() || !self.backdrop.ready { return false; }
        let visible = map();
        let sharp = |layer: &Layer| cam.z <= layer.z * 1.5
            && layer.bounds(cam).intersect(visible) == visible;
        !sharp(&self.front) && !self.previous.as_ref().is_some_and(sharp)
    }

    fn keep_sharp_centre(&self, cam: &Camera) -> bool {
        self.destination.is_some() && self.previous.as_ref().is_some_and(|old| {
            old.z > self.front.z && cam.z > self.front.z * 1.5
                && old.bounds(cam).intersect(map()) == map()
        })
    }

    pub fn prepared(&self) -> bool {
        self.backdrop.ready
    }

    pub fn release_departure(&mut self) {
        self.departure = None;
    }

    fn raster_source(&self, target: Camera) -> &Arc<Ground> {
        self.departure.as_ref()
            .filter(|data| backdrop::covers(data, target))
            .unwrap_or(&self.latest)
    }

    pub fn same_style(&self, style: usize) -> bool {
        self.tones.sheet == super::sheets::STYLES[style].sheet.as_ref()
    }

    pub fn covers(&self, cam: &Camera, style: usize) -> bool {
        self.same_style(style)
            && self.overview.as_ref().is_some_and(|o| o.bounds(cam).intersect(map()) == map())
    }

    pub fn aim(&mut self, destination: Option<Camera>) {
        self.destination = destination;
    }

    // Bridge large zoom-outs with one local raster. Centre it on the
    // destination only when it can cover the current centre too. Never
    // ask the source for intermediate views or chase a late animation.
    fn paint_target(&self, cam: &Camera) -> Camera {
        let Some(end) = self.destination else { return *cam };
        let bridge = end.z * 3.;
        if self.front.z > end.z * 5. && cam.z > bridge
            && (end.x - cam.x).hypot(end.y - cam.y) * bridge < f64::from(camera::WIDTH / 2.)
        {
            Camera { z: bridge, ..end }
        } else {
            end
        }
    }

    fn pending(&self) -> bool {
        matches!(self.grid, GridJob::Staged(_) | GridJob::Painting)
    }

    pub fn settled(&self) -> bool {
        matches!(self.grid, GridJob::Stopped)
            || (matches!(self.grid, GridJob::Idle) && Arc::ptr_eq(&self.submitted, &self.latest))
    }

    pub fn wake(&self) -> Option<Instant> {
        if matches!(self.grid, GridJob::Stopped) {
            None
        } else if matches!(self.grid, GridJob::Opening(_)) {
            Some(Instant::now())
        } else if self.pending() || self.backdrop.busy() {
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
        let _ = self.send.send(Work::Paint(job, self.submitted.clone(), budget));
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
    pub fn ready(&mut self, now: Instant, camera: Option<Camera>) -> bool {
        if matches!(self.grid, GridJob::Stopped) { return false; }
        self.pace.begin();
        let send = &self.send;
        let switching = self.switched.is_some();
        if self.switched.is_some() && camera.is_some_and(|cam| self.keep_sharp_centre(&cam)) {
            self.switched = Some(now);
        }
        if self.switched.is_some_and(|at| now.saturating_duration_since(at) >= crate::FADE_TIME) {
            self.switched = None;
            if self.previous.as_ref().is_some_and(|old| old.z >= self.front.z) {
                if let Some(old) = self.previous.take() {
                    let _ = send.send(Work::Recycle(old.tiles));
                }
            }
        }
        let mut redraw = self.fades.advance(now, |tiles| {
            let _ = send.send(Work::Recycle(tiles));
        }) || switching;
        if let Ok(layer) = self.wide.try_recv() {
            if let Some(retired) = self.backdrop.accept(layer, &mut self.overview) {
                let _ = send.send(Work::Recycle(retired.tiles));
            }
            redraw = true;
        }
        // An exposed edge can need fallback pixels during a gesture. A
        // routine refresh waits for the current detail grid and a still camera.
        if let Some(cam) = camera.filter(|_| self.settled() && self.backdrop.route.is_none()) {
            let full = |layer: &Layer| layer.bounds(&cam).intersect(map()) == map();
            let gap = !full(&self.front) && !self.previous.as_ref().is_some_and(full)
                && !self.backdrop.supports(cam, self.overview.as_ref());
            self.backdrop.request(&self.send, &self.latest, cam, gap);
        }
        // The worker can share the drawing thread's core. Let the opening
        // frame reach the display before asking it to fill the grid.
        if matches!(self.grid, GridJob::Opening(_)) {
            if self.overview.is_none() {
                self.backdrop.open(&self.send, &self.submitted, self.opening);
            }
            self.submit(None, Duration::ZERO);
            return !self.pending();
        }
        if !matches!(self.grid, GridJob::Painting) {
            return redraw || self.settle.is_some_and(|at| now >= at);
        }
        let batch = match self.receive.try_recv() {
            Ok(batch) => batch,
            Err(TryRecvError::Empty) => return redraw,
            Err(TryRecvError::Disconnected) => {
                self.grid = GridJob::Stopped;
                return true;
            }
        };
        if !batch.missing.is_empty() {
            self.grid = GridJob::Staged(batch);
            return redraw;
        }
        self.grid = GridJob::Idle;
        let batch = Layer { area: batch.area, z: batch.z, tiles: batch.retained };
        if batch.z != self.front.z && camera.is_some() {
            let old = std::mem::replace(&mut self.front, batch);
            if let Some(previous) = self.previous.replace(old) {
                let _ = self.send.send(Work::Recycle(previous.tiles));
            }
            self.switched = Some(now);
            return true;
        }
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
        if let Some(cam) = camera.filter(|_| front.tiles.iter().chain(&retired).all(|t| t.at.width() == SIDE)) {
            self.fades.begin(now, &cam, front, &batch, &mut retired, self.overview.as_ref());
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
        let weight = if let Some(start) = self.switched {
            // Keep the sharper departure until close to the landing scale.
            if self.keep_sharp_centre(cam) {
                self.switched = Some(now);
                256
            } else {
                let t = now.saturating_duration_since(start).as_secs_f32() / crate::FADE_TIME.as_secs_f32();
                (256. * (1. - t.clamp(0., 1.))) as u32
            }
        } else {
            0
        };
        composite::Layers {
            front: &self.front,
            previous: self.previous.as_ref(),
            overview: self.overview.as_ref(),
            fades: &self.fades,
            land: self.tones.land,
        }.paint(cv, cam, now, weight);
        // There is at most one job. When it finishes we ask for the camera's
        // current view, skipping every intermediate request during a gesture.
        let target = self.paint_target(cam);
        // A fast source can deliver the destination before the first
        // zoom frame. Retain the departure vectors for intermediate grids.
        let data = self.raster_source(target).clone();
        if self.backdrop.route.is_some() && (!self.backdrop.ready || !backdrop::covers(&data, target)) {
            return true;
        }
        if matches!(self.grid, GridJob::Idle) && (self.settle.is_none() || self.destination.is_some()) {
            let mut job = Request::new(&target, self.front.z, &self.front.tiles);
            let revised = !Arc::ptr_eq(&self.submitted, &data);
            if revised && self.front.z == job.z {
                let dirty = Self::changed(&self.submitted, &data, job.z);
                for t in &self.front.tiles {
                    if job.area.contains(t.at.x0, t.at.y0) && dirty.iter().any(|r| r.touches(t.at)) {
                        job.missing.push(t.at);
                    }
                }
            }
            // Only a live fade can put us over three grids. Its next
            // advance drives another frame. Recompute from the latest
            // camera and source then, without queueing obsolete work.
            let held = self.front.tiles.len()
                + self.previous.as_ref().map_or(0, |old| old.tiles.len())
                + self.fades.held_cells();
            if held + job.missing.len() > pool::CELL_BUDGET {
                count!(DEFER, 1);
                return true;
            }
            if revised { self.submitted = data.clone(); }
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
fn overview(pool: &mut pool::Pool, ground: &Ground, tones: &Tones,
    (x, y, reach): backdrop::Region, proceed: impl FnMut() -> bool) -> Option<Layer> {
    let half = pool::WIDE / 2;
    let k = f64::from(half) / reach;
    let z = k / f64::from(fp::SCALE);
    let area = Rect::new(-half, -half, half, half).offset((x * k).round() as i32, (-y * k).round() as i32);
    Some(Layer { z, area, tiles: vec![pool.wide(area, z, ground, tones, proceed)?] })
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::ground::Feature;

    fn finish(cache: &mut Cache) {
        let until = Instant::now() + Duration::from_secs(5);
        cache.finish_frame(Duration::ZERO, false, None);
        while !cache.ready(Instant::now(), None) || cache.pending() {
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
                cache.ready(Instant::now(), Some(pan));
            }
        };
        frame(&mut cache, 240.);
        let GridJob::Staged(job) = &cache.grid else { panic!("expected partial margin") };
        assert!((1..=2).contains(&job.retained.len()));
        assert_eq!(job.retained.len() + job.missing.len(), total);
        assert!(cache.front.area == area);
        assert!(cache.wake().is_some());

        // Speed up while a newer source revision arrives. Finish the same
        // snapshot in this frame, then let the next draw pick up the revision.
        cache.revise(&Arc::new(Ground::default()));
        frame(&mut cache, 4000.);
        assert!(matches!(cache.grid, GridJob::Idle));
        assert!(cache.front.area.x1 > area.x1);
        assert!(Arc::ptr_eq(&cache.submitted, &data));
        assert!(!cache.settled());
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
        assert!(cache.wake().is_some() && cache.ready(Instant::now(), Some(pan)));
        assert!(!cache.show(&mut cv, &pan, Instant::now()));
        assert!(cache.settled() && cache.wake().is_none());
    }

    #[test]
    fn prefetch_can_only_extend_the_active_geometry() {
        let _look = crate::worn();
        let bounds = [-1000., -1000., 1000., 1000.];
        let left = (bounds, Arc::new(Ground::default()));
        let right = ([1000., -1000., 3000., 1000.], Arc::new(Ground::default()));
        let scene = |parts| Arc::new(Ground { parts, ..Ground::default() });
        let original = scene(vec![left.clone()]);
        let cam = Camera { x: 0., y: 0., z: 0.5 };
        let mut cache = Cache::new(&original, &Tones::now(), &cam, (0.,0.,1000.)).unwrap();
        let changed = scene(vec![(bounds, Arc::new(Ground::default())), right.clone()]);
        assert!(!cache.extend_margin(&original, changed));
        assert!(Arc::ptr_eq(&cache.latest, &original));
        let more = scene(vec![left, right]);
        assert!(cache.extend_margin(&original, more.clone()));
        assert!(Arc::ptr_eq(&cache.latest, &more));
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
        let GridJob::Opening(job) = &next.grid else { panic!("expected opening grid") };
        assert!(!job.retained.is_empty() && !job.missing.is_empty());
        assert!(job.retained.iter().all(|tile| tile.at.x1 < 0));
        let total = job.retained.len() + job.missing.len();
        finish(&mut next);
        assert_eq!(next.front.tiles.len(), total);

        let mut cv = Canvas::new(violet::device::W, violet::device::H);
        next.revise(&before);
        assert!(next.show(&mut cv, &cam, Instant::now()));
        assert!(next.pending());
        next.revise(&after);
        finish(&mut next);
        assert!(!next.settled());
        assert!(next.show(&mut cv, &cam, Instant::now()));
        finish(&mut next);
        assert!(next.settled());
        assert_eq!(next.front.tiles.len(), total);
    }

    #[test]
    fn overlapping_fades_defer_only_the_job_and_retry_the_newest_source() {
        let _look = crate::worn();
        let scene = || Arc::new(Ground {
            parts: vec![([-4000., -4000., 4000., 4000.], Arc::default())],
            ..Ground::default()
        });
        let cam = Camera { x: 128., y: -128., z: 0.5 };
        let mut cache = Cache::new(&scene(), &Tones::now(), &cam, (0., 0., 4000.)).unwrap();
        finish(&mut cache);
        let mut cv = Canvas::new(violet::device::W, violet::device::H);
        let now = Instant::now();
        let until = now + Duration::from_secs(5);
        // Freeze animation time while several complete source updates arrive.
        // The worker must stop taking jobs before it needs another grid.
        let cells = cache.front.tiles.len();
        loop {
            let next = scene();
            cache.revise(&next);
            let held = cells + cache.fades.held_cells();
            assert!(cache.show(&mut cv, &cam, now));
            if !cache.pending() {
                assert!(held + cells > pool::CELL_BUDGET);
                assert!(!cache.settled());
                break;
            }
            assert!(held + cells <= pool::CELL_BUDGET);
            cache.finish_frame(Duration::ZERO, false, None);
            while cache.pending() {
                assert!(Instant::now() < until);
                cache.ready(now, Some(cam));
                std::thread::yield_now();
            }
        }
        let newest = scene();
        cache.revise(&newest);
        let later = now + crate::FADE_TIME;
        assert!(cache.ready(later, Some(cam)));
        assert_eq!(cache.fades.held_cells(), 0);
        assert!(cache.show(&mut cv, &cam, later));
        assert!(cache.pending());
        finish(&mut cache);
        assert!(Arc::ptr_eq(&cache.submitted, &newest));
        assert_eq!(cache.front.tiles.len(), cells);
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
        assert!(cache.ready(due, None));
        assert!(cache.show(&mut cv, &cam, due));
        finish(&mut cache);
        assert!(cache.show(&mut cv, &cam, due));
        assert_eq!(cache.front.z, cam.z);
        assert!(cache.wake().is_none());
        ground::paint(&mut reference, &ground, &cam, &tones);
        assert!(cv.px.iter().eq(reference.px.iter()));
    }

    #[test]
    fn refreshed_backdrop_can_launch_immediately_and_reject_a_late_reply() {
        let _look = crate::worn();
        let cam = Camera { x: 3000., y: 0., z: 3.2 };
        let route = super::super::flight::Flight::new(cam, Camera { x: 0., y: 0., z: 0.24 }, Instant::now()).unwrap().corridor();
        let data = Arc::new(Ground { parts: vec![([-12000.,-12000.,12000.,12000.], Arc::default())], ..Ground::default() });
        let mut cache = Cache::new(&data, &Tones::now(), &cam, (3000.,0.,1250.)).unwrap();
        finish(&mut cache);
        cache.revise(&data);
        cache.ready(Instant::now(), Some(cam));
        let until = Instant::now() + Duration::from_secs(5);
        while cache.backdrop.busy() {
            cache.ready(Instant::now(), Some(cam));
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(cache.prepare(Some(route)));
        let landing = Camera { x: 0., y: 0., z: 0.24 };
        let partial = Ground { parts: vec![([-3000.,-3000.,3000.,100.], Arc::default())], ..Ground::default() };
        assert!(cache.loses_coverage(landing, &partial));
        assert!(!cache.loses_coverage(landing, &data));
        assert!(!cache.backdrop.busy());
        cache.prepare(None);
        assert!(cache.loses_coverage(landing, &partial));
        cache.ready(Instant::now(), Some(cam));
        assert!(cache.backdrop.busy());
        let beyond = Camera { x: 30000., ..route };
        assert!(!cache.prepare(Some(beyond)));
        while cache.backdrop.busy() {
            cache.ready(Instant::now(), Some(cam));
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(!cache.prepare(Some(beyond)));
    }

    #[test]
    fn fast_arrival_keeps_departure_vectors_until_the_camera_crosses() {
        let _look = crate::worn();
        let start = Camera { x: 3000., y: 0., z: 3.2 };
        let end = Camera { x: 0., y: 0., z: 0.24 };
        let now = Instant::now();
        let flight = super::super::flight::Flight::new(start, end, now).unwrap();
        let scene = |bounds| Arc::new(Ground { parts: vec![(bounds, Arc::default())], ..Ground::default() });
        let from = scene([1500., -1500., 4500., 1500.]);
        let to = scene([-2000., -2000., 2000., 2000.]);
        let mut cache = Cache::new(&from, &Tones::now(), &start, (3000., 0., 1250.)).unwrap();
        cache.prepare(Some(flight.corridor()));
        cache.revise(&to);
        assert!(Arc::ptr_eq(cache.raster_source(flight.raster(now)), &from));
        assert!(Arc::ptr_eq(cache.raster_source(end), &to));
        cache.release_departure();
        assert!(cache.departure.is_none());
    }

    #[test]
    fn flight_paints_the_endpoint_while_the_camera_is_still_moving() {
        let _look = crate::worn();
        let cam = Camera { x: 0., y: 0., z: 3.2 };
        let target = Camera { x: 150., y: -50., z: 0.24 };
        let data = Arc::new(Ground::default());
        let mut cache = Cache::new(&data, &Tones::now(), &cam, (0.,0.,5000.)).unwrap();
        finish(&mut cache);
        let mut cv = Canvas::new(violet::device::W, violet::device::H);
        cache.aim(Some(target));
        let mid = Camera { z: 2., ..cam };
        assert!(cache.show(&mut cv, &mid, Instant::now()));
        assert!(cache.pending());
        let until = Instant::now() + Duration::from_secs(5);
        cache.finish_frame(Duration::ZERO, true, None);
        while cache.pending() {
            cache.ready(Instant::now(), Some(mid));
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(cache.front.z, target.z * 3.);
        assert_eq!(cache.previous.as_ref().unwrap().z, cam.z);
        assert_eq!(cache.paint_target(&mid), target);
        assert!(cache.show(&mut cv, &mid, Instant::now()));
        cache.finish_frame(Duration::ZERO, true, None);
        while cache.pending() {
            cache.ready(Instant::now(), Some(mid));
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(cache.front.z, target.z);
        assert_eq!(cache.front.bounds(&target).intersect(map()), map());
        assert_eq!(cache.previous.as_ref().unwrap().z, target.z * 3.);
        cache.aim(None);
        cache.ready(Instant::now() + crate::FADE_TIME, Some(target));
        assert!(cache.previous.is_none());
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
