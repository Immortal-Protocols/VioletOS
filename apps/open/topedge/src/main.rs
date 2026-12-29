//! The phone's top edge: the black of the glass runs down when something is to be said, holds the camera like a drop when
//! nothing is, and can be pulled down with a finger (companion/mac/taste/os-store, version 8, 140 to 158).
//!
//! An application of the image that is never in front and on no list. runtime/open/topedge.rs starts it behind Home, lays
//! what it draws over the app in front, and gives it the fingers that are its own.
//!
//! edge.rs is what it says and does, liquid.rs and cloth.rs its shape, draw.rs what stands in it, phone.rs what it asks the phone.
mod arrange;
mod beside;
mod carried;
mod card;
mod cloth;
mod controls;
mod draw;
mod edge;
mod find;
mod gallery;
mod glass;
mod her;
mod isle;
mod liquid;
mod lit;
mod panel;
mod phone;
mod power;
mod see;
mod signs;
mod thumb;
#[cfg(test)]
mod tests;
// (what the runtime does with its frames, as the phone has it: whole.rs)
#[cfg(test)]
extern crate alloc;
#[cfg(test)]
#[allow(dead_code)]
#[path = "../../../../runtime/open/fog.rs"]
mod fog;
#[cfg(test)]
#[allow(dead_code, unused_imports, unexpected_cfgs)]
#[path = "../../../../runtime/open/motion_draw.rs"]
mod motion_draw;
#[cfg(test)]
#[allow(dead_code)]
#[path = "../../../../runtime/open/toplayer.rs"]
mod toplayer;
#[cfg(test)]
#[allow(dead_code)]
#[path = "../../../../services/audio/keys.rs"]
mod keys;
#[cfg(test)]
mod whole;

use draw::{Layer, TONES};
use edge::Edge;
use glass::PLACE;
use liquid::Rows;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};
use violet::{
    device::{self, TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP},
    faceplate::{self as fp, Typography, SCALE},
    Canvas, Color, Event, Rect,
};

enum In {
    Event(Event),
    Facts(phone::Facts),
}

/// The pictures it is put together from, kept from one thing to the next.
struct Pictures {
    /// Whose card each holds (when it came), and what of it is old.
    cards: Vec<(f64, bool, Canvas)>,
    /// How often one of them was drawn; and the last of that for each.
    drawn: u32,
    drawn_of: Vec<u32>,
    /// The last two, and what stands in the island, smaller: for the way (carried.rs).
    small: [carried::Smaller; 2],
    /// The one that came where another stood, and what of it was the same.
    turned: (f64, Vec<Rect>),
    isle_small: Option<carried::Smaller>,
    panel: Canvas,
    /// So many rows of it hold anything: what is gone from it must not stay in the black under the keys, where her ring is.
    panel_rows: i32,
    /// What stood in it when all of it was drawn last (`built_of`), and how often that was.
    built: [String; 2],
    wholes: usize,
    /// Of what `panel` is the picture while nobody has pulled it down (`made_of`): the first frame of a pull then finds it drawn.
    ready: Option<String>,
    /// That is being drawn, a piece at a time (`ahead`): of what, and down to which row.
    begun: Option<(String, i32)>,
    soft: [Canvas; 2],
    /// What each of the two shows: whose card, how far out of focus.
    soft_of: [(f64, usize); 2],
    half: draw::Half,
    /// `panel` out of focus, a little, more and as far as it ever is; how many of the three are made of it as it is drawn now, and how many rows of the next one.
    calm: Vec<Canvas>,
    calms: usize,
    calm_rows: usize,
    /// How far out of focus it is in this picture (device pixels; 0: it is clear).
    blur: f32,
    /// What stood in it then (`made_of`).
    calm_of: String,
    rows: Rows,
    /// Her ring in the belly, and where it lies (its middle and half its side, in device pixels).
    ring: Canvas,
    /// Where her ring is: its middle on whole pixels, how far it reaches, and how far it is from there to the next pixels (of 16).
    ring_at: Option<[i32; 5]>,
    ring_seen: u32,
    /// The rows and the shape of the last frame.
    low: i32,
    /// Down to which row all of what is pulled down was black, but for what stands in it.
    high: i32,
    shape: Option<[i32; 19]>,
    /// What they were drawn for: a dark page under them, or a light one.
    night: bool,
    keep: i32,
    /// How far out of focus the page behind is; and it was as far as that in the picture before the last one already.
    fog: Option<see::Fog>,
    fogged: bool,
    /// How much lighter it is (`lighter`).
    lighter: i32,
    /// So many frames on end said that it is.
    hazed: u32,
    /// Down to which row something stood at the top in the last three pictures, and from which on at the foot.
    spans: [[i32; 2]; 3],
    looks: Vec<Look>,
    /// The edge of what is pulled down, for what stands in it.
    rim: Option<draw::Rim>,
    /// The search on its way to Home's: made as the first one goes there.
    field: Option<find::Field>,
    /// What stands in the black that switches the phone off.
    power: Option<power::Page>,
    /// What can be put into the control center, on its page.
    shelf: Option<gallery::Shelf>,
    grip: [i32; 4],
    band: i32,
    aside: Aside,
    all: bool,
    /// From which row on something stands at the foot, and where a finger is that's.
    foot: (i32, [i32; 4]),
    revealed: Option<f32>,
    /// What stands in her body at the thumb, once it was called.
    thumb: Option<thumb::Within>,
    /// Her sign beside a word, and where it lies (its middle, in device pixels, and how far from that, a part of one); and what stands in the island when it is opened, and of what that was made.
    sign: Canvas,
    /// How far a finger has it; and how large it is as long as it goes with the black.
    pressed: f32,
    sign_size: f32,
    sign_at: Option<[i32; 4]>,
    isle: Canvas,
    isle_of: String,
    /// The same on its way with the black, and where that has it; and the how manyeth picture it is.
    isle_on: Canvas,
    isle_by: Option<carried::Carried>,
    isle_drawn: u32,
    /// What stands in the volume at the side, and what that took of the glass in the last frame.
    loud: (Canvas, Rect),
    /// What the mark of a touch took in the last frame, and how far down anything reaches.
    seen: Rect,
    reach: i32,
    now: f64,
}

