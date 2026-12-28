use super::*;
use crate::{device::TOUCH_MOVE, faceplate::{self as fp, SCALE}, select::{tests::{one_look, OneLook}, Word}};

const BODY: Style = Style { mono: false, size: 14.0, line: 20.0, weight: 400, tracking_em: -0.006, uppercase: false };

/// A page with a field, drawn as the stores' are, and a hand.
struct Phone {
    field: Field,
    text: String,
    keys: Keyboard,
    f: Typography,
    cv: Canvas,
    dots: bool,
    shown: String,
    _look: OneLook,
}
impl Phone {
    fn new(text: &str) -> Phone {
        let mut p = Phone { field: Field::new(120), text: text.into(), keys: Keyboard::default().leading(), f: Typography::load(), cv: Canvas::new(crate::W, crate::H), dots: false, shown: String::new(), _look: one_look() };
        p.frame();
        p
    }
    fn frame(&mut self) {
        let words = if self.dots { "•".repeat(self.text.chars().count()) } else { self.text.clone() };
        let (f, shown) = (&self.f, &mut self.shown);
        self.field.around(&mut self.cv, f, &self.text, |cv| {
            cv.fill(cv.bounds(), 0xFFFF_FFFF);
            let part = here(f, BODY, &words, 62.0, 90.0, 230.0).expect("a field has it in hand");
            f.label(cv, BODY, &words[part.clone()], 62.0, 90.0, 0xFF00_0000);
            *shown = words[part].into();
        });
    }
    fn turns(&mut self, ms: u64) -> bool {
        let mut took = false;
        for _ in 0..ms.div_ceil(16) {
            let last = self.field.0.borrow().last.unwrap_or_else(crate::frame::time);
            self.field.0.borrow_mut().last = Some(last + Duration::from_millis(16));
            self.field.step(&self.text, &self.keys);
            took |= self.field.took();
            self.frame();
        }
        took
    }
    fn touch(&mut self, kind: u16, x: f32, y: f32) -> Option<Did> {
        let did = self.field.touch(&mut self.text, kind, x, y);
        self.frame();
        did
    }
    fn tap(&mut self, x: f32) -> Option<Did> {
        self.touch(TOUCH_DOWN, x, 100.0);
        self.turns(48);
        let did = self.touch(TOUCH_UP, x, 100.0);
        self.turns(64);
        did
    }
    fn x(&self, part: &str) -> f32 {
        62.0 + self.f.width(BODY, &self.shown[..self.shown.find(part).unwrap()])
    }
    fn word(&mut self, word: Word) -> Option<Did> {
        let (x, y) = self.field.word_at(word).unwrap_or_else(|| panic!("no {word:?}"));
        self.touch(TOUCH_DOWN, x, y);
        self.turns(48);
        let did = self.touch(TOUCH_UP, x, y);
        self.turns(300);
        did
    }
}

impl Phone {
    /// The middle of the caret on the glass, in pixels: the picture against the same one without it. None: there is none.
    fn caret(&mut self) -> Option<f32> {
        let mut bare = Canvas::new(crate::W, crate::H);
        bare.fill(bare.bounds(), 0xFFFF_FFFF);
        self.f.label(&mut bare, BODY, &self.shown, 62.0, 90.0, 0xFF00_0000);
        let at: Vec<usize> = (0..bare.px.len()).filter(|i| bare.px[*i] != self.cv.px[*i]).map(|i| i % crate::W).collect();
        Some((at.iter().min()? + at.iter().max()? + 1) as f32 / 2.0)
    }
    fn types(&mut self, key: Key) {
        self.field.press(&mut self.keys, key, &mut self.text, 120);
    }
}

