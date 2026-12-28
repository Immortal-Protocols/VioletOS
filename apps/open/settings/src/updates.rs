//! Settings › Updates: fetch a signed system update feed or bundle over HTTPS
//! and stage it in the phone's other boot slot.
//!
//! A bundle (tools/ota_bundle.py) is a 512-byte signed manifest and the system
//! image. A signed feed JSON (tools/ota_feed.py) carries the bundle's 128-byte
//! signed `VOT1` manifest inline (`manifest_hex`) and its HTTPS `bundle_url`.
//! Settings sends the manifest first and the supervisor checks it (signature,
//! this phone's target/layout, not older than the running system) before any
//! of the image is downloaded; then each 64 KiB goes to the inactive slot
//! through the Open Runtime's `update` commands (runtime/open/update.rs),
//! Storage reads it all back and hashes it, and the supervisor switches the
//! slot only if that read-back digest is the signed one. Settings itself
//! decides nothing: a bundle it got wrong is refused. The next start tries the
//! new system; it is kept once it has run healthy, and otherwise the phone
//! goes back to this one by itself.
//!
//! A system the phone's owner built on a Mac (the Agent installs it) runs in the same two slots.
//! While it does, the page says so, goes back to the system before it when that is still whole in
//! the other slot (violet::previous), and installs the official system over it: the same version
//! is then not up to date.
//!
//! A system that is only being tried goes back at the next restart. The page then has no updates,
//! only whether to keep it or to go back now (violet::previous).
//!
//! The server is set when the image is built (VIOLET_UPDATE_URL); a build
//! without one says so.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use violet::device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};
use violet::faceplate::{
    self as fp,
    parts::{self, Row, Tone, FULL},
    tokens::{layout, space},
    Typography,
};
use violet::{Canvas, Fonts};

use super::{before, stack::Stack, studio};

/// What it looks like in Studio.
mod page;

pub const URL: Option<&str> = option_env!("VIOLET_UPDATE_URL");
const PIECE: usize = 64 << 10;
const HASH_STEP: u32 = 2048;
/// How often the open page looks again which system runs, until that is settled.
const LOOK_EVERY: std::time::Duration = std::time::Duration::from_secs(3);
/// Settings' own file, which no other app can write or read (runtime/open/update.rs `staging`).
const STAGING: &str = "/data/settings.ota-staging";
const INTERRUPTED_MSG: &str = "The download was interrupted. Tap Download and install to try again.";
const CLOCK_HINT_MSG: &str = "Couldn't verify the update server: the phone's clock is not set yet. Wait for Wi-Fi time sync and try again.";

#[derive(Clone, Debug, PartialEq)]
pub enum Phase {
    Idle,
    Checking,
    Downloading { done: u64, total: u64 },
    Verifying { done: u32, total: u32 },
    /// Already running the latest signed version advertised by the feed.
    UpToDate(u32),
    /// The feed has a newer one, and how large it is (bytes). Nothing of it was fetched.
    Found(u32, u64),
    /// Staged: the next start runs this version.
    Ready(u32),
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Staged(u32),
    UpToDate(u32),
}

/// What the supervisor's refusal codes mean (supervisor.c, ota_request).
pub fn refusal(code: u32) -> &'static str {
    match code {
        1 => "The update is damaged",
        2 => "The update is for another kind of phone",
        3 => "The update is not signed by a key this phone trusts",
        4 => "The update's signature is not valid",
        5 => "The update is older than this system",
        6 => "The update does not fit this phone",
        7 => "The downloaded system does not match its signature",
        8 => "Storage could not stage the update",
        10 => "The update was not allowed on the phone",
        _ => "The phone could not switch to the update",
    }
}

const TRYING: &str = "This system is here until you restart. Keep it or restart first, then update";
/// Why "update manifest" was refused.
fn not_staged(answer: &str) -> String {
    if answer == violet::TOUCH_THE_PHONE { violet::A_HAND.into() } else { refusal(8).into() }
}

const ON_TRIAL: &str = "Finish starting this system first: it can be updated once it has run without trouble for a moment";

/// Where the bundle comes from: the download, or a test's bytes.
pub trait Source {
    fn length(&self) -> u64;
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize>;
}
impl Source for crate::fetch::Download {
    fn length(&self) -> u64 {
        self.length
    }
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        crate::fetch::Download::read(self, buf)
    }
}

/// True when `url` points to a feed JSON rather than directly to a `.vota` bundle.
pub fn is_feed_url(url: &str) -> bool {
    match crate::fetch::split(url) {
        Ok((_, _, path)) => {
            let clean = path.split('?').next().unwrap_or(path);
            !clean.ends_with(".vota")
        }
        Err(_) => !url.ends_with(".vota"),
    }
}

/// Parsed signed update feed (tools/ota_feed.py schema 1).
#[derive(Clone, Debug, PartialEq)]
pub struct Feed {
    pub board: String,
    pub version: u32,
    pub bundle_url: String,
    pub bundle_size: u64,
    pub manifest: [u8; 512],
}

fn unhex_exact(s: &str, out: &mut [u8]) -> bool {
    if s.len() != out.len() * 2 {
        return false;
    }
    for (i, slot) in out.iter_mut().enumerate() {
        let Some(pair) = s.get(i * 2..i * 2 + 2) else { return false };
        let Ok(v) = u8::from_str_radix(pair, 16) else { return false };
        *slot = v;
    }
    true
}

fn skip_ws(b: &[u8], i: &mut usize) {
    while *i < b.len() && matches!(b[*i], b' ' | b'\t' | b'\r' | b'\n') {
        *i += 1;
    }
}

fn parse_json_str(b: &[u8], i: &mut usize) -> Option<String> {
    if b.get(*i) != Some(&b'"') {
        return None;
    }
    *i += 1;
    let mut out = String::new();
    while *i < b.len() {
        let c = b[*i];
        *i += 1;
        match c {
            b'"' => return Some(out),
            b'\\' => {
                let esc = *b.get(*i)?;
                *i += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    _ => return None,
                }
            }
            0x20..=0x7e => out.push(c as char),
            _ => return None,
        }
    }
    None
}

fn parse_json_u64(b: &[u8], i: &mut usize) -> Option<u64> {
    let start = *i;
    while *i < b.len() && b[*i].is_ascii_digit() {
        *i += 1;
    }
    if *i == start {
        return None;
    }
    core::str::from_utf8(&b[start..*i]).ok()?.parse().ok()
}

/// Parse and structurally validate a schema-1 update feed JSON document.
/// Cryptographic verification of `manifest` is performed by the supervisor.
pub fn parse_feed(bytes: &[u8]) -> Result<Feed, String> {
    let mut i = 0usize;
    skip_ws(bytes, &mut i);
    if bytes.get(i) != Some(&b'{') {
        return Err("The update feed is malformed".into());
    }
    i += 1;
    let mut schema: Option<u64> = None;
    let mut board: Option<String> = None;
    let mut version: Option<u64> = None;
    let mut bundle_url: Option<String> = None;
    let mut bundle_size: Option<u64> = None;
    let mut manifest_hex: Option<String> = None;

    skip_ws(bytes, &mut i);
    if bytes.get(i) == Some(&b'}') {
        return Err("The update feed is malformed".into());
    }
    loop {
        skip_ws(bytes, &mut i);
        let key = parse_json_str(bytes, &mut i).ok_or_else(|| "The update feed is malformed".to_string())?;
        skip_ws(bytes, &mut i);
        if bytes.get(i) != Some(&b':') {
            return Err("The update feed is malformed".into());
        }
        i += 1;
        skip_ws(bytes, &mut i);
        match key.as_str() {
            "schema" => schema = Some(parse_json_u64(bytes, &mut i).ok_or("The update feed is malformed")?),
            "version" => version = Some(parse_json_u64(bytes, &mut i).ok_or("The update feed is malformed")?),
            "bundle_size" => bundle_size = Some(parse_json_u64(bytes, &mut i).ok_or("The update feed is malformed")?),
            "board" => board = Some(parse_json_str(bytes, &mut i).ok_or("The update feed is malformed")?),
            "bundle_url" => bundle_url = Some(parse_json_str(bytes, &mut i).ok_or("The update feed is malformed")?),
            "manifest_hex" => manifest_hex = Some(parse_json_str(bytes, &mut i).ok_or("The update feed is malformed")?),
            _ => {
                // Skip other flat string/number fields (e.g. bundle_sha256).
                if bytes.get(i) == Some(&b'"') {
                    let _ = parse_json_str(bytes, &mut i).ok_or("The update feed is malformed")?;
                } else {
                    let _ = parse_json_u64(bytes, &mut i).ok_or("The update feed is malformed")?;
                }
            }
        }
        skip_ws(bytes, &mut i);
        match bytes.get(i) {
            Some(&b',') => i += 1,
            Some(&b'}') => {
                i += 1;
                break;
            }
            _ => return Err("The update feed is malformed".into()),
        }
    }
    skip_ws(bytes, &mut i);
    if i != bytes.len() {
        return Err("The update feed is malformed".into());
    }
    if schema != Some(1) {
        return Err("The update feed version is not supported".into());
    }
    let board = board.filter(|b| !b.is_empty()).ok_or("The update feed is malformed")?;
    let version: u32 = version.and_then(|v| u32::try_from(v).ok()).filter(|&v| v > 0).ok_or("The update feed is malformed")?;
    let bundle_url = bundle_url.ok_or("The update feed is malformed")?;
    crate::fetch::split(&bundle_url).map_err(|_| "The update feed URL must use HTTPS".to_string())?;
    let bundle_size = bundle_size.ok_or("The update feed is malformed")?;
    if bundle_size > crate::fetch::MAX_BUNDLE {
        return Err("The update does not fit this phone".into());
    }
    let manifest_hex = manifest_hex.ok_or("The update feed is malformed")?;
    let mut manifest = [0u8; 512];
    if !unhex_exact(&manifest_hex, &mut manifest[..128]) || &manifest[..4] != b"VOT1" {
        return Err("The update is damaged".into());
    }
    let m_version = u32::from_le_bytes([manifest[8], manifest[9], manifest[10], manifest[11]]);
    let image_len = u32::from_le_bytes([manifest[20], manifest[21], manifest[22], manifest[23]]);
    if m_version != version || image_len == 0 {
        return Err("The update is damaged".into());
    }
    let sectors = image_len.div_ceil(512);
    if bundle_size != 512 + 512 * u64::from(sectors) {
        return Err("The update is damaged".into());
    }
    Ok(Feed { board, version, bundle_url, bundle_size, manifest })
}

