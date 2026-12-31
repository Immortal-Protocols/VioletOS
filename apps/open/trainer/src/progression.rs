//! Load and rep suggestions from what you did before, done on the phone so
//! progress is steady and explainable whoever plans. Double progression:
//! hit the top of the range on every set without "Hard"/"All out" → add one
//! `Units::step` (two for lower-body patterns); missed the bottom of the
//! range twice running, or "All out" → back off ~10%; otherwise repeat.
//!
//! Details:
//! - A jump is never more than about a tenth of the load (at least one
//!   step), so light dumbbells move 5 lb, not 10.
//! - Bodyweight moves progress in reps (two more at both ends of the range);
//!   timed work in seconds (about a tenth, at least 5 s).
//! - When today's rep range differs from last time's, the load is rescaled
//!   for the new range (Epley) instead.
//! - Logs kept in other units are converted.
use crate::library;
use crate::model::{Effort, SessionLog, SetLog, Units, Work};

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
    let key = key(name);
    let outings: Vec<Outing> = history.iter().filter_map(|s| Outing::of(s, &key, units)).collect();
    let last = outings.last()?;
    let prev = outings.len().checked_sub(2).map(|i| &outings[i]);
    let lower = library::find(name).is_some_and(|e| e.pattern.lower_body());
    let u = units.word();
    let done: Vec<&SetLog> = last.sets.iter().copied().filter(|s| !s.skipped).collect();
    let says = |load: Option<f32>, work: Work, reason: String| Some(Suggestion { name: name.to_string(), load, work, reason });

    if done.is_empty() {
        return says(last.load, planned, "Same as planned: it was skipped last time".into());
    }
    let all_out = last.effort == Some(Effort::Max);
    let strained = matches!(last.effort, Some(Effort::Hard | Effort::Max));
    let missed_twice = last.missed() && prev.is_some_and(Outing::missed);

    match (last.target, planned) {
        (Work::Reps { min: last_min, max: top }, Work::Reps { max, .. }) => {
            let hit_top = !strained && done.len() == last.sets.len() && done.iter().all(|s| s.reps.unwrap_or(0) >= top);
            match last.load {
                Some(load) if max != top && !all_out && !missed_twice => {
                    // A new rep range: carry the effort over (Epley), not the number.
                    let scaled = round_load(load * (1.0 + top as f32 / 30.0) / (1.0 + max as f32 / 30.0), units);
                    says(Some(scaled), planned, format!("{} {u} for {}: you did {} {u} for {top} last time", num(scaled), planned.label(), num(load)))
                }
                Some(load) if all_out || missed_twice => {
                    let mut down = round_load(load * 0.9, units);
                    if down >= load {
                        down = (load - units.step()).max(0.0);
                    }
                    let why = if all_out { "last time was all out".to_string() } else { format!("missed {last_min} reps twice running") };
                    says(Some(down), planned, format!("Down to {} {u}: {why}", num(down)))
                }
                Some(load) if hit_top => {
                    let step = units.step();
                    let jump = if lower { 2.0 * step } else { step };
                    let jump = jump.min(step.max((load * 0.1 / step).round() * step));
                    let up = round_load(load + jump, units);
                    says(Some(up), planned, format!("Up {} {u}: all sets hit {top} last time", num(up - load)))
                }
                Some(load) => says(Some(load), planned, format!("Same {} {u}: aim for {top} on every set", num(load))),
                None => {
                    let base = Work::Reps { min: last_min, max: top };
                    if all_out || missed_twice {
                        let w = shift(base, -2);
                        let why = if all_out { "last time was all out" } else { "missed the range twice running" };
                        says(None, w, format!("Down to {}: {why}", w.label()))
                    } else if hit_top {
                        let w = shift(base, 2);
                        says(None, w, format!("Up to {}: all sets hit {top} last time", w.label()))
                    } else {
                        says(None, base, format!("Same {}: aim for {top} on every set", base.label()))
                    }
                }
            }
        }
        (Work::Time { secs: target }, Work::Time { .. }) => {
            let held = !strained && done.len() == last.sets.len() && done.iter().all(|s| s.secs.unwrap_or(0) >= target);
            if all_out || missed_twice {
                let secs = round5(target as f32 * 0.9).max(5);
                says(last.load, Work::Time { secs }, format!("Down to {secs} s: {}", if all_out { "last time was all out" } else { "came up short twice running" }))
            } else if held {
                let secs = (target + round5(target as f32 * 0.1).max(5)).min(900);
                says(last.load, Work::Time { secs }, format!("Up to {secs} s: held every set last time"))
            } else {
                says(last.load, Work::Time { secs: target }, format!("Same {target} s: hold it all the way"))
            }
        }
        // Reps last time, time today (or the other way): keep the load only.
        _ => says(last.load, planned, match last.load {
            Some(l) => format!("Start near {} {u}, as last time", num(l)),
            None => "As last time".into(),
        }),
    }
}

