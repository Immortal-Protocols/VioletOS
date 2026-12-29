//! Time Machine as one sees it and goes through it (840 of the canvas, companion/mac/taste/os-store/v23): the phone as it was, whole and in front, the states before that close behind it, of each only the
//! head to be seen; and under them a wheel, a line for each: what it is called, and when it began. One value (`at`) moves all of it.
//!
//! **A finger has what it touches, one to one.** Pulled down the phone in front goes down and out at the foot of its field, and the one behind it comes to its place; pulled up it is back. The wheel turns as
//! far as a finger on it goes. Let go it runs on as a list does, through several where it was thrown, is felt at each and comes to rest on one. Under a finger all of it is in every picture where that was at the
//! picture's own moment, as a list is (violet::faceplate::scroll).
//!
//! **One comes in through the black**: the page goes, the phones rise by a few points and get their light; by the key back it is the same backwards, and a finger that goes across swipes it back as any other page
//! (turns.rs). Going back to a state for which nothing has to be built, the phone in front grows until it is the glass, and that is the phone now (`fills`).
//!
//! No word on it is ever drawn between two pixels: the wheel's are written once, where they stand in its middle, and carried (violet::faceplate::carried).
//!
//! (The owner, 27 December, of the one before, whose phones ran away into the dark under a large time and had a light on what was new: "there is weird glow and the phones are very far apart, that was better in the
//! previous version … the Time Machine we had before was better looking".)
use super::Time;
use crate::app::{App, Hit};
use crate::job::{Job, State};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};
use violet::{
    device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP},
    faceplate::{
        self as fp,
        back::{touch_time, LOOKS_BACK},
        carried::Mask,
        dark::{BOX, SECOND, WHITE, WORDS},
        spring::{rubberband, smoothstep, spring, Motion, Tracker, RESTS},
        studio as st,
        tokens::{gesture, Spring},
        touch::{Pressed, Touch},
        Style, Typography, SCALE,
    },
    shop::{
        arrival::{Arrival, Goal},
        depth::{self, Phones, Seen, Stand},
        page,
        parts::{self as p, Says},
        pics,
        turn,
        worn::Form,
    },
    Canvas, Rect,
};

/// Where the screen of the phone in front begins.
const TOP: f32 = 160.0;
/// Between these the phones are seen. One that goes down goes into the dark at the foot of that, over so many points.
const FIELD: [f32; 2] = [98.0, 542.0];
const DARK: f32 = 58.0;
/// The wheel: the middle of the line that is chosen, the box round it, how far the words are from its ends, and how far from the middle the last of a line is seen.
const MID: f32 = 608.0;
const PLATE: f32 = 56.0;
const IN: f32 = st::IN;
const REACH: f32 = 84.0;
const KEY: f32 = 800.0 - st::FOOT_BOTTOM - st::KEY_H;
/// Where the round key is that leads to all that is on the phone.
const ALL_X: f32 = 304.0;
/// So many points of a finger's way are one state: on the phones, down for an older one, as far as the one in front goes until it is out of sight; and on the wheel, up, from one line to the next.
const PULL: f32 = 388.0;
const STOP: f32 = 48.0;
/// Past the newest and the oldest it gives, and never by more than this (points).
const GIVES: f32 = 36.0;
/// Let go it would run on for as much as it does in this time (seconds) at the speed it has: where that ends is the state it comes to rest on.
const RUNS: f32 = 0.26;
/// It is never faster than so many states a second.
const MOST: f32 = 40.0;
/// So much more across than up or down is no finger that turns.
const LEVEL: f32 = 1.6;
/// It comes in and goes in this time; before that share of the way it is the page one sees, after it Time Machine; and so far (points) the phones rise.
const ENTERS: Spring = spring(0.40, 1.0);
const TURNS: f32 = 0.42;
/// The one gives way to the other while so much of it is left: there is no picture that is only black.
const HINT: f32 = 0.12;
const RISE: f32 = 14.0;
const FILLS: Spring = spring(0.62, 1.0);
/// So long after its yes the box that asks has left the page clear again: the page out of focus is kept as it stood when the box came, and a phone that grew before that had another picture of itself over it.
const FALLS: Duration = Duration::from_millis(280);

