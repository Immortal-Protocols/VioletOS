//! Four concurrent transfers feed one decoder. Only the decoder owns the
//! disk cache, revision, retry policy and session budget.
use super::{
    camera::Camera,
    ground::{Ground, Tones},
    saved::{now, Store, BODY},
    tiles::Cache,
    vector::{self, Tile},
    world::Place,
};
use std::{
    sync::{
        atomic::{AtomicUsize, Ordering::SeqCst},
        mpsc, Arc, Mutex,
    },
    time::{Duration, Instant},
};
use violet::{http, location::Point};

const BASE: &str = "https://tiles.openfreemap.org/planet";
const CAP: usize = 32 << 20;
#[cfg(test)]
pub const DAM: Point = Point {
    lat: 52.37308,
    lon: 4.89255,
};
type Fetch = fn(&str, usize) -> std::io::Result<http::Response>;
fn https(url: &str, limit: usize) -> std::io::Result<http::Response> {
    http::request_with_limit(
        "GET",
        url,
        &[("User-Agent", "VioletOS-Maps/1.0")],
        &[],
        limit,
    )
}
fn revision(data: &[u8]) -> Option<String> {
    let doc: serde_json::Value = serde_json::from_slice(data).ok()?;
    if doc["maxzoom"] != 14 || doc["minzoom"] != 0 {
        return None;
    }
    let rev = doc["tiles"][0]
        .as_str()?
        .strip_prefix(BASE)?
        .strip_prefix('/')?
        .strip_suffix("/{z}/{x}/{y}.pbf")?;
    (!rev.is_empty()
        && rev.len() <= 32
        && rev.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_'))
    .then(|| rev.to_owned())
}
fn expiry(r: &http::Response) -> Option<u64> {
    let mut seconds = None;
    for (_, v) in r
        .headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("cache-control"))
    {
        for part in v.split(',') {
            let p = part.trim().to_ascii_lowercase();
            if matches!(p.as_str(), "no-store" | "no-cache" | "must-revalidate") {
                return None;
            }
            if let Some(s) = p.strip_prefix("max-age=") {
                seconds = s.parse::<u64>().ok()
            }
        }
    }
    let left = seconds?.saturating_sub(r.header("age").unwrap_or("0").parse().ok()?);
    (left > 0).then(|| now().saturating_add(left.min(365 * 86400)))
}

const LANES: usize = 4;
#[derive(Default)]
struct Interest {
    tiles: Vec<Tile>,
    running: Vec<(Tile, http::Transfer)>,
}
impl Interest {
    fn set(&mut self, tiles: Vec<Tile>) {
        for (tile, token) in &self.running {
            if !tiles.contains(tile) {
                token.cancel();
            }
        }
        self.tiles = tiles;
    }
}
struct Work {
    tile: Tile,
    rev: String,
    limit: usize,
    token: http::Transfer,
}
type Reply = (Work, std::io::Result<http::Response>);
struct Downloads {
    send: mpsc::Sender<Work>,
    replies: mpsc::Receiver<Reply>,
    interest: Arc<Mutex<Interest>>,
}
fn download(w: &Work) -> std::io::Result<http::Response> {
    let Tile(z, x, y) = w.tile;
    http::get_cancellable(
        &format!("{BASE}/{}/{z}/{x}/{y}.pbf", w.rev),
        &[("User-Agent", "VioletOS-Maps/1.0")],
        w.limit,
        &w.token,
    )
}
impl Downloads {
    fn start(
        interest: Arc<Mutex<Interest>>,
        fetch: fn(&Work) -> std::io::Result<http::Response>,
    ) -> Option<Self> {
        let (send, jobs) = mpsc::channel::<Work>();
        let jobs = Arc::new(Mutex::new(jobs));
        let (done, replies) = mpsc::channel();
        for i in 0..LANES {
            let jobs = jobs.clone();
            let done = done.clone();
            std::thread::Builder::new()
                .name(format!("atlas fetch {i}"))
                .spawn(move || loop {
                    let work = jobs.lock().unwrap().recv();
                    let Ok(work) = work else { break };
                    let response = fetch(&work);
                    if done.send((work, response)).is_err() {
                        break;
                    }
                })
                .ok()?;
        }
        Some(Self {
            send,
            replies,
            interest,
        })
    }

