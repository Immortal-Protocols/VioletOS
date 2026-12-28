//! What changed while Home was behind, found out without keeping a finger waiting.
//!
//! When it is seen again Home has to know its layout (Phone Twin writes it too), the applications, the
//! look, the names given to them, the games among them, the build, the update and the offer it shows,
//! and what Settings, My Violet and the stores ask of it. That is about a hundred calls of the runtime,
//! one after the other: 200 to 300 ms in the emulator (25 December, about 2.3 ms each: the layout 65 ms,
//! the games 35, what was installed 30, the rest 5 to 20 each), all of it on the thread that takes the
//! touches. So:
//!
//! - While a window is still on its way home Home takes touches and nothing else (`CatchUp::shown`).
//!   What lay over Home when it was left (search, edit mode, a sheet) goes at once, with what it has.
//! - Once the window is there, no finger is on Home and nothing on it moves, a thread of its own reads
//!   everything and compares it with what Home has (`read`, `differs`). It changes nothing by that, no
//!   file and no setting, so an answer nobody wants any more is lost without harm, and what it found
//!   is found again the next time.
//! - Mostly nothing differs, and Home has nothing to do. If something does, Home takes it over from
//!   what was read (main.rs, FOCUS_GAINED), again only at rest. If anything happened to Home since it
//!   asked, it asks anew: what was found may be older than what it has.
use std::collections::HashMap;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::edit::{self, Kept, Layout};
use crate::update_card::Banner;
use crate::{games, mac_offer::Offer, ui};
use violet::faceplate::building::{Build, Stage};

/// What Home has: what is there now is compared with it.
pub struct Has {
    pub layout: Layout,
    pub installed: Vec<ui::App>,
    pub tiles: Vec<ui::App>,
    pub visit: usize,
    pub update: Option<Banner>,
    pub offer: Option<Offer>,
    pub build: Option<Build>,
    /// The number of the look it wears (`fp.rev`), and whether search opens on the livelier spring.
    pub look: Option<u32>,
    pub snappy: bool,
}

