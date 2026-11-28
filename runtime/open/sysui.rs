//! The trusted system UI's rules, without the screen or seL4, so the host
//! tests (runtime/open/tests/sysui_host.rs, `make test-unit`) run them as is.
//! trusted_ui.rs draws them and connects them to the runtime.
//!
//! - The band: the top BAND_H rows of the screen belong to the runtime while
//!   an app is in front (`app_rows`); apps never write them.
//! - Secure prompts (`Consent`), the passcode pad (`Pass`) and the lock
//!   screen own every touch while they are up; a tap counts only if the
//!   finger came down after the overlay had been on screen for ARM_NS and
//!   lifted on the same button (`Taps`).
//! - The passcode: digits on the pad or a longer one on the keyboard,
//!   stretched by PBKDF2-HMAC-SHA-256 (kdf.rs, about a second per guess on
//!   the device) into the secret that opens Storage's key block. Storage
//!   counts each attempt on the disk before it checks it and refuses for a
//!   delay that doubles after FREE_ATTEMPTS failures (`backoff_secs`); the
//!   trusted UI keeps no record of its own (`Pass`, `Vault`).
//! - Which /dev/violet/sys commands an app may give (`may`).
use alloc::string::String;
use alloc::vec::Vec;

pub const BAND_H: u32 = 32;
pub const WIDTH: u32 = 720;
pub const HEIGHT: u32 = 1600;

/// The rows y0..y1 of an app's present that may reach scanout: none while an
/// overlay is up, and never the band.
pub fn app_rows(y0: u32, y1: u32, covered: bool) -> Option<(u32, u32)> {
    let y0 = y0.max(BAND_H);
    (!covered && y0 < y1).then_some((y0, y1))
}

/// A capability a prompt asks for, in policy.rs's expected shape (one bit of
/// its `Caps`): only these are ever prompted for. They are exactly
/// policy.rs's CONSENT bits: for any other capability the user's answer
/// would not be what decides (policy::ask settles it from the manifest), so
/// no prompt may ask it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cap(pub u32);
impl Cap {
    pub const NET: Cap = Cap(1 << 0);
    pub const MIC: Cap = Cap(1 << 2);
    pub const CAMERA: Cap = Cap(1 << 4);
    pub const HCI: Cap = Cap(1 << 5);
    /// What the prompt says the app wants to do.
    pub fn words(self) -> Option<&'static str> {
        Some(match self {
            Cap::NET => "USE THE INTERNET",
            Cap::MIC => "USE THE MICROPHONE",
            Cap::CAMERA => "USE THE CAMERA",
            Cap::HCI => "USE BLUETOOTH",
            _ => return None,
        })
    }
    pub fn named(name: &str) -> Option<Cap> {
        Some(match name {
            "net" => Cap::NET,
            "mic" => Cap::MIC,
            "camera" => Cap::CAMERA,
            "bluetooth" | "hci" => Cap::HCI,
            _ => return None,
        })
    }
}

/// policy.rs's Decision: Prompt here means "asked, not answered yet".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Allow,
    Deny,
    Prompt,
}

/// A button on an overlay counts only for a press that began this long
/// after the overlay appeared (and after any finger already down lifted).
pub const ARM_NS: u64 = 400_000_000;
/// A prompt's buttons need more: the press must start after this long with
/// no finger on the glass at all (since the prompt appeared, and since the
/// last touch began or ended). Someone kept tapping where ALLOW will be (a
/// "tap fast" game) never reaches it; a person who reads the prompt does.
pub const QUIET_NS: u64 = 700_000_000;

