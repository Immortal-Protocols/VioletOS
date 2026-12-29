//! The talking page as it is seen and touched: the words under her ring, the bar at its foot, the white key. (The way to it and back: ways.rs.)
//! With AGENT_SCREEN_OUT its states become pictures (`talk-…`), to be laid beside the design's, and what is said a film (`film-said-…`).
use super::feel::Drew;
use super::tests::{picture, sent, with_mac, Hand};
use super::*;
use serde_json::json;
use std::f32::consts::TAU;
use std::sync::mpsc::Receiver;

/// Where the middle of what is said stands; or where the first line of it begins, from the column on (`fp.talk` = column); and how high each line is.
const MIDDLE: f32 = 429.;
const TOP: f32 = 384.;
const LINE: f32 = 30.;
/// The column every line begins on, and where it ends at the latest.
const LEFT: f32 = 24.;
const RIGHT: f32 = 336.;

/// (464) Violet is opened from the phone's top edge, which by then shows nothing but black: her ring comes by itself where it stands, softly and never larger than it is, and
/// then what is said and the bar. Whoever comes back to that page finds it as it was; and one goes there from the chat as before.
#[test]
fn opened_from_the_top_edge_her_ring_comes_by_itself() {
    let _look = studio();
    let (mut h, ..) = with_mac();
    h.a.say_line(true, "Why is my battery low?".into());
    h.look();
    let word = |a: &mut Agent, word: &'static str| a.sys_hook = Box::new(move |c| if c == "get ui.agent" { word.into() } else { "ok".into() });
    crate::agent_focus_lost(&mut h.a);
    h.a.on_json(json!({"t": "transcript", "who": "user", "text": "Make it darker", "final": false}));
    crate::agent_focus_gained(&mut h.a);
    word(&mut h.a, "talk");
    h.a.led_by_settings();
    // how bright the ring's square is, and what is under it
    let light = |cv: &Canvas, x: std::ops::Range<i32>, y: std::ops::Range<i32>| -> u64 { y.flat_map(|y| x.clone().map(move |x| (x, y))).map(|(x, y)| u64::from(cv.get(x, y) & 0xff)).sum() };
    let (mut ring, mut rest, mut boxes) = (Vec::new(), Vec::new(), Vec::new());
    for n in 0..50 {
        h.now += Duration::from_millis(16);
        draw(&h.a, &mut h.cv, &h.f, h.now);
        if n % 4 == 0 {
            picture(&h.cv, &format!("film-opens-{:02}", n / 4));
        }
        // (as wide as nearly all of its dust lies: a single grain comes and goes as it likes)
        let mut lit: Vec<i32> = (284..744).flat_map(|y| (120..600).map(move |x| (x, y))).filter(|&(x, y)| h.cv.get(x, y) & 0xff > 0x60).map(|p| p.0).collect();
        lit.sort_unstable();
        boxes.push(lit.get(lit.len() * 97 / 100).unwrap_or(&0) - lit.get(lit.len() * 3 / 100).unwrap_or(&0));
        ring.push(light(&h.cv, 100..620, 314..724));
        rest.push(light(&h.cv, 0..720, 724..1600));
        assert_eq!(light(&h.cv, 0..720, 70..300), 0, "frame {n}: nothing else is there");
    }
    let (all, under) = (*ring.last().unwrap(), *rest.last().unwrap());
    assert!(ring[0] < all / 10 && rest[0] == 0, "it begins out of the black: {} of {all}, {}", ring[0], rest[0]);
    assert!(ring[14] > all * 3 / 5 && rest[12] == 0 || rest[12] < under / 4, "the ring first: {ring:?} {rest:?}");
    assert!(boxes[6..].windows(2).all(|w| w[1] + 12 >= w[0]), "it gets a little larger as it comes: {boxes:?}");
    assert!(!moves(&h.a) && h.there(&Hit::End));
    // gone home and back: it stands
    crate::agent_focus_lost(&mut h.a);
    crate::agent_focus_gained(&mut h.a);
    h.a.led_by_settings();
    draw(&h.a, &mut h.cv, &h.f, h.now);
    assert!(!moves(&h.a) && light(&h.cv, 0..720, 724..1600) > under / 2);
}

