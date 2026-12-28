//! A tile as a picture of its own, for as long as tiles are moved (board.rs): it can stand between two pixels, and be made larger or smaller, and what is round its corners stays what it is. It is
//! drawn once, as it stands on Home; where it stands on whole pixels, at its own size, it is that picture to the pixel, so nothing jumps as it comes to rest.
//!
//! What it costs: most of a tile is its plate, one colour, and is filled. Which columns of each row are more than that (its name, its sign) is found once. Only those and its edge are worked out pixel by pixel.
//! (Until 28 December a tile could be turned as well, for the wiggle.)
use std::rc::Rc;

use crate::black;
use violet::{canvas::mix_w, faceplate as fp, Canvas, Color, Rect};

/// The shape of a tile of one size: how much of each pixel is the tile, and in each row the columns that are all tile.
pub struct Shape {
    w: usize,
    h: usize,
    much: Vec<u8>,
    solid: Vec<(i32, i32)>,
}
impl Shape {
    pub fn of(w: usize, h: usize) -> Rc<Shape> {
        Self::with(w, h, black::cover(w, h))
    }
    fn with(w: usize, h: usize, much: Vec<u8>) -> Rc<Shape> {
        let solid = much.chunks_exact(w.max(1)).map(|row| {
            let first = row.iter().position(|m| *m == 255).unwrap_or(w);
            (first as i32, first as i32 + row[first..].iter().take_while(|m| **m == 255).count() as i32)
        }).collect();
        Rc::new(Shape { w, h, much, solid })
    }
    pub fn size(&self) -> (i32, i32) {
        (self.w as i32, self.h as i32)
    }
}

pub struct Look {
    cv: Canvas,
    shape: Rc<Shape>,
    /// Its edge as it was drawn, on this ground (which pixel, and its colour): where it stands on that, it is what it was.
    ground: Color,
    edge: Vec<(u32, Color)>,
    /// The colour of its plate, and in each row the columns that are not only that.
    plate: Color,
    print: Vec<(i32, i32)>,
}

/// Where a tile is, and how: its left upper corner as if it were in its own size (device px), and how large it is about its middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub x: f32,
    pub y: f32,
    pub size: f32,
}
impl Pose {
    pub fn at(x: f32, y: f32) -> Pose {
        Pose { x, y, size: 1.0 }
    }
    /// The box a tile of this size takes then.
    pub fn bounds(&self, (w, h): (i32, i32)) -> [f32; 4] {
        let (w, h) = (w as f32 / 2.0, h as f32 / 2.0);
        let (ex, ey) = (w * self.size, h * self.size);
        [self.x + w - ex, self.y + h - ey, self.x + w + ex, self.y + h + ey]
    }
}

/// How much lighter or darker than at rest: towards this colour, so much of 256.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tone(pub Color, pub u32);
impl Tone {
    pub const OWN: Tone = Tone(0, 0);
    #[inline(always)]
    fn of(self, c: Color) -> Color {
        if self.1 == 0 { c } else { mix_w(c, self.0, self.1) | 0xFF00_0000 }
    }
}

/// Sixteen binary places.
const ONE: f32 = 65_536.0;

impl Look {
    /// `tile` is it, drawn on `ground`.
    pub fn of(tile: Canvas, shape: &Rc<Shape>, ground: Color) -> Look {
        let edge = shape.much.iter().enumerate().filter(|(_, m)| (1..255).contains(*m)).map(|(i, _)| (i as u32, tile.px[i])).collect();
        let cv = black::without_ground(tile, &shape.much, ground);
        // (between its name and its sign, and between both and its right side, there is nothing: the colour there is the plate's)
        let plate = cv.get(cv.w as i32 / 2, cv.h as i32 / 2);
        let print = cv.px.chunks_exact(cv.w.max(1)).map(|row| {
            let other = |p: &Color| *p != plate;
            row.iter().position(other).map_or((0, 0), |a| (a as i32, row.iter().rposition(other).unwrap_or(a) as i32 + 1))
        }).collect();
        Look { cv, shape: shape.clone(), ground, edge, plate, print }
    }
    pub fn size(&self) -> (i32, i32) {
        self.shape.size()
    }

