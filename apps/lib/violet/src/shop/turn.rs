//! How one page follows another. It comes from the right and goes back to it, by a key or by a finger from the left edge
//! (as Settings and Missions turn theirs; crate::faceplate::back has iOS's rules). Or it opens out of what was touched and goes
//! back into it (the owner's canvas, companion/mac/taste/os-store/v11/book.js): a phone goes to its place on the page while the
//! page comes up under it (`fade`, pics.rs `flying`), and any other box grows until it is the page (`Window`). Or two stand side by side (`beside`). All of it is worked out from the pictures of the two pages, each drawn once, so a frame takes the same time
//! whatever is on them. (A question is the whole system's: crate::faceplate::ask.)
use super::{blend, parts::PILL, pics::Row};
use crate::corner::{stretch, CURVE};
use crate::faceplate::{back, dark, spring::Glide, studio as st, SCALE};
use crate::{Canvas, Color, Rect};
use std::time::Instant;

/// The finger that swipes a page back (faceplate/back.rs).
pub use crate::faceplate::back::Edge;

/// A page on its way: its left edge (device px) on the one movement, and whether it is the page the app shows.
pub struct Slide {
    pub x: Glide,
    on_top: bool,
}

/// It comes to its place at no less than a pixel in every picture, and does not creep over the last ones (`Glide::evenly`).
const EVENLY: f32 = 60.0;

impl Slide {
    pub fn arrive(from: f32, speed: f32, now: Instant) -> Self {
        let mut x = Glide::at(from).evenly(EVENLY);
        x.to(0.0, true, speed, now);
        Slide { x, on_top: true }
    }
    pub fn leave(from: f32, speed: f32, now: Instant) -> Self {
        let mut x = Glide::at(from);
        x.leave(crate::W as f32, speed, now);
        Slide { x, on_top: false }
    }
    /// Whether it comes, or goes.
    pub fn comes(&self) -> bool {
        self.on_top
    }
    pub fn catch(&mut self, x: f32) -> Option<f32> {
        let left = self.x.value / SCALE;
        (self.on_top && x >= left && x < left + back::edge()).then(|| {
            self.x.set(self.x.value);
            self.x.value
        })
    }
}

/// Two pages side by side in the rows from `y0` to `y1`, moved `x` (device px) to the left: 0 shows the left one, the screen's
/// width the right one. Past either end, and where there is no page, there is only the ground.
pub fn beside(c: &mut Canvas, left: Option<&Canvas>, right: Option<&Canvas>, x: i32, [y0, y1]: [usize; 2], ground: Color) {
    let (w, ground) = (crate::W as i32, c.toned(ground));
    for (page, from) in [(left, -x), (right, w - x)] {
        // (the columns of the screen this page is on)
        let (a, b) = (from.clamp(0, w) as usize, (from + w).clamp(0, w) as usize);
        if a >= b {
            continue;
        }
        let of = (a as i32 - from) as usize;
        for row in (y0..y1.min(crate::H)).map(|y| y * crate::W) {
            match page {
                Some(page) => c.px[row + a..row + b].copy_from_slice(&page.px[row + of..row + of + b - a]),
                None => c.px[row + a..row + b].fill(ground),
            }
        }
    }
    // (pulled past the first one: what is before it)
    let before = (-x).clamp(0, w) as usize;
    for row in (y0..y1.min(crate::H)).map(|y| y * crate::W) {
        c.px[row..row + before].fill(ground);
    }
}

/// The page with its left edge at `split` over the one under it: a card (`back::lay`).
pub fn compose(c: &mut Canvas, page: &Canvas, under: &Canvas, split: f32) {
    back::lay(&mut c.px, &page.px, &under.px, split);
}

/// `a` as far on its way to `b` as `w` of 256.
#[inline(always)]
fn toward(a: Color, b: Color, w: u32) -> Color {
    let two = ((a & 0xFF_00FF) * (256 - w) + (b & 0xFF_00FF) * w) >> 8 & 0xFF_00FF;
    let one = ((a & 0xFF00) * (256 - w) + (b & 0xFF00) * w) >> 8 & 0xFF00;
    0xFF00_0000 | two | one
}
fn of_256(share: f32) -> u32 {
    (share.clamp(0.0, 1.0) * 256.0).round() as u32
}


