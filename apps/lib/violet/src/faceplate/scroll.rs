//! A list that scrolls the way a list on a phone does: one shared physics for every window
//! of rows (Settings, Notes, the Store, Music, Recorder, Icons).
//!
//! - **Track.** While the finger is down the list is the finger, one to one. Past either end
//!   it gives like rubber: `rubberband(over, view)` (the design's 0.55, as iOS).
//! - **Throw.** Let go moving, the list goes on and slows by the normal deceleration of a
//!   scroll, 0.998 of its speed each millisecond (`gesture::DECELERATION`, UIScrollView's
//!   `.normal` rate): position `from + v·(d^t − 1)/ln d` with v in px a ms and t in ms.
//! - **Bounce.** A throw that reaches an end goes on a little past it and comes back on a
//!   spring that keeps the speed it had; a list let go past an end springs back the same way
//!   (the "spring back" of a list on iOS).
//! - **Catch.** A finger that comes down on a moving list stops it where it is; that touch is
//!   not a press (`down` says so).
//!
//! Offsets are logical pixels, 0 at the top; `max` is how far the list scrolls at most.
use super::spring::{rubberband, spring, Motion};
use super::tokens::gesture;
use std::time::{Duration, Instant};

/// The spring a list comes back on from past an end: no bounce, a little under half a second.
pub const BACK: super::tokens::Spring = spring(0.45, 1.0);
/// Below this speed (px a ms) a throw has stopped.
const REST: f32 = 0.01;
/// The finger's speed is read over its last 80 ms.
const WINDOW: Duration = Duration::from_millis(80);

#[derive(Clone, Copy, Debug)]
enum Moving {
    Still,
    /// Thrown: where from, how fast (px a ms), since when.
    Throw { from: f32, v: f32, at: Instant },
    /// On the spring back to an end.
    Back,
}

#[derive(Clone, Debug)]
pub struct Scroller {
    offset: f32,
    max: f32,
    view: f32,
    /// The finger: where it came down, the offset then, and its last places.
    finger: Option<(f32, f32, Vec<(Instant, f32)>)>,
    moving: Moving,
    back: Motion,
}

impl Scroller {
    /// A window `view` high over a list that scrolls `max` at most.
    pub fn new(view: f32, max: f32) -> Self {
        Self { offset: 0.0, max: max.max(0.0), view: view.max(1.0), finger: None, moving: Moving::Still, back: Motion::at(0.0) }
    }

    /// Where the list stands now.
    pub fn offset(&self) -> f32 {
        self.offset
    }

    /// Put the list somewhere at once (a page opened, its own scroll restored).
    pub fn set(&mut self, offset: f32) {
        self.offset = offset;
        self.moving = Moving::Still;
        self.finger = None;
    }

    /// The list or its window changed size.
    pub fn resize(&mut self, view: f32, max: f32) {
        self.view = view.max(1.0);
        self.max = max.max(0.0);
        if self.finger.is_none() && matches!(self.moving, Moving::Still) && (self.offset < 0.0 || self.offset > self.max) {
            self.offset = self.offset.clamp(0.0, self.max);
        }
    }

    pub fn moving(&self) -> bool {
        !matches!(self.moving, Moving::Still)
    }

    /// A finger came down at `y`. True when the list was moving: it is caught where it is, and
    /// this touch only stops it (it presses nothing).
    pub fn down(&mut self, y: f32, now: Instant) -> bool {
        let was = self.moving();
        self.moving = Moving::Still;
        self.finger = Some((y, self.offset, vec![(now, y)]));
        was
    }

    /// The finger moved to `y` (call once the application has taken the touch for a scroll).
    pub fn moved(&mut self, y: f32, now: Instant) {
        let Some((y0, from, trail)) = self.finger.as_mut() else { return };
        trail.push((now, y));
        trail.retain(|(t, _)| now.saturating_duration_since(*t) <= WINDOW * 2);
        let want = *from - (y - *y0);
        let edge = want.clamp(0.0, self.max);
        self.offset = edge + rubberband(want - edge, self.view);
    }

    /// The finger lifted: the list goes on with its speed, or springs back from past an end.
    pub fn up(&mut self, now: Instant) {
        let Some((_, _, trail)) = self.finger.take() else { return };
        let recent: Vec<_> = trail.iter().filter(|(t, _)| now.saturating_duration_since(*t) <= WINDOW).collect();
        let v = match (recent.first(), recent.last()) {
            (Some(a), Some(b)) if b.0 > a.0 => -(b.1 - a.1) / b.0.duration_since(a.0).as_secs_f32() / 1000.0,
            _ => 0.0,
        };
        if self.offset < 0.0 || self.offset > self.max {
            self.spring_back(v * 1000.0);
        } else if v.abs() > REST {
            self.moving = Moving::Throw { from: self.offset, v, at: now };
        }
    }

