//! The Settings pages other than Wi-Fi. Everything is drawn from `View`, so a
//! preview can be drawn without the devices.
use violet::paper::{slab, ALERT, CREAM, GOOD, MUTED, PAPER, PAPER_PRESSED, PAPER_RAISED, VIOLET};
use violet::{Canvas, Fonts, Rect, CITIES, HOME_BOX, W};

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
    /// Settings › Updates (updates.rs), drawn by its own module like Wi-Fi.
    Updates,
}

/// The menu, in order (Passcode last but one, so the rows above keep their places).
pub const MENU: [(Section, &str); 10] = [
    (Section::Wifi, "Wi-Fi"),
    (Section::Bluetooth, "Bluetooth"),
    (Section::Display, "Display"),
    (Section::PhoneLink, "Phone Link"),
    (Section::Time, "Date & Time"),
    (Section::AgentApps, "Agent Apps"),
    (Section::Passcode, "Passcode"),
    (Section::About, "About"),
    (Section::Updates, "Updates"),
    (Section::Power, "Power"),
];

/// Something under the finger, drawn pressed.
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
    /// Set or change the passcode, or turn it off: the runtime's own keypad asks.
    PassSet,
    PassOff,
    /// Power: power off (tapped twice).
    PowerOff,
    /// Display brightness bar or quick preset (percent 10..=100).
    BrightnessBar,
    BrightnessPreset(u8),
}

/// An app Violet Agent installed.
#[derive(Clone, PartialEq, Debug)]
pub struct Installed {
    pub name: String,
    pub title: String,
    pub bytes: u64,
}

/// "name<TAB>bytes<TAB>title[<TAB>package]" lines from "installed": the apps,
/// leaving out packages (Python, which the apps need) and the ".free" line.
pub fn parse_installed(text: &str) -> Vec<Installed> {
    text.lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            let (name, bytes, title) = (f.next()?, f.next()?, f.next().unwrap_or(""));
            if name.starts_with('.') || f.next() == Some("package") {
                return None;
            }
            Some(Installed { name: name.into(), bytes: bytes.parse().ok()?, title: if title.is_empty() { name.into() } else { title.into() } })
        })
        .collect()
}

#[derive(Clone, Default, PartialEq)]
pub struct Status {
    pub wifi: String,
    pub usb_phase: Option<u32>,
    pub bt_on: bool,
    pub bt_open: bool,
    /// Devices the phone is bonded with (the host's `bonds=`).
    pub bt_bonds: usize,
    pub shield_known: bool,
    /// Violet Shield's link to the Mac is on ("shield" on=1): off until the user turns it on.
    pub shield_on: bool,
    pub shield_linked: bool,
    pub shield_rules: u32,
    pub frozen: Vec<String>,
    /// Phone Internet: "off", "starting", "waiting", "joined", "online", "unavailable" or "busy".
    pub relay: String,
    pub relay_failure: u32,
    pub battery: i32,
    pub volume: i32,
    pub brightness: u8,
    pub city: usize,
    /// The system clock was set from the network ("time" in /dev/violet/sys).
    pub clock_set: bool,
    /// The system clock in minutes since 1970, so the page redraws as it turns.
    pub minute: i64,
    pub installed: Vec<Installed>,
    /// A passcode is set ("passcode" in /dev/violet/sys).
    pub passcode: bool,
}

pub struct View<'a> {
    pub section: Section,
    pub status: &'a Status,
    /// The saved Phone Internet pairing code and whether it should be on.
    pub code: &'a str,
    pub relay_on: bool,
    pub pressed: Option<Hit>,
    /// The app whose Delete was tapped once (usize::MAX: Delete all).
    pub confirm: Option<usize>,
    pub note: &'a str,
}

const MENU_TOP: i32 = 240;
const MENU_ROW: i32 = 116;

