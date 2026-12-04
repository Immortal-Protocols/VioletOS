//! Drawing Settings › Wi-Fi. Everything comes from `View`, so a preview can be
//! drawn without the devices.
use std::f32::consts::PI;

use violet::wifi::{Network, Security};
use violet::{mix, rgb, Canvas, Color, Fonts, Rect, H, W};

use violet::keyboard::{self, Keyboard};

// Swiss Editorial Light palette
const BACKGROUND: Color = rgb(246, 245, 241);
const PANEL: Color = rgb(255, 255, 255);
const CARD_BORDER: Color = rgb(231, 229, 222);
const INK: Color = rgb(21, 21, 20);
const MUTED: Color = rgb(109, 107, 100);
const ACCENT: Color = rgb(43, 80, 216);
const GREEN: Color = rgb(31, 122, 76);
pub const ALERT: Color = rgb(200, 56, 56);
const ROW_PRESSED: Color = rgb(234, 232, 225);

fn swiss_slab(c: &mut Canvas, r: Rect, radius: f32, bg: Color) {
    c.round_rect(r, radius, CARD_BORDER);
    c.round_rect(r.inset(1), (radius - 1.0).max(1.0), bg);
}

// The list page.
pub const CARD: Rect = Rect::new(40, 220, W as i32 - 40, 360);
pub const LIST_TOP: i32 = 440;
pub const LIST_BOTTOM: i32 = 1410;
pub const ROW_H: i32 = 128;
pub const SCAN: Rect = Rect::new(60, 1440, W as i32 - 60, 1550);
// The password page.
pub const FIELD: Rect = Rect::new(40, 280, W as i32 - 40, 390);
pub const SHOW: Rect = Rect::new(W as i32 - 170, 296, W as i32 - 56, 374);
pub const CONNECT: Rect = Rect::new(40, 480, W as i32 - 40, 590);
// The details page.
pub const DISCONNECT: Rect = Rect::new(40, 795, W as i32 - 40, 905);
pub const EDIT: Rect = Rect::new(40, 1075, W as i32 - 40, 1185);
pub const FORGET: Rect = Rect::new(40, 935, W as i32 - 40, 1045);
// The Enterprise page: one row per field, the Connect button, the keyboard below.
pub const FORM_TOP: i32 = 214;
pub const FORM_ROW: i32 = 112;
pub const FORM_CONNECT: Rect = Rect::new(40, 920, W as i32 - 40, 1020);

/// A row of the Enterprise page.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Field {
    /// PEAP or EAP-TLS (a tap switches).
    Method,
    Identity,
    /// PEAP's password, or EAP-TLS's client certificate (a tap picks the next).
    Secret,
    /// The name the server's certificate must carry.
    Server,
    /// The authority it must chain to (a tap picks the next one).
    Authority,
}
pub const FIELDS: [Field; 5] = [Field::Method, Field::Identity, Field::Secret, Field::Server, Field::Authority];

pub fn field_rect(i: usize) -> Rect {
    let y = FORM_TOP + i as i32 * FORM_ROW;
    Rect::new(40, y, W as i32 - 40, y + FORM_ROW - 14)
}

/// What the Enterprise page holds while it is filled in.
#[derive(Clone, Debug, Default)]
pub struct Form {
    pub save_only: bool,
    /// EAP-TLS instead of PEAP.
    pub tls: bool,
    pub identity: String,
    pub password: String,
    pub server: String,
    /// The certificates in /data/certificates, and the chosen authority and
    /// (EAP-TLS) client certificate, as indexes into it.
    pub certs: Vec<violet::wifi::Certificate>,
    pub authority: Option<usize>,
    pub client: Option<usize>,
    /// The text field being typed into.
    pub focus: Option<Field>,
}

impl Form {
    /// The client certificates: the ones with a key beside them.
    pub fn clients(&self) -> Vec<usize> {
        (0..self.certs.len()).filter(|&i| self.certs[i].key.is_some()).collect()
    }
    /// Everything a join needs is there (an authority and a server name always).
    pub fn ready(&self) -> bool {
        !self.identity.is_empty()
            && !self.server.is_empty()
            && self.authority.is_some()
            && if self.tls { self.client.is_some() } else { !self.password.is_empty() }
    }
}

pub enum Page {
    List,
    Password { net: Network, text: String, show: bool, save_only: bool, error: Option<String> },
    Enterprise { net: Network, form: Form, error: Option<String> },
    Details { net: Network },
}

