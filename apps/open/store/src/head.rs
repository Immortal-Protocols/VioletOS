//! What stands at the head of the first pages, under the name and the two round keys: one row (651 of the canvas, companion/mac/taste/os-store/v22). At its left a key with the search's sign,
//! beside it the four kinds, the chosen one in a white shape. All of it stands, the name and the keys too, and what scrolls goes softly out of sight under the row. (The owner, 27 December, late:
//! "651 one row is good but probably all should be sticky actually … also slightly increase spacing on these superellipse shapes on the nav thing". Until then it was a box of two lines that
//! became one as the page went up; for as long as it was on its way there the page had no soft edge under it: "when switching between categories the blur disappears at the top edge".)
//!
//! The same row is the field of the search (`open`: the words go, what could be written comes), and behind the phone key it holds the two words that lie there (`behind`). Nothing of it moves for
//! either: a word gets paler where it stands, or clear. Only the white shape goes from word to word, with the page.
//!
//! Its measures: as wide as what scrolls, 8 under the round keys, 52 high; the white shape 4 in from it on every side, so it is round as the row is, less those 4; 17 beside the word in it,
//! and between two words what is left, the same everywhere. What scrolls begins 20 under it, and 12 where one searches, as under every field.
use crate::shelf::KINDS;
use violet::{
    faceplate::{self as fp, studio as st, touch::Pressed, Typography, SCALE},
    select,
    shop::{
        parts::{self as p, INK, SOFT_TILE, TW, TX},
        turn::ramp,
    },
    Canvas,
};

const TOP: f32 = st::HEAD_END + 8.0;
const HIGH: f32 = 52.0;
/// Where it ends: what scrolls is out of sight from there on.
pub const LOW: f32 = TOP + HIGH;
/// What scrolls begins there; and what was found, with the field over it.
pub const FIRST: f32 = LOW + 20.0;
pub const FOUND: f32 = LOW + 12.0;

/// Round the white shape, how high that is, and the room beside the word in it.
const IN: f32 = 4.0;
const SHAPE: f32 = HIGH - 2.0 * IN;
const BESIDE: f32 = 17.0;
/// Where the words may stand: the glass has a place as wide as it is high before them.
const FROM: f32 = TX + IN + SHAPE;
const TO: f32 = TX + TW - IN;
/// The middle of the glass and of the cross, each in the middle of its end of the row; and of all that stands in it.
const GLASS: f32 = TX + HIGH / 2.0;
const CROSS: f32 = TX + TW - HIGH / 2.0;
const MIDDLE: f32 = TOP + HIGH / 2.0;
/// What is written begins 8 after the glass, and has so much room.
const WRITES: f32 = GLASS + 18.0;
const ROOM: f32 = CROSS - 22.0 - WRITES;
/// The line all its words stand on.
const LINE: f32 = MIDDLE - 10.0;

pub const SIDES: [&str; 2] = ["My apps", "Leaderboard"];
/// How wide the kinds are (a test holds them to the typeface).
const KINDS_W: [f32; 4] = [48.7, 38.5, 42.8, 38.9];

#[derive(Clone, Copy, Debug, Default)]
pub struct Head<'a> {
    pub open: f32,
    pub behind: f32,
    /// Where the white shape stands: among the kinds, and among the two words.
    pub kind: f32,
    pub side: f32,
    pub typed: &'a str,
    /// How the glass and the cross stand under a finger.
    pub glass: Pressed,
    pub cross: Pressed,
}

/// What of it a finger touches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Part {
    /// The glass.
    Glass,
    /// The field, open.
    Field,
    Cross,
    Kind(usize),
    Side(usize),
}

