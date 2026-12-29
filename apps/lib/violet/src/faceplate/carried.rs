//! What moves is drawn once, where it will stand, and that picture is carried there.
//!
//! The letters of a line stand on whole pixels, each for itself, and a line on whole points. Drawn anew at every place of its way it goes in steps, its letters change their distance as
//! it goes, and it takes the last pixel at once as it comes to rest. The owner, 27 December: "icons and text have at the end a weird pixel shift … this is a big problem with animations a
//! lot of times, that before settling, icons and text shift position by a few pixels."
//!
//! So: whatever is on its way to a place is drawn as it stands there, once (`Mask` for something of one colour, a word or a sign; `Picture` for anything else, a tile or a key with its
//! word). On its way that picture lies between the pixels, in each of them as much of it as is there; the nearer it comes the sharper it gets, and **where it rests it is, to the bit, what
//! drawing it there gives**. Nothing is left that could jump.
//!
//! ```ignore
//! let words = Mask::of(room, |cv, dx, dy| f.label(cv, style, "Talk", x + dx as f32 / SCALE, y + dy as f32 / SCALE, WHITE)); // once, at its place
//! words.lay(cv, [0.0, away.value * SCALE], seen, INK);                                                                     // in every picture of the way
//! ```
//!
//! A line that comes from out of focus as well: `focus::soft` for as long as it is out of focus, at its place; words do not move while they get clear.
use crate::canvas::{whole, Canvas, Color, Rect};

/// A place to draw on, and what to add there to a place on the glass. (It begins on a whole point: a line is set on whole points, and would stand a pixel beside its place else.)
fn begins(room: Rect) -> Rect {
    let even = |v: i32| v.div_euclid(2) * 2;
    Rect::new(even(room.x0), even(room.y0), room.x1, room.y1)
}
/// A distance in whole pixels, and what is over (256ths).
fn parts(v: f32) -> (i32, u32) {
    let all = (v * 256.0).round() as i32;
    (all.div_euclid(256), all.rem_euclid(256) as u32)
}

static COVERS: std::sync::OnceLock<[u8; 256]> = std::sync::OnceLock::new();

/// Something of one colour: how much of each pixel it covers.
#[derive(Clone, Default)]
pub struct Mask {
    room: Rect,
    w: usize,
    px: Vec<u8>,
}

impl Mask {
    /// What `draw` draws in white within `room` (device pixels), at the place where it rests. It gets a canvas of its own and what to add to its places there.
    pub fn of(room: Rect, draw: impl FnOnce(&mut Canvas, i32, i32)) -> Mask {
        let room = begins(room);
        if room.is_empty() {
            return Mask::default();
        }
        let mut own = Canvas::new(room.width() as usize, room.height() as usize);
        draw(&mut own, -room.x0, -room.y0);
        // (what covers so much of a pixel leaves so much white on black: asked the other way round)
        let covers = COVERS.get_or_init(|| {
            let mut one = Canvas::new(256, 1);
            one.blend_row(0, 0, &std::array::from_fn::<u8, 256, _>(|k| k as u8), 0xFFFF_FFFF);
            let mut all = [0; 256];
            (0..256).for_each(|v| all[v] = (0..256).min_by_key(|&k| (one.px[k] & 255).abs_diff(v as u32)).unwrap_or(v) as u8);
            all
        });
        Mask { room, w: own.w, px: own.px.iter().map(|p| covers[(p & 255) as usize]).collect() }
    }
    pub fn room(&self) -> Rect {
        self.room
    }
    /// Its dots, so many in a row and so many rows, for whoever puts it out of focus.
    pub(super) fn blur(&mut self, with: impl FnOnce(&mut Vec<u8>, usize, usize)) {
        let h = self.px.len().checked_div(self.w).unwrap_or(0);
        if h > 0 {
            with(&mut self.px, self.w, h);
        }
    }
    /// Every pixel it touches so far from its place (device pixels).
    pub fn reach(&self, by: [f32; 2]) -> Rect {
        let [x, y] = by.map(|v| parts(v).0);
        Rect::new(self.room.x0 + x, self.room.y0 + y, self.room.x1 + x + 1, self.room.y1 + y + 1)
    }

