//! A page of a store: what stands on it and where (points, from the top of what scrolls), drawn from that, and a touch
//! looked up in the same place. `H` is what a touch can press, `O` what only that store draws (its own parts).
use super::arrival::{Arrival, Focus};
use super::parts::{self as p, Says, FAINT, IN, INK, SOFT, SOFT_TILE, TW, TX, W, X};
use super::pics::{self, Picture};
use super::sift::Sift;
use super::turn;
use super::versions;
use crate::{
    faceplate::{self as fp, edges, glint, studio as st, touch::Pressed, Typography, SCALE},
    select, Canvas, Color, Rect,
};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

/// How wide the screen of a phone is: the page's one, two across, three across. (With their frames two or three of them stand as far from the glass as from each
/// other, `ALL`: 12, 162, 12, 162, 12.)
pub const ONE: f32 = 180.0;
pub const TWO: f32 = 154.0;
pub const THREE: f32 = 98.0;
/// What is between the phones of a page, between them and the glass, and between a phone and its name. The next row stands `NEXT` under that. (The owner, 27 December, of the
/// App Store: "the spacing definitely needs some refinement". They stood 15 from the glass, 14 apart, and their names 8 under them.)
pub const ALL: f32 = 12.0;
pub const NEXT: f32 = 32.0;

/// How thick the frame of such a phone is, and how high its screen, as they are drawn: on whole pixels.
fn edge(w: f32) -> f32 {
    fp::snap(pics::body(w))
}
fn high(w: f32) -> f32 {
    fp::snap(pics::tall(w))
}
/// How wide a line under a phone may be: as the phone is.
pub fn under(w: f32) -> f32 {
    w + 2.0 * edge(w)
}
/// How far under the top of a phone's screen its name begins.
fn named(w: f32) -> f32 {
    high(w) + edge(w) + ALL
}

/// A name under a phone `w` wide, all of it: in two lines where one has no room for it.
pub fn whole(f: &Typography, name: &str, w: f32) -> String {
    if f.width(p::body(), name) <= under(w) {
        return name.into();
    }
    let lines = p::balanced(f, name, under(w));
    let (first, rest) = lines.split_first().map_or((name, &[][..]), |(a, b)| (a.as_str(), b));
    if rest.is_empty() { name.into() } else { format!("{first}\n{}", rest.join(" ")) }
}
/// What stands under a phone of which there are three across, and nothing of it is cut: the name, in two lines where one has no room for it, and what comes
/// second where there is a line left for it and room in that. (Half of its maker's name says nobody.)
pub fn small(f: &Typography, name: &str, second: &str) -> [String; 2] {
    let name = whole(f, name, THREE);
    let room = !name.contains('\n') && f.width(p::body(), second) <= under(THREE);
    [name, if room { second.into() } else { String::new() }]
}

/// The name under one of three that is on the phone: with a check before it, which `under` draws. Both may reach a little into the room beside the phone, before the name takes a second line for that.
pub fn checked(f: &Typography, name: &str) -> String {
    let check = CHECK[0] + CHECK[1];
    let name = if f.width(p::body(), name) + check <= under(THREE) + 8.0 { name.into() } else { whole(f, name, THREE - check) };
    format!("{CHECKED}{name}")
}
/// What such a name begins with; how large the check is, and how far before the name it stands.
const CHECKED: char = '\u{2713}';
const CHECK: [f32; 2] = [14.0, 4.0];

