use super::super::tests::{picture, shown as scene_of, with_mac, Hand};
use super::*;
use std::sync::{Arc, Mutex};

thread_local!(static DOWN: std::cell::Cell<Option<(Instant, Instant)>> = const { std::cell::Cell::new(None) });

const ANSWER: &str = "Maps was open for two hours and used a tenth of your battery. It doesn’t need to be open now.\n\nI would do this:\n\n1. Close **Maps** when it is not in front\n2. Dim the screen while it leads you";

impl Hand {
    /// So much time goes by, with a picture for each frame, as the main loop makes them.
    fn goes(&mut self, ms: u64) {
        // (the keyboard counts from the moment it was really touched)
        let (down, then) = DOWN.get().unwrap_or((Instant::now(), self.now));
        for _ in 0..ms.div_ceil(16) {
            self.now += Duration::from_millis(16);
            self.a.step_pages_at(self.now);
            self.a.tick_keys(down + self.now.saturating_duration_since(then));
            draw(&self.a, &mut self.cv, &self.f, self.now);
        }
    }
    fn comes_down(&mut self, (x, y): (f32, f32)) {
        self.t_us += 400_000;
        self.a.touch_down(fp::px(x), fp::px(y), self.t_us, &self.f);
        DOWN.set(Some((Instant::now(), self.now)));
    }
    fn goes_to(&mut self, (x, y): (f32, f32)) {
        self.t_us += 16_000;
        self.a.touch_move(fp::px(x), fp::px(y), self.t_us);
        self.goes(16);
    }
    fn taps(&mut self, at: (f32, f32)) {
        self.comes_down(at);
        self.goes(48);
        self.t_us += 48_000;
        self.a.touch_up(self.t_us);
        self.goes(80);
    }
    /// The middle of these words in the last text that has them where one can see them.
    fn on(&mut self, what: &str) -> (f32, f32) {
        let foot = self.a.composer.view.field_top.get();
        let h = self.a.composer.view.hold.get_mut();
        h.with(|_, f, texts| {
            let places = texts.iter().rev().filter_map(|t| {
                let at = t.text.find(what)?;
                let mut rule = violet::select::Rule::default();
                let line = t.line_of(at, false);
                let (a, b) = (rule.x(f, t, line, at), rule.x(f, t, line, at + what.len()));
                Some((t.lines[line].x + (a + b) / 2., t.lines[line].y + 12.)).filter(|p| t.id == WRITTEN || (100. ..foot - 30.).contains(&p.1))
            });
            places.into_iter().next().unwrap_or_else(|| panic!("no {what:?} on the page: {:?}", texts.iter().map(|t| t.text).collect::<Vec<_>>()))
        })
    }
    fn taken(&self) -> String {
        let h = self.a.composer.view.hold.borrow();
        let Some((id, part)) = h.take.taken() else { return String::new() };
        h.texts.iter().find(|t| t.id == id).map_or(String::new(), |t| t.text[part].into())
    }
    /// The word of the menu over what is taken.
    fn word(&mut self, word: violet::select::Word) {
        let (x, y) = self.a.composer.view.hold.borrow().take.word_at(word).unwrap_or_else(|| panic!("no {word:?}"));
        self.taps((x, y));
        self.goes(400);
    }
}
use violet::select::Word;

fn talks() -> (Hand, Arc<Mutex<Vec<String>>>) {
    violet::clip::own("");
    let (mut h, ..) = with_mac();
    let said = Arc::new(Mutex::new(Vec::new()));
    let log = said.clone();
    h.a.sys_hook = Box::new(move |line| {
        log.lock().unwrap().push(line.to_string());
        "ok".into()
    });
    h.a.lines = vec![(true, "What used the most battery?".into()), (false, ANSWER.into())];
    h.look();
    (h, said)
}

#[test]
fn an_answer_is_one_text_again() {
    let f = Typography::load();
    let mut rows = items::Rows::default();
    let set = rows.answer(&f, ANSWER);
    let plain = set.plain();
    assert_eq!(&*plain.text, ANSWER.replace("**", ""), "with the numbers of its list, and its empty lines");
    assert!(plain.lines.iter().all(|l| !plain.text[l.from..l.to].starts_with(['1', '2', ' ', '\n'])), "a number is no part of the line one touches");
    // an address that was broken is whole, and spaces stand where they were
    let long = "Look at https://a.example/a-very-long-path/that-no-line-has-room-for/and-more-of-it and   then go on, please, to the end of it";
    let set = rows.answer(&f, long);
    assert!(set.plain().lines.len() > 2);
    assert_eq!(&*set.plain().text, "Look at https://a.example/a-very-long-path/that-no-line-has-room-for/and-more-of-it and then go on, please, to the end of it");
}

