//! A card that comes out of a key and goes back into it: one body, as the iPhone's menus are one (docs/design/os-store/v28.md, "A menu out of its key").
//!
//! The key stays where it is. A drop leaves it, as round and as large as the key, joined to it by a neck until that gives; on its way it gets as large as the card, and takes the card's corners. It goes back the same way: small, a neck,
//! and it is in the key again. One spring moves all of that (place, size and corner), so nothing of it has a way of its own, and it can be turned round at any moment.
//!
//! What is written on the card lies on the body and goes with it: about the same centre, as much smaller as the body is, out of focus and pale at first. No edge uncovers it, and it never goes sideways by itself. It is drawn once, at its full
//! size, and that picture is carried; where the card rests it is drawn itself, so nothing is left that could jump.
//!
//! ```ignore
//! let mut card = Pour::new(Shape::round([304., 746., 34., 34.], GREY), Shape { at: [124., 500., 226., 232.], corner: 34.0, tone: GREY }); // shut
//! card.opens();                                   // or `closes`: whenever, from wherever it is
//! if card.step(dt) { /* another picture */ }      // seconds since the last one; every loop has to come back for that as long as `moving`
//! // the page (as much darker as `far` says), then this, then the sign of the key, at its place and `key_size` times as large
//! card.draw(cv, [0, 0], what, |cv, dx, dy| { /* what is written on the card, at its place on the glass and (dx, dy) device pixels from there */ });
//! if card.gone() { /* forget it */ }
//! ```
//!
//! Where the card takes its key's own place (`itself`), it is the key that becomes the card, and none stays behind: the sides the two have in common stand still, and the key's sign goes with the body (`sign`).
//!
//! `what` says which writing it is: a number that is another one whenever `write` would draw something else (the row under a finger, the page's appearance). While the card moves `write` is asked only then.
use super::branch::{smooth, Cover, Liquid, Part, CELL};
use super::spring::{spring, Motion};
use super::tokens::Spring;
use super::SCALE;
use crate::canvas::{blend_slice_w, fill_u32, mix_slices, mix_toward, mix_w};
use crate::{corner::stretch, Canvas, Color, Rect};
use std::{cell::RefCell, sync::atomic::{AtomicU64, Ordering}};

/// It is there but for 2 % after 13 pictures, a little too large once, and rests after 23 but for a hair (the iPhone: 16 and 27). It goes back in 13, as evenly as that one.
pub const OPENS: Spring = spring(0.36, 0.66);
pub const CLOSES: Spring = spring(0.32, 1.0);
/// What is written leaves sooner than it came: so fast it turns from the one into the other, when the card is turned round.
const TURNS: Spring = spring(0.21, 1.0);
/// It goes for a place so far behind its key, and is there while it still has speed: a spring creeps at its end, and a drop does not.
const BEHIND: f32 = 0.07;
/// The key swings once as the drop runs into it: so fast at first, and like this. That is 4 % of its size.
const KICK: f32 = 1.35;
const SWINGS: Spring = spring(0.26, 0.62);
/// So much of its way it is behind with its size: a drop leaves first, and gets large then.
const LATER: f32 = 1.35;
/// How softly the drop and its key run into each other (points), and by when no more.
const NECK: f32 = 58.0;
const PARTS: (f32, f32) = (0.16, 0.60);
/// The neck is no softer than so many times what the key looks out of the drop.
const OUT: f32 = 1.15;
/// It is a round drop until here, and has the card's corners from there on (of its way).
const ROUND: (f32, f32) = (0.16, 0.70);
/// Where the key itself becomes the card its sign goes in this part of the way, and comes back in that: there is something on the body in every picture.
const SIGNED: [(f32, f32); 2] = [(0.02, 0.36), (0.06, 0.58)];
/// Its tone turns from the key's into the card's between here and there (of its way).
const TURNS_INTO: (f32, f32) = (0.10, 0.62);
/// In a round body what is written is so much smaller than in the card.
const INSIDE: f32 = 0.15;
/// The curve of the phone's own corners.
const CURVE: f32 = 2.64;

