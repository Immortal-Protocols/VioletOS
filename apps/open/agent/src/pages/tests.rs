//! The pages, as they are drawn and as they are touched.
use super::*;
use crate::tests::{connected_agent, drain_json};
use serde_json::json;
use std::sync::mpsc::Receiver;

pub(super) fn screen() -> Canvas {
    Canvas::new(720, 1600)
}

/// The agent in one of the design's scenes, its picture after everything came to rest, and the time of that.
pub(super) fn shown(name: &str, f: &Typography) -> (Agent, Canvas, Instant) {
    let mut a = crate::test_agent();
    assert!(scenes::set(&mut a, name), "{name}");
    let mut cv = screen();
    let now = settle(&a, &mut cv, f, Instant::now());
    (a, cv, now)
}

/// Draw until nothing comes or goes any more, and the last word of an answer is there.
fn settle(a: &Agent, cv: &mut Canvas, f: &Typography, from: Instant) -> Instant {
    let mut now = from;
    for _ in 0..600 {
        now += Duration::from_millis(45);
        draw(a, cv, f, now);
        let v = &a.composer.view;
        if !moves(a) && v.stirs.get() & (TOUCH | WORDS | FOOT | COMING | PAIRS) == 0 && now > from + Duration::from_millis(400) {
            break;
        }
    }
    now
}

pub(super) fn picture(cv: &Canvas, name: &str) {
    let Ok(dir) = std::env::var("AGENT_SCREEN_OUT") else { return };
    let mut ppm = format!("P6\n{} {}\n255\n", cv.w, cv.h).into_bytes();
    ppm.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
    std::fs::write(std::path::Path::new(&dir).join(format!("{name}.ppm")), ppm).unwrap();
}

/// A phone in a hand: what is drawn is what is touched.
pub(super) struct Hand {
    pub a: Agent,
    pub cv: Canvas,
    pub f: Typography,
    pub now: Instant,
    pub t_us: u64,
}
impl Hand {
    pub fn new(a: Agent) -> Hand {
        let (f, mut cv) = (Typography::load(), screen());
        let now = settle(&a, &mut cv, &f, Instant::now());
        Hand { a, cv, f, now, t_us: 1_000_000 }
    }
    pub fn look(&mut self) {
        self.now = settle(&self.a, &mut self.cv, &self.f, self.now);
    }
    /// As the main loop hands a touch on.
    pub fn tap_at(&mut self, x: f32, y: f32) {
        let (x, y) = (fp::px(x), fp::px(y));
        self.t_us += 400_000;
        self.a.touch_down(x, y, self.t_us, &self.f);
        self.t_us += 60_000;
        if !self.a.touch_up(self.t_us) {
            self.a.tap(x, y, &self.f);
        }
        self.look();
    }
    pub fn there(&self, hit: &Hit) -> bool {
        self.a.composer.view.target(hit).is_some()
    }
    pub fn tap(&mut self, hit: Hit) {
        let (x, y, w, h) = self.a.composer.view.target(&hit).unwrap_or_else(|| panic!("{hit:?} is not on {:?}", scene(&self.a)));
        let (x, y) = (x + w / 2., y + h / 2.);
        assert_eq!(self.a.composer.view.at(x, y), Some(hit), "something lies over it");
        self.tap_at(x, y);
    }
    pub fn write(&mut self, text: &str) {
        self.a.write(text);
        self.look();
    }
    /// The finger goes up or down by `dy` in five steps of `ms` and lets go: on the glass, with a frame between any two.
    fn slip(&mut self, from: (f32, f32), dy: f32, ms: u64) {
        self.t_us += 400_000;
        self.a.touch_down(fp::px(from.0), fp::px(from.1), self.t_us, &self.f);
        for i in 1..=5 {
            self.t_us += ms * 1000;
            self.a.touch_move(fp::px(from.0), fp::px(from.1 + dy * i as f32 / 5.), self.t_us);
            self.now += Duration::from_millis(ms);
            draw(&self.a, &mut self.cv, &self.f, self.now);
        }
        self.t_us += 4_000;
        if !self.a.touch_up(self.t_us) && dy.abs() <= tokens::gesture::SLOP {
            self.a.tap(fp::px(from.0), fp::px(from.1 + dy), &self.f);
        }
        self.look();
    }
    pub fn swipe(&mut self, from: (f32, f32), by: &[f32], ms: u64) {
        self.a.touch_down(fp::px(from.0), fp::px(from.1), self.t_us, &self.f);
        for dx in by {
            self.t_us += ms * 1000;
            self.a.touch_move(fp::px(from.0 + dx), fp::px(from.1), self.t_us);
            draw(&self.a, &mut self.cv, &self.f, self.now);
        }
        self.t_us += 1000;
        assert!(self.a.touch_up(self.t_us), "a swipe presses nothing");
        // (the page goes on by itself, on the clock of the frames)
        for _ in 0..100 {
            self.now = Instant::now().max(self.now) + Duration::from_millis(16);
            draw(&self.a, &mut self.cv, &self.f, self.now);
            self.a.step_pages();
        }
        self.look();
    }
}

/// A real finger is never quite still, and it goes over a page now and then where nothing scrolls. (25 Dec, on the phone: a
/// slip on the empty first page threw a talk that was not there, nothing ever stopped it, and from then on every touch was
/// taken for the one that catches it: no key under the head did anything, on that page and on the Mac's.)
#[test]
fn a_finger_that_slips_where_nothing_scrolls_takes_no_key_away() {
    let _look = studio();
    let (h, ..) = with_mac();
    let mut h = h;
    h.a.lines.clear();
    h.look();
    for (dy, ms) in [(-60., 8), (60., 8), (-14., 40), (14., 16)] {
        h.slip((180., 500.), dy, ms);
        h.tap(Hit::Tip(1));
        assert_eq!((scene(&h.a), h.a.composer.typing), (Scene::Wish, true), "{dy}");
        h.slip((40., 330.), dy, ms);
        h.tap(Hit::Plus);
        assert_eq!(h.a.composer.view.menu, Menu::Plus, "{dy}: what one began to write takes no key away");
        h.tap(Hit::Begin);
        h.a.composer.draft.clear();
        h.a.composer.typing = false;
        h.look();
        h.tap(Hit::Mac);
        h.slip((180., 700.), dy, ms);
        h.tap(Hit::Unpair);
        assert_eq!(h.a.composer.view.float, Some(Float::Unpair), "{dy}");
        h.tap(Hit::No);
        h.tap(Hit::Back);
    }
}

/// A phone with a Mac that tells what it does, and what the phone sends to it.
pub(super) fn with_mac() -> (Hand, Receiver<Vec<u8>>, crate::secure::Session) {
    let (mut a, rx, mac, ..) = connected_agent();
    a.focused = true;
    a.on_json(json!({"t": "hello", "name": "MacBook Air", "typed_status": true, "work": 1}));
    (Hand::new(a), rx, mac)
}
pub(super) fn sent(rx: &Receiver<Vec<u8>>, mac: &mut crate::secure::Session, kind: &str) -> Vec<serde_json::Value> {
    drain_json(rx, mac).into_iter().filter(|m| m["t"] == kind).collect()
}
pub(super) const BRIEF: &str = "VioletOS Mission #7: Bigger drops\nCategory: Apps | Tier: Small\nIssue: https://example.com/7";
pub(super) fn builds(n: u64, stage: &str, more: serde_json::Value) -> serde_json::Value {
    let mut row = json!({"id": 7, "title": "Bigger drops", "stage": stage});
    row.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    json!({"t": "builds", "sequence": n, "builds": [row]})
}

/// With AGENT_SCREEN_OUT=dir every page as dir/NAME.ppm, to be laid beside the design's.
#[test]
fn every_page_can_be_seen() {
    let _look = studio();
    let f = Typography::load();
    for name in scenes::ALL {
        let (a, cv, _) = shown(name, &f);
        assert!(cv.px.iter().any(|p| p & 0xff > 0x80), "{name} is empty");
        // (the upper 34 are the phone's top edge: only what has been scrolled runs under it)
        let scrolled = a.composer.log.borrow().scroll.offset() > 0. || a.composer.view.list.borrow().offset() > 0.;
        // (far out of focus, behind a menu, a breath of the round keys comes up there)
        assert!(scrolled || matches!(name, "scan" | "photo") || cv.px[..720 * 68].iter().all(|p| p & 0xff <= 9), "{name} draws where the edge speaks: {}", cv.px[..720 * 68].iter().map(|p| p & 0xff).max().unwrap());
        picture(&cv, name);
    }
}

/// While only a part moves, the page is drawn again in that part alone: that has to be the very picture the whole page
/// would be, also a moment later.
#[test]
fn what_moves_is_drawn_as_the_whole_page_would_have_it() {
    let _look = studio();
    let f = Typography::load();
    // (the camera's picture is news each time)
    for name in scenes::ALL.into_iter().filter(|n| !matches!(*n, "scan" | "photo")) {
        let (a, mut cv, now) = shown(name, &f);
        assert!(!moves(&a), "{name} comes to rest");
        // (now and then the caret or a shimmer changes its place: a second of it)
        for n in 1..=5 {
            let then = now + Duration::from_millis(217 * n);
            // (a word that comes or is sure by now begins or ends, and what grows sets off or is there: that frame is drawn whole)
            let Some(boxes) = parts(&a, &mut cv, &f, then) else {
                let news = a.composer.view.stir(&a, &f, then) ^ a.composer.view.stirred.get();
                assert!(matches!(name, "voice" | "speak" | "speak-plan" | "dictate") || news == GROWS, "{name}: no parts, for {news:#b}");
                draw(&a, &mut cv, &f, then);
                continue;
            };
            let area: i32 = boxes.iter().map(|r| r.width() * r.height()).sum();
            assert!(area < 720 * 1600 * 2 / 5, "{name}: {boxes:?} is most of the screen");
            let mut whole = screen();
            whole.copy_rows(&cv, 0, 1600);
            draw(&a, &mut whole, &f, then);
            // (a ring asked twice for the same moment may be a hair's breadth on: a shade or two, never a place)
            let far = |p: u32, w: u32| (0..3).any(|c| (p >> (8 * c) & 0xff).abs_diff(w >> (8 * c) & 0xff) > 4);
            let off = cv.px.iter().zip(&whole.px).position(|(p, w)| far(*p, *w));
            if off.is_some() {
                picture(&cv, "differs-parts");
                picture(&whole, "differs-whole");
            }
            assert!(off.is_none(), "{name}, {n}: differs at {:?}", off.map(|i| (i % 720 / 2, i / 720 / 2)));
        }
    }
}

/// The ring stands over its words with 10 between, its left edge on theirs, and nothing is ever beside it.
#[test]
fn the_ring_stands_above_its_words() {
    let _look = studio();
    let (_, cv, _) = shown("talk", &Typography::load());
    let lit = |x0: i32, y0: i32, x1: i32, y1: i32| -> Vec<(i32, i32)> {
        (y0 * 2..y1 * 2).flat_map(|y| (x0 * 2..x1 * 2).map(move |x| (x, y))).filter(|&(x, y)| cv.get(x, y) & 0xff > 0x30).map(|(x, y)| (x / 2, y / 2)).collect()
    };
    // your words begin at 112 and take 44; the ring stands 20 under them, 30 across
    let ring = lit(0, 160, 360, 208);
    assert!(!ring.is_empty() && ring.iter().all(|p| (18..50).contains(&p.0) && (175..207).contains(&p.1)), "{:?}", ring.iter().max());
    assert!(lit(0, 208, 360, 218).is_empty(), "12 between the ring and the words");
    let words = lit(0, 218, 360, 242);
    let left = words.iter().map(|p| p.0).min().unwrap();
    assert!((24..=26).contains(&left), "the words begin at 24: {left}");
}

/// What is on the screen where this phone's code stands, as a reader finds it on the 720 x 1600 of the panel.
pub(super) fn read_off(cv: &Canvas) -> Vec<String> {
    let grey: Vec<u8> = cv.px.iter().map(|p| ((p >> 16 & 0xff) * 77 + (p >> 8 & 0xff) * 151 + (p & 0xff) * 28 >> 8) as u8).collect();
    crate::scan::decode(720, 1600, &grey)
}

/// The code the page shows is the address of this phone's own room, whole px a module, and a reader takes it off the screen as
/// it is: with a short and a long way to the relay, on a phone that is dark and on one that is light.
#[test]
fn the_code_on_the_page_can_be_read_at_its_real_size() {
    let _look = studio();
    let f = Typography::load();
    for (value, ground, boxes) in [("dark", "950", "900"), ("warm", "100", "0")] {
        fp::look::wear(fp::look::settings_from(&[("form", "studio"), ("theme", "ivory"), ("ground", ground), ("box", boxes)]));
        for (relay, module) in [
            ("https://relay.chariots.sh", 12.),
            ("https://relay.violetphone.com", 12.),
            ("https://agent-2af29451c05342fcbb9db79b4df48ce1.apps.chariots.sh", 10.),
            ("https://agent-2af29451c05342fcbb9db79b4df48ce1.a-very-long-name-of-a-place.apps.chariots.sh/of/somebody", 9.),
        ] {
            let mut a = crate::test_agent();
            assert!(scenes::set(&mut a, "show"));
            a.relay = relay.into();
            let mut cv = screen();
            settle(&a, &mut cv, &f, Instant::now());
            let want = a.pairing_url();
            assert!(want.starts_with(&format!("violet-agent:1?r={relay}&k=")) && want.ends_with("&n=Violet"));
            assert_eq!(read_off(&cv), [want.clone()], "{value}: {relay}");
            let code = crate::code::Code::new(&want).unwrap();
            assert_eq!(code.module(pair::GROUND.2), module, "{relay}: {} modules", code.size());
        }
    }
}

/// Not in the internet, this phone is not where its code leads: it shows none, says so and leads to Wi-Fi. The code (the one it
/// had) is there as soon as it is online.
#[test]
fn without_the_internet_there_is_no_code_but_the_way_to_wifi() {
    let _look = studio();
    let mut a = crate::test_agent();
    assert!(scenes::set(&mut a, "show"));
    a.relay_up = false;
    let (url, secret) = (a.pairing_url(), a.secret);
    let mut h = Hand::new(a);
    h.look();
    assert!(read_off(&h.cv).is_empty(), "none before the first try has gone through");
    assert!(!h.there(&Hit::Wifi), "nothing is wrong yet");
    // no network at all
    h.a.on_net(crate::link::Net::Lost("Network unreachable (os error 101)".into(), true));
    h.look();
    assert!(read_off(&h.cv).is_empty(), "a code that nobody can answer");
    assert!(h.there(&Hit::Wifi) && h.there(&Hit::Back) && !h.there(&Hit::Read), "the camera leads nowhere either");
    h.tap(Hit::Wifi);
    assert_eq!(scene(&h.a), Scene::Show, "it waits here");
    // a network without the internet
    h.a.on_net(crate::link::Net::Lost("failed to lookup address information: Try again".into(), false));
    h.look();
    assert!(read_off(&h.cv).is_empty() && h.there(&Hit::Wifi));
    // online
    h.a.on_net(crate::link::Net::Connected);
    h.look();
    assert_eq!((read_off(&h.cv), h.a.secret), (vec![url.clone()], secret));
    assert!(h.there(&Hit::Read) && !h.there(&Hit::Wifi));
    // a line that broke is tried again at once: no alarm, but no code either
    h.a.on_net(crate::link::Net::Lost("relay closed".into(), false));
    h.look();
    assert!(read_off(&h.cv).is_empty() && !h.there(&Hit::Wifi));
    h.a.on_net(crate::link::Net::Connected);
    h.look();
    assert_eq!(read_off(&h.cv), [url]);
}

/// Somebody looks at the page and has just joined a network: the relay is asked for every three seconds, not when the link's own
/// wait is over. On the other pages, and in the pocket, nothing is hurried.
#[test]
fn the_relay_is_asked_for_again_while_somebody_waits_for_the_code() {
    let _look = studio();
    let mut a = crate::test_agent();
    assert!(scenes::set(&mut a, "show-silent"));
    let (tx, rx) = std::sync::mpsc::channel();
    a.link = Some(crate::link::Outbox::from_sender(tx));
    let from = a.hurried;
    let asked = |a: &mut Agent, s: f32| {
        a.hurry(from + Duration::from_secs_f32(s));
        rx.try_iter().filter(Vec::is_empty).count()
    };
    a.focused = false;
    assert_eq!(asked(&mut a, 5.), 0, "not in the pocket");
    a.focused = true;
    assert_eq!((asked(&mut a, 2.9), asked(&mut a, 5.), asked(&mut a, 7.9), asked(&mut a, 8.1)), (0, 1, 0, 1));
    a.relay_up = true;
    assert_eq!(asked(&mut a, 20.), 0, "it is reached");
    a.relay_up = false;
    a.composer.view.page = Page::Talk;
    assert_eq!(asked(&mut a, 30.), 0, "nobody waits for it here");
}

/// The code page left open: a phone that has a Mac is back with it as soon as nobody looks, and shows a new code when it is seen
/// again. While a Mac is just answering, and on a phone that has none, leaving changes nothing.
#[test]
fn a_code_nobody_looks_at_does_not_keep_the_phone_from_its_mac() {
    let _look = studio();
    let (mut a, ..) = connected_agent();
    a.relay = "http://127.0.0.1:9".into();
    a.focused = true;
    let mine = a.saved.peer;
    a.chosen(Hit::Show);
    let (first, room) = (a.secret, a.room);
    assert!(a.rejoin && first.is_some());
    crate::agent_focus_lost(&mut a);
    assert!(!a.rejoin && a.secret.is_none() && a.saved.peer == mine && a.room != room, "with its own Mac");
    crate::agent_focus_gained(&mut a);
    assert_eq!(scene(&a), Scene::Show);
    assert!(a.rejoin && a.secret.is_some() && a.secret != first, "a new code");
    // one is answering just now
    (a.came, a.relay_up) = (Some(true), true);
    let second = a.secret;
    crate::agent_focus_lost(&mut a);
    assert!(a.rejoin && a.secret == second);
    // no Mac at all: it goes on waiting for the first
    let mut b = crate::test_agent();
    assert!(scenes::set(&mut b, "show"));
    let one = b.secret;
    crate::agent_focus_lost(&mut b);
    crate::agent_focus_gained(&mut b);
    assert!(!b.rejoin && b.secret == one);
}

