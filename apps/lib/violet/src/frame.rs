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
/// When the next frame is due to begin, on a grid of one period (0: now).
static NEXT: AtomicU64 = AtomicU64::new(0);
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

/// How long until the next frame is due to begin, or zero when it is due now. Frames begin
/// on a grid of one period: a frame that took 10 ms to draw leaves 6.7 ms to wait, so the
/// frames are shown 16.7 ms apart; one that took longer than a period starts the next at
/// once.
pub fn due() -> Duration {
    let next = NEXT.load(Relaxed);
    if next == 0 {
        return Duration::ZERO;
    }
    let now = nanos(Instant::now());
    // "now" is said once for a frame: a movement that shows nothing on it (a list bouncing
    // against an end it is held at) is then told the next frame of the grid, and its loop
    // does not spin; one long past starts the grid again from now
    let p = PERIOD.as_nanos() as u64;
    if now > next + p {
        NEXT.store(now + p, Relaxed);
        return Duration::ZERO;
    }
    if now >= next {
        if SAID.swap(next, Relaxed) == next {
            return Duration::from_nanos((next + p).saturating_sub(now));
        }
        return Duration::ZERO;
    }
    Duration::from_nanos(next - now)
}

/// The frame of the grid for which "now" was last said (`due`).
static SAID: AtomicU64 = AtomicU64::new(0);

/// The next frame's beginning after one shown at `at` (nanoseconds): one period after the
/// beginning of the frame just shown, unless that is long past (the frame was late, or a new
/// movement starts): then at once, and the grid begins again from there.
fn next_after(next: u64, at: u64) -> u64 {
    let p = PERIOD.as_nanos() as u64;
    (next + p).max(at.saturating_sub(p / 2))
}

/// The next frame shown is paced on purpose: a picture's film playing at its own frames a
/// second (12 to 20), not a movement that should take every frame of the panel. The meter
/// neither counts it nor joins it to a movement; a movement under way ends with it.
pub fn paced() {
    PACED.store(true, Relaxed);
}

static PACED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A frame (or a part of one) was shown now.
pub fn presented() {
    let now = Instant::now();
    let at = nanos(now);
    if PACED.swap(false, Relaxed) {
        // (the next frame after it begins a movement afresh: no gap is measured from here)
        LAST.store(0, Relaxed);
        if let Ok(mut m) = METER.lock() {
            report(&mut m);
            m.since = None;
        }
        return;
    }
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
    NEXT.store(next_after(NEXT.load(Relaxed), at), Relaxed);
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

    #[test]
    fn a_loop_that_shows_nothing_waits_a_period_and_does_not_spin() {
        let _ = base();
        std::thread::sleep(PERIOD * 3);
        NEXT.store(1, Relaxed);
        assert_eq!(due(), Duration::ZERO, "long overdue: at once");
        assert!(due() > PERIOD / 2, "then a period, not again at once");
        // due now, nothing shown: said once, then the rest of the period
        std::thread::sleep(PERIOD + PERIOD / 4);
        assert_eq!(due(), Duration::ZERO);
        assert!(due() > Duration::ZERO, "not again at once");
    }

    use super::*;

    #[test]
    fn frames_begin_on_a_grid_of_one_period() {
        let p = PERIOD.as_nanos() as u64;
        let ms = 1_000_000;
        // steady: drawing takes 10 ms, so each frame is shown 10 ms after it began; the next
        // begins one period after this one began, not one period after it was shown
        let mut next = 1_000 * ms;
        for k in 0..5u64 {
            let began = 1_000 * ms + k * p;
            assert_eq!(next, began);
            next = next_after(next, began + 10 * ms);
        }
        // a frame that took 30 ms: the next begins at once
        let began = next;
        let after = next_after(next, began + 30 * ms);
        assert!(after <= began + 30 * ms);
        // a new movement after a pause: at once, then on the grid again
        assert!(next_after(5 * ms, 9_000 * ms) <= 9_000 * ms);
    }
}

/// How an application's start went, for the log: each step as it ends, counted from the
/// first (the moment the application first used this library); the first frame ends it.
pub fn start_mark(what: &str) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static T0: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.load(Ordering::Relaxed) {
        return;
    }
    let t0 = *T0.get_or_init(std::time::Instant::now);
    if what == "first frame" {
        DONE.store(true, Ordering::Relaxed);
    }
    println!("start: {what} at {} ms", t0.elapsed().as_millis());
}
