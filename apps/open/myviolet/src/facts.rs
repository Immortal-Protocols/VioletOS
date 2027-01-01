//! What My Violet knows, and where it is from. Nothing on its pages is made up: what nobody measured is not shown.
//!
//!   diary                      what the phone was used for today, how the charge went, what became of its apps, how long somebody was
//!                              with Violet, since when a Mac is paired (runtime/open/diary.rs; it stays on the phone: this app has
//!                              no network)
//!   power, storage             the charge and how fast it goes, and how much room there is
//!   installed, /apps/.home     the apps somebody put here and how large each is, and what every app is called
//!   /tmp/.home-tiles           which apps have a tile on Home (and /tmp/.home-wants, what was switched here since)
//!   fp.mine.*                  which apps the App Store knows to be one's own, and what GitHub says of those that are there
//!   /tmp/.faceplate-mine.known what is here and in the store, whoever made it: since when, and what came out of it: number, day, downloads, what is new. The App
//!                              Store leaves it there (made.rs `known`); a copy stays here, for after a restart
//!   /data/myviolet/looks       of which versions there is a picture (looks.rs)
//!   agent.*, screen-access     what Violet does now, her Mac and her model, and whether she sees the screen without asking
//!
//! `Sources` is that as text; `Facts::of` reads it and works out the rest, without a phone: the tests run it.
use std::collections::{HashMap, HashSet};
use violet::agent::Json;
use violet::faceplate::building::{self, Build, Stage};
use violet::phone::{self, Charge, Room};
use violet::time;

/// What Home is to do about its tiles when it is seen again (home/src/edit.rs `wanted`).
pub const WANTS: &str = "/tmp/.home-wants";
/// What the App Store knows of the versions of one's own apps, and the copy that is kept of it: what lies in /tmp is gone after a restart.
const KNOWN: [&str; 2] = ["/tmp/.faceplate-mine.known", "/data/myviolet/known"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sources {
    pub diary: String,
    pub installed: String,
    pub home: String,
    pub tiles: String,
    /// What was switched here since and Home does when it is seen again: "+ music", "- music".
    pub wants: String,
    pub systems: String,
    pub power: String,
    pub storage: String,
    pub ui: String,
    pub isle: String,
    pub build: String,
    pub mac: String,
    pub model: String,
    pub screen: String,
    pub update: String,
    /// Names somebody gave to apps ("fp.names.ID=…"), and to the phone.
    pub names: String,
    /// The apps the App Store knows to be one's own, and the sign it has for each ("fp.mine.ID=arcade"); of one that is on GitHub how often
    /// it was fetched, its stars and its forks ("fp.mine.ID.out=1204|12|3"), and how often each of its last versions was, the oldest
    /// first ("fp.mine.ID.by=0.4:221,0.5:803").
    pub mine: String,
    /// What came out of those that are in the store: "app<TAB>ID<TAB>2026-12-22<TAB>Steer through red canyons" (what it is), "text<TAB>Fly low and fast …" (all that is said of it there), "late<TAB>20812<TAB>98 in the last 7 days"
    /// (downloads, true of that day), "is<TAB>1.2" of one that somebody else made (which version the phone has), and for each version, the newest first,
    /// "release<TAB>0.5<TAB>1798203720<TAB>803<TAB>1<TAB>The glider leans into its turns." (1: this phone can have it.)
    pub known: String,
    /// Of which versions of an app there is a picture (looks.rs).
    pub looks: HashMap<String, Vec<String>>,
    /// How much an app keeps in its files, of those that was asked for ("storage ID", hub.rs).
    pub keeps: HashMap<String, u64>,
    pub name: String,
    pub city: usize,
    pub all_day: bool,
}

impl Sources {
    /// All of it, as the phone has it now.
    pub fn read() -> Sources {
        let sys = violet::sys;
        let file = |path: &str| std::fs::read_to_string(path).unwrap_or_default();
        Sources {
            diary: violet::top::all("diary"),
            installed: violet::top::all("installed"),
            home: file("/apps/.home"),
            tiles: file("/tmp/.home-tiles"),
            wants: file(WANTS),
            systems: String::new(),
            storage: sys("storage"),
            names: violet::top::all("get-prefix fp.names."),
            mine: violet::top::all("get-prefix fp.mine."),
            known: known_now(KNOWN),
            name: sys("get fp.phoneName"),
            city: sys("get time.city").trim().parse().unwrap_or(0),
            all_day: matches!(sys("get time.24h").trim(), "1" | "on" | "true"),
            ..Sources::default()
        }
        .now()
    }
    /// The same with what changes from one second to the next looked at again.
    pub fn now(self) -> Sources {
        let sys = violet::sys;
        Sources { power: sys("power"), ui: sys("get agent.ui"), isle: sys("get agent.isle"), build: sys(&format!("get {}", building::KEY)), mac: sys("get agent.mac"), model: sys("get agent.model"), screen: sys("screen-access status"), update: sys("get ui.update"), ..self }
    }
}

/// What the App Store left last, or what was kept of that.
fn known_now([left, kept]: [&str; 2]) -> String {
    let had = std::fs::read_to_string(kept).unwrap_or_default();
    let Ok(new) = std::fs::read_to_string(left) else { return had };
    if new != had {
        if let Err(e) = std::path::Path::new(kept).parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(kept, &new)) {
            println!("myviolet: what is known of the versions is not kept: {e}");
        }
    }
    new
}

/// Who put an app on the phone, or changed it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hand {
    Violet,
    Store,
    Cable,
}
impl Hand {
    fn of(w: &str) -> Option<Hand> {
        Some(match w {
            "v" => Hand::Violet,
            "s" => Hand::Store,
            "c" => Hand::Cable,
            _ => return None,
        })
    }
    /// What somebody made comes from Violet, or from their own computer over the cable.
    fn own(self) -> bool {
        self != Hand::Store
    }
}

/// What became of an app: `+` it came, `*` it changed, `-` it went.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub at: i64,
    pub what: char,
    pub by: Hand,
    pub id: String,
}

/// An app somebody made or changed, or a change of the system.
#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    pub id: String,
    pub name: String,
    /// The marker's sign for it.
    pub sign: String,
    /// When it was made, and changed last (0: before anybody looked).
    pub first: i64,
    pub last: i64,
    pub versions: u16,
    /// Who put it here first; None: it was here before anybody looked.
    pub by: Option<Hand>,
    /// It is a change that came from the OS Store or from Violet, not an app.
    pub change: bool,
}

/// What GitHub says of an app: how often it was fetched, its stars and forks, and how often each of its last versions was, the oldest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Out {
    pub downloads: u64,
    pub stars: u64,
    pub forks: u64,
    by: Vec<(String, u64)>,
}

/// A version that came out: its number, when, how often it was fetched, and what is new in it, in its maker's words.
#[derive(Clone, Debug, Default, PartialEq)]
struct Release {
    number: String,
    at: i64,
    got: Option<u64>,
    /// The store can bring it onto this phone.
    fits: bool,
    news: String,
}

/// What the App Store knows of an app: since which day it is there, what it is in a line and in all its words, what came lately (as of a day), and what came out of it, the newest first.
#[derive(Clone, Debug, Default, PartialEq)]
struct Known {
    /// Somebody else made it: which version of it the phone has. (Of one's own the shared settings say it, `Facts::is`.)
    theirs: Option<String>,
    since: u32,
    line: String,
    text: String,
    late: (u32, String),
    releases: Vec<Release>,
    // No sample line means a legacy Store. A dash means the total is unknown.
    sample: Option<Option<u64>>,
}

/// How one comes from the version that is here to another one.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Way {
    /// It is the one that is here; or nobody can.
    #[default]
    None,
    /// The Mac has what Violet made: she takes it back to that.
    Violet,
    /// The App Store fetches it: its number there, and whether it came out after the one that is here.
    Store { number: String, newer: bool },
}

/// What a version is called of which nobody knows which it is.
pub const HERE: &str = "On this phone";