#[test]
fn a_word_of_an_answer_is_copied_and_nothing_but_the_word_says_so() {
    let _look = studio();
    let (mut h, edge) = talks();
    picture(&h.cv, "hold-0");
    let at = h.on("battery. It");
    let at = (at.0 - 20., at.1);
    h.taps(at);
    assert_eq!(h.taken(), "");
    h.taps(at);
    h.goes(400);
    assert_eq!(h.taken(), "battery");
    picture(&h.cv, "hold-1-word");
    assert!(!h.a.composer.typing);
    h.word(Word::Copy);
    assert_eq!((violet::clip::paste().as_deref(), h.taken().as_str()), (Some("battery"), ""));
    assert!(!edge.lock().unwrap().iter().any(|l| l.contains("Copied") || l.contains("top copied")), "{:?}", edge.lock().unwrap());
    // your own words, too; and everything of an answer has its list in it
    let at = h.on("most");
    h.taps(at);
    h.taps(at);
    h.goes(400);
    assert_eq!(h.taken(), "most");
    let at = h.on("Dim");
    h.taps(at);
    assert_eq!(h.taken(), "", "a tap beside it lets it go");
    h.goes(500);
    h.taps(at);
    h.taps(at);
    h.goes(400);
    h.word(Word::All);
    h.goes(400);
    picture(&h.cv, "hold-2-all");
    h.word(Word::Copy);
    assert_eq!(violet::clip::paste().unwrap(), ANSWER.replace("**", ""));
}

/// The film lies on the words once, and has one tone: at the head and at the foot of the talk, where that is soft, and between; while it is taken, and as it is let go of. (It was laid twice where the talk
/// can scroll, once with the words and once over the page, and changed its tone as it was copied.)
#[test]
fn what_is_taken_has_one_tone_and_only_gets_paler() {
    let _look = studio();
    for long in [false, true] {
        let (mut h, _) = talks();
        if long {
            h.a.lines = (0..6).flat_map(|n| [(true, format!("Question {n}")), (false, ANSWER.into())]).collect();
            h.a.composer.log.borrow_mut().at_end = true;
            h.look();
        }
        let at = h.on("tenth");
        h.taps(at);
        h.taps(at);
        h.goes(400);
        h.word(Word::All);
        h.goes(400);
        let of = |h: &Hand, tone: u32| h.cv.px.iter().filter(|c| **c & 0xFF_FFFF == tone).count();
        let film = |h: &Hand| of(h, 0x3A_3A3A);
        let all = film(&h);
        assert!(all > 40_000 && of(&h, 0x67_6767) < 500, "long {long}: {all}, and {} as if it lay there twice", of(&h, 0x67_6767));
        // it is copied: a light runs through it, and it goes. Beside the light it is never lighter than it was
        let (x, y) = h.a.composer.view.hold.borrow().take.word_at(Word::Copy).unwrap();
        h.comes_down((x, y));
        h.goes(48);
        h.a.touch_up(h.t_us + 48_000);
        let mut was = usize::MAX;
        for n in 0..30 {
            h.goes(16);
            let is = film(&h);
            // (the light takes a part of it, and it is there again behind that)
            assert!(n > 2 || is > all / 3, "long {long}, picture {n}: {is} of {all}");
            was = was.min(is);
        }
        assert!(was < 500, "and at last it is gone: {was}");
    }
}

