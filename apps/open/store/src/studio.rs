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

/// The head (the page's name, the search field) of a list opened from the first page. All of it
/// scrolls with the list (`head()` in os/studio.js puts the head into what scrolls). (9 Dec: the
/// row of six kinds under the field is gone from Studio: the first page is mix.)
pub const NAME_TOP: f32 = 60.0;
pub const FIELD_TOP: f32 = 114.0;
/// Where the kinds stood under the field (Notes' list begins there: notes/src/main.rs).
pub const KINDS_TOP: f32 = 182.0;
/// The head and the rows: 12 in, 336 wide.
pub const X: f32 = 12.0;
pub const W: f32 = 336.0;
pub const ROW_H: f32 = 86.0;
pub const GAP: f32 = 4.0;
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
/// The foot of what scrolls stands a seam above the key.
pub const FADE_GAP: f32 = 4.0;

/// What scrolls dissolves into the page above `y`, the foot of its window, by the one rule of
/// every foot (fp::studio::foot_edge, faceplate e5e53c9: whole until 28 over it, faded over 16,
/// the last 12 plain). Before: an even ramp over the 40 above it.
pub fn fade_above(cv: &mut Canvas, y: f32) {
    fp::studio::foot_edge(cv, y);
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
    f.label_mid(cv, name_style(), sentence, 8.0, 352.0, 60.0, INK); // (9 Dec, the owner: every first page's name at the Recorder's and Notes' height; faceplate c77c259 interactions.studioTitle)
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

// ---------------------------------------------------------------- the first page: mix

/// (9 Dec, faceplate 7858068: store.js `alt('mix')`, `row()`, `yoursStrip()`, `.sx*`; reference
/// owner-store-mix, owner-store-mix-games) The Store's first page as count and index together:
/// the number of applications the Store lists as the page's figure, the search field, Yours (one
/// tile of their pictures), Most fetched (its first three rows), the switch of four kinds and
/// every application of the chosen kind as its own row at the list's size.
///
/// The figure's line (64 thin) and what it counts (14/20 in the tile's grey) under it.
pub const FIGURE_TOP: f32 = 130.0;
pub const COUNTS_TOP: f32 = 200.0;
/// The search field under the figure, and where what follows it begins (12 under the field's
/// head, 16 of the display's gap: `.st-head-search` and `fp-display`).
pub const MIX_FIELD_TOP: f32 = 276.0;
pub const BELOW_FIELD: f32 = 28.0;
/// A group's name (`.sx-group`): 20 in from the tiles (32 from the screen's edge), 20 above it,
/// 8 under it; the column's gap (`.sx`) 4 between everything.
pub const GROUP_IN: f32 = 20.0;
pub const GROUP_ABOVE: f32 = 20.0;
pub const GROUP_BELOW: f32 = 8.0;
pub const LINE: f32 = 20.0;
/// Yours: one tile 86 high, up to five pictures 32 across, 10 apart, 20 in; "See all" at its end.
pub const YOURS_H: f32 = 86.0;
pub const YOURS_SHOWN: usize = 5;
const YOURS_PICS_GAP: f32 = 10.0;
/// The switch of four (`.sx-seg.sx-seg4`): 4 in, keys 44 high and 23 round in a container 27
/// round, 20 above it and 4 under it.
pub const SWITCH_H: f32 = 52.0;
pub const SWITCH_ABOVE: f32 = 20.0;
pub const SWITCH_BELOW: f32 = 4.0;
const SWITCH_RADIUS: f32 = 27.0;
const SWITCH_KEY: f32 = 44.0;
const SWITCH_KEY_RADIUS: f32 = 23.0;
pub const SWITCH: [&str; 4] = ["All", "Games", "Tools", "Media"]; // (9 Dec, the owner: "not Everything but All")
/// How many of the most fetched stand on the first page.
pub const MOST: usize = 3;
/// What the page leaves under its last row (`.sx` padding-bottom).
pub const MIX_FOOT: f32 = 24.0;
/// The tile Yours is pressed: a step deeper (`.sx-yours:active`).
pub const PRESSED: Color = 0xFFE8E8E8;

/// Where the parts of the first page stand, from its top (before it is scrolled): the names of
/// Yours and of Most fetched, the tile Yours, the first of the most fetched, the switch, and the
/// first row of the chosen kind. `most` is how many of the most fetched there are (3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mix {
    pub yours_name: f32,
    pub yours: f32,
    pub most_name: f32,
    pub most: f32,
    pub switch: f32,
    pub list: f32,
}

pub fn mix(most: usize) -> Mix {
    let yours_name = FIELD_TOP + fp::studio::FIELD_H + BELOW_FIELD; // (9 Dec: no figure, the field under the name)
    let yours = yours_name + LINE + GROUP_BELOW + GAP;
    let most_name = yours + YOURS_H + GAP + GROUP_ABOVE;
    let rows = most_name + LINE + GROUP_BELOW + GAP;
    let after = rows + most as f32 * (ROW_H + GAP);
    let switch = after + SWITCH_ABOVE;
    Mix { yours_name, yours, most_name, most: rows, switch, list: switch + SWITCH_H + GAP + SWITCH_BELOW }
}

/// The page's figure and what it counts, centred.
pub fn figure(cv: &mut Canvas, f: &Typography, value: &str, counts: &str, lift: f32) {
    let style = Style { tracking_em: -0.01, ..fp::t().readout_xl };
    f.label_mid(cv, style, value, 0.0, 360.0, FIGURE_TOP - lift, INK);
    f.label_mid(cv, st::text_style(), counts, 0.0, 360.0, COUNTS_TOP - lift, st::TILE_INK);
}

