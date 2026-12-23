//! Planiko for VioletOS: plan the day, then follow it. Check in and out for real times,
//! postpone to the next free room, and plan again round appointments. Offline; no permissions.
mod plan;
mod ui;

use plan::{Event, Plan, Priority, State, DAY, LONGEST, STEP};
use ui::{clean, day_name, App, Notice, Shell, Ui, KEY_Y};
use violet::{faceplate::studio as st, store::Journal};

const NAME: &str = "planiko";
const TITLE_MAX: usize = 120;
const STRIP: f32 = 80.0;
const LIST: f32 = 148.0;
const ROW: f32 = 78.0;
const GAP_ROW: f32 = 60.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Act {
    Day(i64),
    Today,
    Open(u32),
    Free(i64),
    New,
    Auto,
    CheckIn(u32),
    CheckOut(u32),
    Pause(u32),
    Postpone(u32),
    Back,
    Title,
    TitleOk,
    TitleBack,
    MoveDay(i64),
    Start(i64),
    Length(i64),
    Prio,
    Fixed,
    Keep,
    Delete,
    Undo,
}

struct Planiko {
    plan: Plan,
    now: i64,
    day: i64,
    /// The event in hand (a copy, kept on Save) and whether it is new.
    edit: Option<(Event, bool)>,
    typing: Option<String>,
    scroll: f32,
    before: Option<Plan>,
    notice: Option<Notice>,
    journal: Journal,
    /// The saved plan could not be read: nothing is written over it.
    unreadable: bool,
}

fn span(min: i64) -> String {
    match (min / 60, min % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m}"),
    }
}

fn clock(t: i64) -> String {
    let m = t.rem_euclid(DAY);
    format!("{}:{:02}", m / 60, m % 60)
}

fn when(now: i64, t: i64) -> String {
    match t.div_euclid(DAY) - now.div_euclid(DAY) {
        0 => clock(t),
        1 => format!("tomorrow {}", clock(t)),
        _ => format!("{} {}", day_name(t.div_euclid(DAY)), clock(t)),
    }
}

/// A line of the day: an event, or the room between two.
enum Line {
    Event(u32),
    Free(i64, i64),
}

impl Planiko {
    fn new(now: i64) -> Self {
        let mut journal = Journal::new(NAME);
        let saved = journal.load_str("");
        let plan = if saved.is_empty() { Some(Plan::default()) } else { Plan::load(&saved) };
        let unreadable = plan.is_none();
        Planiko {
            plan: plan.unwrap_or_default(),
            now,
            day: now.div_euclid(DAY),
            edit: None,
            typing: None,
            scroll: 0.0,
            before: None,
            notice: if unreadable { Notice::new("The saved plan can’t be read", false) } else { None },
            journal,
            unreadable,
        }
    }

    /// Change the plan, keep it, and say so with an Undo.
    fn change(&mut self, say: impl FnOnce(&mut Plan, i64) -> Option<String>) {
        let before = self.plan.clone();
        let said = say(&mut self.plan, self.now);
        if self.plan != before {
            self.before = Some(before);
            self.keep();
        }
        if self.notice.as_ref().is_none_or(|n| n.undo) {
            self.notice = said.and_then(|s| Notice::new(s, true));
        }
    }

    fn keep(&mut self) {
        self.notice = None;
        if self.unreadable || !ui::save_checked(NAME, &mut self.journal, &self.plan.save()) {
            self.notice = Notice::new("Not saved: this plan is only in memory", false);
        }
    }

    fn lines(&self) -> Vec<Line> {
        let (open, close) = (self.day * DAY + plan::OPENS, self.day * DAY + plan::CLOSES);
        let mut at = if self.day == self.now.div_euclid(DAY) { plan::quarter(self.now).max(open) } else { open };
        let past = self.day < self.now.div_euclid(DAY);
        let mut out = Vec::new();
        for e in self.plan.on(self.day) {
            if !past && e.start.min(close) - at >= STEP {
                out.push(Line::Free(at, e.start.min(close)));
            }
            out.push(Line::Event(e.id));
            at = at.max(plan::quarter(e.end()));
        }
        if !past && !out.is_empty() && close - at >= STEP {
            out.push(Line::Free(at, close));
        }
        out
    }

