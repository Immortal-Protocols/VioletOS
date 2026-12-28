//! The soft edges (version 22): what scrolls goes softly out of sight under what stands at the head and at the foot of a page. It gets out of focus and pale little by little, from
//! `RUN` points before it reaches a bar, and the bar itself stands clear over it. The owner, 27 December: "when something scrolls to the top there should be this slight darker, natural, soft,
//! progressive blur … universally in the OS, so I don't have to do that individually for every single app. The same thing applies to the bottom edge."
//!
//! An application draws what scrolls over all of its page, to the glass at both ends, and then, before anything that stands still:
//!
//! ```ignore
//! let soft = edges::Page::new().head(88.0, off).foot(732.0, most - off).under(cv); // what stands at the head ends at 88, the highest thing at the foot begins at 732
//! // … what scrolls …
//! soft.lay(cv);
//! ```
//!
//! That is right for a page drawn whole and for any part of it (the light in a sign, a pressed row): `under` has a little more drawn round a part, for the blur looks beyond it, and `lay` puts
//! back what was there. Who draws the whole of an edge each time may say only `edges::head(cv, 88.0, off)` and `edges::foot(cv, 732.0, most - off)` after what scrolls.
//!
//! **It reaches in as little as it can** (version 23, 760 of the canvas; the owner, 27 December, late, of the 40 points it had and of iOS's course: "too strong on light, reaching too far in … generally the top edge blur and
//! the bottom edge blur is slightly too strong and reaches too far in"): where a bar begins a row is a tenth paler and hardly out of focus. All the rest of it lies under what stands there.
//!
//! The course of both was measured on iOS 27 (docs/design/os-store/v22.md), and then made half as long and a third as strong before the bar; how it is drawn is ours. A row out of focus is not a sharp one with a haze over it: there are four pictures of what is
//! under the edge, each further out of focus than the last (`LEVELS`), and every row is mixed from the two its own focus lies between. The soft ones are small pictures (a half and a quarter
//! each way), filtered so that nothing flickers in them while the page moves by single pixels. All of it is whole numbers: a ground stays exactly what it is, and a part is exactly the whole.
use super::{studio::GROUND, SCALE};
use crate::{Canvas, Color, Rect};
use std::cell::RefCell;

/// So far before a bar it begins (points).
pub const RUN: f32 = 20.0;
/// Where the line with the time and the charge ends: the head of a page on which nothing else stands there.
pub const TIME: f32 = 36.0;
/// It is all there once so much of the page has gone under it.
const APPEARS: f32 = 16.0;
/// So far round a pixel the blur looks (device pixels): six cells of a small picture, and what is left of the one the pixel is in.
const LOOKS: i32 = 28;

/// How much of the ground lies over a row, and how far it is out of focus (points), `u` points in from where the edge begins.
/// (iOS stops at 0.7: under a glass bar of its own. Ours has only words there, a page's name and the time, which have to be read: so once it is under them it gets on quickly, to three quarters at a name and nine tenths at the time.)
const SHARE: [(f32, f32); 16] = [(0.0, 0.0), (4.0, 0.004), (8.0, 0.018), (12.0, 0.04), (16.0, 0.07), (20.0, 0.11), (24.0, 0.165), (28.0, 0.24), (33.0, 0.355), (38.0, 0.48), (44.0, 0.62), (50.0, 0.735), (58.0, 0.835), (68.0, 0.90), (82.0, 0.94), (108.0, 0.965)];
const FOCUS: [(f32, f32); 11] = [(0.0, 0.0), (6.0, 0.2), (10.0, 0.4), (14.0, 0.6), (20.0, 0.85), (27.0, 1.3), (34.0, 1.9), (40.0, 2.4), (47.0, 3.0), (57.0, 3.5), (74.0, 3.87)];

/// So long is an edge (points) that has the whole of that course. A shorter one, on a page on which nothing but the time stands, goes through it faster, and more so the nearer it comes to the glass: before the bar it
/// is the same everywhere.
const LONG: f32 = 108.0;
/// And so long is one that ends by itself (`head_ends`).
const ENDS: f32 = 32.0;

/// The page itself and four pictures of it out of focus: how far each is (points). The first is in the page's own size, the second in a half, the others in a quarter of it each way.
const LEVELS: [f32; 5] = [0.0, 0.354, 1.11, 2.23, 3.87];

/// What stands at the two ends of a page that scrolls.
#[derive(Clone, Copy, Default)]
pub struct Page {
    head: Option<[f32; 2]>,
    /// All of the head's course lies before its bar, and what is over that is not touched (`head_ends`).
    ends: bool,
    foot: Option<[f32; 3]>,
    ground: Option<Color>,
}

/// The edge at the head of a page on the system's ground: what stands there ends at `bar` (points from the top), and the page is scrolled by `off`.
pub fn head(cv: &mut Canvas, bar: f32, off: f32) {
    Page::new().head(bar, off).over(cv);
}
/// The edge at its foot: the highest thing that stands there begins at `bar`, and so much of the page (`left`) is still below what is seen.
pub fn foot(cv: &mut Canvas, bar: f32, left: f32) {
    Page::new().foot(bar, left).over(cv);
}
/// The same on another ground (her pages are black).
pub fn head_on(cv: &mut Canvas, bar: f32, off: f32, ground: Color) {
    Page::new().head(bar, off).on(ground).over(cv);
}
pub fn foot_on(cv: &mut Canvas, bar: f32, left: f32, ground: Color) {
    Page::new().foot(bar, left).on(ground).over(cv);
}

/// How much of an edge there is when so much of the page has gone under it.
pub fn there(gone: f32) -> f32 {
    super::spring::smoothstep(0.0, APPEARS, gone)
}

