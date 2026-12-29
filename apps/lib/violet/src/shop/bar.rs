//! The bar at the foot of the App Store's first pages, always there (940 of the canvas, companion/mac/taste/os-store/v26; the owner, 28 December 2026: "I actually think the App Store categories and general bar should sit at the bottom, be a bit
//! larger too and fixed at the bottom"; "I think it can be grey"; and with version 26.5 in the hand: "right now it has too little contrast from the background at the bottom … without just slapping some drop shadow below it"). At its left the
//! search's sign, beside it the kinds, the chosen one in a white shape.
//!
//! **It is told from every page**, by neither a shadow nor a line (1000 of the canvas, v27). It is a deeper grey, and the page fades to its own ground just before it (`before`; faceplate/edges.rs `foot_ends`), so what is beside it is always that
//! ground, whatever scrolls by: 1.51 : 1 on a white page, 1.55 : 1 on a black one. (It had 1.14. The grey of all that floats, the keyboard's, has 1.28 on white: enough for a card as large as a third of the glass, not for a bar.) It comes in two
//! other ways, to be had in the OS Store (`Dress`, `fp.storebar`): as black as a key, and without a bar.
//!
//! The same bar is the field of the search (`open`: the words go, what could be written comes, and it goes up with the keyboard as one with it). It holds behind the phone key the two words that lie there (`behind`), and in the place of the
//! search the way back. Nothing in it moves for either: a word gets paler where it stands, or clear. Only the white shape goes from word to word (selector.rs), with the page or with a finger.
//!
//! Its measures: 12 from the glass on three sides, as all that stands at the foot, 64 high, so 32 round; the white shape 4 in from it on every side, so 28; 16 beside the word in it, and between two words what is left, the same everywhere.
use crate::{
    faceplate::{self as fp, carried::Mask, edges, studio as st, touch::Pressed, Typography, SCALE},
    keyboard::Keyboard,
    select::{self, Field},
    shop::{
        parts as p,
        selector::{self, Place, Seen},
        turn::ramp,
    },
    Canvas, Color,
};

pub const X: f32 = st::FOOT_SIDE;
pub const W: f32 = 360.0 - 2.0 * X;
pub const HIGH: f32 = 64.0;
/// Where it stands: its upper edge. (With a keyboard it goes up by `keyboard::FOOT_WAY`.)
pub const TOP: f32 = 800.0 - st::FOOT_BOTTOM - HIGH;
/// The last of what scrolls comes to stand so far over what stands at a store's foot; and over this bar, before which it fades (`before`): so long, and from so close to it on it is only ground.
pub const CLEAR: f32 = 24.0;
const FADES: f32 = 44.0;
const BESIDE_IT: f32 = 3.0;
pub const CLEAR_OF_IT: f32 = FADES + BESIDE_IT + 1.0;

/// Round the white shape, how high that is, and the room beside the word in it.
const IN: f32 = 4.0;
const SHAPE: f32 = HIGH - 2.0 * IN;
const BESIDE: f32 = 16.0;
/// Where the words may stand: the glass has its place before them.
pub const FROM: f32 = X + 50.0;
const TO: f32 = X + W - IN;
/// The middle of the glass and of the cross, each in the middle of its end of the bar.
const GLASS: f32 = X + HIGH / 2.0;
const CROSS: f32 = X + W - HIGH / 2.0;
/// What is written begins 8 after the glass, and ends so far before the cross.
const WRITES: f32 = 18.0;
const BEFORE_CROSS: f32 = 22.0;
/// The line all its words stand on, under its upper edge.
const LINE: f32 = HIGH / 2.0 - 10.0;
/// So much larger it is at each end while a finger has the white shape: a hundredth of its length.
const HELD: f32 = 3.0;

