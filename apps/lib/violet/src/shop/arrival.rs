//! Something comes to the phone, and its page shows it: in the picture on the page's phone, and on the page's one key under it.
//!
//! (The owner, 25 December, of a key that filled like water: "all this wave going is ugly, not subtle and nice really, all bad. New ones
//! please". Of another movement: "really soft blur, sexy, satisfying". And of Violet's words: "some nice animation to it, like iOS on
//! ChatGPT".)
//!
//! **The picture comes into focus.** As soon as the key is touched it goes softly out of focus, and it comes back with what comes: how
//! clear it is follows the real share on a spring, and never goes back. Every quarter of the way takes half of the blur away, so each
//! looks as long as the one before. While nothing new is known it goes on by itself, slower and slower, and never to the end: a line that
//! stops and goes does not make it stand. When all of it has come something is still missing, and that comes when it is in its place: then it
//! is the picture itself. What went wrong brings it back at once.
//!
//! **The key stays as it is**, where it is and black; only what it says changes: one word goes out of focus, the next comes into it. While
//! something goes on its word is quiet and a light runs through it (faceplate/glint.rs), and at the key's right end stands how much of it
//! is there. That figure is what is known and nothing else: it does not go on by itself, and where nobody knows it there is none.
use super::{
    parts::{self as p, Look, Says, There},
    pics,
};
use crate::{
    faceplate::{
        glint,
        spring::{bezier, spring, Motion},
        studio as st,
        tokens::Spring,
        touch::Pressed,
        Typography,
    },
    Canvas, Color,
};
use std::time::{Duration, Instant};

/// So far out of focus the picture goes (points), and so often that is halved on all of its way back.
const BLUR: f32 = 16.0;
const HALVES: f32 = 4.0;
/// It goes out of focus, or comes back at once; it follows what comes. And what is on the key: its figure, which is close to what is
/// known, and its ground, from black to grey or back.
const RUNS: Spring = spring(0.45, 1.0);
const FOLLOWS: Spring = spring(0.60, 1.0);
const KEY: Spring = spring(0.36, 1.0);
/// So much of the way is done when all of it has come; the rest is its way into its place.
const COMES: f32 = 0.76;
/// So much is done as soon as something is on its way; and so little is left of the picture when what comes may bring it back.
const CREEP: f32 = 0.06;
const OUT: f32 = 0.015;
/// While nothing new is known: in so many seconds it has gone two thirds of the way it may go, at least so much in a second, and never
/// farther than this, where one still sees that something is missing. Before the first byte it may go only as far as `BEFORE`.
const ON: f32 = 6.0;
const LEAST: f32 = 0.004;
const MOST: f32 = 0.86;
const BEFORE: f32 = 0.16;
/// How far it may go by itself when it is this far: the nearer the end, the more of the rest.
fn toward(done: f32) -> f32 {
    if done <= 0.0 { BEFORE } else { done + (MOST - done).max(0.0) * (0.3 + 0.7 * done) }
}
/// From here on the picture is sharp to the eye (a tenth of a point is left): what the key says next need not wait for the rest.
const THERE: f32 = 0.966;
/// A word leaves, then the next one comes, each where it stands: seconds, and points out of focus.
const LEAVES: f32 = 0.12;
const COMES_IN: f32 = 0.26;
const WORD_BLUR: f32 = 5.0;
/// The figure ends so far from the key's right end.
const FIGURE_IN: f32 = 20.0;
/// No more than this goes by for it from one frame to the next: longer than that its page was not in front, and its time stood still.
const FRAME: Duration = Duration::from_millis(50);

/// How far out of focus the picture is when so much of its way is done (points).
fn blur(done: f32) -> f32 {
    let end = 0.5f32.powf(HALVES);
    BLUR * (0.5f32.powf(HALVES * done.clamp(0.0, 1.0)) - end) / (1.0 - end)
}