    fn height(line: &Line) -> f32 {
        match line {
            Line::Event(_) => ROW + 2.0,
            Line::Free(..) => GAP_ROW,
        }
    }

    fn second(&self, e: &Event) -> String {
        if e.state == State::Running {
            let left = e.end() - self.now;
            let spent = span((self.now - e.start).max(0));
            return if left >= 0 { format!("Running {spent} · {} left", span(left)) } else { format!("Running {spent} · {} over", span(-left)) };
        }
        let mut s = format!("{} – {}", clock(e.start), clock(e.end()));
        if e.state == State::Done {
            return format!("Done · {s}");
        }
        if let Some(other) = self.plan.clash(e.id) {
            s += &format!(" · overlaps {}", other.title);
        } else if e.end() <= self.now {
            s += " · missed";
        } else if e.fixed {
            s += " · fixed";
        } else if e.priority != Priority::Normal {
            s += &format!(" · {}", e.priority.name().to_lowercase());
        }
        s
    }

    fn draw_day(&mut self, ui: &mut Ui<Act>) {
        st::page(ui.cv);
        let today = self.now.div_euclid(DAY);
        ui.title(&if self.day == today { format!("Today, {}", day_name(self.day)) } else { day_name(self.day) });
        if self.day != today {
            ui.words_end("Today", 328.0, 49.0, st::SOFT);
            ui.hit(280.0, 36.0, 72.0, 44.0, Act::Today);
        }
        // the week the day is in, Monday first
        let monday = self.day - (self.day + 3).rem_euclid(7);
        let cell = ui::WIDE / 7.0;
        for i in 0..7 {
            let day = monday + i;
            let x = ui::LEFT + i as f32 * cell;
            let act = Act::Day(day);
            if day == self.day || ui.is_held(act) {
                let fill = if day == self.day { st::KEY } else { st::PRESSED };
                ui.cv.round_rect(st::rect(x + 1.0, STRIP, cell - 2.0, 60.0), 15.0 * violet::faceplate::SCALE, fill);
            }
            let ink = if day == self.day { st::ON_KEY } else if day < today { st::FAINT } else { st::INK };
            let name = day_name(day);
            let mut words = name.split(' ');
            let style = st::text_style();
            ui.f.label_mid(ui.cv, style, &words.next().unwrap()[..1], x, x + cell, STRIP + 9.0, ink);
            ui.f.label_mid(ui.cv, style, words.next().unwrap(), x, x + cell, STRIP + 30.0, ink);
            ui.hit(x, STRIP, cell, 60.0, act);
        }

        let lines = self.lines();
        let foot = KEY_Y - 6.0;
        let scroll = violet::faceplate::snap(self.scroll);
        ui.window(LIST, foot, |ui| {
            let mut y = LIST - scroll;
            for line in &lines {
                match line {
                    Line::Event(id) => {
                        let e = self.plan.get(*id).unwrap();
                        ui.row(y, ROW, &e.title, &self.second(e), 76.0, Some(Act::Open(*id)));
                        match e.state {
                            State::Planned => ui.small(278.0, y + 9.0, 62.0, "Start", Act::CheckIn(*id)),
                            State::Running => ui.small(278.0, y + 9.0, 62.0, "End", Act::CheckOut(*id)),
                            State::Done => st::check(ui.cv, 312.0, y + ROW / 2.0),
                        }
                    }
                    Line::Free(a, b) => {
                        let ink = if ui.is_held(Act::Free(*a)) { st::INK } else { st::FAINT };
                        ui.words(&format!("{} · {} free", clock(*a), span(b - a)), 40.0, y + 20.0, 240.0, ink);
                        ui.words_end("+", 316.0, y + 20.0, ink);
                        ui.hit(ui::LEFT, y, ui::WIDE, GAP_ROW, Act::Free(*a));
                    }
                }
                y += Self::height(line);
            }
        });
        if lines.is_empty() {
            ui.centred("Nothing planned.", 330.0, st::INK);
            ui.centred("Tap New to add the first thing.", 352.0, st::SOFT);
        }
        ui.keys(KEY_Y, &[("Plan again", false, Act::Auto), ("New", true, Act::New)]);
    }