/// Taps on an overlay's buttons. A button fires when the finger lifts on the
/// button it came down on; sliding off cancels.
#[derive(Default)]
pub struct Taps {
    /// When the overlay appeared, or (`quiet`) when a finger last came down or lifted.
    since_ns: u64,
    lifted: bool,
    pub held: bool,
    press: Option<u8>,
    /// Every touch restarts the wait (prompts), not only the overlay appearing (the keypad).
    quiet: bool,
}
impl Taps {
    /// The keypad's: armed ARM_NS after it appears.
    pub fn new(now: u64, finger_down: bool) -> Taps {
        Taps { since_ns: now, lifted: !finger_down, held: finger_down, press: None, quiet: false }
    }
    /// A prompt's: armed after QUIET_NS without any touch.
    pub fn prompt(now: u64, finger_down: bool) -> Taps {
        Taps { quiet: true, ..Taps::new(now, finger_down) }
    }
    pub fn touch(&mut self, target: Option<u8>, down: bool, now: u64) -> Option<u8> {
        let wait = if self.quiet { QUIET_NS } else { ARM_NS };
        match (down, self.held) {
            (true, false) => {
                self.held = true;
                let armed = self.lifted && now.wrapping_sub(self.since_ns) >= wait;
                if self.quiet {
                    self.since_ns = now;
                }
                self.press = target.filter(|_| armed);
                None
            }
            (true, true) => {
                if target != self.press {
                    self.press = None;
                }
                None
            }
            (false, true) => {
                self.held = false;
                self.lifted = true;
                if self.quiet {
                    self.since_ns = now;
                }
                self.press.take().filter(|&p| Some(p) == target)
            }
            (false, false) => {
                self.lifted = true;
                None
            }
        }
    }
}

// ---- the keypad and the keyboard ----

pub const KEY_W: u32 = 200;
pub const KEY_H: u32 = 140;
const GAP: u32 = 20;
const PAD_X: u32 = 40;
pub const PAD_Y: u32 = 800;
/// Key codes: 0-9 are digits; these are the others; a letter or sign of
/// the keyboard is its own ASCII code (letters in lower case).
pub const DEL: u8 = 10;
pub const OK: u8 = 11;
pub const CANCEL: u8 = 12;
/// Between the digit pad and the keyboard.
pub const SWITCH: u8 = 13;
/// The next letter in upper case.
pub const SHIFT: u8 = 14;
/// The pad's keys in screen order: 1-9, then DEL 0 OK; CANCEL is a bar
/// below, SWITCH a key above.
const ORDER: [u8; 14] = [1, 2, 3, 4, 5, 6, 7, 8, 9, DEL, 0, OK, CANCEL, SWITCH];
const CANCEL_RECT: [u32; 4] = [PAD_X, PAD_Y + 4 * (KEY_H + GAP), WIDTH - 2 * PAD_X, 100];
const SWITCH_RECT: [u32; 4] = [PAD_X + 2 * (KEY_W + GAP), 630, KEY_W, 110];

/// x, y, width, height of the n-th key of the pad (ORDER).
pub fn pad_rect(n: usize) -> [u32; 4] {
    match n {
        12 => CANCEL_RECT,
        13 => SWITCH_RECT,
        _ => {
            let (col, row) = ((n % 3) as u32, (n / 3) as u32);
            [PAD_X + col * (KEY_W + GAP), PAD_Y + row * (KEY_H + GAP), KEY_W, KEY_H]
        }
    }
}
pub fn pad_key(n: usize) -> u8 {
    ORDER[n]
}
/// The pad's keys there are (with CANCEL when `cancel`).
fn pad_keys(cancel: bool) -> impl Iterator<Item = usize> {
    (0..12).chain(cancel.then_some(12)).chain(core::iter::once(13))
}
pub fn pad_hit(x: i32, y: i32, cancel: bool) -> Option<u8> {
    pad_keys(cancel).find(|&n| inside(pad_rect(n), x, y)).map(pad_key)
}
fn inside(r: [u32; 4], x: i32, y: i32) -> bool {
    x >= r[0] as i32 && y >= r[1] as i32 && x < (r[0] + r[2]) as i32 && y < (r[1] + r[3]) as i32
}

