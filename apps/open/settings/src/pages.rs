//! Settings pages — Swiss Editorial Light design matching VioletOS Home & App Store.
use violet::{mix, Canvas, Color, Fonts, Rect, CITIES, W};

// Swiss Editorial Light tokens
#[allow(non_snake_case)]
fn BG_ALABASTER() -> Color {
    violet::faceplate::g().chassis
}
#[allow(non_snake_case)]
fn CARD_WHITE() -> Color {
    violet::faceplate::b().key
}
#[allow(non_snake_case)]
fn DIVIDER() -> Color {
    violet::faceplate::g().recess
}
#[allow(non_snake_case)]
fn HERO_DARK() -> Color {
    violet::faceplate::g().strong
}
#[allow(non_snake_case)]
fn INK() -> Color {
    violet::faceplate::g().ink_1
}
#[allow(non_snake_case)]
fn INK_BODY() -> Color {
    violet::faceplate::g().ink_2
}
#[allow(non_snake_case)]
fn MUTED() -> Color {
    violet::faceplate::g().ink_2
}
#[allow(non_snake_case)]
fn DIM() -> Color {
    violet::faceplate::g().ink_3
}
#[allow(non_snake_case)]
fn OPEN_BG() -> Color {
    violet::faceplate::b().key_pressed
}
#[allow(non_snake_case)]
fn COBALT() -> Color {
    violet::faceplate::g().accent
}
#[allow(non_snake_case)]
fn GOOD() -> Color {
    violet::faceplate::g().active
}
#[allow(non_snake_case)]
fn AMBER() -> Color {
    violet::faceplate::g().accent
}
#[allow(non_snake_case)]
fn DANGER() -> Color {
    violet::faceplate::g().fault
}
#[allow(non_snake_case)]
fn VERMILION() -> Color {
    violet::faceplate::g().fault
}

const BACK_BOX: Rect = Rect::new(28, 92, 240, 146);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Section {
    Menu,
    Wifi,
    Bluetooth,
    Display,
    PhoneLink,
    Time,
    AgentApps,
    Passcode,
    Power,
    About,
    Updates,
}

/// Grouped Swiss menu order:
/// CONNECTIVITY (0..3), DEVICE (3..6), SYSTEM (6..10)
pub const MENU: [(Section, &str); 10] = [
    (Section::Wifi, "Wi-Fi"),
    (Section::Bluetooth, "Bluetooth"),
    (Section::PhoneLink, "Phone Link"),
    (Section::Display, "Display"),
    (Section::Time, "Date & Time"),
    (Section::Passcode, "Passcode"),
    (Section::AgentApps, "Agent Apps"),
    (Section::Updates, "Updates"),
    (Section::About, "About"),
    (Section::Power, "Power"),
];

const GROUPS: [(&str, usize, usize); 3] = [
    ("CONNECTIVITY", 0, 3),
    ("DEVICE", 3, 6),
    ("SYSTEM", 6, 10),
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Back,
    Row(usize),
    /// Violet Shield's link to the Mac, on or off.
    Shield,
    Relay,
    NewCode,
    City(usize),
    Delete(usize),
    DeleteAll,
    PassSet,
    PassOff,
    PowerOff,
    BrightnessBar,
    BrightnessPreset(u8),
}

#[derive(Clone, PartialEq, Debug)]
pub struct Installed {
    pub name: String,
    pub title: String,
    pub bytes: u64,
}

pub fn parse_installed(text: &str) -> Vec<Installed> {
    text.lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            let (name, bytes, title) = (f.next()?, f.next()?, f.next().unwrap_or(""));
            if name.starts_with('.') || f.next() == Some("package") {
                return None;
            }
            Some(Installed {
                name: name.into(),
                bytes: bytes.parse().ok()?,
                title: if title.is_empty() { name.into() } else { title.into() },
            })
        })
        .collect()
}

#[derive(Clone, Default, PartialEq)]
pub struct Status {
    pub wifi: String,
    pub usb_phase: Option<u32>,
    pub bt_on: bool,
    pub bt_open: bool,
    pub bt_bonds: usize,
    pub shield_known: bool,
    /// Violet Shield's link to the Mac is on ("shield" on=1): off until the user turns it on.
    pub shield_on: bool,
    pub shield_linked: bool,
    pub shield_rules: u32,
    pub frozen: Vec<String>,
    pub relay: String,
    pub relay_failure: u32,
    pub battery: i32,
    /// Charger state from `power` ("charging", "full", "too-hot", ...; empty or "none" without one).
    pub charge: String,
    pub volume: i32,
    pub brightness: u8,
    pub city: usize,
    pub clock_set: bool,
    pub minute: i64,
    pub installed: Vec<Installed>,
    pub passcode: bool,
}