fn field(answer: &str, key: &str) -> Option<u32> {
    violet::fields(answer).get(key).and_then(|v| v.parse().ok())
}

pub fn format_download_error(err: &std::io::Error, clock_set: bool) -> String {
    if crate::fetch::is_tls_time_error(err) && !clock_set {
        return CLOCK_HINT_MSG.into();
    }
    if err.kind() == std::io::ErrorKind::UnexpectedEof {
        return INTERRUPTED_MSG.into();
    }
    format!("Couldn't download: {err}")
}

/// Loop reads from `src` until `want` bytes have been collected, so short TLS
/// records never trigger false sector-alignment or cut-off errors.
fn read_exact_chunk(src: &mut dyn Source, buf: &mut [u8], want: usize) -> Result<usize, String> {
    let mut got = 0usize;
    while got < want {
        let n = src.read(&mut buf[got..want]).map_err(|e| {
            if e.kind() == std::io::ErrorKind::UnexpectedEof {
                INTERRUPTED_MSG.to_string()
            } else {
                format!("Download failed: {e}")
            }
        })?;
        if n == 0 {
            return Err(INTERRUPTED_MSG.into());
        }
        got += n;
    }
    Ok(got)
}

// A zero capacity does not identify the cause. Storage also returns it when
// its disk cannot open, the running image cannot be matched, or target firmware
// validation fails. Do not claim that a physical slot is missing.
const UPDATE_STORAGE_UNAVAILABLE: &str =
    "Update storage unavailable. Connect to a Mac for repair";

fn check_slot_ready(sys: &mut dyn FnMut(&str) -> String) -> Result<u32, String> {
    let info = sys("update info");
    let slot = field(&info, "slot").unwrap_or(0);
    if slot < 2 {
        return Err(UPDATE_STORAGE_UNAVAILABLE.into());
    }
    // While this system is itself a trial, the other slot is the only one
    // known to start: Storage refuses to touch it.
    if violet::previous::trying(&info).is_some() {
        return Err(TRYING.into());
    }
    if field(&info, "trial") != Some(0) {
        return Err(ON_TRIAL.into());
    }
    Ok(slot)
}

fn stream_hash_and_apply(
    src: &mut dyn Source,
    sectors: u32,
    sys: &mut dyn FnMut(&str) -> String,
    stage: &mut dyn FnMut(&[u8]) -> std::io::Result<()>,
    progress: &mut dyn FnMut(Phase),
) -> Result<u32, String> {
    let mut piece = vec![0u8; PIECE];
    let mut sector = 0u32;
    let total_bytes = 512 * u64::from(sectors);
    while sector < sectors {
        progress(Phase::Downloading { done: 512 * u64::from(sector), total: total_bytes });
        let want = PIECE.min((sectors - sector) as usize * 512);
        let n = read_exact_chunk(src, &mut piece, want)?;
        if n == 0 || n % 512 != 0 {
            return Err(INTERRUPTED_MSG.into());
        }
        stage(&piece[..n]).map_err(|e| format!("Couldn't stage: {e}"))?;
        if !sys(&format!("update write {sector}")).starts_with("ok") {
            return Err(refusal(8).into());
        }
        sector += (n / 512) as u32;
    }
    let mut hashed = 0;
    while hashed < sectors {
        progress(Phase::Verifying { done: hashed, total: sectors });
        let n = (sectors - hashed).min(HASH_STEP);
        let answer = sys(&format!("update hash {hashed} {n}"));
        if answer.strip_prefix("ok ").and_then(|v| v.trim().parse::<u32>().ok()) != Some(hashed + n) {
            return Err(refusal(8).into());
        }
        hashed += n;
    }
    let applied = sys("update apply");
    if !applied.starts_with("ok") {
        return Err(refusal(field(&applied, "refused").unwrap_or(9)).into());
    }
    Ok(field(&applied, "version").unwrap_or(0))
}

/// Direct `.vota` bundle install: `sys` is /dev/violet/sys, `stage` writes the
/// next piece where the runtime takes it from. Returns the staged version.
pub fn install(
    src: &mut dyn Source,
    sys: &mut dyn FnMut(&str) -> String,
    stage: &mut dyn FnMut(&[u8]) -> std::io::Result<()>,
    progress: &mut dyn FnMut(Phase),
) -> Result<u32, String> {
    let slot = check_slot_ready(sys)?;
    if src.length() < 1024 {
        return Err("The update is damaged".into());
    }
    let mut manifest = [0u8; 512];
    read_exact_chunk(src, &mut manifest, 512).map_err(|_| "The update is damaged".to_string())?;
    let image_len = u32::from_le_bytes([manifest[20], manifest[21], manifest[22], manifest[23]]);
    let sectors = image_len.div_ceil(512);
    if image_len == 0 || src.length() != 512 + 512 * u64::from(sectors) || sectors + 1 > slot {
        return Err("The update does not fit this phone".into());
    }
    // The supervisor checks the manifest before anything else is fetched.
    stage(&manifest).map_err(|e| format!("Couldn't stage: {e}"))?;
    let held = sys("update manifest");
    if !held.starts_with("ok") {
        return Err(not_staged(&held));
    }
    let checked = sys("update check");
    if !checked.starts_with("ok") {
        return Err(refusal(field(&checked, "refused").unwrap_or(8)).into());
    }
    stream_hash_and_apply(src, sectors, sys, stage, progress)
}

/// Signed feed install: parse `feed_bytes`, verify its `VOT1` manifest through
/// the supervisor BEFORE downloading the bundle, return `Outcome::UpToDate` if
/// already running that version, otherwise stream `feed.bundle_url` and assert
/// its leading 512-byte manifest matches the verified feed manifest. `over_the_macs`: the running
/// system is not the official one of that version, so it is installed all the same.
pub fn install_from_feed<S: Source>(
    feed_bytes: &[u8],
    over_the_macs: bool,
    open_bundle: &mut dyn FnMut(&str) -> Result<S, String>,
    sys: &mut dyn FnMut(&str) -> String,
    stage: &mut dyn FnMut(&[u8]) -> std::io::Result<()>,
    progress: &mut dyn FnMut(Phase),
) -> Result<Outcome, String> {
    let slot = check_slot_ready(sys)?;
    let feed = parse_feed(feed_bytes)?;
    let image_len = u32::from_le_bytes([feed.manifest[20], feed.manifest[21], feed.manifest[22], feed.manifest[23]]);
    let sectors = image_len.div_ceil(512);
    if sectors + 1 > slot {
        return Err("The update does not fit this phone".into());
    }
    // Supervisor cryptographically verifies the feed's VOT1 manifest before any bundle download.
    stage(&feed.manifest).map_err(|e| format!("Couldn't stage: {e}"))?;
    let held = sys("update manifest");
    if !held.starts_with("ok") {
        return Err(not_staged(&held));
    }
    let checked = sys("update check");
    if !checked.starts_with("ok") {
        return Err(refusal(field(&checked, "refused").unwrap_or(8)).into());
    }
    if let Some(running) = field(&checked, "system") {
        if feed.version == running && !over_the_macs {
            return Ok(Outcome::UpToDate(running));
        }
    }
    let mut src = open_bundle(&feed.bundle_url)?;
    if src.length() != feed.bundle_size {
        return Err("The downloaded system does not match the update feed".into());
    }
    let mut stream_manifest = [0u8; 512];
    read_exact_chunk(&mut src, &mut stream_manifest, 512)?;
    if stream_manifest != feed.manifest {
        return Err("The downloaded system does not match its signature".into());
    }
    let v = stream_hash_and_apply(&mut src, sectors, sys, stage, progress)?;
    Ok(Outcome::Staged(v))
}

/// What a look at the feed comes to, without fetching the system it names: a newer version than the one that runs, or the same over
/// a build of the Mac's.
fn judge(feed: &Feed, running: Option<u32>, over_the_macs: bool) -> Phase {
    match running {
        Some(runs) if feed.version < runs || feed.version == runs && !over_the_macs => Phase::UpToDate(runs),
        _ => Phase::Found(feed.version, feed.bundle_size),
    }
}

/// Run an update session with wakelock protection and guaranteed staging cleanup
/// on every Ok or Err exit path.
#[allow(clippy::too_many_arguments)]
pub fn run_update<S: Source>(
    url: &str,
    over_the_macs: bool,
    fetch_feed: &mut dyn FnMut(&str) -> Result<Vec<u8>, String>,
    open_bundle: &mut dyn FnMut(&str) -> Result<S, String>,
    sys: &mut dyn FnMut(&str) -> String,
    stage: &mut dyn FnMut(&[u8]) -> std::io::Result<()>,
    cleanup: &mut dyn FnMut(),
    progress: &mut dyn FnMut(Phase),
) -> Result<Outcome, String> {
    cleanup();
    let _ = sys("wakelock 1");
    let result = if is_feed_url(url) {
        match fetch_feed(url) {
            Ok(bytes) => install_from_feed(&bytes, over_the_macs, open_bundle, sys, stage, progress),
            Err(e) => Err(e),
        }
    } else {
        match open_bundle(url) {
            Ok(mut src) => install(&mut src, sys, stage, progress).map(Outcome::Staged),
            Err(e) => Err(e),
        }
    };
    cleanup();
    let _ = sys("wakelock 0");
    result
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomBuild {
    pub mac_name: String,
    pub title: String,
    /// A whole system in this boot slot (`a` or `b`), not apps over the system's own.
    pub slot: Option<String>,
    /// The system in the other slot came from the Mac too.
    pub before: bool,
}

impl CustomBuild {
    pub fn parse_setting(raw: &str) -> Option<Self> {
        let s = raw.trim();
        if s.is_empty() || s == "-" || s.starts_with("error") {
            return None;
        }
        let mut parts = s.split('|');
        let mac = parts.next()?.trim().replace('~', " ");
        let title = parts.next().unwrap_or("Personal build").trim().replace('~', " ");
        if mac.is_empty() || mac == "-" {
            return None;
        }
        let slot = parts.next().map(str::to_string);
        Some(Self {
            slot,
            before: parts.next() == Some("mac"),
            mac_name: mac,
            title: if title.is_empty() || title == "-" { "Personal build".into() } else { title },
        })
    }

    /// What the Agent says of it (its own files are not Settings' to read): a whole system only
    /// while its slot is the one that runs.
    fn read(sys: &mut dyn FnMut(&str) -> String, running: Option<&str>) -> Option<Self> {
        Self::parse_setting(&sys("get agent.custom_os")).filter(|b| b.slot.is_none() || b.slot.as_deref() == running)
    }

    pub fn whole(&self) -> bool {
        self.slot.is_some()
    }

    fn heading(&self) -> String {
        format!("{} build from {}", if self.whole() { "Your" } else { "Custom" }, self.mac_name)
    }
}

/// What can be done on this page about the Mac's build, or about one that is being tried.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MacKey {
    /// Keep the one being tried.
    Keep,
    /// Leave that one: the next start is the system from before.
    Restart,
    /// To the system in the other boot slot.
    GoBack,
    /// Take the Mac's apps off, or install the official system over the Mac's.
    Official,
}

