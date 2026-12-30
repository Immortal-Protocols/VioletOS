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
    assert!(top >= 40.0 && left >= SIDE && left + wide <= 360.0 - SIDE && top + high < 760.0, "{left} {top} {wide} {high}");
}

/// For the eye: KEYBOARD_MENU=FILE (and KEYBOARD_EMOJI=1: over the emoji) writes both menus, half open and open, by day and in the dark, as PNG-ready grey maps are not worth it: one PPM, small.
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
        if std::env::var_os("KEYBOARD_EMOJI").is_some() { s.k.page = Page::Emoji }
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

/// For the eye: KEYBOARD_FILM=DIR writes how the menu of either sign comes, goes (closed beside it, and by choosing) and is turned round half way, 60 pictures a second, by day and in the dark: raw, grey, 720 by 640 from y 480 on. (tools: the sheets of 12 are
/// made of these.)
#[test]
fn films_of_both_menus() {
    let Ok(dir) = std::env::var("KEYBOARD_FILM") else { return };
    let (_held, _phone) = held();
    boards::got("keyboard", "round");
    boards::got("words", "liquid");
    for (name, of) in [("keys", Key::Mod), ("globe", Key::Next)] {
        for dark in [false, true] {
            for way in ["comes", "goes", "chosen", "turned"] {
                let mut s = Stage::new(Keyboard::with_action("send"));
                // (its words are there before)
                s.touch(TOUCH_DOWN, (180.0, 640.0));
                s.touch(TOUCH_UP, (180.0, 640.0));
                s.goes(90);
                let sign = Stage::sign(of);
                let mut film: Vec<u8> = Vec::new();
                let mut takes = |s: &mut Stage, n: usize| for _ in 0..n { s.goes(1); film.extend(s.picture(dark)[960 * 720..].iter().map(|p| (p >> 8) as u8)); };
                s.touch(TOUCH_DOWN, sign);
                match way {
                    "comes" => takes(&mut s, 40),
                    "goes" => { s.touch(TOUCH_UP, sign); s.goes(60); s.touch(TOUCH_DOWN, (180.0, 200.0)); s.touch(TOUCH_UP, (180.0, 200.0)); takes(&mut s, 40) }
                    "chosen" => { s.touch(TOUCH_UP, sign); s.goes(60); let at = s.row(if of == Key::Mod { "Round keys" } else { "Deutsch" }); s.touch(TOUCH_DOWN, at); s.touch(TOUCH_UP, at); takes(&mut s, 40); boards::KEYS[0].turns(); tongue::choose("both") }
                    _ => { takes(&mut s, 6); s.touch(TOUCH_MOVE, (60.0, 300.0)); s.touch(TOUCH_UP, (60.0, 300.0)); takes(&mut s, 34) }
                }
                std::fs::write(format!("{dir}/{name}-{way}-{}.raw", if dark { "dark" } else { "light" }), &film).unwrap();
            }
        }
    }
}

/// (The owner, 28 December: "no glitches also when closing right now; the icon glitches".) The sign a menu came out of stands where it is and as it is, to the bit, from the picture before to the one after: while the card comes, stands, goes, is chosen from and is turned
/// round; by day and in the dark. And once the card is gone the keyboard is the one it was.
#[test]
fn the_sign_is_the_same_in_every_picture() {
    let (_held, _phone) = held();
    for of in [Key::Mod, Key::Next] {
        for dark in [false, true] {
            let mut s = Stage::new(Keyboard::with_action("send").without_words());
            s.goes(30);
            let (x, y) = Stage::sign(of);
            let part = |px: &[u32]| (-26..26).flat_map(|j| (-26..26).map(move |i| (i, j))).filter(|(i, j)| i * i + j * j < 26 * 26).map(|(i, j)| px[(((y * 2.0) as i32 + j) * 720 + (x * 2.0) as i32 + i) as usize]).collect::<Vec<_>>();
            let before = s.picture(dark);
            let sign = part(&before);
            let mut same = |s: &mut Stage, n: usize, what: &str| for k in 0..n { s.goes(1); assert!(part(&s.picture(dark)) == sign, "{of:?} dark {dark}: {what}, picture {k}"); };
            s.touch(TOUCH_DOWN, (x, y));
            same(&mut s, 5, "it comes");
            s.touch(TOUCH_UP, (x, y));
            same(&mut s, 40, "it comes and stands");
            s.touch(TOUCH_DOWN, (180.0, 200.0));
            s.touch(TOUCH_UP, (180.0, 200.0));
            same(&mut s, 40, "it goes");
            assert!(s.k.choose.is_none() && s.picture(dark) == before);
            // turned round on its way: a finger that has hardly come down
            s.touch(TOUCH_DOWN, (x, y));
            same(&mut s, 7, "it comes again");
            s.touch(TOUCH_MOVE, (180.0, 200.0));
            s.touch(TOUCH_UP, (180.0, 200.0));
            same(&mut s, 40, "and is turned round");
            assert!(s.picture(dark) == before);
        }
    }
}

