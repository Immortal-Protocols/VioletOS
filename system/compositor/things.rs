//! What stands on the black of a question, the lock and the pad (ask_card.rs, pad_page.rs), as a list: letters and pictures, each with its place at rest, and keys. It is put together once a picture, and drawn from as often as somebody asks for rows of it.
//!
//! **A letter is unpacked once** and kept in three sizes, each half of the one before (`Cuts`). On its way with the black it is as large as that by now: then each of its pixels is taken from the two that are the next larger and the next smaller, which is a mean of all it covers, and out
//! of focus it is taken from smaller ones. (Unpacked again for every sixteen rows and asked at nine places for every pixel it was most of a picture's 58 ms on the Moto G Play, 28 December.) **A key is drawn by how wide it is in a row**, not by asking at each of its pixels.
use super::ask_card::{Carried, BLACK};
use super::prompt_type::{self, blend};
use super::{lnf, sqrtf, Hardware, Pen, W};

/// Room for the letters of the longest question, its picture and a pairing's figures (`tests/things.rs`), each with its two smaller ones and a clear pixel round each.
const ROOM: usize = 96 * 1024;
const MOST_CUTS: usize = 96;
/// And for the pad with its keyboard and every line it may have.
const MOST: usize = 256;
/// Out of focus it is taken from one so many times smaller (as powers of 2), at the most; and this much less than half as large it is the next smaller one alone.
const FOCUS: f32 = 2.2;
const SHARPER: f32 = 0.12;

#[derive(Clone, Copy)]
struct Cut {
    of: u32,
    at: u32,
    w: u16,
    h: u16,
}
struct Cuts {
    px: [u8; ROOM],
    used: usize,
    list: [Cut; MOST_CUTS],
    n: usize,
    /// Something had no room: all of it goes, and what is needed now is unpacked again.
    full: bool,
}
/// The box of one and the next smaller one of it.
fn half(n: usize) -> usize {
    n.div_ceil(2)
}
impl Cuts {
    const fn new() -> Cuts {
        Cuts { px: [0; ROOM], used: 0, list: [Cut { of: 0, at: 0, w: 0, h: 0 }; MOST_CUTS], n: 0, full: false }
    }
    /// The one whose runs are at `of` in the atlas: which it is here. `unpack`: its coverage, 0 to 255, laid into the rows it is given (`stride` apart).
    fn cut(&mut self, of: u32, w: usize, h: usize, unpack: impl FnOnce(&mut dyn FnMut(i32, i32, u32))) -> Option<u16> {
        if let Some(k) = self.list[..self.n].iter().position(|c| c.of == of) {
            return Some(k as u16);
        }
        let (w1, h1) = (half(w), half(h));
        let (w2, h2) = (half(w1), half(h1));
        let sizes = [(w + 2) * (h + 2), (w1 + 2) * (h1 + 2), (w2 + 2) * (h2 + 2)];
        let all: usize = sizes.iter().sum();
        if self.n == MOST_CUTS || self.used + all > ROOM {
            self.full = true;
            return None;
        }
        let at = self.used;
        let px = &mut self.px[at..at + all];
        px.fill(0);
        let stride = w + 2;
        unpack(&mut |from, to, level| {
            for k in from as usize..to as usize {
                if let Some(p) = px.get_mut((k / w + 1) * stride + k % w + 1) {
                    *p = level as u8;
                }
            }
        });
        let mut from = (0, w, h);
        for (n, (w, h)) in [(w1, h1), (w2, h2)].into_iter().enumerate() {
            let to = from.0 + sizes[n];
            let (large, small) = px.split_at_mut(to);
            let (large, s) = (&large[from.0..], from.1 + 2);
            for y in 0..h {
                for x in 0..w {
                    // (an odd last one is a mean with what is clear beside it)
                    let (u, v) = (2 * x + 1, 2 * y + 1);
                    let one = |u: usize, v: usize| large.get(v * s + u).copied().unwrap_or(0) as u32;
                    small[(y + 1) * (w + 2) + x + 1] = ((one(u, v) + one(u + 1, v) + one(u, v + 1) + one(u + 1, v + 1) + 2) / 4) as u8;
                }
            }
            from = (to, w, h);
        }
        self.list[self.n] = Cut { of, at: at as u32, w: w as u16, h: h as u16 };
        self.used += all;
        self.n += 1;
        Some(self.n as u16 - 1)
    }
}

