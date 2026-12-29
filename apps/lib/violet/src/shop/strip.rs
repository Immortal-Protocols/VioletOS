//! Pages side by side that a finger pushes: the categories of the first page, and My apps and the leaderboard behind the phone
//! key. One value says which of them is to be seen, 0 the first, a fraction between two. The page and the white tile in the
//! bar both follow it, so neither is ever ahead of the other, and a finger can hold it anywhere on its way. Each page has a
//! list of its own that stays where it was left (the owner's canvas, companion/mac/taste/os-store/v11/store.js). Both stores have their
//! first pages so.
use std::time::Instant;
use crate::faceplate::{
    scroll::Scroller,
    spring::{spring, Motion},
    tokens::Spring,
};

/// Let go it runs on as far as it would in this time (s), but never over a page.
const THROW: f32 = 0.16;
/// Before the first and after the last it gives a third of the way.
const GIVES: f32 = 0.34;
const PUSHED: Spring = spring(0.36, 1.0);
const CHOSEN: Spring = spring(0.38, 1.0);
const WIDE: f32 = 360.0;

pub struct Strip {
    at: Motion,
    by: Spring,
    goal: usize,
    pub lists: Vec<Scroller>,
    /// Where it stood when a finger took it.
    held: Option<f32>,
    /// One that is chosen and not beside this one stands beside it for as long as it takes to get there, whatever lies between (`leaping`): these two.
    leaps: bool,
    over: Option<(usize, usize)>,
}

impl Strip {
    pub fn new(pages: usize, view: f32) -> Strip {
        Strip { at: Motion::at(0.0), by: CHOSEN, goal: 0, lists: (0..pages).map(|_| Scroller::new(view, 0.0)).collect(), held: None, leaps: false, over: None }
    }
    /// What lies between two of them is not passed.
    pub fn leaping(mut self) -> Strip {
        self.leaps = true;
        self
    }
    fn last(&self) -> f32 {
        self.lists.len() as f32 - 1.0
    }
    /// Where it stands now.
    pub fn at(&self) -> f32 {
        self.at.value
    }
    /// The page that is chosen: it is there, or on its way.
    pub fn goal(&self) -> usize {
        self.goal
    }
    pub fn list(&mut self) -> &mut Scroller {
        &mut self.lists[self.goal]
    }
    pub fn list_ref(&self) -> &Scroller {
        &self.lists[self.goal]
    }

    /// It stands there, at once.
    pub fn put(&mut self, page: usize) {
        self.goal = page.min(self.lists.len() - 1);
        self.at.set(self.goal as f32);
        (self.held, self.over) = (None, None);
    }
    /// It goes there, past what lies between. True when another page was chosen.
    pub fn go(&mut self, page: usize) -> bool {
        self.by = CHOSEN;
        // (sent on while it is between two it goes past what comes)
        let here = self.at.value.round() as usize;
        let rests = !self.at.moving() && self.held.is_none();
        self.over = if self.leaps && rests && here.abs_diff(page) > 1 { Some((here.min(page), here.max(page))) } else { self.over.filter(|o| o.0 == page || o.1 == page) };
        self.settle(page, self.at.velocity)
    }
    fn settle(&mut self, page: usize, speed: f32) -> bool {
        let new = page != self.goal;
        self.goal = page;
        self.held = None;
        self.at.to(page as f32, speed);
        new
    }

    /// A finger takes it where it is.
    pub fn grab(&mut self) {
        self.held = Some(self.at.value);
        self.at.set(self.at.value);
    }
    pub fn held(&self) -> bool {
        self.held.is_some()
    }
    /// The finger is `dx` points from where it took it: one to one.
    pub fn pull(&mut self, dx: f32) {
        if let Some(from) = self.held {
            self.hold(from - dx / WIDE * self.over.map_or(1.0, |(a, b)| (b - a) as f32));
        }
    }
    /// A finger holds the white tile itself: it is here.
    pub fn hold(&mut self, at: f32) {
        self.held.get_or_insert(at);
        let within = self.over.map_or_else(|| at.clamp(0.0, self.last()), |(a, b)| at.clamp(a as f32, b as f32));
        self.at.set(within + (at - within) * GIVES);
    }
    /// Let go, the finger `speed` points a second fast: it settles by distance or by speed, at the next page at the most. True
    /// when that is another one.
    pub fn let_go(&mut self, speed: f32) -> bool {
        let Some(from) = self.held else { return false };
        if let Some((a, b)) = self.over {
            // (taken between two that are not beside each other: it goes to one of them)
            let (wide, speed) = ((b - a) as f32, -speed / WIDE);
            let to = if (self.at.value - a as f32) / wide + speed * THROW > 0.5 { b } else { a };
            self.by = PUSHED;
            return self.settle(to, speed * wide);
        }
        let (speed, from) = (-speed / WIDE, from.round());
        let to = (self.at.value + speed * THROW).round().clamp(from - 1.0, from + 1.0).clamp(0.0, self.last());
        self.by = PUSHED;
        self.settle(to as usize, speed)
    }

    pub fn moving(&self) -> bool {
        self.at.moving()
    }
    pub fn advance(&mut self, now: Instant) {
        // (by a pixel in every picture at the least: it does not creep to its place)
        self.at.advance_evenly(now, &self.by, 30.0 / WIDE);
        self.over.take_if(|_| !self.at.moving() && self.held.is_none());
    }

