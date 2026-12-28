//! What lies over words: the menu of a text, black or like smoke, and the lens over a finger (the canvas, version 23, 780 to 783).
//!
//! The owner, 27 December, late: "make 632 Black, as it is, refined, default and put 630 Smoke, one with the words, in the OS Store"; and of the way it came until then, as a drop on a neck out of the
//! word: "this droplet when you select on the text is too much". So they stand over the words, and nothing joins the two.
//!
//! - **Black** (`body`) is one tone. On a dark page the fine line of our dark boxes runs along its edge.
//! - **Smoke** (`Under::smoke`) is the phone's liquid, thin enough to let a little light through. On a white page it is dark; on a black one it cannot be black on black, so there it has a little
//!   light of its own (`own`). A part of what is under it comes through (`keep`), out of focus and with a little more of its colour; near its rim it is bent, and a fine line of light lies on its
//!   upper edge.
//! - A **lens** (`Under::lens`) has nothing of its own: what is under it is in focus there, a quarter larger. Its rim is narrow and round, as the edge of a drop: over the last seven points one looks further and further out, so what is
//!   there bends strongly and is gone. A fine line of light lies on its upper rim and runs out towards the sides, a breath of shade inside the lower one. Nothing lies round it. (28 December, the owner: "the glass doesn't really
//!   look that realistic and good yet"; and of the next one, half as large again and with a shadow: "it looks weird with the drop shadow". `five_panes_beside_each_other` shows what was tried.)
//!
//! Smoke and the lens are worked out from the page's own pixels, so they are right over words and over pictures. They look round a pixel, further than the part of a page that is drawn again when only
//! her ring in the menu moves: so the page under them is kept (`Under::keep`), and what lies beside such a part is what was there before anything lay on it. A part drawn alone is exactly what it is on
//! the whole page.
//!
//! What it costs: the long sides are done by whole rows (a rim that is straight bends straight up or down, so a row of it is another row of what is under it); only the two round ends are worked out
//! pixel by pixel. What is under smoke is made soft once for as long as it stays the same. (`how_long_glass_takes`, and `select::tests::how_long_a_picture_takes` for all of it.)
use super::small::{mix, From, Small, Turn};
use crate::{canvas::{blend_slice_w, mix_w}, Canvas, Color, Rect};

const WHITE: Color = 0xFFFF_FFFF;

/// What smoke is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Smoke {
    /// The light it has of itself (0 to 255), and how much of what is under it comes through (256ths).
    pub own: u32,
    pub keep: u32,
    /// The light on its upper edge, and what has gathered at its lower one (of white, 1 all of it).
    pub line: f32,
    pub foot: f32,
}
/// On a light page and on a dark one.
pub const SMOKE: Smoke = Smoke { own: 5, keep: 44, line: 0.60, foot: 0.22 };
pub const SMOKE_DARK: Smoke = Smoke { own: 40, keep: 51, line: 0.52, foot: 0.17 };
/// What comes through has so much more colour than it had (256ths).
const COLOUR: i32 = 410;

/// How far in from its edge it is bent (device pixels), and by how much at the very edge.
const RIM: f32 = 22.0;
const BENDS: f32 = 18.0;
/// What a lens is made of.
#[derive(Clone, Copy, Debug)]
pub struct Pane {
    /// Its rim: so wide (device pixels), and so much further out one looks at the very edge (pixels of the page).
    rim: f32,
    bends: f32,
    /// What one sees in the rim is as much paler at the edge.
    veil: f32,
    /// The line of light on the upper rim, and the shade inside the lower one.
    light: f32,
    shade: f32,
    /// The same shade all along the edge, for a page on which there is nothing else to be seen of it.
    round: f32,
}
pub const PANE: Pane = Pane { rim: 16.0, bends: 14.0, veil: 0.56, light: 1.0, shade: 0.16, round: 0.08 };
/// How far one looks further out at most, whatever it is made of: what of the page has to be there.
const LENS_BENDS: f32 = 18.0;
/// The line of light has all of its brightness on top, and none any more so far towards the sides (how the edge faces up there); and the shade reaches so far in from the edge.
const LIGHT_ENDS: f32 = 0.35;
const SHADE_IN: f32 = 7.0;
/// So far round a pixel smoke looks: what it bends, and what is out of focus there.
const LOOKS: i32 = 40;

/// A place (device pixels).
pub type P = (f32, f32);
/// What has round ends, and how far it reaches: left, top, right, bottom (device pixels, not only whole ones).
pub type At = [f32; 4];

/// Where on the glass it is.
pub fn covers([l, t, r, b]: At) -> Rect {
    // (half a pixel beyond its edge there is still a little of it)
    Rect::new((l - 0.5).floor() as i32, (t - 0.5).floor() as i32, (r + 0.5).ceil() as i32, (b + 0.5).ceil() as i32)
}
/// What of the page has to be kept for one of smoke.
pub fn looks(at: At) -> Rect {
    let r = covers(at);
    Rect::new(r.x0 - LOOKS, r.y0 - LOOKS, r.x1 + LOOKS, r.y1 + LOOKS)
}

