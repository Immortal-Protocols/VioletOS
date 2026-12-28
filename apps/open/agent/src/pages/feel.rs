//! What a finger feels and an eye sees between two pages: keys that answer, words that come, signs that turn into others. Every
//! case goes through the frames the main loop would draw, and each of them is what the whole page would be at that moment.
use super::tests::{picture, screen, shown, Hand};
use super::*;

/// A frame as the main loop makes it: whole after news or where something changes its place, else only what moves by itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Drew {
    Whole,
    Parts,
    Nothing,
}
impl Hand {
    pub fn frame(&mut self, ms: u64) -> Drew {
        self.frame_in(ms, (0., 0., 360., 800.))
    }
    /// The same, looked at only there: elsewhere the time shows (how far a build is).
    pub fn frame_in(&mut self, ms: u64, (l, t, w, h): Box4) -> Drew {
        self.now += Duration::from_millis(ms);
        let what = if std::mem::take(&mut self.a.dirty) { Motion::Whole } else { motion(&self.a, self.now) };
        let drew = match what {
            Motion::Still => return Drew::Nothing,
            Motion::Parts if parts(&self.a, &mut self.cv, &self.f, self.now).is_some() => Drew::Parts,
            _ => {
                draw(&self.a, &mut self.cv, &self.f, self.now);
                Drew::Whole
            }
        };
        let mut whole = screen();
        draw(&self.a, &mut whole, &self.f, self.now);
        // (the ring goes on with each time it is drawn, also twice for one moment: what it covers says nothing)
        let ring = self.a.composer.view.glow.borrow().was.map(|w| w.1);
        let dust = |i: usize| ring.is_some_and(|(x, y, side)| ((i % 720) as f32 / 2. - x).hypot((i / 720) as f32 / 2. - y) < side * 0.8 + 4.);
        let far = |p: &u32, w: &u32| (0..3).any(|c| (p >> (8 * c) & 0xff).abs_diff(w >> (8 * c) & 0xff) > 4);
        let off: Vec<usize> = self.cv.px.iter().zip(whole.px.iter()).enumerate().filter(|(i, (p, q))| far(p, q) && (l..l + w).contains(&((i % 720) as f32 / 2.)) && (t..t + h).contains(&((i / 720) as f32 / 2.)) && !dust(*i)).map(|(i, _)| i).collect();
        if let Some(at) = off.first() {
            picture(&whole, "feel-whole");
            picture(&self.cv, "feel-parts");
            panic!("{drew:?} of {:?}: {} pixels are not what the whole page has, the first at {}, {}", scene(&self.a), off.len(), at % 720 / 2, at / 720 / 2);
        }
        drew
    }
    /// So many frames as the main loop makes them, and how long each took. (Nothing is looked at twice.)
    pub fn costs(&mut self, name: &str, frames: usize) {
        let mut took: Vec<f64> = (0..frames).map(|_| {
            self.now += Duration::from_millis(16);
            let t = Instant::now();
            let what = if std::mem::take(&mut self.a.dirty) { Motion::Whole } else { motion(&self.a, self.now) };
            if what == Motion::Whole || what == Motion::Parts && parts(&self.a, &mut self.cv, &self.f, self.now).is_none() {
                draw(&self.a, &mut self.cv, &self.f, self.now);
            }
            t.elapsed().as_secs_f64() * 1000.
        }).collect();
        let longest = (0..frames).max_by(|a, b| took[*a].total_cmp(&took[*b])).unwrap();
        took.sort_by(f64::total_cmp);
        println!("{name:>28}: half of them under {:.2} ms, nine of ten under {:.2} ms, the longest {:.2} ms (picture {longest})", took[frames / 2], took[frames * 9 / 10], took[frames - 1]);
    }
    pub fn middle_of(&self, hit: &Hit) -> (f32, f32) {
        let (x, y, w, h) = self.a.composer.view.target(hit).unwrap_or_else(|| panic!("{hit:?} is not there"));
        (x + w / 2., y + h / 2.)
    }
    pub fn down_on(&mut self, hit: &Hit) -> (f32, f32) {
        let (x, y) = self.middle_of(hit);
        self.t_us += 400_000;
        self.a.touch_down(fp::px(x), fp::px(y), self.t_us, &self.f);
        self.keeps_up();
        (x, y)
    }
    pub fn move_to(&mut self, x: f32, y: f32) {
        self.t_us += 16_000;
        self.a.touch_move(fp::px(x), fp::px(y), self.t_us);
        self.keeps_up();
    }
    pub fn lift(&mut self) {
        self.t_us += 8_000;
        self.a.touch_up(self.t_us);
        self.keeps_up();
    }
    /// A finger's press counts from the real time. On a busy computer, which draws these frames slower than they follow each other, that is ahead of theirs, and a key would
    /// answer in a while only: they go on from there.
    pub fn keeps_up(&mut self) {
        self.now = self.now.max(Instant::now());
    }
}

/// Which frames of a film become pictures: every so many, or as AGENT_SCREEN_EVERY says.
pub(super) fn every(many: usize) -> usize {
    std::env::var("AGENT_SCREEN_EVERY").ok().and_then(|n| n.parse().ok()).unwrap_or(many)
}

/// How wide the ground of a key is on the row of its middle: from its middle outward as long as nothing is black.
fn wide(cv: &Canvas, (x, y): (f32, f32)) -> i32 {
    let (x, y) = (fp::px(x), fp::px(y) - 24);
    let far = |step: i32| (1..400).find(|i| cv.get(x + i * step, y) & 0xff < 0x12).unwrap_or(400);
    far(1) + far(-1)
}

