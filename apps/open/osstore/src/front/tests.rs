use super::*;
use crate::app::{Ask, Scr};
use crate::data::Installed;
use crate::ships;
use std::time::Duration;

/// The store with what comes with the phone in it, as the loop runs its first page.
pub(crate) struct Stage {
    pub app: App,
    pub f: Typography,
    pub fonts: Fonts,
    pub cv: Canvas,
    sheets: [Canvas; 2],
    t: Instant,
    us: u64,
    pub film: Option<(String, String, usize)>,
    /// Whether two pages were beside each other in the last picture.
    beside: bool,
    /// A letter was typed since then: all of it is drawn (main.rs).
    typed: bool,
    /// How many pixels the last picture was made of, and whether only what is over the keyboard was drawn.
    made: (usize, bool),
}
impl Stage {
    fn new(still: bool) -> Stage {
        Stage::wearing("all", still)
    }
    /// The same where the first page stands another way (wall.rs).
    pub fn wearing(front: &'static str, still: bool) -> Stage {
        fp::look::wear(fp::look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("iconTheme", "rough"), (crate::wall::KEY, front)]));
        fp::look::exchange(std::env::var_os("DARK").is_some());
        let (f, fonts) = (Typography::load(), Fonts::faceplate());
        let mut app = App::new(Index { github: true, ..Index::default() }, Installed::default());
        app.bring(ships::items());
        (app.now, app.loading, app.still) = (90_000_000, false, still);
        app.time.learn(&Installed::default(), 100, 100);
        for name in app.index.items.iter().map(|i| i.picture.clone()).collect::<Vec<_>>() {
            app.pics.insert(name.clone(), ships::picture(&name).unwrap());
        }
        for name in app.index.items.iter().map(wall::picture).chain([format!("home{}", ships::YOURS)]).collect::<Vec<_>>() {
            app.pics.insert(name.clone(), ships::picture(&name).unwrap());
        }
        app.since -= Duration::from_secs(9);
        app.fit(&f);
        let t = violet::frame::time();
        let canvas = || Canvas::new(violet::W, violet::H);
        let mut s = Stage { app, f, fonts, cv: canvas(), sheets: [canvas(), canvas()], t, us: 1_000_000, film: None, beside: false, typed: false, made: (0, false) };
        if front != "all" {
            // (as the store finds it when it is seen: it is on)
            s.app.worn(&s.f, 100);
        }
        s.go(2);
        s
    }
    pub fn go(&mut self, frames: usize) {
        for _ in 0..frames {
            self.t += Duration::from_micros(16_667);
            self.us += 16_667;
            violet::frame::stands_at(Some(self.t));
            if self.app.list_ref().moving() || self.app.list_ref().tracking() {
                self.app.list().step(self.t);
            }
            self.app.goes_on(&self.f, self.t);
            self.app.flow(self.t);
            if let Some((field, text, keys)) = self.app.written() {
                field.step_at(text, keys, self.t);
            }
            self.cv.reset_clip();
            self.beside = self.app.front.beside();
            if self.beside {
                let [a, b] = &mut self.sheets;
                self.app.draw_beside(&mut self.cv, &self.f, &self.fonts, [a, b], 0);
                fp::home_indicator(&mut self.cv);
            } else {
                let over = self.app.front.part().filter(|_| !std::mem::take(&mut self.typed));
                if let Some([y0, y1]) = over {
                    self.cv.set_clip(Rect::new(0, y0, violet::W as i32, y1));
                }
                violet::shop::meter::since();
                self.app.draw(&mut self.cv, &self.f, &self.fonts);
                self.made = (violet::shop::meter::since(), over.is_some());
                self.cv.reset_clip();
            }
            if let Some((dir, name, n)) = &mut self.film {
                crate::shot(&self.cv, std::path::Path::new(dir), &format!("{name}-{n:03}"));
                *n += 1;
            }
        }
    }
    pub fn touch(&mut self, kind: u16, x: f32, y: f32) -> Option<Ask> {
        self.app.touch(&self.f, kind, x, y, self.us)
    }
    pub fn tap(&mut self, x: f32, y: f32) -> Option<Ask> {
        self.touch(TOUCH_DOWN, x, y);
        self.go(4);
        self.touch(TOUCH_UP, x, y)
    }
    pub fn drag(&mut self, from: (f32, f32), to: (f32, f32), frames: usize) {
        self.touch(TOUCH_DOWN, from.0, from.1);
        for k in 1..=frames {
            let t = k as f32 / frames as f32;
            self.touch(TOUCH_MOVE, from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
            self.go(1);
        }
        self.touch(TOUCH_UP, to.0, to.1);
    }
}
impl Drop for Stage {
    fn drop(&mut self) {
        violet::frame::stands_at(None);
        fp::look::wear(fp::look::Settings::default());
    }
}
impl Stage {
    /// The first page at rest, drawn whole.
    pub fn whole(&self) -> Canvas {
        let mut cv = Canvas::new(violet::W, violet::H);
        self.app.draw(&mut cv, &self.f, &self.fonts);
        cv
    }
    pub fn names(&self) -> Vec<String> {
        self.app.page(&self.f, Scr::Main).put.into_iter().filter_map(|q| if let El::Phone { first, .. } = q.el { Some(first) } else { None }).collect()
    }
    fn word(&self) -> Option<String> {
        self.app.page(&self.f, Scr::Main).put.into_iter().find_map(|q| if let El::Part(name, _) | El::Sub(name) = q.el { Some(name) } else { None })
    }
    /// Where the middle of a kind's row is, once they stand there.
    pub fn row(&self, n: usize) -> f32 {
        self.app.foot(false).row(n)
    }
    /// The last picture is what all of it would be, drawn at once.
    fn whole_as_drawn(&self, of: &str) {
        let whole = self.whole();
        let other: Vec<(usize, usize)> = (0..self.cv.px.len()).filter(|i| self.cv.px[*i] != whole.px[*i]).map(|i| (i % violet::W, i / violet::W)).collect();
        assert!(other.is_empty(), "a part is what all of it is: {of}: {} from {:?} to {:?}", other.len(), other[0], other[other.len() - 1]);
    }
    fn state(&self) -> (bool, bool, Kind, bool) {
        let s = &self.app.front;
        (s.whole, s.find.open, s.kind(), s.moving())
    }
    /// These rows of the glass are as in `was`.
    fn same(&self, was: &Canvas, rows: std::ops::Range<i32>) -> bool {
        rows.clone().all(|y| self.cv.px[y as usize * violet::W..(y as usize + 1) * violet::W] == was.px[y as usize * violet::W..(y as usize + 1) * violet::W])
    }
}
/// (28 December, the owner's phone: with a letter each picture of the movement took 20 to 38 ms, twice what there is.) What it is made of is held to what the phone can do, whatever is typed and taken back and in the middle of what: only what is
/// over the keyboard is drawn, that is what all of it would be, and each picture is made of less than two and a half times the pixels there are to be seen. (All of the glass once is 1.15 million; it was four to seven million.)
#[test]
fn a_letter_is_no_more_than_the_phone_can_do() {
    let _look = fp::look::hold_worn();
    for front in ["all", "wall", "parts"] {
        let mut s = Stage::wearing(front, false);
        s.tap(KEY, FOOT);
        s.go(60);
        s.tap(84.0, FOOT);
        s.go(60);
        let seen = violet::W * violet::keyboard::TOP as usize;
        let (mut most, mut all, mut frames) = (0, 0, 0);
        for (key, wait) in [(Key::Typed('e'), 40), (Key::Back, 40), (Key::Typed('e'), 3), (Key::Typed('s'), 3), (Key::Back, 5), (Key::Back, 40), (Key::Typed('w'), 6), (Key::Typed('i'), 40)] {
            s.app.typed_key(&s.f, key);
            s.typed = true;
            for _ in 0..wait {
                let goes = s.app.front.sift.moving();
                s.go(1);
                s.whole_as_drawn(&format!("{key:?}"));
                if goes && s.made.1 {
                    (most, all, frames) = (most.max(s.made.0), all + s.made.0, frames + 1);
                }
            }
        }
        println!("clock: {front}: at the most {:.2}, in the middle {:.2} of what is seen, in {frames} pictures", most as f32 / seen as f32, all as f32 / frames as f32 / seen as f32);
        assert!(frames > 60 && most < seen * 5 / 2, "{front}: {:.2}", most as f32 / seen as f32);
    }
}

