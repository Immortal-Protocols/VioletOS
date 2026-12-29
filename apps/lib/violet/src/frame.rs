//! One rhythm for every application's movement, and a meter for it on the handset.
//!
//! Applications used to draw a frame and then sleep a fixed time (8, 12 or 16 ms) before
//! the next: a frame then took its drawing time plus the sleep, so a screen that takes
//! 12 ms to draw moved at about 35 frames a second however short the sleep looked. Now the
//! next frame is due one period after the last one was shown (`due`), whatever the drawing
//! took: 60 a second wherever a frame fits in 16.7 ms, and at once when it does not.
//!
//! Every movement is computed for the frame's own instant on that grid (`time`), not for the
//! moment the loop happened to wake, so it moves the same distance every frame.
//!
//! `presented` is called by `Screen::show`. It also counts the gaps between frames and, when
//! a movement ends (no frame for 100 ms), writes one line for it to the log ("NAME: movement
//! N frames in T ms, gap avg/p95/max, over 20 ms K, woke late avg/p95"), so smoothness is
//! measured on the handset itself (`fogona-host status`).
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

/// The panel's period: 60 Hz.
pub const PERIOD: Duration = Duration::from_micros(16_667);
/// Presents closer together than this are parts of one frame.
const SAME_FRAME: Duration = Duration::from_millis(4);
/// A gap longer than this is a pause, not a slow frame.
const PAUSE: Duration = Duration::from_millis(100);

/// The period and a frame's parts, in nanoseconds.
const P: u64 = PERIOD.as_nanos() as u64;
const SAME: u64 = SAME_FRAME.as_nanos() as u64;

static BASE: OnceLock<Instant> = OnceLock::new();
static GRID: Mutex<Grid> = Mutex::new(Grid::NEW);
static METER: Mutex<Meter> = Mutex::new(Meter { gaps: Vec::new(), late: Vec::new(), since: None });

struct Meter {
    gaps: Vec<u32>,
    /// How late the loop woke for each frame's grid instant (`time`), microseconds.
    late: Vec<u32>,
    since: Option<Instant>,
}

fn base() -> Instant {
    *BASE.get_or_init(Instant::now)
}

fn nanos(at: Instant) -> u64 {
    at.saturating_duration_since(base()).as_nanos() as u64 + 1
}

fn grid() -> MutexGuard<'static, Grid> {
    GRID.lock().unwrap_or_else(|e| e.into_inner())
}

/// Handle an appearance notification on the drawing thread, before laying out the
/// next frame. A focus gain also catches commits missed while the app was suspended.
/// Only a new revision needs a repaint and invalidation of app-specific layout caches.
pub fn refresh_appearance(event: &crate::Event) -> bool {
    (event.config_changed() || event.focus_gained()) && crate::faceplate::refresh()
}

/// The frames of one application: a grid of one period, the instant the frame being drawn is
/// computed for, and the frame last shown. All instants are nanoseconds since BASE (0: none).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Grid {
    /// When the next frame is due to begin.
    next: u64,
    /// When the last frame was shown (none after a paced frame).
    last: u64,
    /// The frame of the grid for which "now" was last said (`due`).
    said: u64,
    /// The instant the frame being drawn is computed for (`time`), until it is shown.
    claim: u64,
    /// The last instant `time` gave: it never goes back.
    given: u64,
}

/// What a present was, for the meter.
#[derive(Debug, PartialEq)]
enum Shown {
    /// A film's frame at its own pace (`paced`): it ends a movement.
    Paced,
    /// A second part of a frame already shown.
    Part,
    /// The first frame after a paced one (or the first of all): no gap to measure.
    First,
    /// A frame this long after the one before.
    Gap(u64),
}

impl Grid {
    const NEW: Grid = Grid { next: 0, last: 0, said: 0, claim: 0, given: 0 };

    /// How long until the next frame is due (0: now). "Now" is said once for a frame: a
    /// movement that shows nothing on it (a list held against an end) is then told the next
    /// frame of the grid, and its loop does not spin. One long past (a pause) begins the grid
    /// again from now: this frame now, the next one a period later.
    fn due(&mut self, now: u64) -> u64 {
        if self.next == 0 {
            return 0;
        }
        if now > self.next + P {
            // (a frame that already took its instant takes this place on the grid)
            self.next = if self.claim != 0 && self.claim + P > now { self.claim.min(now) } else { now };
            self.said = self.next;
            return 0;
        }
        if now >= self.next {
            if self.said != self.next {
                self.said = self.next;
                return 0;
            }
            // (the loop waits: the instant it took for a frame it did not show is let go)
            self.claim = 0;
            return self.next + P - now;
        }
        self.claim = 0;
        self.next - now
    }