/// Something under the finger, drawn pressed.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Home,
    Scan,
    Row(usize),
    Inspect(usize),
    Edit,
    ConnectSaved,
    Show,
    Connect,
    Disconnect,
    Forget,
    Field(usize),
}

pub struct View<'a> {
    pub page: &'a Page,
    pub nets: &'a [Network],
    pub state: &'a violet::wifi::State,
    pub connected_name: String,
    pub hosting: bool,
    /// "scanning", "joining" or "leaving".
    pub busy: Option<&'a str>,
    /// The network being joined, by profile ID.
    pub joining: Option<u32>,
    /// The SSIDs with a saved password.
    pub saved: Vec<&'a [u8]>,
    /// A line for the status card: the last result or problem.
    pub message: Option<&'a str>,
    pub detail_failure: Option<u32>,
    pub scroll: i32,
    pub pressed: Option<Hit>,
    pub keyboard: &'a Keyboard,
    /// Animation phase for the spinner, 0..1.
    pub phase: f32,
}

impl View<'_> {
    fn is_saved(&self, ssid: &[u8]) -> bool {
        self.saved.contains(&ssid)
    }
}

const SECTION_GAP: i32 = 48;

pub fn row_rect(nets: &[Network], i: usize, scroll: i32) -> Rect {
    let gap = if nets[0].id != 0 && nets[i].id == 0 { SECTION_GAP } else { 0 };
    let y = LIST_TOP + i as i32 * ROW_H + gap - scroll;
    Rect::new(40, y, W as i32 - 40, y + ROW_H - 12)
}

pub fn max_scroll(nets: &[Network]) -> i32 {
    if nets.is_empty() { return 0; }
    (row_rect(nets, nets.len() - 1, 0).y1 + 12 - LIST_BOTTOM).max(0)
}

pub fn draw(c: &mut Canvas, f: &Fonts, v: &View) {
    c.fill(c.bounds(), BACKGROUND);
    match v.page {
        Page::List => list(c, f, v),
        Page::Password { net, text, show, save_only, error } => password(c, f, v, net, text, *show, *save_only, error.as_deref()),
        Page::Enterprise { net, form, error } => enterprise(c, f, v, net, form, error.as_deref()),
        Page::Details { net } => details(c, f, v, net),
    }
}

fn back(c: &mut Canvas, f: &Fonts, v: &View, label: &str) {
    let ink = if v.pressed == Some(Hit::Home) { ACCENT } else { INK };
    let clean = label.replace('‹', "<");
    f.bold(24.0).draw(c, &clean, 34, 130, ink);
    let badge = "VIOLET OS";
    let bw = f.bold(18.0).width(badge);
    f.bold(18.0).draw(c, badge, W as i32 - 34 - bw, 128, MUTED);
}

/// Wi-Fi arcs around a dot at (cx, cy); `bars` of three are lit.
pub fn signal(c: &mut Canvas, cx: f32, cy: f32, scale: f32, bars: u32, on: Color, off: Color) {
    c.circle(cx, cy, 5.0 * scale, if bars > 0 { on } else { off });
    for (k, r) in [16.0, 28.0, 40.0].iter().enumerate() {
        let ink = if bars as usize > k + 1 { on } else { off };
        c.arc(cx, cy, r * scale, 6.0 * scale, PI / 4.0, 3.0 * PI / 4.0, ink);
    }
}

fn lock(c: &mut Canvas, cx: f32, cy: f32, ink: Color, bg: Color) {
    c.ring(cx, cy - 8.0, 8.0, 4.0, ink);
    c.round_rect(Rect::new(cx as i32 - 11, cy as i32 - 6, cx as i32 + 11, cy as i32 + 12), 3.0, ink);
    c.circle(cx, cy + 3.0, 2.5, bg);
}

/// Eight dots around a circle, the brightest one going round.
fn spinner(c: &mut Canvas, cx: f32, cy: f32, r: f32, phase: f32, ink: Color) {
    let lead = (phase * 8.0) as i32;
    for k in 0..8 {
        let a = -(k as f32) * PI / 4.0;
        let age = (lead - k).rem_euclid(8) as f32;
        c.circle(cx + a.cos() * r, cy - a.sin() * r, r * 0.2, mix(ink, PANEL, age / 9.0));
    }
}

fn check(c: &mut Canvas, cx: f32, cy: f32, ink: Color) {
    c.line(cx - 14.0, cy, cx - 4.0, cy + 10.0, 6.0, ink);
    c.line(cx - 4.0, cy + 10.0, cx + 16.0, cy - 12.0, 6.0, ink);
}

