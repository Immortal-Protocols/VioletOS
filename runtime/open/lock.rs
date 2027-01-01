//! What a power key press means, from polled samples (power.rs applies it).
//! Host tests: `make test-unit`. The passcode itself is the trusted UI's
//! (sysui.rs `Pass`); a record saved by the earlier lock in this file's place
//! is read by sysui.rs `Legacy`.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Press {
    /// One tap, or the initial wake press.
    Short,
    Double,
    Long,
}

/// `Mute`: the Agent's microphone on or off, the call goes on (an app's live session). `Talk`: the key is held during that
/// session where it calls Violet: the Agent hears `…:talk` (power.rs) and asks Violet aside, the session on hold
/// (docs/app-sessions.md §5 "Aside"). Without it the hold only found the call on and did nothing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum KeyAction { Wake, Sleep, EndAndSleep, ToggleVoice, Mute, Hold, Talk, Nothing }
#[derive(Clone, Copy)]
pub struct KeyContext {
    pub awake: bool,
    pub covered: bool,
    pub shortcut: bool,
    pub mac: bool,
    pub voice_on: bool,
    /// This physical press already woke the screen. It cannot sleep it again.
    pub waking: bool,
    /// The Agent carries an installed app's live session (`agent.voice` = `app`, docs/app-sessions.md): a workout with the
    /// phone in a pocket. A tap mutes or unmutes, two put the screen out and keep the call, whether or not the lock is up and
    /// whether or not the key calls Violet; holding it where it calls Violet asks her aside (`Talk`), elsewhere it is as
    /// always. Only End (the app, or the top edge) ends the call.
    pub session: bool,
}
pub fn mac_controls(voice: Option<&str>, mode: Option<&str>, standalone: bool) -> bool {
    match voice {
        Some("live" | "phone-live" | "app") => true,
        Some("ptt" | "text") => false,
        _ => !standalone || mode == Some("mac"),
    }
}
pub fn action(press: Press, c: KeyContext) -> KeyAction {
    use KeyAction::*;
    let session = c.session && c.voice_on;
    let action = match press {
        Press::Short if !c.awake => Wake,
        Press::Short if session => Mute,
        Press::Double if session => Sleep,
        Press::Short if !c.covered && (c.voice_on || c.mac && c.shortcut) => ToggleVoice,
        Press::Short => Sleep,
        Press::Long if c.waking => Nothing,
        Press::Long if !c.shortcut => if c.awake { Sleep } else { Wake },
        Press::Double => Sleep,
        Press::Long if c.covered => Nothing,
        Press::Long if session => Talk,
        Press::Long => Hold,
    };
    if action == Sleep && c.mac && c.voice_on && !session { EndAndSleep } else { action }
}

/// Whether a press waits to see if a second one follows (`Taps`): only where two presses mean something else than one.
pub fn waits_for_double(c: &KeyContext) -> bool {
    c.awake && (c.session && c.voice_on || !c.covered && c.mac && c.shortcut)
}

/// Three single presses in one four-second window, starting from idle.
/// One start/stop pair alone can be an intentional short conversation.
/// Count a retry even if voice failed to connect. A real double press teaches
/// us the owner already knows the gesture. Keep that knowledge for this boot.
#[derive(Default)]
pub struct LockTip {
    attempt: Option<Attempt>,
    until: u64,
    suppressed: bool,
}

enum Attempt {
    First(u64),
    Retried(u64),
}

impl LockTip {
    pub fn observe(&mut self, press: Press, shortcut: bool, voice_on: bool, now: u64) {
        self.suppressed |= press == Press::Double;
        if !shortcut || press != Press::Short {
            self.clear();
            return;
        }
        if self.suppressed {
            return;
        }
        let recent = |start| now.saturating_sub(start) <= 4_000_000_000;
        self.attempt = match self.attempt.take() {
            Some(Attempt::First(start)) if recent(start) => Some(Attempt::Retried(start)),
            Some(Attempt::Retried(start)) if recent(start) => {
                self.until = now + 4_000_000_000;
                self.suppressed = true;
                None
            }
            _ if !voice_on => Some(Attempt::First(now)),
            _ => None,
        };
    }

    pub fn visible(&self, now: u64) -> bool {
        now < self.until
    }

    pub fn clear(&mut self) {
        self.attempt = None;
        self.until = 0;
    }
}

/// os/interactions.js powerKey: `hold` 0.42 s.
pub const LONG_NS: u64 = 420_000_000;

