//! Home's own loop (main.rs `lives`) in a test, from its beginning to its end: a phone in memory that answers what Home asks, a finger, and the glass as it was shown. Two mistakes of 27 December passed every test of the parts: after Undo
//! the trash stood over Home for good, and half of it was in Home's own picture. Both would have been seen here.
//!
//! It goes in real time: what is waited for is waited for (`until`), and a machine with much to do only takes longer.
use std::collections::BTreeMap;
use std::sync::{mpsc, Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use violet::device::{Event, Screen, LIFECYCLE, CONFIG_CHANGED, TOP, TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};
use violet::{Rect, H, W};

/// What the phone has: its settings, its apps (id, name), those somebody installed; whether its top edge speaks; what was asked of it, and what it answers for that edge.
#[derive(Default)]
struct Has {
    settings: BTreeMap<String, String>,
    apps: Vec<(String, String)>,
    installed: Vec<String>,
    edge: bool,
    asked: Vec<String>,
    answers: String,
    tiles: BTreeMap<String, Rect>,
}
static PHONE: Mutex<Option<Has>> = Mutex::new(None);
fn has() -> MutexGuard<'static, Option<Has>> {
    PHONE.lock().unwrap_or_else(|e| e.into_inner())
}
pub fn edge() -> Option<bool> {
    has().as_ref().map(|p| p.edge)
}
pub fn catalogue() -> Option<String> {
    has().as_ref().map(|p| p.apps.iter().map(|(id, name)| format!("{id}\t{name}\n")).collect())
}
/// Where Home says its tiles are (land.rs).
pub fn tiles_are(list: &str) {
    if let Some(p) = has().as_mut() {
        let of = |line: &str| {
            let w: Vec<&str> = line.split_whitespace().collect();
            let [name, x, y, wide, high] = w[..] else { return None };
            let [x, y, wide, high] = [x, y, wide, high].map(|v| v.parse::<i32>().unwrap_or(0));
            Some((name.strip_prefix("/apps/")?.to_string(), Rect::new(x, y, x + wide, y + high)))
        };
        p.tiles = list.lines().filter_map(of).collect();
    }
}
fn layout() -> std::path::PathBuf {
    std::env::temp_dir().join(format!("violet-home-{}.layout", std::process::id()))
}
fn answers(line: &str) -> String {
    let mut p = has();
    let Some(p) = p.as_mut() else { return String::new() };
    let w: Vec<&str> = line.split_whitespace().collect();
    if !matches!(w.first(), Some(&"get" | &"get-prefix" | &"status" | &"power" | &"wifi" | &"shield")) {
        p.asked.push(line.into());
    }
    match w[..] {
        ["get", key] => p.settings.get(key).cloned().unwrap_or_default(),
        ["get-prefix", of] => {
            let all: String = p.settings.iter().filter(|(k, _)| k.starts_with(of)).map(|(k, v)| format!("{k}={v}\n")).collect();
            if all.is_empty() { "empty".into() } else { all }
        }
        ["set", key, value] => {
            p.settings.insert(key.into(), value.into());
            "ok".into()
        }
        ["installed"] => p.installed.iter().map(|id| format!("{id}\t12\t{id}\n")).collect(),
        ["uninstall", id] => {
            p.installed.retain(|a| a != id);
            p.apps.retain(|a| a.0 != id);
            "ok".into()
        }
        ["top", "answers"] => std::mem::take(&mut p.answers),
        ["top" | "open", ..] => "ok".into(),
        _ => String::new(),
    }
}

/// The glass: what is on it, how many pictures were shown, and when the last one was.
struct Glass {
    px: Vec<u32>,
    shown: u32,
    last: Instant,
    /// What was handed over, picture by picture, since it was last asked.
    parts: Vec<Rect>,
}