/// The owner, 28 December: "cursor jumps around". On the phone it stood in or before the last letter for a picture or more after each one. Whatever an application does between a key and its picture, and
/// in whatever order, the caret stands behind the letter in the very picture the letter comes in: typed at the end, in the middle, and taken away; a long text, too.
#[test]
fn the_caret_stands_behind_the_letter_in_the_letters_own_picture() {
    for stepped in 0..3 {
        let mut p = Phone::new("");
        let holds = |p: &mut Phone, what: &str| {
            for _ in 0..stepped {
                p.field.step(&p.text, &p.keys);
            }
            p.frame();
            for picture in 0..3 {
                let at = p.field.0.borrow().take.at(ID).unwrap();
                let from = p.field.0.borrow().from;
                let (before, after) = (p.text[..at].chars().last(), p.text[at..].chars().next());
                let want = fp::px(62.0 + p.f.width(BODY, &p.text[from..at]) + if p.text.is_empty() { 0.0 } else { crate::select::clear(before, after) });
                let is = p.caret().unwrap_or(-1.0);
                assert!((is - want as f32).abs() <= 2.5, "{what}, stepped {stepped}, picture {picture}: {:?} is at {is} and not at {want}", p.text);
                p.field.step(&p.text, &p.keys);
                p.frame();
            }
        };
        for c in "the quick brown fox jumps over the lazy dog and goes on".chars() {
            p.types(if c == ' ' { Key::Space } else { Key::Char(c) });
            holds(&mut p, "typed");
        }
        for _ in 0..40 {
            p.types(Key::Back);
            holds(&mut p, "taken away");
        }
        p.tap(62.0);
        for c in "abc".chars() {
            p.types(Key::Char(c));
            holds(&mut p, "in the middle");
        }
    }
}

/// The application changes what was written, or gives it back late: whoever writes in the middle goes on there, and at the end behind it.
#[test]
fn a_text_that_comes_back_changed_leaves_the_caret_between_its_letters() {
    for (was, before, is, stands) in [
        ("tide  table", "tide ", "tide table", "tide "),
        ("tide table", "tide", "The tide table", "The tide"),
        ("tide table", "tide", "tide table and more", "tide"),
        ("tide table", "tide table", "Tide table.", "Tide table."),
        ("tide table", "tide ta", "tide chart", "tide chart"),
        ("tide table", "ti", "", ""),
        ("tide table", "ti", "moon", "moon"),
    ] {
        let mut p = Phone::new(was);
        p.field.0.borrow_mut().with(was, |take, _, texts| take.take(&texts[0], before.len()..before.len()));
        p.frame();
        assert_eq!(p.field.before(was), before);
        p.text = is.into();
        assert_eq!(p.field.before(is), stands, "asked before it is drawn");
        p.frame();
        assert_eq!(p.field.before(is), stands, "{was:?} to {is:?}");
        p.types(Key::Char('x'));
        assert_eq!(p.text, format!("{stands}x{}", &is[stands.len()..]));
    }
}

#[test]
fn an_empty_field_has_its_caret_before_anything_is_typed_and_only_while_one_can_type() {
    let caret = |p: &Phone| (0..p.cv.px.len()).filter(|i| p.cv.px[*i] != 0xFFFF_FFFF).count();
    let mut p = Phone::new("");
    assert!((40..200).contains(&caret(&p)), "{}", caret(&p));
    p.turns(100);
    assert!((40..200).contains(&caret(&p)));
    // without a keyboard there is none; and with one again it is back
    p.field.awake(false);
    p.turns(400);
    assert_eq!(caret(&p), 0);
    p.field.awake(true);
    p.turns(200);
    assert!(caret(&p) > 40);
    // a field that is left and opened again begins anew
    p.field.clear();
    p.frame();
    assert!(caret(&p) > 40);
}

