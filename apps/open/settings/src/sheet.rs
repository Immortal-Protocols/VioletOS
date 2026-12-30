//! A page of Settings in Studio: what stands on it from top to bottom, laid out, drawn and touched in one place, so that every page
//! (the menu's, Wi-Fi's, Bluetooth's, Lock's, the update's) has the same boxes, words at the same place and the same room
//! between them. A page says only what it is made of; `A` is what a touch on a part of it does.
//!
//! Version 23 (docs/design/os-store/settings.md): **a page is rows, with a label over each group of them.** The owner, 27 December, of the box at the head of Wi-Fi: "the big Wi-Fi at the top,
//! the spacing is weird and just doesn't look neat … please don't overcomplicate that, the settings can be very straightforward". So no box has a large name, a sign and keys in it, nothing
//! opens in place, and one line says it where one line can. What there is to know or to do about a thing is on a page of its own, and a small arrow says that there is one: at the end of its
//! row, or behind its name where a switch or a word ends it. (The first page has no arrows: all of it leads somewhere.) Beside rows there are only a slider, one of a few beside each
//! other, light and dark and the two Homes, which are what they say, the way of the night light through the day, and a large figure where a page is about one.
use crate::{
    signs,
    studio::{self as s, Fill, Front},
};
use violet::{
    faceplate::{
        self as fp, glint,
        slider::{self, Choice, Head, Slider},
        touch::Pressed,
        SCALE,
    },
    select,
    shop::parts as p,
    Canvas, Color, Rect,
};
use fp::{studio as st, Typography};
use std::{cell::RefCell, rc::Rc};

/// What stands before the name of a row.
#[derive(Clone, Debug, PartialEq)]
pub enum Sign {
    None,
    /// One of Settings' own (signs.rs).
    Own(&'static str),
    /// The sign of an application, by what that is called (`violet::shop::parts::of_app`), or another one the stores have.
    App(String),
    /// Violet's ring.
    Ring,
}
impl Sign {
    /// One of Settings' own by its name; what is Violet's has none, and is her ring.
    pub fn of(name: &'static str) -> Sign {
        if name.is_empty() { Sign::Ring } else { Sign::Own(name) }
    }
}

/// What ends a row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End {
    None,
    /// One of several: the check on the one that was chosen, its place kept on the others.
    Check(bool),
    Switch(bool),
    /// A word on a pill: what a touch does, now.
    Pill(&'static str),
    /// A network: how well it is received (1 to 3), and whether it asks for a password.
    Air(u8, bool),
    /// The carrier: how well it is received (0 to 4).
    Bars(u8),
    /// Something is going on.
    Going,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row<A> {
    /// Which one it is, where its name says how things are now ("Only 1.2 GB left"), or where it goes from one group to another (a network that is joined).
    pub key: String,
    pub sign: Sign,
    pub name: String,
    /// Under the name, soft: only what one needs to know there.
    pub line: String,
    /// At the right, soft.
    pub value: String,
    pub end: End,
    /// A page lies behind it: it has the small arrow.
    pub leads: bool,
    /// A touch takes its value along: a light runs through that.
    pub copies: bool,
    /// It cannot be used now.
    pub off: bool,
    /// As high as those with a second line, beside which it stands.
    pub tall: bool,
    /// Darker for a moment: it is this one that is meant (the finger on the side key).
    pub lit: bool,
    pub act: Option<A>,
    /// What the switch or the word at its end does, where that is something else than a touch on the row.
    pub also: Option<A>,
}
impl<A> Row<A> {
    pub fn new(name: impl Into<String>) -> Self {
        Row { key: String::new(), sign: Sign::None, name: name.into(), line: String::new(), value: String::new(), end: End::None, leads: false, copies: false, off: false, tall: false, lit: false, act: None, also: None }
    }
    pub fn key(self, key: impl Into<String>) -> Self {
        Row { key: key.into(), ..self }
    }
    pub fn sign(self, sign: Sign) -> Self {
        Row { sign, ..self }
    }
    pub fn line(self, line: impl Into<String>) -> Self {
        Row { line: line.into(), ..self }
    }
    pub fn value(self, value: impl Into<String>) -> Self {
        Row { value: value.into(), ..self }
    }
    pub fn end(self, end: End) -> Self {
        Row { end, ..self }
    }
    pub fn off(self, off: bool) -> Self {
        Row { off, ..self }
    }
    pub fn tall(self) -> Self {
        Row { tall: true, ..self }
    }
    pub fn lit(self, lit: bool) -> Self {
        Row { lit, ..self }
    }
    pub fn act(self, act: A) -> Self {
        Row { act: Some(act), ..self }
    }
    /// A touch on it opens a page.
    pub fn leads(self, act: A) -> Self {
        Row { act: Some(act), leads: true, ..self }
    }
    /// A touch on it copies its value.
    pub fn copies(self, act: A) -> Self {
        Row { act: Some(act), copies: true, ..self }
    }
    /// What ends it does this, whatever a touch on the rest of it does.
    pub fn also(self, end: End, act: A) -> Self {
        Row { end, also: Some(act), ..self }
    }
    fn high(&self) -> f32 {
        if self.line.is_empty() && !self.tall { s::ROW } else { s::ROW_TWO }
    }
    /// Its parts for a finger: all of it, or what ends it and the rest.
    fn spots(&self, h: f32) -> Vec<Spot<'_, A>> {
        let all = [s::X, 0.0, s::W, h];
        let ends = match self.end {
            End::Switch(on) => Kind::Switch(on),
            End::Pill(_) => Kind::Pill,
            End::Check(on) => Kind::One(on),
            _ => Kind::Row,
        };
        let on = |act: &'_ Option<A>| -> bool { act.is_some() && !self.off };
        let of = |act| -> Option<&A> { Option::as_ref(act).filter(|_| on(act)) };
        match &self.also {
            None => vec![Spot { at: all, kind: ends, act: of(&self.act) }],
            Some(_) => {
                let at = if matches!(ends, Kind::Switch(_)) { switch_spot(h) } else { [s::X + s::W - PILL_END, 0.0, PILL_END, h] };
                vec![Spot { at: all, kind: Kind::Row, act: of(&self.act) }, Spot { at, kind: ends, act: of(&self.also) }]
            }
        }
    }
}
/// What a word at the end of a row may take of it for a finger, where the rest of the row does something else.
const PILL_END: f32 = 152.0;

/// A line of a fact.
const FACT: f32 = 36.0;

/// A box that is what it says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Face {
    Light,
    Dark,
    /// Home, small: as tiles or as a list, with a field over them or without, and where Violet's key stands (0 nowhere, the middle, the right, all of it).
    Home { list: bool, field: bool, key: u8 },
}
#[derive(Clone, Debug, PartialEq)]
pub struct Tile<A> {
    pub face: Face,
    pub name: String,
    /// It is the chosen one.
    pub on: bool,
    pub act: Option<A>,
}
impl<A> Tile<A> {
    pub fn new(face: Face, name: impl Into<String>, on: bool, act: A) -> Self {
        Tile { face, name: name.into(), on, act: Some(act) }
    }
}

