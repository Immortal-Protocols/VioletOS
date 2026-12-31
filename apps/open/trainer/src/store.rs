//! Where Trainer keeps things under /data/trainer: profile.json, plan.json
//! (the current plan), live.json (a workout in progress: plan + session
//! snapshot, written after every set so a restart resumes it), and
//! history.jsonl (history.rs). Writes go to a temporary name, fsync, rename.
//! OWNER: planner agent.
use crate::model::{Plan, Profile, SessionLog};
use std::path::PathBuf;

/// /data/trainer, or $VIOLET_HOST_DATA/trainer on the Mac host; created if missing.
pub fn dir() -> PathBuf {
    todo!()
}
pub fn load_profile() -> Option<Profile> {
    todo!()
}
pub fn save_profile(p: &Profile) {
    todo!("{:?}", p.goal)
}
pub fn load_plan() -> Option<Plan> {
    todo!()
}
pub fn save_plan(p: Option<&Plan>) {
    todo!("{}", p.is_some())
}
pub fn load_live() -> Option<(Plan, serde_json::Value)> {
    todo!()
}
pub fn save_live(live: Option<(&Plan, &serde_json::Value)>) {
    todo!("{}", live.is_some())
}
pub fn load_history() -> Vec<SessionLog> {
    todo!()
}
pub fn append_history(s: &SessionLog) {
    todo!("{}", s.title)
}
