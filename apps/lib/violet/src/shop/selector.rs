//! The white shape that says which of several is chosen, and that a finger takes from one to the next: one piece of code for every bar and card in the two stores. (The owner, 28 December 2026: "I also like that they have haptic feel
//! while changing the category, but the selector should also have some animation and feedback on that". Its measures: docs/design/os-store/v27.md, "The selector".)
//!
//! It has weight. A finger comes, and it is with it at once, a little larger than its place and over the edge of what it lies in, and what is written in it is larger too. It goes with the finger one to one. Fast, it is drawn out along its
//! way and as much slimmer across. Let go of, it falls into the nearest place, past it once, and is as large as that again. Tapped, it flies there in the same way. Where it says which of several pages is in front, it goes with
//! those as long as nobody touches it itself.
//!
//! It knows only the way it goes on, in points: along a bar that is x, down a card y. What it lies in draws it (`Seen`).
use crate::faceplate::{
    spring::{rubberband, spring, Motion},
    tokens::Spring,
};
use std::time::Instant;

/// One of the places it may lie on: the middle of that along its way, and how long it is there.
pub type Place = (f32, f32);

/// It is with a finger; let go of it falls into its place; it gets as large as under a finger, and small again.
const TAKES: Spring = spring(0.22, 0.86);
const FALLS: Spring = spring(0.36, 0.74);
const GROWS: Spring = spring(0.14, 0.90);
const SHRINKS: Spring = spring(0.38, 1.0);
/// Its pace is evened: a finger is told of in steps.
const PACE: Spring = spring(0.12, 1.0);
/// So much larger it is under a finger on every side, and so much what is written in it (`larger`).
const LARGER: f32 = 6.0;
const WRITTEN: f32 = 0.12;
/// Drawn out it is so much longer, and as much slimmer across, but never by more than this (what is as wide as a card would lose a fifth of that). At this pace (points a second) it is nearly two thirds of the way there.
const DRAWN: f32 = 0.25;
const SLIMMER: f32 = 10.0;
const FAST: f32 = 520.0;
/// Past the first and the last it gives so little.
const GIVES: f32 = 12.0;
/// Let go of, it is meant for where it would be after so long (s), but never for one that is further off than this: what is under the finger is what one chose.
const THROWN: f32 = 0.02;
const AT_MOST: f32 = 14.0;
/// It takes so much of a hand's speed along (points a second), and so much more for each point it still has to go.
const CARRIED: (f32, f32) = (200.0, 10.0);