/// What the key is to be.
#[derive(Clone, PartialEq, Debug)]
pub enum Goal {
    /// The page's one key: black.
    Key(Says),
    /// A grey one that can be pressed, and one that only says how things stand.
    Quiet(Says),
    Off(Says),
    /// Something comes: so much of it is there, 0 to 1.
    Comes(Says, f32),
    /// All of it has come and goes into its place, or waits for a yes: nobody knows how long that takes.
    Lands(Says),
    /// The page's one key again: what was asked for did not come. (`Key` after `Comes`: it did.)
    Back(Says),
}
impl Goal {
    pub fn says(&self) -> &Says {
        match self {
            Goal::Key(s) | Goal::Quiet(s) | Goal::Off(s) | Goal::Comes(s, _) | Goal::Lands(s) | Goal::Back(s) => s,
        }
    }
    /// How much of what comes is there; None: nothing comes.
    pub fn share(&self) -> Option<f32> {
        match self {
            Goal::Comes(_, share) => Some(share.clamp(0.0, 1.0)),
            Goal::Lands(_) => Some(1.0),
            _ => None,
        }
    }
    fn word(&self) -> Word {
        let kind = match self {
            Goal::Key(_) | Goal::Back(_) => Kind::Black,
            Goal::Quiet(_) => Kind::Grey,
            Goal::Off(_) => Kind::Faint,
            Goal::Comes(..) => Kind::Counts,
            Goal::Lands(_) => Kind::Works,
        };
        Word { says: self.says().clone(), kind }
    }
}

/// How the picture on the page's phone is seen: so many points out of focus, and whether that is another picture than a frame ago.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Focus {
    pub blur: f32,
    pub moves: bool,
}
impl Focus {
    /// Whether anything is to be seen of that.
    pub fn soft(&self) -> bool {
        pics::step(self.blur) > 0
    }
}

/// What stands on the key, and how: on black, on grey, on grey only to say how things are; while something goes on, with a figure or without.
#[derive(Clone, PartialEq, Debug)]
struct Word {
    says: Says,
    kind: Kind,
}
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Black,
    Grey,
    Faint,
    Counts,
    Works,
}
impl Word {
    fn counts(&self) -> bool {
        self.kind == Kind::Counts
    }
    fn works(&self) -> bool {
        matches!(self.kind, Kind::Counts | Kind::Works)
    }
    fn on_black(&self) -> bool {
        self.kind == Kind::Black || self.works()
    }
}

#[derive(Clone)]
pub struct Arrival {
    word: Word,
    /// What stood there before, and since when it leaves; from when on a light runs through the word that stands there.
    was: Option<(Word, Instant)>,
    lit: Instant,
    /// How much of its way into focus the picture has done: 1, it is the picture.
    done: Motion,
    by: &'static Spring,
    /// How black the key is, 0 to 1.
    black: Motion,
    /// Something comes, and how much of it is there. The picture goes out of focus first (`leaves`). Then it goes after `goes`.
    comes: Option<f32>,
    leaves: bool,
    goes: f32,
    /// What the figure says: it goes after what is there, and never past it.
    count: Motion,
    /// What the key says once the picture is clear.
    then: Option<Word>,
    arrived: Option<Instant>,
    /// Whether the key and the picture are others than a frame ago.
    moves: [bool; 2],
    /// The frame it was drawn for last, and its own time: all others here are of that one.
    frame: Instant,
    now: Instant,
    /// Nothing is to move by itself: it is at once what it is to be.
    still: bool,
    night: bool,
}

