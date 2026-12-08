//! (8 Dec) The Store in Studio (faceplate os/apps/store.js `[data-form="studio"]`, os/apps/extra.js
//! `appFor`, os/looks.css `.st-ask`; reference pictures owner-store and owner-not-built): its name
//! small and centred, the search field, the kinds as one grey container with a sliding white tile,
//! each application a row 86 high (its place in Top, its rough picture, its name and what it is,
//! and a capsule that says Get or Open), the dark key "Add an app" at the foot; and the page of an
//! application that is not built yet. Every length is a logical point measured on those pictures.
//!
//! What Studio has that the shared parts (`fp::studio`) do not stand at the Store's places: the
//! search field, the kinds and the rows stand 12 in (the head's margin), not 8 as Studio's rows do.
use violet::{
    faceplate::{self as fp, studio as st, Style, Typography},
    Canvas, Color,
};

/// The head (the page's name, the search field, the kinds) and where the list begins. All of it
/// scrolls with the list (`head()` in os/studio.js puts the head into what scrolls).
pub const NAME_TOP: f32 = 60.0;
pub const FIELD_TOP: f32 = 114.0;
pub const KINDS_TOP: f32 = 182.0;
pub const LIST_TOP: f32 = 254.0;
/// The head and the rows: 12 in, 336 wide.
pub const X: f32 = 12.0;
pub const W: f32 = 336.0;
pub const ROW_H: f32 = 86.0;
pub const GAP: f32 = 4.0;
/// The kinds' container and its white tile, 4 in.
pub const KINDS_H: f32 = 56.0;
/// The capsule of a row: 36 high, 14 round its word, at least 58 wide, 16 from the row's end.
pub const PILL_H: f32 = 36.0;
const PILL_PAD: f32 = 14.0;
const PILL_MIN: f32 = 58.0;
pub const PILL_END: f32 = 16.0;
/// The capsule's grey (`.st-key`: #E2E2E2), and pressed a step deeper.
const PILL: Color = 0xFFE2E2E2;
const PILL_PRESSED: Color = 0xFFD6D6D6;
/// What filled a row while it is fetched (`.st-fill`).
pub const FILL: Color = 0xFFE4E4E4;
/// In Top a row has its place (18 in, a column of 22), then its picture's column of 34, then 12.
pub const RANK_X: f32 = 18.0;
pub const PIC_COL: f32 = 34.0;
pub const PIC: f32 = 32.0;
/// The dark key at the foot: 63 high, 12 over the bottom edge.
pub const KEY_H: f32 = 63.0;
pub const FOOT: f32 = 12.0;
/// What scrolls dissolves into the page over the 40 above the foot of its window, a seam above
/// the key (owner-store: a straight ramp from 681 to 721, the key at 725).
pub const FADE_H: f32 = 40.0;
pub const FADE_GAP: f32 = 4.0;

/// What scrolls dissolves into the page over the `h` points above `y`, evenly (owner-store
/// measures a straight ramp; `fp::studio::fade_above` eases it).
pub fn fade_above(cv: &mut Canvas, y: f32, h: f32) {
    let (y0, y1) = (fp::px(y - h), fp::px(y));
    let clip = cv.clip();
    for row in y0.max(clip.y0)..y1.min(clip.y1) {
        let a = (((row - y0) as f32 + 0.5) / (y1 - y0).max(1) as f32 * 255.0).round() as u8;
        for x in clip.x0..clip.x1 {
            cv.blend8(x, row, st::GROUND, a);
        }
    }
}

/// What has scrolled up under the status bar: the page over it, and under it a fade of `h`
/// from the page into what scrolls (so nothing stands against the system's time and charge).
pub fn fade_below(cv: &mut Canvas, y: f32, h: f32) {
    let clip = cv.clip();
    cv.fill(clip.intersect(st::rect(0.0, 0.0, 360.0, y)), st::GROUND);
    let (y0, y1) = (fp::px(y), fp::px(y + h));
    for row in y0.max(clip.y0)..y1.min(clip.y1) {
        let a = 255 - (((row - y0) as f32 + 0.5) / (y1 - y0).max(1) as f32 * 255.0).round() as u8;
        for x in clip.x0..clip.x1 {
            cv.blend8(x, row, st::GROUND, a);
        }
    }
}

/// Where the status bar ends and how far under it what scrolls dissolves.
pub const BAND: f32 = 36.0;
pub const BAND_FADE: f32 = 16.0;

/// A page's name (17/22; the reference sets -0.085 px, which its variable Inter draws as
/// wide as this static Inter does at -0.011 em).
pub fn name_style() -> Style {
    Style { tracking_em: -0.011, ..fp::t().title }
}

/// What a row says (14/20 with no tracking: `.st-item b`, `.st-name span`).
pub fn row_style() -> Style {
    Style { tracking_em: 0.0, ..st::text_style() }
}