/// The white shape round each of the kinds, from where to where: its word with `BESIDE` on both sides. The first begins where the glass's place ends, the last ends as far from the row's end
/// as from over it, and there is as much between any two words as between any other two.
fn kinds() -> [(f32, f32); 4] {
    let free = (TO - FROM - 2.0 * BESIDE - KINDS_W.iter().sum::<f32>()) / 3.0;
    let mut x = FROM + BESIDE;
    KINDS_W.map(|w| {
        let shape = (x - BESIDE, x + w + BESIDE);
        x += w + free;
        shape
    })
}
/// Behind the phone key there are two, each a half of the row.
fn sides() -> [(f32, f32); 2] {
    let mid = (TX + IN + TO) / 2.0;
    [(TX + IN, mid), (mid, TO)]
}
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
/// The shape that stands at `at` (a fraction between two of them).
fn between(all: &[(f32, f32)], at: f32) -> (f32, f32) {
    let n = (at.max(0.0) as usize).min(all.len() - 1);
    let (a, b) = (all[n], all[(n + 1).min(all.len() - 1)]);
    let t = (at - n as f32).clamp(0.0, 1.0);
    (mix(a.0, b.0, t), mix(a.1, b.1, t))
}
/// The other way round: where a shape stands whose middle is at `x`.
fn place(all: &[(f32, f32)], x: f32) -> f32 {
    let mid = |n: usize| (all[n].0 + all[n].1) / 2.0;
    let n = (1..all.len() - 1).rev().find(|n| x >= mid(*n)).unwrap_or(0);
    n as f32 + (x - mid(n)) / (mid(n + 1) - mid(n))
}
/// The one a finger at `x` means: half of what is between two words belongs to each.
fn meant(all: &[(f32, f32)], x: f32) -> usize {
    (1..all.len()).rev().find(|n| x >= (all[n - 1].1 + all[*n].0) / 2.0).unwrap_or(0)
}

impl Head<'_> {
    /// The white shape: its left and right end.
    fn shape(&self) -> (f32, f32) {
        let (a, b) = (between(&kinds(), self.kind), between(&sides(), self.side));
        (mix(a.0, b.0, self.behind), mix(a.1, b.1, self.behind))
    }

    pub fn draw(&self, cv: &mut Canvas, f: &Typography) {
        // (the same grey whatever passes under it, as the round keys: the owner, 28 December, of what "changes color on scroll")
        cv.round_rect(st::rect(TX, TOP, TW, HIGH), HIGH / 2.0 * SCALE, st::TILE);
        let shut = 1.0 - ramp(self.open, 0.0, 0.4);
        let (left, right) = self.shape();
        p::capsule_between(cv, left, right, TOP + IN, SHAPE, st::thumb(cv), shut);
        words(cv, f, &kinds(), &KINDS.map(|k| k.0), self.kind, shut * (1.0 - ramp(self.behind, 0.02, 0.42)));
        words(cv, f, &sides(), &SIDES, self.side, ramp(self.behind, 0.5, 0.95));
        let there = 1.0 - ramp(self.behind, 0.0, 0.45);
        let Some(ink) = p::faint(INK, there) else { return };
        // the glass: a key by itself, and in the field its sign
        if self.glass.tone > 0.0 && self.open <= 0.0 {
            let (x, y, w, h) = self.glass.rect(GLASS - SHAPE / 2.0, TOP + IN, SHAPE, SHAPE);
            cv.round_rect_alpha(st::rect(x, y, w, h), h / 2.0 * SCALE, INK, 0.06 * self.glass.tone);
        }
        sign(cv, "search", GLASS, self.glass, ink);
        // what could be written, or is (open it is in hand, and has its own caret, wherever in it one writes: violet::select)
        let field = ramp(self.open, 0.4, 0.85) * there;
        if let Some(ink) = p::faint(SOFT_TILE, field).filter(|_| self.typed.is_empty()) {
            select::hint(cv, f, p::body(), "Search", WRITES, LINE, ROOM, ink);
        }
        select::words(cv, f, p::body(), self.typed, WRITES, LINE, ROOM, p::faint(INK, field).unwrap_or(0x01FF_FFFF));
        if let Some(ink) = p::faint(violet::mix(INK, SOFT_TILE, self.cross.tone), field) {
            sign(cv, "x", CROSS, self.cross, ink);
        }
    }

    /// What lies under a finger; `open` and `behind` as they will be, wherever it is on its way there.
    pub fn at(x: f32, y: f32, open: bool, behind: bool) -> Option<Part> {
        if !(TOP..LOW).contains(&y) || !(TX..TX + TW).contains(&x) {
            return None;
        }
        Some(match (open, behind) {
            (_, true) => Part::Side(meant(&sides(), x)),
            (true, _) if x >= TX + TW - HIGH => Part::Cross,
            (true, _) => Part::Field,
            _ if x < FROM => Part::Glass,
            _ => Part::Kind(meant(&kinds(), x)),
        })
    }
    /// Where a key of it is: the glass, or the cross.
    pub fn place(part: Part) -> [f32; 4] {
        let x = if part == Part::Cross { TX + TW - HIGH } else { TX };
        [x, TOP, HIGH, HIGH]
    }

    /// Where the white shape stands while a finger at `x` holds it, `from` where in it it was taken (0: its middle).
    pub fn held_at(x: f32, from: f32, behind: bool) -> f32 {
        if behind { place(&sides(), x - from) } else { place(&kinds(), x - from) }
    }
    /// How far from the shape's middle a finger at `x` is; None: it is not on it.
    pub fn on_shape(&self, x: f32) -> Option<f32> {
        let (a, b) = self.shape();
        (a..b).contains(&x).then_some(x - (a + b) / 2.0)
    }
}