    fn spring_back(&mut self, velocity: f32) {
        let edge = self.offset.clamp(0.0, self.max);
        self.back = Motion::at(self.offset);
        self.back.to(edge, velocity);
        self.moving = Moving::Back;
    }

    /// One frame. True while the list still moves.
    pub fn step(&mut self, now: Instant) -> bool {
        match self.moving {
            Moving::Still => false,
            Moving::Throw { from, v, at } => {
                let d = gesture::DECELERATION;
                let t = now.saturating_duration_since(at).as_secs_f32() * 1000.0;
                let decay = d.powf(t);
                let ln = d.ln();
                self.offset = from + v * (decay - 1.0) / ln;
                let speed = v * decay;
                if self.offset < 0.0 || self.offset > self.max {
                    // it reaches an end with this speed: past it a little, and back
                    self.spring_back(speed * 1000.0);
                    self.step(now)
                } else if speed.abs() < REST {
                    self.moving = Moving::Still;
                    false
                } else {
                    true
                }
            }
            Moving::Back => {
                self.back.advance(now, &BACK, 0.05);
                self.offset = self.back.value;
                if !self.back.moving() {
                    self.offset = self.offset.clamp(0.0, self.max);
                    self.moving = Moving::Still;
                    return false;
                }
                true
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(s: &mut Scroller, from: Instant, ms: u64) -> Instant {
        let mut now = from;
        for _ in 0..ms / 16 {
            now += Duration::from_millis(16);
            s.step(now);
        }
        now
    }

    #[test]
    fn a_throw_goes_on_and_slows_down() {
        let t0 = Instant::now();
        let mut s = Scroller::new(600.0, 2000.0);
        s.down(500.0, t0);
        for k in 1..=5u64 {
            s.moved(500.0 - 20.0 * k as f32, t0 + Duration::from_millis(10 * k));
        }
        let lifted = t0 + Duration::from_millis(50);
        s.up(lifted);
        let at = s.offset();
        assert!(s.moving());
        // 2 px a ms: it would travel v / (1 − 0.998) ≈ 1000 px in all
        let later = run(&mut s, lifted, 3000);
        assert!(s.offset() > at + 800.0 && s.offset() <= 2000.0, "{}", s.offset());
        let _ = later;
    }

    #[test]
    fn past_an_end_it_gives_and_springs_back() {
        let t0 = Instant::now();
        let mut s = Scroller::new(600.0, 1000.0);
        s.down(100.0, t0);
        s.moved(300.0, t0 + Duration::from_millis(500));
        // 200 px pulled down past the top: the rubber gives less than that
        assert!(s.offset() < 0.0 && s.offset() > -200.0, "{}", s.offset());
        s.up(t0 + Duration::from_millis(800));
        assert!(s.moving());
        run(&mut s, t0 + Duration::from_millis(800), 2000);
        assert!(!s.moving() && s.offset() == 0.0, "{}", s.offset());
    }

    #[test]
    fn a_throw_into_an_end_bounces_back_to_it() {
        let t0 = Instant::now();
        let mut s = Scroller::new(600.0, 300.0);
        s.set(250.0);
        s.down(500.0, t0);
        for k in 1..=5u64 {
            s.moved(500.0 - 30.0 * k as f32, t0 + Duration::from_millis(10 * k));
        }
        s.up(t0 + Duration::from_millis(50));
        let mut beyond = 0.0f32;
        let mut now = t0 + Duration::from_millis(50);
        for _ in 0..200 {
            now += Duration::from_millis(16);
            s.step(now);
            beyond = beyond.max(s.offset() - 300.0);
        }
        assert!(beyond > 1.0, "it went past the end");
        assert!(!s.moving() && (s.offset() - 300.0).abs() < 0.01, "{}", s.offset());
    }

    #[test]
    fn a_finger_on_a_moving_list_catches_it_and_presses_nothing() {
        let t0 = Instant::now();
        let mut s = Scroller::new(600.0, 2000.0);
        s.down(500.0, t0);
        s.moved(400.0, t0 + Duration::from_millis(30));
        s.up(t0 + Duration::from_millis(40));
        let now = run(&mut s, t0 + Duration::from_millis(40), 100);
        let at = s.offset();
        assert!(s.down(300.0, now), "it was moving: this touch only stops it");
        assert!(!s.moving() && s.offset() == at);
        assert!(!s.down(300.0, now), "a still list: the touch is a touch");
    }
}
