//! A page with texts on it, a finger and a clock: what an iPhone does with text was measured (docs/design/os-store/text-selection.md), and
//! this is the same finger.
use super::{draw::APART, take::{Take, HEAD, OFF}, *};
use crate::{
    clip,
    faceplate::{dark, look, Style, Typography, SCALE},
    keyboard::{Key, Keyboard},
    Canvas, Color, Rect,
};
use std::{cell::RefCell, rc::{Rc, Weak}, time::{Duration, Instant}};

pub const SAID: Style = Style { mono: false, size: 16.0, line: 24.0, weight: 400, tracking_em: -0.008, uppercase: false };

thread_local!(static CLIP: RefCell<Option<String>> = const { RefCell::new(None) });
fn paste() -> Option<String> {
    CLIP.with(|c| c.borrow().clone())
}
fn copy(text: &str) -> Result<(), clip::Not> {
    if text.len() > 5000 {
        return Err(clip::Not::TooLong);
    }
    CLIP.with(|c| *c.borrow_mut() = Some(text.into()));
    Ok(())
}
fn put_by(text: Option<&str>) {
    CLIP.with(|c| *c.borrow_mut() = text.map(Into::into));
}

/// One text on the glass, and all that happens to it.
pub struct Page {
    pub f: Typography,
    pub take: Take,
    pub text: String,
    pub lines: Vec<Line>,
    pub kind: Kind,
    pub at: (f32, f32),
    pub wide: f32,
    pub seen: [f32; 4],
    pub most: usize,
    pub now: Instant,
    pub keys: Keyboard,
    _look: OneLook,
}
/// The look is one for the whole process, and other tests put others on (one that keeps everything still, for one): as long as a page of a test stands, nobody does.
pub type OneLook = Rc<std::sync::MutexGuard<'static, ()>>;
pub fn one_look() -> OneLook {
    thread_local!(static HELD: RefCell<Weak<std::sync::MutexGuard<'static, ()>>> = const { RefCell::new(Weak::new()) });
    HELD.with_borrow_mut(|held| held.upgrade().unwrap_or_else(|| {
        let own = Rc::new(look::hold_worn());
        *held = Rc::downgrade(&own);
        own
    }))
}
impl Page {
    pub fn new(kind: Kind, text: &str) -> Page {
        put_by(None);
        let mut p = Page { f: Typography::load(), take: Take::with(paste, copy), text: text.into(), lines: Vec::new(), kind, at: (24.0, 300.0), wide: 312.0, seen: [0.0, 0.0, 360.0, 800.0], most: 400, now: crate::frame::time(), keys: Keyboard::default(), _look: one_look() };
        p.set();
        p
    }
    fn set(&mut self) {
        self.lines = super::set(&self.f, SAID, &self.text, self.at.0, self.at.1, self.wide);
    }
    fn with<R>(&mut self, act: impl FnOnce(&mut Take, &Typography, &[Text], Instant) -> R) -> R {
        let t = match self.kind {
            Kind::Read => Text::read(7, &self.text, &self.lines, SAID, self.seen),
            Kind::Write if self.lines.len() < 2 => Text::write(7, &self.text, &self.lines, SAID, self.seen, self.most).one_line(),
            Kind::Write => Text::write(7, &self.text, &self.lines, SAID, self.seen, self.most),
            Kind::Secret | Kind::Shown => Text::write(7, &self.text, &self.lines, SAID, self.seen, self.most).secret(),
        };
        act(&mut self.take, &self.f, &[t], self.now)
    }
    /// So much time goes by, frame by frame. Whether the finger became the text's meanwhile.
    pub fn wait(&mut self, ms: u64) -> bool {
        let mut took = false;
        for _ in 0..ms.div_ceil(16) {
            self.now += Duration::from_millis(16);
            took |= self.with(|t, f, x, now| t.step(f, x, now)).took;
        }
        took
    }
    pub fn down(&mut self, x: f32, y: f32) -> bool {
        self.with(|t, f, x_, now| t.down(f, x_, x, y, now))
    }
    pub fn go(&mut self, x: f32, y: f32) -> bool {
        self.now += Duration::from_millis(16);
        let own = self.with(|t, f, x_, now| t.moved(f, x_, x, y, now));
        self.with(|t, f, x_, now| t.step(f, x_, now));
        own
    }
    pub fn up(&mut self) -> Did {
        let did = self.with(|t, f, x, now| t.up(f, x, now));
        if did.put(&mut self.text) {
            self.set();
        }
        self.with(|t, f, x, now| t.step(f, x, now));
        did
    }
    pub fn tap(&mut self, x: f32, y: f32) -> Did {
        self.down(x, y);
        self.wait(48);
        self.up()
    }
    fn far(&mut self) {
        self.wait(600);
    }
    /// From where it is to there, as a finger goes.
    pub fn drag(&mut self, from: (f32, f32), to: (f32, f32)) {
        for n in 1..=20 {
            let k = n as f32 / 20.0;
            self.go(from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k);
        }
    }
    /// The middle of the letter that begins with this part of the text, or its left edge.
    pub fn on(&mut self, what: &str) -> (f32, f32) {
        let at = self.text.find(what).unwrap_or_else(|| panic!("no {what:?}"));
        let (a, b) = (self.place(at), self.place(letters::next(&self.text, at)));
        ((a.0 + if b.1 == a.1 { b.0 } else { a.0 + 8.0 }) / 2.0, a.1)
    }
    pub fn place(&mut self, at: usize) -> (f32, f32) {
        let mut rule = Rule::default();
        self.with(|_, f, t, _| {
            let n = t[0].line_of(at, false);
            (t[0].lines[n].x + rule.x(f, &t[0], n, at), t[0].lines[n].y + 12.0)
        })
    }
    pub fn ball(&mut self, n: usize) -> (f32, f32) {
        let part = self.take.taken().unwrap().1;
        let mut rule = Rule::default();
        self.with(|_, f, t, _| {
            let (at, end) = if n == 0 { (part.start, false) } else { (part.end, true) };
            let line = t[0].line_of(at, end);
            (t[0].lines[line].x + rule.x(f, &t[0], line, at), t[0].lines[line].y + if n == 0 { -OFF } else { 24.0 + OFF })
        })
    }
    pub fn twice(&mut self, what: &str) -> Did {
        let (x, y) = self.on(what);
        self.tap(x, y);
        self.wait(80);
        let did = self.tap(x + 2.0, y + 1.0);
        self.wait(400);
        did
    }
    pub fn taken(&self) -> &str {
        self.take.taken().map_or("", |t| &self.text[t.1])
    }
    /// Where the caret is, shown in the text.
    fn caret(&self) -> String {
        let at = self.take.caret_in(7, &self.text);
        format!("{}|{}", &self.text[..at], &self.text[at..])
    }
    pub fn words(&self) -> Vec<&'static str> {
        self.take.menu.as_ref().map_or(Vec::new(), |m| m.words.iter().map(|w| if w.0 == Word::Violet { "Violet" } else { w.0.says() }).collect())
    }
    pub fn choose(&mut self, word: Word) -> Did {
        let (x, y) = self.take.word_at(word).unwrap_or_else(|| panic!("no {word:?}"));
        assert!(self.down(x, y), "a word of the menu is its own");
        self.wait(64);
        let did = self.up();
        self.wait(400);
        did
    }
    fn typed(&mut self, keys: &str) {
        for c in keys.chars() {
            let key = match c {
                '<' => Key::Back,
                ' ' => Key::Space,
                c => Key::Typed(c),
            };
            self.take.press(7, &mut self.keys, key, &mut self.text, self.most);
            self.set();
            self.wait(16);
        }
    }
}

const TEXT: &str = "Maps was open for two hours and used a tenth of your battery. It doesn’t need to be open now: the way home is well-known to you.\n\nYou can close it, or let it run until eight.";

#[test]
fn two_taps_take_the_word_and_its_words_come() {
    let mut p = Page::new(Kind::Read, TEXT);
    let (x, y) = p.on("ttery");
    assert_eq!((p.down(x, y), p.wait(48), p.up()), (false, false, Did::Not), "one tap is the page's");
    p.wait(80);
    assert!(p.down(x, y), "the second one takes hold as it comes down");
    assert_eq!(p.taken(), "battery");
    assert_eq!(p.up(), Did::Yes);
    p.wait(100);
    assert!(p.words().is_empty(), "what is taken stands first");
    p.wait(40);
    assert_eq!(p.words(), ["Copy", "Select all", "Violet"], "and its words come");
    assert_eq!((p.choose(Word::Copy), paste().as_deref(), p.taken(), p.words().len()), (Did::Copied, Some("battery"), "", 0));
    // three are the paragraph, without its end; and what is far apart are two single taps
    for _ in 0..3 {
        p.tap(x, y);
        p.wait(60);
    }
    assert_eq!(p.taken(), TEXT.split('\n').next().unwrap());
    p.far();
    let mut p = Page::new(Kind::Read, TEXT);
    p.tap(x, y);
    p.wait(400);
    assert_eq!((p.tap(x, y), p.taken()), (Did::Not, ""));
}

#[test]
fn a_page_that_scrolls_keeps_its_finger() {
    let mut p = Page::new(Kind::Read, TEXT);
    let (x, y) = p.on("ttery");
    assert!(!p.down(x, y));
    assert!((1..30).all(|n| !p.go(x, y - n as f32 * 3.0)), "it goes with the list");
    assert!(!p.wait(700), "however long it stays down then");
    assert_eq!((p.up(), p.taken()), (Did::Not, ""));
    // beside all texts it is the page's, too
    assert_eq!((p.down(100.0, 700.0), p.up()), (false, Did::Not));
}

/// A finger that taps, holds or scrolls where nothing can be taken leaves nothing that moves: a page would be drawn again for ever.
#[test]
fn a_finger_beside_everything_wakes_nobody() {
    let mut p = Page::new(Kind::Read, TEXT);
    let (x, y) = p.on("ttery");
    for (x, y, stays) in [(180.0, 700.0, 48), (180.0, 700.0, 600), (x, y, 48)] {
        p.down(x, y);
        p.wait(stays);
        assert_eq!(p.up(), Did::Not);
        p.wait(48);
        assert!(!p.take.moving() && !p.take.open() && p.take.due(p.now).is_none(), "at {x} {y}, {stays} ms");
    }
    // and on a page that has no text at all
    let (f, now) = (Typography::load(), p.now);
    let mut take = Take::with(paste, copy);
    take.down(&f, &[], x, y, now);
    take.up(&f, &[], now);
    assert!(!take.step(&f, &[], now + Duration::from_millis(16)).moves || !take.moving());
    assert!(!take.moving());
}

#[test]
fn a_finger_that_stays_takes_the_word_and_grows_it_by_words_then_by_letters() {
    let mut p = Page::new(Kind::Read, TEXT);
    let (x, y) = p.on("open");
    assert!(!p.down(x, y));
    assert!(!p.wait(350) && p.wait(80), "after 0.4 s the finger is the text's");
    assert_eq!(p.taken(), "open");
    let to = p.on("wo hours");
    p.drag((x, y), to);
    assert_eq!(p.taken(), "open for two", "by whole words");
    let back = p.on("Maps");
    p.drag(to, back);
    assert_eq!(p.taken(), "Maps was open", "over the first word, which stays");
    p.drag(back, to);
    p.wait(400);
    let fine = p.on("urs and");
    p.drag(to, fine);
    assert!(["open for two ho", "open for two hou"].contains(&p.taken()), "a finger that rested goes on by letters: {}", p.taken());
    assert_eq!(p.up(), Did::Yes);
    p.wait(140);
    assert_eq!(p.words()[0], "Copy");
}

