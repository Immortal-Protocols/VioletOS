//! What every page of an application is made of, by one set of numbers (studio.rs, "the rules of room"; why: docs/design/os-store/v22.md, "Containers").
//!
//! 27 December, the owner: "refine the design system for containers across the OS … with a bit more padding and spacing". Every application had distances of its own: a row was
//! 62, 64, 72 or 86 high and what it says stood 20, 24 or 32 in; the name of a page stood at three heights, its figure at two; the way back was 32 or 44 across. Now a page says what
//! is on it, and where that goes is said here once.
//!
//! What the stores have as well is theirs (shop/parts.rs): the round key (`disc`), a key with words (`key`), the pill at the end of a row (`pill`), the bar at the foot (`places`).
//!
//! ```ignore
//! kit::name(cv, f, "Music", 0.0, st::NAME_TOP - off);
//! kit::figure(cv, f, ["153", ""], "titles, 31 tapes", 0.0, st::BELOW - off);
//! kit::field(cv, f, [st::EDGE, st::FIGURE_END - off, W], "search", "Search music", &typed, Writes::NO);
//! kit::group(cv, f, "Genres", 0.0, y);  kit::ends(cv, f, "18", 0.0, y, p::SOFT);
//! kit::tile(cv, [st::EDGE, y, W, st::ROW_H], st::TILE);
//! kit::lines(cv, f, [y, st::ROW_H], st::COLUMN, room, &[("House", p::INK), ("1 tape, 6 titles", p::SOFT_TILE)]);
//! ```
//! `ox` is how far a page stands aside while it goes past another.
use super::{edges, studio as st, touch::Pressed, Typography, SCALE};
use crate::{select, shop::parts as p, Canvas, Color, Rect};

/// How wide what scrolls is, and where it ends.
pub const W: f32 = 360.0 - 2.0 * st::EDGE;
pub const RIGHT: f32 = 360.0 - st::EDGE;
/// Where a line ends that is as wide as those of a page.
pub const LINE_END: f32 = 360.0 - st::COLUMN;
/// The round keys of a head: the one at the left, at the right, and beside that one.
pub const KEY_LEFT: f32 = st::FOOT_SIDE;
pub const KEY_RIGHT: f32 = 360.0 - st::FOOT_SIDE - st::HEAD_KEY;
pub const KEY_BESIDE: f32 = KEY_RIGHT - st::KEYS_APART - st::HEAD_KEY;

/// A round key at the head, its left at `x`, over a page: a line sign of the stores' (parts.rs `icon`).
pub fn head_key(cv: &mut Canvas, x: f32, sign: &str, pressed: Pressed) {
    p::disc(cv, x, st::HEAD_TOP, sign, pressed, false);
}
/// Whether a touch is on it: from the line of the time to 8 under it, and half way to what is beside it; in the glass's corner all of that.
pub fn head_hit(x: f32, tx: f32, ty: f32) -> bool {
    let (from, to) = (if x <= KEY_LEFT { 0.0 } else { x - 4.0 }, if x >= KEY_RIGHT { 360.0 } else if x <= KEY_LEFT { x + st::HEAD_KEY + 8.0 } else { x + st::HEAD_KEY + 4.0 });
    (from..to).contains(&tx) && (edges::TIME..st::HEAD_END + 8.0).contains(&ty)
}

/// The key with words of the stores (parts.rs `key`), with a sign of the application's own before them: `sign` draws it, 20 across from the left top given.
pub fn key(cv: &mut Canvas, f: &Typography, at: [f32; 3], word: &str, look: p::Look, pressed: Pressed, sign: impl FnOnce(&mut Canvas, f32, f32, f32, Color)) {
    const SIDE: f32 = 20.0;
    p::key_ground(cv, at, st::FOOT_CORNER, look, pressed);
    let [x, y, w] = at;
    let left = super::snap(x + (w - SIDE - 8.0 - f.width(p::key_style(), word)) / 2.0);
    sign(cv, left, y + (st::KEY_H - SIDE) / 2.0, SIDE, look.ink);
    f.label(cv, p::key_style(), word, left + SIDE + 8.0, y + 21.5, look.ink);
}
/// Where the keys at the foot of a page stand: one as wide as the page, `half` of two beside each other, and the row over that.
pub const FOOT_KEY: [f32; 3] = [st::FOOT_SIDE, 800.0 - st::FOOT_BOTTOM - st::KEY_H, 360.0 - 2.0 * st::FOOT_SIDE];
pub const FOOT_UPPER: f32 = FOOT_KEY[1] - st::GAP - st::KEY_H;
pub fn half(n: usize) -> [f32; 3] {
    let w = (FOOT_KEY[2] - st::KEYS_APART) / 2.0;
    [FOOT_KEY[0] + n as f32 * (w + st::KEYS_APART), FOOT_KEY[1], w]
}
/// Whether a touch is on such a key.
pub fn on_key([x, y, w]: [f32; 3], tx: f32, ty: f32) -> bool {
    (x..x + w).contains(&tx) && (y..y + st::KEY_H).contains(&ty)
}

/// The name of a page, its line box from `y` (`st::NAME_TOP` while nothing is scrolled): in the middle, and as wide as the room between two round keys. One that has no room in one
/// line stands in two, which are as high together as those keys.
pub fn name(cv: &mut Canvas, f: &Typography, text: &str, ox: f32, y: f32) {
    let lines = name_lines(f, text);
    for (n, line) in lines.iter().enumerate() {
        p::mid(cv, f, p::title(), line, 180.0 + ox, y + 22.0 * n as f32 - 11.0 * (lines.len() - 1) as f32, p::INK);
    }
}
fn name_lines(f: &Typography, text: &str) -> Vec<String> {
    let (style, room) = (p::title(), 2.0 * (180.0 - KEY_LEFT - st::HEAD_KEY - st::KEYS_APART));
    if f.width(style, text) <= room {
        return vec![text.to_string()];
    }
    let mut lines = super::parts::balanced(f, style, text, room);
    if lines.len() > 2 {
        let rest = lines.split_off(1).join(" ");
        lines.push(f.fit(style, &rest, room));
    }
    // (one word longer than a line)
    lines.iter().map(|l| f.fit(style, l, room)).collect()
}

