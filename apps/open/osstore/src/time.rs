//! Time Machine: every list this phone has run, the newest first. Going back is what installing is: the system built for that list. What
//! comes with the phone and was on then (an icon set, the slim control center) is put on beside that; where nothing else differs, at once
//! (ships.rs). How one goes through them, and how that looks, is in time/view.rs.
use crate::app::App;
use crate::data::{Installed, Ref};
use crate::ships;
use violet::{
    agent::{quote, Json},
    faceplate::{ask::Ask, Typography},
    shop::{parts as p, worn::Form},
};

mod view;

const FILE: &str = "/data/osstore.times";
/// Which systems ran here, the newest last, as Home writes it down at each start (../home/src/changed.rs): this store
/// may not have been open in all of them.
const RAN: &str = "/tmp/.osstore.systems";
/// As many as are kept.
const MOST: usize = 60;
/// A change a person put there, its name, its sign.
pub type Part = (Ref, String, String);

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Moment {
    /// When this phone began to run it (seconds since 1970).
    pub at: i64,
    pub list: Vec<Part>,
}

/// What going back to a moment takes.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    /// The list to build; None: that is what runs now, so nothing has to be built.
    pub build: Option<Vec<Ref>>,
    /// What comes with the phone as it was on then: a form for every part.
    pub worn: Vec<Form>,
}

fn parts(installed: &Installed) -> Vec<Part> {
    installed.own().map(|c| (c.at.clone(), c.name.clone(), c.sign.clone())).collect()
}
/// The same changes, in whatever order they came.
fn same(a: &[Part], b: &[Part]) -> bool {
    a.len() == b.len() && a.iter().all(|c| b.contains(c))
}

#[derive(Default)]
pub struct Time {
    moments: Vec<Moment>,
    /// Where one is in them, and what is seen of that (time/view.rs).
    view: view::View,
    /// The question before it goes back; and whether it, or a key in it, still moves.
    pub ask: Option<Ask>,
    pub asks: bool,
}

fn line(m: &Moment) -> String {
    let part = |(r, name, sign): &Part| format!("{{\"repo\":{},\"commit\":{},\"name\":{},\"sign\":{}}}", quote(&r.repo), quote(&r.commit), quote(name), quote(sign));
    format!("{{\"at\":{},\"changes\":[{}]}}\n", m.at, m.list.iter().map(part).collect::<Vec<_>>().join(","))
}

fn read(line: &str) -> Option<Moment> {
    let j = Json::parse(line)?;
    let s = |c: &Json, k: &str| c.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let list = j.get("changes")?.as_array()?.iter().map(|c| (Ref { repo: s(c, "repo"), commit: s(c, "commit") }, s(c, "name"), s(c, "sign"))).collect();
    Some(Moment { at: j.get("at")?.as_f64()? as i64, list })
}

impl Time {
    pub fn load(installed: &Installed, began: i64) -> Time {
        let mut t = Time::default();
        t.fill(std::fs::read_to_string(FILE).unwrap_or_default().lines().rev().filter_map(read).collect());
        let worn = parts(installed).into_iter().filter(|c| ships::is(&c.0.repo)).collect();
        let missed = t.catch_up(std::fs::read_to_string(RAN).unwrap_or_default().lines().filter_map(read).collect(), worn);
        if t.learn(installed, began, now()) || missed {
            t.save();
        }
        t
    }

