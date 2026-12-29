//! The foreground app's threads share a core on VioletOS. Only the
//! painter yields. The UI sends hints and never waits for a tile.
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};
use violet::{frame::PERIOD, Rect};

/// Work admitted after a frame. Only spare pixels can wait for another
/// frame. A flight, a scale change and an exposed edge need the whole job.
#[derive(Clone, Copy, Debug)]
pub(super) enum Budget {
    Immediate,
    Margin { time: Duration, minimum: usize },
}

impl Budget {
    /// Velocity is viewport motion in raster pixels per second. Take the
    /// earlier edge on diagonals. Reserve one frame for the grid swap.
    pub fn pan(
        elapsed: Duration,
        view: Rect,
        covered: Rect,
        (vx, vy): (f32, f32),
        left: usize,
    ) -> Self {
        if view.intersect(covered) != view {
            return Self::Immediate;
        }
        let edge = |before: i32, after: i32, speed: f32| {
            if speed > 0. {
                after as f32 / speed
            } else if speed < 0. {
                before as f32 / -speed
            } else {
                f32::INFINITY
            }
        };
        let x = edge(view.x0 - covered.x0, covered.x1 - view.x1, vx);
        let y = edge(view.y0 - covered.y0, covered.y1 - view.y1, vy);
        let frames = (x.min(y) / PERIOD.as_secs_f32()) as usize;
        if frames <= 2 {
            return Self::Immediate;
        }
        // A cheap cell must not give the worker a whole column at once.
        // On a fast sweep, raise the minimum to meet the edge deadline.
        let minimum = left.div_ceil(frames - 1);
        let time = (PERIOD.saturating_sub(elapsed) / 3)
            .clamp(Duration::from_millis(1), Duration::from_millis(5));
        Self::Margin { time, minimum }
    }

    pub fn spent(self, cells: usize, elapsed: Duration) -> bool {
        match self {
            Self::Immediate => false,
            Self::Margin { time, minimum } => cells >= minimum && (cells >= 2 || elapsed >= time),
        }
    }
}

#[derive(Default)]
pub(super) struct Pace {
    foreground: AtomicBool,
    slice_us: AtomicU64,
}

impl Pace {
    pub fn begin(&self) {
        self.foreground.store(true, Relaxed);
    }

    pub fn finish(&self, elapsed: Duration, moving: bool) {
        // Leave half the spare time to input and other work. Even a late
        // frame must allow progress on detail needed to finish a flight.
        let slice = if moving {
            (PERIOD.saturating_sub(elapsed) / 2)
                .clamp(Duration::from_millis(2), Duration::from_millis(8))
        } else {
            Duration::ZERO
        };
        self.slice_us.store(slice.as_micros() as u64, Relaxed);
        self.foreground.store(false, Relaxed);
    }

    fn should_yield(&self, spent: Duration) -> bool {
        // At most one immediate handoff for a new frame. A stale signal
        // cannot block the worker, even if the app stops drawing.
        if self.foreground.swap(false, Relaxed) {
            return true;
        }
        let limit = self.slice_us.load(Relaxed);
        limit != 0 && spent >= Duration::from_micros(limit)
    }

    pub fn between_cells(&self, since: &mut Instant) {
        if self.should_yield(since.elapsed()) {
            measure!(RASTER_YIELD, std::thread::yield_now());
            *since = Instant::now();
        }
    }
}

#[test]
fn the_ui_takes_precedence_and_idle_work_is_unrestricted() {
    let pace = Pace::default();
    assert!(!pace.should_yield(PERIOD));
    pace.begin();
    assert!(pace.should_yield(Duration::ZERO));
    assert!(!pace.should_yield(Duration::ZERO));
    pace.finish(Duration::from_millis(4), true);
    assert!(!pace.should_yield(Duration::from_millis(6)));
    assert!(pace.should_yield(Duration::from_millis(7)));
    pace.finish(PERIOD * 2, true);
    assert!(!pace.should_yield(Duration::from_millis(1)));
    assert!(pace.should_yield(Duration::from_millis(2)));
    pace.finish(Duration::ZERO, false);
    assert!(!pace.should_yield(PERIOD * 10));
}

#[test]
fn spare_time_controls_the_slice_without_stalling_a_late_frame() {
    let view = Rect::new(0, 0, 720, 1200);
    let covered = view.inset(-80);
    let budget = |elapsed| Budget::pan(elapsed, view, covered, (240., 0.), 7);
    let early = budget(Duration::ZERO);
    let late = budget(PERIOD * 2);
    assert!(!early.spent(1, Duration::from_millis(2)));
    assert!(early.spent(2, Duration::ZERO));
    assert!(!late.spent(0, PERIOD));
    assert!(late.spent(1, Duration::from_millis(2)));
}

#[test]
fn the_nearest_approaching_edge_sets_the_minimum_work() {
    let view = Rect::new(0, 0, 720, 1200);
    let covered = Rect::new(-200, -200, 800, 1280);
    let pan = |velocity| Budget::pan(PERIOD, view, covered, velocity, 7);
    assert!(pan((-1250., 0.)).spent(1, PERIOD));
    assert!(!pan((1250., 0.)).spent(3, PERIOD));
    assert!(pan((1250., 0.)).spent(4, Duration::ZERO));
    assert!(matches!(pan((-100., 3000.)), Budget::Immediate));
    let exposed = view.offset(81, 0);
    assert!(matches!(
        Budget::pan(PERIOD, exposed, covered, (-100., 0.), 7),
        Budget::Immediate
    ));
}