pub fn menu_rect(i: usize) -> Rect {
    let y = MENU_TOP + i as i32 * MENU_ROW;
    Rect::new(40, y, W as i32 - 40, y + MENU_ROW - 16)
}
/// Violet Shield's On/Off, in the top right of its card.
pub const SHIELD_BUTTON: Rect = Rect::new(W as i32 - 260, 252, W as i32 - 70, 330);
pub const RELAY_BUTTON: Rect = Rect::new(40, 1010, W as i32 - 40, 1110);
pub const NEW_CODE: Rect = Rect::new(40, 1140, W as i32 - 40, 1240);
const CITY_TOP: i32 = 250;
const CITY_ROW: i32 = 118;
pub fn city_rect(i: usize) -> Rect {
    let (col, row) = (i as i32 % 2, i as i32 / 2);
    let x = 40 + col * 330;
    let y = CITY_TOP + row * CITY_ROW;
    Rect::new(x, y, x + 310, y + CITY_ROW - 16)
}
const APPS_TOP: i32 = 250;
const APP_ROW: i32 = 124;
pub const MAX_LISTED: usize = 8;
pub fn app_rect(i: usize) -> Rect {
    let y = APPS_TOP + i as i32 * APP_ROW;
    Rect::new(40, y, W as i32 - 40, y + APP_ROW - 16)
}
pub fn delete_rect(i: usize) -> Rect {
    let r = app_rect(i);
    Rect::new(r.x1 - 196, r.y0 + 20, r.x1 - 20, r.y1 - 20)
}
pub const DELETE_ALL: Rect = Rect::new(40, 1300, W as i32 - 40, 1400);
pub const PASS_SET: Rect = Rect::new(40, 1010, W as i32 - 40, 1110);
pub const PASS_OFF: Rect = Rect::new(40, 1140, W as i32 - 40, 1240);
pub const POWER_OFF: Rect = Rect::new(40, 540, W as i32 - 40, 650);
pub const BRIGHTNESS_BAR: Rect = Rect::new(40, 440, W as i32 - 40, 540);
pub const BRIGHTNESS_PRESETS: [u8; 4] = [25, 50, 75, 100];
pub fn brightness_preset_rect(i: usize) -> Rect {
    let gap = 16;
    let total_w = W as i32 - 80;
    let bw = (total_w - gap * 3) / 4;
    let x = 40 + i as i32 * (bw + gap);
    Rect::new(x, 580, x + bw, 676)
}
pub fn brightness_from_x(x: i32) -> u8 {
    let frac = ((x - BRIGHTNESS_BAR.x0).clamp(0, BRIGHTNESS_BAR.width()) as u32 * 95) / BRIGHTNESS_BAR.width().max(1) as u32;
    (5 + frac).clamp(5, 100) as u8
}
/// Confirming Power off (View::confirm).
pub const CONFIRM_POWER: usize = usize::MAX - 1;