/// A slider: its key, its name, how many steps it has (0: none), where it stands (0 to 1) and how that is written: as a number, or by the word of the step it is at.
#[derive(Clone, Debug)]
pub struct Slide {
    pub key: &'static str,
    pub name: &'static str,
    pub steps: u32,
    pub level: f32,
    pub says: Says,
}
#[derive(Clone, Debug)]
pub enum Says {
    Number(fn(f32) -> String),
    Words(Vec<String>),
}
impl Slide {
    /// What stands at its end while it is at `level`.
    pub fn written(&self, level: f32) -> String {
        match &self.says {
            Says::Number(says) => says(level),
            Says::Words(all) => all.get((level.clamp(0.0, 1.0) * self.steps as f32).round() as usize).cloned().unwrap_or_default(),
        }
    }
}

pub enum Piece<A> {
    /// The name of a group; its boxes follow. `key`: which one it is, where its words say how things are now. `going`: what stands under it is being looked for.
    Label { key: &'static str, text: String, going: bool },
    /// Here a group begins that needs no name.
    Gap,
    Row(Row<A>),
    /// Boxes beside each other, as many in a line as fit there.
    Tiles { key: &'static str, across: usize, high: f32, all: Vec<Tile<A>> },
    Slider(Slide),
    /// One of a few: by its key, the words, which is chosen, what each does.
    Choice { key: &'static str, words: Vec<String>, chosen: usize, acts: Vec<A> },
    /// A figure and what it counts. `hold`: what holding it does (what is only for somebody who repairs the phone lies behind the version).
    Figure { value: String, line: String, hold: Option<A> },
    /// How much is used, large; under it of how much, and how much is free.
    Used { used: String, of: String, free: String },
    /// How full it is: the box itself, black from its left end.
    Level { percent: Option<u8> },
    /// Two lines in the middle of the page: what is to be known at a glance.
    Say { name: String, line: String },
    /// What only helps somebody who repairs the phone: a name and a value for each line.
    Facts(Vec<(String, String)>),
    Note(String),
    /// The same, of what went wrong.
    Fault(String),
    /// Something to type in elsewhere, large, and what to do with it. `going`: somebody is waited for.
    Code { code: String, line: String, going: bool },
    Key { word: String, front: Front, fill: Fill, act: Option<A> },
    /// Two acts beside each other.
    Keys([(String, A); 2]),
    /// Something typed: its name (or none), the words as they are to be seen, what stands there while there are none, the caret, and at
    /// the right a word that does something with it ("Show").
    Field { name: String, text: String, hint: String, caret: bool, act: Option<A>, pill: Option<(&'static str, A)> },
    /// The figures, to type a number with: what each does (1 to 9, back, 0, done), whether that is enough of them, and what is done then.
    Pad { acts: Vec<A>, ready: bool, word: &'static str },
    /// The one thing a page is about while it goes on: a picture, what is done, and how far it is (a line, or two).
    Scene { picture: Picture, name: String, line: String },
    /// The way of the night light through the day, from noon to noon (night.rs).
    Sky(crate::pages::Night),
    /// The charge through the last half hour (battery/course.rs).
    Course(crate::battery::Course),
    /// There is nothing: two lines, under the ring where a page has nothing else.
    Nothing { ring: bool, name: String, line: String },
}
impl<A> Piece<A> {
    pub fn label(text: impl Into<String>) -> Self {
        Piece::Label { key: "", text: text.into(), going: false }
    }
}

/// What goes with the work.
pub enum Picture {
    /// Violet's dots, which put the phone together: a system is built, or installed. Whoever has it brings it on.
    Made(Rc<RefCell<fp::made::Made>>),
    /// A finger, filled from below.
    Finger(f32),
}

pub struct Put<A> {
    pub y: f32,
    pub h: f32,
    /// Which one it is, wherever on the page it stands.
    pub tag: u64,
    /// What it says: when that is another, the new words come where the old ones were. None: it changes by itself.
    pub says: Option<u64>,
    pub piece: Piece<A>,
}

pub struct Sheet<A> {
    pub name: String,
    pub put: Vec<Put<A>>,
    pub height: f32,
    /// The highest thing at the foot of the page begins there, and what covers it from side to side (a keyboard) there: what scrolls goes softly out of sight under it.
    pub bar: [f32; 2],
}

/// What a word at the right of a field may take of it, for a finger.
const PILL_ROOM: f32 = 92.0;
/// Where what is typed begins, after the name of its field.
const TYPED: f32 = 96.0;
/// The ring over nothing, and the lines under it.
const RING: f32 = 72.0;
/// From a picture to its words.
const SCENE_GAP: f32 = 32.0;
const TWO_LINES: f32 = 22.0 + 2.0 + 20.0;
/// A box with a code in it, one that is as full as the battery, and a key of the figures.
const CODE_BOX: f32 = 148.0;
/// A further line of a code, and how much of its box they are.
const CODE_LINE: f32 = 40.0;
fn code_more(code: &str) -> f32 {
    CODE_LINE * code.matches('\n').count() as f32
}
const LEVEL_BOX: f32 = 148.0;
const DIGIT: f32 = s::ROW;
/// The small arrow stands so far behind the name it belongs to.
const BY_NAME: f32 = 7.0;
/// What is left under the last thing of a page.
pub const FOOT: f32 = 48.0;

/// `text` on one line so wide. A name that is not ours is cut where there is no room; what Settings says itself never is, and a test looks at what was cut (`CUT`).
fn fit(f: &Typography, style: fp::Style, text: &str, room: f32) -> String {
    #[cfg(test)]
    seen_cut(f, style, text, room);
    f.fit(style, text, room)
}
/// The same in the page's own type, cut after a whole word; how wide it is.
fn words(cv: &mut Canvas, f: &Typography, text: &str, x: f32, top: f32, room: f32, ink: Color) -> f32 {
    #[cfg(test)]
    seen_cut(f, s::body(), text, room);
    fp::parts::one_line(cv, f, s::body(), text, x, top, room, ink)
}
#[cfg(test)]
thread_local! { pub static CUT: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) } }
#[cfg(test)]
fn seen_cut(f: &Typography, style: fp::Style, text: &str, room: f32) {
    if f.width(style, text) > room {
        CUT.with(|c| c.borrow_mut().push(text.into()));
    }
}

/// How far a piece stands under the one before it: 4 in a group, 12 under its name, 32 to the next (v22.md, containers, 5).
fn under<A>(was: Option<&Piece<A>>, now: &Piece<A>) -> f32 {
    let words = |p: &Piece<A>| matches!(p, Piece::Note(_) | Piece::Fault(_));
    let figure = |p: &Piece<A>| matches!(p, Piece::Figure { .. } | Piece::Used { .. } | Piece::Say { .. });
    match (was, now) {
        (_, Piece::Gap) => 0.0,
        (None, Piece::Nothing { ring: true, .. }) => 172.0,
        (_, Piece::Scene { .. }) => 88.0,
        (None, _) => 0.0,
        (Some(Piece::Label { .. }), _) => 12.0,
        (Some(Piece::Level { .. }), now) if figure(now) => 24.0,
        (Some(was), _) if figure(was) => 32.0,
        (Some(Piece::Nothing { .. } | Piece::Scene { .. }), _) => 36.0,
        (Some(_), Piece::Label { .. }) => 32.0,
        (Some(was), now) if words(now) => if words(was) { 8.0 } else { 12.0 },
        (Some(Piece::Gap), _) => 32.0,
        (Some(was), _) if words(was) => 24.0,
        (Some(Piece::Key { .. } | Piece::Keys(_)), Piece::Key { .. } | Piece::Keys(_)) => s::APART,
        _ => s::seam(),
    }
}

/// A piece is the same one as long as it is the same thing in the same group; one that has a key is the same in every group. (One that gets higher is another: it comes where the old one was.)
fn tag_of<A>(group: &str, piece: &Piece<A>, again: usize) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (std::mem::discriminant(piece), again).hash(&mut h);
    match piece {
        Piece::Slider(slide) => slide.key.hash(&mut h),
        Piece::Choice { key, .. } | Piece::Tiles { key, .. } => key.hash(&mut h),
        Piece::Label { key, .. } if !key.is_empty() => key.hash(&mut h),
        Piece::Row(row) if !row.key.is_empty() => (&row.key, row.high() as u32).hash(&mut h),
        Piece::Row(row) => (group, &row.name, row.high() as u32).hash(&mut h),
        Piece::Field { name, .. } => (group, name).hash(&mut h),
        _ => group.hash(&mut h),
    }
    h.finish()
}
/// What a piece says now, where its words can change under somebody's eyes. (A switch, a check and a slider have their own way from one to the other; what is typed is there at once.)
fn says_of<A>(piece: &Piece<A>) -> Option<u64> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    match piece {
        Piece::Label { text, going, .. } => (text, going).hash(&mut h),
        Piece::Row(r) => {
            let end = match r.end {
                End::Pill(word) => (1, word, 0, false),
                End::Air(bars, asks) => (2, "", bars, asks),
                End::Bars(bars) => (3, "", bars, false),
                End::Going => (4, "", 0, false),
                End::None => (5, "", 0, false),
                End::Check(_) => (6, "", 0, false),
                End::Switch(_) => (7, "", 0, false),
            };
            (&r.name, &r.line, &r.value, end, r.leads, r.off).hash(&mut h);
        }
        Piece::Figure { value, line, .. } | Piece::Say { name: value, line } => (value, line).hash(&mut h),
        Piece::Used { used, of, free } => (used, of, free).hash(&mut h),
        Piece::Note(text) | Piece::Fault(text) => text.hash(&mut h),
        Piece::Code { code, line, going } => (code, line, going).hash(&mut h),
        _ => return None,
    }
    Some(h.finish())
}

/// What a part of a piece is, to a finger.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// It gets dark: a row, a tile, a figure one types.
    Row,
    Pill,
    Switch(bool),
    /// One of several; whether it is the chosen one.
    One(bool),
    /// It gives in and gets lighter.
    Key(Fill),
    Field,
}
/// A part of a piece: where it lies from the piece's own top, what it is, what it does.
pub struct Spot<'a, A> {
    pub at: [f32; 4],
    pub kind: Kind,
    pub act: Option<&'a A>,
}

