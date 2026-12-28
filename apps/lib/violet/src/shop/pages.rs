//! One page over another, as Violet's own applications turn theirs: it comes from the right, and goes back there by its key or with a finger
//! that swipes it, from anywhere, one to one (turn.rs `Edge`, `Slide`, `compose`). Both are pictures while one of them is on its way, and
//! neither is drawn for it: the page in front is on the glass already and is copied from there, and the one under it was drawn ahead, while
//! nothing moved (`Ready`). So the first frame of a swipe is not late, and a finger that scrolled or tapped has cost nothing.
//!
//! What an application does with it, in this order. A finger comes down: `down`, and unless that caught a page the touch is the page's too. It
//! moves: `moved`; when it `Begins`, the page lets go of the touch, `takes` and `hold`. It lifts: `up`, and then `leaves` or `stays`. A key
//! back: `takes` and `leaves`. A page opens: `opens`. In every frame `step`, and as long as one is on its way `draw` is the frame.
//!
//! **While a finger has it** a page is drawn when a frame is due, as when it moves by itself, and not for every touch: `wants` says whether the next one would be
//! another. In each it is where the finger was at that frame's moment (`Edge::shown`).
use super::{
    ready::Ready,
    turn::{compose, Edge, Slide},
};
use crate::Canvas;
use std::{thread::JoinHandle, time::Instant};

/// A page that comes is there for a finger that taps when so much of its way is left, one that goes is gone with three times as much.
const EARLY: f32 = 0.1;

/// What will be in front in the end is not there yet for a finger that taps: whoever taps twice means what was there.
pub fn early(slide: &Slide) -> bool {
    let share = slide.x.value / crate::W as f32;
    if slide.comes() { share > EARLY } else { share < 1.0 - 3.0 * EARLY }
}

/// The page on its way.
struct Way {
    slide: Slide,
    /// A finger has it, and never draws it further in than it was when it took it.
    held: Option<f32>,
}

/// What a finger that moves is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Swipe {
    /// The page's, as ever.
    Not,
    /// From now on the swipe: the page in front goes with it, so far already (device px).
    Begins(f32),
    /// The swipe.
    Goes,
}

/// `K` is all that says how the page under the one in front looks (`Ready`).
pub struct Pages<K> {
    /// The page that goes over the other, and the other. They are made beside the first page (`begin`): nine megabytes that nobody has
    /// touched yet take a phone as long as that page.
    pub top: Canvas,
    pub under: Canvas,
    ahead: Option<JoinHandle<[Canvas; 2]>>,
    ready: Ready<K>,
    way: Option<Way>,
    /// The one that was on its way last has gone: `under` is what is in front.
    gone: bool,
    edge: Option<Edge>,
    /// The moment of the picture a finger that goes had it in last: let go, it goes on from there.
    seen: Option<Instant>,
}

impl<K: PartialEq> Pages<K> {
    pub fn begin() -> Pages<K> {
        let two = || [Canvas::new(crate::W, crate::H), Canvas::new(crate::W, crate::H)];
        Pages { top: Canvas::new(0, 0), under: Canvas::new(0, 0), ahead: Some(std::thread::spawn(two)), ready: Ready::default(), way: None, gone: false, edge: None, seen: None }
    }
    /// Both are there from now on.
    pub fn have(&mut self) {
        if let Some(two) = self.ahead.take() {
            [self.top, self.under] = two.join().unwrap_or_else(|_| [Canvas::new(crate::W, crate::H), Canvas::new(crate::W, crate::H)]);
        }
    }

    // ------------------------------------------------------------ a page on its way