pub fn hit(v: &View, x: i32, y: i32) -> Option<Hit> {
    if HOME_BOX.contains(x, y) {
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

fn header(c: &mut Canvas, f: &Fonts, v: &View, back: &str, title: &str) {
    let bg = if v.pressed == Some(Hit::Back) { PAPER_PRESSED } else { PAPER_RAISED };
    violet::button(c, &f.medium(24.0), HOME_BOX, back, bg, CREAM);
    f.regular(48.0).draw(c, title, 40, 180, CREAM);
}

fn chevron(c: &mut Canvas, x: f32, y: f32) {
    c.line(x - 6.0, y - 13.0, x + 5.0, y, 4.0, MUTED);
    c.line(x + 5.0, y, x - 6.0, y + 13.0, 4.0, MUTED);
}

/// A paragraph wrapped to `width`; returns the y after it.
fn paragraph(c: &mut Canvas, f: &violet::Face, text: &str, x: i32, mut y: i32, width: i32, ink: violet::Color) -> i32 {
    let mut line = String::new();
    for word in text.split_whitespace() {
        let next = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if f.width(&next) > width && !line.is_empty() {
            f.draw(c, &line, x, y, ink);
            y += (f.size() * 1.4) as i32;
            line = word.to_string();
        } else {
            line = next;
        }
    }
    if !line.is_empty() {
        f.draw(c, &line, x, y, ink);
        y += (f.size() * 1.4) as i32;
    }
    y
}

/// The Date & Time page's two status lines: the local time in the chosen
/// city, and where the clock came from.
pub fn time_lines(s: &Status) -> (String, &'static str) {
    if !s.clock_set {
        return ("Clock not set".into(), "Join Wi-Fi and the network sets it");
    }
    match violet::time::local(violet::time::zone(s.city), s.minute * 60) {
        Some(l) => (format!("{} · {} · {}", l.time(), l.date(), l.zone()), "Set from the network"),
        None => ("—".into(), ""),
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
                "waiting" | "joined" | "starting" => "Internet starting",
                _ => "",
            };
            let parts: Vec<&str> = [shield, relay].into_iter().filter(|p| !p.is_empty()).collect();
            (if parts.is_empty() { "Not linked".into() } else { parts.join(" · ") }, s.shield_linked || s.relay == "online")
        }
        Section::Time => (CITIES[s.city.min(CITIES.len() - 1)].into(), false),
        Section::Passcode => ((if s.passcode { "On" } else { "Off" }).into(), s.passcode),
        Section::AgentApps => {
            let n = s.installed.len();
            (if n == 0 { "None".into() } else { format!("{n} installed") }, false)
        }
        _ => (String::new(), false),
    }
}