/// Drawn while nobody looks, a page is whole in its first frame, and the first touch on it counts: a finger that pulls the
/// agent in from the edge finds it as it stands, also when it is another page than the one that was drawn last.
#[test]
fn a_page_that_is_drawn_behind_another_app_stands_in_its_first_frame() {
    let _look = studio();
    let f = Typography::load();
    let (h, ..) = with_mac();
    let mut h = h;
    h.tap(Hit::Mac);
    h.a.write("A tea timer");
    h.a.composer.view.home();
    stand(&h.a);
    let mut behind = screen();
    draw(&h.a, &mut behind, &f, h.now);
    assert!(!moves(&h.a), "nothing of it is on its way");
    h.look();
    // (the caret goes on and off, the ring turns: the words and the keys are the same)
    let off = behind.px.iter().zip(&h.cv.px).filter(|(a, b)| (**a & 0xff).abs_diff(**b & 0xff) > 40).count();
    assert!(off < 6000, "{off} pixels came later");
    let mut fresh = Hand { a: h.a, cv: behind, f, now: h.now, t_us: 9_000_000 };
    fresh.tap(Hit::Chats);
    assert_eq!(scene(&fresh.a), Scene::Chats);
}

/// The key of the page opens Settings where a network is joined.
#[test]
fn open_wifi_opens_the_page_for_wifi() {
    let _look = studio();
    let mut a = crate::test_agent();
    let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = asked.clone();
    a.sys_hook = Box::new(move |line: &str| {
        log.lock().unwrap().push(line.to_string());
        "ok".into()
    });
    a.chosen(Hit::Wifi);
    assert_eq!(*asked.lock().unwrap(), ["set ui.settings wifi", "open /apps/settings"]);
}

/// The two are one only once they are paired.
#[test]
fn the_phone_and_the_mac_touch_only_when_they_are_paired() {
    let _look = studio();
    // a line between them, over the page's height where the drops are
    let f = Typography::load();
    let joined = |name: &str| {
        let (_, cv, _) = shown(name, &f);
        (0..720).step_by(2).filter(|&x| (0..230).all(|dy| cv.get(x, 230 + dy * 2) & 0xff < 0x80)).filter(|x| (240..480).contains(x)).count() == 0
    };
    assert!(!joined("first") && !joined("joining") && joined("paired"));
}

/// The right key of the head leads to the Mac from the first page, and from every conversation to a new one, which is the
/// first page again. It is as large as a finger.
#[test]
fn the_right_key_leads_to_the_mac_or_to_a_new_chat() {
    let _look = studio();
    let f = Typography::load();
    for (name, hit) in [("home", Hit::Mac), ("type", Hit::Mac), ("talk", Hit::New), ("build", Hit::New), ("work", Hit::New), ("asleep", Hit::New)] {
        let (a, ..) = shown(name, &f);
        let (x, y, w, h) = a.composer.view.target(&hit).unwrap_or_else(|| panic!("{name} has none"));
        assert!(w >= 48. && h >= 48. && x + w >= 352. && y >= 24., "{name}: {x} {y} {w} {h}");
        let mut hand = Hand::new(a);
        hand.tap_at(326., HEAD_TOP + 22.);
        if hit == Hit::New {
            assert!(scene(&hand.a) == Scene::Talk && hand.a.lines.is_empty(), "{name}");
            hand.tap_at(326., HEAD_TOP + 22.);
        }
        assert_eq!(scene(&hand.a), Scene::Mac, "{name}");
        hand.tap(Hit::Back);
        assert!(!hand.there(&Hit::Unpair), "{name}: back");
    }
}

#[test]
fn what_one_writes_is_sent_and_the_key_stops_the_answer_for_good() {
    let _look = studio();
    let (mut h, rx, mut mac) = with_mac();
    h.write("why is my battery low?");
    h.tap(Hit::Go);
    let typed = sent(&rx, &mut mac, "typed");
    assert_eq!(typed.len(), 1);
    let (id, scope) = (typed[0]["message_id"].clone(), typed[0]["conversation_id"].clone());
    assert!(h.a.answering() && h.a.can_stop(), "it is on its way: that can be stopped already");
    h.a.on_json(json!({"t": "typed_status", "conversation_id": scope, "message_id": id, "status": "accepted"}));
    h.a.on_json(json!({"t": "state", "conversation_id": scope, "message_id": id, "state": "thinking", "detail": "Reading the settings"}));
    assert_eq!(h.a.work.doing(), Some("Reading the settings"));
    h.a.on_json(json!({"t": "transcript", "conversation_id": scope, "message_id": id, "who": "agent", "text": "Maps was ope", "final": false}));
    h.look();
    // (a word that is only half there is not shown, and does not stay)
    h.tap(Hit::Go);
    let stop = sent(&rx, &mut mac, "stop");
    assert_eq!((stop.len(), stop[0]["answer"].as_bool()), (1, Some(true)), "the Mac is told that the answer is not wanted");
    let said = vec![(true, "why is my battery low?".to_string()), (false, "Maps was".into()), (false, "Stopped.".into())];
    assert_eq!(h.a.lines, said);
    // what is still on its way changes nothing
    h.a.on_json(json!({"t": "typed_status", "conversation_id": scope, "message_id": id, "status": "error", "error": "Stopped."}));
    h.a.on_json(json!({"t": "transcript", "conversation_id": scope, "message_id": id, "who": "agent", "text": "Maps was open for two hours", "final": true}));
    h.look();
    assert_eq!((&h.a.lines, h.a.partial.is_none(), h.a.chat.error.as_str(), h.a.can_stop()), (&said, true, "", false));
    // and the talk goes on
    h.write("and now?");
    h.tap(Hit::Go);
    assert_eq!(sent(&rx, &mut mac, "typed")[0]["text"], "and now?");
}

/// Something typed while an answer is written: at once it takes its place, or it waits behind it.
#[test]
fn right_away_ends_the_answer_and_after_this_waits_for_it() {
    let _look = studio();
    for at_once in [true, false] {
        let (mut h, rx, mut mac) = with_mac();
        h.write("tell me a long story");
        h.tap(Hit::Go);
        let first = sent(&rx, &mut mac, "typed")[0].clone();
        h.a.on_json(json!({"t": "typed_status", "conversation_id": first["conversation_id"], "message_id": first["message_id"], "status": "accepted"}));
        h.write("a shorter one");
        h.tap(Hit::When(at_once));
        h.tap(Hit::Go);
        let all = drain_json(&rx, &mut mac);
        let kinds: Vec<&str> = all.iter().filter_map(|m| m["t"].as_str()).filter(|t| matches!(*t, "stop" | "typed")).collect();
        assert_eq!(kinds, if at_once { vec!["stop", "typed"] } else { vec!["typed"] });
        assert!(h.a.composer.view.at_once, "the next time it is asked anew");
    }
}

#[test]
fn a_build_stands_at_its_place_and_is_stopped_on_the_mac() {
    let _look = studio();
    let (mut h, rx, mut mac) = with_mac();
    h.a.lines = vec![(true, BRIEF.into())];
    h.a.on_json(builds(1, "building", json!({"steps": [{"text": "Reading the code", "s": 9}]})));
    h.look();
    // in the talk it is a line that opens to its steps, and those lead to its page, where all of them can be seen
    h.tap(Hit::Works(7));
    h.tap(Hit::Build(7));
    assert_eq!(scene(&h.a), Scene::Build(7));
    h.tap(Hit::Steps(Did::Build(7)));
    assert_eq!(h.a.composer.view.float, Some(Float::Steps(Did::Build(7))));
    h.tap_at(180., 60.);
    assert!(h.a.composer.view.float.is_none(), "a touch beside it closes it");
    h.tap(Hit::Back);
    assert_eq!(scene(&h.a), Scene::Talk);
    // the field's key is Stop, and it is the Mac that stops: nothing is said before it did
    drain_json(&rx, &mut mac);
    h.tap(Hit::Go);
    assert_eq!(sent(&rx, &mut mac, "build_stop"), vec![json!({"t": "build_stop", "id": 7})]);
    assert_eq!(h.a.lines.len(), 1);
    assert!(h.a.builds.job(7).unwrap().live());
    h.a.on_json(builds(2, "failed", json!({"stopped": true})));
    h.look();
    assert_eq!(h.a.composer.view.outcome, Some(Outcome::Build(7)));
    drain_json(&rx, &mut mac);
    h.tap(Hit::Retry);
    assert_eq!(sent(&rx, &mut mac, "build_retry"), vec![json!({"t": "build_retry", "id": 7})]);
    // and as soon as it goes on, one sees it grow
    h.a.on_json(builds(3, "building", json!({})));
    h.a.step_pages();
    assert_eq!(scene(&h.a), Scene::Build(7));
}

#[test]
fn words_written_while_it_builds_go_into_the_build() {
    let _look = studio();
    let (mut h, rx, mut mac) = with_mac();
    h.a.lines = vec![(true, BRIEF.into())];
    h.a.on_json(builds(1, "building", json!({})));
    h.look();
    for (text, at_once, said) in [("a little slower", true, "It goes into this build."), ("and a sound", false, "That comes next, once this one is on your phone.")] {
        h.write(text);
        h.tap(Hit::When(at_once));
        drain_json(&rx, &mut mac);
        h.tap(Hit::Go);
        let all = drain_json(&rx, &mut mac);
        assert_eq!(all.iter().find(|m| m["t"] == "build_add"), Some(&json!({"t": "build_add", "id": 7, "text": text, "now": at_once})));
        assert!(all.iter().all(|m| m["t"] != "typed"), "it is no message to the assistant");
        assert_eq!(h.a.lines.last().unwrap(), &(false, said.to_string()));
    }
    // a Mac that cannot do that is not asked to: the words are a message, and there is nothing to stop
    let (mut a, rx, mut mac, ..) = connected_agent();
    a.on_json(json!({"t": "hello", "name": "Old Mac", "typed_status": true}));
    a.lines = vec![(true, BRIEF.into())];
    a.on_json(builds(1, "building", json!({})));
    let mut h = Hand::new(a);
    assert!(!h.a.can_stop());
    h.write("a little slower");
    assert!(!h.there(&Hit::When(true)));
    h.tap(Hit::Go);
    let all = drain_json(&rx, &mut mac);
    assert!(all.iter().any(|m| m["t"] == "typed") && all.iter().all(|m| m["t"] != "build_add"));
}

#[test]
fn what_came_of_a_build_is_asked_about_and_done() {
    let _look = studio();
    let (mut h, rx, mut mac) = with_mac();
    let opened = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = opened.clone();
    h.a.sys_hook = Box::new(move |line| {
        log.lock().unwrap().push(line.to_string());
        "ok".into()
    });
    h.a.lines = vec![(true, BRIEF.into())];
    h.a.on_json(builds(1, "building", json!({})));
    h.a.on_json(builds(2, "failed", json!({"detail": "The app is larger than the phone’s limit"})));
    h.look();
    assert!(h.there(&Hit::Retry) && h.there(&Hit::Leave) && h.there(&Hit::Field), "it asks, and one can just as well write");
    h.tap(Hit::Leave);
    assert!(h.a.composer.view.outcome.is_none() && h.there(&Hit::Go));
    // tried again, and this time it is there
    h.a.on_json(builds(3, "building", json!({})));
    h.a.on_json(builds(4, "installed", json!({"app": "drops"})));
    h.look();
    h.tap(Hit::Open("drops".into()));
    assert!(opened.lock().unwrap().iter().any(|l| l == "open /apps/drops explicit"), "{:?}", opened.lock().unwrap());
    // "Change something" puts the app into the field
    h.a.composer.view.outcome = Some(Outcome::Build(7));
    h.look();
    h.tap(Hit::Different);
    assert_eq!((about(&h.a), h.a.composer.typing, scene(&h.a)), (Some(("drops".into(), "Bigger drops".into())), true, Scene::Wish));
    drain_json(&rx, &mut mac);
    h.a.composer.draft = "a little slower".into();
    h.look();
    h.tap(Hit::Go);
    assert_eq!(sent(&rx, &mut mac, "typed")[0]["text"], "Change the app Bigger drops on my phone. What should be different: a little slower.", "the Mac is told which one");
    assert_eq!(h.a.lines.last().unwrap(), &(true, "Change Bigger drops: a little slower".to_string()), "and in the talk it is short");
    assert!(h.a.composer.view.about.is_none());
}

#[test]
fn an_offer_is_put_on_only_when_it_is_said_so() {
    let _look = studio();
    let (mut h, rx, mut mac) = with_mac();
    h.a.on_json(json!({"t": "staged_offer", "offer_id": "tides", "kind": "app", "target_name": "tides", "title": "Tide Table"}));
    h.look();
    h.tap(Hit::Chats);
    h.tap(Hit::Offer);
    assert_eq!(scene(&h.a), Scene::Offer);
    drain_json(&rx, &mut mac);
    h.tap(Hit::NotNow);
    assert_eq!((h.a.staged_offer.as_ref().unwrap().state.as_str(), scene(&h.a)), ("ready", Scene::Chats), "it goes on waiting there");
    assert!(drain_json(&rx, &mut mac).is_empty());
    h.tap(Hit::Offer);
    h.tap(Hit::Install);
    assert_eq!(h.a.staged_offer.as_ref().unwrap().state, "installing");
    // now it is on its way, and the key takes it back
    h.tap(Hit::NotNow);
    assert!(h.a.staged_offer.is_none());
    assert_eq!(sent(&rx, &mut mac, "dismiss_offer").len(), 1);
}

/// A plan stands in the talk with its steps and two keys; "Build it" builds that one, and nothing is asked of the model.
#[test]
fn a_plan_is_built_as_it_stands() {
    let _look = studio();
    let (mut h, rx, mut mac) = with_mac();
    h.a.lines = vec![(true, "bigger drops, please".into())];
    let plan = |id: u64| json!({"t": "transcript", "who": "agent", "final": true, "text": "I would do this:", "plan": {"id": id, "title": "Bigger drops", "steps": ["Make each drop twice as large", "Bring them in from the left"], "minutes": 3}});
    h.a.on_json(plan(70));
    assert_eq!(h.a.lines[1].1, "I would do this:\n1. Make each drop twice as large\n2. Bring them in from the left\n\nAbout three minutes.");
    h.look();
    assert!(h.there(&Hit::BuildIt) && h.there(&Hit::Differently) && h.there(&Hit::Field));
    // something different: the field, and with the new plan the old one has no key any more
    h.tap(Hit::Differently);
    assert!(h.a.composer.typing && h.a.composer.draft.is_empty() && h.there(&Hit::Go));
    h.write("only a little larger");
    h.tap(Hit::Go);
    assert!(!h.there(&Hit::BuildIt));
    let asked = h.a.chat.pending[0].id.clone();
    h.a.chat.acknowledge(&asked);
    h.a.chat.remember_transcript(&asked, false);
    h.a.on_json(plan(71));
    h.look();
    drain_json(&rx, &mut mac);
    h.tap(Hit::BuildIt);
    let all = drain_json(&rx, &mut mac);
    assert_eq!(all.iter().find(|m| m["t"] == "build_plan"), Some(&json!({"t": "build_plan", "id": 71})));
    assert!(all.iter().all(|m| m["t"] != "typed"), "the model is not asked again");
    assert_eq!(h.a.lines.last().unwrap(), &(true, "Build it".to_string()));
    // the Mac's list says how far it is, under the yes
    let row = |n: u64, stage: &str| json!({"t": "builds", "sequence": n, "builds": [{"id": 71, "title": "Bigger drops", "stage": stage, "detail": "It does not compile", "steps": [{"text": "Reading the code", "s": 9}]}]});
    h.a.on_json(row(1, "building"));
    h.look();
    assert_eq!(talk::stops(&h.a), Some(talk::Stops::Build(71)), "it is this conversation's build");
    let lines = h.a.lines.len();
    h.a.on_json(row(2, "failed"));
    assert_eq!((h.a.lines.len(), h.a.composer.view.outcome.clone()), (lines, Some(Outcome::Build(71))), "it stands there already: no line of a mission is added");
    // typed it counts as well, and while talking there is a key for it
    h.a.composer.view.outcome = None;
    h.a.on_json(plan(72));
    assert!(["Build it!", "ok, go ahead", "Yes please"].iter().all(|t| talk::is_yes(t)) && !talk::is_yes("yes but slower"));
    h.write("build it");
    drain_json(&rx, &mut mac);
    h.tap(Hit::Go);
    assert_eq!(sent(&rx, &mut mac, "build_plan")[0]["id"], 72);
    h.a.on_json(plan(73));
    h.a.home_session = true;
    h.a.muted = false;
    h.look();
    assert!(h.there(&Hit::End) && !h.there(&Hit::Stop));
    h.tap(Hit::BuildIt);
    assert!(!h.a.home_session && h.a.chat.plan.as_ref().is_some_and(|p| p.id == 73 && p.built));
    h.a.chat.plan.as_mut().unwrap().id = 71;
    // a plan the Mac does not have any more is said to be gone
    h.a.on_json(json!({"t": "plan_gone", "id": 71}));
    assert!(h.a.chat.plan.is_none() && h.a.lines.last().unwrap().1.contains("does not have that plan"));
}

/// The Mac says "building" of every build. One that is in its list stands once, at its place; one asked for while talking
/// stands at the end, and is asked about there when it is finished.
#[test]
fn a_build_stands_only_once() {
    let _look = studio();
    let f = Typography::load();
    let (mut a, ..) = shown("build", &f);
    a.activity = Activity::Building;
    let grows = |a: &Agent| talk::what(a, &Scene::Talk, Instant::now()).items.iter().filter(|i| matches!(i, items::Item::Works { .. })).count();
    assert_eq!(grows(&a), 1, "it is seen once");
    assert_eq!(talk::stops(&a), Some(talk::Stops::Build(7)));
    let (mut h, ..) = with_mac();
    h.a.lines = vec![(true, "make me a tide table".into()), (false, "I am on it.".into())];
    h.a.activity = Activity::Building;
    assert_eq!(talk::stops(&h.a), Some(talk::Stops::Work));
    h.a.on_json(json!({"t": "state", "state": "listening"}));
    h.a.on_json(json!({"t": "builds", "sequence": 1, "builds": [{"id": 9, "title": "Tide Table", "stage": "ready", "waits": true}]}));
    h.look();
    assert!(h.there(&Hit::Allow(9)), "it is asked about where one talked");
}