/// A failed switch keeps its request pending while Radio restores the previous connection.
pub(super) fn status_card(v: &View, joining: Option<&Network>) -> (String, String, bool) {
    if v.state.link == "reconnecting" && !matches!(v.busy, Some("scanning" | "leaving")) {
        ("Reconnecting…".to_string(), String::new(), false)
    } else if let Some(n) = joining {
        ("Connecting…".to_string(), n.name(), true)
    } else if v.busy == Some("joining") {
        ("Connecting…".to_string(), "Saved network".to_string(), true)
    } else if v.busy == Some("scanning") {
        ("Scanning…".to_string(), v.connected_name.clone(), v.state.connected != 0)
    } else if v.busy == Some("leaving") {
        ("Disconnecting…".to_string(), v.connected_name.clone(), true)
    } else if v.state.link == "unavailable" {
        ("Wi-Fi unavailable".to_string(), String::new(), false)
    } else if v.state.link == "off" {
        ("Wi-Fi off".to_string(), String::new(), false)
    } else if v.hosting {
        ("Phone Internet is on".to_string(), "Choose a network to use Wi-Fi instead".to_string(), true)
    } else if v.state.connected != 0 {
        let n = if v.connected_name.is_empty() { "Online".to_string() } else { v.connected_name.clone() };
        ("Connected".to_string(), v.message.map_or(n, String::from), true)
    } else {
        ("Not connected".to_string(), v.message.unwrap_or("Choose a network below").to_string(), false)
    }
}

