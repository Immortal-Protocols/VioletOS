//! (24 Dec) What the OS Store changed, said once on Home after the restart that brought it: "Droplet volume is
//! on" and Undo, in the place of the agent's key (the design's screen 16, companion/mac/taste/os-store version 6).
//!
//! The Agent writes what the next start is for (`osstore.next`, its store.rs); the system says itself what it is
//! made of (/etc/violet-changes.json, tools/os_store.py). Only when the two agree is anything said, so a system
//! that did not start is never announced. `osstore.began` is since when this one runs, for Time Machine.
//!
//! Home is there in every system that runs, the store may not be opened in one for weeks: so Home writes down which ran
//! (`SYSTEMS`) and tells the store at each start. A new VioletOS brings no changes with it; Home then says "Violet is new,
//! without Night" and leads to where it is put back.
//!
//! Where the phone has a top edge that speaks it is said there (`said`); this file's own capsule is for one without.
//!
//! No change from the store may touch this file (tools/os_store.py `GUARDED`): it is a way back.
use std::time::{Duration, Instant};

use violet::faceplate::{self as fp, dark, marks, studio as st, Style, Typography, SCALE};
use violet::shop::worn::{self, Form, Tried, Word};
use violet::{agent::{quote, Json}, top::{Say, With}, Canvas, Color, Rect};

const SYSTEM: &str = "/etc/violet-changes.json";
const COMMIT: &str = "/etc/violet-commit";
const ASK: &str = "/tmp/.osstore.ask";
/// When this is there the store opens on what it says: what is missing since a new Violet, or all that is on the phone.
const SHOW: &str = "/tmp/.osstore.show";
/// The systems that ran here, the newest last, and the same for the store (its time.rs).
const SYSTEMS: &str = "/data/home.systems";
const TELL: &str = "/tmp/.osstore.systems";
const MOST: usize = 12;
/// It goes by itself; Remove and Time Machine are in the store for later.
const STANDS: Duration = Duration::from_secs(30);
/// What is missing since an update is said for longer: its owner may not be looking.
const WAITS: Duration = Duration::from_secs(300);

const BLACK: Color = 0xFF00_0000;
const WHITE: Color = 0xFFFF_FFFF;
const SOFT: Color = dark::SECOND;
const KEY: Color = dark::KEY;
const KEY_PRESSED: Color = dark::DOWN;

#[derive(Clone, Debug, PartialEq)]
pub struct Changed {
    pub title: String,
    pub line: String,
    pub sign: String,
    until: Instant,
    /// Undo was tapped: it is on its way back.
    pub undoing: bool,
    /// The new Violet is without them: its key leads to the store, which puts them back.
    pub without: bool,
}

/// `osstore.next` ("ID|HOW|TITLE", a space written as ~) against the system that runs.
fn say(next: &str, system: &str, now: Instant) -> Option<Changed> {
    let mut w = next.trim().splitn(3, '|');
    let (id, how, title) = (w.next()?, w.next()?, w.next()?.replace('~', " "));
    let j = Json::parse(system)?;
    if id.is_empty() || j.get("id")?.as_str()? != id || title.is_empty() {
        return None;
    }
    let text = |c: &Json, k: &str| c.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let it = j.get("changes").and_then(|v| v.as_array()).unwrap_or(&[]).iter().find(|c| text(c, "name").starts_with(title.as_str())).map(|c| (text(c, "line"), text(c, "sign")));
    let (title, line, sign) = match how {
        "install" | "update" => {
            let (line, sign) = it?;
            (format!("{title} is {}", if how == "update" { "updated" } else { "on" }), line, sign)
        }
        "remove" => (format!("{title} is gone"), "Nothing else changed".into(), "check".into()),
        "back" => (format!("Back to {title}"), "Nothing else changed".into(), "time".into()),
        "again" => (format!("{title} are back"), "On the new Violet".into(), "check".into()),
        _ => return None,
    };
    Some(Changed { title, line, sign, until: now + STANDS, undoing: false, without: false })
}