pub struct View<'a> {
    pub section: Section,
    pub status: &'a Status,
    pub code: &'a str,
    pub relay_on: bool,
    pub pressed: Option<Hit>,
    pub confirm: Option<usize>,
    pub note: &'a str,
}

const PAD_X: i32 = 34;
const ROW_H: i32 = 104;
const GROUP_LABEL_H: i32 = 40;
const GROUP_GAP: i32 = 28;
const MENU_START_Y: i32 = 236;

fn group_top(g: usize) -> i32 {
    let mut y = MENU_START_Y;
    for k in 0..g {
        let count = (GROUPS[k].2 - GROUPS[k].1) as i32;
        y += GROUP_LABEL_H + count * ROW_H + GROUP_GAP;
    }
    y
}

pub fn menu_rect(i: usize) -> Rect {
    for (g, &(_, start, end)) in GROUPS.iter().enumerate() {
        if i >= start && i < end {
            let y0 = group_top(g) + GROUP_LABEL_H + (i - start) as i32 * ROW_H;
            return Rect::new(PAD_X, y0, W as i32 - PAD_X, y0 + ROW_H);
        }
    }
    Rect::new(PAD_X, MENU_START_Y, W as i32 - PAD_X, MENU_START_Y + ROW_H)
}
pub const SHIELD_BUTTON: Rect = Rect::new(W as i32 - 246, 268, W as i32 - 60, 336);
pub const RELAY_BUTTON: Rect = Rect::new(34, 1010, W as i32 - 34, 1106);
pub const NEW_CODE: Rect = Rect::new(34, 1132, W as i32 - 34, 1228);
const CITY_TOP: i32 = 280;
const CITY_ROW: i32 = 112;
pub fn city_rect(i: usize) -> Rect {
    let (col, row) = (i as i32 % 2, i as i32 / 2);
    let x = 34 + col * 334;
    let y = CITY_TOP + row * CITY_ROW;
    Rect::new(x, y, x + 318, y + CITY_ROW - 14)
}
const APPS_TOP: i32 = 280;
const APP_ROW: i32 = 118;
pub const MAX_LISTED: usize = 8;
pub fn app_rect(i: usize) -> Rect {
    let y = APPS_TOP + i as i32 * APP_ROW;
    Rect::new(34, y, W as i32 - 34, y + APP_ROW - 14)
}
pub fn delete_rect(i: usize) -> Rect {
    let r = app_rect(i);
    Rect::new(r.x1 - 186, r.y0 + 18, r.x1 - 18, r.y1 - 18)
}
pub const DELETE_ALL: Rect = Rect::new(34, 1300, W as i32 - 34, 1396);
pub const PASS_SET: Rect = Rect::new(34, 1010, W as i32 - 34, 1106);
pub const PASS_OFF: Rect = Rect::new(34, 1132, W as i32 - 34, 1228);
pub const POWER_OFF: Rect = Rect::new(34, 540, W as i32 - 34, 642);
pub const BRIGHTNESS_BAR: Rect = Rect::new(34, 440, W as i32 - 34, 534);
pub const BRIGHTNESS_PRESETS: [u8; 4] = [25, 50, 75, 100];
pub fn brightness_preset_rect(i: usize) -> Rect {
    let gap = 16;
    let total_w = W as i32 - 68;
    let bw = (total_w - gap * 3) / 4;
    let x = 34 + i as i32 * (bw + gap);
    Rect::new(x, 576, x + bw, 668)
}
pub fn brightness_from_x(x: i32) -> u8 {
    let frac = ((x - BRIGHTNESS_BAR.x0).clamp(0, BRIGHTNESS_BAR.width()) as u32 * 95) / BRIGHTNESS_BAR.width().max(1) as u32;
    (5 + frac).clamp(5, 100) as u8
}
pub const CONFIRM_POWER: usize = usize::MAX - 1;

