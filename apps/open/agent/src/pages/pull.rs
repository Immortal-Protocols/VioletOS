//! The swipe back, as everywhere on the phone (violet::faceplate::back): the page goes with the finger and shows the one it came from; let go, it
//! leaves or comes back with the hand's speed. It may begin anywhere on a page, also on a key, which then is let go of; `back::means` says when a finger means
//! it. Not where something takes a finger sideways itself: on the keyboard, or while a menu or a question lies over the page. Under the page one talks on is the chat, and the talk is over
//! once that page has gone.
//! As long as the finger has it, every picture says where it is (violet's swipe.rs).
use super::*;
use fp::{back, spring::Glide, swipe::{Moved, Swipe}};

pub struct Pull {
    from: (f32, f32),
    swipe: Swipe,
    /// The finger let go, and whether the page leaves: its left edge on its own way (device px).
    at: Cell<Option<Glide>>,
    leaves: Option<bool>,
    pub(super) under: Scene,
    /// It is the page one talks on that goes, off the chat.
    talks: bool,
    /// It may become a swipe: both pages are drawn with the next picture, before the first one that moves.
    soon: bool,
}
/// So far to the right (points) a finger may be about to swipe. One that presses hardly goes that far.
const SOON: f32 = 2.;

/// Both pages, drawn once, while nothing moves yet: when the finger goes they only have to be laid. (They were drawn in the first picture that
/// moved, and the page came late: "super lagging behind", the owner, 26 December.)
pub struct Two {
    pub(super) over: Canvas,
    pub(super) under: Canvas,
    /// They are the pages of this swipe. (They themselves stay from one to the next: nine megabytes nobody has touched yet take a phone as long as a page.)
    pub(super) drawn: bool,
}

impl Two {
    pub(super) fn new() -> Two {
        let new = || Canvas::new(violet::W, violet::H);
        Two { over: new(), under: new(), drawn: false }
    }
    pub(super) fn draw(&mut self, a: &Agent, f: &Typography, under: &Scene, talks: bool, now: Instant) {
        if std::mem::replace(&mut self.drawn, true) {
            return;
        }
        let v = &a.composer.view;
        let one = |c: &mut Canvas, scene: &Scene| {
            c.fill(c.bounds(), BLACK);
            page(&mut Pen::new(c, f, v, now, true), a, scene);
        };
        let here = scene(a);
        // (the one that is seen as it is, but for the finger on it; the one it leads to as one will find it: its keyboard is down, and what was written in a step went
        // with that)
        v.apart(a, None, || one(&mut self.over, &here));
        v.behind_talk.set(talks);
        v.apart(a, Some((false, matches!(v.page, Page::Wish | Page::Apps))), || one(&mut self.under, under));
        v.behind_talk.set(false);
    }
}

impl View {
    /// Draw a page that is not the one that is seen, or that one as a picture: where the keys of the page are, what moves on it and how it stands is as before afterwards.
    /// `other`: another page, whether its keyboard is up, and whether its field is empty.
    pub fn apart<R>(&self, a: &Agent, other: Option<(bool, bool)>, draw: impl FnOnce() -> R) -> R {
        let kept = (self.targets.take(), self.live.take(), self.touch.take(), self.alive.take());
        let clear = self.clear.get();
        let out = match other {
            None => draw(),
            Some((up, empty)) => {
                let slides = self.slides().map(Cell::get);
                let (kb, on) = (a.composer.kb.replace(motion::Slide::at(f32::from(u8::from(up)))), a.composer.kb_on.replace(a.composer.typing));
                let (settled, tall, foot) = (self.settled.replace(false), self.tall.get(), self.foot_at.get());
                let ring = {
                    let g = self.glow.borrow();
                    (g.was, g.flies, g.out, g.wide)
                };
                let words = empty.then(|| (self.aside.replace(true), self.field.take()));
                let (doing, bloomed) = (self.doing.take(), self.bloomed.get());
                let (caption, code) = (self.caption.take(), a.composer.pair.shown.take());
                let out = draw();
                self.caption.replace(caption);
                a.composer.pair.shown.replace(code);
                self.doing.replace(doing);
                self.bloomed.set(bloomed);
                if let Some((aside, field)) = words {
                    self.aside.set(aside);
                    self.field.replace(field);
                }
                let mut g = self.glow.borrow_mut();
                (g.was, g.flies, g.out, g.wide) = ring;
                drop(g);
                self.settled.set(settled);
                self.tall.set(tall);
                self.foot_at.set(foot);
                a.composer.kb.set(kb);
                a.composer.kb_on.set(on);
                for (slide, was) in self.slides().into_iter().zip(slides) {
                    slide.set(was);
                }
                out
            }
        };
        self.targets.replace(kept.0);
        self.live.replace(kept.1);
        self.touch.replace(kept.2);
        self.alive.replace(kept.3);
        self.clear.set(clear);
        out
    }
}

