//! Planning: the prompt and JSON Schema Violet answers (`request`), turning
//! the answer into a checked `Plan` (`parse`), the phone's own planner for
//! when Violet is out of reach (`local`), and quick local changes.
//!
//! The phone stays in charge of what it can check: progression is computed
//! here and handed to Violet, the answer is clamped and matched against the
//! library, exercises that need missing equipment or load a listed limit
//! are swapped or dropped, and the time is estimated the way the session
//! will actually run (session.rs).
use crate::history;
use crate::library::{self, Entry, Pattern};
use crate::model::{
    Ask, Block, BlockKind, Energy, Equipment, Exercise, Experience, Focus, Goal, Limit, Plan, Profile, SessionLog, Source, Work,
};
use crate::progression;
use serde_json::{json, Map, Value};

/// What goes to Violet: `violet::agent::Ask::new(&prompt).system(&system).schema(&schema)`.
pub struct Request {
    pub system: String,
    pub prompt: String,
    /// A JSON Schema object, as JSON text (strict: required fields, enums, bounds).
    pub schema: String,
    pub max_tokens: u32,
}

/// Plans stay within these.
const MAX_BLOCKS: usize = 8;
const MAX_EXERCISES: usize = 10;
const NAME_CHARS: usize = 48;
const CUE_CHARS: usize = 80;
const TITLE_CHARS: usize = 32;
/// Seconds the session spends between exercises and between blocks (session.rs).
const MOVE_SECS: u32 = 20;
const BLOCK_SECS: u32 = 60;
const GET_READY_SECS: u32 = 5;
const SECS_PER_REP: u32 = 3;

/// Build the request: the profile, today's ask, a history summary and the
/// progression suggestions, with rules (fit the minutes, only the equipment
/// listed, respect limits, warm-up first and cool-down last, rests stated,
/// loads from the suggestions when there are some, one short spoken form cue
/// per exercise, a title and a one-or-two-sentence summary saying what in
/// the history shaped it).
pub fn request(profile: &Profile, ask: &Ask, history: &[SessionLog], now_ms: u64) -> Request {
    build_request(profile, ask, history, None, now_ms)
}

/// The request for changing `previous` as `ask.change` says ("easier",
/// "harder", "swap lunges", "shorter"): the same facts plus the previous
/// plan, which Violet returns with only that change.
pub fn revise(profile: &Profile, ask: &Ask, history: &[SessionLog], previous: &Plan, now_ms: u64) -> Request {
    build_request(profile, ask, history, Some(previous), now_ms)
}

/// Turn Violet's answer (the schema's JSON) into a Plan: clamp every number to
/// sane bounds, drop empty blocks, match names to the library (key, cue and
/// per-side filled in when missing), round loads, compute minutes and intensity.
/// Err with a short reason when nothing usable is left.
///
/// Tolerant of model quirks: the plan wrapped in "plan" or sent as a string,
/// numbers as strings ("8-10", "35 lb"), missing optional fields, extra
/// fields. A warm-up and a cool-down are added from the library when the
/// answer has none.
pub fn parse(json: &Value, profile: &Profile, ask: &Ask, model: &str, now_ms: u64) -> Result<Plan, String> {
    let root = unwrap_root(json, 2).ok_or("the answer is not a plan")?;
    let raw_blocks = root.get("blocks").and_then(Value::as_array).ok_or("the plan has no blocks")?;
    let mut used: Vec<&'static str> = Vec::new();
    let mut blocks: Vec<Block> = Vec::new();
    for b in raw_blocks.iter().take(3 * MAX_BLOCKS) {
        if let Some(block) = parse_block(b, profile, &mut used) {
            blocks.push(block);
        }
    }
    if blocks.iter().all(|b| b.exercises.is_empty()) {
        return Err("no usable exercises in the plan".into());
    }
    let focus = resolved_focus(profile, ask, &[], 0).0;
    let blocks = arrange(blocks, profile, focus, &mut used);
    let title = clip_words(str_of(root.get("title")).unwrap_or(""), TITLE_CHARS);
    let mut plan = Plan {
        id: format!("p{now_ms}"),
        title: if title.is_empty() { default_title(focus, profile.goal) } else { title },
        summary: two_sentences(str_of(root.get("summary")).unwrap_or("")),
        minutes: 0,
        intensity: 0,
        blocks,
        source: Source::Violet { model: clip(model, NAME_CHARS) },
        created_ms: now_ms,
        ask: ask.clone(),
    };
    finish(&mut plan);
    Ok(plan)
}

/// A plan built on the phone from the library: warm-up, 2-3 main blocks by
/// focus and goal, cool-down, fit to the minutes, loads from progression.
/// Deterministic for the same inputs (`seed` varies the picks).
pub fn local(profile: &Profile, ask: &Ask, history: &[SessionLog], now_ms: u64, seed: u64) -> Plan {
    let (focus, why) = resolved_focus(profile, ask, history, now_ms);
    let minutes = target_minutes(profile, ask);
    let mut b = Builder { profile, history, focus, energy: ask.energy, seed, used: Vec::new(), picks: 0 };
    let short = minutes < 25;
    let warmup = b.warmup(if short { 2 } else { 3 });
    let cooldown = b.cooldown(if short { 2 } else { 3 });
    let mut main = b.main(minutes);
    let mut reserve = b.reserve();
    let mut blocks = vec![warmup];
    blocks.append(&mut main);
    blocks.push(cooldown);
    let mut plan = Plan {
        id: format!("p{now_ms}"),
        title: default_title(focus, profile.goal),
        summary: String::new(),
        minutes: 0,
        intensity: 0,
        blocks,
        source: Source::Local,
        created_ms: now_ms,
        ask: ask.clone(),
    };
    fit(&mut plan, minutes, profile.goal, &mut reserve, &b);
    plan.summary = local_summary(&plan, &why, history, profile);
    finish(&mut plan);
    plan
}

/// Estimated minutes: work (reps at ~3 s each, per side doubled; timed as is),
/// rests, ~20 s to move between exercises.
///
/// Counted the way session.rs runs it: rests after every set except the
/// block's last (superset and circuit: each exercise's rest inside a round,
/// the round rest between rounds), a 5 s count before timed work, and 60 s
/// between blocks except before the cool-down.
pub fn estimate_minutes(plan: &Plan) -> u16 {
    (estimate_secs(plan).div_ceil(60)).clamp(1, u16::MAX as u32) as u16
}

/// Easier (`harder == false`) or harder, on the phone: sets ±1 on main blocks,
/// loads ±1 step, rests ±15 s, timed work ±10 s. Keeps the same exercises.
/// Superset and circuit blocks change rounds instead of sets; bodyweight
/// reps change by 2.
pub fn adjust(plan: &Plan, harder: bool, profile: &Profile) -> Plan {
    let mut out = plan.clone();
    let d: i32 = if harder { 1 } else { -1 };
    let step = profile.units.step();
    for b in out.blocks.iter_mut().filter(|b| is_main(b.kind)) {
        match b.kind {
            BlockKind::Superset | BlockKind::Circuit => {
                b.rounds = (b.rounds as i32 + d).clamp(1, 8) as u8;
                b.round_rest_secs = (b.round_rest_secs as i32 - 15 * d).clamp(0, 300) as u16;
            }
            _ => {}
        }
        for e in &mut b.exercises {
            if b.kind == BlockKind::Straight {
                e.sets = (e.sets as i32 + d).clamp(1, 8) as u8;
            }
            e.rest_secs = (e.rest_secs as i32 - 15 * d).clamp(0, 300) as u16;
            e.work = match e.work {
                Work::Time { secs } => Work::Time { secs: (secs as i32 + 10 * d).clamp(5, 900) as u16 },
                Work::Reps { min, max } if e.load.is_none() => Work::Reps {
                    min: (min as i32 + 2 * d).clamp(1, 50) as u16,
                    max: (max as i32 + 2 * d).clamp((min as i32 + 2 * d).clamp(1, 50), 50) as u16,
                },
                w => w,
            };
            if let Some(l) = e.load {
                let next = progression::round_load(l + step * d as f32, profile.units);
                e.load = if next > 0.0 { Some(next) } else { Some(l) };
            }
            e.rpe = e.rpe.map(|r| (r + 0.5 * d as f32).clamp(1.0, 10.0));
        }
    }
    out.ask.change = if harder { "harder".into() } else { "easier".into() };
    finish(&mut out);
    out
}

/// Swap exercise `exercise` of block `block` for a library entry, keeping sets,
/// work and rest; load cleared unless progression has one.
/// A timed entry taking a reps slot gets 40 s (and the other way 8-12
/// reps). Out-of-range positions or an unknown id leave the plan as it was.
pub fn swap(plan: &Plan, block: usize, exercise: usize, id: &str, profile: &Profile, history: &[SessionLog]) -> Plan {
    let mut out = plan.clone();
    let (Some(entry), Some(e)) = (library::get(id), out.blocks.get_mut(block).and_then(|b| b.exercises.get_mut(exercise))) else {
        return out;
    };
    let work = match (entry.timed, e.work) {
        (true, Work::Reps { .. }) => Work::Time { secs: 40 },
        (false, Work::Time { .. }) => Work::Reps { min: 8, max: 12 },
        (_, w) => w,
    };
    let sug = progression::suggest(history, entry.name, work, profile.units);
    *e = Exercise {
        name: entry.name.to_string(),
        key: Some(entry.id.to_string()),
        sets: e.sets,
        work,
        load: sug.as_ref().and_then(|s| s.load).filter(|_| library::loadable(entry)),
        per_side: entry.per_side,
        rest_secs: e.rest_secs,
        cue: entry.cue.to_string(),
        rpe: e.rpe,
    };
    finish(&mut out);
    out
}

// ---------------------------------------------------------------------------
// The request

const SYSTEM: &str = "\
You are Violet, the user's strength and conditioning coach, planning today's workout in the Trainer app on their phone. \
The app then coaches them through it out loud, set by set, over their music, so every name and cue you write is spoken.