/// What Display is to do with the time and the charge, with the signal and with Wi-Fi (runtime/open/toplayer.rs `BAND_FADES`): each steps aside, softly, before the black is there, or stays all of it. So nothing that stands beside
/// a word at rest is only half there.
#[derive(Default)]
struct Aside([bool; 3]);
/// From where on each of the three stands, from the middle of the glass (system/compositor/status_band.rs `signs`): the time, which ends at 58 at the latest (the charge begins further out, at 129), the signal, Wi-Fi. (While it charges the charge is
/// a little shorter and the last two stand 2 further out: the black is no nearer to them then.)
const STANDS: [f32; 3] = [122.0, 79.5, 102.0];
/// The black comes no nearer to one that stays than this. And over so much of its way one that goes gets paler, down to that far from it.
const CLEAR: f32 = 6.5;
const PALER: (f32, f32) = (22.0, 4.0);
impl Aside {
    /// `reaches`: how far from the middle the black goes now, and will; `tip`: how far down what is pulled goes, and `deep` how far it is down at a place, to both sides of the middle.
    fn band(&mut self, (reaches, will): (f32, f32), tip: f32, deep: impl Fn(f32) -> f32) -> i32 {
        use cloth::belly::smooth;
        let part = |a: f32, b: f32, v: f32| (15.0 * smooth(a, b, v)).round() as i32;
        let mut gone = [0; 3];
        for ((away, at), gone) in self.0.iter_mut().zip(STANDS).zip(&mut gone) {
            *away = will > at - CLEAR || *away && reaches > at - PALER.0;
            // (where the black goes back to beside it, all of it is there again: beside "Speaking", after "Connecting", the time stood a little paler for as long as that)
            let from = if will > at - CLEAR { at - PALER.0 } else { (at - PALER.0).max(will) };
            *gone = if *away { part(from, at - PALER.1, reaches) } else { 0 }.max(part(0.0, 15.0, deep(at)));
        }
        // (where a finger is the edge's own: beside something small, or over all of the band)
        let kind = if self.0[0] || tip > 26.0 { 2 } else if self.0[2] { 4 } else { 1 };
        kind | 8 | gone[0] << 4 | gone[1] << 8 | gone[2] << 12
    }
}

/// (the deepest card, a question, and what it may hang over: `draw::card`)
const CARD_ROWS: usize = (card::DEEPEST * 2.0) as usize;
/// (what stands in all that can be pulled down, with every tile there is)
const CALM_ROWS: usize = 1240;
/// So long (s) after the last thing came what a pull brings is drawn, so many rows at a time: a fifth of a frame's time on the Moto G Play.
const AFTER: f64 = 0.25;
const PIECE: i32 = 200;
/// How far out of focus the three pictures of it are that it comes through, all of it at once, by how far it is pulled and by nothing else (591 of the canvas, and its measure: 9 points of a soft light, which are 11 of these; device pixels). (Two next to each other are laid as one: farther apart one would see
/// both.)
const CALM: [f32; 3] = [5.0, 12.0, 22.0];
/// How much lighter the page behind is (of 256) while something black is out there over it, `much` of all its way (0 to 1): one share for every page and everything of the edge's (runtime/open/toplayer.rs `lighten`). A black page is #060606
/// then: one hardly sees that it is, and nothing runs along the edge. (It was a tenth, #191919, for a day: "just leaving it black over black is better, without any edge ... it gets a weird grey colour and too much contrast. Maybe slightly
/// off from the black, just very slightly", the owner, 28 December.) It goes in steps of two: each is the whole glass composed again.
const LIGHTER: f32 = fp::shade::LIGHTER;
const AT_ONCE: i32 = 2;
/// The page's light may wait for the next picture as long as it is no more behind than this (of 256).
const SOON: i32 = 12;
fn lighter(much: f32) -> i32 {
    (2 * (0.5 * LIGHTER * much.clamp(0.0, 1.0)).round() as i32).min(LIGHTER as i32)
}

/// After so many frames that say so a page is read and its soft pictures are made (runtime/open/fog.rs: four parts of it, then four pictures; a test here asks it), and in so many it comes to be as far out of focus as
/// is wanted.
const READ: u32 = 8;
const COMES: f32 = 9.0;

/// How a picture is seen: whose it is (since when it stands there), how much of it, how far out of focus (how much of the soft picture of it is laid, of 256; what is pulled down has its own way with that); how many rows of it are
/// its own; and where the black has it, as long as that is on its way.
#[derive(Clone, Copy, PartialEq)]
struct Look {
    since: f64,
    much: u32,
    soft: u32,
    rows: i32,
    by: Option<carried::Carried>,
}
/// What stands in a card comes from so far out of focus (device pixels), and goes there. The nearest soft picture there is of it is this far: from there on it lies between that and the clear one.
const CARD_SOFT: f32 = 18.0;
/// A word a finger is on has so much less light.
const PRESSED: f32 = 0.42;
const NEARLY: f32 = 2.0;

/// What stands there, which of those are on, and whether they are being arranged. (What one has not put there is no other picture.)
fn keys_of(e: &Edge) -> String {
    let on = panel::switched(e);
    format!("{} {} {:?}", e.arrange.is(), e.arrange.layout.write(), e.arrange.layout.all().iter().map(|(what, _)| on[*what]).collect::<Vec<_>>())
}
/// How far down anything stands in it: while it is arranged, "Add a control" too.
fn reaches(e: &Edge) -> f32 {
    if e.arrange.is() { e.arrange.low } else { e.full() }
}
/// All that the picture of what is pulled down is made of, in words.
fn made_of(e: &Edge) -> String {
    let tiles: Vec<_> = e.lying().map(|(t, y, there)| (&t.key, &t.stands, &t.at, t.grown.is(), y, there, t.comes.value)).collect();
    // (and whether one of the two still swings: then it is another picture a moment later)
    format!("{} {tiles:?} {} {:.3} {:.3} {} {}", keys_of(e), e.stirs, e.bright.shown(), e.volume.shown(), e.bright.moving(), e.volume.moving() || e.silences())
}

/// The same, but for what changes by itself or under a finger: of that `panel::moving` says where it is, and no more is drawn. What is switched, and what lies there.
fn built_of(e: &Edge) -> [String; 2] {
    let tiles: Vec<_> = e.tiles.iter().map(|t| (&t.key, &t.stands, &t.at)).collect();
    [keys_of(e), format!("{tiles:?}")]
}

impl Pictures {
    fn new() -> Self {
        let small = || Canvas::new(720, CARD_ROWS);
        Pictures {
            cards: Vec::new(),
            panel: Canvas::new(720, 1600),
            panel_rows: 0,
            built: Default::default(),
            wholes: 0,
            ready: None,
            begun: None,
            soft: [small(), small()],
            soft_of: [(f64::MIN, 0); 2],
            half: draw::Half::new(CALM_ROWS),
            calm: Vec::new(),
            calms: 0,
            calm_rows: 0,
            blur: 0.0,
            calm_of: String::new(),
            rows: Rows::default(),
            ring: Canvas::new((panel::RING_ROOM * SCALE) as usize, (panel::RING_ROOM * SCALE) as usize),
            ring_at: None,
            ring_seen: 0,
            low: 0,
            high: 0,
            shape: None,
            night: false,
            keep: 256,
            fog: None,
            fogged: false,
            lighter: 0,
            hazed: 0,
            spans: [[1600; 2]; 3],
            looks: Vec::new(),
            rim: None,
            field: None,
            power: None,
            shelf: None,
            grip: [0; 4],
            // (so that the first frame is one, even at rest: the runtime then knows that the edge is there)
            band: -1,
            aside: Aside::default(),
            all: false,
            foot: (1600, [0; 4]),
            revealed: None,
            thumb: None,
            sign: Canvas::new((her::ROOM * SCALE) as usize, (her::ROOM * SCALE) as usize),
            pressed: 0.0,
            sign_size: 1.0,
            sign_at: None,
            isle: Canvas::new(720, isle::ROWS),
            isle_of: String::new(),
            isle_on: Canvas::new(720, isle::ROWS),
            isle_by: None,
            isle_drawn: 0,
            isle_small: None,
            drawn: 0,
            drawn_of: Vec::new(),
            small: std::array::from_fn(|_| carried::Smaller::new(CARD_ROWS)),
            turned: (f64::MIN, Vec::new()),
            loud: (beside::Beside::picture(), Rect::new(0, 0, 0, 0)),
            seen: Rect::new(0, 0, 0, 0),
            reach: 0,
            now: 0.0,
        }
    }

