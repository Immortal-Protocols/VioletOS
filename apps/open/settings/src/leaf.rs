//! A page of Settings under a finger (Studio): it scrolls, its rows and keys are pressed, its switches, choices and sliders move, and what comes, goes or changes on it does not jump. Every
//! page is one (the menu's, Wi-Fi's, Bluetooth's, the update's, Lock's): sheet.rs says what stands on it, this how it answers. A page that lies under another keeps its own, so it is
//! found again as it was left.
//!
//! **Nothing unfolds.** What is new gets its light where it will stand. What is not there any more gets pale where it stood. What stays goes to its new place in one soft movement (`GOES`),
//! carried between the pixels, so its last picture on the way is the one at rest (carry.rs). Over its place, while the others are still leaving it, a new row is as high as the room they have
//! left, with its own round corners. A row that goes past others (a network that is joined goes up to the head of the page) lies over them, a little darker, as it was under the finger that chose
//! it. Other words come where the old ones were (`SAYS`). (The owner, 27 December: "before settling, icons and text shift position by a few pixels"; and of words that get clear where they stand:
//! "good".)
//!
//! What scrolls goes softly out of sight at both ends (faceplate::edges); the key that leads back lies over that.
use crate::{
    carry::{carry, carry_taken, taken, Way, MOST},
    night::Sky,
    sheet::{Kind, Pen, Piece, Row, Sheet, Slide, LIT},
    studio::{self as s, Fill},
};
use std::{cell::{Cell, RefCell}, collections::HashMap, time::Instant};
use violet::{
    device::*,
    faceplate::{self as fp, edges},
    Canvas, Color,
};
use fp::{
    scroll::Scroller,
    slider::{Choice, Slider},
    spring::{spring, Motion, Tracker},
    tokens::{gesture::SLOP, spring as springs, Spring},
    touch::{Pressed, Touch},
    Typography,
};

