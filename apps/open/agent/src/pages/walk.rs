//! Everything a page draws answers a finger, whatever the Mac at the other end does or does not say, and in whatever order
//! one goes over the pages: each page and each key against five Macs, and long walks with taps, slips, throws, swipes and a
//! line that breaks.
use super::*;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

/// The Mac at the other end.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Mac {
    /// This branch's.
    Ours,
    /// The one from before it (Violet Agent 31): it takes messages, chats and a choice of model, and knows nothing of what
    /// came with `work`, `asks`, `say` and `setting`.
    Old,
    /// It is connected and answers nothing at all.
    Mute,
    /// The old one, three seconds late.
    Slow,
    /// None is there.
    Away,
}
const MACS: [Mac; 5] = [Mac::Ours, Mac::Old, Mac::Mute, Mac::Slow, Mac::Away];

struct Table {
    a: Agent,
    cv: Canvas,
    f: Typography,
    now: Instant,
    t_us: u64,
    mac: Mac,
    sequence: u64,
    /// What the Mac will say, and when.
    due: Vec<(Instant, Value)>,
    asked: Arc<Mutex<Vec<String>>>,
    kept: Option<crate::secure::Session>,
    /// Which of ChatGPT's models our Mac has chosen, and how hard it thinks.
    gpt: (String, String),
}

impl Table {
    fn new(scene: &str, mac: Mac) -> Table {
        let mut a = crate::test_agent();
        assert!(scenes::set(&mut a, scene), "{scene}");
        Self::with(a, mac)
    }
    fn with(mut a: Agent, mac: Mac) -> Table {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let log = asked.clone();
        a.sys_hook = Box::new(move |line| {
            log.lock().unwrap().push(line.into());
            match line {
                "installed" => "tides\t9000\tTide Table\ntea\t100\tTea timer\n".into(),
                "front before" => "ok maps".into(),
                _ => "ok".into(),
            }
        });
        let (tx, rx) = std::sync::mpsc::channel();
        std::mem::forget(rx); // (its other end stays open: what goes out is read from `told`)
        a.link = Some(crate::link::Outbox::from_sender(tx));
        a.focused = true;
        // (nothing goes out of a test)
        a.relay = "http://127.0.0.1:9".into();
        if a.paired() && mac != Mac::Ours {
            (a.mac_tells, a.mac_settings) = (false, None);
        }
        let mut t = Table { a, cv: Canvas::new(720, 1600), f: Typography::load(), now: Instant::now(), t_us: 1_000_000, mac, sequence: 10, due: Vec::new(), asked, kept: None, gpt: ("gpt-6.2-sol".into(), "medium".into()) };
        if mac == Mac::Away {
            t.lose();
        }
        t.settle();
        t
    }

    /// Frames until the page stands. Nothing may move for ever: the phone would draw it for ever.
    fn settle(&mut self) {
        // (a finger may have landed on one of the signs under the keys. While its menu stands every touch is that one's, and one beside it closes it: violet/src/device.rs `over`)
        let view = &mut self.a.composer;
        for keys in [&mut view.keys, &mut view.view.search_keys] {
            if keys.reaches_over() {
                keys.cancel();
            }
        }
        for n in 0.. {
            self.now = Instant::now().max(self.now + Duration::from_millis(66));
            self.hear();
            draw(&self.a, &mut self.cv, &self.f, self.now);
            self.a.step_pages_at(self.now);
            // (what the main loop asks before it draws the whole page again; and the white key of a talk says what it does)
            if !self.a.composer.moving() && motion(&self.a, self.now) != Motion::Whole && self.a.composer.view.stirs.get() & FOOT == 0 && n > 1 {
                return;
            }
            // (four seconds)
            assert!(n < 60, "{:?} never comes to rest ({}): {}", scene(&self.a), self.moving(), self.state());
        }
    }

    /// What moves, for the one who has to find out why.
    fn moving(&self) -> String {
        let (v, edit) = (&self.a.composer.view, &self.a.composer);
        let slides: Vec<usize> = v.slides().iter().enumerate().filter(|(_, s)| s.get().moving()).map(|(i, _)| i).collect();
        let log = edit.log.borrow();
        format!("slides {slides:?}, keyboard {} {}, talk {} at {}, list {}, pour {} (held {:?}, on its way {}, bends {}, poured {}), pulled {}, came {}", edit.kb.get().moving(), edit.kb_on.get() != edit.typing, log.scroll.moving(), log.scroll.offset(), v.list.borrow().moving(), v.pours(), v.pour.get().held, v.pour.get().way.moving(), v.pour.get().bends(), v.poured.get(), v.pulled(), v.came.get().is_some())
    }

