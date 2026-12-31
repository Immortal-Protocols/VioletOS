//! Each screen laid out as parts (layout.rs) from the app's state. Nothing is
//! drawn here and nothing changes: drawing and touches both read this.
use super::layout::{across, chip_at, Group, Hit, Ink, Kind, Lay, Page, Part, Sign, Toggle, Tone, Type};
use super::words;
use super::{App, Live, Screen, Summary, Swap, Voice, LENGTHS};
use crate::model::{Effort, Energy, Equipment, Experience, Focus, Goal, Limit, Profile, Source, Units};
use crate::session::{Phase, View};
use violet::faceplate::{kit, parts, ring::Mode, studio as st, Style, Typography};

/// The pages of Setup.
pub const SETUP_PAGES: usize = 4;
/// What a row of two lines is high, and a row of one.
const ROW: f32 = st::GRID_ROW_H;
const ROW_ONE: f32 = st::LINE_H;
/// Where words of a page begin, and how wide they may be.
const COLUMN: f32 = st::COLUMN;
const MEASURE: f32 = 360.0 - 2.0 * st::COLUMN;
/// The foot key, and the row over it.
const FOOT: f32 = kit::FOOT_KEY[1];
const UPPER: f32 = kit::FOOT_UPPER;

/// How hard a library entry is, in words.
pub fn level_words(level: u8) -> &'static str {
    match level {
        0 | 1 => "Easier",
        2 => "Moderate",
        _ => "Harder",
    }
}

/// The large words of a workout: the exercise, read at arm's length.
pub fn huge() -> Style {
    Style { size: 32.0, line: 38.0, weight: 500, tracking_em: -0.02, ..st::text_style() }
}

pub fn style(t: Type) -> Style {
    match t {
        Type::Body => violet::shop::parts::body(),
        Type::Title => violet::shop::parts::title(),
        Type::Huge => huge(),
    }
}

/// Words wrapped to `w`, at most `most` lines (the last shortened to fit).
fn wrap(f: &Typography, t: Type, text: &str, w: f32, most: usize) -> Vec<String> {
    if text.trim().is_empty() {
        return Vec::new();
    }
    let s = style(t);
    let mut lines = parts::balanced(f, s, text, w);
    if lines.len() > most {
        let rest = lines.split_off(most - 1).join(" ");
        lines.push(f.fit(s, &rest, w));
    }
    lines.iter().map(|l| f.fit(s, l, w)).collect()
}

fn text(lines: Vec<String>, style: Type, ink: Ink, mid: bool) -> Kind {
    Kind::Text { lines, style, ink, mid }
}

fn line_h(t: Type) -> f32 {
    style(t).line
}

fn head_back(lay: &mut Lay) {
    lay.fixed([kit::KEY_LEFT, st::HEAD_TOP, st::HEAD_KEY, st::HEAD_KEY], Kind::Disc(Sign::Left), Some(Hit::Back));
}

fn name(lay: &mut Lay, n: &str) {
    lay.fixed([0.0, st::NAME_TOP, 360.0, 22.0], Kind::Name(n.into()), None);
}

fn name_line(lay: &mut Lay, n: &str, line: &str) {
    lay.fixed([0.0, st::NAME_TOP, 360.0, 22.0], Kind::NameLine(n.into(), line.into()), None);
}

fn key(lay: &mut Lay, at: [f32; 4], word: &str, tone: Tone, hit: Hit) {
    lay.fixed(at, Kind::Key { word: word.into(), tone, ring: false, line: String::new() }, Some(hit));
}

fn foot_key() -> [f32; 4] {
    let [x, y, w] = kit::FOOT_KEY;
    [x, y, w, st::KEY_H]
}

fn half(n: usize) -> [f32; 4] {
    let [x, y, w] = kit::half(n);
    [x, y, w, st::KEY_H]
}

/// A paragraph in the column of the page's words.
fn para(lay: &mut Lay, f: &Typography, t: Type, ink: Ink, s: &str) {
    let lines = wrap(f, t, s, MEASURE, 8);
    let h = lines.len() as f32 * line_h(t);
    lay.flow_at([COLUMN, lay.y, MEASURE, h], text(lines, t, ink, false), None);
    lay.gap(h);
}

fn row(lay: &mut Lay, first: &str, second: &str, end: &str, hit: Option<Hit>) {
    let h = if second.is_empty() { ROW_ONE } else { ROW };
    lay.flow(h, Kind::Row { first: first.into(), second: second.into(), end: end.into() }, hit);
    lay.gap(st::GAP);
}

