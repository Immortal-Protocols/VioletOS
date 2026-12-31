//! Load and rep suggestions from what you did before, done on the phone so
//! progress is steady and explainable whoever plans. Double progression:
//! hit the top of the range on every set without "Hard"/"All out" → add one
//! `Units::step` (two for lower-body patterns); missed the bottom of the
//! range twice running, or "All out" → back off ~10%; otherwise repeat.
//! OWNER: planner agent.
use crate::model::{SessionLog, Units, Work};

#[derive(Debug, Clone, PartialEq)]
pub struct Suggestion {
    pub name: String,
    pub load: Option<f32>,
    pub work: Work,
    /// Short words for the plan and the prompt: "Up 5 lb: all sets hit 10 last time".
    pub reason: String,
}

/// The suggestion for an exercise by name (matched loosely, through `library::find`
/// when possible), from `history` newest last. None without history for it.
pub fn suggest(history: &[SessionLog], name: &str, planned: Work, units: Units) -> Option<Suggestion> {
    todo!("{} {name} {planned:?} {units:?}", history.len())
}

/// Suggestions for every exercise seen in the last `sessions` sessions (for the prompt).
pub fn recent(history: &[SessionLog], sessions: usize, units: Units) -> Vec<Suggestion> {
    todo!("{} {sessions} {units:?}", history.len())
}

/// Round a load to what can be loaded (`Units::step`, or 1 kg / 2.5 lb under 10).
pub fn round_load(load: f32, units: Units) -> f32 {
    todo!("{load} {units:?}")
}