    /// It, `by` so much from its place (device pixels, right and down), `seen` of it (0 to 1), in `ink`.
    pub fn lay(&self, cv: &mut Canvas, by: [f32; 2], seen: f32, ink: Color) {
        let share = share_of(ink, seen);
        let ((x, fx), (y, fy)) = (parts(by[0]), parts(by[1]));
        if self.w == 0 || share == 0 || !self.reach(by).touches(cv.clip()) {
            return;
        }
        let (h, ink) = (self.px.len() / self.w, whole(ink));
        let row = |n: isize| (0..h as isize).contains(&n).then(|| &self.px[n as usize * self.w..][..self.w]);
        let mut out = vec![0u8; self.w + 1];
        for n in 0..=h as isize {
            let on = self.room.y0 + y + n as i32;
            if on < cv.clip().y0 || on >= cv.clip().y1 {
                continue;
            }
            let (a, b) = (row(n).unwrap_or(&[]), row(n - 1).unwrap_or(&[]));
            if fx | fy == 0 && share == 256 {
                if !a.is_empty() {
                    cv.blend_row(self.room.x0 + x, on, a, ink);
                }
                continue;
            }
            let mut left = 0;
            for (k, o) in out.iter_mut().enumerate() {
                let up = u32::from(a.get(k).copied().unwrap_or(0)) * (256 - fy) + u32::from(b.get(k).copied().unwrap_or(0)) * fy;
                *o = shared(up * (256 - fx) + left * fx, share);
                left = up;
            }
            cv.blend_row(self.room.x0 + x, on, &out, ink);
        }
    }

    /// The same, and `size` times as large round `about` (device pixels on the glass, where it rests).
    pub fn lay_sized(&self, cv: &mut Canvas, about: [f32; 2], size: f32, by: [f32; 2], seen: f32, ink: Color) {
        if (size - 1.0).abs() < 1e-4 {
            return self.lay(cv, by, seen, ink);
        }
        let share = share_of(ink, seen);
        if self.w == 0 || share == 0 || size <= 0.0 {
            return;
        }
        let Some((on, from)) = sized(self.room, about, size, by, cv.clip()) else { return };
        let (h, mut out) = ((self.px.len() / self.w) as i32, vec![0u8; on.width() as usize]);
        // (a line of words has a pixel in every column of forty rows: which of its own lies there is asked once for all of them. A row of it has nothing before and after it)
        let across: Vec<(usize, u32)> = (on.x0..on.x1).map(|x| parts(from([x, 0])[0])).map(|(u, fx)| ((u + 2).clamp(0, self.w as i32 + 2) as usize, fx)).collect();
        let (mut one, mut two) = (vec![0u32; self.w + 4], vec![0u32; self.w + 4]);
        let row = |to: &mut [u32], y: i32| match (0..h).contains(&y) {
            true => to[2..self.w + 2].iter_mut().zip(&self.px[y as usize * self.w..]).for_each(|(o, p)| *o = u32::from(*p)),
            false => to.fill(0),
        };
        for y in on.y0..on.y1 {
            let (v, fy) = parts(from([0, y])[1]);
            if v < -1 || v >= h {
                continue;
            }
            row(&mut one, v);
            row(&mut two, v + 1);
            one.iter_mut().zip(&two).for_each(|(a, b)| *a = *a * (256 - fy) + b * fy);
            for ((u, fx), o) in across.iter().zip(out.iter_mut()) {
                *o = shared(one[*u] * (256 - fx) + one[u + 1] * fx, share);
            }
            cv.blend_row(on.x0, y, &out, whole(ink));
        }
    }
}

/// What is there of a pixel, said in 65536ths of a 255th, `share` (256ths) of it.
fn shared(there: u32, share: u32) -> u8 {
    (there * share + (1 << 23) >> 24) as u8
}
/// How much of a colour is laid (256ths): what is seen of it, and what it has itself.
fn share_of(ink: Color, seen: f32) -> u32 {
    let own = match ink >> 24 { 0 | 254.. => 1.0, a => a as f32 / 255.0 };
    (seen.clamp(0.0, 1.0) * own * 256.0).round() as u32
}