/// The setting that says how it is dressed.
pub const KEY: &str = "storebar";
/// How it looks: a deeper grey than anything else that floats, as black as a key (white in the dark), or no bar at all: the words stand on the page's own ground, and only the chosen one lies in something.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dress {
    Grey,
    Ink,
    Bare,
}
/// Its tones, said as they are.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tones {
    pub ground: Color,
    /// The shape round the chosen word, and what is written on that.
    pub light: Color,
    pub on_light: Color,
    pub ink: Color,
    pub soft: Color,
    /// What is written on it is light.
    pub dark: bool,
}
const fn tones(ground: Color, light: Color, on_light: Color, ink: Color, soft: Color, dark: bool) -> Tones {
    Tones { ground, light, on_light, ink, soft, dark }
}
const GREY: [Tones; 2] = [tones(0xFFD2_D2D2, 0xFFFF_FFFF, 0xFF0F_0F0F, 0xFF0F_0F0F, 0xFF48_4848, false), tones(0xFF2E_2E2E, 0xFF54_5454, 0xFFFF_FFFF, 0xFFFF_FFFF, 0xFFBE_BEBE, true)];
const INK: [Tones; 2] = [tones(0xFF00_0000, 0xFFFF_FFFF, 0xFF0F_0F0F, 0xFFFF_FFFF, 0xFFB4_B4B4, true), tones(0xFFF0_F0F0, 0xFF0F_0F0F, 0xFFFF_FFFF, 0xFF0F_0F0F, 0xFF55_5555, false)];
/// (Its ground is that of the field: there is one only while something is looked for.)
const BARE: [Tones; 2] = [tones(0xFFD2_D2D2, 0xFF00_0000, 0xFFFF_FFFF, 0xFF0F_0F0F, 0xFF5A_5A5A, false), tones(0xFF2E_2E2E, 0xFFF0_F0F0, 0xFF0F_0F0F, 0xFFFF_FFFF, 0xFFA8_A8A8, true)];
impl Dress {
    pub fn worn() -> Dress {
        match fp::look().settings.get(KEY) {
            "ink" => Dress::Ink,
            "bare" => Dress::Bare,
            _ => Dress::Grey,
        }
    }
    pub fn tones(self, night: bool) -> &'static Tones {
        let both = match self {
            Dress::Grey => &GREY,
            Dress::Ink => &INK,
            Dress::Bare => &BARE,
        };
        &both[usize::from(night)]
    }
}
/// The page before it: its foot is at `top`, and it ends at `low`. What is beside the bar is the page's own ground, and by that it is told from every page. `keys`: how far a keyboard is up under it (one row of phones stands free over it then, with its
/// names).
pub fn before(page: edges::Page, top: f32, low: f32, keys: f32) -> edges::Page {
    page.foot_ends(top - BESIDE_IT, low, FADES - 38.0 * keys)
}