impl Arrival {
    /// It stands there as it is to be.
    pub fn new(goal: &Goal) -> Arrival {
        let (now, word, comes) = (crate::frame::time(), goal.word(), goal.share());
        let done = comes.map_or(1.0, |share| (COMES * share).max(CREEP));
        Arrival {
            was: None,
            lit: now,
            done: Motion::at(done),
            by: &FOLLOWS,
            black: Motion::at(if word.on_black() { 1.0 } else { 0.0 }),
            comes,
            leaves: false,
            goes: done,
            count: Motion::at(comes.unwrap_or(0.0)),
            then: None,
            arrived: None,
            moves: [false; 2],
            frame: now,
            now,
            still: false,
            night: false,
            word,
        }
    }
    /// On a black page the key is white.
    pub fn night(mut self) -> Arrival {
        self.night = true;
        self
    }
    /// Its page comes up again: it stands there as things are now. (What was clear of the picture already stays so.)
    pub fn again(&mut self, goal: &Goal) {
        let went = self.comes.and(goal.share()).map(|_| self.goes);
        *self = Arrival { night: self.night, ..Arrival::new(goal) };
        if let Some(went) = went {
            self.goes = self.goes.max(went);
            self.done.set(self.goes);
        }
    }

    fn say(&mut self, word: Word) {
        if self.word == word {
            return;
        }
        let old = std::mem::replace(&mut self.word, word);
        self.lit = self.now;
        if !self.still {
            // (one that is not even there yet does not leave first: the one before it goes on leaving)
            let leaving = self.was.take().filter(|(_, at)| self.since(*at) < LEAVES);
            let was = leaving.unwrap_or((old, self.now));
            self.lit = was.1 + Duration::from_secs_f32(LEAVES + COMES_IN);
            self.was = Some(was);
        }
        self.moves[0] = true;
    }
    fn to(&mut self, done: f32, by: &'static Spring) {
        self.by = by;
        self.done.aim_at(done, self.now);
    }
    fn since(&self, at: Instant) -> f32 {
        self.now.saturating_duration_since(at).as_secs_f32()
    }

    /// One frame further, on its way to what it is to be; `still`: at once, for whoever wants nothing to move. True while something of it
    /// moves.
    pub fn go(&mut self, goal: &Goal, now: Instant, still: bool) -> bool {
        self.still = still;
        let (key, picture, light) = ((self.figure(), self.black.value), pics::step(self.focus().blur), self.light());
        let dt = now.saturating_duration_since(self.frame).min(FRAME);
        (self.frame, self.now) = (now, self.now + dt);
        self.moves = [false; 2];
        self.aim(goal);
        if self.still {
            self.done.set(self.comes.map_or(1.0, |share| (COMES * share).max(CREEP)));
            self.black.set(self.black.target);
            self.count.set(self.count.target);
        }
        self.go_on(dt.as_secs_f32());
        self.done.advance(self.now, self.by, 0.0008);
        self.black.advance(self.now, &KEY, 0.004);
        self.count.advance(self.now, &KEY, 0.002);
        if self.done.value >= THERE && self.comes.is_none() {
            self.ends();
        }
        self.moves[0] |= key != (self.figure(), self.black.value) || self.was.is_some() || self.word.works() && glint::moves(light, self.light());
        self.moves[1] = picture != pics::step(self.focus().blur);
        if self.was.as_ref().is_some_and(|(_, at)| self.since(*at) >= LEAVES + COMES_IN) {
            self.was = None;
        }
        self.moving()
    }
    fn aim(&mut self, goal: &Goal) {
        let (word, came) = (goal.word(), self.comes.is_some() || self.then.is_some());
        self.black.aim_at(if word.on_black() { 1.0 } else { 0.0 }, self.now);
        match goal {
            Goal::Comes(..) | Goal::Lands(_) => {
                let share = goal.share().unwrap_or_default();
                if self.comes.is_none() {
                    // (all of it goes out of focus first, however fast it comes: that is one movement, not two)
                    (self.leaves, self.goes, self.arrived) = (true, 0.0, None);
                    self.count.set(0.0);
                    self.to(0.0, &RUNS);
                }
                let share = share.max(self.comes.unwrap_or(0.0));
                (self.comes, self.then) = (Some(share), None);
                self.count.aim_at(share, self.now);
                self.say(word);
            }
            // all of it is in its place: the picture is clear first, and then the key says so
            Goal::Key(_) if came => {
                (self.comes, self.then) = (None, Some(word));
                self.leaves = false;
                self.to(1.0, &FOLLOWS);
                self.count.aim_at(1.0, self.now);
            }
            _ => {
                (self.comes, self.then) = (None, None);
                self.leaves = false;
                self.to(1.0, &RUNS);
                self.say(word);
            }
        }
    }
    /// The picture goes after what has come, and on from there.
    fn go_on(&mut self, dt: f32) {
        let Some(share) = self.comes.filter(|_| !self.still) else { return };
        if self.leaves {
            if self.done.value > OUT {
                return;
            }
            (self.leaves, self.goes) = (false, CREEP);
        }
        let on = ((toward(COMES * share) - self.goes) / ON).max(LEAST) * dt;
        self.goes = (self.goes + on).min(MOST).max(COMES * share).max(self.goes);
        self.to(self.goes, &FOLLOWS);
    }
    /// The picture is clear: what stands on the key now says so.
    fn ends(&mut self) {
        if let Some(word) = self.then.take() {
            self.arrived = (!self.still).then_some(self.now);
            self.count.set(1.0);
            self.say(word);
        }
    }

