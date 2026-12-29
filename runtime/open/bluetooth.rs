//! The Open Runtime's side of the Bluetooth host (services/bluetooth): it
//! keeps the host fed and joins it to the rest of the runtime. Pure, behind
//! the `Edge` trait, so tests/integration builds it unchanged:
//!
//! - The host is one client of the HCI multiplexer (hcimux.rs), held while
//!   anything needs Bluetooth: an open /dev/violet/bluetooth, or a bonded
//!   keyboard or mouse to wait for.
//! - Its bond store is /data/.bluetooth (a runtime dot file: no app can
//!   open, list or rename it; Storage keeps /data encrypted). Nothing
//!   starts until /data is open, so a store is never written over unread.
//! - Pairing asks the user on Display's trusted UI (`PairPrompt`): never
//!   while the phone is locked, asleep or the passcode pad is up (refused at
//!   once), not over another prompt (it waits), only over the app on
//!   screen, and the answer comes back from Display alone.
//! - A HID keyboard's or mouse's input goes to the app in front, as events
//!   on /dev/violet/events (`input_events`), and never while system UI
//!   covers the screen: a Bluetooth keyboard cannot type on the lock
//!   screen or the passcode pad (device.rs and mod.rs drop it there).
#[path = "../../services/bluetooth/mod.rs"]
pub mod bt;

use super::abi::*;
use alloc::string::String;
use alloc::vec::Vec;
use bt::host::{Host, State};
use bt::smp::Method;

pub const BONDS_FILE: &str = "/data/.bluetooth";

/// What the host needs of the phone.
pub trait Edge {
    /// The controller is on (hci.rs `up`).
    fn up(&self) -> bool;
    /// Asks for the controller, or lets it go, before a place is open: a
    /// board may power it only while it is asked for (moto-g-play-2024/bt.rs).
    fn power(&mut self, _on: bool) {}
    /// A multiplexer client for the host (a system one: hci.rs `open`).
    fn open(&mut self) -> Option<u8>;
    fn close(&mut self, c: u8);
    /// One H4 packet to the multiplexer.
    fn send(&mut self, c: u8, p: &[u8]) -> Sent;
    fn take(&mut self, c: u8) -> Option<Vec<u8>>;
    fn random(&mut self, out: &mut [u8]) -> bool;
    /// The bond store, once /data is open (Some(empty) when there is none yet).
    fn load(&mut self) -> Option<Vec<u8>>;
    fn store(&mut self, bytes: &[u8]);
    fn log(&mut self, line: &str);
}

/// What became of a packet handed to the multiplexer.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sent {
    Taken,
    /// No room now: hand it again later.
    Full,
    /// Refused (ACL for a link that is already gone): dropped.
    Refused,
}

pub struct Service {
    pub host: Host,
    place: Option<u8>,
    loaded: bool,
    pub prompt: PairPrompt,
}

impl Service {
    pub fn new() -> Service {
        Service { host: Host::new(), place: None, loaded: false, prompt: PairPrompt::default() }
    }
    /// The bond store is read: clients may open.
    pub fn loaded(&self) -> bool {
        self.loaded
    }
    /// One pass of the runtime's loop.
    pub fn poll(&mut self, e: &mut dyn Edge, now_ms: u64) {
        if !self.loaded {
            let Some(b) = e.load() else { return };
            self.host.load(&b);
            self.loaded = true;
        }
        while self.host.wants_random() {
            let mut b = [0u8; 64];
            if !e.random(&mut b) {
                break;
            }
            self.host.feed(&b);
        }
        if self.place.is_none() {
            e.power(self.host.needed());
        }
        let up = e.up();
        if self.place.is_none() && self.host.needed() && up {
            self.place = e.open();
        }
        if let Some(c) = self.place {
            if !up && self.host.state != State::Down {
                self.host.down();
            }
            if up && self.host.state == State::Down {
                self.host.up(now_ms);
            }
            self.host.tick(now_ms);
            // A few rounds, while anything moves: an answer the controller
            // has already given lets the next command go in the same pass.
            for _ in 0..8 {
                let mut moved = false;
                while let Some(p) = e.take(c) {
                    self.host.receive(&p, now_ms);
                    moved = true;
                }
                while let Some(p) = self.host.out.front() {
                    if e.send(c, p) == Sent::Full {
                        break;
                    }
                    self.host.out.pop_front();
                    moved = true;
                }
                if !moved {
                    break;
                }
            }
            if !self.host.needed() {
                // Nothing needs Bluetooth: the multiplexer's place goes (and
                // with the last client, the controller's state).
                e.close(c);
                self.place = None;
                self.host.down();
            }
        }
        if self.host.dirty {
            let b = self.host.save();
            e.store(&b);
        }
        for l in core::mem::take(&mut self.host.log) {
            e.log(&l);
        }
    }
}