#[test]
fn an_end_goes_letter_by_letter_and_keeps_its_distance_from_the_finger() {
    let mut p = Page::new(Kind::Read, TEXT);
    p.twice("ttery");
    let ball = p.ball(1);
    // (taken a little beside its middle: it does not jump to the finger)
    let from = (ball.0 + 9.0, ball.1 + 6.0);
    assert!(p.down(from.0, from.1));
    assert!(p.go(from.0 + 1.0, from.1) && p.taken() == "battery" && !p.words().is_empty(), "not yet moved");
    let to = p.place(TEXT.find("doesn").unwrap() + 2);
    p.drag(from, (from.0 + to.0 - ball.0, from.1));
    assert_eq!((p.taken(), p.words().len()), ("battery. It do", 0));
    assert_eq!(p.up(), Did::Yes);
    p.wait(100);
    assert!(p.words().is_empty());
    p.wait(40);
    assert!(!p.words().is_empty(), "the words are back, 0.12 s after the finger left");
    // over two lines: the ball is under its line, and the line is meant that it is under
    let (ball, to) = (p.ball(1), p.place(TEXT.find("way").unwrap() + 3));
    p.down(ball.0, ball.1);
    p.drag(ball, (to.0, to.1 + 17.5));
    assert_eq!(p.taken(), "battery. It doesn’t need to be open now: the way");
    p.up();
    // the other end, upwards
    let (ball, to) = (p.ball(0), p.place(TEXT.find("two").unwrap()));
    p.down(ball.0, ball.1);
    p.drag(ball, (to.0, to.1 - 17.5));
    assert_eq!(p.taken(), "two hours and used a tenth of your battery. It doesn’t need to be open now: the way");
    p.up();
}

#[test]
fn ends_that_cross_change_their_parts_and_there_is_always_something_between_them() {
    let mut p = Page::new(Kind::Read, "one two three four");
    p.twice("hree");
    let (ball, start) = (p.ball(1), p.place(8));
    p.down(ball.0, ball.1);
    p.drag(ball, (start.0 + 1.0, ball.1));
    assert_eq!(p.taken(), "t", "at the other end it waits");
    let left = p.place(4);
    p.drag((start.0 + 1.0, ball.1), (left.0, ball.1));
    assert_eq!(p.taken(), "two ", "and goes on beyond it, from the end that stayed");
    p.drag((left.0, ball.1), (ball.0 + 40.0, ball.1));
    assert_eq!(&p.taken()[..5], "three");
    assert_eq!(p.up(), Did::Yes);
    // touched and not moved, an end lets its words go and brings them back
    p.wait(300);
    let ball = p.ball(1);
    assert!(!p.words().is_empty());
    for there in [false, true] {
        assert_eq!(p.tap(ball.0, ball.1), Did::Yes);
        p.wait(400);
        assert_eq!(!p.words().is_empty(), there);
    }
}

#[test]
fn a_tap_on_it_and_a_tap_beside_it() {
    let mut p = Page::new(Kind::Read, TEXT);
    p.twice("ttery");
    let (x, y) = p.on("ttery");
    assert_eq!((p.tap(x, y), p.wait(400), p.words().len(), p.taken()), (Did::Yes, false, 0, "battery"), "its words go");
    p.tap(x, y);
    p.wait(40);
    assert_eq!(p.words().len(), 0, "(it may be the first of two)");
    p.wait(260);
    assert_eq!(p.words().len(), 3, "and come back");
    p.far();
    let other = p.on("close");
    assert_eq!((p.tap(other.0, other.1), p.taken()), (Did::Gone, ""), "beside it, it is let go of");
    p.twice("ttery");
    assert_eq!((p.tap(180.0, 700.0), p.taken()), (Did::Gone, ""), "beside every text, too");
    p.wait(400);
    assert!(!p.take.moving() && p.take.boxes(&[]).is_empty());
}

#[test]
fn in_a_field_a_tap_puts_the_caret_to_an_end_of_the_word_and_a_tap_on_it_brings_the_words() {
    let mut p = Page::new(Kind::Write, "Make a tea timer that rings twice");
    let (x, y) = p.on("mer that");
    assert_eq!(p.tap(x, y), Did::Caret(16));
    assert_eq!(p.caret(), "Make a tea timer| that rings twice");
    p.far();
    put_by(Some("lamp"));
    assert_eq!(p.tap(p.at.0 + p.f.width(SAID, "Make a tea timer") + 3.0, y), Did::Yes);
    p.wait(300);
    assert_eq!(p.words(), ["Paste", "Select", "Select all"]);
    assert_eq!((p.choose(Word::Select), p.taken()), (Did::Caret(16), "timer"));
    p.wait(40);
    assert_eq!(p.words(), ["Copy", "Cut", "Paste", "Select all", "Violet"]);
    assert_eq!((p.choose(Word::All), p.taken()), (Did::Caret(33), "Make a tea timer that rings twice"));
    p.wait(40);
    assert!(!p.words().contains(&"Select all"));
    // far right of everything it goes to the end; and a finger on nothing written still means the field
    p.far();
    let mut p = Page::new(Kind::Write, "Tea");
    assert_eq!((p.tap(300.0, y), p.caret()), (Did::Caret(3), "Tea|".into()));
}

/// The ends of a short word are near to every place in it. Quick taps are taps all the same: a third one takes the paragraph, and a second one
/// a word out of all of it. A finger that comes later has the end.
#[test]
fn quick_taps_on_a_short_word_are_not_its_ends() {
    let mut p = Page::new(Kind::Write, "go on");
    let (x, y) = p.on("go");
    p.tap(x, y);
    p.wait(80);
    p.tap(x, y);
    assert_eq!(p.taken(), "go");
    p.wait(80);
    p.tap(x, y);
    assert_eq!(p.taken(), "go on", "the third one");
    p.wait(600);
    // all of it is taken: two taps take a word out of it again
    p.tap(x, y);
    p.wait(80);
    p.tap(x, y);
    assert_eq!(p.taken(), "go");
    p.wait(600);
    assert!(p.down(x + 8.0, y + 12.0), "an end");
    let to = p.on("n");
    p.drag((x + 8.0, y + 12.0), (to.0 + 8.0, y + 12.0));
    p.up();
    assert_eq!(p.taken(), "go on");
    // one that pulled an end is no tap that counts
    p.wait(40);
    p.tap(to.0 + 8.0, y + 12.0);
    assert_eq!(p.taken(), "go on");
}

/// What one has just typed ends at the caret: two taps on it open one menu, the word's, and not the caret's before it.
#[test]
fn the_first_of_two_taps_at_the_caret_opens_nothing() {
    let mut p = Page::new(Kind::Write, "dead west");
    let (x, y) = p.on("st");
    for between in [64, 128, 176] {
        p.with(|t, _, x, _| t.take(&x[0], 9..9));
        p.wait(600);
        assert_eq!(p.tap(x + 12.0, y), Did::Yes, "at the caret");
        p.wait(between);
        assert!(p.take.menu.is_none() && p.take.gone.is_none(), "after {between} ms");
        p.tap(x + 12.0, y);
        assert_eq!(p.taken(), "west");
        p.wait(400);
        assert_eq!((p.words().len() > 2, p.take.gone.is_none()), (true, true));
    }
}

#[test]
fn a_finger_leads_the_caret_after_a_moment_or_at_once_from_beside_it() {
    let mut p = Page::new(Kind::Write, "Make a tea timer that rings twice");
    let (x, y) = p.on("mer that");
    assert!(!p.down(x, y));
    assert!(p.wait(420));
    assert_eq!(p.caret(), "Make a tea ti|mer that rings twice", "between the letters it is on");
    let to = p.on("ings");
    p.drag((x, y), to);
    assert_eq!((p.caret(), p.take.draws_caret(7)), ("Make a tea timer that r|ings twice".into(), true));
    assert!(p.take.letter.there.value > 0.9, "that letter stands over it");
    assert_eq!(p.up(), Did::Caret(23));
    p.wait(500);
    assert!(p.take.letter.there.value == 0.0 && p.words().contains(&"Select"));
    // the caret is there: a finger that comes down beside it has it as it moves
    assert!(!p.down(to.0 + 9.0, to.1 + 4.0));
    let back = p.on("tea");
    p.drag((to.0 + 9.0, to.1 + 4.0), (back.0 + 9.0, back.1 + 4.0));
    assert_eq!((p.caret(), p.up()), ("Make a |tea timer that rings twice".into(), Did::Caret(7)));
}

#[test]
fn what_is_typed_takes_the_place_of_what_is_taken() {
    let mut p = Page::new(Kind::Write, "runs down in the top hedge now");
    assert_eq!(p.twice("edge"), Did::Caret(26));
    assert_eq!(p.take.before(7, &p.text), "runs down in the top ", "the keyboard weighs a touch by what stands before it");
    p.typed("ed");
    assert_eq!((p.caret(), p.words().len()), ("runs down in the top ed| now".into(), 0));
    p.typed("ge");
    assert_eq!(p.caret(), "runs down in the top edge| now");
    // delete takes it, and the room beside it; one more takes a letter
    p.far();
    p.twice("down");
    p.typed("<");
    assert_eq!(p.caret(), "runs |in the top edge now");
    p.typed("<<");
    assert_eq!(p.caret(), "run|in the top edge now");
    // what does not fit is not typed, but what was taken is gone
    p.most = p.text.len();
    p.typed("ab");
    assert_eq!(p.caret(), "run|in the top edge now");
    p.far();
    p.twice("edge");
    p.typed("abcdefgh");
    assert_eq!(p.caret(), "runin the top abcd| now");
}

#[test]
fn cut_and_paste_keep_one_space_between_words() {
    let mut p = Page::new(Kind::Write, "a small red car");
    p.twice("red");
    assert!(matches!(p.choose(Word::Cut), Did::Put { .. }));
    assert_eq!((p.caret(), paste().as_deref()), ("a small |car".into(), Some("red")));
    let x = p.at.0 + p.f.width(SAID, "a small car");
    p.far();
    p.tap(x + 30.0, 312.0);
    p.far();
    p.tap(x, 312.0);
    p.wait(300);
    p.choose(Word::Paste);
    assert_eq!(p.caret(), "a small car red|");
    // over what is taken, in the middle of a word, and as much as there is room for
    put_by(Some("blue\nand green"));
    p.twice("small");
    p.choose(Word::Paste);
    assert_eq!(p.caret(), "a blue and green| car red", "a field of one line gets one line");
    p.most = p.text.len() + 3;
    put_by(Some("👨‍👩‍👧‍👦 much more than fits"));
    p.far();
    p.twice("red");
    p.choose(Word::Paste);
    assert_eq!(p.caret(), "a blue and green car |", "no face is cut in two");
    // of a text over many lines every line is taken along
    let mut p = Page::new(Kind::Write, TEXT);
    (p.most, p.take.violet) = (4000, false);
    p.set();
    put_by(Some("one\r\ntwo"));
    p.twice("ttery");
    p.choose(Word::Paste);
    assert!(p.text.contains("your one\ntwo. It"));
}

#[test]
fn it_can_be_taken_back_step_by_step() {
    let mut p = Page::new(Kind::Write, "Tea");
    p.tap(300.0, 312.0);
    assert!(p.words().is_empty());
    p.typed(" at five");
    let undo = |p: &mut Page| {
        p.far();
        let (x, y) = p.place(p.take.caret_in(7, &p.text));
        p.tap(x, y);
        p.wait(300);
        let had = p.words().contains(&"Undo");
        if had {
            p.choose(Word::Undo);
        }
        (had, p.text.clone())
    };
    p.far();
    p.twice("five");
    p.choose(Word::Cut);
    assert_eq!(p.text, "Tea at");
    p.typed("<<");
    assert_eq!(p.text, "Tea ");
    assert_eq!(undo(&mut p), (true, "Tea at".into()));
    assert_eq!((undo(&mut p), p.taken()), ((true, "Tea at five".into()), "five"), "with what was taken");
    p.tap(300.0, 312.0);
    assert_eq!(undo(&mut p), (true, "Tea".into()));
    assert_eq!(undo(&mut p), (false, "Tea".into()));
    // what somebody else wrote into it is not taken back
    p.typed("s");
    p.text = "Make".into();
    p.set();
    p.wait(16);
    assert_eq!((undo(&mut p), p.caret()), ((false, "Make".into()), "Make|".into()));
}