    // Reserve the worst case before dispatch, including replies awaiting
    // decode. At most four bodies can be outstanding, even across pans.
    fn next(
        &self,
        tiles: &[Tile],
        rev: &str,
        used: &mut usize,
        current: &dyn Fn() -> bool,
    ) -> Option<Reply> {
        while current() {
            {
                let mut interest = self.interest.lock().unwrap();
                for &tile in tiles {
                    if interest.running.len() == LANES || *used == CAP {
                        break;
                    }
                    if !interest.tiles.contains(&tile)
                        || interest.running.iter().any(|(t, _)| *t == tile)
                    {
                        continue;
                    }
                    let limit = BODY.min(CAP - *used);
                    let token = http::Transfer::default();
                    self.send
                        .send(Work {
                            tile,
                            rev: rev.into(),
                            limit,
                            token: token.clone(),
                        })
                        .ok()?;
                    interest.running.push((tile, token));
                    *used += limit;
                }
                if interest.running.is_empty() {
                    return None;
                }
            }
            let (work, result) = match self.replies.recv_timeout(Duration::from_millis(12)) {
                Ok(pair) => pair,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(_) => return None,
            };
            self.interest
                .lock()
                .unwrap()
                .running
                .retain(|(t, _)| *t != work.tile);
            let bytes = result.as_ref().map_or(work.token.received(), |r| {
                r.body.len().max(work.token.received())
            });
            *used -= work.limit - bytes.min(work.limit);
            if work.token.cancelled() || work.rev != rev || !tiles.contains(&work.tile) {
                continue;
            }
            return Some((work, result));
        }
        None
    }
}

struct Source {
    downloads: Option<Downloads>,
    fetch: Fetch,
    store: Store,
    revision: Option<(String, Instant)>,
    retry: Instant,
    used: usize,
    detail: &'static str,
}
impl Source {
    fn get(&mut self, url: &str, limit: usize) -> Option<http::Response> {
        if Instant::now() < self.retry {
            self.detail = "Connection unavailable";
            return None;
        }
        let limit = limit.min(CAP - self.used);
        if limit == 0 {
            self.detail = "Session limit reached";
            return None;
        }
        let response = (self.fetch)(url, limit);
        self.used += response.as_ref().map_or(limit, |r| r.body.len().min(limit));
        self.accept(response, limit)
    }
    fn accept(
        &mut self,
        response: std::io::Result<http::Response>,
        limit: usize,
    ) -> Option<http::Response> {
        match response {
            Ok(r) if r.status == 200 && r.body.len() <= limit => Some(r),
            Ok(r) if r.status == 404 => {
                self.revision = None;
                self.detail = "Tile unavailable";
                None
            }
            other => {
                let delay = other
                    .ok()
                    .and_then(|r| r.header("retry-after")?.parse::<u64>().ok())
                    .unwrap_or(30);
                self.retry = Instant::now() + Duration::from_secs(delay.clamp(1, 86400));
                self.detail = "Connection unavailable";
                None
            }
        }
    }
    fn version(&mut self) -> Option<String> {
        if let Some((rev, t)) = &self.revision {
            if t.elapsed() < Duration::from_secs(3600) {
                return Some(rev.clone());
            }
        }
        let r = self.get(BASE, 256 << 10)?;
        let Some(rev) = revision(&r.body) else {
            self.retry = Instant::now() + Duration::from_secs(60);
            self.detail = "Unsupported map source";
            return None;
        };
        self.revision = Some((rev.clone(), Instant::now()));
        Some(rev)
    }
}
#[derive(PartialEq, Clone)]
struct View {
    origin: Point,
    tiles: Vec<Tile>,
    net: bool,
    style: usize,
}
#[derive(Clone)]
struct Job {
    reuse: bool,
    view: View,
    cam: Camera,
    tones: Tones,
}
pub struct Frame {
    pub ground: Arc<Ground>,
    pub cache: Option<Cache>,

    pub note: String,
    preview: bool,
    complete: bool,
}
pub enum Update {
    Base(Frame),
    Streets(Ground),
    Pins(Vec<Place>),
}
enum Task {
    Load(Job),
    Cancel,
}
// A parent covers 8 × 8 detailed tiles. Request only parents intersecting
// the current screen. Their pixels keep the streets visible across fast pans.
fn overview(tiles: &[Tile]) -> Vec<Tile> {
    let mut parents = Vec::new();
    for &Tile(z, x, y) in tiles {
        if z < 3 {
            continue;
        }
        let parent = Tile(z - 3, x / 8, y / 8);
        if !parents.contains(&parent) {
            parents.push(parent)
        }
    }
    parents
}

const ACTIVE_BYTES: usize = 8 << 20;
// Spare room in a small view can keep more neighbours decoded. The
// active view is still capped separately, even when the LRU is empty.
const DECODED_BYTES: usize = 16 << 20;
const OVERVIEW_BYTES: usize = 2 << 20;

