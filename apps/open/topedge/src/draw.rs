//! What stands in the liquid, drawn (companion/mac/taste/os-store, version 8: `parts.css`, 140 to 158).
//!
//! One measure for everything: a row is 44 high and stands 8 under the camera; what is round stands as far from the side as
//! from the foot (a key of 38: 14, a sign of 42: 12), so the corner round it is its own and that gap. Words begin 24 in.
//! A card, and all that is pulled down, is drawn once at rest into a picture of its own; the liquid then only shows as
//! much of it as it covers (`compose`).
use crate::{
    liquid::Rows,
    signs,
};
use violet::{
    canvas::mix_w,
    faceplate::{self as fp, dark, marks, ring, touch::Pressed, Style, Typography, SCALE},
    Canvas, Color, Rect,
};

pub const T17: Style = Style { mono: false, size: 17.0, line: 22.0, weight: 400, tracking_em: -0.012, uppercase: false };
pub const T15: Style = Style { size: 15.0, line: 20.0, tracking_em: -0.008, ..T17 };
pub const T14: Style = Style { size: 14.0, line: 20.0, tracking_em: -0.006, ..T17 };
pub const T13: Style = Style { size: 13.0, line: 16.0, ..T14 };
pub const THIN26: Style = Style { size: 26.0, line: 30.0, weight: 300, tracking_em: -0.02, ..T17 };
pub const THIN34: Style = Style { size: 34.0, line: 38.0, weight: 300, tracking_em: -0.025, ..T17 };

pub const WHITE: Color = 0xFFFF_FFFF;
pub const BLACK: Color = 0xFF00_0000;
/// The purple of an app's live session shown on the Agent's screen (docs/app-sessions.md §5: Violet's own screen stays black,
/// the colour says who is listening). The session's tile wears it round the app's sign then (`sign`, "live:NAME").
pub const SESSION_PURPLE: Color = 0xFF7B3FE4;

/// The greys on the black: the one scale of dark (violet::faceplate::dark), on a light page and on a dark one. (25 December, the owner:
/// "I want that liquid agent thing to be darkest black, not some grey".)
#[derive(Clone, Copy)]
pub struct Tones {
    pub soft: Color,
    pub key: Color,
    pub key_down: Color,
    pub empty: Color,
    pub tile: Color,
    pub face: Color,
}
pub const TONES: Tones = Tones { soft: dark::SECOND, key: dark::KEY, key_down: dark::DOWN, empty: dark::KEY, tile: dark::BOX, face: dark::KEY };

/// What a finger can be on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    /// A card's keys, from the left.
    Key(usize),
    /// The word beside the camera, all of it: what it leads to opens once the finger lets go.
    Word,
    /// The other one of two things at once, right of the camera.
    Second,
    /// 0 the brightness, 1 the volume, 2 how warm the night light is.
    Slide(usize),
    /// Violet's ring in the belly of what is pulled down.
    Violet,
    /// The search over its keys.
    Find,
    /// The plain signs in its upper corners: what stands in it is put together another way, and the phone goes off.
    More,
    Power,
    /// A key of the page that switches it off (power.rs).
    Off(usize),
    /// While it is arranged (arrange.rs): what takes one of them out, what adds one; and on the page of all there are one of those, and the way back.
    Minus(usize),
    Add,
    Offer(usize),
    Back,
    Switch(usize),
    Tile(usize),
    TileKey(usize),
}

// ---------------------------------------------------------------- small parts

pub fn words(cv: &mut Canvas, f: &Typography, s: Style, text: &str, x: f32, top: f32, w: f32, ink: Color) {
    f.label(cv, s, &f.fit(s, text, w), x, top, ink);
}
/// Two lines in a row of 44 whose top is `y`, or one in its middle.
#[allow(clippy::too_many_arguments)]
pub fn two(cv: &mut Canvas, f: &Typography, t: &Tones, a: &str, b: &str, x: f32, y: f32, w: f32) {
    if b.is_empty() {
        return words(cv, f, T14, a, x, y + 12.0, w, WHITE);
    }
    words(cv, f, T14, a, x, y + 2.0, w, WHITE);
    words(cv, f, T14, b, x, y + 22.0, w, t.soft);
}
/// A time in large type, from its left on, is set as it is written: every figure as wide as it is, the colon in the middle of their height (kit.rs; 27 December, late, the owner: "I don't understand why the time number at the
/// top, the big one, is always in this mono font"). Nothing stands behind it, so nothing can shake as it counts.
pub use fp::kit::large;
/// Small figures all take the same room, so that what counts does not shake.
pub fn figure(cv: &mut Canvas, f: &Typography, s: Style, text: &str, x: f32, top: f32, ink: Color) {
    let wide = (b'0'..=b'9').map(|c| f.width(s, &(c as char).to_string())).fold(0.0, f32::max);
    let mut at = x;
    for c in text.chars() {
        let one = c.to_string();
        let w = f.width(s, &one);
        let room = if c.is_ascii_digit() { wide } else { w };
        f.label(cv, s, &one, at + (room - w) / 2.0, top, ink);
        at += room;
    }
}
pub fn figure_width(f: &Typography, s: Style, text: &str) -> f32 {
    let wide = (b'0'..=b'9').map(|c| f.width(s, &(c as char).to_string())).fold(0.0, f32::max);
    text.chars().map(|c| if c.is_ascii_digit() { wide } else { f.width(s, &c.to_string()) }).sum()
}

