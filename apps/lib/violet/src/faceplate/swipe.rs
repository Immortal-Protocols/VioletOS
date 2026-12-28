//! A page under a finger that swipes it back, for every application that keeps its pages itself. (The stores and My Violet have violet::shop::pages, which keeps the pages too.)
//!
//! An application says that a finger came down (`down`, or `caught` on a page that was on its way), where it went (`moved`) and that it lifted (`up`). From the moment it `Begins` the
//! page is the finger's, and where it is, every picture says (`picture`): where the finger was at that picture's own moment (`back::Follow`), so that it goes as even as the pictures
//! come. A picture is drawn when one is due (crate::frame), however many touches came since the last one; `wants` says whether the next one would be another, and once the finger
//! rests none is drawn until it goes again. Let go, the page goes on from where, and as of when, it was seen last, at the finger's speed: so the first picture after that goes on by as
//! much as those before it. (From the moment of the touch on it went on by less, or not at all, for one picture.)
use super::back::Edge;
use std::{cell::Cell, time::Instant};

#[derive(Default)]
pub struct Swipe {
    edge: Edge,
    held: Cell<Option<Held>>,
    /// The page was still on its way in when the finger took it, and so far from its place (device px): it waits there until the finger has gone as far.
    waits: f32,
}

/// The page is the finger's: where it was in the last picture (device px), when that was (None: it was in none since the finger took it), and whether the finger rested then.
#[derive(Clone, Copy)]
struct Held {
    at: f32,
    shown: Option<Instant>,
    rests: bool,
}

/// What a finger that moves is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Moved {
    /// Not the swipe, or not yet: the page's, as ever.
    Not,
    /// The swipe, from now on: whatever it was on lets go of it, and both pages are to be there.
    Begins,
    Goes,
}

/// What becomes of the page when the finger lifts.
#[derive(Clone, Copy, Debug)]
pub struct LetGo {
    /// It goes, or comes back; at the finger's speed (points a second to the right), from where it is seen (device px) and as of the picture that showed it there.
    pub leaves: bool,
    pub speed: f32,
    pub at: f32,
    pub since: Instant,
    /// Where the finger itself has it (device px): for whoever decides by a rule of its own whether it goes (Music's player, which is pulled down).
    pub finger: f32,
    /// It was only caught on its way, and tapped.
    pub tapped: bool,
}

impl Swipe {
    /// A finger comes down on a page that can go back, on nothing that takes it sideways itself (points; `t_us`: `scroll::stamp`).
    pub fn down(x: f32, y: f32, t_us: u64) -> Swipe {
        Swipe { edge: Edge::down(x, y, t_us), ..Swipe::default() }
    }
    /// It catches one that is on its way, where that is seen (`at`, device px).
    pub fn caught(x: f32, y: f32, t_us: u64, at: f32) -> Swipe {
        Swipe { edge: Edge::caught(x, y, t_us, at), held: Cell::new(Some(Held { at, shown: None, rests: false })), waits: 0.0 }
    }
    /// What is pulled goes by a rule of its own (Music's player, which is pulled down): whoever has it says what is felt.
    pub fn quiet(mut self) -> Swipe {
        self.edge.quiet = true;
        self
    }
    /// It `Begins` on a page that is still on its way in, and is seen here (`at`, device px).
    pub fn begins_at(&mut self, at: f32) {
        self.waits = at.max(0.0);
        self.held.set(self.held.get().map(|h| Held { at: self.waits, ..h }));
    }
    /// It is no swipe any more: the finger does something else.
    pub fn none(&mut self) {
        *self = Swipe::default();
    }
    /// A finger is down that may still become one, or is one.
    pub fn may(&self) -> bool {
        self.edge.from.is_some()
    }
    /// The page is the finger's.
    pub fn has(&self) -> bool {
        self.held.get().is_some()
    }
    /// The next picture is another: the finger has not come to rest in the last one.
    pub fn wants(&self) -> bool {
        self.held.get().is_some_and(|h| !h.rests)
    }

    pub fn moved(&mut self, x: f32, y: f32, t_us: u64) -> Moved {
        let had = self.held.get();
        if self.edge.follow(x, y, t_us).is_none() {
            return Moved::Not;
        }
        // (it sets off from where it lies)
        self.held.set(Some(Held { rests: false, ..had.unwrap_or(Held { at: 0.0, shown: None, rests: false }) }));
        if had.is_some() { Moved::Goes } else { Moved::Begins }
    }

    /// Where the page's left edge is in the picture of `now` (device px; a little less than nothing: it is pulled the wrong way, and resists). None: no finger has it.
    pub fn picture(&self, now: Instant) -> Option<f32> {
        let had = self.held.get()?;
        let at = self.edge.shown(now).unwrap_or(had.at);
        // (the first picture may look for the finger before it was clear that it swipes: the page lies where it lay then, it is not pulled the wrong way)
        let at = if self.edge.at.is_some_and(|finger| finger >= 0.0) { at.max(self.waits) } else { at };
        self.held.set(Some(Held { at, shown: Some(now), rests: self.edge.rests(now) }));
        Some(at)
    }

    /// It lifts. None: it was no swipe.
    pub fn up(&mut self, x: f32, y: f32, t_us: u64, now: Instant) -> Option<LetGo> {
        self.edge.trail.add(t_us, x, y);
        self.lifts(now)
    }
    /// The same, where nobody says where it lifted.
    pub fn lifts(&mut self, now: Instant) -> Option<LetGo> {
        let Swipe { edge, held, .. } = std::mem::take(self);
        let (at, held) = edge.at.zip(held.get())?;
        // (whether it goes is decided by where the finger is, as ever)
        let (leaves, speed) = edge.release(at);
        Some(LetGo { leaves, speed, at: held.at, since: held.shown.filter(|_| !held.rests).unwrap_or(now), finger: at, tapped: edge.tapped() })
    }
}