    /// The instant of the frame drawn at `at`, and how late the loop woke for it (the first
    /// time it is asked for). It is the same for the whole frame (a period at most) until the
    /// frame is shown, or the loop waits instead.
    fn time(&mut self, at: u64) -> (u64, Option<u64>) {
        if self.claim != 0 && at < self.claim + P && (self.claim >= self.next || at < self.next) {
            return (self.claim, None);
        }
        let on_grid = self.next != 0 && at >= self.next && at <= self.next + P;
        let slot = if on_grid {
            // the slot it woke for; more than half a period late, the one after
            self.next + (at + P / 2 - self.next) / P * P
        } else {
            // no grid yet, or after a pause: the movement begins now, its grid from here; or
            // before the frame is due: an event between two frames of the grid (a movement it
            // begins, then, begins when it came), or a frame drawn for one (shown now)
            at
        };
        let slot = slot.max(self.given);
        self.given = slot;
        self.claim = slot;
        // (the meter's "woke late": only for the frames of the grid)
        (slot, on_grid.then(|| at.saturating_sub(slot)))
    }

    /// A frame (or a part of one) was shown at `at`. The next one is due a period after the
    /// instant this one was computed for (never more than half a period ahead of the clock,
    /// see `time`). For an application that does not ask for its frames' instants, a period
    /// after the slot it was due in, and never more than a period after it was shown: frames
    /// drawn for events faster than the panel used to push the grid on a period each, until a
    /// fling after a long drag waited a second for its next frame.
    fn presented(&mut self, at: u64, paced: bool) -> Shown {
        if paced {
            // (the next frame after it begins a movement afresh: no gap is measured from here)
            self.last = 0;
            self.claim = 0;
            return Shown::Paced;
        }
        let last = self.last;
        if last != 0 && at.saturating_sub(last) < SAME {
            // (a second part of the same frame: the frame's time is its first part's)
            return Shown::Part;
        }
        self.last = at;
        self.next = if self.claim != 0 {
            self.claim + P
        } else {
            // (one period after the slot it was due in, or at once when that is long past)
            (self.next + P).max(at.saturating_sub(P / 2)).min(at + P)
        };
        self.claim = 0;
        if last == 0 {
            Shown::First
        } else {
            Shown::Gap(at - last)
        }
    }
}

/// How long until the next frame is due to begin, or zero when it is due now. Frames begin
/// on a grid of one period: a frame that took 10 ms to draw leaves 6.7 ms to wait, so the
/// frames are shown 16.7 ms apart; one that took longer than a period starts the next at
/// once.
pub fn due() -> Duration {
    let now = nanos(Instant::now());
    Duration::from_nanos(grid().due(now))
}

/// The instant of the frame being drawn now, on the grid of `due`: what every movement is
/// computed for (a coast, a spring, a glide, a clock-locked readout), instead of the moment
/// the loop happened to wake. Timer, event and scheduling jitter in the wake then no longer
/// becomes jitter in where things are drawn (2000 pt/s x 1 ms late is 4 device px); every
/// frame moves a thing by its speed times one period, as iOS samples at the display link's
/// target time (diag-perf M1).
///
/// A loop that wakes on time (or a little late) gets the grid instant it woke for, and the
/// next frame is due one period after it. Asked before the frame is due (an event between
/// two frames, a movement it begins, a frame drawn for it) or after a pause, it is now: a
/// movement begun by a touch begins when the touch came, and the first frame of the grid after
/// it shows it moved by the time between them. It is the same for every call while a frame is
/// drawn, and it never goes back.
pub fn time() -> Instant {
    let at = nanos(Instant::now());
    let (slot, late) = grid().time(at);
    if let Some(late) = late {
        woke_late(late);
    }
    base() + Duration::from_nanos(slot.saturating_sub(1))
}

/// How late the loop woke for the frame of the grid it draws (`time`), for the meter: once a
/// frame.
fn woke_late(ns: u64) {
    if let Ok(mut m) = METER.lock() {
        if m.late.len() >= 4096 {
            // (a loop that never shows a frame through `presented` is never reported)
            m.late.clear();
        }
        m.late.push((ns / 1000).min(u64::from(u32::MAX)) as u32);
    }
}

/// The next frame shown is paced on purpose: a picture's film playing at its own frames a
/// second (12 to 20), not a movement that should take every frame of the panel. The meter
/// neither counts it nor joins it to a movement; a movement under way ends with it.
pub fn paced() {
    PACED.store(true, Relaxed);
}