/// What could be written there stands where it will stand once it is written, to the pixel, and the caret before it.
#[test]
fn the_hint_stands_where_the_words_will_and_the_caret_touches_neither() {
    let f = Typography::load();
    let picture = |text: &str, awake: bool| {
        let (field, mut cv) = (Field::new(40), Canvas::new(crate::W, 400));
        field.awake(awake);
        field.around(&mut cv, &f, text, |cv| {
            cv.fill(cv.bounds(), 0xFFFF_FFFF);
            if text.is_empty() {
                hint(cv, &f, BODY, "tide table", 62.0, 90.0, 230.0, 0xFF00_0000);
            }
            let part = here(&f, BODY, text, 62.0, 90.0, 230.0).unwrap();
            f.label(cv, BODY, &text[part], 62.0, 90.0, 0xFF00_0000);
        });
        cv
    };
    let inked = |cv: &Canvas| (0..cv.px.len()).filter(|i| cv.px[*i] != 0xFFFF_FFFF).collect::<Vec<_>>();
    let words = picture("tide table", false);
    assert!(words.px[..] == picture("", false).px[..], "the same words in the same place");
    let caret: Vec<usize> = inked(&picture("", true)).into_iter().filter(|i| words.px[*i] == 0xFFFF_FFFF).collect();
    let (left, right) = (caret.iter().map(|i| i % crate::W).min().unwrap(), caret.iter().map(|i| i % crate::W).max().unwrap());
    assert_eq!((left, right), (116, 119), "2 wide, 3 before the words");
    let first = inked(&words).into_iter().map(|i| i % crate::W).min().unwrap();
    assert!(first >= right + 3, "the ground is seen between the two: {right} {first}");
    // a field that says nothing has it where its first letter will be
    let bare = Field::new(40);
    let mut cv = Canvas::new(crate::W, 400);
    bare.around(&mut cv, &f, "", |cv| {
        cv.fill(cv.bounds(), 0xFFFF_FFFF);
        here(&f, BODY, "", 62.0, 90.0, 230.0)
    });
    let at = inked(&cv);
    assert_eq!((at.iter().map(|i| i % crate::W).min(), at.iter().map(|i| i % crate::W).max()), (Some(122), Some(125)));
}

/// While nothing happens it wakes the application only for the pictures there are: as the caret goes, and as it comes.
#[test]
fn a_caret_that_stands_asks_for_no_pictures() {
    let p = Phone::new("tide");
    let since = |ms: u64| {
        let mut i = p.field.0.borrow_mut();
        let at = Instant::now() + Duration::from_secs(60);
        i.last = Some(at);
        i.with("tide", |take, f, texts| take.step(f, texts, at));
        i.take.caret_still(at - Duration::from_millis(ms));
    };
    for (still, waits) in [(100, 350..450), (560, 0..25), (700, 100..200), (900, 0..25)] {
        since(still);
        let ms = p.field.wait().as_millis() as u64;
        assert!(waits.contains(&ms), "after {still} ms it waits for {ms}");
    }
}

#[test]
fn a_search_has_a_caret_words_to_take_and_a_menu() {
    let mut p = Phone::new("tide table");
    assert_eq!((p.shown.as_str(), p.field.before(&p.text)), ("tide table", "tide table"));
    let x = p.x("table") + 14.0;
    assert_eq!((p.tap(x), p.tap(x)), (Some(Did::Yes), Some(Did::Caret(10))), "the caret stands at that end of the word already");
    p.turns(400);
    assert_eq!(p.field.taken(&p.text), "table");
    for c in "pool".chars() {
        p.field.press(&mut p.keys, Key::Char(c), &mut p.text, 120);
    }
    assert_eq!(p.text, "tide pool");
    p.turns(300);
    // in front of the first word one writes there, and one that has nothing says so
    assert_eq!(p.tap(60.0), Some(Did::Caret(0)));
    p.field.press(&mut p.keys, Key::Typed('s'), &mut p.text, 120);
    assert_eq!((p.text.as_str(), p.field.before(&p.text)), ("stide pool", "s"));
    assert_eq!(p.touch(TOUCH_DOWN, 180.0, 400.0), None);
    assert_eq!(p.touch(TOUCH_UP, 180.0, 400.0), None, "elsewhere it is the page's");
}