/// Each word in the middle of its shape; one turns black as the white comes under it.
fn words(cv: &mut Canvas, f: &Typography, shapes: &[(f32, f32)], words: &[&str], at: f32, there: f32) {
    for (i, (word, shape)) in words.iter().zip(shapes).enumerate() {
        if let Some(ink) = p::faint(violet::mix(SOFT_TILE, INK, p::on_white(i, at)), there) {
            p::mid(cv, f, p::body(), word, (shape.0 + shape.1) / 2.0, LINE, ink);
        }
    }
}
fn sign(cv: &mut Canvas, name: &str, cx: f32, pressed: Pressed, ink: violet::Color) {
    let side = (20.0 * pressed.scale(SHAPE, SHAPE) * 4.0).round() / 4.0;
    p::icon_about(cv, name, [cx, fp::snap(MIDDLE)], side, 1.6, ink);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(head: Head) -> Canvas {
        let mut cv = Canvas::new(violet::W, 320);
        cv.fill(cv.bounds(), st::GROUND);
        head.draw(&mut cv, &Typography::load());
        cv
    }

    #[test]
    fn it_is_one_row_as_wide_as_what_scrolls_with_room_beside_each_word() {
        let f = Typography::load();
        for (word, w) in KINDS.iter().map(|k| k.0).zip(KINDS_W) {
            assert!((f.width(p::body(), word) - w).abs() < 0.1, "{word}: {}", f.width(p::body(), word));
        }
        assert_eq!((TX, TOP, TW, HIGH, LOW, FIRST), (8.0, 96.0, 344.0, 52.0, 148.0, 168.0), "8 under the round keys, and what scrolls 20 under it");
        assert_eq!((SHAPE, GLASS - TX, TX + TW - CROSS), (44.0, 26.0, 26.0));
        let all = kinds();
        assert_eq!((all[0].0, (all[3].1 - TO).abs() < 0.01), (56.0, true), "4 before the row's end, as over and under it");
        for (shape, w) in all.iter().zip(KINDS_W) {
            assert!(((shape.1 - shape.0 - w) / 2.0 - 17.0).abs() < 0.01, "{shape:?}");
        }
        let gaps: Vec<f32> = all.windows(2).map(|s| s[1].0 - s[0].1 + 2.0 * BESIDE).collect();
        assert!(gaps.iter().all(|g| (g - gaps[0]).abs() < 0.01 && *g > 28.0), "as much between any two words: {gaps:?}");
        // (the shape reaches a little beyond the half of what is between two words, and never near the next word)
        assert!(all.windows(2).all(|s| s[1].0 + BESIDE - s[0].1 > 12.0), "{all:?}");
        for (word, shape) in SIDES.iter().zip(sides()) {
            assert!((shape.1 - shape.0 - f.width(p::body(), word)) / 2.0 > 34.0 && shape.1 - shape.0 == 168.0, "{word}");
        }
    }

    #[test]
    fn a_finger_finds_what_stands_there() {
        let at = |x: f32, y: f32| Head::at(x, y, false, false);
        assert_eq!([at(30.0, 122.0), at(55.0, 98.0), at(97.0, 147.0), at(180.0, 122.0), at(250.0, 100.0), at(345.0, 122.0)], [Some(Part::Glass), Some(Part::Glass), Some(Part::Kind(0)), Some(Part::Kind(1)), Some(Part::Kind(2)), Some(Part::Kind(3))]);
        assert_eq!((at(180.0, 95.0), at(180.0, 148.0), at(4.0, 122.0)), (None, None, None));
        let open = |x: f32| Head::at(x, 122.0, true, false);
        assert_eq!([open(30.0), open(200.0), open(299.0), open(301.0)], [Some(Part::Field), Some(Part::Field), Some(Part::Field), Some(Part::Cross)]);
        let behind = |x: f32| Head::at(x, 122.0, false, true);
        assert_eq!([behind(12.0), behind(179.0), behind(181.0)], [Some(Part::Side(0)), Some(Part::Side(0)), Some(Part::Side(1))]);
    }

    #[test]
    fn a_finger_that_holds_the_white_shape_has_it_where_it_is() {
        for kind in [0.0, 0.4, 1.0, 1.7, 2.5, 3.0] {
            let head = Head { kind, ..Head::default() };
            let (a, b) = head.shape();
            let mid = (a + b) / 2.0;
            assert!((Head::held_at(mid + 6.0, 6.0, false) - kind).abs() < 0.02, "{kind}");
            assert_eq!((head.on_shape(mid).map(|d| d.abs() < 1e-3), head.on_shape(b + 1.0)), (Some(true), None));
        }
        assert!(Head::held_at(12.0, 0.0, false) < 0.0 && Head::held_at(356.0, 0.0, false) > 3.0, "past its ends it says so");
    }

    /// It opens into the field, and into the two words behind the phone key: nothing stands anywhere else on the way than at its end, and the row round it is the same in every picture.
    #[test]
    fn nothing_of_it_moves_for_the_search_or_the_phone_key() {
        // (the columns with ink in them, from the darkest on)
        let inked = |cv: &Canvas, x: std::ops::Range<i32>| -> Vec<i32> {
            let deep = |x: i32| (224..264).map(|y| 0xF0u32.saturating_sub(cv.get(x, y) & 255)).max().unwrap();
            let most = x.clone().map(deep).max().unwrap();
            x.filter(|x| deep(*x) * 2 > most).collect()
        };
        let (shut, open, behind) = (picture(Head::default()), picture(Head { open: 1.0, ..Head::default() }), picture(Head { behind: 1.0, ..Head::default() }));
        let (glass, hint, sides) = ((40..96), (100..230), (30..340));
        for n in 1..20 {
            let k = n as f32 / 20.0;
            let now = picture(Head { open: k, ..Head::default() });
            for y in 0..320 {
                // (above, below and beside what stands in it)
                assert!(!(190..200).contains(&y) && !(288..298).contains(&y) || (60..660).step_by(9).all(|x| now.get(x, y) == shut.get(x, y)), "{k}: row {y}");
            }
            assert_eq!(violet::still::differs(&shut, violet::Rect::new(glass.start, 200, glass.end, 288), &now, (0, 0)), None, "{k}: the glass stands");
            if k > 0.55 {
                assert_eq!(inked(&now, hint.clone()), inked(&open, hint.clone()), "{k}: what could be written");
            }
            let now = picture(Head { behind: k, ..Head::default() });
            if k > 0.65 {
                assert_eq!(inked(&now, sides.clone()), inked(&behind, sides.clone()), "{k}: My apps");
            }
        }
    }
}
