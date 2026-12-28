//! A piece of a page on its way (leaf.rs): a row that goes up because the one over it went, one that comes or goes, one that goes past others to its place.
//!
//! It is drawn as it stands, on a strip of its own, and that picture is carried: between two pixels as much of it in each as is there. So its words never go in steps, nor each for itself, and
//! the last picture of its way is the one at rest, to the bit. (faceplate::carried says why; the owner, 27 December: "before settling, icons and text shift position by a few pixels". Its own
//! pictures are for a word or a key. These are as wide as the page, ten of them at a time, and so they are laid by whole lines: 0.02 ms a row on the Mac.)
use crate::studio as s;
use std::cell::RefCell;
use violet::{
    canvas::{mix_slices, mix_toward, mix_w},
    corner::{stretch, Cut, CURVE},
    faceplate::{self as fp, studio as st, SCALE},
    Canvas, Color, Rect,
};

/// So much of its ground is on the strip over and under a piece (points): a sign may reach over its box.
const AIR: f32 = 8.0;
/// A piece that is higher is not carried but goes by whole pixels.
pub const MOST: f32 = 320.0;

thread_local! {
    /// The strip: one for all, and kept. (Fresh memory is dear on the phone, focus.rs.)
    static OWN: RefCell<Canvas> = RefCell::new(Canvas::new(violet::W, fp::px(MOST + 2.0 * AIR) as usize));
    static LINE: RefCell<Vec<Color>> = const { RefCell::new(Vec::new()) };
    static BARE: RefCell<Vec<Color>> = const { RefCell::new(Vec::new()) };
}
/// It is there before the first of them has to be on its way.
pub fn ready() {
    OWN.with_borrow_mut(|own| own.fill(own.bounds(), s::t().page));
}

/// Where a piece is on its way.
#[derive(Clone, Copy, Debug)]
pub struct Way {
    /// Its top on the glass (device pixels, between two), and how much of its light it has.
    pub top: f32,
    pub seen: f32,
    /// How much of its height there is room for (device pixels).
    pub room: f32,
    /// It is cut to its outline, a box's, with this colour round what it has on it: it lies over something, or there is not room for all of it. None: all round it is the page.
    pub cut: Option<Color>,
    /// How much is seen of what stands on that box: words come when there is room for them, never half of a line.
    pub on: f32,
}

/// As much of the glass as a piece `h` high takes, its top at `y` (points): how it was.
pub fn taken(cv: &Canvas, y: f32, h: f32) -> Vec<Color> {
    let ((x0, x1), (from, high)) = (sides(), (fp::px(y), fp::px(h)));
    let page = s::t().page;
    if from + high <= 0 || from >= cv.h as i32 || cv.w < x1 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity((x1 - x0) * high.max(0) as usize);
    for y in from..from + high {
        if (0..cv.h as i32).contains(&y) {
            out.extend_from_slice(&cv.px[y as usize * cv.w + x0..y as usize * cv.w + x1]);
        } else {
            out.resize(out.len() + x1 - x0, page);
        }
    }
    out
}
/// The page's boxes reach from here to there (device pixels).
fn sides() -> (usize, usize) {
    (fp::px(s::X) as usize, fp::px(s::X + s::W) as usize)
}

/// What `draw` draws, `h` points high with its top at the place it is given, as it stands; or, while something is left of what was there before (`was`), what is between the two. All of it where
/// `way` says.
pub fn carry(cv: &mut Canvas, h: f32, was: Option<(&[Color], f32)>, way: Way, draw: impl FnOnce(&mut Canvas, f32)) {
    let ((x0, x1), high) = (sides(), fp::px(h));
    // (only what is to be seen)
    let seen = way.seen > 0.0 && way.room >= 2.0 && way.top < cv.clip().y1 as f32 && way.top + high as f32 > cv.clip().y0 as f32 - 1.0;
    if h > MOST || high <= 0 || !seen {
        return;
    }
    OWN.with_borrow_mut(|own| {
        let air = fp::px(AIR);
        own.set_clip(Rect::new(0, 0, own.w as i32, high + 2 * air));
        own.fill(own.clip(), way.cut.unwrap_or(s::t().page));
        draw(own, AIR);
        if let Some((was, left)) = was {
            for (n, line) in was.chunks_exact(x1 - x0).take(high as usize).enumerate() {
                let at = (n + air as usize) * own.w;
                other_words(&mut own.px[at + x0..at + x1], line, left);
            }
        }
        if let Some(ground) = way.cut.filter(|_| way.on < 1.0) {
            let off = ((1.0 - way.on.clamp(0.0, 1.0)) * 256.0).round() as u32;
            (air..air + high).for_each(|y| own.blend_span_weight(y, x0 as i32, x1 as i32, ground, off));
        }
        lay(cv, own, high, way);
    });
}
/// Other words come where the old ones were: first the old ones go, then the new ones come, so they never stand over each other. What is the same in both stays as it is all the time: on the way
/// each pixel is what the one of the two has that has less ink there. `left`: how much there is of the old ones, 1 to 0.
fn other_words(now: &mut [Color], was: &[Color], left: f32) {
    let dark = s::dark();
    let less = |a: Color, b: Color| {
        let one = |s: u32| if dark { (a >> s & 255).min(b >> s & 255) } else { (a >> s & 255).max(b >> s & 255) } << s;
        0xFF00_0000 | one(16) | one(8) | one(0)
    };
    let w = |share: f32| (share.clamp(0.0, 1.0) * 256.0).round() as u32;
    BARE.with_borrow_mut(|bare| {
        bare.clear();
        bare.extend(now.iter().zip(was).map(|(a, b)| less(*a, *b)));
        if left > 0.5 { mix_slices(now, bare, was, w(2.0 * left - 1.0)) } else { mix_toward(now, bare, w(2.0 * left)) }
    });
}
/// A picture of what is not there any more (`taken`), the same way.
pub fn carry_taken(cv: &mut Canvas, h: f32, was: &[Color], way: Way) {
    carry(cv, h, Some((was, 1.0)), way, |_, _| ());
}