/// What there is now, as it was read.
pub struct Found {
    /// The number of the look.
    pub look: u32,
    /// Search opens on the livelier spring (pull.rs `spring`).
    pub snappy: bool,
    /// Settings asks for edit mode.
    pub edit: bool,
    /// The layout, if somebody else wrote it.
    pub layout: Option<Kept>,
    /// The suggestion whose page said that it is not wanted.
    pub dismissed: Option<String>,
    pub catalogue: String,
    pub update: Option<Banner>,
    pub offer: Option<Offer>,
    pub build: Option<Build>,
    pub games: Vec<String>,
    /// Phone Twin keeps the layout as a real phone has it.
    pub mirrored: bool,
    /// The application Settings puts back on Home.
    pub restore: Option<String>,
    /// The tiles that were switched on and off in My Violet (edit.rs `WANTS`).
    pub wants: Option<String>,
    /// Every name given to an application, by its id.
    pub names: HashMap<String, String>,
    /// The page that says what is new in this system is to be shown once more.
    pub whats_new: bool,
    /// How long each part of it took.
    pub took: Vec<(&'static str, Duration)>,
}

/// Where it is read: the phone, or a test's own.
pub trait Phone {
    fn sys(&mut self, line: &str) -> String;
    fn file(&mut self, path: &str) -> Option<String>;
    fn layout(&mut self) -> Option<Kept>;
    fn update(&mut self) -> Option<Banner>;
    fn build(&mut self) -> Option<Build>;
}

/// The phone itself. `update`: the update Home would show now (main.rs `read_update_banner`).
pub struct Runtime<U: FnMut() -> Option<Banner>> {
    pub update: U,
}

impl<U: FnMut() -> Option<Banner>> Phone for Runtime<U> {
    fn sys(&mut self, line: &str) -> String {
        violet::sys(line)
    }
    fn file(&mut self, path: &str) -> Option<String> {
        #[cfg(test)]
        if let Some(all) = crate::phone::catalogue().filter(|_| path == "/apps/.home") {
            return Some(all);
        }
        std::fs::read_to_string(path).ok()
    }
    fn layout(&mut self) -> Option<Kept> {
        Layout::elsewhere()
    }
    fn update(&mut self) -> Option<Banner> {
        (self.update)()
    }
    fn build(&mut self) -> Option<Build> {
        violet::faceplate::building::read()
    }
}

/// The page of a suggestion writes here that it is not wanted.
pub const DISMISSED: &str = "/tmp/.faceplate-suggestion.dismiss";

/// Everything, read. Nothing is changed by it.
pub fn read(phone: &mut impl Phone) -> Found {
    let mut took = Vec::new();
    let mut last = Instant::now();
    let mut lap = |what: &'static str| {
        let now = Instant::now();
        took.push((what, now.duration_since(last)));
        last = now;
    };
    let get = |phone: &mut dyn FnMut(&str) -> String, key: &str| phone(&format!("get {key}")).trim().to_string();
    let look = get(&mut |l| phone.sys(l), "fp.rev").parse().unwrap_or(0);
    lap("look");
    let snappy = get(&mut |l| phone.sys(l), "home.spring") == "snappy";
    let edit = get(&mut |l| phone.sys(l), "home.edit") == "on";
    let restore = Some(get(&mut |l| phone.sys(l), "home.restore")).filter(|id| !matches!(id.as_str(), "" | "empty" | "-") && !id.starts_with("error"));
    let mirrored = get(&mut |l| phone.sys(l), "twin.layout_rev").parse::<u64>().is_ok();
    let whats_new = get(&mut |l| phone.sys(l), "ui.whatsnew") == "open";
    lap("requests");
    let layout = phone.layout();
    lap("layout");
    let dismissed = phone.file(DISMISSED);
    let wants = phone.file(edit::WANTS);
    lap("switches");
    let catalogue = phone.file("/apps/.home").unwrap_or_default();
    edit::invalidate_image_apps();
    lap("catalogue");
    let games = games::read_with(&mut |l| phone.sys(l));
    lap("games");
    let ids = ui::apps(&catalogue);
    let names = edit::names_given(ids.iter().map(|a| a.name.as_str()), &mut |l| phone.sys(l));
    lap("names");
    let update = phone.update();
    lap("update");
    let raw = phone.sys("get agent.offer");
    let offer = Offer::from_setting(&raw, |path| phone.file(path));
    lap("offer");
    let build = phone.build();
    lap("build");
    Found { look, snappy, edit, layout, dismissed, catalogue, update, offer, build, games, mirrored, restore, wants, names, whats_new, took }
}

impl Found {
    /// The names of the applications `tiles`, as Home keeps them.
    pub fn names_of(&self, tiles: &[ui::App]) -> HashMap<String, String> {
        tiles.iter().filter_map(|a| self.names.get(&a.name).map(|n| (a.name.clone(), n.clone()))).collect()
    }
}

/// What of `f` is not as Home `has` it, by name (for the log); mostly nothing.
pub fn differs(has: &Has, f: &Found) -> Vec<&'static str> {
    let installed = ui::apps(&f.catalogue);
    let mut layout = has.layout.clone();
    layout.games = f.games.clone();
    // (as Home keeps them: a build that ended in an application is that application; an offer of the
    // system that was kept a moment ago is none)
    let build = f.build.clone().filter(|b| b.stage != Stage::Installed);
    let offer = f.offer.as_ref().filter(|o| !crate::still_trying(o, crate::KEPT_NOW.lock().unwrap().as_deref()));
    [
        ("the look", has.look.is_some_and(|rev| rev != f.look)),
        ("the spring", f.snappy != has.snappy),
        ("edit mode", f.edit),
        ("the layout", f.layout.is_some()),
        ("a suggestion", f.dismissed.is_some()),
        ("the applications", installed != has.installed),
        ("the games", f.games != has.layout.games),
        ("an application put back", f.restore.is_some()),
        ("My Violet's switches", f.wants.is_some()),
        ("the tiles", layout.visible(&installed, has.visit) != has.tiles),
        ("the names", f.names_of(&has.tiles) != has.layout.names),
        ("the update", f.update != has.update),
        ("the offer", offer != has.offer.as_ref()),
        ("the build", build != has.build),
        ("the page of what is new", f.whats_new),
    ]
    .into_iter()
    .filter_map(|(what, differs)| differs.then_some(what))
    .collect()
}

