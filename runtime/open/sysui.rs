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

#[allow(dead_code)]
#[path = "../../apps/lib/violet/src/faceplate/tokens.rs"]
mod tokens;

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
    /// Sentinel grants are 16-bit. Display already uses bit 14 for a
    /// one-time screen capture. Only translate at the prompt boundary.
    pub const USB_SERIAL: Cap = Cap(1 << 14);
    pub fn display_word(self) -> u32 {
        if self == Self::USB_SERIAL { CAP_USB_SERIAL } else { self.0 }
    }
    /// What the prompt says the app wants to do.
    pub fn words(self) -> Option<&'static str> {
        cap_words(self.display_word())
    }
    pub fn named(name: &str) -> Option<Cap> {
        Some(match name {
            "install-apps" => Cap::INSTALL_APPS,
            "net" => Cap::NET,
            "mic" => Cap::MIC,
            "camera" => Cap::CAMERA,
            "bluetooth" => Cap::BLUETOOTH,
            "jit" => Cap::JIT,
            "usb-serial" => Cap::USB_SERIAL,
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

/// The prompt that is up, and a cache of the last 32 answers of this boot.
/// The grants book is what keeps an answer (manifest.rs `record_consent`,
/// /data/.grants), and it is asked first (manifest.rs `app_decision`): an
/// answer that leaves this list is still held there.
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
    /// raise a prompt, one at a time. An answer is kept here while the list
    /// of 32 has room for it, so a denied app cannot ask again and again.
    /// Full, the list gives up its oldest grant for a new answer, and its
    /// oldest denial if it holds denials only (`answer`): the prompt is
    /// raised all the same, and the grants book still holds what left.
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
            // Full: the oldest grant goes, or the oldest denial if all 32 are denials.
            // The grants book keeps either.
            if self.answers.len() >= 32 {
                self.answers.remove(self.answers.iter().position(|a| a.2).unwrap_or(0));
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

/// What a prompt about a whole system asks for (update.rs): installing the
/// owner's that waits, only trying it, keeping the one being tried, or going
/// back to the one before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    Install,
    Try,
    Keep,
    Back,
}
impl System {
    pub fn cap(self) -> u32 {
        match self {
            System::Install => CAP_OWNER_OS,
            System::Try => CAP_OWNER_TRY,
            System::Keep => CAP_OS_KEEP,
            System::Back => CAP_OS_BACK,
        }
    }
    /// It is about the manifest that waits in Storage.
    fn waits(self) -> bool {
        matches!(self, System::Install | System::Try)
    }
}

/// The prompt about a whole system (update.rs `update ask`, `keep` and `back`):
/// which app raised it and what came of it, for that app alone to hear. It
/// decides nothing: Display records the person's yes in Storage itself.
#[derive(Default)]
pub struct SystemAsk {
    by: String,
    /// What was asked, and what came of it. None: never asked, or what was
    /// asked about is no longer there.
    what: Option<System>,
    answer: Option<Decision>,
    /// The last yes that Storage holds for the manifest waiting there, and to
    /// which of the two it was: an install is not asked about twice, but a yes
    /// to a try is none to an install.
    yes: Option<System>,
}
impl SystemAsk {
    /// The pid Display shows the prompt for: no app's.
    pub const PID: u32 = 0x7fff_fffd;
    pub fn raised(&mut self, by: &str, what: System) {
        // (asked anew, only the answer to come counts)
        let yes = self.yes.filter(|_| !what.waits());
        *self = SystemAsk { by: String::from(by), what: Some(what), answer: Some(Decision::Prompt), yes };
    }
    pub fn up(&self) -> bool {
        self.answer == Some(Decision::Prompt)
    }
    /// `by`'s own prompt is up already.
    pub fn asking(&self, by: &str, what: System) -> bool {
        self.up() && self.by == by && self.what == Some(what)
    }
    /// The prompt is gone, with the person's yes or without it.
    pub fn closed(&mut self, allow: bool) {
        if self.up() {
            self.answer = Some(if allow { Decision::Allow } else { Decision::Deny });
            if allow && self.what.is_some_and(System::waits) {
                self.yes = self.what;
            }
        }
    }
    /// The person said yes to installing the system that waits, and it still waits.
    pub fn may_install(&self) -> bool {
        self.yes == Some(System::Install)
    }
    /// The prompt just answered was a yes to keeping the system being tried.
    pub fn kept(&self) -> bool {
        self.what == Some(System::Keep) && self.answer == Some(Decision::Allow)
    }
    /// Another manifest took the place of the one asked about. True: its
    /// prompt is still up and has to go.
    pub fn replaced(&mut self) -> bool {
        let waited = self.what.is_some_and(System::waits);
        let up = self.up() && waited;
        if up {
            self.closed(false);
        } else if waited {
            self.answer = None;
        }
        self.yes = None;
        up
    }
    /// The yes was used: the next system is asked about again.
    pub fn used(&mut self) {
        self.answer = None;
        self.yes = None;
    }
    /// `by` asked to go back, and the person said yes.
    pub fn may_go_back(&self, by: &str) -> bool {
        self.what == Some(System::Back) && self.by == by && self.answer == Some(Decision::Allow)
    }
    pub fn answer(&self, by: &str) -> &'static str {
        match self.answer.filter(|_| self.by == by) {
            None => "none",
            Some(Decision::Prompt) => "pending",
            Some(Decision::Allow) => "allowed",
            Some(Decision::Deny) => "denied",
        }
    }
}

// ---- USB access ----

/// The pid Display shows the question about USB access for: no app's. Its
/// answer is only noted; Display has Storage keep it (`SCREEN_USB`).
pub const USB_PROMPT_PID: u32 = 0x7fff_fffc;

/// What `usb_install` goes by: USB access as Display says it is now, and
/// whether this phone has been set up.
#[derive(Clone, Copy, Default)]
pub struct UsbState {
    pub on: bool,
    pub pin_set: bool,
    /// /data is open.
    pub opened: bool,
    /// A Mac is paired with the agent.
    pub paired: bool,
    /// The file named is there already, and holds what is sent now.
    pub key_there: bool,
    pub same_key: bool,
}

/// Whether the cable may write `name` (mod.rs `usb_installs`). With USB
/// access off only a phone nobody has set up takes anything: each of its two
/// publishing keys, once, whole (the same one again, if the cable went before
/// the phone's answer); and the empty block that ends it, which writes
/// nothing.
pub fn usb_install(name: &str, offset: usize, len: usize, s: UsbState) -> bool {
    if s.on {
        return true;
    }
    if !matches!(name, "data/.publish-key" | "data/.publish-code") || !s.opened || s.pin_set || s.paired {
        return false;
    }
    (offset, len) == (65, 0) || (offset, len) == (0, 65) && (!s.key_there || s.same_key)
}

/// A line written to /dev/violet/sys, split into its words once (device.rs
/// `system`): the word that names the command, the two after it, and the
/// line as it came, for the commands that read the rest themselves.
#[derive(Clone, Copy)]
pub struct Command<'a> {
    pub verb: &'a str,
    pub arg: Option<&'a str>,
    pub third: Option<&'a str>,
    pub line: &'a str,
}
impl<'a> Command<'a> {
    /// None when the line has no word.
    #[inline]
    pub fn parse(line: &'a str) -> Option<Self> {
        let mut w = line.split_whitespace();
        let verb = w.next()?;
        Some(Command { verb, arg: w.next(), third: w.next(), line })
    }
    /// The words after the verb.
    #[inline]
    pub fn words(&self) -> core::str::SplitWhitespace<'a> {
        let mut w = self.line.split_whitespace();
        w.next();
        w
    }
}

