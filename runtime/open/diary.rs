//! What the phone was used for, kept on it for its owner: My Violet shows it (`diary` in /dev/violet/sys).
//!
//!   /data/.diary, a line of text each, at most MOST bytes:
//!     d DAY NAME:SECONDS ...    the apps that were in front that day, on a lit and open phone (the last DAYS days)
//!     c DAY P,P,,P ...          the charge in each half hour of that day, empty where nobody looked (the day and the one before)
//!     a NAME BY BY N FIRST LAST an app that was put on the phone: by whom first and last (v Violet, s the App Store, c a cable), how
//!                               many versions, the first one's time and the last's
//!     e TIME WHAT BY NAME       what became of an app: + it came, * it changed, - it went (the last EVENTS)
//!     m TIME                    a Mac has been paired since then (0: it was before anybody looked)
//!
//! A day is the phone's own, by its clock and city (tz.rs); a time is seconds since 1970. Nothing is put down for a day before the
//! clock was set: what was used until then waits, and is that day's.
//!
//! It stays on the phone. No app can reach the file (a dot name in /data: decide.rs `path_rule`), the cable cannot ask for it
//! (mod.rs `usb_requests` has its own short list), and the answer goes only to an app of the image with `phone-data`, which is
//! refused to one that has the network (decide.rs `ask`). What a deleted app was used for goes with the app.
use super::{Files, Runtime};
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write as _;

pub const FILE: &str = "/data/.diary";
/// How many days are kept, apps a day, and things that became of apps.
const DAYS: usize = 14;
const A_DAY: usize = 20;
const EVENTS: usize = 96;
/// As many as can be installed (appstore.rs `ENTRIES`), and one that may come back.
const APPS: usize = 32;
/// The file's largest size: the oldest day goes first.
const MOST: usize = 12 << 10;
/// It looks once a second, and writes what it saw after this long, or when the screen goes off.
const LOOKS: u64 = 1_000_000_000;
const WRITES: u64 = 300_000_000_000;
/// Between two looks an app was in front for no longer than this (the phone slept, or the loop was held up).
const LONGEST: u64 = 2_000_000_000;
const SLOTS: usize = 48;
const NONE: u8 = 255;

/// Who put an app on the phone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hand {
    /// Violet built it on the Mac.
    Violet,
    Store,
    /// A computer, over the cable.
    #[default]
    Cable,
}
impl Hand {
    fn letter(self) -> char {
        match self {
            Hand::Violet => 'v',
            Hand::Store => 's',
            Hand::Cable => 'c',
        }
    }
    fn of(word: &str) -> Option<Hand> {
        Some(match word {
            "v" => Hand::Violet,
            "s" => Hand::Store,
            "c" => Hand::Cable,
            _ => return None,
        })
    }
}

/// What the clock says: the phone's own day (since 1 January 1970), the half hour of it, and seconds since 1970.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Clock {
    pub day: u32,
    pub slot: u8,
    pub unix: u32,
}
impl Clock {
    pub fn at(utc: i64, city: usize) -> Clock {
        let local = utc + super::tz::offset_secs(city, utc);
        Clock { day: local.div_euclid(86_400).max(0) as u32, slot: (local.rem_euclid(86_400) / 1800) as u8, unix: utc.max(0) as u32 }
    }
}

/// What is to be seen at one look.
#[derive(Clone, Copy, Debug, Default)]
pub struct Seen {
    /// None: nobody has set the clock since the start.
    pub clock: Option<Clock>,
    /// The screen is on, and nothing of the system's (a lock, a question) is over the app.
    pub open: bool,
    pub charge: Option<u8>,
    pub paired: Option<bool>,
}

struct Day {
    day: u32,
    used: Vec<(String, u32)>,
}
struct App {
    name: String,
    first_by: Hand,
    by: Hand,
    versions: u16,
    first: u32,
    last: u32,
}
struct Event {
    at: u32,
    what: char,
    by: Hand,
    name: String,
}

