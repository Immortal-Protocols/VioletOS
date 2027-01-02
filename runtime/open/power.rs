//! The power key and power off.
//!
//! With live voice, double-tap to sleep. A press while asleep only wakes.
//! While the Agent carries an app's live session (`agent.voice` = `app`) a tap
//! mutes or unmutes it, a double tap puts the screen out and keeps the call,
//! and neither the lock nor the screen going out ends it (lock.rs `action`).
//! Turning the screen off locks the phone if a passcode is set: the trusted
//! UI (trusted_ui.rs) then owns the screen and every touch until the right
//! passcode is typed on its own keypad. Hold to record a voice message.
//! Powering off is in Settings. The key's rules are in lock.rs.
//!
//! In /dev/violet/sys:
//!   power off               Home, Settings and the phone's top edge: save /data and power down
//!   power reboot            the same three: save /data and warm reboot
use alloc::string::String;

use super::abi::*;
use super::lock;
use super::{data, request, sys, trusted_ui, Runtime, HOME_APP};
use crate::log;
use crate::protocol::*;

const KEY_POLL_NS: u64 = 40_000_000;
/// How soon the loop looks for Power's answer with the screen off (awake,
/// its next pass is at most 16 ms away).
const KEY_ANSWER_NS: u64 = 8_000_000;

#[derive(Default)]
pub struct Power {
    key: lock::Key,
    taps: lock::Taps,
    pub(super) lock_tip: lock::LockTip,
    polled_ns: u64,
    /// Power does not answer for the key (no Power service): ask rarely.
    quiet: bool,
    phone_hold: Option<(String, bool)>,
    phone_blocked: bool,
    waking_press: bool,
    /// The screen is off.
    pub asleep: bool,
}

impl Runtime {
    /// Read the power key and act on it. Called on every pass of the loop.
    /// The question goes out on Power's lane and its answer is picked up on
    /// a later pass (`super::key_answer`), so the loop serves apps while
    /// Power, behind the other services on its core, gets to it.
    #[inline(never)]
    pub fn power_tick(&mut self, now: u64) {
        let blocked = trusted_ui::locked() || self.power.asleep;
        if blocked || trusted_ui::covers() {
            self.power.lock_tip.clear();
        }
        // (the phone's own voice ends with the lock; the Mac's live call and an app's session go on)
        if blocked && !self.power.phone_blocked && matches!(self.voice_route(),Some("ptt"|"phone-live")) {
            self.ephemeral_settings.insert(String::from("agent.cmd"), alloc::format!("lock{now}:end"));
            self.finish_hold(true);
        }
        self.power.phone_blocked=blocked;
        if let Some(key) = super::key_answer() {
            self.power.quiet = key.op != OK;
            if key.op != OK {
                return;
            }
            #[allow(unused_mut)]
            let mut down = key.value & 1 != 0;
            // A test image's cable may hold the key (usb_access.h FG_USB_KEY).
            #[cfg(cable_key)]
            {
                down |= unsafe { (0x0950_0000 as *const u32).add(57).read_volatile() } == 1;
            }
            // The answer is of when it was asked for. Read after a pass that took long, by the time
            // now a tap would count as held for all of that pass (a stall of 450 ms opened the agent).
            let asked = self.power.polled_ns;
            let press = self.power.key.update(down, key.arg, asked, !self.power.asleep);
            if let Some((_, mac)) = self.power.phone_hold {
                let cancel = blocked || trusted_ui::covers() || self.hold_route() != Some(mac);
                if !down || cancel { self.finish_hold(cancel); }
            }
            if press.is_some() || self.power.taps.waiting() {
                let context=lock::KeyContext {
                    awake: !self.power.asleep,
                    covered: trusted_ui::covers() || trusted_ui::locked(),
                    shortcut: !self.setting("fp.agentHold").is_some_and(|v|v.trim() == "off"),
                    mac: lock::mac_controls(self.voice_route(), self.ephemeral_settings.get("agent.mode").map(String::as_str), option_env!("VIOLET_CHATGPT_TRIAL") == Some("1")),
                    voice_on: self.agent_on(),
                    waking: self.power.waking_press,
                    session: self.voice_route() == Some("app"),
                };
                let enabled = lock::waits_for_double(&context);
                if let Some(press) = self.power.taps.update(press, down, asked, enabled) {
                    self.power.lock_tip.observe(press, enabled, context.voice_on, now);
                    match lock::action(press, context) {
                        lock::KeyAction::Wake => { self.power.waking_press=true; self.screen_on(); }
                        lock::KeyAction::Sleep => self.screen_off(),
                        lock::KeyAction::EndAndSleep => {
                            self.toggle_agent_voice_call(now);
                            self.screen_off();
                        },
                        lock::KeyAction::ToggleVoice => {
                            if self.agent_behind() {
                                self.shell.places.side.calls();
                                let verb=self.toggle_agent_voice_call(now);
                                log!("power key pressed: the agent goes ({verb})");
                            }
                        }
                        // (an app's live session: the microphone, as the app's own button and the top edge's)
                        lock::KeyAction::Mute => {
                            let verb = self.toggle_agent_mute(now);
                            log!("power key pressed: the session's microphone ({verb})");
                        }
                        lock::KeyAction::Hold => self.power_hold(now),
                        // (an app's live session: Violet aside, the session on hold; the Agent decides what `talk` means then)
                        lock::KeyAction::Talk => {
                            let verb = self.session_talk(now);
                            log!("power key held: Violet aside in the session ({verb})");
                        }
                        lock::KeyAction::Nothing => (),
                    }
                }
            }
            if !down {
                // (in a session, the press that woke the screen is the first of a double press that puts it out again)
                if self.power.waking_press && self.voice_route() == Some("app") && self.agent_on() {
                    self.power.taps.woke(asked);
                }
                self.power.waking_press=false;
            }
            return;
        }
        if super::key_pending() || now.wrapping_sub(self.power.polled_ns) < if self.power.quiet { 2_000_000_000 } else { KEY_POLL_NS } {
            return;
        }
        self.power.polled_ns = now;
        if super::key_ask().is_err() {
            self.power.quiet = true;
        }
    }