/// The same with a line under it, both together as high as the round keys beside them.
pub fn name_and_line(cv: &mut Canvas, f: &Typography, name: &str, line: &str, y: f32) {
    let room = 2.0 * (180.0 - KEY_LEFT - st::HEAD_KEY - st::KEYS_APART);
    p::mid(cv, f, p::title(), &f.fit(p::title(), name, room), 180.0, y - 10.0, p::INK);
    p::mid(cv, f, p::body(), &f.fit(p::body(), line, room), 180.0, y + 12.0, p::SOFT);
}

/// A colon between figures stands in the middle of their height, not on the line (so much of the size higher): the face has its dots as high as small letters. (27 December, late, the owner, of a large time: "I don't
/// understand why the time number at the top, the big one, is always in this mono font": a time is set as it is written, each figure as wide as it is, and its colon belongs to them.)
const COLON: f32 = 0.108;
fn is_between_figures(text: &str, at: usize) -> bool {
    let of = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    of(text[..at].chars().next_back()) && of(text[at + 1..].chars().next())
}
/// A figure or a time in large type, its line box from (x, y): how wide it is.
pub fn large(cv: &mut Canvas, f: &Typography, style: super::Style, text: &str, x: f32, y: f32, ink: Color) -> f32 {
    let mut at = x;
    let mut from = 0;
    for (n, _) in text.match_indices(':').filter(|(n, _)| is_between_figures(text, *n)) {
        f.label(cv, style, &text[from..n], at, y, ink);
        at += f.width(style, &text[from..n]);
        f.label(cv, style, ":", at, y - (COLON * style.size).round(), ink);
        at += f.width(style, ":");
        from = n + 1;
    }
    f.label(cv, style, &text[from..], at, y, ink);
    at + f.width(style, &text[from..]) - x
}
/// The same with its middle at `x`.
pub fn large_mid(cv: &mut Canvas, f: &Typography, style: super::Style, text: &str, x: f32, y: f32, ink: Color) {
    let wide = f.width(style, text);
    large(cv, f, style, text, super::snap(x - wide / 2.0), y, ink);
}

/// The one large figure of a page and its unit, which stands behind others, and under them what it counts (`st::FIGURE_H` high, from `y`). A sign for a unit (° or %) follows the figure
/// at once, a word 6 after it.
pub fn figure(cv: &mut Canvas, f: &Typography, [value, unit]: [&str; 2], counts: &str, ox: f32, y: f32) {
    let big = p::thin(64.0, 64.0);
    let apart = if unit.starts_with(char::is_alphabetic) { 6.0 } else { 0.0 };
    let (a, b) = (f.width(big, value) + apart, f.width(big, unit));
    let left = super::snap(180.0 + ox - (a + b) / 2.0);
    large(cv, f, big, value, left, y, p::INK);
    if !unit.is_empty() {
        f.label(cv, big, unit, left + a, y, p::FAINT);
    }
    p::mid(cv, f, p::body(), &f.fit(p::body(), counts, LINE_END - st::COLUMN), 180.0 + ox, y + 68.0, p::SOFT);
}

/// A number that runs, its middle at `x`: all its figures take the same room, so it does not shake. Where it begins and ends.
pub fn steady(cv: &mut Canvas, f: &Typography, style: super::Style, text: &str, x: f32, y: f32, ink: Color) -> (f32, f32) {
    let one = |c: char, own: &mut [u8; 4]| f.width(style, c.encode_utf8(own));
    let mut own = [0; 4];
    let widest = ('0'..='9').map(|c| one(c, &mut own)).fold(0.0, f32::max);
    let wide = text.chars().map(|c| if c.is_ascii_digit() { widest } else { one(c, &mut own) }).sum::<f32>();
    let from = super::snap(x - wide / 2.0);
    let mut at = from;
    for c in text.chars() {
        let w = one(c, &mut own);
        let room = if c.is_ascii_digit() { widest } else { w };
        let up = if c == ':' && style.size > 20.0 { (COLON * style.size).round() } else { 0.0 };
        f.label(cv, style, c.encode_utf8(&mut own), at + (room - w) / 2.0, y - up, ink);
        at += room;
    }
    (from, at)
}

/// A time that runs, in large type, its middle at `x`: as it is written, but the figures that change every second or sooner have the room of the widest one, so that nothing beside them moves.
/// (27 December: "why is the big one always in this mono font?" With every figure in a room of its own a 1 stood alone in the middle of it. What changes every ten seconds may move the rest.)
pub fn running(cv: &mut Canvas, f: &Typography, style: super::Style, text: &str, x: f32, y: f32, ink: Color) {
    let one = |c: char| f.width(style, c.encode_utf8(&mut [0; 4]));
    let widest = ('0'..='9').map(one).fold(0.0, f32::max);
    // ("0:12.4": the seconds and their tenths; "3:12": the seconds)
    let quick = 1 + usize::from(text.rsplit(':').next().is_some_and(|s| s.contains('.')));
    let from = text.char_indices().rev().filter(|(_, c)| c.is_ascii_digit()).nth(quick - 1).map_or(0, |(n, _)| n);
    let (before, runs) = text.split_at(from);
    let room = |c: char| if c.is_ascii_digit() { widest } else { one(c) };
    let left = super::snap(x - (f.width(style, before) + runs.chars().map(room).sum::<f32>()) / 2.0);
    let mut at = left + large(cv, f, style, before, left, y, ink);
    for c in runs.chars() {
        f.label(cv, style, c.encode_utf8(&mut [0; 4]), at + (room(c) - one(c)) / 2.0, y, ink);
        at += room(c);
    }
}

/// The same with its end at `right`: a time at the end of a row.
pub fn steady_end(cv: &mut Canvas, f: &Typography, style: super::Style, text: &str, right: f32, y: f32, ink: Color) {
    let mut own = [0; 4];
    let widest = ('0'..='9').map(|c| f.width(style, c.encode_utf8(&mut own))).fold(0.0, f32::max);
    let wide = text.chars().map(|c| if c.is_ascii_digit() { widest } else { f.width(style, c.encode_utf8(&mut own)) }).sum::<f32>();
    steady(cv, f, style, text, right - wide / 2.0, y, ink);
}

