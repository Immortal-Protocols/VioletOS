//! The Store's small motions as functions of time (os/apps/store.js, HANDOFF 0 rounds 15 and
//! 17): what a row's key shows, how far the bar of a fetch has filled, how the fill lets go
//! toward the key when the fetch ends, how the check mark draws itself in the key, and which
//! frame of a film shows.
//! Nothing here draws or reads a clock, so all of it can be checked.
use violet::faceplate::tokens::duration;

/// The bar of a fetch fills in this time, at a constant rate (`FETCH` in store.js).
pub const FETCH_MS: f32 = 1400.0;
/// When the fetch ends the fill is cut away toward the key in this time (`duration-slow`).
pub const WIPE_MS: f32 = duration::SLOW;
/// What is left of the fill's tone at the end of the wipe.
const WIPE_FADE: f32 = 0.6;
/// On arrival a check mark draws itself in the key, from left to right, in this time
/// (`duration-slow`), and stands until so long after the arrival; then the open mark.
pub const CHECK_MS: f32 = duration::SLOW;
pub const DONE_MS: f32 = 950.0;
/// An application that arrives takes the first ink over this time (`duration-slow`).
pub const TINT_MS: f32 = duration::SLOW;
/// One turn of the system's spinner (`--fp-loop-spin`), at a constant rate.
pub const SPIN_MS: f32 = 800.0;
/// The spinner's whole ring under its arc (`--fp-opacity-track`).
pub const SPIN_TRACK: f32 = 0.2;
/// The arc is this share of the ring (`stroke-dasharray: 14.1 42.4` on a ring of 56.5).
pub const SPIN_ARC: f32 = 14.1 / (14.1 + 42.4);

/// What the one quiet key of a row shows.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum KeyState {
    /// Not on the handset: the arrow that fetches it.
    Get,
    /// Being fetched: the system's spinner.
    Busy,
    /// Just arrived: for a moment a check mark.
    Done,
    /// On the handset: the open mark.
    Open,
}

impl KeyState {
    /// `stateOf` in store.js: a fetch in progress comes first, then an arrival so many
    /// milliseconds ago.
    pub fn of(installed: bool, fetching: bool, arrived_ms: Option<f32>) -> Self {
        if fetching {
            KeyState::Busy
        } else if arrived_ms.is_some_and(|ms| ms < DONE_MS) {
            KeyState::Done
        } else if installed {
            KeyState::Open
        } else {
            KeyState::Get
        }
    }

    /// The small icon in the key; none while the spinner turns.
    pub fn glyph(self) -> Option<&'static str> {
        match self {
            KeyState::Get => Some("download"),
            KeyState::Busy => None,
            KeyState::Done => Some("check"),
            KeyState::Open => Some("open"),
        }
    }
}

/// A CSS `cubic-bezier(x1, y1, x2, y2)` at the share `t` of its time.
pub fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let at = |s: f32, a: f32, b: f32| 3.0 * (1.0 - s) * (1.0 - s) * s * a + 3.0 * (1.0 - s) * s * s * b + s * s * s;
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if at(mid, x1, x2) < t {
            lo = mid
        } else {
            hi = mid
        }
    }
    at((lo + hi) / 2.0, y1, y2)
}

/// The system's standard easing, (0.2, 0, 0, 1).
pub fn standard(t: f32) -> f32 {
    bezier(0.2, 0.0, 0.0, 1.0, t)
}

/// How much of the bar is filled so long after the fetch began: a constant rate, because
/// it shows time passing.
pub fn fill(elapsed_ms: f32) -> f32 {
    (elapsed_ms / FETCH_MS).clamp(0.0, 1.0)
}

/// The fill letting go: (the share of the bar cut away from the left, what is left of its
/// tone). None once it is gone.
pub fn wipe(elapsed_ms: f32) -> Option<(f32, f32)> {
    if elapsed_ms >= WIPE_MS {
        return None;
    }
    let p = bezier(0.3, 0.0, 0.0, 1.0, elapsed_ms.max(0.0) / WIPE_MS);
    Some((p, 1.0 + (WIPE_FADE - 1.0) * p))
}

/// How much of the check mark is drawn, from its left edge, so long after the arrival.
pub fn check(elapsed_ms: f32) -> f32 {
    if elapsed_ms >= CHECK_MS { 1.0 } else { standard(elapsed_ms / CHECK_MS) }
}

/// Everything that follows the end of a fetch is over after this long.
pub fn landing_ms() -> f32 {
    WIPE_MS.max(DONE_MS).max(TINT_MS)
}

/// How far a picture has gone from the third ink to the first.
pub fn tint(elapsed_ms: f32) -> f32 {
    standard(elapsed_ms / TINT_MS)
}

/// Where the spinner's arc begins, in turns clockwise from three o'clock.
pub fn spin(elapsed_ms: f32) -> f32 {
    (elapsed_ms.max(0.0) / SPIN_MS).fract()
}

/// A film that loops while something is being done: frames 1 … n − 1 at a constant rate.
pub fn film_loop(fps: f64, frames: usize, elapsed_ms: f64) -> usize {
    if frames < 2 || elapsed_ms < 0.0 {
        return 0;
    }
    1 + (elapsed_ms * fps / 1000.0) as usize % (frames - 1)
}

