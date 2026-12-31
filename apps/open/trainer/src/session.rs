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
//! the cool-down.
//!
//! Phases of a step: reps work waits for Done; timed work first counts a 5 s
//! "get ready", then counts down `secs` and finishes itself. Then the rest
//! after it counts down and the next step begins by itself.
//! OWNER: session agent.
use crate::model::{Effort, Plan, SessionLog, Work};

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
    /// Timed work only: the 5 s count before it starts. `until_ms`.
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
    /// Timed work: halfway (only for work of 30 s or more).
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

#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub phase: Phase,
    pub step: Option<usize>,
    pub block_name: String,
    pub exercise_name: String,
    pub cue: String,
    /// "Set 2 of 4" / "Round 1 of 3".
    pub set_words: String,
    /// "10 reps · 35 lb", "45 s", "8 each side · 20 lb".
    pub target_words: String,
    /// Seconds left in the current countdown, if any (ceil).
    pub secs_left: Option<u32>,
    /// That countdown's length, for the ring.
    pub secs_total: Option<u32>,
    /// 0..1 through the whole workout, by steps.
    pub progress: f32,
    /// "Next: Push-ups · 12 reps".
    pub next_words: Option<String>,
    pub elapsed_secs: u32,
}

pub struct Session {
    pub plan: Plan,
    pub steps: Vec<Step>,
    // private state ...
}

impl Session {
    pub fn new(plan: Plan, now_ms: u64) -> Session {
        todo!("{} {now_ms}", plan.title)
    }
    /// Flatten a plan into steps (see the module docs).
    pub fn steps(plan: &Plan) -> Vec<Step> {
        todo!("{}", plan.title)
    }
    /// Start from Ready (the first step begins).
    pub fn start(&mut self, now_ms: u64) -> Vec<Event> {
        todo!("{now_ms}")
    }
    /// Advance the clock: countdowns, auto-finish of timed work, rest ends.
    /// Each Event is returned once, at the tick that crosses its moment.
    pub fn tick(&mut self, now_ms: u64) -> Vec<Event> {
        todo!("{now_ms}")
    }
    /// Done with the current set (reps work; also ends timed work early). Logs
    /// `reps` (default: the top of the range) and `load` (default: the plan's).
    /// During a rest: skips the rest (same as `skip_rest`).
    pub fn done(&mut self, now_ms: u64, reps: Option<u16>, load: Option<f32>) -> Vec<Event> {
        todo!("{now_ms} {reps:?} {load:?}")
    }
    /// Skip the current set (logged as skipped), no rest after it.
    pub fn skip(&mut self, now_ms: u64) -> Vec<Event> {
        todo!("{now_ms}")
    }
    /// Skip the rest of the current exercise (every remaining set of it).
    pub fn skip_exercise(&mut self, now_ms: u64) -> Vec<Event> {
        todo!("{now_ms}")
    }
    pub fn skip_rest(&mut self, now_ms: u64) -> Vec<Event> {
        todo!("{now_ms}")
    }
    /// Lengthen the current rest (or the next one, during work) by `secs`.
    pub fn add_rest(&mut self, now_ms: u64, secs: u16) -> Vec<Event> {
        todo!("{now_ms} {secs}")
    }
    pub fn pause(&mut self, now_ms: u64) -> Vec<Event> {
        todo!("{now_ms}")
    }
    /// Countdowns continue from where they stood.
    pub fn resume(&mut self, now_ms: u64) -> Vec<Event> {
        todo!("{now_ms}")
    }
    /// How the just-finished exercise felt.
    pub fn rate(&mut self, exercise_name: &str, effort: Effort) {
        todo!("{exercise_name} {effort:?}")
    }
    /// Change the reps/load the next sets of the current exercise default to.
    pub fn set_target(&mut self, reps: Option<u16>, load: Option<f32>) {
        todo!("{reps:?} {load:?}")
    }
    pub fn view(&self, now_ms: u64) -> View {
        todo!("{now_ms}")
    }
    pub fn finished(&self) -> bool {
        todo!()
    }
    /// The log so far; `completed` when every step was done or skipped.
    pub fn log(&self, now_ms: u64) -> SessionLog {
        todo!("{now_ms}")
    }
    /// For saving mid-workout (/data/trainer/live.json) and resuming after a restart.
    pub fn snapshot(&self) -> serde_json::Value {
        todo!()
    }
    pub fn restore(plan: Plan, snapshot: &serde_json::Value, now_ms: u64) -> Option<Session> {
        todo!("{} {snapshot} {now_ms}", plan.title)
    }
    /// When the next tick matters (the next countdown second), for the event loop's timeout.
    pub fn next_due_ms(&self, now_ms: u64) -> Option<u64> {
        todo!("{now_ms}")
    }
}
