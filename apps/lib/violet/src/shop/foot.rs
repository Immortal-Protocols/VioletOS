//! The foot of the OS Store: Time Machine's key and the round one beside it, out of which the card of the kinds grows (997 of the canvas, companion/mac/taste/os-store/v27; 980 of version 26 is how it stands). The owner, 28 December 2026: "I like
//! the new layout, but … when I click on the categories button it opens, it opens not nicely, it lifts but off balance weirdly … padding rules for containers inside containers … not enough corner radius and it looks not smoothly gentle …
//! I don't want this to be black but more grey, and the active pill can be white".
//!
//! **It opens level.** One box, one spring: its right and its lower edge are the key's and stand still, its width, its height and its corner go together, and its upper edge is level in every picture. So it grows out of the key and shrinks
//! into it. What is in it stands where it will stand, and is uncovered. Time Machine's key makes room for it.
//!
//! **About one centre** (docs/design/os-store/v27.md, the rules for a container in a container): a row is a capsule 50 high, so 25 round; it lies 10 in from the card on every side; so the card is 35 round, with the curve of Home's tiles, and
//! between the two there is the same all along the bend. What is written in a row begins 16 from its own edge. The search is another group: 10 further from the kinds than they are from each other. It is the keyboard's grey, as all that floats.
//!
//! What is chosen lies in a white shape that a finger takes along (selector.rs). The lowest row is the search, and where the key was is the way back; open, the card is that row alone, and goes up with the keyboard as one with it.
use super::{
    bar::{HIGH, TOP, W, X},
    parts::{self as p, Look},
    selector::{Place, Seen},
};
use crate::{
    canvas::mix_w,
    corner::{stretch, CURVE},
    faceplate::{self as fp, carried::Mask, studio as st, touch::Pressed, Typography, SCALE},
    keyboard,
    select::{self, Field},
    Canvas, Color,
};

/// Between the two keys, and how wide Time Machine's is.
pub const APART: f32 = 8.0;
pub const OTHER: f32 = W - HIGH - APART;
/// How high a row is, how far it lies in the card, and how much further one group is from the other.
pub const ROW: f32 = 50.0;
pub const IN: f32 = 10.0;
const GROUPS: f32 = 10.0;
/// How round the card is, and the key it grows out of.
const ROUND: f32 = ROW / 2.0 + IN;
const KEY_ROUND: f32 = HIGH / 2.0;
/// The middle of a row's sign, 16 in from the row's edge; where the words begin; the middle of the way back, and of the key's sign; how far before the cross what is written ends.
const SIGN: f32 = X + IN + 16.0 + DRAWN / 2.0;
const WORD: f32 = SIGN + DRAWN / 2.0 + 10.0;
const BACK: f32 = X + W - IN - ROW / 2.0;
const KEY: f32 = X + W - KEY_ROUND;
const BEFORE_CROSS: f32 = 22.0;
/// A drawn sign, and one of lines.
const DRAWN: f32 = 28.0;
const LINES: f32 = 22.0;
/// The sign of all kinds together: four tiles, as we draw it. The first of them is filled, from here to there on its field of 100.
pub const ALL: &str = "four";
const TILE: [f32; 2] = [12.5, 44.5];
/// Where on its way (0 to 1) the other key and the key's sign are gone, it has the card's grey, the white shape is there, and what is written.
const GONE: [f32; 2] = [0.0, 0.30];
const GREY: [f32; 2] = [0.0, 0.34];
const WHITE: [f32; 2] = [0.06, 0.34];
const WRITTEN: [f32; 2] = [0.60, 0.96];

/// What of it a finger touches. (Time Machine's key is not its.)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    Key,
    Row(usize),
    /// The lowest row, and the way back at its end.
    Search,
    Back,
    /// The same, open.
    Field,
    Cross,
}

