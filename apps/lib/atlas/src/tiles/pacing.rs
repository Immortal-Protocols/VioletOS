//! The foreground app's threads share a core on VioletOS. Only the
//! painter yields. The UI sends hints and never waits for a tile.
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};
use violet::frame::PERIOD;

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
