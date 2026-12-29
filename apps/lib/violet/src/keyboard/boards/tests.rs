use super::*;
use crate::faceplate::look::{hold_worn, settings_from, wear, PHONE_BASE};
use crate::keyboard::tongue::tests::Phone;

fn names(all: &[Board]) -> Vec<&'static str> {
    here(all).iter().map(|b| b.name).collect()
}

/// Only what is on the phone is listed: its own keys, and what was got in the OS Store, also after one has gone back to the plain ones; what the store takes off is gone from the list. What was put on before anybody wrote that down is there as well.
#[test]
fn what_is_got_is_there_until_it_is_taken_off() {
    let _look = hold_worn();
    wear(settings_from(PHONE_BASE));
    let phone = Phone::new();
    assert_eq!((names(&KEYS), names(&MORE)), (vec!["Plain keys"], vec![]));
    // the store puts one on
    got("keyboard", "round");
    look::put_on("keyboard", "round");
    got("control", "slim");
    assert_eq!(names(&KEYS), ["Plain keys", "Round keys"]);
    KEYS[0].turns();
    assert!(KEYS[0].on() && names(&KEYS) == ["Plain keys", "Round keys"]);
    KEYS[1].turns();
    KEYS[1].turns();
    assert!(KEYS[1].on(), "one of them is always on");
    // and off again
    lost("keyboard", "round");
    look::put_on("keyboard", "own");
    assert_eq!((names(&KEYS), phone.0.lock().unwrap()["fp.boards"].as_str()), (vec!["Plain keys"], "-"));
    // liquid words lie on top of any keys, on and off
    look::put_on("words", "liquid");
    assert_eq!(names(&MORE), ["Liquid words"]);
    MORE[0].turns();
    assert!(!MORE[0].on() && names(&MORE) == ["Liquid words"], "it was worn before anybody wrote it down");
    MORE[0].turns();
    assert!(MORE[0].on());
}

/// Every one is a form the look knows.
#[test]
fn each_is_a_setting() {
    for b in KEYS.iter().chain(&MORE) {
        assert!(look::OPTIONS.iter().any(|o| o.0 == b.key && o.1.contains(&b.value)), "{b:?}");
    }
    let all = look::OPTIONS.iter().find(|o| o.0 == "keyboard").unwrap().1;
    assert_eq!(all.to_vec(), KEYS.map(|b| b.value).to_vec(), "no keyboard is forgotten here");
    // (28 December: Close keys are gone. Who had them has the plain ones, and nothing of them is in the list)
    let _look = hold_worn();
    wear(settings_from(&[PHONE_BASE, &[("keyboard", "close")][..]].concat()));
    let _phone = Phone::new();
    got("keyboard", "close");
    assert!(KEYS[0].on() && names(&KEYS) == ["Plain keys"]);
    wear(look::Settings::default());
}

/// However the keys look, they are as many, stand in the same room and can all be hit, none lies over another, and every sign on them stands clear of what it is on.
#[test]
fn every_keyboard_can_be_typed_on() {
    use crate::keyboard::*;
    let _look = hold_worn();
    for b in KEYS {
        for page in [Page::Letters, Page::Numbers, Page::Symbols] {
            wear(settings_from(PHONE_BASE));
            let own = keys(page, false, true).len();
            wear(settings_from(&[PHONE_BASE, &[(b.key, b.value)][..]].concat()));
            let all = keys(page, false, true);
            assert_eq!(all.len(), own);
            for (i, a) in all.iter().enumerate() {
                assert!(a.1 >= 5.9 && a.1 + a.3 <= 354.1 && a.2 >= tray_top() + row::ROOM - 3.0 && a.2 + a.4 <= 790.0, "{}: {a:?}", b.name);
                assert!(all[..i].iter().all(|b| a.1 + a.3 <= b.1 + 0.01 || b.1 + b.3 <= a.1 + 0.01 || a.2 + a.4 <= b.2 + 0.01 || b.2 + b.4 <= a.2 + 0.01), "{}: {:?} lies over another", b.name, a.0);
            }
        }
        for dark in [false, true] {
            let t = tray(dark);
            let far = |a: u32, b: u32| (a & 255).abs_diff(b & 255);
            let on = if board().open { t.tone } else { t.key };
            assert!(far(on, if board().open { t.ink } else { t.letter }) > 150 && far(t.tone, t.ink) > 150 && far(t.head[1], t.letter) > 150 && far(t.under.0, t.letter) > 120 && far(t.offered, t.letter) > 100, "{} {dark}", b.name);
            assert!(far(t.acts.0, t.acts.1) > 200 && far(t.acts.0, t.tone) > 20 && far(t.key, t.tone) > 20, "{} {dark}", b.name);
        }
    }
    wear(look::Settings::default());
}

/// For the canvas: KEYBOARD_BOARDS=DIR writes every keyboard by day and in the dark, at rest and with a finger on g, and the plain one in every language: 720 by 668, from 40 points over the tray on.
#[test]
fn pictures_of_every_keyboard() {
    use crate::keyboard::*;
    let Ok(dir) = std::env::var("KEYBOARD_BOARDS") else { return };
    let _look = hold_worn();
    let write = |name: String, k: &Keyboard, dark: bool| {
        let mut c = Canvas::new(720, 1600);
        c.fill(c.bounds(), if dark { 0xFF00_0000 } else { 0xFFFF_FFFF });
        if dark { k.draw_dark(&mut c, &Fonts::faceplate()) } else { k.draw(&mut c, &Fonts::faceplate()) }
        let mut raw = format!("P6 720 {} 255\n", 1600 - TOP + 80).into_bytes();
        raw.extend(c.px[(TOP as usize - 80) * 720..].iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
        std::fs::write(format!("{dir}/{name}-{}.ppm", if dark { "dark" } else { "light" }), raw).unwrap();
    };
    let ready = || {
        let mut k = Keyboard::with_action("send");
        k.show();
        k.stand();
        let now = Instant::now();
        (0..20).for_each(|n| drop(k.tick_at(now + Duration::from_millis(30 * n))));
        k
    };
    for dark in [false, true] {
        for b in KEYS {
            wear(settings_from(&[PHONE_BASE, &[(b.key, b.value)][..]].concat()));
            let mut k = ready();
            write(format!("board-{}", b.value), &k, dark);
            let (_, x, y, w, h) = k.all(Page::Letters).into_iter().find(|k| k.0 == Key::Char('g')).unwrap();
            k.touch(TOUCH_DOWN, fp::px(x + w / 2.0), fp::px(y + h / 2.0), "");
            write(format!("board-{}-g", b.value), &k, dark);
        }
        wear(settings_from(PHONE_BASE));
        for shift in [Shift::Once, Shift::Locked] {
            let mut k = ready();
            k.shift = shift;
            write(format!("shift-{}", if shift == Shift::Once { "once" } else { "locked" }), &k, dark);
        }
        let mut k = ready();
        k.page = Page::Emoji;
        k.emoji.open();
        k.tick_at(Instant::now() + Duration::from_secs(1));
        write("emoji".into(), &k, dark);
        // (and while the space bar leads the caret: nothing on the keys)
        let mut k = ready();
        (k.led, k.pressed) = (Some((0.0, 0.0)), Some(Key::Space));
        k.bare.set(1.0);
        write("bare".into(), &k, dark);
        for t in &tongue::ALL[2..] {
            tongue::tries(t.id);
            write(format!("lang-{}", t.id), &ready(), dark);
        }
        tongue::tries("both");
    }
    wear(look::Settings::default());
}