/// A system that ran here: since when (0 as long as the phone does not know what time it is), what it was built from, and
/// what its owner had put into it.
#[derive(Clone, Debug, PartialEq)]
struct Ran {
    id: String,
    base: String,
    at: u64,
    /// Repository, commit, name, sign.
    changes: Vec<[String; 4]>,
}

const PARTS: [&str; 4] = ["repo", "commit", "name", "sign"];

impl Ran {
    /// The one that runs. One the store did not make says nothing of itself: Violet's own.
    fn now(system: &str, commit: &str) -> Ran {
        let j = Json::parse(system);
        let text = |c: &Json, k: &str| c.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
        let id = j.as_ref().map(|j| text(j, "id")).filter(|id| !id.is_empty());
        let base = j.as_ref().map(|j| text(j, "base")).filter(|_| id.is_some()).unwrap_or_else(|| commit.trim().into());
        // (what came inside a whole system is not one more)
        let all = j.as_ref().and_then(|j| j.get("changes")).and_then(|v| v.as_array()).unwrap_or(&[]);
        let changes = all.iter().filter(|c| text(c, "in").is_empty()).map(|c| PARTS.map(|k| text(c, k))).collect();
        Ran { id: id.unwrap_or_else(|| "own".into()), base, at: 0, changes }
    }

    fn line(&self) -> String {
        let change = |c: &[String; 4]| format!("{{{}}}", PARTS.iter().zip(c).map(|(k, v)| format!("\"{k}\":{}", quote(v))).collect::<Vec<_>>().join(","));
        format!("{{\"id\":{},\"base\":{},\"at\":{},\"changes\":[{}]}}\n", quote(&self.id), quote(&self.base), self.at, self.changes.iter().map(change).collect::<Vec<_>>().join(","))
    }

    fn read(line: &str) -> Option<Ran> {
        let at = Json::parse(line)?.get("at")?.as_f64()? as u64;
        Some(Ran { at, ..Ran::now(line, "") }).filter(|r| r.id != "own" || line.contains("\"own\""))
    }
}

/// Kept, and told to the store.
fn keep(ran: &[Ran]) {
    let raw: String = ran.iter().map(Ran::line).collect();
    let part = format!("{SYSTEMS}.new");
    if std::fs::read_to_string(SYSTEMS).ok().as_deref() != Some(raw.as_str()) && std::fs::write(&part, &raw).is_ok() {
        let _ = std::fs::rename(part, SYSTEMS);
    }
    let _ = std::fs::write(TELL, raw);
}

/// Another Violet runs, which the store did not make: what was on the phone `before` is not on it.
fn without(before: &Ran, commit: &str, now: Instant) -> Option<Changed> {
    let name = &before.changes.first()?[2];
    // (the same Violet again: its owner took everything off it, on the Mac)
    let title = if before.base == commit.trim() { "Violet as it came" } else { "Violet is new" };
    let line = if before.changes.len() == 1 { format!("Without {name}") } else { format!("Without your {} changes", before.changes.len()) };
    Some(Changed { title: title.into(), line, sign: "osstore".into(), until: now + WAITS, undoing: false, without: true })
}

/// Since when this system runs, written down once the phone knows what time it is: until a network has said so, its clock
/// is the one the image was built with (runtime/open/timesync.rs).
fn note(id: String, start: Instant) {
    let _ = violet::sys(&format!("set osstore.began {id}:0"));
    std::thread::spawn(move || {
        for _ in 0..360 {
            let time = violet::sys("time");
            let time = violet::fields(&time);
            if time.get("synced").is_some_and(|v| v == "1") {
                if let Some(unix) = time.get("unix").and_then(|v| v.parse::<u64>().ok()) {
                    let at = unix.saturating_sub(start.elapsed().as_secs());
                    let _ = violet::sys(&format!("set osstore.began {id}:{at}"));
                    let mut ran = systems();
                    if let Some(last) = ran.last_mut().filter(|r| r.id == id) {
                        last.at = at;
                        keep(&ran);
                    }
                }
                return;
            }
            std::thread::sleep(Duration::from_secs(5));
        }
    });
}

fn systems() -> Vec<Ran> {
    std::fs::read_to_string(SYSTEMS).unwrap_or_default().lines().filter_map(Ran::read).collect()
}