#[test]
fn a_password_is_put_in_and_never_taken_out() {
    let mut p = Page::new(Kind::Secret, "blue lamp");
    put_by(Some("p\u{e4}ss word"));
    p.twice("lamp");
    assert_eq!((p.taken(), p.words()), ("blue lamp", vec!["Paste"]));
    p.choose(Word::Paste);
    assert_eq!((p.caret(), paste().as_deref()), ("p\u{e4}ss word|".into(), Some("p\u{e4}ss word")));
    p.far();
    let (x, y) = p.place(p.text.len());
    p.tap(x, y);
    p.wait(300);
    assert!(p.words().iter().all(|w| ["Paste", "Undo"].contains(w)), "{:?}", p.words());
    // nothing of it is in what one hears, sees or asks
    p.take.take(&Text::write(7, &p.text, &p.lines, SAID, p.seen, 99).secret(), 0..p.text.len());
    put_by(None);
    let t = Text::write(7, &p.text, &p.lines, SAID, p.seen, 99).secret();
    assert_eq!((p.take.words(&t), t.shown(0).chars().all(|c| c == '•')), (vec![], true));
}

#[test]
fn an_empty_text_and_both_ends() {
    let mut p = Page::new(Kind::Write, "");
    assert_eq!((p.tap(100.0, 312.0), p.twice_at(100.0, 312.0), p.taken()), (Did::Caret(0), Did::Yes, ""));
    p.wait(400);
    assert!(p.words().is_empty(), "nothing to put in, nothing to take");
    put_by(Some("Tea"));
    p.far();
    p.tap(200.0, 312.0);
    p.wait(300);
    assert_eq!(p.words(), ["Paste"]);
    p.choose(Word::Paste);
    assert_eq!(p.caret(), "Tea|");
    p.typed("<<<<");
    assert_eq!(p.caret(), "|");
    // the very first and the very last letter can be taken, and an end pulled far out stops there
    let mut p = Page::new(Kind::Read, "a b");
    p.twice("a");
    assert_eq!(p.taken(), "a");
    let ball = p.ball(1);
    p.down(ball.0, ball.1);
    p.drag(ball, (350.0, 500.0));
    assert_eq!(p.taken(), "a b");
    p.drag((350.0, 500.0), (-20.0, 100.0));
    assert_eq!(p.taken(), "a");
    assert_eq!(p.up(), Did::Yes);
    let mut none = Page::new(Kind::Read, "");
    assert_eq!((none.twice_at(30.0, 310.0), none.taken()), (Did::Not, ""));
}
impl Page {
    fn twice_at(&mut self, x: f32, y: f32) -> Did {
        self.tap(x, y);
        self.wait(64);
        self.tap(x, y)
    }
}

#[test]
fn a_picture_of_many_signs_is_never_cut() {
    let text = "so 👨‍👩‍👧‍👦👍🏽🇩🇪e\u{301} it";
    let mut p = Page::new(Kind::Write, text);
    p.twice("👍");
    assert_eq!(p.taken(), "👍🏽");
    let (ball, end) = (p.ball(1), p.place(text.len()));
    p.down(ball.0, ball.1);
    for n in 0..120 {
        p.go(ball.0 - 60.0 + (end.0 - ball.0 + 60.0) * n as f32 / 119.0, ball.1);
        let part = p.take.taken().unwrap().1;
        assert!([part.start, part.end].iter().all(|&at| letters::place(text, at) == at), "{:?}", p.taken());
    }
    p.up();
    let mut p = Page::new(Kind::Write, text);
    p.tap(350.0, 312.0);
    p.typed("<<<");
    assert_eq!(p.text, "so 👨‍👩‍👧‍👦👍🏽🇩🇪e\u{301}");
    p.typed("<<<<");
    assert_eq!(p.text, "so ");
}

#[test]
fn an_answer_that_grows_keeps_what_is_taken_and_another_text_lets_it_go() {
    let mut p = Page::new(Kind::Read, "Maps was open for");
    p.twice("open");
    p.text += " two hours.";
    p.set();
    p.wait(16);
    assert_eq!(p.taken(), "open");
    // another text stands in its place by now: these are not the words that were taken
    let was = std::mem::replace(&mut p.text, "Bitchat was open for two hours.".into());
    p.set();
    p.wait(16);
    assert_eq!(p.taken(), "");
    p.text = was;
    p.set();
    p.far();
    p.twice("open");
    // it is not on the page any more: nothing of it is drawn, and nothing holds on to it
    p.now += Duration::from_millis(16);
    let (f, now) = (Typography::load(), p.now);
    assert!(!p.take.step(&f, &[], now).moves);
    assert_eq!((p.take.taken(), p.take.moving(), p.take.boxes(&[]).len()), (None, false, 0));
}

#[test]
fn its_words_stand_over_it_or_under_it_and_always_on_the_glass() {
    let place = |at: (f32, f32), what: &str, room: (f32, f32)| {
        let mut p = Page::new(Kind::Read, TEXT);
        (p.at, p.take.room) = (at, room);
        p.set();
        p.twice(what);
        let line = p.on(what).1;
        let m = p.take.menu.as_ref().unwrap();
        assert!(m.place.x >= 8.0 && m.place.x + m.wide <= 352.0, "{:?}", m.place);
        (m.place.y, line - 12.0)
    };
    // (over two whole lines, and the one between can be read: it begins where the first of them does, and ends where the second one does, but for 2)
    let (y, line) = place((24.0, 300.0), "ttery", (92.0, 792.0));
    assert_eq!((y, y + 44.0), (line - 3.0 * 24.0 + 2.0, line - 24.0 - 2.0), "over it");
    let (y, line) = place((24.0, 110.0), "Maps", (92.0, 792.0));
    assert_eq!(y, line + 24.0 + APART, "under it, where the page's head is over it");
    let (y, _) = place((24.0, 110.0), "Maps", (92.0, 170.0));
    assert!((92.0..=126.0).contains(&y), "and in the middle where there is no room at all: {y}");
    place((24.0, 300.0), "a tenth", (92.0, 792.0));
    // at the caret, where there are no handles, it stands as far from the line: the line over it can be read
    let mut p = Page::new(Kind::Write, TEXT);
    (p.most, p.at.1) = (4000, 300.0);
    p.set();
    put_by(Some("lamp"));
    let (x, y) = p.on("close");
    p.tap(x, y);
    p.wait(600);
    let at = p.place(p.take.caret_in(7, TEXT));
    p.tap(at.0, at.1);
    p.wait(600);
    assert_eq!(p.take.menu.as_ref().unwrap().place.y + 44.0 + APART, at.1 - 12.0);
    // of a long text what can be seen of it counts
    let mut p = Page::new(Kind::Read, &TEXT.repeat(6));
    p.seen = [0.0, 100.0, 360.0, 500.0];
    p.at.1 = -200.0;
    p.set();
    p.with(|t, _, x, _| t.take(&x[0], 0..x[0].text.len()));
    let now = p.now;
    p.take.menu(now);
    p.wait(300);
    let y = p.take.menu.as_ref().unwrap().place.y;
    assert!((100.0..=760.0).contains(&y), "{y}");
    assert!(p.take.rows.len() < 24, "lines nobody sees cost nothing: {}", p.take.rows.len());
}

/// All of a long text is taken and the page scrolls: a line that comes into sight lies under the film in the picture in which it comes, however fast the page goes.
#[test]
fn what_scrolls_into_sight_is_taken_too() {
    let mut p = Page::new(Kind::Read, &TEXT.repeat(9));
    p.seen = [0.0, 100.0, 360.0, 500.0];
    p.at.1 = 110.0;
    p.set();
    p.with(|t, _, x, _| t.take(&x[0], 0..x[0].text.len()));
    p.wait(200);
    for by in [-6.0, -40.0, -190.0, 70.0, 150.0] {
        for n in 0..6 {
            p.at.1 += by;
            p.set();
            p.wait(16);
            let has = |line: usize| p.take.rows.iter().any(|r| r.line == line && !r.l.moving() && !r.r.moving());
            let bare = p.lines.iter().enumerate().find(|(n, l)| l.y + 24.0 > 100.0 && l.y < 500.0 && l.from < l.to && !has(*n));
            assert!(bare.is_none(), "{by} a picture, picture {n}: {bare:?}");
            assert!(p.take.rows.len() < 24, "and lines nobody sees cost nothing: {}", p.take.rows.len());
        }
    }
}

#[test]
fn at_an_edge_the_text_runs_on_under_the_finger() {
    let mut p = Page::new(Kind::Read, &TEXT.repeat(6));
    p.seen = [0.0, 100.0, 360.0, 500.0];
    p.at.1 = 110.0;
    p.set();
    p.twice("ttery");
    assert_eq!(p.take.runs(), 0.0);
    let ball = p.ball(1);
    p.down(ball.0, ball.1);
    p.drag(ball, (200.0, 300.0));
    assert_eq!(p.take.runs(), 0.0, "in the middle it stands");
    p.drag((200.0, 300.0), (200.0, 480.0));
    let slow = p.take.runs();
    p.drag((200.0, 480.0), (200.0, 540.0));
    assert!(slow > 0.0 && p.take.runs() > slow, "{slow} {}", p.take.runs());
    // the page goes under the finger, and more of it is taken
    let had = p.taken().len();
    p.at.1 -= 240.0;
    p.set();
    p.with(|t, f, x, now| t.again(f, x, now));
    assert!(p.taken().len() > had + 200);
    p.drag((200.0, 540.0), (200.0, 90.0));
    assert!(p.take.runs() < 0.0);
    p.up();
    assert_eq!(p.take.runs(), 0.0);
}

#[test]
fn the_space_bar_leads_the_caret() {
    let mut p = Page::new(Kind::Write, TEXT);
    p.most = 4000;
    p.set();
    let last = TEXT.len();
    p.tap(350.0, p.lines[p.lines.len() - 1].y + 12.0);
    assert_eq!(p.take.caret_in(7, TEXT), last);
    let lead = |p: &mut Page, by: Option<(f32, f32)>| {
        let at = p.with(|t, f, x, now| t.lead(f, x, 7, by, now));
        p.wait(16);
        at
    };
    assert_eq!(lead(&mut p, Some((0.0, 0.0))), Some(last));
    // it goes exactly as far as the finger, at first, and wherever that is: between two letters too
    let from = p.place(last);
    for by in [-0.7, -3.0, -11.3, -20.0, -30.0] {
        lead(&mut p, Some((by, 0.0)));
        assert!((p.take.free.x.target - (p.lines.last().unwrap().x + p.take.caret.own.x().min(9999.0))).abs() < 40.0 && p.take.free.on);
        assert!((p.take.free.x.target - from.0 - by).abs() < 1.6 && p.take.free.y.target == from.1 - 12.0, "{by}: {} from {}", p.take.free.x.target, from.0);
    }
    let at = lead(&mut p, Some((-30.0, 0.0))).unwrap();
    // (the pale one stands at the letter that is nearest to it)
    assert!((p.place(at).0 - p.take.free.x.target).abs() < 9.0);
    // a thumb that goes across goes in a bow: the caret does too, and its letter stays in its line
    assert!((0..=7).chain((-7..7).rev()).all(|dy| lead(&mut p, Some((-30.0, dy as f32))) == Some(at)));
    let up = lead(&mut p, Some((-30.0, -34.0))).unwrap();
    assert!((p.place(up).1 - p.place(at).1 + 48.0).abs() < 1.0, "two lines further up");
    // a real way is longer than the finger's: a thumb gets to the other end
    lead(&mut p, Some((-120.0, 0.0)));
    assert!(from.0 - p.take.free.x.target > 180.0 || p.take.free.x.target < 40.0);
    assert_eq!(lead(&mut p, Some((-900.0, -900.0))), Some(0), "to the very beginning, and no further");
    let edge = p.take.free.x.target;
    lead(&mut p, Some((-890.0, -900.0)));
    assert!(p.take.free.x.target > edge + 5.0, "and back at once, with the finger");
    assert!(p.take.letter.there.value > 0.3);
    lead(&mut p, Some((-880.0, -900.0)));
    // (that finger is the keyboard's: it goes on and lifts there)
    assert_eq!((p.go(100.0, 700.0), p.up(), p.take.has_finger()), (false, Did::Not, false));
    // let go of, it falls to its letter, without passing it
    let to = p.take.caret_in(7, TEXT);
    assert_eq!(lead(&mut p, None), None);
    let x = p.place(to).0;
    let mut far = (p.take.free.x.value - x).abs();
    while p.take.free.on {
        p.wait(16);
        let now = (p.take.free.x.value - x).abs();
        assert!(!p.take.free.on || now <= far + 0.01, "{far} {now}");
        far = now;
    }
    p.wait(400);
    assert_eq!((p.take.letter.there.value, p.take.caret_in(7, TEXT)), (0.0, to));
}

