//! Something of one colour drawn out of focus: a word that comes in, a sign that turns into another one, a line that leaves.
//!
//! It is drawn once by itself, in white on black, that picture is blurred, and the colour is laid through it. Far out of focus it is
//! done at half the size: a quarter of the work, and nobody can tell. A word of 28 points costs the phone's processor about a
//! fifth of a millisecond.
//!
//! **It gets clear exactly where it will stand.** A line is set on whole points, so the canvas it is drawn on begins on one (`even`): begun on half a one it stood a pixel beside its place for as long as it was out of
//! focus, and took that at once in the end. And what gets a little larger as it comes is one picture that is drawn out (`soft_sized`), not type set anew in another size for each picture, whose letters then stand
//! nearer and farther from each other. (27 December, late, the owner: "before settling, icons and text shift position by a few pixels".)
use super::{carried::Mask, SCALE};
use crate::canvas::{whole, Canvas, Rect};
use crate::Color;
use std::cell::RefCell;

/// Less than this (points) is not seen.
const SHARP: f32 = 0.2;

thread_local! {
    static WORK: RefCell<(Vec<u8>, Vec<u8>)> = const { RefCell::new((Vec::new(), Vec::new())) };
    /// The dots it is drawn on, kept from one frame to the next. Fresh memory is dear: each page of it (4 KB) is a fault that the runtime
    /// and the process manager answer when it is first written to, and a canvas as large as a word is given back whole and asked for
    /// again in every frame. Measured in the emulator on a busy Mac, 25 December: 15 to 18 ms for 110 KB, a whole frame and more.
    static DOTS: RefCell<Vec<Color>> = const { RefCell::new(Vec::new()) };
}

/// What is drawn begins on a whole point.
fn even(v: i32) -> i32 {
    v.div_euclid(2) * 2
}

/// Draw what `draw` draws within `room` (device pixels) in the colour `ink`, out of focus by `blur` points (the sigma, as a browser
/// counts it) and with only `seen` of it there. `draw` gets a canvas of its own and what to add to its places, in device pixels; it draws
/// in white.
pub fn soft(cv: &mut Canvas, room: Rect, blur: f32, seen: f32, ink: Color, draw: impl FnOnce(&mut Canvas, i32, i32)) {
    let own = ink >> 24;
    let seen = seen.clamp(0.0, 1.0) * if own == 0 { 1.0 } else { own as f32 / 255.0 };
    let sigma = if blur < SHARP { 0.0 } else { blur * SCALE };
    let margin = (sigma * 2.6).ceil() as i32;
    let out = Rect::new(even(room.x0 - margin), even(room.y0 - margin), room.x1 + margin, room.y1 + margin);
    if seen < 0.004 || room.is_empty() || !out.touches(cv.clip()) {
        return;
    }
    let (w, h) = (out.width() as usize, out.height() as usize);
    let mut dots = DOTS.take();
    dots.clear();
    dots.resize(w * h, 0xFF00_0000);
    // (the canvas goes before the dots do)
    let mut own = unsafe { Canvas::from_raw(dots.as_mut_ptr(), w, h) };
    draw(&mut own, -out.x0, -out.y0);
    WORK.with(|work| {
        let (mask, other) = &mut *work.borrow_mut();
        mask.clear();
        let half = sigma >= 3.0;
        if half {
            // two by two are one
            let (hw, hh) = (w.div_ceil(2), h.div_ceil(2));
            mask.resize(hw * hh, 0);
            for y in 0..h / 2 {
                let (a, b) = (&own.px[2 * y * w..(2 * y + 1) * w], &own.px[(2 * y + 1) * w..(2 * y + 2) * w]);
                for x in 0..w / 2 {
                    let sum = (a[2 * x] & 255) + (a[2 * x + 1] & 255) + (b[2 * x] & 255) + (b[2 * x + 1] & 255);
                    mask[y * hw + x] = ((sum + 2) / 4) as u8;
                }
            }
            blurred(mask, other, hw, hh, sigma / 2.0);
            lay(cv, out, seen, ink, |row, y| {
                // (between the four around it: the picture is as smooth at full size)
                let (ya, yb) = ((y / 2).saturating_sub(1 - y % 2).min(hh - 1), (y / 2 + y % 2).min(hh - 1));
                let (near, far) = if y % 2 == 0 { (yb, ya) } else { (ya, yb) };
                let (n, f) = (&mask[near * hw..(near + 1) * hw], &mask[far * hw..(far + 1) * hw]);
                let at = |x: usize| 3 * u32::from(n[x]) + u32::from(f[x]);
                for (x, m) in row.iter_mut().enumerate() {
                    let c = x / 2;
                    let beside = if x % 2 == 0 { c.saturating_sub(1) } else { (c + 1).min(hw - 1) };
                    *m = ((3 * at(c.min(hw - 1)) + at(beside) + 8) / 16) as u8;
                }
            });
        } else {
            mask.extend(own.px.iter().map(|p| (*p & 255) as u8));
            blurred(mask, other, w, h, sigma);
            lay(cv, out, seen, ink, |row, y| row.copy_from_slice(&mask[y * w..(y + 1) * w]));
        }
    });
    drop(own);
    DOTS.set(dots);
}

