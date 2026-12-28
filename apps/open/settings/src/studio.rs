//! What Settings is made of in Studio, the design the owner's phone wears (companion/mac/taste/os-store: 850 to 856, and 670 for the first page; docs/design/os-store/v22.md for the
//! rules of room, settings.md for what stands where and why). Its measures are the phone's own (faceplate::studio): boxes 8 in from the glass, 4 apart, 64 high and 80 with a second
//! line, 23 round, their words and what one sees of a sign 24 in, 16 between the two; a soft name 32 under the group before it and 12 above its boxes. What ends a row (a
//! value, a check, an arrow, a switch) ends 24 in, where words do, so that all of them stand under each other; a pill lies in the bend of its box and has as much room there
//! as over and under it. What scrolls goes softly out of sight at both ends (faceplate::edges, leaf.rs). Only 14/20, 15/20 on a key, 17/22 for a name, thin figures of 64 and a
//! thin code of 34.
//!
//! sheet.rs lays a page out of these; the classic pages (Faceplate before Studio) have nothing of it.
use violet::{
    faceplate::{self as fp, dark, kit, slider, studio as st, touch::Pressed, Typography, SCALE},
    mix,
    shop::parts as p,
    Canvas, Color, Rect,
};

pub use p::{body, icon, key_style, title};

/// What scrolls with a page stands 8 in from the glass, what floats 12.
pub const X: f32 = st::EDGE;
pub const W: f32 = 360.0 - 2.0 * X;
pub const FLOAT: f32 = st::FOOT_SIDE;
/// A box of one line, and with a second one: so much over its words, which are so far in, and so far from a sign or from what ends the row.
pub const ROW: f32 = st::LINE_H;
pub const ROW_TWO: f32 = st::ROW_H;
pub const OVER: f32 = 20.0;
pub const IN: f32 = st::IN;
pub const BESIDE: f32 = st::BESIDE;
/// A slider and a choice are such a box.
pub const BAR: slider::Kind = slider::LINE_ROW;
/// A sign has so much air round what one sees of it: that begins where words would, and its words stand `BESIDE` that.
const AIR: f32 = 4.0;
pub const SIGN_X: f32 = WORDS - AIR;
pub const BY_SIGN: f32 = SIGN_X + crate::signs::SIDE - AIR + BESIDE;
/// What lies in a box or on the page beside each other: keys, pills.
pub const APART: f32 = st::KEYS_APART;
/// A pill: 40 high. It has as much to its box's side as over and under it.
pub const PILL_H: f32 = 40.0;
/// Where every line of the page begins, in a box and on the page itself.
pub const WORDS: f32 = st::COLUMN;
/// The name of a page, the round key beside it, where that ends, and where the page begins under it.
pub const NAME_Y: f32 = p::NAME_Y;
pub const DISC_Y: f32 = p::DISC_Y;
pub const HEAD: f32 = st::HEAD_END;
pub const PAGE_TOP: f32 = st::BELOW;
/// What stands at the foot: 56 high, 12 over the glass's edge.
pub const FOOT_H: f32 = 56.0;
pub const FOOT_Y: f32 = 800.0 - st::FOOT_BOTTOM - FOOT_H;
pub const KEY_H: f32 = st::KEY_H;
/// The switch: a slot with a round knob, 3 of room round it.
pub const SWITCH: (f32, f32) = (50.0, 30.0);
const KNOB: f32 = 24.0;
const KNOB_IN: f32 = 3.0;
const KNOB_GIVES: f32 = 5.0;

/// How far something that comes is there to be seen when so much of its room is.
pub fn seen(there: f32) -> f32 {
    fp::spring::smoothstep(0.15, 1.0, there)
}

/// Its greys, light and dark.
pub struct Tones {
    pub page: Color,
    /// A box, the same under a finger, and what stands on one (a pill) or floats over one.
    pub tile: Color,
    pub down: Color,
    pub deep: Color,
    pub deep_down: Color,
    pub ink: Color,
    /// Words that are not the point: in a box, and on the page.
    pub soft: Color,
    pub quiet: Color,
    /// The one strong thing: a key, a switch that is on, what is full; and what stands on it.
    pub full: Color,
    pub full_down: Color,
    pub on: Color,
    slot: Color,
    knob: Color,
    /// A line that is there and says nothing: the horizon.
    pub line: Color,
    /// The marker's ink.
    pub mark: Color,
    pub fault: Color,
}

