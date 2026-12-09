//! (8 Dec) Studio, the design system the owner chose for the whole phone (faceplate docs/studio.md,
//! taste/studio-os/studio.css): a white page, every surface a #F0F0F0 tile a few points apart,
//! black ink and one black key, Inter in one plain size (14/20), names 17, thin figures for the
//! few big numbers. Every Studio screen is built from these parts, measured on the design's
//! reference pictures (handoff/screens/owner-*.json). All lengths are logical points (360 × 800);
//! the canvas is in device pixels (× SCALE).
use super::{look, snap, Typography, SCALE};
use crate::{mix, Canvas, Color, Rect};

pub const GROUND: Color = 0xFFFFFFFF;
pub const TILE: Color = 0xFFF0F0F0;
pub const PRESSED: Color = 0xFFE8E8E8;
pub const CHOSEN: Color = 0xFFE0E0E0;
pub const FIELD: Color = 0xFFE8E8E8;
pub const INK: Color = 0xFF000000;
/// what a number counts, a second line that is not the point (black at 56 %, on white)
pub const SOFT: Color = 0x8F000000;
/// group names, a unit beside its figure (black at 44 %)
pub const FAINT: Color = 0x70000000;
/// the name of a tile on Home (ink 2)
pub const TILE_INK: Color = 0xFF5C5C5C;
pub const KEY: Color = 0xFF000000;
pub const KEY_PRESSED: Color = 0xFF262626;
pub const ON_KEY: Color = 0xFFFFFFFF;
/// a mission's problem (the one red), its goal (the one green)
pub const PROBLEM: Color = 0xFFB04A3C;
pub const GOAL: Color = 0xFF3D7A4E;

pub const ROW_RADIUS: f32 = 23.0;
pub const KEY_RADIUS: f32 = 19.0;
/// rows stand 8 in from the screen's edges; their words 32 in from the row's
pub const EDGE: f32 = 8.0;
pub const IN: f32 = 32.0;
pub const ROW_H: f32 = 86.0;
pub const KEY_H: f32 = 63.0;
/// (9 Dec, the owner: "the bottom padding from buttons is not the same as the left and right";
/// faceplate interactions.foot) every foot: its keys or places 12 from the screen's sides and 12
/// from its bottom; keys 4 apart, corner 19 (concentric with the screen's ~31), places 23.
pub const FOOT_SIDE: f32 = super::interactions::foot::SIDE;
pub const FOOT_BOTTOM: f32 = super::interactions::foot::BOTTOM;
pub const PLACES_H: f32 = 56.0;
pub const FIELD_H: f32 = 52.0;
/// a page's name: its line box's top
pub const NAME_TOP: f32 = 48.0;

/// Studio is the design in use (Settings: form studio).
pub fn on() -> bool {
    look().settings.studio()
}

/// The gap between tiles everywhere, in points (Settings › Design › Spacing).
pub fn gap() -> f32 {
    look().settings.spacing("seam")
}

fn d(v: f32) -> i32 {
    (v * SCALE).round() as i32
}

/// A rect in points as device pixels.
pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(d(x), d(y), d(x + w), d(y + h))
}

/// The page: white.
pub fn page(cv: &mut Canvas) {
    let r = cv.bounds();
    cv.fill(r, GROUND);
}

/// A tile (row, card, tile of a grid) with the row corner.
pub fn tile(cv: &mut Canvas, x: f32, y: f32, w: f32, h: f32, fill: Color) {
    cv.round_rect(rect(x, y, w, h), ROW_RADIUS * SCALE, fill);
}

/// The one plain size (14/20).
pub fn text_style() -> super::Style {
    super::t().body
}

/// A page's name, centred, 17/22, with its line box's top at `top` (49 on a page of its own).
pub fn name(cv: &mut Canvas, f: &Typography, text: &str, top: f32) {
    let style = super::t().title;
    let w = f.width(style, text);
    f.label(cv, style, text, ((360.0 - w) / 2.0).round(), top, INK);
}

/// Text in the plain size at (x, top), clipped to `w`.
pub fn words(cv: &mut Canvas, f: &Typography, text: &str, x: f32, top: f32, w: f32, ink: Color) {
    super::parts::clip(cv, f, text_style(), text, x, top, w, ink);
}