/// Something round on the glass: left, top, width, height and its corner (points), and its tone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub at: [f32; 4],
    pub corner: f32,
    pub tone: Color,
}
impl Shape {
    /// As round as it can be.
    pub fn round(at: [f32; 4], tone: Color) -> Shape {
        Shape { at, corner: at[2].min(at[3]) / 2.0, tone }
    }
    /// How early its bend may begin: as the phone's own corners do where there is room for that, and as round as a key where there is none.
    fn bend(&self) -> f32 {
        let room = self.at[2].min(self.at[3]) / 2.0 / self.corner.max(0.01);
        if room >= stretch(CURVE) {
            return CURVE;
        }
        let (mut a, mut b) = (2.0, CURVE);
        for _ in 0..12 {
            let n = (a + b) / 2.0;
            if stretch(n) <= room { a = n } else { b = n }
        }
        a
    }
    fn middle(&self) -> [f32; 2] {
        [self.at[0] + self.at[2] / 2.0, self.at[1] + self.at[3] / 2.0]
    }
    /// How far a place is outside it (points).
    pub fn away(&self, x: f32, y: f32) -> f32 {
        let ([mx, my], r) = (self.middle(), self.corner);
        let (a, b) = ((x - mx).abs() - self.at[2] / 2.0 + r, (y - my).abs() - self.at[3] / 2.0 + r);
        a.max(0.0).hypot(b.max(0.0)) + a.max(b).min(0.0) - r
    }
    /// How much of what lies at a place (left, top, width, height) is under it: 0 to 1.
    pub fn covers(&self, [x, y, w, h]: [f32; 4]) -> f32 {
        const N: usize = 8;
        let at = |i: usize| (i as f32 + 0.5) / N as f32;
        (0..N * N).filter(|n| self.away(x + w * at(n % N), y + h * at(n / N)) < 0.0).count() as f32 / (N * N) as f32
    }
    /// It, on the curve `n`.
    fn part(&self, n: f32, size: f32) -> Part {
        let ([x, y], [w, h]) = (self.middle(), [self.at[2] * size, self.at[3] * size]);
        Part::pill_bent(x, y, w, h, self.corner * size * stretch(n), n)
    }
}

