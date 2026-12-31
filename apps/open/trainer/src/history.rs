//! Finished sessions: /data/trainer/history.jsonl, one `SessionLog` per line,
//! newest last; plus the numbers the summary and Today show.
use crate::library::{self, Pattern};
use crate::model::{Focus, SessionLog, SetLog, Units, Work};
use crate::progression::{convert, key, num};

const DAY_MS: u64 = 86_400_000;

/// The most `for_prompt` writes.
pub const PROMPT_CHARS: usize = 1500;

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
    let mut t = Totals { minutes: (s.ended_ms.saturating_sub(s.started_ms) + 30_000) as u32 / 60_000, ..Totals::default() };
    for set in &s.sets {
        if set.skipped {
            t.skipped += 1;
            continue;
        }
        t.sets += 1;
        let reps = set.reps.unwrap_or(0) as u32;
        t.reps += reps;
        t.volume += reps as f32 * set.load.unwrap_or(0.0).max(0.0);
    }
    t
}

/// The bests in `s` that beat everything in `before`. An exercise done for
/// the first time sets no best.
pub fn bests(before: &[SessionLog], s: &SessionLog) -> Vec<Best> {
    let u = s.units.word();
    let mut out = Vec::new();
    for (k, name) in exercises(s) {
        let now: Vec<Done> = done(std::slice::from_ref(s), &k, s.units);
        let then: Vec<Done> = done(before, &k, s.units);
        if now.is_empty() || then.is_empty() {
            continue;
        }
        let heaviest = |d: &[Done]| d.iter().filter_map(|x| x.load).fold(0.0f32, f32::max);
        let (load_now, load_then) = (heaviest(&now), heaviest(&then));
        let words = if load_now > 0.0 {
            let most_at = |d: &[Done], at: f32| d.iter().filter(|x| x.load.unwrap_or(0.0) >= at - 0.01).map(|x| x.reps).max().unwrap_or(0);
            if load_now > load_then + 0.01 {
                Some(format!("Heaviest yet: {} {u}", num(load_now)))
            } else if (load_now - load_then).abs() <= 0.01 && most_at(&now, load_now) > most_at(&then, load_now) {
                Some(format!("Most reps at {} {u}: {}", num(load_now), most_at(&now, load_now)))
            } else {
                None
            }
        } else if load_then > 0.0 {
            None
        } else {
            let reps = |d: &[Done]| d.iter().map(|x| x.reps).max().unwrap_or(0);
            let secs = |d: &[Done]| d.iter().map(|x| x.secs).max().unwrap_or(0);
            if reps(&now) > reps(&then) {
                Some(format!("Most reps yet: {}", reps(&now)))
            } else if secs(&now) > secs(&then) {
                Some(format!("Longest yet: {} s", secs(&now)))
            } else {
                None
            }
        };
        if let Some(words) = words {
            out.push(Best { name, words });
        }
    }
    out
}

/// Sessions in the 7 days before `now_ms` (for "2 of 3 this week").
pub fn this_week(history: &[SessionLog], now_ms: u64) -> usize {
    history.iter().filter(|s| s.ended_ms <= now_ms && now_ms - s.ended_ms < 7 * DAY_MS).count()
}

/// A compact text of the last `n` sessions for Violet's prompt: date, focus,
/// title, each exercise as "Goblet squat 3x10 @35 lb (Good)". Under ~1500 chars.
/// Newest first; older sessions are left out when the text would grow past
/// `PROMPT_CHARS`. Loads are in `units`.
pub fn for_prompt(history: &[SessionLog], n: usize, now_ms: u64, units: Units) -> String {
    let mut out = String::new();
    for s in history.iter().rev().take(n) {
        let mut line = format!("- {} ({}", ago(s.ended_ms, now_ms), focus_of(s).label());
        let mins = totals(s).minutes;
        if mins > 0 {
            line.push_str(&format!(", {mins} min"));
        }
        if !s.completed {
            line.push_str(", ended early");
        }
        line.push_str(&format!("): {}:", clip(&s.title, 32)));
        for (k, name) in exercises(s) {
            line.push(' ');
            line.push_str(&describe(s, &k, &name, units));
            line.push(';');
        }
        line.pop();
        line.push('\n');
        let room = PROMPT_CHARS.saturating_sub(out.len());
        if line.len() > room {
            if out.is_empty() {
                // Even the newest alone is too long: keep what fits.
                out.push_str(&clip(&line, room.saturating_sub(2)));
                out.push('\n');
            }
            break;
        }
        out.push_str(&line);
    }
    if out.is_empty() {
        out.push_str("- No workouts logged yet.\n");
    }
    out
}