    /// The screen is off and nothing that runs has anything going that a
    /// person hears or waits for: no sound, microphone, camera or Bluetooth
    /// open, no upload, no wake lock. Home, the agent and the top edge run on
    /// with the screen off, each on short timeouts of its own, and the agent
    /// always waits on a socket, which nothing signals: together they kept
    /// this loop at 900 wake-ups a second all night.
    pub(super) fn dozes(&self, now: u64) -> bool {
        use super::device::Kind::*;
        self.power.asleep
            && !self.apps.iter().enumerate().any(|(i, app)| {
                let Some(app) = app.as_ref().filter(|a| a.life.state != super::lifecycle::State::Frozen) else { return false };
                super::powerctl::holds(app.pid, now)
                    || app.fds.iter().flatten().any(|f| matches!(f.borrow().kind, Audio { .. } | Mic { revoked: false, .. } | Camera { .. } | Hci { .. } | Bluetooth { .. } | UsbSerial { .. }))
                    || self.tx_stats.iter().flatten().any(|t| t.index == i && t.pid == app.pid && t.pending > 0)
            })
    }

    /// When the loop must run next for the key (`next_wake`, while the
    /// screen is off and its other polls are slow): soon for Power's answer
    /// to the question that is out, else when the next one is due. Power
    /// latches no press on the handsets, so a tap shorter than the time
    /// between two readings is lost; and Audio reads the volume keys from
    /// the same reading (targets/moto-g-play-2024/power.rs `key`).
    pub(super) fn key_wake(&self, now: u64) -> u64 {
        if super::key_pending() {
            now + KEY_ANSWER_NS
        } else {
            self.power.polled_ns + if self.power.quiet { 2_000_000_000 } else { KEY_POLL_NS }
        }
    }

