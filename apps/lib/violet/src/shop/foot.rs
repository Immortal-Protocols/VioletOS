//! The foot of the OS Store: Time Machine's key and the round one beside it, out of which the kinds rise (980 of the canvas, companion/mac/taste/os-store/v26). The owner, 28 December, of the bar the round key grew into until then
//! (956): "the categories icon isn't convincing: has too little contrast, should also be black, and then we need a better solution for the different categories, because the cut-off doesn't look nice with the gradient edge".
//!
//! Both keys are one family now: black (white in the dark), each with a drawn sign. The one of the kinds has four tiles of which one is filled, and the sign of the kind that is chosen. Touched, the two run into one, as drops do: a
//! neck of black grows between them. That black swells up over the key first and over the rest of the foot a moment later, and in it the kinds stand under each other, all of them, each with all of its word; the lowest row is the
//! search, and where the key was is the way back. Nothing in it moves: a row is uncovered where it stands. Only the white shape round the chosen one rides up under the edge of the black, and is pushed down by it again.
//!
//! The same black is the field of the search: what stands in its lowest row stays where it is, the rows over it go, and it goes up with the keyboard as one with it. (The App Store's bar is another thing, bar.rs: it is always there and
//! has all its kinds in one line, so it is grey; this is two keys, and what comes out of a black key is black.)
use super::{
    bar::{HIGH, W, X},
    meter,
    parts::{self as p, Look},
};
use crate::{
    canvas::{fill_u32, mix_w},
    faceplate::{self as fp, studio as st, touch::Pressed, Typography, SCALE},
    select::{self, Field},
    Canvas, Color, Rect,
};