How to plan:
1. Personalise to their goal, experience, equipment, limits, minutes, energy and today's words. Today's words and a requested change come first, except for safety.
2. Focus: use today's focus. When it is \"Violet picks\", balance against recent sessions: never train the same muscles hard two days running. The phone's suggestion is a good default.
3. Structure: the first block is kind \"warmup\" (2-4 easy mobility and activation moves for what today trains, 3-6 min). Then 1-4 main blocks. The last block is kind \"cooldown\" (2-4 stretches for what was trained, 2-5 min).
4. Dose by goal:
- strength: 2-3 main lifts first, 3-5 sets of 3-6 reps, rest 120-180 s, RPE 7-8.5; then accessories 2-3 sets of 6-10, rest 60-90 s.
- muscle: 3-4 sets of 6-12 (accessories 10-15), rest 60-90 s, RPE 7-9; superset opposing muscles to save time.
- endurance: circuits of 12-20 reps or 30-60 s, rest 15-45 s inside a round, 60-90 s between rounds.
- fat_loss: circuits or supersets mixing strength and cardio, 10-15 reps or 30-45 s, rest 15-45 s, 60-90 s between rounds.
- mobility: controlled mobility and core work, mostly timed 30-60 s, little rest, RPE 3-5.
- general: one or two compound lifts, 3 sets of 8-12, rest 60-90 s, then a circuit.
Experience new: simple moves, 2-3 sets, RPE 7 at most, no technical barbell lifts. Experienced: heavier compounds, more volume.
Energy low: one set fewer per exercise, RPE one lower, nothing all-out. Fired up: push the main lift.
5. Loads: when an exercise has a phone suggestion, use its load and reps exactly. Otherwise give a conservative starting load only when similar history supports it, else null so the user picks. Bodyweight moves: null. Loads are in the user's units.
6. Safety: use only the equipment listed (bodyweight is always there). Never include moves that load a listed limit. Knees: no jumping, lunges or deep loaded squats. Lower back: no deadlifts, good mornings, bent-over rows or swings. Shoulders: no overhead pressing, dips or pull-ups. Wrists: no push-ups or hand planks; use forearms or dumbbells. Neck: no crunches or sit-ups.
7. Time: fit the minutes within 10% by the app's count: 3 s per rep (per-side moves count both sides), timed work as written plus 5 s, every rest, 20 s per exercise and 60 s between blocks. Add it up before answering.
8. Fields:
- Each exercise is reps (reps_min and reps_max, secs null) or timed (secs, reps null). A fixed count has reps_min equal to reps_max.
- sets: straight sets. In a superset or circuit block set sets to 1 and use the block's rounds.
- rest_secs: after each set, or after that exercise inside a round. round_rest_secs: after each round; 0 with rounds 1 for warmup, straight and cooldown blocks.
- per_side: true when each side is done separately; reps and secs are then per side.
- name: the common plain name, at most 40 characters; prefer the phone's names. No numbering.
- cue: one short spoken form cue of at most 8 words, like \"Chest up, sit between your heels\".
- rpe: the target effort, 1-10, or null.
- title: at most 32 characters, like \"Upper push and pull\".
- summary: one or two short sentences to the user saying what in their history shaped today, like \"Legs were two days ago, so upper body today. Bench is up 5 lb after you hit 3x10.\" With no history, say how it serves their goal.
At most 18 exercises in all.";

const REVISE: &str = "\n\nA previous plan and a change are given: return the previous plan with only that change. \
easier: fewer sets or rounds, lighter loads, longer rests. harder: the reverse. shorter or longer: refit the minutes by removing or adding sets or accessory exercises. \
swap X: replace X with a different exercise of the same movement that fits. Anything else: as written. Keep the warm-up and cool-down, and say what changed in the summary.";

fn build_request(profile: &Profile, ask: &Ask, history: &[SessionLog], previous: Option<&Plan>, now_ms: u64) -> Request {
    let units = profile.units;
    let minutes = target_minutes(profile, ask);
    let mut p = String::with_capacity(4096);
    p.push_str("Profile:\n");
    p.push_str(&format!("- Goal: {} ({})\n", profile.goal.label(), goal_word(profile.goal)));
    p.push_str(&format!("- Experience: {}\n", profile.experience.label()));
    let mut kit: Vec<&str> = vec!["Bodyweight"];
    kit.extend(profile.equipment.iter().filter(|q| **q != Equipment::Bodyweight).map(|q| q.label()));
    p.push_str(&format!("- Equipment: {} (nothing else)\n", kit.join(", ")));
    if profile.limits.is_empty() {
        p.push_str("- Limits: none\n");
    } else {
        let l: Vec<&str> = profile.limits.iter().map(|l| l.label()).collect();
        p.push_str(&format!("- Limits, go easy on: {}\n", l.join(", ")));
    }
    p.push_str(&format!("- Units: {}\n", units.word()));
    p.push_str(&format!(
        "- Trains {} days a week; {} workouts in the last 7 days\n",
        profile.days_per_week.clamp(1, 7),
        history::this_week(history, now_ms)
    ));
    if !profile.notes.trim().is_empty() {
        p.push_str(&format!("- Their notes: \"{}\"\n", clip(&profile.notes, 300)));
    }
    p.push_str("\nToday:\n");
    if ask.focus == Focus::Auto {
        let (f, why) = resolved_focus(profile, ask, history, now_ms);
        p.push_str(&format!("- Focus: Violet picks. Phone's suggestion: {} ({why})\n", f.label()));
    } else {
        p.push_str(&format!("- Focus: {}\n", ask.focus.label()));
    }
    let (lo, hi) = (minutes as u32 * 9 / 10, (minutes as u32 * 11).div_ceil(10));
    p.push_str(&format!("- Minutes: {minutes} (between {lo} and {hi} by the app's count)\n"));
    p.push_str(&format!("- Energy: {}\n", ask.energy.label()));
    if !ask.note.trim().is_empty() {
        p.push_str(&format!("- Their words: \"{}\"\n", clip(&ask.note, 300)));
    }
    if !ask.change.trim().is_empty() {
        p.push_str(&format!("- Change asked: \"{}\"\n", clip(&ask.change, 200)));
    }
    p.push_str("\nRecent workouts, newest first:\n");
    p.push_str(&history::for_prompt(history, 6, now_ms, units));
    let sugs = progression::recent(history, 6, units);
    if !sugs.is_empty() {
        p.push_str("\nPhone suggestions (double progression; use these loads and reps for these exercises):\n");
        for s in sugs.iter().take(14) {
            let load = s.load.map_or("bodyweight".to_string(), |l| format!("{} {}", progression::num(l), units.word()));
            p.push_str(&format!("- {}: {load}, {}. {}\n", clip(&s.name, 40), s.work.label(), s.reason));
        }
    }
    let names: Vec<&str> =
        library::all().iter().filter(|e| e.pattern != Pattern::Mobility && library::fits(e, profile)).map(|e| e.name).collect();
    p.push_str(&format!("\nThe phone's exercise names that fit them: {}.\n", names.join(", ")));
    let moves: Vec<&str> = library::all().iter().filter(|e| e.pattern == Pattern::Mobility && library::fits(e, profile)).map(|e| e.name).collect();
    p.push_str(&format!("Warm-up and cool-down moves: {}.\n", moves.join(", ")));
    let mut system = SYSTEM.to_string();
    if let Some(prev) = previous {
        system.push_str(REVISE);
        p.push_str("\nPrevious plan:\n");
        p.push_str(&to_answer(prev).to_string());
        p.push('\n');
    }
    p.push_str("\nPlan today's workout.");
    Request { system, prompt: p, schema: schema().to_string(), max_tokens: 1800 }
}

/// The answer's shape: strict (every object closed, every field required),
/// small, and in the keywords the Mac validates.
fn schema() -> Value {
    let int = |lo: u32, hi: u32| json!({"type": "integer", "minimum": lo, "maximum": hi});
    let opt_int = |lo: u32, hi: u32| json!({"type": ["integer", "null"], "minimum": lo, "maximum": hi});
    let exercise = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["name", "sets", "reps_min", "reps_max", "secs", "load", "per_side", "rest_secs", "rpe", "cue"],
        "properties": {
            "name": {"type": "string"},
            "sets": int(1, 8),
            "reps_min": opt_int(1, 50),
            "reps_max": opt_int(1, 50),
            "secs": opt_int(5, 900),
            "load": {"type": ["number", "null"], "minimum": 0},
            "per_side": {"type": "boolean"},
            "rest_secs": int(0, 300),
            "rpe": {"type": ["number", "null"], "minimum": 1, "maximum": 10},
            "cue": {"type": "string"}
        }
    });
    let block = json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["name", "kind", "rounds", "round_rest_secs", "exercises"],
        "properties": {
            "name": {"type": "string"},
            "kind": {"type": "string", "enum": ["warmup", "straight", "superset", "circuit", "cooldown"]},
            "rounds": int(1, 8),
            "round_rest_secs": int(0, 300),
            "exercises": {"type": "array", "items": exercise}
        }
    });
    json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["title", "summary", "blocks"],
        "properties": {
            "title": {"type": "string"},
            "summary": {"type": "string"},
            "blocks": {"type": "array", "items": block}
        }
    })
}

/// A plan in the answer's shape (for `revise`).
fn to_answer(plan: &Plan) -> Value {
    let blocks: Vec<Value> = plan
        .blocks
        .iter()
        .map(|b| {
            let exercises: Vec<Value> = b
                .exercises
                .iter()
                .map(|e| {
                    let (rmin, rmax, secs) = match e.work {
                        Work::Reps { min, max } => (json!(min), json!(max), Value::Null),
                        Work::Time { secs } => (Value::Null, Value::Null, json!(secs)),
                    };
                    json!({"name": e.name, "sets": e.sets, "reps_min": rmin, "reps_max": rmax, "secs": secs,
                           "load": e.load, "per_side": e.per_side, "rest_secs": e.rest_secs, "rpe": e.rpe, "cue": e.cue})
                })
                .collect();
            json!({"name": b.name, "kind": b.kind, "rounds": b.rounds, "round_rest_secs": b.round_rest_secs, "exercises": exercises})
        })
        .collect();
    json!({"title": plan.title, "summary": plan.summary, "blocks": blocks})
}

fn goal_word(g: Goal) -> &'static str {
    match g {
        Goal::Strength => "strength",
        Goal::Muscle => "muscle",
        Goal::Endurance => "endurance",
        Goal::FatLoss => "fat_loss",
        Goal::Mobility => "mobility",
        Goal::General => "general",
    }
}

/// Today's minutes: the ask's, else the profile's, within 10-120.
fn target_minutes(profile: &Profile, ask: &Ask) -> u16 {
    let m = if ask.minutes > 0 { ask.minutes } else { profile.minutes };
    if m == 0 {
        30
    } else {
        m.clamp(10, 120)
    }
}

