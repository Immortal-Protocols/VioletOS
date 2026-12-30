//! Wi-Fi's pages in Studio (850 and 851 of the canvas): its switch; the network the phone is in; the others near; the other ways to be online. What there is to know and to do about the network
//! one is in is on a page of its own, and so are the iPhone's internet, a network's password and the sign-in of a company's. What they are made of (sheet.rs) and what a touch on them does;
//! joining itself is wifi.rs, the same for both forms. It looks for networks by itself as long as the first page is open.
//!
//! (The owner, 27 December: "the big Wi-Fi at the top, the spacing is weird and just doesn't look neat and good … please don't overcomplicate that". So there is no box any more with the
//! network's name large in it, a sign, the switch and three keys. This is the model for all other pages.)
use super::*;
use violet::{faceplate as fp, select::Kind};
use crate::{
    faceplate::{tested, Action},
    leaf::Did,
    nettest,
    sheet::{self, End, Piece, Row, Sheet},
    studio as s,
};

/// What the menu knows of the other ways to be online, and of the test (main.rs `see`).
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Sees {
    pub relay: String,
    pub relay_on: bool,
    pub relay_again: bool,
    pub relay_failed: bool,
    /// What the iPhone that joined needs first (`pages::relay_problem`).
    pub relay_problem: Option<&'static str>,
    pub code: String,
    pub vpn: String,
    pub net: nettest::Outcome,
}
/// What is open on these pages, and what was asked for on them.
#[derive(Default)]
pub(super) struct Own {
    /// The connection was tested on the page that is open.
    tested: bool,
    /// The page of the iPhone's internet lies over the networks.
    relay: bool,
    asks: Option<Asks>,
    pub looked: Option<Instant>,
    /// What was asked for while it looked for what is near. The radio does one thing at a time: this is next.
    pub next: Option<Next>,
}
enum Asks {
    Forget(Network),
    Vpn,
}
pub(super) enum Next {
    /// The one that is being joined (`App::joining`).
    Join,
    Leave,
    Forget(Network),
}

#[derive(Clone, Debug)]
pub(super) enum Act {
    Power(bool),
    /// The one the phone is in opens its page; any other is joined.
    Choose(Network),
    Copy(String),
    Test,
    AskForget(Network),
    OpenRelay,
    Relay(bool),
    NewCode,
    Vpn,
    AskVpnOff,
    Show,
    /// Of the sign-in: with a password or a certificate, a field to type in, the next certificate.
    Method(bool),
    Focus(Field),
    Next(Field),
}

/// How often it looks again for what is near.
const LOOKS: Duration = Duration::from_secs(20);
pub const RELAY: &str = "Your iPhone\u{2019}s internet";

type P = Piece<Act>;

impl App {
    // ------------------------------------------------------------ what stands there

    /// The network the phone is in, as the last look around found it, or as the radio tells of it.
    fn joined(&self) -> Option<Network> {
        let of = |s: &wifi::State| Network { id: s.connected, channel: s.channel, rssi: None, security: Security::Wpa2, ssid: s.ssid.clone() };
        let there = self.state.connected != 0 && !self.state.hosting;
        there.then(|| self.nets.iter().find(|n| self.state.is_joined(n)).cloned().unwrap_or_else(|| of(&self.state)))
    }
    /// How well that is received (dBm).
    fn dbm(&self, net: &Network) -> Option<i8> {
        self.state.rssi.or(net.rssi).filter(|v| *v < 0)
    }