impl MacKey {
    /// Its word. `before`: the system to go back to is the Mac's too.
    fn word(self, before: bool) -> &'static str {
        match self {
            MacKey::Keep => "Keep this system",
            MacKey::Restart => "Go back now",
            MacKey::GoBack if before => "Go back to your previous build",
            MacKey::GoBack => "Go back to the previous system",
            MacKey::Official => "Return to official VioletOS",
        }
    }
}

/// What the page says of a key that a computer tapped. `None` is the key for an update, which says
/// it itself; the others are named, for it is said beside them.
fn tapped_lines(key: Option<MacKey>) -> (&'static str, &'static str) {
    let (this, again) = violet::A_HAND_LINES;
    let first = match key {
        Some(MacKey::Keep) => "A computer tapped Keep",
        Some(MacKey::Restart) => "A computer tapped Go back now",
        Some(MacKey::GoBack) => "A computer tapped Go back",
        Some(MacKey::Official) | None => this,
    };
    (first, again)
}

/// Why an update has to wait for what the Agent is doing (`agent.offer`): both write the same slot.
fn the_mac_first(offer: &str) -> Option<&'static str> {
    let mut words = offer.split('|');
    match (words.next()?, words.next()?) {
        ("os", "approving" | "installing" | "verifying") => Some("Your Mac\u{2019}s build is being installed. Try again after that"),
        ("os", "restart_ready") => Some("Restart the phone first: your Mac\u{2019}s build is ready to start"),
        _ => None,
    }
}

/// Take the Mac's apps off the system they cover, and have the Agent forget them and tell the Mac.
fn revert_overlays(sys: &mut dyn FnMut(&str) -> String, seq: u32) -> Result<(), String> {
    let answer = sys("overlay revert-all");
    if !answer.starts_with("ok") {
        return Err(answer);
    }
    sys("set agent.custom_os -");
    // (the Agent does a command once: the process's number keeps one from a later Settings new)
    sys(&format!("set agent.cmd {}-{seq}:revert_custom_os", std::process::id()));
    Ok(())
}

pub struct App {
    pub exit: bool,
    phase: Arc<Mutex<Phase>>,
    /// The running system's version, once the supervisor has said.
    system: Option<u32>,
    /// Which slot runs ("Running from slot A", or that update storage is unavailable), and whether
    /// it is still on trial.
    slot: String,
    trial: bool,
    /// It is only being tried (`violet::previous::trying`): Some(true) once it can be kept.
    trying: Option<bool>,
    pressed: bool,
    mac_pressed: Option<MacKey>,
    back: bool,
    /// Active personal Mac build (overlay or custom OS), kept strictly separate from Official VioletOS.
    custom_build: Option<CustomBuild>,
    /// The system from before is whole in the other slot (`violet::previous`).
    can_back: bool,
    /// When `look` last ran.
    looked: std::time::Instant,
    /// Display asks whether to go back, or to keep this one: nothing else is started meanwhile.
    leaving: Arc<AtomicBool>,
    /// The key that was refused because a computer tapped it (`tapped_lines`), and until when.
    tapped: Arc<Mutex<Option<(Option<MacKey>, std::time::Instant)>>>,
    cmd_seq: u32,
    /// How far its two keys have gone down: on the spring `press`, not in one frame. 0 the
    /// back key, 1 Download and install.
    presses: parts::Presses,
    fonts: Typography,
    /// Its page in Studio.
    pub pages: Stack,
    /// The newest version the phone was told of (Home looks for it), what the Mac installs now, and the phone as it is put together
    /// meanwhile, with when that was brought on last.
    newest: Option<u32>,
    offer: Option<page::Offer>,
    made: std::cell::OnceCell<std::rc::Rc<std::cell::RefCell<violet::faceplate::made::Made>>>,
    grew: std::time::Instant,
    /// Which version is installed, that it is being installed (and not only looked for), and that "Install and restart" was said:
    /// once it is there, and this page is still looked at, the phone restarts.
    target: Option<u32>,
    installs: bool,
    then_restart: bool,
    /// What the question on the page is about, when others were heard last, and what the page showed then.
    asked: Option<page::Act>,
    heard_at: std::time::Instant,
    shown: Option<(Phase, Option<page::Offer>, Option<u32>, Option<Option<MacKey>>)>,
}

impl App {
    pub fn new() -> App {
        App {
            exit: false,
            phase: Arc::new(Mutex::new(Phase::Idle)),
            system: None,
            slot: String::new(),
            trial: false,
            trying: None,
            pressed: false,
            mac_pressed: None,
            back: false,
            custom_build: None,
            can_back: false,
            looked: std::time::Instant::now(),
            leaving: Arc::default(),
            tapped: Arc::default(),
            cmd_seq: 0,
            presses: parts::Presses::default(),
            fonts: Typography::load(),
            pages: Stack::new(),
            newest: None,
            offer: None,
            made: Default::default(),
            grew: std::time::Instant::now(),
            target: None,
            installs: false,
            then_restart: false,
            asked: None,
            heard_at: std::time::Instant::now(),
            shown: None,
        }
    }
    /// An update is staged: the next start runs it.
    pub fn ready(&self) -> bool {
        matches!(self.phase(), Phase::Ready(_))
    }
    fn phase(&self) -> Phase {
        self.phase.lock().unwrap().clone()
    }
    fn busy(&self) -> bool {
        matches!(self.phase(), Phase::Checking | Phase::Downloading { .. } | Phase::Verifying { .. })
    }
    pub fn enter(&mut self) {
        self.exit = false;
        self.pressed = false;
        self.mac_pressed = None;
        // (the page is seen anew: a key held as it went is at rest)
        self.presses.clear();
        self.look(&mut |line| violet::sys(line));
        self.pages = Stack::new();
        (self.then_restart, self.asked, self.shown) = (false, None, None);
        self.newest = violet::sys("get top.update").trim().parse().ok();
        self.offer = page::Offer::read(&violet::sys("get agent.offer"));
        // A check with no update staged still says which version runs.
        self.system = field(&violet::sys("update check"), "system");
        println!("settings: updates, system={:?} {} custom={:?}", self.system, self.slot, self.custom_build);
    }
    /// Which system runs, whose it is, and whether there is one to go back to.
    fn look(&mut self, sys: &mut dyn FnMut(&str) -> String) {
        self.looked = std::time::Instant::now();
        let info = sys("update info");
        let fields = violet::fields(&info);
        // (a read that failed later takes back nothing: the slot stays the same until a restart)
        if fields.get("running").is_none() && self.slot.starts_with("Running") {
            return;
        }
        self.slot = match (fields.get("slot").map(String::as_str), fields.get("running")) {
            (Some("0") | None, _) => "Update storage unavailable".into(),
            (_, Some(r)) => format!("Running from slot {}", r.to_uppercase()),
            _ => String::new(),
        };
        self.trial = fields.get("trial").map(String::as_str) == Some("1");
        let trying = violet::previous::trying(&info);
        // (kept, here or on Home: that it could not be kept before is no word about an update)
        if self.trying.is_some() && trying.is_none() {
            let mut phase = self.phase.lock().unwrap();
            if matches!(*phase, Phase::Failed(_)) {
                *phase = Phase::Idle;
            }
            *self.tapped.lock().unwrap() = None;
        }
        self.trying = trying;
        // (a system being tried has nothing to take off or to install over it yet)
        self.custom_build = if self.trying.is_some() { None } else { CustomBuild::read(sys, fields.get("running").map(String::as_str)) };
        self.can_back = self.whole() && sys("update can-back") == "ok yes";
    }
    /// The page is open: a system on trial turns into one that is kept, and only then does the
    /// Agent say it is the Mac's. Looked at again until both are known.
    pub fn tick(&mut self) -> bool {
        if self.looked.elapsed() >= LOOK_EVERY && !self.animating() && self.unsettled() {
            self.look(&mut |line| violet::sys(line));
        }
        studio::on() && self.tick_studio()
    }
    fn unsettled(&self) -> bool {
        self.trial || !self.whole()
    }
    /// The phone runs a whole system from the Mac.
    fn whole(&self) -> bool {
        self.custom_build.as_ref().is_some_and(CustomBuild::whole)
    }
    pub fn animating(&self) -> bool {
        self.busy() || self.leaving.load(Ordering::Relaxed)
    }
    /// A key on its way down or back: it needs every frame until it rests.
    pub fn moving(&self) -> bool {
        self.presses.moving() || studio::on() && self.pages.moving()
    }
    /// Asked as a key is tapped: the last touch did not come from a computer on the cable. Else
    /// the page says so until a hand's tap counts again, or one taps.
    fn by_hand(&self, key: Option<MacKey>) -> bool {
        self.heard(key, &violet::sys("update hand"))
    }
    fn heard(&self, key: Option<MacKey>, answer: &str) -> bool {
        let by_hand = answer != violet::TOUCH_THE_PHONE;
        *self.tapped.lock().unwrap() = (!by_hand).then(|| (key, std::time::Instant::now() + violet::hand_wait()));
        by_hand
    }
    /// The key a computer tapped, while the system refuses it.
    fn tapped(&self) -> Option<Option<MacKey>> {
        self.tapped.lock().unwrap().filter(|(_, until)| std::time::Instant::now() < *until).map(|(key, _)| key)
    }
    /// Is there a newer one? The feed is read, and nothing else.
    pub fn check(&mut self) {
        let Some(url) = URL else { return };
        if !is_feed_url(url) {
            return self.start();
        }
        if self.animating() || self.trying.is_some() {
            return;
        }
        *self.phase.lock().unwrap() = Phase::Checking;
        let (phase, running, over_the_macs) = (self.phase.clone(), self.system, self.whole());
        std::thread::spawn(move || {
            let clock_set = violet::time::network_time().is_some();
            let found = crate::fetch::fetch_small(url).map_err(|e| format_download_error(&e, clock_set)).and_then(|bytes| parse_feed(&bytes));
            let to = found.map_or_else(Phase::Failed, |feed| judge(&feed, running, over_the_macs));
            println!("settings: looked for an update: {to:?}");
            *phase.lock().unwrap() = to;
        });
    }