/// A key answers as the finger comes down: within a tenth of a second it has another ground, and held it stands. Well beside it, it is let go
/// of; back on it, it is down again; and in the end it is as it was before. (How it gives in is touch.rs's.)
#[test]
fn a_key_answers_the_finger_as_it_comes_down() {
    let _look = studio();
    let (a, ..) = shown("talk", &Typography::load());
    let mut h = Hand::new(a);
    let at = h.middle_of(&Hit::New);
    // (how wide it is, and its ground beside its sign)
    let look = |h: &Hand| (wide(&h.cv, at), h.cv.get(fp::px(at.0) - 34, fp::px(at.1)) & 0xff);
    let rest = look(&h);
    h.down_on(&Hit::New);
    let mut film = (0..).map(|n| format!("film-key-{n:02}"));
    let mut go = |h: &mut Hand, frames: usize| {
        for n in 0..frames {
            h.frame(16);
            if n < 24 {
                picture(&h.cv, &film.next().unwrap());
            }
        }
    };
    go(&mut h, 7);
    let down = look(&h);
    // (light lies where the finger is, and less of it at its rim)
    assert!(rest.1 == KEY & 0xff && down.1 > rest.1 + 4 && down.0 < rest.0, "{rest:x?}, and under the finger {down:x?}");
    assert!((0..20).all(|_| h.frame(16) != Drew::Whole) && h.a.composer.view.stirs.get() == 0 && look(&h) == down, "held, it stands");
    // one that goes on pulls its rim along, and its other side stays where it is but for a point or two
    h.move_to(at.0 + 20., at.1);
    go(&mut h, 12);
    let side = |h: &Hand, step: i32| (1..80).find(|i| h.cv.get(fp::px(at.0) + i * step, fp::px(at.1) - 12) & 0xff < 0x12).unwrap();
    assert!((46..56).contains(&side(&h, 1)) && (38..44).contains(&side(&h, -1)), "{} to the right and {} to the left, device px", side(&h, 1), side(&h, -1));
    picture(&h.cv, "key-pulled");
    h.move_to(at.0 - 80., at.1 + 10.);
    go(&mut h, 40);
    assert_eq!((look(&h), h.a.composer.held.clone()), (rest, None));
    h.move_to(at.0, at.1);
    go(&mut h, 12);
    assert_eq!((look(&h), h.a.composer.held.clone()), (down, Some(Hit::New)));
    // let go of (beside it, so that nothing happens)
    h.move_to(at.0 - 80., at.1 + 10.);
    go(&mut h, 60);
    h.lift();
    h.frame(16);
    assert!(look(&h) == rest && h.frame(16) != Drew::Whole && h.a.composer.view.stirs.get() == 0, "then nothing of it moves");
}

/// The owner, 28 December: "for closing the keyboard the animation is feeling rigid and not smooth" (canvas 907). The field and the keyboard are one thing: seen on the glass, the first row of keys begins 12 under the field in every picture
/// of coming, going and turning round in the middle, in a talk and where one looks for a chat, with both keyboards. (KEYS_FILM=1 with AGENT_SCREEN_OUT: every picture of it.)
#[test]
fn the_field_and_the_keyboard_are_one_thing_all_the_way() {
    let _look = studio();
    let film = std::env::var("KEYS_FILM").is_ok();
    for (which, scene) in [("own", "talk"), ("round", "talk"), ("own", "chats")] {
        fp::look::put_on("keyboard", which);
        let (a, ..) = shown(scene, &Typography::load());
        let mut h = Hand::new(a);
        h.frame(16);
        let seeks = scene == "chats";
        // (where the field's ground ends in its middle, and where the first key under it begins, on the row of its middle: device px)
        let see = |h: &Hand, foot: f32| {
            let light = |x: i32, y: i32| h.cv.get(x, y) & 0xff > 0x10;
            let end = (fp::px(foot) - 8..1600).find(|y| !light(fp::px(180.), *y)).unwrap_or(1600);
            // (a key is light all the way down; a line of the page, which is seen for a little under the field, is not)
            let key = |y: &i32| (*y..(*y + 30).min(1600)).all(|y| light(fp::px(21.), y));
            (end, (end..1600).find(key).filter(|y| *y < 1570 || y - end == 24))
        };
        let (mut n, mut seen, mut stood) = (0, 0, Vec::new());
        for (up, pictures) in [(true, 9), (false, 6), (true, 40), (false, 40)] {
            if seeks { h.a.composer.view.seeking = up } else { h.a.composer.typing = up }
            h.a.dirty = true;
            for _ in 0..pictures {
                h.now += Duration::from_micros(16_667);
                draw(&h.a, &mut h.cv, &h.f, h.now);
                let is = if seeks { h.a.composer.view.seeks.get().value() } else { h.a.composer.kb.get().value() };
                let (end, key) = see(&h, compose::floor(is));
                assert_eq!(end, fp::px(compose::floor(is)), "{which} {scene}, picture {n}: the field's foot");
                if let Some(key) = key {
                    assert_eq!(key - end, 24, "{which} {scene}, picture {n}: the keys are as far from the field as they were");
                    seen += 1;
                } else {
                    assert!(end > 1600 - 26 - 30, "{which} {scene}, picture {n}: no keys under the field at {end}");
                }
                stood.push(end);
                if film && !seeks && which == "own" {
                    picture(&h.cv, &format!("keys-{n:03}"));
                }
                n += 1;
            }
        }
        // (it goes all the way, never past its place, and softly at both ends)
        assert!(seen > 60 && stood[54] == fp::px(compose::floor(1.)) && stood[94] == 1576, "{which} {scene}: {seen} {stood:?}");
        let last: Vec<i32> = stood[54..].windows(2).map(|w| w[1] - w[0]).filter(|d| *d != 0).collect();
        assert!(last.iter().all(|d| *d > 0) && last[last.len() - 1] <= 3 && last[0] <= 12, "{which} {scene}: {last:?}");
    }
    fp::look::put_on("keyboard", "own");
}

/// Every key of every page, down and up again: each frame is right, and nothing goes on after it.
#[test]
fn every_key_of_every_page_can_be_pressed_and_rests_again() {
    let _look = studio();
    let f = Typography::load();
    // (the camera's picture is news each time)
    for name in scenes::ALL.into_iter().filter(|n| !matches!(*n, "scan" | "photo")) {
        let (a, cv, now) = shown(name, &f);
        let mut keys: Vec<Hit> = a.composer.view.targets.borrow().iter().map(|t| t.hit.clone()).filter(|h| !matches!(h, Hit::Beside | Hit::Nothing | Hit::Field | Hit::Pour | Hit::Keys | Hit::Rolls(_))).collect();
        keys.dedup();
        let mut h = Hand { a, cv, f: Typography::load(), now, t_us: 1_000_000 };
        for hit in keys {
            let Some((x, y, w, k)) = h.a.composer.view.target(&hit) else { continue };
            let at = (x + w / 2., y + k / 2.);
            if h.a.composer.view.at(at.0, at.1) != Some(hit.clone()) {
                continue; // (it lies under something here)
            }
            let near = (x - 16., y - 16., w + 32., k + 32.);
            h.down_on(&hit);
            for ms in [16, 40, 60] {
                h.frame_in(ms, near);
            }
            // the finger goes away from it, so that it does nothing
            h.a.page_let_go();
            h.a.dirty = true;
            for ms in [16, 60, 90, 200, 400, 400] {
                h.frame_in(ms, near);
            }
            assert_eq!(h.a.composer.view.stirs.get() & TOUCH, 0, "{name}: {hit:?} still moves");
        }
    }
}

