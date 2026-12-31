//! Planning: the prompt and JSON Schema Violet answers (`request`), turning
//! the answer into a checked `Plan` (`parse`), the phone's own planner for
//! when Violet is out of reach (`local`), and quick local changes.
//! OWNER: planner agent.
use crate::model::{Ask, Plan, Profile, SessionLog};

/// What goes to Violet: `violet::agent::Ask::new(&prompt).system(&system).schema(&schema)`.
pub struct Request {
    pub system: String,
    pub prompt: String,
    /// A JSON Schema object, as JSON text (strict: required fields, enums, bounds).
    pub schema: String,
    pub max_tokens: u32,
}

/// Build the request: the profile, today's ask, a history summary and the
/// progression suggestions, with rules (fit the minutes, only the equipment
/// listed, respect limits, warm-up first and cool-down last, rests stated,
/// loads from the suggestions when there are some, one short spoken form cue
/// per exercise, a title and a one-or-two-sentence summary saying what in
/// the history shaped it).
pub fn request(profile: &Profile, ask: &Ask, history: &[SessionLog], now_ms: u64) -> Request {
    todo!("{:?} {:?} {} {now_ms}", profile.goal, ask.focus, history.len())
}

/// Turn Violet's answer (the schema's JSON) into a Plan: clamp every number to
/// sane bounds, drop empty blocks, match names to the library (key, cue and
/// per-side filled in when missing), round loads, compute minutes and intensity.
/// Err with a short reason when nothing usable is left.
pub fn parse(json: &serde_json::Value, profile: &Profile, ask: &Ask, model: &str, now_ms: u64) -> Result<Plan, String> {
    todo!("{json} {:?} {:?} {model} {now_ms}", profile.goal, ask.focus)
}

/// A plan built on the phone from the library: warm-up, 2-3 main blocks by
/// focus and goal, cool-down, fit to the minutes, loads from progression.
/// Deterministic for the same inputs (`seed` varies the picks).
pub fn local(profile: &Profile, ask: &Ask, history: &[SessionLog], now_ms: u64, seed: u64) -> Plan {
    todo!("{:?} {:?} {} {now_ms} {seed}", profile.goal, ask.focus, history.len())
}

/// Estimated minutes: work (reps at ~3 s each, per side doubled; timed as is),
/// rests, ~20 s to move between exercises.
pub fn estimate_minutes(plan: &Plan) -> u16 {
    todo!("{}", plan.title)
}

/// Easier (`harder == false`) or harder, on the phone: sets ±1 on main blocks,
/// loads ±1 step, rests ±15 s, timed work ±10 s. Keeps the same exercises.
pub fn adjust(plan: &Plan, harder: bool, profile: &Profile) -> Plan {
    todo!("{} {harder} {:?}", plan.title, profile.units)
}

/// Swap exercise `exercise` of block `block` for a library entry, keeping sets,
/// work and rest; load cleared unless progression has one.
pub fn swap(plan: &Plan, block: usize, exercise: usize, id: &str, profile: &Profile, history: &[SessionLog]) -> Plan {
    todo!("{} {block} {exercise} {id} {:?} {}", plan.title, profile.units, history.len())
}