pub struct Phone {
    glass: Arc<Mutex<Glass>>,
    tell: Option<mpsc::Sender<Event>>,
    home: Option<std::thread::JoinHandle<()>>,
    began: Instant,
    finger: (f32, f32),
    _look: MutexGuard<'static, ()>,
}
/// Home with ten apps; `weather`, `tide`, `vane` and `wick` were installed, and `weather` is one's own.
pub const APPS: [(&str, &str); 10] = [("missions", "Missions"), ("music", "Music"), ("weather", "Tide Table"), ("compass", "Compass"), ("notes", "Notes"), ("tide", "Pond"), ("settings", "Settings"), ("store", "App Store"), ("vane", "Vane"), ("wick", "Wick")];

impl Phone {
    pub fn on(edge: bool, looks: &[(&str, &str)]) -> Phone {
        let look = violet::faceplate::look::hold_worn();
        let mut dress = violet::faceplate::look::PHONE_BASE.to_vec();
        dress.extend(looks);
        let mut p = Has { edge, apps: APPS.map(|(a, b)| (a.into(), b.into())).into(), installed: ["weather", "tide", "vane", "wick"].map(String::from).into(), ..Has::default() };
        p.settings = dress.iter().map(|(k, v)| (format!("fp.{k}"), v.replace(' ', "_"))).collect();
        p.settings.extend([("fp.v", "21"), ("fp.rev", "4711"), ("fp.mineApps", "weather")].map(|(k, v)| (k.to_string(), v.to_string())));
        *has() = Some(p);
        let _ = std::fs::remove_file(layout());
        crate::edit::keeps_in(Some(layout()));
        violet::device::answers(Some(Box::new(answers)));
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&dress));
        // (as `main` says it)
        violet::faceplate::look::dark_too();
        violet::faceplate::refresh();
        let glass = Arc::new(Mutex::new(Glass { px: vec![0; W * H], shown: 0, last: Instant::now(), parts: Vec::new() }));
        let sees = Arc::clone(&glass);
        let screen = Screen::of_memory(move |px, r| {
            let mut g = sees.lock().unwrap();
            for y in r.y0..r.y1 {
                let row = y as usize * W;
                g.px[row + r.x0 as usize..row + r.x1 as usize].copy_from_slice(&px[row + r.x0 as usize..row + r.x1 as usize]);
            }
            (g.shown, g.last) = (g.shown + 1, Instant::now());
            g.parts.push(r);
        })
        .unwrap();
        let (tell, events) = mpsc::channel();
        let home = std::thread::spawn(move || super::lives(Default::default(), screen, events));
        let mut phone = Phone { glass, tell: Some(tell), home: Some(home), began: Instant::now(), finger: (0.0, 0.0), _look: look };
        phone.until("Home stands", |p| p.glass.lock().unwrap().shown > 0 && !has().as_ref().unwrap().tiles.is_empty());
        phone.rests();
        phone
    }
    pub fn event(&self, kind: u16, x: i32, y: i32, value: i32) {
        let e = Event { t_us: 1_000_000 + self.began.elapsed().as_micros() as u64, kind, code: 0, x, y, value };
        self.tell.as_ref().unwrap().send(e).expect("Home lives");
    }
    fn touch(&mut self, kind: u16, (x, y): (f32, f32)) {
        self.finger = (x, y);
        self.event(kind, (x * 2.0) as i32, (y * 2.0) as i32, 0);
    }
    pub fn down(&mut self, at: (f32, f32)) {
        self.touch(TOUCH_DOWN, at);
    }
    pub fn up(&mut self) {
        self.touch(TOUCH_UP, self.finger);
    }
    pub fn tap(&mut self, at: (f32, f32)) {
        self.down(at);
        self.waits(60);
        self.up();
    }
    /// The finger goes there evenly, and is there for a moment.
    pub fn goes(&mut self, to: (f32, f32), ms: u64) {
        let from = self.finger;
        let n = (ms / 12).max(1);
        for k in 1..=n {
            let part = k as f32 / n as f32;
            self.touch(TOUCH_MOVE, (from.0 + (to.0 - from.0) * part, from.1 + (to.1 - from.1) * part));
            self.waits(12);
        }
        self.waits(60);
    }
    /// The answer to what Home says at the top edge.
    pub fn answered(&self, line: &str) {
        has().as_mut().unwrap().answers = line.into();
        self.event(TOP, 0, 0, 0);
    }
    pub fn waits(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
        assert!(self.home.as_ref().is_some_and(|h| !h.is_finished()), "Home lives");
    }
    pub fn until(&mut self, what: &str, mut is: impl FnMut(&Phone) -> bool) {
        let began = Instant::now();
        while !is(self) {
            assert!(began.elapsed() < Duration::from_secs(20), "waited for in vain: {what}");
            self.waits(8);
        }
    }
    /// Nothing was shown for a moment. (On a machine with much to do a picture may come half a second after the one before.)
    pub fn rests(&mut self) {
        self.until("nothing moves", |p| p.glass.lock().unwrap().last.elapsed() > Duration::from_millis(700));
    }
    pub fn picture(&self) -> Vec<u32> {
        self.glass.lock().unwrap().px.clone()
    }
    pub fn shown(&self) -> u32 {
        self.glass.lock().unwrap().shown
    }
    /// The middle of the tile of `name`, as Home says it (points).
    pub fn tile(&self, name: &str) -> (f32, f32) {
        let r = has().as_ref().unwrap().tiles[name];
        ((r.x0 + r.x1) as f32 / 4.0, (r.y0 + r.y1) as f32 / 4.0)
    }
    /// The apps that have a tile.
    pub fn on_home(&self) -> Vec<String> {
        has().as_ref().unwrap().tiles.keys().cloned().collect()
    }
    /// What was asked of the phone that begins like this.
    pub fn asked(&self, of: &str) -> Vec<String> {
        has().as_ref().unwrap().asked.iter().filter(|a| a.starts_with(of)).cloned().collect()
    }
    pub fn sets(&self, key: &str, value: &str) {
        has().as_mut().unwrap().settings.insert(key.into(), value.into());
    }
    /// For the eye: HOLD_SHOTS=dir.
    pub fn shot(&self, name: &str) {
        let Ok(dir) = std::env::var("HOLD_SHOTS") else { return };
        let mut out = format!("P6 {W} {H} 255\n").into_bytes();
        out.extend(self.picture().iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
        std::fs::write(format!("{dir}/{name}.ppm"), out).unwrap();
    }
}
impl Drop for Phone {
    fn drop(&mut self) {
        self.tell = None;
        let ended = self.home.take().map(|h| h.join());
        violet::device::answers(None);
        *has() = None;
        crate::edit::keeps_in(None);
        let _ = std::fs::remove_file(layout());
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        if !std::thread::panicking() {
            assert!(ended.is_some_and(|e| e.is_ok()), "Home ended well");
        }
    }
}

