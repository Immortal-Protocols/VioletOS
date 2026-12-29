//! A light that runs through a word: "Thinking", "Speaking", "Downloading" (the owner, 25 December: "the speaking and thinking should
//! have some nice animation to it, like iOS on ChatGPT has").
//! (28 December: "has this same animation that also in the ChatGPT app the thinking has when it thinks, with this nice shimmer": measured there, and its times and widths are these.)
//!
//! The letters stand in a quiet tone. A band of light half as wide as the word goes through them from the left to the right, evenly: it comes from outside the word, is at its full for the
//! fifth in its middle, and leaves on the other side; hardly is it out, the next one comes. Nothing moves but the light. Every word is crossed in the same time by a light as wide as a part of
//! it: a long one looks no more hurried than a short one.
//!
//! It is drawn from the letters' own coverage, each pixel in the colour the light has there: their edges are, dot for dot, those of
//! `Typography::label`, and nothing is touched but the letters. A word of 14 points takes no longer than the same word printed twice.
use super::{baseline, look, px, Style, Typography, SCALE};
use crate::canvas::{mix_w, Canvas};
use crate::Color;

/// So long (seconds) is a round: the light goes through the word, and the word stands for the last of it.
pub const ROUND: f64 = 2.0;
/// Of the word, how wide the band is, where its left end sets off, and how far that goes in a round.
const BAND: f32 = 0.5;
const FROM: f32 = -0.5;
const GOES: f32 = 1.75;
/// The light is out of the word again after so long.
const PASSES: f64 = ROUND * (1.0 - FROM as f64) / GOES as f64;
/// So much of the band, in its middle, is at its full.
const FULL: f32 = 0.2;
/// The light through what was copied goes evenly, but for so much of its time at either end, where it sets off and slows down.
const GENTLE: f32 = 0.22;

/// Where the light is `t` seconds after the word came up, for a word `w` wide: its middle, from the word's left, and how far it reaches
/// to either side (points). None: the word stands.
fn at(t: f64, w: f32) -> Option<(f32, f32)> {
    let t = t.rem_euclid(ROUND);
    let reach = BAND * w / 2.0;
    (t < PASSES).then_some((FROM * w + GOES * w * (t / ROUND) as f32 + reach, reach))
}
/// How much light there is `d` of its reach from its middle: up in a straight line, full, and down again.
fn band(d: f32) -> f32 {
    ((1.0 - d.abs()) / (1.0 - FULL)).clamp(0.0, 1.0)
}
/// How far that has got at `t` of its time (0 to 1): it gathers speed, goes on evenly, and slows down (select/draw.rs).
pub(crate) fn way(t: f32) -> f32 {
    let sets_off = |t: f32| t * t / (2.0 * GENTLE);
    let way = if t < GENTLE { sets_off(t) } else if t > 1.0 - GENTLE { 1.0 - GENTLE - sets_off(1.0 - t) } else { t - GENTLE / 2.0 };
    way / (1.0 - GENTLE)
}

/// How much light there is `d` of its reach from the middle of it.
pub(crate) fn hill(d: f32) -> f32 {
    0.5 + 0.5 * (std::f32::consts::PI * d.clamp(-1.0, 1.0)).cos()
}

/// Whether the word looks different at some moment up to `to` than it does at `from` (seconds since it came up). A loop that sleeps
/// need not wake for anything else.
pub fn moves(from: f64, to: f64) -> bool {
    let at = from.rem_euclid(ROUND);
    to > from && (at < PASSES || at + (to - from) > ROUND) && !stands()
}
/// Whoever wants nothing to move reads the word in its light.
fn stands() -> bool {
    look().settings.is("reduce", "on")
}

/// `word` at (x, y) (points, as `Typography::label`), in `quiet`, and the light on its way through it in `light`; `t`: seconds since
/// the word came up.
#[allow(clippy::too_many_arguments)]
pub fn draw(cv: &mut Canvas, f: &Typography, style: Style, word: &str, x: f32, y: f32, quiet: Color, light: Color, t: f64) {
    draw_part(cv, f, style, word, x, y, quiet, light, t, (x, f.width(style, word)));
}
/// The same for a line that is printed in parts, `part` of it at (x, y): one light goes through all of `line` (where that begins, and how
/// wide it is).
#[allow(clippy::too_many_arguments)]
pub fn draw_part(cv: &mut Canvas, f: &Typography, style: Style, part: &str, x: f32, y: f32, quiet: Color, light: Color, t: f64, line: (f32, f32)) {
    if stands() {
        return f.label(cv, style, part, x, y, light);
    }
    let Some((middle, reach)) = at(t, line.1).map(|(middle, reach)| (line.0 + middle, reach)) else { return f.label(cv, style, part, x, y, quiet) };
    // (the colours of the columns there is light in; before and behind them the letters are as they stand)
    let (left, right) = (((middle - reach) * SCALE).floor() as i32, ((middle + reach) * SCALE).ceil() as i32);
    let (dim, lit) = (cv.toned(quiet), cv.toned(light));
    let inks: Vec<Color> = (left..right).map(|c| between(dim, lit, band(((c as f32 + 0.5) / SCALE - middle) / reach))).collect();
    let (face, tracking) = (f.face(&style), style.tracking_em * style.size * SCALE);
    let base = baseline(&face, &style, y, cv.shift_y());
    face.lay_run(cv, part, px(x), base, quiet, tracking, true, |cv, x, y, row| {
        let [a, b] = [left, right].map(|c| (c - x).clamp(0, row.len() as i32));
        let (before, there, behind) = (&row[..a as usize], &row[a as usize..b as usize], &row[b as usize..]);
        cv.blend_row(x, y, before, quiet);
        if a < b {
            cv.blend_row_in(x + a, y, there, &inks[(x + a - left) as usize..]);
        }
        cv.blend_row(x + b, y, behind, quiet);
    });
}

/// A colour `share` of the way from one to another, and so is how much of it there is.
fn between(a: Color, b: Color, share: f32) -> Color {
    let (w, own) = ((share * 256.0).round() as u32, |c: Color| if c >> 24 == 0 { 255 } else { c >> 24 });
    (own(a) * (256 - w) + own(b) * w + 128) / 256 << 24 | mix_w(a, b, w) & 0xFF_FFFF
}

#[cfg(test)]
mod tests;
