//! The small state machines behind G5 (the prompt cannot be faked), G6
//! (sensors follow consent and focus) and G7 (locked means locked) of
//! docs/open-runtime-provable.md. The shipped files, by `#[path]`, not
//! copies:
//!
//! - `mic_policy`: runtime/open/mic_policy.rs, the microphone's rules across
//!   focus loss, screen off and system UI.
//! - `sysui`: runtime/open/sysui.rs (`Consent`, `SystemAsk`, `Notes`,
//!   `usb_install`), and through it `sysui::trusted`, which is
//!   system/compositor/trusted.rs: Display's `Taps`, `Pass` (the lock and
//!   the passcode) and `Ui` (which overlay is up, and a prompt's answer).
//! - `lock`: runtime/open/lock.rs, what a power key press means.
//!
//! The walks over `Consent`, `SystemAsk`, `Pass` and `Ui` are plain tests in
//! tests/formal/tests/open_states.rs: they hold strings, a `Vec` and
//! SHA-256, which Kani does not finish in minutes. The harnesses below are
//! the single step properties over plain numbers.
//!
//! Not here, because they do not build without `Runtime` (step 9 of the
//! design is not done): snapshot.rs (`ScreenAccess`), trusted_ui.rs (who is
//! in front, `ui_switch`, `ui_events`), device.rs `mic`, bluetooth.rs
//! `PairPrompt`. The report of this file's author names the lines.

#[path = "../../../runtime/open/mic_policy.rs"]
pub mod mic_policy;

#[path = "../../../runtime/open/sysui.rs"]
pub mod sysui;

#[path = "../../../runtime/open/lock.rs"]
pub mod lock;

#[cfg(kani)]
mod proofs {
    use super::lock::{action, KeyAction, KeyContext, Press};
    use super::mic_policy::*;
    use super::sysui::trusted::{app_rows, backoff_secs, Mode, Taps, ARM_NS, BAND_H, FREE_ATTEMPTS, QUIET_NS};

    // Bound: none. Every reader count, every state word of Display (its low
    // two bits are the overlay, as trusted_ui.rs reads them through
    // `Mode::from`), both answers to "is there a background listener".
    // Covers: capture is started or resumed only with a reader, and only
    // with no overlay up or on the lock screen with a background listener.
    // Never under a prompt or the passcode pad. The numbers of mic_policy.rs
    // are the numbers of Display's `Mode`.
    // Does not cover: that device.rs asks this before every MIC_LISTEN (its
    // `mic::open` asks `trusted_ui::covers()` and not this function).
    #[kani::proof]
    fn kani_states_mic_resume_needs_reader_and_app_or_lock_listener() {
        let readers: u32 = kani::any();
        let word: u32 = kani::any();
        let listener: bool = kani::any();
        let mode = Mode::from(word);
        assert!(MODE_APP == Mode::App as u32 && MODE_LOCK == Mode::Lock as u32);
        assert!(MODE_ENTRY == Mode::Entry as u32 && MODE_PROMPT == Mode::Prompt as u32);
        let resume = may_resume_mic(readers, mode as u32, listener);
        if resume {
            assert!(readers > 0);
            assert!(mode == Mode::App || (mode == Mode::Lock && listener));
        }
        if mode == Mode::Prompt || mode == Mode::Entry || readers == 0 {
            assert!(!resume);
        }
        // Going under an overlay keeps capture only for the lock screen.
        let keep = keep_mic_on_ui_switch(mode as u32, listener);
        assert!(keep == (mode == Mode::Lock && listener));
        // What resumes under an overlay is what was kept going into it.
        if mode != Mode::App {
            assert!(resume == (readers > 0 && keep));
        }
    }

    // Bound: none (four booleans, every mode number).
    // Covers: the background microphone takes both `system` and `mic`; the
    // word that keeps capture across screen off is set only for such a
    // listener; a descriptor is cut off as soon as it is revoked or the app
    // no longer holds `mic`; any mode number that is not one of Display's
    // four never keeps the microphone.
    #[kani::proof]
    fn kani_states_mic_background_needs_system_and_mic() {
        let system: bool = kani::any();
        let mic: bool = kani::any();
        let background = allow_background_mic(system, mic);
        assert!(background == (system && mic));
        let arg = mic_listen_arg(background);
        assert!((arg & MIC_KEEP_ASLEEP != 0) == (system && mic));
        assert!(arg & !MIC_KEEP_ASLEEP == 0);
        let revoked: bool = kani::any();
        let holds: bool = kani::any();
        if revoked || !holds {
            assert!(mic_fd_revoked(revoked, holds));
        } else {
            assert!(!mic_fd_revoked(revoked, holds));
        }
        let mode: u32 = kani::any();
        if mode > 3 {
            assert!(!keep_mic_on_ui_switch(mode, true));
            assert!(!may_resume_mic(kani::any(), mode, kani::any()));
        }
    }

