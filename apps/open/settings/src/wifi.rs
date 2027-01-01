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
//! Keys and credentials of joined networks are kept in the phone's vault
//! (violet::secret), so a known network joins with one tap.
use std::time::{Duration, Instant};

use violet::keyboard::{self, Key, Keyboard};
use crate::stack::Stack;
use crate::studio;
use crate::wifi_ui::{self as ui, Field, Form, Hit, Page};
use violet::device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};
use violet::wifi::{self, credential, Network, Security};
use violet::{Canvas, Fonts};

/// What they look like in Studio.
mod page;
pub use page::Sees;

/// Where the list is off the phone, and on a system from before the vault.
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
/// in hex; the Open Runtime reads the same list (runtime/open/secrets.rs
/// NETWORKS) to rejoin them on its own after a restart. The flag: the list
/// could not be opened, so what is here is not all of it.
#[derive(Default)]
struct Saved(Vec<(Vec<u8>, Secret)>, bool);

impl Saved {
    fn load() -> Saved {
        match violet::secret::load(SAVED) {
            Ok(d) => Saved::parse(&String::from_utf8_lossy(&d)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Saved::default(),
            Err(e) => {
                println!("wifi: could not read the saved networks: {e}");
                Saved(Vec::new(), true)
            }
        }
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
    fn store(&mut self) {
        if self.1 {
            // Never a short list over one that was only out of reach.
            let old = Saved::load();
            if old.1 {
                return println!("wifi: could not save networks: the list cannot be read");
            }
            self.merge(old);
        }
        if let Err(e) = violet::secret::save(SAVED, self.text().as_bytes()) {
            println!("wifi: could not save networks: {e}");
        }
    }
    /// Add what `old` has and this does not, after it.
    fn merge(&mut self, old: Saved) {
        for (ssid, key) in old.0 {
            if !self.contains(&ssid) {
                self.0.push((ssid, key));
            }
        }
        self.1 = old.1;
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

fn unhex(s: &str) -> Option<Vec<u8>> {
    (s.len() % 2 == 0).then_some(())?;
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

/// What a tap on a network joins with, without asking: its saved secret if
/// that fits the network's security, or nothing for an open one.
/// The list's order: the joined network first, then the stronger signal (by its bars, so a
/// rescan does not shuffle near-equal networks), then by name without regard to case.
fn sort_networks(nets: &mut [Network], state: &wifi::State) {
    nets.sort_by_cached_key(|n| (!state.is_joined(n), std::cmp::Reverse(n.bars()), n.name().to_lowercase(), n.id));
}

/// Whether two entries of the list are one network to a tap: Radio's access point, by its name
/// and security.
fn same_network(a: &Network, b: &Network) -> bool {
    (a.id, &a.ssid, a.security) == (b.id, &b.ssid, b.security)
}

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
    /// The password typed for it (None: a saved key or an open network).
    typed: Option<String>,
    /// The Enterprise page it came from, to show again if it fails.
    form: Option<Form>,
}

struct Touch {
    start: (i32, i32),
    /// Where the finger was last seen: a lift reports no position of its own.
    last: (i32, i32),
    scroll0: i32,
    dragging: bool,
    /// The network on the row the finger came down on. The list is put in order again, or
    /// scanned anew, while a finger rests on it: the lift chooses this network or none.
    net: Option<Network>,
}

pub struct App {
    /// The person went back to the Settings menu.
    pub exit: bool,
    page: Page,
    nets: Vec<Network>,
    state: wifi::State,
    saved: Saved,
    joining: Option<Joining>,
    /// A leave this app asked for.
    leaving: bool,
    scanning: bool,
    message: Option<String>,
    scroll: i32,
    /// The details page's own scroll: the list keeps its place under it.
    detail_scroll: i32,
    touch: Option<Touch>,
    pressed: Option<Hit>,
    /// How far each key that was touched has gone down: on the spring `press`, not in one
    /// frame.
    presses: violet::faceplate::parts::Presses,
    keyboard: Keyboard,
    /// The caret of what is typed, and what is taken of it.
    field: violet::select::Field,
    /// When the backspace key went down, for repeating while held.
    held_back: Option<Instant>,
    /// It was turned off, here or at the top edge: the phone stays away from the networks it knows.
    off: bool,
    /// Names are looked up with the network's own resolver, in plain text, not over TLS
    /// (the runtime's `net.dns network`; Radio's dot_lwip.c).
    plain_dns: bool,
    /// Its pages in Studio.
    pub pages: Stack,
    /// (Studio, page.rs) What else brings the phone online: it is the menu's to know and to change, so what a touch asks for goes back to it.
    pub sees: page::Sees,
    pub wants: Option<crate::faceplate::Action>,
    own: page::Own,
}

/// Whether Wi-Fi was turned off ("paused=1" of the runtime's `wifi`).
fn paused() -> bool {
    violet::fields(&violet::sys("wifi")).get("paused").is_some_and(|v| v == "1")
}
/// Whether encrypted DNS was turned off (`net.dns network`).
fn plain_dns() -> bool {
    violet::sys("get net.dns").trim() == "network"
}

impl App {
    pub fn new() -> App {
        let mut app = App {
            exit: false,
            page: Page::List,
            nets: wifi::networks(),
            state: wifi::state(),
            saved: Saved::load(),
            joining: None,
            leaving: false,
            scanning: false,
            message: None,
            scroll: 0,
            detail_scroll: 0,
            touch: None,
            pressed: None,
            presses: violet::faceplate::parts::Presses::default(),
            keyboard: Keyboard::default().without_emoji().without_words(),
            field: Default::default(),
            held_back: None,
            off: paused(),
            plain_dns: plain_dns(),
            pages: Stack::new(),
            sees: Default::default(),
            wants: None,
            own: Default::default(),
        };
        app.sort();
        println!("wifi: ready, {} saved networks", app.saved.0.len());
        app
    }

    /// Coming (back) to the Wi-Fi page.
    pub fn enter(&mut self) {
        self.exit = false;
        self.page = Page::List;
        self.pages = Stack::new();
        self.own = Default::default();
        self.pressed = None;
        // (the page is seen anew: a key held as it went is at rest)
        self.presses.clear();
        self.keyboard.pressed = None;
        self.refresh();
        self.message = None;
        if !(self.off && studio::on()) {
            self.scan();
        }
    }

    pub fn draw(&self, c: &mut Canvas, f: &Fonts) {
        if studio::on() {
            return self.draw_studio(c, f);
        }
        if self.pressed.is_none() {
            // a key let go on a page that has gone (Back, Connect) comes back there too
            self.presses.let_go();
        }
        ui::draw(c, f, &self.view());
    }

    /// A key on its way down or back, or what moves on a page of Studio: it needs every frame
    /// until it rests.
    pub fn moving(&self) -> bool {
        self.presses.moving() || studio::on() && self.pages.moving()
    }

    /// Wants frequent redraws: a spinner turns or backspace repeats.
    pub fn animating(&self) -> bool {
        self.busy() || self.held_back.is_some()
    }

    /// The periodic part of the loop: repeat backspace, follow the runtime.
    /// True when the screen needs drawing.
    pub fn tick(&mut self, last_poll: &mut Instant) -> bool {
        let mut dirty = studio::on() && self.tick_studio();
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

    /// The joined network's name, for the Settings menu.
    pub fn summary() -> String {
        let s = wifi::state();
        if s.connected != 0 && !s.ssid.is_empty() {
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
            busy: self.state.busy.as_deref(),
            joining: self.joining.as_ref().map(|j| j.net.id),
            saved: self.saved.0.iter().map(|(s, _)| s.as_slice()).collect(),
            message: self.message.as_deref(),
            scroll: self.scroll,
            detail_scroll: self.detail_scroll,
            pressed: self.pressed,
            presses: &self.presses,
            keyboard: &self.keyboard,
        }
    }

    fn busy(&self) -> bool {
        self.state.busy.is_some() || self.joining.is_some() || self.leaving || self.scanning
    }

    fn scan(&mut self) {
        if self.busy() {
            return;
        }
        self.own.looked = Some(Instant::now());
        match wifi::scan() {
            Ok(()) => {
                self.scanning = true;
                self.state.busy = Some("scanning".into());
                println!("wifi: scanning");
            }
            Err(e) if e == "busy" => {} // the runtime is already rejoining a saved network
            Err(_) if studio::on() => {}
            Err(e) => self.say("Could not scan", &format!("Couldn't scan: {e}")),
        }
    }

    fn join(&mut self, net: Network, key: Secret, typed: Option<String>, form: Option<Form>) {
        if studio::on() && self.looks_around() {
            // (it goes up to its place at once, and is joined as soon as the radio is free)
            (self.joining, self.own.next) = (Some(Joining { net, key, typed, form }), Some(page::Next::Join));
            return;
        }
        if self.busy() {
            return;
        }
        println!("wifi: joining {}", net.name());
        match wifi::join(net.id, key.pmk().as_ref(), key.credential()) {
            Ok(()) => {
                self.message = None;
                self.state.busy = Some("joining".into());
                self.joining = Some(Joining { net, key, typed, form });
            }
            Err(e) if e == "busy" => self.say("Wi-Fi is busy", "Try again in a moment."),
            Err(e) => self.say("Could not join", &format!("Couldn't connect: {e}")),
        }
    }

    /// Put the list in order: the joined network first, then the stronger signal (by its bars,
    /// so a rescan does not shuffle near-equal networks), then by name.
    fn sort(&mut self) {
        sort_networks(&mut self.nets, &self.state);
    }

    /// A tap on a network in the list.
    fn choose(&mut self, i: usize) {
        if let Some(net) = self.nets.get(i).cloned() {
            self.choose_net(net);
        }
    }

    fn choose_net(&mut self, net: Network) {
        if self.busy() && !(studio::on() && self.looks_around()) {
            return;
        }
        if self.state.is_joined(&net) {
            self.open(Page::Details { net });
            self.detail_scroll = 0;
            return;
        }
        let saved = self.saved.get(&net.ssid).cloned();
        if let Some(key) = one_tap(net.security, saved) {
            return self.join(net, key, None, None);
        }
        match net.security {
            s if s.personal() => self.ask_password(net, String::new(), None),
            Security::Enterprise => self.ask_sign_in(net, None, None),
            _ => {
                self.say("Not supported", &format!("{} uses security this phone can't join", net.name()));
            }
        }
    }

    fn ask_password(&mut self, net: Network, text: String, error: Option<String>) {
        self.keyboard = Self::keys();
        // a password is taken as typed: two spaces stay two spaces
        self.keyboard.exact = true;
        self.open(Page::Password { net, text, show: false, error });
    }

    /// The keyboard of a page one types on: in Studio it stands there as the page comes, and its last key joins.
    fn keys() -> Keyboard {
        if studio::on() { Keyboard::with_action("join").without_emoji().without_words().leading() } else { Keyboard::default().without_emoji().without_words() }
    }

    /// The Enterprise page, filled in from `form` (a failed attempt) or empty.
    fn ask_sign_in(&mut self, net: Network, form: Option<Form>, error: Option<String>) {
        // (credentials, taken as typed)
        self.keyboard = Self::keys();
        self.keyboard.exact = true;
        let mut form = form.unwrap_or_default();
        form.certs = wifi::certificates();
        let authorities: Vec<usize> = (0..form.certs.len()).collect();
        if form.authority.is_none_or(|i| i >= form.certs.len()) {
            form.authority = authorities.first().copied();
        }
        if form.client.is_none_or(|i| form.certs.get(i).is_none_or(|c| c.key.is_none())) {
            form.client = form.clients().first().copied();
        }
        form.focus = Some(Field::Identity);
        self.open(Page::Enterprise { net, form, error });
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
        if studio::on() && !self.leaving && self.own.next.is_none() {
            let off = paused();
            changed |= off != std::mem::replace(&mut self.off, off);
        }
        // The details page's rows come and go with what Radio reports: never scrolled past its end.
        if let Page::Details { net } = &self.page {
            self.detail_scroll = self.detail_scroll.min(ui::detail_max_scroll(&self.state, net, self.saved.contains(&net.ssid)));
        }
        // Another network is the joined one (or none is now): it leads the list, shown from its top.
        if (was.connected, &was.ssid) != (self.state.connected, &self.state.ssid) {
            self.sort();
            if self.state.connected != 0 {
                self.scroll = 0;
            }
        }
        // Something else (the runtime rejoining a saved network) finished: show its scan.
        if finished && was.busy.is_some() && !self.scanning && self.joining.is_none() && !self.leaving {
            self.nets = wifi::networks();
            self.sort();
            self.scroll = self.scroll.min(ui::max_scroll(self.nets.len()));
            changed = true;
        }
        if finished && self.scanning {
            self.scanning = false;
            match &self.state.last {
                // (in Studio nobody asked for it: it looks by itself, and again in a while)
                Some((what, false, code)) if what == "scan" && !studio::on() => {
                    let why = if *code == 3 { "Wi-Fi is unavailable right now" } else { "Scanning didn't work. Try again." };
                    self.say("Could not scan", why);
                }
                _ => {}
            }
            self.nets = wifi::networks();
            self.sort();
            self.scroll = self.scroll.min(ui::max_scroll(self.nets.len()));
            println!("wifi: found {} networks", self.nets.len());
            changed = true;
            if self.goes_on() {
                return true;
            }
        }
        if finished && self.leaving {
            self.leaving = false;
            let gone = self.state.connected == 0;
            // (in Studio its switch says that it is off)
            if !(gone && studio::on()) {
                self.say(if gone { "Disconnected" } else { "Couldn't disconnect" }, "");
            }
            if matches!(self.page, Page::Details { .. }) {
                self.close();
            }
            changed = true;
        }
        if finished && self.joining.is_some() {
            let j = self.joining.take().unwrap();
            let ok = self.state.connected != 0
                && matches!(&self.state.last, Some((what, true, _)) if what == "join");
            // joined, or refused (handset.js `join`)
            violet::faceplate::feel::haptic(if ok { "success" } else { "error" });
            if ok {
                println!("wifi: joined {}", j.net.name());
                let key = joined_key(j.key, self.state.keys, self.state.transition_disable);
                self.saved.put_first(&j.net.ssid, key);
                self.saved.store();
                self.message = None;
                self.close();
            } else {
                let code = self.state.last.as_ref().map_or(0, |l| l.2);
                println!("wifi: joining {} failed ({code})", j.net.name());
                let why = wifi::reason(code).to_string();
                // Only a refused handshake (52) means the password may be wrong. The
                // saved key stays saved either way: a timeout or a weak signal must
                // not lose it, and a new password replaces it only once it works.
                if let Some(form) = j.form {
                    self.ask_sign_in(j.net, Some(form), Some(why));
                } else if code == 52 && j.typed.is_none() && self.saved.contains(&j.net.ssid) {
                    self.ask_password(j.net, String::new(), Some("The saved password didn't work. Enter it again.".into()));
                } else if let Some(text) = j.typed {
                    if let Page::Password { error, text: t, .. } = &mut self.page {
                        *error = Some(why);
                        *t = text;
                    }
                } else {
                    self.say(&format!("Could not join {}", j.net.name()), &why);
                }
            }
            changed = true;
        }
        // The list may have been put in order again, or scanned anew, under a resting finger: a
        // row pressed for one network is not pressed for the one that has taken its place.
        if let (Some(Hit::Row(i)), Some(t)) = (self.pressed, &self.touch) {
            if !self.row_is(i, t.net.as_ref()) {
                self.pressed = None;
                changed = true;
            }
        }
        changed
    }

    /// Whether row `i` of the list is still `net`, the network a finger came down on.
    fn row_is(&self, i: usize, net: Option<&Network>) -> bool {
        matches!((self.nets.get(i), net), (Some(now), Some(then)) if same_network(now, then))
    }

    fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        if violet::HOME_BOX.contains(x, y) {
            return Some(Hit::Home);
        }
        match &self.page {
            Page::List => {
                if ui::scan_rect(self.nets.len()).contains(x, y) {
                    return Some(Hit::Scan);
                }
                if (ui::LIST_TOP..ui::LIST_BOTTOM).contains(&y) {
                    return (0..self.nets.len()).find(|&i| ui::row_rect(i, self.scroll).contains(x, y)).map(Hit::Row);
                }
                None
            }
            Page::Enterprise { .. } => {
                if ui::form_connect().contains(x, y) {
                    return Some(Hit::Connect);
                }
                (0..ui::FIELDS.len()).find(|&i| ui::field_rect(i).contains(x, y)).map(Hit::Field)
            }
            Page::Password { .. } => {
                if ui::SHOW.contains(x, y) {
                    Some(Hit::Show)
                } else if ui::connect_rect().contains(x, y) {
                    Some(Hit::Connect)
                } else {
                    None
                }
            }
            Page::Details { net } => {
                let (disconnect, forget) = ui::detail_rects(&self.state, net, self.saved.contains(&net.ssid), self.detail_scroll);
                if disconnect.is_some_and(|r| r.contains(x, y)) {
                    Some(Hit::Disconnect)
                } else if forget.is_some_and(|r| r.contains(x, y)) {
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
                _ => self.close(),
            },
            Hit::Scan => {
                self.message = None;
                self.scan();
            }
            Hit::Row(i) => self.choose(i),
            Hit::Show => {
                if let Page::Password { show, .. } = &mut self.page {
                    *show = !*show;
                }
            }
            Hit::Connect => {
                if self.busy() {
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
                    let (net, form) = (net.clone(), form.clone());
                    self.join(net, Secret::Eap(record), None, Some(form));
                    return;
                }
                let Page::Password { net, text, error, .. } = &mut self.page else { return };
                let key = match typed_key(net, text) {
                    Ok(key) => key,
                    Err(e) => {
                        *error = e;
                        return;
                    }
                };
                *error = None;
                let (net, text) = (net.clone(), text.clone());
                self.join(net, key, Some(text), None);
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
                if self.busy() {
                    return;
                }
                match wifi::leave() {
                    Ok(()) => {
                        self.leaving = true;
                        self.state.busy = Some("leaving".into());
                    }
                    Err(e) => self.say("Could not disconnect", &format!("Couldn't disconnect: {e}")),
                }
            }
            Hit::Forget => {
                let Page::Details { net } = &self.page else { return };
                let net = net.clone();
                if !self.forget(&net) {
                    self.close();
                }
            }
        }
    }

    /// Its password is not kept any more, and the phone leaves it if it is in it (true: it is on its way out).
    fn forget(&mut self, net: &Network) -> bool {
        if self.saved.remove(&net.ssid) {
            self.saved.store();
        }
        if self.state.is_joined(net) && !self.busy() && wifi::leave().is_ok() {
            self.leaving = true;
            self.state.busy = Some("leaving".into());
            return true;
        }
        // Radio may still hold its password from a join that failed.
        if !self.busy() {
            let _ = wifi::forget();
        }
        false
    }

    /// A Bluetooth keyboard's key, into the field being typed (the same as a tap).
    pub fn hardware_key(&mut self, key: Key) {
        if self.keyboard.emoji_search_input(key) { return; }
        if key == Key::Go {
            if matches!(self.page, Page::Password { .. } | Page::Enterprise { .. }) {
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
            if self.field.press(&mut self.keyboard, key, text, max) && key != Key::Shift && !matches!(key, Key::Page(_)) {
                *error = None;
            }
            return;
        }
        if let Page::Password { text, error, .. } = &mut self.page {
            if self.field.press(&mut self.keyboard, key, text, 63) && key != Key::Shift && !matches!(key, Key::Page(_)) {
                *error = None;
            }
        }
    }

    /// Something is written on this page now.
    pub(super) fn types(&self) -> bool {
        matches!(self.page, Page::Password { .. }) || matches!(&self.page, Page::Enterprise { form, .. } if form.focus.is_some())
    }
    /// What the keyboard says was typed.
    pub(super) fn keyed(&mut self, keys: Vec<Key>) {
        for key in keys {
            if key == Key::Go { self.activate(Hit::Connect) } else { self.type_key(key) }
        }
    }

    /// Networks as a scan would find them, all asking for a password (the tests' Wi-Fi page).
    #[cfg(test)]
    pub fn show(&mut self, names: &[&str]) {
        self.nets = names.iter().enumerate().map(|(i, n)| Network { id: i as u32, channel: 6, rssi: None, security: Security::Wpa2, ssid: n.as_bytes().to_vec() }).collect();
        self.scanning = false;
    }

    /// At its first page (the networks), where the left edge draws it back to the menu.
    pub fn at_top(&self) -> bool {
        matches!(self.page, Page::List) && !self.pages.asks()
    }

    /// A finger that was this page's draws the page back now: nothing it touched is pressed.
    pub fn cancel_touch(&mut self) {
        self.touch = None;
        self.pressed = None;
        self.keyboard.cancel();
        self.held_back = None;
        self.field.cancel();
        self.pages.cancel();
    }

    /// `t_us`: when the touch was sampled (`Event::t_us`).
    pub fn touch(&mut self, kind: u16, x: i32, y: i32, t_us: u64) {
        let typing = self.types();
        let on_keys = typing && y >= keyboard::TOP;
        let from_keys = on_keys && kind == TOUCH_DOWN || kind != TOUCH_DOWN && typing && self.touch.as_ref().is_some_and(|t| t.start.1 >= keyboard::TOP);
        if studio::on() && !from_keys {
            self.touch = None;
            if !self.touch_field(kind, x, y) {
                self.touch_studio(kind, x, y, t_us);
            }
            return;
        }
        if studio::on() {
            // (28 December: the keyboard has its fingers itself, as on every other page: what is held, its two menus, the space bar that leads the caret. Until then this page looked up which key was meant, and none of that was here)
            if kind == TOUCH_DOWN {
                self.touch = Some(Touch { start: (x, y), last: (x, y), scroll0: 0, dragging: false, net: None });
            }
            let before = self.written().map_or(String::new(), |w| self.field.before(w.0).to_string());
            let keys = self.keyboard.touch(kind, x, y, &before);
            self.keyed(keys);
            if kind == TOUCH_UP {
                self.touch = None;
            }
            return;
        }
        match kind {
            TOUCH_DOWN => {
                let scroll0 = if matches!(self.page, Page::Details { .. }) { self.detail_scroll } else { self.scroll };
                self.touch = Some(Touch { start: (x, y), last: (x, y), scroll0, dragging: false, net: None });
                if on_keys {
                    self.keyboard.pressed = self.keyboard.key_at(x, y);
                    // every key of the keyboard is felt as it goes down (keyboard.js)
                    if self.keyboard.pressed.is_some() {
                        violet::faceplate::feel::haptic("tick");
                    }
                    if self.keyboard.pressed == Some(Key::Back) {
                        self.held_back = Some(Instant::now());
                        self.type_key(Key::Back);
                    }
                } else {
                    self.pressed = self.hit(x, y);
                    if let (Some(Hit::Row(i)), Some(t)) = (self.pressed, &mut self.touch) {
                        t.net = self.nets.get(i).cloned();
                    }
                    // the back key (square) and Join (strong) are felt as they go down
                    if matches!(self.pressed, Some(Hit::Home | Hit::Connect)) {
                        violet::faceplate::feel::haptic("press");
                    }
                }
            }
            TOUCH_MOVE => {
                if let Some(t) = &mut self.touch {
                    t.last = (x, y);
                }
                if from_keys {
                    let k = self.keyboard.key_at(x, y);
                    if k != self.keyboard.pressed {
                        self.held_back = None;
                        // slid onto another key
                        if k.is_some() {
                            violet::faceplate::feel::haptic("tick");
                        }
                    }
                    self.keyboard.pressed = k;
                    return;
                }
                let Some(t) = &mut self.touch else { return };
                if matches!(self.page, Page::List) && (y - t.start.1).abs() > 18 {
                    t.dragging = true;
                    self.pressed = None;
                    self.scroll = (t.scroll0 - (y - t.start.1)).clamp(0, ui::max_scroll(self.nets.len()));
                } else if let (Page::Details { net }, true) = (&self.page, (y - t.start.1).abs() > 18) {
                    // The details page scrolls under the finger too, as far as its rows go.
                    t.dragging = true;
                    self.pressed = None;
                    self.detail_scroll = (t.scroll0 - (y - t.start.1)).clamp(0, ui::detail_max_scroll(&self.state, net, self.saved.contains(&net.ssid)));
                } else if !t.dragging && self.pressed != self.hit(x, y) {
                    self.pressed = None;
                }
            }
            TOUCH_UP => {
                self.held_back = None;
                if let Some(k) = self.keyboard.pressed.take() {
                    if k == Key::Go && studio::on() {
                        self.activate(Hit::Connect);
                    } else if k != Key::Back {
                        self.type_key(k);
                    }
                    self.touch = None;
                    return;
                }
                let Some(t) = self.touch.take() else { return };
                if let Some(h) = self.pressed.take() {
                    // (a row: only for the network it was pressed for, wherever the list has it now)
                    let stands = match h {
                        Hit::Row(i) => self.row_is(i, t.net.as_ref()),
                        _ => true,
                    };
                    if !t.dragging && stands && self.hit(t.last.0, t.last.1) == Some(h) {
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
        Network { id: 7, channel: 6, rssi: None, security, ssid: b"Home".to_vec() }
    }

    #[test]
    fn the_joined_network_leads_the_list_then_the_stronger_signal_then_the_name() {
        let at = |id: u32, name: &str, rssi: Option<i8>| Network { id, channel: 6, rssi, security: Security::Wpa2, ssid: name.as_bytes().to_vec() };
        let scan = || vec![at(1, "zebra", Some(-50)), at(2, "Home", Some(-80)), at(3, "apple", Some(-52)), at(4, "Cafe", None), at(5, "bakery", Some(-60))];
        let names = |nets: &[Network]| nets.iter().map(|n| n.name()).collect::<Vec<_>>();
        // Nothing joined: three bars first (apple and zebra, by name), then two (a signal of -60,
        // and one not measured), then the weak one.
        let mut nets = scan();
        sort_networks(&mut nets, &wifi::State::default());
        assert_eq!(names(&nets), ["apple", "zebra", "bakery", "Cafe", "Home"]);
        // The joined one leads, however weak, and the rest keep their order.
        sort_networks(&mut nets, &wifi::State { connected: 2, ..Default::default() });
        assert_eq!(names(&nets), ["Home", "apple", "zebra", "bakery", "Cafe"]);
        // Radio may have joined another access point with the name than the one listed: found by name.
        let mut nets = scan();
        sort_networks(&mut nets, &wifi::State { connected: 99, ssid: b"Cafe".to_vec(), ..Default::default() });
        assert_eq!(names(&nets)[0], "Cafe");
        // The same scan in another order sorts the same.
        let mut again = scan();
        again.reverse();
        sort_networks(&mut again, &wifi::State { connected: 99, ssid: b"Cafe".to_vec(), ..Default::default() });
        assert_eq!(names(&again), names(&nets));
    }

    /// The list is put in order again when the joined network changes, and scanned anew when a
    /// scan ends, and either can happen while a finger rests on a row. The lift chooses the
    /// network the finger came down on or none: never the one that took its row.
    #[test]
    fn a_tap_never_chooses_the_network_that_took_the_pressed_rows_place() {
        let _l = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        let at = |id: u32, name: &str, rssi: i8| Network { id, channel: 6, rssi: Some(rssi), security: Security::Wpa2, ssid: name.as_bytes().to_vec() };
        // Home is joined and leads the list, though Cafe is the stronger.
        let listed = || {
            let mut app = App { nets: vec![at(1, "Cafe", -40), at(2, "Home", -80), at(3, "Loft", -85)], state: wifi::State { connected: 2, ..Default::default() }, ..App::new() };
            app.sort();
            assert_eq!(app.nets.iter().map(|n| n.name()).collect::<Vec<_>>(), ["Home", "Cafe", "Loft"]);
            app
        };
        let middle = |app: &App, i: usize| {
            let r = ui::row_rect(i, app.scroll);
            ((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2)
        };
        // A tap on the joined network's row with the list at rest opens its page.
        let mut app = listed();
        let (x, y) = middle(&app, 0);
        app.touch(TOUCH_DOWN, x, y, 0);
        assert_eq!(app.pressed, Some(Hit::Row(0)));
        app.touch(TOUCH_UP, x, y, 0);
        assert!(matches!(&app.page, Page::Details { net } if net.name() == "Home"));
        // The same tap with the link lost between the press and the lift (no runtime here: Wi-Fi
        // reads as not joined): Cafe takes the first row, and is neither pressed nor chosen.
        let mut app = listed();
        app.touch(TOUCH_DOWN, x, y, 0);
        assert!(app.refresh(), "the list changed on screen");
        assert_eq!(app.nets[0].name(), "Cafe");
        assert_eq!(app.pressed, None, "the row is another network's now");
        app.touch(TOUCH_UP, x, y, 0);
        assert!(matches!(app.page, Page::List), "nothing was chosen: not Cafe's password page");
        // A scan that ends under the finger and finds other networks: the same.
        let mut app = listed();
        app.touch(TOUCH_DOWN, x, y, 0);
        (app.scanning, app.state.busy) = (true, Some("scanning".into()));
        app.refresh();
        assert_eq!((app.pressed, app.nets.len()), (None, 0));
        app.touch(TOUCH_UP, x, y, 0);
        assert!(matches!(app.page, Page::List));
        // The lift checks for itself too, however the list came to change.
        let mut app = listed();
        app.touch(TOUCH_DOWN, x, y, 0);
        app.nets.swap(0, 1);
        app.touch(TOUCH_UP, x, y, 0);
        assert!(matches!(app.page, Page::List));
        // A refresh that leaves the row's network where it was leaves the tap alone: one that
        // reads the same after a scan (another signal), and one on a list that did not change.
        let mut app = listed();
        app.touch(TOUCH_DOWN, x, y, 0);
        app.nets[0].rssi = Some(-60);
        app.touch(TOUCH_UP, x, y, 0);
        assert!(matches!(&app.page, Page::Details { net } if net.name() == "Home"));
        let mut app = App { state: wifi::State::default(), ..listed() };
        app.sort();
        let (x, y) = middle(&app, 1);
        app.touch(TOUCH_DOWN, x, y, 0);
        assert!(!app.refresh());
        assert_eq!(app.pressed, Some(Hit::Row(1)));
        app.touch(TOUCH_UP, x, y, 0);
        assert!(matches!(&app.page, Page::Password { net, .. } if net.name() == "Home"), "{:?}", app.nets[1].name());
    }

    #[test]
    fn the_joined_networks_page_shows_its_link_as_far_as_radio_reports_it() {
        use crate::wifi_ui::fact_rows;
        let home = Network { id: 7, channel: 6, rssi: Some(-70), security: Security::Wpa2, ssid: b"Home".to_vec() };
        let shown = |state: &wifi::State, net: &Network, saved: bool| {
            fact_rows(state, net, saved).into_iter().map(|r| (r.label, r.value.unwrap_or_default(), r.caption.unwrap_or_default())).collect::<Vec<_>>()
        };
        let row = |label: &str, value: &str, caption: &str| (label.to_string(), value.to_string(), caption.to_string());
        // Without a link report the page is the four rows it always had.
        let plain = wifi::State { connected: 7, ..Default::default() };
        assert_eq!(shown(&plain, &home, true), [row("Status", "", ""), row("Channel", "6 \u{b7} 2.4 GHz \u{b7} 2437 MHz", ""), row("Security", "WPA2-Personal", ""), row("Password", "saved on this phone", "")]);
        // With one: the channel in use, then the addresses, then how the link is kept, over the
        // password; the signal stands with the status.
        let full = wifi::State {
            connected: 7, channel: 149, rssi: Some(-52), ip: "192.168.7.23/24".into(), router: "192.168.7.1".into(), dns: "9.9.9.9".into(),
            mac: "02:1a:2b:3c:4d:5e".into(), ap: "f0:9f:c2:01:02:03".into(), keys: 2, generation: 4, streams: 1, width: 20, ..Default::default()
        };
        assert_eq!(shown(&full, &home, true), [
            row("Status", "", ""),
            row("Channel", "149 \u{b7} 5 GHz \u{b7} 5745 MHz", ""),
            row("IP address", "192.168.7.23/24", ""),
            row("Router", "192.168.7.1", ""),
            row("DNS server", "9.9.9.9", ""),
            row("Wi-Fi MAC address", "02:1a:2b:3c:4d:5e", ""),
            row("Access point MAC", "f0:9f:c2:01:02:03", ""),
            row("Security", "WPA2-Personal", ""),
            row("Key exchange", "PSK", ""),
            row("Link mode", "802.11n \u{b7} 1 stream \u{b7} 20 MHz", ""),
            row("Password", "saved on this phone", ""),
        ]);
        // How the keys were agreed, and what the access point asked for the future; the link's mode.
        let value = |state: &wifi::State, label: &str| shown(state, &home, true).into_iter().find(|r| r.0 == label).map(|r| r.1);
        let sae = wifi::State { keys: 8, transition_disable: 1, generation: 5, streams: 2, width: 80, ..full.clone() };
        assert_eq!((value(&sae, "Key exchange").unwrap(), value(&sae, "Link mode").unwrap()), ("SAE \u{b7} WPA3 only".to_string(), "802.11ac \u{b7} 2 streams \u{b7} 80 MHz".to_string()));
        // A link without 802.11n is 802.11a in the 5 GHz band and b/g in the 2.4 GHz one; streams and width are not said.
        let legacy = wifi::State { generation: 1, streams: 0, width: 0, ..full.clone() };
        assert_eq!(value(&legacy, "Link mode").unwrap(), "802.11a");
        assert_eq!(value(&wifi::State { channel: 6, ..legacy }, "Link mode").unwrap(), "802.11b/g");
        assert_eq!((value(&plain, "Key exchange"), value(&plain, "Link mode")), (None, None));
        // A part Radio does not report is left out.
        let part = wifi::State { connected: 7, ip: "10.0.0.5".into(), mac: "02:00:00:00:00:09".into(), ..Default::default() };
        let rows = shown(&part, &home, false);
        assert_eq!(rows[2..], [row("IP address", "10.0.0.5", ""), row("Wi-Fi MAC address", "02:00:00:00:00:09", ""), row("Security", "WPA2-Personal", ""), row("Password", "not saved", "")]);
        use crate::wifi_ui::status_words;
        assert_eq!((status_words(&plain, &home), status_words(&full, &home)), ("Connected \u{b7} -70 dBm".to_string(), "Connected \u{b7} -52 dBm".to_string()));
        assert_eq!(status_words(&wifi::State { connected: 7, ..Default::default() }, &Network { rssi: None, ..home.clone() }), "Connected");
        // Channel 14 and the 5 GHz band have their own frequencies.
        let on = |channel: u32| Network { channel, ..home.clone() }.mhz();
        assert_eq!((on(1), on(13), on(14), on(36), on(165), on(0)), (2412, 2472, 2484, 5180, 5825, 0));
        // Another network's page (not the joined one) shows nothing of the link, nor a signal.
        let other = Network { id: 8, ssid: b"Cafe".to_vec(), ..home.clone() };
        assert_eq!(status_words(&full, &other), "Not connected");
        assert_eq!(shown(&full, &other, false), [row("Status", "", ""), row("Channel", "6 \u{b7} 2.4 GHz \u{b7} 2437 MHz", ""), row("Security", "WPA2-Personal", ""), row("Password", "not saved", "")]);
    }

    #[test]
    fn the_joined_networks_page_scrolls_as_far_as_its_rows_go() {
        use crate::wifi_ui::{detail_max_scroll, detail_rects};
        // (the form before Studio)
        let _l = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        let home = Network { id: 7, channel: 6, rssi: Some(-70), security: Security::Wpa2, ssid: b"Home".to_vec() };
        // The four rows the page always had, over Disconnect and Forget network, fit: nothing to scroll.
        let plain = wifi::State { connected: 7, ..Default::default() };
        assert_eq!(detail_max_scroll(&plain, &home, true), 0);
        let (disconnect, forget) = detail_rects(&plain, &home, true, 0);
        let (disconnect, forget) = (disconnect.unwrap(), forget.unwrap());
        assert!(disconnect.y1 <= forget.y0 && forget.y1 < 1600, "{disconnect:?} {forget:?}");
        // With the whole link reported the page is longer than the screen.
        let full = wifi::State {
            connected: 7, channel: 149, rssi: Some(-52), ip: "192.168.7.23/24".into(), router: "192.168.7.1".into(), dns: "9.9.9.9".into(),
            mac: "02:1a:2b:3c:4d:5e".into(), ap: "f0:9f:c2:01:02:03".into(), keys: 2, generation: 4, streams: 1, width: 20, ..Default::default()
        };
        let max = detail_max_scroll(&full, &home, true);
        assert!(max > 0, "{max}");
        // At rest Forget network is below the screen and cannot be touched; scrolled to the end it
        // stands whole on it, with the page's foot under it, and moved by exactly the scroll.
        let (_, hidden) = detail_rects(&full, &home, true, 0);
        assert!(hidden.is_none_or(|r| r.y1 > 1600 - 32), "{hidden:?}");
        let (disconnect, forget) = detail_rects(&full, &home, true, max);
        let (disconnect, forget) = (disconnect.unwrap(), forget.unwrap());
        assert!(disconnect.y0 > 0 && disconnect.y1 <= forget.y0 && forget.y1 + 64 <= 1600 - 32, "{disconnect:?} {forget:?}");
        // The app: a drag moves the page and never past its end; a tap after it still finds the key.
        let mut app = App { nets: vec![home.clone()], state: full.clone(), page: Page::Details { net: home.clone() }, ..App::new() };
        app.saved.0.push((b"Home".to_vec(), Secret::Psk([0; 32])));
        let max = detail_max_scroll(&app.state, &home, true);
        app.touch(TOUCH_DOWN, 360, 1200, 0);
        app.touch(TOUCH_MOVE, 360, 200, 0);
        app.touch(TOUCH_UP, 360, 200, 0);
        assert_eq!((app.detail_scroll, app.scroll), (max, 0), "the details page scrolled to its end, the list untouched");
        assert!(matches!(app.page, Page::Details { .. }), "a drag is not a tap");
        let forget = detail_rects(&app.state, &home, true, max).1.unwrap();
        assert_eq!(app.hit((forget.x0 + forget.x1) / 2, (forget.y0 + forget.y1) / 2), Some(Hit::Forget));
        app.touch(TOUCH_DOWN, 360, 300, 0);
        app.touch(TOUCH_MOVE, 360, 1500, 0);
        app.touch(TOUCH_UP, 360, 1500, 0);
        assert_eq!(app.detail_scroll, 0);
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

    /// A list that could not be opened when Settings started is not lost to
    /// the first network joined after that.
    #[test]
    fn a_list_out_of_reach_is_added_to_and_not_replaced() {
        let mut s = Saved(Vec::new(), true);
        s.put_first(b"Home", Secret::Psk([2; 32]));
        s.merge(Saved(vec![(b"Cafe".to_vec(), Secret::Open), (b"Home".to_vec(), Secret::Psk([1; 32]))], false));
        assert_eq!(s.0, vec![(b"Home".to_vec(), Secret::Psk([2; 32])), (b"Cafe".to_vec(), Secret::Open)]);
        assert!(!s.1);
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

    /// The keyboard ends a sentence at two quick spaces (#181); a password is taken as typed.
    #[test]
    fn two_quick_spaces_in_a_password_stay_two_spaces() {
        let mut app = App::new();
        app.ask_password(net(Security::Wpa2), String::new(), None);
        for key in [Key::Char('o'), Key::Char('k'), Key::Space, Key::Space, Key::Char('x')] {
            app.type_key(key);
        }
        let Page::Password { text, .. } = &app.page else { panic!("the password page") };
        assert_eq!(text, "ok  x");
        app.ask_sign_in(net(Security::Enterprise), None, None);
        assert!(app.keyboard.exact, "the Enterprise sign-in's fields too");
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
        // (the form before Studio, held from the first measurement to the last page drawn)
        let _l = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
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
        let kb = Keyboard::default().without_emoji().without_words();
        let presses = violet::faceplate::parts::Presses::default();
        let joined = wifi::State {
            connected: 7, ssid: b"LouieDog".to_vec(), channel: 149, rssi: Some(-52), ip: "192.168.100.123/24".into(), router: "192.168.100.254".into(),
            dns: "192.168.100.254".into(), mac: "d2:4d:6b:8a:0c:4e".into(), ap: "d8:0d:6b:4a:5c:de".into(), keys: 6, generation: 4, streams: 1, width: 20,
            ..Default::default()
        };
        let idle = wifi::State::default();
        let base = |page: &'static Page| ui::View {
            page, nets: &nets, state: &joined, connected_name: "LouieDog".into(), busy: None,
            joining: None, saved: vec![b"LouieDog".as_slice()], message: None, scroll: 0, detail_scroll: 0, pressed: None, presses: &presses, keyboard: &kb,
        };
        let list: &'static Page = Box::leak(Box::new(Page::List));
        let pw: &'static Page = Box::leak(Box::new(Page::Password {
            net: nets[2].clone(), text: "hunter2!".into(), show: false, error: Some(wifi::reason(52).into()),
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
        let wpa3: &'static Page = Box::leak(Box::new(Page::Password { net: nets[4].clone(), text: "pw".into(), show: false, error: None }));
        let mut joining = base(list);
        joining.state = &idle;
        joining.joining = Some(9);
        let mut scrolled = base(details);
        scrolled.detail_scroll = ui::detail_max_scroll(&joined, &nets[0], true);
        let mut c = violet::Canvas::new(violet::W, violet::H);
        for (name, v) in [("list", base(list)), ("joining", joining), ("password", base(pw)), ("details", base(details)), ("details-scrolled", scrolled), ("enterprise", base(enterprise)), ("wpa3", base(wpa3))] {
            ui::draw(&mut c, &fonts, &v);
            let bytes: Vec<u8> = c.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]).collect();
            std::fs::write(format!("{dir}/{name}.rgba"), bytes).unwrap();
        }
    }
}