struct Part {
    tile: Tile,
    ground: Arc<Ground>,
    overlays: vector::Overlays,
    cost: usize,
}
fn cost(g: &Ground) -> usize {
    [
        &g.land,
        &g.roads,
        &g.buildings,
        &g.labels,
        &g.water,
        &g.streams,
        &g.rail,
    ]
    .iter()
    .map(|list| {
        list.capacity() * std::mem::size_of::<super::ground::Feature>()
            + list
                .iter()
                .map(|f| f.points.capacity() * 8 + f.name.capacity())
                .sum::<usize>()
    })
    .sum()
}
#[derive(Default)]
struct Memory {
    key: Option<(Point, String)>,
    parts: Vec<Part>,
    zoom: Option<u8>,
    // Most recently visible at the back. Never shared across map revisions.
    recent: std::collections::VecDeque<Part>,
    sizes: std::collections::VecDeque<(Tile, usize)>,
}
impl Memory {
    fn select(&mut self, tiles: &[Tile], parents: &[Tile]) {
        // The same xyz can be a stripped overview or full detail at
        // different source zooms. Do not mix the two representations.
        if let Some(&Tile(z, _, _)) = tiles.first() {
            if self.zoom.is_some_and(|prev| prev != z) {
                self.parts.clear();
                self.recent.clear();
                self.sizes.clear();
            }
            self.zoom = Some(z);
        }
        let visible = |t| tiles.contains(&t) || parents.contains(&t);
        let mut bytes = 0;
        for part in std::mem::take(&mut self.parts) {
            if visible(part.tile) {
                bytes += part.cost;
                self.parts.push(part);
            } else {
                self.recent.push_back(part);
            }
        }
        for t in parents.iter().chain(tiles) {
            if let Some(i) = self.recent.iter().position(|p| p.tile == *t) {
                if bytes + self.recent[i].cost <= ACTIVE_BYTES {
                    let part = self.recent.remove(i).unwrap();
                    bytes += part.cost;
                    self.parts.push(part);
                }
            }
        }
        self.trim(bytes);
    }

    fn trim(&mut self, active: usize) {
        let mut total: usize = self.recent.iter().map(|p| p.cost).sum();
        while active + total > DECODED_BYTES || self.recent.len() > 32 {
            total -= self.recent.pop_front().unwrap().cost;
        }
    }

    fn fits(&self, tile: Tile, bytes: usize, overview: bool) -> bool {
        if self.recent.iter().any(|p| p.tile == tile) {
            // select already promoted every cached tile that fit.
            return false;
        }
        self.sizes
            .iter()
            .find(|(t, _)| *t == tile)
            .is_none_or(|(_, size)| {
                bytes + size <= ACTIVE_BYTES && (!overview || *size <= OVERVIEW_BYTES)
            })
    }

    // Annotation work starts only after the last base update has been sent.
    // Keep it interruptible between tiles, and never annotate parent tiles.
    fn annotations(&self, view: &View, current: impl Fn() -> bool, mut send: impl FnMut(Update)) {
        let detail = || {
            view.tiles
                .iter()
                .filter_map(|t| self.parts.iter().find(|p| p.tile == *t))
        };
        let mut streets = Ground::default();
        let mut left = 2 << 20;
        for part in detail() {
            if !current() {
                return;
            }
            if part.overlays.streets.is_empty() {
                continue;
            }
            if let Some(scene) = vector::decode(part.tile, &part.overlays.streets) {
                let mut piece = Ground::of(&scene, view.origin);
                let bytes = cost(&piece);
                if bytes > left {
                    break;
                }
                left -= bytes;
                streets.labels.append(&mut piece.labels);
            }
        }
        if !current() {
            return;
        }
        send(Update::Streets(streets));
        let mut places = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for part in detail() {
            if !current() {
                return;
            }
            if part.overlays.pins.is_empty() {
                continue;
            }
            if let Some(scene) = vector::decode(part.tile, &part.overlays.pins) {
                for p in scene.places {
                    if seen.insert(p.id()) {
                        places.push(p);
                    }
                    if places.len() == 1024 {
                        break;
                    }
                }
            }
            if places.len() == 1024 {
                break;
            }
        }
        if current() {
            send(Update::Pins(places));
        }
    }

    #[cfg(test)]
    fn load(&mut self, source: &mut Source, job: Job, current: impl Fn() -> bool) -> Option<Frame> {
        self.stream(source, job, &current, &|_| false, &mut |_| {})
    }