    /// What ran since the store was last open, of all that did (the oldest first). Home knows the systems, not which of the things that come with
    /// the phone were on in them: those were the last ones known, and in the one that runs now they are the ones that are `worn`.
    fn catch_up(&mut self, ran: Vec<Moment>, worn: Vec<Part>) -> bool {
        let last: Vec<Part> = self.moments.first().map_or(Vec::new(), |m| m.list.iter().filter(|c| ships::is(&c.0.repo)).cloned().collect());
        let from = self.moments.first().map_or(0, |m| {
            // (when the system of the last moment began: what is only put on may have come and gone since)
            let list = ships::built(&m.list);
            let began = self.moments.iter().take_while(|n| same(&ships::built(&n.list), &list)).last().map_or(m.at, |n| n.at);
            // (the same list may have run more than once: the one that began when ours did)
            let ours = ran.iter().enumerate().filter(|(_, r)| same(&r.list, &list)).min_by_key(|(_, r)| (r.at - began).abs()).map(|(i, _)| i + 1);
            ours.or_else(|| ran.iter().position(|r| r.at > m.at)).unwrap_or(ran.len())
        });
        let most = ran.len();
        ran.into_iter().enumerate().skip(from).fold(false, |new, (i, m)| {
            // (it was there before the system was: what is newest then is a change of the system)
            let on = if i + 1 == most { &worn } else { &last };
            self.add(on.iter().cloned().chain(m.list).collect(), m.at) || new
        })
    }

    /// (What the phone has no more is left out, and with it a moment in which nothing else was another.)
    pub fn fill(&mut self, newest_first: Vec<Moment>) {
        self.moments = newest_first;
        let had = |m: &Moment| m.list.iter().any(|c| ships::gone(&c.0.repo));
        if self.moments.iter().any(had) {
            self.moments.iter_mut().for_each(|m| m.list.retain(|c| !ships::gone(&c.0.repo)));
            self.moments.reverse();
            self.moments.dedup_by(|new, old| same(&new.list, &old.list));
            self.moments.reverse();
        }
    }

    fn save(&self) {
        violet::shop::apart::write(FILE.into(), self.moments.iter().rev().map(line).collect());
    }

    /// What runs now, since when: a new moment when it is another list than the last one. A new Violet
    /// under the same changes is none. Where only what is put on is another, that came `now`: the system that runs is the same.
    pub fn learn(&mut self, installed: &Installed, began: i64, now: i64) -> bool {
        let list = parts(installed);
        let worn = self.moments.first().is_some_and(|m| !same(&m.list, &list) && same(&ships::built(&m.list), &ships::built(&list)));
        self.add(list, if worn { now } else { began })
    }
    /// Something that comes with the phone was put on, or taken off, `now` (here, or at the phone's top edge). The phones ride on to what is
    /// there now from where they stand. False: all of it was on already.
    pub fn turned(&mut self, installed: &Installed, now: i64) -> bool {
        let list = parts(installed);
        let new = self.moments.first().is_some_and(|m| !same(&m.list, &list) && same(&ships::built(&m.list), &ships::built(&list)));
        if new && self.add(list, now) {
            self.save();
            self.rides_on();
        }
        new
    }

    fn add(&mut self, list: Vec<Part>, began: i64) -> bool {
        if self.moments.first().is_some_and(|m| same(&m.list, &list)) {
            // (first seen before the phone knew what time it is; what is only put on was put on when it was)
            let before = self.moments.get(1);
            if before.is_some_and(|b| same(&ships::built(&b.list), &ships::built(&list))) {
                return false;
            }
            let before = before.map_or(0, |m| m.at);
            if (self.moments[0].at - began).abs() > 120 && began > before {
                self.moments[0].at = began;
                return true;
            }
            return false;
        }
        let at = self.moments.first().map_or(began, |m| began.max(m.at + 1));
        self.moments.insert(0, Moment { at, list });
        self.moments.truncate(MOST);
        true
    }

    /// What was there until a new Violet came: the system that runs is one the store did not make, without any change.
    /// (What comes with the phone is none of it: it stays on whatever Violet runs.)
    pub fn lost(&self, installed: &Installed) -> Option<Moment> {
        let all = || self.moments.iter().map(|m| Moment { at: m.at, list: ships::built(&m.list) });
        let before = all().find(|m| !m.list.is_empty())?;
        // (none of it now, and it was there in the system before this one)
        let since = all().take_while(|m| m.list.is_empty()).count();
        (installed.id.is_empty() && since > 0).then_some(before)
    }

    pub fn moments(&self) -> &[Moment] {
        &self.moments
    }

