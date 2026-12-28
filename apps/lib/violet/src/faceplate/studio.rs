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
/// What lies in a tile (a pill at a row's end), and under a finger.
pub const PILL: Color = 0xFFDFDFDF;
pub const PILL_DOWN: Color = 0xFFCFCFCF;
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

// ---- the rules of room (version 22; docs/design/os-store/v22.md, "Containers", says why). One set for the whole phone, on a grid of 4.

/// From the glass to what scrolls with a page: tiles, fields, keys between them.
pub const EDGE: f32 = 8.0;
/// In a tile: words, and what one sees of a sign, begin so far from its side, and end so far from the other. (27 December, the owner: "a bit more padding". 20 in the stores and 32 in
/// Missions before.)
pub const IN: f32 = 24.0;
/// So on a page every line begins here, also what stands on the page itself: the name of a group, a paragraph.
pub const COLUMN: f32 = EDGE + IN;
/// Between a sign and its words.
pub const BESIDE: f32 = 16.0;
/// Row height for the existing Store, Missions, Compass and My Violet pages.
pub const ROW_H: f32 = 86.0;
/// Two 20-point lines with 20 points of space above and below on the new grid.
pub const GRID_ROW_H: f32 = 2.0 * 20.0 + 2.0 * END;
pub const LINE_H: f32 = 64.0;
/// What ends a row, a pill of 40 or a switch, has as much room to the row's end as over and under it.
pub const END: f32 = 20.0;
/// From one group to the name of the next, from that to what it is the name of, and between the tiles of one group.
pub const APART: f32 = 32.0;
pub const UNDER: f32 = 12.0;
pub const GAP: f32 = 4.0;
/// Two keys side by side.
pub const KEYS_APART: f32 = 8.0;
/// The head of a page: round keys 44 across, 12 from the glass and 8 clear of the line of the time; its name in one line with their middle; what scrolls begins 24 under them.
pub const HEAD_TOP: f32 = 44.0;
pub const HEAD_KEY: f32 = 44.0;
pub const HEAD_END: f32 = HEAD_TOP + HEAD_KEY;
pub const NAME_TOP: f32 = HEAD_TOP + 11.0;
pub const BELOW: f32 = HEAD_END + 24.0;
/// The one large figure of a page: its line, 4, what it counts; what follows is `APART` under that.
pub const FIGURE_H: f32 = 64.0 + 4.0 + 20.0;
pub const FIGURE_END: f32 = BELOW + FIGURE_H + APART;
/// A field one searches in: a capsule, as high as the bar at the foot. What follows is 12 under it.
pub const SEARCH_H: f32 = 56.0;

pub const KEY_H: f32 = 63.0;
/// (9 Dec, the owner: "the bottom padding from buttons is not the same as the left and right";
/// faceplate interactions.foot) every foot: its keys or places 12 from the screen's sides and 12
/// from its bottom.
pub const FOOT_SIDE: f32 = super::interactions::foot::SIDE;
pub const FOOT_BOTTOM: f32 = super::interactions::foot::BOTTOM;
/// (24 Dec, the owner: "it has not uniform paddings to the left, to the bottom left and right ... look at Apple")
/// How round the glass looks at its corners, and what follows from it: whatever stands inside something has its corner
/// less the gap between them, and the same curve (crate::corner). A pop-up floats POP_IN from the left, the right and
/// below; its keys POP_IN inside it; the foot FOOT_SIDE from all three.
pub const GLASS: f32 = 39.0;
pub const POP_IN: f32 = 8.0;
pub const POP_CORNER: f32 = GLASS - POP_IN;
pub const POP_KEY_CORNER: f32 = POP_CORNER - POP_IN;
pub const FOOT_CORNER: f32 = GLASS - FOOT_SIDE;
pub const PLACES_H: f32 = 56.0;
pub const FIELD_H: f32 = 52.0;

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
    cv.soft_rect(rect(x, y, w, h), ROW_RADIUS * SCALE, fill);
}