/// (26 December, the owner: "when you open the agent via the power button and slide to open it I would like to land instantly on the chat".) The power key is held over another
/// app: the talk begins, and what is slid in is the chat, drawn before anybody sees it, with its field; nothing asks, nothing comes and nothing goes. What one says stands in
/// the field until it is understood, then in a tile of its own; the white key leads to the page one talks on; a touch on the field ends it and keeps what was said.
#[test]
fn slid_in_with_the_power_key_one_is_in_the_chat_at_once() {
    let _look = studio();
    for talked in [true, false] {
        let (mut h, rx, mut mac) = with_mac();
        h.a.composer.view.go(Page::Mac);
        h.look();
        crate::agent_focus_lost(&mut h.a);
        if talked {
            h.a.lines = vec![(true, "Why is my battery low?".into()), (false, "Maps was open for two hours.".into())];
        }
        assert!(!std::mem::take(&mut h.a.behind));
        h.a.handle_agent_cmd("talk");
        assert!(std::mem::take(&mut h.a.behind), "it is drawn at once, though nobody looks");
        stand(&h.a);
        draw(&h.a, &mut h.cv, &h.f, h.now);
        let seen = h.cv.px.to_vec();
        crate::agent_focus_gained(&mut h.a);
        h.a.led_by_settings();
        draw(&h.a, &mut h.cv, &h.f, h.now);
        picture(&h.cv, if talked { "slid-in" } else { "slid-in-empty" });
        assert!(seen.iter().zip(&h.cv.px).all(|(a, b)| a == b), "what one lands on is what was slid in");
        assert!(!moves(&h.a) && scene(&h.a) == Scene::Talk);
        assert!(h.there(&Hit::Field) && h.there(&Hit::Go) && !h.there(&Hit::End) && !h.there(&Hit::Tip(0)), "the chat and its field");
        // what is said comes into the field, and goes to its place in the talk as it is understood
        for words in ["What is", "What is on today"] {
            h.a.on_json(json!({"t": "transcript", "who": "user", "text": words, "final": false}));
            for _ in 0..30 {
                h.frame(16);
            }
        }
        assert_eq!(h.a.composer.view.field.borrow().words().map(|w| w.0), Some(4));
        picture(&h.cv, if talked { "slid-in-says" } else { "slid-in-empty-says" });
        let before = h.a.lines.len();
        h.a.on_json(json!({"t": "transcript", "who": "user", "text": "What is on today?", "final": true}));
        for n in 0..40 {
            h.frame(16);
            if n % 4 == 1 {
                picture(&h.cv, &format!("film-slid-{talked}-{:02}", n / 4));
            }
        }
        assert_eq!((h.a.lines.len(), h.a.lines.last().unwrap().1.as_str(), h.a.composer.draft.as_str()), (before + 1, "What is on today?", ""));
        assert_eq!(h.a.composer.view.field.borrow().words().map(|w| w.0), Some(0), "the field is free again, and hears");
        // a touch on the field: one writes on with what was said
        h.a.on_json(json!({"t": "transcript", "who": "user", "text": "And tomorrow", "final": false}));
        h.look();
        drain(&rx, &mut mac);
        h.tap(Hit::Field);
        assert_eq!((h.a.composer.draft.as_str(), h.a.composer.typing, h.a.home_session), ("And tomorrow", true, false));
        assert!(sent(&rx, &mut mac, "mic").iter().any(|m| m["end"] == true));
    }
    // the white key: the page one talks on, and the talk goes on there
    let (mut h, ..) = with_mac();
    crate::agent_focus_lost(&mut h.a);
    h.a.handle_agent_cmd("talk");
    crate::agent_focus_gained(&mut h.a);
    h.look();
    h.tap(Hit::Go);
    assert!(h.a.home_session && !h.a.muted && h.there(&Hit::End));
    // held while Violet is in front, it is that page as before
    h.tap(Hit::End);
    h.a.handle_agent_cmd("talk");
    h.look();
    assert!(h.there(&Hit::End));
}
fn drain(rx: &Receiver<Vec<u8>>, mac: &mut crate::secure::Session) {
    sent(rx, mac, "");
}