    /// Poll the isolated Fingerprint service's shared state page for Level 1
    /// capacitive Finger-ID button transitions and deliver KEY_FINGER events
    /// to the foreground app when unlocked and uncovered.
    pub fn fp_tick(&mut self) {
        super::device::fp::sync_lock_sensor(
            self.fp,
            trusted_ui::locked(),
            trusted_ui::covers(),
            self.power.asleep,
            trusted_ui::fp_armed(),
        );
        if !super::device::fp::present(self.fp) {
            return;
        }
        let seq = super::device::fp::touch_seq();
        if seq == self.fp_touch_seen {
            return;
        }
        let delta = seq.wrapping_sub(self.fp_touch_seen);
        self.fp_touch_seen = seq;
        if !self.focused || trusted_ui::covers() {
            return;
        }
        let Some(fg) = self.foreground else { return };
        let ts = sys::now_ns() / 1000;
        if super::device::fp::touch_down() {
            self.event(fg, InputEvent { timestamp_us: ts, kind: EVENT_KEY_DOWN, code: KEY_FINGER, x: 0, y: 0, value: 1 });
        } else {
            if delta >= 2 {
                self.event(fg, InputEvent { timestamp_us: ts, kind: EVENT_KEY_DOWN, code: KEY_FINGER, x: 0, y: 0, value: 1 });
            }
            let (gesture, hold_ms) = super::device::fp::gesture();
            self.event(fg, InputEvent { timestamp_us: ts, kind: EVENT_KEY_UP, code: KEY_FINGER, x: gesture as i32, y: 0, value: hold_ms as i32 });
        }
    }

    pub(super) fn screen_off(&mut self) {
        if matches!(self.voice_route(),Some("ptt"|"phone-live")) {
            self.ephemeral_settings.insert(String::from("agent.cmd"), alloc::format!("sleep{}:end", sys::now_ns()));
        }
        // With a passcode set, the trusted UI's lock screen is what comes back.
        trusted_ui::screen_off();
        super::device::fp::sync_lock_sensor(self.fp, trusted_ui::locked(), true, true, false);
        if self.focused {
            if let Some(i) = self.foreground {
                self.lifecycle(i, LIFECYCLE_FOCUS_LOST);
            }
        }
        // The app in front left the screen now (lifecycle.rs `in_front`): its
        // grace period starts here, not when it came to the front.
        if let Some(app) = self.foreground.and_then(|i| self.apps[i].as_mut()) {
            app.used_ns = sys::now_ns();
        }
        // Off the screen before Runtime says so, so nothing is drawn after the blank.
        self.focused = false;
        super::device::fill(0, 0, super::device::WIDTH, super::device::HEIGHT, 0xff00_0000);
        self.power.asleep = true;
        log!("screen off{}", if trusted_ui::locked() { ", locked" } else { "" });
        request(EXECUTE, POWER, 1);
    }

    /// The next poll of Runtime finds this process in front again and shows
    /// the app in front, or the lock screen over it.
    pub(super) fn screen_on(&mut self) {
        self.power.asleep = false;
        // The app in front thaws on this pass; its other processes on the
        // next, not at the lifecycle's next second.
        self.life.last_ns = 0;
        trusted_ui::screen_on();
        // (its hours may have come or gone meanwhile: the first thing seen is as warm as it should be)
        self.night.again();
        self.night.look_now();
        super::device::fp::sync_lock_sensor(
            self.fp,
            trusted_ui::locked(),
            trusted_ui::covers(),
            false,
            trusted_ui::fp_armed(),
        );
        log!("screen on");
        request(EXECUTE, POWER, 0);
    }

    fn voice_route(&self) -> Option<&str> {
        self.ephemeral_settings.get("agent.voice").map(String::as_str)
    }

    fn hold_route(&self) -> Option<bool> {
        match self.voice_route() {
            Some("live") => Some(true),
            Some("ptt" | "phone-live") => Some(false),
            _ => None,
        }
    }

    fn finish_hold(&mut self, cancel: bool) {
        let Some((token, _)) = self.power.phone_hold.take() else { return };
        if let Some(value) = self.ephemeral_settings.get_mut("agent.hold") {
            if value.split_once(':').is_some_and(|(owner,_)| owner == token) {
                value.truncate(token.len());
                value.push_str(if cancel { ":cancel" } else { ":send" });
            }
        }
    }

