//! VioletOS Missions — Apple App Store-inspired Faceplate Round 5 mission board,
//! editorial mission detail, one-tap Agent launch flow, and zero-account GitHub
//! contributor leaderboard.
mod faceplate;
mod github;
mod icons;
mod model;
mod store;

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

fn initial_missions() -> Vec<model::Mission> {
    // The built-in view only presents real issue records. An older preview
    // could leave an offline cache with unpublished missions and blank URLs.
    let mut cached = store::load_cache().unwrap_or_default();
    cached.retain(|m| m.url == format!("https://github.com/{}/issues/{}", github::REPO, m.number));
    let published = github::parse_issues_json(include_bytes!("../../../../docs/missions.json"))
        .unwrap_or_default();
    for mission in published {
        if let Some(old) = cached.iter_mut().find(|m| m.number == mission.number) {
            if old.updated_at <= mission.updated_at || old.points.is_none() {
                *old = mission;
            }
        } else {
            cached.push(mission);
        }
    }
    model::sort_missions(&mut cached);
    cached
}

struct MissionsApp {
    state: AppState,
    face: Face,
    tx: Sender<FetchMsg>,
    rx: Receiver<FetchMsg>,
    last_refresh: Option<Instant>,
    last_board_refresh: Option<Instant>,
    notice_at: Option<Instant>,
}

impl MissionsApp {
    fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let missions = initial_missions();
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
        github::spawn_fetch(self.tx.clone());
    }

    fn start_board_refresh(&mut self) {
        if self.state.board_loading {
            return;
        }
        self.state.board_loading = true;
        self.last_board_refresh = Some(Instant::now());
        github::spawn_leaderboard_fetch(self.tx.clone());
    }

    fn poll_worker(&mut self) -> bool {
        let mut changed = false;
        while let Ok(msg) = self.rx.try_recv() {
            changed = true;
            match msg {
                FetchMsg::Loaded(Ok(missions)) => {
                    self.state.loading = false;
                    self.state.error = None;
                    self.state.missions = missions;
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

    fn handle_action(&mut self, action: Action) {
        match action {
            Action::Refresh => self.start_refresh(),
            Action::RefreshBoard => self.start_board_refresh(),
            Action::SendToAgent { number, prompt } => {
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
    let mut scr = Screen::open().expect("display");
    let mut cv = scr.canvas();
    let events = violet::events().expect("input");
    let f = Typography::load();
    let old = Fonts::load();

    let mut app = MissionsApp::new();
    let host_scene = apply_host_scene(&mut app);
    if !host_scene {
        app.start_refresh();
        app.start_board_refresh();
    }

    let mut active = true;
    let mut dirty = true;
    println!("missions: ready");

    loop {
        if app.poll_worker() {
            dirty = true;
        }
        let moving = app.face.advance(&app.state);
        if app.face.tick() {
            dirty = true;
        }
        if active && dirty {
            app.face.draw(&mut cv, &f, &old, &app.state);
            scr.show_all(&cv);
            dirty = false;
        }

        let timeout = if active && moving {
            Some(violet::frame::due())
        } else if active {
            app.wait()
        } else {
            None
        };

        let mut next = match timeout {
            Some(wait) => match events.recv_timeout(wait) {
                Ok(e) => Some(e),
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    dirty |= moving;
                    None
                }
                Err(_) => return,
            },
            None => match events.recv() {
                Ok(e) => Some(e),
                Err(_) => return,
            },
        };

        while let Some(e) = next {
            if e.kind == device::LIFECYCLE && e.value == device::FOCUS_LOST {
                app.face.leave();
                active = false;
            } else if e.focus_gained() {
                active = true;
                fp::refresh();
                app.state.started = store::load_started();
                if !host_scene {
                    if app
                        .last_refresh
                        .is_none_or(|at| at.elapsed() > Duration::from_secs(AUTO_REFRESH_SECS))
                    {
                        app.start_refresh();
                    }
                    if app
                        .last_board_refresh
                        .is_none_or(|at| at.elapsed() > Duration::from_secs(AUTO_REFRESH_SECS))
                    {
                        app.start_board_refresh();
                    }
                }
                dirty = true;
            } else if matches!(e.kind, device::TOUCH_DOWN | device::TOUCH_MOVE | device::TOUCH_UP) {
                if active {
                    let (redraw, action) =
                        app.face.touch(e.kind, e.x, e.y, e.t_us, &app.state);
                    dirty |= redraw;
                    if let Some(act) = action {
                        app.handle_action(act);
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