/// Talking as it is seen, frame by frame: what one says comes word by word, she thinks and the cross in the white key turns into Stop,
/// her words come with her voice, a touch on Stop and nothing more comes. (With AGENT_SCREEN_OUT every sixth frame is a picture.)
#[test]
fn a_talk_from_the_first_word_to_stop() {
    let _look = studio();
    let (mut h, ..) = super::tests::with_mac();
    h.a.on_json(serde_json::json!({"t": "hello", "work": 1, "turns": 1}));
    h.tap(Hit::Go);
    let mut n = 0;
    let mut run = |h: &mut Hand, ms: u64| -> Vec<usize> {
        let mut came = Vec::new();
        for _ in 0..ms / 16 {
            h.a.follow_voice(h.now + Duration::from_millis(16));
            h.frame(16);
            assert!(h.a.composer.view.turns.get().is_none(), "no picture of before lies over a talk");
            if n % every(6) == 0 {
                picture(&h.cv, &format!("film-talk-{:03}", n / every(6)));
            }
            n += 1;
            came.push(h.a.composer.view.speaks.borrow().came());
        }
        came
    };
    assert_eq!(run(&mut h, 300).pop(), Some(0), "at first there is only the ring");
    let said = ["Make me an", "Make me an app that", "Make me an app that shows the tide", "Make me an app that shows the tide in Hamburg"];
    for words in said {
        h.a.on_json(serde_json::json!({"t": "transcript", "who": "user", "text": words, "final": false}));
        let came = run(&mut h, 400);
        assert!(came.windows(2).all(|w| w[1] <= w[0] + 1), "one at a time: {came:?}");
        assert_eq!(came.last(), Some(&words.split(' ').count()));
    }
    h.a.on_json(serde_json::json!({"t": "transcript", "who": "user", "text": said[3], "final": true, "turn": 1}));
    h.a.on_json(serde_json::json!({"t": "state", "state": "thinking", "turn": 1}));
    run(&mut h, 700);
    assert!(h.there(&Hit::Stop));
    // her answer is known long before it is said
    h.a.on_json(serde_json::json!({"t": "state", "state": "speaking", "origin": "phone", "turn": 1}));
    h.a.on_json(serde_json::json!({"t": "voice", "turn": 1, "seg": 1, "text": "A tide table for your beach, with a curve of the day. I will build it now, it takes about four minutes."}));
    h.a.said.sound(1, 24_000 * 6);
    let start = h.now;
    h.a.line.lock().unwrap().push(1, 0, 24_000 * 6, start, start + Duration::from_secs(6));
    h.a.speaking = true;
    let came = run(&mut h, 3_000);
    let least = came.iter().position(|c| *c < came[0]).unwrap();
    assert!((10..15).contains(&least) && came[least] <= 1, "what was heard goes first, all of it together: {came:?}");
    assert!(came[least..].windows(2).all(|w| w[1] == w[0] || w[1] == w[0] + 1), "one word at a time, with the voice: {came:?}");
    let there = *came.last().unwrap();
    assert!((8..=13).contains(&there), "after half of it half of the words: {there}");
    // Stop
    h.down_on(&Hit::Stop);
    run(&mut h, 60);
    h.lift();
    let after = run(&mut h, 1_200);
    assert!(after.iter().all(|c| *c <= there + 1), "not one word more: {after:?}");
    assert!(!h.there(&Hit::Stop) && h.a.home_session && h.a.composer.view.stirs.get() == 0);
    assert_eq!(h.a.lines.last().unwrap().1.split(' ').count(), *after.last().unwrap(), "and what stands there is what was kept");
}

/// How much of each row of the words is lit (the ring at their left is not looked at).
fn rows_of(cv: &Canvas) -> Vec<u32> {
    (180..1_280).map(|y| (110..680).filter(|x| cv.px[y * 720 + x] & 0xff > 90).count() as u32).collect()
}
/// How far the words went up from one picture to the next, in pixels.
fn went(was: &[u32], is: &[u32]) -> i32 {
    let off = |s: i32| -> u32 { (100..was.len() as i32 - 100).map(|y| was[y as usize].abs_diff(is[(y - s) as usize])).sum() };
    (-90..=90).min_by_key(|&s| (off(s), s.abs())).unwrap()
}

const LONG: &str = "Maps was open for **two hours** with the screen on, and that took 38 of the 60 per cent you used today.\n\nThree things help:\n\n1. Dim the screen while Maps leads you\n2. Let Maps rest when the phone lies still\n3. Load the map of your city once, so that it need not ask for it again on every street\n\nI can do the first two for you now. They change nothing else, and you can take them back in Settings whenever you like. The third one takes 240 MB, so better do that at home, on your Wi-Fi.";

/// An answer that is written: its words come one at a time, nothing that stands moves sideways or to another line, a new line lifts the
/// others softly, a finished paragraph is the page's own, and the last frame is the page as it always was.
#[test]
fn a_written_answer_comes_word_by_word() {
    let _look = studio();
    let (mut h, ..) = super::tests::with_mac();
    h.a.say_line(true, "Why is my battery low?".into());
    h.a.on_json(serde_json::json!({"t": "state", "state": "thinking"}));
    h.look();
    let mut n = 0;
    let (mut wholes, mut frames, mut last_line) = (0, 0, 0);
    let mut tops: Vec<f32> = Vec::new();
    let mut lit = rows_of(&h.cv);
    let words: Vec<&str> = LONG.split_inclusive(' ').collect();
    // (the Mac sends it a few words at a time, much faster than anybody reads)
    for tick in 0..900 {
        if tick % 6 == 0 && tick / 6 * 4 < words.len() {
            let upto = (tick / 6 * 4 + 4).min(words.len());
            h.a.on_json(serde_json::json!({"t": "transcript", "who": "agent", "text": words[..upto].concat(), "final": false}));
        }
        if tick == words.len() / 4 * 6 + 30 {
            h.a.on_json(serde_json::json!({"t": "transcript", "who": "agent", "text": LONG, "final": true}));
        }
        frames += 1;
        wholes += usize::from(h.frame(16) == Drew::Whole);
        if n % every(12) == 0 {
            picture(&h.cv, &format!("film-answer-{:03}", n / every(12)));
        }
        n += 1;
        let v = &h.a.composer.view;
        if let Some(c) = v.coming.borrow().as_ref() {
            assert!(c.line() >= last_line, "no line goes back: {} after {last_line}", c.line());
            last_line = c.line();
        }
        tops.push(h.a.composer.log.borrow().scroll.offset());
        // (she works on after it: the ring goes down to what is new, and the words take its place, softly)
        let is = rows_of(&h.cv);
        let far = went(&std::mem::replace(&mut lit, is), &lit);
        assert!((-1..=12).contains(&far), "the words jump by {far} pixels in frame {n}");
        if tick > 200 && v.coming.borrow().is_none() && v.stirs.get() == 0 && !moves(&h.a) {
            break;
        }
    }
    let end = h.cv.px.to_vec();
    assert!(h.a.composer.view.coming.borrow().is_none() && h.a.partial.is_none(), "all of it is there");
    // the page of its own, set at once: the same picture
    stand(&h.a);
    let mut whole = screen();
    draw(&h.a, &mut whole, &h.f, h.now);
    draw(&h.a, &mut whole, &h.f, h.now + Duration::from_millis(16));
    let ring = h.a.composer.view.glow.borrow().was.unwrap().1;
    let off = end.iter().zip(whole.px.iter()).enumerate().filter(|(i, (a, b))| a != b && ((i % 720) as f32 / 2. - ring.0).hypot((i / 720) as f32 / 2. - ring.1) > ring.2).count();
    if off > 0 {
        picture(&whole, "feel-whole");
        picture(&h.cv, "feel-parts");
    }
    assert_eq!(off, 0, "nothing jumps when the last word is there");
    // (a full page is lifted line by line, a point or two in a frame, never a line at once)
    let step = tops.windows(2).map(|w| w[1] - w[0]).fold(0., f32::max);
    assert!(step < 7., "the page jumps by {step}");
    assert!(wholes * 3 < frames * 2, "{wholes} of {frames} frames were drawn whole");
    println!("answer: {frames} frames, {wholes} whole, {last_line} lines");
}

