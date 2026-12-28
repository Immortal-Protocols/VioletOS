//! The flower that grows while Violet builds an app: one line, drawn by the owner's own hand, and how far it has grown is how far the work is.
//!
//! (28 December, the owner: "whenever you build an app we have this flower that is slowly growing, and when the flower is grown the app is done". The one that grew here until the 27th was
//! turned down as "not opinionated and unsmooth": it was made of shapes. This one is a drawing of theirs, see lines.rs, and the pen that drew it draws it again.)
//!
//! **The stem rises with the bud on its end. A leaf opens as the stem has passed it. Then the petals, one after another, clockwise from the top, each from the heart out and back again.**
//! So one always sees what comes next, and at the end nothing is left open. Nothing but the pen moves it on; the wind only bends it, more the higher up.
//!
//! - It waits: the wind is nearly gone, and it is pale.
//! - It failed: it hangs its head, once, and gets pale.
//! - It is whole: one breath of wind goes through it.
//!
//! What it is drawn from is a function of how far it is, of the wind and of how low it hangs ([`Seen`]); `made.rs` has the clocks.
use super::SCALE;
use crate::{Canvas, Color, Rect};
use std::cell::RefCell;

mod lines;

/// The pen's lines, its foot at (0, 0).
pub(super) struct Drawing {
    high: f32,
    /// Its heart is full, for where a ring of it would not be read.
    full: bool,
    stem: &'static [[f32; 2]],
    heart: &'static [[f32; 2]],
    leaves: [&'static [[f32; 2]]; 2],
    petals: [&'static [[f32; 2]]; 5],
}

/// When which part is drawn, of the whole; a petal begins while the one before it has so much of itself to go.
const STEM: (f32, f32) = (0., 0.40);
const LEAVES: [(f32, f32); 2] = [(0.16, 0.40), (0.22, 0.46)];
const BUD: (f32, f32) = (0.04, 0.50);
const PETALS: (f32, f32) = (0.42, 1.);
const OVER: f32 = 0.30;
/// The bud is so much of the heart.
const SMALL_BUD: f32 = 0.34;
/// How far its head leans (radians) in the wind, and when it hangs.
const WIND: f32 = 0.075;
const HANGS: f32 = 1.35;
/// In a box of 100 the large one is so high, and stands with its foot so far under its middle.
const LARGE: (f32, f32) = (86., 45.);

/// How it is seen: how far it has grown (0 to 1), how far the wind bends it (1: as far as it ever does), and how low it hangs its head (0 to 1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub far: f32,
    pub wind: f32,
    pub hangs: f32,
}
impl Seen {
    pub fn grown(far: f32) -> Seen {
        Seen { far, wind: 0., hangs: 0. }
    }
}
/// What the wind does `t` seconds on: two slow waves that never meet in the same way.
pub fn wind(t: f64) -> f32 {
    ((t * 1.1).sin() * 0.61 + (t * 0.47 + 1.).sin() * 0.39) as f32
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0., 1.);
    x * x * (3. - 2. * x)
}
fn part(k: f32, (a, b): (f32, f32)) -> f32 {
    smooth((k - a) / (b - a))
}

