//! The live workout, as a pure state machine driven by the clock and by what
//! you tap (or say through Violet, or press on your headphones). No I/O and no
//! real time: every call takes `now_ms`, so tests run a whole workout in
//! microseconds. The UI draws `view()`; the coach speaks the `Event`s.
//!
//! The plan is flattened into `Step`s. Straight blocks: every set of A (rest
//! after each but the block's last), then B. Superset and circuit blocks:
//! round 1 is A, B, C with each exercise's own (short) rest between, then the
//! block's `round_rest_secs`; then round 2... The last step of a block is
//! followed by a 60 s "move to the next block" rest unless the next block is
//! the cool-down. The very last step has no rest: the workout finishes.
//!
//! Phases of a step: reps work waits for Done; timed work first counts a
//! "get ready" (10 s before an exercise's first set, so its announcement
//! fits; 5 s otherwise), then counts down `secs` and finishes itself. Timed
//! work done per side runs both sides back to back (twice `secs`) with
//! `Halfway` marking the switch. Then the rest after it counts down and the
//! next step begins by itself.
//!
//! Timing: every countdown has a deadline and a set of cue moments (counts,
//! halfway, ten left), all on whole seconds before the deadline. A tick that
//! comes late (the phone slept) still makes every state change in order, each
//! at the moment it was due, but drops cues more than a second stale and
//! collapses missed counts to the latest. Pausing shifts every deadline by
//! the time paused. Snapshots store countdowns as remaining durations, so a
//! restore after a restart continues where the workout stood.
//!
//! Clocks: `now_ms` is a steady clock (the app's, from `Instant`), so a step
//! of the wall clock (SNTP) moves no countdown. The stamps a log and a
//! snapshot carry (`started_ms`, `ended_ms`, each set's `at_ms`) are wall
//! time: `set_wall` says how far the wall is from the steady clock, and
//! `restore_at` turns a snapshot's stamps back. With neither, both clocks
//! are one (the tests).
//! OWNER: session agent.
use crate::model::{BlockKind, Effort, Exercise, Plan, SessionLog, SetLog, Units, Work};
use serde::{Deserialize, Serialize};

/// The count before an exercise's first timed set (the coach announces it).
const FIRST_GET_READY_MS: u64 = 10_000;
/// The count before any other timed set.
const GET_READY_MS: u64 = 5_000;
/// The rest between blocks, to move and set up.
const BLOCK_REST_SECS: u16 = 60;
/// Cues later than this are dropped rather than said out of time.
const STALE_MS: u64 = 1_000;
const SNAPSHOT_VERSION: u8 = 1;

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub block: usize,
    pub exercise: usize,
    /// 1-based set number (straight) or round number (superset/circuit).
    pub set: u8,
    pub of: u8,
    pub work: Work,
    pub load: Option<f32>,
    /// Rest after this step, seconds (0 = straight on).
    pub rest_secs: u16,
    /// The first step of this exercise in the session (announce it in full).
    pub first_of_exercise: bool,
    /// The last set/round of this exercise (ask how it felt after it).
    pub last_of_exercise: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Phase {
    /// Before the first step: waiting for Start.
    Ready,
    /// Timed work only: the count before it starts (10 s before an
    /// exercise's first set, else 5 s), ending at `until_ms`.
    GetReady { until_ms: u64 },
    /// Doing the set. Timed work ends at `until_ms`; reps work has none.
    Work { until_ms: Option<u64> },
    Rest { until_ms: u64 },
    Paused,
    Done,
}

/// What just happened, for the coach to say and the UI to flash.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// A step's work is about to start (or, for reps, has started): the
    /// exercise is announced in full when `first` (name, sets x work, load, cue),
    /// else briefly ("Set 2 of 4").
    Begin { step: usize, first: bool },
    /// Timed work only: whole seconds left in "get ready" (5..1) / in work (3..1).
    Count { secs: u8 },
    /// Timed work: halfway (only for work of 30 s or more). For per-side
    /// work, the switch to the other side (always).
    Halfway,
    /// Timed work: 10 s left (only for work of 30 s or more).
    TenLeft,
    /// Timed work: go.
    Go,
    /// Rest started (`secs`), and what comes next.
    Rest { secs: u16, next: Option<usize> },
    /// 10 s of rest left (rests of 30 s or more).
    RestTen,
    /// The last set of the exercise was just finished: ask how it felt.
    HowWasIt { exercise_name: String },
    /// Moved into the next block.
    NewBlock { block: usize },
    /// Everything done.
    Finished,
    Paused,
    Resumed,
}