/// End any movement currently tracked by the frame meter (e.g. on `FOCUS_LOST`), flushing
/// its report now and clearing the last-frame timestamp so the next frame after returning
/// never reports a stale pre-focus movement or joins across a non-motion boundary.
pub fn end_movement() {
    PACED.store(false, Relaxed);
    {
        let mut g = grid();
        g.last = 0;
        g.claim = 0;
    }
    if let Ok(mut m) = METER.lock() {
        report(&mut m);
        m.since = None;
    }
}

static PACED: AtomicBool = AtomicBool::new(false);

/// A frame (or a part of one) was shown now.
pub fn presented() {
    let now = Instant::now();
    let shown = grid().presented(nanos(now), PACED.swap(false, Relaxed));
    let gap = match shown {
        Shown::Part | Shown::First => return,
        Shown::Paced => {
            if let Ok(mut m) = METER.lock() {
                report(&mut m);
                m.since = None;
            }
            return;
        }
        Shown::Gap(gap) => Duration::from_nanos(gap),
    };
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
    let mut late = std::mem::take(&mut m.late);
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
    // how late the loop woke for the frames' grid instants (`time`): what jitter `time` keeps
    // out of the movement (diag-perf M1: "add 'late vs NEXT' to the frame meter")
    let woke = if late.is_empty() {
        String::new()
    } else {
        late.sort_unstable();
        let mean = late.iter().map(|&v| u64::from(v)).sum::<u64>() / late.len() as u64;
        let p95 = late[(late.len() * 95 / 100).min(late.len() - 1)];
        format!(", woke late avg {:.1} p95 {:.1} ms", mean as f64 / 1000.0, f64::from(p95) / 1000.0)
    };
    println!("{name}: movement {} frames in {} ms, gap avg {:.1} p95 {:.1} max {:.1} ms, over 20 ms {}{woke}", g.len() + 1, total / 1000, avg as f64 / 1000.0, f64::from(p95) / 1000.0, f64::from(*g.last().unwrap()) / 1000.0, slow);
}

/// A position that is reported in steps (a microphone's buffers, a player's chunks), shown as
/// a clock locked to the frames: at each frame's own instant (`time`), so it moves the same
/// distance every frame, a report's worth behind the latest report so it never shows what
/// was not heard yet. Reports that come a little early or late (a buffer completed with the
/// driver's next period, a report seen at the next frame) change nothing; one further off only
/// bends its pace by a few per cent until it is caught up (a slew, not a jump); one far off
/// (a seek, skipped silence) is taken at once. Recorder's waveform and Music's scale run on it
/// (diag-perf perf-5, perf-9): drawn at what the reports last said they jumped 6 device px
/// twenty times a second.
#[derive(Clone, Copy, Debug)]
pub struct Readout {
    /// What was shown, and for which frame.
    shown: f64,
    at: Option<Instant>,
    /// The latest report: the position (seconds) and when it was made.
    heard: f64,
    heard_at: Option<Instant>,
    /// Seconds of position a second (a playback speed; 1 while recording).
    rate: f64,
    /// How far behind the latest report it is shown: one report's worth.
    lag: f64,
}

impl Default for Readout {
    fn default() -> Self {
        Readout { shown: 0.0, at: None, heard: 0.0, heard_at: None, rate: 1.0, lag: 0.0 }
    }
}

/// Further off than this from where it should be, it is set there at once.
const RESYNC: f64 = 0.25;
/// Within this of where it should be it runs at its own pace: the jitter of the reports (and
/// of when they are seen) never shows as a frame moved more or less than the others.
const STEADY: f64 = 0.012;
/// Beyond that, it catches up a gap of this many seconds in about a second: 25 ms past the
/// steady band bends its pace by 6 per cent.
const CATCH_UP: f64 = 0.4;

impl Readout {
    /// At `t` and still (opened, stopped, sought, a recording begun).
    pub fn reset(&mut self, t: f64) {
        *self = Readout { shown: t, heard: t, rate: self.rate, lag: self.lag, ..Default::default() };
    }

    /// A report: at `heard` seconds at the instant `at`, running at `rate`, `lag` behind it.
    pub fn report(&mut self, heard: f64, at: Instant, rate: f64, lag: f64) {
        if self.heard_at.is_none() {
            // the clock starts at its first report, from where it stands
            self.at = Some(at);
            self.shown = self.shown.min(heard);
        }
        (self.heard, self.heard_at, self.rate, self.lag) = (heard, Some(at), rate, lag);
    }

