//! What the coach says. Every line is built here from the plan and the
//! session's events, as plain text, so the full set of lines a workout can
//! need is known before it starts (`lines`), and Violet renders them all
//! while you look at the plan. During the workout nothing waits on the
//! network: `say` picks a line and the audio engine plays its cached clip.
//! Lines are short (under ~14 words), warm and direct, like a good coach in
//! your ear: name, numbers, one cue. Never the same praise twice in a row.
//!
//! Numbers are digits (the voice reads them well), except the countdown
//! words. `say` only ever returns a text `lines` lists: when the ideal line
//! was not prerendered (a rest made longer, a skipped exercise), it falls
//! back to a shorter one that was.
//! OWNER: session agent.
use crate::model::{Block, BlockKind, Exercise, Plan, Profile, Work};
use crate::session::{Event, Session, Step};

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// Empty: the tone only (voice off, or no clip for this moment).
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

const COUNT: [&str; 3] = ["One", "Two", "Three"];
const GO: &str = "Go.";
const HALFWAY: [&str; 3] = ["Halfway.", "Halfway there.", "Halfway. Stay steady."];
const SWITCH: &str = "Switch sides.";
const TEN_LEFT: [&str; 3] = ["Ten seconds left.", "Ten more seconds.", "Last ten seconds. Hold on."];
const REST_TEN: &str = "Ten seconds.";
const HOW: [&str; 3] = ["How did that feel?", "How was that one?", "How did that go?"];
const LAST_SET: [&str; 3] = ["Last set. Make it count.", "Last set. Finish strong.", "Last set. Everything you've got."];
const LAST_ROUND: [&str; 3] =
    ["Last round. Make it count.", "Last round. Finish strong.", "Last round. Everything you've got."];
const FINISHED: [&str; 3] = [
    "That's the workout. Great work today.",
    "And that's a wrap. Strong session today.",
    "All done. That was a solid workout.",
];
const PAUSED: &str = "Paused. Take your time.";
const RESUMED: [&str; 3] = ["Back to it.", "Here we go.", "Picking it back up."];
/// A rest whose length was not prerendered.
const BREATHER: &str = "Take a breather.";
/// Phrasings of a rest between sets of one exercise; the praise rotates.
const REST_VARIANTS: usize = 3;

