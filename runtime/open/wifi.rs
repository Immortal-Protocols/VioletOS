//! Wi-Fi for open apps: the "wifi" commands in /dev/violet/sys.
//!
//!   wifi                    state=idle|scanning|joining|leaving connected=ID
//!                           ssid=HEX hosting=0|1 last=scan|join|leave|-
//!                           result=ok|failed|- reason=N
//!                           (hosting: Radio hosts Phone Internet, not a network)
//!   wifi scan               start a scan (answers at once; poll "wifi")
//!   wifi list               one line per network from the last scan:
//!                           id=ID channel=N security=S ssid=HEX, S one of
//!                           wpa2, wpa3 (SAE only), wpa2-wpa3 (transition),
//!                           enterprise (802.1X), open, other
//!   wifi join ID [PMK|-] [CRED]
//!                           join a network; PMK is 64 hex digits (WPA2, and
//!                           WPA3 transition mode), CRED the network's
//!                           credential in hex (WPA3's password, or the
//!                           802.1X sign-in: targets/moto-g-pure/credential.rs)
//!   wifi leave              leave the joined network
//!   wifi forget             drop the credential Radio holds (Settings'
//!                           Forget; a leave and every join do it too)
//!
//! The state also says how the joined network was joined: keys=N (the key
//! management: 0 open, 2 or 6 PSK, 8 SAE, 1 or 5 802.1X) and td=N (the
//! Transition Disable bits the access point sent), so Settings can remember
//! that a network takes WPA3.
//!
//! A credential goes to Radio before the join, in WIFI_SECRET pieces of 40
//! bytes (runtime/protocol.rs). Radio answers them at once unless it is busy,
//! so each piece is waited for briefly (`poll`). A join without one (WPA2,
//! open) and a leave first drop the one Radio holds (WIFI_SECRET with arg 0),
//! so a WPA2 join is never taken for an earlier WPA3 one and no password
//! stays in Radio after the network is left. Radio also uses a credential
//! only for the join request right after it.
//!
//! Saved networks rejoin on their own: the Wi-Fi app keeps them in
//! /data/networks (most recently joined first), and the auto-connector here
//! scans and joins the first one in range a few seconds after boot, and again
//! with a growing wait (30 s up to 10 min) while none is in range or the link
//! is gone. A leave from the Wi-Fi app pauses it until the app joins again.
//! It never changes the saved keys: only the Wi-Fi app does.
//!
//! Radio's requests can take seconds on the handset (it boots the Wi-Fi chip,
//! scans and runs the WPA2 handshake), so they run as Runtime tickets polled
//! from here, and other apps keep running meanwhile. Only /apps/wifi may join
//! or leave a network: the others can look but not change it.
use super::{request, sys, Files};
use crate::log;
use crate::protocol::*;
use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// The program allowed to change the network.
pub const SETTINGS_APP: &str = "/apps/settings";

#[derive(Clone, Copy, PartialEq)]
enum Step {
    Scan,
    Join,
    Leave,
    /// The auto-connector asks which network is joined (GET PROFILE), as a
    /// ticket like the others: Radio may be busy rejoining for many seconds.
    Check,
    /// Read active profile and switch capability before queuing a legacy leave/scan.
    PrepareJoin,
    /// Background status refresh without changing the last user result.
    Snapshot,
    /// Phone Internet (RELAY): turn it on or off, or ask how it is.
    Relay,
    /// One piece of a network's credential (WIFI_SECRET), before its join.
    Secret,
    /// Drop the credential Radio holds (WIFI_SECRET, arg 0). Its failure
    /// ends nothing: the join or leave after it goes on.
    Forget,
}

impl Step {
    fn name(self) -> &'static str {
        match self {
            Step::Snapshot => "state",
            Step::Scan => "scan",
            Step::Join => "join",
            Step::Leave => "leave",
            Step::Check => "check",
            Step::Relay => "relay",
            Step::Secret | Step::PrepareJoin => "join",
            Step::Forget => "forget",
        }
    }
}

