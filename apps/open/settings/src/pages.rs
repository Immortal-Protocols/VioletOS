//! What Settings knows about the phone, read from the system, and the words it says about
//! it. The pages themselves are drawn by faceplate.rs (Faceplate's pages, os/apps/settings.js
//! and os/apps/handset.js); Wi-Fi, Bluetooth and Updates keep their own modules.
use violet::CITIES;

/// The pages Settings draws outside the Faceplate menu: they hold devices of their own.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Section {
    Menu,
    Wifi,
    Bluetooth,
    Updates,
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
    /// Phone internet is chosen on (kept in /data/relay), and the code Violet Relay is given.
    pub relay_on: bool,
    pub code: String,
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
    /// An update is staged: the next start runs it (Settings › Updates).
    pub update_ready: bool,
}

/// The days and months as Faceplate's Date and time page writes them (en-GB, lowercase by
/// the caption: "thu 3 december").
const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
const MONTHS: [&str; 12] = ["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];

/// The clock on the page Date and time: the time (None until the network has set it) and
/// the line under it, "{day} · {city}".
pub fn clock(s: &Status) -> Option<(String, String)> {
    if !s.clock_set {
        return None;
    }
    let city = CITIES[s.city.min(CITIES.len() - 1)];
    let l = violet::time::local(violet::time::zone(s.city), s.minute * 60)?;
    Some((l.time(), format!("{} {} {} · {}", DAYS[l.weekday], l.day, MONTHS[l.month as usize - 1], city.to_lowercase())))
}

/// The charger's state in the words of Faceplate's Power page ("battery · charging").
pub fn charge_label(charge: &str) -> Option<&'static str> {
    match charge {
        "charging" => Some("charging"),
        "full" => Some("charged"),
        "too-hot" => Some("paused · too warm"),
        "too-cold" => Some("paused · too cold"),
        "no-temperature" => Some("paused · no sensor"),
        "fault" => Some("charger fault"),
        "not-charging" => Some("not charging"),
        _ => None,
    }
}

/// "82% · charging", as About and the Battery row say it.
pub fn battery_line(s: &Status) -> String {
    match (s.battery >= 0, charge_label(&s.charge)) {
        (true, Some(lbl)) => format!("{}% · {lbl}", s.battery),
        (true, None) => format!("{}%", s.battery),
        (false, Some(lbl)) => lbl.into(),
        (false, None) => String::new(),
    }
}

/// Phone internet can be used on this phone at all.
pub fn relay_usable(s: &Status) -> bool {
    s.relay != "unavailable"
}

/// The value of the row Phone Link on the first page (handset.js `linkValue`).
pub fn link_value(s: &Status) -> String {
    // (handset.js: "froze" says "Shield waiting", as waiting does)
    let shield = if !s.shield_known || !s.shield_on {
        ""
    } else if s.shield_linked && s.frozen.is_empty() {
        "Shield linked"
    } else {
        "Shield waiting"
    };
    let net = match s.relay.as_str() {
        "online" | "joined" | "waiting" => "Internet on",
        "starting" => "Starting",
        _ => "",
    };
    let parts: Vec<&str> = [shield, net].into_iter().filter(|p| !p.is_empty()).collect();
    if parts.is_empty() { "Not linked".into() } else { parts.join(" · ") }
}