fn copy(cv: &Canvas) -> Canvas {
    let mut out = Canvas::new(violet::W, violet::H);
    out.copy_rows(cv, 0, violet::H as i32);
    out
}

/// (The owner, 28 December: "another idea would be: bottom large Time Machine button and next to it a categories button … and then when you click back or select it goes back"; and after version 26.5: "it lifts but off balance … I don't want this to be
/// black but more grey, and the active pill can be white"; and after 27: "I want to stay in the categories until I either click on the X or somewhere else".) The card of the kinds grows out of the round key, level, and nothing else on the glass moves
/// for that. A kind that is chosen comes from the side, and the card stays. It is a key again by the way back, by a touch beside it, thrown down, and by a finger from the glass's side.
#[test]
fn the_card_of_the_kinds_grows_out_of_its_key() {
    let _look = fp::look::hold_worn();
    let mut s = Stage::new(false);
    let all: Vec<&str> = s.app.front.kinds.iter().map(|k| k.name()).collect();
    assert_eq!(all, ["All", "Looks", "Animations", "Gestures"], "only those that have something in them");
    assert_eq!((s.names().len(), s.word().as_deref()), (ships::items().len(), None));
    // (both keys are black, and both signs white)
    let white = |cv: &Canvas, x: std::ops::Range<i32>| (1484..1540).flat_map(|y| x.clone().map(move |x| (x, y))).filter(|(x, y)| cv.get(*x, *y) & 0xFF > 0xE0).count();
    let first = copy(&s.cv);
    assert_eq!([first.get(60, 1512), first.get(600, 1512)].map(|c| c & 0xFF_FFFF), [0, 0]);
    assert!(white(&first, 600..664) > 420, "a sign one sees: {}", white(&first, 600..664));
    for way in 0..6 {
        if way == 5 {
            // (the finger that came down on the key goes on to one, and lets go)
            s.touch(TOUCH_DOWN, KEY, FOOT);
            s.go(12);
            (1..=10).for_each(|k| { s.touch(TOUCH_MOVE, KEY, FOOT - 10.0 * k as f32); s.go(1) });
            s.go(30);
            assert_eq!((s.app.front.aim, s.app.front.white.near()), (Some(Some(2)), 2));
            let (at, seen) = (s.app.front.white.at(), s.app.foot(true).white);
            assert!((at - (FOOT - 100.0)).abs() < 0.1 && seen.pressed > 0.98, "it is with the finger, one to one: {at} {seen:?}");
            s.touch(TOUCH_UP, KEY, FOOT - 100.0);
            s.go(100);
            assert_eq!(s.state(), (true, false, Kind::Of(1), false), "and the card stays");
            s.tap(KEY, FOOT);
            s.go(60);
            assert_eq!(s.state(), (false, false, Kind::Of(1), false));
            continue;
        }
        assert_eq!(s.tap(KEY, FOOT), None);
        let (mut high, mut turns, mut last) = (724.0f32, 0, 724.0);
        for k in 0..60 {
            s.go(1);
            let [x, y, w, h] = s.app.foot(true).body().at;
            // (past its place by a hair once, and back)
            turns += usize::from((y > last) != (turns % 2 == 1) && (y - last).abs() > 0.05 && (y - 508.0).abs() > 0.5);
            assert!(turns <= 1 && y > 501.0 && (turns == 0 || y <= 508.5), "{k}: evenly, and once: {last} {y}");
            assert!((x + w, y + h) == (348.0, 788.0) || (x + w - 348.0).abs() + (y + h - 788.0).abs() < 1e-3, "its right and its lower edge stand still");
            (high, last) = (high.min(y), y);
            assert!(s.same(&first, 0..fp::px(high) - 1), "the page stays where it is");
            s.whole_as_drawn(&format!("up {k}"));
        }
        assert_eq!((last, s.state()), (788.0 - 280.0, (true, false, Kind::All, false)));
        match way {
            0 => drop(s.tap(KEY, FOOT)),
            1 => s.drag((180.0, s.row(0)), (184.0, s.row(3)), 6),
            2 => assert_eq!(s.tap(100.0, 300.0), None, "a touch on a phone beside it closes it, and does nothing else"),
            3 => s.drag((8.0, 300.0), (120.0, 306.0), 8),
            _ => {
                s.tap(120.0, s.row(1));
                s.go(100);
                assert_eq!((s.state(), s.app.foot(false).body().at[3]), ((true, false, Kind::Of(0), false), 280.0), "chosen, and the card stays");
                s.whole_as_drawn("chosen");
                s.tap(KEY, FOOT);
            }
        }
        for k in 0..100 {
            s.go(1);
            if !s.beside {
                s.whole_as_drawn(&format!("down {k}"));
            }
        }
        assert_eq!(s.state(), (false, false, if way == 4 { Kind::Of(0) } else { Kind::All }, false), "{way}");
        s.app.list().set(0.0);
        s.app.fit(&s.f);
        s.typed = true;
        s.go(2);
        s.cv = s.whole();
        assert!(way == 4 || s.same(&first, 0..1600), "{way}: all of it as it was");
    }
    // only those are there, and the round key has its sign
    assert_eq!((s.word().as_deref(), s.names()), (None, ships::items().into_iter().filter(|i| i.category == "Animations").map(|i| i.name).collect::<Vec<_>>()));
    assert!((600..664).any(|x| (1484..1540).any(|y| (first.get(x, y) & 0xFF).abs_diff(s.cv.get(x, y) & 0xFF) > 0xC0)));
    // Time Machine is where it was
    assert_eq!(s.tap(120.0, FOOT), Some(Ask::Open(Scr::Time)));
}