/// A lens: where it is, which place of the page its middle shows, and how many times as large.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    pub at: At,
    pub of: P,
    pub times: f32,
}
impl Lens {
    /// What of the page has to be kept for it.
    pub fn looks(&self) -> Rect {
        let ([l, t, r, b], (x, y)) = (self.at, self.of);
        let (w, h) = ((r - l) / 2.0 / self.times + LENS_BENDS + 2.0, (b - t) / 2.0 / self.times + LENS_BENDS + 2.0);
        Rect::new((x - w).floor() as i32, (y - h).floor() as i32, (x + w).ceil() as i32, (y + h).ceil() as i32)
    }
}

/// The page under smoke and under a lens, as the application drew it last.
#[derive(Default)]
pub struct Under {
    at: Option<Rect>,
    px: Vec<Color>,
    spare: Vec<Color>,
    small: Small,
    other: Vec<u16>,
    /// What the small picture was made for.
    soft: Option<Smoke>,
    turns: [Turn; 2],
    edge: Edge,
}

/// Between four cells of the small picture: two beside each other in each of two rows, `fx` and `fy` (256ths) of the way to the second of either.
#[inline(always)]
fn four(a: &[u16], b: &[u16], fx: u32, fy: u32) -> Color {
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    {
        use std::arch::aarch64::*;
        assert!(a.len() >= 8 && b.len() >= 8);
        // SAFETY: both have the eight values that are read (asserted above).
        unsafe {
            let across = |v: uint16x8_t| vshrn_n_u32::<8>(vmlal_n_u16(vmull_n_u16(vget_low_u16(v), (256 - fx) as u16), vget_high_u16(v), fx as u16));
            let (top, low) = (across(vld1q_u16(a.as_ptr())), across(vld1q_u16(b.as_ptr())));
            let all = vshrn_n_u32::<16>(vmlal_n_u16(vmull_n_u16(top, (256 - fy) as u16), low, fy as u16));
            0xFF00_0000 | vget_lane_u32::<0>(vreinterpret_u32_u8(vmovn_u16(vcombine_u16(all, all))))
        }
    }
    #[cfg(not(all(target_arch = "aarch64", target_feature = "neon")))]
    four_one_by_one(a, b, fx, fy)
}
#[cfg(any(test, not(all(target_arch = "aarch64", target_feature = "neon"))))]
fn four_one_by_one(a: &[u16], b: &[u16], fx: u32, fy: u32) -> Color {
    let one = |c: usize| {
        let (top, low) = (a[c] as u32 * (256 - fx) + a[c + 4] as u32 * fx, b[c] as u32 * (256 - fx) + b[c + 4] as u32 * fx);
        ((top >> 8) * (256 - fy) + (low >> 8) * fy) >> 16
    };
    0xFF00_0000 | one(2) << 16 | one(1) << 8 | one(0)
}

/// Between four pixels of the page: two beside each other in each of two rows, `fx` and `fy` (128ths) of the way to the second of either.
#[inline(always)]
fn between(a: [Color; 2], b: [Color; 2], fx: u32, fy: u32) -> Color {
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    {
        use std::arch::aarch64::*;
        // SAFETY: two colours are eight bytes, and nothing is read from memory.
        unsafe {
            let (a, b) = (vcreate_u8(a[0] as u64 | (a[1] as u64) << 32), vcreate_u8(b[0] as u64 | (b[1] as u64) << 32));
            let down = vmlal_u8(vmull_u8(a, vdup_n_u8((128 - fy) as u8)), b, vdup_n_u8(fy as u8));
            let all = vrshrn_n_u32::<14>(vmlal_n_u16(vmull_n_u16(vget_low_u16(down), (128 - fx) as u16), vget_high_u16(down), fx as u16));
            0xFF00_0000 | vget_lane_u32::<0>(vreinterpret_u32_u8(vmovn_u16(vcombine_u16(all, all))))
        }
    }
    #[cfg(not(all(target_arch = "aarch64", target_feature = "neon")))]
    between_one_by_one(a, b, fx, fy)
}
#[cfg(any(test, not(all(target_arch = "aarch64", target_feature = "neon"))))]
fn between_one_by_one(a: [Color; 2], b: [Color; 2], fx: u32, fy: u32) -> Color {
    let one = |s: u32| {
        let down = |n: usize| (a[n] >> s & 255) * (128 - fy) + (b[n] >> s & 255) * fy;
        (down(0) * (128 - fx) + down(1) * fx + 8192) >> 14
    };
    0xFF00_0000 | one(16) << 16 | one(8) << 8 | one(0)
}