/// The name of a group, its line box from `y`. The first tile of it begins at `y + UNDER_NAME`.
pub fn group(cv: &mut Canvas, f: &Typography, name: &str, ox: f32, y: f32) {
    super::parts::one_line(cv, f, p::body(), name, st::COLUMN + ox, y, 220.0, p::SOFT);
}
pub const UNDER_NAME: f32 = 20.0 + st::UNDER;
/// What stands at the end of that line: how many there are, or the way to all of them (in ink: `ends_hit`).
pub fn ends(cv: &mut Canvas, f: &Typography, text: &str, ox: f32, y: f32, ink: Color) {
    f.label_end(cv, p::body(), text, LINE_END + ox, y, ink);
}
/// Whether a touch is on that: 52 high, and 16 beside the words.
pub fn ends_hit(f: &Typography, text: &str, y: f32, tx: f32, ty: f32) -> bool {
    tx >= LINE_END - f.width(p::body(), text) - 16.0 && (y - 16.0..y + 36.0).contains(&ty)
}

/// A tile: a row, a card.
pub fn tile(cv: &mut Canvas, [x, y, w, h]: [f32; 4], fill: Color) {
    st::tile(cv, x, y, w, h, fill);
}
/// The lines a row says, in its middle: each on one line, `room` wide from `left`.
pub fn lines(cv: &mut Canvas, f: &Typography, [y, h]: [f32; 2], left: f32, room: f32, lines: &[(&str, Color)]) {
    let lines = || lines.iter().filter(|l| !l.0.is_empty());
    let top = y + ((h - 20.0 * lines().count() as f32) / 2.0).round();
    for (n, (text, ink)) in lines().enumerate() {
        super::parts::one_line(cv, f, p::body(), text, left, top + 20.0 * n as f32, room, *ink);
    }
}

/// Where in its box, `side` across, one sees something of an application's picture as it rests: its left, top, right and bottom (points). A picture stands with this where words begin or
/// end, not with its box: some leave a quarter of that free at their sides. (Drawn once for each picture, size and look.)
pub fn seen_of(name: &str, side: f32) -> [f32; 4] {
    type Seen = Vec<((String, u32, usize), [f32; 4])>;
    thread_local!(static SEEN: std::cell::RefCell<Seen> = const { std::cell::RefCell::new(Vec::new()) });
    let key = (super::drawn_as(name), side.to_bits(), std::ptr::from_ref(super::look()) as usize);
    SEEN.with_borrow_mut(|all| {
        if let Some((_, at)) = all.iter().find(|(k, _)| *k == key) {
            return *at;
        }
        const ROOM: f32 = 8.0;
        let n = super::px(side + 2.0 * ROOM) as usize;
        let mut cv = Canvas::new(n, n);
        cv.fill(cv.bounds(), 0xFF00_0000);
        super::picture(&mut cv, name, 0, ROOM, ROOM, side, (super::Hold::Centre, super::Hold::Centre), 0xFFFF_FFFF, None);
        let mut at = [n as i32, n as i32, 0, 0];
        for (i, _) in cv.px.iter().enumerate().filter(|(_, c)| **c & 255 > 96) {
            let (x, y) = ((i % n) as i32, (i / n) as i32);
            at = [at[0].min(x), at[1].min(y), at[2].max(x + 1), at[3].max(y + 1)];
        }
        let at = if at[2] == 0 { [0.0, 0.0, side, side] } else { at.map(|v| v as f32 / SCALE - ROOM) };
        if all.len() > 60 {
            all.clear();
        }
        all.push((key, at));
        at
    })
}

/// How far in a field its sign stands, how large that is, and where what is written begins: beside the sign; without one on the column of the page's words, for what the field is for
/// stands under it there (24 in: 4 before the straight line of the capsule begins, and still clear of its bend).
pub const SIGN_IN: f32 = 18.0;
pub const SIGN: f32 = 20.0;
pub fn written(sign: &str) -> f32 {
    if sign.is_empty() { st::IN } else { SIGN_IN + SIGN + 8.0 }
}
/// Who writes in a field: nobody (`touched`: how much of a press it shows), an application that writes only at its end, where the caret stands then, or a `select::Field`, which has its own.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Writes {
    Nobody { touched: f32 },
    AtItsEnd,
    Field,
}
impl Writes {
    pub const NO: Writes = Writes::Nobody { touched: 0.0 };
}
/// A field, `w` wide and `st::SEARCH_H` high, with this sign before what is written ("search", or none): `hint` says what that could be. With something in it a cross at its end clears it
/// (`clears`). One that is written in is a step darker.
#[allow(clippy::too_many_arguments)]
pub fn field(cv: &mut Canvas, f: &Typography, [x, y, w]: [f32; 3], sign: &str, hint: &str, typed: &str, writes: Writes) {
    let h = st::SEARCH_H;
    let tone = if let Writes::Nobody { touched } = writes { touched } else { 1.0 };
    cv.round_rect(st::rect(x, y, w, h), h / 2.0 * SCALE, st::pressed_fill(st::TILE, st::PRESSED, tone));
    let (signs, left, top) = (y + (h - SIGN) / 2.0, x + written(sign), y + (h - 20.0) / 2.0);
    if !sign.is_empty() {
        p::icon(cv, sign, x + SIGN_IN, signs, SIGN, 1.6, p::SOFT_TILE);
    }
    let room = w - written(sign) - SIGN_IN - SIGN - 8.0;
    if typed.is_empty() {
        select::hint(cv, f, p::body(), hint, left, top, room, p::SOFT_TILE);
    } else {
        p::icon(cv, "x", x + w - SIGN_IN - SIGN, signs, SIGN, 1.6, p::INK);
    }
    match writes {
        Writes::AtItsEnd => {
            let shown = end_of(f, typed, room);
            f.label(cv, p::body(), shown, left, top, p::INK);
            select::behind(cv, f, p::body(), shown, left, top, p::INK);
        }
        _ => select::words(cv, f, p::body(), typed, left, top, room, p::INK),
    }
}
/// The end of what is written, as much of it as has room: there the caret is.
fn end_of<'a>(f: &Typography, text: &'a str, room: f32) -> &'a str {
    let mut from = 0;
    while f.width(p::body(), &text[from..]) > room {
        from += text[from..].chars().next().map_or(1, char::len_utf8);
    }
    &text[from..]
}
/// Whether a touch is on the cross of a field.
pub fn clears(x: f32, w: f32, tx: f32) -> bool {
    tx >= x + w - st::SEARCH_H
}

