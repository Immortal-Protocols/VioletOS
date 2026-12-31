//! Previews: every screen with data made by hand, so each can be looked at on
//! the Mac without Violet, a phone or a workout (`TRAINER_SCENE=<name>`, see
//! `tools/violet_dev.py mac trainer --scene <name>`). The clock stands still
//! in them and nothing is saved.
use super::{App, Feed, Live, Planning, Screen, Summary, Swap, Voice};
use crate::history::{Best, Totals};
use crate::model::{Ask, Block, BlockKind, Effort, Energy, Equipment, Focus, Goal, Plan, Profile, SessionLog, SetLog, Source, Units, Work};
use crate::session::{Phase, View};

/// The scenes there are.
pub const ALL: [&str; 18] = [
    "setup", "setup-equipment", "setup-week", "setup-limits", "today", "today-end", "settings", "planning", "plan", "plan-end", "swap", "live", "timed", "rest",
    "paused", "summary", "summary-end", "summary-waiting",
];

fn profile() -> Profile {
    Profile {
        goal: Goal::Muscle,
        equipment: vec![Equipment::Bodyweight, Equipment::Dumbbells, Equipment::Bench],
        minutes: 30,
        days_per_week: 3,
        ..Profile::default()
    }
}

fn ex(name: &str, sets: u8, work: Work, load: Option<f32>, rest: u16, cue: &str) -> crate::model::Exercise {
    crate::model::Exercise { name: name.into(), key: None, sets, work, load, per_side: false, rest_secs: rest, cue: cue.into(), rpe: None }
}

pub fn plan(now: u64) -> Plan {
    let reps = |min, max| Work::Reps { min, max };
    Plan {
        id: "preview".into(),
        title: "Legs and a strong middle".into(),
        summary: "Your last two sessions were upper body, so today is legs. Goblet squats go up 5 lb: you hit 10 on every set last time.".into(),
        minutes: 32,
        intensity: 3,
        blocks: vec![
            Block {
                name: "Warm-up".into(),
                kind: BlockKind::Warmup,
                rounds: 1,
                round_rest_secs: 0,
                exercises: vec![ex("Jumping jacks", 1, Work::Time { secs: 60 }, None, 0, "Light on your feet"), ex("Bodyweight squat", 1, reps(12, 12), None, 0, "Sit back")],
            },
            Block {
                name: "Main".into(),
                kind: BlockKind::Straight,
                rounds: 1,
                round_rest_secs: 0,
                exercises: vec![
                    ex("Goblet squat", 4, reps(8, 10), Some(40.0), 90, "Chest up, sit between your heels"),
                    ex("Romanian deadlift", 3, reps(10, 12), Some(30.0), 75, "Hips back, soft knees"),
                ],
            },
            Block {
                name: "Finisher".into(),
                kind: BlockKind::Superset,
                rounds: 3,
                round_rest_secs: 60,
                exercises: vec![ex("Reverse lunge", 3, reps(10, 10), Some(20.0), 15, "Long step back"), ex("Plank", 3, Work::Time { secs: 45 }, None, 0, "Squeeze everything")],
            },
            Block { name: "Cool-down".into(), kind: BlockKind::Cooldown, rounds: 1, round_rest_secs: 0, exercises: vec![ex("Hamstring stretch", 1, Work::Time { secs: 60 }, None, 0, "Breathe out")] },
        ],
        source: Source::Violet { model: "gpt-5".into() },
        created_ms: now,
        ask: Ask { focus: Focus::Lower, minutes: 30, energy: Energy::Normal, ..Ask::default() },
    }
}

fn set(name: &str, n: u8, reps: u16, load: f32, at: u64) -> SetLog {
    SetLog { block: 1, exercise: 0, name: name.into(), set: n, target: Work::Reps { min: 8, max: 10 }, reps: Some(reps), secs: None, load: Some(load), skipped: false, at_ms: at }
}

fn history(now: u64) -> Vec<SessionLog> {
    let day = 86_400_000;
    let log = |title: &str, days: u64, mins: u64| SessionLog {
        plan_id: title.into(),
        title: title.into(),
        focus: Focus::Upper,
        started_ms: now - days * day,
        ended_ms: now - days * day + mins * 60_000,
        sets: (1..=4).map(|n| set("Dumbbell press", n, 10, 35.0, now - days * day)).collect(),
        efforts: vec![("Dumbbell press".into(), Effort::Good)],
        completed: true,
        units: Units::Lb,
        debrief: None,
    };
    vec![log("Push day", 6, 35), log("Back and arms", 4, 28), log("Upper body pump", 2, 31)]
}

fn view(phase: Phase, secs: Option<(u32, u32)>) -> View {
    View {
        phase,
        step: Some(4),
        block_name: "Main".into(),
        exercise_name: "Goblet squat".into(),
        cue: "Chest up, sit between your heels".into(),
        set_words: "Set 2 of 4".into(),
        target_words: "8\u{2013}10 reps \u{b7} 40 lb".into(),
        secs_left: secs.map(|s| s.0),
        secs_total: secs.map(|s| s.1),
        progress: 0.34,
        next_words: Some("Next: set 3 of 4 \u{b7} rest 90 s".into()),
        elapsed_secs: 9 * 60 + 41,
    }
}

fn live(feed: View, rating: Option<&str>) -> Live {
    Live { feed: Feed::Still(Box::new(feed)), reps: 10, load: Some(40.0), for_step: Some(4), rating: rating.map(String::from), turn: 0 }
}