struct Talk {
    h: Hand,
    rx: Receiver<Vec<u8>>,
    mac: crate::secure::Session,
    turn: u64,
}
impl Talk {
    /// One has just begun to talk, and nothing was said yet.
    fn new() -> Talk {
        let (mut h, rx, mac) = with_mac();
        h.a.on_json(json!({"t": "hello", "work": 1, "turns": 1}));
        h.tap(Hit::Go);
        Talk { h, rx, mac, turn: 0 }
    }
    fn told(&mut self, kind: &str) -> usize {
        sent(&self.rx, &mut self.mac, kind).len()
    }
    /// Frames as the main loop draws them, each looked at (`Hand::frame`: it is what the whole page would be).
    fn go(&mut self, ms: u64) {
        for _ in 0..ms / 16 {
            self.frame();
        }
    }
    fn frame(&mut self) -> Drew {
        self.h.a.follow_voice(self.h.now + Duration::from_millis(16));
        self.h.frame(16)
    }
    fn hears(&mut self, text: &str) {
        self.h.a.on_json(json!({"t": "transcript", "who": "user", "text": text, "final": false}));
    }
    fn heard(&mut self, text: &str) {
        self.turn += 1;
        self.h.a.on_json(json!({"t": "transcript", "who": "user", "text": text, "final": true, "turn": self.turn}));
    }
    fn thinks(&mut self) {
        self.turn += 1;
        self.h.a.on_json(json!({"t": "state", "state": "thinking", "turn": self.turn}));
    }
    /// She says it, all of it in so many seconds.
    fn says(&mut self, text: &str, secs: usize) {
        self.turn += 1;
        let (turn, seg, samples, start) = (self.turn, self.turn as u32, 24_000 * secs, self.h.now);
        let a = &mut self.h.a;
        a.on_json(json!({"t": "state", "state": "speaking", "origin": "phone", "turn": turn}));
        a.on_json(json!({"t": "voice", "turn": turn, "seg": seg, "text": text}));
        a.said.sound(seg, samples);
        a.said.end(seg);
        a.line.lock().unwrap().push(seg, 0, samples as _, start, start + Duration::from_secs(secs as u64));
        (a.speaking, a.out_level) = (true, 0.6);
    }
    /// The Mac has heard of the stop.
    fn stopped(&mut self) {
        self.h.a.on_json(json!({"t": "stopped", "turn": self.turn}));
        self.h.a.on_json(json!({"t": "audio", "ctl": {"type": "stop"}}));
    }
    /// A finger, down for as long as a tap takes.
    fn touch(&mut self, (x, y): (f32, f32)) {
        self.h.t_us += 400_000;
        self.h.a.touch_down(fp::px(x), fp::px(y), self.h.t_us, &self.h.f);
        self.h.keeps_up();
        self.go(64);
        self.h.lift();
    }
    fn came(&self) -> usize {
        self.h.a.composer.view.speaks.borrow().came()
    }
    /// The lines of what is said, as they are on the glass: where the ink of each begins and ends, points. (Nothing else there is as bright.)
    fn lines(&self) -> Vec<(f32, f32)> {
        let cv = &self.h.cv;
        // (thin stems between two pixels are grey: where a line ends in the middle is asked of them, too)
        let (top, room, bright) = if fp::look().is("talk", "column") {
            // (the yes to what she proposes stands where the last two would)
            (TOP, if self.h.there(&Hit::BuildIt) { 7 } else { 9 }, 0xa8)
        } else {
            let rows = self.h.a.composer.view.speaks.borrow().rows();
            (MIDDLE - LINE * rows as f32 / 2., rows, 0x60)
        };
        (0..room).map(|n| fp::px(top + LINE * n as f32)).filter_map(|top| {
            let lit = |x: &i32| (top + 12..top + 48).any(|y| cv.get(*x, y) & 0xff > bright);
            Some(((0..720).find(lit)? as f32 / 2., ((0..720).rev().find(lit)? + 1) as f32 / 2.))
        }).collect()
    }
    /// It is at rest, in so many lines that are clear, each of them in the middle of the page; or on the column of her words.
    fn stands(&self, lines: usize) {
        let is = self.lines();
        assert_eq!((is.len(), self.h.a.composer.view.stirs.get() & WORDS), (lines, 0), "{is:?}");
        if fp::look().is("talk", "column") {
            // (a letter has a little room of its own at its left)
            assert!(is.iter().all(|(l, r)| (LEFT..LEFT + 4.5).contains(l) && *r <= RIGHT), "each begins on the column: {is:?}");
        } else {
            assert!(is.iter().all(|(l, r)| ((l + r) / 2. - 180.).abs() < 2.5 && *l >= LEFT && *r <= RIGHT), "each stands in the middle: {is:?}");
        }
    }
    /// How white the white key is where it is least so, round its sign and near its edge.
    fn white(&self) -> (u32, u32) {
        let least = |r: f32| (0..48).map(|n| n as f32 * TAU / 48.).map(|a| self.h.cv.get(fp::px(300. + r * a.cos()), fp::px(718. + r * a.sin())) & 0xff).min().unwrap();
        (least(16.), least(26.5))
    }
}