/// Text in the plain size centred on `cx`.
pub fn words_centred(cv: &mut Canvas, f: &Typography, text: &str, cx: f32, top: f32, ink: Color) {
    let style = text_style();
    let w = f.width(style, text);
    f.label(cv, style, text, (cx - w / 2.0).round(), top, ink);
}

/// The big thin figure of a page (Missions' points, Recorder's time, Compass' heading) with its
/// unit after it at the same size in the faint ink ("630pt"), centred, its line's top at `top`.
pub fn figure(cv: &mut Canvas, f: &Typography, value: &str, unit: &str, top: f32) {
    let style = super::Style { tracking_em: -0.01, ..super::t().readout_xl };
    let (wv, wu) = (f.width(style, value), if unit.is_empty() { 0.0 } else { f.width(style, unit) });
    let x = ((360.0 - wv - wu) / 2.0).round();
    f.label(cv, style, value, x, top, INK);
    if !unit.is_empty() {
        f.label(cv, style, unit, x + wv, top, FAINT);
    }
}

/// A group's name (faint, 32 in) and, when there is one, "See all" at its right.
pub fn group(cv: &mut Canvas, f: &Typography, text: &str, see_all: bool, top: f32) {
    words(cv, f, text, EDGE + IN, top, 220.0, FAINT);
    if see_all {
        let style = text_style();
        let w = f.width(style, "See all");
        f.label(cv, style, "See all", 360.0 - EDGE - IN - w, top, INK);
    }
}

/// A row: a tile 344 × `h` at (8, y), its first line 24 below its top, its second under it in
/// `second_ink`; the right `trail` points kept free for what stands there (a picture, a key).
#[allow(clippy::too_many_arguments)]
pub fn row(cv: &mut Canvas, f: &Typography, y: f32, h: f32, first: &str, second: &str, second_ink: Color, trail: f32, pressed: bool) {
    let w = 360.0 - 2.0 * EDGE;
    tile(cv, EDGE, y, w, h, if pressed { PRESSED } else { TILE });
    let lines = if second.is_empty() { 1.0 } else { 2.0 };
    let top = y + ((h - 20.0 * lines) / 2.0).round();
    let room = w - IN - trail - 8.0;
    words(cv, f, first, EDGE + IN, top, room, INK);
    if !second.is_empty() {
        words(cv, f, second, EDGE + IN, top + 20.0, room, second_ink);
    }
}

/// A key: the dark one (the key that does it) or a tile; its word centred, after a mark of
/// `mark` points when there is one (`draw_mark` draws it in the box given).
#[allow(clippy::too_many_arguments)]
pub fn key(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, h: f32, word: &str, dark: bool, pressed: bool, mark: f32, draw_mark: impl FnOnce(&mut Canvas, f32, f32, f32, Color)) {
    let (fill, ink) = match (dark, pressed) {
        (true, false) => (KEY, ON_KEY),
        (true, true) => (KEY_PRESSED, ON_KEY),
        (false, false) => (TILE, INK),
        (false, true) => (PRESSED, INK),
    };
    cv.round_rect(rect(x, y, w, h), KEY_RADIUS * SCALE, fill);
    let style = super::Style { size: 15.0, line: 20.0, ..text_style() };
    let tw = f.width(style, word);
    let space = if mark > 0.0 { mark + 10.0 } else { 0.0 };
    let left = (x + (w - tw - space) / 2.0).round();
    if mark > 0.0 {
        draw_mark(cv, left, y + (h - mark) / 2.0, mark, ink);
    }
    f.label(cv, style, word, left + space, y + ((h - 20.0) / 2.0).round(), ink);
}

/// The places at the foot (Missions, Leaderboard, Built …): one grey container 56 high, the
/// chosen one a white tile 4 in, sliding; `at` is where the white tile stands (0 … n − 1, a
/// fraction while it slides), `chosen` the one whose word is ink.
pub fn places(cv: &mut Canvas, f: &Typography, y: f32, names: &[&str], at: f32, chosen: usize) {
    let (x, w) = (FOOT_SIDE, 360.0 - 2.0 * FOOT_SIDE);
    tile(cv, x, y, w, PLACES_H, TILE);
    let n = names.len().max(1) as f32;
    let cell = (w - 8.0) / n;
    cv.round_rect(rect(x + 4.0 + cell * at, y + 4.0, cell, PLACES_H - 8.0), KEY_RADIUS * SCALE, GROUND);
    for (i, word) in names.iter().enumerate() {
        let style = text_style();
        let tw = f.width(style, word);
        let ink = if i == chosen { INK } else { SOFT };
        f.label(cv, style, word, (x + 4.0 + cell * i as f32 + (cell - tw) / 2.0).round(), y + ((PLACES_H - 20.0) / 2.0).round(), ink);
    }
}