/// Suggestions for every exercise seen in the last `sessions` sessions (for the prompt).
/// Newest first, one per exercise, each judged against what it asked last time.
pub fn recent(history: &[SessionLog], sessions: usize, units: Units) -> Vec<Suggestion> {
    let mut seen: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for s in history.iter().rev().take(sessions) {
        for set in &s.sets {
            let k = key(&set.name);
            if seen.contains(&k) {
                continue;
            }
            seen.push(k);
            let last_target = s.sets.iter().rev().find(|x| key(&x.name) == key(&set.name)).map_or(set.target, |x| x.target);
            if let Some(sug) = suggest(history, &set.name, last_target, units) {
                out.push(sug);
            }
        }
    }
    out
}

/// Round a load to what can be loaded (`Units::step`, or 1 kg / 2.5 lb under 10).
pub fn round_load(load: f32, units: Units) -> f32 {
    if !load.is_finite() || load <= 0.0 {
        return 0.0;
    }
    let step = if load < 10.0 {
        match units {
            Units::Kg => 1.0,
            Units::Lb => 2.5,
        }
    } else {
        units.step()
    };
    ((load / step).round() * step).max(step)
}

/// How exercises are matched across sessions: the library id, else the
/// normalised words.
pub fn key(name: &str) -> String {
    match library::find(name) {
        Some(e) => e.id.to_string(),
        None => library::normalise(name).join(" "),
    }
}

/// A load in `from` units, in `to` units.
pub fn convert(load: f32, from: Units, to: Units) -> f32 {
    match (from, to) {
        (Units::Kg, Units::Lb) => load * 2.204_62,
        (Units::Lb, Units::Kg) => load / 2.204_62,
        _ => load,
    }
}

/// "35", "37.5".
pub fn num(x: f32) -> String {
    if (x - x.round()).abs() < 0.05 {
        format!("{}", x.round() as i64)
    } else {
        format!("{:.1}", x)
    }
}

/// One exercise in one past session.
struct Outing<'a> {
    target: Work,
    sets: Vec<&'a SetLog>,
    /// The heaviest set, converted to the asked units.
    load: Option<f32>,
    effort: Option<Effort>,
}

impl<'a> Outing<'a> {
    fn of(s: &'a SessionLog, key_: &str, units: Units) -> Option<Outing<'a>> {
        let sets: Vec<&SetLog> = s.sets.iter().filter(|x| key(&x.name) == key_).collect();
        let first = sets.first()?;
        let load = sets
            .iter()
            .filter(|x| !x.skipped)
            .filter_map(|x| x.load)
            .filter(|l| *l > 0.0)
            .map(|l| convert(l, s.units, units))
            .fold(None, |m: Option<f32>, l| Some(m.map_or(l, |m| m.max(l))));
        let load = load.map(|l| if s.units == units { l } else { round_load(l, units) });
        let effort = s.efforts.iter().rev().find(|(n, _)| key(n) == key_).map(|(_, e)| *e);
        Some(Outing { target: sets.last().map_or(first.target, |x| x.target), sets, load, effort })
    }

    /// Some set fell short of the bottom of its range (or of its time).
    fn missed(&self) -> bool {
        self.sets.iter().filter(|s| !s.skipped).any(|s| match s.target {
            Work::Reps { min, .. } => s.reps.is_some_and(|r| r < min),
            Work::Time { secs } => s.secs.is_some_and(|t| t < secs),
        })
    }
}

fn shift(w: Work, by: i32) -> Work {
    match w {
        Work::Reps { min, max } => {
            let min = (min as i32 + by).clamp(1, 50) as u16;
            let max = (max as i32 + by).clamp(min as i32, 50) as u16;
            Work::Reps { min, max }
        }
        t => t,
    }
}

fn round5(x: f32) -> u16 {
    ((x / 5.0).round() * 5.0).clamp(0.0, 900.0) as u16
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Focus, SessionLog};

    fn set(name: &str, n: u8, target: Work, reps: Option<u16>, secs: Option<u16>, load: Option<f32>) -> SetLog {
        SetLog { block: 1, exercise: 0, name: name.into(), set: n, target, reps, secs, load, skipped: false, at_ms: 0 }
    }

    fn session(sets: Vec<SetLog>, efforts: Vec<(&str, Effort)>, units: Units) -> SessionLog {
        SessionLog {
            plan_id: "p".into(),
            title: "t".into(),
            focus: Focus::Full,
            started_ms: 0,
            ended_ms: 1,
            sets,
            efforts: efforts.into_iter().map(|(n, e)| (n.to_string(), e)).collect(),
            completed: true,
            units,
            debrief: None,
        }
    }

    const R810: Work = Work::Reps { min: 8, max: 10 };

    fn reps(name: &str, done: &[u16], load: Option<f32>, effort: Effort) -> SessionLog {
        let sets = done.iter().enumerate().map(|(i, r)| set(name, i as u8 + 1, R810, Some(*r), None, load)).collect();
        session(sets, vec![(name, effort)], Units::Lb)
    }