    /// One is on its way: whether it comes, or goes. (One that a finger has is there as long as it has not let it go.)
    pub fn comes(&self) -> Option<bool> {
        self.way.as_ref().map(|w| w.slide.comes())
    }
    pub fn on_its_way(&self) -> bool {
        self.way.is_some()
    }
    /// It moves by itself: the next frame is wanted.
    pub fn moving(&self) -> bool {
        self.way.as_ref().is_some_and(|w| w.held.is_none())
    }
    /// A finger has it.
    pub fn held(&self) -> bool {
        self.way.as_ref().is_some_and(|w| w.held.is_some())
    }
    /// The next frame is another than the last: it moves by itself, or the finger that has it goes, or has just stopped.
    pub fn wants(&self, now: Instant) -> bool {
        self.moving() || self.held() && self.edge.as_ref().is_some_and(|e| !e.rests(now))
    }
    /// How far its left edge is from the glass's (device px).
    pub fn at(&self) -> f32 {
        self.way.as_ref().map_or(0.0, |w| w.slide.x.value)
    }
    /// The picture of the page that will be in front in the end.
    pub fn last(&mut self) -> &mut Canvas {
        if self.comes() == Some(false) { &mut self.under } else { &mut self.top }
    }
    /// A frame further. Some: it is where it went; whether it came.
    pub fn step(&mut self, now: Instant) -> Option<bool> {
        if self.held() {
            if let Some(at) = self.edge.as_ref().and_then(|e| e.shown(now)) {
                self.hold(at);
                self.seen = self.wants(now).then_some(now);
            }
            return None;
        }
        let way = self.way.as_mut()?;
        way.slide.x.advance(now);
        if way.slide.x.moving() { None } else { self.stop() }
    }
    /// It is there at once.
    pub fn stop(&mut self) -> Option<bool> {
        self.edge = None;
        let came = self.way.take().map(|w| w.slide.comes())?;
        self.gone = !came;
        Some(came)
    }
    /// The two as they stand; the frame in which one is there, or gone, is the page that is in front then. (26 December: one that had gone was
    /// seen once more, whole, for a frame.)
    pub fn draw(&self, c: &mut Canvas) {
        match self.way {
            Some(_) => compose(c, &self.top, &self.under, self.at().clamp(0.0, crate::W as f32)),
            None => c.copy_rows(if self.gone { &self.under } else { &self.top }, 0, crate::H as i32),
        }
    }

    /// Another page opens, which `draw` draws, over what is on the `glass`.
    pub fn opens(&mut self, glass: &Canvas, now: Instant, draw: impl FnOnce(&mut Canvas)) {
        self.have();
        match self.way.take().map(|w| w.slide.comes()) {
            // (as it is there, with what was touched)
            None => self.under.copy_rows(glass, 0, crate::H as i32),
            // (one that is still on its way in is the page this one opens from; one that goes uncovers it)
            Some(true) => std::mem::swap(&mut self.top, &mut self.under),
            Some(false) => {}
        }
        self.ready.gone();
        draw(&mut self.top);
        self.way = Some(Way { slide: Slide::arrive(crate::W as f32, 0.0, now), held: None });
    }