    /// The Mac hears what was sent, and says what is due.
    fn hear(&mut self) {
        for said in std::mem::take(&mut self.a.told) {
            let late = Duration::from_secs(if self.mac == Mac::Slow { 3 } else { 0 });
            for answer in self.answers(&said) {
                self.due.push((self.now + late, answer));
            }
        }
        let now = self.now;
        let (due, later): (Vec<_>, Vec<_>) = std::mem::take(&mut self.due).into_iter().partition(|(at, _)| *at <= now);
        self.due = later;
        for (_, v) in due {
            if self.a.session.is_some() {
                self.a.on_json(v);
            }
        }
    }

    fn models(&mut self, selected: &str, request: Option<&str>) -> Value {
        self.sequence += 1;
        let mut v = json!({"t": "chat_models", "selected": selected, "revision": format!("r{}", self.sequence), "sequence": self.sequence, "options": [
            {"id": "local", "label": "Violet", "available": true, "external": false},
            {"id": "codex", "label": "ChatGPT", "available": true, "external": true},
            {"id": "bro", "label": "Bro", "available": false, "external": true, "reason": "Sign in on your Mac"}]});
        if self.mac == Mac::Ours {
            v["options"][1]["models"] = scenes::models();
            v["options"][1]["model"] = self.gpt.0.as_str().into();
            v["options"][1]["level"] = self.gpt.1.as_str().into();
        }
        if let Some(id) = request {
            v["request_id"] = id.into();
        }
        v
    }

    fn answers(&mut self, said: &Value) -> Vec<Value> {
        if matches!(self.mac, Mac::Mute | Mac::Away) {
            return Vec::new();
        }
        let scope = &said["conversation_id"];
        match said["t"].as_str().unwrap_or("") {
            "typed" => vec![
                json!({"t": "typed_status", "message_id": said["message_id"], "conversation_id": scope, "status": "accepted"}),
                json!({"t": "state", "state": "thinking", "conversation_id": scope, "origin": "phone"}),
                json!({"t": "transcript", "who": "agent", "text": "Yes.", "final": true, "message_id": said["message_id"], "conversation_id": scope}),
                json!({"t": "state", "state": "listening", "conversation_id": scope}),
            ],
            "new_conversation" => vec![json!({"t": "conversation_status", "conversation_id": scope, "status": "accepted"})],
            "chat_models" => {
                let now = self.a.models.selected.clone().unwrap_or("local".into());
                vec![self.models(&now, None)]
            }
            "select_chat_model" => {
                if let Some(model) = said["model"].as_str() {
                    self.gpt = (model.into(), said["level"].as_str().unwrap_or("").into());
                }
                vec![self.models(said["id"].as_str().unwrap_or("local"), said["request_id"].as_str())]
            }
            // ---- only ours from here on
            _ if self.mac != Mac::Ours => Vec::new(),
            "say" => vec![json!({"t": "state", "state": "speaking", "origin": "phone"})],
            "setting" => {
                let (awake, ask) = self.a.mac_settings.unwrap_or((true, true));
                vec![json!({"t": "settings", "awake": awake, "ask": ask})]
            }
            "build_stop" | "build_retry" | "build_install" => {
                self.sequence += 1;
                let id = said["id"].as_u64().unwrap_or(7);
                let title = self.a.builds.job(id).map_or("Bigger drops".into(), |j| j.title.clone());
                let stage = match said["t"].as_str() { Some("build_stop") => "stopped", Some("build_retry") => "building", _ => "installed" };
                vec![json!({"t": "builds", "sequence": self.sequence, "builds": [{"id": id, "title": title, "stage": stage}]})]
            }
            "build_plan" => {
                self.sequence += 1;
                vec![json!({"t": "builds", "sequence": self.sequence, "builds": [{"id": said["id"], "title": "Bigger drops", "stage": "building"}]})]
            }
            _ => Vec::new(),
        }
    }