    fn stream(
        &mut self,
        source: &mut Source,
        mut job: Job,
        current: &dyn Fn() -> bool,
        wanted: &dyn Fn(Tile) -> bool,
        preview: &mut dyn FnMut(Frame),
    ) -> Option<Frame> {
        // A fresh worker has no provider metadata yet. Show valid local
        // coverage first, even when the network is allowed but slow.
        if current()
            && job.view.net
            && self.key.is_none()
            && source.revision.is_none()
            && source.store.best(&job.view.tiles).is_some()
        {
            let mut saved = job.clone();
            saved.view.net = false;
            let mut frame = self.stream(source, saved, current, wanted, preview)?;
            if frame.complete {
                return Some(frame);
            }
            if current() && !frame.ground.is_empty() {
                frame.preview = true;
                preview(frame);
            }
        }
        let View {
            origin, tiles, net, ..
        } = job.view;
        source.detail = "";
        if !current() {
            return None;
        }
        let mut rev = if net && !tiles.is_empty() {
            source.version()
        } else {
            None
        };
        let fetching = net && rev.is_some();
        if !fetching {
            rev = source.store.best(&tiles);
        }
        if self
            .key
            .as_ref()
            .is_some_and(|(o, r)| *o != origin || Some(r) != rev.as_ref())
        {
            *self = Self::default();
        }
        let mut parents = if job.cam.z < 0.6 && tiles.len() > 1 {
            overview(&tiles)
        } else {
            Vec::new()
        };
        self.select(&tiles, &parents);
        parents.sort_by_key(|t| !self.parts.iter().any(|p| p.tile == *t));
        let new_area = !parents.is_empty() && !self.parts.iter().any(|p| tiles.contains(&p.tile));
        let mut bytes = self.parts.iter().map(|p| p.cost).sum::<usize>();
        let mut ground = Ground::default();

        let mut complete = 0;
        // Only the first view needs a synchronous opening raster. Nearby
        // pans can feed the existing painter while it shows the overview.
        let mut previewed = job.reuse;
        // Reuse already decoded detail first. A preview must not cover an
        // existing sharp street with a coarse parent during a short pan.
        let mut order = tiles.clone();
        order.sort_by_key(|t| {
            if self.parts.iter().any(|p| p.tile == *t) {
                0
            } else if source.store.best(&[*t]).is_some() {
                1
            } else {
                2
            }
        });
        let retained = order
            .iter()
            .take_while(|t| self.parts.iter().any(|p| p.tile == **t))
            .count();
        let mut queue: Vec<_> = parents.iter().chain(&order).copied().collect();
        if source.downloads.is_some() {
            // Present memory and disk hits before blocking on a network miss.
            queue.sort_by_key(|t| {
                !self.parts.iter().any(|p| p.tile == *t)
                    && source.store.best(&[*t]).as_deref() != rev.as_deref()
            });
        }
        for index in 0..queue.len() {
            let mut tile = queue[index];
            if !current() {
                return None;
            }
            if !self.parts.iter().any(|p| p.tile == tile) {
                // Only a known size from this revision can veto a decode.
                if !self.fits(tile, bytes, parents.contains(&tile)) {
                    source.detail = "Detail limited";
                    continue;
                }
                let saved = source
                    .store
                    .read(tile, rev.as_deref())
                    .and_then(|(data, r)| {
                        let scene = vector::base(tile, &data)?;
                        rev = Some(r);
                        Some(scene)
                    });
                let (scene, mut overlays) = if let Some(scene) = saved {
                    scene
                } else if fetching {
                    if !current() {
                        return None;
                    }
                    let r = rev.as_deref()?;
                    let response = if let Some(pool) = &source.downloads {
                        if Instant::now() < source.retry {
                            continue;
                        }
                        let candidates: Vec<_> = queue[index..]
                            .iter()
                            .copied()
                            .filter(|t| {
                                *t == tile
                                    || (!self.parts.iter().any(|p| p.tile == *t)
                                        && self.fits(*t, bytes, parents.contains(t))
                                        && source.store.best(&[*t]).as_deref() != Some(r))
                            })
                            .collect();
                        let Some((work, reply)) =
                            pool.next(&candidates, r, &mut source.used, current)
                        else {
                            if !current() {
                                return None;
                            }
                            source.detail = "Session limit reached";
                            continue;
                        };
                        tile = work.tile;
                        let offset = queue[index..].iter().position(|t| *t == tile)?;
                        queue.swap(index, index + offset);
                        source.accept(reply, work.limit)
                    } else {
                        let Tile(z, x, y) = tile;
                        source.get(&format!("{BASE}/{r}/{z}/{x}/{y}.pbf"), BODY)
                    };
                    let Some(response) = response else {
                        continue;
                    };
                    // A change of viewport invalidates a frame, but a response
                    // still in the latest view can be reused. Cancel clears
                    // the wanted set before advancing the generation.
                    if !current() && !wanted(tile) {
                        return None;
                    }
                    let Some(scene) = vector::base(tile, &response.body) else {
                        source.detail = "Invalid map data";
                        continue;
                    };
                    if let Some(until) = expiry(&response) {
                        if source.store.put(tile, r, until, &response.body).is_err() {
                            source.detail = "Could not save tiles"
                        }
                    }
                    scene
                } else {
                    continue;
                };
                let mut piece = Ground::of(&scene, origin);
                if parents.contains(&tile) {
                    overlays = vector::Overlays::default();
                    piece.roads.retain(|f| f.class >= 2);
                }
                // Discard geometric Vec growth slack before charging the tile.
                for features in [
                    &mut piece.land,
                    &mut piece.water,
                    &mut piece.roads,
                    &mut piece.rail,
                    &mut piece.buildings,
                    &mut piece.streams,
                    &mut piece.labels,
                ] {
                    features.shrink_to_fit();
                }
                overlays.streets.shrink_to_fit();
                overlays.pins.shrink_to_fit();
                let cost = cost(&piece)
                    + overlays.streets.capacity()
                    + overlays.pins.capacity()
                    + std::mem::size_of::<Part>()
                    + std::mem::size_of::<Ground>();
                self.key = Some((origin, rev.clone()?));
                self.sizes.retain(|(t, _)| *t != tile);
                self.sizes.push_back((tile, cost));
                if self.sizes.len() > 64 {
                    self.sizes.pop_front();
                }
                if bytes + cost > ACTIVE_BYTES || (parents.contains(&tile) && cost > OVERVIEW_BYTES)
                {
                    source.detail = "Detail limited";
                    continue;
                }
                bytes += cost;
                self.trim(bytes);
                self.parts.push(Part {
                    tile,
                    ground: Arc::new(piece),
                    overlays,
                    cost,
                });
            }
            let coarse = parents.contains(&tile);
            let part = self.parts.iter().find(|p| p.tile == tile)?;
            if !part.ground.is_empty()
                || !part.ground.rail.is_empty()
                || !part.ground.streams.is_empty()
            {
                let piece = (tile.bounds(origin), part.ground.clone());
                // A late overview must never obscure a sharper tile.
                if coarse {
                    ground.parts.insert(0, piece);
                } else {
                    ground.parts.push(piece);
                }
            }
            if !coarse {
                complete += 1;
            }
            if index + 1 < parents.len() + order.len()
                && !ground.parts.is_empty()
                && (new_area || (!coarse && complete >= retained))
                && current()
            {
                let base = Arc::new(Ground {
                    parts: ground.parts.clone(),
                    ..Ground::default()
                });
                let cam = job.cam;
                let cache = if previewed {
                    None
                } else {
                    Cache::new(&base, &job.tones, &cam, (cam.x, cam.y, 4000. / cam.z))
                };
                if previewed || cache.is_some() {
                    preview(Frame {
                        ground: base,
                        cache,
                        note: String::new(),
                        preview: true,
                        complete: false,
                    });
                    previewed = true;
                }
            }
        }
        if !current() {
            return None;
        }
        if fetching && complete < tiles.len() {
            if let Some(other) = source
                .store
                .best(&tiles)
                .filter(|r| Some(r) != rev.as_ref())
            {
                job.view.tiles = tiles;
                let mut saved = job;
                saved.view.net = false;
                let mut f = self.stream(source, saved, current, wanted, preview)?;
                f.note = format!("Saved coverage  {}", other.get(..8).unwrap_or(""));
                return Some(f);
            }
        }
        let ground = Arc::new(ground);
        let cam = job.cam;
        let cache = if previewed || ground.is_empty() {
            None
        } else {
            Cache::new(&ground, &job.tones, &cam, (cam.x, cam.y, 4000. / cam.z))
        };
        let status = if tiles.is_empty() {
            "Outside map bounds"
        } else if !source.detail.is_empty() {
            source.detail
        } else if complete < tiles.len() {
            if self.parts.is_empty() {
                "No saved coverage"
            } else {
                "Partial coverage"
            }
        } else if ground.is_empty() {
            "No features here"
        } else if fetching {
            "Online"
        } else {
            "Saved map"
        };
        let date = rev.as_deref().and_then(|r| r.get(..8)).unwrap_or("");
        Some(Frame {
            ground,
            cache,
            note: format!("{status}  {date}"),
            preview: false,
            complete: complete == tiles.len(),
        })
    }
}

