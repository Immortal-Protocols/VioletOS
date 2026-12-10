//! The Open Runtime's half of the trusted system UI's rules, without the
//! screen or seL4, so the host tests (runtime/open/tests/sysui_host.rs, `make
//! test-unit`) run them as is. The other half, what is drawn and what a touch
//! does (the band, the keypad, the passcode, the prompts' buttons), is
//! Display's (system/compositor/trusted.rs, re-exported here); trusted_ui.rs
//! connects the runtime to it.
//!
//! - Secure prompts: which capability may be asked for, by whom, and the
//!   answers this boot (`Consent`). Display shows the prompt and returns
//!   only the user's answer.
//! - Notifications (`Notes`): the lock screen shows only their count.
//! - Which /dev/violet/sys commands an app may give (`may`).
use alloc::string::String;
use alloc::vec::Vec;

#[path = "../../system/compositor/trusted.rs"]
pub mod trusted;
pub use trusted::*;

/// A capability a prompt asks for, in policy.rs's expected shape (one bit of
/// its `Caps`): only these are ever prompted for. They are exactly
/// policy.rs's CONSENT bits: for any other capability the user's answer
/// would not be what decides (policy::ask settles it from the manifest), so
/// no prompt may ask it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cap(pub u32);
impl Cap {
    pub const INSTALL_APPS: Cap = Cap(CAP_INSTALL_APPS);
    pub const NET: Cap = Cap(CAP_NET);
    pub const MIC: Cap = Cap(CAP_MIC);
    pub const CAMERA: Cap = Cap(CAP_CAMERA);
    pub const HCI: Cap = Cap(CAP_HCI);
    pub const BLUETOOTH: Cap = Cap(CAP_BLUETOOTH);
    pub const JIT: Cap = Cap(CAP_JIT);
    pub const LLM: Cap = Cap(CAP_LLM);
    /// What the prompt says the app wants to do.
    pub fn words(self) -> Option<&'static str> {
        cap_words(self.0)
    }
    pub fn named(name: &str) -> Option<Cap> {
        Some(match name {
            "install-apps" => Cap::INSTALL_APPS,
            "net" => Cap::NET,
            "mic" => Cap::MIC,
            "camera" => Cap::CAMERA,
            "bluetooth" => Cap::BLUETOOTH,
            "jit" => Cap::JIT,
            "llm" => Cap::LLM,
            "hci" => Cap::HCI,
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

/// Why an app asks, as its manifest says it (a `why:` line, tools/build_initfs.py) and as Studio's
/// prompt prints it (trusted.rs `Words`): printable ASCII, ’ and · as 0x92 and 0xb7, anything
/// else left out, at most WHY bytes. Nothing (0 bytes) when the manifest gives no reason.
pub fn manifest_why(text: &str) -> ([u8; WHY], usize) {
    let mut out = [0u8; WHY];
    let mut n = 0;
    let Some(line) = text.lines().find_map(|l| l.trim_start().strip_prefix("why:")) else { return (out, 0) };
    for c in line.split('#').next().unwrap_or("").trim().chars() {
        let b = match c {
            '\u{2019}' => 0x92,
            '\u{b7}' => 0xb7,
            ' '..='~' => c as u8,
            _ => continue,
        };
        if n == WHY {
            break;
        }
        out[n] = b;
        n += 1;
    }
    (out, n)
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
const RULES: [(&str, u8); 17] = [
    // Synthetic touches: never from an app, never onto system UI.
    ("bench", USB | NOT_COVERED),
    // The Bluetooth host from the Mac (btlink.rs `usb`): a developer's client,
    // a system one (bonds, pairing, connections encrypted with the bonds'
    // keys), so never while the phone is locked.
    ("bt", USB | NOT_LOCKED),
    ("open", FRONT | OPENER | USB | NOT_LOCKED | NOT_COVERED),
    ("launch", FRONT | OPENER | USB | NOT_LOCKED | NOT_COVERED),
    ("install-app", FRONT | SYSTEM | NOT_LOCKED | NOT_COVERED),
    ("home", FRONT | NOT_LOCKED | NOT_COVERED),
    ("apps", FRONT | NOT_LOCKED | NOT_COVERED),
    ("volume", FRONT | SYSTEM),
    ("sound", FRONT | SYSTEM),
    ("mic", FRONT | NOT_LOCKED),
    ("lock", FRONT | SYSTEM),
    ("brightness", SYSTEM),
    ("notifications", HOME | NOT_LOCKED),
    ("voice", SYSTEM | USB),
    // Agent screen-share / vision commands: never while locked or covered.
    ("screenshot", SYSTEM | NOT_LOCKED | NOT_COVERED),
    ("front", SYSTEM | NOT_LOCKED | NOT_COVERED),
    ("gesture", SYSTEM | NOT_LOCKED | NOT_COVERED),
];

/// Whether the foreground app `owner` may be shared with the paired Agent.
/// Sensitive system UI (Home, Settings, Agent, FingerID, the classic launcher,
/// and any built-in app holding privileged capabilities) is unconditionally excluded.
pub fn screen_share_target_allowed(owner: &str, image: bool, privileged_caps: bool) -> bool {
    if owner.is_empty() || matches!(owner, "apps" | "home" | "settings" | "agent" | "fingerid") {
        return false;
    }
    !(image && privileged_caps)
}

/// Ok, or the answer that refuses the command.
pub fn may(verb: &str, arg: Option<&str>, c: &Caller) -> Result<(), &'static str> {
    let rule = match (verb, arg) {
        // Where the agent connects: the developer or a system app only.
        ("set", Some("relay" | "stun")) => SYSTEM | USB,
        ("set", Some("fp.unlock")) => return if (c.settings && c.front && !c.locked) || c.usb { Ok(()) } else { Err("error not allowed\n") },
        ("set", _) => FRONT | SYSTEM | USB,
        // Power off (power.rs): from the app on screen, never past the lock screen.
        ("power", Some("off" | "sheet")) => FRONT | NOT_LOCKED,
        ("location", _) => FRONT | NOT_LOCKED | NOT_COVERED,
        // Screen-share revocation is always allowed from the app in front or system/USB.
        ("screenshot", Some("display")) => SYSTEM,
        ("screen-access", Some("on" | "off")) => return if c.settings && c.front && !c.locked { Ok(()) } else { Err("error not allowed\n") },
        ("screen-share", Some("stop")) => FRONT | SYSTEM | USB,
        ("screen-share", _) => SYSTEM | USB,
        // The governor, the raw power hardware and suspend to RAM (powerctl.rs): the cable or a system app.
        ("power", Some("dvfs" | "hw" | "spm" | "watch" | "suspend" | "spm-firmware" | "spm-start" | "spm-park" | "spm-mcdi")) => SYSTEM | USB,
        // Anyone may ask whether a passcode is set; only Settings in front changes it.
        ("passcode", None) => return Ok(()),
        ("passcode", _) => return if c.settings && c.front { Ok(()) } else { Err("error not allowed\n") },
        // The Shield's link to the Mac (shield.rs `link_sys`): the same.
        ("shield-link", None) => return Ok(()),
        ("shield-link", _) => return if c.settings && c.front { Ok(()) } else { Err("error not allowed\n") },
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
