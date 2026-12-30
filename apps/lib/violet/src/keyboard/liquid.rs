//! The likely word in the keyboard's own liquid (`fp.words` = liquid, "Liquid words" in the OS Store; canvas 962). The tray's upper edge sinks round the word a space would write: what is over the keyboard comes down to it, in the
//! colour of that page: white on white, black on black, and on any other page that one (`page_over`; 1030. The owner, that evening: "on black it also has to be black, basically whatever colour the background is you are on, this key becomes that").
//! One sees where it ends by the tray round it, which is another tone, and by nothing else: no line and no shadow (`APART`). **It comes and goes in the shape it has: only its depth grows, never its width** (the owner, 28 December, of version 27: "the animation of it wiggling to that is weird".
//! It spread out by a fifth as a low wave and drew together again, each time it came and each time it went). While one types it stands: another word there is carried by it, in one movement with its letters (said.rs `GLIDES`), or, if that is only a little
//! shorter, it stays as wide as it is. Only to another place of the row, under a finger, it runs along the edge as one wave, lower and wider while it goes; taken, it runs out upwards, and the word goes up with it (said.rs `takes`). At the first and the last word there is no room for a shoulder
//! beside the tray's own corner: there it runs out to the glass, and the tray gets its corner round the key below, one curve round the other. (The owner, 28 December: "use our liquid design but in the color of the keyboard tones, and then the
//! most likely auto correction becomes this … looking like it comes from an edge".)
//!
//! It is a part of the tray: laid into it before anything stands on it, and it ends where that does, whatever the page over it is.
use super::{board, TRAY_CORNER, TRAY_ROUND};
use crate::faceplate::{spring::{spring, Motion}, tokens::{device, Spring}, SCALE};
use crate::{Canvas, Color, Rect};
use std::cell::{Cell, OnceCell, RefCell};
use std::time::{Duration, Instant};

/// It comes out of the edge in this, goes back in this, and with a word that was taken in this; and so it goes to another word.
const COMES: Spring = spring(0.42, 1.0);
const LEAVES: Spring = spring(0.36, 1.0);
const TAKEN: Spring = spring(0.30, 1.0);
const GOES: Spring = spring(0.46, 1.0);
/// As its letters go (said.rs `GLIDES`): one body with them.
const CARRIES: Spring = spring(0.30, 1.0);
/// A word that is shorter by no more than this at each side changes nothing (points): it would get narrower and wider with every letter.
const STAYS: f32 = 14.0;
/// Whoever types on does not see it at all: it comes as soon as somebody hesitates, once a word stays for so many times as long as a letter takes them (within these). (It came with the second letter for which a word was right, and went back up half way
/// down with the space.)
const PATIENCE: f32 = 2.0;
const WAITS: (f32, f32) = (0.20, 0.40);
/// One that is away for less than this does not send it off; and while somebody types for no less than so much of the time it waits for one (`waits`): the next letter often brings the same word back.
const HOLDS: f32 = 0.12;
const HOLDS_ON: f32 = 0.9;
/// Under it the tray is so high still, to the keys (points).
const UNDER: f32 = 5.0;
/// So much of it is beside the word at each side.
const BESIDE: f32 = 13.0;
/// At this speed (points a second) it is as low and as wide as it gets.
const FAST: f32 = 560.0;
/// The room it takes from the lines between the words.
const CLEARS: f32 = 42.0;

/// The page is looked at in this band over the tray (device pixels from its edge up), at every so many of them across and down. Its tone is the one that is there most, if that is so much of it: lines of text that run by there do not change it. Else it
/// is what all of the band is together: a picture.
const BAND: (i32, i32) = (20, 2);
const LOOKS: (usize, usize) = (12, 6);
const MOST: f32 = 0.4;
/// As that is another it goes there in this (0.2 s until one sees no difference any more).
const TURNS: Spring = spring(0.24, 1.0);
/// So far from the tray's own tone it is at the least (of 255), or nobody would see it on a page that is as grey as that: lighter by day, darker in the dark.
const APART: f32 = 18.0;
/// The word on it is to be read: so much stronger or weaker than its ground.
const READS: f32 = 4.5;

/// The word it lies round.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Word {
    /// Which place of the row.
    pub at: u8,
    pub word: String,
    /// Its middle, and half as wide as it is (points).
    pub middle: f32,
    pub half: f32,
    /// A finger is on it: it is called there at once.
    pub finger: bool,
}