    fn lose(&mut self) {
        if let Some(s) = self.a.session.take() {
            self.kept = Some(s);
        }
        self.a.session = None;
        self.a.on_net(crate::link::Net::PeerDown);
    }
    fn back(&mut self) {
        if self.a.session.is_none() && self.a.paired() && !self.a.rejoin && self.a.invitation.is_none() {
            self.a.relay_up = true;
            self.a.session = self.kept.take();
            if self.a.session.is_some() {
                let mut hello = json!({"t": "hello", "name": "MacBook Air", "typed_status": true});
                if self.mac == Mac::Ours {
                    hello["work"] = 1.into();
                }
                self.a.on_json(hello);
            }
        }
    }

    // ------------------------------------------------------------ the hand

    fn finger(&mut self, from: (f32, f32), by: (f32, f32), steps: usize, ms: u64) {
        self.t_us += 400_000;
        let at = |k: f32| (fp::px(from.0 + by.0 * k), fp::px(from.1 + by.1 * k));
        self.a.touch_down(at(0.).0, at(0.).1, self.t_us, &self.f);
        for i in 1..=steps {
            self.t_us += ms * 1000;
            let (x, y) = at(i as f32 / steps as f32);
            self.a.touch_move(x, y, self.t_us);
            // (a frame lies between two reports, as on the glass)
            self.now = Instant::now().max(self.now + Duration::from_millis(ms.max(8)));
            draw(&self.a, &mut self.cv, &self.f, self.now);
        }
        self.t_us += 8_000;
        assert!(self.a.touch_up(self.t_us), "a page answers its touches itself");
    }

    /// Where a finger finds `hit`: a point of it that nothing else lies over.
    fn place(&self, hit: &Hit) -> Option<(f32, f32)> {
        let v = &self.a.composer.view;
        let boxes: Vec<_> = v.targets.borrow().iter().filter(|t| t.hit == *hit).map(|t| t.at).collect();
        boxes.iter().rev().find_map(|&(x, y, w, h)| {
            [0.5, 0.25, 0.75, 0.1, 0.9].iter().flat_map(|&v| [0.5, 0.25, 0.75, 0.1, 0.9].map(|u| (u, v))).map(|(u, v)| (x + w * u, y + h * v)).find(|&(x, y)| v.at(x, y).as_ref() == Some(hit))
        })
    }
    /// Every key that is drawn: no ground, no list, no keyboard.
    fn keys(&self) -> Vec<Hit> {
        let mut out: Vec<Hit> = Vec::new();
        for t in self.a.composer.view.targets.borrow().iter() {
            if !matches!(t.hit, Hit::Beside | Hit::Nothing | Hit::Keys | Hit::Rolls(_)) && !out.contains(&t.hit) {
                out.push(t.hit.clone());
            }
        }
        // (under a menu or a pop-up is what one cannot touch)
        out.retain(|h| self.place(h).is_some() || !self.a.composer.view.over());
        out
    }
    fn tap(&mut self, hit: &Hit) {
        let Some(at) = self.place(hit) else { panic!("{hit:?} cannot be touched; what can be: {:?}; {}", self.keys(), self.state()) };
        self.a.composer.view.done.clear();
        self.finger(at, (0., 0.), 0, 0);
        // (the picture that pours has the finger itself: that it goes over is seen in the state)
        if *hit != Hit::Pour {
            assert_eq!(self.a.composer.view.done.first(), Some(hit), "the tap at {at:?} on {:?} was lost", scene(&self.a));
        }
    }

    /// Everything one could see or hear change.
    fn state(&self) -> String {
        let (a, v) = (&self.a, &self.a.composer.view);
        let edit = &a.composer;
        format!(
            "works={} {:?} {:?} {:?} hard={:?} back={} draft={:?} typing={} dictating={} note={:?} find={}{:?} once={} left={:?} out={:?} voice={}{} rejoin={} camera={}{} picture={} about={:?} model={:?}/{} lines={} waits={} saying={:?} settings={:?} offer={:?} paired={} stopped={} error={:?} models={:?} pour={:.1}{} builds={:?} chats={} going={} speaking={} {:?} finishing={}",
            v.works.borrow().open(), scene(a), v.menu, v.float, v.hard.borrow().how(), v.back.len(), edit.draft, edit.typing, edit.dictation.is_some(), edit.message, v.seeking, v.search, v.at_once, v.left, v.outcome, a.home_session, a.muted, a.rejoin, a.scanning.is_some(),
            a.photo.is_some(), v.picture.is_some(), v.about, a.models.now(), a.models.pending(), a.lines.len(), a.chat.pending.len(), a.saying.is_some(), a.mac_settings, a.staged_offer.as_ref().map(|o| (o.state.clone(), o.accepted)),
            a.paired(), a.stopped, a.chat.error, a.models.error, v.pour.get().way.value(), v.pour.get().way.moving(), a.builds.live().iter().map(|j| (j.id, j.waits, j.doing())).collect::<Vec<_>>(), a.chats.list.len(), a.chat.conversation, a.speaking, a.activity, edit.dictation.as_ref().is_some_and(|d| d.finishing)
        )
    }
    fn sys(&self) -> usize {
        self.asked.lock().unwrap().iter().filter(|l| l.starts_with("open") || l.starts_with("set") || l.starts_with("power")).count()
    }
}