    /// The page at the left, the one at its right, and how far it has gone from the one to the other. Past an end it is less
    /// than 0, or more than 0 with nothing at the right.
    pub fn pair(&self) -> (usize, Option<usize>, f32) {
        if let Some((a, b)) = self.over {
            let x = (self.at.value - a as f32) / (b - a) as f32;
            return if x <= 0.0 { (a, None, 0.0) } else if x >= 1.0 { (b, None, 0.0) } else { (a, Some(b), x) };
        }
        let left = self.at.value.floor().clamp(0.0, self.last());
        let x = self.at.value - left;
        (left as usize, (x > 0.0 && left < self.last()).then_some(left as usize + 1), x)
    }
    /// How far down the page is that is to be seen; between two, between theirs.
    pub fn down(&self) -> f32 {
        let (left, right, x) = self.pair();
        let of = |n: usize| self.lists[n].shown();
        right.map_or(of(left), |r| of(left) + (of(r) - of(left)) * x)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn rests(s: &mut Strip) -> f32 {
        let mut now = crate::frame::time();
        let from = s.goal() as f32;
        let mut most: f32 = 0.0;
        for _ in 0..120 {
            now += Duration::from_micros(16_667);
            s.advance(now);
            most = most.max((s.at() - from).abs());
        }
        assert!(!s.moving(), "at rest within two seconds");
        assert_eq!(s.at(), s.goal() as f32);
        most
    }

    #[test]
    fn a_finger_pushes_it_one_to_one_and_it_settles_by_distance_or_speed() {
        let mut s = Strip::new(4, 732.0);
        s.grab();
        s.pull(-90.0);
        assert_eq!((s.at(), s.pair()), (0.25, (0, Some(1), 0.25)));
        assert!(!s.let_go(0.0), "not half way, not thrown: back");
        rests(&mut s);
        s.grab();
        s.pull(-200.0);
        assert!(s.let_go(0.0) && s.goal() == 1);
        assert!(rests(&mut s) < 0.5, "never past its place");
        // thrown, a short way is enough, and never more than one page
        s.grab();
        s.pull(-40.0);
        assert!(s.let_go(-900.0) && s.goal() == 2);
        // caught on its way it goes on from where it is
        s.advance(crate::frame::time() + Duration::from_millis(60));
        let at = s.at();
        assert!(at > 1.1 && at < 2.0, "{at}");
        s.grab();
        assert_eq!(s.at(), at);
        s.pull(36.0);
        assert!((s.at() - at + 0.1).abs() < 1e-5);
        s.let_go(5000.0);
        assert_eq!(s.goal(), at.round() as usize - 1, "one page from where it was taken, however fast");
        rests(&mut s);
    }

    #[test]
    fn past_its_ends_it_gives_a_little_and_comes_back() {
        let mut s = Strip::new(2, 732.0);
        s.grab();
        s.pull(100.0);
        assert!((s.at() + 100.0 / 360.0 * GIVES).abs() < 1e-5);
        assert_eq!((s.pair().0, s.pair().1), (0, None));
        s.let_go(2000.0);
        assert_eq!(s.goal(), 0);
        rests(&mut s);
        s.put(1);
        s.grab();
        s.pull(-100.0);
        assert!(s.at() > 1.0 && s.pair().0 == 1 && s.pair().1.is_none());
        s.let_go(-3000.0);
        assert_eq!(s.goal(), 1);
        rests(&mut s);
    }

    #[test]
    fn each_page_keeps_its_place_and_what_stands_over_them_goes_from_one_to_the_other() {
        let mut s = Strip::new(4, 732.0);
        for l in &mut s.lists {
            l.resize(732.0, 900.0);
        }
        s.lists[0].set(200.0);
        s.lists[1].set(40.0);
        assert_eq!(s.down(), 200.0);
        s.grab();
        s.pull(-180.0);
        assert_eq!(s.down(), 120.0);
        s.let_go(0.0);
        assert!(s.go(3) && !s.go(3));
        rests(&mut s);
        assert_eq!((s.lists[0].offset(), s.lists[1].offset(), s.list().offset()), (200.0, 40.0, 0.0));
    }

    /// (The OS Store, whose kinds are chosen in a bar that goes again: a page far off comes as the one beside it does, and three pages do not run past.)
    #[test]
    fn one_that_leaps_has_only_the_two_beside_each_other() {
        let mut s = Strip::new(6, 732.0).leaping();
        assert!(s.go(4));
        let mut now = crate::frame::time();
        let mut last = 0.0;
        for _ in 0..120 {
            now += Duration::from_micros(16_667);
            s.advance(now);
            let (left, right, x) = s.pair();
            assert!((left, right) == (0, Some(4)) || right.is_none() && x == 0.0 && (left == 0 || left == 4), "{:?}", s.pair());
            let x = if left == 4 { 1.0 } else { x };
            assert!(x >= last && x - last < 0.2, "evenly: {last} {x}");
            last = x;
        }
        assert_eq!((s.at(), s.pair(), s.moving()), (4.0, (4, None, 0.0), false));
        // beside each other they are as ever
        s.go(3);
        now += Duration::from_millis(60);
        s.advance(now);
        assert_eq!(s.pair().0, 3);
        // turned round on its way it comes back between the same two; taken by a finger it goes with that, one to one
        s.put(5);
        s.go(1);
        now = crate::frame::time() + Duration::from_millis(120);
        s.advance(now);
        assert!(s.go(5) && s.pair().1 == Some(5), "{:?}", s.pair());
        let x = s.pair().2;
        s.grab();
        s.pull(-36.0);
        assert!((s.pair().2 - (x + 0.1).min(1.0)).abs() < 1e-3, "{x} {:?}", s.pair());
        s.let_go(4000.0);
        assert_eq!(s.goal(), 1);
        rests(&mut s);
    }
}