/// How many pixels of the part `r` differ by more than a little.
fn other(a: &[u32], b: &[u32], r: Rect) -> usize {
    let far = |a: u32, b: u32| (0..3).any(|k| (a >> (8 * k) & 255).abs_diff(b >> (8 * k) & 255) > 6);
    (r.y0..r.y1).flat_map(|y| (r.x0..r.x1).map(move |x| y as usize * W + x as usize)).filter(|&i| far(a[i], b[i])).count()
}
const WHOLE: Rect = Rect { x0: 0, y0: 0, x1: W as i32, y1: H as i32 };
const FOOT: Rect = Rect { x0: 0, y0: 1420, x1: W as i32, y1: H as i32 };
/// Black, as the liquid at the foot is on a light page.
fn black(px: &[u32], at: (f32, f32)) -> bool {
    px[(at.1 * 2.0) as usize * W + (at.0 * 2.0) as usize] & 0xFF < 0x30
}

/// A tile is held: with that it lifts and all of them can be moved, and nothing else is asked. Let go it lies down again, and until a finger comes nothing moves and nothing is drawn; Done at the phone's top edge ends it, and Home stands there as it did.
#[test]
fn a_tile_that_is_held_lifts_and_let_go_lies_down_again() {
    let mut p = Phone::on(true, &[]);
    let home = p.picture();
    let at = p.tile("compass");
    p.down(at);
    p.waits(200);
    assert!(p.asked("top say edit").is_empty(), "not yet");
    let before = p.shown();
    p.until("the phone's top edge says Done", |p| !p.asked("top say edit").is_empty());
    p.until("it lifts", |p| p.shown() > before + 15);
    p.waits(400);
    p.shot("loop-1-held");
    assert!(p.asked("installed").len() == 1, "asked once");
    let held = p.picture();
    let corner = Rect::new((at.0 * 2.0) as i32 - 172, (at.1 * 2.0) as i32 - 40, (at.0 * 2.0) as i32 - 167, (at.1 * 2.0) as i32 + 40);
    assert!(other(&held, &home, corner) > 100, "the tile is larger than its place");
    assert!([(108.0, 740.0), (252.0, 740.0)].iter().all(|&(x, _)| black(&held, (x + 25.0, 790.0))), "both stand at the foot");
    p.up();
    p.waits(700);
    let (a, n) = (p.picture(), p.shown());
    p.waits(600);
    assert!(p.shown() == n && other(&a, &p.picture(), WHOLE) == 0, "nothing moves: {} pictures", p.shown() - n);
    assert!(other(&a, &home, WHOLE) > 200, "and it can be seen that they can be moved: the foot is there");
    let hushed = |p: &Phone| p.asked("top say edit").last().is_some_and(|a| a == "top say edit");
    assert!(!hushed(&p));
    p.answered("edit tap\n");
    p.until("Done is gone", hushed);
    p.rests();
    p.shot("loop-2-ended");
    assert_eq!(other(&p.picture(), &home, WHOLE), 0, "Home as it was");
    assert!(p.on_home().len() == APPS.len() && p.asked("uninstall").is_empty() && p.asked("open").is_empty());
    // (and a finger that is there for less than that opens the app, though all was made ready)
    p.down(at);
    p.waits(180);
    p.up();
    p.until("it opens", |p| !p.asked("open /apps/compass").is_empty());
}

