//! Settings › Wi-Fi: scan for networks, choose one, type its password (or,
//! for an Enterprise network, its sign-in) and join it.
//!
//! WPA2: the password is turned into the network's key here
//! (violet::wifi::pmk) and only the key goes to Radio. WPA3 (SAE) needs the
//! password itself, so for those Radio gets it too, in the network's
//! credential (violet::wifi::credential), with the key for transition mode.
//! Enterprise (802.1X): the credential carries the identity, the password or
//! client certificate, the authority the server's certificate must chain to
//! and the name it must carry; there is no way to skip that check.
//! Keys and credentials of joined networks are kept in /data/networks, so a
//! known network joins with one tap.
use std::time::{Duration, Instant};

use violet::keyboard::{self, Key, Keyboard};
use crate::wifi_ui::{self as ui, Field, Form, Hit, Page};
use violet::device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};
use violet::wifi::{self, credential, Network, Security};
use violet::{Canvas, Fonts};

const SAVED: &str = "/data/networks";

/// What a saved network joins with.
#[derive(Clone, Debug, PartialEq)]
enum Secret {
    Open,
    /// WPA2: its PMK.
    Psk([u8; 32]),
    /// WPA3-Personal: the PMK (transition mode) and the credential record.
    Sae(Option<[u8; 32]>, Vec<u8>),
    /// 802.1X: the credential record.
    Eap(Vec<u8>),
}

impl Secret {
    fn security(&self) -> Security {
        match self {
            Secret::Open => Security::Open,
            Secret::Psk(_) => Security::Wpa2,
            Secret::Sae(None, _) => Security::Wpa3,
            Secret::Sae(Some(_), _) => Security::Wpa2Wpa3,
            Secret::Eap(_) => Security::Enterprise,
        }
    }

    fn pmk(&self) -> Option<[u8; 32]> {
        match self {
            Secret::Psk(k) => Some(*k),
            Secret::Sae(k, _) => *k,
            _ => None,
        }
    }
    fn credential(&self) -> Option<&[u8]> {
        match self {
            Secret::Sae(_, c) | Secret::Eap(c) => Some(c),
            _ => None,
        }
    }
}

/// Known networks, most recently joined first. Stored one per line, the SSID
/// in hex and then "KEY" (WPA2), "open", "sae PMK|- CRED" or "eap CRED", all
/// in hex; the Open Runtime reads the same file (runtime/open/wifi.rs SAVED)
/// to rejoin them on its own after a restart.
#[derive(Clone, Default)]
struct Saved(Vec<(Vec<u8>, Secret)>);

impl Saved {
    fn load() -> Saved {
        Saved::parse(&std::fs::read_to_string(SAVED).unwrap_or_default())
    }
    /// The file's lines; a line that cannot be read is skipped, and only the
    /// first line for an SSID counts.
    fn parse(text: &str) -> Saved {
        let mut s = Saved::default();
        for line in text.lines() {
            let mut w = line.split_whitespace();
            let Some(ssid) = w.next().and_then(unhex) else { continue };
            let key32 = |k: &str| unhex(k).and_then(|k| <[u8; 32]>::try_from(k).ok());
            let key = match w.next() {
                Some("open") => Secret::Open,
                Some("sae") => {
                    let pmk = w.next().and_then(key32);
                    match w.next().and_then(unhex) {
                        Some(c) => Secret::Sae(pmk, c),
                        None => continue,
                    }
                }
                Some("eap") => match w.next().and_then(unhex) {
                    Some(c) => Secret::Eap(c),
                    None => continue,
                },
                Some(k) => match key32(k) {
                    Some(k) => Secret::Psk(k),
                    None => continue,
                },
                None => continue,
            };
            if s.get(&ssid).is_none() {
                s.0.push((ssid, key));
            }
        }
        s
    }
    /// The in-memory profile list changes only after its replacement has been saved.
    fn commit(&mut self, next: Saved, write: impl FnOnce(&str) -> std::io::Result<()>) -> std::io::Result<()> {
        write(&next.text())?;
        *self = next;
        Ok(())
    }
    /// Commit a user-requested replacement without changing join priority.
    fn edit_profile(&mut self, ssid: &[u8], key: Secret, write: impl FnOnce(&str) -> std::io::Result<()>) -> std::io::Result<()> {
        let mut next = self.clone();
        let entry = next.0.iter_mut().find(|(name, _)| name == ssid)
            .ok_or(std::io::ErrorKind::NotFound)?;
        entry.1 = match (&entry.1, key) {
            (Secret::Psk(_), key @ Secret::Psk(_)) => key,
            (Secret::Sae(old_pmk, old), Secret::Sae(pmk, record)) if old_pmk.is_some() == pmk.is_some() => {
                let flags = credential::parse(old).ok_or(std::io::ErrorKind::InvalidData)?.flags;
                let record = wifi::with_flags(&record, flags).ok_or(std::io::ErrorKind::InvalidData)?;
                Secret::Sae(pmk, record)
            }
            (Secret::Eap(old), Secret::Eap(record)) => {
                let previous = credential::parse(old).ok_or(std::io::ErrorKind::InvalidData)?;
                let next = credential::parse(&record).ok_or(std::io::ErrorKind::InvalidData)?;
                if previous.ssid != ssid || next.ssid != ssid ||
                    !matches!(next.method, credential::METHOD_TLS | credential::METHOD_PEAP) {
                    return Err(std::io::ErrorKind::InvalidInput.into());
                }
                Secret::Eap(wifi::with_flags(&record, previous.flags).ok_or(std::io::ErrorKind::InvalidData)?)
            }
            _ => return Err(std::io::ErrorKind::InvalidInput.into()),
        };
        self.commit(next, write)
    }

    fn text(&self) -> String {
        self.0
            .iter()
            .map(|(ssid, key)| match key {
                Secret::Psk(k) => format!("{} {}\n", wifi::hex(ssid), wifi::hex(k)),
                Secret::Open => format!("{} open\n", wifi::hex(ssid)),
                Secret::Sae(k, c) => format!("{} sae {} {}\n", wifi::hex(ssid), k.map_or("-".to_string(), |k| wifi::hex(&k)), wifi::hex(c)),
                Secret::Eap(c) => format!("{} eap {}\n", wifi::hex(ssid), wifi::hex(c)),
            })
            .collect()
    }
    fn get(&self, ssid: &[u8]) -> Option<&Secret> {
        self.0.iter().find(|(s, _)| s == ssid).map(|(_, k)| k)
    }
    fn contains(&self, ssid: &[u8]) -> bool {
        self.get(ssid).is_some()
    }
    /// Keep `ssid` (with its key) as the most recently joined network.
    fn put_first(&mut self, ssid: &[u8], key: Secret) {
        self.remove(ssid);
        self.0.insert(0, (ssid.to_vec(), key));
    }
    fn remove(&mut self, ssid: &[u8]) -> bool {
        let before = self.0.len();
        self.0.retain(|(s, _)| s != ssid);
        self.0.len() != before
    }
}