/// What was built waits for a yes, here or at the phone's edge, and a system change is put on by the store.
#[test]
fn a_finished_build_is_put_on_only_with_a_yes() {
    let _look = studio();
    let (mut h, rx, mut mac) = with_mac();
    let opened = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = opened.clone();
    h.a.sys_hook = Box::new(move |line| {
        log.lock().unwrap().push(line.to_string());
        "ok".into()
    });
    h.a.lines = vec![(true, BRIEF.into())];
    h.a.on_json(json!({"t": "settings", "awake": true, "ask": true}));
    h.a.on_json(builds(1, "ready", json!({"waits": true, "steps": [{"text": "Building it", "s": 90}]})));
    h.look();
    assert!(!h.a.can_stop() && h.there(&Hit::Allow(7)) && h.there(&Hit::Leave) && !h.there(&Hit::See(7)), "no picture, so there is nothing to see first");
    drain_json(&rx, &mut mac);
    // not now: it goes on waiting among the chats
    h.tap(Hit::Leave);
    assert!(!h.there(&Hit::Allow(7)) && drain_json(&rx, &mut mac).is_empty());
    h.tap(Hit::Chats);
    h.tap(Hit::Build(7));
    h.tap(Hit::Discard(7));
    assert_eq!(sent(&rx, &mut mac, "build_stop"), vec![json!({"t": "build_stop", "id": 7})], "one can be rid of it");
    h.tap(Hit::Build(7));
    h.tap(Hit::Allow(7));
    assert_eq!(sent(&rx, &mut mac, "build_install"), vec![json!({"t": "build_install", "id": 7})]);
    // at the edge, when one is somewhere else
    h.a.on_json(builds(2, "ready", json!({"waits": true, "change": "bigger-drops"})));
    h.a.focused = false;
    h.a.poll_edge(Instant::now());
    assert!(opened.lock().unwrap().iter().any(|l| l.starts_with("top say ask") && l.contains("Install Bigger drops?")));
    h.a.top_answered("ask", "yes");
    assert_eq!(sent(&rx, &mut mac, "build_install").len(), 1);
    assert!(opened.lock().unwrap().iter().any(|l| l == "open /apps/osstore"), "a change to the system goes on from the store");
    let show = format!("{}show", h.a.shop.files.ask.trim_end_matches("ask"));
    assert_eq!(std::fs::read_to_string(&show).unwrap(), "made/bigger-drops", "and the store is told what it is about");
    // into the store for everyone: its page is got ready there, as with the store's own key
    h.a.composer.view.go(Page::Look(7));
    h.a.chosen(Hit::ToStore(7));
    let asked = sent(&rx, &mut mac, "store");
    assert_eq!((asked[0]["ask"].as_str(), asked[0]["id"].as_str()), (Some("prepare"), Some("bigger-drops")));
    assert_eq!(std::fs::read_to_string(show).unwrap(), "publish/bigger-drops\tBigger drops");
}

#[test]
fn before_and_after_pour_into_each_other() {
    let _look = studio();
    let f = Typography::load();
    let (mut a, ..) = shown("need", &f);
    assert!(a.composer.view.target(&Hit::See(7)).is_some(), "there is a picture");
    a.chosen(Hit::See(7));
    let mut cv = screen();
    let t = Instant::now();
    let at = |a: &Agent| a.composer.view.pour.get().way.value();
    draw(&a, &mut cv, &f, t);
    draw(&a, &mut cv, &f, t + Duration::from_millis(500));
    assert_eq!(at(&a), 0., "first what it was");
    for ms in (1200..4000).step_by(16) {
        draw(&a, &mut cv, &f, t + Duration::from_millis(ms));
    }
    assert_eq!((at(&a), a.composer.view.pours()), (1., false), "then what it is, by itself, and it rests");
    // a finger takes it back, and lets it go to the nearer side
    let mut h = Hand::new(a);
    h.a.touch_down(360, 800, 0, &h.f);
    h.a.touch_move(360, 400, 16_000);
    assert!(at(&h.a) < 0.7);
    h.a.touch_move(360, 220, 32_000);
    assert!(h.a.touch_up(40_000));
    h.look();
    assert_eq!(at(&h.a), 0.);
    h.tap(Hit::Side(true));
    assert_eq!(at(&h.a), 1.);
    h.tap(Hit::ChangeIt(7));
    assert_eq!((about(&h.a).unwrap().1.as_str(), scene(&h.a)), ("Bigger drops", Scene::Wish));
}

/// What the Mac offers is looked at first as well, when it sent a picture of it.
#[test]
fn an_offer_with_a_picture_can_be_seen_first() {
    let _look = studio();
    let (mut h, ..) = with_mac();
    let offer = json!({"t": "staged_offer", "offer_id": "tides", "kind": "app", "target_name": "tides", "title": "Tide Table", "picture": "offer-tides"});
    h.a.on_json(offer);
    h.a.composer.view.go(Page::Offer);
    h.look();
    assert!(h.there(&Hit::Install) && !h.there(&Hit::SeeOffer), "it has not come yet");
    std::fs::write(format!("{}offer-tides", h.a.shop.files.picture), crate::control::png(360, 800, &vec![200; 360 * 800 * 3])).unwrap();
    h.a.dirty = false;
    h.a.composer.view.looked = None;
    h.a.step_pages();
    assert!(h.a.dirty, "now it has");
    h.look();
    h.tap(Hit::SeeOffer);
    assert_eq!(h.cv.get(360, 600) & 0xff, 200, "that picture");
    assert!(!h.there(&Hit::Side(true)), "there is nothing from before");
    h.tap(Hit::Install);
    assert_eq!(h.a.staged_offer.as_ref().unwrap().state, "installing");
    // a name that could lead elsewhere is no name
    let odd = crate::StagedOffer::from_json(&json!({"offer_id": "a", "kind": "app", "title": "A", "picture": "../../data/agent"}), "Mac").unwrap();
    assert!(odd.picture.is_empty());
}

/// Under an answer: read out by the Mac's voice until it is touched again, copied, and pasted where one writes.
#[test]
fn an_answer_is_read_out_and_copied() {
    let _look = studio();
    let (mut h, rx, mut mac) = with_mac();
    let edge = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = edge.clone();
    h.a.sys_hook = Box::new(move |line| {
        log.lock().unwrap().push(line.to_string());
        "ok".into()
    });
    h.a.lines = vec![(true, "why?".into()), (false, "Maps was open.".into())];
    h.look();
    drain_json(&rx, &mut mac);
    h.tap(Hit::Say("Maps was open.".into()));
    assert_eq!(sent(&rx, &mut mac, "say"), vec![json!({"t": "say", "text": "Maps was open."})]);
    h.a.on_json(json!({"t": "state", "state": "speaking", "origin": "phone"}));
    h.a.speaking = true;
    h.look();
    assert!(h.a.saying.is_some() && talk::stops(&h.a).is_none(), "nothing is being answered: the field stays as it is");
    h.tap(Hit::Say("Maps was open.".into()));
    assert_eq!((sent(&rx, &mut mac, "stop").len(), h.a.saying.clone()), (1, None));
    h.a.on_json(json!({"t": "say_failed", "why": "Violet\u{2019}s voice is not downloaded on your Mac yet. Open Violet there to get it."}));
    assert!(h.a.composer.message.contains("not downloaded"));
    h.tap(Hit::Copy("Maps was open.".into()));
    assert!(edge.lock().unwrap().iter().any(|l| l.contains("Copied")), "{:?}", edge.lock().unwrap());
    assert_eq!(violet::clip::paste().as_deref(), Some("Maps was open."));
}

/// A picture waits small in the field, goes ahead of its message, and again when the Mac has only a part of it.
#[test]
fn a_picture_goes_with_its_question() {
    let _look = studio();
    let (mut h, rx, mut mac) = with_mac();
    h.a.sys_hook = Box::new(|line| if line == "front before" { "ok maps\n".into() } else { "ok".into() });
    h.tap(Hit::Plus);
    assert!(h.there(&Hit::Photo) && h.there(&Hit::Screen));
    h.tap_at(180., 200.);
    h.a.sys_hook = Box::new(|_| "error nothing before\n".into());
    h.tap(Hit::Plus);
    assert!(h.there(&Hit::Photo) && !h.there(&Hit::Screen), "nothing before, nothing to look at");
    h.tap_at(180., 200.);
    let path = std::env::temp_dir().join(format!("agent-picture-{}", std::process::id())).display().to_string();
    std::fs::write(&path, vec![7u8; 20_000]).unwrap();
    h.a.on_look(crate::look::Seen::Taken(Ok(crate::look::Held { path: path.clone(), thumb: vec![0xff00_ff00; 112 * 112], what: "a photo" })));
    h.look();
    assert!(h.there(&Hit::NoPicture) && h.a.composer.typing);
    h.write("what is this?");
    drain_json(&rx, &mut mac);
    h.tap(Hit::Go);
    let mut read = |rx: &Receiver<Vec<u8>>| {
        let (mut kinds, mut typed) = (Vec::new(), None);
        while let Ok(raw) = rx.try_recv() {
            let Some(p) = mac.open(&raw) else { continue };
            kinds.push(p[0]);
            if p[0] == 0x10 {
                let v: serde_json::Value = serde_json::from_slice(&p[1..]).unwrap();
                if v["t"] == "typed" {
                    typed = Some(v);
                }
            }
        }
        (kinds.iter().filter(|k| **k == 0x42).count(), typed)
    };
    let (pieces, typed) = read(&rx);
    let typed = typed.unwrap();
    assert_eq!(pieces, 2, "20000 bytes in two pieces");
    assert_eq!(typed["picture"].as_u64(), Some(crate::look::number(typed["message_id"].as_str().unwrap()).into()));
    assert_eq!(h.a.lines, vec![(true, "what is this?\nWith a photo.".to_string())]);
    // tried again it is not sent twice, unless the Mac asks for it
    h.a.typed_retry_at = None;
    h.a.flush_pending_send();
    assert_eq!(read(&rx).0, 0);
    h.a.on_json(json!({"t": "picture_again", "id": typed["picture"]}));
    h.a.flush_pending_send();
    assert_eq!(read(&rx).0, 0, "not at once: some may still be on their way");
    h.a.typed_retry_at = None;
    h.a.flush_pending_send();
    assert_eq!(read(&rx).0, 2);
    h.a.on_json(json!({"t": "typed_status", "conversation_id": typed["conversation_id"], "message_id": typed["message_id"], "status": "accepted"}));
    assert!(!std::path::Path::new(&path).exists(), "the Mac has it: it is not kept here");
    // one that was not allowed says so
    h.a.on_look(crate::look::Seen::Taken(Err("You did not allow a picture of it.".into())));
    assert!(h.a.composer.view.picture.is_none() && h.a.composer.message.contains("not allow"));
}

/// What the Mac does for this phone is switched here and kept there.
#[test]
fn the_macs_switches_are_there_when_it_has_them() {
    let _look = studio();
    let (mut h, rx, mut mac) = with_mac();
    h.tap(Hit::Mac);
    assert!(!h.there(&Hit::Awake(false)), "an older Mac has no such choice");
    h.a.on_json(json!({"t": "settings", "awake": true, "ask": true}));
    h.look();
    drain_json(&rx, &mut mac);
    h.tap(Hit::Awake(false));
    h.tap(Hit::Ask(false));
    assert_eq!(sent(&rx, &mut mac, "setting"), vec![json!({"t": "setting", "key": "awake", "on": false}), json!({"t": "setting", "key": "ask", "on": false})]);
    assert!(h.a.mac_settings == Some((false, false)) && h.there(&Hit::Awake(true)) && h.there(&Hit::Ask(true)));
}

/// What the Mac says of its work on an offer are its steps, each once.
#[test]
fn an_offers_steps_are_what_the_mac_said() {
    let _look = studio();
    let (mut h, ..) = with_mac();
    h.a.on_json(json!({"t": "staged_offer", "offer_id": "night", "kind": "os_full", "title": "Night"}));
    h.a.accept_staged_offer(false);
    for (pct, message) in [(5, "Fetching the source"), (20, "Building the apps"), (34, "Building the apps 34%"), (60, "Building the apps 60%"), (80, "Putting it together")] {
        h.a.on_json(json!({"t": "offer_status", "offer_id": "night", "state": "building", "pct": pct, "message": message}));
        h.a.step_pages();
    }
    assert_eq!(h.a.offer_steps.rows(h.now).map(|r| r.0.to_string()).collect::<Vec<_>>(), ["Fetching the source", "Building the apps", "Putting it together"]);
    h.a.composer.view.go(Page::Offer);
    h.look();
    h.tap(Hit::Steps(Did::Offer));
    assert_eq!(h.a.composer.view.float, Some(Float::Steps(Did::Offer)));
    h.a.on_json(json!({"t": "offer_status", "offer_id": "night", "state": "failed", "message": "No space left"}));
    h.a.step_pages();
    assert!(h.a.offer_steps.doing().is_none(), "nothing goes on any more");
}

/// A whole system goes through many states; each has its own words and only keys that do something then.
#[test]
fn every_state_of_an_offer_has_its_words_and_its_way_out() {
    let _look = studio();
    let f = Typography::load();
    for (state, pct, keys) in [
        ("ready", 0, vec![Hit::Install, Hit::NotNow]),
        ("building", 30, vec![Hit::NotNow]),
        ("approving", 0, vec![Hit::NotNow]),
        ("installing", 40, vec![Hit::NotNow]),
        ("verifying", 90, vec![Hit::NotNow]),
        ("failed", 0, vec![Hit::Install, Hit::NotNow]),
        ("restart_ready", 100, vec![Hit::Restart, Hit::Back]),
        ("trying", 100, vec![Hit::Restart]),
        ("rolled_back", 0, vec![Hit::NotNow]),
        ("went_back", 0, vec![Hit::NotNow]),
        ("unreachable", 0, vec![Hit::Settings, Hit::NotNow]),
    ] {
        let mut a = crate::test_agent();
        assert!(scenes::set(&mut a, "home"));
        a.on_json(json!({"t": "staged_offer", "offer_id": "night", "kind": "os_full", "title": "Night"}));
        {
            let o = a.staged_offer.as_mut().unwrap();
            (o.state, o.pct, o.accepted) = (state.into(), pct, state != "ready");
            o.summary = if state == "failed" { "The build ran out of space".into() } else { String::new() };
        }
        a.composer.view.go(Page::Offer);
        let mut cv = screen();
        settle(&a, &mut cv, &f, Instant::now());
        // (the head and the field are on every page)
        let foot: Vec<Hit> = a.composer.view.targets.borrow().iter().filter(|t| t.at.1 > 100. && !matches!(t.hit, Hit::Field | Hit::Plus | Hit::Pick | Hit::Level | Hit::Mic | Hit::Go | Hit::Rolls(_) | Hit::Steps(_))).map(|t| t.hit.clone()).collect();
        assert_eq!(foot, keys, "{state}");
        // all of it can be seen without scrolling
        assert!(a.composer.log.borrow().scroll.offset() <= 0., "{state} is higher than the page");
        picture(&cv, &format!("offer-{state}"));
    }
}

/// Whoever swipes back once more than there are pages opens nothing (27 December): a finger that goes clearly across a row of a list, or of the first page, presses nothing, unless it comes back.
#[test]
fn a_finger_across_a_row_opens_nothing() {
    let _look = studio();
    let (h, ..) = with_mac();
    let mut h = h;
    h.a.lines.clear();
    h.look();
    let across = |h: &mut Hand, hit: Hit, by: &[f32]| {
        let (x, y, _, high) = h.a.composer.view.target(&hit).unwrap();
        let (x, y) = (x + 100., y + high / 2.);
        h.t_us += 400_000;
        h.a.touch_down(fp::px(x), fp::px(y), h.t_us, &h.f);
        for dx in by {
            h.t_us += 16_000;
            h.a.touch_move(fp::px(x + dx), fp::px(y + 2.), h.t_us);
        }
        h.t_us += 8_000;
        if !h.a.touch_up(h.t_us) {
            h.a.tap(fp::px(x + by[by.len() - 1]), fp::px(y + 2.), &h.f);
        }
        h.look();
    };
    let there = |h: &Hand| (scene(&h.a), h.a.composer.typing);
    let first = there(&h);
    for by in [&[20., 60., 100., 130.][..], &[-15., -30., -45.]] {
        across(&mut h, Hit::Tip(1), by);
        assert_eq!(there(&h), first, "a row of the first page, by {by:?}");
    }
    across(&mut h, Hit::Tip(1), &[20., 60., 60., 20., 4.]);
    assert_ne!(there(&h), first, "it came back onto the row");
    // a list on a page of its own: to the right the page goes back, to the left nothing happens
    let (mut h, _rx, _mac) = with_mac();
    let (path, chat) = (std::env::temp_dir().join(format!("agent-pages-across-{}", std::process::id())), std::env::temp_dir().join(format!("agent-pages-across-chat-{}", std::process::id())));
    h.a.saved.pairing = Some([5; 16]);
    (h.a.chats.path, h.a.chat.path) = (Some(path.display().to_string()), Some(chat.display().to_string()));
    h.write("Make the drops bigger");
    h.tap(Hit::Go);
    let chat = Hit::Chat(h.a.chat.conversation.clone());
    h.a.on_json(json!({"t": "state", "conversation_id": h.a.chat.conversation.clone(), "state": "listening"}));
    h.look();
    h.tap(Hit::Chats);
    across(&mut h, chat.clone(), &[-15., -30., -45.]);
    assert_eq!(scene(&h.a), Scene::Chats);
    // (a chat's row went with the finger, slip.rs: brought back it is where it was, and that was no tap)
    across(&mut h, chat.clone(), &[-15., -40., -40., -10., 0.]);
    assert_eq!(scene(&h.a), Scene::Chats);
    h.now += Duration::from_secs(1);
    h.a.step_pages_at(h.now);
    h.look();
    across(&mut h, chat, &[1., 2.]);
    assert_ne!(scene(&h.a), Scene::Chats, "and a tap still opens it");
}

/// The list of chats is what this phone kept, and an old one goes on as a new one that knows what was said.
#[test]
fn chats_are_kept_found_and_taken_up_again() {
    let _look = studio();
    let (mut h, rx, mut mac) = with_mac();
    let (path, chat) = (std::env::temp_dir().join(format!("agent-pages-chats-{}", std::process::id())), std::env::temp_dir().join(format!("agent-pages-chat-{}", std::process::id())));
    h.a.saved.pairing = Some([5; 16]);
    h.a.chats.path = Some(path.display().to_string());
    h.a.chat.path = Some(chat.display().to_string());
    h.write("Make the drops bigger");
    h.tap(Hit::Go);
    let first = sent(&rx, &mut mac, "typed")[0].clone();
    let old = h.a.chat.conversation.clone();
    h.a.on_json(json!({"t": "typed_status", "conversation_id": old, "message_id": first["message_id"], "status": "accepted"}));
    h.a.on_json(json!({"t": "transcript", "conversation_id": old, "message_id": first["message_id"], "who": "agent", "text": "They are twice as large.", "final": true}));
    h.a.on_json(json!({"t": "state", "conversation_id": old, "state": "listening"}));
    h.look();
    h.tap(Hit::Chats);
    assert!(h.there(&Hit::Chat(old.clone())), "the one that goes on is in the list too");
    h.tap(Hit::New);
    assert!(h.a.lines.is_empty() && scene(&h.a) == Scene::Talk && h.a.chat.conversation != old);
    h.write("why is my battery low?");
    h.tap(Hit::Go);
    // a restart later they are still there
    let pairing = h.a.saved.screenshot_pairing().unwrap();
    assert_eq!(crate::chats::Chats::load(&path.display().to_string(), &pairing).list.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), ["Make the drops bigger"]);
    h.tap(Hit::Chats);
    h.tap(Hit::Search);
    for key in "twice".chars() {
        h.a.page_key(Key::Char(key));
    }
    h.look();
    let now = h.a.chat.conversation.clone();
    assert!(h.there(&Hit::Chat(old.clone())) && !h.there(&Hit::Chat(now.clone())), "found by a word it said");
    h.a.page_key(Key::Go);
    h.look();
    h.tap(Hit::Chat(old.clone()));
    assert_eq!(scene(&h.a), Scene::Old(old.clone()));
    drain_json(&rx, &mut mac);
    h.write("and slower");
    h.tap(Hit::Go);
    // the Mac cannot open it again: it gets a new one, and what was said
    assert!(h.a.chat.conversation != old && h.a.chat.conversation != now);
    let scope = h.a.chat.conversation.clone();
    assert_eq!(sent(&rx, &mut mac, "new_conversation")[0]["conversation_id"], scope.as_str());
    h.a.on_json(json!({"t": "conversation_status", "conversation_id": scope, "status": "accepted"}));
    let told = sent(&rx, &mut mac, "typed")[0]["text"].as_str().unwrap().to_string();
    assert!(told.contains("I: Make the drops bigger\nYou: They are twice as large.") && told.ends_with("Now: and slower"), "{told}");
    // on the phone it is the same chat, with only the new words in it
    assert_eq!(h.a.lines, vec![(true, "Make the drops bigger".into()), (false, "They are twice as large.".into()), (true, "and slower".into())]);
    assert_eq!((h.a.chat.title(&h.a.lines).as_str(), h.a.chats.list.len(), h.a.chats.list[0].title.as_str()), ("Make the drops bigger", 1, "Why is my battery low?"));
    for p in [path, chat] {
        let _ = std::fs::remove_file(p);
    }
}

