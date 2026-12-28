//! The head of a page (its round keys, its name, a field under them) that goes away with what scrolls and comes back as soon as one scrolls up, wherever on the page one is. (The owner, 28 December, of the OS Store:
//! "dont like that being sticky, it should just reappear when scrolling up".)
//!
//! It has the finger one to one both ways: so far as the page goes up it goes up, until none of it is left, and so far as the page comes down it comes down, until all of it is there. At the very top the two are one
//! piece, past the page's start too. Let go half way it goes on to the nearer side: by itself, or where it is still the page's own first part together with the page, so that nothing opens between them. What comes back
//! from past the page's end by itself brings no head.
use crate::faceplate::{scroll::Scroller, spring::Motion, tokens::spring, SCALE};
use std::time::Instant;

/// Slower than this (points a second) it does not come to its place: a pixel a picture.
const LEAST: f32 = 30.0;
/// So far a finger that turns round goes before a head that is all away, or all there, sets off. (A page is where the finger is thought to be in its picture: one that stops all at once has it back by a point or two, and a
/// strip of the head looked out for that.)
const SLACK: f32 = 4.0;

#[derive(Clone, Debug, Default)]
pub struct Head {
    /// So much of it is out of sight; less than nothing: it is pulled down with the page.
    up: f32,
    /// How far down the page was then.
    seen: f32,
    /// How much of `SLACK` a finger that turned has used up.
    slack: f32,
    /// How far the page went in its last picture, the way it was going: a finger that stops all at once was thought to go on for a moment, and is taken back by no more than three quarters of that.
    ran: f32,
    /// On its way to a side, and whether the page goes with it.
    way: Motion,
    along: bool,
}