fn switch(lay: &mut Lay, first: &str, second: &str, on: bool, t: Toggle) {
    lay.flow(ROW, Kind::Switch { first: first.into(), second: second.into(), on }, Some(Hit::Toggle(t)));
    lay.gap(st::GAP);
}

fn labels<T: Copy>(all: &[T], label: impl Fn(T) -> &'static str) -> Vec<String> {
    all.iter().map(|&x| label(x).to_string()).collect()
}

/// "Build muscle · 3 days · 30 min".
pub fn profile_line(p: &Profile) -> String {
    format!("{} \u{b7} {} days \u{b7} {} min", p.goal.label(), p.days_per_week, p.minutes)
}

impl App {
    /// The screen as it stands now.
    pub(super) fn page(&self, f: &Typography) -> Page {
        let mut page = match self.screen {
            Screen::Setup => self.setup(f),
            Screen::Today => self.today(f),
            Screen::Settings => self.settings(f),
            Screen::Planning => self.planning(f),
            Screen::Plan => self.plan_page(f),
            Screen::Live => self.live_page(f),
            Screen::Summary => self.summary_page(f),
        };
        if let (Screen::Plan, Some(sw)) = (self.screen, &self.swap) {
            page.sheet = swap_sheet(sw);
        }
        page
    }

    fn setup(&self, f: &Typography) -> Page {
        let d = &self.draft;
        let names = ["Your goal", "Your equipment", "Your week", "Go easy on"];
        let mut lay = Lay::footed(st::BELOW, FOOT);
        let page = self.setup_page.min(SETUP_PAGES - 1);
        name_line(&mut lay, names[page], &format!("{} of {SETUP_PAGES}", page + 1));
        if page > 0 || self.editing {
            head_back(&mut lay);
        }
        match page {
            0 => {
                para(&mut lay, f, Type::Body, Ink::Soft, "Violet plans every workout around this. You can change it any time in Settings.");
                lay.gap(st::APART);
                lay.group("Goal", "");
                lay.chips(Group::Goal, &labels(&Goal::ALL, Goal::label), 2, |i| Goal::ALL[i] == d.goal);
                lay.gap(st::APART);
                lay.group("Experience", "");
                lay.chips(Group::Experience, &labels(&Experience::ALL, Experience::label), 3, |i| Experience::ALL[i] == d.experience);
            }
            1 => {
                para(&mut lay, f, Type::Body, Ink::Soft, "Pick everything you can use. Bodyweight work is always in.");
                lay.gap(st::APART);
                lay.chips(Group::Equipment, &labels(&Equipment::ALL, Equipment::label), 2, |i| {
                    Equipment::ALL[i] == Equipment::Bodyweight || d.equipment.contains(&Equipment::ALL[i])
                });
            }
            2 => {
                lay.group("Minutes a session", "");
                let mins: Vec<String> = LENGTHS.iter().map(u16::to_string).collect();
                lay.chips(Group::Minutes, &mins, 5, |i| LENGTHS[i] == d.minutes);
                lay.gap(st::APART);
                lay.group("Days a week", "");
                let days: Vec<String> = (1..=7).map(|n: u8| n.to_string()).collect();
                lay.chips(Group::Days, &days, 7, |i| i as u8 + 1 == d.days_per_week);
                lay.gap(st::APART);
                lay.group("Weights in", "");
                lay.chips(Group::Units, &["Pounds".into(), "Kilos".into()], 2, |i| (i == 0) == (d.units == Units::Lb));
            }
            _ => {
                para(&mut lay, f, Type::Body, Ink::Soft, "Violet leaves out what is hard on these. Pick none if all is well.");
                lay.gap(st::APART);
                lay.chips(Group::Limits, &labels(&Limit::ALL, Limit::label), 2, |i| d.limits.contains(&Limit::ALL[i]));
                lay.gap(st::APART);
                lay.group("Coach", "");
                switch(&mut lay, "Coach's voice", "Violet speaks the cues", d.voice, Toggle::Voice);
                switch(&mut lay, "Headphone buttons", "Play finishes a set, next skips it", d.headset_controls, Toggle::Headset);
            }
        }
        let last = page + 1 == SETUP_PAGES;
        let next = if !last { "Next" } else if self.editing { "Save" } else { "Start training" };
        if page == 0 {
            key(&mut lay, foot_key(), next, Tone::Dark, Hit::Next);
        } else {
            key(&mut lay, half(0), "Back", Tone::Light, Hit::Back);
            key(&mut lay, half(1), next, Tone::Dark, Hit::Next);
        }
        lay.done()
    }