/// The focus to train, with the reason in a few words: the ask's, or for
/// "Violet picks" the one that balances the recent sessions.
fn resolved_focus(profile: &Profile, ask: &Ask, history: &[SessionLog], now_ms: u64) -> (Focus, String) {
    if ask.focus != Focus::Auto {
        return (ask.focus, format!("{}, as you asked", ask.focus.label().to_lowercase()));
    }
    const TEN_DAYS: u64 = 10 * 86_400_000;
    let recent: Vec<(Focus, u64)> = history
        .iter()
        .rev()
        .filter(|s| now_ms.saturating_sub(s.ended_ms) < TEN_DAYS)
        .map(|s| (history::focus_of(s), s.ended_ms))
        .filter(|(f, _)| matches!(f, Focus::Full | Focus::Upper | Focus::Lower | Focus::Push | Focus::Pull))
        .collect();
    let Some(&(last, at)) = recent.first() else {
        return match profile.goal {
            Goal::Mobility => (Focus::Mobility, "no recent workouts, and moving better is the goal".into()),
            _ => (Focus::Full, "no recent workouts, so full body".into()),
        };
    };
    let when = history::ago(at, now_ms);
    let said = match last {
        Focus::Lower => "legs",
        Focus::Full => "full body",
        f => f.label(),
    }
    .to_lowercase();
    let pick = match last {
        Focus::Lower => Focus::Upper,
        Focus::Upper => Focus::Lower,
        Focus::Push => Focus::Pull,
        Focus::Pull => {
            if recent.iter().skip(1).take(2).any(|(f, _)| *f == Focus::Lower) {
                Focus::Push
            } else {
                Focus::Lower
            }
        }
        _ => {
            let fresh = now_ms.saturating_sub(at) < 36 * 3_600_000;
            if profile.days_per_week >= 4 || fresh {
                if fresh && matches!(profile.goal, Goal::Endurance | Goal::FatLoss) {
                    Focus::Cardio
                } else if fresh && profile.goal == Goal::Mobility {
                    Focus::Mobility
                } else {
                    Focus::Upper
                }
            } else {
                Focus::Full
            }
        }
    };
    (pick, format!("last workout was {said} {when}"))
}

// ---------------------------------------------------------------------------
// Parsing

/// The plan object in an answer: as is, wrapped ("plan", "workout"), sent as
/// a JSON string, or a bare array of blocks.
fn unwrap_root(v: &Value, depth: u8) -> Option<Value> {
    match v {
        Value::Object(m) if m.get("blocks").is_some_and(Value::is_array) => Some(v.clone()),
        Value::Object(m) if depth > 0 => ["plan", "workout"].iter().find_map(|k| m.get(*k)).and_then(|w| unwrap_root(w, depth - 1)),
        Value::String(s) if depth > 0 => serde_json::from_str::<Value>(s).ok().and_then(|w| unwrap_root(&w, depth - 1)),
        Value::Array(a) => Some(json!({ "blocks": a })),
        _ => None,
    }
}

fn parse_block(v: &Value, profile: &Profile, used: &mut Vec<&'static str>) -> Option<Block> {
    let m = v.as_object()?;
    let name = clean(str_of(m.get("name")).unwrap_or(""), NAME_CHARS);
    let mut kind = kind_of(str_of(m.get("kind")).or(str_of(m.get("type"))).unwrap_or(""), &name);
    let raw = m.get("exercises").and_then(Value::as_array)?;
    let mut exercises = Vec::new();
    for e in raw.iter().take(3 * MAX_EXERCISES) {
        if exercises.len() == MAX_EXERCISES {
            break;
        }
        if let Some(x) = parse_exercise(e, kind, profile, used) {
            exercises.push(x);
        }
    }
    if exercises.is_empty() {
        return None;
    }
    let grouped = matches!(kind, BlockKind::Superset | BlockKind::Circuit);
    let mut rounds = int_of(m.get("rounds"), 1, 8).unwrap_or(if grouped { 3 } else { 1 }) as u8;
    let mut round_rest_secs = int_of(m.get("round_rest_secs").or(m.get("round_rest")), 0, 300).unwrap_or(if grouped { 60 } else { 0 }) as u16;
    if grouped && exercises.len() == 1 {
        // A superset of one is straight sets.
        kind = BlockKind::Straight;
        exercises[0].sets = rounds;
    }
    if !matches!(kind, BlockKind::Superset | BlockKind::Circuit) {
        rounds = 1;
        round_rest_secs = 0;
    }
    let name = if name.is_empty() { default_block_name(kind).to_string() } else { name };
    Some(Block { name, kind, rounds, round_rest_secs, exercises })
}

fn parse_exercise(v: &Value, kind: BlockKind, profile: &Profile, used: &mut Vec<&'static str>) -> Option<Exercise> {
    let m: &Map<String, Value> = v.as_object()?;
    let mut name = clean(str_of(m.get("name")).or(str_of(m.get("exercise")))?, NAME_CHARS);
    if name.is_empty() {
        return None;
    }
    let mut entry = library::find(&name);
    let mut replaced = false;
    match entry {
        Some(e) if !library::fits(e, profile) => {
            let alts = library::alternatives(e.id, profile, 6);
            let alt = alts.iter().find(|a| !used.contains(&a.id)).or(alts.first()).copied()?;
            name = alt.name.to_string();
            entry = Some(alt);
            replaced = true;
        }
        Some(_) => {}
        None if !unknown_fits(&name, profile) => return None,
        None => {}
    }
    if let Some(e) = entry {
        used.push(e.id);
    }
    let warm = matches!(kind, BlockKind::Warmup | BlockKind::Cooldown);
    let sets = int_of(m.get("sets"), 1, 8).unwrap_or(if warm || matches!(kind, BlockKind::Superset | BlockKind::Circuit) { 1 } else { 3 }) as u8;
    let (mut rmin, mut rmax) = (int_of(m.get("reps_min"), 1, 50), int_of(m.get("reps_max"), 1, 50));
    if rmin.is_none() && rmax.is_none() {
        if let Some((a, b)) = m.get("reps").and_then(range_of) {
            (rmin, rmax) = (Some(a.clamp(1, 50)), Some(b.clamp(1, 50)));
        }
    }
    let secs = int_of(m.get("secs").or(m.get("seconds")).or(m.get("duration_secs")), 5, 900);
    let timed_entry = entry.is_some_and(|e| e.timed);
    let reps = match (rmin, rmax) {
        (Some(a), Some(b)) => Some((a.min(b), a.max(b))),
        (Some(a), None) | (None, Some(a)) => Some((a, a)),
        (None, None) => None,
    };
    let mut work = match (reps, secs) {
        (Some((a, b)), Some(s)) => {
            if timed_entry {
                Work::Time { secs: s as u16 }
            } else {
                Work::Reps { min: a as u16, max: b as u16 }
            }
        }
        (Some((a, b)), None) => Work::Reps { min: a as u16, max: b as u16 },
        (None, Some(s)) => Work::Time { secs: s as u16 },
        (None, None) if timed_entry => Work::Time { secs: if warm { 30 } else { 40 } },
        (None, None) => Work::Reps { min: 10, max: 10 },
    };
    if replaced {
        // The stand-in keeps the dose, in its own kind of work.
        work = match (timed_entry, work) {
            (true, Work::Reps { .. }) => Work::Time { secs: 40 },
            (false, Work::Time { .. }) => Work::Reps { min: 8, max: 12 },
            (_, w) => w,
        };
    }
    let load = num_of(m.get("load").or(m.get("weight")))
        .filter(|l| *l > 0.0 && *l < 2000.0)
        .map(|l| progression::round_load(l as f32, profile.units))
        .filter(|l| *l > 0.0 && !replaced && entry.is_none_or(library::loadable));
    let default_rest = match kind {
        BlockKind::Warmup | BlockKind::Cooldown => 0,
        BlockKind::Superset | BlockKind::Circuit => 20,
        BlockKind::Straight => 90,
    };
    let rest_secs = int_of(m.get("rest_secs").or(m.get("rest")), 0, 300).unwrap_or(default_rest) as u16;
    let cue = clean(str_of(m.get("cue")).unwrap_or(""), CUE_CHARS);
    let cue = match entry {
        Some(e) if cue.is_empty() || replaced => e.cue.to_string(),
        _ => cue,
    };
    let per_side = match entry {
        Some(e) => e.per_side,
        None => bool_of(m.get("per_side")).unwrap_or(false),
    };
    let rpe = num_of(m.get("rpe")).filter(|r| *r > 0.0).map(|r| r.clamp(1.0, 10.0) as f32);
    Some(Exercise { name, key: entry.map(|e| e.id.to_string()), sets, work, load, per_side, rest_secs, cue, rpe })
}

/// Whether a name the library does not know still fits: no word for
/// equipment the user lacks, nothing that loads a listed limit.
fn unknown_fits(name: &str, profile: &Profile) -> bool {
    let words = library::normalise(name);
    let has = |w: &str| words.iter().any(|x| x == w);
    let needs: &[(&[&str], Equipment)] = &[
        (&["barbell", "rack", "landmine", "trap"], Equipment::Barbell),
        (&["dumbbell"], Equipment::Dumbbells),
        (&["kettlebell"], Equipment::Kettlebell),
        (&["band", "banded"], Equipment::Bands),
        (&["machine", "cable", "smith", "sled"], Equipment::Machines),
        (&["bench", "box"], Equipment::Bench),
        (&["hanging", "bar"], Equipment::PullupBar),
        (&["bike", "rower", "rowing", "treadmill", "erg", "elliptical", "ski"], Equipment::Cardio),
    ];
    if needs.iter().any(|(ws, q)| ws.iter().any(|w| has(w)) && !profile.has(*q)) {
        return false;
    }
    let loads: &[(&[&str], Limit)] = &[
        (&["jump", "jumping", "hop", "plyo", "plyometric", "bound", "sprint", "pistol", "lunge"], Limit::Knees),
        (&["deadlift", "morning", "superman", "extension", "swing"], Limit::LowerBack),
        (&["overhead", "handstand", "snatch", "jerk", "dip", "pull"], Limit::Shoulders),
        (&["push", "handstand", "plank", "burpee"], Limit::Wrists),
        (&["neck", "crunch", "sit", "headstand"], Limit::Neck),
    ];
    !loads.iter().any(|(ws, l)| profile.limits.contains(l) && ws.iter().any(|w| has(w)))
}

/// Warm-up first, cool-down last (added from the library when missing),
/// at most `MAX_BLOCKS`.
fn arrange(blocks: Vec<Block>, profile: &Profile, focus: Focus, used: &mut Vec<&'static str>) -> Vec<Block> {
    let (mut warm, mut main, mut cool) = (Vec::new(), Vec::new(), Vec::new());
    for b in blocks {
        match b.kind {
            BlockKind::Warmup => warm.push(b),
            BlockKind::Cooldown => cool.push(b),
            _ => main.push(b),
        }
    }
    let mut builder = Builder { profile, history: &[], focus, energy: Energy::Normal, seed: 0, used: std::mem::take(used), picks: 0 };
    let warm = warm.into_iter().next().unwrap_or_else(|| builder.warmup(2));
    let cool = cool.into_iter().last().unwrap_or_else(|| builder.cooldown(2));
    main.truncate(MAX_BLOCKS - 2);
    *used = builder.used;
    let mut out = vec![warm];
    out.append(&mut main);
    out.push(cool);
    out
}