/// As it stands now.
#[derive(Clone, Copy, Debug)]
pub struct Foot<'a> {
    /// Its upper edge as two keys.
    pub y: f32,
    /// The kinds, the first at the top: the sign of each, and its word.
    pub rows: &'a [(&'static str, &'static str)],
    /// How far the card has grown out of the key (0 to 1).
    pub grown: f32,
    /// Where the white shape is, on the way down the rows (`places`).
    pub white: Seen,
    /// How far it is the field of the search, and what is written there. `leaves`: it is over, and that goes with the field.
    pub open: f32,
    pub typed: &'a str,
    pub leaves: bool,
    /// The sign on the round key, and for how long it has been drawn (seconds).
    pub sign: &'static str,
    pub drawn: f64,
    pub still: bool,
    /// How the keys stand under a finger.
    pub time: Pressed,
    pub cross: Pressed,
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
/// From 0 to 1 while `v` goes from `a` to `b`, softly at both ends. (Of a place, or of what moves on its own spring: never of the time.)
fn ramp(v: f32, [a, b]: [f32; 2]) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// How high the card is with `n` kinds in it.
fn card(n: usize) -> f32 {
    IN + ROW * n as f32 + GROUPS + ROW + IN
}
/// The middle of the `n`th of so many kinds under the two keys' upper edge; the search is the last of all.
fn middle(n: usize, of: usize) -> f32 {
    let search = HIGH - IN - ROW / 2.0;
    if n >= of { search } else { search - GROUPS - ROW * (of - n) as f32 }
}
/// Where the white shape may lie, down the glass, while the foot stands at the foot.
pub fn places(rows: usize) -> Vec<Place> {
    (0..rows).map(|n| (TOP + middle(n, rows), ROW)).collect()
}

/// So far up the glass anything of it may be seen with so many kinds in it (the white shape under a finger a little over its edge).
pub fn highest(rows: usize) -> f32 {
    TOP + HIGH - card(rows) - 8.0
}

/// The card, or as much of it as there is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Card {
    pub at: [f32; 4],
    pub corner: f32,
}
impl Card {
    /// How early its bend begins: as Home's tiles have it as soon as there is room for that, and as round as a key while it is one.
    fn curve(&self) -> f32 {
        let room = self.at[2].min(self.at[3]) / 2.0 / self.corner;
        if room >= stretch(CURVE) {
            return CURVE;
        }
        let (mut a, mut b) = (2.0, CURVE);
        for _ in 0..12 {
            let n = (a + b) / 2.0;
            if stretch(n) <= room { a = n } else { b = n }
        }
        a
    }
}

