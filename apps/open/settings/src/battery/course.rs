//! The last half hour of the charge as Studio shows it, on the page behind "Details": the readings of battery.rs as one quiet line in a box, between the two levels that box reaches from and to, so that one point less is
//! seen and does not look like ten. (Before Studio: `super::draw`.)
use super::{History, Readings};
use crate::studio as s;
use violet::{faceplate::{Typography, SCALE}, mix, Canvas};

pub const H: f32 = 176.0;
/// The line lies between these two (from the box's top), and begins behind the words of the scale, so far from them.
const PLOT: (f32, f32) = (s::OVER + 20.0 + 22.0, H - s::OVER - 20.0 - 18.0);
const BESIDE: f32 = 10.0;
/// The last reading: how large, and how much of the box is free round it.
const NOW: (f32, f32) = (4.0, 7.0);

/// What there is to draw: each reading by when it was (0 the first, 1 the last) and its level; whether something was missed before it.
#[derive(Clone, PartialEq, Debug)]
pub struct Course {
    points: Vec<(f32, i32, bool)>,
    scale: (i32, i32),
    says: String,
    since: String,
}

impl History {
    /// None: there is no level to be read now.
    pub fn course(&self) -> Option<Course> {
        let (first, last) = self.samples.front().zip(self.samples.back()).filter(|_| !self.paused)?;
        let span = last.at.duration_since(first.at);
        let at = |s: &super::Sample| if span.is_zero() { 1.0 } else { s.at.duration_since(first.at).as_secs_f32() / span.as_secs_f32() };
        let points = |n: i32| if n == 1 { "1 point".to_string() } else { format!("{n} points") };
        Some(Course {
            points: self.samples.iter().map(|s| (at(s), s.percent, s.gap)).collect(),
            scale: self.bounds(),
            says: match last.percent - first.percent {
                _ if span.is_zero() => "The first reading".into(),
                0 if self.samples.iter().any(|s| s.percent != first.percent) => "As much as at first".into(),
                0 => "Steady".into(),
                n if n > 0 => format!("{} more", points(n)),
                n => format!("{} less", points(-n)),
            },
            since: match span.as_secs() {
                _ if span.is_zero() => "One every 30 seconds".into(),
                0 => "Just now".into(),
                n if n < 60 => format!("{n} seconds ago"),
                n if n < 120 => "1 minute ago".into(),
                n => format!("{} minutes ago", n / 60),
            },
        })
    }
}
impl Course {
    pub fn draw(&self, cv: &mut Canvas, f: &Typography, y: f32) {
        let t = s::t();
        s::tile(cv, y, H, t.tile);
        let (left, right, foot) = (s::X + s::IN, s::X + s::W - s::IN, y + H - s::OVER - 20.0);
        f.label(cv, s::body(), &self.says, left, y + s::OVER, t.ink);
        f.label(cv, s::body(), &self.since, left, foot, t.soft);
        f.label_end(cv, s::body(), "Now", right, foot, t.soft);
        let (low, high) = self.scale;
        let (from, to) = (left + f.width(s::body(), "100%") + BESIDE, right - NOW.0);
        let level = |v: i32| y + PLOT.1 - (PLOT.1 - PLOT.0) * (v - low) as f32 / (high - low).max(1) as f32;
        for v in [high, low] {
            f.label(cv, s::body(), &format!("{v}%"), left, level(v) - 10.0, t.soft);
            cv.line(from * SCALE, level(v) * SCALE, right * SCALE, level(v) * SCALE, SCALE, mix(t.tile, t.ink, 0.12));
        }
        let place = |p: &(f32, i32, bool)| ((from + (to - from) * p.0) * SCALE, level(p.1) * SCALE);
        for two in self.points.windows(2) {
            let ((ax, ay), (bx, by)) = (place(&two[0]), place(&two[1]));
            if !two[1].2 {
                cv.line(ax, ay, bx, by, 2.0 * SCALE, t.full);
            }
        }
        // (one that stands alone between two that are missing is a dot, or it would not be seen)
        let alone = |n: usize| self.points[n].2 && self.points.get(n + 1).is_some_and(|p| p.2) || n == 0 && self.points.get(1).is_some_and(|p| p.2);
        for (x, y) in (0..self.points.len()).filter(|n| alone(*n)).map(|n| place(&self.points[n])) {
            cv.circle(x, y, 1.5 * SCALE, t.full);
        }
        if let Some((x, y)) = self.points.last().map(place) {
            cv.circle(x, y, NOW.1 * SCALE, t.tile);
            cv.circle(x, y, NOW.0 * SCALE, t.full);
        }
    }
}
impl Readings {
    /// What it is charged from, if anything is there; and whether all of it is made up (there is no battery in the emulator).
    pub fn comes_from(&self) -> Option<&'static str> {
        self.source
    }
    pub fn made_up(&self) -> bool {
        self.simulated
    }
}