/// So far over the first phone the one `d` places behind it begins: 20 points, then 18 more, then 16.
fn over(d: f32) -> f32 {
    21.0 * d - d * d
}
/// How much light it has. A fifth one has none, and one that goes down is gone before the next one stands in its place.
fn light(d: f32) -> f32 {
    if d <= 0.0 { 1.0 - smoothstep(0.74, 0.94, -d) } else { 0.62f32.powf(d) * (1.0 - smoothstep(3.0, 4.0, d)) }
}
/// From where to where down the glass it goes into the dark: at rest from right under it (and so where it is pulled `past` the oldest), on its way down soon from higher up.
fn foot(d: f32, past: f32) -> [f32; 2] {
    let from = FIELD[1] - 26.0 - (DARK - 26.0) * smoothstep(0.0, 0.14, -d);
    [from + past.max(0.0), FIELD[1] + past.max(0.0)]
}
/// How the line `d` places from the chosen one lies on the wheel: how far under the middle, how large, how much of it is there. (Where it rests none of the three is on its way to anything.)
fn lies(d: f32) -> (f32, f32, f32) {
    let far = d.abs();
    let there = if far < 1.0 { 1.0 - 0.42 * smoothstep(0.0, 1.0, far) } else { 0.58 * (1.0 - smoothstep(1.0, 1.7, far)) };
    ((d * 0.42).sin() * STOP / 0.42, 1.0 - 0.06 * smoothstep(0.0, 1.0, far), there)
}
/// How it comes to rest `far` states on, with so much `speed` (states a second) towards there. Thrown it only gets slower, but for the last of a short way, which is quick; and it never goes past its place.
fn ride(far: f32, speed: f32) -> Spring {
    use std::f32::consts::{PI, TAU};
    let (soon, late) = (0.44, (0.5 + 0.12 * far).min(1.0));
    let runs = if speed > 0.0 { (PI * far / speed).clamp(soon, late).min(TAU * far / speed) } else { (0.36 + 0.1 * far).min(late) };
    spring(runs.max(0.12), 1.0)
}
/// Where it comes to rest, let go of `at` that place at so much `speed` (states a second): where a list would run on to. Faster than `flick` it goes on by one at least.
fn rests_on(at: f32, speed: f32, flick: f32) -> f32 {
    let to = (at + speed * RUNS).round();
    if speed > flick { to.max(at.floor() + 1.0) } else if speed < -flick { to.min(at.ceil() - 1.0) } else { to }
}
/// The finger's way that is drawn as `s` points past an end.
fn unband(s: f32) -> f32 {
    let s = s.min(GIVES * 0.98);
    s * GIVES / (gesture::RUBBER_BAND * (GIVES - s))
}

/// A finger on the phones, or on the wheel.
struct Drag {
    from: (f32, f32),
    wheel: bool,
    /// Where it stood when the finger came down, as the finger counts (`raw`).
    raw: f32,
    /// The height from which on it turns with the finger, and since when. None: that may still be a tap, or go across.
    turns: Option<(f32, u64)>,
    /// The finger's way: its height, and how far across.
    trail: Tracker,
    /// The last picture that showed it, and where; and whether the finger rested in that.
    seen: Option<(Instant, f32)>,
    rests: bool,
}
impl Drag {
    /// So many points of its way are one state.
    fn unit(&self) -> f32 {
        if self.wheel { -STOP } else { PULL }
    }
}

pub struct View {
    /// Which state is in front (a fraction between two): one value for the phones and the wheel. Past the newest and the oldest it counts lines of the wheel. And how it goes on by itself.
    at: Motion,
    ride: Spring,
    /// The state that is meant, as it was felt last.
    felt: usize,
    /// How far one has come in; and how far the phone in front has grown to the glass, for what is put on then.
    enter: Motion,
    fills: Motion,
    puts: Option<Vec<Form>>,
    /// Since when the question falls after which that begins.
    falls: Option<Instant>,
    drag: Option<Drag>,
    phones: Phones,
    /// The lines of the wheel, each written once.
    lines: RefCell<Vec<Rc<Line>>>,
    /// Whether the key at the foot said that this is now when all of the page was drawn last.
    foot: Cell<bool>,
}
impl Default for View {
    fn default() -> View {
        let rest = Motion::at;
        View { at: rest(0.0), ride: ride(1.0, 0.0), felt: 0, enter: rest(1.0), fills: rest(0.0), puts: None, falls: None, drag: None, phones: Phones::default(), lines: RefCell::default(), foot: Cell::default() }
    }
}