fn list(c: &mut Canvas, f: &Fonts, v: &View) {
    let (name, sub) = (f.medium(34.0), f.regular(25.0));
    // The rows first; the header and footer are drawn over whatever scrolled past.
    for (i, n) in v.nets.iter().enumerate() {
        let r = row_rect(v.nets, i, v.scroll);
        if n.id == 0 && i > 0 && v.nets[i - 1].id != 0 && (LIST_TOP..LIST_BOTTOM).contains(&(r.y0 - SECTION_GAP)) {
            f.medium(23.0).draw(c, "SAVED NETWORKS", 48, r.y0 - 15, MUTED);
        }
        if r.y1 < LIST_TOP || r.y0 > LIST_BOTTOM {
            continue;
        }
        let pressed = v.pressed == Some(Hit::Row(i));
        let bg = if pressed { ROW_PRESSED } else { PANEL };
        swiss_slab(c, r, 22.0, bg);
        let here = v.state.is_joined(n);
        let joining = v.joining == Some(n.id) && v.state.link != "reconnecting";
        let supported = n.security != Security::Other;
        signal(c, 96.0, (r.y0 + 70) as f32, 0.9, if n.id == 0 { 0 } else { n.bars() }, if here { ACCENT } else if supported && n.id != 0 { INK } else { MUTED }, mix(MUTED, bg, 0.5));
        if n.security != Security::Open {
            lock(c, 120.0, (r.y0 + 80) as f32, if supported { INK } else { MUTED }, bg);
        }
        let x = 160;
        name.draw(c, &name.fit(&n.name(), r.x1 - x - 90), x, r.y0 + 54, if supported { INK } else { MUTED });
        let mut parts: Vec<&str> = Vec::new();
        let state = if here {
            "Connected"
        } else if joining {
            "Connecting…"
        } else if n.id == 0 {
            "Out of range"
        } else if v.is_saved(&n.ssid) {
            "Saved"
        } else {
            ""
        };
        if !state.is_empty() {
            parts.push(state);
        }
        parts.push(n.security.label());
        if !n.band().is_empty() {
            parts.push(n.band());
        }
        sub.draw(c, &parts.join(" · "), x, r.y0 + 94, if here { ACCENT } else { MUTED });
        let (cx, cy) = ((r.x1 - 50) as f32, (r.y0 + r.height() / 2) as f32);
        if joining {
            spinner(c, cx, cy, 18.0, v.phase, ACCENT);
        } else if here {
            check(c, cx, cy, ACCENT);
        } else if v.is_saved(&n.ssid) {
            c.circle(cx, cy, 17.0, INK);
            c.circle(cx, cy, 14.5, bg);
            f.bold(23.0).centered(c, "i", cx as i32 - 18, cx as i32 + 18, cy as i32 + 8, INK);
        } else if supported {
            c.line(cx - 6.0, cy - 14.0, cx + 6.0, cy, 4.0, MUTED);
            c.line(cx + 6.0, cy, cx - 6.0, cy + 14.0, 4.0, MUTED);
        }
    }
    if v.nets.is_empty() {
        let text = if v.busy == Some("scanning") { "Looking for networks…" } else { "No networks found" };
        f.medium(30.0).centered(c, text, 0, W as i32, LIST_TOP + 120, MUTED);
    }
    c.fill(Rect::new(0, 0, W as i32, LIST_TOP - 6), BACKGROUND);
    c.fill(Rect::new(0, LIST_BOTTOM + 6, W as i32, H as i32), BACKGROUND);
    back(c, f, v, "‹ Settings");
    f.regular(48.0).draw(c, "Wi-Fi", 40, 180, INK);

    // The status card.
    swiss_slab(c, CARD, 24.0, PANEL);
    let (title, line) = (f.bold(34.0), f.medium(26.0));
    let joining = v.joining.or(v.state.target).and_then(|id| v.nets.iter().find(|n| n.id == id));
    let (head, detail, on) = status_card(v, joining);
    signal(c, 112.0, 312.0, 1.3, if on { violet::wifi::signal_bars(v.state.rssi.or_else(|| v.nets.iter().find(|n| v.state.is_joined(n)).and_then(|n| n.rssi))) } else { 0 }, if on { ACCENT } else { MUTED }, mix(MUTED, PANEL, 0.5));
    if v.busy.is_some() || joining.is_some() {
        spinner(c, (CARD.x1 - 56) as f32, 290.0, 20.0, v.phase, ACCENT);
    }
    title.draw(c, &title.fit(&head, CARD.x1 - 200 - 100), 200, 280, INK);
    let err = v.message.is_some() && joining.is_none() && v.state.connected == 0;
    let tint = if err { ALERT } else if on && joining.is_none() { ACCENT } else { MUTED };
    line.draw(c, &line.fit(&detail, CARD.x1 - 230), 200, 326, tint);

    let small = f.medium(23.0);
    let saved_at_top = v.nets.iter().position(|n| n.id == 0)
        .is_some_and(|i| i == 0 || row_rect(v.nets, i, v.scroll).y0 - SECTION_GAP < LIST_TOP);
    let section = if saved_at_top { "SAVED NETWORKS" } else { "NEARBY NETWORKS" };
    small.draw(c, section, 48, LIST_TOP - 22, MUTED);
    if v.busy == Some("scanning") {
        spinner(c, (W - 62) as f32, (LIST_TOP - 31) as f32, 12.0, v.phase, MUTED);
    }

    let idle = v.busy.is_none() || v.state.auto;
    let bg = if v.pressed == Some(Hit::Scan) { ROW_PRESSED } else { PANEL };
    let label = if v.busy == Some("scanning") { "Scanning…" } else { "Scan again" };
    violet::button(c, &f.bold(34.0), SCAN, label, bg, if idle { INK } else { MUTED });
}