/// A film played once: frame i of n is held for (1000 / fps) × (1 + 2.2 (i / n)³) ms, so it
/// slows into its rest pose; then frame 0 (HANDOFF 4.4).
pub fn film_once(fps: f64, frames: usize, elapsed_ms: f64) -> usize {
    if frames < 2 || elapsed_ms < 0.0 {
        return 0;
    }
    let mut t = elapsed_ms;
    for i in 1..frames {
        t -= 1000.0 / fps * (1.0 + 2.2 * (i as f64 / frames as f64).powi(3));
        if t < 0.0 {
            return i;
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_is_one_quiet_square_with_one_of_four_pictures_and_a_fetch_comes_first() {
        assert_eq!(KeyState::of(false, false, None), KeyState::Get);
        assert_eq!(KeyState::of(false, true, None), KeyState::Busy);
        assert_eq!(KeyState::of(true, false, None), KeyState::Open);
        assert_eq!(KeyState::of(true, true, None), KeyState::Busy);
        assert_eq!(KeyState::Get.glyph(), Some("download"));
        assert_eq!(KeyState::Busy.glyph(), None);
        assert_eq!(KeyState::Done.glyph(), Some("check"));
        assert_eq!(KeyState::Open.glyph(), Some("open"));
    }

    #[test]
    fn the_bar_fills_at_a_constant_rate_and_stays_full() {
        assert_eq!(fill(0.0), 0.0);
        assert!((fill(350.0) - 0.25).abs() < 1e-6);
        assert!((fill(700.0) - 2.0 * fill(350.0)).abs() < 1e-6);
        assert_eq!(fill(1400.0), 1.0);
        assert_eq!(fill(9000.0), 1.0);
        assert_eq!(fill(-5.0), 0.0);
    }

    #[test]
    fn the_fill_is_wiped_toward_the_key_in_360_ms() {
        let (cut, tone) = wipe(0.0).unwrap();
        assert!(cut.abs() < 1e-4 && (tone - 1.0).abs() < 1e-4);
        let mut last = 0.0;
        for ms in [40.0, 120.0, 200.0, 300.0, 359.0] {
            let (cut, tone) = wipe(ms).unwrap();
            assert!(cut > last && cut <= 1.0, "the cut only grows");
            assert!((0.6..=1.0).contains(&tone));
            last = cut;
        }
        assert!(last > 0.99);
        assert_eq!(wipe(360.0), None);
    }

    #[test]
    fn on_arrival_a_check_mark_draws_itself_and_stands_until_950_ms() {
        // the check for 950 ms, then the open mark; nothing swells
        assert_eq!(KeyState::of(true, false, Some(0.0)), KeyState::Done);
        assert_eq!(KeyState::of(true, false, Some(949.0)), KeyState::Done);
        assert_eq!(KeyState::of(true, false, Some(950.0)), KeyState::Open);
        // drawn from left to right in 360 ms, quick at first
        assert!(check(0.0).abs() < 1e-3);
        assert!(check(90.0) > 0.25 && check(90.0) < check(180.0) && check(180.0) < 1.0);
        assert_eq!(check(360.0), 1.0);
        assert_eq!(check(900.0), 1.0);
        assert_eq!(landing_ms(), 950.0);
    }

    #[test]
    fn the_easing_is_the_browsers() {
        assert!(standard(0.0).abs() < 1e-3 && (standard(1.0) - 1.0).abs() < 1e-3);
        // cubic-bezier(0.2, 0, 0, 1) at half its time: x = 0.6 s (1 − s)² + s³ = 0.5 at s = 0.782,
        // where y = 3 (1 − s) s² + s³ = 0.878
        assert!((standard(0.5) - 0.878).abs() < 0.002, "{}", standard(0.5));
        assert!((bezier(0.0, 0.0, 1.0, 1.0, 0.3) - 0.3).abs() < 1e-3, "a straight line is linear");
    }

    #[test]
    fn the_spinner_turns_once_in_800_ms() {
        assert_eq!(spin(0.0), 0.0);
        assert!((spin(200.0) - 0.25).abs() < 1e-6);
        assert!((spin(1000.0) - 0.25).abs() < 1e-6);
        assert!((SPIN_ARC - 0.25).abs() < 0.001, "the arc is a quarter of the ring");
    }

    #[test]
    fn the_build_film_loops_past_its_rest_pose() {
        // 49 frames at 12 a second: frames 1 … 48, never 0
        assert_eq!(film_loop(12.0, 49, 0.0), 1);
        assert_eq!(film_loop(12.0, 49, 84.0), 2);
        assert_eq!(film_loop(12.0, 49, 48.0 * 1000.0 / 12.0 + 1.0), 1);
        assert!((0..8000).all(|ms| (1..49).contains(&film_loop(12.0, 49, ms as f64))));
        assert_eq!(film_loop(12.0, 1, 500.0), 0);
    }

    #[test]
    fn a_film_played_once_slows_and_comes_to_rest() {
        assert_eq!(film_once(10.0, 20, 0.0), 1);
        assert_eq!(film_once(10.0, 20, 1.0e6), 0);
        // the last frame is held longer than the first
        let held = |i: usize| (0..20000).filter(|ms| film_once(10.0, 20, *ms as f64) == i).count();
        assert!(held(19) > 2 * held(1));
        assert_eq!(film_once(12.0, 1, 10.0), 0, "a still picture stays still");
    }
}
