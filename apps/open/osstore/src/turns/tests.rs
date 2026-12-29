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

/// (The log of the owner's phone, 28 December: a page that opens was drawn in one turn, and again where it stood.) It is drawn a part a turn, from the touch on or before it sets out; that is dot for dot the page as it opens, and where it
/// stands nothing is drawn for it again. If something is another meanwhile, that is drawn.
#[test]
fn a_page_that_opens_is_there_before_it_sets_out() {
    let _look = fp::look::hold_worn();
    for (open, to) in [(vec![], Scr::Item(2)), (vec![], Scr::Person(0)), (vec![], Scr::Board), (vec![], Scr::Add), (vec![Scr::Item(1)], Scr::Person(0)), (vec![Scr::Item(1)], Scr::Full)] {
        for touched in [true, false] {
            let mut p = Phone::new(&open);
            let (glass, n) = (p.glass.px.to_vec(), p.app.stack.len());
            let mut turns = 0;
            if touched {
                while p.turns.prepares(&mut p.app, &p.f, &p.fonts, to) { turns += 1 }
                assert_eq!((turns, p.app.stack.len(), p.turns.may_set_out()), (BANDS, n, false), "{to:?}: nobody has opened it yet");
            }
            p.turns.asks_for(to);
            let mut more = 1;
            while !p.turns.goes_on(&mut p.app, &p.f, &p.fonts, &p.glass) { more += 1 }
            assert_eq!(more, if touched { 1 } else { BANDS + 1 }, "{to:?}: what was drawn is not drawn again");
            assert!(p.app.stack.len() == n && p.whole(false).px[..] == glass[..], "{to:?}: the page in front is what it was");
            p.app.open(&p.f, to);
            assert!(p.turns.pages.top.px[..] == p.whole(false).px[..] && p.turns.pages.under.px[..] == glass[..], "{to:?}");
            p.turns.sets_out(&p.app, p.now);
            assert!(p.turns.pages.on_its_way() && p.turns.coming().is_none());
            while p.turns.pages.on_its_way() {
                p.now += Duration::from_micros(16_667);
                p.turns.frame(&p.app, &p.f, &p.fonts, &mut p.glass, p.now);
            }
            assert!(p.turns.stands_as_it_came() && p.glass.px[..] == p.whole(false).px[..], "{to:?}: it stands there");
        }
    }
    // a picture came, or the Mac said something, before all of it was there: it begins anew; and one that comes while it is on its way is drawn once it stands
    let mut p = Phone::new(&[]);
    (0..4).for_each(|_| assert!(p.turns.prepares(&mut p.app, &p.f, &p.fonts, Scr::Item(2))));
    p.turns.asof += 1;
    let mut turns = 0;
    while p.turns.prepares(&mut p.app, &p.f, &p.fonts, Scr::Item(2)) { turns += 1 }
    assert_eq!(turns, BANDS);
    p.turns.asks_for(Scr::Item(2));
    while !p.turns.goes_on(&mut p.app, &p.f, &p.fonts, &p.glass) {}
    p.app.open(&p.f, Scr::Item(2));
    p.turns.sets_out(&p.app, p.now);
    p.turns.asof += 1;
    assert!(!p.turns.stands_as_it_came());
}