impl Foot<'_> {
    /// The middle of the `n`th row; of the search, which is the last, too.
    pub fn row(&self, n: usize) -> f32 {
        self.y + middle(n, self.rows.len())
    }
    pub fn card(&self) -> Card {
        let whole = mix(card(self.rows.len()), ROW + 2.0 * IN, self.open);
        let (w, h) = (mix(HIGH, W, self.grown), mix(HIGH, whole, self.grown));
        Card { at: [X + W - w, self.y + HIGH - h, w, h], corner: mix(KEY_ROUND, ROUND, self.grown) }
    }

    // ------------------------------------------------------------ touched

    /// What lies under a finger, as it stands in the end: `whole`, with all that is in it, and `open`, as the field.
    pub fn at(&self, [x, y]: [f32; 2], whole: bool, open: bool) -> Option<Part> {
        // (a finger may roll off it to the glass's edge)
        let from = if whole { X } else { X + OTHER + APART / 2.0 };
        let top = self.y + HIGH - if !whole { HIGH } else if open { ROW + 2.0 * IN } else { card(self.rows.len()) };
        if !(from..X + W).contains(&x) || !(top..self.y + HIGH + st::FOOT_BOTTOM).contains(&y) {
            return None;
        }
        let side = x >= X + W - HIGH;
        Some(match (whole, open) {
            (false, _) => Part::Key,
            (_, true) => if side { Part::Cross } else { Part::Field },
            _ => match self.row_at(y) {
                Some(n) if n < self.rows.len() => Part::Row(n),
                _ if side => Part::Back,
                _ => Part::Search,
            },
        })
    }
    /// The row a finger at `y` means once it is down, the search the last of them. None: it is over them all.
    pub fn row_at(&self, y: f32) -> Option<usize> {
        let n = self.rows.len();
        if y >= self.row(n) - (ROW + GROUPS) / 2.0 {
            return Some(n);
        }
        let row = (y - self.row(0)) / ROW + 0.5;
        (row > -0.6).then(|| (row.max(0.0) as usize).min(n - 1))
    }
    /// Where a key of it is.
    pub fn place(&self, part: Part) -> [f32; 4] {
        match part {
            Part::Key => [X + W - HIGH, self.y, HIGH, HIGH],
            Part::Row(n) => [X + IN, self.row(n) - ROW / 2.0, W - 2.0 * IN, ROW],
            Part::Search | Part::Field => [X + IN, self.row(self.rows.len()) - ROW / 2.0, W - HIGH - IN, ROW],
            Part::Back | Part::Cross => [BACK - ROW / 2.0, self.row(self.rows.len()) - ROW / 2.0, ROW, ROW],
        }
    }

    // ------------------------------------------------------------ drawn

    /// `says`: what stands on Time Machine's key, in that colour, so much of it. `field`: the search's, if that is open.
    pub fn draw(&self, cv: &mut Canvas, f: &Typography, says: &dyn Fn(&mut Canvas, Color, f32), field: Option<&Field>) {
        let (look, night) = (Look::DARK, cv.is_dark());
        let (black, white) = (cv.toned(look.rest), cv.toned(look.ink));
        let down = cv.toned(st::pressed_fill(look.rest, look.down, self.time.tone));
        // (from here on every colour is what it says)
        cv.as_it_is(|cv| {
            let there = 1.0 - ramp(self.grown, GONE);
            if there > 0.0 {
                let (x, y, w, h) = self.time.rect(X, self.y, OTHER, HIGH);
                cv.round_rect_alpha(st::rect(x, y, w, h), h / 2.0 * SCALE, down, there);
                fp::riding(cv, self.y, |cv| says(cv, white, there));
            }
            let inside = |cv: &mut Canvas| self.inside(cv, f, [black, white], keyboard::floats(night));
            match field {
                Some(field) => {
                    field.dark(night);
                    field.around(cv, f, self.typed, inside)
                }
                None => inside(cv),
            }
        });
    }
    fn inside(&self, cv: &mut Canvas, f: &Typography, [black, white]: [Color; 2], [grey, light, ink]: [Color; 3]) {
        let (card, g) = (self.card(), self.grown);
        let ground = mix_w(black, grey, (ramp(g, GREY) * 256.0).round() as u32);
        let [x, y, w, h] = card.at;
        let on = st::rect(x, y, w, h);
        if g <= 0.0 {
            // (as round as the key beside it)
            cv.round_rect(on, KEY_ROUND * SCALE, ground);
        } else {
            cv.soft_rect_in(on, card.corner * SCALE, card.curve(), ground);
        }
        fp::riding(cv, self.y, |cv| {
            let there = 1.0 - ramp(g, GONE);
            sign(cv, self.sign, [KEY, self.y + HIGH / 2.0], if self.still { None } else { Some(self.drawn) }, [ground, white], there);
            let rows = 1.0 - ramp(self.open, [0.0, 0.5]);
            // the white shape: as far within the card as it will be from its first picture on, so its corners and the card's have one middle all the while; it goes up under the card's edge, and down with it
            let (a, b) = self.white.along();
            let wide = self.white.across(w - 2.0 * IN);
            let high = (b - a).min(h - 2.0 * IN + (b - a - ROW).max(0.0));
            let top = (a + self.y - TOP).max(y + IN - (b - a - ROW).max(0.0) / 2.0);
            let seen = ramp(g, WHITE) * rows;
            if seen > 0.0 {
                let r = st::rect(x + (w - wide) / 2.0, top, wide, high);
                cv.round_rect_alpha(r, high.min(wide) / 2.0 * SCALE, light, seen);
            }
            let comes = ramp(g, WRITTEN);
            if comes <= 0.0 {
                return;
            }
            let clip = cv.clip();
            cv.set_clip(clip.intersect(on));
            for (n, row) in self.rows.iter().enumerate() {
                let mid = self.row(n);
                // (no row is seen over the card's edge)
                let there = comes * rows * ramp(mid - y, [ROW / 2.0 - 6.0, ROW / 2.0 + IN - 0.5]);
                written(cv, f, row, mid, self.white.larger(mid - self.y + TOP), there, [if there < 1.0 { ground } else { grey }, ink]);
            }
            let (mid, search) = (self.row(self.rows.len()), self.rows.len());
            let [_, _, side, _] = self.place(Part::Back);
            if self.cross.tone > 0.0 {
                cv.round_rect_alpha(st::rect(BACK - side / 2.0, self.row(search) - side / 2.0, side, side), side / 2.0 * SCALE, ink, 0.07 * self.cross.tone * comes);
            }
            icon(cv, "search", SIGN, mid, 1.0, ink, comes);
            icon(cv, "x", BACK, mid, self.cross.scale(ROW, ROW), ink, comes);
            let (line, room) = (mid - 10.0, BACK - BEFORE_CROSS - WORD);
            // (what was written there last is gone before what could be written is there again)
            let (typed, could) = if self.leaves { (ramp(self.open, [0.5, 1.0]), 1.0 - ramp(self.open, [0.0, 0.5])) } else { (1.0, 1.0) };
            if self.typed.is_empty() || self.leaves && could > 0.0 {
                select::hint(cv, f, p::key_style(), "Search", WORD, line, room, p::faint(ink, 0.6 * comes * could).unwrap_or(0x01FF_FFFF));
            }
            if !self.leaves || typed > 0.0 {
                select::words(cv, f, p::key_style(), self.typed, WORD, line, room, p::faint(ink, comes * typed).unwrap_or(0x01FF_FFFF));
            }
            cv.set_clip(clip);
        });
    }
}