/// The words in it, and the white shape round each of them.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Words {
    names: Vec<&'static str>,
    /// Where that may lie: `BESIDE` on both sides of each word.
    pub places: Vec<Place>,
}
impl Words {
    /// `all`: each word and how wide it is. The first begins at `from`, the last ends as far from the bar's end as from over it, and there is as much between any two words as between any other two.
    pub fn of(all: &[(&'static str, f32)], from: f32) -> Words {
        let free = (TO - from - 2.0 * BESIDE - all.iter().map(|w| w.1).sum::<f32>()) / (all.len().max(2) - 1) as f32;
        let mut x = from + BESIDE;
        let places = all.iter().map(|(_, w)| {
            let place = (x + w / 2.0, w + 2.0 * BESIDE);
            x += w + free;
            place
        }).collect();
        Words { names: all.iter().map(|w| w.0).collect(), places }
    }
    /// Two, each with a half of the room.
    pub fn halves(names: [&'static str; 2]) -> Words {
        let half = (TO - FROM) / 2.0;
        Words { names: names.into(), places: vec![(FROM + half / 2.0, half), (TO - half / 2.0, half)] }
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
    /// The white shape: among the kinds, and among the two words.
    pub kind: Seen,
    pub side: Seen,
    pub typed: &'a str,
    /// How the glass (or the way back in its place) and the cross stand under a finger.
    pub glass: Pressed,
    pub cross: Pressed,
    pub dress: Dress,
}
impl<'a> Bar<'a> {
    pub fn new(kinds: &'a Words) -> Bar<'a> {
        let kind = Seen::on(selector::place(&kinds.places, 0.0));
        Bar { y: TOP, open: 0.0, behind: 0.0, kinds, sides: None, kind, side: Seen::default(), typed: "", glass: Pressed::default(), cross: Pressed::default(), dress: Dress::worn() }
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

impl Bar<'_> {
    /// `field`: the search's, if that is open.
    pub fn draw(&self, cv: &mut Canvas, f: &Typography, field: Option<&Field>) {
        let tones = self.dress.tones(cv.is_dark());
        // (every colour is what it says, and the caret goes by what it stands on)
        cv.as_it_is(|cv| {
            let by = HELD * self.white().grows;
            let there = if self.dress == Dress::Bare { ramp(self.open, 0.0, 0.5) } else { 1.0 };
            cv.round_rect_alpha(st::rect(X - by, self.y - by * HIGH / W, W + 2.0 * by, HIGH + 2.0 * by * HIGH / W), HIGH / 2.0 * SCALE, tones.ground, there);
            let inside = |cv: &mut Canvas| fp::riding(cv, self.y, |cv| self.inside(cv, f, tones));
            match field {
                Some(field) => {
                    field.dark(tones.dark);
                    field.around(cv, f, self.typed, inside)
                }
                None => inside(cv),
            }
        });
    }
    fn white(&self) -> Seen {
        if self.sides.is_some() && self.behind > 0.0 { self.kind.to(self.side, self.behind) } else { self.kind }
    }
    fn inside(&self, cv: &mut Canvas, f: &Typography, tones: &Tones) {
        let (line, middle) = (self.y + LINE, self.y + HIGH / 2.0);
        let shut = 1.0 - ramp(self.open, 0.0, 0.4);
        let white = self.white();
        let ((left, right), high) = (white.along(), white.across(SHAPE));
        p::capsule_between(cv, left, right, middle - high / 2.0, high, tones.light, shut);
        words(cv, f, line, self.kinds, &white, tones, shut * (1.0 - ramp(self.behind, 0.02, 0.42)));
        if let Some(sides) = self.sides {
            words(cv, f, line, sides, &white, tones, ramp(self.behind, 0.5, 0.95));
        }
        // the glass: a key by itself, and in the field its sign; behind the phone key it gives its place to the way back
        if self.open <= 0.0 && self.glass.tone > 0.0 {
            let (x, y, w, h) = self.glass.rect(GLASS - SHAPE / 2.0, self.y + IN, SHAPE, SHAPE);
            cv.round_rect_alpha(st::rect(x, y, w, h), h / 2.0 * SCALE, tones.ink, 0.09 * self.glass.tone);
        }
        let there = 1.0 - ramp(self.behind, 0.0, 0.45);
        sign(cv, "search", [GLASS, middle], self.glass, tones.ink, there);
        sign(cv, "left", [GLASS, middle], self.glass, tones.ink, ramp(self.behind, 0.5, 0.95));
        // what could be written, or is (open it is in hand, and has its own caret, wherever in it one writes: crate::select)
        let field = ramp(self.open, 0.4, 0.85) * there;
        let writes = GLASS + WRITES;
        let room = CROSS - BEFORE_CROSS - writes;
        if field > 0.0 && self.typed.is_empty() {
            select::hint(cv, f, p::body(), "Search", writes, line, room, p::faint(tones.soft, field).unwrap_or(0x01FF_FFFF));
        }
        select::words(cv, f, p::body(), self.typed, writes, line, room, p::faint(tones.ink, field).unwrap_or(0x01FF_FFFF));
        sign(cv, "x", [CROSS, middle], self.cross, crate::mix(tones.ink, tones.soft, self.cross.tone), field);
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
            (_, true) => Part::Side(self.sides.map_or(0, |s| selector::nearest(&s.places, x))),
            _ => Part::Kind(selector::nearest(&self.kinds.places, x)),
        })
    }
    /// Where a key of it is: the glass, or the cross.
    pub fn place(&self, part: Part) -> [f32; 4] {
        [if part == Part::Cross { CROSS } else { GLASS } - HIGH / 2.0, self.y, HIGH, HIGH]
    }
}

/// Each word in the middle of its place: soft on the bar, and in ink on the white shape, wherever that is on its way over it; and larger while a finger has that.
fn words(cv: &mut Canvas, f: &Typography, line: f32, all: &Words, white: &Seen, tones: &Tones, there: f32) {
    if there <= 0.0 {
        return;
    }
    let (clip, [a, b]) = (cv.clip(), [white.along().0, white.along().1].map(fp::px));
    for (word, (mid, long)) in all.names.iter().zip(&all.places) {
        let size = white.larger(*mid);
        let [from, to] = [mid - long * 0.6, mid + long * 0.6].map(fp::px);
        let shift = cv.shift_y();
        // (drawn once, as it is, and that picture larger: a line of another size has its letters elsewhere in every picture)
        let large = (size > 1.001).then(|| Mask::of(st::rect(mid - long / 2.0, line, *long, 20.0), |own, dx, dy| {
            own.shifted(shift, |own| p::mid(own, f, p::body(), word, mid + dx as f32 / SCALE, line + dy as f32 / SCALE, 0xFFFF_FFFF));
        }));
        for (x0, x1, ink) in [(from, to.min(a), tones.soft), (from.max(a), to.min(b), tones.on_light), (from.max(b), to, tones.soft)] {
            if x1 <= x0 {
                continue;
            }
            cv.set_clip(clip.intersect(crate::Rect::new(x0, clip.y0, x1, clip.y1)));
            match &large {
                Some(large) => large.lay_sized(cv, [mid * SCALE, (line + 10.0) * SCALE], size, [0.0; 2], there, ink),
                None => p::mid(cv, f, p::body(), word, *mid, line, p::faint(ink, there).unwrap_or(0x01FF_FFFF)),
            }
        }
    }
    cv.set_clip(clip);
}
fn sign(cv: &mut Canvas, name: &str, [cx, cy]: [f32; 2], pressed: Pressed, ink: crate::Color, there: f32) {
    let Some(ink) = p::faint(ink, there) else { return };
    let side = (22.0 * pressed.scale(SHAPE, SHAPE) * 4.0).round() / 4.0;
    p::icon_about(cv, name, [cx, fp::snap(cy)], side, 1.7, ink);
}

#[cfg(test)]
mod tests;
