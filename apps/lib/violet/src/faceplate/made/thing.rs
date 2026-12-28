//! What it is in the end: the tile of an application, in the grey every tile has and with its own sign in it; or the phone.
use super::*;
use crate::{
    faceplate::{bounds as st_rect, initial},
    Rect,
};

/// (s) The shape gets clear in this; then the sign begins to draw itself; and after so long all of it stands.
pub(super) const COMES: f32 = 0.34;
const SIGN_AFTER: f32 = 0.16;
/// So much of the tile is its sign.
const SIGN: f32 = 0.5;
/// The body of a phone (shop/pics.rs).
const BODY: Color = 0xff00_0000;
const BODY_IN_THE_DARK: Color = 0xff3a_3a3a;
pub const STANDS: f32 = SIGN_AFTER + initial::DRAWS + 0.05;

/// What it becomes: in which grey, and which sign stands in it (`initial::of_app`); none in a phone.
#[derive(Clone, Debug, PartialEq)]
pub struct Thing {
    pub fill: Color,
    pub sign: String,
}
impl Thing {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw(&self, cv: &mut Canvas, what: What, (cx, cy): (f32, f32), (w, h): (f32, f32), t: f32, ink: Color, there: f32) {
        let seen = there * if t.is_infinite() { 1. } else { smooth(0., COMES, t) };
        if seen < 0.004 {
            return;
        }
        // (its ink is as much there as it is)
        let (x, y) = (cx - w / 2., cy - h / 2.);
        let corner = what.outline().corner(h);
        match what {
            What::App => {
                clears(cv, st_rect(x, y, w, h), seen, |cv| cv.soft_rect(st_rect(x, y, w, h), corner * SCALE, self.fill));
                // (its ink is as much there as it is)
                let (side, ink) = (w * SIGN, crate::mix(self.fill, ink, there) | 0xff00_0000);
                initial::draws_itself(cv, &self.sign, x + (w - side) / 2., y + (h - side) / 2., side, t - SIGN_AFTER, ink);
            }
            // a phone as the stores draw one: its body, and its screen with the drop at its camera
            What::Phone => clears(cv, st_rect(x, y, w, h), seen, |cv| {
                let body = if self.fill & 0xff < 0x80 { BODY_IN_THE_DARK } else { BODY };
                let edge = ((w * 0.021 + 1.) * SCALE).round() / SCALE;
                cv.soft_rect(st_rect(x, y, w, h), corner * SCALE, body);
                cv.soft_rect(st_rect(x + edge, y + edge, w - 2. * edge, h - 2. * edge), (corner - edge) * SCALE, self.fill);
                let (wide, down, clip) = (DROP.2 * h, DROP.1 * h, cv.clip());
                cv.set_clip(clip.intersect(st_rect(x, y + edge, w, h)));
                cv.round_rect(st_rect(cx - wide / 2., y, wide, down), wide / 2. * SCALE, BODY);
                cv.set_clip(clip);
            }),
            // (what is only fetched stays the line it closed to)
            What::Copy => {}
        }
    }
}
/// `draw` in `r`, of which only so much is there: all of it together, so nothing of it shines through another part.
fn clears(cv: &mut Canvas, r: Rect, seen: f32, draw: impl FnOnce(&mut Canvas)) {
    let r = r.inset(-1).intersect(cv.clip()).intersect(cv.bounds());
    let was: Vec<Color> = if seen < 0.999 { (r.y0..r.y1).flat_map(|y| (r.x0..r.x1).map(move |x| (x, y))).map(|(x, y)| cv.get(x, y)).collect() } else { Vec::new() };
    draw(cv);
    for (i, c) in was.into_iter().enumerate() {
        cv.blend(r.x0 + i as i32 % r.width(), r.y0 + i as i32 / r.width(), c | 0xff00_0000, 1. - seen);
    }
}
/// What a picture of `side` points round (cx, cy) ends with, for whoever did not see it come; so much of it is `there`.
#[allow(clippy::too_many_arguments)]
pub fn stands(cv: &mut Canvas, what: What, mid: (f32, f32), side: f32, thing: &Thing, ink: Color, there: f32) {
    thing.draw(cv, what, mid, stands_in(what, side), f32::INFINITY, ink, there);
}