#[derive(Clone, Debug)]
pub struct Pour {
    pub key: Shape,
    pub card: Shape,
    /// How far it is on its way, 0 to 1.
    way: Motion,
    /// 0: what is written comes, 1: it leaves.
    leaves: Motion,
    swing: Motion,
    /// The key itself becomes the card.
    itself: bool,
    id: u64,
}
impl Pour {
    /// Shut: nothing of it is seen.
    pub fn new(key: Shape, card: Shape) -> Pour {
        static ALL: AtomicU64 = AtomicU64::new(1);
        Pour { key, card, way: Motion::at(0.0), leaves: Motion::at(0.0), swing: Motion::at(0.0), itself: false, id: ALL.fetch_add(1, Ordering::Relaxed) }
    }
    /// The card takes its key's own place: it is the key that becomes it, and none stays behind.
    pub fn itself(self) -> Pour {
        Pour { itself: true, ..self }
    }
    /// The same with its key and its card somewhere else, or of another size, by now.
    pub fn placed(&self, key: Shape, card: Shape) -> Pour {
        Pour { key, card, ..self.clone() }
    }
    /// It is so far on its way, and comes.
    pub fn put(&mut self, way: f32) {
        self.way.set(way);
        self.way.target = 1.0;
        self.leaves.set(0.0);
        self.swing.set(0.0);
    }
    /// The same in other tones: the page it stands on may be another one by now.
    pub fn toned(&self, key: Color, card: Color) -> Pour {
        let mut it = self.clone();
        (it.key.tone, it.card.tone) = (key, card);
        it
    }
    pub fn opens(&mut self) {
        self.goes_to(1.0);
    }
    pub fn closes(&mut self) {
        self.goes_to(0.0);
    }
    fn goes_to(&mut self, to: f32) {
        if self.gone() {
            // (out of its key it comes in the same way every time)
            self.leaves.set(0.0);
        }
        self.leaves.target = 1.0 - to;
        self.way.target = if to > 0.0 || self.way.value <= 0.0 { to } else { -BEHIND };
        if super::look().is("reduce", "on") {
            self.at_once();
        }
    }
    /// It is where it goes to.
    pub fn at_once(&mut self) {
        self.way.set(self.way.target.max(0.0));
        self.leaves.set(self.leaves.target);
        self.swing.set(0.0);
    }
    /// So many seconds on. True: that is another picture.
    pub fn step(&mut self, dt: f32) -> bool {
        let moves = self.moving();
        self.way.step(dt, if self.goes() { &CLOSES } else { &OPENS }, 0.0008);
        self.leaves.step(dt, &TURNS, 0.004);
        if self.way.target < 0.0 && self.way.value <= 0.0 {
            self.way.set(0.0);
            self.swing.velocity = KICK;
        }
        if self.swing.value != 0.0 || self.swing.velocity != 0.0 {
            self.swing.step_loose(dt, &SWINGS, 0.0015);
        }
        moves
    }
    pub fn moving(&self) -> bool {
        self.way.value != self.way.target || self.leaves.value != self.leaves.target || self.swing.value != 0.0 || self.swing.velocity != 0.0
    }
    /// It is on its way back.
    pub fn goes(&self) -> bool {
        self.way.target < 0.5
    }
    /// It is in its key again, and that is still.
    pub fn gone(&self) -> bool {
        self.goes() && !self.moving()
    }
    /// How far it is open: for the page behind it, which gets darker by that.
    pub fn far(&self) -> f32 {
        self.way.value.clamp(0.0, 1.0)
    }
    /// How large the key is now, and the sign on it.
    pub fn key_size(&self) -> f32 {
        1.0 + self.swing.value
    }
    /// The body now.
    pub fn body(&self) -> Shape {
        let (k, s) = (self.way.value, self.way.value.max(0.0).powf(if self.itself { 1.0 } else { LATER }));
        let ([kx, ky], [cx, cy]) = (self.key.middle(), self.card.middle());
        let to = |a: f32, b: f32, k: f32| a + (b - a) * k;
        // (each side grows by the same share of itself: a tall card is no long finger half way)
        let ([kw, kh], [cw, ch]) = ([self.key.at[2], self.key.at[3]], [self.card.at[2], self.card.at[3]]);
        let long = |w: f32, a: f32, b: f32, c: f32, d: f32| if (b / a).ln().abs() < 0.05 { to(c, d, s) } else { c * (d / c).powf((w / a).ln() / (b / a).ln()) };
        let (w, h) = if cw / kw >= ch / kh { let h = to(kh, ch, s); (long(h, kh, ch, kw, cw), h) } else { let w = to(kw, cw, s); (w, long(w, kw, cw, kh, ch)) };
        // (what has a side in common with its card keeps that where it is: its middle goes as far as it grows)
        let as_far = |now: f32, a: f32, b: f32| if self.itself && (b - a).abs() > 0.5 { (now - a) / (b - a) } else { k };
        let (x, y) = (to(kx, cx, as_far(w, kw, cw)), to(ky, cy, as_far(h, kh, ch)));
        let corner = to(w.min(h) / 2.0, self.card.corner, smooth(ROUND.0, ROUND.1, k));
        let tone = crate::mix(self.key.tone, self.card.tone, smooth(TURNS_INTO.0, TURNS_INTO.1, k)) | 0xFF00_0000;
        Shape { at: [x - w / 2.0, y - h / 2.0, w, h], corner, tone }
    }
    /// How large what is written is: as the body; and less by as much as that is rounder than the card, so that no letter is cut by it.
    pub fn size(&self) -> f32 {
        let (now, all) = (self.body(), self.card);
        let round = |s: &Shape| 2.0 * s.corner / s.at[2].min(s.at[3]);
        let rounder = ((round(&now) - round(&all)) / (1.0 - round(&all)).max(0.05)).clamp(0.0, 1.0);
        (now.at[2] / all.at[2]).min(now.at[3] / all.at[3]) * (1.0 - INSIDE * rounder)
    }
    /// How much of it is seen, and how far out of focus it is (1: as far as it goes).
    pub fn clear(&self) -> (f32, f32) {
        let (k, d) = (self.way.value, self.leaves.value.clamp(0.0, 1.0));
        let both = |comes: (f32, f32), leaves: (f32, f32)| smooth(comes.0, comes.1, k) * (1.0 - d) + smooth(leaves.0, leaves.1, k) * d;
        (both((0.20, 0.76), (0.30, 0.98)), 1.0 - both((0.28, 0.82), (0.34, 1.0)))
    }
    /// The sign of a key that itself becomes the card: where the middle of it is, how large it is, and how much of it is seen. It is on the body and goes with that, as what is written on the card does.
    pub fn sign(&self) -> ([f32; 2], f32, f32) {
        let now = self.body();
        (now.middle(), (now.at[2] / self.key.at[2]).min(now.at[3] / self.key.at[3]) * self.key_size(), self.signed(SIGNED))
    }
    /// How much of it is seen where it goes in the first of these parts of the way and comes back in the second: words of a key are read a little longer than a sign.
    pub fn signed(&self, parts: [(f32, f32); 2]) -> f32 {
        let [goes, comes] = parts.map(|(a, b)| 1.0 - smooth(a, b, self.way.value));
        goes + (comes - goes) * self.leaves.value.clamp(0.0, 1.0)
    }
    /// It stands open and rests.
    pub fn stands(&self) -> bool {
        !self.goes() && !self.moving()
    }