    fn draw_event(&mut self, ui: &mut Ui<Act>) {
        let Some((e, new)) = &self.edit else { return };
        st::page(ui.cv);
        ui.back(Act::Back);
        ui.title(if *new { "New" } else { "Event" });
        ui.row(104.0, 60.0, if e.title.is_empty() { "What is it?" } else { &e.title }, "", 0.0, Some(Act::Title));
        if e.state == State::Planned {
            ui.stepper(166.0, "Day", &day_name(e.day()), Act::MoveDay(-1), Act::MoveDay(1));
            ui.stepper(228.0, "Starts", &clock(e.start), Act::Start(-STEP), Act::Start(STEP));
            ui.stepper(290.0, "Length", &span(e.len), Act::Length(-STEP), Act::Length(STEP));
            ui.setting(352.0, "Priority", e.priority.name(), Act::Prio);
            ui.setting(414.0, "Can move", if e.fixed { "No, an appointment" } else { "Yes" }, Act::Fixed);
        } else {
            ui.row(166.0, ROW, &day_name(e.day()), &self.second(e), 0.0, None);
        }
        let id = e.id;
        match (e.state, *new) {
            (State::Planned, true) => ui.keys(KEY_Y, &[("Add", true, Act::Keep)]),
            (State::Planned, false) => {
                ui.keys(KEY_Y - 134.0, &[("Start now", false, Act::CheckIn(id)), ("Postpone", false, Act::Postpone(id))]);
                ui.keys(KEY_Y - 67.0, &[("Delete", false, Act::Delete)]);
                ui.keys(KEY_Y, &[("Save", true, Act::Keep)]);
            }
            (State::Running, _) => {
                ui.keys(KEY_Y - 67.0, &[("Delete", false, Act::Delete), ("Pause", false, Act::Pause(id))]);
                ui.keys(KEY_Y, &[("End", true, Act::CheckOut(id))]);
            }
            (State::Done, _) => ui.keys(KEY_Y, &[("Delete", false, Act::Delete), ("Save", true, Act::Keep)]),
        }
    }

    fn open_new(&mut self, start: i64) {
        let id = self.plan.free_id();
        self.edit = Some((Event { id, title: String::new(), start, len: 60, fixed: false, priority: Priority::Normal, state: State::Planned }, true));
        self.typing = Some(String::new());
    }

    fn close(&mut self) {
        self.edit = None;
        self.typing = None;
    }
}

impl App for Planiko {
    type Action = Act;

    fn draw(&mut self, ui: &mut Ui<Act>) {
        if let Some(text) = &self.typing {
            return ui.prompt("What is it?", text, "Write a report", &[], "Next", Act::TitleOk, Act::TitleBack);
        }
        if self.edit.is_some() {
            self.draw_event(ui);
        } else {
            self.draw_day(ui);
            if let Some(n) = &self.notice {
                n.draw(ui, KEY_Y - 66.0, Act::Undo);
            }
        }
    }

