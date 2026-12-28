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
mod tests;