/// What one reads and writes more than a line of: a note, a message.
pub fn reading() -> super::Style {
    super::Style { size: 16.0, line: 24.0, weight: 400, tracking_em: -0.006, ..p::body() }
}

/// There is nothing here yet: one line in the middle, where the words of the first row would stand, whose tile would begin at `y`.
pub fn empty(cv: &mut Canvas, f: &Typography, text: &str, ox: f32, y: f32) {
    for (n, line) in p::balanced(f, text, LINE_END - st::COLUMN).iter().enumerate() {
        p::mid(cv, f, p::body(), line, 180.0 + ox, y + 20.0 + 20.0 * n as f32, p::SOFT);
    }
}

/// The same as far as it is there (0 to 1): it only gets clear in its place. (The last row of a list is on its way under the edge, faceplate::taken: `clears`.)
pub fn empty_comes(cv: &mut Canvas, f: &Typography, text: &str, ox: f32, y: f32, there: f32) {
    if there >= 1.0 {
        return empty(cv, f, text, ox, y);
    }
    let lines = p::balanced(f, text, LINE_END - st::COLUMN);
    let room = super::bounds(st::COLUMN + ox, y + 18.0, LINE_END - st::COLUMN, 20.0 * lines.len() as f32 + 4.0);
    super::focus::soft(cv, room, 3.0 * (1.0 - there), there, p::SOFT, |own, dx, dy| {
        for (n, line) in lines.iter().enumerate() {
            p::mid(own, f, p::body(), line, 180.0 + ox + dx as f32 / SCALE, y + 20.0 + 20.0 * n as f32 + dy as f32 / SCALE, st::GROUND);
        }
    });
}

/// A switch whose right end is at `right`, its middle at `mid`: `on` 0 to 1 while its knob slides, `held` how far the knob gives under a finger. (As Settings has it.)
pub const SWITCH: [f32; 2] = [50.0, 30.0];
pub fn switch(cv: &mut Canvas, right: f32, mid: f32, on: f32, held: f32) {
    let (on, [w, h], inside) = (on.clamp(0.0, 1.0), SWITCH, 3.0);
    let (x, y, knob) = (right - w, mid - h / 2.0, h - 2.0 * inside);
    let half = |h: f32| h / 2.0 * SCALE;
    cv.round_rect(st::rect(x, y, w, h), half(h), crate::mix(SLOT, st::KEY, on));
    let wide = knob + 5.0 * held.clamp(0.0, 1.0);
    cv.round_rect(st::rect(x + inside + (w - 2.0 * inside - wide) * on, y + inside, wide, knob), half(knob), if cv.is_dark() { crate::dusk::own(crate::mix(0xFFE2_E2E2, 0xFF00_0000, on)) } else { st::GROUND });
}
const SLOT: Color = 0xFFD2_D2D2;