    fn list_pieces(&self) -> Vec<P> {
        let on = !self.off;
        let mut out = vec![Piece::Row(Row::new("Wi-Fi").end(End::Switch(on)).act(Act::Power(!on)))];
        let here = if on { self.here() } else { None };
        let mut group = |key: &'static str, text: &str, going: bool, rows: Vec<Row<Act>>| {
            out.push(Piece::Label { key, text: text.into(), going });
            out.extend(rows.into_iter().map(Piece::Row));
        };
        // (its radio is the iPhone's while that goes online through the phone: there is nothing else to be in then)
        let hosts = on && self.state.hosting;
        let top = here.as_ref().map(|h| h.1.key.clone());
        if let Some((text, row)) = here {
            group("here", text, false, vec![row]);
        }
        let mut none = false;
        if on && !hosts {
            let looks = self.scanning || self.state.busy.as_deref() == Some("scanning");
            let near: Vec<Row<Act>> = self.nets.iter().filter(|n| Some(key_of(&n.ssid)) != top).map(|n| self.near(n)).collect();
            none = near.is_empty() && !looks;
            group("near", "Networks", looks, near);
        }
        if none {
            out.push(Piece::Note("None near.".into()));
        }
        // (off, only what is going on all the same)
        let ways: Vec<P> = [self.relay_row().filter(|_| !hosts && (on || self.sees.relay_on)), self.vpn_row().filter(|_| on || self.sees.vpn != "off")].into_iter().flatten().map(Piece::Row).collect();
        if !ways.is_empty() {
            out.push(Piece::label("Other ways to be online"));
            out.extend(ways);
        }
        out
    }
    /// What the phone is online with, or is on its way to: what is said over it, and its row, behind which there is its page.
    fn here(&self) -> Option<(&'static str, Row<Act>)> {
        if let Some(j) = &self.joining {
            return Some(("Connecting", Row::new(j.net.name()).key(key_of(&j.net.ssid)).end(End::Going)));
        }
        if self.state.hosting {
            return Some((if self.sees.relay == "online" { "Connected" } else { "Connecting" }, self.relay_row()?));
        }
        let net = self.joined()?;
        let row = Row::new(net.name()).key(key_of(&net.ssid));
        Some(("Connected", if self.leaving { row.end(End::Going) } else { row.end(End::Air(bows(self.dbm(&net)), false)).leads(Act::Choose(net)) }))
    }
    /// One of those near: how well it is received, whether it asks for a password, and whether it is one the phone knows.
    fn near(&self, net: &Network) -> Row<Act> {
        let row = Row::new(net.name()).key(key_of(&net.ssid)).act(Act::Choose(net.clone()));
        let saved = self.saved.contains(&net.ssid);
        match net.security {
            Security::Other => row.value("Not supported").off(true),
            security => row.value(if saved { "Saved" } else { "" }).end(End::Air(bows(net.rssi), !saved && security != Security::Open)),
        }
    }
    /// The iPhone's internet, where the phone can have it.
    fn relay_row(&self) -> Option<Row<Act>> {
        let now = match self.sees.relay.as_str() {
            "" | "unavailable" => return None,
            _ if !self.sees.relay_on => "Off",
            "online" => "Connected",
            "joined" | "waiting" => "Waiting",
            _ if self.sees.relay_failed => "Did not start",
            _ => "Starting",
        };
        Some(Row::new(RELAY).key("relay").value(now).leads(Act::OpenRelay))
    }
    fn vpn_row(&self) -> Option<Row<Act>> {
        let row = Row::new("VPN").key("vpn");
        Some(match self.sees.vpn.as_str() {
            "" => return None,
            "off" => row.value("Off").leads(Act::Vpn),
            // (why the phone is not online is something one needs to know)
            "locked" => row.line("Not there: nothing goes out").end(End::Pill("Turn off")).act(Act::AskVpnOff),
            _ => row.end(End::Pill("Turn off")).act(Act::AskVpnOff),
        })
    }

    /// What there is to know of a network (a touch takes it along), how fast it is, and that the phone is to forget it.
    fn network_pieces(&self, net: &Network) -> Vec<P> {
        let mut out = Vec::new();
        if self.state.is_joined(net) {
            out.extend(self.dbm(net).map(|dbm| Row::new("Signal").value(signal(dbm))));
            let facts = [("IP address", self.state.ip.clone()), ("Router", self.state.router.clone()), ("DNS", self.state.dns.clone()), ("Wi-Fi address", self.state.mac.to_uppercase())];
            out.extend(facts.into_iter().filter(|(_, v)| !v.is_empty()).map(|(name, v)| Row::new(name).value(v.clone()).copies(Act::Copy(v))));
            out.push(tested(if self.own.tested { &self.sees.net } else { NOT_YET }, Act::Test));
        }
        let mut out: Vec<P> = out.into_iter().map(Piece::Row).collect();
        out.push(if out.is_empty() { Piece::Note("The phone is not in it now.".into()) } else { Piece::Gap });
        out.push(Piece::Row(Row::new("Forget this network").act(Act::AskForget(net.clone()))));
        out
    }

    fn relay_says(&self) -> &'static str {
        if let Some(problem) = self.sees.relay_problem {
            return problem;
        }
        match self.sees.relay.as_str() {
            "online" => "Connected",
            "joined" => "Your iPhone has joined",
            "waiting" => "Waiting for your iPhone",
            _ if self.sees.relay_failed => "It could not start",
            _ => "Starting",
        }
    }
    fn relay_pieces(&self) -> Vec<P> {
        const HOW: &str = "Open Violet Relay on your iPhone and type this code there.";
        const AGAIN: &str = "Pair your iPhone again: the connection is now encrypted and has a new code. Update Violet Relay on it first.";
        let (on, there) = (self.sees.relay_on, self.sees.relay == "online");
        let code: Vec<String> = self.sees.code.as_bytes().chunks(4).map(|g| String::from_utf8_lossy(g).into_owned()).collect();
        let mut out = vec![
            Piece::Row(Row::new("Go online through my iPhone").end(End::Switch(on)).act(Act::Relay(!on))),
            Piece::Code { code: if code.len() == 5 { format!("{}\n{}", code[..3].join(" "), code[3..].join(" ")) } else { "\u{2013}".into() }, line: if on { self.relay_says().into() } else { HOW.into() }, going: on && !there && !self.sees.relay_failed },
        ];
        if self.sees.relay_again {
            out.insert(0, Piece::Fault(AGAIN.into()));
        }
        if !on {
            // (the code is the radio's while it is on)
            out.push(Piece::Row(Row::new("New code").act(Act::NewCode)));
        } else if !there {
            out.push(Piece::Note(format!("{HOW} If it does not take the code, update Violet Relay.")));
        }
        out
    }

    /// What is said of a password: what went wrong, or what is still missing.
    fn hint(net: &Network, text: &str, error: Option<&str>) -> Option<P> {
        match error {
            Some(e) => Some(Piece::Fault(e.into())),
            None => (net.security != Security::Wpa3 && text.chars().count() < 8).then(|| Piece::Note("At least 8 characters.".into())),
        }
    }

    fn sign_in_pieces(&self, form: &Form, error: Option<&str>) -> Vec<P> {
        let caret = |field| form.focus == Some(field) && self.joining.is_none();
        let name = |i: Option<usize>| i.and_then(|i| form.certs.get(i)).map_or("None on this phone".to_string(), |c| c.name.clone());
        let typed = |field, name: &str, text: String, hint: &str| Piece::Field { name: name.into(), text, hint: hint.into(), caret: caret(field), act: Some(Act::Focus(field)), pill: None };
        let mut out = vec![
            Piece::label("Sign in with"),
            Piece::Choice { key: "method", words: vec!["Password".into(), "Certificate".into()], chosen: usize::from(form.tls), acts: vec![Act::Method(false), Act::Method(true)] },
            typed(Field::Identity, "Name", form.identity.clone(), "you@company.com"),
        ];
        out.push(if form.tls {
            Piece::Row(Row::new("Certificate").value(name(form.client)).act(Act::Next(Field::Secret)))
        } else {
            typed(Field::Secret, "Password", "\u{2022}".repeat(form.password.chars().count()), "")
        });
        out.push(typed(Field::Server, "Server", form.server.clone(), "radius.company.com"));
        out.push(Piece::Row(Row::new("Authority").value(name(form.authority)).act(Act::Next(Field::Authority))));
        out.push(match error {
            Some(e) => Piece::Fault(e.into()),
            None if form.certs.is_empty() => Piece::Fault("The network\u{2019}s certificate has to be in /data/certificates first.".into()),
            None => Piece::Note("The server has to prove its name and its authority.".into()),
        });
        out
    }

    /// The page in view, or (`under`) the one it lies on.
    fn sheet(&self, under: bool) -> Sheet<Act> {
        let f = &self.pages.f;
        // (what stands under the keyboard can be pushed up over it)
        let keys = self.keyboard.top();
        let typed = |sheet: Sheet<Act>| if self.typing() { sheet.over(keys, keys) } else { sheet };
        let foot = if self.typing() { 800.0 - keys + s::APART } else { sheet::FOOT };
        let joining = self.joining.is_some();
        match &self.page {
            _ if self.own.relay && !under => Sheet::lay(f, RELAY, self.relay_pieces(), sheet::FOOT),
            Page::Password { net, text, show, error } if !under => {
                let field = Piece::Field {
                    name: String::new(),
                    text: if *show { text.clone() } else { "\u{2022}".repeat(text.chars().count()) },
                    hint: String::new(),
                    caret: !joining,
                    act: None,
                    pill: Some((if *show { "Hide" } else { "Show" }, Act::Show)),
                };
                let label = Piece::Label { key: "password", text: if joining { "Joining".into() } else { "Password".into() }, going: joining };
                typed(Sheet::lay(f, net.name(), [label, field].into_iter().chain(Self::hint(net, text, error.as_deref())).collect(), foot))
            }
            Page::Enterprise { net, form, error } if !under => typed(Sheet::lay(f, net.name(), self.sign_in_pieces(form, error.as_deref()), foot)),
            Page::Details { net } if !under => Sheet::lay(f, net.name(), self.network_pieces(net), sheet::FOOT),
            _ => Sheet::lay(f, "Wi-Fi", self.list_pieces(), sheet::FOOT),
        }
    }
    fn typing(&self) -> bool {
        matches!(self.page, Page::Password { .. }) || matches!(&self.page, Page::Enterprise { form, .. } if form.focus.is_some())
    }

    // ------------------------------------------------------------ one page over the other

    /// `page` comes over the networks.
    pub(super) fn open(&mut self, page: Page) {
        self.field.clear();
        self.page = page;
        self.own.tested = false;
        self.pages.go(1);
    }
    /// The networks again.
    pub(super) fn close(&mut self) {
        self.page = Page::List;
        self.own.relay = false;
        self.pages.go(0);
    }
    /// The page over them was drawn away.
    pub fn left(&mut self) {
        self.page = Page::List;
        self.own.relay = false;
        self.pages.left(0);
    }
    /// What was looked for: the page of the iPhone's internet, or a row that is lit.
    pub fn find(&mut self, name: &str) {
        if name == RELAY {
            self.own.relay = true;
            self.pages.left(1);
        } else {
            let sheet = self.sheet(false);
            self.pages.light(&sheet, name);
        }
    }

    // ------------------------------------------------------------ how it looks

    pub(super) fn draw_studio(&self, c: &mut Canvas, old: &Fonts) {
        match self.written() {
            Some((text, kind)) => {
                self.field.kind(kind);
                self.field.dark(s::dark());
                self.field.around(c, &self.pages.f, text, |c| self.pages.draw(c, &self.sheet(false)));
            }
            None => self.pages.draw(c, &self.sheet(false)),
        }
        if self.typing() {
            if s::dark() { self.keyboard.draw_dark(c, old) } else { self.keyboard.draw(c, old) }
        }
        self.pages.draw_over(c);
    }
    pub fn draw_under(&self, c: &mut Canvas) {
        self.pages.draw_under(c, &self.sheet(true));
    }
    pub fn lively(&self) -> Vec<violet::Rect> {
        self.pages.lively(&self.sheet(false)).into_iter().chain(self.written().map(|w| self.field.lives(w.0)).unwrap_or_default()).collect()
    }
    /// What is typed on the page in view, and whether it is a secret.
    pub(super) fn written(&self) -> Option<(&str, Kind)> {
        match &self.page {
            _ if self.joining.is_some() => None,
            Page::Password { text, show, .. } => Some((text, if *show { Kind::Shown } else { Kind::Secret })),
            Page::Enterprise { form, .. } => match form.focus? {
                Field::Identity => Some((&form.identity, Kind::Write)),
                Field::Secret if !form.tls => Some((&form.password, Kind::Secret)),
                Field::Server => Some((&form.server, Kind::Write)),
                _ => None,
            },
            _ => None,
        }
    }
    fn written_mut(&mut self) -> Option<(&mut String, &mut Option<String>)> {
        match &mut self.page {
            Page::Password { text, error, .. } => Some((text, error)),
            Page::Enterprise { form, error, .. } => match form.focus? {
                Field::Identity => Some((&mut form.identity, error)),
                Field::Secret if !form.tls => Some((&mut form.password, error)),
                Field::Server => Some((&mut form.server, error)),
                _ => None,
            },
            _ => None,
        }
    }
    /// A finger on what is typed. True: it is the text's.
    pub(super) fn touch_field(&mut self, kind: u16, x: i32, y: i32) -> bool {
        if self.written().is_none() {
            return false;
        }
        // (the page has the field and the page itself apart)
        let field = std::mem::take(&mut self.field);
        let did = self.written_mut().and_then(|(text, error)| {
            let did = field.touch(text, kind, x as f32 / fp::SCALE, y as f32 / fp::SCALE)?;
            if matches!(did, violet::select::Did::Put { .. }) {
                *error = None;
            }
            Some(did)
        });
        self.field = field;
        if did.is_some() {
            self.pages.cancel();
        }
        did.is_some()
    }

    /// One turn of the loop: true when it is to be drawn again.
    pub(super) fn tick_studio(&mut self) -> bool {
        let idle = matches!(self.page, Page::List) && !self.own.relay && !self.off && !self.state.hosting && !self.busy() && !self.sees.net.running;
        let looks = idle && self.own.looked.is_none_or(|at| at.elapsed() > LOOKS);
        if looks {
            self.scan();
        }
        // (the keyboard's own time: a key that is held, its menus)
        let (keys, again) = if self.types() { self.keyboard.tick() } else { Default::default() };
        let typed = again || !keys.is_empty();
        self.keyed(keys);
        let written = self.written().is_some_and(|w| self.field.step(w.0, &self.keyboard)) | typed;
        if self.field.took() {
            self.pages.cancel();
        }
        self.pages.tick(&self.sheet(false)) | written | looks
    }
    pub fn wait(&self) -> Option<Duration> {
        let keys = self.keyboard.next_tick().filter(|_| self.types()).map(|at| at.saturating_duration_since(Instant::now()));
        self.pages.wait().into_iter().chain(self.written().and_then(|_| self.field.due())).chain(keys).min()
    }

    // ------------------------------------------------------------ a finger

    /// Something went wrong, or is done.
    pub(super) fn say(&mut self, name: &str, line: &str) {
        if s::on() {
            self.pages.say(name, line);
        } else {
            self.message = Some(if line.is_empty() { name.into() } else { line.into() });
        }
    }

    /// (the keyboard took its own already: wifi.rs `touch`)
    pub(super) fn touch_studio(&mut self, kind: u16, x: i32, y: i32, t_us: u64) {
        if let Some(did) = self.pages.touch(&self.sheet(false), kind, x, y, t_us) {
            self.follow(did);
        }
    }

    fn follow(&mut self, did: Did<Act>) {
        let act = match did {
            Did::Back if self.own.relay => return self.close(),
            Did::Back => return self.activate(Hit::Home),
            Did::Yes => match self.own.asks.take() {
                Some(Asks::Forget(net)) => {
                    if self.looks_around() {
                        self.own.next = Some(Next::Forget(net.clone()));
                    }
                    self.forget(&net);
                    return self.close();
                }
                Some(Asks::Vpn) => {
                    self.wants = Some(Action::VpnStop);
                    return;
                }
                None => return,
            },
            Did::Act(act) => act,
            Did::Slid(..) | Did::Rests(..) | Did::Hours(..) => return,
        };
        match act {
            Act::Power(on) => self.power(on),
            Act::Choose(net) => self.choose_net(net),
            Act::Copy(text) => {
                if violet::clip::copy(&text).is_err() {
                    self.say("Could not copy", "");
                }
            }
            Act::Test => {
                self.own.tested = true;
                self.wants = Some(Action::NetTest);
            }
            Act::OpenRelay => {
                self.own.relay = true;
                self.pages.go(1);
            }
            Act::Relay(on) => self.wants = Some(Action::Relay(on)),
            Act::NewCode => self.wants = Some(Action::NewCode),
            Act::Vpn => self.wants = Some(Action::VpnOpen),
            Act::AskVpnOff => {
                self.pages.ask("Turn off the VPN?", "The phone goes online without it.", "Turn off");
                self.own.asks = Some(Asks::Vpn);
            }
            Act::Show => self.activate(Hit::Show),
            Act::AskForget(net) => {
                let line = if net.security == Security::Open { "" } else { "You need the password to join it again." };
                self.pages.ask(format!("Forget {}?", net.name()), line, "Forget");
                self.own.asks = Some(Asks::Forget(net));
            }
            Act::Method(tls) => {
                if matches!(&self.page, Page::Enterprise { form, .. } if form.tls != tls) {
                    self.activate(Hit::Field(field(Field::Method)));
                }
            }
            Act::Focus(at) => {
                self.field.clear();
                self.activate(Hit::Field(field(at)));
            }
            Act::Next(at) => self.activate(Hit::Field(field(at))),
        }
    }

    /// The switch: away from every network, and stay away; or back to the one it knows.
    fn power(&mut self, on: bool) {
        self.message = None;
        if on {
            let _ = violet::sys("wifi resume");
            (self.off, self.own.next) = (false, None);
            self.refresh();
            self.scan();
        } else if self.looks_around() {
            (self.own.next, self.off) = (Some(Next::Leave), true);
        } else {
            self.activate(Hit::Disconnect);
            self.off = self.leaving || self.state.connected == 0;
        }
    }
    /// All that keeps the radio busy is that it looks for what is near.
    pub(super) fn looks_around(&self) -> bool {
        self.scanning && self.joining.is_none() && !self.leaving
    }
    /// It has looked: what was asked for meanwhile is done now.
    pub(super) fn goes_on(&mut self) -> bool {
        match self.own.next.take() {
            None => return false,
            Some(Next::Join) => {
                if let Some(j) = self.joining.take() {
                    self.join(j.net, j.key, j.typed, j.form);
                }
            }
            Some(Next::Leave) => self.activate(Hit::Disconnect),
            Some(Next::Forget(net)) => {
                self.forget(&net);
            }
        }
        true
    }
    /// What Settings' page for developers says of the network the phone is in.
    pub fn facts() -> Vec<(String, String)> {
        let state = wifi::state();
        let mut out = Vec::new();
        if let Some(dbm) = state.rssi.filter(|v| *v < 0) {
            out.push(("Signal".to_string(), format!("{dbm} dBm")));
        }
        let net = wifi::networks().into_iter().find(|n| state.is_joined(n));
        for row in net.map(|n| ui::fact_rows(&state, &n, true)).unwrap_or_default() {
            let name = match row.label.as_str() {
                "Status" | "IP address" | "Router" | "DNS server" | "Password" | "Sign-in" | "Wi-Fi MAC address" => continue,
                "Access point MAC" => "Access point",
                "Link mode" => "Link",
                name => name,
            };
            let value = row.value.unwrap_or_default().replace(" \u{b7} ", ", ");
            out.push((name.into(), if value.matches(':').count() == 5 { value.to_uppercase() } else { value }));
        }
        out
    }
}

fn field(of: Field) -> usize {
    ui::FIELDS.iter().position(|f| *f == of).unwrap_or(0)
}

/// Which row a network has, in whatever group it stands.
fn key_of(ssid: &[u8]) -> String {
    format!("net {}", wifi::hex(ssid))
}
/// The connection was not tested here.
const NOT_YET: &nettest::Outcome = &nettest::Outcome { running: false, started: false, names: nettest::Step::Waiting, trip: nettest::Step::Waiting, page: nettest::Step::Waiting, down: None };

/// A signal as one says it, and as the bows of its sign say it.
fn signal(dbm: i8) -> &'static str {
    ["Weak", "Good", "Strong"][usize::from(bows(Some(dbm))) - 1]
}
fn bows(dbm: Option<i8>) -> u8 {
    match dbm {
        Some(v) if v < -74 => 1,
        Some(v) if v < -60 => 2,
        _ => 3,
    }
}

#[cfg(test)]
#[path = "page_tests.rs"]
mod tests;