    /// Where it is shown at the frame `now` (`time`).
    pub fn frame(&mut self, now: Instant) -> f64 {
        let Some(heard_at) = self.heard_at else {
            self.at = Some(now);
            return self.shown;
        };
        let since = |t: Instant| now.saturating_duration_since(t).as_secs_f64();
        // where it should be: the latest report run on at its rate, a report behind, and never
        // past what was heard
        let ideal = (self.heard + since(heard_at) * self.rate - self.lag).min(self.heard);
        let dt = self.at.map_or(0.0, since);
        self.at = Some(now);
        let off = ideal - self.shown;
        if off.abs() > RESYNC {
            self.shown = ideal;
        } else {
            let beyond = off - off.clamp(-STEADY, STEADY);
            let pace = (1.0 + beyond / CATCH_UP).clamp(0.0, 1.25);
            self.shown = (self.shown + dt * self.rate * pace).min(self.heard);
        }
        self.shown
    }

    /// What it showed at the last frame.
    pub fn shown(&self) -> f64 {
        self.shown
    }

    /// The latest report.
    pub fn heard(&self) -> f64 {
        self.heard
    }

    /// It still has somewhere to go without another report (not caught up with what was heard).
    pub fn moving(&self) -> bool {
        self.heard_at.is_some() && self.shown < self.heard - 1e-6
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: u64 = 1_000_000;

    /// A deterministic jitter source.
    fn jitter(seed: u64) -> impl FnMut(u64) -> u64 {
        let mut seed = seed;
        move |n: u64| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed % n.max(1)
        }
    }

    #[test]
    fn a_loop_that_shows_nothing_waits_a_period_and_does_not_spin() {
        let mut g = Grid { next: 1, ..Grid::NEW };
        let now = 1_000 * MS;
        assert_eq!(g.due(now), 0, "long overdue: at once");
        assert!(g.due(now + MS) > P / 2, "then a period, not again at once");
        // due now, nothing shown: said once, then the rest of the period
        let later = now + P + P / 4;
        assert_eq!(g.due(later), 0);
        assert!(g.due(later) > 0, "not again at once");
        // and the real clock's wrapper answers
        let _ = due();
    }

    #[test]
    fn frames_begin_on_a_grid_of_one_period() {
        // steady: drawing takes 10 ms, so each frame is shown 10 ms after it began; the next
        // begins one period after this one began, not one period after it was shown
        let mut g = Grid { next: 1_000 * MS, last: 1_000 * MS - P + 10 * MS, ..Grid::NEW };
        for k in 0..5u64 {
            let began = 1_000 * MS + k * P;
            assert_eq!(g.next, began);
            assert_eq!(g.due(began), 0);
            g.presented(began + 10 * MS, false);
        }
        // a frame that took 30 ms: the next begins at once
        let began = g.next;
        g.due(began);
        g.presented(began + 30 * MS, false);
        assert_eq!(g.due(began + 30 * MS + 1), 0);
        // a new movement after a pause: at once, then on the grid again
        let mut g = Grid { next: 5 * MS, last: 5 * MS, ..Grid::NEW };
        assert_eq!(g.due(9_000 * MS), 0);
        g.presented(9_003 * MS, false);
        assert!(g.next <= 9_000 * MS + P, "the next frame a period after the first, not two");
    }

    /// The loops of the applications, on a clock with jitter: Recorder's (the frame's instant
    /// first, then `due`), Notes' (`due` first), and one that draws for every event without
    /// asking `due` (Settings while a finger moves).
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Pattern {
        TimeFirst,
        DueFirst,
        EveryEvent,
    }

    /// Runs `frames` frames of a loop after a pause, waking up to `wobble` early or late and
    /// drawing for 4 to 9 ms; returns each drawn frame's instant and when it was shown.
    fn run(pattern: Pattern, frames: usize, wobble: u64, seed: u64) -> (Vec<u64>, Vec<u64>, Grid) {
        let mut rand = jitter(seed);
        // a movement long ago
        let mut g = Grid { next: 1_000 * MS, last: 990 * MS, given: 990 * MS, ..Grid::NEW };
        let mut now = 5_000 * MS + 3 * MS;
        let (mut times, mut shows) = (Vec::new(), Vec::new());
        let mut guard = 0;
        while times.len() < frames {
            guard += 1;
            assert!(guard < 100_000, "the loop spins");
            match pattern {
                Pattern::TimeFirst => {
                    let (t, _) = g.time(now);
                    if g.due(now) == 0 {
                        times.push(t);
                        now += 4 * MS + rand(5 * MS);
                        g.presented(now, false);
                        shows.push(now);
                    }
                }
                Pattern::DueFirst => {
                    if g.due(now) == 0 {
                        times.push(g.time(now).0);
                        now += 4 * MS + rand(5 * MS);
                        g.presented(now, false);
                        shows.push(now);
                    }
                }
                Pattern::EveryEvent => {
                    times.push(g.time(now).0);
                    now += 2 * MS;
                    g.presented(now, false);
                    shows.push(now);
                    // events every 8 ms
                    now += 6 * MS;
                    continue;
                }
            }
            // the wait: until the frame is due, give or take the wake's own jitter
            let wait = g.due(now);
            let wake = (now + wait + rand(2 * wobble + 1)).saturating_sub(wobble);
            now = wake.max(now + 1);
        }
        (times, shows, g)
    }