/// Where tile `n` lies, `across` of them in a line.
fn tile_at(n: usize, across: usize, high: f32) -> [f32; 4] {
    let gap = s::seam();
    let w = (s::W - gap * (across - 1) as f32) / across as f32;
    [fp::snap(s::X + (w + gap) * (n % across) as f32), (high + gap) * (n / across) as f32, fp::snap(w), high]
}
/// Where the left or the right one of two keys lies.
fn half(n: usize) -> [f32; 4] {
    let w = (s::W - s::APART) / 2.0;
    [s::X + (w + s::APART) * n as f32, 0.0, w, s::KEY_H]
}
/// (52 by 52 for a finger, however small a switch is)
fn switch_spot(high: f32) -> [f32; 4] {
    let w = s::SWITCH.0 + s::IN + 12.0;
    [s::X + s::W - w, 0.0, w, high]
}

impl<A> Piece<A> {
    fn high(&self, f: &Typography) -> f32 {
        match self {
            Piece::Label { .. } => s::LABEL_H,
            Piece::Gap => 0.0,
            Piece::Row(r) => r.high(),
            Piece::Tiles { across, high, all, .. } => tile_at(all.len().max(1) - 1, *across, *high)[1] + high,
            Piece::Slider(_) | Piece::Choice { .. } | Piece::Field { .. } => s::ROW,
            Piece::Code { code, .. } => CODE_BOX + code_more(code),
            Piece::Level { .. } => LEVEL_BOX,
            Piece::Figure { .. } => s::FIGURE_H,
            Piece::Used { .. } => s::USED_H,
            Piece::Say { .. } => TWO_LINES,
            Piece::Facts(all) => 2.0 * s::APART + FACT * all.len() as f32,
            Piece::Note(text) | Piece::Fault(text) => 20.0 * s::note_lines(f, text).len() as f32,
            Piece::Key { .. } | Piece::Keys(_) => s::KEY_H,
            Piece::Pad { acts, .. } => tile_at(acts.len().max(1) - 1, 3, DIGIT)[1] + DIGIT,
            Piece::Scene { line, .. } => signs::LARGE + SCENE_GAP + 24.0 + 20.0 * line.lines().count() as f32,
            Piece::Sky(_) => crate::night::H,
            Piece::Course(_) => crate::battery::COURSE_H,
            Piece::Nothing { ring, .. } => TWO_LINES + if *ring { RING + 16.0 } else { 0.0 },
        }
    }
    /// One box as wide as the page's, with their corners: what is over its outline is not the page's.
    pub fn boxed(&self) -> bool {
        matches!(self, Piece::Row(_) | Piece::Slider(_) | Piece::Choice { .. } | Piece::Field { .. } | Piece::Code { .. } | Piece::Level { .. } | Piece::Facts(_) | Piece::Sky(_) | Piece::Course(_))
    }
    /// Its parts a finger can find, while it is `h` high.
    pub fn spots(&self, h: f32) -> Vec<Spot<'_, A>> {
        let all = [s::X, 0.0, s::W, h];
        match self {
            Piece::Row(r) => r.spots(h),
            Piece::Tiles { across, high, all, .. } => all.iter().enumerate().map(|(n, t)| Spot { at: tile_at(n, *across, *high), kind: Kind::One(t.on), act: t.act.as_ref() }).collect(),
            Piece::Choice { words, acts, chosen, .. } => {
                let w = s::W / words.len().max(1) as f32;
                acts.iter().enumerate().map(|(n, act)| Spot { at: [s::X + w * n as f32, 0.0, w, h], kind: Kind::One(n == *chosen), act: Some(act) }).collect()
            }
            Piece::Figure { hold: Some(_), .. } | Piece::Slider(_) => vec![Spot { at: all, kind: Kind::Row, act: None }],
            Piece::Key { act, fill, .. } => vec![Spot { at: all, kind: Kind::Key(*fill), act: act.as_ref().filter(|_| *fill != Fill::Off) }],
            Piece::Keys(keys) => keys.iter().enumerate().map(|(n, (_, act))| Spot { at: half(n), kind: Kind::Key(Fill::Grey), act: Some(act) }).collect(),
            Piece::Field { act, pill, .. } => {
                let word = pill.iter().map(|(_, act)| Spot { at: [s::X + s::W - PILL_ROOM, 0.0, PILL_ROOM, h], kind: Kind::Pill, act: Some(act) });
                [Spot { at: all, kind: Kind::Field, act: act.as_ref() }].into_iter().chain(word).collect()
            }
            Piece::Pad { acts, ready, .. } => acts.iter().enumerate().map(|(n, act)| Spot { at: tile_at(n, 3, DIGIT), kind: Kind::Row, act: Some(act).filter(|_| n < 11 || *ready) }).collect(),
            _ => Vec::new(),
        }
    }
    /// Which part lies under (x, y), y from the piece's own top: the last of those that lie over each other.
    pub fn part_at(&self, h: f32, x: f32, y: f32) -> Option<usize> {
        self.spots(h).iter().rposition(|q| (q.at[0]..q.at[0] + q.at[2]).contains(&x) && (q.at[1]..q.at[1] + q.at[3]).contains(&y))
    }
}