#[test]
fn of_a_long_text_the_part_is_seen_in_which_one_writes() {
    let long = "the quick brown fox jumps over the lazy dog and runs down to the sea";
    let mut p = Phone::new(long);
    assert!(long.ends_with(&p.shown) && p.shown.len() < 45, "{}", p.shown);
    assert!(p.f.width(BODY, &p.shown) <= 230.0);
    // the caret goes to the left with a finger that stays at that end, and the text with it
    let start = p.x(&p.shown.clone()[10..12]);
    p.touch(TOUCH_DOWN, start, 100.0);
    assert!(p.turns(420), "it took the finger");
    p.touch(TOUCH_MOVE, 50.0, 100.0);
    p.turns(3000);
    assert!(long.starts_with(&p.shown), "{}", p.shown);
    assert_eq!(p.touch(TOUCH_UP, 50.0, 100.0), Some(Did::Caret(0)));
    p.turns(200);
    // and back again: what is taken grows to its very end
    let x = p.x("quick") + 10.0;
    p.tap(x);
    p.turns(500);
    p.tap(x);
    p.tap(x);
    p.turns(300);
    assert_eq!(p.field.taken(&p.text), "quick");
    let end = p.x("quick") + p.f.width(BODY, "quick");
    p.touch(TOUCH_DOWN, end + 2.0, 116.0);
    p.touch(TOUCH_MOVE, 200.0, 116.0);
    p.touch(TOUCH_MOVE, 330.0, 116.0);
    p.turns(3500);
    assert_eq!(p.field.taken(&p.text), &long[4..]);
    assert!(long.ends_with(&p.shown));
    p.touch(TOUCH_UP, 330.0, 116.0);
    // short again, all of it is seen
    p.field.press(&mut p.keys, Key::Back, &mut p.text, 120);
    p.frame();
    assert_eq!((p.text.as_str(), p.shown.as_str()), ("the", "the"));
}

/// All of a long name is taken, and only its end can be seen: no handle stands at the side of the field as if it began there, and a finger there has none. As soon as it is in sight it is there.
#[test]
fn an_end_that_is_out_of_sight_has_no_handle() {
    let long = "the quick brown fox jumps over the lazy dog and runs down to the sea";
    let mut p = Phone::new(long);
    p.turns(300);
    let x = p.x("sea") + 6.0;
    p.tap(x);
    p.tap(x);
    p.turns(400);
    assert_eq!(p.field.taken(&p.text), "sea");
    assert!(p.word(Word::All).is_some());
    p.turns(600);
    assert_eq!(p.field.taken(&p.text), long);
    // (the head over the beginning would be over the first letter that is seen)
    let ink = |p: &Phone, x: f32| (120..176).any(|y| p.cv.px[y * crate::W + (x * SCALE) as usize] & 0xff < 90);
    assert!(long.ends_with(&p.shown) && !ink(&p, 60.0) && !ink(&p, 61.0), "{}", p.shown);
    p.touch(TOUCH_DOWN, 60.0, 84.0);
    p.touch(TOUCH_MOVE, 90.0, 84.0);
    assert_eq!(p.field.taken(&p.text), long, "nothing is pulled there");
    p.touch(TOUCH_UP, 90.0, 84.0);
    // short, both of its ends are seen
    let mut p = Phone::new("the sea");
    p.turns(300);
    let x = p.x("sea") + 6.0;
    p.tap(x);
    p.tap(x);
    p.turns(400);
    p.word(Word::All);
    p.turns(600);
    assert!(p.field.taken(&p.text) == "the sea" && ink(&p, 60.5));
}