/// Where the lines go: as (x, y) in points from the foot, down is down; `put` gets each line there is, and how much of what it goes round is filled.
fn lines(d: &Drawing, seen: Seen, high: f32, mut put: impl FnMut(&[(f32, f32)], f32)) {
    let (s, k) = (high / d.high, seen.far.clamp(0., 1.));
    // the wind bends it, and so does its own weight once it hangs: its stem, more the higher up; the head is one piece on the end of that
    let neck = d.stem[d.stem.len() - 1][1];
    let lean = seen.wind * WIND + seen.hangs * HANGS;
    let mut bow = [(0f32, 0f32, 0f32); 25];
    for i in 1..bow.len() {
        let (a, step) = (lean * ((i as f32 - 0.5) / 24.).powi(2), neck / 24.);
        bow[i] = (bow[i - 1].0 + a.sin() * step, bow[i - 1].1 + a.cos() * step, lean * (i as f32 / 24.).powi(2));
    }
    let at = |[x, y]: [f32; 2]| {
        let n = (y / neck * 24.).clamp(0., 24.);
        let (i, f) = ((n as usize).min(23), n - (n as usize).min(23) as f32);
        let (p, q) = (bow[i], bow[i + 1]);
        let (sin, cos) = (p.2 + (q.2 - p.2) * f).sin_cos();
        let on = y - y.clamp(0., neck);
        ((p.0 + (q.0 - p.0) * f + x * cos + on * sin) * s, (-(p.1 + (q.1 - p.1) * f) + x * sin - on * cos) * s)
    };
    let mut line = Vec::with_capacity(48);
    // as much of a line as `k` says, its end between two points of it
    let mut drawn = |p: &[[f32; 2]], k: f32| -> Option<[f32; 2]> {
        if k <= 0. {
            return None;
        }
        let n = (p.len() - 1) as f32 * k.min(1.);
        let (i, f) = (n as usize, n.fract());
        line.clear();
        line.extend(p[..=i].iter().map(|q| at(*q)));
        let mut end = p[i];
        if f > 0. && i + 1 < p.len() {
            end = [p[i][0] + (p[i + 1][0] - p[i][0]) * f, p[i][1] + (p[i + 1][1] - p[i][1]) * f];
            line.push(at(end));
        }
        put(&line, 0.);
        Some(end)
    };
    let tip = drawn(d.stem, part(k, STEM));
    for (leaf, when) in d.leaves.iter().zip(LEAVES) {
        drawn(leaf, part(k, when));
    }
    let each = (PETALS.1 - PETALS.0) / (5. - 4. * OVER);
    for (i, petal) in d.petals.iter().enumerate() {
        let from = PETALS.0 + i as f32 * each * (1. - OVER);
        drawn(petal, part(k, (from, from + each)));
    }
    // the bud stands on the end of the stem, wherever that is, and becomes the heart
    if let Some(tip) = tip {
        let (b, head) = (part(k, BUD), d.stem[d.stem.len() - 1]);
        if b > 0. {
            let r = SMALL_BUD + (1. - SMALL_BUD) * b;
            let heart: Vec<(f32, f32)> = d.heart.iter().map(|q| at([tip[0] + (q[0] - head[0]) * r, tip[1] + (q[1] - head[1]) * r])).collect();
            put(&heart, if d.full { 1. } else { smooth(2. - 2. * b) });
        }
    }
}

