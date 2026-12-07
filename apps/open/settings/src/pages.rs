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

/// What an application may use of the phone, as Settings › Applications › an application
/// lists it (handset.js `MAY`, round 26): the runtime's word for the capability
/// (system/sentinel/common.rs `CAPS`, each one the user is asked for: `CONSENT`), the row's
/// label, its icon and the word of what that is.
pub const MAY: [(&str, &str, &str, &str); 6] = [
    ("net", "The network", "wifi", "Reach other machines"),
    ("location", "Where you are", "locate", "Read the phone\u{2019}s position"),
    ("mic", "The microphone", "mic", "Hear"),
    ("camera", "The camera", "camera", "See"),
    ("bluetooth", "Bluetooth", "bluetooth", "Reach devices near you"),
    ("install-apps", "Install applications", "download", "Put other applications on the phone"),
];

/// The application whose page is open, and what it may use: one answer for each of `MAY`,
/// None while the system has not told (see `read_uses`).
#[derive(Clone, PartialEq, Debug)]
pub struct Uses {
    pub name: String,
    pub may: Option<[bool; MAY.len()]>,
}

/// The runtime's answers about one application's capabilities, "net=allow location=deny …"
/// (the verb is asked for in the port's needs: the runtime keeps these answers sealed and has
/// no verb that tells another application's). allow is on; deny and an unanswered ask are
/// off, as the design's switch has two places. None when the answer is not that.
pub fn parse_uses(text: &str) -> Option<[bool; MAY.len()]> {
    let f = violet::fields(text);
    if f.is_empty() || text.trim_start().starts_with("error") {
        return None;
    }
    let mut out = [false; MAY.len()];
    for (i, (cap, ..)) in MAY.iter().enumerate() {
        out[i] = f.get(*cap).is_some_and(|v| v == "allow");
    }
    Some(out)
}

/// The command that reads an application's answers, and the one that changes one of them.
pub fn uses_command(name: &str) -> String {
    format!("consents {name}")
}
pub fn may_command(name: &str, cap: &str, allow: bool) -> String {
    format!("consent-set {name} {cap} {}", if allow { "allow" } else { "deny" })
}

/// What the shield does (handset.js `shieldmode`, round 26): its words in the segmented
/// control, the runtime's words (runtime/open/shield.rs `Mode::parse`), and the line under it.
pub const SHIELD_MODES: [(&str, &str, &str); 3] = [
    ("Monitor", "monitor", "Monitor: your Mac is told what applications do. Nothing is stopped."),
    ("Enforce", "enforce", "Enforce: an application that breaks a rule is frozen until you release it."),
    ("Strict", "strict", "Strict: an application your Mac has not checked does not start."),
];

/// The mode in "shield-mode"'s answer ("mode=enforce quarantined=- …"): its place in
/// `SHIELD_MODES`.
pub fn parse_shield_mode(text: &str) -> Option<usize> {
    let f = violet::fields(text);
    let mode = f.get("mode")?;
    SHIELD_MODES.iter().position(|(_, word, _)| word == mode)
}

#[derive(Clone, Default, PartialEq)]
pub struct Status {
    /// What the shield does, a place in `SHIELD_MODES`; None while the runtime has not said.
    pub shield_mode: Option<usize>,
    /// The application whose page is open (Settings › Applications › one), and what it may use.
    pub uses: Option<Uses>,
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
    /// The agent is paired with a Mac (it says so in "agent.ui": "1|…").
    pub agent_paired: bool,
    pub screen_access: bool,
    pub screen_pair_ready: bool,
    pub screen_save_failed: bool,
    /// The relay the agent reaches its Mac through, as a host name (Settings › Agent › Relay).
    pub relay_at: String,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_an_application_may_use_is_read_from_the_answer() {
        assert_eq!(parse_uses("net=allow location=deny mic=ask install-apps=allow\n"), Some([true, false, false, false, false, true]));
        assert_eq!(parse_uses("error unknown command\n"), None);
        assert_eq!(parse_uses(""), None);
        assert_eq!(may_command("weather", "mic", true), "consent-set weather mic allow");
    }

    #[test]
    fn what_the_shield_does_is_read_from_its_answer() {
        assert_eq!(parse_shield_mode("mode=strict quarantined=- denied=0 reported=0 scored=0 warned=0 model=00000000\n"), Some(2));
        assert_eq!(parse_shield_mode("mode=enforce quarantined=maps"), Some(1));
        assert_eq!(parse_shield_mode("ok"), None);
    }
}