    /// Since when `repo` has been there without a break.
    pub fn since(&self, repo: &str) -> Option<i64> {
        self.moments.iter().take_while(|m| m.list.iter().any(|(r, _, _)| r.repo.eq_ignore_ascii_case(repo))).last().map(|m| m.at)
    }

    /// What a state is called on the wheel: by what came with it, against the one before; by what went, where nothing came; the oldest by what there was. And the same in few words, where all of those
    /// names have no room beside each other.
    pub fn called(&self, i: usize) -> [String; 2] {
        let Some(m) = self.moments.get(i) else { return Default::default() };
        let before = self.moments.get(i + 1).map_or(&[][..], |b| &b.list);
        let other = |a: &[Part], b: &[Part]| a.iter().filter(|c| !b.iter().any(|d| d.0.repo.eq_ignore_ascii_case(&c.0.repo))).cloned().collect::<Vec<_>>();
        let (came, went) = (other(&m.list, before), other(before, &m.list));
        let all = |list: &[Part]| names(&list.iter().map(|c| c.1.clone()).collect::<Vec<_>>());
        let few = |list: &[Part]| if list.len() > 1 { format!("{} changes", number(list.len())) } else { String::new() };
        match (&came[..], &went[..]) {
            ([], []) if !m.list.is_empty() => {
                // (a newer one of the same change)
                let newer = self.newer_in(i);
                [all(&newer), few(&newer)]
            }
            ([], [_]) => [format!("Without {}", all(&went)), String::new()],
            ([], _) if m.list.is_empty() => ["Violet as it came".into(), String::new()],
            ([], _) => [format!("Without {}", all(&went)), format!("Without {}", few(&went).to_lowercase())],
            _ => [all(&came), few(&came)],
        }
    }
    /// Nothing came with that one: something only went.
    pub fn only_less(&self, m: &Moment) -> bool {
        self.moments.iter().position(|n| n.at == m.at).is_some_and(|i| i + 1 < self.moments.len() && self.newer_in(i).is_empty())
    }
    /// Of the same changes one is another version than before: that one.
    fn newer_in(&self, i: usize) -> Vec<Part> {
        let (Some(now), before) = (self.moments.get(i), self.moments.get(i + 1)) else { return Vec::new() };
        now.list.iter().filter(|c| before.is_none_or(|b| !b.list.iter().any(|d| d.0 == c.0))).cloned().collect()
    }

    // ------------------------------------------------------------ the question

    pub fn asking(&self) -> bool {
        self.ask.is_some()
    }
    /// The question before the phone goes back: the box the whole system asks with, dark as this page (violet::faceplate::ask).
    pub fn question(&self, f: &Typography, app: &App) -> Option<Ask> {
        let i = self.chosen();
        let m = self.moments.get(i)?;
        let (day, sign) = (lower(&app.moment(i, m)), m.list.last().map_or("system".to_string(), |c| c.2.clone()));
        let ask = Ask::new(f, true, format!("Go back to {day}?"), &format!("{} Photos, notes and apps stay.", self.means(i)), "Not now", "Go back");
        Some(ask.sign(|cv, x, y, side, ink| p::sign(cv, &sign, x, y, side, 0.0, true, ink)))
    }

    /// What it takes to go back to the chosen moment.
    pub fn choice(&self) -> Option<(Choice, &Moment)> {
        let (now, m) = (self.moments.first()?, self.moments.get(self.chosen())?);
        let list = ships::built(&m.list);
        let build = (!same(&list, &ships::built(&now.list))).then(|| list.into_iter().map(|c| c.0).collect());
        Some((Choice { build, worn: ships::of(&m.list) }, m))
    }
    /// What was on in the moment that began `at`: a system for it is on its way.
    pub fn worn_at(&self, at: &str) -> Option<Vec<Form>> {
        self.moments.iter().find(|m| m.at.to_string() == at).map(|m| ships::of(&m.list))
    }

