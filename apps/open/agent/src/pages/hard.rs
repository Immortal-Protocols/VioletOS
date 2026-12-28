//! How hard she thinks: the slider under the name of the model that answers, in the list of them. (811; 28 December, the owner: "In the list, under its model: this is really good." Before that it was a key of its
//! own in her field, which opened under the finger.)
//!
//! What is full is white from its left end, with the level's word in it; the rest is as grey as a key, with a small dot for each level further on. It is there for as long as the list is, and nothing has to be
//! opened: down, along, let go is one movement.
//!
//! - Its end goes with the finger, one to one on the whole and held a little where a level is. The word is always the level one gets by letting go; it changes where it stands, by getting clear, and each is felt
//!   once. A touch on a level goes there.
//! - **It has the weight of our sliders** (violet::faceplate::slider, whose numbers these are; that one knows no word in what is full, and no place that holds): past its ends it gives, longer and thinner, and let
//!   go it goes to its level with one small swing.
//! - The word is drawn once and carried by the left edge of the box, so where it comes to rest it is what is drawn there: nothing jumps in the last picture.
//! - While the list is open her ring on the page thinks that hard (`View::thinks_hard`).
//! - A finger that goes up or down from it, before it has pulled anything, has the list.
//!
//! Another model that is touched opens its row while the one before closes, on one spring (`Rooms`): each of the two has its own slider, so neither turns into the other. Where nothing can be set there is no room for
//! one: a model that thinks in one way only, a Mac that names no levels (models.rs `levels`), and one that is away.
use super::*;
use crate::models::Choice;
use fp::{carried::Mask, spring::{rubberband, smoothstep, spring, Motion, Tracker}, tokens::{gesture::RUBBER_BAND, Spring}};
use std::f32::consts::TAU;

/// How high it is. (Where it begins and how wide it is, it is told: menus.rs `SLIDER`.)
pub const HIGH: f32 = 36.;
/// The word stands so far from its left end, and what is full goes on as far behind it where it is lowest.
const IN: f32 = 16.;
/// A level further on is a dot so large, and so far before where what is full would end: in the middle of the line's round end, where it is the last one.
const DOT: f32 = 4.;
const DOT_IN: f32 = HIGH / 2.;
/// The corner of the upright end of what is full, as on every slider.
const END_ROUND: f32 = 6.;

/// The row of a model opens, and that of the one before closes: they pass nothing.
const OPENS: Spring = spring(0.34, 1.);
/// Its end goes to a level by itself, and passes it by so much at the most; past an end of the line it is what that gives. Pulled there it gives less than this.
const SETTLES: (f32, f32) = (0.34, 0.72);
const PASSES: f32 = 4.;
const GIVES: f32 = 5.;
/// Let go as it is pulled past an end it goes on by this much at the most, before it comes back.
const FLIES: f32 = 1.;
/// Under a finger it is this much larger to every side.
const HELD: Spring = spring(0.30, 0.80);
const GROWS: f32 = 1.;
/// How much slower than the finger its end goes where a level is, and how much faster half way between two.
const HOLDS: f32 = 0.5;
/// Let go it runs on for so long (s) at the speed it had, by half of the way to the next level at the most.
const RUNS_ON: f32 = 0.08;
/// A finger that has gone no further than this has touched, and pulled nothing.
const TOUCHED: f32 = 4.;
/// A word goes in so long and comes in so long (s), from so far out of focus (points).
const WORD_GOES: f32 = 0.09;
const WORD_COMES: f32 = 0.2;
const WORD_SOFT: f32 = 3.;

/// One level: its name, its picture, how wide it is, and how much of it is there.
struct Level {
    name: String,
    word: Mask,
    wide: f32,
    light: f32,
}
/// Where a word is drawn for its picture (points).
const DRAWN: (f32, f32) = (4., 2.);

/// The finger that has it: where and when it came down, where its end would have been then if no level held it, where it is, how it goes, and whether it pulls.
struct Finger {
    down: (f32, f32),
    since: u64,
    from: f32,
    x: f32,
    goes: Tracker,
    pulls: bool,
}

/// The slider. Where its end is counts from the lowest level (points).
pub struct Hard {
    /// Where it begins, and how wide it is.
    from: f32,
    wide: f32,
    end: Motion,
    by: Spring,
    held: Motion,
    levels: Vec<Level>,
    at: usize,
    /// Somebody has said how hard it is; and how much of the slider is there since then.
    known: bool,
    there: f32,
    finger: Option<Finger>,
    /// When it was moved last.
    seen: Option<Instant>,
}

/// The moment from which on something goes by itself: that of its last picture, if that is not long ago.
fn clock(seen: Option<Instant>, now: Instant) -> Instant {
    seen.map_or(now, |at| at.max(now.checked_sub(Duration::from_millis(16)).unwrap_or(now)))
}

/// How it goes a way so long: by a spring that passes its place by a share of the way, so for a long one it is a little stiffer.
fn settles(way: f32) -> Spring {
    let most = (0.98 * PASSES / way.abs().max(PASSES)).ln();
    spring(SETTLES.0, SETTLES.1.max(-most / most.hypot(std::f32::consts::PI)))
}
/// As much of `speed` as lets it pass `to` by no more than it may, and as lets it go on by no more than that where it goes the other way: thrown past an end it does not fly out of the line.
fn takes(from: f32, to: f32, speed: f32, by: &Spring) -> f32 {
    let on = if to == from { speed.signum() } else { (to - from).signum() };
    let far = |speed: f32| {
        let mut m = Motion::at(from);
        (m.target, m.velocity) = (to, speed);
        (0..60).fold([0f32; 2], |[past, away], _| {
            m.step(1. / 120., by, 1e-3);
            [past.max((m.value - to) * on), away.max((from - m.value) * on)]
        })
    };
    let mut speed = speed;
    while speed.abs() > 1. && far(speed).into_iter().zip([PASSES, FLIES]).any(|(is, most)| is > most) {
        speed *= 0.8;
    }
    speed
}

impl Hard {
    fn new((from, wide): (f32, f32)) -> Hard {
        Hard { from, wide, end: Motion::at(0.), by: settles(0.), held: Motion::at(0.), levels: Vec::new(), at: 0, known: false, there: 0., finger: None, seen: None }
    }
    /// It can be set: what it is now is known.
    pub fn known(&self) -> bool {
        self.known
    }
    /// How much of it is there.
    pub fn there(&self) -> f32 {
        smoothstep(0., 1., self.there)
    }
    /// What is full, where it is lowest: the word, and as much room behind it as before it.
    fn least(&self) -> f32 {
        self.levels.first().map_or(2. * IN, |l| fp::snap(2. * IN + l.wide))
    }
    fn way(&self) -> f32 {
        self.wide - self.least()
    }
    fn gap(&self) -> f32 {
        self.way() / self.levels.len().saturating_sub(1).max(1) as f32
    }
    /// How hard it says that she thinks, 0 to 1; between two levels it is between them.
    pub fn how(&self) -> f32 {
        (self.end.value / self.way().max(1.)).clamp(0., 1.)
    }
    /// Where its end stands with a finger that would have it at `raw`: at each level it is held a little, and makes up for it between them; past its ends it gives.
    fn held_at(&self, raw: f32) -> f32 {
        let (way, gap) = (self.way(), self.gap());
        match raw {
            _ if raw < 0. => -rubberband(-raw, GIVES),
            _ if raw > way => way + rubberband(raw - way, GIVES),
            _ => raw - HOLDS * gap / TAU * (raw / gap * TAU).sin(),
        }
    }
    /// The same backwards: where a finger would have it that takes hold of it at `end`.
    fn free_at(&self, end: f32) -> f32 {
        let past = |by: f32| by * GIVES / (RUBBER_BAND * (GIVES - by).max(0.1));
        let way = self.way();
        match end {
            _ if end < 0. => -past(-end),
            _ if end > way => way + past(end - way),
            _ => {
                let (mut a, mut b) = (0., way);
                for _ in 0..24 {
                    let mid = (a + b) / 2.;
                    if self.held_at(mid) < end { a = mid } else { b = mid }
                }
                (a + b) / 2.
            }
        }
    }
    /// How fast it goes there for each point the finger goes.
    fn follows(&self, raw: f32) -> f32 {
        (self.held_at(raw + 0.5) - self.held_at(raw - 0.5)).max(0.)
    }

