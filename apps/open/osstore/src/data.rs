//! What the store has, what this phone runs, and the list of changes a system is made of.
//!
//! The store's list (`Index`) comes from its service; what is installed (`Installed`) from the running
//! system itself: `/etc/violet-changes.json`, which the builder puts into every system it makes
//! (tools/os_store.py). So it is right after a restart, a removal or a way back, whoever did it. What comes with the phone and is only put
//! on (ships.rs) is a setting and no part of its system: it stands in the same list, and is left out of every list the Mac builds.
use crate::ships;
use violet::{agent::Json, shop::worn::Tried};

pub const CATEGORIES: [(&str, &str); 5] = [("Looks", "look"), ("Animations", "motion"), ("Gestures", "gesture"), ("Fun", "smile"), ("Other", "dots")];
pub const SYSTEMS: &str = "Full systems";
/// All changes, the newest first.
pub const NEW: &str = "New";
pub const INSTALLED: &str = "/etc/violet-changes.json";

/// A change, or a whole system, as the store knows it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub repo: String,
    pub commit: String,
    pub system: bool,
    pub name: String,
    pub line: String,
    pub text: String,
    pub news: String,
    pub category: String,
    pub part: String,
    pub sign: String,
    pub by: String,
    pub version: String,
    /// Seconds since 1970 of its newest version.
    pub date: i64,
    pub size: u64,
    /// 0 when nobody has rated it.
    pub stars: f32,
    pub installs: u32,
    /// The repository it was modded from.
    pub from: String,
    /// What a whole system is made of.
    pub with: Vec<Ref>,
    pub picture: String,
    /// How many more there are beside it: phone-2.png, phone-3.png.
    pub more: u8,
    /// Somebody other than its maker has built it and seen it start.
    pub checked: bool,
    /// Whether its picture shows Home; None: nobody says.
    pub at_home: Option<bool>,
}

/// A repository at one commit: all a list needs.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Ref {
    pub repo: String,
    pub commit: String,
}

fn text(j: &Json, key: &str) -> String {
    j.get(key).and_then(|v| v.as_str()).unwrap_or("").trim().to_string()
}

fn refs(j: Option<&Json>) -> Vec<Ref> {
    j.and_then(|v| v.as_array()).unwrap_or(&[]).iter().map(|r| Ref { repo: text(r, "repo"), commit: text(r, "commit") }).filter(|r| !r.repo.is_empty() && !r.commit.is_empty()).collect()
}

impl Item {
    fn read(j: &Json) -> Option<Item> {
        let number = |k: &str| j.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
        let item = Item {
            repo: text(j, "repo"),
            commit: text(j, "commit"),
            system: text(j, "kind") == "system",
            name: text(j, "name"),
            line: text(j, "line"),
            text: text(j, "text"),
            news: text(j, "news"),
            category: text(j, "category"),
            part: text(j, "part"),
            sign: text(j, "sign"),
            by: text(j, "by"),
            version: text(j, "version"),
            date: number("date") as i64,
            size: number("size") as u64,
            stars: number("stars") as f32,
            installs: number("installs") as u32,
            from: text(j, "from").to_lowercase(),
            with: refs(j.get("with")),
            picture: text(j, "picture"),
            more: (number("pictures") as u8).clamp(1, crate::edit::PICTURES as u8) - 1,
            checked: j.get("checked").and_then(|v| v.as_bool()).unwrap_or(false),
            at_home: j.get("at_home").and_then(|v| v.as_bool()),
        };
        (!item.repo.is_empty() && item.commit.len() == 40 && !item.name.is_empty()).then_some(item)
    }

    pub fn at(&self) -> Ref {
        Ref { repo: self.repo.clone(), commit: self.commit.clone() }
    }