    fn today(&self, f: &Typography) -> Page {
        let now = self.wall();
        let hour = words::local(now, self.city).map_or(9, |l| l.hour);
        let mut lay = Lay::footed(st::BELOW, FOOT);
        name_line(&mut lay, "Trainer", words::greeting(hour));
        lay.fixed([kit::KEY_RIGHT, st::HEAD_TOP, st::HEAD_KEY, st::HEAD_KEY], Kind::Disc(Sign::More), Some(Hit::Settings));
        let days = self.profile.days_per_week.max(1);
        let counts = if self.week as u8 >= days { "this week: that is your week done".to_string() } else { "workouts this week".to_string() };
        lay.flow(st::FIGURE_H, Kind::Figure { value: self.week.to_string(), unit: format!(" of {days}"), counts }, None);
        lay.gap(st::APART);
        if let Some(plan) = &self.plan {
            row(&mut lay, &plan.title, &format!("{} min \u{b7} ready when you are", plan.minutes), "Open", Some(Hit::OpenPlan));
            lay.gap(st::APART - st::GAP);
        }
        lay.group("Focus", "");
        lay.chips(Group::Focus, &labels(&Focus::ALL, Focus::label), 3, |i| Focus::ALL[i] == self.ask.focus);
        lay.gap(st::APART);
        lay.group("Minutes", "");
        let mins: Vec<String> = LENGTHS.iter().map(u16::to_string).collect();
        lay.chips(Group::Length, &mins, 5, |i| LENGTHS[i] == self.ask.minutes);
        lay.gap(st::APART);
        lay.group("Energy", "");
        lay.chips(Group::Energy, &labels(&Energy::ALL, Energy::label), 3, |i| Energy::ALL[i] == self.ask.energy);
        lay.gap(st::APART);
        let recent: Vec<_> = self.history.iter().rev().take(5).collect();
        lay.group("Recent", &if self.history.is_empty() { String::new() } else { format!("{} done", self.history.len()) });
        if recent.is_empty() {
            para(&mut lay, f, Type::Body, Ink::Soft, "Your workouts will stand here, and Violet plans the next from them.");
        }
        for s in recent {
            row(&mut lay, &s.title, &words::session_line(s, self.city), "", None);
        }
        let say = if self.plan.is_some() { "Plan again with Violet" } else { "Plan with Violet" };
        lay.fixed(foot_key(), Kind::Key { word: say.into(), tone: Tone::Dark, ring: true, line: String::new() }, Some(Hit::PlanIt));
        lay.done()
    }

    fn settings(&self, f: &Typography) -> Page {
        let p = &self.profile;
        let mut lay = Lay::new(st::BELOW, 800.0);
        name(&mut lay, "Settings");
        head_back(&mut lay);
        row(&mut lay, "Your profile", &profile_line(p), "Edit", Some(Hit::EditProfile));
        lay.gap(st::APART - st::GAP);
        lay.group("Coach", "");
        switch(&mut lay, "Coach's voice", "Violet speaks the cues", p.voice, Toggle::Voice);
        switch(&mut lay, "Headphone buttons", "Play finishes a set, next skips it", p.headset_controls, Toggle::Headset);
        lay.gap(st::APART - st::GAP);
        lay.group("Weights in", "");
        lay.chips(Group::Units, &["Pounds".into(), "Kilos".into()], 2, |i| (i == 0) == (p.units == Units::Lb));
        lay.gap(st::APART);
        lay.group("How it works", "");
        para(
            &mut lay,
            f,
            Type::Body,
            Ink::Soft,
            "Violet plans on your paired Mac; no server is asked. Without the Mac, Trainer plans from its own library. Your music keeps its full quality: the coach only dips it while speaking.",
        );
        lay.done()
    }

    fn planning(&self, f: &Typography) -> Page {
        let mut lay = Lay::new(st::BELOW, FOOT);
        name(&mut lay, "Planning");
        let side = 168.0;
        lay.fixed([180.0 - side / 2.0, 214.0, side, side], Kind::Ring(Mode::Think), None);
        let status = self.planning.as_ref().map_or("Asking Violet", |p| p.status.as_str());
        let lines = wrap(f, Type::Title, status, MEASURE, 3);
        let h = lines.len() as f32 * line_h(Type::Title);
        lay.fixed([COLUMN, 430.0, MEASURE, h], text(lines, Type::Title, Ink::Ink, true), None);
        let a = &self.ask;
        let mut what = format!("{} \u{b7} {} min \u{b7} {} energy", a.focus.label(), a.minutes, a.energy.label().to_lowercase());
        if !a.note.is_empty() {
            what = format!("{what} \u{b7} \u{201c}{}\u{201d}", a.note);
        }
        let lines = wrap(f, Type::Body, &what, MEASURE, 3);
        let h2 = lines.len() as f32 * line_h(Type::Body);
        lay.fixed([COLUMN, 438.0 + h, MEASURE, h2], text(lines, Type::Body, Ink::Soft, true), None);
        key(&mut lay, foot_key(), "Cancel", Tone::Light, Hit::Cancel);
        lay.done()
    }

