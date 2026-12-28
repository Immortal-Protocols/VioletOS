//! How one page of the store follows another: from the right, and back there by its key or with a finger that swipes it, from anywhere on it
//! (violet's shop/pages.rs, the same in every application of Violet's). What takes a finger sideways itself keeps it: the pictures of a change where
//! there are several, the line between the phone as it is and with a change, a field that is written into, the keyboard. A question keeps every
//! finger. Time Machine comes through the black and goes back through it by its key (time/view.rs); under a finger it slides like every other.
use crate::app::{App, Hit, Scr};
use std::time::Instant;
use violet::{
    device::{TOUCH_DOWN, TOUCH_MOVE},
    faceplate::{self as fp, Typography, SCALE},
    keyboard,
    shop::pages::{Pages, Swipe},
    Canvas, Fonts,
};

/// All that says how the page under the one in front looks: which it is, how far down, as of when, in which light.
type Under = (usize, i32, u32, bool);

pub struct Turns {
    pub pages: Pages<Under>,
    /// How often something on the pages became another: a picture of one is as of then.
    pub asof: u32,
    /// How far down the page that will be there in the end is on its picture; and where the one on its way was shown last.
    off: f32,
    shown: Option<f32>,
}

/// What a finger does.
#[derive(Clone, Copy)]
pub struct Touched {
    pub kind: u16,
    pub x: f32,
    pub y: f32,
    pub t_us: u64,
}

impl Turns {
    pub fn begin() -> Turns {
        Turns { pages: Pages::begin(), asof: 0, off: 0.0, shown: None }
    }

    /// Whether a finger that comes down at (x, y) may swipe the page back.
    fn may(app: &App, f: &Typography, x: f32, y: f32) -> bool {
        !app.stack.is_empty() && (app.scr() != Scr::Time || app.time.is_in()) && !app.asks() && (x < fp::back::edge() || !takes_sideways(app, f, x, y))
    }

    /// The page in front has been opened just now; `glass` shows the one it opened from.
    pub fn opens(&mut self, app: &App, f: &Typography, fonts: &Fonts, glass: &Canvas, now: Instant) {
        self.pages.opens(glass, now, |c| app.draw(c, f, fonts));
        (self.off, self.shown) = (app.list_ref().shown(), None);
    }
    /// The page in front is about to go off the one under it.
    pub fn takes(&mut self, app: &mut App, f: &Typography, fonts: &Fonts, glass: &Canvas, now: Instant) {
        let pressed = app.rooms(f);
        app.rests();
        let Some((scr, off)) = app.below() else { return };
        app.stands(scr);
        (self.off, self.shown) = (app.list_ref().shown(), None);
        let app = &*app;
        let rest = |c: &mut Canvas| {
            for part in pressed.unwrap_or_else(|| vec![c.bounds()]) {
                c.set_clip(part);
                app.draw_at_rest(c, f, fonts);
            }
        };
        self.pages.takes(Some(glass), rest, self.what(app, off), |c| app.draw_under(c, f, fonts), now);
    }
    /// It goes, and is none any more; `speed`: the finger's.
    pub fn leaves(&mut self, app: &mut App, f: &Typography, speed: f32, now: Instant) {
        crate::put_away(app);
        if app.stack.pop().is_some_and(|o| o.scr == Scr::Time) {
            app.time.start(0);
        }
        app.stands(app.scr());
        app.fit(f);
        self.off = app.list_ref().shown();
        self.pages.leaves(speed, now);
    }
    /// The first page stands another way, or is kept so: whoever is on the page that did it is led there (wall.rs).
    pub fn shows_the_front(&mut self, app: &mut App, f: &Typography, fonts: &Fonts, glass: &Canvas, now: Instant) {
        if app.shows_the_front() {
            self.takes(app, f, fonts, glass, now);
            self.leaves(app, f, 0.0, now);
        }
    }
    fn what(&self, app: &App, off: f32) -> Under {
        (app.stack.len(), fp::px(off), self.asof, fp::look::exchanged())
    }

    /// Time Machine is opened out of what is on the `glass`.
    pub fn enters(&mut self, glass: &Canvas) {
        self.pages.from_glass(glass);
    }
    /// The page Time Machine was opened from is wanted, all of it, before another frame: it was drawn ahead, mostly.
    pub fn under(&mut self, app: &mut App, f: &Typography, fonts: &Fonts) {
        let Some((scr, off)) = app.below() else { return };
        app.stands(scr);
        let (what, app) = (self.what(app, off), &*app);
        self.pages.whole(what, |c| app.draw_under(c, f, fonts));
    }