/// The signs of the phone's own things (signs.rs), a field of `side`.
#[allow(clippy::too_many_arguments)]
pub fn icon(cv: &mut Canvas, name: &str, x: f32, y: f32, side: f32, width: f32, ink: Color) {
    signs::draw(cv, if signs::known(name) { name } else { "bolt" }, x, y, side, width, ink, 1.0);
}

pub fn ring_mode(name: &str) -> ring::Mode {
    match name.strip_prefix("ring:").unwrap_or("") {
        "listen" => ring::Mode::Listen,
        "think" => ring::Mode::Think,
        "speak" => ring::Mode::Speak,
        "build" => ring::Mode::Build,
        "load" => ring::Mode::Load,
        "hand" => ring::Mode::Ask,
        _ => ring::Mode::Idle,
    }
}
/// What she makes, by the name of its sign: "made" is an app, "made:phone" the phone's own system, "made:copy" something that is only fetched. Where neither a flower nor her dots are worn all of it is her ring, which closes as far as it is.
pub fn made(name: &str) -> fp::made::What {
    match name {
        _ if !fp::made::flower() && !fp::made::dots() => fp::made::What::Copy,
        "made:phone" => fp::made::What::Phone,
        "made:copy" => fp::made::What::Copy,
        _ => fp::made::What::App,
    }
}
/// How large a sign is in a tile of what is pulled down, in a bar and over a question.
pub const IN_TILE: f32 = 34.0;
pub const IN_BAR: f32 = 38.0;
pub const IN_ASK: f32 = 48.0;
/// The sign of a message, `size` across round (cx, cy), white on the black as it is: there is no box round it (25 December, the owner: "I
/// don't like the grey box around the icon"); only a person's letter has its circle. Without one nothing. "made" is what
/// she makes: her ring, which closes as far as that is by now (`grown`).
#[allow(clippy::too_many_arguments)]
pub fn sign(cv: &mut Canvas, f: &Typography, t: &Tones, name: &str, title: &str, (cx, cy, size): (f32, f32, f32), (now, age): (f64, f64), grown: f32) {
    let of = |tile: f32| tile * size / IN_TILE;
    let face = |cv: &mut Canvas, who: &str| {
        cv.circle(cx * SCALE, cy * SCALE, (size / 2.0 + 2.0) * SCALE, t.face);
        let s = Style { size: 18.0, line: 22.0, weight: 300, tracking_em: 0.0, ..T17 };
        let one: String = who.trim().chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default();
        f.label_mid(cv, s, &one, cx - 21.0, cx + 21.0, cy - 11.0, WHITE);
    };
    match name.split_once(':').unwrap_or((name, "")) {
        ("", _) => {}
        ("made", _) => fp::made::small(cv, (cx, cy), size.min(40.0), made(name), grown, now, WHITE),
        ("ring", _) => ring::draw(cv, cx, cy, size.min(40.0), ring_mode(name), now, WHITE),
        ("face", who) => face(cv, who),
        ("icon", what) => icon(cv, what, cx - of(14.0), cy - of(14.0), of(28.0), 1.6, WHITE),
        // (the one it has everywhere, down to its letter)
        ("app", what) => fp::initial::draws_itself(cv, &fp::initial::of_app(what, title), cx - of(16.0), cy - of(16.0), of(32.0), f32::INFINITY, WHITE),
        // (an app's live session on the Agent's purple screen: its own sign, smaller, on a disc of that purple; never her ring)
        ("live", what) => {
            cv.circle(cx * SCALE, cy * SCALE, (size / 2.0 + 2.0) * SCALE, SESSION_PURPLE);
            fp::initial::draws_itself(cv, &fp::initial::of_app(what, title), cx - of(11.0), cy - of(11.0), of(22.0), f32::INFINITY, WHITE);
        }
        _ if violet::shop::parts::has_sign(name) => {
            // (it moves as every sign of the marker does: a little, at first, and then it stands still)
            let (px, x, y) = (size * SCALE, ((cx - size / 2.0) * SCALE).round(), ((cy - size / 2.0) * SCALE).round());
            let own = marks::pixels::frames(name, px);
            let frame = violet::shop::parts::boils(age, own.max(marks::pixels::frames(name, 76.0)));
            if own > 0 {
                marks::pixels::draw(cv, name, frame.min(own - 1), x, y, px, WHITE);
            } else {
                marks::pixels::draw_scaled(cv, name, frame, x, y, px, 76, WHITE);
            }
        }
        _ => ring::draw(cv, cx, cy, size.min(40.0), ring::Mode::Idle, now, WHITE),
    }
}

