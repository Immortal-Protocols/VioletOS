//! Settings as Faceplate draws it (os/apps/settings.js): the pages are data, drawn by one
//! function. The first page lists what VioletOS can set; "Appearance" gathers every choice
//! of the reference's review panel (HANDOFF section 0, "Appearance on the handset"), each
//! taking effect at once and kept in the shared settings (violet::faceplate::look).
//!
//! The pages the phone had and Faceplate did not (design fcf999b, os/apps/handset.js) are
//! pages of the same menu: Phone Link, Passcode, Date and time, Power, About and
//! Applications. Their words are the design's: rows in lists, a switch for what is on or
//! off at once, a lamp and a word for a state, a dialog before what cannot be undone, and
//! nothing set in capitals.
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::Instant;

use super::pages::{self, Section, Status};
use violet::{
    faceplate::{
        self as fp,
        look::{self, Settings},
        parts::{self, Row, Tone, Trail, FULL, H},
        spring::{rubberband, Glide, Motion},
        themes::{RAMP, THEMES},
        tokens::{device::HANDSET, layout, size, space, spring},
        Typography,
    },
    keyboard::{Key, Keyboard},
    Canvas, Fonts, CITIES,
};

#[derive(Clone, PartialEq, Debug)]
pub enum Action {
    System(Section),
    OpenAgent,
    Sound,
    Brightness(u8),
    /// Violet Shield's link to the Mac, on or off.
    Shield(bool),
    /// Phone internet, on or off.
    Relay(bool),
    NewCode,
    City(usize),
    /// Delete these applications (by name): the dialog has been answered.
    Uninstall(Vec<String>),
    /// "passcode set" or "passcode off": the system's own keypad takes the screen.
    Passcode(&'static str),
    PowerOff,
    /// The page of one application was opened: what it may use is read.
    App,
    /// Application `name` may use capability `cap` (a word of `pages::MAY`), or not.
    May(String, &'static str, bool),
    /// What the shield does: a place in `pages::SHIELD_MODES`.
    ShieldMode(usize),
    /// The shield lets an application it froze run again.
    Release(String),
    /// Lock now: the system's lock screen.
    Lock,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Page {
    Root,
    Appearance,
    Look,
    Colours,
    Icons,
    Home,
    AgentLook,
    Parts,
    Agent,
    Display,
    Sound,
    Battery,
    Link,
    Passcode,
    Time,
    Power,
    About,
    Apps,
    /// One application (Settings › Applications › one): which is `Menu::app`.
    App,
}

const PAGES: [Page; 17] = [
    Page::Appearance,
    Page::Look,
    Page::Colours,
    Page::Icons,
    Page::Home,
    Page::AgentLook,
    Page::Parts,
    Page::Agent,
    Page::Display,
    Page::Sound,
    Page::Battery,
    Page::Link,
    Page::Passcode,
    Page::Time,
    Page::Power,
    Page::About,
    Page::Apps,
];

/// What a touch on a row or a field does.
#[derive(Clone, PartialEq, Debug)]
enum Act {
    None,
    Open(Page),
    System(Section),
    Set(&'static str, String),
    UsePreset(usize),
    SavePreset,
    DropPreset(String),
    OpenAgent,
    TryAgent,
    /// Hand the search that found nothing to the agent: "Add a setting: …".
    Ask,
    /// A switch: Violet Shield, Phone internet.
    Shield(bool),
    Relay(bool),
    NewCode,
    City(usize),
    Passcode(&'static str),
    /// Ask first (a dialog): delete one application, all of them, power off.
    AskDelete(usize),
    AskDeleteAll,
    AskPowerOff,
    /// "Build one": the agent is asked for an application.
    Build,
    /// The page of application `i` of the list.
    OpenApp(usize),
    /// A switch of "It may use": the capability (a place in `pages::MAY`), on or off.
    May(usize, bool),
    /// One of a segmented control that is not a setting of Appearance: its id and the place.
    Choose(&'static str, usize),
    /// Release an application the shield froze.
    Release(String),
    Lock,
}

/// A state at the right of its row (fp-lamp): on green, link blue, fault red, busy blinking.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Lamp {
    None,
    Off,
    On,
    Link,
    Busy,
    Fault,
}

/// How large a readout is (fp-readout size="xl" on Power, "lg" on Date and time).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Big {
    Xl,
    Lg,
}

enum Part {
    Rows { label: Option<&'static str>, rows: Vec<(Row, Act)>, lamps: Vec<Lamp> },
    /// One of two to five, in a trough.
    Seg { key: &'static str, label: &'static str, options: &'static [&'static str], caption: Option<&'static str> },
    /// The same, for a choice the system keeps (what the shield does): its id, and the line
    /// under it that says what the chosen one does.
    Choice { id: &'static str, label: &'static str, options: Vec<&'static str>, chosen: usize, caption: &'static str },
    /// A grey ramp to choose from: the theme's own first, then its thirteen steps.
    Ramp { key: &'static str, label: &'static str },
    Presets { label: &'static str },
    Themes { label: &'static str },
    Slider { key: &'static str, glyph: &'static str },
    Note(&'static str),
    /// A search that found nothing: the bar that hands it to the agent (os.offer).
    Offer,
    /// The pairing code of Phone internet: three groups of four on a key (.hs-code4).
    Code { label: &'static str, code: String },
    /// A large figure with its unit and the line under it, a bar or a tag under that
    /// (fp-readout, fp-progress, fp-tag).
    Readout { big: Big, value: String, muted: bool, unit: &'static str, caption: String, bar: Option<f32>, tag: Option<(Lamp, &'static str)> },
    /// What a page shows when it has nothing to list (fp-empty).
    Empty(&'static str),
    /// The key a page is for, at the end of its body.
    Key { word: &'static str, glyph: &'static str, tone: Tone, act: Act },
}

/// A list without lamps.
fn rows(label: Option<&'static str>, rows: Vec<(Row, Act)>) -> Part {
    Part::Rows { label, rows, lamps: Vec::new() }
}

/// A list whose rows carry lamps.
fn lit(label: Option<&'static str>, rows: Vec<(Row, Act, Lamp)>) -> Part {
    let (rows, lamps) = rows.into_iter().map(|(r, a, l)| ((r, a), l)).unzip();
    Part::Rows { label, rows, lamps }
}

fn disabled(row: Row, off: bool) -> Row {
    Row { disabled: off, ..row }
}

fn options(key: &str) -> &'static [&'static str] {
    look::OPTIONS.iter().find(|(k, _)| *k == key).map(|(_, o)| *o).expect("a setting of Appearance")
}

fn seg(key: &'static str, label: &'static str, caption: Option<&'static str>) -> Part {
    Part::Seg { key, label, options: options(key), caption }
}

/// One of several as a list of low rows, the chosen one checked (`pick` in the reference).
fn pick(key: &'static str, label: &'static str, names: impl Iterator<Item = String>, chosen: &str) -> Part {
    let rows = names
        .map(|name| {
            let on = name == chosen;
            (Row::new(name.clone()).small().trail(Trail::Check(on)), Act::Set(key, name))
        })
        .collect();
    Part::Rows { label: Some(label), rows, lamps: Vec::new() }
}

fn capital(name: &str) -> String {
    let mut chars = name.chars();
    chars.next().map_or(String::new(), |c| c.to_uppercase().chain(chars).collect())
}

fn preset_name(s: &Settings) -> String {
    s.presets().iter().find(|p| s.wears(p)).map_or("your own".into(), |p| p.name.clone())
}

fn look_name(s: &Settings) -> String {
    if s.look == "own" { "your own".into() } else { s.look.clone() }
}

fn title(page: Page) -> &'static str {
    match page {
        Page::Root => "Settings",
        Page::Appearance => "Appearance",
        Page::Look => "Look",
        Page::Colours => "Colours",
        Page::Icons => "Icons",
        Page::Home => "Home",
        Page::AgentLook => "Agent",
        Page::Parts => "Parts",
        Page::Agent => "Agent",
        Page::Display => "Display",
        Page::Sound => "Sound and touch",
        Page::Battery => "Battery",
        Page::Link => "Phone Link",
        Page::Passcode => "Passcode",
        Page::Time => "Date and time",
        Page::Power => "Power",
        Page::About => "About",
        Page::Apps => "Applications",
        Page::App => "Application",
    }
}

/// The name of a page as its head says it: one application's page is called by its name.
fn heading(page: Page, st: &Status) -> String {
    match (page, the_app(st)) {
        (Page::App, Some((_, a))) => a.title.clone(),
        _ => title(page).into(),
    }
}

/// The application whose page is open, with its place in the list.
fn the_app(st: &Status) -> Option<(usize, &pages::Installed)> {
    let name = &st.uses.as_ref()?.name;
    st.installed.iter().enumerate().find(|(_, a)| &a.name == name)
}

/// The keys of the switches of "It may use", for their glide (`seg_at`).
const MAY_KEYS: [&str; pages::MAY.len()] = ["may:net", "may:location", "may:mic", "may:camera", "may:bluetooth", "may:install-apps"];

/// The pages. Each is a function of the settings and the handset's state.
fn page(page: Page, st: &Status) -> Vec<Part> {
    let s = &fp::look().settings;
    let nav = |label: &str, icon: &'static str, value: String, to: Act| (Row::new(label).icon(icon).value(value).trail(Trail::Chevron), to);
    let info = |label: &str, value: &str| (Row::new(label).value(value), Act::None);
    match page {
        Page::Root => vec![
            Part::Rows {
                lamps: Vec::new(),
                label: None,
                rows: vec![
                    nav("Wi-Fi", "wifi", st.wifi.clone(), Act::System(Section::Wifi)),
                    nav("Bluetooth", "bluetooth", if st.bt_on { "On" } else { "Off" }.into(), Act::System(Section::Bluetooth)),
                    // VioletOS has no hotspot and no flight mode yet: the rows say so and do nothing
                    (Row::new("Hotspot").icon("link").value("Unavailable"), Act::None),
                    (Row::new("Flight mode").icon("plane").value("Unavailable"), Act::None),
                ],
            },
            Part::Rows {
                lamps: Vec::new(),
                label: None,
                rows: vec![
                    nav("Agent", "mic", if st.shield_linked { "Linked" } else { "Open" }.into(), Act::Open(Page::Agent)),
                    nav("Applications", "grid", st.installed.len().to_string(), Act::Open(Page::Apps)),
                ],
            },
            Part::Rows {
                lamps: Vec::new(),
                label: None,
                rows: vec![
                    nav("Appearance", "sliders", look_name(s), Act::Open(Page::Appearance)),
                    nav("Display", "sun", String::new(), Act::Open(Page::Display)),
                    nav("Sound and touch", "volume", String::new(), Act::Open(Page::Sound)),
                ],
            },
            // (handset.js: Phone Link after Battery, with what it shares; Passcode On or Off;
            // Date and time with the city; Updates and Power beside About)
            Part::Rows {
                lamps: Vec::new(),
                label: None,
                rows: vec![
                    nav("Battery", "battery", if st.battery >= 0 { format!("{}%", st.battery) } else { String::new() }, Act::Open(Page::Battery)),
                    nav("Phone Link", "link", pages::link_value(st), Act::Open(Page::Link)),
                ],
            },
            Part::Rows {
                lamps: Vec::new(),
                label: None,
                rows: vec![
                    nav("Passcode", "lock", if st.passcode { "On" } else { "Off" }.into(), Act::Open(Page::Passcode)),
                    nav("Date and time", "clock", CITIES[st.city.min(CITIES.len() - 1)].into(), Act::Open(Page::Time)),
                ],
            },
            Part::Rows {
                lamps: Vec::new(),
                label: None,
                rows: vec![
                    nav("Updates", "download", if st.update_ready { "Ready" } else { "" }.into(), Act::System(Section::Updates)),
                    nav("About", "info", String::new(), Act::Open(Page::About)),
                    nav("Power", "power", String::new(), Act::Open(Page::Power)),
                ],
            },
        ],
        // Every choice of the reference's review panel, in the order of the handoff's table.
        Page::Appearance => vec![Part::Rows {
            lamps: Vec::new(),
            label: None,
            rows: vec![
                nav("Look", "sliders", look_name(s), Act::Open(Page::Look)),
                nav("Colours", "contrast", preset_name(s), Act::Open(Page::Colours)),
                nav("Icons", "grid", s.get("iconTheme").into(), Act::Open(Page::Icons)),
                nav("Home", "home", s.get("home").into(), Act::Open(Page::Home)),
                nav("Agent", "mic", s.get("agentForm").into(), Act::Open(Page::AgentLook)),
                nav("Parts", "keys", s.get("switchStyle").into(), Act::Open(Page::Parts)),
            ],
        }],
        Page::Look => {
            let mut names: Vec<String> = Settings::looks().map(String::from).collect();
            if s.look == "own" {
                names.push("your own".into());
            }
            vec![
                pick("look", "Look", names.into_iter(), &look_name(s)),
                seg("corner", "Corners", None),
                seg("typeScale", "Type", Some("Small: every style one step down, the name of a screen a little less. Large: very large beside very small.")),
                seg("keys", "Large keys", Some("Centre: icon and word in the middle. Split: the word at the left, the icon at the right.")),
                seg("density", "Keys and rows inside applications", Some("Compact: the large keys at the foot of a screen are a third lower. Home stays as it is.")),
                seg("fullIcon", "Picture on a full-width tile", None),
                seg("depth", "Dark", Some("Lifted: the casing one step lighter, stone instead of night.")),
            ]
        }
        Page::Colours => {
            let own = s.presets().into_iter().find(|p| !p.fixed && s.wears(p));
            let mut keep = vec![(Row::new("Keep these colours as a preset").icon("plus"), Act::SavePreset)];
            if let Some(p) = own {
                keep.push((Row::new(format!("Remove “{}”", p.name)).icon("trash"), Act::DropPreset(p.name)));
            }
            // (the first five parts stand as on the reference's own page "Colours")
            vec![
                Part::Presets { label: "Presets" },
                Part::Ramp { key: "ground", label: "Ground" },
                Part::Ramp { key: "box", label: "Boxes" },
                Part::Note("The ground is what every screen stands on. The boxes are what is set into it: tiles, keys, rows, fields, the keyboard. Each is a step of the theme’s grey, from the lightest to the darkest; the first field is the theme’s own. Print and pictures take the tone that reads on it."),
                rows(None, keep),
                seg("tones", "First tile on Home", Some("Lead: the first tile is black.")),
                Part::Themes { label: "Theme" },
                seg("appearance", "Appearance", None),
            ]
        }
        Page::Icons => vec![
            seg("iconTheme", "Icon theme", None),
            seg("pixelGrid", "Pixel grid", Some("Fine: a grid twice as large, lines of one pixel. Coarse: the grid of the dots.")),
            pick("notesIcon", "The picture of Notes", options("notesIcon").iter().map(|o| o.to_string()), s.get("notesIcon")),
            seg("dots", "Shape of a dot", Some("Every dot of every icon. A dot always keeps a gap to its neighbours.")),
            // "Where dots sit" (grid or free) is left out: free placement is not built on the handset.
            pick("join", "Dots that melt into lines", options("join").iter().map(|o| o.to_string()), s.get("join")),
            Part::Note("Dots side by side may become one line, as thick and as round as a dot. Chosen: each icon as suits it. Slots: along rows. Slats: down columns. Strokes: only long runs. Lines: every run."),
            seg("icons", "Small icons", Some("In dots like the application icons, or drawn as lines.")),
            seg("motion", "Home icons move", Some("Always: an icon plays, comes to rest, and plays again after three seconds.")),
        ],
        Page::Home => vec![
            seg("searchBar", "The search field", Some("Pull: Home is tiles alone; pull it down and the field comes. Always: the field stands above the tiles.")),
            seg("searchMove", "How Home makes room for search", None),
            seg("home", "Layout", Some("Bento: tiles of the size you give each one (hold a tile on Home). Index: every application a row.")),
            // (round 26, settings.js `home`: the phone's `topEdge` and `accentKey` had no row)
            seg("topEdge", "The top edge", Some("What passes under the status bar is out of focus. Glass: nothing but that. Frost: the ground\u{2019}s tone thinly over it as well.")),
            seg("accentKey", "The accent key", Some("The key that makes something. Plain: one colour. Grain: lit from its corner, with a grain. Live: the grain is never still.")),
            // "Status bar" (on or off) is left out: the band is drawn by Display, not by applications.
        ],
        Page::AgentLook => vec![
            seg("agentLook", "Its voice is drawn as", Some("The agent is orange. Your own voice is ink.")),
            // (round 20: the edge is the form, motes are gone; the reference's order)
            pick("agentForm", "At the top it is", ["edge", "voices", "line", "orb", "ring", "grain"].iter().map(|o| o.to_string()), s.get("agentForm")),
            // (round 27, settings.js `look`: the edge's rows, right after the form at the top)
            seg("agentDrop", "The agent\u{2019}s liquid", Some("The black liquid the agent\u{2019}s screen is pulled out of. Side: beside the power key. Top: over the front camera, pulled down.")),
            seg("edgeRows", "The agent\u{2019}s edge", Some("The rows of dots in the top corners while the agent is there. Two rows, or three that thin out toward the screen.")),
            // (round 22, settings.js at 8727d28: the island, right after the form at the top)
            seg("agentIsle", "The island", Some("What stands in the middle of the top edge while the agent is there. Word: a lamp and a word for what it is doing. Tab: a grip hanging from the edge. Hidden: nothing until there is an answer. Line: one line that grows with a voice.")),
            Part::Note("Edge: two rows of fine dots along the edge in the two top corners, the agent at the left in orange, you at the right; a voice runs along them. Voices: two voices, left and right. Or one line, or one figure of fine points that a voice runs over: a sphere, a ring of dust, a ball in halftone."),
            seg("agentShade", "The tone of its screen", None),
        ],
        Page::Parts => vec![
            seg("switchStyle", "Switch", None),
            rows(None, vec![(Row::new("Shown here").trail(Trail::Switch(1.0)), Act::None)]),
            // "Typeface" is left out: the handset carries one face.
            seg("recKeys", "Recorder keys", None),
        ],
        Page::Agent => vec![
            rows(None, vec![(Row::new("Agent").caption("Answers when the power key is pressed twice"), Act::None)]),
            Part::Rows {
                lamps: Vec::new(),
                label: Some("Summon"),
                rows: vec![info("Power key", "press twice"), info("Send it away", "press twice again"), (Row::new("Try it now"), Act::TryAgent)],
            },
            rows(None, vec![(Row::new("Open Agent").trail(Trail::Chevron), Act::OpenAgent)]),
        ],
        Page::Display => vec![Part::Slider { key: "brightness", glyph: "sun" }],
        Page::Sound => vec![Part::Slider { key: "volume", glyph: "volume" }],
        Page::Battery => {
            let charge = if st.battery >= 0 { format!("{}%", st.battery) } else { "Unavailable".into() };
            let source = if st.charge.is_empty() || st.charge == "none" { "Battery".to_string() } else { st.charge.clone() };
            vec![rows(None, vec![info("Charge", &charge), info("Power source", &source)])]
        }
        Page::Link => link(st),
        Page::Passcode => {
            let state = Row::new(if st.passcode { "On" } else { "Off" }).caption(if st.passcode { "Required at start and when waking" } else { "Anyone holding the phone can use it" });
            let keys = if st.passcode {
                // (round 26: the phone has `lock` and had no row for it)
                vec![
                    (Row::new("Lock now").icon("lock"), Act::Lock),
                    (Row::new("Change passcode").icon("keys").trail(Trail::Chevron), Act::Passcode("set")),
                    (Row::new("Turn off").icon("unlock"), Act::Passcode("off")),
                ]
            } else {
                vec![(Row::new("Set passcode").icon("keys").trail(Trail::Chevron), Act::Passcode("set"))]
            };
            // ("Fingerprint" and "Lock after" wait until the system has them)
            vec![
                lit(None, vec![(state, Act::None, if st.passcode { Lamp::On } else { Lamp::None })]),
                rows(None, keys),
                // (handset.js at a445383 `lock`; what it says is the phone's: 4 figures at least, a
                // wait after five wrong ones that doubles, runtime/open/trusted_ui.rs)
                Part::Note("A passcode is typed on the system\u{2019}s own keypad, so no application ever sees it. Four figures at least; after five wrong ones the phone makes you wait, longer each time."),
            ]
        }
        Page::Time => {
            let readout = match pages::clock(st) {
                Some((time, line)) => Part::Readout { big: Big::Lg, value: time, muted: false, unit: "", caption: line, bar: None, tag: Some((Lamp::On, "set from the network")) },
                None => Part::Readout { big: Big::Lg, value: "\u{2013}:\u{2013}\u{2013}".into(), muted: true, unit: "", caption: "clock not set".into(), bar: None, tag: Some((Lamp::Off, "join Wi-Fi and the network sets it")) },
            };
            // ("24-hour time" waits until the clock can be set so)
            let cities = CITIES.iter().enumerate().map(|(i, c)| (Row::new(*c).small().trail(Trail::Check(st.city == i)), Act::City(i))).collect();
            vec![readout, rows(Some("City"), cities), Part::Note("Home shows the local time for your city.")]
        }
        Page::Power => {
            let state = pages::charge_label(&st.charge).unwrap_or("battery");
            let caption = if state == "battery" { "battery".to_string() } else { format!("battery · {state}") };
            let mut out = Vec::new();
            if st.battery >= 0 {
                out.push(Part::Readout { big: Big::Xl, value: st.battery.to_string(), muted: false, unit: "%", caption, bar: Some(st.battery as f32 / 100.0), tag: None });
            }
            out.push(Part::Note("Press the power key to sleep or wake the screen. Hold it on any screen to open the power sheet."));
            out.push(rows(None, vec![(Row::new("Power off").icon("power").trail(Trail::Chevron), Act::AskPowerOff)]));
            out
        }
        Page::About => {
            let mut second = vec![
                info("Battery", &pages::battery_line(st)),
                info("Wi-Fi", &st.wifi),
                info("Applications", &st.installed.len().to_string()),
            ];
            if let Some(phase) = st.usb_phase {
                second.push(info("USB startup", &usb_line(phase)));
            }
            vec![
                rows(None, vec![info("System", "VioletOS"), info("Device", "Moto G Pure (XT2163DL)"), info("Kernel", "seL4 · AArch64")]),
                rows(None, second),
            ]
        }
        Page::Apps if st.installed.is_empty() => vec![
            Part::Empty("No applications yet"),
            Part::Key { word: "Build one", glyph: "plus", tone: Tone::Accent, act: Act::Build },
        ],
        Page::Apps => vec![
            rows(Some("On this phone"), st.installed.iter().enumerate().map(|(i, a)| (Row::new(a.title.clone()).value(kb(a.bytes)).trail(Trail::Chevron), Act::OpenApp(i))).collect()),
            rows(None, vec![(Row::new(format!("Delete all {}", st.installed.len())).icon("trash"), Act::AskDeleteAll)]),
        ],
        Page::App => app_page(st),
    }
}

/// One application (handset.js `app`, round 26): its size; what it may use, each a switch;
/// the line that says how that comes about; and Delete. A switch can only be turned where the
/// system has said what was allowed: until then it is drawn off and cannot be touched.
fn app_page(st: &Status) -> Vec<Part> {
    let Some((i, a)) = the_app(st) else { return Vec::new() };
    let may = st.uses.as_ref().and_then(|u| u.may);
    let uses = pages::MAY
        .iter()
        .enumerate()
        .map(|(k, (_, label, icon, what))| {
            let on = may.is_some_and(|m| m[k]);
            let row = disabled(Row::new(*label).caption(*what).icon(*icon).trail(Trail::Switch(if on { 1.0 } else { 0.0 })), may.is_none());
            (row, if may.is_some() { Act::May(k, !on) } else { Act::None })
        })
        .collect();
    vec![
        rows(None, vec![info_row("Size", &kb(a.bytes))]),
        rows(Some("It may use"), uses),
        Part::Note("An application asks the first time it needs one of these. What you allow stands here until you take it back."),
        rows(None, vec![(Row::new(format!("Delete {}", a.title)).icon("trash"), Act::AskDelete(i))]),
    ]
}

fn info_row(label: &str, value: &str) -> (Row, Act) {
    (Row::new(label).value(value), Act::None)
}

fn kb(bytes: u64) -> String {
    format!("{} KB", bytes.div_ceil(1024))
}

/// The USB controller's start, for About while it is being brought up.
fn usb_line(phase: u32) -> String {
    if phase & 0x8000_0000 != 0 {
        return format!("EP{} cmd {} ({:04x})", (phase >> 24) & 1, (phase >> 16) & 15, phase & 0xffff);
    }
    match phase {
        0 => "Starting",
        1 => "Halting controller",
        2 => "Resetting controller",
        3 => "Preparing endpoints",
        4 => "Controller running",
        5 => "Enabling power",
        6 => "Enabling clocks",
        7 => "Starting PHY",
        _ => "Unknown",
    }
    .into()
}

/// Phone Link: what the phone shares. The Mac checks its applications (Violet Shield); an
/// iPhone gives it its cellular internet (Violet Relay). handset.js `link`.
fn link(st: &Status) -> Vec<Part> {
    let mut shield = vec![(
        disabled(
            Row::new("Violet Shield")
                .caption(if st.shield_known { "Your Mac checks the applications on this phone" } else { "Not running on this phone" })
                .trail(Trail::Switch(if st.shield_on { 1.0 } else { 0.0 })),
            !st.shield_known,
        ),
        if st.shield_known { Act::Shield(!st.shield_on) } else { Act::None },
        Lamp::None,
    )];
    if st.shield_known && st.shield_on {
        let rules = format!("{} {} in force", st.shield_rules, if st.shield_rules == 1 { "rule" } else { "rules" });
        let (head, caption, lamp) = if !st.frozen.is_empty() {
            (format!("Froze {}", st.frozen.join(", ")), rules, Lamp::Fault)
        } else if st.shield_linked {
            ("Linked to your Mac".to_string(), rules, Lamp::On)
        } else {
            ("Waiting for your Mac".to_string(), String::new(), Lamp::Busy)
        };
        let row = if caption.is_empty() { Row::new(head) } else { Row::new(head).caption(caption) };
        shield.push((row, Act::None, lamp));
        // (round 26: the phone has `shield-release` and never called it) one row for each
        // application it froze
        for name in &st.frozen {
            let row = Row::new(format!("Release {name}")).caption("It runs again until your Mac says otherwise").icon("unlock");
            shield.push((row, Act::Release(name.clone()), Lamp::None));
        }
    }
    // the pairing itself is the agent's own screen
    shield.push((Row::new("Pair with your Mac").icon("qr").trail(Trail::Chevron), Act::OpenAgent, Lamp::None));

    let usable = pages::relay_usable(st);
    let on = usable && st.relay_on;
    let mut net = vec![(
        disabled(
            Row::new("Phone internet")
                .caption(if usable { "Cellular internet from your iPhone" } else { "Not available on this phone" })
                .trail(Trail::Switch(if on { 1.0 } else { 0.0 })),
            !usable,
        ),
        if usable { Act::Relay(!on) } else { Act::None },
        Lamp::None,
    )];
    let state = match st.relay.as_str() {
        "online" => Some(("Online through your phone", Lamp::On)),
        "joined" => Some(("Your phone joined", Lamp::Link)),
        "waiting" => Some(("Waiting for your phone", Lamp::Busy)),
        "starting" => Some(("Starting\u{2026}", Lamp::Busy)),
        "busy" => Some(("Checking\u{2026}", Lamp::Busy)),
        _ if on && st.relay_failure != 0 => Some(("Could not start", Lamp::Fault)),
        _ => None,
    };
    if let (true, Some((word, lamp))) = (usable && on, state) {
        net.push((Row::new(word), Act::None, lamp));
    }
    let mut out = vec![lit(Some("Violet Shield"), shield)];
    // (round 26: `shield-mode`) what the shield does, while it is on, and the line for the
    // one chosen
    if let (true, Some(chosen)) = (st.shield_known && st.shield_on, st.shield_mode) {
        out.push(Part::Choice {
            id: "shieldMode",
            label: "What the shield does",
            options: pages::SHIELD_MODES.iter().map(|(word, ..)| *word).collect(),
            chosen,
            caption: pages::SHIELD_MODES[chosen].2,
        });
    }
    out.push(lit(Some("Phone internet"), net));
    if usable {
        out.push(Part::Code { label: "Pairing code", code: st.code.clone() });
        out.push(Part::Note("Open Violet Relay on your iPhone, enter the code and tap Join to share its cellular internet."));
        if !on {
            out.push(rows(None, vec![(Row::new("New code").icon("refresh"), Act::NewCode)]));
        }
    }
    out
}

/// Every name a search can find, with the page it is on (`found()` in the reference).
fn names(st: &Status) -> Vec<(String, Page)> {
    let mut out = Vec::new();
    for at in PAGES {
        out.push((title(at).to_string(), at));
        for part in page(at, st) {
            match part {
                Part::Rows { label, rows, .. } => {
                    out.extend(label.map(|l| (l.to_string(), at)));
                    out.extend(rows.into_iter().map(|(r, _)| (r.label, at)));
                }
                Part::Seg { label, options, .. } => {
                    out.push((label.to_string(), at));
                    out.extend(options.iter().map(|o| (o.to_string(), at)));
                }
                Part::Choice { label, options, .. } => {
                    out.push((label.to_string(), at));
                    out.extend(options.iter().map(|o| (o.to_string(), at)));
                }
                Part::Ramp { label, .. } | Part::Presets { label } | Part::Themes { label } => out.push((label.to_string(), at)),
                Part::Slider { key, .. } => out.push((capital(key), at)),
                Part::Code { label, .. } => out.push((label.to_string(), at)),
                Part::Key { word, .. } => out.push((word.to_string(), at)),
                Part::Note(_) | Part::Offer | Part::Readout { .. } | Part::Empty(_) => {}
            }
        }
    }
    out.dedup();
    out
}

const GAP: f32 = layout::STACK_LG;
const LABEL_GAP: f32 = space::S8;
const RAMP_COLS: usize = 7;
const CHIP_COLS: usize = 3;

fn ramp_cell() -> f32 {
    (FULL - (RAMP_COLS as f32 - 1.0) * layout::SEAM) / RAMP_COLS as f32
}

/// A value cut to the room its row leaves it beside the label (a value never runs into the
/// label: "Shield linked · Internet on" beside Phone Link).
fn fit_value(f: &Typography, row: Row) -> Row {
    let Some(value) = row.value.clone() else { return row };
    let style = fp::t().label;
    let mut room = FULL - 2.0 * layout::PAD_LG - f.width(style, &row.label) - space::S12;
    if row.icon.is_some() {
        room -= size::ICON_MD + space::S12;
    }
    room -= match row.trail {
        Trail::None => 0.0,
        Trail::Chevron => size::ICON_XS + space::S12,
        Trail::Check(_) => size::ICON_SM + space::S12,
        Trail::Switch(_) => parts::switch_size().0 + space::S12,
    };
    if f.width(style, &value) <= room {
        return row;
    }
    let cut = f.fit(style, &value, room.max(0.0));
    row.value(cut)
}

/// The pairing code's key: the title line with the pad above and below (.hs-code4).
fn code_height() -> f32 {
    2.0 * layout::PAD + fp::t().title.line
}

fn chip_size() -> (f32, f32) {
    let w = (FULL - 2.0 * layout::PAD - (CHIP_COLS as f32 - 1.0) * layout::SEAM) / CHIP_COLS as f32;
    (w, w * 3.0 / 4.0)
}

/// How long a lamp that is busy stays lit and dark (two hard steps; --fp-loop-blink, 1000 ms).
const BLINK_MS: u128 = 1000;
/// How long a notice stands (the design's notices last 1.8 to 3.2 s; "Paired with …" 2.4).
pub const NOTICE_MS: u128 = 2400;
/// The bar of fp-progress size="lg" and fp-tag: 12 and 24 high (handoff/screens/power.json,
/// date-time.json).
const BAR: f32 = space::S12;
const TAG: f32 = space::S24;

/// The tone of a lamp, on a box (fp-lamp: on = active, link, fault; busy blinks ink-1 and
/// line-strong at 1 Hz; off is the unlit dot).
fn lamp_tone(lamp: Lamp) -> Option<u32> {
    let bx = fp::b();
    match lamp {
        Lamp::None => None,
        Lamp::Off => Some(bx.lamp_off),
        Lamp::On => Some(bx.active),
        Lamp::Link => Some(bx.link),
        Lamp::Fault => Some(bx.fault),
        Lamp::Busy => Some(if blink_lit() { bx.ink_1 } else { bx.line_strong }),
    }
}

fn blink_lit() -> bool {
    use std::time::{SystemTime, UNIX_EPOCH};
    let ms = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
    ms % BLINK_MS < BLINK_MS / 2
}

/// How long until a busy lamp next changes (it steps, so nothing is drawn between).
fn blink_due() -> std::time::Duration {
    use std::time::{SystemTime, UNIX_EPOCH};
    let ms = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
    let half = BLINK_MS / 2;
    std::time::Duration::from_millis((half - ms % half) as u64 + 1)
}

/// A lamp at the right of a row `h` high whose top is `top`, in a list `x`..`x + w`.
pub fn row_lamp(cv: &mut Canvas, x: f32, w: f32, top: f32, h: f32, lamp: Lamp) {
    if let Some(tone) = lamp_tone(lamp) {
        parts::lamp(cv, x + w - layout::PAD_LG - size::LAMP_MD / 2.0, top + h / 2.0, size::LAMP_MD, tone);
    }
}

/// The time of the screen's spinners (fp-spinner: 800 ms a turn, --fp-loop-spin), and of
/// how far round it is now.
const SPIN_MS: u128 = 800;

/// A spinner `side` across centred on (cx, cy): a quarter of a ring turning over its track
/// (the track at --fp-opacity-track, 0.2, over `under`), the stroke 2 (size-stroke-mark).
pub fn spinner(cv: &mut Canvas, cx: f32, cy: f32, side: f32, ink: u32, under: u32) {
    use std::time::{SystemTime, UNIX_EPOCH};
    let ms = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis();
    let turn = (ms % SPIN_MS) as f32 / SPIN_MS as f32 * std::f32::consts::TAU;
    let s = fp::SCALE;
    let r = side * 9.0 / 24.0 * s;
    let w = size::STROKE_MARK * s;
    cv.ring(cx * s, cy * s, r, w, violet::mix(under, ink, 0.2));
    cv.arc(cx * s, cy * s, r, w, -turn, -turn + std::f32::consts::FRAC_PI_2, ink);
}

/// The row's spinner at its right (sm, 20), where a chevron or a lamp would be.
pub fn row_spinner(cv: &mut Canvas, x: f32, w: f32, top: f32, h: f32) {
    let side = size::ICON_SM;
    spinner(cv, x + w - layout::PAD_LG - side / 2.0, top + h / 2.0, side, fp::b().ink_1, fp::b().key);
}

/// A notice from the top edge (os.notify). Round 27: it comes out of the island and goes back
/// on the one movement (spring::Glide, opening and closing), from above the screen to its
/// place 12 under the band, as Notes' and the Arcade's notices do; it stands `NOTICE_MS`
/// between. Nothing is drawn for it while it stands still.
pub struct Notice {
    pub heading: String,
    pub message: String,
    since: Instant,
    /// How far it has come out: 0 above the screen, 1 in its place.
    drop: Glide,
    leaving: bool,
}

impl Notice {
    /// A new notice; one still on screen (`was`) is taken over from where it is.
    pub fn new(heading: impl Into<String>, message: impl Into<String>, was: Option<Notice>) -> Self {
        let now = Instant::now();
        let mut drop = was.map_or(Glide::at(0.0), |n| n.drop);
        drop.to(1.0, true, 0.0, now);
        Self { heading: heading.into(), message: message.into(), since: now, drop, leaving: false }
    }

    /// Its top now (logical px).
    pub fn top(&self) -> f32 {
        parts::NOTICE_TOP - (1.0 - self.drop.value) * (parts::NOTICE_TOP + parts::NOTICE_HIGH)
    }

    /// It is on its way in or out: a frame for each frame.
    pub fn moving(&self) -> bool {
        self.drop.moving()
    }

    /// It has gone back up.
    pub fn gone(&self) -> bool {
        self.leaving && !self.drop.moving()
    }

    /// One step of its time: true when it is to be drawn again.
    pub fn step(&mut self, now: Instant) -> bool {
        if !self.leaving && now.saturating_duration_since(self.since).as_millis() >= NOTICE_MS {
            self.leaving = true;
            self.drop.to(0.0, false, 0.0, now);
        }
        if self.drop.moving() {
            self.drop.advance(now);
            return true;
        }
        self.leaving
    }

    /// While it stands: how long until it leaves.
    pub fn due(&self, now: Instant) -> Option<std::time::Duration> {
        let leave = self.since + std::time::Duration::from_millis(NOTICE_MS as u64);
        (!self.leaving && !self.drop.moving()).then(|| leave.saturating_duration_since(now))
    }

    pub fn draw(&self, cv: &mut Canvas, f: &Typography) {
        parts::notice(cv, f, &self.heading, &self.message, None, false, self.top());
    }
}

/// A question before something that cannot be undone (fp-dialog, modal): over the scrim a
/// plate with the heading (title) and the message (label, ink-2), 24 above and below and 16
/// at the sides, then the answers as block keys 64 high and 2 apart, the committing one
/// first and Cancel last, nearest the thumb; 12 from the sides and from the foot. It rises
/// on the one movement of round 27 (spring::Glide, opening) and, answered or cancelled, falls
/// back on it (closing; fp-dialog is a sheet: `hide` glides it out). It is never dismissed by
/// the scrim.
pub struct Dialog {
    pub heading: String,
    pub message: String,
    pub yes: &'static str,
    pub tone: Tone,
    /// The key under the finger: 0 the answer, 1 Cancel.
    pub pressed: Option<usize>,
    /// How far each of its keys has gone down (the spring `press`).
    presses: parts::Presses,
    rise: RefCell<Glide>,
}

impl Dialog {
    pub fn new(heading: impl Into<String>, message: impl Into<String>, yes: &'static str, tone: Tone) -> Self {
        let mut rise = Glide::at(0.0);
        rise.to(1.0, true, 0.0, Instant::now());
        Self { heading: heading.into(), message: message.into(), yes, tone, pressed: None, presses: parts::Presses::default(), rise: RefCell::new(rise) }
    }

    /// It rises or falls, or one of its keys goes down or comes back.
    pub fn moving(&self) -> bool {
        self.rise.borrow().moving() | self.presses.moving()
    }

    /// Answered or cancelled: it falls back under the foot (the closing tau).
    pub fn close(&self) {
        self.rise.borrow_mut().to(0.0, false, 0.0, Instant::now());
    }

    /// It was closed and has gone.
    pub fn gone(&self) -> bool {
        let rise = self.rise.borrow();
        rise.target == 0.0 && !rise.moving()
    }

    fn plate_height(&self, f: &Typography) -> f32 {
        let lines = if self.message.is_empty() { 0 } else { parts::wrap(f, fp::t().label, &self.message, FULL - 2.0 * layout::PAD_LG).len() };
        let message = if lines == 0 { 0.0 } else { layout::STACK_SM + lines as f32 * fp::t().label.line };
        2.0 * space::S24 + fp::t().title.line + message
    }

    /// The plate's top and the tops of the two keys, where they rest.
    fn frames(&self, f: &Typography) -> (f32, [f32; 2]) {
        let key = size::CONTROL_LG;
        let cancel = H - HANDSET.safe_bottom - key;
        let yes = cancel - layout::SEAM_TIGHT - key;
        (yes - layout::SEAM_TIGHT - self.plate_height(f), [yes, cancel])
    }

    pub fn draw(&self, cv: &mut Canvas, f: &Typography) {
        let p = {
            let mut rise = self.rise.borrow_mut();
            rise.advance(Instant::now());
            rise.value.clamp(0.0, 1.0)
        };
        let g = fp::g();
        let scrim = g.scrim;
        cv.round_rect_alpha(cv.bounds(), 0.0, scrim, (scrim >> 24) as f32 / 255.0 * p.min(1.0));
        let (top, keys) = self.frames(f);
        let drop = (1.0 - p) * (H - top);
        let x = layout::MARGIN;
        let bx = fp::b();
        let plate = self.plate_height(f);
        fp::plate(cv, fp::bounds(x, top + drop, FULL, plate), bx.key);
        let left = x + layout::PAD_LG;
        let mut y = top + drop + space::S24;
        f.label(cv, fp::t().title, &f.fit(fp::t().title, &self.heading, FULL - 2.0 * layout::PAD_LG), left, y, bx.ink_1);
        y += fp::t().title.line + layout::STACK_SM;
        if !self.message.is_empty() {
            for line in parts::wrap(f, fp::t().label, &self.message, FULL - 2.0 * layout::PAD_LG) {
                f.label(cv, fp::t().label, &line, left, y, bx.ink_2);
                y += fp::t().label.line;
            }
        }
        for (i, (word, tone)) in [(self.yes, self.tone), ("Cancel", Tone::Key)].into_iter().enumerate() {
            let pressed = self.pressed == Some(i);
            let (fill, ink) = parts::key_tones(tone, pressed);
            // down and back on the spring `press`, the tone at once
            let travel = self.presses.travel(i as u64, pressed);
            let ky = keys[i] + drop;
            let h = size::CONTROL_LG;
            if let Some(fill) = fill {
                fp::plate(cv, fp::bounds(x + travel, ky + travel, FULL - 2.0 * travel, h - 2.0 * travel), fill);
            }
            // pressed, the word shrinks with the plate round its middle (parts::key)
            let k = (h - 2.0 * travel) / h;
            let base = fp::t().label;
            let style = fp::Style { size: base.size * k, line: base.line * k, ..base };
            f.label_mid(cv, style, word, x, x + FULL, ky + (h - style.line) / 2.0, ink);
        }
    }

    fn key_at(&self, f: &Typography, x: f32, y: f32) -> Option<usize> {
        let (_, keys) = self.frames(f);
        if !(layout::MARGIN..layout::MARGIN + FULL).contains(&x) {
            return None;
        }
        keys.iter().position(|&k| y >= k && y < k + size::CONTROL_LG)
    }

    /// A touch, in logical pixels. Some(true) when the answer was given, Some(false) when
    /// it was cancelled; the dialog is gone then.
    pub fn touch(&mut self, f: &Typography, kind: u16, x: f32, y: f32) -> Option<bool> {
        use violet::device::*;
        match kind {
            TOUCH_DOWN => {
                self.pressed = self.key_at(f, x, y);
                // it must be answered: a touch beside it is a warning (sheet.js, modal)
                if self.pressed.is_none() && y < self.frames(f).0 {
                    fp::feel::haptic("warning");
                }
            }
            TOUCH_MOVE => {
                if self.pressed.is_some() && self.key_at(f, x, y) != self.pressed {
                    self.pressed = None;
                }
            }
            TOUCH_UP => {
                let was = self.pressed.take();
                if was.is_some() && self.key_at(f, x, y) == was {
                    return Some(was == Some(0));
                }
            }
            _ => {}
        }
        None
    }
}

/// A key of the menu, for its spring (`parts::Presses`): the back key of a page, a key among a
/// page's parts, the key at the foot. Each by its page, so a key of the page left does not
/// lend its travel to the one in its place on the next (the back key of the page under it).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum PressKey {
    Back(Page),
    Part(Page, usize),
    Add,
}

pub struct Menu {
    /// The touch being handled was sampled at this time (`Event::t_us`): for the list's speed.
    pub stamp: u64,
    fonts: Typography,
    keys: Keyboard,
    pub search: String,
    pub typing: bool,
    /// The open pages, the first page at the bottom, each with how far it is scrolled.
    stack: Vec<(Page, f32)>,
    down: Option<Down>,
    /// A page was opened (true) or left (false): the next draw slides.
    slide: Option<bool>,
    /// Thumbs and knobs on their way, by the key of their setting.
    moving: RefCell<HashMap<&'static str, Motion>>,
    pressed: Option<(usize, usize)>,
    /// The finger that is down came down on the keyboard.
    on_keys: bool,
    /// The page's list: it follows the finger, is thrown, gives past its ends and springs
    /// back (fp::scroll, as every list on the phone).
    list: fp::scroll::Scroller,
    /// The film of the bar that hands an empty search to the agent (drawing is `&self`).
    offer: RefCell<parts::OfferClock>,
    /// The key at the foot, "Add a setting", is held.
    adding_pressed: bool,
    /// A question asked before something that cannot be undone, and what is done on yes.
    dialog: Option<(Dialog, Action)>,
    /// The dialog answered or cancelled, falling away, and what is done once it has gone
    /// (handset.js `confirm` resolves on the dialog's `close`).
    closing: Option<(Dialog, Option<Action>)>,
    /// What a dialog's answer asks for, now that the dialog has gone (`answered`).
    answered: Option<Action>,
    /// A notice from the top edge.
    notice: Option<Notice>,
    /// A busy lamp was drawn: it blinks, so frames are needed.
    blinking: Cell<bool>,
    /// The step a busy lamp was last drawn in: a frame is needed only when it steps.
    blink_drawn: Cell<bool>,
    /// The finger is on the back key.
    back_pressed: bool,
    /// How far each key that was touched has gone down: on the spring `press`, down under the
    /// finger and back after it (fp-button, gesture.js `pressable`), not in one frame.
    presses: parts::Presses,
    /// The application of the page Settings › Applications › one (its name).
    app: Option<String>,
    /// The steps of the bar under the finger, felt (slider.js).
    notches: fp::feel::Notches,
}

struct Down {
    x: f32,
    y: f32,
    dragged: bool,
    /// It came down on a bar (brightness, volume): which, and its share then. The bar is
    /// dragged by the finger's travel from there, not set to where the finger is (slider.js).
    slider: Option<(&'static str, f32)>,
    /// The slop taken out once the bar's drag was recognised (logical px).
    ox: Option<f32>,
    /// The list was moving: this touch caught it, and presses nothing.
    caught: bool,
    /// It came down on the key at the foot.
    foot: bool,
}

impl Menu {
    pub fn new() -> Self {
        Self {
            stamp: 0,
            fonts: Typography::load(),
            keys: Keyboard::with_action("search"),
            search: String::new(),
            typing: false,
            stack: vec![(Page::Root, 0.0)],
            down: None,
            slide: None,
            moving: RefCell::new(HashMap::new()),
            pressed: None,
            on_keys: false,
            list: fp::scroll::Scroller::new(1.0, 0.0),
            offer: RefCell::new(parts::OfferClock::default()),
            adding_pressed: false,
            dialog: None,
            closing: None,
            answered: None,
            notice: None,
            blinking: Cell::new(false),
            blink_drawn: Cell::new(false),
            back_pressed: false,
            presses: parts::Presses::default(),
            app: None,
            notches: fp::feel::Notches::default(),
        }
    }

    /// The application whose page is open (under the page in view or in view), by its name.
    pub fn app(&self) -> Option<String> {
        self.stack.iter().any(|(p, _)| *p == Page::App).then(|| self.app.clone()).flatten()
    }

    /// How far the keyboard is up, 0 to 1: it rises and falls (round 27: on the keyboard's
    /// own movement, violet::keyboard).
    fn kb_up(&self) -> f32 {
        if self.typing || self.keys.moving() { self.keys.up() } else { 0.0 }
    }

    /// A page was opened from search: the keyboard leaves with the first page as it slides
    /// away under the new one, rather than falling over the page that arrives.
    fn keys_go_with_the_page(&mut self) {
        self.typing = false;
        self.keys = Keyboard::with_action("search");
    }

    /// Search is left: the keyboard goes down.
    fn stop_typing(&mut self) {
        if self.typing {
            self.typing = false;
            self.keys.hide();
        }
    }

    /// A notice from the top edge, for a few seconds (os.notify).
    pub fn tell(&mut self, heading: impl Into<String>, message: impl Into<String>) {
        self.notice = Some(Notice::new(heading, message, self.notice.take()));
    }

    /// What a dialog's answer asks for, once the dialog has fallen away (once).
    pub fn answered(&mut self) -> Option<Action> {
        self.answered.take()
    }

    /// A page over the first: it can be drawn back from the left edge (nothing is asked).
    pub fn deep(&self) -> bool {
        self.stack.len() > 1 && self.dialog.is_none() && self.closing.is_none()
    }

    /// The finger that is down now draws the page back: nothing it touched is pressed.
    pub fn cancel_touch(&mut self) {
        self.pressed = None;
        self.down = None;
        self.back_pressed = false;
        self.adding_pressed = false;
        // the page the finger now carries was drawn with its keys at rest (`draw_unpressed`):
        // they are at rest, not springing up again when the page is drawn anew
        self.presses.clear();
    }

    /// Draw the page in view as it will look once a drag from the edge takes the press away
    /// (drawn on the touch-down in the strip, before the finger has moved).
    pub fn draw_unpressed(&mut self, cv: &mut Canvas, st: &Status, old: &Fonts) {
        let kept = (self.pressed.take(), std::mem::take(&mut self.back_pressed), std::mem::take(&mut self.adding_pressed));
        self.draw(cv, st, old);
        (self.pressed, self.back_pressed, self.adding_pressed) = kept;
    }

    /// Draw the page under the one in view, as it stands (for the drag back from the edge).
    pub fn draw_under(&mut self, cv: &mut Canvas, st: &Status, old: &Fonts) {
        if let Some(top) = self.stack.pop() {
            // (a press on the page in view is no press on the page under it)
            self.draw_unpressed(cv, st, old);
            self.stack.push(top);
        }
    }

    /// The page in view is Phone Link: its states change by the second.
    pub fn on_link(&self) -> bool {
        self.page() == Page::Link
    }

    /// A search on the first page that found nothing: the list offers the agent, and a key at
    /// the foot says it too (Settings has no key of its own there).
    fn adding(&self, st: &Status) -> bool {
        self.page() == Page::Root && matches!(self.parts(st).as_slice(), [Part::Offer])
    }

    /// The key at the foot, "Add a setting": the rule of every key at the foot, a module high
    /// at rest, a control high and 8 above the keyboard while it is up. Its top and height.
    fn add_key(&self) -> (f32, f32) {
        let up = self.kb_up();
        let h = violet::keyboard::key_height(fp::look().key, up);
        (H - violet::keyboard::HEIGHT * up - violet::keyboard::foot(up) - h, h)
    }

    /// The window the page's list scrolls in, and how far it scrolls at most.
    fn range(&self, st: &Status) -> (f32, f32) {
        let (top, bottom) = self.window(st);
        let list = self.parts(st);
        let (_, height) = self.place(&list);
        (bottom - top, (height - (bottom - top)).max(0.0))
    }

    pub fn reset(&mut self) {
        self.search.clear();
        self.typing = false;
        self.pressed = None;
        self.down = None;
        self.adding_pressed = false;
        // (the menu is seen anew: a key held as it went is at rest)
        self.presses.clear();
        self.dialog = None;
        // a dialog still falling away: what it was answered with is done all the same
        if let Some((_, then)) = self.closing.take() {
            self.answered = then.or(self.answered.take());
        }
    }

    /// Open a page by its name, for the tests that draw the reference's scenes.
    #[cfg(test)]
    pub fn open(&mut self, name: &str) {
        if let Some(at) = PAGES.into_iter().find(|p| format!("{p:?}").eq_ignore_ascii_case(name)) {
            self.stack.push((at, 0.0));
        }
    }

    /// How far a key of the menu stands down now, held or not (on the spring `press`).
    fn travel(&self, key: PressKey, held: bool) -> f32 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        key.hash(&mut h);
        self.presses.travel(h.finish(), held)
    }

    pub fn animating(&self) -> bool {
        self.presses.moving()
            || self.moving.borrow().values().any(Motion::moving)
            || self.keys.moving()
            || self.list.moving()
            || self.offer.borrow().playing()
            || self.dialog.as_ref().is_some_and(|(d, _)| d.moving())
            || self.closing.is_some()
            || self.notice.as_ref().is_some_and(Notice::moving)
    }

    /// The keyboard's own time: delete repeats while held, the letter above the finger goes.
    /// True when the screen needs drawing; `wait` says how long it may sleep at most.
    pub fn tick(&mut self) -> bool {
        let now = Instant::now();
        // a notice comes and goes on the glide; while it stands nothing is drawn for it
        let mut noticed = self.notice.as_mut().is_some_and(|n| n.step(now));
        if self.notice.as_ref().is_some_and(Notice::gone) {
            self.notice = None;
            noticed = true;
        }
        // a dialog that has fallen away: what its answer asks for is done now
        if self.closing.as_ref().is_some_and(|(d, _)| d.gone()) {
            if let Some((_, then)) = self.closing.take() {
                self.answered = then;
            }
            noticed = true;
        }
        // a busy lamp steps twice a second: one frame then, none between
        let blinked = self.blinking.get() && blink_lit() != self.blink_drawn.get();
        let thrown = self.list.moving();
        if thrown {
            self.list.step(Instant::now());
            let at = self.list.offset();
            if let Some(page) = self.stack.last_mut() {
                page.1 = at;
            }
        }
        let rising = self.keys.moving();
        if rising {
            self.keys.advance(Instant::now());
        }
        if !self.typing {
            return thrown || rising || blinked || noticed;
        }
        let (keys, redraw) = self.keys.tick();
        let typed = !keys.is_empty();
        for key in keys {
            self.key(key);
        }
        typed || redraw || rising || blinked || noticed
    }

    pub fn wait(&self) -> Option<std::time::Duration> {
        let keys = self.keys.next_tick().filter(|_| self.typing).map(|at| at.saturating_duration_since(Instant::now()));
        let blink = self.blinking.get().then(blink_due);
        let notice = self.notice.as_ref().and_then(|n| n.due(Instant::now()));
        [keys, blink, notice].into_iter().flatten().min()
    }

    /// True once after a page was opened, false once after one was left.
    pub fn take_slide(&mut self) -> Option<bool> {
        self.slide.take()
    }

    fn page(&self) -> Page {
        self.stack.last().map_or(Page::Root, |(p, _)| *p)
    }

    fn scroll(&self) -> f32 {
        self.stack.last().map_or(0.0, |(_, s)| *s)
    }

    /// Where the window of rows begins and ends.
    fn window(&self, st: &Status) -> (f32, f32) {
        let (top, foot) = self.bare_window();
        if self.adding(st) {
            return (top, self.add_key().0 - layout::SEAM);
        }
        (top, foot)
    }

    fn bare_window(&self) -> (f32, f32) {
        let root = self.page() == Page::Root;
        // the head (Round 23): the title, 8, the search field, 16; on a page the title, 16
        let top = parts::head_foot(!root, if root { size::CONTROL_MD } else { 0.0 });
        let rest = H - fp::tokens::device::HANDSET.safe_bottom;
        let foot = rest + (violet::keyboard::TOP as f32 / fp::SCALE - rest) * self.kb_up();
        (top, foot)
    }

    fn parts(&self, st: &Status) -> Vec<Part> {
        let query = self.search.trim().to_lowercase();
        if self.page() == Page::Root && !query.is_empty() {
            let rows: Vec<(Row, Act)> = names(st)
                .into_iter()
                .filter(|(name, _)| name.to_lowercase().contains(&query))
                .take(12)
                .map(|(name, at)| {
                    let value = if name == title(at) { String::new() } else { title(at).to_string() };
                    (Row::new(name).value(value).trail(Trail::Chevron), Act::Open(at))
                })
                .collect();
            return if rows.is_empty() { vec![Part::Offer] } else { vec![self::rows(None, rows)] };
        }
        page(self.page(), st)
    }

    fn height(&self, part: &Part) -> f32 {
        let f = &self.fonts;
        let labelled = |inner: f32| parts::caption_style().line + LABEL_GAP + inner;
        match part {
            Part::Rows { label, rows, .. } => {
                let rows: Vec<Row> = rows.iter().map(|(r, _)| r.clone()).collect();
                label.map_or(0.0, |_| fp::t().caption.line + LABEL_GAP) + parts::list_height(f, &rows, FULL)
            }
            Part::Code { .. } => labelled(code_height()),
            Part::Readout { big, bar, tag, .. } => {
                let style = if *big == Big::Xl { fp::t().readout_xl } else { fp::t().readout_lg };
                style.line + space::S4 + parts::caption_style().line + bar.map_or(0.0, |_| layout::STACK_MD + BAR) + tag.map_or(0.0, |_| space::S12 + TAG)
            }
            Part::Empty(_) => fp::t().readout_sm.line,
            Part::Key { .. } => fp::look().key,
            Part::Seg { caption, .. } => labelled(size::CONTROL_MD) + caption.map_or(0.0, |c| LABEL_GAP + parts::note_height(f, c, FULL)),
            Part::Choice { caption, .. } => labelled(size::CONTROL_MD) + LABEL_GAP + parts::note_height(f, caption, FULL),
            Part::Ramp { .. } => labelled(2.0 * ramp_cell() + layout::SEAM),
            Part::Presets { .. } => {
                let count = fp::look().settings.presets().len();
                let rows = count.div_ceil(CHIP_COLS) as f32;
                labelled(rows * (chip_size().1 + space::S8 + fp::t().caption.line) + (rows - 1.0) * space::S16)
            }
            Part::Themes { .. } => labelled(THEMES.len() as f32 * fp::look().row),
            Part::Slider { .. } => size::CONTROL_LG,
            Part::Note(text) => parts::note_height(f, text, FULL),
            Part::Offer => parts::offer_height(),
        }
    }

    /// The top of every part, in the page's own coordinates, and the page's whole height.
    fn place(&self, list: &[Part]) -> (Vec<f32>, f32) {
        let mut tops = Vec::with_capacity(list.len());
        let mut y = 0.0;
        for (i, part) in list.iter().enumerate() {
            if i > 0 {
                y += GAP;
            }
            tops.push(y);
            y += self.height(part);
        }
        (tops, y + space::S32)
    }

    fn seg_at(&self, key: &'static str, chosen: usize) -> f32 {
        let mut moving = self.moving.borrow_mut();
        let m = moving.entry(key).or_insert_with(|| Motion::at(chosen as f32));
        m.aim(chosen as f32);
        m.advance(Instant::now(), &spring::SNAP, 0.002);
        m.value
    }

    pub fn draw(&self, cv: &mut Canvas, st: &Status, old: &Fonts) {
        let f = &self.fonts;
        let look = fp::look();
        let s = &look.settings;
        if self.pressed.is_none() && !self.back_pressed && !self.adding_pressed {
            // a key let go on a page that has gone (its back key, a large key) comes back there
            // too, so it is not still down when that page is seen again
            self.presses.let_go();
        }
        parts::ground(cv);
        let root = self.page() == Page::Root;
        if !root {
            parts::back_moving(cv, self.back_pressed, self.travel(PressKey::Back(self.page()), self.back_pressed));
        }
        let mut blinking = false;
        parts::title(cv, f, &heading(self.page(), st), !root);
        if root {
            parts::search(cv, f, layout::MARGIN, parts::head_follows(false), FULL, "Search settings", &self.search, self.typing);
        }
        let (top, bottom) = self.window(st);
        let x = layout::MARGIN;
        let list = self.parts(st);
        let (tops, _) = self.place(&list);
        let clip = cv.clip();
        cv.set_clip(clip.intersect(fp::bounds(x, top, FULL, bottom - top)));
        for (n, (part, at)) in list.iter().zip(&tops).enumerate() {
            let y = top + at - self.scroll();
            if y > bottom || y + self.height(part) < top {
                continue;
            }
            match part {
                Part::Rows { label, rows, lamps } => {
                    let mut y = y;
                    if let Some(label) = label {
                        f.label(cv, fp::t().caption, label, x + layout::PAD, y, fp::g().ink_2);
                        y += fp::t().caption.line + LABEL_GAP;
                    }
                    // a switch glides to where its setting now stands
                    let rows: Vec<Row> = rows
                        .iter()
                        .map(|(r, act)| match act {
                            Act::Shield(to) => r.clone().trail(Trail::Switch(self.seg_at("shield", !*to as usize))),
                            Act::Relay(to) => r.clone().trail(Trail::Switch(self.seg_at("relay", !*to as usize))),
                            Act::May(k, to) => r.clone().trail(Trail::Switch(self.seg_at(MAY_KEYS[*k], !*to as usize))),
                            _ => r.clone(),
                        })
                        .map(|r| fit_value(f, r))
                        .collect();
                    let row_tops = parts::list(cv, f, x, y, FULL, &rows, self.pressed.filter(|(p, _)| *p == n).map(|(_, r)| r));
                    for (i, lamp) in lamps.iter().enumerate() {
                        row_lamp(cv, x, FULL, row_tops[i], row_tops[i + 1] - row_tops[i], *lamp);
                        blinking |= *lamp == Lamp::Busy;
                    }
                }
                Part::Code { label, code } => {
                    let y = y + parts::note(cv, f, label, x, y, FULL) + LABEL_GAP;
                    let bx = fp::b();
                    fp::plate(cv, fp::bounds(x, y, FULL, code_height()), bx.key);
                    let style = fp::t().title;
                    let mut gx = x + layout::PAD_LG;
                    let groups: Vec<String> = code.as_bytes().chunks(4).map(|g| String::from_utf8_lossy(g).into_owned()).collect();
                    let groups = if groups.len() == 3 { groups } else { vec!["\u{2014}".to_string()] };
                    for group in groups {
                        f.label(cv, style, &group, gx, y + layout::PAD, bx.ink_1);
                        gx += f.width(style, &group) + space::S16;
                    }
                }
                Part::Readout { big, value, muted, unit, caption, bar, tag } => {
                    let g = fp::g();
                    let style = if *big == Big::Xl { fp::t().readout_xl } else { fp::t().readout_lg };
                    let vx = x + layout::PAD;
                    f.label(cv, style, value, vx, y, if *muted { g.ink_3 } else { g.ink_1 });
                    if !unit.is_empty() {
                        // the unit shares the figure's baseline (as parts::slider sets it)
                        let body = fp::t().body;
                        let unit_top = y + (style.line - body.line) / 2.0 + (style.size - body.size) * 0.36;
                        f.label(cv, body, unit, vx + f.width(style, value) + space::S2, unit_top, g.ink_3);
                    }
                    let mut yy = y + style.line + space::S4;
                    f.label(cv, parts::caption_style(), &caption.to_lowercase(), vx, yy, g.ink_2);
                    yy += parts::caption_style().line;
                    let wide = FULL - 2.0 * layout::PAD;
                    if let Some(share) = bar {
                        yy += layout::STACK_MD;
                        let trough = fp::bounds(vx, yy, wide, BAR);
                        fp::inner(cv, trough, parts::well(false));
                        let c = cv.clip();
                        cv.set_clip(c.intersect(fp::bounds(vx, yy, wide * share.clamp(0.0, 1.0), BAR)));
                        fp::inner(cv, trough, fp::b().level);
                        cv.set_clip(c);
                    }
                    if let Some((lamp, word)) = tag {
                        yy += space::S12;
                        let micro = fp::t().micro;
                        let w = space::S8 + size::LAMP_SM + space::S4 + f.width(micro, word) + space::S8;
                        fp::inner(cv, fp::bounds(vx, yy, w, TAG), parts::well(false));
                        if let Some(tone) = lamp_tone(*lamp) {
                            parts::lamp(cv, vx + space::S8 + size::LAMP_SM / 2.0, yy + TAG / 2.0, size::LAMP_SM, tone);
                        }
                        f.label(cv, micro, word, vx + space::S8 + size::LAMP_SM + space::S4, yy + (TAG - micro.line) / 2.0, fp::b().ink_1);
                    }
                }
                Part::Empty(text) => {
                    f.label(cv, fp::t().readout_sm, text, x + layout::PAD, y, fp::g().ink_1);
                }
                Part::Key { word, glyph, tone, .. } => {
                    let held = self.pressed == Some((n, 0));
                    parts::large_key_moving(cv, f, (x, y, FULL, fp::look().key), word, glyph, *tone, held, self.travel(PressKey::Part(self.page(), n), held));
                }
                Part::Seg { key, label, options, caption } => {
                    let chosen = options.iter().position(|o| *o == s.get(key)).unwrap_or(0);
                    let mut y = y + parts::note(cv, f, label, x, y, FULL) + LABEL_GAP;
                    parts::segmented(cv, f, x, y, FULL, options, self.seg_at(key, chosen), chosen, false);
                    y += size::CONTROL_MD + LABEL_GAP;
                    if let Some(caption) = caption {
                        parts::note(cv, f, caption, x, y, FULL);
                    }
                }
                Part::Choice { id, label, options, chosen, caption } => {
                    let mut y = y + parts::note(cv, f, label, x, y, FULL) + LABEL_GAP;
                    parts::segmented(cv, f, x, y, FULL, options, self.seg_at(id, *chosen), *chosen, false);
                    y += size::CONTROL_MD + LABEL_GAP;
                    parts::note(cv, f, caption, x, y, FULL);
                }
                Part::Ramp { key, label } => {
                    let y = y + parts::note(cv, f, label, x, y, FULL) + LABEL_GAP;
                    let chosen = if *key == "ground" { s.ground } else { s.boxes };
                    let cell = ramp_cell();
                    for i in 0..=RAMP.len() {
                        let (cx, cy) = (x + (i % RAMP_COLS) as f32 * (cell + layout::SEAM), y + (i / RAMP_COLS) as f32 * (cell + layout::SEAM));
                        // the first field is the theme's own; then one field a step
                        let (fill, ink) = match i {
                            0 => (look.ground.key, look.ground.ink_2),
                            i => (look.theme.stone[i - 1], look.theme.stone[if i > 7 { 0 } else { 11 }]),
                        };
                        let field = fp::bounds(cx, cy, cell, cell);
                        fp::inner(cv, field, fill);
                        outline(cv, field, look.corner.inner, look.ground.line);
                        if i == 0 {
                            f.label_mid(cv, fp::t().fine, "auto", cx, cx + cell, cy + (cell - fp::t().fine.line) / 2.0, ink);
                        }
                        if chosen == i.checked_sub(1) {
                            parts::lamp(cv, cx + cell / 2.0, cy + cell - space::S4 - space::S2, space::S4, ink);
                        }
                    }
                }
                Part::Presets { label } => {
                    let y = y + parts::note(cv, f, label, x, y, FULL) + LABEL_GAP;
                    let (w, h) = chip_size();
                    let presets = s.presets();
                    let worn = presets.iter().position(|p| s.wears(p));
                    for (i, p) in presets.iter().enumerate() {
                        let (cx, cy) = (
                            x + layout::PAD + (i % CHIP_COLS) as f32 * (w + layout::SEAM),
                            y + (i / CHIP_COLS) as f32 * (h + space::S8 + fp::t().caption.line + space::S16),
                        );
                        // a preset as a small picture of itself: its ground, and a box on it
                        let theme = p.theme.map_or(look.theme, |t| &THEMES[t]);
                        let dark = p.ground.map_or(look.dark && s.ground.is_none() || s.dark_appearance(), |g| look::is_dark(theme, g));
                        let roles = if dark { &theme.dark } else { &theme.light };
                        let chip = fp::bounds(cx, cy, w, h);
                        fp::tile(cv, chip, p.ground.map_or(roles.chassis, |g| theme.stone[g]));
                        outline(cv, chip, look.corner.plate, roles.line);
                        let (bw, bh) = (w * 0.54, h * 0.46);
                        fp::inner(cv, fp::bounds(cx + (w - bw) / 2.0, cy + (h - bh) / 2.0, bw, bh), p.boxes.map_or(roles.key, |b| theme.stone[b]));
                        let on = worn == Some(i);
                        let ink = if on { look.ground.ink_1 } else { look.ground.ink_2 };
                        let mut tx = cx + space::S4;
                        let ty = cy + h + space::S8;
                        if on {
                            parts::lamp(cv, tx + space::S2, ty + fp::t().caption.line / 2.0, space::S4, ink);
                            tx += space::S4 + space::S4;
                        }
                        f.label(cv, parts::caption_style(), &f.fit(parts::caption_style(), &p.name, w - (tx - cx)), tx, ty, ink);
                    }
                }
                Part::Themes { label } => {
                    let y = y + parts::note(cv, f, label, x, y, FULL) + LABEL_GAP;
                    let rows: Vec<Row> = THEMES.iter().map(|t| Row::new(capital(t.name)).trail(Trail::Check(false))).collect();
                    let tops = parts::list(cv, f, x, y, FULL, &rows, self.pressed.filter(|(p, _)| *p == n).map(|(_, r)| r));
                    for (i, theme) in THEMES.iter().enumerate() {
                        let roles = if look.dark { &theme.dark } else { &theme.light };
                        let row = look.row;
                        let right = x + FULL - layout::PAD_LG;
                        if i == s.theme {
                            fp::icon(cv, "check", right - size::ICON_SM, tops[i] + (row - size::ICON_SM) / 2.0, size::ICON_SM, look.boxes.ink_3);
                        }
                        let swatches = [roles.chassis, roles.strong, roles.accent, roles.active, roles.fault];
                        let left = right - size::ICON_SM - space::S12 - (swatches.len() as f32 * space::S12 + (swatches.len() - 1) as f32 * space::S2);
                        for (k, tone) in swatches.into_iter().enumerate() {
                            fp::inner(cv, fp::bounds(left + k as f32 * (space::S12 + space::S2), tops[i] + (row - space::S12) / 2.0, space::S12, space::S12), tone);
                        }
                    }
                }
                Part::Slider { key, glyph } => {
                    let share = slider_share(key, st);
                    let value = ((share * 100.0).round() as u32).to_string();
                    let (shown, shift) = self.bar_at(key, share);
                    parts::slider(cv, f, x + shift, y, FULL, shown, &value, "%", glyph);
                }
                Part::Note(text) => {
                    parts::note(cv, f, text, x, y, FULL);
                }
                Part::Offer => {
                    let mut clock = self.offer.borrow_mut();
                    clock.track(Some(self.search.trim()));
                    parts::offer(cv, f, x, y, FULL, "Add", self.search.trim(), clock.frame(), false, self.pressed == Some((n, 0)));
                }
            }
        }
        if !list.iter().any(|p| matches!(p, Part::Offer)) {
            self.offer.borrow_mut().track(None);
        }
        cv.set_clip(clip);
        self.blinking.set(blinking);
        self.blink_drawn.set(blink_lit());
        // round 27: what scrolls is cut by the window's round corners and nothing else (no
        // blurred edge inside an application)
        parts::round_window(cv, x, top, FULL, bottom - top);
        if self.adding(st) {
            // the key at the foot says it too, over the keyboard while it is up
            let (ky, kh) = self.add_key();
            parts::large_key_moving(cv, f, (layout::MARGIN, ky, FULL, kh), "Add a setting", "plus", Tone::Accent, self.adding_pressed, self.travel(PressKey::Add, self.adding_pressed));
        }
        if self.typing || self.keys.moving() {
            self.keys.draw(cv, old)
        } else {
            fp::home_indicator(cv)
        }
        if let Some(d) = self.dialog.as_ref().map(|(d, _)| d).or(self.closing.as_ref().map(|(d, _)| d)) {
            d.draw(cv, f);
        }
        if let Some(n) = &self.notice {
            n.draw(cv, f);
        }
    }

    pub fn key(&mut self, key: Key) {
        if key == Key::Go {
            self.stop_typing()
        } else {
            self.keys.press(key, &mut self.search, 128);
        }
        if let Some(top) = self.stack.last_mut() {
            top.1 = 0.0;
        }
    }

    /// What is under a point of the window: the part, a row or field of it, and what it does.
    fn hit(&self, st: &Status, x: f32, y: f32) -> Option<(usize, usize, Act)> {
        let (top, bottom) = self.window(st);
        if y < top || y >= bottom || !(layout::MARGIN..layout::MARGIN + FULL).contains(&x) {
            return None;
        }
        let s = &fp::look().settings;
        let f = &self.fonts;
        let list = self.parts(st);
        let (tops, _) = self.place(&list);
        let cy = y - top + self.scroll();
        for (n, (part, at)) in list.iter().zip(&tops).enumerate() {
            if cy < *at || cy >= at + self.height(part) {
                continue;
            }
            let inner = cy - at;
            let under_label = inner - parts::caption_style().line - LABEL_GAP;
            return match part {
                Part::Rows { label, rows, .. } => {
                    let mut edge = label.map_or(0.0, |_| fp::t().caption.line + LABEL_GAP);
                    for (i, (row, act)) in rows.iter().enumerate() {
                        let h = row.height(f, FULL);
                        if inner >= edge && inner < edge + h {
                            return (*act != Act::None).then(|| (n, i, act.clone()));
                        }
                        edge += h;
                    }
                    None
                }
                Part::Seg { key, options, .. } => (0.0..size::CONTROL_MD).contains(&under_label).then(|| {
                    let i = parts::segment_at(x, layout::MARGIN, FULL, options.len());
                    (n, i, Act::Set(key, options[i].to_string()))
                }),
                Part::Choice { id, options, .. } => (0.0..size::CONTROL_MD).contains(&under_label).then(|| {
                    let i = parts::segment_at(x, layout::MARGIN, FULL, options.len());
                    (n, i, Act::Choose(id, i))
                }),
                Part::Ramp { key, .. } => {
                    let pitch = ramp_cell() + layout::SEAM;
                    let (col, row) = (((x - layout::MARGIN) / pitch) as usize, (under_label / pitch).max(0.0) as usize);
                    let i = row * RAMP_COLS + col.min(RAMP_COLS - 1);
                    (under_label >= 0.0 && i <= RAMP.len()).then(|| (n, i, Act::Set(key, if i == 0 { "theme".into() } else { RAMP[i - 1].into() })))
                }
                Part::Presets { .. } => {
                    let (w, h) = chip_size();
                    let col = ((x - layout::MARGIN - layout::PAD) / (w + layout::SEAM)).max(0.0) as usize;
                    let row = (under_label / (h + space::S8 + fp::t().caption.line + space::S16)).max(0.0) as usize;
                    let i = row * CHIP_COLS + col.min(CHIP_COLS - 1);
                    (under_label >= 0.0 && i < s.presets().len()).then_some((n, i, Act::UsePreset(i)))
                }
                Part::Themes { .. } => {
                    let i = (under_label / fp::look().row).max(0.0) as usize;
                    (under_label >= 0.0 && i < THEMES.len()).then(|| (n, i, Act::Set("theme", THEMES[i].name.into())))
                }
                Part::Offer => Some((n, 0, Act::Ask)),
                Part::Key { act, .. } => Some((n, 0, act.clone())),
                Part::Slider { .. } | Part::Note(_) | Part::Code { .. } | Part::Readout { .. } | Part::Empty(_) => None,
            };
        }
        None
    }

    fn slider_under(&self, st: &Status, y: f32) -> Option<&'static str> {
        let (top, _) = self.window(st);
        let list = self.parts(st);
        let (tops, _) = self.place(&list);
        let cy = y - top + self.scroll();
        list.iter().zip(&tops).find_map(|(part, at)| match part {
            Part::Slider { key, .. } if cy >= *at && cy < at + size::CONTROL_LG => Some(*key),
            _ => None,
        })
    }

    /// Leave the page in view. False on the first page: there is nothing to go back to.
    pub fn back(&mut self) -> bool {
        if self.stack.len() > 1 {
            self.stack.pop();
            self.list.set(self.scroll());
            self.slide = Some(false);
            return true;
        }
        false
    }

    pub fn touch(&mut self, st: &Status, kind: u16, x: i32, y: i32) -> Option<Action> {
        use violet::device::*;
        // a touch that begins on the keyboard is the keyboard's until it lifts
        if self.typing && (self.on_keys || (kind == TOUCH_DOWN && y >= violet::keyboard::TOP)) {
            self.on_keys = kind != TOUCH_UP;
            for key in self.keys.touch(kind, x, y, &self.search.clone()) {
                self.key(key);
            }
            return None;
        }
        let (x, y) = (x as f32 / fp::SCALE, y as f32 / fp::SCALE);
        // a dialog is answered before anything else is touched
        if let Some((dialog, _)) = self.dialog.as_mut() {
            let answer = dialog.touch(&self.fonts, kind, x, y)?;
            let (dialog, then) = self.dialog.take()?;
            // it falls away first; what the answer asks for is done once it has gone
            dialog.close();
            self.closing = Some((dialog, answer.then_some(then)));
            return None;
        }
        // (while it falls away the scrim is still there: nothing under it is touched)
        if self.closing.is_some() {
            return None;
        }
        if self.page() != Page::Root {
            self.back_pressed = match kind {
                TOUCH_DOWN => {
                    // the back key is square: felt as it goes down
                    let on = parts::back_hit(x, y);
                    if on {
                        fp::feel::haptic("press");
                    }
                    on
                }
                TOUCH_MOVE => self.back_pressed && parts::back_hit(x, y),
                _ => false,
            };
        }
        let (top, bottom) = self.window(st);
        if kind == TOUCH_DOWN && self.adding(st) {
            // the key at the foot, "Add a setting": a key, never the list's
            let (ky, kh) = self.add_key();
            if (layout::MARGIN..layout::MARGIN + FULL).contains(&x) && y >= ky && y < ky + kh {
                self.adding_pressed = true;
                // "Add a setting" is an accent key: felt as it goes down
                fp::feel::haptic("press");
                self.down = Some(Down { x, y, dragged: false, slider: None, ox: None, caught: false, foot: true });
                return None;
            }
        }
        if kind == TOUCH_DOWN {
            let slider = if y >= top { self.slider_under(st, y).map(|key| (key, slider_share(key, st))) } else { None };
            let (view, most) = self.range(st);
            self.list.resize(view, most);
            if !self.list.moving() {
                self.list.set(self.scroll());
            }
            // (on a bar too: a vertical move that starts there is the list's)
            let caught = y >= top && self.list.down(y, fp::scroll::stamp(self.stamp, Instant::now()), Instant::now());
            self.down = Some(Down { x, y, dragged: false, slider: slider.filter(|_| !caught), ox: None, caught, foot: false });
            if caught {
                self.pressed = None;
                return None;
            }
            // (a choice, a switch: what changes is the choice itself, not the row)
            self.pressed = self
                .hit(st, x, y)
                .filter(|(_, _, act)| !matches!(act, Act::Set(..) | Act::UsePreset(_) | Act::City(_) | Act::Shield(_) | Act::Relay(_) | Act::May(..) | Act::Choose(..)))
                .map(|(n, i, _)| (n, i));
            // a strong or accent key is felt as it goes down (fp-button)
            if let Some((n, _)) = self.pressed {
                if matches!(self.parts(st).get(n), Some(Part::Key { tone: Tone::Strong | Tone::Accent, .. })) {
                    fp::feel::haptic("press");
                }
            }
            // a bar changes nothing as the finger comes down: a drag moves it from where it
            // is, a tap sets it there (slider.js)
            if let Some((_, share)) = slider {
                self.notches.start(share);
            }
            return None;
        }
        let Some(down) = self.down.as_mut() else { return None };
        if down.foot {
            let away = (x - down.x).hypot(y - down.y) > fp::tokens::press::CANCEL_DISTANCE;
            if kind == TOUCH_MOVE {
                self.adding_pressed &= !away;
                return None;
            }
            if kind == TOUCH_UP {
                self.down = None;
                let (ky, kh) = self.add_key();
                let inside = (layout::MARGIN..layout::MARGIN + FULL).contains(&x) && y >= ky && y < ky + kh;
                if std::mem::take(&mut self.adding_pressed) && inside {
                    self.stop_typing();
                    let _ = fp::ask_agent(&format!("Add a setting: {}", self.search.trim()));
                }
            }
            return None;
        }
        if let Some((key, start)) = down.slider {
            use fp::tokens::gesture::SLOP;
            let (dx, dy) = (x - down.x, y - down.y);
            if down.ox.is_none() && kind == TOUCH_MOVE {
                if dx.hypot(dy) <= SLOP {
                    return None;
                }
                if dy.abs() > dx.abs() {
                    // up or down: the list scrolls, the bar is let be
                    down.slider = None;
                    down.dragged = true;
                    if down.y >= top {
                        self.list.moved(y, fp::scroll::stamp(self.stamp, Instant::now()));
                        let at = self.list.offset();
                        if let Some(page) = self.stack.last_mut() {
                            page.1 = at;
                        }
                    }
                    return None;
                }
                // the slop is taken out, so the bar does not jump as the drag starts
                down.ox = Some(dx.signum() * SLOP);
            }
            return match (kind, down.ox) {
                (TOUCH_MOVE, Some(ox)) => {
                    // the finger's travel over the bar's width; past an end it gives a little
                    let raw = start + (dx - ox) / FULL;
                    let over = if raw < 0.0 { raw } else if raw > 1.0 { raw - 1.0 } else { 0.0 };
                    self.shift(key).set(rubberband(over * FULL, FULL) / 10.0);
                    self.set_share(key, raw.clamp(0.0, 1.0))
                }
                (TOUCH_UP, Some(_)) => {
                    self.down = None;
                    self.shift(key).to(0.0, 0.0);
                    None
                }
                (TOUCH_UP, None) => {
                    // a tap: the bar is set there, and its fill goes there on `snap`
                    self.down = None;
                    let _ = start;
                    self.set_share(key, ((x - layout::MARGIN) / FULL).clamp(0.0, 1.0))
                }
                _ => None,
            };
        }
        if kind == TOUCH_MOVE {
            // the system's slop (10) before the list takes the finger: half of it cancelled a
            // tap after about a millimetre of a thumb's natural roll
            if !down.dragged && (y - down.y).abs() > fp::tokens::gesture::SLOP {
                down.dragged = true;
            }
            if down.dragged {
                self.pressed = None;
            }
            let (dragged, began) = (down.dragged, down.y);
            let _ = bottom;
            if dragged && began >= top {
                self.list.moved(y, fp::scroll::stamp(self.stamp, Instant::now()));
                let at = self.list.offset();
                if let Some(page) = self.stack.last_mut() {
                    page.1 = at;
                }
            }
            return None;
        }
        if kind != TOUCH_UP {
            return None;
        }
        let down = self.down.take()?;
        self.pressed = None;
        if down.dragged && down.y >= top {
            // let go: the list goes on, or springs back from past an end
            self.list.up(fp::scroll::stamp(self.stamp, Instant::now()), Instant::now());
            return None;
        }
        if down.caught || down.dragged || (x - down.x).abs() > fp::tokens::gesture::SLOP {
            return None;
        }
        if self.page() != Page::Root && parts::back_hit(x, y) {
            self.back();
            return None;
        }
        if self.page() == Page::Root && y >= top - layout::STACK_MD - size::CONTROL_MD && y < top - layout::STACK_MD {
            if !self.search.is_empty() && parts::search_clear_hit(x, layout::MARGIN, FULL) {
                self.search.clear();
            }
            if !self.typing {
                // the keyboard rises from the bottom edge
                if !self.keys.moving() {
                    self.keys = Keyboard::with_action("search");
                }
                self.keys.show();
            }
            self.typing = true;
            return None;
        }
        let (n, i, act) = self.hit(st, x, y)?;
        self.stop_typing();
        if let Some(feel) = self.tap_feel(st, n, i, &act) {
            fp::feel::haptic(feel);
        }
        match act {
            Act::None => None,
            Act::Ask => {
                let _ = fp::ask_agent(&format!("Add a setting: {}", self.search.trim()));
                None
            }
            Act::Open(page) => {
                self.search.clear();
                self.stack.push((page, 0.0));
                self.list.set(0.0);
                self.slide = Some(true);
                self.keys_go_with_the_page();
                None
            }
            Act::System(section) => {
                self.keys_go_with_the_page();
                Some(Action::System(section))
            }
            Act::Set(key, value) => {
                if !(key == "look" && value == "your own") {
                    look::set(key, &value);
                }
                None
            }
            Act::UsePreset(i) => {
                if let Some(preset) = fp::look().settings.presets().get(i) {
                    look::use_preset(preset);
                }
                None
            }
            Act::SavePreset => {
                look::save_preset();
                None
            }
            Act::DropPreset(name) => {
                look::drop_preset(&name);
                None
            }
            Act::OpenAgent => Some(Action::OpenAgent),
            Act::Shield(on) => Some(Action::Shield(on)),
            Act::Relay(on) => Some(Action::Relay(on)),
            Act::NewCode => Some(Action::NewCode),
            Act::City(i) => Some(Action::City(i)),
            Act::Passcode(kind) => Some(Action::Passcode(kind)),
            Act::AskDelete(i) => {
                let a = st.installed.get(i)?;
                let ask = Dialog::new(format!("Delete {}?", a.title), format!("{}. It cannot be brought back; the agent can build it again.", kb(a.bytes)), "Delete", Tone::Fault);
                self.dialog = Some((ask, Action::Uninstall(vec![a.name.clone()])));
                None
            }
            Act::AskDeleteAll => {
                let all: Vec<String> = st.installed.iter().map(|a| a.name.clone()).collect();
                let ask = Dialog::new(format!("Delete all {} applications?", all.len()), "They cannot be brought back.", "Delete all", Tone::Fault);
                self.dialog = Some((ask, Action::Uninstall(all)));
                None
            }
            Act::AskPowerOff => {
                // (the design brings the power sheet here, held for three seconds; that sheet
                // is deferred, so until it is built the row asks as every irreversible step does)
                self.dialog = Some((Dialog::new("Power off?", "", "Power off", Tone::Fault), Action::PowerOff));
                None
            }
            Act::Build => {
                let _ = fp::ask_agent("Build an application");
                None
            }
            Act::OpenApp(i) => {
                let a = st.installed.get(i)?;
                self.app = Some(a.name.clone());
                // its switches stand where this application's answers are, not the last one's
                self.moving.borrow_mut().retain(|k, _| !k.starts_with("may:"));
                self.stack.push((Page::App, 0.0));
                self.list.set(0.0);
                self.slide = Some(true);
                Some(Action::App)
            }
            Act::May(k, allow) => Some(Action::May(self.app()?, pages::MAY[k].0, allow)),
            Act::Choose("shieldMode", i) => Some(Action::ShieldMode(i)),
            Act::Choose(..) => None,
            Act::Release(name) => Some(Action::Release(name)),
            Act::Lock => Some(Action::Lock),
            Act::TryAgent => {
                if violet::sys("get agent.ui").starts_with("1|") {
                    let seq = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
                    let _ = violet::sys(&format!("set agent.cmd settings{seq}:talk"));
                    None
                } else {
                    Some(Action::OpenAgent)
                }
            }
        }
    }

    /// What a touch on part `n` (its row or place `i`) that does `act` is felt as, at the
    /// moment it is let go: a switch thrown commits (and what it does with it: handset.js
    /// `may`, `release`); a new choice in a segmented control ticks, as does a new code;
    /// handing words to the agent presses.
    fn tap_feel(&self, st: &Status, n: usize, i: usize, act: &Act) -> Option<&'static str> {
        match act {
            Act::Shield(_) | Act::Relay(_) | Act::May(..) | Act::Release(_) => Some("commit"),
            Act::NewCode => Some("tick"),
            Act::Ask => Some("press"),
            Act::Set(..) | Act::Choose(..) => {
                let s = &fp::look().settings;
                let chosen = match self.parts(st).get(n)? {
                    Part::Seg { key, options, .. } => options.iter().position(|o| *o == s.get(key)).unwrap_or(0),
                    Part::Choice { chosen, .. } => *chosen,
                    _ => return None,
                };
                (chosen != i).then_some("tick")
            }
            _ => None,
        }
    }

    /// A bar's fill as it is drawn and how far it gives past an end (logical px), each on
    /// `snap` (slider.js `_shown`, `_shift`).
    fn shift(&self, key: &'static str) -> std::cell::RefMut<'_, Motion> {
        let name = if key == "brightness" { "shift:brightness" } else { "shift:volume" };
        std::cell::RefMut::map(self.moving.borrow_mut(), |m| m.entry(name).or_insert_with(|| Motion::at(0.0)))
    }

    /// The fill of a bar where it is drawn: one to one with a finger dragging it, else on
    /// `snap` toward its value (a tap, or a change made elsewhere); and how far it gives.
    fn bar_at(&self, key: &'static str, share: f32) -> (f32, f32) {
        let dragging = self.down.as_ref().is_some_and(|d| d.slider.is_some_and(|(k, _)| k == key) && d.ox.is_some());
        let (fill, shift) = if key == "brightness" { ("fill:brightness", "shift:brightness") } else { ("fill:volume", "shift:volume") };
        let mut moving = self.moving.borrow_mut();
        let now = Instant::now();
        let f = moving.entry(fill).or_insert_with(|| Motion::at(share));
        if dragging {
            f.set(share);
        } else {
            f.aim(share);
            f.advance(now, &spring::SNAP, 0.0005);
        }
        let shown = f.value;
        let s = moving.entry(shift).or_insert_with(|| Motion::at(0.0));
        s.advance(now, &spring::SNAP, 0.05);
        (shown, s.value)
    }

    /// The bar `key` set to `share` (0 to 1).
    fn set_share(&mut self, key: &'static str, share: f32) -> Option<Action> {
        // a step of the bar is felt, a firmer one at either end (slider.js)
        let steps = if key == "brightness" { 100.0 } else { 15.0 };
        self.notches.moved((share * steps).round() / steps);
        match key {
            "brightness" => Some(Action::Brightness((share * 100.0).round() as u8)),
            "volume" => {
                let _ = violet::sys(&format!("volume {}", (share * 15.0).round() as u32));
                Some(Action::Sound)
            }
            _ => None,
        }
    }
}

fn slider_share(key: &str, st: &Status) -> f32 {
    match key {
        "brightness" => st.brightness as f32 / 100.0,
        _ => st.volume.clamp(0, 15) as f32 / 15.0,
    }
}

/// The hairline the reference lays inside a colour field, so a field in the tone of what it
/// stands on can still be seen (`box-shadow: inset 0 0 0 1px var(--fp-line)`).
fn outline(cv: &mut Canvas, r: violet::Rect, radius: f32, line: u32) {
    let alpha = (line >> 24) as f32 / 255.0;
    let hair = fp::px(size::STROKE_HAIR).max(1);
    let k = fp::px(radius);
    if r.width() <= 2 * k || r.height() <= 2 * k {
        return;
    }
    for (x0, y0, x1, y1) in [(r.x0 + k, r.y0, r.x1 - k, r.y0 + hair), (r.x0 + k, r.y1 - hair, r.x1 - k, r.y1), (r.x0, r.y0 + k, r.x0 + hair, r.y1 - k), (r.x1 - hair, r.y0 + k, r.x1, r.y1 - k)] {
        cv.round_rect_alpha(violet::Rect::new(x0, y0, x1, y1), 0.0, line, alpha);
    }
    // the corners: a quarter ring each
    let rf = k as f32;
    let pi = std::f32::consts::PI;
    for (cx, cy, from, to) in [
        (r.x0 as f32 + rf, r.y0 as f32 + rf, pi / 2.0, pi),
        (r.x1 as f32 - rf, r.y0 as f32 + rf, 0.0, pi / 2.0),
        (r.x0 as f32 + rf, r.y1 as f32 - rf, -pi, -pi / 2.0),
        (r.x1 as f32 - rf, r.y1 as f32 - rf, -pi / 2.0, 0.0),
    ] {
        // (a corner scrolled out of the window is not drawn: and the canvas has nothing to
        // read there, above its top or under its foot)
        if !cv.clip().intersect(cv.bounds()).contains(cx as i32, cy as i32) {
            continue;
        }
        let under = cv.get(cx as i32, cy as i32);
        cv.arc(cx, cy, rf - hair as f32 / 2.0, hair as f32, from, to, violet::mix(under, line | 0xff00_0000, alpha));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// HANDOFF section 0, "Appearance on the handset": every row of the table is a setting
    /// under Appearance, with the reference's own options, except the three the handset
    /// cannot do yet, which are left out rather than shown dead.
    #[test]
    fn appearance_holds_every_choice_of_the_review_panel() {
        look::wear(Settings::default());
        let table: &[(Page, &[&str])] = &[
            (Page::Look, &["look", "corner", "typeScale", "keys", "density", "fullIcon", "depth"]),
            (Page::Colours, &["presets", "ground", "box", "tones", "theme", "appearance"]),
            (Page::Icons, &["iconTheme", "pixelGrid", "notesIcon", "dots", "join", "icons", "motion"]),
            (Page::Home, &["searchBar", "searchMove", "home", "topEdge", "accentKey"]),
            (Page::AgentLook, &["agentLook", "agentForm", "agentDrop", "edgeRows", "agentIsle", "agentShade"]),
            (Page::Parts, &["switchStyle", "recKeys"]),
        ];
        let st = Status::default();
        for (at, keys) in table {
            let found: Vec<&str> = page(*at, &st)
                .iter()
                .filter_map(|part| match part {
                    Part::Seg { key, .. } | Part::Ramp { key, .. } => Some(*key),
                    Part::Presets { .. } => Some("presets"),
                    Part::Themes { .. } => Some("theme"),
                    Part::Rows { rows, .. } => rows.iter().find_map(|(_, act)| match act {
                        Act::Set(key, _) => Some(*key),
                        _ => None,
                    }),
                    _ => None,
                })
                .collect();
            assert_eq!(&found, keys, "{at:?}");
        }
        // and each of the six groups is one row of the page "Appearance"
        let Part::Rows { rows, .. } = &page(Page::Appearance, &st)[0] else { panic!() };
        assert_eq!(rows.len(), table.len());
    }

    /// How long one whole frame takes to draw on the processor (the software path), for
    /// the report on smoothness: `cargo test -p settings --release -- --ignored --nocapture frame_time`.
    #[test]
    #[ignore]
    fn frame_time() {
        look::wear(Settings::default());
        let st = Status::default();
        let fonts = Fonts::faceplate();
        let mut cv = Canvas::new(violet::W, violet::H);
        for (name, page) in [("first page", None), ("Appearance › Colours", Some("colours")), ("Appearance › Look", Some("look"))] {
            let mut menu = Menu::new();
            if let Some(page) = page {
                menu.open(page);
            }
            menu.draw(&mut cv, &st, &fonts);
            let start = Instant::now();
            let frames = 200;
            for _ in 0..frames {
                menu.draw(&mut cv, &st, &fonts);
            }
            println!("Settings, {name}: {:.2} ms a frame (whole screen)", start.elapsed().as_secs_f64() * 1000.0 / frames as f64);
        }
    }

    /// Round 22 (settings.js at 8727d28): the island is chosen right after the form at the
    /// top, with the design's four options and its caption. Round 27 (settings.js at a445383):
    /// the rows of the edge stand between the two.
    #[test]
    fn the_island_is_chosen_after_the_form_at_the_top() {
        look::wear(Settings::default());
        let parts = page(Page::AgentLook, &Status::default());
        let form = parts.iter().position(|p| matches!(p, Part::Rows { label: Some("At the top it is"), .. })).unwrap();
        // round 34: the agent's liquid, side or top, first (settings.js at a601680)
        let Part::Seg { key, label, options, caption } = &parts[form + 1] else { panic!("the liquid after the form") };
        assert_eq!((*key, *label, *options), ("agentDrop", "The agent\u{2019}s liquid", &["side", "top"][..]));
        assert_eq!(caption.unwrap(), "The black liquid the agent\u{2019}s screen is pulled out of. Side: beside the power key. Top: over the front camera, pulled down.");
        let Part::Seg { key, label, options, caption } = &parts[form + 2] else { panic!("the edge's rows after the liquid") };
        assert_eq!((*key, *label, *options), ("edgeRows", "The agent\u{2019}s edge", &["two", "ramp"][..]));
        assert_eq!(caption.unwrap(), "The rows of dots in the top corners while the agent is there. Two rows, or three that thin out toward the screen.");
        let Part::Seg { key, label, options, caption } = &parts[form + 3] else { panic!("the island after the edge's rows") };
        assert_eq!((*key, *label, *options), ("agentIsle", "The island", &["word", "tab", "hidden", "line"][..]));
        assert!(caption.unwrap().starts_with("What stands in the middle of the top edge while the agent is there. Word: a lamp"));
    }

    fn touch_at(menu: &mut Menu, st: &Status, kind: u16, x: f32, y: f32) -> Option<Action> {
        menu.touch(st, kind, (x * fp::SCALE) as i32, (y * fp::SCALE) as i32)
    }

    /// The brightness bar is dragged by the finger's travel from where it stood (the slop
    /// taken out), never jumps to the finger as it comes down, gives a little past its end and
    /// springs back; a vertical move that starts on it is the list's; a tap sets it there.
    #[test]
    fn a_bar_follows_the_finger_from_where_it_stood_and_lets_the_list_scroll() {
        use violet::device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};
        look::wear(Settings::default());
        let st = Status { brightness: 50, ..Status::default() };
        let mut menu = Menu::new();
        menu.stack.push((Page::Display, 0.0));
        let mut c = Canvas::new(violet::W, violet::H);
        menu.draw(&mut c, &st, &Fonts::faceplate());
        let y = (0..800).map(|y| y as f32).find(|&y| menu.slider_under(&st, y).is_some()).expect("a bar") + 10.0;
        let x0 = layout::MARGIN + FULL * 0.8;
        // down far from where the fill ends: nothing changes
        assert_eq!(touch_at(&mut menu, &st, TOUCH_DOWN, x0, y), None);
        assert_eq!(touch_at(&mut menu, &st, TOUCH_MOVE, x0 + 4.0, y), None, "under the slop");
        // 10 of slop then 0.1 of the width: from 50 to 60, not to where the finger is (80+)
        let to = touch_at(&mut menu, &st, TOUCH_MOVE, x0 + 10.0 + FULL * 0.1, y);
        assert!(matches!(to, Some(Action::Brightness(60))), "{to:?}");
        // past the end it gives a little, a tenth of the rubber band
        let to = touch_at(&mut menu, &st, TOUCH_MOVE, x0 + 10.0 + FULL * 0.7, y);
        assert!(matches!(to, Some(Action::Brightness(100))));
        let give = menu.shift("brightness").value;
        assert!(give > 0.0 && give < FULL * 0.2 / 10.0 + 0.01, "{give}");
        touch_at(&mut menu, &st, TOUCH_UP, x0 + 10.0 + FULL * 0.7, y);
        assert!(menu.shift("brightness").moving() && menu.shift("brightness").target == 0.0);
        // a vertical move that starts on the bar is the list's: the bar is let be
        assert_eq!(touch_at(&mut menu, &st, TOUCH_DOWN, x0, y), None);
        assert_eq!(touch_at(&mut menu, &st, TOUCH_MOVE, x0 + 2.0, y + 30.0), None);
        assert!(menu.down.as_ref().is_some_and(|d| d.slider.is_none() && d.dragged));
        touch_at(&mut menu, &st, TOUCH_UP, x0 + 2.0, y + 30.0);
        // a tap sets it where it is touched; the fill goes there on `snap`, not in one frame
        // (on a list at rest: the one just let go past its end is still coming back)
        let mut menu = Menu::new();
        menu.stack.push((Page::Display, 0.0));
        menu.draw(&mut c, &st, &Fonts::faceplate());
        assert_eq!(touch_at(&mut menu, &st, TOUCH_DOWN, layout::MARGIN + FULL * 0.2, y), None);
        let to = touch_at(&mut menu, &st, TOUCH_UP, layout::MARGIN + FULL * 0.2, y);
        assert!(matches!(to, Some(Action::Brightness(20))), "{to:?}");
        let (shown, _) = menu.bar_at("brightness", 0.2);
        assert!(shown > 0.45, "{shown}");
    }

    /// The row of the application's own page that deletes asks first, in a dialog, and nothing
    /// is deleted until its answer (handset.js `confirm`, `appdel`); Cancel deletes nothing.
    #[test]
    fn deleting_an_application_asks_first() {
        use violet::device::{TOUCH_DOWN, TOUCH_UP};
        look::wear(Settings::default());
        let mut st = Status { installed: super::pages::parse_installed("tide\t421888\tTide table\n"), ..Status::default() };
        let mut menu = Menu::new();
        menu.open("apps");
        let (top, _) = menu.window(&st);
        // the list's row opens the application's page (round 26)
        let first = top + fp::t().caption.line + LABEL_GAP + 10.0;
        assert_eq!(touch_at(&mut menu, &st, TOUCH_DOWN, 100.0, first), None);
        assert_eq!(touch_at(&mut menu, &st, TOUCH_UP, 100.0, first), Some(Action::App), "its page, not a dialog");
        assert!(menu.dialog.is_none());
        assert_eq!((menu.page(), menu.app()), (Page::App, Some("tide".to_string())));
        st.uses = Some(super::pages::Uses { name: "tide".into(), may: None });
        // the last row of the page: "Delete Tide table"
        let list = menu.parts(&st);
        let (tops, _) = menu.place(&list);
        let (top, _) = menu.window(&st);
        let row = top + tops[3] + 10.0;
        let (_, _, act) = menu.hit(&st, 100.0, row).unwrap();
        assert_eq!(act, Act::AskDelete(0));
        assert_eq!(touch_at(&mut menu, &st, TOUCH_DOWN, 100.0, row), None);
        assert_eq!(touch_at(&mut menu, &st, TOUCH_UP, 100.0, row), None, "nothing is deleted yet");
        let (dialog, then) = menu.dialog.as_ref().expect("a dialog");
        assert_eq!((dialog.heading.as_str(), dialog.yes, then), ("Delete Tide table?", "Delete", &Action::Uninstall(vec!["tide".into()])));
        assert_eq!(dialog.message, "412 KB. It cannot be brought back; the agent can build it again.");
        let (_, keys) = dialog.frames(&menu.fonts);
        // Cancel: it falls away, nothing done
        assert_eq!(touch_at(&mut menu, &st, TOUCH_DOWN, 100.0, keys[1] + 10.0), None);
        assert_eq!(touch_at(&mut menu, &st, TOUCH_UP, 100.0, keys[1] + 10.0), None);
        assert!(menu.dialog.is_none());
        assert_eq!(fall_away(&mut menu), None);
        // again, and the answer: done once the dialog has gone (handset.js `confirm`)
        touch_at(&mut menu, &st, TOUCH_DOWN, 100.0, row);
        touch_at(&mut menu, &st, TOUCH_UP, 100.0, row);
        touch_at(&mut menu, &st, TOUCH_DOWN, 100.0, keys[0] + 10.0);
        assert_eq!(touch_at(&mut menu, &st, TOUCH_UP, 100.0, keys[0] + 10.0), None, "not while it falls");
        assert_eq!(fall_away(&mut menu), Some(Action::Uninstall(vec!["tide".into()])));
    }

    /// The dialog that falls away is let go to its end; what its answer asked for.
    fn fall_away(menu: &mut Menu) -> Option<Action> {
        let (d, _) = menu.closing.as_ref().expect("a dialog falling away");
        assert!(d.moving());
        d.rise.borrow_mut().advance(Instant::now() + std::time::Duration::from_secs(2));
        assert!(menu.tick());
        assert!(menu.closing.is_none());
        menu.answered()
    }

    /// Answered, the dialog falls back on the closing glide, from rest, never past the foot,
    /// and nothing under it is touched until it has gone; Cancel asks for nothing.
    #[test]
    fn a_dialog_falls_away_on_the_glide() {
        use std::time::Duration;
        use violet::device::{TOUCH_DOWN, TOUCH_UP};
        use violet::faceplate::spring::GLIDE_CLOSE;
        look::wear(Settings::default());
        let st = Status::default();
        let mut menu = Menu::new();
        menu.dialog = Some((Dialog::new("Power off?", "", "Power off", Tone::Fault), Action::PowerOff));
        menu.dialog.as_ref().unwrap().0.rise.borrow_mut().advance(Instant::now() + Duration::from_secs(2));
        let (_, keys) = menu.dialog.as_ref().unwrap().0.frames(&menu.fonts);
        touch_at(&mut menu, &st, TOUCH_DOWN, 100.0, keys[0] + 10.0);
        let before = Instant::now();
        assert_eq!(touch_at(&mut menu, &st, TOUCH_UP, 100.0, keys[0] + 10.0), None);
        let (d, then) = menu.closing.as_ref().unwrap();
        assert_eq!(then, &Some(Action::PowerOff));
        // under a tenth of the way at the first frame; one closing response in, nine tenths
        // or more of it gone, but still on its way
        let at = Instant::now();
        let p = d.rise.borrow_mut().advance(before + Duration::from_millis(16));
        assert!(p > 0.9 && p <= 1.0, "{p}");
        let p = d.rise.borrow_mut().advance(at + Duration::from_secs_f32(GLIDE_CLOSE));
        assert!(p >= 0.0 && p <= 0.1, "{p}");
        assert!(!menu.deep() && menu.animating());
        // a touch now presses nothing
        assert_eq!(touch_at(&mut menu, &st, TOUCH_DOWN, 100.0, 300.0), None);
        assert_eq!(menu.pressed, None);
        assert_eq!(fall_away(&mut menu), Some(Action::PowerOff));
        assert!(!menu.animating());
    }

    /// Round 27: a notice comes out of the island and goes back on the glide; while it stands
    /// it asks for no frame, only to be woken when it is to leave.
    #[test]
    fn a_notice_comes_and_goes_on_the_glide() {
        let mut menu = Menu::new();
        menu.tell("Maps", "runs again");
        let n = menu.notice.as_ref().unwrap();
        assert!(n.top() < 0.0, "out of the island, from above the screen");
        assert!(menu.animating());
        let now = Instant::now();
        let n = menu.notice.as_mut().unwrap();
        n.drop.advance(now + std::time::Duration::from_secs(1));
        assert_eq!(n.top(), parts::NOTICE_TOP);
        assert!(!n.step(now + std::time::Duration::from_secs(1)));
        assert!(!menu.animating(), "standing still: no frames");
        let wait = menu.wait().expect("woken to leave");
        assert!(wait <= std::time::Duration::from_millis(NOTICE_MS as u64));
        // it leaves on the closing tau, and is gone
        let n = menu.notice.as_mut().unwrap();
        let later = Instant::now() + std::time::Duration::from_millis(NOTICE_MS as u64);
        assert!(n.step(later));
        assert!(n.moving());
        n.drop.advance(later + std::time::Duration::from_secs(1));
        assert!(menu.tick());
        assert!(menu.notice.is_none());
    }

    /// The dialog stands 12 from the foot and the sides, its keys 64 high and 2 apart
    /// (handoff/screens/agent-unpair.json: the plate at 540, the keys at 658 and 724).
    #[test]
    fn the_dialog_measures_as_the_reference() {
        look::wear(Settings::default());
        let f = Typography::load();
        let d = Dialog::new("Unpair Studio Mac?", "The agent forgets this Mac and shows a new code.", "Unpair", Tone::Fault);
        let (top, keys) = d.frames(&f);
        assert_eq!(keys, [658.0, 724.0]);
        assert_eq!(top + d.plate_height(&f) + 2.0, 658.0);
    }

    /// Phone Link: on and off at once is a switch, its state a lamp and a word.
    #[test]
    fn phone_link_has_switches_and_lamps() {
        look::wear(Settings::default());
        let st = Status { shield_known: true, shield_on: true, shield_linked: true, shield_rules: 3, relay: "online".into(), relay_on: true, code: "3FA94C0B17DE".into(), ..Status::default() };
        let parts = page(Page::Link, &st);
        let Part::Rows { rows, lamps, .. } = &parts[0] else { panic!() };
        assert_eq!(rows[0].1, Act::Shield(false));
        assert_eq!((rows[1].0.label.as_str(), lamps[1]), ("Linked to your Mac", Lamp::On));
        let Part::Rows { rows, lamps, .. } = &parts[1] else { panic!() };
        assert_eq!(rows[0].1, Act::Relay(false));
        assert_eq!((rows[1].0.label.as_str(), lamps[1]), ("Online through your phone", Lamp::On));
        assert!(matches!(&parts[2], Part::Code { code, .. } if code == "3FA94C0B17DE"));
        assert!(!parts.iter().any(|p| matches!(p, Part::Rows { rows, .. } if rows.iter().any(|(_, a)| *a == Act::NewCode))), "no new code while it is on");
    }

    #[test]
    fn a_search_finds_a_setting_by_its_name_and_says_where_it_is() {
        look::wear(Settings::default());
        let all = names(&Status::default());
        assert!(all.contains(&("Corners".into(), Page::Look)));
        assert!(all.contains(&("Shape of a dot".into(), Page::Icons)));
        assert!(all.contains(&("diamond".into(), Page::Icons)));
    }

    #[test]
    fn a_search_that_finds_nothing_offers_the_agent_and_a_key_at_the_foot() {
        look::wear(Settings::default());
        let mut menu = Menu::new();
        let st = Status::default();
        menu.search = "night shift".into();
        assert!(menu.adding(&st));
        let (top, bottom) = menu.window(&st);
        let (ky, kh) = menu.add_key();
        assert!((bottom - (ky - layout::SEAM)).abs() < 0.01, "the list stops over the key");
        assert!((kh - fp::look().key).abs() < 0.01, "a module high at rest");
        let (_, _, act) = menu.hit(&st, 100.0, top + 10.0).unwrap();
        assert_eq!(act, Act::Ask);
        menu.typing = true;
        let (ky, kh) = menu.add_key();
        let kb = H - violet::keyboard::HEIGHT;
        assert!((kb - (ky + kh) - 8.0).abs() < 0.5, "8 over the keyboard: {}", kb - (ky + kh));
        menu.search = "wi".into();
        assert!(!menu.adding(&st), "something found: no key");
    }

    /// handset.js and the shared parts: a switch thrown commits, a new choice of a segmented
    /// control ticks (the one already chosen does not), the back key presses on touch-down,
    /// and a touch beside a dialog that must be answered warns.
    #[test]
    fn switches_commit_a_new_choice_ticks_and_a_dialog_warns() {
        use violet::device::TOUCH_DOWN;
        use violet::faceplate::feel;
        look::wear(Settings::default());
        let st = Status::default();
        let mut menu = Menu::new();
        menu.open("Parts");
        let list = menu.parts(&st);
        let (n, chosen, count) = list
            .iter()
            .enumerate()
            .find_map(|(n, p)| match p {
                Part::Seg { key, options, .. } => Some((n, options.iter().position(|o| *o == fp::look().settings.get(key)).unwrap_or(0), options.len())),
                _ => None,
            })
            .expect("a segmented control on Parts");
        assert_eq!(menu.tap_feel(&st, n, chosen, &Act::Set("switchStyle", String::new())), None);
        assert_eq!(menu.tap_feel(&st, n, (chosen + 1) % count, &Act::Set("switchStyle", String::new())), Some("tick"));
        assert_eq!(menu.tap_feel(&st, 0, 0, &Act::Shield(true)), Some("commit"));
        assert_eq!(menu.tap_feel(&st, 0, 0, &Act::Open(Page::Look)), None);
        feel::record(true);
        menu.touch(&st, TOUCH_DOWN, fp::px(30.0), fp::px(60.0));
        assert!(menu.back_pressed, "pressed on the frame it goes down");
        assert_eq!(feel::take(), ["press"]);
        let f = Typography::load();
        let mut ask = Dialog::new("Delete Chess?", "It cannot be brought back.", "Delete", Tone::Fault);
        assert_eq!(ask.touch(&f, TOUCH_DOWN, 180.0, 100.0), None);
        assert_eq!(feel::take(), ["warning"]);
        feel::record(false);
    }

    /// The back key of a page and the keys of a dialog go down on the spring `press` (not 2 px
    /// in one frame) and come back on it: frames are asked for while they move, none once
    /// they rest.
    #[test]
    fn keys_go_down_and_back_on_the_press_spring_and_then_rest() {
        use std::time::Duration;
        use violet::device::{TOUCH_DOWN, TOUCH_MOVE};
        use violet::faceplate::tokens::press::TRAVEL;
        look::wear(Settings::default());
        let st = Status::default();
        let old = Fonts::faceplate();
        let mut cv = Canvas::new(violet::W, violet::H);
        let mut menu = Menu::new();
        menu.open("Look");
        menu.draw(&mut cv, &st, &old);
        assert!(!menu.animating(), "nothing moves before the touch");
        touch_at(&mut menu, &st, TOUCH_DOWN, 30.0, 60.0);
        assert!(menu.back_pressed);
        menu.draw(&mut cv, &st, &old);
        assert!(menu.animating(), "frames while the back key goes down");
        std::thread::sleep(Duration::from_millis(30));
        let part = menu.travel(PressKey::Back(menu.page()), true);
        assert!(part > 0.0 && part < TRAVEL, "part of the way down: {part}");
        // the finger slides off: the key comes back on its spring, then the menu rests
        touch_at(&mut menu, &st, TOUCH_MOVE, 200.0, 60.0);
        assert!(!menu.back_pressed);
        menu.draw(&mut cv, &st, &old);
        assert!(menu.animating(), "frames while it comes back");
        std::thread::sleep(Duration::from_millis(400));
        assert!(!menu.animating() && menu.travel(PressKey::Back(menu.page()), false) == 0.0);
        menu.cancel_touch();
        // a dialog's answer: down and back the same way, once it has risen
        let f = Typography::load();
        let mut ask = Dialog::new("Delete Chess?", "It cannot be brought back.", "Delete", Tone::Fault);
        ask.draw(&mut cv, &f);
        std::thread::sleep(Duration::from_millis(900));
        ask.draw(&mut cv, &f);
        assert!(!ask.moving(), "risen and still");
        let yes = ask.frames(&f).1[0] + 10.0;
        assert_eq!(ask.touch(&f, TOUCH_DOWN, 180.0, yes), None);
        ask.draw(&mut cv, &f);
        assert!(ask.moving(), "its key goes down");
        std::thread::sleep(Duration::from_millis(300));
        assert!(!ask.moving() && (ask.presses.travel(0, true) - TRAVEL).abs() < 0.05, "held down, at rest");
        ask.touch(&f, TOUCH_MOVE, 180.0, yes - 200.0);
        ask.draw(&mut cv, &f);
        assert!(ask.moving(), "it comes back");
        std::thread::sleep(Duration::from_millis(400));
        assert!(!ask.moving());
    }

    /// A back key held all the way down and tapped takes its page away: it comes back all the
    /// same, unseen, so the page opened again shows it at rest (not springing up as the page
    /// comes in). A press a drag from the edge takes away is at rest at once: the page the
    /// finger carries was drawn with it at rest.
    #[test]
    fn a_back_key_let_go_as_its_page_goes_is_at_rest_when_the_page_comes_again() {
        use std::time::Duration;
        use violet::device::{TOUCH_DOWN, TOUCH_UP};
        look::wear(Settings::default());
        let st = Status::default();
        let old = Fonts::faceplate();
        let mut cv = Canvas::new(violet::W, violet::H);
        let mut menu = Menu::new();
        menu.open("Look");
        menu.draw(&mut cv, &st, &old);
        touch_at(&mut menu, &st, TOUCH_DOWN, 30.0, 60.0);
        menu.draw(&mut cv, &st, &old);
        std::thread::sleep(Duration::from_millis(300));
        assert!(!menu.animating(), "held all the way down");
        touch_at(&mut menu, &st, TOUCH_UP, 30.0, 60.0);
        assert_eq!(menu.page(), Page::Root, "back to the first page");
        menu.draw(&mut cv, &st, &old);
        assert!(menu.animating(), "the back key of Look comes back, unseen");
        std::thread::sleep(Duration::from_millis(400));
        assert!(!menu.animating());
        menu.open("Look");
        assert_eq!(menu.travel(PressKey::Back(menu.page()), false), 0.0, "at rest, not down");
        // a drag from the edge takes the press away
        touch_at(&mut menu, &st, TOUCH_DOWN, 30.0, 60.0);
        menu.draw(&mut cv, &st, &old);
        std::thread::sleep(Duration::from_millis(60));
        menu.cancel_touch();
        assert!(!menu.animating() && menu.travel(PressKey::Back(menu.page()), false) == 0.0);
    }

    /// Round 27: the search keyboard rises and falls on the glide; a page found by search
    /// takes it away with the first page (it does not fall over the page that arrives).
    #[test]
    fn a_page_found_by_search_takes_the_keyboard_with_the_first_page() {
        use violet::device::{TOUCH_DOWN, TOUCH_UP};
        look::wear(Settings::default());
        let st = Status::default();
        let mut menu = Menu::new();
        menu.search = "Passcode".into();
        menu.typing = true;
        menu.keys.show();
        assert!(menu.keys.moving() && menu.kb_up() < 0.01, "it rises from the bottom edge");
        menu.keys.advance(Instant::now() + std::time::Duration::from_secs(2));
        assert!((menu.kb_up() - 1.0).abs() < 0.001);
        let (top, _) = menu.window(&st);
        let y = (0..60).map(|i| top + 4.0 * i as f32).find(|&y| matches!(menu.hit(&st, 100.0, y), Some((_, _, Act::Open(Page::Passcode))))).expect("Passcode found");
        assert_eq!(touch_at(&mut menu, &st, TOUCH_DOWN, 100.0, y), None);
        assert_eq!(touch_at(&mut menu, &st, TOUCH_UP, 100.0, y), None);
        assert_eq!((menu.page(), menu.take_slide()), (Page::Passcode, Some(true)));
        assert!(!menu.typing && !menu.keys.moving() && menu.kb_up() == 0.0);
    }

    #[test]
    fn a_touch_on_a_field_of_the_ramp_names_its_step() {
        look::wear(Settings::default());
        let mut menu = Menu::new();
        menu.open("colours");
        let st = Status::default();
        let (top, _) = menu.window(&st);
        // under the presets (two rows of chips) stands the ground's ramp: label (16) + 8, then two rows of seven fields
        let chips = 16.0 + 8.0 + 2.0 * (chip_size().1 + 8.0 + 16.0) + 16.0;
        let y = top + chips + 24.0 + 16.0 + 8.0 + ramp_cell() / 2.0;
        let (_, _, act) = menu.hit(&st, 12.0 + ramp_cell() / 2.0, y).unwrap();
        assert_eq!(act, Act::Set("ground", "theme".into()));
        let (_, _, act) = menu.hit(&st, 12.0 + 4.5 * (ramp_cell() + 4.0), y + ramp_cell() + 4.0).unwrap();
        assert_eq!(act, Act::Set("ground", "850".into()));
    }

    fn row_labels(part: &Part) -> Vec<String> {
        match part {
            Part::Rows { rows, .. } => rows.iter().map(|(r, _)| r.label.clone()).collect(),
            _ => Vec::new(),
        }
    }

    /// Round 26 (handset.js `app`): one application's page: its size, what it may use with a
    /// switch and a word each, the line, and Delete. The switches stand where the system says;
    /// a switch that is touched asks for the other place.
    #[test]
    fn an_application_says_what_it_may_use() {
        use violet::device::{TOUCH_DOWN, TOUCH_UP};
        look::wear(Settings::default());
        let installed = super::pages::parse_installed("tide\t421888\tTide table\nweather\t704512\tWeather\n");
        let may = super::pages::parse_uses("net=allow location=allow mic=deny camera=ask");
        let st = Status { installed, uses: Some(super::pages::Uses { name: "weather".into(), may }), ..Status::default() };
        assert_eq!(heading(Page::App, &st), "Weather");
        let parts = page(Page::App, &st);
        assert_eq!(parts.len(), 4);
        let Part::Rows { rows, .. } = &parts[0] else { panic!() };
        assert_eq!((rows[0].0.label.as_str(), rows[0].0.value.as_deref()), ("Size", Some("688 KB")));
        let Part::Rows { label, rows, .. } = &parts[1] else { panic!() };
        assert_eq!(*label, Some("It may use"));
        let words: Vec<(&str, &str)> = rows.iter().map(|(r, _)| (r.label.as_str(), r.caption.as_deref().unwrap())).collect();
        assert_eq!(
            words,
            [
                ("The network", "Reach other machines"),
                ("Where you are", "Read the phone\u{2019}s position"),
                ("The microphone", "Hear"),
                ("The camera", "See"),
                ("Bluetooth", "Reach devices near you"),
                ("Install applications", "Put other applications on the phone")
            ]
        );
        let acts: Vec<&Act> = rows.iter().map(|(_, a)| a).collect();
        assert_eq!(acts, [&Act::May(0, false), &Act::May(1, false), &Act::May(2, true), &Act::May(3, true), &Act::May(4, true), &Act::May(5, true)]);
        assert!(matches!(&parts[2], Part::Note(t) if t.starts_with("An application asks the first time it needs one of these.")));
        assert_eq!(row_labels(&parts[3]), ["Delete Weather"]);
        // touched, the microphone's switch asks for "allow"
        let mut menu = Menu::new();
        menu.open("apps");
        menu.app = Some("weather".into());
        menu.stack.push((Page::App, 0.0));
        let (top, _) = menu.window(&st);
        let list = menu.parts(&st);
        let (tops, _) = menu.place(&list);
        let mic = top + tops[1] + fp::t().caption.line + LABEL_GAP + rows[0].0.height(&menu.fonts, FULL) + rows[1].0.height(&menu.fonts, FULL) + 10.0;
        assert_eq!(touch_at(&mut menu, &st, TOUCH_DOWN, 300.0, mic), None);
        assert_eq!(touch_at(&mut menu, &st, TOUCH_UP, 300.0, mic), Some(Action::May("weather".into(), "mic", true)));
        // until the system tells, nothing can be turned: every switch off, every row disabled
        let unknown = Status { uses: Some(super::pages::Uses { name: "weather".into(), may: None }), ..st.clone() };
        let Part::Rows { rows, .. } = &page(Page::App, &unknown)[1] else { panic!() };
        assert!(rows.iter().all(|(r, a)| r.disabled && *a == Act::None && r.trail == Trail::Switch(0.0)));
    }

    /// Round 26 (handset.js `link`): while the shield is on, what it does is chosen under it,
    /// with the line for the chosen one; each application it froze has a row that releases it.
    #[test]
    fn the_shield_says_what_it_does_and_releases_what_it_froze() {
        use violet::device::{TOUCH_DOWN, TOUCH_UP};
        look::wear(Settings::default());
        let st = Status { shield_known: true, shield_on: true, shield_linked: true, shield_rules: 3, shield_mode: Some(1), frozen: vec!["Maps".into(), "Chess".into()], relay: "off".into(), ..Status::default() };
        let parts = page(Page::Link, &st);
        assert_eq!(row_labels(&parts[0]), ["Violet Shield", "Froze Maps, Chess", "Release Maps", "Release Chess", "Pair with your Mac"]);
        let Part::Rows { rows, .. } = &parts[0] else { panic!() };
        assert_eq!(rows[2].0.caption.as_deref(), Some("It runs again until your Mac says otherwise"));
        assert_eq!(rows[3].1, Act::Release("Chess".into()));
        let Part::Choice { label, options, chosen, caption, .. } = &parts[1] else { panic!("what the shield does, under it") };
        assert_eq!((*label, options.as_slice(), *chosen), ("What the shield does", &["Monitor", "Enforce", "Strict"][..], 1));
        assert_eq!(*caption, "Enforce: an application that breaks a rule is frozen until you release it.");
        assert_eq!(row_labels(&parts[2])[0], "Phone internet");
        // Strict, touched
        let mut menu = Menu::new();
        menu.open("link");
        let (top, _) = menu.window(&st);
        let list = menu.parts(&st);
        let (tops, _) = menu.place(&list);
        let y = top + tops[1] + parts::caption_style().line + LABEL_GAP + 10.0;
        assert_eq!(touch_at(&mut menu, &st, TOUCH_DOWN, 300.0, y), None);
        assert_eq!(touch_at(&mut menu, &st, TOUCH_UP, 300.0, y), Some(Action::ShieldMode(2)));
        // off, or not told: no choice
        for st in [Status { shield_on: false, ..st.clone() }, Status { shield_mode: None, ..st.clone() }] {
            assert!(!page(Page::Link, &st).iter().any(|p| matches!(p, Part::Choice { .. })));
        }
    }

    /// Round 26: the first row of the passcode's keys is Lock now.
    #[test]
    fn a_passcode_can_lock_now() {
        look::wear(Settings::default());
        let on = page(Page::Passcode, &Status { passcode: true, ..Status::default() });
        assert_eq!(row_labels(&on[1]), ["Lock now", "Change passcode", "Turn off"]);
        let Part::Rows { rows, .. } = &on[1] else { panic!() };
        assert_eq!(rows[0].1, Act::Lock);
        let off = page(Page::Passcode, &Status::default());
        assert_eq!(row_labels(&off[1]), ["Set passcode"]);
    }

    /// Round 26 (settings.js `home`): Home's top edge and the accent key, with the design's
    /// words.
    #[test]
    fn home_has_the_top_edge_and_the_accent_key() {
        look::wear(Settings::default());
        let parts = page(Page::Home, &Status::default());
        let segs: Vec<(&str, &str, &[&str])> = parts
            .iter()
            .filter_map(|p| match p {
                Part::Seg { key, label, options, .. } => Some((*key, *label, *options)),
                _ => None,
            })
            .collect();
        assert!(segs.contains(&("topEdge", "The top edge", &["glass", "frost"][..])));
        assert!(segs.contains(&("accentKey", "The accent key", &["plain", "grain", "live"][..])));
    }

    /// Round 27: a dialog rises on the glide: never past its place.
    #[test]
    fn a_dialog_rises_without_passing_its_place() {
        let d = Dialog::new("Delete Weather?", "", "Delete", Tone::Fault);
        let mut most: f32 = 0.0;
        let start = Instant::now();
        while d.moving() && start.elapsed().as_secs_f32() < 2.0 {
            let mut rise = d.rise.borrow_mut();
            most = most.max(rise.advance(Instant::now()));
        }
        assert!(most <= 1.0 && !d.moving());
    }

    /// A busy lamp steps twice a second: the page asks for a frame when it steps, and none
    /// between (it was a frame every frame while one was shown).
    #[test]
    fn a_busy_lamp_asks_for_a_frame_only_when_it_steps() {
        look::wear(Settings::default());
        let st = Status { shield_known: true, shield_on: true, ..Status::default() };
        let mut menu = Menu::new();
        menu.open("link");
        let mut cv = Canvas::new(violet::W, violet::H);
        menu.draw(&mut cv, &st, &Fonts::faceplate());
        assert!(menu.blinking.get(), "Waiting for your Mac: a busy lamp");
        assert!(!menu.animating());
        let wait = menu.wait().expect("a wait until it steps");
        assert!(wait <= std::time::Duration::from_millis(BLINK_MS as u64 / 2 + 1));
    }
}