impl Head {
    /// So much of it is out of sight, on whole pixels as the page is.
    pub fn up(&self) -> f32 {
        (self.up * SCALE).round() / SCALE
    }
    /// It is on its way to a side.
    pub fn moving(&self) -> bool {
        self.way.moving()
    }
    /// One frame, after the page's own (`list`, which scrolls by `max` at most). The head is `high`; `rests`: no finger has the page and it does not run on by itself; `still`: nothing moves by itself for this person.
    /// True: it stands elsewhere now, or the page does.
    pub fn follow(&mut self, list: &mut Scroller, max: f32, high: f32, rests: bool, still: bool, now: Instant) -> bool {
        let was = (self.up(), list.shown());
        let at = list.offset().min(max);
        let mut by = at - self.seen;
        // (it stopped all at once: it is taken back, and has not turned)
        let ran = std::mem::replace(&mut self.ran, by);
        if self.up >= high && by < 0.0 && ran > 0.0 {
            by += by.abs().min(0.75 * ran);
        }
        if self.up >= high && by < 0.0 || self.up <= 0.0 && by > 0.0 && self.seen > 0.0 {
            let takes = by.abs().min(SLACK - self.slack);
            self.slack += takes;
            by -= takes.copysign(by);
        } else if by != 0.0 {
            self.slack = 0.0;
        }
        self.up = (self.up + by).clamp(0.0, high).min(at);
        self.seen = at;
        if !rests {
            self.way.set(self.up);
        } else if self.way.moving() {
            self.way.advance_evenly(now, &spring::MOVE, LEAST);
            self.goes(list);
        } else if let Some((to, along)) = self.side(at, max, high) {
            self.along = along;
            if still {
                self.way.set(to);
                self.goes(list);
            } else {
                self.way.set(self.up);
                self.way.aim_at(to, now);
            }
        }
        (self.up(), list.shown()) != was
    }
    fn goes(&mut self, list: &mut Scroller) {
        self.up = self.way.value;
        if self.along {
            list.set(self.up);
            self.seen = self.up;
        }
    }
    /// Where it goes from half way, and whether the page goes with it.
    fn side(&self, at: f32, max: f32, high: f32) -> Option<(f32, bool)> {
        if self.up <= 0.0 || self.up >= high {
            return None;
        }
        let near = |most: f32| if self.up * 2.0 < most { 0.0 } else { most };
        if at >= high {
            return Some((near(high), false));
        }
        // (it is the page's first part still. A page that ends before all of its head is gone stays at its end)
        if self.up >= at - 0.5 {
            return Some((near(high.min(max)), true)).filter(|to| (to.0 - at).abs() > 0.01);
        }
        Some((0.0, false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const HIGH: f32 = 140.0;
    struct Page {
        list: Scroller,
        head: Head,
        max: f32,
        now: Instant,
    }
    impl Page {
        fn new(max: f32) -> Page {
            Page { list: Scroller::new(800.0, max), head: Head::default(), max, now: Instant::now() }
        }
        /// The finger has it there.
        /// (A finger stands for a picture before it turns; one that stops all at once is `stops`.)
        fn at(&mut self, off: f32) -> f32 {
            self.head.follow(&mut self.list, self.max, HIGH, false, false, self.now);
            self.stops(off)
        }
        fn stops(&mut self, off: f32) -> f32 {
            self.list.set(off);
            self.head.follow(&mut self.list, self.max, HIGH, false, false, self.now);
            self.head.up()
        }
        /// Nobody has it: every frame until it rests.
        fn rests(&mut self) -> Vec<[f32; 2]> {
            let mut all = Vec::new();
            loop {
                self.now += Duration::from_micros(16_667);
                self.head.follow(&mut self.list, self.max, HIGH, true, false, self.now);
                all.push([self.head.up(), self.list.shown()]);
                if !self.head.moving() {
                    return all;
                }
                assert!(all.len() < 60, "it comes to rest: {all:?}");
            }
        }
    }

    #[test]
    fn it_goes_with_the_page_and_comes_back_from_anywhere() {
        let mut p = Page::new(3000.0);
        assert_eq!([10.0, 60.0, 140.0, 141.0, 900.0].map(|o| p.at(o)), [10.0, 60.0, 140.0, 140.0, 140.0], "one to one, and then it is away");
        assert_eq!([899.0, 850.0, 760.0, 700.0].map(|o| p.at(o)), [140.0, 94.0, 4.0, 0.0], "up again it comes with the finger, after the first 4 points, and stops when it is whole");
        assert_eq!([720.0, 710.0, 2990.0].map(|o| p.at(o)), [16.0, 6.0, 140.0]);
        // past the end of the page, and back from there by itself
        assert_eq!([3000.0, 3080.0, 3020.0, 3000.0].map(|o| p.at(o)), [140.0; 4]);
        assert_eq!([2990.0, 0.0, -30.0, 0.0].map(|o| p.at(o)), [134.0, 0.0, -30.0, 0.0], "at the top it is a part of the page, past its start too");
    }

    #[test]
    fn let_go_half_way_it_goes_to_the_nearer_side() {
        for (back, to) in [(40.0, HIGH), (100.0, 0.0)] {
            let mut p = Page::new(3000.0);
            (p.at(900.0), p.at(900.0 - back));
            let way = p.rests();
            assert_eq!(way.last(), Some(&[to, 900.0 - back]), "the page stays");
            assert!(way.windows(2).all(|w| (w[1][0] - w[0][0]) * (to - (HIGH - back)) >= 0.0), "never back: {way:?}");
            // (it slows down for its last pixels, and never stands for two pictures before it is there)
            let mut steps: Vec<bool> = way.windows(2).skip(2).map(|w| w[0][0] != w[1][0]).collect();
            while steps.pop_if(|s| !*s).is_some() {}
            assert!(steps.windows(2).all(|w| w[0] || w[1]), "it comes to rest evenly: {way:?}");
        }
        // it is the page's own first part: both go
        for (off, to) in [(30.0, 0.0), (110.0, HIGH)] {
            let mut p = Page::new(3000.0);
            p.at(off);
            assert!(p.rests().iter().all(|w| w[0] == w[1]), "nothing opens between them");
            assert_eq!((p.head.up(), p.list.shown()), (to, to));
        }
        // a page a little longer than the glass: one can be at its end
        let mut p = Page::new(50.0);
        p.at(50.0);
        assert_eq!(p.rests(), [[50.0, 50.0]]);
        p.at(20.0);
        assert_eq!(p.rests().last(), Some(&[0.0, 0.0]));
    }

    /// A finger that stops all at once was thought to go on for one picture, and is taken back: that brings no head. (28 December: a strip of it came, as wide as the page had been fast.)
    #[test]
    fn a_finger_that_stops_has_not_turned() {
        let mut p = Page::new(3000.0);
        assert_eq!([300.0, 325.0, 350.0, 334.5, 334.5, 334.5].map(|o| p.stops(o)), [140.0; 6]);
        assert_eq!([330.5, 320.5, 310.5].map(|o| p.stops(o)), [140.0, 130.0, 120.0], "and turned after that it comes as ever");
    }

    #[test]
    fn a_finger_catches_it_and_a_page_put_elsewhere_has_all_of_it() {
        let mut p = Page::new(3000.0);
        (p.at(900.0), p.at(840.0));
        for _ in 0..4 {
            p.now += Duration::from_micros(16_667);
            p.head.follow(&mut p.list, p.max, HIGH, true, false, p.now);
        }
        let there = p.head.up();
        assert!(there > 80.0 && there < HIGH && p.head.moving(), "{there}");
        assert_eq!((p.at(840.0), p.head.moving(), p.at(830.0)), (there, false, there - 10.0), "from where it is");
        assert_eq!(p.at(0.0), 0.0);
        // for somebody who wants nothing to move it is there at once
        (p.at(900.0), p.at(800.0));
        assert!(p.head.follow(&mut p.list, 3000.0, HIGH, true, true, p.now) && p.head.up() == 0.0 && !p.head.moving());
    }
}