fn kind_of(s: &str, name: &str) -> BlockKind {
    let k: String = s.chars().filter(|c| c.is_ascii_alphabetic()).collect::<String>().to_ascii_lowercase();
    let n = name.to_ascii_lowercase();
    match k.as_str() {
        "warmup" | "warm" | "prep" | "activation" => BlockKind::Warmup,
        "cooldown" | "cool" | "stretch" | "stretching" => BlockKind::Cooldown,
        "superset" | "supersets" | "pair" | "pairs" => BlockKind::Superset,
        "circuit" | "circuits" | "giantset" | "emom" | "amrap" | "conditioning" | "finisher" | "intervals" => BlockKind::Circuit,
        "straight" | "straightsets" | "sets" | "main" | "strength" | "accessory" | "accessories" => BlockKind::Straight,
        _ if n.contains("warm") => BlockKind::Warmup,
        _ if n.contains("cool") || n.contains("stretch") => BlockKind::Cooldown,
        _ if n.contains("superset") => BlockKind::Superset,
        _ if n.contains("circuit") || n.contains("finisher") => BlockKind::Circuit,
        _ => BlockKind::Straight,
    }
}

fn default_block_name(k: BlockKind) -> &'static str {
    match k {
        BlockKind::Warmup => "Warm-up",
        BlockKind::Straight => "Main",
        BlockKind::Superset => "Superset",
        BlockKind::Circuit => "Circuit",
        BlockKind::Cooldown => "Cool-down",
    }
}

fn str_of(v: Option<&Value>) -> Option<&str> {
    v.and_then(Value::as_str)
}

/// A number, or the first number in a string ("35 lb", "8-10").
fn num_of(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Number(n) => n.as_f64().filter(|x| x.is_finite()),
        Value::String(s) => leading_number(s),
        _ => None,
    }
}

fn int_of(v: Option<&Value>, lo: u32, hi: u32) -> Option<u32> {
    num_of(v).map(|x| x.round().clamp(lo as f64, hi as f64) as u32)
}

fn bool_of(v: Option<&Value>) -> Option<bool> {
    match v? {
        Value::Bool(b) => Some(*b),
        Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "yes" => Some(true),
            "false" | "no" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

/// "8-10", "8–10", "8 to 10", "12", 12.
fn range_of(v: &Value) -> Option<(u32, u32)> {
    match v {
        Value::Number(_) => int_of(Some(v), 1, 50).map(|n| (n, n)),
        Value::String(s) => {
            let s = s.replace(['\u{2013}', '\u{2014}'], "-").replace(" to ", "-");
            let mut parts = s.split('-').filter_map(leading_number);
            let a = parts.next()?.round().clamp(1.0, 50.0) as u32;
            let b = parts.next().map_or(a, |b| b.round().clamp(1.0, 50.0) as u32);
            Some((a.min(b), a.max(b)))
        }
        _ => None,
    }
}

fn leading_number(s: &str) -> Option<f64> {
    let s = s.trim_start();
    let end = s.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(s.len());
    s[..end].parse::<f64>().ok().filter(|x| x.is_finite())
}

/// Printable text of at most `n` characters.
fn clean(s: &str, n: usize) -> String {
    let s: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    clip(&s, n)
}

fn clip(s: &str, n: usize) -> String {
    s.trim().chars().take(n).collect::<String>().trim_end().to_string()
}

/// At most `n` characters, cut at a word.
fn clip_words(s: &str, n: usize) -> String {
    let s = clean(s, usize::MAX);
    if s.chars().count() <= n {
        return s;
    }
    let cut: String = s.chars().take(n + 1).collect();
    match cut.rfind(' ') {
        Some(i) if i > n / 2 => cut[..i].trim_end_matches([',', ':', '-', ' ']).to_string(),
        _ => clip(&s, n),
    }
}

/// The first two sentences, at most 240 characters.
fn two_sentences(s: &str) -> String {
    let s = clean(s, 600);
    let mut end = s.len();
    let mut count = 0;
    for (i, c) in s.char_indices() {
        if matches!(c, '.' | '!' | '?') && s[i + 1..].starts_with(' ') {
            count += 1;
            if count == 2 {
                end = i + 1;
                break;
            }
        }
    }
    clip_words(&s[..end], 240)
}

// ---------------------------------------------------------------------------
// Time and intensity

fn is_main(k: BlockKind) -> bool {
    matches!(k, BlockKind::Straight | BlockKind::Superset | BlockKind::Circuit)
}

/// One effort of an exercise (one set, or its turn in a round), seconds.
fn effort_secs(e: &Exercise) -> u32 {
    let sides = if e.per_side { 2 } else { 1 };
    match e.work {
        Work::Reps { min, max } => (min as u32 + max as u32) * SECS_PER_REP / 2 * sides,
        Work::Time { secs } => (secs as u32 + GET_READY_SECS) * sides,
    }
}

fn block_secs(b: &Block) -> u32 {
    let n = b.exercises.len();
    if n == 0 {
        return 0;
    }
    let moves = MOVE_SECS * n as u32;
    match b.kind {
        BlockKind::Superset | BlockKind::Circuit => {
            let rounds = b.rounds.max(1) as u32;
            let round: u32 = b.exercises.iter().map(effort_secs).sum::<u32>()
                + b.exercises[..n - 1].iter().map(|e| e.rest_secs as u32).sum::<u32>();
            rounds * round + (rounds - 1) * b.round_rest_secs as u32 + moves
        }
        _ => {
            let work: u32 = b.exercises.iter().map(|e| e.sets.max(1) as u32 * (effort_secs(e) + e.rest_secs as u32)).sum();
            work - b.exercises[n - 1].rest_secs as u32 + moves
        }
    }
}

fn estimate_secs(plan: &Plan) -> u32 {
    let blocks: Vec<&Block> = plan.blocks.iter().filter(|b| !b.exercises.is_empty()).collect();
    let mut total = 0;
    for (i, b) in blocks.iter().enumerate() {
        total += block_secs(b);
        if let Some(next) = blocks.get(i + 1) {
            if next.kind != BlockKind::Cooldown {
                total += BLOCK_SECS;
            }
        }
    }
    total
}

/// 1 (easy) to 5 (max): the main work's target RPE when given, else its
/// density, nudged by today's energy.
fn intensity(plan: &Plan) -> u8 {
    let main: Vec<&Exercise> = plan.blocks.iter().filter(|b| is_main(b.kind)).flat_map(|b| &b.exercises).collect();
    if main.is_empty() || main.iter().all(|e| e.key.as_deref().and_then(library::get).is_some_and(|x| x.pattern == Pattern::Mobility)) {
        return 1;
    }
    let rpes: Vec<f32> = main.iter().filter_map(|e| e.rpe).collect();
    let level = if !rpes.is_empty() {
        let avg = rpes.iter().sum::<f32>() / rpes.len() as f32;
        match avg {
            a if a < 5.0 => 1,
            a if a < 6.75 => 2,
            a if a < 7.75 => 3,
            a if a < 8.75 => 4,
            _ => 5,
        }
    } else {
        let dense = plan.blocks.iter().any(|b| matches!(b.kind, BlockKind::Circuit) && b.round_rest_secs <= 60);
        let energy = match plan.ask.energy {
            Energy::Low => -1,
            Energy::Normal => 0,
            Energy::High => 1,
        };
        (if dense { 4 } else { 3 }) + energy
    };
    level.clamp(1, 5) as u8
}

fn finish(plan: &mut Plan) {
    plan.blocks.retain(|b| !b.exercises.is_empty());
    plan.minutes = estimate_minutes(plan);
    plan.intensity = intensity(plan);
}

// ---------------------------------------------------------------------------
// The phone's own planner

/// How hard and how long each kind of work is, by goal.
#[derive(Clone, Copy)]
struct Dose {
    kind: BlockKind,
    sets: u8,
    rounds: u8,
    reps: (u16, u16),
    secs: u16,
    rest: u16,
    round_rest: u16,
    rpe: f32,
    /// Rests the fitting may move within.
    rest_range: (u16, u16),
}

fn doses(goal: Goal, focus: Focus) -> (Dose, Dose) {
    let d = |kind, sets, rounds, reps, secs, rest, round_rest, rpe, rest_range| Dose { kind, sets, rounds, reps, secs, rest, round_rest, rpe, rest_range };
    use BlockKind::{Circuit as C, Straight as S, Superset as SS};
    match focus {
        Focus::Cardio => return (d(C, 1, 3, (15, 15), 40, 20, 60, 8.0, (15, 40)), d(C, 1, 2, (12, 12), 30, 15, 45, 7.0, (10, 30))),
        Focus::Mobility => return (d(C, 1, 2, (8, 8), 40, 5, 30, 4.0, (0, 15)), d(C, 1, 2, (8, 8), 30, 10, 30, 5.0, (0, 20))),
        Focus::Core => return (d(C, 1, 3, (12, 12), 40, 20, 60, 7.0, (15, 40)), d(C, 1, 2, (12, 12), 30, 15, 45, 7.0, (10, 30))),
        _ => {}
    }
    match goal {
        Goal::Strength => (d(S, 4, 1, (4, 6), 30, 150, 0, 8.0, (120, 180)), d(SS, 1, 3, (8, 10), 30, 45, 90, 7.5, (30, 90))),
        Goal::Muscle => (d(S, 3, 1, (8, 10), 40, 90, 0, 8.0, (60, 90)), d(SS, 1, 3, (10, 12), 40, 30, 75, 8.0, (15, 60))),
        Goal::Endurance => (d(C, 1, 3, (15, 20), 45, 15, 60, 7.0, (15, 45)), d(C, 1, 2, (15, 15), 40, 15, 60, 7.0, (15, 45))),
        Goal::FatLoss => (d(C, 1, 3, (12, 15), 40, 20, 60, 8.0, (15, 45)), d(C, 1, 2, (12, 12), 30, 15, 45, 8.0, (15, 40))),
        Goal::Mobility => (d(S, 3, 1, (8, 10), 40, 60, 0, 6.0, (45, 75)), d(C, 1, 2, (10, 10), 30, 15, 45, 5.0, (10, 30))),
        Goal::General => (d(S, 3, 1, (8, 10), 40, 75, 0, 7.0, (60, 90)), d(C, 1, 3, (10, 12), 40, 20, 60, 7.0, (15, 45))),
    }
}

/// The movement slots to fill, in order of importance.
fn slots(focus: Focus) -> &'static [Pattern] {
    use Pattern::*;
    match focus {
        Focus::Auto | Focus::Full => &[Squat, PushHorizontal, Hinge, PullHorizontal, Lunge, PushVertical, PullVertical, Core, Carry, Core],
        Focus::Upper => &[PushHorizontal, PullHorizontal, PushVertical, PullVertical, PushHorizontal, PullHorizontal, Core, Carry],
        Focus::Lower => &[Squat, Hinge, Lunge, Hinge, Squat, Lunge, Core, Carry],
        Focus::Push => &[PushHorizontal, PushVertical, PushHorizontal, PushVertical, PushHorizontal, Core, Core],
        Focus::Pull => &[PullVertical, PullHorizontal, Hinge, PullHorizontal, PullVertical, PullHorizontal, Core, Carry],
        Focus::Core => &[Core, Core, Carry, Core, Core, Core, Carry, Core],
        Focus::Cardio => &[Cardio, Cardio, Core, Cardio, Cardio, Core, Cardio, Core],
        Focus::Mobility => &[Mobility, Mobility, Mobility, Mobility, Core, Mobility, Core, Mobility, Mobility],
    }
}

struct Builder<'a> {
    profile: &'a Profile,
    history: &'a [SessionLog],
    focus: Focus,
    energy: Energy,
    seed: u64,
    used: Vec<&'static str>,
    picks: u64,
}

