//! The line that says where the next letter goes. There is one in the whole system, and it is drawn here, whoever draws the words (27 December
//! 2026, the owner: "First of all the cursor too think and too short").
//!
//! It is 2 wide and 2 higher than the letters' own box, not than the line they stand in: 21 for letters of 16, 18.5 for 14, 22 for 17 (`tall`).
//! Its middle is the middle of a capital, so it stands as far over the letters as under them. Its ends are half round, and all of it lies on
//! whole pixels of the glass, wherever the words end. The ends of what is taken are the same line with a round head on it (draw.rs).
//!
//! It stands still while one types, and under a finger. Then it goes and comes softly, once a second: `ON` there, `FADES` on its way out,
//! `OFF` away, `FADES` on its way back (UIKit's own numbers, read out of `_UITextCursorBlinkAnimation`; no code of it is here).
//!
//! An application with a `Field` has all of that. One that writes only at the end of a line, without a `Field`, draws it with `behind`. One that keeps its caret itself has a
//! `Caret`, says where that belongs (`stands`, `goes`), and draws it with `caret`:
//!
//! ```ignore
//! if typed { self.caret.stands(x, line, now) } else { self.caret.goes(x, line, now) }
//! moves |= self.caret.step(now);
//! select::caret(cv, f, style, left + self.caret.x(), top_of(self.caret.line()), ink, self.caret.there(now));
//! ```
use crate::{
    faceplate::{self as fp, spring::{spring, Motion}, tokens::Spring, Style, Typography, SCALE},
    Canvas, Color, Rect,
};
use std::{cell::Cell, time::{Duration, Instant}};

/// How wide it is (points).
pub const WIDE: f32 = 2.0;
/// The box of letters that are 1 high, from the top of the highest one to the foot of the lowest; and how much higher than that it is.
const BOX: f32 = 1.1875;
const MORE: f32 = 2.0;
/// An empty field has it so far before the place where its words will begin: there the hint begins too, and it touches no letter of that.
pub const BEFORE: f32 = 3.0;
/// Between two letters it stands in the middle of the room between them. Where there is a letter on one side only it stands so much nearer to the other: it touches none.
const CLEAR: f32 = 1.0;
/// How far beside the end of a letter it stands, by what is before it and what is after it in its line.
pub fn clear(before: Option<char>, after: Option<char>) -> f32 {
    let free = |c: Option<char>| c.is_none_or(char::is_whitespace);
    match (free(before), free(after)) {
        (false, true) => CLEAR,
        (true, false) => -CLEAR,
        _ => 0.0,
    }
}
/// In a line it glides to another place no further away than a word is long; to all others it does not travel, it is there.
const NEAR: f32 = 72.0;
const GLIDES: Spring = spring(0.09, 1.0);
/// How long it is there, on its way out and back, and away (seconds).
const ON: f32 = 0.5;
const FADES: f32 = 0.15;
const OFF: f32 = 0.2;

/// How high it is beside letters of this size, in whole pixels of the glass.
fn tall(size: f32) -> i32 {
    ((BOX * size + MORE) * SCALE).round() as i32
}
/// Where it stands: from which row of the glass to which, beside words whose line begins at `top` (points, as for `Typography::label`).
fn rows(cv: &Canvas, f: &Typography, style: &Style, top: f32) -> (i32, i32) {
    let (foot, capital) = f.capital(style, top, cv.shift_y());
    let high = tall(style.size);
    let from = (foot as f32 - capital / 2.0 - high as f32 / 2.0).round() as i32;
    (from, from + high)
}

/// Draw it at x, the place between two letters (its middle stands there), beside words whose line begins at `top`; `there` of it, 0 to 1.
pub fn caret(cv: &mut Canvas, f: &Typography, style: impl Into<Style>, x: f32, top: f32, ink: Color, there: f32) {
    let style = style.into();
    if there <= 0.0 {
        return;
    }
    let (from, to) = rows(cv, f, &style, top);
    stands(cv, fp::px(x), from, to, ink, there);
}
/// The same line from one row of the glass to another, its middle on the edge between the pixels `x - 1` and `x`.
pub(super) fn stands(cv: &mut Canvas, x: i32, from: i32, to: i32, ink: Color, there: f32) {
    let half = (WIDE * SCALE / 2.0).round() as i32;
    let r = half as f32;
    for y in from..to {
        // (how far this row is beyond the middle of the round end it is in)
        let out = (r - 0.5 - (y - from).min(to - 1 - y) as f32).max(0.0);
        let reach = (r * r - out * out).max(0.0).sqrt();
        for n in 0..half {
            let cover = (reach - n as f32).clamp(0.0, 1.0) * there.min(1.0);
            cv.blend(x + n, y, ink, cover);
            cv.blend(x - 1 - n, y, ink, cover);
        }
    }
}
/// What of the glass it covers there (device pixels).
pub fn caret_box(cv: &Canvas, f: &Typography, style: impl Into<Style>, x: f32, top: f32) -> Rect {
    let (from, to) = rows(cv, f, &style.into(), top);
    let half = (WIDE * SCALE / 2.0).round() as i32;
    Rect::new(fp::px(x) - half, from, fp::px(x) + half, to)
}