/// An answer of the thread that looks.
pub struct Answer {
    /// Which question it answers, and when that was asked.
    no: u64,
    asked: Instant,
    pub found: Found,
    /// What of it Home has not; mostly nothing.
    new: Vec<&'static str>,
}

/// The thread that looks.
pub struct Looker {
    ask: mpsc::Sender<(u64, Instant, Has)>,
    said: mpsc::Receiver<Answer>,
}

impl Looker {
    pub fn start(update: impl FnMut() -> Option<Banner> + Send + 'static) -> Looker {
        let (ask, questions) = mpsc::channel::<(u64, Instant, Has)>();
        let (say, said) = mpsc::channel();
        let _ = std::thread::Builder::new().name("home-since".into()).spawn(move || {
            let mut phone = Runtime { update };
            while let Ok((no, asked, has)) = questions.recv() {
                let found = read(&mut phone);
                let new = differs(&has, &found);
                if say.send(Answer { no, asked, found, new }).is_err() {
                    break;
                }
            }
        });
        Looker { ask, said }
    }

    pub fn ask(&self, no: u64, asked: Instant, has: Has) {
        let _ = self.ask.send((no, asked, has));
    }

    pub fn said(&self) -> Option<Answer> {
        self.said.try_recv().ok()
    }
}

/// When Home looks for what changed, and when it takes that over.
#[derive(Default)]
pub struct CatchUp {
    /// It is to be asked for then.
    due: Option<Instant>,
    /// It was asked for: which question that was.
    asked: Option<u64>,
    /// Something is different.
    answer: Option<Answer>,
    /// Something happened to Home since it asked.
    disturbed: bool,
    no: u64,
    /// How long the main thread worked for it.
    mine: Duration,
}

impl CatchUp {
    /// Said with FOCUS_GAINED (runtime/open/moving.rs): a window is still on its way; it is there (x, y: the middle of the tile
    /// it went into, 0, 0 for none).
    pub const FLIES: u16 = 1;
    pub const LANDED: u16 = 2;
    /// It is there by then, whatever became of it.
    const LATEST: Duration = Duration::from_millis(700);

    /// Home is in front again, `code` said with it. `still`: it is seen as it is, with nothing over it
    /// that has to go. Whether that is all there is to do now.
    pub fn shown(&mut self, code: u16, still: bool, now: Instant) -> bool {
        if code == Self::LANDED {
            self.due = self.due.map(|at| at.min(now));
            return true;
        }
        self.gone();
        self.due = Some(if code == Self::FLIES { now + Self::LATEST } else { now });
        still
    }

    /// Something is in front of Home again. (What was found is found again.)
    pub fn gone(&mut self) {
        (self.due, self.asked, self.answer, self.mine) = (None, None, None, Duration::ZERO);
    }

    /// A window is still on its way over Home: nothing that can wait is done meanwhile.
    pub fn flies(&self, now: Instant) -> bool {
        self.due.is_some_and(|at| at > now)
    }

    /// An answer is awaited: the loop looks for it once a frame.
    pub fn waits(&self) -> bool {
        self.asked.is_some()
    }

    /// Home was touched, or told something: what it has may be newer now than what is found.
    pub fn disturbed(&mut self) {
        self.disturbed = true;
    }

    /// How long until there is something to do, for the loop's wait. `at_rest`: nothing on Home is
    /// touched or moves; until then there is nothing.
    pub fn due_in(&self, at_rest: bool, now: Instant) -> Option<Duration> {
        let at = if self.answer.is_some() { Some(now) } else { self.due };
        at.filter(|_| at_rest).map(|at| at.saturating_duration_since(now))
    }

    /// Whether to ask now, and the number of the question.
    pub fn ask(&mut self, at_rest: bool, now: Instant) -> Option<u64> {
        self.due.take_if(|at| at_rest && *at <= now)?;
        self.no += 1;
        self.disturbed = false;
        self.asked = Some(self.no);
        self.asked
    }

    /// The thread answered. The line for the log if nothing is new: that was all.
    pub fn answered(&mut self, a: Answer, now: Instant) -> Option<String> {
        self.asked.take_if(|no| *no == a.no)?;
        if a.new.is_empty() {
            return Some(self.line(&a, now));
        }
        self.answer = Some(a);
        None
    }