/// Why there is no answer is read like one: word by word, once, and what one can do with it comes after its last word.
#[test]
fn why_there_is_no_answer_comes_word_by_word() {
    let _look = studio();
    let (mut h, ..) = super::tests::with_mac();
    h.a.composer.draft = "Make me a tea timer".into();
    h.a.page_send();
    h.look();
    let id = h.a.chat.pending[0].id.clone();
    let conversation = h.a.chat.conversation.clone();
    h.a.on_json(serde_json::json!({"t": "typed_status", "message_id": id, "conversation_id": conversation, "status": "error", "error": "Violet’s model is not on your Mac yet. Open Models in Violet there to get it."}));
    assert!(!h.a.chat.error.is_empty() && h.a.chat.pending.is_empty());
    let mut n = 0;
    let mut came = Vec::new();
    let mut run = |h: &mut Hand, ms: u64| {
        for _ in 0..ms / 16 {
            h.frame(16);
            if n % every(6) == 0 {
                picture(&h.cv, &format!("film-notice-{:03}", n / every(6)));
            }
            n += 1;
            let v = &h.a.composer.view;
            came.push(v.coming.borrow().as_ref().map(|c| c.so_far().split_whitespace().count()));
        }
    };
    run(&mut h, 16);
    for _ in 0..24 {
        run(&mut h, 16);
        assert!(h.a.composer.view.after.get().value() == 0., "its signs wait for its last word");
    }
    run(&mut h, 2_600);
    let words: Vec<usize> = came.iter().flatten().copied().collect();
    assert!(words[0] <= 1 && words.windows(2).all(|w| w[1] == w[0] || w[1] == w[0] + 1) && *words.last().unwrap() == 16, "one at a time: {words:?}");
    assert!(came.last().unwrap().is_none() && h.there(&Hit::Again) && h.a.composer.view.stirs.get() == 0);
    // read once: it stands there when one comes back to it, and nothing begins anew
    let end = h.cv.px.to_vec();
    h.a.dirty = true;
    h.frame(500);
    let ring = h.a.composer.view.glow.borrow().was.unwrap().1;
    let off = end.iter().zip(h.cv.px.iter()).enumerate().filter(|(i, (a, b))| a != b && ((i % 720) as f32 / 2. - ring.0).hypot((i / 720) as f32 / 2. - ring.1) > ring.2).count();
    assert_eq!(off, 0);
    // the Mac goes away while something waits for it: that is said the same way
    h.a.composer.draft = "And now?".into();
    h.a.page_send();
    h.a.on_net(crate::link::Net::PeerDown);
    h.frame(16);
    assert!(h.a.composer.view.coming.borrow().as_ref().is_some_and(|c| c.why && c.so_far().split_whitespace().count() <= 1));
    for _ in 0..200 {
        h.frame(16);
    }
    assert!(h.a.composer.view.coming.borrow().is_none() && h.a.composer.view.noticed.borrow().as_deref().is_some_and(|w| w.starts_with("Your")));
}

/// Stopped while it is written: the words that stand there stay, no other comes, and what went on is said after it.
#[test]
fn a_written_answer_that_is_stopped_ends_with_the_word_one_sees() {
    let _look = studio();
    let (mut h, ..) = super::tests::with_mac();
    h.a.say_line(true, "Why is my battery low?".into());
    h.look();
    h.a.on_json(serde_json::json!({"t": "transcript", "who": "agent", "text": LONG, "final": false}));
    for _ in 0..40 {
        h.frame(16);
    }
    let seen = h.a.composer.view.coming.borrow().as_ref().unwrap().so_far();
    assert!(LONG.replace("**", "").starts_with(&seen) && seen.len() > 20 && seen.len() < 240, "{seen}");
    h.a.stop_work();
    assert_eq!(h.a.lines[1..], [(false, seen.clone()), (false, "Stopped.".to_string())]);
    let mut there = false;
    for _ in 0..90 {
        h.frame(16);
        there |= h.a.composer.view.unread.get() == 1;
    }
    assert!(there && h.a.composer.view.unread.get() == 0, "one after the other");
}

/// Whoever sends something does not wait for an answer that is still coming: it is all there, and one's own words under it.
#[test]
fn ones_own_words_do_not_wait_for_an_answer() {
    let _look = studio();
    let (mut h, ..) = super::tests::with_mac();
    h.a.say_line(true, "Why is my battery low?".into());
    h.look();
    h.a.say_line(false, LONG.into());
    for _ in 0..12 {
        h.frame(16);
    }
    assert!(h.a.composer.view.coming.borrow().is_some());
    h.a.say_line(true, "Do the first two".into());
    h.a.dirty = true;
    h.frame(16);
    assert!(h.a.composer.view.coming.borrow().is_none() && h.a.composer.view.unread.get() == 0);
}