    #[test]
    fn up_one_step_when_every_set_hits_the_top() {
        let h = vec![reps("Dumbbell bench press", &[10, 10, 10], Some(40.0), Effort::Good)];
        let s = suggest(&h, "DB bench press", R810, Units::Lb).unwrap();
        assert_eq!(s.load, Some(45.0));
        assert_eq!(s.reason, "Up 5 lb: all sets hit 10 last time");
    }

    #[test]
    fn lower_body_steps_twice_when_heavy_enough() {
        let h = vec![reps("Back squat", &[10, 10, 10], Some(185.0), Effort::Good)];
        assert_eq!(suggest(&h, "back squat", R810, Units::Lb).unwrap().load, Some(195.0));
        // Light goblet squats move one step, never more than ~10%.
        let h = vec![reps("Goblet squat", &[10, 10, 10], Some(35.0), Effort::Easy)];
        assert_eq!(suggest(&h, "goblet squat", R810, Units::Lb).unwrap().load, Some(40.0));
    }

    #[test]
    fn holds_when_hard_or_short_of_the_top() {
        let h = vec![reps("Dumbbell row", &[10, 10, 10], Some(50.0), Effort::Hard)];
        let s = suggest(&h, "dumbbell row", R810, Units::Lb).unwrap();
        assert_eq!(s.load, Some(50.0));
        assert!(s.reason.starts_with("Same 50 lb"), "{}", s.reason);
        let h = vec![reps("Dumbbell row", &[10, 9, 8], Some(50.0), Effort::Good)];
        assert_eq!(suggest(&h, "dumbbell row", R810, Units::Lb).unwrap().load, Some(50.0));
    }

    #[test]
    fn backs_off_after_two_misses_or_all_out() {
        let miss = || reps("Overhead press", &[8, 7, 6], Some(95.0), Effort::Hard);
        let h = vec![miss()];
        assert_eq!(suggest(&h, "overhead press", R810, Units::Lb).unwrap().load, Some(95.0));
        let h = vec![miss(), miss()];
        let s = suggest(&h, "overhead press", R810, Units::Lb).unwrap();
        assert_eq!(s.load, Some(85.0));
        assert_eq!(s.reason, "Down to 85 lb: missed 8 reps twice running");
        let h = vec![reps("Overhead press", &[10, 10, 10], Some(95.0), Effort::Max)];
        assert_eq!(suggest(&h, "overhead press", R810, Units::Lb).unwrap().load, Some(85.0));
    }

    #[test]
    fn bodyweight_progresses_in_reps_and_time_in_seconds() {
        let h = vec![reps("Push-ups", &[10, 10, 10], None, Effort::Good)];
        let s = suggest(&h, "push up", R810, Units::Lb).unwrap();
        assert_eq!((s.load, s.work), (None, Work::Reps { min: 10, max: 12 }));
        let t = Work::Time { secs: 40 };
        let h = vec![session(vec![set("Plank", 1, t, None, Some(40), None), set("Plank", 2, t, None, Some(40), None)], vec![], Units::Lb)];
        assert_eq!(suggest(&h, "plank", t, Units::Lb).unwrap().work, Work::Time { secs: 45 });
    }

    #[test]
    fn new_rep_range_rescales_and_units_convert() {
        let five = Work::Reps { min: 5, max: 5 };
        let sets = (1..=3).map(|n| set("Deadlift", n, five, Some(5), None, Some(100.0))).collect();
        let h = vec![session(sets, vec![], Units::Kg)];
        let s = suggest(&h, "deadlift", R810, Units::Kg).unwrap();
        assert_eq!(s.load, Some(87.5));
        let s = suggest(&h, "deadlift", five, Units::Lb).unwrap();
        assert_eq!(s.load, Some(230.0)); // 100 kg, all sets hit, +10 lb (lower body)
        assert!(suggest(&h, "bench press", five, Units::Kg).is_none());
    }

    #[test]
    fn recent_lists_each_exercise_once() {
        let h = vec![
            reps("Goblet squat", &[10, 10, 10], Some(35.0), Effort::Good),
            reps("Goblet squat", &[10, 10, 9], Some(40.0), Effort::Good),
        ];
        let r = recent(&h, 3, Units::Lb);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].load, Some(40.0));
    }

    #[test]
    fn rounds_loads() {
        assert_eq!(round_load(37.0, Units::Lb), 35.0);
        assert_eq!(round_load(38.0, Units::Lb), 40.0);
        assert_eq!(round_load(7.0, Units::Lb), 7.5);
        assert_eq!(round_load(23.0, Units::Kg), 22.5);
        assert_eq!(round_load(6.4, Units::Kg), 6.0);
        assert_eq!(round_load(-3.0, Units::Kg), 0.0);
        assert_eq!(round_load(f32::NAN, Units::Kg), 0.0);
    }
}