    /// diag-perf M1: a loop that wakes up to 3 ms early or late (timer, events, scheduling)
    /// and draws for 4 to 9 ms computes every frame for an instant exactly one period after
    /// the last, from the second frame of the movement on, so a coast moves the same distance
    /// every frame. Computed for the wake time instead, the same coast steps by up to 2 device
    /// px more or less.
    #[test]
    fn a_frame_s_time_is_its_grid_instant_whatever_the_wake_s_jitter() {
        // a coast at 2000 pt/s that decays (the list's own curve), in device px
        let coast = |t: f64| 2.0 * 2000.0 * 0.325 * (1.0 - (-t / 0.325).exp());
        let decay = (-PERIOD.as_secs_f64() / 0.325).exp();
        for pattern in [Pattern::TimeFirst, Pattern::DueFirst] {
            for seed in [0x2545_f491_4f6c_dd1d, 7, 99] {
                let (times, shows, _) = run(pattern, 120, 3 * MS, seed);
                for (n, pair) in times.windows(2).enumerate() {
                    assert_eq!(pair[1] - pair[0], P, "{pattern:?}: one period a frame, frame {n}: {times:?}");
                }
                // shown a period apart too (no frame lost as a movement begins)
                assert!(shows[1] - shows[0] < P + 10 * MS, "{pattern:?}: {}", shows[1] - shows[0]);
                let at = |n: u64| (n - times[0]) as f64 / 1e9;
                let steps: Vec<f64> = times.windows(2).map(|w| coast(at(w[1])) - coast(at(w[0]))).collect();
                let rough = steps.windows(2).take(40).map(|w| (w[1] - w[0] * decay).abs()).fold(0.0f64, f64::max);
                assert!(rough < 1e-6, "{pattern:?}: {rough}");
            }
        }
        // the same coast at the wake times jumps
        let (_, shows, _) = run(Pattern::TimeFirst, 60, 3 * MS, 5);
        let at = |n: u64| (n - shows[0]) as f64 / 1e9;
        let steps: Vec<f64> = shows.windows(2).map(|w| coast(at(w[1])) - coast(at(w[0]))).collect();
        let rough = steps.windows(2).take(40).map(|w| (w[1] - w[0] * decay).abs()).fold(0.0f64, f64::max);
        assert!(rough > 2.0, "wake time: {rough}");
    }

    /// A loop that draws for every event (faster than the panel) computes those frames for
    /// when they are drawn, never ahead of the clock, and when the events stop the next frame
    /// is due within a period: not after all the periods the events used to push the grid on
    /// by (a fling after a long drag then waited a second for its next frame).
    #[test]
    fn frames_drawn_for_every_event_do_not_push_the_grid_ahead() {
        let (times, shows, mut g) = run(Pattern::EveryEvent, 125, 0, 3);
        for (t, s) in times.iter().zip(&shows) {
            assert!(*t <= *s, "never ahead of when it is shown");
            assert!(*s - *t <= P, "nor behind by more than a period");
        }
        assert!(times.windows(2).all(|w| w[1] >= w[0]), "never back");
        let last = *shows.last().unwrap();
        assert!(g.due(last + 6 * MS) <= P, "the next frame within a period");
    }