/// A line of words from (x, top), points, that gets clear where it stands: `seen` of it is there, out of focus by `blur` points. In every picture its letters are on the pixels they are on at rest, also where what
/// it stands on is on its way (`riding`).
#[allow(clippy::too_many_arguments)]
pub fn line(cv: &mut Canvas, f: &super::Typography, style: super::Style, text: &str, [x, top]: [f32; 2], (blur, seen): (f32, f32), ink: Color) {
    if text.is_empty() || seen <= 0.0 {
        return;
    }
    if seen >= 1.0 && blur <= 0.0 {
        return f.label(cv, style, text, x, top, ink);
    }
    let shift = cv.shift_y();
    soft(cv, super::studio::rect(x - 2.0, top - 2.0, f.width(style, text) + 4.0, style.line + 4.0), blur, seen, ink, |own, dx, dy| {
        own.shifted(shift + dy, |own| f.label(own, style, text, x + dx as f32 / SCALE, top + dy as f32 / SCALE, 0xFFFF_FFFF));
    });
}

/// The same, and `size` times as large about the middle of `room`. It is drawn once in the size it has at rest.
pub fn soft_sized(cv: &mut Canvas, room: Rect, (blur, size): (f32, f32), seen: f32, ink: Color, draw: impl FnOnce(&mut Canvas, i32, i32)) {
    if (size - 1.0).abs() < 1e-3 || room.is_empty() {
        return soft(cv, room, blur, seen, ink, draw);
    }
    let sigma = if blur < SHARP { 0.0 } else { blur * SCALE };
    let margin = (sigma * 2.6).ceil() as i32;
    let mut it = Mask::of(Rect::new(room.x0 - margin, room.y0 - margin, room.x1 + margin, room.y1 + margin), draw);
    WORK.with(|work| it.blur(|mask, w, h| blurred(mask, &mut work.borrow_mut().1, w, h, sigma)));
    it.lay_sized(cv, [(room.x0 + room.x1) as f32 / 2.0, (room.y0 + room.y1) as f32 / 2.0], size, [0.0; 2], seen, ink);
}

/// The colour through the mask, row by row.
fn lay(cv: &mut Canvas, out: Rect, seen: f32, ink: Color, mut row_of: impl FnMut(&mut [u8], usize)) {
    let clip = cv.clip();
    let mut row = vec![0u8; out.width() as usize];
    let share = (seen * 256.0).round() as u32;
    for y in out.y0.max(clip.y0)..out.y1.min(clip.y1) {
        row_of(&mut row, (y - out.y0) as usize);
        if share < 256 {
            for m in &mut row {
                *m = (u32::from(*m) * share >> 8) as u8;
            }
        }
        // (one that is meant as it stands, `dusk::own`, stays so)
        cv.blend_row(out.x0, y, &row, whole(ink));
    }
}

/// Three boxes one after another are a bell to the eye (the sizes are those of the browsers).
fn blurred(mask: &mut Vec<u8>, other: &mut Vec<u8>, w: usize, h: usize, sigma: f32) {
    if sigma < 0.3 {
        return;
    }
    let d = (sigma * 3.0 * (2.0 * std::f32::consts::PI).sqrt() / 4.0 + 0.5).floor().max(1.0) as usize;
    let around = if d % 2 == 1 { [(d / 2, d / 2); 3] } else { [(d / 2, d / 2 - 1), (d / 2 - 1, d / 2), (d / 2, d / 2)] };
    other.clear();
    other.resize(mask.len(), 0);
    for (before, after) in around {
        across(mask, other, w, h, before, after);
        std::mem::swap(mask, other);
    }
    for (before, after) in around {
        down(mask, other, w, h, before, after);
        std::mem::swap(mask, other);
    }
}

fn across(from: &[u8], to: &mut [u8], w: usize, h: usize, before: usize, after: usize) {
    let k = (1u32 << 16) / (before + after + 1) as u32;
    for (a, b) in from.chunks_exact(w).zip(to.chunks_exact_mut(w)).take(h) {
        let mut sum: u32 = a[..after.min(w)].iter().map(|v| u32::from(*v)).sum();
        for x in 0..w {
            sum += a.get(x + after).map_or(0, |v| u32::from(*v));
            b[x] = ((sum * k + (1 << 15)) >> 16) as u8;
            sum -= if x >= before { u32::from(a[x - before]) } else { 0 };
        }
    }
}