/// A phone on which one dictates, and what its Mac does.
struct Dictates {
    h: Hand,
    rx: std::sync::mpsc::Receiver<Vec<u8>>,
    mac: crate::secure::Session,
    id: u64,
    name: &'static str,
    n: usize,
}
impl Dictates {
    fn new(name: &'static str, written: &str) -> Dictates {
        let (mut h, rx, mac) = super::tests::with_mac();
        h.a.on_json(super::tests::says_models(1, "codex", ("gpt-6.2-sol", "medium"), None));
        h.a.composer.draft = written.into();
        h.look();
        crate::dictate::CLOCK.set(Some(h.now));
        Dictates { h, rx, mac, id: 0, name, n: 0 }
    }
    fn begin(&mut self) {
        self.told("");
        self.press(&Hit::Mic);
        let start: Vec<_> = self.told("dictation").into_iter().filter(|m| m["action"] == "start").collect();
        assert_eq!(start.len(), 1);
        self.id = start[0]["id"].as_u64().unwrap();
        self.h.a.on_json(serde_json::json!({"t": "dictation", "id": self.id, "ready": true}));
    }
    fn told(&mut self, kind: &str) -> Vec<serde_json::Value> {
        super::tests::sent(&self.rx, &mut self.mac, kind)
    }
    fn actions(&mut self) -> Vec<String> {
        self.told("dictation").iter().map(|m| m["action"].as_str().unwrap().to_string()).collect()
    }
    fn hears(&mut self, text: &str) {
        self.h.a.on_json(serde_json::json!({"t": "dictation", "id": self.id, "text": text}));
    }
    fn ends(&mut self, text: &str) {
        self.h.a.on_json(serde_json::json!({"t": "dictation", "id": self.id, "final": true, "text": text}));
    }
    /// A tap as a finger does it, with the frames it takes.
    fn press(&mut self, hit: &Hit) {
        self.h.down_on(hit);
        self.go(80);
        self.h.lift();
    }
    fn go(&mut self, ms: u64) {
        for i in 0..ms / 16 {
            // (a voice that comes and goes)
            self.h.a.level = if self.h.a.composer.dictation.as_ref().is_some_and(|d| !d.finishing) { 0.35 + 0.35 * (i as f32 * 0.35).sin() } else { 0. };
            // (what is dictated goes by the clock of the frames, which run ahead of the other one)
            crate::dictate::CLOCK.set(Some(self.h.now));
            self.h.a.watch(self.h.now);
            self.h.frame(16);
            self.check();
            if self.n % every(5) == 0 {
                picture(&self.h.cv, &format!("film-{}-{:03}", self.name, self.n / every(5)));
            }
            self.n += 1;
        }
    }
    /// The white key is white, whatever stands in it, and the field is where it belongs. The microphone's has its place and its size, whatever
    /// it hears, and nothing is round it.
    fn check(&self) {
        let y = fp::px(self.foot() - 32.);
        for (dx, dy) in [(-34, 0), (34, 0), (0, -34), (0, 34), (-24, -24), (24, 24)] {
            let c = self.h.cv.get(fp::px(320.) + dx, y + dy) & 0xff;
            assert!(c >= 0xd8, "{}, frame {}: the white key is {c:x} at {dx}, {dy}", self.name, self.n);
        }
        if self.h.a.composer.view.touch.borrow().alive().next().is_some() || !self.h.a.composer.view.alive.borrow().of(&Hit::Mic).rests() {
            return; // (a finger is on one of them, or was)
        }
        let round = |r: f32| (0..32).map(move |n| n as f32 * std::f32::consts::TAU / 32.).map(move |a| self.h.cv.get(fp::px(272. + r * a.cos()), y + fp::px(r * a.sin())) & 0xff);
        let (key, beside) = (round(20.5).collect::<Vec<_>>(), round(23.5).collect::<Vec<_>>());
        assert!(key.iter().all(|c| *c == key[0] && (0x23..=0x30).contains(c)), "{}, frame {}: its ground is not even: {key:x?}", self.name, self.n);
        assert!(beside.iter().all(|c| *c == 0x17), "{}, frame {}: something is round it: {beside:x?}", self.name, self.n);
    }
    /// How high each of the five bars in the microphone's key stands, points; none while it is the microphone.
    fn bars(&self) -> Vec<f32> {
        let y = fp::px(self.foot() - 32.);
        (0..5).map(|i| fp::px(272. + 6.5 * (i as f32 - 2.))).map(|x| (-40..40).filter(|dy| self.h.cv.get(x, y + dy) & 0xff > 0x90).count() as f32 / 2.).collect()
    }
    fn foot(&self) -> f32 {
        compose::floor(self.h.a.composer.kb.get().value())
    }
    /// The picture of what stands over the field, to see that nothing there moves.
    fn above(&self) -> Vec<u32> {
        let v = &self.h.a.composer.view;
        let ring = v.glow.borrow().was.unwrap().1;
        let to = fp::px(v.field_top.get()) as usize;
        self.h.cv.px[..to * 720].iter().enumerate().map(|(i, p)| if ((i % 720) as f32 / 2. - ring.0).hypot((i / 720) as f32 / 2. - ring.1) < ring.2 * 0.8 { 0 } else { *p }).collect()
    }
    fn draft(&self) -> &str {
        &self.h.a.composer.draft
    }
}

/// What was written stays where it is, the words come after it, and a second touch ends it: then nothing moves at all, and the lines
/// that stand there are the field's own.
#[test]
fn what_is_dictated_comes_after_what_was_written() {
    let _look = studio();
    let mut d = Dictates::new("dictate", "Make a tea timer");
    let above = d.above();
    d.begin();
    // (the field makes room for three lines at once, and then nothing moves any more, whatever is said)
    d.go(1_000);
    let upper = 520 * 2 * 720;
    assert!(!d.h.a.composer.typing && d.above()[..upper] == above[..upper], "the page stays as it was");
    let top = d.h.a.composer.view.field_top.get();
    assert_eq!(d.h.a.composer.view.field.borrow().lines.value, 3.);
    for words in ["That", "That rings twice", "That rings twice and runs down", "That rings twice and runs down in the top hedge"] {
        d.hears(words);
        d.go(320);
        assert_eq!(d.h.a.composer.view.field_top.get(), top, "{words}");
    }
    // one word turns out to be another one, in its place
    d.hears("That rings twice and runs down in the top edge");
    d.go(1_200);
    assert_eq!(d.draft(), "Make a tea timer", "what was written is not touched yet");
    let before = d.h.cv.px.to_vec();
    d.press(&Hit::Mic);
    assert!(d.actions().is_empty(), "the last word may still be on its way into the microphone");
    d.go(300);
    assert_eq!(d.actions(), ["finish"]);
    d.ends("That rings twice and runs down in the top edge");
    d.go(600);
    assert_eq!(d.draft(), "Make a tea timer that rings twice and runs down in the top edge");
    assert!(d.h.a.composer.dictation.is_none() && d.h.a.composer.view.field.borrow().words().is_none() && d.h.a.composer.view.stirs.get() == 0);
    // but for the ring that hears, the caret and the plus the picture is the one before
    let foot = fp::px(d.foot());
    let moved = d.h.cv.px.iter().zip(&before).enumerate().filter(|(i, (a, b))| {
        let (x, y) = ((i % 720) as i32, (i / 720) as i32);
        a != b && y > foot - 2 * 200 && !(y > foot - 124 && (x < 140 || (450..590).contains(&x)))
    }).map(|(i, _)| ((i % 720) as i32, (i / 720) as i32)).collect::<Vec<_>>();
    // (the caret: a bar and its glow)
    let (x0, x1) = (moved.iter().map(|m| m.0).min().unwrap_or(0), moved.iter().map(|m| m.0).max().unwrap_or(0));
    assert!(x1 - x0 < 60, "ending it moves nothing: {} pixels from {x0} to {x1}", moved.len());
    // and it goes as it stands
    d.press(&Hit::Go);
    assert_eq!(d.told("typed")[0]["text"], "Make a tea timer that rings twice and runs down in the top edge");
}