// (its pages are the stores': they are there with `net`)
#[cfg(all(test, feature = "net"))]
mod tests {
    use super::*;
    use crate::{
        device::{TOUCH_DOWN, TOUCH_MOVE},
        faceplate::{
            back,
            swiped::{comes_back, goes_back, Page},
            SCALE,
        },
        shop::turn::Slide,
        Canvas,
    };
    use std::time::Duration;

    /// The least an application needs for it.
    struct App {
        swipe: Swipe,
        slide: Option<Slide>,
        page: Canvas,
        under: Canvas,
        glass: Canvas,
        gone: bool,
    }
    impl App {
        fn new() -> App {
            let flat = |tone: u32| {
                let mut c = Canvas::new(crate::W, crate::H);
                c.px.fill(tone);
                c
            };
            App { swipe: Swipe::default(), slide: None, page: flat(0xFFFF_FFFF), under: flat(0xFF80_8080), glass: flat(0xFFFF_FFFF), gone: false }
        }
    }
    impl Page for App {
        fn touch(&mut self, kind: u16, x: i32, y: i32, t_us: u64, now: Instant) {
            let (x, y) = (x as f32 / SCALE, y as f32 / SCALE);
            match kind {
                TOUCH_DOWN => self.swipe = Swipe::down(x, y, t_us),
                TOUCH_MOVE => {
                    self.swipe.moved(x, y, t_us);
                }
                _ => {
                    let l = self.swipe.up(x, y, t_us, now).unwrap();
                    self.gone = l.leaves;
                    self.slide = Some(if l.leaves { Slide::leave(l.at, l.speed * SCALE, l.since) } else { Slide::arrive(l.at, l.speed * SCALE, l.since) });
                }
            }
        }
        fn picture(&mut self, now: Instant) -> Option<f32> {
            let at = match &mut self.slide {
                Some(s) => {
                    s.x.advance(now);
                    let (at, moves) = (s.x.value, s.x.moving());
                    if !moves {
                        self.slide = None;
                    }
                    moves.then_some(at)
                }
                None => self.swipe.picture(now),
            };
            match at {
                Some(at) => back::lay(&mut self.glass.px, &self.page.px, &self.under.px, at),
                None => self.glass.copy_rows(if self.gone { &self.under } else { &self.page }, 0, crate::H as i32),
            }
            at
        }
        fn wants(&self) -> bool {
            self.slide.is_some() || self.swipe.wants()
        }
        fn glass(&self) -> &Canvas {
            &self.glass
        }
        fn whole(&mut self) -> Canvas {
            let mut c = Canvas::new(crate::W, crate::H);
            c.copy_rows(if self.gone { &self.under } else { &self.page }, 0, crate::H as i32);
            c
        }
    }

    #[test]
    fn a_page_goes_with_a_finger_and_goes_on_without_it() {
        for x in [4.0, 180.0] {
            let went = goes_back(App::new, "a page", x, 400.0);
            assert!(went.uneven < 0.35 * went.before, "{went:?}");
            comes_back(App::new, "a page that stays", x, 400.0);
        }
    }

    /// One on its way is caught where it is seen, by a tap too; a finger that goes up or down is none, and one that was taken away leaves nothing behind.
    #[test]
    fn it_begins_where_the_page_is_and_only_across() {
        let now = Instant::now();
        let mut s = Swipe::caught(110.0, 400.0, 0, 200.0);
        assert!(s.has() && s.wants());
        assert_eq!(s.moved(113.0, 400.0, 16_000), Moved::Goes);
        assert!((s.picture(now + Duration::from_secs(1)).unwrap() - 206.0).abs() < 0.1 && !s.wants(), "under the finger, and there it rests");
        assert_eq!(s.moved(124.0, 400.0, 320_000), Moved::Goes);
        assert!(s.wants());
        let l = s.up(124.0, 400.0, 900_000, now + Duration::from_secs(2)).unwrap();
        assert!(!l.tapped && !l.leaves && l.at == 206.0 && l.since == now + Duration::from_secs(1), "from where it was seen last: {l:?}");
        assert!(!s.has() && !s.may());
        let tapped = Swipe::caught(110.0, 400.0, 0, 200.0).up(111.0, 400.0, 60_000, now).unwrap();
        assert!(tapped.tapped && !tapped.leaves && tapped.at == 200.0);
        for (dx, dy) in [(4.0, 30.0), (-40.0, 3.0)] {
            let mut s = Swipe::down(180.0, 400.0, 0);
            assert_eq!(s.moved(180.0 + dx, 400.0 + dy, 16_000), Moved::Not);
            assert!(!s.may() && s.moved(300.0, 400.0 + dy, 32_000) == Moved::Not && s.up(300.0, 400.0, 40_000, now).is_none());
        }
        // (one that is still on its way in waits where it is until the finger has gone as far)
        let mut s = Swipe::down(100.0, 400.0, 0);
        assert_eq!(s.moved(120.0, 400.0, 16_000), Moved::Begins);
        s.begins_at(240.0);
        assert_eq!(s.picture(now + Duration::from_secs(1)), Some(240.0));
        s.moved(290.0, 400.0, 48_000);
        assert_eq!(s.picture(now + Duration::from_secs(2)), Some(380.0));
        let mut s = Swipe::down(180.0, 400.0, 0);
        assert!(s.may() && s.moved(230.0, 401.0, 16_000) == Moved::Begins && s.picture(now).is_some());
        s.none();
        assert!(!s.has() && s.picture(now).is_none() && s.lifts(now).is_none());
    }
}
