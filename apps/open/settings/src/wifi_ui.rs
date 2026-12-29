//! Drawing Settings › Wi-Fi. Everything comes from `View`, so a preview can be
//! drawn without the devices.
use violet::faceplate::{
    self as fp,
    parts::{self, Row, Tone, Trail, FULL},
    tokens::{layout, size, space},
    Typography,
};
use violet::wifi::{Network, Security};
use violet::{Canvas, Fonts, Rect};

use super::faceplate::{self as fpage, Lamp};
use super::before;
use violet::keyboard::{self, Keyboard};

/// Logical pixels to the panel's.
fn px(v: f32) -> i32 {
    (v * fp::SCALE).round() as i32
}

/// Where a page's parts begin: under the name of the page, as on every Settings page.
fn window_top() -> f32 {
    parts::title_top(true) + fp::t().readout_md.line + layout::STACK_MD
}

/// The list page: the Wi-Fi row (its state), "Networks" over the list, which scrolls in a
/// window cut round, and Scan again under it.
pub const LIST_TOP: i32 = 516;
pub const LIST_BOTTOM: i32 = 1410;
/// A row of the list, in the panel's pixels: a row of the look.
pub fn row_h() -> i32 {
    px(fp::look().row)
}
/// The height of `rows` rows of the list.
fn rows_h(rows: usize) -> i32 {
    rows as i32 * row_h()
}
/// Scan again, under the list.
pub fn scan_rect(count: usize) -> Rect {
    let y = (LIST_TOP + rows_h(count.max(1))).min(LIST_BOTTOM) + px(layout::STACK_LG);
    Rect::new(px(layout::MARGIN), y, px(layout::MARGIN + FULL), y + row_h())
}

// The password page: the field, the line under it (its own part), Show, and Connect, 2 apart
// as the parts of a sheet are.
pub const FIELD: Rect = Rect::new(24, 356, 696, 452);
pub const SHOW: Rect = Rect::new(24, 524, 696, 620);
pub fn connect_rect() -> Rect {
    Rect::new(24, 624, 696, 624 + px(fp::look().key))
}
// The Enterprise page: one box per field, the line under them, the Connect key, the keyboard
// below.
pub const FORM_TOP: i32 = 308;
pub const FORM_ROW: i32 = 112;
pub fn form_connect() -> Rect {
    let y = FORM_TOP + FIELDS.len() as i32 * FORM_ROW + px(layout::STACK_SM) + px(2.0 * parts::caption_style().line) + px(layout::STACK_MD);
    Rect::new(24, y, 696, y + px(fp::look().key))
}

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
    Rect::new(24, y, 696, y + FORM_ROW - px(layout::SEAM))
}

/// What the Enterprise page holds while it is filled in.
#[derive(Clone, Debug, Default)]
pub struct Form {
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
    Password { net: Network, text: String, show: bool, error: Option<String> },
    Enterprise { net: Network, form: Form, error: Option<String> },
    Details { net: Network },
}

/// Something under the finger, drawn pressed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Hit {
    Home,
    Scan,
    Row(usize),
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
    pub scroll: i32,
    /// How far the details page is scrolled, in device px.
    pub detail_scroll: i32,
    pub pressed: Option<Hit>,
    /// How far each key that was touched has gone down (the spring `press`).
    pub presses: &'a parts::Presses,
    pub keyboard: &'a Keyboard,
}

impl View<'_> {
    fn is_saved(&self, ssid: &[u8]) -> bool {
        self.saved.contains(&ssid)
    }

    /// How far a key stands down now, held or not: down under the finger and back after it
    /// on the spring `press`, not in one frame.
    fn travel(&self, key: Hit) -> f32 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        key.hash(&mut h);
        self.presses.travel(h.finish(), self.pressed == Some(key))
    }
}

pub fn row_rect(i: usize, scroll: i32) -> Rect {
    let y = LIST_TOP + i as i32 * row_h() - scroll;
    Rect::new(px(layout::MARGIN), y, px(layout::MARGIN + FULL), y + row_h())
}

