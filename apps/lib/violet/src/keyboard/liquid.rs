//! The likely word in the keyboard's own liquid (`fp.words` = liquid, "Liquid words" in the OS Store; canvas 962). The tray's upper edge sinks round the word a space would write: what is over the keyboard comes down to it, in the tone of the keys
//! and in no other. From word to word it runs along the edge as one wave, lower and wider while it goes; taken, it runs out upwards, and the word goes up with it (said.rs `takes`). At the first and the last word there is no room for a shoulder
//! beside the tray's own corner: there it runs out to the glass, and the tray gets its corner round the key below, one curve round the other. (The owner, 28 December: "use our liquid design but in the color of the keyboard tones, and then the
//! most likely auto correction becomes this … looking like it comes from an edge".)
//!
//! It is a part of the tray: laid into it before anything stands on it, and it ends where that does, whatever the page over it is.
use super::{board, TRAY_CORNER, TRAY_ROUND};
use crate::faceplate::{spring::{spring, Motion}, tokens::{device, Spring}, SCALE};
use crate::{Canvas, Color, Rect};
use std::cell::OnceCell;
use std::time::{Duration, Instant};

/// It comes out of the edge in this, goes back in this, and with a word that was taken in this; and so it goes to another word.
const COMES: Spring = spring(0.44, 1.0);
const LEAVES: Spring = spring(0.36, 1.0);
const TAKEN: Spring = spring(0.30, 1.0);
const GOES: Spring = spring(0.46, 1.0);
/// A word that is only passed by, right for one letter, does not call it. It comes for one that stays for longer than the next letter takes whoever types (so many times as long, within these), or that is still right with it, after this.
const PATIENCE: f32 = 1.6;
const WAITS: (f32, f32) = (0.16, 0.32);
const AGAIN: f32 = 0.12;
/// One that is away for less than this does not send it off.
const HOLDS: f32 = 0.12;
/// Under it the tray is so high still, to the keys (points).
const UNDER: f32 = 5.0;
/// So much of it is beside the word at each side.
const BESIDE: f32 = 13.0;
/// At this speed (points a second) it is as low and as wide as it gets.
const FAST: f32 = 560.0;
/// The room it takes from the lines between the words.
const CLEARS: f32 = 42.0;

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
    /// Since when there is such a word, or none; and since when it is this one, and whether a letter was typed meanwhile.
    turned: Instant,
    same: Instant,
    again: bool,
    waits: f32,
    /// The place it is at, or on its way to.
    at: Option<u8>,
    /// How far it is out, and where both ends of its word are.
    on: Motion,
    left: Motion,
    right: Motion,
    taken: bool,
    moves: Option<Instant>,
    /// How much of each pixel the tray covers in the square of its upper left corner.
    corner: OnceCell<Vec<u8>>,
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
        Liquid { wants: None, turned: now, same: now, again: false, waits: WAITS.0, at: None, on: Motion::at(0.0), left: Motion::at(0.0), right: Motion::at(0.0), taken: false, moves: None, corner: OnceCell::new() }
    }

    /// That is the word a space would write now, or the one a finger is on; None: there is none. `pace`: a letter comes every so many seconds. `still`: it is there at once.
    pub fn goes(&mut self, word: Option<Word>, now: Instant, pace: f32, still: bool) {
        if self.wants == word && !still {
            self.again |= word.is_some();
            return;
        }
        if self.wants.is_some() != word.is_some() {
            self.turned = now;
        }
        self.again = matches!((&self.wants, &word), (Some(a), Some(b)) if a.word == b.word);
        if !self.again {
            self.same = now;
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
        let (l, r) = (w.middle - w.half, w.middle + w.half);
        if self.on.value < 0.02 && self.on.target == 0.0 {
            self.left.set(l);
            self.right.set(r);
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
            (Some(w), None) => Some(if w.finger { self.turned } else { after(self.same, if self.again { AGAIN.min(self.waits) } else { self.waits }) }),
            (None, Some(_)) => Some(after(self.turned, HOLDS)),
            _ => None,
        }
    }
    pub fn moving(&self) -> bool {
        self.moves.is_some()
    }
    /// True: it is another picture now.
    pub fn tick(&mut self, now: Instant) -> bool {
        let sets_off = self.due().is_some_and(|at| now >= at);
        if sets_off {
            if self.wants.is_some() { self.lies(now) } else { self.leaves(now, false) }
        }
        let Some(last) = self.moves else { return false };
        let dt = now.saturating_duration_since(last).as_secs_f32().min(0.05);
        self.on.step(dt, if self.on.target > 0.5 { &COMES } else if self.taken { &TAKEN } else { &LEAVES }, 0.001);
        self.left.step(dt, &GOES, 0.02);
        self.right.step(dt, &GOES, 0.02);
        self.moves = [&self.on, &self.left, &self.right].iter().any(|m| m.moving()).then_some(now);
        true
    }

    /// The place whose letters it may not cut (`Said::ends`).
    pub fn place(&self) -> Option<u8> {
        self.at
    }
    /// How much there is of a line between two words at `x`.
    pub fn line(&self, x: f32) -> f32 {
        1.0 - soft((CLEARS - (self.left.value - x).max(x - self.right.value)) / 10.0) * soft(self.on.value * 1.6)
    }

    /// It, in the tray whose upper edge is at `top` (device pixels), in the tone of the keys. `ends`: where the letters of its word are by now; `gone` of it is not to be seen.
    pub fn draw(&self, c: &mut Canvas, top: i32, tray: Color, key: Color, ends: Option<[f32; 2]>, gone: f32) {
        let on = self.on.value * (1.0 - gone);
        if on < 0.004 {
            return;
        }
        let glass = device::HANDSET.width;
        let (mut l, mut r) = (self.left.value, self.right.value);
        if let Some([a, b]) = ends {
            // (never narrower than its letters are by now, once it is with them)
            let near = soft(1.0 - ((a + b) / 2.0 - (l + r) / 2.0).abs() / 24.0);
            (l, r) = (l - (l - a).clamp(0.0, 16.0) * near, r + (b - r).clamp(0.0, 16.0) * near);
        }
        let runs = ((self.left.velocity + self.right.velocity).abs() / 2.0 / FAST).clamp(0.0, 1.0);
        let deep = (board().over - UNDER) * on * (1.0 - 0.30 * runs);
        let side = BESIDE + 5.0 * runs + 8.0 * (1.0 - on);
        (l, r) = (l - side, r + side);
        // (its shoulders are a part of its depth: out of the edge, down its side and round its foot; low, or as it runs, it is one shallow wave with nothing upright in it)
        let k = soft((on - 0.15) / 0.7) * (1.0 - 0.55 * runs);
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
                all.extend((0..=12).map(|i| i as f32 / 12.0).map(|u| [round * u - far, deep + round * q * k * (1.0 - (1.0 - (1.0 - u).powf(2.3)).max(0.0).sqrt())]).filter(|p| p[0] > last));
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
        let (tray, key) = (c.toned(tray), c.toned(key));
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
    }
}
