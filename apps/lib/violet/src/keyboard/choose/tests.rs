use super::*;
use crate::faceplate::look::{self, hold_worn, settings_from, wear, PHONE_BASE};
use crate::keyboard::tongue::{self, tests::Phone};

struct Stage {
    k: Keyboard,
    text: String,
    now: Instant,
}
impl Stage {
    fn new(k: Keyboard) -> Stage {
        let mut s = Stage { k, text: "hello".into(), now: Instant::now() };
        s.k.stand();
        s
    }
    fn touch(&mut self, kind: u16, (x, y): (f32, f32)) {
        for key in self.k.touch_at(kind, fp::px(x), fp::px(y), &self.text, self.now) {
            self.k.press_at(key, &mut self.text, 99, self.now);
        }
        self.goes(1);
    }
    fn tap(&mut self, at: (f32, f32)) {
        self.touch(TOUCH_DOWN, at);
        self.touch(TOUCH_UP, at);
        self.goes(40);
    }
    fn goes(&mut self, pictures: usize) {
        for _ in 0..pictures {
            self.now += Duration::from_micros(16_667);
            assert!(self.k.tick_at(self.now).0.is_empty());
        }
    }
    fn sign(of: Key) -> (f32, f32) {
        let s = signs().into_iter().find(|s| s.0 == of).unwrap();
        (s.1 + s.3 / 2.0, s.2 + s.4 / 2.0)
    }
    fn words(&self) -> Vec<String> {
        self.k.choose.as_ref().map_or(Vec::new(), |m| m.menu.rows().iter().map(|r| format!("{}{}", r.word, if r.on { "*" } else { "" })).collect())
    }
    fn row(&self, word: &str) -> (f32, f32) {
        let m = &self.k.choose.as_ref().expect("a menu").menu;
        m.middle(m.rows().iter().position(|r| r.word == word).unwrap_or_else(|| panic!("no {word} in {:?}", self.words())))
    }
    fn picture(&self, dark: bool) -> Vec<u32> {
        let mut c = Canvas::new(720, 1600);
        c.fill(c.bounds(), if dark { 0xFF00_0000 } else { 0xFFFF_FFFF });
        if dark { self.k.draw_dark(&mut c, &Fonts::faceplate()) } else { self.k.draw(&mut c, &Fonts::faceplate()) }
        c.px.to_vec()
    }
}
fn held() -> (std::sync::MutexGuard<'static, ()>, Phone) {
    let held = hold_worn();
    wear(settings_from(PHONE_BASE));
    let phone = Phone::new();
    (held, phone)
}

/// (The owner, 28 December: "add an Apple-like pop-up there ... and add some keyboard variations that we already pushed to the store there, so when someone downloads it appears on there".) The keyboard sign lists the keyboards that are on this
/// phone, the one in use with a check, and the way to Settings; what is chosen is worn at once, and nothing is typed.
#[test]
fn the_keyboard_sign_lists_what_is_on_the_phone() {
    let (_held, phone) = held();
    let mut s = Stage::new(Keyboard::default().without_words());
    s.tap(Stage::sign(Key::Mod));
    assert_eq!(s.words(), ["Plain keys*", "Keyboard settings"]);
    s.tap((180.0, 100.0));
    assert!(s.k.choose.is_none() && s.text == "hello");
    // (the store puts two of them on)
    boards::got("keyboard", "round");
    boards::got("words", "liquid");
    s.tap(Stage::sign(Key::Mod));
    assert_eq!(s.words(), ["Plain keys*", "Round keys", "Liquid words", "Keyboard settings"]);
    let was = s.picture(false);
    s.tap(s.row("Round keys"));
    assert!(look::look().is("keyboard", "round") && s.k.choose.is_none() && phone.0.lock().unwrap()["fp.keyboard"] == "round");
    assert!(s.picture(false) != was);
    s.tap(Stage::sign(Key::Mod));
    s.tap(s.row("Liquid words"));
    s.tap(Stage::sign(Key::Mod));
    assert_eq!(s.words(), ["Plain keys", "Round keys*", "Liquid words*", "Keyboard settings"]);
    s.tap(s.row("Keyboard settings"));
    assert_eq!((s.text.as_str(), phone.0.lock().unwrap()["ui.settings"].as_str()), ("hello", "keyboard"));
}