/// A group's name in the soft ink and, at its right, its count (soft) or "See all" (black).
pub fn group(cv: &mut Canvas, f: &Typography, name: &str, right: &str, see_all: bool, top: f32) {
    let style = st::text_style();
    f.label(cv, style, name, X + GROUP_IN, top, st::FAINT);
    let w = f.width(style, right);
    f.label(cv, style, right, X + W - GROUP_IN - w, top, if see_all { st::INK } else { st::FAINT });
}

/// Whether a touch at (x, y) is on a group's "See all" (its line, and room round it to be touched).
pub fn see_all_hit(x: f32, y: f32, top: f32) -> bool {
    x >= X + W - GROUP_IN - 80.0 && (top - 12.0..top + LINE + 8.0).contains(&y)
}

/// Yours: one tile, the pictures of your applications side by side (drawn by `picture`), and at
/// its end "See all", or how many more there are.
pub fn yours(cv: &mut Canvas, f: &Typography, y: f32, pictures: &[String], pressed: bool, mut picture: impl FnMut(&mut Canvas, &str, f32, f32)) {
    st::tile(cv, X, y, W, YOURS_H, if pressed { PRESSED } else { st::TILE });
    for (i, name) in pictures.iter().take(YOURS_SHOWN).enumerate() {
        picture(cv, name, X + GROUP_IN + i as f32 * (PIC + YOURS_PICS_GAP), y + (YOURS_H - PIC) / 2.0);
    }
    let more = if pictures.len() > YOURS_SHOWN { format!("+{}", pictures.len() - YOURS_SHOWN) } else { "See all".into() };
    let style = st::text_style();
    let w = f.width(style, &more);
    f.label(cv, style, &more, X + W - GROUP_IN - w, y + (YOURS_H - LINE) / 2.0, st::SOFT);
}

/// The switch of four kinds: the grey container, the chosen key white, its word black, the
/// others' in the soft ink.
pub fn switch(cv: &mut Canvas, f: &Typography, y: f32, chosen: usize) {
    let s = fp::SCALE;
    cv.round_rect(st::rect(X, y, W, SWITCH_H), SWITCH_RADIUS * s, st::TILE);
    let cell = switch_cell();
    let style = st::text_style();
    for (i, word) in SWITCH.iter().enumerate() {
        let left = X + 4.0 + i as f32 * (cell + GAP);
        if i == chosen {
            cv.round_rect(st::rect(left, y + 4.0, cell, SWITCH_KEY), SWITCH_KEY_RADIUS * s, st::GROUND);
        }
        f.label_mid(cv, style, word, left, left + cell, y + 4.0 + (SWITCH_KEY - LINE) / 2.0, if i == chosen { st::INK } else { st::SOFT });
    }
}

fn switch_cell() -> f32 {
    (W - 8.0 - 3.0 * GAP) / SWITCH.len() as f32
}

/// Which of the four a touch at `x` chose.
pub fn switch_at(x: f32) -> usize {
    (((x - X - 4.0 + GAP / 2.0) / (switch_cell() + GAP)).floor().max(0.0) as usize).min(SWITCH.len() - 1)
}

/// The line that leads back from a list opened from the first page (`.sx-back`): a chevron 8 × 13
/// and the list's name, 20 in; 12 under it.
pub const BACK_H: f32 = LINE + 12.0 + GAP;

pub fn back(cv: &mut Canvas, f: &Typography, y: f32, name: &str) {
    let s = fp::SCALE;
    let (x, top) = (X + GROUP_IN, y + (LINE - 13.0) / 2.0);
    // (the design's path M8 2 2 8l6 6 in a box of 10 × 16, drawn 8 × 13, 1.6 thick)
    let (kx, ky) = (0.8, 13.0 / 16.0);
    let p = |px: f32, py: f32| ((x + px * kx) * s, (top + py * ky) * s);
    let (a, b, c) = (p(8.0, 2.0), p(2.0, 8.0), p(8.0, 14.0));
    cv.line(a.0, a.1, b.0, b.1, 1.6 * s, INK);
    cv.line(b.0, b.1, c.0, c.1, 1.6 * s, INK);
    f.label(cv, st::text_style(), name, x + 16.0, y, INK);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// owner-store-mix: Yours' name 356 (its text 357), its tile 388, Most fetched 498, its rows
    /// 530 · 620 · 710; owner-store-mix-games: the switch 52 high, its first row 60 under its top.
    #[test]
    fn the_first_page_stands_where_the_design_measures_it() {
        // (it reads the look: held, as every test that does, so its first read never puts the stored
        // look in place under a test of the Arcade that has worn its own)
        let _look = violet::faceplate::look::hold_worn();
        // (9 Dec: no figure, so all of it 162 higher: the field at 114, as every first page)
        assert_eq!(mix(3), Mix { yours_name: 194.0, yours: 226.0, most_name: 336.0, most: 368.0, switch: 658.0, list: 718.0 });
        // the switch's keys: 79 wide, 4 apart, 4 in (Games at 99 in owner-store-mix-games)
        assert_eq!([55.0, 138.0, 221.0, 304.0].map(switch_at), [0, 1, 2, 3]);
        assert_eq!(X + 4.0 + switch_cell() + GAP, 99.0);
        assert!(see_all_hit(300.0, 346.0, 336.0) && !see_all_hit(100.0, 346.0, 336.0) && !see_all_hit(300.0, 378.0, 336.0));
    }
}