/// Light turns into dark: the first thing Home hands over in the other look is all of it, whole, and that is all there is of it. (Until then the glass has it as it was, and then the one goes into the other: runtime/open/turn.rs.)
#[test]
fn in_another_look_all_of_home_is_handed_over_at_once() {
    let mut p = Phone::on(true, &[]);
    for (rev, dark) in [("4712", true), ("4713", false)] {
        p.glass.lock().unwrap().parts.clear();
        for (key, value) in if dark { [("fp.appearance", "dark"), ("fp.ground", "950"), ("fp.box", "850")] } else { [("fp.appearance", "light"), ("fp.ground", "theme"), ("fp.box", "theme")] } {
            p.sets(key, value);
        }
        p.sets("fp.rev", rev);
        let told = Instant::now();
        p.event(LIFECYCLE, 0, 0, CONFIG_CHANGED);
        p.until("it is there", |p| p.glass.lock().unwrap().shown > 0 && !p.glass.lock().unwrap().parts.is_empty());
        println!("Home in the other look after {} ms", told.elapsed().as_millis());
        let first = p.glass.lock().unwrap().parts[0];
        assert_eq!((first, p.picture()[5] & 0xFF < 0x30), (WHOLE, dark));
        p.rests();
        assert!(p.glass.lock().unwrap().parts.iter().all(|r| *r != WHOLE || *r == first));
        p.shot(if dark { "loop-9-dark" } else { "loop-9-light" });
    }
}