impl<A> Sheet<A> {
    pub fn lay(f: &Typography, name: impl Into<String>, pieces: Vec<Piece<A>>, foot: f32) -> Self {
        let mut put: Vec<Put<A>> = Vec::with_capacity(pieces.len());
        let mut y = s::PAGE_TOP;
        let mut group = String::new();
        for piece in pieces {
            // (a group without a name after another: what stood before the gap no longer matters)
            y += under(put.last().map(|q| &q.piece), &piece);
            let h = piece.high(f);
            if let Piece::Label { text, .. } = &piece {
                group.clone_from(text);
            }
            // (two of the same name in one group are the first and the second)
            let mut tag = tag_of(&group, &piece, 0);
            for again in 1.. {
                if !put.iter().any(|q| q.tag == tag) {
                    break;
                }
                tag = tag_of(&group, &piece, again);
            }
            put.push(Put { y, h, tag, says: says_of(&piece), piece });
            y += h;
        }
        Sheet { name: name.into(), put, height: y + foot, bar: [800.0, 800.0] }
    }
    /// Something stands at its foot from `bar` on; from `low` on it covers the page.
    pub fn over(self, bar: f32, low: f32) -> Self {
        Sheet { bar: [bar, low], ..self }
    }
    /// How far it scrolls on a glass 800 high.
    pub fn max(&self) -> f32 {
        (self.height - 800.0).max(0.0)
    }
    /// All of it `by` lower, on a glass (what was found stands over the field, its last thing nearest to the thumb).
    pub fn lower(&mut self, by: f32) {
        for put in &mut self.put {
            put.y += by;
        }
        self.height += by;
    }

    /// What lies under (x, y) of the glass while the page is scrolled by `off` and nothing on it moves.
    #[cfg(test)]
    pub fn at(&self, x: f32, y: f32, off: f32) -> Option<(usize, usize)> {
        self.find(x, y + off, |n| self.put[n].y)
    }
    /// What lies at (x, y) of the page: which piece, wherever that stands now, and which part of it. The seam under a box is that box's.
    pub fn find(&self, x: f32, y: f32, top: impl Fn(usize) -> f32) -> Option<(usize, usize)> {
        let n = (0..self.put.len()).find(|&n| (top(n)..top(n) + self.put[n].h + s::seam().min(8.0)).contains(&y))?;
        let h = self.put[n].h;
        Some((n, self.put[n].piece.part_at(h, x, (y - top(n)).min(h - 0.5))?))
    }
    /// What part `i` of piece `n` does.
    pub fn act(&self, n: usize, i: usize) -> Option<&A> {
        let q = self.put.get(n)?;
        q.piece.spots(q.h).into_iter().nth(i)?.act
    }

