//! Finished sessions: /data/trainer/history.jsonl, one `SessionLog` per line,
//! newest last; plus the numbers the summary and Today show.
//! OWNER: planner agent.
use crate::model::{SessionLog, Units};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Totals {
    pub sets: u32,
    pub reps: u32,
    /// Sum of reps x load, in the session's units.
    pub volume: f32,
    pub minutes: u32,
    pub skipped: u32,
}

/// A new best: heaviest load for a name, or most reps at a load.
#[derive(Debug, Clone, PartialEq)]
pub struct Best {
    pub name: String,
    pub words: String,
}

pub fn totals(s: &SessionLog) -> Totals {
    todo!("{}", s.title)
}

/// The bests in `s` that beat everything in `before`.
pub fn bests(before: &[SessionLog], s: &SessionLog) -> Vec<Best> {
    todo!("{} {}", before.len(), s.title)
}

/// Sessions in the 7 days before `now_ms` (for "2 of 3 this week").
pub fn this_week(history: &[SessionLog], now_ms: u64) -> usize {
    todo!("{} {now_ms}", history.len())
}

/// A compact text of the last `n` sessions for Violet's prompt: date, focus,
/// title, each exercise as "Goblet squat 3x10 @35 lb (Good)". Under ~1500 chars.
pub fn for_prompt(history: &[SessionLog], n: usize, now_ms: u64, units: Units) -> String {
    todo!("{} {n} {now_ms} {units:?}", history.len())
}

/// Parse history.jsonl (bad lines skipped).
pub fn parse(text: &str) -> Vec<SessionLog> {
    todo!("{}", text.len())
}

/// One line for history.jsonl, with its newline.
pub fn line(s: &SessionLog) -> String {
    todo!("{}", s.title)
}