#[derive(Default)]
pub struct Wifi {
    /// The request Runtime is working on: what it is, and its ticket.
    job: Option<(Step, u32)>,
    /// Requests still to send once it finishes (leave, scan, then join).
    queue: VecDeque<(Step, Message)>,
    /// The outcome of the last request the app asked for: (what, ok, reason).
    last: Option<(Step, bool, u32)>,
    connected: u32,
    /// The joined network's SSID, by profile ID.
    name: (u32, Vec<u8>),
    /// The running chain was started by the auto-connector, not by an app.
    auto_job: bool,
    superseded: bool,
    observed_at: Option<u64>,
    scan_rows: Vec<Message>,
    has_scan: bool,
    diagnostic: Option<[u8; 13]>,
    radio_enabled: bool,
    auto: Auto,
    /// Phone Internet: Radio's last answer (op, state, failure code), and
    /// whether the saved choice was restored after boot.
    relay: Option<(u32, u32, u32)>,
    relay_restored: bool,
    /// How the joined network was joined (Radio's join answer): its key
    /// management and Transition Disable bits.
    keys: (u8, u8),
    /// The wall clock at the last tick (Unix seconds), for 802.1X joins.
    wall_s: u64,
}

/// The Phone Internet pairing Settings keeps: "on CODE" or "off CODE".
pub const RELAY_SAVED: &str = "/data/relay";
/// When after boot to turn a saved Phone Internet back on (before the
/// auto-connector looks, so it wins over a saved network).
const RELAY_RESTORE_NS: u64 = 3_000_000_000;

/// Where the auto-connector is (see the module comment).
#[derive(Default)]
struct Auto {
    /// When it looks next (ns since boot); 0 until the first tick.
    next_ns: u64,
    /// Failed attempts in a row, for the growing wait.
    tries: u32,
    /// The Wi-Fi app left the network on purpose: wait for it to join again.
    paused: bool,
    /// Saved networks (SSID in hex) that failed since the last scan round.
    /// A refused handshake (JOIN_AUTH) is retried on later rounds too: an access
    /// point also repeats its first message when our answer was lost, so one 52
    /// does not prove the key is wrong (seen on the handset after a reboot).
    skip: Vec<String>,
    /// Profile ID and hex SSID of the saved network being joined.
    target: (u32, String),
    /// An auto scan finished: choose a network on the next tick.
    scanned: bool,
}

/// How many scan results Radio reports (targets/moto-g-pure/passive_scan.rs).
const SCAN_ROWS: u32 = 64;

/// Saved networks, as the Wi-Fi app writes them: one per line, most recently
/// joined first, the SSID in hex then
///   KEY                 WPA2: the PMK in hex
///   open                an open network
///   sae PMK|- CRED      WPA3-Personal: the PMK (for transition mode) and the
///                       credential with the password, in hex
///   eap CRED            802.1X: the credential, in hex
pub const SAVED: &str = "/data/networks";
/// How long after boot before the first look: Home turns Phone Internet back
/// on in its first seconds, and that wins over a saved network.
const FIRST_LOOK_NS: u64 = 8_000_000_000;
/// While joined, how often to check the link is still there.
const WATCH_NS: u64 = 30_000_000_000;

/// The wait after `tries` failed attempts in a row: 30 s, 60 s, ... up to 10 min.
fn backoff_ns(tries: u32) -> u64 {
    (30_000_000_000u64 << tries.saturating_sub(1).min(5)).min(600_000_000_000)
}

/// The profile ID Radio reports while it hosts Phone Internet (targets/moto-g-pure/radio.rs).
const HOSTING: u32 = 0x5245_4c59;