/// Sent while one still speaks: the last word comes with it, and the wait for it is short.
#[test]
fn a_dictation_is_sent_with_its_last_word() {
    let _look = studio();
    let mut d = Dictates::new("send", "");
    d.begin();
    d.hears("Dim the");
    d.go(500);
    d.press(&Hit::Go);
    d.go(300);
    assert_eq!(d.actions(), ["finish"]);
    assert!(d.told("typed").is_empty());
    d.go(200);
    d.ends("Dim the light");
    d.go(300);
    assert_eq!(d.told("typed")[0]["text"], "Dim the light");
    assert!(d.draft().is_empty() && d.h.a.composer.dictation.is_none() && d.h.a.lines[0].1 == "Dim the light");
    // the Mac does not say the last word: what stands there goes
    let mut d = Dictates::new("send-late", "");
    d.begin();
    d.hears("Dim the light");
    d.go(300);
    d.press(&Hit::Go);
    d.go(2_800);
    assert!(d.h.a.composer.dictation.as_ref().unwrap().sends && d.told("dictation").len() == 2, "it is asked once more");
    d.go(500);
    assert!(d.h.a.composer.dictation.is_none() && d.h.a.lines[0].1 == "Dim the light");
    d.ends("Dim the light in the kitchen");
    assert!(d.draft().is_empty() && d.h.a.lines.len() == 1, "a word that comes too late changes nothing");
    // with nothing said the white key does what it shows: it talks
    let mut d = Dictates::new("send-empty", "");
    d.begin();
    d.go(300);
    d.press(&Hit::Go);
    assert!(d.h.a.home_session && d.h.a.composer.dictation.is_none());
}

/// Thrown away: only what was said goes, and it goes softly.
#[test]
fn the_cross_takes_back_only_what_was_dictated() {
    let _look = studio();
    let mut d = Dictates::new("cross", "Make a tea timer");
    // (the lines of the white key have come to rest)
    d.go(300);
    let before = d.h.cv.px.to_vec();
    d.begin();
    d.hears("That rings twice and runs down in the top edge until it is done and then it says so");
    d.go(1_200);
    assert!(d.h.a.composer.view.field.borrow().lines.value > 2.);
    d.press(&Hit::Drop);
    assert_eq!(d.actions(), ["cancel"]);
    d.go(1_000);
    assert_eq!(d.draft(), "Make a tea timer");
    let ring = d.h.a.composer.view.glow.borrow().was.unwrap().1;
    let off = d.h.cv.px.iter().zip(&before).enumerate().filter(|(i, (a, b))| a != b && ((i % 720) as f32 / 2. - ring.0).hypot((i / 720) as f32 / 2. - ring.1) > ring.2 * 0.8).count();
    assert_eq!(off, 0, "the page is what it was before");
}

/// The Mac goes away and comes back, or does not; a key of the keyboard is touched; nothing is said at all; one starts again at once.
#[test]
fn whatever_ends_a_dictation_keeps_what_was_said() {
    let _look = studio();
    // a line that breaks for a moment is nobody's business: what is said meanwhile is kept, and the Mac hears it as soon as it is there again
    let mut d = Dictates::new("lost", "Make a tea timer");
    d.begin();
    d.hears("That rings");
    d.go(400);
    let line = d.h.a.session.take();
    d.h.a.dirty = true;
    d.go(1_000);
    d.h.a.dictated(vec![7; 1280], 9_000);
    assert!(d.h.a.composer.dictation.as_ref().is_some_and(|d| !d.finishing) && d.h.a.composer.message.is_empty());
    d.h.a.session = line;
    d.h.a.dirty = true;
    d.go(32);
    let next = d.told("dictation");
    assert_eq!((next.len(), next[0]["action"].as_str()), (1, Some("start")));
    d.id = next[0]["id"].as_u64().unwrap();
    d.h.a.on_json(serde_json::json!({"t": "dictation", "id": d.id, "ready": true}));
    d.hears("Twice");
    d.go(300);
    d.press(&Hit::Mic);
    d.go(300);
    d.ends("Twice, please");
    assert_eq!(d.draft(), "Make a tea timer that rings Twice, please");
    // one that stays away: what was understood stays, and one reads why it is not more
    let mut d = Dictates::new("gone", "Make a tea timer");
    d.begin();
    d.hears("That rings");
    d.go(400);
    d.h.a.session = None;
    d.h.a.dirty = true;
    d.go(8_300);
    assert_eq!((d.draft(), d.h.a.composer.message.as_str()), ("Make a tea timer that rings", "Your Mac went away."));
    assert!(!d.h.a.composer.typing, "the keyboard does not jump up");
    // whoever types goes on at once, and the words that were on their way come in at their place
    let mut d = Dictates::new("typed", "Tea");
    d.h.tap_at(300., d.foot() - 80.);
    d.begin();
    assert!(d.h.a.composer.typing, "the keyboard stays up");
    d.hears("For two");
    d.go(400);
    d.h.a.page_key(Key::Char(','));
    assert_eq!(d.draft(), "Tea for two,");
    d.go(300);
    assert_eq!(d.actions(), ["finish"]);
    d.ends("For two with milk");
    assert_eq!((d.draft(), d.h.a.composer.late.is_none()), ("Tea for two with milk,", true));
    // sent before they are there, it waits for them
    let mut d = Dictates::new("typed-sent", "Tea");
    d.begin();
    d.hears("For two");
    d.go(400);
    d.h.a.page_key(Key::Char(' '));
    d.h.a.page_key(Key::Go);
    d.go(400);
    assert!(d.told("typed").is_empty());
    d.ends("For two with milk");
    assert_eq!(d.told("typed")[0]["text"], "Tea for two with milk");
    assert!(d.draft().is_empty());
    // nothing was said
    let mut d = Dictates::new("empty", "Tea");
    d.begin();
    d.go(500);
    d.press(&Hit::Mic);
    d.go(300);
    d.ends("");
    d.go(500);
    assert_eq!((d.draft(), d.h.a.composer.message.as_str(), d.h.a.composer.dictation.is_none()), ("Tea", "", true));
    // touched again while the last word is on its way: it comes first, and what is said meanwhile after it
    d.begin();
    d.hears("With milk");
    d.go(300);
    d.press(&Hit::Mic);
    d.go(300);
    d.told("");
    d.press(&Hit::Mic);
    d.h.a.dictated(vec![7; 1280], 9_000);
    d.go(64);
    assert!(d.actions().is_empty(), "one after the other");
    d.ends("With milk and honey");
    d.go(32);
    let next = d.told("dictation");
    assert_eq!((next.len(), next[0]["action"].as_str()), (1, Some("start")));
    d.id = next[0]["id"].as_u64().unwrap();
    d.h.a.on_json(serde_json::json!({"t": "dictation", "id": d.id, "ready": true}));
    d.hears("And sugar");
    d.go(600);
    assert_eq!(d.draft(), "Tea");
    d.press(&Hit::Mic);
    d.go(300);
    d.ends("And sugar");
    d.go(500);
    assert_eq!(d.draft(), "Tea with milk and honey and sugar");
}

