//! The handle at a corner, one and the same on Home and in the control center (28 December 2026, the owner: "some nice feedback feeling animation for when gripping that; refine this also for the control center and the home edit").
//! Measures: docs/design/os-store/v27.md, "The grip".
//!
//! [`Grip`] is how it is seen: a part of a ring about the corner's own centre, grey at rest. A finger has it: in the same picture it is ink, it gets thicker and shorter, and goes out to the finger, and the corner after it. What it is pulled
//! draws it out along the pull. Let go, the corner swings back into its curve, and the handle gets thin last.
//!
//! [`Pull`] is what the corner does: held at a size it gives like rubber, is pulled out of it with a tick, goes with the finger in both directions, and falls into the next size before the finger is there. All in points.
use super::{
    spring::{rubberband, spring, Motion},
    tokens::Spring,
};
use crate::{Canvas, Color};

/// A finger has it; the corner goes after it, and swings back; it gets thin again.
const TAKEN: Spring = spring(0.13, 0.9);
const FOLLOWS: Spring = spring(0.20, 0.78);
const BACK: Spring = spring(0.34, 0.62);
const THINS: Spring = spring(0.42, 1.0);
/// How thick it is at rest and under a finger, how long (a finger takes a third), and so far it goes out to the finger.
const THICK: (f32, f32) = (2.5, 4.5);
const LONG: (f32, f32) = (26.0, 17.5);
const OUT: f32 = 3.0;
/// The corner is so far behind it, and what lies under the finger sinks by so much of its size.
const AFTER: f32 = 0.85;
const SINKS: f32 = 0.01;
/// Drawn out: so much longer for each point it is pulled, at most, and as much thinner.
const DRAWN: (f32, f32) = (0.9, 7.0);
const THINNER: f32 = 0.16;

#[derive(Clone, Copy, Debug)]
pub struct Grip {
    /// A finger has it (its colour is of the finger at once, no way there).
    pub has: bool,
    /// How much of a finger's shape it has; how far the corner has gone after it.
    shape: Motion,
    corner: Motion,
    /// How far the corner is behind the finger, along both sides.
    pull: [f32; 2],
    fades: Motion,
    /// How thick and how long it is at rest.
    rest: (f32, f32),
}
impl Default for Grip {
    fn default() -> Self {
        Grip { has: false, shape: Motion::at(0.0), corner: Motion::at(0.0), pull: [0.0; 2], fades: Motion::at(0.0), rest: (THICK.0, LONG.0) }
    }
}
/// How it is drawn now (points).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Seen {
    pub thick: f32,
    pub long: f32,
    /// Outwards from its place, right and down.
    pub out: [f32; 2],
    /// From the grey of rest (0) to ink (1).
    pub ink: f32,
}
impl Grip {
    /// One that is so thick and so long at rest. (Under a finger all of them are as thick, and each a third shorter.)
    pub fn resting(thick: f32, long: f32) -> Self {
        Grip { rest: (thick, long), ..Self::default() }
    }
    pub fn takes(&mut self, still: bool) {
        self.has = true;
        self.fades.set(1.0);
        self.pull = [0.0; 2];
        for m in [&mut self.shape, &mut self.corner] {
            if still { m.set(1.0) } else { m.aim(1.0) }
        }
    }
    /// The finger is so far from the corner it has, right and down.
    pub fn pulled(&mut self, by: [f32; 2]) {
        self.pull = by;
    }
    pub fn lets_go(&mut self, still: bool) {
        self.has = false;
        self.pull = [0.0; 2];
        for m in [&mut self.shape, &mut self.corner, &mut self.fades] {
            if still { m.set(0.0) } else { m.aim(0.0) }
        }
    }
    pub fn step(&mut self, dt: f32) {
        self.shape.step(dt, if self.has { &TAKEN } else { &THINS }, 0.004);
        self.corner.step(dt, if self.has { &FOLLOWS } else { &BACK }, 0.004);
        self.fades.step(dt, &THINS, 0.004);
    }
    pub fn moving(&self) -> bool {
        self.shape.moving() || self.corner.moving() || self.fades.moving()
    }
    pub fn rests(&self) -> bool {
        !self.has && !self.moving()
    }
    pub fn seen(&self) -> Seen {
        let (s, far) = (self.shape.value.clamp(0.0, 1.0), self.pull[0].hypot(self.pull[1]));
        let drawn = (far * DRAWN.0).min(DRAWN.1) * s;
        let out = OUT * self.corner.value * std::f32::consts::FRAC_1_SQRT_2;
        // (it goes on ahead of the corner, a quarter of what the finger is ahead)
        let ahead = |by: f32| (by * 0.25).clamp(-2.0, 2.0) * s;
        let (thick, long) = self.rest;
        Seen { thick: thick + (THICK.1 - thick) * s - drawn * THINNER, long: long + long * (LONG.1 / LONG.0 - 1.0) * s + drawn, out: [out + ahead(self.pull[0]), out + ahead(self.pull[1])], ink: if self.has { 1.0 } else { self.fades.value.clamp(0.0, 1.0) } }
    }
    /// So far the corner itself bulges out, right and down (points): one body with the handle.
    pub fn bulge(&self) -> [f32; 2] {
        [OUT * AFTER * self.corner.value * std::f32::consts::FRAC_1_SQRT_2; 2]
    }
    /// The size of what the handle is of: 1, and a hundredth less under a finger.
    pub fn scale(&self) -> f32 {
        1.0 - SINKS * self.shape.value.clamp(0.0, 1.0)
    }
    /// Draws it about the corner's own centre (`x`, `y`), `r` from there to the middle of its thickness, everything in device pixels, `s` pixels a point; `side` -1: the lower left corner. `there`: how much of it there is.
    pub fn draw(&self, c: &mut Canvas, [x, y]: [f32; 2], r: f32, s: f32, side: f32, tones: (Color, Color), there: f32) {
        if there <= 0.0 {
            return;
        }
        let seen = self.seen();
        let half = (seen.long * s / 2.0 / r.max(1.0)).min(std::f32::consts::FRAC_PI_4);
        let (cx, cy) = (x + seen.out[0] * s * side, y + seen.out[1] * s);
        let tone = crate::canvas::mix(tones.0, tones.1, seen.ink);
        swept(c, [cx, cy], r, seen.thick * s, if side < 0.0 { -std::f32::consts::PI * 0.75 } else { -std::f32::consts::FRAC_PI_4 }, half, tone, there.min(1.0));
    }
}