/// The pairing prompt: which one Display should show, for whom.
#[derive(Default)]
pub struct PairPrompt {
    /// Shown: (link, pid it was shown over, the digits it showed).
    shown: Option<(u16, u32, Option<u32>)>,
    /// Answered (a passkey's OK): not shown again for this link and digits.
    answered: Option<(u16, Option<u32>)>,
}

/// What Display should be asked now.
#[derive(Debug, PartialEq)]
pub enum PromptAct {
    Nothing,
    /// SCREEN_PROMPT with CAP_PAIR over app `pid`; `text` is the message text.
    Show { pid: u32, text: [u8; 40] },
    /// SCREEN_PROMPT 0 for `pid`.
    Withdraw { pid: u32 },
}

/// PAIR_* in data[30] of the prompt (system/compositor/trusted.rs).
pub const PAIR_NUMERIC: u8 = 1;
pub const PAIR_JUST_WORKS: u8 = 2;
pub const PAIR_PASSKEY: u8 = 3;

/// The prompt's text: the device's name (data[0..24]), the six digits
/// (data[24..30]) and which kind of prompt (data[30]).
pub fn prompt_text(name: &str, method: Method, digits: Option<u32>) -> [u8; 40] {
    let mut t = [0u8; 40];
    for (d, b) in t.iter_mut().zip(name.bytes().take(24)) {
        *d = b;
    }
    if let Some(mut n) = digits {
        for k in (24..30).rev() {
            t[k] = b'0' + (n % 10) as u8;
            n /= 10;
        }
    }
    t[30] = match method {
        Method::Numeric => PAIR_NUMERIC,
        Method::JustWorks => PAIR_JUST_WORKS,
        Method::Passkey => PAIR_PASSKEY,
    };
    t
}

/// What trusted_ui.rs `bt_prompt` tells `PairPrompt::step`, from Display's
/// state word (protocol.rs ST_*) and the runtime's own state: `blocked`
/// (the pairing is refused at once) while the phone is locked, the passcode
/// pad is up or the screen is off; `busy` (the pairing waits, at most until
/// SMP's 30 s timeout) while a consent prompt is up or asked for.
pub fn prompt_gate(word: u32, asleep: bool, consent_up: bool, consent_asked: bool) -> (bool, bool) {
    use crate::protocol::{ST_ENTRY, ST_LOCKED};
    (word & (ST_LOCKED | ST_ENTRY) != 0 || asleep, consent_up || consent_asked)
}