/// One version of an app, as far as anybody knows it. (The owner, 26 December: "I care about the version and the data".)
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Version {
    /// "Version 5", "Version 2.0.0"; no two versions of an app have the same.
    pub name: String,
    /// When it came here, or came out; 0: nobody knows.
    pub at: i64,
    pub news: String,
    pub got: Option<u64>,
    pub here: bool,
    pub way: Way,
    /// The word its picture is kept under, if there can be one.
    pub look: Option<String>,
}

/// An app and how much of something is its own: the seconds it was in front today, or the bytes it takes.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub id: String,
    pub name: String,
    pub sign: String,
    pub much: u64,
}

/// What Violet does.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Does {
    /// No Mac is paired.
    #[default]
    NoMac,
    Idle,
    Listens,
    Thinks,
    Speaks,
    Makes(Build),
}

/// The Mac.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Mac {
    pub paired: bool,
    pub name: String,
    /// They talk to each other now.
    pub here: bool,
    /// Since when it is paired; None: nobody knows.
    pub since: Option<i64>,
    pub model: String,
    /// Violet sees the screen whenever she wants to, or asks each time; None: the phone does not say.
    pub sees: Option<bool>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    /// The phone's own day and the seconds since 1970; 0: nobody has set the clock since it started.
    pub today: u32,
    pub unix: i64,
    pub city: usize,
    pub all_day: bool,
    pub does: Does,
    pub mac: Mac,
    pub made: Vec<Thing>,
    pub changed: Vec<Thing>,
    /// The apps that are as the App Store brought them.
    pub others: Vec<Thing>,
    /// Since when the system runs that is on the phone now: the last step of Time Machine (0: nobody knows).
    pub system: i64,
    pub charge: Charge,
    /// So many percent of it went since this morning; None: nobody looked then.
    pub went: Option<u32>,
    pub room: Option<Room>,
    /// The apps in front today, the one used most first; and those somebody put here, the largest first.
    pub used: Vec<Part>,
    pub sizes: Vec<Part>,
    /// What else was put here for the apps, such as Python: its name and how much it takes.
    pub packages: Vec<(String, u64)>,
    /// The day each was in front last.
    seen: HashMap<String, u32>,
    out: HashMap<String, Out>,
    known: HashMap<String, Known>,
    looks: HashMap<String, Vec<String>>,
    keeps: HashMap<String, u64>,
    /// Which release of one's own apps the phone has: its number, or "2.0.0+" for a build that came after that one.
    is: HashMap<String, String>,
    /// What Violet did in the last seven days: apps made, changed, and the time spent with her (seconds).
    pub with_her: (usize, usize, u32),
    pub events: Vec<Event>,
    /// The apps that have a tile on Home.
    pub on_home: HashSet<String>,
    pub installed: HashSet<String>,
    pub software: String,
    /// What the phone is called; empty: nobody gave it a name.
    pub name: String,
    /// What the apps are called: by themselves, and by whoever has the phone.
    own: HashMap<String, String>,
    given: HashMap<String, String>,
}

/// The name of an app by its id where nobody has said another ("tide-table": "Tide Table").
fn told(id: &str) -> String {
    id.split(['-', '_']).filter(|w| !w.is_empty()).map(|w| w[..1].to_uppercase() + &w[1..]).collect::<Vec<_>>().join(" ")
}

/// What the App Store said of one's own apps, by the end of the key it stands under.
fn said_of(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.lines().filter_map(|l| l.trim().strip_prefix("fp.mine.")?.split_once('=')).map(|(key, value)| (key, value.trim())).filter(|(_, value)| !matches!(*value, "" | "-"))
}
/// Which they are, and what kind of app. (No app has a point in its name.)
fn mine(text: &str) -> impl Iterator<Item = (&str, &str)> {
    said_of(text).filter(|(key, _)| !key.contains('.'))
}
/// What GitHub says of those that are there.
fn out(text: &str) -> HashMap<String, Out> {
    let mut all: HashMap<String, Out> = HashMap::new();
    for (key, value) in said_of(text) {
        if let Some(id) = key.strip_suffix(".out") {
            let mut n = value.split('|').map(str::parse::<u64>);
            let (Some(Ok(downloads)), Some(Ok(stars)), Some(Ok(forks))) = (n.next(), n.next(), n.next()) else { continue };
            let of = all.entry(id.into()).or_default();
            (of.downloads, of.stars, of.forks) = (downloads, stars, forks);
        }
    }
    // (versions of one of which nothing else is known say nothing)
    for (id, value) in said_of(text).filter_map(|(key, value)| Some((key.strip_suffix(".by")?, value))) {
        if let Some(of) = all.get_mut(id) {
            of.by = value.split(',').filter_map(|v| v.rsplit_once(':')).filter_map(|(v, n)| Some((v.to_string(), n.parse().ok()?))).collect();
        }
    }
    all
}

/// What the App Store knows of what came out of one's own apps (`Sources::known`).
fn known(text: &str) -> HashMap<String, Known> {
    let mut all: HashMap<String, Known> = HashMap::new();
    let mut of = String::new();
    for line in text.lines() {
        match line.split('\t').collect::<Vec<_>>().as_slice() {
            ["app", id, since, line @ ..] => {
                let mut day = since.split('-').map(str::parse::<u32>);
                let day = match (day.next(), day.next(), day.next()) {
                    (Some(Ok(y)), Some(Ok(m @ 1..=12)), Some(Ok(d @ 1..=31))) => time::days_from_civil(i64::from(y), m, d).max(0) as u32,
                    _ => 0,
                };
                of = id.to_string();
                all.insert(of.clone(), Known { since: day, line: line.join(" ").trim().into(), ..Known::default() });
            }
            ["is", is] => {
                if let Some(a) = all.get_mut(&of) {
                    a.theirs = Some(is.trim().into());
                }
            }
            ["text", words @ ..] => {
                if let Some(a) = all.get_mut(&of) {
                    a.text = words.join(" ").trim().into();
                }
            }
            ["late", day, words] => {
                if let (Some(a), Ok(day)) = (all.get_mut(&of), day.parse()) {
                    a.late = (day, words.to_string());
                }
            }
            ["sample", total] => {
                if let Some(a) = all.get_mut(&of) {
                    a.sample = Some(total.parse().ok());
                }
            }
            ["release", number, at, got, fits, news @ ..] if !number.is_empty() => {
                let got = if *got == "-" { Ok(None) } else { got.parse().map(Some) };
                if let (Some(a), Ok(at), Ok(got)) = (all.get_mut(&of), at.parse(), got) {
                    // (a version goes by its number: two of one number would be one. And the wish for one has to fit a shared setting, which has 64 letters)
                    if !a.releases.iter().any(|r| r.number == *number) {
                        a.releases.push(Release { number: number.to_string(), at, got, fits: *fits == "1" && number.len() < 40, news: news.join(" ").trim().into() });
                    }
                }
            }
            _ => {}
        }
    }
    all
}

/// A system that ran here, and what was put into it: its place in the store, the version of it, its name and its sign.
struct Ran {
    at: i64,
    changes: Vec<(String, String, String, String)>,
}
fn systems(text: &str) -> Vec<Ran> {
    let word = |j: &Json, k: &str| j.get(k).and_then(Json::as_str).unwrap_or("").to_string();
    text.lines()
        .filter_map(|line| {
            let j = Json::parse(line)?;
            let changes = j.get("changes").and_then(Json::as_array).unwrap_or(&[]).iter().map(|c| (word(c, "repo"), word(c, "commit"), word(c, "name"), word(c, "sign"))).filter(|c| !c.2.is_empty()).collect();
            Some(Ran { at: j.get("at").and_then(Json::as_f64).unwrap_or(0.0) as i64, changes })
        })
        .collect()
}

/// The morning begins at five: this half hour of the day.
const MORNING: usize = 10;
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
/// The 1st of January 1970 was a Thursday.
fn weekday(day: u32) -> &'static str {
    DAYS[(day as usize + 3) % 7]
}