/// A part of a ring with round ends, one coverage for all of it (two shapes over each other would show where they meet, in a tone that is half there). `at`: where its middle is (radians; 0 right, positive up).
fn swept(c: &mut Canvas, [cx, cy]: [f32; 2], r: f32, wide: f32, at: f32, half: f32, tone: Color, there: f32) {
    let ((ux, uy), h) = ((at.cos(), -at.sin()), wide / 2.0);
    let (sin, cos) = half.sin_cos();
    let (mut a, mut b) = ([f32::MAX; 2], [f32::MIN; 2]);
    for t in [-half, 0.0, half] {
        let p = [cx + r * (at + t).cos(), cy - r * (at + t).sin()];
        for i in 0..2 {
            (a[i], b[i]) = (a[i].min(p[i] - h - r * (1.0 - cos) - 1.0), b[i].max(p[i] + h + r * (1.0 - cos) + 1.0));
        }
    }
    let area = crate::Rect::new(a[0] as i32, a[1] as i32, b[0] as i32 + 1, b[1] as i32 + 1).intersect(c.clip());
    for y in area.y0..area.y1 {
        for x in area.x0..area.x1 {
            let (px, py) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            // (along its middle, and across it: both halves are the same)
            let (along, across) = (px * ux + py * uy, (px * uy - py * ux).abs());
            let d = if across * cos <= along * sin { (px.hypot(py) - r).abs() } else { (along - r * cos).hypot(across - r * sin) } - h;
            let cover = (0.5 - d).clamp(0.0, 1.0);
            if cover > 0.0 {
                c.blend(x, y, tone, cover * there);
            }
        }
    }
}

/// Held at a size it gives as much as the first, less and less of it (the second); pulled out so far it comes loose; it falls into another one so far before that, into the one it came from only so near; beyond the last it gives the last.
const HELD: (f32, f32) = (4.0, 12.0);
const LOOSE: f32 = 22.0;
const FALLS_IN: f32 = 26.0;
const FALLS_BACK: f32 = 14.0;
const GIVES: f32 = 10.0;
const IN: Spring = spring(0.26, 0.72);
const FREE: Spring = spring(0.16, 1.0);
/// Let go of between two it goes where it would be after so long (s).
const THROWN: f32 = 0.08;