    pub fn start(&mut self) {
        let Some(url) = URL else { return };
        if self.animating() || self.trying.is_some() {
            return;
        }
        // (asked now: the feed is fetched first, and that takes its time)
        if !self.by_hand(None) {
            return;
        }
        if let Some(why) = the_mac_first(&violet::sys("get agent.offer")) {
            *self.phase.lock().unwrap() = Phase::Failed(why.into());
            return;
        }
        let over_the_macs = self.whole();
        *self.phase.lock().unwrap() = Phase::Checking;
        let _ = violet::sys("set ui.update dl|0|0");
        let (phase, tapped) = (self.phase.clone(), self.tapped.clone());
        let last_pct = std::sync::atomic::AtomicU8::new(255);
        std::thread::spawn(move || {
            println!("settings: update from {url}");
            let set = |p: Phase| {
                match &p {
                    Phase::Downloading { done, total } => {
                        let pct = ((*done * 80) / (*total).max(1)).min(80) as u8;
                        if last_pct.swap(pct, std::sync::atomic::Ordering::Relaxed) != pct {
                            let _ = violet::sys(&format!("set ui.update dl|0|{pct}"));
                        }
                    }
                    Phase::Verifying { done, total } => {
                        let pct = (80 + (u64::from(*done) * 20) / u64::from(*total).max(1)).min(99) as u8;
                        if last_pct.swap(pct, std::sync::atomic::Ordering::Relaxed) != pct {
                            let _ = violet::sys(&format!("set ui.update ver|0|{pct}"));
                        }
                    }
                    Phase::Ready(v) => {
                        // (Home shows one no newer than this system only when told it is meant)
                        let _ = violet::sys(&format!("set ui.update ready|{v}{}", if over_the_macs { "|again" } else { "" }));
                    }
                    Phase::Idle | Phase::UpToDate(_) | Phase::Failed(_) | Phase::Found(..) => {
                        let _ = violet::sys("set ui.update -");
                    }
                    _ => {}
                }
                *phase.lock().unwrap() = p;
            };
            let clock_set = || violet::time::network_time().is_some();
            let result = run_update(
                url,
                over_the_macs,
                &mut |u| crate::fetch::fetch_small(u).map_err(|e| format_download_error(&e, clock_set())),
                &mut |u| crate::fetch::Download::open(u).map_err(|e| format_download_error(&e, clock_set())),
                &mut |line| violet::sys(line),
                &mut |bytes| std::fs::write(STAGING, bytes),
                &mut || {
                    let _ = std::fs::remove_file(STAGING);
                },
                &mut |p| set(p),
            );
            match result {
                Ok(Outcome::Staged(v)) => {
                    println!("settings: update staged version={v}");
                    set(Phase::Ready(v));
                    // the update is ready (handset.js `update`)
                    violet::faceplate::feel::haptic("success");
                }
                Ok(Outcome::UpToDate(v)) => {
                    println!("settings: update up to date version={v}");
                    set(Phase::UpToDate(v));
                }
                Err(e) => {
                    println!("settings: update failed: {e}");
                    if e == violet::A_HAND {
                        *tapped.lock().unwrap() = Some((None, std::time::Instant::now() + violet::hand_wait()));
                        set(Phase::Idle);
                    } else {
                        set(Phase::Failed(e));
                    }
                }
            }
        });
    }
    /// The page from its top: the list, the progress and its line, the note, and the key
    /// the page is for at the end of its body (handset.js `updates`). Logical pixels: the
    /// tops of the list, the progress, the line, the note and the key.
    fn plan(&self, phase: &Phase) -> (f32, Option<f32>, f32, f32, Option<f32>) {
        let f = &self.fonts;
        let gap = layout::STACK_LG;
        let mut y = parts::title_top(true) + fp::t().readout_md.line + layout::STACK_MD;
        let list = y + parts::caption_style().line + layout::STACK_SM;
        y = list + before::list_height(f, &self.rows()) + gap;
        let bar = matches!(phase, Phase::Checking | Phase::Downloading { .. } | Phase::Verifying { .. } | Phase::Ready(_)).then_some(y);
        if bar.is_some() {
            y += BAR + layout::STACK_MD;
        }
        let line = y;
        y += parts::wrap(f, fp::t().label, &self.line(phase).0, FULL - 2.0 * layout::PAD).len() as f32 * fp::t().label.line + gap;
        let note = y;
        y += parts::note_height(f, self.note(), FULL) + gap;
        // (over a whole system of the Mac's the key is "Return to official VioletOS", further down)
        let asks = URL.is_some() && self.trying.is_none() && (!self.whole() || matches!(phase, Phase::Checking | Phase::Downloading { .. } | Phase::Verifying { .. }));
        let key = (asks || matches!(phase, Phase::Ready(_))).then_some(y);
        (list, bar, line, note, key)
    }

    /// The line under the progress (`line_of`), or of a system being tried.
    fn line(&self, phase: &Phase) -> (String, bool) {
        if let Some((first, second)) = self.tapped().map(tapped_lines) {
            return (format!("{first}. {second}"), true);
        }
        match (self.trying, phase) {
            (Some(true), Phase::Failed(_)) | (None, _) => line_of(phase),
            (Some(true), _) => ("This system is here until you restart".into(), false),
            (Some(false), _) => ("Making sure it runs well".into(), false),
        }
    }