    /// Where on the glass something moves by itself: the ring, what is going on, and the signs, while those move (`signs`).
    pub fn lively(&self, off: f32, signs_move: bool) -> Vec<Rect> {
        let mut out = Vec::new();
        for q in &self.put {
            let y = q.y - off;
            // (a sign's torn line may reach over its box; a key's ring stands wherever its word leaves it)
            let mut part = |x: f32, y: f32, side: f32| out.push(st::rect(x - 5.0, y - 5.0, side + 10.0, side + 10.0));
            let end = s::X + s::W - s::IN;
            match &q.piece {
                Piece::Key { front: Front::Ring | Front::Going, .. } => out.push(st::rect(s::X, y, s::W, q.h)),
                Piece::Label { going: true, .. } => part(end - 24.0, y - 2.0, 24.0),
                Piece::Row(r) => {
                    if r.sign == Sign::Ring || signs_move && r.sign != Sign::None {
                        part(s::SIGN_X, y + (q.h - signs::SIDE) / 2.0, signs::SIDE);
                    }
                    if r.end == End::Going {
                        part(end - 24.0, y + q.h / 2.0 - 12.0, 24.0);
                    }
                }
                Piece::Tiles { across, high, all, .. } if signs_move => {
                    for (n, _) in all.iter().enumerate().filter(|(_, tile)| matches!(tile.face, Face::Light | Face::Dark)) {
                        let [x, dy, ..] = tile_at(n, *across, *high);
                        part(x + TILE_SIGN, y + dy + TILE_SIGN, signs::SIDE);
                    }
                }
                Piece::Code { code, going: true, .. } => part(180.0 - 12.0, y + 108.0 + code_more(code), 24.0),
                Piece::Nothing { ring: true, .. } => part(180.0 - RING / 2.0, y, RING),
                Piece::Scene { picture: Picture::Made(m), .. } => {
                    if m.borrow().moves() != fp::made::Moves::Still {
                        part(180.0 - signs::LARGE / 2.0 - 3.0, y - 3.0, signs::LARGE + 6.0);
                    }
                }
                Piece::Scene { .. } if signs_move => part(180.0 - signs::LARGE / 2.0, y, signs::LARGE),
                _ => {}
            }
        }
        let glass = st::rect(0.0, 0.0, 360.0, 800.0);
        out.into_iter().map(|r| r.intersect(glass)).filter(|r| !r.is_empty()).collect()
    }
}
/// How far in from its corner the sign of a tile stands: what one sees of it begins where the tile's words do.
const TILE_SIGN: f32 = 20.0;

/// How a page looks at this moment: what leaf.rs knows of each of its pieces.
pub struct Pen<'a> {
    pub f: &'a Typography,
    /// The seconds what is going on is at, and her ring; and its signs (0 for ever: they stand).
    pub at: f64,
    pub signs: f64,
    /// How a part of piece `n` stands under a finger; and how much of its light a piece has that was looked for, or that led to the page over this one.
    pub press: &'a dyn Fn(usize, usize) -> Pressed,
    pub lit: &'a dyn Fn(usize) -> f32,
    /// How far part `i` of piece `n` is on, that is to be `on`: a switch, a tile that is chosen, a row that is meant (`LIT`).
    pub on: &'a dyn Fn(usize, usize, bool) -> f32,
    /// The number of piece `n` on its way to where it is.
    pub level: &'a dyn Fn(usize, f32) -> f32,
    /// How many seconds ago the value of piece `n` was copied, while a light runs through it.
    pub copied: &'a dyn Fn(usize) -> Option<f64>,
    pub slider: &'a dyn Fn(&'static str) -> Option<&'a Slider>,
    pub choice: &'a dyn Fn(&'static str) -> Option<&'a Choice>,
    pub sky: Option<&'a crate::night::Sky>,
}
pub const LIT: usize = 50;