    /// Laid over `out` within `area`.
    pub fn lay(&self, out: &mut Canvas, at: Pose, tone: Tone, area: Rect) {
        let (w, h) = self.size();
        let [x0, y0, x1, y1] = at.bounds((w, h));
        let on = Rect::new(x0.floor() as i32 - 1, y0.floor() as i32 - 1, x1.ceil() as i32 + 1, y1.ceil() as i32 + 1).intersect(area).intersect(out.bounds());
        if on.is_empty() || at.size <= 0.01 {
            return;
        }
        if tone.1 == 0 && at.size == 1.0 && at.x.fract() == 0.0 && at.y.fract() == 0.0 {
            return self.put(out, at.x as i32, at.y as i32, on);
        }
        // (the place in the tile goes on by `c` with each pixel to the right)
        let c = 1.0 / at.size;
        let (hw, hh) = (w as f32 / 2.0, h as f32 / 2.0);
        let (cx, cy) = (at.x + hw, at.y + hh);
        let step_x = (c * ONE) as i32;
        let (n, plate) = (on.width(), tone.of(self.plate));
        for y in on.y0..on.y1 {
            let (dx, dy) = (on.x0 as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            let sx = ((c * dx + hw - 0.5) * ONE) as i32;
            let sy = ((c * dy + hh - 0.5) * ONE) as i32;
            let row = y as usize * out.w;
            let row = &mut out.px[row + on.x0 as usize..row + on.x1 as usize];
            // which of its rows this one touches where it is over it
            let (a, b) = (reaches(sx, step_x, -1, n), reaches(sx, step_x, w, n));
            if a >= b {
                continue;
            }
            let (top, low) = (sy >> 16, (sy >> 16) + 1);
            if low < 0 || top >= h {
                continue;
            }
            let (mut all, mut print) = ((a, a), (a, a));
            if top >= 0 && low < h {
                let rows = top as usize..=low as usize;
                let (from, to) = self.shape.solid[rows.clone()].iter().fold((0, w), |r, s| (r.0.max(s.0), r.1.min(s.1)));
                let first = reaches(sx, step_x, from, n).max(a);
                all = (first, reaches(sx, step_x, to - 1, n).clamp(first, b));
                let (from, to) = self.print[rows].iter().filter(|p| p.0 < p.1).fold((w, 0), |r, p| (r.0.min(p.0), r.1.max(p.1)));
                print = if from < to { (reaches(sx, step_x, from - 1, n).clamp(all.0, all.1), reaches(sx, step_x, to, n).clamp(all.0, all.1)) } else { (all.0, all.0) };
            }
            for k in (a..all.0).chain(all.1..b) {
                self.edge(&mut row[k as usize], sx + step_x * k, sy, tone);
            }
            row[all.0 as usize..print.0 as usize].fill(plate);
            row[print.1 as usize..all.1 as usize].fill(plate);
            let (mut u, line, fy) = (sx + step_x * print.0, (sy >> 16) as usize * w as usize, (sy >> 8 & 255) as u32);
            for p in &mut row[print.0 as usize..print.1 as usize] {
                // (between these two columns every sample and those beside it are in the tile)
                let at = line + (u >> 16) as usize;
                let (p00, p10, p01, p11) = (self.cv.px[at], self.cv.px[at + 1], self.cv.px[at + w as usize], self.cv.px[at + w as usize + 1]);
                *p = tone.of(if p00 == p10 && p00 == p01 && p00 == p11 { p00 } else { between(p00, p10, p01, p11, (u >> 8 & 255) as u32, fy) });
                u += step_x;
            }
        }
    }

    /// One pixel by its edge: as much of it as is the tile's.
    fn edge(&self, p: &mut Color, u: i32, v: i32, tone: Tone) {
        let (w, h) = self.size();
        let (x, y, fx, fy) = (u >> 16, v >> 16, (u >> 8 & 255) as u32, (v >> 8 & 255) as u32);
        let much = |x: i32, y: i32| if (0..w).contains(&x) && (0..h).contains(&y) { u32::from(self.shape.much[(y * w + x) as usize]) } else { 0 };
        let m = (much(x, y) * (256 - fx) + much(x + 1, y) * fx) * (256 - fy) + (much(x, y + 1) * (256 - fx) + much(x + 1, y + 1) * fx) * fy;
        let m = (m / 255 + 128) >> 8;
        if m > 0 {
            let of = |x: i32, y: i32| self.cv.px[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize];
            *p = mix_w(*p, tone.of(between(of(x, y), of(x + 1, y), of(x, y + 1), of(x + 1, y + 1), fx, fy)), m.min(256));
        }
    }

    /// On its way from as wide as `was` to as wide as this: `w` pixels now, its left upper corner at (x, y). Its sides go, its corners stay as round as they are, and `k` (0 to 1) of the way what stood on it has gone, and then what stands
    /// there comes: what has the same place on both does not change at all, and nothing is ever seen twice.
    pub fn widens(&self, was: &Look, k: f32, out: &mut Canvas, [x, y, w]: [i32; 3], tone: Tone, area: Rect) {
        let on = Rect::new(x, y, x + w, y + self.shape.h as i32).intersect(area).intersect(out.bounds());
        // (the corners of the narrower one: they are the same on both, and the straight line between them is as long as it has to be)
        let ends = if was.shape.w < self.shape.w { &was.shape } else { &self.shape };
        let part = |from: f32, to: f32| (violet::faceplate::branch::smooth(from, to, k) * 256.0).round() as u32;
        let (goes, comes, half) = (part(0.0, 0.45), part(0.5, 1.0), (ends.w as i32 / 2).min(w / 2));
        for py in on.y0..on.y1 {
            let r = (py - y) as usize;
            let row = &mut out.px[py as usize * out.w..][..out.w];
            let much = &ends.much[r * ends.w..(r + 1) * ends.w];
            let of = |look: &Look| {
                let (from, to) = look.print[r.min(look.print.len() - 1)];
                (from.min(w), to.min(w), look.shape.w)
            };
            let ((a0, a1, aw), (b0, b1, bw)) = (of(was), of(self));
            // (a row that is the same on both is what it is)
            let same = (a0, a1) == (b0, b1) && was.cv.px[r * aw + a0 as usize..r * aw + a1 as usize] == self.cv.px[r * bw + b0 as usize..r * bw + b1 as usize];
            let printed = |from: i32, to: i32, c: i32| c >= from && c < to;
            for px in on.x0..on.x1 {
                let c = px - x;
                let m = u32::from(much[if c < half { c } else if c >= w - half { ends.w as i32 - (w - c) } else { half } as usize]);
                if m == 0 {
                    continue;
                }
                let mut own = self.plate;
                let (in_a, in_b) = (printed(a0, a1, c), printed(b0, b1, c));
                if in_a || in_b {
                    let (a, b) = (if in_a { was.cv.px[r * aw + c as usize] } else { was.plate }, if in_b { self.cv.px[r * bw + c as usize] } else { self.plate });
                    own = if same { a } else if comes > 0 { mix_w(self.plate, b, comes) | 0xFF00_0000 } else { mix_w(a, self.plate, goes) | 0xFF00_0000 };
                }
                let own = tone.of(own);
                row[px as usize] = if m == 255 { own } else { mix_w(row[px as usize], own, (m * 257 + 128) >> 8) };
            }
        }
    }

    /// It stands on whole pixels, at its own size: it is what it is.
    fn put(&self, out: &mut Canvas, x: i32, y: i32, on: Rect) {
        let w = self.shape.w;
        for py in on.y0.max(y)..on.y1.min(y + self.shape.h as i32) {
            let (x0, x1) = (on.x0.max(x), on.x1.min(x + w as i32));
            let r = (py - y) as usize;
            let from = r * w + (x0 - x).max(0) as usize;
            let n = (x1 - x0).max(0) as usize;
            let to = &mut out.px[py as usize * out.w..][x0.max(0) as usize..][..n];
            for (i, (d, m)) in to.iter_mut().zip(&self.shape.much[from..from + n]).enumerate() {
                match m {
                    255 => *d = self.cv.px[from + i],
                    0 => {}
                    m => {
                        let was = self.edge.binary_search_by_key(&((from + i) as u32), |e| e.0).ok().filter(|_| *d == self.ground);
                        *d = was.map_or_else(|| mix_w(*d, self.cv.px[from + i], (u32::from(*m) * 257 + 128) >> 8), |k| self.edge[k].1);
                    }
                }
            }
        }
    }
}

/// The first of `n` columns whose place in the tile, `from` in the first one and `step` further in each, is at `to` or beyond it (whole pixels). The step is never less than nothing.
fn reaches(from: i32, step: i32, to: i32, n: i32) -> i32 {
    let (from, step, to) = (i64::from(from), i64::from(step.max(1)), i64::from(to) << 16);
    if from >= to { 0 } else { ((to - from + step - 1) / step).min(i64::from(n)) as i32 }
}

/// Between four pixels, two channels at a time.
#[inline(always)]
fn between(p00: Color, p10: Color, p01: Color, p11: Color, fx: u32, fy: u32) -> Color {
    let two = |a: Color, b: Color, k: u32| {
        let rb = (a & 0x00ff_00ff) * (256 - k) + (b & 0x00ff_00ff) * k + 0x0080_0080 >> 8 & 0x00ff_00ff;
        let g = (a & 0x0000_ff00) * (256 - k) + (b & 0x0000_ff00) * k + 0x0000_8000 >> 8 & 0x0000_ff00;
        rb | g
    };
    0xff00_0000 | two(two(p00, p10, fx), two(p01, p11, fx), fy)
}

#[cfg(test)]
mod tests {
    use super::*;
    use violet::{H, W};

