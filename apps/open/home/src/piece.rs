//! A tile as a picture of its own, for as long as tiles are moved (board.rs): it can stand between two pixels, and be made larger or smaller, and what is round its corners stays what it is. It is
//! drawn once, as it stands on Home; where it stands on whole pixels, at its own size, it is that picture to the pixel, so nothing jumps as it comes to rest.
//!
//! What it costs: most of a tile is its plate, one colour, and is filled. Which columns of each row are more than that (its name, its sign) is found once. Only those and its edge are worked out pixel by pixel.
//! (Until 28 December a tile could be turned as well, for the wiggle.)
use std::rc::Rc;

use crate::black;
use violet::{canvas::mix_w, faceplate::branch, Canvas, Color, Rect};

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
    /// All of it in one colour with its left upper corner at (x, y), so much of it as `seen` says.
    pub fn fill(&self, out: &mut Canvas, x: i32, y: i32, c: Color, seen: f32) {
        let seen = (seen.clamp(0.0, 1.0) * 256.0).round() as u32;
        let on = Rect::new(x, y, x + self.w as i32, y + self.h as i32).intersect(out.bounds());
        for py in on.y0..on.y1 {
            let much = &self.much[(py - y) as usize * self.w + (on.x0 - x) as usize..];
            let row = &mut out.px[py as usize * out.w..][on.x0 as usize..on.x1.max(on.x0) as usize];
            row.iter_mut().zip(much).filter(|p| *p.1 > 0).for_each(|(p, m)| *p = mix_w(*p, c, (u32::from(*m) * 257 + 128 >> 8) * seen >> 8) | 0xFF00_0000);
        }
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
    /// Where on it something is written, and where its sign is.
    parts: [Rect; 2],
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
    pub fn of(self, c: Color) -> Color {
        if self.1 == 0 { c } else { mix_w(c, self.0, self.1) | 0xFF00_0000 }
    }
}

/// Sixteen binary places.
const ONE: f32 = 65_536.0;