/// That `may` allowed a command. Only `may` makes one, and it has no size.
pub struct Permit(());

/// The answer to a command that is in no table: refused.
pub const UNLISTED: &str = "error not allowed\n";
/// The answer to a line with no word in it.
pub const NO_WORD: &str = "error unknown command\n";

/// Reserve these commands for the phone UI, never raw USB @sys requests.
pub fn direct_usb_blocked(cmd: &Command, agent: bool) -> bool {
    match (cmd.verb, cmd.arg, cmd.third) {
        ("incident", _, _) => true,
        ("meter", Some("allow" | "revoke"), _) => true,
        ("update", Some("hand" | "manifest" | "ask" | "keep" | "back"), _) => !agent,
        ("set", Some("agent.cmd"), Some(value)) => value.split_once(':').is_some_and(|(_, verb)| matches!(verb, "offer_accept" | "offer_try")),
        _ => false,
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

/// The lowest API level a manifest says its app needs ("min-api: 2", as the
/// other lines are written; abi.rs `API_LEVEL`). 0 when it names none or the
/// line is not a number: an app that says nothing runs on any system.
pub fn manifest_min_api(text: &str) -> u32 {
    text.lines()
        .filter_map(|l| l.split('#').next().unwrap_or("").split_once(':'))
        .find(|(key, _)| key.trim() == "min-api")
        .and_then(|(_, rest)| rest.trim().parse().ok())
        .unwrap_or(0)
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
    /// The App Store from the boot image: it alone knows whose an app is.
    pub store: bool,
    /// The phone's top edge from the boot image (topedge.rs).
    pub edge: bool,
    /// USB Diagnostics' "@sys" (handset): the developer at the cable.
    pub usb: bool,
    /// Which app from the boot image it is (`own`); 0 for an installed one.
    pub own: u16,
    pub locked: bool,
    /// A prompt, the passcode pad or the lock screen is up.
    pub covered: bool,
    /// The command needs the `system` capability and the Sentinel gave it to
    /// this app (manifest.rs `sys_refused`, asked once for each command).
    pub sys: bool,
    /// It runs as Home or Settings, or is the top edge the runtime started:
    /// who turns the phone off (power.rs `power_command`).
    pub power: bool,
    /// From the boot image itself, with no layer over it (device.rs `image_store`).
    pub bare: bool,
    /// The image's WireGuard under its own name (device.rs `vpn_service`).
    pub vpn: bool,
    /// Holds `system` or `phone-data`. Asked for `storage` alone (trusted_ui.rs `ui_may`).
    pub data: bool,
}

/// Who may give a command: any of these callers (bits), and whether it is
/// refused while the phone is locked or system UI is up.
const FRONT: u16 = 1;
const SYSTEM: u16 = 2;
const OPENER: u16 = 4;
const USB: u16 = 8;
const HOME: u16 = 16;
const NOT_LOCKED: u16 = 32;
const NOT_COVERED: u16 = 64;
/// Any app from the boot image, in front or not.
const IMAGE: u16 = 128;
/// Whoever asks: the command's own conditions come after (`may`, at its end).
const ANYBODY: u16 = 256;
/// What any app may give, installed ones too, with or without words after it.
/// abi.rs `SYS_COMMANDS` are the public ones (those with a rule of their own
/// are below or in `may`); the rest are what the app library uses.
const ANYONE: &str = "api consent device get get-prefix haptic log memory multitouch notify python-fault running status time wakelock app-api";
/// Rows of (who, words), kept as the whos and one string with a line for each row: a row
/// of its own would take 24 bytes, and the Open Runtime's package window is nearly full.
macro_rules! rows {
    ($(($who:expr, $words:literal),)*) => { (&[$($who),*], concat!($($words, "\n"),*)) };
}
/// Every other command, by what it takes. One that is in no table is refused (`may`).
const RULES: (&[u16], &str) = rows![
    // `power` and `installed` are read by the phone's own applications; `meter` and `loop` measure: the cable, and the image's own bench apps.
    (IMAGE | USB, "power installed meter loop"),
    // Read by Home, Settings, the top edge, Music, the App Store; by My Violet (`diary`, with `phone-data`) and WireGuard
    // (`vpn`, with `system`): decide.rs `sys_cap`.
    (IMAGE, "audio storage store-status store-target store-fit store-artifacts store-verdicts screen-access diary vpn"),
    (USB, "frames"),
    (SYSTEM | USB, "wakelocks voice"),
    (SYSTEM, "bluetooth relay cellular wifi auto-internet consents consent-set shield shield-agent shield-local shield-mode shield-release \
        update overlay install uninstall bundle-digest support-package ui-tree twin-state twin-apps twin-prefs brightness night warm"),
    // Synthetic touches: never from an app, never onto system UI.
    (USB | NOT_COVERED, "bench"),
    // The Bluetooth host from the Mac (btlink.rs `usb`): a developer's client,
    // a system one (bonds, pairing, connections encrypted with the bonds'
    // keys), so never while the phone is locked.
    (USB | NOT_LOCKED, "bt"),
    (FRONT | OPENER | USB | NOT_LOCKED | NOT_COVERED, "open launch"),
    // `open-here`: out of a place on the page a person touches, from that page alone (and device.rs asks whether it may have Home open something).
    // `picture`: what an application of one's own looks like, for the page a person looks at (device.rs `picture_of` says whose, and for whom).
    (FRONT | NOT_LOCKED | NOT_COVERED, "open-here picture home apps"),
    (FRONT | SYSTEM | NOT_LOCKED | NOT_COVERED, "install-app"),
    (FRONT | SYSTEM, "volume sound lock"),
    (FRONT | NOT_LOCKED, "mic"),
    (HOME | NOT_LOCKED, "notifications"),
    // Agent screen-share / vision commands: never while locked or covered.
    (SYSTEM | NOT_LOCKED | NOT_COVERED, "screenshot front gesture"),
];
/// The first row with a word that fits.
#[inline(never)]
fn row((who, words): (&[u16], &str), fits: &dyn Fn(&str) -> bool) -> Option<u16> {
    words.lines().zip(who).find(|(l, _)| l.split(' ').any(fits)).map(|(_, w)| *w)
}
/// Is `word` one of `words`?
fn among(words: &str, word: &str) -> bool {
    words.split(' ').any(|w| w == word)
}

/// The image's apps that may change a setting the phone's own apps go by.
const OWN: &str = "home settings agent topedge store myviolet missions pixels maps";
/// `Caller::own` of the image's app at /apps/NAME.
pub fn own(name: &str) -> u16 {
    1 | OWN.split(' ').position(|n| n == name).map_or(0, |k| 2 << k)
}
const ANY: u16 = 1;
pub const HOME_: u16 = 2;
pub const SETTINGS: u16 = 4;
pub const AGENT: u16 = 8;
pub const EDGE: u16 = 16;
pub const STORE: u16 = 32;
const MYVIOLET: u16 = 64;
const MISSIONS: u16 = 128;
const PIXELS: u16 = 256;
const MAPS: u16 = 512;
/// `agent.*`, `fp.*` and `ui.*` steer the phone's own applications: what the
/// agent does, how the phone looks, which page opens. Only the apps named
/// here set them, each what it has a control for; the first line that fits
/// counts ('*' ends a prefix). Any app reads them.
const KEYS: (&[u16], &str) = rows![
    (HOME_ | SETTINGS | AGENT | EDGE | STORE, "agent.cmd"),
    (HOME_ | AGENT | EDGE, "agent.hold"),
    (SETTINGS | AGENT, "agent.custom_os"),
    (AGENT, "agent.*"),
    // The keyboard stands in every app: its language, and its way into Settings.
    (ANY, "fp.lang fp.rev ui.settings"),
    (HOME_ | SETTINGS | AGENT | EDGE | MYVIOLET, "ui.agent"),
    (HOME_ | STORE | MYVIOLET, "ui.store"),
    (HOME_ | SETTINGS | AGENT, "ui.update"),
    (HOME_ | AGENT, "ui.whatsnew"),
    (0, "ui.*"),
    // Whether an app may ask the agent without a question is the person's to say, in Settings.
    (SETTINGS, "fp.agentAutoApps"),
    (HOME_ | SETTINGS | MYVIOLET, "fp.names.* fp.phoneName"),
    (MYVIOLET, "fp.openSource fp.closedSource fp.mineHome"),
    (STORE, "fp.mine*"),
    (MISSIONS, "fp.missionsGithub*"),
    (HOME_ | SETTINGS | EDGE | STORE | PIXELS, "fp.icon*"),
    (SETTINGS | MAPS, "fp.mapStyle"),
    (HOME_ | SETTINGS | EDGE | STORE, "fp.*"),
];
/// Whether `key` is one of those, and `c` none of its apps.
fn not_its_key(key: &str, c: &Caller) -> bool {
    let fits = |k: &str| k.strip_suffix('*').map_or(k == key, |p| key.starts_with(p));
    row(KEYS, &fits).is_some_and(|who| who & c.own == 0)
}

#[path = "incident.rs"]
pub mod incident;
pub use incident::Incident;

pub const AUDIO_ROUTE_FILE: &str = "/data/.audio-route";

/// The existing status percentage is public. Only the visible Settings image
/// gets the more precise voltage and current measurements.
pub fn battery_detail_allowed(c: &Caller) -> bool {
    c.settings && c.front && !c.locked && !c.covered
}

/// Whether the foreground app `owner` may be shared with the paired Agent.
/// Sensitive system UI (Home, Settings, Agent, FingerID, the classic launcher,
/// and any built-in app holding privileged capabilities) is unconditionally excluded.
pub fn screen_share_target_allowed(owner: &str, image: bool, privileged_caps: bool) -> bool {
    if owner.is_empty() || matches!(owner, "apps" | "home" | "settings" | "agent" | "fingerid") {
        return false;
    }
    !(image && privileged_caps)
}

/// Phone-voice controls are owned by the existing system surfaces. Generic
/// foreground applications may share ordinary preferences but cannot start
/// microphone turns or claim the voice backend. The authorized USB path
/// calls write_setting directly after its existing access check.
/// `agent.session` names the installed app whose live session the Agent carries (docs/app-sessions.md), `-` when none:
/// only the Agent writes it, and the top edge's session tile, the power key and Power's wake-lock bound go by it.
/// `agent.surface` says whose screen shows that session (docs/app-sessions.md §5): `agent`, the Agent's purple one, or
/// `app`, the app's own. Only the Agent writes it too; the session tile opens the Agent by it.
pub fn phone_voice_setting_allowed(owner: &str, key: &str, value: &str, covered: bool) -> bool {
    if !matches!(key, "agent.hold" | "agent.voice" | "agent.session" | "agent.surface") { return true; }
    (if key == "agent.hold" { matches!(owner, "/apps/home" | "/apps/agent" | "/apps/topedge") } else { owner == "/apps/agent" })
        && phone_voice_value_allowed(key, value, covered)
}
/// An app's folder name as `agent.session` carries it: what /apps/NAME may be called.
pub fn session_name_ok(value: &str) -> bool {
    (1..=32).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b)) && value != "agent"
}
pub fn phone_voice_value_allowed(key: &str, value: &str, covered: bool) -> bool {
    match key {
        // `app`: the Agent carries an installed app's live session (docs/app-sessions.md).
        "agent.voice" => matches!(value, "ptt" | "phone-live" | "live" | "text" | "app"),
        "agent.session" => value == "-" || session_name_ok(value),
        "agent.surface" => matches!(value, "agent" | "app"),
        "agent.hold" if value == "-" => true,
        "agent.hold" => value.split_once(':').is_some_and(|(owner, action)| {
            !owner.is_empty() && match action {
                "down" => !covered,
                "send" | "cancel" => true,
                _ => false,
            }
        }),
        _ => true,
    }
}