pub fn hit(v: &View, x: i32, y: i32) -> Option<Hit> {
    if BACK_BOX.contains(x, y) {
        return Some(Hit::Back);
    }
    match v.section {
        Section::Menu => (0..MENU.len()).find(|&i| menu_rect(i).contains(x, y)).map(Hit::Row),
        Section::PhoneLink if v.status.shield_known && SHIELD_BUTTON.contains(x, y) => Some(Hit::Shield),
        Section::PhoneLink if relay_usable(v.status) => {
            if RELAY_BUTTON.contains(x, y) {
                Some(Hit::Relay)
            } else if !v.relay_on && NEW_CODE.contains(x, y) {
                Some(Hit::NewCode)
            } else {
                None
            }
        }
        Section::Time => (0..CITIES.len()).find(|&i| city_rect(i).contains(x, y)).map(Hit::City),
        Section::AgentApps => {
            let n = v.status.installed.len().min(MAX_LISTED);
            if n > 0 && DELETE_ALL.contains(x, y) {
                return Some(Hit::DeleteAll);
            }
            (0..n).find(|&i| delete_rect(i).contains(x, y)).map(Hit::Delete)
        }
        Section::Passcode if PASS_SET.contains(x, y) => Some(Hit::PassSet),
        Section::Passcode if v.status.passcode && PASS_OFF.contains(x, y) => Some(Hit::PassOff),
        Section::Power => POWER_OFF.contains(x, y).then_some(Hit::PowerOff),
        Section::Display => {
            if BRIGHTNESS_BAR.contains(x, y) {
                Some(Hit::BrightnessBar)
            } else {
                (0..BRIGHTNESS_PRESETS.len())
                    .find(|&i| brightness_preset_rect(i).contains(x, y))
                    .map(|i| Hit::BrightnessPreset(BRIGHTNESS_PRESETS[i]))
            }
        }
        _ => None,
    }
}

fn relay_usable(s: &Status) -> bool {
    s.relay != "unavailable"
}

fn swiss_card(c: &mut Canvas, r: Rect, radius: f32, bg: Color) {
    c.round_rect(r, radius, bg);
}

fn header(c: &mut Canvas, f: &Fonts, v: &View, _back: &str, title: &str) {
    // Notch-safe top bar (y = 92..146, cleanly below teardrop camera at y = 0..84)
    let ink = if v.pressed == Some(Hit::Back) { COBALT() } else { INK() };
    super::faceplate::back_key(c, ink);

    f.bold(48.0).draw(c, title, PAD_X, 204, INK());
}

fn chevron(c: &mut Canvas, x: f32, y: f32) {
    c.line(x - 5.0, y - 9.0, x + 4.0, y, 2.6, DIM());
    c.line(x + 4.0, y, x - 5.0, y + 9.0, 2.6, DIM());
}