/// A key `h` high, its right end at `right`: how wide it is.
#[allow(clippy::too_many_arguments)]
pub fn cap(cv: &mut Canvas, f: &Typography, t: &Tones, word: &str, right: f32, y: f32, h: f32, white: bool, k: Pressed) -> f32 {
    let w = cap_width(f, word, h);
    let (rest, down, ink) = if white { (dark::WHITE, dark::WHITE_DOWN, BLACK) } else { (t.key, t.key_down, WHITE) };
    let (kx, ky, kw, kh) = k.rect(right - w, y, w, h);
    cv.round_rect(fp::bounds(kx, ky, kw, kh), kh / 2.0 * SCALE, violet::mix(rest, down, k.tone));
    f.label_mid(cv, T14, word, kx, kx + kw, fp::snap(ky + kh / 2.0 - 10.0), ink);
    w
}
/// Its word has half its height to both its ends: there its straight line begins (docs/design/os-store/v22.md, "Containers").
pub fn cap_width(f: &Typography, word: &str, h: f32) -> f32 {
    (f.width(T14, word) + h).max(56.0).round()
}
pub fn clock_of(ms: i64) -> String {
    let s = (ms.max(0) + 999) / 1000;
    let (h, m, s) = (s / 3600, s / 60 % 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}
pub fn left_of(end_ms: u64) -> i64 {
    end_ms as i64 - violet::top::now_ms() as i64
}

/// What is left of a timer, as a ring that empties.
pub fn drain(cv: &mut Canvas, t: &Tones, cx: f32, cy: f32, r: f32, width: f32, share: f32) {
    cv.ring(cx * SCALE, cy * SCALE, r * SCALE, width * SCALE, t.key_down);
    let share = share.clamp(0.0, 1.0);
    if share > 0.0 {
        let steps = (share * 60.0).ceil() as usize;
        let at = |i: usize| {
            let a = (i as f32 / steps as f32 * share) * std::f32::consts::TAU;
            ((cx + r * a.sin()) * SCALE, (cy - r * a.cos()) * SCALE)
        };
        for i in 0..steps {
            let (a, b) = (at(i), at(i + 1));
            cv.line(a.0, a.1, b.0, b.1, width * SCALE, WHITE);
        }
    }
}

// ---------------------------------------------------------------- pixels

/// A picture shown in the liquid, where it was drawn, and how much of it there is (of 256).
pub struct Layer<'a> {
    pub cv: &'a Canvas,
    pub much: u32,
    /// It is out of focus: so far (of 256) on its way from `cv` to the same picture farther out of it.
    pub soft: Option<(&'a Canvas, u32)>,
    /// It lies in black that has an edge which goes over it.
    pub rim: Option<&'a Rim>,
    /// So many of its rows are its own: under them lies what was drawn there before. (As a question closed to a word, the question and its white key came back for six pictures.)
    pub rows: i32,
    /// It goes with the black, and is well within that: no edge of it is near.
    pub carried: bool,
}
impl Layer<'_> {
    /// Every pixel of this row is as it was drawn.
    fn shows_all(&self, y: i32) -> bool {
        self.much == 256 && self.soft.is_none_or(|(_, k)| k == 0) && y >= 0 && y < self.rows.min(self.cv.h as i32) && self.rim.is_none_or(|rim| y < rim.all_free)
    }
}
/// So near the edge of black that moves (device pixels) nothing that stands in it is there yet, and all of it once it is this far in. What
/// stands there at rest is never nearer than that. (A white key was seen in the edge before there was black round it, and was cut by it.)
const SHOWS: (i32, i32) = (3, 21);
/// Along the edge of what is pulled down there is black, so thick and no thicker, and then what stands there as it is: a clean edge, no blur that runs along with it. (It got its light over ten points from the edge on, row by row as
/// that went over it, and looked out of focus there while all the rest was clear: "the edge blur is not needed ... just make it at once", the owner, 28 December.)
const CLEAN: (i32, i32) = (5, 8);
/// Whatever stands in black is as it is from so far in on (device pixels): what is farther from an edge that goes is no other picture by that.
pub const NEAR: i32 = 24;
/// Her ring is as it is, white and sharp, right from the edge on that uncovers it: only its dots do not lie in that.
const HER_SHOWS: (i32, i32) = (2, 7);
fn shows(inside: i32) -> u32 {
    shows_by(inside, SHOWS)
}
fn shows_by(inside: i32, (from, to): (i32, i32)) -> u32 {
    let k = ((inside - from) * 256 / (to - from)).clamp(0, 256) as u32;
    k * k * (768 - 2 * k) >> 16
}
/// The edge of what is pulled down, for what stands in it: at the very edge there is nothing of that, as thick as the liquid itself is, so nothing is ever cut by it. (A key's grey was seen in the edge as a
/// piece of the page: a bite out of the black.)
#[derive(Default)]
pub struct Rim {
    /// The edge at every column (1/16 of a device pixel), how much of a depth is a distance there (of 4096), and how far in the column is from what goes down beside it.
    columns: Vec<(i32, i32, i32)>,
    /// Of each eight of them: down to this row all of what stands there is free of the edge.
    free: Vec<i32>,
    /// From where to where down its sides something comes out of them (`lets`).
    open: Vec<(i32, i32)>,
    /// Down to this row all of its columns are free.
    all_free: i32,
}
impl Rim {
    /// `line`: how deep the black is at every column (points) and how much of a depth is a distance there. `sides`: how far a column is in from what goes down beside it, if anything does.
    pub fn of(&mut self, line: &[(f32, f32)], sides: Option<impl Fn(f32) -> f32>) {
        let beside = |i: usize| sides.as_ref().map_or(i32::MAX, |far| far((i as f32 + 0.5) / 2.0) as i32);
        self.columns.clear();
        self.columns.extend(line.iter().enumerate().map(|(i, &(depth, lean))| ((32.0 * depth) as i32, (4096.0 * lean) as i32, beside(i))));
        self.free.clear();
        self.open.clear();
        self.free.extend(self.columns.chunks(8).map(|eight| eight.iter().map(|&(edge, lean, beside)| if beside < CLEAN.1 { -1 } else { edge / 16 - 1 - CLEAN.1 * 4096 / lean.max(64) }).min().unwrap_or(-1)));
        self.all_free = self.free.iter().copied().min().unwrap_or(-1);
    }
    /// In these rows its sides have something under them, or take it (taken.rs): there it is seen from the first pixels on.
    pub fn lets(&mut self, rows: impl Iterator<Item = (i32, i32)>) {
        self.open.extend(rows);
    }
    /// How far in from it a pixel is (device pixels).
    fn inside(&self, x: usize, y: i32) -> i32 {
        let (edge, lean, beside) = self.columns[x];
        let beside = if self.open.iter().any(|r| (r.0..r.1).contains(&y)) { beside.saturating_mul(CLEAN.1) } else { beside };
        ((edge - 16 * y - 8) * lean >> 16).min(beside)
    }
    /// A stretch of row `y` that begins at column `a`.
    fn lay(&self, dst: &mut [Color], src: [&[Color]; 2], k: u32, much: u32, a: usize, y: i32) {
        let mut i = 0;
        while i < dst.len() {
            // (as many eights on end as are free of it, at once)
            let eight = |i: usize| (a + i) / 8;
            let next = |i: usize| ((eight(i) + 1) * 8 - a).min(dst.len());
            let mut to = i;
            while to < dst.len() && y < self.free[eight(to)] {
                to = next(to);
            }
            if to > i {
                between_two(&mut dst[i..to], [&src[0][i..to], &src[1][i..to]], k, much);
                i = to;
                continue;
            }
            to = next(i);
            for j in i..to {
                let there = shows_by(self.inside(a + j, y), CLEAN) * much >> 8;
                if there > 0 {
                    between_two(&mut dst[j..j + 1], [&src[0][j..j + 1], &src[1][j..j + 1]], k, there);
                }
            }
            i = to;
        }
    }
}
/// `much` (of 256) of what lies `k` of the way from the one picture to the other, onto what is there.
fn between_two(dst: &mut [Color], [near, far]: [&[Color]; 2], k: u32, much: u32) {
    assert!(near.len() == dst.len() && far.len() == dst.len());
    if k == 0 && much >= 256 {
        return dst.copy_from_slice(near);
    }
    let far_w = k * much >> 8;
    let (near_w, own) = (much - far_w, 256 - much);
    #[cfg(target_arch = "aarch64")]
    let done = mixed(dst, [near, far], [near_w, far_w, own]);
    #[cfg(not(target_arch = "aarch64"))]
    let done = 0;
    mix_each(&mut dst[done..], [&near[done..], &far[done..]], [near_w, far_w, own]);
}
/// Of each of the two, and of what is there, so many of 256, which are 256 together.
fn mix_each(dst: &mut [Color], [near, far]: [&[Color]; 2], [near_w, far_w, own]: [u32; 3]) {
    for ((d, &a), &b) in dst.iter_mut().zip(near).zip(far) {
        let rb = (a & 0x00ff_00ff) * near_w + (b & 0x00ff_00ff) * far_w + (*d & 0x00ff_00ff) * own;
        let g = (a & 0x0000_ff00) * near_w + (b & 0x0000_ff00) * far_w + (*d & 0x0000_ff00) * own;
        *d = BLACK | rb >> 8 & 0x00ff_00ff | g >> 8 & 0x0000_ff00;
    }
}
/// The same, four pixels at a time: how many of them are done. (All that is pulled down goes out of focus so, sixty times a second.)
#[cfg(target_arch = "aarch64")]
fn mixed(dst: &mut [Color], [near, far]: [&[Color]; 2], w: [u32; 3]) -> usize {
    use std::arch::aarch64::*;
    let fours = dst.len().min(near.len()).min(far.len()) / 4;
    let (to, near, far) = (dst.as_mut_ptr().cast::<u8>(), near.as_ptr().cast::<u8>(), far.as_ptr().cast::<u8>());
    // SAFETY: each of the three has sixteen bytes for every four pixels counted above.
    unsafe {
        let (w, all) = (w.map(|w| vdupq_n_u16(w as u16)), vreinterpretq_u8_u32(vdupq_n_u32(BLACK)));
        for at in (0..fours).map(|i| i * 16) {
            let (d, a, b) = (vld1q_u8(to.add(at)), vld1q_u8(near.add(at)), vld1q_u8(far.add(at)));
            let low = vmlaq_u16(vmlaq_u16(vmulq_u16(vmovl_u8(vget_low_u8(a)), w[0]), vmovl_u8(vget_low_u8(b)), w[1]), vmovl_u8(vget_low_u8(d)), w[2]);
            let high = vmlaq_u16(vmlaq_u16(vmulq_u16(vmovl_high_u8(a), w[0]), vmovl_high_u8(b), w[1]), vmovl_high_u8(d), w[2]);
            vst1q_u8(to.add(at), vorrq_u8(vshrn_high_n_u16::<8>(vshrn_n_u16::<8>(low), high), all));
        }
    }
    fours * 4
}
/// `a` as far on its way to `b` as `k` of 256.
#[inline(always)]
fn between(a: Color, b: Color, k: u32) -> Color {
    let (rb, g) = (a & 0x00ff_00ff, a & 0x0000_ff00);
    let rb = rb.wrapping_add((b & 0x00ff_00ff).wrapping_sub(rb).wrapping_mul(k) >> 8) & 0x00ff_00ff;
    let g = g.wrapping_add((b & 0x0000_ff00).wrapping_sub(g).wrapping_mul(k) >> 8) & 0x0000_ff00;
    BLACK | rb | g
}