/// A box whose corners bend softly and look as round as `corner`.
#[allow(clippy::too_many_arguments)]
pub fn soft(cv: &mut Canvas, x: f32, y: f32, w: f32, h: f32, corner: f32, fill: Color) {
    cv.soft_rect(rect(x, y, w, h), corner * SCALE, fill);
}

/// A key at the foot of a page or in a pop-up: `corner` is FOOT_CORNER or POP_KEY_CORNER.
#[allow(clippy::too_many_arguments)]
pub fn soft_key(cv: &mut Canvas, x: f32, y: f32, w: f32, h: f32, corner: f32, fill: Color) {
    let n = if corner * crate::corner::stretch(crate::corner::CURVE) * 2.0 > h { crate::corner::KEY_CURVE } else { crate::corner::CURVE };
    cv.soft_rect_in(rect(x, y, w, h), corner * SCALE, n, fill);
}

/// A pop-up `h` high: it floats, `lift` (0 to 1) of the way up from under the screen's foot. Its top.
pub fn pop(cv: &mut Canvas, h: f32, lift: f32, fill: Color) -> f32 {
    let top = 800.0 - (POP_IN + h) * lift.clamp(0.0, 1.2);
    soft(cv, POP_IN, top, 360.0 - 2.0 * POP_IN, h, POP_CORNER, fill);
    top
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
pub fn row(cv: &mut Canvas, f: &Typography, y: f32, h: f32, first: &str, second: &str, second_ink: Color, trail: f32, pressed: impl Into<f32>) {
    let w = 360.0 - 2.0 * EDGE;
    tile(cv, EDGE, y, w, h, pressed_fill(TILE, PRESSED, pressed));
    let lines = if second.is_empty() { 1.0 } else { 2.0 };
    let top = y + ((h - 20.0 * lines) / 2.0).round();
    let room = w - IN - trail - 8.0;
    words(cv, f, first, EDGE + IN, top, room, INK);
    if !second.is_empty() {
        words(cv, f, second, EDGE + IN, top + 20.0, room, second_ink);
    }
}

/// A key: the dark one (the key that does it) or a tile; its word centred, with Violet's ring before it where `mark` is over nothing (`draw_mark` draws it in the box given: it is seen as wide as
/// ring.rs `in_key` counts it, and the two stand in the middle together).
#[allow(clippy::too_many_arguments)]
pub fn key(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, h: f32, word: &str, dark: bool, pressed: impl Into<f32>, mark: f32, draw_mark: impl FnOnce(&mut Canvas, f32, f32, f32, Color)) {
    let (fill, ink) = if dark { (pressed_fill(KEY, KEY_PRESSED, pressed), ON_KEY) } else { (pressed_fill(TILE, PRESSED, pressed), INK) };
    cv.round_rect(rect(x, y, w, h), KEY_RADIUS * SCALE, fill);
    let style = super::Style { size: 15.0, line: 20.0, ..text_style() };
    let tw = f.width(style, word);
    let mut left = (x + (w - tw) / 2.0).round();
    if mark > 0.0 {
        let (ring, word) = super::ring::in_key(x, w, tw);
        let side = super::ring::KEY_BOX;
        draw_mark(cv, ring - side / 2.0, y + (h - side) / 2.0, side, ink);
        left = word;
    }
    f.label(cv, style, word, left, y + ((h - 20.0) / 2.0).round(), ink);
}

/// The tile under the chosen one of a bar: white on the grey, and on a dark page the lighter of the two as well.
pub fn thumb(cv: &Canvas) -> Color {
    if cv.is_dark() { crate::dusk::own(super::dark::DOWN) } else { GROUND }
}

/// The places at the foot (Missions, Leaderboard, Built …): one grey container 56 high, the
/// chosen one a white tile 4 in, sliding; `at` is where the white tile stands (0 … n − 1, a
/// fraction while it slides), `chosen` the one whose word is ink.
pub fn places(cv: &mut Canvas, f: &Typography, y: f32, names: &[&str], at: f32, chosen: usize) {
    let (x, w) = (FOOT_SIDE, 360.0 - 2.0 * FOOT_SIDE);
    tile(cv, x, y, w, PLACES_H, TILE);
    let n = names.len().max(1) as f32;
    let cell = (w - 8.0) / n;
    cv.round_rect(rect(x + 4.0 + cell * at, y + 4.0, cell, PLACES_H - 8.0), KEY_RADIUS * SCALE, thumb(cv));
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

/// (9 Dec, evening, items 40, 23 and 8; the owner: "a white background edge, then a gradient that
/// blurs only very slightly … we still got the hard edge. What I want: the Leaderboard/Built thing at
/// the bottom, and below that a progressive blur or a progressive fade … look at Apple"; faceplate
/// 3b48da0 interactions.scrollEdge, os/scrolledge.js) THE SCROLL EDGE, iOS 27's soft scroll edge.
/// What scrolls runs on under the foot to the screen's bottom edge (an application draws it there,
/// unclipped by its foot) and the places, the player and the keys float over it, nothing behind
/// them. Over the last of it the page's ground comes in along iOS's own profile
/// (`scroll_edge::foot::CURVE`, flat where it begins and where it is whole: no row shows either), by `k`
/// (0 when nothing more is under it: `foot_share`). A blend a pixel, no blur; within the canvas's clip.
/// Draw it after what scrolls and before the foot. (25 December, the owner, of the canvas' 233 and 236: "this
/// weird white edge around them … ugly"; "in terms of the fade at the bottom 234 looks fine": from
/// `FOOT_EDGE` over `top`, the top of the highest thing at the foot, to `FOOT_DEEP` below it. So the page is
/// still half there where the bar lies on it, no strip of ground stands over the bar, and none round it.)
/// (27 December: there is one at the head as well: faceplate/edges.rs. A page says both at once there, before what scrolls is drawn; this is the foot alone, after it.)
pub fn foot_edge(cv: &mut Canvas, top: f32, k: f32) {
    super::edges::Page::new().foot_there(top, k).over(cv);
}
/// The same, the ground whole `deep` under the top of what stands there. (With a keyboard up the page ends at the field over it:
/// half of it still there, the black frame of a phone stood in the field's round corners as a grey line.)
pub fn foot_edge_down(cv: &mut Canvas, top: f32, deep: f32, k: f32) {
    foot_edge_between(cv, top - FOOT_EDGE, top + deep, k);
    if k > 0.0 {
        let r = Rect::new(0, d(top + deep), cv.w as i32, cv.h as i32);
        ground_band(cv, r.y0 as f32 / SCALE, r.y1 as f32 / SCALE, &[(0.0, 1.0), (1.0, 1.0)], k);
    }
}

/// The foot's edge over a view that cannot run on under its foot (a web page that ends at the
/// bar): the same profile from `from` to `to`, the ground full at `to`.
pub fn foot_edge_between(cv: &mut Canvas, from: f32, to: f32, k: f32) {
    use super::interactions::scroll_edge::foot::{CURVE, DEPTH};
    ground_band(cv, from, to, &CURVE, DEPTH * k);
}

/// How much of the foot's edge shows for a page scrolled `off` of `max`: only while something is
/// under it, coming in over `scroll_edge::APPEARS` of scrolling. (25 December, the owner: "the top white
/// edge is bad … I want free flow": at the head there is none any more; a page runs to the glass.
/// Since the 27th there is one again, short and never whole: faceplate/edges.rs.)
pub fn foot_share(off: f32, max: f32) -> f32 {
    ((max - off) / super::interactions::scroll_edge::APPEARS).clamp(0.0, 1.0)
}

/// The share of the ground at `u` along a curve of stops, straight lines between them.
pub fn edge_share(curve: &[(f32, f32)], u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    for w in curve.windows(2) {
        let ((a, va), (b, vb)) = (w[0], w[1]);
        if u <= b {
            return va + (vb - va) * (u - a) / (b - a).max(1e-6);
        }
    }
    curve.last().map_or(0.0, |c| c.1)
}

/// The ground laid over the rows from `from` (u = 0, logical) to `to` (u = 1, the edge), a row's
/// share `depth` × the curve at its middle; within the clip.
fn ground_band(cv: &mut Canvas, from: f32, to: f32, curve: &[(f32, f32)], depth: f32) {
    if depth <= 0.0 {
        return;
    }
    let clip = cv.clip();
    let (a, b) = (from * SCALE, to * SCALE);
    let (y0, y1) = ((a.min(b).floor() as i32).max(clip.y0).max(0), (a.max(b).ceil() as i32).min(clip.y1).min(cv.h as i32));
    let (x0, x1) = (clip.x0.max(0) as usize, (clip.x1.max(0) as usize).min(cv.w));
    if y1 <= y0 || x1 <= x0 {
        return;
    }
    let ground = cv.toned(GROUND);
    let g = [((ground >> 16) & 255) as i32, ((ground >> 8) & 255) as i32, (ground & 255) as i32];
    for y in y0..y1 {
        let u = (y as f32 + 0.5 - a) / (b - a);
        let w = (depth * edge_share(curve, u) * 256.0).round() as i32;
        if w <= 0 {
            continue;
        }
        let row = &mut cv.px[y as usize * cv.w + x0..y as usize * cv.w + x1];
        if w >= 256 {
            row.fill(ground);
            continue;
        }
        for p in row.iter_mut() {
            let c = *p;
            let (r, gg, bb) = (((c >> 16) & 255) as i32, ((c >> 8) & 255) as i32, (c & 255) as i32);
            let r = r + (((g[0] - r) * w) >> 8);
            let gg = gg + (((g[1] - gg) * w) >> 8);
            let bb = bb + (((g[2] - bb) * w) >> 8);
            *p = 0xFF00_0000 | ((r as u32) << 16) | ((gg as u32) << 8) | bb as u32;
        }
    }
}

/// How far over the top of the foot its edge reaches (`foot_edge`): above it nothing is touched; and where the ground is
/// whole, behind the bar.
pub const FOOT_EDGE: f32 = 36.0;
pub const FOOT_DEEP: f32 = 39.0;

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
pub fn round_key(cv: &mut Canvas, x: f32, y: f32, pressed: impl Into<f32>) {
    cv.circle((x + 22.0) * SCALE, (y + 22.0) * SCALE, 22.0 * SCALE, pressed_fill(TILE, PRESSED, pressed));
}

/// (9 Dec, item 38; faceplate 3b48da0 interactions.press) A part's fill under a finger: `pressed`
/// is held or not (a bool), or how much of its press still shows as it fades back
/// (`parts::Presses::tone`, `parts::Fading::tone`: all of it at once, back over 0.25 s).
pub fn pressed_fill(rest: Color, pressed: Color, tone: impl Into<f32>) -> Color {
    super::parts::toned(rest, pressed, tone.into())
}

/// A switch: a slot of 50 by 30 with a round knob, its right end at `right` and its middle at `mid`; `on` 0 to 1 while the knob goes, `held` how far it gives
/// under a finger. In the colours of the slot, of the slot that is on, and of the knob in each.
pub const SWITCH: f32 = 50.0;
#[allow(clippy::too_many_arguments)]
pub fn switch(cv: &mut Canvas, right: f32, mid: f32, on: f32, held: f32, [slot, full, knob, lit]: [Color; 4]) {
    let on = on.clamp(0.0, 1.0);
    let (x, y) = (right - SWITCH, mid - 15.0);
    let between = |a: Color, b: Color| a & 0xFF00_0000 | mix(a, b, on) & 0xFF_FFFF;
    cv.round_rect(rect(x, y, SWITCH, 30.0), 15.0 * SCALE, between(slot, full));
    let wide = 24.0 + 5.0 * held.clamp(0.0, 1.0);
    cv.round_rect(rect(x + 3.0 + (SWITCH - 6.0 - wide) * on, y + 3.0, wide, 24.0), 12.0 * SCALE, between(knob, lit));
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The column down a page of black under the foot's edge, at full strength.
    fn column() -> Vec<u32> {
        let mut cv = Canvas::new(720, 1600);
        cv.fill(Rect::new(0, 0, 720, 1600), INK);
        foot_edge(&mut cv, 732.0, 1.0); // the places' top
        (0..1600).map(|y| cv.px[y * 720 + 360] & 255).collect()
    }

    /// (items 40 and 8: "no hard edge") On black, the worst case, no row of the scroll edge stands
    /// out from its neighbours: the ground comes in by at most a few levels a device row, and the
    /// rows where an edge begins differ from the untouched page by at most one level.
    #[test]
    fn scroll_edges_have_no_line() {
        let foot = column();
        let start = (super::super::edges::Page::new().foot_there(732.0, 1.0).clear().1 * SCALE) as usize;
        assert!(foot[..start].iter().all(|&v| v == 0), "nothing above the edge is touched");
        assert!(foot[start] <= 1 && foot[start + 1] <= 1, "where the foot's edge begins: {:?}", &foot[start..start + 4]);
        // four fifths of the page are still there where the bar begins, and at the glass a tenth
        let at = |y: f32| foot[(y * SCALE) as usize];
        assert!((36..=54).contains(&at(732.0)) && (215..=230).contains(&at(771.0)) && (226..=231).contains(&foot[1599]), "{} {} {}", at(732.0), at(771.0), foot[1599]);
        let steps = foot.windows(2).map(|w| w[1] as i32 - w[0] as i32).collect::<Vec<_>>();
        assert!(steps.iter().all(|&s| (0..=5).contains(&s)), "the foot rises smoothly: {:?}", steps.iter().max());
        // the slope itself never jumps (a jump in slope is the line the eye finds in a gradient)
        let bends = steps.windows(9).map(|w| (w[8] - w[0]).abs()).max().unwrap();
        assert!(bends <= 2, "the foot's slope bends softly: {bends}");
    }

    /// The foot's edge shows only while something is under it, and comes in over `APPEARS` of scrolling.
    #[test]
    fn the_foot_s_edge_shows_only_with_something_under_it() {
        assert_eq!((foot_share(0.0, 400.0), foot_share(400.0, 400.0), foot_share(388.0, 400.0)), (1.0, 0.0, 0.5));
        assert_eq!((foot_share(0.0, 0.0), foot_share(430.0, 400.0)), (0.0, 0.0)); // pulled past the end
    }
}

// Shared by apps that still draw a top fade.
pub fn head_edge(cv: &mut Canvas, top: f32, height: f32, k: f32) {
    use super::interactions::scroll_edge::head::{CURVE, DEPTH};
    ground_band(cv, top + height, top, &CURVE, DEPTH * k);
}

/// The head's edge where what scrolls is first seen, `reach` down the screen: under the status
/// band alone (a page that scrolls as one) it runs on to `HEAD_EDGE`; under a pinned head (a name,
/// a search field, a back key) `scroll_edge::head::UNDER` past its foot. Full at `reach`, so the
/// cut there is never seen.
pub fn head_edge_at(cv: &mut Canvas, reach: f32, k: f32) {
    use super::interactions::scroll_edge::head::{HEIGHT, UNDER};
    head_edge(cv, reach, if reach < HEIGHT - UNDER { HEIGHT - reach } else { UNDER }, k);
}

/// How much each edge shows for a page scrolled `off` of `max`: (the head's, the foot's). An edge
/// shows only while something is under it, coming in over `scroll_edge::APPEARS` of scrolling.
pub fn edges(off: f32, max: f32) -> (f32, f32) {
    use super::interactions::scroll_edge::APPEARS;
    ((off / APPEARS).clamp(0.0, 1.0), ((max - off) / APPEARS).clamp(0.0, 1.0))
}

pub const HEAD_EDGE: f32 = super::interactions::scroll_edge::head::HEIGHT;
pub fn round_key_over(cv: &mut Canvas, x: f32, y: f32, pressed: impl Into<f32>, over: f32) {
    let over = over.clamp(0.0, 1.0);
    if over > 0.0 {
        cv.circle((x + 22.0) * SCALE, (y + 22.0) * SCALE, 23.0 * SCALE, mix(GROUND, mix(GROUND, INK, 0.08), over));
    }
    cv.circle((x + 22.0) * SCALE, (y + 22.0) * SCALE, 22.0 * SCALE, pressed_fill(mix(TILE, GROUND, over), PRESSED, pressed));
}