/// Unpair is authorized as a command from Settings, never a general setting.
pub fn agent_command_setting_allowed(value: &str) -> bool {
    !value.split_once(':').is_some_and(|(_, verb)| verb == "unpair")
}

/// Who hears that application `by` changed the look: Home, so that it stands in it before it is seen again (it would come back light and
/// turn dark before one's eyes); and the application in front, to which it is as if it came to the front anew: it reads the look and draws
/// itself (the control center turns the page under it dark). Whoever changed it knows.
pub fn who_sees_the_look(by: usize, front: Option<usize>, home: Option<usize>) -> [Option<usize>; 2] {
    let not_by = |i: &usize| *i != by;
    [home.filter(not_by), front.filter(not_by).filter(|f| Some(*f) != home)]
}

/// Applications whose pages are drawn in the look the phone wears, its light or the dark. What one of them showed last in another look is not what
/// it is about to show: opened, it stands on the look's own ground until it has drawn itself anew. (It opened white in the dark, a
/// page of half of either, and turned black at the end.) Any other page is what it was.
pub fn wears_the_look(path: &str) -> bool {
    matches!(path, "/apps/settings" | "/apps/myviolet" | "/apps/store" | "/apps/missions" | "/apps/arcade")
}

/// A permit, or the answer that refuses the command. A permit says this caller may run this command: nothing after `may` asks again
/// who the caller is for the commands decided at its end. What a command does with its words is still its own.
pub fn may(cmd: &Command, c: &Caller) -> Result<Permit, &'static str> {
    let verb = cmd.verb;
    let rule = match (verb, cmd.arg) {
        // Where the agent connects: the developer or a system app only.
        ("set", Some("relay" | "stun")) => SYSTEM | USB,
        ("set", Some("agent.prefs")) => return if (c.settings && c.front && !c.locked && !c.covered) || (c.opener && !c.home && !c.edge && !c.usb) { Ok(Permit(())) } else { Err("error not allowed\n") },
        ("set", Some("agent.offer")) => return if c.opener && !c.home && !c.usb { Ok(Permit(())) } else { Err("error not allowed\n") },
        ("set", Some(key)) if key.starts_with("fp.night") => {
            let manual = matches!(key, "fp.nightLight" | "fp.nightWarm");
            return if (c.settings && c.front || c.edge && manual) && !c.usb && !c.locked && !c.covered {
                Ok(Permit(()))
            } else {
                Err("error not allowed\n")
            };
        }
        ("set", Some("fp.unlock")) => return if (c.settings && c.front && !c.locked) || c.usb { Ok(Permit(())) } else { Err("error not allowed\n") },
        // Which apps somebody made themselves (`fp.mine.ID`, for My Violet): the App Store finds it out behind Home too, and
        // says nothing else from there.
        ("set", Some(key)) if c.store && key.starts_with("fp.mine.") => return Ok(Permit(())),
        ("set", Some(key)) if !c.usb && not_its_key(key, c) => return Err("error not allowed\n"),
        ("set", _) => FRONT | SYSTEM | USB,
        // Power off (power.rs): from the app on screen, never past the lock screen.
        // (the control center's power sign, held, and its slider pulled to the end: the edge is never in front. Not on a locked phone, nor under a question of the system's)
        ("power", Some("off" | "reboot")) if c.edge => SYSTEM | NOT_LOCKED | NOT_COVERED,
        ("power", Some("off" | "sheet")) => FRONT | NOT_LOCKED,
        ("location", _) => FRONT | NOT_LOCKED | NOT_COVERED,
        // The top edge: only it says how it stands and hears what happens; only the phone's own
        // applications say something there themselves (any other notifies).
        // (the search in what is pulled down there is Home's own: over whatever is in front)
        ("radios", _) => return if c.edge && !c.usb && !c.locked && !c.covered { Ok(Permit(())) } else { Err("error not allowed\n") },
        ("home", Some("search")) if c.edge => SYSTEM | NOT_LOCKED | NOT_COVERED,
        ("top", Some("take" | "tell" | "ground" | "gives" | "calls")) => return if c.edge { Ok(Permit(())) } else { Err("error not allowed\n") },
        // What an application plays, under its own name and sign, and what was answered to it: anyone's to say of itself.
        ("top", Some("playing" | "live" | "answers")) => return Ok(Permit(())),
        // That something was copied: one word of the phone's own, from whichever application is on screen (topedge.rs; no text comes along).
        ("top", Some("copied")) => FRONT | NOT_LOCKED | NOT_COVERED,
        ("top", _) => SYSTEM,
        // Screen-share revocation is always allowed from the app in front or system/USB.
        ("screenshot", Some("display")) => SYSTEM,
        ("audio-route", _) => return if c.settings && c.front && !c.locked && !c.covered && !c.usb {
            Ok(Permit(()))
        } else {
            Err("error not allowed\n")
        },
        ("incident", _) => return if incident::allowed(c) { Ok(Permit(())) } else { Err("error not allowed\n") },
        ("python-fault", _) if c.usb => return Err("error not allowed\n"),
        ("game-trust", action) => {
            let allowed = match action {
                Some("offer" | "forget") => c.own & AGENT != 0,
                Some("status") => c.settings,
                Some("allow" | "off") => c.settings && c.front && !c.locked && !c.covered,
                _ => false,
            };
            return if allowed && !c.usb { Ok(Permit(())) } else { Err("error not allowed\n") };
        }
        ("agent-unpair", _) => return if c.settings && c.front && !c.locked && !c.covered { Ok(Permit(())) } else { Err("error not allowed\n") },
        // Home's delete confirmation is meaningful only while Home is visible.
        // Agent and Settings keep their existing capability-checked install path.
        // (Undo stands at the phone's top edge, over whatever is in front by then: it only puts back what was deleted a moment ago, in
        // Home or in Settings, and not on a locked phone)
        ("uninstall", Some("undo")) if c.home || c.settings => NOT_LOCKED | HOME | SYSTEM,
        ("install-app", Some(".undo")) => NOT_LOCKED | ANYBODY,
        ("uninstall", _) if c.home => return if c.front && !c.locked && !c.covered { Ok(Permit(())) } else { Err("error not allowed\n") },
        ("screen-access", Some("on" | "off")) => return if c.settings && c.front && !c.locked { Ok(Permit(())) } else { Err("error not allowed\n") },
        // For a live session (docs/app-sessions.md): which app is in front and whether the lock or a prompt covers it, and whether a
        // phone call is on. Asked while locked as well: the answer says so. (Bare `front` names the app only on an open phone.)
        ("front", Some("session" | "phone_call")) => SYSTEM,
        ("screen-share", Some("stop")) => FRONT | SYSTEM | USB,
        ("screen-share", _) => SYSTEM | USB,
        // The governor, the raw power hardware and suspend to RAM (powerctl.rs): the cable or a system app.
        ("power", Some("dvfs" | "hw" | "spm" | "watch" | "suspend" | "spm-firmware" | "spm-start" | "spm-park" | "spm-mcdi")) => SYSTEM | USB,
        // USB access: turned on by Display's question alone, which Settings may ask for.
        ("usb", None) => return Ok(Permit(())),
        ("usb", _) => return if c.settings && c.front && !c.usb { Ok(Permit(())) } else { Err("error not allowed\n") },
        // Anyone may ask whether a passcode is set; only Settings in front changes it.
        ("passcode", None) => return Ok(Permit(())),
        ("passcode", _) => return if c.settings && c.front { Ok(Permit(())) } else { Err("error not allowed\n") },
        // The Shield's link to the Mac (shield.rs `link_sys`): the same.
        ("shield-link", None) => ANYBODY,
        ("shield-link", _) => return if c.settings && c.front { Ok(Permit(())) } else { Err("error not allowed\n") },
        // An app says what it can do (any may); only the agent and system apps look and call.
        ("app-api", Some(what)) if among("discover call result cancel disconnect", what) => SYSTEM,
        ("wifi", None) => return Ok(Permit(())),
        // Which networks are in reach is where the phone is: as `location`, for the app a person looks at. Settings, to join one.
        ("wifi", Some(what)) if !c.settings && among("scan list", what) => FRONT | NOT_LOCKED | NOT_COVERED,
        _ if among(ANYONE, verb) => return Ok(Permit(())),
        _ => match row(RULES, &|w| w == verb) {
            Some(who) => who,
            None => return Err(UNLISTED),
        },
    };
    if rule & NOT_LOCKED != 0 && c.locked {
        return Err("error locked\n");
    }
    if rule & NOT_COVERED != 0 && c.covered {
        return Err("error busy\n");
    }
    let who = (c.front as u16) * FRONT | (c.system as u16) * SYSTEM | (c.opener as u16) * OPENER | (c.usb as u16) * USB | (c.home as u16) * HOME
        | (c.own != 0) as u16 * IMAGE | ANYBODY;
    if rule & who == 0 {
        return Err("error not allowed\n");
    }
    // What the Sentinel and the arm that runs the command ask besides (manifest.rs `sys_refused`, device.rs, power.rs), each with the
    // answer it gives there. They come last, as they did there: whoever was refused above hears what it heard before.
    const INSTALLERS: u16 = HOME_ | SETTINGS | AGENT | STORE;
    Err(match (verb, cmd.arg) {
        // The Sentinel keeps these for `system`.
        ("open" | "launch" | "vpn", _) | ("shield-link", None) if !c.sys => "error not allowed (needs system)\n",
        // Only Settings and the VPN service manage the tunnel.
        ("vpn", _) if !c.settings && !c.vpn => "error not allowed\n",
        ("power", Some("off" | "reboot")) if !c.power => "error not allowed\n",
        // The words with a dot are the installers'; My Violet deletes, takes back and clears, and no more.
        ("install-app", Some(w)) if w.starts_with('.') && c.own & (INSTALLERS | if matches!(w, ".remove" | ".undo" | ".clear") { MYVIOLET } else { 0 }) == 0 => {
            "error not allowed\n"
        }
        // To anyone else the App Store's commands are no commands, and so is `storage` with more than a name.
        ("store-target", _) if c.own & INSTALLERS == 0 => NO_WORD,
        ("store-fit" | "store-status" | "store-artifacts" | "store-verdicts", _) if !(c.store && c.bare) => NO_WORD,
        ("storage", _) if cmd.third.is_some() => NO_WORD,
        ("storage", _) if !c.data => "error not allowed (needs phone-data)\n",
        _ => return Ok(Permit(())),
    })
}

