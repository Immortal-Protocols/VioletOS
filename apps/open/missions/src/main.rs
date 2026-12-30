//! VioletOS Missions — Apple App Store-inspired Faceplate Round 5 mission board,
//! editorial mission detail, one-tap Agent launch flow, and zero-account GitHub
//! contributor leaderboard.
//!
//! In Studio (`fp.form` studio, the phone's own) the same missions, leaderboard and hand-over
//! to the agent are drawn as the Studio design draws Missions (studio.rs).
mod data;
mod faceplate;
mod github;
mod icons;
mod model;
mod pic;
mod store;
mod studio;
mod who;

use faceplate::{Action, AppState, Face};
use github::FetchMsg;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};
use violet::{
    device,
    faceplate::{self as fp, Typography},
    keyboard, Fonts, Screen,
};

const AUTO_REFRESH_SECS: u64 = 60;
const NOTICE_TTL: Duration = Duration::from_secs(3);

// Only the bundled catalog supplies mission descriptions, prompts and points.
// Keep this resource in main.rs for the Mac's ModSource resource rewrite.
fn bundled_missions() -> Vec<model::Mission> {
    let mut missions = github::parse_issues_json(include_bytes!("../../../../docs/missions.json"))
        .unwrap_or_default();
    for mission in &mut missions {
        if mission.closed {
            mission.points = None;
        }
    }
    missions
}

/// Studio is the form: Missions is drawn by studio.rs.
pub(crate) fn studio_on() -> bool {
    fp::look().settings.studio()
}

pub(crate) struct MissionsApp {
    pub(crate) state: AppState,
    face: Face,
    tx: Sender<FetchMsg>,
    rx: Receiver<FetchMsg>,
    has_snapshot: bool,
    last_refresh: Option<Instant>,
    last_board_refresh: Option<Instant>,
    notice_at: Option<Instant>,
}

impl MissionsApp {
    fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let cached = store::load_cache().and_then(|rows| github::cached_missions(rows, bundled_missions()));
        let has_snapshot = cached.is_some();
        let missions = cached.unwrap_or_else(bundled_missions);
        let contributors = store::load_leaderboard_cache().unwrap_or_default();
        let started = store::load_started();
        Self {
            state: AppState {
                missions,
                started,
                loading: false,
                error: None,
                contributors,
                board_loading: false,
                board_error: None,
                notice: None,
            },
            face: Face::new(),
            tx,
            rx,
            has_snapshot,
            last_refresh: None,
            last_board_refresh: None,
            notice_at: None,
        }
    }

    fn start_refresh(&mut self) {
        if self.state.loading {
            return;
        }
        self.state.loading = true;
        self.last_refresh = Some(Instant::now());
        github::spawn_fetch(self.tx.clone(), self.has_snapshot, &self.state.missions);
    }

    fn start_board_refresh(&mut self) {
        if self.state.board_loading {
            return;
        }
        self.state.board_loading = true;
        self.last_board_refresh = Some(Instant::now());
        github::spawn_leaderboard_fetch(self.tx.clone());
    }

    /// How soon a fetch that runs (or a notice) wants looking at again.
    pub(crate) fn worker_wait(&self) -> Option<Duration> {
        let worker = (self.state.loading || self.state.board_loading).then_some(Duration::from_millis(60));
        let notice = self.notice_at.map(|at| NOTICE_TTL.saturating_sub(at.elapsed()));
        [worker, notice].into_iter().flatten().min()
    }

    /// The app is seen again: the look read again, what was taken on, and the missions and the
    /// leaderboard fetched again when they are older than a minute.
    pub(crate) fn seen(&mut self, fetch: bool) {
        fp::refresh();
        self.state.started = store::load_started();
        if fetch {
            if self.last_refresh.is_none_or(|at| at.elapsed() > Duration::from_secs(AUTO_REFRESH_SECS)) {
                self.start_refresh();
            }
            if self.last_board_refresh.is_none_or(|at| at.elapsed() > Duration::from_secs(AUTO_REFRESH_SECS)) {
                self.start_board_refresh();
            }
        }
    }

    pub(crate) fn poll_worker(&mut self) -> bool {
        let mut changed = false;
        while let Ok(msg) = self.rx.try_recv() {
            changed = true;
            match msg {
                FetchMsg::Loaded(Ok(missions)) => {
                    self.state.loading = false;
                    self.state.error = None;
                    self.has_snapshot = true;
                    self.state.missions = missions;
                    self.face.sync(&self.state);
                }
                FetchMsg::Loaded(Err(err)) => {
                    self.state.loading = false;
                    self.state.error = Some(err);
                }
                FetchMsg::Leaderboard(Ok(contributors)) => {
                    self.state.board_loading = false;
                    self.state.board_error = None;
                    self.state.contributors = contributors;
                }
                FetchMsg::Leaderboard(Err(err)) => {
                    self.state.board_loading = false;
                    self.state.board_error = Some(err);
                }
            }
        }
        if let Some(at) = self.notice_at {
            if at.elapsed() >= NOTICE_TTL {
                self.state.notice = None;
                self.notice_at = None;
                changed = true;
            }
        }
        changed
    }

    pub(crate) fn handle_action(&mut self, action: Action) {
        match action {
            Action::Refresh => self.start_refresh(),
            Action::RefreshBoard => self.start_board_refresh(),
            Action::SendToAgent { number, prompt } => {
                if self.state.open_mission(number).is_none() {
                    return;
                }
                self.state.started = store::mark_started(number);
                if let Err(err) = fp::send_to_agent(&prompt) {
                    eprintln!("missions: send_to_agent failed: {err}");
                    self.state.notice = Some("Couldn’t open Agent".into());
                    self.notice_at = Some(Instant::now());
                }
            }
        }
    }

    fn wait(&self) -> Option<Duration> {
        let kb = self.face.wait();
        let worker = (self.state.loading || self.state.board_loading)
            .then_some(Duration::from_millis(60));
        let notice = self
            .notice_at
            .map(|at| NOTICE_TTL.saturating_sub(at.elapsed()));
        [kb, worker, notice].into_iter().flatten().min()
    }
}