/// What a game says over its own picture (its name before it begins, a pause, the end): a box of the phone at the foot of the glass, in the tones of a dark page, with one white key. The game has
/// its own colours; what one does with it looks and answers as everywhere.
pub mod game {
    use super::*;
    use super::super::{feel, look, parts::Fading, spring::{spring, Motion}, tokens::press};
    use crate::device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};

    #[derive(Clone, Default, PartialEq, Debug)]
    pub struct Card {
        pub name: String,
        /// The points, and what they are.
        pub figure: Option<(String, String)>,
        pub facts: Vec<(&'static str, String)>,
        pub says: &'static str,
        pub key: String,
    }
    const NAME: f32 = 28.0;
    const FACT: f32 = 32.0;
    const APART: f32 = 20.0;
    const IN: f32 = 2.0 * st::POP_IN;
    const KEY: [f32; 3] = [IN, 800.0 - IN - st::KEY_H, 360.0 - 2.0 * IN];

    fn lines(f: &Typography, says: &str) -> Vec<String> {
        if says.is_empty() { Vec::new() } else { p::balanced(f, says, 280.0) }
    }
    pub fn height(f: &Typography, card: &Card) -> f32 {
        let part = |there: bool, h: f32| if there { APART + h } else { 0.0 };
        let words = lines(f, card.says).len() as f32 * 20.0;
        NAME + 22.0 + part(card.figure.is_some(), st::FIGURE_H) + part(!card.facts.is_empty(), FACT * card.facts.len() as f32) + part(words > 0.0, words) + 24.0 + st::KEY_H + st::POP_IN
    }
    /// The card of a game on its way up and down, and a finger on its key.
    pub struct Shown {
        card: Card,
        up: Motion,
        held: Option<(f32, f32)>,
        fades: Fading<()>,
    }
    impl Default for Shown {
        fn default() -> Self {
            Shown { card: Card::default(), up: Motion::at(0.0), held: None, fades: Fading::default() }
        }
    }
    impl Shown {
        /// What it says now (None: it goes, as it was), so many seconds later. True: something of it moves.
        pub fn step(&mut self, card: Option<Card>, dt: f32) -> bool {
            let to = if card.is_some() { 1.0 } else { 0.0 };
            card.into_iter().for_each(|c| self.card = c);
            if self.up.target != to {
                self.up.aim(to);
            }
            if self.up.moving() {
                self.up.step(if look::look().is("reduce", "on") { 1.0 } else { dt }, &spring(0.34, 1.0), 0.002);
            }
            self.fades.see(self.held.map(|_| ()));
            self.up.moving() || self.fades.moving()
        }
        pub fn draw(&self, cv: &mut Canvas, f: &Typography) {
            if self.up.value > 0.001 {
                draw(cv, f, &self.card, self.up.value, self.fades.of(()));
            }
        }
        /// A finger while it is there: whether its key was pressed.
        pub fn touch(&mut self, kind: u16, x: f32, y: f32) -> bool {
            match kind {
                TOUCH_DOWN if self.up.target > 0.5 && self.up.value > 0.9 && on_the_key(x, y) => {
                    self.held = Some((x, y));
                    feel::haptic("press");
                }
                TOUCH_MOVE => self.held = self.held.filter(|h| (x - h.0).hypot(y - h.1) <= press::CANCEL_DISTANCE),
                TOUCH_UP => return self.held.take().is_some(),
                _ => {}
            }
            false
        }
        pub fn let_go(&mut self) {
            self.held = None;
        }
    }

    /// `up` of its way (0 to 1).
    fn draw(cv: &mut Canvas, f: &Typography, card: &Card, up: f32, pressed: Pressed) {
        let was = cv.in_the_dark(true);
        cv.above(|cv| {
            let h = height(f, card);
            let top = st::pop(cv, h, up, st::GROUND);
            let mut y = top + NAME;
            p::mid(cv, f, p::title(), &card.name, 180.0, y, p::INK);
            y += 22.0;
            if let Some((value, counts)) = &card.figure {
                figure(cv, f, [value, ""], counts, 0.0, y + APART);
                y += APART + st::FIGURE_H;
            }
            if !card.facts.is_empty() {
                y += APART;
                for (name, value) in &card.facts {
                    f.label(cv, p::body(), name, st::COLUMN, y + 6.0, p::SOFT_TILE);
                    f.label_end(cv, p::body(), value, LINE_END, y + 6.0, p::INK);
                    y += FACT;
                }
            }
            for (n, line) in lines(f, card.says).iter().enumerate() {
                p::mid(cv, f, p::body(), line, 180.0, y + APART + 20.0 * n as f32, p::SOFT_TILE);
            }
            p::key(cv, f, [KEY[0], top + h - st::POP_IN - st::KEY_H, KEY[2]], st::POP_KEY_CORNER, &p::Says::word(card.key.clone()), p::Look::DARK, pressed, 0.0);
        });
        cv.in_the_dark(was);
    }
    fn on_the_key(x: f32, y: f32) -> bool {
        (KEY[0]..KEY[0] + KEY[2]).contains(&x) && (KEY[1] - 4.0..800.0).contains(&y)
    }
    /// A round key over the picture of a game, its left top at (x, y): the way to its pause.
    pub fn pause(cv: &mut Canvas, x: f32, y: f32, pressed: Pressed) {
        let was = cv.in_the_dark(true);
        p::disc(cv, x, y, "", pressed, false);
        for dx in [-3.5, 3.5] {
            cv.round_rect(super::super::bounds(x + 22.0 + dx - 1.5, y + 14.5, 3.0, 15.0), 1.5 * SCALE, p::INK);
        }
        cv.in_the_dark(was);
    }
    pub fn on_pause(at: [f32; 2], x: f32, y: f32) -> bool {
        (at[0] - 4.0..at[0] + 48.0).contains(&x) && (at[1] - 4.0..at[1] + 48.0).contains(&y)
    }
}

/// A menu that comes out of a key: black (on a dark page a box of the dark scale), a word a row and its sign at the end; 8 round the rows, whose corners are the menu's less that.
pub mod menu {
    use super::*;
    use crate::{dusk::own, faceplate::dark};
    pub const IN: f32 = st::POP_IN;
    pub const ROW: f32 = 52.0;
    pub const CORNER: f32 = st::POP_CORNER;
    const WORD: f32 = 20.0;
    const SIGN: f32 = 20.0;
    const SIGN_END: f32 = 18.0;

    pub fn height(rows: usize) -> f32 {
        2.0 * IN + ROW * rows as f32
    }
    /// As wide as its longest word needs, and no narrower than 200.
    pub fn width<'a>(f: &Typography, words: impl Iterator<Item = &'a str>) -> f32 {
        let widest = words.map(|w| f.width(p::key_style(), w)).fold(0.0, f32::max);
        (2.0 * IN + WORD + widest + st::BESIDE + SIGN + SIGN_END).ceil().max(200.0)
    }
    /// Its rows, on a ground that is there already (`ground`): `sign` draws one, 20 across from the left top given.
    pub fn rows(cv: &mut Canvas, f: &Typography, [x, y, w]: [f32; 3], words: &[&str], pressed: Option<usize>, mut sign: impl FnMut(&mut Canvas, usize, f32, f32, Color)) {
        for (n, word) in words.iter().enumerate() {
            let top = y + IN + ROW * n as f32;
            if pressed == Some(n) {
                st::soft(cv, x + IN, top, w - 2.0 * IN, ROW, CORNER - IN, own(dark::KEY));
            }
            f.label(cv, p::key_style(), word, x + IN + WORD, top + (ROW - 20.0) / 2.0, own(dark::WORDS));
            sign(cv, n, x + w - IN - SIGN_END - SIGN, top + (ROW - SIGN) / 2.0, own(dark::WORDS));
        }
    }
    /// What it lies on.
    pub fn ground(dark_page: bool) -> Color {
        own(if dark_page { dark::BOX } else { dark::BLACK })
    }
    /// Which row a touch is on; Err: beside it.
    pub fn at([x, y, w]: [f32; 3], rows: usize, tx: f32, ty: f32) -> Result<usize, ()> {
        if !(x..x + w).contains(&tx) || !(y..y + height(rows)).contains(&ty) {
            return Err(());
        }
        Ok((((ty - y - IN) / ROW).max(0.0) as usize).min(rows - 1))
    }
}

/// The part of the glass a tile takes.
pub fn place([x, y, w, h]: [f32; 4]) -> Rect {
    st::rect(x, y, w, h)
}

/// For tests that draw the pages of an application: in the phone's own look, with DARK=1 in the dark. `keep` puts each picture into the folder SHOTS names, as NAME.ppm; without
/// that it does nothing. `SHOTS=/tmp/pages cargo test -p missions pictures`
#[doc(hidden)]
pub mod shots {
    use crate::{faceplate::look, Canvas};