fn submit(m: Message) -> Result<u32, u32> {
    let r = m.call(sys::SLOT_RUNTIME);
    if r.op == OK {
        Ok(r.value)
    } else {
        Err(r.op)
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

fn bytes(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

/// The WIFI_SECRET pieces that hand `credential` to Radio.
fn pieces(credential: &[u8]) -> Vec<(Step, Message)> {
    credential
        .chunks(40)
        .enumerate()
        .map(|(i, chunk)| {
            let mut m = Message::new(EXECUTE, WIFI_SECRET, (i * 40) as u32);
            m.arg = credential.len() as u32;
            let n = chunk.len().min(32);
            m.data[..n].copy_from_slice(&chunk[..n]);
            if chunk.len() > 32 {
                m.tail[..chunk.len() - 32].copy_from_slice(&chunk[32..]);
            }
            (Step::Secret, m)
        })
        .collect()
}

/// Drop the credential Radio holds.
fn forget() -> (Step, Message) {
    (Step::Forget, Message::new(EXECUTE, WIFI_SECRET, 0))
}

/// What goes to Radio before a join: the credential's pieces, or the drop
/// of whatever Radio holds.
fn before_join(credential: Option<&[u8]>) -> Vec<(Step, Message)> {
    match credential {
        Some(c) => pieces(c),
        None => alloc::vec![forget()],
    }
}

/// The join request for `id`: its PMK (or none) and the wall clock.
fn join_message(id: u32, pmk: Option<[u8; 32]>, wall_s: u64) -> Message {
    let mut join = Message::new(EXECUTE, PROFILE, id);
    join.data = pmk.unwrap_or([0; 32]);
    join.tail = wall_s.to_le_bytes();
    join
}

/// The largest credential (targets/moto-g-pure/credential.rs MAX).
const CREDENTIAL_MAX: usize = 6144;

fn unhex(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 {
        return None;
    }
    let mut key = [0u8; 32];
    for (i, b) in key.iter_mut().enumerate() {
        *b = u8::from_str_radix(s.get(2 * i..2 * i + 2)?, 16).ok()?;
    }
    Some(key)
}

impl Wifi {
    pub(super) fn linked(&self) -> bool { self.connected != 0 && self.connected != HOSTING }

    fn read_scan(&mut self) {
        self.scan_rows.clear();
        for i in 0..SCAN_ROWS {
            let row = request(GET, SCAN, i);
            if row.op != OK || row.value == 0 { break; }
            self.scan_rows.push(row);
        }
        self.has_scan = true;
    }

    fn observe_profile(&mut self, p: &Message) {
        self.connected = p.value;
        self.radio_enabled = p.arg & 1 != 0;
        self.diagnostic = (p.arg & PROFILE_SWITCH != 0).then(|| p.data[..13].try_into().unwrap());
        self.observed_at = Some(sys::now_ns());
    }

    fn profile_stale(&self) -> bool {
        self.observed_at.is_none_or(|t| sys::now_ns().saturating_sub(t) >= 1_000_000_000)
    }

    /// Advance the running request and start the next one.
    fn poll(&mut self) {
        loop {
            if let Some((step, ticket)) = self.job {
                let key = if self.superseded && step == Step::Join {
                    RADIO_CANCEL
                } else if matches!(step, Step::Scan | Step::Join | Step::Leave)
                    && self.diagnostic.is_some() && self.profile_stale()
                {
                    PROFILE
                } else {
                    0
                };
                let mut p = Message::new(POLL, key, ticket).call(sys::SLOT_RUNTIME);
                // A credential piece is answered at once unless Radio is busy
                // (joining or rejoining): wait a little for it, not a loop turn.
                let mut spins = 0;
                while p.op == BUSY && matches!(step, Step::Secret | Step::Forget) && spins < 40 {
                    sys::pause();
                    spins += 1;
                    p = Message::new(POLL, 0, ticket).call(sys::SLOT_RUNTIME);
                }
                if p.op == BUSY {
                    if key == PROFILE && p.arg & PROFILE_SWITCH != 0 { self.observe_profile(&p); }
                    return;
                }
                self.job = None;
                if core::mem::take(&mut self.superseded) {
                    // The background ticket still owned its reply. The new
                    // user chain reads current Radio state before switching.
                    continue;
                }
                if matches!(step, Step::Check | Step::Snapshot | Step::PrepareJoin) && p.op == OK {
                    self.observe_profile(&p);
                }
                if step == Step::Snapshot { continue; }
                if step == Step::Scan && p.op == OK { self.read_scan(); }
                if matches!(step, Step::Join | Step::Leave | Step::Scan) {
                    self.observed_at = None;
                }
                if step == Step::PrepareJoin && p.op == OK {
                    if let Some((_, target)) = self.queue.back() {
                        if p.value != 0 && p.value != target.value && p.arg & PROFILE_SWITCH == 0 {
                            self.queue.push_front((Step::Scan, Message::new(EXECUTE, RADIO, 1)));
                            self.queue.push_front((Step::Leave, Message::new(EXECUTE, PROFILE, 0)));
                        }
                    }
                }
                // Dropping the credential is housekeeping: go on with the
                // chain whatever Radio said (none left: say nothing).
                if step == Step::Forget && (p.op != OK || self.queue.is_empty()) {
                    if self.queue.is_empty() && self.auto_job {
                        self.auto_job = false;
                        self.auto_done(step, p.op == OK, p.value);
                    }
                    continue;
                }
                if step == Step::Relay {
                    self.relay = Some((p.op, p.value, p.arg));
                    continue;
                }
                let ok = p.op == OK;
                if step == Step::Join && ok {
                    self.keys = (p.data[0], p.data[1]);
                }
                match step {
                    Step::Join if ok => self.connected = p.value,
                    Step::Leave if ok => self.connected = 0,
                    _ => {}
                }
                // A failed step ends the chain: a join after a failed leave would be refused.
                if !ok {
                    self.queue.clear();
                }
                if self.queue.is_empty() {
                    if self.auto_job {
                        self.auto_job = false;
                        self.auto_done(step, ok, if ok { 0 } else { p.value });
                    } else {
                        self.last = Some((step, ok, if ok { 0 } else { p.value }));
                    }
                }
            }
            let Some((step, m)) = self.queue.pop_front() else { return };
            match submit(m) {
                Ok(ticket) => self.job = Some((step, ticket)),
                Err(_) if step == Step::Snapshot => return,
                Err(_) if step == Step::Forget && !self.queue.is_empty() => continue,
                Err(code) => {
                    self.queue.clear();
                    if core::mem::take(&mut self.auto_job) {
                        self.auto_done(step, false, code);
                    } else {
                        self.last = Some((step, false, code));
                    }
                    return;
                }
            }
        }
    }

    fn start(&mut self, preempt: bool, steps: &[(Step, Message)]) -> String {
        self.poll();
        if let Some((step, _)) = self.job {
            if self.superseded || (step != Step::Snapshot && (!preempt || !self.auto_job)) {
                return String::from("error busy\n");
            }
            self.queue.clear();
            self.superseded = true;
            self.auto.target = Default::default();
            self.auto.next_ns = sys::now_ns() + WATCH_NS;
        }
        self.last = None;
        self.auto_job = false;
        self.auto.scanned = false;
        self.queue.extend(steps.iter().copied());
        self.poll();
        String::from("ok\n")
    }

    /// The auto-connector's turn, from the runtime's poll (every 50 ms or so).
    pub fn tick(&mut self, fs: &Files, now: u64, wall_s: u64) {
        self.wall_s = wall_s;
        self.poll();
        if self.auto.next_ns == 0 {
            self.auto.next_ns = now + FIRST_LOOK_NS;
        }
        if !self.relay_restored && now >= RELAY_RESTORE_NS && self.job.is_none() {
            self.relay_restored = true;
            let saved = fs.with(RELAY_SAVED, |d| String::from(core::str::from_utf8(d).unwrap_or(""))).unwrap_or_default();
            let mut w = saved.split_whitespace();
            if let (Some("on"), Some(code)) = (w.next(), w.next()) {
                if valid_relay_code(code.as_bytes()) {
                    log!("phone internet: turning it back on");
                    let mut m = Message::new(EXECUTE, RELAY, 1);
                    m.put_text(code.as_bytes());
                    self.queue.push_back((Step::Relay, m));
                    self.poll();
                }
            }
        }
        if self.job.is_some() || self.auto.paused || now < self.auto.next_ns {
            return;
        }
        let saved = fs.with(SAVED, |d| String::from(core::str::from_utf8(d).unwrap_or(""))).unwrap_or_default();
        let saved = saved.as_str();
        if core::mem::take(&mut self.auto.scanned) {
            self.auto_join(saved, now);
        } else if saved.trim().is_empty() {
            self.auto.next_ns = now + WATCH_NS;
        } else {
            self.auto_start(Step::Check, Message::new(GET, PROFILE, 0));
        }
        self.poll();
    }

    /// Queue an auto-connector request; poll() sends it.
    fn auto_start(&mut self, step: Step, m: Message) {
        self.auto_job = true;
        self.auto.next_ns = u64::MAX; // auto_done sets the next look
        self.queue.push_back((step, m));
    }

    /// After an auto scan: join the first saved network in range. `saved` is
    /// the Wi-Fi app's file (SAVED), most recently joined first.
    fn auto_join(&mut self, saved: &str, now: u64) {
        let pick = saved.lines().find_map(|line| {
            let mut w = line.split_whitespace();
            let ssid = w.next()?;
            let (key, credential, flags) = match w.next()? {
                "open" => (None, None, SCAN_OPEN),
                "sae" => {
                    let pmk = w.next().and_then(unhex);
                    (pmk, Some(bytes(w.next()?)?), SCAN_SAE | if pmk.is_some() { SCAN_WPA2 } else { 0 })
                }
                "eap" => (None, Some(bytes(w.next()?)?), SCAN_EAP),
                key => (Some(unhex(key)?), None, SCAN_WPA2),
            };
            if self.auto.skip.iter().any(|r| r == ssid) || credential.as_ref().is_some_and(|c| c.len() > CREDENTIAL_MAX) {
                return None;
            }
            self.scan_rows.iter()
                .find(|r| {
                    let text = r.text();
                    let n = text.iter().position(|&b| b == 0).unwrap_or(text.len()).min(32);
                    r.arg & flags != 0 && hex(&text[..n]) == ssid
                })
                .map(|r| (r.value, ssid, key, credential))
        });
        let Some((id, ssid, key, credential)) = pick else {
            self.auto.skip.clear();
            self.auto.tries += 1;
            self.auto.next_ns = now + backoff_ns(self.auto.tries);
            return;
        };
        self.auto.target = (id, String::from(ssid));
        self.queue.extend(before_join(credential.as_deref()));
        self.auto_start(Step::Join, join_message(id, key, self.wall_s).with_arg(RADIO_AUTO_JOIN));
    }

    /// An auto-connector request finished.
    fn auto_done(&mut self, step: Step, ok: bool, reason: u32) {
        let now = sys::now_ns();
        let (_, name) = core::mem::take(&mut self.auto.target);
        if matches!(step, Step::Join | Step::Secret) {
            log!("wifi: auto-join result {}", reason);
        }
        if step == Step::Check {
            if ok && self.connected == 0 && !self.diagnostic.is_some_and(|d| d[2] != 0) {
                // Nothing joined: scan first, as the handset joins only what its
                // last scan found.
                return self.auto_start(Step::Scan, Message::new(EXECUTE, RADIO, 1));
            }
            // Joined (or hosting Phone Internet, or Radio is busy): look again later.
            self.auto.next_ns = now + WATCH_NS;
            return;
        }
        if ok {
            // A scan: choose a network on the next tick. A join: watch the link.
            self.auto.scanned = step == Step::Scan;
            if step != Step::Scan {
                self.auto.tries = 0;
            }
            self.auto.next_ns = if step == Step::Scan { now } else { now + WATCH_NS };
            return;
        }
        if matches!(step, Step::Join | Step::Secret) {
            self.auto.skip.push(name);
            // Try the next saved network the last scan found.
            self.auto.scanned = true;
            self.auto.next_ns = now;
            return;
        }
        self.auto.tries += 1;
        self.auto.next_ns = now + backoff_ns(self.auto.tries);
    }

    /// Answer one "wifi ..." command; `admin`: from an app with the
    /// wifi-admin capability (policy.rs; Settings).
    pub fn command(&mut self, admin: bool, words: &mut core::str::SplitWhitespace) -> String {
        let sub = words.next();
        if matches!(sub, Some("join" | "leave" | "forget")) && !admin {
            return String::from("error denied: only Settings changes the network\n");
        }
        match sub {
            None | Some("state" | "info") => {
                self.poll();
                if self.job.is_none() && self.profile_stale() {
                    self.queue.push_back((Step::Snapshot, Message::new(GET, PROFILE, 0)));
                    self.poll();
                }
                if sub == Some("info") {
                    return match self.diagnostic {
                        Some(d) => format!("channel={} rssi={} rekeys={} reason={} gtk_install_seen={}\n", d[0], d[1] as i8,
                            u32::from_le_bytes(d[4..8].try_into().unwrap()), u32::from_le_bytes(d[8..12].try_into().unwrap()), d[12]),
                        None => String::from("unavailable\n"),
                    };
                }
                let visible = if self.superseded { self.queue.back().map(|q| q.0) } else { self.job.map(|j| j.0) };
                let state = match visible {
                    None | Some(Step::Check | Step::Snapshot) => "idle",
                    Some(Step::Scan) => "scanning",
                    Some(Step::Join | Step::Secret | Step::PrepareJoin) => "joining",
                    Some(Step::Forget) if self.queue.iter().any(|q| q.0 == Step::Join) => "joining",
                    Some(Step::Forget) if self.queue.iter().any(|q| q.0 == Step::Leave) => "leaving",
                    Some(Step::Forget) => "idle",
                    Some(Step::Leave) => "leaving",
                    Some(Step::Relay) => "idle",
                };
                let (last, result, reason) = match self.last {
                    None => ("-", "-", 0),
                    Some((s, ok, r)) => (s.name(), if ok { "ok" } else { "failed" }, r),
                };
                if self.connected != 0 && self.connected != HOSTING && self.name.0 != self.connected {
                    if let Some(n) = self.scan_rows.iter().find(|r| r.value == self.connected) {
                        let text = n.text();
                        let len = text.iter().position(|&b| b == 0).unwrap_or(text.len()).min(32);
                        self.name = (self.connected, text[..len].to_vec());
                    }
                }
                let ssid = if self.connected != 0 && self.name.0 == self.connected { hex(&self.name.1) } else { String::new() };
                let (keys, td) = if self.connected != 0 { self.keys } else { (0, 0) };
                let link = if self.diagnostic.is_some_and(|d| d[3] == 0) { "unavailable" }
                    else if self.diagnostic.is_some_and(|d| d[2] != 0) { "reconnecting" }
                    else if state == "joining" { "connecting" }
                    else if self.connected != 0 { "up" }
                    else if self.diagnostic.is_some() && !self.radio_enabled { "off" }
                    else { "down" };
                let target = if admin && self.auto_job && state == "joining" { self.auto.target.0 } else { 0 };
                let d = self.diagnostic.unwrap_or_default();
                let install = match self.diagnostic {
                    Some(d) if d[12] == 1 => " gtk_install_seen=1",
                    Some(_) => " gtk_install_seen=0",
                    None => "",
                };
                format!(
                    "state={} connected={} ssid={} hosting={} last={} result={} reason={} keys={} td={} auto={} link={} channel={} rssi={} rekeys={} deauth={} target={}{}\n",
                    state, self.connected, ssid, (self.connected == HOSTING) as u32, last, result, reason, keys, td, self.auto_job as u8, link,
                    d[0], d[1] as i8, u32::from_le_bytes(d[4..8].try_into().unwrap()), u32::from_le_bytes(d[8..12].try_into().unwrap()), target, install
                )
            }
            Some("scan") => self.start(admin, &[(Step::Scan, Message::new(EXECUTE, RADIO, 1))]),
            Some("list") => {
                self.poll();
                if !self.has_scan && self.job.is_none() { self.read_scan(); }
                let mut out = String::new();
                for r in &self.scan_rows {
                    let text = r.text();
                    let n = text.iter().position(|&b| b == 0).unwrap_or(text.len()).min(32);
                    let security = match (r.arg & SCAN_WPA2 != 0, r.arg & SCAN_SAE != 0) {
                        (true, true) => "wpa2-wpa3",
                        (true, false) => "wpa2",
                        (false, true) => "wpa3",
                        _ if r.arg & SCAN_EAP != 0 => "enterprise",
                        _ if r.arg & SCAN_OPEN != 0 => "open",
                        _ => "other",
                    };
                    out += &format!("id={} channel={} security={} ssid={}", r.value, r.arg & 0xff, security, hex(&text[..n]));
                    let signal = (r.arg >> 8) & 255;
                    if signal != 0 { out += &format!(" rssi={}", signal as i32 - 128); }
                    out.push('\n');
                }
                if out.is_empty() {
                    out.push('\n');
                }
                out
            }
            Some("join") => {
                let Some(id) = words.next().and_then(|w| w.parse::<u32>().ok()).filter(|&id| id != 0) else {
                    return String::from("error usage: wifi join ID [PMK|-] [CRED]\n");
                };
                let pmk = match words.next() {
                    None | Some("-") => None,
                    Some(k) => match unhex(k) {
                        Some(key) => Some(key),
                        None => return String::from("error the key is 64 hex digits\n"),
                    },
                };
                let credential = match words.next().map(bytes) {
                    None => None,
                    Some(Some(c)) if !c.is_empty() && c.len() <= CREDENTIAL_MAX => Some(c),
                    Some(_) => return String::from("error the credential is hex, at most 6144 bytes\n"),
                };
                let mut join = join_message(id, pmk, self.wall_s);
                let secret = before_join(credential.as_deref());
                let mut steps = Vec::new();
                steps.push((Step::PrepareJoin, Message::new(GET, PROFILE, 0)));
                steps.extend(secret);
                steps.push((Step::Join, join));
                let answer = self.start(admin, &steps);
                for step in &mut steps {
                    (step.1.data, step.1.tail) = ([0; 32], [0; 8]);
                }
                join.data = [0; 32];
                if answer == "ok\n" {
                    // The app chose a network: rejoin on its own again from now on.
                    self.auto.paused = false;
                    self.auto.skip.clear();
                    self.auto.tries = 0;
                }
                answer
            }
            Some("leave") => {
                let answer = self.start(admin, &[forget(), (Step::Leave, Message::new(EXECUTE, PROFILE, 0))]);
                if answer == "ok\n" {
                    self.auto.paused = true;
                }
                answer
            }
            Some("forget") => self.start(admin, &[forget()]),
            Some(_) => String::from("error usage: wifi [state|info|scan|list|join ID [PMK|-] [CRED]|leave|forget]\n"),
        }
    }

    /// Phone Internet ("relay" in /dev/violet/sys): the iPhone running Violet
    /// Relay joins a network this phone hosts and lends it cellular data.
    ///
    ///   relay              state=off|starting|waiting|joined|online|unavailable|busy failure=N
    ///   relay on CODE      host the network for a 12-character pairing code
    ///   relay off          stop hosting
    ///
    /// Only an app with wifi-admin (`admin`; Settings) may turn it on or off;
    /// Settings saves the choice in /data/relay, and the runtime turns it
    /// back on after a restart.
    pub fn relay(&mut self, admin: bool, words: &mut core::str::SplitWhitespace) -> String {
        let sub = words.next();
        if sub.is_some() && !admin {
            return String::from("error denied: only Settings changes Phone Internet\n");
        }
        self.poll();
        match sub {
            None => {
                let busy = self.job.is_some_and(|j| j.0 == Step::Relay);
                if self.job.is_none() {
                    self.queue.push_back((Step::Relay, Message::new(GET, RELAY, 0)));
                    self.poll();
                }
                let state = match self.relay {
                    _ if busy => "busy",
                    None => "busy",
                    Some((op, _, _)) if op != OK => "unavailable",
                    Some((_, RELAY_STARTING, _)) => "starting",
                    Some((_, RELAY_WAITING, _)) => "waiting",
                    Some((_, RELAY_JOINED, _)) => "joined",
                    Some((_, RELAY_ONLINE, _)) => "online",
                    Some(_) => "off",
                };
                format!("state={} failure={}\n", state, self.relay.map_or(0, |r| r.2))
            }
            Some("on") => {
                let Some(code) = words.next().filter(|c| valid_relay_code(c.as_bytes())) else {
                    return String::from("error usage: relay on CODE (12 of 0-9 A-F)\n");
                };
                if self.job.is_some() {
                    return String::from("error busy\n");
                }
                let mut m = Message::new(EXECUTE, RELAY, 1);
                m.put_text(code.as_bytes());
                self.relay = Some((OK, RELAY_STARTING, 0));
                self.queue.push_back((Step::Relay, m));
                self.poll();
                String::from("ok\n")
            }
            Some("off") => {
                if self.job.is_some() {
                    return String::from("error busy\n");
                }
                self.queue.push_back((Step::Relay, Message::new(EXECUTE, RELAY, 0)));
                self.poll();
                String::from("ok\n")
            }
            Some(_) => String::from("error usage: relay [on CODE|off]\n"),
        }
    }
}