/// The fine line on an edge, `d` from it (device pixels, inside less than nothing).
fn line(d: f32) -> f32 {
    let x = d + 1.1;
    if x.abs() > 3.0 { 0.0 } else { (-x * x).exp() }
}
/// How far a place is from an edge, and the direction that grows in.
type Far = (f32, f32, f32);
/// Straight above and below, and round at both ends.
#[derive(Clone, Copy)]
struct Outline {
    middle: P,
    round: f32,
    /// So far to either side of its middle its ends begin.
    ends: f32,
}
impl Outline {
    fn of([l, t, r, b]: At) -> Outline {
        let round = ((b - t) / 2.0).max(0.5);
        Outline { middle: ((l + r) / 2.0, (t + b) / 2.0), round, ends: ((r - l) / 2.0 - round).max(0.0) }
    }
    /// The columns between its two ends, where a row of it is all the same.
    fn straight(&self) -> (i32, i32) {
        let a = (self.middle.0 - self.ends).ceil() as i32;
        (a, ((self.middle.0 + self.ends).floor() as i32).max(a))
    }
    #[inline(always)]
    fn far(&self, p: P) -> Far {
        let (x, y) = (p.0 - self.middle.0, p.1 - self.middle.1);
        let beyond = (x.abs() - self.ends).max(0.0) * x.signum();
        // (`hypot` guards against numbers no glass has, and is a call; this is one instruction)
        let far = (beyond * beyond + y * y).sqrt().max(1e-4);
        (far - self.round, beyond / far, y / far)
    }
}

/// A body of one tone, `seen` of it, and along its edge a fine line of white, `line` of it (one device pixel; none on a light page).
pub fn body(cv: &mut Canvas, at: At, tone: Color, line: f32, seen: f32) {
    let (outline, all) = (Outline::of(at), covers(at).intersect(cv.clip()));
    if all.is_empty() || seen <= 0.0 {
        return;
    }
    // how much of a pixel it covers `d` beyond its edge, and in which tone
    let of = |d: f32| {
        let (all, within) = ((0.5 - d).clamp(0.0, 1.0), (-0.5 - d).clamp(0.0, 1.0));
        let lit = if all > within { line * (all - within) / all } else { 0.0 };
        (if lit > 0.0 { mix_w(tone, WHITE, (lit * 256.0).round() as u32) } else { tone }, (all * seen * 256.0).round() as u32)
    };
    let (a, b) = outline.straight();
    let (a, b) = (a.clamp(all.x0, all.x1), b.clamp(all.x0, all.x1));
    for y in all.y0..all.y1 {
        let fy = y as f32 + 0.5;
        let row = &mut cv.px[y as usize * cv.w..][..cv.w];
        let (c, w) = of((fy - outline.middle.1).abs() - outline.round);
        blend_slice_w(&mut row[a as usize..b as usize], c, w);
        for x in (all.x0..a).chain(b..all.x1) {
            let (c, w) = of(outline.far((x as f32 + 0.5, fy)).0);
            if w > 0 {
                row[x as usize] = mix_w(row[x as usize], c, w);
            }
        }
    }
}

/// What depends only on how far a pixel is from the edge of smoke, for each sixteenth of a pixel from half a one outside it: how far it is bent there; the line of light and the glow behind it, where
/// the edge faces up; and the line and what has gathered, where it faces down (256ths of white).
#[derive(Default)]
struct Edge {
    of: Option<Smoke>,
    at: Vec<[f32; 5]>,
}
const FINE: f32 = 16.0;
impl Edge {
    fn is(&mut self, smoke: &Smoke) {
        if self.of.replace(*smoke) == Some(*smoke) {
            return;
        }
        self.at.clear();
        self.at.extend((0..=((RIM + 1.0) * FINE) as usize).map(|n| {
            let d = 0.5 - n as f32 / FINE;
            let (e, line) = ((1.0 + d / RIM).clamp(0.0, 1.0), line(d) * 256.0);
            [BENDS * e * e, line * smoke.line, 25.6 * smoke.line * e * e * e, line * smoke.foot, 41.0 * smoke.foot * e * e]
        }));
    }
    /// How far it is bent `d` from the edge, which faces (_, ny) there, and how much of white lies on it.
    #[inline(always)]
    fn at(&self, d: f32, ny: f32) -> (f32, f32) {
        // (between two of them: it gets larger by less than a sixteenth, and its light does not go in steps)
        let far = ((0.5 - d) * FINE).clamp(0.0, (self.at.len() - 2) as f32);
        let (n, k) = (far as usize, far.fract());
        let [by, line, glow, foot, gathered]: [f32; 5] = std::array::from_fn(|i| self.at[n][i] + (self.at[n + 1][i] - self.at[n][i]) * k);
        let light = if ny < 0.0 { line * (0.14 + 0.86 * ny * ny) - glow * ny } else { line * 0.14 + foot * ny * ny + gathered * ny };
        (by, light)
    }
}