#[test]
fn a_password_shows_dots_or_itself_and_is_never_copied() {
    let mut p = Phone::new("läm");
    p.dots = true;
    p.field.dots(true);
    p.frame();
    assert_eq!(p.shown, "•••");
    p.tap(68.0);
    p.tap(68.0);
    p.turns(400);
    assert_eq!(p.field.taken(&p.text), "läm", "all of it");
    assert!([Word::Copy, Word::Cut, Word::Violet, Word::All].iter().all(|w| p.field.word_at(*w).is_none()));
    p.field.press(&mut p.keys, Key::Typed('x'), &mut p.text, 120);
    assert_eq!(p.text, "x");
    // shown, one takes it word by word, and still nothing goes out
    (p.dots, p.text) = (false, "blue lamp".into());
    p.field.dots(false);
    p.turns(400);
    let x = p.x("lamp") + 8.0;
    p.tap(x);
    p.tap(x);
    p.turns(400);
    assert_eq!(p.field.taken(&p.text), "lamp");
    assert!([Word::Copy, Word::Cut, Word::Violet].iter().all(|w| p.field.word_at(*w).is_none()));
    assert!(p.word(Word::All).is_some() && p.field.taken(&p.text) == "blue lamp");
}

#[test]
fn a_field_of_several_lines_is_one_text() {
    let f = Typography::load();
    let mut keys = Keyboard::default().leading();
    let mut text = String::from("Snow falls behind your tiles, slowly. It rests when the phone does.\n\nAnd in June ");
    let field = Field::new(400);
    let mut cv = Canvas::new(crate::W, crate::H);
    let mut frame = |field: &Field, text: &str, keys: &Keyboard| {
        field.step(text, keys);
        let lines = wrap(&f, BODY, text, 200.0);
        field.around(&mut cv, &f, text, |cv| {
            cv.fill(cv.bounds(), 0xFFFF_FFFF);
            assert!(here_in_lines(BODY, &lines, 30.0, 300.0, 200.0));
            for (n, l) in lines.iter().enumerate() {
                f.label(cv, BODY, l, 30.0, 300.0 + 20.0 * n as f32, 0xFF00_0000);
            }
        });
        lines
    };
    let lines = frame(&field, &text, &keys);
    assert_eq!((lines.concat().len() + 2, lines[lines.len() - 1].as_str()), (text.len(), "And in June "), "the space one has just typed is there");
    // two taps in the second line, typed over; then two under each other are taken in one go
    let at = |lines: &[String], word: &str| {
        let n = lines.iter().position(|l| l.contains(word)).unwrap();
        (30.0 + f.width(BODY, &lines[n][..lines[n].find(word).unwrap()]) + 6.0, 300.0 + 20.0 * n as f32 + 10.0)
    };
    let mut twice = |text: &mut String, keys: &Keyboard, (x, y): (f32, f32)| {
        for _ in 0..2 {
            field.touch(text, TOUCH_DOWN, x, y);
            field.touch(text, TOUCH_UP, x, y);
            frame(&field, text, keys);
        }
    };
    let place = at(&lines, "slowly");
    twice(&mut text, &keys, place);
    assert_eq!(field.taken(&text), "slowly");
    for c in "softly".chars() {
        field.press(&mut keys, Key::Typed(c), &mut text, 400);
    }
    assert!(text.contains("your tiles, softly. It rests") && field.before(&text).ends_with("softly"), "{text}");
    let lines = frame_of(&field, &f, &text, &keys);
    let (from, to) = (at(&lines, "rests"), at(&lines, "June"));
    twice(&mut text, &keys, from);
    assert_eq!(field.taken(&text), "rests");
    let end = (from.0 - 6.0 + f.width(BODY, "rests") + 2.0, from.1 + 16.0);
    field.touch(&mut text, TOUCH_DOWN, end.0, end.1);
    field.touch(&mut text, TOUCH_MOVE, end.0, end.1 + 30.0);
    field.touch(&mut text, TOUCH_MOVE, to.0 - 6.0 + f.width(BODY, "June"), to.1 + 16.0);
    assert_eq!(field.taken(&text), "rests when the phone does.\n\nAnd in June");
    // what lies under the head of the page is not touched
    field.touch(&mut text, TOUCH_UP, to.0, to.1);
    field.clear();
    frame_of(&field, &f, &text, &keys);
    field.between(330.0, 700.0);
    assert_eq!((field.touch(&mut text, TOUCH_DOWN, 60.0, 306.0), field.touch(&mut text, TOUCH_UP, 60.0, 306.0)), (None, None));
}
fn frame_of(field: &Field, f: &Typography, text: &str, keys: &Keyboard) -> Vec<String> {
    field.step(text, keys);
    let lines = wrap(f, BODY, text, 200.0);
    field.around(&mut Canvas::new(crate::W, crate::H), f, text, |_| here_in_lines(BODY, &lines, 30.0, 300.0, 200.0));
    lines
}

