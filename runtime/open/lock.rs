//! What a power key press means, from polled samples (power.rs applies it).
//! Host tests: `make test-unit`. The passcode itself is the trusted UI's
//! (sysui.rs `Pass`); a record saved by the earlier lock in this file's place
//! is read by sysui.rs `Legacy`.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Press {
    /// Turn the screen off (and lock), or back on.
    Short,
    /// Two quick presses: show the power sheet (9 Dec; before, the Agent call).
    Double,
    /// Held LONG_NS: start the live Agent voice call, at that moment (9 Dec; before, the power sheet).
    Long,
}

/// os/interactions.js powerKey: `double` 0.32 s, `hold` 0.42 s.
pub const DOUBLE_NS: u64 = 320_000_000;
pub const LONG_NS: u64 = 420_000_000;

/// The power key, from polled samples. With the screen off a press acts as
/// the key goes down, so the screen wakes at once; with it on, a short press
/// waits briefly (DOUBLE_NS) after release so a second press triggers Double
/// (the power sheet) instead of sleeping, while holding the key starts the
/// Agent call.
#[derive(Default)]
pub struct Key {
    seen: bool,
    count: u32,
    /// When the key went down, and whether that press has acted already.
    down: Option<(u64, bool)>,
    /// Short press released while screen was on, waiting up to DOUBLE_NS for a second tap.
    pending_short: Option<u64>,
    /// Wake press released after waking from sleep, eligible to pair with a second tap.
    wake_release: Option<u64>,
    /// Held since before the first sample (the press that started the phone).
    stale: bool,
}

