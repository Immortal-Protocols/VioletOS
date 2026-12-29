//! A long list that lays out and draws only the rows in its window, over the shared physics
//! (`scroll::Scroller`). The application keeps its data and draws its own rows; the list knows
//! where each row is, which are seen, which one a finger is on, and how far it scrolls.
//!
//! ```ignore
//! let mut list = List::new(6.0);                                  // 6 between two rows
//! list.window(x, top, w, foot - top);                             // where it is on the glass
//! list.rows(notes.iter().map(|n| (n.id, Height::About(64.0))));   // when the rows change
//! // every picture:
//! let does = list.step(now);                                      // on to this picture; a tap may be due
//! list.layout(|id| height_of(id));                                // asked only of `About` rows that come into view
//! list.draw(cv, |cv, row| draw_note(cv, row.key, row.x, row.y, row.w, row.h, row.pressed));
//! // every touch:
//! match list.touch(kind, x, y, t_us, now) { Does::Tapped(id) => open(id), .. }
//! ```
//!
//! - **Rows** have a key (an id, or a place in the list) and a height. A height is `Exact`, or it is
//!   `About` so much until the row comes into view and `layout` asks for it: words need not be broken
//!   into lines for rows nobody has seen. What stands in the window does not move when a row over it
//!   turns out higher or lower than was thought.
//! - **When the rows change** the first row in the window whose key is still there stays where it is,
//!   under a finger and in a throw too. A list that lies at its start stays at its start, and so shows
//!   what is new there. With places as keys (0, 1, 2 …) it is the offset that stays.
//! - **Touches** are either the list's (`touch`: `scroll::Held`'s press and flash, a tap, and a long
//!   press for who wants one), or the application leads `scroll` itself and asks `hit` what is there.
//! - **Cost.** A picture costs the rows that are seen and a binary search. A change of the rows costs
//!   one pass over them, and so does a height that was not as thought.
//!
//! Offsets are `f32`, as the Scroller's are: a list may be about a million points long (some 15 000
//! rows) before a step of it is coarser than a tenth of a device pixel.
use super::scroll::{Held, Lift, Scroller};
use super::tokens::{gesture, press};
use crate::device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};
use crate::Canvas;
use std::ops::Range;
use std::time::{Duration, Instant};

/// How high a row is (logical px).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Height {
    Exact(f32),
    /// About so high: `layout` asks when it comes into view.
    About(f32),
}

/// Where a jump puts its row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum To {
    /// At the upper edge of the window.
    Top,
    /// At its lower edge.
    Foot,
    /// Wherever it is nearer; nowhere, if all of it is seen.
    Near,
}

/// What a touch, or a moment, did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does<K> {
    Nothing,
    /// The next picture is another.
    Draws,
    Tapped(K),
    /// A finger rested on it (`long_press`); its lift taps nothing.
    Pressed(K),
}

/// A row in the window, as it is to be drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen<K> {
    pub key: K,
    /// Its place in the list.
    pub index: usize,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub pressed: bool,
}

/// The finger that is down in the list.
#[derive(Clone, Copy, Debug)]
struct Finger<K> {
    x: f32,
    y: f32,
    /// What it came down on, until it is a scroll.
    on: Option<K>,
    since: Instant,
    scrolls: bool,
}

pub struct List<K> {
    /// The physics. An application that has its own rules for touches leads it here (`down`, `sample`,
    /// `moved`, `up`, `cancel`); how long the list is, the list says.
    pub scroll: Scroller,
    keys: Vec<K>,
    /// Where each row begins, from the first one's top, and where one after the last would.
    tops: Vec<f64>,
    /// Its height is what it is, not what was thought.
    known: Vec<bool>,
    gap: f32,
    lead: f32,
    foot: f32,
    window: (f32, f32, f32, f32),
    /// A row the next `layout` puts at an edge, as soon as it knows how high it is.
    jump: Option<(usize, bool)>,
    /// The row that keeps its place in the next `layout`.
    stays: Option<usize>,
    held: Held<K>,
    finger: Option<Finger<K>>,
    /// A quick tap that waits for its flash.
    tap: Option<K>,
    long: bool,
    /// The last picture (`step`).
    at: Option<Instant>,
}