#[test]
fn all_of_a_name_is_taken_at_first_and_a_page_that_moves_lets_go() {
    let mut p = Phone::new("Notes");
    p.field.all();
    p.frame();
    assert_eq!(p.field.taken(&p.text), "Notes");
    p.field.press(&mut p.keys, Key::Typed('J'), &mut p.text, 24);
    assert_eq!(p.text, "J");
    p.turns(300);
    // the picture of a page that moves: the same words in the same place, and nothing over them
    p.text = "tide table".into();
    p.turns(300);
    let (x, bare) = (p.x("table") + 14.0, |p: &mut Phone| {
        let mut cv = Canvas::new(crate::W, crate::H);
        let part = p.field.bare(&p.text, || here(&p.f, BODY, &p.text, 62.0, 90.0, 230.0)).unwrap();
        cv.fill(cv.bounds(), 0xFFFF_FFFF);
        p.f.label(&mut cv, BODY, &p.text[part], 62.0, 90.0, 0xFF00_0000);
        cv
    });
    p.tap(x);
    p.tap(x);
    p.turns(400);
    assert!(p.field.goes(&p.text), "something was taken");
    assert_eq!((p.field.taken(&p.text), p.field.before(&p.text), p.field.goes(&p.text)), ("", "tide table", false));
    let still = bare(&mut p);
    p.frame();
    let r = p.field.lives(&p.text);
    assert!(r.len() <= 1 && (0..still.px.len()).filter(|i| still.px[*i] != p.cv.px[*i]).count() <= 4 * 40, "all that differs is the caret");
}

#[test]
fn a_part_of_the_page_without_the_field_changes_nothing_of_it() {
    let mut p = Phone::new("Notes");
    p.field.all();
    p.frame();
    p.turns(200);
    p.cv.set_clip(Rect::new(0, 800, 720, 900));
    p.field.around(&mut p.cv, &p.f, &p.text, |cv| cv.fill(cv.clip(), 0xFFFF_FFFF));
    p.cv.reset_clip();
    assert_eq!(p.field.taken(&p.text), "Notes");
    // it scrolls off the glass: what is taken stays, and is neither seen nor touched
    let mut cv = Canvas::new(crate::W, crate::H);
    p.field.around(&mut cv, &p.f, &p.text, |cv| cv.fill(cv.bounds(), 0xFFFF_FFFF));
    assert!(cv.px.iter().all(|p| *p == 0xFFFF_FFFF) && p.field.taken(&p.text) == "Notes");
    assert_eq!(p.field.touch(&mut p.text, TOUCH_DOWN, 70.0, 100.0), None);
    p.frame();
    p.field.press(&mut p.keys, Key::Typed('J'), &mut p.text, 24);
    assert_eq!(p.text, "J");
}

