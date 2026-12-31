//! The screens and the event loop.
//!
//! - **Setup** asks once who the workouts are for (four short pages of chips).
//! - **Today** asks what today should be (focus, minutes, energy) and hands it
//!   to Violet with one key; recent sessions stand under it.
//! - **Planning** shows Violet's ring and her live status words while the Mac
//!   plans; when she cannot be reached the phone plans from its library and
//!   says so plainly.
//! - **Plan** shows the workout, lets it be made easier or harder or an
//!   exercise swapped, and prepares the coach's voice meanwhile.
//! - **Live** coaches the workout: the exercise large, a countdown ring for
//!   timed work and rest, reps and load steppers, and one huge Done key.
//! - **Summary** says what was done, the new bests and Violet's few words.
//!
//! The loop sleeps until the next thing that matters: a touch, the session's
//! next due moment (`Session::next_due_ms`), four times a second while a
//! countdown is seen, or every frame while something moves. Only what changed
//! is drawn again. Violet drives it by voice through app_api; headphone
//! play/pause finishes a set when the profile allows it.
mod draw;
mod layout;
mod scenes;
mod screens;
mod words;

use crate::audio::{Cmd, Engine};
use crate::history::{self, Best, Totals};
use crate::model::{self, Effort, Plan, Profile, SessionLog, Work};
use crate::session::{Event, Phase, Session, View};
use crate::voice::{self, Progress};
use crate::{coach, library, planner, store};
use layout::{Group, Hit, Scroll, Toggle};
use std::fs::File;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use violet::faceplate::{self as fp, look, touch::Touch, Typography};
use violet::{device, top, Canvas, Rect, Screen as Glass};

/// What Violet may ask of Trainer by voice.
const METHODS: [&str; 8] = ["status", "done", "skip", "pause", "resume", "rest", "plan", "end"];
/// A countdown is drawn again this often while it is seen; the workout's clock every second.
const RING_EVERY: Duration = Duration::from_millis(250);
const CLOCK_EVERY: Duration = Duration::from_secs(1);
/// The wake lock lapses after ten minutes; it is taken again before that.
const WAKE_EVERY: Duration = Duration::from_secs(300);
/// Voice and debrief answers are looked for this often while they are awaited.
const POLL: Duration = Duration::from_millis(250);
/// The minutes a session can be asked for.
pub(crate) const LENGTHS: [u16; 5] = [15, 20, 30, 45, 60];
/// A plan made this recently is today's plan.
const TODAY_MS: u64 = 16 * 3600 * 1000;
/// The coach's clips kept on the phone, at most.
const VOICE_BYTES: u64 = 8 << 20;
/// A finger that goes this far is moving the page, not pressing a key.
const DRAG: f32 = 10.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Screen {
    Setup,
    Today,
    Settings,
    Planning,
    Plan,
    Live,
    Summary,
}

impl Screen {
    fn word(self) -> &'static str {
        match self {
            Screen::Setup => "setup",
            Screen::Today => "today",
            Screen::Settings => "settings",
            Screen::Planning => "planning",
            Screen::Plan => "plan",
            Screen::Live => "live",
            Screen::Summary => "summary",
        }
    }
}

/// What the planning thread says.
enum PlanMsg {
    Status(String),
    /// The schema's JSON and the model's name, or the error code.
    Answer(Result<(serde_json::Value, String), String>),
}

pub(crate) struct Planning {
    rx: Receiver<PlanMsg>,
    status: String,
    /// Closes the question's connection, which cancels it on the Agent.
    cancel: violet::agent::Cancel,
}