const LIGHT: Tones = Tones {
    page: st::GROUND,
    tile: st::TILE,
    down: 0xFFE4_E4E4,
    deep: 0xFFDF_DFDF,
    deep_down: 0xFFD2_D2D2,
    ink: st::INK,
    soft: p::SOFT_TILE,
    quiet: p::SOFT,
    full: st::KEY,
    full_down: st::KEY_PRESSED,
    on: st::ON_KEY,
    slot: 0xFFD2_D2D2,
    knob: 0xFFFF_FFFF,
    line: 0xFFD6_D6D6,
    mark: p::MARK,
    fault: st::PROBLEM,
};
/// The system's one scale (faceplate::dark).
const DARK: Tones = Tones {
    page: dark::BLACK,
    tile: dark::BOX,
    down: dark::KEY,
    deep: dark::KEY,
    deep_down: dark::DOWN,
    ink: dark::WORDS,
    soft: dark::SECOND,
    quiet: dark::SECOND,
    full: dark::WHITE,
    full_down: dark::WHITE_DOWN,
    on: dark::BLACK,
    slot: dark::DOWN,
    knob: dark::SECOND,
    line: dark::DOWN,
    mark: dark::WORDS,
    fault: 0xFFE0_7B6A,
};

pub fn on() -> bool {
    st::on()
}
pub fn dark() -> bool {
    fp::look().settings.dark_appearance()
}
pub fn t() -> &'static Tones {
    tones(dark())
}
pub fn tones(dark: bool) -> &'static Tones {
    if dark { &DARK } else { &LIGHT }
}
/// Between two boxes of a group (For developers › Spacing in apps).
pub fn seam() -> f32 {
    st::gap()
}

pub fn ground(cv: &mut Canvas) {
    let all = cv.bounds();
    cv.fill(all, t().page);
}
/// A box as wide as the page's.
pub fn tile(cv: &mut Canvas, y: f32, h: f32, fill: Color) {
    st::tile(cv, X, y, W, h, fill);
}
/// The line box of one line in a box `h` high.
pub fn middle(y: f32, h: f32) -> f32 {
    y + ((h - 20.0) / 2.0).round()
}

/// The name of a page, in the middle of its head; it goes with the page (NAME_Y while nothing is scrolled).
pub fn name(cv: &mut Canvas, f: &Typography, text: &str, y: f32) {
    p::mid(cv, f, title(), &f.fit(title(), text, 220.0), 180.0, y, t().ink);
}
/// The name of a group.
pub const LABEL_H: f32 = 20.0;
pub fn label(cv: &mut Canvas, f: &Typography, text: &str, y: f32) {
    fp::parts::one_line(cv, f, body(), text, WORDS, y, W - 2.0 * IN, t().quiet);
}
/// Words on the page itself, as `note_lines` set them.
pub fn note(cv: &mut Canvas, f: &Typography, lines: &[String], y: f32, ink: Color) {
    for (n, line) in lines.iter().enumerate() {
        f.label(cv, body(), line, WORDS, y + 20.0 * n as f32, ink);
    }
}
pub fn note_lines(f: &Typography, text: &str) -> Vec<String> {
    p::pretty(f, text, W - 2.0 * IN)
}

/// The key that leads back: it floats over a page scrolled by `off`.
pub fn back(cv: &mut Canvas, pressed: Pressed, off: f32) {
    let t = t();
    let (cx, cy, r) = pressed.circle(FLOAT + 22.0, DISC_Y + 22.0, 22.0);
    disc(cv, cx - r, cy - r, 2.0 * r, mix(t.tile, t.down, pressed.tone));
    let side = 20.0 * pressed.scale(44.0, 44.0);
    p::icon_about(cv, "left", [cx, cy], side, 1.6, t.ink);
}
pub fn back_hit(x: f32, y: f32) -> bool {
    (x - FLOAT - 22.0).hypot(y - DISC_Y - 22.0) < 30.0
}
pub fn disc(cv: &mut Canvas, x: f32, y: f32, side: f32, fill: Color) {
    let r = side / 2.0;
    cv.circle((x + r) * SCALE, (y + r) * SCALE, r * SCALE, fill);
}

