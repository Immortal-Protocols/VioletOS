//! The bar at the foot of a store's first pages, always there (940 of the canvas, companion/mac/taste/os-store/v26; the owner, 28 December: "I actually think the App Store categories and general bar should sit at the bottom, be
//! a bit larger too and fixed at the bottom"), the App Store's. It is grey as every key and box is, solid over whatever scrolls under it, and a step lighter than the page in the dark. (For an hour it was black: "I think it can be grey so the
//! contrast is not this brutal black on the white".) At its left the search's sign, beside it the kinds, the chosen one in a white shape. Until version 26 it was a row at the head (651) under which what scrolls went out of sight.
//!
//! The same bar is the field of the search (`open`: the words go, what could be written comes, and it goes up with the keyboard as one with it). It holds behind the phone key the two words that lie there (`behind`), and in
//! the place of the search the way back. Nothing in it moves for either: a word gets paler where it stands, or clear. Only the white shape goes from word to word, with the page.
//!
//! Its measures: 12 from the glass on three sides, as all that stands at the foot, 64 high; the white shape 6 in from it, so it is round as the bar is, less those 6; 15 beside the word in it, and between two words what is left,
//! the same everywhere.
//!
//! (The OS Store had the same for some hours, folded into a round key at first. What it has now is foot.rs.)
use crate::{
    faceplate::{self as fp, studio as st, touch::Pressed, Typography, SCALE},
    keyboard::Keyboard,
    select,
    shop::{
        parts::{self as p, INK, SOFT_TILE},
        turn::ramp,
    },
    Canvas,
};

pub const X: f32 = st::FOOT_SIDE;
pub const W: f32 = 360.0 - 2.0 * X;
pub const HIGH: f32 = 64.0;
/// Where it stands: its upper edge. (With a keyboard it goes up by `keyboard::FOOT_WAY`.)
pub const TOP: f32 = 800.0 - st::FOOT_BOTTOM - HIGH;
/// The last of what scrolls comes to stand so far over it.
pub const CLEAR: f32 = 24.0;

