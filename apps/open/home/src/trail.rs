//! The way of a finger, by the touch's own time: for the speed it lets go with.
use std::collections::VecDeque;

use violet::faceplate::{self as fp, tokens::gesture};

/// Samples older than this (µs) do not count for the speed (`gesture.velocityWindow`).
const WINDOW_US: u64 = gesture::VELOCITY_WINDOW as u64 * 1000;
/// A finger still this long before it lifted lets go with no speed (as `scroll.rs`).
const STALE_US: u64 = 40_000;

/// The finger's last samples, (µs, x, y) in device px, by the touch's own time
/// (`scroll::stamp`): the times the events were handled lag in bunches behind a drawn frame.
#[derive(Clone, Debug)]
pub struct Trail {
    samples: VecDeque<(u64, i32, i32)>,
}

impl Trail {
    pub fn new(x: i32, y: i32, t_us: u64) -> Self {
        Trail { samples: [(t_us, x, y)].into_iter().collect() }
    }

    /// A sample of the finger.
    pub fn push(&mut self, x: i32, y: i32, t_us: u64) {
        if self.samples.back().is_some_and(|&(t, _, _)| t_us < t) {
            return;
        }
        self.samples.push_back((t_us, x, y));
        while self.samples.len() > 2 && self.samples.front().is_some_and(|&(t, _, _)| t_us - t > WINDOW_US) {
            self.samples.pop_front();
        }
    }

    /// Where it is.
    pub fn last(&self) -> (i32, i32) {
        self.samples.back().map_or((0, 0), |&(_, x, y)| (x, y))
    }

    /// Where it was at `t_us` (device px): between two of its touches on the line between them (`spring::was_at`).
    pub fn at(&self, t_us: u64) -> Option<(i32, i32)> {
        let of = |i: usize| { let (t, x, y) = self.samples[i]; (t, x as f32, y as f32) };
        fp::spring::was_at(self.samples.len(), of, t_us).map(|p| (p.0.round() as i32, p.1.round() as i32))
    }

    /// The finger's speed over the window (logical px a second, down and right positive).
    pub fn velocity(&self) -> (f32, f32) {
        let (Some(&(t0, x0, y0)), Some(&(t1, x1, y1))) = (self.samples.front(), self.samples.back()) else { return (0.0, 0.0) };
        if t1 <= t0 {
            return (0.0, 0.0);
        }
        let dt = (t1 - t0) as f32 / 1e6;
        ((x1 - x0) as f32 / fp::SCALE / dt, (y1 - y0) as f32 / fp::SCALE / dt)
    }

    /// The finger lifted at (`x`, `y`) at `t_us`: the speed it let go with, none if it had
    /// been still for a while before.
    pub fn release(&mut self, x: i32, y: i32, t_us: u64) -> (f32, f32) {
        if self.samples.back().is_some_and(|&(t, _, _)| t_us.saturating_sub(t) > STALE_US) {
            return (0.0, 0.0);
        }
        self.push(x, y, t_us);
        self.velocity()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The speed is the touch's own: samples handled late in a bunch (as after a drawn frame)
    /// do not change it; a finger still before it lifts lets go with none (home-12).
    #[test]
    fn the_speed_is_read_from_the_touchs_own_times() {
        // 6 device px (3 logical) every 8 ms downward = 375 logical px a second
        let mut t = Trail::new(100, 200, 1_000_000);
        for k in 1..=10u64 {
            t.push(100, 200 + 6 * k as i32, 1_000_000 + 8_000 * k);
        }
        let (vx, vy) = t.release(100, 266, 1_088_000);
        assert!(vx.abs() < 1e-3 && (vy - 375.0).abs() < 1.0, "{vx} {vy}");
        // the window: only the last 100 ms count
        let mut t = Trail::new(0, 0, 0);
        t.push(0, 400, 50_000);
        for k in 1..=20u64 {
            t.push(0, 400 + 2 * k as i32, 50_000 + 10_000 * k);
        }
        let (_, vy) = t.velocity();
        assert!((vy - 100.0).abs() < 1.0, "{vy}");
        // still 60 ms before the lift: no throw
        let mut t = Trail::new(0, 0, 1_000_000);
        t.push(0, 100, 1_016_000);
        assert_eq!(t.release(0, 100, 1_076_000), (0.0, 0.0));
        // a sample older than the last is left out
        let mut t = Trail::new(0, 0, 1_000_000);
        t.push(0, 20, 1_016_000);
        t.push(0, 999, 1_010_000);
        assert!((t.velocity().1 - 20.0 / fp::SCALE / 0.016).abs() < 1.0);
    }
}