impl Drop for Planning {
    /// Planning dropped (Cancel, or answered) lets go of the question.
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// How long planning waits for a cancelled voice batch to leave the
/// connection, and before asking again after `busy`.
const QUIET_WAIT: Duration = Duration::from_secs(2);
const BUSY_WAIT: Duration = Duration::from_millis(1500);

/// How far the coach's voice is.
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum Voice {
    Off,
    Preparing { have: usize, want: usize },
    Ready,
    Unavailable(String),
}

/// What drives the Live screen: a real session, or a still picture of one (previews).
pub(crate) enum Feed {
    Session(Box<Session>),
    Still(Box<View>),
}

pub(crate) struct Live {
    feed: Feed,
    /// What the steppers say for the current set, and the step they were set for.
    reps: u16,
    load: Option<f32>,
    for_step: Option<usize>,
    /// The exercise whose effort is asked for now.
    rating: Option<String>,
    turn: u32,
}

impl Live {
    fn view(&self, now: u64) -> View {
        match &self.feed {
            Feed::Session(s) => s.view(now),
            Feed::Still(v) => (**v).clone(),
        }
    }
    fn session(&mut self) -> Option<&mut Session> {
        match &mut self.feed {
            Feed::Session(s) => Some(s),
            Feed::Still(_) => None,
        }
    }
    /// The work of the current step, when there is one.
    fn work(&self, now: u64) -> Option<Work> {
        match &self.feed {
            Feed::Session(s) => s.view(now).step.and_then(|i| s.steps.get(i)).map(|st| st.work),
            Feed::Still(v) => match v.phase {
                Phase::Work { until_ms: None } => Some(Work::Reps { min: self.reps, max: self.reps }),
                _ => None,
            },
        }
    }
    /// A new step: the steppers start from its target.
    fn sync(&mut self, now: u64) {
        let Feed::Session(s) = &self.feed else { return };
        let step = s.view(now).step;
        if step == self.for_step {
            return;
        }
        self.for_step = step;
        if let Some(st) = step.and_then(|i| s.steps.get(i)) {
            self.reps = words::top_reps(&st.work).unwrap_or(0);
            self.load = st.load;
        }
    }
}

pub(crate) struct Summary {
    log: SessionLog,
    totals: Totals,
    bests: Vec<Best>,
    debrief: Option<String>,
    asking: Option<Receiver<Option<String>>>,
    /// Written to history already.
    kept: bool,
}

/// The swap sheet: the exercise and what could stand in for it.
pub(crate) struct Swap {
    block: usize,
    exercise: usize,
    name: String,
    options: Vec<(&'static str, String, String)>,
}

/// A finger on the glass: where it came down, on what, and whether it moves the page.
struct Finger {
    x: f32,
    y: f32,
    hit: Option<Hit>,
    drags: bool,
}

pub(crate) struct App {
    screen: Screen,
    profile: Profile,
    /// The profile being set up or edited, and its page.
    draft: Profile,
    setup_page: usize,
    editing: bool,
    history: Vec<SessionLog>,
    week: usize,
    ask: model::Ask,
    plan: Option<Plan>,
    /// Where the plan came from, in a sentence.
    note: String,
    voice: Voice,
    voice_rx: Option<voice::Fetch>,
    /// Trainer's share of the Agent, between the voice and the questions.
    lane: Arc<voice::Lane>,
    planning: Option<Planning>,
    live: Option<Live>,
    summary: Option<Summary>,
    swap: Option<Swap>,
    /// The phone's city, for local dates.
    city: usize,
    /// A still clock (previews, tests); None: the real ones.
    still: Option<u64>,
    /// The steady clock's start: what drives the workout (`now`), so a step
    /// of the wall clock (SNTP) never moves a countdown.
    began: Instant,
    /// A preview: what is shown is made up and nothing is kept.
    preview: bool,
    engine: Option<Engine>,
    cache: Option<voice::Cache>,
    /// The stream that hears the headphone buttons.
    remote: Option<File>,
    woke: Option<Instant>,
    /// A timer is shown at the top edge while Trainer is behind (for this step and phase).
    timer: Option<(Option<usize>, u8)>,
    in_front: bool,
    scroll: Scroll,
    touch: Touch<Hit>,
    finger: Option<Finger>,
    seed: u64,
    damage: Rect,
    ring_at: Instant,
}

fn wall_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Where the steady clock starts: far enough from 0 that a restored
/// workout's stamps from before this start (Session::restore_at) stay positive.
const STEADY_BASE: u64 = 1 << 42;

fn nothing() -> Rect {
    Rect::new(0, 0, 0, 0)
}

fn everything() -> Rect {
    Rect::new(0, 0, violet::W as i32, violet::H as i32)
}

/// A place in points as the device pixels to draw again, a little wider for the give of a key.
fn area([x, y, w, h]: [f32; 4]) -> Rect {
    fp::bounds(x - 4.0, y - 4.0, w + 8.0, h + 8.0)
}

impl App {
    fn new(profile: Option<Profile>, history: Vec<SessionLog>, week: usize, now: u64) -> App {
        let first = profile.is_none();
        let profile = profile.unwrap_or_default();
        let city = violet::sys("get time.city").trim().parse().unwrap_or(0);
        App {
            screen: if first { Screen::Setup } else { Screen::Today },
            draft: profile.clone(),
            ask: model::Ask { minutes: profile.minutes, ..model::Ask::default() },
            week,
            profile,
            setup_page: 0,
            editing: false,
            history,
            plan: None,
            note: String::new(),
            voice: Voice::Off,
            voice_rx: None,
            lane: Arc::default(),
            planning: None,
            live: None,
            summary: None,
            swap: None,
            city,
            still: None,
            began: Instant::now(),
            preview: false,
            engine: None,
            cache: None,
            remote: None,
            woke: None,
            timer: None,
            in_front: true,
            scroll: Scroll::default(),
            touch: Touch::default(),
            finger: None,
            seed: now,
            damage: everything(),
            ring_at: Instant::now(),
        }
    }

    /// The app as it was left: the profile, history, today's plan, and a workout in progress.
    fn load() -> App {
        let wall = wall_ms();
        let history = store::load_history();
        let week = history::this_week(&history, wall);
        let mut app = App::new(store::load_profile(), history, week, wall);
        let now = app.now();
        if let Some(plan) = store::load_plan().filter(|p| wall.saturating_sub(p.created_ms) < TODAY_MS) {
            app.ask = plan.ask.clone();
            app.plan = Some(plan);
        }
        // One fetch: the workout's lines when one is resumed, else today's plan's.
        let live = store::load_live();
        if let Some(plan) = live.as_ref().map(|(p, _)| p).or(app.plan.as_ref()).cloned() {
            app.prepare_voice(&plan);
        }
        if let Some((plan, snapshot)) = live {
            match Session::restore_at(plan, &snapshot, now, wall) {
                Some(s) if s.finished() => app.finish(s, now),
                Some(s) => app.begin(s, Vec::new(), now),
                None => store::save_live(None),
            }
        }
        app
    }

    /// The workout's clock: steady, ms since the app started (plus `STEADY_BASE`).
    fn now(&self) -> u64 {
        self.still.unwrap_or_else(|| STEADY_BASE + self.began.elapsed().as_millis() as u64)
    }

    /// The wall clock, for stamps, dates and plans' ages.
    fn wall(&self) -> u64 {
        self.still.unwrap_or_else(wall_ms)
    }