#[test]
fn asking_again_puts_the_new_answer_in_the_place_of_the_old_one() {
    let _look = studio();
    let (mut h, rx, mut mac) = with_mac();
    h.a.lines = vec![(true, "a story".into()), (false, "Once.".into())];
    h.look();
    h.tap(Hit::Again);
    assert_eq!((h.a.lines.clone(), sent(&rx, &mut mac, "typed")[0]["text"].as_str()), (vec![(true, "a story".to_string())], Some("a story")));
}

/// Talking stays on the page: the microphone goes off and on, and one white key leads to the chat; while there is something to stop
/// it stops that, and only then.
#[test]
fn talking_has_a_microphone_and_one_white_key_that_ends_or_stops() {
    let _look = studio();
    let (mut h, rx, mut mac) = with_mac();
    h.tap(Hit::Go);
    assert!(h.a.home_session && !h.a.muted && h.there(&Hit::Mute) && h.there(&Hit::End));
    assert!(!h.there(&Hit::Chats) && !h.there(&Hit::Field) && !h.there(&Hit::Stop), "nothing else is there");
    h.tap(Hit::Mute);
    assert!(h.a.muted && h.a.home_session, "muted is not ended");
    h.tap(Hit::Mute);
    assert!(!h.a.muted);
    // what one says stands there as it is understood; there is nothing to stop yet
    h.a.on_json(json!({"t": "transcript", "who": "user", "text": "Make the drops", "final": false}));
    h.look();
    assert!(h.a.hearing == "Make the drops" && !h.there(&Hit::Stop));
    h.a.on_json(json!({"t": "transcript", "who": "user", "text": "Make the drops bigger", "final": true}));
    assert!(h.a.hearing.is_empty() && h.a.lines == [(true, "Make the drops bigger".to_string())]);
    // she thinks: the same key ends the answer, and then the talk again, which goes on
    let place = |h: &Hand, hit: Hit| h.a.composer.view.target(&hit);
    let white = place(&h, Hit::End);
    assert!(white.is_some_and(|w| w.2 >= 44. && w.3 >= 44.) && place(&h, Hit::Mute).is_some_and(|m| m.2 >= 44. && m.3 >= 44.));
    h.a.on_json(json!({"t": "state", "state": "thinking"}));
    h.look();
    drain_json(&rx, &mut mac);
    assert_eq!((place(&h, Hit::Stop), place(&h, Hit::End)), (white, None), "one key, in one place");
    h.tap(Hit::Stop);
    assert_eq!(sent(&rx, &mut mac, "stop").len(), 1);
    assert!(h.a.home_session && !h.a.muted);
    assert_eq!((place(&h, Hit::Stop), place(&h, Hit::End)), (None, white));
    // End leads to the chat, with no keyboard, and says so to the Mac
    h.tap(Hit::End);
    assert!(!h.a.home_session && !h.a.composer.typing && h.there(&Hit::Field) && h.there(&Hit::Chats));
    assert!(sent(&rx, &mut mac, "mic").iter().any(|m| m["end"] == true));
    assert_eq!(h.a.lines.len(), 1, "what was said stands there");
}

#[test]
fn a_timer_that_is_said_is_the_phones_too() {
    let _look = studio();
    let (mut h, rx, mut mac) = with_mac();
    h.a.sys_hook = Box::new(|_| "ok".into());
    h.a.on_json(json!({"t": "transcript", "who": "user", "text": "Set a timer for five minutes.", "final": true}));
    assert_eq!(h.a.lines, vec![(true, "Set a timer for five minutes.".into()), (false, "Timer, 5 minutes.".into())]);
    assert_eq!(sent(&rx, &mut mac, "stop").len(), 1, "the Mac need not answer");
}

#[test]
fn who_answers_changes_only_after_a_question() {
    let _look = studio();
    let (mut h, rx, mut mac) = with_mac();
    h.a.on_json(json!({"t": "chat_models", "sequence": 1, "revision": "r1", "selected": "local", "options": [
        {"id": "local", "available": true}, {"id": "codex", "available": true}, {"id": "bro", "available": false, "reason": "Sign in on your Mac"}]}));
    h.look();
    h.tap(Hit::Mac);
    h.tap(Hit::Who);
    let one = |who: &str| crate::models::Choice { who: who.into(), ..Default::default() };
    assert!(!h.there(&Hit::Choose(one("bro"))), "one that is not set up cannot be chosen");
    h.tap(Hit::Choose(one("codex")));
    assert_eq!(h.a.composer.view.float, Some(Float::Use(one("codex"))));
    drain_json(&rx, &mut mac);
    h.tap(Hit::No);
    assert!(drain_json(&rx, &mut mac).is_empty() && h.a.models.now() == Some(one("local")));
    h.tap(Hit::Choose(one("codex")));
    h.tap(Hit::Yes);
    let asked = sent(&rx, &mut mac, "select_chat_model");
    assert_eq!((asked.len(), asked[0]["id"].as_str().or(asked[0]["model"].as_str())), (1, Some("codex")));
    // (an older Mac knows nothing of models: it is asked as it always was)
    assert!(asked[0].get("model").is_none() && asked[0].get("level").is_none());
    assert!(h.a.models.pending() && h.a.models.name() == "ChatGPT", "it stands there from the touch on");
}

/// Another Mac: the one this phone has is kept until the other one has answered.
#[test]
fn another_macs_code_can_be_asked_for_without_losing_this_one() {
    let _look = studio();
    let (h, ..) = with_mac();
    let mut h = h;
    let mine = h.a.saved.peer;
    h.tap(Hit::Mac);
    h.a.composer.view.go(Page::Show);
    h.a.composer.view.go_back();
    h.look();
    h.a.chosen(Hit::Show);
    assert!(h.a.rejoin && h.a.saved.peer == mine && h.a.secret.is_some(), "it shows a code of its own");
    assert_eq!(scene(&h.a), Scene::Show);
    h.look();
    h.tap(Hit::Back);
    assert!(!h.a.rejoin && h.a.saved.peer == mine && h.a.secret.is_none(), "back with the Mac it has");
    assert_eq!(scene(&h.a), Scene::Mac);
    h.tap(Hit::Unpair);
    assert!(h.a.paired() && h.a.composer.view.float == Some(Float::Unpair), "that is asked first");
    h.tap(Hit::No);
    assert!(h.a.paired() && h.a.composer.view.float.is_none());
}

/// The Mac's half of pairing with a code the phone shows (companion/mac/VioletAgent/PhoneLink.swift `pair`, `onHello`): it
/// has only what it read, joins the room of that secret, and answers the phone's offer with a proof that it read it.
fn mac_reads(url: &str, offer: &[u8], me: &crate::secure::Identity) -> Vec<u8> {
    use crate::secure;
    let field = |k: &str| url.split(['?', '&']).find_map(|f| f.strip_prefix(k)).unwrap().to_string();
    let secret: [u8; 32] = secure::parse_invitation(&format!("{url}&o=m")).expect("the Mac's reader takes it").secret;
    assert_eq!(field("n="), "Violet");
    let room = secure::pairing_room(&secret);
    let phone = secure::parse_hello(offer, &room).expect("the phone's offer is for the room of that secret");
    assert_eq!((phone.mode, secure::b64url(&phone.ed)), (secure::PAIRING, field("k=")), "and from the phone the code names");
    secure::answer(me, secure::MAC, secure::PAIRING, &room, Some(&secret), &phone.x).message
}

/// "Show a code to your Mac", walked to its end: on a phone that has no Mac, and on one that has one and gets another.
#[test]
fn a_mac_that_reads_the_phones_code_is_paired() {
    let _look = studio();
    for had_one in [false, true] {
        let (mut a, ..) = connected_agent();
        // (nothing goes out of a test)
        a.relay = "http://127.0.0.1:9".into();
        a.focused = true;
        if !had_one {
            a.saved.peer = None;
            a.session = None;
            a.connect();
        }
        let (was, old_secret) = (a.saved.peer, a.secret);
        a.chosen(Hit::Show);
        assert_eq!(a.saved.peer, was, "the Mac it has is kept for now");
        if had_one {
            assert!(a.secret.is_some() && a.secret != old_secret, "a secret of its own");
        }
        let url = a.pairing_url();
        // the relay is reached, and the Mac came into the room
        let (tx, rx) = std::sync::mpsc::channel();
        a.link = Some(crate::link::Outbox::from_sender(tx));
        a.on_net(crate::link::Net::Connected);
        a.on_net(crate::link::Net::PeerUp);
        let offer = rx.try_recv().expect("the phone leads");
        let other = crate::secure::Identity::from_seed([77; 32]);
        a.on_net(crate::link::Net::Message(mac_reads(&url, &offer, &other)));
        assert_eq!(a.saved.peer, Some(other.public()), "had one: {had_one}");
        assert!(!a.rejoin && a.secret.is_none() && scene(&a) == Scene::Paired);
    }
}

#[test]
fn a_page_goes_back_with_the_finger() {
    let _look = studio();
    let (mut h, ..) = with_mac();
    h.tap(Hit::Chats);
    // a little way and back again: it stays
    h.swipe((8., 400.), &[14., 40., 60., 50., 30., 12.], 30);
    assert_eq!(scene(&h.a), Scene::Chats);
    h.swipe((8., 400.), &[14., 60., 130., 210., 290.], 16);
    assert_eq!(scene(&h.a), Scene::Talk);
    // on the first page there is nowhere to go back to
    h.a.touch_down(8, 800, 0, &h.f);
    assert!(h.a.composer.view.pull.is_none());
    h.a.touch_up(1);
}

#[test]
fn the_keyboard_writes_and_what_is_beside_it_puts_it_away() {
    let _look = studio();
    let (mut h, ..) = with_mac();
    h.tap(Hit::Field);
    assert!(h.a.composer.typing);
    // the keyboard's tray begins 12 under the field
    let (_, y, _, high) = h.a.composer.view.target(&Hit::Field).unwrap();
    assert!((compose::keys_from() - (y + high) - 12.).abs() < 0.6, "{y} {high}");
    for (x, y) in [(24., 571.), (60., 571.)] {
        h.tap_at(x, y);
    }
    assert_eq!(h.a.composer.draft.to_lowercase(), "qw");
    h.tap_at(180., 340.);
    assert!(!h.a.composer.typing && h.a.composer.draft.len() == 2, "what was written stays");
}

/// (26 December, the owner: "I wanted this to be universally in place".) A page is swiped back from anywhere on it: what the finger came down on is let go of. A finger
/// that goes up or down scrolls, one on the keyboard writes, and under a menu nothing leaves.
#[test]
fn a_page_is_swiped_back_from_anywhere_on_it() {
    let _look = studio();
    let (a, ..) = shown("chats", &Typography::load());
    let mut h = Hand::new(a);
    h.look();
    let far = [4., 12., 30., 70., 130., 210.];
    for from in [(180., 300.), (300., 170.), (40., 60.)] {
        h.a.chosen(Hit::Chats);
        h.look();
        h.swipe(from, &far, 12);
        assert_eq!(scene(&h.a), Scene::Talk, "from {from:?}");
        assert!(h.a.composer.view.done.iter().all(|d| *d == Hit::Chats), "nothing it came down on is done: {:?}", h.a.composer.view.done);
        assert!(!moves(&h.a) && !h.a.composer.view.two.borrow().as_ref().unwrap().drawn);
    }
    // a finger that goes a little across as it scrolls, scrolls
    h.a.chosen(Hit::Chats);
    h.look();
    h.slip((180., 400.), -60., 12);
    h.look();
    assert_eq!(scene(&h.a), Scene::Chats);
    // on the keyboard it writes
    h.tap(Hit::Search);
    h.a.touch_down(fp::px(120.), fp::px(650.), 1, &h.f);
    for (n, dx) in far.iter().enumerate() {
        h.a.touch_move(fp::px(120. + dx), fp::px(650.), 12_000 * (n as u64 + 2));
    }
    h.a.touch_up(200_000);
    h.look();
    assert_eq!(scene(&h.a), Scene::Chats);
}

/// The agent on a page, as its loop runs it (violet::faceplate::swiped).
pub(super) struct Runs(pub Hand);
impl fp::swiped::Page for Runs {
    fn touch(&mut self, kind: u16, x: i32, y: i32, t_us: u64, _: Instant) {
        let h = &mut self.0;
        match kind {
            violet::device::TOUCH_DOWN => h.a.touch_down(x, y, t_us, &h.f),
            violet::device::TOUCH_MOVE => h.a.touch_move(x, y, t_us),
            _ => assert!(h.a.touch_up(t_us), "a swipe presses nothing"),
        }
    }
    fn picture(&mut self, now: Instant) -> Option<f32> {
        let h = &mut self.0;
        h.a.step_pages_at(now);
        h.a.dirty = false;
        draw(&h.a, &mut h.cv, &h.f, now);
        let v = &h.a.composer.view;
        v.pulled().then(|| v.pull.as_ref().unwrap().seen(now))
    }
    fn wants(&self) -> bool {
        self.0.a.dirty || moves(&self.0.a)
    }
    fn glass(&self) -> &Canvas {
        &self.0.cv
    }
    fn whole(&mut self) -> Canvas {
        let mut c = screen();
        draw(&self.0.a, &mut c, &self.0.f, violet::frame::time());
        c
    }
    /// (the dust of the ring goes on, and what grows while she builds)
    fn lives(&self) -> usize {
        30_000
    }
}

/// 27 December: a page goes with the finger as even as the pictures come, rests where it rests and is drawn no more meanwhile, goes on as it went when it is let go, is gone
/// soon, and nothing of it is seen after that. (SWIPES=DIR: as pictures.)
#[test]
fn a_page_goes_with_the_finger_as_even_as_the_pictures_come() {
    let _look = studio();
    for (name, x) in [("chats", 180.), ("work", 6.), ("apps", 200.), ("new", 180.)] {
        let page = || Runs(Hand::new(shown(name, &Typography::load()).0));
        fp::swiped::goes_back(page, &format!("agent-{name}"), x, 300.);
        fp::swiped::comes_back(page, &format!("agent-{name}-stays"), x, 300.);
    }
}

/// The step that asks for something is swiped back as well, its keyboard and its words with it: what comes out from under it is the page as it will stand, dot for dot.
#[test]
fn a_step_leaves_with_its_keyboard_and_its_words() {
    let _look = studio();
    let (mut h, ..) = with_mac();
    h.a.lines.clear();
    h.look();
    h.tap(Hit::Tip(1));
    h.a.composer.draft = "A list".into();
    h.look();
    h.a.touch_down(fp::px(200.), fp::px(200.), 1, &h.f);
    let mut t = 1;
    for dx in [4., 10., 24., 60., 120.] {
        t += 14_000;
        h.a.touch_move(fp::px(200. + dx), fp::px(200.), t);
        h.now += Duration::from_millis(14);
        draw(&h.a, &mut h.cv, &h.f, h.now);
        if dx > 14. {
            assert!(h.a.composer.view.pulled(), "it goes at {dx}");
        }
    }
    picture(&h.cv, "swipe-step");
    assert!(h.a.composer.typing && h.a.composer.draft == "A list", "as long as it is not gone nothing is lost");
    h.a.touch_up(t + 1000);
    let mut frames = 0;
    let mut last = screen();
    while h.a.composer.view.pulled() {
        last.copy_rows(&h.cv, 0, 1600);
        h.now += Duration::from_millis(16);
        draw(&h.a, &mut h.cv, &h.f, h.now);
        h.a.step_pages_at(h.now);
        frames += 1;
        assert!(frames < 30, "it is over the edge soon");
    }
    assert_eq!((scene(&h.a), h.a.composer.draft.as_str(), h.a.composer.typing), (Scene::Talk, "", false));
    // (the last picture of the swipe, and the page: the ring's dust goes on, everything else stands)
    let gone = h.cv.px.to_vec();
    h.now += Duration::from_millis(16);
    draw(&h.a, &mut h.cv, &h.f, h.now);
    let off = gone.iter().zip(&h.cv.px).enumerate().filter(|(i, (p, w))| (i / 720 > 760) && (*p & 0xff).abs_diff(*w & 0xff) > 24).count();
    assert!(off < 40, "{off} pixels are other ones when it has left");
    assert!(!moves(&h.a), "nothing is on its way any more");
}

/// What the two pages of a swipe cost to draw: `cargo test --release -p agent -- --ignored what_both_pages_of_a_swipe_cost --nocapture`
#[test]
#[ignore]
fn what_both_pages_of_a_swipe_cost() {
    let _look = studio();
    let f = Typography::load();
    for name in ["chats", "apps", "new", "mac", "work", "photo", "who"] {
        let (mut a, _, now) = shown(name, &f);
        a.pull_down(180., 400., 1);
        let v = &a.composer.view;
        let Some(pull) = v.pull.as_ref() else { println!("{name}: nowhere to go back to"); continue };
        let t = Instant::now();
        (0..10).for_each(|_| pull::Two::new().draw(&a, &f, &pull.under, false, now));
        let both = t.elapsed().as_secs_f64() * 100.;
        let one = |scene: &Scene, other: Option<(bool, bool)>| {
            let mut c = screen();
            let t = Instant::now();
            (0..10).for_each(|_| v.apart(&a, other, || page(&mut Pen::new(&mut c, &f, v, now, true), &a, scene)));
            t.elapsed().as_secs_f64() * 100.
        };
        println!("{name:>6}: both {both:.2} ms, their canvases with them; the page {:.2}, the one under it {:.2}", one(&scene(&a), None), one(&pull.under, Some((false, false))));
    }
}