/// `ink` over what is there by `a` of 256. (What stands on this black, and that itself, is black, white or a grey: one of its three colours says all.)
fn grey(px: &mut u32, ink: u32, a: u32) {
    let v = ((*px & 255) * (256 - a) + (ink & 255) * a + 128) >> 8;
    *px = 0xff00_0000 | v << 16 | v << 8 | v;
}
/// As wide as the largest that is kept, with its border (a picture: 128).
const WIDEST: usize = 132;

/// Some columns of a row in up to `N` pieces, by fours: so many pixels go out at once.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Spans<const N: usize>([(u8, u8); N]);
impl<const N: usize> Spans<N> {
    pub const NONE: Spans<N> = Spans([(0, 0); N]);
    pub fn add(&mut self, l: u32, r: u32) {
        if l >= r {
            return;
        }
        let (mut l, mut r) = ((l / 4) as u8, r.div_ceil(4) as u8);
        loop {
            // (what it touches, or all but, becomes one with it)
            for s in &mut self.0 {
                if s.0 < s.1 && s.0 <= r.saturating_add(1) && l <= s.1.saturating_add(1) {
                    (l, r) = (l.min(s.0), r.max(s.1));
                    *s = (0, 0);
                }
            }
            if let Some(free) = self.0.iter_mut().find(|s| s.0 == s.1) {
                *free = (l, r);
                return;
            }
            // (no room for one more: it and the nearest are one)
            let far = |s: &(u8, u8)| if s.0 > r { s.0 - r } else { l - s.1.min(l) };
            let Some(near) = self.0.iter_mut().min_by_key(|s| far(s)) else { return };
            (l, r) = (l.min(near.0), r.max(near.1));
            *near = (0, 0);
        }
    }
    pub fn each(&self, mut f: impl FnMut(u32, u32)) {
        for (l, r) in self.0 {
            if l < r {
                f(l as u32 * 4, r as u32 * 4);
            }
        }
    }
}
/// Where something stands in a row (a pad has three keys beside each other).
pub type Stood = Spans<3>;

/// One thing: its box at rest (device px), and how round it is by its corners, or which cut it is.
#[derive(Clone, Copy)]
struct Thing {
    at: [f32; 4],
    round: f32,
    cut: u16,
    ink: u32,
}
const KEY: u16 = u16::MAX;

pub struct Things {
    list: [Thing; MOST],
    n: usize,
    cuts: Cuts,
}
/// Where all of it stands in a picture: how much of it is seen (of 256), and where the black has it, on its way.
#[derive(Clone, Copy)]
pub struct Stands<'a> {
    pub share: u32,
    pub by: Option<&'a Carried>,
}
impl Things {
    pub const fn new() -> Things {
        Things { list: [Thing { at: [0.0; 4], round: 0.0, cut: 0, ink: 0 }; MOST], n: 0, cuts: Cuts::new() }
    }
    /// All of it anew: `lay` puts each thing there.
    pub fn begin(&mut self, lay: impl Fn(&mut Things)) {
        for _ in 0..2 {
            self.n = 0;
            lay(self);
            if !self.cuts.full {
                return;
            }
            (self.cuts.full, self.cuts.used, self.cuts.n) = (false, 0, 0);
        }
    }
    fn push(&mut self, t: Thing) {
        if let Some(to) = self.list.get_mut(self.n) {
            *to = t;
            self.n += 1;
        }
    }
    /// A letter or a picture, `w` by `h` as it is kept, in the box `at` (as large as that, or smaller).
    pub fn cut(&mut self, of: usize, (w, h): (i32, i32), at: [f32; 4], ink: u32, unpack: impl FnOnce(&mut dyn FnMut(i32, i32, u32))) {
        if w <= 0 || h <= 0 {
            return;
        }
        if let Some(cut) = self.cuts.cut(of as u32, w as usize, h as usize, unpack) {
            self.push(Thing { at, round: 0.0, cut, ink });
        }
    }
    /// A key, its corners round by `round`: as far as that is half its height, its ends are.
    pub fn key(&mut self, at: [f32; 4], round: f32, tone: u32) {
        self.push(Thing { at, round, cut: KEY, ink: tone });
    }