thread_local! {
    static COVER: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// How wide the pen is in a picture of `side` points.
fn pen(small: bool, side: f32) -> f32 {
    if small { (1.5 + (side - 20.) * 0.022).clamp(1.3, 2.2) } else { (side * 0.0145).clamp(1.8, 3.) }
}

/// So far under the middle of its box its foot is (points).
pub fn foot(side: f32, small: bool) -> f32 {
    if small { side * 0.48 - pen(true, side) / 2. } else { side * LARGE.1 / 100. }
}
/// It in the box of `side` points round (cx, cy), in `ink`, so much of it `there`.
#[allow(clippy::too_many_arguments)]
pub fn draw(cv: &mut Canvas, (cx, cy): (f32, f32), side: f32, small: bool, seen: Seen, ink: Color, there: f32) {
    if there < 0.004 || seen.far <= 0. {
        return;
    }
        let wide = pen(small, side);
    let (d, high) = if small { (&lines::SMALL, side * 0.96 - wide) } else { (&lines::LARGE, side * LARGE.0 / 100.) };
    let foot = cy + foot(side, small);
    let reach = side * 0.62 + 2.;
    let b = Rect::new(((cx - reach) * SCALE).floor() as i32, ((cy - reach) * SCALE).floor() as i32, ((cx + reach) * SCALE).ceil() as i32, ((cy + reach) * SCALE).ceil() as i32).intersect(cv.clip()).intersect(cv.bounds());
    if b.is_empty() {
        return;
    }
    let (w, h, r) = (b.width() as usize, b.height() as usize, wide / 2. * SCALE);
    let (ox, oy) = (cx * SCALE - b.x0 as f32, foot * SCALE as f32 - b.y0 as f32);
    let at = |p: (f32, f32)| (ox + p.0 * SCALE, oy + p.1 * SCALE);
    COVER.with_borrow_mut(|cover| {
        cover.clear();
        cover.resize(w * h, 0);
        lines(d, seen, high, |line, full| {
            for s in line.windows(2) {
                stroke(cover, w, at(s[0]), at(s[1]), r);
            }
            if line.len() == 1 {
                stroke(cover, w, at(line[0]), at(line[0]), r);
            }
            if full > 0. {
                fill(cover, w, &line.iter().map(|p| at(*p)).collect::<Vec<_>>(), full);
            }
        });
        let there = (there.clamp(0., 1.) * 256.) as u32;
        for (y, row) in cover.chunks_exact_mut(w).enumerate() {
            let Some(from) = row.iter().position(|c| *c > 0) else { continue };
            let to = row.iter().rposition(|c| *c > 0).map_or(from, |n| n + 1);
            if there < 256 {
                row[from..to].iter_mut().for_each(|c| *c = (u32::from(*c) * there >> 8) as u8);
            }
            cv.blend_row(b.x0 + from as i32, b.y0 + y as i32, &row[from..to], ink);
        }
    });
}
/// A piece of the line, round at both ends. Of what covers a pixel twice the stronger counts, so no joint is seen.
fn stroke(cover: &mut [u8], w: usize, a: (f32, f32), b: (f32, f32), r: f32) {
    let (h, reach) = ((cover.len() / w) as i32, r + 0.5);
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let over = 1. / (dx * dx + dy * dy).max(1e-6);
    let (y0, y1) = ((a.1.min(b.1) - reach).floor().max(0.) as i32, ((a.1.max(b.1) + reach).ceil() as i32).min(h));
    let (x0, x1) = ((a.0.min(b.0) - reach).floor().max(0.) as i32, ((a.0.max(b.0) + reach).ceil() as i32).min(w as i32));
    for y in y0..y1 {
        for x in x0..x1 {
            let (px, py) = (x as f32 + 0.5 - a.0, y as f32 + 0.5 - a.1);
            let u = ((px * dx + py * dy) * over).clamp(0., 1.);
            let far = (px - u * dx).hypot(py - u * dy);
            if far < reach {
                let c = &mut cover[y as usize * w + x as usize];
                *c = (*c).max(((reach - far).min(1.) * 255.) as u8);
            }
        }
    }
}
/// What a closed line goes round. (Its edge lies under the line itself, so whole pixels do.)
fn fill(cover: &mut [u8], w: usize, p: &[(f32, f32)], full: f32) {
    let h = cover.len() / w;
    let c = (full.clamp(0., 1.) * 255.) as u8;
    let (top, foot) = p.iter().fold((f32::MAX, f32::MIN), |(a, b), q| (a.min(q.1), b.max(q.1)));
    for y in top.max(0.) as usize..(foot.max(0.).ceil() as usize).min(h) {
        let at = y as f32 + 0.5;
        let mut cuts: Vec<f32> = (0..p.len()).filter_map(|i| {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            ((a.1 <= at) != (b.1 <= at)).then(|| a.0 + (at - a.1) / (b.1 - a.1) * (b.0 - a.0))
        }).collect();
        cuts.sort_by(f32::total_cmp);
        for pair in cuts.chunks_exact(2) {
            for x in pair[0].max(0.) as usize..(pair[1].max(0.) as usize + 1).min(w) {
                let is = &mut cover[y * w + x];
                *is = (*is).max(c);
            }
        }
    }
}

#[cfg(test)]
mod tests;