    /// How softly the two run into each other now (points): never more than the key looks out of the drop at its far side. As long as the one lies in the other they are one round thing already, and any softness between them would blow that
    /// up (it did until 28 December: the key was half as large again in the first picture, and in the last one but one).
    fn neck(&self, body: &Shape) -> f32 {
        let ([kx, ky], [x, y]) = (self.key.middle(), body.middle());
        let half = |s: &Shape| s.at[2].min(s.at[3]) / 2.0;
        let looks_out = (x - kx).hypot(y - ky) + half(&self.key) - half(body);
        (NECK * (1.0 - smooth(PARTS.0, PARTS.1, self.way.value.max(0.0)))).min(looks_out.max(0.0) * OUT)
    }

    /// It and its key, everything `by` so many device pixels from its place. The sign of the key belongs on top of that.
    pub fn draw(&self, cv: &mut Canvas, by: [i32; 2], what: u64, write: impl FnOnce(&mut Canvas, i32, i32)) {
        let (k, rests) = (self.way.value.max(0.0), self.stands());
        if k <= 0.0 && !self.moving() {
            return;
        }
        let (body, (seen, soft)) = (self.body(), self.clear());
        let neck = self.neck(&body);
        let key_bend = if 2.0 * self.key.corner > self.key.at[2].min(self.key.at[3]) - 0.5 { 2.0 } else { CURVE };
        let bend = 2.0 + (self.card.bend() - 2.0) * smooth(ROUND.0, ROUND.1, k);
        let mut all = Liquid::new(if self.itself { body.part(bend, self.key_size()) } else { self.key.part(key_bend, self.key_size()) }, 0.0);
        if k > 0.0 && !self.itself {
            all.add(body.part(bend, 1.0).runs(neck, neck));
        }
        // (as they are on this page: in the dark, or in the tones of a look, each of the two is another one, and what lies between them lies between those)
        let [key, ground] = [self.key.tone, self.card.tone].map(|c| cv.toned(c));
        let tone = mix_w(key, ground, (smooth(TURNS_INTO.0, TURNS_INTO.1, k) * 256.0).round() as u32);
        let (carried, mut write) = (!rests && seen > 0.002, Some(write));
        KEPT.with(|kept| {
            let kept = &mut *kept.borrow_mut();
            if let Some(write) = write.take_if(|_| carried) {
                kept.is((self.id, what, ground), self.room(), cv, write);
            }
            // where the body is, and which place of the picture lies on a pixel of it (device pixels)
            let ([l, t, w, h], size, room) = (body.at.map(|v| v * SCALE), self.size(), self.room());
            let (span, middle) = ((l.floor() as i32 - 1, (l + w).ceil() as i32 + 1), [(l + w / 2.0), (t + h / 2.0)]);
            let own = [self.card.middle()[0] * SCALE - room.x0 as f32, self.card.middle()[1] * SCALE - room.y0 as f32];
            let mut rows = Rows::new(span, middle, own, size, soft, (seen, tone, ground));
            let (clip, mut band) = (cv.clip(), i32::MIN);
            let two = key != tone && !self.itself;
            all.cells(clip.offset(-by[0], -by[1]), |x, y, cover| {
                if band != y {
                    band = y;
                    rows.fill(kept, y, carried);
                }
                for j in 0..CELL {
                    let on = y + j + by[1];
                    let (a, b) = ((x + by[0]).max(clip.x0), (x + CELL + by[0]).min(clip.x1));
                    if on < clip.y0 || on >= clip.y1 || a >= b {
                        continue;
                    }
                    let to = &mut cv.px[on as usize * cv.w..][a as usize..b as usize];
                    if let (Cover::All, false) = (&cover, two) {
                        rows.lay(to, a - by[0], j);
                        continue;
                    }
                    for (n, to) in to.iter_mut().enumerate() {
                        let at = a - by[0] + n as i32;
                        let m = match &cover {
                            Cover::All => 256,
                            Cover::Some(mask) => { let m = u32::from(mask[(j * CELL + at - x) as usize]); m + (m >> 7) }
                        };
                        if m > 0 {
                            let c = rows.at(at, j);
                            // (between the two, along the neck, it turns from the key's tone into the body's)
                            let c = if two { mix_w(key, c, (self.share(&body, neck / NECK, (at as f32 + 0.5) / SCALE, ((y + j) as f32 + 0.5) / SCALE) * 256.0) as u32) } else { c };
                            *to = if m >= 256 { c } else { mix_w(*to, c, m) };
                        }
                    }
                }
            });
        });
        if let Some(write) = write.filter(|_| rests) {
            let clip = cv.clip();
            cv.set_clip(self.room().offset(by[0], by[1]).intersect(clip));
            write(cv, by[0], by[1]);
            cv.set_clip(clip);
        }
    }
    /// The card on the glass (device pixels).
    fn room(&self) -> Rect {
        let [l, t, w, h] = self.card.at.map(|v| (v * SCALE).round() as i32);
        Rect::new(l & !1, t & !1, l + w, t + h)
    }
    /// How much of a place is the body's in its tone: nothing on the key, wherever the body is, and more and more on the way to it; as long as a neck joins the two (`neck`, of all of it) the one runs into the other.
    fn share(&self, body: &Shape, neck: f32, x: f32, y: f32) -> f32 {
        smooth(0.0, 1.0, self.key.away(x, y).max(0.0) / (body.away(x, y).max(0.0) + 0.5 + 14.0 * neck))
    }
}