    /// Where a thing's box is now, and how much farther it reaches at the most: two pixels of the smaller one it is taken from (`print`).
    fn now(t: &Thing, s: Stands) -> ([f32; 4], f32) {
        match s.by {
            Some(c) => {
                let (x, y) = c.to(t.at[0], t.at[1]);
                ([x, y, t.at[2] * c.size, t.at[3] * c.size], if t.cut == KEY { c.soft + 1.0 } else { 2.7 + 1.5 * c.soft })
            }
            None => (t.at, 1.0),
        }
    }
    /// Where there is anything of it in each of the rows from `y0` on, and a number for what that is: two pictures in which it is the same have the same there.
    pub fn across(&self, y0: u32, rows: &mut [(Stood, u32)], s: Stands) {
        rows.fill((Stood::NONE, 0));
        if s.share == 0 {
            return;
        }
        let sum = |all: &[u32]| all.iter().fold(0x811c_9dc5u32, |h, v| (h ^ v).wrapping_mul(0x0100_0193).rotate_left(5));
        let y1 = y0 + rows.len() as u32;
        for t in &self.list[..self.n] {
            let ([x, y, w, h], more) = Self::now(t, s);
            let (a, b) = ((y - more).max(y0 as f32) as u32, ((y + h + more + 1.0).max(0.0) as u32).min(y1));
            if a >= b {
                continue;
            }
            let (l, r) = ((x - more).max(0.0) as u32, ((x + w + more + 1.0).max(0.0) as u32).min(W));
            let what = sum(&[x.to_bits(), y.to_bits(), w.to_bits(), h.to_bits(), t.round.to_bits(), more.to_bits(), t.ink, self.cuts.list.get(t.cut as usize).map_or(0, |c| c.of + 1), s.share]);
            for row in a..b {
                if let Some(at) = rows.get_mut((row - y0) as usize) {
                    at.0.add(l, r);
                    at.1 = (at.1 ^ what).wrapping_mul(0x0100_0193);
                }
            }
        }
    }
    /// The rows of it that are in the pen's clip, over what is there.
    pub fn draw<B: Hardware>(&self, p: &mut Pen<B>, s: Stands) {
        if s.share == 0 {
            return;
        }
        for t in &self.list[..self.n] {
            let (at, more) = Self::now(t, s);
            if at[1] - more >= p.clip.y1 as f32 || at[1] + at[3] + more <= p.clip.y0 as f32 {
                continue;
            }
            if t.cut == KEY {
                let c = s.by;
                key(p, at, t.round * c.map_or(1.0, |c| c.size), blend(BLACK, t.ink, (s.share * 255) >> 8), c.map_or(0.0, |c| c.soft));
            } else if let Some(cut) = self.cuts.list.get(t.cut as usize) {
                self.print(p, cut, at, t.ink, s.share, s.by.map_or(0.0, |c| c.soft / Carried::SOFTEST));
            }
        }
    }
    fn print<B: Hardware>(&self, p: &mut Pen<B>, c: &Cut, [x, y, w, h]: [f32; 4], ink: u32, share: u32, soft: f32) {
        let clip = p.clip;
        let (cw, ch) = (c.w as usize, c.h as usize);
        if w >= cw as f32 - 0.01 && soft <= 0.0 {
            // (as it is kept, on whole pixels)
            let (left, top) = ((x + 0.5) as u32, (y + 0.5) as u32);
            let px = &self.cuts.px[c.at as usize..];
            for row in top.max(clip.y0)..(top + ch as u32).min(clip.y1) {
                let from = (row - top + 1) as usize * (cw + 2) + 1;
                let Some((first, to)) = p.span(row, left, left + cw as u32) else { continue };
                for (px, a) in to.iter_mut().zip(px[from..].iter().skip((first - left) as usize)) {
                    if *a != 0 {
                        grey(px, ink, (*a as u32 + (*a as u32 >> 7)) * share >> 8);
                    }
                }
            }
            return;
        }
        // (between two of the three: how far from the larger to the smaller)
        let size = (w / cw as f32).max(0.01);
        let deep = (FOCUS * soft - lnf(size) * core::f32::consts::LOG2_E - SHARPER).clamp(0.0, 2.0);
        let first = (deep as usize).min(1);
        let part = ((deep - first as f32) * 256.0) as u32;
        let mut levels = [(0usize, 0usize, 0usize); 3];
        let (mut at, mut lw, mut lh) = (c.at as usize, cw, ch);
        for l in &mut levels {
            *l = (at, lw, lh);
            at += (lw + 2) * (lh + 2);
            (lw, lh) = (half(lw), half(lh));
        }
        // (a pixel of the smaller one reaches this far beyond the box)
        let more = size * if first == 0 && part == 0 { 1.0 } else { (2 << first) as f32 } + 0.5;
        let (y0, y1) = ((y - more).max(clip.y0 as f32) as u32, ((y + h + more).max(0.0) as u32 + 1).min(clip.y1));
        let (x0, x1) = ((x - more).max(clip.x0 as f32) as u32, ((x + w + more).max(0.0) as u32 + 1).min(clip.x1));
        let step = 65536.0 / size;
        // where a pixel is in the one `l` smaller, in 65536ths, its clear border counted
        let place = |v: f32, from: f32, l: usize| (((v + 0.5 - from) * step / (1 << l) as f32) + 32768.0) as i32;
        let pair = [first, first + 1].map(|l| (levels[l], place(x0 as f32, x, l), (step / (1 << l) as f32) as i32));
        let mut lines = [[0u16; WIDEST]; 2];
        for row in y0..y1 {
            // a row of each of the two sizes, between the two of it that this one is between; where that is clear there is nothing
            let mut any = 0;
            for (k, line) in lines.iter_mut().enumerate() {
                let ((at, w, h), ..) = pair[k];
                if k == 0 && part >= 256 || k == 1 && part == 0 {
                    continue;
                }
                let v = place(row as f32, y, first + k);
                let (j, fv) = ((v >> 16) as usize, (v as u32 >> 8) & 255);
                let line = &mut line[..(w + 2).min(WIDEST)];
                let of = |j: usize| self.cuts.px.get(at + j * (w + 2)..at + (j + 1) * (w + 2)).filter(|_| v >= 0 && j < h + 2);
                match (of(j), of(j + 1)) {
                    (Some(a), Some(b)) => line.iter_mut().zip(a.iter().zip(b)).for_each(|(to, (a, b))| {
                        let c = *a as u32 * (256 - fv) + *b as u32 * fv;
                        any |= c;
                        *to = c as u16;
                    }),
                    _ => line.fill(0),
                }
            }
            if any == 0 {
                continue;
            }
            let Some((_, to)) = p.span(row, x0, x1) else { continue };
            let one = |k: usize, u: i32| {
                let (i, fu) = ((u >> 16) as usize, (u as u32 >> 8) & 255);
                match lines[k].get(i..i + 2) {
                    Some([a, b]) if u >= 0 && i <= pair[k].0.1 => (*a as u32 * (256 - fu) + *b as u32 * fu) >> 8,
                    _ => 0,
                }
            };
            let (mut u, mut v) = (pair[0].1, pair[1].1);
            for px in to {
                // (of 65280)
                let a = match part {
                    0 => one(0, u),
                    256.. => one(1, v),
                    _ => (one(0, u) * (256 - part) + one(1, v) * part) >> 8,
                };
                if a > 127 {
                    grey(px, ink, (a + (a >> 7)) * share >> 16);
                }
                u += pair[0].2;
                v += pair[1].2;
            }
        }
    }
}