impl Pen<'_> {
    /// The page as it stands, scrolled by `off`: its name, and all that is on it.
    #[cfg(test)]
    pub fn draw<A>(&self, cv: &mut Canvas, sheet: &Sheet<A>, off: f32) {
        self.name(cv, &sheet.name, off);
        for n in 0..sheet.put.len() {
            self.rests(cv, sheet, n, off);
        }
    }
    /// The name of the page goes with it.
    pub fn name(&self, cv: &mut Canvas, name: &str, off: f32) {
        let up = -fp::px(off);
        let y = s::NAME_Y + up as f32 / SCALE;
        if !name.is_empty() && y + 22.0 > 0.0 {
            cv.shifted(up, |cv| s::name(cv, self.f, name, y));
        }
    }
    /// Piece `n` where it rests, on a page scrolled by `off`: its words with it, to the pixel.
    pub fn rests<A>(&self, cv: &mut Canvas, sheet: &Sheet<A>, n: usize, off: f32) {
        let (q, up) = (&sheet.put[n], -fp::px(off));
        let y = q.y + up as f32 / SCALE;
        // (only what is to be seen; a slider may stretch and a sign reach over its box)
        if !cv.clip().intersect(st::rect(0.0, y - 8.0, 360.0, q.h + 16.0)).is_empty() {
            cv.shifted(up, |cv| self.piece(cv, n, &q.piece, y, q.h));
        }
    }

    fn tone(&self, n: usize, i: usize) -> f32 {
        (self.press)(n, i).tone.max((self.lit)(n))
    }

    /// Piece `n`, its top at `y`.
    pub fn piece<A>(&self, cv: &mut Canvas, n: usize, piece: &Piece<A>, y: f32, h: f32) {
        let (f, t) = (self.f, s::t());
        match piece {
            Piece::Gap => {}
            Piece::Label { text, going: busy, .. } => {
                s::label(cv, f, text, y);
                if *busy {
                    going(cv, s::X + s::W - s::IN - 12.0, y + 10.0, self.at);
                }
            }
            Piece::Row(row) => self.row(cv, n, row, y, h),
            Piece::Tiles { across, high, all, .. } => {
                for (i, tile) in all.iter().enumerate() {
                    self.tile(cv, (n, i), tile, tile_at(i, *across, *high), y);
                }
            }
            Piece::Slider(slide) => {
                if let Some(slider) = (self.slider)(slide.key) {
                    slider.draw(cv, f, s::X, y, &bar_tones((self.lit)(n)), Head::Name(slide.name), &slide.written(slider.shown()));
                }
            }
            Piece::Choice { key, words, .. } => {
                if let Some(choice) = (self.choice)(key) {
                    choice.draw(cv, f, s::X, y, &bar_tones((self.lit)(n)), &words.iter().map(String::as_str).collect::<Vec<_>>());
                }
            }
            Piece::Figure { value, line, .. } => s::figure(cv, f, value, line, y),
            Piece::Used { used, of, free } => s::used(cv, f, used, of, free, y),
            Piece::Level { percent } => self.full(cv, n, *percent, y),
            Piece::Say { name, line } => {
                p::mid(cv, f, p::title(), &fit(f, p::title(), name, 304.0), 180.0, y, t.ink);
                p::mid(cv, f, s::body(), &fit(f, s::body(), line, 304.0), 180.0, y + 24.0, t.quiet);
            }
            Piece::Facts(all) => {
                s::tile(cv, y, h, t.tile);
                for (i, (name, value)) in all.iter().enumerate() {
                    self.fact(cv, name, value, y + s::APART + FACT * i as f32);
                }
            }
            Piece::Note(text) => s::note(cv, f, &s::note_lines(f, text), y, t.quiet),
            Piece::Fault(text) => s::note(cv, f, &s::note_lines(f, text), y, t.fault),
            Piece::Code { code, line, going: busy } => {
                s::tile(cv, y, h, t.tile);
                for (i, part) in code.lines().enumerate() {
                    p::mid(cv, f, s::code_style(), part, 180.0, y + 28.0 + CODE_LINE * i as f32, t.ink);
                }
                let y = y + code_more(code);
                s::note_mid(cv, f, &s::mid_lines(f, line), y + 80.0, t.soft);
                if *busy {
                    going(cv, 180.0, y + 120.0, self.at);
                }
            }
            Piece::Key { word, front, fill, .. } => s::key(cv, f, [s::X, y, s::W], word, *front, *fill, (self.press)(n, 0), self.at),
            Piece::Keys(keys) => {
                for (i, (word, _)) in keys.iter().enumerate() {
                    let [x, _, w, _] = half(i);
                    s::key(cv, f, [x, y, w], word, Front::None, Fill::Grey, (self.press)(n, i), self.at);
                }
            }
            Piece::Pad { acts, ready, word } => {
                for i in 0..acts.len() {
                    let ([x, dy, w, h], done) = (tile_at(i, 3, DIGIT), i == 11);
                    let (y, tone) = (y + dy, self.tone(n, i));
                    let (fill, ink) = if done && *ready { (violet::mix(t.full, t.full_down, tone), t.on) } else { (violet::mix(t.tile, t.down, tone), if done { t.soft } else { t.ink }) };
                    st::soft(cv, x, y, w, h, st::ROW_RADIUS, fill);
                    match i {
                        9 => s::icon(cv, "left", x + (w - 20.0) / 2.0, y + (h - 20.0) / 2.0, 20.0, 1.7, ink),
                        11 => p::mid(cv, f, s::key_style(), word, x + w / 2.0, y + (h - 20.0) / 2.0, ink),
                        _ => p::mid(cv, f, p::figure(), &(if i == 10 { 0 } else { i + 1 }).to_string(), x + w / 2.0, y + (h - 30.0) / 2.0, ink),
                    }
                }
            }
            Piece::Field { name, text, hint, caret, pill, .. } => {
                s::tile(cv, y, h, t.tile);
                let (top, mut left, mut right) = (s::middle(y, h), s::X + s::IN, s::X + s::W - s::IN);
                if !name.is_empty() {
                    words(cv, f, name, left, top, TYPED - 8.0, t.soft);
                    left += TYPED;
                }
                if let Some((word, _)) = pill {
                    right = self.end_pill(cv, word, y, h, self.tone(n, 1)) - s::BESIDE;
                }
                // (what is written, and what could be, at one place, whether one writes there or not)
                match (*caret, text.is_empty()) {
                    // (the caret keeps clear of a hint; without one it stands where the first letter will)
                    (true, true) if hint.is_empty() => {}
                    (true, true) => select::hint(cv, f, s::body(), hint, left, top, right - left, t.soft),
                    (false, true) => drop(words(cv, f, hint, left, top, right - left, t.soft)),
                    (false, false) => drop(words(cv, f, text, left, top, right - left, t.ink)),
                    _ => {}
                }
                if *caret {
                    select::words(cv, f, s::body(), text, left, top, right - left, t.ink);
                }
            }
            Piece::Scene { picture, name, line } => {
                let (x, side) = (180.0 - signs::LARGE / 2.0, signs::LARGE);
                match picture {
                    Picture::Made(m) => m.borrow().draw(cv, 180.0, y + side / 2.0, side, t.mark),
                    &Picture::Finger(share) => {
                        let share = (self.level)(n, share).clamp(0.0, 1.0);
                        signs::draw_large(cv, x, y, self.signs, violet::mix(t.page, t.mark, 0.16));
                        let clip = cv.clip();
                        cv.set_clip(clip.intersect(st::rect(0.0, y + side * (1.0 - share), 360.0, side + 8.0)));
                        signs::draw_large(cv, x, y, self.signs, t.mark);
                        cv.set_clip(clip);
                    }
                }
                let top = y + side + SCENE_GAP;
                p::mid(cv, f, p::title(), &fit(f, p::title(), name, 304.0), 180.0, top, t.ink);
                for (n, line) in line.lines().enumerate() {
                    p::mid(cv, f, s::body(), &fit(f, s::body(), line, 304.0), 180.0, top + 24.0 + 20.0 * n as f32, t.quiet);
                }
            }
            Piece::Course(course) => course.draw(cv, f, y),
            Piece::Sky(night) => {
                if let Some(sky) = self.sky {
                    // (filled with the light the slider over it is at)
                    let warm = (self.slider)("nightWarm").map_or(night.warm, |s| (s.shown() * 100.0).round() as u8);
                    sky.draw(cv, f, y, night, warm, violet::mix(t.tile, t.down, (self.lit)(n)));
                }
            }
            Piece::Nothing { ring, name, line } => {
                let top = y + if *ring { RING + 16.0 } else { 0.0 };
                if *ring {
                    fp::ring::draw(cv, 180.0, y + RING / 2.0, RING, fp::ring::Mode::Idle, self.at, t.ink);
                }
                p::mid(cv, f, p::title(), &fit(f, p::title(), name, 304.0), 180.0, top, t.ink);
                p::mid(cv, f, s::body(), line, 180.0, top + 24.0, t.quiet);
            }
        }
    }

    /// A word on a pill at the end of a box: as much room beside it as over and under it. Where it begins.
    fn end_pill(&self, cv: &mut Canvas, word: &str, y: f32, h: f32, tone: f32) -> f32 {
        let (t, w) = (s::t(), p::pill_width(self.f, word));
        let over = (h - s::PILL_H) / 2.0;
        let x = s::X + s::W - over - w;
        cv.round_rect(st::rect(x, y + over, w, s::PILL_H), s::PILL_H / 2.0 * SCALE, violet::mix(t.deep, t.deep_down, tone));
        // (a short word has a pill wide enough for a finger, and stands in its middle)
        p::mid(cv, self.f, s::body(), word, x + w / 2.0, y + over + 10.0, t.ink);
        x
    }
    fn fact(&self, cv: &mut Canvas, name: &str, value: &str, y: f32) {
        let (f, t) = (self.f, s::t());
        let value = fit(f, s::body(), value, s::W - 2.0 * s::IN - f.width(s::body(), name) - s::BESIDE);
        f.label(cv, s::body(), name, s::WORDS, y + 8.0, t.soft);
        f.label_end(cv, s::body(), &value, s::X + s::W - s::IN, y + 8.0, t.ink);
    }
    fn sign(&self, cv: &mut Canvas, sign: &Sign, y: f32, h: f32) {
        let (t, left, top) = (s::t(), s::SIGN_X, y + (h - signs::SIDE) / 2.0);
        match sign {
            Sign::None => {}
            Sign::Own(name) => {
                signs::draw(cv, name, left, top, self.signs, t.mark);
            }
            Sign::App(name) => p::sign(cv, name, left, top, signs::SIDE, self.signs, self.signs == 0.0, t.mark),
            Sign::Ring => fp::ring::draw(cv, left + signs::SIDE / 2.0, y + h / 2.0, signs::SIDE, fp::ring::Mode::Idle, self.at, t.ink),
        }
    }

    fn tile<A>(&self, cv: &mut Canvas, (n, i): (usize, usize), tile: &Tile<A>, [x, dy, w, h]: [f32; 4], y: f32) {
        let (f, t, y) = (self.f, s::t(), y + dy);
        let (tone, chosen) = (self.tone(n, i), (self.on)(n, i, tile.on));
        let name = |cv: &mut Canvas, ink: Color| {
            words(cv, f, &tile.name, x + s::IN, y + h - 40.0, w - 2.0 * s::IN - 28.0, ink);
            if let Some(ink) = p::faint(ink, chosen) {
                s::icon(cv, "check", x + w - s::IN - 18.0, y + h - 40.0, 20.0, 1.8, ink);
            }
        };
        match tile.face {
            Face::Light | Face::Dark => {
                let dark = tile.face == Face::Dark;
                let own = s::tones(dark);
                let fill = violet::mix(own.page, own.down, tone);
                // (on a page of its own colour a line says where it ends)
                if dark == s::dark() {
                    st::soft(cv, x, y, w, h, st::ROW_RADIUS, t.line);
                    st::soft(cv, x + 1.0, y + 1.0, w - 2.0, h - 2.0, st::ROW_RADIUS - 1.0, fill);
                } else {
                    st::soft(cv, x, y, w, h, st::ROW_RADIUS, fill);
                }
                let sign = if dark { "moon" } else { "sun" };
                if !signs::draw(cv, sign, x + TILE_SIGN, y + TILE_SIGN, self.signs, own.mark) {
                    p::sign(cv, sign, x + TILE_SIGN, y + TILE_SIGN, signs::SIDE, self.signs, self.signs == 0.0, own.mark);
                }
                name(cv, own.ink);
            }
            Face::Home { list, field, key } => {
                st::soft(cv, x, y, w, h, st::ROW_RADIUS, violet::mix(t.tile, t.down, tone));
                home(cv, x + s::IN, y + s::IN, list, field, key);
                name(cv, t.ink);
            }
        }
    }

    /// How full the battery is: the box itself, black from its left end, and the figure in it in both inks.
    fn full(&self, cv: &mut Canvas, n: usize, percent: Option<u8>, y: f32) {
        let (f, t, clip) = (self.f, s::t(), cv.clip());
        let says = percent.map_or_else(|| "\u{2013}".to_string(), |p| format!("{p}%"));
        let level = (self.level)(n, percent.map_or(0.0, |p| f32::from(p) / 100.0)).clamp(0.0, 1.0);
        let edge = fp::px(s::X + s::W * level);
        let whole = st::rect(s::X, y, s::W, LEVEL_BOX);
        s::tile(cv, y, LEVEL_BOX, t.tile);
        cv.set_clip(clip.intersect(Rect::new(whole.x0, whole.y0, edge, whole.y1)));
        s::tile(cv, y, LEVEL_BOX, t.full);
        cv.set_clip(clip);
        if level > 0.02 && level < 0.995 {
            corners(cv, edge, y, LEVEL_BOX, t.tile);
        }
        let (style, left, top) = (p::thin(64.0, 64.0), s::WORDS - 2.0, y + LEVEL_BOX - s::OVER - 64.0);
        for (from, to, ink) in [(whole.x0, edge, t.on), (edge, whole.x1, t.ink)] {
            cv.set_clip(clip.intersect(Rect::new(from, whole.y0, to, whole.y1)));
            fp::kit::large(cv, f, style, &says, left, top, ink);
        }
        cv.set_clip(clip);
    }

    fn row<A>(&self, cv: &mut Canvas, n: usize, r: &Row<A>, y: f32, h: f32) {
        let (f, t) = (self.f, s::t());
        // (a switch and a word on a pill show themselves that they are meant; the rest of a row is dark where it does something else)
        let (apart, by_itself) = (r.also.is_some(), matches!(r.end, End::Switch(_) | End::Pill(_)));
        let tone = if by_itself && !apart { (self.lit)(n) } else { self.tone(n, 0) };
        s::tile(cv, y, h, violet::mix(violet::mix(t.tile, t.down, tone), t.deep_down, (self.on)(n, LIT, r.lit)));
        let (ink, soft) = (if r.off { t.soft } else { t.ink }, t.soft);
        self.sign(cv, &r.sign, y, h);
        let left = if r.sign == Sign::None { s::WORDS } else { s::BY_SIGN };
        // from the right: what ends it, its value, and the room that is left for its words
        let (side, mid, end) = (s::X + s::W - s::IN, y + h / 2.0, usize::from(apart));
        let mut right = side;
        if r.leads && !by_itself {
            s::leads(cv, side, mid, soft);
            right -= s::LEADS + s::BEFORE;
        }
        match r.end {
            End::None => {}
            End::Check(chosen) => {
                // (its place is kept on the others)
                if let Some(ink) = p::faint(ink, (self.on)(n, end, chosen)) {
                    s::icon(cv, "check", right - 18.0, mid - 10.0, 20.0, 1.8, ink);
                }
                right -= 20.0 + s::APART;
            }
            End::Switch(on) => {
                s::switch(cv, right, mid, (self.on)(n, end, on), (self.press)(n, end).tone);
                right -= s::SWITCH.0 + s::BESIDE;
            }
            End::Pill(word) => right = self.end_pill(cv, word, y, h, self.tone(n, end)) - s::BESIDE,
            End::Air(bars, asks) => {
                s::air(cv, right - 19.0, mid - 10.0, bars, ink, t.tile);
                right -= 20.0 + s::BESIDE;
                if asks {
                    lock(cv, right + s::BESIDE - s::APART - 18.0, mid - 9.0, soft);
                    right -= 18.0 + s::APART;
                }
            }
            End::Bars(much) => {
                s::bars(cv, right - 19.0, mid - 10.0, much, ink, t.tile);
                right -= 20.0 + s::BESIDE;
            }
            End::Going => {
                going(cv, right - 12.0, mid, self.at);
                right -= 24.0 + s::BESIDE;
            }
        }
        if !r.value.is_empty() {
            // (a value gives way to the name, down to a third of the row)
            let room = (right - left - f.width(s::body(), &r.name) - s::BESIDE).max(s::W / 3.0);
            let value = fit(f, s::body(), &r.value, room);
            let (at, top) = (right - f.width(s::body(), &value), s::middle(y, h));
            match (self.copied)(n).filter(|_| r.copies) {
                Some(since) => glint::draw(cv, f, s::body(), &value, at, top, soft, ink, since),
                None => f.label(cv, s::body(), &value, at, top, soft),
            }
            right = at - s::BESIDE;
        }
        // (the arrow of a row that ends in a switch belongs to its name)
        let arrow = r.leads && by_itself;
        let room = right - left - if arrow { BY_NAME + s::LEADS } else { 0.0 };
        let two = !r.line.is_empty();
        let first = if two { mid - 20.0 } else { s::middle(y, h) };
        let wide = words(cv, f, &r.name, left, first, room, ink);
        if arrow {
            s::leads(cv, fp::snap(left + wide + BY_NAME + s::LEADS), first + 10.5, soft);
        }
        if two {
            words(cv, f, &r.line, left, first + 20.0, right - left, soft);
        }
    }
}

