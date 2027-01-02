//! Foreground fallback for a view outside the installed maps. Only the
//! current view survives a pan. No provider data is written to storage.
mod downloads;
use super::{
    camera::Camera,
    consent::{network, Network},
    ground::Ground,
    vector::{self, Tile},
};
use downloads::{Downloads, Interest};
use std::{
    io,
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};
use violet::{http, location::Point};

const BASE: &str = "https://tiles.openfreemap.org/planet";
const BODY: usize = 2 << 20;
const SESSION: usize = 32 << 20;

fn revision(data: &[u8]) -> Option<String> {
    let doc: serde_json::Value = serde_json::from_slice(data).ok()?;
    if doc["maxzoom"] != 14 || doc["minzoom"] != 0 {
        return None;
    }
    // Never follow a host or path supplied by metadata.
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

fn fetch(url: &str, limit: usize, token: &http::Transfer) -> io::Result<Vec<u8>> {
    let r = http::get_cancellable(url, &[("User-Agent", "VioletOS-Maps/1.0")], limit, token)?;
    if r.status != 200 {
        return Err(io::Error::other("map request failed"));
    }
    Ok(r.body)
}

#[derive(Default)]
struct Source {
    revision: Option<String>,
    used: usize,
    downloads: Option<Downloads>,
    pieces: Vec<(Tile, Arc<Ground>)>,
}

impl Source {
    fn load(
        &mut self,
        origin: Point,
        tiles: &[Tile],
        active: impl Fn() -> bool,
        interest: &Interest,
        metadata: &http::Transfer,
        get: impl Fn(&str, usize, &http::Transfer) -> io::Result<Vec<u8>> + Send + Sync + 'static,
    ) -> Option<Ground> {
        if self.revision.is_none() {
            let limit = (128 << 10).min(SESSION - self.used);
            if limit == 0 || !active() {
                return None;
            }
            let bytes = get(BASE, limit, metadata).ok();
            self.used += bytes.as_ref().map_or(limit, |v| v.len().min(limit));
            self.revision = revision(&bytes.filter(|b| b.len() <= limit)?);
        }
        if !active() {
            return None;
        }
        let rev = self.revision.as_deref()?;
        self.pieces.retain(|(tile, _)| tiles.contains(tile));
        // Keep vector::visible's centre-first order among the misses. Never
        // put a retained piece back on the wire, even after a direction change.
        let mut missing: Vec<_> = tiles
            .iter()
            .copied()
            .filter(|t| !self.pieces.iter().any(|(p, _)| p == t))
            .collect();
        if !missing.is_empty() && self.downloads.is_none() {
            self.downloads = Downloads::start(interest.clone(), rev, get);
        }
        while !missing.is_empty() {
            let (tile, bytes) = self
                .downloads
                .as_mut()?
                .next(&missing, &mut self.used, &active)?;
            let scene = vector::decode(tile, &bytes)?;
            self.pieces
                .push((tile, Arc::new(Ground::of(&scene, origin))));
            missing.retain(|t| *t != tile);
        }

        // Match the original draw order regardless of network completion order.
        self.pieces.sort_by_key(|(tile, _)| *tile);
        let mut ground = Ground::default();
        for (tile, piece) in &self.pieces {
            ground.parts.push((tile.bounds(origin), piece.clone()));
        }
        (!ground.parts.is_empty()).then_some(ground)
    }
}

struct Pending {
    metadata: http::Transfer,
    active: Option<Arc<()>>,
    reply: mpsc::Receiver<(Source, Option<Ground>)>,
}

#[derive(Default)]
pub struct Online {
    interest: Interest,
    source: Source,
    view: Vec<Tile>,
    pending: Option<Pending>,
    pub status: &'static str,
    retry: Option<Instant>,
}

impl Drop for Online {
    fn drop(&mut self) {
        if let Some(job) = &mut self.pending {
            job.active = None;
            job.metadata.cancel();
        }
        self.interest.retain(&[]);
    }
}

impl Online {
    // During a gesture only cancel work. Starting a new view still requires
    // a settled camera, a local coverage miss and permission.
    pub fn moving(&mut self, origin: Point, cam: Camera) {
        if self.pending.is_some() {
            self.retarget(&vector::visible(origin, cam));
        }
    }

    fn retarget(&mut self, tiles: &[Tile]) {
        let changed = !self.same_view(tiles);
        if let Some(job) = &mut self.pending {
            if job.active.is_none() || changed {
                job.active = None;
                self.interest.retain(tiles);
            }
        }
    }

    fn same_view(&self, tiles: &[Tile]) -> bool {
        tiles.len() == self.view.len() && tiles.iter().all(|t| self.view.contains(t))
    }

    pub fn wake(&self) -> Option<Instant> {
        if self.pending.is_some() {
            Some(Instant::now() + Duration::from_millis(50))
        } else {
            self.retry
        }
    }

    /// One decoder owns the source. It can reuse in-flight tiles after a pan,
    /// but only the current view can publish a complete ground.
    pub fn update(&mut self, origin: Point, cam: Camera, now: Instant) -> Option<Ground> {
        if self.retry.is_some_and(|at| now < at) {
            return None;
        }
        self.retry = None;
        let tiles = vector::visible(origin, cam);
        self.retarget(&tiles);
        if let Some(job) = &mut self.pending {
            let current = job.active.is_some();
            let result = match job.reply.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return None,
                Err(mpsc::TryRecvError::Disconnected) => {
                    // A lost worker cannot return its session accounting.
                    self.source.used = SESSION;
                    None
                }
                Ok((source, data)) => {
                    self.source = source;
                    data
                }
            };
            self.pending = None;
            if !current {
                self.view.clear();
            } else {
                if result.is_some() {
                    self.status = "";
                } else if self.source.used >= SESSION {
                    self.status = "Map data limit reached";
                } else {
                    self.interest.retain(&[]);
                    let rejected = self
                        .source
                        .downloads
                        .as_ref()
                        .and_then(|d| d.rejected_limit(&tiles));
                    self.status = match rejected {
                        Some(limit) if limit < BODY => "Map data limit reached",
                        Some(_) => "Online map unavailable",
                        None => {
                            self.retry = Some(now + Duration::from_secs(30));
                            self.view.clear();
                            "Online map unavailable"
                        }
                    };
                }
                return result;
            }
        }
        if tiles.is_empty() {
            self.status = "Outside online map coverage";
            self.view.clear();
            return None;
        }
        if self.source.used >= SESSION {
            self.status = "Map data limit reached";
            return None;
        }
        if self.same_view(&tiles) {
            return None;
        }
        match network() {
            Network::Allowed => {}
            Network::Pending => {
                self.interest.retain(&[]);
                self.status = "Waiting for network permission";
                self.retry = Some(now + Duration::from_millis(250));
                return None;
            }
            Network::Denied => {
                self.interest.retain(&[]);
                self.status = "Network access is off";
                self.view = tiles;
                return None;
            }
        }
        self.start(origin, tiles, now, fetch);
        None
    }

    fn start(
        &mut self,
        origin: Point,
        tiles: Vec<Tile>,
        now: Instant,
        get: impl Fn(&str, usize, &http::Transfer) -> io::Result<Vec<u8>> + Send + Sync + 'static,
    ) {
        let (send, reply) = mpsc::channel();
        let active = Arc::new(());
        let client = Arc::downgrade(&active);
        let metadata = http::Transfer::default();
        let token = metadata.clone();
        let interest = self.interest.clone();
        self.view = tiles.clone();
        let mut source = std::mem::take(&mut self.source);
        // If the thread cannot start, the closure (and its pool) is dropped.
        // Keep the byte accounting, including outstanding reservations.
        self.source.used = source.used + source.downloads.as_ref().map_or(0, Downloads::reserved);
        if std::thread::Builder::new()
            .name("online maps".into())
            .spawn(move || {
                let data = source.load(
                    origin,
                    &tiles,
                    || client.strong_count() > 0,
                    &interest,
                    &token,
                    get,
                );
                let _ = send.send((source, data));
            })
            .is_ok()
        {
            self.pending = Some(Pending {
                metadata,
                active: Some(active),
                reply,
            });
            self.status = "Loading from OpenFreeMap…";
        } else {
            self.interest.retain(&[]);
            self.interest = Interest::default();
            self.status = "Online map unavailable";
            self.view.clear();
            self.retry = Some(now + Duration::from_secs(30));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const META: &[u8] = br#"{"minzoom":0,"maxzoom":14,"tiles":["https://tiles.openfreemap.org/planet/edition_1/{z}/{x}/{y}.pbf"]}"#;
    const DAM: Point = Point {
        lat: 52.37308,
        lon: 4.89255,
    };

    #[test]
    fn only_a_version_under_the_provider_root_is_accepted() {
        let json = std::str::from_utf8(META).unwrap();
        assert_eq!(revision(META).as_deref(), Some("edition_1"));
        for bad in ["../other", "x/y", "x?y", ""] {
            assert!(revision(json.replace("edition_1", bad).as_bytes()).is_none());
        }
        assert!(revision(json.replace("tiles.", "other.").as_bytes()).is_none());
    }

    #[test]
    fn leaving_maps_during_metadata_prevents_the_next_get() {
        let mut online = Online::default();
        let (send, requests) = mpsc::channel();
        let (finish, ready) = mpsc::channel();
        let ready = std::sync::Mutex::new(ready);
        let timeout = Duration::from_secs(5);
        online.start(
            DAM,
            vec![Tile(14, 8414, 5384)],
            Instant::now(),
            move |url, _, _| {
                send.send(url.to_owned()).unwrap();
                ready.lock().unwrap().recv_timeout(timeout).unwrap();
                Ok(META.to_vec())
            },
        );
        assert_eq!(requests.recv_timeout(timeout).unwrap(), BASE);
        drop(online);
        finish.send(()).unwrap();
        assert_eq!(
            requests.recv_timeout(timeout),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
    }

    #[test]
    fn reordering_the_same_view_keeps_work_and_leaving_cancels_it() {
        let mut online = Online::default();
        let (send, started) = mpsc::channel();
        let (finish, ready) = mpsc::channel();
        let ready = std::sync::Mutex::new(ready);
        let timeout = Duration::from_secs(3);
        let a = Tile(14, 8414, 5384);
        let b = Tile(14, 8415, 5384);
        online.start(DAM, vec![a, b], Instant::now(), move |url, _, token| {
            if url == BASE {
                return Ok(META.to_vec());
            }
            send.send(token.clone()).unwrap();
            ready.lock().unwrap().recv_timeout(timeout).unwrap();
            Err(io::ErrorKind::Interrupted.into())
        });
        let first = started.recv_timeout(timeout).unwrap();
        let second = started.recv_timeout(timeout).unwrap();
        online.retarget(&[b, a]);
        assert!(online.pending.as_ref().unwrap().active.is_some());
        assert!(!first.cancelled() && !second.cancelled());
        drop(online);
        assert!(first.cancelled() && second.cancelled());
        finish.send(()).unwrap();
        finish.send(()).unwrap();
    }

    #[test]
    fn only_temporary_failures_schedule_another_attempt() {
        use io::ErrorKind::{FileTooLarge, TimedOut};
        let cam = Camera {
            x: 0.,
            y: 0.,
            z: 0.24,
        };
        // The sixth trip east in the Amsterdam replay had 234,979 bytes left.
        let unavailable = "Online map unavailable";
        for (remaining, error, status, retry) in [
            (234_979, FileTooLarge, "Map data limit reached", false),
            (SESSION, FileTooLarge, unavailable, false),
            (234_979, TimedOut, unavailable, true),
        ] {
            let mut online = Online::default();
            online.source.revision = Some("v1".into());
            online.source.used = SESSION - remaining;
            let now = Instant::now();
            online.start(DAM, vector::visible(DAM, cam), now, move |_, limit, _| {
                assert_eq!(limit, remaining.min(BODY));
                Err(error.into())
            });
            while online.pending.is_some() {
                assert!(now.elapsed() < Duration::from_secs(3));
                online.update(DAM, cam, now);
                std::thread::yield_now();
            }
            assert_eq!(online.status, status);
            assert_eq!(online.source.used, SESSION - remaining);
            assert_eq!(
                online.wake(),
                retry.then_some(now + Duration::from_secs(30))
            );
        }
    }

    #[test]
    fn reuse_overlap_and_stop_at_the_session_limit() {
        let mut source = Source::default();
        let tile = Tile(14, 8414, 5384);
        let interest = Interest::default();
        let token = http::Transfer::default();
        let (send, requests) = mpsc::channel();
        let get = move |url: &str, _: usize, _: &http::Transfer| {
            send.send(url.to_string()).unwrap();
            Ok(if url == BASE { META.to_vec() } else { vec![] })
        };
        source
            .load(DAM, &[tile], || true, &interest, &token, get.clone())
            .unwrap();
        source
            .load(
                DAM,
                &[tile, Tile(14, 8415, 5384)],
                || true,
                &interest,
                &token,
                get,
            )
            .unwrap();
        let requests: Vec<_> = requests.try_iter().collect();
        assert_eq!(requests.len(), 3);
        assert_eq!(requests[1], format!("{BASE}/edition_1/14/8414/5384.pbf"));
        source.used = SESSION;
        assert!(source
            .load(
                DAM,
                &[Tile(14, 8415, 5385)],
                || true,
                &interest,
                &token,
                |_, _, _| panic!()
            )
            .is_none());
    }

    #[test]
    #[ignore = "requires six local Amsterdam PBFs in ATLAS_SAMPLE"]
    fn dam_sample() {
        let root = std::path::PathBuf::from(std::env::var_os("ATLAS_SAMPLE").unwrap());
        let mut source = Source::default();
        let tiles: Vec<_> = (8414..=8415)
            .flat_map(|x| (5383..=5385).map(move |y| Tile(14, x, y)))
            .collect();
        let ground = source
            .load(
                DAM,
                &tiles,
                || true,
                &Interest::default(),
                &http::Transfer::default(),
                move |url, _, _| {
                    if url == BASE {
                        return Ok(META.to_vec());
                    }
                    std::fs::read(root.join(url.split_once("/14/").unwrap().1.replace('/', "-")))
                },
            )
            .unwrap();
        assert_eq!(ground.parts.len(), 6);
        assert!(ground.parts.iter().all(|(_, part)| !part.roads.is_empty()));
    }
}