#[test]
fn a_finger_that_stays_takes_hold_and_one_that_scrolls_scrolls() {
    let _look = studio();
    let (mut h, _) = talks();
    h.a.lines = (0..6).flat_map(|n| [(true, format!("Question {n}")), (false, ANSWER.into())]).collect();
    h.a.composer.log.borrow_mut().at_end = true;
    h.look();
    let at = h.on("tenth");
    let off = |h: &Hand| h.a.composer.log.borrow().scroll.offset();
    let was = off(&h);
    h.comes_down(at);
    for n in 1..12 {
        h.goes_to((at.0, at.1 + 8. * n as f32));
    }
    assert!(off(&h) < was - 40. && h.taken().is_empty(), "the talk goes with the finger");
    h.t_us += 8_000;
    h.a.touch_up(h.t_us);
    h.goes(1500);
    let at = h.on("tenth");
    h.comes_down(at);
    h.goes(500);
    assert_eq!(h.taken(), "tenth");
    picture(&h.cv, "hold-3-stays");
    let to = h.on("need");
    for n in 1..=20 {
        h.goes_to((at.0 + (to.0 - at.0) * n as f32 / 20., at.1 + (to.1 - at.1) * n as f32 / 20.));
    }
    assert_eq!(h.taken(), "tenth of your battery. It doesn’t need");
    picture(&h.cv, "hold-4-words");
    // at the edge of the talk it runs on under the finger
    let was = off(&h);
    let y = h.a.composer.view.field_top.get();
    h.goes_to((200., 100.));
    for _ in 0..24 {
        h.goes_to((200., 76.));
    }
    assert!(off(&h) < was - 60., "{was} {} of {y}", off(&h));
    h.t_us += 8_000;
    h.a.touch_up(h.t_us);
    h.goes(500);
    assert!(h.taken().ends_with("tenth"), "from the word it began with: {}", h.taken());
    // a menu that opens lets it go
    h.tap(Hit::Plus);
    h.goes(200);
    assert_eq!(h.taken(), "");
}

#[test]
fn her_ring_brings_what_is_taken_into_the_field() {
    let _look = studio();
    let (mut h, _) = talks();
    let at = h.on("hours");
    h.taps(at);
    h.taps(at);
    h.goes(400);
    h.word(Word::Violet);
    assert_eq!((h.a.composer.draft.as_str(), h.a.composer.typing, h.taken().as_str()), ("“hours” ", true, ""));
    h.goes(600);
    picture(&h.cv, "hold-5-asked");
}

#[test]
fn what_one_writes_is_taken_typed_over_and_taken_back() {
    let _look = studio();
    let (mut h, _) = talks();
    h.a.write("Make a tea timer that rings twice and runs down in the top hedge");
    h.look();
    h.goes(600);
    let at = h.on("hedge");
    h.taps(at);
    h.taps(at);
    h.goes(400);
    assert_eq!(h.taken(), "hedge");
    picture(&h.cv, "hold-6-field");
    for c in "edge".chars() {
        h.a.page_key(Key::Char(c));
        h.goes(32);
    }
    assert_eq!(h.a.composer.whole(), "Make a tea timer that rings twice and runs down in the top edge");
    // the caret brings its words: what was cut is put in, and taken back
    let at = h.on("tea");
    h.taps(at);
    h.taps(at);
    h.goes(400);
    h.word(Word::Cut);
    assert_eq!((h.a.composer.draft.as_str(), h.a.composer.rest.as_str()), ("Make a ", "timer that rings twice and runs down in the top edge"));
    h.goes(200);
    let at = h.on("timer");
    let left = (at.0 - 19., at.1);
    h.taps(left);
    h.goes(500);
    picture(&h.cv, "hold-7-caret");
    h.word(Word::Paste);
    assert_eq!(h.a.composer.whole(), "Make a tea timer that rings twice and runs down in the top edge");
    h.goes(300);
    let at = h.on("timer");
    h.taps((at.0 - 19., at.1));
    h.goes(500);
    h.word(Word::Undo);
    assert_eq!(h.a.composer.whole(), "Make a timer that rings twice and runs down in the top edge");
}

#[test]
fn the_space_bar_leads_the_caret_in_the_field() {
    let _look = studio();
    let (mut h, _) = talks();
    h.a.write("Make a tea timer");
    h.look();
    h.goes(600);
    // (the space bar: the lowest row, in its middle)
    let bar = (180., 800. - fp::tokens::device::HANDSET.safe_bottom - 34.);
    h.comes_down(bar);
    h.goes(64);
    h.t_us += 64_000;
    h.a.touch_up(h.t_us);
    assert_eq!(h.a.composer.whole(), "Make a tea timer ", "pressed, it writes a space");
    h.goes(100);
    h.comes_down(bar);
    // (right after another key it takes longer)
    h.goes(800);
    for n in 1..=10 {
        h.goes_to((bar.0 - 3. * n as f32, bar.1));
    }
    h.goes(100);
    picture(&h.cv, "hold-8-space");
    assert_eq!(h.a.composer.whole(), "Make a tea timer ", "held, it writes none");
    assert!((5..14).contains(&h.a.composer.draft.len()), "{:?}", h.a.composer.draft);
    h.t_us += 8_000;
    h.a.touch_up(h.t_us);
    h.goes(300);
    let at = h.a.composer.draft.clone();
    h.a.page_key(Key::Char('x'));
    assert_eq!(h.a.composer.draft, at + "x");
}