impl Under {
    /// The page has been drawn, as far as the canvas is clipped to, and nothing lies on that part of it yet: `part` of it is kept. What was not drawn is as it was kept before.
    pub fn keep(&mut self, cv: &Canvas, part: Rect) {
        // (on whole cells of the small picture, or that would be another one for every part)
        let part = Rect::new(part.x0.max(0) & !3, part.y0.max(0) & !3, (part.x1 + 3 & !3).min(cv.w as i32), (part.y1 + 3 & !3).min(cv.h as i32));
        if part.is_empty() {
            return self.gone();
        }
        let (wide, clip) = (part.width() as usize, cv.clip());
        self.spare.clear();
        self.spare.reserve(wide * part.height() as usize);
        for y in part.y0..part.y1 {
            let row = y as usize * cv.w;
            self.spare.extend_from_slice(&cv.px[row + part.x0 as usize..row + part.x1 as usize]);
        }
        if let Some(had) = self.at.filter(|_| clip.intersect(part) != part) {
            let both = had.intersect(part);
            for y in both.y0..both.y1.max(both.y0) {
                let drawn = if (clip.y0..clip.y1).contains(&y) { (clip.x0.clamp(both.x0, both.x1), clip.x1.clamp(both.x0, both.x1)) } else { (both.x1, both.x1) };
                for (a, b) in [(both.x0, drawn.0), (drawn.1, both.x1)] {
                    if a < b {
                        let (from, to) = ((y - had.y0) as usize * had.width() as usize, (y - part.y0) as usize * wide);
                        self.spare[to + (a - part.x0) as usize..to + (b - part.x0) as usize].copy_from_slice(&self.px[from + (a - had.x0) as usize..from + (b - had.x0) as usize]);
                    }
                }
            }
        }
        // (nothing of it is another one, as when only her ring in the menu goes round: its soft picture is still right)
        if self.at == Some(part) && self.px == self.spare {
            return;
        }
        std::mem::swap(&mut self.px, &mut self.spare);
        (self.at, self.soft) = (Some(part), None);
    }
    /// Neither lies on the page any more: the next time it is another one.
    pub fn gone(&mut self) {
        self.at = None;
    }

    /// The small picture of what is kept, out of focus, in the light and colour it has through `smoke`.
    fn soften(&mut self, smoke: &Smoke) {
        if self.soft.replace(*smoke) == Some(*smoke) {
            return;
        }
        let at = self.at.unwrap_or(Rect::new(0, 0, 0, 0));
        self.small.take_of(&self.px, [at.width() as usize, at.height() as usize], 2);
        self.small.soft(&mut self.other);
        self.small.soft(&mut self.other);
        let (own, keep) = ((smoke.own << 8) as i32, smoke.keep as i32);
        for cell in self.small.v.chunks_exact_mut(4) {
            let [b, g, r] = [cell[0], cell[1], cell[2]].map(i32::from);
            let grey = (29 * b + 150 * g + 77 * r) >> 8;
            for (to, c) in cell.iter_mut().zip([b, g, r]) {
                let c = (grey + ((c - grey) * COLOUR >> 8)).max(0);
                *to = (own + (c * keep >> 8)).min(0xFFFF) as u16;
            }
            cell[3] = 0xFF00;
        }
    }
    /// A place of it (from its own corner on, pixels).
    #[inline(always)]
    fn through(&self, x: f32, y: f32) -> Color {
        let s = &self.small;
        let (u, v) = (((x / 4.0 - 0.5 - s.x0 as f32) * 256.0) as i32, ((y / 4.0 - 0.5 - s.y0 as f32) * 256.0) as i32);
        let (u, v) = (u.clamp(0, (s.w as i32 - 1) * 256 - 1), v.clamp(0, (s.h as i32 - 1) * 256 - 1));
        let (i, j, fx, fy) = ((u >> 8) as usize, (v >> 8) as usize, (u & 255) as u32, (v & 255) as u32);
        let (a, b) = ((j * s.w + i) * 4, ((j + 1) * s.w + i) * 4);
        four(&s.v[a..a + 8], &s.v[b..b + 8], fx, fy)
    }