    /// The next frame: what changed, what the runtime is told, and the drawing of it.
    fn frame(&mut self, e: &mut Edge, f: &Typography, now: f64, beaten: bool) -> Option<(Rect, [i32; PLACE])> {
        let t = TONES;
        if self.night != e.liquid.night {
            // (the same black on every page; on a dark one a line runs along its edge)
            self.night = e.liquid.night;
            (self.shape, self.high) = (None, 0);
        }
        let mut changed = Rect::new(0, 0, 0, 0);
        let mut add = |r: Rect| changed = if changed.is_empty() { r } else if r.is_empty() { changed } else { changed.union(r) };

        // the shape
        let l = &e.liquid;
        let low = if e.resting() { 0 } else { ((l.low() * SCALE).ceil() as i32 + 3).clamp(0, 1600) };
        // (to the bit: what comes to rest softly gets there with less than a sixty-fourth of a point, which was taken for nothing and never drawn)
        let q = |v: f32| v.to_bits() as i32;
        let (c, b) = (&l.cloth, l.cloth.belly());
        let (drop_x, drop_r) = l.drop().unwrap_or((0.0, 0.0));
        let shape = [q(l.x.value), q(l.w.value), q(l.h.value), q(l.r.value), q(l.k.value), q(l.bow.value), i32::from(l.night), low, i32::from(l.moving()), i32::from(c.on()), q(b.tip), q(b.off), q(b.more), q(drop_x), q(drop_r), q(l.leans[0]), q(l.leans[1]), q(l.isle.at()), q(l.shape().h)];
        if self.shape != Some(shape) || l.moving() {
            self.shape = Some(shape);
            self.rows.of(l, low as usize);
            // (what is straight and stays as wide does not change; nor does what is over all of the edge of what is pulled down, and as far from that as anything is that stands in it: where it stood in the picture before, and where it does now)
            let high = if c.on() && !e.pours() && l.is_all() { self.rows.depths().iter().fold(f32::MAX, |high, d| high.min(d.0)) * SCALE } else { 0.0 };
            let high = (high as i32 - draw::NEAR).max(0);
            add(Rect::new(0, high.min(self.high), 720, low.max(self.low)));
            self.high = high;
        }
        self.low = low;

        // the cards: drawn where they are another than before, soft while they come and go
        let volume = e.card.as_ref().is_some_and(|c| c.stands == edge::Stands::Volume) && (e.volume.changed() || e.silences());
        let mut looks = Vec::new();
        for (i, c) in e.old.iter().chain(&e.card).enumerate() {
            let standing = i == e.old.len();
            let at = match self.cards.iter().position(|(since, ..)| *since == c.since) {
                Some(k) => k,
                None => {
                    // a picture nobody uses any more, or one more
                    let used = |s: f64| e.old.iter().chain(&e.card).any(|c| c.since == s);
                    match self.cards.iter().position(|(s, ..)| !used(*s)) {
                        Some(k) => (self.cards[k].0, self.cards[k].1) = (c.since, true),
                        None => self.cards.push((c.since, true, Canvas::new(720, CARD_ROWS))),
                    }
                    self.cards.iter().position(|(s, ..)| *s == c.since).unwrap_or(0)
                }
            };
            let pressed = !e.open && e.touch.alive().next().is_some();
            let again = self.cards[at].1 || standing && (e.panel.stale || volume || pressed || e.check_comes(c) || (if e.liquid.isle.is_speech() { e.liquid.isle.on_its_way() } else { e.liquid.isle.moving() }) || beaten && (card::beat(&c.stands, now - c.since).is_some() || e.second.as_ref().is_some_and(|s| card::beat(&edge::Stands::Small(s.1.clone()), f64::MAX).is_some())));
            self.drawn_of.resize(self.cards.len(), 0);
            if again {
                self.drawn += 1;
                self.drawn_of[at] = self.drawn;
                let other = e.second.as_ref().filter(|_| standing && c.stands.small()).map(|s| &s.1);
                card::draw(&mut self.cards[at].2, f, &t, c, other, &e.touch, (&e.volume, e.silent()), now, (now - c.shines, if standing { e.liquid.isle.wide() } else { 0.0 }));
                self.cards[at].1 = false;
                // (nor is any picture of it out of focus the same: one from when the island was open stood beside the word for two pictures as that went)
                self.soft_of.iter_mut().filter(|s| s.0 == c.since).for_each(|s| *s = (f64::MIN, 0));
            }
            let here = c.here.value.clamp(0.0, 1.0);
            // (a finger is on the word)
            let pressed = if standing && c.stands.small() { 1.0 - PRESSED * e.touch.of(&draw::Hit::Word).tone } else { 1.0 };
            // it gets clear where it stands, and goes out of focus there: nothing of it ever moves. (It came 9 points down as it did, by whole pixels in the end: "before settling, icons and text shift position by a few pixels",
            // the owner, 27 December, late)
            // (the last two have a place for that: the one that stands there now the first)
            let place = e.old.len() + usize::from(e.card.is_some()) - 1 - i;
            let far = if e.still || place > 1 { 0.0 } else { (1.0 - here) * CARD_SOFT };
            // where the black is not at its place yet, or not any more, what is written in it goes with it: on a card, and a word beside the camera
            let (open, small) = (card::shape(&c.stands, f), c.stands.small());
            let by = (place < 2 && e.liquid.isle.wide() <= 0.0 && !e.still)
                .then(|| {
                    // (beside something else it has another place, and that is where the black goes)
                    let by = if small { carried::Carried::word(&l.own(), &if standing { l.aims_at() } else { open }) } else { carried::Carried::by(&l.own(), &open, carried::HEAD, card::written(&c.stands, &open)) };
                    by.or((here < 1.0).then(|| carried::Carried::stands(small)))
                })
                .flatten();
            let high = open.h;
            let rows = (((high + 8.0) * SCALE) as usize).min(CARD_ROWS);
            // (what stands in the island begins right under the word, and what she says goes up under it as the black closes)
            let isle = &e.liquid.isle;
            let rows = if isle.is_speech() { rows.min((isle::speech::WORD_ENDS * SCALE) as usize) } else if isle.light() > 0.0 { rows.min((card::BEAD * SCALE) as usize) } else { rows };
            // (as all of the glass becomes hers the word goes out with her ring and with what stands under it)
            let there = here * if standing { 1.0 - isle.goes_out() } else { 1.0 };
            let look = match &by {
                Some(by) => Look { since: c.since, much: (there.min(by.light()) * pressed * 256.0) as u32, soft: 256, rows: rows as i32, by: Some(*by) },
                None => Look { since: c.since, much: (there * pressed * 256.0) as u32, soft: (256.0 * far / NEARLY).min(256.0) as u32, rows: rows as i32, by: None },
            };
            if again || !self.looks.contains(&look) {
                add(Rect::new(20, 0, 700, (((high + 4.0) * SCALE) as i32).min(low)));
            }
            looks.push(look);
            if let Some(by) = by.filter(|_| look.much > 0) {
                self.small[place].lay(&mut self.soft[place], &self.cards[at].2, (c.since, self.drawn_of[at]), rows, &by, by.soft().max(1.0 - here));
                self.soft_of[place] = (f64::MIN, 0);
                continue;
            }
            let of = (c.since, draw::runs(far));
            if look.soft > 0 && look.much > 0 && (again || self.soft_of[place] != of) {
                draw::soften(&self.cards[at].2, &mut self.soft[place], &mut self.half, rows, far);
                self.soft_of[place] = of;
            }
        }
        // (one that becomes another where it stands: "Downloading" and then "On your phone". What is the same in both is not touched, until the new one is all there; all of it went out of focus and came again, the sign and the name, too)
        let still = Some(carried::Carried::stands(false));
        if let (Some(new), Some(b)) = (e.card.as_ref().filter(|_| looks.last().is_some_and(|b| b.by == still)), looks.len().checked_sub(1)) {
            let find = |since: f64| self.cards.iter().find(|(s, ..)| *s == since).map(|(_, _, cv)| cv);
            let goes = b.checked_sub(1).filter(|a| looks[*a].by == still && looks[*a].much > 0);
            if let (Some(_), Some(old)) = (goes.filter(|_| self.turned.0 != new.since), e.old.last()) {
                if let (Some(parts), Some(was), Some(is)) = (card::parts(&old.stands, &new.stands, f), find(old.since), find(new.since)) {
                    let one = |cv: &Canvas, r: &Rect, y: i32| (y * 720 + r.x0) as usize..(y * 720 + r.x1.min(cv.w as i32)) as usize;
                    let same = parts.into_iter().enumerate().filter(|(n, r)| *n == 0 && old.sign() == new.sign() || (r.y0..r.y1).all(|y| was.px[one(was, r, y)] == is.px[one(is, r, y)])).map(|p| p.1).collect();
                    self.turned = (new.since, same);
                }
            }
            if let Some(is) = find(new.since).filter(|_| self.turned.0 == new.since && !self.turned.1.is_empty()) {
                // (what is another comes once next to nothing is left of what stood there: no word over another)
                let goes = goes.map_or(0, |a| std::mem::take(&mut looks[a].much));
                let comes = looks[b].much * (256 - (3 * goes).min(256)) / 256;
                let [soft_new, soft_old] = &mut self.soft;
                draw::turn(soft_new, soft_old, is, [comes, goes], &self.turned.1, looks[b].rows as usize);
                looks[b].much = 256;
            }
        }
        if looks.len() + 1 != self.looks.len() {
            add(Rect::new(20, 0, 700, low.min(CARD_ROWS as i32)));
        }

        // the island, opened: what stands in it is drawn once, but for the light in the step she is at
        let isle = &e.liquid.isle;
        if isle.light() > 0.0 {
            let of = isle.made_of();
            if of != self.isle_of || beaten || isle.moving() && !isle.on_its_way() {
                isle.draw(&mut self.isle, f, &t, now - e.card.as_ref().map_or(0.0, |c| c.shines));
                self.isle_of = of;
                self.isle_drawn += 1;
                add(Rect::new(0, isle.first_row(), 720, low));
            }
            self.isle_by = isle.by(&l.shape());
            if let Some(by) = &self.isle_by {
                let small = self.isle_small.get_or_insert_with(|| carried::Smaller::new(isle::ROWS));
                small.lay(&mut self.isle_on, &self.isle, (0.0, self.isle_drawn), isle.rows_of_it(), by, by.soft());
            }
        }
        // what is pulled down
        let depth = e.depth();
        let pulled = e.open || e.liquid.cloth.on();
        if (e.open || self.all) && !e.pours() {
            e.panel.light(panel::switched(e));
            // (from here on it changes: once it is up again it is drawn anew)
            let ready = self.ready.take().is_some_and(|r| !e.panel.drawn && r == made_of(e));
            if ready {
                for r in panel::moving(e, true) {
                    panel::draw(&mut self.panel, f, &t, e, now, r.intersect(Rect::new(0, 0, 720, 1600)));
                }
                e.panel.drawn = true;
                add(Rect::new(0, 0, 720, low));
            } else if !e.panel.drawn || e.panel.stale && self.built[0] != built_of(e)[0] {
                // (something was another, but often nothing that stands in it: a minute went by, a key of the volume was pressed, a word came out at the top as it went up. All of it is
                // a frame on the Moto G Play, and its pictures out of focus are three more)
                self.all_of_panel(e, f, now);
                e.panel.drawn = true;
                // (no more than its own black: below it lies the page, and the application may be drawing it anew at this moment, in the
                // memory the runtime lays it from)
                add(Rect::new(0, 0, 720, low));
            } else if e.panel.stale && self.built != built_of(e) {
                // (one was thrown out, or something new lies there: no more than that is drawn, and it begins to move with this frame)
                let r = panel::tiles_area(e);
                panel::draw(&mut self.panel, f, &t, e, now, r);
                panel::moving(e, beaten).into_iter().filter(|m| m.y0 < r.y0).for_each(|m| panel::draw(&mut self.panel, f, &t, e, now, m));
                (self.panel_rows, self.calms, self.calm_rows) = (self.panel_rows.max(r.y1), 0, 0);
                self.built = built_of(e);
                add(Rect::new(0, 0, 720, low));
            } else {
                for r in panel::moving(e, beaten) {
                    let r = r.intersect(Rect::new(0, 0, 720, 1600));
                    panel::draw(&mut self.panel, f, &t, e, now, r);
                    // (what beats on its way down is no other picture; nor is a key under the finger that pushes it up again, out of focus. Both were made anew for that, in the
                    // first frame of the way up: 57 ms on the Moto G Play)
                    if !e.liquid.cloth.soft() && self.calm_of != made_of(e) {
                        (self.calms, self.calm_rows) = (0, 0);
                    }
                    add(r.intersect(Rect::new(0, 0, 720, low)));
                }
            }
        }
        e.panel.stale = false;
        self.rim = e.liquid.cloth.on().then(|| {
            let mut rim = self.rim.take().unwrap_or_default();
            rim.of(self.rows.depths(), e.liquid.cloth.sides());
            rim.lets(e.under.iter().flat_map(fp::taken::Taken::strips).map(|r| (r.y0, r.y1)));
            rim
        });
        // (where they are not made yet, as a pull begins: one with each picture, as long as hardly anything of them is seen. Later it only gets its light, or loses it: all three in one frame on the way up
        // were three frames left out)
        if e.liquid.cloth.soft() && e.panel.drawn && self.owes_calm(e) && e.stands() < 0.2 {
            self.calm(e, CALM_ROWS);
        }
        let blur = if !e.see.blurs || self.owes_calm(e) { 0.0 } else { CALM[CALM.len() - 1] * (1.0 - e.stands()) };
        let sharper = std::mem::replace(&mut self.blur, blur) != blur;
        looks.push(Look { since: -1.0, much: (e.stands() * 256.0).round() as u32, soft: u32::from(pulled), rows: 1600, by: None });
        // (the last of its way into focus is less than one of 256 parts of its light, and is another picture still)
        if self.looks.last() != looks.last() || sharper && pulled {
            add(Rect::new(0, 0, 720, low));
        }
        if self.looks != looks {
            self.looks = looks;
        }
        // her ring, wherever the tip has it: a small picture of its own, laid on the black
        let ring = (pulled && !e.pours()).then(|| e.liquid.cloth.ring()).map(|(x, y, size, seen)| (x, y, size, seen * e.has_ring())).filter(|r| r.3 > 0.01);
        // (it goes along with the edge between two pixels, too: on whole ones it took the last of its way in steps, "before settling, icons and text shift position by a few pixels", the owner, 27 December, late)
        let part = |v: f32| ((v * SCALE - (v * SCALE).round()) * 16.0).round() as i32;
        let at = ring.map(|(x, y, size, _)| [(x * SCALE).round() as i32, (y * SCALE).round() as i32, ((panel::REACH * size * SCALE).ceil() as i32 + 2).min(self.ring.w as i32 / 2), part(x), part(y)]);
        let there = ring.map_or(0.0, |r| r.3).to_bits();
        if at != self.ring_at || (beaten || there != self.ring_seen) && at.is_some() {
            self.ring_seen = there;
            let square = |[x, y, h, ..]: [i32; 5]| Rect::new(x - h, y - h, x + h, y + h).intersect(Rect::new(0, 0, 720, low.max(self.low)));
            self.ring_at.into_iter().chain(at).for_each(|a| add(square(a)));
            if let (Some((_, _, size, seen)), Some([_, _, h, right, down])) = (ring, at) {
                let m = self.ring.w as i32 / 2;
                panel::her_ring(&mut self.ring, e, size, seen, Rect::new(m - h, m - h, m + h, m + h), [right, down].map(|n| n as f32 / 16.0));
            }
            self.ring_at = at;
        }

        // the search on its way to Home's: it lies over all the rest of it
        if e.finds.is() {
            let (from, tile) = panel::field(&t, e);
            add(self.field.get_or_insert_with(|| find::Field::new(f)).draw(&e.finds, from, tile, [fp::dark::WORDS, t.soft]));
        } else if let Some(field) = self.field.take() {
            add(field.at());
        }
        // the phone is to be switched off
        if let Some(asks) = &e.power {
            let page = self.power.get_or_insert_with(power::Page::new);
            if beaten || asks.moving() || e.touch.alive().next().is_some() || !page.is() {
                page.draw(f, &t, asks, &e.touch, now).into_iter().for_each(&mut add);
            }
        } else if let Some(page) = self.power.take() {
            page.on().into_iter().for_each(&mut add);
        }
        // what can be put into the control center
        // (it is drawn once what stood in the black is gone, while that still goes down: until then every picture has enough to do)
        if (e.arrange.page || e.arrange.seen.value > 0.0) && (self.shelf.is_some() || e.stands() <= 0.0) {
            // (asked for again after one was put in: that is not there any more)
            if e.arrange.page && self.shelf.as_ref().is_some_and(|s| !s.is_of(&e.arrange)) {
                self.shelf = None;
            }
            let shelf = self.shelf.get_or_insert_with(|| gallery::Shelf::new(&e.arrange, &e.wide()));
            add(shelf.draw(f, &t, &e.arrange, &e.touch));
            e.arrange.drawn = shelf.is_whole();
        } else if let Some(shelf) = self.shelf.take() {
            add(shelf.at());
        }
        // her sign beside the word: it goes along between two pixels, too
        let sign = e.her.is().then(|| {
            // (it goes with the black's end, and is as small as there is room for it)
            let s = l.shape();
            let (x, size) = carried::sign(e.her.x() + (isle::sign() - e.her.x()) * e.liquid.isle.wide(), cloth::LINE * her::RING, card::AIR_OUT, [s.x - s.w, s.x + s.w]);
            let size = if e.still { 1.0 } else { size };
            if size != self.sign_size {
                (self.sign_size, self.sign_at) = (size, None);
                add(Rect::new(0, 0, 720, (card::BEAD * SCALE) as i32));
            }
            let y = liquid::CAMERA_Y;
            [(x * SCALE).round() as i32, (y * SCALE).round() as i32, part(x), part(y)]
        });
        let pressed = e.touch.of(&draw::Hit::Word).tone;
        if sign != self.sign_at || sign.is_some() && (beaten || e.her.moving() || e.grows() || pressed != self.pressed) {
            self.pressed = pressed;
            let half = self.sign.w as i32 / 2;
            let square = |[x, y, ..]: [i32; 4]| Rect::new(x - half, y - half, x + half, y + half).intersect(Rect::new(0, 0, 720, low.max(self.low)));
            self.sign_at.into_iter().chain(sign).for_each(|a| add(square(a)));
            if let Some([.., right, down]) = sign {
                // (as the black of a word that flows open runs over it, it goes out)
                let there = if e.pours() { e.liquid.cloth.ring().3 } else { 1.0 - e.liquid.isle.goes_out() } * (1.0 - PRESSED * pressed);
                e.her.draw(&mut self.sign, [right, down].map(|n| n as f32 / 16.0), (there * fp::spring::smoothstep(0.10, 0.50, self.sign_size), self.sign_size), now);
            }
            self.sign_at = sign;
        }

        // what Violet does on the page: the mark where she touches, and the blur that runs over it while she looks
        let takes = e.see.takes(now);
        if e.see.moving(now) || beaten || takes.is_empty() != self.seen.is_empty() {
            add(takes);
            add(std::mem::replace(&mut self.seen, takes));
            self.now = now;
        }
        // the volume beside its keys
        let loud = e.beside.takes(&e.volume);
        if !loud.is_empty() && e.beside.changed() || loud != self.loud.1 || !loud.is_empty() && e.volume.changed() {
            e.beside.draw(&mut self.loud.0, f, &e.volume);
            add(loud);
            add(std::mem::replace(&mut self.loud.1, loud));
        }
        // she sits at the thumb, or opens there: a body of black at the foot of the glass
        let body = e.thumb.changed(beaten);
        if !body.is_empty() {
            if e.thumb.is() {
                let within = self.thumb.get_or_insert_with(|| thumb::Within::new(f));
                e.thumb.draw(within, body);
            }
            add(body);
        }
        // (what lies between the head and the foot is the page's alone: nothing is laid there)
        let head = low.max(self.seen.y1.max(takes.y1)).max(self.loud.1.y1);
        let from = e.thumb.first_row();
        let (reach, from) = if from <= head { (1600, 1600) } else { (head, from) };
        let foot = (from, e.thumb.grip());
        // the time and the charge step aside; the rest of the screen steps back while all of it is down
        let l = &e.liquid;
        // (beside a word the signal steps aside, beside a wider one Wi-Fi too; where the time has no room either, all of it)
        let deep = |from: f32| l.cloth.at(liquid::HALF_W - from).max(l.cloth.at(liquid::HALF_W + from));
        let band = if low == 0 { 0 } else { self.aside.band(l.reaches(), if l.cloth.on() { b.tip } else { 0.0 }, deep) };
        // what is over a page takes of its light, all by one shade (violet::faceplate::afar): what somebody pulled or opened, that is Violet at the thumb, the island and the control center; and the breath as she begins to look or to hear. No card that comes by itself, whatever it asks:
        // nobody called it, and Home would stand dark until it is answered. (A question that has to be answered before one goes on is Display's, and that brings the same shade: system/compositor/ui.rs)
        let night = e.liquid.night;
        let keep = e.thumb.keeps(night).min(e.liquid.isle.keeps(night)).min(e.see.keeps(now, night));
        // (for whoever has it out of focus, the page behind the control center goes there, and gets a veil: both together)
        let veiled = e.see.blurs && (depth > 0.0 || e.pulls());
        let fog = if veiled { Some(see::veil(0.0).1) } else { e.see.fog(now, night).filter(|_| !e.thumb.on()) };
        // (her page comes out of the black: that is taken from it)
        let revealed = e.revealed();
        let fog = fog.filter(|_| revealed.is_none());
        // (the runtime reads the page a part with each frame that says so, and makes it soft: only then anything of it is seen. What was wanted by then came all at once, from sharp to half out of focus in one picture:
        // as she opened under a finger, and with a fast pull. So it is said that it begins, and it goes from there)
        self.hazed = if fog.is_some() { self.hazed + 1 } else { 0 };
        let ready = self.hazed.saturating_sub(READ) as f32 / COMES;
        let (keep, fog) = if veiled && revealed.is_none() {
            let (light, fog) = see::veil(depth.min(ready));
            (keep.min(light), Some(fog))
        } else {
            (keep.min(fp::afar::keeps(if e.see.blurs { 0.0 } else { depth }, night)), fog.map(|f| f.at_most(ready)))
        };
        let keep = revealed.map_or(keep, |k| (256.0 * k).round() as i32);
        // (and with every second picture at the most: each of these is all of the glass composed again, and two of them on end are a frame too few. The last one is said at once)
        let waits = self.fogged && e.busy();
        let fog = if waits && fog.is_some() && self.fog.is_some() { self.fog } else { fog };
        let keep = if waits && (veiled && self.fog.is_some() || (keep - self.keep).abs() < SOON && keep != 256) { self.keep } else { keep };
        // (whatever black is out there; her page that comes out of it is as it is)
        let lighter = if revealed.is_some() || veiled { 0 } else { lighter(e.out_there()) };
        // (as the fog: not with two pictures on end, and never all at once, however fast a hand is)
        let lighter = if !e.busy() || revealed.is_some() { lighter } else if self.fogged { self.lighter } else { lighter.clamp(self.lighter - AT_ONCE, self.lighter + AT_ONCE) };
        self.fogged = fog != self.fog || lighter != self.lighter || keep != self.keep;
        if revealed != self.revealed {
            // (what was black is not any more; from then on the page only gets its light back)
            add(if self.revealed.is_none() || revealed.is_none() { Rect::new(0, 0, 720, 1600) } else { Rect::new(358, 0, 362, 2) });
        }
        let all = (e.open || e.thumb.runs() || e.liquid.isle.takes_all()) && revealed.is_none();
        let grip = if all { [0, 0, 720, 1600] } else { e.grip() };
        if band != self.band || keep != self.keep || fog != self.fog || lighter != self.lighter || grip != self.grip || all != self.all || reach != self.reach || foot != self.foot || revealed != self.revealed {
            (self.band, self.keep, self.fog, self.lighter, self.grip, self.all, self.reach, self.foot, self.revealed) = (band, keep, fog, lighter, grip, all, reach, foot, revealed);
            // (it is said with a picture, whatever is another in that: with one at the foot of the glass a corner at its top was all of the glass)
            if changed.is_empty() {
                changed = Rect::new(358, 0, 362, 2);
            }
        }
        if changed.is_empty() {
            return None;
        }
        self.spans.rotate_right(1);
        self.spans[0] = [reach, from];
        let (g, h, fog) = (grip, foot.1, fog.unwrap_or_default());
        Some((changed.intersect(Rect::new(0, 0, 720, 1600)), [reach, keep, band, g[0], g[1], g[2], g[3], i32::from(all), fog.at, fog.deep as i32, fog.milk as i32, foot.0, h[0], h[1], h[2], h[3], self.lighter]))
    }