/// A page as an application draws it, and what is laid over it.
fn drawn(p: &mut Page, ground: Ground) -> (Canvas, Canvas, Vec<Rect>) {
    let (paper, ink) = if ground == Ground::Dark { (0xFF00_0000, 0xFFEC_ECEC) } else { (0xFFFF_FFFF, 0xFF00_0000) };
    let mut page = Canvas::new(crate::W, crate::H);
    page.fill(page.bounds(), paper);
    for l in &p.lines {
        p.f.label(&mut page, SAID, &p.text[l.from..l.to], l.x, l.y, ink);
    }
    let mut over = Canvas::new(crate::W, crate::H);
    over.px.copy_from_slice(&page.px);
    let boxes = p.with(|t, f, x, _| {
        t.draw(&mut over, f, x, ground);
        t.boxes(x)
    });
    (page, over, boxes)
}
fn writes(cv: &Canvas, name: &str) {
    writes_part(cv, name, 0, cv.h);
}
/// (Of a film only the rows of the glass in which something happens: it has many pictures.)
fn writes_part(cv: &Canvas, name: &str, from: usize, to: usize) {
    let Some(dir) = std::env::var_os("SELECT_SHOTS") else { return };
    let mut out = format!("P6 {} {} 255\n", cv.w, to - from).into_bytes();
    out.extend(cv.px[from * cv.w..to * cv.w].iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8]));
    std::fs::write(std::path::Path::new(&dir).join(format!("{name}.ppm")), out).unwrap();
}

/// Whatever goes on: nothing is drawn beyond the places it names, the letters under the shape stay as they are, and it comes out of
/// nothing and goes back into it.
#[test]
fn it_is_laid_over_the_page_and_names_its_places() {
    for ground in [Ground::Light, Ground::Dark] {
        let mut p = Page::new(Kind::Write, TEXT);
        (p.most, p.keys) = (4000, Keyboard::default());
        put_by(Some("lamp"));
        p.set();
        let name = if ground == Ground::Dark { "dark" } else { "light" };
        let mut shot = 0;
        let mut look = |p: &mut Page, what: &str| {
            let (page, over, boxes) = drawn(p, ground);
            for (n, (a, b)) in page.px.iter().zip(over.px.iter()).enumerate() {
                let (x, y) = ((n % crate::W) as i32, (n / crate::W) as i32);
                assert!(a & 0xff_ffff == b & 0xff_ffff || boxes.iter().any(|r| r.contains(x, y)), "{name}, {what}: ({x}, {y}) is in none of {boxes:?}");
            }
            shot += 1;
            writes(&over, &format!("{name}-{shot:02}-{what}"));
            (page, over)
        };
        let (x, y) = p.on("ttery");
        p.tap(x, y);
        p.wait(64);
        p.down(x, y);
        for n in 0..6 {
            p.wait(16);
            look(&mut p, &format!("comes{n}"));
        }
        p.up();
        for n in 0..14 {
            p.wait(16);
            look(&mut p, &format!("words{n:02}"));
        }
        p.wait(300);
        let (page, over) = look(&mut p, "taken");
        // the ink of its letters is there, dot for dot, and the ground under them is another one
        let part = p.take.taken().unwrap().1;
        let (a, b) = (p.place(part.start), p.place(part.end));
        let (mut ink, mut ground_) = (0, 0);
        for y in ((a.1 - 8.0) * SCALE) as usize..((a.1 + 8.0) * SCALE) as usize {
            for x in ((a.0 + 2.0) * SCALE) as usize..((b.0 - 2.0) * SCALE) as usize {
                let (was, is) = (page.px[y * crate::W + x] & 255, over.px[y * crate::W + x] & 255);
                let full = if ground == Ground::Dark { was >= 0xE8 } else { was <= 8 };
                if full {
                    // (a dot at the edge of a letter is not all ink: a little of the ground is in it, and that lies under the film)
                    assert!(was == is || !matches!(was, 0 | 255) && was.abs_diff(is) <= 6, "{name}: {was} is {is}");
                    ink += 1;
                } else if was == page.px[0] & 255 {
                    assert_eq!(is, if ground == Ground::Dark { 0x3A } else { 0xD8 });
                    ground_ += 1;
                }
            }
        }
        assert!(ink > 150 && ground_ > 600, "{ink} {ground_}");
        let ball = p.ball(1);
        p.down(ball.0, ball.1);
        let to = p.on("open now");
        for n in 0..10 {
            p.go(ball.0 + (to.0 - ball.0) * n as f32 / 9.0, ball.1 + 24.0 * n as f32 / 9.0);
            look(&mut p, &format!("pulled{n}"));
        }
        p.wait(200);
        look(&mut p, "pulled");
        p.go(20.0, ball.1);
        p.wait(200);
        look(&mut p, "at-the-side");
        p.up();
        p.wait(300);
        look(&mut p, "two-lines");
        p.tap(200.0, 700.0);
        for n in 0..4 {
            p.wait(32);
            look(&mut p, &format!("goes{n}"));
        }
        p.wait(500);
        let (x, y) = p.on("close");
        p.down(x, y);
        p.wait(600);
        look(&mut p, "caret-led");
        p.up();
        p.wait(400);
        look(&mut p, "caret-words");
        p.tap(200.0, 700.0);
        p.wait(16);
        p.take.clear();
        let (page, over) = look(&mut p, "nothing");
        assert!(page.px[..] == over.px[..]);
    }
}

/// The first and the last word of every line, with a finger beside them, too: what is written, what is read, at the very beginning and the very end.
#[test]
fn at_the_beginning_and_the_end_of_every_line_there_is_a_word_to_take() {
    for kind in [Kind::Read, Kind::Write] {
        let mut p = Page::new(kind, TEXT);
        p.most = 4000;
        p.set();
        for n in 0..p.lines.len() {
            let l = p.lines[n];
            let line = p.text[l.from..l.to].to_string();
            let (Some(first), Some(last)) = (line.split_whitespace().next(), line.split_whitespace().last()) else { continue };
            let end = l.x + p.f.width(SAID, line.trim_end());
            for (x, word) in [(l.x - 9.0, first), (l.x + 1.0, first), (end - 1.0, last), (end + 9.0, last)] {
                p.tap(x, l.y + 12.0);
                p.wait(64);
                p.tap(x + 1.0, l.y + 12.0);
                // (of well-known one half is a word)
                let want = word.trim_matches(|c: char| ".,:".contains(c));
                assert!(p.taken().len() > 1 || want.len() == 1, "{kind:?}, line {n}, at {x}: {:?} of {word:?}", p.taken());
                assert!(want.ends_with(p.taken()) || want.starts_with(p.taken()), "{kind:?}, line {n}, at {x}: {:?} of {word:?}", p.taken());
                p.wait(400);
                // (both handles are on the glass, and so is the menu)
                let m = p.take.menu.as_ref().unwrap();
                assert!(m.place.x >= 8.0 && m.place.x + m.wide <= 352.0);
                p.take.let_go();
                p.wait(500);
            }
        }
        // a finger that stays there: a word of what is read, the caret at that very place in what is written
        let (last, l) = (p.text.len(), p.lines[p.lines.len() - 1]);
        let end = l.x + p.f.width(SAID, &p.text[l.from..l.to]);
        p.down(end + 6.0, l.y + 12.0);
        p.wait(450);
        assert_eq!(p.taken(), if kind == Kind::Read { "eight" } else { "" });
        if kind == Kind::Write {
            assert_eq!(p.take.caret_in(7, TEXT), last);
        }
        assert!(p.take.letter.there.target > 0.5 || kind == Kind::Read, "the lens stands over it");
        p.up();
    }
}

/// Wherever a word is, its menu finds a place: between the head and the foot of the page, 8 from the sides of the glass, in the middle of the word where there is room for that, and clear of its handles.
#[test]
fn the_menu_finds_a_place_wherever_a_word_is() {
    for (top, room) in [(60.0, (92.0, 792.0)), (96.0, (92.0, 420.0)), (400.0, (92.0, 792.0)), (610.0, (92.0, 792.0)), (150.0, (140.0, 330.0))] {
        let mut p = Page::new(Kind::Read, TEXT);
        (p.at.1, p.take.room) = (top, room);
        p.set();
        for (n, word) in [(0, "Maps"), (31, "used"), (54, "battery"), (99, "now"), (165, "eight")] {
            let at = p.text[n..].find(word).map_or_else(|| p.text.find(word).unwrap(), |i| n + i);
            p.with(|t, _, x, _| t.take(&x[0], at..at + word.len()));
            let now = p.now;
            p.take.menu(now);
            p.wait(400);
            let line = p.place(at);
            let m = p.take.menu.as_ref().unwrap();
            let (q, wide) = (m.place, m.wide);
            assert!(q.x >= 8.0 && q.x + wide <= 352.0 && q.y >= room.0 && q.y + 44.0 <= room.1.max(q.y + 44.0 * f32::from(q.side == 0.0)), "{word} at {top}: {q:?}");
            let middle = line.0 + p.f.width(SAID, word) / 2.0 - wide / 2.0;
            assert!((q.x - middle.clamp(8.0, 352.0 - wide)).abs() <= 0.5, "{word} at {top}: {q:?}, and its middle is {middle}");
            assert!(q.side == 0.0 || q.y + 44.0 == line.1 - 12.0 - APART || q.y == line.1 + 12.0 + APART, "{word} at {top}: {q:?}");
            p.take.let_go();
            p.wait(300);
        }
    }
}

/// A page that scrolls takes the menu along in the same picture. A keyboard comes, and there is no room any more where it stands: it goes there, comes where there is room, and never travels.
#[test]
fn the_menu_goes_along_with_its_page_and_comes_anew_where_there_is_room() {
    let mut p = Page::new(Kind::Write, TEXT);
    p.most = 4000;
    (p.at.1, p.take.room) = (100.0, (92.0, 792.0));
    p.set();
    p.twice("Maps");
    p.wait(400);
    let stands = |p: &Page| p.take.menu.as_ref().map(|m| (m.place.x, m.place.y));
    let under = stands(&p).unwrap();
    assert!(under.1 > 140.0);
    for n in 0..12 {
        p.at.1 += 3.5;
        p.set();
        p.wait(16);
        assert_eq!(stands(&p), Some((under.0, under.1 + 3.5 * (n + 1) as f32)), "in the same picture");
        assert_eq!(p.take.menu.as_ref().unwrap().there.value, 1.0);
    }
    let under = stands(&p).unwrap();
    for (foot, up) in [(200.0, true), (792.0, false)] {
        let was = stands(&p).unwrap();
        p.take.room.1 = foot;
        p.wait(16);
        assert!(stands(&p).is_none() && p.take.gone.as_ref().is_some_and(|m| (m.place.x, m.place.y) == was), "it goes where it stood");
        p.wait(112);
        assert!(stands(&p).is_none() && p.take.gone.as_ref().is_none_or(|m| m.there.value < 0.01));
        p.wait(400);
        assert_eq!((stands(&p).unwrap().1 < under.1 - 20.0, stands(&p) == Some(under)), (up, !up));
    }
}

/// An end is pulled over the other one and back: both of them are there all the time, and the lens stays over the finger.
#[test]
fn an_end_pulled_over_the_other_one_loses_no_handle() {
    let mut p = Page::new(Kind::Read, "one two three four");
    p.twice("hree");
    let ball = p.ball(1);
    p.down(ball.0, ball.1);
    p.drag(ball, (ball.0 + 20.0, ball.1));
    p.wait(300);
    for n in 0..80 {
        let x = ball.0 + 20.0 - 110.0 * (n as f32 / 40.0 * std::f32::consts::PI / 2.0).sin();
        p.go(x, ball.1);
        assert!(p.take.ends.iter().all(|e| e.seen) && p.take.fill.value == 1.0 && p.take.letter.there.value == 1.0, "{n}: {:?}", p.take.ends);
        assert!(!p.taken().is_empty());
    }
    p.up();
}

