//! The foot of the OS Store: Time Machine's key and the round one beside it, out of which the card of the kinds grows (997 of the canvas, companion/mac/taste/os-store/v27; 980 of version 26 is how it stands). The owner, 28 December 2026: "I like
//! the new layout, but … when I click on the categories button it opens, it opens not nicely, it lifts but off balance weirdly … padding rules for containers inside containers … not enough corner radius and it looks not smoothly gentle …
//! I don't want this to be black but more grey, and the active pill can be white".
//!
//! **The key becomes the card** (faceplate/pours.rs, as a menu of the iPhone's comes out of its key). One body, one spring: its right and its lower edge are the key's and stand still, and it is a black drop that gets large, grey and has the
//! card's corners. What is written lies on it and goes with it, as large as it is by then, out of focus at first; the key's sign goes with it too. Nothing is uncovered. It goes back the same way, from wherever it is. Time Machine's key stays
//! where it is, and the card comes over it.
//!
//! **About one centre** (docs/design/os-store/v27.md, the rules for a container in a container): a row is a capsule 50 high, so 25 round; it lies 10 in from the card on every side; so the card is 35 round, with the curve of Home's tiles, and
//! between the two there is the same all along the bend. What is written in a row begins 16 from its own edge. The search is another group: 10 further from the kinds than they are from each other. It is the keyboard's grey, as all that floats.
//!
//! What is chosen lies in a white shape that a finger takes along (selector.rs), and the card stays there for the next one, until somebody has had enough of it. The lowest row is the search, a field of its own in the card, and where the key
//! was a round one with the way back: as far apart as the two keys they stand on. (The owner, of version 27: "I want to stay in the categories until I either click on the X or somewhere else"; "more contrast for the search button at the
//! bottom"; of the keys: "the padding between these two buttons is a bit too large".) Open, the card is that row alone, and goes up with the keyboard as one with it.
use super::{
    bar::{HIGH, TOP, W, X},
    parts::{self as p, Look},
    selector::{Place, Seen},
};
use crate::{
    canvas::mix_w,
    faceplate::{self as fp, carried::Mask, pours::{Pour, Shape}, studio as st, touch::Pressed, Typography, SCALE},
    keyboard,
    select::{self, Field},
    Canvas, Color,
};