impl Time {
    /// The page opens at moment `n`, at once.
    pub fn start(&mut self, n: usize) {
        let (phones, lines, n) = (std::mem::take(&mut self.view.phones), self.view.lines.take(), n.min(self.moments.len().saturating_sub(1)));
        self.view = View { at: Motion::at(n as f32), felt: n, phones, lines: lines.into(), ..View::default() };
        self.ask = None;
    }
    /// The state that is meant: the one it is nearest to. (A finger that rests half way between two trembles: it is another one only a little past the middle.)
    pub fn chosen(&self) -> usize {
        let (at, felt) = (self.place().0, self.view.felt);
        if (at - felt as f32).abs() <= 0.53 { felt } else { at.round() as usize }
    }
    fn end(&self) -> f32 {
        self.moments.len().saturating_sub(1) as f32
    }
    /// Which state is in front, a fraction between two; and how far (points down) all of it is pulled past the newest or the oldest.
    fn place(&self) -> (f32, f32) {
        let at = self.view.at.value.clamp(0.0, self.end());
        (at, (self.view.at.value - at) * STOP)
    }

    // ------------------------------------------------------------ movement

    /// Whether the next frame is another one. (A finger that rests on it wants none before it moves.)
    pub fn moving(&self) -> bool {
        let v = &self.view;
        let goes = v.drag.as_ref().map_or(v.at.moving(), |d| d.turns.is_some() && !d.rests && d.trail.last().is_some_and(|t| touch_time(Instant::now()) < t + 2 * RESTS));
        goes || self.ask.as_ref().is_some_and(|a| self.asks || a.moving()) || v.enter.moving() || v.fills.moving() || v.falls.is_some()
    }
    /// A finger turns it: it is drawn when a frame is due and not for every touch.
    pub fn held(&self) -> bool {
        self.view.drag.as_ref().is_some_and(|d| d.turns.is_some())
    }
    /// The page it was opened from goes, or comes again, or the phone in front grows to the glass.
    pub fn through(&self) -> bool {
        let v = &self.view;
        v.enter.value.min(v.enter.target) < 1.0 || v.fills.value.max(v.fills.target) > 0.0
    }
    /// How much is seen of the page it was opened from, and of this one: never of both.
    pub fn seen_of(&self) -> [f32; 2] {
        let way = self.view.enter.value;
        let seen = |share: f32| HINT + (1.0 - HINT) * share;
        if way < TURNS { [seen(1.0 - smoothstep(0.0, TURNS, way)), 0.0] } else { [0.0, seen(smoothstep(TURNS, 1.0, way))] }
    }
    /// All but all of it is there: a finger may swipe it back.
    pub fn is_in(&self) -> bool {
        self.view.enter.target == 1.0 && self.view.enter.value > 0.98 && self.view.fills.value == 0.0
    }
    /// The page that comes out of the black is not there yet for a finger that taps.
    pub fn early(&self) -> bool {
        self.view.enter.value > TURNS * 0.6
    }