/// Which place a touch at `tx` chose.
pub fn place_at(tx: f32, count: usize) -> usize {
    let cell = (360.0 - 2.0 * FOOT_SIDE - 8.0) / count.max(1) as f32;
    (((tx - FOOT_SIDE - 4.0) / cell).floor().max(0.0) as usize).min(count.saturating_sub(1))
}

/// The search field: 52 high, the field's grey, a magnifier 22 in and the words after it.
pub fn search(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, placeholder: &str, text: &str) {
    cv.round_rect(rect(x, y, w, FIELD_H), KEY_RADIUS * SCALE, FIELD);
    let (cx, cy, r) = ((x + 28.0) * SCALE, (y + FIELD_H / 2.0 - 1.5) * SCALE, 6.0 * SCALE);
    let ink = 0x80000000;
    cv.ring(cx, cy, r, 1.8 * SCALE, ink);
    cv.line(cx + r * 0.72, cy + r * 0.72, cx + r * 1.45, cy + r * 1.45, 1.8 * SCALE, ink);
    let (words_, ink) = if text.is_empty() { (placeholder, SOFT) } else { (text, INK) };
    self::words(cv, f, words_, x + 46.0, y + 16.0, w - 60.0, ink);
}

/// (9 Dec, the owner: "the edge above the Genres/Tapes still reaches into the screen as a linear
/// white gradient overlay, which sucks"; faceplate 452dbc0 `interactions.softEdge2`, os/looks.css)
/// One rule for every foot in Studio: the iPhone's soft scroll edge. What scrolls in a window whose
/// foot is at `bottom` is not washed out; over its last `HEIGHT` px it is blurred (a 6 px blur, as
/// two box passes of 15 device px each way), the blur mixed in more the nearer the foot (`CURVE` at 0,
/// 1/3, 2/3 and all of the way up), under a light tint of the ground (`TINT`). What lies under
/// `bottom` is read as the ground, so the content's own end is soft. Within the canvas's clip.
pub fn foot_edge(cv: &mut Canvas, bottom: f32) {
    use super::interactions::soft_edge2::{CURVE, HEIGHT, TINT};
    const R: i32 = 15; // device px, each box pass
    let clip = cv.clip();
    let (y0, y2) = (d(bottom - HEIGHT).max(clip.y0), d(bottom).min(clip.y1));
    if y2 <= y0 || clip.x1 <= clip.x0 {
        return;
    }
    // (9 Dec, "a random blurred square sometimes appears") the blur reads the whole width of the
    // canvas, whatever the clip: read only within a partial redraw's clip it clamped at the clip's
    // sides and differed from the rows round it, a square. It writes only within the clip.
    let (x0, x1) = (0usize, cv.w);
    let (cx0, cx1) = (clip.x0.max(0) as usize, (clip.x1.max(0) as usize).min(cv.w));
    let w = x1 - x0;
    // the source: the rows the blur reads, 2R over and under, the ground under `bottom`
    let (s0, s1) = (y0 - 2 * R, y2 + 2 * R);
    let rows = (s1 - s0) as usize;
    let mut buf = vec![[0f32; 3]; rows * w];
    for r in 0..rows {
        let y = s0 + r as i32;
        for x in 0..w {
            let c = if y >= d(bottom) || y < 0 || y >= cv.h as i32 { GROUND } else { cv.px[y as usize * cv.w + x0 + x] };
            buf[r * w + x] = [((c >> 16) & 255) as f32, ((c >> 8) & 255) as f32, (c & 255) as f32];
        }
    }
    let mut tmp = buf.clone();
    let boxh = |src: &Vec<[f32; 3]>, dst: &mut Vec<[f32; 3]>| {
        for r in 0..rows {
            let mut acc = [0f32; 3];
            let at = |x: i32| src[r * w + x.clamp(0, w as i32 - 1) as usize];
            for k in -R..=R { let p = at(k); for c in 0..3 { acc[c] += p[c]; } }
            for x in 0..w as i32 {
                for c in 0..3 { dst[r * w + x as usize][c] = acc[c] / (2 * R + 1) as f32; }
                let (a, b) = (at(x + R + 1), at(x - R));
                for c in 0..3 { acc[c] += a[c] - b[c]; }
            }
        }
    };
    let boxv = |src: &Vec<[f32; 3]>, dst: &mut Vec<[f32; 3]>| {
        for x in 0..w {
            let mut acc = [0f32; 3];
            let at = |r: i32| src[r.clamp(0, rows as i32 - 1) as usize * w + x];
            for k in -R..=R { let p = at(k); for c in 0..3 { acc[c] += p[c]; } }
            for r in 0..rows as i32 {
                for c in 0..3 { dst[r as usize * w + x][c] = acc[c] / (2 * R + 1) as f32; }
                let (a, b) = (at(r + R + 1), at(r - R));
                for c in 0..3 { acc[c] += a[c] - b[c]; }
            }
        }
    };
    boxh(&buf, &mut tmp); boxh(&tmp, &mut buf); boxv(&buf, &mut tmp); boxv(&tmp, &mut buf);
    let span = HEIGHT * super::SCALE;
    let ramp = |stops: &[f32; 4], t: f32| { // t: 0 at the foot, 1 at the top of the edge
        let u = (t * 3.0).clamp(0.0, 3.0);
        let i = (u as usize).min(2);
        stops[i] + (stops[i + 1] - stops[i]) * (u - i as f32)
    };
    let g = [((GROUND >> 16) & 255) as f32, ((GROUND >> 8) & 255) as f32, (GROUND & 255) as f32];
    for y in y0..y2 {
        let t = ((d(bottom) - y) as f32 - 0.5) / span;
        let (m, tint) = (ramp(&CURVE, t), ramp(&TINT, t));
        let r = (y - s0) as usize;
        let row = y as usize * cv.w;
        for x in cx0..cx1 {
            let c = cv.px[row + x];
            let src = [((c >> 16) & 255) as f32, ((c >> 8) & 255) as f32, (c & 255) as f32];
            let bl = buf[r * w + x];
            let mut out = 0xFF00_0000u32;
            for (k, sh) in [16u32, 8, 0].iter().enumerate() {
                let v = src[k] + (bl[k] - src[k]) * m;
                let v = v + (g[k] - v) * tint;
                out |= (v.round().clamp(0.0, 255.0) as u32) << sh;
            }
            cv.px[row + x] = out;
        }
    }
}