/// (Violet Agent 1.4.12, whose recogniser forgets what it wrote before a silence, and that ends everything after 90 s.) And the Mac may begin a new conversation by itself while
/// somebody speaks: that takes nothing out of the field.
#[test]
fn a_mac_that_forgets_takes_no_word_away() {
    let _look = studio();
    let mut d = Dictates::new("forgets", "");
    d.begin();
    d.hears("Make a tea timer that rings twice");
    d.go(1_500);
    d.hears("And");
    d.go(200);
    d.hears("And runs down in the top edge");
    d.go(300);
    let scope = "0123456789abcdef0123456789abcdef";
    d.h.a.on_json(serde_json::json!({"t": "new_conversation", "conversation_id": scope}));
    assert!(d.h.a.composer.dictation.is_some());
    // it ends it by itself, and the next part goes on
    d.told("");
    d.ends("And runs down in the top edge");
    d.go(32);
    let next = d.told("dictation");
    assert_eq!(next[0]["action"], "start");
    d.id = next[0]["id"].as_u64().unwrap();
    d.h.a.on_json(serde_json::json!({"t": "dictation", "id": d.id, "ready": true}));
    d.hears("Please");
    d.go(300);
    d.press(&Hit::Mic);
    d.go(300);
    d.ends("Please.");
    assert_eq!(d.draft(), "Make a tea timer that rings twice and runs down in the top edge please.");
}

/// More than the field shows: it grows line by line to five, then the first ones go under its upper edge.
#[test]
fn a_long_dictation_grows_the_field_and_then_rolls() {
    let _look = studio();
    let mut d = Dictates::new("long", "Dear Mara,");
    d.begin();
    let all: Vec<&str> = "The sea was so quiet this morning that one could hear the boats think I found the stone you lost last summer it lay exactly where you said it would be under the old ladder and it is still warm from the sun and I will keep it here for you until you come".split(' ').collect();
    let mut tops = Vec::new();
    for n in (3..=all.len()).step_by(3) {
        d.hears(&all[..n].join(" "));
        for _ in 0..12 {
            d.go(16);
            let top = d.h.a.composer.view.field_top.get();
            tops.push(top);
            // (what goes softly under the edge goes there between the round corners, not beside them)
            let ear = (0..12).map(|y| d.h.cv.px[(fp::px(top + 12.) as usize + y) * 720 + fp::px(8.5) as usize]).filter(|c| c & 0xff > 4).count();
            assert_eq!(ear, 0, "beside the corner of the field it is black");
        }
    }
    d.go(900);
    // nothing of the line that is gone stands over the first one
    let words = fp::px(d.foot() - 68. - 5. * 24.) as usize;
    let left = (words - 8..words + 4).flat_map(|y| (64..660).map(move |x| y * 720 + x)).filter(|&i| d.h.cv.px[i] & 0xff != fp::dark::BOX & 0xff).count();
    assert_eq!(left, 0, "a foot of the line above is seen");
    assert!(tops.windows(2).all(|w| w[1] <= w[0] + 0.5 && w[0] - w[1] < 6.), "the field grows softly and never back");
    assert!((tops[0] - tops.last().unwrap() - 4. * 24.).abs() < 1., "to five lines: {} to {}", tops[0], tops.last().unwrap());
    assert!(d.h.a.composer.view.field.borrow().first.value >= 1., "the first lines are gone");
    d.press(&Hit::Mic);
    d.ends(&all.join(" "));
    d.go(600);
    assert!(d.draft().starts_with("Dear Mara, the sea") && d.draft().ends_with("until you come"));
}

/// Where a letter of the field stands on the glass: the middle of its line, just before it.
fn letter(d: &Dictates, at: usize) -> (f32, f32) {
    let v = &d.h.a.composer.view;
    let text = d.h.a.composer.whole();
    let rows = compose::rows(v, &d.h.f, &text);
    let (row, into) = compose::stands_in(&text, &rows, at);
    let lines = v.field.borrow().lines.value;
    (30. + d.h.f.width(written(), &rows[row][..into]), d.foot() - 68. - 24. * lines + 24. * row as f32 + 12.)
}
fn tap_on(d: &mut Dictates, at: usize) {
    let (x, y) = letter(d, at);
    d.h.t_us += 400_000;
    d.h.a.touch_down(fp::px(x), fp::px(y), d.h.t_us, &d.h.f);
    d.h.keeps_up();
    d.go(48);
    d.h.lift();
    d.go(500);
}

/// One touches the text where something is missing, and types or says it there: what stands before and after it stays.
#[test]
fn one_writes_and_dictates_in_the_middle_of_a_text() {
    let _look = studio();
    let text = "Make a timer that rings twice and runs down in the top edge until I touch it";
    let mut d = Dictates::new("middle", text);
    // (the keyboard comes up, and the caret stands where one touched)
    let at = text.find("timer").unwrap();
    tap_on(&mut d, at);
    assert!(d.h.a.composer.typing);
    assert_eq!((d.draft(), d.h.a.composer.rest.as_str()), ("Make a ", &text[at..]));
    for c in "tea ".chars() {
        d.h.a.page_key(Key::Char(c));
        d.go(32);
    }
    assert_eq!(d.h.a.composer.whole(), "Make a tea timer that rings twice and runs down in the top edge until I touch it");
    // said in the middle: the words come there, and what stands behind them makes room
    let text = d.h.a.composer.whole();
    let at = text.find(" and runs").unwrap();
    tap_on(&mut d, at);
    d.begin();
    d.go(200);
    d.hears("When it is done");
    d.go(700);
    assert_eq!(d.h.a.composer.whole(), text, "nothing is changed before it ends");
    d.press(&Hit::Mic);
    d.ends("When it is done");
    d.go(700);
    assert_eq!(d.h.a.composer.whole(), "Make a tea timer that rings twice when it is done and runs down in the top edge until I touch it");
    assert!(d.draft().ends_with("when it is done") && d.h.a.composer.view.field.borrow().words().is_none());
    // a letter too many is taken out there
    d.h.a.page_key(Key::Back);
    d.go(100);
    assert!(d.h.a.composer.whole().contains("when it is don and"));
    d.h.a.page_key(Key::Char('e'));
    // thrown away in the middle: all of it stands as before
    let text = d.h.a.composer.whole();
    d.begin();
    d.hears("No not this");
    d.go(400);
    d.press(&Hit::Drop);
    d.go(500);
    assert_eq!(d.h.a.composer.whole(), text);
    // sent, all of it goes
    d.told("");
    d.press(&Hit::Go);
    assert_eq!(d.told("typed")[0]["text"], text);
    assert!(d.h.a.composer.whole().is_empty());
    // beside the words one writes at the end, and on one at an end of it (a finger that stays leads the caret between two letters)
    let mut d = Dictates::new("beside", "Tea");
    tap_on(&mut d, 1);
    assert_eq!(d.h.a.composer.rest, "Tea");
    d.h.tap_at(300., d.foot() - 80.);
    assert!(d.h.a.composer.rest.is_empty() && d.draft() == "Tea");
}

