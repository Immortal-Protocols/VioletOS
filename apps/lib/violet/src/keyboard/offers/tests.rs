use super::*;
use crate::faceplate::look::{hold_worn, settings_from, wear, PHONE_BASE, Settings};

fn wears(lang: &str) {
    wear(settings_from(PHONE_BASE));
    tongue::tries(lang);
}
fn at(k: &Keyboard, c: char) -> (f32, f32) {
    let all = k.all(k.page);
    let k = all.iter().find(|k| k.0 == Key::Char(c)).unwrap_or_else(|| panic!("no {c}"));
    (k.1 + k.3 / 2.0, k.2 + k.4 / 2.0)
}
fn picture(k: &Keyboard) -> Vec<u32> {
    let mut c = Canvas::new(720, 1600);
    k.draw(&mut c, &Fonts::faceplate());
    c.px.to_vec()
}
/// A finger comes down on `c`, stays for `ms`, goes `by` cells along and lifts: what is written.
fn holds(k: &mut Keyboard, c: char, ms: u64, by: f32) -> String {
    let (mut text, (x, y), t) = (String::new(), at(k, c), Instant::now());
    let mut out = k.touch_at(TOUCH_DOWN, fp::px(x), fp::px(y), "", t);
    for n in 0..=ms / 16 {
        out.extend(k.tick_at(t + Duration::from_millis(16 * n)).0);
    }
    let t = t + Duration::from_millis(ms);
    for step in 1..=6 {
        out.extend(k.touch_at(TOUCH_MOVE, fp::px(x + by * CELL.0 * step as f32 / 6.0), fp::px(y), "", t));
    }
    out.extend(k.touch_at(TOUCH_UP, fp::px(x + by * CELL.0), fp::px(y), "", t));
    for key in out {
        k.press_at(key, &mut text, 63, t);
    }
    text
}

/// A letter that is held offers its marked ones: the finger goes along them and writes the one it is on. Lifted before that, or where nothing is offered, it is the letter itself; a capital is a capital.
#[test]
fn a_held_letter_is_written_with_its_mark() {
    let _look = hold_worn();
    wears("both");
    let k = || Keyboard::default().without_words();
    assert_eq!([holds(&mut k(), 'a', 100, 0.0), holds(&mut k(), 'a', 700, 0.0), holds(&mut k(), 'a', 700, 1.0), holds(&mut k(), 'a', 700, 2.0)], ["a", "a", "ä", "à"]);
    // (at the right they go to the left; far out it stays on the last one)
    assert_eq!([holds(&mut k(), 'o', 700, -1.0), holds(&mut k(), 'o', 700, -30.0), holds(&mut k(), 's', 700, 1.0), holds(&mut k(), 'q', 700, 0.0)], ["ö", "õ", "ß", "q"]);
    let mut large = k();
    large.shift = Shift::Once;
    assert_eq!((holds(&mut large, 'u', 700, -1.0), large.shift), ("Ü".into(), Shift::Off));
    let mut signs = k();
    signs.page = Page::Symbols;
    assert_eq!((holds(&mut signs, '$', 700, 1.0), signs.offers.is_none()), ("€".into(), true));
    // and in a password nothing is offered
    let mut exact = Keyboard { exact: true, ..k() };
    assert_eq!(holds(&mut exact, 'a', 700, 1.0).chars().count(), 1);
    assert!(holds(&mut exact, 'a', 700, 1.0).is_ascii());
    wear(Settings::default());
}

/// They stand over their key, the first one right over it, and never beyond the glass; the head's corners go round those of what lies in it at the same distance on all sides. It is there with one picture, and goes with one.
#[test]
fn they_stand_over_their_key() {
    let _look = hold_worn();
    for lang in ["both", "de", "fr", "da"] {
        wears(lang);
        let k = Keyboard::default().without_words();
        for (key, x, y, w, _) in k.all(Page::Letters) {
            let Key::Char(c) = key else { continue };
            let Some(o) = Offers::of(c, (x, y, w)) else { continue };
            assert!(o.x >= 0.0 && o.x + o.wide() <= 360.0, "{lang} {c}: {o:?}");
            assert!((o.cell(0) + CELL.0 / 2.0 - x - w / 2.0).abs() < 6.5, "{lang} {c}: over its key, but for what the glass ends it at");
            let ends: Vec<f32> = (0..o.all.len()).map(|n| o.cell(n)).collect();
            assert!((ends.iter().copied().fold(f32::MAX, f32::min) - o.x - ROUND_THEM).abs() < 0.01 && (o.x + o.wide() - ends.iter().copied().fold(0.0, f32::max) - CELL.0 - ROUND_THEM).abs() < 0.01);
        }
    }
    wears("both");
    let mut k = Keyboard::default().without_words();
    k.stand();
    let ((x, y), t) = (at(&k, 'e'), Instant::now());
    let rest = picture(&k);
    k.touch_at(TOUCH_DOWN, fp::px(x), fp::px(y), "", t);
    let head = picture(&k);
    assert!(k.next_tick().is_some_and(|at| at <= t + HOLDS));
    assert!(!k.tick_at(t + HOLDS - Duration::from_millis(10)).1 && picture(&k) == head);
    assert!(k.tick_at(t + HOLDS).1 && !k.is_drawn());
    let more = picture(&k);
    assert!(more != head && !k.tick_at(t + HOLDS * 2).1 && picture(&k) == more, "all of it is there at once");
    k.touch_at(TOUCH_MOVE, fp::px(x + CELL.0), fp::px(y), "", t + HOLDS * 2);
    assert!(!k.is_drawn() && picture(&k) != more, "the next one");
    k.touch_at(TOUCH_UP, fp::px(x + CELL.0), fp::px(y), "", t + HOLDS * 2);
    assert!(picture(&k) == rest, "and it has gone");
    wear(Settings::default());
}