    pub fn advance(&mut self, now: Instant) {
        if let Some(ask) = &mut self.ask {
            self.asks = ask.step(now);
            if ask.gone() {
                self.ask = None;
            }
        }
        self.follow(now);
        let v = &mut self.view;
        if v.drag.is_none() {
            // (so close that its last step is no part of a pixel anybody sees)
            v.at.advance(now, &v.ride, 0.00003);
        }
        v.enter.advance(now, &ENTERS, 0.0005);
        if v.falls.is_some_and(|since| now.saturating_duration_since(since) >= FALLS) {
            v.falls = None;
            v.fills.aim_at(1.0, now);
        }
        v.fills.advance(now, &FILLS, 0.0002);
        // (each state that goes by is felt)
        let n = self.chosen();
        if std::mem::replace(&mut self.view.felt, n) != n {
            fp::feel::haptic("tick");
        }
    }
    /// Under a finger it is where that was at the moment of this picture (violet::faceplate::spring `was_at`).
    fn follow(&mut self, now: Instant) {
        let Some(mut d) = self.view.drag.take() else { return };
        if let Some((from, since)) = d.turns {
            let t = touch_time(now).saturating_sub(LOOKS_BACK);
            if let Some((y, _)) = d.trail.at(t) {
                // (as long as it was not clear that it turns, it stood)
                let y = if t < since && (y - d.from.1).abs() < (from - d.from.1).abs() { from } else { y };
                let at = self.under(&d, y);
                self.view.at.set(at);
                d.rests = d.trail.last().is_none_or(|last| t > last + RESTS);
                d.seen = Some((now, at));
            }
        }
        self.view.drag = Some(d);
    }
    /// Where a finger at that height has it.
    fn under(&self, d: &Drag, y: f32) -> f32 {
        let at = d.raw + (y - d.turns.map_or(y, |t| t.0)) / d.unit();
        let past = (at - at.clamp(0.0, self.end())) * d.unit().abs();
        at.clamp(0.0, self.end()) + rubberband(past, GIVES) / STOP
    }
    /// The same the other way round: how a finger counts where it stands now.
    fn raw(&self, wheel: bool) -> f32 {
        let (at, past) = self.place();
        at + unband(past.abs()).copysign(past) / if wheel { STOP } else { PULL }
    }
    /// On to a state at so many states a second, from where it was seen last.
    fn go(&mut self, to: f32, speed: f32, since: Instant) {
        let (v, to) = (&mut self.view, to.clamp(0.0, self.moments.len().saturating_sub(1) as f32));
        let way = to - v.at.value;
        v.ride = ride(way.abs(), speed * way.signum());
        v.at.set(v.at.value);
        v.at.velocity = speed;
        v.at.aim_at(to, since);
    }
    fn to_nearest(&mut self) {
        self.go(self.view.at.value.round(), 0.0, violet::frame::time());
    }
    /// To what is there now; what was newest until a moment ago is where it was.
    pub(super) fn rides_on(&mut self) {
        let at = (self.view.at.value + 1.0).min(self.end());
        self.view.at.set(at);
        self.view.felt = at.round() as usize;
        self.ride();
    }
    pub fn ride(&mut self) {
        self.go(0.0, 0.0, violet::frame::time());
    }

    /// The page it is opened from goes, and this one comes. (`still`: whoever wants nothing to move has it at once.)
    pub fn enters(&mut self, still: bool) {
        self.view.enter.set(if still { 1.0 } else { 0.0 });
        self.view.enter.aim(1.0);
    }
    /// The same backwards.
    pub fn leaves(&mut self, still: bool) {
        self.cancel();
        if still {
            return self.start(0);
        }
        self.view.enter.aim(0.0);
    }
    /// It is gone: nothing of it is seen any more.
    pub fn left(&self) -> bool {
        self.view.enter.target == 0.0 && !self.view.enter.moving()
    }

    /// The phone in front grows to the glass, as soon as the question that falls leaves it clear; then `forms` are put on.
    pub fn becomes_the_glass(&mut self, forms: Vec<Form>, still: bool) {
        self.view.puts = Some(forms);
        self.view.falls = (!still).then_some(violet::frame::time());
        if still {
            self.view.fills.set(1.0);
        }
    }
    /// It is: that is the phone now. Once.
    pub fn filled(&mut self) -> Option<Vec<Form>> {
        if self.view.falls.is_some() || self.view.fills.moving() { None } else { self.view.puts.take() }
    }
    /// What was put on is the newest state, and the one that fills the glass.
    pub fn is_now(&mut self) {
        self.view.at.set(0.0);
        self.view.felt = 0;
    }
    /// Time Machine is seen again: whatever was on its way when it went is there.
    pub fn seen(&mut self) {
        self.view.fills.set(0.0);
        self.view.enter.set(1.0);
    }
    /// Home did not come: back to Time Machine, where that is the newest state now.
    pub fn comes_out(&mut self) {
        self.view.fills.aim(0.0);
    }

    // ------------------------------------------------------------ a finger