/// Between the two keys, and how wide Time Machine's is.
pub const APART: f32 = 8.0;
pub const OTHER: f32 = W - HIGH - APART;
/// How high a row is; the white shape round one is as high, and stands so far within the black, whose corners are round about the same middle.
pub const ROW: f32 = 52.0;
const IN: f32 = 6.0;
const ROUND: f32 = HIGH / 2.0;
/// The middle of what is between the two keys.
const GAP: f32 = X + OTHER + APART / 2.0;
/// The middle of a row's sign, and of the key's and what stands in its place; where the words begin, and how far before the cross what is written ends.
const SIGN: f32 = X + ROUND;
const KEY: f32 = X + W - ROUND;
const WORD: f32 = 68.0;
const BEFORE_CROSS: f32 = 22.0;
/// A drawn sign, and one of lines.
const DRAWN: f32 = 28.0;
const LINES: f32 = 22.0;
/// The sign of all kinds together: four tiles, as we draw it. The first of them is filled, from here to there on its field of 100.
pub const ALL: &str = "four";
const TILE: [f32; 2] = [12.5, 44.5];
/// So soft is the neck where it runs into the keys, and thinner than this it tears.
const SOFT: f32 = 16.0;
const TEARS: f32 = 0.06;
/// Over a row the black has to stand so far for it to begin to be seen, and for all of it.
const SEEN: [f32; 2] = [2.0, 19.0];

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
    /// How far the two keys have run into one, and how far the black has risen over the round key and at the other end (0 to 1).
    pub joins: f32,
    pub right: f32,
    pub left: f32,
    /// On which row the white shape lies (a fraction between two of them).
    pub lit: f32,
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
fn ramp(v: f32, a: f32, b: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// How far in a round end of what goes from `a` to `b` begins at x.
fn end(x: f32, a: f32, b: f32) -> f32 {
    let d = (x - a).min(b - x);
    if d <= 0.0 { ROUND } else if d >= ROUND { 0.0 } else { ROUND - (ROUND * ROUND - (ROUND - d).powi(2)).sqrt() }
}

impl Foot<'_> {
    /// Nothing of it is on its way: two keys.
    fn folded(&self) -> bool {
        self.joins <= 0.0 && self.right <= 0.0 && self.left <= 0.0
    }
    /// How far the black stands over the keys at x: over the round one first.
    fn rise(&self, x: f32) -> f32 {
        ROW * self.rows.len() as f32 * mix(self.right, self.left, ramp(338.0 - x, 0.0, 316.0))
    }
    /// How far the two are one. (While it stands high they are, however it goes on.)
    fn joined(&self) -> f32 {
        1.0 - (1.0 - self.joins.clamp(0.0, 1.0)) * (1.0 - ramp(self.rise(GAP), 0.0, 48.0))
    }
    /// How far in from its upper and its lower edge the black begins at x, with the two so far one.
    fn inset(x: f32, joined: f32) -> f32 {
        let out = end(x, X, X + W);
        if joined >= 1.0 {
            return out;
        }
        let two = if x < GAP { end(x, X, X + OTHER) } else { end(x, X + W - HIGH, X + W) } - out;
        // (the round ends of both stay round; between them the neck, so thick, and softly into them)
        let thick = HIGH * ((joined - TEARS) / (1.0 - TEARS)).max(0.0);
        let (least, soft) = (ROUND - thick / 2.0, SOFT * (thick / SOFT).min((HIGH - thick) / 24.0).min(1.0));
        let t = if soft > 0.0 { (0.5 + 0.5 * (least - two) / soft).clamp(0.0, 1.0) } else { on(two < least) };
        out + (mix(least, two, t) - soft * t * (1.0 - t)).max(0.0)
    }
    /// Its upper edge at x.
    fn top_at(&self, x: f32) -> f32 {
        self.y - self.rise(x) + Self::inset(x, self.joined())
    }
    /// The middle of the `n`th row; of the search, which is the last, too.
    pub fn row(&self, n: f32) -> f32 {
        self.y + HIGH / 2.0 - ROW * (self.rows.len() as f32 - n)
    }
    /// How far up any of it reaches now.
    pub fn highest(&self) -> f32 {
        self.y - ROW * self.rows.len() as f32 * self.right.max(self.left).max(0.0)
    }

    // ------------------------------------------------------------ touched

    /// What lies under a finger, as it stands in the end: `whole`, with all that is in it, and `open`, as the field.
    pub fn at(&self, [x, y]: [f32; 2], whole: bool, open: bool) -> Option<Part> {
        // (a finger may roll off it to the glass's edge)
        let from = if whole { X } else { GAP };
        let top = self.y - if whole && !open { ROW * self.rows.len() as f32 } else { 0.0 };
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
        let n = (y - self.row(0.0)) / ROW + 0.5;
        (n > -0.5).then(|| (n.max(0.0) as usize).min(self.rows.len()))
    }
    /// Where a key of it is.
    pub fn place(&self, part: Part) -> [f32; 4] {
        let (mid, y) = match part {
            Part::Row(n) => (SIGN, self.row(n as f32) - HIGH / 2.0),
            Part::Search | Part::Field => (SIGN, self.y),
            _ => (KEY, self.y),
        };
        [mid - HIGH / 2.0, y, HIGH, HIGH]
    }

    // ------------------------------------------------------------ drawn

    /// `says`: what stands on Time Machine's key, in that colour, so much of it. `field`: the search's, if that is open.
    pub fn draw(&self, cv: &mut Canvas, f: &Typography, says: &dyn Fn(&mut Canvas, Color, f32), field: Option<&Field>) {
        let look = Look::DARK;
        let (black, down, white, night) = (cv.toned(look.rest), cv.toned(st::pressed_fill(look.rest, look.down, self.time.tone)), cv.toned(look.ink), cv.is_dark());
        // (from here on every colour is what it says: on what is white in the dark one writes black, and the caret is that too)
        cv.as_it_is(|cv| {
            if self.folded() {
                let (x, y, w, h) = self.time.rect(X, self.y, OTHER, HIGH);
                cv.round_rect(st::rect(x, y, w, h), h / 2.0 * SCALE, down);
                cv.round_rect(st::rect(X + W - HIGH, self.y, HIGH, HIGH), ROUND * SCALE, black);
            } else {
                self.black(cv, black);
            }
            let inside = |cv: &mut Canvas| fp::riding(cv, self.y, |cv| self.inside(cv, f, [black, white], says));
            match field {
                Some(field) => {
                    field.dark(!night);
                    field.around(cv, f, self.typed, inside)
                }
                None => inside(cv),
            }
        });
    }
    fn inside(&self, cv: &mut Canvas, f: &Typography, [black, white]: [Color; 2], says: &dyn Fn(&mut Canvas, Color, f32)) {
        let (joined, middle) = (self.joined(), self.y + HIGH / 2.0);
        let (shut, comes) = (1.0 - ramp(joined, 0.0, 0.42), ramp(joined, 0.3, 1.0));
        if shut > 0.0 {
            says(cv, white, shut);
            sign(cv, self.sign, [KEY, middle], if self.still { None } else { Some(self.drawn) }, [black, white], shut);
        }
        if comes <= 0.0 {
            return;
        }
        let edge = self.top_at(SIGN);
        for (n, (name, word)) in self.rows.iter().enumerate() {
            let mid = self.row(n as f32);
            let there = ramp(mid - 12.0 - edge, SEEN[0], SEEN[1]);
            if let Some(ink) = p::faint(white, there) {
                sign(cv, name, [SIGN, mid], None, [black, white], there);
                f.label(cv, p::key_style(), word, WORD, mid - 10.0, ink);
            }
        }
        icon(cv, "search", SIGN, middle, 1.0, white, comes);
        icon(cv, "x", KEY, middle, self.cross.scale(ROW, ROW), mix_w(white, black, (self.cross.tone * 102.0) as u32), comes);
        let (line, room) = (middle - 10.0, KEY - BEFORE_CROSS - WORD);
        // (what was written there last is gone before what could be written is there again)
        let (written, could) = if self.leaves { (ramp(self.open, 0.5, 1.0), 1.0 - ramp(self.open, 0.0, 0.5)) } else { (1.0, 1.0) };
        if self.typed.is_empty() || self.leaves && could > 0.0 {
            select::hint(cv, f, p::key_style(), "Search", WORD, line, room, p::faint(white, 0.6 * comes * could).unwrap_or(0x01FF_FFFF));
        }
        if !self.leaves || written > 0.0 {
            select::words(cv, f, p::key_style(), self.typed, WORD, line, room, p::faint(white, comes * written).unwrap_or(0x01FF_FFFF));
        }
        // the white shape is never nearer to the edge of the black than it will be: it rides up under it, and is pushed down by it
        let mid = self.row(self.lit).max(self.y - self.rise(X) + HIGH / 2.0);
        // (and not before the two keys are one all through: it would lie over what is still between them)
        let there = ramp(self.right, 0.05, 0.45).min(ramp(joined, 0.92, 1.0)) * (1.0 - ramp(self.open, 0.0, 0.5));
        turned(cv, st::rect(X + IN, mid - ROW / 2.0, W - 2.0 * IN, ROW), there, [black, white]);
    }
    /// The black itself. Its edges are worked out for each column, and a pixel at one of them is as black as so much of it is covered.
    fn black(&self, cv: &mut Canvas, c: Color) {
        let (clip, joined) = (cv.clip(), self.joined());
        let (x0, x1) = (fp::px(X), fp::px(X + W));
        let n = (x1 - x0) as usize;
        // of each column: its edges at a few places in it, and which of its rows are black all over, or at all
        let mut edges: Vec<[f32; 2]> = Vec::with_capacity(4 * n);
        let mut columns: Vec<(usize, usize, [i32; 4])> = Vec::with_capacity(n);
        let walls = [X, X + W, GAP - APART / 2.0, GAP + APART / 2.0];
        for k in 0..n {
            let mid = X + (k as f32 + 0.5) / SCALE;
            let steep = walls[..if joined < 1.0 { 4 } else { 2 }].iter().any(|w| (mid - w).abs() < 7.0);
            let (from, parts) = (edges.len(), if steep { 8 } else { 2 });
            let mut all = [f32::MAX, f32::MIN, f32::MAX, f32::MIN];
            for s in 0..parts {
                let x = X + (k as f32 + (s as f32 + 0.5) / parts as f32) / SCALE;
                let inset = Self::inset(x, joined);
                let (top, foot) = ((self.y - self.rise(x) + inset) * SCALE, (self.y + HIGH - inset) * SCALE);
                all = [all[0].min(top), all[1].max(top), all[2].min(foot), all[3].max(foot)];
                edges.push([top, foot]);
            }
            columns.push((from, parts, [all[0].floor() as i32, all[1].ceil() as i32, all[2].floor() as i32, all[3].ceil() as i32]));
        }
        let ends = fp::px(ROUND) as usize;
        let inner = columns[ends..n - ends].iter().fold([i32::MIN, i32::MAX], |a, c| [a[0].max(c.2[1]), a[1].min(c.2[2])]);
        let rows = columns.iter().fold([i32::MAX, i32::MIN], |a, c| [a[0].min(c.2[0]), a[1].max(c.2[3])]);
        let (from, to) = ((clip.x0.max(x0) - x0) as usize, (clip.x1.min(x1) - x0).max(0) as usize);
        meter::composed(Rect::new(x0, rows[0], x1, rows[1]).intersect(clip), 1);
        for y in rows[0].max(clip.y0)..rows[1].min(clip.y1) {
            let start = y as usize * cv.w + x0 as usize;
            let line = &mut cv.px[start..start + n];
            let one = |k: usize, px: &mut Color| {
                let (at, parts, [any, full, last, foot]) = columns[k];
                if y >= full && y < last {
                    *px = c;
                } else if y >= any && y < foot {
                    let covers: f32 = edges[at..at + parts].iter().map(|e| ((y as f32 + 1.0).min(e[1]) - (y as f32).max(e[0])).clamp(0.0, 1.0)).sum();
                    *px = mix_w(*px, c, (covers / parts as f32 * 256.0).round() as u32);
                }
            };
            if y >= inner[0] && y < inner[1] {
                let (a, b) = (ends.clamp(from, to.max(from)), (n - ends).clamp(from, to.max(from)));
                (from..a).for_each(|k| one(k, &mut line[k]));
                fill_u32(&mut line[a..b], c);
                (b..to).for_each(|k| one(k, &mut line[k]));
            } else {
                (from..to).for_each(|k| one(k, &mut line[k]));
            }
        }
    }
}