/// While what was copied still answers one can take the next word, or type: it waits for nothing.
#[test]
fn what_was_copied_never_keeps_one_waiting() {
    let mut p = Page::new(Kind::Write, TEXT);
    p.most = 4000;
    p.set();
    p.twice("ttery");
    p.wait(300);
    let (x, y) = p.take.word_at(Word::Copy).unwrap();
    p.down(x, y);
    p.wait(48);
    assert_eq!((p.up(), p.taken(), p.words().len()), (Did::Copied, "", 0), "it is let go of at once");
    p.wait(16);
    assert!(p.take.answered().is_some() && p.take.moving(), "and still seen");
    p.wait(84);
    let at = p.on("home");
    p.tap(at.0, at.1);
    assert!(p.take.answered().is_none());
    p.wait(64);
    p.tap(at.0, at.1);
    assert_eq!(p.taken(), "home");
    p.wait(1200);
    assert_eq!((p.taken(), p.words()[0], p.take.gone.is_none()), ("home", "Copy", true));
    // typed over at once, and what was copied is put in again
    let (x, y) = p.take.word_at(Word::Copy).unwrap();
    p.down(x, y);
    p.wait(48);
    p.up();
    p.typed("s");
    assert!(p.caret().contains("the way homes| is"), "{}", p.caret());
    p.wait(1500);
    assert!(!p.take.moving() && p.take.rows.iter().all(|_| p.take.fill.value == 0.0));
}

/// What is felt: an end that goes over many letters ticks at the edges of words, not at each letter; a word of the menu is pressed; and something that was copied is felt softly.
#[test]
fn an_end_is_felt_where_it_passes_a_word() {
    use crate::faceplate::feel;
    let mut p = Page::new(Kind::Read, TEXT);
    p.twice("Maps");
    let ball = p.ball(1);
    p.down(ball.0, ball.1);
    let to = p.place(TEXT.find("for two").unwrap());
    feel::record(true);
    let mut felt = Vec::new();
    for n in 1..=60 {
        p.go(ball.0 + (to.0 - ball.0) * n as f32 / 60.0, ball.1);
        felt.extend(feel::take());
    }
    assert_eq!((p.taken(), felt.len()), ("Maps was open ", 5), "was and open, where each begins and ends, and the word after them: {felt:?}");
    p.up();
    p.wait(500);
    let (x, y) = p.take.word_at(Word::Copy).unwrap();
    feel::take();
    p.down(x, y);
    assert_eq!(feel::take(), ["press"]);
    p.wait(64);
    assert_eq!((p.up(), feel::take()), (Did::Copied, vec!["tick"]));
    feel::record(false);
}

/// A page of `ground` with nothing on it, and all that is laid over it (her ring goes by the clock on the wall: without that two pictures of the same moment are the same).
fn bare(p: &mut Page, ground: Ground) -> Canvas {
    let mut cv = Canvas::new(crate::W, crate::H);
    cv.fill(cv.bounds(), if ground == Ground::Dark { 0xFF00_0000 } else { 0xFFFF_FFFF });
    p.with(|t, f, x, _| t.draw(&mut cv, f, x, ground));
    cv
}
fn wears(smoke: bool) {
    look::wear(look::settings_from(if smoke { &[("textmenu", "smoke")] } else { &[] }));
}
/// Where a picture is another one than the page: left, top, right, bottom (device pixels), and how far from it at most.
fn drawn_on(cv: &Canvas) -> ([usize; 4], u32) {
    let page = cv.px[0];
    let far = |c: Color| (0..3).map(|k| (c >> (8 * k) & 255).abs_diff(page >> (8 * k) & 255)).max().unwrap();
    cv.px.iter().enumerate().filter(|c| *c.1 != page).fold(([usize::MAX, usize::MAX, 0, 0], 0), |(b, most), (n, c)| {
        let (x, y) = (n % crate::W, n / crate::W);
        ([b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)], most.max(far(*c)))
    })
}

/// The owner, 28 December: "the grey box is higher than the black lines left and right". The lines at its ends are exactly as high as it, whatever the letters' size, on one line and over several; and each is still there in the
/// line a lens looks at.
#[test]
fn the_lines_at_the_ends_are_as_high_as_the_box() {
    let _look = one_look();
    wears(false);
    for ground in [Ground::Light, Ground::Dark] {
        for (size, line) in [(14.0, 20.0), (15.0, 20.0), (16.0, 24.0), (17.0, 22.0), (20.0, 26.0), (28.0, 34.0)] {
            for (from, to) in [("battery", "battery"), ("battery", "close")] {
                for top in [300.0, 300.5] {
                    let (f, style, mut take) = (Typography::load(), Style { size, line, ..SAID }, Take::with(paste, copy));
                    let lines = super::set(&f, style, TEXT, 24.0, top, 312.0);
                    let t = Text::read(7, TEXT, &lines, style, [0.0, 0.0, 360.0, 800.0]);
                    let part = TEXT.find(from).unwrap()..TEXT.find(to).unwrap() + to.len();
                    take.take(&t, part.clone());
                    take.at_once(&f, &[t], crate::frame::time());
                    let mut cv = Canvas::new(crate::W, crate::H);
                    cv.fill(cv.bounds(), if ground == Ground::Dark { 0xFF00_0000 } else { 0xFFFF_FFFF });
                    let page = cv.px[0];
                    take.draw(&mut cv, &f, &[t], ground);
                    let ink = ground.caret() & 0xFF_FFFF;
                    let mut rule = super::Rule::default();
                    for (n, at) in [part.start, part.end].into_iter().enumerate() {
                        let row = t.line_of(at, n == 1);
                        let x = crate::faceplate::px(lines[row].x + rule.x(&f, &t, row, at) + if n == 0 { -1.5 } else { 1.5 });
                        let rows = |x: i32, ok: &dyn Fn(Color) -> bool| -> Vec<i32> { (0..1600).filter(|y| ok(cv.get(x, *y))).collect() };
                        // (the line; and in the box, two pixels from it, what is neither page nor ink)
                        let own = rows(x, &|c| c & 0xFF_FFFF == ink);
                        let grey = rows(if n == 0 { x + 4 } else { x - 5 }, &|c| c != page && c & 0xFF_FFFF == if ground == Ground::Dark { 0x3A_3A3A } else { 0xD8_D8D8 });
                        // (the head stands over the one and under the other: there it goes on)
                        let what = format!("{ground:?}, {size}/{line} at {top}, {from} to {to}, end {n}");
                        let of_row = |y: i32| y >= (lines[row].y * SCALE).round() as i32 && y < ((lines[row].y + line) * SCALE).round() as i32;
                        let (grey, on): (Vec<i32>, Vec<i32>) = (grey.into_iter().filter(|y| of_row(*y)).collect(), own.iter().copied().filter(|y| of_row(*y)).collect());
                        assert_eq!((grey.first(), grey.last()), (on.first(), on.last()), "{what}: as high as the box");
                        assert_eq!(on.len(), (line * SCALE) as usize, "{what}: all along it");
                        if n == 0 { assert_eq!(own.last(), on.last(), "{what}: not lower") } else { assert_eq!(own.first(), on.first(), "{what}: not higher") }
                    }
                }
            }
        }
    }
}

/// The row of words is black, and on a dark page as grey as its keys (it was black there, too, and could not be seen), with nothing along its edge, white words, and between each two of them one faint line, a pixel wide, in the middle of
/// the room between them. A word that is pressed has a lighter field.
#[test]
fn the_row_of_words_is_black_or_grey_with_a_faint_line_between_two() {
    let _look = one_look();
    wears(false);
    for (ground, tone, line, held) in [(Ground::Light, 0x00_0000, 49..=53, 0x30), (Ground::Dark, 0x23_2323, 92..=96, 0x3D)] {
        let mut p = Page::new(Kind::Read, TEXT);
        p.take.violet = false;
        p.set();
        p.twice("ttery");
        p.wait(900);
        let cv = bare(&mut p, ground);
        let m = p.take.menu.as_ref().unwrap();
        let (x0, y0) = ((m.place.x * SCALE) as i32, (m.place.y * SCALE) as i32);
        let (x1, y1) = (x0 + (m.wide * SCALE).round() as i32, y0 + 88);
        let black = |c: Color| c & 0xFF_FFFF == tone;
        // (along its edge, between its two round ends)
        assert!((x0 + 44..x1 - 44).all(|x| [y0, y0 + 1, y1 - 2, y1 - 1].iter().all(|y| black(cv.get(x, *y)))), "{ground:?}: no line along its edge");
        assert!((y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).any(|(x, y)| cv.get(x, y) & 0xFF_FFFF == 0xFF_FFFF), "its words are white");
        let y = (y0 + y1) / 2;
        assert_eq!(m.words.len(), 2);
        for w in m.words.iter().skip(1) {
            let x = ((m.place.x + w.1) * SCALE).round() as i32;
            let faint = cv.get(x, y) & 255;
            assert!(line.contains(&faint) && black(cv.get(x - 1, y)) && black(cv.get(x + 1, y)), "{ground:?}: {faint} of 255 between two words");
            assert!(black(cv.get(x, y0 + 20)) && black(cv.get(x, y1 - 21)), "it touches neither edge");
        }
        let (x, copy) = (x0 + 24, m.middle(0));
        p.down(copy.0, copy.1);
        p.wait(300);
        assert_eq!(bare(&mut p, ground).get(x, y) & 255, held, "{ground:?}: the field of a pressed word");
        p.up();
    }
}

/// The menu stands where it stands from its first picture on: it gets its light there, from 0.96 of its size on, round the middle of the edge that is next to the words, in 0.14 s; and it goes in 0.09, only
/// paler. Its last picture on the way is the one at rest. Black and like smoke, on a light page and on a dark one, over the words and under them.
#[test]
fn the_menu_only_gets_its_light_where_it_stands() {
    let _look = one_look();
    for (smoke, ground, top) in [(false, Ground::Light, 400.0), (false, Ground::Dark, 400.0), (true, Ground::Light, 400.0), (true, Ground::Dark, 400.0), (false, Ground::Light, 100.0)] {
        wears(smoke);
        let mut p = Page::new(Kind::Read, TEXT);
        (p.at.1, p.take.violet) = (top, false);
        p.set();
        p.twice("ttery");
        p.wait(600);
        // (only the menu: what is taken is looked at by itself)
        let menu = |p: &mut Page| { let was = std::mem::take(&mut p.take.fill); let cv = bare(p, ground); p.take.fill = was; cv };
        let rests = menu(&mut p);
        let (own, light) = drawn_on(&rests);
        assert_eq!((own[3] - own[1], own[0] >= 16, own[2] <= 704), (88, true, true), "{own:?}");
        let (x, y) = p.on("ttery");
        p.tap(x, y);
        let mut last = light;
        for n in 0..6 {
            let (b, light) = drawn_on(&menu(&mut p));
            // (of a faint grey on black the outermost pixels are gone first)
            let same = b == own || ground == Ground::Dark && b[0] >= own[0] && b[1] >= own[1] && b[2] <= own[2] && b[3] <= own[3];
            assert!(b[0] == usize::MAX || same, "it goes and stays as large as it is, picture {n}: {b:?}");
            assert!(light <= last && (n < 5 || light <= 12), "in 0.09 s it is as good as gone: {n}: {light} of {last}");
            last = light;
            p.wait(16);
        }
        p.wait(48);
        assert!(drawn_on(&menu(&mut p)).0[0] == usize::MAX);
        p.tap(x, y);
        while p.take.menu.is_none() { p.wait(16); }
        let (mut was, mut n) = (menu(&mut p), 0);
        while p.take.moving() {
            let size = p.take.menu.as_ref().unwrap().size;
            p.wait(16);
            n += 1;
            let is = menu(&mut p);
            let (b, _) = drawn_on(&is);
            let m = p.take.menu.as_ref().unwrap();
            assert!(m.size > size && m.size <= 1.0, "larger with every picture, and never too large: {size} {}", m.size);
            // (the edge next to the words stays, to the pixel; and it is as far from its place on the left as on the right)
            let edge = if top > 200.0 { (b[3], own[3]) } else { (b[1], own[1]) };
            assert!(edge.0.abs_diff(edge.1) <= if ground == Ground::Dark && !smoke { 1 } else { 0 }, "picture {n}: {b:?}");
            assert!((b[0] - own[0]).abs_diff(own[2] - b[2]) <= 1 && b[0] >= own[0] && b[2] <= own[2] && b[0] - own[0] <= 13, "picture {n}: {b:?} in {own:?}");
            assert!(n < 9 || m.there.value > 0.98, "in 0.14 s it is there: {n} {}", m.there.value);
            if !p.take.moving() {
                // the last one on its way and the first one at rest: not one of them is further from the other than one of 255
                let far = was.px.iter().zip(is.px.iter()).map(|(a, b)| (0..3).map(|k| (a >> (8 * k) & 255).abs_diff(b >> (8 * k) & 255)).max().unwrap()).max().unwrap();
                assert!(far <= 2, "smoke {smoke}, {ground:?}: it jumps by {far} as it comes to rest");
            }
            was = is;
        }
        assert!((8..16).contains(&n) && was.px[..] == rests.px[..], "{n} pictures, and at rest it is what it always is");
    }
    wears(false);
}