/// Where `v` stands between `a` (0) and `b` (1).
pub fn ramp(v: f32, a: f32, b: f32) -> f32 {
    ((v - a) / (b - a)).clamp(0.0, 1.0)
}
fn mid(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
/// How far from its place what is on a page that opens stands (device px), `v` points by its way. It goes by whole pixels, so it does not creep over the last two points of that: it is there while it still goes on by a pixel
/// in every picture. (Else it stands, and goes on by one, and stands. The owner, 27 December: "before settling, icons and text shift position by a few pixels".)
fn stands_off(v: f32) -> i32 {
    ((v.abs() - 2.0).max(0.0).copysign(v) * SCALE).round() as i32
}
/// How dark the page under one that opens goes, at the most; and one under a shape of version 12.
const VEIL: f32 = 0.16;
const BEHIND: f32 = 0.30;
/// Half way a shape's corner is this share of the way from its own to a full round.
const ROUNDER: f32 = 0.62;

/// How far a page is there while its phone is `p` (0 to 1) on its way: all of it before the phone is half way.
pub fn there(p: f32) -> f32 {
    ramp(p, 0.0, 0.38)
}
/// A page comes up over another while its phone is on its way.
pub fn fade(c: &mut Canvas, page: &Canvas, under: &Canvas, p: f32) {
    let (there, dark) = (of_256(there(p)), of_256(VEIL * ramp(p, 0.0, 0.5)));
    let under_it = (256 - dark) * (256 - there) >> 8;
    for row in (0..crate::H).map(|y| y * crate::W..(y + 1) * crate::W) {
        blend::both(&mut c.px[row.clone()], &under.px[row.clone()], under_it, &page.px[row], there);
    }
}

/// One page after the other, in the first `rows` rows (562 of the canvas; the owner, 26 December: "you can see the chat below it, it should make that the focus and not see that
/// through"): `old` goes into the black, and only when nothing of it is left does what is there now come out of it. `was` and `is`: how much is seen of the one and of the other
/// (0 to 1); one of them is nothing. What has the same place on both (`stands`: where that is, and how it looks with nothing written on it) stays: what is written there goes into
/// it and comes out of it.
pub fn through(c: &mut Canvas, old: &Canvas, [was, is]: [f32; 2], rows: usize, stands: &[(Rect, &Canvas)]) {
    let (goes, w) = if was > 0.0 { (true, of_256(was)) } else { (false, of_256(is)) };
    if !goes && w == 256 {
        return;
    }
    let mut own = [0; crate::W];
    for y in 0..rows.min(crate::H) {
        let row = y * crate::W..(y + 1) * crate::W;
        let (at, from) = (&mut c.px[row.clone()], &old.px[row]);
        let here = stands.iter().filter(|(r, _)| (r.y0..r.y1).contains(&(y as i32))).map(|(r, bare)| (r.x0 as usize..r.x1 as usize, bare, (y - r.y0 as usize) * bare.w));
        for (x, bare, line) in here.clone() {
            let seen = if goes { &from[x.clone()] } else { &at[x.clone()] };
            blend::both(&mut own[x.clone()], seen, w, &bare.px[line..line + x.len()], 256 - w);
        }
        if goes {
            blend::both(at, from, w, from, 0);
        } else {
            blend::into(at, 0xFF00_0000, 256 - w);
        }
        for (x, ..) in here {
            at[x.clone()].copy_from_slice(&own[x]);
        }
    }
}

/// One page goes into another where it stands (`p` 0 to 1), in the rows from `y0` to `y1`; the new one comes up the last `rise` rows.
pub fn change(c: &mut Canvas, from: &Canvas, to: &Canvas, p: f32, rise: i32, [y0, y1]: [usize; 2]) {
    let (w, down) = (of_256(ramp(p, 0.05, 0.9)), (rise as f32 * (1.0 - p.clamp(0.0, 1.0))).round() as usize);
    for y in y0..y1.min(crate::H) {
        let (row, of) = (y * crate::W, y.saturating_sub(down) * crate::W);
        blend::both(&mut c.px[row..row + crate::W], &from.px[row..row + crate::W], 256 - w, &to.px[of..of + crate::W], w);
    }
}

/// What `draw` draws lies on `c` only `there` of the way, and only in `area`. (What lies over a page lies over a phone that leaves
/// it as well, and lets go of it by and by.) `was` keeps what was there: no frame asks for new memory.
pub fn laid(c: &mut Canvas, was: &mut Vec<Color>, area: Rect, there: f32, draw: impl FnOnce(&mut Canvas)) {
    let area = area.intersect(c.bounds());
    if there <= 0.0 || area.is_empty() {
        return;
    }
    take(c, was, area);
    c.set_clip(area);
    draw(c);
    c.reset_clip();
    give_back(c, was, area, 256 - of_256(there));
}
thread_local!(static WAS: std::cell::RefCell<Vec<Color>> = const { std::cell::RefCell::new(Vec::new()) });
/// `thin` has the memory it needs for a phone two across, before anybody sees one come. (A phone of ours takes milliseconds to give out a megabyte, and would do so in the first picture of a movement.)
pub fn warms() {
    WAS.with_borrow_mut(|was| {
        was.resize(360 * 840, 0);
        was.clear();
    });
}
/// The same for one of several that come onto a page: within what may be drawn on, and that stays so.
pub fn thin(c: &mut Canvas, area: Rect, there: f32, draw: impl FnOnce(&mut Canvas)) {
    let (clip, area) = (c.clip(), area.intersect(c.clip()).intersect(c.bounds()));
    if there <= 0.0 || area.is_empty() {
        return;
    }
    if there >= 1.0 {
        return draw(c);
    }
    let mut was = WAS.take();
    super::meter::composed(area, 3);
    take(c, &mut was, area);
    c.set_clip(area);
    draw(c);
    c.set_clip(clip);
    give_back(c, &was, area, 256 - of_256(there));
    WAS.set(was);
}
fn columns(area: Rect, y: i32) -> std::ops::Range<usize> {
    y as usize * crate::W + area.x0 as usize..y as usize * crate::W + area.x1 as usize
}
fn take(c: &Canvas, was: &mut Vec<Color>, area: Rect) {
    was.clear();
    (area.y0..area.y1).for_each(|y| was.extend_from_slice(&c.px[columns(area, y)]));
}
/// `w` of 256 of what was in `area`.
fn give_back(c: &mut Canvas, was: &[Color], area: Rect, w: u32) {
    for (y, was) in (area.y0..area.y1).zip(was.chunks_exact((area.x1 - area.x0) as usize)) {
        blend::onto(&mut c.px[columns(area, y)], was, w);
    }
}

/// What was touched and a page comes out of: its box on the screen (left, top, width, height in points), how round it
/// looks, and what it is painted in.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Origin {
    pub at: [f32; 4],
    pub corner: f32,
    pub fill: Color,
}
impl Origin {
    pub fn row(at: [f32; 4]) -> Origin {
        Origin { at, corner: st::ROW_RADIUS, fill: st::TILE }
    }
    /// The word at the end of a row.
    pub fn pill(at: [f32; 4]) -> Origin {
        Origin { at, corner: at[3] / 2.0, fill: PILL }
    }
    /// The curve of its corners: a circle's where it is round at both ends, as a word's and a round key's are, else the one of every box.
    fn curve(&self) -> f32 {
        if self.corner >= self.at[2].min(self.at[3]) / 2.0 - 0.01 { 2.0 } else { CURVE }
    }
}