    /// The finger was taken away from it: it goes back to the level it says, and nothing is chosen.
    fn drops(&mut self, now: Instant) {
        if self.finger.take().is_some() {
            self.held.aim_at(0., clock(self.seen, now));
            self.goes(self.at, 0., now);
        }
    }
    /// The same, and nobody sees it.
    fn rests(&mut self) {
        self.finger = None;
        self.end.set(self.gap() * self.at as f32);
        self.held.set(0.);
    }
    /// These are its levels, and it is that one of them. (None: nobody has said it yet, and then it is not there.)
    fn says(&mut self, f: &Typography, names: &[String], at: Option<usize>, now: Instant) {
        let others = self.levels.len() != names.len() || self.levels.iter().zip(names).any(|(l, n)| l.name != *n);
        if others || at.is_some() != self.known {
            // (it comes as it is; the first time with its room, and else softly)
            self.there = f32::from(u8::from(at.is_some() && self.seen.is_none()));
            self.known = at.is_some();
            self.at = at.unwrap_or(0);
            if others {
                self.levels = names.iter().map(|name| Level::new(f, name)).collect();
            }
            for (i, l) in self.levels.iter_mut().enumerate() {
                l.light = f32::from(u8::from(i == self.at));
            }
            self.rests();
        } else if let Some(at) = at.filter(|at| self.finger.is_none() && *at != self.at) {
            // (it was chosen elsewhere, or the Mac could not do it)
            self.goes(at, 0., now);
        }
    }

    /// Its end goes to the level `n` by itself, `speed` fast at first (points a second).
    fn goes(&mut self, n: usize, speed: f32, now: Instant) {
        let to = self.gap() * n as f32;
        self.by = settles(to - self.end.value);
        let speed = takes(self.end.value, to, speed, &self.by);
        self.end.aim_at(to, clock(self.seen, now));
        if self.end.moving() {
            self.end.velocity = speed;
        }
        self.at = n;
    }
    /// The level nearest to where its end would be if nothing held it.
    fn nearest(&self, raw: f32) -> usize {
        ((raw / self.gap()).round().max(0.) as usize).min(self.levels.len().saturating_sub(1))
    }

    /// A finger comes down on it.
    fn down(&mut self, (x, y): (f32, f32), t: u64, now: Instant) {
        // (caught on its way it is where it is)
        let at = self.end.value;
        self.end.set(at);
        let mut goes = Tracker::default();
        goes.start(t, x, y);
        self.finger = Some(Finger { down: (x, y), since: t, from: self.free_at(at), x, goes, pulls: false });
        self.held.aim_at(1., clock(self.seen, now));
    }
    /// The finger goes up or down, and has pulled nothing yet: from where, and since when.
    fn leaves(&self, (x, y): (f32, f32)) -> Option<((f32, f32), u64)> {
        let f = self.finger.as_ref().filter(|f| !f.pulls)?;
        let (dx, dy) = ((x - f.down.0).abs(), (y - f.down.1).abs());
        (dy > tokens::gesture::SLOP && dx <= TOUCHED).then_some((f.down, f.since))
    }
    /// The finger moves. True: it says another level now.
    fn pull(&mut self, (x, y): (f32, f32), t: u64) -> bool {
        let Some(f) = &mut self.finger else { return false };
        f.goes.add(t, x, y);
        f.x = x;
        f.pulls |= (x - f.down.0).abs() > TOUCHED;
        let raw = f.from + x - f.down.0;
        self.end.set(self.held_at(raw));
        let n = self.nearest(raw);
        std::mem::replace(&mut self.at, n) != n
    }
    /// The finger lifts: which level it is from now on, and whether that is another one than the word said.
    fn up(&mut self, now: Instant) -> Option<(usize, bool)> {
        let f = self.finger.take()?;
        self.held.aim_at(0., clock(self.seen, now));
        let was = self.at;
        if !f.pulls {
            // (a touch goes to the level there)
            let n = self.nearest(f.x - self.from - self.least() + DOT_IN);
            self.goes(n, 0., now);
            return Some((n, n != was));
        }
        let (raw, speed, half) = (f.from + f.x - f.down.0, f.goes.lifts_at().unwrap_or(0.), self.gap() / 2.);
        let n = self.nearest(raw + (speed * RUNS_ON).clamp(-half, half));
        // (it goes on at the speed it has, which where a level holds it is not the hand's)
        self.goes(n, speed * self.follows(raw), now);
        Some((n, n != was))
    }

    /// One picture further. True while something of it moves, or a finger has it.
    fn step(&mut self, now: Instant, still: bool) -> bool {
        let dt = self.seen.replace(now).map_or(0., |at| now.saturating_duration_since(at).as_secs_f32());
        for (m, by, near) in [(&mut self.held, &HELD, 0.003), (&mut self.end, &self.by, 0.02)] {
            if still {
                m.set(m.target);
            }
            m.advance(now, by, near);
        }
        let goes = |is: &mut f32, to: f32| {
            *is = if still { to } else { *is + (to - *is).clamp(-dt / WORD_GOES, dt / WORD_COMES) };
            *is != to
        };
        let mut moves = goes(&mut self.there, f32::from(u8::from(self.known)));
        for (i, l) in self.levels.iter_mut().enumerate() {
            moves |= goes(&mut l.light, f32::from(u8::from(i == self.at)));
        }
        moves || self.finger.is_some() || self.held.moving() || self.end.moving()
    }

    /// The line at this moment, its upper edge at `y` while nobody holds it: its left, its top, its right and its foot; where what is full ends (none: all of it is); and how far in the word stands.
    fn line(&self, y: f32) -> ([f32; 4], Option<f32>, f32) {
        let (grow, way) = (GROWS * self.held.value, self.way());
        let (left, right) = ((-self.end.value).max(0.), (self.end.value - way).max(0.));
        // (there is as much of it as ever: longer it is thinner)
        let own = self.wide + 2. * grow;
        let wide = own + left + right;
        let high = (HIGH + 2. * grow) * own / wide;
        let (x, middle) = (self.from - grow - left, y + HIGH / 2.);
        let end = (self.end.value < way - 0.01).then(|| x + (grow + self.least() + self.end.value.max(0.)) * wide / own);
        // (the word goes along by half of what gives there)
        ([x, middle - high / 2., self.from + self.wide + grow + right, middle + high / 2.], end, IN + grow + left / 2.)
    }
}