/// Every line a session of this plan can say (deduplicated, stable order:
/// the generic ones first, then per exercise), for prerendering.
pub fn lines(plan: &Plan, profile: &Profile) -> Vec<String> {
    let mut out = common_lines();
    let steps = Session::steps(plan);
    for (i, step) in steps.iter().enumerate() {
        let block = &plan.blocks[step.block];
        let ex = &block.exercises[step.exercise];
        if step.first_of_exercise {
            out.push(intro(block, ex, profile));
            out.push(next_line(ex));
            if grouped(block.kind) && step.exercise > 0 {
                out.push(name_line(ex));
            }
        }
        if let Some(text) = set_line(block.kind, step) {
            out.push(text);
        }
        if step.rest_secs > 0 {
            if let Some(next) = steps.get(i + 1) {
                if (next.block, next.exercise) == (step.block, step.exercise) {
                    out.extend((0..REST_VARIANTS).map(|v| rest_same(step.rest_secs, v)));
                } else {
                    out.push(rest_next(step.rest_secs, &plan.blocks[next.block].exercises[next.exercise]));
                }
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|line| seen.insert(line.clone()));
    out
}

/// The generic lines every workout uses (numbers, go, rest words, praise).
pub fn common_lines() -> Vec<String> {
    let mut out: Vec<&str> = Vec::new();
    out.extend(COUNT.iter().rev());
    out.push(GO);
    out.extend(HALFWAY);
    out.push(SWITCH);
    out.extend(TEN_LEFT);
    out.push(REST_TEN);
    out.push(BREATHER);
    out.extend(HOW);
    out.extend(LAST_SET);
    out.extend(LAST_ROUND);
    out.extend([BlockKind::Warmup, BlockKind::Straight, BlockKind::Superset, BlockKind::Circuit, BlockKind::Cooldown].map(block_line));
    out.extend(FINISHED);
    out.push(PAUSED);
    out.extend(RESUMED);
    out.into_iter().map(String::from).collect()
}

/// What to say for an event (None: nothing, or a tone only). Must only return
/// texts that `lines(plan)` lists. `turn` varies praise and phrasing.
pub fn say(event: &Event, session: &Session, profile: &Profile, turn: u32) -> Option<Line> {
    let plan = &session.plan;
    let pick = |options: &[&str]| options[turn as usize % options.len()].to_string();
    let (candidates, urgent, tone): (Vec<String>, bool, Option<Tone>) = match event {
        Event::Begin { step, first } => {
            let step_data = session.steps.get(*step)?;
            let block = &plan.blocks[step_data.block];
            let ex = &block.exercises[step_data.exercise];
            let mut options = Vec::new();
            if !*first {
                let rotate = session.sets_done();
                if grouped(block.kind) && step_data.exercise > 0 {
                    options.push(name_line(ex));
                } else if step_data.set == step_data.of {
                    let last = if grouped(block.kind) { LAST_ROUND } else { LAST_SET };
                    options.push(last[rotate % last.len()].to_string());
                } else if let Some(text) = set_line(block.kind, step_data) {
                    options.push(text);
                }
            }
            options.push(intro(block, ex, profile));
            // A bell when a rest (or the set before) ends, not at the start.
            (options, false, (*step > 0).then_some(Tone::Done))
        }
        Event::Count { secs: secs @ 1..=3 } => (vec![COUNT[usize::from(*secs) - 1].to_string()], true, Some(Tone::Tick)),
        Event::Count { .. } => return None,
        Event::Halfway => {
            let per_side = session
                .current_step()
                .and_then(|i| session.steps.get(i))
                .is_some_and(|s| plan.blocks[s.block].exercises[s.exercise].per_side);
            (vec![if per_side { SWITCH.to_string() } else { pick(&HALFWAY) }], false, None)
        }
        Event::TenLeft => (vec![pick(&TEN_LEFT)], false, None),
        Event::Go => (vec![GO.to_string()], true, Some(Tone::Go)),
        Event::Rest { secs, next } => {
            let mut options = Vec::new();
            match next.and_then(|n| session.steps.get(n).map(|s| (n, s))) {
                Some((n, upcoming)) => {
                    let ex = &plan.blocks[upcoming.block].exercises[upcoming.exercise];
                    // The step it naturally follows decides "same again" or "next, X".
                    let same = n
                        .checked_sub(1)
                        .and_then(|p| session.steps.get(p))
                        .is_some_and(|p| (p.block, p.exercise) == (upcoming.block, upcoming.exercise));
                    if same {
                        options.push(rest_same(*secs, session.sets_done() % REST_VARIANTS));
                        options.push(BREATHER.to_string());
                    } else {
                        options.push(rest_next(*secs, ex));
                        options.push(next_line(ex));
                    }
                }
                None => options.push(BREATHER.to_string()),
            }
            (options, false, Some(Tone::Done))
        }
        Event::RestTen => (vec![REST_TEN.to_string()], false, None),
        Event::HowWasIt { .. } => (vec![pick(&HOW)], false, None),
        Event::NewBlock { block } => (vec![block_line(plan.blocks.get(*block)?.kind).to_string()], false, None),
        Event::Finished => (vec![pick(&FINISHED)], false, Some(Tone::Finish)),
        Event::Paused => (vec![PAUSED.to_string()], true, None),
        Event::Resumed => (vec![pick(&RESUMED)], false, None),
    };
    let tone_only = || tone.map(|t| Line { text: String::new(), urgent, tone: Some(t) });
    if !profile.voice {
        return tone_only();
    }
    let listed = lines(plan, profile);
    match candidates.into_iter().find(|c| listed.contains(c)) {
        Some(text) => Some(Line { text, urgent, tone }),
        None => tone_only(),
    }
}

/// A load spoken: "35 pounds", "22 and a half kilos".
pub fn spoken_load(load: f32, profile: &Profile) -> String {
    let plural = profile.units.spoken();
    let single = plural.trim_end_matches('s');
    let quarters = (load * 4.0).round();
    if (load * 4.0 - quarters).abs() > 0.01 || quarters < 0.0 {
        let digits = format!("{load:.1}");
        return format!("{} {plural}", digits.trim_end_matches('0').trim_end_matches('.'));
    }
    let quarters = quarters as u32;
    let whole = quarters / 4;
    match (whole, quarters % 4) {
        (1, 0) => format!("1 {single}"),
        (w, 0) => format!("{w} {plural}"),
        (0, 2) => format!("half a {single}"),
        (0, q) => format!("{} {plural}", if q == 1 { "0.25" } else { "0.75" }),
        (w, 2) => format!("{w} and a half {plural}"),
        (w, 1) => format!("{w} and a quarter {plural}"),
        (w, _) => format!("{w} and three quarters {plural}"),
    }
}

fn grouped(kind: BlockKind) -> bool {
    matches!(kind, BlockKind::Superset | BlockKind::Circuit)
}

/// The exercise announced in full: "Goblet squats. 3 sets of 10, 35 pounds.
/// Chest up, sit between your heels."
fn intro(block: &Block, ex: &Exercise, profile: &Profile) -> String {
    let count = if grouped(block.kind) { block.rounds.max(1) } else { ex.sets.max(1) };
    let unit = if grouped(block.kind) { "rounds" } else { "sets" };
    let side = if ex.per_side { " each side" } else { "" };
    let amount = match ex.work {
        Work::Reps { min, max } => {
            let n = if min == max { format!("{max}") } else { format!("{min} to {max}") };
            match (count, ex.per_side) {
                (1, true) => format!("{n}{side}"),
                (1, false) if min == max && max == 1 => "1 rep".to_string(),
                (1, false) => format!("{n} reps"),
                (c, _) => format!("{c} {unit} of {n}{side}"),
            }
        }
        Work::Time { secs } if count == 1 => format!("{}{side}", duration(secs)),
        Work::Time { secs } => format!("{count} {unit} of {}{side}", duration(secs)),
    };
    let load = match ex.load {
        Some(l) if l > 0.0 => format!(", {}", spoken_load(l, profile)),
        _ => String::new(),
    };
    let mut text = format!("{}. {amount}{load}.", name(ex));
    let cue = ex.cue.trim();
    if !cue.is_empty() {
        text.push(' ');
        text.push_str(cue);
        if !cue.ends_with(['.', '!', '?']) {
            text.push('.');
        }
    }
    text
}

/// "Push-ups." for the later exercises of a superset or circuit round.
fn name_line(ex: &Exercise) -> String {
    format!("{}.", name(ex))
}

fn next_line(ex: &Exercise) -> String {
    format!("Next, {}.", mid_sentence(&name(ex)))
}

/// "Set 2 of 3." / "Round 2 of 3." for a set that is neither the first said
/// nor the last (those have their own lines).
fn set_line(kind: BlockKind, step: &Step) -> Option<String> {
    if step.set < 2 || step.set >= step.of {
        return None;
    }
    if grouped(kind) {
        (step.exercise == 0).then(|| format!("Round {} of {}.", step.set, step.of))
    } else {
        Some(format!("Set {} of {}.", step.set, step.of))
    }
}

fn rest_same(secs: u16, variant: usize) -> String {
    let d = duration(secs);
    match variant % REST_VARIANTS {
        0 => format!("Rest {d}."),
        1 => format!("Good set. Rest {d}."),
        _ => format!("Nice work. Take {d}."),
    }
}

fn rest_next(secs: u16, ex: &Exercise) -> String {
    format!("Rest {}. Next, {}.", duration(secs), mid_sentence(&name(ex)))
}

fn block_line(kind: BlockKind) -> &'static str {
    match kind {
        BlockKind::Warmup => "Warm-up. Ease into it.",
        BlockKind::Straight => "On to the main work.",
        BlockKind::Superset => "Superset time.",
        BlockKind::Circuit => "Circuit time.",
        BlockKind::Cooldown => "Cool-down. Slow your breathing.",
    }
}

/// "90 seconds", "1 minute", "2 minutes", "2 and a half minutes".
fn duration(secs: u16) -> String {
    let minutes = secs / 60;
    match secs {
        1 => "1 second".to_string(),
        60 => "1 minute".to_string(),
        s if s >= 120 && s % 60 == 0 => format!("{minutes} minutes"),
        s if s >= 150 && s % 30 == 0 => format!("{minutes} and a half minutes"),
        s => format!("{s} seconds"),
    }
}

fn name(ex: &Exercise) -> String {
    ex.name.trim().trim_end_matches('.').to_string()
}

/// "Push-ups" → "push-ups" after "Next,"; "RDL" stays.
fn mid_sentence(name: &str) -> String {
    let mut chars = name.chars();
    match (chars.next(), chars.next()) {
        (Some(a), Some(b)) if a.is_uppercase() && !b.is_uppercase() => a.to_lowercase().chain(name[a.len_utf8()..].chars()).collect(),
        _ => name.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Units;
    use crate::session::tests::{block, ex, full_plan, plan, reps, secs};
    use crate::session::Phase;

    fn profile() -> Profile {
        Profile::default()
    }

    fn squats() -> Plan {
        let mut squat = ex("Goblet squats", 3, reps(10), Some(35.0), 90);
        squat.cue = "Chest up, sit between your heels".into();
        let pushup = ex("Push-ups", 2, Work::Reps { min: 8, max: 12 }, None, 60);
        plan(vec![block("Strength", BlockKind::Straight, 1, 0, vec![squat, pushup])])
    }

    /// Drives a session with a mix of taps, saying every event as it comes.
    /// `script(t, session)` may act; returns every line said.
    fn simulate(p: Plan, prof: &Profile, dt: u64, mut act: impl FnMut(u64, &mut Session) -> Vec<Event>) -> Vec<(Event, Option<Line>)> {
        let mut s = Session::new(p, 0);
        s.units = prof.units;
        let mut said = Vec::new();
        let mut turn = 0u32;
        let mut t = 0u64;
        let mut events = s.start(0);
        let mut guard = 0;
        loop {
            for e in events.drain(..) {
                let line = say(&e, &s, prof, turn);
                if line.as_ref().is_some_and(|l| !l.text.is_empty()) {
                    turn += 1;
                }
                said.push((e, line));
            }
            if s.finished() {
                break;
            }
            guard += 1;
            assert!(guard < 200_000, "never finished");
            t += dt;
            events = s.tick(t);
            events.extend(act(t, &mut s));
        }
        said
    }

    /// Done after 8 s of reps work, every so often a skip, a pause or more rest.
    fn busy_user(seed: u64) -> impl FnMut(u64, &mut Session) -> Vec<Event> {
        let mut since = 0u64;
        let mut n = seed;
        move |t, s| {
            n = n.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            let roll = (n >> 33) % 1000;
            let phase = s.view(t).phase;
            let mut ev = Vec::new();
            match phase {
                Phase::Paused if roll < 100 => ev = s.resume(t),
                Phase::Paused => {}
                _ if roll < 3 => ev = s.pause(t),
                _ if roll < 5 => ev = s.skip(t),
                _ if roll < 6 => ev = s.skip_exercise(t),
                _ if roll < 9 => ev = s.add_rest(t, 15),
                Phase::Rest { .. } if roll < 20 => ev = s.skip_rest(t),
                Phase::GetReady { .. } if roll < 12 => ev = s.done(t, None, None),
                Phase::Work { until_ms: Some(_) } if roll < 11 => ev = s.done(t, None, None),
                Phase::Work { until_ms: None } if t - since >= 8_000 => {
                    ev = s.done(t, None, None);
                    if roll < 50 {
                        s.rate("Push-ups", crate::model::Effort::Good);
                    }
                }
                _ => {}
            }
            if !matches!(s.view(t).phase, Phase::Work { until_ms: None }) || ev.iter().any(|e| matches!(e, Event::Begin { .. })) {
                since = t;
            }
            ev
        }
    }

    fn plans() -> Vec<Plan> {
        let mut circuit_only = plan(vec![block(
            "Circuit",
            BlockKind::Circuit,
            3,
            60,
            vec![
                ex("Burpees", 1, secs(30), None, 15),
                ex("Kettlebell swings", 1, reps(15), Some(16.0), 15),
                ex("RDL", 1, Work::Reps { min: 8, max: 10 }, Some(22.5), 15),
            ],
        )]);
        circuit_only.id = "c".into();
        let mut side = ex("Split squat", 3, reps(8), Some(20.0), 75);
        side.per_side = true;
        let mut timed_side = ex("Side plank", 2, secs(30), None, 30);
        timed_side.per_side = true;
        let per_side = plan(vec![
            block("Legs", BlockKind::Straight, 1, 0, vec![side, timed_side]),
            block("Cool-down", BlockKind::Cooldown, 1, 0, vec![ex("Hamstring stretch", 1, secs(150), None, 0)]),
        ]);
        vec![full_plan(), squats(), circuit_only, per_side]
    }

    fn speaks(e: &Event) -> bool {
        !matches!(e, Event::Count { secs: 4 | 5 })
    }

    #[test]
    fn every_line_said_was_listed_and_every_event_is_voiced() {
        for units in [Units::Lb, Units::Kg] {
            let prof = Profile { units, ..profile() };
            for (k, p) in plans().into_iter().enumerate() {
                let listed = lines(&p, &prof);
                let runs = [
                    simulate(p.clone(), &prof, 100, busy_user(k as u64)),
                    simulate(p.clone(), &prof, 1_700, busy_user(k as u64 + 7)),
                    simulate(p.clone(), &prof, 100, busy_user(k as u64 + 99)),
                ];
                for said in runs {
                    for (event, line) in &said {
                        if speaks(event) {
                            let line = line.as_ref().unwrap_or_else(|| panic!("nothing said for {event:?}"));
                            assert!(!line.text.is_empty(), "no words for {event:?}");
                        }
                        if let Some(line) = line {
                            assert!(line.text.is_empty() || listed.contains(&line.text), "unlisted: {:?}", line.text);
                            assert!(line.text.split_whitespace().count() <= 16, "too long: {:?}", line.text);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_plain_run_says_the_ideal_lines() {
        let prof = profile();
        let mut done_at = 0;
        let said = simulate(squats(), &prof, 100, move |t, s| {
            if matches!(s.view(t).phase, Phase::Work { until_ms: None }) {
                if done_at == 0 {
                    done_at = t + 20_000;
                }
                if t >= done_at {
                    done_at = 0;
                    return s.done(t, None, None);
                }
            }
            Vec::new()
        });
        let texts: Vec<String> = said.into_iter().filter_map(|(_, l)| l.map(|l| l.text)).collect();
        assert_eq!(
            texts,
            vec![
                "Goblet squats. 3 sets of 10, 35 pounds. Chest up, sit between your heels.",
                "Good set. Rest 90 seconds.",
                "Ten seconds.",
                "Set 2 of 3.",
                "Nice work. Take 90 seconds.",
                "Ten seconds.",
                "Last set. Everything you've got.",
                "How was that one?",
                "Rest 90 seconds. Next, push-ups.",
                "Ten seconds.",
                "Push-ups. 2 sets of 8 to 12. Push-ups cue.",
                "Good set. Rest 1 minute.",
                "Ten seconds.",
                "Last set. Finish strong.",
                "How did that go?",
                "That's the workout. Great work today.",
            ]
        );
    }

    #[test]
    fn praise_never_repeats_back_to_back() {
        let prof = profile();
        let p = plan(vec![block("B", BlockKind::Straight, 1, 0, vec![ex("Squat", 8, reps(5), None, 60)])]);
        let said = simulate(p, &prof, 500, |t, s| {
            if matches!(s.view(t).phase, Phase::Work { until_ms: None }) {
                s.done(t, None, None)
            } else {
                Vec::new()
            }
        });
        let rests: Vec<String> = said
            .iter()
            .filter(|(e, _)| matches!(e, Event::Rest { .. }))
            .filter_map(|(_, l)| l.as_ref().map(|l| l.text.clone()))
            .collect();
        assert_eq!(rests.len(), 7);
        assert!(rests.windows(2).all(|w| w[0] != w[1]), "{rests:?}");
        let lasts: Vec<&str> = LAST_SET.to_vec();
        assert!(said.iter().any(|(_, l)| l.as_ref().is_some_and(|l| lasts.contains(&l.text.as_str()))));
    }

    #[test]
    fn timed_work_cues() {
        let prof = profile();
        let p = plan(vec![block("B", BlockKind::Straight, 1, 0, vec![ex("Plank", 1, secs(40), None, 0)])]);
        let said = simulate(p, &prof, 100, |_, _| Vec::new());
        let lines: Vec<(String, bool, Option<Tone>)> =
            said.into_iter().filter_map(|(_, l)| l.map(|l| (l.text, l.urgent, l.tone))).collect();
        assert_eq!(
            lines,
            vec![
                ("Plank. 40 seconds. Plank cue.".into(), false, None),
                ("Three".into(), true, Some(Tone::Tick)),
                ("Two".into(), true, Some(Tone::Tick)),
                ("One".into(), true, Some(Tone::Tick)),
                ("Go.".into(), true, Some(Tone::Go)),
                ("Halfway. Stay steady.".into(), false, None),
                ("Ten seconds left.".into(), false, None),
                ("Three".into(), true, Some(Tone::Tick)),
                ("Two".into(), true, Some(Tone::Tick)),
                ("One".into(), true, Some(Tone::Tick)),
                ("How was that one?".into(), false, None),
                ("All done. That was a solid workout.".into(), false, Some(Tone::Finish)),
            ]
        );
    }

    #[test]
    fn per_side_supersets_and_circuits() {
        let prof = Profile { units: Units::Kg, ..profile() };
        let mut side = ex("Side plank", 2, secs(30), None, 30);
        side.per_side = true;
        side.cue = String::new();
        let p = plan(vec![
            block("Core", BlockKind::Straight, 1, 0, vec![side]),
            block(
                "Pair",
                BlockKind::Superset,
                3,
                90,
                vec![ex("Dumbbell row", 1, reps(10), Some(22.5), 0), ex("Push-ups", 1, reps(12), None, 0)],
            ),
        ]);
        let listed = lines(&p, &prof);
        for want in [
            "Side plank. 2 sets of 30 seconds each side.",
            "Dumbbell row. 3 rounds of 10, 22 and a half kilos. Dumbbell row cue.",
            "Push-ups. 3 rounds of 12. Push-ups cue.",
            "Push-ups.",
            "Round 2 of 3.",
            "Rest 1 minute. Next, dumbbell row.",
            "Rest 90 seconds. Next, dumbbell row.",
            "Rest 30 seconds.",
            "Superset time.",
        ] {
            assert!(listed.iter().any(|l| l == want), "missing {want:?} in {listed:#?}");
        }
        let said = simulate(p, &prof, 100, |t, s| {
            if matches!(s.view(t).phase, Phase::Work { until_ms: None }) {
                s.done(t, None, None)
            } else {
                Vec::new()
            }
        });
        let texts: Vec<String> = said.into_iter().filter_map(|(_, l)| l.map(|l| l.text)).collect();
        assert_eq!(texts.iter().filter(|t| *t == "Switch sides.").count(), 2);
        assert!(texts.contains(&"Superset time.".to_string()));
        assert!(texts.iter().any(|t| t.starts_with("Last round.")));
        assert!(texts.contains(&"Round 2 of 3.".to_string()));
        assert!(texts.contains(&"Push-ups.".to_string()));
    }

    #[test]
    fn lines_are_deduplicated_and_few() {
        let prof = profile();
        for p in plans() {
            let listed = lines(&p, &prof);
            let mut sorted = listed.clone();
            sorted.sort();
            sorted.dedup();
            assert_eq!(sorted.len(), listed.len());
            assert_eq!(&listed[..common_lines().len()], &common_lines()[..]);
            let exercises: usize = p.blocks.iter().map(|b| b.exercises.len()).sum();
            let plan_lines = listed.len() - common_lines().len();
            // Per exercise: intro, "next", a name and its rests; plus set
            // numbers and a few rest phrasings for the plan.
            assert!(plan_lines <= 4 * exercises + 12, "{plan_lines} lines for {exercises} exercises: {listed:#?}");
        }
    }

    #[test]
    fn voice_off_gives_tones_only() {
        let prof = Profile { voice: false, ..profile() };
        let said = simulate(squats(), &prof, 500, |t, s| {
            if matches!(s.view(t).phase, Phase::Work { until_ms: None }) {
                s.done(t, None, None)
            } else {
                Vec::new()
            }
        });
        assert!(said.iter().all(|(_, l)| l.as_ref().is_none_or(|l| l.text.is_empty() && l.tone.is_some())));
        assert!(said.iter().any(|(e, l)| *e == Event::Finished && l.as_ref().and_then(|l| l.tone) == Some(Tone::Finish)));
    }

    #[test]
    fn loads_and_durations_spoken() {
        let lb = profile();
        let kg = Profile { units: Units::Kg, ..profile() };
        assert_eq!(spoken_load(35.0, &lb), "35 pounds");
        assert_eq!(spoken_load(1.0, &lb), "1 pound");
        assert_eq!(spoken_load(22.5, &kg), "22 and a half kilos");
        assert_eq!(spoken_load(0.5, &kg), "half a kilo");
        assert_eq!(spoken_load(21.25, &kg), "21 and a quarter kilos");
        assert_eq!(spoken_load(8.75, &kg), "8 and three quarters kilos");
        assert_eq!(spoken_load(2.2, &kg), "2.2 kilos");
        assert_eq!(duration(90), "90 seconds");
        assert_eq!(duration(60), "1 minute");
        assert_eq!(duration(120), "2 minutes");
        assert_eq!(duration(150), "2 and a half minutes");
        assert_eq!(duration(45), "45 seconds");
        assert_eq!(mid_sentence("Push-ups"), "push-ups");
        assert_eq!(mid_sentence("RDL"), "RDL");
    }
}