/// `lay` for a stretch that begins at column `a` of black from `from` to `to`.
fn lay_within(dst: &mut [Color], [near, far]: [&[Color]; 2], k: u32, much: u32, a: i32, (from, to): (i32, i32)) {
    let n = dst.len() as i32;
    let (l, r) = ((from + SHOWS.1 - a).clamp(0, n), (to - SHOWS.1 - a).clamp(0, n));
    let one = |i: i32, dst: &mut [Color]| {
        let there = shows((a + i - from).min(to - 1 - a - i)) * much >> 8;
        let i = i as usize..i as usize + 1;
        lay(&mut dst[i.clone()], [&near[i.clone()], &far[i]], k, there);
    };
    for i in (0..l.min(n)).chain(r.max(l)..n) {
        one(i, dst);
    }
    if l < r {
        let i = l as usize..r as usize;
        lay(&mut dst[i.clone()], [&near[i.clone()], &far[i]], k, much);
    }
}

/// So much (of 256) of a picture, which is `k` of the way to the one out of focus.
fn lay(dst: &mut [Color], [near, far]: [&[Color]; 2], k: u32, much: u32) {
    if k > 0 {
        return between_two(dst, [near, far], k, much);
    }
    if much >= 256 {
        return dst.copy_from_slice(near);
    }
    for (d, &s) in dst.iter_mut().zip(near) {
        *d = between(*d, s, much);
    }
}