    /// All that is pulled down, drawn anew, and black where something was before.
    fn all_of_panel(&mut self, e: &Edge, f: &Typography, now: f64) {
        self.some_of_panel(e, f, now, 0, 1600);
    }
    /// The same from row `from` on, no more than `most` rows of it: down to which one it is there. (0: all of it is.)
    fn some_of_panel(&mut self, e: &Edge, f: &Typography, now: f64, from: i32, most: i32) -> i32 {
        let rows = ((reaches(e) + 6.0) * SCALE).min(1600.0) as i32;
        let (all, to) = (rows.max(self.panel_rows), from + most);
        panel::draw(&mut self.panel, f, &TONES, e, now, Rect::new(0, from, 720, to.min(all)));
        if to < all {
            return to;
        }
        (self.panel_rows, self.calms, self.calm_rows, self.wholes) = (rows, 0, 0, self.wholes + 1);
        (self.built, self.begun) = (built_of(e), None);
        0
    }

    /// The two of its pictures it lies between now, the clearer one first, and how far on its way to the other (of 256).
    fn between(&self) -> (&Canvas, Option<(&Canvas, u32)>) {
        let Some(i) = CALM.iter().position(|c| self.blur <= *c).filter(|_| self.blur > 0.0) else { return (&self.panel, None) };
        let (near, from) = if i == 0 { (&self.panel, 0.0) } else { (&self.calm[i - 1], CALM[i - 1]) };
        (near, Some((&self.calm[i], (256.0 * (self.blur - from) / (CALM[i] - from)) as u32)))
    }