/// How much of it is there, `still` seconds after it was moved or something was written behind it. For whoever wants nothing to move it stays.
pub fn breath(still: f32) -> f32 {
    if fp::look().is("reduce", "on") {
        return 1.0;
    }
    let t = still.max(0.0) % (ON + 2.0 * FADES + OFF);
    if t < ON {
        1.0
    } else if t < ON + FADES + OFF {
        (1.0 - (t - ON) / FADES).max(0.0)
    } else {
        ((t - ON - FADES - OFF) / FADES).min(1.0)
    }
}
/// How long until there is another picture of it, `still` seconds after it was moved: at once while it goes or comes.
pub fn changes(still: f32) -> Option<Duration> {
    if fp::look().is("reduce", "on") {
        return None;
    }
    let t = still.max(0.0) % (ON + 2.0 * FADES + OFF);
    let left = if t < ON { ON - t } else if (ON + FADES..ON + FADES + OFF).contains(&t) { ON + FADES + OFF - t } else { 0.0 };
    Some(Duration::from_secs_f32(left).max(crate::frame::due()))
}

/// Where the caret of a text is, how it gets there, and since when it is still.
#[derive(Clone, Copy, Debug, Default)]
pub struct Caret {
    x: Motion,
    line: usize,
    since: Option<Instant>,
}
impl Caret {
    /// It is there (points along the line `line`), at once: something was typed or taken away before it.
    pub fn stands(&mut self, x: f32, line: usize, now: Instant) {
        if self.is_new(x, line) {
            (self.line, self.since) = (line, Some(now));
            self.x.set(x);
        }
    }
    /// It belongs there now, and the words are the same: in its line it glides to a place that is near.
    pub fn goes(&mut self, x: f32, line: usize, now: Instant) {
        if self.is_new(x, line) {
            let glides = self.since.is_some() && self.line == line && (x - self.x.value).abs() <= NEAR && !fp::look().is("reduce", "on");
            (self.line, self.since) = (line, Some(now));
            if glides { self.x.aim_at(x, now) } else { self.x.set(x) }
        }
    }
    fn is_new(&self, x: f32, line: usize) -> bool {
        self.since.is_none() || self.line != line || self.x.target != x
    }
    /// A finger has it, or something is written behind it: it stands still from now on.
    pub fn still(&mut self, now: Instant) {
        self.since = Some(now);
    }
    /// Its line begins further left by `by` (it ends at the right, say): it stays where it is on the glass.
    pub fn shifts(&mut self, by: f32) {
        if self.x.moving() { self.x.value += by } else { self.x.set(self.x.value + by) }
    }
    /// One frame further. True while it is on its way.
    pub fn step(&mut self, now: Instant) -> bool {
        // (what comes to rest in this frame is drawn in it)
        let was = self.x.moving();
        self.x.advance(now, &GLIDES, 0.2);
        was || self.x.moving()
    }
    pub fn moving(&self) -> bool {
        self.x.moving()
    }
    pub fn x(&self) -> f32 {
        self.x.value
    }
    /// Where it goes.
    pub fn to(&self) -> f32 {
        self.x.target
    }
    pub fn line(&self) -> usize {
        self.line
    }
    fn been(&self, now: Instant) -> f32 {
        self.since.map_or(0.0, |at| now.saturating_duration_since(at).as_secs_f32())
    }
    /// How much of it is there at `now`.
    pub fn there(&self, now: Instant) -> f32 {
        if self.x.moving() { 1.0 } else { breath(self.been(now)) }
    }
    /// How long until there is another picture of it.
    pub fn due(&self, now: Instant) -> Option<Duration> {
        if self.x.moving() { Some(crate::frame::due()) } else { changes(self.been(now)) }
    }
}

/// The caret of an application that writes only at the end of a line, and has no `Field` for it: what it stands behind and where, since when, how much of it was drawn.
#[derive(Clone, Copy)]
struct Behind {
    words: u64,
    at: Rect,
    since: Instant,
    /// When it was drawn last, and how much of it.
    last: Instant,
    drawn: f32,
}
thread_local! {
    static BEHIND: Cell<Option<Behind>> = const { Cell::new(None) };
    /// The application asks when it is another picture (`behind_turns`).
    static TURNS: Cell<bool> = const { Cell::new(false) };
}
/// The caret behind `text`, which begins at x on the line that begins at `top`; before it where a hint stands in the place of words. There is one on a screen at a time.
pub fn behind(cv: &mut Canvas, f: &Typography, style: impl Into<Style>, text: &str, x: f32, top: f32, ink: Color) {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let style = style.into();
    let x = x + if text.is_empty() { -BEFORE } else { f.width(style, text) + clear(text.chars().next_back(), None) };
    let mut h = DefaultHasher::new();
    text.hash(&mut h);
    let (words, at, now) = (h.finish(), caret_box(cv, f, style, x, top), crate::frame::time());
    // (one that nobody has drawn for a while comes with a field that is written in anew: it is there at first)
    let since = BEHIND.get().filter(|b| b.words == words && b.at == at && now.saturating_duration_since(b.last) < Duration::from_secs(1)).map_or(now, |b| b.since);
    let drawn = if TURNS.get() { breath(now.saturating_duration_since(since).as_secs_f32()) } else { 1.0 };
    BEHIND.set(Some(Behind { words, at, since, last: now, drawn }));
    caret(cv, f, style, x, top, ink, drawn);
}
/// While somebody writes: how long until that caret is another picture, and where it stands if it is one by now. An application that asks once a turn, waits no longer than
/// that and draws again there (or all of its page: that is so some 18 times a second) has one that goes and comes; in every other one it stands.
pub fn behind_turns() -> (Duration, Option<Rect>) {
    let Some(b) = BEHIND.get().filter(|_| TURNS.replace(true)) else { return (Duration::from_millis(100), None) };
    let still = crate::frame::time().saturating_duration_since(b.since).as_secs_f32();
    let is = breath(still);
    let another = (is - b.drawn).abs() > 0.02 || is != b.drawn && (is == 0.0 || is == 1.0);
    (changes(still).unwrap_or(Duration::from_secs(1)), another.then_some(b.at))
}

#[cfg(test)]
mod tests;