/// Wherever it is on its way it can be turned round, and it goes on from there with the speed it has: from one picture to the next no edge goes further than it ever does, and its pace has no corner.
#[test]
fn the_card_can_be_turned_round_anywhere() {
    let _look = fp::look::hold_worn();
    let mut s = Stage::new(false);
    let first = copy(&s.cv);
    let of = |s: &Stage| { let c = s.app.foot(false).body(); [c.at[2], c.at[3]] };
    for n in [1usize, 2, 3, 4, 6, 9, 13, 20] {
        let (mut was, mut pace) = (of(&s), [0.0; 2]);
        for (k, hit) in [Hit::Kinds, Hit::Fold, Hit::Kinds, Hit::Search, Hit::Clear, Hit::Kinds, Hit::Fold].into_iter().enumerate() {
            s.app.act(&s.f, hit);
            for _ in 0..if k == 6 { 110 } else { n } {
                s.go(1);
                let now = of(&s);
                let goes = [now[0] - was[0], now[1] - was[1]];
                assert!((0..2).all(|i| goes[i].abs() < 54.0 && (goes[i] - pace[i]).abs() < 24.0), "{n} {hit:?}: {was:?} {now:?} after {pace:?}");
                (was, pace) = (now, goes);
            }
        }
        assert!(s.state() == (false, false, Kind::All, false) && s.same(&first, 0..1600), "{n}");
    }
    // the finger on the rows is taken away (another application comes): the card stands there, and none is chosen
    s.touch(TOUCH_DOWN, KEY, FOOT);
    s.go(10);
    s.touch(TOUCH_MOVE, KEY, FOOT - 100.0);
    s.go(10);
    s.app.cancel_touch();
    s.go(80);
    assert_eq!((s.state(), s.app.front.white.near()), ((true, false, Kind::All, false), 0));
    // off the kinds, over the search or over the card: the one that is chosen stays that, and there the card goes
    for (y, stays) in [(FOOT, true), (440.0, false)] {
        s.tap(KEY, FOOT);
        s.go(60);
        s.touch(TOUCH_DOWN, KEY, FOOT);
        s.go(20);
        for to in [650.0, y] {
            s.touch(TOUCH_MOVE, KEY, to);
            s.go(20);
        }
        assert!(!s.app.front.white.held() && s.app.front.white.near() == 0);
        s.touch(TOUCH_UP, KEY, y);
        s.go(80);
        assert_eq!(s.state(), (stays, false, Kind::All, false), "{y}");
        if stays { s.app.act(&s.f, Hit::Fold); s.go(80); }
    }
}