/// The place in Top (thin figures, 26).
pub fn rank_style() -> Style {
    fp::t().readout_sm
}

/// The words of a key at the foot (15/20, -0.33 px).
fn key_style() -> Style {
    Style { size: 15.0, line: 20.0, tracking_em: -0.022, ..st::text_style() }
}

/// The plus of a key, 16 across and 1.6 thick, centred on (cx, cy).
pub fn plus(cv: &mut Canvas, cx: f32, cy: f32, ink: Color) {
    let (s, r, w) = (fp::SCALE, 7.7, 1.6 * fp::SCALE);
    cv.line((cx - r) * s, cy * s, (cx + r) * s, cy * s, w, ink);
    cv.line(cx * s, (cy - r) * s, cx * s, (cy + r) * s, w, ink);
}

/// A dark key at the foot with a plus before its word (fp-button strong with `icon="plus"`): the
/// plus in a box of 25.6, 11.2 before the word, the two centred together.
pub fn plus_key(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, h: f32, word: &str, pressed: bool) {
    cv.round_rect(st::rect(x, y, w, h), st::KEY_RADIUS * fp::SCALE, if pressed { st::KEY_PRESSED } else { st::KEY });
    let style = key_style();
    let tw = f.width(style, word);
    let left = x + (w - tw - 33.6) / 2.0;
    plus(cv, left + 12.8, y + h / 2.0, st::ON_KEY);
    f.label(cv, style, word, left + 36.8, y + (h - 20.0) / 2.0, st::ON_KEY);
}

/// The capsule of a row (Get on grey, Open in black), its right end at `right`; returns its left.
pub fn pill(cv: &mut Canvas, f: &Typography, right: f32, y: f32, word: &str, dark: bool, pressed: bool) -> f32 {
    let style = row_style();
    let w = (f.width(style, word) + 2.0 * PILL_PAD).max(PILL_MIN);
    let fill = match (dark, pressed) {
        (true, false) => st::KEY,
        (true, true) => st::KEY_PRESSED,
        (false, false) => PILL,
        (false, true) => PILL_PRESSED,
    };
    cv.round_rect(st::rect(right - w, y, w, PILL_H), PILL_H / 2.0 * fp::SCALE, fill);
    if !word.is_empty() {
        f.label_mid(cv, style, word, right - w, right, y + (PILL_H - 20.0) / 2.0, if dark { st::ON_KEY } else { INK });
    }
    right - w
}

/// How wide a capsule with `word` is, for a touch (no type at hand): Open is the wider.
pub fn pill_reach(word: &str) -> f32 {
    if word == "Open" { 64.0 } else { PILL_MIN }
}

/// How wide a capsule with `word` is.
pub fn pill_w(f: &Typography, word: &str) -> f32 {
    (f.width(row_style(), word) + 2.0 * PILL_PAD).max(PILL_MIN)
}

/// The kinds: one grey container, the chosen one a white tile 4 in that slides (`at`, a fraction
/// while it moves), its word in ink, the others in the tile's grey.
pub fn kinds(cv: &mut Canvas, f: &Typography, y: f32, names: &[&str], at: f32, chosen: usize) {
    st::tile(cv, X, y, W, KINDS_H, st::TILE);
    let cell = (W - 8.0) / names.len().max(1) as f32;
    cv.round_rect(st::rect(X + 4.0 + cell * at, y + 4.0, cell, KINDS_H - 8.0), st::KEY_RADIUS * fp::SCALE, st::GROUND);
    let style = st::text_style();
    for (i, word) in names.iter().enumerate() {
        let left = X + 4.0 + cell * i as f32;
        f.label_mid(cv, style, word, left, left + cell, y + (KINDS_H - 20.0) / 2.0, if i == chosen { INK } else { st::TILE_INK });
    }
}

/// Which kind a touch at `x` chose.
pub fn kind_at(x: f32, count: usize) -> usize {
    let cell = (W - 8.0) / count.max(1) as f32;
    (((x - X - 4.0) / cell).floor().max(0.0) as usize).min(count.saturating_sub(1))
}

/// The ink of names and words on tiles as the reference prints them (#0F0F0F).
pub const INK: Color = 0xFF0F0F0F;

/// The search field (fp-search in Studio, owner-store): 52 high in the field's grey, a magnifier
/// 5 round and 1.5 thick at 27 in, and the words 46 in, all in the tile's grey until something is
/// typed. (`fp::studio::search` prints them in an ink with alpha, which is drawn black, and its
/// magnifier is larger than the reference's.)
pub fn search(cv: &mut Canvas, f: &Typography, y: f32, placeholder: &str, text: &str) {
    cv.round_rect(st::rect(X, y, W, st::FIELD_H), st::KEY_RADIUS * fp::SCALE, st::FIELD);
    let s = fp::SCALE;
    // (the magnifier in black at 44 % on the field's grey)
    let (cx, cy, ink) = (X + 26.25, y + 24.5, 0xFF828282);
    cv.ring(cx * s, cy * s, 5.0 * s, 1.5 * s, ink);
    cv.line((cx + 4.0) * s, (cy + 4.0) * s, (cx + 7.6) * s, (cy + 7.6) * s, 1.5 * s, ink);
    let (words, ink) = if text.is_empty() { (placeholder, st::TILE_INK) } else { (text, INK) };
    fp::parts::clip(cv, f, st::text_style(), words, X + 46.0, y + 17.0, W - 60.0, ink);
}