pub fn max_scroll(rows: usize) -> i32 {
    (rows_h(rows) - (LIST_BOTTOM - LIST_TOP)).max(0)
}

/// The details page: the rows Disconnect and Forget network, in a list under the facts.
fn detail_rows(here: bool, saved: bool) -> Vec<(Row, Hit)> {
    let mut rows = Vec::new();
    if here {
        rows.push((Row::new("Disconnect").icon("close"), Hit::Disconnect));
    }
    if saved {
        rows.push((Row::new("Forget network").icon("trash"), Hit::Forget));
    }
    rows
}

fn facts_top() -> f32 {
    window_top()
}

/// The joined network's signal in dBm, when Radio or the scan measured one.
fn signal(state: &violet::wifi::State, net: &Network) -> Option<i8> {
    if state.is_joined(net) { state.rssi.or(net.rssi).filter(|v| *v < 0) } else { None }
}

/// What the Status row says: connected or not, with the signal after it when there is one.
pub fn status_words(state: &violet::wifi::State, net: &Network) -> String {
    match (state.is_joined(net), signal(state, net)) {
        (true, Some(dbm)) => format!("Connected \u{b7} {dbm} dBm"),
        (true, None) => "Connected".into(),
        _ => "Not connected".into(),
    }
}

/// How the joined network's keys were agreed (the key management of the join, `State::keys`),
/// with what the access point asked for the future (Transition Disable bit 0); empty when the
/// runtime does not say.
fn key_exchange(state: &violet::wifi::State) -> String {
    let name = match state.keys {
        2 => "PSK",
        6 => "PSK (SHA-256)",
        8 => "SAE",
        1 => "802.1X",
        5 => "802.1X (SHA-256)",
        _ => return String::new(),
    };
    if state.transition_disable & 1 != 0 { format!("{name} \u{b7} WPA3 only") } else { name.to_string() }
}

/// The link's mode as Radio reports it: "802.11n \u{b7} 1 stream \u{b7} 20 MHz"; empty when it does not.
fn link_mode(state: &violet::wifi::State, channel: u32) -> String {
    let name = match state.generation {
        1 if channel > 14 => "802.11a",
        1 => "802.11b/g",
        4 => "802.11n",
        5 => "802.11ac",
        6 => "802.11ax",
        _ => return String::new(),
    };
    let mut out = name.to_string();
    if state.streams != 0 {
        out += &format!(" \u{b7} {} stream{}", state.streams, if state.streams == 1 { "" } else { "s" });
    }
    if state.width != 0 {
        out += &format!(" \u{b7} {} MHz", state.width);
    }
    out
}

/// The facts of the details page, top to bottom. Status' value is drawn beside its lamp
/// (`details`, `status_words`). Channel is the channel, its band and its frequency: the one in
/// use while the network is the joined one. For the joined network the link follows as far as
/// the runtime and Radio report it, a row that is not known left out: the phone's address, its
/// router and DNS server, the Wi-Fi (MAC) address it joined with and the access point's. Then
/// Security, with how the keys were agreed and the link's mode for the joined network, over
/// the password. They are more than stand over Disconnect and Forget network on one screen:
/// the page scrolls (`detail_max_scroll`).
pub fn fact_rows(state: &violet::wifi::State, net: &Network, saved: bool) -> Vec<Row> {
    let here = state.is_joined(net);
    let on = Network { channel: if here && state.channel != 0 { state.channel } else { net.channel }, ..net.clone() };
    let channel = if on.channel == 0 { "\u{2014}".to_string() } else { format!("{} \u{b7} {} \u{b7} {} MHz", on.channel, on.band(), on.mhz()) };
    let secret = if net.security == Security::Enterprise { "Sign-in" } else { "Password" };
    let kept = if net.security == Security::Open { "none" } else if saved { "saved on this phone" } else { "not saved" };
    let link = |label: &str, value: String, rows: &mut Vec<Row>| {
        if here && !value.is_empty() {
            rows.push(Row::new(label).value(value));
        }
    };
    let mut rows = vec![Row::new("Status"), Row::new("Channel").value(channel)];
    for (label, value) in [("IP address", &state.ip), ("Router", &state.router), ("DNS server", &state.dns), ("Wi-Fi MAC address", &state.mac), ("Access point MAC", &state.ap)] {
        link(label, value.clone(), &mut rows);
    }
    // How the link is kept: its security, then the password, at the foot of the facts.
    rows.push(Row::new("Security").value(net.security.name()));
    link("Key exchange", key_exchange(state), &mut rows);
    link("Link mode", link_mode(state, on.channel), &mut rows);
    rows.push(Row::new(secret).value(kept));
    rows
}

