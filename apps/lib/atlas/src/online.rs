//! Foreground fallback for a view outside the installed maps. Only the
//! current view survives a pan. No provider data is written to storage.
use super::{
    camera::Camera,
    ground::Ground,
    vector::{self, Tile},
};
use std::{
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

fn fetch(url: &str, limit: usize) -> Option<Vec<u8>> {
    let r = http::request_with_limit(
        "GET",
        url,
        &[("User-Agent", "VioletOS-Maps/1.0")],
        &[],
        limit,
    )
    .ok()?;
    (r.status == 200).then_some(r.body)
}

#[derive(Default)]
struct Source {
    revision: Option<String>,
    used: usize,
    pieces: Vec<(Tile, Arc<Ground>)>,
}

impl Source {
    fn load(
        &mut self,
        origin: Point,
        tiles: &[Tile],
        active: impl Fn() -> bool,
        mut get: impl FnMut(&str, usize) -> Option<Vec<u8>>,
    ) -> Option<Ground> {
        let used = &mut self.used;
        let mut read = |url: &str, max: usize| {
            let limit = max.min(SESSION.saturating_sub(*used));
            if limit == 0 || !active() {
                return None;
            }
            let bytes = get(url, limit);
            *used += bytes.as_ref().map_or(limit, |v| v.len().min(limit));
            bytes.filter(|v| v.len() <= limit)
        };
        if self.revision.is_none() {
            self.revision = revision(&read(BASE, 128 << 10)?);
        }
        let rev = self.revision.as_ref()?;
        self.pieces.retain(|(tile, _)| tiles.contains(tile));
        let mut ground = Ground::default();
        for &tile in tiles {
            let piece = if let Some((_, piece)) = self.pieces.iter().find(|(t, _)| *t == tile) {
                piece.clone()
            } else {
                let Tile(z, x, y) = tile;
                let bytes = read(&format!("{BASE}/{rev}/{z}/{x}/{y}.pbf"), BODY)?;
                let scene = vector::decode(tile, &bytes)?;
                let piece = Arc::new(Ground::of(&scene, origin));
                self.pieces.push((tile, piece.clone()));
                piece
            };
            ground.parts.push((tile.bounds(origin), piece));
        }
        (!ground.parts.is_empty()).then_some(ground)
    }
}

struct Pending {
    active: Option<Arc<()>>,
    reply: mpsc::Receiver<(Source, Option<Ground>)>,
}

#[derive(Default)]
pub struct Online {
    source: Source,
    view: Vec<Tile>,
    pending: Option<Pending>,
    pub status: &'static str,
    retry: Option<Instant>,
}

impl Online {
    /// Retire the worker without blocking on its current GET. Reuse its
    /// byte count and geometry if the user later opts back in.
    pub fn pause(&mut self) {
        if let Some(job) = &mut self.pending {
            job.active = None;
        }
        self.view.clear();
        self.retry = None;
        self.status = "";
    }

    pub fn wake(&self) -> Option<Instant> {
        if self.pending.is_some() {
            Some(Instant::now() + Duration::from_millis(50))
        } else {
            self.retry
        }
    }

    /// One worker at a time. If the camera moved, ignore its old view but
    /// retain any overlapping geometry. Dropping Maps stops further requests.
    pub fn update(&mut self, origin: Point, cam: Camera, now: Instant) -> Option<Ground> {
        if self.retry.is_some_and(|at| now < at) {
            return None;
        }
        self.retry = None;
        let mut tiles = vector::visible(origin, cam);
        tiles.sort();
        if let Some(job) = &mut self.pending {
            if tiles != self.view {
                job.active = None;
            }
            let current = job.active.is_some();
            let result = match job.reply.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return None,
                Err(mpsc::TryRecvError::Disconnected) => None,
                Ok((source, data)) => {
                    self.source = source;
                    data
                }
            };
            self.pending = None;
            if !current {
                self.view.clear();
            } else if tiles == self.view {
                if result.is_some() {
                    self.status = "";
                } else if self.source.used >= SESSION {
                    self.status = "Map data limit reached";
                } else {
                    self.status = "Online map unavailable";
                    self.retry = Some(now + Duration::from_secs(30));
                    self.view.clear();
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
        if tiles == self.view {
            return None;
        }
        match violet::sys("consent net").trim() {
            "allow" => {}
            "pending" => {
                self.status = "Waiting for network permission";
                self.retry = Some(now + Duration::from_millis(250));
                return None;
            }
            _ => {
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
        get: impl FnMut(&str, usize) -> Option<Vec<u8>> + Send + 'static,
    ) {
        let (send, reply) = mpsc::channel();
        let active = Arc::new(());
        let client = Arc::downgrade(&active);
        self.view = tiles.clone();
        let mut source = std::mem::take(&mut self.source);
        if std::thread::Builder::new()
            .name("online maps".into())
            .spawn(move || {
                let data = source.load(origin, &tiles, || client.strong_count() > 0, get);
                let _ = send.send((source, data));
            })
            .is_ok()
        {
            self.pending = Some(Pending {
                active: Some(active),
                reply,
            });
            self.status = "Loading from OpenFreeMap…";
        } else {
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
    fn going_offline_during_metadata_prevents_the_next_get() {
        let mut online = Online::default();
        let (began, started) = mpsc::channel();
        let (finish, ready) = mpsc::channel();
        let timeout = Duration::from_secs(5);
        online.start(
            DAM,
            vec![Tile(14, 8414, 5384)],
            Instant::now(),
            move |url, _| {
                assert_eq!(url, BASE);
                began.send(()).unwrap();
                ready.recv_timeout(timeout).unwrap();
                Some(META.to_vec())
            },
        );
        started.recv_timeout(timeout).unwrap();
        online.pause();
        finish.send(()).unwrap();
        let job = online.pending.take().unwrap();
        assert!(job.active.is_none());
        let (source, data) = job.reply.recv_timeout(timeout).unwrap();
        assert!(data.is_none());
        assert_eq!(source.used, META.len(), "a cancelled GET costs no data");
        assert!(online.view.is_empty() && online.wake().is_none());
    }

    #[test]
    fn reuse_overlap_and_stop_at_the_session_limit() {
        let mut source = Source::default();
        let tile = Tile(14, 8414, 5384);
        let mut requests = Vec::new();
        let mut get = |url: &str, _: usize| {
            requests.push(url.to_string());
            Some(if url == BASE { META.to_vec() } else { vec![] })
        };
        source.load(DAM, &[tile], || true, &mut get).unwrap();
        source
            .load(DAM, &[tile, Tile(14, 8415, 5384)], || true, &mut get)
            .unwrap();
        assert_eq!(requests.len(), 3);
        assert_eq!(requests[1], format!("{BASE}/edition_1/14/8414/5384.pbf"));
        source.used = SESSION;
        assert!(source
            .load(DAM, &[Tile(14, 8415, 5385)], || true, |_, _| panic!())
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
                |url, _| {
                    if url == BASE {
                        return Some(META.to_vec());
                    }
                    std::fs::read(root.join(url.split("/14/").nth(1)?.replace('/', "-"))).ok()
                },
            )
            .unwrap();
        assert_eq!(ground.parts.len(), 6);
        assert!(ground.parts.iter().all(|(_, part)| !part.roads.is_empty()));
    }
}