/// So many copies of what is written, each half as large as the one before: the smaller it is and the farther out of focus, the smaller the one it is taken from.
const COPIES: usize = 4;
/// Out of focus it is taken from one that is so many times smaller than it would have to be (as powers of 2).
const FOCUS: f32 = 2.3;
#[derive(Default)]
struct Copy {
    w: usize,
    h: usize,
    px: Vec<Color>,
    /// In which rows there is anything.
    full: Vec<bool>,
}
impl Copy {
    /// The one that is half as large as `of`: every pixel of it from sixteen, so nothing in it has a corner. Beyond its sides is `ground`.
    fn half(&mut self, of: &Copy, ground: Color, sums: &mut Vec<[u32; 2]>) {
        let parts = |c: Color| [c & 0xFF_00FF, c >> 8 & 0xFF_00FF];
        (self.w, self.h) = (of.w.div_ceil(2), of.h.div_ceil(2));
        self.px.clear();
        self.px.resize(self.w * self.h, ground);
        self.full.clear();
        for y in 0..self.h {
            let rows: [Option<usize>; 4] = std::array::from_fn(|n| (2 * y + n).checked_sub(1).filter(|r| *r < of.h && of.full[*r]));
            self.full.push(rows.iter().any(Option::is_some));
            if !self.full[y] {
                continue;
            }
            // (first down, then across, 1 3 3 1 each way: 64 altogether)
            let beyond = parts(ground).map(|v| v * 8);
            sums.clear();
            sums.resize(of.w + 4, [0; 2]);
            for (row, w) in rows.iter().zip([1, 3, 3, 1]) {
                match row {
                    Some(r) => sums[1..].iter_mut().zip(&of.px[r * of.w..(r + 1) * of.w]).for_each(|(s, p)| { let [a, b] = parts(*p); s[0] += a * w; s[1] += b * w; }),
                    None => { let [a, b] = parts(ground); sums[1..of.w + 1].iter_mut().for_each(|s| { s[0] += a * w; s[1] += b * w; }) }
                }
            }
            sums[0] = beyond;
            sums[of.w + 1..].fill(beyond);
            for (x, to) in self.px[y * self.w..(y + 1) * self.w].iter_mut().enumerate() {
                let q: &[[u32; 2]; 4] = sums[2 * x..2 * x + 4].try_into().unwrap();
                let all = |i: usize| (q[0][i] + 3 * (q[1][i] + q[2][i]) + q[3][i] + 0x20_0020) >> 6 & 0xFF_00FF;
                *to = 0xFF00_0000 | all(0) | all(1) << 8;
            }
        }
    }
}
/// What is written on the card that moves, as it stands there open. (There is one of it: two seldom move at once, and the memory stays from one opening to the next.)
#[derive(Default)]
struct Kept {
    whose: Option<(u64, u64, Color)>,
    all: [Copy; COPIES],
    sums: Vec<[u32; 2]>,
}
thread_local!(static KEPT: RefCell<Kept> = RefCell::default());
impl Kept {
    fn is(&mut self, whose: (u64, u64, Color), room: Rect, like: &Canvas, write: impl FnOnce(&mut Canvas, i32, i32)) {
        if self.whose == Some(whose) || room.is_empty() {
            return;
        }
        let first = &mut self.all[0];
        (first.w, first.h) = (room.width() as usize, room.height() as usize);
        first.px.clear();
        first.px.resize(first.w * first.h, whose.2);
        {
            // SAFETY: the canvas has these pixels alone, and is gone before anybody else asks for them.
            let mut own = unsafe { Canvas::from_raw(first.px.as_mut_ptr(), first.w, first.h) };
            own.toned_as(like);
            write(&mut own, -room.x0, -room.y0);
        }
        first.full.clear();
        first.full.extend(first.px.chunks_exact(first.w).map(|row| row.iter().any(|p| *p != whose.2)));
        for n in 1..COPIES {
            let (before, after) = self.all.split_at_mut(n);
            after[0].half(&before[n - 1], whose.2, &mut self.sums);
        }
        self.whose = Some(whose);
    }
}