/// A box on its way between what was touched and what comes out of it, at one moment.
pub struct Window {
    /// Its left, top, right and bottom (points), how round it looks, and by which curve.
    r: [f32; 4],
    corner: f32,
    curve: f32,
    /// How far what is on it stands from its place, in device px.
    by: (i32, i32),
    /// What it is painted in, and how much of what is on it is to be seen (0 to 1).
    ground: Color,
    there: f32,
    /// What was touched, how much of it is still to be seen, and how far it went with the box (device px).
    ghost: (Origin, f32),
    went: (i32, i32),
    /// What is to be seen at its place while it is away; None: it stands there still.
    left: Option<Color>,
    /// How dark the page round it is; how much of a line of light it has round it (black on a black page would have no edge).
    veil: f32,
    rim: f32,
}

impl Window {
    /// The box grows until it is the page.
    pub fn page(from: Origin, p: f32) -> Window {
        let ([x, y, w, h], q) = (from.at, 1.0 - p);
        Window {
            r: [x * q, y * q, 360.0 - (360.0 - x - w) * q, 800.0 - (800.0 - y - h) * q],
            corner: mid(from.corner, st::GLASS, p),
            // (what is round begins round, and is it again before it lands: with the corners of a box it lay round it, and at the end its rim went by a pixel)
            curve: mid(from.curve(), CURVE, (1.4 * p).min(1.0)),
            by: (stands_off((x + w / 2.0 - 180.0) * q * 0.3), stands_off((y + h / 2.0 - 260.0) * q * 0.3)),
            ground: crate::mix(from.fill, st::GROUND, ramp(p, 0.3, 0.8)),
            there: ramp(p, 0.25, 0.8),
            ghost: (from, 1.0 - ramp(p, 0.0, 0.3)),
            went: (0, 0),
            left: None,
            veil: VEIL * ramp(p, 0.0, 0.5),
            rim: 0.0,
        }
    }
    /// The same by version 12's law for shapes (companion/mac/taste/os-store/v12/open.js): its middle has a way of its own and goes
    /// ahead of its size, and half way there it is rounder than at both ends. What is on it comes by a time of its own: what was
    /// touched goes first, then the ground turns into the page's, then the page is there. Each runs from 0, what was touched, to 1,
    /// the page.
    pub fn shape(from: Origin, place: f32, size: f32, seen: f32, ground: Color) -> Window {
        let ([x, y, w, h], q) = (from.at, size.clamp(0.0, 1.0));
        let soft = |v: f32| v * v * (3.0 - 2.0 * v);
        let (cx, cy) = (mid(x + w / 2.0, 180.0, place), mid(y + h / 2.0, 400.0, place));
        let (wide, high) = (mid(w, 360.0, size), mid(h, 800.0, size));
        let corner = mid(from.corner, st::GLASS, q);
        let px = |v: f32| (v * SCALE).round() as i32;
        Window {
            r: [cx - wide / 2.0, cy - high / 2.0, cx + wide / 2.0, cy + high / 2.0],
            corner: corner + (wide.min(high) / 2.0 - corner).max(0.0) * ROUNDER * 4.0 * q * (1.0 - q),
            curve: CURVE,
            by: (px((cx - 180.0) * 0.3), px((cy - 400.0) * 0.3)),
            ground: crate::mix(from.fill, ground, soft(ramp(seen, 0.1, 0.5))),
            there: soft(ramp(seen, 0.35, 0.8)),
            ghost: (from, 1.0 - soft(ramp(seen, 0.0, 0.4))),
            went: (px(cx - x - w / 2.0), px(cy - y - h / 2.0)),
            left: None,
            veil: BEHIND * q,
            rim: if ground >> 8 & 255 < 0x40 { dark::EDGE * ramp(q, 0.0, 0.12) * ramp(q, 1.0, 0.94) } else { 0.0 },
        }
    }
    /// What was touched went along: at its place there is only this ground.
    pub fn leaves(self, ground: Color) -> Window {
        Window { left: Some(ground), ..self }
    }