// ---- theme / ground resolution for the status band ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BandLook {
    pub studio: bool,
    pub non_classic: bool,
    pub ground: Option<u32>,
}

fn ground_step(name: &str) -> Option<usize> {
    Some(match name {
        "0" => 0,
        "50" => 1,
        "100" => 2,
        "200" => 3,
        "300" => 4,
        "400" => 5,
        "500" => 6,
        "600" => 7,
        "700" => 8,
        "800" => 9,
        "850" => 10,
        "900" => 11,
        "950" => 12,
        _ => return None,
    })
}

fn field_ground_step(theme: &str) -> Option<usize> {
    match theme {
        "studio" => Some(0),
        "plan" => Some(5),
        "navy" => Some(4),
        "internet" | "print" => Some(6),
        _ => None,
    }
}

const fn rgb_luma(c: u32) -> u32 {
    let r = (c >> 16) & 255;
    let g = (c >> 8) & 255;
    let b = c & 255;
    (r * 2126 + g * 7152 + b * 722) / 10_000
}

macro_rules! theme_entry {
    ($m:ident) => {{
        use self::tokens::theme::$m as t;
        (
            t::light::CHASSIS,
            t::light::KEY_WELL,
            t::dark::CHASSIS,
            t::dark::KEY_WELL,
            [
                t::color::STONE_0,
                t::color::STONE_50,
                t::color::STONE_100,
                t::color::STONE_200,
                t::color::STONE_300,
                t::color::STONE_400,
                t::color::STONE_500,
                t::color::STONE_600,
                t::color::STONE_700,
                t::color::STONE_800,
                t::color::STONE_850,
                t::color::STONE_900,
                t::color::STONE_950,
            ],
        )
    }};
}