impl Page {
    pub fn new() -> Self {
        Self::default()
    }
    /// What stands at the head ends at `bar`; the page is scrolled by `off`.
    pub fn head(mut self, bar: f32, off: f32) -> Self {
        (self.head, self.ends) = (Some([bar, there(off)]), false);
        self
    }
    /// The same for a place in the middle of a page, where something stands over what scrolls but does not hide it (Violet's ring, over what is said): by `bar` all of it is out of sight. It
    /// is the same course over `ENDS` points before that, gone through faster; what is over `bar` is left alone, and nothing that scrolls may be drawn there.
    pub fn head_ends(mut self, bar: f32, off: f32) -> Self {
        (self.head, self.ends) = (Some([bar, there(off)]), true);
        self
    }
    /// The highest thing at the foot begins at `bar`; so much of the page is still below what is seen.
    pub fn foot(self, bar: f32, left: f32) -> Self {
        self.foot_to(bar, f32::MAX, left)
    }
    /// The same where the glass ends at `low` for the page: something stands there from side to side (a keyboard).
    pub fn foot_to(mut self, bar: f32, low: f32, left: f32) -> Self {
        self.foot = Some([bar, low, there(left)]);
        self
    }
    /// The same, and so much of it (0 to 1), whatever is still below.
    pub fn foot_there(mut self, bar: f32, there: f32) -> Self {
        self.foot = Some([bar, f32::MAX, there]);
        self
    }
    pub fn on(mut self, ground: Color) -> Self {
        self.ground = Some(ground);
        self
    }

    /// The two edges on a canvas so many pixels wide and high, none where there is none now.
    fn bands(&self, w: usize, h: usize) -> [Option<Band>; 2] {
        let high = h as f32 / SCALE;
        let band = |from: f32, glass: f32, there: f32, ends: bool| {
            let (a, b) = (from.min(glass).max(0.0), from.max(glass).min(high));
            (there > 0.0 && b > a).then(|| Band { from: from * SCALE, down: glass > from, there, long: b - a, ends, on: Rect::new(0, (a * SCALE).floor() as i32, w as i32, (b * SCALE).ceil() as i32) })
        };
        [self.head.and_then(|[bar, there]| band(bar + if self.ends { ENDS } else { RUN }, if self.ends { bar } else { 0.0 }, there, self.ends)), self.foot.and_then(|[bar, low, there]| band(bar - RUN, low.min(high), there, false))]
    }

    /// How much of the ground lies over the row `y` of the glass (device pixels), 0 to 1.
    pub fn pale(&self, y: i32) -> f32 {
        self.bands(crate::W, crate::H).iter().flatten().filter(|b| (b.on.y0..b.on.y1).contains(&y)).map(|b| b.row(y).ground as f32 / 256.0).fold(0.0, f32::max)
    }
    /// What changes in `part` of the glass is seen as far as this: an edge spreads it.
    pub fn reach(&self, part: Rect) -> Rect {
        self.bands(crate::W, crate::H).iter().flatten().fold(part, |all, band| {
            let r = part.intersect(band.on);
            if r.is_empty() { all } else { all.union(around(r).intersect(band.on)) }
        })
    }

    /// Before what scrolls is drawn: round a part that an edge lies on, a little more of the page has to be drawn.
    pub fn under(self, cv: &mut Canvas) -> Soft {
        let clip = cv.clip();
        let wide = self.bands(cv.w, cv.h).iter().flatten().map(|b| clip.intersect(b.on)).filter(|r| !r.is_empty()).fold(clip, |all, r| all.union(around(r))).intersect(cv.bounds());
        let mut kept = Vec::new();
        if wide != clip {
            for r in [Rect::new(wide.x0, wide.y0, wide.x1, clip.y0), Rect::new(wide.x0, clip.y1, wide.x1, wide.y1), Rect::new(wide.x0, clip.y0, clip.x0, clip.y1), Rect::new(clip.x1, clip.y0, wide.x1, clip.y1)] {
                if !r.is_empty() {
                    kept.push((r, (r.y0..r.y1).flat_map(|y| cv.px[y as usize * cv.w + r.x0 as usize..y as usize * cv.w + r.x1 as usize].iter().copied()).collect()));
                }
            }
            cv.set_clip(wide);
        }
        Soft { page: self, clip, kept }
    }
    /// Over what scrolls, within what the canvas is clipped to (it has to hold all of an edge that it touches).
    pub fn over(self, cv: &mut Canvas) {
        let clip = cv.clip();
        Soft { page: self, clip, kept: Vec::new() }.lay(cv);
    }
}

fn around(r: Rect) -> Rect {
    Rect::new(r.x0 - LOOKS, r.y0 - LOOKS, r.x1 + LOOKS, r.y1 + LOOKS)
}

/// `page` where there is an edge at all: for an application that has other looks as well.
pub fn when(on: bool, page: Page, cv: &mut Canvas) -> Option<Soft> {
    on.then(|| page.under(cv))
}

/// The edges of a page whose scrolling part is being drawn.
#[must_use = "once what scrolls is drawn, `lay` it"]
pub struct Soft {
    page: Page,
    clip: Rect,
    kept: Vec<(Rect, Vec<Color>)>,
}
impl Soft {
    pub fn lay(self, cv: &mut Canvas) {
        let ground = self.page.ground.unwrap_or_else(|| cv.toned(GROUND)) | 0xFF00_0000;
        for band in self.page.bands(cv.w, cv.h).iter().flatten() {
            let part = self.clip.intersect(band.on);
            if !part.is_empty() {
                WORK.with_borrow_mut(|work| work.soften(cv, part, band, ground));
            }
        }
        for (r, px) in self.kept {
            for (y, row) in (r.y0..r.y1).zip(px.chunks_exact((r.x1 - r.x0) as usize)) {
                let at = y as usize * cv.w;
                cv.px[at + r.x0 as usize..at + r.x1 as usize].copy_from_slice(row);
            }
        }
        cv.set_clip(self.clip);
    }
}

/// One edge: where it begins (device pixels), whether it goes down from there, how much of it there is, how long it is (points), whether it ends by itself (`head_ends`), and what it lies on.
struct Band {
    from: f32,
    down: bool,
    there: f32,
    long: f32,
    ends: bool,
    on: Rect,
}
impl Band {
    fn row(&self, y: i32) -> Row {
        let at = y as f32 + 0.5;
        let u = if self.down { at - self.from } else { self.from - at } / SCALE;
        let u = if self.ends { u * LONG / ENDS } else { u + (LONG - self.long).max(0.0) * ((u - RUN) / (self.long - RUN).max(1.0)).max(0.0).powi(2) };
        // (where it ends by itself nothing at all is left)
        let all = if self.ends { SHARE[SHARE.len() - 1].1 } else { 1.0 };
        let ground = (course(&SHARE, u) / all * self.there * 256.0).round() as u32;
        // (two blurs mixed are as wide as the mean of their squares)
        let wide = course(&FOCUS, u).powi(2) * self.there;
        let level = LEVELS[1..LEVELS.len() - 1].partition_point(|s| s * s <= wide);
        let (a, b) = (LEVELS[level].powi(2), LEVELS[level + 1].powi(2));
        let second = ((256 - ground) as f32 * ((wide - a) / (b - a)).clamp(0.0, 1.0)).round() as u32;
        Row { ground, level, share: [256 - ground - second, second] }
    }
}

