//! A page with something in front of it, a box that asks, a menu, a card: a shade lies on it, all of it alike, and it is as dark as what is in front of it is there.
//!
//! (Until version 23 it went out of focus as well. The owner, 28 December, of the four ways beside each other: "that is better: only a shade", and of the phone: "the blurred background is too much".) So the
//! page stays what it is: every line on it can still be read, nothing on it moves, and a picture of the way costs one pass over the glass.
use crate::canvas::{blend_slice_w, copy_u32};
use crate::{Canvas, Color, Rect};

/// What a page loses of its light under what lies on it: a light one, and a dark one.
pub const UNDER: (f32, f32) = (0.20, 0.45);
/// The same behind something black on a light page, which needs no more to be told from it.
const BEHIND_BLACK: f32 = 0.12;
const BLACK: Color = 0xff00_0000;

/// The shade on a page.
pub struct Afar {
    by: f32,
}

/// An application has put a box or a sheet over its page: `cv` holds that as it stands, `much` of what comes over it is there (0 to 1).
pub fn over(cv: &mut Canvas, much: f32) {
    Afar { by: if super::look::dark() { UNDER.1 } else { UNDER.0 } }.over(cv, much);
}

impl Afar {
    /// Behind something black.
    pub fn of() -> Afar {
        Afar { by: if super::look::dark() { UNDER.1 } else { BEHIND_BLACK } }
    }
    /// `by`: what a white page loses of its light, 0 to 1.
    pub fn darker(by: f32) -> Afar {
        Afar { by: by.clamp(0.0, 1.0) }
    }
    fn own(&self, much: f32) -> u32 {
        (self.by * much.clamp(0.0, 1.0) * 256.0).round() as u32
    }
    /// `page` with `much` of the shade on it (0 to 1), onto `out` within `area`.
    pub fn lay(&self, page: &Canvas, out: &mut Canvas, area: Rect, much: f32) {
        let area = area.intersect(out.bounds()).intersect(page.bounds());
        if area.is_empty() {
            return;
        }
        let (a, b, own) = (area.x0 as usize, area.x1 as usize, self.own(much));
        for y in area.y0 as usize..area.y1 as usize {
            let to = &mut out.px[y * out.w..][a..b];
            copy_u32(to, &page.px[y * page.w..][a..b]);
            if own > 0 {
                blend_slice_w(to, BLACK, own);
            }
        }
    }
    /// `cv` holds the page: `much` of the shade onto that, where it may be drawn on.
    pub fn over(&self, cv: &mut Canvas, much: f32) {
        let (area, own) = (cv.clip().intersect(cv.bounds()), self.own(much));
        if own == 0 || area.is_empty() {
            return;
        }
        for y in area.y0 as usize..area.y1 as usize {
            let w = cv.w;
            blend_slice_w(&mut cv.px[y * w..][area.x0 as usize..area.x1 as usize], BLACK, own);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> Canvas {
        let mut c = Canvas::new(64, 40);
        c.fill(c.bounds(), 0xFFFF_FFFF);
        c.fill(Rect::new(0, 0, 32, 40), 0xFF00_0000);
        c
    }

    /// The whole of it alike and evenly on its way; what is black stays black, and each line stays where it is.
    #[test]
    fn it_is_a_shade_and_nothing_else() {
        let page = page();
        let mut was = 256;
        for i in 0..=20 {
            let mut out = Canvas::new(64, 40);
            Afar::darker(UNDER.0).lay(&page, &mut out, page.bounds(), i as f32 / 20.0);
            let (black, white) = (out.get(31, 20) & 255, out.get(32, 20) & 255);
            assert!(black == 0 && white <= was && was - white <= 4, "{i}: {black} {white}");
            assert!(out.px.chunks(64).all(|r| r == &out.px[..64]));
            was = white;
            let mut over = Canvas::new(64, 40);
            over.copy_rows(&page, 0, 40);
            Afar::darker(UNDER.0).over(&mut over, i as f32 / 20.0);
            assert!(over.px[..] == out.px[..], "laid over it or drawn with it, it is the same");
        }
        assert!((203..=205).contains(&was), "{was}");
    }

    /// Only where it may be drawn on.
    #[test]
    fn a_part_is_the_whole_there() {
        let mut out = page();
        out.set_clip(Rect::new(40, 10, 50, 20));
        Afar::darker(0.5).over(&mut out, 1.0);
        assert!(out.get(39, 15) & 255 == 255 && out.get(40, 9) & 255 == 255 && out.get(45, 15) & 255 == 128);
    }
}