    /// The ring's clock, seconds.
    fn t(&self) -> f64 {
        if self.still.is_some() {
            1.0
        } else {
            fp::ring::clock()
        }
    }

    fn go(&mut self, screen: Screen) {
        self.screen = screen;
        self.swap = None;
        self.scroll.reset();
        self.touch.rest();
        self.finger = None;
        self.damage = everything();
    }

    fn redraw(&mut self) {
        self.damage = everything();
    }

    // ---------------------------------------------------------------- planning

    /// Ask Violet for today's plan; `change` says what to change about `previous`.
    fn plan_now(&mut self, change: &str, previous: Option<&Plan>) {
        let now = self.wall();
        self.ask.change = change.into();
        let req = match previous {
            Some(p) => planner::revise(&self.profile, &self.ask, &self.history, p, now),
            None => planner::request(&self.profile, &self.ask, &self.history, now),
        };
        // The voice for the plan being replaced stops, and none starts while Violet plans.
        self.voice_rx = None;
        let asking = self.lane.ask();
        let lane = self.lane.clone();
        let cancel = violet::agent::Cancel::new();
        let stop = cancel.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _asking = asking;
            lane.wait_quiet(QUIET_WAIT);
            let ask = violet::agent::Ask::new(&req.prompt).system(&req.system).schema(&req.schema).max_tokens(req.max_tokens);
            let status = tx.clone();
            let answer = voice::ask_retrying(
                || {
                    ask.send_cancellable(
                        |words| {
                            let _ = status.send(PlanMsg::Status(words.to_string()));
                        },
                        &stop,
                    )
                },
                BUSY_WAIT,
                &stop,
            );
            let answer = answer.map_err(|e| e.code).and_then(|a| {
                let json = a.json.as_ref().map(words::to_serde).or_else(|| serde_json::from_str(&a.text).ok());
                json.map(|j| (j, a.model)).ok_or_else(|| "invalid".to_string())
            });
            let _ = tx.send(PlanMsg::Answer(answer));
        });
        self.planning = Some(Planning { rx, status: "Asking Violet".into(), cancel });
        self.go(Screen::Planning);
    }

    /// What the planning thread said since the last look.
    fn planning_news(&mut self) {
        let Some(p) = self.planning.as_mut() else { return };
        let mut answer = None;
        loop {
            match p.rx.try_recv() {
                Ok(PlanMsg::Status(s)) if !s.trim().is_empty() => {
                    p.status = s.trim().to_string();
                    self.damage = everything();
                }
                Ok(PlanMsg::Status(_)) => {}
                Ok(PlanMsg::Answer(a)) => {
                    answer = Some(a);
                    break;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    answer = Some(Err("failed".into()));
                    break;
                }
            }
        }
        let Some(answer) = answer else { return };
        self.planning = None;
        let now = self.wall();
        let planned = match answer {
            Ok((json, model)) => match planner::parse(&json, &self.profile, &self.ask, &model, now) {
                Ok(plan) => Ok((plan, if model.is_empty() { "Planned by Violet.".to_string() } else { format!("Planned by Violet with {model}.") })),
                Err(_) => Err("invalid".to_string()),
            },
            Err(code) => Err(code),
        };
        let (plan, note) = planned.unwrap_or_else(|code| {
            self.seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (planner::local(&self.profile, &self.ask, &self.history, now, self.seed), words::fallback_note(&code))
        });
        fp::feel::haptic("success");
        self.note = note;
        self.show_plan(plan);
    }

    /// A plan to look at: kept, and its coach's lines prepared meanwhile.
    fn show_plan(&mut self, plan: Plan) {
        store::save_plan(Some(&plan));
        self.prepare_voice(&plan);
        self.plan = Some(plan);
        if self.screen != Screen::Plan {
            self.go(Screen::Plan);
        }
        self.redraw();
    }

    /// Have the coach's lines for `plan` rendered (those already kept cost
    /// nothing): for a new plan, and for one kept from before a restart,
    /// whose clips may have been only in memory.
    fn prepare_voice(&mut self, plan: &Plan) {
        self.voice_rx = None;
        self.voice = Voice::Off;
        if self.profile.voice {
            let lane = self.lane.clone();
            let cache = self.cache.get_or_insert_with(|| voice::Cache::open(lane));
            let lines = coach::lines(plan, &self.profile);
            cache.tidy(&lines, VOICE_BYTES);
            self.voice = Voice::Preparing { have: 0, want: lines.len() };
            self.voice_rx = Some(cache.fetch(lines));
        }
    }