/// Once, as Home starts: a system from another list than the last time is noted, and what it is for said.
pub fn at_start(now: Instant) -> Option<Changed> {
    let system = std::fs::read_to_string(SYSTEM).unwrap_or_default();
    let commit = std::fs::read_to_string(COMMIT).unwrap_or_default();
    let runs = Ran::now(&system, &commit);
    let (id, own) = (runs.id.clone(), runs.id == "own");
    let mut ran = systems();
    let before = ran.last().filter(|r| r.id != id).cloned();
    if before.is_some() || ran.is_empty() {
        ran.push(runs);
        ran.drain(..ran.len().saturating_sub(MOST));
    }
    keep(&ran);
    let began = violet::sys("get osstore.began");
    let known = began.trim().split_once(':').filter(|(was, _)| *was == id).map(|(_, at)| at != "0");
    if known != Some(true) {
        note(id, now);
    }
    if known.is_some() {
        return None;
    }
    let next = violet::sys("get osstore.next");
    let _ = violet::sys("set osstore.next -");
    let undone = next.contains("|undo|");
    let said = say(&next, &system, now).or_else(|| before.filter(|_| own && !undone).and_then(|b| without(&b, &commit, now)));
    if let Some(c) = &said {
        println!("home: {}", c.title);
    }
    said
}

/// Back to the system from before. The emulator's Mac puts it back; a phone has it in its other slot, and
/// Display asks first (the caller does that: `true`).
pub fn undo() -> bool {
    // (what then runs is what was asked for: nothing is missing from it)
    let _ = violet::sys("set osstore.next -|undo|-");
    let status = violet::sys("status");
    if violet::fields(&status).get("emulator").is_none_or(|v| v != "1") {
        return true;
    }
    let next = format!("{ASK}.{}", std::process::id());
    let asked = std::fs::write(&next, "{\"ask\":\"undo\"}").and_then(|_| std::fs::rename(&next, ASK)).is_ok();
    if !asked || violet::sys(&format!("set agent.cmd {}-undo:store", std::process::id())).trim() != "ok" {
        println!("home: the Agent could not be asked to undo");
    }
    false
}

/// What comes with the phone in more than one form (an icon set, the control center, how Violet comes, what grows while she makes something)
/// is put on in the OS Store at once, with no restart and no Mac (../../osstore/src/ships.rs, violet::shop::worn). Home says it at the phone's
/// top edge and hears the answer: the store may be closed by then, and an application behind another one may not change the look.
///
/// - Under `ON` stands what was put on, or taken off, with the key that brings back what was there before.
/// - Under `TRIED` stands what is only tried. Go back takes it away again, and so does the phone when it is locked (the runtime says so,
///   runtime/open/toplayer.rs `put_away`); Keep lets it stay, and the edge itself shows that with a check. What was there before is written down first (`TRYING`), so after a restart in
///   the middle of it the phone is as it was.
///
/// Whoever chooses something else for that part of the phone meanwhile (in the store, in Settings) has chosen: then nothing is put back.
#[derive(Default)]
pub struct Worn {
    was: Option<(Form, Say)>,
    tried: Option<Tried>,
}
const ON: &str = "worn";
const TRIED: &str = "try";
/// What is tried, and what was there before: kept, since it is to be there again.
const TRYING: &str = "/data/home.trying";
/// What was tried stays, said in the store: its name and a check for so long (seconds), as the edge shows it where Keep is touched there.
const DONE: u8 = 1;