#[derive(Default)]
pub struct Diary {
    /// The earliest first. Day 0 is the one of which nobody knows yet which it is.
    days: Vec<Day>,
    charge: Vec<(u32, [u8; SLOTS])>,
    apps: Vec<App>,
    events: Vec<Event>,
    mac: Option<u32>,
    /// Who puts on the phone what is put on it now (device.rs, around an install).
    pub hand: Hand,
    clock: Clock,
    /// The app in front at the last look, and when that was; what of a second is left over.
    front: String,
    looked: u64,
    rest: u64,
    open: bool,
    /// Read from the file. Not written over one that could not be read. `fresh`: there was none.
    loaded: bool,
    broken: bool,
    fresh: bool,
    changed: bool,
    /// Something became of an app: written at the next look.
    soon: bool,
    written: u64,
}

impl Diary {
    fn seconds(&mut self, day: u32, name: &str, seconds: u32) {
        let at = match self.days.iter().position(|d| d.day == day) {
            Some(at) => at,
            None => {
                let at = self.days.iter().position(|d| d.day > day).unwrap_or(self.days.len());
                self.days.insert(at, Day { day, used: Vec::new() });
                at
            }
        };
        let used = &mut self.days[at].used;
        match used.iter_mut().find(|u| u.0 == name) {
            Some(u) => u.1 = u.1.saturating_add(seconds),
            None => {
                if used.len() >= A_DAY {
                    // (the one that was used least)
                    if let Some(least) = (0..used.len()).min_by_key(|&n| used[n].1) {
                        used.remove(least);
                    }
                }
                used.push((String::from(name), seconds));
            }
        }
        while self.days.len() > DAYS {
            self.days.remove(0);
        }
    }

    /// The clock was set: what waited is this day's.
    fn known(&mut self, clock: Clock) {
        if let Some(at) = self.days.iter().position(|d| d.day == 0) {
            for (name, seconds) in self.days.remove(at).used {
                self.seconds(clock.day, &name, seconds);
            }
        }
        for a in &mut self.apps {
            if a.first == 0 { a.first = clock.unix; }
            if a.last == 0 { a.last = clock.unix; }
        }
        for e in self.events.iter_mut().filter(|e| e.at == 0) {
            e.at = clock.unix;
        }
    }

    /// One look: `front` is the app on the screen, if one is.
    fn look(&mut self, now: u64, seen: Seen, front: Option<&str>) {
        let past = if self.looked == 0 { 0 } else { now.saturating_sub(self.looked).min(LONGEST) };
        self.looked = now;
        // (what was in front at the last look was there until now)
        if !self.front.is_empty() {
            self.rest += past;
            let whole = (self.rest / 1_000_000_000) as u32;
            if whole > 0 {
                self.rest %= 1_000_000_000;
                let name = core::mem::take(&mut self.front);
                self.seconds(self.clock.day, &name, whole);
                self.front = name;
                self.changed = true;
            }
        }
        let front = front.unwrap_or("");
        if self.front != front {
            self.front = String::from(front);
        }
        if let Some(clock) = seen.clock {
            if self.clock.day == 0 {
                self.known(clock);
                self.changed = true;
            }
            self.clock = clock;
        }
        if let (Some(p), true) = (seen.charge.filter(|p| *p <= 100), self.clock.day != 0) {
            let day = self.clock.day;
            if !self.charge.iter().any(|c| c.0 == day) {
                self.charge.push((day, [NONE; SLOTS]));
                while self.charge.len() > 2 {
                    self.charge.remove(0);
                }
            }
            if let Some(at) = self.charge.iter_mut().find(|c| c.0 == day).and_then(|c| c.1.get_mut(self.clock.slot as usize)) {
                self.changed |= *at != p;
                *at = p;
            }
        }
        match (seen.paired, self.mac) {
            (Some(true), None) => {
                // (one that is paired already when the diary begins was so before anybody looked)
                self.mac = Some(if self.fresh { 0 } else { self.clock.unix });
                self.changed = true;
            }
            (Some(false), Some(_)) => {
                self.mac = None;
                self.changed = true;
            }
            _ => {}
        }
        self.fresh &= seen.paired.is_none();
        // (the screen goes off: nobody knows for how long)
        self.soon |= self.open && !seen.open;
        self.open = seen.open;
    }