/// A picture of its own, drawn once where nothing was (its pixels are 0 there), its left top at `at` (device pixels, between two of them, too) and `much` of it (of 256): what is on its way goes there without a step, and where it
/// rests it is what was drawn. (`carried::Picture` for one that is drawn on black: a tile is as wide as the glass, and four of them move at once.)
pub fn carry(cv: &mut Canvas, own: &Canvas, at: [f32; 2], much: u32) {
    carry_part(cv, own, own.bounds(), at, much);
}
/// The same with a part of a picture.
pub fn carry_part(cv: &mut Canvas, own: &Canvas, part: Rect, at: [f32; 2], much: u32) {
    let whole = at.map(|v| (v * 256.0).round() as i32);
    let ([x, y], [fx, fy]) = (whole.map(|v| v.div_euclid(256)), whole.map(|v| v.rem_euclid(256) as u32));
    let on = Rect::new(x, y, x + part.width() + i32::from(fx > 0), y + part.height() + i32::from(fy > 0)).intersect(cv.clip()).intersect(cv.bounds());
    if on.is_empty() || much == 0 {
        return;
    }
    // (four colours in two sums: what there is of each, and how much that is)
    let mix = |a: Color, b: Color, k: u32| {
        let two = |a: u32, b: u32| (a * (256 - k) + b * k + 0x0080_0080) >> 8 & 0x00ff_00ff;
        two(a >> 8 & 0x00ff_00ff, b >> 8 & 0x00ff_00ff) << 8 | two(a & 0x00ff_00ff, b & 0x00ff_00ff)
    };
    let wide = part.width() as usize;
    let none = vec![0; wide];
    let mut line = vec![0; wide];
    for py in on.y0..on.y1 {
        let row = |n: i32| if (0..part.height()).contains(&n) { &own.px[(part.y0 + n) as usize * own.w + part.x0 as usize..][..wide] } else { &none[..] };
        // (it goes down by a part of a pixel: so much of the row over it is in each)
        let (upper, lower) = (row(py - y - 1), row(py - y));
        if fy == 0 {
            line.copy_from_slice(lower);
        } else {
            line.iter_mut().zip(upper).zip(lower).for_each(|((d, a), b)| *d = mix(*b, *a, fy));
        }
        let to = &mut cv.px[py as usize * cv.w..][on.x0 as usize..on.x1 as usize];
        for (i, d) in to.iter_mut().enumerate() {
            let n = (on.x0 - x) as usize + i;
            let own = |n: usize| line.get(n).copied().unwrap_or(0);
            let c = if fx == 0 { own(n) } else { mix(own(n), if n > 0 { own(n - 1) } else { 0 }, fx) };
            let c = if much < 256 { mix(0, c, much) } else { c };
            *d = match c >> 24 {
                0 => *d,
                255 => c,
                a => BLACK | (c & 0x00ff_ffff) + (mix(0, *d, 256 - a - (a >> 7)) & 0x00ff_ffff),
            };
        }
    }
}