fn on(b: bool) -> f32 {
    if b { 1.0 } else { 0.0 }
}
/// The sign of a kind, `t` seconds after its drawing began (None: it is drawn).
fn sign(cv: &mut Canvas, name: &str, [cx, cy]: [f32; 2], t: Option<f64>, [black, white]: [Color; 2], there: f32) {
    let (x, y) = (cx - DRAWN / 2.0, cy - DRAWN / 2.0);
    if t.is_some_and(|t| t < 0.0) || there <= 0.0 {
        return;
    }
    // (of one colour, not one that is seen through: where the tile and its line lie over each other nothing is darker)
    let of = |there: f32| mix_w(black, white, (there * 256.0).round() as u32);
    // (an icon set has drawings of its own, and none of them draws itself: `p::sign`)
    if name == ALL && fp::marks::pixels::frames(name, DRAWN * SCALE) >= 7 {
        let [a, b] = TILE.map(|v| v * DRAWN / 100.0);
        cv.round_rect_alpha(st::rect(x + a, y + a, b - a, b - a), 2.0 * SCALE, of(there), t.map_or(1.0, |t| ramp(t as f32, 0.35, 0.68)));
    }
    p::sign(cv, name, x, y, DRAWN, t.unwrap_or(f64::MAX), t.is_none(), of(there));
}
fn icon(cv: &mut Canvas, name: &str, cx: f32, cy: f32, size: f32, ink: Color, there: f32) {
    let Some(ink) = p::faint(ink, there) else { return };
    p::icon_about(cv, name, [cx, fp::snap(cy)], (LINES * size * 4.0).round() / 4.0, 1.7, ink);
}
/// What is black in `r`, with its round ends, is white, and what is white is black, `there` of it: so a word is right on both sides of an edge that is on its way over it.
fn turned(cv: &mut Canvas, r: Rect, there: f32, [black, white]: [Color; 2]) {
    let part = r.intersect(cv.clip());
    if there <= 0.0 || part.is_empty() {
        return;
    }
    let share = |c: f32| (c * there * 256.0).round() as u32;
    let other = |v: Color| [0, 8, 16].iter().fold(0xFF00_0000, |all, k| {
        let of = |c: Color| (c >> k & 255) as i32;
        all | ((of(black) + of(white) - of(v)).clamp(0, 255) as u32) << k
    });
    let (round, cy, all) = (r.height() as f32 / 2.0, (r.y0 + r.y1) as f32 / 2.0, share(1.0));
    let mids = [r.x0 as f32 + round, r.x1 as f32 - round];
    for y in part.y0..part.y1 {
        let dy = y as f32 + 0.5 - cy;
        let start = y as usize * cv.w;
        // (most of it is one colour)
        let (mut was, mut is) = (black, mix_w(black, other(black), all));
        for x in part.x0..part.x1 {
            let (px, mid) = (&mut cv.px[start + x as usize], x as f32 + 0.5);
            let dx = (mids[0] - mid).max(mid - mids[1]).max(0.0);
            if dx > 0.0 && dx * dx + dy * dy > (round - 0.5).powi(2) {
                let c = (round + 0.5 - dx.hypot(dy)).clamp(0.0, 1.0);
                if c > 0.0 {
                    *px = mix_w(*px, other(*px), share(c));
                }
                continue;
            }
            if *px != was {
                (was, is) = (*px, mix_w(*px, other(*px), all));
            }
            *px = is;
        }
    }
    meter::composed(part, 1);
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROWS: [(&str, &str); 4] = [(ALL, "All"), ("look", "Looks"), ("motion", "Animations"), ("gesture", "Gestures")];
    /// As many as there can be: every category there is, and whole systems.
    const MOST: [(&str, &str); 7] = [(ALL, "All"), ("look", "Looks"), ("motion", "Animations"), ("gesture", "Gestures"), ("smile", "Fun"), ("dots", "Other"), ("system", "Systems")];
    fn foot(rows: &'static [(&'static str, &'static str)]) -> Foot<'static> {
        Foot { y: super::super::bar::TOP, rows, joins: 0.0, right: 0.0, left: 0.0, lit: 0.0, open: 0.0, typed: "", leaves: false, sign: ALL, drawn: 9.0, still: true, time: Pressed::default(), cross: Pressed::default() }
    }
    fn up(rows: &'static [(&'static str, &'static str)]) -> Foot<'static> {
        Foot { joins: 1.0, right: 1.0, left: 1.0, ..foot(rows) }
    }
    const PAGE: Color = 0xFF30_60C0;
    fn picture(foot: &Foot, dark: bool) -> Canvas {
        let mut cv = Canvas::new(crate::W, crate::H);
        cv.in_the_dark(dark);
        let all = cv.bounds();
        cv.fill(all, PAGE);
        foot.draw(&mut cv, &Typography::load(), &|_, _, _| {}, None);
        cv
    }
    fn grey(cv: &Canvas, x: f32, y: f32) -> u32 {
        cv.get(fp::px(x), fp::px(y)) & 0xFF
    }

    /// Two black keys, 12 from the glass and 8 from each other, as round as any key; the black that rises is as wide as both, 6 round the white shape, and round about the same middle as that. As many kinds as there can be stand in it.
    #[test]
    fn it_is_two_keys_and_one_black_with_a_row_for_each_kind() {
        assert_eq!((X, OTHER, APART, HIGH, X + W), (12.0, 264.0, 8.0, 64.0, 348.0));
        assert_eq!((ROW / 2.0 + IN, GAP), (ROUND, 280.0));
        for rows in [&ROWS[..], &MOST[..]] {
            let (n, foot) = (rows.len() as f32, up(if rows.len() == 4 { &ROWS } else { &MOST }));
            assert_eq!((foot.row(0.0) - ROW / 2.0 - foot.highest(), foot.row(n), foot.highest()), (IN, 756.0, 724.0 - 52.0 * n));
            assert!(foot.highest() > st::BELOW);
        }
        let f = Typography::load();
        assert!(MOST.iter().all(|(_, word)| WORD + f.width(p::key_style(), word) < KEY - BEFORE_CROSS), "all of every word");
        assert!(MOST.iter().all(|(sign, _)| p::has_sign(sign)));
    }

    /// (From the picture in which it begins to move to the last: no line steps where one way of drawing it takes over from the other.) As two keys and as one black it has the edges of the boxes it looks like.
    #[test]
    fn its_edges_are_those_of_a_key_and_of_a_box() {
        for dark in [false, true] {
            let rest = picture(&foot(&ROWS), dark);
            let begins = picture(&Foot { joins: 0.001, sign: "none", ..foot(&ROWS) }, dark);
            let mut signs = 0;
            for (i, (a, b)) in rest.px.iter().zip(&begins.px).enumerate() {
                let (x, y) = ((i % crate::W) as f32 / 2.0, (i / crate::W) as f32 / 2.0);
                if (KEY - 16.0..KEY + 16.0).contains(&x) && (740.0..772.0).contains(&y) {
                    signs += usize::from(a != b);
                    continue;
                }
                assert!((0..3).all(|k| (a >> (8 * k) & 255).abs_diff(b >> (8 * k) & 255) <= 60), "{dark}: {x}, {y}: {a:08x} {b:08x}");
            }
            let mut boxed = Canvas::new(crate::W, crate::H);
            boxed.in_the_dark(dark);
            let all = boxed.bounds();
            boxed.fill(all, PAGE);
            boxed.round_rect(st::rect(X, 516.0, W, 272.0), ROUND * SCALE, Look::DARK.rest);
            let black = picture(&Foot { rows: &ROWS, ..up(&ROWS) }, dark);
            for y in fp::px(510.0)..1600 {
                for x in (0..fp::px(X + 5.0)).chain(fp::px(X + W - 5.0)..720) {
                    let (a, b) = (black.get(x, y), boxed.get(x, y));
                    assert!((0..3).all(|k| (a >> (8 * k) & 255).abs_diff(b >> (8 * k) & 255) <= 60), "{dark}: {x}, {y}: {a:08x} {b:08x}");
                }
            }
            assert!(signs < 2000);
        }
    }

    /// What is black is white in the dark, and what is written on it black there; the white shape has it the other way round, in both.
    #[test]
    fn the_chosen_one_stands_the_other_way_round() {
        for (dark, ground) in [(false, 0u32), (true, 255)] {
            let cv = picture(&Foot { lit: 1.0, ..up(&ROWS) }, dark);
            let foot = up(&ROWS);
            let near = |v: u32, to: u32| v.abs_diff(to) < 24;
            assert!(near(grey(&cv, 250.0, foot.row(0.0)), ground) && near(grey(&cv, 250.0, foot.row(1.0)), 255 - ground), "{dark}");
            // (the word of each is there, all of its light)
            for n in 0..4 {
                let mid = fp::px(foot.row(n as f32));
                let ink = (fp::px(WORD)..fp::px(WORD + 30.0)).flat_map(|x| (mid - 16..mid + 16).map(move |y| (x, y))).filter(|(x, y)| near(cv.get(*x, *y) & 0xFF, if n == 1 { ground } else { 255 - ground })).count();
                assert!(ink > 60, "{dark} {n}: {ink}");
            }
        }
    }

    /// Wherever it is on its way: it is one piece as soon as it stands higher than the keys, its two ends are never apart by more than there is, a row is only seen where the black is, and the white shape is always inside it.
    #[test]
    fn nothing_in_it_is_ever_outside_the_black() {
        for k in 0..=24 {
            for lag in [0.0, 0.15, 0.3] {
                for lit in [0.0, 1.5, 3.0, 4.0] {
                    let right = k as f32 / 24.0;
                    let foot = Foot { joins: (right * 3.0).min(1.0), right, left: (right - lag).max(0.0), lit, ..foot(&ROWS) };
                    let now = picture(&foot, false);
                    for x in (0..720).step_by(3) {
                        let top = if (24..696).contains(&x) { foot.top_at(x as f32 / SCALE).min(foot.top_at((x + 1) as f32 / SCALE)) } else { 800.0 };
                        for y in (1000..(top * SCALE) as i32 - 2).chain(1577..1600) {
                            // (a hundredth of a pixel at a slope is no pixel)
                            assert!((0..3).all(|k| (now.get(x, y) >> (8 * k) & 255).abs_diff(PAGE >> (8 * k) & 255) <= 6), "{right} {lag} {lit}: at {x}, {y}: {:08x}, its edge at {}", now.get(x, y), top * SCALE);
                        }
                    }
                }
            }
        }
    }

    /// The two run into one from the middle of what is between them: the neck gets thicker and never thinner, and the round ends of both stay round until it has them.
    #[test]
    fn the_two_keys_run_into_one() {
        let thick = |j: f32| HIGH - 2.0 * Foot::inset(GAP, j);
        let mut was = 0.0;
        for k in 0..=100 {
            let j = k as f32 / 100.0;
            let now = thick(j);
            assert!(now >= was - 1e-3 && now - was < 9.0, "{j}: {was} {now}");
            was = now;
            assert!((X as i32..=(X + W) as i32).all(|x| (0.0..=ROUND + 0.01).contains(&Foot::inset(x as f32, j))));
        }
        assert_eq!((thick(0.0), thick(TEARS), thick(1.0)), (0.0, 0.0, HIGH));
        // (far from it nothing of either moves)
        assert!((0..=20).all(|k| [X + 3.0, X + 20.0, 200.0, X + W - 3.0].iter().all(|x| (Foot::inset(*x, k as f32 / 20.0) - Foot::inset(*x, 0.0)).abs() < 0.01)));
    }

    /// (28 December, picture by picture: a search was over, the kinds rose again, and in their lowest row still stood what had been looked for.)
    #[test]
    fn what_was_looked_for_goes_with_the_field() {
        let of = |open: f32, typed: &'static str, leaves: bool| picture(&Foot { open, typed, leaves, ..up(&ROWS) }, false);
        assert!(of(0.0, "vio", true).px[..] == of(0.0, "", false).px[..], "nothing of it is left");
        assert!(of(1.0, "vio", true).px[..] == of(1.0, "vio", false).px[..], "and it does not jump as it begins to go");
    }

    #[test]
    fn a_finger_finds_what_stands_there() {
        let (shut, open) = (foot(&ROWS), up(&ROWS));
        let at = |x: f32, y: f32| shut.at([x, y], false, false);
        assert_eq!([at(316.0, 756.0), at(282.0, 798.0), at(270.0, 756.0), at(316.0, 700.0)], [Some(Part::Key), Some(Part::Key), None, None]);
        let at = |x: f32, y: f32| open.at([x, y], true, false);
        assert_eq!([at(100.0, 520.0), at(340.0, 595.0), at(20.0, 650.0), at(180.0, 700.0)], [0, 1, 2, 3].map(|n| Some(Part::Row(n))));
        assert_eq!([at(100.0, 756.0), at(270.0, 790.0), at(300.0, 756.0), at(100.0, 510.0), at(6.0, 600.0)], [Some(Part::Search), Some(Part::Search), Some(Part::Back), None, None]);
        let field = Foot { y: 498.0, ..open };
        assert_eq!([field.at([100.0, 530.0], true, true), field.at([316.0, 530.0], true, true), field.at([100.0, 480.0], true, true)], [Some(Part::Field), Some(Part::Cross), None]);
        // (a finger that slides: over all of them there is none, under them the last)
        assert_eq!([open.row_at(470.0), open.row_at(505.0), open.row_at(600.0), open.row_at(799.0)], [None, Some(0), Some(1), Some(4)]);
    }
}