    /// Drawn over `under`; `page` is what is on it, standing where it will.
    pub fn draw(&self, c: &mut Canvas, page: &Canvas, under: &Canvas) {
        let (w, h) = (crate::W as i32, crate::H as i32);
        let long = |corner: f32, curve: f32| corner * SCALE * stretch(curve);
        let r = self.r.map(|v| v * SCALE);
        let bend = long(self.corner, self.curve).min((r[2] - r[0]) / 2.0).min((r[3] - r[1]) / 2.0).max(1.0);
        let (mut from, seen) = self.ghost;
        // (the pages are pictures already; what lies between them has yet to be of their light)
        from.fill = c.toned(from.fill);
        let (own_ground, left) = (c.toned(self.ground), self.left.map(|g| c.toned(g)));
        let g = [from.at[0], from.at[1], from.at[0] + from.at[2], from.at[1] + from.at[3]].map(|v| (v * SCALE).round());
        let ghost_curve = from.curve();
        let ghost_bend = long(from.corner, ghost_curve).min((g[2] - g[0]) / 2.0).min((g[3] - g[1]) / 2.0).max(1.0);
        let (dark, there, seen) = (of_256(self.veil), of_256(self.there), of_256(seen));
        let (mut line, mut hole, mut ghost) = (vec![0; crate::W], vec![0; crate::W], vec![0; crate::W]);
        // (its own ground turns with the box's, or one would see its rim in there)
        let turns: [i32; 3] = std::array::from_fn(|k| (own_ground >> (8 * k) & 255) as i32 - (from.fill >> (8 * k) & 255) as i32);
        let turned = |p: Color| (0..3).fold(p & 0xFF00_0000, |out, k| out | (((p >> (8 * k) & 255) as i32 + turns[k]).clamp(0, 255) as u32) << (8 * k));
        for y in 0..h {
            let row = y as usize * crate::W..(y as usize + 1) * crate::W;
            let mut below = &under.px[row.clone()];
            if let Some(ground) = left.filter(|_| (g[1]..g[3]).contains(&(y as f32))) {
                hole.copy_from_slice(below);
                hole[(g[0] as i32).clamp(0, w) as usize..(g[2] as i32).clamp(0, w) as usize].fill(ground);
                below = &hole;
            }
            let edge = Row::bent(y, (r[0], r[1], r[2], r[3]), bend, self.curve);
            let (from, to) = if edge.n == 0 { (0, 0) } else { edge.any() };
            let (from, to) = (from.clamp(0, w), to.clamp(0, w));
            let out = &mut c.px[row];
            if from >= to {
                blend::darker(out, below, dark);
                continue;
            }
            // what is on it in this row: its ground, the page moved by so much, and what was touched where it was
            let on = &mut line[from as usize..to as usize];
            on.fill(own_ground);
            let (sy, a, b) = (y - self.by.1, from.max(self.by.0), to.min(w + self.by.0));
            if there > 0 && (0..h).contains(&sy) && a < b {
                let src = sy as usize * crate::W + (a - self.by.0) as usize;
                let src = &page.px[src..src + (b - a) as usize];
                let dst = &mut on[(a - from) as usize..(b - from) as usize];
                blend::onto(dst, src, there);
            }
            let (dx, gy) = (self.went.0, y - self.went.1);
            if seen > 0 && (0..h).contains(&gy) {
                let was = Row::bent(gy, (g[0], g[1], g[2], g[3]), ghost_bend, ghost_curve);
                let (a, b) = if was.n == 0 { (0, 0) } else { was.whole() };
                let (a, b) = ((a.max(0) + dx).max(from), (b.min(w) + dx).min(to));
                if a < b {
                    let row = gy as usize * crate::W;
                    let was = &under.px[row + (a - dx) as usize..row + (b - dx) as usize];
                    let on = &mut on[(a - from) as usize..(b - from) as usize];
                    if self.left.is_some() && turns != [0; 3] {
                        let ghost = &mut ghost[..was.len()];
                        ghost.iter_mut().zip(was).for_each(|(g, p)| *g = turned(*p));
                        blend::onto(on, ghost, seen);
                    } else {
                        blend::onto(on, was, seen);
                    }
                }
            }
            // (a row its top or its bottom goes through has no pixel that is all in it: each of them is shared with what is under it. Left out, what the frame
            // before had there stayed, a line along the box as it closed)
            let (a, b) = edge.whole();
            let (a, b) = if a < b { (a.clamp(from, to), b.clamp(from, to)) } else { (to, to) };
            blend::darker(&mut out[..from as usize], &below[..from as usize], dark);
            blend::darker(&mut out[to as usize..], &below[to as usize..], dark);
            for x in (from..a).chain(b..to) {
                out[x as usize] = toward(toward(below[x as usize], 0, dark), on[(x - from) as usize], of_256(edge.at(x)));
            }
            if a < b {
                out[a as usize..b as usize].copy_from_slice(&on[(a - from) as usize..(b - from) as usize]);
            }
            if self.rim > 0.0 {
                let inner = Row::bent(y, (r[0] + 1.0, r[1] + 1.0, r[2] - 1.0, r[3] - 1.0), (bend - 1.0).max(1.0), self.curve);
                let (a, b) = if inner.n < 4 { (to, to) } else { inner.whole() };
                for x in (from..a.clamp(from, to)).chain(b.clamp(from, to)..to) {
                    let line = edge.at(x) - if inner.n == 0 { 0.0 } else { inner.at(x) };
                    out[x as usize] = toward(out[x as usize], dark::WHITE, of_256(line * self.rim));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
