//! What the coach says. Every line is built here from the plan and the
//! session's events, as plain text, so the full set of lines a workout can
//! need is known before it starts (`lines`), and Violet renders them all
//! while you look at the plan. During the workout nothing waits on the
//! network: `say` picks a line and the audio engine plays its cached clip.
//! Lines are short (under ~14 words), warm and direct, like a good coach in
//! your ear: name, numbers, one cue. Never the same praise twice in a row.
//! OWNER: session agent.
use crate::model::{Plan, Profile};
use crate::session::{Event, Session};

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub text: String,
    /// Cut anything playing (countdowns) rather than queue behind it.
    pub urgent: bool,
    /// Also play this tone with it (or instead, without a clip).
    pub tone: Option<Tone>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// Countdown pip.
    Tick,
    /// Go / work starts.
    Go,
    /// Rest over / set over.
    Done,
    /// Workout finished.
    Finish,
}

/// Every line a session of this plan can say (deduplicated, stable order:
/// the generic ones first, then per exercise), for prerendering.
pub fn lines(plan: &Plan, profile: &Profile) -> Vec<String> {
    todo!("{} {:?}", plan.title, profile.units)
}

/// The generic lines every workout uses (numbers, go, rest words, praise).
pub fn common_lines() -> Vec<String> {
    todo!()
}

/// What to say for an event (None: nothing, or a tone only). Must only return
/// texts that `lines(plan)` lists. `turn` varies praise and phrasing.
pub fn say(event: &Event, session: &Session, profile: &Profile, turn: u32) -> Option<Line> {
    todo!("{event:?} {} {:?} {turn}", session.plan.title, profile.units)
}

/// A load spoken: "35 pounds", "22 and a half kilos".
pub fn spoken_load(load: f32, profile: &Profile) -> String {
    todo!("{load} {:?}", profile.units)
}
