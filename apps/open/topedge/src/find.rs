//! The search, from the control center to Home (28 December 2026, the owner: "pulling down the control center and selecting the search bar: that transition is not smooth yet and has some glitches and rigid transitions").
//!
//! What there was, picture by picture: the field went out of focus where it stood and was gone, and four pictures later another one, larger, came down from the glass's edge; the page behind stood still for six pictures and was
//! two thirds further in the next one; the keyboard and what was found were there twice (what makes a page soft is a picture of it that is up to eight old, runtime/open/fog.rs); and the black's hill ran over the new field's words.
//!
//! **The field stays, and leads.** It is one field from the first picture to the last. Touched, it goes to where Home has its own, as wide and as high as that, sharp all the way, on the black; and everything else gives way to it on the
//! same spring: what stood round it, and what was soft of the page behind (`gives`). Only when nothing of the page is soft any more Home is asked for its search (`Finds::asks`), so there is no old picture of it to be seen. Home opens it in its
//! place, under the black (apps/open/home/src/pull.rs `under_the_edge`), the keyboard with it, and says that it is there; then the black goes up. Its field lies under this one to the pixel, so the black's edge, as it passes, only
//! uncovers the one and takes away the other: dark on the black, light on the page, whatever the page wears. No picture is handed over, and nothing is set anew.
//!
//! In front of an application the same: Home comes first, the application goes into its tile, and the black stands with the field in it until Home has its search. Caught by a finger it goes back the way it came, as fast as it was.
//!
//! One spring for all of it, `GOES`, with three poles (faceplate/spring.rs): it sets off from nothing, for the finger has left the field, and lands without a creep. What gives way is a curve over that spring's own progress and not over a time: it
//! is out of the way before the field is half there, and slows down into nothing (`gives`).
use crate::{draw::BLACK, panel, signs};
use violet::{
    faceplate::{
        self as fp,
        branch::{Liquid, Part},
        carried::Mask,
        dark, kit,
        spring::{spring, Motion},
        studio,
        tokens::{device, layout, Spring},
        Typography, SCALE,
    },
    Canvas, Color, Rect,
};

const GOES: Spring = spring(0.34, 1.0);
/// By so much of its way all that stood round it has gone.
const GONE_BY: f32 = 0.56;
/// So deep the black stands while only the field is in it: 14 under that, and the hill's tongue.
pub const HEAD: f32 = 40.0 + studio::SEARCH_H + 14.0 + 54.0;
/// Home answers within a few pictures, or, where an application has to go first, within half a second. If it never does, the black goes up all the same after so long.
const WAITS: f64 = 1.2;
const QUIET: f64 = 0.2;
/// What Home's field says, and how much of that the one here says: the rest comes with the way.
const SAYS: (&str, &str) = ("Search or ask", "Search");

/// Where Home has its field (points): the measures of every field on the phone (bento.rs `field`).
fn homes() -> [f32; 4] {
    [layout::MARGIN, device::HANDSET.safe_top + layout::SEAM, 360.0 - 2.0 * layout::MARGIN, studio::SEARCH_H]
}

/// Where it is on that way.
#[derive(Default)]
pub struct Finds {
    /// How far the field is, and how far everything else has given way.
    way: Motion,
    rest: Motion,
    asked: bool,
    has: bool,
    /// Until when it waits for Home. None: Home is there, or nobody is on the way.
    waits: Option<f64>,
}
impl Finds {
    /// The field was touched. `narrow`: the black is no wider than what stands in it (the slim one), so the field gets wider only as Home's comes out beside it.
    pub fn begins(&mut self, now: f64, narrow: bool) {
        (self.asked, self.has, self.waits) = (false, false, Some(now + WAITS));
        self.rest.aim(1.0);
        if !narrow {
            self.way.aim(1.0);
        }
    }
    pub fn is(&self) -> bool {
        self.rest.target > 0.0 || self.rest.value > 0.0 || self.way.value > 0.0
    }
    /// It is on its way to Home, and nobody has had it back.
    pub fn goes(&self) -> bool {
        self.rest.target > 0.0
    }
    pub fn moving(&self) -> bool {
        self.way.moving() || self.rest.moving()
    }
    /// How much there still is of what stands round it, 0 to 1.
    pub fn gives(&self) -> f32 {
        self.soft().powi(2)
    }
    /// How far the field is (for a test).
    #[cfg(test)]
    pub fn way(&self) -> f32 {
        self.way.value
    }
    /// How far out of focus the page still is, of what it was. (Straight along the spring: what is hardly soft any more looks clear already, and by the other curve it was clear within three pictures.)
    pub fn soft(&self) -> f32 {
        (1.0 - self.rest.value / GONE_BY).clamp(0.0, 1.0)
    }
    /// Now Home is to be asked, once: nothing of the page is soft any more. `tells`: it will say that it has its search (there was room at its foot until then: `top foot`); else it is given a moment.
    pub fn asks(&mut self, tells: bool, now: f64) -> bool {
        let asks = self.waits.is_some() && self.gives() == 0.0 && !std::mem::replace(&mut self.asked, true);
        if asks && !tells {
            self.waits = Some(now + QUIET);
        }
        asks
    }
    /// Home says that it has its search.
    pub fn home_has_it(&mut self) {
        self.has = self.asked;
    }
    /// It has, or is not waited for any longer: the black may go up. True once.
    pub fn there(&mut self, now: f64) -> bool {
        let there = self.waits.is_some_and(|until| self.has || now >= until);
        if there {
            self.waits = None;
            self.way.aim(1.0);
        }
        there
    }
    pub fn due(&self) -> Option<f64> {
        self.waits
    }
    /// A finger has the black again: it all goes back, from where it is and as fast as it goes.
    pub fn back(&mut self) {
        self.waits = None;
        for m in [&mut self.way, &mut self.rest].into_iter().filter(|m| m.target != 0.0) {
            m.aim(0.0);
        }
    }
    /// The black is gone.
    pub fn over(&mut self) {
        *self = Finds::default();
    }
    pub fn step(&mut self, dt: f32) {
        self.way.step(dt, &GOES, 0.0004);
        self.rest.step(dt, &GOES, 0.0004);
    }
}