/// The rows of `r` as they go to the phone: what the liquid covers, black, with what stands in it; its rim as much as it covers;
/// nothing else. Premultiplied. `low`: the black moves, and reaches down to here.
pub fn compose(rows: &Rows, layers: &[Layer], low: Option<i32>, out: &mut [Color], r: Rect) {
    for y in r.y0..r.y1 {
        let at = y as usize * 720;
        let row = &mut out[at..at + 720];
        // (nothing where there is no black: beside it and between two pieces of it, and no pixel is written twice for that)
        let mut to = r.x0;
        let all = rows.line(y as usize);
        let mut piece = (0, 0);
        for (i, run) in all.iter().enumerate() {
            if low.is_some() && (i == 0 || all[i - 1].x1 != run.x0) {
                // (as far as this piece of black goes)
                let end = all[i..].windows(2).take_while(|w| w[0].x1 == w[1].x0).last().map_or(run.x1, |w| w[1].x1);
                piece = (run.x0, end);
            }
            let (a, b) = (run.x0.max(r.x0), run.x1.min(r.x1));
            if a >= b {
                continue;
            }
            row[to.min(a) as usize..a as usize].fill(0);
            to = b;
            let (a, b) = (a as usize, b as usize);
            // (all of the uppermost picture is there: it is copied, and nothing under it is seen)
            if let Some(l) = layers.last().filter(|l| low.is_none() && l.shows_all(y)) {
                row[a..b].copy_from_slice(&l.cv.px[at + a..at + b]);
            } else {
                row[a..b].fill(BLACK);
            }
            for l in layers.iter().filter(|_| !(low.is_none() && layers.last().is_some_and(|l| l.shows_all(y)))) {
                if y < 0 || y >= l.rows.min(l.cv.h as i32) {
                    continue;
                }
                let much = l.much;
                if much > 0 {
                    let (dst, src) = (&mut row[a..b], &l.cv.px[at + a..at + b]);
                    let (far, k) = l.soft.filter(|(cv, _)| y < cv.h as i32).map_or((src, 0), |(cv, k)| (&cv.px[at + a..at + b], k));
                    match (l.rim, low) {
                        (Some(rim), _) => rim.lay(dst, [src, far], k, much, a, y),
                        (None, Some(low)) if !l.carried => lay_within(dst, [src, far], k, much * shows(low - y) >> 8, a as i32, piece),
                        _ => lay(dst, [src, far], k, much),
                    }
                }
            }
            if rows.partly(run) {
                for x in a..b {
                    let c = u32::from(rows.cover(run, x as i32));
                    let p = row[x];
                    let rb = ((p & 0x00ff_00ff) * c + 0x0080_0080 >> 8) & 0x00ff_00ff;
                    let g = ((p & 0x0000_ff00) * c + 0x8000 >> 8) & 0x0000_ff00;
                    row[x] = c << 24 | rb | g;
                }
            }
        }
        row[to as usize..r.x1 as usize].fill(0);
    }
}