/// What a pull of the corner has done in this picture: each is one tick.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Did {
    Loose,
    Fell(usize),
}
/// A finger has the handle, and pulls the corner of something that has one of these sizes.
#[derive(Clone)]
pub struct Pull {
    stops: Vec<[f32; 2]>,
    was: [f32; 2],
    by: [f32; 2],
    held: Option<usize>,
    last: usize,
    grasp: f32,
    behind: [Motion; 2],
    how: &'static Spring,
    shown: [f32; 2],
}
impl Pull {
    /// `stops`: the sizes there are; `is`: the one it has; `shown`: how large it is seen now.
    pub fn new(stops: Vec<[f32; 2]>, is: usize, shown: [f32; 2]) -> Self {
        Pull { was: shown, by: [0.0; 2], held: Some(is), last: is, grasp: LOOSE, behind: [Motion::at(0.0); 2], how: &IN, shown, stops }
    }
    /// The finger is so far from where it took the corner, right and down.
    pub fn to(&mut self, by: [f32; 2], still: bool) -> Option<Did> {
        self.by = by;
        let was = self.held;
        let to = self.takes();
        if self.held != was {
            self.how = if self.held.is_some() { &IN } else { &FREE };
            for (i, m) in self.behind.iter_mut().enumerate() {
                *m = Motion::at(if still { 0.0 } else { self.shown[i] - to[i] });
                m.aim(0.0);
            }
        }
        self.shows(to);
        match self.held {
            Some(size) if self.held != was => Some(Did::Fell(size)),
            None if was.is_some() => Some(Did::Loose),
            _ => None,
        }
    }
    pub fn step(&mut self, dt: f32) {
        self.behind.iter_mut().for_each(|m| m.step(dt, self.how, 0.02));
        let to = self.takes();
        self.shows(to);
    }
    pub fn moving(&self) -> bool {
        self.behind.iter().any(|m| m.moving())
    }
    /// How large it is seen.
    pub fn shown(&self) -> [f32; 2] {
        self.shown
    }
    pub fn held(&self) -> Option<usize> {
        self.held
    }
    /// How far the finger is ahead of the corner (for [`Grip::pulled`]).
    pub fn ahead(&self) -> [f32; 2] {
        [0, 1].map(|i| self.was[i] + self.by[i] - self.shown[i])
    }
    /// Let go of, `speed` fast (points a second): the size it has from now on.
    pub fn lets_go(&self, speed: [f32; 2]) -> usize {
        self.held.unwrap_or_else(|| self.nearest([0, 1].map(|i| self.shown[i] + speed[i] * THROWN)))
    }
    fn shows(&mut self, to: [f32; 2]) {
        self.shown = [0, 1].map(|i| to[i] + self.behind[i].value);
    }
    fn nearest(&self, at: [f32; 2]) -> usize {
        let far = |s: &[f32; 2]| (s[0] - at[0]).hypot(s[1] - at[1]);
        (0..self.stops.len()).min_by(|a, b| far(&self.stops[*a]).total_cmp(&far(&self.stops[*b]))).unwrap_or(0)
    }
    fn takes(&mut self) -> [f32; 2] {
        let edge = |i: usize, most: bool| self.stops.iter().map(|s| s[i]).fold(if most { f32::MIN } else { f32::MAX }, |a, b| if most { a.max(b) } else { a.min(b) });
        let (least, most) = ([0, 1].map(|i| edge(i, false)), [0, 1].map(|i| edge(i, true)));
        let wants = [0, 1].map(|i| self.was[i] + self.by[i]);
        // (beyond the smallest or the largest it is as at that: only what lies between two sizes is a way)
        let within = [0, 1].map(|i| wants[i].clamp(least[i], most[i]));
        let near = self.nearest(within);
        let far = |size: usize| (within[0] - self.stops[size][0]).hypot(within[1] - self.stops[size][1]);
        let was = self.held.filter(|size| far(*size) < self.grasp);
        self.held = was.or_else(|| Some(near).filter(|size| far(*size) < if near == self.last { FALLS_BACK } else { FALLS_IN }));
        let beyond = |i: usize| rubberband(wants[i] - within[i], GIVES);
        let Some(size) = self.held else { return [0, 1].map(|i| within[i] + beyond(i)) };
        // (fallen into from further off than it is held, it is held as far as it has come, and less as the finger gets nearer)
        self.grasp = LOOSE.max(if was.is_some() { self.grasp.min(far(size) + 4.0) } else { far(size) + 4.0 });
        self.last = size;
        let stop = self.stops[size];
        let by = [0, 1].map(|i| within[i] - stop[i]);
        let gives = far(size).max(1e-3);
        let share = HELD.0 * (1.0 - (-gives / HELD.1).exp()) / gives;
        [0, 1].map(|i| stop[i] + by[i] * share + beyond(i))
    }
}

#[cfg(test)]
mod tests;