    /// A body of smoke over the page.
    pub fn smoke(&mut self, cv: &mut Canvas, to: At, smoke: &Smoke) {
        let (Some(at), all) = (self.at, covers(to).intersect(cv.clip())) else { return };
        if all.is_empty() {
            return;
        }
        self.soften(smoke);
        self.edge.is(smoke);
        let outline = Outline::of(to);
        // the columns between the two round ends: there the edge is straight, and a row of it is a row of what is under it
        let (a, b) = outline.straight();
        let (a, b) = (a.clamp(all.x0, all.x1), b.clamp(all.x0, all.x1));
        self.turns.iter_mut().for_each(|t| t.of = None);
        let own = Rect::new(a - at.x0, 0, b - at.x0, 1);
        for y in all.y0..all.y1 {
            let fy = y as f32 + 0.5;
            let d = (fy - outline.middle.1).abs() - outline.round;
            let cover = (0.5 - d).clamp(0.0, 1.0);
            let whole = (cover * 256.0).round() as u32;
            if whole > 0 && a < b {
                let ny = if fy < outline.middle.1 { -1.0 } else { 1.0 };
                let (by, light) = self.edge.at(d, ny);
                let from = (y - at.y0 - (ny * by).round() as i32).clamp(0, at.height() - 1);
                let light = ((light * cover) as u32).min(whole);
                let [(near, of), (next, _)] = self.small.rows_of(from);
                for j in [near, next] {
                    self.small.draw_out(&mut self.turns[j.rem_euclid(2) as usize], j, own);
                }
                let (first, wide) = ((own.x0 - self.small.left(own)) as usize, (b - a) as usize);
                let share = ((whole - light) * of + 4) >> 3;
                let mut rows = From::none();
                rows.add(&self.turns[near.rem_euclid(2) as usize].px[first..first + wide], share);
                rows.add(&self.turns[next.rem_euclid(2) as usize].px[first..first + wide], whole - light - share);
                let to = y as usize * cv.w + a as usize;
                mix(&mut cv.px[to..to + wide], 256 - whole, rows.all(), WHITE, light);
            }
            // the two round ends
            for x in (all.x0..a).chain(b..all.x1) {
                self.pixel(cv, at, (x, y), outline.far((x as f32 + 0.5, fy)));
            }
        }
    }
    /// One pixel of smoke, `d` from its edge.
    #[inline(always)]
    fn pixel(&self, cv: &mut Canvas, at: Rect, (x, y): (i32, i32), (d, nx, ny): Far) {
        let cover = (0.5 - d).clamp(0.0, 1.0);
        if cover <= 0.004 {
            return;
        }
        let (by, light) = self.edge.at(d, ny);
        let c = self.through((x - at.x0) as f32 + 0.5 - nx * by, (y - at.y0) as f32 + 0.5 - ny * by);
        let c = if light >= 1.0 { mix_w(c, WHITE, light as u32) } else { c };
        let to = &mut cv.px[y as usize * cv.w + x as usize];
        *to = if cover >= 1.0 { c } else { mix_w(*to, c, (cover * 256.0) as u32) };
    }