fn actions_top(f: &Typography, facts: &[Row]) -> f32 {
    facts_top() + before::list_height(f, facts) + layout::STACK_LG
}

/// Where the details page's rows can be seen: they scroll under the page's head.
fn detail_window() -> (i32, i32) {
    (px(facts_top()), px(fp::tokens::device::HANDSET.height - before::PAGE_FOOT))
}

/// How far the details page scrolls, in device px: its last row (Forget network, Disconnect,
/// or the last fact) ends 32 over the window's foot, as a Settings page ends; 0 when it all fits.
pub fn detail_max_scroll(state: &violet::wifi::State, net: &Network, saved: bool) -> i32 {
    let end = TYPE.with(|f| {
        let facts = fact_rows(state, net, saved);
        let actions: Vec<Row> = detail_rows(state.is_joined(net), saved).into_iter().map(|(r, _)| r).collect();
        if actions.is_empty() { facts_top() + before::list_height(f, &facts) } else { actions_top(f, &facts) + before::list_height(f, &actions) }
    });
    (px(end + 32.0) - detail_window().1).max(0)
}

/// Where Disconnect and Forget network stand under the facts, in the panel's pixels, the page
/// scrolled `scroll` device px. One scrolled out of the window is not there to be touched.
pub fn detail_rects(state: &violet::wifi::State, net: &Network, saved: bool, scroll: i32) -> (Option<Rect>, Option<Rect>) {
    let rows = detail_rows(state.is_joined(net), saved);
    let top = TYPE.with(|f| actions_top(f, &fact_rows(state, net, saved)));
    let h = fp::look().row;
    let (window_top, window_foot) = detail_window();
    let at = |hit: Hit| {
        let i = rows.iter().position(|(_, h2)| *h2 == hit)?;
        let r = Rect::new(px(layout::MARGIN), px(top + i as f32 * h) - scroll, px(layout::MARGIN + FULL), px(top + (i + 1) as f32 * h) - scroll);
        (r.y1 > window_top && r.y0 < window_foot).then_some(r)
    };
    (at(Hit::Disconnect), at(Hit::Forget))
}

thread_local! { static TYPE: Typography = Typography::load(); }

pub fn draw(c: &mut Canvas, f: &Fonts, v: &View) {
    parts::ground(c);
    TYPE.with(|t| match v.page {
        Page::List => list(c, t, v),
        Page::Password { net, text, show, error } => password(c, t, f, v, net, text, *show, error.as_deref()),
        Page::Enterprise { net, form, error } => enterprise(c, t, f, v, net, form, error.as_deref()),
        Page::Details { net } => details(c, t, v, net),
    });
}

fn head(c: &mut Canvas, f: &Typography, v: &View, title: &str) {
    before::head(c, f, title, v.pressed == Some(Hit::Home), v.travel(Hit::Home));
}

/// A row's value at the left of its lamp (the row has no value of its own then).
fn value_by_lamp(c: &mut Canvas, f: &Typography, top: f32, h: f32, value: &str) {
    // (in Studio no lamp stands at the right: the value ends where a row's words end, 26 in)
    let right = layout::MARGIN + FULL - layout::PAD_LG - size::LAMP_MD - space::S12;
    f.label_end(c, fp::t().label, value, right, top + (h - fp::t().label.line) / 2.0, fp::b().ink_2);
}