    /// App `name` is on the phone now: `hand` put it there.
    fn put(&mut self, name: &str) {
        let (at, by) = (self.clock.unix, self.hand);
        let new = !self.apps.iter().any(|a| a.name == name);
        if new {
            if self.apps.len() >= APPS {
                self.apps.remove(0);
            }
            self.apps.push(App { name: String::from(name), first_by: by, by, versions: 0, first: at, last: at });
        }
        if let Some(a) = self.apps.iter_mut().find(|a| a.name == name) {
            a.versions = a.versions.saturating_add(1);
            (a.by, a.last) = (by, at);
        }
        self.event(if new { '+' } else { '*' }, by, name);
    }
    /// It was deleted. What it was used for stays until `forget`: it may come back.
    fn went(&mut self, name: &str) {
        let by = self.apps.iter().find(|a| a.name == name).map_or(self.hand, |a| a.by);
        self.event('-', by, name);
    }
    /// It came back: it never went.
    pub fn back(&mut self, name: &str) {
        if let Some(at) = self.events.iter().rposition(|e| e.what == '-' && e.name == name) {
            self.events.remove(at);
            (self.changed, self.soon) = (true, true);
        }
    }
    /// It is gone for good, and what it was used for with it.
    pub fn forget(&mut self, name: &str) {
        self.apps.retain(|a| a.name != name);
        for d in &mut self.days {
            d.used.retain(|u| u.0 != name);
        }
        self.days.retain(|d| !d.used.is_empty());
        (self.changed, self.soon) = (true, true);
    }
    fn event(&mut self, what: char, by: Hand, name: &str) {
        if self.events.len() >= EVENTS {
            self.events.remove(0);
        }
        self.events.push(Event { at: self.clock.unix, what, by, name: String::from(name) });
        (self.changed, self.soon) = (true, true);
    }

    // ------------------------------------------------------------ the file

