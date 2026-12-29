//! UI boundary for online Maps. A view is a foreground request. Its
//! source publishes ground first, followed by street names and places.
mod layers;
mod plan;
mod source;
mod worker;

use super::{
    camera::Camera,
    ground::{Ground, Tones},
    tiles::Cache,
    vector::{self, Tile},
    world::Place,
};
pub use layers::Budget;
use std::{
    sync::{mpsc, Arc},
    time::{Duration, Instant},
};
use violet::location::Point;
use worker::{Task, Worker};

#[cfg(test)]
pub const DAM: Point = Point {
    lat: 52.37308,
    lon: 4.89255,
};

// Failures are data. UI wording and tile retry policy are independent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Issue {
    Unavailable,
    SessionLimit,
    Unsupported,
    DetailLimit,
    InvalidData,
    Storage,
    Worker,
}

#[derive(PartialEq, Clone)]
struct View {
    corridor: Option<Camera>,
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
    pub cache: Option<Box<Cache>>,

    issue: Option<Issue>,
    refresh: Option<Instant>,
    pub(super) preview: bool,
    complete: bool,
}
pub enum Update {
    Base(Frame),
    Margin(Arc<Ground>),
    Streets(Ground),
    Pins(Vec<Place>),
}

struct Prediction {
    tiles: Vec<Tile>,
    margin: mpsc::Receiver<Arc<Ground>>,
}

#[derive(Default)]
pub struct Online {
    worker: Option<Worker>,
    view: Option<View>,
    prediction: Option<Prediction>,
    complete: bool,
    refresh: Option<Instant>,
    permission: Option<bool>,
    deferred: Option<Update>,
    pub streets: Ground,
    issue: Option<Issue>,
    pub waiting: bool,
    pub showing: bool,
}
impl Online {
    pub fn missing(&self) -> &'static str {
        match self.issue {
            Some(Issue::SessionLimit) => "Map data limit reached",
            Some(Issue::Unavailable) => "Map service unavailable",
            Some(Issue::Worker) => "Could not load map",
            Some(Issue::Unsupported | Issue::InvalidData) => "Unsupported map data",
            _ if self.permission == Some(false) => "No saved map here",
            _ => "No map available here",
        }
    }

    pub fn cancel(&mut self) {
        if let Some(w) = &mut self.worker {
            w.submit(Task::Clear);
        }
        *self = Self {
            worker: self.worker.take(),
            ..Self::default()
        };
    }
    fn submit(&mut self, job: Job) {
        if self.worker.is_none() {
            self.worker = Worker::start()
        }
        if let Some(w) = &mut self.worker {
            self.waiting = true;
            w.submit(Task::View(job))
        } else {
            self.waiting = false;
            self.refresh = Some(Instant::now() + Duration::from_secs(60));
            self.issue = Some(Issue::Worker);
        }
    }
    pub fn update(
        &mut self,
        origin: Point,
        cam: Camera,
        style: usize,
        reuse: bool,
        corridor: Option<Camera>,
        velocity: Option<(f32, f32)>,
    ) {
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
            corridor,
            origin,
            tiles: key,
            net: self.permission == Some(true),
            style,
        };
        if self.view.as_ref().is_some_and(|prev| {
            prev.origin == view.origin
                && prev.tiles == view.tiles
                && prev.net == view.net
                && prev.style == view.style
                && (corridor.is_none() || prev.corridor == corridor)
        }) && self.refresh.is_none_or(|t| t > Instant::now())
        {
            if !self.waiting && self.complete && view.net && corridor.is_none() {
                self.prefetch(view, cam, velocity);
            }
            return;
        }
        self.prediction = None;
        self.complete = false;
        self.refresh = None;
        self.view = Some(view.clone());
        self.deferred = None;
        self.submit(Job {
            reuse,
            view: View { tiles, ..view },
            cam,
            tones: Tones::drawn(super::sheets::STYLES[style].sheet.as_ref()),
        });
    }
    // Only run after the visible map and annotations have been delivered.
    // A turn or a real view change drops the private margin channel.
    fn prefetch(&mut self, mut view: View, cam: Camera, velocity: Option<(f32, f32)>) {
        let tiles =
            velocity.map_or_else(Vec::new, |v| plan::ahead(view.origin, cam, &view.tiles, v));
        if self.prediction.as_ref().map_or(&[][..], |p| &p.tiles[..]) == tiles {
            return;
        }
        let Some(worker) = &mut self.worker else {
            return;
        };
        if tiles.is_empty() {
            self.prediction = None;
            worker.submit(Task::StopPrefetch);
            return;
        }
        view.tiles.extend(&tiles);
        let (send, margin) = mpsc::sync_channel(1);
        self.prediction = Some(Prediction { tiles, margin });
        let tones = Tones::drawn(super::sheets::STYLES[view.style].sheet.as_ref());
        worker.submit(Task::Prefetch(
            Job {
                reuse: true,
                view,
                cam,
                tones,
            },
            send,
        ));
    }

    pub fn poll(&mut self, budget: Budget) -> Option<Update> {
        if let Some(prediction) = &self.prediction {
            return prediction.margin.try_recv().ok().map(Update::Margin);
        }
        let allow_overlays = budget != Budget::Paused;
        let update = if self.deferred.is_some() {
            if !allow_overlays {
                return None;
            }
            self.deferred.take()?
        } else {
            match self.worker.as_mut()?.poll(budget) {
                Ok(update) => update,
                Err(mpsc::TryRecvError::Empty) => return None,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.waiting = false;
                    self.worker = None;
                    self.refresh = Some(Instant::now() + Duration::from_secs(60));
                    self.issue = Some(Issue::Worker);
                    return None;
                }
            }
        };
        if let Update::Base(f) = &update {
            if !f.preview {
                self.complete = f.complete;
                self.issue = f.issue;
                self.refresh = f.refresh;
            }
        } else if !allow_overlays {
            self.deferred = Some(update);
            return None;
        }
        self.waiting = !matches!(update, Update::Pins(_));
        Some(update)
    }
}