impl Level {
    fn new(f: &Typography, name: &str) -> Level {
        let style = pen::small();
        let wide = f.width(style, name);
        let word = Mask::of(fp::bounds(DRAWN.0 - 2., DRAWN.1, wide + 4., style.line), |cv, dx, dy| f.label(cv, style, name, DRAWN.0 + dx as f32 / fp::SCALE, DRAWN.1 + dy as f32 / fp::SCALE, WHITE));
        Level { name: name.into(), word, wide, light: 0. }
    }
    /// It at (x, y), on the pixels or between them, as much of it as there is.
    fn draw(&self, p: &mut Pen, (x, y): (f32, f32), ink: u32) {
        let (k, ink) = (smoothstep(0., 1., self.light), p.ink(ink));
        let by = [(x - DRAWN.0) * fp::SCALE, (y + p.down - DRAWN.1) * fp::SCALE];
        if k >= 0.999 {
            return self.word.lay(p.cv, by, 1., ink);
        }
        fp::focus::soft(p.cv, self.word.reach(by), WORD_SOFT * (1. - k), k, ink, |own, dx, dy| self.word.lay(own, [by[0] + dx as f32, by[1] + dy as f32], 1., WHITE));
    }
}

/// The row of a model whose slider is seen: how far it is open, and the slider.
struct Room {
    of: String,
    open: Motion,
    slider: Hard,
}
/// The rows of the list that are open: that of the one that answers, and those that close.
#[derive(Default)]
pub struct Rooms {
    all: Vec<Room>,
    /// How much of the way that a row still had it has gone in this picture.
    went: f32,
    /// The list comes: the one that answers is to be seen in it.
    shows: Cell<bool>,
    seen: Option<Instant>,
}
impl Rooms {
    fn of(&self, choice: &Choice) -> Option<&Room> {
        (!self.all.is_empty()).then(|| choice.key()).and_then(|key| self.all.iter().find(|r| r.of == key))
    }
    /// How far the row of this one is open, 0 to 1.
    pub fn open(&self, choice: &Choice) -> f32 {
        self.of(choice).map_or(0., |r| r.open.value)
    }
    pub fn slider(&self, choice: &Choice) -> Option<&Hard> {
        self.of(choice).map(|r| &r.slider)
    }
    /// The slider of the one that answers.
    fn now(&mut self) -> Option<&mut Hard> {
        self.all.iter_mut().find(|r| r.open.target > 0.).map(|r| &mut r.slider).filter(|h| h.known)
    }
    /// The slider that a finger has.
    fn held(&mut self) -> Option<&mut Hard> {
        self.all.iter_mut().map(|r| &mut r.slider).find(|h| h.finger.is_some())
    }
    /// How hard the one that answers thinks, as its slider has it. None: there is none.
    pub fn how(&self) -> Option<f32> {
        self.all.iter().find(|r| r.open.target > 0. && r.slider.known).map(|r| r.slider.how())
    }
    pub fn shows(&mut self) {
        self.shows.set(true);
    }
    pub fn went(&self) -> f32 {
        if self.shows.take() { 1. } else { self.went }
    }
    /// A row opens or closes: what stands over it changes its place.
    pub fn moving(&self) -> bool {
        self.all.iter().any(|r| r.open.moving())
    }
    /// The finger was taken away: nothing is chosen.
    pub fn drops(&mut self, now: Instant) {
        self.all.iter_mut().for_each(|r| r.slider.drops(now));
    }
    /// Nobody sees them: each is where it goes.
    pub fn rest(&mut self) {
        self.all.retain(|r| r.open.target > 0.);
        for r in &mut self.all {
            r.open.set(1.);
            r.slider.rests();
        }
    }
    /// One picture further. True while something of a slider moves. `here`: the list is open; `seen`: something of it is seen, though it may be on its way back into its key. (Then it keeps the rows it had,
    /// whatever the Mac says.)
    pub fn step(&mut self, a: &Agent, f: &Typography, now: Instant, stands: bool, (here, seen): (bool, bool)) -> bool {
        let (still, clock) = (stands || !here && !seen, clock(self.seen, now));
        self.seen = Some(now);
        if here || still {
            let is = a.models.levels().filter(|_| a.session.is_some());
            for r in self.all.iter_mut().filter(|r| is.as_ref().is_none_or(|i| i.0 != r.of)) {
                r.open.aim_at(0., clock);
                r.slider.drops(now);
            }
            if let Some((of, names, at)) = is {
                let i = self.all.iter().position(|r| r.of == of).unwrap_or_else(|| {
                    self.all.push(Room { of, open: Motion::at(0.), slider: Hard::new(menus::SLIDER) });
                    self.all.len() - 1
                });
                self.all[i].open.aim_at(1., clock);
                self.all[i].slider.says(f, &names, at, now);
            }
        }
        let (mut moves, mut went) = (false, None);
        for r in &mut self.all {
            let (was, to) = (r.open.value, r.open.target);
            if still {
                r.open.set(to);
            } else if r.open.moving() {
                r.open.advance_evenly(now, &OPENS, motion::EVENLY / menus::MORE);
                went = went.or(Some(((r.open.value - was) / (to - was)).clamp(0., 1.)).filter(|w| w.is_finite()));
            }
            moves |= r.slider.step(now, still);
        }
        self.went = went.unwrap_or(0.);
        self.all.retain(|r| r.open.value > 0. || r.open.target > 0.);
        moves
    }
}

/// It at this moment, its upper edge at `y` while nobody holds it.
pub fn draw(p: &mut Pen, hard: &Hard, y: f32) {
    let (at, end, word) = hard.line(y);
    // (where all of it is full there is no end to be seen)
    let end = end.unwrap_or(f32::INFINITY);
    let (w, h, middle) = (at[2] - at[0], at[3] - at[1], (at[1] + at[3]) / 2.);
    let word = (at[0] + word, middle - pen::small().line / 2.);
    menus::shaped(p, (at[0], at[1], w, h), h / 2., 2., KEY, |p| {
        // ---- what is not full: the levels further on, and the word
        for n in 1..hard.levels.len() {
            let x = hard.from + hard.least() + hard.gap() * n as f32 - DOT_IN;
            p.blob((x - DOT / 2., middle - DOT / 2., DOT, DOT), DOT / 2., HINT);
        }
        let words = |p: &mut Pen, ink: u32| hard.levels.iter().filter(|l| l.light > 0.).for_each(|l| l.draw(p, word, ink));
        words(p, INK);
        // ---- what is full, over that as far as its end, which is upright and lies between the pixels
        let (clip, round) = (p.cv.clip(), END_ROUND * fp::SCALE);
        let edge = (end * fp::SCALE).min(clip.x1 as f32 + 40.);
        let meets = Rect::new((edge - round).floor() as i32 - 1, clip.y0, edge.ceil() as i32 + 1, clip.y1).intersect(clip);
        let wide = p.cv.w;
        let row = |y: i32| y as usize * wide + meets.x0 as usize..y as usize * wide + meets.x1 as usize;
        let before: Vec<u32> = if meets.is_empty() { Vec::new() } else { (meets.y0..meets.y1).flat_map(|y| p.cv.px[row(y)].iter().copied()).collect() };
        p.cv.set_clip(Rect::new(clip.x0, clip.y0, edge.ceil() as i32 + 1, clip.y1).intersect(clip));
        let white = p.ink(WHITE);
        p.cv.fill(clip, white);
        p.on(WHITE, |p| words(p, BLACK));
        p.cv.set_clip(clip);
        if meets.is_empty() {
            return;
        }
        let (top, foot) = ((at[1] + p.down) * fp::SCALE, (at[3] + p.down) * fp::SCALE);
        for (y, was) in (meets.y0..meets.y1).zip(before.chunks_exact(meets.width() as usize)) {
            // (its corners: how far it goes at this height)
            let near = (y as f32 + 0.5 - top).min(foot - y as f32 - 0.5).clamp(0., round);
            let end = edge - round + (round * round - (round - near) * (round - near)).max(0.).sqrt();
            for ((px, was), x) in p.cv.px[row(y)].iter_mut().zip(was).zip(meets.x0..) {
                *px = violet::mix(*was, *px, (end - x as f32).clamp(0., 1.)) | 0xff00_0000;
            }
        }
    });
}