    const GROUND: Color = 0xFFFF_FFFF;
    /// A tile with a name and a sign, as Home draws it on its ground.
    fn tile(w: i32, h: i32) -> Canvas {
        let mut c = Canvas::new(w as usize, h as usize);
        c.fill(c.bounds(), GROUND);
        fp::tile(&mut c, Rect::new(0, 0, w, h), 0xFFF0_F0F0);
        (0..6).for_each(|k| c.fill(Rect::new(48 + k * 20, 52, 60 + k * 20, 76), 0xFF60_6060));
        c.circle(96.0, h as f32 - 96.0, 40.0, 0xFF1C_1C1C);
        c.circle(96.0, h as f32 - 96.0, 32.0, 0xFFF0_F0F0);
        c
    }
    fn paper(c: Color) -> Canvas {
        let mut p = Canvas::new(W, H);
        p.fill(p.bounds(), c);
        p
    }
    fn far(a: &Canvas, b: &Canvas) -> u32 {
        a.px.iter().zip(b.px.iter()).map(|(a, b)| (0..3).map(|k| (a >> (8 * k) & 255).abs_diff(b >> (8 * k) & 255)).max().unwrap()).max().unwrap()
    }
    /// Where what is darker than the paper lies.
    fn middle(c: &Canvas) -> [f64; 2] {
        let (mut all, mut x, mut y) = (0.0, 0.0, 0.0);
        for (i, p) in c.px.iter().enumerate() {
            let d = f64::from(255 - (p & 255));
            (all, x, y) = (all + d, x + d * (i % c.w) as f64, y + d * (i / c.w) as f64);
        }
        [x / all, y / all]
    }