    /// Its lines, the oldest day left out as often as it takes to stay under MOST.
    fn text(&self) -> String {
        let mut from = 0;
        loop {
            let s = self.lines(from);
            if s.len() <= MOST || from >= self.days.len() {
                return s;
            }
            from += 1;
        }
    }
    fn lines(&self, from: usize) -> String {
        let mut s = String::new();
        for d in &self.days[from..] {
            let _ = write!(s, "d {}", d.day);
            for (name, seconds) in &d.used {
                let _ = write!(s, " {name}:{seconds}");
            }
            s.push('\n');
        }
        for (day, slots) in &self.charge {
            let _ = write!(s, "c {day} ");
            for (n, p) in slots.iter().enumerate() {
                if n > 0 {
                    s.push(',');
                }
                if *p != NONE {
                    let _ = write!(s, "{p}");
                }
            }
            s.push('\n');
        }
        for a in &self.apps {
            let _ = writeln!(s, "a {} {} {} {} {} {}", a.name, a.first_by.letter(), a.by.letter(), a.versions, a.first, a.last);
        }
        for e in &self.events {
            let _ = writeln!(s, "e {} {} {} {}", e.at, e.what, e.by.letter(), e.name);
        }
        if let Some(at) = self.mac {
            let _ = writeln!(s, "m {at}");
        }
        s
    }
    /// What the file holds; a line that is none is passed over.
    fn read(&mut self, text: &str) {
        fn number<T: core::str::FromStr>(w: Option<&str>) -> Option<T> {
            w.and_then(|w| w.parse().ok())
        }
        let named = |w: Option<&str>| w.filter(|n| super::appstore::valid_name(n)).map(String::from);
        for line in text.lines() {
            let mut w = line.split(' ');
            match w.next() {
                Some("d") => {
                    let Some(day) = number::<u32>(w.next()).filter(|d| *d != 0) else { continue };
                    for (name, seconds) in w.filter_map(|u| u.split_once(':')) {
                        if let (Some(name), Some(seconds)) = (named(Some(name)), number(Some(seconds))) {
                            self.seconds(day, &name, seconds);
                        }
                    }
                }
                Some("c") => {
                    let (Some(day), Some(list)) = (number(w.next()), w.next()) else { continue };
                    let mut slots = [NONE; SLOTS];
                    for (at, p) in slots.iter_mut().zip(list.split(',')) {
                        *at = number::<u8>(Some(p)).filter(|p| *p <= 100).unwrap_or(NONE);
                    }
                    if self.charge.len() < 2 {
                        self.charge.push((day, slots));
                    }
                }
                Some("a") => {
                    let (name, first_by, by) = (named(w.next()), w.next().and_then(Hand::of), w.next().and_then(Hand::of));
                    if let (Some(name), Some(first_by), Some(by), Some(versions), Some(first), Some(last)) = (name, first_by, by, number(w.next()), number(w.next()), number(w.next())) {
                        if self.apps.len() < APPS && !self.apps.iter().any(|a| a.name == name) {
                            self.apps.push(App { name, first_by, by, versions, first, last });
                        }
                    }
                }
                Some("e") => {
                    let (at, what, by, name) = (number(w.next()), w.next().and_then(|w| w.chars().next()), w.next().and_then(Hand::of), named(w.next()));
                    if let (Some(at), Some(what @ ('+' | '*' | '-')), Some(by), Some(name)) = (at, what, by, name) {
                        if self.events.len() < EVENTS {
                            self.events.push(Event { at, what, by, name });
                        }
                    }
                }
                Some("m") => self.mac = number(w.next()),
                _ => {}
            }
        }
    }
    fn load(&mut self, fs: &Files) {
        if self.loaded {
            return;
        }
        match fs.with(FILE, |d| String::from_utf8_lossy(d).into_owned()) {
            Some(text) => self.read(&text),
            None => {
                #[cfg(all(target_os = "none", target_arch = "aarch64"))]
                let absent = fs.absent(FILE);
                #[cfg(not(all(target_os = "none", target_arch = "aarch64")))]
                let absent = fs.stat(FILE).is_none();
                // (it is there and cannot be read: this start looks on, and writes nothing over it)
                (self.broken, self.fresh) = (!absent, absent);
            }
        }
        self.loaded = true;
    }
}