    /// Something is new: it is taken over now.
    pub fn take(&mut self, at_rest: bool, now: Instant) -> Option<Answer> {
        let a = self.answer.take_if(|_| at_rest)?;
        if self.disturbed {
            self.due = Some(now);
            return None;
        }
        Some(a)
    }

    /// The main thread worked `t` for it.
    pub fn worked(&mut self, t: Duration) {
        self.mine += t;
    }

    /// What the log says of `a` once Home has it.
    pub fn line(&self, a: &Answer, now: Instant) -> String {
        let what = if a.new.is_empty() { "nothing new".to_string() } else { a.new.join(", ") };
        let (part, t) = a.found.took.iter().max_by_key(|(_, t)| *t).copied().unwrap_or_default();
        format!("home: caught up in {} ms, {:.1} on the main thread: {what} (longest to read: {part}, {} ms)", now.saturating_duration_since(a.asked).as_millis(), self.mine.as_secs_f64() * 1000.0, t.as_millis())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn catalogue(ids: &[&str]) -> String {
        ids.iter().map(|id| format!("{id}\t{}\n", id.to_uppercase())).collect()
    }

    /// A phone in memory: its settings and files, and everything that was asked of it.
    #[derive(Default)]
    struct Fake {
        settings: HashMap<String, String>,
        files: HashMap<String, String>,
        layout: Option<Kept>,
        update: Option<Banner>,
        build: Option<Build>,
        asked: RefCell<Vec<String>>,
    }
    impl Phone for Fake {
        fn sys(&mut self, line: &str) -> String {
            self.asked.borrow_mut().push(line.to_string());
            if let Some(prefix) = line.strip_prefix("get-prefix ") {
                let mut all: Vec<_> = self.settings.iter().filter(|(k, _)| k.starts_with(prefix)).map(|(k, v)| format!("{k}={v}\n")).collect();
                all.sort();
                return if all.is_empty() { "empty".into() } else { all.concat() };
            }
            line.strip_prefix("get ").and_then(|k| self.settings.get(k)).cloned().unwrap_or("empty".into())
        }
        fn file(&mut self, path: &str) -> Option<String> {
            self.files.get(path).cloned()
        }
        fn layout(&mut self) -> Option<Kept> {
            self.layout.clone()
        }
        fn update(&mut self) -> Option<Banner> {
            self.update.clone()
        }
        fn build(&mut self) -> Option<Build> {
            self.build.clone()
        }
    }
    impl Fake {
        fn set(&mut self, key: &str, value: &str) {
            self.settings.insert(key.into(), value.into());
        }
    }

    const ON_IT: [&str; 4] = ["missions", "music", "notes", "settings"];

    /// A phone, and a Home that has caught up with it.
    fn caught_up() -> (Fake, Has) {
        let mut phone = Fake::default();
        phone.files.insert("/apps/.home".into(), catalogue(&ON_IT));
        phone.set("fp.rev", "7");
        phone.set("fp.names.notes", "My+Notes");
        phone.set("home.games", "-");
        let found = read(&mut phone);
        let installed = ui::apps(&found.catalogue);
        let mut layout = Layout::default();
        layout.games = found.games.clone();
        let tiles = layout.visible(&installed, 3);
        layout.names = found.names_of(&tiles);
        assert_eq!(layout.names.get("notes").map(String::as_str), Some("My Notes"));
        phone.asked.borrow_mut().clear();
        (phone, Has { layout, installed, tiles, visit: 3, update: None, offer: None, build: None, look: Some(7), snappy: false })
    }
    fn new(phone: &mut Fake, has: &Has) -> Vec<&'static str> {
        differs(has, &read(phone))
    }

    #[test]
    fn mostly_nothing_is_new_and_looking_changes_nothing() {
        let (mut phone, has) = caught_up();
        for _ in 0..3 {
            assert!(new(&mut phone, &has).is_empty());
        }
        // it only asks: a request of Settings or My Violet is there until Home has done it
        phone.set("home.edit", "on");
        phone.files.insert(edit::WANTS.into(), "- music\n".into());
        for _ in 0..2 {
            assert_eq!(new(&mut phone, &has), ["edit mode", "My Violet's switches"]);
        }
        assert!(phone.asked.borrow().iter().all(|l| l.starts_with("get ") || l.starts_with("get-prefix ")), "{:?}", phone.asked.borrow());
        assert!(phone.files.contains_key(edit::WANTS));
    }