/// What ends a row.
pub enum Trail<H> {
    None,
    Pill(&'static str, H),
    Check,
    Arrow,
    Going,
    /// Something comes: how much of it is there, in the place of the key that fetched it.
    Share(f32),
}

pub enum El<H, O> {
    Title(String),
    Centre(String, Color),
    /// The field that leads to the search, or the one that is typed into.
    Search(Option<String>),
    /// The name of a part of a first page, a sign at its right where there is more of it.
    Part(String, Option<H>),
    /// The name of a part on the page of one thing.
    Sub(String),
    /// `face`: its sign is the picture of the person `first` names.
    Row { sign: String, face: bool, first: String, second: String, trail: Trail<H> },
    Tile(&'static str, &'static str),
    /// `sign` stands on it where there is no picture; empty: the picture is on its way. `focus`: how that, or the sign, is seen.
    Phone { pic: String, sign: String, first: String, second: String, focus: Focus },
    /// How many pictures there are of one thing, and which is to be seen.
    Dots(usize, f32),
    /// Up to three figures side by side, each over its word; and one alone, in the middle of its place, for a page on which each leads somewhere else (`Page::figures`).
    Figures(Vec<(String, String)>),
    Figure(String, String),
    /// The star one gives: given or not.
    Star(bool),
    Key { says: Says, look: p::Look },
    /// The page's one key where it fetches something (arrival.rs), as it stands now, and what presses it: it still comes back from a finger
    /// when there is nothing to press any more.
    Arrival(Box<Arrival>, H),
    /// Lines from the left, or each in the middle and soft.
    Text(Vec<String>, bool),
    Tree(Vec<(Option<H>, String, String, String, usize)>),
    /// A row of one line: its name, what there is to say at its end, and whether an arrow there says that it leads to more.
    Line { name: String, value: String, leads: bool },
    /// A version of an app in its row, and the key in one that is open (versions.rs).
    Version(Box<versions::Row>),
    Bring(versions::Bring),
    /// It is being made: Violet's dots put it together (faceplate::made). Whoever has it brings it on.
    Made(Rc<RefCell<fp::made::Made>>),
    Steps(Vec<&'static str>, usize),
    Box(&'static str, Vec<String>, bool),
    Disc(&'static str),
    Big(String, &'static str),
    Own(O),
}

pub struct Put<H, O> {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub el: El<H, O>,
    pub hit: Option<H>,
}
/// Where the head of a page that was opened ends, and one with a line under its name.
pub const HEAD: f32 = p::DISC_Y + 44.0 + 8.0;
pub const HEAD_2: f32 = p::NAME_Y + 22.0 + 20.0 + 3.0;

/// One page laid out.
pub struct Page<H, O> {
    pub put: Vec<Put<H, O>>,
    pub height: f32,
    /// How much of the screen scrolls, down to its foot.
    pub view: f32,
    pub right: Option<(&'static str, H)>,
    /// Or a word in that corner (Edit, Done).
    pub word: Option<Word<H>>,
    pub back: bool,
    /// The way back is a cross: what was changed here is not kept.
    pub close: bool,
    /// All that stands at its head goes with what scrolls, the round keys too, and is there again at the top; else it scrolls under them. (Until version 26 a head could also come back over the page as soon as one
    /// scrolled up. The owner, 28 December: "it comes down but not the way I wanted and also I dont really like that either".)
    pub along: bool,
    /// How far down the page's head reaches: what floats in it stays there (`stays`); 0: nothing does.
    pub fixed: f32,
    /// It is a part of a picture that is put together, and goes out of sight only with that: no soft edges of its own.
    pub bare: bool,
    pub places: bool,
    /// The page's key stands at the screen's foot, over what scrolls.
    pub foot: Option<(El<H, O>, Option<H>)>,
    /// The page is the picture itself, touched.
    pub full: bool,
    /// The phone with this picture is on its way from here or to here (turn.rs `fade`): it is not drawn, its words are.
    pub gone: Option<String>,
}

pub struct Word<H> {
    pub text: &'static str,
    pub dark: bool,
    pub off: bool,
    pub hit: H,
}

/// A phone in a grid of phones.
pub struct Card<H> {
    pub pic: String,
    pub sign: String,
    pub first: String,
    pub second: String,
    pub hit: Option<H>,
}

/// Where the key at the foot of a page stands.
pub const FOOT_KEY: f32 = 800.0 - st::FOOT_BOTTOM - st::KEY_H;

impl<H, O> Page<H, O> {
    /// It belongs to the page's head, which ends at `fixed`: it is where it is while the page runs away under it. Bare words, the page's
    /// name and the line under it, are the page's and go with it (the owner, 25 December: "the top white edge is bad … I want
    /// free flow"): nothing is laid over what scrolls, and nothing white round what floats.
    fn stays(&self, put: &Put<H, O>) -> bool {
        put.y + put.h <= self.fixed && matches!(put.el, El::Disc(_) | El::Search(_))
    }
    /// How far the round keys are up with a page that is scrolled by `off`.
    fn keys_up(&self, off: f32) -> f32 {
        if self.along { off } else { 0.0 }
    }
    /// How far down the head reaches as it stands now, with all that is in it.
    fn low(&self) -> f32 {
        let keys = if self.along || !(self.back || self.right.is_some() || self.word.is_some()) { 0.0 } else { p::DISC_Y + 44.0 };
        self.put.iter().filter(|q| self.stays(q)).map(|q| q.y + q.h).fold(keys, f32::max)
    }
    /// Where what scrolls goes out of sight: under the lowest thing that stands at the head (the line of the time, if nothing else does) and the highest at the foot.
    pub fn edges(&self, off: f32) -> edges::Page {
        if self.bare {
            return edges::Page::new();
        }
        let head = self.low().max(edges::TIME);
        let page = edges::Page::new().head(head, off);
        let foot = self.places.then_some(self.view).into_iter().chain(self.foot.as_ref().map(|_| FOOT_KEY)).reduce(f32::min);
        foot.map_or(page, |bar| page.foot(bar, self.max() - off))
    }
    pub fn new(view: f32, back: bool) -> Self {
        Page { put: Vec::new(), height: 0.0, view, right: None, word: None, back, close: false, along: false, fixed: 0.0, bare: false, places: false, foot: None, full: false, gone: None }
    }
    pub fn at(&mut self, x: f32, y: f32, w: f32, h: f32, el: El<H, O>, hit: Option<H>) {
        self.put.push(Put { x, y, w, h, el, hit });
    }
    /// `el` right under what is there, `gap` below it, as wide as tiles are.
    pub fn add(&mut self, gap: f32, h: f32, el: El<H, O>, hit: Option<H>) -> &mut Self {
        let y = self.height + gap;
        self.at(TX, y, TW, h, el, hit);
        self.height = y + h;
        self
    }
    pub fn row(&mut self, gap: f32, el: El<H, O>, hit: Option<H>) {
        self.add(gap, p::ROW_H, el, hit);
    }
    /// A row of one line.
    pub fn line(&mut self, gap: f32, name: &str, value: &str, leads: bool, hit: Option<H>) {
        self.add(gap, st::LINE_H, El::Line { name: name.into(), value: value.into(), leads }, hit);
    }
    /// Up to three figures side by side, each over its word, and what a touch on each is.
    pub fn figures(&mut self, gap: f32, all: Vec<(String, String, Option<H>)>) {
        let (y, middles) = (self.height + gap, CENTRES[all.len().clamp(1, 3) - 1]);
        let w = TW / middles.len() as f32;
        for ((figure, word, hit), cx) in all.into_iter().zip(middles) {
            self.at(cx - w / 2.0, y, w, 50.0, El::Figure(figure, word), hit);
        }
        self.height = y + 50.0;
    }
    /// The name of a part of a first page, `gap` under what is there; what is in it follows.
    pub fn part(&mut self, gap: f32, name: &str, all: Option<H>) {
        self.add(gap, 44.0, El::Part(name.into(), all), None);
        self.height += 8.0;
    }
    /// The name of a group of rows (the rules of room: 32 under what is there, 12 over what it is the name of).
    pub fn group(&mut self, name: &str) {
        self.add(st::APART, 20.0, El::Sub(name.into()), None);
        self.height += st::UNDER;
    }
    /// The page's name in the middle of its head, and a line under it.
    pub fn head(&mut self, name: &str, line: &str) {
        self.at(X, p::NAME_Y, W, 22.0, El::Title(name.into()), None);
        if !line.is_empty() {
            // (between the keys in the page's corners)
            self.at(70.0, p::NAME_Y + 22.0, 220.0, 20.0, El::Centre(line.into(), SOFT), None);
        }
        self.height = p::BELOW;
    }
    /// The page's one phone, in the middle under its head.
    pub fn phone(&mut self, pic: &str, sign: &str, hit: Option<H>) {
        self.one(El::Phone { pic: pic.into(), sign: sign.into(), first: String::new(), second: String::new(), focus: Focus::default() }, hit);
    }
    /// The same where there is more than one picture: whole phones side by side, one of them to be seen, dots under it.
    pub fn turning(&mut self, pics: &[String], at: f32, hit: Option<H>)
    where
        H: Copy,
    {
        if pics.len() < 2 {
            return self.phone(pics.first().map_or("", |p| p), "", hit);
        }
        for (n, pic) in pics.iter().enumerate().filter(|(n, _)| (*n as f32 - at).abs() < 0.99) {
            let x = 180.0 - ONE / 2.0 + TURN * (n as f32 - at);
            self.at(x, p::BELOW + 4.0, ONE, pics::tall(ONE), El::Phone { pic: pic.clone(), sign: String::new(), first: String::new(), second: String::new(), focus: Focus::default() }, hit);
        }
        self.height = p::BELOW + 8.0 + pics::tall(ONE);
        self.at(X, self.height + 9.0, W, 6.0, El::Dots(pics.len(), at), None);
    }
    fn one(&mut self, el: El<H, O>, hit: Option<H>) {
        self.at(180.0 - ONE / 2.0, p::BELOW + 4.0, ONE, pics::tall(ONE), el, hit);
        self.height = p::BELOW + 8.0 + pics::tall(ONE);
    }
    /// Whole phones, two or three across, from where the page ends. What stands under one may be of two lines each, with a '\n' between them (`whole`);
    /// there is room for two in all, and for more only at the end of a page.
    pub fn phones(&mut self, cards: Vec<Card<H>>, three: bool) {
        let (cols, w) = if three { (3, THREE) } else { (2, TWO) };
        let (step, h) = (under(w) + ALL, named(w) + 40.0);
        let top = self.height + edge(w);
        for (n, c) in cards.into_iter().enumerate() {
            let y = top + (edge(w) + h + NEXT) * (n / cols) as f32;
            let lines = [&c.first, &c.second].into_iter().filter(|l| !l.is_empty()).map(|l| l.split('\n').count()).sum::<usize>();
            let high = h + 20.0 * lines.saturating_sub(2) as f32;
            self.at(ALL + edge(w) + step * (n % cols) as f32, y, w, high, El::Phone { pic: c.pic, sign: c.sign, first: c.first, second: c.second, focus: Focus::default() }, c.hit);
            self.height = self.height.max(y + high + 4.0);
        }
    }
    /// Whole phones, three across, and under each only its name; a row is as high as the longest of its names.
    pub fn thirds(&mut self, cards: Vec<Card<H>>) {
        let step = under(THREE) + ALL;
        let mut top = self.height + edge(THREE);
        let mut cards = cards.into_iter().peekable();
        while cards.peek().is_some() {
            let row: Vec<Card<H>> = cards.by_ref().take(3).collect();
            let high = named(THREE) + 20.0 * row.iter().map(|c| c.first.split('\n').count()).max().unwrap_or(1) as f32;
            for (n, c) in row.into_iter().enumerate() {
                self.at(ALL + edge(THREE) + step * n as f32, top, THREE, high, El::Phone { pic: c.pic, sign: c.sign, first: c.first, second: c.second, focus: Focus::default() }, c.hit);
            }
            self.height = top + high + 4.0;
            top += high + NEXT + edge(THREE);
        }
    }
    fn wide(&mut self, gap: f32, el: El<H, O>, hit: Option<H>) {
        let y = self.height + gap;
        // (as wide as the tiles: what scrolls stands 8 in, what floats 12, as in Music)
        self.at(TX, y, TW, st::KEY_H, el, hit);
        self.height = y + st::KEY_H;
    }
    pub fn key(&mut self, gap: f32, word: &str, icon: &'static str, dark: bool, hit: Option<H>) {
        self.wide(gap, El::Key { says: Says::icon(word, icon), look: if dark { p::Look::DARK } else { p::Look::LIGHT } }, hit);
    }
    /// A key that says how things stand and does nothing.
    pub fn off(&mut self, gap: f32, word: &str, icon: &'static str) {
        self.wide(gap, El::Key { says: Says::icon(word, icon), look: p::Look::OFF }, None);
    }
    /// The key that fetches what the phone over it shows, whose picture comes into focus with it; `on`: it can be pressed now.
    pub fn arrival(&mut self, gap: f32, arrival: Arrival, hit: H, on: bool)
    where
        H: Copy,
    {
        // (one with nothing on its way leaves the phone to another key that has)
        let seen = arrival.focus();
        for put in self.put.iter_mut().filter(|_| seen != Focus::default()) {
            if let El::Phone { focus, .. } = &mut put.el {
                *focus = seen;
            }
        }
        self.wide(gap, El::Arrival(Box::new(arrival), hit), on.then_some(hit));
    }
    /// A key that hands work to Violet: her ring in it.
    pub fn violet(&mut self, gap: f32, word: &str, hit: H) {
        self.wide(gap, El::Key { says: Says::violet(word), look: p::Look::DARK }, Some(hit));
    }
    /// A star to give, before the first key from place `from` on, which makes room for it.
    pub fn star(&mut self, from: usize, given: bool, hit: H) {
        if let Some(key) = self.put.iter_mut().skip(from).find(|k| matches!(k.el, El::Key { .. } | El::Arrival(..))) {
            let y = key.y;
            // (two keys beside each other, as far apart as what stands under them: the owner, 28 December, "spacing between the star button and install button is too much")
            (key.x, key.w) = (TX + STAR_W + p::GAP, TW - STAR_W - p::GAP);
            self.at(TX, y, STAR_W, st::KEY_H, El::Star(given), Some(hit));
        }
    }
    pub fn say(&mut self, gap: f32, text: &str) {
        self.add(gap, 20.0, El::Centre(text.into(), SOFT), None);
    }
    /// A paragraph, from the left.
    pub fn text(&mut self, f: &Typography, gap: f32, text: &str) {
        let lines = p::pretty(f, text, TW - 2.0 * st::IN);
        self.add(gap, 20.0 * lines.len() as f32, El::Text(lines, false), None);
    }
    /// A few words in the middle of the page, set evenly.
    pub fn middle(&mut self, f: &Typography, gap: f32, text: &str) {
        let lines = p::balanced(f, text, 288.0);
        self.add(gap, 20.0 * lines.len() as f32, El::Text(lines, true), None);
    }
    pub fn tree(&mut self, rows: Vec<(Option<H>, String, String, String, usize)>) {
        self.add(0.0, p::tree_height(rows.len()), El::Tree(rows), None);
    }
    /// What there is to know about it: a row for each.
    pub fn facts(&mut self, rows: Vec<(&'static str, String)>) {
        self.group("Information");
        for (n, (name, value)) in rows.into_iter().enumerate() {
            self.line(if n > 0 { p::GAP } else { 0.0 }, name, &value, false, None);
        }
    }
    pub fn max(&self) -> f32 {
        (self.height - self.view).max(0.0)
    }
}
/// How far apart the phones of one thing stand: the next one is out of sight, and comes in whole.
pub const TURN: f32 = 280.0;
const STAR_W: f32 = 72.0;
/// How large the star on its key is.
const STAR: f32 = 26.0;
/// What a key at `at` may take up on the screen while a finger is on it.
pub fn room([x, y, w, h]: [f32; 4]) -> Rect {
    st::rect(x - ROOM, y - ROOM, w + 2.0 * ROOM, h + 2.0 * ROOM)
}
const ROOM: f32 = 12.0;
/// The small arrow at the end of a line: what is seen of it ends where words would (a third of its box is empty).
const ARROW: f32 = st::IN + 12.0;

impl<H: Copy + PartialEq, O> Page<H, O> {
    /// What lies under a finger at (x, y) of the screen while the page is scrolled by `off`, and whether it scrolls.
    pub fn hit(&self, x: f32, y: f32, off: f32, back: H) -> Option<(H, bool)> {
        let up = self.keys_up(off);
        // (what is part of the page is what one pushes that with, a key or not)
        let along = self.along;
        let near = |left: f32| (x - left - 22.0).hypot(y + up - p::DISC_Y - 22.0) < 28.0;
        if self.full || self.back && near(X) {
            return Some((back, along && !self.full));
        }
        if let Some((_, hit)) = self.right.filter(|_| near(304.0)) {
            return Some((hit, along));
        }
        if let Some(word) = self.word.as_ref().filter(|_| x >= 262.0 && (p::DISC_Y - 6.0..p::DISC_Y + 50.0).contains(&(y + up))) {
            return (!word.off).then_some((word.hit, along));
        }
        if let Some((_, hit)) = &self.foot {
            if (FOOT_KEY..FOOT_KEY + st::KEY_H).contains(&y) {
                return hit.map(|h| (h, false));
            }
        }
        if y >= self.view {
            return None;
        }
        // (what floats lies over what scrolls: it is asked first)
        let all = [true, false].into_iter().flat_map(|head| self.put.iter().rev().filter(move |q| self.stays(q) == head).map(move |q| (head, q)));
        for (head, put) in all {
            let cy = if head { y } else { y + off };
            let within = |x0: f32, y0: f32, w: f32, h: f32| (x0..x0 + w).contains(&x) && (y0..y0 + h).contains(&cy);
            match &put.el {
                // (the whole line leads there, not its small sign alone)
                El::Part(_, Some(hit)) if within(put.x, put.y, put.w, put.h) => return Some((*hit, true)),
                El::Row { trail: Trail::Pill(_, hit), .. } if within(put.x + put.w - 116.0, put.y, 116.0, put.h) => return Some((*hit, true)),
                El::Tree(rows) if within(put.x, put.y, put.w, put.h) => {
                    let n = ((cy - put.y - p::BRANCH_IN) / p::BRANCH_H).max(0.0) as usize;
                    return rows.get(n).and_then(|r| r.0).map(|h| (h, true));
                }
                // (a finger gets 52 where the key is 40)
                El::Bring(_) if put.hit.is_some() && within(put.x - 6.0, put.y - 6.0, put.w + 12.0, put.h + 12.0) => return put.hit.map(|h| (h, true)),
                // (typed into, only its cross can be pressed)
                El::Search(Some(_)) if within(put.x, put.y, put.w, put.h) => return put.hit.filter(|_| x > 296.0).map(|h| (h, true)),
                // (the last figure leads to the forks)
                El::Figures(..) if x <= 236.0 => {}
                _ => {
                    if put.hit.is_some() && within(put.x, put.y, put.w, put.h) {
                        return put.hit.map(|h| (h, !head || along));
                    }
                }
            }
        }
        None
    }
}

impl<H: Copy + PartialEq, O> Page<H, O> {
    /// Where on the screen the key is that `hit` presses, the page scrolled by `off`: its left, top, width and height. None for what
    /// is no key (a row, a phone): that does not grow, and a finger that moves on it takes the list along.
    pub fn key_of(&self, f: &Typography, hit: H, off: f32, back: H) -> Option<[f32; 4]> {
        let up = self.keys_up(off);
        let disc = |x: f32| Some([x, p::DISC_Y - up, 44.0, 44.0]);
        if self.full || self.back && hit == back {
            return disc(X).filter(|_| hit == back);
        }
        if self.right.is_some_and(|(_, h)| h == hit) {
            return disc(304.0);
        }
        if let Some(word) = self.word.as_ref().filter(|w| w.hit == hit) {
            let w = p::capsule_width(f, word.text);
            return Some([X + W - w, p::DISC_Y - up, w, 44.0]);
        }
        if self.foot.as_ref().is_some_and(|(_, h)| *h == Some(hit)) {
            return Some([X, FOOT_KEY, W, st::KEY_H]);
        }
        self.put.iter().rev().find_map(|q| {
            let y = q.y - if self.stays(q) { 0.0 } else { off };
            match &q.el {
                El::Row { trail: Trail::Pill(word, own), .. } if *own == hit && q.hit != Some(hit) => {
                    let w = p::pill_width(f, word);
                    Some([q.x + q.w - p::end_of(q.h) - w, y + p::end_of(q.h), w, 40.0])
                }
                El::Key { .. } | El::Arrival(..) | El::Star(_) | El::Disc(_) | El::Bring(_) if q.hit == Some(hit) => Some([q.x, y, q.w, q.h]),
                _ => None,
            }
        })
    }
}

/// A light that was in a row within so many seconds before this frame has to be drawn again, if only to take it away.
const LIT: f64 = 0.05;

/// How far a finger may go from a key before it is not on it any more.
pub const LEAVES: f32 = 24.0;
/// Whether a finger at (x, y) is still on the key at `at`.
pub fn on_key([kx, ky, w, h]: [f32; 4], x: f32, y: f32) -> bool {
    (kx - LEAVES..kx + w + LEAVES).contains(&x) && (ky - LEAVES..ky + h + LEAVES).contains(&y)
}

/// What a page is drawn with.
pub struct Pen<'a, H, O> {
    pub f: &'a Typography,
    pub pics: &'a HashMap<String, Picture>,
    /// Seconds since the page came up: its signs draw themselves from then on. `still`: nothing moves by itself.
    pub t: f64,
    pub still: bool,
    /// The same for the light in what goes on in a row (faceplate/glint.rs); 0: it stands, on a page that itself moves.
    pub lit: f64,
    /// How far a row is pressed, 0 to 1; how a key stands under a finger.
    pub tone: &'a dyn Fn(H) -> f32,
    pub pressed: &'a dyn Fn(H) -> Pressed,
    /// How full the star is that was given or taken back just now, and how large. None: it rests.
    pub star: Option<(f32, f32)>,
    /// What the empty field asks for.
    pub ask: &'static str,
    /// The face of a person, 44 across.
    pub face: &'a dyn Fn(&mut Canvas, &str, f32, f32),
    pub own: &'a dyn Fn(&mut Canvas, &O, [f32; 4], f32, Pressed),
    /// Whether one of those moves by itself.
    pub moves: &'a dyn Fn(&O) -> bool,
}

/// A word of the size of `text_style` in the middle of a tile, or a figure in the middle of the page.
const CENTRES: [&[f32]; 3] = [&[180.0], &[112.0, 248.0], &[65.33, 180.0, 294.67]];

impl<H: Copy + PartialEq, O> Pen<'_, H, O> {
    /// The page, scrolled by `off`; `places` are the names at its foot, and where the white tile is.
    pub fn page(&self, cv: &mut Canvas, page: &Page<H, O>, off: f32, back: H, places: (&[&str], f32)) {
        self.lay(cv, page, off, back, places, None);
    }
    /// The same while other phones come onto it, and those that do not stay go (sift.rs).
    pub fn sifted(&self, cv: &mut Canvas, page: &Page<H, O>, off: f32, back: H, sift: &Sift<H, O>) {
        self.lay(cv, page, off, back, (&[], 0.0), Some(sift).filter(|s| s.moving()));
    }
    /// Only what stands on `page`, `off` up, over what is there.
    pub fn over(&self, cv: &mut Canvas, page: &Page<H, O>, off: f32) {
        let up = -fp::px(off);
        cv.shifted(up, |cv| page.put.iter().for_each(|put| self.put(cv, put, put.y + up as f32 / SCALE)));
    }
    /// So much of what stands there (0 to 1), over what is there.
    fn thin(&self, cv: &mut Canvas, put: &Put<H, O>, x: f32, y: f32, there: f32) {
        match &put.el {
            _ if there >= 1.0 => fp::riding(cv, y, |cv| self.el(cv, &put.el, [x, y, put.w, put.h], put.hit)),
            El::Phone { pic, sign, first, second, .. } if sign.is_empty() || self.pics.contains_key(pic) => {
                pics::thin(cv, self.pics.get(pic), x, y, put.w, there);
                fp::riding(cv, y, |cv| self.under_thin(cv, [first, second], x, y, put.w, there));
            }
            _ => turn::thin(cv, Self::spreads(put, x, y), there, |cv| fp::riding(cv, y, |cv| self.el(cv, &put.el, [x, y, put.w, put.h], put.hit))),
        }
    }
    /// Where all of it is, on the glass. (A phone's frame is round it, and its names are wider than it is.)
    fn spreads(put: &Put<H, O>, x: f32, y: f32) -> Rect {
        let (beside, over) = if matches!(put.el, El::Phone { .. }) { (10.0, 6.0) } else { (4.0, 4.0) };
        st::rect(x - beside, y - over, put.w + 2.0 * beside, put.h.max(24.0) + over + 2.0)
    }
    fn lay(&self, cv: &mut Canvas, page: &Page<H, O>, off: f32, back: H, places: (&[&str], f32), sift: Option<&Sift<H, O>>) {
        let soft = page.edges(off).under(cv);
        st::page(cv);
        let up = -fp::px(off);
        let o = up as f32 / SCALE;
        let clip = cv.clip();
        super::meter::composed(clip, 1);
        // (what is not seen is not looked at either: its names would be measured)
        let seen = move |y: f32, h: f32| (y - 8.0) * SCALE < clip.y1 as f32 && (y + h.max(24.0) + 8.0) * SCALE > clip.y0 as f32;
        for (put, y, there) in sift.into_iter().flat_map(Sift::out).filter(|(put, y, _)| seen(*y, put.h)) {
            self.thin(cv, put, put.x, y, there);
        }
        if let Some(sift) = sift {
            // (each is somewhere else than its place on the page: those that go are under all of them, and over what comes is what stays)
            let mut all: Vec<_> = page.put.iter().map(|q| (q, sift.of(q))).filter(|(_, (_, there))| *there > 0.0).collect();
            all.sort_by(|a, b| a.1 .1.total_cmp(&b.1 .1));
            for (put, ([dx, dy], there)) in all {
                let (x, y) = (put.x + dx, put.y + o + dy);
                if seen(y, put.h) {
                    self.thin(cv, put, x, y, there);
                }
            }
        }
        cv.shifted(up, |cv| {
            for put in page.put.iter().filter(|q| sift.is_none() && !page.stays(q)) {
                let y = put.y + o;
                if seen(y, put.h) {
                    match &put.el {
                        El::Phone { pic, first, second, .. } if page.gone.as_ref() == Some(pic) => self.under(cv, [first, second], put.x, y, put.w),
                        _ => self.put(cv, put, y),
                    }
                }
            }
            if page.along {
                self.discs(cv, page, o, back);
            }
        });
        soft.lay(cv);
        // (what stands over a page has nothing round it, and is the same grey whatever passes there: the owner, 28 December, of the darker grey it had then)
        for put in page.put.iter().filter(|q| page.stays(q)) {
            self.put(cv, put, put.y);
        }
        if !page.along {
            self.discs(cv, page, 0.0, back);
        }
        if page.places {
            p::places(cv, self.f, page.view, places.0, places.1);
        }
        if let Some((key, hit)) = &page.foot {
            self.el(cv, key, [X, FOOT_KEY, W, st::KEY_H], *hit);
        }
    }

    /// The round keys in its corners, and the word there.
    fn discs(&self, cv: &mut Canvas, page: &Page<H, O>, o: f32, back: H) {
        if page.back {
            p::disc(cv, X, p::DISC_Y + o, if page.close { "x" } else { "left" }, (self.pressed)(back), false);
        }
        if let Some((icon, hit)) = page.right {
            p::disc(cv, 304.0, p::DISC_Y + o, icon, (self.pressed)(hit), false);
        }
        if let Some(word) = &page.word {
            let pressed = if word.off { Pressed::default() } else { (self.pressed)(word.hit) };
            p::capsule(cv, self.f, X + W, p::DISC_Y + o, word.text, word.dark, word.off, pressed);
        }
    }

    /// Where on the screen something moves by itself (its signs, Violet's ring): all that has to be drawn again while
    /// nobody touches the page. (The caret of a field is `select::Field`'s own: `lives`.)
    pub fn lively(&self, page: &Page<H, O>, off: f32) -> Vec<Rect> {
        let mut out = Vec::new();
        // (her ring in the key at the foot, which stays where it is)
        if let Some((El::Key { says, .. }, _)) = page.foot.as_ref().filter(|_| !self.still) {
            if says.ring {
                let (cx, cy, side) = p::ring_at(self.f, [X, FOOT_KEY, W], &says.word);
                out.push(st::rect(cx - side / 2.0, cy - side / 2.0, side, side));
            }
        }
        // (a sign draws itself, moves a little and then rests: from there on it needs no frame)
        let signs = !self.still && self.t < p::RESTS;
        for put in &page.put {
            let stays = page.stays(put);
            let seen = st::rect(0.0, 0.0, 360.0, 800.0);
            let (x, y, w, h) = (put.x, put.y - if stays { 0.0 } else { off }, put.w, put.h);
            let mut part = |x: f32, y: f32, side: f32| {
                // (a sign's torn line may reach over its box)
                let r = st::rect(x - 6.0, y - 6.0, side + 12.0, side + 12.0).intersect(seen).intersect(Rect::new(0, 0, crate::W as i32, crate::H as i32));
                if !r.is_empty() {
                    out.push(r);
                }
            };
            match &put.el {
                El::Row { face, trail, .. } => {
                    if !face && signs {
                        part(x + st::IN, y + (h - p::ROW_SIGN) / 2.0, p::ROW_SIGN);
                    }
                    if matches!(trail, Trail::Going) {
                        part(x + w - p::end_of(h) - 40.0, y + h / 2.0 - 12.0, 24.0);
                    }
                }
                El::Tile(..) if signs && h >= 100.0 => part(x + p::OVER, y + h - 72.0, 52.0),
                El::Phone { pic, sign, focus, .. } if signs && !sign.is_empty() && !self.pics.contains_key(pic) && !focus.soft() => part(x + w / 2.0 - 26.0, y + pics::tall(w) / 2.0 - 26.0, 52.0),
                El::Star(_) if signs => part(x + 23.0, y + 18.5, 26.0),
                El::Key { says, .. } if says.ring && !self.still => {
                    let (cx, cy, side) = p::ring_at(self.f, [x, y, w], &says.word);
                    part(cx - side / 2.0, cy - side / 2.0, side);
                }
                El::Made(made) if made.borrow().moves() != fp::made::Moves::Still => part(x - 2.0, y - 2.0, w + 4.0),
                El::Steps(_, at) => part(x + w - 46.0, y + 20.0 + 44.0 * *at as f32, 24.0),
                El::Own(what) if (self.moves)(what) => part(x + w / 2.0 - 12.0, y + h / 2.0 - 12.0, 24.0),
                _ => {}
            }
        }
        out
    }

    /// The two lines under a phone `w` wide.
    fn under(&self, cv: &mut Canvas, names: [&String; 2], x: f32, y: f32, w: f32) {
        self.under_thin(cv, names, x, y, w, 1.0);
    }
    fn under_thin(&self, cv: &mut Canvas, [first, second]: [&String; 2], x: f32, y: f32, w: f32, there: f32) {
        if !first.is_empty() {
            let top = y + named(w);
            let on = first.starts_with(CHECKED);
            for (n, (text, ink)) in first.trim_start_matches(CHECKED).split('\n').map(|l| (l, INK)).chain(second.split('\n').map(|l| (l, SOFT))).enumerate() {
                let Some(ink) = (if there < 1.0 { p::faint(ink, there) } else { Some(ink) }) else { continue };
                if on && n == 0 {
                    // (the sign and the name stand in the middle together)
                    let [side, before] = CHECK;
                    let left = x + (w - self.f.width(p::body(), text) - side - before) / 2.0;
                    p::icon_about(cv, "check", [left + side / 2.0, top + 10.0], side, 1.7, ink);
                    self.f.label(cv, p::body(), text, fp::snap(left + side + before), top, ink);
                    continue;
                }
                p::mid(cv, self.f, p::body(), &self.f.fit(p::body(), text, under(w)), x + w / 2.0, top + 20.0 * n as f32, ink);
            }
        }
    }

    /// Where on the screen something is drawn otherwise than in the frame before, or than at rest because of a finger: a key with
    /// what it may grow into, a row or a phone as large as it is.
    pub fn touched(&self, page: &Page<H, O>, off: f32, back: H) -> Vec<Rect> {
        let corners = [Some(back), page.right.map(|r| r.1), page.word.as_ref().map(|w| w.hit), page.foot.as_ref().and_then(|k| k.1)];
        let mut out: Vec<Rect> = corners.into_iter().flatten().filter(|h| !(self.pressed)(*h).rests()).filter_map(|h| page.key_of(self.f, h, off, back)).map(room).collect();
        if matches!(&page.foot, Some((El::Arrival(arrival, _), _)) if arrival.changed()) {
            out.push(room([X, FOOT_KEY, W, st::KEY_H]));
        }
        for put in &page.put {
            let stays = page.stays(put);
            let y = put.y - if stays { 0.0 } else { off };
            let pressed = put.hit.is_some_and(|h| !(self.pressed)(h).rests()) || matches!(&put.el, El::Row { trail: Trail::Pill(_, own), .. } | El::Arrival(_, own) if !(self.pressed)(*own).rests());
            let toned = match &put.el {
                El::Tree(rows) => rows.iter().filter_map(|r| r.0).any(|h| (self.tone)(h) > 0.0),
                El::Part(_, Some(all)) => (self.tone)(*all) > 0.0,
                _ => put.hit.is_some_and(|h| (self.tone)(h) > 0.0),
            };
            let moves = match &put.el {
                El::Arrival(arrival, _) => arrival.changed(),
                El::Star(_) => self.star.is_some(),
                El::Phone { pic, focus, .. } => focus.moves || self.pics.get(pic).is_some_and(|p| p.there() < 1.0),
                _ => false,
            };
            if (pressed || toned || moves) && y < 800.0 && y + put.h > 0.0 {
                out.push(room([put.x, y, put.w, put.h]));
            } else if matches!(&put.el, El::Row { trail: Trail::Share(_), .. }) && self.lit > 0.0 && glint::moves(self.lit - LIT, self.lit) && y < 800.0 && y + put.h > 0.0 {
                // (of a row in which something comes only that: a light runs through it)
                let w = p::pill_width(self.f, "100%");
                out.push(st::rect(put.x + put.w - p::end_of(put.h) - w, y + p::end_of(put.h), w, 40.0));
            }
        }
        out
    }

    fn put(&self, cv: &mut Canvas, put: &Put<H, O>, y: f32) {
        // (what makes room for something else stands on half a point in every other picture: what is written on it keeps its place there)
        fp::riding(cv, y, |cv| self.el(cv, &put.el, [put.x, y, put.w, put.h], put.hit));
    }

    fn el(&self, cv: &mut Canvas, el: &El<H, O>, [x, y, w, h]: [f32; 4], hit: Option<H>) {
        let (f, t) = (self.f, self.t);
        let (down, pressed) = (hit.map_or(0.0, self.tone), hit.map_or(Pressed::default(), self.pressed));
        match el {
            El::Title(s) => p::mid(cv, f, p::title(), &f.fit(p::title(), s, 220.0), 180.0, y, INK),
            El::Centre(s, ink) => p::mid(cv, f, p::body(), &f.fit(p::body(), s, w), 180.0, y, *ink),
            El::Search(typed) => {
                cv.round_rect(st::rect(x, y, w, h), h / 2.0 * SCALE, st::pressed_fill(st::TILE, 0xFFE4E4E4, if typed.is_none() { down } else { 0.0 }));
                // (the glass and the cross each in the middle of its round end, as in the App Store's row: apps/open/store/src/head.rs)
                p::icon(cv, "search", x + h / 2.0 - 10.0, y + h / 2.0 - 10.0, 20.0, 1.6, SOFT_TILE);
                // (what could be written there, and what is: at one place, whether the field is open or not)
                let (left, top, room) = (x + h / 2.0 + 18.0, y + h / 2.0 - 10.0, w - h - 56.0);
                let Some(typed) = typed else {
                    return select::hint(cv, f, p::body(), "Search", left, top, room, SOFT_TILE);
                };
                p::icon(cv, "x", x + w - h / 2.0 - 10.0, y + h / 2.0 - 10.0, 20.0, 1.6, INK);
                if typed.is_empty() {
                    select::hint(cv, f, p::body(), self.ask, left, top, room, SOFT_TILE);
                }
                select::words(cv, f, p::body(), typed, left, top, room, INK);
            }
            El::Part(name, all) => {
                f.label(cv, p::title(), name, x + st::IN, y + 11.0, INK);
                if let Some(hit) = all {
                    p::icon(cv, "right", x + w - ARROW, y + 13.0, 18.0, 1.7, crate::mix(INK, st::GROUND, (self.tone)(*hit) * 0.5));
                }
            }
            El::Sub(name) => f.label(cv, p::body(), name, x + st::IN, y, SOFT),
            El::Row { sign, face, first, second, trail } => {
                st::tile(cv, x, y, w, h, st::pressed_fill(st::TILE, st::PRESSED, down));
                let left = if *face {
                    (self.face)(cv, first.trim_start_matches('@'), x + (h - p::FACE) / 2.0, y + (h - p::FACE) / 2.0);
                    x + p::BY_FACE
                } else {
                    p::sign(cv, sign, x + st::IN, y + (h - p::ROW_SIGN) / 2.0, p::ROW_SIGN, t, self.still, p::MARK);
                    x + p::BY_SIGN
                };
                let right = x + w - p::end_of(h);
                let room = match trail {
                    Trail::None => x + w - st::IN,
                    Trail::Pill(word, own) => {
                        // (one that does what its row does gets darker with it, and does not grow by itself)
                        let pressed = if Some(*own) == hit { Pressed { tone: down, ..Pressed::default() } } else { (self.pressed)(*own) };
                        right - p::pill(cv, f, right, y + p::end_of(h), word, pressed) - 12.0
                    }
                    Trail::Check => {
                        p::icon(cv, "check", right - 38.0, y + h / 2.0 - 10.0, 20.0, 1.7, INK);
                        right - 48.0
                    }
                    Trail::Arrow => {
                        p::icon(cv, "right", x + w - ARROW, y + h / 2.0 - 9.0, 18.0, 1.6, INK);
                        x + w - ARROW - 8.0
                    }
                    Trail::Going => {
                        p::going(cv, right - 40.0, y + h / 2.0 - 12.0, t);
                        right - 50.0
                    }
                    Trail::Share(share) => right - p::pill_share(cv, f, right, y + p::end_of(h), *share, self.lit) - 12.0,
                };
                p::words(cv, f, first, left, y + h / 2.0 - 20.0, room - left, INK);
                p::words(cv, f, second, left, y + h / 2.0, room - left, SOFT_TILE);
            }
            El::Tile(name, sign) => {
                st::tile(cv, x, y, w, h, st::pressed_fill(st::TILE, st::PRESSED, down));
                if h < 100.0 {
                    p::sign(cv, sign, x + (w - 32.0) / 2.0, y + (h - 58.0) / 2.0, 32.0, t, true, p::MARK);
                    p::mid(cv, f, p::body(), name, x + w / 2.0, y + (h + 18.0) / 2.0, INK);
                } else {
                    f.label(cv, p::body(), name, x + st::IN, y + p::OVER, INK);
                    p::sign(cv, sign, x + p::OVER, y + h - 72.0, 52.0, t, self.still, p::MARK);
                }
            }
            El::Phone { pic, sign, first, second, focus } => {
                let there = self.pics.get(pic);
                pics::soft(cv, there, x, y, w, focus.blur);
                let high = pics::tall(w);
                if there.is_none() && !sign.is_empty() {
                    let (x, y) = (x + w / 2.0 - 26.0, y + high / 2.0 - 26.0);
                    if focus.soft() { p::sign_out_of_focus(cv, sign, x, y, 52.0, focus.blur, if self.still { f64::MAX } else { t }, p::MARK) } else { p::sign(cv, sign, x, y, 52.0, t, self.still, p::MARK) }
                }
                if down > 0.0 {
                    let e = pics::body(w);
                    p::pale(cv, st::rect(x - e, y - e, w + 2.0 * e, high + 2.0 * e), st::GLASS * w / 360.0 + e, down * 0.28);
                }
                self.under(cv, [first, second], x, y, w);
            }
            El::Dots(n, at) => {
                for i in 0..*n {
                    let on = 1.0 - (i as f32 - at).abs().min(1.0);
                    let cx = 180.0 + 12.0 * (i as f32 - (*n as f32 - 1.0) / 2.0);
                    cv.circle(cx * SCALE, (y + h / 2.0) * SCALE, 2.5 * SCALE, crate::mix(0xFFD2D2D2, INK, on));
                }
            }
            El::Figures(all) => {
                for ((figure, word), cx) in all.iter().zip(CENTRES[all.len().clamp(1, 3) - 1]) {
                    p::mid(cv, f, p::figure(), figure, *cx, y, INK);
                    p::mid(cv, f, p::body(), word, *cx, y + 30.0, SOFT);
                }
            }
            El::Figure(figure, word) => {
                // (one that leads somewhere gets paler under a finger, as words do)
                let ink = |c: Color| crate::mix(c, st::GROUND, down * 0.5);
                p::mid(cv, f, p::figure(), figure, x + w / 2.0, y, ink(INK));
                p::mid(cv, f, p::body(), word, x + w / 2.0, y + 30.0, ink(SOFT));
            }
            El::Star(given) => {
                p::key_ground(cv, [x, y, w], st::FOOT_CORNER, p::Look::LIGHT, pressed);
                let (full, size) = self.star.unwrap_or((if *given { 1.0 } else { 0.0 }, 1.0));
                p::star(cv, x + w / 2.0, y + h / 2.0, STAR, full, size * pressed.scale(w, h), t, self.still);
            }
            El::Key { says, look } => p::key(cv, f, [x, y, w], st::FOOT_CORNER, says, *look, pressed, t),
            El::Arrival(arrival, own) => arrival.draw(cv, f, [x, y, w], (self.pressed)(*own), t),
            El::Text(lines, middle) => {
                for (n, line) in lines.iter().enumerate() {
                    let top = y + 20.0 * n as f32;
                    if *middle { p::mid(cv, f, p::body(), line, 180.0, top, SOFT) } else { f.label(cv, p::body(), line, IN, top, INK) }
                }
            }
            El::Tree(rows) => {
                let rows: Vec<p::Branch> = rows.iter().map(|(hit, name, by, count, deep)| p::Branch { name, by, count: count.clone(), deep: *deep, tone: hit.map_or(0.0, self.tone) }).collect();
                p::tree(cv, f, y, &rows);
            }
            El::Line { name, value, leads } => {
                st::tile(cv, x, y, w, h, st::pressed_fill(st::TILE, st::PRESSED, down));
                let (left, top) = (x + st::IN, y + h / 2.0 - 10.0);
                f.label(cv, p::body(), name, left, top, INK);
                if *leads {
                    p::icon(cv, "right", x + w - ARROW, y + h / 2.0 - 9.0, 18.0, 1.6, INK);
                }
                // (what one sees of the arrow begins a third of its box in)
                let right = x + w - if *leads { ARROW } else { st::IN };
                let room = right - left - f.width(p::body(), name) - 16.0;
                f.label_end(cv, p::body(), &f.fit(p::body(), value, room), right, top, SOFT_TILE);
            }
            El::Version(row) => row.draw(cv, f, [x, y, w, h], down),
            El::Bring(key) => key.draw(cv, f, [x, y, w, h], pressed),
            El::Made(made) => made.borrow().draw(cv, x + w / 2.0, y + h / 2.0, w, p::MARK),
            El::Steps(names, at) => {
                st::tile(cv, x, y, w, h, st::TILE);
                for (n, name) in names.iter().enumerate() {
                    let top = y + 22.0 + 44.0 * n as f32;
                    f.label(cv, p::body(), name, x + st::IN, top, if n > *at { FAINT } else { INK });
                    if n < *at {
                        p::icon(cv, "check", x + w - 44.0, top, 20.0, 1.6, INK);
                    } else if n == *at {
                        p::going(cv, x + w - 46.0, top - 2.0, t);
                    }
                }
            }
            El::Box(label, lines, on) => {
                st::tile(cv, x, y, w, h, if *on { st::FIELD } else { st::pressed_fill(st::TILE, st::PRESSED, down) });
                field(cv, f, [x, y, w], label, lines, *on);
            }
            El::Disc(name) => p::disc(cv, x, y, name, pressed, false),
            El::Big(figure, unit) => {
                let big = p::thin(64.0, 64.0);
                let (a, b) = (f.width(big, figure), f.width(big, unit));
                let left = ((360.0 - a - b) / 2.0).round();
                f.label(cv, big, figure, left, y, INK);
                f.label(cv, big, unit, left + a, y, FAINT);
            }
            El::Own(what) => (self.own)(cv, what, [x, y, w, h], down, pressed),
        }
    }
}

/// What stands in a field: its label, soft, over what was written. `on`: one writes in it (its `select::Field` draws the caret).
pub fn field(cv: &mut Canvas, f: &Typography, [x, y, w]: [f32; 3], label: &str, lines: &[String], on: bool) {
    f.label(cv, p::body(), label, x + st::IN, y + p::OVER, SOFT_TILE);
    if on {
        return select::lines(cv, f, p::body(), lines, x + st::IN, y + p::OVER + 20.0, w - 2.0 * st::IN, INK);
    }
    for (n, line) in lines.iter().enumerate() {
        f.label(cv, p::body(), line, x + st::IN, y + p::OVER + 20.0 * (n + 1) as f32, INK);
    }
}
/// How high such a field is.
pub fn field_height(lines: usize) -> f32 {
    2.0 * p::OVER + 20.0 * (1 + lines.max(1)) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    type P = Page<u8, ()>;

    #[test]
    fn a_page_is_touched_where_it_is_drawn() {
        let mut page = P::new(800.0, true);
        page.head("Snow", "It snows");
        page.phone("", "", Some(1));
        let from = page.put.len();
        page.key(20.0, "Install", "get", true, Some(2));
        page.star(from, false, 3);
        let y = page.height - 30.0;
        assert_eq!([20.0, 200.0].map(|x| page.hit(x, y, 0.0, 0)), [Some((3, true)), Some((2, true))], "the star beside Install");
        let at = |hit: u8| page.put.iter().find(|q| q.hit == Some(hit)).map(|q| [q.x, q.x + q.w]).unwrap();
        assert_eq!((at(3), at(2)), ([8.0, 80.0], [84.0, 352.0]), "4 between them, as between all that stands beside or under each other");
        assert_eq!(page.hit(34.0, 58.0, 0.0, 0), Some((0, false)));
        assert_eq!(page.hit(34.0, 58.0, 300.0, 0), Some((0, false)), "it stays");
        page.along = true;
        assert_eq!((page.hit(34.0, 58.0, 0.0, 0), page.hit(34.0, 58.0, 300.0, 0)), (Some((0, true)), None), "or goes with the page");
        page.foot = Some((El::Star(false), Some(4)));
        assert_eq!(page.hit(200.0, 760.0, 0.0, 0), Some((4, false)));
    }

    #[test]
    fn a_page_runs_free_to_the_glass_and_what_floats_over_it_is_asked_first() {
        let mut page = P { fixed: HEAD, ..P::new(800.0, true) };
        page.head("Looks", "");
        page.at(304.0, p::DISC_Y, 44.0, 44.0, El::Disc("plus"), Some(9));
        for n in 0..12 {
            page.row(p::GAP, El::Row { sign: "moon".into(), face: false, first: "Night".into(), second: "Black".into(), trail: Trail::None }, Some(n + 1));
        }
        assert_eq!(page.hit(200.0, 150.0, 0.0, 0), Some((1, true)));
        assert_eq!(page.hit(200.0, 150.0, 76.0, 0), Some((2, true)));
        assert_eq!((page.hit(200.0, 60.0, 76.0, 0), page.hit(320.0, 60.0, 76.0, 0)), (Some((1, true)), Some((9, false))), "a row up there is touched, but for the key over it");
        let f = Typography::load();
        let none = HashMap::new();
        let pen = Pen { f: &f, pics: &none, t: 1.0, still: false, lit: 0.0, tone: &|_| 0.0, pressed: &|_| Pressed::default(), star: None, ask: "", face: &|_, _, _, _| {}, own: &|_, _: &(), _, _, _| {}, moves: &|_| false };
        let parts = pen.lively(&page, 76.0);
        assert!(parts.len() > 7 && parts.iter().any(|r| r.y0 < (HEAD * SCALE) as i32), "a sign moves on up there: {parts:?}");
        // drawn again in those parts only, the page is the same as drawn whole
        let mut whole = Canvas::new(crate::W, crate::H);
        pen.page(&mut whole, &page, 76.0, 0, (&["A", "B"], 0.0));
        let mut again = Canvas::new(crate::W, crate::H);
        again.px.copy_from_slice(&whole.px);
        for r in parts {
            again.set_clip(r);
            pen.page(&mut again, &page, 76.0, 0, (&["A", "B"], 0.0));
        }
        assert!(whole.px[..] == again.px[..]);
        // the page's name has gone with it, the row there is seen through the veil, right up to the key, which stands clear over it, in the grey it always has
        let grey = |x: f32, y: f32| whole.px[(y * SCALE) as usize * crate::W + (x * SCALE) as usize] & 255;
        let (key, tile) = (p::DISC_Y + 22.0, st::TILE & 255);
        assert_eq!([200.0, 294.0, 302.0].map(|x| grey(x, 60.0)), [grey(250.0, 60.0); 3], "nothing white round it");
        assert!(grey(200.0, 60.0) > grey(200.0, 88.0) && grey(200.0, 88.0) > tile && grey(200.0, 60.0) < 255 && grey(200.0, 130.0) == tile, "{:?}", [60.0, 88.0, 130.0].map(|y| grey(200.0, y)));
        assert!([310.0, 344.0].iter().all(|x| grey(*x, key) == tile), "{:x}", grey(310.0, key));
    }

    /// (The owner, 28 December: "it comes down but not the way I wanted and also I dont really like that either we make it smoothly or we don't have it come down at all".) A head that goes along is a part of the page: wherever
    /// that is it stands `off` over its place, is touched only there, and gets out of sight as softly as the rest under the line of the time; nothing of it is over what scrolls. Its keys keep their one grey until then.
    #[test]
    fn a_head_that_goes_along_is_never_over_what_scrolls() {
        // (other tests change the look meanwhile: another weight of the letters is another picture)
        let _worn = fp::look::hold_worn();
        let mut page = P { along: true, ..P::new(800.0, true) };
        page.at(304.0, p::DISC_Y, 44.0, 44.0, El::Disc("plus"), Some(9));
        page.at(X, p::NAME_Y, W, 22.0, El::Title("OS Store".into()), None);
        page.at(TX, 96.0, TW, 52.0, El::Search(None), Some(7));
        page.height = 168.0;
        for n in 0..14 {
            page.at(TX, page.height, TW, 90.0, El::Own(()), Some(n + 20));
            page.height += 94.0;
        }
        let keys = |off: f32| [(20.0, 66.0), (320.0, 66.0), (180.0, 122.0)].map(|(x, y)| page.hit(x, y, off, 0));
        assert_eq!(keys(0.0), [0, 9, 7].map(|h| Some((h, true))), "one can push the page from there");
        assert!([152.0, 400.0, 900.0].iter().all(|off| keys(*off).iter().all(|h| h.is_some_and(|h| h.0 >= 20))), "away it is in nobody's way");
        let f = Typography::load();
        assert_eq!((page.key_of(&f, 9, 50.0, 0), page.key_of(&f, 0, 50.0, 0)), (Some([304.0, -6.0, 44.0, 44.0]), Some([X, -6.0, 44.0, 44.0])));
        let none = HashMap::new();
        for (dark, under) in [(false, 0xFF20_40C0), (true, 0xFFF0_D060)] {
            let own = |cv: &mut Canvas, _: &(), [x, y, w, h]: [f32; 4], _: f32, _: Pressed| cv.fill(st::rect(x, y, w, h), under);
            let pen = Pen { f: &f, pics: &none, t: 1.0, still: true, lit: 0.0, tone: &|_| 0.0, pressed: &|_| Pressed::default(), star: None, ask: "", face: &|_, _, _, _| {}, own: &own, moves: &|_| false };
            let shot = |off: f32| {
                let mut cv = Canvas::new(crate::W, crate::H);
                cv.in_the_dark(dark);
                pen.page(&mut cv, &page, off, 0, (&[], 0.0));
                cv
            };
            let first = shot(0.0);
            // every picture of a slow scroll, down and up again: under the edge all of the glass is the first picture that much higher
            let low = fp::px(edges::TIME_LOW) as usize;
            for off in (1..=100).chain((1..100).rev()).map(|n| n as f32 * 0.5) {
                let (now, up) = (shot(off), fp::px(off) as usize);
                let rows = low.max(40)..crate::H - up;
                let on = Rect::new(0, rows.start as i32, crate::W as i32, rows.end as i32);
                assert_eq!(crate::still::differs(&now, on, &first, (0, up as i32)), None, "{off}: one piece");
            }
        }
    }

    /// Violet's ring in the key at the foot moves on, wherever the page under it is; for somebody who wants nothing to move it stands.
    #[test]
    fn the_ring_in_the_key_at_the_foot_lives() {
        let (f, none) = (Typography::load(), HashMap::new());
        let mut page = P::new(800.0, true);
        (page.height, page.foot) = (2000.0, Some((El::Key { says: Says::violet("Make a new app"), look: p::Look::DARK }, Some(4))));
        let lively = |still: bool, off: f32| Pen { f: &f, pics: &none, t: 9.0, still, lit: 0.0, tone: &|_| 0.0, pressed: &|_| Pressed::default(), star: None, ask: "", face: &|_, _, _, _| {}, own: &|_, _: &(), _, _, _| {}, moves: &|_| false }.lively(&page, off);
        let at = lively(false, 0.0);
        assert!(at.len() == 1 && at[0].y0 as f32 > FOOT_KEY * SCALE && (at[0].y1 as f32) < (FOOT_KEY + st::KEY_H) * SCALE, "{at:?}");
        assert_eq!((lively(false, 700.0), lively(true, 0.0).len()), (at, 0));
    }

    #[test]
    fn lines_under_phones_never_touch_each_other() {
        assert_eq!([THREE, TWO].map(under), [104.0, 162.0], "as wide as their phones, 12 apart");
    }

    #[test]
    fn phones_stand_as_far_from_the_glass_as_from_each_other() {
        let card = |hit| Card { pic: String::new(), sign: String::new(), first: "A".into(), second: "B".into(), hit: Some(hit) };
        let mut page = P::new(800.0, false);
        page.phones((0..3).map(card).collect(), false);
        let at = |page: &P| page.put.iter().map(|q| (q.x, q.y.round())).collect::<Vec<_>>();
        assert_eq!(at(&page), [(16.0, 4.0), (190.0, 4.0), (16.0, 438.0)], "a frame of 4 round each: 12, 162, 12, 162, 12; the next row 32 under the names");
        assert_eq!((page.put[0].h, page.height), (342.0 + 4.0 + 12.0 + 40.0, 438.0 + 398.0 + 4.0), "its name 12 under it");
        let mut page = P::new(800.0, false);
        page.phones((0..3).map(card).collect(), true);
        assert_eq!(at(&page), [(15.0, 3.0), (131.0, 3.0), (247.0, 3.0)]);
    }
}