fn theme_palette(name: &str) -> Option<(u32, u32, u32, u32, [u32; 13])> {
    Some(match name {
        "ivory" => theme_entry!(ivory),
        "signal" => theme_entry!(signal),
        "grey" => theme_entry!(grey),
        "paper" => theme_entry!(paper),
        "sand" => theme_entry!(sand),
        "sage" => theme_entry!(sage),
        "slate" => theme_entry!(slate),
        "concrete" => theme_entry!(concrete),
        "fog" => theme_entry!(fog),
        "ash" => theme_entry!(ash),
        "bone" => theme_entry!(bone),
        "neutral" => theme_entry!(neutral),
        "aluminium" => theme_entry!(aluminium),
        "anthracite" => theme_entry!(anthracite),
        "plan" => theme_entry!(plan),
        "navy" => theme_entry!(navy),
        "internet" => theme_entry!(internet),
        "print" => theme_entry!(print),
        "mint" => theme_entry!(mint),
        "fern" => theme_entry!(fern),
        "celadon" => theme_entry!(celadon),
        "studio" => theme_entry!(studio),
        _ => return None,
    })
}

fn theme_ground(theme: &str, dark_appearance: bool, lifted: bool, ground: Option<&str>) -> Option<u32> {
    let (light_chassis, light_key_well, dark_chassis, dark_key_well, stone) = theme_palette(theme)?;
    let g_choice = ground.and_then(ground_step);
    let step = g_choice.or_else(|| (!dark_appearance).then(|| field_ground_step(theme)).flatten());
    let g_dark = step.map_or(dark_appearance, |s| rgb_luma(stone[s]) < 120);
    let mut chassis = if g_dark { dark_chassis } else { light_chassis };
    if lifted && dark_appearance {
        chassis = if g_dark { dark_key_well } else { light_key_well };
    }
    if let Some(s) = step {
        if !(lifted && dark_appearance) {
            chassis = stone[s];
        }
    }
    Some(0xff00_0000 | chassis)
}