    /// Where it stands it is the tile, to the pixel; beside its round corners there is what was there.
    #[test]
    fn at_rest_it_is_the_tile_itself() {
        let _held = fp::look::hold_worn();
        let (w, h) = (332, 332);
        let look = Look::of(tile(w, h), &Shape::of(332, 332), GROUND);
        let (mut one, mut two) = (paper(GROUND), paper(GROUND));
        look.lay(&mut one, Pose::at(24.0, 436.0), Tone::OWN, Rect::new(0, 0, 720, 1600));
        let own = tile(w, h);
        for y in 0..h {
            for x in 0..w {
                two.px[((y + 436) * 720 + x + 24) as usize] = own.get(x, y);
            }
        }
        assert_eq!(far(&one, &two), 0);
        let mut on = paper(0xFF30_5080);
        look.lay(&mut on, Pose::at(24.0, 436.0), Tone::OWN, Rect::new(0, 0, 720, 1600));
        assert_eq!((on.get(24, 436), on.get(190, 700)), (0xFF30_5080, 0xFFF0_F0F0));
    }

    /// Every pose near to rest is near to the picture at rest, and the nearer the more: nothing jumps as it comes to rest, wherever between two pixels it is.
    #[test]
    fn it_comes_to_rest_without_a_step() {
        let _held = fp::look::hold_worn();
        let look = Look::of(tile(332, 332), &Shape::of(332, 332), GROUND);
        let all = Rect::new(0, 0, 720, 1600);
        let mut rest = paper(GROUND);
        look.lay(&mut rest, Pose::at(200.0, 600.0), Tone::OWN, all);
        let still = middle(&rest);
        for k in 1..=12 {
            let k = k as f32 / 12.0;
            let mut c = paper(GROUND);
            look.lay(&mut c, Pose { x: 200.0 + 1.5 * k, y: 600.0 - 0.8 * k, size: 1.0 }, Tone::OWN, all);
            let m = middle(&c);
            assert!((m[0] - still[0] - f64::from(1.5 * k)).abs() < 0.03 && (m[1] - still[1] + f64::from(0.8 * k)).abs() < 0.03, "{k}: {m:?} {still:?}");
        }
    }