/// (The owner: "for the globe instead of triggering emojis, I want you to also build like on Apple the language selector".) The globe lists the languages that are switched on, the emoji where they can be typed, and the way to Settings. A language
/// changes the keys at once; the emoji are a page as before, and any language leads out of them.
#[test]
fn the_globe_lists_the_languages_and_the_emoji() {
    let (_held, phone) = held();
    let mut s = Stage::new(Keyboard::default().without_words());
    s.tap(Stage::sign(Key::Next));
    assert_eq!(s.words(), ["English and Deutsch*", "English", "Deutsch", "Emoji", "Languages\u{2026}"]);
    s.tap(s.row("Deutsch"));
    assert!(tongue::now().id == "de" && s.k.all(Page::Letters).iter().any(|k| k.0 == Key::Char('ü')));
    s.tap(Stage::sign(Key::Next));
    s.tap(s.row("Emoji"));
    assert!(s.k.emoji_open());
    s.tap(Stage::sign(Key::Next));
    assert_eq!(s.words(), ["English and Deutsch", "English", "Deutsch", "Emoji*", "Languages\u{2026}"]);
    s.tap(s.row("English"));
    assert!(!s.k.emoji_open() && tongue::now().id == "en");
    // where no emoji can be typed there are none
    let mut s = Stage::new(Keyboard::with_action("join").without_emoji().without_words());
    s.tap(Stage::sign(Key::Next));
    assert_eq!(s.words(), ["English and Deutsch", "English*", "Deutsch", "Languages\u{2026}"]);
    s.tap(s.row("Languages\u{2026}"));
    assert_eq!((s.text.as_str(), phone.0.lock().unwrap()["ui.settings"].as_str()), ("hello", "languages"));
}

/// One finger does all of it: down on the sign, over the rows, and up on one; every letter it passes over on its way stays unwritten. Lifted beside it, or on the sign it came from after a tap, nothing is chosen and nothing is typed.
#[test]
fn one_finger_opens_slides_and_chooses() {
    let (_held, _phone) = held();
    let mut s = Stage::new(Keyboard::default().without_words());
    let sign = Stage::sign(Key::Next);
    s.touch(TOUCH_DOWN, sign);
    assert!(s.k.choose.is_some() && s.k.pressed == Some(Key::Next));
    let to = s.row("Deutsch");
    for n in 1..=12 {
        let k = n as f32 / 12.0;
        s.touch(TOUCH_MOVE, (sign.0 + (to.0 - sign.0) * k, sign.1 + (to.1 - sign.1) * k));
    }
    s.touch(TOUCH_UP, to);
    s.goes(40);
    assert!(tongue::now().id == "de" && s.k.choose.is_none() && s.k.pressed.is_none() && s.text == "hello");
    // over the letters and up there
    s.touch(TOUCH_DOWN, sign);
    s.touch(TOUCH_MOVE, (330.0, 600.0));
    s.touch(TOUCH_UP, (330.0, 600.0));
    s.goes(40);
    assert!(tongue::now().id == "de" && s.k.choose.is_none() && s.text == "hello");
    // a letter under a second touch beside it is not typed either; the next one is
    let g = |s: &Stage| { let k = s.k.all(Page::Letters).into_iter().find(|k| k.0 == Key::Char('p')).unwrap(); (k.1 + k.3 / 2.0, k.2 + k.4 / 2.0) };
    s.tap(sign);
    s.tap(g(&s));
    assert!(s.text == "hello" && s.k.choose.is_none());
    s.tap(g(&s));
    assert_eq!(s.text, "hellop");
}

/// While it stands every touch is the keyboard's, wherever it falls (`device::over`): an application is told of one far down on the keyboard, and the menu knows where it was. A finger stays whose it was; and whoever loses the glass, or is
/// forgotten, has it no longer.
#[test]
fn all_of_the_glass_is_the_menus_while_it_stands() {
    use crate::device::{Event, FOCUS_LOST, LIFECYCLE};
    let (_held, _phone) = held();
    let event = |kind: u16, x: i32, y: i32| { let mut e = Event { t_us: 0, kind, code: 0, x, y, value: 0 }; glass::over::moves(&mut e); (e.x, e.y) };
    let mut s = Stage::new(Keyboard::default().without_words());
    assert_eq!((event(TOUCH_DOWN, 300, 300), event(TOUCH_UP, 300, 300)), ((300, 300), (300, 300)));
    let sign = Stage::sign(Key::Mod);
    assert_eq!(event(TOUCH_DOWN, fp::px(sign.0), fp::px(sign.1)).1, fp::px(sign.1));
    s.touch(TOUCH_DOWN, sign);
    // (that finger was there before it)
    assert_eq!(event(TOUCH_MOVE, 100, 1400), (100, 1400));
    event(TOUCH_UP, 100, 1400);
    s.touch(TOUCH_UP, sign);
    s.goes(30);
    // a finger on the page, far over the keyboard: the application takes it for one of the keyboard's
    let (x, y) = event(TOUCH_DOWN, 300, 300);
    assert!(y >= TOP && y == 300 + glass::over::BELOW);
    assert!(s.k.touch_at(TOUCH_DOWN, x, y, "", s.now).is_empty());
    assert_eq!(event(TOUCH_UP, 310, 310).1, 310 + glass::over::BELOW, "until it lifts, though the menu goes");
    s.goes(40);
    assert!(s.k.choose.is_none() && event(TOUCH_DOWN, 300, 300) == (300, 300));
    event(TOUCH_UP, 300, 300);
    // a call: somebody else has the glass
    s.tap(sign);
    assert!(s.k.choose.is_some());
    event_of(LIFECYCLE, FOCUS_LOST);
    s.goes(2);
    assert!(s.k.choose.is_none() && !glass::over::stands());
    // a page that uses its keyboard no more and does not tell it: a touch a while later is a letter again
    s.tap(sign);
    s.now += glass::over::LASTS * 2;
    let k = s.k.all(Page::Letters).into_iter().find(|k| k.0 == Key::Char('g')).unwrap();
    let was = s.text.len();
    s.touch(TOUCH_DOWN, (k.1 + k.3 / 2.0, k.2 + k.4 / 2.0));
    s.touch(TOUCH_UP, (k.1 + k.3 / 2.0, k.2 + k.4 / 2.0));
    assert!(s.k.choose.is_none() && s.text.len() == was + 1);
    // the page goes, and the keyboard with it
    s.tap(sign);
    s.k.hide();
    assert!(s.k.choose.is_none() && !glass::over::stands());
    s.k.stand();
    s.tap(sign);
    drop(s);
    assert!(!glass::over::stands());

    fn event_of(kind: u16, value: i32) {
        let mut e = Event { t_us: 0, kind, code: 0, x: 0, y: 0, value };
        glass::over::moves(&mut e);
    }
}