/// One goes through the kinds with the card open: with each touch the white shape is on its way at once, with one tick, and the page with it; the card stands as it stood, and what is written in it does not move or get larger.
#[test]
fn the_card_stays_for_one_kind_after_the_other() {
    let _look = fp::look::hold_worn();
    let mut s = Stage::new(false);
    s.tap(KEY, FOOT);
    s.go(60);
    let card = s.app.foot(false).body();
    for n in [2usize, 1, 3, 0, 3] {
        let (row, was) = (s.row(n), s.app.front.strip.at());
        s.touch(TOUCH_DOWN, 120.0, row);
        assert_eq!(s.app.front.white.near(), n);
        s.go(3);
        s.touch(TOUCH_UP, 120.0, row);
        s.go(2);
        assert!((s.app.front.strip.at() - was).abs() > 0.01, "{n}: the page is on its way at once");
        for _ in 0..90 {
            s.go(1);
            assert_eq!(s.app.foot(false).body(), card);
        }
        assert_eq!((s.state(), s.app.front.white.at()), ((true, false, s.app.front.kinds[n], false), foot::places(4)[n].0));
        s.whole_as_drawn(&format!("{n}"));
    }
    // the page over it is scrolled; the card stays for that
    s.tap(120.0, s.row(0));
    s.go(90);
    s.drag((200.0, 400.0), (200.0, 200.0), 20);
    s.go(60);
    assert_eq!((s.app.list_ref().offset() > 150.0, s.state()), (true, (true, false, Kind::All, false)));
    // it is pushed to the next, and the white shape goes with it
    s.touch(TOUCH_DOWN, 300.0, 300.0);
    for k in 1..=20 {
        s.touch(TOUCH_MOVE, 300.0 - 10.0 * k as f32, 300.0);
        s.go(1);
    }
    let (at, places) = (s.app.front.strip.at(), foot::places(4));
    assert!(at > 0.4 && (s.app.front.white.at() - places[0].0 - 50.0 * at).abs() < 1.0, "{at} {}", s.app.front.white.at());
    s.touch(TOUCH_UP, 100.0, 300.0);
    s.go(90);
    assert_eq!((s.state(), s.app.front.white.at()), ((true, false, Kind::Of(0), false), places[1].0));
    // a finger that comes slowly down over the kinds chooses the one it is let go on; only one that throws the card down closes it
    s.drag((180.0, s.row(0)), (180.0, s.row(2)), 40);
    s.go(90);
    assert_eq!(s.state(), (true, false, Kind::Of(1), false));
    s.drag((180.0, FOOT - 10.0), (180.0, FOOT + 34.0), 4);
    s.go(90);
    assert_eq!(s.state(), (false, false, Kind::Of(1), false), "from the search too");
}

/// What grows is no more than the phone can do: only the foot of the glass is drawn for it.
#[test]
fn what_grows_is_no_more_than_the_phone_can_do() {
    let _look = fp::look::hold_worn();
    let mut s = Stage::new(false);
    s.tap(KEY, FOOT);
    let mut most = 0;
    for _ in 0..40 {
        s.go(1);
        if s.app.front.foot_moves() {
            assert!(s.made.1);
            most = most.max(s.made.0);
        }
    }
    println!("clock: the card grows: at the most {:.2} of the glass", most as f32 / (violet::W * violet::H) as f32);
    assert!(most > 0 && most < violet::W * violet::H * 5 / 4, "{most}");
}