const SAYS: &str = "A tide table for your beach, with a curve of the day. I will build it now, it takes about four minutes. Shall it also wake you before high water? It rings half an hour before, and only when you are near the sea. On other days it stays quiet, and the curve stands on its tile. You can change the beach whenever you like.";

/// In the middle, as the phone comes, three lines and then the next; or from the column on for whoever has that from the OS Store (`fp.talk` = column): every line that rests stands where it should, hers and yours, and what is drawn of the page
/// as one glides or goes is what all of it would be (`Hand::frame` compares them). AGENT_STORE=DIR writes DIR/middle.ppm and DIR/left.ppm for the OS Store's page (tools/osstore_pictures.py).
#[test]
fn the_words_of_a_talk_can_stand_in_the_middle_or_at_the_left() {
    let _look = studio();
    for (talk, picture) in [("column", "left"), ("middle", "middle")] {
        fp::look::put_on("talk", talk);
        let mut t = Talk::new();
        for (text, lines) in [("Make", 1), ("Make me an app", 1), ("Make me an app that shows when the tide comes in", 2)] {
            t.hears(text);
            t.go(1_900);
            t.stands(lines);
        }
        t.heard("Make me an app that shows when the tide comes in.");
        t.thinks();
        t.go(1_400);
        t.stands(2);
        let words: Vec<&str> = SAYS.split(' ').collect();
        // (as many as fill three lines)
        t.says(&words[..if talk == "column" { 31 } else { 20 }].join(" "), 5);
        t.go(7_200);
        t.stands(if talk == "column" { t.h.a.composer.view.speaks.borrow().rows() } else { 3 });
        if let Ok(dir) = std::env::var("AGENT_STORE") {
            let mut ppm = format!("P6 {} {} 255\n", t.h.cv.w, t.h.cv.h).into_bytes();
            ppm.extend(t.h.cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
            std::fs::write(format!("{dir}/{picture}.ppm"), ppm).unwrap();
        }
    }
}

/// Every state of the page, one after the other: each line of what is said stands in the middle, never more than three of them, and the bar is there.
#[test]
fn the_talking_page_in_all_its_states() {
    let _look = studio();
    let mut t = Talk::new();
    let show = |t: &Talk, name: &str| picture(&t.h.cv, &format!("talk-{name}"));
    t.stands(0);
    show(&t, "0-nothing-said");
    t.h.a.level = 0.7;
    for (name, text, lines) in [("1-one-word", "Make", 1), ("2-one-line", "Make me an app", 1), ("3-two-lines", "Make me an app that shows when the tide comes in", 2)] {
        t.hears(text);
        t.go(1_700);
        t.stands(lines);
        show(&t, name);
    }
    // she thinks: what was said stands, and the white key stops her
    t.h.a.level = 0.;
    t.heard("Make me an app that shows when the tide comes in.");
    t.thinks();
    t.go(1_400);
    t.stands(2);
    assert!(t.h.there(&Hit::Stop) && !t.h.there(&Hit::End));
    show(&t, "4-thinks");
    // she says it, a word at a time
    let words: Vec<&str> = SAYS.split(' ').collect();
    for (name, n, lines) in [("5-says-one-word", 1, 1), ("6-says-three-lines", 17, 3), ("7-says-the-next", 30, 3), ("8-says-all", words.len(), 0)] {
        t.says(&words[..n].join(" "), n.div_ceil(6));
        t.go(1_000 * n.div_ceil(6) as u64 + 1_600);
        assert_eq!(t.came(), n);
        let rows = t.h.a.composer.view.speaks.borrow().rows();
        assert!((1..=3).contains(&rows) && (lines == 0 || rows == lines), "{name}: {rows}");
        t.stands(rows);
        show(&t, name);
    }
    t.h.a.speaking = false;
    t.h.a.on_json(json!({"t": "state", "state": "listening", "turn": t.turn}));
    // the microphone off
    t.heard("Make me an app that shows when the tide comes in.");
    t.touch((60., 718.));
    t.go(2_600);
    assert!(t.h.a.muted && t.h.a.home_session && t.h.a.composer.view.stirs.get() == 0);
    t.stands(2);
    show(&t, "9-off");
    t.touch((60., 718.));
    t.go(600);
    assert!(!t.h.a.muted);
    // what she proposes: the yes to it stands over the bar, and nothing of what she says is under it
    for (name, n, lines) in [("10-build-it", 11, 2), ("11-build-it-long", words.len(), 0)] {
        t.heard("Make me one");
        t.go(300);
        t.h.a.on_json(json!({"t": "transcript", "who": "agent", "text": words[..n].join(" "), "final": true, "turn": t.turn, "plan": {"id": 7, "title": "Tide Table", "steps": ["Draw the curve"], "minutes": 4}}));
        t.go(if lines == 2 { 4_000 } else { 16_000 });
        let rows = t.h.a.composer.view.speaks.borrow().rows();
        assert!((1..=3).contains(&rows) && (lines == 0 || rows == lines), "{name}: {rows}");
        t.stands(rows);
        let yes = t.h.a.composer.view.target(&Hit::BuildIt).unwrap();
        assert!(yes.1 >= MIDDLE + LINE * 1.5 + 12. && yes.1 + yes.3 <= 682. - 12. && (yes.0 + yes.2 / 2. - 180.).abs() < 0.6, "{yes:?}");
        assert!(t.h.there(&Hit::End) && t.h.there(&Hit::Mute));
        show(&t, name);
    }
}

/// The next word comes, hers or one's own: whatever stands already is the same from the first picture to the last, dot for dot, and the word comes where it will stand. (For whoever has the column from the
/// OS Store; it was the phone's own from 27 December, the owner: "it moves too much and not soft", to the 28th.)
#[test]
fn nothing_that_stands_moves_as_the_next_word_comes() {
    let _look = studio();
    fp::look::put_on("talk", "column");
    let mut t = Talk::new();
    // (what is said, on lines so far right; the ring and its dust are above it)
    let part = |t: &Talk, right: f32, lines: usize| -> Vec<u32> { (fp::px(TOP)..fp::px(TOP + LINE * lines as f32)).flat_map(|y| (0..fp::px(right)).map(move |x| (x, y))).map(|(x, y)| t.h.cv.get(x, y)).collect() };
    let mut film = |t: &mut Talk, frames: usize, right: f32, lines: usize, what: &str| {
        let stood = part(t, right, lines);
        for n in 0..frames {
            t.frame();
            assert!(part(t, right, lines) == stood, "{what}, picture {n}: something that stood is another one");
        }
    };
    t.hears("Make me an app that");
    t.heard("Make me an app that");
    t.go(1_200);
    t.stands(1);
    let ends = t.lines()[0].1;
    // (a word is five points out of focus at first, and lies a little over the one before it; the space between them is six)
    t.heard("Make me an app that shows");
    film(&mut t, 40, ends - 8., 1, "the next word");
    t.stands(1);
    let ends = t.lines()[0].1;
    t.heard("Make me an app that shows when the tide");
    film(&mut t, 60, ends + 1., 1, "a line of its own");
    t.stands(2);
    // she says it, slowly
    t.says("A tide table for your beach", 6);
    let mut stood = 0;
    for _ in 0..460 {
        let (before, was) = (t.came(), t.h.a.composer.view.stirs.get() & WORDS);
        let lines = t.lines();
        t.frame();
        if was == 0 && t.came() > before && before > 0 {
            stood += 1;
            assert_eq!(t.lines()[0].0, lines[0].0);
        }
    }
    assert!(stood >= 4 && t.came() == 6, "{stood} of them came after a rest");
    t.stands(1);
}

/// There is room for nine lines. With the tenth all of them go up once, by one line and never back, under her ring and not over it: the first one is softly out of sight before it comes
/// there, and the new word comes when they have nearly gone.
#[test]
fn more_lines_than_there_is_room_for_go_softly_out_of_sight() {
    let _look = studio();
    fp::look::put_on("talk", "column");
    let mut t = Talk::new();
    let words: Vec<&str> = SAYS.split(' ').collect();
    t.says(&words[..52].join(" "), 2);
    t.go(3_600);
    assert_eq!(t.h.a.composer.view.speaks.borrow().rows(), 9);
    t.stands(9);
    let light = |t: &Talk, from: f32, to: f32| -> u64 { (fp::px(from)..fp::px(to)).flat_map(|y| (40..700).map(move |x| (x, y))).map(|(x, y)| u64::from(t.h.cv.get(x, y) & 0xff)).sum() };
    let (first, under) = (light(&t, TOP, TOP + LINE), light(&t, TOP + LINE * 9., 680.));
    // (she goes on, and a tenth line begins)
    t.says(&words[..56].join(" "), 2);
    let mut up = Vec::new();
    for n in 0..200 {
        t.frame();
        up.push(t.h.a.composer.view.speaks.borrow().up());
        // (between her ring and the first line there is only her dust: a grain here and there)
        assert!(light(&t, 366., TOP - 1.) < first / 12, "picture {n}: words over their room");
        assert!(light(&t, TOP + LINE * 9., 680.) <= under + 400, "picture {n}: or under it");
    }
    assert!(up.windows(2).all(|w| w[1] >= w[0] && w[1] - w[0] < 4.), "one movement, up: {up:?}");
    assert!((up.last().unwrap() - LINE * (t.h.a.composer.view.speaks.borrow().rows() - 9) as f32).abs() < 0.01);
    let pale = light(&t, TOP, TOP + LINE);
    assert!(pale > first / 30 && pale < first * 2 / 5, "the first line is there still, and pale: {pale} of {first}");
    assert_eq!(t.lines().len(), 8, "and the others all clear");
}

/// With AGENT_SCREEN_OUT: what one says as it is understood, some words at a time, what she answers with her voice, and more of it than there is room for, picture for picture
/// (`film-said-…`). With TALK_LOOK=column as whoever has "At the left" sees it. (1078 and 1080 of the canvas: companion/mac/taste/os-store/v28/voice/film.py)
#[test]
fn what_is_said_as_a_film() {
    let _look = studio();
    if let Ok(is) = std::env::var("TALK_LOOK") {
        fp::look::wear(fp::look::settings_from(&[("form", "studio"), ("talk", &is)]));
    }
    let mut t = Talk::new();
    let mut n = 0;
    let mut go = |t: &mut Talk, ms: u64| {
        for _ in 0..ms / 16 {
            t.frame();
            picture(&t.h.cv, &format!("film-said-{n:04}"));
            n += 1;
        }
    };
    t.h.a.level = 0.6;
    for (words, ms) in [("Make me an", 320), ("Make me an app that", 380), ("Make me an app that shows when", 360), ("Make me an app that shows when the tide comes", 420), ("Make me an app that shows when the tide comes in", 900)] {
        t.hears(words);
        go(&mut t, ms);
    }
    t.h.a.level = 0.;
    t.heard("Make me an app that shows when the tide comes in.");
    t.thinks();
    go(&mut t, 500);
    let words: Vec<&str> = SAYS.split(' ').collect();
    t.says(&words[..57].join(" "), 13);
    go(&mut t, 14_000);
    t.h.a.speaking = false;
    t.h.a.on_json(json!({"t": "state", "state": "listening", "origin": "phone"}));
    go(&mut t, 1_800);
}

/// What was heard is written another way in the end, with a capital and a stop, and one word was another one: nothing begins anew.
#[test]
fn what_was_understood_in_the_end_changes_in_its_place() {
    let _look = studio();
    let mut t = Talk::new();
    t.hears("may");
    t.go(400);
    t.hears("make me an app that shows when the time comes in");
    t.go(2_000);
    let (came, was) = (t.came(), t.lines());
    t.heard("Make me an app that shows when the tide comes in.");
    for _ in 0..60 {
        t.frame();
        assert_eq!(t.came(), came);
        let is = t.lines();
        assert!(is.len() == 2 && is.iter().zip(&was).all(|(a, b)| (a.0 - b.0).abs() <= 6.), "{was:?}: {is:?}");
    }
    t.stands(2);
}

/// From one state to the next only the sign in it changes: the key is white in every frame, whatever it says.
#[test]
fn the_white_key_stays_white() {
    let _look = studio();
    let mut t = Talk::new();
    let mut film = 0;
    let mut look = |t: &mut Talk, ms: u64, what: &str| {
        for n in 0..ms / 16 {
            t.frame();
            let (sign, edge) = t.white();
            assert!(sign >= 0xf4 && edge == 0xff, "{what}, frame {n}: {sign:x} round its sign, {edge:x} at its edge");
            // (the first frames after each change)
            if n < 16 {
                picture(&t.h.cv, &format!("film-white-{film:02}"));
                film += 1;
            }
        }
    };
    look(&mut t, 200, "she listens");
    assert_eq!(t.white(), (0xff, 0xff));
    t.hears("What did I do most today");
    look(&mut t, 600, "she hears");
    t.heard("What did I do most today?");
    t.thinks();
    look(&mut t, 700, "she thinks");
    assert!(t.h.there(&Hit::Stop));
    t.says("Notes, one hour and ten minutes.", 2);
    look(&mut t, 2_400, "she speaks");
    t.h.a.speaking = false;
    t.h.a.on_json(json!({"t": "state", "state": "listening", "turn": t.turn}));
    look(&mut t, 900, "she has said it");
    assert!(t.h.there(&Hit::End) && !t.h.there(&Hit::Stop));
}

/// Wherever a finger comes down on the white key, and beside it in the end of the bar: she stops, and the talk goes on.
#[test]
fn stop_answers_wherever_the_finger_comes_down() {
    let _look = studio();
    let mut t = Talk::new();
    let key = (0..81).map(|n| (300. + 7. * (n % 9 - 4) as f32, 718. + 7. * (n / 9 - 4) as f32)).filter(|(x, y)| (x - 300.).hypot(y - 718.) < 28.);
    let beside = [(265., 718.), (335., 718.), (300., 683.), (300., 753.), (266., 684.), (266., 752.), (334., 700.)];
    for at in key.chain(beside) {
        t.thinks();
        t.go(700);
        t.told("");
        assert!(t.h.a.answers());
        t.touch(at);
        assert!(!t.h.a.answers() && t.h.a.home_session && t.told("stop") == 1, "at {at:?}");
        t.stopped();
        t.go(96);
    }
}

/// Whoever taps Stop twice, or comes to it as she has just ended, is not thrown out of the talk, and stops nothing else; a moment later the
/// cross ends it.
#[test]
fn a_finger_that_wanted_to_stop_her_never_ends_the_talk() {
    let _look = studio();
    let mut t = Talk::new();
    // (something is being built, which is not what is stopped here)
    t.h.a.lines = vec![(true, "VioletOS Mission #7: Bigger drops\nCategory: Apps | Tier: Small\nIssue: https://example.com/7".into())];
    t.h.a.on_json(json!({"t": "builds", "sequence": 1, "builds": [{"id": 7, "title": "Bigger drops", "stage": "building"}]}));
    assert!(t.h.a.can_stop() && !t.h.a.answers());
    for gap in [48, 128, 256, 368] {
        t.thinks();
        t.go(700);
        t.told("");
        t.touch((300., 718.));
        t.go(gap);
        t.touch((300., 718.));
        t.go(32);
        assert!(t.h.a.home_session && !t.h.a.answers(), "again after {gap} ms");
        assert_eq!((t.told("stop"), t.told("build_stop")), (1, 0));
        t.stopped();
    }
    t.go(600);
    assert!(t.h.there(&Hit::End));
    t.touch((300., 718.));
    assert!(!t.h.a.home_session, "it is the cross now");
}

/// The cross said that the talk ends as the finger came down on it: it does, though she begins to answer before it lifts.
#[test]
fn the_cross_ends_the_talk_even_if_she_begins_to_answer() {
    let _look = studio();
    let mut t = Talk::new();
    t.go(100);
    t.h.down_on(&Hit::End);
    t.go(48);
    t.thinks();
    t.go(48);
    assert!(t.h.there(&Hit::Stop));
    t.h.lift();
    assert!(!t.h.a.home_session && !t.h.a.answers());
}

/// While there is a voice only the dots are drawn again at the foot, and in silence nothing is.
#[test]
fn only_the_dots_are_drawn_again() {
    let _look = studio();
    let mut t = Talk::new();
    let foot = |t: &Talk| -> Vec<Rect> { t.h.a.composer.view.live.borrow().iter().map(|l| l.at).filter(|r| r.y1 > fp::px(670.)).collect() };
    t.go(300);
    assert!(foot(&t).is_empty());
    t.h.a.level = 0.6;
    t.go(200);
    assert_eq!(foot(&t), [fp::bounds(98., 698., 164., 40.)]);
    let mut wholes = 0;
    for _ in 0..60 {
        wholes += usize::from(t.frame() == Drew::Whole);
    }
    assert_eq!(wholes, 0, "and the page is not drawn whole for it");
    t.h.a.level = 0.;
    t.go(2_600);
    assert!(foot(&t).is_empty());
}

/// What a frame costs while she speaks: `cargo test --release -p agent -- --ignored what_the_frames_of_the_words_cost --nocapture`.
#[test]
#[ignore = "a measurement, not a check"]
fn what_the_frames_of_the_words_cost() {
    let _look = studio();
    for _ in 0..2 {
        let mut t = Talk::new();
        t.says(SAYS, 14);
        t.h.costs("nine lines, word by word", 780);
        t.h.costs("and more, which lift them", 200);
    }
}