    /// Made on the owner's Mac and nowhere else.
    pub fn only_here(&self) -> bool {
        self.repo.starts_with("made/")
    }
    /// On GitHub, where everybody can star it, fork it and install it. (What was made on the Mac is not, nor what came with the phone.)
    pub fn public(&self) -> bool {
        !self.only_here() && !ships::is(&self.repo)
    }
    /// Its picture is Home with it, so it can be held against Home as it is on this phone. (A change says itself which picture was taken, hub.rs;
    /// of one that does not, a look and Home itself are seen there, and so is a whole system.)
    pub fn shows_home(&self) -> bool {
        self.at_home.unwrap_or(self.system || matches!(self.part.as_str(), "look" | "home"))
    }

    /// All its pictures, by where they are.
    pub fn pictures(&self) -> Vec<String> {
        let mut all = vec![self.picture.clone()];
        if let Some(at) = self.picture.strip_suffix("phone.png") {
            all.extend((2..=self.more + 1).map(|n| format!("{at}phone-{n}.png")));
        }
        all
    }

    /// Where its repository is, as a person writes it.
    pub fn link(&self) -> String {
        format!("github.com/{}", self.repo)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Index {
    pub items: Vec<Item>,
    /// Read from GitHub itself (hub.rs): stars are how many people starred it, not what they rated it.
    pub github: bool,
}

impl Index {
    /// The service's answer; None when it is not one. An entry this phone cannot read is left out.
    pub fn parse(raw: &str) -> Option<Index> {
        let j = Json::parse(raw)?;
        if j.get("violet").and_then(|v| v.as_f64()) != Some(1.0) {
            return None;
        }
        Some(Index { items: j.get("changes")?.as_array()?.iter().filter_map(Item::read).collect(), github: j.get("github").and_then(|v| v.as_bool()).unwrap_or(false) })
    }

    pub fn find(&self, repo: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.repo.eq_ignore_ascii_case(repo))
    }

    /// The newest first (changes, not whole systems).
    pub fn newest(&self) -> Vec<&Item> {
        let mut v: Vec<&Item> = self.items.iter().filter(|i| !i.system).collect();
        v.sort_by_key(|i| std::cmp::Reverse(i.date));
        v
    }

    /// All of a category, or all whole systems, the most installed first, then what most people starred.
    pub fn of(&self, category: &str) -> Vec<&Item> {
        let mut v: Vec<&Item> = self.items.iter().filter(|i| if category == SYSTEMS { i.system } else { !i.system && i.category == category }).collect();
        v.sort_by(|a, b| b.installs.cmp(&a.installs).then_with(|| b.stars.total_cmp(&a.stars)).then_with(|| b.date.cmp(&a.date)));
        v
    }

    pub fn forks_of(&self, repo: &str) -> Vec<&Item> {
        let mut v: Vec<&Item> = self.items.iter().filter(|i| i.from.eq_ignore_ascii_case(repo)).collect();
        v.sort_by_key(|i| std::cmp::Reverse(i.installs));
        v
    }

    /// The tree on a page: what it is, and what was made from it, each with how deep it stands
    /// (a fork of a fork one deeper; deeper than that stands there too).
    pub fn tree(&self, repo: &str) -> Vec<(&Item, usize)> {
        let mut out = Vec::new();
        for f in self.forks_of(repo).into_iter().take(6) {
            out.push((f, 1));
            out.extend(self.forks_of(&f.repo).into_iter().filter(|g| g.repo != repo).take(3).map(|g| (g, 2)));
        }
        out
    }

    /// What somebody typed: every word begins a word of its name, its line, its category or its maker.
    pub fn search(&self, typed: &str) -> Vec<&Item> {
        let words: Vec<String> = typed.split_whitespace().map(|w| w.to_lowercase()).collect();
        if words.is_empty() {
            return Vec::new();
        }
        let mut hits: Vec<&Item> = self
            .items
            .iter()
            .filter(|i| {
                let all = format!("{} {} {} {}", i.name, i.line, if i.system { "system" } else { &i.category }, i.by).to_lowercase();
                let parts: Vec<&str> = all.split(|c: char| !c.is_alphanumeric()).collect();
                words.iter().all(|w| parts.iter().any(|p| p.starts_with(w.as_str())))
            })
            .collect();
        hits.sort_by_key(|i| std::cmp::Reverse(i.installs));
        hits
    }
}

/// One change of the system that runs, as the system says it.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Kept {
    pub at: Ref,
    pub system: bool,
    pub name: String,
    pub line: String,
    pub sign: String,
    pub part: String,
    /// It came with this whole system.
    pub inside: String,
}