/// (whole rows at a time: the sums of all columns run down together)
fn down(from: &[u8], to: &mut [u8], w: usize, h: usize, before: usize, after: usize) {
    let k = (1u32 << 16) / (before + after + 1) as u32;
    let mut sum = vec![0u32; w];
    for y in 0..after.min(h) {
        sum.iter_mut().zip(&from[y * w..]).for_each(|(s, v)| *s += u32::from(*v));
    }
    for y in 0..h {
        if y + after < h {
            sum.iter_mut().zip(&from[(y + after) * w..]).for_each(|(s, v)| *s += u32::from(*v));
        }
        to[y * w..(y + 1) * w].iter_mut().zip(&sum).for_each(|(t, s)| *t = ((s * k + (1 << 15)) >> 16) as u8);
        if y >= before {
            sum.iter_mut().zip(&from[(y - before) * w..]).for_each(|(s, v)| *s -= u32::from(*v));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: Color = 0xFFFF_FFFF;

    fn square(blur: f32, seen: f32) -> Canvas {
        let mut cv = Canvas::new(120, 120);
        soft(&mut cv, Rect::new(40, 40, 80, 80), blur, seen, WHITE, |own, dx, dy| own.fill(Rect::new(40 + dx, 40 + dy, 80 + dx, 80 + dy), WHITE));
        cv
    }
    fn light(cv: &Canvas) -> u32 {
        cv.px.iter().map(|p| p & 255).sum()
    }

    #[test]
    fn in_focus_it_is_what_was_drawn() {
        let cv = square(0.0, 1.0);
        for y in 0..120 {
            for x in 0..120 {
                let inside = (40..80).contains(&x) && (40..80).contains(&y);
                assert_eq!(cv.get(x, y) & 0xFF_FFFF, if inside { 0xFF_FFFF } else { 0 }, "{x} {y}");
            }
        }
    }

    /// A word gets clear where it will stand, wherever that is: its middle does not move by a tenth of a pixel from the first picture of it to the last, and the last is the word as it is set there.
    #[test]
    fn a_word_gets_clear_where_it_will_stand() {
        let f = crate::faceplate::Typography::load();
        let style = crate::faceplate::studio::text_style();
        let middle = |cv: &Canvas| {
            let (mut all, mut x, mut y) = (0.0, 0.0, 0.0);
            for (i, p) in cv.px.iter().enumerate() {
                let l = f64::from(p & 255);
                (all, x, y) = (all + l, x + l * (i % cv.w) as f64, y + l * (i / cv.w) as f64);
            }
            [x / all, y / all]
        };
        for top in [20.0, 20.5, 21.0, 21.5] {
            let mut set = Canvas::new(400, 200);
            f.label(&mut set, style, "Listening", 40.0, top, WHITE);
            let room = Rect::new(76, (top * 2.0) as i32 - 3, 260, (top * 2.0) as i32 + 45);
            for (size, blurs) in [(1.0, [4.0, 2.2, 1.0, 0.4, 0.0]), (0.96, [3.0, 1.4, 0.7, 0.3, 0.1])] {
                for blur in blurs {
                    let mut cv = Canvas::new(400, 200);
                    soft_sized(&mut cv, room, (blur, size), 1.0, WHITE, |own, dx, dy| f.label(own, style, "Listening", 40.0 + dx as f32 / SCALE, top + dy as f32 / SCALE, WHITE));
                    let (a, b) = (middle(&set), middle(&cv));
                    let about = [168.0 - 0.5, f64::from(room.y0 + room.y1) / 2.0 - 0.5];
                    let should: [f64; 2] = std::array::from_fn(|k| (a[k] - about[k]) * size as f64 + about[k]);
                    assert!((0..2).all(|k| (b[k] - should[k]).abs() < 0.12), "{top} {size} {blur}: {b:?} for {should:?}");
                    if blur == 0.0 {
                        let far = set.px.iter().zip(cv.px.iter()).map(|(a, b)| (a & 255).abs_diff(b & 255)).max().unwrap();
                        assert!(far <= 1, "{top}: {far}");
                    }
                }
            }
        }
    }

    #[test]
    fn out_of_focus_no_light_is_lost_and_it_stays_in_its_middle() {
        let whole = light(&square(0.0, 1.0)) as f32;
        for blur in [0.5, 1.0, 1.4, 2.0, 3.0, 5.0] {
            let cv = square(blur, 1.0);
            let l = light(&cv) as f32;
            assert!((l / whole - 1.0).abs() < 0.03, "{blur}: {l} of {whole}");
            // the same at the left and the right, above and below
            for d in 0..60 {
                let row = [cv.get(59 - d, 60) & 255, cv.get(60 + d, 60) & 255, cv.get(60, 59 - d) & 255, cv.get(60, 60 + d) & 255];
                let (least, most) = (row.iter().min().unwrap(), row.iter().max().unwrap());
                assert!(most - least <= 14, "{blur} at {d}: {row:?}");
            }
            let edge = ((cv.get(39, 60) & 255) + (cv.get(40, 60) & 255)) / 2;
            assert!((116..140).contains(&edge), "{blur}: half of it is left at its edge: {edge}");
        }
        assert!((light(&square(2.0, 0.5)) as f32 / whole - 0.5).abs() < 0.03, "and half of it seen is half the light");
    }
}