/// Resolve Studio form, non-classic flag, and expected theme ground (`0xffRRGGBB`) from stored
/// `fp.*` preferences (`form`, `theme`, `appearance`, `ground`, `box`, `depth`), matching
/// `apps/lib/violet/src/faceplate/look.rs` (`Look::of` / `FIELD`).
#[allow(clippy::too_many_arguments)]
pub fn resolve_band_look(
    form: Option<&str>,
    theme: Option<&str>,
    appearance: Option<&str>,
    ground: Option<&str>,
    boxes: Option<&str>,
    depth: Option<&str>,
    default_studio: bool,
) -> BandLook {
    fn clean(s: Option<&str>) -> Option<&str> {
        s.map(str::trim).filter(|v| !v.is_empty())
    }
    let (form, theme, appearance, ground, boxes, depth) =
        (clean(form), clean(theme), clean(appearance), clean(ground), clean(boxes), clean(depth));
    let studio = form.map_or(default_studio, |v| v == "studio");
    let dark_appearance = appearance == Some("dark");
    let lifted = depth == Some("lifted");
    let classic = !studio
        && !dark_appearance
        && !lifted
        && matches!(theme, None | Some("ivory"))
        && matches!(ground, None | Some("100"))
        && matches!(boxes, None | Some("0"));
    if theme.is_none() && appearance.is_none() && ground.is_none() && depth.is_none() {
        return BandLook { studio, non_classic: !classic, ground: None };
    }
    let resolved_ground = theme_ground(theme.unwrap_or("ivory"), dark_appearance, lifted, ground);
    BandLook { studio, non_classic: !classic, ground: resolved_ground }
}

/// Choose the optional theme ground sent to Display in `SCREEN_SYNC`. Untouched classic builds
/// omit `SYNC_HAS_GROUND` over non-Home apps so tests expecting `ui::BAND_BG` keep passing,
/// while Home itself and any Studio, dark, or non-classic theme send the active ground.
pub const fn select_sync_ground(home_front: bool, non_classic: bool, active_ground: Option<u32>) -> Option<u32> {
    if home_front || non_classic {
        active_ground
    } else {
        None
    }
}