    /// One instant for the whole frame, however long it takes to draw; a frame drawn more than
    /// half a period late takes the next slot and the frame after it is due a period later;
    /// a touch between two frames begins its movement when it came, and the next frame of the
    /// grid is still due on the grid.
    #[test]
    fn a_frame_keeps_its_instant_and_late_frames_keep_the_grid() {
        let next = 1_000 * MS;
        let mut g = Grid { next, last: next - P + 3 * MS, given: next - P, ..Grid::NEW };
        // woken 0.4 ms early: now, and the loop is told to wait; on time: the slot, the same
        // while it draws 14 ms
        assert_eq!(g.time(next - 400_000).0, next - 400_000);
        assert!(g.due(next - 400_000) > 0);
        assert_eq!(g.time(next + 300_000).0, next);
        assert_eq!(g.due(next + 300_000), 0);
        assert_eq!(g.time(next + 14 * MS).0, next);
        g.presented(next + 14 * MS, false);
        assert_eq!(g.next, next + P);
        // woken 9 ms late (more than half a period): the slot after; the frame after it is due
        // a period later, not at once on the same slot
        let (t, late) = g.time(next + P + 9 * MS);
        assert_eq!((t, late), (next + 2 * P, Some(0)));
        g.presented(next + P + 12 * MS, false);
        assert_eq!(g.next, next + 3 * P);
        // a touch 12 ms before the next frame: a movement it begins begins then; the loop
        // waits for the frame, which is computed for its slot, 12 ms on
        let touch = next + 3 * P - 12 * MS;
        assert_eq!(g.time(touch).0, touch);
        assert!(g.due(touch) > 0);
        assert_eq!(g.claim, 0);
        assert_eq!(g.time(next + 3 * P + MS).0, next + 3 * P);
        g.presented(next + 3 * P + 4 * MS, false);
        // an application that draws at once for an event (between two frames): that frame is
        // computed for now, and the grid follows it
        let event = next + 4 * P - 9 * MS;
        assert_eq!(g.time(event).0, event);
        assert_eq!(g.time(event + 3 * MS).0, event, "one instant for the frame");
        g.presented(event + 3 * MS, false);
        assert_eq!(g.next, event + P);
        // and the real clock's wrapper never goes back, nor more than a period ahead
        let mut was = time();
        for _ in 0..50 {
            let now = time();
            assert!(now >= was);
            assert!(now <= Instant::now() + PERIOD * 2);
            was = now;
        }
    }

    /// What asking for the frame's instant costs (it is asked a few dozen times a frame: every
    /// key's spring, every motion begun): `cargo test --release -p violet -- --ignored
    /// --nocapture what_time_costs`.
    #[test]
    #[ignore]
    fn what_time_costs() {
        let n = 200_000;
        let t0 = Instant::now();
        for _ in 0..n {
            std::hint::black_box(time());
        }
        println!("frame::time(): {:.1} ns a call", t0.elapsed().as_nanos() as f64 / f64::from(n));
        let t0 = Instant::now();
        for _ in 0..n {
            std::hint::black_box(Instant::now());
        }
        println!("Instant::now(): {:.1} ns a call", t0.elapsed().as_nanos() as f64 / f64::from(n));
    }

    /// A paced frame (a film) ends a movement; the next movement begins afresh.
    #[test]
    fn a_paced_frame_ends_a_movement() {
        let mut g = Grid { next: 1_000 * MS, last: 1_000 * MS - P, ..Grid::NEW };
        g.time(1_000 * MS);
        assert_eq!(g.presented(1_001 * MS, true), Shown::Paced);
        assert_eq!((g.last, g.claim), (0, 0));
        assert_eq!(g.presented(1_090 * MS, false), Shown::First);
        assert!(matches!(g.presented(1_090 * MS + P, false), Shown::Gap(_)));
        assert_eq!(g.presented(1_090 * MS + P + MS, false), Shown::Part);
    }

    /// perf-5: reports that come a few ms early or late (a buffer that completes with the
    /// driver's next period, a report seen at the next frame) leave the readout running at its
    /// own pace, exactly a period a frame; one far off is taken at once; it never goes past
    /// what was heard.
    #[test]
    fn a_readout_runs_at_its_pace_through_the_reports_jitter() {
        let t0 = Instant::now();
        let at = |s: f64| t0 + Duration::from_secs_f64(s);
        let p = PERIOD.as_secs_f64();
        let mut r = Readout::default();
        r.reset(0.0);
        let mut rand = jitter(11);
        let mut reports = 0u32;
        let mut was = 0.0;
        for f in 0..240u32 {
            let now = 0.01 + f64::from(f) * p;
            loop {
                let due = f64::from(reports + 1) * 0.05;
                // each report up to 5 ms early or late
                let wobble = (rand(11) as f64 - 5.0) / 1000.0;
                if due + wobble > now {
                    break;
                }
                reports += 1;
                // (shown a report and a frame behind: room for a late one)
                r.report(due, at(due + wobble), 1.0, 0.05 + p);
            }
            let shown = r.frame(at(now));
            assert!(shown <= r.heard() + 1e-9);
            if f > 6 {
                assert!((shown - was - p).abs() < 1e-9, "frame {f}: {}", shown - was);
            }
            was = shown;
        }
        // far off: at once
        r.report(9.0, at(13.0), 1.0, 0.05 + p);
        assert!((r.frame(at(13.0)) - (8.95 - p)).abs() < 1e-9);
        // the reports stop: it runs on to what was heard and stops there
        let mut t = 13.0;
        for _ in 0..10 {
            t += p;
            r.frame(at(t));
        }
        assert_eq!(r.shown(), r.heard());
        assert!(!r.moving());
    }