/// (28 December, seen on the phone: beside the card stood slivers of the keys under it, in its round corners too, and a black "send" was a dark wedge there.) The card ends where the keys do. Of a key that would look out by less than a letter's width nothing is
/// to be seen beside it (the space bar beside the keyboards' menu looks out by more, and stays), whatever keys are worn and whichever are up, by day and in the dark; on its way such a key goes only under the card, never before that is over it; and when all is closed every one of them is back.
#[test]
fn nothing_of_a_covered_key_sticks_out_beside_the_card() {
    let (_held, _phone) = held();
    let pages = [Page::Letters, Page::Numbers, Page::Symbols];
    for board in boards::KEYS.map(|b| b.value) {
        wear(settings_from(&[PHONE_BASE, &[("keyboard", board)][..]].concat()));
        for (page, of) in pages.into_iter().flat_map(|p| [(p, Key::Next), (p, Key::Mod)]) {
            let mut s = Stage::new(Keyboard::with_action("send"));
            s.k.page = page;
            // (once open and shut: then it knows what is written, and its words stand)
            s.tap(Stage::sign(of));
            s.tap((180.0, 300.0));
            s.goes(80);
            let before = [false, true].map(|dark| s.picture(dark));
            s.touch(TOUCH_DOWN, Stage::sign(of));
            s.touch(TOUCH_UP, Stage::sign(of));
            let all: Vec<_> = s.k.all(page).into_iter().filter(|k| !is_sign(k.0)).collect();
            let turns = |s: &mut Stage, to: usize| for n in 0..to {
                s.goes(1);
                let m = &s.k.choose.as_ref().expect("it stands").menu;
                for k in &all {
                    let place = [k.1, k.2, k.3, k.4];
                    assert!(m.pour().body().covers(place) > 0.0 || m.spares(place) == 1.0, "{board} {:?}, picture {n}: it goes before the card is there", k.0);
                }
            };
            turns(&mut s, 45);
            let m = &s.k.choose.as_ref().unwrap().menu;
            let (card, edge) = (m.pour().card, if of == Key::Next { m.card()[0] } else { m.card()[0] + m.card()[2] });
            let keys_end = if of == Key::Next { all.iter().map(|k| k.1).fold(360.0, f32::min) } else { all.iter().map(|k| k.1 + k.3).fold(0.0, f32::max) };
            assert!((edge - keys_end).abs() < 0.3, "{board}: its edge is at {edge}, theirs at {keys_end}");
            let out = |k: &(Key, f32, f32, f32, f32)| { let [l, t, w, h] = card.at; (l - k.1).max(k.1 + k.3 - l - w).max(t - k.2).max(k.2 + k.4 - t - h) };
            let mut hidden = 0;
            for dark in [false, true] {
                let (is, ground) = (s.picture(dark), tray(dark).back(1.0, dark).tone);
                // (what looks out by more is there, in the tone of every other key)
                for k in all.iter().filter(|k| card.covers([k.1, k.2, k.3, k.4]) > 0.0 && out(k) >= 30.0) {
                    assert!(k.0 == Key::Space && of == Key::Mod, "{board} {page:?} {of:?}: {:?}", k.0);
                    assert_eq!(is[fp::px(k.2 + k.4 / 2.0) as usize * 720 + fp::px(k.1 + 8.0) as usize], tray(dark).back(1.0, dark).key);
                }
                for k in all.iter().filter(|k| card.covers([k.1, k.2, k.3, k.4]) > 0.0 && out(k) < 30.0) {
                    hidden += 1;
                    let r = fp::bounds(k.1, k.2, k.3, k.4);
                    for (x, y) in (r.y0..r.y1).flat_map(|y| (r.x0..r.x1).map(move |x| (x, y))) {
                        let beside = card.away((x as f32 + 0.5) / fp::SCALE, (y as f32 + 0.5) / fp::SCALE) > 1.5;
                        assert!(!beside || is[y as usize * 720 + x as usize] == ground, "{board} {page:?} {of:?} dark {dark}: {:?} at {x}, {y}: {:08x}", k.0, is[y as usize * 720 + x as usize]);
                    }
                }
            }
            assert!(hidden > 8, "{hidden}");
            s.touch(TOUCH_DOWN, (180.0, 300.0));
            s.touch(TOUCH_UP, (180.0, 300.0));
            s.goes(60);
            assert!(s.k.choose.is_none());
            for (dark, was) in [false, true].into_iter().zip(before) {
                let far = s.picture(dark).iter().zip(&was).enumerate().find(|(_, (a, b))| a != b).map(|(n, (a, b))| format!("{:08x} for {:08x} at {}, {}", a, b, n % 720, n / 720));
                assert_eq!(far, None, "{board} {page:?} {of:?} dark {dark}: all of them are back");
            }
        }
    }
    wear(settings_from(PHONE_BASE));
    // (the keys at the foot of the emoji, the same: in the card's two lower corners is the tray and nothing else)
    for (of, dark) in [(Key::Next, false), (Key::Next, true), (Key::Mod, false), (Key::Mod, true)] {
        let mut s = Stage::new(Keyboard::with_action("send"));
        s.k.page = Page::Emoji;
        s.tap(Stage::sign(of));
        let ([l, t, w, h], is) = (s.k.choose.as_ref().unwrap().menu.card(), s.picture(dark));
        let (x, ground) = (if of == Key::Next { l + 2.0 } else { l + w - 2.0 }, if dark { &DARK } else { &LIGHT }.back(1.0, dark).tone);
        for up in 2..9 {
            assert_eq!(is[((t + h) as usize * 2 - 2 * up) * 720 + fp::px(x) as usize], ground, "{of:?} dark {dark}: {up} over its foot");
        }
    }
}