/// Sixteen rows of the body with what is written on it, between its two sides.
struct Rows {
    span: (i32, i32),
    middle: [f32; 2],
    own: [f32; 2],
    size: f32,
    /// How much of the writing is seen (256ths), the body's tone, and the one the writing stands on.
    seen: u32,
    tone: Color,
    ground: Color,
    /// The body where nothing is written.
    plain: Color,
    px: Vec<Color>,
    full: [bool; CELL as usize],
    /// The two copies it is taken from, how much of the second (256ths), and for each column which place of each.
    of: [(usize, u32); 2],
    across: [Vec<(u32, u32)>; 2],
    row: Vec<Color>,
    two: Vec<Color>,
}
impl Rows {
    fn new(span: (i32, i32), middle: [f32; 2], own: [f32; 2], size: f32, soft: f32, (seen, tone, ground): (f32, Color, Color)) -> Rows {
        let seen = (seen * 256.0).round() as u32;
        let depth = ((1.0 / size.max(0.01)).log2().max(0.0) + FOCUS * soft).min((COPIES - 1) as f32);
        let first = (depth as usize).min(COPIES - 2);
        let second = ((depth - first as f32) * 256.0).round() as u32;
        let wide = (span.1 - span.0).max(0) as usize;
        Rows { span, middle, own, size, seen, tone, ground, plain: mix_w(tone, ground, seen), px: vec![0; wide * CELL as usize], full: [false; CELL as usize], of: [(first, 256 - second), (first + 1, second)], across: [Vec::new(), Vec::new()], row: Vec::new(), two: Vec::new() }
    }
    /// The place of a pixel in a copy, from its first one on: which, and how far to the next (256ths).
    fn place(&self, v: f32, k: usize, copy: usize) -> (i32, u32) {
        let at = (((v + 0.5 - self.middle[k]) / self.size + self.own[k]) / (1 << copy) as f32 - 0.5) * 256.0;
        let at = at.round() as i32;
        (at >> 8, (at & 255) as u32)
    }
    fn fill(&mut self, kept: &Kept, y: i32, carried: bool) {
        self.full = [false; CELL as usize];
        if !carried {
            return;
        }
        let wide = (self.span.1 - self.span.0) as usize;
        for n in 0..2 {
            let ((copy, share), w) = (self.of[n], kept.all[self.of[n].0].w as i32);
            if self.across[n].is_empty() && share > 0 {
                self.across[n] = (self.span.0..self.span.1).map(|x| self.place(x as f32, 0, copy)).map(|(i, f)| if i < 0 { (0, 0) } else if i >= w - 1 { ((w - 2).max(0) as u32, 256) } else { (i as u32, f) }).collect();
            }
        }
        self.two.resize(wide, 0);
        for j in 0..CELL as usize {
            let row = &mut self.px[j * wide..(j + 1) * wide];
            // one row out of each of the two copies. False: there is nothing in it
            let mut take = |n: usize, to: &mut [Color]| {
                let ((copy, share), of) = (self.of[n], &kept.all[self.of[n].0]);
                let at = ((((y + j as i32) as f32 + 0.5 - self.middle[1]) / self.size + self.own[1]) / (1 << copy) as f32 - 0.5) * 256.0;
                let (v, f) = (at.round() as i32 >> 8, (at.round() as i32 & 255) as u32);
                let there = |r: i32| (0..of.h as i32).contains(&r) && of.full[r as usize];
                if share == 0 || !there(v) && !there(v + 1) {
                    return false;
                }
                let line = |r: i32| &of.px[r.clamp(0, of.h as i32 - 1) as usize * of.w..][..of.w];
                self.row.resize(of.w, 0);
                mix_slices(&mut self.row, line(v), line(v + 1), f);
                for (to, (i, f)) in to.iter_mut().zip(&self.across[n]) {
                    *to = mix_w(self.row[*i as usize], self.row[*i as usize + 1], *f);
                }
                true
            };
            let (one, two) = (take(0, row), take(1, &mut self.two));
            if !one && !two {
                continue;
            }
            if !one {
                fill_u32(row, self.ground);
            }
            if two { mix_toward(row, &self.two, self.of[1].1) } else { blend_slice_w(row, self.ground, self.of[1].1) }
            blend_slice_w(row, self.tone, 256 - self.seen);
            self.full[j] = true;
        }
    }
    fn at(&self, x: i32, j: i32) -> Color {
        if self.full[j as usize] && (self.span.0..self.span.1).contains(&x) { self.px[j as usize * (self.span.1 - self.span.0) as usize + (x - self.span.0) as usize] } else { self.plain }
    }
    /// The same for a row of a cell, which begins at `x`.
    fn lay(&self, to: &mut [Color], x: i32, j: i32) {
        if !self.full[j as usize] {
            return fill_u32(to, self.plain);
        }
        let from = x - self.span.0;
        if from >= 0 && x + to.len() as i32 <= self.span.1 {
            let row = j as usize * (self.span.1 - self.span.0) as usize + from as usize;
            return to.copy_from_slice(&self.px[row..row + to.len()]);
        }
        to.iter_mut().enumerate().for_each(|(n, to)| *to = self.at(x + n as i32, j));
    }
}

#[cfg(test)]
mod tests;