/// What a touch came to.
#[derive(Clone, Debug, PartialEq)]
pub enum Did<A> {
    /// The key that leads back.
    Back,
    Act(A),
    /// The slider of this key stands at another level now, 0 to 1; or the finger left it there.
    Slid(&'static str, f32),
    Rests(&'static str, f32),
    /// The night light is to be on from then to then, minutes of the day.
    Hours(u16, u16),
    /// The question over the page was answered with yes (stack.rs); of what could be chosen there this row was.
    Yes,
    Chose(usize),
}

/// What a finger can hold: the key that leads back, or a part of a piece (which it is by its tag: the page may change under it).
#[derive(Clone, Copy, PartialEq, Debug)]
enum On {
    Back,
    Part(u64, usize),
}

/// What the finger that is down does.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Takes {
    /// Not known yet: it presses.
    Nothing,
    List,
    Slider(&'static str),
    Choice(&'static str),
    /// An end of the night (night.rs).
    Night(usize),
}

struct Down {
    x: f32,
    y: f32,
    since: Instant,
    /// It only stopped the list.
    caught: bool,
    takes: Takes,
    /// What it came down on that can be pulled sideways.
    pulls: Takes,
    /// The piece it came down on; and what of it it presses, and where that stands on the glass.
    piece: Option<u64>,
    on: Option<On>,
    at: [f32; 4],
    trail: Tracker,
}

/// What stays goes to its new place; what is new gets its light, and what is not there any more loses it; other words come where the old ones were.
const GOES: Spring = spring(0.40, 1.0);
const COMES: Spring = spring(0.32, 1.0);
const LEAVES: Spring = spring(0.18, 1.0);
const SAYS: Spring = spring(0.20, 1.0);
/// A row that goes past others gets dark within the first few points of its way, and light again within the last.
const DARK: (f32, f32) = (12.0, 40.0);
/// On a row that comes where there is not room for it yet, its words begin to be seen when it is so high, and are all there when it is that high.
const ROOM: (f32, f32) = (40.0, 58.0);
/// A switch that is thrown; a tile, a check and a number on their way.
const THROWN: Spring = springs::SNAP;
const TURNS: Spring = spring(0.26, 1.0);
const RUNS: Spring = spring(0.50, 1.0);
/// A row that was looked for: lit so long, and gone after so long (seconds).
const LIGHTS: (f32, f32) = (0.9, 1.5);
/// A row that led to a page lets go in this time once one is back.
const LETS_GO: f32 = 0.32;
/// A finger so far off what it presses does not mean it any more; one that rests on something for so long holds it (seconds).
const OFF: f32 = 24.0;
const HOLDS: f32 = 0.6;
const GLASS: f32 = 800.0;
/// How far down the corners of the keyboard reach.
const TRAY: f32 = 28.0;
/// The light runs through a value that was copied in this time (seconds), once; the glint's own is so long (glint.rs).
const COPIED: f32 = 0.35;
const GLINT: f64 = 1.1;

/// A piece on the page as it is seen: its top, on its way to where the page has it, and how much of its light it has.
struct Stand {
    tag: u64,
    y: Motion,
    h: f32,
    there: Motion,
    /// What it says; what it said before, as that was on the glass, and how much is left of it.
    says: Option<u64>,
    was: Option<(Vec<Color>, Motion)>,
    /// It goes past others to its place: where it set off.
    past: Option<f32>,
    /// It is not on the page any more: how it looked.
    gone: Option<Vec<Color>>,
}
impl Stand {
    fn at(y: f32, h: f32, tag: u64, there: f32) -> Stand {
        Stand { tag, y: Motion::at(y), h, there: Motion::at(there), says: None, was: None, past: None, gone: None }
    }
    /// It is where it belongs, and as it is.
    fn rests(&self) -> bool {
        self.gone.is_none() && self.was.is_none() && !self.y.moving() && self.y.value == self.y.target && self.there.value >= 1.0
    }
    /// It was there before what moves now began to: what comes and goes makes room for it.
    fn stays(&self) -> bool {
        self.gone.is_none() && self.past.is_none() && self.there.value >= 1.0
    }
}

/// What moves on it by itself.
#[derive(Default)]
struct Life {
    stands: Vec<Stand>,
    /// How far a part of a piece is on, and a piece's number.
    on: HashMap<(u64, usize), Motion>,
    level: HashMap<u64, Motion>,
    sliders: HashMap<&'static str, Slider>,
    choices: HashMap<&'static str, Choice>,
    sky: Option<Sky>,
    /// The frame drawn last, while something moves.
    at: Option<Instant>,
    laid: bool,
    /// The canvas it was drawn on last, and how far it was scrolled there: what goes is taken from there.
    drawn: Option<(usize, f32)>,
}

pub struct Leaf {
    /// A page lies under it: the key that leads there floats at its head.
    pub back: bool,
    list: Scroller,
    /// It got shorter than it was scrolled: it goes to its end by itself.
    goes: Option<Motion>,
    down: Option<Down>,
    touch: Touch<On>,
    /// Something of what a finger touched moved in the last step.
    presses: bool,
    lit: Option<(u64, Instant)>,
    /// What was done last; and the row that led to the page over this one: it stays lit while that lies there, and lets go when this one
    /// is seen again (since when).
    last: Option<u64>,
    led: Option<(u64, Option<Instant>)>,
    /// Its value was copied, and since when a light runs through it.
    copied: Option<(u64, Instant)>,
    /// The level a slider was last said to have.
    said: f32,
    life: RefCell<Life>,
}

thread_local! { static HEAD: Typography = Typography::load(); }
/// The typeface, for whoever measures words where nothing is drawn.
pub fn with_type<R>(f: impl FnOnce(&Typography) -> R) -> R {
    HEAD.with(f)
}

pub fn still() -> bool {
    fp::look().settings.is("reduce", "on")
}
/// What is drawn in here is the picture of a page that slides, or of the one under it: what has changed on it is so at once. (Such a page is drawn once, not in every picture of its way: what
/// began to move on it there would be somewhere else as soon as it is in its place. 27 December, the owner: "before settling, icons and text shift position by a few pixels".)
pub fn at_once<R>(draw: impl FnOnce() -> R) -> R {
    AT_ONCE.set(true);
    let out = draw();
    AT_ONCE.set(false);
    out
}
thread_local!(static AT_ONCE: Cell<bool> = const { Cell::new(false) });

impl Leaf {
    pub fn new(back: bool) -> Self {
        Leaf { back, list: Scroller::new(GLASS, 0.0), goes: None, down: None, touch: Touch::default(), presses: false, lit: None, last: None, led: None, copied: None, said: -1.0, life: RefCell::default() }
    }
    pub fn off(&self) -> f32 {
        self.list.offset()
    }
    /// From when to when the ends of the night stand.
    #[cfg(test)]
    pub fn night(&self) -> Option<(u16, u16)> {
        self.life.borrow().sky.as_ref().map(Sky::hours)
    }
    /// Where a piece is seen now, and how much of its light it has.
    #[cfg(test)]
    pub fn place(&self, tag: u64) -> Option<(f32, f32)> {
        self.life.borrow().stands.iter().find(|q| q.tag == tag).map(|q| (q.y.value, q.there.value))
    }
    /// Its list at a place, at once.
    pub fn put(&mut self, off: f32) {
        self.goes = None;
        self.list.set(off);
    }

    // ------------------------------------------------------------ a finger

    /// A touch at (x, y) points. `sheet`: what the page shows now.
    pub fn touch<A: Clone>(&mut self, sheet: &Sheet<A>, kind: u16, x: f32, y: f32, t_us: u64) -> Option<Did<A>> {
        let now = Instant::now();
        match kind {
            TOUCH_DOWN => {
                self.down_at(sheet, x, y, t_us, now);
                None
            }
            TOUCH_MOVE => self.moved(x, y, t_us),
            TOUCH_UP => self.up(sheet, x, y, t_us, now),
            _ => None,
        }
    }

    /// Whatever can be pressed answers at once; if the finger goes on to pull the page or something on it, it lets go again.
    fn down_at<A: Clone>(&mut self, sheet: &Sheet<A>, x: f32, y: f32, t_us: u64, now: Instant) {
        self.goes = None;
        self.list.resize(GLASS, sheet.max());
        let mut trail = Tracker::default();
        trail.start(t_us, x, y);
        let mut down = Down { x, y, since: now, caught: false, takes: Takes::Nothing, pulls: Takes::Nothing, piece: None, on: None, at: [0.0; 4], trail };
        let mut felt = true;
        if self.back && s::back_hit(x, y) {
            (down.on, down.at) = (Some(On::Back), [s::FLOAT, s::DISC_Y, 44.0, 44.0]);
        } else {
            felt = false;
            down.caught = self.list.down(y, t_us, now);
            let off = self.list.offset();
            let life = self.life.get_mut();
            let place = |n: usize| {
                let q = &sheet.put[n];
                life.stands.iter().find(|s| s.tag == q.tag && s.gone.is_none()).map_or(q.y, |s| s.y.value)
            };
            if let Some((n, i)) = sheet.find(x, y + off, place).filter(|_| !down.caught) {
                let (put, top) = (&sheet.put[n], place(n));
                down.piece = Some(put.tag);
                match &put.piece {
                    Piece::Slider(Slide { key, .. }) => {
                        if let Some(slider) = life.sliders.get_mut(key) {
                            slider.down(x - s::X);
                            self.said = slider.level();
                            down.pulls = Takes::Slider(key);
                        }
                    }
                    Piece::Choice { key, .. } => down.pulls = Takes::Choice(key),
                    _ => {}
                }
                let spots = put.piece.spots(put.h);
                if let Some(spot) = spots.get(i).filter(|q| q.act.is_some()) {
                    (down.on, down.at) = (Some(On::Part(put.tag, i)), [spot.at[0], top + spot.at[1] - off, spot.at[2], spot.at[3]]);
                    felt = spot.kind == Kind::Key(Fill::Full);
                }
            }
            if let (false, Some(n)) = (down.caught, sheet.put.iter().position(|q| matches!(q.piece, Piece::Sky(_)))) {
                let (bx, by) = (x - s::X, y + off - place(n));
                if let Some((sky, end)) = life.sky.as_mut().and_then(|s| s.at(bx, by).map(|end| (s, end))) {
                    sky.down(end, bx);
                    felt = true;
                    down.pulls = Takes::Night(end);
                }
            }
        }
        if let Some(on) = down.on {
            self.touch.down(on);
        }
        if felt {
            fp::feel::haptic("press");
        }
        self.down = Some(down);
    }

    fn moved<A>(&mut self, x: f32, y: f32, t_us: u64) -> Option<Did<A>> {
        let d = self.down.as_mut()?;
        d.trail.add(t_us, x, y);
        let (dx, dy) = (x - d.x, y - d.y);
        let life = self.life.get_mut();
        // (the key of the head is no part of the page)
        let head = d.on == Some(On::Back);
        if d.takes == Takes::Nothing && !head && (dx.hypot(dy) > SLOP || d.caught) {
            let sideways = dx.abs() > dy.abs();
            match d.pulls {
                // (from here on, not from where it came down: it does not jump by what it took to know)
                Takes::Slider(key) if sideways => {
                    d.takes = d.pulls;
                    life.sliders.get_mut(key)?.begins(d.x + dx.signum() * SLOP - s::X);
                }
                Takes::Choice(key) if sideways && life.choices.get_mut(key).is_some_and(|c| c.grab(d.x - s::X)) => d.takes = d.pulls,
                Takes::Night(_) if sideways => d.takes = d.pulls,
                _ if dy.abs() > SLOP || d.caught => {
                    match d.pulls {
                        Takes::Slider(key) => life.sliders.get_mut(key)?.leave(),
                        Takes::Night(_) => {
                            life.sky.as_mut()?.up();
                        }
                        _ => {}
                    }
                    d.takes = Takes::List;
                }
                _ => {}
            }
            if d.takes != Takes::Nothing {
                self.touch.up();
                d.on = None;
            }
        }
        match d.takes {
            Takes::Nothing => {
                if !head {
                    self.list.sample(y, t_us);
                }
                if d.on.is_some() {
                    let [px, py, w, h] = d.at;
                    let off = (px - x).max(x - px - w).max(py - y).max(y - py - h);
                    // (clearly across it is a swipe, also on the first page, which lies on no other)
                    if off > OFF || !head && fp::back::across(dx, dy) {
                        self.touch.leave();
                    } else if self.touch.held().is_none() {
                        self.touch.back();
                    }
                }
            }
            Takes::List => self.list.moved(y, t_us),
            Takes::Slider(key) => {
                let slider = life.sliders.get_mut(key)?;
                if let Some(feel) = slider.pull(x - s::X) {
                    fp::feel::haptic(feel);
                }
                let level = slider.level();
                return self.slid(key, level);
            }
            Takes::Choice(key) => {
                if let Some(feel) = life.choices.get_mut(key)?.pull(x - s::X) {
                    fp::feel::haptic(feel);
                }
            }
            Takes::Night(_) => {
                if life.sky.as_mut()?.pull(x - s::X) {
                    fp::feel::haptic("tick");
                }
            }
        }
        None
    }

    fn slid<A>(&mut self, key: &'static str, level: f32) -> Option<Did<A>> {
        (level != std::mem::replace(&mut self.said, level)).then_some(Did::Slid(key, level))
    }

    fn up<A: Clone>(&mut self, sheet: &Sheet<A>, x: f32, y: f32, t_us: u64, now: Instant) -> Option<Did<A>> {
        let mut d = self.down.take()?;
        let pressed = self.touch.held().copied();
        self.touch.up();
        d.trail.add(t_us, x, y);
        match d.takes {
            Takes::List => {
                self.list.up(t_us, now);
                return None;
            }
            Takes::Slider(key) => {
                let (feel, level) = self.life.get_mut().sliders.get_mut(key).map(|s| (s.up(d.trail.velocity().0), s.level()))?;
                feel.map(fp::feel::haptic);
                self.said = level;
                return Some(Did::Rests(key, level));
            }
            Takes::Night(_) => {
                let (from, to) = self.life.get_mut().sky.as_mut()?.up();
                return Some(Did::Hours(from, to));
            }
            Takes::Choice(key) => {
                let i = self.life.get_mut().choices.get_mut(key)?.up();
                return sheet.put.iter().enumerate().find_map(|(n, q)| match &q.piece {
                    Piece::Choice { key: k, chosen, .. } if *k == key && *chosen != i => sheet.act(n, i).cloned().map(Did::Act),
                    _ => None,
                });
            }
            Takes::Nothing => {}
        }
        if d.on != Some(On::Back) {
            self.list.up(t_us, now);
        }
        if let (Takes::Night(_), Some(sky)) = (d.pulls, self.life.get_mut().sky.as_mut()) {
            sky.up();
            return None;
        }
        if let Takes::Slider(key) = d.pulls {
            // a touch without a pull: its end goes there
            let slider = self.life.get_mut().sliders.get_mut(key)?;
            if (x - d.x).hypot(y - d.y) > SLOP {
                slider.leave();
                return None;
            }
            slider.tap(x - s::X).map(fp::feel::haptic);
            let level = slider.level();
            self.said = level;
            return Some(Did::Rests(key, level));
        }
        if d.caught {
            return None;
        }
        let did = self.does(sheet, pressed?);
        if let Some(Did::Act(_)) = &did {
            // (what leads to another application becomes it)
            let corner = match d.on {
                Some(On::Part(tag, _)) if !sheet.put.iter().any(|q| q.tag == tag && matches!(q.piece, Piece::Key { .. })) => fp::studio::ROW_RADIUS,
                Some(On::Part(..)) => fp::studio::FOOT_CORNER,
                _ => d.at[3] / 2.0,
            };
            fp::leads::touched(d.at, corner.min(d.at[3] / 2.0));
        }
        did
    }

    /// What holding `on` and letting go does. (A choice that is made already does nothing.)
    fn does<A: Clone>(&mut self, sheet: &Sheet<A>, on: On) -> Option<Did<A>> {
        let On::Part(tag, i) = on else { return Some(Did::Back) };
        let put = sheet.put.iter().find(|q| q.tag == tag)?;
        let spot = put.piece.spots(put.h).into_iter().nth(i)?;
        let act = spot.act?.clone();
        self.last = Some(tag);
        let feel = match spot.kind {
            Kind::Switch(_) | Kind::Pill => "commit",
            Kind::One(true) => return None,
            Kind::One(false) | Kind::Field => "tick",
            Kind::Row | Kind::Key(_) => "",
        };
        if !feel.is_empty() {
            fp::feel::haptic(feel);
        }
        if matches!(&put.piece, Piece::Row(Row { copies: true, .. })) && !still() {
            self.copied = Some((tag, violet::frame::time()));
        }
        Some(Did::Act(act))
    }

    /// The finger that is down has not pulled anything yet, nor come down on what it could pull sideways: it may still swipe the page back.
    pub fn free(&self) -> bool {
        self.down.as_ref().is_some_and(|d| (d.takes, d.pulls) == (Takes::Nothing, Takes::Nothing))
    }
    /// It has rested on something for so long that it holds it: what that does, once.
    pub fn held<A: Clone>(&mut self, sheet: &Sheet<A>) -> Option<A> {
        let d = self.down.as_ref().filter(|d| d.takes == Takes::Nothing && !d.caught && d.since.elapsed().as_secs_f32() > HOLDS)?;
        let act = sheet.put.iter().find(|q| Some(q.tag) == d.piece).and_then(|q| if let Piece::Figure { hold, .. } = &q.piece { hold.clone() } else { None })?;
        fp::feel::haptic("commit");
        self.cancel();
        Some(act)
    }
    /// How long until it does.
    pub fn holds(&self) -> Option<std::time::Duration> {
        let d = self.down.as_ref().filter(|d| d.takes == Takes::Nothing && d.piece.is_some())?;
        Some(std::time::Duration::from_secs_f32((HOLDS - d.since.elapsed().as_secs_f32()).max(0.0) + 0.005))
    }
    /// Something else took the finger: nothing it touched is pressed.
    pub fn cancel(&mut self) {
        self.touch.rest();
        self.presses = false;
        self.list.cancel(Instant::now());
        let life = self.life.get_mut();
        for slider in life.sliders.values_mut() {
            slider.leave();
        }
        if let Some(sky) = &mut life.sky {
            sky.up();
        }
        self.down = None;
    }

    /// What was done last opened the page that lies over this one now.
    pub fn leads(&mut self) {
        self.led = self.last.take().map(|tag| (tag, None));
    }

    /// The thing called `name` was looked for: the page stands with it in the middle, and it lights up.
    pub fn light<A>(&mut self, sheet: &Sheet<A>, name: &str) {
        // (a choice has the name of its group)
        let (mut group, mut first) = ("", false);
        for q in &sheet.put {
            let is = match &q.piece {
                Piece::Label { text, .. } => {
                    (group, first) = (text, text == name);
                    continue;
                }
                // (a group by its name is its first box)
                _ if std::mem::take(&mut first) => true,
                Piece::Row(r) => r.name == name || !r.key.is_empty() && r.key == name,
                Piece::Slider(s) => s.name == name,
                Piece::Choice { key, .. } | Piece::Tiles { key, .. } => *key == name || group == name,
                _ => false,
            };
            if !is {
                continue;
            }
            self.put((q.y + q.h / 2.0 - GLASS / 2.0).clamp(0.0, sheet.max()));
            self.lit = Some((q.tag, Instant::now()));
            return;
        }
    }

    // ------------------------------------------------------------ time

    /// One turn of the loop. True: it is to be drawn again.
    pub fn tick<A>(&mut self, sheet: &Sheet<A>) -> bool {
        let now = violet::frame::time();
        self.presses = !self.touch.stepped(now).is_empty();
        let mut drawn = self.presses;
        match self.led {
            Some((tag, None)) => self.led = Some((tag, Some(Instant::now()))),
            Some((_, Some(at))) if at.elapsed().as_secs_f32() > LETS_GO || still() => (self.led, drawn) = (None, true),
            _ => {}
        }
        if self.list.moving() {
            self.list.step(now);
            drawn = true;
        }
        let max = sheet.max();
        // the page got shorter than it was scrolled: it goes to its end
        if self.goes.is_none() && self.down.is_none() && !self.list.moving() {
            if self.off() > max + 0.5 && !still() {
                self.goes = Some(Motion::at(self.off()));
            } else {
                self.list.resize(GLASS, max);
            }
        }
        if let Some(m) = &mut self.goes {
            m.aim(max);
            m.advance(now, &GOES, 0.2);
            self.list.set(m.value);
            if !m.moving() {
                self.goes = None;
                self.list.resize(GLASS, max);
            }
            drawn = true;
        }
        if self.lit.is_some_and(|(_, at)| at.elapsed().as_secs_f32() > LIGHTS.1) {
            self.lit = None;
            drawn = true;
        }
        if self.copied.is_some_and(|(_, at)| now.saturating_duration_since(at).as_secs_f32() > COPIED) {
            self.copied = None;
            drawn = true;
        }
        drawn
    }
    /// Every frame is another one.
    pub fn moving(&self) -> bool {
        let l = self.life.borrow();
        self.presses
            || self.list.moving()
            || self.led.is_some_and(|l| l.1.is_some())
            || self.goes.is_some()
            || self.lit.is_some()
            || self.copied.is_some()
            || l.stands.iter().any(|q| !q.rests())
            || l.on.values().chain(l.level.values()).any(Motion::moving)
            || l.sliders.values().any(Slider::moving)
            || l.choices.values().any(Choice::moving)
            || l.sky.as_ref().is_some_and(Sky::moving)
    }

    /// Everything goes where the page has it now, and one frame on its way. `cv`: the glass as it was, before anything of this frame is drawn on it.
    pub fn meet<A>(&self, sheet: &Sheet<A>, cv: &Canvas) {
        let still = still() || AT_ONCE.get();
        let mut life = self.life.borrow_mut();
        let l = &mut *life;
        let (first, now) = (!std::mem::replace(&mut l.laid, true), violet::frame::time());
        let go = |m: &mut Motion, to: f32| if still { m.set(to) } else { m.aim_at(to, now) };
        stand(l, sheet, first || still, (cv, self.list.shown()));
        if first {
            crate::carry::ready();
        }
        l.on.retain(|on, _| sheet.put.iter().any(|q| q.tag == on.0));
        l.level.retain(|tag, _| sheet.put.iter().any(|q| q.tag == *tag));
        let mut turn = |tag: u64, i: usize, on: bool| {
            let to = f32::from(u8::from(on));
            go(l.on.entry((tag, i)).or_insert_with(|| Motion::at(to)), to);
        };
        for q in &sheet.put {
            // (a choice has its own way of going from one to the other)
            for (i, spot) in q.piece.spots(q.h).into_iter().enumerate().filter(|_| !matches!(q.piece, Piece::Choice { .. })) {
                if let Kind::Switch(on) | Kind::One(on) = spot.kind {
                    turn(q.tag, i, on);
                }
            }
            if let Piece::Row(row) = &q.piece {
                turn(q.tag, LIT, row.lit);
            }
        }
        // (what was gone from the page and comes again is at its place at once: it does not go there from where it was when it went)
        if !sheet.put.iter().any(|q| matches!(q.piece, Piece::Sky(_))) {
            l.sky = None;
        }
        for q in &sheet.put {
            match &q.piece {
                Piece::Slider(Slide { key, steps, level, .. }) => l.sliders.entry(key).or_insert_with(|| Slider::new(s::BAR, s::W, *steps, *level)).set(*level),
                Piece::Choice { key, words, chosen, .. } => l.choices.entry(key).or_insert_with(|| Choice::new(s::BAR, s::W, words.len(), *chosen)).set(*chosen),
                Piece::Sky(night) => l.sky.get_or_insert_with(|| Sky::new(night)).meet(night, still),
                Piece::Level { percent } => {
                    let to = percent.map_or(0.0, |p| f32::from(p) / 100.0);
                    go(l.level.entry(q.tag).or_insert_with(|| Motion::at(to)), to);
                }
                Piece::Scene { picture: crate::sheet::Picture::Finger(share), .. } => go(l.level.entry(q.tag).or_insert_with(|| Motion::at(*share)), *share),
                _ => {}
            }
        }
        let dt = l.at.map_or(1.0 / 60.0, |was| now.saturating_duration_since(was).as_secs_f32()).min(0.034);
        for ((_, part), m) in &mut l.on {
            m.advance(now, if *part == LIT { &TURNS } else { &THROWN }, 0.002);
        }
        for m in l.level.values_mut() {
            m.advance(now, &RUNS, 0.0004);
        }
        let mut moves = false;
        for slider in l.sliders.values_mut().filter(|s| s.moving()) {
            slider.step(dt, still).map(fp::feel::haptic);
            moves = true;
        }
        for choice in l.choices.values_mut().filter(|c| c.moving()) {
            choice.step(dt, still);
            moves = true;
        }
        if let Some(sky) = l.sky.as_mut().filter(|s| s.moving()) {
            sky.step(dt);
            moves = true;
        }
        l.at = moves.then_some(now);
        l.drawn = Some((cv.px.as_ptr() as usize, self.list.shown()));
    }

    // ------------------------------------------------------------ how it looks

    /// What it goes softly out of sight under, at its head and at its foot.
    pub fn edges<A>(&self, sheet: &Sheet<A>) -> edges::Page {
        let (off, [bar, low]) = (self.off(), sheet.bar);
        // (the keyboard's own corners are round: the page is gone as far down as one sees past them)
        edges::Page::new().head(s::HEAD, off).foot_to(bar, if low < GLASS { low + TRAY } else { low }, sheet.max() - off).on(s::t().page)
    }
    /// The page at this moment, its ground and the key that leads back with it. `at`: the seconds its signs are at (0: they stand still).
    pub fn draw<A>(&self, cv: &mut Canvas, f: &Typography, sheet: &Sheet<A>, at: f64) {
        self.meet(sheet, cv);
        let soft = self.edges(sheet).under(cv);
        s::ground(cv);
        self.paint(cv, f, sheet, self.off(), at);
        soft.lay(cv);
        if self.back {
            self.draw_back(cv);
        }
    }
    /// The key that leads back, over everything of the page.
    pub fn draw_back(&self, cv: &mut Canvas) {
        s::back(cv, self.touch.of(&On::Back), self.off());
    }
    /// What stands on it, and nothing else, scrolled by `off` (as `meet` left it).
    pub fn paint<A>(&self, cv: &mut Canvas, f: &Typography, sheet: &Sheet<A>, off: f32, at: f64) {
        let life = self.life.borrow();
        let lit = self.lit.map_or((0, 0.0), |(tag, since)| (tag, 1.0 - ((since.elapsed().as_secs_f32() - LIGHTS.0) / (LIGHTS.1 - LIGHTS.0)).clamp(0.0, 1.0)));
        let led = self.led.map_or((0, 0.0), |(tag, since)| (tag, since.map_or(1.0, |at| 1.0 - (at.elapsed().as_secs_f32() / LETS_GO).min(1.0))));
        let past = |tag: u64| {
            let way = |q: &Stand| Some((q.y.value - q.past?).abs() / DARK.0).map(|off| off.min((q.y.value - q.y.target).abs() / DARK.1).min(1.0));
            life.stands.iter().find(|q| q.tag == tag).and_then(way).unwrap_or(0.0)
        };
        let tag = |n: usize| sheet.put[n].tag;
        let pen = Pen {
            f,
            at,
            // (only the first page's signs move, for a moment after it came. On the others they stand: they would begin to as the page comes to rest)
            signs: if self.back { 0.0 } else { at },
            press: &|n, i| if self.touch.alive().next().is_none() { Pressed::default() } else { self.touch.of(&On::Part(tag(n), i)) },
            lit: &|n| [lit, led, (tag(n), past(tag(n)))].iter().filter(|(is, _)| *is == tag(n)).fold(0.0f32, |all, (_, much)| all.max(*much)),
            on: &|n, i, on| life.on.get(&(tag(n), i)).map_or(f32::from(u8::from(on)), |m| m.value),
            level: &|n, to| life.level.get(&tag(n)).map_or(to, |m| m.value),
            copied: &|n| self.copied.filter(|c| c.0 == tag(n)).map(|(_, at)| f64::from(violet::frame::time().saturating_duration_since(at).as_secs_f32() / COPIED) * GLINT),
            slider: &|key| life.sliders.get(key),
            choice: &|key| life.choices.get(key),
            sky: life.sky.as_ref(),
        };
        pen.name(cv, &sheet.name, off);
        // (so far down there is room for what comes and goes: what stays is on its way over its place)
        let (mut free, mut low) = (vec![f32::MAX; life.stands.len()], f32::MAX);
        for (n, q) in life.stands.iter().enumerate().rev() {
            free[n] = low;
            if q.stays() {
                low = low.min(q.y.value - s::seam());
            }
        }
        // what goes lies lowest, then what comes, then what stays, and what goes past others over all of them
        let mut puts = 0..sheet.put.len();
        let all: Vec<(&Stand, f32, Option<usize>)> = life.stands.iter().zip(free).map(|(q, free)| (q, free, if q.gone.is_some() { None } else { puts.next() })).collect();
        let up = fp::px(off) as f32;
        for layer in 0..4 {
            for (q, free, n) in &all {
                let own = if q.gone.is_some() { 0 } else if q.past.is_some() { 3 } else if q.stays() { 2 } else { 1 };
                if own != layer {
                    continue;
                }
                let way = |cut: bool, ground: Color| {
                    // (only what comes or goes gives way to others)
                    let room = if own < 2 { (free - q.y.value).min(q.h) } else { q.h };
                    let (tight, seen) = (cut && room < q.h, if q.there.value >= 1.0 { 1.0 } else { s::seen(q.there.value) });
                    // (a box that comes where others still are is there with its room; its words when they have some)
                    let (seen, on) = if tight && own == 1 { ((seen * 2.5).min(1.0), seen * fp::spring::smoothstep(ROOM.0, ROOM.1, room)) } else { (seen, 1.0) };
                    Way { top: q.y.value * fp::SCALE - up, seen, room: room * fp::SCALE, cut: (tight || cut && q.past.is_some()).then_some(ground), on }
                };
                match (n, &q.gone) {
                    (None, Some(picture)) => carry_taken(cv, q.h, picture, way(true, s::t().tile)),
                    (Some(n), None) if q.rests() || q.h > MOST => pen.rests(cv, sheet, *n, off),
                    (Some(n), None) => {
                        let piece = &sheet.put[*n].piece;
                        let ground = violet::mix(s::t().tile, s::t().down, (pen.lit)(*n).max((pen.press)(*n, 0).tone));
                        carry(cv, q.h, q.was.as_ref().map(|(was, left)| (&was[..], left.value)), way(piece.boxed(), ground), |cv, y| pen.piece(cv, *n, piece, y, q.h));
                    }
                    _ => {}
                }
            }
        }
    }
}

/// Where every piece stands: what is new comes, what is not on the page any more goes, what stays goes to its place, and all of it takes one step. `at_once`: nobody wants to see how.
/// `cv`: the glass as it was, scrolled by `off`.
fn stand<A>(l: &mut Life, sheet: &Sheet<A>, at_once: bool, (cv, off): (&Canvas, f32)) {
    let now = violet::frame::time();
    // (what was drawn here last is there to be taken; on another canvas it is not)
    let here = l.drawn == Some((cv.px.as_ptr() as usize, off));
    let glass = |q: &Stand| if here { taken(cv, q.y.value - off, q.h) } else { Vec::new() };
    let same = l.stands.iter().filter(|q| q.gone.is_none()).map(|q| q.tag).eq(sheet.put.iter().map(|q| q.tag));
    if !same {
        let was = std::mem::take(&mut l.stands);
        let goes_past = past(&was.iter().filter(|q| q.gone.is_none()).map(|q| q.tag).collect::<Vec<_>>(), &sheet.put.iter().map(|q| q.tag).collect::<Vec<_>>());
        // (what goes stays after what it stood after)
        let (mut stays, mut goes, mut after) = (HashMap::new(), Vec::new(), None);
        for mut q in was {
            if sheet.put.iter().any(|p| p.tag == q.tag) && !stays.contains_key(&q.tag) {
                // (one that was going already turns round)
                if q.gone.take().is_none() {
                    after = Some(q.tag);
                }
                if goes_past.contains(&q.tag) {
                    q.past = Some(q.y.value);
                }
                stays.insert(q.tag, q);
            } else if !at_once && q.h > 0.0 {
                if q.gone.is_none() {
                    q.gone = Some(glass(&q));
                    q.y.set(q.y.value);
                    q.there.aim_at(0.0, now);
                }
                goes.push((after, q));
            }
        }
        for p in &sheet.put {
            l.stands.push(stays.remove(&p.tag).unwrap_or_else(|| Stand { says: p.says, ..Stand::at(p.y, p.h, p.tag, if at_once { 1.0 } else { 0.0 }) }));
        }
        for (after, q) in goes.into_iter().rev() {
            let at = after.and_then(|tag| l.stands.iter().position(|q| q.tag == tag && q.gone.is_none())).map_or(0, |n| n + 1);
            l.stands.insert(at, q);
        }
    }
    for (q, p) in l.stands.iter_mut().filter(|q| q.gone.is_none()).zip(&sheet.put) {
        if q.says != p.says && !at_once && q.there.value > 0.0 {
            q.was = Some((glass(q), Motion::at(1.0))).filter(|w| !w.0.is_empty());
            q.was.iter_mut().for_each(|w| w.1.aim_at(0.0, now));
        }
        (q.says, q.h) = (p.says, p.h);
        if at_once {
            *q = Stand { says: p.says, ..Stand::at(p.y, p.h, p.tag, 1.0) };
        } else {
            // (what is on its way already goes on from where it is in this picture, not in the next: it never stands still)
            q.y.aim_at(p.y, now);
            q.there.aim_at(1.0, now);
        }
    }
    for q in &mut l.stands {
        q.y.advance(now, &GOES, 0.02);
        q.there.advance(now, if q.gone.is_some() { &LEAVES } else { &COMES }, 0.004);
        if let Some((_, left)) = &mut q.was {
            left.advance(now, &SAYS, 0.004);
        }
        q.was = q.was.take().filter(|w| w.1.moving());
        q.past = q.past.filter(|_| q.y.moving());
    }
    l.stands.retain(|q| q.gone.is_none() || !at_once && q.there.moving());
}
/// Which of those that are in both lists go past the others: all but the most that are in the same order in both.
fn past(was: &[u64], is: &[u64]) -> Vec<u64> {
    let kept: Vec<(u64, usize)> = is.iter().filter_map(|tag| Some((*tag, was.iter().position(|t| t == tag)?))).collect();
    if kept.windows(2).all(|w| w[0].1 < w[1].1) {
        return Vec::new();
    }
    // (for each, how many in order end with it, and which comes before it)
    let mut best: Vec<(usize, Option<usize>)> = Vec::new();
    for (n, (_, at)) in kept.iter().enumerate() {
        let before = (0..n).filter(|&m| kept[m].1 < *at).max_by_key(|&m| best[m].0);
        best.push((before.map_or(1, |m| best[m].0 + 1), before));
    }
    let mut next = (0..kept.len()).max_by_key(|&n| best[n].0);
    let mut order = Vec::new();
    while let Some(n) = next {
        order.push(n);
        next = best[n].1;
    }
    (0..kept.len()).filter(|n| !order.contains(n)).map(|n| kept[n].0).collect()
}

#[cfg(test)]
#[path = "leaf_tests.rs"]
mod tests;