/// How round an upright edge within a box is at its two ends.
const PART_ROUND: f32 = 6.0;
/// `ground` in the two corners of an upright edge at column `x` (device pixels), of what lies left of it.
fn corners(cv: &mut Canvas, x: i32, y: f32, h: f32, ground: Color) {
    let (r, y0, y1) = (PART_ROUND * SCALE, fp::px(y), fp::px(y + h));
    for (row, col) in (0..r as i32).flat_map(|row| (0..r as i32).map(move |col| (row, col))) {
        let cover = ((r - col as f32 - 0.5).hypot(r - row as f32 - 0.5) - r + 0.5).clamp(0.0, 1.0);
        if cover > 0.0 {
            cv.blend(x - 1 - col, y0 + row, ground, cover);
            cv.blend(x - 1 - col, y1 - 1 - row, ground, cover);
        }
    }
}

/// Home, 122 by 124 at (x, y): its tiles or its list, a field over them, and Violet's key at its foot.
fn home(cv: &mut Canvas, x: f32, y: f32, list: bool, field: bool, key: u8) {
    let t = s::t();
    let boxed = |cv: &mut Canvas, [dx, dy, w, h]: [f32; 4], r: f32, fill: Color| cv.round_rect(st::rect(x + dx, y + dy, w, h), r * SCALE, fill);
    let from = if field { 18.0 } else { 0.0 };
    if field {
        boxed(cv, [0.0, 0.0, 122.0, 14.0], 7.0, t.deep_down);
    }
    if list {
        for n in 0..if field { 5 } else { 6 } {
            boxed(cv, [0.0, from + 21.5 * n as f32, 122.0, 17.5], 6.0, t.page);
        }
    } else {
        let h = ((124.0 - from - 8.0) / 3.0 * SCALE).floor() / SCALE;
        for n in 0..6 {
            boxed(cv, [63.0 * (n % 2) as f32, from + (h + 4.0) * (n / 2) as f32, 59.0, h], 8.0, t.page);
        }
    }
    match key {
        1 => boxed(cv, [41.0, 106.0, 40.0, 14.0], 7.0, t.full),
        2 => boxed(cv, [100.0, 102.0, 18.0, 18.0], 9.0, t.full),
        3 => boxed(cv, [4.0, 104.0, 114.0, 16.0], 8.0, t.full),
        _ => {}
    }
}