/// The keyboard: digits, letters and the signs the system font has (the
/// trusted UI draws only its own font: capitals, digits, `-./:`). Letters
/// are typed in lower case, in upper case after SHIFT.
const KB_ROWS: [&[u8]; 5] = [b"1234567890", b"qwertyuiop", b"asdfghjkl", b"zxcvbnm", b"-./:"];
const KB_Y: u32 = 760;
const KB_H: u32 = 110;
const KB_PITCH: u32 = 70;
const KB_W: u32 = 64;
/// Keys of the keyboard: 43, then CANCEL and SWITCH.
pub const KB_KEYS: usize = 10 + 10 + 9 + 9 + 5;
/// The n-th key of the keyboard and where it is.
pub fn kb_key(n: usize) -> (u8, [u32; 4]) {
    let row = |r: usize, x0: u32, i: usize| -> (u8, [u32; 4]) {
        let c = KB_ROWS[r][i];
        let code = if c.is_ascii_digit() { c - b'0' } else { c };
        (code, [x0 + i as u32 * KB_PITCH, KB_Y + r as u32 * (KB_H + 10), KB_W, KB_H])
    };
    match n {
        0..=9 => row(0, 10, n),
        10..=19 => row(1, 10, n - 10),
        20..=28 => row(2, 45, n - 20),
        29 => (SHIFT, [10, KB_Y + 3 * (KB_H + 10), 99, KB_H]),
        30..=36 => row(3, 115, n - 30),
        37 => (DEL, [605, KB_Y + 3 * (KB_H + 10), 105, KB_H]),
        38..=41 => row(4, 10, n - 38),
        42 => (OK, [290, KB_Y + 4 * (KB_H + 10), 420, KB_H]),
        43 => (CANCEL, CANCEL_RECT),
        _ => (SWITCH, SWITCH_RECT),
    }
}
pub fn kb_hit(x: i32, y: i32, cancel: bool) -> Option<u8> {
    (0..KB_KEYS).chain(cancel.then_some(KB_KEYS)).chain(core::iter::once(KB_KEYS + 1)).map(kb_key).find(|(_, r)| inside(*r, x, y)).map(|(k, _)| k)
}

/// The prompt's buttons: Deny on the left, Allow on the right.
pub const DENY: u8 = 0;
pub const ALLOW: u8 = 1;
pub const PROMPT_Y: u32 = 520;
pub const PROMPT_H: u32 = 560;
pub fn prompt_rect(button: u8) -> [u32; 4] {
    [if button == ALLOW { 380 } else { 80 }, PROMPT_Y + PROMPT_H - 180, 260, 130]
}
pub fn prompt_hit(x: i32, y: i32) -> Option<u8> {
    [DENY, ALLOW].into_iter().find(|&b| inside(prompt_rect(b), x, y))
}

// ---- the passcode ----
//
// The passcode is not kept by the trusted UI. Its PBKDF2 value (kdf.rs, in
// slices) is the key block's passcode secret: Storage counts the attempt on
// the disk, then unwraps the volume key with it (services/storage/mount.rs,
// crypt/keys.rs). "Right" means "the key block opened". At boot that is what
// opens /data; after a screen lock it is checked the same way.

/// SHA-256, PBKDF2 and the wipes of Storage's crypt module, unchanged.
#[path = "../../services/storage/crypt/sha.rs"]
#[allow(dead_code)]
mod sha;
#[path = "../../services/storage/crypt/kdf.rs"]
pub mod kdf;

/// Failures before any delay (crypt/keys.rs has the same schedule).
pub const FREE_ATTEMPTS: u32 = 5;
/// A phone with a passcode locks after this long without a touch.
pub const AUTO_LOCK_NS: u64 = 300_000_000_000;
/// Seconds to wait after `failures` wrong passcodes: 0 for the first five,
/// then 30 s doubling each time, at most an hour.
pub fn backoff_secs(failures: u32) -> u64 {
    if failures < FREE_ATTEMPTS {
        0
    } else {
        (30u64 << (failures - FREE_ATTEMPTS).min(7)).min(3600)
    }
}
/// The longest passcode the pad and the keyboard take, and the shortest.
pub const MAX_LEN: usize = 32;
pub const MIN_LEN: usize = 4;

/// What Storage said about the key block.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum State {
    /// The volume is open (and a passcode given was right).
    #[default]
    Open,
    /// A passcode is set; none was given.
    Locked,
    Wrong,
    /// Nothing is checked for `wait` seconds.
    Wait,
    /// Storage cannot open the volume at all (fail closed).
    Closed,
    /// A passcode change was cut short: either passcode may be in effect.
    Unsure,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Info {
    pub state: State,
    pub pin_set: bool,
    pub alnum: bool,
    pub failures: u32,
    pub iterations: u32,
    pub wait: u64,
    pub salt: [u8; 16],
}

/// A new passcode for the key block.
pub struct NewSecret {
    pub secret: [u8; 32],
    pub salt: [u8; 16],
    pub iterations: u32,
    pub alnum: bool,
}
impl Drop for NewSecret {
    fn drop(&mut self) {
        sha::wipe(&mut self.secret);
    }
}