    fn note(&self) -> &'static str {
        if self.trying.is_some() { TRYING_NOTE } else { NOTE }
    }

    fn rows(&self) -> Vec<Row> {
        let version = Row::new("VioletOS").value(self.system.map_or(String::new(), |v| format!("version {v}")));
        let slot = if self.trying.is_some() { Row::new(self.slot.clone()).caption("until you restart") } else if self.trial { Row::new(self.slot.clone()).caption("still on trial") } else { Row::new(self.slot.clone()) };
        if self.slot.is_empty() { vec![version] } else { vec![version, slot] }
    }

    fn on_key(&self, x: f32, y: f32) -> bool {
        let Some(top) = self.plan(&self.phase()).4 else { return false };
        (layout::MARGIN..layout::MARGIN + FULL).contains(&x) && y >= top && y < top + key_h()
    }

    /// The keys for the Mac's build or the one being tried.
    fn keys(&self) -> &'static [MacKey] {
        match (self.trying, &self.custom_build) {
            (Some(true), _) => &[MacKey::Keep, MacKey::Restart],
            (_, None) => &[],
            (_, Some(custom)) => {
                // (without a server only a cable brings the official system over the Mac's)
                let official = !custom.whole() || URL.is_some();
                match (self.can_back && !self.ready(), official) {
                    (true, true) => &[MacKey::GoBack, MacKey::Official],
                    (true, false) => &[MacKey::GoBack],
                    (false, false) => &[],
                    _ => &[MacKey::Official],
                }
            }
        }
    }
    /// The same, and where they are.
    fn mac_keys(&self) -> Vec<(MacKey, (f32, f32, f32, f32))> {
        let keys = self.keys();
        let (_, _, _, note, key) = self.plan(&self.phase());
        let base = if let Some(ky) = key {
            ky + key_h() + layout::STACK_LG
        } else {
            note + parts::note_height(&self.fonts, self.note(), FULL) + layout::STACK_LG
        };
        let row = self.custom_build.as_ref().map_or(0.0, |custom| parts::caption_style().line + layout::STACK_SM + before::list_height(&self.fonts, &[mac_row(custom)]) + layout::STACK_SM);
        keys.iter().enumerate().map(|(i, k)| (*k, (layout::MARGIN, base + row + i as f32 * (key_h() + layout::STACK_SM), FULL, key_h()))).collect()
    }

    fn on_mac_key(&self, x: f32, y: f32) -> Option<MacKey> {
        // (a whole system is left once: not while one is fetched or waits for the restart)
        if self.animating() || (self.whole() && self.ready()) {
            return None;
        }
        let (key, _) = self.mac_keys().into_iter().find(|(_, (kx, ky, w, h))| (*kx..kx + w).contains(&x) && (*ky..ky + h).contains(&y))?;
        (key != MacKey::Official || !self.whole() || URL.is_some()).then_some(key)
    }

    /// Display asks: to go back with the passcode, and a yes restarts the phone; to keep the
    /// system being tried without, and the next look (`tick`) finds it kept.
    fn ask_display(&mut self, keep: bool) {
        let (leaving, phase, tapped) = (self.leaving.clone(), self.phase.clone(), self.tapped.clone());
        leaving.store(true, Ordering::Relaxed);
        std::thread::spawn(move || {
            let answer = if keep { violet::previous::keep() } else { violet::previous::go_back() };
            match answer {
                Ok(yes) => {
                    println!("settings: {}: {}", if keep { "keep" } else { "go back" }, if yes { "allowed" } else { "not approved" });
                    if keep {
                        *phase.lock().unwrap() = Phase::Idle;
                    }
                }
                Err(why) => {
                    println!("settings: {why}");
                    if why == violet::A_HAND {
                        *tapped.lock().unwrap() = Some((Some(if keep { MacKey::Keep } else { MacKey::GoBack }), std::time::Instant::now() + violet::hand_wait()));
                    } else {
                        *phase.lock().unwrap() = Phase::Failed(why.into());
                    }
                }
            }
            leaving.store(false, Ordering::Relaxed);
        });
    }

    fn revert_custom_os(&mut self) {
        self.cmd_seq = self.cmd_seq.wrapping_add(1);
        match revert_overlays(&mut |line| violet::sys(line), self.cmd_seq) {
            Ok(()) => {
                println!("settings: the Mac's apps are gone, the system's own are back");
                self.custom_build = None;
                // (the Agent needs a moment to say so too)
                self.looked = std::time::Instant::now();
                violet::faceplate::feel::haptic("success");
            }
            Err(e) => {
                println!("settings: overlay revert-all -> {e}");
                violet::faceplate::feel::haptic("error");
            }
        }
    }

    fn restart(&mut self) {
        println!("settings: power reboot");
        let answer = violet::sys("power reboot");
        println!("settings: power reboot -> {answer}");
        if answer != "ok" {
            let fallback = violet::sys("power off");
            println!("settings: power reboot fallback power off -> {fallback}");
        }
    }
    /// One of the keys for the Mac's build, or for the one being tried.
    fn mac(&mut self, key: MacKey) {
        match key {
            // (one rule for these keys, though a computer may restart the phone anyway)
            MacKey::Keep | MacKey::Restart | MacKey::GoBack if !self.by_hand(Some(key)) => {}
            MacKey::Keep => self.ask_display(true),
            MacKey::Restart => self.restart(),
            MacKey::GoBack => self.ask_display(false),
            MacKey::Official if self.whole() => self.start(),
            MacKey::Official => self.revert_custom_os(),
        }
    }

    /// `t_us`: when the touch was sampled (`Event::t_us`).
    pub fn touch(&mut self, kind: u16, x: i32, y: i32, t_us: u64) {
        if studio::on() {
            return self.touch_studio(kind, x, y, t_us);
        }
        let (x, y) = (x as f32 / fp::SCALE, y as f32 / fp::SCALE);
        match kind {
            TOUCH_DOWN => {
                self.pressed = self.on_key(x, y) && !self.busy();
                self.mac_pressed = self.on_mac_key(x, y);
                self.back = parts::back_hit(x, y);
                // Download and install (strong) and the back key (square) are felt as they go down
                if self.pressed || self.mac_pressed.is_some() || self.back {
                    violet::faceplate::feel::haptic("press");
                }
            }
            TOUCH_MOVE => {
                self.pressed &= self.on_key(x, y);
                self.mac_pressed = self.mac_pressed.filter(|k| self.on_mac_key(x, y) == Some(*k));
                self.back &= parts::back_hit(x, y);
            }
            TOUCH_UP => {
                if self.back && parts::back_hit(x, y) && !self.busy() {
                    self.exit = true;
                } else if self.pressed && self.on_key(x, y) {
                    if matches!(self.phase(), Phase::Ready(_)) {
                        self.restart();
                    } else {
                        self.start();
                    }
                } else if let Some(key) = self.mac_pressed.filter(|k| self.on_mac_key(x, y) == Some(*k)) {
                    self.mac(key);
                }
                self.pressed = false;
                self.mac_pressed = None;
                self.back = false;
            }
            _ => {}
        }
    }

    /// Not busy downloading or installing: the left edge draws it back to the menu (as its
    /// back key does).
    pub fn at_top(&self) -> bool {
        // (in Studio it goes on while one looks at something else: the phone's top edge says how far it is)
        if studio::on() { !self.pages.asks() } else { !self.busy() }
    }

    /// A finger that was this page's draws the page back now: nothing it touched is pressed.
    pub fn cancel_touch(&mut self) {
        self.pages.cancel();
        self.pressed = false;
        self.mac_pressed = None;
        self.back = false;
    }

    pub fn draw(&self, c: &mut Canvas, _old: &Fonts) {
        if studio::on() {
            return self.draw_studio(c);
        }
        let f = &self.fonts;
        let phase = self.phase();
        parts::ground(c);
        before::head(c, f, "Updates", self.back, self.presses.travel(0, self.back));
        let x = layout::MARGIN;
        let (list, bar, line, note, key) = self.plan(&phase);
        before::label(c, f, "This system", x, list - parts::caption_style().line - layout::STACK_SM);
        before::list(c, f, x, list, &self.rows(), None);
        let g = fp::g();
        if let Some(y) = bar {
            // fp-progress lg: level while it downloads (to 80) and verifies (80 to 100), full and
            // active when ready
            let (share, tone) = match &phase {
                Phase::Downloading { done, total } => (*done as f32 / (*total).max(1) as f32 * 0.8, fp::b().level),
                Phase::Verifying { done, total } => (0.8 + *done as f32 / (*total).max(1) as f32 * 0.2, fp::b().level),
                Phase::Ready(_) => (1.0, fp::b().active),
                _ => (0.0, fp::b().level),
            };
            let (bx, w) = (x + layout::PAD, FULL - 2.0 * layout::PAD);
            let trough = fp::bounds(bx, y, w, BAR);
            fp::inner(c, trough, parts::well(false));
            let clip = c.clip();
            c.set_clip(clip.intersect(fp::bounds(bx, y, w * share.clamp(0.0, 1.0), BAR)));
            fp::inner(c, trough, tone);
            c.set_clip(clip);
        }
        let (words, fault) = self.line(&phase);
        for (i, l) in parts::wrap(f, fp::t().label, &words, FULL - 2.0 * layout::PAD).iter().enumerate() {
            f.label(c, fp::t().label, l, x + layout::PAD, line + i as f32 * fp::t().label.line, if fault { g.fault } else { g.ink_2 });
        }
        parts::note(c, f, self.note(), x, note, FULL);
        if let Some(y) = key {
            let h = fp::look().key;
            if self.busy() {
                // loading: the key keeps its tone and shows only the spinner
                parts::key_moving(c, f, x, y, FULL, h, "", None, Tone::Strong, false, self.presses.travel(1, false));
                let b = fp::b();
                super::faceplate::spinner(c, x + FULL / 2.0, y + h / 2.0, fp::tokens::size::ICON_MD, b.on_strong, b.strong);
            } else if matches!(phase, Phase::Ready(_)) {
                parts::large_key_moving(c, f, (x, y, FULL, h), "Restart to update", "power", Tone::Strong, self.pressed, self.presses.travel(1, self.pressed));
            } else {
                parts::large_key_moving(c, f, (x, y, FULL, h), "Download and install", "download", Tone::Strong, self.pressed, self.presses.travel(1, self.pressed));
            }
        }
        if let Some(cb) = &self.custom_build {
            let base = if let Some(ky) = key {
                ky + key_h() + layout::STACK_LG
            } else {
                note + parts::note_height(f, self.note(), FULL) + layout::STACK_LG
            };
            before::label(c, f, "From your Mac", x, base);
            before::list(c, f, x, base + parts::caption_style().line + layout::STACK_SM, &[mac_row(cb)], None);
        }
        let before = self.custom_build.as_ref().is_some_and(|b| b.before);
        for (key, (kx, ky, w, h)) in self.mac_keys() {
            parts::key_moving(c, f, kx, ky, w, h, key.word(before), None, Tone::Key, self.mac_pressed == Some(key), 0.0);
        }
        fp::home_indicator(c);
    }
}

/// The Mac's build in the faceplate's list.
fn mac_row(build: &CustomBuild) -> Row {
    Row::new(build.heading()).caption(build.title.clone())
}

/// The height of the key the page is for (in Studio the black key of 63).
fn key_h() -> f32 {
    fp::look().key
}

/// fp-progress size lg: 12 high (handoff/screens/updates-downloading.json).
const BAR: f32 = space::S12;
const NOTE: &str = "The new system starts as a trial. It is kept once it has run without trouble; if it does not start properly, the phone goes back to this one by itself.";
const TRYING_NOTE: &str = "The next restart goes back to the system from before. Files you change stay.";