    /// Whether what lies there is turned by a finger, and whether that is the wheel. (Where a key is it is that key's.)
    fn grip(y: f32) -> Option<bool> {
        if (MID - REACH..MID + REACH).contains(&y) { Some(true) } else { (FIELD[0]..MID - REACH).contains(&y).then_some(false) }
    }
    /// True: the touch is the phones' or the wheel's.
    pub fn touch(&mut self, kind: u16, x: f32, y: f32, t_us: u64) -> bool {
        match kind {
            TOUCH_DOWN => {
                if self.ask.is_some() || self.view.puts.is_some() || self.view.fills.value > 0.0 {
                    return false;
                }
                let Some(wheel) = Self::grip(y) else { return false };
                // (caught on its way it is under the finger at once, and that touch only stops it)
                let caught = self.view.at.moving();
                let mut d = Drag { from: (x, y), wheel, raw: self.raw(wheel), turns: caught.then_some((y, t_us)), trail: Tracker::default(), seen: None, rests: true };
                d.trail.start(t_us, y, x);
                self.view.at.set(self.view.at.value);
                self.view.drag = Some(d);
                true
            }
            TOUCH_MOVE => {
                let Some(mut d) = self.view.drag.take() else { return false };
                d.trail.add(t_us, y, x);
                let (dx, dy) = (x - d.from.0, y - d.from.1);
                if d.turns.is_none() && dx.hypot(dy) > gesture::SLOP && dx.abs() <= dy.abs() * LEVEL {
                    // (from here on one to one: it does not jump as it begins)
                    d.turns = Some((d.from.1 + dy.signum() * dy.abs().min(gesture::SLOP), t_us));
                }
                if d.turns.is_some() {
                    self.view.at.set(self.under(&d, y));
                    d.rests = false;
                }
                self.view.drag = Some(d);
                true
            }
            TOUCH_UP => {
                let Some(mut d) = self.view.drag.take() else { return false };
                d.trail.add(t_us, y, x);
                self.let_go(d);
                true
            }
            _ => false,
        }
    }
    fn let_go(&mut self, d: Drag) {
        let (x, y) = d.from;
        let stayed = d.trail.at(u64::MAX).is_none_or(|(y1, x1)| (x1 - x).hypot(y1 - y) <= gesture::SLOP);
        if d.turns.is_none() {
            // a line of the wheel, or what looks out over the phone in front
            let by = if !stayed { 0.0 } else if d.wheel { ((y - MID) / lies(1.0).0).round() } else if y < TOP - 6.0 { 1.0 } else { 0.0 };
            return self.go(self.view.at.value.round() + by, 0.0, violet::frame::time());
        }
        let (since, at) = d.seen.unwrap_or((violet::frame::time(), self.view.at.value));
        self.view.at.set(at);
        // (one that was only stopped has no speed, and none past the newest and the oldest)
        let goes = !stayed && self.place().1 == 0.0;
        let speed = if goes { (d.trail.lifts_at().unwrap_or(d.trail.velocity().0) / d.unit()).clamp(-MOST, MOST) } else { 0.0 };
        self.go(rests_on(at, speed, gesture::FLICK_VELOCITY / d.unit().abs()), speed, since);
    }
    pub fn cancel(&mut self) {
        if self.view.drag.take().is_some() {
            self.to_nearest();
        }
    }

    // ------------------------------------------------------------ keys

    /// What of the page has to be drawn again after it was turned; None: all of it.
    pub fn part(&self) -> Option<Rect> {
        let same = self.ask.is_none() && !self.through() && self.view.foot.get() == (self.chosen() == 0);
        same.then(|| st::rect(0.0, FIELD[0], 360.0, MID + REACH - FIELD[0]))
    }