/// Storage's key block, as the trusted UI reaches it (trusted_ui.rs over
/// IPC; the host tests over the shipped Storage).
pub trait Vault {
    /// Open the volume with, or check, this passcode secret.
    fn unlock(&mut self, secret: &[u8; 32]) -> Info;
    /// Set or change (`new`) or remove (None) the passcode; `old` is the
    /// current one's secret if one is set.
    fn set(&mut self, old: Option<&[u8; 32]>, new: Option<&NewSecret>) -> Info;
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stored {
    None,
    /// Storage could not open the volume: the phone stays locked (fail closed).
    Damaged,
    /// A passcode is set: the key block's salt and count, and whether it
    /// was typed on the keyboard.
    Set { salt: [u8; 16], iterations: u32, alnum: bool },
}

/// What the pad is asking for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Step {
    Unlock,
    /// The current passcode, before changing it (true) or turning it off.
    Current(bool),
    New,
    Confirm,
}

/// What has been typed, wiped when cleared.
#[derive(Default)]
pub struct Entry {
    d: [u8; MAX_LEN],
    pub len: usize,
}
impl Entry {
    pub fn push(&mut self, c: u8) {
        if self.len < MAX_LEN {
            self.d[self.len] = c;
            self.len += 1;
        }
    }
    pub fn get(&self) -> &[u8] {
        &self.d[..self.len]
    }
    pub fn clear(&mut self) {
        sha::wipe(&mut self.d);
        self.len = 0;
    }
}

/// Things the caller must do after a key or a slice of work (bits).
/// The passcode was set, changed or removed (`is_set` says which).
pub const CHANGED: u8 = 1;
pub const UNLOCKED: u8 = 4;
pub const DONE: u8 = 8;
pub const REDRAW: u8 = 16;
/// The volume opened just now: /data can be loaded.
pub const OPENED: u8 = 32;

#[derive(Clone, Copy, PartialEq)]
enum Job {
    Verify,
    Derive,
}

pub struct Pass {
    pub stored: Stored,
    pub locked: bool,
    /// The volume is open (its key unwrapped): /data is there.
    pub opened: bool,
    /// No attempt is checked before this (monotonic ns).
    pub not_before: u64,
    pub step: Option<Step>,
    pub digits: Entry,
    first: Entry,
    /// The keyboard is on screen, not the digit pad.
    pub keyboard: bool,
    pub shift: bool,
    pub note: &'static str,
    job: Option<(kdf::Pbkdf2, Job)>,
    /// A salt for a new passcode, drawn when a change starts.
    pub salt: Option<[u8; 16]>,
    /// The current passcode's secret while it is being changed.
    old: Option<[u8; 32]>,
    /// The new passcode is not digits only.
    new_alnum: bool,
    /// PBKDF2 iterations for a new passcode (kdf::iterations_for, timed on
    /// this device when a change starts).
    pub new_iterations: u32,
}

impl Pass {
    pub fn new() -> Pass {
        Pass {
            stored: Stored::None,
            locked: false,
            opened: false,
            not_before: 0,
            step: None,
            digits: Entry::default(),
            first: Entry::default(),
            keyboard: false,
            shift: false,
            note: "",
            job: None,
            salt: None,
            old: None,
            new_alnum: false,
            new_iterations: kdf::MIN_ITERATIONS,
        }
    }

    /// Follow what Storage said of the key block (any answer but Closed).
    fn learn(&mut self, info: &Info, now: u64) {
        match info.state {
            State::Closed => return,
            State::Wrong | State::Wait => self.not_before = now + info.wait * 1_000_000_000,
            _ => {}
        }
        self.stored = if info.pin_set { Stored::Set { salt: info.salt, iterations: info.iterations, alnum: info.alnum } } else { Stored::None };
    }

    /// At start, with Storage's answer to the first UNLOCK (None: Storage
    /// has no disk at all, so nothing was ever kept). A set passcode locks
    /// the phone before /data is opened; a volume Storage cannot open keeps
    /// it locked for good (fail closed).
    pub fn boot(&mut self, info: Option<Info>, now: u64) {
        match info {
            None => {
                self.stored = Stored::None;
                self.opened = true;
            }
            Some(i) if matches!(i.state, State::Closed | State::Unsure) => {
                self.stored = Stored::Damaged;
                self.lock();
                self.note = "STORAGE UNREADABLE - RESTART";
                return;
            }
            Some(i) => {
                self.learn(&i, now);
                self.opened = i.state == State::Open;
                // A delay that was running starts again in full (Storage's
                // own throttle does the same).
                self.not_before = now + backoff_secs(i.failures) * 1_000_000_000;
            }
        }
        if self.lock() {
            self.keyboard = matches!(self.stored, Stored::Set { alnum: true, .. });
        }
    }