    pub fn moving(&self) -> bool {
        self.comes.is_some() && !self.still || self.done.moving() || self.black.moving() || self.count.moving() || self.was.is_some()
    }
    /// Whether the key looks otherwise than a frame ago.
    pub fn changed(&self) -> bool {
        self.moves[0]
    }
    /// It is there, since this frame: that can be felt.
    pub fn arrived(&self) -> bool {
        self.arrived == Some(self.now)
    }
    /// How the picture is seen now.
    pub fn focus(&self) -> Focus {
        Focus { blur: blur(self.done.value), moves: self.moves[1] }
    }
    /// What the key says now.
    pub fn says(&self) -> &Says {
        &self.word.says
    }
    /// The key's ground: what opens out of it begins with that.
    pub fn ground(&self) -> Color {
        self.look().rest
    }

    /// Seconds since the light began to run through the word; 0: it does not.
    fn light(&self) -> f64 {
        if self.still { 0.0 } else { self.now.saturating_duration_since(self.lit).as_secs_f64() }
    }
    fn figure(&self) -> u32 {
        (self.count.value.clamp(0.0, 1.0) * 100.0).round() as u32
    }
    /// The key on black, and on grey.
    fn looks(&self) -> [Look; 2] {
        if self.night { [Look::WHITE, Look::NIGHT] } else { [Look::DARK, Look::LIGHT] }
    }
    /// And as it is now, on its way from one to the other.
    fn look(&self) -> Look {
        let ([black, grey], b) = (self.looks(), self.black.value.clamp(0.0, 1.0));
        Look { rest: crate::mix(grey.rest, black.rest, b), down: crate::mix(grey.down, black.down, b), ..black }
    }

    /// The key at (x, y), `w` wide, under a finger as `pressed` says; `t`: the time Violet's ring turns by.
    pub fn draw(&self, cv: &mut Canvas, f: &Typography, at: [f32; 3], pressed: Pressed, t: f64) {
        p::key_ground(cv, at, st::FOOT_CORNER, self.look(), pressed);
        // which word is to be seen, which is the other one, and how much of it is there: the one that leaves, then the one that comes
        let (word, other, there) = match &self.was {
            None => (&self.word, None, There::WHOLE),
            Some((was, since)) => {
                let (leaves, there) = change(self.since(*since));
                if leaves { (was, Some(&self.word), there) } else { (&self.word, Some(was), there) }
            }
        };
        let [black, grey] = self.looks();
        let quiet = crate::mix(black.ink, black.rest, p::QUIET);
        let ink = match word.kind {
            Kind::Black => black.ink,
            Kind::Grey => grey.ink,
            Kind::Faint => if self.night { Look::NIGHT_OFF.ink } else { Look::OFF.ink },
            Kind::Counts | Kind::Works => quiet,
        };
        if word.works() && there == There::WHOLE {
            p::key_light(cv, f, at, &word.says, quiet, black.ink, self.light());
        } else {
            p::key_words(cv, f, at, &word.says, ink, t, there);
        }
        if word.counts() {
            // (from one word that has it to the next one it stands where it is)
            let there = if other.is_some_and(Word::counts) { There::WHOLE } else { there };
            p::key_figure(cv, f, [at[0] + at[2] - FIGURE_IN, at[1]], &format!("{}%", self.figure()), quiet, there);
        }
    }
}