/// What the first opening of each step costs, frame by frame, for a look at it (`--nocapture`). A thread begins with nothing worked out, as the phone does.
#[test]
fn what_a_first_opening_costs() {
    for (name, hit) in [("Mod an app", Hit::Tip(0)), ("Make a new app", Hit::Tip(1)), ("the list of the models", Hit::Pick)] {
        let cost = |ahead: bool| {
            let hit = hit.clone();
            std::thread::spawn(move || {
                let _look = studio();
                let (mut h, ..) = with_mac();
                h.a.on_json(says_models(1, "codex", ("gpt-6.2-sol", "medium"), None));
                h.a.home_apps = std::env::temp_dir().join("agent-first-home").to_string_lossy().into();
                std::fs::write(&h.a.home_apps, "music\tMusic\nnotes\tNotes\nrecorder\tRecorder\ncalculator\tCalculator\ncompass\tCompass\nmaps\tMaps\nchess\tChess\nmeld\tMeld\nhealth\tHealth\nbitchat\tbitchat\narcade\tArcade\nstore\tStore\nsettings\tSettings\nmyviolet\tMy Violet\npixels\tIcons\nmissions\tMissions\nladybird\tLadybird\ncommunity\tCommunity\n").unwrap();
                h.a.sys_hook = Box::new(|l| match l {
                    "installed" => "tides\t9000\tTide Table\nsunslip\t100\tSunslip\nwest\t100\tDead West\nscore\t100\tScore\n".into(),
                    "get-prefix fp.mine." => "fp.mine.tides=weather\nfp.mine.sunslip=orbit\nfp.mine.west=moon\nfp.mine.score=scorekeeper\n".into(),
                    _ => "ok".into(),
                });
                h.look();
                h.a.dirty = false;
                let mut pieces = Vec::new();
                loop {
                    let t = Instant::now();
                    if !ahead || !h.a.ready_ahead(&h.f) {
                        break;
                    }
                    pieces.push(t.elapsed());
                }
                if ahead {
                    println!("{} pieces ahead, the longest {:?}: {pieces:?}", pieces.len(), pieces.iter().max().unwrap());
                }
                let mut all = Vec::new();
                let t = Instant::now();
                h.a.chosen(hit);
                let chosen = t.elapsed();
                for _ in 0..30 {
                    h.now += Duration::from_millis(16);
                    let t = Instant::now();
                    draw(&h.a, &mut h.cv, &h.f, h.now);
                    all.push(t.elapsed());
                }
                (chosen, all)
            }).join().unwrap()
        };
        for ahead in [false, true] {
            let (chosen, all) = cost(ahead);
            println!("{name}, {}: the touch {chosen:?}; the first frames {:?}; the longest after them {:?}", if ahead { "worked out ahead" } else { "cold" }, &all[..4], all[4..].iter().max().unwrap());
        }
    }
}

/// (26 December, on the phone: the first opening of "Mod an app" had a frame of 65 ms.) What the next steps need is worked out ahead, a piece a pass, and nothing of the page
/// that is seen changes by it: not a dot, nor what can be touched, nor what is on its way. It waits while something moves, and looks at the apps again when one came.
#[test]
fn the_next_steps_are_worked_out_ahead_and_nobody_sees_it() {
    let _look = studio();
    for talks in [false, true] {
        let (mut h, ..) = with_mac();
        let asked = std::sync::Arc::new(std::sync::Mutex::new(0));
        let log = asked.clone();
        h.a.sys_hook = Box::new(move |l| {
            *log.lock().unwrap() += usize::from(l == "installed");
            if l == "installed" { "tides\t9000\tTide Table\n".into() } else { "ok".into() }
        });
        if talks {
            h.a.lines = vec![(true, "Why is my battery low?".into()), (false, "Maps was open for two hours.".into())];
        }
        h.a.composer.draft = "Half a tho".into();
        h.look();
        h.a.dirty = false;
        let hits = |h: &Hand| h.a.composer.view.targets.borrow().iter().map(|t| format!("{:?} {:?}", t.hit, t.at)).collect::<Vec<_>>();
        let (seen, keys) = (h.cv.px.to_vec(), hits(&h));
        let mut pieces = 0;
        while h.a.ready_ahead(&h.f) {
            pieces += 1;
            assert!(!moves(&h.a) && hits(&h) == keys && h.a.composer.view.about.is_none(), "piece {pieces}");
            assert!(pieces < 60);
        }
        assert!(pieces > 20 && *asked.lock().unwrap() == 1);
        // (drawn again at the same moment it is the same picture, but for the ring's dust)
        draw(&h.a, &mut h.cv, &h.f, h.now);
        let ring = h.a.composer.view.glow.borrow().was.unwrap().1;
        let off = seen.iter().zip(&h.cv.px).enumerate().filter(|(i, (a, b))| a != b && ((i % 720) as f32 / 2. - ring.0).hypot((i / 720) as f32 / 2. - ring.1) > ring.2 * 0.8).count();
        assert_eq!(off, 0);
        // nothing is asked again as one goes there; when an app comes it is
        h.tap(Hit::Plus);
        h.a.dirty = false;
        assert!(!h.a.ready_ahead(&h.f), "a menu is open");
        h.tap(Hit::Change);
        assert_eq!((scene(&h.a), *asked.lock().unwrap(), h.a.composer.view.apps.len()), (Scene::Apps, 1, 1));
        h.a.app_arrived("tides", "Tide Table");
        assert_eq!(*asked.lock().unwrap(), 2);
    }
}

/// What a frame costs here, for a look at it (`--nocapture`): a phone is some fifteen times slower.
#[test]
fn what_a_frame_costs() {
    let _look = studio();
    let f = Typography::load();
    {
        let (mut a, mut cv, now) = shown("done", &f);
        a.composer.view.pour.set(show::Pour::new());
        a.composer.view.poured.set(false);
        let t = Instant::now();
        for n in 0..60 {
            draw(&a, &mut cv, &f, now + Duration::from_millis(1100 + 16 * n));
        }
        println!("pouring: {:?} a picture", t.elapsed() / 60);
        a.composer.view.left.clear();
    }
    {
        let mut h = with_apps("talk");
        h.a.chosen(Hit::Pick);
        let t = Instant::now();
        film(&mut h, "costs", |_, _, _| {});
        println!("the list of the models as it opens: {:?} for all of it", t.elapsed() / 30);
    }
    println!("a chat's row under a finger: {:?} a picture", slip::tests::costs());
    // words that come: a short answer, a long one, and what is dictated, each frame as the main loop draws it
    for (what, words) in [("an answer of 60 words", 60), ("an answer of 600 words", 600)] {
        let (mut h, ..) = with_mac();
        h.a.say_line(true, "Tell me".into());
        h.look();
        let text = (0..words).map(|n| if n % 40 == 39 { "end.\n\n" } else { "word " }).collect::<String>();
        h.a.on_json(json!({"t": "transcript", "who": "agent", "text": text, "final": false}));
        let (mut part, mut whole) = (Vec::new(), Vec::new());
        for _ in 0..(words * 2).min(700) {
            h.now += Duration::from_millis(16);
            let t = Instant::now();
            let drawn = !std::mem::take(&mut h.a.dirty) && motion(&h.a, h.now) == Motion::Parts && parts(&h.a, &mut h.cv, &h.f, h.now).is_some();
            if !drawn {
                draw(&h.a, &mut h.cv, &h.f, h.now);
            }
            if drawn { part.push(t.elapsed()) } else { whole.push(t.elapsed()) }
        }
        let mean = |v: &[Duration]| v.iter().sum::<Duration>() / v.len().max(1) as u32;
        let last = |v: &[Duration]| mean(&v[v.len().saturating_sub(60)..]);
        println!("{what}: {} frames of what moves, {:?} each (the last ones {:?}); {} whole, {:?} each", part.len(), mean(&part), last(&part), whole.len(), mean(&whole));
    }
    for name in ["home", "talk", "build", "work", "voice", "speak", "first", "dictate", "apps", "change", "new", "long-talk", "long-talk-up", "chats-down", "apps-down"] {
        let (a, mut cv, now) = shown(name, &f);
        let t = Instant::now();
        for n in 1..=20 {
            if parts(&a, &mut cv, &f, now + Duration::from_millis(16 * n)).is_none() {
                draw(&a, &mut cv, &f, now + Duration::from_millis(16 * n));
            }
        }
        let part = t.elapsed() / 20;
        let t = Instant::now();
        for n in 21..=30 {
            draw(&a, &mut cv, &f, now + Duration::from_millis(16 * n));
        }
        println!("{name}: {part:?} for what moves, {:?} for all of it", t.elapsed() / 10);
    }
}

/// Frame after frame until the page stands; `look` sees each of them. With AGENT_SCREEN_OUT every fourth is a picture.
fn film(h: &mut Hand, name: &str, mut look: impl FnMut(&Agent, &Canvas, usize)) {
    for n in 0..80 {
        h.now += Duration::from_millis(16);
        draw(&h.a, &mut h.cv, &h.f, h.now);
        look(&h.a, &h.cv, n);
        if n % 4 == 0 {
            picture(&h.cv, &format!("film-{name}-{:02}", n / 4));
        }
        if !moves(&h.a) {
            return;
        }
    }
    panic!("{name} never comes to rest");
}
/// What the step asks about: what that is opened by, and its title.
pub(super) fn about(a: &Agent) -> Option<(String, String)> {
    a.composer.view.about.as_ref().map(|a| (a.name.clone(), a.title.clone()))
}
/// A phone on which two applications were installed.
pub(super) fn with_apps(scene: &str) -> Hand {
    let (a, ..) = shown(scene, &Typography::load());
    let mut h = Hand::new(a);
    h.a.sys_hook = Box::new(|l| if l == "installed" { "tides\t9000\tTide Table\ntea\t100\tTea timer\n".into() } else { "ok".into() });
    h.look();
    h
}

/// (25 Dec, on the phone: the plus menu closed with a black box and a jump.) A menu is one box on its way between its key and
/// its place: in every frame of its coming and its going there is no black in it, and it never jumps.
#[test]
fn a_menu_goes_back_into_its_key_with_no_black_box_and_no_jump() {
    let _look = studio();
    for (scene_, open, name) in [("plan", Hit::Plus, "plus"), ("talk", Hit::Pick, "model"), ("type", Hit::Plus, "typing")] {
        let mut h = with_apps(scene_);
        let key = h.a.composer.view.target(&open).unwrap();
        let mut last: Option<Box4> = None;
        let mut nearly: Vec<usize> = Vec::new();
        let mut watch = |what: &str, a: &Agent, cv: &Canvas, n: usize| {
            let Some(at) = a.composer.view.grew.take() else { return };
            // everything in it but its round corners: its own colour, or lighter where something is written
            let (x, y, w, h) = at;
            let round = (h / 2.).min(w / 2.).min(40.);
            if what == "closes" && a.composer.view.menu_in.get().value() < 0.05 {
                nearly.push((fp::px(y)..fp::px(y + h)).flat_map(|py| (fp::px(x)..fp::px(x + w)).map(move |px| (px, py))).filter(|&(px, py)| cv.get(px, py) & 0xff > 0xa0).count());
            }
            for py in fp::px(y + 1.)..fp::px(y + h - 1.) {
                let edge = if (y + round..y + h - round).contains(&(py as f32 / 2.)) { 1. } else { round };
                for px in fp::px(x + edge)..fp::px(x + w - edge) {
                    let c = cv.get(px, py) & 0xff;
                    // (the field's own colour while it is still the key)
                    assert!(c >= BOX & 0xff || open == Hit::Pick, "{name} {what}, frame {n}: {c:x} at {px}, {py} in the box {at:?}");
                }
            }
            if let Some(was) = last {
                let far = [at.0 - was.0, at.1 - was.1, at.2 - was.2, at.3 - was.3].into_iter().fold(0f32, |a, b| a.max(b.abs()));
                // (it goes faster than it comes)
                assert!(far < if what == "closes" { 96. } else { 60. }, "{name} {what}, frame {n}: from {was:?} to {at:?}");
            }
            last = Some(at);
        };
        h.a.chosen(open.clone());
        film(&mut h, &format!("{name}-1-opens"), |a, cv, n| watch("opens", a, cv, n));
        h.a.chosen(Hit::Beside);
        film(&mut h, &format!("{name}-3-closes"), |a, cv, n| watch("closes", a, cv, n));
        // (its last box is the key itself, give or take what a hundredth of the way is, and the key's sign is in it again)
        let end = last.unwrap();
        for n in nearly {
            assert!(n > 40, "{name}: the key says nothing while the box goes back into it: {n} bright pixels");
        }
        assert!(end.3 < 60. && (end.0 - key.0).abs() < 14. && (end.1 - key.1).abs() < 14., "{name}: it ends at {end:?}, the key is at {key:?}");
        assert!(h.there(&open) && h.there(&Hit::Field) && !h.a.composer.view.over(), "{name}: closed, its key is there again");
    }
}

/// (28 December, the owner: "the grey pills, the black edge around the container pill, I don't like that".) As the list comes out of its key and goes back into it, nothing black lies round the key: what is beside it
/// in the field is the field, a little darker.
#[test]
fn no_black_edge_lies_round_the_key_the_list_comes_out_of() {
    let _look = studio();
    for typing in [false, true] {
        let (mut h, ..) = with_mac();
        h.a.on_json(says_models(1, "codex", ("gpt-6.2-sol", "medium"), None));
        h.a.composer.typing = typing;
        h.look();
        // (as a finger does it: what came out of which key is known then)
        let (x, y, w, high) = h.a.composer.view.target(&Hit::Pick).unwrap();
        h.t_us += 400_000;
        let at = (fp::px(x + w / 2.), fp::px(y + high / 2.));
        h.a.touch_down(at.0, at.1, h.t_us, &h.f);
        h.t_us += 60_000;
        h.a.touch_up(h.t_us);
        let r = fp::bounds(x - 2., y - 2., w + 4., high + 2.);
        let look = |a: &Agent, cv: &Canvas, n: usize| {
            let least = (r.y0..r.y1).flat_map(|y| (r.x0..r.x1).map(move |x| (x, y))).map(|(x, y)| cv.get(x, y) & 0xff).min().unwrap();
            assert!(least >= 0x0b, "typing {typing}, {:?}, frame {n}: {least:x} beside the key", a.composer.view.menu);
        };
        film(&mut h, if typing { "rim-typing" } else { "rim" }, look);
        h.now = h.now.max(Instant::now());
        h.a.chosen(Hit::Beside);
        film(&mut h, if typing { "rim-back-typing" } else { "rim-back" }, look);
    }
}

/// What the key of the field says now: who answers, and how hard that thinks, if it can be chosen.
pub(super) fn keys_say(a: &Agent) -> (String, Option<String>) {
    let named = a.composer.view.named.borrow();
    let face = named.is().0;
    (face.name.clone(), Some(face.level.clone()).filter(|l| !l.is_empty()))
}

/// ChatGPT's models with the one that answers, as the Mac says it of itself or to the request `id`; and who answers, if not they.
pub(super) fn says_models(n: u64, who: &str, (model, level): (&str, &str), id: Option<&str>) -> serde_json::Value {
    let mut v = json!({"t": "chat_models", "sequence": n, "revision": format!("r{n}"), "selected": who, "options": [
        {"id": "local", "available": true}, {"id": "codex", "available": true, "models": scenes::models(), "model": model, "level": level}, {"id": "bro", "available": false, "reason": "Set up on your Mac"}]});
    if let Some(id) = id {
        v["request_id"] = id.into();
    }
    v
}
/// A box on its way: each of its edges goes one way only, and it is where it goes within `frames` of them, give or take three points.
fn goes_one_way(boxes: &[Box4], to: Box4, frames: usize) {
    let edges = |b: &Box4| [b.0, b.1, b.0 + b.2, b.1 + b.3];
    let (first, last) = (edges(&boxes[0]), edges(&to));
    for (side, name) in ["left", "top", "right", "bottom"].iter().enumerate() {
        let way: Vec<f32> = boxes.iter().map(|b| edges(b)[side]).collect();
        let on = (last[side] - first[side]).signum();
        assert!(way.windows(2).all(|w| (w[1] - w[0]) * on >= -0.02), "its {name} edge turns back: {way:?}");
        assert!((way[frames.min(way.len() - 1)] - last[side]).abs() <= 3., "its {name} edge is late for {}: {way:?}", last[side]);
    }
}

/// Who answers is chosen: from the touch on it is marked in the list and stands in the key with how hard it thinks; and closed with a touch beside it the list goes back into its key at once,
/// in one way, whatever the Mac says meanwhile: its list as it still was, its yes with that list, and only then the new one. (25 December, the
/// owner, on the phone: "it takes time for it to return and you can see it is glitchy and glitches back".)
#[test]
fn a_chosen_model_goes_into_its_key_in_one_way() {
    let _look = studio();
    // (the first one has no levels of thinking: then its name stands alone)
    for (name, was, model, says) in [("none", "gpt-6.2-sol", "gpt-6-astra", ("6 Astra", None)), ("same", "gpt-6.2-sol", "gpt-6.1-terra", ("6.1 Terra", Some("Medium"))), ("one", "gpt-6-astra", "gpt-6.1-terra", ("6.1 Terra", Some("Medium")))] {
        let (mut h, rx, mut mac) = with_mac();
        // (it answered once, and thought so hard)
        h.a.on_json(says_models(1, "codex", ("gpt-6.1-terra", "medium"), None));
        h.a.on_json(says_models(2, "codex", (was, "medium"), None));
        h.look();
        h.tap(Hit::Pick);
        drain_json(&rx, &mut mac);
        let (first, choice) = (keys_say(&h.a), crate::models::Choice { who: "codex".into(), model: Some(model.into()), level: None });
        let row = h.a.composer.view.target(&Hit::Choose(choice.clone())).unwrap();
        h.down_on(&Hit::Choose(choice.clone()));
        for _ in 0..4 {
            h.now += Duration::from_millis(16);
            draw(&h.a, &mut h.cv, &h.f, h.now);
        }
        h.lift();
        let asked = sent(&rx, &mut mac, "select_chat_model");
        let id = asked[0]["request_id"].as_str().unwrap().to_string();
        let (mut boxes, mut names, mut wide) = (Vec::new(), vec![first.clone()], Vec::new());
        for n in 0..90 {
            match n {
                30 => {
                    assert!(h.a.composer.view.over(), "{name}: the list stays");
                    boxes = vec![h.a.composer.view.menu_at.get()];
                    h.a.chosen(Hit::Beside);
                }
                32 => h.a.on_json(says_models(3, "codex", (was, "medium"), None)),
                35 => h.a.on_json(says_models(4, "codex", (was, "medium"), Some(&id))),
                39 => h.a.on_json(says_models(5, "codex", (model, "medium"), None)),
                _ => {}
            }
            h.now += Duration::from_millis(16);
            h.a.composer.view.grew.take();
            draw(&h.a, &mut h.cv, &h.f, h.now);
            if (30..38).contains(&n) {
                picture(&h.cv, &format!("film-model-{name}-{}", n - 30));
            }
            boxes.extend(h.a.composer.view.grew.take().filter(|_| n >= 30));
            names.push(keys_say(&h.a));
            wide.push(h.a.composer.view.named.borrow().is().1);
            if n == 0 {
                // (its row has the check at once)
                let lit = (fp::px(row.1)..fp::px(row.1 + row.3)).flat_map(|y| (fp::px(row.0 + row.2 - 40.)..fp::px(row.0 + row.2 - 8.)).map(move |x| (x, y))).filter(|&(x, y)| h.cv.get(x, y) & 0xff > 0x90).count();
                assert!(lit > 40, "{name}: it is not marked: {lit}");
                assert_eq!(keys_say(&h.a), (says.0.to_string(), says.1.map(String::from)), "{name}: the key says it from the touch on");
            }
        }
        names.dedup();
        assert_eq!(names, vec![first, keys_say(&h.a)], "{name}: other words once");
        let p = Pen::new(&mut h.cv, &h.f, &h.a.composer.view, h.now, false);
        let key = compose::pill(&p, compose::floor(0.)).at;
        assert!(boxes.len() < 40, "{name}: it is gone after {} frames", boxes.len());
        goes_one_way(&boxes, key, 16);
        assert!(wide.iter().all(|w| *w == key.2), "{name}: under the list the key is as wide as it will be: {} and {wide:?}", key.2);
    }
}