    /// What going back to moment `i` takes away and brings back, in words.
    pub fn means(&self, i: usize) -> String {
        let (Some(now), Some(then)) = (self.moments.first(), self.moments.get(i)) else { return String::new() };
        let lost = |a: &Moment, b: &Moment| a.list.iter().rev().filter(|c| !b.list.iter().any(|d| d.0.repo == c.0.repo)).map(|c| c.1.clone()).collect::<Vec<_>>();
        let (gone, back) = (lost(now, then), lost(then, now));
        let comes = |all: &[String]| if all.len() == 1 { "comes back" } else { "come back" };
        let goes = match gone.len() {
            0 => String::new(),
            1 => format!("{} goes", gone[0]),
            // (named as long as that is short: all of them stand in the list behind Time Machine)
            2 | 3 => format!("{} go", names(&gone)),
            n => format!("{} changes go", number(n)),
        };
        match (goes.is_empty(), names(&back)) {
            (true, b) if b.is_empty() => "The same changes, as they were then.".into(),
            (true, b) => format!("{b} {}.", comes(&back)),
            (_, b) if b.is_empty() => format!("{goes}."),
            (_, b) => format!("{goes}, {b} {}.", comes(&back)),
        }
    }
}

pub fn names(list: &[String]) -> String {
    match list {
        [] => String::new(),
        [a] => a.clone(),
        [a, b] => format!("{a} and {b}"),
        [a, b, c] => format!("{a}, {b} and {c}"),
        [a, b, c, d] => format!("{a}, {b}, {c} and {d}"),
        [a, b, c, rest @ ..] => format!("{a}, {b}, {c} and {} more", rest.len()),
    }
}