/// What Home does about all that.
#[derive(Clone, Debug, PartialEq)]
enum Act {
    Wear(Form),
    /// This is tried from now on; or nothing is any more.
    Try(Option<Tried>),
    Say(&'static str, Say),
    Hush(&'static str),
    /// Something is another one for good: Time Machine has a step for it.
    Turned,
}

impl Worn {
    /// Once, before anything reads the look: something was being tried when Home was there last. It is as it was.
    pub fn begin() -> Worn {
        if let Some(t) = std::fs::read_to_string(TRYING).ok().as_deref().and_then(Tried::read) {
            println!("home: {} was only tried", t.name);
            if Form::on(t.form.key).as_ref() == Some(&t.form) {
                t.before.put_on();
            }
            Act::Try(None).does();
        }
        Worn::default()
    }

    /// The look is another one, or the store left word. True: the signs Home is drawn with are others now.
    pub fn hear(&mut self) -> bool {
        let acts = self.hears(worn::told(), &|key| Form::on(key));
        let tries = acts.iter().any(|a| matches!(a, Act::Say(TRIED, _)));
        let (signs, said) = go(acts);
        // (nothing says that it is only tried, and nobody would hear of the lock: then it is not)
        if tries && !said {
            return go(self.goes()).0 | signs;
        }
        signs
    }
    /// The same, decided: `on` is what a part of the phone is set to now.
    fn hears(&mut self, word: Option<Word>, on: &dyn Fn(&str) -> Option<Form>) -> Vec<Act> {
        let mut acts = Vec::new();
        // (somebody chose another one)
        if let Some(t) = self.tried.take_if(|t| on(t.form.key).as_ref() != Some(&t.form)) {
            println!("home: {} is not tried any more, something else was chosen", t.name);
            acts.extend([Act::Try(None), Act::Hush(TRIED)]);
        }
        match word {
            Some(Word::Put { before, said, back }) => {
                self.was = Some((before, back));
                acts.push(Act::Say(ON, said));
            }
            Some(Word::Try { form, name, sign }) => {
                // (one thing is tried at a time: the first goes back first. And what was put on just before is no longer to be taken back from
                // under it)
                let first = self.tried.take();
                acts.extend(first.iter().map(|t| Act::Wear(t.before)));
                if self.was.take().is_some() {
                    acts.push(Act::Hush(ON));
                }
                let before = first.filter(|t| t.form.key == form.key).map(|t| t.before).or_else(|| on(form.key));
                match before.filter(|b| *b != form) {
                    Some(before) => {
                        let t = Tried { form, before, name, sign };
                        acts.extend([Act::Try(Some(t.clone())), Act::Wear(form), Act::Say(TRIED, Say::tries(&t.name, &t.sign))]);
                        self.tried = Some(t);
                    }
                    // (it is there already)
                    None => acts.extend([Act::Try(None), Act::Hush(TRIED)]),
                }
            }
            Some(Word::Stays) => acts.extend(self.stays(true)),
            Some(Word::Goes) => acts.extend(self.goes()),
            None => {}
        }
        acts
    }

    /// What was answered under `key` at the top edge. None: that is not about this. True: the signs Home is drawn with are others now.
    pub fn answered(&mut self, key: &str, what: &str) -> Option<bool> {
        self.answer(key, what).map(|acts| go(acts).0)
    }
    fn answer(&mut self, key: &str, what: &str) -> Option<Vec<Act>> {
        Some(match (key, what) {
            (ON, "key") => self.was.take().map_or(Vec::new(), |(before, back)| vec![Act::Wear(before), Act::Turned, Act::Say(ON, back)]),
            (TRIED, "yes") => self.stays(false),
            (TRIED, "no" | "lock") => self.goes(),
            (ON | TRIED, _) => Vec::new(),
            _ => return None,
        })
    }
    fn stays(&mut self, says: bool) -> Vec<Act> {
        let Some(t) = self.tried.take() else { return Vec::new() };
        let said = says.then(|| Act::Say(ON, Say::word(&t.name, With::Check).stays(DONE)));
        [Act::Try(None), Act::Turned, Act::Hush(TRIED)].into_iter().chain(said).collect()
    }
    fn goes(&mut self) -> Vec<Act> {
        let Some(t) = self.tried.take() else { return Vec::new() };
        vec![Act::Wear(t.before), Act::Try(None), Act::Hush(TRIED)]
    }
}

/// All of it, one after the other: whether the signs of the phone are others now, and whether everything could be said.
fn go(acts: Vec<Act>) -> (bool, bool) {
    let signs = || Form::on("iconTheme");
    let were = signs();
    let said = acts.into_iter().map(Act::does).fold(true, |all, one| all & one);
    (signs() != were, said)
}
impl Act {
    /// False: it could not be said.
    fn does(self) -> bool {
        match self {
            Act::Wear(form) => form.put_on(),
            Act::Try(what) => {
                // (written down before the look changes: a restart in between finds it)
                let kept = match &what {
                    Some(t) => std::fs::write(TRYING, t.write()),
                    None => std::fs::remove_file(TRYING).or_else(|e| if e.kind() == std::io::ErrorKind::NotFound { Ok(()) } else { Err(e) }),
                };
                if let Err(e) = kept {
                    println!("home: {TRYING}: {e}");
                }
                worn::trying(what.as_ref());
            }
            Act::Say(key, say) => {
                if !violet::top::say(key, &say) {
                    println!("home: {key} could not be said");
                    return false;
                }
            }
            Act::Hush(key) => violet::top::hush(key),
            Act::Turned => {
                worn::turned(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64));
                // (the store may be in front: it looks again)
                fp::look::again();
            }
        }
        true
    }
}

/// The store, once it opens, begins with what is installed.
pub fn lead() {
    if let Err(e) = std::fs::write(SHOW, "installed") {
        println!("home: the OS Store opens on its first page: {e}");
    }
}

impl Changed {
    /// The same at the phone's top edge (apps/open/topedge): its key answers Home, the rest of it opens the store.
    pub fn said(&self) -> Say {
        Say::note(&self.title, &self.line).sign(&self.sign).undo(self.word(), 12).opens("/apps/osstore")
    }

