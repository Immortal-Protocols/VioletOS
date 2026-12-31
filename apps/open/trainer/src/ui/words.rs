//! The words the screens and Violet read: loads, set lines, times, dates, the
//! `status` answer of app_api and the debrief prompt. Pure functions, so the
//! screens stay simple and the words are tested here.
use crate::history::{Best, Totals};
use crate::model::{Block, BlockKind, Exercise, SessionLog, Units, Work};
use crate::session::{Phase, View};

/// A number as a person writes it: "35", "22.5".
pub fn num(v: f32) -> String {
    let tenths = (v * 10.0).round() as i64;
    if tenths % 10 == 0 {
        format!("{}", tenths / 10)
    } else {
        format!("{}.{}", tenths / 10, (tenths % 10).abs())
    }
}

/// "35 lb", or "Bodyweight".
pub fn load(load: Option<f32>, units: Units) -> String {
    match load {
        Some(l) => format!("{} {}", num(l), units.word()),
        None => "Bodyweight".into(),
    }
}

/// How many sets an exercise has in its block: its own in straight sets, the block's rounds otherwise.
pub fn sets_of(block: &Block, ex: &Exercise) -> u8 {
    match block.kind {
        BlockKind::Superset | BlockKind::Circuit => block.rounds.max(1),
        _ => ex.sets.max(1),
    }
}

/// One exercise of a plan: "3 × 8–10 reps · 35 lb · rest 90 s".
pub fn exercise_line(block: &Block, ex: &Exercise, units: Units) -> String {
    let mut work = ex.work.label();
    if ex.per_side {
        work.push_str(" each side");
    }
    let mut out = format!("{} \u{d7} {work}", sets_of(block, ex));
    if let Some(l) = ex.load {
        out.push_str(&format!(" \u{b7} {}", load(Some(l), units)));
    }
    if ex.rest_secs > 0 {
        out.push_str(&format!(" \u{b7} rest {}", seconds(ex.rest_secs as u32)));
    }
    out
}

/// What a block is, beside its name: "Superset · 3 rounds", "" for straight sets.
pub fn block_line(block: &Block) -> String {
    let rounds = |kind: &str| {
        let mut s = format!("{kind} \u{b7} {} rounds", block.rounds.max(1));
        if block.round_rest_secs > 0 {
            s.push_str(&format!(" \u{b7} rest {}", seconds(block.round_rest_secs as u32)));
        }
        s
    };
    match block.kind {
        BlockKind::Superset => rounds("Superset"),
        BlockKind::Circuit => rounds("Circuit"),
        _ => String::new(),
    }
}

/// "45 s", "2 min", "1 min 30 s".
pub fn seconds(secs: u32) -> String {
    match (secs / 60, secs % 60) {
        (0, s) => format!("{s} s"),
        (m, 0) => format!("{m} min"),
        (m, s) => format!("{m} min {s} s"),
    }
}

/// A running time: "0:45", "12:04", "1:02:03".
pub fn clock(secs: u32) -> String {
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

/// A big number with thousands marked: "12,450".
pub fn grouped(v: f32) -> String {
    let n = v.round().max(0.0) as u64;
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// "Good morning" by the local hour.
pub fn greeting(hour: u32) -> &'static str {
    match hour {
        4..=11 => "Good morning",
        12..=17 => "Good afternoon",
        _ => "Good evening",
    }
}

/// The local time of `ms` (since 1970) in the phone's zone.
pub fn local(ms: u64, city: usize) -> Option<violet::time::Local<'static>> {
    violet::time::local(violet::time::zone(city), (ms / 1000) as i64)
}

/// "Dec 30, Mon" for a session's day.
pub fn day(ms: u64, city: usize) -> String {
    local(ms, city).map_or_else(String::new, |l| l.date())
}

/// What a finished session was, in one line: "Dec 30, Mon · 32 min · 18 sets".
pub fn session_line(s: &SessionLog, city: usize) -> String {
    let mins = (s.ended_ms.saturating_sub(s.started_ms) / 60_000).max(1);
    let sets = s.sets.iter().filter(|x| !x.skipped).count();
    let mut out = format!("{} \u{b7} {mins} min \u{b7} {sets} sets", day(s.started_ms, city));
    if !s.completed {
        out.push_str(" \u{b7} ended early");
    }
    out
}

/// The `done` payload of app_api: "", "12" or "12,40" (reps, then load).
pub fn parse_done(payload: &str) -> (Option<u16>, Option<f32>) {
    let mut parts = payload.split(|c: char| c == ',' || c.is_whitespace()).filter(|p| !p.is_empty());
    let reps = parts.next().and_then(|r| r.parse::<u16>().ok()).filter(|r| *r <= 500);
    let load = parts.next().and_then(|l| l.parse::<f32>().ok()).filter(|l| l.is_finite() && (0.0..=2000.0).contains(l));
    (reps, load)
}

/// The phase as one word, for `status`.
pub fn phase_word(p: &Phase) -> &'static str {
    match p {
        Phase::Ready => "ready",
        Phase::GetReady { .. } => "get_ready",
        Phase::Work { .. } => "work",
        Phase::Rest { .. } => "rest",
        Phase::Paused => "paused",
        Phase::Done => "done",
    }
}

/// The `status` answer during a workout: compact JSON Violet reads aloud from.
pub fn status_json(v: &View) -> String {
    serde_json::json!({
        "phase": phase_word(&v.phase),
        "exercise": v.exercise_name,
        "set": v.set_words,
        "target": v.target_words,
        "secs_left": v.secs_left,
        "next": v.next_words,
        "progress": (v.progress * 100.0).round() as u32,
        "elapsed_secs": v.elapsed_secs,
    })
    .to_string()
}