impl Builder<'_> {
    /// A varied but repeatable index below `n`.
    fn roll(&mut self, n: usize) -> usize {
        self.picks += 1;
        let mut x = self.seed ^ self.picks.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^= x >> 31;
        (x % n.max(1) as u64) as usize
    }

    /// The best unused entry for a pattern, or for a related one.
    /// Accessories stay off the hardest, most technical lifts, and a close
    /// variant of something already picked (two bridges, two push-ups)
    /// comes last.
    fn pick(&mut self, pattern: Pattern, accessory: bool) -> Option<&'static Entry> {
        let want: u8 = match self.profile.experience {
            Experience::New => 1,
            Experience::Some => 2,
            Experience::Experienced if accessory => 2,
            Experience::Experienced => 3,
        };
        let picked: Vec<(Pattern, Vec<String>)> =
            self.used.iter().filter_map(|id| library::get(id)).map(|e| (e.pattern, library::normalise(e.name))).collect();
        let goal = self.profile.goal;
        let can_load = [Equipment::Dumbbells, Equipment::Kettlebell, Equipment::Barbell, Equipment::Machines].iter().any(|q| self.profile.has(*q));
        let score = |e: &Entry| -> u32 {
            let mut s = e.level.abs_diff(want) as u32 * 2;
            if e.level == 3 && (accessory || self.profile.experience == Experience::New) {
                s += 6;
            }
            let words = library::normalise(e.name);
            let alike = picked.iter().any(|(p, w)| {
                let common = w.iter().filter(|x| words.contains(x)).count();
                *p == e.pattern && 5 * common >= 3 * (w.len() + words.len()) / 2
            });
            if alike {
                s += 3;
            }
            // Strength and muscle want something to load when there is one.
            let main_pattern = pattern.lower_body()
                || matches!(pattern, Pattern::PushHorizontal | Pattern::PushVertical | Pattern::PullHorizontal | Pattern::PullVertical);
            if main_pattern && !library::loadable(e) && can_load {
                s += match goal {
                    Goal::Strength | Goal::Muscle => 3,
                    Goal::General => 1,
                    _ => 0,
                };
            }
            if matches!(goal, Goal::Endurance | Goal::FatLoss) && e.level == 3 {
                s += 1;
            }
            if e.timed && !matches!(pattern, Pattern::Core | Pattern::Carry | Pattern::Cardio | Pattern::Mobility) {
                s += 2;
            }
            if !matches!(self.focus, Focus::Mobility) && library::WARMUPS.contains(&e.id) && pattern != Pattern::Core {
                s += 1;
            }
            s
        };
        let fits = |e: &&'static Entry, p: Pattern, used: &[&str]| e.pattern == p && !used.contains(&e.id) && library::fits(e, self.profile);
        let mut candidates: Vec<&'static Entry> = library::all().iter().filter(|e| fits(e, pattern, &self.used)).collect();
        if candidates.is_empty() {
            let related: &[Pattern] = match pattern {
                Pattern::Squat => &[Pattern::Lunge, Pattern::Hinge],
                Pattern::Lunge => &[Pattern::Squat, Pattern::Hinge],
                Pattern::Hinge => &[Pattern::Squat],
                Pattern::PushHorizontal => &[Pattern::PushVertical],
                Pattern::PushVertical => &[Pattern::PushHorizontal],
                Pattern::PullHorizontal => &[Pattern::PullVertical],
                Pattern::PullVertical => &[Pattern::PullHorizontal],
                Pattern::Carry => &[Pattern::Core],
                Pattern::Core => &[Pattern::Carry],
                _ => &[],
            };
            for p in related {
                candidates = library::all().iter().filter(|e| fits(e, *p, &self.used)).collect();
                if !candidates.is_empty() {
                    break;
                }
            }
        }
        let best = candidates.iter().map(|e| score(e)).min()?;
        let top: Vec<&'static Entry> = candidates.into_iter().filter(|e| score(e) <= best + 1).collect();
        let top: Vec<&'static Entry> = {
            let exact: Vec<&'static Entry> = top.iter().copied().filter(|e| score(e) == best).collect();
            if exact.len() >= 2 { exact } else { top }
        };
        let choice = top[self.roll(top.len().min(3))];
        self.used.push(choice.id);
        Some(choice)
    }

    fn exercise(&self, e: &'static Entry, dose: &Dose, warm: bool) -> Exercise {
        let mut work = if e.timed { Work::Time { secs: dose.secs } } else { Work::Reps { min: dose.reps.0, max: dose.reps.1 } };
        if warm {
            work = match (e.timed, e.id) {
                (true, "easy_bike") => Work::Time { secs: 120 },
                (true, _) => Work::Time { secs: 30 },
                (false, _) if e.per_side => Work::Reps { min: 5, max: 5 },
                (false, _) => Work::Reps { min: 8, max: 8 },
            };
        }
        let mut load = None;
        if !warm {
            if let Some(s) = progression::suggest(self.history, e.name, work, self.profile.units) {
                if library::loadable(e) {
                    load = s.load;
                }
                if s.work.is_timed() == work.is_timed() && (!library::loadable(e) || work.is_timed()) {
                    work = s.work;
                }
            }
        }
        Exercise {
            name: e.name.to_string(),
            key: Some(e.id.to_string()),
            sets: if dose.kind == BlockKind::Straight { dose.sets } else { 1 },
            work,
            load,
            per_side: e.per_side,
            rest_secs: dose.rest,
            cue: e.cue.to_string(),
            rpe: (!warm).then_some(dose.rpe),
        }
    }

    fn easy(&mut self, list: &[&'static str], prefer: &[&str], n: usize, kind: BlockKind, name: &str) -> Block {
        let mut ids: Vec<&'static str> = prefer.iter().filter_map(|p| list.iter().find(|x| *x == p).copied()).collect();
        ids.extend(list.iter().filter(|x| !prefer.contains(x)));
        let fitting: Vec<&'static Entry> =
            ids.iter().filter_map(|id| library::get(id)).filter(|e| library::fits(e, self.profile) && !self.used.contains(&e.id)).collect();
        // Vary the order a little among the best few.
        let mut chosen: Vec<&'static Entry> = Vec::new();
        let mut pool = fitting;
        while chosen.len() < n && !pool.is_empty() {
            let i = self.roll(pool.len().min(2));
            chosen.push(pool.remove(i));
        }
        let dose = Dose { kind, sets: 1, rounds: 1, reps: (8, 8), secs: 30, rest: 0, round_rest: 0, rpe: 3.0, rest_range: (0, 0) };
        let exercises = chosen
            .into_iter()
            .map(|e| {
                self.used.push(e.id);
                self.exercise(e, &dose, true)
            })
            .collect();
        Block { name: name.into(), kind, rounds: 1, round_rest_secs: 0, exercises }
    }

    fn warmup(&mut self, n: usize) -> Block {
        let prefer: &[&str] = match self.focus {
            Focus::Lower => &["leg_swings", "hip_90_90", "glute_bridge", "worlds_greatest_stretch"],
            Focus::Upper | Focus::Push | Focus::Pull => &["arm_circles", "band_pull_apart", "cat_cow", "open_book", "inchworm"],
            Focus::Cardio => &["march_in_place", "easy_bike", "leg_swings", "jumping_jacks"],
            Focus::Mobility => &["cat_cow", "open_book", "march_in_place"],
            _ => &["worlds_greatest_stretch", "inchworm", "cat_cow", "jumping_jacks", "march_in_place"],
        };
        self.easy(library::WARMUPS, prefer, n, BlockKind::Warmup, "Warm-up")
    }

    fn cooldown(&mut self, n: usize) -> Block {
        let prefer: &[&str] = match self.focus {
            Focus::Lower => &["hamstring_stretch", "hip_flexor_stretch", "figure_four_stretch", "pigeon_stretch"],
            Focus::Upper | Focus::Push | Focus::Pull => &["chest_stretch", "childs_pose", "downward_dog"],
            _ => &["childs_pose", "hamstring_stretch", "hip_flexor_stretch", "chest_stretch"],
        };
        self.easy(library::COOLDOWNS, prefer, n, BlockKind::Cooldown, "Cool-down")
    }

    /// The main blocks: a first block of the key work, then accessories (and
    /// a third block for long sessions), before fitting.
    fn main(&mut self, minutes: u16) -> Vec<Block> {
        let (mut first, mut second) = doses(self.profile.goal, self.focus);
        match self.profile.experience {
            Experience::New => {
                first.sets = first.sets.saturating_sub(1).max(2);
                first.rpe -= 1.0;
                if self.profile.goal == Goal::Strength {
                    first.reps = (6, 8);
                }
            }
            Experience::Experienced if matches!(self.profile.goal, Goal::Strength | Goal::Muscle) => first.sets += 1,
            _ => {}
        }
        let energy = self.energy;
        let tune = |d: &mut Dose| match energy {
            Energy::Low => {
                d.sets = d.sets.saturating_sub(1).max(2);
                d.rounds = d.rounds.saturating_sub(1).max(2);
                d.rpe -= 1.0;
            }
            Energy::High => {
                d.sets = (d.sets + 1).min(6);
                d.rpe = (d.rpe + 0.5).min(9.0);
            }
            Energy::Normal => {}
        };
        tune(&mut first);
        if energy == Energy::Low {
            tune(&mut second);
        }
        let grouped = |d: &Dose| d.kind != BlockKind::Straight;
        let n_first = if grouped(&first) { 4 } else if minutes < 25 { 1 } else { 2 };
        let n_second = if grouped(&second) && second.kind == BlockKind::Circuit { 3 } else { 2 };
        let mut patterns = slots(self.focus).iter().copied();
        let mut take = |b: &mut Self, n: usize, dose: &Dose, cardio_mix: bool, accessory: bool| -> Vec<Exercise> {
            let mut out = Vec::new();
            while out.len() < n {
                let Some(p) = patterns.next() else { break };
                if let Some(e) = b.pick(p, accessory) {
                    out.push(b.exercise(e, dose, false));
                }
                if cardio_mix && out.len() % 2 == 0 && out.len() < n {
                    if let Some(e) = b.pick(Pattern::Cardio, accessory) {
                        out.push(b.exercise(e, dose, false));
                    }
                }
            }
            out
        };
        let mix = self.profile.goal == Goal::FatLoss && !matches!(self.focus, Focus::Mobility | Focus::Core | Focus::Cardio);
        let mut blocks = Vec::new();
        let ex = take(self, n_first, &first, mix, false);
        blocks.push(self.block(ex, &first, true));
        if minutes >= 15 {
            let ex = take(self, n_second, &second, false, true);
            blocks.push(self.block(ex, &second, false));
        }
        if minutes >= 50 {
            let ex = take(self, 3, &second, false, true);
            let mut third = self.block(ex, &second, false);
            third.name = "Finisher".into();
            blocks.push(third);
        }
        blocks.retain(|b| !b.exercises.is_empty());
        blocks
    }

    fn block(&self, exercises: Vec<Exercise>, dose: &Dose, first: bool) -> Block {
        let kind = if exercises.len() == 1 && dose.kind != BlockKind::Straight { BlockKind::Straight } else { dose.kind };
        let mut exercises = exercises;
        if kind == BlockKind::Straight && dose.kind != BlockKind::Straight {
            for e in &mut exercises {
                e.sets = dose.rounds;
            }
        }
        let name = match (self.focus, kind, first) {
            (Focus::Mobility, _, true) => "Mobility flow",
            (Focus::Cardio, _, true) => "Intervals",
            (_, BlockKind::Straight, true) => "Main lifts",
            (_, BlockKind::Straight, false) => "Accessories",
            (Focus::Mobility, _, false) => "Core and control",
            (Focus::Cardio, _, false) => "Core finisher",
            (_, BlockKind::Superset, _) => "Superset",
            (_, _, true) => "Circuit",
            _ => "Second circuit",
        };
        let grouped = kind != BlockKind::Straight;
        Block {
            name: name.into(),
            kind,
            rounds: if grouped { dose.rounds } else { 1 },
            round_rest_secs: if grouped { dose.round_rest } else { 0 },
            exercises,
        }
    }

    /// Extra entries the fitting can add, best first.
    fn reserve(&mut self) -> Vec<&'static Entry> {
        let mut out = Vec::new();
        for p in slots(self.focus).iter().chain(slots(self.focus)) {
            if out.len() >= 10 {
                break;
            }
            if let Some(e) = self.pick(*p, true) {
                out.push(e);
            }
        }
        out
    }
}