    /// It has been seen.
    pub fn done(&mut self) {
        self.until = Instant::now();
    }
    pub fn gone(&self, now: Instant) -> bool {
        now >= self.until && !self.undoing
    }

    pub fn rect() -> Rect {
        fp::bounds(12.0, 712.0, 336.0, 72.0)
    }
    fn word(&self) -> &'static str {
        match (self.undoing, self.without) {
            (true, _) => "Going back",
            (_, true) => "Put back",
            _ => "Undo",
        }
    }
    fn key(&self, f: &Typography) -> (f32, f32) {
        let w = f.width(style(), self.word()) + 36.0;
        (334.0 - w, w)
    }
    pub fn undo_rect(&self, f: &Typography) -> Rect {
        let (x, w) = self.key(f);
        // (as high as the capsule: a thumb's target)
        fp::bounds(x - 6.0, 712.0, w + 20.0, 72.0)
    }

    pub fn draw(&self, cv: &mut Canvas, f: &Typography, pressed: bool) {
        cv.round_rect(Self::rect(), 26.0 * SCALE, BLACK);
        // (the store's signs are drawn at 38; here 34)
        let (x, y, side) = (34.0 * SCALE, 731.0 * SCALE, 34.0 * SCALE);
        if !marks::pixels::draw_scaled(cv, &self.sign, 0, x, y, side, 76, WHITE) {
            marks::pixels::draw_scaled(cv, "system", 0, x, y, side, 76, WHITE);
        }
        let (kx, kw) = self.key(f);
        let room = kx - 84.0 - 10.0;
        for (text, y, ink) in [(&self.title, 728.0, WHITE), (&self.line, 748.0, SOFT)] {
            let (small, text) = fitted(f, text, room);
            f.label(cv, small, &text, 84.0, y, ink);
        }
        cv.round_rect(fp::bounds(kx, 726.0, kw, 44.0), 22.0 * SCALE, if pressed && !self.undoing { KEY_PRESSED } else { KEY });
        f.label(cv, style(), self.word(), kx + 18.0, 738.0, if self.undoing { SOFT } else { WHITE });
    }
}

fn style() -> Style {
    st::text_style()
}