fn draw_row_badge(c: &mut Canvas, f: &Fonts, section: Section, x: i32, cy: i32) {
    let r = Rect::new(x, cy - 23, x + 46, cy + 23);
    let (tint, glyph_col) = match section {
        Section::Wifi | Section::Bluetooth | Section::AgentApps => (mix(CARD_WHITE(), COBALT(), 0.11), COBALT()),
        Section::PhoneLink | Section::Updates => (mix(CARD_WHITE(), GOOD(), 0.11), GOOD()),
        Section::Display => (mix(CARD_WHITE(), AMBER(), 0.12), AMBER()),
        Section::Power => (mix(CARD_WHITE(), VERMILION(), 0.12), VERMILION()),
        _ => (OPEN_BG(), INK_BODY()),
    };
    c.round_rect(r, 12.0, tint);
    let cx = (r.x0 + r.x1) as f32 * 0.5;
    let fcy = cy as f32;
    match section {
        Section::Wifi => {
            c.arc(cx, fcy + 7.0, 14.0, 2.4, 0.78, 2.36, glyph_col);
            c.arc(cx, fcy + 7.0, 8.5, 2.4, 0.82, 2.32, glyph_col);
            c.circle(cx, fcy + 8.0, 2.8, glyph_col);
        }
        Section::Bluetooth => {
            c.line(cx, fcy - 11.0, cx, fcy + 11.0, 2.6, glyph_col);
            c.line(cx, fcy - 11.0, cx + 7.0, fcy - 4.0, 2.4, glyph_col);
            c.line(cx + 7.0, fcy - 4.0, cx - 6.0, fcy + 5.0, 2.4, glyph_col);
            c.line(cx, fcy + 11.0, cx + 7.0, fcy + 4.0, 2.4, glyph_col);
            c.line(cx + 7.0, fcy + 4.0, cx - 6.0, fcy - 5.0, 2.4, glyph_col);
        }
        Section::PhoneLink => {
            c.round_rect(Rect::new(cx as i32 - 9, cy - 11, cx as i32 + 9, cy + 11), 5.0, glyph_col);
            c.round_rect(Rect::new(cx as i32 - 5, cy - 7, cx as i32 + 5, cy + 7), 3.0, tint);
        }
        Section::Display => {
            c.circle(cx, fcy, 6.5, glyph_col);
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                c.line(cx + a.cos() * 10.0, fcy + a.sin() * 10.0, cx + a.cos() * 13.5, fcy + a.sin() * 13.5, 2.2, glyph_col);
            }
        }
        Section::Time => {
            c.ring(cx, fcy, 11.0, 2.4, glyph_col);
            c.line(cx, fcy, cx, fcy - 6.5, 2.4, glyph_col);
            c.line(cx, fcy, cx + 5.0, fcy + 2.0, 2.4, glyph_col);
        }
        Section::Passcode => {
            c.arc(cx, fcy - 4.0, 6.5, 2.4, 0.0, std::f32::consts::PI, glyph_col);
            c.round_rect(Rect::new(cx as i32 - 9, cy - 3, cx as i32 + 9, cy + 11), 4.0, glyph_col);
        }
        Section::AgentApps => {
            for (dx, dy) in [(-7, -7), (3, -7), (-7, 3), (3, 3)] {
                c.round_rect(Rect::new(cx as i32 + dx, cy + dy, cx as i32 + dx + 7, cy + dy + 7), 2.0, glyph_col);
            }
        }
        Section::Updates => {
            c.line(cx, fcy + 9.0, cx, fcy - 8.0, 2.8, glyph_col);
            c.line(cx, fcy - 8.0, cx - 6.5, fcy - 1.5, 2.8, glyph_col);
            c.line(cx, fcy - 8.0, cx + 6.5, fcy - 1.5, 2.8, glyph_col);
            c.line(cx - 8.0, fcy + 11.0, cx + 8.0, fcy + 11.0, 2.4, glyph_col);
        }
        Section::About => {
            c.ring(cx, fcy, 11.0, 2.2, glyph_col);
            f.bold(18.0).centered(c, "i", r.x0, r.x1, cy + 7, glyph_col);
        }
        Section::Power => {
            c.arc(cx, fcy + 1.0, 9.5, 2.6, -0.9, 4.05, glyph_col);
            c.line(cx, fcy - 11.0, cx, fcy - 1.0, 2.8, glyph_col);
        }
        Section::Menu => {}
    }
}

fn paragraph(c: &mut Canvas, f: &violet::Face, text: &str, x: i32, mut y: i32, width: i32, ink: Color) -> i32 {
    let mut line = String::new();
    for word in text.split_whitespace() {
        let next = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if f.width(&next) > width && !line.is_empty() {
            f.draw(c, &line, x, y, ink);
            y += (f.size() * 1.42) as i32;
            line = word.to_string();
        } else {
            line = next;
        }
    }
    if !line.is_empty() {
        f.draw(c, &line, x, y, ink);
        y += (f.size() * 1.42) as i32;
    }
    y
}

pub fn time_lines(s: &Status) -> (String, &'static str) {
    if !s.clock_set {
        return ("Clock not set".into(), "Join Wi-Fi and the network sets it");
    }
    match violet::time::local(violet::time::zone(s.city), s.minute * 60) {
        Some(l) => (format!("{} · {} · {}", l.time(), l.date(), l.zone()), "Set from the network"),
        None => ("—".into(), ""),
    }
}

pub fn charge_label(charge: &str) -> Option<&'static str> {
    match charge {
        "charging" => Some("Charging"),
        "full" => Some("Charged"),
        "too-hot" => Some("Paused · too warm"),
        "too-cold" => Some("Paused · too cold"),
        "no-temperature" => Some("Paused · no sensor"),
        "fault" => Some("Charger fault"),
        "not-charging" => Some("Not charging"),
        _ => None,
    }
}