    /// The page in front is about to go off the one under it, `what`, which `under` draws if it has not been. `glass`: where the page in front
    /// is to be copied from, and `rest` draws again what of it a finger was on; None: `under` is its picture (a box that asks lies over it).
    pub fn takes(&mut self, glass: Option<&Canvas>, rest: impl FnOnce(&mut Canvas), what: K, under: impl FnOnce(&mut Canvas), now: Instant) {
        self.have();
        self.seen = None;
        let mut from = 0.0;
        match (self.way.take(), glass) {
            // (still on its way in: both are pictures already)
            (Some(way), _) if way.slide.comes() => from = way.slide.x.value,
            (None, Some(glass)) => {
                self.top.copy_rows(glass, 0, crate::H as i32);
                rest(&mut self.top);
                self.top.reset_clip();
                self.ready.whole(&mut self.under, what, under);
            }
            // (one that goes uncovers what is in front now)
            _ => {
                std::mem::swap(&mut self.top, &mut self.under);
                self.ready.gone();
                self.ready.whole(&mut self.under, what, under);
            }
        }
        self.way = Some(Way { slide: Slide::arrive(from, 0.0, now), held: Some(from) });
    }
    /// The finger has it so far (device px).
    pub fn hold(&mut self, at: f32) {
        if let Some(way) = &mut self.way {
            way.slide.x.set(at.max(way.held.unwrap_or(0.0)));
        }
    }
    /// It goes, from where it is; `speed`: the finger's, points a second to the right. The page under it is in front from now on. (One that a finger let go goes on from the picture it
    /// was seen in last, as of then, so the next step is as wide as those before it: as of the touch that comes between two pictures it was up to a half shorter.)
    pub fn leaves(&mut self, speed: f32, now: Instant) {
        self.ready.gone();
        let since = self.seen.take().unwrap_or(now);
        self.way = Some(Way { slide: Slide::leave(self.at(), speed * crate::faceplate::SCALE, since), held: None });
    }
    /// It comes back.
    pub fn stays(&mut self, speed: f32, now: Instant) {
        let since = self.seen.take().unwrap_or(now);
        self.way = Some(Way { slide: Slide::arrive(self.at(), speed * crate::faceplate::SCALE, since), held: None });
    }

    // ------------------------------------------------------------ ahead

    /// While nothing moves: a part of the page under the one in front, `what`, which `draw` draws. True: there may be more of it.
    pub fn ahead(&mut self, what: K, draw: impl FnOnce(&mut Canvas)) -> bool {
        if self.way.is_some() || self.edge.is_some() {
            return false;
        }
        self.have();
        self.ready.more(&mut self.under, what, draw)
    }
    /// All of it is there.
    pub fn has(&self, what: &K) -> bool {
        self.ready.has(what)
    }
    /// All of it now.
    pub fn whole(&mut self, what: K, draw: impl FnOnce(&mut Canvas)) {
        self.have();
        self.ready.whole(&mut self.under, what, draw);
    }
    /// What is on the glass is the page under the one that opens, for one that does not come from the right (the OS Store's Time Machine). It is drawn again by and by, as it is
    /// at rest.
    pub fn from_glass(&mut self, glass: &Canvas) {
        self.have();
        self.under.copy_rows(glass, 0, crate::H as i32);
        self.ready.gone();
    }
    /// Something else is drawn on `under`.
    pub fn spoilt(&mut self) {
        self.ready.gone();
    }

    // ------------------------------------------------------------ a finger