/// What a row is made of, in 256ths: how much of the ground, and of two of the pictures, `level` and the next.
struct Row {
    ground: u32,
    level: usize,
    share: [u32; 2],
}
impl Row {
    fn needs(&self, level: usize) -> bool {
        (0..2).any(|n| self.level + n == level && self.share[n] > 0)
    }
}

fn course(stops: &[(f32, f32)], u: f32) -> f32 {
    let k = stops.partition_point(|p| p.0 <= u);
    if k == 0 {
        return stops[0].1;
    }
    let Some(&(b, vb)) = stops.get(k) else { return stops[k - 1].1 };
    let (a, va) = stops[k - 1];
    va + (vb - va) * (u - a) / (b - a)
}

thread_local!(static WORK: RefCell<Work> = RefCell::default());

/// What it is worked out in, kept from frame to frame.
#[derive(Default)]
struct Work {
    half: Small,
    quarter: Small,
    far: Small,
    other: Vec<u16>,
    rows: Vec<Row>,
    /// Rows of the page softened from side to side, three in turn, and one of them softened up and down as well.
    lines: [Turn; 3],
    first: Vec<Color>,
    /// Rows of the three small pictures drawn out to the page's size, two of each in turn.
    drawn: [[Turn; 2]; 3],
}
/// A row, and which one it is.
#[derive(Default)]
pub(super) struct Turn {
    pub(super) of: Option<i32>,
    pub(super) px: Vec<Color>,
}
impl Turn {
    /// It is to be row `of` from now on, `long` pixels. False: it is that already.
    fn takes(&mut self, of: i32, long: usize) -> bool {
        self.px.resize(long, 0);
        self.of.replace(of) != Some(of)
    }
}

impl Work {
    fn soften(&mut self, cv: &mut Canvas, part: Rect, band: &Band, ground: Color) {
        self.rows.clear();
        self.rows.extend((part.y0..part.y1).map(|y| band.row(y)));
        // which rows of the page a picture is wanted for
        let wanted = |rows: &[Row], from: usize, to: usize| {
            let needs = |r: &Row| (from..=to).any(|level| r.needs(level));
            Some([part.y0 + rows.iter().position(needs)? as i32, part.y0 + rows.iter().rposition(needs)? as i32 + 1])
        };
        if let Some(r) = wanted(&self.rows, 2, 2) {
            // (its filter looks two cells round, what draws it out one more)
            self.half.take(cv, 2, [part.x0, part.x1], r, 3);
            self.half.soft(&mut self.other, 1);
            self.half.soft(&mut self.other, 1);
        }
        if let Some(r) = wanted(&self.rows, 3, 4) {
            let far = wanted(&self.rows, 4, 4).is_some();
            self.quarter.take(cv, 4, [part.x0, part.x1], r, if far { 6 } else { 3 });
            self.quarter.soft(&mut self.other, 1);
            self.quarter.soft(&mut self.other, 1);
            if far {
                self.far.copy(&self.quarter);
                self.far.soft(&mut self.other, 2);
                self.far.soft(&mut self.other, 1);
            }
        }
        self.lines.iter_mut().chain(self.drawn.iter_mut().flatten()).for_each(|t| t.of = None);
        let (w, wide) = (cv.w, (part.x1 - part.x0) as usize);
        for n in 0..self.rows.len() {
            let y = part.y0 + n as i32;
            let Row { ground: over, level, share } = self.rows[n];
            // (a row is written over the sharp one: what the next one wants of it is taken before)
            let now = self.rows[n].needs(1);
            if now || self.rows.get(n + 1).is_some_and(|r| r.needs(1)) {
                self.line(cv, part, y);
            }
            if now {
                self.line(cv, part, y - 1);
                self.line(cv, part, y + 1);
                self.first.resize(wide, 0);
                let [a, b, c] = [y - 1, y, y + 1].map(|y| &self.lines[y.rem_euclid(3) as usize].px[..]);
                between(a, c, b, &mut self.first);
            }
            if level == 0 && share[0] == 256 {
                continue;
            }
            let mut from = From::none();
            let mut own = 0;
            for (level, share) in [(level, share[0]), (level + 1, share[1])].into_iter().filter(|s| s.1 > 0) {
                if level >= 2 {
                    let small = [&self.half, &self.quarter, &self.far][level - 2];
                    for (j, _) in small.rows_of(y) {
                        small.draw_out(&mut self.drawn[level - 2][j.rem_euclid(2) as usize], j, part);
                    }
                }
                let _ = share;
            }
            for (level, share) in [(level, share[0]), (level + 1, share[1])].into_iter().filter(|s| s.1 > 0) {
                match level {
                    0 => own = share,
                    1 => from.add(&self.first, share),
                    _ => {
                        let small = [&self.half, &self.quarter, &self.far][level - 2];
                        let [(near, of), (next, _)] = small.rows_of(y);
                        let near_share = (share * of + 4) >> 3;
                        let skip = (part.x0 - small.left(part)) as usize;
                        from.add(&self.drawn[level - 2][near.rem_euclid(2) as usize].px[skip..], near_share);
                        from.add(&self.drawn[level - 2][next.rem_euclid(2) as usize].px[skip..], share - near_share);
                    }
                }
            }
            let start = y as usize * w + part.x0 as usize;
            mix(&mut cv.px[start..start + wide], own, from.all(), ground, over);
        }
    }