    /// While nothing moves: a part of the page under the one in front. True: there may be more of it.
    pub fn ahead(&mut self, app: &mut App, f: &Typography, fonts: &Fonts) -> bool {
        let Some((scr, off)) = app.below().filter(|_| !app.asks()) else { return false };
        let what = self.what(app, off);
        if self.pages.has(&what) {
            return false;
        }
        app.stands(scr);
        let app = &*app;
        self.pages.ahead(what, |c| app.draw_under(c, f, fonts))
    }

    /// True: it was a swipe, or nobody's, and the page has nothing to do with it. (`glass`: what is seen now.)
    pub fn touched(&mut self, app: &mut App, f: &Typography, fonts: &Fonts, glass: &Canvas, Touched { kind, x, y, t_us }: Touched, now: Instant) -> bool {
        match kind {
            TOUCH_DOWN => self.pages.down(x, y, t_us, Turns::may(app, f, x, y)),
            TOUCH_MOVE => match self.pages.moved(x, y, t_us) {
                Swipe::Not => false,
                Swipe::Begins(at) => {
                    self.takes(app, f, fonts, glass, now);
                    self.pages.hold(at);
                    true
                }
                Swipe::Goes => true,
            },
            _ => {
                let Some((leaves, speed)) = self.pages.up(x, y, t_us) else { return false };
                if leaves {
                    self.leaves(app, f, speed, now);
                } else {
                    self.pages.stays(speed, now);
                }
                true
            }
        }
    }

    /// A page is on its way: its frame, on `c`. False: it is as it was (a finger that has it rests).
    pub fn frame(&mut self, app: &App, f: &Typography, fonts: &Fonts, c: &mut Canvas, now: Instant) -> bool {
        self.pages.step(now);
        // (a finger scrolls the page already that will be there in the end)
        let off = app.list_ref().shown();
        if fp::px(off) != fp::px(self.off) {
            app.draw(self.pages.last(), f, fonts);
            (self.off, self.shown) = (off, None);
        }
        let at = self.pages.at();
        if self.shown.replace(at) == Some(at) && self.pages.on_its_way() {
            return false;
        }
        self.pages.draw(c);
        true
    }
}