    fn voice_news(&mut self) {
        let Some(rx) = self.voice_rx.as_ref().map(|f| &f.rx) else { return };
        let mut seen = None;
        loop {
            match rx.try_recv() {
                Ok(p) => seen = Some(p),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.voice_rx = None;
                    break;
                }
            }
        }
        let Some(p) = seen else { return };
        self.voice = match p {
            Progress::Ready { have, want } if have >= want => Voice::Ready,
            Progress::Ready { have, want } => Voice::Preparing { have, want },
            Progress::Unavailable(why) => Voice::Unavailable(why),
            Progress::Done => Voice::Ready,
        };
        if !matches!(self.voice, Voice::Preparing { .. }) {
            self.voice_rx = None;
            if let (Voice::Ready, Some(cache), Some(plan)) = (&self.voice, &self.cache, &self.plan) {
                cache.tidy(&coach::lines(plan, &self.profile), VOICE_BYTES);
            }
        }
        if self.screen == Screen::Plan {
            self.redraw();
        }
    }

    // ---------------------------------------------------------------- the workout

    fn start(&mut self) {
        let Some(plan) = self.plan.clone() else { return };
        let now = self.now();
        let mut s = Session::new(plan, now);
        let events = s.start(now);
        self.begin(s, events, now);
    }

    /// A workout runs: the audio stays open, the CPU awake, the headphone buttons heard.
    fn begin(&mut self, s: Session, events: Vec<Event>, now: u64) {
        if self.cache.is_none() && self.profile.voice {
            self.cache = Some(voice::Cache::open(self.lane.clone()));
        }
        let engine = self.engine.get_or_insert_with(Engine::start);
        engine.send(Cmd::Hold(true));
        self.keep_awake(true);
        if self.profile.headset_controls {
            self.listen_to_headset(0);
        }
        let mut live = Live { feed: Feed::Session(Box::new(s)), reps: 0, load: None, for_step: None, rating: None, turn: 0 };
        live.sync(now);
        self.live = Some(live);
        self.go(Screen::Live);
        self.happened(events, now);
        self.save_live();
    }

    fn keep_awake(&mut self, on: bool) {
        if on {
            if self.woke.is_none_or(|t| t.elapsed() >= WAKE_EVERY) {
                let _ = violet::sys("wakelock 1");
                self.woke = Some(Instant::now());
            }
        } else if self.woke.take().is_some() {
            let _ = violet::sys("wakelock 0");
        }
    }

    /// Hear play/pause and next from headphones (a stream that only listens).
    fn listen_to_headset(&mut self, token: i32) {
        if self.remote.is_none() {
            self.remote = std::fs::OpenOptions::new().write(true).open("/dev/violet/audio").ok();
        }
        if let Some(f) = &self.remote {
            if !device::media_controls(f, token) {
                self.remote = None;
            }
        }
    }

    fn save_live(&mut self) {
        let (now, wall) = (self.now(), self.wall());
        if let Some(Live { feed: Feed::Session(s), .. }) = &mut self.live {
            s.set_wall(now, wall);
            store::save_live(Some((&s.plan, &s.snapshot())));
        }
    }

    /// What the session said happened: the coach says it, the screen follows.
    fn happened(&mut self, events: Vec<Event>, now: u64) {
        if events.is_empty() {
            return;
        }
        let Some(live) = self.live.as_mut() else { return };
        let Feed::Session(s) = &live.feed else { return };
        let mut save = false;
        let mut finished = false;
        for e in &events {
            match e {
                Event::HowWasIt { exercise_name } => live.rating = Some(exercise_name.clone()),
                Event::Begin { .. } => live.rating = None,
                Event::Go => {
                    fp::feel::haptic("commit");
                }
                Event::Finished => finished = true,
                _ => {}
            }
            save |= matches!(e, Event::Begin { .. } | Event::Rest { .. } | Event::HowWasIt { .. } | Event::Finished);
            if let Some(line) = coach::say(e, s, &self.profile, live.turn) {
                live.turn += 1;
                let clip = if self.profile.voice { self.cache.as_ref().and_then(|c| c.clip(&line.text)) } else { None };
                if clip.is_some() || line.tone.is_some() {
                    if let Some(engine) = &self.engine {
                        engine.send(Cmd::Play { clip, tone: line.tone, urgent: line.urgent });
                    }
                }
            }
        }
        live.sync(now);
        if save {
            self.save_live();
        }
        if finished {
            if let Some(Live { feed: Feed::Session(s), .. }) = self.live.take() {
                self.finish(*s, now);
            }
        } else {
            self.redraw();
        }
    }

    /// The workout is over (done, or ended early): the summary, and Violet's few words.
    fn finish(&mut self, mut s: Session, now: u64) {
        s.set_wall(now, self.wall());
        let log = s.log(now);
        self.live = None;
        self.wind_down();
        if log.sets.iter().all(|x| x.skipped) {
            // nothing was done: nothing to keep
            store::save_live(None);
            self.go(if self.plan.is_some() { Screen::Plan } else { Screen::Today });
            return;
        }
        store::save_live(Some((&s.plan, &s.snapshot())));
        let totals = history::totals(&log);
        let bests = history::bests(&self.history, &log);
        let prompt = words::debrief_prompt(&log, &totals, &bests);
        let asking = self.lane.ask();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _asking = asking;
            let ask = violet::agent::Ask::new(&prompt).system(words::DEBRIEF_SYSTEM).max_tokens(160);
            let answer = voice::ask_retrying(|| ask.send(), BUSY_WAIT, &violet::agent::Cancel::new());
            let _ = tx.send(answer.ok().map(|a| a.text.trim().to_string()).filter(|t| !t.is_empty()));
        });
        fp::feel::haptic("success");
        self.summary = Some(Summary { log, totals, bests, debrief: None, asking: Some(rx), kept: false });
        self.go(Screen::Summary);
    }

    /// The audio, the wake lock, the headphone buttons and the top edge's timer let go.
    fn wind_down(&mut self) {
        if let Some(engine) = &self.engine {
            engine.send(Cmd::Hold(false));
        }
        self.keep_awake(false);
        self.remote = None;
        if self.timer.take().is_some() {
            top::live(None);
        }
    }

    fn debrief_news(&mut self) {
        let Some(sum) = self.summary.as_mut() else { return };
        let Some(rx) = sum.asking.as_ref() else { return };
        match rx.try_recv() {
            Ok(words) => {
                sum.debrief = words;
                sum.asking = None;
            }
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => sum.asking = None,
        }
        self.keep_summary();
        self.redraw();
    }

    /// The session goes into history once, with Violet's words when they came.
    fn keep_summary(&mut self) {
        let Some(sum) = self.summary.as_mut() else { return };
        if sum.kept || self.preview {
            return;
        }
        sum.kept = true;
        let mut log = sum.log.clone();
        log.debrief = sum.debrief.clone();
        store::append_history(&log);
        store::save_live(None);
        store::save_plan(None);
        self.history.push(log);
        self.week = history::this_week(&self.history, self.wall());
        self.plan = None;
    }

    /// Done with the set: reps work logs the steppers, timed work ends early, a rest ends.
    fn done(&mut self, reps: Option<u16>, load: Option<f32>) {
        let now = self.now();
        let Some(live) = self.live.as_mut() else { return };
        let (r, l) = (live.reps, live.load);
        let timed = live.work(now).is_some_and(|w| w.is_timed());
        let Some(s) = live.session() else { return };
        let events = match s.view(now).phase {
            Phase::Ready => s.start(now),
            Phase::Rest { .. } => s.skip_rest(now),
            Phase::Paused | Phase::Done => return,
            _ if timed => s.done(now, None, load.or(l)),
            _ => s.done(now, reps.or(Some(r)), load.or(l)),
        };
        fp::feel::haptic("commit");
        self.happened(events, now);
        self.save_live();
    }

    /// Something that changes the session: what it says happens.
    fn with_session(&mut self, act: impl FnOnce(&mut Session, u64) -> Vec<Event>) -> bool {
        let now = self.now();
        let Some(s) = self.live.as_mut().and_then(Live::session) else { return false };
        let events = act(s, now);
        self.happened(events, now);
        self.save_live();
        self.redraw();
        true
    }

    fn end(&mut self) {
        let now = self.now();
        if let Some(Live { feed: Feed::Session(s), .. }) = self.live.take() {
            self.finish(*s, now);
        }
    }

    fn step_reps(&mut self, by: i8) {
        if let Some(live) = self.live.as_mut() {
            live.reps = (i32::from(live.reps) + i32::from(by)).clamp(0, 500) as u16;
            fp::feel::haptic("tick");
        }
    }

    fn step_load(&mut self, by: i8) {
        let units = self.profile.units;
        if let Some(live) = self.live.as_mut() {
            let now = live.load.unwrap_or(0.0) + f32::from(by) * units.step();
            live.load = (now > 0.0).then_some(now);
            let load = live.load;
            if let Some(s) = live.session() {
                s.set_target(None, load);
            }
            fp::feel::haptic("tick");
        }
    }

    fn rate(&mut self, i: usize) {
        let Some(live) = self.live.as_mut() else { return };
        let Some(name) = live.rating.take() else { return };
        if let (Some(s), Some(&e)) = (live.session(), Effort::ALL.get(i)) {
            s.rate(&name, e);
        }
        fp::feel::haptic("press");
        self.save_live();
        self.redraw();
    }

    // ---------------------------------------------------------------- what a finger chose

    fn act(&mut self, hit: Hit) {
        match hit {
            Hit::Back => self.back(),
            Hit::Next => self.next(),
            Hit::Settings => self.go(Screen::Settings),
            Hit::EditProfile => {
                self.draft = self.profile.clone();
                self.setup_page = 0;
                self.editing = true;
                self.go(Screen::Setup);
            }
            Hit::Pick(g, i) => self.pick(g, i),
            Hit::Toggle(t) => {
                let p = if self.screen == Screen::Setup { &mut self.draft } else { &mut self.profile };
                match t {
                    Toggle::Voice => p.voice = !p.voice,
                    Toggle::Headset => p.headset_controls = !p.headset_controls,
                }
                if self.screen == Screen::Settings {
                    store::save_profile(&self.profile);
                }
                self.redraw();
            }
            Hit::PlanIt => self.plan_now("", None),
            Hit::OpenPlan => self.go(Screen::Plan),
            Hit::Cancel => {
                // Dropping it closes the question's connection.
                self.planning = None;
                // Planning stopped the voice: the kept plan's comes back (kept lines cost nothing).
                if let Some(plan) = self.plan.clone() {
                    if self.voice != Voice::Ready {
                        self.prepare_voice(&plan);
                    }
                }
                self.go(if self.plan.is_some() { Screen::Plan } else { Screen::Today });
            }
            Hit::Start => {
                if self.screen == Screen::Live {
                    self.done(None, None);
                } else {
                    self.start();
                }
            }
            Hit::Easier | Hit::Harder => {
                if let Some(plan) = &self.plan {
                    let plan = planner::adjust(plan, hit == Hit::Harder, &self.profile);
                    self.show_plan(plan);
                }
            }
            Hit::NewPlan => {
                let previous = self.plan.clone();
                self.plan_now("A different workout: other exercises, the same focus and length", previous.as_ref());
            }
            Hit::Exercise(b, e) => self.offer_swap(b, e),
            Hit::SwapPick(i) => {
                if let (Some(sw), Some(plan)) = (self.swap.take(), &self.plan) {
                    if let Some((id, _, _)) = sw.options.get(i) {
                        let plan = planner::swap(plan, sw.block, sw.exercise, id, &self.profile, &self.history);
                        self.show_plan(plan);
                    }
                }
                self.redraw();
            }
            Hit::SwapKeep | Hit::Away => {
                self.swap = None;
                self.redraw();
            }
            Hit::Done => self.done(None, None),
            Hit::Skip => {
                self.with_session(|s, now| s.skip(now));
            }
            Hit::SkipExercise => {
                self.with_session(|s, now| s.skip_exercise(now));
            }
            Hit::Pause => {
                self.with_session(|s, now| if s.view(now).phase == Phase::Paused { s.resume(now) } else { s.pause(now) });
            }
            Hit::Resume => {
                self.with_session(|s, now| s.resume(now));
            }
            Hit::End => self.end(),
            Hit::AddRest => {
                self.with_session(|s, now| s.add_rest(now, 30));
            }
            Hit::Reps(by) => self.step_reps(by),
            Hit::Load(by) => self.step_load(by),
            Hit::Effort(i) => self.rate(i),
            Hit::Finish => {
                self.keep_summary();
                self.summary = None;
                self.go(Screen::Today);
            }
        }
    }

    fn back(&mut self) {
        match self.screen {
            Screen::Setup if self.setup_page > 0 => {
                self.setup_page -= 1;
                self.scroll.reset();
                self.redraw();
            }
            Screen::Setup => {
                self.editing = false;
                self.go(Screen::Settings);
            }
            Screen::Settings | Screen::Plan => self.go(Screen::Today),
            _ => {}
        }
    }

    fn next(&mut self) {
        if self.setup_page < screens::SETUP_PAGES - 1 {
            self.setup_page += 1;
            self.scroll.reset();
            self.redraw();
            return;
        }
        self.profile = self.draft.clone();
        if !self.profile.equipment.contains(&model::Equipment::Bodyweight) {
            self.profile.equipment.insert(0, model::Equipment::Bodyweight);
        }
        store::save_profile(&self.profile);
        self.ask.minutes = self.profile.minutes;
        self.go(if self.editing { Screen::Settings } else { Screen::Today });
        self.editing = false;
    }

    fn pick(&mut self, g: Group, i: usize) {
        fp::feel::haptic("tick");
        fn flip<T: PartialEq + Copy>(list: &mut Vec<T>, v: T) {
            if let Some(at) = list.iter().position(|x| *x == v) {
                list.remove(at);
            } else {
                list.push(v);
            }
        }
        let d = &mut self.draft;
        match g {
            Group::Goal => d.goal = model::Goal::ALL[i],
            Group::Experience => d.experience = model::Experience::ALL[i],
            Group::Equipment => flip(&mut d.equipment, model::Equipment::ALL[i]),
            Group::Minutes => d.minutes = LENGTHS[i],
            Group::Days => d.days_per_week = i as u8 + 1,
            Group::Limits => flip(&mut d.limits, model::Limit::ALL[i]),
            Group::Units => {
                let units = if i == 0 { model::Units::Lb } else { model::Units::Kg };
                if self.screen == Screen::Settings {
                    self.profile.units = units;
                    store::save_profile(&self.profile);
                } else {
                    d.units = units;
                }
            }
            Group::Focus => self.ask.focus = model::Focus::ALL[i],
            Group::Length => self.ask.minutes = LENGTHS[i],
            Group::Energy => self.ask.energy = model::Energy::ALL[i],
        }
        self.redraw();
    }

    fn offer_swap(&mut self, block: usize, exercise: usize) {
        let Some(ex) = self.plan.as_ref().and_then(|p| p.blocks.get(block)).and_then(|b| b.exercises.get(exercise)) else { return };
        let id = ex.key.clone().or_else(|| library::find(&ex.name).map(|e| e.id.to_string()));
        let options: Vec<_> = id
            .map(|id| {
                library::alternatives(&id, &self.profile, 4)
                    .into_iter()
                    .map(|e| (e.id, e.name.to_string(), screens::level_words(e.level).to_string()))
                    .collect()
            })
            .unwrap_or_default();
        if options.is_empty() {
            fp::feel::haptic("warning");
            return;
        }
        fp::feel::haptic("press");
        self.swap = Some(Swap { block, exercise, name: ex.name.clone(), options });
        self.redraw();
    }

    // ---------------------------------------------------------------- Violet and the headphones

    fn answer_api(&mut self) {
        let Ok(Some(req)) = violet::app_api::take() else { return };
        let payload = String::from_utf8_lossy(&req.payload).trim().to_string();
        let now = self.now();
        let live = self.live.is_some();
        let answer = match (req.method.as_str(), live) {
            ("status", true) => self.live.as_ref().map_or_else(String::new, |l| words::status_json(&l.view(now))),
            ("status", false) => words::idle_json(self.screen.word(), self.plan.as_ref().map(|p| p.title.as_str())),
            ("done", true) => {
                let (reps, load) = words::parse_done(&payload);
                self.done(reps, load);
                "ok".into()
            }
            ("done", false) if self.screen == Screen::Plan && self.plan.is_some() => {
                self.start();
                "started".into()
            }
            ("skip", true) => self.answer(|s, now| s.skip(now)),
            ("pause", true) => self.answer(|s, now| s.pause(now)),
            ("resume", true) => self.answer(|s, now| s.resume(now)),
            ("rest", true) => {
                let secs = payload.parse::<u16>().ok().filter(|s| (1..=600).contains(s)).unwrap_or(30);
                self.answer(|s, now| s.add_rest(now, secs))
            }
            ("end", true) => {
                self.end();
                "ended".into()
            }
            ("plan", true) => "busy: a workout is on".into(),
            ("plan", false) => {
                self.ask.note = payload.chars().take(400).collect();
                self.plan_now("", None);
                "planning".into()
            }
            (m, _) if METHODS.contains(&m) => "no workout".into(),
            _ => "unsupported".into(),
        };
        let _ = req.respond(answer.as_bytes());
    }

    fn answer(&mut self, act: impl FnOnce(&mut Session, u64) -> Vec<Event>) -> String {
        if self.with_session(act) { "ok" } else { "no workout" }.into()
    }

    fn media(&mut self, code: u16, value: i32) {
        if code == device::MEDIA_LOST {
            if self.remote.is_some() {
                self.listen_to_headset(value);
            }
            return;
        }
        if !self.profile.headset_controls || self.live.is_none() {
            return;
        }
        match code {
            device::MEDIA_PLAY | device::MEDIA_PAUSE => self.done(None, None),
            device::MEDIA_NEXT => {
                self.with_session(|s, now| s.skip(now));
            }
            _ => {}
        }
    }

    // ---------------------------------------------------------------- the loop

    /// How long the loop may sleep.
    fn wait(&self) -> Option<Duration> {
        let mut wait: Option<Duration> = None;
        let mut sooner = |d: Duration| wait = Some(wait.map_or(d, |w| w.min(d)));
        let animating = self.in_front && self.still.is_none() && (self.planning.is_some() || self.summary.as_ref().is_some_and(|s| s.asking.is_some()));
        if self.scroll.moving() || self.touch.alive().next().is_some() || animating {
            sooner(violet::frame::due());
        }
        if self.planning.is_some() || self.voice_rx.is_some() || self.summary.as_ref().is_some_and(|s| s.asking.is_some()) {
            sooner(POLL);
        }
        if let Some(live) = &self.live {
            let now = self.now();
            if let Feed::Session(s) = &live.feed {
                if let Some(due) = s.next_due_ms(now) {
                    sooner(Duration::from_millis(due.saturating_sub(now)));
                }
            }
            if self.in_front && self.still.is_none() {
                sooner(self.tick_every(&live.view(now)).saturating_sub(self.ring_at.elapsed()));
            }
            sooner(WAKE_EVERY);
        }
        wait
    }

    /// What the clock brought: answers, the session's moments, movement.
    fn step(&mut self, f: &Typography) {
        self.planning_news();
        self.voice_news();
        self.debrief_news();
        let now = self.now();
        if let Some(s) = self.live.as_mut().and_then(Live::session) {
            let events = s.tick(now);
            self.happened(events, now);
        }
        if self.live.is_some() && self.still.is_none() {
            self.keep_awake(true);
            self.top_timer(now);
        }
        let page = self.page(f);
        let was = self.scroll.off;
        self.scroll.step(1.0 / 60.0);
        if self.scroll.off != was {
            self.damage = everything();
        }
        for hit in self.touch.stepped(violet::frame::time()) {
            if let Some(at) = page.place(hit, self.scroll.off) {
                self.damage = self.damage.union(area(at));
            }
        }
        // (a preview stands still)
        if self.in_front && self.still.is_none() {
            let moving = |k: &layout::Kind| matches!(k, layout::Kind::Ring(_));
            if let Some(at) = page.place_of(moving, self.scroll.off) {
                self.damage = self.damage.union(area(at));
            }
            let every = self.live.as_ref().map(|l| self.tick_every(&l.view(now)));
            if self.screen == Screen::Live && every.is_some_and(|e| self.ring_at.elapsed() >= e) {
                self.ring_at = Instant::now();
                let ticking = |k: &layout::Kind| matches!(k, layout::Kind::Countdown { .. } | layout::Kind::Bar(_) | layout::Kind::NameLine(..));
                for p in page.parts.iter().filter(|p| ticking(&p.kind)) {
                    self.damage = self.damage.union(area(page.seen(p, self.scroll.off)));
                }
            }
        }
    }

    /// How often the Live screen's moving parts are drawn again.
    fn tick_every(&self, v: &View) -> Duration {
        if v.secs_left.is_some() { RING_EVERY } else { CLOCK_EVERY }
    }

    /// While Trainer is behind, the top edge counts the rest or the timed set down.
    fn top_timer(&mut self, now: u64) {
        let Some(live) = &self.live else { return };
        let v = live.view(now);
        let counting = match v.phase {
            Phase::GetReady { .. } => Some(0),
            Phase::Work { until_ms: Some(_) } => Some(1),
            Phase::Rest { .. } => Some(2),
            _ => None,
        };
        let want = if self.in_front { None } else { counting.map(|c| (v.step, c)) };
        if want == self.timer {
            return;
        }
        match (want, v.secs_left) {
            (Some(_), Some(secs)) => {
                top::live(Some(&top::Say::timer(secs)));
            }
            _ => {
                top::live(None);
            }
        }
        self.timer = want;
    }

    fn event(&mut self, e: &device::Event, f: &Typography) {
        if e.focus_gained() {
            self.in_front = true;
            fp::refresh();
            self.touch.rest();
            self.finger = None;
            let now = self.now();
            self.top_timer(now);
            self.redraw();
        } else if e.focus_lost() {
            self.in_front = false;
            self.touch.rest();
            self.finger = None;
            let now = self.now();
            self.top_timer(now);
        } else if e.config_changed() {
            if fp::refresh() {
                self.redraw();
            }
        } else if e.kind == device::LIFECYCLE && e.value == device::QUIT {
            self.save_live();
        } else if e.kind == device::APP_API {
            self.answer_api();
        } else if e.kind == device::MEDIA {
            self.media(e.code, e.value);
        } else if matches!(e.kind, device::TOUCH_DOWN | device::TOUCH_MOVE | device::TOUCH_UP) {
            self.finger_at(e.kind, e.x as f32 / fp::SCALE, e.y as f32 / fp::SCALE, f);
        }
    }

    fn finger_at(&mut self, kind: u16, x: f32, y: f32, f: &Typography) {
        let page = self.page(f);
        self.scroll.bound(page.max_scroll());
        let t = device::monotonic_us() as f64 / 1e6;
        match kind {
            device::TOUCH_DOWN => {
                let hit = page.hit(x, y, self.scroll.off);
                if let Some(h) = hit {
                    self.touch.down(h);
                    fp::feel::haptic("press");
                }
                if page.sheet.is_empty() && page.max_scroll() > 0.0 && (page.window.0..page.window.1).contains(&y) {
                    self.scroll.grab(y, t);
                }
                self.finger = Some(Finger { x, y, hit, drags: false });
            }
            device::TOUCH_MOVE => {
                let Some(fg) = self.finger.as_mut() else { return };
                if !fg.drags && self.scroll.dragging() && (y - fg.y).abs() > DRAG {
                    fg.drags = true;
                    self.touch.leave();
                }
                if fg.drags {
                    self.scroll.drag_to(y, t);
                    self.damage = everything();
                } else if let Some(h) = fg.hit {
                    let still_on = page.place(h, self.scroll.off).is_some_and(|at| layout::on(at, x, y) || (x - fg.x).hypot(y - fg.y) < DRAG);
                    if still_on { self.touch.back() } else { self.touch.leave() }
                }
            }
            _ => {
                let Some(fg) = self.finger.take() else { return };
                self.scroll.release();
                let chosen = self.touch.held().copied();
                self.touch.up();
                if fg.drags {
                    return;
                }
                if let Some(h) = chosen.filter(|h| Some(*h) == page.hit(x, y, self.scroll.off) || Some(*h) == fg.hit) {
                    self.act(h);
                }
            }
        }
    }

    fn draw(&mut self, cv: &mut Canvas, f: &Typography, area: Rect) {
        let page = self.page(f);
        self.scroll.bound(page.max_scroll());
        draw::page(cv, f, &page, self.scroll.off, &self.touch, self.t(), area);
    }
}