/// Any kind comes as the page beside this one, whichever it is and wherever this one is scrolled to; and at the end the glass is that page as it stands.
#[test]
fn a_kind_comes_from_the_side_by_the_bar_and_by_a_finger() {
    let _look = fp::look::hold_worn();
    for (front, off) in [("all", 0.0f32), ("all", 60.0), ("all", 900.0), ("all", 9_000.0), ("wall", 900.0), ("parts", 900.0)] {
        let mut s = Stage::wearing(front, false);
        let max = s.app.page(&s.f, Scr::Main).max();
        s.app.list().set(off.min(max));
        s.go(2);
        for (n, x) in [(3usize, None), (1, None), (0, Some(200.0)), (1, Some(-200.0))] {
            match x {
                None => {
                    if !s.app.front.whole {
                        s.tap(KEY, FOOT);
                        s.go(60);
                    }
                    s.tap(120.0, s.row(n));
                }
                Some(dx) => s.drag((180.0 - dx / 2.0, 400.0), (180.0 + dx / 2.0, 404.0), 10),
            }
            let mut beside = 0;
            let mut far = (s.app.front.strip.at() - n as f32).abs();
            for _ in 0..90 {
                s.go(1);
                beside += usize::from(s.beside);
                let now = (s.app.front.strip.at() - n as f32).abs();
                assert!(now <= far + 1e-4, "{off} {n}: never back: {far} {now}");
                far = now;
            }
            assert!(beside > 8, "{off} {n}: {beside}");
            assert_eq!((s.app.front.strip.goal(), s.state().0, s.state().3, s.app.front.white.near()), (n, true, false, n), "the card stays, and says which it is");
            assert!(s.cv.px[..] == s.whole().px[..], "{off} {n}");
        }
    }
}

/// The search opened, one of the looks looked for, and all of it taken back with the cross: the page is what it was, and there are the two keys.
fn searches(s: &mut Stage, hill: &str) {
    let first = copy(&s.cv);
    s.tap(KEY, FOOT);
    s.go(60);
    let risen = copy(&s.cv);
    s.tap(84.0, FOOT);
    assert!(s.app.front.typing() && s.app.scr() == Scr::Main && s.app.stack.is_empty(), "no other page");
    let mut apart = Vec::new();
    for _ in 0..60 {
        s.go(1);
        let (bar, keys) = (s.app.front.top(), s.app.front.find.keyboard.top());
        apart.push(keys - bar);
        // (over the black and its soft edge the page is what it was)
        assert!(s.same(&first, 0..(fp::px(s.app.foot(false).body().at[1]) - 130).max(0)), "the page stays");
    }
    let rests = *apart.last().unwrap();
    assert!(apart.iter().skip(2).all(|a| (a - rests).abs() <= 1.0), "one with the keyboard: {apart:?}");
    "hill".chars().for_each(|c| {
        s.app.typed_key(&s.f, Key::Typed(c));
        s.go(3);
    });
    s.go(80);
    assert_eq!((s.names(), s.state()), (vec![hill.to_string()], (true, true, Kind::All, false)));
    assert!(s.same(&s.whole(), 0..860));
    s.tap(KEY, bar::TOP - violet::keyboard::FOOT_WAY + 32.0);
    s.go(110);
    assert_eq!(s.state(), (false, false, Kind::All, false), "the two keys again");
    assert!(s.same(&first, 0..1600), "and the page as it was");
    // (and the kinds rise as they did before)
    s.tap(KEY, FOOT);
    s.go(60);
    assert!(s.same(&risen, 0..1600), "nothing of what was looked for is left");
    s.tap(KEY, FOOT);
    s.go(80);
}

/// (The owner, 28 December: "I don't like the search bar interaction in the OS store when clicking there".) The bar is the field, up with the keyboard as one with it; the page stays; with a letter what fits goes to its place and the rest
/// goes, and the cross takes all of it back. Its way back too; and it can be turned round anywhere.
#[test]
fn the_search_is_the_bar_and_the_page_stays() {
    let _look = fp::look::hold_worn();
    // (however the looks stand on it: wall.rs)
    for (front, hill) in [("wall", "\u{2713}Hill"), ("parts", "Hill")] {
        searches(&mut Stage::wearing(front, false), hill);
    }
    let mut s = Stage::new(false);
    let first = copy(&s.cv);
    (0..2).for_each(|_| searches(&mut s, "Hill"));
    // in the middle of all of it, again and again: it ends where it was asked to
    for n in [1usize, 2, 3, 5, 9] {
        s.tap(KEY, FOOT);
        s.go(n);
        s.app.act(&s.f, Hit::Search);
        s.go(n);
        s.app.typed_key(&s.f, Key::Typed('s'));
        s.go(n);
        s.app.act(&s.f, Hit::Clear);
        s.go(110);
        assert!(s.state() == (false, false, Kind::All, false) && s.same(&first, 0..1600), "{n}");
    }
    // what was found is looked at: the keyboard goes, the bar stays the field, and a touch on it brings the keyboard back
    s.app.act(&s.f, Hit::Search);
    s.app.typed_key(&s.f, Key::Typed('l'));
    s.go(80);
    s.drag((200.0, 400.0), (200.0, 330.0), 6);
    s.go(90);
    assert!(!s.app.front.typing() && s.app.front.find.open && s.app.front.top() == bar::TOP);
    s.tap(200.0, FOOT);
    s.go(60);
    assert!(s.app.front.typing());
    // (28 December, the owner's phone: "e", and "Nobody has made e yet", though half of them have it in their names) What begins so is the first, and what has it anywhere is there; and with one or two letters nobody is told that there
    // is nothing
    s.app.typed_key(&s.f, Key::Back);
    s.app.typed_key(&s.f, Key::Typed('e'));
    let e = s.names();
    assert!(e.len() > 12, "{e:?}");
    s.app.typed_key(&s.f, Key::Back);
    s.app.typed_key(&s.f, Key::Typed('h'));
    assert_eq!(s.names()[..2], ["Her own light", "Hill"], "what begins so, the newer one before");
    s.app.typed_key(&s.f, Key::Back);
    "xq".chars().for_each(|c| s.app.typed_key(&s.f, Key::Typed(c)));
    assert_eq!(s.names().len(), s.app.of_kind(Kind::All).len(), "what stood there stays");
    (0..2).for_each(|_| s.app.typed_key(&s.f, Key::Back));
    s.app.typed_key(&s.f, Key::Typed('l'));
    // nobody has made that: Violet can
    "zz".chars().for_each(|c| s.app.typed_key(&s.f, Key::Typed(c)));
    s.go(60);
    assert_eq!((s.names().len(), s.app.act(&s.f, Hit::Make)), (0, Some(Ask::Make("lzz".into()))));
}