fn takes_sideways(app: &App, f: &Typography, x: f32, y: f32) -> bool {
    let on_keys = y * SCALE >= keyboard::TOP as f32;
    // (what is taken of the words, and what stands over them)
    if app.written().is_some_and(|(field, text, _)| field.over(text, x, y)) {
        return true;
    }
    match app.scr() {
        Scr::Edit if app.edit.typing() && on_keys => true,
        Scr::Item(_) if app.on_seam(f, x, y) => true,
        scr => match app.hit(f, x, y) {
            Some((Hit::Full, _)) => app.all_pictures().len() > 1,
            Some((Hit::Field(n), _)) => scr == Scr::Edit && app.edit.on == Some(n),
            _ => false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::Ask;
    use crate::data::{Index, Installed, Item, Ref};
    use crate::time::Moment;
    use std::time::Duration;
    use violet::{device::TOUCH_UP, faceplate::back::along};

    /// The store with many changes in it, one of which has three pictures, as the loop runs it.
    struct Phone {
        app: App,
        turns: Turns,
        f: Typography,
        fonts: Fonts,
        glass: Canvas,
        now: Instant,
        t: u64,
    }
    impl Phone {
        fn new(open: &[Scr]) -> Phone {
            let f = Typography::load();
            let mut app = App::new(Index { github: true, ..Index::default() }, Installed::default());
            (app.still, app.loading, app.paired) = (true, false, true);
            app.index.items = (0..24)
                .map(|n| Item { repo: format!("ann/one-{n}"), name: format!("One {n}"), line: "A change".into(), text: "What it does. ".repeat(40), category: "Looks".into(), picture: "https://x/phone.png".into(), more: if n == 1 { 2 } else { 0 }, by: "ann".into(), checked: true, ..Item::default() })
                .collect();
            app.people = vec![crate::board::Person { name: "ann".into(), points: 9 }];
            app.time.fill((0..9).map(|n| Moment { at: 90_000_000 - 3600 * n as i64, list: vec![(Ref { repo: format!("ann/one-{n}"), commit: "c".into() }, format!("{n}"), "dots".into())] }).collect());
            for scr in open {
                app.open(&f, *scr);
            }
            let mut p = Phone { app, turns: Turns::begin(), f, fonts: Fonts::load(), glass: Canvas::new(violet::W, violet::H), now: violet::frame::time(), t: 1_000_000 };
            p.app.fit(&p.f);
            p.frame();
            p
        }
        fn frame(&mut self) {
            self.now += Duration::from_micros(16_667);
            self.t += 16_667;
            self.app.flow(self.now);
            if self.turns.pages.on_its_way() {
                self.turns.frame(&self.app, &self.f, &self.fonts, &mut self.glass, self.now);
            }
            if !self.turns.pages.on_its_way() {
                self.app.draw(&mut self.glass, &self.f, &self.fonts);
            }
        }
        fn touch(&mut self, kind: u16, x: f32, y: f32) -> Option<Ask> {
            let e = Touched { kind, x, y, t_us: self.t };
            if self.turns.touched(&mut self.app, &self.f, &self.fonts, &self.glass, e, self.now) { None } else { self.app.touch(&self.f, kind, x, y, self.t) }
        }
        /// From (x, y) by (dx, dy) in twelve frames; it stays there.
        fn goes(&mut self, x: f32, y: f32, dx: f32, dy: f32) {
            self.touch(TOUCH_DOWN, x, y);
            for k in 1..=12 {
                self.frame();
                self.touch(TOUCH_MOVE, x + dx * k as f32 / 12.0, y + dy * k as f32 / 12.0);
            }
        }
        /// Nothing moves: in how many turns the page under this one is drawn.
        fn rests(&mut self) -> usize {
            (0..40).take_while(|_| self.turns.ahead(&mut self.app, &self.f, &self.fonts)).count()
        }
        fn whole(&self, under: bool) -> Canvas {
            let mut c = Canvas::new(violet::W, violet::H);
            if under { self.app.draw_under(&mut c, &self.f, &self.fonts) } else { self.app.draw(&mut c, &self.f, &self.fonts) }
            c
        }
        fn at(&self) -> f32 {
            self.turns.pages.at() / SCALE
        }
    }

    /// From anywhere on it, one to one, over the page it lies on, which was drawn before anybody touched it. (OSSTORE_SWIPES=DIR: as pictures.)
    #[test]
    fn a_page_is_swiped_back_from_anywhere() {
        let _look = fp::look::hold_worn();
        for (open, x, y) in [(vec![Scr::Item(0)], 180.0, 700.0), (vec![Scr::Person(0), Scr::Item(0)], 90.0, 660.0), (vec![Scr::Person(0)], 200.0, 400.0), (vec![Scr::Item(0), Scr::Full], 180.0, 300.0), (vec![Scr::Item(0)], 6.0, 300.0)] {
            let mut p = Phone::new(&open);
            let n = p.app.stack.len();
            assert_eq!(p.rests(), 8, "{open:?}: in eight parts");
            let under = p.whole(true);
            assert!(p.turns.pages.under.px[..] == under.px[..], "{open:?}: which are the page");
            p.goes(x, y, 130.0, 8.0);
            p.frame();
            if let Ok(dir) = std::env::var("OSSTORE_SWIPES") {
                let mut out = format!("P6 {} {} 255\n", violet::W, violet::H).into_bytes();
                out.extend(p.glass.px.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8]));
                std::fs::write(format!("{dir}/swipe-{n}-{x}-{y}.ppm"), out).unwrap();
            }
            assert!((p.at() - along(130.0)).abs() < 0.51 && p.turns.pages.under.px[..] == under.px[..], "{open:?}: {}", p.at());
            let whole = p.app.stack.len();
            assert!(p.touch(TOUCH_UP, x + 130.0, y + 8.0).is_none() && whole == n && p.app.stack.len() == n - 1);
            // every frame until it is gone, and the one in which it is, as the loop shows them: it goes on to the right, and is never back
            let (mut frames, mut was, top) = (0, p.at(), p.turns.pages.top.px.to_vec());
            while p.turns.pages.on_its_way() {
                (p.now, frames) = (p.now + Duration::from_micros(16_667), frames + 1);
                p.turns.frame(&p.app, &p.f, &p.fonts, &mut p.glass, p.now);
                if p.turns.pages.on_its_way() {
                    assert!(p.at() >= was, "{open:?}: {was} to {}", p.at());
                    was = p.at();
                }
                assert!(p.glass.px[..] != top[..], "{open:?}: it is back in frame {frames}");
            }
            assert!(p.glass.px[..] == p.whole(false).px[..], "{open:?}: the page that is in front");
            assert!((4..=18).contains(&frames), "{open:?}: {frames} frames");
        }
    }

    #[test]
    fn what_scrolls_scrolls_and_what_is_touched_is_touched() {
        let _look = fp::look::hold_worn();
        let mut p = Phone::new(&[Scr::Person(0)]);
        p.rests();
        p.turns.pages.top.px.fill(0xFF12_3456);
        let far = p.app.page(&p.f, Scr::Person(0)).max().min(200.0);
        assert!(far > 40.0, "{far}");
        p.goes(180.0, 500.0, 12.0, -far);
        assert!(!p.turns.pages.on_its_way() && (p.app.list_ref().offset() - far).abs() < 12.0, "{} of {far}", p.app.list_ref().offset());
        p.touch(TOUCH_UP, 192.0, 500.0 - far);
        p.app.list().set(0.0);
        p.frame();
        // a tap whose finger rolls a little
        let page = p.app.page(&p.f, Scr::Person(0));
        let q = page.put.iter().find(|q| matches!(q.hit, Some(Hit::Item(_)))).unwrap();
        let (x, y) = (q.x + q.w / 2.0, q.y + q.h / 2.0);
        p.touch(TOUCH_DOWN, x, y);
        for (dx, dy) in [(4.0, 1.0), (8.0, 2.0), (9.0, 2.0)] {
            p.frame();
            p.touch(TOUCH_MOVE, x + dx, y + dy);
        }
        assert!(matches!(p.touch(TOUCH_UP, x + 9.0, y + 2.0), Some(Ask::Open(Scr::Item(_)))));
        assert!(p.turns.pages.top.px.iter().all(|c| *c == 0xFF12_3456), "for neither anything was drawn that a swipe would need");
        assert!(p.app.stack.len() == 1, "and the first page of the store has none to go back to");
        p.app.stack.clear();
        p.goes(180.0, 500.0, 130.0, 6.0);
        assert!(!p.turns.pages.on_its_way());
    }

    /// The pictures of a change: a finger that goes across those is theirs, but for one from the glass's edge.
    #[test]
    fn what_takes_a_finger_sideways_keeps_it() {
        let _look = fp::look::hold_worn();
        for (scr, x, y) in [(Scr::Item(1), 180.0, 300.0)] {
            let mut p = Phone::new(&[scr]);
            p.goes(x, y, 130.0, 4.0);
            assert!(!p.turns.pages.on_its_way(), "{scr:?} at {y}");
            p.touch(TOUCH_UP, x + 130.0, y + 4.0);
            assert_eq!(p.app.scr(), scr);
            let mut p = Phone::new(&[scr]);
            p.goes(5.0, y.min(560.0), 130.0, 4.0);
            p.frame();
            assert!((p.at() - along(130.0)).abs() < 0.51, "{scr:?} from the edge: {}", p.at());
        }
        let mut p = Phone::new(&[Scr::Item(1)]);
        p.app.still = false;
        p.goes(220.0, 300.0, -90.0, 4.0);
        assert!(p.app.turn.value > 0.2, "they turn: {}", p.app.turn.value);
        p.touch(TOUCH_UP, 130.0, 304.0);
        // one picture alone turns nowhere: its page goes
        let mut p = Phone::new(&[Scr::Item(0)]);
        p.goes(180.0, 300.0, 130.0, 4.0);
        assert!(p.turns.pages.on_its_way());
    }

    /// Whoever taps twice on a row means it once, and two swipes one after the other are two pages.
    #[test]
    fn a_page_that_is_not_there_yet_is_not_touched() {
        let _look = fp::look::hold_worn();
        let mut p = Phone::new(&[Scr::Person(0)]);
        p.app.open(&p.f, Scr::Item(0));
        p.turns.opens(&p.app, &p.f, &p.fonts, &p.glass, p.now);
        p.frame();
        p.touch(TOUCH_DOWN, 180.0, 690.0);
        p.frame();
        assert!(p.touch(TOUCH_UP, 180.0, 690.0).is_none());
        (0..40).for_each(|_| p.frame());
        assert!(!p.turns.pages.on_its_way() && p.glass.px[..] == p.whole(false).px[..]);
        p.goes(180.0, 690.0, 130.0, 4.0);
        p.touch(TOUCH_UP, 310.0, 694.0);
        (0..3).for_each(|_| p.frame());
        assert!(p.turns.pages.on_its_way() && p.app.scr() == Scr::Person(0));
        p.goes(180.0, 500.0, 130.0, 4.0);
        p.touch(TOUCH_UP, 310.0, 504.0);
        assert_eq!(p.app.scr(), Scr::Main);
        (0..40).for_each(|_| p.frame());
        assert!(p.glass.px[..] == p.whole(false).px[..]);
    }
}