    /// No touch since `last_active` for AUTO_LOCK_NS: lock. True if it locked now.
    pub fn idle(&mut self, now: u64, last_active: u64) -> bool {
        !self.locked && now.saturating_sub(last_active) >= AUTO_LOCK_NS && self.lock()
    }

    pub fn is_set(&self) -> bool {
        !matches!(self.stored, Stored::None)
    }

    /// Lock now (screen off, boot, "lock"). False if there is no passcode.
    pub fn lock(&mut self) -> bool {
        if !self.is_set() {
            return false;
        }
        if !self.locked {
            self.end();
            self.locked = true;
            self.step = Some(Step::Unlock);
            self.keyboard = matches!(self.stored, Stored::Set { alnum: true, .. });
        }
        true
    }

    fn end(&mut self) {
        self.step = None;
        self.job = None;
        self.salt = None;
        if let Some(o) = self.old.as_mut() {
            sha::wipe(o);
        }
        self.old = None;
        self.digits.clear();
        self.first.clear();
        self.shift = false;
        self.note = "";
    }

    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    /// Settings asked to set or change the passcode (`salt`: fresh random
    /// bytes), or to turn it off (None).
    pub fn begin(&mut self, salt: Option<[u8; 16]>) -> bool {
        if self.locked || self.step.is_some() || matches!(self.stored, Stored::Damaged) || (salt.is_none() && !self.is_set()) {
            return false;
        }
        self.step = Some(if self.is_set() { Step::Current(salt.is_some()) } else { Step::New });
        self.keyboard = matches!(self.stored, Stored::Set { alnum: true, .. });
        self.salt = salt;
        true
    }

    pub fn key(&mut self, k: u8, now: u64) -> u8 {
        let Some(step) = self.step else { return 0 };
        if self.job.is_some() {
            return 0;
        }
        match k {
            0..=9 => self.digits.push(b'0' + k),
            DEL => self.digits.len = self.digits.len.saturating_sub(1),
            SWITCH => self.keyboard = !self.keyboard,
            SHIFT => self.shift = !self.shift,
            CANCEL if step != Step::Unlock => {
                self.end();
                return DONE | REDRAW;
            }
            OK if self.digits.len < MIN_LEN => self.note = "AT LEAST 4",
            OK => return self.submit(step, now),
            c if c.is_ascii_lowercase() || b"-./:".contains(&c) => {
                self.digits.push(if self.shift { c.to_ascii_uppercase() } else { c });
                self.shift = false;
            }
            _ => return 0,
        }
        if k != OK {
            self.note = "";
        }
        REDRAW
    }

    fn submit(&mut self, step: Step, now: u64) -> u8 {
        match step {
            Step::Unlock | Step::Current(_) => {
                if now < self.not_before {
                    self.digits.clear();
                    self.note = "WAIT";
                    return REDRAW;
                }
                let Stored::Set { salt, iterations, .. } = self.stored else {
                    self.digits.clear();
                    self.note = "STORAGE UNREADABLE - RESTART";
                    return REDRAW;
                };
                self.job = Some((kdf::Pbkdf2::start(self.digits.get(), &salt, iterations), Job::Verify));
                self.digits.clear();
                self.note = "CHECKING";
                REDRAW
            }
            Step::New => {
                core::mem::swap(&mut self.first, &mut self.digits);
                self.digits.clear();
                self.note = "";
                self.step = Some(Step::Confirm);
                REDRAW
            }
            Step::Confirm => {
                let matched = self.first.get() == self.digits.get();
                let salt = self.salt.take();
                match salt.filter(|_| matched) {
                    Some(s) => {
                        self.new_alnum = !self.digits.get().iter().all(u8::is_ascii_digit);
                        self.job = Some((kdf::Pbkdf2::start(self.digits.get(), &s, self.new_iterations), Job::Derive));
                        self.salt = Some(s);
                        self.note = "SAVING";
                    }
                    None => {
                        self.salt = salt;
                        self.note = if matched { "NO RANDOM SALT" } else { "DID NOT MATCH" };
                        self.step = Some(Step::New);
                    }
                }
                self.digits.clear();
                self.first.clear();
                REDRAW
            }
        }
    }