#[derive(Clone, Copy, Debug, PartialEq)]
enum By {
    /// It lies in a place or goes to one; a finger has it there; it is where its pages are.
    Itself,
    Finger(f32),
    Pages,
}
#[derive(Clone, Debug)]
pub struct Selector {
    at: Motion,
    /// Who has it, and how far it still is from there.
    by: By,
    behind: Motion,
    grows: Motion,
    pace: Motion,
    was: Option<(f32, Instant)>,
    /// The place it belongs to, or is over.
    near: usize,
}
impl Default for Selector {
    fn default() -> Self {
        let rests = Motion::at(0.0);
        Selector { at: rests, by: By::Itself, behind: rests, grows: rests, pace: rests, was: None, near: 0 }
    }
}
/// How it is seen now.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Seen {
    /// Its middle along its way, and how long the place there is.
    pub mid: f32,
    pub long: f32,
    /// How much of a finger's size it has, and how far it is drawn out (0 to 1).
    pub grows: f32,
    pub drawn: f32,
}
impl Seen {
    /// At rest there.
    pub fn on((mid, long): Place) -> Seen {
        Seen { mid, long, ..Seen::default() }
    }
    /// From where to where it goes along its way.
    pub fn along(&self) -> (f32, f32) {
        let half = self.long / 2.0 * (1.0 + DRAWN * self.drawn) + LARGER * self.grows;
        (self.mid - half, self.mid + half)
    }
    /// How far it goes across, where its place has so much.
    pub fn across(&self, wide: f32) -> f32 {
        wide - (wide * (1.0 - 1.0 / (1.0 + DRAWN))).min(2.0 * SLIMMER) * self.drawn + 2.0 * LARGER * self.grows
    }
    /// How large what is written on the place at `mid` is while it is over that.
    pub fn larger(&self, mid: f32) -> f32 {
        let over = 1.0 - ((self.mid - mid).abs() / self.long.max(1.0)).min(1.0);
        1.0 + WRITTEN * self.grows.clamp(0.0, 1.0) * over * over * (3.0 - 2.0 * over)
    }
    /// So much of the way to another one of its kind.
    pub fn to(&self, other: Seen, t: f32) -> Seen {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Seen { mid: mix(self.mid, other.mid), long: mix(self.long, other.long), grows: mix(self.grows, other.grows), drawn: mix(self.drawn, other.drawn) }
    }
}
/// The place nearest to that.
pub fn nearest(places: &[Place], at: f32) -> usize {
    // (half of what is free between two of them belongs to each)
    (1..places.len()).rev().find(|&n| at >= (places[n - 1].0 + places[n - 1].1 / 2.0 + places[n].0 - places[n].1 / 2.0) / 2.0).unwrap_or(0)
}
/// How far along the places that is: 1.5 is in the middle between the second and the third.
pub fn between(places: &[Place], at: f32) -> f32 {
    let Some(last) = places.len().checked_sub(1).filter(|n| *n > 0) else { return 0.0 };
    let n = (1..last).rev().find(|&n| at >= places[n].0).unwrap_or(0);
    n as f32 + (at - places[n].0) / (places[n + 1].0 - places[n].0)
}
/// The other way round, and how long it is there.
pub fn place(places: &[Place], n: f32) -> Place {
    let Some(last) = places.len().checked_sub(1) else { return Place::default() };
    let n = n.clamp(0.0, last as f32);
    let (a, b, t) = (places[n as usize], places[(n as usize + 1).min(last)], n.fract());
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
}

impl Selector {
    /// One that says which of several pages is in front.
    pub fn of_pages() -> Selector {
        Selector { by: By::Pages, ..Selector::default() }
    }
    /// It lies there, at once.
    pub fn stands(&mut self, places: &[Place], n: usize) {
        let mid = places.get(n).map_or(0.0, |p| p.0);
        *self = Selector { at: Motion::at(mid), near: n, ..Selector::default() };
    }
    pub fn held(&self) -> bool {
        matches!(self.by, By::Finger(_))
    }
    pub fn near(&self) -> usize {
        self.near
    }
    /// Where it is, or where the finger has it.
    pub fn at(&self) -> f32 {
        self.at.value
    }
    pub fn moving(&self) -> bool {
        [&self.at, &self.behind, &self.grows, &self.pace].iter().any(|m| m.moving())
    }
    /// It is as good as there: whatever waited for that may go on.
    pub fn is_there(&self) -> bool {
        !self.held() && (self.at.value - self.at.target).abs() < 2.5
    }