    pub fn wanted() -> bool {
        std::env::var_os("SHOTS").is_some()
    }
    pub fn wear(more: &[(&str, &str)]) {
        look::wear(look::settings_from(&[look::PHONE_BASE, more].concat()));
        look::exchange(std::env::var_os("DARK").is_some());
    }
    pub fn keep(name: &str, cv: &Canvas) {
        let Ok(dir) = std::env::var("SHOTS") else { return };
        let mut out = format!("P6 {} {} 255\n", cv.w, cv.h).into_bytes();
        out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
        std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(format!("{dir}/{name}.ppm"), out)).expect("SHOTS");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A white page in the phone's own look, which nobody changes meanwhile.
    fn page() -> (Canvas, Typography, std::sync::MutexGuard<'static, ()>) {
        use crate::faceplate::look;
        let worn = look::hold_worn();
        look::wear(look::settings_from(look::PHONE_BASE));
        let mut cv = Canvas::new(crate::W, crate::H);
        cv.fill(cv.bounds(), st::GROUND);
        (cv, Typography::load(), worn)
    }
    /// What of `part` is darker than `than`: its left, top, right and bottom in points.
    fn inked(cv: &Canvas, part: [f32; 4], than: u32) -> [f32; 4] {
        let (r, mut b) = (place(part), [i32::MAX, i32::MAX, 0, 0]);
        for y in r.y0..r.y1 {
            for x in r.x0..r.x1 {
                if cv.get(x, y) & 255 < than {
                    b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
                }
            }
        }
        b.map(|v| v as f32 / SCALE)
    }

    /// The owner, 28 December, of the two keys at the head of a note: the padding at the right of the one that deletes and at the left of the one that goes back "is not good". Both circles are as far from their edge of the glass, on the
    /// same line, as large, and the sign of each stands in its middle.
    #[test]
    fn the_two_keys_of_a_head_stand_alike_and_their_signs_in_the_middle() {
        for (left, right) in [("left", "bin"), ("x", "plus"), ("down", "put"), ("left", "screen"), ("left", "more"), ("left", "turn"), ("left", "get")] {
            let (mut cv, _, _worn) = page();
            head_key(&mut cv, KEY_LEFT, left, Pressed::default());
            head_key(&mut cv, KEY_RIGHT, right, Pressed::default());
            let room = [0.0, st::HEAD_TOP - 8.0, 180.0, 64.0];
            let (l, r) = (inked(&cv, room, 0xFA), inked(&cv, [180.0, room[1], 180.0, room[3]], 0xFA));
            assert_eq!((l[0], l[1], l[2] - l[0]), (360.0 - r[2], r[1], r[2] - r[0]), "{left} and {right}: {l:?} {r:?}");
            assert!((l[0] - st::FOOT_SIDE).abs() <= 0.5, "{l:?}");
            for (name, at, on) in [(left, l, [0.0, room[1], 180.0, room[3]]), (right, r, [180.0, room[1], 180.0, room[3]])] {
                let sign = inked(&cv, on, 0x80);
                let aside = [sign[0] - at[0] - (at[2] - sign[2]), sign[1] - at[1] - (at[3] - sign[3])];
                assert!(aside.iter().all(|a| a.abs() <= 1.0), "{name}: {aside:?} points more on the one side than on the other");
            }
        }
    }

    /// A time that runs stands still but for the figures that change: from one tenth and one second to the next what is before them is the same picture, and the point and what follows it are where
    /// they were. And it is as narrow as it is written where nothing runs: its 1 has no room round it.
    #[test]
    fn a_time_that_runs_does_not_shake_and_is_set_as_it_is_written() {
        let (mut cv, f, _worn) = page();
        let style = p::thin(64.0, 64.0);
        let mut of = |text: &str| {
            cv.fill(cv.bounds(), st::GROUND);
            running(&mut cv, &f, style, text, 180.0, 100.0, p::INK);
            cv.px.to_vec()
        };
        let one = |c: &str| f.width(style, c);
        let widest = ('0'..='9').map(|c| one(c.encode_utf8(&mut [0; 4]))).fold(0.0, f32::max);
        let left = super::super::snap(180.0 - (f.width(style, "0:1") + 2.0 * widest + one(".")) / 2.0);
        let (seconds, point) = (left + f.width(style, "0:1"), left + f.width(style, "0:1") + widest);
        let same = |a: &[Color], b: &[Color], from: f32, to: f32| {
            let [x0, x1] = [from, to].map(|x| (x * crate::faceplate::SCALE).round().clamp(0.0, crate::W as f32) as usize);
            (0..crate::H).all(|y| a[y * crate::W + x0..y * crate::W + x1] == b[y * crate::W + x0..y * crate::W + x1])
        };
        let first = of("0:12.4");
        for (next, tenths) in [("0:11.4", false), ("0:14.4", false), ("0:12.1", true)] {
            let now = of(next);
            assert!(same(&first, &now, 0.0, seconds - 1.0), "{next}: what is before it");
            assert!(same(&first, &now, if tenths { 0.0 } else { point + 1.0 }, if tenths { point + one(".") - 1.0 } else { 360.0 }), "{next}: what is after it");
            assert!(first != now);
        }
        assert!(f.width(style, "0:1") < 2.0 * widest + one(":") - 12.0);
    }