    /// What a pull would bring now is not what `panel` shows, or its pictures out of focus.
    fn owes(&self, e: &Edge) -> bool {
        self.ready.as_deref() != Some(&made_of(e)) || self.owes_calm(e)
    }
    /// Not all of them are made of what `panel` shows. (Only whoever has the page behind it out of focus has what stands in it come into focus, too: for all others it gets its light, and is sharp from the first moment on.)
    fn owes_calm(&self, e: &Edge) -> bool {
        e.see.blurs && self.calms < CALM.len()
    }
    /// The next of them is made, or no more than so many rows of it. (All of one takes as long as a frame.)
    fn calm(&mut self, e: &Edge, most: usize) {
        let rows = (((reaches(e) + 28.0) * SCALE) as usize).min(CALM_ROWS);
        let (from, to) = (self.calm_rows, (self.calm_rows + most).min(rows));
        self.calm.resize_with(CALM.len(), || Canvas::new(720, CALM_ROWS));
        draw::soften_some(&self.panel, &mut self.calm[self.calms], &mut self.half, rows, from..to, CALM[self.calms]);
        self.calm_of = made_of(e);
        (self.calms, self.calm_rows) = if to < rows { (self.calms, to) } else { (self.calms + 1, 0) };
    }
    /// It is drawn while nothing moves, so that the first frame of a pull takes no longer than the others. (On the Moto G Play all of
    /// it is 16 ms, as long as a refresh: every pull began with a frame left out.) **A piece at a time** (`PIECE`): whoever comes meanwhile waits for one of them at the most, and a ring that turns at the edge goes on turning. (All of
    /// it and its three pictures out of focus were four frames' work on end, a quarter of a second after anything was said: "Copied" stood still for three pictures as it came out of the camera.)
    fn ahead(&mut self, e: &mut Edge, f: &Typography, now: f64) {
        if self.ready.as_deref() == Some(&made_of(e)) {
            return self.calm(e, PIECE as usize);
        }
        if self.begun.as_ref().is_none_or(|b| b.0 != made_of(e)) {
            e.laid_out();
            e.panel.light(panel::switched(e));
            self.begun = Some((made_of(e), 0));
        }
        let from = self.begun.as_ref().map_or(0, |b| b.1);
        match self.some_of_panel(e, f, now, from, PIECE) {
            0 => {
                e.panel.stale = false;
                self.ready = Some(made_of(e));
            }
            to => self.begun = Some((made_of(e), to)),
        }
    }