/// Its picture: the sign and the words once each, where they stand in Home, to be carried from where they stand here.
pub struct Field {
    signs: [Mask; 2],
    words: [Mask; 2],
    cv: Canvas,
    at: Rect,
}
impl Field {
    pub fn new(f: &Typography) -> Field {
        let [x, y, w, h] = homes();
        let (sign, style) = ((x + kit::SIGN_IN, y + (h - kit::SIGN) / 2.0), studio::text_style());
        let (left, top) = (x + 8.0 + kit::SIGN_IN + kit::SIGN, y + (h - style.line) / 2.0);
        let of = |x: f32, y: f32, w: f32, h: f32, draw: &dyn Fn(&mut Canvas, f32, f32)| Mask::of(fp::bounds(x, y, w, h), |cv, dx, dy| draw(cv, dx as f32 / SCALE, dy as f32 / SCALE));
        let signs = [
            of(sign.0 - 1.0, sign.1 - 1.0, kit::SIGN + 2.0, kit::SIGN + 2.0, &|cv, dx, dy| signs::draw(cv, "search", sign.0 + dx, sign.1 + dy, kit::SIGN, 1.8, dark::WHITE, 0.0)),
            of(sign.0 - 1.0, sign.1 - 1.0, kit::SIGN + 2.0, kit::SIGN + 2.0, &|cv, dx, dy| violet::shop::parts::icon(cv, "search", sign.0 + dx, sign.1 + dy, kit::SIGN, 1.6, dark::WHITE)),
        ];
        // (all of the words as Home sets them, cut between two of them: the first is there from the beginning)
        let cut = left + f.width(style, SAYS.1) + 1.0;
        let end = left + f.width(style, SAYS.0) + 2.0;
        let words = [(left - 1.0, cut), (cut, end)].map(|(a, b)| of(a, top - 2.0, b - a, style.line + 4.0, &|cv, dx, dy| f.label(cv, style, SAYS.0, left + dx, top + dy, dark::WHITE)));
        let at = fp::bounds(x, y, w, h);
        Field { signs, words, cv: Canvas::new(violet::W, at.y1 as usize + 2), at: Rect::new(0, 0, 0, 0) }
    }
    /// Draw it as it is now: it sets off from `from` (its place in the control center, as a finger has left it) in the tone `tile`. What of the glass is another now (device pixels).
    pub fn draw(&mut self, s: &Finds, from: [f32; 4], tile: Color, ink: [Color; 2]) -> Rect {
        let k = s.way.value.clamp(0.0, 1.0);
        let mut to = homes();
        to.iter_mut().zip(from).for_each(|(to, from)| *to = from + (*to - from) * k);
        let [x, y, w, h] = to;
        let was = self.at;
        self.at = Rect::new(((x - 1.0) * SCALE).floor() as i32, ((y - 1.0) * SCALE).floor() as i32, ((x + w + 1.0) * SCALE).ceil() as i32, ((y + h + 1.0) * SCALE).ceil() as i32).intersect(self.cv.bounds());
        self.cv.fill(self.at, BLACK);
        // (its sides lie between two pixels on the way)
        Liquid::new(Part::pill_bent(x + w / 2.0, y + h / 2.0, w, h, h / 2.0, 2.0), 1.0).draw(&mut self.cv, tile, 0, 0);
        let by = [(from[0] + panel::FIND_IN - homes()[0] - kit::SIGN_IN) * (1.0 - k) * SCALE, (from[1] + from[3] / 2.0 - homes()[1] - homes()[3] / 2.0) * (1.0 - k) * SCALE];
        self.signs[0].lay(&mut self.cv, by, 1.0 - k, ink[0]);
        self.signs[1].lay(&mut self.cv, by, k, ink[0]);
        self.words[0].lay(&mut self.cv, by, 1.0, ink[1]);
        self.words[1].lay(&mut self.cv, by, k * k, ink[1]);
        if was.is_empty() { self.at } else { was.union(self.at) }
    }
    /// Where it was drawn last (device pixels).
    pub fn at(&self) -> Rect {
        self.at
    }
    /// It lies on the black, as much of it as there is of that.
    pub fn lay(&self, out: &mut [Color], r: Rect) {
        let on = self.at.intersect(r);
        for y in on.y0..on.y1 {
            let (a, b) = ((y * 720 + on.x0) as usize, (y * 720 + on.x1) as usize);
            let from = (y as usize * self.cv.w) + on.x0 as usize;
            for (d, &s) in out[a..b].iter_mut().zip(&self.cv.px[from..]) {
                *d = match *d >> 24 {
                    0 => *d,
                    255 => s | BLACK,
                    c => {
                        let rb = ((s & 0x00ff_00ff) * c + 0x0080_0080 >> 8) & 0x00ff_00ff;
                        let g = ((s & 0x0000_ff00) * c + 0x8000 >> 8) & 0x0000_ff00;
                        c << 24 | rb | g
                    }
                };
            }
        }
    }
}
