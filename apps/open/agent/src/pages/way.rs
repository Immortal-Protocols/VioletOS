//! A page that one goes to and comes back from: her chats and what is opened there, the Mac, who answers, how a build looks. It comes from the right over the page it was opened from, on a ground of its
//! own, and goes back there by its key as it does under a finger (pull.rs): the one way every page of the phone goes (violet's shop/pages.rs). Until 28 December the one went into the black and the
//! other came out of it: for a moment there was nothing on the glass, and nothing said where one had gone.
//!
//! Through the black it is still where a page becomes another in its place (`is_over`; mod.rs `draw`): the steps that ask for something, which keep their field and their ring; a build opened from the talk, to
//! which her ring flies; the camera and the phone's own code; a talk that is empty now.
//!
//! Both are pictures while one of them is on its way. A finger at the edge of one that comes has it at once; back by its key it turns round with the speed it has.
use super::*;
use fp::swipe::Swipe;
use violet::shop::{pages::early, turn::Slide};

/// Whether `here` lies over `was`, or did (`comes`: it is opened now), and so comes from the right and goes back there.
pub(super) fn is_over(was: &Scene, here: &Scene, comes: bool) -> bool {
    let deep = if comes { here } else { was };
    *was == Scene::Chats || *here == Scene::Chats || matches!(deep, Scene::Mac | Scene::Who | Scene::Look(_) | Scene::LookOffer)
}

impl View {
    /// The page that will be there with the next picture is opened from the one that is (true), or that one is gone back to.
    pub(super) fn leads(&self, comes: bool) {
        self.leads.set(Some(comes));
    }
    pub(super) fn on_its_way(&self) -> bool {
        self.way.borrow().is_some()
    }
    /// Another page is there from this picture on, and the one before it is on the `glass`: from here on they are pictures, and the one that is there is drawn next (`lies`).
    pub(super) fn sets_off(&self, glass: &Canvas, comes: bool, now: Instant) {
        let mut two = self.two.borrow_mut();
        let two = two.get_or_insert_with(pull::Two::new);
        let (mut from, mut speed) = (0., 0.);
        match (self.way.take(), comes) {
            (None, true) => two.under.copy_rows(glass, 0, glass.h as i32),
            (None, false) => two.over.copy_rows(glass, 0, glass.h as i32),
            // (still on its way in: it turns round)
            (Some(way), false) if way.comes() => (from, speed) = (way.x.value, way.x.speed_now(now)),
            // (or another one is opened from it)
            (Some(way), true) if way.comes() => std::mem::swap(&mut two.over, &mut two.under),
            // (one that goes uncovers what is there)
            (Some(_), true) => {}
            (Some(_), false) => std::mem::swap(&mut two.over, &mut two.under),
        }
        two.drawn = false;
        self.way.replace(Some(if comes { Slide::arrive(violet::W as f32, 0., now) } else { Slide::leave(from, speed, now) }));
    }
    /// The page that is there now is drawn on `cv`: that is its picture, and both lie there as they do in the first one.
    pub(super) fn lies(&self, cv: &mut Canvas) {
        let (way, mut two) = (self.way.borrow(), self.two.borrow_mut());
        let (Some(way), Some(two)) = (way.as_ref(), two.as_mut()) else { return };
        let page = if way.comes() { &mut two.over } else { &mut two.under };
        page.copy_rows(cv, 0, cv.h as i32);
        fp::back::lay(&mut cv.px, &two.over.px, &two.under.px, way.x.value);
    }
    /// The next picture of the two. False: neither is on its way (any more), and the page is drawn as ever.
    pub(super) fn goes_on(&self, cv: &mut Canvas, now: Instant) -> bool {
        let mut way = self.way.borrow_mut();
        let Some(it) = way.as_mut() else { return false };
        it.x.advance(now);
        if !it.x.moving() {
            *way = None;
            // (it is there, all of it, as it came: nothing on it comes once more)
            self.settled.set(false);
            return false;
        }
        if let Some(two) = self.two.borrow().as_ref() {
            fp::back::lay(&mut cv.px, &two.over.px, &two.under.px, it.x.value);
        }
        true
    }
    pub(super) fn arrives(&self) {
        self.way.replace(None);
    }
}

impl Agent {
    /// A finger comes down while a page is on its way. True: it is not the page's: it has caught the one that comes, or it was meant for what was there before.
    pub(super) fn catches(&mut self, (x, y): (f32, f32), t_us: u64) -> bool {
        // (a key of the page that is all but there is what one means: its way back turns it round)
        let key = self.composer.view.under(x, y).is_some_and(|t| !matches!(t.hit, Hit::Nothing | Hit::Beside));
        let caught = {
            let mut way = self.composer.view.way.borrow_mut();
            let Some(it) = way.as_mut() else { return false };
            if key && !early(it) {
                return false;
            }
            let Some(at) = it.catch(x) else { return early(it) };
            *way = None;
            at
        };
        let under = self.behind();
        let v = &mut self.composer.view;
        if let Some(two) = v.two.get_mut() {
            two.drawn = true;
        }
        v.pull = Some(pull::Pull::caught(Swipe::caught(x, y, t_us, caught), (x, y), under));
        true
    }
}

#[cfg(test)]
mod tests;