fn list(c: &mut Canvas, f: &Typography, v: &View) {
    head(c, f, v, "Wi-Fi");
    let x = layout::MARGIN;
    let status = if let Some(message) = v.message {
        message
    } else if v.busy == Some("leaving") {
        "Disconnecting\u{2026}"
    } else if v.joining.is_some() {
        "Connecting\u{2026}"
    } else if v.hosting {
        "Phone internet"
    } else if v.state.connected != 0 {
        if v.connected_name.is_empty() { "Connected" } else { &v.connected_name }
    } else {
        "Not connected"
    };
    // the state of Wi-Fi: a lamp and a word (Wi-Fi has no switch: the radio stays on)
    let lamp = if v.joining.is_some() || v.busy == Some("leaving") {
        Lamp::Busy
    } else if v.state.connected != 0 || v.hosting {
        Lamp::On
    } else {
        Lamp::None
    };
    let top = window_top();
    let tops = before::list(c, f, x, top, &[Row::new("Wi-Fi").caption(status)], None);
    fpage::row_lamp(c, x, FULL, tops[0], tops[1] - tops[0], lamp);
    let (list_top, list_bottom) = (LIST_TOP as f32 / fp::SCALE, LIST_BOTTOM as f32 / fp::SCALE);
    before::label(c, f, "Networks", x, list_top - parts::caption_style().line - layout::STACK_SM);
    if v.nets.is_empty() {
        f.label(c, fp::t().readout_sm, if v.busy == Some("scanning") { "Looking for networks" } else { "No networks found" }, x + layout::PAD, list_top, fp::g().ink_1);
    } else {
        let rows: Vec<Row> = v
            .nets
            .iter()
            .map(|net| {
                let joined = v.state.is_joined(net);
                let joining = v.joining == Some(net.id);
                let no = net.security == Security::Other;
                let word = if joined {
                    "connected"
                } else if joining {
                    "joining\u{2026}"
                } else if no {
                    "not supported"
                } else if v.is_saved(&net.ssid) {
                    "saved"
                } else if net.security == Security::Open {
                    "open"
                } else {
                    "secured"
                };
                let trail = if joined { Trail::Check(true) } else if joining { Trail::Check(false) } else { Trail::Chevron };
                let row = Row::new(net.name()).icon(if net.security == Security::Open { "wifi" } else { "lock" }).value(word).trail(trail);
                Row { disabled: no, ..row }
            })
            .collect();
        let bottom = (list_top + rows_h(rows.len()) as f32 / fp::SCALE).min(list_bottom);
        let clip = c.clip();
        c.set_clip(clip.intersect(fp::bounds(x, list_top, FULL, bottom - list_top)));
        let y = list_top - v.scroll as f32 / fp::SCALE;
        let pressed = match v.pressed {
            Some(Hit::Row(i)) => Some(i),
            _ => None,
        };
        let tops = before::list(c, f, x, y, &rows, pressed);
        for (i, net) in v.nets.iter().enumerate() {
            if v.joining == Some(net.id) {
                fpage::row_spinner(c, x, FULL, tops[i], tops[i + 1] - tops[i]);
            }
        }
        c.set_clip(clip);
        // what scrolls is cut by the window's round corners and nothing else (round 27: no
        // blurred edge inside an application)
        parts::round_window(c, x, list_top, FULL, bottom - list_top);
    }
    let scan = scan_rect(v.nets.len());
    let scanning = v.busy == Some("scanning");
    let sy = scan.y0 as f32 / fp::SCALE;
    let tops = before::list(c, f, x, sy, &[Row::new(if scanning { "Scanning\u{2026}" } else { "Scan again" }).icon("refresh")], (v.pressed == Some(Hit::Scan)).then_some(0));
    if scanning {
        fpage::row_spinner(c, x, FULL, tops[0], tops[1] - tops[0]);
    }
    fp::home_indicator(c);
}