impl Runtime {
    /// Is it time to look again? (Asked on every pass of the loop.)
    pub fn diary_due(&self, now: u64) -> bool {
        now.saturating_sub(self.diary.looked) >= LOOKS
    }
    /// One look at what is in front, what the charge is and whether a Mac is paired. /data is open.
    pub fn diary_look(&mut self, now: u64, seen: Seen) {
        self.diary.load(&self.fs);
        // (Home is what lies between the apps, and is none)
        let front = self.foreground.filter(|f| self.focused && seen.open && self.home != Some(*f));
        let front = front.and_then(|f| self.apps[f].as_ref()).map(|a| a.owner.as_str()).filter(|n| super::appstore::valid_name(n));
        self.diary.look(now, seen, front);
        let d = &mut self.diary;
        let late = now.saturating_sub(d.written) >= WRITES;
        if d.changed && !d.broken && d.clock.day != 0 && (d.soon || late) {
            (d.changed, d.soon, d.written) = (false, false, now);
            let (text, unix) = (d.text(), d.clock.unix);
            if !self.fs.replace(FILE, text.as_bytes(), unix) {
                // (again with the next one)
                self.diary.changed = true;
            }
        }
    }
    /// App `name` was put on the phone, changed or deleted (device.rs `finish_app_change`): it is `there` now or it is not.
    pub fn diary_app(&mut self, name: &str, there: bool) {
        // (the 32-bit emulator's image keeps none: its catalog has one window of 1 MiB)
        if cfg!(small_catalog) || !super::appstore::valid_name(name) {
            return;
        }
        self.diary.load(&self.fs);
        if there { self.diary.put(name) } else { self.diary.went(name) }
    }
    /// It is away for good: so is what it was used for.
    pub fn diary_forget(&mut self, name: &str) {
        if cfg!(small_catalog) {
            return;
        }
        self.diary.load(&self.fs);
        self.diary.forget(name);
    }
    /// `diary`: "today DAY TIME" (0 0 while nobody has set the clock) and the file's lines as they stand now.
    pub fn diary_text(&mut self) -> String {
        self.diary.load(&self.fs);
        let d = &self.diary;
        let mut s = alloc::format!("today {} {}\n", d.clock.day, d.clock.unix);
        s.push_str(&d.text());
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u64 = 1_000_000_000;
    fn at(day: u32, slot: u8) -> Seen {
        Seen { clock: Some(Clock { day, slot, unix: day * 86_400 + u32::from(slot) * 1800 }), open: true, charge: None, paired: Some(false) }
    }
    fn used(d: &Diary, day: u32, name: &str) -> u32 {
        d.days.iter().find(|x| x.day == day).and_then(|x| x.used.iter().find(|u| u.0 == name)).map_or(0, |u| u.1)
    }

    /// The time an app was in front is that app's, from look to look; a phone that slept was not used.
    #[test]
    fn the_time_in_front_is_put_down_by_app_and_day() {
        let mut d = Diary::default();
        let mut now = S;
        d.look(now, at(20_812, 20), Some("notes"));
        for _ in 0..90 {
            now += S;
            d.look(now, at(20_812, 20), Some("notes"));
        }
        now += S;
        d.look(now, at(20_812, 20), Some("maps"));
        now += S / 2;
        d.look(now, at(20_812, 20), Some("maps"));
        now += S / 2;
        d.look(now, at(20_812, 20), None);
        now += 3600 * S;
        d.look(now, at(20_812, 22), None);
        assert_eq!((used(&d, 20_812, "notes"), used(&d, 20_812, "maps")), (91, 1));
        // an hour between two looks with the app in front: the phone slept, two seconds at most
        d.look(now, at(20_812, 22), Some("notes"));
        now += 3600 * S;
        d.look(now, at(20_812, 24), Some("notes"));
        assert_eq!(used(&d, 20_812, "notes"), 93);
        // and the next day is another one
        for _ in 0..5 {
            now += S;
            d.look(now, at(20_813, 0), Some("notes"));
        }
        assert_eq!((used(&d, 20_812, "notes"), used(&d, 20_813, "notes")), (94, 4), "the first second was the evening's");
    }

    /// Before the clock is set nobody knows the day: what was used waits, and what became of an app too.
    #[test]
    fn what_was_before_the_clock_is_that_days() {
        let mut d = Diary::default();
        let blind = Seen { clock: None, ..at(0, 0) };
        for n in 1..=11 {
            d.look(n * S, blind, Some("notes"));
        }
        d.hand = Hand::Store;
        d.put("tide");
        assert_eq!(used(&d, 0, "notes"), 10);
        assert!(d.lines(0).contains("e 0 + s tide\n"));
        d.look(12 * S, at(20_812, 20), Some("notes"));
        assert_eq!((used(&d, 0, "notes"), used(&d, 20_812, "notes")), (0, 11));
        let t = 20_812 * 86_400 + 36_000;
        assert_eq!(d.lines(0), alloc::format!("d 20812 notes:11\na tide s s 1 {t} {t}\ne {t} + s tide\n"));
    }

    /// The charge stands in its half hour, the last there was; a day later the first of three days is gone.
    #[test]
    fn the_charge_of_two_days() {
        let mut d = Diary::default();
        for (day, slot, p) in [(100, 0, 90), (100, 0, 89), (100, 2, 80), (101, 47, 40), (102, 1, 39)] {
            d.look(S, Seen { charge: Some(p), ..at(day, slot) }, None);
        }
        assert_eq!(d.charge.iter().map(|c| c.0).collect::<Vec<_>>(), [101, 102]);
        let mut d = Diary::default();
        for (slot, p) in [(0, 90), (0, 89), (2, 80), (3, 101)] {
            d.look(S, Seen { charge: Some(p), ..at(100, slot) }, None);
        }
        assert!(d.lines(0).starts_with("c 100 89,,80,,,"));
    }

    /// Made, changed, deleted, back again, and gone for good with its time.
    #[test]
    fn what_became_of_an_app() {
        let mut d = Diary::default();
        d.look(S, at(100, 0), Some("tide"));
        d.look(3 * S, at(100, 0), Some("tide"));
        d.hand = Hand::Violet;
        d.put("tide");
        d.look(4 * S, at(101, 0), None);
        d.put("tide");
        d.went("tide");
        assert!(d.lines(0).ends_with("a tide v v 2 8640000 8726400\ne 8640000 + v tide\ne 8726400 * v tide\ne 8726400 - v tide\n"));
        d.back("tide");
        assert!(d.lines(0).ends_with("e 8726400 * v tide\n"));
        d.went("tide");
        assert_eq!(used(&d, 100, "tide"), 3);
        d.forget("tide");
        assert_eq!(d.lines(0), "e 8640000 + v tide\ne 8726400 * v tide\ne 8726400 - v tide\n", "that it was there is still known, not what it was used for");
    }

    /// The Mac: since when it is paired, unless that was before anybody looked; unpaired, nothing.
    #[test]
    fn since_when_a_mac_is_paired() {
        let mut d = Diary::default();
        d.look(S, at(100, 0), None);
        assert_eq!(d.mac, None);
        d.look(2 * S, Seen { paired: Some(true), ..at(100, 4) }, None);
        d.look(3 * S, Seen { paired: Some(true), ..at(105, 4) }, None);
        assert_eq!(d.mac, Some(100 * 86_400 + 7200));
        d.look(4 * S, Seen { paired: None, ..at(105, 4) }, None);
        assert!(d.mac.is_some(), "nobody knows yet");
        d.look(5 * S, at(105, 4), None);
        assert_eq!(d.mac, None);
        // paired already when the diary begins
        let mut d = Diary { fresh: true, ..Default::default() };
        d.look(S, Seen { paired: None, ..at(100, 0) }, None);
        d.look(2 * S, Seen { paired: Some(true), ..at(100, 0) }, None);
        assert_eq!(d.mac, Some(0));
    }

    /// Written and read it is the same; it stays small whatever is used; what is no line is passed over.
    #[test]
    fn it_stays_small_and_is_read_as_it_was_written() {
        let mut d = Diary::default();
        d.hand = Hand::Violet;
        for day in 1000..1040u32 {
            for n in 0..30u32 {
                d.seconds(day, &alloc::format!("a-name-of-23-letters-{n:02}"), 10_000 + n);
            }
        }
        for n in 0..300 {
            d.put(&alloc::format!("app{}", n % 40));
        }
        for slot in 0..48 {
            d.look(S, Seen { charge: Some(100), paired: Some(true), ..at(1039, slot) }, None);
        }
        assert_eq!((d.days.len(), d.events.len(), d.apps.len()), (DAYS, EVENTS, APPS));
        assert_eq!(d.days[13].used.len(), A_DAY);
        let text = d.text();
        assert!(text.len() <= MOST, "{} bytes", text.len());
        assert!(text.contains("d 1039 ") && text.contains("c 1039 100,100"));
        let mut again = Diary::default();
        again.read(&text);
        assert_eq!(again.text(), text);
        let mut odd = Diary::default();
        odd.read("d x notes:1\nd 5 ../x:3 notes:9 maps:-1\nc 5 101,20,x\na A v v 1 2 3\na ok s v 1 2 3\ne 1 ? v ok\ne 1 + v ok\nzz\n\n");
        assert_eq!(odd.text(), alloc::format!("d 5 notes:9\nc 5 ,20{}\na ok s v 1 2 3\ne 1 + v ok\n", ",".repeat(46)));
    }
}