    fn plan_page(&self, f: &Typography) -> Page {
        let mut lay = Lay::footed(st::BELOW, UPPER);
        head_back(&mut lay);
        let Some(plan) = &self.plan else {
            name(&mut lay, "Plan");
            return lay.done();
        };
        lay.fixed([0.0, st::NAME_TOP, 360.0, 22.0], Kind::Name(plan.title.clone()), None);
        para(&mut lay, f, Type::Body, Ink::Ink, &plan.summary);
        lay.gap(20.0);
        let count: usize = plan.blocks.iter().map(|b| b.exercises.len()).sum();
        lay.flow(
            96.0,
            Kind::Stats(vec![
                (plan.minutes.to_string(), "minutes".into()),
                (count.to_string(), if count == 1 { "exercise" } else { "exercises" }.into()),
                (format!("{}/5", plan.intensity.clamp(1, 5)), "intensity".into()),
            ]),
            None,
        );
        lay.gap(st::UNDER);
        let source = match (&plan.source, self.note.is_empty()) {
            (_, false) => self.note.clone(),
            (Source::Violet { model }, true) if !model.is_empty() => format!("Planned by Violet with {model}."),
            (Source::Violet { .. }, true) => "Planned by Violet.".into(),
            (Source::Local, true) => "Planned on your phone from Trainer's library.".into(),
        };
        para(&mut lay, f, Type::Body, Ink::Soft, &source);
        lay.gap(st::GAP);
        para(&mut lay, f, Type::Body, Ink::Faint, &voice_words(&self.voice, self.profile.voice));
        for (b, block) in plan.blocks.iter().enumerate() {
            lay.gap(st::APART);
            lay.group(&block.name, &words::block_line(block));
            for (e, ex) in block.exercises.iter().enumerate() {
                row(&mut lay, &ex.name, &words::exercise_line(block, ex, self.profile.units), "", Some(Hit::Exercise(b, e)));
            }
            lay.gap(-st::GAP);
        }
        lay.gap(st::UNDER);
        para(&mut lay, f, Type::Body, Ink::Faint, "Tap an exercise to swap it.");
        for (i, (word, hit)) in [("Easier", Hit::Easier), ("Harder", Hit::Harder), ("New plan", Hit::NewPlan)].into_iter().enumerate() {
            key(&mut lay, across(UPPER, i, 3), word, Tone::Light, hit);
        }
        key(&mut lay, foot_key(), "Start workout", Tone::Dark, Hit::Start);
        lay.done()
    }

    fn live_page(&self, f: &Typography) -> Page {
        let mut lay = Lay::new(800.0, 800.0);
        let Some(live) = &self.live else { return lay.done() };
        let v = live.view(self.now());
        live_parts(&mut lay, f, live, &v, self.profile.units, self.live_work(&v));
        if v.phase == Phase::Paused {
            lay.page.sheet = pause_sheet(f, &v);
        }
        lay.done()
    }

    /// Whether the current set counts reps (the steppers show) rather than time.
    fn live_work(&self, v: &View) -> bool {
        self.live.as_ref().is_some_and(|l| l.work(self.now()).is_some_and(|w| !w.is_timed())) && v.secs_left.is_none()
    }

    fn summary_page(&self, f: &Typography) -> Page {
        let mut lay = Lay::footed(st::BELOW, FOOT);
        let Some(sum) = &self.summary else { return lay.done() };
        summary_parts(&mut lay, f, sum, self.profile.units);
        key(&mut lay, foot_key(), "Done", Tone::Dark, Hit::Finish);
        lay.done()
    }
}

/// How far the coach's voice is, in a sentence.
pub fn voice_words(v: &Voice, wanted: bool) -> String {
    match v {
        _ if !wanted => "Coach's voice is off: tones and the screen guide you.".into(),
        Voice::Off => String::new(),
        Voice::Preparing { have, want } => format!("Preparing the coach's voice: {have} of {want} lines. You can start now."),
        Voice::Ready => "The coach's voice is ready.".into(),
        Voice::Unavailable(why) if why.is_empty() => "The coach will use tones this time.".into(),
        Voice::Unavailable(why) => format!("The coach will use tones this time: {why}"),
    }
}