/// What this phone's system is made of: nothing for Violet's own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Installed {
    pub id: String,
    pub changes: Vec<Kept>,
}

impl Installed {
    pub fn parse(raw: &str) -> Installed {
        let Some(j) = Json::parse(raw) else { return Installed::default() };
        let changes = j
            .get("changes")
            .and_then(|v| v.as_array())
            .unwrap_or(&[])
            .iter()
            .map(|c| Kept {
                at: Ref { repo: text(c, "repo"), commit: text(c, "commit") },
                system: text(c, "kind") == "system",
                name: text(c, "name"),
                line: text(c, "line"),
                sign: text(c, "sign"),
                part: text(c, "part"),
                inside: text(c, "in"),
            })
            .collect();
        Installed { id: text(&j, "id"), changes }
    }

    /// What is on the phone for good: nothing that is only `tried`, and what was there before that.
    pub fn read(tried: Option<&Tried>) -> Installed {
        let mut all = std::fs::read_to_string(INSTALLED).map(|t| Installed::parse(&t)).unwrap_or_default();
        all.wear(ships::kept(tried));
        all
    }
    /// These are on now, of what comes with the phone. What was on already keeps its place, what is new is the newest.
    pub fn wear(&mut self, on: Vec<Kept>) {
        self.changes.retain(|c| !ships::is(&c.at.repo) || on.iter().any(|k| k.at.repo == c.at.repo));
        let new: Vec<Kept> = on.into_iter().filter(|k| !self.has(&k.at.repo)).collect();
        self.changes.extend(new);
    }
    /// The newest last, by since when each has been there. What the Mac built keeps its order: that is how it was built.
    pub fn in_order(&mut self, since: impl Fn(&str) -> Option<i64>) {
        let at = |c: &Kept| since(&c.at.repo).unwrap_or(i64::MAX);
        let (mut worn, built): (Vec<Kept>, Vec<Kept>) = std::mem::take(&mut self.changes).into_iter().partition(|c| ships::is(&c.at.repo));
        worn.sort_by_key(at);
        let mut worn = worn.into_iter().peekable();
        for c in built {
            while let Some(before) = worn.next_if(|w| at(w) < at(&c)) {
                self.changes.push(before);
            }
            self.changes.push(c);
        }
        self.changes.extend(worn);
    }

    /// What the person put there: not what came with a whole system.
    pub fn own(&self) -> impl Iterator<Item = &Kept> {
        self.changes.iter().filter(|c| c.inside.is_empty())
    }
    /// What of that the Mac built into the system.
    fn built(&self) -> impl Iterator<Item = &Kept> {
        self.own().filter(|c| !ships::is(&c.at.repo))
    }

    pub fn has(&self, repo: &str) -> bool {
        self.changes.iter().any(|c| c.at.repo.eq_ignore_ascii_case(repo))
    }

    /// The list with `item` in it. A whole system takes the place of everything. A change takes the place
    /// of the one that changed the same part of the phone; "other" is no part.
    pub fn with(&self, item: &Item) -> Vec<Ref> {
        self.with_one(item.at(), &item.part, item.system)
    }
    pub fn with_one(&self, at: Ref, part: &str, system: bool) -> Vec<Ref> {
        if system {
            return vec![at];
        }
        let mut out: Vec<Ref> =
            self.built().filter(|c| !c.at.repo.eq_ignore_ascii_case(&at.repo) && (c.system || c.part == "other" || c.part != part)).map(|c| c.at.clone()).collect();
        out.push(at);
        out
    }