    #[test]
    fn whatever_changed_meanwhile_is_found() {
        // (the order of the applications is the look's, and another test may wear one meanwhile)
        let _look = violet::faceplate::look::hold_worn();
        // an application installed, one deleted
        let (mut phone, has) = caught_up();
        phone.files.insert("/apps/.home".into(), catalogue(&["missions", "music", "notes", "settings", "tide"]));
        assert_eq!(new(&mut phone, &has), ["the applications", "the tiles"]);
        phone.files.insert("/apps/.home".into(), catalogue(&["missions", "notes", "settings"]));
        assert_eq!(new(&mut phone, &has), ["the applications", "the tiles"]);
        // a name given in My Violet, and taken back; one of an application Home does not show is no news
        let (mut phone, has) = caught_up();
        phone.set("fp.names.music", "Songs");
        assert_eq!(new(&mut phone, &has), ["the names"]);
        phone.set("fp.names.music", "-");
        phone.set("fp.names.gone", "Nobody");
        assert!(new(&mut phone, &has).is_empty());
        // a game put on Home in the Arcade
        let game = crate::games::GAMES[0].0;
        phone.set("home.games", game);
        assert!(new(&mut phone, &has).contains(&"the games"));
        // the layout written by Phone Twin, an application Settings puts back, a suggestion not wanted, what is new
        let (mut phone, has) = caught_up();
        phone.layout = Some(Kept::default());
        phone.set("home.restore", "music");
        phone.files.insert(DISMISSED.into(), "weather".into());
        phone.set("ui.whatsnew", "open");
        assert_eq!(new(&mut phone, &has), ["the layout", "a suggestion", "an application put back", "the page of what is new"]);
        // a build that began, went on, and ended in an application
        let (mut phone, mut has) = caught_up();
        let build = |stage| Some(Build { title: "Tide Table".into(), stage, share: None });
        phone.build = build(Stage::Building);
        assert_eq!(new(&mut phone, &has), ["the build"]);
        has.build = phone.build.clone();
        assert!(new(&mut phone, &has).is_empty());
        phone.build = build(Stage::Installed);
        assert_eq!(new(&mut phone, &has), ["the build"], "it is over: its tile goes");
        has.build = None;
        assert!(new(&mut phone, &has).is_empty(), "and nothing more comes of it");
        // an update
        phone.update = Some(Banner::Available(90));
        assert_eq!(new(&mut phone, &has), ["the update"]);
    }

    #[test]
    fn another_look_is_told_until_home_wears_it() {
        let (mut phone, mut has) = caught_up();
        phone.set("fp.rev", "8");
        assert_eq!(new(&mut phone, &has), ["the look"]);
        assert_eq!(new(&mut phone, &has), ["the look"], "Home was left before it put it on");
        // (put on by Home itself while it was behind, on CONFIG_CHANGED, it is no news either)
        has.look = Some(8);
        assert!(new(&mut phone, &has).is_empty());
        phone.set("home.spring", "snappy");
        assert_eq!(new(&mut phone, &has), ["the spring"]);
    }