/// What a session trained: its focus, or when it was "Violet picks", what
/// its exercises say.
pub fn focus_of(s: &SessionLog) -> Focus {
    if s.focus != Focus::Auto {
        return s.focus;
    }
    let (mut lower, mut push, mut pull, mut core, mut cardio, mut mobility) = (0, 0, 0, 0, 0, 0);
    for set in s.sets.iter().filter(|x| !x.skipped) {
        match library::find(&set.name).map(|e| e.pattern) {
            Some(Pattern::Squat | Pattern::Hinge | Pattern::Lunge) => lower += 1,
            Some(Pattern::PushHorizontal | Pattern::PushVertical) => push += 1,
            Some(Pattern::PullHorizontal | Pattern::PullVertical) => pull += 1,
            Some(Pattern::Core | Pattern::Carry) => core += 1,
            Some(Pattern::Cardio) => cardio += 1,
            Some(Pattern::Mobility) => mobility += 1,
            None => {}
        }
    }
    let upper = push + pull;
    let strength = lower + upper;
    if strength == 0 {
        return if cardio > 0 && cardio >= mobility.max(core) {
            Focus::Cardio
        } else if core > 0 && core >= mobility {
            Focus::Core
        } else if mobility > 0 {
            Focus::Mobility
        } else {
            Focus::Full
        };
    }
    if lower * 4 >= strength * 3 {
        Focus::Lower
    } else if upper * 4 >= strength * 3 {
        if push * 4 >= upper * 3 {
            Focus::Push
        } else if pull * 4 >= upper * 3 {
            Focus::Pull
        } else {
            Focus::Upper
        }
    } else {
        Focus::Full
    }
}

/// Parse history.jsonl (bad lines skipped).
pub fn parse(text: &str) -> Vec<SessionLog> {
    text.lines().filter(|l| !l.trim().is_empty()).filter_map(|l| serde_json::from_str(l).ok()).collect()
}

/// One line for history.jsonl, with its newline.
pub fn line(s: &SessionLog) -> String {
    let mut out = serde_json::to_string(s).unwrap_or_default();
    out.push('\n');
    out
}

/// "today", "yesterday", "3 days ago".
pub fn ago(then_ms: u64, now_ms: u64) -> String {
    match now_ms.saturating_sub(then_ms) / DAY_MS {
        0 => "today".into(),
        1 => "yesterday".into(),
        d => format!("{d} days ago"),
    }
}

/// One set as done, in fixed units.
struct Done {
    reps: u16,
    secs: u16,
    load: Option<f32>,
}

fn done(sessions: &[SessionLog], k: &str, units: Units) -> Vec<Done> {
    sessions
        .iter()
        .flat_map(|s| {
            s.sets.iter().filter(move |x| !x.skipped && key(&x.name) == k).map(move |x| Done {
                reps: x.reps.unwrap_or(0),
                secs: x.secs.unwrap_or(0),
                load: x.load.filter(|l| *l > 0.0).map(|l| convert(l, s.units, units)),
            })
        })
        .collect()
}

/// (key, name as logged) for each exercise in a session, in order.
fn exercises(s: &SessionLog) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for set in &s.sets {
        let k = key(&set.name);
        if !out.iter().any(|(x, _)| *x == k) {
            out.push((k, set.name.clone()));
        }
    }
    out
}

/// "Goblet squat 3x10 @35 lb (Good)", "Plank 3x45 s", "Row 2x10/8 +1 skipped".
fn describe(s: &SessionLog, k: &str, name: &str, units: Units) -> String {
    let sets: Vec<&SetLog> = s.sets.iter().filter(|x| key(&x.name) == k).collect();
    let done: Vec<&&SetLog> = sets.iter().filter(|x| !x.skipped).collect();
    let skipped = sets.len() - done.len();
    let mut out = clip(name, 40);
    if done.is_empty() {
        out.push_str(" skipped");
        return out;
    }
    let timed = done.iter().all(|x| x.target.is_timed());
    let counts: Vec<u16> = done
        .iter()
        .map(|x| match x.target {
            Work::Time { secs } => x.secs.unwrap_or(secs),
            Work::Reps { .. } => x.reps.unwrap_or(0),
        })
        .collect();
    let all_same = counts.windows(2).all(|w| w[0] == w[1]);
    let list = if all_same { counts[0].to_string() } else { counts.iter().map(u16::to_string).collect::<Vec<_>>().join("/") };
    out.push_str(&format!(" {}x{list}", done.len()));
    if timed {
        out.push_str(" s");
    }
    let load = done.iter().filter_map(|x| x.load).filter(|l| *l > 0.0).fold(0.0f32, f32::max);
    if load > 0.0 {
        out.push_str(&format!(" @{} {}", num(crate::progression::round_load(convert(load, s.units, units), units)), units.word()));
    }
    if skipped > 0 {
        out.push_str(&format!(" +{skipped} skipped"));
    }
    if let Some((_, e)) = s.efforts.iter().rev().find(|(n, _)| key(n) == k) {
        out.push_str(&format!(" ({})", e.label()));
    }
    out
}