fn password(c: &mut Canvas, f: &Fonts, v: &View, net: &Network, text: &str, show: bool, save_only: bool, error: Option<&str>) {
    back(c, f, v, "‹ Back");
    let title = f.bold(44.0);
    title.draw(c, &title.fit(&net.name(), W as i32 - 80), 40, 180, INK);
    f.medium(26.0).draw(c, if save_only { "New password for the next connection" } else { "Enter the network's password" }, 42, 240, MUTED);

    c.round_rect(FIELD, 24.0, ACCENT);
    c.round_rect(FIELD.inset(3), 22.0, PANEL);
    let face = f.medium(38.0);
    let shown: String = if show { text.to_string() } else { "•".repeat(text.chars().count()) };
    // Keep the end of a long password (where the caret is) in view.
    let room = SHOW.x0 - 20 - (FIELD.x0 + 28);
    let mut visible: Vec<char> = shown.chars().collect();
    while face.width(&visible.iter().collect::<String>()) > room && !visible.is_empty() {
        visible.remove(0);
    }
    let visible: String = visible.into_iter().collect();
    let base = FIELD.y0 + 70;
    let end = face.draw(c, &visible, FIELD.x0 + 28, base, INK);
    if v.joining.is_none() {
        c.fill(Rect::new(end + 3, base - 36, end + 6, base + 8), ACCENT);
    }
    let bg = if v.pressed == Some(Hit::Show) { ROW_PRESSED } else { BACKGROUND };
    violet::button(c, &f.medium(26.0), SHOW, if show { "Hide" } else { "Show" }, bg, INK);

    let n = text.len();
    // WPA3-only networks take shorter passwords; WPA2 (and transition mode,
    // which WPA2 devices join too) at least 8.
    let least = if net.security == Security::Wpa3 { 1 } else { 8 };
    let (hint, tint) = match error {
        Some(e) => (e.to_string(), ALERT),
        None if n > 0 && n < least => (format!("{} more character{} at least", least - n, if least - n == 1 { "" } else { "s" }), MUTED),
        None if net.security == Security::Wpa3 => ("WPA3 network: up to 63 characters".to_string(), MUTED),
        None => (format!("{} passwords have 8 to 63 characters", net.security.label()), MUTED),
    };
    let small = f.medium(25.0);
    small.draw(c, &small.fit(&hint, W as i32 - 90), 44, 440, tint);

    let ready = if net.security == Security::Wpa3 { violet::wifi::valid_sae_password(text) } else { violet::wifi::valid_passphrase(text) };
    let joining = v.joining.is_some();
    let (bg, ink) = if joining || !ready {
        (PANEL, MUTED)
    } else if v.pressed == Some(Hit::Connect) {
        (mix(ACCENT, BACKGROUND, 0.25), BACKGROUND)
    } else {
        (ACCENT, BACKGROUND)
    };
    violet::button(c, &f.bold(36.0), CONNECT, if joining { "Connecting…" } else if save_only { "Save password" } else { "Connect" }, bg, ink);
    if joining {
        spinner(c, (CONNECT.x1 - 60) as f32, (CONNECT.y0 + CONNECT.height() / 2) as f32, 20.0, v.phase, INK);
        if let Some(m) = v.message {
            small.centered(c, m, 0, W as i32, CONNECT.y1 + 50, MUTED);
        }
    }
    if keyboard::TOP > CONNECT.y1 {
        v.keyboard.draw(c, f);
    }
}

fn details(c: &mut Canvas, f: &Fonts, v: &View, net: &Network) {
    back(c, f, v, "‹ Back");
    let title = f.bold(44.0);
    title.draw(c, &title.fit(&net.name(), W as i32 - 80), 40, 180, INK);
    let here = v.state.is_joined(net);
    let line = f.medium(30.0);
    let mut y = 270;
    let mut row = |c: &mut Canvas, label: &str, value: &str| {
        f.medium(24.0).draw(c, label, 44, y, MUTED);
        let value_x = 292;
        line.draw(c, &line.fit(value, W as i32 - value_x - 40), value_x, y, INK);
        y += 64;
    };
    row(c, "Status", if here { "Connected" } else { "Not connected" });
    row(c, "Security", net.security.name());
    let current_channel = if here && v.state.channel != 0 { v.state.channel } else { net.channel };
    let channel = if current_channel == 0 { "—".to_string() } else { format!("{} · {}", current_channel, if current_channel <= 14 { "2.4 GHz" } else { "5 GHz" }) };
    row(c, "Channel", &channel);
    if let Some(rssi) = if here { v.state.rssi.or(net.rssi) } else { net.rssi } { row(c, "Signal", &format!("{rssi} dBm")); }
    let secret = if net.security == Security::Enterprise { "Sign-in" } else { "Password" };
    row(c, secret, if v.is_saved(&net.ssid) { "Saved on this phone" } else { "Not saved" });
    if here && v.state.channel != 0 {
        row(c, "Group-key replies", &format!("{} submitted", v.state.rekeys));
        if v.state.gtk_install_seen { row(c, "Group key installed", "Seen since radio start"); }
    }
    // Radio keeps one reason for all networks since startup. Keep it apart
    // from this profile's live link fields and its own last join failure.
    if v.state.deauth != 0 {
        f.medium(24.0).draw(c, "All networks since Wi-Fi started", 44, DISCONNECT.y0 - 88, MUTED);
        let reason = format!("Last access point disconnect · reason {}", v.state.deauth);
        f.medium(28.0).draw(c, &reason, 44, DISCONNECT.y0 - 42, INK);
    }
    if let Some(code) = v.detail_failure {
        f.medium(24.0).draw(c, "Last connection attempt in Settings", 44, EDIT.y1 + 72, MUTED);
        crate::pages::paragraph(c, &f.medium(28.0), violet::wifi::reason(code), 44, EDIT.y1 + 120, W as i32 - 88, ALERT);
    }
    let busy = v.busy.is_some();
    if here {
        let bg = if v.pressed == Some(Hit::Disconnect) { ROW_PRESSED } else { PANEL };
        violet::button(c, &f.bold(34.0), DISCONNECT, if v.busy == Some("leaving") { "Disconnecting…" } else { "Disconnect" }, bg, if busy { MUTED } else { INK });
    }
    if !here && net.id != 0 && v.is_saved(&net.ssid) {
        violet::button(c, &f.bold(34.0), DISCONNECT, "Connect", PANEL, if busy { MUTED } else { INK });
    }
    if v.is_saved(&net.ssid) && (net.security.personal() || net.security == violet::wifi::Security::Enterprise) {
        violet::button(c, &f.bold(34.0), EDIT, if net.security.personal() { "Change password" } else { "Edit sign-in" }, PANEL, if busy { MUTED } else { INK });
    }
    if v.is_saved(&net.ssid) {
        let bg = if v.pressed == Some(Hit::Forget) { ROW_PRESSED } else { PANEL };
        violet::button(c, &f.bold(34.0), FORGET, "Forget network", bg, if busy { MUTED } else { ALERT });
    }
}

