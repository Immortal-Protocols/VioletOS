//! A stationary press never consumes a scroll. Poll on deadline even when no
//! additional touch events arrive, then suppress the corresponding tap on lift.
use crate::{Canvas, Color, Rect};
use std::ops::Range;
use std::time::{Duration, Instant};

const DELAY: Duration = Duration::from_millis(430);
const SLOP: f32 = 18.0; // device pixels

/// Selection endpoints in screen pixels. Wrapped rows have at most one
/// leading and one trailing handle for the whole range.
#[derive(Default)]
pub struct Handles {
    pub first: Option<Rect>,
    pub last: Option<Rect>,
}

impl Handles {
    pub fn single(rect: Rect) -> Self {
        Self {
            first: Some(rect),
            last: Some(rect),
        }
    }

    fn points(&self) -> impl Iterator<Item = (bool, i32, i32, Rect)> {
        self.first
            .map(|r| (true, r.x0, r.y0 - 5, r))
            .into_iter()
            .chain(self.last.map(|r| (false, r.x1, r.y1 + 5, r)))
    }

    pub fn draw(&self, cv: &mut Canvas, ink: Color) {
        for (_, x, y, rect) in self.points() {
            cv.fill(Rect::new(x - 1, rect.y0, x + 2, rect.y1), ink);
            cv.circle(x as f32, y as f32, 6.5, ink);
        }
    }
}

#[derive(Default)]
pub struct Hold {
    pending: Option<(Instant, i32, i32)>,
    fired: bool,
    tap: Option<(Instant, i32, i32)>,
    origin: Option<(i32, i32)>,
    drag: Option<(Option<usize>, i32, i32)>,
}

impl Hold {
    /// Pick the nearer endpoint and keep the finger offset constant. Anchor
    /// the other end by text position, even when the two ends cross.
    pub fn grab(&mut self, x: i32, y: i32, range: Range<usize>, handles: Handles) -> bool {
        if range.is_empty() {
            return false;
        }
        let Some((first, px, _, rect)) = handles
            .points()
            .min_by_key(|&(_, px, py, _)| (x - px).pow(2) + (y - py).pow(2))
            .filter(|&(_, px, py, _)| (x - px).pow(2) + (y - py).pow(2) <= 30 * 30)
        else {
            return false;
        };
        *self = Self::default();
        self.drag = Some((
            Some(if first { range.end } else { range.start }),
            px - x,
            (rect.y0 + rect.y1) / 2 - y,
        ));
        true
    }

    /// After a hold, a deliberate slide moves the insertion point. Crossing
    /// the motion threshold before recognition remains an ordinary scroll.
    pub fn track_caret(&mut self, x: i32, y: i32, editor: &super::Editor) {
        if self
            .origin
            .is_some_and(|(u, v)| (x as f32 - u as f32).hypot(y as f32 - v as f32) > SLOP)
        {
            self.origin = None;
            self.drag = Some((None, 0, 0));
            editor.dismiss();
        }
    }

    pub fn dragging(&self, x: i32, y: i32) -> Option<(Option<usize>, i32, i32)> {
        self.drag.map(|(fixed, dx, dy)| (fixed, x + dx, y + dy))
    }

    pub fn active(&self) -> bool {
        self.fired
    }

    pub fn begin(&mut self, x: i32, y: i32) {
        self.pending = Some((Instant::now() + DELAY, x, y));
        self.fired = false;
    }

    pub fn moved(&mut self, x: i32, y: i32) {
        if self
            .pending
            .is_some_and(|(_, x0, y0)| (x as f32 - x0 as f32).hypot(y as f32 - y0 as f32) > SLOP)
        {
            self.pending = None;
            self.tap = None;
        }
    }

    pub fn wait(&self) -> Option<Duration> {
        self.pending
            .map(|(at, ..)| at.saturating_duration_since(Instant::now()))
    }

    /// The original down location, once, when the delay has elapsed.
    pub fn take(&mut self) -> Option<(i32, i32)> {
        let (at, x, y) = self.pending?;
        if Instant::now() < at {
            return None;
        }
        self.pending = None;
        self.tap = None;
        self.fired = true;
        self.origin = Some((x, y));
        Some((x, y))
    }

    /// A deadline and the lift may arrive in the same event batch. Also
    /// recognize a second stationary tap within a small neighborhood.
    pub fn lift(&mut self, x: i32, y: i32) -> Option<(i32, i32)> {
        if (x, y) != (0, 0) {
            self.moved(x, y);
        }
        let (at, x, y) = self.pending.take()?;
        let now = Instant::now();
        if now >= at
            || self.tap.take().is_some_and(|(then, u, v)| {
                now.duration_since(then) <= Duration::from_millis(300) && (x - u).pow(2) + (y - v).pow(2) <= 34 * 34
            })
        {
            self.fired = true;
            self.tap = None;
            return Some((x, y));
        }
        self.tap = Some((now, x, y));
        None
    }

    /// True if the lift belongs to a menu or a selection handle.
    pub fn finish(&mut self) -> bool {
        self.pending = None;
        self.origin = None;
        let dragged = self.drag.take().is_some();
        std::mem::take(&mut self.fired) || dragged
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn double_tap_deadline_and_handle_lifts_are_consumed_once() {
        let mut hold = Hold::default();
        hold.begin(32, 40);
        assert_eq!(hold.lift(32, 40), None);
        assert!(!hold.finish());
        hold.begin(39, 46);
        assert_eq!(hold.lift(40, 46), Some((39, 46)));
        assert!(hold.finish());
        hold.pending = Some((Instant::now(), 7, 9));
        assert_eq!(hold.lift(0, 0), Some((7, 9)));
        assert!(hold.finish());
        let rect = Rect::new(50, 30, 170, 70);
        assert!(hold.grab(166, 79, 2..17, Handles::single(rect)));
        assert_eq!(hold.dragging(27, 79), Some((Some(2), 31, 50)));
        assert!(hold.finish());
        assert!(!hold.finish());
        assert!(hold.grab(50, 25, 2..17, Handles::single(rect)));
        assert_eq!(hold.dragging(90, 25), Some((Some(17), 90, 50)));
    }

    #[test]
    fn one_commit_per_hold_and_drift_cancels_it() {
        let mut hold = Hold::default();
        hold.begin(1, 2);
        assert!(hold.take().is_none());
        hold.moved(20, 2);
        assert!(hold.wait().is_none());
        assert!(!hold.finish());
        hold.pending = Some((Instant::now(), 4, 6));
        hold.moved(7, 10);
        assert_eq!(hold.take(), Some((4, 6)));
        assert_eq!(hold.take(), None);
        assert!(hold.finish());
        assert!(!hold.finish());
    }
}