/// What may be touched and changes nothing, because it is so already.
fn already(t: &Table, hit: &Hit) -> bool {
    match hit {
        Hit::Field => t.a.composer.typing,
        Hit::Search => t.a.composer.view.seeking,
        Hit::When(once) => t.a.composer.view.at_once == *once,
        // (in the middle of the slider is the level it says)
        Hit::Level => true,
        Hit::Choose(c) => t.a.models.now().is_some_and(|n| n.who == c.who && (c.model.is_none() || n.model == c.model) && (c.level.is_none() || n.level == c.level)),
        Hit::Side(new) => (t.a.composer.view.pour.get().way.value() > 0.5) == *new,
        // (the text lies in the clipboard: a tick, and the phone's edge says it)
        Hit::Copy(_) => true,
        // (the camera takes the picture when it has one)
        Hit::Shoot => true,
        _ => false,
    }
}

/// Every key of every page, with every Mac: it can be touched, the touch is not lost, and something comes of it. That it did
/// may never depend on the Mac: it is asked right after the lift, before anybody could have answered.
#[test]
fn every_key_that_is_drawn_does_something_whatever_the_mac_says() {
    let _look = studio();
    let mut dead = Vec::new();
    for scene_ in scenes::ALL {
        for mac in MACS {
            let keys = Table::new(scene_, mac).keys();
            // (a pop-up that only tells goes with a touch beside it)
            assert!(!keys.is_empty() || Table::new(scene_, mac).place(&Hit::Beside).is_some(), "{scene_}, {mac:?}: nothing to touch");
            for hit in keys {
                let mut t = Table::new(scene_, mac);
                // (what an animation had to bring, such as the picture that pours by itself, is there)
                if t.place(&hit).is_none() {
                    dead.push(format!("{scene_}, {mac:?}: {hit:?} is covered"));
                    continue;
                }
                let (before, sys) = (t.state(), t.sys());
                let was_so = already(&t, &hit);
                t.tap(&hit);
                // (that something went to the Mac is nothing one could see)
                let at_once = t.state() != before || t.sys() != sys;
                if !at_once && !was_so {
                    dead.push(format!("{scene_}, {mac:?}: {hit:?} does nothing"));
                }
                t.settle();
                // a new chat is the empty first page, whatever stood there
                if matches!(hit, Hit::New | Hit::Begin) && !(t.place(&Hit::Tip(0)).is_some() && t.a.lines.is_empty()) {
                    dead.push(format!("{scene_}, {mac:?}: {hit:?} does not lead to an empty first page: {}", t.state()));
                }
            }
            // and so does the one in the menu of the plus
            let mut t = Table::new(scene_, mac);
            if t.place(&Hit::Plus).is_some() {
                t.tap(&Hit::Plus);
                t.settle();
                t.tap(&Hit::Begin);
                t.settle();
                if t.place(&Hit::Tip(0)).is_none() || !t.a.lines.is_empty() {
                    dead.push(format!("{scene_}, {mac:?}: New chat in the menu does not lead to an empty first page: {}", t.state()));
                }
            }
        }
    }
    assert!(dead.is_empty(), "{} dead keys:\n{}", dead.len(), dead.join("\n"));
}

/// Numbers that are the same on every run.
struct Dice(u64);
impl Dice {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % n.max(1)
    }
    fn point(&mut self) -> (f32, f32) {
        (4. + self.below(352) as f32, 40. + self.below(752) as f32)
    }
}

impl Table {
    fn seen(&self) -> bool {
        self.a.paired()
    }

