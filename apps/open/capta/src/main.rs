//! Capta for VioletOS: capture everything, decide once, act by context. An inbox, next actions
//! by context, what waits for someone, and a review one card at a time. Offline; no permissions.
mod list;
// The shell it shares with Planiko.
#[path = "../../planiko/src/ui.rs"]
mod ui;

use list::{List, Status, Tag};
use ui::{clean, day_name, App, Notice, Shell, Ui, KEY_Y};
use violet::{faceplate::studio as st, store::Journal};

const NAME: &str = "capta";
const TITLE_MAX: usize = 240;
const TAG_MAX: usize = 40;
const TABS_Y: f32 = 84.0;
const LIST: f32 = 150.0;
const ROW: f32 = 78.0;
const HEAD: f32 = 34.0;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tab {
    Inbox,
    Next,
    Waiting,
    Someday,
    Projects,
}

/// The places, their names and how wide each stands.
const TABS: [(Tab, &str, f32); 5] = [(Tab::Inbox, "Inbox", 64.0), (Tab::Next, "Next", 60.0), (Tab::Waiting, "Waiting", 76.0), (Tab::Someday, "Later", 62.0), (Tab::Projects, "Projects", 82.0)];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Act {
    Tab(Tab),
    Open(u32),
    Done(u32),
    Capture,
    Review,
    Back,
    Title,
    Status(Status),
    Tag(Tag),
    /// A suggestion of the page that asks for a word.
    Pick(usize),
    Due(i64),
    NoDue,
    Delete,
    Ok,
    AskBack,
    /// In the review: the card is as it should be.
    Keep,
    Tomorrow,
    Undo,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Ask {
    Capture,
    Title,
    Tag(Tag),
}

struct Review {
    ids: Vec<u32>,
    at: usize,
}

struct Capta {
    list: List,
    today: i64,
    tab: Tab,
    open: Option<u32>,
    ask: Option<(Ask, String)>,
    review: Option<Review>,
    scroll: f32,
    before: Option<(List, usize)>,
    notice: Option<Notice>,
    journal: Journal,
    /// The saved list could not be read: nothing is written over it.
    unreadable: bool,
}

/// A line of a list: a group's name, or an item.
enum Line {
    Head(String),
    Item(u32),
}

impl Capta {
    fn new(today: i64) -> Self {
        let mut journal = Journal::new(NAME);
        let saved = journal.load_str("");
        let list = if saved.is_empty() { Some(List::default()) } else { List::load(&saved) };
        let unreadable = list.is_none();
        let list = list.unwrap_or_default();
        Capta {
            // what can be done now, or the inbox while there is nothing decided
            tab: if list.count(Status::Next) > 0 { Tab::Next } else { Tab::Inbox },
            list,
            today,
            open: None,
            ask: None,
            review: None,
            scroll: 0.0,
            before: None,
            notice: if unreadable { Notice::new("The saved list can’t be read", false) } else { None },
            journal,
            unreadable,
        }
    }

    /// Change the list and keep it; with words to say, say them with an Undo.
    fn change(&mut self, say: &str, change: impl FnOnce(&mut List)) {
        let before = self.list.clone();
        change(&mut self.list);
        if self.list == before {
            return;
        }
        self.before = Some((before, self.review.as_ref().map_or(0, |r| r.at)));
        self.keep();
        if self.notice.is_none() && !say.is_empty() {
            self.notice = Notice::new(say, true);
        }
    }

    fn keep(&mut self) {
        self.notice = None;
        if self.unreadable || !ui::save_checked(NAME, &mut self.journal, &self.list.save()) {
            self.notice = Notice::new("Not saved: this list is only in memory", false);
        }
    }

    /// The item in hand: the one opened, or the review's card.
    fn current(&self) -> Option<u32> {
        self.open.or_else(|| self.review.as_ref().and_then(|r| r.ids.get(r.at).copied()))
    }

    fn lines(&self) -> Vec<Line> {
        let groups = match self.tab {
            Tab::Inbox => self.list.groups(Status::Inbox),
            Tab::Next => self.list.groups(Status::Next),
            Tab::Waiting => self.list.groups(Status::Waiting),
            Tab::Someday => self.list.groups(Status::Someday),
            Tab::Projects => self.list.projects(),
        };
        let named = matches!(self.tab, Tab::Next | Tab::Waiting | Tab::Projects);
        let mut out = Vec::new();
        for (name, ids) in groups {
            if named {
                let none = if self.tab == Tab::Next { "Anywhere" } else { "Someone" };
                out.push(Line::Head(if name.is_empty() { none.into() } else { name }));
            }
            out.extend(ids.into_iter().map(Line::Item));
        }
        out
    }

    fn height(line: &Line) -> f32 {
        match line {
            Line::Head(_) => HEAD,
            Line::Item(_) => ROW + 2.0,
        }
    }

    fn due(&self, day: i64) -> String {
        match day - self.today {
            0 => "due today".into(),
            1 => "due tomorrow".into(),
            -1 => "due yesterday".into(),
            d if d < 0 => format!("{} days late", -d),
            _ => format!("due {}", day_name(day)),
        }
    }

    /// What is worth knowing about an item that its place does not say already.
    fn second(&self, id: u32, all: bool) -> String {
        let Some(i) = self.list.get(id) else { return String::new() };
        let mut s = Vec::new();
        if let Some(d) = i.due {
            s.push(self.due(d));
        }
        if all || self.tab == Tab::Projects {
            s.push(match i.status {
                Status::Inbox => "in the inbox".into(),
                Status::Next => "next".into(),
                Status::Waiting if i.waiting.is_empty() => "waiting".into(),
                Status::Waiting => format!("waiting for {}", i.waiting),
                Status::Someday => "later".into(),
                Status::Done => "done".into(),
            });
        }
        if !i.context.is_empty() && (all || self.tab != Tab::Next) {
            s.push(i.context.clone());
        }
        if !i.project.is_empty() && (all || self.tab != Tab::Projects) {
            s.push(i.project.clone());
        }
        s.join(" · ")
    }

    fn draw_list(&mut self, ui: &mut Ui<Act>) {
        st::page(ui.cv);
        ui.title("Capta");
        st::tile(ui.cv, ui::LEFT, TABS_Y, ui::WIDE, 60.0, st::TILE);
        let mut x = ui::LEFT;
        for (tab, name, cell) in &TABS {
            let cell = *cell;
            let act = Act::Tab(*tab);
            if *tab == self.tab || ui.is_held(act) {
                let fill = if *tab == self.tab { st::GROUND } else { st::PRESSED };
                ui.cv.round_rect(st::rect(x + 4.0, TABS_Y + 4.0, cell - 8.0, 52.0), st::KEY_RADIUS * violet::faceplate::SCALE, fill);
            }
            let ink = if *tab == self.tab { st::INK } else { st::TILE_INK };
            ui.f.label_mid(ui.cv, st::text_style(), name, x, x + cell, TABS_Y + 20.0, ink);
            ui.hit(x, TABS_Y, cell, 60.0, act);
            x += cell;
        }

        let lines = self.lines();
        let scroll = violet::faceplate::snap(self.scroll);
        ui.window(LIST, KEY_Y - 6.0, |ui| {
            let mut y = LIST - scroll;
            for line in &lines {
                match line {
                    Line::Head(name) => ui.words(name, 40.0, y + 9.0, 280.0, st::SOFT),
                    Line::Item(id) => {
                        let i = self.list.get(*id).unwrap();
                        ui.row(y, ROW, &i.title, &self.second(*id, false), 76.0, Some(Act::Open(*id)));
                        ui.small(278.0, y + 9.0, 62.0, "Done", Act::Done(*id));
                    }
                }
                y += Self::height(line);
            }
        });
        if lines.is_empty() {
            let (first, then) = match self.tab {
                Tab::Inbox => ("The inbox is empty.", "Tap Capture to write down what is on your mind."),
                Tab::Next => ("No next actions.", "Open something in the inbox and choose Next."),
                Tab::Waiting => ("You wait for no one.", "What someone else has to do goes here."),
                Tab::Someday => ("Nothing for later.", "What you may do one day goes here."),
                Tab::Projects => ("No projects.", "Give an item a project and it shows here."),
            };
            ui.centred(first, 330.0, st::INK);
            ui.centred(then, 352.0, st::SOFT);
        }
        ui.keys(KEY_Y, &[("Review", false, Act::Review), ("Capture", true, Act::Capture)]);
    }

    /// The four places an item can be put, the one it is in marked.
    fn draw_places(ui: &mut Ui<Act>, y: f32, now: Status) {
        let places = [("Inbox", Status::Inbox), ("Next", Status::Next), ("Waiting", Status::Waiting), ("Later", Status::Someday)];
        ui.keys(y, &places.map(|(name, s)| (name, s == now, Act::Status(s))));
    }

    fn draw_item(&mut self, ui: &mut Ui<Act>, id: u32) {
        let Some(i) = self.list.get(id).cloned() else { return };
        st::page(ui.cv);
        ui.back(Act::Back);
        ui.title("Item");
        ui.row(104.0, 60.0, &i.title, "", 0.0, Some(Act::Title));
        Self::draw_places(ui, 172.0, i.status);
        let or = |s: &String| if s.is_empty() { "None".to_string() } else { s.clone() };
        let mut y = 243.0;
        if i.status == Status::Waiting {
            ui.setting(y, "Waiting for", &or(&i.waiting), Act::Tag(Tag::Waiting));
            y += 62.0;
        }
        ui.setting(y, "Context", &or(&i.context), Act::Tag(Tag::Context));
        ui.setting(y + 62.0, "Project", &or(&i.project), Act::Tag(Tag::Project));
        let due = i.due.map_or("None".into(), day_name);
        ui.stepper(y + 124.0, "Due", &due, Act::Due(-1), Act::Due(1));
        if i.due.is_some() {
            ui.row(y + 186.0, 60.0, "Remove the due day", "", 0.0, Some(Act::NoDue));
        }
        ui.keys(KEY_Y, &[("Delete", false, Act::Delete), ("Done", true, Act::Done(id))]);
    }

    fn draw_review(&mut self, ui: &mut Ui<Act>) {
        st::page(ui.cv);
        ui.back(Act::Back);
        ui.title("Review");
        let Some(id) = self.current() else {
            ui.centred("That was everything.", 330.0, st::INK);
            ui.centred("Every item has been looked at.", 352.0, st::SOFT);
            ui.keys(KEY_Y, &[("Close", true, Act::Back)]);
            return;
        };
        let r = self.review.as_ref().unwrap();
        let i = self.list.get(id).cloned().unwrap();
        st::tile(ui.cv, ui::LEFT, 104.0, ui::WIDE, 290.0, st::TILE);
        ui.words(&format!("{} of {}", r.at + 1, r.ids.len()), 32.0, 124.0, 200.0, st::TILE_INK);
        let style = violet::faceplate::t().title;
        let lines = violet::faceplate::parts::wrap(ui.f, style.into(), &i.title, 296.0);
        for (n, line) in lines.iter().take(6).enumerate() {
            ui.f.label(ui.cv, style, line, 32.0, 164.0 + n as f32 * 26.0, st::INK);
        }
        ui.words(&self.second(id, true), 32.0, 354.0, 296.0, st::TILE_INK);
        ui.hit(ui::LEFT, 104.0, ui::WIDE, 290.0, Act::Open(id));
        Self::draw_places(ui, KEY_Y - 201.0, i.status);
        ui.keys(KEY_Y - 134.0, &[("Due tomorrow", false, Act::Tomorrow), ("Done", false, Act::Done(id))]);
        ui.keys(KEY_Y, &[("Keep as it is", true, Act::Keep)]);
    }

    fn ask(&mut self, ask: Ask) {
        let item = self.current().and_then(|id| self.list.get(id));
        let text = match (ask, item) {
            (Ask::Title, Some(i)) => i.title.clone(),
            (Ask::Tag(t), Some(i)) => i.tag(t).clone(),
            _ => String::new(),
        };
        self.ask = Some((ask, text));
    }

    /// What is offered under the field: words used before, but not the one that stands there.
    fn picks(&self) -> Vec<String> {
        let Some((Ask::Tag(tag), text)) = &self.ask else { return Vec::new() };
        let set = self.current().and_then(|id| self.list.get(id)).map(|i| i.tag(*tag));
        // opened with a word in it, the field offers the others too
        let typed = if Some(text) == set { "" } else { text };
        self.list.words(*tag, typed).into_iter().filter(|w| w != text).take(4).collect()
    }

    fn set_tag(&mut self, tag: Tag, word: String) {
        let Some(id) = self.current() else { return };
        self.change("", |l| {
            let i = l.get_mut(id).unwrap();
            *i.tag_mut(tag) = word;
        });
    }

    fn next_card(&mut self) {
        if let (None, Some(r)) = (self.open, &mut self.review) {
            r.at += 1;
        }
    }
}

impl App for Capta {
    type Action = Act;

    fn draw(&mut self, ui: &mut Ui<Act>) {
        if let Some((ask, text)) = &self.ask {
            let (name, hint, word) = match ask {
                Ask::Capture => ("Capture", "What is on your mind?", "Into the inbox"),
                Ask::Title => ("Item", "What is it?", "Save"),
                Ask::Tag(Tag::Context) => ("Context", "Where, or with what?", "Save"),
                Ask::Tag(Tag::Project) => ("Project", "What is it part of?", "Save"),
                Ask::Tag(Tag::Waiting) => ("Waiting for", "Who, or what?", "Save"),
            };
            let picks: Vec<_> = self.picks().into_iter().enumerate().map(|(n, w)| (w, Act::Pick(n))).collect();
            ui.prompt(name, text, hint, &picks, word, Act::Ok, Act::AskBack);
            if *ask == Ask::Capture {
                if let Some(n) = &self.notice {
                    n.draw(ui, 180.0, Act::Undo);
                }
            }
            return;
        }
        let y = if let Some(id) = self.open {
            self.draw_item(ui, id);
            KEY_Y - 66.0
        } else if self.review.is_some() {
            self.draw_review(ui);
            KEY_Y - 65.0
        } else {
            self.draw_list(ui);
            KEY_Y - 66.0
        };
        if let Some(n) = &self.notice {
            n.draw(ui, y, Act::Undo);
        }
    }

    fn act(&mut self, a: Act) {
        match a {
            Act::Tab(t) => (self.tab, self.scroll, self.notice) = (t, 0.0, None),
            Act::Open(id) => (self.open, self.notice) = (Some(id), None),
            Act::Capture => {
                self.notice = None;
                self.ask(Ask::Capture);
            }
            Act::Review => {
                self.notice = None;
                self.review = Some(Review { ids: self.list.review(self.today), at: 0 });
            }
            Act::Back => {
                self.notice = None;
                if self.open.take().is_none() {
                    self.review = None;
                }
            }
            Act::Title => self.ask(Ask::Title),
            Act::Tag(t) => self.ask(Ask::Tag(t)),
            Act::Done(id) => {
                self.change("Done", |l| l.get_mut(id).unwrap().status = Status::Done);
                self.next_card();
                // back to the card's review or to the list it was opened from
                if self.open.take().is_some() && self.review.is_some() {
                    self.next_card();
                }
            }
            Act::Status(s) => {
                let Some(id) = self.current() else { return };
                let card = self.open.is_none();
                self.change(if card { "Moved" } else { "" }, |l| l.get_mut(id).unwrap().status = s);
                if s == Status::Waiting && self.list.get(id).is_some_and(|i| i.waiting.is_empty()) {
                    self.ask(Ask::Tag(Tag::Waiting));
                } else {
                    self.next_card();
                }
            }
            Act::Due(d) => {
                let (Some(id), today) = (self.current(), self.today) else { return };
                self.change("", |l| {
                    let i = l.get_mut(id).unwrap();
                    i.due = Some(i.due.map_or(today, |due| due + d));
                });
            }
            Act::NoDue => {
                let Some(id) = self.current() else { return };
                self.change("", |l| l.get_mut(id).unwrap().due = None);
            }
            Act::Tomorrow => {
                let (Some(id), day) = (self.current(), self.today + 1) else { return };
                self.change("Due tomorrow", |l| l.get_mut(id).unwrap().due = Some(day));
                self.next_card();
            }
            Act::Keep => {
                self.notice = None;
                self.next_card();
            }
            Act::Delete => {
                let Some(id) = self.open.take() else { return };
                self.change("Deleted", |l| l.items.retain(|i| i.id != id));
                if let Some(r) = &mut self.review {
                    r.ids.retain(|i| *i != id);
                }
            }
            Act::Pick(n) => {
                let (Some(word), Some((Ask::Tag(tag), _))) = (self.picks().get(n).cloned(), &self.ask) else { return };
                let tag = *tag;
                self.ask = None;
                self.set_tag(tag, word);
                if tag == Tag::Waiting {
                    self.next_card();
                }
            }
            Act::Ok => self.go(),
            Act::AskBack => {
                if let Some((Ask::Tag(Tag::Waiting), _)) = self.ask.take() {
                    self.next_card();
                }
            }
            Act::Undo => {
                let undo = self.notice.take().is_some_and(|n| n.undo);
                if let Some((before, at)) = self.before.take().filter(|_| undo) {
                    self.list = before;
                    if let Some(r) = &mut self.review {
                        r.at = at;
                        // a deleted card comes back with its item
                        r.ids = self.list.review(self.today).into_iter().filter(|i| !r.ids.contains(i)).chain(r.ids.iter().copied()).collect();
                    }
                    self.keep();
                }
            }
        }
    }

    fn field(&mut self) -> Option<(&mut String, usize)> {
        self.ask.as_mut().map(|(ask, t)| (t, if matches!(ask, Ask::Tag(_)) { TAG_MAX } else { TITLE_MAX }))
    }

    fn go(&mut self) {
        let Some((ask, text)) = self.ask.take() else { return };
        let text = clean(&text);
        match ask {
            // the field stays for the next thing; an empty one is the end of it
            Ask::Capture if text.is_empty() => {}
            Ask::Capture => {
                self.change("In the inbox", |l| {
                    l.capture(&text);
                });
                self.ask = Some((Ask::Capture, String::new()));
            }
            Ask::Title if text.is_empty() => {}
            Ask::Title => {
                let Some(id) = self.current() else { return };
                self.change("", |l| l.get_mut(id).unwrap().title = text);
            }
            Ask::Tag(tag) => {
                self.set_tag(tag, text);
                if tag == Tag::Waiting {
                    self.next_card();
                }
            }
        }
    }

    fn scroll(&mut self) -> (&mut f32, f32) {
        let all: f32 = self.lines().iter().map(Self::height).sum();
        let max = all + 70.0 - (KEY_Y - 6.0 - LIST);
        let list = self.open.is_none() && self.ask.is_none() && self.review.is_none();
        let max = if list { max } else { self.scroll };
        (&mut self.scroll, max)
    }

    fn notice(&mut self) -> &mut Option<Notice> {
        &mut self.notice
    }

    fn wake(&mut self) {
        self.today = ui::wall_minutes().div_euclid(1440);
    }
}

fn main() {
    Shell::new(Capta::new(ui::wall_minutes().div_euclid(1440))).run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use ui::testing::{shot, tap};

    fn capture(s: &mut Shell<Capta>, text: &str) {
        s.app.ask.as_mut().unwrap().1.push_str(text);
        tap(s, Act::Ok);
    }

    /// One test, since the folder the data goes to is the whole process's.
    #[test]
    fn from_the_inbox_to_done() {
        let dir = std::env::temp_dir().join(format!("capta-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::env::set_var("VIOLET_FAKE_DATA", &dir);
        let today = violet::time::days_from_civil(2026, 12, 23);
        let mut s = Shell::new(Capta::new(today));
        shot(&mut s, "1-empty");
        tap(&mut s, Act::Capture);
        for t in ["Call the dentist", "Wrap the presents", "Logo files from Marco", "Learn to bake bread", "Book the train to Rome", "New bulb for the hall"] {
            capture(&mut s, t);
        }
        s.app.ask.as_mut().unwrap().1.push_str("Ask about the");
        shot(&mut s, "2-capture");
        tap(&mut s, Act::AskBack);
        assert_eq!(s.app.list.count(Status::Inbox), 6);

        // decide: one by one on the item's page
        tap(&mut s, Act::Open(1));
        tap(&mut s, Act::Status(Status::Next));
        tap(&mut s, Act::Tag(Tag::Context));
        shot(&mut s, "3-context");
        tap(&mut s, Act::Pick(1));
        assert_eq!(s.app.list.get(1).unwrap().context, "Phone");
        tap(&mut s, Act::Due(1));
        shot(&mut s, "4-item");
        tap(&mut s, Act::Back);

        // decide: in the review, card after card
        tap(&mut s, Act::Review);
        assert_eq!(s.app.current(), Some(1)); // due today comes first
        tap(&mut s, Act::Keep);
        shot(&mut s, "5-review");
        tap(&mut s, Act::Status(Status::Next));
        assert_eq!(s.app.current(), Some(3));
        tap(&mut s, Act::Status(Status::Waiting));
        capture(&mut s, "Marco");
        assert_eq!(s.app.list.get(3).unwrap().waiting, "Marco");
        assert_eq!(s.app.current(), Some(4));
        tap(&mut s, Act::Status(Status::Someday));
        tap(&mut s, Act::Tomorrow);
        assert_eq!(s.app.current(), Some(6));
        tap(&mut s, Act::Done(6));
        assert_eq!(s.app.current(), None);
        shot(&mut s, "6-review-over");
        tap(&mut s, Act::Undo);
        assert_eq!((s.app.current(), s.app.list.get(6).unwrap().status), (Some(6), Status::Inbox));
        tap(&mut s, Act::Back);

        for (id, context, project) in [(2, "Home", "Christmas"), (6, "Home", ""), (5, "Computer", "Christmas")] {
            let i = s.app.list.get_mut(id).unwrap();
            (i.status, i.context, i.project) = (Status::Next, context.into(), project.into());
        }
        tap(&mut s, Act::Tab(Tab::Next));
        shot(&mut s, "7-next");
        tap(&mut s, Act::Done(2));
        shot(&mut s, "8-done");
        tap(&mut s, Act::Undo);
        tap(&mut s, Act::Tab(Tab::Projects));
        shot(&mut s, "9-projects");
        tap(&mut s, Act::Open(5));
        tap(&mut s, Act::Delete);
        assert!(s.app.list.get(5).is_none());

        // the next start finds it as it was left
        assert_eq!(Capta::new(today).list, s.app.list);

        // a list this version cannot read is never written over
        Journal::new(NAME).save_str("capta 9\nsomething newer");
        let mut s = Shell::new(Capta::new(today));
        s.app.change("In the inbox", |l| {
            l.capture("x");
        });
        assert!(!s.app.notice.as_ref().unwrap().undo);
        assert_eq!(Journal::new(NAME).load_str(""), "capta 9\nsomething newer");
    }
}