    /// Hold to record on the current route. Release sends only to that route.
    fn power_hold(&mut self, now: u64) {
        if self.power.asleep {
            self.screen_on();
        }
        if trusted_ui::locked() {
            return;
        }
        if let Some(mac) = self.hold_route() {
            if trusted_ui::covers() || !self.agent_behind() { return; }
            let token = alloc::format!("power-{now}");
            self.ephemeral_settings.insert(String::from("agent.hold"), alloc::format!("{token}:down"));
            self.power.phone_hold = Some((token, mac));
            return;
        }
        let paired = self.agent_paired();
        // On the phone (the band over the app) the agent comes whether or not a Mac is paired:
        // its edge and the power key's droplet are the system's, to be seen and tried without
        // one (the owner, 3 December: the pairing screen there meant the agent could not be
        // tested). It cannot answer until a Mac is paired; the pairing page is in Settings.
        if !paired && cfg!(band_over_app) {
            log!("power key held: agent unpaired, its edge comes all the same");
        }
        // A text-only session has no voice overlay. Open its keyboard directly.
        let typing = option_env!("VIOLET_CHATGPT_TRIAL") == Some("1")
            && self.ephemeral_settings.get("agent.mode").map(String::as_str) != Some("mac");
        if typing || (!paired && !cfg!(band_over_app)) {
            log!("power key held: opening agent");
            if let Some(n) = (0..super::MAX_APPS)
                .find(|&n| self.apps[n].as_ref().is_some_and(|a| a.path == super::appstore::INSTALLER))
            {
                if self.foreground != Some(n) {
                    self.set_foreground(Some(n));
                    self.from_the_side(n);
                    if self.focused {
                        self.refresh(n);
                        self.lifecycle(n, LIFECYCLE_FOCUS_GAINED);
                    }
                }
            } else if let Ok(n) = self.launch(super::appstore::INSTALLER, &[], None) {
                self.set_foreground(Some(n));
                self.from_the_side(n);
                if self.focused {
                    let bg = self.launch_ground();
                    super::device::fill(0, 0, super::device::WIDTH, super::device::HEIGHT, bg);
                }
            }
            return;
        }
        if !self.agent_behind() {
            return;
        }
        // (somebody who has "At your thumb" or "From below" from the OS Store: she comes to the thumb, and what is chosen there opens her page. The top edge draws that, over whatever is in front:
        // apps/open/topedge/src/thumb.rs. While she talks already the key does what it always does.)
        if self.shell.top.shown() && !self.agent_on() && self.setting("fp.violet").is_some_and(|v| matches!(v.trim(), "thumb" | "below")) {
            return self.top_news(String::from("thumb"));
        }
        self.shell.places.side.calls();
        self.summon_agent_voice_call(now);
    }

    /// "power off" and "power reboot" in /dev/violet/sys (Home, Settings and the phone's
    /// top edge: sysui.rs `may` asks the same before, from `Caller::power`, and this stays as a second look).
    pub fn power_command(&mut self, i: usize, words: &mut core::str::SplitWhitespace, _: &super::sysui::Permit) -> String {
        let path = self.apps[i].as_ref().map_or("", |a| a.path.as_str());
        if path != HOME_APP && path != super::wifi::SETTINGS_APP && !self.is_top(i) {
            return String::from("error not allowed\n");
        }
        match (words.next(), words.next()) {
            (Some(verb @ ("off" | "reboot")), None) => {
                let code = if verb.as_bytes()[0] == b'r' { 3 } else { 2 };
                if code == 3 {
                    log!("rebooting");
                } else {
                    log!("powering off");
                }
                if !data::sync(&mut self.fs) && data::kept() {
                    log!("/data: unsaved before power");
                }
                self.focused = false;
                super::device::fill(0, 0, super::device::WIDTH, super::device::HEIGHT, 0xff00_0000);
                let r = request(EXECUTE, POWER, code);
                if r.op == OK {
                    String::from("ok\n")
                } else {
                    log!("Power refused ({})", r.op);
                    String::from("error power failed\n")
                }
            }
            _ => String::from("error usage: power off|reboot\n"),
        }
    }
}