    /// Row `y` of the page, softened from side to side.
    fn line(&mut self, cv: &Canvas, part: Rect, y: i32) {
        let wide = (part.x1 - part.x0) as usize;
        let turn = &mut self.lines[y.rem_euclid(3) as usize];
        if !turn.takes(y, wide) {
            return;
        }
        let row = &cv.px[y.clamp(0, cv.h as i32 - 1) as usize * cv.w..][..cv.w];
        let (x0, x1) = (part.x0 as usize, part.x1 as usize);
        // (a page has nothing beyond its own sides: there the pixel at the side is meant)
        let (a, b) = (x0.max(1), x1.min(cv.w - 1).max(x0.max(1)));
        between(&row[a - 1..b - 1], &row[a + 1..b + 1], &row[a..b], &mut turn.px[a - x0..b - x0]);
        for x in (x0..a).chain(b..x1) {
            turn.px[x - x0] = one(row[x.max(1) - 1], row[(x + 1).min(cv.w - 1)], row[x]);
        }
    }
}

/// The rows a row is mixed from, and how much of each (256ths).
pub(super) struct From<'a> {
    of: [(&'a [Color], u32); 4],
    n: usize,
}
impl<'a> From<'a> {
    pub(super) fn none() -> Self {
        From { of: [(&[], 0); 4], n: 0 }
    }
    pub(super) fn add(&mut self, row: &'a [Color], share: u32) {
        // (a share is a byte)
        if share == 256 {
            self.add(row, 128);
            return self.add(row, 128);
        }
        if share > 0 {
            self.of[self.n] = (row, share);
            self.n += 1;
        }
    }
    pub(super) fn all(&self) -> &[(&'a [Color], u32)] {
        &self.of[..self.n]
    }
}

/// A small picture: four values a cell, each a colour's 8 bits and 8 finer ones, over the cells from `x0` and `y0` on.
#[derive(Default)]
pub(super) struct Small {
    pub(super) v: Vec<u16>,
    /// The size of a cell (device pixels).
    each: i32,
    pub(super) x0: i32,
    pub(super) y0: i32,
    pub(super) w: usize,
    pub(super) h: usize,
}
impl Small {
    /// The page over the rows and columns `xs` and `ys`, and `more` cells round them. (Beyond its sides a page goes on as it is there.)
    fn take(&mut self, cv: &Canvas, each: i32, xs: [i32; 2], ys: [i32; 2], more: i32) {
        self.take_of(&cv.px, [cv.w, cv.h], each, xs, ys, more);
    }
    /// The same of a picture `size` wide and high.
    pub(super) fn take_of(&mut self, px: &[Color], size: [usize; 2], each: i32, xs: [i32; 2], ys: [i32; 2], more: i32) {
        let [wide, high] = size;
        let cells = |[a, b]: [i32; 2]| (a / each - more, (b + each - 1) / each + more);
        let ((x0, x1), (y0, y1)) = (cells(xs), cells(ys));
        *self = Small { v: std::mem::take(&mut self.v), each, x0, y0, w: (x1 - x0) as usize, h: (y1 - y0) as usize };
        let long = self.w * 4;
        self.v.resize(long * self.h, 0);
        let (across, down) = ((wide as i32 - 1) / each, (high as i32 - 1) / each);
        // (whole cells of the page, and the last one, which may be cut)
        let (a, b) = (x0.max(0), x1.min(wide as i32 / each));
        for j in y0.max(0)..y1.min(down + 1) {
            let rows: [&[Color]; 4] = std::array::from_fn(|k| &px[(j * each + k as i32).min(high as i32 - 1) as usize * wide..][..wide]);
            let out = &mut self.v[(j - y0) as usize * long..][..long];
            let inner = &mut out[(a - x0) as usize * 4..(b - x0) as usize * 4];
            if each == 2 { sums_2([rows[0], rows[1]], a as usize * 2, inner) } else { sums_4(rows, a as usize * 4, inner) }
            if b <= across && b < x1 {
                let mut cell = [0u32; 4];
                for row in &rows[..each as usize] {
                    for k in 0..each {
                        let p = row[(b * each + k).min(wide as i32 - 1) as usize].to_le_bytes();
                        cell.iter_mut().zip(p).for_each(|(c, v)| *c += v as u32);
                    }
                }
                let finer = 256 / (each * each) as u32;
                out[(b - x0) as usize * 4..][..4].iter_mut().zip(cell).for_each(|(o, c)| *o = (c * finer) as u16);
            }
            let (first, last) = ((a - x0) as usize * 4, (across.min(x1 - 1) - x0) as usize * 4);
            let (l, r) = ([out[first], out[first + 1], out[first + 2], out[first + 3]], [out[last], out[last + 1], out[last + 2], out[last + 3]]);
            out[..first].chunks_exact_mut(4).for_each(|c| c.copy_from_slice(&l));
            out[last + 4..].chunks_exact_mut(4).for_each(|c| c.copy_from_slice(&r));
        }
        for j in y0..0.min(y1) {
            self.v.copy_within((0 - y0) as usize * long..(1 - y0) as usize * long, (j - y0) as usize * long);
        }
        for j in down + 1..y1 {
            self.v.copy_within((down - y0) as usize * long..(down + 1 - y0) as usize * long, (j - y0) as usize * long);
        }
    }
    fn copy(&mut self, of: &Small) {
        let mut v = std::mem::take(&mut self.v);
        v.clear();
        v.extend_from_slice(&of.v);
        *self = Small { v, ..*of };
    }
    /// Each cell a half of itself and a quarter of the two `step` cells from it, from side to side and then up and down. (Twice with the next ones: what is as fine as the cells, and would flicker, is
    /// gone.) The outermost cells stay: nobody looks at them.
    pub(super) fn soft(&mut self, other: &mut Vec<u16>, step: usize) {
        let (long, by) = (self.w * 4, step * 4);
        other.resize(self.v.len(), 0);
        for (row, out) in self.v.chunks_exact(long).zip(other.chunks_exact_mut(long)) {
            out[..by].copy_from_slice(&row[..by]);
            out[long - by..].copy_from_slice(&row[long - by..]);
            between_16(&row[..long - 2 * by], &row[2 * by..], &row[by..long - by], &mut out[by..long - by]);
        }
        let end = self.v.len();
        self.v[..step * long].copy_from_slice(&other[..step * long]);
        self.v[end - step * long..].copy_from_slice(&other[end - step * long..]);
        between_16(&other[..end - 2 * step * long], &other[2 * step * long..], &other[step * long..end - step * long], &mut self.v[step * long..end - step * long]);
    }
    /// The two rows of cells a row of the page lies between, and how much of the first (8ths).
    pub(super) fn rows_of(&self, y: i32) -> [(i32, u32); 2] {
        let (j, at) = (y.div_euclid(self.each), y.rem_euclid(self.each));
        let (of, up) = match (self.each, at) {
            (2, 0) => (6, true),
            (2, _) => (6, false),
            (_, 0) => (5, true),
            (_, 1) => (7, true),
            (_, 2) => (7, false),
            _ => (5, false),
        };
        [(j, of), (if up { j - 1 } else { j + 1 }, 8 - of)]
    }
    /// The first pixel of what is drawn out for a part.
    pub(super) fn left(&self, part: Rect) -> i32 {
        part.x0 / self.each * self.each
    }
    pub(super) fn draw_out(&self, to: &mut Turn, j: i32, part: Rect) {
        let left = self.left(part);
        let cells = ((part.x1 - left + self.each - 1) / self.each) as usize;
        if !to.takes(j, cells * self.each as usize) {
            return;
        }
        let from = ((j - self.y0) as usize * self.w + (left / self.each - self.x0) as usize) * 4;
        let row = &self.v[from - 4..from + cells * 4 + 4];
        if self.each == 2 { twice(row, &mut to.px) } else { fourfold(row, &mut to.px) }
    }
}

// What is done to every pixel. The means of two are taken without a bit more than they have: `a & b` is what both have, `a ^ b` what one of them has.

/// A half of `c` and a quarter of `a` and of `b`, colour by colour.
#[inline(always)]
fn one(a: Color, b: Color, c: Color) -> Color {
    let ends = (a & b) + (((a ^ b) & 0xFEFE_FEFE) >> 1);
    (ends | c) - (((ends ^ c) & 0xFEFE_FEFE) >> 1)
}
fn between(a: &[Color], b: &[Color], c: &[Color], out: &mut [Color]) {
    for (((a, b), c), out) in a.iter().zip(b).zip(c).zip(out) {
        *out = one(*a, *b, *c);
    }
}
#[inline(always)]
fn mean(a: u16, b: u16) -> u16 {
    (a & b) + ((a ^ b) >> 1)
}
fn between_16(a: &[u16], b: &[u16], c: &[u16], out: &mut [u16]) {
    for (((a, b), c), out) in a.iter().zip(b).zip(c).zip(out) {
        let ends = mean(*a, *b);
        *out = (ends | c) - ((ends ^ c) >> 1);
    }
}

#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
pub(super) use neon::mix;
#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
use neon::{fourfold, sums_2, sums_4, twice};
#[cfg(not(all(target_arch = "aarch64", target_feature = "neon")))]
pub(super) use plain::mix;
#[cfg(not(all(target_arch = "aarch64", target_feature = "neon")))]
use plain::{fourfold, sums_2, sums_4, twice};

/// The five that need more than one pixel for one: as they are meant …
#[cfg(any(test, not(all(target_arch = "aarch64", target_feature = "neon"))))]
mod plain {
    use super::*;

    fn sums(rows: &[&[Color]], x: usize, out: &mut [u16]) {
        let each = rows.len();
        for (i, cell) in out.chunks_exact_mut(4).enumerate() {
            let mut sum = [0u32; 4];
            for row in rows {
                for p in &row[x + i * each..x + (i + 1) * each] {
                    sum.iter_mut().zip(p.to_le_bytes()).for_each(|(s, v)| *s += v as u32);
                }
            }
            cell.iter_mut().zip(sum).for_each(|(c, s)| *c = (s * (256 / (each * each) as u32)) as u16);
        }
    }
    pub fn sums_2(rows: [&[Color]; 2], x: usize, out: &mut [u16]) {
        sums(&rows, x, out);
    }
    pub fn sums_4(rows: [&[Color]; 4], x: usize, out: &mut [u16]) {
        sums(&rows, x, out);
    }
    fn pixel(of: impl Fn(usize) -> u16) -> Color {
        u32::from_le_bytes(std::array::from_fn(|c| ((of(c) as u32 + 128) >> 8) as u8))
    }
    /// A row of cells drawn out, straight between their middles. `row` has a cell more at either end.
    pub fn twice(row: &[u16], out: &mut [Color]) {
        for (i, px) in out.chunks_exact_mut(2).enumerate() {
            let at = |n: usize, c: usize| row[(i + n) * 4 + c];
            for (px, side) in px.iter_mut().zip([0, 2]) {
                *px = pixel(|c| mean(at(1, c), mean(at(1, c), at(side, c))));
            }
        }
    }
    pub fn fourfold(row: &[u16], out: &mut [Color]) {
        for (i, px) in out.chunks_exact_mut(4).enumerate() {
            let at = |n: usize, c: usize| row[(i + n) * 4 + c];
            for (px, (side, far)) in px.iter_mut().zip([(0, true), (0, false), (2, false), (2, true)]) {
                *px = pixel(|c| mean(at(1, c), mean(if far { at(side, c) } else { at(1, c) }, mean(at(1, c), at(side, c)))));
            }
        }
    }
    /// `own` of itself, `over` of the ground, and the rest from other rows.
    pub fn mix(row: &mut [Color], own: u32, from: &[(&[Color], u32)], ground: Color, over: u32) {
        let halves = |p: Color| [p & 0x00FF_00FF, (p >> 8) & 0x00FF_00FF];
        let g = halves(ground).map(|v| v * over + 0x0080_0080);
        for (x, p) in row.iter_mut().enumerate() {
            let mut sum = g;
            for (px, share) in std::iter::once((*p, own)).chain(from.iter().map(|(r, share)| (r[x], *share))) {
                sum.iter_mut().zip(halves(px)).for_each(|(s, v)| *s += v * share);
            }
            *p = 0xFF00_0000 | ((sum[0] >> 8) & 0x00FF_00FF) | (sum[1] & 0xFF00_FF00);
        }
    }
}

/// … and as the phone's processor does them, several pixels at once.
#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
mod neon {
    use super::*;
    use std::arch::aarch64::*;

    pub fn sums_4(rows: [&[Color]; 4], x: usize, out: &mut [u16]) {
        let cells = out.len() / 4;
        let rows = rows.map(|r| r[x..x + cells * 4].as_ptr() as *const u8);
        // SAFETY: every row has 16 bytes for each of the cells from `x` on (sliced above), `out` 8.
        unsafe {
            for i in 0..cells {
                let [a, b, c, d] = rows.map(|r| vld1q_u8(r.add(i * 16)));
                let low = vaddq_u16(vaddl_u8(vget_low_u8(a), vget_low_u8(b)), vaddl_u8(vget_low_u8(c), vget_low_u8(d)));
                let high = vaddq_u16(vaddl_high_u8(a, b), vaddl_high_u8(c, d));
                let two = vaddq_u16(low, high);
                vst1_u16(out.as_mut_ptr().add(i * 4), vshl_n_u16::<4>(vadd_u16(vget_low_u16(two), vget_high_u16(two))));
            }
        }
    }
    pub fn sums_2(rows: [&[Color]; 2], x: usize, out: &mut [u16]) {
        let cells = out.len() / 4;
        let rows = rows.map(|r| r[x..x + cells * 2].as_ptr() as *const u8);
        // SAFETY: every row has 8 bytes for each of the cells from `x` on (sliced above), `out` 8.
        unsafe {
            for i in 0..cells {
                let two = vaddl_u8(vld1_u8(rows[0].add(i * 8)), vld1_u8(rows[1].add(i * 8)));
                vst1_u16(out.as_mut_ptr().add(i * 4), vshl_n_u16::<6>(vadd_u16(vget_low_u16(two), vget_high_u16(two))));
            }
        }
    }
    pub fn twice(row: &[u16], out: &mut [Color]) {
        let cells = out.len() / 2;
        assert!(row.len() >= (cells + 2) * 4);
        // SAFETY: a cell and the two beside it are in `row` (there is one more at either end), its two pixels in `out`.
        unsafe {
            for i in 0..cells {
                let at = |n: usize| vld1_u16(row.as_ptr().add((i + n) * 4));
                let (l, c, r) = (at(0), at(1), at(2));
                let two = vcombine_u16(vhadd_u16(c, vhadd_u16(c, l)), vhadd_u16(c, vhadd_u16(c, r)));
                vst1_u8(out.as_mut_ptr().add(i * 2) as *mut u8, vrshrn_n_u16::<8>(two));
            }
        }
    }
    pub fn fourfold(row: &[u16], out: &mut [Color]) {
        let cells = out.len() / 4;
        assert!(row.len() >= (cells + 2) * 4);
        // SAFETY: a cell and the two beside it are in `row` (there is one more at either end), its four pixels in `out`.
        unsafe {
            for i in 0..cells {
                let at = |n: usize| vld1_u16(row.as_ptr().add((i + n) * 4));
                let (l, c, r) = (at(0), at(1), at(2));
                let own = vcombine_u16(c, c);
                // (the middle between it and the one to its left, and to its right)
                let ends = vcombine_u16(l, r);
                let half = vhaddq_u16(own, ends);
                let (far, near) = (vhaddq_u16(own, vhaddq_u16(ends, half)), vhaddq_u16(own, vhaddq_u16(own, half)));
                let (left, right) = (vcombine_u16(vget_low_u16(far), vget_low_u16(near)), vcombine_u16(vget_high_u16(near), vget_high_u16(far)));
                vst1q_u8(out.as_mut_ptr().add(i * 4) as *mut u8, vcombine_u8(vrshrn_n_u16::<8>(left), vrshrn_n_u16::<8>(right)));
            }
        }
    }
    pub fn mix(row: &mut [Color], own: u32, from: &[(&[Color], u32)], ground: Color, over: u32) {
        let rows: [*const Color; 4] = std::array::from_fn(|k| from.get(k).map_or(std::ptr::null(), |f| f.0[..row.len()].as_ptr()));
        let shares: [u8; 4] = std::array::from_fn(|k| from.get(k).map_or(0, |f| f.1 as u8));
        // SAFETY: each of the rows counted is as long as `row` (sliced above).
        unsafe {
            let done = match (own > 0, from.len()) {
                (true, 0) => of::<true, 0>(row, own, rows, shares, ground, over),
                (true, 1) => of::<true, 1>(row, own, rows, shares, ground, over),
                (false, 1) => of::<false, 1>(row, own, rows, shares, ground, over),
                (false, 2) => of::<false, 2>(row, own, rows, shares, ground, over),
                (false, 3) => of::<false, 3>(row, own, rows, shares, ground, over),
                (false, 4) => of::<false, 4>(row, own, rows, shares, ground, over),
                _ => 0,
            };
            let left: [(&[Color], u32); 4] = std::array::from_fn(|k| from.get(k).map_or((&[][..], 0), |f| (&f.0[done..], f.1)));
            the_rest(&mut row[done..], own, &left[..from.len()], ground, over);
        }
    }
    /// The last pixels of a row, fewer than are done at once.
    fn the_rest(row: &mut [Color], own: u32, from: &[(&[Color], u32)], ground: Color, over: u32) {
        let halves = |p: Color| [p & 0x00FF_00FF, (p >> 8) & 0x00FF_00FF];
        for (x, p) in row.iter_mut().enumerate() {
            let mut sum = halves(ground).map(|v| v * over + 0x0080_0080);
            for (px, share) in std::iter::once((*p, own)).chain(from.iter().map(|(r, share)| (r[x], *share))) {
                sum.iter_mut().zip(halves(px)).for_each(|(s, v)| *s += v * share);
            }
            *p = 0xFF00_0000 | ((sum[0] >> 8) & 0x00FF_00FF) | (sum[1] & 0xFF00_FF00);
        }
    }
    /// How many pixels are done. (`own` is less than all of it: a row that is only itself is not touched.)
    #[inline(always)]
    unsafe fn of<const OWN: bool, const N: usize>(row: &mut [Color], own: u32, rows: [*const Color; 4], shares: [u8; 4], ground: Color, over: u32) -> usize {
        let done = row.len() & !3;
        let ground = vmlaq_n_u16(vdupq_n_u16(128), vmovl_u8(vreinterpret_u8_u32(vdup_n_u32(ground))), over as u16);
        let (own, shares, whole) = (vdup_n_u8(own as u8), shares.map(|s| vdup_n_u8(s)), vdupq_n_u32(0xFF00_0000));
        let to = row.as_mut_ptr();
        let mut x = 0;
        while x < done {
            let (mut low, mut high) = (ground, ground);
            if OWN {
                let p = vld1q_u8(to.add(x) as *const u8);
                (low, high) = (vmlal_u8(low, vget_low_u8(p), own), vmlal_u8(high, vget_high_u8(p), own));
            }
            for k in 0..N {
                let p = vld1q_u8(rows[k].add(x) as *const u8);
                (low, high) = (vmlal_u8(low, vget_low_u8(p), shares[k]), vmlal_u8(high, vget_high_u8(p), shares[k]));
            }
            let p = vcombine_u8(vshrn_n_u16::<8>(low), vshrn_n_u16::<8>(high));
            vst1q_u32(to.add(x), vorrq_u32(vreinterpretq_u32_u8(p), whole));
            x += 4;
        }
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page nobody could draw: every pixel is another colour, the same ones each time.
    fn noise(w: usize, h: usize) -> Canvas {
        let mut cv = Canvas::new(w, h);
        let mut n = 0x9E37_79B9u32;
        for p in cv.px.iter_mut() {
            n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *p = 0xFF00_0000 | (n >> 8);
        }
        cv
    }
    fn copy(of: &Canvas) -> Canvas {
        let mut cv = Canvas::new(of.w, of.h);
        cv.px.copy_from_slice(&of.px);
        cv
    }

    /// Nothing of it is there on a page that is not scrolled; scrolled, a row is the paler the nearer it is to the glass, and none is another than its neighbour by more than a hair.
    #[test]
    fn a_page_goes_softly_out_of_sight() {
        let mut cv = Canvas::new(crate::W, crate::H);
        cv.fill(cv.bounds(), 0xFF00_0000);
        head(&mut cv, 88.0, 0.0);
        foot(&mut cv, 732.0, 0.0);
        assert!(cv.px.iter().all(|p| *p == 0xFF00_0000));
        head(&mut cv, 88.0, 40.0);
        foot(&mut cv, 732.0, 400.0);
        let row = |y: usize| (cv.px[y * crate::W + 300] & 255) as i32;
        assert!((0..256).all(|y| (0..=4).contains(&(row(y) - row(y + 1)))), "at the head");
        assert!((1424..1599).all(|y| (0..=4).contains(&(row(y + 1) - row(y)))), "at the foot");
        assert!(row(0) > 238 && row(60) > 195 && row(220) == 0 && row(1420) == 0 && row(1599) > 205, "{:?}", [0, 60, 220, 1420, 1599].map(row));
        assert!((20..=32).contains(&row(176)) && (20..=32).contains(&row(1463)), "where a bar begins a row is a tenth paler, no more: {} {}", row(176), row(1463));
    }

    /// Under something that hides nothing it is all gone where that ends, and over it nothing is touched.
    #[test]
    fn in_the_middle_of_a_page_it_ends_by_itself() {
        let mut cv = Canvas::new(crate::W, crate::H);
        cv.fill(cv.bounds(), 0xFFFF_FFFF);
        let page = Page::new().head_ends(384.0, 30.0).on(0xFF00_0000);
        page.over(&mut cv);
        let row = |y: usize| (cv.px[y * crate::W + 300] & 255) as i32;
        assert!((0..768).all(|y| row(y) == 255) && (832..1600).all(|y| row(y) == 255), "only the {ENDS} points before it are another");
        assert!(row(768) <= 4 && row(831) >= 254 && (60..150).contains(&row(804)), "{} {} {}", row(768), row(831), row(804));
        assert!((768..831).all(|y| (0..=12).contains(&(row(y + 1) - row(y)))), "{:?}", (768..831).map(|y| row(y + 1) - row(y)).max());
        // (and a part of it is the whole there)
        let sharp = noise(crate::W, crate::H);
        let mut whole = copy(&sharp);
        page.over(&mut whole);
        let part = Rect::new(80, 800, 333, 812);
        let mut cv = Canvas::new(crate::W, crate::H);
        cv.set_clip(part);
        let soft = page.under(&mut cv);
        let clip = cv.clip();
        cv.copy_rows(&sharp, clip.y0, clip.y1);
        soft.lay(&mut cv);
        assert!((part.y0..part.y1).all(|y| (part.x0..part.x1).all(|x| cv.get(x, y) == whole.get(x, y))));
    }

    /// The ground of a page is exactly the same in it, whatever it is.
    #[test]
    fn a_ground_stays_what_it_is() {
        for ground in [0xFFFF_FFFFu32, 0xFF00_0000, 0xFFF4_F4F6, 0xFF12_3457] {
            let mut cv = Canvas::new(crate::W, crate::H);
            cv.fill(cv.bounds(), ground);
            let ground = cv.px[0];
            Page::new().head(88.0, 40.0).foot(732.0, 400.0).on(ground).over(&mut cv);
            assert_eq!(cv.px.iter().find(|p| **p != ground), None);
        }
    }

    /// Any part of a page drawn alone is what it is on the page drawn whole, and nothing round it is touched.
    #[test]
    fn a_part_drawn_alone_is_the_whole_page_there() {
        for (w, h) in [(720, 1600), (360, 460), (101, 330)] {
            let sharp = noise(w, h);
            let draw = |cv: &mut Canvas| {
                let clip = cv.clip();
                cv.copy_rows(&sharp, clip.y0, clip.y1);
            };
            let high = h as f32 / 2.0;
            for (off, left) in [(40.0, 400.0), (5.0, 9.0)] {
                // (the two edges of a page are further from each other than a blur looks)
                let page = Page::new().head((high / 8.0).min(60.0), off).foot(high - (high / 8.0).min(50.0), left);
                let mut whole = Canvas::new(w, h);
                let soft = page.under(&mut whole);
                draw(&mut whole);
                soft.lay(&mut whole);
                let (w, h) = (w as i32, h as i32);
                for part in [Rect::new(0, 0, w, 77), Rect::new(0, 77, w, h), Rect::new(13, 9, 14, 10), Rect::new(33, 60, 90, 171), Rect::new(w - 41, h - 90, w, h), Rect::new(3, 150, w - 2, h - 100), Rect::new(0, h - 1, 5, h)] {
                    let mut cv = Canvas::new(w as usize, h as usize);
                    cv.fill(cv.bounds(), 0xFF12_AB34);
                    cv.set_clip(part);
                    let soft = page.under(&mut cv);
                    draw(&mut cv);
                    soft.lay(&mut cv);
                    assert_eq!(cv.clip(), part);
                    for y in 0..h {
                        for x in 0..w {
                            let want = if part.contains(x, y) { whole.get(x, y) } else { 0xFF12_AB34 };
                            assert_eq!(cv.get(x, y), want, "{w}x{h}, {off} scrolled, part {part:?}, at {x}, {y}");
                        }
                    }
                }
            }
        }
    }

    /// Where something under an edge changes, the page looks another as far as `reach` says, and no further.
    #[test]
    fn a_change_is_seen_no_further_than_it_reaches() {
        let page = Page::new().head(88.0, 40.0).foot(732.0, 400.0);
        let draw = |sign: Color| {
            let mut cv = noise(crate::W, crate::H);
            for r in SIGNS {
                cv.fill(r, sign);
            }
            page.over(&mut cv);
            cv
        };
        const SIGNS: [Rect; 4] = [Rect::new(100, 60, 140, 100), Rect::new(400, 240, 440, 280), Rect::new(0, 1500, 9, 1600), Rect::new(300, 700, 340, 740)];
        let (a, b) = (draw(0xFFFF_FFFF), draw(0xFF00_0000));
        let reach = SIGNS.map(|r| page.reach(r));
        assert_eq!(reach[3], SIGNS[3]);
        for y in 0..crate::H as i32 {
            for x in 0..crate::W as i32 {
                assert!(a.get(x, y) == b.get(x, y) || reach.iter().any(|r| r.contains(x, y)), "{x}, {y}");
            }
        }
    }

    /// What is done with several pixels at once is what is meant.
    #[test]
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    fn several_at_once_are_the_same_as_one_by_one() {
        let cv = noise(720, 8);
        let row = |y: usize| &cv.px[y * 720..(y + 1) * 720];
        let (mut a, mut b) = (vec![0u16; 720], vec![0u16; 720]);
        neon::sums_4([row(0), row(1), row(2), row(3)], 0, &mut a);
        plain::sums_4([row(0), row(1), row(2), row(3)], 0, &mut b);
        assert_eq!(a, b);
        let (mut c, mut d) = (vec![0u16; 1440], vec![0u16; 1440]);
        neon::sums_2([row(0), row(1)], 0, &mut c);
        plain::sums_2([row(0), row(1)], 0, &mut d);
        assert_eq!(c, d);
        let (mut e, mut f) = (vec![0; 178 * 4], vec![0; 178 * 4]);
        neon::fourfold(&a, &mut e);
        plain::fourfold(&a, &mut f);
        assert_eq!(e, f);
        neon::twice(&a, &mut e[..356]);
        plain::twice(&a, &mut f[..356]);
        assert_eq!(e, f);
        for long in [720, 719, 5, 3] {
            for (own, shares, over) in [(200, vec![], 56), (100, vec![90], 66), (0, vec![255], 1), (0, vec![128, 128], 0), (0, vec![90, 20, 100], 46), (0, vec![60, 40, 50, 30], 76)] {
                let from: Vec<(&[Color], u32)> = shares.iter().enumerate().map(|(k, s)| (row(k + 2), *s)).collect();
                let (mut e, mut f) = (row(1)[..long].to_vec(), row(1)[..long].to_vec());
                neon::mix(&mut e, own, &from, 0xFFF4_F0E1, over);
                plain::mix(&mut f, own, &from, 0xFFF4_F0E1, over);
                assert_eq!(e, f, "{long} pixels, {own} {shares:?} {over}");
            }
        }
    }

    /// "This should be a universal thing, so I don't have to do that individually for every single app": an application of the system that has something to scroll has the
    /// edges (its own, or those of a store's page), or it is named here with the reason.
    #[test]
    fn every_application_that_scrolls_has_them() {
        // (an application that scrolls and has none, and why)
        const NOT: [(&str, &str); 1] = [("ladybird", "the browser's own pages have not got them yet")];
        let open = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../open");
        let Ok(all) = std::fs::read_dir(&open) else { return };
        fn sources(dir: &std::path::Path, to: &mut String) {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() {
                    sources(&p, to);
                } else if p.extension().is_some_and(|x| x == "rs") {
                    to.push_str(&std::fs::read_to_string(&p).unwrap_or_default());
                }
            }
        }
        let mut without = Vec::new();
        for app in all.flatten() {
            let (name, mut text) = (app.file_name().to_string_lossy().into_owned(), String::new());
            sources(&app.path().join("src"), &mut text);
            let scrolls = text.contains("scroll::Scroller") || text.contains("Scroller::new");
            if scrolls && !["edges::", ".edges(", "shop::page", "page::Pen"].iter().any(|w| text.contains(w)) && !NOT.iter().any(|(n, _)| *n == name) {
                without.push(name);
            }
        }
        assert!(without.is_empty(), "these scroll and have no soft edges (faceplate/edges.rs says how): {without:?}");
    }

    /// `CLOCK=1 cargo test --release -p violet how_long_the_edges_take -- --ignored --nocapture`. A phone takes 10 to 15 times as long.
    #[test]
    #[ignore = "a measurement, not a check"]
    fn how_long_the_edges_take() {
        let mut cv = noise(crate::W, crate::H);
        for (name, page) in [("head", Page::new().head(88.0, 40.0)), ("foot", Page::new().foot(732.0, 400.0)), ("both", Page::new().head(88.0, 40.0).foot(732.0, 400.0))] {
            let t = std::time::Instant::now();
            for _ in 0..200 {
                page.over(&mut cv);
            }
            println!("{name}: {:.3} ms", t.elapsed().as_secs_f64() * 1000.0 / 200.0);
        }
    }
}