/// Which pixels a picture touches that is `size` times as large round `about` and carried `by`; and for a pixel, which place of the picture lies on its middle.
fn sized(room: Rect, about: [f32; 2], size: f32, by: [f32; 2], clip: Rect) -> Option<(Rect, impl Fn([i32; 2]) -> [f32; 2])> {
    let to = |v: i32, k: usize| (v as f32 - about[k]) * size + about[k] + by[k];
    let on = Rect::new(to(room.x0, 0).floor() as i32 - 1, to(room.y0, 1).floor() as i32 - 1, to(room.x1, 0).ceil() as i32 + 1, to(room.y1, 1).ceil() as i32 + 1).intersect(clip);
    let first = [room.x0 as f32, room.y0 as f32];
    (!on.is_empty()).then_some((on, move |at: [i32; 2]| std::array::from_fn(|k| (at[k] as f32 + 0.5 - by[k] - about[k]) / size + about[k] - first[k] - 0.5)))
}

/// Anything else that is carried: a tile with what stands in it, a key with its word. What is not drawn on stays open, and what is half there half open.
#[derive(Clone, Default)]
pub struct Picture {
    room: Rect,
    w: usize,
    /// Each colour as much as there is of it, and how much that is.
    px: Vec<Color>,
}

impl Picture {
    /// What `draw` draws within `room` (device pixels), at the place where it rests, in the tones `like` has. (It is drawn twice, on black and on white: what differs is open.)
    pub fn of(like: &Canvas, room: Rect, mut draw: impl FnMut(&mut Canvas, i32, i32)) -> Picture {
        let room = begins(room);
        if room.is_empty() {
            return Picture::default();
        }
        let mut on = |ground: Color| {
            let mut own = Canvas::new(room.width() as usize, room.height() as usize);
            own.px.fill(ground);
            own.toned_as(like);
            draw(&mut own, -room.x0, -room.y0);
            own
        };
        let (black, white) = (on(0xFF00_0000), on(0xFFFF_FFFF));
        let px = black.px.iter().zip(white.px.iter()).map(|(b, w)| {
            let open = (0..3).map(|k| (w >> (8 * k) & 255).saturating_sub(b >> (8 * k) & 255)).max().unwrap_or(0);
            (255 - open) << 24 | b & 0xFF_FFFF
        }).collect();
        Picture { room, w: black.w, px }
    }
    pub fn room(&self) -> Rect {
        self.room
    }

    /// It, `by` so much from its place (device pixels), `seen` of it (0 to 1).
    pub fn lay(&self, cv: &mut Canvas, by: [f32; 2], seen: f32) {
        self.lay_sized(cv, [0.0; 2], 1.0, by, seen);
    }
    /// The same, and `size` times as large round `about` (device pixels on the glass, where it rests).
    pub fn lay_sized(&self, cv: &mut Canvas, about: [f32; 2], size: f32, by: [f32; 2], seen: f32) {
        let share = (seen.clamp(0.0, 1.0) * 256.0).round() as u32;
        if self.w == 0 || share == 0 || size <= 0.0 {
            return;
        }
        let Some((on, from)) = sized(self.room, about, size, by, cv.clip()) else { return };
        let h = (self.px.len() / self.w) as i32;
        let at = |x: i32, y: i32| if (0..self.w as i32).contains(&x) && (0..h).contains(&y) { self.px[y as usize * self.w + x as usize] } else { 0 };
        // (what lies on whole pixels is taken as it is)
        for y in on.y0..on.y1 {
            let (v, fy) = parts(from([0, y])[1]);
            for x in on.x0..on.x1 {
                let (u, fx) = parts(from([x, 0])[0]);
                let of = |y: i32| if fx == 0 { at(u, y) } else { between(at(u, y), at(u + 1, y), fx) };
                let c = if fy == 0 { of(v) } else { between(of(v), of(v + 1), fy) };
                if c >> 24 == 0 {
                    continue;
                }
                let to = &mut cv.px[y as usize * cv.w + x as usize];
                *to = over(*to, if share == 256 { c } else { between(0, c, share) });
            }
        }
    }
}