/// The bar of a store draws nothing of itself outside of the part that is drawn. The row over its field lies outside of it, and Violet's ring in there is drawn again and again: on 28 December that
/// part of the row was the page's ground, a black box in the dark.
#[test]
fn the_row_over_a_field_is_drawn_where_the_field_is_not() {
    let mut p = Phone::new("hello there");
    p.frame();
    let x = p.x("hello") + 6.0;
    p.tap(x);
    p.tap(x);
    p.turns(600);
    p.frame();
    let menu = p.field.0.borrow_mut().with(&p.text, |take, _, texts| take.boxes(texts)).pop().expect("a row of words");
    // (not as far as her ring at its end: that turns by the real clock)
    let part = Rect::new(menu.x0 + 60, menu.y0 + 10, menu.x1 - 160, menu.y0 + 60);
    let whole = p.cv.px.to_vec();
    p.cv.set_clip(part);
    p.field.around(&mut p.cv, &p.f, &p.text, |cv| cv.fill(cv.clip(), 0xFFFF_FFFF));
    p.cv.reset_clip();
    assert!(p.field.taken(&p.text) == "hello" && whole[..] == p.cv.px[..], "{part:?}: {} pixels are others", whole.iter().zip(p.cv.px.iter()).filter(|(a, b)| a != b).count());
}