impl View {
    /// How hard she thinks, 0 to 1, as her ring shows it: what the slider says, also under a finger, else the level that is chosen. None: nobody has said it.
    pub(super) fn thinks_hard(&self) -> Option<f32> {
        self.hard.borrow().how().or_else(|| self.named.borrow().how_hard())
    }
}

impl Agent {
    /// A finger came down, on `on`. True: it is the slider's from now on.
    pub(super) fn hard_down(&mut self, on: Option<&Target>, at: (f32, f32), t: u64, now: Instant) -> bool {
        let view = &mut self.composer.view;
        let Some(hard) = view.hard.get_mut().now().filter(|_| on.is_some_and(|t| t.hit == Hit::Level)) else { return false };
        hard.down(at, t, now);
        #[cfg(test)]
        view.done.push(Hit::Level);
        self.models.error.clear();
        fp::feel::haptic("press");
        true
    }
    /// True: the finger has it.
    pub(super) fn hard_move(&mut self, at: (f32, f32), t: u64) -> bool {
        let view = &mut self.composer.view;
        let Some(hard) = view.hard.get_mut().held() else { return false };
        if let Some((from, since)) = hard.leaves(at) {
            // (it has the list from here on, as if it had come down beside the slider)
            let now = Instant::now();
            hard.drops(now);
            view.list.borrow_mut().down(from.1, since, now);
            view.finger = Some(super::Finger { from, last: from, on: None, rolls: Some(Roll::List), rolling: false, keys: false, off: true, signs: false });
            self.dirty = true;
            return false;
        }
        if hard.pull(at, t) {
            fp::feel::haptic("tick");
        }
        self.dirty |= view.stirs.get() & HARD == 0;
        true
    }
    /// The finger lifts: the level it says from now on is chosen.
    pub(super) fn hard_up(&mut self, now: Instant) -> bool {
        let Some((n, other)) = self.composer.view.hard.get_mut().held().and_then(|h| h.up(now)) else { return false };
        self.dirty = true;
        if other {
            fp::feel::haptic("tick");
        }
        if let Some(choice) = self.models.with_level(n) {
            self.choose(&choice);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{keys_say, picture, says_models, sent, with_mac, Hand};
    use super::*;
    use serde_json::json;
    use std::cell::Ref;
    use std::sync::mpsc::Receiver;

    const ALL: [&str; 5] = ["low", "medium", "high", "xhigh", "max"];
    const FROM: f32 = menus::SLIDER.0;
    const WIDE: f32 = menus::SLIDER.1;
    type Mac = (Receiver<Vec<u8>>, crate::secure::Session);

    /// What a Mac says whose model has these levels, and thinks as hard as `at` says.
    fn says(n: u64, levels: &[&str], at: &str, id: Option<&str>) -> serde_json::Value {
        let mut v = json!({"t": "chat_models", "sequence": n, "revision": format!("r{n}"), "selected": "codex", "options": [{"id": "local", "available": true}, {"id": "bro", "available": false},
            {"id": "codex", "available": true, "models": [{"id": "gpt-6.2-sol", "name": "GPT-6.2 Sol", "levels": levels}], "model": "gpt-6.2-sol", "level": at}]});
        if let Some(id) = id {
            v["request_id"] = id.into();
        }
        v
    }
    /// A phone whose list is open, after the Mac said that.
    fn open(said: serde_json::Value, typing: bool) -> (Hand, Mac) {
        let (mut h, rx, mac) = with_mac();
        h.a.on_json(said);
        h.a.composer.typing = typing;
        h.look();
        h.tap(Hit::Pick);
        let mut mac = (rx, mac);
        asked(&mut mac);
        (h, mac)
    }
    fn phone(levels: &[&str], at: &str) -> (Hand, Mac) {
        open(says(1, levels, at, None), false)
    }
    /// So many pictures as the main loop makes them. With AGENT_SCREEN_OUT each is one.
    fn film(h: &mut Hand, name: &str, from: usize, many: usize, mut look: impl FnMut(&Hand, usize)) {
        for n in from..from + many {
            h.frame(16);
            h.a.step_pages_at(h.now);
            picture(&h.cv, &format!("film-hard-{name}-{n:03}"));
            look(h, n);
        }
    }
    fn hard(h: &Hand) -> Ref<'_, Hard> {
        Ref::map(h.a.composer.view.hard.borrow(), |r| &r.all.iter().find(|r| r.open.target > 0.).expect("a row that is open").slider)
    }
    /// The level its word says.
    fn word(h: &Hand) -> String {
        let hard = hard(h);
        hard.levels[hard.at].name.clone()
    }
    fn asked(mac: &mut Mac) -> Vec<(String, String)> {
        let of = |m: &serde_json::Value, k: &str| m[k].as_str().unwrap_or("none").to_string();
        sent(&mac.0, &mut mac.1, "select_chat_model").iter().map(|m| (of(m, "model"), of(m, "level"))).collect()
    }
    fn one(model: &str) -> Hit {
        Hit::Choose(Choice { who: "codex".into(), model: Some(model.into()), level: None })
    }
    fn down_at(h: &mut Hand, (x, y): (f32, f32)) {
        h.t_us += 400_000;
        h.a.touch_down(fp::px(x), fp::px(y), h.t_us, &h.f);
        h.keeps_up();
    }
    /// Where the slider's upper edge is.
    fn top(h: &Hand) -> f32 {
        h.a.composer.view.target(&Hit::Level).unwrap().1 + (menus::MORE - HIGH) / 2.
    }
    /// A touch over the list.
    const BESIDE: (f32, f32) = (180., 70.);

    /// Down on it, along, and let go: one movement. The word changes under the finger, each level is felt once, the Mac is told once as the finger lifts, the list stays, and a touch beside it closes it into
    /// the key, which says the new level.
    #[test]
    fn down_along_and_let_go_is_one_movement() {
        let _look = studio();
        let (mut h, mut mac) = phone(&ALL[..3], "medium");
        fp::feel::record(true);
        let (x, y) = h.down_on(&Hit::Level);
        assert!(hard(&h).finger.is_some(), "the finger has it as it comes down");
        assert_eq!(fp::feel::take(), ["press"]);
        let mut ends = Vec::new();
        film(&mut h, "sets", 0, 6, |h, _| ends.push(hard(h).end.value));
        for n in 1..=16 {
            h.move_to(x + 78. * n as f32 / 16., y);
            film(&mut h, "sets", 5 + n, 1, |h, _| ends.push(hard(h).end.value));
        }
        assert_eq!(word(&h), "High");
        assert!(asked(&mut mac).is_empty(), "nothing is chosen before the finger lifts");
        // (it goes on with the finger: never back, and never far in one picture)
        assert!(ends.windows(2).all(|w| (-0.01..12.).contains(&(w[1] - w[0]))), "{ends:?}");
        h.lift();
        assert_eq!(asked(&mut mac), [("gpt-6.2-sol".to_string(), "high".to_string())]);
        assert_eq!(fp::feel::take(), ["tick"]);
        fp::feel::record(false);
        film(&mut h, "sets", 22, 120, |h, _| assert!(menus::lists(h.a.composer.view.menu)));
        assert_eq!(h.a.composer.view.stirs.get(), 0, "it stands, and nothing goes on");
        h.tap_at(BESIDE.0, BESIDE.1);
        assert!(!h.a.composer.view.over() && !h.there(&Hit::Level) && h.there(&Hit::Pick));
        assert_eq!(keys_say(&h.a), ("6.2 Sol".into(), Some("High".into())));
    }

    const REFUSED: &str = "GPT-6.3 Astra isn’t available on your ChatGPT account right now. Choose another model.";
    /// What the Mac says of ChatGPT, whose chosen model (`chosen`) it does not have.
    fn without(n: u64, chosen: Option<&str>, listed: bool) -> serde_json::Value {
        let mut models = vec![json!({"id": "gpt-6.2-sol", "name": "GPT-6.2 Sol", "levels": ["low", "medium", "high", "xhigh"]}), json!({"id": "gpt-6.2-luna", "name": "GPT-6.2 Luna", "levels": ["low", "medium", "high"]})];
        if listed {
            models.insert(0, json!({"id": "gpt-6.3-astra", "name": "GPT-6.3 Astra", "levels": [], "usable": false}));
        }
        let mut v = json!({"t": "chat_models", "sequence": n, "revision": format!("r{n}"), "selected": "codex", "options": [{"id": "local", "available": true}, {"id": "bro", "available": false}, {"id": "codex", "available": true, "models": models}]});
        if let Some(id) = chosen {
            v["options"][2]["model"] = id.into();
        }
        v
    }

    /// The owner's phone, 28 December: "why is the model selector, efficiency etc. not available on my phone?" The chosen model was not on the account; the sentence in the chat said to choose another one, the key only said ChatGPT, and in the
    /// list there was no slider. Now the sentence has a key that opens the list; that says which one cannot be had, whichever way the Mac tells of it, and has the slider under one that can; pulled, or its row touched, that one is chosen.
    #[test]
    fn a_model_that_is_not_on_the_account_leaves_the_list_and_the_slider() {
        let _look = studio();
        for (n, (chosen, listed)) in [(Some("gpt-6.3-astra"), true), (Some("gpt-6.3-astra"), false), (None, false)].into_iter().enumerate() {
            for pulls in [true, false] {
                let (mut h, rx, mac) = with_mac();
                let mut mac = (rx, mac);
                h.a.on_json(without(1, chosen, listed));
                h.a.lines = vec![(true, "What is on today?".into())];
                h.a.chat.error = REFUSED.into();
                h.a.hears_refused();
                h.look();
                assert_eq!(keys_say(&h.a), ("6.3 Astra".into(), None), "the key says which one, and nothing of how hard");
                // the key under the sentence
                let (x, y, w, high) = h.a.composer.view.targets.borrow().iter().filter(|t| t.hit == Hit::Pick).map(|t| t.at).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
                assert!(y < h.a.composer.view.field_top.get() - 40., "it stands in the talk: {y}");
                picture(&h.cv, &format!("924-{n}-sentence"));
                h.tap_at(x + w / 2., y + high / 2.);
                film(&mut h, "gone", 0, 60, |_, _| {});
                picture(&h.cv, &format!("924-{n}-list"));
                let lines = h.a.models.lines(true);
                let says: Vec<(&str, &str, bool)> = lines.iter().filter(|l| l.choice.who == "codex").map(|l| (l.name.as_str(), l.under.as_str(), l.can)).collect();
                assert_eq!(says, [("GPT-6.3 Astra", "Not on your account", false), ("GPT-6.2 Sol", "Touch to use this one", true), ("GPT-6.2 Luna", "ChatGPT", true)]);
                assert_eq!((word(&h).as_str(), hard(&h).known()), ("Medium", true), "and the slider is there");
                assert!(asked(&mut mac).is_empty());
                let level = if pulls {
                    let (x, y) = h.down_on(&Hit::Level);
                    for k in 1..=10 {
                        h.move_to(x + 10. * k as f32, y);
                        film(&mut h, "gone", 60 + k, 1, |_, _| {});
                    }
                    let said = word(&h);
                    h.lift();
                    assert_ne!(said, "Medium");
                    if said == "High" { "high" } else { "xhigh" }
                } else {
                    h.tap(one("gpt-6.2-sol"));
                    "medium"
                };
                assert_eq!(asked(&mut mac), [("gpt-6.2-sol".to_string(), level.to_string())]);
                film(&mut h, "gone", 80, 60, |h, _| assert!(hard(h).known()));
                assert_eq!(h.a.models.instead(), None, "it answers from now on");
                assert_eq!(keys_say(&h.a).0, "6.2 Sol");
                picture(&h.cv, &format!("924-{n}-chosen"));
            }
        }
    }

    /// Where nobody can say how hard it thinks the list says why: a Mac whose Violet Agent names no models, and a service none of whose models has levels.
    #[test]
    fn where_nothing_can_be_set_the_list_says_why() {
        let _look = studio();
        let bare = json!({"t": "chat_models", "sequence": 1, "revision": "r1", "selected": "codex", "options": [{"id": "local", "available": true}, {"id": "bro", "available": false}, {"id": "codex", "available": true}]});
        for (name, said, words) in [("older", bare, "an older one"), ("steady", says(1, &[], "", None), "cannot be set")] {
            let (mut h, _mac) = open(said, false);
            film(&mut h, "none", 0, 60, |_, _| {});
            picture(&h.cv, &format!("924-{name}"));
            assert!(h.a.models.no_levels().is_some_and(|w| w.contains(words)));
            assert!(!h.there(&Hit::Level));
            // (it is as much higher as that needs, and all of its rows are there)
            let (_, y, _, high) = h.a.composer.view.menu_at.get();
            let last = h.a.composer.view.targets.borrow().iter().filter(|t| matches!(t.hit, Hit::Choose(_))).map(|t| t.at.1 + t.at.3).fold(0f32, f32::max);
            assert!(y + high - last > 40., "{name}: {last} of {}", y + high);
        }
        let (h, _mac) = phone(&ALL, "low");
        assert_eq!(h.a.models.no_levels(), None);
    }

    /// A touch on a level goes there.
    #[test]
    fn a_touch_on_a_level_goes_there() {
        let _look = studio();
        let (mut h, mut mac) = phone(&ALL, "medium");
        let y = top(&h) + HIGH / 2.;
        // (each of the five, by where its dot stands; the first one by the word itself)
        for (n, (level, name)) in ALL.into_iter().zip(["Low", "Medium", "High", "Higher", "Max"]).enumerate().rev() {
            let (least, gap) = (hard(&h).least(), hard(&h).gap());
            let x = if n == 0 { FROM + IN + 10. } else { FROM + least + gap * n as f32 - DOT_IN };
            down_at(&mut h, (x, y));
            h.lift();
            let ask = sent(&mac.0, &mut mac.1, "select_chat_model");
            assert_eq!((word(&h).as_str(), ask.len(), ask[0]["level"].as_str()), (name, 1, Some(level)), "at {x}");
            h.a.on_json(says(10 - n as u64, &ALL, level, ask[0]["request_id"].as_str()));
            // (once and a little past it, and then it stands there)
            let mut way = Vec::new();
            film(&mut h, "touch", 50 * (4 - n), 50, |h, _| way.push(hard(h).end.value - gap * n as f32));
            let past = way.iter().fold(0f32, |a, b| if n == 4 { a.max(*b) } else { a.max(-b) });
            assert!((0.3..=PASSES).contains(&past) && way[49] == 0., "{name}: {past} past its place: {way:?}");
        }
        assert_eq!(keys_say(&h.a).1.as_deref(), Some("Low"));
    }

    /// Another model is touched: its row opens while the other one closes, on one spring. The list's lower edge stands, what stands over both and under both stands, the rows between go one way, without a pause
    /// before they are there. Then its level is set in the same list, and the Mac hears that of the new model.
    #[test]
    fn another_models_row_opens_as_the_one_before_closes() {
        let _look = studio();
        for typing in [false, true] {
            let (mut h, mut mac) = open(says_models(1, "codex", ("gpt-6.2-sol", "medium"), None), typing);
            let name = if typing { "other-typing" } else { "other" };
            let at = h.a.composer.view.menu_at.get();
            let was = h.cv.px.to_vec();
            let row = |h: &Hand, model: &str| h.a.composer.view.target(&one(model)).unwrap();
            let (sol, astra) = (row(&h, "gpt-6.2-sol"), row(&h, "gpt-6-astra"));
            h.down_on(&one("gpt-6.1-terra"));
            h.lift();
            assert_eq!(asked(&mut mac), [("gpt-6.1-terra".to_string(), "medium".to_string())], "it thinks as hard as the one before it");
            let mut ways = Vec::new();
            film(&mut h, name, 0, 60, |h, n| {
                assert_eq!(h.a.composer.view.menu_at.get(), at, "picture {n}: as high as before, at every moment");
                ways.push(row(h, "gpt-6.1-terra").1);
                let r = h.a.composer.view.hard.borrow();
                assert!((r.all.iter().map(|r| r.open.value).sum::<f32>() - 1.).abs() < 1e-3, "picture {n}: one opens as far as the other one closes");
                // (what stands over the two, and under them)
                for (from, to) in [(at.1 + 1., sol.1 + 40.), (astra.1 + 1., at.1 + at.3 - 1.)] {
                    let r = fp::bounds(at.0 + 30., from, at.2 - 80., to - from);
                    assert!((r.y0..r.y1).all(|y| (r.x0..r.x1).all(|x| h.cv.get(x, y) == was[y as usize * 720 + x as usize])), "picture {n}: what stands beside the two moves");
                }
            });
            let (first, last) = (ways[0], ways[59]);
            assert!(last == sol.1 + sol.3 && first > last, "{ways:?}");
            let steps: Vec<f32> = ways.windows(2).map(|w| w[0] - w[1]).collect();
            let rests = steps.iter().rposition(|s| *s != 0.).unwrap();
            assert!(rests < 28 && steps[..=rests].windows(2).all(|w| w[0] + w[1] > 0. && w[0] >= 0.), "one way, and no pause before it is there: {steps:?}");
            assert_eq!((h.a.composer.view.hard.borrow().all.len(), word(&h).as_str()), (1, "Medium"));
            // and its level is set in the same list
            let (x, y) = h.down_on(&Hit::Level);
            for n in 1..=12 {
                h.move_to(x + 80. * n as f32 / 12., y);
                film(&mut h, name, 59 + n, 1, |_, _| {});
            }
            h.lift();
            film(&mut h, name, 72, 40, |_, _| {});
            // (the Mac has not answered the first one yet: this one goes as soon as it has)
            let first = asked(&mut mac);
            assert!(first.is_empty() && keys_say(&h.a) == ("6.1 Terra".into(), Some("High".into())), "{first:?}, {:?}", keys_say(&h.a));
            let id = h.a.models.pending.as_ref().unwrap().0.clone();
            h.a.on_json(says_models(2, "codex", ("gpt-6.1-terra", "medium"), Some(&id)));
            assert_eq!(asked(&mut mac), [("gpt-6.1-terra".to_string(), "high".to_string())]);
            h.tap_at(BESIDE.0, BESIDE.1);
            assert_eq!(keys_say(&h.a), ("6.1 Terra".into(), Some("High".into())));
        }
    }

    /// One that has nothing to set is touched: the row before it closes, and the list gets lower by that, from above. And the way back.
    #[test]
    fn with_a_model_that_has_no_levels_the_list_is_lower() {
        let _look = studio();
        let (mut h, _mac) = open(says_models(1, "codex", ("gpt-6.2-sol", "medium"), None), false);
        let at = h.a.composer.view.menu_at.get();
        let foot = at.1 + at.3;
        for (model, more, name) in [("gpt-6-astra", 0., "lower"), ("gpt-6.2-sol", menus::MORE, "higher")] {
            h.down_on(&one(model));
            h.lift();
            let mut tops = Vec::new();
            film(&mut h, name, 0, 50, |h, _| {
                let is = h.a.composer.view.menu_at.get();
                assert!((is.1 + is.3 - foot).abs() < 0.01, "its lower edge stands: {is:?}");
                tops.push(is.1);
            });
            assert_eq!(tops[49], at.1 + menus::MORE - more, "{model}");
            let way = if more > 0. { -1. } else { 1. };
            let steps: Vec<f32> = tops.windows(2).map(|w| (w[1] - w[0]) * way).collect();
            let rests = steps.iter().rposition(|s| *s != 0.).unwrap();
            assert!(steps[..=rests].windows(2).all(|w| w[0] + w[1] > 0. && w[0] >= 0.), "{model}: one way, and no pause: {steps:?}");
            assert_eq!(h.there(&Hit::Level), more > 0.);
        }
    }

    /// Touched one after the other, faster than they open: nothing jumps, and the last one is open.
    #[test]
    fn touched_in_a_hurry_the_rows_turn_round_where_they_are() {
        let _look = studio();
        let (mut h, _mac) = open(says_models(1, "codex", ("gpt-6.2-sol", "medium"), None), false);
        let mut last = h.a.composer.view.target(&one("gpt-6.1-terra")).unwrap().1;
        for (i, model) in ["gpt-6.1-terra", "gpt-6.2-sol", "gpt-6-astra", "gpt-6.1-terra"].into_iter().enumerate() {
            h.down_on(&one(model));
            h.lift();
            film(&mut h, "hurry", 5 * i, if i == 3 { 60 } else { 5 }, |h, n| {
                let is = h.a.composer.view.target(&one("gpt-6.1-terra")).unwrap().1;
                assert!((is - last).abs() < 9., "picture {n}: from {last} to {is}");
                last = is;
            });
        }
        assert!(h.there(&Hit::Level) && h.a.composer.view.hard.borrow().all.len() == 1 && keys_say(&h.a).0 == "6.1 Terra");
    }

    /// The list closes while a finger has the slider (the page is left, another one comes): nothing is chosen, and the next touch is one like any other.
    #[test]
    fn a_list_that_closes_under_the_finger_chooses_nothing() {
        let _look = studio();
        let (mut h, mut mac) = phone(&ALL[..3], "medium");
        let (x, y) = h.down_on(&Hit::Level);
        h.move_to(x + 78., y);
        film(&mut h, "taken", 0, 4, |_, _| {});
        h.a.composer.view.home();
        h.a.dirty = true;
        film(&mut h, "taken", 4, 40, |_, _| {});
        h.move_to(x - 60., y);
        h.lift();
        film(&mut h, "taken", 44, 10, |_, _| {});
        // (the word it said last was High: that was never chosen)
        assert!(asked(&mut mac).is_empty() && keys_say(&h.a).1.as_deref() == Some("Medium"));
        h.tap(Hit::Pick);
        assert_eq!(word(&h), "Medium");
    }

    /// Where nothing can be set there is no slider: a model that thinks in one way only, a Mac from before that says nothing of levels, and one that is away, also when it goes while a finger has it.
    #[test]
    fn without_a_mac_or_levels_there_is_no_slider() {
        let _look = studio();
        let high = |h: &Hand| h.a.composer.view.menu_at.get().3;
        // (28 December: three rows, and under them why)
        let why = |h: &Hand| h.a.models.no_levels().filter(|_| h.a.session.is_some()).map_or(0., |w| 16. + 20. * pen::wrap(&h.f, pen::small(), w, 186.).len() as f32);
        for levels in [&["low"][..], &[]] {
            let (h, _mac) = phone(levels, "low");
            picture(&h.cv, &format!("list-levels-{}", levels.len()));
            assert!(!h.there(&Hit::Level) && h.there(&one("gpt-6.2-sol")) && high(&h) == 16. + 2. * 56. + why(&h) && why(&h) > 40.);
            assert_eq!(keys_say(&h.a), ("6.2 Sol".into(), None));
        }
        let old = json!({"t": "chat_models", "sequence": 1, "revision": "r1", "selected": "codex", "options": [{"id": "local", "available": true}, {"id": "bro", "available": false}, {"id": "codex", "available": true}]});
        let (mut h, _mac) = open(old, false);
        assert!(!h.there(&Hit::Level) && high(&h) == 16. + 2. * 56. + why(&h) && keys_say(&h.a) == ("ChatGPT".into(), None));
        // (and there the list closes as one is chosen: nothing more can be set)
        h.tap(Hit::Choose(Choice { who: "local".into(), model: None, level: None }));
        assert!(!h.a.composer.view.over() && keys_say(&h.a).0 == "Inkling");
        // it goes away, or names no levels any more, under the finger
        for what in 0..2 {
            let (mut h, mut mac) = phone(&ALL[..3], "medium");
            h.down_on(&Hit::Level);
            film(&mut h, "gone", 0, 20, |_, _| {});
            if what == 0 { h.a.session = None } else { h.a.on_json(says(2, &["low"], "low", None)) }
            h.a.dirty = true;
            film(&mut h, "gone", 20, 50, |_, _| {});
            assert!(h.a.composer.view.hard.borrow().all.is_empty() && !h.there(&Hit::Level) && high(&h) == 16. + 2. * 56. + why(&h));
            h.lift();
            assert!(what == 0 || asked(&mut mac).is_empty());
        }
    }

    /// The Mac could not do it: the word goes back to what it is.
    #[test]
    fn a_level_the_mac_refuses_does_not_stand_there() {
        let _look = studio();
        let (mut h, mut mac) = phone(&ALL[..3], "medium");
        let (x, y) = h.down_on(&Hit::Level);
        film(&mut h, "no", 0, 20, |_, _| {});
        h.move_to(x + 78., y);
        h.lift();
        let id = sent(&mac.0, &mut mac.1, "select_chat_model")[0]["request_id"].as_str().unwrap().to_string();
        let mut no = says(2, &ALL[..3], "medium", Some(&id));
        (no["error"], no["revision"]) = ("Try again when the reply or task ends.".into(), "r1".into());
        h.a.on_json(no);
        film(&mut h, "no", 20, 40, |_, _| {});
        assert_eq!((word(&h).as_str(), h.a.composer.message.as_str()), ("Medium", "Try again when the reply or task ends."));
        assert!((hard(&h).end.value - hard(&h).gap()).abs() < 0.05);
    }

    /// Nobody has said yet how hard the new one thinks: its row opens at once, and the slider is there as soon as that is known.
    #[test]
    fn a_level_nobody_has_said_yet_comes_into_its_room() {
        let _look = studio();
        let models = json!([{"id": "a", "name": "One", "levels": ["low", "high"]}, {"id": "b", "name": "Two", "levels": ["medium", "max"]}]);
        let said = |n: u64, model: &str, level: &str| json!({"t": "chat_models", "sequence": n, "revision": format!("r{n}"), "selected": "codex", "options": [{"id": "local", "available": true}, {"id": "bro", "available": false}, {"id": "codex", "available": true, "models": models, "model": model, "level": level}]});
        let (mut h, _mac) = open(said(1, "a", "low"), false);
        let at = h.a.composer.view.menu_at.get();
        h.down_on(&one("b"));
        h.lift();
        film(&mut h, "unsaid", 0, 30, |h, _| assert!(h.a.composer.view.menu_at.get() == at && !h.there(&Hit::Level)));
        let mut yes = said(2, "b", "max");
        yes["request_id"] = h.a.models.pending.as_ref().unwrap().0.clone().into();
        h.a.on_json(yes);
        film(&mut h, "unsaid", 30, 30, |h, _| assert_eq!(h.a.composer.view.menu_at.get(), at));
        assert!(h.there(&Hit::Level) && word(&h) == "Max" && hard(&h).there() == 1.);
    }

    /// Pulled past an end it gives by less than five points, and what stands round it stands. Let go it is what it was, to the pixel.
    #[test]
    fn past_its_ends_it_gives_and_what_stands_beside_it_stands() {
        let _look = studio();
        let (mut h, _mac) = phone(&ALL[..3], "high");
        let (y, before) = (top(&h), h.cv.px.to_vec());
        let own = fp::bounds(FROM - 6., y - 2., WIDE + 12., HIGH + 4.);
        let list = h.a.composer.view.menu_at.get();
        let list = fp::bounds(list.0, list.1, list.2, list.3);
        let same = |cv: &Canvas, all: bool| (list.y0..list.y1).all(|y| (list.x0..list.x1).all(|x| !all && own.contains(x, y) || cv.get(x, y) == before[y as usize * 720 + x as usize]));
        for by in [30., -400.] {
            down_at(&mut h, (FROM + 100., y + 18.));
            for n in 1..=12 {
                h.move_to(FROM + 100. + by * n as f32 / 12., y + 18.);
                film(&mut h, "past", 45, 1, |h, _| assert!(same(&h.cv, false), "what stands beside it stands"));
            }
            film(&mut h, "past", 45, 12, |_, _| {});
            let ([left, top, right, foot], ..) = hard(&h).line(y);
            assert!(left > FROM - GROWS - GIVES && right < FROM + WIDE + GROWS + GIVES, "{left} {right}");
            assert!(if by > 0. { right > FROM + WIDE + 3. } else { left < FROM - 4. } && foot - top < HIGH + 2., "it is longer and thinner: {left} to {right}, {} high", foot - top);
            h.lift();
            film(&mut h, "past", 57, 40, |_, _| {});
        }
        assert_eq!(word(&h), "Low");
        down_at(&mut h, (FROM + WIDE - 10., y + 18.));
        h.lift();
        film(&mut h, "past", 100, 50, |_, _| {});
        assert!(same(&h.cv, true));
    }

    /// The word is one picture that is carried: where it stands it is what is written there, to the pixel, and it stands so before the slider has come to rest.
    #[test]
    fn the_word_is_as_it_is_written_there() {
        let _look = studio();
        for typing in [false, true] {
            let (mut h, _mac) = open(says(1, &ALL[..3], "medium", None), typing);
            let y = top(&h) + 8.;
            let w = h.f.width(pen::small(), "Medium");
            let r = fp::bounds(FROM + IN - 1., y, w + 2., 20.);
            let mut own = Canvas::new(720, 1600);
            own.fill(own.bounds(), WHITE);
            h.f.label(&mut own, pen::small(), "Medium", FROM + IN, y, BLACK);
            let off = |cv: &Canvas| (r.y0..r.y1).flat_map(|y| (r.x0..r.x1).map(move |x| (x, y))).map(|(x, y)| (cv.get(x, y) & 255).abs_diff(own.get(x, y) & 255)).max().unwrap();
            assert!(off(&h.cv) <= 1, "{}", off(&h.cv));
            down_at(&mut h, (FROM + WIDE - 10., y + 10.));
            h.lift();
            film(&mut h, "word", 0, 50, |_, _| {});
            assert!(word(&h) == "High" && off(&h.cv) > 100);
            let (least, gap) = (hard(&h).least(), hard(&h).gap());
            down_at(&mut h, (FROM + least + gap - DOT_IN, y + 10.));
            h.lift();
            let mut shots = vec![h.cv.px.to_vec()];
            film(&mut h, "word", 50, 50, |h, _| shots.push(h.cv.px.to_vec()));
            assert!(off(&h.cv) <= 1);
            let far = |a: &[u32], b: &[u32]| (fp::px(y - 8.)..fp::px(y + 28.)).flat_map(|y| (120..590).map(move |x| y as usize * 720 + x)).map(|i| (a[i] & 255).abs_diff(b[i] & 255)).max().unwrap();
            let rest = shots.windows(2).rposition(|w| far(&w[0], &w[1]) > 0).unwrap();
            assert!(rest < 48 && far(&shots[rest], &shots[rest + 1]) < 12, "the last picture is the one before it: {}", far(&shots[rest], &shots[rest + 1]));
        }
    }

    /// Whatever the levels are called and however many there are: what is full has room for its word wherever a finger can have it.
    #[test]
    fn every_level_has_room_for_its_word() {
        let f = Typography::load();
        for names in [&["Low", "Medium", "High", "Higher", "Max"][..], &["Low", "Medium", "High"], &["Medium", "High"], &["Low", "Ultra"], &["Minimal", "Low", "Medium", "High", "Higher"]] {
            let mut s = Hard { levels: names.iter().map(|n| Level::new(&f, n)).collect(), ..Hard::new(menus::SLIDER) };
            for x in 0..=(s.way() * 2.) as usize {
                let raw = x as f32 / 2.;
                s.end.set(s.held_at(raw));
                let (line, end, word) = s.line(500.);
                let room = end.unwrap_or(line[2]) - line[0] - word - s.levels[s.nearest(raw)].wide;
                assert!(room >= 6., "{names:?} at {raw}: {room} behind {}", s.levels[s.nearest(raw)].name);
            }
            // (held where a level is, and there exactly where it is)
            assert!((0..names.len()).all(|n| (s.held_at(s.gap() * n as f32) - s.gap() * n as f32).abs() < 0.01 && (s.free_at(s.gap() * n as f32) - s.gap() * n as f32).abs() < 0.05));
            assert!(names.len() == 2 || (s.follows(s.gap()) - (1. - HOLDS)).abs() < 0.05);
        }
    }

    /// Her ring thinks as hard as the slider says, under the finger too, and after that as hard as the level that is chosen. Another model that is touched: as hard as that one does.
    #[test]
    fn her_ring_shows_how_hard() {
        let _look = studio();
        let (mut h, _mac) = phone(&ALL, "low");
        assert_eq!(h.a.composer.view.thinks_hard(), Some(0.));
        let y = top(&h) + 18.;
        down_at(&mut h, (FROM + 40., y));
        film(&mut h, "ring", 0, 10, |_, _| {});
        let mut all = Vec::new();
        for n in 1..=30 {
            h.move_to(FROM + 40. + 5.2 * n as f32, y);
            film(&mut h, "ring", 9 + n, 1, |h, _| all.push(h.a.composer.view.thinks_hard().unwrap()));
        }
        assert!(all.windows(2).all(|w| (-1e-4..0.08).contains(&(w[1] - w[0]))) && all[29] > 0.95, "{all:?}");
        h.lift();
        h.tap_at(BESIDE.0, BESIDE.1);
        assert_eq!(h.a.composer.view.thinks_hard(), Some(1.));
    }

    /// Twelve models, and the list has no room for all of them: the one that answers is seen with its slider as the list comes; one that is touched at its lower end comes up as far as its slider needs; and a
    /// finger that goes up from the slider has the list and sets nothing.
    #[test]
    fn in_a_long_list_the_slider_is_always_seen() {
        let _look = studio();
        let models: Vec<_> = (0..12).map(|n| json!({"id": format!("m{n}"), "name": format!("GPT-6.{n} Sol"), "levels": ALL[..3], "usable": true})).collect();
        for (typing, at) in [(false, "m9"), (true, "m9"), (false, "m0"), (true, "m11")] {
            let mut said = says_models(1, "codex", ("gpt-6.2-sol", "medium"), None);
            for o in said["options"].as_array_mut().unwrap().iter_mut().filter(|o| o["id"] == "codex") {
                (o["models"], o["model"], o["level"]) = (json!(models), json!(at), json!("medium"));
            }
            let (mut h, mut mac) = open(said, typing);
            let name = format!("long-{at}{}", if typing { "-typing" } else { "" });
            picture(&h.cv, &name);
            let list = h.a.composer.view.menu_at.get();
            // (all of it: from its row's upper edge to the slider's foot)
            let whole = |h: &Hand, what: &str| {
                let (row, level) = (h.a.composer.view.target(&one(h.a.models.now().unwrap().model.as_ref().unwrap())).unwrap(), h.a.composer.view.target(&Hit::Level).unwrap());
                assert!(row.3 == 56. && level.3 == menus::MORE && row.1 >= list.1 && level.1 + level.3 <= list.1 + list.3, "{name}, {what}: {row:?} {level:?} in {list:?}");
            };
            whole(&h, "as it comes");
            // the one of which the least is seen at its lower end
            let low = (0..12).filter_map(|n| Some((n, h.a.composer.view.target(&one(&format!("m{n}")))?))).filter(|t| t.1.3 > 24. && h.a.models.now().unwrap().model != Some(format!("m{}", t.0))).max_by_key(|t| t.0).unwrap();
            down_at(&mut h, (120., low.1.1 + 12.));
            h.lift();
            let mut last = low.1.1;
            film(&mut h, &name, 0, 50, |h, n| {
                assert_eq!(h.a.composer.view.menu_at.get(), list, "{name}, picture {n}");
                let is = h.a.composer.view.target(&one(&format!("m{}", low.0))).unwrap().1;
                assert!((is - last).abs() < 16., "{name}, picture {n}: from {last} to {is}");
                last = is;
            });
            assert_eq!(h.a.models.now().unwrap().model, Some(format!("m{}", low.0)));
            whole(&h, "after a touch");
            asked(&mut mac);
            // a finger goes from the slider up, and down again: the list goes with it
            let off = |h: &Hand| h.a.composer.view.list.borrow().offset();
            let (was, (x, y)) = (off(&h), h.down_on(&Hit::Level));
            let by = if was > 60. { 1. } else { -1. };
            for n in 1..=10 {
                h.move_to(x, y + by * 6. * n as f32);
                film(&mut h, &name, 49 + n, 1, |_, _| {});
            }
            assert!((off(&h) - was) * by < -30., "{name}: {was} to {}", off(&h));
            h.lift();
            film(&mut h, &name, 60, 60, |_, _| {});
            assert!(asked(&mut mac).is_empty() && word(&h) == "Medium", "{name}: nothing is set by that");
        }
    }

    /// What it costs, for a look at it (`--nocapture`): a phone is some fifteen times slower.
    #[test]
    fn what_the_slider_costs() {
        let _look = studio();
        let (mut h, _mac) = open(says_models(1, "codex", ("gpt-6.2-sol", "medium"), None), false);
        let mut took = [(Duration::ZERO, 0u32); 2];
        for part in 0..2 {
            let (x, y) = h.down_on(&if part == 0 { one("gpt-6.1-terra") } else { Hit::Level });
            if part == 0 {
                h.lift();
            }
            for n in 0..24 {
                if part == 1 {
                    h.move_to(x + 3. * n as f32, y);
                }
                h.now += Duration::from_millis(16);
                let t = Instant::now();
                if std::mem::take(&mut h.a.dirty) || parts(&h.a, &mut h.cv, &h.f, h.now).is_none() {
                    super::super::draw(&h.a, &mut h.cv, &h.f, h.now);
                }
                took[part] = (took[part].0 + t.elapsed(), took[part].1 + 1);
            }
        }
        println!("the list: {:?} a picture as a row opens, {:?} with the slider under a finger", took[0].0 / took[0].1, took[1].0 / took[1].1);
    }
}