    #[test]
    fn vsync_pacer_aligns_before_vsync_and_avoids_double_queueing() {
        let mut p = VsyncPacer::new();
        let period = 16_667u32;
        let v0 = 1_000_000u64;
        let info0 = crate::device::VsyncInfo { seq: 10, period_us: period, timestamp_us: v0 };

        // Right after VSync 10 (+500 us), pacer delays until V11 - DEFAULT_LEAD_US.
        let w = p.due(info0, v0 + 500);
        let expected_start = v0 + u64::from(period) - VsyncPacer::DEFAULT_LEAD_US;
        assert_eq!(w, Duration::from_micros(expected_start - (v0 + 500)));

        // Draw takes 3.2 ms, OpenRT copy+SHOW takes 4.6 ms -> finishes at v0 + 6167 + 7800 = v0 + 13967 (< V11!).
        p.begin_draw(expected_start);
        let show_start = expected_start + 3_200;
        let end = show_start + 4_600;
        p.after_show(Some(info0), info0, show_start, end, true);
        // Lead should tighten to ~8.6 ms? EMA (10500 -> 9825? Wait: work_us starts 9000 -> (9000*3 + 7800)/4 = 8700 -> +1800 = 10500).
        // Next frame immediately after show() (still before V11) MUST target V12, NOT V11!
        let w2 = p.due(info0, end + 100);
        assert!(w2 >= Duration::from_micros(7_000), "must not schedule into already-occupied V11: w2={w2:?}");

        // Overrun: when draw+copy starts at target V2 - lead and finishes past V2 non-blockingly,
        // queued_vsync_us resets to 0 so V3 is NOT double-skipped into a 33.3 ms gap, and lead bumps up.
        let prev_lead = p.lead_us;
        let info1 = crate::device::VsyncInfo { seq: 11, period_us: period, timestamp_us: v0 + u64::from(period) };
        let v2 = v0 + 2 * u64::from(period);
        let start2 = v2 - prev_lead;
        assert_eq!(p.due(info1, start2), Duration::ZERO);
        p.begin_draw(start2);
        let over_show_start = v2 - 2_000;
        let over_end = v2 + 800; // work = prev_lead + 800 > prev_lead, crossed V2!
        let info2 = crate::device::VsyncInfo { seq: 12, period_us: period, timestamp_us: v2 };
        p.after_show(Some(info1), info2, over_show_start, over_end, true);
        assert!(p.lead_us > prev_lead);
        // After crossing V2 at v2 + 800, V3 MUST NOT be skipped: next frame waits until V3 - lead!
        let v3 = v0 + 3 * u64::from(period);
        let w_after_cross = p.due(info2, over_end + 100);
        assert!(w_after_cross <= Duration::from_micros(v3 - p.lead_us - (over_end + 100)),
            "must target V3 without 33 ms skip: w={w_after_cross:?}");

        // Skip: when frame_due fires at V3 - lead and show() is skipped (sub-pixel scroll),
        // skip_frame() advances past V3 so due() waits for V4 - lead instead of spinning at ZERO.
        let now_spin = v3 - p.lead_us + 200;
        assert_eq!(p.due(info2, now_spin), Duration::ZERO);
        p.skip_frame(now_spin);
        let w_after_skip = p.due(info2, now_spin + 400);
        assert!(w_after_skip >= Duration::from_micros(10_000), "must not spin at Duration::ZERO after skip: {w_after_skip:?}");
    }

    #[test]
    fn end_movement_resets_grid_and_clears_buffered_gaps() {
        let mut g = Grid::NEW;
        assert_eq!(g.presented(10_000_000, false), Shown::First);
        assert_eq!(g.presented(26_667_000, false), Shown::Gap(16_667_000));
        // Paced frame clears `last` and `claim`, so a subsequent frame starts fresh
        // instead of measuring an idle gap (e.g. 59 ms) from an earlier status redraw.
        assert_eq!(g.presented(40_000_000, true), Shown::Paced);
        assert_eq!(g.presented(99_000_000, false), Shown::First);

        // `end_movement()` flushes/clears METER and resets GRID so a pre-FOCUS_LOST
        // movement is not held until FOCUS_GAINED and no stale gap is joined.
        {
            let mut m = METER.lock().unwrap_or_else(|e| e.into_inner());
            m.gaps.clear();
            m.late.clear();
            m.gaps.extend_from_slice(&[16_700, 16_700]);
        }
        end_movement();
        {
            let m = METER.lock().unwrap_or_else(|e| e.into_inner());
            assert!(m.gaps.is_empty(), "end_movement must clear buffered gaps");
            assert!(m.since.is_none(), "end_movement must clear movement start");
        }
        let g_after = *grid();
        assert_eq!(g_after.last, 0);
        assert_eq!(g_after.claim, 0);
    }
}