impl Pull {
    /// One that was on its way in, caught where it is seen (way.rs).
    pub(super) fn caught(swipe: Swipe, from: (f32, f32), under: Scene) -> Pull {
        Pull { from, swipe, at: Cell::new(None), leaves: None, under, talks: false, soon: true }
    }
    pub fn goes(&self) -> bool {
        self.swipe.has() || self.let_go()
    }
    pub fn let_go(&self) -> bool {
        self.leaves.is_some()
    }
    /// Where its left edge is in the picture of `now` (device px): with the finger, or on its own way.
    pub(super) fn seen(&self, now: Instant) -> f32 {
        match self.at.get() {
            Some(mut at) => {
                at.advance(now);
                self.at.set(Some(at));
                at.value
            }
            None => self.swipe.picture(now).unwrap_or(0.),
        }
    }
}

impl View {
    /// The page follows the finger or its own way to its place.
    pub fn pulled(&self) -> bool {
        self.pull.as_ref().is_some_and(Pull::goes)
    }
    /// The page goes, so that the next picture is another one: not under a finger that rests.
    pub fn pull_goes_on(&self) -> bool {
        self.pull.as_ref().is_some_and(|p| p.let_go() || p.swipe.wants())
    }
    /// Both pages of a swipe that may begin now are drawn, if they are not yet.
    pub fn pull_soon(&self, a: &Agent, f: &Typography, now: Instant) {
        if let Some(pull) = self.pull.as_ref().filter(|p| p.soon) {
            self.two.borrow_mut().get_or_insert_with(Two::new).draw(a, f, &pull.under, pull.talks, now);
        }
    }
    /// It is no swipe, or it is over.
    pub fn no_pull(&mut self) {
        self.pull = None;
        if let Some(two) = self.two.get_mut() {
            two.drawn = false;
        }
    }
}

impl Agent {
    /// What stands under the page: where Back leads.
    pub(super) fn behind(&mut self) -> Scene {
        let v = &mut self.composer.view;
        let was = (v.page, v.back.clone(), v.old.clone(), v.paired_at.take());
        if v.page == Page::Talk {
            v.old = None;
        }
        v.page = v.back.pop().unwrap_or(Page::Talk);
        let under = scene(self);
        let v = &mut self.composer.view;
        (v.page, v.back, v.old, v.paired_at) = was;
        under
    }

    /// A finger came down on a page one can go back from: it may begin a swipe.
    pub(super) fn pull_down(&mut self, x: f32, y: f32, t_us: u64) {
        let v = &self.composer.view;
        let talks = scene(self) == Scene::Talk && self.home_session && !v.reads && v.voice.get().value() > 0.99;
        let deep = talks || !matches!(scene(self), Scene::First | Scene::Joining | Scene::Paired | Scene::Talk);
        if self.composer.view.pull.as_ref().is_some_and(Pull::let_go) {
            return;
        }
        self.composer.view.no_pull();
        if deep && !self.composer.view.over() {
            let under = if talks { Scene::Talk } else { self.behind() };
            self.composer.view.pull = Some(Pull { from: (x, y), swipe: Swipe::down(x, y, t_us), at: Cell::new(None), leaves: None, under, talks, soon: x < back::edge() });
        }
    }

    /// The finger moved. True once the page goes with it: nothing else has the touch then.
    pub(super) fn pull_move(&mut self, x: f32, y: f32, t_us: u64) -> bool {
        let edit = &mut self.composer;
        let Some(pull) = edit.view.pull.as_mut() else { return false };
        if pull.let_go() {
            return true;
        }
        match pull.swipe.moved(x, y, t_us) {
            Moved::Goes => {}
            Moved::Begins => edit.held = None,
            // up or down first: a list scrolls, and this is no swipe any more
            Moved::Not if !pull.swipe.may() => {
                edit.view.no_pull();
                return false;
            }
            Moved::Not => {
                let (dx, dy) = (x - pull.from.0, y - pull.from.1);
                if !pull.soon && dx > SOON && dx > dy.abs() {
                    pull.soon = true;
                    self.dirty = true;
                }
                return false;
            }
        }
        self.dirty = true;
        true
    }