/// Wait only when a tap could start voice. A second down inside the
/// window reserves the gesture until its release or hold threshold.
#[derive(Default)]
pub struct Taps { pending: Option<u64>, second: bool, woke: bool }
impl Taps {
    /// The press that woke the screen came up at `now`, during an app's live session: it was the first of the pair, so a
    /// second inside the window is a double press (the screen goes out again, the call goes on), and none is nothing more
    /// (the wake was all that press meant). Without this the second press of a pocket's double press muted the call.
    pub fn woke(&mut self, now: u64) {
        *self = Self { pending: Some(now), second: false, woke: true };
    }
    pub fn update(&mut self, raw: Option<Press>, down: bool, now: u64, enabled: bool) -> Option<Press> {
        if !enabled || matches!(raw,Some(Press::Long | Press::Double)) {
            *self = Self::default();
            return raw;
        }
        if let Some(start) = self.pending {
            if !self.second && now.saturating_sub(start) >= 280_000_000 {
                let tap = !self.woke;
                *self = Self { pending: raw.map(|_| now), ..Self::default() };
                return tap.then_some(Press::Short);
            }
            self.second |= down;
            if raw == Some(Press::Short) {
                *self = Self::default();
                return Some(Press::Double);
            }
        } else if raw == Some(Press::Short) {
            self.pending = Some(now);
        }
        None
    }
    pub fn waiting(&self) -> bool { self.pending.is_some() }
}

#[derive(Default)]
pub struct Key {
    seen: bool,
    count: u32,
    /// When the key went down, and whether that press has acted already.
    down: Option<(u64, bool)>,
    /// Held since before the first sample (the press that started the phone).
    stale: bool,
}