/// A row: its sign and its word, `size` times as large while the white shape has a finger in it. (They get larger about the sign: so both keep their place in the row.)
fn written(cv: &mut Canvas, f: &Typography, (name, word): &(&str, &str), mid: f32, size: f32, there: f32, tones: [Color; 2]) {
    if there <= 0.0 {
        return;
    }
    let line = |cv: &mut Canvas, x: f32, y: f32, tones: [Color; 2], there: f32| {
        sign(cv, name, [SIGN + x, mid + y], None, tones, there);
        f.label(cv, p::key_style(), word, WORD + x, mid - 10.0 + y, p::faint(tones[1], there).unwrap_or(0x01FF_FFFF));
    };
    if size < 1.001 {
        return line(cv, 0.0, 0.0, tones, there);
    }
    let (shift, room) = (cv.shift_y(), st::rect(SIGN - DRAWN / 2.0 - 2.0, mid - DRAWN / 2.0 - 2.0, WORD - SIGN + DRAWN / 2.0 + f.width(p::key_style(), word) + 6.0, DRAWN + 4.0));
    let whole = Mask::of(room, |own, dx, dy| own.shifted(shift, |own| line(own, dx as f32 / SCALE, dy as f32 / SCALE, [0xFF00_0000, 0xFFFF_FFFF], 1.0)));
    whole.lay_sized(cv, [SIGN * SCALE, mid * SCALE], size, [0.0; 2], there, tones[1]);
}
/// The sign of a kind, `t` seconds after its drawing began (None: it is drawn), on that ground and in that ink.
fn sign(cv: &mut Canvas, name: &str, [cx, cy]: [f32; 2], t: Option<f64>, [ground, ink]: [Color; 2], there: f32) {
    let (x, y) = (cx - DRAWN / 2.0, cy - DRAWN / 2.0);
    if t.is_some_and(|t| t < 0.0) || there <= 0.0 {
        return;
    }
    // (of one colour, not one that is seen through: where the tile and its line lie over each other nothing is darker)
    let of = mix_w(ground, ink, (there * 256.0).round() as u32);
    // (an icon set has drawings of its own, and none of them draws itself: `p::sign`)
    if name == ALL && fp::marks::pixels::frames(name, DRAWN * SCALE) >= 7 {
        let [a, b] = TILE.map(|v| v * DRAWN / 100.0);
        cv.round_rect_alpha(st::rect(x + a, y + a, b - a, b - a), 2.0 * SCALE, of, t.map_or(1.0, |t| ramp(t as f32, [0.35, 0.68])));
    }
    p::sign(cv, name, x, y, DRAWN, t.unwrap_or(f64::MAX), t.is_none(), of);
}
fn icon(cv: &mut Canvas, name: &str, cx: f32, cy: f32, size: f32, ink: Color, there: f32) {
    let Some(ink) = p::faint(ink, there) else { return };
    p::icon_about(cv, name, [cx, fp::snap(cy)], (LINES * size * 4.0).round() / 4.0, 1.7, ink);
}

#[cfg(test)]
mod tests;