impl PairPrompt {
    /// `front`: the pid on screen (0 none); `blocked`, `busy`: `prompt_gate`.
    pub fn step(&mut self, host: &mut Host, front: u32, blocked: bool, busy: bool) -> PromptAct {
        let want = host.ask.as_ref().map(|a| (a.link, a.digits));
        if let Some((link, pid, digits)) = self.shown {
            if want != Some((link, digits)) || front != pid || blocked {
                self.shown = None;
                if want == Some((link, digits)) {
                    // The app went or the phone locked: no pairing without the user.
                    host.answer(link, false);
                }
                return PromptAct::Withdraw { pid };
            }
            return PromptAct::Nothing;
        }
        let Some(a) = host.ask.clone() else {
            self.answered = None;
            return PromptAct::Nothing;
        };
        if self.answered == Some((a.link, a.digits)) {
            return PromptAct::Nothing;
        }
        if blocked || front == 0 {
            host.answer(a.link, false);
            return PromptAct::Nothing;
        }
        if busy {
            return PromptAct::Nothing;
        }
        self.shown = Some((a.link, front, a.digits));
        PromptAct::Show { pid: front, text: prompt_text(&a.name, a.method, a.digits) }
    }
    /// Display refused the prompt (locked, another app's up): no pairing.
    pub fn refused(&mut self, host: &mut Host) {
        if let Some((link, _, _)) = self.shown.take() {
            host.answer(link, false);
        }
    }
    /// Whether a pairing prompt is up over `pid`.
    pub fn up(&self, pid: u32) -> bool {
        self.shown.is_some_and(|s| s.1 == pid)
    }
    /// The user answered the prompt over `pid` (EV_ANSWER).
    pub fn answer(&mut self, host: &mut Host, pid: u32, allow: bool) -> bool {
        match self.shown {
            Some((link, p, digits)) if p == pid => {
                self.shown = None;
                self.answered = Some((link, digits));
                host.answer(link, allow);
                true
            }
            _ => false,
        }
    }
}

/// /dev/violet/events codes for a HID keyboard: KEY_HID | usage of the
/// keyboard page (7), KEY_CONSUMER | usage of the consumer page (0x0c).
pub const KEY_HID: u16 = 0x100;
pub const KEY_CONSUMER: u16 = 0x1000;

/// The events a HID device's input makes for the app in front: a key
/// down and up for every key (code KEY_HID | usage), EVENT_TEXT with the
/// character for a key that types one (value: the Unicode scalar), and
/// EVENT_POINTER for mouse motion (x, y: the motion; code: the wheel;
/// value: the buttons held).
pub fn input_events(keys: &[bt::hid::Key], motion: &[bt::host::Motion], now_us: u64) -> Vec<InputEvent> {
    let mut out = Vec::new();
    for k in keys {
        let (page, id) = ((k.usage >> 16) as u16, (k.usage & 0xffff) as u16);
        let code = match page {
            bt::hid::KEYBOARD if id < 0x100 => KEY_HID | id,
            bt::hid::CONSUMER if id < 0x1000 => KEY_CONSUMER | id,
            _ => continue,
        };
        let kind = if k.down { EVENT_KEY_DOWN } else { EVENT_KEY_UP };
        out.push(InputEvent { timestamp_us: now_us, kind, code, x: 0, y: 0, value: 0 });
        if let Some(c) = k.text.filter(|c| *c >= ' ' && *c != '\u{7f}') {
            out.push(InputEvent { timestamp_us: now_us, kind: EVENT_TEXT, code: 0, x: 0, y: 0, value: c as i32 });
        }
    }
    for m in motion {
        out.push(InputEvent { timestamp_us: now_us, kind: EVENT_POINTER, code: m.wheel as u16, x: m.dx, y: m.dy, value: m.buttons as i32 });
    }
    out
}

/// Who gets a HID device's input: the app on screen, and only while the
/// open apps are in front and nothing of the system covers the screen.
/// Under the lock screen, the passcode pad or a prompt it goes to no one
/// (it is not queued for later either).
pub fn recipient(focused: bool, covered: bool, front: Option<usize>) -> Option<usize> {
    if focused && !covered { front } else { None }
}

/// One line for a client of /dev/violet/bluetooth to read, newline ended.
pub fn line_bytes(s: String) -> Vec<u8> {
    let mut b = s.into_bytes();
    b.push(b'\n');
    b
}