impl Key {
    /// `down` is the key's level and `count` the board's press counter (0 where
    /// it has none), which catches a press that came and went between samples.
    /// `now_ns` is when the sample was asked for, not when its answer was read:
    /// the time between is the loop's own, not the finger's.
    pub fn update(&mut self, down: bool, count: u32, now_ns: u64, screen_on: bool) -> Option<Press> {
        let first = !self.seen;
        let delta = if self.seen { count.wrapping_sub(self.count) } else { 0 };
        self.seen = true;
        self.count = count;
        if first || self.stale {
            self.stale = down;
            return None;
        }
        // A busy frame can hide the release between two taps. Boards with
        // a press counter still tell us when the second physical press began.
        if screen_on && (delta == 2 && self.down.is_none() || delta == 1 && matches!(self.down, Some((_,false)))) {
            self.down = down.then_some((u64::MAX, true));
            return Some(Press::Double);
        }
        match (down, self.down) {
            (true, None) => {
                self.down = Some((now_ns, !screen_on));
                (!screen_on).then_some(Press::Short)
            }
            (true, Some((since, _))) if since != u64::MAX && now_ns.saturating_sub(since) >= LONG_NS => {
                self.down = Some((u64::MAX, true));
                Some(Press::Long)
            }
            (true, Some(_)) => None,
            (false, Some((_, acted))) => {
                self.down = None;
                (!acted).then_some(Press::Short)
            }
            // (two of them between two samples: off and on again, as if there had been none)
            (false, None) => (delta % 2 == 1).then_some(Press::Short),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: u64 = 1_000_000;

    #[test]
    fn lock_tip_requires_two_retries_and_only_shows_once() {
        let mut tip = LockTip::default();
        tip.observe(Press::Short, true, false, 0);
        assert!(!tip.visible(500 * MS));
        tip.observe(Press::Short, true, true, 1200 * MS);
        assert!(!tip.visible(1200 * MS), "a short call is not enough");
        tip.observe(Press::Short, true, false, 4000 * MS);
        assert!(tip.visible(4000 * MS));
        tip.observe(Press::Short, true, true, 5000 * MS);
        assert!(tip.visible(5000 * MS), "ending voice keeps the tip readable");
        assert!(!tip.visible(8000 * MS));
        for at in [9000, 10000, 11000] {
            tip.observe(Press::Short, true, false, at * MS);
        }
        assert!(!tip.visible(11000 * MS));
    }

    #[test]
    fn lock_tip_window_starts_at_the_first_press() {
        let mut tip = LockTip::default();
        for at in [0, 2500, 4001] {
            tip.observe(Press::Short, true, false, at * MS);
        }
        assert!(!tip.visible(4001 * MS));
        tip.observe(Press::Short, true, false, 5000 * MS);
        assert!(!tip.visible(5000 * MS));
        tip.observe(Press::Short, true, false, 6000 * MS);
        assert!(tip.visible(6000 * MS), "count retries even if voice failed to connect");
    }

    #[test]
    fn lock_tip_skips_normal_calls_and_known_gestures() {
        for (press, enabled) in [(Press::Long, true), (Press::Short, false), (Press::Double, true)] {
            let mut tip = LockTip::default();
            tip.observe(Press::Short, true, true, 0);
            tip.observe(Press::Short, true, false, 1000 * MS);
            tip.observe(Press::Short, true, true, 2000 * MS);
            assert!(!tip.visible(2000 * MS));
            tip.observe(press, enabled, false, 2500 * MS);
            for at in [3000, 4000] {
                tip.observe(Press::Short, true, false, at * MS);
                assert!(!tip.visible(at * MS));
            }
            tip.observe(Press::Short, true, false, 5000 * MS);
            assert_eq!(tip.visible(5000 * MS), press != Press::Double);
            tip.clear();
            assert!(!tip.visible(5000 * MS));
        }
    }

    /// In a session with the screen off: the first press wakes, a second inside the window puts it out again and keeps
    /// the call, and a wake with no second press is only a wake. Never a mute.
    #[test]
    fn a_double_press_in_the_dark_during_a_session_sleeps_and_never_mutes() {
        let session = |awake| KeyContext { awake, covered: true, shortcut: true, mac: true, voice_on: true, waking: false, session: true };
        // power.rs `power_tick`, with only what the key, the taps and the screen do.
        let run = |samples: &[(u64, bool)]| {
            let (mut k, mut taps, mut awake, mut waking) = (Key::default(), Taps::default(), false, false);
            let mut acts = std::vec::Vec::new();
            for &(at, down) in samples {
                let press = k.update(down, 0, at * MS, awake);
                if press.is_some() || taps.waiting() {
                    let c = KeyContext { waking, ..session(awake) };
                    if let Some(p) = taps.update(press, down, at * MS, waits_for_double(&c)) {
                        let a = action(p, c);
                        match a {
                            KeyAction::Wake => { waking = true; awake = true; }
                            KeyAction::Sleep => awake = false,
                            _ => {}
                        }
                        acts.push(a);
                    }
                }
                if !down {
                    if waking { taps.woke(at * MS); }
                    waking = false;
                }
            }
            (acts, awake)
        };
        let idle: std::vec::Vec<(u64, bool)> = (0..40).map(|n| (1000 + n * 40, false)).collect();
        let mut double = std::vec![(0, false), (40, true), (80, true), (120, false), (160, false), (200, true), (240, false)];
        double.extend(&idle);
        assert_eq!(run(&double), (std::vec![KeyAction::Wake, KeyAction::Sleep], false));
        let mut single = std::vec![(0, false), (40, true), (80, true), (120, false)];
        single.extend(&idle);
        assert_eq!(run(&single), (std::vec![KeyAction::Wake], true), "a wake alone is only a wake");
        // A tap well after the wake is a tap: it mutes.
        let mut later = single.clone();
        later.extend([(3000, true), (3040, false)]);
        later.extend(idle.iter().map(|&(t, d)| (t + 3000, d)));
        assert_eq!(run(&later), (std::vec![KeyAction::Wake, KeyAction::Mute], true));
    }

    #[test]
    fn a_tap_is_a_tap_however_late_its_answers_are_read() {
        // asked at 0, 40 and 80 ms; the loop then stood still and read the last of them at 530
        let mut k = Key::default();
        assert_eq!(k.update(false, 0, 0, true), None);
        assert_eq!(k.update(true, 0, 40 * MS, true), None);
        assert_eq!(k.update(true, 0, 80 * MS, true), None);
        assert_eq!(k.update(false, 0, 540 * MS, true), Some(Press::Short));
    }

    #[test]
    fn a_press_acts_as_the_key_comes_up_while_on() {
        let mut k = Key::default();
        assert_eq!(k.update(false, 0, 0, true), None);
        assert_eq!(k.update(true, 0, 40 * MS, true), None);
        assert_eq!(k.update(true, 0, 80 * MS, true), None);
        assert_eq!(k.update(false, 0, 120 * MS, true), Some(Press::Short));
        assert_eq!(k.update(false, 0, 160 * MS, false), None);
        assert_eq!(k.update(false, 0, 900 * MS, false), None);
    }

    /// (the owner: no "Hold to power off" for them)
    #[test]
    fn two_quick_presses_are_two_presses() {
        let mut k = Key::default();
        k.update(false, 0, 0, true);
        assert_eq!(k.update(true, 0, 40 * MS, true), None);
        assert_eq!(k.update(false, 0, 120 * MS, true), Some(Press::Short), "off");
        assert_eq!(k.update(true, 0, 200 * MS, false), Some(Press::Short), "and on again, as the key goes down");
        assert_eq!(k.update(false, 0, 280 * MS, true), None);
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
        assert_eq!(k.update(false, 6, 80 * MS, true), Some(Press::Short));
        assert_eq!(k.update(false, 7, 600 * MS, false), Some(Press::Short));
        // Two presses between samples still count as a double tap.
        assert_eq!(k.update(false, 9, 1500 * MS, true), Some(Press::Double));
        assert_eq!(k.update(false, 12, 1540 * MS, true), Some(Press::Short));
    }

    #[test]
    fn counter_recovers_a_missed_release() {
        let mut k = Key::default();
        k.update(false, 0, 0, true);
        assert_eq!(k.update(true, 1, 40 * MS, true), None);
        assert_eq!(k.update(true, 2, 200 * MS, true), Some(Press::Double));
        assert_eq!(k.update(false, 2, 300 * MS, false), None);
    }

    #[test]
    fn key_held_since_start_is_ignored() {
        let mut k = Key::default();
        assert_eq!(k.update(true, 0, 0, true), None);
        assert_eq!(k.update(true, 0, 2000 * MS, true), None);
        assert_eq!(k.update(false, 0, 2100 * MS, true), None);
        assert_eq!(k.update(true, 0, 3000 * MS, true), None);
        assert_eq!(k.update(false, 0, 3100 * MS, true), Some(Press::Short));
    }
}

#[cfg(test)]
mod routing_tests {
    use super::*;
    fn mac() -> KeyContext { KeyContext {awake:true,covered:false,shortcut:true,mac:true,voice_on:false,waking:false,session:false} }
    fn session() -> KeyContext { KeyContext {voice_on:true,session:true,..mac()} }
    #[test] fn an_app_session_is_a_mac_route() {
        assert!(mac_controls(Some("app"),Some("text"),true));
        assert!(mac_controls(Some("app"),None,false));
    }
    #[test] fn in_an_app_session_a_tap_mutes_and_two_keep_the_call() {
        assert_eq!(action(Press::Short,session()),KeyAction::Mute);
        assert_eq!(action(Press::Double,session()),KeyAction::Sleep, "the screen goes out, the call goes on");
        assert_eq!(action(Press::Long,session()),KeyAction::Talk, "holding asks Violet aside, the Agent hears `talk`");
        // (in a pocket: the lock is up, the key may not call Violet)
        for c in [KeyContext {covered:true,..session()}, KeyContext {shortcut:false,..session()}, KeyContext {covered:true,shortcut:false,..session()}] {
            assert_eq!(action(Press::Short,c),KeyAction::Mute);
            assert_eq!(action(Press::Double,c),KeyAction::Sleep);
        }
        // With the screen out a press only wakes it; nothing ends the call.
        assert_eq!(action(Press::Short,KeyContext {awake:false,..session()}),KeyAction::Wake);
        assert_eq!(action(Press::Long,KeyContext {awake:false,shortcut:false,..session()}),KeyAction::Wake);
        for press in [Press::Short,Press::Double,Press::Long] {
            for c in [session(), KeyContext {covered:true,..session()}, KeyContext {awake:false,..session()}, KeyContext {waking:true,..session()}] {
                assert_ne!(action(press,c),KeyAction::EndAndSleep);
                assert_ne!(action(press,c),KeyAction::ToggleVoice);
            }
        }
        // Once the Agent has ended the call the key is Violet's again.
        assert_eq!(action(Press::Double,KeyContext {voice_on:false,..session()}),KeyAction::Sleep);
        assert_eq!(action(Press::Short,KeyContext {voice_on:false,..session()}),KeyAction::ToggleVoice);
        // Violet's own live call still ends with the screen.
        assert_eq!(action(Press::Double,KeyContext {voice_on:true,..mac()}),KeyAction::EndAndSleep);
    }
    #[test] fn a_session_waits_for_a_second_press_even_under_the_lock() {
        assert!(waits_for_double(&session()));
        assert!(waits_for_double(&KeyContext {covered:true,shortcut:false,mac:false,..session()}));
        assert!(!waits_for_double(&KeyContext {awake:false,..session()}));
        assert!(waits_for_double(&mac()));
        assert!(!waits_for_double(&KeyContext {covered:true,..mac()}));
        assert!(!waits_for_double(&KeyContext {shortcut:false,..mac()}));
    }
    #[test] fn the_selected_backend_decides_the_controls_in_standalone_builds() {
        assert!(mac_controls(Some("live"),Some("mac"),true));
        assert!(mac_controls(Some("phone-live"),Some("text"),true));
        assert!(!mac_controls(Some("ptt"),Some("text"),true));
        assert!(!mac_controls(Some("ptt"),Some("mac"),true));
        assert!(!mac_controls(Some("text"),Some("text"),true));
        assert!(mac_controls(None,Some("mac"),true));
        assert!(!mac_controls(None,None,true));
        assert!(mac_controls(None,None,false));
    }
    #[test] fn live_tap_toggles_hold_records_double_sleeps() {
        assert_eq!(action(Press::Short,mac()),KeyAction::ToggleVoice);
        assert_eq!(action(Press::Short,KeyContext {voice_on:true,..mac()}),KeyAction::ToggleVoice);
        assert_eq!(action(Press::Long,mac()),KeyAction::Hold);
        assert_eq!(action(Press::Double,mac()),KeyAction::Sleep);
        assert_eq!(action(Press::Double,KeyContext {voice_on:true,..mac()}),KeyAction::EndAndSleep);
    }
    #[test] fn wake_lock_and_disabled_shortcut_do_not_start_voice() {
        assert_eq!(action(Press::Short,KeyContext {awake:false,..mac()}),KeyAction::Wake);
        assert_eq!(action(Press::Long,KeyContext {waking:true,..mac()}),KeyAction::Nothing);
        assert_eq!(action(Press::Long,KeyContext {waking:true,shortcut:false,..mac()}),KeyAction::Nothing);
        assert_eq!(action(Press::Short,KeyContext {covered:true,..mac()}),KeyAction::Sleep);
        assert_eq!(action(Press::Short,KeyContext {shortcut:false,..mac()}),KeyAction::Sleep);
        assert_eq!(action(Press::Long,KeyContext {shortcut:false,..mac()}),KeyAction::Sleep);
    }
    #[test] fn phone_retains_hold_to_talk_and_short_screen_or_stop() {
        let phone=KeyContext {mac:false,..mac()};
        assert_eq!(action(Press::Long,phone),KeyAction::Hold);
        assert_eq!(action(Press::Short,phone),KeyAction::Sleep);
        assert_eq!(action(Press::Short,KeyContext {voice_on:true,..phone}),KeyAction::ToggleVoice);
    }
    #[test] fn releasing_a_mac_long_press_has_no_second_action() {
        let mut k=Key::default();k.update(false,0,0,true);
        assert_eq!(k.update(true,0,1,true),None);
        let press=k.update(true,0,LONG_NS+1,true).unwrap();
        assert_eq!(action(press,mac()),KeyAction::Hold);
        assert_eq!(k.update(false,0,LONG_NS+50_000_000,false),None);
    }

    #[test] fn taps_wait_only_for_live_and_never_leak_a_toggle() {
        use Press::*;
        const MS:u64=1_000_000;
        let mut t=Taps::default();
        assert_eq!(t.update(Some(Short),false,0,true),None);
        assert!(t.waiting());
        assert_eq!(t.update(None,false,280*MS,true),Some(Short));
        assert_eq!(t.update(Some(Short),false,400*MS,true),None);
        assert_eq!(t.update(None,true,600*MS,true),None);
        assert_eq!(t.update(Some(Short),false,730*MS,true),Some(Double));
        assert_eq!(t.update(None,false,1100*MS,true),None);
        assert_eq!(t.update(Some(Short),false,1200*MS,true),None);
        assert_eq!(t.update(None,true,1300*MS,true),None);
        assert_eq!(t.update(Some(Long),true,1750*MS,true),Some(Long));
        assert_eq!(t.update(None,false,1800*MS,true),None);
        assert_eq!(t.update(Some(Short),false,1900*MS,true),None);
        assert_eq!(t.update(None,false,1950*MS,false),None);
        assert_eq!(t.update(None,false,2300*MS,true),None);
        assert_eq!(t.update(Some(Short),true,2400*MS,false),Some(Short));
    }
}