/// On German keys ä, ö and ü are written at one touch, and a word that has them stays as it was typed. In every language each key can be hit, and none lies over another.
#[test]
fn each_language_has_its_keys() {
    let _look = hold_worn();
    for t in &tongue::ALL {
        wears(t.id);
        let k = Keyboard::default().without_words();
        let all = k.all(Page::Letters);
        for (i, a) in all.iter().enumerate() {
            assert!(a.1 >= SIDE - 0.01 && a.1 + a.3 <= 360.0 - SIDE + 0.01 && a.3 > 24.0, "{} {:?}", t.id, a.0);
            assert!(all[..i].iter().all(|b| a.1 + a.3 <= b.1 + 0.01 || b.1 + b.3 <= a.1 + 0.01 || a.2 + a.4 <= b.2 || b.2 + b.4 <= a.2), "{}: {:?} lies over another", t.id, a.0);
            assert_eq!(k.key_at(fp::px(a.1 + a.3 / 2.0), fp::px(a.2 + a.4 / 2.0 + LIFT)), Some(a.0));
        }
    }
    wears("de");
    let mut k = Keyboard::default();
    let (mut text, mut now) = (String::new(), Instant::now());
    for c in "schön für größe hätte müssen äpfel ".chars() {
        let key = if c == ' ' { Key::Space } else { Key::Char(c) };
        let all = k.all(Page::Letters);
        // (ß has no key: it comes of a held s)
        let Some(k_) = all.iter().find(|k| k.0 == key) else { k.press_at(key, &mut text, 90, now); continue };
        for kind in [TOUCH_DOWN, TOUCH_UP] {
            now += Duration::from_millis(60);
            for key in k.touch_at(kind, fp::px(k_.1 + k_.3 / 2.0), fp::px(k_.2 + k_.4 / 2.0), &text, now) {
                k.press_at(key, &mut text, 90, now);
            }
        }
    }
    assert_eq!(text.to_lowercase(), "schön für größe hätte müssen äpfel ");
    wear(Settings::default());
}

/// For the eye: KEYBOARD_OFFERS=FILE.ppm: what a, e, o and u offer, German keys and Danish ones, by day and in the dark.
#[test]
fn pictures_of_what_is_offered() {
    let Ok(file) = std::env::var("KEYBOARD_OFFERS") else { return };
    let _look = hold_worn();
    let (w, h) = (3 * 720, 2 * 620);
    let mut out = vec![0u32; w * h];
    for (n, (lang, c, dark)) in [("both", 'e', false), ("de", 'o', false), ("da", 'a', false), ("both", 'a', true), ("de", 's', true), ("fr", 'e', true)].into_iter().enumerate() {
        wears(lang);
        let mut k = Keyboard::with_action("send");
        k.stand();
        let ((x, y), t) = (at(&k, c), Instant::now());
        k.touch_at(TOUCH_DOWN, fp::px(x), fp::px(y), "", t);
        k.tick_at(t + HOLDS);
        k.offers.as_mut().unwrap().at = 1;
        let mut cv = Canvas::new(720, 1600);
        cv.fill(cv.bounds(), if dark { 0xFF00_0000 } else { 0xFFFF_FFFF });
        if dark { k.draw_dark(&mut cv, &Fonts::faceplate()) } else { k.draw(&mut cv, &Fonts::faceplate()) }
        for v in 0..620 {
            let to = (n / 3 * 620 + v) * w + n % 3 * 720;
            out[to..to + 720].copy_from_slice(&cv.px[(980 + v) * 720..(981 + v) * 720]);
        }
    }
    let mut raw = format!("P6 {w} {h} 255\n").into_bytes();
    raw.extend(out.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
    std::fs::write(file, raw).unwrap();
    wear(Settings::default());
}