    /// The finger lifted. True when it had the page.
    pub(super) fn pull_up(&mut self, now: Instant) -> bool {
        let Some(pull) = self.composer.view.pull.as_mut() else { return false };
        if !pull.goes() {
            self.composer.view.no_pull();
            return false;
        }
        if let Some(go) = pull.swipe.lifts(now) {
            let mut at = Glide::at(go.at.max(0.));
            // (off the glass it goes over its edge at a pace)
            if go.leaves { at.leave(violet::W as f32, go.speed * fp::SCALE, go.since) } else { at.release(0., true, go.speed * fp::SCALE, go.since) }
            if motion::reduced() {
                at.set(if go.leaves { violet::W as f32 } else { 0. });
            }
            pull.leaves = Some(go.leaves);
            pull.at.set(Some(at));
        }
        self.dirty = true;
        true
    }

    /// Once a pass of the loop: what is done for an offer is noted as its steps, and a page that has left is gone.
    pub fn step_pages(&mut self) {
        self.step_pages_at(Instant::now());
    }
    pub(super) fn step_pages_at(&mut self, now: Instant) {
        self.watch(now);
        self.hold_step(now);
        self.step_signs(now);
        self.step_slip();
        self.tell_gone(now);
        // (the picture of what waits can come a moment after the word that it does)
        if self.composer.view.looked.is_none_or(|at| now.saturating_duration_since(at).as_millis() >= 500) {
            self.composer.view.looked = Some(now);
            let there = self.builds.live().iter().filter(|j| j.waits && show::there(self, j)).count() + usize::from(self.staged_offer.as_ref().is_some_and(|o| show::has(self, &o.picture)));
            self.dirty |= std::mem::replace(&mut self.composer.view.there, there) != there;
        }
        // what was said yes to goes on: one sees it grow. (Not over what one does meanwhile.)
        if let Some(id) = self.composer.view.expects {
            let v = &self.composer.view;
            let looks = v.page == Page::Talk && v.old.is_none() && !v.over() && !v.pulled() && v.finger.is_none() && !self.composer.typing && !self.home_session && self.composer.dictation.is_none();
            if !looks || self.builds.job(id).is_some_and(|j| j.goes()) {
                self.composer.view.expects = None;
                if looks {
                    self.composer.view.go(Page::Build(id));
                }
                self.dirty = true;
            }
        }
        match self.staged_offer.as_ref().map(|o| talk::offer_doing(self, o)) {
            Some(Some(doing)) => self.offer_steps.now(&doing, now),
            _ => self.offer_steps.end(now),
        }
        let Some(pull) = &self.composer.view.pull else { return };
        if !pull.let_go() || pull.at.get().is_some_and(|at| at.moving()) {
            return;
        }
        let (leaves, talks) = (pull.leaves == Some(true), pull.talks);
        self.composer.view.no_pull();
        if leaves {
            if talks { self.end_talk() } else { self.go_back() }
            self.composer.view.leads.set(None);
            // (it is there already, its keyboard down: nothing fades, and nothing is on its way)
            self.composer.typing = false;
            self.composer.kb.set(motion::Slide::at(0.));
            self.composer.kb_on.set(false);
            let here = scene(self);
            let v = &self.composer.view;
            v.bare.set(bare(self, &here, now));
            v.scene.replace(Some(here));
            v.settled.set(false);
        }
        self.dirty = true;
    }
}

/// The page and the one under it, as far as the page has gone.
pub fn draw(a: &Agent, cv: &mut Canvas, f: &Typography, now: Instant) {
    let v = &a.composer.view;
    let Some(pull) = &v.pull else { return };
    let mut two = v.two.borrow_mut();
    let two = two.get_or_insert_with(Two::new);
    two.draw(a, f, &pull.under, pull.talks, now);
    v.targets.borrow_mut().clear();
    v.live.borrow_mut().clear();
    back::lay(&mut cv.px, &two.over.px, &two.under.px, pull.seen(now));
}