    /// A large time is set as it is written: a 1 takes less room than a 0, and the colon stands in the middle of the figures, not on their line.
    #[test]
    fn a_large_time_is_set_as_it_is_written() {
        let f = Typography::load();
        let big = p::thin(64.0, 64.0);
        assert!(f.width(big, "11:11") < f.width(big, "00:00") - 40.0);
        let rows = |text: &str| {
            let mut cv = Canvas::new(720, 200);
            cv.fill(cv.bounds(), 0xFFFF_FFFF);
            large(&mut cv, &f, big, text, 20.0, 10.0, 0xFF00_0000);
            let dark: Vec<usize> = (0..200).filter(|y| (0..720).any(|x| cv.px[y * 720 + x] & 255 < 128)).collect();
            (dark[0] as i32, dark[dark.len() - 1] as i32)
        };
        // (what is between the 1s alone)
        let only_colon = {
            let mut cv = Canvas::new(720, 200);
            cv.fill(cv.bounds(), 0xFFFF_FFFF);
            large(&mut cv, &f, big, "0:0", 20.0, 10.0, 0xFF00_0000);
            let (a, b) = (((20.0 + f.width(big, "0")) * 2.0) as usize, ((20.0 + f.width(big, "0:")) * 2.0) as usize);
            let dark: Vec<usize> = (0..200).filter(|y| (a..b).any(|x| cv.px[y * 720 + x] & 255 < 128)).collect();
            (dark[0] as i32, dark[dark.len() - 1] as i32)
        };
        let figures = rows("00");
        assert!(((only_colon.0 - figures.0) - (figures.1 - only_colon.1)).abs() <= 3, "{only_colon:?} in {figures:?}");
        // one that is no time stays as it is
        assert_eq!(rows("Now: 5"), { let mut cv = Canvas::new(720, 200); cv.fill(cv.bounds(), 0xFFFF_FFFF); f.label(&mut cv, big, "Now: 5", 20.0, 10.0, 0xFF00_0000); let d: Vec<usize> = (0..200).filter(|y| (0..720).any(|x| cv.px[y * 720 + x] & 255 < 128)).collect(); (d[0] as i32, d[d.len() - 1] as i32) });
    }

    /// (27 December, the owner: "outer radius = inner radius + padding")
    #[test]
    fn what_lies_in_something_round_has_its_corner_less_the_gap() {
        assert_eq!(st::GLASS - st::FOOT_SIDE, st::FOOT_CORNER);
        assert_eq!([st::GLASS - st::POP_IN, st::POP_CORNER - st::POP_IN], [st::POP_CORNER, st::POP_KEY_CORNER]);
        // the white of a bar in its grey: 4 in on every side of a capsule
        assert_eq!(st::PLACES_H / 2.0 - 4.0, (st::PLACES_H - 8.0) / 2.0);
        // words are never nearer to a bend than to a side
        assert!(st::IN >= 0.7 * st::ROW_RADIUS);
    }

    #[test]
    fn a_row_has_as_much_room_over_its_words_as_the_sheet_says_and_a_pill_the_same_on_three_sides() {
        assert_eq!((st::ROW_H - 40.0) / 2.0, 20.0);
        assert_eq!((st::ROW_H - 40.0) / 2.0, st::END);
        assert_eq!(st::COLUMN, 32.0);
        // inside is at most half of outside: between two groups, a group and its name, two tiles
        assert!(st::APART >= 2.0 * st::UNDER && st::UNDER >= 2.0 * st::GAP);
        assert_eq!([st::ROW_H, st::EDGE, st::IN, st::BESIDE, st::END, st::APART, st::UNDER, st::GAP, st::KEYS_APART, st::BELOW, st::FIGURE_END, st::SEARCH_H].map(|v| v % 4.0), [0.0; 12], "all of it on the grid");
    }

    #[test]
    fn the_words_of_a_page_begin_on_one_column() {
        let (mut cv, f, _look) = page();
        group(&mut cv, &f, "House", 0.0, 100.0);
        tile(&mut cv, [st::EDGE, 132.0, W, st::ROW_H], st::TILE);
        lines(&mut cv, &f, [132.0, st::ROW_H], st::COLUMN, 200.0, &[("House", p::INK), ("House", p::SOFT_TILE)]);
        let at = |part: [f32; 4]| inked(&cv, part, 150);
        let (name, first, second) = (at([20.0, 100.0, 200.0, 20.0]), at([20.0, 152.0, 200.0, 20.0]), at([20.0, 172.0, 200.0, 20.0]));
        // (a soft ink's own edge is half a point farther in)
        assert!((name[0] - first[0]).abs() <= 0.5 && (first[0] - second[0]).abs() <= 0.5, "{name:?} {first:?} {second:?}");
        // and as much is over the first line as under the second
        let (over, under) = (first[1] - 132.0, 132.0 + st::ROW_H - second[3]);
        assert!((over - under).abs() <= 1.5, "{over} {under}");
        // one line stands in the middle of a lower row
        tile(&mut cv, [st::EDGE, 300.0, W, st::LINE_H], st::TILE);
        lines(&mut cv, &f, [300.0, st::LINE_H], st::COLUMN, 200.0, &[("House", p::INK), ("", p::SOFT_TILE)]);
        let one = inked(&cv, [20.0, 304.0, 200.0, 56.0], 150);
        assert!(((one[1] - 300.0) - (300.0 + st::LINE_H - one[3])).abs() <= 1.5, "{one:?}");
    }

    #[test]
    fn a_finger_gets_52_by_52_on_what_is_small() {
        for x in [KEY_LEFT, KEY_RIGHT, KEY_BESIDE] {
            let wide = (0..720).filter(|i| head_hit(x, *i as f32 / 2.0, 66.0)).count() as f32 / 2.0;
            let high = (0..400).filter(|i| head_hit(x, x + 22.0, *i as f32 / 2.0)).count() as f32 / 2.0;
            assert!(wide >= 52.0 && high >= 52.0, "{x}: {wide} {high}");
        }
        assert!(!(0..720).any(|i| [KEY_LEFT, KEY_BESIDE, KEY_RIGHT].iter().filter(|k| head_hit(**k, i as f32 / 2.0, 66.0)).count() > 1), "and no two keys the same place");
        let (_, f, _look) = page();
        let high = (0..400).filter(|i| ends_hit(&f, "See all", 100.0, 320.0, *i as f32 / 2.0)).count() as f32 / 2.0;
        assert!(high >= 52.0 && ends_hit(&f, "See all", 100.0, 359.0, 110.0));
    }