    fn act(&mut self, a: Act) {
        let quiet = matches!(a, Act::Day(_) | Act::Today | Act::Open(_) | Act::Free(_) | Act::New);
        if quiet {
            self.notice = None;
        }
        match a {
            Act::Day(d) => (self.day, self.scroll) = (d, 0.0),
            Act::Today => (self.day, self.scroll) = (self.now.div_euclid(DAY), 0.0),
            Act::Open(id) => self.edit = self.plan.get(id).map(|e| (e.clone(), false)),
            Act::Free(t) => self.open_new(t),
            Act::New => {
                let from = self.now.max(self.day * DAY);
                self.open_new(self.plan.room_for(from, 60, None));
            }
            Act::Auto => {
                let day = self.day;
                if day < self.now.div_euclid(DAY) {
                    self.notice = Notice::new("That day has gone by", false);
                } else {
                    self.change(|p, now| Some(match p.auto(day, now) {
                        0 => return None,
                        1 => "1 event moved".into(),
                        n => format!("{n} events moved"),
                    }));
                    if self.notice.is_none() {
                        self.notice = Notice::new("Already in order", false);
                    }
                }
            }
            Act::CheckIn(id) => {
                self.close();
                self.change(|p, now| {
                    p.check_in(id, now);
                    Some(format!("Started at {}", clock(now)))
                });
                (self.day, self.scroll) = (self.now.div_euclid(DAY), 0.0);
            }
            Act::CheckOut(id) => {
                self.close();
                self.change(|p, now| {
                    p.check_out(id, now);
                    Some(format!("Done in {}", span(p.get(id)?.len)))
                });
            }
            Act::Pause(id) => {
                self.close();
                self.change(|p, now| Some(p.pause(id, now).map_or("Done: nothing was left".into(), |t| format!("The rest is at {}", when(now, t)))));
            }
            Act::Postpone(id) => {
                self.close();
                self.change(|p, now| p.postpone(id, now).map(|t| format!("Moved to {}", when(now, t))));
            }
            Act::Back => self.close(),
            Act::Title => self.typing = self.edit.as_ref().map(|(e, _)| e.title.clone()),
            Act::TitleOk => self.go(),
            Act::TitleBack => {
                self.typing = None;
                if self.edit.as_ref().is_some_and(|(e, new)| *new && e.title.is_empty()) {
                    self.close();
                }
            }
            Act::MoveDay(_) | Act::Start(_) | Act::Length(_) | Act::Prio | Act::Fixed => {
                let Some((e, _)) = &mut self.edit else { return };
                match a {
                    Act::MoveDay(d) => e.start += d * DAY,
                    // back to whole quarters, whatever minute a check in left it at
                    Act::Start(d) if d > 0 => e.start = plan::quarter(e.start + 1),
                    Act::Start(_) => e.start = (e.start - 1).div_euclid(STEP) * STEP,
                    Act::Length(d) if d > 0 => e.len = plan::quarter(e.len + 1).min(LONGEST),
                    Act::Length(_) => e.len = ((e.len - 1).div_euclid(STEP) * STEP).max(STEP),
                    Act::Prio => e.priority = e.priority.next(),
                    _ => e.fixed = !e.fixed,
                }
            }
            Act::Keep => {
                let Some((e, new)) = self.edit.take() else { return };
                self.day = e.day();
                self.change(|p, _| {
                    match p.get_mut(e.id) {
                        Some(old) => *old = e,
                        None => p.events.push(e),
                    }
                    Some(if new { "Added" } else { "Saved" }.into())
                });
            }
            Act::Delete => {
                let Some((e, _)) = self.edit.take() else { return };
                self.change(|p, _| {
                    p.events.retain(|x| x.id != e.id);
                    Some("Deleted".into())
                });
            }
            Act::Undo => {
                let undo = self.notice.take().is_some_and(|n| n.undo);
                if let Some(before) = self.before.take().filter(|_| undo) {
                    self.plan = before;
                    self.keep();
                }
            }
        }
    }

    fn field(&mut self) -> Option<(&mut String, usize)> {
        self.typing.as_mut().map(|t| (t, TITLE_MAX))
    }

    fn go(&mut self) {
        let Some(text) = self.typing.as_ref().map(|t| clean(t)).filter(|t| !t.is_empty()) else { return };
        if let Some((e, _)) = &mut self.edit {
            e.title = text;
        }
        self.typing = None;
    }

    fn scroll(&mut self) -> (&mut f32, f32) {
        let all: f32 = self.lines().iter().map(Self::height).sum();
        // room for the notice that can stand over the last row
        let max = all + 70.0 - (KEY_Y - 6.0 - LIST);
        let max = if self.edit.is_some() || self.typing.is_some() { self.scroll } else { max };
        (&mut self.scroll, max)
    }

    fn notice(&mut self) -> &mut Option<Notice> {
        &mut self.notice
    }

    fn wake(&mut self) {
        let was = self.now.div_euclid(DAY);
        self.now = ui::wall_minutes();
        if self.day == was {
            self.day = self.now.div_euclid(DAY);
        }
    }
}

