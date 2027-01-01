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
    running: Vec<String>,
    edge: bool,
    asked: Vec<String>,
    answers: String,
    tiles: BTreeMap<String, Rect>,
    /// It takes so long to say what is installed, and answers nobody else meanwhile; and what Home's loop itself waited for an answer to.
    thinks: Duration,
    waited: Vec<String>,
}
/// Home's loop waits for a touch, or for the time to ask how the phone is, and for nothing else: since when (main.rs says so itself. It was waited for 0.7 s in which it showed nothing, some thirty times: half of what this suite took).
static STILL: Mutex<(bool, Option<Instant>)> = Mutex::new((false, None));
/// No picture of a film, no sound and no app that is about to open is waited for.
pub fn nothing_comes(is: bool) {
    STILL.lock().unwrap_or_else(|e| e.into_inner()).0 = is;
}
pub fn waits_for(a_touch: bool) {
    let mut still = STILL.lock().unwrap_or_else(|e| e.into_inner());
    still.1 = Some(Instant::now()).filter(|_| a_touch && still.0);
    if !a_touch {
        still.0 = false;
    }
}
static PHONE: Mutex<Option<Has>> = Mutex::new(None);
const LOOP: &str = "home-loop";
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
    if std::thread::current().name() == Some(LOOP) {
        p.waited.push(line.into());
    }
    if line == "installed" {
        std::thread::sleep(p.thinks);
    }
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
        ["running"] => p.running.join(" "),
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
    /// Home's own surface, which the phone reads whenever a window moves over Home: where its first pixel is.
    page: usize,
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
        let mut phone = Phone::laid(edge, looks, None);
        phone.rests();
        phone
    }
    /// The same with `kept` as what Home keeps of its tiles (edit.rs), and Home has only just begun.
    fn laid(edge: bool, looks: &[(&str, &str)], kept: Option<&str>) -> Phone {
        Self::with(edge, looks, kept, 0)
    }
    /// The same with so many apps more, `more1` and on, installed as well.
    fn with(edge: bool, looks: &[(&str, &str)], kept: Option<&str>, more: usize) -> Phone {
        let look = violet::faceplate::look::hold_worn();
        let mut dress = violet::faceplate::look::PHONE_BASE.to_vec();
        dress.extend(looks);
        let mut p = Has { edge, apps: APPS.map(|(a, b)| (a.into(), b.into())).into(), installed: ["weather", "tide", "vane", "wick"].map(String::from).into(), ..Has::default() };
        for n in 1..=more {
            p.apps.push((format!("more{n}"), format!("More {n}")));
            p.installed.push(format!("more{n}"));
        }
        p.settings = dress.iter().map(|(k, v)| (format!("fp.{k}"), v.replace(' ', "_"))).collect();
        p.settings.extend([("fp.v", "21"), ("fp.rev", "4711"), ("fp.mineApps", "weather")].map(|(k, v)| (k.to_string(), v.to_string())));
        *has() = Some(p);
        let _ = std::fs::remove_file(layout());
        if let Some(kept) = kept {
            std::fs::write(layout(), kept).unwrap();
        }
        crate::edit::keeps_in(Some(layout()));
        violet::device::answers(Some(Box::new(answers)));
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&dress));
        // (as `main` says it)
        violet::faceplate::look::dark_too();
        violet::faceplate::refresh();
        let glass = Arc::new(Mutex::new(Glass { px: vec![0; W * H], shown: 0, last: Instant::now(), parts: Vec::new(), page: 0 }));
        let sees = Arc::clone(&glass);
        let screen = Screen::of_memory(move |px, r| {
            let mut g = sees.lock().unwrap();
            for y in r.y0..r.y1 {
                let row = y as usize * W;
                g.px[row + r.x0 as usize..row + r.x1 as usize].copy_from_slice(&px[row + r.x0 as usize..row + r.x1 as usize]);
            }
            (g.shown, g.last, g.page) = (g.shown + 1, Instant::now(), px.as_ptr() as usize);
            g.parts.push(r);
        })
        .unwrap();
        let (tell, events) = mpsc::channel();
        let home = std::thread::Builder::new().name(LOOP.into()).spawn(move || super::lives(screen, events)).unwrap();
        let mut phone = Phone { glass, tell: Some(tell), home: Some(home), began: Instant::now(), finger: (0.0, 0.0), _look: look };
        phone.until("Home stands", |p| p.glass.lock().unwrap().shown > 0 && !has().as_ref().unwrap().tiles.is_empty());
        phone
    }
    pub fn event(&self, kind: u16, x: i32, y: i32, value: i32) {
        self.says(kind, 0, x, y, value);
    }
    fn says(&self, kind: u16, code: u16, x: i32, y: i32, value: i32) {
        let e = Event { t_us: 1_000_000 + self.began.elapsed().as_micros() as u64, kind, code, x, y, value };
        // (it has something to do)
        STILL.lock().unwrap_or_else(|e| e.into_inner()).1 = None;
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
    /// Nothing moves, and nothing is about to: the loop has said so for a moment, and nothing was shown in that.
    pub fn rests(&mut self) {
        const MOMENT: Duration = Duration::from_millis(60);
        self.until("nothing moves", |p| p.glass.lock().unwrap().last.elapsed() > MOMENT && STILL.lock().unwrap_or_else(|e| e.into_inner()).1.is_some_and(|since| since.elapsed() > MOMENT));
    }
    pub fn picture(&self) -> Vec<u32> {
        self.glass.lock().unwrap().px.clone()
    }
    /// Home's own surface as it stands (at rest, when nobody draws in it).
    fn page(&self) -> Vec<u32> {
        let at = self.glass.lock().unwrap().page as *const u32;
        // SAFETY: the surface of a test lives for good (device.rs `of_memory`), and has W x H pixels.
        unsafe { std::slice::from_raw_parts(at, W * H) }.to_vec()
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
    if crate::alone::ran() {
        return;
    }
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
    assert!(black(&held, (180.0, 790.0)) && black(&held, (239.0, 790.0)) && !black(&held, (340.0, 790.0)), "Remove and Mod stand at the foot, and no more: it is a part of the phone, and nobody's to give away");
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

/// (The owner, 28 December: "it needs to be easier to like move these widgets around and swap them".) The finger that held it carries it on without lifting, and it changes places with the one it is carried to. After that a finger has any of them
/// at once, also while the last one still flies; and two of them have Home, for which the phone says where each finger is as long as tiles can be moved, and no longer.
#[test]
fn the_finger_that_held_it_carries_it_on() {
    if crate::alone::ran() {
        return;
    }
    use violet::device::{MT_DOWN, MT_MOVE, MT_UP};
    let mut p = Phone::on(true, &[]);
    let (a, b, c) = (p.tile("compass"), p.tile("tide"), p.tile("notes"));
    p.down(a);
    p.until("it lifts", |p| !p.asked("top say edit").is_empty());
    p.goes(b, 260);
    p.up();
    // (and at once the next one)
    p.waits(20);
    p.down(c);
    p.goes(a, 260);
    p.up();
    p.answered("edit tap\n");
    p.until("Done is gone", |p| p.asked("top say edit").last().is_some_and(|a| a == "top say edit"));
    p.rests();
    // (it says where they stand as something comes in front of it)
    let says = |p: &mut Phone| {
        p.event(LIFECYCLE, 0, 0, violet::device::FOCUS_LOST);
        p.waits(120);
        p.event(LIFECYCLE, 0, 0, violet::device::FOCUS_GAINED);
        p.waits(120);
        p.rests();
    };
    says(&mut p);
    assert_eq!((p.tile("compass"), p.tile("notes"), p.tile("tide")), (b, a, c), "each stands where it was carried to");
    assert_eq!(p.asked("multitouch"), ["multitouch 1", "multitouch 0"]);
    // two fingers, a moment one after the other: Home goes with them, and no tile
    p.down(p.tile("settings"));
    p.until("it lifts", |p| p.asked("top say edit").len() == 3);
    p.waits(300);
    p.up();
    p.waits(500);
    let (was, x) = (p.tile("tide"), 100.0);
    let of = |p: &Phone, kind, id, y: f32, there| p.says(kind, id, (x + 90.0 * f32::from(id)) as i32 * 2, (y * 2.0) as i32, there);
    p.down((x, 500.0));
    of(&p, MT_DOWN, 0, 500.0, 1);
    p.waits(40);
    p.up();
    p.down((x + 90.0, 500.0));
    of(&p, MT_DOWN, 1, 500.0, 2);
    for k in 1..=12 {
        of(&p, MT_MOVE, 0, 500.0 - 5.0 * k as f32, 2);
        of(&p, MT_MOVE, 1, 500.0 - 5.0 * k as f32, 2);
        p.waits(12);
    }
    p.waits(80);
    of(&p, MT_UP, 0, 440.0, 1);
    p.up();
    of(&p, MT_UP, 1, 440.0, 0);
    p.answered("edit tap\n");
    p.until("Done is gone", |p| p.asked("top say edit").len() == 4);
    p.rests();
    says(&mut p);
    let now = p.tile("tide");
    assert!(now.0 == was.0 && (30.0..=70.0).contains(&(was.1 - now.1)), "Home has gone up with them: {was:?} {now:?}");
}

/// (The log of the owner's phone, 28 December, at every hold: "home: the loop stood 137 ms".) On a Home with many more tiles than one sees, and a phone that takes a tenth of a second to say what is installed, a tile is held and pulled at once, and then moving is over: from the hold
/// on no turn of the loop takes longer than a few of the pictures in which a tile is carried, and the loop waits for no answer.
#[test]
fn the_loop_never_stands_as_a_tile_is_taken() {
    if crate::alone::ran() {
        return;
    }
    use violet::shop::meter;
    let mut p = Phone::with(true, &[], None, 16);
    p.rests();
    has().as_mut().unwrap().thinks = Duration::from_millis(120);
    let mut best = (f64::MAX, 1.0f64);
    // (a computer that others use as well gives somebody else its turn now and then: the best of some)
    for n in 1..=5 {
        let at = p.tile("compass");
        p.down(at);
        p.waits(250);
        meter::kept(true);
        has().as_mut().unwrap().waited.clear();
        p.until("it lifts", |p| p.asked("top say edit").len() > 2 * (n - 1));
        p.goes((at.0 + 40.0, at.1 + 30.0), 260);
        let mut turns = meter::kept(false);
        assert_eq!(has().as_ref().unwrap().waited, Vec::<String>::new(), "it asks nobody while a tile is taken");
        p.goes(at, 60);
        p.up();
        p.waits(400);
        // (and as it is over)
        meter::kept(true);
        has().as_mut().unwrap().waited.clear();
        p.answered("edit tap\n");
        p.until("Done is gone", |p| p.asked("top say edit").len() == 2 * n);
        p.waits(500);
        turns.extend(meter::kept(false));
        assert_eq!(has().as_ref().unwrap().waited, ["top answers"], "it asks what was answered, and nothing else");
        p.rests();
        let mut usual: Vec<f64> = turns.iter().map(|t| t.as_secs_f64() * 1000.0).filter(|t| *t > 0.3).collect();
        usual.sort_by(f64::total_cmp);
        let (longest, usual) = (*usual.last().unwrap(), usual[usual.len() / 2]);
        if longest / usual < best.0 / best.1 {
            best = (longest, usual);
        }
        if longest < 3.0 * usual + 1.0 {
            return;
        }
    }
    panic!("a turn of {:.1} ms, where {:.1} is usual", best.0, best.1);
}

/// (The log of the owner's phone, 28 December: "home: movement 39 frames in 763 ms, max 85.6 ms", the first time search was opened after a start, and never after that.) What it needs is there before anybody asks: the first opening has no turn that
/// takes longer than the next one's have.
#[test]
fn the_first_search_opens_as_the_second_does() {
    if crate::alone::ran() {
        return;
    }
    use violet::shop::meter;
    let mut p = Phone::with(true, &[], None, 8);
    p.rests();
    let mut opens = |p: &mut Phone| {
        meter::kept(true);
        p.event(LIFECYCLE, 0, 0, violet::device::SEARCH);
        p.waits(1100);
        let turns: Vec<f64> = meter::kept(false).iter().map(|t| (t.as_secs_f64() * 1e5).round() / 100.0).collect();
        println!("search opens in turns of {turns:?} ms");
        p.tap((180.0, 330.0));
        p.waits(500);
        p.rests();
        turns
    };
    let longest = |turns: Vec<f64>| turns.into_iter().fold(0.0, f64::max);
    let first = longest(opens(&mut p));
    let next = longest(opens(&mut p)).max(longest(opens(&mut p)));
    assert!(first < 2.0 * next + 1.0, "a turn of {first} ms, where {next} is the longest after that");
}

/// (The owner, 28 December: "for apps you downloaded I also want the option for modding there, where you can drag it over that and then you open the agent with that".) Held, and carried over Mod or that touched: Violet comes in front, once, and moving is
/// over; the app is where it was and nothing of it is gone.
#[test]
fn an_app_let_go_over_mod_goes_to_violet() {
    if crate::alone::ran() {
        return;
    }
    for carried in [true, false] {
        let mut p = Phone::on(true, &[]);
        let before = p.on_home();
        p.down(p.tile("tide"));
        p.until("it lifts", |p| !p.asked("top say edit").is_empty());
        p.waits(700);
        if carried {
            p.goes((239.0, 752.0), 260);
            p.shot("loop-mod-over");
            p.up();
        } else {
            p.up();
            p.waits(400);
            p.tap((239.0, 752.0));
        }
        p.until("Violet is asked for", |p| !p.asked("open /apps/agent").is_empty());
        p.until("Done is gone", |p| p.asked("top say edit").last().is_some_and(|a| a == "top say edit"));
        p.waits(300);
        p.rests();
        p.shot("loop-mod-after");
        assert_eq!((p.asked("open /apps/agent").len(), p.asked("uninstall").len(), p.on_home()), (1, 0, before), "carried {carried}");
        // (drawn anew, all of it: nothing of the foot is left)
        let home = p.picture();
        p.sets("fp.rev", "4712");
        p.event(LIFECYCLE, 0, 0, CONFIG_CHANGED);
        p.waits(300);
        p.rests();
        assert_eq!(other(&p.picture(), &home, WHOLE), 0, "Home at rest");
    }
}

/// Light turns into dark: the first thing Home hands over in the other look is all of it, whole, and that is all there is of it. (Until then the glass has it as it was, and then the one goes into the other: runtime/open/turn.rs.)
#[test]
fn in_another_look_all_of_home_is_handed_over_at_once() {
    if crate::alone::ran() {
        return;
    }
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

/// Where the trash is: as long as something lies in it, and beside Mod as an app is carried there.
const TRASH: (f32, f32) = (180.0, 752.0);
const TO_THE_TRASH: (f32, f32) = (112.0, 752.0);
fn throws(p: &mut Phone, name: &str, held: bool) {
    p.down(p.tile(name));
    p.waits(if held { 480 } else { 150 });
    p.goes((120.0, 560.0), 160);
    p.goes(TO_THE_TRASH, 160);
    p.shot(&format!("loop-3-{name}-over"));
    p.up();
    p.waits(900);
    p.shot(&format!("loop-3-{name}-in"));
}
fn push(p: &mut Phone, by: f32) {
    p.down((330.0, 500.0));
    p.goes((330.0, 500.0 + by), 70);
    p.up();
    p.rests();
}
/// Drawn anew, all of it is the same.
fn clean(p: &mut Phone, rev: &str) {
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
}

/// Held and carried to the trash in one go, an app one installed goes, and is back with a touch. Thrown away again, and one of the phone's own after it: the first is deleted from the phone then, the other is never deleted, and
/// is back when moving is over. After that the trash is gone, nothing of it stands in Home, and nothing goes along with the tiles as they are pushed on.
#[test]
fn from_the_hold_to_the_trash_and_back() {
    if crate::alone::ran() {
        return;
    }
    let mut p = Phone::on(true, &[]);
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
    clean(&mut p, "4712");
    assert!(p.on_home().contains(&"compass".to_string()) && !p.on_home().contains(&"tide".to_string()));
    assert_eq!(p.asked("uninstall"), ["uninstall tide"], "one of the phone's own is not deleted");
    push(&mut p, 200.0);
    clean(&mut p, "4713");
}
/// And nobody wants it back: after seven seconds it goes, and the trash with it, while Home is at rest.
#[test]
fn what_nobody_wants_back_goes_from_the_trash() {
    if crate::alone::ran() {
        return;
    }
    let mut p = Phone::on(true, &[]);
    throws(&mut p, "vane", true);
    p.tap((180.0, 300.0));
    p.rests();
    assert!(black(&p.picture(), (180.0, 749.0)) && p.asked("uninstall").is_empty());
    p.until("it is deleted", |p| p.asked("uninstall") == ["uninstall vane"]);
    p.waits(300);
    p.rests();
    push(&mut p, -60.0);
    p.shot("loop-8-gone");
    clean(&mut p, "4714");
}

/// What is made is installed while somebody looks on: the flower gets whole in the app's own tile, and becomes its sign, all by itself. (28 December: it stood there as a flower until Home was opened again.)
/// (It comes while its build is on its way, or only then said to be: both were seen. And it is whatever one has for an app that is made: her ring, or one of the flowers of the OS Store.)
#[test]
fn a_ring_becomes_the_sign_of_the_app_while_one_looks_on() {
    becomes_its_sign("ready", "ring");
}
#[test]
fn a_ring_that_is_still_installed_becomes_it_too() {
    becomes_its_sign("installing", "ring");
}
#[test]
fn a_flower_becomes_it_too() {
    becomes_its_sign("ready", "flower");
}
#[test]
fn a_blossom_becomes_it_too() {
    becomes_its_sign("installing", "blossom");
}
fn becomes_its_sign(on_its_way: &str, work: &str) {
    if crate::alone::ran() {
        return;
    }
    let mut p = Phone::on(true, &[("work", work)]);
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
    p.shot(&format!("made-0-there-{work}"));
    let stood = p.tile("music");
    p.sets("agent.build", "installed|Water~Counter");
    let place = has().as_ref().unwrap().tiles["water"];
    p.waits(4200);
    p.shot(&format!("made-1-looked-on-{work}"));
    let looked_on = p.picture();
    assert_eq!(p.tile("music"), stood, "no tile moves any more: it was there once, not twice");
    // (drawn anew, all of it)
    p.sets("fp.rev", "4712");
    p.event(LIFECYCLE, 0, 0, CONFIG_CHANGED);
    p.waits(400);
    p.rests();
    p.shot(&format!("made-2-anew-{work}"));
    assert_eq!(other(&looked_on, &p.picture(), place), 0, "it is its sign, and the tile is as on every other day");
}

/// An app that is tried on this phone while it is still being made (her Mac does that in its preview) stands on Home once: as its build, and as itself from the moment it is installed.
#[test]
fn an_app_that_is_only_tried_stands_there_once() {
    if crate::alone::ran() {
        return;
    }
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

/// Where `a` and `b` are not the same: how many pixels, and round what.
fn unlike(a: &[u32], b: &[u32]) -> (usize, [usize; 4]) {
    let all: Vec<(usize, usize)> = (0..W * H).filter(|&i| (a[i] ^ b[i]) & 0xFF_FFFF != 0).map(|i| (i % W, i / W)).collect();
    let of = |k: fn(&(usize, usize)) -> usize| (all.iter().map(k).min().unwrap_or(0), all.iter().map(k).max().unwrap_or(0));
    let ((x0, x1), (y0, y1)) = (of(|p| p.0), of(|p| p.1));
    (all.len(), [x0, y0, x1, y1])
}

/// Numbers that look like chance and are the same every time.
struct Chance(u64);
impl Chance {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn of<T: Copy>(&mut self, all: &[T]) -> T {
        all[(self.next() % all.len() as u64) as usize]
    }
    fn to(&mut self, a: i32, b: i32) -> i32 {
        a + (self.next() % (b - a + 1) as u64) as i32
    }
}

/// The owner, 28 December, with a photo of a tile the lower part of which was still pressed: "sometimes on returning to the home screen some widgets glitch and have edges too". Applications are opened out of their tiles and come home again in every
/// order one can think of: tapped short and long, scrolled a little before and after, tapped once more while the window is still on its way, with another application open meanwhile, as an app runs that did not or is installed, as light turns into dark, and right after Home began. After each of them, once nothing moves, Home is one picture: the
/// glass has what Home has in its surface (which the phone shows round every window, so nothing may be drawn there and not be handed over), and that is Home as it is when all of it is drawn anew.
#[test]
fn whatever_opens_and_comes_home_home_is_one_picture_at_rest() {
    if crate::alone::ran() {
        return;
    }
    // (`SEEDS=7,26,3,5 ROUNDS=14` tries many more of them, for five minutes: of 42 rounds 15 left something behind before that was cured)
    let seeds: Vec<u64> = std::env::var("SEEDS").ok().map_or(vec![3], |s| s.split(',').filter_map(|n| n.parse().ok()).collect());
    let rounds: usize = std::env::var("ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(4);
    let mut wrong = Vec::new();
    for seed in seeds {
        wrong.extend(comes_home(seed, rounds));
    }
    assert!(wrong.is_empty(), "{} of them left something behind:\n{}", wrong.len(), wrong.join("\n"));
}
/// The same in another order (a process of its own: both go in real time).
#[test]
fn whatever_opens_and_comes_home_in_another_order() {
    if crate::alone::ran() {
        return;
    }
    let wrong = comes_home(26, 4);
    assert!(wrong.is_empty(), "{} of them left something behind:\n{}", wrong.len(), wrong.join("\n"));
}
fn comes_home(seed: u64, rounds: usize) -> Vec<String> {
    let kept = r#"{"order":["missions","music","weather","compass","notes","tide","settings","store","vane","wick"],"sizes":{"weather":"Full","tide":"Full","notes":"Quarter"},"known_installed":["weather","tide","vane","wick"]}"#;
    let mut p = Phone::laid(true, &[], Some(kept));
    let (mut by, mut wrong, mut rev) = (Chance(seed * 0x9E37_79B9 + 1), Vec::new(), 4800);
    let first = has().as_ref().unwrap().tiles["missions"].y0 / 2;
    let (mut new, mut dark) = (0, false);
    for round in 0..rounds {
        let mut did = Vec::new();
        // (never past the top: that is the way to the search)
        let room = std::cell::Cell::new(first - has().as_ref().unwrap().tiles["missions"].y0 / 2);
        let scrolls = |p: &mut Phone, by: &mut Chance, did: &mut Vec<String>| {
            let (dy, ms) = (by.of(&[-150, -90, -40, -18, 25, 60, 130]), by.to(50, 160));
            let dy = if dy > room.get() { -dy } else { dy };
            room.set(if dy < 0 { room.get() - dy / 2 } else { 0 });
            p.down((250.0, 440.0));
            p.goes((250.0, (440 + dy) as f32), ms as u64);
            p.up();
            did.push(format!("scrolled {dy}"));
        };
        if by.to(0, 2) == 0 {
            scrolls(&mut p, &mut by, &mut did);
            p.waits(by.of(&[0, 40, 400]));
        }
        for _ in 0..by.to(1, 3) {
            // (a tile of which at least a part is on the glass, and where on it)
            let there: Vec<(String, Rect)> = has().as_ref().unwrap().tiles.iter().filter_map(|(n, r)| Some((n.clone(), r.intersect(Rect::new(0, 90, W as i32, 1560)))).filter(|(_, r)| r.height() > 24)).collect();
            assert!(!there.is_empty(), "no tile to touch: {:?}, {}", has().as_ref().unwrap().tiles, did.join("; "));
            let (name, r) = there[(by.next() % there.len() as u64) as usize].clone();
            let at = (by.to(r.x0 + 8, r.x1 - 9) as f32 / 2.0, by.to(r.y0 + 8, r.y1 - 9) as f32 / 2.0);
            let opened = p.asked("open ").len();
            let held = by.of(&[4, 20, 60, 110, 190]);
            p.down(at);
            p.waits(held);
            p.up();
            let began = Instant::now();
            while p.asked("open ").len() == opened && began.elapsed() < Duration::from_millis(300) {
                p.waits(1);
            }
            if p.asked("open ").len() == opened {
                did.push(format!("{name} touched for {held}"));
                continue;
            }
            // it runs now, and perhaps another one is put on the phone just then
            {
                let mut p = has();
                let p = p.as_mut().unwrap();
                p.running = vec![format!("/apps/{name}"), "/apps/settings".into()];
            }
            if by.to(0, 7) == 0 && new < 3 {
                new += 1;
                // (Home shows it from its top)
                room.set(0);
                has().as_mut().unwrap().apps.push((format!("kite{new}"), format!("Kite {new}")));
                has().as_mut().unwrap().installed.push(format!("kite{new}"));
                p.event(LIFECYCLE, 0, 0, violet::device::APPS_CHANGED);
                did.push(format!("kite{new} installed"));
            }
            // it comes in front, and Home hears of that
            p.waits(by.of(&[0, 0, 5, 30]));
            p.event(LIFECYCLE, 0, 0, violet::device::FOCUS_LOST);
            let away = by.of(&[0, 10, 60, 200, 500]);
            p.waits(away);
            // (light turns into dark meanwhile, or back)
            if by.to(0, 6) == 0 {
                dark = !dark;
                rev += 1;
                let look = if dark { [("fp.appearance", "dark"), ("fp.ground", "950"), ("fp.box", "850")] } else { [("fp.appearance", "light"), ("fp.ground", "theme"), ("fp.box", "theme")] };
                look.iter().for_each(|(key, value)| p.sets(key, value));
                p.sets("fp.rev", &rev.to_string());
                p.event(LIFECYCLE, 0, 0, CONFIG_CHANGED);
                did.push(format!("dark {dark}"));
                p.waits(by.of(&[0, 40, 200]));
            }
            let whole = has().as_ref().unwrap().tiles.get(&name).copied().unwrap_or(r);
            // it goes home: Home is in front, and a moment later the window is there (or it lands nowhere: 0, 0)
            p.says(LIFECYCLE, crate::since::CatchUp::FLIES, 0, 0, violet::device::FOCUS_GAINED);
            let flies = by.of(&[0, 60, 180, 330]);
            let meanwhile = by.to(0, 5);
            if meanwhile == 0 {
                scrolls(&mut p, &mut by, &mut did);
            }
            p.waits(flies);
            let into = if by.to(0, 3) == 0 { (0, 0) } else { ((whole.x0 + whole.x1) / 2, (whole.y0 + whole.y1) / 2) };
            p.says(LIFECYCLE, crate::since::CatchUp::LANDED, into.0, into.1, violet::device::FOCUS_GAINED);
            did.push(format!("{name} at {at:?} held {held}, away {away}, home in {flies} to {into:?}"));
            p.waits(by.of(&[0, 30, 90, 250]));
            if by.to(0, 4) == 0 {
                scrolls(&mut p, &mut by, &mut did);
            }
        }
        // (the signs play as Home is seen again, the last of them begins after a second)
        p.waits(900);
        p.rests();
        let (glass, page) = (p.picture(), p.page());
        p.shot(&format!("home-{seed}-{round}-glass"));
        rev += 1;
        p.sets("fp.rev", &rev.to_string());
        let n = p.shown();
        p.event(LIFECYCLE, 0, 0, CONFIG_CHANGED);
        p.waits(60);
        p.rests();
        let anew = p.picture();
        p.shot(&format!("home-{seed}-{round}-anew"));
        for (what, (px, at)) in [("the glass and Home's surface", unlike(&glass, &page)), ("Home as it stood and drawn anew", unlike(&page, &anew))] {
            if px > 0 {
                println!("round {round}: {what}: {px} {at:?}");
                wrong.push(format!("seed {seed}, round {round}: {what}: {px} pixels within {at:?} ({} pictures anew) after {}", p.shown() - n, did.join("; ")));
            }
        }
    }
    wrong
}

#[test]
fn an_app_from_the_mac_waits_for_an_answer_at_the_top_edge() {
    if crate::alone::ran() {
        return;
    }
    let mut p = Phone::on(true, &[]);
    p.sets("agent.offer", "app|ready|0|Blindfold~Chess");
    p.event(LIFECYCLE, 0, 0, CONFIG_CHANGED);
    p.until("install question", |p| !p.asked("top say app-offer-chess-1").is_empty());
    assert!(p.asked("set agent.cmd").is_empty());
    p.answered("app-offer-old no\napp-offer-chess-1 yes");
    p.until("install accepted", |p| !p.asked("set agent.cmd").is_empty());
    let commands = p.asked("set agent.cmd");
    assert_eq!(commands.len(), 1);
    assert!(commands[0].ends_with(":offer_accept"));
    p.until("question withdrawn", |p| p.asked("top say app-offer-chess-1").iter().any(|s| s == "top say app-offer-chess-1"));
}

#[test]
fn declining_an_app_from_the_mac_only_dismisses_it() {
    if crate::alone::ran() {
        return;
    }
    let mut p = Phone::on(true, &[]);
    p.sets("agent.offer", "app|ready|0|Blindfold~Chess");
    p.event(LIFECYCLE, 0, 0, CONFIG_CHANGED);
    p.until("install question", |p| !p.asked("top say app-offer-chess-1").is_empty());
    p.answered("app-offer-chess-1 no");
    p.until("question withdrawn", |p| p.asked("top say app-offer-chess-1").iter().any(|s| s == "top say app-offer-chess-1"));
    let commands = p.asked("set agent.cmd");
    assert_eq!(commands.len(), 1);
    assert!(commands[0].ends_with(":offer_dismiss"));
}