/// As an application draws that draws only what changes (`turn`), onto the picture that is there: every picture of every movement is, dot for dot, what the page is drawn whole. The word that is taken, its
/// menu that comes, an end that is pulled under the lens, the light through what is copied, what is put in and cut, all of it: nothing of it is beyond what is drawn anew.
#[test]
fn drawn_in_parts_every_picture_is_the_whole_page() {
    let _look = one_look();
    for (dark, smoke) in [(false, false), (true, false), (false, true), (true, true)] {
        fp::look::wear(fp::look::settings_from(if smoke { &[("textmenu", "smoke")] } else { &[] }));
        let f = Typography::load();
        let (paper, ink) = if dark { (0xFF00_0000, 0xFFFF_FFFF) } else { (0xFFFF_FFFF, 0xFF00_0000) };
        let keys = Keyboard::default().leading();
        let mut text = String::from("Low water is at 11:42, so the sand is dry from ten until one. Ask Mara for the key to the boathouse before you go, and bring the blue lamp back.");
        let field = Field::new(400).without_ring();
        field.dark(dark);
        field.room(40.0, 780.0);
        crate::clip::own("half past seven");
        let now = Cell::new(Instant::now() + Duration::from_secs(60));
        let page = |cv: &mut Canvas, text: &str| {
            let lines = wrap(&f, BODY, text, 240.0);
            cv.fill(cv.clip(), paper);
            here_in_lines(BODY, &lines, 40.0, 300.0, 240.0);
            for (n, l) in lines.iter().enumerate() {
                f.label(cv, BODY, l, 40.0, 300.0 + 20.0 * n as f32, ink);
            }
        };
        let mut kept = Canvas::new(crate::W, crate::H);
        field.0.borrow_mut().last = Some(now.get());
        field.around(&mut kept, &f, &text, |cv| page(cv, &text));
        let mut pictures = 0;
        let mut goes = |text: &mut String, what: &str, ms: u64, all_new: bool| {
            for n in 0..ms.div_ceil(16) {
                now.set(now.get() + Duration::from_millis(16));
                field.0.borrow_mut().last = Some(now.get());
                let part = field.turn(text, &keys);
                let whole_page = all_new && n == 0;
                if let Some(r) = part.map(|r| r.intersect(kept.bounds())).filter(|_| !whole_page) {
                    kept.set_clip(r);
                    field.around(&mut kept, &f, text, |cv| page(cv, text));
                    kept.reset_clip();
                } else if whole_page {
                    field.around(&mut kept, &f, text, |cv| page(cv, text));
                }
                let mut whole = Canvas::new(crate::W, crate::H);
                // (the caret is asked for by its own clock, and drawn as it was asked for)
                field.around(&mut whole, &f, text, |cv| page(cv, text));
                let other: Vec<(usize, usize)> = (0..whole.px.len()).filter(|i| whole.px[*i] != kept.px[*i]).map(|i| (i % crate::W, i / crate::W)).collect();
                let box_ = other.iter().fold((9999, 9999, 0, 0), |b, p| (b.0.min(p.0), b.1.min(p.1), b.2.max(p.0), b.3.max(p.1)));
                assert!(other.is_empty(), "{what}, dark {dark}, picture {n}: {} dots are others, in {box_:?}; drawn anew was {part:?}", other.len());
                pictures += 1;
            }
        };
        let at = |text: &str, word: &str| {
            let lines = wrap(&f, BODY, text, 240.0);
            let n = lines.iter().position(|l| l.contains(word)).unwrap();
            (40.0 + f.width(BODY, &lines[n][..lines[n].find(word).unwrap()]) + 8.0, 300.0 + 20.0 * n as f32 + 10.0)
        };
        let twice = |text: &mut String, goes: &mut dyn FnMut(&mut String, &str, u64, bool), word: &str| {
            let (x, y) = at(text, word);
            for _ in 0..2 {
                field.touch(text, TOUCH_DOWN, x, y);
                goes(text, "a finger", 48, false);
                field.touch(text, TOUCH_UP, x, y);
                goes(text, "it lifts", 48, false);
            }
            goes(text, "the menu comes", 600, false);
            assert_eq!(field.taken(text), word);
        };
        let choose = |text: &mut String, goes: &mut dyn FnMut(&mut String, &str, u64, bool), word: Word| {
            let (x, y) = field.word_at(word).unwrap_or_else(|| panic!("no {word:?} for {:?}", field.taken(text)));
            field.touch(text, TOUCH_DOWN, x, y);
            goes(text, "a word is pressed", 64, false);
            let was = text.clone();
            field.touch(text, TOUCH_UP, x, y);
            let new = *text != was;
            goes(text, &format!("{word:?}"), 1200, new);
        };
        twice(&mut text, &mut goes, "boathouse");
        // an end is pulled to the next line and to the side of the glass
        let (x, y) = at(&text, "boathouse");
        let end = (x - 8.0 + f.width(BODY, "boathouse") + 2.0, y + 16.0);
        field.touch(&mut text, TOUCH_DOWN, end.0, end.1);
        for n in 1..=24 {
            field.touch(&mut text, TOUCH_MOVE, end.0 - 8.0 * n as f32, end.1 + n as f32);
            goes(&mut text, "an end is pulled", 16, false);
        }
        field.touch(&mut text, TOUCH_UP, end.0 - 192.0, end.1 + 24.0);
        goes(&mut text, "the menu is back", 600, false);
        choose(&mut text, &mut goes, Word::Copy);
        twice(&mut text, &mut goes, "sand");
        choose(&mut text, &mut goes, Word::All);
        choose(&mut text, &mut goes, Word::Copy);
        twice(&mut text, &mut goes, "lamp");
        choose(&mut text, &mut goes, Word::Cut);
        twice(&mut text, &mut goes, "ten");
        choose(&mut text, &mut goes, Word::Paste);
        assert!(pictures > 600, "{pictures}");
    }
    fp::look::wear(fp::look::settings_from(&[]));
}

#[test]
fn a_page_without_it_draws_as_ever() {
    let f = Typography::load();
    assert_eq!(here(&f, BODY, "tide", 10.0, 10.0, 100.0), None);
    let field = Field::default();
    let mut cv = Canvas::new(crate::W, crate::H);
    field.around(&mut cv, &f, "tide", |cv| cv.fill(cv.bounds(), 0xFFFF_FFFF));
    assert!(cv.px.iter().all(|p| *p == 0xFFFF_FFFF), "and nothing is laid over a page that has no field");
    assert_eq!((field.due(), here(&f, BODY, "tide", 10.0, 10.0, 100.0)), (None, None));
    let _ = fp::SCALE;
}
