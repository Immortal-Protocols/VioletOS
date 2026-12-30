use super::*;
use crate::faceplate::look::{hold_worn, settings_from, wear, Settings, OPTIONS, PHONE_BASE};
use std::sync::{Arc, Mutex};

/// A phone that keeps its settings, for as long as this lives. (Held together with the look.)
pub(in crate::keyboard) struct Phone(pub Arc<Mutex<std::collections::BTreeMap<String, String>>>);
impl Phone {
    pub(in crate::keyboard) fn new() -> Phone {
        let kept: Arc<Mutex<std::collections::BTreeMap<String, String>>> = Arc::default();
        let of = kept.clone();
        crate::device::answers(Some(Box::new(move |line: &str| {
            let words: Vec<&str> = line.split_whitespace().collect();
            let mut kept = of.lock().unwrap();
            match words[..] {
                ["set", key, value] if value.len() <= 64 => { kept.insert(key.into(), value.into()); "ok".into() }
                ["get", key] => kept.get(key).cloned().unwrap_or_else(|| "error".into()),
                _ => "error".into(),
            }
        })));
        Phone(kept)
    }
}
impl Drop for Phone {
    fn drop(&mut self) {
        crate::device::answers(None);
        tries("both");
        wear(Settings::default());
    }
}
fn ids(all: &[&Tongue]) -> String {
    all.iter().map(|t| t.id).collect::<Vec<_>>().join(" ")
}

/// Every language has all letters from a to z once, on ten or eleven keys in the first two rows and seven in the third; the setting knows it; and what is typed for a code has only those.
#[test]
fn every_language_has_all_its_letters() {
    assert_eq!(OPTIONS.iter().find(|o| o.0 == "lang").unwrap().1, ALL.each_ref().map(|t| t.id));
    for t in &ALL {
        let rows = t.rows(false);
        let mut all: Vec<char> = rows.concat().chars().collect();
        assert!((10..=11).contains(&rows[0].chars().count()) && (9..=11).contains(&rows[1].chars().count()) && rows[2].chars().count() == 7 || t.id == "fr", "{}", t.id);
        all.sort();
        let count = all.len();
        all.dedup();
        assert!(all.len() == count && ('a'..='z').all(|c| all.contains(&c)), "{}", t.id);
        let plain = t.rows(true).concat();
        assert!(plain.len() == 26 && plain.bytes().all(|b| b.is_ascii_lowercase()), "{}: {plain}", t.id);
        // its own marked letters can be had: on a key, or by holding the letter under it
        for own in t.own.chars() {
            assert!(('a'..='z').any(|c| t.offers(c).contains(&own)), "{}: nowhere {own}", t.id);
        }
    }
}

/// What a held letter offers begins with itself, then come the language's own; never more than there is room for, none twice, and the phone's font has every one of them, small and large.
#[test]
fn a_held_letter_offers_what_the_language_has() {
    let f = crate::faceplate::Typography::load();
    let (small, large) = (crate::faceplate::Style { mono: false, size: 22.0, line: 24.0, weight: 400, tracking_em: 0.0, uppercase: false }, 40);
    let drawn = |c: char| { let mut cv = crate::Canvas::new(large * 2, large * 2); f.label(&mut cv, small, &c.to_string(), 8.0, 8.0, 0xFFFF_FFFF); cv.px.to_vec() };
    let missing = drawn('\u{10FFFD}');
    for t in &ALL {
        for (c, _) in MARKS {
            let all = t.offers(c);
            assert!(all[0] == c && (2..=MOST).contains(&all.len()) && all.iter().enumerate().all(|(i, a)| !all[..i].contains(a)), "{} {c}: {all:?}", t.id);
            for one in all {
                assert!(drawn(one) != missing && drawn(capital(one)) != missing, "the font has no {one} or {}", capital(one));
            }
        }
    }
    let of = |id: &str, c: char| one(id).unwrap().offers(c).into_iter().take(3).collect::<String>();
    assert_eq!((of("de", 'a'), of("both", 'u'), of("sv", 'a'), of("fr", 'e'), of("en", 'a'), of("de", 'q')), ("aäà".into(), "uüù".into(), "aåä".into(), "eéè".into(), "aàá".into(), String::new()));
    assert_eq!((capital('ä'), capital('ß'), capital('é'), capital('€')), ('Ä', 'ß', 'É', '€'));
}