/// Round the white shape, how high that is, and the room beside the word in it.
const IN: f32 = 6.0;
const SHAPE: f32 = HIGH - 2.0 * IN;
const BESIDE: f32 = 15.0;
/// Where the words may stand: the glass has its place before them.
pub const FROM: f32 = X + IN + 46.0;
const TO: f32 = X + W - IN;
/// The middle of the glass and of the cross, each in the middle of its end of the bar.
const GLASS: f32 = X + HIGH / 2.0;
const CROSS: f32 = X + W - HIGH / 2.0;
/// What is written begins 8 after the glass, and ends so far before the cross.
const WRITES: f32 = 18.0;
const BEFORE_CROSS: f32 = 22.0;
/// The line all its words stand on, under its upper edge.
const LINE: f32 = HIGH / 2.0 - 10.0;
/// The words in it, and the white shape round each of them, from where to where: the word with `BESIDE` on both sides.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Words {
    names: Vec<&'static str>,
    shapes: Vec<(f32, f32)>,
}
impl Words {
    /// `all`: each word and how wide it is. The first begins at `from`, the last ends as far from the bar's end as from over it, and there is as much between any two words as between any other two.
    pub fn of(all: &[(&'static str, f32)], from: f32) -> Words {
        let free = (TO - from - 2.0 * BESIDE - all.iter().map(|w| w.1).sum::<f32>()) / (all.len().max(2) - 1) as f32;
        let mut x = from + BESIDE;
        let shapes = all.iter().map(|(_, w)| {
            let shape = (x - BESIDE, x + w + BESIDE);
            x += w + free;
            shape
        }).collect();
        Words { names: all.iter().map(|w| w.0).collect(), shapes }
    }
    /// Two, each with a half of the room.
    pub fn halves(names: [&'static str; 2]) -> Words {
        let mid = (FROM + TO) / 2.0;
        Words { names: names.into(), shapes: vec![(FROM, mid), (mid, TO)] }
    }
    /// The shape that stands at `at` (a fraction between two of them).
    fn between(&self, at: f32) -> (f32, f32) {
        let all = &self.shapes;
        if all.is_empty() {
            return (FROM, FROM);
        }
        let n = (at.max(0.0) as usize).min(all.len() - 1);
        let (a, b) = (all[n], all[(n + 1).min(all.len() - 1)]);
        let t = (at - n as f32).clamp(0.0, 1.0);
        (mix(a.0, b.0, t), mix(a.1, b.1, t))
    }
    /// The other way round: where a shape stands whose middle is at `x`.
    fn place(&self, x: f32) -> f32 {
        let mid = |n: usize| (self.shapes[n].0 + self.shapes[n].1) / 2.0;
        let n = (1..self.shapes.len() - 1).rev().find(|n| x >= mid(*n)).unwrap_or(0);
        n as f32 + (x - mid(n)) / (mid(n + 1) - mid(n))
    }
    /// The one a finger at `x` means: half of what is between two words belongs to each.
    fn meant(&self, x: f32) -> usize {
        (1..self.shapes.len()).rev().find(|n| x >= (self.shapes[n - 1].1 + self.shapes[*n].0) / 2.0).unwrap_or(0)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Bar<'a> {
    /// Its upper edge now.
    pub y: f32,
    pub open: f32,
    pub behind: f32,
    pub kinds: &'a Words,
    pub sides: Option<&'a Words>,
    /// Where the white shape stands: among the kinds, and among the two words.
    pub kind: f32,
    pub side: f32,
    pub typed: &'a str,
    /// How the glass (or the way back in its place) and the cross stand under a finger.
    pub glass: Pressed,
    pub cross: Pressed,
}
impl<'a> Bar<'a> {
    pub fn new(kinds: &'a Words) -> Bar<'a> {
        Bar { y: TOP, open: 0.0, behind: 0.0, kinds, sides: None, kind: 0.0, side: 0.0, typed: "", glass: Pressed::default(), cross: Pressed::default() }
    }
}
/// Its upper edge while `keys` are where they are. (Those that were never asked up say that they stand.)
pub fn top(keys: &Keyboard, open: bool) -> f32 {
    fp::snap(TOP - if open || keys.moving() { crate::keyboard::FOOT_WAY * keys.up() } else { 0.0 })
}

/// So far under its upper edge the page behind it is drawn, and from there on there is only its ground: at the foot of the glass to that, and on a keyboard no further than the bar's round ends let one see. (What lay between it and the keys was drawn
/// for every picture as well.)
pub fn deep(keys: &Keyboard, open: bool) -> f32 {
    800.0 - TOP - if open || keys.moving() { (800.0 - TOP - HIGH + 18.0) * keys.up() } else { 0.0 }
}

/// What of it a finger touches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    /// The glass; behind the phone key the way back.
    Glass,
    /// The field, open.
    Field,
    Cross,
    Kind(usize),
    Side(usize),
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

impl Bar<'_> {
    /// The white shape: its left and right end.
    fn shape(&self) -> (f32, f32) {
        let a = self.kinds.between(self.kind);
        let Some(sides) = self.sides.filter(|_| self.behind > 0.0) else { return a };
        let b = sides.between(self.side);
        (mix(a.0, b.0, self.behind), mix(a.1, b.1, self.behind))
    }

    pub fn draw(&self, cv: &mut Canvas, f: &Typography) {
        cv.round_rect(st::rect(X, self.y, W, HIGH), HIGH / 2.0 * SCALE, st::TILE);
        fp::riding(cv, self.y, |cv| self.inside(cv, f));
    }
    fn inside(&self, cv: &mut Canvas, f: &Typography) {
        let (line, middle) = (self.y + LINE, self.y + HIGH / 2.0);
        let shut = 1.0 - ramp(self.open, 0.0, 0.4);
        let (left, right) = self.shape();
        p::capsule_between(cv, left, right, self.y + IN, SHAPE, st::thumb(cv), shut);
        words(cv, f, line, self.kinds, (left, right), shut * (1.0 - ramp(self.behind, 0.02, 0.42)));
        if let Some(sides) = self.sides {
            words(cv, f, line, sides, (left, right), ramp(self.behind, 0.5, 0.95));
        }
        // the glass: a key by itself, and in the field its sign; behind the phone key it gives its place to the way back
        if self.open <= 0.0 {
            held(cv, self.glass, GLASS, self.y);
        }
        let there = 1.0 - ramp(self.behind, 0.0, 0.45);
        sign(cv, "search", [GLASS, middle], self.glass, INK, there);
        sign(cv, "left", [GLASS, middle], self.glass, INK, ramp(self.behind, 0.5, 0.95));
        // what could be written, or is (open it is in hand, and has its own caret, wherever in it one writes: crate::select)
        let field = ramp(self.open, 0.4, 0.85) * there;
        let writes = GLASS + WRITES;
        let room = CROSS - BEFORE_CROSS - writes;
        if field > 0.0 && self.typed.is_empty() {
            select::hint(cv, f, p::body(), "Search", writes, line, room, p::faint(SOFT_TILE, field).unwrap_or(0x01FF_FFFF));
        }
        select::words(cv, f, p::body(), self.typed, writes, line, room, p::faint(INK, field).unwrap_or(0x01FF_FFFF));
        sign(cv, "x", [CROSS, middle], self.cross, crate::mix(INK, SOFT_TILE, self.cross.tone), field);
    }

    /// What lies under a finger, with its upper edge at `y`; `open` and `behind` as they will be, wherever it is on its way there.
    pub fn at(&self, [x, ty]: [f32; 2], open: bool, behind: bool) -> Option<Part> {
        // (a finger may roll off it to the glass's edge)
        if !(self.y..self.y + HIGH + st::FOOT_BOTTOM).contains(&ty) || !(X..X + W).contains(&x) {
            return None;
        }
        Some(match (open, behind) {
            (true, false) if x >= X + W - HIGH => Part::Cross,
            (true, false) => Part::Field,
            _ if x < FROM => Part::Glass,
            (_, true) => Part::Side(self.sides.map_or(0, |s| s.meant(x))),
            _ => Part::Kind(self.kinds.meant(x)),
        })
    }
    /// Where a key of it is: the glass, or the cross.
    pub fn place(&self, part: Part) -> [f32; 4] {
        [if part == Part::Cross { CROSS } else { GLASS } - HIGH / 2.0, self.y, HIGH, HIGH]
    }

    /// Where the white shape stands while a finger at `x` holds it, `from` where in it it was taken (0: its middle).
    pub fn held_at(&self, x: f32, from: f32, behind: bool) -> f32 {
        match self.sides.filter(|_| behind) {
            Some(sides) => sides.place(x - from),
            None => self.kinds.place(x - from),
        }
    }
    /// How far from the shape's middle a finger at `x` is; None: it is not on it.
    pub fn on_shape(&self, x: f32) -> Option<f32> {
        let (a, b) = self.shape();
        (a..b).contains(&x).then_some(x - (a + b) / 2.0)
    }
}

/// Each word in the middle of its shape: soft on the grey, and black on the white shape from `white.0` to `white.1`, wherever that is on its way over it.
fn words(cv: &mut Canvas, f: &Typography, line: f32, all: &Words, white: (f32, f32), there: f32) {
    let [a, b] = [white.0, white.1].map(fp::px);
    let clip = cv.clip();
    for (word, shape) in all.names.iter().zip(&all.shapes) {
        let [from, to] = [shape.0, shape.1].map(fp::px);
        for (x0, x1, ink) in [(from, to.min(a), SOFT_TILE), (from.max(a), to.min(b), INK), (from.max(b), to, SOFT_TILE)] {
            if let Some(ink) = p::faint(ink, there).filter(|_| x1 > x0) {
                cv.set_clip(clip.intersect(crate::Rect::new(x0, clip.y0, x1, clip.y1)));
                p::mid(cv, f, p::body(), word, (shape.0 + shape.1) / 2.0, line, ink);
            }
        }
    }
    cv.set_clip(clip);
}
/// A key of the bar under a finger.
fn held(cv: &mut Canvas, pressed: Pressed, mid: f32, y: f32) {
    if pressed.tone > 0.0 {
        let (x, y, w, h) = pressed.rect(mid - SHAPE / 2.0, y + IN, SHAPE, SHAPE);
        cv.round_rect_alpha(st::rect(x, y, w, h), h / 2.0 * SCALE, INK, 0.06 * pressed.tone);
    }
}
fn sign(cv: &mut Canvas, name: &str, [cx, cy]: [f32; 2], pressed: Pressed, ink: crate::Color, there: f32) {
    let Some(ink) = p::faint(ink, there) else { return };
    let side = (22.0 * pressed.scale(SHAPE, SHAPE) * 4.0).round() / 4.0;
    p::icon_about(cv, name, [cx, fp::snap(cy)], side, 1.7, ink);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The App Store's words.
    const KINDS: [(&str, f32); 4] = [("Games", 48.7), ("Tools", 38.5), ("Media", 42.8), ("Other", 38.9)];
    fn two() -> [Words; 2] {
        [Words::of(&KINDS, FROM), Words::halves(["My apps", "Leaderboard"])]
    }
    fn of(w: &[Words; 2]) -> Bar<'_> {
        Bar { sides: Some(&w[1]), ..Bar::new(&w[0]) }
    }

    fn picture(bar: Bar) -> Canvas {
        let mut cv = Canvas::new(crate::W, crate::H);
        cv.fill(cv.bounds(), st::GROUND);
        bar.draw(&mut cv, &Typography::load());
        cv
    }

    /// (The owner: "a bit larger too": it was 52 high, and is 64.)
    #[test]
    fn it_is_one_bar_at_the_foot_with_room_beside_each_word() {
        let (f, [kinds, sides]) = (Typography::load(), two());
        for (word, w) in KINDS {
            assert!((f.width(p::body(), word) - w).abs() < 0.1, "{word}: {}", f.width(p::body(), word));
        }
        assert_eq!((X, TOP, W, HIGH, 800.0 - TOP - HIGH), (12.0, 724.0, 336.0, 64.0, 12.0), "12 from the glass on three sides");
        assert_eq!((SHAPE, GLASS - X, X + W - CROSS), (52.0, 32.0, 32.0));
        let all = &kinds.shapes;
        assert_eq!((all[0].0, (all[3].1 - TO).abs() < 0.01), (64.0, true), "6 before the bar's end, as over and under it");
        for (shape, (_, w)) in all.iter().zip(KINDS) {
            assert!(((shape.1 - shape.0 - w) / 2.0 - 15.0).abs() < 0.01, "{shape:?}");
        }
        let gaps: Vec<f32> = all.windows(2).map(|s| s[1].0 - s[0].1 + 2.0 * BESIDE).collect();
        assert!(gaps.iter().all(|g| (g - gaps[0]).abs() < 0.01 && *g > 26.0), "as much between any two words: {gaps:?}");
        assert!(all.windows(2).all(|s| s[1].0 + BESIDE - s[0].1 > 11.0), "the shape is never near the next word: {all:?}");
        for (word, shape) in sides.names.iter().zip(&sides.shapes) {
            assert!((shape.1 - shape.0 - f.width(p::body(), word)) / 2.0 > 24.0, "{word}");
        }
    }

    #[test]
    fn a_finger_finds_what_stands_there() {
        let w = two();
        let at = |x: f32, y: f32| of(&w).at([x, y], false, false);
        assert_eq!([at(30.0, 756.0), at(60.0, 726.0), at(103.0, 787.0), at(180.0, 756.0), at(250.0, 730.0), at(340.0, 798.0)], [Some(Part::Glass), Some(Part::Glass), Some(Part::Kind(0)), Some(Part::Kind(1)), Some(Part::Kind(2)), Some(Part::Kind(3))]);
        assert_eq!((at(180.0, 723.0), at(4.0, 756.0)), (None, None));
        let open = |x: f32| Bar { y: 498.0, ..of(&w) }.at([x, 530.0], true, false);
        assert_eq!([open(30.0), open(200.0), open(282.0), open(286.0)], [Some(Part::Field), Some(Part::Field), Some(Part::Field), Some(Part::Cross)]);
        let behind = |x: f32| of(&w).at([x, 756.0], false, true);
        assert_eq!([behind(20.0), behind(70.0), behind(202.0), behind(204.0)], [Some(Part::Glass), Some(Part::Side(0)), Some(Part::Side(0)), Some(Part::Side(1))]);
    }

    #[test]
    fn a_finger_that_holds_the_white_shape_has_it_where_it_is() {
        let w = two();
        for kind in [0.0, 0.4, 1.0, 1.7, 2.5, 3.0] {
            let bar = Bar { kind, ..of(&w) };
            let (a, b) = bar.shape();
            let mid = (a + b) / 2.0;
            assert!((bar.held_at(mid + 6.0, 6.0, false) - kind).abs() < 0.02, "{kind}");
            assert_eq!((bar.on_shape(mid).map(|d| d.abs() < 1e-3), bar.on_shape(b + 1.0)), (Some(true), None));
        }
        assert!(of(&w).held_at(12.0, 0.0, false) < 0.0 && of(&w).held_at(352.0, 0.0, false) > 3.0, "past its ends it says so");
    }

    /// It opens into the field, and into the two words behind the phone key: nothing stands anywhere else on the way than at its end, and the bar round it is the same in every picture.
    #[test]
    fn nothing_in_it_moves_for_the_search_or_the_phone_key() {
        let w = two();
        const TOP2: i32 = TOP as i32 * 2;
        // (the columns with print in them, from the darkest on)
        let inked = |cv: &Canvas, x: std::ops::Range<i32>| -> Vec<i32> {
            let deep = |x: i32| (TOP2 + 40..TOP2 + 88).map(|y| 0xF0u32.saturating_sub(cv.get(x, y) & 255)).max().unwrap();
            let most = x.clone().map(deep).max().unwrap();
            x.filter(|x| deep(*x) * 2 > most).collect()
        };
        let (shut, open, behind) = (picture(of(&w)), picture(Bar { open: 1.0, ..of(&w) }), picture(Bar { behind: 1.0, ..of(&w) }));
        let (glass, hint, sides) = ((60..116), (126..250), (430..660));
        for n in 1..20 {
            let k = n as f32 / 20.0;
            let now = picture(Bar { open: k, ..of(&w) });
            // (over, under and beside what stands in it)
            for y in (TOP2 - 20..TOP2 + 12).chain(TOP2 + 117..1600) {
                assert!((0..720).step_by(9).all(|x| now.get(x, y) == shut.get(x, y)), "{k}: row {y}");
            }
            assert_eq!(crate::still::differs(&shut, crate::Rect::new(glass.start, TOP2 + 12, glass.end, TOP2 + 116), &now, (0, 0)), None, "{k}: the glass stands");
            if k > 0.55 {
                assert_eq!(inked(&now, hint.clone()), inked(&open, hint.clone()), "{k}: what could be written");
            }
            let now = picture(Bar { behind: k, ..of(&w) });
            if k > 0.65 {
                assert_eq!(inked(&now, sides.clone()), inked(&behind, sides.clone()), "{k}: the word the white shape does not go over");
            }
        }
    }
}