fn current_target(selected: &Network, rows: Vec<Network>) -> Option<Network> {
    rows.into_iter().find(|row| row.id != 0 && row.ssid == selected.ssid && row.security == selected.security)
}

fn persist_profiles(contents: &str) -> std::io::Result<()> {
    let staging = "/data/settings.wifi-edit";
    let result = std::fs::write(staging, contents).and_then(|()| std::fs::rename(staging, SAVED));
    if result.is_err() { let _ = std::fs::remove_file(staging); }
    result
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    (s.len() % 2 == 0).then_some(())?;
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

/// What a tap on a network joins with, without asking: its saved secret if
/// that fits the network's security, or nothing for an open one.
fn one_tap(security: Security, saved: Option<Secret>) -> Option<Secret> {
    match (security, saved) {
        (Security::Open, _) => Some(Secret::Open),
        (Security::Wpa2, Some(key @ Secret::Psk(_))) => Some(key),
        // A WPA2 key also joins a transition-mode network: Radio is told to
        // drop any WPA3 password it holds and joins with WPA2.
        (Security::Wpa2Wpa3, Some(key @ Secret::Psk(_))) => Some(key),
        (Security::Wpa3 | Security::Wpa2Wpa3 | Security::Wpa2, Some(key @ Secret::Sae(..))) => Some(key),
        (Security::Enterprise, Some(key @ Secret::Eap(_))) => Some(key),
        _ => None,
    }
}

/// The secret a typed password makes for `net`, or the error to show (None:
/// nothing to say, the record could not be made). WPA2 needs the key;
/// transition mode the key and the password (Radio tries WPA3, then WPA2 on
/// the same access point); WPA3 only the password.
fn typed_key(net: &Network, text: &str) -> Result<Secret, Option<String>> {
    let wpa3_only = net.security == Security::Wpa3;
    if !(if wpa3_only { wifi::valid_sae_password(text) } else { wifi::valid_passphrase(text) }) {
        return Err(Some(format!("{} passwords have {} to 63 characters", net.security.label(), if wpa3_only { 1 } else { 8 })));
    }
    let pmk = (!wpa3_only).then(|| wifi::pmk(&net.ssid, text));
    match net.security {
        Security::Wpa2 => Ok(Secret::Psk(pmk.unwrap())),
        _ => wifi::sae_credential(&net.ssid, text, 0).map(|c| Secret::Sae(pmk, c)).ok_or(None),
    }
}

/// The secret to save after a join with `key` that Radio reports as key
/// management `keys` with Transition Disable bits `td`: joined with SAE, or
/// told to use WPA3 only, the network is marked as taking WPA3
/// (FLAG_SAE_ONLY), so its password is never offered to a WPA2-only access
/// point again.
fn joined_key(key: Secret, keys: u32, td: u32) -> Secret {
    match key {
        Secret::Sae(pmk, c) if keys == 8 || td & 1 != 0 => Secret::Sae(pmk, wifi::with_flags(&c, credential::FLAG_SAE_ONLY).unwrap_or(c)),
        key => key,
    }
}

/// A join this app asked for.
struct Joining {
    net: Network,
    key: Secret,
    /// False for a one-tap join using a saved key.
    from_form: bool,
}

struct JoinFailure {
    ssid: Vec<u8>,
    security: Security,
    code: u32,
}

impl JoinFailure {
    fn matches(&self, net: &Network) -> bool {
        self.ssid == net.ssid && self.security == net.security
    }
}

/// Only update the form that initiated the operation if it is still open.
fn show_form_failure(page: &mut Page, target: &Network, why: &str) -> bool {
    match page {
        Page::Enterprise { net, error, .. } | Page::Password { net, error, .. }
            if net.ssid == target.ssid && net.security == target.security => {
                *error = Some(why.into());
                true
            }
        _ => false,
    }
}

struct Touch {
    start: (i32, i32),
    /// Where the finger was last seen: a lift reports no position of its own.
    last: (i32, i32),
    scroll0: i32,
    dragging: bool,
}

pub struct App {
    /// The person went back to the Settings menu.
    pub exit: bool,
    page: Page,
    nets: Vec<Network>,
    state: wifi::State,
    saved: Saved,
    joining: Option<Joining>,
    last_failure: Option<JoinFailure>,
    /// A leave this app asked for.
    leaving: bool,
    scanning: bool,
    message: Option<String>,
    scroll: i32,
    touch: Option<Touch>,
    pressed: Option<Hit>,
    keyboard: Keyboard,
    /// When the backspace key went down, for repeating while held.
    held_back: Option<Instant>,
    started: Instant,
}

impl App {
    pub fn new() -> App {
        let mut app = App {
            exit: false,
            page: Page::List,
            nets: Vec::new(),
            state: wifi::state(),
            saved: Saved::load(),
            joining: None,
            last_failure: None,
            leaving: false,
            scanning: false,
            message: None,
            scroll: 0,
            touch: None,
            pressed: None,
            keyboard: Keyboard::default(),
            held_back: None,
            started: Instant::now(),
        };
        app.refresh_networks();
        println!("wifi: ready, {} saved networks", app.saved.0.len());
        app
    }

    /// Coming (back) to the Wi-Fi page.
    pub fn enter(&mut self) {
        self.exit = false;
        self.page = Page::List;
        self.pressed = None;
        self.keyboard.pressed = None;
        self.refresh();
        self.message = None;
        self.scan();
    }

    pub fn draw(&self, c: &mut Canvas, f: &Fonts) {
        ui::draw(c, f, &self.view());
    }

    /// Wants frequent redraws: a spinner turns or backspace repeats.
    pub fn animating(&self) -> bool {
        self.busy() || self.held_back.is_some()
    }

    /// The periodic part of the loop: repeat backspace, follow the runtime.
    /// True when the screen needs drawing.
    pub fn tick(&mut self, last_poll: &mut Instant) -> bool {
        let mut dirty = false;
        if let Some(t) = self.held_back {
            if t.elapsed() > Duration::from_millis(450) {
                self.type_key(Key::Back);
                self.held_back = Some(t + Duration::from_millis(70));
                dirty = true;
            }
        }
        if last_poll.elapsed() >= if self.busy() { Duration::from_millis(250) } else { Duration::from_secs(3) } {
            *last_poll = Instant::now();
            dirty |= self.refresh();
        }
        dirty | self.busy()
    }

    /// The current Wi-Fi state for the Settings menu.
    pub fn summary() -> String {
        let s = wifi::state();
        match s.link.as_str() {
            "unavailable" => return "Wi-Fi unavailable".into(),
            "off" => return "Wi-Fi off".into(),
            "reconnecting" => return "Reconnecting…".into(),
            "connecting" => return "Connecting…".into(),
            _ => {}
        }
        if s.hosting {
            "Phone Internet".into()
        } else if s.connected != 0 && !s.ssid.is_empty() {
            String::from_utf8_lossy(&s.ssid).into_owned()
        } else if s.connected != 0 {
            "Connected".into()
        } else {
            "Not connected".into()
        }
    }

    fn view(&self) -> ui::View<'_> {
        ui::View {
            page: &self.page,
            nets: &self.nets,
            state: &self.state,
            connected_name: String::from_utf8_lossy(&self.state.ssid).into_owned(),
            hosting: self.state.hosting,
            busy: self.state.busy.as_deref(),
            joining: self.joining.as_ref().map(|j| j.net.id),
            saved: self.saved.0.iter().map(|(s, _)| s.as_slice()).collect(),
            message: self.message.as_deref(),
            detail_failure: match &self.page {
                Page::Details { net } => self.last_failure.as_ref().filter(|e| e.matches(net)).map(|e| e.code),
                _ => None,
            },
            scroll: self.scroll,
            pressed: self.pressed,
            keyboard: &self.keyboard,
            phase: (self.started.elapsed().as_millis() % 1000) as f32 / 1000.0,
        }
    }

    fn busy(&self) -> bool {
        self.state.busy.is_some() || self.joining.is_some() || self.leaving || self.scanning
    }

    fn refresh_networks(&mut self) {
        self.replace_networks(wifi::networks());
    }

    fn replace_networks(&mut self, mut rows: Vec<Network>) {
        for (ssid, key) in &self.saved.0 {
            if rows.iter().any(|n| n.ssid == *ssid) { continue; }
            let security = key.security();
            rows.push(Network { id: 0, ssid: ssid.clone(), channel: 0, rssi: None, security });
        }
        if let Some(Hit::Row(i) | Hit::Inspect(i)) = self.pressed {
            // A scan can finish between touch-down and lift. Cancel the tap if
            // the row now names another network or changed to/from saved-only.
            let same_row = self.nets.get(i).zip(rows.get(i)).is_some_and(|(old, new)| {
                old.ssid == new.ssid && old.security == new.security && (old.id == 0) == (new.id == 0)
            });
            if !same_row { self.pressed = None; }
        }
        self.nets = rows;
    }

    fn user_busy(&self) -> bool {
        self.joining.is_some() || self.leaving || self.scanning || (self.state.busy.is_some() && !self.state.auto)
    }

    fn scan(&mut self) {
        if self.user_busy() {
            return;
        }
        match wifi::scan() {
            Ok(()) => {
                self.scanning = true;
                self.state.busy = Some("scanning".into());
                println!("wifi: scanning");
            }
            Err(e) if e == "busy" => {} // the runtime is already rejoining a saved network
            Err(e) => self.message = Some(format!("Couldn't scan: {e}")),
        }
    }

    fn join(&mut self, net: Network, key: Secret, from_form: bool) {
        if self.user_busy() {
            return;
        }
        let Some(net) = current_target(&net, wifi::networks()) else {
            self.page = Page::List;
            self.refresh_networks();
            self.message = Some("Network changed or is out of range. Scan again.".into());
            return;
        };
        println!("wifi: joining");
        match wifi::join(net.id, key.pmk().as_ref(), key.credential()) {
            Ok(()) => {
                self.message = None;
                self.state.busy = Some("joining".into());
                self.joining = Some(Joining { net, key, from_form });
            }
            Err(e) if e == "busy" => self.message = Some("Wi-Fi is busy. Try again in a moment.".into()),
            Err(e) => self.message = Some(format!("Couldn't connect: {e}")),
        }
    }

    /// A tap on a network in the list.
    fn choose(&mut self, i: usize) {
        let Some(net) = self.nets.get(i).cloned() else { return };
        if self.user_busy() {
            return;
        }
        if self.state.is_joined(&net) || net.id == 0 {
            self.page = Page::Details { net };
            return;
        }
        let saved = self.saved.get(&net.ssid).cloned();
        if let Some(key) = one_tap(net.security, saved) {
            return self.join(net, key, false);
        }
        match net.security {
            s if s.personal() => self.ask_password(net, String::new(), None),
            Security::Enterprise => self.ask_sign_in(net),
            _ => {
                self.message = Some(format!("{} uses security this phone can't join", net.name()));
            }
        }
    }

    fn ask_password(&mut self, net: Network, text: String, error: Option<String>) {
        self.keyboard = Keyboard::default();
        self.page = Page::Password { net, text, show: false, error, save_only: false };
    }

    fn ask_sign_in(&mut self, net: Network) {
        self.keyboard = Keyboard::default();
        let mut form = Form { certs: wifi::certificates(), focus: Some(Field::Identity), ..Default::default() };
        form.authority = (!form.certs.is_empty()).then_some(0);
        form.client = form.clients().first().copied();
        self.page = Page::Enterprise { net, form, error: None };
    }

    /// The credential the Enterprise page describes.
    fn sign_in(net: &Network, form: &Form) -> Option<Vec<u8>> {
        let ca = &form.certs.get(form.authority?)?.der;
        let identity = form.identity.trim();
        let outer = if form.tls { identity.to_string() } else { wifi::anonymous(identity) };
        let client = form.client.and_then(|i| form.certs.get(i));
        let c = credential::Credential {
            ssid: &net.ssid,
            method: if form.tls { credential::METHOD_TLS } else { credential::METHOD_PEAP },
            password: if form.tls { b"" } else { form.password.as_bytes() },
            identity: identity.as_bytes(),
            outer: outer.as_bytes(),
            ca,
            server: form.server.trim().as_bytes(),
            cert: if form.tls { client.map_or(&[][..], |c| &c.der[..]) } else { b"" },
            key: if form.tls { client.and_then(|c| c.key.as_deref()).unwrap_or(b"") } else { b"" },
            flags: 0,
        };
        wifi::record(&c)
    }

    /// Follow the runtime's Wi-Fi state; true when something on screen changed.
    fn refresh(&mut self) -> bool {
        let s = wifi::state();
        let was = std::mem::replace(&mut self.state, s);
        let finished = self.state.busy.is_none();
        let mut changed = was != self.state;
        // An auto-scan may go straight into a join between two UI refreshes.
        let auto_target_changed = self.state.target.is_some() && self.state.target != was.target;
        if (auto_target_changed || (finished && was.busy.is_some())) &&
            !self.scanning && self.joining.is_none() && !self.leaving {
            self.refresh_networks();
            self.scroll = self.scroll.min(ui::max_scroll(&self.nets));
            changed = true;
        }
        if finished && self.scanning {
            self.scanning = false;
            match &self.state.last {
                Some((what, false, code)) if what == "scan" => {
                    self.message = Some(if *code == 3 { "Wi-Fi is unavailable right now".into() } else { "Scanning didn't work. Try again.".into() });
                }
                _ => {}
            }
            self.refresh_networks();
            self.scroll = self.scroll.min(ui::max_scroll(&self.nets));
            println!("wifi: found {} networks", self.nets.len());
            changed = true;
        }
        if finished && self.leaving {
            self.leaving = false;
            self.refresh_networks();
            self.message = Some(if self.state.connected == 0 { "Disconnected".into() } else { "Couldn't disconnect".into() });
            if matches!(self.page, Page::Details { .. }) {
                self.page = Page::List;
            }
            changed = true;
        }
        if finished && self.joining.is_some() {
            let j = self.joining.take().unwrap();
            self.refresh_networks();
            self.scroll = self.scroll.min(ui::max_scroll(&self.nets));
            let ok = self.state.connected != 0
                && matches!(&self.state.last, Some((what, true, _)) if what == "join");
            if ok {
                self.join_succeeded(j, persist_profiles);
            } else {
                let code = self.state.last.as_ref().map_or(0, |l| l.2);
                println!("wifi: join failed ({code})");
                let why = wifi::reason(code);
                if matches!(&self.state.last, Some((what, false, _)) if what == "join") {
                    self.last_failure = Some(JoinFailure { ssid: j.net.ssid.clone(), security: j.net.security, code });
                }
                // Only a refused handshake (52) means the password may be wrong. The
                // saved key stays saved either way: a timeout or a weak signal must
                // not lose it, and a new password replaces it only once it works.
                if !j.from_form && code == 52 && j.net.security.personal() && self.saved.contains(&j.net.ssid) {
                    self.ask_password(j.net, String::new(), Some("The saved password didn't work. Enter it again.".into()));
                } else if !j.from_form || !show_form_failure(&mut self.page, &j.net, why) {
                    self.message = Some(why.into());
                }
            }
            changed = true;
        }
        changed
    }

    fn join_succeeded(&mut self, j: Joining, write: impl FnOnce(&str) -> std::io::Result<()>) {
        println!("wifi: joined");
        if self.last_failure.as_ref().is_some_and(|e| e.matches(&j.net)) {
            self.last_failure = None;
        }
        let key = joined_key(j.key, self.state.keys, self.state.transition_disable);
        let mut next = self.saved.clone();
        next.put_first(&j.net.ssid, key);
        self.message = self.saved.commit(next, write).err().map(|_| "Couldn't save this network".into());
        self.page = Page::List;
    }

    fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        if violet::HOME_BOX.contains(x, y) {
            return Some(Hit::Home);
        }
        match &self.page {
            Page::List => {
                if ui::SCAN.contains(x, y) {
                    return Some(Hit::Scan);
                }
                if (ui::LIST_TOP..ui::LIST_BOTTOM).contains(&y) {
                    return (0..self.nets.len()).find(|&i| ui::row_rect(&self.nets, i, self.scroll).contains(x, y)).map(|i| {
                        if self.saved.contains(&self.nets[i].ssid) && x >= ui::row_rect(&self.nets, i, self.scroll).x1 - 96 {
                            Hit::Inspect(i)
                        } else { Hit::Row(i) }
                    });
                }
                None
            }
            Page::Enterprise { .. } => {
                if ui::FORM_CONNECT.contains(x, y) {
                    return Some(Hit::Connect);
                }
                (0..ui::FIELDS.len()).find(|&i| ui::field_rect(i).contains(x, y)).map(Hit::Field)
            }
            Page::Password { .. } => {
                if ui::SHOW.contains(x, y) {
                    Some(Hit::Show)
                } else if ui::CONNECT.contains(x, y) {
                    Some(Hit::Connect)
                } else {
                    None
                }
            }
            Page::Details { net } => {
                let here = self.state.is_joined(net);
                if self.saved.contains(&net.ssid) && (net.security.personal() || net.security == Security::Enterprise) && ui::EDIT.contains(x, y) {
                    Some(Hit::Edit)
                } else if !here && net.id != 0 && self.saved.contains(&net.ssid) && ui::DISCONNECT.contains(x, y) {
                    Some(Hit::ConnectSaved)
                } else if here && ui::DISCONNECT.contains(x, y) {
                    Some(Hit::Disconnect)
                } else if !self.busy() && self.saved.contains(&net.ssid) && ui::FORGET.contains(x, y) {
                    Some(Hit::Forget)
                } else {
                    None
                }
            }
        }
    }

    fn activate(&mut self, hit: Hit) {
        match hit {
            Hit::Home => match self.page {
                Page::List => self.exit = true,
                _ => self.page = Page::List,
            },
            Hit::Scan => {
                self.message = None;
                self.scan();
            }
            Hit::Inspect(i) => {
                if let Some(net) = self.nets.get(i).cloned() { self.page = Page::Details { net }; }
            }
            Hit::ConnectSaved => {
                if let Page::Details { net } = &self.page {
                    if let Some(i) = self.nets.iter().position(|n| n.id != 0 && n.ssid == net.ssid && n.security == net.security) {
                        self.choose(i);
                    }
                }
            }
            Hit::Edit => {
                if self.user_busy() { return; }
                if let Page::Details { net } = &self.page {
                    let save_only = net.id == 0 || self.state.is_joined(net);
                    let mut net = net.clone();
                    if net.security == Security::Enterprise {
                        let Some(Secret::Eap(record)) = self.saved.get(&net.ssid) else { return };
                        let Some(profile) = credential::parse(record) else { return };
                        let certs = wifi::certificates();
                        let form = Form {
                            save_only: true,
                            tls: profile.method == credential::METHOD_TLS,
                            identity: String::from_utf8_lossy(profile.identity).into_owned(),
                            server: String::from_utf8_lossy(profile.server).into_owned(),
                            authority: certs.iter().position(|c| c.der == profile.ca),
                            client: certs.iter().position(|c| c.der == profile.cert && c.key.as_deref() == Some(profile.key)),
                            certs, focus: Some(Field::Identity), ..Default::default()
                        };
                        self.keyboard = Keyboard::default();
                        self.page = Page::Enterprise { net, form, error: None };
                        return;
                    }
                    if save_only {
                        let Some(key) = self.saved.get(&net.ssid) else { return };
                        net.security = key.security();
                        if !net.security.personal() { return; }
                    }
                    self.keyboard = Keyboard::default();
                    self.page = Page::Password { net, text: String::new(), error: None, show: false, save_only };
                }
            }
            Hit::Row(i) => self.choose(i),
            Hit::Show => {
                if let Page::Password { show, .. } = &mut self.page {
                    *show = !*show;
                }
            }
            Hit::Connect => {
                if self.user_busy() {
                    return;
                }
                if let Page::Enterprise { net, form, error } = &mut self.page {
                    if !form.ready() {
                        return;
                    }
                    let Some(record) = Self::sign_in(net, form) else {
                        *error = Some("Those details don't fit: a name has at most 64 characters".into());
                        return;
                    };
                    if form.save_only {
                        if self.saved.edit_profile(&net.ssid, Secret::Eap(record), persist_profiles).is_err() {
                            *error = Some("Couldn't save sign-in details. Try again.".into());
                            return;
                        }
                        self.page = Page::List;
                        self.message = Some("Sign-in details saved for the next connection".into());
                        return;
                    }
                    let net = net.clone();
                    self.join(net, Secret::Eap(record), true);
                    return;
                }
                let Page::Password { net, text, error, save_only, .. } = &mut self.page else { return };
                let key = match typed_key(net, text) {
                    Ok(key) => key,
                    Err(e) => {
                        *error = e;
                        return;
                    }
                };
                *error = None;
                if *save_only {
                    let result = self.saved.edit_profile(&net.ssid, key, persist_profiles);
                    if result.is_err() {
                        *error = Some("Couldn't save the password. Try again.".into());
                        return;
                    }
                    self.page = Page::List;
                    self.message = Some("Password saved for the next connection".into());
                    return;
                }
                let net = net.clone();
                self.join(net, key, true);
            }
            Hit::Field(i) => {
                let Page::Enterprise { form, error, .. } = &mut self.page else { return };
                *error = None;
                match ui::FIELDS[i] {
                    Field::Method => {
                        form.tls = !form.tls;
                        if form.focus == Some(Field::Secret) && form.tls {
                            form.focus = None;
                        }
                    }
                    Field::Authority if !form.certs.is_empty() => {
                        form.authority = Some(form.authority.map_or(0, |a| (a + 1) % form.certs.len()));
                    }
                    Field::Secret if form.tls => {
                        let clients = form.clients();
                        let at = clients.iter().position(|&c| Some(c) == form.client).map_or(0, |p| (p + 1) % clients.len().max(1));
                        form.client = clients.get(at).copied();
                    }
                    Field::Authority => {}
                    field => form.focus = Some(field),
                }
            }
            Hit::Disconnect => {
                if self.user_busy() {
                    return;
                }
                match wifi::leave() {
                    Ok(()) => {
                        self.leaving = true;
                        self.state.busy = Some("leaving".into());
                    }
                    Err(e) => self.message = Some(format!("Couldn't disconnect: {e}")),
                }
            }
            Hit::Forget => self.forget(persist_profiles),
        }
    }

    fn forget(&mut self, write: impl FnOnce(&str) -> std::io::Result<()>) {
        // A pending join can still finish and move this profile to the front.
        if self.busy() { return; }
        let Page::Details { net } = &self.page else { return };
        let net = net.clone();
        let mut next = self.saved.clone();
        if !next.remove(&net.ssid) { return; }
        if self.saved.commit(next, write).is_err() {
            self.message = Some("Couldn't forget this network".into());
            self.page = Page::List;
            return;
        }
        if self.last_failure.as_ref().is_some_and(|e| e.matches(&net)) {
            self.last_failure = None;
        }
        self.refresh_networks();
        if self.state.is_joined(&net) && wifi::leave().is_ok() {
            self.leaving = true;
            self.state.busy = Some("leaving".into());
        } else {
            // Radio may still hold its password from a join that failed.
            let _ = wifi::forget();
            self.page = Page::List;
        }
    }

    /// A Bluetooth keyboard's key, into the field being typed (the same as a tap).
    pub fn hardware_key(&mut self, key: Key) {
        if key == Key::Go {
            if matches!(self.page, Page::Password { .. }) {
                self.activate(Hit::Connect);
            }
            return;
        }
        self.type_key(key);
    }

    fn type_key(&mut self, key: Key) {
        if self.joining.is_some() {
            return;
        }
        if let Page::Enterprise { form, error, .. } = &mut self.page {
            let (text, max) = match form.focus {
                Some(Field::Identity) => (&mut form.identity, credential::NAME_MAX),
                Some(Field::Secret) if !form.tls => (&mut form.password, credential::PASSWORD_MAX),
                Some(Field::Server) => (&mut form.server, credential::NAME_MAX),
                _ => return,
            };
            if self.keyboard.press(key, text, max) && key != Key::Shift && !matches!(key, Key::Page(_)) {
                *error = None;
            }
            return;
        }
        if let Page::Password { text, error, .. } = &mut self.page {
            if self.keyboard.press(key, text, 63) && key != Key::Shift && !matches!(key, Key::Page(_)) {
                *error = None;
            }
        }
    }

    pub fn touch(&mut self, kind: u16, x: i32, y: i32) {
        let typing = matches!(self.page, Page::Password { .. }) || matches!(&self.page, Page::Enterprise { form, .. } if form.focus.is_some());
        let on_keys = typing && y >= keyboard::TOP;
        match kind {
            TOUCH_DOWN => {
                self.touch = Some(Touch { start: (x, y), last: (x, y), scroll0: self.scroll, dragging: false });
                if on_keys {
                    self.keyboard.pressed = self.keyboard.key_at(x, y);
                    if self.keyboard.pressed == Some(Key::Back) {
                        self.held_back = Some(Instant::now());
                        self.type_key(Key::Back);
                    }
                } else {
                    self.pressed = self.hit(x, y);
                }
            }
            TOUCH_MOVE => {
                if let Some(t) = &mut self.touch {
                    t.last = (x, y);
                }
                let from_keys = typing && self.touch.as_ref().is_some_and(|t| t.start.1 >= keyboard::TOP);
                if from_keys {
                    let k = self.keyboard.key_at(x, y);
                    if k != self.keyboard.pressed {
                        self.held_back = None;
                    }
                    self.keyboard.pressed = k;
                    return;
                }
                let Some(t) = &mut self.touch else { return };
                if matches!(self.page, Page::List) && (y - t.start.1).abs() > 18 {
                    t.dragging = true;
                    self.pressed = None;
                    self.scroll = (t.scroll0 - (y - t.start.1)).clamp(0, ui::max_scroll(&self.nets));
                } else if !t.dragging && self.pressed != self.hit(x, y) {
                    self.pressed = None;
                }
            }
            TOUCH_UP => {
                self.held_back = None;
                if let Some(k) = self.keyboard.pressed.take() {
                    if k != Key::Back {
                        self.type_key(k);
                    }
                    self.touch = None;
                    return;
                }
                let Some(t) = self.touch.take() else { return };
                if let Some(h) = self.pressed.take() {
                    if !t.dragging && self.hit(t.last.0, t.last.1) == Some(h) {
                        self.activate(h);
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn net(security: Security) -> Network {
        Network { id: 7, rssi: None, channel: 6, security, ssid: b"Home".to_vec() }
    }

    fn test_app() -> App {
        App {
            exit: false, page: Page::List, nets: Vec::new(), state: wifi::State::default(), saved: Saved::default(),
            joining: None, last_failure: None, leaving: false, scanning: false, message: None,
            scroll: 0, touch: None, pressed: None, keyboard: Keyboard::default(),
            held_back: None, started: Instant::now(),
        }
    }

    #[test]
    fn radio_disconnect_history_stays_visible_across_profiles_and_link_loss() {
        let mut app = test_app();
        let first = net(Security::Wpa2);
        let other = Network { id: 9, ssid: b"Other".to_vec(), ..first.clone() };
        let fonts = Fonts::load();
        let history = |app: &App| {
            let mut canvas = Canvas::new(violet::W, violet::H);
            app.draw(&mut canvas, &fonts);
            // Only the history section above the buttons, after the last live link row.
            let top = (ui::DISCONNECT.y0 - 122) as usize * violet::W;
            let end = ui::DISCONNECT.y0 as usize * violet::W;
            canvas.px[top..end].to_vec()
        };
        app.page = Page::Details { net: first.clone() };
        let empty = history(&app);
        app.state.deauth = 4;
        let disconnected = history(&app);
        assert!(disconnected != empty, "the reason must be visible even with no connection");

        app.state.connected = other.id;
        app.state.ssid = other.ssid.clone();
        app.state.channel = 6;
        app.state.rssi = Some(-55);
        app.state.gtk_install_seen = true;
        assert!(history(&app) == disconnected, "viewing another profile keeps the radio history");
        app.page = Page::Details { net: other };
        assert!(history(&app) == disconnected, "live link rows stay clear of the history section");
        app.state.deauth = 0;
        assert!(history(&app) == empty, "an absent reason leaves the section hidden");
    }

    #[test]
    fn rollback_card_replaces_the_pending_target_with_reconnecting() {
        let mut app = test_app();
        let target = net(Security::Wpa2);
        app.joining = Some(Joining { net: target.clone(), key: Secret::Psk([1; 32]), from_form: false });
        app.state.busy = Some("joining".into());
        app.state.link = "connecting".into();
        assert_eq!(ui::status_card(&app.view(), Some(&target)), ("Connecting…".into(), target.name(), true));

        app.state.link = "reconnecting".into();
        assert_eq!(ui::status_card(&app.view(), Some(&target)), ("Reconnecting…".into(), String::new(), false));
        assert_eq!(ui::status_card(&app.view(), None), ("Reconnecting…".into(), String::new(), false));
    }

    #[test]
    fn pending_join_keeps_forget_disabled_until_its_completion() {
        let mut app = test_app();
        let target = net(Security::Wpa2);
        app.saved.put_first(&target.ssid, Secret::Psk([1; 32]));
        app.page = Page::Details { net: target.clone() };
        app.joining = Some(Joining { net: target.clone(), key: Secret::Psk([2; 32]), from_form: true });
        let (x, y) = (ui::FORGET.x0 + 1, ui::FORGET.y0 + 1);
        assert_eq!(app.hit(x, y), None);
        app.forget(|_| panic!("a disabled Forget must leave storage alone"));
        assert_eq!(app.saved.get(&target.ssid), Some(&Secret::Psk([1; 32])));
        assert!(matches!(app.page, Page::Details { .. }));

        let finished = app.joining.take().unwrap();
        app.join_succeeded(finished, |_| Ok(()));
        assert_eq!(app.saved.get(&target.ssid), Some(&Secret::Psk([2; 32])));
        app.page = Page::Details { net: target };
        assert_eq!(app.hit(x, y), Some(Hit::Forget));
    }

    #[test]
    fn failed_storage_preserves_join_priority_and_forget_keeps_the_profile_connected() {
        let mut app = test_app();
        let target = net(Security::Wpa2);
        app.saved.put_first(&target.ssid, Secret::Psk([1; 32]));
        app.saved.put_first(b"Other", Secret::Open);
        let before = app.saved.text();
        app.state.connected = target.id;
        app.state.ssid = target.ssid.clone();
        app.join_succeeded(Joining { net: target.clone(), key: Secret::Psk([2; 32]), from_form: true }, |text| {
            let next = Saved::parse(text);
            assert_eq!(next.0[0], (target.ssid.clone(), Secret::Psk([2; 32])));
            Err(std::io::ErrorKind::Other.into())
        });
        assert_eq!(app.saved.text(), before);
        assert_eq!(app.message.as_deref(), Some("Couldn't save this network"));

        app.page = Page::Details { net: target.clone() };
        app.last_failure = Some(JoinFailure { ssid: target.ssid.clone(), security: target.security, code: 52 });
        app.forget(|text| {
            assert_eq!(Saved::parse(text).0, vec![(b"Other".to_vec(), Secret::Open)]);
            Err(std::io::ErrorKind::Other.into())
        });
        assert_eq!(app.saved.text(), before);
        assert!(app.state.is_joined(&target));
        assert!(!app.leaving && app.last_failure.is_some());
        assert_eq!(app.message.as_deref(), Some("Couldn't forget this network"));
    }

    #[test]
    fn delayed_enterprise_error_keeps_back_navigation_and_the_form_being_edited() {
        let target = net(Security::Enterprise);
        let mut page = Page::List;
        assert!(!show_form_failure(&mut page, &target, "Failed"));
        assert!(matches!(page, Page::List));
        let form = Form { focus: Some(Field::Server), ..Default::default() };
        let mut page = Page::Enterprise { net: target.clone(), form, error: None };
        assert!(show_form_failure(&mut page, &target, "Failed"));
        assert!(matches!(page, Page::Enterprise { form, error: Some(reason), .. }
            if form.focus == Some(Field::Server) && reason == "Failed"));
    }

    #[test]
    fn last_error_follows_a_profile_across_scans_but_never_a_reused_id_or_security_change() {
        let target = net(Security::Wpa2);
        let error = JoinFailure { ssid: target.ssid.clone(), security: target.security, code: 57 };
        assert!(error.matches(&Network { id: 0, ..target.clone() }));
        assert!(!error.matches(&Network { security: Security::Open, ..target.clone() }));
        assert!(!error.matches(&Network { ssid: b"Other".to_vec(), ..target }));
    }

    #[test]
    fn reordered_results_cancel_both_network_and_info_taps() {
        let first = net(Security::Wpa2);
        let other = Network { ssid: b"Other".to_vec(), id: 8, ..first.clone() };
        let y = ui::LIST_TOP + 40;
        for (x, hit) in [(100, Hit::Row(0)), (650, Hit::Inspect(0))] {
            let mut app = test_app();
            if matches!(hit, Hit::Inspect(_)) {
                app.saved = Saved(vec![(first.ssid.clone(), Secret::Psk([1; 32])), (other.ssid.clone(), Secret::Psk([2; 32]))]);
            }
            app.replace_networks(vec![first.clone(), other.clone()]);
            app.touch(TOUCH_DOWN, x, y);
            assert_eq!(app.pressed, Some(hit));
            app.replace_networks(vec![other.clone(), first.clone()]);
            assert_eq!(app.pressed, None);
            app.touch(TOUCH_UP, x, y);
            assert!(matches!(app.page, Page::List));
        }
    }

    #[test]
    fn a_held_row_accepts_a_new_access_point_but_cancels_a_security_or_availability_change() {
        let mut app = test_app();
        let first = net(Security::Wpa2);
        let replacement = Network { id: 42, channel: 11, ..first.clone() };
        let (x, y) = (100, ui::LIST_TOP + 40);
        app.replace_networks(vec![first.clone()]);
        app.touch(TOUCH_DOWN, x, y);
        app.replace_networks(vec![replacement.clone()]);
        app.touch(TOUCH_UP, x, y);
        assert!(matches!(&app.page, Page::Password { net, .. } if net.id == replacement.id));

        app.page = Page::List;
        app.touch(TOUCH_DOWN, x, y);
        app.replace_networks(vec![Network { security: Security::Open, ..replacement }]);
        assert_eq!(app.pressed, None);
        app.touch(TOUCH_UP, x, y);
        assert!(matches!(app.page, Page::List));

        app.saved = Saved(vec![(first.ssid.clone(), Secret::Psk([1; 32]))]);
        app.replace_networks(Vec::new());
        app.touch(TOUCH_DOWN, x, y);
        app.replace_networks(vec![first]);
        assert_eq!(app.pressed, None);
        app.touch(TOUCH_UP, x, y);
        assert!(matches!(app.page, Page::List));
    }

    #[test]
    fn saved_section_heading_stays_outside_touch_targets_and_last_row_scrolls_into_view() {
        let nearby = net(Security::Open);
        let saved = Network { id: 0, ..net(Security::Wpa2) };
        let mut rows = vec![nearby; 8];
        rows.push(saved.clone());
        let a = ui::row_rect(&rows, 7, 0);
        let b = ui::row_rect(&rows, 8, 0);
        assert!(b.y0 - a.y1 >= 48);
        let bottom = ui::row_rect(&rows, 8, ui::max_scroll(&rows));
        assert!(bottom.y1 <= ui::LIST_BOTTOM && bottom.y0 >= ui::LIST_TOP);
        assert_eq!(ui::row_rect(&[saved], 0, 0).y0, ui::LIST_TOP);
        assert_eq!(ui::max_scroll(&[]), 0);
    }

    #[test]
    fn editing_a_saved_password_keeps_priority_and_preserves_the_old_key_on_write_failure() {
        let mut saved = Saved::default();
        saved.put_first(b"offline", Secret::Psk([1; 32]));
        saved.put_first(b"current", Secret::Psk([2; 32]));
        let before = saved.text();
        assert!(saved.edit_profile(b"offline", Secret::Psk([3; 32]), |_| Err(std::io::ErrorKind::Other.into())).is_err());
        assert_eq!(saved.text(), before);
        saved.edit_profile(b"offline", Secret::Psk([3; 32]), |s| {
            let parsed = Saved::parse(s);
            assert_eq!(parsed.0[0].0, b"current");
            assert_eq!(parsed.get(b"offline"), Some(&Secret::Psk([3; 32])));
            Ok(())
        }).unwrap();
        assert_eq!(saved.get(b"offline"), Some(&Secret::Psk([3; 32])));
    }

    #[test]
    fn selection_survives_rescans_and_rejects_reused_ids_or_security_changes() {
        let selected = net(Security::Wpa2);
        let reused = Network { ssid: b"Other".to_vec(), ..selected.clone() };
        let changed = Network { security: Security::Open, ..selected.clone() };
        let current = Network { id: 42, ..selected.clone() };
        assert!(current_target(&selected, vec![reused.clone(), changed.clone()]).is_none());
        assert_eq!(current_target(&selected, vec![changed, reused, current]).unwrap().id, 42);
    }

    #[test]
    fn enterprise_edit_checks_profile_identity_and_preserves_the_previous_record_on_failure() {
        let selected = net(Security::Enterprise);
        let mut form = Form {
            identity: "user".into(), password: "example".into(), server: "server.test".into(),
            certs: vec![wifi::Certificate { name: "test".into(), der: vec![1, 2], key: None }],
            authority: Some(0), ..Default::default()
        };
        let old = App::sign_in(&selected, &form).unwrap();
        let mut saved = Saved::default();
        saved.put_first(&selected.ssid, Secret::Eap(old.clone()));
        form.password = "replacement".into();
        let next = App::sign_in(&selected, &form).unwrap();
        assert!(saved.edit_profile(&selected.ssid, Secret::Eap(next.clone()), |_| Err(std::io::ErrorKind::Other.into())).is_err());
        assert_eq!(saved.get(&selected.ssid), Some(&Secret::Eap(old)));
        let other = Network { ssid: b"Other".to_vec(), ..selected.clone() };
        let mismatch = App::sign_in(&other, &form).unwrap();
        assert!(saved.edit_profile(&selected.ssid, Secret::Eap(mismatch), |_| panic!()).is_err());
        saved.edit_profile(&selected.ssid, Secret::Eap(next.clone()), |_| Ok(())).unwrap();
        assert_eq!(saved.get(&selected.ssid), Some(&Secret::Eap(next)));
    }

    #[test]
    fn saved_networks_read_back_as_written() {
        let sae = wifi::sae_credential(b"Loft", "pw", 0).unwrap();
        let eap = wifi::sae_credential(b"Office", "not really eap", 0).unwrap();
        let mut s = Saved::default();
        s.put_first(b"Home", Secret::Psk([1; 32]));
        s.put_first(b"Cafe", Secret::Open);
        s.put_first(b"Loft", Secret::Sae(None, sae.clone()));
        s.put_first(b"Both", Secret::Sae(Some([2; 32]), sae.clone()));
        s.put_first(b"Office", Secret::Eap(eap.clone()));
        let text = s.text();
        assert!(text.contains(&format!("{} sae - {}\n", wifi::hex(b"Loft"), wifi::hex(&sae))));
        assert!(text.starts_with(&format!("{} eap ", wifi::hex(b"Office"))), "most recent first");
        let back = Saved::parse(&text);
        assert_eq!(back.0, s.0);
        // Lines that cannot be read are skipped; the first line for a name counts.
        let messy = format!("zz 00\n{h} sae\n{h} {k}\n{h} open\n", h = wifi::hex(b"Home"), k = wifi::hex(&[3; 32]));
        assert_eq!(Saved::parse(&messy).0, vec![(b"Home".to_vec(), Secret::Psk([3; 32]))]);
    }

    #[test]
    fn a_tap_joins_with_what_fits_the_networks_security() {
        let sae = Secret::Sae(Some([2; 32]), vec![1]);
        assert_eq!(one_tap(Security::Open, None), Some(Secret::Open));
        assert_eq!(one_tap(Security::Wpa2, Some(Secret::Psk([1; 32]))), Some(Secret::Psk([1; 32])));
        assert_eq!(one_tap(Security::Wpa2Wpa3, Some(Secret::Psk([1; 32]))), Some(Secret::Psk([1; 32])));
        assert_eq!(one_tap(Security::Wpa2Wpa3, Some(sae.clone())), Some(sae.clone()));
        assert_eq!(one_tap(Security::Wpa3, Some(Secret::Psk([1; 32]))), None, "a WPA2 key cannot join WPA3");
        assert_eq!(one_tap(Security::Enterprise, Some(sae)), None);
        assert_eq!(one_tap(Security::Wpa2, None), None);
    }

    #[test]
    fn a_typed_password_makes_the_key_the_security_needs() {
        // WPA2: the key alone, 8 to 63 characters.
        assert_eq!(typed_key(&net(Security::Wpa2), "hunter22"), Ok(Secret::Psk(wifi::pmk(b"Home", "hunter22"))));
        assert!(matches!(typed_key(&net(Security::Wpa2), "short"), Err(Some(_))));
        // Transition mode: the key and the password, 8 to 63.
        let Ok(Secret::Sae(Some(pmk), c)) = typed_key(&net(Security::Wpa2Wpa3), "hunter22") else { panic!() };
        assert_eq!(pmk, wifi::pmk(b"Home", "hunter22"));
        let parsed = credential::parse(&c).unwrap();
        assert_eq!((parsed.ssid, parsed.password, parsed.flags), (&b"Home"[..], &b"hunter22"[..], 0));
        assert!(typed_key(&net(Security::Wpa2Wpa3), "pw").is_err());
        // WPA3 alone: the password only, 1 to 63.
        assert!(matches!(typed_key(&net(Security::Wpa3), "pw"), Ok(Secret::Sae(None, _))));
        assert!(matches!(typed_key(&net(Security::Wpa3), ""), Err(Some(_))));
        assert!(typed_key(&net(Security::Wpa3), &"x".repeat(64)).is_err());
    }

    #[test]
    fn a_network_joined_with_wpa3_is_marked_as_taking_it() {
        let c = wifi::sae_credential(b"Home", "hunter22", 0).unwrap();
        let flags = |s: &Secret| match s {
            Secret::Sae(_, c) => credential::parse(c).unwrap().flags,
            _ => panic!(),
        };
        let key = Secret::Sae(Some([2; 32]), c);
        // WPA2 on a transition-mode access point (Radio's fallback): not marked.
        assert_eq!(flags(&joined_key(key.clone(), 2, 0)), 0);
        // SAE, or Transition Disable: marked, the key kept.
        assert_eq!(flags(&joined_key(key.clone(), 8, 0)), credential::FLAG_SAE_ONLY);
        assert_eq!(flags(&joined_key(key.clone(), 2, 1)), credential::FLAG_SAE_ONLY);
        assert!(matches!(joined_key(key, 8, 0), Secret::Sae(Some(k), _) if k == [2; 32]));
        // Anything else is saved as it was.
        assert_eq!(joined_key(Secret::Psk([1; 32]), 8, 1), Secret::Psk([1; 32]));
    }
}

#[cfg(test)]
mod preview {
    //! WIFI_PREVIEW=dir cargo test -p settings writes each page as raw 720x1600 RGBA.
    use super::*;
    use crate::wifi_ui as ui;

    fn net(id: u32, name: &str, channel: u32, security: Security) -> Network {
        Network { id, channel, rssi: None, security, ssid: name.as_bytes().to_vec() }
    }

    #[test]
    fn preview() {
        let Ok(dir) = std::env::var("WIFI_PREVIEW") else { return };
        let fonts = Fonts::load();
        let nets = vec![
            net(7, "LouieDog", 6, Security::Wpa2),
            net(8, "Corner Cafe Guest", 1, Security::Open),
            net(9, "NETGEAR-5G", 149, Security::Wpa2),
            net(10, "Office", 36, Security::Enterprise),
            net(11, "Loft", 44, Security::Wpa3),
            net(12, "Cafe 2", 11, Security::Wpa2Wpa3),
            net(13, "Old router", 6, Security::Other),
        ];
        let kb = Keyboard::default();
        let joined = wifi::State { connected: 7, ssid: b"LouieDog".to_vec(), channel: 6, rssi: Some(-55),
            rekeys: 2, gtk_install_seen: true, deauth: 4, ..Default::default() };
        let disconnected = wifi::State { deauth: 4, ..Default::default() };
        let idle = wifi::State::default();
        let base = |page: &'static Page| ui::View {
            page, nets: &nets, state: &joined, connected_name: "LouieDog".into(), hosting: false, busy: None,
            joining: None, saved: vec![b"LouieDog".as_slice()], message: None, detail_failure: None, scroll: 0, pressed: None, keyboard: &kb, phase: 0.3,
        };
        let list: &'static Page = Box::leak(Box::new(Page::List));
        let pw: &'static Page = Box::leak(Box::new(Page::Password {
            net: nets[2].clone(), text: "hunter2!".into(), save_only: false, show: false, error: Some(wifi::reason(52).into()),
        }));
        let details: &'static Page = Box::leak(Box::new(Page::Details { net: nets[0].clone() }));
        let certs = vec![
            wifi::Certificate { name: "corp-root".into(), der: vec![0x30], key: None },
            wifi::Certificate { name: "phone".into(), der: vec![0x30], key: Some(vec![0x30]) },
        ];
        let form = Form {
            identity: "rose@violet.test".into(),
            password: "hunter22".into(),
            server: "radius.violet.test".into(),
            certs,
            authority: Some(0),
            client: Some(1),
            focus: Some(Field::Server),
            ..Default::default()
        };
        let enterprise: &'static Page = Box::leak(Box::new(Page::Enterprise { net: nets[3].clone(), form, error: None }));
        let wpa3: &'static Page = Box::leak(Box::new(Page::Password { net: nets[4].clone(), text: "pw".into(), save_only: false, show: false, error: None }));
        let saved_rows = vec![nets[1].clone(), net(0, "Saved test profile", 0, Security::Enterprise)];
        let mut saved_list = base(list);
        saved_list.nets = &saved_rows;
        saved_list.saved = vec![&saved_rows[1].ssid];
        let mut failed = base(Box::leak(Box::new(Page::Details { net: saved_rows[1].clone() })));
        failed.state = &disconnected;
        failed.detail_failure = Some(61);
        failed.saved = vec![&saved_rows[1].ssid];
        let mut joining = base(list);
        joining.state = &idle;
        joining.joining = Some(9);
        let mut c = violet::Canvas::new(violet::W, violet::H);
        for (name, v) in [("list", base(list)), ("saved", saved_list), ("failed", failed), ("joining", joining), ("password", base(pw)), ("details", base(details)), ("enterprise", base(enterprise)), ("wpa3", base(wpa3))] {
            ui::draw(&mut c, &fonts, &v);
            let bytes: Vec<u8> = c.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]).collect();
            std::fs::write(format!("{dir}/{name}.rgba"), bytes).unwrap();
        }
    }
}