/// As the phone comes English and German are on, and both can be had at once. One more switched on can be chosen; one that is written and switched off gives way; the last one cannot be switched off.
#[test]
fn languages_are_switched_on_and_off() {
    let _look = hold_worn();
    wear(settings_from(PHONE_BASE));
    // (what the look says is what is written)
    assert_eq!((of(&settings_from(PHONE_BASE)).id, of(&settings_from(&[PHONE_BASE, &[("lang", "sv")][..]].concat())).id), ("both", "sv"));
    let phone = Phone::new();
    assert_eq!((ids(&on()), ids(&choices()), now().id), ("en de".into(), "both en de".into(), "both"));
    switch("fr", true);
    assert_eq!((ids(&choices()), phone.0.lock().unwrap()["fp.langs"].as_str()), ("both en de fr".into(), "en_de_fr"));
    choose("fr");
    assert_eq!((now().id, phone.0.lock().unwrap()["fp.lang"].as_str()), ("fr", "fr"));
    switch("de", false);
    assert_eq!((ids(&choices()), now().id), ("en fr".into(), "fr"));
    switch("fr", false);
    assert_eq!((ids(&choices()), now().id), ("en".into(), "en"));
    switch("en", false);
    switch("xx", true);
    assert_eq!((ids(&choices()), now().id), ("en".into(), "en"), "the last one stays, and there is no other");
    // (both at once is what goes where one of the two does)
    switch("de", true);
    choose("both");
    switch("en", false);
    assert_eq!((ids(&choices()), now().id), ("de".into(), "de"));
}

/// What a keyboard in that language makes of what is typed on its own keys, each letter in the middle of its key.
fn types(lang: &str, what: &str) -> (String, [String; 3]) {
    use super::super::*;
    tries(lang);
    let mut k = Keyboard::default();
    k.stand();
    let (mut text, mut now) = (String::new(), Instant::now());
    for c in what.chars() {
        let key = if c == ' ' { Key::Space } else { Key::Char(c) };
        let (_, x, y, w, h) = *k.all(Page::Letters).iter().find(|k| k.0 == key).unwrap_or_else(|| panic!("{lang} has no {c}"));
        for kind in [TOUCH_DOWN, TOUCH_UP] {
            now += Duration::from_millis(60);
            for key in k.touch_at(kind, fp::px(x + w / 2.0), fp::px(y + h / 2.0), &text, now) {
                k.press_at(key, &mut text, 90, now);
            }
            k.tick_at(now);
        }
    }
    for _ in 0..20 {
        now += Duration::from_millis(30);
        k.tick_at(now);
    }
    (text, k.row.as_ref().map_or_else(Default::default, |r| r.shows()))
}

/// The guesses are of the language that is chosen. Both at once mend in both; German alone mends German and leaves English as it is typed, and the other way round; a language the phone has no words of leaves everything as it is. The keys of
/// each stand where its people have them, and a slip on them is mended by where they stand.
#[test]
fn what_is_guessed_is_of_the_language_that_is_chosen() {
    let _look = hold_worn();
    assert_eq!(types("both", "ich gehe navh hause ").0.to_lowercase(), "ich gehe nach hause ");
    assert_eq!(types("both", "i will be tgere ").0.to_lowercase(), "i will be there ");
    // z and y have changed places on German keys
    assert_eq!(types("de", "ich gehe jetyt nach hause ").0.to_lowercase(), "ich gehe jetzt nach hause ");
    assert_eq!(types("de", "zwei schöne tage ").0.to_lowercase(), "zwei schöne tage ");
    assert_eq!(types("en", "i will be tgere ").0.to_lowercase(), "i will be there ");
    let (_, row) = types("en", "Than".to_lowercase().as_str());
    assert!(row.iter().all(|w| !w.contains(['ä', 'ö', 'ü'])), "{row:?}");
    let (german, english) = (types("de", "wir ").1, types("en", "we ").1);
    assert!(german.iter().all(|w| !w.is_empty()) && english.iter().all(|w| !w.is_empty()) && german != english, "{german:?} {english:?}");
    for lang in ["fr", "es", "it", "pt", "nl", "sv", "da", "nb"] {
        assert_eq!(types(lang, "navh tgere "), ("navh tgere ".to_string(), Default::default()), "{lang}");
    }
    wear(Settings::default());
}

/// The language is changed while the keyboard stands: the next touch falls on the new keys, and the words are of the new one.
#[test]
fn the_keyboard_follows_at_once() {
    use super::super::*;
    let _look = hold_worn();
    wear(settings_from(PHONE_BASE));
    let _phone = Phone::new();
    let mut k = Keyboard::default();
    k.stand();
    let (now, key_at) = (Instant::now(), |k: &Keyboard| k.key_at(fp::px(195.0), fp::px(tray_top() + row::ROOM + 20.0)));
    k.tick_at(now);
    assert_eq!((key_at(&k), k.row.is_some()), (Some(Key::Char('y')), true));
    choose("de");
    k.tick_at(now);
    assert_eq!((key_at(&k), k.row.is_some()), (Some(Key::Char('z')), true));
    choose("fr");
    k.tick_at(now);
    assert_eq!((k.key_at(fp::px(20.0), fp::px(tray_top() + row::ROOM + 20.0)), k.row.is_some()), (Some(Key::Char('a')), false));
    choose("both");
    k.tick_at(now);
    assert!(k.row.is_some());
}