    /// What is filled at once is what every pixel by itself would have given.
    #[test]
    fn it_is_drawn_as_every_pixel_would_say() {
        let _held = fp::look::hold_worn();
        let look = Look::of(tile(332, 162), &Shape::of(332, 162), GROUND);
        let (w, h) = look.size();
        let all = Rect::new(0, 0, 720, 1600);
        for (at, tone) in [Pose { x: 100.3, y: 300.7, size: 1.0 }, Pose { x: 100.0, y: 300.0, size: 1.04 }, Pose { x: 90.5, y: 310.25, size: 0.41 }, Pose { x: -120.0, y: 1500.25, size: 1.0 }].into_iter().flat_map(|at| [(at, Tone::OWN), (at, Tone(0xFF00_0000, 17))]) {
            let (mut one, mut two) = (paper(0xFFFF_FFFF), paper(0xFFFF_FFFF));
            look.lay(&mut one, at, tone, all);
            let c = 1.0 / at.size;
            let (hw, hh) = (w as f32 / 2.0, h as f32 / 2.0);
            for y in 0..1600 {
                for x in 0..720 {
                    let (dx, dy) = (x as f32 + 0.5 - at.x - hw, y as f32 + 0.5 - at.y - hh);
                    let (u, v) = (c * dx + hw - 0.5, c * dy + hh - 0.5);
                    if u > -1.0 && v > -1.0 && u < w as f32 && v < h as f32 {
                        look.edge(&mut two.px[y * 720 + x], (u * ONE) as i32, (v * ONE) as i32, tone);
                    }
                }
            }
            // (the places are stepped along a row in one, and worked out in the other)
            assert!(far(&one, &two) <= 14, "{at:?}: {}", far(&one, &two));
        }
    }

    /// cargo test --release … piece -- --ignored --nocapture
    #[test]
    #[ignore = "a measurement"]
    fn what_ten_tiles_that_move_cost() {
        let _held = fp::look::hold_worn();
        let shape = Shape::of(332, 332);
        let looks: Vec<Look> = (0..10).map(|_| Look::of(tile(332, 332), &shape, GROUND)).collect();
        let mut c = paper(GROUND);
        let all = c.bounds();
        let t = std::time::Instant::now();
        for f in 0..120 {
            for (i, look) in looks.iter().enumerate() {
                look.lay(&mut c, Pose::at(24.3 + (i % 2) as f32 * 340.0, 96.4 + (i / 2) as f32 * 340.0 + f as f32), Tone::OWN, all);
            }
        }
        println!("ten tiles that move: {:.3} ms a picture", t.elapsed().as_secs_f64() * 1000.0 / 120.0);
    }
}