    /// Something a person, a Mac or the line does next. What it was, for the one who has to find out why.
    fn step(&mut self, dice: &mut Dice) -> String {
        match dice.below(100) {
            0..=57 => {
                let mut keys = self.keys();
                if self.place(&Hit::Beside).is_some() {
                    keys.push(Hit::Beside);
                }
                if keys.is_empty() {
                    return "nothing to touch".into();
                }
                let hit = keys.swap_remove(dice.below(keys.len()));
                self.tap(&hit);
                format!("tap {hit:?}")
            }
            58..=63 => {
                let at = dice.point();
                self.finger(at, (0., 0.), 0, 0);
                format!("tap at {at:?}")
            }
            64..=73 => {
                let (at, dy) = (dice.point(), [-19., -12., 12., 26.][dice.below(4)]);
                self.finger(at, (3., dy), 4, 12);
                format!("slip at {at:?} by {dy}")
            }
            74..=80 => {
                let (at, dy) = (dice.point(), [-420., -160., 160., 420.][dice.below(4)]);
                self.finger(at, (0., dy), 5, 9);
                format!("throw at {at:?} by {dy}")
            }
            81..=84 => {
                let y = 100. + dice.below(600) as f32;
                self.finger((6., y), ([220., 40.][dice.below(2)], 4.), 6, 10);
                format!("swipe back at {y}")
            }
            85..=88 => {
                for _ in 0..4 {
                    let at = (10. + dice.below(340) as f32, 545. + dice.below(210) as f32);
                    self.finger(at, (0., 0.), 0, 0);
                }
                "four letters".into()
            }
            89..=91 if self.mac != Mac::Away => {
                if self.a.session.is_some() { self.lose() } else { self.back() }
                "the line".into()
            }
            92..=94 if self.a.session.is_some() && self.mac != Mac::Mute => {
                self.sequence += 1;
                let stage = ["queued", "building", "ready", "installing", "installed", "failed"][dice.below(6)];
                let id = 7 + dice.below(3) as u64;
                let mut row = json!({"id": id, "title": "Bigger drops", "stage": stage});
                if self.mac == Mac::Ours {
                    row["waits"] = (stage == "ready").into();
                    row["steps"] = json!([{"text": "Read how it is drawn", "s": 9}]);
                }
                self.a.on_json(json!({"t": "builds", "sequence": self.sequence, "builds": [row]}));
                format!("a build is {stage}")
            }
            95..=96 => {
                crate::agent_focus_lost(&mut self.a);
                crate::agent_focus_gained(&mut self.a);
                "gone and back".into()
            }
            n => {
                for _ in 0..n / 9 {
                    self.now += Duration::from_secs(2);
                    self.hear();
                    self.a.step_pages_at(self.now);
                }
                "time goes by".into()
            }
        }
    }

    /// What the owner did on the phone on 25 December: a new chat, a new app, another idea, an app to change, something
    /// typed, and away from there again.
    fn a_new_chat_and_an_app_to_change(&mut self) {
        for n in 0.. {
            match scene(&self.a) {
                Scene::Talk if !self.a.composer.view.over() && !self.a.home_session && self.a.composer.dictation.is_none() => break,
                _ if self.a.composer.view.over() => self.tap(&Hit::Beside),
                Scene::Talk if self.a.composer.dictation.is_some() => self.tap(&Hit::Drop),
                // (she is stopped first, if she says something)
                Scene::Talk => self.tap(if self.place(&Hit::End).is_some() { &Hit::End } else { &Hit::Stop }),
                _ => self.tap(&Hit::Back),
            }
            self.settle();
            assert!(n < 12, "no way back to the talk: {}", self.state());
        }
        self.tap(&Hit::Plus);
        self.settle();
        self.tap(&Hit::Begin);
        self.settle();
        assert!(self.a.lines.is_empty() && self.a.composer.draft.is_empty() && !self.a.composer.typing, "a new chat is empty: {}", self.state());
        self.tap(&Hit::Tip(1));
        self.settle();
        assert_eq!((scene(&self.a), self.a.composer.typing), (Scene::Wish, true));
        self.tap(&Hit::Back);
        self.settle();
        for (hit, there) in [(Hit::Chats, Scene::Chats), (Hit::Mac, Scene::Mac)] {
            self.tap(&hit);
            self.settle();
            assert_eq!(scene(&self.a), there);
            self.tap(&Hit::Back);
            self.settle();
        }
        for _ in 0..2 {
            self.tap(&Hit::Plus);
            self.settle();
            self.tap(&Hit::Change);
            self.settle();
            self.tap(&Hit::App("tides".into()));
            self.settle();
            assert_eq!(super::tests::about(&self.a), Some(("tides".into(), "Tide Table".into())));
            assert!(self.place(&Hit::Untag).is_some(), "it can be taken out again");
            let was = self.a.composer.draft.len();
            // (a letter, and with it the field grows or not: its keys are there all the same)
            self.finger((180., 625.), (0., 0.), 0, 0);
            self.settle();
            assert!(self.a.composer.draft.len() > was, "{:?}", self.a.composer.draft);
        }
        let sent = self.a.lines.len();
        self.tap(&Hit::Go);
        self.settle();
        assert!(self.a.lines.len() > sent && self.a.composer.draft.is_empty(), "sent, or kept for later: {}", self.state());
    }
}