/// Between the two keys, and between the two of the lowest row; and how wide Time Machine's is.
pub const APART: f32 = 4.0;
pub const OTHER: f32 = W - HIGH - APART;
/// How high a row is, how far it lies in the card, and how much further one group is from the other.
pub const ROW: f32 = 50.0;
pub const IN: f32 = 10.0;
const GROUPS: f32 = 10.0;
/// How round the card is, and the key it grows out of.
const ROUND: f32 = ROW / 2.0 + IN;
const KEY_ROUND: f32 = HIGH / 2.0;
/// The middle of a row's sign, 16 in from the row's edge; where the words begin; the middle of the way back, and of the key's sign; how far before its end what is written in the field ends.
const SIGN: f32 = X + IN + 16.0 + DRAWN / 2.0;
const WORD: f32 = SIGN + DRAWN / 2.0 + 10.0;
const BACK: f32 = X + W - IN - ROW / 2.0;
const KEY: f32 = X + W - KEY_ROUND;
const FIELD: f32 = W - 2.0 * IN - ROW - APART;
const BEFORE_END: f32 = 16.0;
/// A drawn sign, and one of lines.
const DRAWN: f32 = 28.0;
const LINES: f32 = 22.0;
/// The sign of all kinds together: one behind the other, the front one whole. (Four tiles until version 27: "It looks like a Windows icon".)
pub const ALL: &str = "kinds";
/// The ground of the field and of the cross, by day and in the dark: two steps from the card's, away from the white of what is chosen by day. What stands on it has at least 7 : 1.
const WELL: [Color; 2] = [0xFFCA_CACA, 0xFF38_3838];
/// What could be written there, of the ink.
const COULD: f32 = 0.8;
/// Time Machine's key is under the card from here on, but for a hair of its corner (of the card's way).
const COVERED: [f32; 2] = [0.985, 0.999];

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
    /// How far the key has become the card (faceplate/pours.rs); where the two are is this one's.
    pub pour: &'a Pour,
    /// Where the white shape is, on the way down the rows (`places`).
    pub white: Seen,
    /// How far it is the field of the search, and what is written there. `leaves`: it is over, and that goes with the field.
    pub open: f32,
    pub typed: &'a str,
    pub leaves: bool,
    /// The sign on the round key, and for how long it has been drawn (seconds); and the one that was there before it, as much of that as is left while the one becomes the other.
    pub sign: &'static str,
    pub gone: Option<(&'static str, f32)>,
    pub drawn: f64,
    pub still: bool,
    /// How the keys stand under a finger: Time Machine's, the search, and the way back.
    pub time: Pressed,
    pub search: Pressed,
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

/// So far up the glass anything of it may be seen with so many kinds in it (the white shape, drawn out, a little over its edge).
pub fn highest(rows: usize) -> f32 {
    TOP + HIGH - card(rows) - 8.0
}

impl Foot<'_> {
    /// The middle of the `n`th row; of the search, which is the last, too.
    pub fn row(&self, n: usize) -> f32 {
        self.y + middle(n, self.rows.len())
    }
    /// The key or the card, or whatever it is on its way from the one to the other.
    pub fn body(&self) -> Shape {
        self.pour(0, 0).body()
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
            Part::Search | Part::Field => [X + IN, self.row(self.rows.len()) - ROW / 2.0, FIELD, ROW],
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
            // (the card comes over it, and then it is under that: only its corner would look out)
            let there = 1.0 - ramp(self.pour.far(), COVERED);
            if there > 0.0 {
                let (x, y, w, h) = self.time.rect(X, self.y, OTHER, HIGH);
                cv.round_rect_alpha(st::rect(x, y, w, h), h / 2.0 * SCALE, down, there);
                fp::riding(cv, self.y, |cv| says(cv, white, there));
            }
            let [grey, light, ink] = keyboard::floats(night);
            let pour = self.pour(black, grey);
            let inside = |cv: &mut Canvas| {
                if pour.gone() {
                    // (as round as the key beside it)
                    cv.round_rect(st::rect(KEY - KEY_ROUND, self.y, HIGH, HIGH), KEY_ROUND * SCALE, black);
                } else {
                    pour.draw(cv, [0, 0], self.what(), |cv, dx, dy| self.write(cv, f, [dx, dy].map(|v| v as f32 / SCALE), [light, ink, WELL[usize::from(night)]]));
                }
                self.key_sign(cv, &pour, white);
            };
            match field {
                Some(field) => {
                    field.dark(night);
                    field.around(cv, f, self.typed, inside)
                }
                None => inside(cv),
            }
        });
    }
    /// It with its key and its card where they are now.
    fn pour(&self, black: Color, grey: Color) -> Pour {
        let whole = mix(card(self.rows.len()), ROW + 2.0 * IN, self.open);
        let key = Shape::round([X + W - HIGH, self.y, HIGH, HIGH], black);
        self.pour.placed(key, Shape { at: [X, self.y + HIGH - whole, W, whole], corner: ROUND, tone: grey })
    }
    /// The key's sign, on the body as long as that is as good as the key: it goes with it, as large as that is.
    fn key_sign(&self, cv: &mut Canvas, pour: &Pour, white: Color) {
        let (at, size, there) = pour.sign();
        if there <= 0.0 {
            return;
        }
        let left = self.gone.map_or(0.0, |g| g.1);
        let both = [self.gone.map(|(name, left)| (name, None, left)), Some((self.sign, if self.still { None } else { Some(self.drawn) }, 1.0 - left))];
        if pour.gone() {
            return fp::riding(cv, self.y, |cv| both.into_iter().flatten().for_each(|(name, t, how)| sign(cv, name, [KEY, self.y + HIGH / 2.0], t, white, how)));
        }
        let (rests, half) = ([KEY, self.y.floor() + HIGH / 2.0], DRAWN / 2.0 + 2.0);
        for (name, t, how) in both.into_iter().flatten() {
            let drawn = Mask::of(st::rect(rests[0] - half, rests[1] - half, 2.0 * half, 2.0 * half), |own, dx, dy| sign(own, name, [rests[0] + dx as f32 / SCALE, rests[1] + dy as f32 / SCALE], t, 0xFFFF_FFFF, 1.0));
            drawn.lay_sized(cv, rests.map(|v| v * SCALE), size, [0, 1].map(|k| (at[k] - rests[k]) * SCALE), there * how, white);
        }
    }
    /// A number that is another one as soon as something else is written on the card.
    fn what(&self) -> u64 {
        let (w, bits) = (&self.white, |v: f32| u64::from(v.to_bits()));
        let numbers = [w.mid, w.long, w.pressed, w.drawn, self.open, self.search.tone, self.cross.tone, self.cross.grow].map(bits);
        let words = self.typed.bytes().map(u64::from).chain([u64::from(self.leaves), self.rows.len() as u64]);
        numbers.into_iter().chain(words).fold(0xCBF2_9CE4_8422_2325, |a, b| (a ^ b).wrapping_mul(0x0100_0000_01B3))
    }
    /// What is written on the card, where it stands once that rests, and `dx`, `dy` from there.
    fn write(&self, cv: &mut Canvas, f: &Typography, [dx, dy]: [f32; 2], [light, ink, well]: [Color; 3]) {
        let it = Foot { y: self.y + dy, ..*self };
        let top = it.y + HIGH - mix(card(it.rows.len()), ROW + 2.0 * IN, it.open);
        fp::riding(cv, it.y, |cv| {
            // (as the card's edge comes down to the field they go under it, the last of them with it: there is no empty card)
            let rows = 1.0 - ramp(it.open, [0.1, 0.8]);
            if rows > 0.0 {
                let ((a, b), wide) = (it.white.along(), it.white.across(W - 2.0 * IN));
                let on = st::rect(X + dx + (W - wide) / 2.0, a + it.y - TOP, wide, b - a);
                cv.round_rect_alpha(on, (b - a).min(wide) / 2.0 * SCALE, it.white.tone(light, ink), rows);
            }
            // the search and the way back, each on its own ground
            for (part, how) in [(Part::Search, it.search), (Part::Back, it.cross)] {
                let [x, y, w, h] = it.place(part);
                cv.round_rect(st::rect(x + dx, y, w, h), h / 2.0 * SCALE, mix_w(well, ink, (0.08 * how.tone * 256.0).round() as u32));
            }
            for (n, (name, word)) in it.rows.iter().enumerate() {
                let mid = it.row(n);
                // (no row is seen over the card's edge)
                let there = rows * ramp(mid - top, [ROW / 2.0 - 6.0, ROW / 2.0 + IN - 0.5]);
                if there > 0.0 {
                    sign(cv, name, [SIGN + dx, mid], None, ink, there);
                    f.label(cv, p::key_style(), word, WORD + dx, mid - 10.0, p::faint(ink, there).unwrap_or(0x01FF_FFFF));
                }
            }
            let mid = it.row(it.rows.len());
            icon(cv, "search", SIGN + dx, mid, 1.0, ink);
            icon(cv, "x", BACK + dx, mid, it.cross.scale(ROW, ROW), ink);
            let (line, room) = (mid - 10.0, X + IN + FIELD - BEFORE_END - WORD);
            // (what was written there last is gone before what could be written is there again)
            let (typed, could) = if it.leaves { (ramp(it.open, [0.5, 1.0]), 1.0 - ramp(it.open, [0.0, 0.5])) } else { (1.0, 1.0) };
            if it.typed.is_empty() || it.leaves && could > 0.0 {
                select::hint(cv, f, p::key_style(), "Search", WORD + dx, line, room, p::faint(ink, COULD * could).unwrap_or(0x01FF_FFFF));
            }
            if !it.leaves || typed > 0.0 {
                select::words(cv, f, p::key_style(), it.typed, WORD + dx, line, room, p::faint(ink, typed).unwrap_or(0x01FF_FFFF));
            }
        });
    }
}

/// The sign of a kind, `t` seconds after its drawing began (None: it is drawn), in that ink.
fn sign(cv: &mut Canvas, name: &str, [cx, cy]: [f32; 2], t: Option<f64>, ink: Color, there: f32) {
    let Some(ink) = p::faint(ink, there).filter(|_| t.is_none_or(|t| t >= 0.0)) else { return };
    p::sign(cv, name, cx - DRAWN / 2.0, cy - DRAWN / 2.0, DRAWN, t.unwrap_or(f64::MAX), t.is_none(), ink);
}
fn icon(cv: &mut Canvas, name: &str, cx: f32, cy: f32, size: f32, ink: Color) {
    p::icon_about(cv, name, [cx, fp::snap(cy)], (LINES * size * 4.0).round() / 4.0, 1.7, ink);
}

#[cfg(test)]
mod tests;