    /// What the key at the foot is to be. (On this black page it is the white one.)
    pub fn goal(&self, job: &Job) -> Goal {
        let word = match job.how.as_str() {
            "back" => "Going back",
            "remove" => "Removing",
            _ => "Installing",
        };
        let ours = job.how == "back";
        match job.state {
            State::Asked | State::Working if job.how != "publish" => Goal::Comes(Says::word(word), job.share()),
            State::Allow if job.how != "publish" => Goal::Lands(Says::word(crate::app::ALLOW)),
            State::Restart => Goal::Key(Says::icon("Restart", "turn")),
            State::Leaving => Goal::Off(Says::word("Restarting")),
            _ if job.going() => Goal::Off(Says::word("One at a time")),
            _ if self.chosen() == 0 => Goal::Off(Says::word("This is now")),
            _ => job.key(ours, Says::icon("Go back to this", "undo")),
        }
    }
    /// Where a key of this page is.
    pub fn place_of(&self, hit: Hit) -> Option<[f32; 4]> {
        match hit {
            Hit::Back => Some([p::X, p::DISC_Y, 44.0, 44.0]),
            Hit::Had => Some([ALL_X, p::DISC_Y, 44.0, 44.0]),
            Hit::Go => Some([p::X, KEY, p::W, st::KEY_H]),
            _ => None,
        }
    }
    /// Where on the page something is another than in the frame before, or a key is under a finger; None: a question is up, all of it.
    pub fn rooms(&self, press: &Touch<Hit>, key: Option<&Arrival>) -> Option<Vec<Rect>> {
        if self.ask.is_some() || self.through() {
            return None;
        }
        let mut out: Vec<Rect> = [Hit::Back, Hit::Had].into_iter().filter(|h| !press.of(h).rests()).filter_map(|h| self.place_of(h)).map(page::room).collect();
        if !press.of(&Hit::Go).rests() || key.is_some_and(Arrival::changed) {
            out.push(page::room([p::X, KEY, p::W, st::KEY_H]));
        }
        if key.is_some_and(|k| k.focus().moves) {
            out.push(st::rect(0.0, FIELD[0], 360.0, FIELD[1] - FIELD[0]));
        }
        Some(out)
    }
    /// What lies under a finger, apart from the phones and the wheel.
    pub fn hit(&self, job: &Job, x: f32, y: f32) -> Option<Hit> {
        for (left, hit) in [(p::X, Hit::Back), (ALL_X, Hit::Had)] {
            if (x - left - 22.0).hypot(y - p::DISC_Y - 22.0) < 28.0 {
                return Some(hit);
            }
        }
        let key = (KEY..KEY + st::KEY_H).contains(&y) && (job.state == State::Restart || (job.state != State::Leaving && !job.going() && self.chosen() > 0));
        key.then_some(Hit::Go)
    }

    // ------------------------------------------------------------ made ahead

    /// The phones that may be seen soon, by their pictures, the newest first: they are made beside the loop. `at_once`: a page opens on them.
    pub fn near(&mut self, names: &[String], pics: &std::collections::HashMap<String, pics::Picture>, at_once: bool) {
        self.view.phones.near(names, pics);
        if at_once {
            self.view.phones.finish();
        }
    }
    pub fn may_fill(&mut self, name: &str, pics: &std::collections::HashMap<String, pics::Picture>) {
        self.view.phones.may_fill(name, pics);
    }
    /// One of them came.
    pub fn came(&mut self) -> bool {
        self.view.phones.poll()
    }
    /// The lines of the wheel round the one in front are written where nobody waits for them, one at a time. True: there was one.
    pub fn write(&self, f: &Typography, app: &App) -> bool {
        let n = self.chosen();
        let had = self.view.lines.borrow().len();
        (n..n + 8).chain(n.saturating_sub(3)..n).filter(|i| *i < self.moments.len()).any(|i| {
            self.line_of(f, app, i);
            self.view.lines.borrow().len() != had
        })
    }

    /// What is said here is drawn once where nobody sees it (on `cv`), the `n`th of so many parts a turn: so none of its signs and shapes is worked out as it opens. (In one go it took the Moto G
    /// Play 163 ms, while the store itself was still opening; 27 December.)
    pub const PARTS: usize = 5;
    pub fn rehearse(&self, cv: &mut Canvas, f: &Typography, n: usize) {
        cv.in_the_dark(false);
        let rest = Pressed::default;
        match n {
            0 => p::disc(cv, p::X, p::DISC_Y, "left", rest(), true),
            1 => p::disc(cv, ALL_X, p::DISC_Y, "screen", rest(), true),
            2 => Self::plate(cv),
            n => {
                let goal = if n == 3 { Goal::Off(Says::word("This is now")) } else { Goal::Key(Says::icon("Go back to this", "undo")) };
                Arrival::new(&goal).night().draw(cv, f, [p::X, KEY, p::W], rest(), 0.0);
            }
        }
    }

    // ------------------------------------------------------------ drawing

    /// How a phone `d` places behind the first one stands; less than 0: it is on its way down, as far as a finger has pulled it.
    fn stand(&self, d: f32) -> Stand {
        let rise = RISE * (1.0 - self.seen_of()[1]);
        let from = TOP + rise + self.place().1;
        if d < 0.0 { Stand { cx: 180.0, top: from - d * PULL, k: 1.0 } } else { Stand { cx: 180.0, top: from - over(d), k: depth::size(d) } }
    }
    /// Where the phone in front stands.
    fn front(&self) -> Stand {
        self.stand(self.chosen() as f32 - self.place().0)
    }