/// The sign of the microphone turns into five bars as it begins to hear: dots while nobody says anything, higher with a voice, the middle one
/// the highest, never above fourteen points and never with a jump. Ended, it is the microphone again. There is no caret meanwhile.
#[test]
fn the_microphone_hears_inside_its_key() {
    let _look = studio();
    let mut d = Dictates::new("mic", "Make a tea timer");
    // (silence, then a voice as `go` has it)
    d.h.down_on(&Hit::Mic);
    d.h.frame(16);
    d.h.lift();
    let start: Vec<_> = d.told("dictation");
    d.id = start[0]["id"].as_u64().unwrap();
    d.h.a.on_json(serde_json::json!({"t": "dictation", "id": d.id, "ready": true}));
    for _ in 0..70 {
        d.h.a.level = 0.;
        d.h.frame(16);
    }
    d.check();
    assert_eq!(d.bars(), [4.; 5], "five dots");
    let (y, right) = (fp::px(d.foot() - 32.), fp::px(d.foot() - 68.) - 48);
    // nothing stands behind the last word: neither a line nor a glow
    let behind = |d: &Dictates| -> u32 {
        let end = fp::px(30. + d.h.f.width(written(), &d.h.a.composer.whole())) + 6;
        (right..right + 48).flat_map(|y| (end..end + 60).map(move |x| (x, y))).map(|(x, y)| d.h.cv.get(x, y) & 0xff).max().unwrap()
    };
    assert_eq!(behind(&d), 0x17);
    let (mut was, mut most) = (d.bars(), 0f32);
    let mut highest = [0f32; 5];
    picture(&d.h.cv, "film-mic-silence");
    for n in 0..160 {
        d.h.a.level = if n % 40 < 26 { 0.9 } else { 0. };
        d.h.frame(16);
        d.check();
        let is = d.bars();
        if n < 48 && n % 2 == 0 {
            picture(&d.h.cv, &format!("film-mic-{:02}", n / 2));
        }
        for i in 0..5 {
            highest[i] = highest[i].max(is[i]);
            most = most.max((is[i] - was[i]).abs());
            assert!((3.5..=14.).contains(&is[i]), "frame {n}: {is:?}");
        }
        was = is;
    }
    assert!(highest[2] > 11. && highest[2] > highest[1] && highest[1] > highest[0] && most <= 2.5, "{highest:?}, {most} from one frame to the next");
    assert_eq!((highest[0], highest[1]), (highest[4], highest[3]));
    assert_eq!(behind(&d), 0x17);
    d.press(&Hit::Mic);
    d.ends("");
    d.go(900);
    let sign = (0..88).flat_map(|x| (0..88).map(move |dy| (x, dy))).filter(|(x, dy)| d.h.cv.get(fp::px(250.) + x, y - 44 + dy) & 0xff > 0x90).count();
    assert!(sign > 120 && d.bars() != [4.; 5] && d.h.a.composer.view.stirs.get() == 0, "the microphone again: {sign}");
}

/// While one types a line stands where the next letter goes (violet::select): two points wide and two higher than the letters, just behind the last one. It is there or it is
/// away, softly between the two, and as long as one writes it is there. While it stands still no picture is made.
#[test]
fn the_caret_is_quiet() {
    let _look = studio();
    let (mut h, ..) = super::tests::with_mac();
    h.a.write("Make a tea timer");
    h.look();
    let top = fp::px(compose::floor(1.) - 92.);
    let line = |h: &Hand, text: &str| -> (u32, usize, usize) {
        let x = fp::px(30. + h.f.width(written(), text));
        let lit = |x: i32, y: i32| h.cv.get(x, y) & 0xff;
        let most = (top..top + 48).map(|y| lit(x, y)).max().unwrap();
        let is = |v: u32| v > 0x17 + (most - 0x17) / 2;
        (most, (x..x + 12).filter(|x| is(lit(*x, top + 24))).count(), (top - 4..top + 52).filter(|y| is(lit(x + 1, *y))).count())
    };
    let tall = violet::select::caret_box(&h.cv, &h.f, written(), 100., 100.).height() as usize;
    let (mut was, mut step, mut all, mut still) = (line(&h, "Make a tea timer").0, 0, Vec::new(), 0);
    for n in 0..160 {
        h.frame(16);
        // (her ring goes on beside it: what the caret itself asks for)
        still += h.a.composer.view.live.borrow().iter().filter(|l| l.caret.is_some() && l.waits(h.now) > Duration::from_millis(20)).count();
        if n % 4 == 0 && n < 80 {
            picture(&h.cv, &format!("film-caret-{:02}", n / 4));
        }
        let (most, wide, high) = line(&h, "Make a tea timer");
        step = step.max(most.abs_diff(was));
        assert!(most < 0x40 || (wide, high) == (4, tall), "frame {n}: {most:x}, {wide} wide, {high} high");
        all.push(most);
        was = most;
    }
    assert!(all.contains(&0xff) && all.contains(&0x17) && step <= 0x20, "softly: {step} from one frame to the next");
    assert!((90..130).contains(&still), "it asks for a picture only where there is another one of it: in {still} of 160 it did not");
    // a letter every tenth of a second: it does not go out
    for _ in 0..16 {
        h.a.page_key(Key::Char('s'));
        for _ in 0..6 {
            h.frame(16);
        }
        let draft = h.a.composer.draft.clone();
        assert_eq!(line(&h, &draft).0, 0xff);
    }
}

/// A hint never moves: it stands where the words will, whether the keyboard is up or not, and the caret before it. (27 December, the owner: "when clicking new app the 'An app that' preview
/// text in the box pixel-shifts". It stood four points further to the right as soon as there was a caret.)
#[test]
fn a_hint_stands_where_the_words_will() {
    let _look = studio();
    let (mut h, ..) = super::tests::with_mac();
    let left = |h: &Hand, foot: f32| -> i32 {
        let y = fp::px(foot - 68. - 12.);
        (fp::px(29.)..fp::px(200.)).find(|x| (y - 14..y + 12).any(|y| h.cv.get(*x, y) & 0xff > 0x50)).unwrap()
    };
    let down = left(&h, compose::floor(0.));
    h.tap(Hit::Field);
    let up = left(&h, compose::floor(1.));
    assert_eq!(down, up);
    h.a.page_key(Key::Char('A'));
    h.look();
    assert!((left(&h, compose::floor(1.)) - up).abs() <= 1, "and the first letter that is written has its place");
}