/// A field: a box of the keys' tone with what is typed in it, and the caret while typing
/// (the field's word stands over it). No line round it.
fn field(c: &mut Canvas, f: &Typography, r: Rect, text: &str, caret: bool) {
    let (x, y, w, h) = (r.x0 as f32 / fp::SCALE, r.y0 as f32 / fp::SCALE, r.width() as f32 / fp::SCALE, r.height() as f32 / fp::SCALE);
    let bx = fp::b();
    fp::plate(c, fp::bounds(x, y, w, h), bx.key);
    let style = fp::t().label;
    let room = w - 2.0 * space::S16;
    // keep the end (where the caret is) in view
    let mut shown: Vec<char> = text.chars().collect();
    while f.width(style, &shown.iter().collect::<String>()) > room && !shown.is_empty() {
        shown.remove(0);
    }
    let shown: String = shown.into_iter().collect();
    let top = y + (h - style.line) / 2.0;
    f.label(c, style, &shown, x + space::S16, top, bx.ink_1);
    if caret {
        let at = x + space::S16 + if shown.is_empty() { violet::select::BEFORE } else { 0.0 };
        violet::select::behind(c, f, style, &shown, at, top, bx.accent);
    }
}

/// A line under a field, as a part of its own (.hs-note): a box, caption, ink-2, the fault
/// tone when it reports a refusal. Returns its height.
fn hs_note(c: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, text: &str, fault: bool) -> f32 {
    let style = parts::caption_style();
    let lines = parts::wrap(f, style, text, w - 2.0 * layout::PAD);
    let h = 2.0 * space::S8 + lines.len() as f32 * style.line;
    let bx = fp::b();
    fp::plate(c, fp::bounds(x, y, w, h), bx.key);
    for (i, l) in lines.iter().enumerate() {
        f.label(c, style, l, x + layout::PAD, y + space::S8 + i as f32 * style.line, if fault { bx.fault } else { bx.ink_2 });
    }
    h
}

#[allow(clippy::too_many_arguments)]
fn key_at(c: &mut Canvas, f: &Typography, r: Rect, word: &str, glyph: Option<&str>, tone: Tone, pressed: bool, travel: f32) {
    let (x, y, w, h) = (r.x0 as f32 / fp::SCALE, r.y0 as f32 / fp::SCALE, r.width() as f32 / fp::SCALE, r.height() as f32 / fp::SCALE);
    parts::key_moving(c, f, x, y, w, h, word, glyph, tone, pressed, travel);
}

/// A key that cannot be pressed yet: the key's tone, the print faint (fp-button disabled).
fn key_off(c: &mut Canvas, f: &Typography, r: Rect, word: &str) {
    let (x, y, w, h) = (r.x0 as f32 / fp::SCALE, r.y0 as f32 / fp::SCALE, r.width() as f32 / fp::SCALE, r.height() as f32 / fp::SCALE);
    let bx = fp::b();
    fp::plate(c, fp::bounds(x, y, w, h), bx.key);
    let style = fp::look().key_text();
    f.label_mid(c, style, word, x, x + w, y + (h - style.line) / 2.0, bx.ink_4);
}