    pub fn without(&self, repo: &str) -> Vec<Ref> {
        self.built().filter(|c| !c.at.repo.eq_ignore_ascii_case(repo)).map(|c| c.at.clone()).collect()
    }
}

/// 1240 as "1,240".
pub fn count(n: u32) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub fn megabytes(bytes: u64) -> String {
    if bytes < 100_000 {
        format!("{} KB", bytes.div_ceil(1000).max(1))
    } else {
        format!("{:.1} MB", bytes as f64 / 1e6)
    }
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// The phone's own city, looked up when the store is seen (`look_where`).
static CITY: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The phone shows 24 hours (Settings; twelve unless it was chosen, as in the band at the top).
static HOURS_24: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn look_where() {
    HOURS_24.store(violet::sys("get time.24h").trim() == "1", std::sync::atomic::Ordering::Relaxed);
    CITY.store(violet::sys("get time.city").trim().parse().unwrap_or(0), std::sync::atomic::Ordering::Relaxed);
}

#[cfg(test)]
pub fn all_24() {
    HOURS_24.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Seconds since 1970 in the phone's own city.
pub fn here(utc: i64) -> i64 {
    let city = CITY.load(std::sync::atomic::Ordering::Relaxed);
    utc + violet::time::offset(violet::time::zone(city), utc).map_or(0, |o| o.seconds)
}

/// A moment as a person says it on the day of `now` (both in the phone's own time).
pub fn day(at: i64, now: i64) -> String {
    match now.div_euclid(86_400) - at.div_euclid(86_400) {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        _ => {
            let (_, m, d) = violet::time::civil(at.div_euclid(86_400));
            format!("{d} {}", MONTHS[(m - 1) as usize % 12])
        }
    }
}

/// The same as shortly as it can be said on a line with other words: 13:05, Yesterday 21:40, 19 Dec.
pub fn short(at: i64, now: i64) -> String {
    match day(at, now) {
        d if d == "Today" => clock(at),
        d if d == "Yesterday" => format!("{d} {}", clock(at)),
        d => d.split_once(' ').map_or(d.clone(), |(n, month)| format!("{n} {}", &month[..3])),
    }
}

pub fn clock(at: i64) -> String {
    clock_in(at, HOURS_24.load(std::sync::atomic::Ordering::Relaxed))
}
fn clock_in(at: i64, all_24: bool) -> String {
    let s = at.rem_euclid(86_400);
    let (h, m) = (s / 3600, s / 60 % 60);
    if all_24 { format!("{h:02}:{m:02}") } else { format!("{}:{m:02} {}", (h + 11) % 12 + 1, if h < 12 { "am" } else { "pm" }) }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub const INDEX: &str = r#"{"violet":1,"changes":[
      {"repo":"ann/snow","commit":"1111111111111111111111111111111111111111","kind":"change","name":"Snowfall","line":"It snows on Home","text":"Snow falls.","category":"Fun","part":"other","sign":"flake","by":"ann","version":"1.0","date":1766500000,"size":21000,"stars":4.8,"installs":1240,"picture":"/p/1.png","checked":true},
      {"repo":"bo/paper","commit":"2222222222222222222222222222222222222222","kind":"change","name":"Warm paper","line":"Cream pages","category":"Looks","part":"look","sign":"sheet","by":"bo","date":1766400000,"installs":90,"checked":true},
      {"repo":"cy/big-snow","commit":"3333333333333333333333333333333333333333","kind":"change","name":"Big snow","line":"Fewer, larger","category":"Fun","part":"other","sign":"flake","by":"cy","from":"Ann/Snow","installs":4},
      {"repo":"dee/night","commit":"4444444444444444444444444444444444444444","kind":"change","name":"Night","line":"All black","category":"Looks","part":"look","sign":"moon","by":"dee","installs":300},
      {"repo":"dee/night-phone","commit":"5555555555555555555555555555555555555555","kind":"system","name":"Night Phone","line":"Everything in black","by":"dee","sign":"moon","with":[{"repo":"dee/night","commit":"4444444444444444444444444444444444444444"}],"installs":12},
      {"repo":"eve/half","commit":"short","name":"Broken"}]}"#;

    pub fn index() -> Index {
        Index::parse(INDEX).unwrap()
    }

    fn installed(raw: &str) -> Installed {
        Installed::parse(&format!(r#"{{"violet":1,"id":"x","changes":[{raw}]}}"#))
    }
    fn kept(repo: &str, part: &str, more: &str) -> String {
        format!(r#"{{"repo":"{repo}","commit":"{}","kind":"change","name":"N","line":"L","sign":"s","part":"{part}"{more}}}"#, "a".repeat(40))
    }

    #[test]
    fn the_list_is_read_and_what_cannot_be_read_is_left_out() {
        let x = index();
        assert_eq!(x.items.len(), 5);
        assert_eq!(x.newest().iter().map(|i| i.name.as_str()).collect::<Vec<_>>()[..2], ["Snowfall", "Warm paper"]);
        assert_eq!(x.of("Looks").iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["Night", "Warm paper"]);
        assert_eq!(x.of(SYSTEMS)[0].name, "Night Phone");
        assert_eq!(x.tree("ann/snow").iter().map(|(i, d)| (i.name.as_str(), *d)).collect::<Vec<_>>(), [("Big snow", 1)]);
        assert!(Index::parse("{}").is_none() && Index::parse("no").is_none());
    }

    #[test]
    fn a_change_may_bring_more_pictures_than_one() {
        let of = |n: &str| Index::parse(&INDEX.replacen("\"/p/1.png\"", &format!("\"https://x/ann/snow/c/phone.png\"{n}"), 1)).unwrap().items[0].pictures();
        assert_eq!(of(""), ["https://x/ann/snow/c/phone.png"]);
        assert_eq!(of(",\"pictures\":3"), ["phone.png", "phone-2.png", "phone-3.png"].map(|p| format!("https://x/ann/snow/c/{p}")));
        assert_eq!(of(",\"pictures\":90").len(), 3, "no more than a page shows");
    }

    #[test]
    fn a_search_finds_words_by_how_they_begin() {
        let x = index();
        let names = |q: &str| x.search(q).iter().map(|i| i.name.clone()).collect::<Vec<_>>();
        assert_eq!(names("sno"), ["Snowfall", "Big snow"]);
        assert_eq!(names("big sn"), ["Big snow"]);
        assert_eq!(names("dee"), ["Night", "Night Phone"]);
        assert!(names("now").is_empty() && names(" ").is_empty());
    }

    #[test]
    fn a_new_change_takes_the_place_of_the_one_for_the_same_part() {
        let x = index();
        let had = installed(&[kept("dee/night", "look", ""), kept("ann/snow", "other", "")].join(","));
        let repos = |l: Vec<Ref>| l.into_iter().map(|r| r.repo).collect::<Vec<_>>();
        assert_eq!(repos(had.with(x.find("bo/paper").unwrap())), ["ann/snow", "bo/paper"]);
        assert_eq!(repos(had.with(x.find("cy/big-snow").unwrap())), ["dee/night", "ann/snow", "cy/big-snow"]);
        assert_eq!(repos(had.with(x.find("ann/snow").unwrap())), ["dee/night", "ann/snow"], "again: its newest commit");
        assert_eq!(repos(had.with(x.find("dee/night-phone").unwrap())), ["dee/night-phone"]);
        assert_eq!(repos(had.without("Dee/Night")), ["ann/snow"]);
    }

    #[test]
    fn what_is_put_on_is_the_newest_and_what_was_there_keeps_its_place() {
        let mut had = installed(&kept("dee/night", "look", ""));
        let ship = |repo: &str| Kept { at: Ref { repo: repo.into(), commit: String::new() }, ..Kept::default() };
        let repos = |h: &Installed| h.own().map(|c| c.at.repo.clone()).collect::<Vec<_>>();
        had.wear(vec![ship("own.control/slim")]);
        had.wear(vec![ship("icons/loop"), ship("own.control/slim")]);
        assert_eq!(repos(&had), ["dee/night", "own.control/slim", "icons/loop"]);
        had.wear(vec![ship("icons/thread"), ship("own.control/slim")]);
        assert_eq!(repos(&had), ["dee/night", "own.control/slim", "icons/thread"]);
        assert_eq!(had.without("dee/night").len(), 0, "the Mac builds none of them");
        // after a restart the settings do not say which came last; Time Machine does
        had.in_order(|r| Some(match r { "dee/night" => 30, "icons/thread" => 10, _ => 20 }));
        assert_eq!(repos(&had), ["icons/thread", "own.control/slim", "dee/night"]);
        had.wear(Vec::new());
        assert_eq!(repos(&had), ["dee/night"]);
    }

    #[test]
    fn a_picture_of_home_can_be_held_against_home() {
        let of = |more: &str| Index::parse(&format!(r#"{{"violet":1,"changes":[{{"repo":"a/b","commit":"{}","name":"N","line":"L"{more}}}]}}"#, "a".repeat(40))).unwrap().items[0].shows_home();
        assert!(of(r#","part":"look""#) && of(r#","part":"home""#) && of(r#","kind":"system""#) && of(r#","part":"volume","at_home":true"#));
        assert!(!of(r#","part":"keyboard""#) && !of(r#","part":"look","at_home":false"#) && !of(""));
    }

    #[test]
    fn what_came_with_a_whole_system_is_not_the_persons_own() {
        let s = kept("dee/night-phone", "other", "").replace(r#""kind":"change""#, r#""kind":"system""#);
        let had = installed(&[s, kept("dee/night", "look", r#","in":"dee/night-phone""#), kept("ann/snow", "other", "")].join(","));
        assert_eq!(had.own().count(), 2);
        assert_eq!(had.built().count(), 2);
        assert!(had.has("dee/night"));
        let list = had.with(index().find("bo/paper").unwrap());
        assert_eq!(list.iter().map(|r| r.repo.as_str()).collect::<Vec<_>>(), ["dee/night-phone", "ann/snow", "bo/paper"], "the system stays, the new look goes over it");
        assert_eq!(Installed::parse(""), Installed::default());
    }

    #[test]
    fn days_and_figures_as_people_write_them() {
        assert_eq!((count(1240), count(980), count(1_000_000)), ("1,240".into(), "980".into(), "1,000,000".into()));
        let noon = 20_446 * 86_400 + 43_200; // 24 December 2025
        assert_eq!(day(noon, noon + 100), "Today");
        assert_eq!(day(noon - 86_400, noon), "Yesterday");
        assert_eq!(day(noon - 5 * 86_400, noon), "19 December");
        let clock = clock(noon - 100);
        assert_eq!((short(noon - 100, noon), short(noon - 100 - 86_400, noon), short(noon - 5 * 86_400, noon)), (clock.clone(), format!("Yesterday {clock}"), "19 Dec".into()));
        assert_eq!((clock_in(noon + 95, true), clock_in(noon + 95, false)), ("12:01".into(), "12:01 pm".into()));
        assert_eq!((clock_in(noon - 43_000, true), clock_in(noon - 43_000, false)), ("00:03".into(), "12:03 am".into()));
        assert_eq!((megabytes(21_000), megabytes(1_240_000)), ("21 KB".into(), "1.2 MB".into()));
    }
}