    /// The runtime laid nothing over the screen for a while (it was off, or locked): the next frame is a whole one.
    fn anew(&mut self) {
        (self.shape, self.high, self.band) = (None, 0, -1);
        self.looks.clear();
    }

    /// Everything that is read or cut out once (letters, signs, the ring's grains) is, before the first thing comes out:
    /// it must not wait for it.
    fn warm(&mut self, e: &Edge, f: &Typography) {
        let began = Instant::now();
        let t = TONES;
        let mut all = Edge::new(e.f.clone());
        all.news("note /apps/music behind Music\tAaBbCcDdEeFfGgHhIiJjKkLlMmNnOoPpQqRrSsTtUuVvWwXxYyZz");
        all.news("say music /apps/music 1 AaBbCcDdEeFf\tGgHhIiJjKk");
        all.say_for_warmth();
        panel::draw(&mut self.panel, f, &t, &all, 0.0, Rect::new(0, 0, 720, 1300));
        let mut cv = Canvas::new(720, CARD_ROWS);
        use violet::top::{Say, With};
        let letters = "AaBbCcDdEeFfGgHhIiJjKkLlMmNnOoPpQqRrSs";
        for s in [
            Say::note(letters, "TtUuVvWwXxYyZz 0123456789:.,?!'–").sign("system").key("Undo"),
            Say::note("0123456789", "aeiou").sign("app:music").main_key("Open"),
            Say::note("0123456789", "aeiou").sign("face:Violet").share(50, ""),
            Say::ask(letters, "TtUuVvWwXxYyZz 0123456789", "Not now", "Install").sign("ring:hand"),
            Say::timer(1_234_567),
            Say::word("Listening Thinking", With::Voice),
            Say::word("Talking Working", With::Share(50)),
        ] {
            let c = edge::Card::still(edge::Stands::Said(s));
            card::draw(&mut cv, f, &t, &c, None, &e.touch, (&e.volume, e.silent()), 0.0, (0.5, 0.0));
        }
        panel::warm();
        // (the volume is to be there at once)
        let mut loud = beside::Beside::default();
        loud.come(true);
        loud.draw(&mut self.loud.0, f, &e.volume);
        draw::soften(&cv, &mut self.soft[0], &mut self.half, CARD_ROWS, 12.0);
        self.soft.iter_mut().for_each(|s| s.px.fill(0xff00_0000));
        self.panel.px.fill(0xff00_0000);
        self.panel_rows = 0;
        self.cards.extend([(-1.0, true, cv), (-2.0, true, Canvas::new(720, CARD_ROWS)), (-3.0, true, Canvas::new(720, CARD_ROWS))]);
        let mut l = liquid::Liquid::default();
        l.cloth.goes(cloth::Stop::Keys, 0.0, true);
        self.rows.of(&l, 800);
        let all = self.ring.bounds();
        panel::her_ring(&mut self.ring, e, cloth::RING, 1.0, all, [0.0; 2]);
        println!("top edge: ready in {} ms", began.elapsed().as_millis());
    }