pub fn menu_value(s: &Status, section: Section) -> (String, bool) {
    match section {
        Section::Wifi => (s.wifi.clone(), s.wifi != "Not connected"),
        Section::Bluetooth => match (s.bt_on, s.bt_bonds) {
            (false, _) => ("Off".into(), false),
            (true, 0) => ("On".into(), true),
            (true, n) => (format!("On · {n} paired"), true),
        },
        Section::Display => (format!("{}%", s.brightness), false),
        Section::PhoneLink => {
            let shield = match (s.shield_known, s.shield_on, s.shield_linked) {
                (false, _, _) => "",
                (true, false, _) => "Shield off",
                (true, true, true) => "Shield linked",
                (true, true, false) => "Shield waiting",
            };
            let relay = match s.relay.as_str() {
                "online" => "Internet on",
                "waiting" | "joined" | "starting" => "Starting",
                _ => "",
            };
            let parts: Vec<&str> = [shield, relay].into_iter().filter(|p| !p.is_empty()).collect();
            (if parts.is_empty() { "Not linked".into() } else { parts.join(" · ") }, s.shield_linked || s.relay == "online")
        }
        Section::Time => (CITIES[s.city.min(CITIES.len() - 1)].into(), false),
        Section::Passcode => ((if s.passcode { "On" } else { "Off" }).into(), s.passcode),
        Section::AgentApps => {
            let n = s.installed.len();
            (if n == 0 { "None".into() } else { format!("{n} apps") }, false)
        }
        Section::Updates => ("Check".into(), false),
        Section::Power => match (s.battery >= 0, charge_label(&s.charge)) {
            (true, Some(lbl)) => (format!("{}% · {lbl}", s.battery), matches!(s.charge.as_str(), "charging" | "full")),
            (true, None) => (format!("{}%", s.battery), false),
            (false, Some(lbl)) => (lbl.into(), false),
            (false, None) => (String::new(), false),
        },
        Section::About => ("XT2163DL".into(), false),
        _ => (String::new(), false),
    }
}