/// The `status` answer outside a workout: which screen, and the plan if one is shown.
pub fn idle_json(screen: &str, plan: Option<&str>) -> String {
    serde_json::json!({ "phase": "idle", "screen": screen, "plan": plan }).to_string()
}

/// The agent's JSON as serde's, for `planner::parse`.
pub fn to_serde(j: &violet::agent::Json) -> serde_json::Value {
    use violet::agent::Json;
    match j {
        Json::Null => serde_json::Value::Null,
        Json::Bool(b) => (*b).into(),
        Json::Number(n) => serde_json::Number::from_f64(*n).map_or(serde_json::Value::Null, serde_json::Value::Number),
        Json::String(s) => s.clone().into(),
        Json::Array(a) => a.iter().map(to_serde).collect(),
        Json::Object(o) => serde_json::Value::Object(o.iter().map(|(k, v)| (k.clone(), to_serde(v))).collect()),
    }
}

/// What a planning error means for the user, in one plain sentence.
pub fn fallback_note(code: &str) -> String {
    match code {
        "offline" => "Violet is offline, so this plan is from Trainer's library.".into(),
        "unavailable" => "Violet's model is not available, so this plan is from Trainer's library.".into(),
        "denied" => "Trainer may not ask Violet yet, so this plan is from Trainer's library.".into(),
        "busy" => "Violet is busy, so this plan is from Trainer's library.".into(),
        "timeout" => "Violet took too long, so this plan is from Trainer's library.".into(),
        _ => "Violet could not plan this time, so this plan is from Trainer's library.".into(),
    }
}

/// The question for Violet's few words after a workout.
pub fn debrief_prompt(log: &SessionLog, totals: &Totals, bests: &[Best]) -> String {
    let mins = log.ended_ms.saturating_sub(log.started_ms) / 60_000;
    let mut out = format!(
        "I just finished \"{}\": {mins} min, {} sets, {} reps, {} {} moved, {} skipped{}.\n",
        log.title,
        totals.sets,
        totals.reps,
        grouped(totals.volume),
        log.units.word(),
        totals.skipped,
        if log.completed { "" } else { ", ended early" }
    );
    for (name, effort) in &log.efforts {
        out.push_str(&format!("{name}: felt {}.\n", effort.label().to_lowercase()));
    }
    for b in bests {
        out.push_str(&format!("New best: {} {}.\n", b.name, b.words));
    }
    out.push_str("In two short sentences: what went well, and one thing for next time.");
    out
}

/// What Violet is told she is for the debrief.
pub const DEBRIEF_SYSTEM: &str =
    "You are Violet, a warm, direct strength coach. Answer in at most two short sentences, plain words, no lists, no emoji.";

/// The target of a set while it is done: "10" reps when the range is 8-10.
pub fn top_reps(w: &Work) -> Option<u16> {
    match *w {
        Work::Reps { max, .. } => Some(max),
        Work::Time { .. } => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(kind: BlockKind) -> Block {
        Block { name: "Main".into(), kind, rounds: 3, round_rest_secs: 90, exercises: vec![squat()] }
    }
    fn squat() -> Exercise {
        Exercise {
            name: "Goblet squat".into(),
            key: None,
            sets: 4,
            work: Work::Reps { min: 8, max: 10 },
            load: Some(35.0),
            per_side: false,
            rest_secs: 90,
            cue: String::new(),
            rpe: None,
        }
    }

    #[test]
    fn numbers_and_loads_read_as_written() {
        assert_eq!((num(35.0), num(22.5), num(0.0)), ("35".into(), "22.5".into(), "0".into()));
        assert_eq!(load(Some(22.5), Units::Kg), "22.5 kg");
        assert_eq!(load(None, Units::Lb), "Bodyweight");
        assert_eq!(grouped(12450.4), "12,450");
        assert_eq!(grouped(999.0), "999");
    }

    #[test]
    fn a_plan_line_says_sets_work_load_and_rest() {
        let b = block(BlockKind::Straight);
        assert_eq!(exercise_line(&b, &b.exercises[0], Units::Lb), "4 \u{d7} 8\u{2013}10 reps \u{b7} 35 lb \u{b7} rest 1 min 30 s");
        let s = block(BlockKind::Superset);
        assert!(exercise_line(&s, &s.exercises[0], Units::Lb).starts_with("3 \u{d7}"), "a superset counts its rounds");
        assert_eq!(block_line(&s), "Superset \u{b7} 3 rounds \u{b7} rest 1 min 30 s");
        assert_eq!(block_line(&b), "");
    }

    #[test]
    fn times_read_as_clocks_and_words() {
        assert_eq!((clock(45), clock(724), clock(3723)), ("0:45".into(), "12:04".into(), "1:02:03".into()));
        assert_eq!((seconds(45), seconds(120), seconds(90)), ("45 s".into(), "2 min".into(), "1 min 30 s".into()));
    }

    #[test]
    fn done_payloads_carry_reps_and_load() {
        assert_eq!(parse_done(""), (None, None));
        assert_eq!(parse_done("12"), (Some(12), None));
        assert_eq!(parse_done("12,40"), (Some(12), Some(40.0)));
        assert_eq!(parse_done(" 8 22.5 "), (Some(8), Some(22.5)));
        assert_eq!(parse_done("lots"), (None, None));
        assert_eq!(parse_done("9999,1"), (None, Some(1.0)));
    }

    #[test]
    fn the_agent_s_json_becomes_serde_s() {
        let j = violet::agent::Json::parse(r#"{"a":[1,true,null,"x"],"b":{"c":2.5}}"#).unwrap();
        assert_eq!(to_serde(&j), serde_json::json!({"a":[1.0,true,null,"x"],"b":{"c":2.5}}));
    }
}