    /// This page, and what is on its way over it.
    pub fn draw(&self, cv: &mut Canvas, f: &Typography, app: &App, key: &Arrival, pressed: &dyn Fn(Hit) -> Pressed) {
        let out = self.view.fills.value;
        // (after a yes nothing but that phone comes out from behind the box: the rest goes with the box, as far as that is down)
        let there = self.stays() * (1.0 - smoothstep(0.0, 0.35, out));
        // (the phone that grows to the glass: how it stands, and Home as large as that, as soon as there is a picture of it)
        let grows = (out > 0.0).then(|| self.front().toward_glass(out));
        let whole = self.moments.get(self.chosen()).and_then(|m| self.view.phones.whole(&app.home_of(m))).filter(|_| out > 0.0).map(|px| (px, smoothstep(0.0, 0.5, out)));
        let covers = grows.filter(|_| whole.is_some_and(|w| w.1 >= 1.0)).map(Stand::screen);
        depth::black(cv, covers);
        self.stage(cv, app, key.focus().blur, grows);
        if there > 0.0 {
            p::mid(cv, f, p::title(), "Time Machine", 180.0, p::NAME_Y, WORDS);
            p::disc(cv, p::X, p::DISC_Y, "left", pressed(Hit::Back), true);
            p::disc(cv, ALL_X, p::DISC_Y, "screen", pressed(Hit::Had), true);
            self.wheel(cv, f, app);
            key.draw(cv, f, [p::X, KEY, p::W], pressed(Hit::Go), 0.0);
            for (top, end) in [(0.0, FIELD[0]), (MID - REACH, 800.0)].into_iter().filter(|_| there < 1.0) {
                depth::darker(cv, st::rect(0.0, top, 360.0, end - top), 1.0 - there);
            }
        }
        if let Some(stand) = grows {
            if let Some(what) = self.moments.get(self.chosen()).and_then(|m| self.view.phones.get(&app.picture_of(m))) {
                depth::phone(cv, what, stand, Seen { front: covers, ..Seen::default() });
            }
            if let Some((px, over)) = whole {
                depth::page(cv, px, stand, over);
            }
        }
        cv.round_rect_alpha(st::rect(156.0, 794.0, 48.0, 2.0), SCALE, WHITE, 0.3);
        self.view.foot.set(self.chosen() == 0);
        if let Some(ask) = &self.ask {
            ask.draw(cv, f);
        }
    }
    /// How much is left of all but the phone that is put on, once there was a yes to it.
    fn stays(&self) -> f32 {
        if self.view.puts.is_none() { 1.0 } else { self.ask.as_ref().map_or(0.0, |a| (a.veil() / fp::ask::VEIL.1).clamp(0.0, 1.0)) }
    }
    /// The page it was opened from goes into the black and this one comes out of it, or the other way round.
    pub fn from_page(&self, cv: &mut Canvas, page: &Canvas) {
        turn::through(cv, page, self.seen_of(), violet::H, &[]);
    }

    /// The phones, those behind first; not the one that grows to the glass (`grows`). The one the phone goes back to is `blur` out of focus as long as that is on its way, wherever the wheel has it meanwhile.
    fn stage(&self, cv: &mut Canvas, app: &App, blur: f32, grows: Option<Stand>) {
        let was = cv.clip();
        cv.set_clip(was.intersect(st::rect(0.0, FIELD[0], 360.0, FIELD[1] - FIELD[0])));
        let (at, but, goes) = (self.place().0, grows.map(|_| self.chosen()), self.view.puts.is_some().then(|| self.stays()));
        let from = (at - 0.999).ceil().max(0.0) as usize;
        let share = |i: usize| match goes { None => 1.0 - self.view.fills.value, Some(_) if i == self.chosen() => 1.0, Some(left) => left * (1.0 - self.view.fills.value) };
        for i in (from..self.moments.len().min(from + 6)).rev().filter(|i| Some(*i) != but) {
            let (m, d) = (&self.moments[i], i as f32 - at);
            let (stand, light) = (self.stand(d), light(d) * share(i));
            if light <= 0.0 {
                continue;
            }
            let front = (i > from).then(|| if Some(i - 1) == but { grows.unwrap_or(stand) } else { self.stand(d - 1.0) }.whole());
            if blur > 0.0 && app.job.how == "back" && app.job.about == m.at.to_string() && d.abs() < 1.0 {
                pics::moving(cv, app.pics.get(&app.picture_of(m)), stand.cx, stand.top, depth::WIDE, stand.k, 1.0 - light, None, blur);
            } else if let Some(what) = self.view.phones.get(&app.picture_of(m)) {
                depth::phone(cv, what, stand, Seen { light, front, foot: foot(d, self.place().1) });
            }
        }
        cv.set_clip(was);
    }

