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

    /// It comes now: it is on `top` already, and what is on the glass on `under` (`from_glass`).
    pub fn comes_in(&mut self, now: Instant) {
        self.ready.gone();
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
mod tests;