/// While nobody touches it nothing of it is drawn. And where nothing is to move, all of it is there at once.
#[test]
fn it_rests_and_without_movement_it_is_there_at_once() {
    let _look = fp::look::hold_worn();
    let mut s = Stage::new(false);
    s.go(4);
    assert!((0..20).all(|_| {
        s.t += Duration::from_micros(16_667);
        !s.app.goes_on(&s.f, s.t)
    }));
    let mut s = Stage::new(true);
    s.tap(KEY, FOOT);
    s.go(2);
    assert_eq!((s.state(), s.app.foot(false).body().at[1]), ((true, false, Kind::All, false), 508.0));
    s.tap(120.0, s.row(1));
    s.go(2);
    assert_eq!((s.state(), s.beside, s.app.foot(false).body().at[1]), ((true, false, Kind::Of(0), false), false, 508.0));
    s.tap(KEY, FOOT);
    s.go(2);
    assert_eq!((s.state(), s.app.foot(false).body().at[1]), ((false, false, Kind::Of(0), false), 724.0));
}

trait Also: Sized {
    fn also(mut self, does: impl FnOnce(&mut Self)) -> Self {
        does(&mut self);
        self
    }
}
impl Also for Page {}

const FOOT: f32 = 756.0;
const KEY: f32 = 316.0;

