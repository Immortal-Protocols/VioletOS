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