/// A switch whose right end is at `right`, its middle at `mid`: `on` 0 to 1 while its knob slides, `held` how far the knob gives
/// under a finger. (The knob is made of circles, which stand between two pixels as well: it does not come to rest in steps.)
pub fn switch(cv: &mut Canvas, right: f32, mid: f32, on: f32, held: f32) {
    let (t, on) = (t(), on.clamp(0.0, 1.0));
    let (x, y) = (right - SWITCH.0, mid - SWITCH.1 / 2.0);
    cv.round_rect(st::rect(x, y, SWITCH.0, SWITCH.1), SWITCH.1 / 2.0 * SCALE, mix(t.slot, t.full, on));
    let (more, r) = (KNOB_GIVES * held.clamp(0.0, 1.0), KNOB / 2.0);
    let (left, ink) = (x + KNOB_IN + r + (SWITCH.0 - 2.0 * KNOB_IN - KNOB - more) * on, mix(t.knob, t.on, on));
    cv.circle(left * SCALE, mid * SCALE, r * SCALE, ink);
    if more > 0.0 {
        cv.circle((left + more) * SCALE, mid * SCALE, r * SCALE, ink);
        cv.fill(Rect::new(fp::px(left), fp::px(mid - r), fp::px(left + more), fp::px(mid + r)), ink);
    }
}

/// A page's one figure, thin: what it is about, and what is to be known of it under it. (A time is set as it is written, its colon in the middle of the figures: kit.rs.)
pub const FIGURE_H: f32 = st::FIGURE_H;
pub fn figure(cv: &mut Canvas, f: &Typography, value: &str, line: &str, y: f32) {
    let big = p::thin(64.0, 64.0);
    kit::large_mid(cv, f, big, &f.fit(big, value, W), 180.0, y, t().ink);
    p::mid(cv, f, body(), &f.fit(body(), line, W - 2.0 * IN), 180.0, y + FIGURE_H - 20.0, t().quiet);
}

/// How much is used: a figure with its unit, both black, right under it of how much, as large as a name, and then what is free. (Grey, and as small as
/// before, "the other info text is too hidden to understand that correctly": the owner, 26 December.)
pub const USED_H: f32 = 64.0 + 4.0 + 22.0 + 4.0 + 20.0;
pub fn used(cv: &mut Canvas, f: &Typography, used: &str, of: &str, free: &str, y: f32) {
    let ink = t().ink;
    kit::large_mid(cv, f, p::thin(64.0, 64.0), used, 180.0, y, ink);
    p::mid(cv, f, p::title(), of, 180.0, y + 68.0, ink);
    p::mid(cv, f, body(), free, 180.0, y + 94.0, ink);
}

/// Something to type in elsewhere, as large as twelve signs may be.
pub const CODE_H: f32 = 40.0;
pub fn code_style() -> fp::Style {
    p::thin(34.0, CODE_H)
}
/// Words in the middle of the page, set evenly.
pub fn mid_lines(f: &Typography, text: &str) -> Vec<String> {
    p::balanced(f, text, 240.0)
}