    /// A lens over the page. `dark`: the page is; then the lens is a hair lighter than it.
    pub fn lens(&mut self, cv: &mut Canvas, lens: &Lens, dark: bool) {
        self.pane(cv, lens, dark, &PANE);
    }
    fn pane(&mut self, cv: &mut Canvas, lens: &Lens, dark: bool, pane: &Pane) {
        let (Some(at), all) = (self.at, covers(lens.at).intersect(cv.clip())) else { return };
        if all.is_empty() || at.width() < 2 || at.height() < 2 {
            return;
        }
        let (veil, own) = if dark { (0xFF12_1212, 14) } else { (WHITE, 10) };
        let outline = Outline::of(lens.at);
        let (mx, my) = outline.middle;
        let (wide, high) = (at.width(), at.height());
        let (ox, oy) = (lens.of.0 - at.x0 as f32, lens.of.1 - at.y0 as f32);
        // what depends only on how far a pixel is from the edge, for each quarter of a pixel: how much further out one looks, how pale that is, the line of light, the shade (256ths)
        const STEPS: usize = 32 * 4 + 3;
        let steps: [[f32; 4]; STEPS] = std::array::from_fn(|n| {
            let d = 0.5 - n as f32 / 4.0;
            let e = (1.0 + d / pane.rim).clamp(0.0, 1.0);
            // (as a round edge bends: hardly at first, and ever more)
            [pane.bends * (1.0 - (1.0 - e * e * 0.985).sqrt()), pane.veil * e * e * 256.0, line(d) * pane.light * 256.0, (1.0 + d / SHADE_IN).clamp(0.0, 1.0).powi(2) * 256.0]
        });
        // (between the two round ends a row is the same all along but for what it shows)
        for y in all.y0..all.y1 {
            let fy = y as f32 + 0.5;
            let row = y as usize * cv.w;
            for x in all.x0..all.x1 {
                let fx = x as f32 + 0.5;
                let (d, nx, ny) = outline.far((fx, fy));
                let cover = (0.5 - d).clamp(0.0, 1.0);
                if cover <= 0.004 {
                    continue;
                }
                let [by, pale, light, shade] = steps[(((0.5 - d) * 4.0) as usize).min(STEPS - 1)];
                let (sx, sy) = (ox + (fx - mx) / lens.times + nx * by - 0.5, oy + (fy - my) / lens.times + ny * by - 0.5);
                let mut c = mix_w(self.sharp(sx, sy, wide, high), WHITE, own);
                if pale >= 1.0 {
                    c = mix_w(c, veil, pale as u32);
                }
                let dim = shade * (pane.shade * ny.max(0.0) + pane.round);
                if dim >= 1.0 {
                    c = mix_w(c, if dark { WHITE } else { 0xFF00_0000 }, dim as u32);
                }
                if light >= 1.0 && -ny > LIGHT_ENDS {
                    let up = (-ny - LIGHT_ENDS) / (1.0 - LIGHT_ENDS);
                    c = mix_w(c, WHITE, (light * up * up * (3.0 - 2.0 * up)) as u32);
                }
                let to = &mut cv.px[row + x as usize];
                *to = if cover >= 1.0 { c } else { mix_w(*to, c, (cover * 256.0) as u32) };
            }
        }
    }
    /// A place of the page itself (from its own corner on, pixels), between four of its own.
    #[inline(always)]
    fn sharp(&self, x: f32, y: f32, wide: i32, high: i32) -> Color {
        let (u, v) = ((x.clamp(0.0, (wide - 1) as f32) * 128.0) as i32, (y.clamp(0.0, (high - 1) as f32) * 128.0) as i32);
        // (at its last column and row there is none beyond: it stands twice)
        let (i, j) = (((u >> 7) as usize).min(wide as usize - 2), ((v >> 7) as usize).min(high as usize - 2));
        let (fx, fy) = ((u - (i as i32) * 128) as u32, (v - (j as i32) * 128) as u32);
        let rows = &self.px[j * wide as usize + i..][..wide as usize + 2];
        between([rows[0], rows[1]], [rows[wide as usize], rows[wide as usize + 1]], fx, fy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faceplate::dark;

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
    fn paper(page: Color) -> Canvas {
        let mut cv = Canvas::new(720, 400);
        cv.fill(cv.bounds(), page);
        cv
    }
    const AT: At = [37.5, 120.0, 600.0, 208.0];
    const LENS: Lens = Lens { at: [200.0, 60.0, 448.0, 164.0], of: (330.0, 270.0), times: 1.25 };

    /// The page, and what lies on it, as far as the canvas is clipped to.
    fn lay(under: &mut Under, cv: &mut Canvas, page: &Canvas, black: bool) {
        let clip = cv.clip();
        cv.copy_rows(page, clip.y0, clip.y1);
        under.keep(cv, looks(AT).union(LENS.looks()));
        if black { body(cv, AT, dark::KEY, dark::EDGE, 1.0) } else { under.smoke(cv, AT, &SMOKE) }
        under.lens(cv, &LENS, true);
    }

    /// Any part of a page drawn alone is what it is on the page drawn whole, though something lay all round it already; and nothing round it is touched.
    #[test]
    fn a_part_drawn_alone_is_what_it_is_on_the_whole_page() {
        for black in [false, true] {
            let (page, mut under, mut whole) = (noise(720, 400), Under::default(), Canvas::new(720, 400));
            lay(&mut under, &mut whole, &page, black);
            for part in [Rect::new(300, 150, 340, 180), Rect::new(36, 118, 60, 140), Rect::new(280, 200, 330, 260), Rect::new(0, 0, 720, 130), Rect::new(599, 160, 601, 162), Rect::new(190, 50, 230, 110)] {
                let mut cv = Canvas::new(720, 400);
                cv.px.copy_from_slice(&whole.px);
                cv.set_clip(part);
                cv.fill(part, 0xFF12_AB34);
                lay(&mut under, &mut cv, &page, black);
                let other = (0..720 * 400).find(|i| cv.px[*i] != whole.px[*i]);
                assert_eq!(other.map(|i| (i % 720, i / 720)), None, "black {black}, part {part:?}");
            }
        }
    }

    /// Black is black, all of it, with nothing round it on a light page; on a dark one it is a step lighter than that, and one fine line runs along its edge.
    #[test]
    fn black_is_one_tone_and_has_a_fine_line_only_in_the_dark() {
        let at = [40.0, 120.0, 600.0, 208.0];
        let mut cv = paper(0xFFFF_FFFF);
        body(&mut cv, at, dark::BLACK, 0.0, 1.0);
        assert!((120..208).all(|y| (90..550).all(|x| cv.get(x, y) == dark::BLACK)) && (90..550).all(|x| cv.get(x, 119) & cv.get(x, 208) == 0xFFFF_FFFF));
        // (its ends are half circles: half way up it is as long as it is said to be, at its top it begins where the circle does)
        let grey = |x: i32, y: i32| cv.get(x, y) & 255;
        assert!(grey(39, 163) == 255 && grey(40, 163) <= 2 && grey(599, 163) <= 2 && grey(600, 163) == 255);
        assert!((40..70).all(|x| grey(x, 121) == 255) && grey(84, 121) == 0);
        let mut cv = paper(0xFF00_0000);
        body(&mut cv, at, dark::KEY, dark::EDGE, 1.0);
        let line = mix_w(dark::KEY, WHITE, (dark::EDGE * 256.0).round() as u32);
        let column: Vec<Color> = (119..=208).map(|y| cv.get(300, y)).collect();
        assert_eq!((column[0], column[1], column[2], column[87], column[88], column[89]), (0xFF00_0000, line, dark::KEY, dark::KEY, line, 0xFF00_0000));
        assert!((cv.get(40, 163) & 255).abs_diff(line & 255) <= 1, "round its ends, too");
    }

    /// It lies between the pixels as well as on them: a little larger, or carried by less than a pixel, it goes that far and not in steps. So nothing of it jumps as it comes to rest.
    #[test]
    fn it_never_goes_in_steps() {
        let mut was = None::<(f64, f64)>;
        for n in 0..40 {
            let by = n as f32 * 0.1;
            let mut cv = paper(0xFFFF_FFFF);
            body(&mut cv, [100.0 - by, 100.0 + by, 400.0 + by, 180.0 + by], dark::BLACK, 0.0, 1.0);
            let dark = |x: i32, y: i32| f64::from(255 - (cv.get(x, y) & 255)) / 255.0;
            let (wide, top) = ((0..720).map(|x| dark(x, 140)).sum::<f64>(), 200.0 - (0..200).map(|y| dark(250, y)).sum::<f64>());
            if let Some(w) = was {
                // (as near as eight bits a pixel can say it; in steps it would be nothing, nothing, two)
                assert!((wide - w.0 - 0.2).abs() < 0.04, "{n}: {} wider", wide - w.0);
            }
            assert!((top - 200.0 + 80.0).abs() < 0.02, "as high as it was");
            was = Some((wide, top));
        }
    }

    /// Smoke over a page of one tone has one tone, but for the light on its edges: dark on white, lighter than black on black. And white words can be read on it, whatever is under it.
    #[test]
    fn smoke_is_dark_on_white_and_light_on_black_and_white_words_can_be_read_on_it() {
        for (page, smoke, tone) in [(0xFFFF_FFFFu32, SMOKE, 45..52), (0xFF00_0000, SMOKE_DARK, 38..42)] {
            let (mut cv, mut under) = (paper(page), Under::default());
            under.keep(&cv, looks(AT));
            under.smoke(&mut cv, AT, &smoke);
            let row = |y: i32| (cv.get(300, y) & 255) as i32;
            assert!(tone.contains(&row(164)) && (145..185).all(|y| row(y) == row(164)), "{} {:?}", row(164), (145..185).map(row).collect::<Vec<_>>());
            assert!(row(121) > row(164) + 60 && row(206) > row(164) + 12, "a line of light above, a little below: {} {}", row(121), row(206));
            assert_eq!((cv.get(300, 119), cv.get(300, 209)), (page, page), "and nothing beside it");
        }
        for smoke in [SMOKE, SMOKE_DARK] {
            let lightest = smoke.own + 255 * smoke.keep / 256;
            assert!(lightest <= 96, "a picture of pure white is no lighter than that under it: {lightest}");
        }
    }

    /// What the phone's processor does at once is what one by one is meant.
    #[test]
    fn four_cells_at_once_are_the_same_as_one_by_one() {
        let mut n = 7u32;
        let mut next = || { n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); n >> 16 };
        for _ in 0..4000 {
            let (a, b): ([u16; 8], [u16; 8]) = (std::array::from_fn(|k| if k % 4 == 3 { 0xFF00 } else { next() as u16 }), std::array::from_fn(|k| if k % 4 == 3 { 0xFF00 } else { next() as u16 }));
            let (fx, fy) = (next() & 255, next() & 255);
            assert_eq!(four(&a, &b, fx, fy), four_one_by_one(&a, &b, fx, fy), "{a:?} {b:?} {fx} {fy}");
            let (a, b) = ([next() << 16 | next(), next() << 16 | next()], [next() << 16 | next(), next() << 16 | next()]);
            let (fx, fy) = (next() % 129, next() % 129);
            assert_eq!(between(a, b, fx, fy), between_one_by_one(a, b, fx, fy), "{a:08x?} {b:08x?} {fx} {fy}");
        }
        // (at both ends of the way it is the pixel itself)
        assert_eq!((between([0xFF10_2030, 0xFF40_5060], [0xFF70_8090, 0xFFA0_B0C0], 0, 128), between([0xFF10_2030, 0xFF40_5060], [0xFF70_8090, 0xFFA0_B0C0], 128, 0)), (0xFF70_8090, 0xFF40_5060));
    }

    /// In its middle a lens shows the place it is meant to, larger by what it says.
    #[test]
    fn a_lens_shows_what_it_stands_for_larger() {
        let mut page = paper(0xFFFF_FFFF);
        // two lines on either side of the place, 40 apart
        page.fill(Rect::new(309, 200, 311, 340), 0xFF00_0000);
        page.fill(Rect::new(349, 200, 351, 340), 0xFF00_0000);
        let (mut under, mut cv) = (Under::default(), Canvas::new(720, 400));
        cv.px.copy_from_slice(&page.px);
        under.keep(&cv, LENS.looks());
        under.lens(&mut cv, &LENS, false);
        let dark: Vec<i32> = (240..410).filter(|x| cv.get(*x, 112) & 255 < 128).collect();
        let (a, b) = (dark[0], dark[dark.len() - 1]);
        assert!((a + b + 1 - 648).abs() <= 1 && (b - a - 52).abs() <= 1, "{dark:?}");
        assert_eq!(cv.get(324, 112) & 255, 255, "between them it is the page");
    }

    /// For the eye: GLASS_SHEET=DIR writes five panes over the same words, on a white page and on a black one, as large as they are and enlarged; the first is the one that is used.
    #[test]
    fn five_panes_beside_each_other() {
        let Ok(dir) = std::env::var("GLASS_SHEET") else { return };
        let _look = crate::faceplate::look::hold_worn();
        let f = crate::faceplate::Typography::load();
        let style = crate::faceplate::Style { mono: false, size: 16.0, line: 24.0, weight: 400, tracking_em: -0.008, uppercase: false };
        let panes = [
            PANE,
            Pane { rim: 14.0, bends: 12.0, veil: 0.0, light: 0.85, shade: 0.07, round: 0.0 },
            Pane { rim: 16.0, bends: 17.0, veil: 0.40, light: 0.85, shade: 0.10, round: 0.0 },
            Pane { rim: 12.0, bends: 9.0, veil: 0.0, light: 0.60, shade: 0.05, round: 0.03 },
            Pane { rim: 14.0, bends: 13.0, veil: 0.30, light: 0.85, shade: 0.10, round: 0.045 },
        ];
        let (w, h) = (360, 330);
        for (name, ground, ink, night) in [("light", 0xFFFF_FFFF, 0xFF00_0000, false), ("dark", 0xFF00_0000, 0xFFFF_FFFF, true)] {
            let mut sheet = Canvas::new(w * panes.len(), h);
            for (n, pane) in panes.iter().enumerate() {
                let mut cv = Canvas::new(720, h);
                cv.fill(cv.bounds(), ground);
                for (k, text) in ["Maps was open for two hours", "tenth of your battery. It does", "be open now: the way home", "well-known to you. Until eight"].into_iter().enumerate() {
                    f.label(&mut cv, style, text, 24.0, 40.0 + 24.0 * k as f32, ink);
                }
                let film = Rect::new(48, 2 * 88, 2 * 90, 2 * 112);
                for y in film.y0..film.y1 {
                    blend_slice_w(&mut cv.px[y as usize * 720..][film.x0 as usize..film.x1 as usize], ink, if night { 58 } else { 39 });
                }
                let (tall, wide) = (96.0, 256.0);
                let lens = Lens { at: [180.0 - wide / 2.0, 146.0 - tall, 180.0 + wide / 2.0, 146.0], of: (180.0, 200.0), times: 1.25 };
                let mut under = Under::default();
                under.keep(&cv, lens.looks());
                under.pane(&mut cv, &lens, night, pane);
                for y in 0..h {
                    sheet.px[y * w * panes.len() + n * w..][..w].copy_from_slice(&cv.px[y * 720..][..w]);
                }
            }
            let mut out = format!("P6 {} {} 255\n", sheet.w, sheet.h).into_bytes();
            out.extend(sheet.px.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8]));
            std::fs::write(format!("{dir}/panes-{name}.ppm"), out).unwrap();
        }
    }

    /// `cargo test --release -p violet how_long_glass_takes -- --ignored --nocapture`. A phone takes 10 to 15 times as long.
    #[test]
    #[ignore = "a measurement, not a check"]
    fn how_long_glass_takes() {
        let (page, mut under, mut cv) = (noise(720, 1600), Under::default(), Canvas::new(720, 1600));
        cv.px.copy_from_slice(&page.px);
        let menu = [20.0, 400.0, 664.0, 488.0];
        let mut clock = |name: &str, draw: &mut dyn FnMut(&mut Under, &mut Canvas)| {
            let t = std::time::Instant::now();
            (0..400).for_each(|_| draw(&mut under, &mut cv));
            println!("{name}: {:.3} ms", t.elapsed().as_secs_f64() * 1000.0 / 400.0);
        };
        clock("black", &mut |_, cv| body(cv, menu, dark::BLACK, 0.0, 1.0));
        clock("black in the dark", &mut |_, cv| body(cv, menu, dark::KEY, dark::EDGE, 1.0));
        clock("smoke", &mut |under, cv| {
            under.keep(cv, looks(menu));
            under.smoke(cv, menu, &SMOKE);
        });
        clock("a lens", &mut |under, cv| {
            under.keep(cv, LENS.looks());
            under.lens(cv, &LENS, true);
        });
    }
}