/// The Live screen, from the top down:
/// - the pause key, the block's name and the time;
/// - the bar of the whole workout;
/// - the exercise, very large, its target and its set;
/// - the stage: a countdown ring, or the reps and load steppers;
/// - the coach's cue (and the next exercise while resting);
/// - a row of quieter keys (skip, +30 s, or how the exercise felt);
/// - the huge key at the foot: Done, Skip rest or Start.
pub fn live_parts(lay: &mut Lay, f: &Typography, live: &Live, v: &View, units: Units, counting_reps: bool) {
    lay.fixed([kit::KEY_LEFT, st::HEAD_TOP, st::HEAD_KEY, st::HEAD_KEY], Kind::Disc(Sign::Pause), Some(Hit::Pause));
    lay.fixed([0.0, st::NAME_TOP, 360.0, 22.0], Kind::NameLine(v.block_name.clone(), words::clock(v.elapsed_secs)), None);
    lay.fixed([COLUMN, 104.0, MEASURE, 6.0], Kind::Bar(v.progress), None);

    let name = wrap(f, Type::Huge, &v.exercise_name, MEASURE, 2);
    let n = name.len().max(1) as f32;
    let top = if n > 1.0 { 124.0 } else { 140.0 };
    lay.fixed([COLUMN, top, MEASURE, n * line_h(Type::Huge)], text(name, Type::Huge, Ink::Ink, true), None);
    let under = top + n * line_h(Type::Huge) + 8.0;
    let resting = matches!(v.phase, Phase::Rest { .. });
    let rating = live.rating.as_deref().filter(|_| resting);
    let target = match (resting, rating) {
        (true, Some(_)) => "How did it feel?".to_string(),
        (true, None) => "Rest".to_string(),
        _ => v.target_words.clone(),
    };
    lay.fixed([COLUMN, under, MEASURE, 22.0], text(vec![f.fit(style(Type::Title), &target, MEASURE)], Type::Title, Ink::Ink, true), None);
    lay.fixed([COLUMN, under + 24.0, MEASURE, 20.0], text(vec![v.set_words.clone()], Type::Body, Ink::Soft, true), None);

    // the stage
    let stage = 262.0;
    match (v.secs_left, v.secs_total) {
        (Some(left), Some(total)) => {
            let side = 216.0;
            let share = if total == 0 { 0.0 } else { left as f32 / total as f32 };
            let label = match v.phase {
                Phase::GetReady { .. } => "Get ready",
                Phase::Rest { .. } => "left",
                Phase::Paused => "Paused",
                _ => "Work",
            };
            lay.fixed([180.0 - side / 2.0, stage, side, side], Kind::Countdown { share, secs: secs_words(left), label: label.into() }, None);
        }
        _ if counting_reps => {
            let disc = 64.0;
            let rows: Vec<(String, String, Hit, Hit)> = std::iter::once((live.reps.to_string(), "reps".to_string(), Hit::Reps(-1), Hit::Reps(1)))
                .chain(live.load.map(|l| (words::num(l), units.word().to_string(), Hit::Load(-1), Hit::Load(1))))
                .collect();
            for (i, (value, unit, minus, plus)) in rows.into_iter().enumerate() {
                let y = stage + 4.0 + i as f32 * 108.0;
                lay.fixed([st::EDGE + 8.0, y + 12.0, disc, disc], Kind::Disc(Sign::Minus), Some(minus));
                lay.fixed([360.0 - st::EDGE - 8.0 - disc, y + 12.0, disc, disc], Kind::Disc(Sign::Plus), Some(plus));
                lay.fixed([100.0, y, 160.0, st::FIGURE_H], Kind::Figure { value, unit: String::new(), counts: unit }, None);
            }
            if live.load.is_none() {
                lay.fixed([COLUMN, stage + 140.0, MEASURE, 20.0], text(vec!["Bodyweight".into()], Type::Body, Ink::Faint, true), None);
            }
        }
        _ if v.phase == Phase::Ready => {
            lay.fixed([COLUMN, stage + 90.0, MEASURE, 22.0], text(vec!["Ready when you are".into()], Type::Title, Ink::Soft, true), None);
        }
        _ => {}
    }

    // the exercise's form cue (the set is said over it already), or what comes
    // next while resting: its name, then its target
    let cue_top = 492.0;
    let lines = match resting {
        true => up_next(f, v.next_words.as_deref().unwrap_or_default()),
        false => wrap(f, Type::Body, &v.cue, MEASURE, 2),
    };
    let lh = line_h(Type::Body);
    for (i, line) in lines.into_iter().enumerate() {
        // (resting, the name of what is next in ink and its target softer under it)
        let ink = if resting && i == 0 { Ink::Ink } else { Ink::Soft };
        lay.fixed([COLUMN, cue_top + i as f32 * lh, MEASURE, lh], text(vec![line], Type::Body, ink, true), None);
    }

    // the quieter keys
    let row = 548.0;
    let chips: Vec<(String, Hit)> = match (v.phase, rating) {
        (Phase::Rest { .. }, Some(_)) => Effort::ALL.iter().enumerate().map(|(i, e)| (e.label().to_string(), Hit::Effort(i))).collect(),
        (Phase::Rest { .. }, None) => vec![("+30 s".into(), Hit::AddRest), ("Skip exercise".into(), Hit::SkipExercise)],
        (Phase::Ready | Phase::Done, _) => Vec::new(),
        _ => vec![("Skip set".into(), Hit::Skip), ("Skip exercise".into(), Hit::SkipExercise)],
    };
    let n = chips.len();
    for (i, (word, hit)) in chips.into_iter().enumerate() {
        lay.fixed(chip_at(row, i, n), Kind::Chip { word, on: false }, Some(hit));
    }

    // the huge key
    let (word, line) = match v.phase {
        Phase::Ready => ("Start", v.next_words.clone().unwrap_or_default()),
        Phase::Rest { .. } => ("Skip rest", String::new()),
        _ => ("Done", v.next_words.clone().unwrap_or_default()),
    };
    let top = row + super::layout::CHIP_H + 12.0;
    let at = [st::FOOT_SIDE, top, 360.0 - 2.0 * st::FOOT_SIDE, 800.0 - st::FOOT_BOTTOM - top];
    let hit = if v.phase == Phase::Ready { Hit::Start } else { Hit::Done };
    lay.fixed(at, Kind::Key { word: word.into(), tone: Tone::Dark, ring: false, line }, Some(hit));
}