pub(super) struct Liquid {
    wants: Option<Word>,
    /// Since when there is such a word, or none; and since when nobody has typed.
    turned: Instant,
    typed: Instant,
    waits: f32,
    /// The place it is at, or on its way to.
    at: Option<u8>,
    /// How far it is out, and where both ends of its word are.
    on: Motion,
    left: Motion,
    right: Motion,
    /// It is on its way to another place of the row, and not only to another word where it stands.
    runs: bool,
    taken: bool,
    moves: Option<Instant>,
    /// How much of each pixel the tray covers in the square of its upper left corner.
    corner: OnceCell<Vec<u8>>,
    /// The page's colour, as it is by now (None: nobody has looked yet); how far the word on it is in the other ink than the tray's; and the time of the last picture.
    tone: Cell<Option<[Motion; 3]>>,
    turned_ink: Cell<Motion>,
    clock: Instant,
    /// How much of each pixel it covers in this picture: its place (device pixels), and that.
    covers: RefCell<(Rect, Vec<u8>)>,
}

fn channels(c: Color) -> [f32; 3] {
    [16, 8, 0].map(|n| (c >> n & 255) as f32)
}
fn colour(c: [f32; 3]) -> Color {
    c.into_iter().fold(0xFF, |all, v| all << 8 | (v.clamp(0.0, 255.0) + 0.5) as Color)
}
/// How light a colour is to the eye, 0 to 1; and how much one stands out from another, 1 to 21.
fn light(c: [f32; 3]) -> f32 {
    let of = |v: f32| { let v = v / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
    0.2126 * of(c[0]) + 0.7152 * of(c[1]) + 0.0722 * of(c[2])
}
pub(super) fn contrast(a: Color, b: Color) -> f32 {
    let (a, b) = (light(channels(a)), light(channels(b)));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
/// The colour of the page right over the tray, whose upper edge is at `top` (device pixels). None: there is none in this picture (a keyboard that is drawn for itself).
fn page_over(c: &Canvas, top: i32) -> Option<[f32; 3]> {
    let mut seen: Vec<[f32; 3]> = Vec::with_capacity(192);
    let looks = |seen: &mut Vec<[f32; 3]>, xs: std::ops::Range<usize>, dx: usize, ys: std::ops::Range<i32>, dy: usize| for y in ys.step_by(dy).filter(|y| (0..c.h as i32).contains(y)) {
        let row = &c.px[y as usize * c.w..][..c.w];
        seen.extend(xs.clone().step_by(dx).filter(|x| *x < c.w && row[*x] >> 24 == 255).map(|x| channels(row[x])));
    };
    looks(&mut seen, LOOKS.0 / 2..c.w, LOOKS.0, top - BAND.0..top - BAND.1, LOOKS.1);
    if seen.is_empty() {
        // (it is drawn by itself, to be laid on the page as it comes up: then something of that is only beside the tray's round corners)
        looks(&mut seen, 0..5, 1, top..top + 5, 1);
        looks(&mut seen, c.w.saturating_sub(5)..c.w, 1, top..top + 5, 1);
    }
    let all = |of: &mut dyn Iterator<Item = &[f32; 3]>| {
        let (n, sum) = of.fold((0.0f32, [0.0; 3]), |(n, s), c| (n + 1.0, [s[0] + c[0], s[1] + c[1], s[2] + c[2]]));
        (n, sum.map(|v| v / n.max(1.0)))
    };
    // (which sixteenth of each channel)
    let bin = |c: &[f32; 3]| c.iter().fold(0usize, |b, v| b << 4 | (*v as usize >> 4));
    let mut bins = [0u16; 4096];
    seen.iter().for_each(|c| bins[bin(c)] += 1);
    let most = (0..4096).max_by_key(|b| bins[*b]).filter(|b| bins[*b] > 0)?;
    let (_, middle) = all(&mut seen.iter().filter(|c| bin(c) == most));
    let (n, tone) = all(&mut seen.iter().filter(|c| c.iter().zip(middle).all(|(a, b)| (a - b).abs() < 14.0)));
    Some(if n >= MOST * seen.len() as f32 { tone } else { all(&mut seen.iter()).1 })
}
/// The same as it is laid into a tray of this tone: never as good as that itself.
fn apart(page: [f32; 3], tray: [f32; 3]) -> [f32; 3] {
    let far = page.iter().zip(tray).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
    if far >= APART { page } else { tray.map(|v| if tray[1] > 127.0 { v + APART } else { v - APART }) }
}

fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}
/// From 0 to 1, with no corner at either end.
fn soft(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    v * v * v * (v * (v * 6.0 - 15.0) + 10.0)
}
fn after(at: Instant, s: f32) -> Instant {
    at + Duration::from_secs_f32(s)
}
/// A line of points from the outside to the middle, each one further in than the one before.
type Side = Vec<[f32; 2]>;
/// How far down it is at `x`, a way from its end.
fn down(side: &Side, x: f32, from: &mut usize) -> Option<f32> {
    while side.get(*from + 1).is_some_and(|p| p[0] < x) {
        *from += 1;
    }
    let (a, b) = (side.get(*from)?, side.get(*from + 1)?);
    Some(if x <= a[0] { if *from == 0 { 0.0 } else { a[1] } } else { mix(a[1], b[1], (x - a[0]) / (b[0] - a[0]).max(1e-4)) })
}

impl Liquid {
    pub fn new(now: Instant) -> Liquid {
        Liquid { wants: None, turned: now, typed: now, waits: WAITS.0, at: None, on: Motion::at(0.0), left: Motion::at(0.0), right: Motion::at(0.0), runs: false, taken: false, moves: None, corner: OnceCell::new(),
            tone: Cell::new(None), turned_ink: Cell::new(Motion::at(0.0)), clock: now, covers: RefCell::default() }
    }

    /// That is the word a space would write now, or the one a finger is on; None: there is none. `pace`: a letter comes every so many seconds. `still`: it is there at once.
    pub fn goes(&mut self, word: Option<Word>, now: Instant, pace: f32, still: bool) {
        if !word.as_ref().is_some_and(|w| w.finger) {
            self.typed = now;
        }
        if self.wants == word && !still {
            return;
        }
        if self.wants.is_some() != word.is_some() {
            self.turned = now;
        }
        self.waits = (PATIENCE * pace).clamp(WAITS.0, WAITS.1);
        self.wants = word;
        if still {
            if self.wants.is_some() { self.lies(now) } else { self.leaves(now, false) }
            for m in [&mut self.on, &mut self.left, &mut self.right] {
                m.set(m.target);
            }
            self.moves = None;
        } else if self.at.is_some() && self.wants.is_some() {
            self.lies(now);
        }
    }
    /// The word is written.
    pub fn takes(&mut self, now: Instant) {
        (self.wants, self.turned) = (None, now);
        if self.at.is_some() {
            self.leaves(now, true);
        }
    }
    fn lies(&mut self, now: Instant) {
        let Some(w) = &self.wants else { return };
        let (was, middle) = ((self.right.target - self.left.target) / 2.0, (self.right.target + self.left.target) / 2.0);
        let stands = self.at == Some(w.at) && (middle - w.middle).abs() < 0.5 && (w.half..w.half + STAYS).contains(&was);
        let half = if stands { was } else { w.half };
        let (l, r) = (w.middle - half, w.middle + half);
        if self.on.value < 0.02 && self.on.target == 0.0 {
            self.left.set(l);
            self.right.set(r);
            self.runs = false;
        } else if self.at != Some(w.at) || w.finger {
            self.runs = true;
        } else if !self.left.moving() && !self.right.moving() {
            self.runs = false;
        }
        self.left.aim(l);
        self.right.aim(r);
        self.on.aim(1.0);
        (self.at, self.taken) = (Some(w.at), false);
        self.moves.get_or_insert(now);
    }
    fn leaves(&mut self, now: Instant, taken: bool) {
        self.on.aim(0.0);
        (self.at, self.taken) = (None, taken);
        self.moves.get_or_insert(now);
    }

    /// When it sets off by itself, if it is about to.
    pub fn due(&self) -> Option<Instant> {
        match (&self.wants, self.at) {
            (Some(w), None) => Some(if w.finger { self.turned } else { after(self.typed, self.waits) }),
            (None, Some(_)) => Some(after(self.turned, if self.runs { HOLDS } else { HOLDS.max(HOLDS_ON * self.waits) })),
            _ => None,
        }
    }
    pub fn moving(&self) -> bool {
        self.moves.is_some() || self.turns()
    }
    /// It is on its way from one colour to another.
    fn turns(&self) -> bool {
        self.tone.get().is_some_and(|t| t.iter().any(|m| m.moving())) || self.turned_ink.get().moving()
    }
    /// True: it is another picture now.
    pub fn tick(&mut self, now: Instant) -> bool {
        let sets_off = self.due().is_some_and(|at| now >= at);
        if sets_off {
            if self.wants.is_some() { self.lies(now) } else { self.leaves(now, false) }
        }
        let turns = self.turns();
        if let Some(tone) = self.tone.get().filter(|_| turns) {
            let dt = now.saturating_duration_since(self.clock).as_secs_f32().min(0.05);
            let on = |mut m: Motion, fine| { m.step(dt, &TURNS, fine); m };
            self.tone.set(Some(tone.map(|m| on(m, 0.5))));
            self.turned_ink.set(on(self.turned_ink.get(), 0.004));
        }
        self.clock = now;
        let Some(last) = self.moves else { return turns };
        let dt = now.saturating_duration_since(last).as_secs_f32().min(0.05);
        self.on.step(dt, if self.on.target > 0.5 { &COMES } else if self.taken { &TAKEN } else { &LEAVES }, 0.001);
        let goes = if self.runs { &GOES } else { &CARRIES };
        self.left.step(dt, goes, 0.02);
        self.right.step(dt, goes, 0.02);
        self.moves = [&self.on, &self.left, &self.right].iter().any(|m| m.moving()).then_some(now);
        true
    }

    /// The place it is at.
    pub fn place(&self) -> Option<u8> {
        self.at
    }
    /// What one sees of it in the picture drawn last (points): its left and its right side 5 under the tray's edge, and how deep it is. None: nothing.
    #[cfg(test)]
    pub fn seen(&self) -> Option<[f32; 3]> {
        let covers = self.covers.borrow();
        let (w, h) = (covers.0.width() as usize, covers.0.height() as usize);
        let deep = (0..h).filter(|y| covers.1[y * w..][..w].iter().any(|c| *c > 127)).count();
        let row = &covers.1.get(10 * w..11 * w)?;
        let (a, b) = (row.iter().position(|c| *c > 127)?, row.iter().rposition(|c| *c > 127)?);
        Some([(covers.0.x0 as usize + a) as f32 / SCALE, (covers.0.x0 as usize + b + 1) as f32 / SCALE, deep as f32 / SCALE])
    }
    /// How much there is of a line between two words at `x`.
    pub fn line(&self, x: f32) -> f32 {
        1.0 - soft((CLEARS - (self.left.value - x).max(x - self.right.value)) / 10.0) * soft(self.on.value * 1.6)
    }

    /// The page as this picture has it is what it goes to: at once as long as nobody sees it, else softly. (`key`: where there is no page in the picture, and none was seen before.)
    fn looks(&self, c: &Canvas, top: i32, tray: Color, key: Color, ink: Color, seen: bool) -> Color {
        let tray = channels(c.toned(tray));
        let to = page_over(c, top).map(|p| apart(p, tray)).or(self.tone.get().map(|t| t.map(|m| m.target))).unwrap_or(channels(c.toned(key)));
        let was = self.tone.get().filter(|_| seen);
        let mut tone = was.unwrap_or(to.map(Motion::at));
        // (less than a hair is no other colour)
        if tone.iter().zip(to).any(|(m, v)| (m.target - v).abs() > 2.5) {
            tone.iter_mut().zip(to).for_each(|(m, v)| m.aim(v));
        }
        self.tone.set(Some(tone));
        let other = f32::from(u8::from(contrast(c.toned(ink), colour(tone.map(|m| m.target))) < READS));
        let mut turned = self.turned_ink.get();
        if turned.target != other {
            if was.is_some() { turned.aim(other) } else { turned.set(other) }
            self.turned_ink.set(turned);
        }
        colour(tone.map(|m| m.value))
    }
    /// What its word is written in where it lies on it, if that is not the tray's own `ink`: black or white, whichever is read better there.
    pub fn ink(&self, ink: Color) -> Option<Color> {
        let k = self.turned_ink.get().value.clamp(0.0, 1.0);
        let ground = colour(self.tone.get()?.map(|m| m.target));
        let own = if contrast(ground, 0xFF00_0000) > contrast(ground, 0xFFFF_FFFF) { 0xFF00_0000 } else { 0xFFFF_FFFF };
        (k > 0.0 && self.on.value > 0.004).then(|| crate::mix(ink, own, k) | 0xFF00_0000)
    }
    /// So many rows of the tray it reaches down (device pixels).
    pub fn rows(&self) -> usize {
        self.covers.borrow().0.height() as usize
    }
    /// Where it is in this picture, and what is there now: for `writes`.
    pub fn under(&self, c: &Canvas) -> (Rect, Vec<Color>) {
        let room = self.covers.borrow().0.intersect(c.clip());
        (room, (room.y0..room.y1).flat_map(|y| c.px[y as usize * c.w + room.x0 as usize..y as usize * c.w + room.x1 as usize].iter().copied()).collect())
    }
    /// The words once more where it lies, in the ink they have on it, over what was `under` them. `words`: how much of each pixel they cover, white on black, its first row the tray's. (A letter that is half on it has both inks.)
    pub fn writes(&self, c: &mut Canvas, words: &Canvas, inks: [Color; 2], (room, under): (Rect, Vec<Color>)) {
        let covers = self.covers.borrow();
        for (n, was) in under.into_iter().enumerate() {
            let (x, y) = (room.x0 + n as i32 % room.width().max(1), room.y0 + n as i32 / room.width().max(1));
            let on = covers.1[((y - covers.0.y0) * covers.0.width() + x - covers.0.x0) as usize];
            let there = words.px[(y - covers.0.y0) as usize * words.w + x as usize] & 255;
            if on > 0 && there > 0 {
                c.px[y as usize * c.w + x as usize] = crate::mix(was, crate::mix(inks[0], inks[1], f32::from(on) / 255.0), there as f32 / 255.0) | 0xFF00_0000;
            }
        }
    }

    /// It, in the tray whose upper edge is at `top` (device pixels), in the colour of the page over that. `gone` of it is not to be seen.
    pub fn draw(&self, c: &mut Canvas, top: i32, (tray, key, ink): (Color, Color, Color), gone: f32) {
        let on = self.on.value * (1.0 - gone);
        self.covers.borrow_mut().0 = Rect::default();
        let tone = self.looks(c, top, tray, key, ink, on >= 0.004);
        if on < 0.004 {
            return;
        }
        let glass = device::HANDSET.width;
        let runs = if self.runs { ((self.left.velocity + self.right.velocity).abs() / 2.0 / FAST).clamp(0.0, 1.0) } else { 0.0 };
        let deep = (board().over - UNDER) * on * (1.0 - 0.30 * runs);
        let side = BESIDE + 5.0 * runs;
        let (l, r) = (self.left.value - side, self.right.value + side);
        // (its shoulders are a part of its depth: out of the edge, down its side and round its foot; as it runs it is a shallow wave with less that is upright in it)
        let k = 1.0 - 0.55 * runs;
        let foot = mix(34.0, 18.0, k).min((r - l) / 2.0);
        let neck = deep * 0.46;
        let round = board().corner + 6.5;
        // from the outside to the middle: how far in from its own end, and how far down. `far`: that end is so far from the side of the glass
        let line = |far: f32| -> Side {
            const N: usize = 18;
            let (shoulder, q) = (mix(44.0, (far - 7.0).clamp(9.0, 26.0), k), soft((42.0 - far) / 21.0));
            let off = (far + 58.0) * q;
            let mut all: Side = (0..=2 * N).map(|i| {
                let u = i as f32 / (2 * N) as f32;
                let a = (if i <= N { i } else { 2 * N - i }) as f32 / N as f32 * std::f32::consts::FRAC_PI_2;
                let (x, y) = (a.sin().max(0.0).powf(0.8), 1.0 - a.cos().max(0.0).powf(0.8));
                let (x, y) = if i <= N { (shoulder * x, neck * y) } else { (shoulder + foot * (1.0 - x), deep - (deep - neck) * y) };
                [mix(u * (shoulder + foot), x, k) - shoulder - off, mix(deep * soft(u), y, k)]
            }).collect();
            if q > 0.01 {
                let last = foot - off;
                all.extend((0..=12).map(|i| i as f32 / 12.0).map(|u| [round * u - far, deep + round * q * k * on * (1.0 - (1.0 - (1.0 - u).powf(2.3)).max(0.0).sqrt())]).filter(|p| p[0] > last));
            }
            all
        };
        let (left, right) = (line(l), line(glass - r));
        let (x0, x1) = (((l + left[0][0]).max(0.0) * SCALE) as i32, ((r - right[0][0]).min(glass) * SCALE).ceil() as i32);
        let (w, h) = ((x1 - x0) as usize, (left.iter().chain(&right).map(|p| p[1]).fold(deep, f32::max) * SCALE).ceil() as usize + 1);
        if x1 <= x0 || !Rect::new(x0, top, x1, top + h as i32).touches(c.clip()) {
            return;
        }
        // how much of each pixel it covers: eight places across each, and of each of them how far down
        const ACROSS: usize = 8;
        let mut covers = vec![0u8; w * h];
        let depth = |x: f32, a: &mut usize, b: &mut usize| if x < (l + r) / 2.0 { down(&left, x - l, a) } else { down(&right, r - x, b) }.unwrap_or(deep) * SCALE;
        let mut set = |i: usize, d: &[f32; ACROSS]| {
            let (lo, hi) = d.iter().fold((f32::MAX, 0.0f32), |(lo, hi), v| (lo.min(*v), hi.max(*v)));
            let (lo, hi) = (lo.max(0.0) as usize, (hi.ceil().max(0.0) as usize).min(h));
            (0..lo.min(h)).for_each(|y| covers[y * w + i] = 255);
            for y in lo..hi {
                let part: f32 = d.iter().map(|v| (v - y as f32).clamp(0.0, 1.0)).sum();
                covers[y * w + i] = (part * 255.0 / ACROSS as f32 + 0.5) as u8;
            }
        };
        let place = |i: usize, n: usize| (x0 as f32 + i as f32 + (n as f32 + 0.5) / ACROSS as f32) / SCALE;
        // (each side is gone through from its end to the middle)
        let half = ((((l + r) / 2.0 * SCALE) as i32 - x0).max(0) as usize).min(w);
        let (mut a, mut b) = (0, 0);
        for i in 0..half {
            set(i, &std::array::from_fn(|n| depth(place(i, n), &mut a, &mut b)));
        }
        for i in (half..w).rev() {
            set(i, &std::array::from_fn(|n| depth(place(i, ACROSS - 1 - n), &mut a, &mut b)));
        }
        let edge = TRAY_CORNER as usize;
        let corner = self.corner.get_or_init(|| {
            let mut one = Canvas::new(edge, edge);
            one.soft_rect(Rect::new(0, 0, (glass * SCALE) as i32, 3 * TRAY_CORNER), TRAY_ROUND * SCALE, 0xFFFF_FFFF);
            one.px.iter().map(|p| (p & 255) as u8).collect()
        });
        let wide = (glass * SCALE) as usize;
        let (from, to) = (x0 as usize, x1 as usize);
        // (where the tray has its round corners it covers a part of a pixel only: as much of that part becomes the other tone, and what is the page's stays the page's)
        let tray = c.toned(tray);
        // (it is no grey of ours that has another one in the dark: it is as it stands)
        let key = tone;
        let more = [16, 8, 0].map(|n| (key >> n & 255) as i32 - (tray >> n & 255) as i32);
        for y in 0..h {
            let row = &covers[y * w..][..w];
            let on = top + y as i32;
            if y >= edge {
                c.blend_row(x0, on, row, key | 0xFF00_0000);
                continue;
            }
            let (a, b) = (edge.clamp(from, to), (wide - edge).clamp(from, to));
            c.blend_row(a as i32, on, &row[a - from..b - from], key | 0xFF00_0000);
            for x in (from..a).chain(b..to) {
                let there = i32::from(corner[y * edge + x.min(wide - 1 - x)]) * i32::from(row[x - from]);
                if there > 0 && c.clip().contains(x as i32, on) {
                    let i = on as usize * c.w + x;
                    let is = c.px[i];
                    c.px[i] = [16, 8, 0].into_iter().zip(more).fold(0xFF00_0000, |all, (n, m)| all | (((is >> n & 255) as i32 + (m * there + 32512 * m.signum()) / 65025).clamp(0, 255) as u32) << n);
                }
            }
        }
        *self.covers.borrow_mut() = (Rect::new(x0, top, x1, top + h as i32), covers);
    }
}

#[cfg(test)]
mod tests;