fn enterprise(c: &mut Canvas, f: &Fonts, v: &View, net: &Network, form: &Form, error: Option<&str>) {
    back(c, f, v, "‹ Back");
    let title = f.bold(44.0);
    title.draw(c, &title.fit(&net.name(), W as i32 - 80), 40, 168, INK);
    let (label, value) = (f.medium(22.0), f.medium(32.0));
    let name = |i: Option<usize>| i.and_then(|i| form.certs.get(i)).map_or("None installed".to_string(), |c| c.name.clone());
    for (i, field) in FIELDS.iter().enumerate() {
        let r = field_rect(i);
        let focused = form.focus == Some(*field);
        let pressed = v.pressed == Some(Hit::Field(i));
        if focused {
            c.round_rect(r, 22.0, ACCENT);
            c.round_rect(r.inset(3), 20.0, PANEL);
        } else {
            swiss_slab(c, r, 20.0, if pressed { ROW_PRESSED } else { PANEL });
        }
        let (caption, text, typed) = match field {
            Field::Method => ("METHOD · TAP TO CHANGE", if form.tls { "EAP-TLS (client certificate)".to_string() } else { "PEAP (identity and password)".to_string() }, false),
            Field::Identity => ("IDENTITY", form.identity.clone(), true),
            Field::Secret if form.tls => ("CLIENT CERTIFICATE · TAP FOR THE NEXT", name(form.client), false),
            Field::Secret => ("PASSWORD", "•".repeat(form.password.chars().count()), true),
            Field::Server => ("SERVER NAME (ON ITS CERTIFICATE)", form.server.clone(), true),
            Field::Authority => ("CERTIFICATE AUTHORITY · TAP FOR THE NEXT", name(form.authority), false),
        };
        label.draw(c, caption, r.x0 + 24, r.y0 + 32, MUTED);
        let shown = value.fit(&text, r.width() - 60);
        let end = value.draw(c, &shown, r.x0 + 24, r.y0 + 78, INK);
        if typed && focused && v.joining.is_none() {
            c.fill(Rect::new(end + 3, r.y0 + 46, end + 6, r.y0 + 84), ACCENT);
        }
    }
    let small = f.medium(24.0);
    let hint = match error {
        Some(e) => (e.to_string(), ALERT),
        None if form.certs.is_empty() => ("Put the network's CA certificate in /data/certificates first".to_string(), ALERT),
        None => ("The server must prove this name and authority".to_string(), MUTED),
    };
    small.draw(c, &small.fit(&hint.0, W as i32 - 90), 44, FORM_CONNECT.y0 - 22, hint.1);
    let joining = v.joining.is_some();
    let (bg, ink) = if joining || !form.ready() {
        (PANEL, MUTED)
    } else if v.pressed == Some(Hit::Connect) {
        (mix(ACCENT, BACKGROUND, 0.25), BACKGROUND)
    } else {
        (ACCENT, BACKGROUND)
    };
    violet::button(c, &f.bold(36.0), FORM_CONNECT, if joining { "Connecting…" } else if form.save_only { "Save sign-in" } else { "Connect" }, bg, ink);
    if joining {
        spinner(c, (FORM_CONNECT.x1 - 60) as f32, (FORM_CONNECT.y0 + FORM_CONNECT.height() / 2) as f32, 20.0, v.phase, INK);
    }
    if form.focus.is_some() {
        v.keyboard.draw(c, f);
    }
}