/// An answer that never comes: the preview waits for ever.
fn waiting<T>() -> std::sync::mpsc::Receiver<T> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::mem::forget(tx);
    rx
}

fn waiting_for() -> std::sync::mpsc::Receiver<Option<String>> {
    waiting()
}

/// The app showing scene `name` (an unknown one shows Today). A name ending in
/// `-end` is the same scene scrolled as far as it goes.
pub fn app(name: &str, now: u64) -> App {
    if let Some(base) = name.strip_suffix("-end") {
        let mut a = app(base, now);
        a.scroll.off = f32::MAX;
        return a;
    }
    let history = history(now);
    let mut a = App::new(Some(profile()), history, 2, now);
    a.still = Some(now);
    a.preview = true;
    a.screen = Screen::Today;
    match name {
        "setup" | "setup-equipment" | "setup-week" | "setup-limits" => {
            a.screen = Screen::Setup;
            a.history.clear();
            a.setup_page = ["setup", "setup-equipment", "setup-week", "setup-limits"].iter().position(|n| *n == name).unwrap_or(0);
            a.draft = profile();
        }
        "settings" => a.screen = Screen::Settings,
        "planning" => {
            let rx = waiting();
            a.ask = Ask { focus: Focus::Lower, minutes: 30, energy: Energy::Normal, ..Ask::default() };
            a.planning = Some(Planning { rx, status: "Looking at your last three workouts".into(), cancel: violet::agent::Cancel::new() });
            a.screen = Screen::Planning;
        }
        "plan" | "swap" => {
            a.plan = Some(plan(now));
            a.voice = Voice::Preparing { have: 18, want: 46 };
            a.screen = Screen::Plan;
            if name == "swap" {
                a.swap = Some(Swap {
                    block: 1,
                    exercise: 0,
                    name: "Goblet squat".into(),
                    options: vec![
                        ("db_front_squat", "Dumbbell front squat".into(), "Moderate".into()),
                        ("split_squat", "Split squat".into(), "Moderate".into()),
                        ("box_squat", "Box squat".into(), "Easier".into()),
                    ],
                });
            }
        }
        "live" => {
            a.live = Some(live(view(Phase::Work { until_ms: None }, None), None));
            a.screen = Screen::Live;
        }
        "timed" => {
            let mut v = view(Phase::Work { until_ms: Some(now + 31_000) }, Some((31, 45)));
            (v.exercise_name, v.block_name, v.target_words, v.set_words, v.cue) =
                ("Plank".into(), "Finisher".into(), "45 s".into(), "Round 2 of 3".into(), "Squeeze everything".into());
            v.next_words = Some("Next: Reverse lunge \u{b7} 10 reps \u{b7} 20 lb".into());
            v.progress = 0.71;
            a.live = Some(live(v, None));
            a.screen = Screen::Live;
        }
        "rest" => {
            let mut v = view(Phase::Rest { until_ms: now + 64_000 }, Some((64, 90)));
            v.set_words = "Set 4 of 4 done".into();
            v.next_words = Some("Next: Romanian deadlift \u{b7} 10\u{2013}12 reps \u{b7} 30 lb".into());
            v.progress = 0.48;
            a.live = Some(live(v, Some("Goblet squat")));
            a.screen = Screen::Live;
        }
        "paused" => {
            a.live = Some(live(view(Phase::Paused, None), None));
            a.screen = Screen::Live;
        }
        "summary" | "summary-waiting" => {
            let mut sets: Vec<SetLog> = (1..=4).map(|n| set("Goblet squat", n, 10, 40.0, now)).collect();
            sets.extend((1..=3).map(|n| set("Romanian deadlift", n, 12, 30.0, now)));
            let log = SessionLog {
                plan_id: "preview".into(),
                title: "Legs and a strong middle".into(),
                focus: Focus::Lower,
                started_ms: now - 33 * 60_000,
                ended_ms: now,
                sets,
                efforts: vec![("Goblet squat".into(), Effort::Hard), ("Romanian deadlift".into(), Effort::Good)],
                completed: true,
                units: Units::Lb,
                debrief: None,
            };
            let waiting = name == "summary-waiting";
            a.summary = Some(Summary {
                log,
                totals: Totals { sets: 7, reps: 76, volume: 2680.0, minutes: 33, skipped: 0 },
                bests: vec![Best { name: "Goblet squat".into(), words: "40 lb for 10, up from 35".into() }],
                debrief: (!waiting).then(|| {
                    "Strong squats: every set hit 10 at a new weight. Next time slow the deadlift down on the way back up.".into()
                }),
                asking: waiting.then(waiting_for),
                kept: true,
            });
            a.screen = Screen::Summary;
        }
        "today" => a.plan = Some(plan(now)),
        _ => eprintln!("trainer: no scene {name}; there are {}", ALL.join(", ")),
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;
    use violet::faceplate::{kit::shots, Typography};

    /// Every scene lays out and draws; with SHOTS=dir each is kept as a picture.
    #[test]
    fn every_scene_draws() {
        let f = Typography::load();
        shots::wear(&[]);
        for name in ALL {
            let mut app = app(name, 1_767_225_600_000);
            let mut cv = violet::Canvas::new(violet::W, violet::H);
            let all = cv.bounds();
            app.draw(&mut cv, &f, all);
            assert!(!app.page(&f).parts.is_empty(), "{name} has something on it");
            shots::keep(&format!("trainer-{name}"), &cv);
        }
    }
}
