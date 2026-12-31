//! The phone's own exercise library: names, aliases, what each needs, a form
//! cue and sensible defaults. Violet plans with free names; `find` matches
//! them here so the app can fill in cues, per-side and timing, check
//! equipment and limits, and offer swaps. The offline planner
//! (`planner::local`) builds only from this list.
//! OWNER: planner agent.
use crate::model::{Equipment, Limit, Profile};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Pattern {
    Squat,
    Hinge,
    Lunge,
    PushHorizontal,
    PushVertical,
    PullHorizontal,
    PullVertical,
    Core,
    Carry,
    Cardio,
    Mobility,
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub id: &'static str,
    pub name: &'static str,
    /// Other names Violet or people use, lower case.
    pub aliases: &'static [&'static str],
    pub pattern: Pattern,
    /// Needs every one of these (Bodyweight = nothing).
    pub needs: &'static [Equipment],
    /// Hard on these; avoided when the profile lists them.
    pub stresses: &'static [Limit],
    /// 1 easy .. 3 hard.
    pub level: u8,
    pub timed: bool,
    pub per_side: bool,
    pub cue: &'static str,
}

/// Every entry (some 70).
pub fn all() -> &'static [Entry] {
    todo!()
}

/// The entry a free name means (case, plurals, "DB"/"KB", word order tolerated), if any.
pub fn find(name: &str) -> Option<&'static Entry> {
    todo!("{name}")
}

/// Whether the profile can do it: equipment present, no listed limit stressed.
pub fn fits(e: &Entry, p: &Profile) -> bool {
    todo!("{} {:?}", e.id, p.goal)
}

/// Up to `n` swaps for `id` that fit the profile: same pattern first, nearest level.
pub fn alternatives(id: &str, p: &Profile, n: usize) -> Vec<&'static Entry> {
    todo!("{id} {} {n}", p.minutes)
}
