//! How one page follows another. It comes from the right and goes back to it, by a key or by a finger from the left edge
//! (as Settings and Missions turn theirs; crate::faceplate::back has iOS's rules). Or it opens out of what was touched and goes
//! back into it (the owner's canvas, companion/mac/taste/os-store/v11/book.js): a phone goes to its place on the page while the
//! page comes up under it (`fade`, pics.rs `flying`), and any other box grows until it is the page (`Window`), out of a round key
//! of the head too (`Window::key`). Or two stand side by side (`beside`). All of it is worked out from the pictures of the two pages, each drawn once, so a frame takes the same time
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
    /// The page grows out of a round key of the head and goes back into it (companion/mac/taste/os-store/v20, 575). Nothing is carried along: what is on
    /// the page comes in its own place, and the sign of the key stays in its own. So the key is drawn by whoever draws it at all other times: its sign over
    /// this, `sign_of_key` of it to be seen, and `from` is the key as it stands in this moment. The page under it is drawn without it.
    pub fn key(from: Origin, p: f32) -> Window {
        Window { by: (0, 0), ground: crate::mix(from.fill, st::GROUND, ramp(p, 0.02, 0.24)), there: ramp(p, 0.34, 0.86), ghost: (from, 0.0), ..Window::page(from, p) }
    }
    /// How much of the sign of that key is to be seen.
    pub fn sign_of_key(p: f32) -> f32 {
        1.0 - ramp(p, 0.0, 0.16)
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
mod tests {
    use super::*;

    fn flat(c: Color) -> Canvas {
        let mut p = Canvas::new(crate::W, crate::H);
        p.px.fill(c);
        p
    }

    #[test]
    fn a_box_grows_until_it_is_the_page_and_shrinks_into_itself_again() {
        // the page under it: a grey row on white; the page: white with a black part
        let mut under = flat(0xFFFFFFFF);
        st::tile(&mut under, 8.0, 300.0, 344.0, 72.0, st::TILE);
        under.fill(st::rect(100.0, 330.0, 40.0, 10.0), 0xFF000000);
        let mut page = flat(0xFFFFFFFF);
        page.fill(st::rect(0.0, 100.0, 360.0, 50.0), 0xFF000000);
        let from = Origin::row([8.0, 300.0, 344.0, 72.0]);
        let mut c = flat(1);
        Window::page(from, 1.0).draw(&mut c, &page, &under);
        let at = |c: &Canvas, x: f32, y: f32| c.px[(y * SCALE) as usize * crate::W + (x * SCALE) as usize];
        assert_eq!([at(&c, 180.0, 120.0), at(&c, 0.0, 400.0), at(&c, 359.5, 400.0), at(&c, 180.0, 700.0)], [at(&page, 180.0, 120.0), 0xFFFFFFFF, 0xFFFFFFFF, 0xFFFFFFFF], "it is the page");
        Window::page(from, 0.0).draw(&mut c, &page, &under);
        let off = c.px.iter().zip(under.px.iter()).filter(|(a, b)| (0..3).any(|k| ((*a >> (8 * k) & 255) as i32 - (*b >> (8 * k) & 255) as i32).abs() > 24)).count();
        assert!(off < 60, "it is the row, all but its rim: {off}");
        // (a grey on white is off by fifteen at the most: the rim of a row is within half of that)
        let rim = c.px.iter().zip(under.px.iter()).map(|(a, b)| ((*a & 255) as i32 - (*b & 255) as i32).abs()).max().unwrap();
        assert!(rim <= 8, "{rim}");
        // half way: larger than the row, smaller than the page, the rest of the page under it a little darker
        Window::page(from, 0.5).draw(&mut c, &page, &under);
        assert_eq!((at(&c, 180.0, 100.0), at(&c, 180.0, 790.0)), (0xFFD6D6D6, 0xFFD6D6D6), "sixteen of a hundred darker");
        assert!(at(&c, 180.0, 250.0) >> 16 & 255 > 0xF0 && at(&c, 180.0, 500.0) >> 16 & 255 > 0xF0, "the box is over what was there");
    }

    /// Version 12's shape: it is the row at the one end and the page at the other, its middle goes ahead, it never leaves the glass
    /// on its way there, and what was touched goes along with it.
    #[test]
    fn a_shape_goes_from_the_box_to_the_page() {
        let mut under = flat(0xFFFFFFFF);
        st::tile(&mut under, 8.0, 300.0, 344.0, 72.0, st::TILE);
        under.fill(st::rect(100.0, 330.0, 40.0, 10.0), 0xFF000000);
        let mut page = flat(0xFF000000);
        page.fill(st::rect(0.0, 100.0, 360.0, 50.0), 0xFFFFFFFF);
        let from = Origin::row([8.0, 300.0, 344.0, 72.0]);
        let mut c = flat(1);
        let at = |c: &Canvas, x: f32, y: f32| c.px[(y * SCALE) as usize * crate::W + (x * SCALE) as usize];
        Window::shape(from, 1.0, 1.0, 1.0, 0xFF000000).draw(&mut c, &page, &under);
        assert_eq!([at(&c, 180.0, 120.0), at(&c, 0.0, 400.0), at(&c, 359.5, 400.0), at(&c, 180.0, 700.0)], [0xFFFFFFFF, 0xFF000000, 0xFF000000, 0xFF000000], "it is the page");
        Window::shape(from, 0.0, 0.0, 0.0, 0xFF000000).draw(&mut c, &page, &under);
        let off = c.px.iter().zip(under.px.iter()).filter(|(a, b)| (0..3).any(|k| ((*a >> (8 * k) & 255) as i32 - (*b >> (8 * k) & 255) as i32).abs() > 24)).count();
        assert!(off < 60, "it is the row, all but its rim: {off}");
        // its middle is half way down while it is hardly larger: the dark bar that stood in the row went along
        Window::shape(from, 0.5, 0.05, 0.05, 0xFF000000).draw(&mut c, &page, &under);
        assert!(at(&c, 120.0, 335.0 + 32.0) & 255 < 0x40, "what was touched goes with it");
        assert!(at(&c, 30.0, 304.0) & 255 < 0xF0, "and stands there still for whoever does not say that it left");
        Window::shape(from, 0.5, 0.05, 0.05, 0xFF000000).leaves(0xFFFFFFFF).draw(&mut c, &page, &under);
        assert!(at(&c, 30.0, 304.0) & 255 > 0xF0, "nothing is left at its place");
        for (place, size) in [(0.2, 0.05), (0.6, 0.3), (0.95, 0.8), (0.4, 0.1), (0.7, 0.3)] {
            let w = Window::shape(from, place, size, 0.5, 0xFF000000);
            assert!(w.r[0] >= -0.01 && w.r[1] >= -0.01 && w.r[2] <= 360.01 && w.r[3] <= 800.01, "{:?}", w.r);
            assert!(w.corner >= from.corner && w.corner <= (w.r[2] - w.r[0]).min(w.r[3] - w.r[1]) / 2.0 + 0.01);
        }
    }

    #[test]
    fn a_page_comes_up_where_the_phone_is_on_its_way() {
        let (page, under) = (flat(0xFF000000), flat(0xFFFFFFFF));
        let mut c = flat(1);
        let mut at = |p: f32| {
            fade(&mut c, &page, &under, p);
            assert!(c.px.iter().all(|q| *q == c.px[0]));
            c.px[0] & 255
        };
        let all = [0.0, 0.05, 0.2, 0.4, 0.6, 1.0].map(&mut at);
        assert_eq!((all[0], all[4], all[5]), (255, 0, 0));
        assert!(all.windows(2).all(|w| w[1] <= w[0]), "{all:?}");
        let mut c = flat(1);
        change(&mut c, &under, &page, 0.0, 28, [0, crate::H]);
        assert!(c.px.iter().all(|q| *q == 0xFFFFFFFF));
        change(&mut c, &under, &page, 1.0, 28, [0, 100]);
        assert_eq!((c.px[0], c.px[100 * crate::W]), (0xFF000000, 0xFFFFFFFF));
    }

    /// Never is anything of both pages seen, and what stands in the same place on both does not blink: only what is written on it changes.
    #[test]
    fn one_page_comes_when_the_other_is_gone() {
        let mut old = flat(0xFF00_0000);
        old.fill(Rect::new(100, 100, 300, 140), 0xFFFF_FFFF);
        let mut new = flat(0xFF00_0000);
        new.fill(Rect::new(400, 100, 600, 140), 0xFFFF_FFFF);
        // (a key at the same place on both, with another sign)
        let place = Rect::new(20, 80, 100, 160);
        let mut bare = Canvas::new(80, 80);
        bare.px.fill(0xFF23_2323);
        for (page, x) in [(&mut old, 40), (&mut new, 60)] {
            page.fill(place, 0xFF23_2323);
            page.fill(Rect::new(x, 100, x + 10, 140), 0xFFEC_ECEC);
        }
        let mut c = Canvas::new(crate::W, crate::H);
        for seen in [[1.0, 0.0], [0.6, 0.0], [0.02, 0.0], [0.0, 0.0], [0.0, 0.3], [0.0, 1.0]] {
            c.copy_rows(&new, 0, crate::H as i32);
            c.fill(Rect::new(0, 1500, 720, 1600), 0xFF17_1717);
            through(&mut c, &old, seen, 1500, &[(place, &bare)]);
            let at = |x: i32, y: i32| c.get(x, y) & 255;
            let near = |is: u32, share: f32, of: f32| (is as f32 - share * of).abs() <= 2.0;
            assert!(near(at(200, 120), seen[0], 255.0) && near(at(500, 120), seen[1], 255.0), "{seen:?}: {} {}", at(200, 120), at(500, 120));
            assert!((0x22..=0x23).contains(&at(90, 90)), "{seen:?}: the key's ground stands: {:x}", at(90, 90));
            assert!(near(at(45, 120) - 0x22, seen[0], 201.0) && near(at(65, 120) - 0x22, seen[1], 201.0), "{seen:?}: its signs {:x} {:x}", at(45, 120), at(65, 120));
            assert_eq!(at(360, 1550), 0x17, "what is below stays as it is");
        }
    }

    #[test]
    fn what_lies_over_a_page_lets_go_of_a_phone_that_leaves_it() {
        let (mut c, mut was) = (flat(0xFF000000), Vec::new());
        let area = Rect::new(100, 200, 400, 2000);
        let mut at = |there: f32| {
            c.fill(c.bounds(), 0xFF000000);
            laid(&mut c, &mut was, area, there, |c| c.fill(c.bounds(), 0xFFFFFFFF));
            assert_eq!((c.px[199 * crate::W + 200], c.px[300 * crate::W + 99], c.px[300 * crate::W + 400]), (0xFF000000, 0xFF000000, 0xFF000000), "nowhere else");
            c.px[1599 * crate::W + 399] & 255
        };
        assert_eq!((at(0.0), at(1.0)), (0, 255));
        assert!((120..136).contains(&at(0.5)));
    }

    /// A box that was round is that again when it lands, and its rim with it (black on white, so that one sees it): the word at the end of a row, a round key.
    #[test]
    fn what_is_round_lands_round() {
        let page = flat(0xFFFFFFFF);
        for at in [[304.0, 36.0, 44.0, 44.0], [250.0, 300.0, 86.0, 40.0]] {
            let mut under = flat(0xFFFFFFFF);
            under.round_rect(st::rect(at[0], at[1], at[2], at[3]), at[3] / 2.0 * SCALE, 0xFF000000);
            let from = Origin { at, corner: at[3] / 2.0, fill: 0xFF000000 };
            for w in [Window::page(from, 0.0), Window::key(from, 0.0)] {
                let mut c = flat(1);
                w.draw(&mut c, &page, &under);
                let off = c.px.iter().zip(under.px.iter()).map(|(a, b)| ((*a & 255) as i32 - (*b & 255) as i32).abs()).max().unwrap();
                // (their edges are softened in two ways, that differ by a quarter of a pixel)
                assert!(off <= 80, "{at:?}: {off}");
            }
        }
        // the page comes in its place out of a key, and nothing of the key goes with it
        let from = Origin { at: [304.0, 36.0, 44.0, 44.0], corner: 22.0, fill: st::TILE };
        let mut page = flat(0xFFFFFFFF);
        page.fill(st::rect(200.0, 100.0, 40.0, 4.0), 0xFF000000);
        let (mut c, under) = (flat(1), flat(0xFFFFFFFF));
        let line = |c: &Canvas| (0..crate::H).filter(|y| c.px[y * crate::W + 2 * 220] & 255 < 200).collect::<Vec<_>>();
        for p in [0.7, 0.8, 0.95, 1.0] {
            Window::key(from, p).draw(&mut c, &page, &under);
            assert_eq!(line(&c), (200..208).collect::<Vec<_>>(), "{p}");
        }
        assert_eq!([0.0, 0.08, 0.16, 0.5].map(Window::sign_of_key), [1.0, 0.5, 0.0, 0.0]);
    }

    /// A frame says all of what is to be seen, whatever the one before had there: also where the box ends within a pixel.
    #[test]
    fn nothing_of_the_last_frame_stays() {
        let mut under = flat(0xFFFFFFFF);
        st::tile(&mut under, 8.0, 300.0, 344.0, 72.0, st::TILE);
        let page = flat(0xFFFFFFFF);
        let from = Origin::row([8.0, 300.0, 344.0, 72.0]);
        for k in 0..=60 {
            let w = Window::page(from, k as f32 / 60.0);
            let (mut a, mut b) = (flat(0xFF000000), flat(0xFFFF0000));
            w.draw(&mut a, &page, &under);
            w.draw(&mut b, &page, &under);
            assert_eq!(a.px.iter().zip(b.px.iter()).position(|(a, b)| a != b).map(|i| (i % crate::W, i / crate::W)), None, "at {k} of 60");
        }
    }

    /// How long a frame of each takes: cargo test -p violet --release shop::turn -- --nocapture, with PICS_CLOCK=1.
    #[test]
    fn how_long_a_frame_takes() {
        if std::env::var_os("PICS_CLOCK").is_none() {
            return;
        }
        let (page, under) = (flat(0xFFFAFAFA), flat(0xFFF0F0F0));
        let mut c = flat(1);
        let clock = |what: &str, f: &mut dyn FnMut()| {
            let t = Instant::now();
            (0..100).for_each(|_| f());
            println!("{what}: {:.2} ms", t.elapsed().as_secs_f64() * 10.0);
        };
        clock("side by side", &mut || beside(&mut c, Some(&page), Some(&under), 300, [0, crate::H], st::GROUND));
        clock("from the right", &mut || compose(&mut c, &page, &under, 300.0));
        clock("a page comes up", &mut || fade(&mut c, &page, &under, 0.3));
        clock("a box grows", &mut || Window::page(Origin::row([8.0, 300.0, 344.0, 72.0]), 0.5).draw(&mut c, &page, &under));
    }

    #[test]
    fn two_pages_stand_side_by_side_and_past_them_is_the_ground() {
        let page = |c: u32| {
            let mut p = Canvas::new(crate::W, crate::H);
            // (each column tells which it is)
            (0..p.px.len()).for_each(|i| p.px[i] = c | (i % crate::W) as u32);
            p
        };
        let (a, b) = (page(0xFF10_0000), page(0xFF20_0000));
        let mut c = Canvas::new(crate::W, crate::H);
        let mut at = |l: Option<&Canvas>, r: Option<&Canvas>, x: i32| {
            c.px.fill(1);
            beside(&mut c, l, r, x, [10, 20], 0xFFFF_FFFF);
            assert_eq!((c.px[9 * crate::W], c.px[20 * crate::W]), (1, 1), "only those rows");
            let row = 10 * crate::W;
            [c.px[row], c.px[row + 299], c.px[row + 619], c.px[row + 719]]
        };
        assert_eq!(at(Some(&a), Some(&b), 0), [0xFF10_0000, 0xFF10_0000 | 299, 0xFF10_0000 | 619, 0xFF10_0000 | 719]);
        assert_eq!(at(Some(&a), Some(&b), 100), [0xFF10_0000 | 100, 0xFF10_0000 | 399, 0xFF10_0000 | 719, 0xFF20_0000 | 99]);
        assert_eq!(at(Some(&a), Some(&b), 720), [0xFF20_0000, 0xFF20_0000 | 299, 0xFF20_0000 | 619, 0xFF20_0000 | 719]);
        assert_eq!(at(Some(&a), None, 100), [0xFF10_0000 | 100, 0xFF10_0000 | 399, 0xFF10_0000 | 719, 0xFFFF_FFFF], "nothing comes after the last");
        assert_eq!(at(Some(&a), Some(&b), -100), [0xFFFF_FFFF, 0xFF10_0000 | 199, 0xFF10_0000 | 519, 0xFF10_0000 | 619], "or before the first");
    }
}