/// Long ways over the pages in any order. After each step all that is drawn can be touched, nothing moves for ever, and at the
/// end of each way a new chat and an app to change go through, whatever happened before.
#[test]
fn however_one_goes_over_the_pages_everything_can_be_touched() {
    let _look = studio();
    for (m, mac) in MACS.into_iter().enumerate() {
        for from in ["talk", "build", "mac"] {
            let mut dice = Dice(25_122_026 + 1000 * m as u64 + from.len() as u64);
            let mut t = Table::new(from, mac);
            let mut way: Vec<String> = Vec::new();
            for n in 0..70 {
                // (a panic in here is told with the way that led to it)
                let did = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let did = t.step(&mut dice);
                    t.settle();
                    // (a page that pairs has nothing that could float over it)
                    assert!(!(t.a.composer.view.over() && matches!(scene(&t.a), Scene::Scan | Scene::Show | Scene::First | Scene::Joining | Scene::Paired | Scene::Photo)), "something stands over a page that does not draw it: {}", t.state());
                    let covered: Vec<Hit> = t.keys().into_iter().filter(|h| t.place(h).is_none()).collect();
                    assert!(covered.is_empty(), "{covered:?} cannot be touched after {did}: {}", t.state());
                    if n % 23 == 22 && t.seen() && !t.a.rejoin && t.a.invitation.is_none() {
                        t.a_new_chat_and_an_app_to_change();
                    }
                    did
                }));
                match did {
                    Ok(did) => way.push(did),
                    Err(_) => panic!("{mac:?} from {from}, step {n}, after {:#?}", &way[way.len().saturating_sub(12)..]),
                }
                if !t.seen() {
                    t = Table::new(from, mac);
                }
            }
        }
    }
}

/// (28 December) What is looked for over the chats has a caret of its own, as the field has: a held space bar leads it, a letter is written where it stands, two taps take a word, and the cross clears it all.
#[test]
fn what_is_looked_for_has_a_caret_of_its_own() {
    let _look = studio();
    let mut t = Table::new("chats", Mac::Ours);
    t.tap(&Hit::Search);
    t.settle();
    assert!(t.a.composer.view.seeking);
    "tide table".chars().for_each(|c| t.a.page_key(Key::Char(c)));
    t.settle();
    // on the space bar, for as long as it takes; to the left; up
    let (x, y) = (180.0, violet::keyboard::TOP as f32 / fp::SCALE + 211.0);
    t.t_us += 400_000;
    t.a.touch_down(fp::px(x), fp::px(y), t.t_us, &t.f);
    let began = Instant::now();
    while began.elapsed() < Duration::from_millis(650) {
        t.now = Instant::now();
        t.a.tick_keys(t.now);
        t.a.step_pages_at(t.now);
        std::thread::sleep(Duration::from_millis(8));
    }
    for n in 1..=10 {
        t.t_us += 16_000;
        t.a.touch_move(fp::px(x - 4.0 * n as f32), fp::px(y), t.t_us);
        t.now = Instant::now();
        t.a.step_pages_at(t.now);
        draw(&t.a, &mut t.cv, &t.f, t.now);
    }
    t.t_us += 8_000;
    t.a.touch_up(t.t_us);
    let began = Instant::now();
    while began.elapsed() < Duration::from_millis(200) {
        t.now = Instant::now();
        t.a.tick_keys(t.now);
        t.a.step_pages_at(t.now);
        std::thread::sleep(Duration::from_millis(8));
    }
    t.settle();
    assert_eq!(t.a.composer.view.search, "tide table", "it writes nothing");
    t.a.page_key(Key::Char('x'));
    let at = t.a.composer.view.search.find('x').unwrap();
    assert!(at > 0 && at < 9, "{at}");
    t.settle();
    t.tap(&Hit::Clear);
    t.settle();
    assert!(t.a.composer.view.search.is_empty() && t.a.composer.view.seeking);
}