    /// Up to `n` PBKDF2 iterations of a running check; when it is done,
    /// Storage's key block decides (`vault`).
    pub fn work(&mut self, n: u32, now: u64, vault: &mut dyn Vault) -> u8 {
        let Some((job, what)) = self.job.as_mut() else { return 0 };
        let Some(mut secret) = job.step(n) else { return 0 };
        let what = *what;
        self.job = None;
        let acts = if what == Job::Derive { self.derived(&secret, now, vault) } else { self.verified(&secret, now, vault) };
        sha::wipe(&mut secret);
        acts
    }

    /// A new passcode's secret: into the key block.
    fn derived(&mut self, secret: &[u8; 32], now: u64, vault: &mut dyn Vault) -> u8 {
        let new = NewSecret { secret: *secret, salt: self.salt.take().unwrap_or([0; 16]), iterations: self.new_iterations, alnum: self.new_alnum };
        let info = vault.set(self.old.as_ref(), Some(&new));
        self.learn(&info, now);
        self.end();
        match info.state {
            State::Open => CHANGED | DONE | REDRAW,
            State::Unsure => {
                self.note = "CHANGE NOT SURE - TRY BOTH";
                CHANGED | DONE | REDRAW
            }
            _ => {
                self.note = "CANNOT SAVE - TRY AGAIN";
                DONE | REDRAW
            }
        }
    }

    /// The passcode typed for the lock screen or before a change.
    fn verified(&mut self, secret: &[u8; 32], now: u64, vault: &mut dyn Vault) -> u8 {
        let info = vault.unlock(secret);
        self.learn(&info, now);
        match info.state {
            State::Open => {}
            State::Wrong => {
                self.note = "WRONG PASSCODE";
                return REDRAW;
            }
            State::Wait => {
                self.note = "WAIT";
                return REDRAW;
            }
            _ => {
                self.note = "STORAGE UNREADABLE - RESTART";
                return REDRAW;
            }
        }
        self.note = "";
        match self.step {
            Some(Step::Current(true)) => {
                self.old = Some(*secret);
                self.step = Some(Step::New);
                REDRAW
            }
            Some(Step::Current(false)) => {
                let off = vault.set(Some(secret), None);
                self.learn(&off, now);
                self.end();
                if off.state == State::Open {
                    CHANGED | DONE | REDRAW
                } else {
                    self.note = "CANNOT SAVE - TRY AGAIN";
                    DONE | REDRAW
                }
            }
            _ => {
                self.end();
                self.locked = false;
                let opened = !self.opened;
                self.opened = true;
                UNLOCKED | REDRAW | if opened { OPENED } else { 0 }
            }
        }
    }

    pub fn title(&self) -> &'static str {
        match self.step {
            Some(Step::Unlock) => "LOCKED",
            Some(Step::Current(_)) => "CURRENT PASSCODE",
            Some(Step::New) => "NEW PASSCODE",
            Some(Step::Confirm) => "CONFIRM PASSCODE",
            None => "",
        }
    }
}

// ---- secure prompts ----

pub struct Ask {
    pub pid: u32,
    pub owner: String,
    pub cap: Cap,
}

#[derive(Default)]
pub struct Consent {
    pub prompt: Option<Ask>,
    /// Answers this boot: (owner, cap bit, allowed), oldest first.
    answers: Vec<(String, u32, bool)>,
}

