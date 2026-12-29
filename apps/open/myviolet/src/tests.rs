//! My Violet as somebody uses it: pages that open and go back, a finger that scrolls, an app and its versions, a name, a deletion. And its
//! pages as pictures: MYVIOLET_PREVIEW=dir cargo test -p myviolet preview (MYV_FILM=1: with what moves on them, frame by frame, or only MYV_FILM=version-row,rest-opens; MYV_APP=file.png:
//! what an app looks like that runs).
use super::*;
use crate::facts::{tests::sources, Sources};
use std::sync::Mutex;
use violet::faceplate::look;

static SAID: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// The phone, as far as a test needs it.
fn sys(line: &str) -> String {
    // (how much an app keeps is asked for whenever its page opens: nobody did anything for that)
    if line.starts_with("storage ") {
        return "keeps=1234567\n".into();
    }
    SAID.lock().unwrap().push(line.into());
    if line.starts_with("install-app .remove") { "ok undo\n" } else { "ok\n" }.into()
}
fn said() -> Vec<String> {
    SAID.lock().unwrap().clone()
}

struct Phone {
    hub: Hub,
    show: Show,
    c: Canvas,
    f: Typography,
    old: Fonts,
    now: Instant,
    t: u64,
}

impl Phone {
    fn new(src: Sources) -> Phone {
        let now = violet::frame::time();
        let mut hub = Hub::new(src, now);
        hub.sys = sys;
        hub.leave = |path, text| {
            sys(&format!("{path}: {text}"));
        };
        hub.ask = |wish| {
            sys(&format!("violet: {wish}"));
        };
        hub.go = |app| {
            sys(&format!("opens {app}"));
        };
        hub.out = |app, hub::Spot { at: [x, y, w, h], corner, edge }| {
            sys(&format!("{app} out of {x} {y} {w} {h:.0}, {corner:.1} round, {edge:.1} about it"));
        };
        hub.look.live = |_| None;
        hub.look.folder = looks::tests::folder("phone");
        SAID.lock().unwrap().clear();
        Phone { hub, show: Show::new(), c: Canvas::new(violet::W, violet::H), f: Typography::load(), old: Fonts::load(), now, t: device::monotonic_us() }
    }
    fn frame(&mut self) -> Shown {
        self.now += Duration::from_millis(16);
        self.t += 16_000;
        let shown = self.show.frame(&mut self.hub, &mut self.c, &self.f, &self.old, self.now);
        self.hub.leads_out();
        shown
    }
    /// What is read beside what is drawn has come. (Frames of a test take no time, and reading does.)
    fn reads(&mut self) {
        for _ in 0..1000 {
            self.hub.look.come();
            if !self.hub.look.waits() {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        self.show.dirty = true;
    }
    fn run(&mut self, ms: u64) {
        for _ in 0..ms / 16 {
            self.frame();
        }
    }
    fn touch(&mut self, kind: u16, x: f32, y: f32) {
        let pens = (&self.f, &self.old);
        if !self.show.touched(&mut self.hub, &self.c, pens, Touched { kind, x, y, t_us: self.t }, self.now) {
            if let Some(ask) = self.hub.touched(&self.f, kind, x, y, self.t, self.now) {
                self.show.goes(&mut self.hub, ask, &self.c, pens, self.now);
            }
        }
        self.show.dirty |= self.hub.top().list.tracking() || self.hub.typing.is_some();
    }
    fn tap(&mut self, x: f32, y: f32) {
        self.touch(TOUCH_DOWN, x, y);
        self.run(48);
        self.touch(TOUCH_UP, x, y);
    }
    /// A finger from (x, y) by (dx, dy) in `ms`.
    fn drag(&mut self, x: f32, y: f32, dx: f32, dy: f32, ms: u64) {
        self.goes_down(x, y, dx, dy, ms);
        self.touch(TOUCH_UP, x + dx, y + dy);
    }
    /// A finger that rested at (x, y) goes on to the right, and lifts.
    fn goes_on(&mut self, x: f32, y: f32) {
        for i in 1..=4 {
            self.frame();
            self.touch(TOUCH_MOVE, x + 9.0 * i as f32, y);
        }
        self.touch(TOUCH_UP, x + 36.0, y);
    }
    /// The same, and it stays there.
    fn goes_down(&mut self, x: f32, y: f32, dx: f32, dy: f32, ms: u64) {
        self.touch(TOUCH_DOWN, x, y);
        let n = ms / 16;
        for i in 1..=n {
            self.frame();
            let u = i as f32 / n as f32;
            self.touch(TOUCH_MOVE, x + dx * u, y + dy * u);
        }
    }
    /// The page scrolled to `off`, at once.
    fn scroll(&mut self, off: f32) {
        self.hub.open.last_mut().unwrap().list.set(off);
        self.show.dirty = true;
        self.run(32);
    }
    /// Tap what does `hit`, wherever it is on the page.
    fn on(&mut self, hit: &Hit) {
        if self.hub.top().page.foot.as_ref().is_some_and(|k| k.hit == *hit) {
            return self.tap(180.0, 756.0);
        }
        let [x, y, w, h] = self.place(hit).unwrap_or_else(|| panic!("{hit:?} is not on this page"));
        let off = (y + h / 2.0 - 500.0).clamp(0.0, self.hub.top().page.max());
        // (what floats stays where it is)
        let off = if matches!(hit, Hit::Rest(_)) { 0.0 } else { off };
        self.scroll(off);
        self.tap(x + w / 2.0, y + h / 2.0 - off);
    }
    /// Where on the page something stands that does `hit`, before that is scrolled.
    fn place(&self, hit: &Hit) -> Option<[f32; 4]> {
        self.hub.top().page.place(&self.f, hit, 0.0)
    }
    /// The page of the App Store's kind that is in front.
    fn shop(&self) -> &violet::shop::page::Page<violet::shop::product::Act, ()> {
        &self.hub.top().page.shop.as_ref().expect("it is a page of an app").page
    }
    fn open(&mut self, scr: Scr) {
        self.hub.push(scr, self.now);
        self.show.dirty = true;
    }
    /// The round key on the page of an app, and the `n`th row of the box it brings.
    fn rest(&mut self, id: &str, n: usize) {
        self.on(&Hit::Rest(id.into()));
        self.run(900);
        let (_, y, _, h) = self.hub.question.as_ref().expect("the box").ask.row(n);
        // (the box takes no touch from before it stood there, and frames that took long have left the clock of this phone behind)
        self.t = self.t.max(device::monotonic_us());
        self.tap(120.0, y + h / 2.0);
    }
    /// Nothing moves for a while: the page under the one in front is drawn ahead. How many turns that took.
    fn rests(&mut self) -> usize {
        (0..100).take_while(|_| self.show.rehearse(&self.hub, (&self.f, &self.old), self.now)).count()
    }
    /// Where the left edge of the page in front stands (points), as it is on the glass.
    fn at(&self) -> f32 {
        self.show.pages.at() / SCALE
    }
    /// A page is on its way.
    fn goes(&self) -> bool {
        self.show.pages.on_its_way()
    }
    fn scr(&self) -> &Scr {
        &self.hub.top().scr
    }
    /// The page in front, drawn whole.
    fn whole(&self) -> Canvas {
        let mut c = Canvas::new(violet::W, violet::H);
        page(&self.hub, self.hub.open.len() - 1, &mut c, &self.f, &self.old, self.now);
        c
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Worn {
    Light,
    Ivory,
    Dark,
}
/// One test at a time: they share the look of the phone and what it was told.
pub fn held(worn: Worn) -> std::sync::MutexGuard<'static, ()> {
    let held = look::hold_worn();
    let more: &[(&str, &str)] = match worn {
        Worn::Light => &[("theme", "studio"), ("appearance", "light")],
        Worn::Ivory => &[("theme", "ivory"), ("ground", "100"), ("box", "0"), ("appearance", "light")],
        Worn::Dark => &[("theme", "studio"), ("appearance", "dark"), ("ground", "950"), ("box", "850")],
    };
    look::wear(look::settings_from(&[&[("form", "studio"), ("iconTheme", "marker")], more].concat()));
    held
}

#[test]
fn a_page_comes_from_the_right_and_goes_back() {
    let _held = held(Worn::Light);
    let mut p = Phone::new(sources());
    p.on(&Hit::Open(Scr::Apps(0)));
    assert!(p.goes() && *p.scr() == Scr::Apps(0));
    p.run(800);
    assert!(!p.goes());
    p.on(&Hit::Open(Scr::App("violetcity".into())));
    p.run(800);
    assert_eq!(*p.scr(), Scr::App("violetcity".into()));
    // the round key, then a finger from the left edge that thinks better of it, and one that goes on
    p.tap(34.0, 58.0);
    p.run(800);
    assert_eq!(*p.scr(), Scr::Apps(0));
    p.drag(6.0, 400.0, 60.0, 0.0, 640);
    p.run(800);
    assert_eq!(*p.scr(), Scr::Apps(0), "it did not go far");
    p.drag(6.0, 400.0, 250.0, 4.0, 200);
    p.run(800);
    assert_eq!((p.scr(), p.hub.open.len()), (&Scr::First, 1));
    // Violet's ring, and the row of her model, lead to the same page as the one of her Mac
    for hit in [Hit::From("ring", Scr::Mac), Hit::From("model", Scr::Mac), Hit::Open(Scr::Mac)] {
        p.on(&hit);
        p.run(800);
        assert_eq!(*p.scr(), Scr::Mac);
        p.tap(34.0, 58.0);
        p.run(800);
    }
}

/// Every frame in between is one of the page under it and the page the finger has, as far as it has it.
fn two_pages(p: &Phone) -> bool {
    let mut c = Canvas::new(violet::W, violet::H);
    violet::shop::turn::compose(&mut c, &p.show.pages.top, &p.show.pages.under, p.at() * SCALE);
    c.px[..] == p.c.px[..]
}
/// Page `n` of those that are open as it is at rest.
fn of(p: &Phone, n: usize) -> Canvas {
    let mut c = Canvas::new(violet::W, violet::H);
    page(&p.hub, n, &mut c, &p.f, &p.old, p.now);
    c
}

/// The owner, 26 December: "I wanted this to be universally in place", and of these pages: "really heavy". From the middle of a page the page goes
/// with the finger, one to one, over the one it lies on, and is gone soon after it is let go.
#[test]
fn a_page_is_swiped_back_from_anywhere() {
    let _held = held(Worn::Light);
    for (x, y) in [(8.0, 400.0), (90.0, 520.0), (180.0, 640.0), (250.0, 300.0)] {
        let mut p = Phone::new(Sources { build: "-".into(), ..sources() });
        p.open(Scr::Apps(0));
        p.open(Scr::App("violetcity".into()));
        p.run(3200);
        assert_eq!(p.rests(), 8);
        let under = of(&p, 1);
        p.touch(TOUCH_DOWN, x, y);
        let mut was = 0.0;
        for i in 1..=30 {
            let dx = 4.0 * i as f32;
            p.touch(TOUCH_MOVE, x + dx, y + 0.1 * dx);
            assert_eq!(p.rests(), 0);
            p.frame();
            let at = p.at();
            // (a finger goes on between two of its touches, and so does the page)
            assert!((was..=dx + 4.0).contains(&at) && (!p.goes() || two_pages(&p)), "from {x}: {at} at {dx}");
            assert!(dx < 70.0 || (at - dx).abs() < 4.0, "from {x}: it is as far as the finger: {at} at {dx}");
            was = at;
        }
        p.run(64);
        assert!((p.at() - 120.0).abs() < 0.51, "from {x}: it rests where the finger does: {}", p.at());
        // (the ring in the key at its foot lives on; everything else is the page as it lay there)
        assert!(p.show.pages.under.px[..] == under.px[..], "from {x}: the page under it, at rest");
        // (lifted from there, short of half, it would come back: it goes on)
        p.goes_on(x + 120.0, y + 12.0);
        assert_eq!((p.scr(), p.hub.open.len()), (&Scr::Apps(0), 2));
        let frames = (0..60).take_while(|_| p.goes() && { p.frame(); true }).count();
        assert!((4..=18).contains(&frames), "from {x}: gone after {frames} frames");
        assert!(p.c.px[..] == p.whole().px[..], "from {x}: the page that was under it");
    }
}

/// What scrolls there still scrolls and what is touched is touched; for neither anything is drawn that a swipe would need.
#[test]
fn a_finger_that_scrolls_or_taps_swipes_nothing_and_costs_nothing() {
    let _held = held(Worn::Light);
    let mut p = seen_app();
    p.open(Scr::App("moonlander".into()));
    p.run(3200);
    p.scroll(130.0);
    p.rests();
    let under = of(&p, 0);
    p.show.pages.top.px.fill(0xFF12_3456);
    // up, down and slanting
    for (dx, dy) in [(3.0, -120.0), (40.0, 120.0), (-60.0, -90.0), (14.0, 40.0)] {
        let was = p.hub.top().list.offset();
        p.goes_down(200.0, 400.0, dx, dy, 160);
        // (where it is, the pictures say: where the finger was at their own moment)
        p.run(48);
        assert!((p.hub.top().list.offset() - was + dy).abs() < 12.0 && !p.goes(), "{dx} {dy}: the page goes with it");
        p.touch(TOUCH_UP, 200.0 + dx, 400.0 + dy);
        p.scroll(130.0);
        p.run(320);
    }
    // to the left nothing goes back, and what was under the finger is not pressed any more
    p.drag(300.0, 420.0, -120.0, 6.0, 160);
    assert!(!p.goes() && *p.scr() == Scr::App("moonlander".into()));
    // a tap, with a thumb that rolls
    p.hub.pop(p.now);
    p.open(Scr::Storage);
    p.run(2400);
    p.rests();
    let row = p.hub.top().page.find(&Hit::Settings("apps".into())).or_else(|| p.hub.top().page.put.iter().find(|q| matches!(q.hit, Some(Hit::Open(_))))).unwrap();
    let ([x, y, w, h], hit) = (row.at, row.hit.clone().unwrap());
    let y = y - p.hub.top().list.shown();
    p.touch(TOUCH_DOWN, x + w / 2.0, y + h / 2.0);
    for (dx, dy) in [(3.0, 1.0), (6.0, -2.0), (8.0, 1.0)] {
        p.touch(TOUCH_MOVE, x + w / 2.0 + dx, y + h / 2.0 + dy);
        p.frame();
    }
    assert!(p.hub.touch.held() == Some(&hit) && p.show.pages.top.px.iter().all(|c| *c == 0xFF12_3456), "nothing was drawn for a swipe");
    assert!(p.show.pages.under.px[..] == under.px[..] || p.rests() == 0);
    let (n, said_) = (p.hub.open.len(), said().len());
    p.touch(TOUCH_UP, x + w / 2.0 + 8.0, y + h / 2.0 + 1.0);
    assert!(p.hub.open.len() > n || said().len() > said_, "it does what it does");
}

/// Nothing on the page of an app takes a finger sideways itself: from its phone, its words, its keys and its rows it swipes the page back, and
/// what it came down on is not pressed. (The owner, 26 December: "I wanted this to be universally in place".)
#[test]
fn the_page_of_an_app_goes_back_from_everywhere_on_it() {
    let _held = held(Worn::Light);
    let mut p = seen_app();
    let app = Scr::App("moonlander".into());
    p.open(app.clone());
    p.run(600);
    let places: Vec<(f32, f32)> = [Hit::Start("moonlander".into()), Hit::Phone("moonlander".into()), Hit::From("versions", Scr::Versions("moonlander".into()))]
        .iter()
        .map(|hit| p.place(hit).unwrap())
        .map(|[x, y, w, h]| (x + w / 2.0, y + h / 2.0))
        .chain([(60.0, 320.0), (180.0, 760.0), (200.0, 90.0)])
        .collect();
    for (x, y) in places {
        let n = said().len();
        p.goes_down(x, y, 130.0, 3.0, 240);
        p.run(64);
        assert!((p.at() - 130.0).abs() < 0.51, "from {x} {y}: {}", p.at());
        // (it thinks better of it)
        for i in 1..=12 {
            p.frame();
            p.touch(TOUCH_MOVE, x + 130.0 - 10.5 * i as f32, y + 4.0);
        }
        p.touch(TOUCH_UP, x + 4.0, y + 4.0);
        p.run(800);
        assert!(!p.goes() && *p.scr() == app && said().len() == n, "from {x} {y}: {:?}", said());
    }
    p.drag(150.0, 330.0, 200.0, 6.0, 160);
    p.run(600);
    assert_eq!(*p.scr(), Scr::First);
}
/// A phone on which the versions of one app have a picture each.
fn seen_app() -> Phone {
    let mut p = Phone::new(Sources { build: "-".into(), looks: std::collections::HashMap::from([("moonlander".to_string(), ["0.5", "0.4", "0.3"].map(String::from).to_vec())]), ..sources() });
    for (n, version) in ["0.5", "0.4", "0.3"].iter().enumerate() {
        looks::tests::put(&p.hub.look.folder, "moonlander", version, 0xFF33_6699 + n as u32);
    }
    p.show.dirty = true;
    p
}

/// Whoever swipes back once more than there are pages opens nothing: a finger that goes clearly across a row of the first page presses nothing; a tap on it opens it.
#[test]
fn a_finger_across_the_first_page_opens_nothing() {
    let _held = held(Worn::Light);
    let mut p = seen_app();
    p.run(300);
    let rows: Vec<(f32, f32)> = p.hub.top().page.put.iter().filter(|q| matches!(q.hit, Some(Hit::Open(_))) && q.at[2] > 250.0 && q.at[1] < 640.0).map(|q| (q.at[0] + 60.0, q.at[1] + q.at[3] / 2.0)).collect();
    assert!(rows.len() > 1);
    for &(x, y) in &rows {
        for way in [130.0, -45.0] {
            p.drag(x, y, way, 4.0, 160);
            p.run(500);
            assert_eq!(*p.scr(), Scr::First, "from {x} {y} by {way}");
        }
    }
    p.touch(TOUCH_DOWN, rows[0].0, rows[0].1);
    p.touch(TOUCH_UP, rows[0].0, rows[0].1);
    p.run(500);
    assert_ne!(*p.scr(), Scr::First);
}

/// Two pages back in one go: the second swipe begins while the first page is still on its way out. And one that begins while a page comes.
#[test]
fn swipes_follow_each_other_as_fast_as_one_likes() {
    let _held = held(Worn::Light);
    let mut p = Phone::new(Sources { build: "-".into(), ..sources() });
    p.open(Scr::Apps(0));
    p.open(Scr::App("violetcity".into()));
    p.run(3200);
    p.drag(200.0, 500.0, 90.0, 3.0, 80);
    p.run(48);
    assert!(p.goes() && *p.scr() == Scr::Apps(0));
    let (first, second) = (of(&p, 0), of(&p, 1));
    p.goes_down(180.0, 500.0, 120.0, 3.0, 80);
    p.run(200);
    assert!((p.at() - 120.0).abs() < 0.51 && p.show.pages.top.px[..] == second.px[..] && p.show.pages.under.px[..] == first.px[..]);
    p.goes_on(300.0, 503.0);
    // Violet's ring is on that one: it stands as long as the page is on its way, and goes on from there as it lands
    while p.goes() {
        p.frame();
    }
    assert!(p.c.px[..] == first.px[..] && *p.scr() == Scr::First);
    p.run(600);
    assert!(p.c.px[..] != first.px[..] && p.c.px[540 * violet::W..] == first.px[540 * violet::W..], "she lives");
    // a page that is not all there yet: it goes back from where it is
    p.on(&Hit::Open(Scr::Apps(0)));
    p.run(80);
    let was = p.at();
    assert!(was > 40.0, "{was}");
    p.touch(TOUCH_DOWN, 200.0, 500.0);
    for i in 1..=8 {
        p.touch(TOUCH_MOVE, 200.0 + 16.0 * i as f32, 501.0);
        let at = p.at();
        p.frame();
        assert!(two_pages(&p) && at < was + 130.0, "{at}");
    }
    p.touch(TOUCH_UP, 330.0, 501.0);
    p.run(600);
    assert_eq!(*p.scr(), Scr::First);
}

/// While a name is typed a finger beside it ends that as it lifts, or as it scrolls; one that goes across takes the page with its keys, and the name
/// is kept.
#[test]
fn a_name_is_kept_when_its_page_is_swiped_back() {
    let _held = held(Worn::Light);
    let begin = |p: &mut Phone| {
        p.open(Scr::App("moonlander".into()));
        p.run(400);
        p.rest("moonlander", 0);
        p.run(1000);
        assert!(p.hub.is_typing());
        p.hub.write("Luna".chars().map(keyboard::Key::Typed).collect(), p.now);
        p.show.dirty = true;
        p.run(48);
    };
    let mut p = Phone::new(sources());
    begin(&mut p);
    // on the name itself nothing goes anywhere
    p.drag(174.0, 66.0, 90.0, 2.0, 160);
    p.run(400);
    assert_eq!(*p.scr(), Scr::App("moonlander".into()));
    p.hub.pop(p.now);
    begin(&mut p);
    p.goes_down(150.0, 330.0, 120.0, 2.0, 160);
    p.run(200);
    assert!(p.hub.is_typing() && (p.at() - 120.0).abs() < 0.51, "it goes as it stands");
    p.goes_on(270.0, 332.0);
    assert!(said().iter().any(|s| s == "set fp.names.moonlander Luna"), "{:?}", said());
    p.run(600);
    assert_eq!((p.scr(), p.hub.facts.title("moonlander").as_str()), (&Scr::First, "Luna"));
    assert!(p.c.px[600 * violet::W..] == p.whole().px[600 * violet::W..], "and the page under it says so");
    // up or down it ends the typing
    begin(&mut p);
    p.goes_down(150.0, 330.0, 3.0, 40.0, 80);
    assert!(!p.hub.is_typing() && !p.goes());
    p.touch(TOUCH_UP, 153.0, 370.0);
}

/// What is drawn part by part is what is drawn whole.
#[test]
fn only_what_moves_is_drawn_and_nothing_is_left_behind() {
    let _held = held(Worn::Light);
    let mut p = Phone::new(Sources { build: "-".into(), ..sources() });
    // (Violet's ring lives on between two frames of it: on the first page, and in the key at the foot)
    let same = |p: &Phone, ring: Rect, what: &str| {
        let whole = p.whole();
        let off: Vec<_> = (0..whole.px.len()).filter(|i| whole.px[*i] != p.c.px[*i]).map(|i| ((i % violet::W) as i32, (i / violet::W) as i32)).filter(|(x, y)| !ring.contains(*x, *y)).collect();
        assert!(off.is_empty(), "{what}: {} from {:?} to {:?}", off.len(), off[0], off[off.len() - 1]);
    };
    let large = st::rect(78.0, 68.0, 204.0, 204.0);
    // (her ring in the key that has her change an app, wherever that is)
    let ring = |p: &Phone| p.place(&Hit::Mod("moonlander".into())).map_or(Rect::new(0, 0, 0, 0), |[x, y, w, h]| st::rect(x, y - p.hub.top().list.shown(), w, h));
    let parts = |shown: &[Shown]| shown.iter().all(|s| *s != Shown::All);
    p.run(3200);
    same(&p, large, "at rest");
    // a row under a finger, and as it gets lighter again
    p.touch(TOUCH_DOWN, 90.0, 490.0);
    let shown: Vec<Shown> = (0..12).map(|_| p.frame()).collect();
    assert!(parts(&shown) && matches!(shown[0], Shown::Part(_)), "{shown:?}");
    same(&p, large, "a row under a finger");
    p.touch(TOUCH_MOVE, 90.0, 560.0);
    p.touch(TOUCH_UP, 90.0, 560.0);
    p.scroll(0.0);
    p.run(1200);
    same(&p, large, "let go");
    // the ring under a finger, and what she does changes
    p.touch(TOUCH_DOWN, 180.0, 160.0);
    p.run(200);
    p.touch(TOUCH_MOVE, 180.0, 330.0);
    p.touch(TOUCH_UP, 180.0, 330.0);
    p.scroll(0.0);
    p.hub.facts.does = facts::Does::Thinks;
    p.hub.lay(p.now);
    let shown: Vec<Shown> = (0..60).map(|_| p.frame()).collect();
    assert!(parts(&shown));
    same(&p, large, "another word under her ring");
    // an app: its phone, its keys, a figure that leads to its versions, a row of those and the key in it under a finger, and as each comes back
    let mut p = seen_app();
    let id = || "moonlander".to_string();
    for (scr, hits) in [(Scr::App(id()), vec![Hit::Phone(id()), Hit::Start(id()), Hit::Rest(id()), Hit::From("downloads", Scr::Versions(id())), Hit::Open(Scr::Versions(id())), Hit::Mod(id())]), (Scr::Versions(id()), vec![Hit::Row(0), Hit::Row(1), Hit::Take(id(), "Version 0.4".into())])] {
    p.open(scr.clone());
    p.run(3200);
    if matches!(scr, Scr::Versions(_)) {
        p.on(&Hit::Row(1));
        p.run(900);
    }
    same(&p, ring(&p), &format!("{scr:?} at rest"));
    for hit in hits {
        let [x, y, w, h] = p.place(&hit).unwrap();
        // (some of it far down: under the soft edges it is drawn part by part as well)
        let off = if matches!(hit, Hit::Rest(_)) { 0.0 } else { (y + h / 2.0 - 400.0).clamp(0.0, p.hub.top().page.max()) };
        p.scroll(off);
        p.run(300);
        // (of a row the end: in the middle of an open one stands its key)
        let (x, y) = (if matches!(hit, Hit::Row(_)) { x + w / 2.0 - 40.0 } else { x }, y - off);
        let before = p.c.px.to_vec();
        p.touch(TOUCH_DOWN, x + w / 2.0, y + h / 2.0);
        let shown: Vec<Shown> = (0..12).map(|_| p.frame()).collect();
        assert!(parts(&shown) && p.c.px[..] != before[..], "{hit:?}: {shown:?}");
        same(&p, ring(&p), &format!("{hit:?} under a finger"));
        p.touch(TOUCH_MOVE, x + w / 2.0, y + h / 2.0 + 300.0);
        p.touch(TOUCH_UP, x + w / 2.0, y + h / 2.0 + 300.0);
        p.scroll(off);
        p.run(800);
        same(&p, ring(&p), "let go");
    }
    }
}

/// Nothing is drawn for a page on which nothing moves.
#[test]
fn a_page_at_rest_costs_nothing() {
    let _held = held(Worn::Light);
    let mut p = Phone::new(Sources { build: "-".into(), ..sources() });
    p.open(Scr::Apps(0));
    p.run(3200);
    let shown: Vec<Shown> = (0..60).map(|_| p.frame()).collect();
    assert!(shown.iter().all(|s| *s == Shown::Nothing), "{shown:?}");
    assert!(p.show.wait(&p.hub) > Duration::from_millis(500));
    // on the first one her ring breathes, every second frame, and only that is drawn
    p.hub.pop(p.now);
    p.show.dirty = true;
    p.run(3200);
    let shown: Vec<Shown> = (0..60).map(|_| p.frame()).collect();
    assert!(shown.iter().all(|s| matches!(s, Shown::Nothing) || matches!(s, Shown::Film(r) if r.y1 <= 546)), "{shown:?}");
    assert!(shown.iter().filter(|s| **s == Shown::Nothing).count() >= 20);
}

#[test]
fn a_finger_scrolls_or_presses_never_both() {
    let _held = held(Worn::Light);
    let mut p = Phone::new(sources());
    p.run(100);
    p.drag(180.0, 620.0, 4.0, -300.0, 200);
    assert!(!p.goes() && *p.scr() == Scr::First);
    p.run(1500);
    assert!(p.hub.top().list.offset() > 150.0, "{}", p.hub.top().list.offset());
    p.scroll(0.0);
    // a finger that leaves its row does nothing, one that comes back does
    p.touch(TOUCH_DOWN, 90.0, 364.0);
    p.touch(TOUCH_MOVE, 420.0, 366.0);
    p.touch(TOUCH_UP, 420.0, 366.0);
    assert!(!p.goes());
    p.touch(TOUCH_DOWN, 90.0, 364.0);
    p.touch(TOUCH_MOVE, 420.0, 366.0);
    p.touch(TOUCH_MOVE, 100.0, 366.0);
    p.touch(TOUCH_UP, 100.0, 366.0);
    assert_eq!(*p.scr(), Scr::Apps(0));
}

/// The battery's shape is empty as its page begins to come, fills once, and stands.
#[test]
fn a_shape_fills_once() {
    let _held = held(Worn::Light);
    let mut p = Phone::new(Sources { build: "-".into(), ..sources() });
    // (how much of the row through its middle is black)
    let black = |c: &Canvas| (156..536).filter(|x| c.get(*x, 388) & 0xFF_FFFF == 0).count();
    p.on(&Hit::Open(Scr::Battery));
    p.run(160);
    assert!(p.goes() && black(&p.whole()) == 0, "{}", black(&p.whole()));
    // while the page still comes it is on its way
    p.run(100);
    assert!(p.goes() && (1..180).contains(&black(&p.show.pages.top)), "{}", black(&p.show.pages.top));
    let mut was = 0;
    for _ in 0..60 {
        p.frame();
        let is = black(&p.c);
        assert!(p.goes() || is >= was, "it never goes back: {was} to {is}");
        was = if p.goes() { 0 } else { is };
        if !p.goes() {
            // (the signs under it move at a pace of their own)
            let shape = 272 * violet::W..502 * violet::W;
            assert!(p.c.px[shape.clone()] == p.whole().px[shape], "it is drawn where it moves");
        }
    }
    assert_eq!(was, 236, "62% of 190");
    p.run(2600);
    assert!((0..30).all(|_| p.frame() == Shown::Nothing));
    // one percent less is a small step
    p.hub.facts.charge.percent = Some(61);
    p.hub.lay(p.now);
    p.run(600);
    assert_eq!((black(&p.c), p.frame()), (232, Shown::Nothing));
    // one that is gone before it began keeps nobody waiting
    p.hub.pop(p.now);
    p.scroll(0.0);
    p.run(400);
    p.open(Scr::Battery);
    p.hub.pop(p.now);
    p.run(32);
    assert!(!p.hub.life.borrow().wants(p.now));
    // and for somebody who wants nothing to move it is full at once
    look::wear(look::settings_from(&[("form", "studio"), ("reduce", "on")]));
    p.open(Scr::Battery);
    p.frame();
    look::wear(look::Settings::default());
    assert_eq!(black(&p.c), 232);
}

/// Back to a version of before, on the page of the versions: what came out of an app the App Store fetches, what was made here Violet takes back; and she changes the one that is here. A newer one is brought by the black
/// key of the app, which says Update then.
#[test]
fn an_older_version_is_brought_back() {
    let _held = held(Worn::Light);
    let mut p = seen_app();
    let (app, past) = (Scr::App("moonlander".into()), Hit::Open(Scr::Versions("moonlander".into())));
    p.open(app.clone());
    p.run(600);
    p.on(&Hit::Mod("moonlander".into()));
    assert_eq!(said().last().map(String::as_str), Some("violet: Change Sunslip: "));
    p.scroll(0.0);
    p.on(&past);
    p.run(800);
    assert_eq!(*p.scr(), Scr::Versions("moonlander".into()));
    // the key is there once its row is open, and the row goes on opening while nothing touches it
    let take = |n: &str| Hit::Take("moonlander".into(), format!("Version {n}"));
    assert!(p.place(&take("0.4")).is_none());
    p.on(&Hit::Row(1));
    p.run(60);
    assert!(p.hub.opens.moving() && p.hub.moving());
    p.run(840);
    assert!(!p.hub.moving());
    p.on(&take("0.4"));
    assert!(said().ends_with(&["set ui.store moonlander@0.4".into(), "opens store".into()]), "{:?}", said());
    // a finger takes that page back; and as one comes to it another time it stands as at first
    p.drag(200.0, 400.0, 250.0, 4.0, 160);
    p.run(600);
    assert_eq!(*p.scr(), app);
    p.on(&past);
    p.run(800);
    assert!(p.place(&take("0.4")).is_none());
    p.hub.pop(p.now);
    // there is a newer one than the phone has
    p.hub.src.mine = p.hub.src.mine.replace("is=0.5", "is=0.4");
    p.hub.learn(p.now);
    p.scroll(0.0);
    p.on(&take("0.5"));
    assert!(said().ends_with(&["set ui.store moonlander@0.5".into(), "opens store".into()]));
    // what was made here
    p.hub.pop(p.now);
    p.open(Scr::Versions("scorekeeper".into()));
    p.on(&Hit::Row(1));
    p.run(900);
    p.on(&Hit::Take("scorekeeper".into(), "Version 2".into()));
    assert_eq!(said().last().map(String::as_str), Some("violet: Take The Score back to version 2, 1 December, 12:00"));
}

/// The phone on the page of an app is a key that opens it, as the black one under it is: the app comes out of its screen, wherever the page has gone, or out of that key.
#[test]
fn the_phone_opens_the_app() {
    let _held = held(Worn::Light);
    let mut p = seen_app();
    p.open(Scr::App("moonlander".into()));
    p.run(1200);
    let [x, y, w, h] = p.place(&Hit::Phone("moonlander".into())).unwrap();
    assert_eq!([x, y, w, h], [90.0, 110.0, 180.0, 400.0], "as in the App Store");
    let mid = (x + w / 2.0, y + h / 2.0);
    let dot = |c: &Canvas| c.get((2.0 * mid.0) as i32, (2.0 * mid.1) as i32);
    let at_rest = dot(&p.whole());
    p.touch(TOUCH_DOWN, mid.0, mid.1);
    p.run(200);
    let pale = dot(&p.whole());
    assert_ne!(pale, at_rest, "it gets paler under a finger");
    // it comes out of the phone as it stands there at rest: that is on the glass before the phone is told
    let before = said().len();
    p.touch(TOUCH_UP, mid.0 + 2.0, mid.1 + 3.0);
    assert_eq!((said().len(), dot(&p.c)), (before, pale));
    p.frame();
    let out = |y: f32| format!("moonlander out of {x} {y} {w} {h:.0}, 19.5 round, 4.8 about it");
    assert_eq!((said().last().cloned(), dot(&p.c)), (Some(out(y)), at_rest));
    p.run(600);
    p.scroll(60.0);
    p.tap(mid.0, mid.1);
    p.frame();
    assert_eq!(said().last().cloned(), Some(out(y - 60.0)));
    // a finger that leaves it opens nothing
    let n = said().iter().filter(|l| l.contains("out of")).count();
    p.touch(TOUCH_DOWN, mid.0, mid.1);
    p.touch(TOUCH_MOVE, mid.0, mid.1 + 260.0);
    p.touch(TOUCH_UP, mid.0, mid.1 + 260.0);
    p.run(900);
    p.scroll(0.0);
    assert_eq!(said().iter().filter(|l| l.contains("out of")).count(), n);
    let [x, y, w, h] = p.place(&Hit::Start("moonlander".into())).unwrap();
    p.tap(x + w / 2.0, y + h / 2.0);
    p.frame();
    assert_eq!(said().last().cloned(), Some(format!("moonlander out of {x} {y} {w} {h:.0}, 27.0 round, 0.0 about it")));
}

/// Which app it is, is there from the first frame of its page, and stands still: its sign on its phone, where there is no picture.
#[test]
fn the_sign_of_an_app_is_there_at_once() {
    let _held = held(Worn::Light);
    let mut p = Phone::new(sources());
    p.open(Scr::App("scorekeeper".into()));
    let sign = |p: &Phone| {
        let c = p.whole();
        let [x, y, w, h] = p.place(&Hit::Phone("scorekeeper".into())).unwrap();
        let (left, top, side) = ((2.0 * x + w) as i32 - 60, (2.0 * y + h) as i32 - 60, 120);
        (top..top + side).flat_map(|y| (left..left + side).map(move |x| (x, y))).map(|(x, y)| c.get(x, y)).collect::<Vec<_>>()
    };
    let first = sign(&p);
    assert!(first.iter().filter(|c| **c & 255 < 128).count() > 500);
    for _ in 0..12 {
        p.run(160);
        assert!(sign(&p) == first);
    }
}

/// The first time ever there is no picture of an app: its sign stands on its phone. When somebody comes back from it, it stands there as they left it; nothing else on the page is anywhere else for that.
#[test]
fn an_app_that_was_opened_stands_on_its_phone() {
    let _held = held(Worn::Light);
    let mut p = Phone::new(sources());
    let (app, phone, key) = (Scr::App("scorekeeper".into()), Hit::Phone("scorekeeper".into()), Hit::Start("scorekeeper".into()));
    p.open(app.clone());
    p.run(3200);
    let on_it = |p: &Phone, x: f32, y: f32| p.c.get((2.0 * (90.0 + 180.0 * x)) as i32, (2.0 * (110.0 + 400.0 * y)) as i32) & 0xFF_FFFF;
    let corners = [(0.1, 0.1), (0.5, 0.5), (0.9, 0.9)];
    let was = (p.place(&key), p.place(&phone));
    assert!(corners.iter().all(|(x, y)| on_it(&p, *x, *y) != 0x33_6699));
    p.on(&key);
    p.frame();
    assert!(said().last().is_some_and(|l| l.starts_with("scorekeeper out of")));
    // it is left again: its window is on its way back, and before that lands its page is there, with the key where it was
    p.hub.look.live = |id| (id == "scorekeeper").then(|| vec![0xFF33_6699; 360 * 800]);
    assert!(p.hub.comes_back(p.now));
    p.show.dirty = true;
    p.scroll(0.0);
    assert_eq!((p.place(&key), p.place(&phone)), was);
    assert!(corners.iter().all(|(x, y)| on_it(&p, *x, *y) == 0x33_6699));
    assert!(!p.hub.comes_back(p.now), "it looks as before: nothing is drawn");
    // it runs still: its page opens with that on the phone; and for another app nothing of it is there
    p.hub.pop(p.now);
    p.open(Scr::App("lake".into()));
    p.scroll(0.0);
    assert!(corners.iter().all(|(x, y)| on_it(&p, *x, *y) != 0x33_6699));
    p.hub.pop(p.now);
    p.open(app);
    // (it may be read later than a page waits for it: then it fades in)
    p.reads();
    p.run(400);
    p.scroll(0.0);
    assert_eq!(on_it(&p, 0.3, 0.3), 0x33_6699);
}

/// An app is renamed where its name stands, in the middle at the head of its page, as it will be; and everything else on it stays where it was.
#[test]
fn a_name_is_typed_at_the_head_of_its_page() {
    let _held = held(Worn::Light);
    let mut p = Phone::new(sources());
    p.open(Scr::App("moonlander".into()));
    p.run(3000);
    p.scroll(200.0);
    let cut = |p: &Phone, x: std::ops::Range<i32>, y: std::ops::Range<i32>| y.flat_map(|y| x.clone().map(move |x| (x, y))).map(|(x, y)| p.c.get(x, y)).collect::<Vec<_>>();
    // (the line under it, and the phone as far as the keyboard leaves it)
    let beside = |p: &Phone| cut(p, 120..600, 156..900);
    p.scroll(0.0);
    let was = beside(&p);
    p.scroll(60.0);
    p.rest("moonlander", 0);
    // (first the box goes, then the keys come: nothing moves under it)
    assert!(!p.hub.is_typing() && p.hub.question.as_ref().is_some_and(|q| q.ask.falls()));
    p.run(1200);
    // (all of the name is taken at first: what one takes hold of it by hangs over the line under it)
    let phone = 480 * 40;
    assert!(p.hub.is_typing() && p.hub.question.is_none() && p.hub.top().list.offset() == 0.0 && beside(&p)[phone..] == was[phone..]);
    let word = |p: &mut Phone, text: &str| {
        let keys = text.chars().map(|c| if c == ' ' { keyboard::Key::Space } else { keyboard::Key::Typed(c) }).collect();
        p.hub.write(keys, p.now);
        p.show.dirty = true;
    };
    word(&mut p, "Sun two");
    // (the field goes by the real clock: what was taken lets go)
    for _ in 0..40 {
        p.show.dirty |= p.hub.name_moves();
        p.frame();
        std::thread::sleep(Duration::from_millis(8));
    }
    // it stands there as it will when it is kept, to the pixel (all but the caret behind it), and what is under it where it was
    let end = (360.0 + Typography::load().width(violet::shop::parts::title(), "Sun two")) as i32;
    let name = |p: &Phone| cut(p, 200..end, 100..156);
    let typed = name(&p);
    assert!(beside(&p) == was && typed.iter().filter(|c| **c & 255 < 128).count() > 200);
    p.hub.write(vec![keyboard::Key::Go], p.now);
    p.run(800);
    assert!(name(&p) == typed && p.hub.typing.is_none() && beside(&p) == was);
    assert!(said().iter().any(|l| l == "set fp.names.moonlander Sun+two"), "{:?}", said());
    assert!(matches!(&p.shop().put[0].el, violet::shop::page::El::Title(name) if name == "Sun two"));
    // its own name again is none that was given
    p.rest("moonlander", 0);
    p.run(1200);
    word(&mut p, "Sunslip");
    p.run(300);
    p.tap(40.0, 300.0);
    assert!(said().iter().any(|l| l == "set fp.names.moonlander -"), "{:?}", said());
    assert_eq!(p.hub.facts.title("moonlander"), "Sunslip");
}

/// The rest of what one does with an app: a switch is thrown in the box and it stays, a row that leads away leads there, and what an app keeps goes after it was asked about.
#[test]
fn the_rest_is_behind_the_round_key() {
    let _held = held(Worn::Light);
    let mut p = Phone::new(sources());
    let id = "moonlander";
    p.open(Scr::App(id.into()));
    p.run(600);
    assert!(p.hub.facts.on_home.contains(id));
    p.rest(id, 1);
    p.run(600);
    assert!(!p.hub.facts.on_home.contains(id) && said().contains(&format!("/tmp/.home-wants: - {id}\n")) && p.hub.question.is_some(), "{:?}", said());
    // beside the box: it goes, and nothing else was done
    std::thread::sleep(Duration::from_millis(400));
    p.tap(180.0, 200.0);
    p.run(900);
    assert!(p.hub.question.is_none());
    for (n, does) in [(2, ["set ui.settings permissions".to_string(), "opens settings".into()]), (3, [format!("set ui.store {id}"), "opens store".into()])] {
        p.rest(id, n);
        p.run(900);
        assert!(said().ends_with(&does) && p.hub.question.is_none() && *p.scr() == Scr::App(id.into()), "{:?}", said());
    }
    // what it keeps: how much, and gone once that was asked
    let keeps = |p: &Phone| p.shop().put.iter().find_map(|q| match &q.el { violet::shop::page::El::Line { name, value, .. } if name == "Saved data" => Some(value.clone()), _ => None });
    assert_eq!(keeps(&p).as_deref(), Some("1.2 MB"));
    p.rest(id, 4);
    p.run(900);
    std::thread::sleep(Duration::from_millis(400));
    p.t = p.t.max(device::monotonic_us());
    p.tap(270.0, 750.0);
    for _ in 0..120 {
        p.frame();
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(said().last().is_some_and(|l| *l == format!("install-app .clear {id}")), "{:?}", said());
    assert_eq!((keeps(&p).as_deref(), p.hub.question.is_none(), p.scr()), (Some("Nothing yet"), true, &Scr::App(id.into())));
    // (then there is nothing to clear: that has no row any more)
    p.on(&Hit::Rest(id.into()));
    p.run(900);
    assert_eq!(p.hub.question.as_ref().map(|q| q.ask.words_of_rows().map(String::from).collect::<Vec<_>>()), Some(["Rename", "On Home", "Permissions", "In the App Store", "Delete"].map(String::from).to_vec()));
}

/// The phone's own has a page of its own, that comes with the keys and goes with them.
#[test]
fn the_name_of_the_phone_is_typed_on_a_page_of_its_own() {
    let _held = held(Worn::Light);
    let mut p = Phone::new(sources());
    let keys = |p: &Phone| p.hub.typing.as_ref().map_or(0.0, |t| t.keys.up());
    let row = |p: &Phone| p.hub.open[0].page.find(&Hit::Open(Scr::Phone)).map(|q| q.el.clone());
    let says = |name: &str| pages::El::Row { mark: pages::Mark::Sign("letters".into()), name: "Name".into(), value: name.into(), middle: false };
    let word = |p: &mut Phone, text: &str| p.hub.write(text.chars().map(keyboard::Key::Typed).collect(), p.now);
    assert_eq!(row(&p), Some(says("Moto G")));
    // (the signs of the page are at rest)
    p.run(3000);
    p.on(&Hit::Open(Scr::Phone));
    p.frame();
    assert!(p.goes() && p.hub.is_typing() && keys(&p) == 1.0);
    // what comes is what is there then
    let comes = p.show.pages.top.px.to_vec();
    p.run(900);
    assert!(!p.goes() && p.c.px[..] == comes[..]);
    // done: it goes back into its row, and that has the name from the start
    word(&mut p, "Violetta");
    p.hub.write(vec![keyboard::Key::Go], p.now);
    p.frame();
    assert!(p.goes() && *p.scr() == Scr::First && p.hub.typing.is_none());
    assert_eq!((said().last().map(String::as_str), row(&p)), (Some("set fp.phoneName Violetta"), Some(says("Violetta"))));
    let under = p.show.pages.under.px[1100 * violet::W..1340 * violet::W].to_vec();
    p.run(900);
    assert!(p.c.px[1100 * violet::W..1340 * violet::W] == under[..], "nothing of it changes when it is there");
    // a finger from the left edge takes it with its keys, and what was typed is kept
    p.on(&Hit::Open(Scr::Phone));
    p.run(900);
    word(&mut p, "Vi");
    p.goes_down(8.0, 300.0, 240.0, 4.0, 200);
    assert!(p.goes() && keys(&p) == 1.0);
    p.touch(TOUCH_UP, 248.0, 304.0);
    let under = p.show.pages.under.px[1100 * violet::W..1340 * violet::W].to_vec();
    p.run(900);
    assert_eq!((p.scr(), row(&p), said().last().map(String::as_str)), (&Scr::First, Some(says("Vi")), Some("set fp.phoneName Vi")));
    assert!(p.c.px[1100 * violet::W..1340 * violet::W] == under[..]);
    // a touch beside the keys, or at the edge without going on, lets them down; the page stays, and the row brings them again
    for x in [180.0, 12.0] {
        p.on(&Hit::Open(Scr::Phone));
        p.run(900);
        p.hub.write(vec![keyboard::Key::Back], p.now);
        p.tap(x, 300.0);
        p.run(900);
        assert_eq!((p.scr(), p.hub.typing.is_none(), said().last().map(String::as_str)), (&Scr::Phone, true, Some("set fp.phoneName -")), "{x}");
        assert_eq!(row(&p), Some(says("None yet")));
        p.on(&Hit::PhoneName);
        p.run(900);
        assert!(p.hub.is_typing() && keys(&p) == 1.0);
        p.tap(34.0, 58.0);
        p.run(900);
        assert_eq!(*p.scr(), Scr::First);
    }
}

/// A row says from the start what it says on this page, whatever one of its name said on another.
#[test]
fn a_page_does_not_come_as_the_last_one_was() {
    let _held = held(Worn::Light);
    let mut p = Phone::new(Sources { build: "-".into(), ..sources() });
    for id in ["moonlander", "violetcity", "moonlander"] {
        // (the first page has a name of its own)
        p.scroll(0.0);
        p.open(Scr::App(id.into()));
        p.run(300);
        // (its rows, which have the same names on every such page)
        p.scroll(p.hub.top().page.max());
        let comes = p.c.px[400 * violet::W..1300 * violet::W].to_vec();
        p.run(900);
        assert!(p.c.px[400 * violet::W..1300 * violet::W] == comes[..], "{id}");
        p.hub.pop(p.now);
    }
}

/// What streams into her ring never comes among the words under it.
#[test]
fn the_words_under_the_ring_stand_free() {
    let _held = held(Worn::Light);
    let mut p = Phone::new(sources());
    p.run(600);
    let words = 2 * pages::SAYS_Y as usize + 176;
    let (first, ring) = (p.c.px[words * violet::W..700 * violet::W].to_vec(), p.c.px[120 * violet::W..words * violet::W].to_vec());
    for n in 0..240 {
        p.run(128);
        assert!(p.c.px[words * violet::W..700 * violet::W] == first[..], "after {n}");
    }
    assert!(p.c.px[120 * violet::W..words * violet::W] != ring[..], "and it lives");
}

#[test]
fn deleting_asks_first_and_then_its_page_goes_and_its_row_closes() {
    let _held = held(Worn::Light);
    for list in [Scr::Apps(0), Scr::Storage] {
        deletes_from(list);
    }
}
fn deletes_from(list: Scr) {
    let mut p = Phone::new(sources());
    let id = "violetcity".to_string();
    p.on(&Hit::Open(list.clone()));
    p.run(800);
    p.on(&Hit::Open(Scr::App(id.clone())));
    p.run(800);
    // (the box that holds the rest becomes the question)
    p.rest(&id, 5);
    p.run(900);
    assert!(p.hub.question.as_ref().is_some_and(|q| !q.ask.falls()) && !said().iter().any(|l| l.contains(".remove")));
    std::thread::sleep(Duration::from_millis(400));
    // Keep
    p.tap(90.0, 750.0);
    p.run(900);
    assert!(p.hub.question.is_none() && *p.scr() == Scr::App(id.clone()));
    p.rest(&id, 5);
    p.run(900);
    std::thread::sleep(Duration::from_millis(400));
    // (the box takes no touch from before it was seen, and frames that took long have left the clock of this phone behind)
    p.t = p.t.max(device::monotonic_us());
    p.tap(270.0, 750.0);
    let mut into = None;
    for _ in 0..200 {
        p.frame();
        into = into.or(p.goes().then_some(p.hub.open.len()));
        // (what goes is the page as it lay under the box that asked, not what that made of it)
        assert!(!p.goes() || p.show.pages.top.get(4, 800) == 0xFFFF_FFFF, "{:x}", p.show.pages.top.get(4, 800));
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(said().iter().any(|l| l == "install-app .remove violetcity undo"), "{:?}", said());
    assert_eq!((into, p.hub.question.is_none(), !p.goes(), p.scr()), (Some(2), true, true, &list));
}

#[test]
fn what_leads_away() {
    let _held = held(Worn::Light);
    let mut p = Phone::new(sources());
    p.on(&Hit::Time);
    assert!(said().contains(&"/tmp/.osstore.show: time".into()));
    p.on(&Hit::Settings("updates"));
    assert!(said().ends_with(&["set ui.settings updates".into(), "opens settings".into()]));
    p.open(Scr::Battery);
    p.on(&Hit::Start("music".into()));
    p.frame();
    assert!(said().last().is_some_and(|l| l.starts_with("music out of 8 ")), "{:?}", said());
    p.open(Scr::Apps(0));
    p.on(&Hit::Changes("bo/quiet".into()));
    assert!(said().contains(&"/tmp/.osstore.show: installed".into()));
}

#[test]
fn preview() {
    let Some(dir) = std::env::var_os("MYVIOLET_PREVIEW").map(std::path::PathBuf::from) else { return };
    std::fs::create_dir_all(&dir).unwrap();
    // (for the whole process: the tests beside this one draw in the light's own greys)
    look::by_day();
    // (with the pictures the store has of two of them, and as many apps as somebody has who makes them)
    let drawn = || {
        let (s, ids) = (sources(), |text: String| text.replace("moonlander", "sunslip").replace("violetcity", "dead-west"));
        let more = "west\t12000000\tWest Fast\nscanner\t5400000\tScanner\nsynth\t900000\tSynth\nsketch\t800000\tSketch\n";
        let looks = std::collections::HashMap::from([("sunslip".to_string(), ["0.4", "0.3"].map(String::from).to_vec())]);
        Sources { diary: ids(s.diary), installed: ids(s.installed) + more, tiles: ids(s.tiles), mine: ids(s.mine).replace("sunslip=sunslip", "sunslip=arcade"), known: ids(s.known), looks, storage: "apps=10000003072 apps_free=9961589072 files=52800000000 files_free=52797000000 system=201326592\n".into(), names: String::new(), update: "avail|32".into(), ..s }
    };
    // (how the versions before may have looked: the same with less colour)
    let before = |p: &Phone| {
        let px = violet::shop::pics::png(include_bytes!("../../store/looks/sunslip.png")).unwrap();
        for (version, k) in [("0.4", 0.25f32), ("0.3", 0.7)] {
            let pale = |c: u32| {
                let of = |n: u32| (c >> n & 255) as f32;
                let grey = 0.3 * of(16) + 0.59 * of(8) + 0.11 * of(0);
                [16, 8, 0].iter().fold(0xFF00_0000, |out, n| out | ((of(*n) + (grey - of(*n)) * k) as u32) << n)
            };
            looks::tests::pic(&p.hub.look.folder, "sunslip", version, &px.iter().map(|c| pale(*c)).collect::<Vec<_>>());
        }
    };
    for (worn, tail) in [(Worn::Light, ""), (Worn::Ivory, "-ivory"), (Worn::Dark, "-dark")] {
        let _held = held(worn);
        let save = |c: &Canvas, name: &str| {
            let mut out = format!("P6 {} {} 255\n", c.w, c.h).into_bytes();
            c.px.iter().for_each(|p| out.extend([(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
            std::fs::write(dir.join(format!("{name}{tail}.ppm")), out).unwrap();
        };
        let mut p = Phone::new(drawn());
        before(&p);
        p.run(3000);
        save(&p.whole(), "first");
        p.scroll(p.hub.open[0].page.max());
        save(&p.whole(), "first-foot");
        let app = || Scr::App("sunslip".into());
        for (name, scr) in [("apps", Scr::Apps(0)), ("app", app()), ("app-sign", Scr::App("scorekeeper".into())), ("app-store", Scr::App("lake".into())), ("versions", Scr::Versions("sunslip".into())), ("versions-sign", Scr::Versions("scorekeeper".into())), ("naming", Scr::Phone), ("mac", Scr::Mac), ("battery", Scr::Battery), ("storage", Scr::Storage)] {
            p.open(scr);
            p.reads();
            p.run(3000);
            save(&p.whole(), name);
            if name == "app" {
                let max = p.hub.top().page.max();
                p.scroll(max);
                p.run(600);
                save(&p.whole(), "app-foot");
                p.on(&Hit::Rest("sunslip".into()));
                p.run(900);
                save(&p.c, "rest");
                p.tap(180.0, 200.0);
                p.run(900);
                p.rest("sunslip", 0);
                p.run(1200);
                save(&p.c, "name");
                p.tap(40.0, 400.0);
                p.run(900);
                p.rest("sunslip", 4);
                p.run(900);
                save(&p.c, "clear");
                std::thread::sleep(Duration::from_millis(400));
                p.tap(90.0, 750.0);
                p.run(900);
                p.rest("sunslip", 5);
                p.run(900);
                save(&p.c, "delete");
                std::thread::sleep(Duration::from_millis(400));
                p.tap(90.0, 750.0);
                p.run(900);
            }
            if name.starts_with("versions") {
                p.on(&Hit::Row(1));
                p.run(900);
                save(&p.whole(), &format!("{name}-other"));
            }
            p.hub.pop(p.now);
        }
        // (a newer one is known: the black key says so)
        let mut p = Phone::new(Sources { mine: drawn().mine.replace("is=0.5", "is=0.4"), ..drawn() });
        p.open(app());
        p.reads();
        p.run(3000);
        save(&p.whole(), "app-update");
        // (a phone on which the diary began after its apps came: no day is known of any)
        let all = [("scanner", "Scanner", 5_400_000), ("mulholland-drive", "Mulholland Drive", 21_300_000), ("drive-hd", "Drive HD", 20_900_000), ("west-fast", "West Fast", 12_000_000), ("synth", "Synth", 900_000), ("sketch", "Sketch", 800_000)];
        let mine: String = all.iter().map(|(id, ..)| format!("fp.mine.{id}={}\n", if *id == "scanner" { "calculator" } else { "myviolet" })).collect();
        let mut p = Phone::new(Sources {
            diary: "today 20812 1798203720\n".into(),
            installed: all.iter().map(|(id, name, size)| format!("{id}\t{size}\t{name}\n")).collect(),
            mine: mine + "fp.mine.scanner.out=23|1|0\nfp.mine.scanner.by=1.0.0:17,2.0.0:6\nfp.mine.scanner.is=2.0.0\nfp.mine.west-fast.out=4|0|0\n",
            known: "app\tscanner\t2026-12-18\nrelease\t2.0.0\t1797940000\t6\t1\tFinds the edges of the paper by itself.\nrelease\t1.0.0\t1797600000\t17\t1\t\n".into(),
            storage: "apps=10000003072 apps_free=9938600000 files=45495857152 files_free=45494357152 system=201326592\n".into(),
            ..sources()
        });
        p.hub.look.live = |_| {
            let shot = std::env::var_os("MYV_APP").and_then(|f| std::fs::read(f).ok())?;
            violet::shop::pics::png(&shot)
        };
        for (name, scr) in [("known-apps", Scr::Apps(0)), ("known-app", Scr::App("scanner".into())), ("known-long", Scr::App("mulholland-drive".into())), ("known-storage", Scr::Storage)] {
            p.open(scr);
            p.reads();
            p.run(3000);
            save(&p.whole(), name);
        }
        let mut p = Phone::new(Sources { ui: "0|unpaired|0".into(), storage: sources().storage, power: "battery=62 charge=none".into(), ..Sources::default() });
        p.run(3000);
        save(&p.whole(), "new-phone");
        for (name, scr) in [("new-apps", Scr::Apps(0)), ("new-mac", Scr::Mac), ("new-battery", Scr::Battery), ("new-storage", Scr::Storage)] {
            p.open(scr);
            p.reads();
            p.run(3000);
            save(&p.whole(), name);
            p.hub.pop(p.now);
        }
        if std::env::var_os("MYV_FILM").is_none() || worn == Worn::Ivory {
            continue;
        }
        // what moves on them
        let mut p = Phone::new(drawn());
        before(&p);
        p.run(3000);
        let wanted = std::env::var("MYV_FILM").unwrap_or_default();
        let film = |p: &mut Phone, name: &str, frames: usize| {
            for n in 0..frames {
                p.frame();
                if wanted == "1" || wanted.split(',').any(|w| w == name) {
                    save(&p.c, &format!("{name}-{n:02}"));
                }
            }
        };
        film(&mut p, "ring", 40);
        p.on(&Hit::Open(Scr::Phone));
        film(&mut p, "naming-opens", 30);
        p.run(400);
        p.hub.write("Violetta".chars().map(keyboard::Key::Typed).chain([keyboard::Key::Go]).collect(), p.now);
        film(&mut p, "naming-closes", 34);
        p.run(400);
        p.scroll(0.0);
        p.tap(180.0, 160.0);
        film(&mut p, "ring-opens", 30);
        p.run(400);
        p.tap(34.0, 58.0);
        film(&mut p, "ring-closes", 30);
        p.run(400);
        p.on(&Hit::Open(Scr::Battery));
        film(&mut p, "battery", 60);
        p.tap(34.0, 58.0);
        p.run(900);
        p.on(&Hit::Open(Scr::Apps(0)));
        p.run(800);
        p.on(&Hit::Open(app()));
        p.reads();
        film(&mut p, "app-opens", 30);
        p.run(3000);
        p.touch(TOUCH_DOWN, 80.0, 300.0);
        film(&mut p, "phone-held", 10);
        p.touch(TOUCH_MOVE, 80.0, 560.0);
        p.touch(TOUCH_UP, 80.0, 560.0);
        p.scroll(0.0);
        p.on(&Hit::Rest("sunslip".into()));
        film(&mut p, "rest-opens", 40);
        p.run(400);
        let (_, y, _, h) = p.hub.question.as_ref().unwrap().ask.row(5);
        p.t = p.t.max(device::monotonic_us());
        p.tap(120.0, y + h / 2.0);
        film(&mut p, "rest-asks", 50);
        std::thread::sleep(Duration::from_millis(400));
        p.t = p.t.max(device::monotonic_us());
        p.tap(90.0, 750.0);
        film(&mut p, "asks-no", 40);
        p.run(400);
        p.on(&Hit::From("downloads", Scr::Versions("sunslip".into())));
        film(&mut p, "versions-open", 40);
        p.run(400);
        p.on(&Hit::Row(1));
        film(&mut p, "version-row", 40);
        p.run(400);
        p.tap(34.0, 66.0);
        p.run(900);
        // (and back to the list it came from)
        p.tap(34.0, 66.0);
        film(&mut p, "app-closes", 30);
    }
}

/// How long a frame takes on this machine: CLOCK=1 cargo test --release -p myviolet how_long -- --nocapture
#[test]
fn how_long_a_frame_takes() {
    if std::env::var_os("CLOCK").is_none() {
        return;
    }
    let _held = held(Worn::Light);
    let mut p = seen_app();
    p.run(3000);
    let clock = |what: &str, f: &mut dyn FnMut()| {
        let begin = Instant::now();
        (0..100).for_each(|_| f());
        println!("{what}: {:.2} ms", begin.elapsed().as_secs_f64() * 10.0);
    };
    let mut c = Canvas::new(violet::W, violet::H);
    let whole = |p: &Phone, c: &mut Canvas| page(&p.hub, p.hub.open.len() - 1, c, &p.f, &p.old, p.now);
    clock("the first page", &mut || whole(&p, &mut c));
    c.set_clip(st::rect(80.0, 62.0, 200.0, 200.0));
    clock("Violet's ring on it", &mut || whole(&p, &mut c));
    for (name, scr) in [("the apps", Scr::Apps(0)), ("an app", Scr::App("moonlander".into())), ("the storage", Scr::Storage), ("the Mac", Scr::Mac), ("the battery", Scr::Battery)] {
        c.reset_clip();
        p.open(scr);
        p.run(3000);
        clock(name, &mut || whole(&p, &mut c));
        p.hub.pop(p.now);
    }
}

/// A name is a text as any other: all of it at first, then word by word; a finger on it is the name's, one beside it ends the typing.
/// (SELECT_SHOTS=DIR writes what it looks like.)
#[test]
fn a_name_is_taken_word_by_word() {
    use violet::{device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP}, select::Word};
    for worn in [Worn::Light, Worn::Dark] {
        let dark = matches!(worn, Worn::Dark);
        let _held = held(worn);
        violet::clip::own("Moon");
        let mut p = Phone::new(sources());
        p.run(3000);
        p.on(&Hit::Open(Scr::Phone));
        p.run(900);
        // (the field goes by the real clock)
        let lives = |p: &mut Phone, ms: u64| {
            let end = std::time::Instant::now() + std::time::Duration::from_millis(ms);
            while std::time::Instant::now() < end {
                p.show.dirty |= p.hub.name_moves();
                p.frame();
                std::thread::sleep(std::time::Duration::from_millis(8));
            }
        };
        let taken = |p: &Phone| p.hub.typing.as_ref().map(|t| t.field.taken(&t.text).to_string());
        let shot = |p: &Phone, name: &str| {
            let Ok(dir) = std::env::var("SELECT_SHOTS") else { return };
            let mut out = format!("P6 {} {} 255\n", p.c.w, p.c.h).into_bytes();
            out.extend(p.c.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
            std::fs::write(format!("{dir}/myviolet-{name}{}.ppm", if dark { "-dark" } else { "" }), out).unwrap();
        };
        lives(&mut p, 100);
        shot(&p, "all");
        assert_eq!(taken(&p).as_deref(), Some("Moto G"));
        // a word of it: the first tap lets go of all, the second and third take one
        let row = p.hub.top().page.find(&Hit::PhoneName).unwrap().at;
        let f = Typography::load();
        let (left, y) = (row[0] + row[2] - crate::kit::IN - f.width(crate::kit::body(), "Moto G"), row[1] - p.hub.top().list.shown() + row[3] / 2.0);
        p.tap(left + 6.0, y);
        lives(&mut p, 500);
        for _ in 0..2 {
            p.tap(left + 6.0, y);
            lives(&mut p, 40);
        }
        lives(&mut p, 400);
        shot(&p, "word");
        assert_eq!((taken(&p).as_deref(), p.hub.is_typing()), (Some("Moto"), true));
        // an end pulled across to the right is not the swipe back
        let end = (left + f.width(crate::kit::body(), "Moto") + 2.0, y + 14.0);
        p.touch(TOUCH_DOWN, end.0, end.1);
        for n in 1..=20 {
            p.touch(TOUCH_MOVE, end.0 + n as f32, end.1);
            lives(&mut p, 8);
        }
        assert!(!p.goes() && *p.scr() == Scr::Phone);
        p.touch(TOUCH_UP, end.0 + 20.0, end.1);
        assert_eq!(taken(&p).as_deref(), Some("Moto G"));
        lives(&mut p, 300);
        let (x, y) = p.hub.typing.as_ref().unwrap().field.word_at(Word::Paste).unwrap();
        p.tap(x, y);
        assert_eq!(p.hub.typing.as_ref().map(|t| t.text.as_str()), Some("Moon"));
        lives(&mut p, 300);
        p.tap(180.0, 400.0);
        assert!(!p.hub.is_typing() && said().last().map(String::as_str) == Some("set fp.phoneName Moon"), "{:?}", said());
    }
}