/// Between two colours that hold as much as there is of them, `w` of 256 of the way; with how much that is.
fn between(a: Color, b: Color, w: u32) -> Color {
    let of = |s: u32| ((a >> s & 255) * (256 - w) + (b >> s & 255) * w + 128) >> 8;
    of(24) << 24 | of(16) << 16 | of(8) << 8 | of(0)
}
/// Such a colour over an opaque one.
fn over(under: Color, c: Color) -> Color {
    let open = 255 - (c >> 24);
    if open == 0 {
        return c;
    }
    let of = |s: u32| ((c >> s & 255) + ((under >> s & 255) * open + 127) / 255).min(255);
    0xFF00_0000 | of(16) << 16 | of(8) << 8 | of(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faceplate::{self as fp, Typography, SCALE};

    const WHITE: Color = 0xFFFF_FFFF;
    const INK: Color = 0xFF0F_0F0F;
    fn paper() -> Canvas {
        let mut c = Canvas::new(400, 160);
        c.fill(c.bounds(), 0xFFF0_F0F0);
        c
    }
    /// Where the middle of what is darker than the paper lies.
    fn middle(c: &Canvas) -> [f64; 2] {
        let (mut all, mut x, mut y) = (0.0, 0.0, 0.0);
        for (i, p) in c.px.iter().enumerate() {
            let d = f64::from(240 - (p & 255).min(240));
            (all, x, y) = (all + d, x + d * (i % c.w) as f64, y + d * (i / c.w) as f64);
        }
        [x / all, y / all]
    }
    fn words(f: &Typography, x: f32, y: f32) -> Mask {
        let style = fp::studio::text_style();
        Mask::of(fp::bounds(x - 2.0, y, f.width(style, "Talk to her") + 4.0, 24.0), |cv, dx, dy| f.label(cv, style, "Talk to her", x + dx as f32 / SCALE, y + dy as f32 / SCALE, WHITE))
    }

    /// Where it rests it is what drawing it there gives, to the bit, wherever that is.
    #[test]
    fn at_rest_it_is_what_is_drawn_there() {
        let (_worn, f) = (fp::look::hold_worn(), Typography::load());
        for (x, y) in [(20.0, 20.0), (20.5, 21.0), (33.25, 20.5), (41.5, 30.0)] {
            let (mut drawn, mut carried) = (paper(), paper());
            f.label(&mut drawn, fp::studio::text_style(), "Talk to her", x, y, INK);
            words(&f, x, y).lay(&mut carried, [0.0; 2], 1.0, INK);
            let far = drawn.px.iter().zip(carried.px.iter()).map(|(a, b)| (a & 255).abs_diff(b & 255)).max().unwrap();
            assert_eq!(far, 0, "{x} {y}");
        }
    }

    /// On a dark page an ink is exchanged for the dark's, as a label's is; one that is meant as it stands (`dusk::own`) stays, at its own size and at another.
    #[test]
    fn a_colour_that_is_meant_as_it_stands_stays() {
        let (_worn, f, own) = (fp::look::hold_worn(), Typography::load(), crate::dusk::own(INK));
        for size in [1.0, 0.97] {
            let darkest = |ink: Color| {
                let mut c = Canvas::new(400, 160);
                c.fill(c.bounds(), 0xFF80_8080);
                c.in_the_dark(true);
                words(&f, 40.0, 30.0).lay_sized(&mut c, [80.0, 60.0], size, [0.0; 2], 1.0, ink);
                c.px.iter().map(|p| p & 255).fold((255, 0), |(low, high), p| (low.min(p), high.max(p)))
            };
            assert!(darkest(own).0 <= 0x20 && darkest(own).1 == 0x80, "{size}: {:x?}", darkest(own));
            assert!(darkest(INK).0 == 0x80 && darkest(INK).1 >= 0xD0, "{size}: {:x?}", darkest(INK));
        }
    }

    /// On its way it is where it is said to be, also between two pixels, and never jumps: its middle goes as far as it is carried.
    #[test]
    fn on_its_way_it_never_goes_in_steps() {
        let (_worn, f) = (fp::look::hold_worn(), Typography::load());
        let (it, mut was) = (words(&f, 40.0, 30.0), None::<[f64; 2]>);
        for n in (0..=60).rev() {
            let by = [n as f32 * 0.11, n as f32 * -0.07];
            let mut c = paper();
            it.lay(&mut c, by, 1.0, INK);
            let at = middle(&c);
            if let Some(w) = was {
                // (as near as eight bits a pixel can say it; in steps it would be nothing, nothing, one)
                assert!((w[0] - at[0] - 0.11).abs() < 0.035 && (at[1] - w[1] - 0.07).abs() < 0.035, "{n}: {:?}", [w[0] - at[0], at[1] - w[1]]);
            }
            was = Some(at);
        }
    }

    /// A little larger or smaller it keeps its middle, and at its own size it is itself.
    #[test]
    fn its_size_comes_to_rest_without_a_step() {
        let (_worn, f) = (fp::look::hold_worn(), Typography::load());
        let it = words(&f, 40.0, 30.0);
        let r = it.room();
        let about = [(r.x0 + r.x1) as f32 / 2.0, (r.y0 + r.y1) as f32 / 2.0];
        let light = |c: &Canvas| c.px.iter().map(|p| u64::from(240 - (p & 255).min(240))).sum::<u64>() as f64;
        let mut own = paper();
        it.lay(&mut own, [0.0; 2], 1.0, INK);
        for n in 1..=20 {
            let size = 1.0 - 0.004 * n as f32;
            let mut c = paper();
            it.lay_sized(&mut c, about, size, [0.0; 2], 1.0, INK);
            let (a, b) = (middle(&own), middle(&c));
            let off: [f64; 2] = std::array::from_fn(|k| (a[k] + 0.5 - f64::from(about[k])) * f64::from(size - 1.0));
            // (thin strokes are met a little unevenly by the pixels, the less the nearer it is to its own size)
            let near = 0.03 + 0.008 * n as f64;
            assert!((b[0] - a[0] - off[0]).abs() < near && (b[1] - a[1] - off[1]).abs() < near, "{size}: {:?} {off:?}", [b[0] - a[0], b[1] - a[1]]);
            assert!((light(&c) / light(&own) / f64::from(size * size) - 1.0).abs() < 0.05, "{size}: {}", light(&c) / light(&own) / f64::from(size * size));
        }
    }

    /// A tile with round corners and a word in it, carried: at rest it is the tile; what is round its corners is the page.
    #[test]
    fn a_picture_keeps_what_is_open_open() {
        let (_worn, f) = (fp::look::hold_worn(), Typography::load());
        let draw = |cv: &mut Canvas, dx: i32, dy: i32| {
            let r = Rect::new(40 + dx, 20 + dy, 240 + dx, 120 + dy);
            cv.soft_rect(r, 30.0, 0xFF20_4060);
            f.label(cv, fp::studio::text_style(), "Mod", 40.0 + dx as f32 / SCALE, 30.0 + dy as f32 / SCALE, WHITE);
        };
        let (mut drawn, mut carried) = (paper(), paper());
        draw(&mut drawn, 0, 0);
        let it = Picture::of(&drawn, Rect::new(36, 16, 244, 124), draw);
        it.lay(&mut carried, [0.0; 2], 1.0);
        let far = drawn.px.iter().zip(carried.px.iter()).map(|(a, b)| (0..3).map(|k| (a >> (8 * k) & 255).abs_diff(b >> (8 * k) & 255)).max().unwrap()).max().unwrap();
        assert!(far <= 2, "{far}");
        // half a pixel to the right: its left edge is half there
        let mut c = paper();
        it.lay(&mut c, [0.5, 0.0], 1.0);
        let edge = c.get(40, 70) >> 16 & 255;
        assert!((130..=142).contains(&edge), "{edge}");
        assert_eq!(c.get(20, 70), 0xFFF0_F0F0);
    }
}