fn main() {
    Shell::new(Planiko::new(ui::wall_minutes())).run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui::testing::{shot, tap};

    // Wednesday 23 December 2026, 9:10
    fn now() -> i64 {
        violet::time::days_from_civil(2026, 12, 23) * DAY + 9 * 60 + 10
    }

    fn fresh(name: &str) -> Shell<Planiko> {
        let dir = std::env::temp_dir().join(format!("planiko-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::env::set_var("VIOLET_FAKE_DATA", &dir);
        Shell::new(Planiko::new(now()))
    }

    fn add(p: &mut Plan, title: &str, h: i64, m: i64, len: i64) -> u32 {
        let id = p.free_id();
        let start = now().div_euclid(DAY) * DAY + h * 60 + m;
        p.events.push(Event { id, title: title.into(), start, len, fixed: false, priority: Priority::Normal, state: State::Planned });
        id
    }

    /// One test, since the folder the data goes to is the whole process's.
    #[test]
    fn a_day_from_first_start_to_the_next() {
        let mut s = fresh("day");
        shot(&mut s, "1-empty");
        tap(&mut s, Act::New);
        for c in "Write the ".chars() {
            s.app.typing.as_mut().unwrap().push(c);
        }
        s.app.typing.as_mut().unwrap().push_str(" report\t");
        shot(&mut s, "2-title");
        tap(&mut s, Act::TitleOk);
        assert_eq!(s.app.edit.as_ref().unwrap().0.title, "Write the report");
        tap(&mut s, Act::Length(STEP));
        tap(&mut s, Act::Prio);
        tap(&mut s, Act::Prio);
        shot(&mut s, "3-new");
        tap(&mut s, Act::Keep);
        let e = s.app.plan.events[0].clone();
        assert_eq!((clock(e.start).as_str(), e.len, e.priority), ("9:15", 75, Priority::High));

        let stand = add(&mut s.app.plan, "Stand-up with the team", 9, 30, 30);
        s.app.plan.get_mut(stand).unwrap().fixed = true;
        let walk = add(&mut s.app.plan, "Walk", 9, 30, 45);
        add(&mut s.app.plan, "Lunch with Anna", 13, 0, 60);
        shot(&mut s, "4-overlaps");
        tap(&mut s, Act::Auto);
        assert!(s.app.plan.events.iter().all(|e| s.app.plan.clash(e.id).is_none()));
        shot(&mut s, "5-planned");
        let planned = s.app.plan.clone();
        tap(&mut s, Act::CheckIn(e.id));
        s.app.now += 25;
        shot(&mut s, "6-running");
        tap(&mut s, Act::Open(e.id));
        shot(&mut s, "7-running-page");
        tap(&mut s, Act::Pause(e.id));
        assert_eq!(s.app.plan.events.len(), 5);
        shot(&mut s, "8-paused");
        tap(&mut s, Act::Undo);
        assert_eq!(s.app.plan.get(e.id).unwrap().state, State::Running);
        tap(&mut s, Act::CheckOut(e.id));
        assert_ne!(s.app.plan, planned);
        tap(&mut s, Act::Open(walk));
        shot(&mut s, "9-event");
        tap(&mut s, Act::Postpone(walk));
        assert!(s.app.plan.clash(walk).is_none());
        tap(&mut s, Act::Open(walk));
        tap(&mut s, Act::Delete);
        assert!(s.app.plan.get(walk).is_none());

        // the next start finds it as it was left
        let again = Planiko::new(now());
        assert_eq!(again.plan, s.app.plan);

        // a plan this version cannot read is never written over
        let mut j = Journal::new(NAME);
        j.save_str("planiko 9\nsomething newer");
        let mut s = Shell::new(Planiko::new(now()));
        s.app.change(|p, _| {
            add(p, "x", 10, 0, 30);
            Some("Added".into())
        });
        assert!(!s.app.notice.as_ref().unwrap().undo);
        assert_eq!(Journal::new(NAME).load_str(""), "planiko 9\nsomething newer");
    }

    #[test]
    fn stepping_goes_back_to_quarters() {
        let mut p = Planiko::new(now());
        p.unreadable = true; // this test keeps nothing
        p.open_new(now() + 1);
        p.act(Act::Start(-STEP));
        assert_eq!(clock(p.edit.as_ref().unwrap().0.start), "9:00");
        p.act(Act::Start(STEP));
        assert_eq!(clock(p.edit.as_ref().unwrap().0.start), "9:15");
        for _ in 0..100 {
            p.act(Act::Length(-STEP));
        }
        assert_eq!(p.edit.as_ref().unwrap().0.len, STEP);
    }
}