/// Held and carried to the trash in one go, an app one installed goes, and is back with a touch. Thrown away again, and one of the phone's own after it: the first is deleted from the phone then, the other is never deleted, and
/// is back when moving is over. After that the trash is gone, nothing of it stands in Home, and nothing goes along with the tiles as they are pushed on.
#[test]
fn from_the_hold_to_the_trash_and_back() {
    let mut p = Phone::on(true, &[]);
    const TRASH: (f32, f32) = (108.0, 752.0);
    let throws = |p: &mut Phone, name: &str, held: bool| {
        p.down(p.tile(name));
        p.waits(if held { 480 } else { 150 });
        p.goes((120.0, 560.0), 160);
        p.goes(TRASH, 160);
        p.shot(&format!("loop-3-{name}-over"));
        p.up();
        p.waits(900);
        p.shot(&format!("loop-3-{name}-in"));
    };
    let push = |p: &mut Phone, by: f32| {
        p.down((330.0, 500.0));
        p.goes((330.0, 500.0 + by), 70);
        p.up();
        p.rests();
    };
    let before = p.picture();
    throws(&mut p, "tide", true);
    let without = p.picture();
    assert!(p.asked("uninstall").is_empty() && other(&before, &without, FOOT) > 1000);
    p.tap(TRASH);
    p.waits(900);
    throws(&mut p, "tide", false);
    assert!(p.asked("uninstall").is_empty(), "it can be had back");
    throws(&mut p, "compass", false);
    p.until("the one before is deleted", |p| p.asked("uninstall") == ["uninstall tide"]);
    // a touch where nothing is: enough
    p.tap((180.0, 300.0));
    p.rests();
    p.shot("loop-4-undo-alone");
    let alone = p.picture();
    assert!(black(&alone, (180.0, 749.0)) && !black(&alone, (60.0, 780.0)), "the trash alone, in the middle");
    p.tap((180.0, 760.0));
    p.waits(200);
    p.rests();
    p.shot("loop-5-back");
    let back = p.picture();
    assert!(FOOT.y0 < 1600 && (0..36).all(|x| !black(&back, (x as f32 * 10.0 + 5.0, 799.0))), "the trash is gone");
    push(&mut p, -160.0);
    p.shot("loop-6-pushed");
    let clean = |p: &mut Phone, rev: &str| {
        // (drawn anew, all of it: the same)
        let was = p.picture();
        p.sets("fp.rev", rev);
        p.event(LIFECYCLE, 0, 0, CONFIG_CHANGED);
        p.waits(300);
        p.rests();
        let now = p.picture();
        let wrong: Vec<(usize, usize)> = (0..W * H).filter(|&i| now[i] != was[i]).map(|i| (i % W, i / W)).collect();
        let on = |k: fn(&(usize, usize)) -> usize| (wrong.iter().map(k).min(), wrong.iter().map(k).max());
        p.shot(&format!("loop-clean-{rev}"));
        assert_eq!(other(&now, &was, WHOLE), 0, "nothing of the foot is in Home's picture (look {rev}, columns {:?}, rows {:?})", on(|p| p.0), on(|p| p.1));
    };
    clean(&mut p, "4712");
    assert!(p.on_home().contains(&"compass".to_string()) && !p.on_home().contains(&"tide".to_string()));
    assert_eq!(p.asked("uninstall"), ["uninstall tide"], "one of the phone's own is not deleted");
    // and nobody wants it back: after seven seconds it goes, and the trash with it, while Home is at rest
    push(&mut p, 200.0);
    clean(&mut p, "4713");
    throws(&mut p, "vane", true);
    p.tap((180.0, 300.0));
    p.rests();
    assert!(black(&p.picture(), (180.0, 749.0)) && p.asked("uninstall").len() == 1);
    p.until("it is deleted", |p| p.asked("uninstall") == ["uninstall tide", "uninstall vane"]);
    p.waits(300);
    p.rests();
    push(&mut p, -60.0);
    p.shot("loop-8-gone");
    clean(&mut p, "4714");
}