    /// It comes down. `may`: there is a page to go back to, and what is under it does not take a finger sideways itself. True: the page has nothing
    /// to do with it: it caught one that comes, or it is `early`.
    pub fn down(&mut self, x: f32, y: f32, t_us: u64, may: bool) -> bool {
        self.edge = None;
        if let Some(way) = &mut self.way {
            if let Some(at) = way.slide.catch(x) {
                way.held = Some(0.0);
                self.edge = Some(Edge::caught(x, y, t_us, at));
                return true;
            }
        }
        self.edge = may.then(|| Edge::down(x, y, t_us));
        self.way.as_ref().is_some_and(|w| early(&w.slide))
    }
    pub fn moved(&mut self, x: f32, y: f32, t_us: u64) -> Swipe {
        let Some(edge) = &mut self.edge else { return Swipe::Not };
        let had = edge.at.is_some();
        match edge.follow(x, y, t_us) {
            // (where the page is, the next frame says)
            Some(_) if had => Swipe::Goes,
            // (it sets off from where it lies)
            Some(_) => Swipe::Begins(0.0),
            None => Swipe::Not,
        }
    }
    /// It lifts. Some: it was the swipe; whether the page goes, and how fast.
    pub fn up(&mut self, x: f32, y: f32, t_us: u64) -> Option<(bool, f32)> {
        let mut edge = self.edge.take()?;
        let at = edge.at?;
        edge.trail.add(t_us, x, y);
        // (from where it is seen it goes on, at the finger's speed)
        Some(edge.release(at))
    }
    /// It is somebody else's now.
    pub fn cancel(&mut self) {
        self.edge = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{faceplate::SCALE, Color};
    use std::time::Duration;

    const FIRST: Color = 0xFFFF_FFFF;
    const SECOND: Color = 0xFFFF_0000;
    const THIRD: Color = 0xFF00_FF00;

    fn paint(tone: Color) -> impl FnOnce(&mut Canvas) {
        move |c| c.fill(c.bounds(), tone)
    }
    fn flat(tone: Color) -> Canvas {
        let mut c = Canvas::new(crate::W, crate::H);
        c.px.fill(tone);
        c
    }
    /// The colours at the left and the right end of the glass.
    fn ends(p: &Pages<u32>) -> (Color, Color) {
        let mut c = flat(0);
        p.draw(&mut c);
        (c.px[800 * crate::W] | 0x07_0707, c.px[800 * crate::W + crate::W - 1])
    }
    fn there(p: &mut Pages<u32>, mut now: Instant) -> (usize, bool) {
        for n in 1..90 {
            now += Duration::from_micros(16_667);
            if let Some(came) = p.step(now) {
                return (n, came);
            }
        }
        panic!("it never is")
    }

    #[test]
    fn a_page_comes_and_is_swiped_back_and_nothing_is_drawn_for_it() {
        let now = Instant::now();
        let mut p: Pages<u32> = Pages::begin();
        p.opens(&flat(FIRST), now, paint(SECOND));
        assert_eq!((p.comes(), p.at()), (Some(true), crate::W as f32));
        assert_eq!(there(&mut p, now).1, true);
        // while it stands the one under it is drawn ahead
        assert_eq!((0..20).take_while(|_| p.ahead(1, paint(FIRST))).count(), 8);
        // a finger that scrolls is none, one that goes across is, and has the page from there on
        assert!(!p.down(200.0, 400.0, 0, true));
        assert_eq!((p.moved(203.0, 420.0, 16_000), p.moved(290.0, 420.0, 32_000), p.up(290.0, 420.0, 40_000)), (Swipe::Not, Swipe::Not, None));
        assert!(!p.down(200.0, 400.0, 0, true) && p.moved(210.0, 401.0, 16_000) == Swipe::Not);
        let Swipe::Begins(at) = p.moved(260.0, 402.0, 32_000) else { panic!("it goes across") };
        p.takes(Some(&flat(SECOND)), |c| c.set_clip(crate::Rect::new(0, 0, 9, 9)), 1, |_| panic!("it is there"), now);
        p.hold(at);
        // it lies where it lay, and goes from there with the finger: where that is by the next frame, the next frame says
        assert!(p.at() == 0.0 && !p.moving() && p.held());
        assert_eq!(p.moved(300.0, 402.0, 48_000), Swipe::Goes);
        assert_eq!(p.step(now + Duration::from_secs(2)), None);
        assert_eq!((p.at(), ends(&p).1), (100.0 * SCALE, SECOND));
        assert!(!p.wants(now + Duration::from_secs(2)), "it rests under the finger");
        let (goes, speed) = p.up(300.0, 402.0, 56_000).unwrap();
        assert!(goes && speed > 0.0);
        p.leaves(speed, now);
        assert!(p.down(200.0, 400.0, 0, false), "it is not gone yet");
        let (frames, came) = there(&mut p, now);
        assert!(!came && frames < 18, "{frames}");
        assert_eq!(ends(&p), (FIRST, FIRST), "it is gone, in this frame too");
        assert!(!p.down(200.0, 400.0, 0, false));
        // without a page to go back to, or on what goes sideways itself, it is never the swipe
        assert!(!p.down(200.0, 400.0, 0, false) && p.moved(300.0, 400.0, 16_000) == Swipe::Not);
    }

    /// Let go, whenever between two pictures that is, a page goes on in the same way: its next step is never shorter than the one before it, and the same whenever the finger lifted.
    #[test]
    fn let_go_the_next_step_is_no_shorter() {
        let step_after = |late: u64, speed: f64| {
            let (t0, us0) = (Instant::now(), crate::faceplate::back::touch_time(Instant::now()));
            let frame = |n: u64| t0 + Duration::from_micros(n * 16_667);
            let x = |us: u64| (20.0 + speed * us as f64 / 1e6) as f32;
            let mut p: Pages<u32> = Pages::begin();
            p.down(x(0), 400.0, us0, true);
            let (mut touch, mut at) = (0u64, Vec::new());
            for n in 1..=13u64 {
                while (touch + 1) * 8_333 + 2_000 < n * 16_667 {
                    touch += 1;
                    if let Swipe::Begins(so) = p.moved(x(touch * 8_333), 400.0, us0 + touch * 8_333) {
                        p.takes(Some(&flat(SECOND)), |_| {}, 1, paint(FIRST), frame(n));
                        p.hold(so);
                    }
                }
                p.step(frame(n));
                at.push(p.at());
            }
            let lifts = 13 * 16_667 + late;
            let (goes, v) = p.up(x(lifts), 400.0, us0 + lifts).unwrap();
            assert!(goes);
            p.leaves(v, t0 + Duration::from_micros(lifts));
            p.step(frame(14));
            at.push(p.at());
            let steps: Vec<f32> = at.windows(2).map(|w| w[1] - w[0]).collect();
            let (before, after) = (steps[steps.len() - 2], steps[steps.len() - 1]);
            assert!(after > 0.95 * before, "lifted {late} us after a picture, {speed} a second: {before} and then {after}");
            after
        };
        for speed in [500.0, 1100.0] {
            let all = [500, 5_000, 10_000, 15_500].map(|late| step_after(late, speed));
            let (least, most) = (all.into_iter().fold(f32::MAX, f32::min), all.into_iter().fold(0.0, f32::max));
            assert!(most < 1.08 * least, "{speed} a second: {all:?}");
        }
    }

    #[test]
    fn it_can_be_turned_round_wherever_it_is() {
        let now = Instant::now();
        let later = now + Duration::from_millis(90);
        let mut p: Pages<u32> = Pages::begin();
        p.opens(&flat(FIRST), now, paint(SECOND));
        p.step(later);
        let was = p.at();
        assert!(was > 40.0);
        // a page that still comes: a finger further in on it has it from where it is, and draws it no further in; a tap there is nobody's
        assert!(p.down(300.0, 400.0, 0, false) && p.down(300.0, 400.0, 0, true));
        let Swipe::Begins(at) = p.moved(316.0, 400.0, 16_000) else { panic!() };
        p.takes(Some(&flat(0)), |_| panic!("both are pictures"), 1, |_| panic!("both are pictures"), later);
        p.hold(at);
        assert_eq!((p.at(), ends(&p)), (was, (ends(&p).0, SECOND)));
        p.up(316.0, 400.0, 20_000).unwrap();
        p.leaves(900.0, later);
        // and while that goes another swipe takes the page it uncovers, over the one under that
        p.step(later + Duration::from_millis(33));
        p.takes(Some(&flat(0)), |_| panic!("its picture is there"), 2, paint(THIRD), later);
        p.hold(300.0);
        assert_eq!(ends(&p).1, FIRST);
        p.stays(0.0, later);
        assert!(there(&mut p, later).1);
        assert_eq!(ends(&p).1, FIRST, "it is there");
        // under a box that asks its picture is the one that lies there
        p.under.px.fill(SECOND);
        p.takes(None, |_| panic!("not from the glass"), 3, paint(FIRST), later);
        p.hold(200.0);
        assert_eq!(ends(&p).1, SECOND);
        // a page that opens from one that is not there yet lies over that
        p.stays(0.0, later);
        p.opens(&flat(0), later, paint(THIRD));
        assert_eq!(p.under.px[0], SECOND);
    }
}