/// "This droplet when you select on the text is too much": in no picture of its coming and going does anything join the menu to the words. Between its edge and the handles there is the page, as it is.
#[test]
fn nothing_joins_the_menu_to_the_words() {
    let _look = one_look();
    for smoke in [false, true] {
        wears(smoke);
        for (ground, top) in [(Ground::Light, 400.0), (Ground::Dark, 400.0), (Ground::Light, 100.0)] {
            let mut p = Page::new(Kind::Write, TEXT);
            (p.at.1, p.most) = (top, 4000);
            p.set();
            put_by(Some("lamp"));
            let (x, y) = p.on("ttery");
            p.tap(x, y);
            p.wait(64);
            p.down(x, y);
            p.wait(48);
            p.up();
            let line = p.lines[1].y;
            let (from, to) = if top > 200.0 { (line - APART, line - OFF - HEAD - 0.5) } else { (line + 24.0 + OFF + HEAD + 0.5, line + 24.0 + APART) };
            for n in 0..60 {
                p.wait(16);
                if n == 40 {
                    let (x, y) = p.take.word_at(Word::Copy).unwrap();
                    p.down(x, y);
                    p.up();
                }
                let cv = bare(&mut p, ground);
                let page = cv.px[0];
                let other = ((from * SCALE) as usize..(to * SCALE) as usize).find(|y| (0..crate::W).any(|x| cv.px[y * crate::W + x] != page));
                assert_eq!(other, None, "smoke {smoke}, {ground:?}, picture {n}");
            }
        }
    }
    wears(false);
}

/// The lens grows out of the place it stands for and goes back into it, in one movement: small and on the words at first, with nothing enlarged in it; then larger with every picture, and further up, to its own place over the line, 15 over
/// it. From first to last its middle stays over the end that is pulled, nothing of it is drawn beside it, and in the end nothing of it is left.
#[test]
fn the_lens_grows_out_of_the_place_it_stands_for() {
    for ground in [Ground::Light, Ground::Dark] {
        let mut p = Page::new(Kind::Read, TEXT);
        p.twice("ttery");
        p.wait(600);
        let ball = p.ball(1);
        p.down(ball.0, ball.1);
        p.go(ball.0 + 3.0, ball.1);
        let lens = |p: &mut Page| p.with(|t, _, x, _| t.lens(&x[0])).map(|l| crate::faceplate::glass::covers(l.0.at));
        // (one at a time: it waits until the menu is as good as gone, and that is soon)
        let mut waits = 0;
        while lens(&mut p).is_none() {
            assert!(waits < 6);
            p.wait(16);
            waits += 1;
        }
        assert!(waits > 1 && p.take.gone.as_ref().is_none_or(|m| m.there.value < 0.35));
        let mut way = vec![lens(&mut p).unwrap()];
        while p.take.letter.there.moving() {
            p.wait(16);
            way.push(lens(&mut p).unwrap());
        }
        let (first, last) = (way[0], way[way.len() - 1]);
        assert!((14..30).contains(&way.len()), "{} pictures", way.len());
        // (the line is 24 high from 324 on)
        assert!(first.width() < 60 && first.width() == first.height() && first.y0 < 672 && first.y1 > 660, "it begins on the words, round: {first:?}");
        assert!((212..=214).contains(&last.width()) && (150..=152).contains(&last.height()) && (last.y0 + last.y1 - 2 * 2 * (336 - 68)).abs() <= 1, "{last:?}");
        for w in way.windows(2) {
            assert!(w[1].width() >= w[0].width() && w[1].y1 <= w[0].y1, "larger and further up with every picture: {w:?}");
            assert!((w[1].y1 - w[0].y1).abs() <= 26 && w[1].width() - w[0].width() <= 34, "and without a jump: {w:?}");
            assert!(((w[1].x0 + w[1].x1) / 2 - (p.ball(1).0 * SCALE) as i32).abs() <= 4, "over the end that is pulled");
        }
        p.up();
        let mut n = 0;
        while let Some(is) = lens(&mut p) {
            assert!(is.width() <= last.width() && is.y1 >= last.y1 - 1);
            p.wait(16);
            n += 1;
        }
        assert!((6..18).contains(&n), "{n} pictures");
        assert_eq!(p.take.letter.there.value, 0.0);
        let _ = ground;
    }
}

/// It has a little weight: a fast finger is ahead of it and draws it out, and as the finger rests it is over that again, as wide as it was, with one movement and without passing it. What is under the finger is over it all the time.
#[test]
fn the_magnifier_follows_with_a_little_weight() {
    let mut p = Page::new(Kind::Write, TEXT);
    p.most = 4000;
    p.set();
    let y = p.lines[2].y + 12.0;
    p.down(80.0, y);
    p.wait(420);
    p.wait(500);
    let lens = |p: &mut Page| p.with(|t, _, x, _| t.lens(&x[0])).unwrap().0;
    let rests = lens(&mut p);
    assert!((rests.at[2] - rests.at[0] - 212.0).abs() < 1.0);
    let (mut behind, mut wide) = (0f32, 0f32);
    for n in 1..=12 {
        p.go(80.0 + 14.0 * n as f32, y);
        p.wait(16);
        let l = lens(&mut p);
        let finger = (80.0 + 14.0 * n as f32) * SCALE;
        behind = behind.max(finger - (l.at[0] + l.at[2]) / 2.0);
        wide = wide.max(l.at[2] - l.at[0]);
        assert!((l.on.0 - finger).abs() < 30.0 && l.on.0 > l.at[0] + 20.0 && l.on.0 < l.at[2] - 20.0, "{} for {finger}", l.on.0);
    }
    assert!((12.0..50.0).contains(&behind) && (222.0..264.0).contains(&wide), "{behind} pixels behind, {wide} wide");
    let mut way = Vec::new();
    for _ in 0..40 { p.wait(16); let l = lens(&mut p); way.push((l.at[0] + l.at[2]) / 2.0); }
    assert!(way.windows(2).all(|w| w[1] >= w[0] - 0.05), "it does not pass the finger: {way:?}");
    let l = lens(&mut p);
    assert!((l.at[2] - l.at[0] - 212.0).abs() < 1.0 && ((l.at[0] + l.at[2]) / 2.0 - 248.0 * SCALE).abs() < 1.0);
    // beyond the end of its line it is let go of: the caret falls to its letter, and the magnifier goes into it there, not where the finger was; and only then the menu comes
    p.drag((248.0, y), (320.0, y));
    p.wait(500);
    p.up();
    let (mut last, mut both) = (None, false);
    for _ in 0..40 {
        p.wait(16);
        let l = p.with(|t, _, x, _| t.lens(&x[0]));
        both |= l.is_some_and(|l| l.1 > 0.8) && p.take.menu.is_some();
        // (over the caret in every picture)
        if let Some((l, _)) = l.filter(|_| p.take.free.on) {
            let middle = (l.at[0] + l.at[2]) / 2.0 / SCALE;
            assert!((middle - p.take.free.x.value).abs() < (l.at[2] - l.at[0]) / 2.0 / SCALE, "{middle} for {}", p.take.free.x.value);
        }
        last = l.or(last);
    }
    let caret = (p.lines[p.take.caret.own.line()].x + p.take.caret.own.x()) * SCALE;
    let at = last.unwrap().0.at;
    assert!(((at[0] + at[2]) / 2.0 - caret).abs() < 6.0 && at[2] - at[0] < 60.0, "{at:?} for {caret}");
    assert!(!both && p.take.menu.is_some(), "one thing at a time");
}

/// For the eye: LOUPE_FILM=DIR writes how the magnifier comes, goes with a fast finger, and goes; and how a held space bar leads the caret over two lines and lets it fall: 60 a second, red, green, blue, 720 by 480 from y 230 on, by day and in the dark.
#[test]
fn films_of_the_magnifier() {
    let Some(dir) = std::env::var_os("LOUPE_FILM") else { return };
    let _look = one_look();
    wears(false);
    for (name, ground) in [("light", Ground::Light), ("dark", Ground::Dark)] {
        for way in ["finger", "space"] {
            let mut p = Page::new(Kind::Write, TEXT);
            p.most = 4000;
            p.set();
            let mut film: Vec<u8> = Vec::new();
            let mut takes = |p: &mut Page| { let cv = drawn(p, ground).1; film.extend(cv.px[460 * 720..940 * 720].iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8])); };
            let y = p.lines[3].y + 12.0;
            if way == "finger" {
                p.down(110.0, y);
                p.wait(400);
                for _ in 0..34 { p.wait(16); takes(&mut p); }
                for n in 1..=16 { let k = n as f32 / 16.0; p.go(110.0 + 170.0 * k * k * (3.0 - 2.0 * k), y); p.wait(16); takes(&mut p); }
                for _ in 0..20 { p.wait(16); takes(&mut p); }
                p.up();
                for _ in 0..22 { p.wait(16); takes(&mut p); }
            } else {
                p.tap(150.0, y);
                p.wait(400);
                let lead = |p: &mut Page, by: Option<(f32, f32)>| { p.with(|t, f, x, now| t.lead(f, x, 7, by, now)); p.wait(16); };
                for _ in 0..24 { lead(&mut p, Some((0.0, 0.0))); takes(&mut p); }
                for n in 1..=30 { let k = n as f32 / 30.0; let e = k * k * (3.0 - 2.0 * k); lead(&mut p, Some((64.0 * e, -26.0 * e))); takes(&mut p); }
                for _ in 0..12 { lead(&mut p, Some((64.0, -26.0))); takes(&mut p); }
                for _ in 0..24 { lead(&mut p, None); takes(&mut p); }
            }
            std::fs::write(std::path::Path::new(&dir).join(format!("{way}-{name}.raw")), &film).unwrap();
        }
    }
    wears(false);
}

/// A letter instead of the glass (`fp.lens` = letter): it grows out of the same place into the same box at the same time, it is one plain tone at its ends, with the place that is meant in its middle; nothing is drawn beyond the places
/// that are named; let go of, nothing of it is left.
#[test]
fn a_letter_can_stand_there_instead_of_the_lens() {
    let _look = one_look();
    for (ground, tone, place) in [(Ground::Light, 0xDE, 0u32), (Ground::Dark, 0x30, 0xFF)] {
        look::wear(look::settings_from(&[("lens", "letter")]));
        let mut p = Page::new(Kind::Read, TEXT);
        p.twice("ttery");
        p.wait(600);
        let rests = bare(&mut p, ground).px.to_vec();
        let ball = p.ball(1);
        p.down(ball.0, ball.1);
        p.go(ball.0 + 3.0, ball.1);
        for _ in 0..40 {
            p.wait(16);
            let (under, over, boxes) = drawn(&mut p, ground);
            for (n, (a, b)) in under.px.iter().zip(over.px.iter()).enumerate() {
                let (x, y) = ((n % crate::W) as i32, (n / crate::W) as i32);
                assert!(a & 0xff_ffff == b & 0xff_ffff || boxes.iter().any(|r| r.contains(x, y)), "({x}, {y}) is in none of {boxes:?}");
            }
        }
        let at = p.with(|t, _, x, _| t.lens(&x[0])).unwrap().0.at.map(|v| v.round() as i32);
        let (cv, mid) = (bare(&mut p, ground), (at[1] + at[3]) / 2);
        assert_eq!([at[0] + 3, at[2] - 4].map(|x| cv.get(x, mid) & 0xFF), [tone; 2], "{ground:?}: plain at both ends");
        assert!((-3..=3).any(|d| cv.get((at[0] + at[2]) / 2 + d, mid) & 0xFF == place), "{ground:?}: the end that is pulled stands in the middle");
        p.up();
        p.go(ball.0, ball.1);
        p.wait(900);
        let left = bare(&mut p, ground);
        assert!((at[1]..at[3]).all(|y| (at[0]..at[2]).all(|x| p.take.menu.is_some() || left.get(x, y) == rests[y as usize * crate::W + x as usize])), "{ground:?}");
        assert_eq!(p.take.letter.there.value, 0.0);
    }
    wears(false);
}