/// Written with two thumbs, the second one down as the first one lifts, in a talk that goes on meanwhile: every letter is there in its order, the caret stands behind it in the very picture it comes in, and no key is left. (The owner, 28
/// December: "when tapping the letters on the keyboard it is just stuck there, and cursor jumps around".)
#[test]
fn two_thumbs_write_and_the_caret_is_behind_every_letter() {
    let _look = studio();
    let (mut h, _) = talks();
    h.a.write("");
    h.look();
    h.goes(700);
    let key = |c: char| {
        let rows = ["qwertyuiop", "asdfghjkl", "zxcvbnm"];
        let Some((r, n)) = rows.iter().enumerate().find_map(|(r, row)| row.find(c).map(|n| (r, n))) else { return (180., 800. - 63.5 - 19.) };
        let wide = rows[r].len() as f32 * 35.335 - 5.35;
        (180. - wide / 2. + n as f32 * 35.335 + 15., compose::keys_from() + 46.5 + 19. + 48.5 * r as f32)
    };
    let words = "the quick brown fox jumps over the lazy dog and goes on to the next page";
    let mut last: Option<(f32, f32)> = None;
    let seen = |h: &Hand| {
        let (field, draft) = (h.a.composer.view.field.borrow(), &h.a.composer.draft);
        let rows = compose::rows(&h.a.composer.view, &h.f, draft);
        let row = rows.last().unwrap();
        assert!(!h.a.composer.view.hold.borrow().has_caret());
        (field.caret_x(), h.f.width(written(), row) + violet::select::clear(row.chars().last(), None), draft.clone())
    };
    for (n, c) in words.chars().enumerate() {
        if last.is_some() {
            h.t_us += 40_000;
            h.a.touch_up(h.t_us);
        }
        let at = key(c);
        h.a.touch_down(fp::px(at.0), fp::px(at.1), h.t_us, &h.f);
        last = Some(at);
        // (an answer comes in meanwhile, a word at a time; and the talk behind it is drawn again)
        if n % 7 == 3 {
            h.a.partial = Some(words[..n].into());
            h.a.dirty = true;
        }
        for _ in 0..n % 4 {
            h.a.touch_move(fp::px(at.0 + 1.), fp::px(at.1), h.t_us + 8_000);
            h.goes(16);
            let (is, want, text) = seen(&h);
            assert!((is - want).abs() < 0.6 || text.is_empty(), "{text:?}: the caret is at {is} and not at {want}");
        }
    }
    h.a.touch_up(h.t_us + 40_000);
    h.goes(100);
    // (a sentence begins with a large letter: the space after its first word has seen to that)
    assert_eq!(h.a.composer.whole(), words.replacen('t', "T", 1));
    assert_eq!((h.a.composer.keys.pressed, h.a.composer.view.finger.is_none()), (None, true));
    // a letter right after a message was sent is one, and a page that takes the finger away leaves no key down
    h.a.touch_down(fp::px(key('g').0), fp::px(key('g').1), h.t_us + 400_000, &h.f);
    assert!(h.a.composer.keys.pressed.is_some());
    h.a.page_let_go();
    assert_eq!(h.a.composer.keys.pressed, None);
}

/// Any page of hers can be touched twice anywhere, and held: nothing breaks, and no key is lost by it.
#[test]
fn two_taps_and_a_long_touch_anywhere_leave_every_page_whole() {
    let _look = studio();
    let f = Typography::load();
    for name in ["talk", "long", "plan", "build", "ready", "chats", "mac", "first", "error"] {
        let (a, _, _) = scene_of(name, &f);
        let mut h = Hand::new(a);
        for y in (60..780).step_by(90) {
            for x in [30., 180., 330.] {
                if h.a.composer.view.at(x, y as f32).is_some_and(|hit| hit != Hit::Field) {
                    continue;
                }
                h.taps((x, y as f32));
                h.taps((x, y as f32));
                h.comes_down((x, y as f32));
                h.goes(450);
                h.goes_to((x + 20., y as f32 + 30.));
                h.a.page_let_go();
                h.goes(32);
            }
        }
        h.goes(400);
    }
}