/// One picture becomes another where it stands, `new` out of `old`, both on their way in and out of focus and so much of each there (of 256): into `new`. Within `same` there is nothing another: that is as `clear` is, all the time.
pub fn turn(new: &mut Canvas, old: &Canvas, clear: &Canvas, [comes, goes]: [u32; 2], same: &[Rect], rows: usize) {
    for y in 0..rows.min(new.h) {
        let row = y * 720..(y + 1) * 720;
        for (d, o) in new.px[row.clone()].iter_mut().zip(&old.px[row]) {
            *d = mix_w(mix_w(BLACK, *o, goes), *d, comes);
        }
    }
    for r in same {
        for y in r.y0 as usize..(r.y1 as usize).min(rows).min(new.h) {
            let row = y * 720 + r.x0 as usize..y * 720 + r.x1 as usize;
            new.px[row.clone()].copy_from_slice(&clear.px[row]);
        }
    }
}

/// What is lit in `src` onto the black, its middle at (x, y) and as far as `half` round it (all in device pixels). `rim`: the edge that goes over it, and uncovers it.
pub fn lights(src: &Canvas, [x, y, half]: [i32; 3], rim: Option<&Rim>, out: &mut [Color], r: Rect) {
    let m = src.w as i32 / 2;
    let on = Rect::new(x - half, y - half, x + half, y + half).intersect(r).intersect(Rect::new(0, 0, 720, (out.len() / 720) as i32));
    for py in on.y0..on.y1 {
        let from = ((py - y + m) * src.w as i32 + (on.x0 - x + m)) as usize;
        let to = (py * 720 + on.x0) as usize;
        let n = on.width().max(0) as usize;
        for (px, (d, &s)) in out[to..to + n].iter_mut().zip(&src.px[from..from + n]).enumerate() {
            // (only where the black is whole)
            if s != BLACK && *d >> 24 == 255 {
                *d = rim.map_or(s, |rim| between(*d, s, shows_by(rim.inside(on.x0 as usize + px, py), HER_SHOWS)));
            }
        }
    }
}

/// How far each pixel runs at half its size, of a picture that is `radius` (device pixels) out of focus. (It is so in whole steps.)
pub fn runs(radius: f32) -> usize {
    ((radius / 2.0).round() as usize).clamp(1, 16)
}

/// Room for `soften`, kept: new memory is dear in the middle of a movement (every page of it is asked for).
pub struct Half([Vec<u32>; 2]);
impl Half {
    pub fn new(rows: usize) -> Self {
        Half([vec![1; 360 * rows / 2], vec![1; 360 * rows / 2]])
    }
}