    /// The wheel: in the box in its middle the state in front, over and under it the ones beside it, a little smaller and paler.
    fn wheel(&self, cv: &mut Canvas, f: &Typography, app: &App) {
        Self::plate(cv);
        let at = self.view.at.value;
        for i in 0..self.moments.len() {
            let (y, k, there) = lies(i as f32 - at);
            if (i as f32 - at).abs() < 1.7 && there > 0.0 {
                self.line_of(f, app, i).lay(cv, y, k, there);
            }
        }
    }
    fn plate(cv: &mut Canvas) {
        cv.round_rect(st::rect(p::X, MID - PLATE / 2.0, p::W, PLATE), PLATE / 2.0 * SCALE, BOX);
    }
    fn line_of(&self, f: &Typography, app: &App, i: usize) -> Rc<Line> {
        let (called, when) = (self.called(i), app.when(i, &self.moments[i]));
        let mut all = self.view.lines.borrow_mut();
        if let Some(l) = all.iter().find(|l| l.called == called && l.when == when) {
            return l.clone();
        }
        if all.len() >= 24 {
            all.remove(0);
        }
        let new = Rc::new(Line::write(f, called, when));
        all.push(new.clone());
        new
    }
}

/// A line of the wheel, its words written once as they stand in the middle of it, and carried from there. A name is never cut: the day gives way first, then it is said smaller, and several that have no room are
/// counted.
struct Line {
    called: [String; 2],
    when: String,
    words: [Mask; 2],
}
impl Line {
    const ROOM: f32 = p::W - 2.0 * IN;

    fn write(f: &Typography, called: [String; 2], when: String) -> Line {
        let (style, name, day) = Self::fits(f, &called, &when);
        let line = |style: Style, words: &str, x: f32, top: f32| {
            let room = fp::bounds(x - 2.0, top - 2.0, f.width(style, words) + 4.0, style.line + 4.0);
            Mask::of(room, |cv, dx, dy| f.label(cv, style, words, x + dx as f32 / SCALE, top + dy as f32 / SCALE, WHITE))
        };
        let small = p::body();
        let right = fp::snap(p::X + p::W - IN - f.width(small, &day));
        // (both on one line: the letters of the name stand lower in their own)
        let words = [line(style, &name, p::X + IN, MID - style.line / 2.0), line(small, &day, right, MID - small.line / 2.0 + if style.size > small.size { 1.0 } else { 0.0 })];
        Line { called, when, words }
    }
    /// What of it has room beside each other: how large the name is said, the name, and the day.
    fn fits(f: &Typography, called: &[String; 2], when: &str) -> (Style, String, String) {
        let days = [when, when.split_once(' ').filter(|(day, _)| *day == "Yesterday").map_or("", |(day, _)| day)];
        let room = |day: &str| Self::ROOM - if day.is_empty() { 0.0 } else { f.width(p::body(), day) + 16.0 };
        for name in called.iter().filter(|n| !n.is_empty()) {
            for style in [p::title(), p::body()] {
                if let Some(day) = days.iter().filter(|d| !d.is_empty()).find(|d| f.width(style, name) <= room(d)) {
                    return (style, name.clone(), day.to_string());
                }
            }
        }
        (p::body(), f.fit(p::body(), &called[0], Self::ROOM), String::new())
    }
    /// `y` under the wheel's middle, `k` as large, so much of it there.
    fn lay(&self, cv: &mut Canvas, y: f32, k: f32, there: f32) {
        for (words, ink) in self.words.iter().zip([WORDS, SECOND]) {
            words.lay_sized(cv, [180.0 * SCALE, MID * SCALE], k, [0.0, y * SCALE], there, ink);
        }
    }
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