/// How far over the foot of what scrolls the foot's edge reaches (`foot_edge`): above it nothing
/// is touched.
pub const FOOT_EDGE: f32 = super::interactions::soft_edge2::HEIGHT;

/// A fade from the page into what stands at the foot (`fp-screen window`: no hard edge above a
/// bottom bar): the rows above `y` dissolve into white over `h` points.
pub fn fade_above(cv: &mut Canvas, y: f32, h: f32) {
    let (y0, y1) = (d(y - h), d(y));
    for row in y0.max(0)..y1.min(cv.h as i32) {
        let t = (row - y0) as f32 / (y1 - y0).max(1) as f32;
        let a = (t * 255.0) as u8; // linear, as the design's mask
        for x in 0..cv.w as i32 {
            cv.blend8(x, row, GROUND, a);
        }
    }
    let r = Rect::new(0, y1, cv.w as i32, cv.h as i32);
    let _ = r;
}

/// A black disc with a white tick (what is done).
pub fn check(cv: &mut Canvas, cx: f32, cy: f32) {
    cv.circle(cx * SCALE, cy * SCALE, 22.0 * SCALE, KEY);
    let (s, w) = (SCALE, 1.6 * SCALE);
    cv.line((cx - 6.0) * s, cy * s + 0.5 * s, (cx - 2.0) * s, (cy + 4.0) * s, w, ON_KEY);
    cv.line((cx - 2.0) * s, (cy + 4.0) * s, (cx + 6.5) * s, (cy - 4.5) * s, w, ON_KEY);
}