#[derive(Default)]
struct Pending {
    clear: bool,
    next: Option<(usize, Job)>,
}
impl Pending {
    fn replace(&mut self, id: usize, task: Task) {
        self.next = match task {
            Task::Cancel => {
                self.clear = true;
                None
            }
            Task::Load(job) => Some((id, job)),
        };
    }
}

struct Worker {
    send: mpsc::SyncSender<()>,
    pending: Arc<Mutex<Pending>>,
    receive: mpsc::Receiver<(usize, Update)>,
    generation: Arc<AtomicUsize>,
    wanted: Arc<Mutex<Interest>>,
}
impl Worker {
    fn start() -> Option<Self> {
        let (send, jobs) = mpsc::sync_channel(1);
        let pending = Arc::new(Mutex::new(Pending::default()));
        let slot = pending.clone();
        let (done, receive) = mpsc::sync_channel(1);
        let generation = Arc::new(AtomicUsize::new(0));
        let seq = generation.clone();
        let wanted = Arc::new(Mutex::new(Interest::default()));
        let latest = wanted.clone();
        std::thread::Builder::new()
            .name("atlas source".into())
            .spawn(move || {
                let mut source = Source {
                    downloads: Downloads::start(latest.clone(), download),
                    fetch: https,
                    store: Store::open("/data".into()),
                    revision: None,
                    retry: Instant::now(),
                    used: 0,
                    detail: "",
                };
                let mut mem = Memory::default();
                for () in jobs {
                    let pending = std::mem::take(&mut *slot.lock().unwrap());
                    if pending.clear {
                        mem = Memory::default();
                    }
                    let Some((id, job)) = pending.next else {
                        continue;
                    };
                    let current = || seq.load(SeqCst) == id;
                    if current() {
                        let view = job.view.clone();
                        let result = mem.stream(
                            &mut source,
                            job,
                            &current,
                            &|tile| latest.lock().unwrap().tiles.contains(&tile),
                            &mut |frame| {
                                if current() {
                                    // Never drop the first cache. Later previews are cumulative.
                                    if frame.cache.is_some() {
                                        let _ = done.send((id, Update::Base(frame)));
                                    } else {
                                        let _ = done.try_send((id, Update::Base(frame)));
                                    }
                                }
                            },
                        );
                        if let Some(frame) = result.filter(|_| current()) {
                            if done.send((id, Update::Base(frame))).is_err() {
                                break;
                            }
                            mem.annotations(&view, current, |update| {
                                let _ = done.send((id, update));
                            });
                        }
                    }
                }
            })
            .ok()?;
        Some(Self {
            send,
            pending,
            receive,
            generation,
            wanted,
        })
    }
    fn submit(&self, task: Task) {
        let tiles = match &task {
            Task::Load(job) if job.view.net => {
                let mut v = job.view.tiles.clone();
                if job.cam.z < 0.6 && v.len() > 1 {
                    v.extend(overview(&v))
                }
                v
            }
            _ => vec![],
        };
        self.wanted.lock().unwrap().set(tiles);
        let id = self.generation.fetch_add(1, SeqCst) + 1;
        self.pending.lock().unwrap().replace(id, task);
        // A queued wake already covers the latest position.
        let _ = self.send.try_send(());
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        self.wanted.lock().unwrap().set(vec![]);
        self.generation.fetch_add(1, SeqCst);
    }
}