/// The Connect key: strong, turning while it joins, faint until the page is complete.
fn connect(c: &mut Canvas, f: &Typography, r: Rect, v: &View, ready: bool) {
    if v.joining.is_some() {
        key_at(c, f, r, "", None, Tone::Strong, false, v.travel(Hit::Connect));
        let b = fp::b();
        let (cx, cy) = ((r.x0 + r.x1) as f32 / 2.0 / fp::SCALE, (r.y0 + r.y1) as f32 / 2.0 / fp::SCALE);
        fpage::spinner(c, cx, cy, size::ICON_MD, b.on_strong, b.strong);
    } else if !ready {
        key_off(c, f, r, "Connect");
    } else {
        let (x, y, w, h) = (r.x0 as f32 / fp::SCALE, r.y0 as f32 / fp::SCALE, r.width() as f32 / fp::SCALE, r.height() as f32 / fp::SCALE);
        let (fill, ink) = parts::key_tones(Tone::Strong, v.pressed == Some(Hit::Connect));
        // down and back on the spring `press`, the tone at once
        let travel = v.travel(Hit::Connect);
        if let Some(fill) = fill {
            fp::plate(c, fp::bounds(x + travel, y + travel, w - 2.0 * travel, h - 2.0 * travel), fill);
        }
        // pressed, the word shrinks with the plate round its middle (parts::key)
        let k = (h - 2.0 * travel) / h;
        let base = fp::look().key_text();
        let style = fp::Style { size: base.size * k, line: base.line * k, ..base };
        f.label_mid(c, style, "Connect", x, x + w, y + (h - style.line) / 2.0, ink);
    }
}

#[allow(clippy::too_many_arguments)]
fn password(c: &mut Canvas, f: &Typography, old: &Fonts, v: &View, net: &Network, text: &str, show: bool, error: Option<&str>) {
    head(c, f, v, &net.name());
    let x = layout::MARGIN;
    parts::note(c, f, &format!("Password for {}", net.name()), x, FIELD.y0 as f32 / fp::SCALE - parts::caption_style().line - layout::STACK_SM, FULL);
    let shown: String = if show { text.to_string() } else { "\u{2022}".repeat(text.chars().count()) };
    field(c, f, FIELD, &shown, v.joining.is_none());
    let n = text.len();
    // WPA3-only networks take shorter passwords; WPA2 (and transition mode, which WPA2
    // devices join too) at least 8.
    let least = if net.security == Security::Wpa3 { 1 } else { 8 };
    let (hint, fault) = match error {
        Some(e) => (e.to_string(), true),
        None if n < least => (format!("{} more {} at least", least - n, if least - n == 1 { "character" } else { "characters" }), false),
        None if net.security == Security::Wpa3 => ("A WPA3 network: up to 63 characters".to_string(), false),
        None => ("8 to 63 characters".to_string(), false),
    };
    hs_note(c, f, x, FIELD.y1 as f32 / fp::SCALE + layout::SEAM_TIGHT, FULL, &hint, fault);
    key_at(c, f, SHOW, if show { "Hide" } else { "Show" }, None, Tone::Key, v.pressed == Some(Hit::Show), v.travel(Hit::Show));
    let ready = if net.security == Security::Wpa3 { violet::wifi::valid_sae_password(text) } else { violet::wifi::valid_passphrase(text) };
    connect(c, f, connect_rect(), v, ready);
    if keyboard::TOP > connect_rect().y1 {
        v.keyboard.draw(c, old);
    }
}

fn details(c: &mut Canvas, f: &Typography, v: &View, net: &Network) {
    let x = layout::MARGIN;
    let here = v.state.is_joined(net);
    let saved = v.is_saved(&net.ssid);
    let facts = fact_rows(v.state, net, saved);
    let actions = detail_rows(here, saved);
    // (as the list page: the boxes are drawn where the scroll puts them, the words moved with them)
    let off = v.detail_scroll as f32 / fp::SCALE;
    let rows = |c: &mut Canvas| {
        let tops = before::list(c, f, x, facts_top() - off, &facts, None);
        let h = tops[1] - tops[0];
        value_by_lamp(c, f, tops[0], h, &status_words(v.state, net));
        fpage::row_lamp(c, x, FULL, tops[0], h, if here { Lamp::On } else { Lamp::Off });
        if !actions.is_empty() {
            let busy = v.busy.is_some();
            let rows: Vec<Row> = actions
                .iter()
                .map(|(r, hit)| {
                    let r = if *hit == Hit::Disconnect && v.busy == Some("leaving") { Row::new("Disconnecting\u{2026}").icon("close") } else { r.clone() };
                    Row { disabled: busy, ..r }
                })
                .collect();
            let pressed = actions.iter().position(|(_, hit)| v.pressed == Some(*hit));
            before::list(c, f, x, actions_top(f, &facts) - off, &rows, pressed);
        }
    };
    let (top, foot) = detail_window();
    let clip = c.clip();
    c.set_clip(clip.intersect(Rect::new(0, top, px(fp::tokens::device::HANDSET.width), foot)));
    c.shifted(-v.detail_scroll, |c| rows(c));
    c.set_clip(clip);
    head(c, f, v, &net.name());
    fp::home_indicator(c);
}