/// The caret in the search field after what is typed.
pub fn caret(cv: &mut Canvas, f: &Typography, y: f32, text: &str) {
    let x = X + 46.0 + f.width(st::text_style(), text);
    cv.fill(st::rect(x, y + 16.0, 1.5, 22.0), st::INK);
}

/// The grey disc that clears the search field (round 42), at its right end.
pub fn clear_disc(cv: &mut Canvas, y: f32) -> (f32, f32) {
    let (cx, cy, s) = (X + W - 26.0, y + 26.0, fp::SCALE);
    cv.circle(cx * s, cy * s, 10.0 * s, 0xFFC8C8C8);
    let r = 3.6;
    cv.line((cx - r) * s, (cy - r) * s, (cx + r) * s, (cy + r) * s, 1.5 * s, st::GROUND);
    cv.line((cx - r) * s, (cy + r) * s, (cx + r) * s, (cy - r) * s, 1.5 * s, st::GROUND);
    (cx, cy)
}

// ---------------------------------------------------------------- not built yet

/// Where the parts of the page of an application not built yet stand (`.st-ask`: 48 down, 8
/// in, 24 over the foot of a box 784 high; its name, its picture in the middle of what is
/// left, a line 32 over the keys, the keys a seam apart): the keys' tops and the line's top.
pub fn ask_layout(keys: usize) -> (Vec<f32>, f32, f32) {
    let foot = 784.0 - 24.0;
    let n = keys.max(1) as f32;
    let first = foot - n * KEY_H - (n - 1.0) * GAP;
    let tops = (0..keys).map(|i| first + i as f32 * (KEY_H + GAP)).collect();
    let line = first - 32.0 - 20.0;
    // the picture: in the middle between the name's line (48 + 22) and the line
    let middle = (70.0 + line) / 2.0;
    (tops, line, middle)
}

/// The page of an application not built yet (or not designed yet: Health): "<Name> is not built
/// yet." at the top, its picture large in the middle, what to say, and the keys: the dark one
/// with the agent's ring ("Build with Violet"), and a white one under it when there is one.
/// `pressed` is which key is down. `ring_t` is the ring's time.
#[allow(clippy::too_many_arguments)]
pub fn ask_page(cv: &mut Canvas, f: &Typography, sentence: &str, picture: &str, frame: usize, line: &str, white: Option<&str>, pressed: Option<usize>, ring_t: f64) {
    st::page(cv);
    f.label_mid(cv, name_style(), sentence, 8.0, 352.0, 48.0, INK);
    let (tops, line_top, middle) = ask_layout(if white.is_some() { 2 } else { 1 });
    fp::picture(cv, picture, frame, 132.0, middle - 48.0, 96.0, (fp::Hold::Grid, fp::Hold::Grid), INK, None);
    let body = st::text_style();
    f.label_mid(cv, body, line, 8.0, 352.0, line_top, st::TILE_INK);
    ring_key(cv, f, tops[0], pressed == Some(0), ring_t);
    if let (Some(word), Some(&top)) = (white, tops.get(1)) {
        cv.round_rect(st::rect(8.0, top, 344.0, KEY_H), st::KEY_RADIUS * fp::SCALE, if pressed == Some(1) { st::PRESSED } else { st::GROUND });
        f.label_mid(cv, body, word, 8.0, 352.0, top + (KEY_H - 20.0) / 2.0, INK);
    }
}

/// The dark key "Build with Violet": the agent's ring (28) 10 before the words, centred together.
pub fn ring_key(cv: &mut Canvas, f: &Typography, y: f32, pressed: bool, t: f64) {
    cv.round_rect(st::rect(8.0, y, 344.0, KEY_H), st::KEY_RADIUS * fp::SCALE, if pressed { st::KEY_PRESSED } else { st::KEY });
    let body = st::text_style();
    let word = "Build with Violet";
    let tw = f.width(body, word);
    let left = 8.0 + (344.0 - tw - 38.0) / 2.0;
    fp::ring::draw(cv, left + 14.0, y + KEY_H / 2.0, 28.0, fp::ring::Mode::Hand, t, st::ON_KEY);
    f.label(cv, body, word, left + 38.0, y + (KEY_H - 20.0) / 2.0, st::ON_KEY);
}