pub fn draw(c: &mut Canvas, f: &Fonts, v: &View) {
    c.fill(c.bounds(), BG_ALABASTER());
    let s = v.status;
    match v.section {
        Section::Menu => {
            header(c, f, v, "< Home", "Settings");
            let (title, value) = (f.bold(28.0), f.regular(24.0));
            for (g, &(glabel, start, end)) in GROUPS.iter().enumerate() {
                let gy = group_top(g);
                f.bold(17.0).draw(c, glabel, PAD_X + 6, gy + 24, MUTED());
                let count = (end - start) as i32;
                let card = Rect::new(PAD_X, gy + GROUP_LABEL_H, W as i32 - PAD_X, gy + GROUP_LABEL_H + count * ROW_H);
                swiss_card(c, card, 22.0, CARD_WHITE());

                for i in start..end {
                    let (section, name) = MENU[i];
                    let r = menu_rect(i);
                    if v.pressed == Some(Hit::Row(i)) {
                        c.round_rect(r.inset(2), 18.0, OPEN_BG());
                    }
                    if i > start {
                        c.fill(Rect::new(r.x0 + 86, r.y0, r.x1 - 20, r.y0 + 1), DIVIDER());
                    }
                    let cy = (r.y0 + r.y1) / 2;
                    draw_row_badge(c, f, section, r.x0 + 22, cy);
                    let name_col = if section == Section::Power { VERMILION() } else { INK() };
                    title.draw(c, name, r.x0 + 86, cy + 10, name_col);
                    let (text, lit) = menu_value(s, section);
                    if !text.is_empty() {
                        let fit = value.fit(&text, 250);
                        let w = value.width(&fit);
                        value.draw(c, &fit, r.x1 - 48 - w, cy + 9, if lit { GOOD() } else { MUTED() });
                    }
                    chevron(c, (r.x1 - 26) as f32, cy as f32);
                }
            }
        }
        Section::Wifi | Section::Updates | Section::Bluetooth => {}
        Section::PhoneLink => {
            header(c, f, v, "< Settings", "Phone Link");
            let card = Rect::new(PAD_X, 244, W as i32 - PAD_X, 434);
            swiss_card(c, card, 24.0, CARD_WHITE());
            f.bold(18.0).draw(c, "VIOLET SHIELD", 66, 294, MUTED());
            let (head, tint) = if !s.frozen.is_empty() {
                (format!("Froze {}", s.frozen.join(", ")), DANGER())
            } else if s.shield_known && !s.shield_on {
                ("Off".to_string(), MUTED())
            } else if s.shield_linked {
                ("Linked to your Mac".to_string(), GOOD())
            } else {
                ("Waiting for your Mac".to_string(), INK())
            };
            let big = f.bold(32.0);
            big.draw(c, &big.fit(&head, SHIELD_BUTTON.x0 - 80), 66, 344, tint);
            let rules = format!("{} rule{} in force", s.shield_rules, if s.shield_rules == 1 { "" } else { "s" });
            let line = if !s.shield_known {
                "Not running on this phone"
            } else if !s.shield_on {
                "Turn on to have your Mac check apps"
            } else {
                &rules
            };
            f.regular(24.0).draw(c, line, 66, 392, MUTED());
            if s.shield_known {
                let on = s.shield_on;
                let bg = if v.pressed == Some(Hit::Shield) { DIVIDER() } else if on { OPEN_BG() } else { COBALT() };
                let fg = if on { INK() } else { CARD_WHITE() };
                c.round_rect(SHIELD_BUTTON, 18.0, bg);
                f.bold(24.0).centered(c, if on { "Turn off" } else { "Turn on" }, SHIELD_BUTTON.x0, SHIELD_BUTTON.x1, SHIELD_BUTTON.y0 + 42, fg);
            }

            let card = Rect::new(PAD_X, 462, W as i32 - PAD_X, 970);
            swiss_card(c, card, 24.0, CARD_WHITE());
            f.bold(18.0).draw(c, "PHONE INTERNET", 66, 512, MUTED());
            let state = match s.relay.as_str() {
                "online" => "Online through your phone",
                "joined" => "Your phone joined",
                "waiting" => "Waiting for your phone",
                "starting" => "Starting...",
                "unavailable" => "Not available on this phone",
                "busy" => "Checking...",
                _ if v.relay_on && s.relay_failure != 0 => "Couldn't start",
                _ => "Off",
            };
            big.draw(c, state, 66, 562, if s.relay == "online" { GOOD() } else { INK() });
            let mut y = 626;
            if relay_usable(s) {
                f.bold(18.0).draw(c, "PAIRING CODE", 66, y, MUTED());
                let spaced = if v.code.len() == 12 { format!("{} {} {}", &v.code[..4], &v.code[4..8], &v.code[8..]) } else { "—".into() };
                f.bold(48.0).draw(c, &spaced, 66, y + 66, COBALT());
                y += 126;
            }
            paragraph(c, &f.regular(24.0), "Open Violet Relay on your iPhone, enter the code and tap Join to share cellular internet.", 66, y, card.width() - 64, MUTED());
            if relay_usable(s) {
                let on = v.relay_on;
                let bg = if v.pressed == Some(Hit::Relay) { OPEN_BG() } else if on { HERO_DARK() } else { COBALT() };
                violet::button(c, &f.bold(30.0), RELAY_BUTTON, if on { "Turn off" } else { "Turn on" }, bg, CARD_WHITE());
                if !on {
                    let bg = if v.pressed == Some(Hit::NewCode) { DIVIDER() } else { OPEN_BG() };
                    violet::button(c, &f.bold(28.0), NEW_CODE, "New code", bg, INK());
                }
            }
            if !v.note.is_empty() {
                f.regular(24.0).centered(c, v.note, 0, W as i32, 1290, DANGER());
            }
        }
        Section::Time => {
            header(c, f, v, "< Settings", "Date & Time");
            f.regular(24.0).draw(c, "Home shows the local time for your city", PAD_X, 250, MUTED());
            let (now, note) = time_lines(s);
            f.bold(28.0).draw(c, &now, PAD_X, 1476, if s.clock_set { INK() } else { MUTED() });
            f.regular(22.0).draw(c, note, PAD_X, 1516, MUTED());
            let face = f.bold(26.0);
            for (i, city) in CITIES.iter().enumerate() {
                let r = city_rect(i);
                let chosen = s.city == i;
                swiss_card(c, r, 20.0, if v.pressed == Some(Hit::City(i)) { OPEN_BG() } else { CARD_WHITE() });
                face.draw(c, &face.fit(city, r.width() - 72), r.x0 + 24, r.y0 + r.height() / 2 + 9, if chosen { COBALT() } else { INK() });
                if chosen {
                    let (cx, cy) = ((r.x1 - 32) as f32, (r.y0 + r.height() / 2) as f32);
                    c.line(cx - 10.0, cy, cx - 2.0, cy + 8.0, 4.0, COBALT());
                    c.line(cx - 2.0, cy + 8.0, cx + 11.0, cy - 9.0, 4.0, COBALT());
                }
            }
        }
        Section::AgentApps => {
            header(c, f, v, "< Settings", "Agent Apps");
            f.regular(24.0).draw(c, "Installed apps on this phone", PAD_X, 250, MUTED());
            if s.installed.is_empty() {
                paragraph(c, &f.regular(28.0), "No installed apps yet. Open App Store or ask Violet Agent to build one.", PAD_X, 340, W as i32 - 68, MUTED());
            }
            let (title, small) = (f.bold(28.0), f.regular(22.0));
            for (i, a) in s.installed.iter().take(MAX_LISTED).enumerate() {
                let r = app_rect(i);
                swiss_card(c, r, 22.0, CARD_WHITE());
                let d = delete_rect(i);
                title.draw(c, &title.fit(&a.title, d.x0 - r.x0 - 50), r.x0 + 26, r.y0 + 46, INK());
                small.draw(c, &format!("{} KB", (a.bytes + 1023) / 1024), r.x0 + 26, r.y0 + 82, MUTED());
                let confirm = v.confirm == Some(i);
                let bg = if v.pressed == Some(Hit::Delete(i)) { DIVIDER() } else if confirm { DANGER() } else { OPEN_BG() };
                violet::button(c, &f.bold(24.0), d, if confirm { "Confirm" } else { "Delete" }, bg, if confirm { CARD_WHITE() } else { DANGER() });
            }
            if s.installed.len() > MAX_LISTED {
                small.draw(c, &format!("and {} more", s.installed.len() - MAX_LISTED), PAD_X, app_rect(MAX_LISTED).y0 + 28, MUTED());
            }
            if !s.installed.is_empty() {
                let confirm = v.confirm == Some(usize::MAX);
                let bg = if v.pressed == Some(Hit::DeleteAll) { DIVIDER() } else if confirm { DANGER() } else { CARD_WHITE() };
                let label = if confirm { "Tap again to delete all".to_string() } else { format!("Delete all {}", s.installed.len()) };
                violet::button(c, &f.bold(28.0), DELETE_ALL, &label, bg, if confirm { CARD_WHITE() } else { DANGER() });
            }
            if !v.note.is_empty() {
                f.regular(24.0).centered(c, v.note, 0, W as i32, 1460, DANGER());
            }
        }
        Section::Passcode => {
            header(c, f, v, "< Settings", "Passcode");
            let card = Rect::new(PAD_X, 244, W as i32 - PAD_X, 412);
            swiss_card(c, card, 24.0, CARD_WHITE());
            f.bold(34.0).draw(c, if s.passcode { "On" } else { "Off" }, 66, 312, if s.passcode { GOOD() } else { INK() });
            let line = if s.passcode { "Required at start and when waking" } else { "Anyone holding the phone can use it" };
            f.regular(24.0).draw(c, line, 66, 360, MUTED());
            paragraph(c, &f.regular(25.0), "Passcodes are entered on the trusted system keypad (VIOLET SYSTEM) so no app ever sees your digits.", PAD_X, 476, W as i32 - 68, MUTED());
            let bg = if v.pressed == Some(Hit::PassSet) { HERO_DARK() } else { COBALT() };
            violet::button(c, &f.bold(30.0), PASS_SET, if s.passcode { "Change passcode" } else { "Set passcode" }, bg, CARD_WHITE());
            if s.passcode {
                let bg = if v.pressed == Some(Hit::PassOff) { DIVIDER() } else { OPEN_BG() };
                violet::button(c, &f.bold(28.0), PASS_OFF, "Turn off", bg, DANGER());
            }
            if !v.note.is_empty() {
                f.regular(24.0).centered(c, v.note, 0, W as i32, 1290, DANGER());
            }
        }
        Section::Power => {
            header(c, f, v, "< Settings", "Power");
            let card = Rect::new(PAD_X, 244, W as i32 - PAD_X, 504);
            swiss_card(c, card, 24.0, CARD_WHITE());
            let head = if s.battery >= 0 { format!("Battery {}%", s.battery) } else { "Power control".into() };
            let end = f.bold(34.0).draw(c, &head, 66, 312, INK());
            if let Some(lbl) = charge_label(&s.charge) {
                let col = if matches!(s.charge.as_str(), "charging" | "full") { GOOD() } else { MUTED() };
                f.bold(24.0).draw(c, lbl, end + 22, 312, col);
            }
            paragraph(c, &f.regular(25.0), "Press the power button to sleep or wake the display. Hold it on any screen to open the power sheet.", 66, 372, card.width() - 64, MUTED());
            let confirm = v.confirm == Some(CONFIRM_POWER);
            let bg = if v.pressed == Some(Hit::PowerOff) { DIVIDER() } else if confirm { DANGER() } else { VERMILION() };
            violet::button(c, &f.bold(30.0), POWER_OFF, if confirm { "Tap again to power off" } else { "Power off" }, bg, CARD_WHITE());
            if !v.note.is_empty() {
                f.regular(24.0).centered(c, v.note, 0, W as i32, 720, DANGER());
            }
        }
        Section::Display => {
            header(c, f, v, "< Settings", "Display");
            let card = Rect::new(PAD_X, 244, W as i32 - PAD_X, 408);
            swiss_card(c, card, 24.0, CARD_WHITE());
            f.bold(34.0).draw(c, &format!("Brightness · {}%", s.brightness), 66, 312, INK());
            f.regular(24.0).draw(c, "Tap or drag the bar below to adjust backlight", 66, 362, MUTED());

            swiss_card(c, BRIGHTNESS_BAR, 24.0, CARD_WHITE());
            let fill_w = ((BRIGHTNESS_BAR.width() as u32 * s.brightness.min(100) as u32) / 100).max(52) as i32;
            let fill = Rect::new(BRIGHTNESS_BAR.x0 + 2, BRIGHTNESS_BAR.y0 + 2, (BRIGHTNESS_BAR.x0 + fill_w).min(BRIGHTNESS_BAR.x1 - 2), BRIGHTNESS_BAR.y1 - 2);
            c.round_rect(fill, 22.0, COBALT());
            f.bold(28.0).centered(c, &format!("{}%", s.brightness), BRIGHTNESS_BAR.x0, BRIGHTNESS_BAR.x1, BRIGHTNESS_BAR.y0 + 58, if s.brightness > 48 { CARD_WHITE() } else { INK() });

            for (i, &pct) in BRIGHTNESS_PRESETS.iter().enumerate() {
                let r = brightness_preset_rect(i);
                let active = s.brightness == pct;
                let bg = if v.pressed == Some(Hit::BrightnessPreset(pct)) {
                    DIVIDER()
                } else if active {
                    HERO_DARK()
                } else {
                    CARD_WHITE()
                };
                if !active {
                    swiss_card(c, r, 20.0, bg);
                } else {
                    c.round_rect(r, 20.0, bg);
                }
                f.bold(26.0).centered(c, &format!("{pct}%"), r.x0, r.x1, r.y0 + 56, if active { CARD_WHITE() } else { INK() });
            }
        }
        Section::About => {
            header(c, f, v, "< Settings", "About");
            let card = Rect::new(PAD_X, 244, W as i32 - PAD_X, 710);
            swiss_card(c, card, 24.0, CARD_WHITE());
            let (label, value) = (f.regular(25.0), f.bold(26.0));
            let rows = [
                ("System", "VioletOS".to_string()),
                ("Device", "Moto G Pure (XT2163DL)".to_string()),
                ("Kernel", "seL4 microkernel (AArch64)".to_string()),
                ("Battery", match (s.battery >= 0, charge_label(&s.charge)) {
                    (true, Some(lbl)) => format!("{}% · {lbl}", s.battery),
                    (true, None) => format!("{}%", s.battery),
                    (false, Some(lbl)) => lbl.into(),
                    (false, None) => "—".into(),
                }),
                ("Agent apps", s.installed.len().to_string()),
                ("Wi-Fi", s.wifi.clone()),
            ];
            let usb = s.usb_phase.map(|phase| ("USB startup", if phase & 0x80000000 != 0 {
                format!("EP{} cmd {} ({:04x})", (phase >> 24) & 1, (phase >> 16) & 15, phase & 0xffff)
            } else { match phase {
                0 => "Starting", 1 => "Halting controller", 2 => "Resetting controller",
                3 => "Preparing endpoints", 4 => "Controller running",
                5 => "Enabling power", 6 => "Enabling clocks", 7 => "Starting PHY", _ => "Unknown",
            }.to_string() }));
            for (k, (name, val)) in rows.iter().chain(usb.iter()).enumerate() {
                let y = 310 + k as i32 * 64;
                if k > 0 {
                    c.fill(Rect::new(66, y - 40, card.x1 - 32, y - 39), DIVIDER());
                }
                label.draw(c, name, 66, y, MUTED());
                value.draw(c, &value.fit(val, card.x1 - 32 - 260), 260, y, INK());
            }
        }
    }
}