    /// The rows between what is at the top and what is at the foot that had nothing in either of the two pictures there are, and have nothing now: they stay as they are.
    fn nothing(&self) -> [i32; 2] {
        self.spans.iter().fold([0, 1600], |a, s| [a[0].max(s[0]), a[1].min(s[1])])
    }

    fn paint(&self, e: &Edge, out: &mut [Color], r: Rect) {
        let [head, foot] = self.nothing();
        if r.y0 < head && head < foot && foot < r.y1 {
            self.paint_rows(e, out, Rect::new(r.x0, r.y0, r.x1, head));
            return self.paint_rows(e, out, Rect::new(r.x0, foot, r.x1, r.y1));
        }
        self.paint_rows(e, out, r);
    }

    fn paint_rows(&self, e: &Edge, out: &mut [Color], r: Rect) {
        let mut layers = Vec::new();
        // (the word's own rows lie over it)
        let isle = &e.liquid.isle;
        if isle.light() > 0.0 {
            let cv = if self.isle_by.is_none() { &self.isle } else { &self.isle_on };
            layers.push(Layer { cv, much: (256.0 * isle.light()) as u32, soft: None, rim: None, rows: isle::ROWS as i32, carried: self.isle_by.is_some() });
        }
        let n = self.looks.len();
        for (i, &Look { since, much, soft, rows, by }) in self.looks.iter().enumerate() {
            if i + 1 == n {
                if much > 0 {
                    let (cv, soft) = self.between();
                    layers.push(Layer { cv, much, soft, rim: self.rim.as_ref(), rows, carried: false });
                }
            } else if let Some((_, _, cv)) = self.cards.iter().find(|(s, ..)| *s == since) {
                let place = n - 2 - i;
                match by {
                    Some(_) => layers.push(Layer { cv: &self.soft[place], much, soft: None, rim: None, rows, carried: true }),
                    None => layers.push(Layer { cv, much, soft: (soft > 0 && place < 2).then(|| (&self.soft[place], soft)), rim: None, rows, carried: false }),
                }
            }
        }
        if self.revealed.is_some() {
            for y in r.y0..r.y1 {
                out[(y * 720 + r.x0) as usize..(y * 720 + r.x1) as usize].fill(0);
            }
            return;
        }
        // (while a card comes, goes or changes its size; what is pulled down has its own way with its rows)
        let l = &e.liquid;
        let grows = !l.cloth.on() && (l.w.moving() || l.h.moving() || l.isle.on_its_way());
        let low = grows.then(|| (l.shape().h * SCALE) as i32);
        draw::compose(&self.rows, &layers, low, out, r);
        if let Some([x, y, half, ..]) = self.ring_at {
            let at = [x, y, half];
            draw::lights(&self.ring, at, self.rim.as_ref().filter(|_| !e.pours()), out, r);
        }
        if let Some(field) = &self.field {
            field.lay(out, r);
        }
        if let Some(page) = &self.power {
            page.lay(out, r);
        }
        if let Some(shelf) = &self.shelf {
            shelf.lay(out, r);
        }
        if let Some([x, y, ..]) = self.sign_at {
            draw::lights(&self.sign, [x, y, self.sign.w as i32 / 2], None, out, r);
        }
        if let Some(within) = &self.thumb {
            e.thumb.lay(&within.cv, out, r);
        }
        e.beside.lay(&self.loud.0, &e.volume, out, r);
        e.see.draw(out, r, self.now);
    }
}

