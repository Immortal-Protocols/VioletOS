//! OpenFreeMap session. Only the source thread touches provider metadata,
//! cache files and the decoder. A view always uses one coherent edition.
mod downloads;
mod memory;
#[cfg(test)]
mod tests;

use super::{
    plan::{self, supporting},
    Frame, Issue, Job, View,
};
use crate::{
    ground::Ground,
    saved::{now, Store, BODY},
    tiles::Cache,
    vector::Tile,
};
pub(super) use downloads::Interest;
use downloads::{Downloads, Work};
pub(super) use memory::Memory;
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use violet::http;

const BASE: &str = "https://tiles.openfreemap.org/planet";
const CAP: usize = 32 << 20;
const HEADERS: &[(&str, &str)] = &[("User-Agent", "VioletOS-Maps/1.0")];
type Fetch = fn(&str, usize) -> std::io::Result<http::Response>;
fn https(url: &str, limit: usize) -> std::io::Result<http::Response> {
    http::request_with_limit("GET", url, HEADERS, &[], limit)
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

fn download(w: &Work) -> std::io::Result<http::Response> {
    let Tile(z, x, y) = w.tile;
    http::get_cancellable(
        &format!("{BASE}/{}/{z}/{x}/{y}.pbf", w.rev),
        HEADERS,
        w.limit,
        &w.token,
    )
}
pub(super) struct Source {
    downloads: Option<Downloads>,
    fetch: Fetch,
    store: Store,
    revision: Option<(String, Instant)>,
    retry: Instant,
    used: usize,
    issue: Option<Issue>,
}
impl Source {
    pub(super) fn open(interest: Arc<Mutex<Interest>>) -> Self {
        Self {
            downloads: Downloads::start(interest, download),
            fetch: https,
            store: Store::open("/data".into()),
            revision: None,
            retry: Instant::now(),
            used: 0,
            issue: None,
        }
    }

    fn paused(&mut self) -> bool {
        if Instant::now() >= self.retry {
            return false;
        }
        self.issue = Some(Issue::Unavailable);
        true
    }

    // A view requested during backoff still needs a retry when it stops
    // moving. Keep successful views for an hour. Respect longer Retry-After.
    fn refresh(&self, now: Instant, complete: bool) -> Instant {
        if !complete && self.retry > now {
            return self.retry;
        }
        let delay = match (complete, self.issue) {
            (false, None | Some(Issue::Unavailable | Issue::Unsupported | Issue::InvalidData)) => {
                60
            }
            _ => 3600,
        };
        now + Duration::from_secs(delay)
    }

    fn get(&mut self, url: &str, limit: usize) -> Option<http::Response> {
        if self.paused() {
            return None;
        }
        let limit = limit.min(CAP - self.used);
        if limit == 0 {
            self.issue = Some(Issue::SessionLimit);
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
                self.issue = Some(Issue::Unavailable);
                None
            }
            other => {
                let delay = other
                    .ok()
                    .and_then(|r| r.header("retry-after")?.parse::<u64>().ok())
                    .unwrap_or(30);
                self.retry = Instant::now() + Duration::from_secs(delay.clamp(1, 86400));
                self.issue = Some(Issue::Unavailable);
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
            self.issue = Some(Issue::Unsupported);
            return None;
        };
        self.revision = Some((rev.clone(), Instant::now()));
        Some(rev)
    }

    // Move the first completed candidate to the head even on HTTP
    // failure. The scheduler must retire exactly the tile we consumed.
    fn request(
        &mut self,
        queue: &mut [Tile],
        r: &str,
        current: &dyn Fn() -> bool,
        eligible: impl Fn(&Tile) -> bool,
    ) -> Option<http::Response> {
        let tile = *queue.first()?;
        if self.paused() {
            return None;
        }
        if let Some(pool) = &self.downloads {
            let candidates: Vec<_> = queue
                .iter()
                .copied()
                .filter(|t| *t == tile || (eligible(t) && !self.store.contains(*t, Some(r))))
                .collect();
            let Some((work, reply)) = measure!(
                WAIT_DOWNLOAD,
                pool.next(&candidates, r, &mut self.used, current)
            ) else {
                if !current() {
                    return None;
                }
                self.issue = Some(Issue::SessionLimit);
                return None;
            };
            let offset = queue.iter().position(|t| *t == work.tile)?;
            queue.swap(0, offset);
            self.accept(reply, work.limit)
        } else {
            let Tile(z, x, y) = tile;
            self.get(&format!("{BASE}/{r}/{z}/{x}/{y}.pbf"), BODY)
        }
    }
}

impl Memory {
    #[cfg(test)]
    fn load(&mut self, source: &mut Source, job: Job, current: impl Fn() -> bool) -> Option<Frame> {
        self.stream(source, job, &current, &|_| false, &mut |_| {})
    }

    pub(super) fn stream(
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
                frame.refresh = Some(source.refresh(Instant::now(), true));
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
        source.issue = None;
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
        let mut parents = supporting(&tiles, job.cam.z, job.view.corridor, origin);
        let mut bytes = self.select(&tiles, &parents);
        parents.sort_by_key(|t| !self.parts.iter().any(|p| p.tile == *t));
        let new_area = !parents.is_empty() && !self.parts.iter().any(|p| tiles.contains(&p.tile));
        let mut ground = Ground::default();

        let mut complete = 0;
        // Only the first view needs a synchronous opening raster. Nearby
        // pans can feed the existing painter while it shows the overview.
        let mut previewed = job.reuse;
        let (mut queue, retained) = measure!(
            PLAN,
            plan::schedule(
                &tiles,
                &parents,
                job.cam.z,
                source.downloads.is_some(),
                |t| self.parts.iter().any(|p| p.tile == *t),
                |t| source.store.contains(*t, None),
                |t| source.store.contains(*t, rev.as_deref()),
            )
        );
        count!(MEMORY_HIT, retained as u64);
        for index in 0..queue.len() {
            let mut tile = queue[index];
            if !current() {
                return None;
            }
            if !self.parts.iter().any(|p| p.tile == tile) {
                // Only a known size from this revision can veto a decode.
                if !self.fits(tile, bytes, parents.contains(&tile)) {
                    source.issue = Some(Issue::DetailLimit);
                    continue;
                }
                let saved = measure!(DISK, source.store.read(tile, rev.as_deref())).and_then(
                    |(data, r)| {
                        let scene = measure!(DECODE, self.decoder.base(tile, data))?;
                        count!(DISK_HIT, 1);
                        rev = Some(r);
                        Some(scene)
                    },
                );
                let (scene, overlays) = if let Some(scene) = saved {
                    scene
                } else if fetching {
                    if !current() {
                        return None;
                    }
                    let r = rev.as_deref()?;
                    let response = source.request(&mut queue[index..], r, current, |t| {
                        !self.parts.iter().any(|p| p.tile == *t)
                            && self.fits(*t, bytes, parents.contains(t))
                    });
                    let Some(response) = response else { continue };
                    tile = queue[index];
                    // A change of viewport invalidates a frame, but a response
                    // still in the latest view can be reused. Cancel clears
                    // the wanted set before advancing the generation.
                    if !current() && !wanted(tile) {
                        return None;
                    }
                    let Some(scene) = measure!(DECODE, self.decoder.base(tile, &response.body))
                    else {
                        source.issue = Some(Issue::InvalidData);
                        continue;
                    };
                    if let Some(until) = expiry(&response) {
                        if source.store.put(tile, r, until, &response.body).is_err() {
                            source.issue = Some(Issue::Storage)
                        }
                    }
                    scene
                } else {
                    continue;
                };
                if !self.admit(
                    tile,
                    parents.contains(&tile),
                    origin,
                    rev.as_deref()?,
                    (scene, overlays),
                    &mut bytes,
                ) {
                    source.issue = Some(Issue::DetailLimit);
                    continue;
                }
            }
            let coarse = parents.contains(&tile);
            let part = self.parts.iter().find(|p| p.tile == tile)?;
            if !part.ground.is_empty() {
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
            if index + 1 < queue.len()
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
                        cache: cache.map(Box::new),
                        issue: None,
                        refresh: None,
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
        if fetching
            && complete < tiles.len()
            && source
                .store
                .better_than(&tiles, complete)
                .is_some_and(|r| Some(&r) != rev.as_ref())
        {
            let retry = source.refresh(Instant::now(), false);
            job.view.tiles = tiles;
            let mut saved = job;
            saved.view.net = false;
            let mut f = self.stream(source, saved, current, wanted, preview)?;
            f.refresh = Some(retry);
            return Some(f);
        }
        let ground = Arc::new(ground);
        let cam = job.cam;
        let cache = if previewed || ground.is_empty() {
            None
        } else {
            Cache::new(&ground, &job.tones, &cam, (cam.x, cam.y, 4000. / cam.z))
        };
        let complete = complete == tiles.len();
        Some(Frame {
            ground,
            cache: cache.map(Box::new),
            issue: source.issue,
            refresh: net.then(|| source.refresh(Instant::now(), complete)),
            preview: false,
            complete,
        })
    }
}