impl<K: Copy + PartialEq> List<K> {
    /// A list with nothing in it, its rows `gap` apart.
    pub fn new(gap: f32) -> Self {
        Self {
            scroll: Scroller::new(1.0, 0.0),
            keys: Vec::new(),
            tops: vec![0.0],
            known: Vec::new(),
            gap,
            lead: 0.0,
            foot: 0.0,
            window: (0.0, 0.0, 0.0, 0.0),
            jump: None,
            stays: None,
            held: Held::default(),
            finger: None,
            tap: None,
            long: false,
            at: None,
        }
    }

    /// Room over the first row and under the last one, which scrolls with them.
    pub fn pad(mut self, lead: f32, foot: f32) -> Self {
        (self.lead, self.foot) = (lead, foot);
        self
    }

    /// `touch` and `step` tell of a finger that rests on a row (`gesture.longPress`).
    pub fn long_press(mut self) -> Self {
        self.long = true;
        self
    }

    /// Where the list is on the glass. (Rows whose height depends on another width: give them again.)
    pub fn window(&mut self, x: f32, y: f32, w: f32, h: f32) {
        if self.window != (x, y, w, h) {
            self.window = (x, y, w, h);
            self.fit(false);
        }
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// The rows are these now (see the module's notes for what stays where it is).
    pub fn rows(&mut self, rows: impl IntoIterator<Item = (K, Height)>) {
        let seen: Vec<(K, f64)> = if self.scroll.offset() > 0.0 { self.seen().map(|i| (self.keys[i], self.tops[i])).collect() } else { Vec::new() };
        self.keys.clear();
        self.known.clear();
        self.tops.truncate(1);
        let mut y = 0.0;
        for (key, height) in rows {
            let (h, known) = match height {
                Height::Exact(h) => (h, true),
                Height::About(h) => (h, false),
            };
            y += (h.max(0.0) + self.gap) as f64;
            self.keys.push(key);
            self.known.push(known);
            self.tops.push(y);
        }
        (self.jump, self.stays) = (None, None);
        let kept = seen.into_iter().find_map(|(key, was)| Some((self.index(key)?, was)));
        let by = kept.map_or(0.0, |(i, was)| (self.tops[i] - was) as f32);
        self.stays = kept.map(|(i, _)| i);
        self.scroll.shifts(by);
        self.fit(by != 0.0);
        // what is pressed and gone is pressed no more
        let gone = |list: &Self, key: Option<K>| key.is_some_and(|k| list.index(k).is_none());
        if gone(self, self.tap.or(self.finger.and_then(|f| f.on))) {
            self.let_go();
        }
    }

    /// The place of a row in the list.
    pub fn index(&self, key: K) -> Option<usize> {
        self.keys.iter().position(|k| *k == key)
    }

    /// Put a row in the window, at once. A finger or a throw ends there. False: there is no such row.
    pub fn jump(&mut self, key: K, to: To) -> bool {
        let Some(i) = self.index(key) else { return false };
        let (top, foot) = (self.top(i), self.top(i) + self.height(i) as f64);
        let at = self.scroll.offset() as f64;
        let low = match to {
            To::Top => false,
            To::Foot => true,
            To::Near if top < at => false,
            To::Near if foot > at + self.window.3 as f64 => true,
            To::Near => return true,
        };
        self.put(i, low);
        self.jump = Some((i, low));
        true
    }

    /// The heights of the rows that came into view and were only thought of: `measure` is asked for
    /// each of them once. A list of `Exact` rows needs none of this.
    pub fn layout(&mut self, mut measure: impl FnMut(K) -> f32) {
        let mut stays = self.stays.take();
        if let Some((i, low)) = self.jump.take() {
            if !self.known[i] {
                let h = measure(self.keys[i]);
                self.learn(i, h);
            }
            self.put(i, low);
            stays = Some(i);
        }
        // (one row keeps its place through all of it: the first whose height was known before, or the first there is)
        let seen = self.seen();
        let stays = stays.or_else(|| seen.clone().find(|&i| self.known[i])).unwrap_or(seen.start);
        while let Some(i) = self.seen().find(|&i| !self.known[i]) {
            let h = measure(self.keys[i]);
            let by = self.learn(i, h);
            // (over that row it grows upward)
            let over = by != 0.0 && i < stays;
            if over {
                self.scroll.shifts(by);
            }
            self.fit(over);
        }
    }

    /// The rows in the window.
    pub fn seen(&self) -> Range<usize> {
        let (n, from) = (self.keys.len(), self.shown());
        let to = from + self.window.3 as f64;
        let first = self.tops[1..].partition_point(|&end| end - self.gap as f64 <= from);
        let last = self.tops[..n].partition_point(|&top| top < to);
        first..last.max(first)
    }

    /// Draw the rows in the window, cut at its edges.
    pub fn draw(&self, cv: &mut Canvas, mut row: impl FnMut(&mut Canvas, Seen<K>)) {
        let (x, y, w, h) = self.window;
        let outer = cv.clip();
        cv.set_clip(outer.intersect(super::bounds(x, y, w, h)));
        // (all of them go by whole device pixels together, their words too)
        let shift = cv.shift_by(-super::px(self.scroll.shown()));
        let pressed = self.held.shown();
        for i in self.seen() {
            let key = self.keys[i];
            row(cv, Seen { key, index: i, x, y: y + (self.tops[i] - self.shown()) as f32, w, h: self.height(i), pressed: pressed == Some(key) });
        }
        cv.set_shift_y(shift);
        cv.set_clip(outer);
    }

    /// The row at a place on the glass, and how far under its top that is. None: beside the window, or
    /// between two rows.
    pub fn hit(&self, x: f32, y: f32) -> Option<(K, f32)> {
        if !self.inside(x, y) {
            return None;
        }
        let at = (y - self.window.1) as f64 + self.shown();
        let i = self.tops.partition_point(|&top| top <= at).checked_sub(1)?;
        let under = (at - self.tops[i]) as f32;
        (i < self.keys.len() && under < self.height(i)).then(|| (self.keys[i], under))
    }

    /// A touch (`t_us`: `scroll::stamp`). One that comes down beside the window is not the list's.
    pub fn touch(&mut self, kind: u16, x: f32, y: f32, t_us: u64, now: Instant) -> Does<K> {
        match kind {
            TOUCH_DOWN => {
                // (a tap whose flash is not over yet is acted on before the next one)
                let due = self.due(now, true);
                self.finger = None;
                if self.inside(x, y) {
                    let caught = self.scroll.down(y, t_us, now);
                    let on = if caught { None } else { self.hit(x, y).map(|(key, _)| key) };
                    self.held.down(on, true, now);
                    self.finger = Some(Finger { x, y, on, since: now, scrolls: caught });
                }
                due
            }
            TOUCH_MOVE => {
                let Some(finger) = &mut self.finger else { return Does::Nothing };
                finger.scrolls |= (y - finger.y).abs() > gesture::SLOP;
                let (scrolls, away) = (finger.scrolls, (x - finger.x).hypot(y - finger.y) > press::CANCEL_DISTANCE);
                if scrolls || away {
                    finger.on = None;
                }
                let let_go = (scrolls || away) && self.held.cancel();
                if scrolls {
                    self.scroll.moved(y, t_us);
                } else {
                    self.scroll.sample(y, t_us);
                }
                if scrolls || let_go { Does::Draws } else { Does::Nothing }
            }
            TOUCH_UP => {
                let Some(finger) = self.finger.take() else { return Does::Nothing };
                self.scroll.up(t_us, now);
                match self.held.lift(now) {
                    Lift::Now(key) => Does::Tapped(key),
                    Lift::Flash(key) => {
                        self.tap = Some(key);
                        Does::Draws
                    }
                    Lift::Nothing if finger.scrolls => Does::Draws,
                    Lift::Nothing => Does::Nothing,
                }
            }
            _ => Does::Nothing,
        }
    }

    /// The touch is somebody else's now (a page that is swiped back): nothing is pressed.
    pub fn cancel(&mut self, now: Instant) {
        self.finger = None;
        self.scroll.cancel(now);
        self.let_go();
    }

    /// On to the picture of `now`: before `layout` and `draw`, whenever one is drawn or `wait` is over.
    pub fn step(&mut self, now: Instant) -> Does<K> {
        self.at = Some(now);
        let moved = self.scroll.moving();
        self.scroll.step(now);
        if let Does::Tapped(key) = self.due(now, false) {
            return Does::Tapped(key);
        }
        let shown = self.held.step(now).is_some();
        if let (true, Some(Finger { on: Some(key), since, .. })) = (self.long, self.finger) {
            if now.saturating_duration_since(since) >= LONG {
                self.let_go();
                return Does::Pressed(key);
            }
        }
        if moved || shown { Does::Draws } else { Does::Nothing }
    }

    /// The next picture is another.
    pub fn moving(&self) -> bool {
        self.scroll.moving()
    }

    /// How long until `step` has something to do though nothing moves, if it will.
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        let long = self.finger.filter(|f| self.long && f.on.is_some()).map(|f| (f.since + LONG).saturating_duration_since(now));
        self.held.wait(now).into_iter().chain(long).min()
    }