fn main() {
    violet::faceplate::look::dark_too();
    fp::look::refresh();
    let events = violet::events().expect("events");
    let mut glass = glass::Glass::open().expect("the screen");
    let f = std::rc::Rc::new(Typography::load());
    let (tx, rx) = mpsc::channel();
    let (todo, do_rx) = mpsc::channel::<String>();
    let facts = tx.clone();
    phone::run(do_rx, move |f| {
        let _ = facts.send(In::Facts(f));
    });
    std::thread::spawn(move || {
        while let Ok(e) = events.recv() {
            if tx.send(In::Event(e)).is_err() {
                return;
            }
        }
    });

    let begun = Instant::now();
    let mut e = Edge::new(f.clone());
    e.begun = begun;
    e.panel.ahead = fp::ring::clock() - begun.elapsed().as_secs_f64();
    // at rest from the first moment on: Display draws the drop round the camera while the rest is got ready, which takes
    // seconds right after a start, when every application wants the processor
    glass.show(Rect::new(0, 0, 2, 2), [0, 256, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1600, 0, 0, 0, 0, 0], |_, _| {});
    let mut p = Pictures::new();
    p.warm(&e, &f);
    glass.warm();
    let (mut last, mut beat_at, mut moving) = (0.0f64, 0.0f64, true);
    // so many frames of this minute took too long, and when it began
    let mut slow = (0, 0.0f64);
    // when something came in last
    let mut heard = 0.0f64;
    // the first news: what is said since before it ran
    let mut news = true;
    loop {
        let now = || begun.elapsed().as_secs_f64();
        let mut got = Vec::new();
        if moving {
            glass.wait();
        } else {
            let beat = e.card.iter().filter_map(|c| card::beat(&c.stands, now() - c.since)).chain(e.second.iter().filter_map(|s| card::beat(&edge::Stands::Small(s.1.clone()), f64::MAX))).chain((e.open || e.hurries()).then_some(1.0 / 30.0)).chain(e.thumb.lives().then_some(thumb::BEAT)).reduce(f64::min).map(|b| beat_at + b);
            let due = [e.due(), beat].into_iter().flatten().filter(|_| e.seen() || e.due().is_some()).reduce(f64::min);
            let wait = due.map_or(3600.0, |d| (d - now()).clamp(0.0, 3600.0));
            // (what stands in her body at the thumb, before a finger opens it)
            if p.thumb.is_none() && (e.at_thumb || e.from_below) {
                p.thumb = Some(thumb::Within::new(&f));
            }
            // (what a pull brings is drawn a moment after the last thing came: several come one after the other. Then the three pictures of it are made on end, and a finger that comes meanwhile
            // waits for one of them at the most. With as long a wait before each it was not there yet when something that is tried came down by itself, 0.8 s after it was chosen: 86 ms stood still)
            let owes = e.may_be_laid_out() && p.owes(&e) || e.open && p.owes_calm(&e);
            let calm = (AFTER - (now() - heard)).clamp(0.002, AFTER);
            match rx.recv_timeout(Duration::from_secs_f64(if owes { wait.min(calm) } else { wait })) {
                Ok(m) => got.push(m),
                // (what beats at the edge goes before it)
                Err(RecvTimeoutError::Timeout) if owes && now() - heard >= AFTER && due.is_none_or(|d| now() < d) => {
                    if e.open { p.calm(&e, PIECE as usize) } else { p.ahead(&mut e, &f, now()) }
                    continue;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
        got.extend(rx.try_iter());
        if !got.is_empty() {
            heard = now();
        } else if moving && now() - heard >= AFTER && e.may_be_laid_out() && p.owes(&e) {
            p.ahead(&mut e, &f, now());
        }
        e.wakes(now());
        for m in got {
            match m {
                In::Facts(f) => e.told(f),
                In::Event(ev) => match ev.kind {
                    TOUCH_DOWN | TOUCH_MOVE | TOUCH_UP => e.touch(&ev, &f),
                    device::TOP => news = true,
                    device::LIFECYCLE if ev.value == device::QUIT => return,
                    _ => {}
                },
            }
        }
        if std::mem::take(&mut news) {
            // (its signs may be others now; else what lies ready is what it was, whatever was said)
            if fp::look::refresh() {
                (p.ready, p.begun) = (None, None);
                // (and what stands in the control center, which is no look but goes the same way: Time Machine puts one back)
                let _ = todo.send("look".into());
            }
            e.still = fp::look().settings.is("reduce", "on");
            // (which control center it is one chooses in the OS Store: not while it is down)
            if !e.liquid.cloth.on() {
                e.liquid.cloth.slim = fp::look().settings.is("control", "slim");
                e.liquid.cloth.wave = fp::look().settings.is("control", "wave");
            }
            e.loud_card = fp::look().settings.is("volume", "card");
            e.see.blurs = fp::look().settings.is("behind", "focus");
            if !e.see.blurs {
                (p.calm, p.calms, p.calm_rows) = (Vec::new(), 0, 0);
            }
            e.wears(fp::look());
            for line in violet::top::all("top take").lines() {
                e.news(line);
                if let Some(on) = line.strip_prefix("screen ") {
                    p.anew();
                    let _ = todo.send(if on == "on" { "look" } else { "rest" }.into());
                }
            }
        }
        if std::mem::take(&mut e.ask_ground) {
            // over a dark page a line runs along its edge: black on black would not be seen at all
            e.liquid.night = violet::sys("top ground").trim().parse::<u32>().is_ok_and(|v| v < 56);
        }
        let t = now();
        // (after a rest the first step is one frame's, not the rest's)
        let dt = if moving { (t - last).clamp(0.001, 0.034) } else { 1.0 / 60.0 };
        last = t;
        e.step(t, dt as f32);
        for l in e.out.drain(..) {
            let _ = todo.send(l);
        }
        let beaten = t - beat_at >= 0.031;
        if beaten {
            beat_at = t;
        }
        moving = e.seen() && e.busy();
        if !e.seen() {
            continue;
        }
        if beaten && e.card.as_ref().is_some_and(|c| card::speaks(&c.stands)) {
            // (what is not told is no voice: her ring has a way of its own to listen to nobody)
            e.level = fp::sound_of("agent").unwrap_or(0.0);
        } else if beaten {
            e.level = 0.0;
        }
        if let Some((changed, at)) = p.frame(&mut e, &f, t, beaten) {
            let (e, p) = (&e, &p);
            let drawn = (now() - t) * 1000.0;
            let [painted, given] = glass.show(changed, at, |out, r| p.paint(e, out, r));
            // how even a movement was is in the log, as for every application; a ring that turns, or dots, have a rhythm of their own
            if !moving {
                violet::frame::paced();
            }
            violet::frame::presented(None);
            // (said a few times a minute at most: how the phone keeps up can be read from its log)
            let took = now() - t;
            if took > 0.02 {
                if t - slow.1 > 60.0 {
                    slow = (0, t);
                }
                slow.0 += 1;
                if slow.0 <= 12 {
                    println!("top edge: a frame took {:.0} ms ({drawn:.0} drawn, {painted:.0} laid, {given:.0} handed over; rows {} to {})", took * 1000.0, changed.y0, changed.y1);
                }
            }
        }
    }
}
