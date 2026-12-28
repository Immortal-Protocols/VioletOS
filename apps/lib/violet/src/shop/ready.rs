//! The page under the one in front as a picture, drawn while nothing moves. A finger may swipe a page back from anywhere (turn.rs `Edge`), and
//! whether it does is known only once it goes clearly across: then the page under it is to be there in that very frame, and a finger that
//! scrolled or tapped is to have cost nothing. (The page in front is on the glass already: it is copied from there.)
use crate::{Canvas, Rect};

/// It is drawn in so many bands, one a turn: a finger that comes meanwhile waits for one of them at the most.
const BANDS: i32 = 8;

/// `K` is all that says how the page looks: which one it is, how far down, as of when.
pub struct Ready<K> {
    what: Option<K>,
    bands: i32,
}
impl<K> Default for Ready<K> {
    fn default() -> Self {
        Ready { what: None, bands: 0 }
    }
}

impl<K: PartialEq> Ready<K> {
    /// A band more of `what`, drawn within what the canvas is clipped to. False: all of it was there.
    pub fn more(&mut self, to: &mut Canvas, what: K, draw: impl FnOnce(&mut Canvas)) -> bool {
        self.is_of(what);
        self.until(to, self.bands + 1, draw)
    }
    /// The picture is wanted now: what of it is not there yet is drawn. False: all of it was.
    pub fn whole(&mut self, to: &mut Canvas, what: K, draw: impl FnOnce(&mut Canvas)) -> bool {
        self.is_of(what);
        self.until(to, BANDS, draw)
    }
    /// All of `what` is there.
    pub fn has(&self, what: &K) -> bool {
        self.bands == BANDS && self.what.as_ref() == Some(what)
    }
    /// Something else was drawn on that canvas.
    pub fn gone(&mut self) {
        self.what = None;
    }
    fn is_of(&mut self, what: K) {
        if self.what.as_ref() != Some(&what) {
            (self.what, self.bands) = (Some(what), 0);
        }
    }
    fn until(&mut self, to: &mut Canvas, bands: i32, draw: impl FnOnce(&mut Canvas)) -> bool {
        let bands = bands.min(BANDS);
        if self.bands >= bands {
            return false;
        }
        let high = (crate::H as i32 + BANDS - 1) / BANDS;
        to.set_clip(Rect::new(0, self.bands * high, crate::W as i32, bands * high));
        draw(to);
        to.reset_clip();
        self.bands = bands;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Drawn band by band it is the picture drawn at once; what is there is not drawn again; another page, or the same one further down, is.
    #[test]
    fn a_page_is_drawn_ahead_band_by_band() {
        let mut c = Canvas::new(crate::W, crate::H);
        let paint = |c: &mut Canvas, tone: u32| c.fill(c.bounds(), tone);
        let mut r = Ready::default();
        let mut turns = 0;
        while r.more(&mut c, ("apps", 0), |c| paint(c, 0xFF11_2233)) {
            turns += 1;
            assert_eq!(c.px.iter().filter(|p| **p == 0xFF11_2233).count(), crate::W * 200 * turns, "a band a turn");
        }
        assert_eq!((turns, r.has(&("apps", 0)), r.has(&("apps", 1))), (8, true, false));
        assert!(!r.whole(&mut c, ("apps", 0), |_| panic!("it is there")));
        // a finger came when three bands of the next one were there: the rest at once, and only the rest
        for _ in 0..3 {
            assert!(r.more(&mut c, ("apps", 40), |c| paint(c, 0xFF44_5566)));
        }
        assert!(r.whole(&mut c, ("apps", 40), |c| paint(c, 0xFF77_8899)));
        assert_eq!((c.px[0], c.px[crate::W * 600 - 1], c.px[crate::W * 600], c.px[crate::W * crate::H - 1]), (0xFF44_5566, 0xFF44_5566, 0xFF77_8899, 0xFF77_8899));
        r.gone();
        assert!(r.more(&mut c, ("apps", 40), |_| ()), "somebody else drew there");
        assert_eq!(c.clip().y1, crate::H as i32);
    }
}
