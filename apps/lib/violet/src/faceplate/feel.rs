//! What a touch feels like: the reference's `haptic(name)` (src/motion/haptics.js) for the
//! applications and the shared parts. One call, at the moment the thing happens (the frame
//! of the visual change it belongs to), never per frame. The six signals and where each one
//! belongs are interactions.haptics.table; the motor itself is `crate::haptic`.
//!
//! Two things the reference does here as well:
//! - never two signals within `interactions::haptics::GAP` ms: the later one is dropped
//!   unless it is stronger (tick < press < commit < success = warning < error);
//! - every signal can be seen by a tool: `record` starts keeping the names in order (tests
//!   read them with `take`); nothing is kept while it is off.
use std::cell::{Cell, RefCell};
use std::time::Instant;

use super::interactions::haptics::GAP;

/// How strong a signal is, for the gap (haptics.js RANK); 0 for an unknown name.
pub fn rank(kind: &str) -> u8 {
    match kind {
        "tick" => 1,
        "press" => 2,
        "commit" => 3,
        "success" | "warning" => 4,
        "error" => 5,
        _ => 0,
    }
}

thread_local! {
    static LAST: Cell<Option<(Instant, u8)>> = const { Cell::new(None) };
    static SEEN: RefCell<Option<Vec<&'static str>>> = const { RefCell::new(None) };
}

/// Whether a signal of `rank` may play `ms` after the last one, which had rank `last`.
pub fn passes(ms: f32, rank: u8, last: Option<u8>) -> bool {
    match last {
        Some(last) => ms >= GAP || rank > last,
        None => true,
    }
}

/// Feel `kind` now: "tick", "press", "commit", "success", "warning" or "error". Returns
/// whether it was played (false: an unknown name, or a weaker signal inside the gap).
pub fn haptic(kind: &'static str) -> bool {
    let r = rank(kind);
    if r == 0 {
        return false;
    }
    let now = Instant::now();
    let last = LAST.with(Cell::get);
    let ms = last.map_or(f32::INFINITY, |(at, _)| now.duration_since(at).as_secs_f32() * 1000.0);
    if !passes(ms, r, last.map(|(_, r)| r)) {
        return false;
    }
    LAST.with(|l| l.set(Some((now, r))));
    SEEN.with(|s| {
        if let Some(seen) = s.borrow_mut().as_mut() {
            seen.push(kind);
        }
    });
    crate::haptic(kind);
    true
}

/// Start (or stop) keeping the signals felt on this thread, for a test or a tool. Starting
/// also forgets the last signal, so the gap does not reach across tests.
pub fn record(on: bool) {
    SEEN.with(|s| *s.borrow_mut() = on.then(Vec::new));
    LAST.with(|l| l.set(None));
}

/// The signals felt since `record(true)` or the last `take`, in order; and forget the last
/// signal, so that the next one is not held back by the gap.
pub fn take() -> Vec<&'static str> {
    LAST.with(|l| l.set(None));
    SEEN.with(|s| s.borrow_mut().as_mut().map(std::mem::take).unwrap_or_default())
}

/// The press signal of a key in the shared look (fp-button's `pressable`): every strong,
/// accent and square key gives "press" on touch-down; any other key gives nothing.
pub fn key_press(strong_or_accent: bool, square: bool) -> Option<&'static str> {
    (strong_or_accent || square).then_some("press")
}

/// Feel the touch-down on a key of `tone` (see `key_press`): call it on the frame the key
/// goes down, never again while it is held.
pub fn key_down(tone: super::parts::Tone, square: bool) {
    use super::parts::Tone;
    if let Some(kind) = key_press(matches!(tone, Tone::Strong | Tone::Accent), square) {
        haptic(kind);
    }
}

/// A value that moves in steps under the finger (a slider, a dial, a stepper): a tick at
/// each new step, a firmer commit at either end (slider.js: a notch is a twentieth).
/// (slider.js: the commit is for the value at its very end, `v === min || v === max`, not
/// for the last twentieth before it.)
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Notches {
    last: Option<i32>,
    value: Option<f32>,
}

impl Notches {
    /// Begin a drag at `share` (0 to 1) without a signal.
    pub fn start(&mut self, share: f32) {
        let share = share.clamp(0.0, 1.0);
        self.last = Some(Self::notch(share));
        self.value = Some(share);
    }
    fn notch(share: f32) -> i32 {
        (share.clamp(0.0, 1.0) * 20.0).round() as i32
    }
    /// The finger has moved the value to `share` (0 to 1, the value already put in its own
    /// steps): commit when it reaches either end, tick at a new twentieth, nothing while the
    /// value or its twentieth stays. Returns what was felt.
    pub fn moved(&mut self, share: f32) -> Option<&'static str> {
        let share = share.clamp(0.0, 1.0);
        if self.value.replace(share) == Some(share) {
            return None;
        }
        let n = Self::notch(share);
        let was = self.last.replace(n);
        let kind = if share <= 0.0 || share >= 1.0 {
            "commit"
        } else if was != Some(n) {
            "tick"
        } else {
            return None;
        };
        haptic(kind).then_some(kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gap_drops_a_weaker_or_equal_signal_and_lets_a_stronger_one_through() {
        assert!(passes(10.0, 1, None));
        assert!(!passes(10.0, 1, Some(1)));
        assert!(!passes(39.0, 2, Some(3)));
        assert!(passes(39.0, 3, Some(2)));
        assert!(passes(40.0, 1, Some(5)));
    }

    #[test]
    fn signals_are_kept_only_while_recording_and_the_gap_holds_back_a_second_tick() {
        record(false);
        haptic("tick");
        record(true);
        assert_eq!(take(), Vec::<&str>::new());
        assert!(haptic("tick"));
        assert!(!haptic("tick"), "a second tick inside the gap is dropped");
        assert!(haptic("commit"), "a stronger one is not");
        assert!(!haptic("sigh"));
        assert_eq!(take(), ["tick", "commit"]);
        record(false);
    }

    #[test]
    fn strong_accent_and_square_keys_press_and_others_do_not() {
        assert_eq!(key_press(true, false), Some("press"));
        assert_eq!(key_press(false, true), Some("press"));
        assert_eq!(key_press(false, false), None);
    }

    #[test]
    fn notches_tick_at_each_twentieth_and_commit_at_the_ends() {
        record(true);
        let mut n = Notches::default();
        n.start(0.5);
        assert_eq!(n.moved(0.51), None);
        assert_eq!(n.moved(0.56), Some("tick"));
        take();
        assert_eq!(n.moved(1.0), Some("commit"));
        take();
        assert_eq!(n.moved(1.0), None);
        record(false);
    }

    /// slider.js: 98 of 100 is a tick (not the commit of its twentieth); 100 is the commit,
    /// felt although the twentieth did not change.
    #[test]
    fn notches_commit_at_the_very_end_not_at_the_last_twentieth() {
        record(true);
        let mut n = Notches::default();
        n.start(0.5);
        assert_eq!(n.moved(0.98), Some("tick"));
        take();
        assert_eq!(n.moved(0.99), None, "the same twentieth, not yet the end");
        assert_eq!(n.moved(1.0), Some("commit"));
        take();
        assert_eq!(n.moved(0.02), Some("tick"));
        take();
        assert_eq!(n.moved(0.0), Some("commit"));
        record(false);
    }
}