/// What the screen shows. The exercise fields describe the step in focus:
/// the one being worked, or during a rest the one coming up.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub phase: Phase,
    /// The step in focus.
    pub step: Option<usize>,
    pub block_name: String,
    pub exercise_name: String,
    pub cue: String,
    /// "Set 2 of 4" / "Round 1 of 3"; empty for a single set.
    pub set_words: String,
    /// "10 reps · 35 lb", "45 s", "8 each side · 20 lb".
    pub target_words: String,
    /// Seconds left in the current countdown, if any (ceil).
    pub secs_left: Option<u32>,
    /// That countdown's length, for the ring.
    pub secs_total: Option<u32>,
    /// 0..1 through the whole workout, by steps.
    pub progress: f32,
    /// "Next: Push-ups · 12 reps": the step after the one in focus.
    pub next_words: Option<String>,
    /// Time working out, pauses left out.
    pub elapsed_secs: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Stage {
    Ready,
    GetReady,
    Work,
    Rest,
    Done,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Mark {
    Pending,
    Done,
    Skipped,
}

pub struct Session {
    pub plan: Plan,
    pub steps: Vec<Step>,
    /// The profile's units, for the view's words and the log. `new` and
    /// `restore` start at the default; the caller sets the profile's.
    pub units: Units,
    stage: Stage,
    /// The step being worked, or during a rest the one just finished.
    cur: usize,
    /// The current countdown's deadline and length (GetReady, timed Work, Rest).
    until_ms: u64,
    total_ms: u64,
    /// Cue moments at or before this have been handled.
    cued_ms: u64,
    /// Seconds added (during work) to the rest that follows.
    extra_rest: u16,
    marks: Vec<Mark>,
    /// Steps that have begun (announced), for `Begin::first`.
    begun: Vec<bool>,
    last_block: Option<usize>,
    sets: Vec<SetLog>,
    efforts: Vec<(String, Effort)>,
    started_ms: Option<u64>,
    ended_ms: Option<u64>,
    paused_at: Option<u64>,
    paused_ms: u64,
    /// The latest time any call has seen (a snapshot's reference point).
    last_ms: u64,
    /// Wall time minus `now_ms`, for the stamps logs and snapshots carry.
    wall_shift: i64,
}

/// A session as saved: countdowns as durations, so it restores at any time.
#[derive(Serialize, Deserialize)]
struct Snapshot {
    v: u8,
    plan_id: String,
    stage: Stage,
    paused: bool,
    cur: usize,
    left_ms: u64,
    total_ms: u64,
    cued_left_ms: u64,
    extra_rest: u16,
    marks: Vec<Mark>,
    begun: Vec<bool>,
    last_block: Option<usize>,
    /// Each step's work and load, as `set_target` may have changed them.
    targets: Vec<(Work, Option<f32>)>,
    sets: Vec<SetLog>,
    efforts: Vec<(String, Effort)>,
    started_ms: Option<u64>,
    ended_ms: Option<u64>,
    elapsed_ms: u64,
}

impl Session {
    pub fn new(plan: Plan, now_ms: u64) -> Session {
        let steps = Session::steps(&plan);
        let n = steps.len();
        Session {
            plan,
            steps,
            units: Units::default(),
            stage: Stage::Ready,
            cur: 0,
            until_ms: 0,
            total_ms: 0,
            cued_ms: 0,
            extra_rest: 0,
            marks: vec![Mark::Pending; n],
            begun: vec![false; n],
            last_block: None,
            sets: Vec::new(),
            efforts: Vec::new(),
            started_ms: None,
            ended_ms: None,
            paused_at: None,
            paused_ms: 0,
            last_ms: now_ms,
            wall_shift: 0,
        }
    }

    /// Flatten a plan into steps (see the module docs).
    pub fn steps(plan: &Plan) -> Vec<Step> {
        let mut steps: Vec<Step> = Vec::new();
        let step = |block: usize, exercise: usize, ex: &Exercise, set: u8, of: u8, rest_secs: u16| Step {
            block,
            exercise,
            set,
            of,
            work: ex.work,
            load: ex.load.filter(|l| *l > 0.0),
            rest_secs,
            first_of_exercise: false,
            last_of_exercise: false,
        };
        for (bi, block) in plan.blocks.iter().enumerate() {
            let start = steps.len();
            match block.kind {
                BlockKind::Superset | BlockKind::Circuit => {
                    let rounds = block.rounds.max(1);
                    let n = block.exercises.len();
                    for round in 1..=rounds {
                        for (ei, ex) in block.exercises.iter().enumerate() {
                            let rest = if ei + 1 == n { block.round_rest_secs } else { ex.rest_secs };
                            steps.push(step(bi, ei, ex, round, rounds, rest));
                        }
                    }
                }
                BlockKind::Warmup | BlockKind::Straight | BlockKind::Cooldown => {
                    for (ei, ex) in block.exercises.iter().enumerate() {
                        let sets = ex.sets.max(1);
                        for set in 1..=sets {
                            steps.push(step(bi, ei, ex, set, sets, ex.rest_secs));
                        }
                    }
                }
            }
            if steps.len() > start {
                let next = plan.blocks[bi + 1..].iter().find(|b| !b.exercises.is_empty());
                if let Some(last) = steps.last_mut() {
                    last.rest_secs = match next.map(|b| b.kind) {
                        None | Some(BlockKind::Cooldown) => 0,
                        Some(_) => BLOCK_REST_SECS,
                    };
                }
            }
        }
        for i in 0..steps.len() {
            let key = (steps[i].block, steps[i].exercise);
            steps[i].first_of_exercise = !steps[..i].iter().any(|s| (s.block, s.exercise) == key);
            steps[i].last_of_exercise = !steps[i + 1..].iter().any(|s| (s.block, s.exercise) == key);
        }
        steps
    }

    /// Start from Ready (the first step begins).
    pub fn start(&mut self, now_ms: u64) -> Vec<Event> {
        self.seen(now_ms);
        let mut ev = Vec::new();
        if self.stage != Stage::Ready {
            return ev;
        }
        self.started_ms = Some(now_ms);
        match self.first_pending() {
            Some(i) => self.begin(i, now_ms, &mut ev),
            None => self.finish(now_ms, &mut ev),
        }
        ev
    }

    /// Advance the clock: countdowns, auto-finish of timed work, rest ends.
    /// Each Event is returned once, at the tick that crosses its moment.
    pub fn tick(&mut self, now_ms: u64) -> Vec<Event> {
        self.seen(now_ms);
        let mut ev = Vec::new();
        if self.paused_at.is_some() {
            return ev;
        }
        // Each pass handles one countdown; a late tick runs through several,
        // each transition at the moment it was due.
        while self.counting() {
            let end = self.until_ms;
            self.fire_cues(end.min(now_ms), now_ms, &mut ev);
            if now_ms < end {
                break;
            }
            match self.stage {
                Stage::GetReady => self.go(end, &mut ev),
                Stage::Work => {
                    let secs = self.worked_secs(end);
                    self.complete(end, None, Some(secs), None, &mut ev);
                }
                Stage::Rest => self.end_rest(end, &mut ev),
                Stage::Ready | Stage::Done => break,
            }
        }
        ev
    }

    /// Done with the current set (reps work; also ends timed work early). Logs
    /// `reps` (default: the top of the range) and `load` (default: the plan's).
    /// During a rest: skips the rest (same as `skip_rest`). During get-ready:
    /// starts the work now. Before the start: starts.
    pub fn done(&mut self, now_ms: u64, reps: Option<u16>, load: Option<f32>) -> Vec<Event> {
        let mut ev = self.tick(now_ms);
        self.unpause(now_ms, &mut ev);
        match self.stage {
            Stage::Ready => ev.extend(self.start(now_ms)),
            Stage::GetReady => self.go(now_ms, &mut ev),
            Stage::Work => {
                let (reps, secs) = match self.steps[self.cur].work {
                    Work::Reps { max, .. } => (Some(reps.unwrap_or(max)), None),
                    Work::Time { .. } => (None, Some(self.worked_secs(now_ms))),
                };
                self.complete(now_ms, reps, secs, load, &mut ev);
            }
            Stage::Rest => self.end_rest(now_ms, &mut ev),
            Stage::Done => {}
        }
        ev
    }

    /// Skip the current set (logged as skipped), no rest after it. During a
    /// rest: skips the set coming up; the rest goes on.
    pub fn skip(&mut self, now_ms: u64) -> Vec<Event> {
        let mut ev = self.tick(now_ms);
        self.unpause(now_ms, &mut ev);
        if self.stage == Stage::Ready {
            ev.extend(self.start(now_ms));
        }
        match self.stage {
            Stage::GetReady | Stage::Work => {
                let cur = self.cur;
                self.skip_steps(&[cur], now_ms);
                self.ask_if_exhausted(cur, &mut ev);
                self.advance(now_ms, false, &mut ev);
            }
            Stage::Rest => {
                if let Some(next) = self.first_pending() {
                    self.skip_steps(&[next], now_ms);
                    self.ask_if_exhausted(next, &mut ev);
                }
                if self.first_pending().is_none() {
                    self.finish(now_ms, &mut ev);
                }
            }
            Stage::Ready | Stage::Done => {}
        }
        ev
    }

    /// Skip the rest of the current exercise (every remaining set of it).
    /// During a rest: the exercise coming up.
    pub fn skip_exercise(&mut self, now_ms: u64) -> Vec<Event> {
        let mut ev = self.tick(now_ms);
        self.unpause(now_ms, &mut ev);
        if self.stage == Stage::Ready {
            ev.extend(self.start(now_ms));
        }
        let Some(focus) = self.focus() else { return ev };
        let key = self.key(focus);
        let left: Vec<usize> =
            (0..self.steps.len()).filter(|&i| self.marks[i] == Mark::Pending && self.key(i) == key).collect();
        self.skip_steps(&left, now_ms);
        self.ask_if_exhausted(focus, &mut ev);
        match self.stage {
            Stage::GetReady | Stage::Work => self.advance(now_ms, false, &mut ev),
            Stage::Rest if self.first_pending().is_none() => self.finish(now_ms, &mut ev),
            _ => {}
        }
        ev
    }

    pub fn skip_rest(&mut self, now_ms: u64) -> Vec<Event> {
        let mut ev = self.tick(now_ms);
        if self.stage == Stage::Rest {
            self.unpause(now_ms, &mut ev);
            self.end_rest(now_ms, &mut ev);
        }
        ev
    }

    /// Lengthen the current rest (or the next one, during work) by `secs`.
    pub fn add_rest(&mut self, now_ms: u64, secs: u16) -> Vec<Event> {
        let ev = self.tick(now_ms);
        match self.stage {
            Stage::Rest => {
                let ms = u64::from(secs) * 1000;
                self.until_ms += ms;
                self.total_ms += ms;
            }
            Stage::GetReady | Stage::Work => self.extra_rest = self.extra_rest.saturating_add(secs),
            Stage::Ready | Stage::Done => {}
        }
        ev
    }

    pub fn pause(&mut self, now_ms: u64) -> Vec<Event> {
        let mut ev = self.tick(now_ms);
        if self.active() && self.paused_at.is_none() {
            self.paused_at = Some(now_ms);
            ev.push(Event::Paused);
        }
        ev
    }

    /// Countdowns continue from where they stood.
    pub fn resume(&mut self, now_ms: u64) -> Vec<Event> {
        let mut ev = self.tick(now_ms);
        self.unpause(now_ms, &mut ev);
        ev
    }

    /// How the just-finished exercise felt (a second rating replaces the first).
    pub fn rate(&mut self, exercise_name: &str, effort: Effort) {
        match self.efforts.iter_mut().find(|(name, _)| name == exercise_name) {
            Some(entry) => entry.1 = effort,
            None => self.efforts.push((exercise_name.to_string(), effort)),
        }
    }

    /// Change the reps/load the next sets of the current exercise default to
    /// (the set being worked included; during a rest, the exercise coming
    /// up). A load of 0 means bodyweight. Reps apply to reps work only.
    pub fn set_target(&mut self, reps: Option<u16>, load: Option<f32>) {
        let Some(focus) = self.focus() else { return };
        let key = self.key(focus);
        for i in 0..self.steps.len() {
            if self.marks[i] != Mark::Pending || self.key(i) != key {
                continue;
            }
            let step = &mut self.steps[i];
            if let (Some(r), Work::Reps { .. }) = (reps, step.work) {
                step.work = Work::Reps { min: r, max: r };
            }
            if let Some(l) = load {
                step.load = (l > 0.0).then_some(l);
            }
        }
    }

    pub fn view(&self, now_ms: u64) -> View {
        let t = self.paused_at.unwrap_or(now_ms);
        let phase = if self.paused_at.is_some() {
            Phase::Paused
        } else {
            match self.stage {
                Stage::Ready => Phase::Ready,
                Stage::GetReady => Phase::GetReady { until_ms: self.until_ms },
                Stage::Work => Phase::Work { until_ms: self.counting().then_some(self.until_ms) },
                Stage::Rest => Phase::Rest { until_ms: self.until_ms },
                Stage::Done => Phase::Done,
            }
        };
        let (secs_left, secs_total) = if self.counting() {
            (Some(ceil_secs(self.until_ms.saturating_sub(t))), Some(ceil_secs(self.total_ms)))
        } else {
            (None, None)
        };
        let finished = self.marks.iter().filter(|m| **m != Mark::Pending).count();
        let progress = if self.steps.is_empty() { 1.0 } else { finished as f32 / self.steps.len() as f32 };
        let focus = self.focus();
        let mut view = View {
            phase,
            step: focus,
            block_name: String::new(),
            exercise_name: String::new(),
            cue: String::new(),
            set_words: String::new(),
            target_words: String::new(),
            secs_left,
            secs_total,
            progress,
            next_words: None,
            elapsed_secs: (self.elapsed_ms(now_ms) / 1000) as u32,
        };
        if let Some(i) = focus {
            let step = &self.steps[i];
            let block = &self.plan.blocks[step.block];
            let ex = self.exercise(i);
            view.block_name = block.name.clone();
            view.exercise_name = ex.name.clone();
            view.cue = ex.cue.clone();
            view.set_words = set_words(step, block.kind);
            view.target_words = target_words(step, ex, self.units);
            view.next_words = self
                .pending_after(i)
                .map(|n| format!("Next: {} \u{b7} {}", self.exercise(n).name, target_words(&self.steps[n], self.exercise(n), self.units)));
        }
        view
    }

    pub fn finished(&self) -> bool {
        self.stage == Stage::Done
    }

    /// The wall clock reads `wall_ms` at `now_ms`: stamps from here on are
    /// told in it (call before `log` and `snapshot`).
    pub fn set_wall(&mut self, now_ms: u64, wall_ms: u64) {
        self.seen(now_ms);
        self.wall_shift = wall_ms as i64 - now_ms as i64;
    }

    fn to_wall(&self, t: u64) -> u64 {
        (t as i64).saturating_add(self.wall_shift).max(0) as u64
    }

    /// The sets with their stamps in wall time.
    fn wall_sets(&self) -> Vec<SetLog> {
        self.sets.iter().map(|x| SetLog { at_ms: self.to_wall(x.at_ms), ..x.clone() }).collect()
    }

    /// The log so far; `completed` when every step was done or skipped.
    /// Its stamps are wall time (`set_wall`).
    pub fn log(&self, now_ms: u64) -> SessionLog {
        SessionLog {
            plan_id: self.plan.id.clone(),
            title: self.plan.title.clone(),
            focus: self.plan.ask.focus,
            started_ms: self.to_wall(self.started_ms.unwrap_or(now_ms)),
            ended_ms: self.to_wall(self.ended_ms.unwrap_or(now_ms)),
            sets: self.wall_sets(),
            efforts: self.efforts.clone(),
            completed: self.stage == Stage::Done,
            units: self.units,
            debrief: None,
        }
    }

    /// For saving mid-workout (/data/trainer/live.json) and resuming after a restart.
    pub fn snapshot(&self) -> serde_json::Value {
        let reference = self.paused_at.unwrap_or(self.last_ms);
        let snap = Snapshot {
            v: SNAPSHOT_VERSION,
            plan_id: self.plan.id.clone(),
            stage: self.stage,
            paused: self.paused_at.is_some(),
            cur: self.cur,
            left_ms: self.until_ms.saturating_sub(reference),
            total_ms: self.total_ms,
            cued_left_ms: self.until_ms.saturating_sub(self.cued_ms),
            extra_rest: self.extra_rest,
            marks: self.marks.clone(),
            begun: self.begun.clone(),
            last_block: self.last_block,
            targets: self.steps.iter().map(|s| (s.work, s.load)).collect(),
            sets: self.wall_sets(),
            efforts: self.efforts.clone(),
            started_ms: self.started_ms.map(|t| self.to_wall(t)),
            ended_ms: self.ended_ms.map(|t| self.to_wall(t)),
            elapsed_ms: self.elapsed_ms(reference),
        };
        serde_json::to_value(snap).unwrap_or_default()
    }

    /// The session a snapshot saved, its countdowns continuing from `now_ms`
    /// (the time the app was down does not count). None when the snapshot
    /// does not belong to this plan or is damaged.
    pub fn restore(plan: Plan, snapshot: &serde_json::Value, now_ms: u64) -> Option<Session> {
        Session::restore_at(plan, snapshot, now_ms, now_ms)
    }

    /// `restore` when the wall clock reads `wall_ms` at `now_ms`: the
    /// snapshot's wall stamps come back on the steady clock. Countdowns do not
    /// depend on it (they are durations), and the time since the stamps, the
    /// app's downtime included, is told by the wall.
    pub fn restore_at(plan: Plan, snapshot: &serde_json::Value, now_ms: u64, wall_ms: u64) -> Option<Session> {
        let snap: Snapshot = Snapshot::deserialize(snapshot).ok()?;
        let mut s = Session::new(plan, now_ms);
        let shift = wall_ms as i64 - now_ms as i64;
        s.wall_shift = shift;
        let steady = |t: u64| (t as i64).saturating_sub(shift).max(0) as u64;
        let n = s.steps.len();
        let fits = snap.v == SNAPSHOT_VERSION
            && snap.plan_id == s.plan.id
            && snap.marks.len() == n
            && snap.begun.len() == n
            && snap.targets.len() == n
            && (snap.cur < n || n == 0)
            && snap.last_block.is_none_or(|b| b < s.plan.blocks.len());
        if !fits {
            return None;
        }
        for (step, (work, load)) in s.steps.iter_mut().zip(snap.targets) {
            step.work = work;
            step.load = load;
        }
        s.stage = snap.stage;
        s.cur = snap.cur;
        s.until_ms = now_ms + snap.left_ms;
        s.total_ms = snap.total_ms;
        s.cued_ms = s.until_ms.saturating_sub(snap.cued_left_ms);
        s.extra_rest = snap.extra_rest;
        s.marks = snap.marks;
        s.begun = snap.begun;
        s.last_block = snap.last_block;
        s.sets = snap.sets.into_iter().map(|x| SetLog { at_ms: steady(x.at_ms), ..x }).collect();
        s.efforts = snap.efforts;
        s.started_ms = snap.started_ms.map(steady);
        s.ended_ms = snap.ended_ms.map(steady);
        s.paused_at = snap.paused.then_some(now_ms);
        // Count the time the app was down as paused, so elapsed time carries on.
        let end = s.ended_ms.unwrap_or(now_ms);
        s.paused_ms = s.started_ms.map_or(0, |started| end.saturating_sub(started).saturating_sub(snap.elapsed_ms));
        Some(s)
    }

    /// When the next tick matters (the next countdown second), for the event loop's timeout.
    pub fn next_due_ms(&self, now_ms: u64) -> Option<u64> {
        if self.paused_at.is_some() || !self.counting() {
            return None;
        }
        let left = self.until_ms.saturating_sub(now_ms);
        if left == 0 {
            return Some(now_ms);
        }
        Some(self.until_ms - (left - 1) / 1000 * 1000)
    }

    /// The step being worked, or during a rest the one just finished.
    pub fn current_step(&self) -> Option<usize> {
        matches!(self.stage, Stage::GetReady | Stage::Work | Stage::Rest).then_some(self.cur)
    }

    /// Sets done so far (not skipped).
    pub fn sets_done(&self) -> usize {
        self.marks.iter().filter(|m| **m == Mark::Done).count()
    }

    fn seen(&mut self, now_ms: u64) {
        self.last_ms = self.last_ms.max(now_ms);
    }

    fn exercise(&self, i: usize) -> &Exercise {
        let step = &self.steps[i];
        &self.plan.blocks[step.block].exercises[step.exercise]
    }

    fn key(&self, i: usize) -> (usize, usize) {
        (self.steps[i].block, self.steps[i].exercise)
    }

    fn first_pending(&self) -> Option<usize> {
        self.marks.iter().position(|m| *m == Mark::Pending)
    }

    fn pending_after(&self, i: usize) -> Option<usize> {
        (i + 1..self.steps.len()).find(|&j| self.marks[j] == Mark::Pending)
    }

    /// The step the screen and `set_target` are about.
    fn focus(&self) -> Option<usize> {
        match self.stage {
            Stage::GetReady | Stage::Work => Some(self.cur),
            Stage::Ready | Stage::Rest => self.first_pending(),
            Stage::Done => None,
        }
    }

    fn active(&self) -> bool {
        matches!(self.stage, Stage::GetReady | Stage::Work | Stage::Rest)
    }

    /// A countdown is running (get-ready, timed work or rest).
    fn counting(&self) -> bool {
        match self.stage {
            Stage::GetReady | Stage::Rest => true,
            Stage::Work => self.steps[self.cur].work.is_timed(),
            Stage::Ready | Stage::Done => false,
        }
    }

    fn elapsed_ms(&self, now_ms: u64) -> u64 {
        let Some(started) = self.started_ms else { return 0 };
        let end = self.ended_ms.or(self.paused_at).unwrap_or(now_ms);
        end.saturating_sub(started).saturating_sub(self.paused_ms)
    }

    fn countdown(&mut self, at: u64, len_ms: u64) {
        self.until_ms = at + len_ms;
        self.total_ms = len_ms;
        // A cue at the very start (the get-ready's first count) still fires.
        self.cued_ms = at.saturating_sub(1);
    }

    /// Timed work's full length: both sides for per-side work.
    fn work_ms(&self, i: usize) -> u64 {
        match self.steps[i].work {
            Work::Time { secs } => u64::from(secs) * 1000 * if self.exercise(i).per_side { 2 } else { 1 },
            Work::Reps { .. } => 0,
        }
    }

    /// Seconds of the current timed set worked by `at` (per side for per-side work).
    fn worked_secs(&self, at: u64) -> u16 {
        let worked = self.total_ms.saturating_sub(self.until_ms.saturating_sub(at));
        let per = if self.exercise(self.cur).per_side { 2 } else { 1 };
        ((worked + 500 * per) / (1000 * per)).min(u64::from(u16::MAX)) as u16
    }

    /// The current countdown's cue moments, in order.
    fn cues(&self) -> Vec<(u64, Event)> {
        let mut cues = Vec::new();
        let until = self.until_ms;
        let total = self.total_ms;
        let at = |left_ms: u64| until.saturating_sub(left_ms);
        match self.stage {
            Stage::GetReady => {
                for k in (1..=5u8).rev() {
                    if u64::from(k) * 1000 <= total {
                        cues.push((at(u64::from(k) * 1000), Event::Count { secs: k }));
                    }
                }
            }
            Stage::Work if self.counting() => {
                let secs = total / 1000;
                if self.exercise(self.cur).per_side && secs >= 2 {
                    cues.push((at(secs / 2 * 1000), Event::Halfway));
                } else if secs >= 30 {
                    cues.push((at(secs / 2 * 1000), Event::Halfway));
                }
                if secs >= 30 {
                    cues.push((at(10_000), Event::TenLeft));
                }
                for k in (1..=3u8).rev() {
                    if u64::from(k) < secs {
                        cues.push((at(u64::from(k) * 1000), Event::Count { secs: k }));
                    }
                }
            }
            Stage::Rest if total >= 30_000 => cues.push((at(10_000), Event::RestTen)),
            _ => {}
        }
        cues.sort_by_key(|(m, _)| *m);
        cues
    }

    /// Emit the cues due in (cued, upto], dropping stale ones and keeping
    /// only the latest of several counts.
    fn fire_cues(&mut self, upto: u64, now_ms: u64, ev: &mut Vec<Event>) {
        let mut fired: Vec<Event> = Vec::new();
        for (moment, event) in self.cues() {
            if moment > self.cued_ms && moment <= upto && now_ms - moment <= STALE_MS {
                if matches!(event, Event::Count { .. }) {
                    fired.retain(|e| !matches!(e, Event::Count { .. }));
                }
                fired.push(event);
            }
        }
        self.cued_ms = self.cued_ms.max(upto);
        ev.extend(fired);
    }

    fn begin(&mut self, i: usize, at: u64, ev: &mut Vec<Event>) {
        let block = self.steps[i].block;
        if self.last_block.is_some_and(|b| b != block) {
            ev.push(Event::NewBlock { block });
        }
        self.last_block = Some(block);
        let key = self.key(i);
        let first = !(0..self.steps.len()).any(|j| self.begun[j] && self.key(j) == key);
        self.begun[i] = true;
        self.cur = i;
        ev.push(Event::Begin { step: i, first });
        if self.steps[i].work.is_timed() {
            self.stage = Stage::GetReady;
            self.countdown(at, if first { FIRST_GET_READY_MS } else { GET_READY_MS });
            // The short get-ready's first count is due at once.
            self.fire_cues(at, self.last_ms.max(at), ev);
        } else {
            self.stage = Stage::Work;
        }
    }

    fn go(&mut self, at: u64, ev: &mut Vec<Event>) {
        self.stage = Stage::Work;
        self.countdown(at, self.work_ms(self.cur));
        ev.push(Event::Go);
    }

    /// The current set is done: log it, then rest or move on.
    fn complete(&mut self, at: u64, reps: Option<u16>, secs: Option<u16>, load: Option<f32>, ev: &mut Vec<Event>) {
        let cur = self.cur;
        self.marks[cur] = Mark::Done;
        let step = &self.steps[cur];
        let log = SetLog {
            block: step.block,
            exercise: step.exercise,
            name: self.exercise(cur).name.clone(),
            set: step.set,
            target: step.work,
            reps,
            secs,
            load: load.or(step.load),
            skipped: false,
            at_ms: at,
        };
        self.sets.push(log);
        self.ask_if_exhausted(cur, ev);
        self.advance(at, true, ev);
    }

    fn skip_steps(&mut self, steps: &[usize], at: u64) {
        for &i in steps {
            if self.marks[i] != Mark::Pending {
                continue;
            }
            self.marks[i] = Mark::Skipped;
            let step = &self.steps[i];
            let log = SetLog {
                block: step.block,
                exercise: step.exercise,
                name: self.exercise(i).name.clone(),
                set: step.set,
                target: step.work,
                reps: None,
                secs: None,
                load: None,
                skipped: true,
                at_ms: at,
            };
            self.sets.push(log);
        }
    }

    /// Ask how an exercise felt once its last set is behind it, if any set of
    /// it was done (warm-up and cool-down are not asked about).
    fn ask_if_exhausted(&self, i: usize, ev: &mut Vec<Event>) {
        let key = self.key(i);
        if matches!(self.plan.blocks[key.0].kind, BlockKind::Warmup | BlockKind::Cooldown) {
            return;
        }
        let same = || (0..self.steps.len()).filter(|&j| self.key(j) == key);
        if same().all(|j| self.marks[j] != Mark::Pending) && same().any(|j| self.marks[j] == Mark::Done) {
            ev.push(Event::HowWasIt { exercise_name: self.exercise(i).name.clone() });
        }
    }

    /// After the current step: its rest (when `rest` and it has one), the
    /// next step, or the end.
    fn advance(&mut self, at: u64, rest: bool, ev: &mut Vec<Event>) {
        let extra = std::mem::take(&mut self.extra_rest);
        let Some(next) = self.first_pending() else {
            self.finish(at, ev);
            return;
        };
        // Steps skipped ahead of time keep their rests: a superset whose
        // last exercise was dropped still rests between rounds.
        let skipped_rest = (self.cur + 1..next.max(self.cur + 1))
            .filter(|&j| self.marks[j] == Mark::Skipped)
            .map(|j| self.steps[j].rest_secs)
            .max()
            .unwrap_or(0);
        let secs = if rest { self.steps[self.cur].rest_secs.max(skipped_rest).saturating_add(extra) } else { 0 };
        if secs > 0 {
            self.stage = Stage::Rest;
            self.countdown(at, u64::from(secs) * 1000);
            ev.push(Event::Rest { secs, next: Some(next) });
        } else {
            self.begin(next, at, ev);
        }
    }

    fn end_rest(&mut self, at: u64, ev: &mut Vec<Event>) {
        match self.first_pending() {
            Some(next) => self.begin(next, at, ev),
            None => self.finish(at, ev),
        }
    }

    fn finish(&mut self, at: u64, ev: &mut Vec<Event>) {
        self.stage = Stage::Done;
        self.ended_ms = Some(at);
        self.paused_at = None;
        ev.push(Event::Finished);
    }

    fn unpause(&mut self, now_ms: u64, ev: &mut Vec<Event>) {
        if let Some(at) = self.paused_at.take() {
            let d = now_ms.saturating_sub(at);
            self.until_ms += d;
            self.cued_ms += d;
            self.paused_ms += d;
            ev.push(Event::Resumed);
        }
    }
}

fn ceil_secs(ms: u64) -> u32 {
    ms.div_ceil(1000) as u32
}

/// "Set 2 of 4" / "Round 1 of 3"; empty for a single set.
fn set_words(step: &Step, kind: BlockKind) -> String {
    if step.of <= 1 {
        return String::new();
    }
    let word = if matches!(kind, BlockKind::Superset | BlockKind::Circuit) { "Round" } else { "Set" };
    format!("{word} {} of {}", step.set, step.of)
}

/// "10 reps · 35 lb", "8–10 each side", "45 s", "30 s each side".
fn target_words(step: &Step, ex: &Exercise, units: Units) -> String {
    let mut words = match step.work {
        Work::Reps { min, max } if ex.per_side && min == max => format!("{max} each side"),
        Work::Reps { min, max } if ex.per_side => format!("{min}\u{2013}{max} each side"),
        Work::Reps { min: 1, max: 1 } => "1 rep".to_string(),
        work @ Work::Reps { .. } => work.label(),
        work @ Work::Time { .. } if ex.per_side => format!("{} each side", work.label()),
        work @ Work::Time { .. } => work.label(),
    };
    if let Some(load) = step.load {
        words.push_str(&format!(" \u{b7} {} {}", load_number(load), units.word()));
    }
    words
}

/// 35 → "35", 22.5 → "22.5", 21.25 → "21.25".
pub fn load_number(load: f32) -> String {
    if (load - load.round()).abs() < 0.005 {
        format!("{:.0}", load)
    } else {
        format!("{:.2}", load).trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::model::{Ask, Block, Source};

    pub fn ex(name: &str, sets: u8, work: Work, load: Option<f32>, rest: u16) -> Exercise {
        Exercise {
            name: name.into(),
            key: None,
            sets,
            work,
            load,
            per_side: false,
            rest_secs: rest,
            cue: format!("{name} cue."),
            rpe: None,
        }
    }

    pub fn reps(n: u16) -> Work {
        Work::Reps { min: n, max: n }
    }

    pub fn secs(n: u16) -> Work {
        Work::Time { secs: n }
    }

    pub fn block(name: &str, kind: BlockKind, rounds: u8, round_rest: u16, exercises: Vec<Exercise>) -> Block {
        Block { name: name.into(), kind, rounds, round_rest_secs: round_rest, exercises }
    }

    pub fn plan(blocks: Vec<Block>) -> Plan {
        Plan {
            id: "p1".into(),
            title: "Test day".into(),
            summary: String::new(),
            minutes: 30,
            intensity: 3,
            blocks,
            source: Source::Local,
            created_ms: 0,
            ask: Ask::default(),
        }
    }

    /// Warm-up (timed), straight squats and push-ups, a superset, a timed
    /// per-side circuit, cool-down.
    pub fn full_plan() -> Plan {
        let mut side_plank = ex("Side plank", 1, secs(20), None, 10);
        side_plank.per_side = true;
        let mut lunge = ex("Reverse lunge", 1, Work::Reps { min: 8, max: 10 }, Some(20.0), 15);
        lunge.per_side = true;
        plan(vec![
            block("Warm-up", BlockKind::Warmup, 1, 0, vec![ex("Jumping jacks", 1, secs(30), None, 0)]),
            block(
                "Strength",
                BlockKind::Straight,
                1,
                0,
                vec![ex("Goblet squat", 3, reps(10), Some(35.0), 90), ex("Push-up", 2, reps(12), None, 60)],
            ),
            block(
                "Superset",
                BlockKind::Superset,
                2,
                75,
                vec![ex("Dumbbell row", 1, reps(10), Some(22.5), 0), lunge],
            ),
            block(
                "Finisher",
                BlockKind::Circuit,
                2,
                45,
                vec![ex("Plank", 1, secs(40), None, 15), side_plank, ex("Mountain climbers", 1, secs(30), None, 15)],
            ),
            block("Cool-down", BlockKind::Cooldown, 1, 0, vec![ex("Child's pose", 1, secs(45), None, 0)]),
        ])
    }

    /// Runs a session to the end: reps sets done when they begin (after
    /// `reps_ms` of work), ticks every `dt` ms. Returns every event with its time.
    pub fn run(s: &mut Session, start: u64, dt: u64, reps_ms: u64) -> Vec<(u64, Event)> {
        let mut out: Vec<(u64, Event)> = s.start(start).into_iter().map(|e| (start, e)).collect();
        let mut t = start;
        let mut work_since = start;
        let mut guard = 0;
        while !s.finished() {
            guard += 1;
            assert!(guard < 1_000_000, "the session never finished");
            t += dt;
            let mut ev = s.tick(t);
            if matches!(s.view(t).phase, Phase::Work { until_ms: None }) {
                if t - work_since >= reps_ms {
                    ev.extend(s.done(t, None, None));
                }
            } else {
                work_since = t;
            }
            if ev.iter().any(|e| matches!(e, Event::Begin { .. })) {
                work_since = t;
            }
            out.extend(ev.into_iter().map(|e| (t, e)));
        }
        out
    }

    fn count(events: &[(u64, Event)], f: impl Fn(&Event) -> bool) -> usize {
        events.iter().filter(|(_, e)| f(e)).count()
    }

    #[test]
    fn flattens_straight_superset_and_circuit_blocks() {
        let p = full_plan();
        let steps = Session::steps(&p);
        // 1 warm-up + 3 + 2 straight + 2x2 superset + 2x3 circuit + 1 cool-down.
        assert_eq!(steps.len(), 1 + 5 + 4 + 6 + 1);
        let keys: Vec<(usize, usize, u8)> = steps.iter().map(|s| (s.block, s.exercise, s.set)).collect();
        assert_eq!(&keys[6..10], &[(2, 0, 1), (2, 1, 1), (2, 0, 2), (2, 1, 2)]);
        // Warm-up's last step: 60 s to the next block.
        assert_eq!(steps[0].rest_secs, 60);
        // Straight: rest after each set, the block's last gets the block rest.
        assert_eq!(steps.iter().skip(1).take(5).map(|s| s.rest_secs).collect::<Vec<_>>(), vec![90, 90, 90, 60, 60]);
        // Superset: the in-round rest, then the round rest, then the block rest.
        assert_eq!(steps[6..10].iter().map(|s| s.rest_secs).collect::<Vec<_>>(), vec![0, 75, 0, 60]);
        // Circuit into the cool-down: no block rest.
        assert_eq!(steps[10..16].iter().map(|s| s.rest_secs).collect::<Vec<_>>(), vec![15, 10, 45, 15, 10, 0]);
        // The very last step: no rest.
        assert_eq!(steps[16].rest_secs, 0);
        assert!(steps[1].first_of_exercise && !steps[2].first_of_exercise);
        assert!(steps[3].last_of_exercise && !steps[2].last_of_exercise);
        assert!(steps[6].first_of_exercise && steps[8].last_of_exercise && !steps[8].first_of_exercise);
        assert_eq!((steps[8].set, steps[8].of), (2, 2));
        assert_eq!(steps[7].load, Some(20.0));
    }

    #[test]
    fn a_whole_workout_at_100ms_ticks() {
        let mut s = Session::new(full_plan(), 1_000);
        let ev = run(&mut s, 1_000, 100, 20_000);
        let n = s.steps.len();
        assert_eq!(count(&ev, |e| matches!(e, Event::Begin { .. })), n);
        assert_eq!(count(&ev, |e| matches!(e, Event::Begin { first: true, .. })), 9);
        assert_eq!(count(&ev, |e| matches!(e, Event::Finished)), 1);
        assert_eq!(ev.last().map(|(_, e)| e.clone()), Some(Event::Finished));
        // Blocks 1..4 each announced once.
        let blocks: Vec<usize> =
            ev.iter().filter_map(|(_, e)| if let Event::NewBlock { block } = e { Some(*block) } else { None }).collect();
        assert_eq!(blocks, vec![1, 2, 3, 4]);
        // Asked about every main exercise, never warm-up or cool-down.
        let asked: Vec<String> = ev
            .iter()
            .filter_map(|(_, e)| if let Event::HowWasIt { exercise_name } = e { Some(exercise_name.clone()) } else { None })
            .collect();
        assert_eq!(
            asked,
            ["Goblet squat", "Push-up", "Dumbbell row", "Reverse lunge", "Plank", "Side plank", "Mountain climbers"]
        );
        // Every timed set: one Go, counts 3-2-1 once each.
        let timed = s.steps.iter().filter(|s| s.work.is_timed()).count();
        assert_eq!(count(&ev, |e| *e == Event::Go), timed);
        assert_eq!(count(&ev, |e| *e == Event::Count { secs: 1 }), timed * 2);
        // Halfway on 30+ s work and on every per-side set; ten left on 30+ s work.
        assert_eq!(count(&ev, |e| *e == Event::Halfway), 1 + 2 + 2 + 2 + 1);
        assert_eq!(count(&ev, |e| *e == Event::TenLeft), 1 + 2 + 2 + 2 + 1);
        let log = s.log(10_000_000);
        assert!(log.completed);
        assert_eq!(log.sets.len(), n);
        assert!(log.sets.iter().all(|l| !l.skipped));
        assert_eq!(log.sets[1].reps, Some(10));
        assert_eq!(log.sets[1].load, Some(35.0));
        assert_eq!(log.sets[0].secs, Some(30));
        // The per-side plank logs seconds per side.
        let side = log.sets.iter().find(|l| l.name == "Side plank");
        assert_eq!(side.and_then(|l| l.secs), Some(20));
        assert_eq!(log.started_ms, 1_000);
        assert!(log.ended_ms > log.started_ms);
        assert_eq!(s.view(log.ended_ms).progress, 1.0);
        assert_eq!(s.view(log.ended_ms).phase, Phase::Done);
    }

    #[test]
    fn events_come_once_at_their_moment() {
        // A 40 s plank: get ready 10 s (first), counts 5..1, go, halfway at
        // 20 s left, ten left, 3-2-1, then the end.
        let mut s = Session::new(plan(vec![block("B", BlockKind::Straight, 1, 0, vec![ex("Plank", 1, secs(40), None, 0)])]), 0);
        let ev = run(&mut s, 0, 100, 0);
        let timeline: Vec<(u64, Event)> = ev.into_iter().collect();
        assert_eq!(
            timeline,
            vec![
                (0, Event::Begin { step: 0, first: true }),
                (5_000, Event::Count { secs: 5 }),
                (6_000, Event::Count { secs: 4 }),
                (7_000, Event::Count { secs: 3 }),
                (8_000, Event::Count { secs: 2 }),
                (9_000, Event::Count { secs: 1 }),
                (10_000, Event::Go),
                (30_000, Event::Halfway),
                (40_000, Event::TenLeft),
                (47_000, Event::Count { secs: 3 }),
                (48_000, Event::Count { secs: 2 }),
                (49_000, Event::Count { secs: 1 }),
                (50_000, Event::HowWasIt { exercise_name: "Plank".into() }),
                (50_000, Event::Finished),
            ]
        );
    }

    #[test]
    fn second_timed_set_gets_a_short_get_ready_with_count_five() {
        let mut s =
            Session::new(plan(vec![block("B", BlockKind::Straight, 1, 0, vec![ex("Hold", 2, secs(10), None, 20)])]), 0);
        s.start(0);
        s.done(0, None, None); // Go now.
        // Counts 3 and 2 are stale; 1 is half a second late.
        assert_eq!(s.tick(9_500), vec![Event::Count { secs: 1 }]);
        assert_eq!(s.tick(10_000), vec![Event::Rest { secs: 20, next: Some(1) }]);
        // A 20 s rest: no ten-seconds cue.
        assert_eq!(s.tick(25_000), vec![]);
        assert_eq!(s.tick(30_000), vec![Event::Begin { step: 1, first: false }, Event::Count { secs: 5 }]);
        assert_eq!(s.tick(30_100), vec![]);
        assert_eq!(s.view(30_100).secs_total, Some(5));
    }

    #[test]
    fn late_ticks_make_every_change_in_order_and_drop_stale_cues() {
        let mut s = Session::new(full_plan(), 0);
        let regular = run(&mut s, 0, 100, 20_000);
        let mut late = Session::new(full_plan(), 0);
        // Irregular, often seconds late ticks.
        let mut ev: Vec<(u64, Event)> = late.start(0).into_iter().map(|e| (0, e)).collect();
        let gaps = [130u64, 2_700, 900, 4_100, 50, 1_000, 7_300, 333, 12_000];
        let (mut t, mut k, mut work_since) = (0u64, 0usize, 0u64);
        while !late.finished() {
            t += gaps[k % gaps.len()];
            k += 1;
            let mut batch = late.tick(t);
            if matches!(late.view(t).phase, Phase::Work { until_ms: None }) && t - work_since >= 20_000 {
                batch.extend(late.done(t, None, None));
            }
            if !matches!(late.view(t).phase, Phase::Work { until_ms: None }) || batch.iter().any(|e| matches!(e, Event::Begin { .. })) {
                work_since = t;
            }
            ev.extend(batch.into_iter().map(|e| (t, e)));
        }
        // State changes are never dropped, and come in the same order.
        let changes = |v: &[(u64, Event)]| -> Vec<Event> {
            v.iter()
                .map(|(_, e)| e.clone())
                .filter(|e| {
                    matches!(
                        e,
                        Event::Begin { .. } | Event::Go | Event::Rest { .. } | Event::NewBlock { .. } | Event::HowWasIt { .. } | Event::Finished
                    )
                })
                .collect()
        };
        assert_eq!(changes(&ev), changes(&regular));
        // Never two counts at once, never a count over a second stale.
        let mut s2 = Session::new(plan(vec![block("B", BlockKind::Straight, 1, 0, vec![ex("Plank", 1, secs(40), None, 0)])]), 0);
        s2.start(0);
        // Asleep through counts 5, 4, 3: only "2" (0.5 s late) is said.
        assert_eq!(s2.tick(8_500), vec![Event::Count { secs: 2 }]);
        // Asleep across go, halfway and ten left: go only.
        assert_eq!(s2.tick(45_000), vec![Event::Go]);
        // Slept through the end of the work: it finished on time.
        let ev = s2.tick(80_000);
        assert_eq!(ev, vec![Event::HowWasIt { exercise_name: "Plank".into() }, Event::Finished]);
        assert_eq!(s2.log(80_000).sets[0].secs, Some(40));
        assert_eq!(s2.log(80_000).ended_ms, 50_000);
    }

    #[test]
    fn a_count_exactly_a_second_late_is_still_said() {
        let mut s = Session::new(plan(vec![block("B", BlockKind::Straight, 1, 0, vec![ex("Plank", 1, secs(40), None, 0)])]), 0);
        s.start(0);
        assert_eq!(s.tick(8_000), vec![Event::Count { secs: 2 }]);
        assert_eq!(s.tick(9_000), vec![Event::Count { secs: 1 }]);
    }

    #[test]
    fn pause_freezes_every_countdown() {
        let mut s =
            Session::new(plan(vec![block("B", BlockKind::Straight, 1, 0, vec![ex("Squat", 2, reps(5), None, 60)])]), 0);
        s.start(0);
        s.done(5_000, None, None);
        assert_eq!(s.view(5_000).secs_left, Some(60));
        assert_eq!(s.pause(20_000), vec![Event::Paused]);
        assert_eq!(s.pause(20_500), vec![]);
        assert_eq!(s.view(500_000).phase, Phase::Paused);
        assert_eq!(s.view(500_000).secs_left, Some(45));
        assert_eq!(s.view(500_000).elapsed_secs, 20);
        assert_eq!(s.tick(500_000), vec![]);
        assert_eq!(s.next_due_ms(500_000), None);
        assert_eq!(s.resume(520_000), vec![Event::Resumed]);
        assert_eq!(s.resume(520_000), vec![]);
        assert_eq!(s.view(520_000).secs_left, Some(45));
        assert_eq!(s.view(520_000).elapsed_secs, 20);
        assert_eq!(s.tick(554_999), vec![]);
        assert_eq!(s.tick(555_000), vec![Event::RestTen]);
        assert_eq!(s.tick(565_000), vec![Event::Begin { step: 1, first: false }]);
    }

    #[test]
    fn done_while_paused_resumes_and_logs() {
        let mut s =
            Session::new(plan(vec![block("B", BlockKind::Straight, 1, 0, vec![ex("Squat", 1, reps(5), None, 0)])]), 0);
        s.start(0);
        s.pause(1_000);
        let ev = s.done(9_000, Some(4), None);
        assert_eq!(ev[0], Event::Resumed);
        assert!(s.finished());
        assert_eq!(s.log(9_000).sets[0].reps, Some(4));
        assert_eq!(s.view(9_000).elapsed_secs, 1);
    }

    #[test]
    fn done_during_get_ready_starts_now_and_timed_done_logs_time_worked() {
        let mut s =
            Session::new(plan(vec![block("B", BlockKind::Straight, 1, 0, vec![ex("Plank", 2, secs(45), None, 30)])]), 0);
        s.start(0);
        assert_eq!(s.done(2_000, None, None), vec![Event::Go]);
        assert_eq!(s.view(2_000).secs_left, Some(45));
        let ev = s.done(2_000 + 31_400, None, None);
        assert_eq!(ev, vec![Event::Rest { secs: 30, next: Some(1) }]);
        assert_eq!(s.log(40_000).sets[0].secs, Some(31));
        assert_eq!(s.log(40_000).sets[0].reps, None);
    }

    #[test]
    fn reps_done_logs_given_or_default_values() {
        let mut s = Session::new(
            plan(vec![block("B", BlockKind::Straight, 1, 0, vec![ex("Row", 3, Work::Reps { min: 8, max: 12 }, Some(40.0), 60)])]),
            0,
        );
        assert_eq!(s.done(0, None, None), vec![Event::Begin { step: 0, first: true }]);
        s.done(10_000, None, None);
        s.done(11_000, None, None); // skips the rest
        s.done(20_000, Some(9), Some(45.0));
        let log = s.log(20_000);
        assert_eq!((log.sets[0].reps, log.sets[0].load), (Some(12), Some(40.0)));
        assert_eq!((log.sets[1].reps, log.sets[1].load), (Some(9), Some(45.0)));
        assert!(!log.completed);
    }

    #[test]
    fn set_target_changes_the_remaining_sets_only() {
        let mut s = Session::new(
            plan(vec![block(
                "B",
                BlockKind::Straight,
                1,
                0,
                vec![ex("Row", 3, reps(10), Some(40.0), 60), ex("Curl", 2, reps(10), Some(20.0), 60)],
            )]),
            0,
        );
        s.start(0);
        s.done(10_000, None, None);
        // During the rest: the next set of rows.
        s.set_target(Some(8), Some(45.0));
        assert_eq!(s.view(10_000).target_words, "8 reps \u{b7} 45 lb");
        s.skip_rest(11_000);
        s.done(20_000, None, None);
        let log = s.log(20_000);
        assert_eq!((log.sets[0].reps, log.sets[0].load), (Some(10), Some(40.0)));
        assert_eq!((log.sets[1].reps, log.sets[1].load), (Some(8), Some(45.0)));
        assert_eq!(s.steps[2].load, Some(45.0));
        assert_eq!(s.steps[3].load, Some(20.0));
        s.skip_rest(21_000);
        s.set_target(None, Some(0.0));
        assert_eq!(s.view(21_000).target_words, "8 reps");
    }

    #[test]
    fn skip_moves_on_without_rest() {
        let mut s =
            Session::new(plan(vec![block("B", BlockKind::Straight, 1, 0, vec![ex("Squat", 3, reps(5), None, 90)])]), 0);
        s.start(0);
        assert_eq!(s.skip(1_000), vec![Event::Begin { step: 1, first: false }]);
        s.done(2_000, None, None);
        // During the rest, skip drops the set coming up; the last set was
        // skipped and one was done, so the coach asks.
        let ev = s.skip(3_000);
        assert_eq!(ev, vec![Event::HowWasIt { exercise_name: "Squat".into() }, Event::Finished]);
        let log = s.log(3_000);
        assert!(log.completed);
        assert_eq!(log.sets.iter().map(|l| l.skipped).collect::<Vec<_>>(), vec![true, false, true]);
    }

    #[test]
    fn skip_exercise_in_a_superset_skips_its_later_rounds() {
        let p = plan(vec![block(
            "SS",
            BlockKind::Superset,
            3,
            60,
            vec![ex("Row", 1, reps(10), None, 0), ex("Press", 1, reps(10), None, 0)],
        )]);
        let mut s = Session::new(p, 0);
        s.start(0);
        s.done(1_000, None, None); // Row r1 -> Press r1 at once (0 s rest)
        let ev = s.skip_exercise(2_000); // Press: every round
        assert_eq!(ev, vec![Event::Begin { step: 2, first: false }]);
        // Row r2: the dropped press's round rest still follows.
        assert_eq!(s.done(3_000, None, None), vec![Event::Rest { secs: 60, next: Some(4) }]);
        let ev = s.done(4_000, None, None); // skip the rest -> Row r3
        assert_eq!(ev, vec![Event::Begin { step: 4, first: false }]);
        let ev = s.done(5_000, None, None);
        assert_eq!(ev, vec![Event::HowWasIt { exercise_name: "Row".into() }, Event::Finished]);
        let log = s.log(5_000);
        assert_eq!(log.sets.iter().filter(|l| l.skipped).count(), 3);
        assert!(log.completed);
    }

    #[test]
    fn skip_exercise_during_rest_skips_the_one_coming_up() {
        let p = plan(vec![block(
            "B",
            BlockKind::Straight,
            1,
            0,
            vec![ex("Squat", 1, reps(5), None, 90), ex("Lunge", 3, reps(5), None, 90), ex("Plank", 1, secs(30), None, 0)],
        )]);
        let mut s = Session::new(p, 0);
        s.start(0);
        assert_eq!(
            s.done(1_000, None, None),
            vec![Event::HowWasIt { exercise_name: "Squat".into() }, Event::Rest { secs: 90, next: Some(1) }]
        );
        assert_eq!(s.view(1_000).exercise_name, "Lunge");
        assert_eq!(s.skip_exercise(2_000), vec![]);
        // Still resting, now before the plank.
        assert_eq!(s.view(2_000).exercise_name, "Plank");
        assert_eq!(s.view(2_000).next_words, None);
        assert_eq!(s.tick(81_000), vec![Event::RestTen]);
        assert_eq!(s.tick(91_000), vec![Event::Begin { step: 4, first: true }]);
    }

    #[test]
    fn skip_rest_and_add_rest() {
        let mut s =
            Session::new(plan(vec![block("B", BlockKind::Straight, 1, 0, vec![ex("Squat", 3, reps(5), None, 60)])]), 0);
        s.start(0);
        // During work: lengthens the rest that follows.
        s.add_rest(500, 30);
        assert_eq!(s.done(1_000, None, None), vec![Event::Rest { secs: 90, next: Some(1) }]);
        // During rest: lengthens this one.
        s.add_rest(2_000, 15);
        assert_eq!(s.view(2_000).secs_left, Some(104));
        assert_eq!(s.view(2_000).secs_total, Some(105));
        assert_eq!(s.skip_rest(3_000), vec![Event::Begin { step: 1, first: false }]);
        assert_eq!(s.skip_rest(3_000), vec![]);
        // The extra time was for that one rest only.
        assert_eq!(s.done(4_000, None, None), vec![Event::Rest { secs: 60, next: Some(2) }]);
        // A rest lengthened after its ten-seconds cue says it again.
        assert_eq!(s.tick(54_000), vec![Event::RestTen]);
        s.add_rest(55_000, 20);
        assert_eq!(s.tick(74_000), vec![Event::RestTen]);
        assert_eq!(s.tick(84_000), vec![Event::Begin { step: 2, first: false }]);
    }

    #[test]
    fn skipping_everything_before_start() {
        let mut s =
            Session::new(plan(vec![block("B", BlockKind::Straight, 1, 0, vec![ex("Squat", 2, reps(5), None, 60)])]), 0);
        let ev = s.skip_exercise(0);
        assert_eq!(ev, vec![Event::Begin { step: 0, first: true }, Event::Finished]);
        assert!(s.log(0).completed);
        let mut empty = Session::new(plan(vec![]), 0);
        assert_eq!(empty.start(0), vec![Event::Finished]);
        assert_eq!(empty.view(0).progress, 1.0);
    }

    #[test]
    fn view_words() {
        let mut s = Session::new(full_plan(), 0);
        let v = s.view(0);
        assert_eq!(v.phase, Phase::Ready);
        assert_eq!(v.step, Some(0));
        assert_eq!(v.exercise_name, "Jumping jacks");
        assert_eq!(v.target_words, "30 s");
        assert_eq!(v.set_words, "");
        assert_eq!(v.next_words.as_deref(), Some("Next: Goblet squat \u{b7} 10 reps \u{b7} 35 lb"));
        s.start(0);
        s.skip(0);
        let v = s.view(0);
        assert_eq!(v.block_name, "Strength");
        assert_eq!(v.set_words, "Set 1 of 3");
        assert_eq!(v.cue, "Goblet squat cue.");
        assert_eq!(v.phase, Phase::Work { until_ms: None });
        assert_eq!(v.secs_left, None);
        assert!((v.progress - 1.0 / 17.0).abs() < 1e-6);
        // Jump to the superset's lunge: per side with a range and a half load.
        for _ in 0..6 {
            s.skip(0);
        }
        let v = s.view(0);
        assert_eq!(v.exercise_name, "Reverse lunge");
        assert_eq!(v.set_words, "Round 1 of 2");
        assert_eq!(v.target_words, "8\u{2013}10 each side \u{b7} 20 lb");
        for _ in 0..4 {
            s.skip(0);
        }
        let v = s.view(0);
        assert_eq!(v.exercise_name, "Side plank");
        assert_eq!(v.target_words, "20 s each side");
        assert_eq!(v.phase, Phase::GetReady { until_ms: 10_000 });
        assert_eq!(v.secs_left, Some(10));
        assert_eq!(load_number(22.5), "22.5");
        assert_eq!(load_number(21.25), "21.25");
        assert_eq!(load_number(35.0), "35");
    }

    #[test]
    fn next_due_is_the_next_whole_second_of_the_countdown() {
        let mut s =
            Session::new(plan(vec![block("B", BlockKind::Straight, 1, 0, vec![ex("Plank", 2, secs(30), None, 30)])]), 1_000);
        assert_eq!(s.next_due_ms(1_000), None);
        s.start(1_000);
        assert_eq!(s.next_due_ms(1_000), Some(2_000));
        assert_eq!(s.next_due_ms(1_250), Some(2_000));
        assert_eq!(s.next_due_ms(1_999), Some(2_000));
        assert_eq!(s.next_due_ms(2_000), Some(3_000));
        // An offset deadline: boundaries count back from it.
        s.done(1_300, None, None);
        assert_eq!(s.next_due_ms(1_300), Some(2_300));
        assert_eq!(s.next_due_ms(31_300), Some(31_300));
        s.pause(2_000);
        assert_eq!(s.next_due_ms(2_000), None);
        s.resume(2_000);
        s.skip(3_000);
        // Reps work or done: nothing to wait for.
        let mut r = Session::new(plan(vec![block("B", BlockKind::Straight, 1, 0, vec![ex("Squat", 1, reps(5), None, 0)])]), 0);
        r.start(0);
        assert_eq!(r.next_due_ms(0), None);
        r.done(1, None, None);
        assert_eq!(r.next_due_ms(1), None);
    }

    #[test]
    fn ticking_at_next_due_hits_every_cue() {
        let mut s = Session::new(full_plan(), 0);
        let regular = run(&mut s, 0, 100, 20_000);
        let mut d = Session::new(full_plan(), 0);
        let mut ev: Vec<Event> = d.start(0);
        let mut t = 0;
        while !d.finished() {
            match d.next_due_ms(t) {
                Some(due) => t = due,
                None => {
                    t += 20_000;
                    ev.extend(d.tick(t));
                    ev.extend(d.done(t, None, None));
                    continue;
                }
            }
            ev.extend(d.tick(t));
        }
        assert_eq!(ev, regular.into_iter().map(|(_, e)| e).collect::<Vec<_>>());
    }

    #[test]
    fn snapshot_restores_mid_rest_and_mid_work() {
        let p = full_plan();
        let mut s = Session::new(p.clone(), 0);
        s.start(0);
        s.skip(0); // warm-up
        s.done(30_000, Some(9), Some(40.0));
        s.tick(45_000); // 75 s of the squat rest left
        let snap = s.snapshot();
        let mut r = Session::restore(p.clone(), &snap, 1_000_000).expect("restores");
        assert_eq!(r.view(1_000_000).phase, Phase::Rest { until_ms: 1_075_000 });
        assert_eq!(r.view(1_000_000).secs_left, Some(75));
        assert_eq!(r.view(1_000_000).elapsed_secs, 45);
        assert_eq!(r.log(1_000_000).sets, s.log(45_000).sets);
        assert_eq!(r.log(1_000_000).started_ms, 0);
        assert_eq!(r.tick(1_065_000), vec![Event::RestTen]);
        assert_eq!(r.tick(1_075_000), vec![Event::Begin { step: 2, first: false }]);
        // Mid timed work, paused, with set_target applied.
        let mut s = Session::new(p.clone(), 0);
        s.start(0);
        s.tick(25_000); // 10 s get-ready, then 15 s into the 30 s of jacks
        s.pause(25_000);
        let r = Session::restore(p.clone(), &s.snapshot(), 9_000_000).expect("restores");
        assert_eq!(r.view(9_000_000).phase, Phase::Paused);
        let mut r = r;
        assert_eq!(r.resume(9_100_000), vec![Event::Resumed]);
        assert_eq!(r.view(9_100_000).secs_left, Some(15));
        // Ten left was not yet due; it comes once, then the counts.
        assert_eq!(r.tick(9_105_000), vec![Event::TenLeft]);
        assert_eq!(r.tick(9_105_100), vec![]);
        // Restores refuse another plan or a damaged snapshot.
        let mut other = p.clone();
        other.id = "p2".into();
        assert!(Session::restore(other, &s.snapshot(), 0).is_none());
        assert!(Session::restore(p.clone(), &serde_json::json!({"v": 1}), 0).is_none());
        // set_target survives.
        let mut s = Session::new(p.clone(), 0);
        s.start(0);
        s.skip(0);
        s.set_target(Some(6), Some(50.0));
        let r = Session::restore(p, &s.snapshot(), 5).expect("restores");
        assert_eq!(r.steps[2].load, Some(50.0));
        assert_eq!(r.steps[2].work, reps(6));
        assert_eq!(r.view(5).phase, Phase::Work { until_ms: None });
    }

    #[test]
    fn the_wall_clock_moves_no_countdown_and_only_stamps_the_log() {
        const W: u64 = 1_700_000_000_000;
        const HOUR: u64 = 3_600_000;
        let p = full_plan();
        let mut s = Session::new(p.clone(), 0);
        s.set_wall(0, W);
        s.start(0);
        s.skip(0); // warm-up
        s.done(30_000, Some(9), Some(40.0));
        s.tick(45_000); // 75 s of the squat rest left
        // SNTP steps the wall an hour ahead mid-rest: nothing on the steady clock moves.
        s.set_wall(45_000, W + 45_000 + HOUR);
        assert_eq!(s.tick(45_000), vec![]);
        assert_eq!(s.view(45_000).secs_left, Some(75));
        assert_eq!(s.view(45_000).elapsed_secs, 45);
        // The log is told in the corrected wall.
        let log = s.log(45_000);
        assert_eq!(log.started_ms, W + HOUR);
        assert_eq!(log.sets.last().unwrap().at_ms, W + HOUR + 30_000);
        // A restart ten minutes later, on a new steady base.
        let base = 1u64 << 42;
        let wall = W + HOUR + 45_000 + 600_000;
        let mut r = Session::restore_at(p, &s.snapshot(), base, wall).expect("restores");
        assert_eq!(r.view(base).secs_left, Some(75));
        assert_eq!(r.view(base).elapsed_secs, 45);
        let log = r.log(base);
        assert_eq!((log.started_ms, log.sets.last().unwrap().at_ms), (W + HOUR, W + HOUR + 30_000));
        assert_eq!(r.tick(base + 65_000), vec![Event::RestTen]);
        r.set_wall(base + 65_000, wall - 2 * HOUR); // and back again
        assert_eq!(r.tick(base + 75_000), vec![Event::Begin { step: 2, first: false }]);
    }

    #[test]
    fn begin_is_announced_in_full_when_no_set_of_it_has_begun() {
        let p = plan(vec![block(
            "B",
            BlockKind::Straight,
            1,
            0,
            vec![ex("Squat", 1, reps(5), None, 60), ex("Lunge", 2, reps(5), Some(10.0), 60)],
        )]);
        let mut s = Session::new(p, 0);
        s.units = Units::Kg;
        s.start(0);
        s.done(1_000, None, None);
        // Skip Lunge set 1 during the rest: set 2 is the first one said.
        assert_eq!(s.skip(2_000), vec![]);
        assert_eq!(s.view(2_000).target_words, "5 reps \u{b7} 10 kg");
        assert_eq!(s.skip_rest(3_000), vec![Event::Begin { step: 2, first: true }]);
        assert_eq!(s.current_step(), Some(2));
        s.rate("Squat", Effort::Easy);
        s.rate("Squat", Effort::Hard);
        s.done(4_000, None, None);
        let log = s.log(4_000);
        assert_eq!(log.efforts, vec![("Squat".to_string(), Effort::Hard)]);
        assert_eq!(log.units, Units::Kg);
        assert_eq!(s.sets_done(), 2);
        assert_eq!(s.current_step(), None);
    }
}