/// Hardware VSync-aligned frame pacer for `Screen` loops: anchors frame start at
/// `next_vsync - lead_us` so input coalescing runs as close to VSync as possible while
/// `draw + present` completes just before scanout starts (avoiding double-buffer stalls).
pub struct VsyncPacer {
    queued_vsync_us: u64,
    work_us: u64,
    lead_us: u64,
    draw_start_us: u64,
    target_vsync_us: u64,
}

impl Default for VsyncPacer {
    fn default() -> Self {
        Self::new()
    }
}

impl VsyncPacer {
    const MIN_LEAD_US: u64 = 5_000;
    const MAX_LEAD_US: u64 = 13_000;
    const DEFAULT_WORK_US: u64 = 8_500;
    const DEFAULT_LEAD_US: u64 = 10_900;
    const MARGIN_US: u64 = 2_400;

    pub const fn new() -> Self {
        Self {
            queued_vsync_us: 0,
            work_us: Self::DEFAULT_WORK_US,
            lead_us: Self::DEFAULT_LEAD_US,
            draw_start_us: 0,
            target_vsync_us: 0,
        }
    }

    pub fn begin_draw(&mut self, now_us: u64) {
        self.draw_start_us = now_us;
    }

    /// Consume the currently due VSync slot when a paced frame completes without calling `show()`
    /// (e.g. coast step moved < 1 device px), preventing `due()` from spinning at `Duration::ZERO`.
    pub fn skip_frame(&mut self, now_us: u64) {
        self.draw_start_us = 0;
        if self.target_vsync_us != 0 && now_us >= self.target_vsync_us.saturating_sub(self.lead_us) {
            self.queued_vsync_us = self.queued_vsync_us.max(self.target_vsync_us);
        }
    }

    fn next_vsync_gt(now_us: u64, info: crate::device::VsyncInfo) -> u64 {
        let p = u64::from(info.period_us).max(4_000);
        if now_us < info.timestamp_us {
            info.timestamp_us
        } else {
            let periods = (now_us - info.timestamp_us) / p + 1;
            info.timestamp_us + periods * p
        }
    }

    pub fn due(&mut self, info: crate::device::VsyncInfo, now_us: u64) -> Duration {
        let p = u64::from(info.period_us).clamp(4_000, 50_000);
        let next_v = Self::next_vsync_gt(now_us, info);
        let free_v = if self.queued_vsync_us != 0 && next_v <= self.queued_vsync_us + p / 4 {
            next_v + p
        } else {
            next_v
        };
        self.target_vsync_us = free_v;
        let start_us = free_v.saturating_sub(self.lead_us);
        Duration::from_micros(start_us.saturating_sub(now_us))
    }

    pub fn after_show(
        &mut self,
        before: Option<crate::device::VsyncInfo>,
        after: crate::device::VsyncInfo,
        show_start_us: u64,
        end_us: u64,
        large: bool,
    ) {
        let p = u64::from(after.period_us).clamp(4_000, 50_000);
        let draw_start = core::mem::take(&mut self.draw_start_us);
        let Some(b) = before else {
            self.queued_vsync_us = 0;
            return;
        };
        let entered_v = Self::next_vsync_gt(show_start_us, b);
        if after.seq == b.seq {
            // show() returned before entered_v without blocking: that VSync slot is now occupied.
            self.queued_vsync_us = entered_v;
            if large && draw_start != 0 {
                let work = end_us.saturating_sub(draw_start);
                if work < p {
                    self.work_us = (self.work_us * 3 + work) / 4;
                    self.lead_us = (self.work_us + Self::MARGIN_US).clamp(Self::MIN_LEAD_US, Self::MAX_LEAD_US);
                }
            }
        } else {
            // show() crossed a VSync boundary (blocked on previous frame or slightly overran):
            // the upcoming VSync after end_us is free to target, so never skip an extra 16.7 ms.
            self.queued_vsync_us = 0;
            if large && draw_start != 0 && self.target_vsync_us != 0 && end_us > self.target_vsync_us {
                let work = end_us.saturating_sub(draw_start);
                if work > self.lead_us && end_us.saturating_sub(show_start_us) < p / 2 {
                    self.lead_us = (self.lead_us + 500).min(Self::MAX_LEAD_US);
                }
            }
        }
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