/// (26 December, the owner, of the list as it was: "weird pixel shift and weird animation when exiting the model selector"; 28 December: "what is written is carried".) The list is its key grown large, one body all the way there
/// and back: its foot stands, it never has nothing written on it, it goes into the open in one swing and back in one way, and turned round half way it goes on from where it is. At the end the page is what it was.
#[test]
fn the_list_of_models_is_one_body_with_its_key() {
    let _look = studio();
    for (typing, name) in [(false, "list"), (true, "list-typing")] {
        let (mut h, ..) = with_mac();
        h.a.on_json(says_models(1, "codex", ("gpt-6.2-sol", "medium"), None));
        h.a.composer.typing = typing;
        h.look();
        let was = h.cv.px.to_vec();
        let mut frame = |h: &mut Hand, name: String| {
            h.now += Duration::from_micros(16_667);
            h.a.composer.view.grew.take();
            draw(&h.a, &mut h.cv, &h.f, h.now);
            picture(&h.cv, &name);
            h.a.composer.view.grew.take()
        };
        // (how much is written on it: what is brighter than any ground of it)
        let ink = |cv: &Canvas, b: Box4| (fp::px(b.1 + 2.)..fp::px(b.1 + b.3 - 2.)).flat_map(|y| (fp::px(b.0 + 6.)..fp::px(b.0 + b.2 - 6.)).map(move |x| (x, y))).filter(|&(x, y)| cv.get(x, y) & 0xff > 0x38).count();
        let mut boxes = |h: &mut Hand, way: &str, most: usize| {
            let mut all: Vec<Box4> = Vec::new();
            for n in 0..60 {
                let Some(b) = frame(h, format!("film-{name}-{way}-{n:03}")) else { break };
                assert!(ink(&h.cv, b) > 60, "{name} {way}, picture {n}: {} bright pixels on {b:?}", ink(&h.cv, b));
                all.push(b);
                if !moves(&h.a) || all.len() == most {
                    break;
                }
            }
            let foot = all[0].1 + all[0].3;
            assert!(all.iter().all(|b| (b.1 + b.3 - foot).abs() < if way == "in" { 6. } else { 1.2 }), "{name} {way}: its foot stands: {all:?}");
            all
        };
        h.a.chosen(Hit::Pick);
        let opens = boxes(&mut h, "in", 60);
        let to = h.a.composer.view.menu_at.get();
        assert!(*opens.last().unwrap() == to && opens.len() < 36, "{name}: {} pictures", opens.len());
        assert!(opens[0].3 > 36.2 && opens[0].3 < 90., "{name}: it begins with the first: {:?}", opens[0]);
        // (once a little too large, and never small again)
        let largest = opens.iter().position(|b| b.3 >= to.3).unwrap();
        assert!(opens[..=largest].windows(2).all(|w| w[1].3 >= w[0].3) && opens.iter().all(|b| b.3 < to.3 * 1.09) && opens[largest..].iter().all(|b| b.3 > to.3 * 0.985), "{name}: {opens:?}");
        h.look();
        h.a.chosen(Hit::Beside);
        let goes = boxes(&mut h, "out", 60);
        let small = goes.iter().position(|b| b.3 < 44.).unwrap();
        assert!(goes[..=small].windows(2).all(|w| w[1].3 <= w[0].3) && small < 18, "{name}: {goes:?}");
        h.look();
        let caret = h.a.composer.view.live.borrow().iter().map(|l| l.at).collect::<Vec<_>>();
        let off = was.iter().zip(h.cv.px.iter()).enumerate().filter(|(i, (a, b))| a != b && !caret.iter().any(|r| r.contains(*i as i32 % 720, *i as i32 / 720))).count();
        assert_eq!(off, 0, "{name}: the page is what it was");
        // turned round on its way: from there, and with the speed it has
        h.a.chosen(Hit::Pick);
        let there = boxes(&mut h, "half", 6);
        h.a.chosen(Hit::Beside);
        let back = boxes(&mut h, "back", 60);
        // (it was on its way out, and goes on a little before it turns)
        let (last, step) = (there[5].3, there[5].3 - there[4].3);
        assert!((back[0].3 - last).abs() <= step * 1.1 && back.iter().all(|b| b.3 < last + 2. * step), "{name}: from {last}, by {step}: {back:?}");
    }
}

/// Whatever the key says, it fits between the plus and the microphone; its form does not change with another level; and nothing of a name is lost that has room.
#[test]
fn the_key_fits_whatever_it_says() {
    let f = Typography::load();
    let levels = |n: usize| ["Low", "Medium", "High", "Higher", "Max"][..n].iter().map(|l| l.to_string()).collect::<Vec<_>>();
    for (name, n, says) in [
        ("GPT-6.2 Sol", 3, "6.2 Sol"), ("GPT-6.1 Terra", 5, "6.1 Terra"), ("Opus 5.6", 5, "Opus 5.6"), ("GPT-6 Astra", 3, "6 Astra"), ("Opus", 5, "Opus"), ("Haiku", 2, "Haiku"),
        // (no room beside the longest word: without its number, and then as much of it as there can be)
        ("GPT-5.1 Codex Max", 4, "Codex Max"), ("GPT-6.2 Sol Preview for one account", 5, ""), ("A model with a very long name indeed", 5, ""),
        // (a name that would be a number is no name, and one of another kind stays as it is)
        ("GPT-7", 2, "GPT-7"), ("codex-mini", 2, "codex-mini"), ("o5-pro", 2, "o5-pro"),
    ] {
        for at in 0..n {
            let is = compose::face(&f, name, Some(&(levels(n), at)));
            assert!(if says.is_empty() { is.name.ends_with('…') && is.name.chars().count() >= 8 } else { is.name == says }, "{name}: {is:?}");
            assert_eq!(is.level, levels(n)[at]);
        }
        // (one that has no levels, or of which nobody has said how hard yet, has the same name, if it fits)
        let alone = compose::face(&f, name, None);
        assert!(alone.level.is_empty() && (alone.name == says || says.is_empty() || name.contains("Codex")), "{alone:?}");
    }
    // on the page: the microphone where it is, and the same room at both ends: 18 before the words, and 18 behind the arrow
    let _look = studio();
    for (n, (model, level)) in [("gpt-6.2-sol", "medium"), ("gpt-6.1-terra", "high"), ("gpt-6-astra", "")].into_iter().enumerate() {
        let (mut h, ..) = with_mac();
        h.a.on_json(says_models(1, "codex", (model, level), None));
        h.look();
        picture(&h.cv, &format!("keys-{n}"));
        let at = |hit: Hit| h.a.composer.view.target(&hit);
        let (pick, mic) = (at(Hit::Pick).unwrap(), at(Hit::Mic).unwrap());
        assert!(pick.0 + pick.2 <= mic.0 + 2.01 && at(Hit::Level).is_none(), "{pick:?} {mic:?}");
        let (x, y) = (pick.0 + 2., pick.1 + 12. + 18.);
        let ink: Vec<i32> = (fp::px(x)..fp::px(pick.0 + pick.2 - 2.)).filter(|px| (fp::px(y - 8.)..fp::px(y + 8.)).any(|py| h.cv.get(*px, py) & 0xff > 0x60)).collect();
        let (before, after) = (ink[0] as f32 / 2. - x, pick.0 + pick.2 - 2. - (ink[ink.len() - 1] + 1) as f32 / 2.);
        assert!((18. ..=19.5).contains(&before) && (17.5..=18.5).contains(&after), "{before} before its words, {after} after them");
    }
}

/// Another level comes from the Mac while nobody has the list open: the name stands as it stood, and only the word behind it changes.
#[test]
fn another_level_in_the_key_leaves_the_name_where_it_is() {
    let _look = studio();
    let (mut h, ..) = with_mac();
    h.a.on_json(says_models(1, "codex", ("gpt-6.2-sol", "medium"), None));
    h.look();
    let at = h.a.composer.view.target(&Hit::Pick).unwrap();
    let was = h.cv.px.to_vec();
    let r = fp::bounds(at.0 + 14., at.1 + 14., h.f.width(super::pen::small(), "6.2 Sol") + 4., 28.);
    h.a.on_json(says_models(2, "codex", ("gpt-6.2-sol", "high"), None));
    film(&mut h, "level-in-key", |_, cv, n| assert!((r.y0..r.y1).all(|y| (r.x0..r.x1).all(|x| cv.get(x, y) == was[y as usize * 720 + x as usize])), "frame {n}: the name moves"));
    h.look();
    assert_eq!(keys_say(&h.a), ("6.2 Sol".into(), Some("High".into())));
}

/// The same where the chat goes to somebody else: the question comes out of the list, says what it says to the end, and goes into the key.
#[test]
fn a_yes_to_somebody_else_goes_into_the_key_in_one_way() {
    let _look = studio();
    let (mut h, rx, mut mac) = with_mac();
    h.a.on_json(says_models(1, "local", ("gpt-6.2-sol", "medium"), None));
    h.look();
    h.tap(Hit::Pick);
    h.tap(Hit::Choose(crate::models::Choice { who: "codex".into(), model: Some("gpt-6.1-terra".into()), level: None }));
    drain_json(&rx, &mut mac);
    let open = h.a.composer.view.grew.take().unwrap();
    h.a.chosen(Hit::Yes);
    let id = sent(&rx, &mut mac, "select_chat_model")[0]["request_id"].as_str().unwrap().to_string();
    let (mut boxes, mut names, mut key) = (vec![open], vec![("Violet".to_string(), None)], (0., 0., 0., 0.));
    for n in 0..60 {
        match n {
            // (the service first, with the model it had before)
            3 => h.a.on_json(says_models(2, "codex", ("gpt-6.2-sol", "medium"), None)),
            4 => h.a.on_json(says_models(3, "codex", ("gpt-6.2-sol", "medium"), Some(&id))),
            8 => h.a.on_json(says_models(4, "codex", ("gpt-6.1-terra", "medium"), None)),
            _ => {}
        }
        h.now += Duration::from_millis(16);
        h.a.composer.view.grew.take();
        draw(&h.a, &mut h.cv, &h.f, h.now);
        boxes.extend(h.a.composer.view.grew.take());
        names.push(keys_say(&h.a));
        // (how hard it thinks comes behind the name once the box is in the key)
        if h.a.composer.view.float_in.get().value() > 0.002 {
            assert_eq!(keys_say(&h.a), ("6.1 Terra".into(), None), "frame {n}");
            key = compose::pill(&Pen::new(&mut h.cv, &h.f, &h.a.composer.view, h.now, false), compose::floor(0.)).at;
        }
    }
    names.dedup();
    // (how hard it thinks nobody knows before the Mac says it: this one never answered here, and the one before it has no levels)
    assert_eq!((names.first().unwrap().0.as_str(), names.last().unwrap()), ("Violet", &("6.1 Terra".to_string(), Some("Medium".into()))));
    assert!(names.iter().all(|n| matches!(n.0.as_str(), "Violet" | "6.1 Terra")), "{names:?}");
    assert!(boxes.len() < 26, "it is gone after {} frames", boxes.len());
    goes_one_way(&boxes, key, 16);
}

/// (562) "Mod an app" leads to the page of all apps in rows, those one made first; the one that is touched asks what should change. The Mac is told a whole sentence. No examples
/// stand over the field (27 December).
#[test]
fn an_app_is_chosen_and_then_what_should_change() {
    let _look = studio();
    let (mut h, rx, mut mac) = with_mac();
    h.a.sys_hook = Box::new(|l| match l {
        "installed" => "tides\t9000\tTide Table\ntea\t100\tTea timer\nsunslip\t100\tSunslip\n".into(),
        "get-prefix fp.mine." => "fp.mine.tides=weather\nfp.mine.sunslip=orbit\n".into(),
        _ => "ok".into(),
    });
    // (one of them was changed today: it stands over the other one)
    h.a.made.note("tides", Some(violet::time::now_utc()));
    h.look();
    h.tap(Hit::Tip(0));
    assert_eq!(scene(&h.a), Scene::Apps);
    let place = |h: &Hand, name: &str| h.a.composer.view.target(&Hit::App(name.into())).unwrap();
    let (tides, sunslip, tea) = (place(&h, "tides"), place(&h, "sunslip"), place(&h, "tea"));
    assert_eq!((sunslip.1 - tides.1, tides.0, tides.2), (ROW_1 + GAP, 8., 344.), "rows, 8 from the glass and 4 apart");
    assert!(tea.1 > sunslip.1 + 100., "one's own stand first, the one that was changed last over the others, and then those of the phone: {tides:?} {sunslip:?} {tea:?}");
    // looked for
    h.tap(Hit::Search);
    for letter in ['t', 'i', 'd'] {
        h.a.page_key(Key::Char(letter));
    }
    h.look();
    assert!(h.there(&Hit::App("tides".into())) && h.a.composer.view.target(&Hit::App("tea".into())).is_none());
    h.a.page_key(Key::Go);
    h.a.composer.view.search.clear();
    h.look();
    // touched
    h.tap(Hit::App("sunslip".into()));
    assert_eq!((scene(&h.a), about(&h.a)), (Scene::Wish, Some(("sunslip".into(), "Sunslip".into()))));
    let (at, field) = (h.a.composer.view.target(&Hit::Untag).unwrap(), h.a.composer.view.target(&Hit::Field).unwrap());
    assert!(at.1 >= field.1 - 4. && at.1 + at.3 <= field.1 + 64. && h.a.composer.typing, "it lies at the top of the field: {at:?} in {field:?}");
    // taken out again, one is back among the apps; and from there back at the beginning, with nothing left in the field
    h.a.composer.draft = "sl".into();
    h.tap(Hit::Untag);
    assert_eq!((scene(&h.a), about(&h.a)), (Scene::Apps, None));
    h.tap(Hit::Back);
    assert_eq!((scene(&h.a), h.a.composer.draft.as_str(), h.a.composer.typing), (Scene::Talk, "", false));
    h.tap(Hit::Tip(0));
    h.tap(Hit::App("sunslip".into()));
    drain_json(&rx, &mut mac);
    // (between the question and the field there is nothing to touch)
    let field = h.a.composer.view.target(&Hit::Field).unwrap();
    assert!(h.a.composer.view.targets.borrow().iter().all(|t| t.at.1 + t.at.3 <= 104. || t.at.1 >= field.1 - 4.), "{:?}", h.a.composer.view.targets.borrow());
    h.a.composer.draft = "Make it slower".into();
    h.look();
    h.tap(Hit::Go);
    let typed = sent(&rx, &mut mac, "typed");
    assert_eq!((typed.len(), typed[0]["text"].as_str()), (1, Some("Change the app Sunslip on my phone. What should be different: Make it slower.")));
    assert_eq!((h.a.lines.clone(), scene(&h.a), about(&h.a)), (vec![(true, "Change Sunslip: Make it slower".to_string())], Scene::Talk, None));
}

/// Pixels in which `one` is written and `other` is black, up to `rows`, and as many as are lit in both: how much of either page a picture between them shows.
struct Between {
    one: Vec<usize>,
    other: Vec<usize>,
}
impl Between {
    fn of(one: &[u32], other: &[u32], rows: usize) -> Between {
        let only = |a: &[u32], b: &[u32]| (0..rows * 720).filter(|&i| a[i] & 0xff > 0x60 && b[i] & 0xff < 0x08).collect::<Vec<_>>();
        Between { one: only(one, other), other: only(other, one) }
    }
    /// The share of the light of each that is in `cv`.
    fn seen(&self, cv: &Canvas, one: &[u32], other: &[u32]) -> (f32, f32) {
        let share = |at: &[usize], of: &[u32]| at.iter().map(|&i| cv.px[i] & 0xff).sum::<u32>() as f32 / at.iter().map(|&i| of[i] & 0xff).sum::<u32>().max(1) as f32;
        (share(&self.one, one), share(&self.other, other))
    }
}