impl Consent {
    pub fn decided(&self, owner: &str, cap: Cap) -> Option<bool> {
        self.answers.iter().find(|a| a.0 == owner && a.1 == cap.0).map(|a| a.2)
    }
    /// An app asks. `front`: the caller is the app on screen; `blocked`: the
    /// phone is locked or the passcode pad is up. Only the app in front can
    /// raise a prompt, one at a time; an answer is kept for the boot, so a
    /// denied app cannot ask again and again.
    pub fn request(&mut self, pid: u32, owner: &str, cap: Cap, front: bool, blocked: bool) -> Decision {
        if let Some(allowed) = self.decided(owner, cap) {
            return if allowed { Decision::Allow } else { Decision::Deny };
        }
        if cap.words().is_none() || blocked || !front {
            return Decision::Deny;
        }
        match &self.prompt {
            Some(p) if p.pid == pid && p.owner == owner && p.cap == cap => Decision::Prompt,
            Some(_) => Decision::Deny,
            None => {
                self.prompt = Some(Ask { pid, owner: String::from(owner), cap });
                Decision::Prompt
            }
        }
    }
    pub fn answer(&mut self, allow: bool) {
        if let Some(p) = self.prompt.take() {
            if self.answers.len() >= 32 {
                self.answers.remove(0);
            }
            self.answers.push((p.owner, p.cap.0, allow));
        }
    }
    /// A program was installed or removed under `owner`: this boot's answers
    /// for that name (and a prompt up for it) no longer hold.
    pub fn forget(&mut self, owner: &str) {
        self.answers.retain(|a| a.0 != owner);
        if self.prompt.as_ref().is_some_and(|p| p.owner == owner) {
            self.prompt = None;
        }
    }
    /// The asking app went away or left the front: no answer is kept.
    pub fn cancel(&mut self, pid: u32) -> bool {
        let gone = self.prompt.as_ref().is_some_and(|p| p.pid == pid);
        if gone {
            self.prompt = None;
        }
        gone
    }
}

// ---- notifications ----

#[derive(Default)]
pub struct Notes {
    /// "TITLE<TAB>TEXT" lines, newest last.
    pub list: Vec<String>,
}
impl Notes {
    /// `title`: the runtime's name for the app (trusted_ui.rs `app_title`);
    /// `installed`: not from the boot image. An installed app's title is
    /// whatever its installer chose, so it is always marked, and cannot pass
    /// for the system's.
    pub fn post(&mut self, title: &str, installed: bool, text: &str) {
        if self.list.len() >= 8 {
            self.list.remove(0);
        }
        // Control characters (tabs, newlines) would add fields or lines.
        let clean = |s: &str, n: usize| -> String { s.chars().take(n).map(|c| if c.is_control() { ' ' } else { c }).collect() };
        let mark = if installed { "INSTALLED " } else { "" };
        self.list.push(String::from(mark) + &clean(title, 24) + "\t" + &clean(text, 80) + "\n");
    }
    /// What the lock screen shows: how many, never what they say or from whom.
    pub fn summary(&self) -> String {
        match self.list.len() {
            0 => String::new(),
            1 => String::from("1 NOTIFICATION"),
            n => dec(n as u64) + " NOTIFICATIONS",
        }
    }
    pub fn lines(&self) -> String {
        self.list.concat()
    }
}

/// A number in decimal (smaller than formatting it).
pub fn dec(mut n: u64) -> String {
    let mut b = [0u8; 20];
    let mut at = 20;
    loop {
        at -= 1;
        b[at] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    String::from(core::str::from_utf8(&b[at..]).unwrap_or(""))
}

// ---- who may give which /dev/violet/sys command ----

#[derive(Clone, Copy, Default)]
pub struct Caller {
    /// The app on screen (the runtime focused, the app in front, no overlay).
    pub front: bool,
    /// Home, Settings or the Agent from the boot image.
    pub system: bool,
    /// Home or the Agent from the boot image (they open apps for the user).
    pub opener: bool,
    pub settings: bool,
    pub home: bool,
    /// USB Diagnostics' "@sys" (handset): the developer at the cable.
    pub usb: bool,
    pub locked: bool,
    /// A prompt, the passcode pad or the lock screen is up.
    pub covered: bool,
}

/// Who may give a command: any of these callers (bits), and whether it is
/// refused while the phone is locked or system UI is up.
const FRONT: u8 = 1;
const SYSTEM: u8 = 2;
const OPENER: u8 = 4;
const USB: u8 = 8;
const HOME: u8 = 16;
const NOT_LOCKED: u8 = 32;
const NOT_COVERED: u8 = 64;
const RULES: [(&str, u8); 10] = [
    // Synthetic touches: never from an app, never onto system UI.
    ("bench", USB | NOT_COVERED),
    ("open", FRONT | OPENER | USB | NOT_LOCKED | NOT_COVERED),
    ("launch", FRONT | OPENER | USB | NOT_LOCKED | NOT_COVERED),
    ("home", FRONT | NOT_LOCKED | NOT_COVERED),
    ("apps", FRONT | NOT_LOCKED | NOT_COVERED),
    ("volume", FRONT | SYSTEM),
    ("sound", FRONT | SYSTEM),
    ("mic", FRONT | NOT_LOCKED),
    ("lock", FRONT | SYSTEM),
    ("notifications", HOME | NOT_LOCKED),
];

/// Ok, or the answer that refuses the command.
pub fn may(verb: &str, arg: Option<&str>, c: &Caller) -> Result<(), &'static str> {
    let rule = match (verb, arg) {
        // Where the agent connects: the developer or a system app only.
        ("set", Some("relay" | "stun")) => SYSTEM | USB,
        ("set", _) => FRONT | SYSTEM | USB,
        // Power off (power.rs): from the app on screen, never past the lock screen.
        ("power", Some("off")) => FRONT | NOT_LOCKED,
        // Anyone may ask whether a passcode is set; only Settings in front changes it.
        ("passcode", None) => return Ok(()),
        ("passcode", _) => return if c.settings && c.front { Ok(()) } else { Err("error not allowed\n") },
        _ => match RULES.iter().find(|r| r.0 == verb) {
            Some(r) => r.1,
            None => return Ok(()),
        },
    };
    if rule & NOT_LOCKED != 0 && c.locked {
        return Err("error locked\n");
    }
    if rule & NOT_COVERED != 0 && c.covered {
        return Err("error busy\n");
    }
    let who = (c.front as u8) * FRONT | (c.system as u8) * SYSTEM | (c.opener as u8) * OPENER | (c.usb as u8) * USB | (c.home as u8) * HOME;
    if rule & who != 0 { Ok(()) } else { Err("error not allowed\n") }
}