/// What is copied: the menu goes, and a light runs through the words once, in 0.35 s, no more than a third lighter anywhere. Nothing else answers: no word, no sign, nothing that rises, and the top edge is
/// told nothing. Then it is let go of.
#[test]
fn a_faint_light_runs_through_what_was_copied_and_nothing_else_answers() {
    for ground in [Ground::Light, Ground::Dark] {
        let mut p = Page::new(Kind::Read, TEXT);
        p.twice("ttery");
        p.wait(400);
        let (_, taken, _) = drawn(&mut p, ground);
        let (x, y) = p.take.word_at(Word::Copy).unwrap();
        p.down(x, y);
        p.wait(48);
        assert_eq!(p.up(), Did::Copied);
        let (a, b, line) = (p.place(TEXT.find("battery").unwrap()).0, p.place(TEXT.find("battery").unwrap() + 7).0, p.lines[1].y);
        let grey = |c: Color| (c & 255) as f32 / 255.0;
        // how much lighter each column of the film is than it was, where no letter is (its row right over them)
        let lit = |cv: &Canvas| (((a + 5.0) * 2.0) as usize..((b - 5.0) * 2.0) as usize).map(|x| { let n = ((line + 2.0) * 2.0) as usize * crate::W + x; (grey(cv.px[n]) - grey(taken.px[n])) / (1.0 - grey(taken.px[n])) }).collect::<Vec<f32>>();
        let (mut tops, mut most, mut frames) = (Vec::new(), 0f32, 0);
        for n in 0..30 {
            let (page, over, boxes) = drawn(&mut p, ground);
            if n >= 8 {
                assert!(boxes.iter().all(|r| r.y0 >= (2.0 * (line - OFF - HEAD)) as i32 - 6), "the menu is gone after 0.1 s: {boxes:?}");
            }
            let lit = lit(&over);
            let top = (0..lit.len()).max_by(|a, b| lit[*a].total_cmp(&lit[*b])).unwrap();
            frames += usize::from(p.take.answered().is_some());
            // (as the light leaves, the film goes)
            if p.take.fill.target > 0.5 {
                most = most.max(lit[top]);
                if lit[top] > 0.25 {
                    tops.push(top);
                }
            }
            if n > 28 {
                assert!(page.px[..] == over.px[..], "and all of it is over");
            }
            p.wait(16);
        }
        assert!((20..=23).contains(&frames) && (0.28..=0.34).contains(&most), "{frames} pictures, {most} at most");
        assert!(tops.len() > 3 && tops.windows(2).all(|w| w[1] >= w[0]), "once, from the left to the right: {tops:?}");
        assert!(!p.take.moving());
    }
}

/// Pasted it is there, in the next picture, with the caret behind it; cut it is gone, and the line has closed; and all of it is taken at once, not line after line.
#[test]
fn what_is_put_in_or_cut_is_so_in_the_next_picture() {
    for (word, after) in [(Word::Paste, "your half past seven. It"), (Word::Cut, "of your. It")] {
        let mut p = Page::new(Kind::Write, TEXT);
        p.most = 4000;
        put_by(Some("half past seven"));
        p.set();
        p.twice("ttery");
        p.wait(400);
        let (x, y) = p.take.word_at(word).unwrap();
        p.down(x, y);
        p.wait(48);
        p.up();
        assert!(p.text.contains(after), "{}", p.text);
        // (without the menu, which goes)
        p.take.gone = None;
        let (page, over, _) = drawn(&mut p, Ground::Light);
        let caret = p.place(p.take.caret_in(7, &p.text));
        let other: Vec<usize> = (0..page.px.len()).filter(|i| page.px[*i] != over.px[*i]).collect();
        assert!(!other.is_empty() && other.iter().all(|i| (((i % crate::W) as f32 / 2.0) - caret.0).abs() <= 2.5 && (((i / crate::W) as f32 / 2.0) - caret.1).abs() <= 11.5), "{word:?}: all that is laid over the page is the caret");
        assert!(other.iter().any(|i| over.px[*i] & 0xFF_FFFF == 0), "and that is there, all of it");
    }
    let mut p = Page::new(Kind::Write, TEXT);
    p.most = 4000;
    p.set();
    p.twice("ttery");
    p.wait(400);
    let (x, y) = p.take.word_at(Word::All).unwrap();
    p.down(x, y);
    p.wait(48);
    p.up();
    p.take.gone = None;
    let first = bare(&mut p, Ground::Light);
    // (each paragraph under a piece of its own: an empty line has none)
    assert_eq!(p.take.rows.iter().map(|r| r.line).collect::<Vec<_>>(), (0..p.lines.len()).filter(|n| p.lines[*n].from < p.lines[*n].to).collect::<Vec<_>>());
    assert!(p.take.rows.len() < p.lines.len());
    p.wait(100);
    assert!(bare(&mut p, Ground::Light).px[..] == first.px[..], "the first picture of it is the one at rest");
    p.wait(300);
    assert_eq!(p.words(), ["Copy", "Cut", "Violet"].into_iter().filter(|w| p.words().contains(w)).collect::<Vec<_>>(), "and its own words come");
}