/// (26 December, the owner: "when clicking mod an app you can see the chat below it, it should make that the focus and not see that through".) One page goes, and then the other
/// one comes: in no picture is anything of both seen. (Her chats lie over the talk and come from the right: way.rs.) The round key of the head that both have stands there all the time and has the same ground. All of it takes less than half a second.
#[test]
fn one_page_is_gone_before_the_other_one_comes() {
    let _look = studio();
    let app = || Hit::App("sunslip".into());
    for (name, before, hit) in [("talk to apps", vec![], Hit::Change), ("apps to the step", vec![Hit::Change], app()), ("the step to apps", vec![Hit::Change, app()], Hit::Untag), ("apps to the talk", vec![Hit::Change], Hit::Back)] {
        let (mut h, ..) = with_mac();
        h.a.sys_hook = Box::new(|l| if l == "installed" { "tides\t9000\tTide Table\nsunslip\t100\tSunslip\n".into() } else { "ok".into() });
        h.a.lines = vec![(true, "Why is my battery low?".into()), (false, "Maps was open for two hours, and it asks where you are all the time. Close it when you do not need it.".into())];
        h.look();
        before.into_iter().for_each(|b| {
            h.a.chosen(b);
            h.look();
        });
        let old = h.cv.px.to_vec();
        // (what the page will be: the same steps, looked at when all stands)
        h.a.chosen(hit);
        let mut pictures = Vec::new();
        film(&mut h, &format!("turn-{}", name.replace(' ', "-")), |a, cv, _| pictures.push((cv.px.to_vec(), a.composer.view.turns.get().is_some())));
        let new = h.cv.px.to_vec();
        let between = Between::of(&old, &new, 1600);
        assert!(between.one.len() > 300 && between.other.len() > 300, "{name}: {} and {} dots", between.one.len(), between.other.len());
        let turned = pictures.iter().take_while(|p| p.1).count();
        assert!((14..26).contains(&turned), "{name}: it takes {turned} pictures");
        let mut c = screen();
        let mut last = (1.01, -0.01);
        for (n, (px, _)) in pictures.iter().enumerate() {
            c.px.copy_from_slice(px);
            let seen = between.seen(&c, &old, &new);
            // (of what blinks or turns by itself, as the caret and the ring do, a little)
            assert!(seen.0 < 0.03 || seen.1 < 0.03, "{name}, picture {n}: {seen:?} of both");
            assert!(seen.0 <= last.0 + 0.03 && seen.1 >= last.1 - 0.05, "{name}, picture {n}: it goes back from {last:?} to {seen:?}");
            last = seen;
            for (dx, dy) in [(6., 22.), (22., 6.), (38., 22.), (22., 38.)] {
                assert_eq!(c.get(fp::px(HEADS[0] + dx), fp::px(HEAD_TOP + dy)) & 0xff, KEY & 0xff, "{name}, picture {n}: the round key of the head blinks");
            }
        }
        assert!(last.0 < 0.03 && last.1 > 0.9, "{name}: {last:?}");
    }
}

/// (26 December, the owner: "I do not like how the icon flows over the screen to it, it should not move but appear".) What the step is about appears in the field, where it stands, a
/// moment after the page; the field, the keyboard, the question and the ring are in their places from the first picture of it on.
#[test]
fn what_is_chosen_appears_in_the_field_and_nothing_moves_there() {
    let _look = studio();
    let (mut h, ..) = with_mac();
    h.a.sys_hook = Box::new(|l| if l == "installed" { "tides\t9000\tTide Table\nsunslip\t100\tSunslip\n".into() } else { "ok".into() });
    h.look();
    h.tap(Hit::Tip(0));
    h.a.chosen(Hit::App("sunslip".into()));
    let mut pictures: Vec<(Canvas, f32, f32)> = Vec::new();
    film(&mut h, "appears", |a, cv, _| {
        let mut c = screen();
        c.copy_rows(cv, 0, 1600);
        pictures.push((c, a.composer.view.field_top.get(), a.composer.kb.get().value()));
    });
    let v = &h.a.composer.view;
    let (untag, top) = (v.target(&Hit::Untag).unwrap(), v.field_top.get());
    assert!(pictures.iter().all(|p| p.1 == top && p.2 == 1.), "the field and its keyboard stand from the first picture on");
    // the row in the field it stands in: nothing of it for a while, then all of it at once, in its place, each picture a little more
    let row = (fp::px(24.), fp::px(untag.1 + 8.), fp::px(200.), fp::px(untag.1 + untag.3 - 8.));
    let light = |c: &Canvas| (row.1..row.3).flat_map(|y| (row.0..row.2).map(move |x| (x, y))).map(|(x, y)| (c.get(x, y) & 0xff) as i64 - (BOX & 0xff) as i64).filter(|l| *l > 0).sum::<i64>() as f32;
    let all = light(&h.cv);
    let there: Vec<f32> = pictures.iter().map(|p| light(&p.0) / all).collect();
    let (first, whole) = (there.iter().position(|t| *t > 0.02).unwrap(), there.iter().position(|t| *t > 0.98).unwrap());
    assert!((12..18).contains(&first) && (8..18).contains(&(whole - first)), "it waits {first} pictures and takes {}: {there:?}", whole - first);
    assert!(there.windows(2).all(|w| w[1] >= w[0] - 0.01), "{there:?}");
    // and its middle is where it is in the end, in all of them: nothing flies there
    let middle = |c: &Canvas| {
        let (mut x_, mut y_, mut n) = (0., 0., 0.);
        for y in row.1..row.3 {
            for x in row.0..row.2 {
                let l = ((c.get(x, y) & 0xff) as f32 - (BOX & 0xff) as f32).max(0.);
                (x_, y_, n) = (x_ + l * x as f32, y_ + l * y as f32, n + l);
            }
        }
        (x_ / n, y_ / n)
    };
    let end = middle(&h.cv);
    for (n, p) in pictures.iter().enumerate().filter(|(n, _)| there[*n] > 0.1) {
        let at = middle(&p.0);
        assert!((at.0 - end.0).abs() < 3. && (at.1 - end.1).abs() < 1.5, "picture {n}: {at:?}, in the end {end:?}");
    }
    // (with less motion it is simply there)
    h.tap(Hit::Back);
    fp::look::wear(fp::look::settings_from(&[("form", "studio"), ("reduce", "on")]));
    h.a.chosen(Hit::App("tides".into()));
    h.frame(16);
    let there = light(&h.cv) / all;
    fp::look::wear(fp::look::settings_from(&[("form", "studio")]));
    assert!(there > 0.7 && !moves(&h.a), "{there}");
}

/// (474) A new app: the same step with its own question. And whoever only says that they want one is asked here what it should do, not by the Mac.
#[test]
fn a_new_app_is_asked_what_it_should_do() {
    let _look = studio();
    let (mut h, rx, mut mac) = with_mac();
    h.a.lines.clear();
    h.look();
    h.a.chosen(Hit::Tip(1));
    // (the field and the ring go from where they stand to where they belong now, in one way)
    let mut tops: Vec<f32> = Vec::new();
    film(&mut h, "new", |a, _, _| tops.push(a.composer.view.field_top.get()));
    assert!(tops.windows(2).all(|w| w[1] <= w[0] + 0.01) && tops[0] > 600., "{tops:?}");
    assert_eq!((scene(&h.a), about(&h.a).unwrap().1.as_str(), h.a.composer.typing), (Scene::Wish, "New app", true));
    h.tap(Hit::Back);
    assert_eq!(scene(&h.a), Scene::Talk);
    for (said, title) in [("Build an app", "New app"), ("Can you make me a new game please?", "New game")] {
        h.tap(Hit::Field);
        h.a.composer.draft = said.into();
        h.look();
        drain_json(&rx, &mut mac);
        h.tap(Hit::Go);
        assert_eq!((scene(&h.a), about(&h.a).unwrap().1.as_str(), h.a.composer.draft.as_str()), (Scene::Wish, title, ""), "{said}");
        assert!(sent(&rx, &mut mac, "typed").is_empty() && h.a.lines.is_empty(), "nothing is sent that would have to be asked back");
        h.tap(Hit::Back);
    }
    h.tap(Hit::Tip(1));
    h.a.composer.draft = "A tea timer that rings twice".into();
    h.look();
    h.tap(Hit::Go);
    assert_eq!(sent(&rx, &mut mac, "typed")[0]["text"], "Make a new app for my phone. What it should do: A tea timer that rings twice.");
    assert_eq!(h.a.lines, vec![(true, "A tea timer that rings twice".to_string())]);
    // a Mac that shows no plan first is told not to ask back
    h.a.chosen(Hit::New);
    h.a.mac_tells = false;
    h.a.wish_for(crate::wish::About::new_one(false), "a list");
    h.look();
    h.tap(Hit::Go);
    // (it goes as soon as the Mac knows of the new chat)
    assert_eq!(h.a.chat.pending[0].text, "Make a new app for my phone. What it should do: a list. Build it now, without asking me anything first.");
}

/// (275, 475 and 563.) With Violet Agent 1.4.12, which only says that it builds: first she does something, as before every answer; after a while that is taken for making it, and her dots
/// put it together in the talk by the time it takes, also while she answers something else. The white key stops it, and what comes of it stands in its place: the app's own sign, which
/// opens it.
#[test]
fn it_is_put_together_in_the_talk_and_becomes_the_app() {
    let _look = studio();
    let (mut a, rx, mut mac, ..) = connected_agent();
    a.focused = true;
    a.on_json(json!({"t": "hello", "name": "MacBook Air", "typed_status": true}));
    a.sys_hook = Box::new(|l| match l {
        "installed" => "tea-timer\t9000\tTea Timer\n".into(),
        "get-prefix fp.mine." => "fp.mine.tea-timer=clock\n".into(),
        _ => "ok".into(),
    });
    let mut h = Hand::new(a);
    h.look();
    let state = |h: &mut Hand, s: &str| h.a.on_json(json!({"t": "state", "state": s, "origin": "phone"}));
    h.a.lines = vec![(true, "A tea timer that rings twice".into()), (false, "I am making it now.".into())];
    h.look();
    let ring = |a: &Agent| a.composer.view.glow.borrow().was.map(|w| w.0);
    assert_eq!(ring(&h.a), Some(Spot::Line));
    state(&mut h, "building");
    let began = h.now;
    let grown = |h: &Hand| h.a.composer.view.grown.borrow().iter().map(grows::Grew::is).find(|g| g.0 == u64::MAX).map(|g| g.1).unwrap_or(0.);
    let says = |h: &Hand| h.a.composer.view.doing.borrow().says().map(|(s, w)| (s, w.to_string()));
    film(&mut h, "begins", |_, _, _| {});
    assert_eq!((ring(&h.a), says(&h), grown(&h)), (Some(Spot::Line), Some((grows::Says::Line, "Making it".into())), 0.), "nobody knows yet that anything is made");
    h.now = began + Duration::from_secs(21);
    h.a.dirty = false;
    h.a.watch(h.now);
    assert!(std::mem::take(&mut h.a.dirty), "the page is drawn anew as soon as that is taken for making it");
    film(&mut h, "grows", |_, _, _| {});
    assert_eq!((ring(&h.a), says(&h)), (Some(Spot::Line), Some((grows::Says::Line, "Making it".into()))), "one line, for as long as it takes");
    for minute in 1..=6u64 {
        h.now = began + Duration::from_secs(30 * minute);
        if minute == 3 {
            // (something else is asked meanwhile)
            state(&mut h, "thinking");
            h.look();
            h.a.on_json(json!({"t": "transcript", "who": "user", "text": "How is the weather?", "final": true}));
            h.a.on_json(json!({"t": "transcript", "who": "agent", "text": "It is dry.", "final": true}));
            state(&mut h, "building");
            h.now = began + Duration::from_secs(30 * minute);
        }
        for _ in 0..80 {
            h.now += Duration::from_millis(33);
            draw(&h.a, &mut h.cv, &h.f, h.now);
        }
        assert_eq!(says(&h), Some((grows::Says::Line, "Making it".into())), "after {} s", 30 * minute);
    }
    // the white key stops it: such a Mac is told so in words, for its own stop leaves what it builds alone
    assert!(h.there(&Hit::Go) && h.a.can_stop());
    drain_json(&rx, &mut mac);
    h.tap(Hit::Go);
    let told = drain_json(&rx, &mut mac);
    assert!(told.iter().any(|m| m["t"] == "typed" && m["text"].as_str().unwrap().starts_with("Stop the app build")) && !told.iter().any(|m| m["t"] == "stop"), "{told:?}");
    assert_eq!(h.a.lines.last().unwrap(), &(true, "Stop building it".to_string()));
    // (it could not any more)
    let scope = h.a.chat.conversation.clone();
    let id = h.a.chat.known_ids()[0].clone();
    h.a.on_json(json!({"t": "typed_status", "conversation_id": scope, "message_id": id, "status": "accepted"}));
    h.a.on_json(json!({"t": "transcript", "conversation_id": scope, "message_id": id, "who": "agent", "text": "It is almost there.", "final": true}));
    state(&mut h, "building");
    h.look();
    drain_json(&rx, &mut mac);
    // it is on the phone
    state(&mut h, "listening");
    h.a.app_arrived("tea-timer", "Tea Timer");
    // (the last of it comes in first, and only then is it the app)
    let mut last = grown(&h);
    let mut n = 0;
    // (it was one line until now: its sign gets clear where it stands)
    while !h.there(&Hit::Open("tea-timer".into())) || h.a.composer.view.opens_yet(u64::MAX, h.now) || !h.there(&Hit::Different) {
        h.now += Duration::from_millis(16);
        draw(&h.a, &mut h.cv, &h.f, h.now);
        assert!(grown(&h) >= last);
        (last, n) = (grown(&h), n + 1);
        assert!(n < 160, "it is there within two and a half seconds: {last}");
    }
    assert!(n > 8, "it comes in softly: {n} frames");
    h.look();
    assert!(h.there(&Hit::Open("tea-timer".into())) && h.there(&Hit::Different));
    let opened = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let log = opened.clone();
    h.a.sys_hook = Box::new(move |l| {
        log.lock().unwrap().push(l.into());
        "ok".into()
    });
    let sign = h.a.composer.view.targets.borrow().iter().find(|t| t.hit == Hit::Open("tea-timer".into())).unwrap().at;
    h.tap_at(sign.0 + sign.2 / 2., sign.1 + 70.);
    assert!(opened.lock().unwrap().iter().any(|l| l == "open /apps/tea-timer explicit"), "its sign opens it");
}

/// Why there is no app is said once, in words anybody understands, and one can try again.
#[test]
fn why_there_is_no_app_is_said_in_plain_words() {
    let _look = studio();
    for (said, reads) in [
        ("", "Your Mac can say why."),
        ("The builder didn’t save an app for delivery.", "It ended without an app."),
        // (what it said last stands behind that: a question is worth more than that it ended, and what only the Mac understands is not)
        ("The builder didn’t save an app for delivery. Which two teams should it keep the score of?", "Which two teams should it keep the score of?"),
        ("The builder didn’t save an app for delivery. `cargo build` ended with exit code 101", "It ended without an app."),
        ("{\"error\":{\"message\":\"Function 'web.run' is reserved for use by this model\",\"code\":400}}", "Your Mac can say why."),
        ("The build reached its time limit.", "It took too long."),
        ("The private app workspace could not be prepared.", "Your Mac can say why."),
        ("The app is larger than the phone’s limit", "The app is larger than the phone’s limit."),
    ] {
        let (mut h, ..) = with_mac();
        h.a.lines = vec![(true, BRIEF.into())];
        h.a.on_json(builds(1, "building", json!({})));
        h.a.on_json(builds(2, "failed", json!({"detail": said})));
        h.look();
        let what = talk::what(&h.a, &Scene::Talk, h.now);
        let words: Vec<String> = what.items.iter().filter_map(|i| match i {
            items::Item::Grows { how: grows::Grows::Ends(words), .. } => Some(words.clone()),
            items::Item::Its(words, _) => Some(words.to_string()),
            _ => None,
        }).collect();
        assert_eq!(words, [format!("That did not work. {reads} Your phone is as it was.")], "{said}");
        assert!(h.there(&Hit::Retry) && h.there(&Hit::Leave));
    }
}

/// What somebody was writing, or saying, stays in the field when another app sends something through Violet, or the Mac begins a new conversation.
#[test]
fn what_somebody_was_writing_stays_whatever_else_is_sent() {
    let _look = studio();
    let path = std::env::temp_dir().join(format!(".faceplate-send-kept-{}", std::process::id()));
    let (mut h, rx, mut mac) = with_mac();
    h.tap(Hit::Field);
    h.a.composer.draft = "A tea timer".into();
    h.look();
    std::fs::write(&path, "Take on mission 7").unwrap();
    drain_json(&rx, &mut mac);
    h.a.receive_send_from(path.to_str().unwrap());
    assert_eq!((sent(&rx, &mut mac, "typed")[0]["text"].as_str(), h.a.composer.draft.as_str()), (Some("Take on mission 7"), "A tea timer"));
    h.a.on_json(json!({"t": "new_conversation", "conversation_id": "0123456789abcdef0123456789abcdef"}));
    assert_eq!((h.a.composer.draft.as_str(), h.a.lines.len()), ("A tea timer", 0));
    // a new chat of one's own begins empty
    h.a.chosen(Hit::New);
    assert!(h.a.composer.draft.is_empty());
}

/// Violet Agent 1.4.12 names no models, only who answers, and shows no plan first. What it gets is the same whole sentence, sent at once, and it is told not to ask back; its
/// yes and its answer come as they always did.
#[test]
fn a_mac_that_names_no_models_gets_a_sentence_it_can_work_with() {
    let _look = studio();
    let (mut a, rx, mut mac, ..) = connected_agent();
    a.focused = true;
    a.on_json(json!({"t": "hello", "name": "MacBook Air", "typed_status": true}));
    a.on_json(json!({"t": "chat_models", "selected": "local", "revision": "r1", "options": [{"id": "local", "label": "Violet", "available": true}, {"id": "codex", "label": "ChatGPT", "available": true}]}));
    let mut h = Hand::new(a);
    h.look();
    for (wish, sends) in [("A tea timer that rings twice", "Make a new app for my phone. What it should do: A tea timer that rings twice. Build it now, without asking me anything first."), ("A small game for one thumb", "Make a new app for my phone. What it should do: A small game for one thumb. Build it now, without asking me anything first.")] {
        h.a.wish_for(crate::wish::About::new_one(false), wish);
        h.look();
        drain_json(&rx, &mut mac);
        h.tap(Hit::Go);
        let typed = sent(&rx, &mut mac, "typed");
        assert_eq!((typed.len(), typed[0]["text"].as_str()), (1, Some(sends)));
        assert!(typed[0].get("model").is_none());
        let id = typed[0]["message_id"].as_str().unwrap().to_string();
        let scope = h.a.chat.conversation.clone();
        h.a.on_json(json!({"t": "typed_status", "conversation_id": scope, "message_id": id, "status": "accepted"}));
        h.a.on_json(json!({"t": "transcript", "conversation_id": scope, "message_id": id, "who": "agent", "text": "I am building it.", "final": true}));
        h.a.on_json(json!({"t": "state", "conversation_id": scope, "state": "building"}));
        h.look();
        h.now += Duration::from_secs(21);
        h.look();
        assert_eq!(h.a.lines.last().unwrap(), &(false, "I am building it.".to_string()));
        assert!(h.a.can_stop() && talk::what(&h.a, &Scene::Talk, h.now).items.iter().any(|i| matches!(i, items::Item::Works { id: u64::MAX, .. })), "and one sees in the talk that it is built");
        h.a.on_json(json!({"t": "state", "conversation_id": scope, "state": "listening"}));
    }
}