/// Move sets, rounds, rests, timings and exercises until the estimate is
/// within the minutes (best within 4%, at worst the closest reachable), one
/// small change at a time, always the change that lands closest. Every knob
/// stays inside the goal's ranges; added exercises come from `reserve`.
fn fit(plan: &mut Plan, minutes: u16, goal: Goal, reserve: &mut Vec<&'static Entry>, b: &Builder) {
    let target = minutes as i64 * 60;
    let (first, second) = doses(goal, b.focus);
    for _ in 0..150 {
        let now = estimate_secs(plan) as i64;
        if (now - target).abs() * 25 <= target {
            break;
        }
        let grow = now < target;
        let d: i32 = if grow { 1 } else { -1 };
        // (distance, plan, reserve entries used)
        let mut best: Option<(i64, Plan, usize)> = None;
        let mut consider = |p: Plan, taken: usize| {
            let dist = (estimate_secs(&p) as i64 - target).abs();
            if dist < (now - target).abs() && best.as_ref().is_none_or(|(bd, _, _)| dist < *bd) {
                best = Some((dist, p, taken));
            }
        };
        let mains: Vec<usize> = (0..plan.blocks.len()).filter(|i| is_main(plan.blocks[*i].kind)).collect();
        for (n, &bi) in mains.iter().enumerate() {
            let blk = &plan.blocks[bi];
            let dose = if n == 0 { first } else { second };
            let grouped = blk.kind != BlockKind::Straight;
            if grouped {
                let rounds = blk.rounds as i32 + d;
                if (2..=6).contains(&rounds) {
                    let mut p = plan.clone();
                    p.blocks[bi].rounds = rounds as u8;
                    consider(p, 0);
                }
                let rest = blk.round_rest_secs as i32 + 15 * d;
                if (30..=120).contains(&rest) {
                    let mut p = plan.clone();
                    p.blocks[bi].round_rest_secs = rest as u16;
                    consider(p, 0);
                }
                if blk.exercises.iter().any(|e| e.work.is_timed()) {
                    let mut p = plan.clone();
                    let mut moved = false;
                    for e in &mut p.blocks[bi].exercises {
                        if let Work::Time { secs } = e.work {
                            let next = secs as i32 + 5 * d;
                            if (20..=60).contains(&next) {
                                e.work = Work::Time { secs: next as u16 };
                                moved = true;
                            }
                        }
                    }
                    if moved {
                        consider(p, 0);
                    }
                }
            } else {
                for ei in 0..blk.exercises.len() {
                    let sets = blk.exercises[ei].sets as i32 + d;
                    if (2..=6).contains(&sets) {
                        let mut p = plan.clone();
                        p.blocks[bi].exercises[ei].sets = sets as u8;
                        consider(p, 0);
                    }
                }
            }
            let rest = blk.exercises.first().map_or(0, |e| e.rest_secs as i32) + 15 * d;
            if (dose.rest_range.0 as i32..=dose.rest_range.1 as i32).contains(&rest) {
                let mut p = plan.clone();
                p.blocks[bi].exercises.iter_mut().for_each(|e| e.rest_secs = rest as u16);
                consider(p, 0);
            }
            if grow && blk.exercises.len() < 8 {
                if let Some(e) = reserve.first() {
                    let mut x = b.exercise(e, &dose, false);
                    if let Some(last) = blk.exercises.last() {
                        x.rest_secs = last.rest_secs;
                        x.sets = last.sets;
                    }
                    let mut p = plan.clone();
                    p.blocks[bi].exercises.push(x);
                    consider(p, 1);
                }
            }
            if !grow && blk.exercises.len() > 1 {
                let mut p = plan.clone();
                p.blocks[bi].exercises.pop();
                consider(p, 0);
            }
            if !grow && n > 0 {
                let mut p = plan.clone();
                p.blocks.remove(bi);
                consider(p, 0);
            }
        }
        if grow && mains.len() < 4 && reserve.len() >= 2 {
            let take = reserve.len().min(3);
            let exercises = reserve[..take].iter().map(|e| b.exercise(e, &second, false)).collect();
            let mut block = b.block(exercises, &second, false);
            block.name = "Finisher".into();
            let mut p = plan.clone();
            let at = p.blocks.len() - 1;
            p.blocks.insert(at, block);
            consider(p, take);
        }
        for kind in [BlockKind::Warmup, BlockKind::Cooldown] {
            if let Some(bi) = plan.blocks.iter().position(|x| x.kind == kind) {
                if !grow && plan.blocks[bi].exercises.len() > 2 {
                    let mut p = plan.clone();
                    p.blocks[bi].exercises.pop();
                    consider(p, 0);
                }
                // Short sessions: shorter holds, never under 20 s.
                if !grow && plan.blocks[bi].exercises.iter().any(|e| matches!(e.work, Work::Time { secs } if secs > 20)) {
                    let mut p = plan.clone();
                    for e in &mut p.blocks[bi].exercises {
                        if let Work::Time { secs } = e.work {
                            e.work = Work::Time { secs: secs.saturating_sub(5).max(20) };
                        }
                    }
                    consider(p, 0);
                }
            }
        }
        match best {
            Some((_, p, taken)) => {
                *plan = p;
                reserve.drain(..taken);
            }
            None => break,
        }
    }
}

fn default_title(focus: Focus, goal: Goal) -> String {
    let what = match focus {
        Focus::Auto | Focus::Full => "Full body",
        Focus::Upper => "Upper body",
        Focus::Lower => "Legs",
        Focus::Push => "Push",
        Focus::Pull => "Pull",
        Focus::Core => return "Core work".into(),
        Focus::Cardio => return "Cardio intervals".into(),
        Focus::Mobility => return "Mobility flow".into(),
    };
    let how = match goal {
        Goal::Strength => "strength",
        Goal::Muscle => "muscle",
        Goal::Endurance => "endurance",
        Goal::FatLoss => "circuit",
        Goal::Mobility => "and mobility",
        Goal::General => "workout",
    };
    format!("{what} {how}")
}

fn local_summary(plan: &Plan, why: &str, history: &[SessionLog], profile: &Profile) -> String {
    let mut first = String::new();
    let mut chars = why.chars();
    if let Some(c) = chars.next() {
        first.extend(c.to_uppercase());
        first.push_str(chars.as_str());
    }
    let mut out = format!("{first}.");
    let progress = plan.blocks.iter().filter(|b| is_main(b.kind)).flat_map(|b| &b.exercises).find_map(|e| {
        let s = progression::suggest(history, &e.name, e.work, profile.units)?;
        s.reason.starts_with("Up").then(|| format!("{} {}", e.name, lower_first(&s.reason.replacen(": ", ", ", 1))))
    });
    match progress {
        Some(p) => out.push_str(&format!(" Planned on your phone: {p}.")),
        None => out.push_str(" Planned on your phone while Violet was out of reach."),
    }
    two_sentences(&out)
}

fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_lowercase().chain(c).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Effort, SetLog, Units};

    const DAY: u64 = 86_400_000;
    const NOW: u64 = 1_767_225_600_000;

    fn profile(goal: Goal, experience: Experience, equipment: &[Equipment], limits: &[Limit]) -> Profile {
        Profile { goal, experience, equipment: equipment.to_vec(), limits: limits.to_vec(), ..Profile::default() }
    }

    fn gym() -> Profile {
        profile(Goal::Muscle, Experience::Some, &[Equipment::Dumbbells, Equipment::Bench], &[])
    }

    fn logged(name: &str, n: u8, reps: u16, load: Option<f32>) -> SetLog {
        SetLog {
            block: 1,
            exercise: 0,
            name: name.into(),
            set: n,
            target: Work::Reps { min: 8, max: 10 },
            reps: Some(reps),
            secs: None,
            load,
            skipped: false,
            at_ms: 0,
        }
    }

    fn legs_two_days_ago() -> Vec<SessionLog> {
        vec![SessionLog {
            plan_id: "p0".into(),
            title: "Leg day".into(),
            focus: Focus::Lower,
            started_ms: NOW - 2 * DAY - 2_400_000,
            ended_ms: NOW - 2 * DAY,
            sets: (1..=3).map(|n| logged("Goblet squat", n, 10, Some(35.0))).chain((1..=3).map(|n| logged("Dumbbell bench press", n, 10, Some(40.0)))).collect(),
            efforts: vec![("Goblet squat".into(), Effort::Good), ("Dumbbell bench press".into(), Effort::Good)],
            completed: true,
            units: Units::Lb,
            debrief: None,
        }]
    }

    /// The Codex rule the Mac checks: every object closed, every property required.
    fn strict(v: &Value) -> bool {
        if let Some(props) = v.get("properties").and_then(Value::as_object) {
            let required: Vec<&str> = v["required"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
            if v["additionalProperties"] != json!(false) || required.len() != props.len() || !props.keys().all(|k| required.contains(&k.as_str())) {
                return false;
            }
            if !props.values().all(strict) {
                return false;
            }
        } else if v.get("type") == Some(&json!("object")) {
            return false;
        }
        v.get("items").is_none_or(strict)
    }

    fn keywords(v: &Value, out: &mut Vec<String>) {
        if let Some(m) = v.as_object() {
            for (k, x) in m {
                out.push(k.clone());
                if k == "properties" {
                    x.as_object().into_iter().flat_map(|p| p.values()).for_each(|p| keywords(p, out));
                } else {
                    keywords(x, out);
                }
            }
        }
    }

    #[test]
    fn request_carries_the_facts_and_a_strict_schema() {
        let mut p = gym();
        p.limits = vec![Limit::Knees];
        p.minutes = 45;
        p.notes = "Training for a 10k in March".into();
        let ask = Ask { focus: Focus::Auto, minutes: 0, energy: Energy::Low, note: "no jumping please".into(), change: String::new() };
        let r = request(&p, &ask, &legs_two_days_ago(), NOW);
        for want in [
            "Build muscle (muscle)",
            "Bodyweight, Dumbbells, Bench (nothing else)",
            "go easy on: Knees",
            "Minutes: 45 (between 40 and 50",
            "Energy: Low",
            "no jumping please",
            "10k in March",
            "Phone's suggestion: Upper body (last workout was legs 2 days ago)",
            "Goblet squat 3x10 @35 lb (Good)",
            "Dumbbell bench press: 45 lb, 8\u{2013}10 reps. Up 5 lb: all sets hit 10 last time",
            "Incline push-up",
        ] {
            assert!(r.prompt.contains(want), "missing {want:?} in\n{}", r.prompt);
        }
        // Nothing they cannot do is offered.
        assert!(!r.prompt.contains("Back squat") && !r.prompt.contains("Jump squat"));
        assert!(r.system.contains("\"warmup\"") && r.system.contains("\"cooldown\"") && r.system.contains("120-180 s"));
        assert!(!r.system.contains("Previous plan"));
        let schema: Value = serde_json::from_str(&r.schema).unwrap();
        assert!(strict(&schema));
        let mut used = Vec::new();
        keywords(&schema, &mut used);
        let allowed = ["type", "properties", "required", "additionalProperties", "items", "enum", "minimum", "maximum"];
        assert!(used.iter().all(|k| allowed.contains(&k.as_str())), "{used:?}");
        assert_eq!(r.max_tokens, 1800);
        assert!(r.prompt.len() + r.system.len() < 12_000);
    }

    #[test]
    fn revise_sends_the_previous_plan_and_the_change() {
        let p = gym();
        let ask = Ask { focus: Focus::Upper, minutes: 30, change: "swap the push-ups".into(), ..Ask::default() };
        let prev = local(&p, &ask, &[], NOW, 1);
        let r = revise(&p, &ask, &[], &prev, NOW);
        assert!(r.prompt.contains("Change asked: \"swap the push-ups\""));
        assert!(r.prompt.contains("Previous plan:\n{"));
        assert!(r.system.contains("return the previous plan with only that change"));
        // The previous plan is in the answer's own shape: it parses back.
        let start = r.prompt.find("Previous plan:\n").unwrap() + 15;
        let text = &r.prompt[start..start + r.prompt[start..].find('\n').unwrap()];
        let back = parse(&serde_json::from_str(text).unwrap(), &p, &ask, "m", NOW).unwrap();
        assert_eq!(back.blocks.len(), prev.blocks.len());
        assert_eq!(back.minutes, prev.minutes);
    }

    const ANSWER: &str = r#"{
      "title": "Upper push and pull",
      "summary": "Legs were two days ago, so upper body today. Bench is up 5 lb after you hit 3x10.",
      "blocks": [
        {"name": "Warm-up", "kind": "warmup", "rounds": 1, "round_rest_secs": 0, "exercises": [
          {"name": "Arm circles", "sets": 1, "reps_min": null, "reps_max": null, "secs": 30, "load": null, "per_side": false, "rest_secs": 0, "rpe": null, "cue": "Small circles, then big"},
          {"name": "Cat-cow", "sets": 1, "reps_min": 8, "reps_max": 8, "secs": null, "load": null, "per_side": false, "rest_secs": 0, "rpe": null, "cue": "Move with your breath"}]},
        {"name": "Main lifts", "kind": "straight", "rounds": 1, "round_rest_secs": 0, "exercises": [
          {"name": "Dumbbell bench press", "sets": 3, "reps_min": 8, "reps_max": 10, "secs": null, "load": 45, "per_side": false, "rest_secs": 90, "rpe": 8, "cue": "Shoulder blades pinched"},
          {"name": "Single-arm dumbbell row", "sets": 3, "reps_min": 8, "reps_max": 10, "secs": null, "load": 37, "per_side": false, "rest_secs": 90, "rpe": 8, "cue": ""}]},
        {"name": "Superset", "kind": "superset", "rounds": 3, "round_rest_secs": 75, "exercises": [
          {"name": "Dumbbell shoulder press", "sets": 1, "reps_min": 10, "reps_max": 12, "secs": null, "load": null, "per_side": false, "rest_secs": 30, "rpe": 8, "cue": "Ribs down"},
          {"name": "Plank", "sets": 1, "reps_min": null, "reps_max": null, "secs": 40, "load": null, "per_side": false, "rest_secs": 30, "rpe": 7, "cue": "Squeeze your glutes"}]},
        {"name": "Cool-down", "kind": "cooldown", "rounds": 1, "round_rest_secs": 0, "exercises": [
          {"name": "Doorway chest stretch", "sets": 1, "reps_min": null, "reps_max": null, "secs": 30, "load": null, "per_side": true, "rest_secs": 0, "rpe": null, "cue": "Step through gently"}]}
      ]
    }"#;

    #[test]
    fn parses_a_realistic_answer() {
        let p = gym();
        let ask = Ask { focus: Focus::Auto, minutes: 30, ..Ask::default() };
        let plan = parse(&serde_json::from_str(ANSWER).unwrap(), &p, &ask, "flint", NOW).unwrap();
        assert_eq!(plan.title, "Upper push and pull");
        assert!(plan.summary.starts_with("Legs were two days ago"));
        assert_eq!(plan.source, Source::Violet { model: "flint".into() });
        assert_eq!(plan.id, format!("p{NOW}"));
        let kinds: Vec<BlockKind> = plan.blocks.iter().map(|b| b.kind).collect();
        assert_eq!(kinds, [BlockKind::Warmup, BlockKind::Straight, BlockKind::Superset, BlockKind::Cooldown]);
        let row = &plan.blocks[1].exercises[1];
        assert_eq!(row.key.as_deref(), Some("db_row"));
        assert!(row.per_side, "the library knows rows are per side");
        assert_eq!(row.load, Some(35.0));
        assert_eq!(row.cue, library::get("db_row").unwrap().cue);
        assert_eq!(plan.blocks[1].exercises[0].cue, "Shoulder blades pinched");
        assert_eq!(plan.blocks[2].exercises[1].work, Work::Time { secs: 40 });
        assert_eq!(plan.minutes, estimate_minutes(&plan));
        assert!((20..=40).contains(&plan.minutes), "{}", plan.minutes);
        assert_eq!(plan.intensity, 4);
    }

    #[test]
    fn parses_messy_answers() {
        let p = profile(Goal::General, Experience::Some, &[Equipment::Dumbbells], &[Limit::Knees]);
        let ask = Ask::default();
        let long = "x".repeat(500);
        let mut many = Vec::new();
        for i in 0..30 {
            many.push(json!({"name": format!("Mystery move {i}"), "reps": 10}));
        }
        let inner = json!({
            "title": "A very long title that goes on and on past the limit",
            "summary": "One. Two! Three? Four.",
            "notes": "extra field",
            "blocks": [
                {"name": "Main", "kind": "Straight Sets", "rounds": "1", "exercises": [
                    {"name": "Barbell back squat", "sets": "99", "reps": "8-12", "load": "135 lb", "rest": -5},
                    {"name": "Jump squats", "sets": 3, "reps_min": 12, "rest_secs": 45},
                    {"name": "Barbell zercher squat", "sets": 3, "reps": 5},
                    {"name": "Push-ups", "sets": 3.4, "reps_max": "15", "reps_min": "10", "rest_secs": "60 s", "cue": long, "rpe": "11"},
                    {"name": long, "sets": 2, "reps": "8 to 10"},
                    {"name": "", "sets": 3},
                    {"sets": 3},
                    "not an exercise"
                ]},
                {"name": "Circuit", "type": "circuit", "rounds": 99, "round_rest": 400, "exercises": many},
                {"name": "Finisher circuit", "exercises": [{"name": "Plank", "secs": 2000}]},
                {"name": "Empty", "kind": "straight", "exercises": []}
            ]
        });
        let wrapped = json!({ "plan": inner.to_string() });
        let plan = parse(&wrapped, &p, &ask, "m", NOW).unwrap();
        assert!(plan.title.chars().count() <= TITLE_CHARS && plan.title.starts_with("A very long title"), "{}", plan.title);
        assert_eq!(plan.summary, "One. Two!");
        assert_eq!(plan.blocks.first().unwrap().kind, BlockKind::Warmup, "a warm-up is added");
        assert_eq!(plan.blocks.last().unwrap().kind, BlockKind::Cooldown, "a cool-down is added");
        let main = &plan.blocks[1];
        let squat = &main.exercises[0];
        assert_eq!(squat.key.as_deref(), Some("goblet_squat"), "back squat needs a barbell: swapped");
        assert_eq!((squat.sets, squat.work, squat.load, squat.rest_secs), (8, Work::Reps { min: 8, max: 12 }, None, 0));
        assert!(main.exercises.iter().all(|e| e.key.as_deref() != Some("jump_squat")), "jump squats load the knees");
        assert!(main.exercises.iter().all(|e| !e.name.contains("zercher")), "no barbell");
        let push = main.exercises.iter().find(|e| e.key.as_deref() == Some("push_up")).unwrap();
        assert_eq!((push.sets, push.work, push.rest_secs, push.rpe), (3, Work::Reps { min: 10, max: 15 }, 60, Some(10.0)));
        assert_eq!(push.cue.chars().count(), CUE_CHARS);
        let named = main.exercises.iter().find(|e| e.name.starts_with("xxx")).unwrap();
        assert_eq!((named.name.chars().count(), named.work), (NAME_CHARS, Work::Reps { min: 8, max: 10 }));
        let circuit = &plan.blocks[2];
        assert_eq!((circuit.kind, circuit.rounds, circuit.round_rest_secs, circuit.exercises.len()), (BlockKind::Circuit, 8, 300, MAX_EXERCISES));
        let finisher = &plan.blocks[3];
        assert_eq!(finisher.kind, BlockKind::Straight, "a circuit of one is straight sets");
        assert_eq!(finisher.exercises[0].work, Work::Time { secs: 900 });
        assert!(plan.blocks.iter().all(|b| !b.exercises.is_empty()));
        for b in &plan.blocks {
            for e in &b.exercises {
                if let Some(k) = &e.key {
                    assert!(library::fits(library::get(k).unwrap(), &p), "{k}");
                }
            }
        }
    }

    #[test]
    fn caps_blocks_and_rejects_hostile_answers() {
        let p = gym();
        let ask = Ask::default();
        let blocks: Vec<Value> = (0..20).map(|i| json!({"name": format!("B{i}"), "kind": "circuit", "exercises": [{"name": "Plank", "secs": 30}, {"name": "Push-up", "reps": 10}]})).collect();
        let plan = parse(&json!({ "blocks": blocks }), &p, &ask, "m", NOW).unwrap();
        assert_eq!(plan.blocks.len(), MAX_BLOCKS);
        for bad in [
            json!(null),
            json!(42),
            json!("not json"),
            json!({}),
            json!({"blocks": []}),
            json!({"blocks": "lots"}),
            json!({"blocks": [{"exercises": [{"name": ""}, {"name": 7}]}]}),
            json!({"blocks": [{"exercises": [{"name": "Cable woodchopper"}]}]}),
        ] {
            assert!(parse(&bad, &p, &ask, "m", NOW).is_err(), "{bad}");
        }
        // A move that loads a limit is swapped for one of the same pattern that does not.
        let careful = profile(Goal::General, Experience::New, &[Equipment::Barbell], &[Limit::LowerBack]);
        let plan = parse(&json!({"blocks": [{"exercises": [{"name": "Deadlift", "reps": 5}]}]}), &careful, &ask, "m", NOW).unwrap();
        let swapped = &plan.blocks[1].exercises[0];
        assert_eq!(library::get(swapped.key.as_deref().unwrap()).unwrap().pattern, Pattern::Hinge);
        assert!(library::fits(library::get(swapped.key.as_deref().unwrap()).unwrap(), &careful));
    }

    fn exercise(name: &str, sets: u8, work: Work, rest: u16) -> Exercise {
        Exercise { name: name.into(), key: None, sets, work, load: None, per_side: false, rest_secs: rest, cue: String::new(), rpe: None }
    }

    fn block(kind: BlockKind, rounds: u8, round_rest_secs: u16, exercises: Vec<Exercise>) -> Block {
        Block { name: "b".into(), kind, rounds, round_rest_secs, exercises }
    }

    fn plan_of(blocks: Vec<Block>) -> Plan {
        Plan {
            id: "p".into(),
            title: "t".into(),
            summary: String::new(),
            minutes: 0,
            intensity: 0,
            blocks,
            source: Source::Local,
            created_ms: 0,
            ask: Ask::default(),
        }
    }

    #[test]
    fn estimates_time_the_way_the_session_runs() {
        let ten = Work::Reps { min: 10, max: 10 };
        let straight = block(BlockKind::Straight, 1, 0, vec![exercise("Squat", 3, ten, 60)]);
        let cool = block(BlockKind::Cooldown, 1, 0, vec![exercise("Stretch", 1, Work::Time { secs: 30 }, 0)]);
        // 3 x (30 + 60) - 60 + 20, then 35 + 20, no move rest before the cool-down.
        assert_eq!(estimate_secs(&plan_of(vec![straight.clone(), cool.clone()])), 230 + 55);
        assert_eq!(estimate_minutes(&plan_of(vec![straight.clone(), cool])), 5);
        let superset = block(BlockKind::Superset, 3, 60, vec![exercise("A", 1, ten, 15), exercise("B", 1, Work::Time { secs: 30 }, 15)]);
        // Rounds of 30 + 15 + 35, round rests between, 20 s per exercise.
        assert_eq!(block_secs(&superset), 3 * 80 + 2 * 60 + 40);
        assert_eq!(estimate_secs(&plan_of(vec![straight, superset])), 230 + 60 + 400);
        let mut sides = exercise("Lunge", 1, ten, 0);
        sides.per_side = true;
        assert_eq!(effort_secs(&sides), 60);
    }

    fn profiles() -> Vec<Profile> {
        vec![
            profile(Goal::General, Experience::New, &[], &[Limit::Knees]),
            profile(Goal::Muscle, Experience::Some, &[Equipment::Dumbbells, Equipment::Bench], &[]),
            profile(Goal::Strength, Experience::Experienced, &Equipment::ALL, &[Limit::LowerBack]),
            profile(Goal::FatLoss, Experience::Some, &[Equipment::Kettlebell, Equipment::Bands], &[Limit::Wrists, Limit::Shoulders]),
            profile(Goal::Endurance, Experience::Some, &[Equipment::Cardio, Equipment::PullupBar], &[Limit::Neck]),
            profile(Goal::Mobility, Experience::New, &[Equipment::Bands], &[]),
        ]
    }

    #[test]
    fn local_plans_fit_the_minutes_equipment_and_limits() {
        let history = legs_two_days_ago();
        for p in profiles() {
            for focus in Focus::ALL {
                for minutes in [20u16, 30, 45, 60] {
                    for energy in [Energy::Low, Energy::Normal, Energy::High] {
                        let ask = Ask { focus, minutes, energy, ..Ask::default() };
                        let plan = local(&p, &ask, &history, NOW, minutes as u64);
                        let what = format!("{:?} {:?} {focus:?} {minutes} {energy:?}: {plan:#?}", p.goal, p.equipment);
                        let off = (plan.minutes as i32 - minutes as i32).abs();
                        assert!(off * 10 <= minutes as i32, "{} min for {what}", plan.minutes);
                        assert_eq!(plan.blocks.first().map(|b| b.kind), Some(BlockKind::Warmup), "{what}");
                        assert_eq!(plan.blocks.last().map(|b| b.kind), Some(BlockKind::Cooldown), "{what}");
                        assert!(plan.blocks.iter().filter(|b| is_main(b.kind)).count() >= 1, "{what}");
                        assert!(plan.blocks.len() <= MAX_BLOCKS && plan.blocks.iter().all(|b| (1..=MAX_EXERCISES).contains(&b.exercises.len())), "{what}");
                        let warm = &plan.blocks[0].exercises;
                        assert!((2..=3).contains(&warm.len()), "{what}");
                        for b in &plan.blocks {
                            for e in &b.exercises {
                                let entry = library::get(e.key.as_deref().unwrap()).unwrap();
                                assert!(library::fits(entry, &p), "{} for {what}", entry.id);
                            }
                        }
                        assert!(plan.title.chars().count() <= TITLE_CHARS);
                        assert!((1..=5).contains(&plan.intensity));
                        assert_eq!(plan.source, Source::Local);
                    }
                }
            }
        }
    }

    #[test]
    fn local_is_deterministic_balanced_and_progressive() {
        let p = gym();
        let ask = Ask { focus: Focus::Auto, minutes: 40, ..Ask::default() };
        let h = legs_two_days_ago();
        let a = local(&p, &ask, &h, NOW, 7);
        assert_eq!(a, local(&p, &ask, &h, NOW, 7));
        let names = |pl: &Plan| pl.blocks.iter().flat_map(|b| b.exercises.iter().map(|e| e.name.clone())).collect::<Vec<_>>();
        assert!((0..8).any(|s| names(&local(&p, &ask, &h, NOW, s)) != names(&a)), "seeds vary the picks");
        // Legs two days ago: upper body today, said in the summary.
        assert_eq!(a.title, "Upper body muscle");
        assert!(a.summary.starts_with("Last workout was legs 2 days ago."), "{}", a.summary);
        let main: Vec<&Exercise> = a.blocks.iter().filter(|b| is_main(b.kind)).flat_map(|b| &b.exercises).collect();
        assert!(main.iter().all(|e| !library::get(e.key.as_deref().unwrap()).unwrap().pattern.lower_body()), "{main:#?}");
        // A bench press done before gets its progressed load.
        let bench = Ask { focus: Focus::Push, minutes: 40, ..Ask::default() };
        let pushes = (0..6).map(|s| local(&p, &bench, &h, NOW, s)).find_map(|pl| {
            pl.blocks[1].exercises.iter().find(|e| e.key.as_deref() == Some("db_bench_press")).cloned()
        });
        let pushes = pushes.expect("dumbbell bench press leads some push day");
        assert_eq!((pushes.load, pushes.work), (Some(45.0), Work::Reps { min: 8, max: 10 }));
    }

    #[test]
    fn adjust_moves_the_dose_both_ways() {
        let p = gym();
        let mut plan = parse(&serde_json::from_str(ANSWER).unwrap(), &p, &Ask::default(), "m", NOW).unwrap();
        plan.blocks[1].exercises[0].load = Some(45.0);
        let harder = adjust(&plan, true, &p);
        let easier = adjust(&plan, false, &p);
        let bench = |pl: &Plan| pl.blocks[1].exercises[0].clone();
        assert_eq!((bench(&harder).sets, bench(&harder).load, bench(&harder).rest_secs), (4, Some(50.0), 75));
        assert_eq!((bench(&easier).sets, bench(&easier).load, bench(&easier).rest_secs), (2, Some(40.0), 105));
        assert_eq!((harder.blocks[2].rounds, easier.blocks[2].rounds), (4, 2));
        assert_eq!(harder.blocks[2].exercises[1].work, Work::Time { secs: 50 });
        assert_eq!(harder.blocks[0], plan.blocks[0], "the warm-up stays");
        assert!(harder.minutes > plan.minutes && easier.minutes < plan.minutes);
        assert_eq!(harder.ask.change, "harder");
        assert_eq!(names(&harder), names(&plan));
    }

    fn names(p: &Plan) -> Vec<String> {
        p.blocks.iter().flat_map(|b| b.exercises.iter().map(|e| e.name.clone())).collect()
    }

    #[test]
    fn swap_keeps_the_dose() {
        let p = gym();
        let plan = parse(&serde_json::from_str(ANSWER).unwrap(), &p, &Ask::default(), "m", NOW).unwrap();
        let h = legs_two_days_ago();
        let s = swap(&plan, 1, 1, "chest_supported_row", &p, &h);
        let e = &s.blocks[1].exercises[1];
        assert_eq!((e.name.as_str(), e.key.as_deref(), e.sets, e.rest_secs, e.load), ("Chest-supported row", Some("chest_supported_row"), 3, 90, None));
        assert_eq!(e.work, plan.blocks[1].exercises[1].work);
        let s = swap(&plan, 1, 1, "db_bench_press", &p, &h);
        assert_eq!(s.blocks[1].exercises[1].load, Some(45.0), "progression has one");
        let s = swap(&plan, 1, 1, "side_plank", &p, &h);
        assert_eq!((s.blocks[1].exercises[1].work, s.blocks[1].exercises[1].per_side), (Work::Time { secs: 40 }, true));
        assert_eq!(swap(&plan, 9, 0, "plank", &p, &h), plan);
        assert_eq!(swap(&plan, 1, 9, "plank", &p, &h), plan);
        assert_eq!(swap(&plan, 1, 0, "nope", &p, &h), plan);
    }
}