impl Facts {
    pub fn of(s: &Sources) -> Facts {
        let mut f = Facts { city: s.city, all_day: s.all_day, name: decode(&phone::plain(&s.name)), charge: Charge::parse(&s.power), room: Room::parse(&s.storage), software: software(&s.update, option_env!("VIOLET_SYSTEM_VERSION")), ..Facts::default() };
        for (id, title) in s.home.lines().filter_map(|l| l.split_once('\t')) {
            f.own.insert(id.into(), title.trim().into());
        }
        let mut sizes = Vec::new();
        for line in s.installed.lines() {
            let mut w = line.split('\t');
            let (Some(id), Some(size), title, rest) = (w.next(), w.next(), w.next().unwrap_or(""), w.next()) else { continue };
            if rest == Some("package") && !id.starts_with('.') {
                f.packages.push((if title.is_empty() { told(id) } else { title.into() }, size.parse().unwrap_or(0)));
            }
            if id.starts_with('.') || rest == Some("package") {
                continue;
            }
            f.installed.insert(id.into());
            sizes.push((id, size.parse().unwrap_or(0)));
            if !title.is_empty() {
                f.own.insert(id.into(), title.into());
            }
        }
        for (id, name) in s.names.lines().filter_map(|l| l.trim().strip_prefix("fp.names.")?.split_once('=')) {
            if !matches!(name.trim(), "" | "-") {
                f.given.insert(id.into(), decode(name.trim()));
            }
        }
        f.sizes = f.parts(&sizes);
        f.on_home = s.tiles.lines().filter_map(|l| l.split(' ').next()?.strip_prefix("/apps/")).map(String::from).collect();
        for (on, id) in s.wants.lines().filter_map(|l| l.split_once(' ')) {
            if on == "+" { f.on_home.insert(id.into()) } else { f.on_home.remove(id) };
        }
        f.diary(&s.diary);
        f.out = out(&s.mine);
        f.known = known(&s.known);
        f.looks = s.looks.clone();
        f.keeps = s.keeps.clone();
        f.is = said_of(&s.mine).filter_map(|(key, is)| Some((key.strip_suffix(".is")?.into(), is.into()))).collect();
        f.whose(&s.mine);
        f.violet(s);
        f.changes(&systems(&s.systems));
        f
    }

    /// What an app is called, by the name somebody gave it, its own, or its id.
    pub fn title(&self, id: &str) -> String {
        self.given.get(id).cloned().unwrap_or_else(|| self.own_title(id))
    }
    /// The same without the name somebody gave it.
    pub fn own_title(&self, id: &str) -> String {
        // (some of the phone's own are called by another name than in its image, as on Home)
        violet::phone::own_name(id).map(String::from).or_else(|| self.own.get(id).cloned()).unwrap_or_else(|| told(id))
    }

    /// The apps the App Store says are one's own. The diary knows only what came since it is kept: what was here before has no day and one
    /// version. And one's own that came back from the store is one's own all the same.
    fn whose(&mut self, text: &str) {
        for (id, _) in mine(text) {
            if !self.installed.contains(id) || self.made.iter().chain(&self.changed).any(|t| t.id == id) {
                continue;
            }
            let known = self.others.iter().position(|t| t.id == id).map(|at| self.others.remove(at));
            self.made.push(known.unwrap_or_else(|| Thing { id: id.into(), name: self.title(id), sign: self.sign(id), first: 0, last: 0, versions: 1, by: None, change: false }));
        }
        // (the one something was done with last is the first; those of one day as they changed)
        let mut made = std::mem::take(&mut self.made);
        made.sort_by_key(|t| (std::cmp::Reverse((self.there(t), t.last)), t.name.to_lowercase()));
        self.made = made;
    }

    /// Its sign: the one it has everywhere.
    pub fn sign(&self, id: &str) -> String {
        violet::shop::parts::of_app(id, &self.title(id))
    }

    /// Apps by how much of something is theirs, the most first.
    fn parts(&self, all: &[(&str, u64)]) -> Vec<Part> {
        let mut parts: Vec<Part> = all.iter().map(|(id, much)| Part { id: id.to_string(), name: self.title(id), sign: self.sign(id), much: *much }).collect();
        parts.sort_by_key(|p| std::cmp::Reverse(p.much));
        parts
    }
    /// All the seconds an app was in front today.
    pub fn all_used(&self) -> u64 {
        self.used.iter().map(|p| p.much).sum()
    }

    /// How many percent of the charge went since the morning began. `seen`: the last look in each half hour of today. What a cable brought
    /// in between is not taken off.
    fn went(&self, seen: &str) -> Option<u32> {
        let (percent, now) = (self.charge.percent?, self.local(self.unix)?);
        let this = now.hour as usize * 2 + usize::from(now.minute >= 30);
        // (what it was as the morning began is the last look before that)
        let mut looks = seen.split(',').take(this).skip(MORNING - 1).filter_map(|p| p.parse::<u8>().ok()).chain([percent]);
        let (mut was, mut went) = (looks.next()?, None);
        for p in looks {
            went = Some(went.unwrap_or(0) + u32::from(was.saturating_sub(p)));
            was = p;
        }
        went
    }

    fn diary(&mut self, text: &str) {
        let n = |w: Option<&str>| w.and_then(|w| w.parse::<i64>().ok());
        let mut apps: Vec<(String, Hand, Hand, u16, i64, i64)> = Vec::new();
        let (mut week, mut used) = (0, Vec::new());
        for line in text.lines() {
            let mut w = line.split(' ');
            match w.next().unwrap_or("") {
                "today" => (self.today, self.unix) = (n(w.next()).unwrap_or(0) as u32, n(w.next()).unwrap_or(0)),
                "d" => {
                    let Some(day) = n(w.next()) else { continue };
                    for (id, seconds) in w.filter_map(|u| u.split_once(':')).filter_map(|(id, s)| Some((id, s.parse::<u32>().ok()?))) {
                        if id == "agent" && (day as u32) + 7 > self.today {
                            week += seconds;
                        }
                        if seconds >= 60 {
                            let last = self.seen.entry(id.into()).or_default();
                            *last = (*last).max(day as u32);
                        }
                        if day as u32 == self.today {
                            used.push((id, seconds.into()));
                        }
                    }
                }
                "c" => {
                    if n(w.next()) == Some(self.today.into()) {
                        self.went = self.went(w.next().unwrap_or(""));
                    }
                }
                "a" => {
                    if let (Some(id), Some(a), Some(b), Some(v), Some(first), Some(last)) = (w.next(), w.next().and_then(Hand::of), w.next().and_then(Hand::of), n(w.next()), n(w.next()), n(w.next())) {
                        apps.push((id.into(), a, b, v as u16, first, last));
                    }
                }
                "e" => {
                    if let (Some(at), Some(what), Some(by), Some(id)) = (n(w.next()), w.next().and_then(|c| c.chars().next()), w.next().and_then(Hand::of), w.next()) {
                        self.events.push(Event { at, what, by, id: id.into() });
                    }
                }
                "m" => (self.mac.paired, self.mac.since) = (true, n(w.next()).filter(|t| *t > 0)),
                _ => {}
            }
        }
        self.used = self.parts(&used);
        for (id, first_by, by, versions, first, last) in apps {
            // (one that is being deleted, and may come back, is not here)
            if !self.installed.contains(&id) {
                continue;
            }
            // (what Violet makes is tried first, and where the phone it is tried on is this one, that comes over the cable: hers it is all the same)
            let made = if first_by == Hand::Cable && by == Hand::Violet { by } else { first_by };
            let thing = Thing { name: self.title(&id), sign: self.sign(&id), id, first, last, versions, by: Some(made), change: false };
            if first_by.own() {
                self.made.push(thing);
            } else if by.own() {
                self.changed.push(thing);
            } else {
                self.others.push(thing);
            }
        }
        self.made.sort_by_key(|t| std::cmp::Reverse(t.last));
        let since = i64::from(self.today.saturating_sub(6)) * 86_400;
        let hers = |what: char| self.events.iter().filter(|e| e.what == what && e.by == Hand::Violet && self.day_of(e.at) as i64 * 86_400 >= since).count();
        self.with_her = (hers('+'), hers('*'), week);
    }

