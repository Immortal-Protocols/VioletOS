//! A page with something in front of it that somebody opened, or that has to be answered before one goes on, a box that asks, a menu, the control center, Violet at the thumb: a shade lies on it, all of it alike. **One shade for all of them**,
//! and `shade.rs` is the one place that says how deep it is, for Display's own questions as well. (What comes by itself, a message or an update at the top, leaves the page as it is.)
//!
//! (Until version 23 it went out of focus as well. The owner, 28 December, of the four ways beside each other: "that is better: only a shade", and of the phone: "the blurred background is too much"; and of what was left of it behind the
//! control center, at night: "I actually think I don't want to blur anything ... just darken the background, like when you click the bottom agent button".) So the page stays what it is: every line on it can still be read, nothing on it
//! moves, and a picture of the way costs one pass over the glass. (Whoever wants it out of focus has that from the OS Store: apps/open/topedge/src/see.rs.)
use crate::canvas::{blend_slice_w, copy_u32};
use crate::{Canvas, Color, Rect};

/// What a page loses of its light under what lies on it: a light one, and a dark one.
pub use super::shade::UNDER;
const BLACK: Color = 0xff00_0000;

/// What a page loses, a dark one (`night`) or a light one.
pub fn takes(night: bool) -> f32 {
    if night { UNDER.1 } else { UNDER.0 }
}
/// What of its light it keeps, of 256, when so much of what comes over it is there (0 to 1): for whoever does not draw the page (the top edge says it to the system).
pub fn keeps(much: f32, night: bool) -> i32 {
    256 - (256.0 * takes(night) * much.clamp(0.0, 1.0)).round() as i32
}

/// The shade on a page.
pub struct Afar {
    by: f32,
}

/// An application has put a box or a sheet over its page: `cv` holds that as it stands, `much` of what comes over it is there (0 to 1).
pub fn over(cv: &mut Canvas, much: f32) {
    Afar { by: takes(super::look::dark()) }.over(cv, much);
}

impl Afar {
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
mod tests;