    fn answer(no: u64, new: &[&'static str], asked: Instant) -> Answer {
        Answer { no, asked, found: read(&mut Fake::default()), new: new.to_vec() }
    }

    #[test]
    fn home_asks_once_the_window_is_there_and_no_finger_is_on_it() {
        let t = Instant::now();
        let ms = |n: u64| t + Duration::from_millis(n);
        let mut c = CatchUp::default();
        assert!(!c.flies(t) && !c.waits() && c.ask(true, t).is_none() && c.take(true, t).is_none(), "nothing is owed at the start");
        // a swipe home: the touches first; the window is there after a third of a second, then it is asked
        assert!(c.shown(CatchUp::FLIES, true, t) && c.flies(ms(100)));
        assert!(c.ask(true, ms(100)).is_none(), "not while it is on its way");
        assert!(c.shown(CatchUp::LANDED, true, ms(333)) && !c.flies(ms(333)));
        // (not under a finger, and the loop does not spin for it)
        assert!(c.ask(false, ms(334)).is_none() && c.due_in(false, ms(334)).is_none());
        assert_eq!(c.due_in(true, ms(400)), Some(Duration::ZERO));
        assert_eq!((c.ask(true, ms(400)), c.waits(), c.ask(true, ms(401))), (Some(1), true, None));
        // nothing new: a line for the log, and that was all, whatever a finger did meanwhile
        c.worked(Duration::from_micros(400));
        c.disturbed();
        let line = c.answered(answer(1, &[], ms(400)), ms(566)).unwrap();
        assert!(line.starts_with("home: caught up in 166 ms, 0.4 on the main thread: nothing new (longest to read: "), "{line}");
        assert!(!c.waits() && c.take(true, ms(567)).is_none() && c.due_in(true, ms(567)).is_none());
        // something is: taken over at once, and once
        assert!(c.shown(0, true, ms(1000)) && !c.flies(ms(1000)));
        assert_eq!(c.ask(true, ms(1000)), Some(2), "shown without a movement: at once");
        assert!(c.answered(answer(2, &["the names", "the build"], ms(1000)), ms(1200)).is_none() && !c.waits());
        assert_eq!(c.due_in(true, ms(1200)), Some(Duration::ZERO));
        let a = c.take(true, ms(1200)).unwrap();
        c.worked(Duration::from_millis(12));
        assert!(c.line(&a, ms(1212)).starts_with("home: caught up in 212 ms, 12.0 on the main thread: the names, the build ("));
        assert!(c.take(true, ms(1213)).is_none() && c.due_in(true, ms(1213)).is_none());
        // nobody says that the window landed (it was taken away): not for ever
        c.shown(CatchUp::FLIES, true, t);
        assert_eq!(c.due_in(true, ms(100)), Some(Duration::from_millis(600)));
        assert!(c.ask(true, ms(699)).is_none() && c.ask(true, ms(700)).is_some());
        // Home under search, in edit mode, with a sheet over it: that goes at once, and it is asked all the same
        assert!(!c.shown(CatchUp::FLIES, false, t) && c.flies(t));
        assert!(c.shown(CatchUp::LANDED, false, ms(333)), "a finger that opened search meanwhile keeps it");
        assert!(c.ask(true, ms(333)).is_some());
        assert!(!c.shown(0, false, ms(900)) && c.ask(true, ms(900)).is_some());
    }

    #[test]
    fn what_is_older_than_what_home_has_is_not_taken_over() {
        let t = Instant::now();
        let ms = |n: u64| t + Duration::from_millis(n);
        let mut c = CatchUp::default();
        c.shown(0, true, t);
        assert_eq!(c.ask(true, t), Some(1));
        // a finger comes down before the answer: that waits, and the loop does not spin for it
        c.disturbed();
        assert!(c.answered(answer(1, &["the names"], t), ms(200)).is_none());
        assert!(c.take(false, ms(200)).is_none() && c.due_in(false, ms(200)).is_none());
        // it lifts: what it did (a tile taken off, an application installed meanwhile) is newer than the answer
        assert!(c.take(true, ms(900)).is_none());
        assert_eq!(c.ask(true, ms(900)), Some(2), "asked anew");
        assert!(c.answered(answer(2, &["the names"], ms(900)), ms(1100)).is_none() && c.take(true, ms(1100)).is_some());
        // another application in front before the answer: it is nobody's, and the next one is awaited
        c.shown(0, true, ms(2000));
        assert_eq!(c.ask(true, ms(2000)), Some(3));
        c.gone();
        assert!(c.answered(answer(3, &["the names"], ms(2000)), ms(2200)).is_none() && c.take(true, ms(2200)).is_none());
        c.shown(0, true, ms(3000));
        assert_eq!(c.ask(true, ms(3000)), Some(4));
        assert!(c.answered(answer(3, &["the look"], ms(2000)), ms(3001)).is_none() && c.waits(), "an answer to an older question");
        assert!(c.answered(answer(4, &[], ms(3000)), ms(3100)).is_some());
        // Home itself still moves (a tile lands, a list coasts) and nobody touched it: the answer waits for that, and is good
        c.shown(0, true, ms(4000));
        assert_eq!(c.ask(true, ms(4000)), Some(5));
        assert!(c.answered(answer(5, &["the games"], ms(4000)), ms(4200)).is_none());
        assert!(c.take(false, ms(4201)).is_none() && c.take(true, ms(4600)).is_some());
    }
}