/// `high` rows of the strip, on the glass.
fn lay(cv: &mut Canvas, own: &Canvas, high: i32, way: Way) {
    let (clip, (x0, x1), air) = (cv.clip(), sides(), fp::px(AIR));
    // (the whole row it begins on, and how much further down it is, in 256ths)
    let all = (way.top * 256.0).round() as i32;
    let (from, down) = (all.div_euclid(256), all.rem_euclid(256) as u32);
    let (top, foot) = (all as f32 / 256.0, all as f32 / 256.0 + way.room.min(high as f32));
    let seen = (way.seen.clamp(0.0, 1.0) * 256.0).round() as u32;
    let (left, right) = (x0.max(clip.x0.max(0) as usize), x1.min(clip.x1.max(0) as usize));
    if seen == 0 || left >= right {
        return;
    }
    let bend = way.cut.map(|_| Bend::of(foot - top));
    // (cut to its outline, nothing of what is round it comes in at its first and its last row)
    let row = |n: i32| {
        let n = if bend.is_some() { n.clamp(0, high - 1) } else { n } + air;
        &own.px[n.max(0) as usize * own.w..][..own.w]
    };
    LINE.with_borrow_mut(|line| {
        line.resize(x1 - x0, 0);
        for y in from.max(clip.y0)..(foot.ceil() as i32).min(clip.y1) {
            let (n, start) = (y - from, y as usize * cv.w);
            let (a, b) = (&row(n)[x0..x1], &row(n - 1)[x0..x1]);
            // how much of this line of the glass it covers
            let cover = (y as f32 + 1.0 - top).min(1.0) * (foot - y as f32).min(1.0);
            let whole = way.room >= high as f32 || foot - y as f32 >= 1.0;
            if bend.is_none() && whole && seen == 256 {
                mix_slices(&mut cv.px[start + left..start + right], &a[left - x0..right - x0], &b[left - x0..right - x0], down);
                continue;
            }
            mix_slices(line, a, b, down);
            let to = &mut cv.px[start + left..start + right];
            let line = &line[left - x0..right - x0];
            let Some(bend) = &bend else {
                mix_toward(to, line, if whole { seen } else { (cover.max(0.0) * seen as f32) as u32 });
                continue;
            };
            let edge = bend.line((y as f32 + 0.5 - top).min(foot - y as f32 - 0.5));
            let (side, inner) = (bend.side, (edge.1 * seen + 127) / 255);
            // (its middle in one go, its two ends pixel by pixel)
            let (a, b) = ((x0 + side).clamp(left, right) - left, (x1 - side).clamp(left, right) - left);
            if a < b {
                mix_toward(&mut to[a..b], &line[a..b], inner);
            }
            for k in (0..a).chain(b.max(a)..to.len()) {
                let x = k + left - x0;
                let x = x.min(x1 - x0 - 1 - x);
                let w = (edge.0.get(x).copied().unwrap_or(255) * seen + 127) / 255;
                if w > 0 {
                    to[k] = mix_w(to[k], line[k], w);
                }
            }
        }
    });
}

/// The corners of a box so high (device pixels): the page's own, or as round as it can be.
struct Bend {
    cut: Cut,
    side: usize,
}
impl Bend {
    fn of(high: f32) -> Bend {
        let own = st::ROW_RADIUS * SCALE * stretch(CURVE);
        // (in steps of two pixels: each is worked out once, and a box that opens goes through them in a tenth of a second)
        let r = own.min((high / 4.0).floor() * 2.0);
        let side = r.ceil() as usize;
        Bend { cut: Cut::new(Rect::new(0, 0, 4 * side as i32 + 2, 4 * side as i32 + 2), r / stretch(CURVE), CURVE), side }
    }
    /// How much of each pixel from its side inwards is in it (255ths), `d` from its upper or its lower edge to the middle of the line; and of all that are further in.
    fn line(&self, d: f32) -> (Vec<u32>, u32) {
        let at = d - 0.5;
        let (first, share) = (at.floor(), at - at.floor());
        let of = |x: usize, y: f32| if y < 0.0 { 0.0 } else if y >= self.side as f32 { 255.0 } else { f32::from(self.cut.at(x as i32, y as i32)) };
        let between = |x: usize| (of(x, first) * (1.0 - share) + of(x, first + 1.0) * share).round() as u32;
        let inner = |y: f32| if y < 0.0 { 0.0 } else { 255.0 };
        ((0..self.side).map(between).collect(), (inner(first) * (1.0 - share) + inner(first + 1.0) * share).round() as u32)
    }
}

#[cfg(test)]
#[path = "carry_tests.rs"]
mod tests;