// ---- what the screen shows ----

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    App,
    Lock,
    Entry,
    Prompt,
}

pub struct Ui {
    pub pass: Pass,
    pub consent: Consent,
    pub notes: Notes,
    pub taps: Taps,
    /// The overlay `taps` was armed for (`arm`, when it is drawn).
    armed: Mode,
}

/// What the band shows, to redraw it when any of it changes: the overlay,
/// the app in front (its pid and its program, which an in-place execve
/// changes under the same pid), and the MIC and CAM indicators.
pub fn band_key(mode: Mode, pid: u32, path: &str, indicators: u32) -> [u32; 4] {
    let hash = path.bytes().fold(0x811c_9dc5u32, |h, b| (h ^ b as u32).wrapping_mul(0x0100_0193));
    [mode as u32 + 1, pid, indicators, hash]
}

impl Ui {
    pub fn new() -> Ui {
        Ui { pass: Pass::new(), consent: Consent::default(), notes: Notes::default(), taps: Taps::default(), armed: Mode::App }
    }
    /// The overlay now up has just been drawn: its buttons arm from `now`.
    /// `held`: a finger is on the glass.
    pub fn arm(&mut self, now: u64, held: bool) {
        self.armed = self.mode();
        self.taps = if self.armed == Mode::Prompt { Taps::prompt(now, held) } else { Taps::new(now, held) };
    }
    pub fn mode(&self) -> Mode {
        if self.pass.locked {
            Mode::Lock
        } else if self.pass.step.is_some() {
            Mode::Entry
        } else if self.consent.prompt.is_some() {
            Mode::Prompt
        } else {
            Mode::App
        }
    }
    /// A real touch while an overlay is up. Returns the pass bits, with
    /// REDRAW also for a prompt answered.
    pub fn touch(&mut self, x: i32, y: i32, down: bool, now: u64) -> u8 {
        let mode = self.mode();
        let target = match mode {
            Mode::Lock | Mode::Entry if self.pass.keyboard => kb_hit(x, y, mode == Mode::Entry),
            Mode::Lock | Mode::Entry => pad_hit(x, y, mode == Mode::Entry),
            Mode::Prompt => prompt_hit(x, y),
            Mode::App => return 0,
        };
        // An overlay raised since the last was armed (and not drawn yet):
        // no button counts until it is shown and armed (`arm`); only the
        // finger is followed, so a press already down must lift first.
        if mode != self.armed {
            self.taps = Taps::new(now, down);
            return 0;
        }
        let Some(hit) = self.taps.touch(target, down, now) else { return 0 };
        let acts = if mode == Mode::Prompt {
            self.consent.answer(hit == ALLOW);
            REDRAW | DONE
        } else {
            self.pass.key(hit, now)
        };
        // Closed: whatever comes up next is armed afresh.
        if self.mode() != mode {
            self.armed = Mode::App;
        }
        acts
    }
}