    #[test]
    fn a_long_name_stands_in_two_lines_between_the_round_keys_and_never_under_them() {
        for (text, lines) in [("Music", 1), ("Seamless Voice Network Handoff", 2), ("Donaudampfschifffahrtsgesellschaftskapitän", 1), ("A name of a great many words that nobody could ever read on so small a glass as this one", 2)] {
            let (mut cv, f, _look) = page();
            assert_eq!(name_lines(&f, text).len(), lines, "{text}");
            name(&mut cv, &f, text, 0.0, st::NAME_TOP);
            let at = inked(&cv, [0.0, 36.0, 360.0, 64.0], 150);
            assert!(at[0] >= KEY_LEFT + 44.0 + 8.0 - 0.5 && at[2] <= KEY_RIGHT - 8.0 + 0.5 && at[1] >= st::HEAD_TOP && at[3] <= st::HEAD_END + 1.5, "{text}: {at:?}");
            assert!(((at[0] + at[2]) / 2.0 - 180.0).abs() <= 1.5);
        }
    }

    #[test]
    fn a_figure_and_what_it_counts_stand_in_the_middle_and_nearer_to_each_other_than_to_what_follows() {
        let (mut cv, f, _look) = page();
        figure(&mut cv, &f, ["4,755", "pt"], "your points", 0.0, st::BELOW);
        let (big, small) = (inked(&cv, [0.0, st::BELOW, 360.0, 66.0], 200), inked(&cv, [0.0, st::BELOW + 68.0, 360.0, 20.0], 200));
        assert!(((big[0] + big[2]) / 2.0 - 180.0).abs() <= 2.5 && ((small[0] + small[2]) / 2.0 - 180.0).abs() <= 1.0, "{big:?} {small:?}");
        let (between, after) = (small[1] - (st::BELOW + 56.0), st::FIGURE_END - small[3]);
        assert!(2.0 * between <= after + 1.0, "{between} {after}");
    }

    /// "A sign begins there too with what one sees of it, not with its box."
    #[test]
    fn what_one_sees_of_a_picture_is_known() {
        for name in ["chess", "notes", "missions"] {
            let (mut cv, _, _look) = page();
            let at = seen_of(name, 64.0);
            assert!(at[0] >= 0.0 && at[2] <= 65.0 && at[2] - at[0] > 16.0 && at[3] - at[1] > 16.0, "{name}: {at:?}");
            super::super::picture(&mut cv, name, 0, 100.0 - at[0], 100.0 - at[1], 64.0, (super::super::Hold::Start, super::super::Hold::Start), 0xFF00_0000, None);
            let ink = inked(&cv, [60.0, 60.0, 140.0, 140.0], 150);
            assert!((ink[0] - 100.0).abs() <= 1.0 && (ink[1] - 100.0).abs() <= 1.0, "{name}: {ink:?}");
        }
    }

    /// What a game says rises, its key answers as a finger lifts and only when it is there, and it goes as it was.
    #[test]
    fn the_card_of_a_game_comes_answers_and_goes() {
        use crate::device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};
        let (_, f, _look) = page();
        let card = game::Card { name: "Paused".into(), figure: Some(("1,204".into(), "points".into())), facts: vec![("Fuel", "+120".into())], says: "Slide to steer.", key: "Go on".into() };
        let h = game::height(&f, &card);
        assert_eq!(h, 28.0 + 22.0 + 20.0 + st::FIGURE_H + 20.0 + 32.0 + 20.0 + 20.0 + 24.0 + st::KEY_H + 8.0);
        let mut shown = game::Shown::default();
        shown.step(Some(card.clone()), 0.016);
        assert!(!{ shown.touch(TOUCH_DOWN, 180.0, 750.0); shown.touch(TOUCH_UP, 180.0, 750.0) }, "it is not there yet");
        for _ in 0..90 {
            shown.step(Some(card.clone()), 0.016);
        }
        assert!(!{ shown.touch(TOUCH_DOWN, 180.0, 400.0); shown.touch(TOUCH_UP, 180.0, 400.0) });
        assert!(!{ shown.touch(TOUCH_DOWN, 180.0, 750.0); shown.touch(TOUCH_MOVE, 180.0, 500.0); shown.touch(TOUCH_UP, 180.0, 750.0) }, "the finger left it");
        assert!({ shown.touch(TOUCH_DOWN, 180.0, 750.0); shown.touch(TOUCH_UP, 182.0, 752.0) });
        let mut cv = Canvas::new(crate::W, crate::H);
        shown.draw(&mut cv, &f);
        assert_eq!(cv.get(super::super::px(180.0), super::super::px(800.0 - 8.0 - h + 4.0)) & 255, 0x17, "in the tones of the dark");
        let n = (0..200).take_while(|_| shown.step(None, 0.016)).count();
        assert!((5..120).contains(&n));
    }

    #[test]
    fn a_field_s_hint_and_what_is_written_begin_at_one_place_and_end_before_the_cross() {
        let (mut cv, f, _look) = page();
        for sign in ["search", ""] {
            let left = st::EDGE + written(sign);
            cv.fill(cv.bounds(), st::GROUND);
            field(&mut cv, &f, [st::EDGE, 100.0, W], sign, "House", "", Writes::NO);
            let hint = inked(&cv, [left - 4.0, 104.0, 200.0, 48.0], 180);
            cv.fill(cv.bounds(), st::GROUND);
            field(&mut cv, &f, [st::EDGE, 100.0, W], sign, "Search", "House", Writes::NO);
            let typed = inked(&cv, [left - 4.0, 104.0, 200.0, 48.0], 180);
            assert!((hint[0] - typed[0]).abs() <= 0.5 && (hint[1] - typed[1]).abs() <= 0.5, "{hint:?} {typed:?}");
        }
        field(&mut cv, &f, [st::EDGE, 100.0, W], "search", "Search", "House", Writes::NO);
        let sign = inked(&cv, [st::EDGE, 104.0, SIGN_IN + SIGN, 48.0], 180);
        assert!((sign[0] - st::EDGE - SIGN_IN).abs() <= 3.5 && ((sign[1] + sign[3]) / 2.0 - 128.0).abs() <= 1.0, "{sign:?}");
        assert!(clears(st::EDGE, W, RIGHT - 20.0) && !clears(st::EDGE, W, 200.0));
    }
}
