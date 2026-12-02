//! One rhythm for every application's movement, and a meter for it on the handset.
//!
//! Applications used to draw a frame and then sleep a fixed time (8, 12 or 16 ms) before
//! the next: a frame then took its drawing time plus the sleep, so a screen that takes
//! 12 ms to draw moved at about 35 frames a second however short the sleep looked. Now the
//! next frame is due one period after the last one was shown (`due`), whatever the drawing
//! took: 60 a second wherever a frame fits in 16.7 ms, and at once when it does not.
//!
//! `presented` is called by `Screen::show`. It also counts the gaps between frames and, when
//! a movement ends (no frame for 100 ms), writes one line for it to the log ("NAME: movement
//! N frames in T ms, gap avg/p95/max, over 20 ms K"), so smoothness is measured on the
//! handset itself (`fogona-host status`).
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The panel's period: 60 Hz.
pub const PERIOD: Duration = Duration::from_micros(16_667);
/// Presents closer together than this are parts of one frame.
const SAME_FRAME: Duration = Duration::from_millis(4);
/// A gap longer than this is a pause, not a slow frame.
const PAUSE: Duration = Duration::from_millis(100);

static BASE: OnceLock<Instant> = OnceLock::new();
/// When the last frame was shown, in nanoseconds since BASE (0: never).
static LAST: AtomicU64 = AtomicU64::new(0);
static METER: Mutex<Meter> = Mutex::new(Meter { gaps: Vec::new(), since: None });

struct Meter {
    gaps: Vec<u32>,
    since: Option<Instant>,
}

fn base() -> Instant {
    *BASE.get_or_init(Instant::now)
}

fn nanos(at: Instant) -> u64 {
    at.saturating_duration_since(base()).as_nanos() as u64 + 1
}

/// How long until the next frame is due: one period after the last one was shown, or now.
pub fn due() -> Duration {
    let last = LAST.load(Relaxed);
    if last == 0 {
        return Duration::ZERO;
    }
    let next = Duration::from_nanos(last) + PERIOD;
    let now = Duration::from_nanos(nanos(Instant::now()));
    next.saturating_sub(now)
}

/// A frame (or a part of one) was shown now.
pub fn presented() {
    let now = Instant::now();
    let at = nanos(now);
    let last = LAST.swap(at, Relaxed);
    if last == 0 {
        return;
    }
    let gap = Duration::from_nanos(at.saturating_sub(last));
    if gap < SAME_FRAME {
        // (a second part of the same frame: the frame's time is its first part's)
        LAST.store(last, Relaxed);
        return;
    }
    let Ok(mut m) = METER.lock() else { return };
    if gap >= PAUSE {
        // the movement before this frame has ended: one line for it
        report(&mut m);
        m.since = Some(now);
        return;
    }
    m.since.get_or_insert(now);
    m.gaps.push(gap.as_micros() as u32);
}

/// One line for the movement just ended: how many frames, how long, and how even.
fn report(m: &mut Meter) {
    let mut g = std::mem::take(&mut m.gaps);
    if g.len() < 4 {
        return;
    }
    let total: u64 = g.iter().map(|&v| u64::from(v)).sum();
    g.sort_unstable();
    let avg = total / g.len() as u64;
    let p95 = g[(g.len() * 95 / 100).min(g.len() - 1)];
    let slow = g.iter().filter(|&&v| v > 20_000).count();
    let name = std::env::args().next().unwrap_or_default();
    let name = name.rsplit('/').next().unwrap_or("app").to_string();
    println!("{name}: movement {} frames in {} ms, gap avg {:.1} p95 {:.1} max {:.1} ms, over 20 ms {}", g.len() + 1, total / 1000, avg as f64 / 1000.0, f64::from(p95) / 1000.0, f64::from(*g.last().unwrap()) / 1000.0, slow);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_next_frame_is_due_one_period_after_the_last_was_shown() {
        presented();
        let d = due();
        assert!(d <= PERIOD && d > PERIOD - Duration::from_millis(5), "{d:?}");
        std::thread::sleep(PERIOD + Duration::from_millis(2));
        assert_eq!(due(), Duration::ZERO, "a late frame is due at once");
    }
}