/// "Next: Romanian deadlift · 10–12 reps · 30 lb" as two lines: "Up next:" and
/// the name (shortened to fit), then the target under it.
pub fn up_next(f: &Typography, next: &str) -> Vec<String> {
    let next = next.trim();
    if next.is_empty() {
        return Vec::new();
    }
    let rest = next.strip_prefix("Up next:").or_else(|| next.strip_prefix("Next:")).unwrap_or(next).trim();
    let (name, target) = rest.split_once(" \u{b7} ").unwrap_or((rest, ""));
    let s = style(Type::Body);
    let mut lines = vec![f.fit(s, &format!("Up next: {}", name.trim()), MEASURE)];
    if !target.trim().is_empty() {
        lines.push(f.fit(s, target.trim(), MEASURE));
    }
    lines
}

/// Seconds as a countdown shows them: "45", "1:30".
pub fn secs_words(s: u32) -> String {
    if s >= 60 {
        words::clock(s)
    } else {
        s.to_string()
    }
}

/// A sheet that floats over the foot: its ground, and where its insides begin.
fn sheet(h: f32) -> (Vec<Part>, f32) {
    let top = 800.0 - st::POP_IN - h;
    (vec![Part { at: [st::POP_IN, top, 360.0 - 2.0 * st::POP_IN, h], kind: Kind::Sheet, hit: None, scrolls: false }], top)
}

fn sheet_part(parts: &mut Vec<Part>, at: [f32; 4], kind: Kind, hit: Option<Hit>) {
    parts.push(Part { at, kind, hit, scrolls: false });
}

/// Inside a sheet: from 16 in.
const IN_SHEET: f32 = 2.0 * st::POP_IN;
const SHEET_W: f32 = 360.0 - 2.0 * IN_SHEET;

fn pause_sheet(f: &Typography, v: &View) -> Vec<Part> {
    let h = 28.0 + 22.0 + 8.0 + 20.0 + 24.0 + st::KEY_H + st::GAP + st::KEY_H + st::POP_IN;
    let (mut parts, top) = sheet(h);
    let mid = |l: &str, t: Type| text(vec![l.to_string()], t, if t == Type::Title { Ink::Ink } else { Ink::Soft }, true);
    sheet_part(&mut parts, [IN_SHEET, top + 28.0, SHEET_W, 22.0], mid("Paused", Type::Title), None);
    let line = format!("{} elapsed \u{b7} {}% done", words::clock(v.elapsed_secs), (v.progress * 100.0).round() as u32);
    sheet_part(&mut parts, [IN_SHEET, top + 58.0, SHEET_W, 20.0], mid(&f.fit(style(Type::Body), &line, SHEET_W), Type::Body), None);
    let keys = top + 102.0;
    let k = |word: &str, tone| Kind::Key { word: word.into(), tone, ring: false, line: String::new() };
    sheet_part(&mut parts, [IN_SHEET, keys, SHEET_W, st::KEY_H], k("Resume", Tone::Dark), Some(Hit::Resume));
    sheet_part(&mut parts, [IN_SHEET, keys + st::KEY_H + st::GAP, SHEET_W, st::KEY_H], k("End workout", Tone::Light), Some(Hit::End));
    parts
}