/// The line under the progress, and whether it reports a fault.
fn line_of(phase: &Phase) -> (String, bool) {
    match phase {
        Phase::Idle if URL.is_none() => ("This build has no update server".into(), false),
        Phase::Idle => ("Updates come signed by the system\u{2019}s own key".into(), false),
        Phase::Checking => ("Checking the update\u{2026}".into(), false),
        Phase::Downloading { done, total } => (format!("Downloading\u{2026} {}%", (done * 80 / (*total).max(1)).min(80)), false),
        Phase::Verifying { done, total } => (format!("Verifying\u{2026} {}%", (80 + u64::from(*done) * 20 / u64::from(*total).max(1)).min(99)), false),
        Phase::UpToDate(v) => (format!("VioletOS version {v} is up to date"), false),
        Phase::Found(v, _) => (format!("VioletOS version {v} is there"), false),
        Phase::Ready(v) => (format!("Version {v} is ready. Tap to restart."), false),
        Phase::Failed(e) => (e.clone(), true),
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    struct Bytes {
        data: Vec<u8>,
        pos: usize,
        /// Optional cap on bytes returned per `read()` to exercise short-TLS-record reassembly.
        max_read: usize,
        /// Optional byte offset where the stream abruptly drops with UnexpectedEof.
        fail_at: Option<usize>,
    }
    impl Bytes {
        fn new(data: Vec<u8>) -> Self {
            Self { data, pos: 0, max_read: usize::MAX, fail_at: None }
        }
        fn chunked(data: Vec<u8>, max_read: usize) -> Self {
            Self { data, pos: 0, max_read, fail_at: None }
        }
        fn failing(data: Vec<u8>, fail_at: usize) -> Self {
            Self { data, pos: 0, max_read: usize::MAX, fail_at: Some(fail_at) }
        }
    }
    impl Source for Bytes {
        fn length(&self) -> u64 {
            self.data.len() as u64
        }
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if let Some(limit) = self.fail_at {
                if self.pos >= limit {
                    return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "stream cut off"));
                }
                let n = buf.len().min(self.max_read).min(limit - self.pos).min(self.data.len() - self.pos);
                buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
                self.pos += n;
                return Ok(n);
            }
            let n = buf.len().min(self.max_read).min(self.data.len() - self.pos);
            buf[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
            self.pos += n;
            Ok(n)
        }
    }

    /// A virtual streaming source for huge Fogona-sized bundles (76 MiB) without
    /// allocating tens of megabytes in test RAM.
    struct VirtualBundle {
        manifest: [u8; 512],
        total_len: u64,
        pos: u64,
    }
    impl VirtualBundle {
        fn new(version: u32, image_len: u32) -> Self {
            let mut m = [0u8; 512];
            m[..4].copy_from_slice(b"VOT1");
            m[8..12].copy_from_slice(&version.to_le_bytes());
            m[12..16].copy_from_slice(b"FOGO");
            m[16..20].copy_from_slice(&3u32.to_le_bytes());
            m[20..24].copy_from_slice(&image_len.to_le_bytes());
            let sectors = image_len.div_ceil(512);
            Self { manifest: m, total_len: 512 + 512 * u64::from(sectors), pos: 0 }
        }
    }
    impl Source for VirtualBundle {
        fn length(&self) -> u64 {
            self.total_len
        }
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let rem = (self.total_len - self.pos) as usize;
            let n = buf.len().min(rem);
            for (k, slot) in buf[..n].iter_mut().enumerate() {
                let off = self.pos + k as u64;
                *slot = if off < 512 { self.manifest[off as usize] } else { (off & 0xff) as u8 };
            }
            self.pos += n as u64;
            Ok(n)
        }
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn bundle_with_version(version: u32, sectors: u32) -> Vec<u8> {
        let mut b = vec![0u8; 512 + 512 * sectors as usize];
        b[..4].copy_from_slice(b"VOT1");
        b[8..12].copy_from_slice(&version.to_le_bytes());
        b[12..16].copy_from_slice(b"FOGO");
        b[16..20].copy_from_slice(&3u32.to_le_bytes());
        b[20..24].copy_from_slice(&(sectors * 512 - 100).to_le_bytes());
        for (i, x) in b[512..].iter_mut().enumerate() {
            *x = i as u8;
        }
        b
    }

    fn bundle(sectors: u32) -> Vec<u8> {
        bundle_with_version(3, sectors)
    }

    fn feed_json_for(b: &[u8], board: &str, version: u32, url: &str) -> Vec<u8> {
        format!(
            "{{\"schema\":1,\"board\":\"{board}\",\"version\":{version},\"bundle_url\":\"{url}\",\"bundle_size\":{},\"bundle_sha256\":\"{}\",\"manifest_hex\":\"{}\"}}",
            b.len(),
            "0".repeat(64),
            hex(&b[..128]),
        )
        .into_bytes()
    }

    /// A model of the runtime's `update` and `wakelock` commands, recording what was written.
    struct Phone {
        log: Vec<String>,
        staged: Vec<u8>,
        slot: Vec<u8>,
        slot_sectors: u32,
        written_sectors: u32,
        manifest: Vec<u8>,
        check: String,
        apply: String,
        trial: bool,
        trying: bool,
        fail_write_at: Option<u32>,
        wakelock_held: bool,
        cleanups: u32,
        by_cable: bool,
    }
    impl Phone {
        fn new() -> Phone {
            Self::with_capacity(4096, true)
        }
        fn with_capacity(slot_sectors: u32, store_bytes: bool) -> Phone {
            Phone {
                log: vec![],
                staged: vec![],
                slot: if store_bytes { vec![0; slot_sectors as usize * 512] } else { vec![] },
                slot_sectors,
                written_sectors: 0,
                manifest: vec![],
                check: "ok version=3 system=2".into(),
                apply: "ok version=3 system=2".into(),
                trial: false,
                trying: false,
                fail_write_at: None,
                wakelock_held: false,
                cleanups: 0,
                by_cable: false,
            }
        }
        fn sys(&mut self, line: &str) -> String {
            self.log.push(line.to_string());
            let w: Vec<&str> = line.split_whitespace().collect();
            if w[0] == "wakelock" {
                self.wakelock_held = w.get(1) == Some(&"1");
                return "ok".into();
            }
            match w[1] {
                "info" => format!("slot={} running=a trial={} try={}", self.slot_sectors, self.trial as u8, if self.trying { "on" } else { "can" }),
                "manifest" if self.by_cable => violet::TOUCH_THE_PHONE.into(),
                "manifest" => {
                    self.manifest = std::mem::take(&mut self.staged);
                    "ok 1".into()
                }
                "check" => self.check.clone(),
                "write" => {
                    let at: usize = w[2].parse().unwrap();
                    if self.fail_write_at == Some(at as u32) {
                        return "error write failed".into();
                    }
                    let data = std::mem::take(&mut self.staged);
                    if !self.slot.is_empty() {
                        self.slot[at * 512..at * 512 + data.len()].copy_from_slice(&data);
                    }
                    self.written_sectors += (data.len() / 512) as u32;
                    format!("ok {}", data.len() / 512)
                }
                "hash" => format!("ok {}", w[2].parse::<u32>().unwrap() + w[3].parse::<u32>().unwrap()),
                "apply" => self.apply.clone(),
                _ => "error".into(),
            }
        }
    }

    fn run(phone: &mut Phone, b: Vec<u8>) -> Result<u32, String> {
        let cell = std::cell::RefCell::new(phone);
        let mut phases = vec![];
        let r = install(
            &mut Bytes::new(b),
            &mut |l| cell.borrow_mut().sys(l),
            &mut |d| {
                cell.borrow_mut().staged = d.to_vec();
                Ok(())
            },
            &mut |p| phases.push(p),
        );
        assert!(phases.iter().all(|p| matches!(p, Phase::Downloading { .. } | Phase::Verifying { .. })));
        r
    }

    #[test]
    fn a_bundle_is_checked_first_then_written_hashed_and_applied() {
        let mut phone = Phone::new();
        let b = bundle(300);
        assert_eq!(run(&mut phone, b.clone()), Ok(3));
        assert_eq!(phone.manifest, b[..512].to_vec());
        assert_eq!(&phone.slot[..300 * 512], &b[512..]);
        let verbs: Vec<&str> = phone.log.iter().map(|l| l.split_whitespace().nth(1).unwrap()).collect();
        assert_eq!(&verbs[..4], ["info", "manifest", "check", "write"]);
        assert_eq!(verbs.last(), Some(&"apply"));
        assert_eq!(phone.log.iter().filter(|l| l.contains("write")).count(), 3, "64 KiB pieces: 128 + 128 + 44 sectors");
        assert!(phone.log.contains(&"update hash 0 300".to_string()));
    }

    #[test]
    fn refusals_stop_before_the_image_is_sent() {
        let mut phone = Phone::new();
        phone.check = "error refused=5 system=4".into();
        assert_eq!(run(&mut phone, bundle(10)), Err(refusal(5).into()));
        assert!(!phone.log.iter().any(|l| l.contains("write")));
        let mut phone = Phone::new();
        phone.apply = "error refused=7 system=2".into();
        assert_eq!(run(&mut phone, bundle(10)), Err(refusal(7).into()));
        // the last touch came from a computer: that is what it says, not that storage failed
        let mut phone = Phone::new();
        phone.by_cable = true;
        assert_eq!(run(&mut phone, bundle(10)), Err(violet::A_HAND.into()));
        assert_eq!(phone.log, ["update info", "update manifest"]);
    }

    #[test]
    fn damaged_or_oversized_bundles_are_not_sent() {
        let mut phone = Phone::new();
        let mut b = bundle(10);
        b.truncate(b.len() - 512);
        assert!(run(&mut phone, b).is_err());
        assert_eq!(phone.log, ["update info"]);
        let mut phone = Phone::new();
        assert!(run(&mut phone, bundle(4096)).is_err(), "the slot's last sector holds the manifest");
        assert_eq!(phone.log, ["update info"]);
    }

    #[test]
    fn unavailable_update_storage_stops_before_downloading_or_staging() {
        for info in ["slot=0", "slot=1 running=a trial=0", "", "error storage offline"] {
            let mut calls = Vec::new();
            let result = install_from_feed::<Bytes>(
                b"not fetched yet",
                false,
                &mut |_| panic!("must not download a bundle without update storage"),
                &mut |line| { calls.push(line.to_string()); info.into() },
                &mut |_| panic!("must not stage a manifest without update storage"),
                &mut |_| {},
            );
            assert_eq!(result, Err(UPDATE_STORAGE_UNAVAILABLE.into()));
            assert_eq!(calls, ["update info"]);
        }
    }

    #[test]
    fn nothing_is_sent_while_this_system_is_a_trial() {
        let mut phone = Phone::new();
        phone.trial = true;
        assert_eq!(run(&mut phone, bundle(10)), Err(ON_TRIAL.into()));
        assert_eq!(phone.log, ["update info"]);
        // A runtime that does not say counts as a trial too.
        let mut phone = Phone::new();
        let r = install(
            &mut Bytes::new(bundle(10)),
            &mut |l| {
                phone.log.push(l.into());
                "slot=4096 running=a".into()
            },
            &mut |_| Ok(()),
            &mut |_| {},
        );
        assert_eq!(r, Err(ON_TRIAL.into()));
    }

    #[test]
    fn short_tls_reads_are_reassembled_into_sector_aligned_writes() {
        let mut phone = Phone::new();
        let b = bundle(200);
        let cell = std::cell::RefCell::new(&mut phone);
        // 137-byte reads never align with 512-byte sectors or 64 KiB pieces.
        let r = install(
            &mut Bytes::chunked(b.clone(), 137),
            &mut |l| cell.borrow_mut().sys(l),
            &mut |d| {
                cell.borrow_mut().staged = d.to_vec();
                Ok(())
            },
            &mut |_| {},
        );
        assert_eq!(r, Ok(3));
        assert_eq!(&phone.slot[..200 * 512], &b[512..]);
    }

    #[test]
    fn feed_precheck_up_to_date_skips_bundle_download() {
        let mut phone = Phone::new();
        phone.check = "ok version=2 system=2".into();
        let b = bundle_with_version(2, 16);
        let feed = feed_json_for(&b, "fogona", 2, "https://updates.violet.test/fogona-v2.vota");
        let cell = std::cell::RefCell::new(&mut phone);
        let mut opened = 0u32;
        let r = install_from_feed(
            &feed,
            false,
            &mut |_| -> Result<Bytes, String> {
                opened += 1;
                Ok(Bytes::new(b.clone()))
            },
            &mut |l| cell.borrow_mut().sys(l),
            &mut |d| {
                cell.borrow_mut().staged = d.to_vec();
                Ok(())
            },
            &mut |_| {},
        );
        assert_eq!(r, Ok(Outcome::UpToDate(2)));
        assert_eq!(opened, 0, "must not open bundle URL when already up to date");
    }

    #[test]
    fn feed_precheck_available_downloads_verifies_manifest_match_and_stages() {
        let mut phone = Phone::new();
        let b = bundle_with_version(3, 150);
        let feed = feed_json_for(&b, "fogona", 3, "https://updates.violet.test/fogona-v3.vota");
        let cell = std::cell::RefCell::new(&mut phone);
        let mut fetched_url = String::new();
        let r = install_from_feed(
            &feed,
            false,
            &mut |u| {
                fetched_url = u.to_string();
                Ok(Bytes::chunked(b.clone(), 4099))
            },
            &mut |l| cell.borrow_mut().sys(l),
            &mut |d| {
                cell.borrow_mut().staged = d.to_vec();
                Ok(())
            },
            &mut |_| {},
        );
        assert_eq!(r, Ok(Outcome::Staged(3)));
        assert_eq!(fetched_url, "https://updates.violet.test/fogona-v3.vota");
        assert_eq!(&phone.slot[..150 * 512], &b[512..]);
    }

    #[test]
    fn feed_rejects_mismatched_bundle_manifest_wrong_board_malformed_and_http() {
        // 1. Tampered/mismatched bundle manifest after feed pre-check
        let mut phone = Phone::new();
        let b = bundle_with_version(3, 16);
        let feed = feed_json_for(&b, "fogona", 3, "https://updates.violet.test/fogona-v3.vota");
        let mut swapped = b.clone();
        swapped[64] ^= 0x01;
        let cell = std::cell::RefCell::new(&mut phone);
        let r = install_from_feed(
            &feed,
            false,
            &mut |_| Ok(Bytes::new(swapped.clone())),
            &mut |l| cell.borrow_mut().sys(l),
            &mut |d| {
                cell.borrow_mut().staged = d.to_vec();
                Ok(())
            },
            &mut |_| {},
        );
        assert_eq!(r, Err(refusal(7).into()));
        assert!(!phone.log.iter().any(|l| l.contains("write")));

        // 2. Wrong board refused by supervisor before opening bundle
        let mut phone = Phone::new();
        phone.check = "error refused=2 system=2".into();
        let mut opened = false;
        let cell = std::cell::RefCell::new(&mut phone);
        let r = install_from_feed(
            &feed,
            false,
            &mut |_| -> Result<Bytes, String> {
                opened = true;
                Ok(Bytes::new(b.clone()))
            },
            &mut |l| cell.borrow_mut().sys(l),
            &mut |d| {
                cell.borrow_mut().staged = d.to_vec();
                Ok(())
            },
            &mut |_| {},
        );
        assert_eq!(r, Err(refusal(2).into()));
        assert!(!opened);

        // 3. Malformed feed JSON and http:// bundle_url
        assert!(parse_feed(b"not json").is_err());
        assert!(parse_feed(br#"{"schema":2}"#).is_err());
        let http_feed = feed_json_for(&b, "fogona", 3, "http://updates.violet.test/fogona-v3.vota");
        assert!(parse_feed(&http_feed).is_err());
    }

    #[test]
    fn wakelock_and_staging_cleanup_run_for_all_refusals_and_success() {
        let b = bundle_with_version(3, 16);
        let feed = feed_json_for(&b, "fogona", 3, "https://updates.violet.test/fogona-v3.vota");

        // Every refusal code 1..=10 releases wakelock and cleans staging.
        for code in 1..=10u32 {
            let mut phone = Phone::new();
            if code == 7 || code == 9 {
                phone.apply = format!("error refused={code} system=2");
            } else {
                phone.check = format!("error refused={code} system=2");
            }
            let cell = std::cell::RefCell::new(&mut phone);
            let r = run_update(
                "https://updates.violet.test/feed.json",
                false,
                &mut |_| Ok(feed.clone()),
                &mut |_| Ok(Bytes::new(b.clone())),
                &mut |l| cell.borrow_mut().sys(l),
                &mut |d| {
                    cell.borrow_mut().staged = d.to_vec();
                    Ok(())
                },
                &mut || {
                    let mut p = cell.borrow_mut();
                    p.staged.clear();
                    p.cleanups += 1;
                },
                &mut |_| {},
            );
            assert_eq!(r, Err(refusal(code).into()), "code {code}");
            assert!(!phone.wakelock_held, "wakelock leaked on refusal {code}");
            assert_eq!(phone.log.first().map(String::as_str), Some("wakelock 1"));
            assert_eq!(phone.log.last().map(String::as_str), Some("wakelock 0"));
            assert!(phone.staged.is_empty());
            assert_eq!(phone.cleanups, 2);
        }

        // Success also acquires and releases wakelock + cleans staging.
        let mut phone = Phone::new();
        let cell = std::cell::RefCell::new(&mut phone);
        let r = run_update(
            "https://updates.violet.test/feed.json",
            false,
            &mut |_| Ok(feed.clone()),
            &mut |_| Ok(Bytes::new(b.clone())),
            &mut |l| cell.borrow_mut().sys(l),
            &mut |d| {
                cell.borrow_mut().staged = d.to_vec();
                Ok(())
            },
            &mut || {
                let mut p = cell.borrow_mut();
                p.staged.clear();
                p.cleanups += 1;
            },
            &mut |_| {},
        );
        assert_eq!(r, Ok(Outcome::Staged(3)));
        assert!(!phone.wakelock_held);
        assert_eq!(phone.log.first().map(String::as_str), Some("wakelock 1"));
        assert_eq!(phone.log.last().map(String::as_str), Some("wakelock 0"));
        assert_eq!(phone.cleanups, 2);
    }

    #[test]
    fn fogona_76_mib_virtual_bundle_stages_within_96_mib_slot() {
        let fogona_image_len: u32 = 79_200_256; // real Fogona daily boot.img size (~75.53 MiB)
        let slot_96_mib_sectors: u32 = (96 * 1024 * 1024) / 512;
        let expected_sectors = fogona_image_len.div_ceil(512);
        let vb = VirtualBundle::new(3, fogona_image_len);
        let feed = format!(
            "{{\"schema\":1,\"board\":\"fogona\",\"version\":3,\"bundle_url\":\"https://127.0.0.1:8443/fogona.vota\",\"bundle_size\":{},\"manifest_hex\":\"{}\"}}",
            vb.total_len,
            hex(&vb.manifest[..128]),
        )
        .into_bytes();

        let mut phone = Phone::with_capacity(slot_96_mib_sectors, false);
        let cell = std::cell::RefCell::new(&mut phone);
        let r = install_from_feed(
            &feed,
            false,
            &mut |_| Ok(VirtualBundle::new(3, fogona_image_len)),
            &mut |l| cell.borrow_mut().sys(l),
            &mut |d| {
                cell.borrow_mut().staged = d.to_vec();
                Ok(())
            },
            &mut |_| {},
        );
        assert_eq!(r, Ok(Outcome::Staged(3)));
        assert_eq!(phone.written_sectors, expected_sectors);
    }

    #[test]
    fn mid_download_and_mid_write_failures_recover_on_retry() {
        let b = bundle_with_version(3, 300);
        let mut phone = Phone::new();

        // 1. Mid-download UnexpectedEof cuts off transfer cleanly.
        {
            let cell = std::cell::RefCell::new(&mut phone);
            let r = run_update(
                "https://updates.violet.test/latest.vota",
                false,
                &mut |_| unreachable!(),
                &mut |_| Ok(Bytes::failing(b.clone(), 512 + 64 * 1024 + 1000)),
                &mut |l| cell.borrow_mut().sys(l),
                &mut |d| {
                    cell.borrow_mut().staged = d.to_vec();
                    Ok(())
                },
                &mut || {
                    cell.borrow_mut().staged.clear();
                },
                &mut |_| {},
            );
            assert_eq!(r, Err(INTERRUPTED_MSG.into()));
            assert!(!cell.borrow().wakelock_held);
            assert!(cell.borrow().staged.is_empty());
        }

        // 2. Mid-write Storage failure also fails cleanly without applying.
        phone.fail_write_at = Some(128);
        {
            let cell = std::cell::RefCell::new(&mut phone);
            let r = run_update(
                "https://updates.violet.test/latest.vota",
                false,
                &mut |_| unreachable!(),
                &mut |_| Ok(Bytes::new(b.clone())),
                &mut |l| cell.borrow_mut().sys(l),
                &mut |d| {
                    cell.borrow_mut().staged = d.to_vec();
                    Ok(())
                },
                &mut || {
                    cell.borrow_mut().staged.clear();
                },
                &mut |_| {},
            );
            assert_eq!(r, Err(refusal(8).into()));
            assert!(!cell.borrow().wakelock_held);
        }

        // 3. Retry succeeds cleanly and writes exact image bytes.
        phone.fail_write_at = None;
        {
            let cell = std::cell::RefCell::new(&mut phone);
            let r = run_update(
                "https://updates.violet.test/latest.vota",
                false,
                &mut |_| unreachable!(),
                &mut |_| Ok(Bytes::new(b.clone())),
                &mut |l| cell.borrow_mut().sys(l),
                &mut |d| {
                    cell.borrow_mut().staged = d.to_vec();
                    Ok(())
                },
                &mut || {
                    cell.borrow_mut().staged.clear();
                },
                &mut |_| {},
            );
            assert_eq!(r, Ok(Outcome::Staged(3)));
            assert!(!cell.borrow().wakelock_held);
        }
        assert_eq!(&phone.slot[..300 * 512], &b[512..]);
    }

    #[test]
    fn the_macs_apps_are_taken_off_before_the_build_is_forgotten() {
        let mut log = vec![];
        assert_eq!(revert_overlays(&mut |l| { log.push(l.to_string()); "ok".into() }, 2), Ok(()));
        assert_eq!(log, ["overlay revert-all".into(), "set agent.custom_os -".into(), format!("set agent.cmd {}-2:revert_custom_os", std::process::id())]);
        let mut log = vec![];
        assert!(revert_overlays(&mut |l| { log.push(l.to_string()); "error not allowed".into() }, 3).is_err());
        assert_eq!(log, ["overlay revert-all"], "refused: still the Mac's build");
    }

    #[test]
    fn the_official_system_of_the_same_version_goes_over_the_macs() {
        let mut phone = Phone::new();
        phone.check = "ok version=2 system=2".into();
        phone.apply = "ok version=2 system=2".into();
        let b = bundle_with_version(2, 16);
        let feed = feed_json_for(&b, "fogona", 2, "https://updates.violet.test/fogona-v2.vota");
        let cell = std::cell::RefCell::new(&mut phone);
        let r = run_update(
            "https://updates.violet.test/feed.json",
            true,
            &mut |_| Ok(feed.clone()),
            &mut |_| Ok(Bytes::new(b.clone())),
            &mut |l| cell.borrow_mut().sys(l),
            &mut |d| {
                cell.borrow_mut().staged = d.to_vec();
                Ok(())
            },
            &mut || {},
            &mut |_| {},
        );
        assert_eq!(r, Ok(Outcome::Staged(2)));
        assert_eq!(&phone.slot[..16 * 512], &b[512..]);
    }

    #[test]
    fn the_macs_build_is_named_while_its_slot_runs() {
        let apps = CustomBuild::parse_setting("Studio~Mac|Blue~Home").unwrap();
        assert_eq!((apps.whole(), apps.heading().as_str()), (false, "Custom build from Studio Mac"));
        let whole = CustomBuild::parse_setting("Studio~Mac|My~system|b").unwrap();
        assert_eq!((whole.slot.as_deref(), whole.heading().as_str(), whole.title.as_str()), (Some("b"), "Your build from Studio Mac", "My system"));
        assert_eq!(MacKey::GoBack.word(whole.before), "Go back to the previous system");
        let second = CustomBuild::parse_setting("Studio~Mac|My~system|b|mac").unwrap();
        assert_eq!((second.slot.as_deref(), MacKey::GoBack.word(second.before)), (Some("b"), "Go back to your previous build"));
        assert_eq!(CustomBuild::parse_setting("-"), None);
        assert!(the_mac_first("-").is_none() && the_mac_first("os|building|3|My~system").is_none() && the_mac_first("app|installing|3|Timer").is_none());
        for state in ["approving", "installing", "verifying", "restart_ready"] {
            assert!(the_mac_first(&format!("os|{state}|3|My~system")).is_some(), "{state}");
        }
    }

    #[test]
    fn a_page_opened_during_the_trial_follows_its_end() {
        let _look = violet::faceplate::look::hold_worn();
        let mut app = App::new();
        let answers = |trial: u8, mac: &'static str| move |line: &str| -> String {
            match line {
                "update info" => format!("slot=8192 running=b trial={trial}"),
                "get agent.custom_os" => mac.into(),
                "update can-back" => if trial == 0 { "ok yes" } else { "ok no" }.into(),
                _ => panic!("{line}"),
            }
        };
        app.look(&mut answers(1, "-"));
        assert!(app.trial && app.unsettled() && !app.can_back);
        app.mac_pressed = Some(MacKey::Official);
        // kept, and the Agent says whose it is a moment later
        app.look(&mut answers(0, "-"));
        assert!(!app.trial && app.unsettled() && !app.can_back);
        app.look(&mut |_| "slot=0".into());
        assert_eq!(app.slot, "Running from slot B");
        app.look(&mut answers(0, "Studio~Mac|My~system|b"));
        assert!(app.can_back && app.whole() && !app.unsettled());
        assert_eq!(app.mac_pressed, Some(MacKey::Official), "a key held stays held");
    }

    #[test]
    fn a_system_being_tried_can_only_be_kept_or_left() {
        let _look = violet::faceplate::look::hold_worn();
        let says = |word: &'static str, trial: u8| move |line: &str| -> String {
            match line {
                "update info" => format!("slot=8192 running=b trial={trial} try={word}"),
                "get agent.custom_os" => "Studio~Mac|Blue~Home".into(),
                _ => panic!("{line}"),
            }
        };
        {
            fp::look::wear(fp::look::Settings::default());
            let mut app = App::new();
            let middles = |app: &App| {
                app.mac_keys().into_iter().map(|(key, (x, y, w, h))| {
                    assert!(x >= 0.0 && x + w <= 360.0 && y + h <= 800.0);
                    assert_eq!(app.on_mac_key(x + w / 2.0, y + h / 2.0), Some(key));
                    key
                }).collect::<Vec<_>>()
            };
            app.look(&mut says("checking", 1));
            assert!(middles(&app).is_empty() && app.unsettled());
            app.look(&mut says("on", 1));
            assert_eq!(middles(&app), [MacKey::Keep, MacKey::Restart]);
            // no update and nothing of the Mac's to take off, wherever it is touched
            assert!((0..80).all(|y| !app.on_key(180.0, y as f32 * 10.0)));
            app.start();
            assert_eq!(app.phase(), Phase::Idle);
            assert_eq!(app.rows()[1].caption.as_deref(), Some("until you restart"));
            // Display's answer is on its way
            app.leaving.store(true, Ordering::Relaxed);
            let (_, (x, y, ..)) = app.mac_keys()[0];
            assert_eq!(app.on_mac_key(x + 5.0, y + 5.0), None);
            app.leaving.store(false, Ordering::Relaxed);
            // refused once (another prompt was up), and kept on Home since: the page is the usual one again
            *app.phase.lock().unwrap() = Phase::Failed("The phone cannot keep it now".into());
            app.look(&mut says("on", 1));
            assert!(matches!(app.phase(), Phase::Failed(_)));
            app.look(&mut says("can", 0));
            assert_eq!(app.phase(), Phase::Idle);
            assert_eq!(middles(&app), [MacKey::Official]);
        }
        let mut phone = Phone::new();
        (phone.trial, phone.trying) = (true, true);
        assert_eq!(run(&mut phone, bundle(10)), Err(TRYING.into()));
        assert_eq!(phone.log, ["update info"]);
    }

    #[test]
    fn a_whole_build_has_a_way_back_where_there_is_one() {
        let _look = violet::faceplate::look::hold_worn();
        {
            fp::look::wear(fp::look::Settings::default());
            let mut app = App::new();
            app.slot = "Running from slot B".into();
            // what a press in the middle of each key does, all of them on the screen
            let press = |app: &App| {
                app.mac_keys().into_iter().map(|(_, (x, y, w, h))| {
                    assert!(x >= 0.0 && x + w <= 360.0 && y + h <= 800.0);
                    app.on_mac_key(x + w / 2.0, y + h / 2.0)
                }).collect::<Vec<_>>()
            };
            assert!(press(&app).is_empty());
            app.custom_build = CustomBuild::parse_setting("Studio~Mac|My~system|b");
            app.can_back = true;
            let official = URL.map(|_| Some(MacKey::Official));
            assert_eq!(press(&app), [Some(Some(MacKey::GoBack)), official].into_iter().flatten().collect::<Vec<_>>());
            *app.phase.lock().unwrap() = Phase::Ready(2);
            assert!(press(&app).iter().all(Option::is_none), "it waits for the restart");
            *app.phase.lock().unwrap() = Phase::Idle;
            app.can_back = false;
            assert_eq!(press(&app).into_iter().flatten().collect::<Vec<_>>(), official.flatten().into_iter().collect::<Vec<_>>());
            // apps over the system's own are taken off without any server
            app.custom_build = CustomBuild::parse_setting("Studio~Mac|Blue~Home");
            assert_eq!(press(&app), [Some(MacKey::Official)]);
        }
    }

    /// Keep, Go back and Go back now after a touch from the cable: the page names the key for a
    /// minute or until a hand taps, and what else went wrong is not taken away by that.
    #[test]
    fn a_key_tapped_by_a_computer_says_so_until_a_hand_taps() {
        let _look = violet::faceplate::look::hold_worn();
        fp::look::wear(fp::look::Settings::default());
        let mut app = App::new();
        for (key, says) in [(None, violet::A_HAND), (Some(MacKey::Keep), "A computer tapped Keep. Wait a minute, then tap again")] {
            app.trying = key.map(|_| true);
            assert!(!app.heard(key, violet::TOUCH_THE_PHONE));
            assert_eq!(app.line(&app.phase()), (says.into(), true));
            assert!(app.heard(key, "ok") && app.tapped().is_none() && !app.line(&app.phase()).1);
            // the minute is over
            app.heard(key, violet::TOUCH_THE_PHONE);
            app.tapped.lock().unwrap().as_mut().unwrap().1 -= violet::hand_wait();
            assert!(app.tapped().is_none() && !app.line(&app.phase()).1);
        }
        *app.phase.lock().unwrap() = Phase::Failed("The phone cannot keep it now".into());
        assert!(app.heard(None, "ok") && matches!(app.phase(), Phase::Failed(_)));
    }

    #[test]
    fn a_system_stopped_half_sent_leaves_only_the_official_one_to_return_to() {
        let _look = violet::faceplate::look::hold_worn();
        fp::look::wear(fp::look::Settings::default());
        let mut app = App::new();
        let keys = |app: &App| app.keys().to_vec();
        // (what the runtime says once the other slot was written to: tests/integration/scenarios/ota.rs)
        for (can_back, official_too) in [("ok yes", URL.is_some()), ("ok no", URL.is_some())] {
            app.look(&mut |line| match line {
                "update info" => "slot=8192 running=b trial=0".into(),
                "get agent.custom_os" => "Studio~Mac|My~system|b|mac".into(),
                "update can-back" => can_back.into(),
                _ => panic!("{line}"),
            });
            assert_eq!((keys(&app).contains(&MacKey::GoBack), keys(&app).contains(&MacKey::Official)), (can_back == "ok yes", official_too), "{can_back}");
        }
    }

    #[test]
    fn clock_not_set_tls_error_shows_hint() {
        let e = std::io::Error::other("invalid peer certificate: NotValidYet");
        assert_eq!(format_download_error(&e, false), CLOCK_HINT_MSG);
        assert!(format_download_error(&e, true).starts_with("Couldn't download:"));
        assert!(is_feed_url("https://192.168.1.5:8443/feed.json"));
        assert!(!is_feed_url("https://updates.violet.test/latest.vota"));
        assert!(!is_feed_url("https://updates.violet.test/latest.vota?t=1"));
    }

    /// SETTINGS_PREVIEW=dir also writes the Updates page in three states.
    #[test]
    fn preview() {
        let Ok(dir) = std::env::var("SETTINGS_PREVIEW") else { return };
        let fonts = Fonts::load();
        let mut c = Canvas::new(violet::W, violet::H);
        let mut app = App::new();
        app.system = Some(2);
        app.slot = "Running from slot A".into();
        for (name, phase) in [
            ("updates", Phase::Idle),
            ("updates-progress", Phase::Downloading { done: 6 << 20, total: 20 << 20 }),
            ("updates-ready", Phase::Ready(3)),
        ] {
            *app.phase.lock().unwrap() = phase;
            app.draw(&mut c, &fonts);
            let bytes: Vec<u8> = c.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]).collect();
            std::fs::write(format!("{dir}/{name}.rgba"), bytes).unwrap();
        }
        // and the Mac's builds: a whole one with a way back and without, and apps
        let _look = violet::faceplate::look::hold_worn();
        *app.phase.lock().unwrap() = Phase::Idle;
        fp::look::wear(fp::look::Settings::default());
        for (n, (setting, can_back)) in [("Studio~Mac|My~blue~system|b|mac", true), ("Studio~Mac|My~blue~system|b", false), ("Studio~Mac|Blue~Home", false)].into_iter().enumerate() {
            (app.custom_build, app.can_back) = (CustomBuild::parse_setting(setting), can_back);
            app.draw(&mut c, &fonts);
            let bytes: Vec<u8> = c.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]).collect();
            std::fs::write(format!("{dir}/updates-mac-{n}.rgba"), bytes).unwrap();
        }
        // and with a key that a computer tapped
        (app.custom_build, app.can_back) = (CustomBuild::parse_setting("Studio~Mac|My~blue~system|b"), true);
        for (n, key) in [Some(MacKey::GoBack), None].into_iter().enumerate() {
            app.heard(key, violet::TOUCH_THE_PHONE);
            app.draw(&mut c, &fonts);
            let bytes: Vec<u8> = c.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]).collect();
            std::fs::write(format!("{dir}/updates-tapped-{n}.rgba"), bytes).unwrap();
        }
        app.heard(None, "ok");
        // and one being tried, before it can be kept and after
        (app.custom_build, app.slot) = (None, "Running from slot B".into());
        for runs in [false, true] {
            app.trying = Some(runs);
            app.draw(&mut c, &fonts);
            let bytes: Vec<u8> = c.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]).collect();
            std::fs::write(format!("{dir}/updates-try-{}.rgba", runs as u8), bytes).unwrap();
        }
        app.trying = None;
    }
}