/// Trainer's loop: draw, wait for what comes next, draw what it changed.
pub fn run() {
    look::dark_by_exchange();
    look::by_day();
    let (Ok(mut glass), Ok(input)) = (Glass::open(), violet::events()) else {
        eprintln!("trainer: no display or input");
        return;
    };
    let mut canvas = glass.canvas();
    let fonts = Typography::load();
    let mut app = match std::env::var("TRAINER_SCENE") {
        Ok(name) => scenes::app(&name, wall_ms()),
        Err(_) => App::load(),
    };
    let _ = violet::app_api::advertise(&METHODS);
    app.draw(&mut canvas, &fonts, everything());
    glass.show_all(&canvas);
    app.damage = nothing();
    println!("trainer: ready");
    loop {
        let event = match app.wait() {
            Some(w) => match input.recv_timeout(w) {
                Ok(e) => Some(e),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => break,
            },
            None => match input.recv() {
                Ok(e) => Some(e),
                Err(_) => break,
            },
        };
        if let Some(e) = event {
            app.event(&e, &fonts);
        }
        app.step(&fonts);
        let area = std::mem::replace(&mut app.damage, nothing());
        if !area.is_empty() && app.in_front {
            app.draw(&mut canvas, &fonts, area);
            glass.show(&canvas, area);
        }
    }
    app.save_live();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Without Violet the phone plans from its library and says so; the workout
    /// then runs from Start to the summary with taps alone, and lands in history.
    #[test]
    fn a_whole_workout_runs_from_the_plan_to_history() {
        let data = std::env::temp_dir().join(format!("trainer-ui-{}", std::process::id()));
        std::env::set_var("VIOLET_HOST_DATA", &data);
        let f = Typography::load();
        let now = 1_767_225_600_000;
        let profile = Profile { voice: false, headset_controls: false, ..Profile::default() };
        let mut app = App::new(Some(profile), Vec::new(), 0, now);
        app.still = Some(now);
        app.act(Hit::PlanIt);
        assert_eq!(app.screen, Screen::Planning);
        for _ in 0..200 {
            app.step(&f);
            if app.planning.is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(app.screen, Screen::Plan, "a plan came");
        assert!(app.note.contains("library"), "and says where it is from: {}", app.note);
        app.act(Hit::Start);
        assert_eq!(app.screen, Screen::Live);
        let mut taps = 0;
        for _ in 0..20_000 {
            if app.screen != Screen::Live {
                break;
            }
            let v = app.live.as_ref().map(|l| l.view(app.now())).expect("a workout");
            if app.live.as_ref().is_some_and(|l| l.rating.is_some()) && matches!(v.phase, Phase::Rest { .. }) {
                app.act(Hit::Effort(1));
            } else if matches!(v.phase, Phase::Work { until_ms: None }) {
                app.act(Hit::Done);
                taps += 1;
            }
            app.still = app.still.map(|t| t + 1000);
            app.step(&f);
        }
        assert_eq!(app.screen, Screen::Summary, "the workout finished");
        assert!(taps > 0);
        let sum = app.summary.as_ref().expect("a summary");
        assert!(sum.log.completed && sum.totals.sets > 0);
        assert!(app.page(&f).parts.iter().any(|p| p.hit == Some(Hit::Finish)));
        app.act(Hit::Finish);
        assert_eq!(app.screen, Screen::Today);
        assert_eq!(app.history.len(), 1);
        assert_eq!(store::load_history().len(), 1, "it is kept");
        assert!(store::load_live().is_none(), "and nothing is left to resume");
        let _ = std::fs::remove_dir_all(&data);
    }
}