    /// As long as nobody touched it, it is where its pages are: said before somebody does, for nothing is stepped while all of them stand.
    pub fn is_with(&mut self, places: &[Place], pages: f32) {
        if self.by == By::Pages {
            self.at = Motion::at(place(places, pages).0 + self.behind.value);
            self.near = pages.round().max(0.0) as usize;
        }
    }
    /// A finger is at `y` on its way, or comes there. True: it means another one than before (a tick).
    pub fn goes(&mut self, places: &[Place], y: f32) -> bool {
        let (Some(first), Some(last)) = (places.first(), places.last()) else { return false };
        let within = y.clamp(first.0, last.0);
        let to = within + rubberband(y - within, GIVES);
        if !self.held() {
            // (from where it is, with the speed it has)
            self.leaves_for(to);
            self.grows.aim(1.0);
        }
        self.by = By::Finger(to);
        self.at = Motion::at(to + self.behind.value);
        std::mem::replace(&mut self.near, nearest(places, within)) != self.near
    }
    fn leaves_for(&mut self, to: f32) {
        let speed = self.at.velocity;
        self.behind = Motion::at(self.at.value - to);
        self.behind.to(0.0, speed);
    }
    /// The finger lifts, so fast (points a second): the one it is meant for from now on, to which it falls.
    pub fn lets_go(&mut self, places: &[Place], speed: f32) -> usize {
        let By::Finger(finger) = self.by else { return self.near };
        let n = nearest(places, finger + (speed * THROWN).clamp(-AT_MOST, AT_MOST)).clamp(self.near.saturating_sub(1), self.near + 1);
        // (as fast as a hand may be, it goes past its place by a little and not by another one)
        let most = CARRIED.0 + CARRIED.1 * (places[n].0 - self.at.value).abs();
        self.falls(places, n, (speed + self.behind.velocity).clamp(-most, most));
        n
    }
    /// It goes to that one by itself.
    pub fn flies(&mut self, places: &[Place], n: usize) {
        if self.by != By::Itself || self.at.target != places.get(n).map_or(0.0, |p| p.0) {
            let speed = if self.by == By::Itself { self.at.velocity } else { self.behind.velocity };
            self.falls(places, n, speed);
        }
    }
    fn falls(&mut self, places: &[Place], n: usize, speed: f32) {
        (self.by, self.near) = (By::Itself, n);
        self.behind.set(0.0);
        self.at = Motion::at(self.at.value);
        self.at.lets_go(places.get(n).map_or(0.0, |p| p.0), speed);
        self.grows.aim(0.0);
    }
    /// A finger pushes the pages: it goes with those from now on, wherever it is.
    pub fn goes_with_pages(&mut self, places: &[Place], pages: f32) {
        if self.by != By::Pages {
            self.leaves_for(place(places, pages).0);
            self.by = By::Pages;
            self.grows.aim(0.0);
        }
    }
    /// Where nothing is to move by itself: it is where it goes, at once.
    pub fn at_once(&mut self) {
        self.at = Motion::at(if let By::Finger(finger) = self.by { finger } else { self.at.target });
        self.behind.set(0.0);
        self.pace.set(0.0);
        self.grows.set(self.grows.target);
    }

    /// One picture further. `pages`: where those are, if it says which of them is in front, and whether they stand.
    pub fn step(&mut self, now: Instant, places: &[Place], pages: Option<(f32, bool)>) {
        if let (Some((_, then)), true) = (self.was, self.by != By::Pages) {
            // (the same picture once more)
            if then == now {
                return;
            }
        }
        self.behind.advance(now, &TAKES, 0.05);
        match (self.by, pages) {
            (By::Finger(finger), _) => self.at.value = finger + self.behind.value,
            (By::Pages, Some((n, _))) => self.is_with(places, n),
            (_, pages) => {
                self.at.advance_evenly(now, &FALLS, 30.0);
                // (both are there: it is theirs again)
                if pages.is_some_and(|(n, stand)| stand && !self.at.moving() && (place(places, n).0 - self.at.value).abs() < 0.01) {
                    self.by = By::Pages;
                }
            }
        }
        self.grows.advance(now, if self.held() { &GROWS } else { &SHRINKS }, 0.004);
        // (how fast it is seen to go, whoever takes it there)
        let went = self.was.map_or(0.0, |(at, then)| {
            let dt = now.saturating_duration_since(then).as_secs_f32();
            if dt > 0.0 && dt < 0.1 { (self.at.value - at).abs() / dt } else { 0.0 }
        });
        self.was = Some((self.at.value, now));
        if went > 1.0 || self.pace.target > 0.0 {
            self.pace.aim_at(if went > 1.0 { went } else { 0.0 }, now);
        }
        self.pace.advance(now, &PACE, 2.0);
    }
    pub fn seen(&self, places: &[Place], pages: Option<f32>) -> Seen {
        let mid = match pages {
            Some(n) if self.by == By::Pages => place(places, n).0 + self.behind.value,
            _ => self.at.value,
        };
        let long = place(places, between(places, mid)).1;
        Seen { mid, long, grows: self.grows.value.max(0.0), drawn: 1.0 - (-self.pace.value.max(0.0) / FAST).exp() }
    }
}

#[cfg(test)]
mod tests;