/// Draws a key that says `first` as it will look on its way to `next`, once, on a canvas nobody sees: what a phone does the first time
/// takes it many times as long (the letters are drawn, the program itself is read from storage), and the first time is when a finger
/// has just come down. For a moment in which nothing moves. (What the picture takes: pics.rs `soften`.)
pub fn rehearse(cv: &mut Canvas, f: &Typography, at: [f32; 3], first: &Says, next: &Says) {
    let begin = crate::frame::time();
    let mut key = Arrival::new(&Goal::Key(first.clone()));
    for n in 0..18 {
        key.go(&Goal::Comes(next.clone(), 0.4), begin + n * FRAME, false);
        // (the old word leaves, the new one comes, it stands there, and the light is on its way through it)
        if matches!(n, 0..=5 | 17) {
            key.draw(cv, f, at, Pressed::default(), 0.0);
        }
    }
}

/// One word takes the place of another, `s` seconds on: whether it is still the one that leaves, and how much of that, or of the one that comes, is there.
fn change(s: f32) -> (bool, There) {
    if s < LEAVES {
        let gone = (s / LEAVES).clamp(0.0, 1.0);
        (true, There::clear(1.0 - gone * gone, WORD_BLUR))
    } else {
        (false, There::clear(bezier([0.2, 0.8, 0.2, 1.0], ((s - LEAVES) / COMES_IN).clamp(0.0, 1.0)), WORD_BLUR))
    }
}

/// The line under a key, or whatever else says something that changes with it: it does so as the key's own word does. (It was another line from one picture to the next, under a key whose word went out of focus and came back.)
#[derive(Clone, Debug, Default)]
pub struct Line {
    word: String,
    was: Option<(String, Instant)>,
    now: Option<Instant>,
}
impl Line {
    /// It says that, at once.
    pub fn stands(word: impl Into<String>) -> Line {
        Line { word: word.into(), ..Line::default() }
    }
    /// It is to say that from now on. True: it moves, or did until this picture.
    pub fn go(&mut self, to: &str, now: Instant, still: bool) -> bool {
        self.now = Some(now);
        let moved = self.was.is_some();
        self.was.take_if(|w| still || now.saturating_duration_since(w.1).as_secs_f32() >= LEAVES + COMES_IN);
        if self.word != to {
            let was = std::mem::replace(&mut self.word, to.into());
            // (one that was still leaving goes on leaving, and nobody saw the one that was to come)
            if !still && self.was.as_ref().is_none_or(|w| now.saturating_duration_since(w.1).as_secs_f32() >= LEAVES) {
                self.was = Some((was, now));
            }
        }
        moved || self.was.is_some()
    }
    /// What it says, and how much of that is there.
    pub fn seen(&self) -> (&str, There) {
        let Some(((was, since), now)) = self.was.as_ref().zip(self.now) else { return (&self.word, There::WHOLE) };
        let (leaves, there) = change(now.saturating_duration_since(*since).as_secs_f32());
        (if leaves { was } else { &self.word }, there)
    }
}

#[cfg(test)]
mod tests;