pub fn draw(c: &mut Canvas, f: &Fonts, v: &View) {
    c.fill(c.bounds(), PAPER);
    let s = v.status;
    match v.section {
        Section::Menu => {
            header(c, f, v, "‹ Home", "Settings");
            let (title, value) = (f.medium(34.0), f.regular(27.0));
            for (i, (section, name)) in MENU.iter().enumerate() {
                let r = menu_rect(i);
                slab(c, r, 26.0, if v.pressed == Some(Hit::Row(i)) { PAPER_PRESSED } else { PAPER_RAISED });
                let base = r.y0 + r.height() / 2 + 12;
                title.draw(c, name, r.x0 + 32, base, CREAM);
                let (text, lit) = menu_value(s, *section);
                let w = value.width(&text).min(300);
                value.draw(c, &value.fit(&text, 300), r.x1 - 60 - w, base - 1, if lit { VIOLET } else { MUTED });
                chevron(c, (r.x1 - 34) as f32, (r.y0 + r.height() / 2) as f32);
            }
        }
        Section::Wifi | Section::Updates | Section::Bluetooth => {}
        Section::PhoneLink => {
            header(c, f, v, "‹ Settings", "Phone Link");
            // Violet Shield.
            let card = Rect::new(40, 230, W as i32 - 40, 420);
            slab(c, card, 30.0, PAPER_RAISED);
            f.medium(23.0).draw(c, "VIOLET SHIELD", 80, 284, MUTED);
            let (head, tint) = if !s.frozen.is_empty() {
                (format!("Froze {}", s.frozen.join(", ")), ALERT)
            } else if s.shield_known && !s.shield_on {
                ("Off".to_string(), CREAM)
            } else if s.shield_linked {
                ("Linked to your Mac".to_string(), VIOLET)
            } else {
                ("Waiting for your Mac".to_string(), CREAM)
            };
            let big = f.medium(34.0);
            big.draw(c, &big.fit(&head, SHIELD_BUTTON.x0 - 100), 80, 336, tint);
            let rules = format!("{} rule{} in force", s.shield_rules, if s.shield_rules == 1 { "" } else { "s" });
            let line = if !s.shield_known {
                "Not running on this phone"
            } else if !s.shield_on {
                "Turn on to have your Mac check apps"
            } else {
                &rules
            };
            f.regular(26.0).draw(c, line, 80, 382, MUTED);
            if s.shield_known {
                let on = s.shield_on;
                let bg = if v.pressed == Some(Hit::Shield) { PAPER_PRESSED } else if on { PAPER } else { VIOLET };
                violet::button(c, &f.medium(30.0), SHIELD_BUTTON, if on { "Turn off" } else { "Turn on" }, bg, if on { CREAM } else { PAPER });
            }
            // Phone Internet.
            let card = Rect::new(40, 450, W as i32 - 40, 960);
            slab(c, card, 30.0, PAPER_RAISED);
            f.medium(23.0).draw(c, "PHONE INTERNET", 80, 504, MUTED);
            let state = match s.relay.as_str() {
                "online" => "Online through your phone",
                "joined" => "Your phone joined",
                "waiting" => "Waiting for your phone",
                "starting" => "Starting…",
                "unavailable" => "Not available on this phone",
                "busy" => "Checking…",
                _ if v.relay_on && s.relay_failure != 0 => "Couldn't start",
                _ => "Off",
            };
            big.draw(c, state, 80, 556, if s.relay == "online" { GOOD } else { CREAM });
            let mut y = 620;
            if relay_usable(s) {
                f.medium(23.0).draw(c, "PAIRING CODE", 80, y, MUTED);
                let spaced = if v.code.len() == 12 { format!("{} {} {}", &v.code[..4], &v.code[4..8], &v.code[8..]) } else { "—".into() };
                f.medium(52.0).draw(c, &spaced, 80, y + 70, CREAM);
                y += 130;
            }
            paragraph(c, &f.regular(26.0), "Open Violet Relay on your iPhone, enter the code and tap Join. This phone then reaches the internet over your iPhone's cellular data.", 80, y, card.width() - 80, MUTED);
            if relay_usable(s) {
                let on = v.relay_on;
                let bg = if v.pressed == Some(Hit::Relay) { PAPER_PRESSED } else if on { PAPER_RAISED } else { VIOLET };
                violet::button(c, &f.medium(34.0), RELAY_BUTTON, if on { "Turn off" } else { "Turn on" }, bg, if on { CREAM } else { PAPER });
                if !on {
                    let bg = if v.pressed == Some(Hit::NewCode) { PAPER_PRESSED } else { PAPER_RAISED };
                    violet::button(c, &f.medium(30.0), NEW_CODE, "New code", bg, CREAM);
                }
            }
            if !v.note.is_empty() {
                f.regular(26.0).centered(c, v.note, 0, W as i32, 1290, ALERT);
            }
        }
        Section::Time => {
            header(c, f, v, "‹ Settings", "Date & Time");
            f.regular(26.0).draw(c, "Home shows the date where you are", 44, 228, MUTED);
            // The time there now, from the system clock and the city's
            // daylight-saving rule (violet::time); nothing is fetched.
            let (now, note) = time_lines(s);
            f.medium(30.0).draw(c, &now, 44, 1476, if s.clock_set { CREAM } else { MUTED });
            f.regular(24.0).draw(c, note, 44, 1516, MUTED);
            let face = f.medium(28.0);
            for (i, city) in CITIES.iter().enumerate() {
                let r = city_rect(i);
                let chosen = s.city == i;
                slab(c, r, 22.0, if v.pressed == Some(Hit::City(i)) { PAPER_PRESSED } else { PAPER_RAISED });
                face.draw(c, &face.fit(city, r.width() - 80), r.x0 + 26, r.y0 + r.height() / 2 + 10, if chosen { VIOLET } else { CREAM });
                if chosen {
                    let (cx, cy) = ((r.x1 - 36) as f32, (r.y0 + r.height() / 2) as f32);
                    c.line(cx - 12.0, cy, cx - 3.0, cy + 9.0, 5.0, VIOLET);
                    c.line(cx - 3.0, cy + 9.0, cx + 13.0, cy - 10.0, 5.0, VIOLET);
                }
            }
        }
        Section::AgentApps => {
            header(c, f, v, "‹ Settings", "Agent Apps");
            f.regular(26.0).draw(c, "Apps Violet Agent built for you", 44, 228, MUTED);
            if s.installed.is_empty() {
                paragraph(c, &f.regular(30.0), "No apps yet. Ask Violet Agent for one and it appears on Home.", 44, 340, W as i32 - 88, MUTED);
            }
            let (title, small) = (f.medium(32.0), f.regular(24.0));
            for (i, a) in s.installed.iter().take(MAX_LISTED).enumerate() {
                let r = app_rect(i);
                slab(c, r, 26.0, PAPER_RAISED);
                let d = delete_rect(i);
                title.draw(c, &title.fit(&a.title, d.x0 - r.x0 - 60), r.x0 + 30, r.y0 + 50, CREAM);
                small.draw(c, &format!("{} KB", (a.bytes + 1023) / 1024), r.x0 + 30, r.y0 + 88, MUTED);
                let confirm = v.confirm == Some(i);
                let bg = if v.pressed == Some(Hit::Delete(i)) { PAPER_PRESSED } else if confirm { ALERT } else { PAPER };
                violet::button(c, &f.medium(26.0), d, if confirm { "Confirm" } else { "Delete" }, bg, if confirm { PAPER } else { ALERT });
            }
            if s.installed.len() > MAX_LISTED {
                small.draw(c, &format!("and {} more", s.installed.len() - MAX_LISTED), 44, app_rect(MAX_LISTED).y0 + 30, MUTED);
            }
            if !s.installed.is_empty() {
                let confirm = v.confirm == Some(usize::MAX);
                let bg = if v.pressed == Some(Hit::DeleteAll) { PAPER_PRESSED } else if confirm { ALERT } else { PAPER_RAISED };
                let label = if confirm { "Tap again to delete all".to_string() } else { format!("Delete all {}", s.installed.len()) };
                violet::button(c, &f.medium(32.0), DELETE_ALL, &label, bg, if confirm { PAPER } else { ALERT });
            }
            if !v.note.is_empty() {
                f.regular(26.0).centered(c, v.note, 0, W as i32, 1460, ALERT);
            }
        }
        Section::Passcode => {
            header(c, f, v, "‹ Settings", "Passcode");
            let card = Rect::new(40, 230, W as i32 - 40, 400);
            slab(c, card, 30.0, PAPER_RAISED);
            f.medium(36.0).draw(c, if s.passcode { "On" } else { "Off" }, 80, 300, if s.passcode { VIOLET } else { CREAM });
            let line = if s.passcode { "Asked for at start and when the screen wakes" } else { "Anyone holding the phone can use it" };
            f.regular(27.0).draw(c, line, 80, 346, MUTED);
            paragraph(c, &f.regular(28.0), "You type the passcode on the phone's own keypad, drawn by the system with the band at the top saying VIOLET SYSTEM: no app, Settings included, sees the digits. Five wrong tries in a row and the phone makes you wait, longer each time. There is no fingerprint or face unlock.", 44, 470, W as i32 - 88, MUTED);
            let bg = if v.pressed == Some(Hit::PassSet) { PAPER_PRESSED } else { VIOLET };
            violet::button(c, &f.medium(34.0), PASS_SET, if s.passcode { "Change passcode" } else { "Set passcode" }, bg, PAPER);
            if s.passcode {
                let bg = if v.pressed == Some(Hit::PassOff) { PAPER_PRESSED } else { PAPER_RAISED };
                violet::button(c, &f.medium(30.0), PASS_OFF, "Turn off", bg, ALERT);
            }
            if !v.note.is_empty() {
                f.regular(26.0).centered(c, v.note, 0, W as i32, 1290, ALERT);
            }
        }
        Section::Power => {
            header(c, f, v, "‹ Settings", "Power");
            let card = Rect::new(40, 230, W as i32 - 40, 500);
            slab(c, card, 30.0, PAPER_RAISED);
            f.medium(36.0).draw(c, if s.battery >= 0 { format!("Battery {}%", s.battery) } else { "Power button".into() }.as_str(), 80, 300, CREAM);
            paragraph(c, &f.regular(28.0), "Press the power button to turn the screen off, and again to turn it on. Hold it on any screen to power off.", 80, 360, card.width() - 80, MUTED);
            let confirm = v.confirm == Some(CONFIRM_POWER);
            let bg = if v.pressed == Some(Hit::PowerOff) { PAPER_PRESSED } else if confirm { ALERT } else { PAPER_RAISED };
            violet::button(c, &f.medium(34.0), POWER_OFF, if confirm { "Tap again to power off" } else { "Power off" }, bg, if confirm { PAPER } else { ALERT });
            if !v.note.is_empty() {
                f.regular(26.0).centered(c, v.note, 0, W as i32, 720, ALERT);
            }
        }
        Section::Display => {
            header(c, f, v, "‹ Settings", "Display");
            let card = Rect::new(40, 230, W as i32 - 40, 400);
            slab(c, card, 30.0, PAPER_RAISED);
            f.medium(36.0).draw(c, &format!("Brightness · {}%", s.brightness), 80, 300, CREAM);
            f.regular(26.0).draw(c, "Tap or slide the bar below to adjust backlight", 80, 352, MUTED);

            // Interactive brightness bar
            slab(c, BRIGHTNESS_BAR, 28.0, PAPER_RAISED);
            let fill_w = ((BRIGHTNESS_BAR.width() as u32 * s.brightness.min(100) as u32) / 100).max(48) as i32;
            let fill = Rect::new(BRIGHTNESS_BAR.x0, BRIGHTNESS_BAR.y0, (BRIGHTNESS_BAR.x0 + fill_w).min(BRIGHTNESS_BAR.x1), BRIGHTNESS_BAR.y1);
            slab(c, fill, 28.0, VIOLET);
            f.medium(30.0).centered(c, &format!("{}%", s.brightness), BRIGHTNESS_BAR.x0, BRIGHTNESS_BAR.x1, BRIGHTNESS_BAR.y0 + 62, PAPER);

            // Quick presets (25%, 50%, 75%, 100%)
            for (i, &pct) in BRIGHTNESS_PRESETS.iter().enumerate() {
                let r = brightness_preset_rect(i);
                let active = s.brightness == pct;
                let bg = if v.pressed == Some(Hit::BrightnessPreset(pct)) {
                    PAPER_PRESSED
                } else if active {
                    VIOLET
                } else {
                    PAPER_RAISED
                };
                violet::button(c, &f.medium(28.0), r, &format!("{pct}%"), bg, if active { PAPER } else { CREAM });
            }
        }
        Section::About => {
            header(c, f, v, "‹ Settings", "About");
            let card = Rect::new(40, 230, W as i32 - 40, 700);
            slab(c, card, 30.0, PAPER_RAISED);
            let (label, value) = (f.regular(27.0), f.medium(30.0));
            let rows = [
                ("System", "VioletOS".to_string()),
                ("Kernel", "seL4 microkernel".to_string()),
                ("Battery", if s.battery >= 0 { format!("{}%", s.battery) } else { "—".into() }),
                ("Volume", if s.volume >= 0 { s.volume.to_string() } else { "—".into() }),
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
            for (k, (name, v)) in rows.iter().chain(usb.iter()).enumerate() {
                let y = 300 + k as i32 * 66;
                label.draw(c, name, 80, y, MUTED);
                value.draw(c, &value.fit(v, card.x1 - 40 - 300), 300, y, CREAM);
            }
        }
    }
}