/// What each part of a picture takes while the field opens and a first letter is typed: CLOCK=1 … -- what_a_picture --nocapture
#[test]
fn what_a_picture_takes() {
    if std::env::var_os("CLOCK").is_none() {
        return;
    }
    let _look = fp::look::hold_worn();
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
    {
        let s = Stage::new(false);
        let many = |what: &str, does: &dyn Fn()| {
            let t = Instant::now();
            (0..200).for_each(|_| does());
            println!("0 {what}: {:.4} ms", ms(t) / 200.0);
        };
        let all = s.app.of_kind(Kind::All);
        many("which", &|| drop(s.app.of_kind(Kind::All)));
        many("the wall on a page", &|| s.app.hangs(&mut App::goes(false), &s.f, &[s.app.wall_of(all.clone())], 0.0));
        many("the page", &|| drop(s.app.page(&s.f, Scr::Main)));
        many("names", &|| all.iter().for_each(|i| drop(p::short(&s.f, &i.name, 160.0))));
        many("on", &|| all.iter().for_each(|i| drop(std::hint::black_box(s.app.on(i)))));
        many("number", &|| all.iter().for_each(|i| drop(std::hint::black_box(s.app.number(i)))));
        // (and one picture, from its file to the phone)
        let raw = crate::ships::raw("own.control/hill.png");
        let few = |what: &str, does: &dyn Fn()| {
            let best = (0..12).map(|_| { let t = Instant::now(); does(); ms(t) }).fold(f64::MAX, f64::min);
            println!("0 {what}: {best:.3} ms");
        };
        let px = violet::shop::pics::png(raw).unwrap();
        few("a picture is read", &|| drop(violet::shop::pics::png(raw)));
        few("and made ready", &|| drop(violet::shop::pics::Picture::ready(px.clone())));
        few("a copy of it", &|| drop(px.clone()));
        // (and each thing that is drawn)
        let mut s = s;
        s.tap(KEY, FOOT);
        s.go(60);
        s.app.act(&s.f, Hit::Search);
        s.go(60);
        let cv = std::cell::RefCell::new(Canvas::new(violet::W, violet::H));
        let (app, f, fonts) = (&s.app, &s.f, &s.fonts);
        let page = parted(app.first_page(f)).0;
        let one = page.put.iter().position(|q| matches!(q.el, El::Phone { .. })).unwrap();
        let only = |n: usize| Page { put: vec![], ..Page::new(800.0, false) }.also(|p| p.put.extend(parted(app.first_page(f)).0.put.into_iter().skip(one).take(n)));
        many("ground", &|| st::page(&mut cv.borrow_mut()));
        many("a phone and its names", &|| app.with_pen(f, true, |pen| pen.over(&mut cv.borrow_mut(), &only(1), 0.0)));
        many("four", &|| app.with_pen(f, true, |pen| pen.over(&mut cv.borrow_mut(), &only(4), 0.0)));
        many("no phone at all", &|| app.with_pen(f, true, |pen| pen.over(&mut cv.borrow_mut(), &only(0), 0.0)));
        many("one gone pale", &|| p::pale(&mut cv.borrow_mut(), st::rect(6.0, 110.0, 174.0, 406.0), 0.0, 0.4));
        many("one thin", &|| turn::thin(&mut cv.borrow_mut(), st::rect(6.0, 110.0, 174.0, 406.0), 0.4, |_| {}));
        many("edges", &|| app.edge(80.0).over(&mut cv.borrow_mut()));
        many("foot with keyboard", &|| app.draw_foot(&mut cv.borrow_mut(), f, fonts, true));
        many("keyboard", &|| app.front.find.keyboard.draw_grey(&mut cv.borrow_mut(), fonts));
        many("all of it", &|| app.draw(&mut cv.borrow_mut(), f, fonts));
    }
    for round in 0..2 {
        let mut s = Stage::new(false);
        s.tap(KEY, FOOT);
        s.go(60);
        for i in 0..60usize {
            let mut said = String::new();
            let t = Instant::now();
            match i {
                2 => drop(s.app.act(&s.f, Hit::Search)),
                30 => s.app.typed_key(&s.f, Key::Typed('e')),
                _ => {}
            }
            said += &format!("act {:6.2} ", ms(t));
            s.t += Duration::from_micros(16_667);
            violet::frame::stands_at(Some(s.t));
            let t = Instant::now();
            s.app.goes_on(&s.f, s.t);
            said += &format!("step {:6.2} ", ms(t));
            let t = Instant::now();
            let page = s.app.page(&s.f, Scr::Main);
            said += &format!("page {:6.2} ", ms(t));
            let seen: Vec<u16> = page.put.iter().filter_map(|q| if let Some(Hit::Item(n)) = q.hit { Some(n) } else { None }).take(4).collect();
            let t = Instant::now();
            let _ = s.app.wanted(&seen);
            said += &format!("wanted {:6.2} ", ms(t));
            let t = Instant::now();
            let _ = s.app.soon();
            said += &format!("soon {:6.2} ", ms(t));
            let t = Instant::now();
            let _ = s.app.rooms(&s.f);
            said += &format!("rooms {:6.2} ", ms(t));
            let t = Instant::now();
            if let Some([y0, y1]) = s.app.front.part().filter(|_| i != 30) {
                s.cv.set_clip(Rect::new(0, y0, violet::W as i32, y1));
            }
            s.app.draw(&mut s.cv, &s.f, &s.fonts);
            s.cv.reset_clip();
            said += &format!("draw {:6.2}", ms(t));
            if round == 1 || i < 4 || (29..34).contains(&i) {
                println!("{round} {i:2} {said}");
            }
        }
    }
}

/// For the eye: OSSTORE_FEET=DIR writes the foot of the first page in every icon set, by day and in the dark: at rest, with a kind chosen, risen, halfway, and as the search.
#[test]
fn how_the_foot_looks() {
    let Ok(dir) = std::env::var("OSSTORE_FEET") else { return };
    let _look = fp::look::hold_worn();
    let dir = std::path::Path::new(&dir);
    for dark in [false, true] {
        for set in ["rough", "loop", "crayon", "pebble", "thread", "letter"] {
            let mut s = Stage::new(false);
            fp::look::wear(fp::look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("iconTheme", set)]));
            fp::look::exchange(dark);
            s.go(1);
            let shot = |s: &Stage, what: &str| crate::shot(&s.whole(), dir, &format!("{}-{set}-{what}", if dark { "dark" } else { "day" }));
            shot(&s, "a");
            s.tap(KEY, FOOT);
            s.go(12);
            shot(&s, "b");
            s.go(60);
            shot(&s, "c");
            s.tap(120.0, s.row(2));
            s.go(120);
            shot(&s, "d");
            s.app.act(&s.f, Hit::Search);
            s.app.typed_key(&s.f, Key::Typed('h'));
            s.go(80);
            shot(&s, "e");
        }
    }
    fp::look::exchange(false);
}

/// For the eye, and for 956 of the canvas: OSSTORE_FILMS=DIR.
#[test]
fn film_of_the_first_page() {
    let Ok(dir) = std::env::var("OSSTORE_FILMS") else { return };
    let _look = fp::look::hold_worn();
    let mut s = Stage::new(false);
    s.film = Some((dir, "front".into(), 0));
    s.go(24);
    s.drag((200.0, 620.0), (192.0, 300.0), 20);
    s.go(44);
    s.drag((200.0, 300.0), (204.0, 640.0), 16);
    s.go(56);
    s.tap(KEY, FOOT);
    s.go(56);
    s.tap(120.0, s.row(1));
    s.go(84);
    s.touch(TOUCH_DOWN, KEY, FOOT);
    s.go(26);
    (1..=22).for_each(|k| { s.touch(TOUCH_MOVE, KEY - 0.2 * k as f32, FOOT - 5.0 * k as f32); s.go(1) });
    s.go(14);
    s.touch(TOUCH_UP, KEY, FOOT - 110.0);
    s.go(84);
    s.drag((90.0, 420.0), (300.0, 424.0), 14);
    s.go(70);
    s.tap(KEY, FOOT);
    s.go(46);
    s.tap(120.0, FOOT);
    s.go(50);
    for c in "vio".chars() {
        s.app.typed_key(&s.f, Key::Typed(c));
        s.go(12);
    }
    s.go(50);
    s.tap(KEY, bar::TOP - violet::keyboard::FOOT_WAY + 32.0);
    s.go(70);
    s.tap(KEY, FOOT);
    s.go(50);
    s.tap(120.0, s.row(0));
    s.go(80);
}