#[cfg(target_os = "macos")]
fn apply_host_scene(app: &mut MissionsApp) -> bool {
    let Ok(scene) = std::env::var("MISSIONS_SCENE") else {
        return false;
    };
    app.state = faceplate::sample_state();
    match scene.as_str() {
        "feed" | "feed_light" | "feed_dark" | "done" => {}
        "detail" => {
            app.face.open_detail_immediate(184);
        }
        "launch" => {
            app.face
                .open_launch_immediate(184, "Use subtle haptic tick on minute change", true);
        }
        "board" => {
            app.face.open_board_immediate();
        }
        "profile" => {
            app.face.open_profile_immediate("nskpaun");
        }
        "search" => {
            app.face.open_search_immediate("timer", true);
        }
        "offline" => {
            app.state = AppState {
                error: Some("No network connection. Connect to Wi-Fi and try again.".into()),
                ..AppState::default()
            };
        }
        _ => {}
    }
    true
}

#[cfg(not(target_os = "macos"))]
fn apply_host_scene(_app: &mut MissionsApp) -> bool {
    false
}

fn main() {
    // (white in the light, in the tones of the look that is worn; in the dark every grey for the dark's)
    violet::faceplate::look::dark_by_exchange();
    violet::faceplate::look::by_day();
    let mut scr = Screen::open().expect("display");
    let events = violet::events().expect("input");
    let f = Typography::load();
    let old = Fonts::load();

    let mut app = MissionsApp::new();
    let host_scene = apply_host_scene(&mut app);
    if !host_scene {
        app.start_refresh();
        app.start_board_refresh();
    }
    println!("missions: ready");
    // the form can change while Missions is behind: it is looked at each time it is seen again
    loop {
        let again = if studio_on() {
            studio::run(&mut scr, &events, &f, &mut app, !host_scene)
        } else {
            board(&mut scr, &events, &f, &old, &mut app, host_scene)
        };
        if !again {
            return;
        }
    }
}

/// The Mission Board (Faceplate Round 5) until the events end (false) or Studio is the form
/// when the app is seen again (true).
fn board(scr: &mut Screen, events: &violet::Events, f: &Typography, old: &Fonts, app: &mut MissionsApp, host_scene: bool) -> bool {
    let mut cv = scr.canvas();
    let mut active = true;
    let mut dirty = true;
    // something moved in the last picture, so the next one is another
    let mut moving = false;
    // a picture was said to be due as the loop went to sleep (`due` says "now" once for each)
    let mut said = false;

    loop {
        if app.poll_worker() {
            app.face.forget();
            dirty = true;
        }
        if app.face.tick() {
            dirty = true;
        }
        // a picture is drawn when one is due, on the panel's grid, however many touches came since the last
        let (wants, said_so) = (active && (dirty || moving), std::mem::take(&mut said));
        let early = if wants && !said_so { violet::frame::due() } else { Duration::ZERO };
        let mut more = false;
        if wants && early.is_zero() {
            moving = app.face.advance(&app.state, violet::frame::time());
            app.face.draw(&mut cv, f, old, &app.state);
            scr.show_all(&cv);
            dirty = false;
        } else if active && !wants {
            // (what is under the pane on top is drawn ahead, a part a turn, while nothing moves)
            more = app.face.ahead(f, old, &app.state);
        }

        let timeout = if !active {
            None
        } else if !early.is_zero() {
            Some(early)
        } else if dirty || moving {
            let due = violet::frame::due();
            said = due.is_zero();
            Some(due)
        } else if more {
            Some(Duration::ZERO)
        } else {
            app.wait()
        };

        let mut next = match timeout {
            Some(wait) => match events.recv_timeout(wait) {
                Ok(e) => Some(e),
                Err(mpsc::RecvTimeoutError::Timeout) => None,
                Err(_) => return false,
            },
            None => match events.recv() {
                Ok(e) => Some(e),
                Err(_) => return false,
            },
        };

        while let Some(e) = next {
            if e.kind == device::LIFECYCLE && e.value == device::FOCUS_LOST {
                app.face.leave();
                active = false;
            } else if e.focus_gained() {
                active = true;
                app.seen(!host_scene);
                if studio_on() {
                    return true;
                }
                app.face.forget();
                dirty = true;
            } else if matches!(e.kind, device::TOUCH_DOWN | device::TOUCH_MOVE | device::TOUCH_UP) {
                if active {
                    let (redraw, action) =
                        app.face.touch(e.kind, e.x, e.y, e.t_us, &app.state);
                    dirty |= redraw;
                    if let Some(act) = action {
                        app.handle_action(act);
                        app.face.forget();
                        dirty = true;
                    }
                }
            } else if let Some(key) = keyboard::from_event(&e) {
                if active && app.face.typing() && app.face.input(key) {
                    dirty = true;
                }
            }
            next = events.try_recv().ok();
        }
    }
}