/// A line a little too long is set a little smaller; only then is it cut, and of "NAME is on" the name.
fn fitted(f: &Typography, text: &str, room: f32) -> (Style, String) {
    let k = (room / f.width(style(), text)).clamp(12.0 / 14.0, 1.0);
    let small = Style { size: style().size * k, ..style() };
    let room = room + 0.5;
    let cut = match text.rfind(" is ").filter(|_| f.width(small, text) > room) {
        Some(i) => format!("{}{}", f.fit(small, &text[..i], room - f.width(small, &text[i..])), &text[i..]),
        None => f.fit(small, text, room).to_string(),
    };
    (small, cut)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SYSTEM: &str = r#"{"violet":1,"id":"abc123","changes":[{"repo":"ann/snow","commit":"1","name":"Snowfall","line":"It snows on Home","sign":"flake"}]}"#;

    fn form(key: &str, value: &str) -> Form {
        Form::of(key, value).unwrap()
    }
    /// A phone and what is on it, on which Home does what it decided: what was said there, and what is written down of what is tried.
    #[derive(Default)]
    struct Phone {
        worn: Worn,
        on: Vec<Form>,
        says: std::collections::BTreeMap<&'static str, Say>,
        kept: Option<Tried>,
        turned: usize,
    }
    impl Phone {
        fn new() -> Phone {
            Phone { on: worn::PARTS.iter().map(|(k, v)| form(k, v)).collect(), ..Phone::default() }
        }
        fn does(&mut self, acts: Vec<Act>) {
            for act in acts {
                match act {
                    Act::Wear(f) => *self.on.iter_mut().find(|o| o.key == f.key).unwrap() = f,
                    Act::Try(t) => self.kept = t,
                    Act::Say(key, say) => drop(self.says.insert(key, say)),
                    Act::Hush(key) => drop(self.says.remove(key)),
                    Act::Turned => self.turned += 1,
                }
            }
        }
        fn hears(&mut self, word: Option<Word>) {
            let on = self.on.clone();
            let acts = self.worn.hears(word, &|key| on.iter().find(|o| o.key == key).copied());
            self.does(acts);
        }
        fn answered(&mut self, key: &str, what: &str) {
            let acts = self.worn.answer(key, what).unwrap();
            self.does(acts);
        }
        fn tries(&mut self, key: &str, value: &str, name: &str) {
            self.hears(Some(Word::Try { form: form(key, value), name: name.into(), sign: "pill".into() }));
        }
        /// Whoever is in front changes the look.
        fn chosen(&mut self, key: &str, value: &str) {
            *self.on.iter_mut().find(|o| o.key == key).unwrap() = form(key, value);
        }
        fn has(&self, key: &str) -> &'static str {
            self.on.iter().find(|o| o.key == key).unwrap().value
        }
    }

    /// What the OS Store leaves word of when it puts something on that comes with the phone (../../osstore/src/ships.rs `wear`).
    #[test]
    fn what_was_put_on_comes_with_the_way_back() {
        let (on, back) = (Say::note("Loop", "On your phone").sign("loop/home").undo("Go back", 8), Say::note("Your old icons are back", "").sign("home"));
        let mut p = Phone::new();
        p.chosen("iconTheme", "loop");
        p.hears(Some(Word::Put { before: form("iconTheme", "rough"), said: on.clone(), back: back.clone() }));
        assert_eq!((p.says.get(ON), p.turned), (Some(&on), 0), "the store knows itself what it did");
        p.answered(ON, "key");
        assert_eq!((p.has("iconTheme"), p.says.get(ON), p.turned), ("rough", Some(&back), 1), "and hears of what Home did");
        p.answered(ON, "key");
        assert_eq!(p.turned, 1, "once");
        assert!(p.worn.answer("agent", "key").is_none() && p.worn.answer(ON, "tap") == Some(Vec::new()), "what is somebody else's is not touched");
    }

    /// (The owner, 26 December, of trying something until the phone is locked: "this is good".)
    #[test]
    fn what_is_tried_goes_when_the_phone_is_locked_and_stays_when_it_is_installed() {
        for (what, stays) in [("no", false), ("lock", false), ("yes", true)] {
            let mut p = Phone::new();
            p.tries("control", "slim", "Slim");
            let t = Tried { form: form("control", "slim"), before: form("control", "hill"), name: "Slim".into(), sign: "pill".into() };
            assert_eq!((p.has("control"), p.kept.as_ref(), p.says.get(TRIED)), ("slim", Some(&t), Some(&Say::tries("Slim", "pill"))));
            // (a look that is said to be another one, and is not, ends nothing; nor does a touch on what stands there)
            p.hears(None);
            p.answered(TRIED, "tap");
            assert_eq!(p.kept.as_ref(), Some(&t));
            p.answered(TRIED, what);
            assert_eq!((p.has("control"), p.kept.as_ref(), p.says.get(TRIED)), (if stays { "slim" } else { "hill" }, None, None), "{what}");
            // (the edge has shown it already)
            assert_eq!((p.turned, p.says.get(ON)), (usize::from(stays), None));
            // the phone is locked again, or somebody answers late: nothing more
            p.answered(TRIED, "lock");
            assert_eq!(p.has("control"), if stays { "slim" } else { "hill" });
        }
        // the store may say the same: from the page of what is tried
        for (word, on) in [(Word::Goes, "hill"), (Word::Stays, "slim")] {
            let mut p = Phone::new();
            p.tries("control", "slim", "Slim");
            p.hears(Some(word));
            assert_eq!((p.has("control"), p.kept.is_none(), p.says.contains_key(TRIED)), (on, true, false));
            assert_eq!(p.says.get(ON).cloned(), (on == "slim").then(|| Say::word("Slim", With::Check).stays(1)), "its name and a check, for a second");
        }
    }

    #[test]
    fn a_second_thing_is_tried_when_the_first_has_gone_back() {
        // another part of the phone: the first one is as it was
        let mut p = Phone::new();
        p.tries("control", "slim", "Slim");
        p.tries("violet", "thumb", "At your thumb");
        assert_eq!((p.has("control"), p.has("violet"), p.kept.as_ref().map(|t| t.name.as_str())), ("hill", "thumb", Some("At your thumb")));
        p.answered(TRIED, "lock");
        assert_eq!((p.has("control"), p.has("violet")), ("hill", "side"));
        // the same part: what was there before both comes back, not the first
        p.chosen("iconTheme", "crayon");
        p.tries("iconTheme", "loop", "Loop");
        p.tries("iconTheme", "pebble", "Pebble");
        assert_eq!((p.has("iconTheme"), p.kept.as_ref().map(|t| t.before.value)), ("pebble", Some("crayon")));
        p.answered(TRIED, "no");
        assert_eq!(p.has("iconTheme"), "crayon");
        // what is on already is not tried, and what one tried before is gone with it
        p.tries("iconTheme", "loop", "Loop");
        p.tries("iconTheme", "crayon", "Crayon");
        assert_eq!((p.has("iconTheme"), p.kept.is_none(), p.says.contains_key(TRIED)), ("crayon", true, false));
    }

    #[test]
    fn whoever_chooses_something_else_meanwhile_has_chosen() {
        let mut p = Phone::new();
        p.tries("iconTheme", "loop", "Loop");
        // in Settings, or in the store, which then says so itself
        p.chosen("iconTheme", "thread");
        let on = Say::note("Thread", "On your phone").sign("thread/home").undo("Go back", 8);
        p.hears(Some(Word::Put { before: form("iconTheme", "rough"), said: on.clone(), back: Say::note("Your old icons are back", "") }));
        assert_eq!((p.kept.as_ref(), p.says.get(TRIED), p.says.get(ON)), (None, None, Some(&on)));
        p.answered(TRIED, "lock");
        assert_eq!(p.has("iconTheme"), "thread", "it stays when the phone is locked");
        // what was put on a moment ago cannot be taken back from under what is tried now
        p.tries("iconTheme", "pebble", "Pebble");
        assert_eq!(p.says.get(ON), None);
        p.answered(ON, "key");
        assert_eq!(p.has("iconTheme"), "pebble");
        p.answered(TRIED, "no");
        assert_eq!(p.has("iconTheme"), "thread");
    }

    #[test]
    fn it_is_said_only_of_the_system_that_runs() {
        let now = Instant::now();
        let on = say("abc123|install|Snowfall", SYSTEM, now).unwrap();
        assert_eq!((on.title.as_str(), on.line.as_str(), on.sign.as_str()), ("Snowfall is on", "It snows on Home", "flake"));
        assert!(!on.gone(now) && on.gone(now + STANDS));
        for next in ["zzz|install|Snowfall", "-", "", "empty", "abc123|install|Rain", "abc123|other|Snowfall"] {
            assert_eq!(say(next, SYSTEM, now), None, "{next}");
        }
        assert_eq!(say("abc123|update|Snowfall", SYSTEM, now).unwrap().title, "Snowfall is updated");
        assert_eq!(say("abc123|remove|Droplet~volume", SYSTEM, now).unwrap().title, "Droplet volume is gone");
        assert_eq!(say("abc123|back|yesterday,~21:40", SYSTEM, now).unwrap().title, "Back to yesterday, 21:40");
    }

    #[test]
    fn a_new_violet_says_what_it_is_without() {
        let now = Instant::now();
        let system = |changes: &[(&str, &str)]| {
            let one = |(name, inside): &(&str, &str)| format!(r#"{{"repo":"ann/x","commit":"c","name":"{name}","sign":"flake","in":"{inside}"}}"#);
            Ran::now(&format!(r#"{{"violet":1,"id":"x","base":"0123","changes":[{}]}}"#, changes.iter().map(one).collect::<Vec<_>>().join(",")), "")
        };
        let said = |r: &Ran, commit: &str| without(r, commit, now).map(|c| (c.title.clone(), c.line.clone(), c.word()));
        let one = system(&[("Droplet volume", "")]);
        assert_eq!(said(&one, "4567\n"), Some(("Violet is new".into(), "Without Droplet volume".into(), "Put back")));
        assert_eq!(said(&one, "0123\n").unwrap().0, "Violet as it came");
        // a whole system is one thing, whatever is in it; two changes are two
        assert_eq!(said(&system(&[("Night Phone", ""), ("Night", "ann/x")]), "f").unwrap().1, "Without Night Phone");
        assert_eq!(said(&system(&[("Night", ""), ("Snowfall", "")]), "f").unwrap().1, "Without your 2 changes");
        assert_eq!(said(&system(&[]), "f"), None);
        let c = without(&one, "f", now).unwrap();
        assert!(!c.gone(now + STANDS) && c.gone(now + WAITS));
        // each is kept as a line
        let own = Ran::now("", "0123\n");
        assert_eq!((own.id.as_str(), own.base.as_str(), own.changes.len()), ("own", "0123", 0));
        for r in [&one, &own, &Ran { at: 1_766_500_000, ..system(&[("A \"b\"", ""), ("C", "")]) }] {
            assert_eq!(Ran::read(r.line().trim()).as_ref(), Some(r));
        }
        assert_eq!((Ran::read(""), Ran::read("{}"), Ran::read(r#"{"at":1,"changes":[]}"#)), (None, None, None));
    }

    #[test]
    fn the_capsule_has_its_words_and_a_key_beside_them() {
        let _look = fp::look::hold_worn();
        let f = Typography::load();
        let mut c = say("abc123|install|Snowfall", SYSTEM, Instant::now()).unwrap();
        c.title = "A change with a very long name is on".into();
        let mut cv = Canvas::new(violet::W, violet::H);
        cv.fill(cv.bounds(), WHITE);
        c.draw(&mut cv, &f, false);
        let at = |x: f32, y: f32| cv.px[(y * SCALE) as usize * violet::W + (x * SCALE) as usize];
        assert_eq!((at(20.0, 750.0), at(13.0, 713.0), at(11.0, 750.0)), (BLACK, WHITE, WHITE), "a black capsule, round");
        assert_eq!(at(334.0 - 20.0, 728.0), KEY);
        assert!(c.undo_rect(&f).contains(fp::px(300.0), fp::px(748.0)) && !c.undo_rect(&f).contains(fp::px(120.0), fp::px(748.0)));
        for (text, whole) in [("Easy swipe back is updated", true), ("Twenty-four letters long is updated", false)] {
            let (small, said) = fitted(&f, text, 169.0);
            assert!(said.ends_with(" is updated") && (said == text) == whole && f.width(small, &said) <= 170.0, "{said}");
        }
        assert!((0..violet::W).any(|x| cv.px[(748.0 * SCALE) as usize * violet::W + x] == SOFT || cv.px[(738.0 * SCALE) as usize * violet::W + x] == WHITE), "its words");
    }
}