fn swap_sheet(sw: &Swap) -> Vec<Part> {
    let rows = sw.options.len() as f32;
    let h = 28.0 + 22.0 + 20.0 + rows * (ROW_ONE + st::GAP) + 16.0 + st::KEY_H + st::POP_IN;
    let (mut parts, top) = sheet(h);
    sheet_part(&mut parts, [IN_SHEET, top + 28.0, SHEET_W, 22.0], text(vec![format!("Swap {}", sw.name)], Type::Title, Ink::Ink, true), None);
    let mut y = top + 70.0;
    for (i, (_, name, level)) in sw.options.iter().enumerate() {
        sheet_part(&mut parts, [IN_SHEET, y, SHEET_W, ROW_ONE], Kind::Row { first: name.clone(), second: String::new(), end: level.clone() }, Some(Hit::SwapPick(i)));
        y += ROW_ONE + st::GAP;
    }
    let keep = Kind::Key { word: "Keep it".into(), tone: Tone::Light, ring: false, line: String::new() };
    sheet_part(&mut parts, [IN_SHEET, y + 12.0, SHEET_W, st::KEY_H], keep, Some(Hit::SwapKeep));
    parts
}

/// The summary: the time, the figures, the bests and Violet's words.
pub fn summary_parts(lay: &mut Lay, f: &Typography, sum: &Summary, units: Units) {
    let s = &sum.log;
    name_line(lay, if s.completed { "Workout done" } else { "Workout ended" }, &s.title);
    let mins = (s.ended_ms.saturating_sub(s.started_ms) / 60_000).max(1);
    let all = s.sets.len();
    let done = s.sets.iter().filter(|x| !x.skipped).count();
    lay.flow(st::FIGURE_H, Kind::Figure { value: mins.to_string(), unit: " min".into(), counts: format!("{done} of {all} sets done") }, None);
    lay.gap(st::APART);
    let t = &sum.totals;
    let mut stats = vec![(t.sets.to_string(), "sets".to_string()), (t.reps.to_string(), "reps".to_string())];
    if t.volume > 0.0 {
        stats.push((words::grouped(t.volume), format!("{} moved", units.word())));
    }
    lay.flow(96.0, Kind::Stats(stats), None);
    lay.gap(st::APART);
    lay.group("From Violet", "");
    match (&sum.debrief, sum.asking.is_some()) {
        (Some(words), _) => para(lay, f, Type::Body, Ink::Ink, words),
        (None, true) => {
            lay.flow_at([COLUMN - 3.0, lay.y - 3.0, 26.0, 26.0], Kind::Ring(Mode::Think), None);
            lay.flow_at([COLUMN + 34.0, lay.y, MEASURE - 34.0, 20.0], text(vec!["Violet is looking at your workout".into()], Type::Body, Ink::Soft, false), None);
            lay.gap(20.0);
        }
        (None, false) => para(lay, f, Type::Body, Ink::Soft, "Violet could not be reached. Your workout is saved."),
    }
    if !sum.bests.is_empty() {
        lay.gap(st::APART);
        lay.group("New bests", "");
        for b in &sum.bests {
            row(lay, &b.name, &b.words, "", None);
        }
        lay.gap(-st::GAP);
    }
    if !s.efforts.is_empty() {
        lay.gap(st::APART);
        lay.group("How it felt", "");
        for (name, e) in &s.efforts {
            row(lay, name, "", e.label(), None);
        }
        lay.gap(-st::GAP);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Ask, Block, BlockKind, Exercise, Plan, Work};

    fn plan() -> Plan {
        let ex = |name: &str, work| Exercise { name: name.into(), key: None, sets: 3, work, load: Some(30.0), per_side: false, rest_secs: 60, cue: String::new(), rpe: None };
        Plan {
            id: "p".into(),
            title: "Legs and core".into(),
            summary: "Squats first while you are fresh.".into(),
            minutes: 30,
            intensity: 3,
            blocks: vec![Block { name: "Main".into(), kind: BlockKind::Straight, rounds: 1, round_rest_secs: 0, exercises: vec![ex("Goblet squat", Work::Reps { min: 8, max: 10 }), ex("Plank", Work::Time { secs: 45 })] }],
            source: Source::Local,
            created_ms: 0,
            ask: Ask::default(),
        }
    }

    #[test]
    fn every_exercise_of_a_plan_can_be_tapped_and_the_keys_stay_on_the_glass() {
        let f = Typography::load();
        let mut app = super::super::scenes::app("plan", 0);
        app.plan = Some(plan());
        let page = app.page(&f);
        for (b, e) in [(0, 0), (0, 1)] {
            let at = page.place(Hit::Exercise(b, e), 0.0).expect("each exercise is a row");
            assert_eq!(page.hit(at[0] + at[2] / 2.0, at[1] + at[3] / 2.0, 0.0), Some(Hit::Exercise(b, e)));
        }
        for p in &page.parts {
            let [x, y, w, h] = p.at;
            assert!(x >= 0.0 && x + w <= 360.0 && (p.scrolls || y + h <= 800.0), "{:?} stays on the glass", p.kind);
        }
        assert!(page.place(Hit::Start, 0.0).is_some_and(|at| at[1] + at[3] <= 800.0 - st::FOOT_BOTTOM));
    }

    #[test]
    fn what_scrolls_clears_the_foot_and_is_never_touched_behind_it() {
        use super::super::layout::SLOP;
        let f = Typography::load();
        for scene in ["plan", "today", "summary", "summary-waiting"] {
            let app = super::super::scenes::app(scene, 0);
            let page = app.page(&f);
            assert!(page.footed(), "{scene}: keys stand at its foot");
            let band = page.window.1;
            let max = page.max_scroll();
            assert!(max > 0.0, "{scene}: the preview is long enough to scroll");
            // the keys at the foot stand inside the band of ground
            for p in page.parts.iter().filter(|p| !p.scrolls && p.hit.is_some() && p.at[1] > 400.0) {
                assert!(p.at[1] >= band, "{scene}: {:?} stands in the band", p.hit);
            }
            // at the end, every target and the last of all stand clear over the band
            let last = page.parts.iter().filter(|p| p.scrolls).map(|p| page.seen(p, max)).fold(0.0f32, |a, at| a.max(at[1] + at[3]));
            assert!(last <= band - st::GAP, "{scene}: the last part ends at {last}, over the band at {band}");
            for p in page.parts.iter().filter(|p| p.scrolls && p.hit.is_some()) {
                let at = page.seen(p, max);
                assert!(at[1] + at[3] + SLOP <= band, "{scene}: {:?} reaches into the band at the end: {at:?}", p.hit);
            }
            // anywhere in the band, what scrolls under it is never what a finger finds
            for off in [0.0, max / 2.0, max] {
                for p in page.parts.iter().filter(|p| p.scrolls && p.hit.is_some()) {
                    let at = page.seen(p, off);
                    for y in [band + 1.0, at[1] + at[3] / 2.0, 799.0] {
                        if y >= band && y >= at[1] && y <= at[1] + at[3] {
                            assert_ne!(page.hit(at[0] + at[2] / 2.0, y, off), p.hit, "{scene}: {:?} touched behind the foot", p.hit);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_rest_says_what_is_next_on_two_lines() {
        let f = Typography::load();
        assert_eq!(up_next(&f, "Next: Romanian deadlift \u{b7} 10\u{2013}12 reps \u{b7} 30 lb"), ["Up next: Romanian deadlift", "10\u{2013}12 reps \u{b7} 30 lb"]);
        let long = up_next(&f, "Next: Single-arm dumbbell Romanian deadlift to overhead press with a twist \u{b7} 8 reps");
        assert!(long[0].ends_with('\u{2026}') && long[1] == "8 reps", "a long name is shortened: {long:?}");
        assert!(up_next(&f, "").is_empty());
    }

    #[test]
    fn the_done_key_takes_the_foot_of_a_workout() {
        let f = Typography::load();
        for scene in ["live", "rest", "timed"] {
            let app = super::super::scenes::app(scene, 0);
            let page = app.page(&f);
            let done = page.place(Hit::Done, 0.0).expect("the huge key");
            assert!(done[3] >= 150.0 && done[2] >= 330.0, "{scene}: big enough for a sweaty thumb: {done:?}");
            assert_eq!(page.hit(180.0, 780.0, 0.0), Some(Hit::Done), "{scene}: the bottom of the glass is Done");
            // nothing else overlaps it
            for p in page.parts.iter().filter(|p| p.hit.is_some() && p.hit != Some(Hit::Done)) {
                assert!(p.at[1] + p.at[3] < done[1], "{scene}: {:?} is clear of Done", p.hit);
            }
        }
    }
}
