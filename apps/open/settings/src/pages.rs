//! What Settings knows about the phone, read from the system, and the words it says about
//! it. The pages themselves are drawn by faceplate.rs (Faceplate's pages, os/apps/settings.js
//! and os/apps/handset.js); Wi-Fi, Bluetooth and Updates keep their own modules.
use std::collections::HashSet;
use violet::CITIES;
/// (the toolkit reads them, for My Violet as well)
pub use violet::phone::{drain as parse_drain, plain, size, Room};

/// The pages Settings draws outside the Faceplate menu: they hold devices of their own.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Section {
    Menu,
    Wifi,
    Bluetooth,
    Updates,
    Fingerprint,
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
pub const MAY: [(&str, &str, &str, &str); 7] = [
    ("net", "The network", "wifi", "Reach other machines"),
    ("location", "Where you are", "locate", "Read the phone\u{2019}s position"),
    ("mic", "The microphone", "mic", "Hear"),
    ("camera", "The camera", "camera", "See"),
    ("bluetooth", "Bluetooth", "bluetooth", "Reach devices near you"),
    ("install-apps", "Install applications", "download", "Put other applications on the phone"),
    ("llm", "Violet", "message", "Ask Violet"),
];

/// The application whose page is open, and what it may use: one answer for each of `MAY`,
/// None while the system has not told (see `read_uses`).
#[derive(Clone, PartialEq, Debug)]
pub struct Uses {
    pub name: String,
    pub may: Option<[bool; MAY.len()]>,
    /// The same, for everything the system asks for: only what this application was or will be asked about.
    pub all: Vec<(&'static str, Answer)>,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Answer {
    Allow,
    Deny,
    /// Not answered yet: the system asks when it needs it.
    Ask,
}
/// "net=allow location=deny mic=ask", in the order the page has.
pub fn parse_answers(text: &str) -> Vec<(&'static str, Answer)> {
    let f = violet::fields(text);
    PRIVACY
        .iter()
        .filter_map(|(cap, _)| {
            Some((*cap, match f.get(*cap)?.as_str() {
                "allow" => Answer::Allow,
                "deny" => Answer::Deny,
                "ask" => Answer::Ask,
                _ => return None,
            }))
        })
        .collect()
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
/// Off takes the answer back; on lets the application ask again the next time it needs it
/// (only the system's prompt allows: runtime/open/manifest.rs `consent_set`).
pub fn may_command(name: &str, cap: &str, allow: bool) -> String {
    format!("consent-set {name} {cap} {}", if allow { "ask" } else { "deny" })
}

/// The things the system asks the person for (system/compositor/trusted.rs `cap_words`),
/// as Settings › Privacy names its groups (faceplate settings.js `privacy`, 9 Dec): the
/// runtime's word for each, the group's name.
pub const PRIVACY: [(&str, &str); 9] = [
    ("location", "Location"),
    ("mic", "Microphone"),
    ("camera", "Camera"),
    ("net", "Internet"),
    ("bluetooth", "Bluetooth"),
    ("install-apps", "Install apps"),
    ("jit", "Run generated code"),
    ("llm", "Violet"),
    ("usb-serial", "USB devices"),
];

/// One application's answer for one of `PRIVACY`: allowed, or taken back (refused).
#[derive(Clone, PartialEq, Debug)]
pub struct Consent {
    pub name: String,
    pub title: String,
    pub cap: &'static str,
    pub allow: bool,
}

/// The name an application goes by, on Home and here (its folder's name is not always its name).
pub fn app_title(name: &str, installed: &[Installed]) -> String {
    let image = installed.iter().find(|a| a.name == name).map_or("", |a| a.title.as_str());
    called(name, image)
}
/// The same where what its image says is known. (A game has the name the Arcade prints.)
pub fn called(name: &str, image: &str) -> String {
    match crate::faceplate::games::name(name) {
        // (never a tile: only a permission names it)
        _ if name == "topedge" => "Top edge".into(),
        Some(game) => game.into(),
        None => violet::phone::app_name(name, image),
    }
}

/// The runtime's answer to "consents" (manifest.rs `consents`): a line for each application,
/// "NAME CAP=allow|deny|ask …", or "none". Only what was answered is kept (an ask still
/// waiting is no answer), in the order the system lists them (the applications installed first).
/// None when the system has no such verb.
pub fn parse_consents(text: &str, installed: &[Installed]) -> Option<Vec<Consent>> {
    let text = text.trim();
    if text.is_empty() || text.starts_with("error") || text == "ok" {
        return None;
    }
    let mut out = Vec::new();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        let Some(name) = words.next().filter(|n| *n != "none") else { continue };
        for w in words {
            let Some((cap, answer)) = w.split_once('=') else { continue };
            let Some(&(cap, _)) = PRIVACY.iter().find(|(c, _)| *c == cap) else { continue };
            if answer == "allow" || answer == "deny" {
                out.push(Consent { name: name.into(), title: app_title(name, installed), cap, allow: answer == "allow" });
            }
        }
    }
    Some(out)
}

/// What one application may do with the phone: allowed, taken back, or not asked for yet.
#[derive(Clone, PartialEq, Debug)]
pub struct Power {
    pub app: String,
    pub title: String,
    pub cap: &'static str,
    pub answer: Answer,
}
/// Everything there is to say of who may do what, from the same answer ("consents"): in the order of the applications, and of `PRIVACY` within one. None when the system has no such verb.
pub fn parse_powers(text: &str, installed: &[Installed]) -> Option<Vec<Power>> {
    let text = text.trim();
    if text.is_empty() || text.starts_with("error") || text == "ok" {
        return None;
    }
    let line = |l: &str| {
        let (app, rest) = l.split_once(' ')?;
        // (the list has the names Home shows, also one that somebody gave)
        let title = installed.iter().find(|a| a.name == app).map_or_else(|| app_title(app, &[]), |a| a.title.clone());
        Some(parse_answers(rest).into_iter().map(|(cap, answer)| Power { app: app.into(), title: title.clone(), cap, answer }).collect::<Vec<_>>())
    };
    Some(text.lines().filter_map(line).flatten().collect())
}
/// What of it an application may do, as one says it of somebody, and what that is called.
pub fn power_words(cap: &str) -> (&'static str, &'static str, &'static str) {
    match cap {
        "location" => ("Location", "Know where you are", "place"),
        "mic" => ("Microphone", "Hear you", "mic"),
        "camera" => ("Camera", "See through the camera", "camera"),
        "net" => ("Internet", "Go online", "globe"),
        "bluetooth" => ("Bluetooth", "Reach devices near you", "bluetooth"),
        "install-apps" => ("Installing", "Put apps on the phone", "four"),
        "jit" => ("Own code", "Run code it writes itself", "key"),
        "llm" => ("Violet", "Ask Violet", ""),
        _ => ("Cable", "Reach what is on the cable", "cable"),
    }
}

/// Which applications stand on Home: what Home says of its tiles (/tmp/.home-tiles), and what was switched since (/tmp/.home-wants). None: Home has not been there yet.
pub fn parse_home(tiles: &str, wants: &str) -> Option<HashSet<String>> {
    let mut on: HashSet<String> = tiles.lines().filter_map(|l| l.split(' ').next()?.strip_prefix("/apps/")).map(String::from).collect();
    if on.is_empty() {
        return None;
    }
    for (way, id) in wants.lines().filter_map(|l| l.split_once(' ')) {
        if way == "+" { on.insert(id.into()) } else { on.remove(id) };
    }
    Some(on)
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

/// No free text from an app, log, or system status goes into this page.
pub fn problem(kind: Option<&str>) -> (&str, &'static str) {
    match kind {
        Some("V1-M01") => ("V1-M01", "An app ran out of memory. Close unused apps, then reopen it."),
        Some("V1-R01") => ("V1-R01", "The app runtime recovered. Reopen the interrupted app from Home."),
        Some("V1-P01") => ("V1-P01", "A Python app stopped. Try again once. Its author can use the line number in Technical details."),
        Some("V1-B01") => ("V1-B01", "A trial system missed its startup deadline. Check which version is running before trying an update again."),
        Some("V1-S01") => ("V1-S01", "A system service stopped. Retry the action once. If it still fails, save your work before restarting."),
        Some("V1-S02") => ("V1-S02", "A system service stopped responding. Note what was on screen. Save your work before restarting."),
        Some("V1-S03") => ("V1-S03", "A system service reported a panic. Check for a software update and note the last action."),
        Some(code @ ("V1-A04" | "V1-A06" | "V1-A11" | "V1-A00")) =>
            (code, "An app stopped unexpectedly. Try reopening it once. If it stops again, note the last step."),
        _ => ("None recorded", "You can still report a problem. Describe what happened and what you expected."),
    }
}

/// Rows short enough to copy from the phone. No arbitrary values or log lines.
pub fn problem_details(answer: &str) -> Vec<(&'static str, String)> {
    let f = violet::fields(answer);
    let field = |k: &str| f.get(k).map(String::as_str).unwrap_or("");
    if field("previous") == "1" {
        return vec![("Earlier session", "Code only".into())];
    }
    let mut rows = Vec::new();
    if let arch @ ("aarch32" | "aarch64") = field("arch") {
        rows.push(("Architecture", arch.to_owned()));
    }
    let hex = |value: &str, size: usize| value.len() == size && value.bytes().all(|b| b.is_ascii_hexdigit());
    if let Ok(id @ 1..=31) = field("service").parse::<u32>() {
        rows.push(("Service", id.to_string()));
    }
    let sha = field("sha");
    if let Ok(value) = field("value").parse::<u64>() {
        let location = match field("kind") {
            "app" => Some(("Linked PC", format!("{value:#x}"))),
            "python" if (1..=1_000_000).contains(&value) => Some(("Script line", value.to_string())),
            "vpk" => Some(("Service PC", format!("{value:#x}"))),
            _ => None,
        };
        if let Some(pair) = location.filter(|_| hex(sha, 64)) {
            rows.push(pair);
            for (i, label) in ["SHA 1", "SHA 2", "SHA 3", "SHA 4"].into_iter().enumerate() {
                rows.push((label, sha[16*i..16*i+16].to_owned()));
            }
        }
    }
    let commit = field("commit");
    if hex(commit, 40) {
        for (i, label) in ["OS 1", "OS 2", "OS 3", "OS 4"].into_iter().enumerate() {
            rows.push((label, commit[10*i..10*i+10].to_owned()));
        }
    }
    rows
}

pub const INPUTS: [&str; 3] = ["Auto", "Phone mic", "Headset mic"];
pub const OUTPUTS: [&str; 3] = ["Auto", "Speaker", "Headphones"];

/// The selected segment is the saved preference. Its caption explains
/// what the phone can use with the accessories connected right now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Audio {
    pub input: usize,
    pub output: usize,
    pub input_note: &'static str,
    pub output_note: &'static str,
}

impl Audio {
    pub fn parse(line: &str) -> Option<Self> {
        let fields = violet::fields(line);
        let on = |k: &str| fields.get(k).is_some_and(|v| v == "1");
        let id = |key: &str| fields.get(key)?.parse::<usize>().ok().filter(|&i| i < 3);
        let (input, output) = (id("input")?, id("output")?);
        let input_note = if !on("mic") {
            "No microphone available."
        } else if on("mic_wired") {
            "Using the headset mic."
        } else if input == 2 {
            "Using the phone mic until a headset mic is available."
        } else {
            match (input, on("headset_mic")) {
                (0, true) => "Auto uses the phone mic. Headset mic available.",
                (0, false) => "Auto uses the phone mic. No headset mic detected.",
                (_, true) => "Using the phone mic. Headset mic available.",
                (_, false) => "Using the phone mic. No headset mic detected.",
            }
        };
        let output_note = if on("bluetooth") {
            "Bluetooth is active. This choice applies when you switch back to the phone."
        } else if on("headphones") {
            "Using wired headphones."
        } else if !on("speaker") {
            "No speaker available."
        } else if output == 2 {
            "Using the speaker until you plug in headphones."
        } else if on("plugged") {
            "Using the speaker even with headphones plugged in."
        } else if output == 1 {
            "Using the speaker."
        } else {
            "Auto switches to headphones when you plug them in."
        };
        Some(Self { input, output, input_note, output_note })
    }
}

#[derive(Clone, Default, PartialEq)]
pub struct Status {
    /// What the shield does, a place in `SHIELD_MODES`; None while the runtime has not said.
    pub shield_mode: Option<usize>,
    /// The application whose page is open (Settings › Applications › one), and what it may use.
    pub uses: Option<Uses>,
    pub wifi: String,
    pub vpn: String,
    pub usb_phase: Option<u32>,
    pub incident: Option<String>,
    pub repeats: u16,
    pub details: Vec<(&'static str, String)>,
    pub bt_on: bool,
    /// This phone's system has no driver for its Bluetooth yet ("here=0").
    pub bt_missing: bool,
    pub bt_open: bool,
    pub bt_bonds: usize,
    pub shield_known: bool,
    /// Violet Shield's link to the Mac is on ("shield" on=1): off until the user turns it on.
    pub shield_on: bool,
    pub shield_linked: bool,
    /// The owner chose to send the Mac raw Shield records ("shield" scrub=0); scrubbed by default.
    pub shield_raw: bool,
    pub shield_rules: u32,
    pub frozen: Vec<String>,
    pub battery: i32,
    pub readings: super::battery::Readings,
    pub history: super::battery::History,
    /// Charger state from `power` ("charging", "full", "too-hot", ...; empty or "none" without one).
    pub charge: String,
    pub volume: i32,
    pub audio: Option<Audio>,
    pub brightness: u8,
    pub city: usize,
    pub clock_set: bool,
    pub minute: i64,
    pub installed: Vec<Installed>,
    pub passcode: bool,
    pub fp_ready: bool,
    pub fp_enrolled: u32,
    pub fp_unlock: bool,
    /// An update is staged: the next start runs it (Settings › Updates).
    pub update_ready: bool,
    pub mac_name: String,
    pub phone_available: bool,
    pub phone_signed_in: bool,
    pub phone_selected: bool,
    /// Saved Mac pairing, independent of which voice service is ready.
    pub agent_paired: bool,
    pub game_trust: String,
    pub screen_access: bool,
    /// This phone has a cable to keep (the emulator has none), and USB access is on.
    pub usb_here: bool,
    pub usb_on: bool,
    /// Turned off, and the phone could not keep that: said on its page until it is kept.
    pub usb_unsaved: bool,
    pub screen_pair_ready: bool,
    pub screen_save_failed: bool,
    /// The relay the agent reaches its Mac through, as a host name (Settings › Agent › Relay).
    pub relay_at: String,
    pub cell_available: bool,
    pub cell_enabled: bool,
    pub meter_allowed: Option<bool>,
    pub cell_probe: bool,
    pub cell_default: bool,
    pub cell_state: String,
    pub cell_sim: String,
    pub cell_reg: String,
    pub cell_bars: u8,
    pub cell_rsrp: i16,
    pub cell_carrier: String,
    pub cell_plmn: String,
    pub cell_apn: String,
    pub cell_ip_mode: String,
    pub cell_clat: bool,
    pub cell_ipv4: String,
    pub cell_iccid: String,
    /// Wi-Fi is joined to a network.
    pub wifi_up: bool,
    /// The connection test (Settings › Mobile data › Test the connection) as it stands.
    pub net: super::nettest::Outcome,
    /// Every application's answers to the system's questions (Settings › Privacy), read while
    /// that page is open; None while the system has not said.
    pub consents: Option<Vec<Consent>>,
    pub auto_internet: Option<bool>,
    /// Runtime memory report (Settings › Memory), read only while that page is open.
    pub memory: Option<super::memory::Report>,
    /// Who was turned on again here and will be asked the next time: the application, and for what.
    pub asks: Vec<(String, &'static str)>,
    /// The model that answers, by the name the agent shows, and the list it can be chosen from.
    pub model: String,
    pub models: Vec<Models>,
    /// Wi-Fi was turned off here or at the top edge: it stays away from the networks it knows.
    pub wifi_off: bool,
    /// How much room there is; None: this system does not say.
    pub room: Option<Room>,
    /// The battery's temperature (°C), where a sensor is.
    pub warm: Option<i32>,
    /// What the cable brings: "none", "usb" (a computer), "adapter"; and what goes into the battery (mA).
    pub source: String,
    pub charge_ma: i32,
    /// How fast the charge goes (`violet::phone::drain`).
    pub drain: Option<(u32, u32)>,
    /// The clock runs to 24.
    pub all_day: bool,
    pub night: Night,
    /// The languages the keyboard has switched on, by what the phone calls them; the keyboards that are here, and what lies on top of any of them (violet::keyboard).
    pub tongues: Vec<&'static str>,
    pub boards: Vec<violet::keyboard::boards::Board>,
    /// The version that runs, and the newest one the phone was told of.
    pub version: Option<u32>,
    pub newest: Option<u32>,
    /// What Home or Settings is doing about an update now ("dl|31|40": runtime setting ui.update).
    pub update: String,
    /// The applications that came with the phone.
    pub built_in: Vec<Installed>,
    /// Who may do what (Settings › Apps); None while the system has not said.
    pub powers: Option<Vec<Power>>,
    /// The applications that stand on Home; None while Home has not said.
    pub on_home: Option<HashSet<String>>,
    /// What there is to say of the PIN the SIM card was given last.
    pub sim_says: String,
    /// The phone has not been online for a while, by none of its ways.
    pub offline: bool,
    /// What only helps somebody who repairs the phone, group by group; read while that page is open.
    pub dev: Vec<(&'static str, Vec<(String, String)>)>,
}

/// A group of the list a model is chosen from, as the agent has it.
#[derive(Clone, PartialEq, Debug)]
pub struct Models {
    pub label: String,
    pub rows: Vec<Model>,
}
#[derive(Clone, PartialEq, Debug)]
pub struct Model {
    pub id: String,
    pub name: String,
    /// Why it cannot be had, or what is to be known of it.
    pub line: String,
    pub on: bool,
    pub can: bool,
    /// Somebody else has the chat from then on: what is asked first, and what that means.
    pub title: String,
    pub ask: String,
}

/// The agent's list (/tmp/.agent-models.json).
pub fn parse_models(text: &str) -> Vec<Models> {
    use violet::agent::Json;
    let Some(all) = Json::parse(text) else { return Vec::new() };
    let word = |j: &Json, k: &str| j.get(k).and_then(Json::as_str).unwrap_or("").trim().to_string();
    let yes = |j: &Json, k: &str| j.get(k).and_then(Json::as_bool).unwrap_or(false);
    let list = |j: &Json, k: &str| j.get(k).and_then(Json::as_array).map(<[Json]>::to_vec).unwrap_or_default();
    list(&all, "groups")
        .iter()
        .map(|g| Models {
            label: word(g, "label"),
            rows: list(g, "rows")
                .iter()
                .map(|r| Model { id: word(r, "id"), name: word(r, "name"), line: word(r, "line"), on: yes(r, "on"), can: yes(r, "can"), title: word(r, "title"), ask: word(r, "ask") })
                .filter(|m| !m.name.is_empty() && !m.id.is_empty() && m.id.len() <= 40 && !m.id.contains(char::is_whitespace))
                .collect(),
        })
        .filter(|g| !g.rows.is_empty())
        .collect()
}

/// This one is chosen now, whatever the list says still: a model, or how long it thinks. (She writes her list anew a moment after she was told.)
pub fn choose(models: &mut [Models], id: &str) {
    let of = |g: &Models| g.rows.iter().any(|m| m.id == id);
    let level = models.iter().any(|g| g.label == "Thinking" && of(g));
    if level || models.iter().any(of) {
        models.iter_mut().filter(|g| (g.label == "Thinking") == level).flat_map(|g| &mut g.rows).for_each(|m| m.on = m.id == id);
    }
}

/// The time and the day of a city as the phone's own band writes them (twelve hours, or twenty-four); None until a network has set
/// the clock.
pub fn time_in(s: &Status, city: usize) -> Option<(String, String)> {
    if s.clock_set { time_at(s.minute, city, s.all_day) } else { None }
}
fn time_at(minute: i64, city: usize, all_day: bool) -> Option<(String, String)> {
    const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let l = violet::time::local(violet::time::zone(city), minute * 60)?;
    let hour = if all_day { l.hour } else { (l.hour + 11) % 12 + 1 };
    Some((format!("{hour}:{:02}", l.minute), format!("{} {} {}", DAYS[l.weekday], l.day, MONTHS[l.month as usize - 1])))
}

// ---------------------------------------------------------------- the night light

/// When it turns itself on and off.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum When {
    #[default]
    Never,
    Sun,
    Hours,
}

/// The night light, as it is set (`fp.nightLight`, `fp.nightWhen`, and `fp.nightHours`, which keeps the hours somebody set while it goes
/// by the sun) and as the phone has it (runtime/open/night.rs, what `night` answers). Every time is a minute of the day.
#[derive(Clone, Debug, PartialEq)]
pub struct Night {
    pub on: bool,
    /// How warm, 0 to 100.
    pub warm: u8,
    pub paused: bool,
    pub adaptive: bool,
    pub when: When,
    pub hours: (u16, u16),
    /// Sunset and sunrise today, where the clock is; None: nobody has told the phone the time yet, or the sun does not set.
    pub sun: Option<(u16, u16)>,
    pub now: Option<u16>,
    pub all_day: bool,
}
impl Default for Night {
    fn default() -> Self {
        Night { on: false, warm: 50, paused: false, adaptive: false, when: When::Never, hours: (22 * 60, 7 * 60), sun: None, now: None, all_day: true }
    }
}
/// "22:00-07:00", as the runtime reads it.
fn hours_of(text: &str) -> Option<(u16, u16)> {
    let minute = |t: &str| {
        let (h, m) = t.split_once(':')?;
        let (h, m) = (h.parse::<u16>().ok()?, m.parse::<u16>().ok()?);
        (h < 24 && m < 60).then_some(h * 60 + m)
    };
    let (from, to) = text.trim().split_once('-')?;
    Some((minute(from)?, minute(to)?)).filter(|(a, b)| a != b)
}
impl Night {
    pub fn of(line: &str, light: &str, when: &str, hours: &str, now: Option<u16>, all_day: bool) -> Night {
        let f = violet::fields(line);
        let n = |k: &str| f.get(k).and_then(|v| v.parse::<u16>().ok());
        let set = hours_of(when);
        Night {
            on: matches!(light.trim(), "1" | "on") && n("paused") != Some(1),
            paused: n("paused") == Some(1),
            adaptive: n("adaptive") == Some(1),
            warm: n("warm").map_or(50, |w| w.min(100) as u8),
            when: if when.trim() == "sun" { When::Sun } else if set.is_some() { When::Hours } else { When::Never },
            hours: set.or_else(|| hours_of(hours)).unwrap_or(Night::default().hours),
            sun: n("sunset").zip(n("sunrise")),
            now,
            all_day,
        }
    }
    /// From when to when it is on by itself (where nobody knows the sun: the usual hours, as the runtime has it).
    pub fn stretch(&self) -> Option<(u16, u16)> {
        match self.when {
            When::Never => None,
            When::Sun => Some(self.sun.unwrap_or(Night::default().hours)),
            When::Hours => Some(self.hours),
        }
    }
    /// What it does next by itself, or, when it does nothing by itself, that it waits for a hand.
    pub fn says(&self) -> String {
        if self.paused { return "Paused".into(); }
        let clock = |minute: u16| crate::night::clock(minute, self.all_day);
        match (self.on, self.stretch().filter(|_| self.when != When::Sun || self.sun.is_some())) {
            (true, Some((_, to))) => format!("On until {}", clock(to)),
            (false, Some((from, to))) => format!("From {} to {}", clock(from), clock(to)),
            (true, None) => "On".into(),
            (false, None) if self.when == When::Sun => "When the sun sets".into(),
            (false, None) => "By hand".into(),
        }
    }
    /// Those hours as the runtime reads them.
    pub fn setting((from, to): (u16, u16)) -> String {
        format!("{:02}:{:02}-{:02}:{:02}", from / 60, from % 60, to / 60, to % 60)
    }
}
/// The minute of the day in a city, `minute` minutes after 1970.
pub fn minute_of_day(minute: i64, city: usize) -> Option<u16> {
    violet::time::local(violet::time::zone(city), minute * 60).map(|l| (l.hour * 60 + l.minute) as u16)
}

/// What there is to know of the charge, only of what was measured: how long it still lasts at the pace the last percents went, or when it is full with what goes into it
/// now; and under it until when that is, or why nothing goes in.
pub fn battery_tells(s: &Status) -> (String, String) {
    use violet::phone::{hours, Charge};
    if s.battery < 0 {
        return ("The battery does not answer".into(), String::new());
    }
    let charge = Charge { percent: Some(s.battery.clamp(0, 100) as u8), state: s.charge.clone(), ma: s.charge_ma, drain: s.drain };
    // (to five minutes, or to half an hour, as one says it of something that is only about)
    let at = |h: f32, to: i64| if s.clock_set { time_at((s.minute + (h * 60.0) as i64 + to / 2) / to * to, s.city, s.all_day).map(|t| t.0) } else { None };
    let tell = |name: &str, line: &str| (name.to_string(), line.to_string());
    match s.charge.as_str() {
        "full" => tell("Full", "It takes no more"),
        "charging" => match charge.until_full() {
            Some(h) => (at(h, 5).map_or_else(|| format!("About {} until it is full", hours(h)), |t| format!("Full at {t}")), "It charges".into()),
            None => tell("It charges", ""),
        },
        "too-hot" => tell("Too warm to charge", "It goes on when it has cooled down"),
        "too-cold" => tell("Too cold to charge", "It goes on when it is warmer"),
        "no-temperature" | "fault" => tell("It does not charge", "Try another cable or charger"),
        "not-charging" if matches!(s.source.as_str(), "usb" | "adapter") => tell("It does not charge", "Too little comes through this cable"),
        _ => match charge.left() {
            Some(left) => (format!("About {} left", hours(left)), at(left, 30).map_or_else(String::new, |t| format!("Until about {t}"))),
            None => tell("On battery", "How long it lasts is known in a while"),
        },
    }
}

pub fn fp_summary(s: &Status) -> String {
    if !s.fp_ready {
        return String::from("Unavailable");
    }
    if !s.passcode {
        return if s.fp_enrolled > 0 { format!("{} enrolled", s.fp_enrolled) } else { String::from("Set passcode") };
    }
    if s.fp_enrolled == 0 {
        String::from("Off")
    } else if s.fp_unlock {
        format!("{} enrolled", s.fp_enrolled)
    } else {
        format!("{} \u{b7} Off", s.fp_enrolled)
    }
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

/// The value of the row Phone Link on the first page (handset.js `linkValue`).
pub fn link_value(s: &Status) -> String {
    // (handset.js: "froze" says "Shield waiting", as waiting does)
    if !s.shield_known || !s.shield_on {
        "Not linked".into()
    } else if s.shield_linked && s.frozen.is_empty() {
        "Shield linked".into()
    } else {
        "Shield waiting".into()
    }
}

fn decode_hex_utf8(hex: &str) -> String {
    let bytes = hex.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        let Ok(s) = core::str::from_utf8(pair) else { return String::new() };
        let Ok(b) = u8::from_str_radix(s, 16) else { return String::new() };
        out.push(b);
    }
    String::from_utf8(out).unwrap_or_default()
}

pub fn cellular_status_parse(s: &mut Status, text: &str) {
    let f = violet::fields(text);
    s.cell_available = f.get("available").is_some_and(|v| v == "1");
    s.cell_enabled = f.get("enabled").is_some_and(|v| v == "1");
    s.cell_probe = f.get("probe").is_some_and(|v| v == "1");
    s.cell_default = f.get("default").is_some_and(|v| v == "1");
    s.cell_state = f.get("state").cloned().unwrap_or_default();
    s.cell_sim = f.get("sim").cloned().unwrap_or_default();
    s.cell_reg = f.get("reg").cloned().unwrap_or_default();
    s.cell_bars = f.get("bars").and_then(|v| v.parse().ok()).unwrap_or(0);
    s.cell_rsrp = f.get("rsrp").and_then(|v| v.parse().ok()).unwrap_or(0);
    s.cell_plmn = f.get("plmn").filter(|v| *v != "-").cloned().unwrap_or_default();
    s.cell_carrier = f.get("carrier").map(|h| decode_hex_utf8(h)).unwrap_or_default();
    s.cell_apn = f.get("apn").cloned().unwrap_or_default();
    s.cell_ip_mode = f.get("ip").cloned().unwrap_or_else(|| String::from("auto"));
    s.cell_clat = f.get("clat").is_some_and(|v| v == "1");
    s.cell_ipv4 = f.get("v4").filter(|v| *v != "0.0.0.0").cloned().unwrap_or_default();
    s.cell_iccid = f.get("iccid").cloned().unwrap_or_default();
}

pub fn cellular_summary(s: &Status) -> String {
    if !s.cell_available {
        return String::from("Unavailable");
    }
    if !s.cell_enabled {
        return String::from(if s.cell_probe { "Probing" } else { "Off" });
    }
    match s.cell_sim.as_str() {
        "absent" => return String::from("No SIM"),
        "pin" => return String::from("PIN required"),
        "puk" | "error" => return String::from("SIM error"),
        _ => {}
    }
    if s.cell_state == "online" || s.cell_default {
        if !s.cell_carrier.is_empty() {
            return format!("{} \u{00b7} LTE", s.cell_carrier);
        }
        return String::from("LTE");
    }
    match s.cell_state.as_str() {
        "connecting" => String::from("Connecting\u{2026}"),
        "attaching" => String::from("Searching\u{2026}"),
        _ if s.cell_reg == "searching" => String::from("Searching\u{2026}"),
        _ => String::from("Not connected"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_an_application_may_use_is_read_from_the_answer() {
        assert_eq!(parse_uses("net=allow location=deny mic=ask install-apps=allow llm=allow\n"), Some([true, false, false, false, false, true, true]));
        assert_eq!(parse_uses("error unknown command\n"), None);
        assert_eq!(parse_uses(""), None);
        assert_eq!(may_command("weather", "mic", true), "consent-set weather mic ask");
        assert_eq!(may_command("weather", "mic", false), "consent-set weather mic deny");
        assert_eq!(MAY.len(), 7);
        assert_eq!(parse_uses("llm=deny"), Some([false; MAY.len()]));
        assert_eq!(parse_uses("llm=ask"), Some([false; MAY.len()]));
        assert_eq!(may_command("qaorbit", "llm", false), "consent-set qaorbit llm deny");
        assert_eq!(may_command("qaorbit", "llm", true), "consent-set qaorbit llm ask");
        assert_eq!(PRIVACY.iter().find(|(cap,_)| *cap == "llm").unwrap().1, MAY[6].1);
    }

    /// Settings › Privacy reads every application's answers: allowed and taken back are kept,
    /// an ask still waiting is not; built-in applications are called by their names.
    #[test]
    fn who_was_allowed_what_is_read_from_the_answer() {
        let installed = parse_installed("rounds\t2048\tRounds\n");
        let all = parse_consents("compass location=allow\nrounds net=allow jit=deny llm=ask\nfaceplate-notes llm=allow\n", &installed).unwrap();
        let seen: Vec<(&str, &str, bool)> = all.iter().map(|c| (c.title.as_str(), c.cap, c.allow)).collect();
        assert_eq!(seen, [("Compass", "location", true), ("Rounds", "net", true), ("Rounds", "jit", false), ("Notes", "llm", true)]);
        assert_eq!(parse_consents("none\n", &installed), Some(vec![]));
        assert_eq!(parse_consents("error unknown command\n", &installed), None);
        assert_eq!(parse_consents("ok", &installed), None, "a system that does not know the verb");
    }

    /// Settings › Apps knows of every application what it may do and what it will ask for, and which of them stand on Home.
    #[test]
    fn who_may_do_what_and_who_stands_on_home() {
        let installed = parse_installed("rounds\t2048\tRounds\n");
        let all = parse_powers("compass location=allow\nrounds net=allow mic=ask jit=deny other=allow\n", &installed).unwrap();
        let seen: Vec<(&str, &str, Answer)> = all.iter().map(|p| (p.title.as_str(), p.cap, p.answer)).collect();
        assert_eq!(seen, [("Compass", "location", Answer::Allow), ("Rounds", "mic", Answer::Ask), ("Rounds", "net", Answer::Allow), ("Rounds", "jit", Answer::Deny)]);
        assert_eq!((parse_powers("error unknown command", &installed), parse_powers("none", &installed)), (None, Some(vec![])));
        // the name Home shows, also one that somebody gave it
        let called = [Installed { name: "bitchat".into(), title: "Letters".into(), bytes: 1 }];
        assert_eq!([parse_powers("bitchat net=allow", &called).unwrap()[0].title.as_str(), parse_powers("bitchat net=allow", &[]).unwrap()[0].title.as_str()], ["Letters", "Messages"]);
        let on = parse_home("corner 23\n/apps/music 8 48 170 170\n/apps/notes 182 48 170 170\n", "- notes\n+ maps\n").unwrap();
        assert_eq!(on, HashSet::from(["music".to_string(), "maps".into()]));
        assert_eq!(parse_home("", "+ maps"), None, "Home has not said anything yet");
    }

    #[test]
    fn what_the_shield_does_is_read_from_its_answer() {
        assert_eq!(parse_shield_mode("mode=strict quarantined=- denied=0 reported=0 scored=0 warned=0 model=00000000\n"), Some(2));
        assert_eq!(parse_shield_mode("mode=enforce quarantined=maps"), Some(1));
        assert_eq!(parse_shield_mode("ok"), None);
    }

    #[test]
    fn cellular_status_line_parses_into_summary_and_fields() {
        let mut st = Status::default();
        cellular_status_parse(
            &mut st,
            "available=1 enabled=1 probe=0 default=1 state=online sim=ready reg=home ps=1 rat=lte bars=4 rsrp=-89 rssi=-65 plmn=310-260 carrier=542d4d6f62696c65 apn=fast.t-mobile.com ip=v6 wds=2 clat=1 mtu=1420 v4=192.0.0.4 wds_err=0 iccid=8901260\n",
        );
        assert!(st.cell_available && st.cell_enabled && st.cell_clat && st.cell_default);
        assert_eq!(st.cell_carrier, "T-Mobile");
        assert_eq!(st.cell_bars, 4);
        assert_eq!(st.cell_apn, "fast.t-mobile.com");
        assert_eq!(cellular_summary(&st), "T-Mobile \u{00b7} LTE");
    }
}