    // Bound: six touch samples after the overlay appears, each with any
    // target byte or none, finger down or up, at any time that does not go
    // backwards. Both kinds of `Taps` (a prompt's and the keypad's).
    // Covers: a button fires only when the finger lifts on it, having come
    // down on it and stayed on it, and that press began after the wait: for
    // a prompt QUIET_NS after the overlay appeared and after the last time a
    // finger came down or lifted, for the keypad ARM_NS after it appeared. A
    // finger that was down when the overlay appeared fires nothing until it
    // has lifted.
    // Does not cover: more than six samples (the plain walk over `Ui` goes
    // further with fixed times), and a clock that goes backwards: `touch`
    // subtracts with `wrapping_sub`, so an earlier `now` would arm at once.
    #[kani::proof]
    #[kani::unwind(8)]
    fn kani_states_taps_fire_needs_quiet_press_on_same_button() {
        let t0: u64 = kani::any();
        let held0: bool = kani::any();
        let quiet: bool = kani::any();
        let mut taps = if quiet { Taps::prompt(t0, held0) } else { Taps::new(t0, held0) };
        let wait = if quiet { QUIET_NS } else { ARM_NS };
        // History, as a person would tell it. `since`: when the wait last
        // began. `press`: the button the finger came down on after the
        // wait, while it has not left it.
        let mut since = t0;
        let mut press: Option<u8> = None;
        let mut now = t0;
        let mut i = 0;
        while i < 6 {
            let target: Option<u8> = kani::any();
            let down: bool = kani::any();
            let next: u64 = kani::any();
            kani::assume(next >= now);
            now = next;
            let was_held = taps.held;
            let fired = taps.touch(target, down, now);
            match (down, was_held) {
                (true, false) => {
                    assert!(fired.is_none());
                    press = if now - since >= wait { target } else { None };
                    if quiet {
                        since = now;
                    }
                }
                (true, true) => {
                    assert!(fired.is_none());
                    if target != press {
                        press = None;
                    }
                }
                (false, true) => {
                    if let Some(b) = fired {
                        kani::cover!(quiet, "a prompt's button fires");
                        kani::cover!(!quiet, "a key of the pad fires");
                        assert!(target == Some(b));
                        assert!(press == Some(b));
                    }
                    press = None;
                    if quiet {
                        since = now;
                    }
                }
                (false, false) => assert!(fired.is_none()),
            }
            assert!(taps.held == down);
            i += 1;
        }
    }

    // Bound: none (three presses, six booleans).
    // Covers: while system UI covers the screen (a prompt, the passcode pad,
    // the lock screen) the power key never starts or stops voice and never
    // starts a hold. A screen that is off only wakes on a short press. The
    // press that woke the screen does nothing more when it turns long.
    // Does not cover: `Key` and `Taps` of lock.rs (how samples become a
    // press); they hold no lock state.
    #[kani::proof]
    fn kani_states_power_key_covered_never_voice_or_hold() {
        let press = match kani::any::<u8>() % 3 {
            0 => Press::Short,
            1 => Press::Double,
            _ => Press::Long,
        };
        let c = KeyContext { awake: kani::any(), covered: kani::any(), shortcut: kani::any(), mac: kani::any(), voice_on: kani::any(), waking: kani::any(), session: kani::any() };
        let a = action(press, c);
        if c.covered {
            assert!(a != KeyAction::ToggleVoice && a != KeyAction::Hold);
        }
        if press == Press::Short && !c.awake {
            assert!(a == KeyAction::Wake);
        }
        if press == Press::Long && c.waking {
            assert!(a == KeyAction::Nothing);
        }
        if a == KeyAction::EndAndSleep {
            assert!(c.mac && c.voice_on);
        }
        // An app's live session: no press ends it (docs/app-sessions.md).
        if c.session && c.voice_on {
            assert!(a != KeyAction::EndAndSleep && a != KeyAction::ToggleVoice);
        }
        if a == KeyAction::Mute {
            assert!(c.session && c.voice_on && c.awake);
        }
    }

    // Bound: none (every count of failures, every pair of counts).
    // Covers: no delay for the first FREE_ATTEMPTS failures, at least 30 s
    // from then on, never more than an hour, never shorter after more
    // failures, and no overflow in the shift.
    #[kani::proof]
    fn kani_states_backoff_bounded_and_monotone() {
        let a: u32 = kani::any();
        let b: u32 = kani::any();
        let wa = backoff_secs(a);
        assert!((wa == 0) == (a < FREE_ATTEMPTS));
        assert!(wa <= 3600);
        if a >= FREE_ATTEMPTS {
            assert!(wa >= 30);
        }
        if a <= b {
            assert!(wa <= backoff_secs(b));
        }
    }

    // Bound: none (every pair of rows, covered or not). The host build has
    // no `band_over_app`, so the band's rows are kept from the app here.
    // Covers: the rows of an app's present that the runtime lets through
    // (trusted.rs `app_rows`, the runtime's side of what scene.rs enforces
    // in Display): none while an overlay is up, never a row of the band,
    // never an empty or reversed range, never past what the app gave.
    #[kani::proof]
    fn kani_states_app_rows_none_while_covered_never_the_band() {
        let y0: u32 = kani::any();
        let y1: u32 = kani::any();
        let covered: bool = kani::any();
        match app_rows(y0, y1, covered) {
            None => assert!(covered || y0.max(BAND_H) >= y1),
            Some((a, b)) => {
                assert!(!covered);
                assert!(a >= BAND_H && a >= y0 && a < b && b == y1);
            }
        }
    }
}