    fn violet(&mut self, s: &Sources) {
        let mut ui = s.ui.trim().split('|');
        // (the agent says it at once, the diary within a second)
        match ui.next() {
            Some("1") => self.mac.paired = true,
            Some("0") => self.mac.paired = false,
            _ => {}
        }
        let (name, here) = phone::mac(&s.mac);
        let sees = violet::fields(&s.screen).get("on").map(|on| on == "1");
        self.mac = Mac { name, here, model: phone::plain(&s.model), sees, ..std::mem::take(&mut self.mac) };
        self.does = match (self.mac.paired, Build::parse(&s.build).filter(|b| b.stage != Stage::Installed)) {
            (false, _) => Does::NoMac,
            (_, Some(build)) => Does::Makes(build),
            _ if s.isle.trim().split('|').nth(2) == Some("1") => Does::Thinks,
            _ => match ui.next() {
                Some("speaking") => Does::Speaks,
                Some("listening" | "connecting") => Does::Listens,
                _ => Does::Idle,
            },
        };
    }

    /// What was put into the system.
    fn changes(&mut self, ran: &[Ran]) {
        let Some(now) = ran.last() else { return };
        self.system = now.at;
        for c in &now.changes {
            // since the first system in a row that has it, in versions as many as were different
            let row = ran.iter().rev().take_while(|r| r.changes.iter().any(|x| x.0 == c.0));
            let mut commits: Vec<(&str, i64)> = Vec::new();
            for r in row {
                let x = r.changes.iter().find(|x| x.0 == c.0).map_or("", |x| x.1.as_str());
                match commits.last_mut() {
                    Some(last) if last.0 == x => last.1 = r.at,
                    _ => commits.push((x, r.at)),
                }
            }
            let (last, first) = (commits.first().map_or(0, |c| c.1), commits.last().map_or(0, |c| c.1));
            self.changed.push(Thing { id: c.0.clone(), name: c.2.clone(), sign: if violet::shop::parts::has_sign(&c.3) { c.3.clone() } else { "system".into() }, first, last, versions: commits.len() as u16, by: None, change: true });
        }
        self.changed.sort_by_key(|t| std::cmp::Reverse(t.last));
    }

    // ------------------------------------------------------------ how a time is said

    fn local(&self, at: i64) -> Option<time::Local<'static>> {
        time::local(time::zone(self.city), at)
    }
    /// The phone's own day a time is in.
    pub fn day_of(&self, at: i64) -> u32 {
        self.local(at).map_or(0, |l| time::days_from_civil(l.year, l.month, l.day).max(0) as u32)
    }
    /// "13:05", or "1:05 pm" on a phone that counts to twelve.
    pub fn clock(&self, at: i64) -> String {
        self.local(at).map_or_else(String::new, |l| {
            if self.all_day { format!("{}:{:02}", l.hour, l.minute) } else { format!("{}:{:02} {}", (l.hour + 11) % 12 + 1, l.minute, if l.hour < 12 { "am" } else { "pm" }) }
        })
    }
    /// "Today", "Yesterday", "Monday" within a week, "12 December" before; empty when nobody knows.
    pub fn when(&self, at: i64) -> String {
        if at > 0 { self.day(self.day_of(at)) } else { String::new() }
    }
    /// The same of a day.
    pub fn day(&self, day: u32) -> String {
        match self.today.checked_sub(day) {
            _ if day == 0 => String::new(),
            Some(0) => "Today".into(),
            Some(1) => "Yesterday".into(),
            Some(2..=6) => weekday(day).into(),
            _ => {
                let (_, month, d) = time::civil(day.into());
                format!("{d} {}", MONTHS[(month as usize + 11) % 12])
            }
        }
    }
    /// "Today, 13:05"; empty when nobody knows.
    pub fn since(&self, at: i64) -> String {
        if at > 0 { format!("{}, {}", self.when(at), self.clock(at)) } else { String::new() }
    }

    /// The day an app was in front last, for a minute at least; 0: not in the last two weeks.
    fn opened(&self, id: &str) -> u32 {
        self.seen.get(id).copied().unwrap_or(0)
    }
    /// The day something was done with an app last: somebody had it open, or it changed; 0: nobody knows.
    pub fn there(&self, thing: &Thing) -> u32 {
        self.opened(&thing.id).max(if thing.last > 0 { self.day_of(thing.last) } else { 0 })
    }
    /// What GitHub says of it.
    pub fn out(&self, id: &str) -> Option<&Out> {
        self.out.get(id)
    }
    pub fn size(&self, id: &str) -> Option<u64> {
        self.sizes.iter().find(|p| p.id == id).map(|p| p.much)
    }
    /// How much it keeps in its files; None: the phone has not said.
    pub fn keeps(&self, id: &str) -> Option<u64> {
        self.keeps.get(id).copied()
    }
    pub fn keeps_now(&mut self, id: &str, bytes: u64) {
        self.keeps.insert(id.into(), bytes);
    }
    /// What it is, in the words the App Store has for it; empty: nobody has said.
    pub fn what(&self, id: &str) -> &str {
        self.known.get(id).map_or("", |k| k.line.as_str())
    }
    /// All that is said of it there.
    pub fn text(&self, id: &str) -> &str {
        self.known.get(id).map_or("", |k| k.text.as_str())
    }
    /// How often it was fetched lately, if the App Store has counted today.
    pub fn lately(&self, id: &str) -> Option<&str> {
        self.known.get(id).filter(|k| self.today > 0 && k.late.0 == self.today).map(|k| k.late.1.as_str())
    }

    /// What became of an app; None: it was here before anybody looked.
    pub fn thing(&self, id: &str) -> Option<&Thing> {
        self.made.iter().chain(&self.changed).chain(&self.others).find(|t| t.id == id && !t.change)
    }
    /// The versions of an app, the newest first. Of one that is in the store they are what came out, by the numbers those have there, and which
    /// of them is here; of any other what came onto this phone, counted. (Of a long row of those the phone knows the last ones.)
    pub fn versions(&self, thing: &Thing) -> Vec<Version> {
        let mut all = self.came_out(thing);
        if all.is_empty() {
            all = self.came_here(thing);
        }
        let has = |word: &String| self.looks.get(&thing.id).is_some_and(|l| l.contains(word));
        for v in all.iter_mut().filter(|v| !v.here) {
            v.look = v.look.take().filter(has);
        }
        all
    }
    /// Which of the versions in the store the phone has: its number, and whether what is here came after it.
    fn is(&self, id: &str) -> Option<(&str, bool)> {
        let is = self.is.get(id).or_else(|| self.known.get(id)?.theirs.as_ref()).filter(|is| !is.is_empty())?;
        Some((is.trim_end_matches('+'), is.ends_with('+')))
    }
    /// It is in the App Store.
    fn is_out(&self, id: &str) -> bool {
        self.out.contains_key(id) || self.known.get(id).is_some_and(|k| k.theirs.is_some() || k.sample.is_some())
    }
    /// How often it was fetched, all its versions together; None: nobody has counted.
    pub fn downloads(&self, id: &str) -> Option<u64> {
        if let Some(sample) = self.known.get(id).and_then(|k| k.sample) { return sample; }
        let counted = || self.known.get(id).filter(|k| k.theirs.is_some() && !k.releases.is_empty())
            .and_then(|k| k.releases.iter().try_fold(0u64, |n, r| n.checked_add(r.got?)));
        self.out(id).map(|o| o.downloads).or_else(counted)
    }
    fn came_out(&self, thing: &Thing) -> Vec<Version> {
        // (what is not in the store any more has come out of nothing)
        if !self.is_out(&thing.id) {
            return Vec::new();
        }
        // (as long as the store has not left more, how often each was fetched is all that is known)
        let releases = match self.known.get(&thing.id) {
            Some(k) if !k.releases.is_empty() => k.releases.clone(),
            _ => self.out(&thing.id).map_or(&[][..], |o| &o.by).iter().rev().map(|(number, got)| Release { number: number.clone(), got: Some(*got), ..Release::default() }).collect(),
        };
        let is = self.is(&thing.id);
        let here = releases.iter().position(|r| is == Some((&r.number, false)));
        // (one alone, and nobody knows of another build: that is it)
        let here = here.or((releases.len() == 1 && is.is_none()).then_some(0));
        // (a build that is none of these came after the last of them, or before it: then the last one is an update)
        let after = |n: usize| here.map_or(n == 0 && is.is_none_or(|i| !i.1), |h| n < h);
        let mut all: Vec<Version> = releases
            .iter()
            .enumerate()
            .map(|(n, r)| Version {
                name: format!("Version {}", r.number),
                at: r.at,
                news: r.news.clone(),
                got: r.got,
                here: here == Some(n),
                way: if here == Some(n) || !r.fits { Way::None } else { Way::Store { number: r.number.clone(), newer: after(n) } },
                look: self.look_of(thing, &releases, n, here),
            })
            .collect();
        if here.is_none() && !all.is_empty() {
            let name = match is {
                Some((number, true)) => format!("Newer than {number}"),
                Some((number, false)) => format!("Version {number}"),
                None => HERE.into(),
            };
            all.insert(0, Version { name, at: thing.last, here: true, look: Some(self.word(thing)), ..Version::default() });
        }
        all
    }
    /// Under which word there may be a picture of release `n`: its own number; or it was made here, and what was here as it came out is that.
    fn look_of(&self, thing: &Thing, releases: &[Release], n: usize, here: Option<usize>) -> Option<String> {
        let r = &releases[n];
        if here == Some(n) {
            return Some(self.word(thing));
        }
        let looks = self.looks.get(&thing.id)?;
        let own = safe(&r.number).filter(|w| looks.contains(w));
        let before = releases.get(n + 1).map_or(0, |b| b.at);
        // (it is published a while after it was made; an hour for two clocks that do not agree)
        let made = || looks.iter().filter_map(|w| w.strip_prefix('t')?.parse::<i64>().ok()).filter(|t| (before + 1..=r.at + 3600).contains(t)).max().map(|t| format!("t{t}"));
        own.or_else(made)
    }
    /// What the version that is here goes by: its number in the store, or since when it is here. (Where its picture was kept before anybody
    /// knew the number, it stays with that.)
    fn word(&self, thing: &Thing) -> String {
        let (since, number) = (format!("t{}", thing.last), self.is(&thing.id).filter(|is| !is.1).and_then(|is| safe(is.0)));
        let has = |word: &String| self.looks.get(&thing.id).is_some_and(|l| l.contains(word));
        number.filter(|n| has(n) || !has(&since)).unwrap_or(since)
    }
    fn came_here(&self, thing: &Thing) -> Vec<Version> {
        let mut at: Vec<&Event> = self.events.iter().filter(|e| e.id == thing.id && e.what != '-').collect();
        // (what it was before it was deleted and made anew is not this one's)
        let from = at.iter().rposition(|e| e.what == '+').unwrap_or(0);
        at.drain(..from);
        let n = (thing.versions as usize).max(at.len());
        let word = |no: usize| format!("Version {}", no.max(1));
        // (one that was here before anybody looked need not be the first there was)
        let here = Version { name: if n <= 1 && thing.last == 0 { HERE.into() } else { word(n) }, at: thing.last, here: true, look: Some(self.word(thing)), ..Version::default() };
        // (what is in the store alone Violet has not made; and without her Mac she takes nothing back)
        let hers = self.mac.paired && self.made.iter().chain(&self.changed).any(|t| t.id == thing.id);
        let before = at.iter().rev().enumerate().skip(1).map(|(k, e)| Version {
            name: word(n.saturating_sub(k)),
            at: e.at,
            way: if hers { Way::Violet } else { Way::None },
            look: Some(format!("t{}", e.at)),
            ..Version::default()
        });
        std::iter::once(here).chain(before).collect()
    }
    /// Which version of an app was here at a time, by its word.
    pub fn was(&self, id: &str, at: i64) -> Option<String> {
        let all = self.versions(self.thing(id)?);
        let here = all.iter().find(|v| v.here)?;
        if here.at <= at {
            return here.look.clone();
        }
        self.events.iter().filter(|e| e.id == id && e.what != '-' && e.at <= at).map(|e| format!("t{}", e.at)).next_back()
    }
    /// Since when an app is in the store: "Since 22 December"; empty: it is there, and nobody knows since when. None: it is not there.
    pub fn in_store(&self, id: &str) -> Option<String> {
        let since = self.known.get(id).map_or(0, |k| k.since);
        self.is_out(id).then(|| if since > 0 { format!("Since {}", lower(&self.day(since))) } else { String::new() })
    }
}