/// It is a whole card, whatever stands in it: with every language switched on it still begins under the glass's upper edge; and it goes with a keyboard that is on its way.
#[test]
fn it_is_never_cut_off() {
    let (_held, _phone) = held();
    tongue::ALL[1..].iter().for_each(|t| tongue::switch(t.id, true));
    let mut s = Stage::new(Keyboard::default().without_words());
    s.tap(Stage::sign(Key::Next));
    assert_eq!(s.words().len(), 13);
    let [left, top, wide, high] = s.k.choose.as_ref().unwrap().menu.card();
    assert!(top >= 40.0 && left >= 8.0 && left + wide <= 352.0 && top + high < 760.0, "{left} {top} {wide} {high}");
}

/// For the eye: KEYBOARD_MENU=DIR writes both menus, half open and open, by day and in the dark, as PNG-ready grey maps are not worth it: one PPM, small.
#[test]
fn pictures_of_both_menus() {
    let Ok(file) = std::env::var("KEYBOARD_MENU") else { return };
    let (_held, _phone) = held();
    boards::got("keyboard", "round");
    boards::got("words", "liquid");
    let (w, h) = (4 * 720, 2 * 800);
    let mut out = vec![0u32; w * h];
    for (n, (of, dark, at, pictures)) in [(Key::Mod, false, Some("Round keys"), 60), (Key::Next, false, Some("Deutsch"), 60), (Key::Next, false, None, 60), (Key::Mod, false, None, 4), (Key::Mod, true, Some("Round keys"), 60), (Key::Next, true, Some("Deutsch"), 60), (Key::Next, true, None, 60), (Key::Next, true, None, 5)].into_iter().enumerate() {
        let mut s = Stage::new(Keyboard::with_action("send"));
        s.goes(20);
        s.touch(TOUCH_DOWN, Stage::sign(of));
        s.goes(pictures);
        if let Some(word) = at { let to = s.row(word); s.touch(TOUCH_MOVE, to) } else { s.touch(TOUCH_UP, Stage::sign(of)) }
        let px = s.picture(dark);
        for y in 0..800 {
            let to = (n / 4 * 800 + y) * w + n % 4 * 720;
            out[to..to + 720].copy_from_slice(&px[(800 + y) * 720..(801 + y) * 720]);
        }
    }
    let mut raw = format!("P6 {w} {h} 255\n").into_bytes();
    raw.extend(out.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
    std::fs::write(file, raw).unwrap();
}

#[test]
fn home_launches_both_settings_pages_directly_and_clears_failed_requests() {
    let (_held, phone) = held();
    for (key, row, page) in [(Key::Next, "Languages\u{2026}", "languages"), (Key::Mod, "Keyboard settings", "keyboard")] {
        for ok in [true, false] {
            let launch: fn() -> bool = if ok { || true } else { || false };
            let mut s = Stage::new(Keyboard::with_action("search").with_settings_launcher(launch));
            s.tap(Stage::sign(key));
            s.tap(s.row(row));
            assert_eq!(phone.0.lock().unwrap()["ui.settings"], if ok { page } else { "-" });
            assert_eq!(s.text, "hello");
        }
    }
}