/// The greys of a slider, a choice and a bar on these pages, `lit` where one was looked for.
fn bar_tones(lit: f32) -> slider::Tones {
    let t = s::t();
    slider::Tones { empty: violet::mix(t.tile, t.down, lit), full: t.full, ink: t.ink, soft: t.quiet, on: t.on, grip: 0xFF80_8080 }
}

/// A small lock as a line (18 across): a network that asks for a password.
fn lock(cv: &mut Canvas, x: f32, y: f32, ink: Color) {
    let (k, w) = (18.0 / 24.0 * SCALE, 1.5 * SCALE);
    let (x, y) = (x * SCALE, y * SCALE);
    let line = |cv: &mut Canvas, a: (f32, f32), b: (f32, f32)| cv.line(x + a.0 * k, y + a.1 * k, x + b.0 * k, y + b.1 * k, w, ink);
    let (l, r, top, foot, c) = (5.0, 19.0, 11.0, 20.5, 2.5);
    line(cv, (l + c, top), (r - c, top));
    line(cv, (l + c, foot), (r - c, foot));
    line(cv, (l, top + c), (l, foot - c));
    line(cv, (r, top + c), (r, foot - c));
    let turn = std::f32::consts::FRAC_PI_2;
    for (cx, cy, from) in [(r - c, top + c, 0.0), (l + c, top + c, turn), (l + c, foot - c, -2.0 * turn), (r - c, foot - c, -turn)] {
        cv.arc(x + cx * k, y + cy * k, c * k, w, from, from + turn, ink);
    }
    line(cv, (8.5, top), (8.5, 7.5));
    line(cv, (15.5, top), (15.5, 7.5));
    cv.arc(x + 12.0 * k, y + 7.5 * k, 3.5 * k, w, 0.0, 2.0 * turn, ink);
}

/// Something is going on: Violet's ring while it waits, 24 across round (cx, cy).
pub fn going(cv: &mut Canvas, cx: f32, cy: f32, at: f64) {
    fp::ring::draw(cv, cx, cy, 24.0, fp::ring::Mode::Load, at, s::t().ink);
}

#[cfg(test)]
#[path = "sheet_tests.rs"]
mod tests;