/// At most `n` characters, cut at a character boundary.
fn clip(s: &str, n: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= n {
        return s.to_string();
    }
    let mut out: String = s.chars().take(n.saturating_sub(1)).collect();
    out.push('\u{2026}');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Effort;

    fn set(name: &str, n: u8, target: Work, reps: Option<u16>, secs: Option<u16>, load: Option<f32>) -> SetLog {
        SetLog { block: 1, exercise: 0, name: name.into(), set: n, target, reps, secs, load, skipped: false, at_ms: 0 }
    }

    fn session(ended_ms: u64, focus: Focus, sets: Vec<SetLog>) -> SessionLog {
        SessionLog {
            plan_id: format!("p{ended_ms}"),
            title: "Leg day".into(),
            focus,
            started_ms: ended_ms.saturating_sub(40 * 60_000),
            ended_ms,
            sets,
            efforts: vec![("Goblet squat".into(), Effort::Good)],
            completed: true,
            units: Units::Lb,
            debrief: None,
        }
    }

    const R: Work = Work::Reps { min: 8, max: 10 };
    const NOW: u64 = 1_767_225_600_000; // 2026-01-01

    fn legs(ended_ms: u64, load: f32, reps: u16) -> SessionLog {
        let mut skipped = set("Reverse lunge", 1, R, None, None, None);
        skipped.skipped = true;
        session(
            ended_ms,
            Focus::Lower,
            vec![
                set("Goblet squat", 1, R, Some(reps), None, Some(load)),
                set("Goblet squat", 2, R, Some(reps), None, Some(load)),
                set("Goblet squat", 3, R, Some(reps), None, Some(load)),
                set("Plank", 1, Work::Time { secs: 45 }, None, Some(45), None),
                skipped,
            ],
        )
    }

    #[test]
    fn totals_count_done_and_skipped() {
        let t = totals(&legs(NOW, 35.0, 10));
        assert_eq!(t, Totals { sets: 4, reps: 30, volume: 1050.0, minutes: 40, skipped: 1 });
    }

    #[test]
    fn round_trip_and_bad_lines() {
        let a = legs(NOW - DAY_MS, 35.0, 10);
        let b = legs(NOW, 40.0, 8);
        let text = format!("{}not json\n\n{{\"half\":\n{}", line(&a), line(&b));
        assert_eq!(parse(&text), vec![a, b]);
        assert!(parse("").is_empty());
    }

    #[test]
    fn bests_beat_everything_before() {
        let before = vec![legs(NOW - 3 * DAY_MS, 35.0, 10)];
        let heavier = legs(NOW, 40.0, 8);
        let b = bests(&before, &heavier);
        assert_eq!(b, vec![Best { name: "Goblet squat".into(), words: "Heaviest yet: 40 lb".into() }]);
        let more = legs(NOW, 35.0, 12);
        assert_eq!(bests(&before, &more)[0].words, "Most reps at 35 lb: 12");
        assert!(bests(&before, &legs(NOW, 35.0, 10)).is_empty());
        assert!(bests(&[], &heavier).is_empty(), "the first time is not a best");
        let mut longer = legs(NOW, 30.0, 10);
        longer.sets[3].secs = Some(60);
        assert_eq!(bests(&before, &longer), vec![Best { name: "Plank".into(), words: "Longest yet: 60 s".into() }]);
    }

    #[test]
    fn this_week_counts_seven_days() {
        let h = vec![legs(NOW - 8 * DAY_MS, 35.0, 10), legs(NOW - 6 * DAY_MS, 35.0, 10), legs(NOW - 1000, 35.0, 10)];
        assert_eq!(this_week(&h, NOW), 2);
    }

    #[test]
    fn prompt_text_is_compact_and_newest_first() {
        let h = vec![legs(NOW - 3 * DAY_MS, 35.0, 10), legs(NOW - DAY_MS, 40.0, 9)];
        let text = for_prompt(&h, 5, NOW, Units::Lb);
        let first = text.lines().next().unwrap();
        assert!(first.starts_with("- yesterday (Legs, 40 min): Leg day:"), "{first}");
        assert!(first.contains("Goblet squat 3x9 @40 lb (Good)"), "{first}");
        assert!(first.contains("Plank 1x45 s"), "{first}");
        assert!(first.contains("Reverse lunge skipped"), "{first}");
        assert!(text.contains("3 days ago"));
        let many: Vec<SessionLog> = (0..60).map(|i| legs(NOW - i * DAY_MS, 35.0, 10)).collect();
        assert!(for_prompt(&many, 60, NOW, Units::Lb).len() <= PROMPT_CHARS);
        assert_eq!(for_prompt(&[], 5, NOW, Units::Kg), "- No workouts logged yet.\n");
        // Kilos asked, pounds logged.
        assert!(for_prompt(&h, 1, NOW, Units::Kg).contains("@17.5 kg"));
    }

    #[test]
    fn focus_is_inferred_when_violet_picked() {
        let mut s = legs(NOW, 35.0, 10);
        s.focus = Focus::Auto;
        assert_eq!(focus_of(&s), Focus::Lower);
        s.sets = vec![set("Push-up", 1, R, Some(10), None, None), set("Dumbbell row", 1, R, Some(10), None, Some(40.0))];
        assert_eq!(focus_of(&s), Focus::Upper);
        s.sets = vec![set("Bench press", 1, R, Some(10), None, Some(135.0))];
        assert_eq!(focus_of(&s), Focus::Push);
    }
}