/// A round key 44 across (back, a tool): grey, its picture in ink.
pub fn round_key(cv: &mut Canvas, x: f32, y: f32, pressed: bool) {
    cv.circle((x + 22.0) * SCALE, (y + 22.0) * SCALE, 22.0 * SCALE, if pressed { PRESSED } else { TILE });
}

/// Ink at a share between the tile's name grey and black (Home's pictures in Studio).
pub fn picture_ink() -> Color {
    mix(TILE_INK, INK, 0.5)
}

/// A whole-device-pixel position for a part carried by a spring.
pub fn at(v: f32) -> f32 {
    snap(v)
}

// ---------------------------------------------------------------- the slider

/// (9 Dec, faceplate 8332971, the owner: "redesign the sliders: Sound and touch, the display
/// brightness, the volume, all of that is in our old design") Studio's slider, after iOS's Control
/// Center slider in the places' language (interactions.studioSlider; src/components/slider.js in
/// Studio's form; reference owner-settings-display, owner-settings-sound, owner-settings-display-held):
/// the container 56 high and 23 round in the tiles' grey; inside it, 4 in, the fill in black (the
/// one dark, as a switch that is on), 19 round, never narrower than the 48 disc that carries the
/// picture (20, white, 18 in, following the value); the value at the right, 22 from the end, in the
/// second ink over the track and white where the fill runs under it. No thumb: the fill's end is
/// what the finger moves, by its travel. `held` (0 to 1, on the press spring) greys the container
/// to the finger's grey and grows it 4 in height, half above and half below; `stretch` (logical px,
/// signed: past the right end positive) lengthens it toward the pull and thins it by up to 3.
#[allow(clippy::too_many_arguments)]
pub fn slider(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, share: f32, value: &str, glyph: Option<&str>, held: f32, stretch: f32) {
    use super::interactions::studio_slider as sl;
    let held = held.clamp(0.0, 1.0);
    let pull = stretch.clamp(-sl::stretch::MOST, sl::stretch::MOST);
    let thin = pull.abs() / sl::stretch::MOST * sl::stretch::THIN;
    let grow = held * sl::held::GROW - thin;
    let (bx, by, bw, bh) = (x + pull.min(0.0), y - grow / 2.0, w + pull.abs(), sl::HEIGHT + grow);
    cv.round_rect(rect(bx, by, bw, bh), sl::CORNER * SCALE, mix(TILE, PRESSED, held));
    // the fill: from 4 in to 52 + share of what is left, 4 from the top and the foot
    let fill_w = sl::LEAST + share.clamp(0.0, 1.0) * (bw - 2.0 * sl::INSET - sl::LEAST);
    let fill = rect(bx + sl::INSET, by + sl::INSET, fill_w, bh - 2.0 * sl::INSET);
    cv.round_rect(fill, sl::FILL_CORNER * SCALE, KEY);
    if let Some(name) = glyph {
        super::icon(cv, name, bx + sl::INSET + (sl::LEAST - sl::ICON) / 2.0, by + (bh - sl::ICON) / 2.0, sl::ICON, ON_KEY);
    }
    // the value: in the second ink over the track, white over the fill
    let style = text_style();
    let vw = f.width(style, value);
    let (vx, vy) = (bx + bw - sl::VALUE_IN - vw, (by + (bh - 20.0) / 2.0).round());
    let clip = cv.clip();
    let edge = super::px(bx + sl::INSET + fill_w);
    cv.set_clip(clip.intersect(Rect::new(edge, clip.y0, clip.x1, clip.y1)));
    f.label(cv, style, value, vx, vy, SOFT);
    cv.set_clip(clip.intersect(Rect::new(clip.x0, clip.y0, edge, clip.y1)));
    f.label(cv, style, value, vx, vy, ON_KEY);
    cv.set_clip(clip);
}

/// The stretch of a slider pulled `over` px past an end (signed): most · (1 − e^(−|over| / reach)).
pub fn slider_stretch(over: f32) -> f32 {
    use super::interactions::studio_slider::stretch as s;
    over.signum() * s::MOST * (1.0 - (-over.abs() / s::REACH).exp())
}