/// A key in the box it has now, `soft` out of focus (device px).
fn key<B: Hardware>(p: &mut Pen<B>, [x, y, w, h]: [f32; 4], r: f32, tone: u32, soft: f32) {
    // (between these the corners' middles are)
    let (left, right, top, foot) = (x + r, x + w - r, y + r, y + h - r);
    let edge = 1.0 + 2.0 * soft;
    // (all of it is covered as far as this from a corner's middle, and nothing from there on)
    let (whole, none) = (r - edge / 2.0, r + edge / 2.0);
    let (y0, y1) = ((y - soft - 1.0).max(0.0) as u32, (y + h + soft + 2.0) as u32);
    for row in y0.max(p.clip.y0)..y1.min(p.clip.y1) {
        let at = row as f32 + 0.5;
        let dy = if at < top { top - at } else if at > foot { at - foot } else { 0.0 };
        if dy >= none {
            continue;
        }
        let far = |r: f32| if r > dy { sqrtf(r * r - dy * dy) } else { -1.0 };
        let (inner, outer) = (far(whole), far(none));
        let cover = |dx: f32| (0.5 - (if dy == 0.0 { dx } else { sqrtf(dx * dx + dy * dy) } - r) / edge).clamp(0.0, 1.0);
        // the part that is whole; and where that is none, between the two middles as much as this row is
        let (a, b) = if inner >= 0.0 { (left - inner, right + inner) } else { (left, right) };
        let (a, b) = ((a + 0.999).max(0.0) as u32, b.max(0.0) as u32);
        if b > a {
            let mut whole = BLACK;
            grey(&mut whole, tone, if inner >= 0.0 { 256 } else { (cover(0.0) * 256.0) as u32 });
            p.rect(a, row, b - a, 1, whole);
        }
        let b = b.max(a);
        for px in ((left - outer - 0.5).max(0.0) as u32..a).chain(b..(right + outer + 1.5) as u32) {
            let at = px as f32 + 0.5;
            let share = cover(if at < left { left - at } else if at > right { at - right } else { 0.0 });
            if share > 0.0 {
                if let Some(px) = p.px(px as i32, row as i32) {
                    grey(px, tone, (share * 256.0) as u32);
                }
            }
        }
    }
}

/// Display's own (it is one thread; a test has one for each of its).
#[cfg(not(test))]
pub fn things() -> &'static mut Things {
    static mut THINGS: Things = Things::new();
    unsafe { &mut *core::ptr::addr_of_mut!(THINGS) }
}
#[cfg(test)]
pub fn things() -> &'static mut Things {
    std::thread_local!(static THINGS: *mut Things = Box::into_raw(Box::new(Things::new())));
    unsafe { &mut *THINGS.with(|t| *t) }
}

/// A letter, its ink's top left corner at (x, y) as it is kept; `small`: so much smaller, about a place.
pub fn letter(t: &mut Things, of: usize, (w, h): (i32, i32), (x, y): (i32, i32), ink: u32, small: Option<(f32, (f32, f32))>) {
    let (x, y) = (x as f32, y as f32);
    let at = match small {
        Some((k, (mx, my))) => [mx + (x - mx) * k, my + (y - my) * k, w as f32 * k, h as f32 * k],
        None => [x, y, w as f32, h as f32],
    };
    t.cut(of, (w, h), at, ink, |each| prompt_type::runs(of, w * h, each));
}

#[cfg(test)]
#[path = "tests/things.rs"]
mod tests;