/// A number as a part of a file's name.
fn safe(number: &str) -> Option<String> {
    (!number.is_empty() && number.len() < 40 && number.starts_with(|c: char| c.is_ascii_digit()) && number.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))).then(|| number.into())
}

/// "Today" in the middle of a line.
pub fn lower(when: &str) -> String {
    match when {
        "Today" | "Yesterday" => when.to_lowercase(),
        _ => when.into(),
    }
}

/// "1 app", "4 apps"; none is said as that.
pub fn count(n: usize, one: &str) -> String {
    match n {
        0 => "None".into(),
        1 => format!("1 {one}"),
        n => format!("{n} {one}s"),
    }
}

/// "1,204".
pub fn many(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (k, c) in digits.chars().enumerate() {
        if k > 0 && (digits.len() - k) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// "42 min", "1 h 12 min".
pub fn span(seconds: u64) -> String {
    match seconds / 60 {
        m @ 0..=59 => format!("{m} min"),
        m if m % 60 == 0 => format!("{} h", m / 60),
        m => format!("{} h {} min", m / 60, m % 60),
    }
}
/// The same as a figure, whole hours from one on: "42 min", "2 h".
pub fn about(seconds: u64) -> String {
    if seconds >= 3600 { format!("{} h", (seconds + 1800) / 3600) } else { span(seconds) }
}

/// What Home or Settings is doing about an update ("dl|31|40"), else which system this is.
fn software(setting: &str, runs: Option<&str>) -> String {
    let mut w = setting.trim().split('|');
    let (what, version, share) = (w.next().unwrap_or(""), w.next().unwrap_or(""), w.next().and_then(|p| p.parse::<u8>().ok()).unwrap_or(0).min(100));
    match what {
        "dl" | "start" => format!("Downloading {share}%"),
        "ver" => "Checking".into(),
        "ready" => "Restart to install".into(),
        "avail" if !version.is_empty() => format!("Violet {version} is ready"),
        _ => runs.filter(|r| !r.trim().is_empty()).map_or_else(String::new, |r| format!("Violet {}", r.trim())),
    }
}

/// A name as one word of a setting, and back (as Home writes the names of apps).
pub fn encode(name: &str) -> String {
    name.replace('%', "%25").replace('+', "%2B").replace(' ', "+")
}
pub fn decode(word: &str) -> String {
    word.replace('+', " ").replace("%2B", "+").replace("%25", "%")
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Friday, 25 December 2026, 14:02 in Berlin.
    pub const NOW: i64 = 1_798_203_720;
    const DAY: i64 = 86_400;

    /// A phone in the middle of a week: not one anybody has, but every line is written as the phone writes it.
    pub fn sources() -> Sources {
        let t = |days: i64, hours: i64, minutes: i64| NOW - 14 * 3600 - 2 * 60 - days * DAY + hours * 3600 + minutes * 60;
        let today = 20_812;
        let mut diary = format!("today {today} {NOW}\n");
        diary += &format!("d {} agent:3900 music:2400\nd {today} moonlander:2520 agent:1200 music:1860 bitchat:1080 notes:540 camera:42\n", today - 2);
        diary += &format!("c {} 80,79\nc {today} 43,68,90,100,100,,,100,100,100,100,100,100,100,100,100,98,96,93,90,89,88,85,82,76,70,66,64,62\n", today - 1);
        diary += &format!("a moonlander v v 12 {} {}\na violetcity v v 7 {} {}\na scorekeeper c c 3 {} {}\na hypernova s v 2 {} {}\na lake s s 1 {} {}\n", t(6, 9, 0), t(4, 20, 14), t(16, 9, 0), t(0, 13, 5), t(24, 10, 0), t(23, 18, 30), t(9, 9, 0), t(3, 19, 2), t(2, 8, 0), t(2, 8, 0));
        for (at, line) in [(t(24, 10, 0), "+ c scorekeeper"), (t(24, 12, 0), "* c scorekeeper"), (t(23, 18, 30), "* c scorekeeper"), (t(6, 9, 0), "+ v moonlander"), (t(6, 19, 20), "* v moonlander"), (t(4, 8, 40), "* v moonlander"), (t(4, 20, 14), "* v moonlander"), (t(3, 19, 2), "* v hypernova"), (t(2, 8, 0), "+ s lake"), (t(1, 22, 31), "- s pond"), (t(0, 13, 5), "* v violetcity")] {
            diary += &format!("e {at} {line}\n");
        }
        diary += &format!("m {}\n", t(3, 10, 0));
        let change = |repo: &str, commit: &str, name: &str, sign: &str| format!("{{\"repo\":\"{repo}\",\"commit\":\"{commit}\",\"name\":\"{name}\",\"sign\":\"{sign}\"}}");
        let (gaps, gaps2, keys) = (change("ann/gaps", "a1", "Wider gaps", "home"), change("ann/gaps", "a2", "Wider gaps", "home"), change("bo/quiet", "b1", "Quieter keys", "keyboard"));
        let ran = |at: i64, changes: &[&String]| format!("{{\"id\":\"s{at}\",\"base\":\"c0\",\"at\":{at},\"changes\":[{}]}}\n", changes.iter().map(|c| c.as_str()).collect::<Vec<_>>().join(","));
        Sources {
            diary,
            installed: "moonlander\t11200000\tSunslip\nvioletcity\t4100000\tDead West\nscorekeeper\t412000\tScore\nhypernova\t2300000\tMulholland\nlake\t900000\tLake\npython\t400000\tPython\tpackage\n.free\t9980703072\t\n".into(),
            home: "music\tMusic\nbitchat\tMessages\nnotes\tNotes\ncamera\tCamera\nagent\tAgent\nsettings\tSettings\n".into(),
            tiles: "corner 46\n/apps/music 24 80 332 332\n/apps/moonlander 364 80 332 332\n".into(),
            wants: String::new(),
            systems: ran(t(30, 9, 0), &[]) + &ran(t(5, 17, 2), &[&gaps]) + &ran(t(2, 17, 2), &[&gaps, &keys]) + &ran(t(0, 13, 2), &[&gaps2, &keys]),
            power: "battery=62 charge=none drain=10 drain_s=5226 dvfs=1".into(),
            storage: "apps=10000003072 apps_free=9980689072 files=52800000000 files_free=28000000000 system=1200000000\n".into(),
            ui: "1|idle|0".into(),
            isle: "2|0|0".into(),
            build: "building|Tide~Table|64".into(),
            mac: "MacBook~Pro|1".into(),
            model: "GPT-6.2~Sol".into(),
            screen: "paired=1 on=1 save_failed=0".into(),
            update: "-".into(),
            names: "fp.names.scorekeeper=The+Score\nfp.names.x=-\n".into(),
            mine: "fp.mine.moonlander=moonlander\nfp.mine.moonlander.out=1204|12|3\nfp.mine.moonlander.by=0.3:180,0.4:221,0.5:803\nfp.mine.moonlander.is=0.5\n".into(),
            known: format!(
                "app\tmoonlander\t2026-12-20\nrelease\t0.5\t{}\t803\t1\tThe glider leans into its turns, and its shadow runs along under it.\nrelease\t0.4\t{}\t221\t1\tIt begins slower, so that one has learned it after one flight.\nrelease\t0.3\t{}\t180\t1\t\n",
                t(4, 20, 40),
                t(4, 9, 0),
                t(5, 11, 5)
            ),
            looks: HashMap::new(),
            keeps: HashMap::new(),
            name: "Moto+G\n".into(),
            city: 15,
            all_day: true,
        }
    }

    #[test]
    fn what_was_made_and_changed_and_when() {
        let f = Facts::of(&sources());
        assert_eq!(f.made.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["Dead West", "Sunslip", "The Score"]);
        assert_eq!(f.changed.iter().map(|t| (t.name.as_str(), t.versions, t.change)).collect::<Vec<_>>(), [("Wider gaps", 2, true), ("Quieter keys", 1, true), ("Mulholland", 2, false)]);
        assert_eq!(f.changed.iter().map(|t| f.when(t.last)).collect::<Vec<_>>(), ["Today", "Wednesday", "Tuesday"]);
        assert_eq!([f.when(f.made[0].last), f.when(f.made[1].last), f.when(f.made[2].last), f.when(0)], ["Today", "Monday", "2 December", ""]);
        assert_eq!(told(&f, "scorekeeper"), ["Version 3, 2 December, 18:30, here", "Version 2, 1 December, 12:00", "Version 1, 1 December, 10:00"]);
        assert_eq!((told(&f, "lake"), f.others.len(), f.thing("ann/gaps")), (vec!["Version 1, Wednesday, 8:00, here".to_string()], 1, None));
        // seven versions of which the diary still has the last; twelve of which it has four, of one that is not in the store
        assert_eq!(told(&f, "violetcity"), ["Version 7, Today, 13:05, here"]);
        let f2 = Facts::of(&Sources { mine: String::new(), ..sources() });
        assert_eq!(told(&f2, "moonlander").iter().map(|v| v.split(',').next().unwrap()).collect::<Vec<_>>(), ["Version 12", "Version 11", "Version 10", "Version 9"]);
        assert_eq!((f.title("scorekeeper"), f.title("tide-table")), ("The Score".into(), "Tide Table".into()));
        let called = |name: &str| Facts::of(&Sources { name: name.into(), ..Sources::default() }).name;
        assert_eq!([f.name, called("-"), called("empty\n"), called("error not allowed")], ["Moto G", "", "", ""]);
    }

    /// The versions of an app, each as "name, since when, here".
    pub fn told(f: &Facts, id: &str) -> Vec<String> {
        f.versions(f.thing(id).unwrap())
            .iter()
            .map(|v| [v.name.clone(), f.since(v.at), v.got.map_or(String::new(), |n| format!("{n} times")), if v.here { "here".into() } else { String::new() }].into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(", "))
            .collect()
    }

    /// Of an app that is in the store the versions are what came out, with the numbers those have there; and which of them this phone has.
    #[test]
    fn what_came_out_of_an_app_and_which_of_it_is_here() {
        let f = |is: &str| Facts::of(&Sources { mine: sources().mine.replace("moonlander.is=0.5", &format!("moonlander.is={is}")), ..sources() });
        let store = |number: &str, newer| Way::Store { number: number.into(), newer };
        let of = |f: &Facts| f.versions(f.thing("moonlander").unwrap());
        let now = f("0.5");
        assert_eq!(told(&now, "moonlander"), ["Version 0.5, Monday, 20:40, 803 times, here", "Version 0.4, Monday, 9:00, 221 times", "Version 0.3, Sunday, 11:05, 180 times"]);
        assert_eq!(of(&now).iter().map(|v| v.way.clone()).collect::<Vec<_>>(), [Way::None, store("0.4", false), store("0.3", false)]);
        assert_eq!((of(&now)[0].news.starts_with("The glider leans"), of(&now)[2].news.as_str(), now.in_store("moonlander")), (true, "", Some("Since Sunday".into())));
        // the phone has an older one: the newer one can be had, and the order stays that in which they came out
        let old = f("0.4");
        assert_eq!(of(&old).iter().map(|v| (v.name.as_str(), v.here, v.way.clone())).collect::<Vec<_>>(), [("Version 0.5", false, store("0.5", true)), ("Version 0.4", true, Way::None), ("Version 0.3", false, store("0.3", false))]);
        // a build of one's own after the last that came out; one that is not in the list any more; and nobody knows which it is
        for (is, name) in [("0.5+", "Newer than 0.5"), ("0.1", "Version 0.1"), ("-", "On this phone")] {
            assert_eq!(told(&f(is), "moonlander")[0], format!("{name}, Monday, 20:14, here"), "{is}");
            assert_eq!(of(&f(is))[1..].iter().map(|v| v.way.clone()).collect::<Vec<_>>(), [store("0.5", is != "0.5+"), store("0.4", false), store("0.3", false)], "{is}");
        }
        // the store has not said more yet than how often each was fetched
        let less = Facts::of(&Sources { known: String::new(), ..sources() });
        assert_eq!((told(&less, "moonlander"), less.in_store("moonlander")), (vec!["Version 0.5, 803 times, here".to_string(), "Version 0.4, 221 times".into(), "Version 0.3, 180 times".into()], Some(String::new())));
        assert!(of(&less).iter().all(|v| v.way == Way::None), "nor whether they can be had");
        assert_eq!(less.in_store("violetcity"), None);
        let long = Facts::of(&Sources { known: sources().known.replace("0.4\t", &format!("{}\t", "0.4-".repeat(12))), ..sources() });
        assert_eq!(of(&long)[1].way, Way::None, "nor one whose number the App Store cannot be told");
        // one there is no build of for this phone any more is there, and nobody offers it
        let gone = Facts::of(&Sources { known: sources().known.replace("\t221\t1\t", "\t221\t0\t"), ..sources() });
        assert_eq!(of(&gone).iter().map(|v| v.way.clone()).collect::<Vec<_>>(), [Way::None, Way::None, store("0.3", false)]);
        // what has been made here Violet takes back herself, with her Mac; what came from somebody else nobody does
        let back = |s: Sources, id: &str| Facts::of(&s).versions(Facts::of(&s).thing(id).unwrap()).last().unwrap().way.clone();
        assert_eq!([back(sources(), "scorekeeper"), back(Sources { diary: sources().diary.replace("m ", "x "), ui: "0|unpaired|0".into(), ..sources() }, "scorekeeper"), back(sources(), "lake")], [Way::Violet, Way::None, Way::None]);
        assert_eq!(["moonlander", "scorekeeper", "lake"].map(|id| now.thing(id).unwrap().by), [Some(Hand::Violet), Some(Hand::Cable), Some(Hand::Store)]);
        // (what was tried over the cable, and then put here by her, is hers)
        let tried = Facts::of(&Sources { diary: sources().diary.replace("a scorekeeper c c ", "a scorekeeper c v "), ..sources() });
        assert_eq!((tried.made.iter().filter(|t| t.id == "scorekeeper").count(), tried.thing("scorekeeper").unwrap().by), (1, Some(Hand::Violet)));
        // and what somebody else made has the numbers it has in the store as well, once that has said so
        let theirs = |is: &str| Facts::of(&Sources { known: sources().known + &format!("app\tlake\t2026-12-09\tRipples\nis\t{is}\nrelease\t2.1\t{}\t40\t1\tIt is deeper.\nrelease\t2.0\t{}\t9\t1\t\n", NOW - DAY, NOW - 9 * DAY), ..sources() });
        assert_eq!((told(&theirs("2.0"), "lake"), theirs("2.0").downloads("lake"), theirs("2.0").what("lake").to_string()), (vec!["Version 2.1, Yesterday, 14:02, 40 times".to_string(), "Version 2.0, 16 December, 14:02, 9 times, here".into()], Some(49), "Ripples".into()));
        assert_eq!([of_lake(&theirs("2.0")), of_lake(&theirs("2.1")), of_lake(&theirs(""))], [store("2.1", true), Way::None, Way::None], "nobody knows which one is here: then nobody says that there is a newer one");
        assert_eq!((theirs("2.0").in_store("lake"), now.in_store("lake"), now.downloads("lake")), (Some("Since 9 December".into()), None, None));
    }

    #[test]
    fn daily_total_is_independent_of_the_short_version_list() {
        let sample = |n: &str| Facts::of(&Sources {
            known: sources().known + &format!("app\tlake\t2026-12-09\tRipples\nis\t2.0\nsample\t{n}\nrelease\t2.1\t{}\t-\t1\tIt is deeper.\nrelease\t2.0\t{}\t9\t1\t\n", NOW - DAY, NOW - 9 * DAY),
            ..sources()
        });
        assert_eq!(sample("1234").downloads("lake"), Some(1234));
        assert_eq!(sample("-").downloads("lake"), None);
        assert_eq!(sample("1234").known["lake"].releases[0].got, None);
    }

    fn of_lake(f: &Facts) -> Way {
        f.versions(f.thing("lake").unwrap())[0].way.clone()
    }

    /// A picture belongs to the version that was here when it was taken.
    #[test]
    fn which_picture_is_of_which_version() {
        let at = |days: i64, hours: i64, minutes: i64| NOW - 14 * 3600 - 2 * 60 - days * DAY + hours * 3600 + minutes * 60;
        let of = |looks: &[String], id: &str, mine: &str| {
            let f = Facts::of(&Sources { looks: HashMap::from([(id.to_string(), looks.to_vec())]), mine: mine.into(), ..sources() });
            f.versions(f.thing(id).unwrap()).into_iter().map(|v| v.look).collect::<Vec<_>>()
        };
        let mine = sources().mine;
        // made here: what was here as it came out; fetched from the store: by its number
        let (made, none) = (format!("t{}", at(4, 8, 40)), None);
        assert_eq!(of(&[made.clone(), "0.3".into()], "moonlander", &mine), [Some("0.5".into()), Some(made.clone()), Some("0.3".to_string())]);
        assert_eq!(of(&[], "moonlander", &mine), [Some("0.5".into()), none.clone(), none.clone()], "the one that is here can always have one");
        // it was kept before the store knew the number
        let here = format!("t{}", at(4, 20, 14));
        assert_eq!(of(&[here.clone()], "moonlander", &mine)[0], Some(here.clone()));
        assert_eq!(of(&[here.clone(), "0.5".into()], "moonlander", &mine)[0], Some("0.5".into()));
        // counted versions go by when they came
        let first = format!("t{}", at(24, 10, 0));
        assert_eq!(of(&[first.clone()], "scorekeeper", &mine), [Some(format!("t{}", at(23, 18, 30))), none, Some(first.clone())]);
        // and one from before versions were told apart is of the one that was here then
        let f = Facts::of(&sources());
        assert_eq!([f.was("scorekeeper", at(24, 11, 0)), f.was("scorekeeper", NOW), f.was("scorekeeper", at(30, 0, 0)), f.was("pond", NOW)], [Some(first), Some(format!("t{}", at(23, 18, 30))), None, None]);
    }

    #[test]
    fn the_system_and_what_violet_did_in_seven_days() {
        let f = Facts::of(&sources());
        assert_eq!((f.with_her, f.since(f.system)), ((1, 5, 5100), "Today, 13:02".into()));
        assert_eq!(f.charge.left().map(phone::hours), Some("9 hours".into()));
        assert_eq!([count(0, "app"), count(1, "app"), count(4, "app")], ["None", "1 app", "4 apps"]);
    }

    /// What the App Store left last is kept, and is there after a restart too.
    #[test]
    fn what_the_store_left_is_kept() {
        let dir = std::env::temp_dir().join(format!("myviolet-known-{}", std::process::id()));
        let (left, kept) = (dir.join("left").display().to_string(), dir.join("own/known").display().to_string());
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(known_now([&left, &kept]), "");
        std::fs::write(&left, "one").unwrap();
        assert_eq!((known_now([&left, &kept]), std::fs::read_to_string(&kept).unwrap()), ("one".into(), "one".to_string()));
        std::fs::remove_file(&left).unwrap();
        assert_eq!(known_now([&left, &kept]), "one");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Every app that was in front is there, by the name it has here, and those somebody put here with what they take.
    #[test]
    fn what_was_used_today_and_what_takes_the_room() {
        let f = Facts::of(&sources());
        assert_eq!(f.used.iter().map(|p| (p.name.as_str(), span(p.much))).collect::<Vec<_>>(), [("Sunslip", "42 min".into()), ("Music", "31 min".into()), ("Violet", "20 min".into()), ("Messages", "18 min".into()), ("Notes", "9 min".into()), ("Camera", "0 min".into())]);
        assert_eq!((f.used[3].sign.as_str(), f.all_used(), about(f.all_used())), ("app:bitchat:letter/M", 7242, "2 h".into()));
        assert_eq!([span(3600), span(4320), span(61), about(3599), about(5399), about(5400)], ["1 h", "1 h 12 min", "1 min", "59 min", "1 h", "2 h"]);
        assert_eq!(f.sizes.iter().map(|p| (p.name.as_str(), phone::size(p.much))).collect::<Vec<_>>(), [("Sunslip", "11 MB".into()), ("Dead West", "4.1 MB".into()), ("Mulholland", "2.3 MB".into()), ("Lake", "900 KB".into()), ("The Score", "412 KB".into())]);
    }

    /// Since five in the morning, by the last look in every half hour.
    #[test]
    fn what_went_of_the_charge_since_this_morning() {
        assert_eq!(Facts::of(&sources()).went, Some(38));
        let went = |at: i64, seen: &str, power: &str| Facts::of(&Sources { diary: format!("today 20812 {at}\nc 20811 90,10\nc 20812 {seen}\n"), power: power.into(), ..sources() }).went;
        let (now, night) = ("battery=62 charge=none", ",".repeat(9));
        // off the cable, on it again for a while, and off
        assert_eq!(went(NOW, &format!("{night}90,80,95,100,,70"), now), Some(10 + 30 + 8));
        // it was switched on at eight; and just now
        assert_eq!(went(NOW, &format!("{night},,,,,,,71"), now), Some(9));
        assert_eq!((went(NOW, "", now), went(NOW, &format!("{},62", ",".repeat(27)), now)), (None, None));
        // what went before five is the night's, and at four there was no morning yet
        assert_eq!(went(NOW, "99,98,97,,,,,,,64", now), Some(2));
        assert_eq!((went(NOW - 10 * 3600, "99,98,97,96,95,94,93,92", now), went(NOW, &format!("{night}90"), "error")), (None, None));
    }

    #[test]
    fn what_violet_does_and_her_mac() {
        let does = |ui: &str, isle: &str, build: &str| Facts::of(&Sources { ui: ui.into(), isle: isle.into(), build: build.into(), ..sources() }).does;
        assert!(matches!(does("1|idle|0", "2|0|0", "building|Tide~Table|64"), Does::Makes(b) if b.title == "Tide Table" && b.share == Some(64)));
        assert_eq!([does("1|idle|0", "2|0|1", "-"), does("1|listening|40", "2|0|0", "-"), does("1|speaking|40", "2|0|0", "-"), does("1|idle|0", "2|0|0", "-")], [Does::Thinks, Does::Listens, Does::Speaks, Does::Idle]);
        assert_eq!(does("0|unpaired|0", "2|0|0", "building|Tide~Table|64"), Does::NoMac);
        let f = Facts::of(&sources());
        assert_eq!((f.mac.name.as_str(), f.mac.here, f.mac.since.map(|t| f.when(t)), f.mac.model.as_str()), ("MacBook Pro", true, Some("Tuesday".into()), "GPT-6.2 Sol"));
        let sees = |screen: &str| Facts::of(&Sources { screen: screen.into(), ..sources() }).mac.sees;
        assert_eq!([sees("paired=1 on=1 save_failed=0"), sees("paired=1 on=0 save_failed=0"), sees("error not allowed")], [Some(true), Some(false), None]);
    }

    /// A phone that says nothing yet, one whose clock nobody has set, and answers that are none.
    #[test]
    fn nothing_is_made_up() {
        let f = Facts::of(&Sources::default());
        assert_eq!((f.made.len(), f.changed.len(), f.since(f.system), f.charge.percent, f.room, f.does), (0, 0, String::new(), None, None, Does::NoMac));
        assert_eq!((f.used.len(), f.sizes.len(), f.went), (0, 0, None));
        let f = Facts::of(&Sources { diary: "today 0 0\nd 0 agent:61\ne 0 + v tide\na tide v v 1 0 0\n".into(), installed: "tide\t1\tTide\n".into(), ..Sources::default() });
        assert_eq!((f.with_her.2, f.used[0].much, f.made[0].name.as_str(), told(&f, "tide")), (61, 61, "Tide", vec!["On this phone, here".to_string()]));
        // what was here before the diary is known from the App Store, as long as it is here
        let before = Sources { installed: "drive30\t21000000\tDrive 30\ncapta\t1\tCapta\n".into(), diary: "today 20812 0\na capta s s 2 5 9\n".into(), mine: "fp.mine.drive30=arcade\nfp.mine.capta=nosuch\nfp.mine.gone=arcade\nfp.mine.no=-\n".into(), ..Sources::default() };
        let f = Facts::of(&before);
        assert_eq!(f.made.iter().map(|t| (t.name.as_str(), t.versions, t.last)).collect::<Vec<_>>(), [("Capta", 2, 9), ("Drive 30", 1, 0)]);
        assert_eq!(f.made.iter().map(|t| t.sign.as_str()).collect::<Vec<_>>(), ["app:capta:letter/C", "app:drive30:letter/D"], "the sign it has everywhere: neither is one the marker has drawn, so each has its letter");
        assert!(f.others.is_empty() && told(&f, "drive30") == ["On this phone, here"]);
        assert_eq!((f.title("store").as_str(), f.title("agent").as_str()), ("App Store", "Violet"));
        let odd = Facts::of(&Sources { diary: "error not allowed (needs phone-data)\nd x y:z\na\ne 1\nc 3\nm\n".into(), systems: "{}\nno\n[1]\n".into(), storage: "error".into(), power: "error".into(), build: "error".into(), tiles: "corner\n\n".into(), known: "release\t1\t2\t3\t1\nx\napp\ta\tsoon\nrelease\t1.0\tx\t3\t1\nrelease\t\t1\t1\t1\nrelease\t1.1\t5\t6\t1\nrelease\t1.1\t4\t2\t1\n".into(), ..Sources::default() });
        assert_eq!((odd.on_home.len(), odd.changed.len(), odd.events.len()), (0, 0, 0));
        assert_eq!(odd.known, HashMap::from([("a".to_string(), Known { releases: vec![Release { number: "1.1".into(), at: 5, got: Some(6), fits: true, news: String::new() }], ..Known::default() })]), "what is no version is passed over");
    }

    #[test]
    fn the_software_as_somebody_does_something_about_it() {
        assert_eq!([software("dl|31|40", None), software("ready|31", None), software("avail|32", Some("31")), software("-", Some("31")), software("", None)], ["Downloading 40%", "Restart to install", "Violet 32 is ready", "Violet 31", ""]);
        assert_eq!((decode(&encode("A 100% + b")), encode("a b")), ("A 100% + b".into(), "a+b".into()));
    }
}