/// What stands before the word of a key: nothing, or Violet's ring.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Front {
    None,
    Ring,
    /// The ring alone, while it is going on: no word.
    Going,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Fill {
    /// The one thing to do.
    Full,
    Grey,
    /// It cannot be done now.
    Off,
}
/// The word of a key and what stands before it, in the middle of `x` to `x + w`.
#[allow(clippy::too_many_arguments)]
pub fn key_words(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, h: f32, (style, word): (fp::Style, &str), front: Front, at: f64, ink: Color) {
    if front == Front::Going {
        return crate::sheet::going(cv, x + w / 2.0, y + h / 2.0, at);
    }
    // (her ring is 22 wide in a box of 29: 8 of room between it and its word)
    let (ring, side) = (22.0, 29.3);
    let ahead = if front == Front::Ring { ring + APART } else { 0.0 };
    let word = f.fit(style, word, w - 32.0 - ahead);
    let left = fp::snap(x + (w - f.width(style, &word) - ahead) / 2.0);
    if front == Front::Ring {
        fp::ring::draw(cv, left + ring / 2.0, y + h / 2.0, side, fp::ring::Mode::Hand, at, ink);
    }
    f.label(cv, style, &word, left + ahead, fp::snap(y + (h - 20.0) / 2.0), ink);
}
/// What a key is painted in, `tone` how far it is pressed: its fill and its ink.
pub fn key_tones(fill: Fill, tone: f32) -> (Color, Color) {
    let t = t();
    match fill {
        Fill::Full => (mix(t.full, t.full_down, tone), t.on),
        Fill::Grey => (mix(t.tile, t.down, tone), t.ink),
        Fill::Off => (t.tile, t.soft),
    }
}
/// A key 63 high, `w` wide from (x, y): as wide as the page's boxes, or half of that.
#[allow(clippy::too_many_arguments)]
pub fn key(cv: &mut Canvas, f: &Typography, [x, y, w]: [f32; 3], word: &str, front: Front, fill: Fill, pressed: Pressed, at: f64) {
    let (paint, ink) = key_tones(fill, pressed.tone);
    let ((x, y, w, h), over) = (pressed.rect(x, y, w, KEY_H), pressed.over(w, KEY_H).max(0.0));
    st::soft_key(cv, x, y, w, h, st::FOOT_CORNER + over, paint);
    key_words(cv, f, x, y, w, h, (key_style(), word), front, at, ink);
}

pub fn note_mid(cv: &mut Canvas, f: &Typography, lines: &[String], y: f32, ink: Color) {
    for (n, line) in lines.iter().enumerate() {
        p::mid(cv, f, body(), line, 180.0, y + 20.0 * n as f32, ink);
    }
}

// ---------------------------------------------------------------- small signs in the ink of words

/// How well a network is received, 1 to 3, its left top at (x, y), 20 across: a dot and two bows, what is missing is pale.
pub fn air(cv: &mut Canvas, x: f32, y: f32, bars: u8, ink: Color, ground: Color) {
    let k = 20.0 / 24.0 * SCALE;
    let (cx, cy) = (x * SCALE + 12.0 * k, y * SCALE + 17.6 * k);
    cv.circle(cx, cy, 1.75 * k, ink);
    let (up, to) = (std::f32::consts::FRAC_PI_2, 0.80f32);
    for (n, r) in [(2u8, 5.9f32), (3, 10.9)] {
        let ink = if bars >= n { ink } else { mix(ground, ink, 0.22) };
        cv.arc(cx, cy, r * k, 2.0 * k, up - to, up + to, ink);
        for side in [-1.0, 1.0] {
            cv.circle(cx + side * r * k * to.sin(), cy - r * k * to.cos(), k, ink);
        }
    }
}

/// How well the carrier is received, 0 to 4, its left top at (x, y), 20 across: four lines, each higher than the one before it; what is missing is pale.
pub fn bars(cv: &mut Canvas, x: f32, y: f32, much: u8, ink: Color, ground: Color) {
    for n in 0..4u8 {
        let (at, high) = (x + 2.6 + 4.9 * f32::from(n), 3.0 + 3.4 * f32::from(n));
        let foot = y + 16.4;
        cv.line(at * SCALE, (foot - high) * SCALE, at * SCALE, foot * SCALE, 2.0 * SCALE, if n < much { ink } else { mix(ground, ink, 0.22) });
    }
}

/// The small arrow of a row behind which there is a page, its point at `right`, its middle at `mid`: so wide with its stroke, and so much room before it.
pub const LEADS: f32 = 6.0;
pub const BEFORE: f32 = 12.0;
pub fn leads(cv: &mut Canvas, right: f32, mid: f32, ink: Color) {
    let (x, y, w) = (right * SCALE - 0.8 * SCALE, mid * SCALE, 1.6 * SCALE);
    let (deep, half) = (4.4 * SCALE, 4.4 * SCALE);
    cv.line(x - deep, y - half, x, y, w, ink);
    cv.line(x, y, x - deep, y + half, w, ink);
}