/// For the eye, every picture of what the card does, by day and in the dark: OSSTORE_CARD=DIR. It comes, goes, is turned round half way, takes three choices, and goes out of the search.
#[test]
fn film_of_the_card() {
    let Ok(dir) = std::env::var("OSSTORE_CARD") else { return };
    let _look = fp::look::hold_worn();
    for dark in [false, true] {
        let mut s = Stage::new(false);
        fp::look::exchange(dark);
        // (nobody's name)
        s.app.index.items.iter_mut().for_each(|i| i.by = "violet".into());
        s.app.front.spoilt();
        s.go(2);
        let to = |s: &mut Stage, what: &str| s.film = Some((dir.clone(), format!("{}-{what}", if dark { "dark" } else { "day" }), 0));
        to(&mut s, "comes");
        s.app.act(&s.f, Hit::Kinds);
        s.go(34);
        to(&mut s, "goes");
        s.app.act(&s.f, Hit::Fold);
        s.go(34);
        to(&mut s, "turns");
        s.app.act(&s.f, Hit::Kinds);
        s.go(7);
        s.app.act(&s.f, Hit::Fold);
        s.go(5);
        s.app.act(&s.f, Hit::Kinds);
        s.go(30);
        to(&mut s, "takes");
        for n in [2, 1, 3] {
            let row = s.row(n);
            s.tap(120.0, row);
            s.go(26);
        }
        to(&mut s, "leaves");
        s.app.act(&s.f, Hit::Fold);
        s.go(34);
        s.app.act(&s.f, Hit::Kinds);
        s.go(60);
        to(&mut s, "opens");
        s.app.act(&s.f, Hit::Search);
        s.go(40);
        to(&mut s, "clears");
        s.app.act(&s.f, Hit::Clear);
        s.go(40);
        // (one after the other, for 1046 of the canvas)
        s.app.act(&s.f, Hit::Kinds);
        s.go(60);
        s.tap(120.0, s.row(0));
        s.go(60);
        s.tap(KEY, FOOT);
        s.go(60);
        to(&mut s, "canvas");
        s.go(20);
        s.tap(KEY, FOOT);
        s.go(58);
        for n in [2, 1] {
            let row = s.row(n);
            s.tap(120.0, row);
            s.go(52);
        }
        s.touch(TOUCH_DOWN, 180.0, s.row(1));
        s.go(6);
        for k in 1..=40 {
            let t = k as f32 / 40.0;
            s.touch(TOUCH_MOVE, 180.0, s.row(1) + 100.0 * t * t * (3.0 - 2.0 * t));
            s.go(1);
        }
        s.go(6);
        s.touch(TOUCH_UP, 180.0, s.row(3));
        s.go(52);
        s.tap(120.0, s.row(0));
        s.go(56);
        s.tap(KEY, FOOT);
        s.go(50);
    }
    fp::look::exchange(false);
}

/// What each picture takes while the card comes and goes, and how much of that is the card: CLOCK=1 … how_long_the_card_takes --nocapture
#[test]
fn how_long_the_card_takes() {
    if std::env::var_os("CLOCK").is_none() {
        return;
    }
    let _look = fp::look::hold_worn();
    let mut s = Stage::new(false);
    for hit in [Hit::Kinds, Hit::Fold] {
        s.app.act(&s.f, hit);
        for n in 0..24 {
            s.t += Duration::from_micros(16_667);
            violet::frame::stands_at(Some(s.t));
            s.app.goes_on(&s.f, s.t);
            if let Some([y0, y1]) = s.app.front.part() {
                s.cv.set_clip(Rect::new(0, y0, violet::W as i32, y1));
            }
            let best = |does: &mut dyn FnMut()| (0..7).map(|_| { let t = Instant::now(); does(); t.elapsed().as_secs_f64() * 1000.0 }).fold(f64::MAX, f64::min);
            let first = { let t = Instant::now(); s.app.draw_foot(&mut s.cv, &s.f, &s.fonts, true); t.elapsed().as_secs_f64() * 1000.0 };
            let foot = best(&mut || s.app.draw_foot(&mut s.cv, &s.f, &s.fonts, true));
            let all = best(&mut || s.app.draw(&mut s.cv, &s.f, &s.fonts));
            s.cv.reset_clip();
            println!("clock: {hit:?} {n:2}: all {all:.2} ms, the foot {foot:.2} (at first {first:.2})");
        }
    }
}