    fn inside(&self, x: f32, y: f32) -> bool {
        let (wx, wy, w, h) = self.window;
        x >= wx && x < wx + w && y >= wy && y < wy + h
    }

    /// What is at the window's upper edge, from the first row's top, as it is drawn.
    fn shown(&self) -> f64 {
        self.scroll.shown() as f64 - self.lead as f64
    }

    /// Where the offset is when a row's top is at the window's.
    fn top(&self, i: usize) -> f64 {
        self.tops[i] + self.lead as f64
    }

    fn height(&self, i: usize) -> f32 {
        (self.tops[i + 1] - self.tops[i]) as f32 - self.gap
    }

    /// A quick tap whose flash is over.
    fn due(&mut self, now: Instant, force: bool) -> Does<K> {
        match self.held.due(now, force) {
            Some(key) => {
                self.tap = None;
                Does::Tapped(key)
            }
            None => Does::Nothing,
        }
    }

    fn let_go(&mut self) {
        self.held.cancel();
        self.tap = None;
        if let Some(finger) = &mut self.finger {
            finger.on = None;
        }
    }

    /// A row is so high. By how much that is more than was thought.
    fn learn(&mut self, i: usize, h: f32) -> f32 {
        self.known[i] = true;
        let by = h.max(0.0) - self.height(i);
        if by != 0.0 {
            self.tops[i + 1..].iter_mut().for_each(|top| *top += by as f64);
        }
        by
    }

    /// A row to the window's upper edge, or its lower one.
    fn put(&mut self, i: usize, low: bool) {
        let at = self.top(i) + if low { (self.height(i) - self.window.3) as f64 } else { 0.0 };
        self.scroll.set(at as f32);
        self.finger = None;
        self.let_go();
        self.fit(false);
    }

    /// The physics is told how far the list goes; `shifted`: and that all of it is elsewhere.
    fn fit(&mut self, shifted: bool) {
        let rows = if self.is_empty() { 0.0 } else { self.tops[self.len()] - self.gap as f64 };
        let most = rows + (self.lead + self.foot - self.window.3) as f64;
        self.scroll.goes_to(self.window.3, most as f32, shifted, self.at);
    }
}

const LONG: Duration = Duration::from_millis(gesture::LONG_PRESS as u64);

#[cfg(test)]
mod tests;