#[derive(Default)]
pub struct Online {
    worker: Option<Worker>,
    view: Option<View>,
    refresh: Option<Instant>,
    permission: Option<bool>,
    deferred: Option<Update>,
    pub streets: Ground,
    pub note: String,
    pub waiting: bool,
    pub showing: bool,
}
impl Online {
    pub fn cancel(&mut self) {
        if let Some(w) = &self.worker {
            w.submit(Task::Cancel);
            // Drop any queued painted view, including its place index.
            while w.receive.try_recv().is_ok() {}
        }
        self.view = None;
        self.deferred = None;
        self.streets = Ground::default();
        self.permission = None;
        self.waiting = false;
        self.note.clear();
    }
    fn submit(&mut self, t: Task) {
        if self.worker.is_none() {
            self.worker = Worker::start()
        }
        if let Some(w) = &self.worker {
            self.waiting = true;
            w.submit(t)
        } else {
            self.note = "Worker unavailable".into();
        }
    }
    pub fn update(&mut self, origin: Point, cam: Camera, style: usize, reuse: bool) {
        // Only a local coverage miss reaches this path. Ask the system
        // before DNS or HTTP. Cached tiles remain usable after a denial.
        if self.permission.is_none() {
            match violet::sys("consent net").trim() {
                "pending" => {
                    self.waiting = true;
                    return;
                }
                "allow" => self.permission = Some(true),
                _ => self.permission = Some(false),
            }
        }
        let tiles = vector::visible(origin, cam);
        let mut key = tiles.clone();
        key.sort();
        let view = View {
            origin,
            tiles: key,
            net: self.permission == Some(true),
            style,
        };
        if self.view.as_ref() == Some(&view) && self.refresh.is_none_or(|t| t > Instant::now()) {
            return;
        }
        self.refresh = None;
        self.view = Some(view.clone());
        self.deferred = None;
        self.submit(Task::Load(Job {
            reuse,
            view: View { tiles, ..view },
            cam,
            tones: Tones::drawn(super::sheets::STYLES[style].sheet.as_ref()),
        }));
    }
    pub fn poll(&mut self, allow_overlays: bool) -> Option<Update> {
        if self.deferred.is_some() {
            if !allow_overlays {
                return None;
            }
            let update = self.deferred.take()?;
            self.waiting = !matches!(update, Update::Pins(_));
            return Some(update);
        }
        let worker = self.worker.as_ref()?;
        while let Ok((id, update)) = worker.receive.try_recv() {
            if id == worker.generation.load(SeqCst) {
                let Update::Base(ref f) = update else {
                    if !allow_overlays {
                        self.deferred = Some(update);
                        return None;
                    }
                    self.waiting = !matches!(update, Update::Pins(_));
                    return Some(update);
                };
                if !f.preview && self.permission == Some(true) {
                    let delay = if f.note.starts_with("Saved coverage")
                        || f.note.starts_with("Connection unavailable")
                        || f.note.starts_with("Tile unavailable")
                    {
                        60
                    } else {
                        3600
                    };
                    self.refresh = Some(Instant::now() + Duration::from_secs(delay));
                }
                self.note = f.note.clone();
                return Some(update);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use violet::faceplate::look::{settings_from, wear};

    fn fixture(url: &str, _: usize) -> std::io::Result<http::Response> {
        let body = if url == BASE {
            br#"{"tiles":["https://tiles.openfreemap.org/planet/20261227_test/{z}/{x}/{y}.pbf"],"minzoom":0,"maxzoom":14}"#.to_vec()
        } else {
            assert_eq!(
                url,
                "https://tiles.openfreemap.org/planet/20261227_test/14/8415/5384.pbf"
            );
            b"\x1a\x18\x0a\x05water\x12\x0d\x18\x03\x22\x09\x09\x00\x00\x12\x10\x00\x00\x10\x0f\x28\x10".to_vec()
        };
        Ok(http::Response {
            status: 200,
            headers: vec![("Cache-Control".into(), "public, max-age=3600".into())],
            body,
        })
    }

    #[test]
    fn four_in_flight_keep_overlap_and_cancel_obsolete() {
        static STARTED: AtomicUsize = AtomicUsize::new(0);
        static STOPPED: AtomicUsize = AtomicUsize::new(0);
        let interest = Arc::new(Mutex::new(Interest::default()));
        let tiles: Vec<_> = (0..5).map(|x| Tile(14, x, 1)).collect();
        interest.lock().unwrap().set(tiles.clone());
        let pool = Downloads::start(interest.clone(), |work| {
            STARTED.fetch_add(1, SeqCst);
            let until = Instant::now() + Duration::from_secs(3);
            while Instant::now() < until {
                if work.token.cancelled() {
                    STOPPED.fetch_add(1, SeqCst);
                    return Err(std::io::Error::other("cancelled"));
                }
                if work.tile.1 == 3 && STOPPED.load(SeqCst) == 3 {
                    return fixture(BASE, work.limit);
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            Err(std::io::ErrorKind::TimedOut.into())
        })
        .unwrap();
        let mut used = 0;
        let until = Instant::now() + Duration::from_secs(4);
        let first = pool.next(&tiles, "version", &mut used, &|| {
            STARTED.load(SeqCst) < 4 && Instant::now() < until
        });
        assert!(first.is_none());
        assert_eq!(STARTED.load(SeqCst), 4);
        assert_eq!(used, 4 * BODY);
        interest.lock().unwrap().set(vec![tiles[3]]);
        let (kept, reply) = pool
            .next(&tiles[3..4], "version", &mut used, &|| {
                Instant::now() < until
            })
            .unwrap();
        assert_eq!(kept.tile, tiles[3]);
        assert!(reply.is_ok());
        assert_eq!(STARTED.load(SeqCst), 4);
        assert_eq!(STOPPED.load(SeqCst), 3);
    }

    #[test]
    fn backtracking_promotes_recent_geometry_within_both_budgets() {
        let mut mem = Memory::default();
        let tile = |x| Tile(14, x, 1);
        let part = |x| Part {
            tile: tile(x),
            ground: Arc::new(Ground::default()),
            overlays: vector::Overlays::default(),
            cost: 3 << 20,
        };
        mem.parts = vec![part(0), part(1)];
        let one = mem.parts[1].ground.clone();
        mem.select(&[tile(2), tile(3)], &[]);
        mem.parts = vec![part(2), part(3)];
        mem.select(&[tile(1), tile(2)], &[]);
        assert!(mem.parts.iter().any(|p| Arc::ptr_eq(&one, &p.ground)));
        assert_eq!(mem.recent.len(), 2);
        mem.select(&[tile(4)], &[]);
        assert_eq!(mem.recent.len(), 4);
        mem.trim(ACTIVE_BYTES);
        assert_eq!(mem.recent.len(), 2);
        assert!(mem.recent.iter().all(|p| p.tile != tile(0)));
        mem.sizes.push_back((tile(5), 3 << 20));
        assert!(!mem.fits(tile(5), 6 << 20, false));
        assert!(mem.fits(tile(5), 5 << 20, false));
        assert!(!mem.fits(tile(5), 0, true));
        mem.select(&[Tile(11, 0, 0)], &[]);
        assert!(mem.parts.is_empty() && mem.recent.is_empty() && mem.sizes.is_empty());
    }

    #[test]
    fn neighbouring_views_share_the_same_overview() {
        let t = Tile(14, 8414, 5384);
        let next = Tile(14, 8415, 5384);
        assert_eq!(overview(&[t, next]), vec![Tile(11, 1051, 673)]);
        assert_eq!(overview(&[t]), overview(&[next]));
    }

    #[test]
    fn foreground_cache_no_network_and_stale_generation() {
        let _lock = crate::worn();
        wear(settings_from(&[]));
        let dir = std::env::temp_dir().join(format!("atlas-flow-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let mut source = Source {
            downloads: None,
            fetch: fixture,
            store: Store::open(dir.clone()),
            revision: None,
            retry: Instant::now(),
            used: 0,
            detail: "",
        };
        let job = |net| Job {
            reuse: false,
            view: View {
                origin: DAM,
                tiles: vec![Tile(14, 8415, 5384)],
                net,
                style: 0,
            },
            cam: Camera {
                x: 0.,
                y: 0.,
                z: 0.24,
            },
            tones: Tones::drawn(None),
        };
        let mut queue = Pending::default();
        queue.replace(1, Task::Load(job(true)));
        queue.replace(2, Task::Cancel);
        queue.replace(3, Task::Load(job(false)));
        queue.replace(4, Task::Load(job(false)));
        assert!(queue.clear && matches!(queue.next, Some((4, _))));
        let mut memory = Memory::default();
        assert!(memory
            .load(&mut source, job(false), || true)
            .unwrap()
            .ground
            .is_empty());
        assert_eq!(source.used, 0);
        assert!(memory.load(&mut source, job(true), || false).is_none());
        let f = memory.load(&mut source, job(true), || true).unwrap();
        assert_eq!(f.ground.parts.len(), 1);
        assert!(f.cache.is_some());
        source.fetch = |_, _| panic!("offline");
        source.store = Store::open(dir.clone());
        let saved = Memory::default()
            .load(&mut source, job(false), || true)
            .unwrap();
        assert!(saved.note.contains("Saved"));
        assert_eq!(saved.ground.parts.len(), 1);
        // Restart with network permission and no TileJSON in memory.
        // The fetch function still panics on any network request.
        let rev = source.revision.take();
        let warm = Memory::default()
            .load(&mut source, job(true), || true)
            .unwrap();
        assert!(warm.complete && warm.cache.is_some());
        source.revision = rev;
        // Change the camera while the first detail response is in flight.
        // Publish the parent and saved detail first. Keep the overlapping response
        // for the next view without repeating its network request.
        source.fetch = |_, n| {
            fixture(
                "https://tiles.openfreemap.org/planet/20261227_test/14/8415/5384.pbf",
                n,
            )
        };
        let mut sweep = job(true);
        sweep.view.tiles = vec![Tile(14, 8414, 5384), Tile(14, 8415, 5384)];
        let mut mem = Memory::default();
        let previews = std::cell::Cell::new(0);
        let checks = std::cell::Cell::new(0);
        let result = mem.stream(
            &mut source,
            sweep.clone(),
            &|| {
                if previews.get() < 2 {
                    return true;
                }
                checks.set(checks.get() + 1);
                checks.get() <= 2
            },
            &|t| t == Tile(14, 8414, 5384),
            &mut |f| {
                assert!(f.preview);
                assert_eq!(f.ground.parts.len(), previews.get() + 1);
                previews.set(previews.get() + 1);
            },
        );
        assert!(result.is_none());
        assert_eq!(previews.get(), 2);
        assert!(mem.parts.iter().any(|p| p.tile == Tile(14, 8414, 5384)));
        source.fetch = |_, _| panic!("repeated request");
        let mut pan = sweep.clone();
        pan.reuse = true;
        let view = sweep.view.clone();
        let complete = mem.load(&mut source, sweep, || true).unwrap();
        assert_eq!(complete.ground.parts.len(), 3);
        let reused = mem.load(&mut source, pan, || true).unwrap();
        assert!(reused.cache.is_none());
        assert_eq!(reused.ground.parts.len(), 3);
        let mut layers = Vec::new();
        mem.annotations(&view, || false, |_| panic!("obsolete view"));
        mem.annotations(&view, || true, |layer| layers.push(layer));
        assert!(matches!(
            layers.as_slice(),
            [Update::Streets(_), Update::Pins(_)]
        ));
        // Exercise the real scheduler and decoder together, including the
        // fifth request which must wait for an available transfer slot.
        let mut fresh = job(true);
        fresh.reuse = true;
        fresh.view.tiles = (8400..8405).map(|x| Tile(14, x, 5384)).collect();
        let interest = Arc::new(Mutex::new(Interest::default()));
        let mut needed = fresh.view.tiles.clone();
        needed.extend(overview(&fresh.view.tiles));
        let count = needed.len();
        interest.lock().unwrap().set(needed);
        source.downloads = Some(
            Downloads::start(interest.clone(), |w| {
                fixture(
                    "https://tiles.openfreemap.org/planet/20261227_test/14/8415/5384.pbf",
                    w.limit,
                )
            })
            .unwrap(),
        );
        let before = source.used;
        let result = mem.load(&mut source, fresh, || true).unwrap();
        assert!(result.complete);
        assert_eq!(result.ground.parts.len(), count);
        assert!(interest.lock().unwrap().running.is_empty());
        assert_eq!(source.used - before, count * 26);
        source.used = CAP;
        assert!(source.get(BASE, 100).is_none());
        assert!(source.store.clear());
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn reject_other_hosts_and_non_cacheable_responses() {
        assert_eq!(
            revision(&fixture(BASE, 1).unwrap().body).as_deref(),
            Some("20261227_test")
        );
        assert!(revision(br#"{"tiles":["https://example.org/planet/x/{z}/{x}/{y}.pbf"],"minzoom":0,"maxzoom":14}"#).is_none());
        let mut r = fixture(BASE, 1).unwrap();
        r.headers.push(("cache-control".into(), "no-store".into()));
        assert!(expiry(&r).is_none());
    }
}