#[allow(clippy::too_many_arguments)]
fn enterprise(c: &mut Canvas, f: &Typography, old: &Fonts, v: &View, net: &Network, form: &Form, error: Option<&str>) {
    head(c, f, v, &net.name());
    let name = |i: Option<usize>| i.and_then(|i| form.certs.get(i)).map_or("None installed".to_string(), |c| c.name.clone());
    let bx = fp::b();
    for (i, field) in FIELDS.iter().enumerate() {
        let r = field_rect(i);
        let (x, y, w, h) = (r.x0 as f32 / fp::SCALE, r.y0 as f32 / fp::SCALE, r.width() as f32 / fp::SCALE, r.height() as f32 / fp::SCALE);
        let focused = form.focus == Some(*field);
        let pressed = v.pressed == Some(Hit::Field(i));
        fp::plate(c, fp::bounds(x, y, w, h), if pressed { bx.key_pressed } else { bx.key });
        let (caption, text, typed) = match field {
            Field::Method => ("Method", if form.tls { "EAP-TLS: a certificate that is on this phone".to_string() } else { "PEAP: an identity and a password".to_string() }, false),
            Field::Identity => ("Identity", form.identity.clone(), true),
            Field::Secret if form.tls => ("Client certificate", name(form.client), false),
            Field::Secret => ("Password", "\u{2022}".repeat(form.password.chars().count()), true),
            Field::Server => ("Server name, as it stands on the server\u{2019}s certificate", form.server.clone(), true),
            Field::Authority => ("Certificate authority", name(form.authority), false),
        };
        let cap = parts::caption_style();
        let block = cap.line + fp::t().label.line;
        let top = y + (h - block) / 2.0;
        f.label(c, cap, &f.fit(cap, caption, w - 2.0 * space::S16), x + space::S16, top, bx.ink_2);
        let shown = f.fit(fp::t().label, &text, w - 2.0 * space::S16);
        f.label(c, fp::t().label, &shown, x + space::S16, top + cap.line, bx.ink_1);
        if typed && focused && v.joining.is_none() {
            let at = x + space::S16 + if shown.is_empty() { violet::select::BEFORE } else { 0.0 };
            violet::select::behind(c, f, fp::t().label, &shown, at, top + cap.line, bx.accent);
        }
    }
    let (hint, fault) = match error {
        Some(e) => (e.to_string(), true),
        None if form.certs.is_empty() => ("Put the network\u{2019}s CA certificate in /data/certificates first".to_string(), true),
        None => ("The server must prove this name and this authority. Certificates are read from /data/certificates.".to_string(), false),
    };
    let x = layout::MARGIN;
    let below = (FORM_TOP + FIELDS.len() as i32 * FORM_ROW) as f32 / fp::SCALE + layout::STACK_SM;
    for (i, l) in parts::wrap(f, parts::caption_style(), &hint, FULL - 2.0 * layout::PAD).iter().take(2).enumerate() {
        let g = fp::g();
        f.label(c, parts::caption_style(), l, x + layout::PAD, below + i as f32 * parts::caption_style().line, if fault { g.fault } else { g.ink_2 });
    }
    connect(c, f, form_connect(), v, form.ready());
    if form.focus.is_some() {
        v.keyboard.draw(c, old);
    }
}