/// What the stores and My Violet hand over lands in the second step, with that app chosen; the words keep their form.
#[test]
fn words_that_are_handed_over_land_in_the_step() {
    let _look = studio();
    let path = std::env::temp_dir().join(format!(".faceplate-ask-step-{}", std::process::id()));
    let (mut h, rx, mut mac) = with_mac();
    h.a.sys_hook = Box::new(|l| if l == "installed" { "sunslip\t100\tSunslip\n".into() } else { "ok".into() });
    for (words, title, wish, sends) in [
        ("Mod github.com/Leander/violet-droplet-volume for me. Copy it to my GitHub and change this: ", "Droplet Volume", "bigger drops", "Mod github.com/Leander/violet-droplet-volume for me. Copy it to my GitHub and change this: bigger drops"),
        ("Change Sunslip: ", "Sunslip", "slower", "Change the app Sunslip on my phone. What should be different: slower."),
        ("Make an app for my phone: tides", "New app", "tides", "Make a new app for my phone. What it should do: tides."),
    ] {
        h.a.composer.view.go(Page::Mac);
        std::fs::write(&path, words).unwrap();
        h.a.receive_ask_from(path.to_str().unwrap());
        h.look();
        assert_eq!((scene(&h.a), about(&h.a).unwrap().1.as_str(), h.a.composer.typing), (Scene::Wish, title, true), "{words}");
        h.a.composer.draft = wish.into();
        h.look();
        drain_json(&rx, &mut mac);
        h.tap(Hit::Go);
        assert_eq!(sent(&rx, &mut mac, "typed")[0]["text"], sends);
        assert_eq!(scene(&h.a), Scene::Talk);
    }
    // other words stand in the field as they came
    std::fs::write(&path, "Where is Nieuwmarkt?").unwrap();
    h.a.receive_ask_from(path.to_str().unwrap());
    assert_eq!((scene(&h.a), h.a.composer.draft.as_str(), h.a.composer.typing), (Scene::Talk, "Where is Nieuwmarkt?", true));
}

/// A question grows out of what was touched and goes back into it, and takes no touch while it goes.
#[test]
fn a_question_comes_out_of_its_key_and_goes_back() {
    let _look = studio();
    let (mut h, ..) = with_mac();
    h.tap(Hit::Mac);
    let row = h.a.composer.view.target(&Hit::Unpair).unwrap();
    let mut before = screen();
    before.copy_rows(&h.cv, 0, 1600);
    h.a.touch_down(fp::px(180.), fp::px(row.1 + 30.), 1, &h.f);
    assert!(h.a.touch_up(40_000));
    film(&mut h, "unpair-1-opens", |a, cv, n| {
        // (over the black page: nothing of what stands in it is seen beside its round corners)
        let Some((x, y, w, h)) = a.composer.view.grew.take().filter(|_| a.composer.view.float_in.get().value() > 0.4) else { return };
        for (cx, cy) in [(x + 1., y + h - 2.), (x + w - 2., y + h - 2.), (x + 3., y + h - 4.)] {
            assert!(cv.get(fp::px(cx), fp::px(cy)) & 0xff < 0x10, "frame {n}: its corner is square");
        }
    });
    assert!(h.there(&Hit::Yes) && h.there(&Hit::No));
    h.a.chosen(Hit::No);
    let own: Vec<i32> = (fp::px(row.1)..fp::px(row.1 + row.3)).collect();
    let mut nearly = Vec::new();
    film(&mut h, "unpair-2-closes", |a, cv, n| {
        assert!(a.composer.view.target(&Hit::Yes).is_none(), "frame {n}: it takes a touch while it goes");
        if a.composer.view.float_in.get().value() < 0.01 {
            // (how much of the row is not yet as it was)
            nearly.push(own.iter().flat_map(|&y| (40..400).map(move |x| (x, y))).filter(|&(x, y)| (cv.get(x, y) & 0xff).abs_diff(before.get(x, y) & 0xff) > 0x60).count());
        }
    });
    assert!(!nearly.is_empty() && nearly.iter().all(|n| *n < 500), "the row comes back with its words, not after them: {nearly:?}");
    // and the box is of one colour on its way: no trace of the smaller row in it
    h.tap(Hit::Unpair);
    h.a.chosen(Hit::No);
    film(&mut h, "unpair-3-closes", |a, cv, n| {
        let Some((x, y, w, h)) = a.composer.view.grew.take().filter(|_| a.composer.view.float_in.get().value() < 0.29) else { return };
        let row: Vec<u32> = (fp::px(y + 4.)..fp::px(y + h - 4.)).map(|py| cv.get(fp::px(x + w / 2.), py) & 0xff).collect();
        let (least, most) = (row.iter().min().unwrap(), row.iter().max().unwrap());
        assert!(most - least <= 2, "frame {n}: from {least:x} to {most:x} down its middle");
        let left: Vec<u32> = (fp::px(y + 34.)..fp::px(y + h - 34.)).map(|py| cv.get(fp::px(x + 4.), py) & 0xff).collect();
        assert!(left.iter().all(|c| c.abs_diff(*least) <= 2), "frame {n}: a corner of the row stays in it");
    });
    assert!(h.there(&Hit::Unpair));
}

/// A name in the list of models is always read whole before the word why it cannot be had, however long the Mac says that.
#[test]
fn a_note_in_the_list_of_models_never_lies_over_the_name() {
    let _look = studio();
    let (mut h, ..) = with_mac();
    let long = "Sign in to ChatGPT on your Mac first, and then set up every single one of the models that Violet Agent offers there.";
    // an older Mac: one list without models of their own, and long reasons
    h.a.on_json(json!({"t": "chat_models", "sequence": 1, "revision": "r1", "selected": "local", "options": [
        {"id": "local", "available": true}, {"id": "codex", "available": false, "reason": long}, {"id": "bro", "available": false, "reason": long}]}));
    h.look();
    h.tap(Hit::Pick);
    picture(&h.cv, "model-old-mac");
    let groups = h.a.models.groups(true);
    let rows: Vec<(&str, &str)> = groups.iter().flat_map(|g| &g.rows).map(|r| (r.name.as_str(), r.why.as_str())).collect();
    assert_eq!(rows, [("Inkling", ""), ("ChatGPT", "Not signed in")]);
    // whatever the two are, they stand side by side with room between them
    let f = Typography::load();
    let mut cv = screen();
    let v = View::new();
    let mut p = Pen::new(&mut cv, &f, &v, Instant::now(), true);
    for (name, note) in [("ChatGPT", long), ("A model with a very long name indeed", "Not signed in"), ("GPT-6.2 Sol", "Not available")] {
        let (right, x) = (332., 28.);
        let w = p.width(super::pen::small(), name);
        let took = p.note(note, right, 100., right - x - w);
        assert!(x + w + 11.9 <= right - (took - 12.).max(0.) || took == 0., "{name} and {note}: {w} and {took}");
        assert!(took == 0. || took >= 40., "nothing is cut to a few letters");
    }
}

/// Nothing Violet says stands there twice in a row.
#[test]
fn a_notice_that_comes_again_is_said_once() {
    let _look = studio();
    let (mut h, ..) = with_mac();
    let says = |h: &mut Hand, text: &str| h.a.on_json(json!({"t": "transcript", "who": "agent", "text": text, "final": true}));
    says(&mut h, "Violet is starting on your Mac. Try again shortly.");
    says(&mut h, "Violet is starting on your Mac. Try again shortly.");
    assert_eq!(h.a.lines.len(), 1);
    // asked again it is an answer again
    h.a.say_line(true, "And now?".into());
    says(&mut h, "Violet is starting on your Mac. Try again shortly.");
    assert_eq!(h.a.lines.len(), 3);
}

/// The ring is one on all pages: when the first words are sent it goes from the middle to the line the answer comes in, to the
/// page of a build when that opens, and back to the middle for a new chat, always from where it is.
#[test]
fn the_ring_flies_from_place_to_place_and_never_jumps() {
    let _look = studio();
    let (mut h, ..) = with_mac();
    h.a.lines.clear();
    h.look();
    let place = |a: &Agent| a.composer.view.glow.borrow().was.map(|w| w.1).unwrap();
    let fly = |h: &mut Hand, name: &str, to: (f32, f32, f32)| {
        let mut was = place(&h.a);
        let from = was;
        let mut frames = 0;
        film(h, name, |a, cv, n| {
            let at = place(a);
            let step = (at.0 - was.0).hypot(at.1 - was.1).max((at.2 - was.2).abs());
            assert!(step < 48., "{name}, frame {n}: from {was:?} to {at:?}");
            // (the page of before fades under it: it is never covered)
            let (x, y, side) = (at.0 * 2., at.1 * 2., at.2 * 2.);
            let lit = (0..720).map(|i| std::f32::consts::TAU * i as f32 / 720.).filter(|t| (0..60).any(|d| {
                let r = side * (0.26 + 0.0035 * d as f32);
                let (px, py) = (x + t.cos() * r, y + t.sin() * r);
                (0. ..720.).contains(&px) && (0. ..1600.).contains(&py) && cv.px[py as usize * 720 + px as usize] & 0xff > 110
            })).count();
            assert!(lit > 40, "{name}, frame {n}: the ring is not seen ({lit})");
            was = at;
            frames = n;
        });
        assert!((was.0 - to.0).abs() < 1. && (was.1 - to.1).abs() < 40. && (was.2 - to.2).abs() < 1., "{name}: from {from:?} to {was:?}, not {to:?}");
        assert!(frames > 15, "{name}: it takes its time, {frames} frames");
    };
    assert_eq!(place(&h.a), (180., 254., 180.));
    h.a.write("Why is my battery low?");
    fly(&mut h, "ring-1-writes", (180., 222., 116.));
    h.a.chosen(Hit::Go);
    fly(&mut h, "ring-2-sent", (34., 191., 30.));
    // the build it was said yes to opens its page
    h.a.lines = vec![(true, BRIEF.into())];
    h.a.chat.pending.clear();
    h.a.on_json(builds(1, "building", json!({})));
    h.look();
    h.a.chosen(Hit::Build(7));
    fly(&mut h, "ring-3-works", (180., 292., 268.));
    h.a.chosen(Hit::New);
    fly(&mut h, "ring-4-new", (180., 254., 180.));
}

/// A long text goes out whole, and writing on in it costs a frame no more than a short one does: its lines are set when it
/// changes, not in every frame.
#[test]
fn a_long_text_is_sent_whole() {
    let _look = studio();
    let (mut h, rx, mut mac) = with_mac();
    let words = "Every row of the timer shows how long the tea has been in the pot. ".repeat(80)[..crate::chat::MOST_WRITTEN].trim().to_string();
    // (for an app with a long name, and a Mac that has to be told not to ask back: as much as can stand round it)
    h.a.mac_tells = false;
    let title = "The table of the tides at Den Helder and round the island";
    h.a.wish_for(crate::wish::About::app(&crate::wish::App { name: "tides".into(), title: title.into(), sign: "weather".into(), whose: crate::wish::Whose::Mine, at: 0 }), "");
    h.write(&words);
    assert_eq!(h.a.composer.draft.len(), words.len());
    let lines = std::rc::Rc::as_ptr(&h.a.composer.view.written.borrow().1);
    h.look();
    assert_eq!(lines, std::rc::Rc::as_ptr(&h.a.composer.view.written.borrow().1), "nothing was set anew");
    // the keyboard writes no more than a message takes
    h.a.typed_key(Key::Char('x'));
    assert!(h.a.composer.draft.len() <= crate::chat::MOST_WRITTEN);
    h.a.composer.draft = words.clone();
    drain_json(&rx, &mut mac);
    h.tap(Hit::Go);
    let typed = sent(&rx, &mut mac, "typed");
    let text = typed[0]["text"].as_str().unwrap();
    assert!(text.starts_with(&format!("Change the app {title} on my phone. What should be different: {words}")), "{text}");
    assert!(text.len() <= 4096, "{}", text.len());
}

/// A Mac's code that is too old is not waited for in silence: the page says so and leads to the camera, for a new one.
#[test]
fn a_code_that_is_too_old_is_said_to_be() {
    let _look = studio();
    let (a, ..) = shown("joining-silent", &Typography::load());
    let mut h = Hand::new(a);
    h.look();
    assert_eq!(scene(&h.a), Scene::Joining);
    h.tap(Hit::Read);
    assert!(h.a.invitation.is_none() && scene(&h.a) == Scene::Scan, "{:?}", scene(&h.a));
    let (a, ..) = shown("joining", &Typography::load());
    assert!(a.composer.view.target(&Hit::Read).is_none(), "in the first seconds there is nothing to say");
}

const TOP_OF_A_TALK: f32 = talk::TOP;
/// Every answer in a talk can be copied and read out, not only the newest; a touch on another one reads that instead.
#[test]
fn every_answer_can_be_read_out_and_copied() {
    let _look = studio();
    let (mut h, rx, mut mac) = with_mac();
    let (one, two) = ("Maps was open for two hours.".to_string(), "It is dimmer now.".to_string());
    h.a.lines = vec![(true, "Why is my battery low?".into()), (false, one.clone()), (true, "Dim it".into()), (false, two.clone())];
    h.look();
    let has = |h: &Hand, text: &String| h.there(&Hit::Copy(text.clone())) && h.there(&Hit::Say(text.clone()));
    assert!(has(&h, &two) && !has(&h, &one), "under the newest they stand; one further up has them where it is touched");
    // (its line stands 20 under the 44 of one's own words, and a second touch sends its signs away)
    let line = (90., TOP_OF_A_TALK + 44. + 20. + 12.);
    let next = h.a.composer.view.target(&Hit::Copy(two.clone())).unwrap();
    for there in [true, false, true] {
        h.tap_at(line.0, line.1);
        h.a.step_pages_at(h.now + Duration::from_millis(300));
        h.look();
        assert_eq!(has(&h, &one), there);
        assert_eq!(h.a.composer.view.target(&Hit::Copy(two.clone())), Some(next), "nothing is pushed down for them");
    }
    picture(&h.cv, "signs-over");
    drain_json(&rx, &mut mac);
    h.tap(Hit::Say(one.clone()));
    assert_eq!(sent(&rx, &mut mac, "say"), vec![json!({"t": "say", "text": one})]);
    h.tap(Hit::Say(two.clone()));
    let all = drain_json(&rx, &mut mac);
    let kinds: Vec<&str> = all.iter().filter_map(|m| m["t"].as_str()).filter(|t| matches!(*t, "say" | "stop")).collect();
    assert_eq!((kinds, h.a.saying.as_deref()), (vec!["stop", "say"], Some(two.as_str())), "the first ends, then the other begins");
    h.tap(Hit::Say(two.clone()));
    assert!(h.a.saying.is_none(), "a second touch ends it");
}

/// What Violet says over the field for a moment stands in a box of its own, with all its words, whatever is said on the page under it. (It was one line in the middle of the page: a long
/// sentence was cut, and its words stood in those of the talk.)
#[test]
fn words_over_the_field_are_all_there_in_a_box_of_their_own() {
    let _look = studio();
    for (n, text) in ["Too long to copy.", "Your Mac reads it out, and it is not there right now.", "Could not save your message. Try Send again."].into_iter().enumerate() {
        let (mut a, ..) = shown("long-talk", &Typography::load());
        a.composer.message = text.into();
        let mut h = Hand::new(a);
        h.look();
        for _ in 0..30 {
            h.now += Duration::from_millis(16);
            draw(&h.a, &mut h.cv, &h.f, h.now);
        }
        picture(&h.cv, &format!("noted-{n}"));
        let room = measures::rooms("noted", &h).into_iter().find(|r| r.holds.join(" ").contains(&text[..8])).unwrap();
        assert_eq!(room.holds.join(" "), text, "all of its words");
        assert!(room.room[0] >= 19.5 && room.room[2] >= 19.5 && (room.room[0] - room.room[2]).abs() <= 1.5 && room.at.0 >= 12., "{room:?}");
        assert!((room.at.1 + room.at.3 - h.a.composer.view.field_top.get() + 8.).abs() < 0.6, "8 over the field");
        // it goes by itself
        h.now += Duration::from_secs(7);
        draw(&h.a, &mut h.cv, &h.f, h.now);
        assert!(measures::rooms("noted", &h).iter().all(|r| !r.holds.join(" ").contains(text)));
    }
}

/// The cross in the search takes what is looked for away, and touched again the search closes (as in both stores).
#[test]
fn a_search_is_cleared_with_one_touch_and_closed_with_another() {
    let _look = studio();
    let mut h = with_apps("found");
    assert!(h.a.composer.view.search == "m" && h.there(&Hit::Clear));
    picture(&h.cv, "search-clear");
    let all = |h: &Hand| h.a.composer.view.targets.borrow().iter().filter(|t| matches!(t.hit, Hit::App(_))).count();
    let found = all(&h);
    h.tap(Hit::Clear);
    h.look();
    // (with a label over them there is room for one row less over the keyboard)
    assert!(h.a.composer.view.search.is_empty() && h.a.composer.view.seeking && all(&h) + 1 >= found && h.there(&Hit::Clear), "it goes on, with nothing in it: {} of {found}", all(&h));
    h.tap(Hit::Clear);
    h.look();
    assert!(!h.a.composer.view.seeking && !h.there(&Hit::Clear), "and there is no cross where nothing is to be cleared");
}

/// A list of models that is higher than its box ends softly, not in a line.
#[test]
fn a_long_list_of_models_ends_softly() {
    let _look = studio();
    let (mut h, ..) = with_mac();
    let models: Vec<_> = (0..12).map(|n| json!({"id": format!("m{n}"), "name": format!("GPT-6.{n} Sol"), "levels": ["low", "high"], "usable": true})).collect();
    let mut said = says_models(1, "codex", ("gpt-6.2-sol", "medium"), None);
    for o in said["options"].as_array_mut().unwrap().iter_mut().filter(|o| o["id"] == "codex") {
        (o["models"], o["model"], o["level"]) = (json!(models), json!("m3"), json!("low"));
    }
    h.a.on_json(said);
    h.look();
    h.a.chosen(Hit::Pick);
    h.look();
    let at = h.a.composer.view.menu_at.get();
    // (how light the lightest is in a row of the glass, between the box's round corners)
    let row = |h: &Hand, y: f32| (fp::px(at.0 + 30.)..fp::px(at.0 + at.2 - 30.)).map(|x| h.cv.get(x, fp::px(y)) & 0xff).max().unwrap();
    for (n, off) in [0., 60., 1000.].into_iter().enumerate() {
        h.a.composer.view.list.borrow_mut().set(off);
        h.now += Duration::from_millis(16);
        draw(&h.a, &mut h.cv, &h.f, h.now);
        picture(&h.cv, &format!("list-soft-{n}"));
        let ends = [(0..4).map(|i| row(&h, at.1 + i as f32)).max().unwrap(), (1..5).map(|i| row(&h, at.1 + at.3 - i as f32)).max().unwrap()];
        assert!(ends.iter().all(|e| *e < 0x24), "{off}: {ends:x?} at its two ends");
        let inside = (60..(at.3 as i32 - 60)).map(|i| row(&h, at.1 + i as f32)).max().unwrap();
        assert!(inside > 0xe0);
    }
}