/// What is made is installed while somebody looks on: the flower gets whole in the app's own tile, and becomes its sign, all by itself. (28 December: it stood there as a flower until Home was opened again.)
#[test]
fn a_flower_becomes_the_sign_of_the_app_while_one_looks_on() {
    // (it comes while its build is on its way, or only then said to be: both were seen)
    for on_its_way in ["ready", "installing"] {
        becomes_its_sign(on_its_way);
    }
}
fn becomes_its_sign(on_its_way: &str) {
    let mut p = Phone::on(true, &[]);
    p.sets("agent.build", "building|Water~Counter|40");
    p.until("it is being made", |p| p.tile("music").0 < 180.0);
    p.waits(900);
    p.sets("agent.build", &format!("{on_its_way}|Water~Counter|92"));
    p.waits(700);
    has().as_mut().unwrap().apps.push(("water".into(), "Water Counter".into()));
    has().as_mut().unwrap().installed.push("water".into());
    p.event(LIFECYCLE, 0, 0, violet::device::APPS_CHANGED);
    p.until("the app has a tile", |p| p.on_home().iter().any(|n| n == "water"));
    p.waits(300);
    p.shot("made-0-there");
    let stood = p.tile("music");
    p.sets("agent.build", "installed|Water~Counter");
    let place = has().as_ref().unwrap().tiles["water"];
    p.waits(4200);
    p.shot("made-1-looked-on");
    let looked_on = p.picture();
    assert_eq!(p.tile("music"), stood, "no tile moves any more: it was there once, not twice");
    // (drawn anew, all of it)
    p.sets("fp.rev", "4712");
    p.event(LIFECYCLE, 0, 0, CONFIG_CHANGED);
    p.waits(400);
    p.rests();
    p.shot("made-2-anew");
    assert_eq!(other(&looked_on, &p.picture(), place), 0, "it is its sign, and the tile is as on every other day");
}

/// An app that is tried on this phone while it is still being made (her Mac does that in its preview) stands on Home once: as its build, and as itself from the moment it is installed.
#[test]
fn an_app_that_is_only_tried_stands_there_once() {
    let mut p = Phone::on(true, &[]);
    p.sets("agent.build", "building|Coin~Flip|60");
    p.until("it is being made", |p| p.tile("music").0 < 180.0);
    has().as_mut().unwrap().apps.push(("coin".into(), "Coin Flip".into()));
    has().as_mut().unwrap().installed.push("coin".into());
    p.event(LIFECYCLE, 0, 0, violet::device::APPS_CHANGED);
    p.waits(1500);
    let stood = p.tile("music");
    assert!(!p.on_home().iter().any(|n| n == "coin"), "it is only tried");
    for says in ["ready|Coin~Flip|88", "installing|Coin~Flip|92"] {
        p.sets("agent.build", says);
        p.event(LIFECYCLE, 0, 0, violet::device::APPS_CHANGED);
        p.waits(1300);
        assert!(!p.on_home().iter().any(|n| n == "coin") && p.tile("music") == stood, "{says}: once");
    }
    p.sets("agent.build", "installed|Coin~Flip");
    p.event(LIFECYCLE, 0, 0, violet::device::APPS_CHANGED);
    p.until("it is there", |p| p.on_home().iter().any(|n| n == "coin"));
    p.waits(4200);
    assert_eq!(p.tile("music"), stood, "in the place it was made in");
    let looked_on = p.picture();
    let place = has().as_ref().unwrap().tiles["coin"];
    p.sets("fp.rev", "4713");
    p.event(LIFECYCLE, 0, 0, CONFIG_CHANGED);
    p.waits(400);
    p.rests();
    assert_eq!(other(&looked_on, &p.picture(), place), 0, "and it is its sign");
}