/// White words can be read on the menu whatever is under it: a white page, a black one, a picture of the sea with the sun in it, stripes. Never less than 4.5 to 1 (what WCAG asks for words of this size).
/// Black, and the grey it is on a dark page, are the same everywhere; through smoke one sees the page.
#[test]
fn over_every_picture_its_words_can_be_read() {
    let light = |c: Color| {
        let one = |s: u32| { let v = (c >> s & 255) as f32 / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
        0.2126 * one(16) + 0.7152 * one(8) + 0.0722 * one(0)
    };
    let sea = |x: usize, y: usize| {
        let (u, v) = (x as f32 / crate::W as f32, y as f32 / crate::H as f32);
        let (sun, wave) = ((-((u - 0.62) * 3.0).powi(2) - ((v - 0.36) * 9.0).powi(2)).exp(), 0.5 + 0.5 * ((v * 90.0).sin() + (u * 9.0 + v * 40.0).cos()) / 2.0);
        let one = |sky: f32, water: f32, gold: f32| ((if v < 0.42 { sky + (gold - sky) * sun } else { water * (0.6 + 0.6 * wave) + gold * 0.3 * sun }) as u32).min(255);
        0xFF00_0000 | one(118.0, 24.0, 255.0) << 16 | one(166.0, 92.0, 226.0) << 8 | one(214.0, 120.0, 150.0)
    };
    let stripes = |x: usize, y: usize| if (x / 9 + y / 9) % 2 == 0 { 0xFFFF_FFFF } else { 0xFF10_1010 };
    let pages: [(&str, Ground, &dyn Fn(usize, usize) -> Color); 6] = [
        ("white", Ground::Light, &|_, _| 0xFFFF_FFFF), ("black", Ground::Dark, &|_, _| 0xFF00_0000), ("sea", Ground::Light, &sea), ("sea-dark", Ground::Dark, &sea), ("stripes", Ground::Light, &stripes), ("stripes-dark", Ground::Dark, &stripes),
    ];
    let _look = one_look();
    for (name, ground, page, smoke) in [false, true].into_iter().flat_map(|smoke| pages.iter().map(move |p| (p.0, p.1, p.2, smoke))) {
        wears(smoke);
        let mut p = Page::new(Kind::Write, TEXT);
        p.most = 4000;
        put_by(Some("lamp"));
        p.set();
        p.twice("ttery");
        p.wait(900);
        let mut cv = Canvas::new(crate::W, crate::H);
        for (n, c) in cv.px.iter_mut().enumerate() {
            *c = page(n % crate::W, n / crate::W);
        }
        for l in &p.lines {
            p.f.label(&mut cv, SAID, &TEXT[l.from..l.to], l.x, l.y, if ground == Ground::Dark { 0xFFFF_FFFF } else { 0xFF00_0000 });
        }
        p.with(|t, f, x, _| t.draw(&mut cv, f, x, ground));
        writes(&cv, &format!("over-{name}{}", if smoke { "-smoke" } else { "" }));
        // (between two words, and at its beginning: there is nothing but its ground)
        let m = p.take.menu.as_ref().unwrap();
        let places: Vec<f32> = m.words.iter().skip(1).map(|w| m.place.x + w.1).chain([m.place.x + 13.0]).collect();
        let (mut low, mut high) = (f32::MAX, 0f32);
        for x in places {
            // (beside the faint line between two words, which has a test of its own)
            for (dx, y) in (3..=5).flat_map(|dx| (6..38).map(move |y| (dx, y))) {
                let c = cv.px[((m.place.y + y as f32) * 2.0) as usize * crate::W + (x * 2.0) as usize + dx as usize * usize::from(dx > 0)];
                (low, high) = (low.min(light(c)), high.max(light(c)));
            }
        }
        let words = 1.05 / (high + 0.05);
        assert!(words >= 4.5, "{name}: {words} to 1");
        if !smoke {
            let tone = light(if ground == Ground::Dark { dark::KEY } else { dark::BLACK });
            assert_eq!((low, high), (tone, tone), "{name}: it is one tone");
        }
        // (and one sees what is taken: along the upper edge of the word, over its letters, the ground is another one than it was)
        let (l, line) = (p.lines[1], p.place(TEXT.find("battery").unwrap()));
        let y = (l.y * 2.0) as usize + 7;
        let step = (20..60).map(|n| {
            let x = (line.0 * 2.0) as usize + n;
            let (bare, film) = (page(x, y), cv.px[y * crate::W + x]);
            (0..3).map(|c| (bare >> (8 * c) & 255).abs_diff(film >> (8 * c) & 255)).max().unwrap()
        }).max().unwrap();
        assert!(step >= 14, "{name}: the film is not seen, {step}");
        if smoke && (name.starts_with("sea") || name.starts_with("stripes")) {
            assert!(high - low > 0.002, "{name}: what is under it shows through, {low} to {high}");
        }
    }
    wears(false);
}

/// In a look that has a white of its own (ivory, by day) the menu is black and its words are white all the same, and what is taken has the page's own tone, only darker.
#[test]
fn in_a_look_with_a_white_of_its_own_the_menu_is_what_it_is() {
    let mut p = Page::new(Kind::Read, TEXT);
    p.twice("ttery");
    p.wait(900);
    let ivory: [(u8, Color); 11] = std::array::from_fn(|n| { let v = (n * 255 / 10) as u32; (v as u8, v * 244 / 255 << 16 | v * 239 / 255 << 8 | v * 226 / 255) });
    crate::dusk::by_day(Some(&ivory));
    let mut cv = Canvas::new(crate::W, crate::H);
    cv.fill(cv.bounds(), 0xFFFF_FFFF);
    let page = cv.px[0] & 0xFF_FFFF;
    p.with(|t, f, x, _| t.draw(&mut cv, f, x, Ground::Light));
    crate::dusk::by_day(None);
    writes(&cv, "ivory");
    assert_eq!(page, 0xF4_EFE2);
    let m = p.take.menu.as_ref().unwrap();
    let all = |x0: f32, y0: f32, w: f32, h: f32| ((y0 * 2.0) as usize..((y0 + h) * 2.0) as usize).flat_map(|y| ((x0 * 2.0) as usize..((x0 + w) * 2.0) as usize).map(move |x| (x, y))).map(|(x, y)| cv.px[y * crate::W + x] & 0xFF_FFFF).collect::<Vec<_>>();
    let copy = all(m.place.x + m.words[0].1 + 4.0, m.place.y + 12.0, m.words[0].2 - 8.0, 20.0);
    assert!(copy.contains(&0xFF_FFFF) && copy.contains(&0) && copy.iter().all(|c| c & 255 == c >> 8 & 255 && c & 255 == c >> 16), "Copy is white on black");
    let (line, at) = (p.lines[1], p.place(TEXT.find("battery").unwrap()));
    let film = cv.px[((line.y + 12.0) * 2.0) as usize * crate::W + ((at.0 + 20.0) * 2.0) as usize] & 0xFF_FFFF;
    assert_eq!(film, crate::canvas::mix_w(page, 0, 39) & 0xFF_FFFF, "the film: {film:06x}");
}

/// A phone that is told to keep still (Settings): everything is there, or gone, in the next picture, and no light runs.
#[test]
fn told_to_keep_still_everything_is_there_at_once() {
    super::take::STILL.set(true);
    let mut p = Page::new(Kind::Write, TEXT);
    p.most = 4000;
    p.set();
    let (x, y) = p.on("ttery");
    p.tap(x, y);
    p.wait(64);
    p.down(x, y);
    p.wait(16);
    assert!(p.take.fill.value == 1.0 && p.take.ends.iter().all(|e| e.seen));
    p.up();
    p.wait(128);
    assert!(p.take.menu.as_ref().is_some_and(|m| m.there.value == 1.0 && m.size == 1.0));
    let ball = p.ball(1);
    p.down(ball.0, ball.1);
    p.go(ball.0 + 40.0, ball.1);
    p.wait(16);
    assert!(p.take.gone.is_none() && p.take.menu.is_none() && p.take.letter.there.value == 1.0);
    p.up();
    p.wait(160);
    assert_eq!(p.take.letter.there.value, 0.0);
    let (x, y) = p.take.word_at(Word::Copy).unwrap();
    p.down(x, y);
    p.wait(48);
    assert_eq!(p.up(), Did::Copied);
    p.wait(32);
    assert!(p.take.gone.is_none() && p.take.answered().is_none(), "no light runs");
    p.wait(500);
    assert!(!p.take.moving() && p.take.fill.value == 0.0);
    super::take::STILL.set(false);
}

/// What one sees once a word of the menu was chosen, frame by frame (SELECT_SHOTS): whatever goes on, the last picture is the page itself with its caret, and nothing is laid beyond the places that are named.
#[test]
fn what_a_word_of_the_menu_does_leaves_nothing_behind() {
    let _look = one_look();
    for (smoke, ground) in [(false, Ground::Light), (false, Ground::Dark), (true, Ground::Light), (true, Ground::Dark)] {
        wears(smoke);
        let name = format!("{}{}", if ground == Ground::Dark { "dark" } else { "light" }, if smoke { "-smoke" } else { "" });
        for (what, kind, word) in [("copy", Kind::Read, Word::Copy), ("cut", Kind::Write, Word::Cut), ("paste", Kind::Write, Word::Paste), ("all", Kind::Write, Word::All)] {
            let mut p = Page::new(kind, TEXT);
            p.most = 4000;
            put_by(Some("half past seven"));
            p.set();
            p.twice("ttery");
            p.wait(300);
            let (x, y) = p.take.word_at(word).unwrap();
            p.down(x, y);
            p.wait(64);
            p.up();
            for n in 0..40 {
                let (page, over, boxes) = drawn(&mut p, ground);
                if n < 30 {
                    writes_part(&over, &format!("film-{what}-{name}-{n:02}"), 480, 800);
                }
                for (n, (a, b)) in page.px.iter().zip(over.px.iter()).enumerate() {
                    let (x, y) = ((n % crate::W) as i32, (n / crate::W) as i32);
                    assert!(a & 0xff_ffff == b & 0xff_ffff || boxes.iter().any(|r| r.contains(x, y)), "{what}: ({x}, {y}) is in none of {boxes:?}");
                }
                p.wait(16);
            }
            if word != Word::All {
                p.take.let_go();
                p.wait(300);
                p.take.clear();
                let (page, over, _) = drawn(&mut p, ground);
                assert!(page.px[..] == over.px[..], "{what}");
            }
        }
    }
    wears(false);
}

/// A frame under a finger is cheap: no line is measured twice, and what is drawn costs a small part of a frame.
#[test]
fn a_frame_under_a_finger_measures_no_line_twice() {
    let mut p = Page::new(Kind::Read, &TEXT.repeat(30));
    p.seen = [0.0, 100.0, 360.0, 700.0];
    p.set();
    p.twice("ttery");
    let ball = p.ball(1);
    p.down(ball.0, ball.1);
    p.drag(ball, (300.0, 600.0));
    let before = p.take.measured();
    let began = Instant::now();
    for n in 0..100 {
        p.go(60.0 + n as f32 * 2.0, 600.0);
    }
    let each = began.elapsed().as_secs_f32() * 10.0;
    assert!(p.take.measured() - before <= 1, "{}", p.take.measured() - before);
    let mut page = Canvas::new(crate::W, crate::H);
    let began = Instant::now();
    for _ in 0..50 {
        p.with(|t, f, x, _| t.draw(&mut page, f, x, Ground::Dark));
    }
    println!("a move {each:.3} ms, a picture {:.3} ms, {} lines", began.elapsed().as_secs_f32() * 20.0, p.take.rows.len());
}

/// `cargo test --release -p violet how_long_a_picture_takes -- --ignored --nocapture`: what is laid over the page, in the pictures of a movement. A phone takes 10 to 15 times as long.
#[test]
#[ignore = "a measurement, not a check"]
fn how_long_a_picture_takes() {
    let _look = one_look();
    for (smoke, ground) in [(false, Ground::Light), (false, Ground::Dark), (true, Ground::Light), (true, Ground::Dark)] {
        wears(smoke);
        let mut p = Page::new(Kind::Write, TEXT);
        p.most = 4000;
        put_by(Some("lamp"));
        p.set();
        let mut cv = Canvas::new(crate::W, crate::H);
        cv.fill(cv.bounds(), if ground == Ground::Dark { 0xFF00_0000 } else { 0xFFFF_FFFF });
        let mut clock = |p: &mut Page, what: &str, frames: usize| {
            let mut all = Vec::new();
            for _ in 0..frames {
                p.wait(16);
                // (a Mac that is busy with other things takes longer now and then: each picture five times, and the quickest counts)
                let one = |p: &mut Page, cv: &mut Canvas| {
                    let t = Instant::now();
                    p.with(|t, f, x, _| t.draw(cv, f, x, ground));
                    t.elapsed().as_secs_f64() * 1000.0
                };
                let first = one(p, &mut cv);
                all.push((0..4).fold(first, |least, _| {
                    p.take.under.gone();
                    least.min(one(p, &mut cv))
                }));
            }
            all.sort_by(f64::total_cmp);
            println!("{ground:?}{} {what}: {:.3} ms, the slowest of {frames} {:.3}", if smoke { ", smoke," } else { "" }, all.iter().sum::<f64>() / frames as f64, all[frames - 1]);
        };
        let (x, y) = p.on("ttery");
        p.tap(x, y);
        p.wait(64);
        p.down(x, y);
        clock(&mut p, "what is taken comes", 8);
        p.up();
        p.wait(112);
        clock(&mut p, "its menu comes", 14);
        clock(&mut p, "it stands", 30);
        let ball = p.ball(1);
        p.down(ball.0, ball.1);
        p.go(ball.0 + 6.0, ball.1);
        for n in 0..3 {
            p.go(ball.0 + 10.0 * n as f32, ball.1);
            clock(&mut p, "an end is pulled", 12);
        }
        p.up();
        p.wait(600);
        let (x, y) = p.take.word_at(Word::Copy).unwrap();
        p.down(x, y);
        p.wait(64);
        p.up();
        clock(&mut p, "copied", 30);
    }
    wears(false);
}

/// (The owner, 28 December: "it should not be rounded at the end the selected text, that makes no sense that the box is rounded when fully selected".) One word, a few lines and all of a text lie under plain rectangles:
/// every corner of a line is as much under the film as its middle, nothing outside it is, and between two lines there is nothing, also where they stand a little apart. An empty line keeps two paragraphs apart.
#[test]
fn what_is_taken_lies_under_plain_rectangles() {
    for (ground, apart) in [(Ground::Light, 0.0), (Ground::Dark, 0.0), (Ground::Light, 3.0), (Ground::Dark, 3.5)] {
        for (name, part) in [("word", 4..9), ("lines", 6..TEXT.len() - 8), ("all", 0..TEXT.len())] {
            let mut p = Page::new(Kind::Read, TEXT);
            p.lines.iter_mut().enumerate().for_each(|(n, l)| l.y += apart * n as f32);
            p.with(|t, f, x, now| { t.take(&x[0], part.clone()); t.step(f, x, now); });
            p.wait(400);
            let name = format!("film-{name}-{}{apart}", if ground == Ground::Dark { "dark" } else { "light" });
            writes(&drawn(&mut p, ground).1, &name);
            // (the film alone: no letters, no handles)
            let mut cv = Canvas::new(crate::W, crate::H);
            cv.fill(cv.bounds(), if ground == Ground::Dark { 0xFF00_0000 } else { 0xFFFF_FFFF });
            p.take.ends.iter_mut().for_each(|e| e.seen = false);
            let rows = p.with(|t, f, x, _| {
                t.on_page(&mut cv, f, x, ground, (f32::MIN, f32::MAX));
                t.want(f, &x[0])
            });
            let (film, high) = (if ground == Ground::Dark { 0x3A } else { 0xD8 }, SAID.line);
            let px = |v: f32| (v * SCALE).round() as i32;
            let mut under = 0;
            for (n, &(line, l, r)) in rows.iter().enumerate() {
                let (q, next) = (p.lines[line], rows.get(n + 1).map(|r| p.lines[r.0].y));
                let foot = next.filter(|y| y - q.y < 1.9 * high).unwrap_or(q.y + high);
                let (x0, x1) = (px(q.x + l), px(q.x + r));
                for y in px(q.y)..px(foot) {
                    under += (x1 - x0) as usize;
                    assert!((x0..x1).all(|x| cv.get(x, y) & 255 == film), "{name}: row {y} of line {line}");
                }
            }
            let ground = cv.get(0, 0);
            assert_eq!(cv.px.iter().filter(|c| **c != ground).count(), under, "{name}: and nothing else");
        }
    }
}

/// For the canvas (SELECT_FILM=DIR): an end of what is marked pulled along its line and over the next one, picture by picture, each as it is once it rests there; and what stands there when the finger has gone.
#[test]
fn a_film_of_an_end_that_is_pulled() {
    let Some(dir) = std::env::var_os("SELECT_FILM") else { return };
    let _look = one_look();
    wears(false);
    for (name, ground) in [("light", Ground::Light), ("dark", Ground::Dark)] {
        let page = |p: &mut Page, name: String| {
            let (_, over, _) = drawn(p, ground);
            let mut out = format!("P6 720 480 255\n").into_bytes();
            out.extend(over.px[380 * crate::W..860 * crate::W].iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8]));
            std::fs::write(std::path::Path::new(&dir).join(name), out).unwrap();
        };
        for n in 0..=44 {
            let mut p = Page::new(Kind::Write, TEXT);
            (p.most, p.keys) = (4000, Keyboard::default());
            p.set();
            p.twice("ttery");
            p.wait(600);
            let ball = p.ball(1);
            let x = 24.0 + 7.0 * n as f32;
            p.down(ball.0, ball.1);
            for k in 1..=6 {
                p.go(ball.0 + (x - ball.0) * k as f32 / 6.0, ball.1);
            }
            p.wait(400);
            page(&mut p, format!("{name}-{n:02}.ppm"));
            if n % 4 == 0 {
                p.up();
                p.wait(500);
                page(&mut p, format!("{name}-up-{:02}.ppm", n / 4));
            }
        }
    }
}