impl Look {
    /// `tile` is it, drawn on `ground`; its sign is somewhere in `sign`.
    pub fn of(tile: Canvas, shape: &Rc<Shape>, ground: Color, sign: Rect) -> Look {
        let edge = shape.much.iter().enumerate().filter(|(_, m)| (1..255).contains(*m)).map(|(i, _)| (i as u32, tile.px[i])).collect();
        let cv = black::without_ground(tile, &shape.much, ground);
        // (at the middle of its foot there is never anything: the colour there is the plate's)
        let plate = cv.get(cv.w as i32 / 2, cv.h as i32 - 14);
        let print = cv.px.chunks_exact(cv.w.max(1)).map(|row| {
            let other = |p: &Color| *p != plate;
            row.iter().position(other).map_or((0, 0), |a| (a as i32, row.iter().rposition(other).unwrap_or(a) as i32 + 1))
        }).collect();
        let mut look = Look { cv, shape: shape.clone(), ground, edge, plate, print, parts: [Rect::new(0, 0, 0, 0); 2] };
        look.parts = [look.printed(None, sign), look.printed(Some(sign), sign)];
        look
    }
    /// The smallest box round what is printed on it: in `on`, or everywhere but in `not`. (What is at its edge is that, or a line round it.)
    fn printed(&self, on: Option<Rect>, not: Rect) -> Rect {
        const RIM: i32 = 6;
        let mut at = Rect::new(i32::MAX, i32::MAX, 0, 0);
        for y in RIM..self.cv.h as i32 - RIM {
            let row = &self.cv.px[y as usize * self.cv.w..][..self.cv.w];
            let (from, to) = self.shape.solid[y as usize];
            for x in (from.max(0) + RIM..to - RIM).filter(|x| row[*x as usize] != self.plate) {
                if on.map_or(!not.contains(x, y), |on| on.contains(x, y)) {
                    at = Rect::new(at.x0.min(x), at.y0.min(y), at.x1.max(x + 1), at.y1.max(y + 1));
                }
            }
        }
        if at.x1 == 0 { Rect::new(0, 0, 0, 0) } else { at }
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
            if print.0 == print.1 { continue; }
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

// ---------------------------------------------------------------- between two sizes

/// The same tile in its four sizes (bento.rs `TileSize::ALL`: a quarter, half, flat, whole), and how it is seen between them, or under a finger that has its corner.
pub struct Grown<'a> {
    pub looks: [&'a Look; 4],
    /// Its left upper corner in its own size (device px), how large it is, and how large all of it is about its middle.
    pub at: [f32; 2],
    pub large: [f32; 2],
    pub size: f32,
    /// So far its lower corner bulges out after the finger, to the side and down (device px); which corner: the right one (1) or the left one (-1).
    pub bulge: [f32; 2],
    pub side: f32,
}
/// So far from its corner a bulge begins (device px): both sides of the tile go out to it in one long line.
const SWELLS: f32 = 104.0;
/// Its corners are no larger than this (device px): between them its sides are straight.
const CORNER: f32 = 58.0;
/// So near to an edge something else than its plate may be (device px): the line round what is new.
const LINE: i32 = 4;

impl Grown<'_> {
    /// How far it is on its way from as high as the others to flat, and from half the glass to all of it.
    fn ways(&self) -> (f32, f32) {
        let [q, h, _, f] = self.looks.map(|l| l.size());
        let part = |v: f32, from: i32, to: i32| ((v - from as f32) / (to - from).abs().max(1) as f32).clamp(0.0, 1.0);
        (1.0 - part(self.large[1], q.1, h.1), part(self.large[0], h.0, f.0))
    }
    /// Its left upper corner on the glass.
    fn corner(&self) -> [f32; 2] {
        [0, 1].map(|i| self.at[i] + self.large[i] * (1.0 - self.size) / 2.0)
    }
    /// How far a point of it, seen, is from where it is without the bulge.
    #[inline(always)]
    fn swells(&self, u: f32, v: f32) -> f32 {
        let far = (if self.side < 0.0 { u } else { self.large[0] - u }).hypot(self.large[1] - v);
        let t = 1.0 - (far / SWELLS).min(1.0);
        t * t * (3.0 - 2.0 * t)
    }
    /// How much of it is at (u, v), and in which colour: its corners are those of the smallest, and what is between them is as long as it has to be.
    fn rim(&self, u: f32, v: f32) -> (u32, Color) {
        let k = if self.bulge == [0.0; 2] { 0.0 } else { self.swells(u, v) };
        let (u, v) = (u - self.bulge[0] * self.side * k, v - self.bulge[1] * k);
        let own = self.looks[0];
        let (w, h) = own.size();
        let fold = |u: f32, now: f32, own: f32| {
            let half = (own / 2.0).min(now / 2.0);
            if u < half { u } else if u > now - half { own - (now - u) } else { own / 2.0 }
        };
        let (x, y) = (fold(u, self.large[0], w as f32) - 0.5, fold(v, self.large[1], h as f32) - 0.5);
        let (x, y) = ((x * 256.0).round() as i32, (y * 256.0).round() as i32);
        let (fx, fy) = ((x & 255) as u32, (y & 255) as u32);
        let much = |x: i32, y: i32| if (0..w).contains(&x) && (0..h).contains(&y) { u32::from(own.shape.much[(y * w + x) as usize]) } else { 0 };
        let (x, y) = (x >> 8, y >> 8);
        let m = (much(x, y) * (256 - fx) + much(x + 1, y) * fx) * (256 - fy) + (much(x, y + 1) * (256 - fx) + much(x + 1, y + 1) * fx) * fy;
        // (nearer to an edge than this)
        let by = |d: i32| [x < d || x >= w - d, y < d || y >= h - d];
        let c = if own.lined() && (by(LINE) != [false; 2] || by(42) == [true; 2]) { own.cv.px[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize] } else { own.plate };
        ((((m + 32_768) >> 16) * 257 + 128) >> 8, c)
    }

    /// Laid over `out` within `area`. Its plate, and on it what is written and its sign, each on its way from where it is in one size to where it is in the other: the same name and the same sign, that go there with the finger.
    pub fn lay(&self, out: &mut Canvas, tone: Tone, area: Rect) {
        let ([ox, oy], [w, h], s) = (self.corner(), self.large, self.size);
        let on = Rect::new((ox - 6.0).floor() as i32, (oy - 2.0).floor() as i32, (ox + w * s + 6.0).ceil() as i32, (oy + h * s + 6.0).ceil() as i32).intersect(area).intersect(out.bounds());
        let plate = tone.of(self.looks[0].plate);
        for y in on.y0..on.y1 {
            let v = (y as f32 + 0.5 - oy) / s;
            let row = &mut out.px[y as usize * out.w..][..out.w];
            // (from here to there it is nothing but its plate)
            let ends = if v < CORNER || v > h - CORNER { CORNER } else { 8.0 };
            let (from, to) = if (8.0..h - 8.0).contains(&v) { ((ox + ends * s).ceil() as i32, (ox + (w - ends) * s).floor() as i32) } else { (on.x1, on.x1) };
            let (from, to) = (from.clamp(on.x0, on.x1), to.clamp(on.x0, on.x1));
            for x in (on.x0..from).chain(to.max(from)..on.x1) {
                let (m, c) = self.rim((x as f32 + 0.5 - ox) / s, v);
                if m > 0 {
                    let p = &mut row[x as usize];
                    *p = if m >= 256 { tone.of(c) } else { mix_w(*p, tone.of(c), m) };
                }
            }
            if from < to {
                row[from as usize..to as usize].fill(plate);
            }
        }
        for part in 0..2 {
            self.print(part, out, tone, on);
        }
    }
    /// What is written (0), or its sign (1).
    fn print(&self, part: usize, out: &mut Canvas, tone: Tone, on: Rect) {
        let (flat, wide) = self.ways();
        let ([ox, oy], s) = (self.corner(), self.size);
        let is = self.looks.map(|l| l.parts[part]);
        // where it would be if the tile were as this one, as large as it is now: the sign of a high one stands over its foot, all of a flat one stands in the middle of its height, and what is written begins at the head
        let place = |n: usize| {
            let (r, high) = (is[n], self.looks[n].size().1 as f32);
            let by = if n % 2 == 0 { (self.large[1] - high) / 2.0 } else if part == 1 { self.large[1] - high } else { 0.0 };
            [r.x0 as f32, r.y0 as f32 + by, r.width() as f32, r.height() as f32]
        };
        // (the name goes to the side first and then down, so it never meets the sign that comes up beside it)
        let (across, down) = if part == 0 { (branch::smooth(0.0, 0.7, flat), branch::smooth(0.0, 1.0, flat)) } else { (branch::smooth(0.0, 1.0, flat), branch::smooth(0.1, 1.0, flat)) };
        let between = |a: [f32; 4], b: [f32; 4], k: f32| [0, 1, 2, 3].map(|i| a[i] + (b[i] - a[i]) * k);
        let high = between(place(1), place(3), wide);
        let goes = |low: [f32; 4]| {
            let of = |i: usize, k: f32| high[i] + (low[i] - high[i]) * k;
            ([of(0, across), of(1, down)], [of(2, down), of(3, down)])
        };
        // (in as many lines as in the others it is the same in a quarter, only elsewhere; if not, one goes and the other comes)
        let same = part == 1 || (is[0].height() - is[1].height()).abs() <= 8 && (is[0].width() - is[1].width()).abs() <= 8;
        let mut lays = |weights: [f32; 4], ([x, y], [w, h]): ([f32; 2], [f32; 2]), much: f32| {
            if much <= 0.0 || w < 1.0 || h < 1.0 {
                return;
            }
            let area = Rect::new((ox + x * s).floor() as i32, (oy + y * s).floor() as i32, (ox + (x + w) * s).ceil() as i32, (oy + (y + h) * s).ceil() as i32).intersect(on);
            let weights = weights.map(|k| (k * 256.0).round() as u32);
            let own = self.looks[0].plate;
            for py in area.y0..area.y1 {
                let v = ((py as f32 + 0.5 - oy) / s - y) / h;
                for px in area.x0..area.x1 {
                    let u = ((px as f32 + 0.5 - ox) / s - x) / w;
                    let mut c = own;
                    let mut all = 0;
                    for n in (0..4).filter(|n| weights[*n] > 0) {
                        all += weights[n];
                        let p = self.looks[n].sample(is[n], u, v);
                        c = if all == weights[n] { p } else { mix_w(c, p, weights[n] * 256 / all) | 0xFF00_0000 };
                    }
                    if c != own {
                        let c = if much < 1.0 { mix_w(own, c, (much * 256.0) as u32) | 0xFF00_0000 } else { c };
                        out.px[py as usize * out.w + px as usize] = tone.of(c);
                    }
                }
            }
        };
        let tall = 1.0 - flat;
        if same {
            lays([flat * (1.0 - wide), tall * (1.0 - wide), flat * wide, tall * wide], goes(between(place(0), place(2), wide)), 1.0);
        } else {
            let quarter = flat * (1.0 - wide);
            lays([0.0, tall * (1.0 - wide), flat * wide, tall * wide], goes(place(2)), 1.0 - branch::smooth(0.0, 0.5, quarter));
            lays([1.0, 0.0, 0.0, 0.0], (goes(place(0)).0, [place(0)[2], place(0)[3]]), branch::smooth(0.5, 1.0, quarter));
        }
    }
}
/// The point of a tile that is `by` (device px) to the inside from both sides of its lower corner, the right one or (`side` -1) the left one, on the glass.
pub fn lower_corner(at: [f32; 2], large: [f32; 2], size: f32, side: f32, by: f32) -> [f32; 2] {
    let of = |i: usize, own: f32| at[i] + large[i] / 2.0 + (own - large[i] / 2.0) * size;
    [of(0, if side < 0.0 { by } else { large[0] - by }), of(1, large[1] - by)]
}
/// The one of two colours that is better told from `ground`.
pub fn other(ground: Color, a: Color, b: Color) -> Color {
    let light = |c: Color| (c >> 16 & 255) * 3 + (c >> 8 & 255) * 6 + (c & 255);
    if light(a).abs_diff(light(ground)) >= light(b).abs_diff(light(ground)) { a } else { b }
}

impl Look {
    /// The colour it has where nothing is on it.
    pub fn plate(&self) -> Color {
        self.plate
    }
    /// A line goes round it.
    fn lined(&self) -> bool {
        self.cv.get(self.shape.w as i32 / 2, 0) != self.plate
    }
    /// The colour of a part of it at (u, v), each 0 to 1 across that: its plate outside.
    fn sample(&self, r: Rect, u: f32, v: f32) -> Color {
        let (x, y) = (((u * r.width() as f32 - 0.5) * 256.0).round() as i32, ((v * r.height() as f32 - 0.5) * 256.0).round() as i32);
        let (fx, fy, x, y) = ((x & 255) as u32, (y & 255) as u32, x >> 8, y >> 8);
        let of = |x: i32, y: i32| if (0..r.width()).contains(&x) && (0..r.height()).contains(&y) { self.cv.px[((r.y0 + y) * self.shape.w as i32 + r.x0 + x) as usize] } else { self.plate };
        between(of(x, y), of(x + 1, y), of(x, y + 1), of(x + 1, y + 1), fx, fy)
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
    use violet::faceplate as fp;
    use violet::{H, W};

    const GROUND: Color = 0xFFFF_FFFF;
    const SIGN: Rect = Rect { x0: 40, y0: 180, x1: 150, y1: 300 };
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
        let look = Look::of(tile(w, h), &Shape::of(332, 332), GROUND, SIGN);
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
        let look = Look::of(tile(332, 332), &Shape::of(332, 332), GROUND, SIGN);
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
        let look = Look::of(tile(332, 162), &Shape::of(332, 162), GROUND, SIGN);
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
        let looks: Vec<Look> = (0..10).map(|_| Look::of(tile(332, 332), &shape, GROUND, SIGN)).collect();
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
#[cfg(test)]
mod grown;