impl Key {
    /// `down` is the key's level and `count` the board's press counter (0 where
    /// it has none), which catches a press that came and went between samples.
    pub fn update(&mut self, down: bool, count: u32, now_ns: u64, screen_on: bool) -> Option<Press> {
        let first = !self.seen;
        let delta = if self.seen { count.wrapping_sub(self.count) } else { 0 };
        self.seen = true;
        self.count = count;
        if first {
            self.stale = down;
            return None;
        }
        if self.stale {
            self.stale = down;
            return None;
        }
        match (down, self.down) {
            (true, None) => {
                let is_second = self
                    .pending_short
                    .take()
                    .is_some_and(|up| now_ns.saturating_sub(up) <= DOUBLE_NS)
                    || self
                        .wake_release
                        .take()
                        .is_some_and(|up| now_ns.saturating_sub(up) <= DOUBLE_NS);
                if is_second {
                    self.down = Some((u64::MAX, true));
                    return Some(Press::Double);
                }
                self.down = Some((now_ns, !screen_on));
                (!screen_on).then_some(Press::Short)
            }
            (true, Some((since, _))) if since != u64::MAX && now_ns.saturating_sub(since) >= LONG_NS => {
                self.down = Some((u64::MAX, true));
                self.pending_short = None;
                self.wake_release = None;
                Some(Press::Long)
            }
            (true, Some(_)) => None,
            (false, Some((since, acted))) => {
                self.down = None;
                if !acted {
                    self.pending_short = Some(now_ns);
                } else if since != u64::MAX {
                    self.wake_release = Some(now_ns);
                }
                None
            }
            (false, None) => {
                if delta >= 2 {
                    self.pending_short = None;
                    self.wake_release = None;
                    return Some(Press::Double);
                }
                if delta == 1 {
                    let is_second = self
                        .pending_short
                        .take()
                        .is_some_and(|up| now_ns.saturating_sub(up) <= DOUBLE_NS)
                        || self
                            .wake_release
                            .take()
                            .is_some_and(|up| now_ns.saturating_sub(up) <= DOUBLE_NS);
                    if is_second {
                        return Some(Press::Double);
                    }
                    if !screen_on {
                        self.wake_release = Some(now_ns);
                        return Some(Press::Short);
                    }
                    self.pending_short = Some(now_ns);
                    return None;
                }
                if let Some(up) = self.pending_short {
                    if now_ns.saturating_sub(up) >= DOUBLE_NS {
                        self.pending_short = None;
                        if screen_on {
                            return Some(Press::Short);
                        }
                    }
                }
                if let Some(up) = self.wake_release {
                    if now_ns.saturating_sub(up) >= DOUBLE_NS {
                        self.wake_release = None;
                    }
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: u64 = 1_000_000;

    #[test]
    fn short_press_acts_after_double_window_while_on() {
        let mut k = Key::default();
        assert_eq!(k.update(false, 0, 0, true), None);
        assert_eq!(k.update(true, 0, 40 * MS, true), None);
        assert_eq!(k.update(true, 0, 80 * MS, true), None);
        assert_eq!(k.update(false, 0, 120 * MS, true), None);
        assert_eq!(k.update(false, 0, 430 * MS, true), None);
        assert_eq!(k.update(false, 0, 440 * MS, true), Some(Press::Short));
        assert_eq!(k.update(false, 0, 480 * MS, true), None);
    }

    #[test]
    fn double_press_while_on_fires_without_sleeping() {
        let mut k = Key::default();
        assert_eq!(k.update(false, 0, 0, true), None);
        assert_eq!(k.update(true, 0, 40 * MS, true), None);
        assert_eq!(k.update(false, 0, 120 * MS, true), None);
        assert_eq!(k.update(true, 0, 240 * MS, true), Some(Press::Double));
        assert_eq!(k.update(false, 0, 320 * MS, true), None);
        // After release, no delayed Short or Long follows.
        assert_eq!(k.update(false, 0, 900 * MS, true), None);
    }

    #[test]
    fn double_press_from_sleep_wakes_then_fires_double() {
        let mut k = Key::default();
        k.update(false, 0, 0, false);
        assert_eq!(k.update(true, 0, 40 * MS, false), Some(Press::Short));
        assert_eq!(k.update(false, 0, 120 * MS, true), None);
        assert_eq!(k.update(true, 0, 240 * MS, true), Some(Press::Double));
        assert_eq!(k.update(false, 0, 320 * MS, true), None);
        assert_eq!(k.update(false, 0, 900 * MS, true), None);
    }

    #[test]
    fn press_wakes_at_once_while_off() {
        let mut k = Key::default();
        k.update(false, 0, 0, false);
        assert_eq!(k.update(true, 0, 40 * MS, false), Some(Press::Short));
        // The screen is on by the time the key comes up: no second action.
        assert_eq!(k.update(true, 0, 80 * MS, true), None);
        assert_eq!(k.update(false, 0, 120 * MS, true), None);
        assert_eq!(k.update(false, 0, 600 * MS, true), None);
    }

    #[test]
    fn hold_is_long_once() {
        let mut k = Key::default();
        k.update(false, 0, 0, true);
        assert_eq!(k.update(true, 0, 0, true), None);
        assert_eq!(k.update(true, 0, 419 * MS, true), None);
        assert_eq!(k.update(true, 0, 420 * MS, true), Some(Press::Long));
        assert_eq!(k.update(true, 0, 3000 * MS, true), None);
        assert_eq!(k.update(false, 0, 3100 * MS, true), None);
        // Held from off: wake, then the agent.
        assert_eq!(k.update(true, 0, 4000 * MS, false), Some(Press::Short));
        assert_eq!(k.update(true, 0, 4900 * MS, true), Some(Press::Long));
        assert_eq!(k.update(false, 0, 5000 * MS, true), None);
    }

    #[test]
    fn counted_press_between_samples() {
        let mut k = Key::default();
        k.update(false, 5, 0, true);
        assert_eq!(k.update(false, 5, 40 * MS, true), None);
        assert_eq!(k.update(false, 6, 80 * MS, true), None);
        assert_eq!(k.update(false, 6, 440 * MS, true), Some(Press::Short));
        // Two fast counted presses within the double window -> Double.
        assert_eq!(k.update(false, 7, 600 * MS, true), None);
        assert_eq!(k.update(false, 8, 720 * MS, true), Some(Press::Double));
        // Two presses in a single poll interval -> Double.
        assert_eq!(k.update(false, 10, 1500 * MS, true), Some(Press::Double));
    }

    #[test]
    fn key_held_since_start_is_ignored() {
        let mut k = Key::default();
        assert_eq!(k.update(true, 0, 0, true), None);
        assert_eq!(k.update(true, 0, 2000 * MS, true), None);
        assert_eq!(k.update(false, 0, 2100 * MS, true), None);
        assert_eq!(k.update(true, 0, 3000 * MS, true), None);
        assert_eq!(k.update(false, 0, 3100 * MS, true), None);
        assert_eq!(k.update(false, 0, 3500 * MS, true), Some(Press::Short));
    }
}