/// A number at the beginning of a sentence.
fn number(n: usize) -> String {
    const WORDS: [&str; 13] = ["No", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Ten", "Eleven", "Twelve"];
    WORDS.get(n).map_or(n.to_string(), |w| w.to_string())
}

/// "Yesterday, 21:40" inside a sentence.
pub fn lower(day: &str) -> String {
    let mut c = day.chars();
    match c.next() {
        Some(a) if day.starts_with("Today") || day.starts_with("Yesterday") => a.to_lowercase().chain(c).collect(),
        _ => day.to_string(),
    }
}

/// When the system that runs now began, as far as the phone knows: Home notes it (home/src/changed.rs).
pub fn began(id: &str) -> i64 {
    let kept = violet::sys("get osstore.began");
    // (Home writes it as ID:SECONDS, 0 until it knows what time it is; ../../home/src/changed.rs)
    let id = if id.is_empty() { "own" } else { id };
    kept.trim().split_once(':').filter(|(k, _)| *k == id).and_then(|(_, at)| at.parse().ok()).filter(|at| *at > 0).unwrap_or_else(now)
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// The day a system that is on its way is from, for the page's title.
pub fn title(app: &App, i: usize) -> String {
    app.time.moments.get(i).map(|m| lower(&app.moment(i, m))).unwrap_or_default()
}

#[cfg(test)]
pub mod tests {
    use super::*;

    fn at(at: i64, names: &[&str]) -> Moment {
        Moment { at, list: names.iter().map(|n| (Ref { repo: format!("a/{}", n.to_lowercase()), commit: "c".repeat(40) }, n.to_string(), "dots".into())).collect() }
    }

    /// Now with Snow and Night; a day ago Night; ten days ago Droplet; twenty as it came.
    pub fn some() -> Time {
        let d = 86_400;
        let mut t = Time::default();
        t.fill(vec![at(20 * d, &["Night", "Snow"]), at(19 * d, &["Night"]), at(10 * d, &["Droplet"]), at(0, &[])]);
        t
    }

    #[test]
    fn a_moment_is_kept_as_a_line_and_read_again() {
        let m = at(1_766_500_000, &["Snow \"fall\"", "Night"]);
        assert_eq!(read(line(&m).trim()), Some(m));
        assert_eq!(read("nothing"), None);
    }

    #[test]
    fn the_same_list_is_no_new_moment() {
        let mut t = Time::default();
        let mut had = Installed::default();
        assert!(t.learn(&had, 100, 100), "the first: Violet as it came");
        had.id = "another base".into();
        assert!(!t.learn(&had, 200, 200), "a new Violet under the same changes");
        assert!(t.learn(&had, 900, 900) && t.moments().len() == 1 && t.moments()[0].at == 900, "the hour, once the phone knows it");
        had.changes.push(crate::data::Kept { at: Ref { repo: "a/snow".into(), commit: "1".into() }, name: "Snow".into(), ..Default::default() });
        assert!(t.learn(&had, 1300, 1300));
        assert_eq!((t.moments().len(), t.since("A/Snow"), t.since("a/rain")), (2, Some(1300), None));
    }

    #[test]
    fn what_ran_while_the_store_was_closed_is_not_missing() {
        // it was open in Violet as it came, put Night on, and was not opened again until an update had come
        let mut t = Time::default();
        t.learn(&Installed::default(), 100, 100);
        assert!(t.catch_up(vec![at(100, &[]), at(900, &["Night"]), at(5000, &[])], Vec::new()));
        let shown = |t: &Time| t.moments().iter().map(|m| (m.at, m.list.len())).collect::<Vec<_>>();
        assert_eq!(shown(&t), [(5000, 0), (900, 1), (100, 0)]);
        assert_eq!(t.lost(&Installed::default()).map(|m| m.list[0].1.clone()), Some("Night".into()));
        assert!(!t.catch_up(vec![at(100, &[]), at(900, &["Night"]), at(5000, &[])], Vec::new()), "once");
        // put on and undone, before the phone knew what time it is
        assert!(t.catch_up(vec![at(5000, &[]), at(0, &["Snow"]), at(0, &[])], Vec::new()));
        assert_eq!(shown(&t), [(5002, 0), (5001, 1), (5000, 0), (900, 1), (100, 0)]);
        // all of it within a minute
        let mut t = Time::default();
        t.learn(&Installed::default(), 100, 100);
        assert!(t.catch_up(vec![at(101, &[]), at(130, &["Night"]), at(160, &[])], Vec::new()));
        assert_eq!(shown(&t), [(160, 0), (130, 1), (100, 0)]);
        // the first time, and with nothing written down
        let mut t = Time::default();
        assert!(t.catch_up(vec![at(7, &["Night"])], Vec::new()) && !t.catch_up(Vec::new(), Vec::new()));
        assert_eq!(shown(&t), [(7, 1)]);
    }

    #[test]
    fn a_new_violet_does_not_make_the_phone_forget() {
        let kept = |id: &str, names: &[&str]| Installed {
            id: id.into(),
            changes: names.iter().map(|n| crate::data::Kept { at: Ref { repo: format!("ann/{n}"), commit: "c".into() }, name: n.to_string(), ..Default::default() }).collect(),
        };
        let mut t = Time::default();
        t.learn(&kept("a", &["snow", "night"]), 100, 100);
        assert!(t.lost(&kept("a", &["snow", "night"])).is_none(), "they are on it");
        // Violet's own build says nothing of changes: an update came
        let new = Installed::default();
        t.learn(&new, 200, 200);
        assert_eq!(t.lost(&new).map(|m| m.list.len()), Some(2));
        // the store's own empty list: they were taken off here
        assert!(t.lost(&kept("e3b0c44298fc1c14", &[])).is_none());
    }

    /// The control center as somebody has put it together is a step of its own too, and going back puts back what stood in it then. (28 December 2026: "customize this bar by adding or removing controls from it".)
    #[test]
    fn what_stands_in_the_control_center_can_be_had_back() {
        use violet::{faceplate::look, shop::worn::CONTROLS};
        let _look = look::hold_worn();
        let wears = |what: &str| look::wear(look::settings_from(&[("controls", what)]));
        let now = |had: &mut Installed| had.wear(ships::kept(None));
        let (mut t, mut had) = (Time::default(), Installed::default());
        wears(look::USUAL);
        now(&mut had);
        t.learn(&had, 100, 100);
        assert!(had.own().next().is_none(), "as the phone comes it is no change");
        for (at, what) in [(500, "w+nd-L-S"), (900, "w+n-S")] {
            wears(what);
            now(&mut had);
            assert!(t.turned(&had, at) && had.own().map(|c| (c.name.as_str(), c.at.repo.as_str())).eq([("Your controls", format!("own.controls/{what}").as_str())]));
        }
        assert_eq!(t.moments().iter().map(|m| m.at).collect::<Vec<_>>(), [900, 500, 100]);
        // written down and read again, it is that still
        assert_eq!(read(line(&t.moments()[1]).trim()).as_ref(), Some(&t.moments()[1]));
        // there and back: nothing is built, and it is on
        for (n, what) in [(1, "w+nd-L-S"), (2, look::USUAL)] {
            t.start(n);
            let choice = t.choice().unwrap().0;
            let form = *choice.worn.iter().find(|f| f.key == CONTROLS).unwrap();
            assert_eq!((choice.build, form.value), (None, what));
            assert_eq!(look::put_on_by(look::look().settings.clone(), form.key, form.value, &mut |c| { assert_eq!(c, format!("set fp.controls {what}")); String::new() }).unwrap().controls, what);
        }
        // taken off in the list it is as the phone comes; and nothing that is no arrangement gets there
        assert_eq!(ships::without(&had.own().next().unwrap().at.repo).map(|f| f.value), Some(look::USUAL));
        assert!(ships::form("own.controls/no word").is_none() && ships::form("own.controls/").is_none() && ships::is("own.controls/w") && ships::built(&t.moments()[0].list).is_empty());
        look::wear(look::Settings::default());
    }

    /// An icon set is put on while the system runs: a moment of its own, which a restart, a new system and a new Violet leave where it is.
    #[test]
    fn an_icon_set_is_a_step_of_its_own_and_outlives_the_system() {
        let set = |n: &str| crate::data::Kept { at: Ref { repo: format!("icons/{n}"), commit: String::new() }, name: n.to_string(), ..Default::default() };
        let night = || crate::data::Kept { at: Ref { repo: "a/night".into(), commit: "c".repeat(40) }, name: "Night".into(), sign: "dots".into(), ..Default::default() };
        let shown = |t: &Time| t.moments().iter().map(|m| (m.at, m.list.iter().map(|c| c.1.clone()).collect::<Vec<_>>().join("+"))).collect::<Vec<_>>();
        let is = |t: &Time, want: &[(i64, &str)]| assert_eq!(shown(t), want.iter().map(|(a, n)| (*a, n.to_string())).collect::<Vec<_>>());
        let (mut t, mut had) = (Time::default(), Installed::default());
        t.learn(&had, 100, 100);
        had.wear(vec![set("loop")]);
        t.turned(&had, 500);
        had.wear(vec![set("crayon")]);
        t.turned(&had, 700);
        is(&t, &[(700, "crayon"), (500, "loop"), (100, "")]);
        assert_eq!((t.since("icons/crayon"), t.since("icons/loop"), t.means(1)), (Some(700), None, "crayon goes, loop comes back.".into()));
        // the store is opened again: the system still began at 100, and nothing is new
        assert!(!t.catch_up(vec![at(100, &[])], Vec::new()) && !t.learn(&had, 100, 900));
        t.turned(&had, 950);
        is(&t, &[(700, "crayon"), (500, "loop"), (100, "")]);
        // a change was built and the phone restarted: the icons are still on, and the change is what is newest
        had.changes.insert(0, night());
        let worn = parts(&had).pop().into_iter().collect();
        assert!(t.catch_up(vec![at(100, &[]), at(5000, &["Night"])], worn) && !t.learn(&had, 5000, 6000));
        is(&t, &[(5000, "crayon+Night"), (700, "crayon"), (500, "loop"), (100, "")]);
        // back to a day before it takes the Mac, and brings the icons of that day; where only the icons differ nothing is built
        let choice = |t: &mut Time, n: usize| {
            t.start(n);
            t.choice().unwrap().0
        };
        let worn = |icons: &str| violet::shop::worn::parts().map(|(k, own)| Form::of(k, if k == "iconTheme" { icons } else { own }).unwrap()).chain([ships::without("own.controls/w").unwrap()]).collect::<Vec<_>>();
        assert_eq!(choice(&mut t, 2), Choice { build: Some(Vec::new()), worn: worn("loop") });
        assert_eq!((t.worn_at("500"), t.worn_at("100"), t.worn_at("1")), (Some(worn("loop")), Some(worn("rough")), None));
        had.wear(Vec::new());
        t.turned(&had, 7000);
        is(&t, &[(7000, "Night"), (5000, "crayon+Night"), (700, "crayon"), (500, "loop"), (100, "")]);
        assert_eq!(choice(&mut t, 1), Choice { build: None, worn: worn("crayon") });
        // a new Violet comes without Night. The icons are none of what is missing
        let mut new = Installed::default();
        new.wear(vec![set("loop")]);
        assert!(t.catch_up(vec![at(100, &[]), at(5000, &["Night"]), at(8000, &[])], parts(&new)));
        is(&t, &[(8000, "loop"), (7000, "Night"), (5000, "crayon+Night"), (700, "crayon"), (500, "loop"), (100, "")]);
        new.wear(Vec::new());
        t.turned(&new, 8100);
        assert_eq!(t.lost(&new).map(|m| m.list.iter().map(|c| c.1.clone()).collect::<Vec<_>>()), Some(vec!["Night".to_string()]));
        // with no change ever built, taking the icons off is no loss
        let mut t = Time::default();
        t.learn(&Installed::default(), 100, 100);
        t.turned(&new, 200);
        had = Installed::default();
        had.wear(vec![set("loop")]);
        t.turned(&had, 300);
        t.turned(&Installed::default(), 400);
        assert!(t.moments().len() == 3 && t.lost(&Installed::default()).is_none());
    }

    /// Each part of the phone is another step, and one day has a form for all of them.
    #[test]
    fn a_slim_control_center_and_an_icon_set_are_two_steps_and_a_day_brings_both() {
        let one = |repo: &str| crate::data::Kept { at: Ref { repo: repo.into(), commit: String::new() }, name: repo.rsplit('/').next().unwrap().into(), ..Default::default() };
        let (mut t, mut had) = (Time::default(), Installed::default());
        t.learn(&had, 100, 100);
        for (at, on) in [(200, vec!["own.control/slim"]), (300, vec!["icons/loop", "own.control/slim"]), (400, vec!["icons/loop"])] {
            had.wear(on.into_iter().map(one).collect());
            assert!(t.turned(&had, at));
        }
        assert_eq!(t.moments().iter().map(|m| (m.at, m.list.iter().map(|c| c.1.as_str()).collect::<Vec<_>>().join("+"))).collect::<Vec<_>>(), [(400, "loop".to_string()), (300, "slim+loop".into()), (200, "slim".into()), (100, String::new())]);
        let on = |t: &mut Time, n: usize| {
            t.start(n);
            let c = t.choice().unwrap().0;
            assert!(c.build.is_none(), "nothing for the Mac");
            c.worn.iter().take(5).map(|f| f.value).collect::<Vec<_>>()
        };
        assert_eq!([on(&mut t, 1), on(&mut t, 2), on(&mut t, 3)], [["loop", "slim", "side", "called", "black"], ["rough", "slim", "side", "called", "black"], ["rough", "hill", "side", "called", "black"]]);
        assert_eq!((t.since("own.control/slim"), t.since("icons/loop"), t.means(1)), (None, Some(300), "slim comes back.".into()));
    }

    /// Whoever had the plant that grew while Violet made something, until the phone had it no more (27 December), has a Time Machine without it: no moment in which nothing else
    /// was another, no name of it, and nothing the Mac would be asked for. The setting is there still, and nobody minds it.
    #[test]
    fn a_phone_that_had_the_plant_has_a_time_machine_without_it() {
        let _look = violet::faceplate::look::hold_worn();
        let part = |repo: &str, name: &str| (Ref { repo: repo.into(), commit: String::new() }, name.to_string(), String::new());
        let (plant, slim, snow) = (part("own.makes/plant", "Plant"), part("own.control/slim", "Slim"), part("ann/snow", "Snow"));
        let mut t = Time::default();
        t.fill([(500, vec![slim.clone(), plant.clone(), snow.clone()]), (400, vec![slim.clone(), plant.clone()]), (300, vec![slim.clone()]), (200, vec![plant.clone()]), (100, vec![])].map(|(at, list)| Moment { at, list }).into());
        assert_eq!(t.moments().iter().map(|m| (m.at, m.list.iter().map(|c| c.1.as_str()).collect::<Vec<_>>().join("+"))).collect::<Vec<_>>(), [(500, "Slim+Snow".to_string()), (300, "Slim".into()), (100, String::new())]);
        assert!(ships::is("own.makes/plant") && ships::built(&[plant]).is_empty() && ships::form("own.makes/plant").is_none());
        let stored = violet::faceplate::look::settings_from(&[("grows", "plant")]);
        assert_eq!(stored, violet::faceplate::look::Settings::default());
        // (one that never had it is as it was)
        let as_it_was = vec![Moment { at: 300, list: vec![slim] }, Moment { at: 100, list: vec![] }];
        t.fill(as_it_was.clone());
        assert_eq!(t.moments(), as_it_was);
    }

    /// Each line of the wheel is called by what came, or by what went where nothing came: no two that follow each other by the same thing.
    #[test]
    fn a_state_is_called_by_what_came_or_went() {
        let mut t = Time::default();
        t.fill(vec![at(8, &["Snow", "Slim", "Drop"]), at(7, &["Snow"]), at(6, &["Snow", "Thread"]), at(5, &["Snow", "Pebble"]), at(4, &["Pebble"]), at(3, &[]), at(2, &["Old"]), at(1, &["Old", "Moon", "Sun"])]);
        assert_eq!((0..8).map(|n| t.called(n)[0].clone()).collect::<Vec<_>>(), ["Slim and Drop", "Without Thread", "Thread", "Snow", "Pebble", "Without Old", "Without Moon and Sun", "Old, Moon and Sun"]);
        assert_eq!([0, 1, 6, 7].map(|n| t.called(n)[1].clone()), ["Two changes", "", "Without two changes", "Three changes"].map(String::from), "in few words, where there are several");
        t.fill(vec![at(4, &[]), at(3, &["Snow", "Moon"]), at(2, &["Snow", "Moon"]), at(1, &[])]);
        t.moments[1].list[0].0.commit = "d".repeat(40);
        assert_eq!([0, 1, 3].map(|n| t.called(n)[0].clone()), ["Violet as it came", "Snow", "Violet as it came"].map(String::from), "all of them off; a newer one; the first there was");
    }

    #[test]
    fn going_back_says_what_goes_and_what_comes_back() {
        let t = some();
        assert_eq!(t.means(1), "Snow goes.");
        assert_eq!(t.means(2), "Snow and Night go, Droplet comes back.");
        assert_eq!(t.means(3), "Snow and Night go.");
        assert_eq!((lower("Yesterday, 21:40"), lower("9 May")), ("yesterday, 21:40".into(), "9 May".into()));
        let mut t = Time::default();
        t.fill(vec![at(9, &["Springy apps", "Snowfall", "Droplet volume", "Night"]), at(8, &["Warm paper"]), at(7, &[])]);
        assert_eq!(t.means(2), "Four changes go.");
        assert_eq!(t.means(1), "Four changes go, Warm paper comes back.");
        let many: Vec<String> = ["A", "B", "C", "D", "E", "F"].map(String::from).to_vec();
        assert_eq!((names(&many).as_str(), number(6).as_str(), number(20).as_str()), ("A, B, C and 3 more", "Six", "20"));
    }
}