/// The upper `rows` rows of `src` out of focus, for what is just coming or going: at half its size, two runs of a box.
pub fn soften(src: &Canvas, out: &mut Canvas, half: &mut Half, rows: usize, radius: f32) {
    soften_some(src, out, half, rows, 0..rows, radius);
}
/// Only `some` of those rows (from an even one on), the same as if all of them were made at once: a piece of a large picture.
pub fn soften_some(src: &Canvas, out: &mut Canvas, half: &mut Half, rows: usize, some: std::ops::Range<usize>, radius: f32) {
    let r = runs(radius);
    let all = rows.min(src.h).min(out.h) / 2;
    let some = some.start / 2..(some.end / 2).min(all);
    if some.is_empty() {
        return;
    }
    // (what is beside them runs into them, twice as far as the box is wide to a side, and a row for what lies between two)
    let near = 2 * r + 1;
    let top = some.start.saturating_sub(near);
    let h = (some.end + near).min(all) - top;
    let [a, b] = &mut half.0;
    let (a, b) = (&mut a[..HALF * h], &mut b[..HALF * h]);
    for (y, row) in a.chunks_exact_mut(HALF).enumerate() {
        let (upper, lower) = src.px[2 * (top + y) * 720..][..1440].split_at(720);
        for ((d, p), q) in row.iter_mut().zip(upper.chunks_exact(2)).zip(lower.chunks_exact(2)) {
            let rb = (p[0] & RB) + (p[1] & RB) + (q[0] & RB) + (q[1] & RB);
            let g = (p[0] & G) + (p[1] & G) + (q[0] & G) + (q[1] & G);
            *d = rb >> 2 & RB | g >> 2 & G;
        }
    }
    let boxed = Means::new(r);
    for _ in 0..2 {
        for (row, to) in a.chunks_exact(HALF).zip(b.chunks_exact_mut(HALF)) {
            boxed.along(row, to);
        }
        boxed.down(b, a, h);
    }
    // back to its size, each pixel between its four neighbours (two beside each other lie between the same four, and so do two under each other)
    let mut line = [0u32; 720];
    for y in 2 * some.start..2 * some.end {
        if y % 2 == 1 || y == 2 * some.start {
            let (y0, y1) = ((y.max(1) - 1) / 2 - top, y.div_ceil(2).min(all - 1) - top);
            let (upper, lower) = (&a[y0 * HALF..][..HALF], &a[y1 * HALF..][..HALF]);
            let four = |x0: usize, x1: usize| {
                let (p, q, s, t) = (upper[x0], upper[x1], lower[x0], lower[x1]);
                let rb = (p & RB) + (q & RB) + (s & RB) + (t & RB);
                let g = (p & G) + (q & G) + (s & G) + (t & G);
                BLACK | rb >> 2 & RB | g >> 2 & G
            };
            (line[0], line[719]) = (four(0, 0), four(HALF - 1, HALF - 1));
            for (x, two) in line[1..719].chunks_exact_mut(2).enumerate() {
                two.fill(four(x, x + 1));
            }
        }
        out.px[y * 720..][..720].copy_from_slice(&line);
    }
}
/// Half the glass's width; and a pixel's red and blue, and its green, that are added up beside each other.
const HALF: usize = 360;
const RB: u32 = 0x00ff_00ff;
const G: u32 = 0x0000_ff00;
/// The mean of a pixel and its `r` neighbours to both sides. All sums are carried along, red and blue in one number (33 of them stay under 16 bits), and down a picture row by row: column by column it asked another part of the memory
/// for every pixel, and was half of what a word needed that came out of the camera.
struct Means {
    r: usize,
    /// A division by their number, exact for sums so small.
    by: u32,
}
impl Means {
    fn new(r: usize) -> Self {
        Means { r, by: (1 << 20) / (2 * r + 1) as u32 + 1 }
    }
    #[inline(always)]
    fn of(&self, rb: u32, g: u32) -> u32 {
        let mean = |s: u32| s * self.by >> 20;
        mean(rb >> 16) << 16 | mean(g) << 8 | mean(rb & 0xffff)
    }
    fn along(&self, row: &[u32], to: &mut [u32]) {
        let (r, last) = (self.r, row.len() - 1);
        let (mut rb, mut g) = ((r as u32 + 1) * (row[0] & RB), (r as u32 + 1) * (row[0] >> 8 & 255));
        for i in 1..=r {
            let p = row[i.min(last)];
            (rb, g) = (rb + (p & RB), g + (p >> 8 & 255));
        }
        for (i, d) in to.iter_mut().enumerate() {
            *d = self.of(rb, g);
            let (add, sub) = (row[(i + r + 1).min(last)], row[i.saturating_sub(r)]);
            rb = rb + (add & RB) - (sub & RB);
            g = g + (add >> 8 & 255) - (sub >> 8 & 255);
        }
    }
    fn down(&self, from: &[u32], to: &mut [u32], h: usize) {
        let row = |y: usize| &from[y * HALF..][..HALF];
        let (mut rb, mut g) = ([0u32; HALF], [0u32; HALF]);
        let mut add = |y: usize, times: u32| {
            for ((rb, g), p) in rb.iter_mut().zip(&mut g).zip(row(y)) {
                *rb += times * (p & RB);
                *g += times * (p >> 8 & 255);
            }
        };
        add(0, self.r as u32 + 1);
        (1..=self.r).for_each(|y| add(y.min(h - 1), 1));
        for (y, to) in to.chunks_exact_mut(HALF).enumerate() {
            let (comes, goes) = (row((y + self.r + 1).min(h - 1)), row(y.saturating_sub(self.r)));
            for ((((d, rb), g), p), q) in to.iter_mut().zip(&mut rb).zip(&mut g).zip(comes).zip(goes) {
                *d = self.of(*rb, *g);
                *rb = *rb + (p & RB) - (q & RB);
                *g = *g + (p >> 8 & 255) - (q >> 8 & 255);
            }
        }
    }
}

#[cfg(test)]
mod tests;
