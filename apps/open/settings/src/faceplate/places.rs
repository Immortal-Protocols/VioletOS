//! What stands on the pages of the menu in Studio, and what the search knows of them (670 and 850 to 856 of the canvas; what each thing is, and why it stands where it
//! does: docs/design/os-store/settings.md). The first page has five groups and twelve rows, and over them what matters now, by itself, two things at the most. A
//! row is there only where the phone has the thing; what only helps somebody who repairs the phone is on one page, behind a long press on the version (`dev`).
//! Every page is data for sheet.rs; what a touch does is `Act`. A page is rows, one line each where one line says it; what there is to know or to do about one thing of many (an application,
//! her Mac, the night light) is on a page of its own.
use super::{cell_online, games, model_name, Act, Page, Status};
use crate::{
    nettest::Outcome,
    pages::{self, Answer, Installed, Section, When},
    sheet::{End, Face, Piece, Row, Says, Sign, Slide, Tile},
    studio::{Fill, Front},
};
use violet::{
    faceplate as fp,
    keyboard::{boards::{self, Board}, tongue},
    phone, CITIES,
};

pub(super) type P = Piece<Act>;
type R = Row<Act>;

/// What a page is about, where it is one of many, and what is typed on it: nothing of it is a setting.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Seen {
    /// The application, by its name, or what applications may use.
    pub about: String,
    /// What is typed of the SIM card's PIN.
    pub pin: String,
}

/// The pages the search looks through, in the order of the first page.
const PAGES: [Page; 19] = [Page::Cellular, Page::Display, Page::Night, Page::Sound, Page::Audio, Page::Home, Page::Agent, Page::Mac, Page::Model, Page::Apps, Page::Battery, Page::Measured, Page::Storage, Page::Memory, Page::About, Page::Time, Page::Keyboard, Page::Languages, Page::Dev];

/// Where a name in a deep link leads ("ui.settings battery"): a page of the menu, and what of it is meant. (Names of pages that are part of another one now still lead there.)
pub fn by_name(name: &str) -> Option<(Page, &'static str)> {
    Some(match name {
        "mobile" => (Page::Cellular, ""),
        "display" => (Page::Display, ""),
        "night" => (Page::Night, ""),
        "home" => (Page::Home, ""),
        "sound" => (Page::Sound, ""),
        "audio" => (Page::Audio, ""),
        "agent" => (Page::Agent, ""),
        "model" => (Page::Model, ""),
        "apps" => (Page::Apps, ""),
        "permissions" => (Page::Apps, MAY_USE),
        "shield" => (Page::Shield, ""),
        "battery" => (Page::Battery, ""),
        "battery-details" => (Page::Measured, ""),
        "storage" => (Page::Storage, ""),
        "memory" => (Page::Memory, ""),
        "time" => (Page::Time, ""),
        "keyboard" => (Page::Keyboard, ""),
        "languages" => (Page::Languages, ""),
        "about" | "system" => (Page::About, ""),
        "problems" => (Page::Problems, ""),
        "no-bluetooth" => (Page::NoBluetooth, ""),
        "developers" => (Page::Dev, ""),
        _ => return None,
    })
}
/// The same of the pages that hold a device of their own.
pub fn section_named(name: &str) -> Option<Section> {
    Some(match name {
        "vpn" => Section::Wifi,
        "passcode" | "lock" | "usb" => Section::Fingerprint,
        _ => return None,
    })
}

pub fn title(page: Page) -> &'static str {
    match page {
        Page::Root => "Settings",
        Page::Cellular => "Mobile data",
        Page::Display => "Display",
        Page::Night => "Night light",
        Page::Home => "Home screen",
        Page::Sound => "Sound",
        Page::Audio => "Audio",
        Page::Agent => "Violet",
        Page::Model => "Model",
        Page::Apps | Page::Sizes => "Apps",
        Page::Shield => "Violet Shield",
        Page::Battery => "Battery",
        Page::Measured => "Battery details",
        Page::Storage => "Storage",
        Page::Memory => "Memory",
        Page::Time => "Date and time",
        Page::About => "System",
        Page::Problems => "Report a problem",
        Page::ProblemDetails => "Technical details",
        Page::Dev => "For developers",
        Page::NoBluetooth => "Bluetooth",
        Page::Hotspot => "Hotspot",
        Page::Flight => "Flight mode",
        Page::Keyboard => "Keyboard",
        Page::Languages => "Languages",
        // (what a page of one thing is about is its name: `heading`; the others are Faceplate's own, which this form has not)
        _ => "",
    }
}
/// The name at its head: what it is about, where it is about one thing.
pub fn heading(page: Page, st: &Status, seen: &Seen) -> String {
    match page {
        Page::App => titled(st, &seen.about),
        Page::May => pages::power_words(&seen.about).0.into(),
        Page::Mac => "Your Mac".into(),
        page => title(page).into(),
    }
}

// ---------------------------------------------------------------- what a page is made of

fn label(text: &str) -> P {
    Piece::label(text)
}
fn note(text: &str) -> P {
    Piece::Note(text.into())
}
/// A thing that has a page of its own.
fn leads(name: &str, value: impl Into<String>, act: Act) -> P {
    Piece::Row(Row::new(name).value(value).leads(act))
}
/// One that does something at once.
fn does(name: &str, act: Act) -> P {
    Piece::Row(Row::new(name).act(act))
}
fn switch(name: &str, on: bool, act: Act) -> P {
    Piece::Row(Row::new(name).end(End::Switch(on)).act(act))
}
/// A switch on a setting of the look.
fn wears(name: &str, key: &'static str, on: &'static str, off: &'static str) -> P {
    switch(name, fp::look().is(key, on), Act::Switch { key, on, off })
}
fn key(word: impl Into<String>, front: Front, fill: Fill, act: Act) -> P {
    Piece::Key { word: word.into(), front, fill, act: Some(act) }
}
/// One of the values of a setting of the look, each by the word it goes by here.
fn picks(key: &'static str, words: &[(&'static str, &'static str)]) -> P {
    let now = fp::look().settings.get(key);
    Piece::Choice {
        key,
        words: words.iter().map(|w| w.1.into()).collect(),
        chosen: words.iter().position(|w| w.0 == now).unwrap_or(0),
        acts: words.iter().map(|w| Act::Set(key, w.0.into())).collect(),
    }
}
/// One of a few the system keeps.
fn chooses(key: &'static str, words: &[&str], chosen: usize) -> P {
    Piece::Choice { key, words: words.iter().map(|w| w.to_string()).collect(), chosen, acts: (0..words.len()).map(|i| Act::Choose(key, i)).collect() }
}

fn per_cent(level: f32) -> String {
    format!("{}", (level * 100.0).round())
}
/// The values the phone keeps a spacing at, from the least to the most: its slider has a step for each.
fn values(key: &str) -> Vec<f32> {
    let mut all: Vec<f32> = super::options(key).iter().filter_map(|v| v.parse().ok()).collect();
    all.sort_by(f32::total_cmp);
    all
}
/// The value at a level of its slider, as the phone keeps it: "12".
pub fn spacing_at(key: &str, level: f32) -> &'static str {
    let all = values(key);
    let points = all.get((level.clamp(0.0, 1.0) * (all.len().max(1) - 1) as f32).round() as usize).copied().unwrap_or(0.0);
    super::options(key).iter().find(|v| v.parse() == Ok(points)).unwrap_or(&"4")
}
/// The sliders, by their key.
pub fn slide(key: &'static str, st: &Status) -> Slide {
    let (name, (steps, level), says): (_, _, fn(f32) -> String) = match key {
        "brightness" => ("Brightness", (0, st.brightness as f32 / 100.0), per_cent),
        "volume" => ("Volume", (fp::slider::STEPS, st.volume.clamp(0, 15) as f32 / 15.0), per_cent),
        "nightWarm" => ("Warmth", (0, f32::from(st.night.warm) / 100.0), per_cent),
        _ => {
            let (all, now) = (values(key), fp::look().settings.spacing(key));
            let steps = (all.len().max(2) - 1) as u32;
            ("Spacing in apps", (steps, all.iter().position(|v| *v >= now).unwrap_or(0) as f32 / steps as f32), |l| spacing_at("seam", l).into())
        }
    };
    Slide { key, name, steps, level, says: Says::Number(says) }
}

pub fn app_named<'a>(st: &'a Status, name: &str) -> Option<&'a Installed> {
    st.installed.iter().chain(&st.built_in).find(|a| a.name == name)
}
/// The sign of an application, which is called `title`: the one it has everywhere.
pub fn sign_of(app: &str, title: &str) -> Sign {
    if app == "agent" { Sign::Ring } else { Sign::App(violet::shop::parts::of_app(app, title)) }
}
// ---------------------------------------------------------------- the first page

/// So little room left is something to be told: two gigabytes, or a thirtieth of it.
const LOW: u64 = 2_000_000_000;
fn low(st: &Status) -> Option<u64> {
    st.room.map(|r| (r.free(), r.all())).filter(|(free, all)| *free < LOW.min(all / 30)).map(|r| r.0)
}
/// What matters now, the most urgent first, each with what settles it. (Not that the phone has no passcode: that is somebody's choice, and Lock says it.)
fn now(st: &Status) -> Vec<R> {
    let tell = |key: &'static str, sign: &'static str, name: String, line: &str, word: &'static str, act: Act| Row::new(name).key(key).sign(Sign::Own(sign)).line(line).end(End::Pill(word)).act(act);
    let mut out = Vec::new();
    if let Some(first) = st.frozen.first() {
        let name = titled(st, first);
        let says = if st.frozen.len() > 1 { format!("{} apps were stopped", st.frozen.len()) } else { format!("{name} was stopped") };
        out.push(tell("stopped", "shield", says, "It broke a rule", "Look", Act::Goto(Page::Apps, name)));
    }
    if let Some(free) = low(st) {
        out.push(tell("low", "drive", format!("Only {} left", phone::size(free)), "Photos may not fit", "Make room", Act::Open(Page::Storage)));
    }
    if st.offline {
        out.push(match st.wifi_off {
            true => tell("offline", "wifi", "Not online".into(), "Wi-Fi is off", "Turn on", Act::Online),
            false => tell("offline", "wifi", "Not online".into(), "No network is joined", "Choose", Act::System(Section::Wifi)),
        });
    }
    match st.vpn.as_str() {
        "routing" => out.push(tell("vpn", "vpn", "The VPN is on".into(), "All goes through it", "Turn off", Act::VpnStop)),
        "locked" => out.push(tell("vpn", "vpn", "The VPN is not there".into(), "So nothing goes out", "Turn off", Act::VpnStop)),
        _ => {}
    }
    out.extend(match update(st) {
        Update::Ready => Some(tell("update", "update", "A new Violet is in place".into(), "It begins with a restart", "Restart", Act::AskRestart)),
        Update::New(v) => Some(tell("update", "update", format!("Violet {v} is ready"), "It restarts once", "Install", Act::Install)),
        Update::Comes(what, share) => Some(Row::new(what).key("update").sign(Sign::Own("update")).line(format!("{share}%")).act(Act::System(Section::Updates))),
        Update::None => None,
    });
    out.truncate(2);
    out
}

/// Its groups: the name of each, and its rows.
fn groups(st: &Status) -> [(&'static str, Vec<R>); 5] {
    let row = |sign: &'static str, name: &str, line: String, act: Act| Row::new(name).sign(Sign::Own(sign)).line(line).tall().act(act);
    let open = |sign: &'static str, page: Page, line: String| row(sign, title(page), line, Act::Open(page));
    let some = |rows: Vec<Option<R>>| rows.into_iter().flatten().collect::<Vec<R>>();
    [
        ("Connections", some(vec![
            Some(row("wifi", "Wi-Fi", wifi_says(st), Act::System(Section::Wifi))),
            Some(match st.bt_missing {
                true => open("bluetooth", Page::NoBluetooth, "Not built yet".into()),
                false => row("bluetooth", "Bluetooth", bluetooth_says(st), Act::System(Section::Bluetooth)),
            }),
            st.cell_available.then(|| open("bars", Page::Cellular, mobile_says(st))),
        ])),
        ("Display and sound", some(vec![
            Some(open("sun", Page::Display, display_says(st))),
            Some(open("volume", Page::Sound, volume_says(st))),
            Some(open("home", Page::Home, if fp::look().is("home", "index") { "List" } else { "Tiles" }.into())),
        ])),
        ("Violet", vec![Row::new("Violet").sign(Sign::Ring).line(violet_says(st)).tall().act(Act::Open(Page::Agent))]),
        ("Lock and privacy", some(vec![
            Some(row("lock", "Lock", lock_says(st), Act::System(Section::Fingerprint))),
            Some(open("four", Page::Apps, apps_say(st))),
        ])),
        ("Phone", some(vec![
            Some(open("battery", Page::Battery, charge_says(st))),
            st.room.map(|r| open("drive", Page::Storage, format!("{} of {}", phone::size(r.used()), phone::size(r.all())))),
            Some(open("info", Page::About, system_says(st))),
        ])),
    ]
}

fn count(n: usize, what: &str) -> String {
    match n {
        0 => format!("No {what}s"),
        1 => format!("1 {what}"),
        n => format!("{n} {what}s"),
    }
}
fn wifi_says(st: &Status) -> String {
    match st.wifi.as_str() {
        _ if st.wifi_off && !st.wifi_up => "Off".into(),
        "" => "Not connected".into(),
        name => name.into(),
    }
}
fn bluetooth_says(st: &Status) -> String {
    match st.bt_bonds {
        _ if !st.bt_on => "Off".into(),
        0 => "On".into(),
        n => count(n, "device"),
    }
}
fn display_says(st: &Status) -> String {
    let light = if fp::look().settings.dark_appearance() { "Dark" } else { "Light" };
    let clock = |minute: u16| crate::night::clock(minute, st.night.all_day);
    match (st.night.on, st.night.stretch().filter(|_| st.night.when != When::Sun || st.night.sun.is_some())) {
        (true, _) => format!("{light}, night light on"),
        (false, Some((from, _))) => format!("{light}, night light from {}", clock(from)),
        _ => light.into(),
    }
}
fn volume_says(st: &Status) -> String {
    match st.volume {
        v if v < 0 => String::new(),
        0 => "Silent".into(),
        v => format!("{}%", per_cent(v as f32 / 15.0)),
    }
}
fn violet_says(st: &Status) -> String {
    if st.phone_signed_in {
        return if st.agent_paired { "ChatGPT and Mac" } else { "ChatGPT" }.into();
    }
    if st.phone_available && !st.agent_paired { return "Sign in or pair a Mac".into(); }
    match (st.agent_paired, st.model.as_str()) {
        (false, _) => "No Mac".into(),
        (_, "") => "Paired".into(),
        (_, model) => format!("Paired, {model}"),
    }
}
fn lock_says(st: &Status) -> String {
    match st.fp_enrolled as usize {
        _ if !st.passcode => "No passcode".into(),
        n if st.fp_ready && st.fp_unlock && n > 0 => format!("Passcode and {}", count(n, "finger")),
        _ => "Passcode".into(),
    }
}
/// How many there are, and whether one could miss some of them on Home.
fn apps_say(st: &Status) -> String {
    let all = count(st.installed.len() + st.built_in.len(), "app");
    match if st.on_home.is_some() { away(st).count() } else { 0 } {
        0 => all,
        n => format!("{all}, {n} not on Home"),
    }
}
fn charge_says(st: &Status) -> String {
    let charge = charge(st);
    match st.battery {
        b if b < 0 => String::new(),
        b if charge.charging() => format!("{b}%, charging"),
        b => charge.left().map_or_else(|| format!("{b}%"), |left| format!("{b}%, about {}", phone::hours(left))),
    }
}
fn charge(st: &Status) -> phone::Charge {
    phone::Charge { percent: u8::try_from(st.battery).ok().map(|b| b.min(100)), state: st.charge.clone(), ma: st.charge_ma, drain: st.drain }
}
fn violet_n(v: Option<u32>) -> String {
    v.map_or_else(|| "Violet".into(), |v| format!("Violet {v}"))
}
fn system_says(st: &Status) -> String {
    let current = st.version.zip(st.newest).is_some_and(|(runs, new)| new <= runs);
    format!("{}{}", violet_n(st.version), if current { ", up to date" } else { "" })
}
/// What there is to say of a newer version.
enum Update {
    None,
    New(u32),
    /// It is on its way: what is being done, and how far that is.
    Comes(&'static str, u8),
    Ready,
}
fn update(st: &Status) -> Update {
    let mut words = st.update.split('|');
    let share = |w: Option<&str>| w.and_then(|w| w.parse::<u8>().ok()).unwrap_or(0).min(100);
    match (words.next().unwrap_or(""), words.next(), words.next()) {
        ("dl" | "start", _, p) => return Update::Comes("A new Violet comes", share(p)),
        ("ver", _, p) => return Update::Comes("A new Violet is checked", share(p)),
        ("ready", ..) => return Update::Ready,
        _ if st.update_ready => return Update::Ready,
        _ => {}
    }
    st.version.zip(st.newest).filter(|(runs, new)| new > runs).map_or(Update::None, |(_, new)| Update::New(new))
}

// ---------------------------------------------------------------- the pages

pub fn page(page: Page, st: &Status, seen: &Seen) -> Vec<P> {
    match page {
        Page::Root => {
            let rows = |all: Vec<R>| all.into_iter().map(Piece::Row);
            rows(now(st)).chain(groups(st).into_iter().flat_map(|(name, all)| std::iter::once(label(name)).chain(rows(all)))).collect()
        }
        Page::Display => display(st),
        Page::Night => night(st),
        Page::Sound => vec![
            Piece::Slider(slide("volume", st)),
            wears("Vibration", "haptics", "on", "off"),
            leads("Audio", "Mic and output", Act::Open(Page::Audio)),
        ],
        Page::Audio => {
            let Some(a) = st.audio else { return vec![note("Audio is unavailable.")] };
            vec![
                label("Microphone"), chooses("audioInput", &pages::INPUTS, a.input), note(a.input_note),
                label("Output"), chooses("audioOutput", &pages::OUTPUTS, a.output), note(a.output_note),
            ]
        }
        Page::Home => home(st),
        Page::Agent => agent(st),
        Page::Mac if st.agent_paired => {
            let mut rows = vec![];
            if let Some((on, act)) = super::game_action(st) {
                rows.push(switch("Mac developer games", on, act));
            }
            rows.push(does("Unpair this Mac", Act::AskUnpairAgent));
            rows
        }
        Page::Mac => vec![does("Pair a Mac", Act::AgentAt("pair"))],
        Page::Model => models(st),
        Page::Cellular => cellular(st, seen),
        Page::Apps => apps(st),
        Page::App => app(st, &seen.about),
        Page::May => may(st, &seen.about),
        Page::Shield => shield(st),
        Page::Sizes => sizes(st),
        Page::Battery => battery(st),
        Page::Measured => measured(st),
        Page::Storage => storage(st),
        Page::Memory => memory(st),
        Page::Time => time(st),
        Page::About => system(st),
        Page::Problems => problems(st),
        Page::ProblemDetails => {
            let mut out = vec![note("Share only by private email if needed. Join the SHA rows in order for the program hash and the OS rows for the system commit.")];
            if st.details.is_empty() {
                out.push(note("Details unavailable. Open this page on the unlocked phone."));
            }
            out.extend(st.details.iter().map(|(k, v)| Piece::Row(Row::new(*k).value(v.clone()))));
            out
        }
        Page::Keyboard => keyboard(st),
        Page::Languages => languages(st),
        Page::Dev => developers(st),
        Page::NoBluetooth | Page::Hotspot | Page::Flight => vec![
            Piece::Nothing { ring: true, name: "Not built yet".into(), line: "Violet can build it for this phone.".into() },
            key("Build with Violet", Front::Ring, Fill::Full, Act::BuildPart(title(page))),
        ],
        _ => Vec::new(),
    }
}

/// Light and dark are what they say.
fn display(st: &Status) -> Vec<P> {
    let (dark, night) = (fp::look().settings.dark_appearance(), &st.night);
    let tile = |face: Face, name: &str, on: bool, to: &str| Tile::new(face, name, on, Act::Set("appearance", to.into()));
    // (that it is off now and comes by itself is something one needs to know)
    let when = if !night.paused && night.when == When::Never { String::new() } else { night.says() };
    vec![
        Piece::Tiles { key: "appearance", across: 2, high: 128.0, all: vec![tile(Face::Light, "Light", !dark, "light"), tile(Face::Dark, "Dark", dark, "dark")] },
        Piece::Slider(slide("brightness", st)),
        Piece::Gap,
        Piece::Row(Row::new("Night light").key("night").line(when).leads(Act::Open(Page::Night)).also(End::Switch(night.on), Act::Night(!night.on))),
        wears("Reduce motion", "reduce", "on", "off"),
        label(TEXT_SIZE),
        text_size(),
    ]
}
const TEXT_SIZE: &str = "Text size";
/// What is read, in every application at once (look.rs `type_for`); the large figures stay as they are. (`small` and `large` are the names the two had before there were three.)
fn text_size() -> P {
    let chosen = match fp::look().settings.get("typeScale") {
        "90%" => 0,
        "125%" | "large" => 2,
        _ => 1,
    };
    let sizes = [("90%", "Small"), ("100%", "Normal"), ("125%", "Large")];
    Piece::Choice { key: "typeScale", words: sizes.iter().map(|w| w.1.into()).collect(), chosen, acts: sizes.iter().map(|w| Act::Set("typeScale", w.0.into())).collect() }
}
/// Its switch and how warm it is; and when it is on, with its way through the day where it goes by itself.
fn night(st: &Status) -> Vec<P> {
    let (night, when) = (&st.night, [When::Never, When::Sun, When::Hours]);
    let mut out = vec![
        switch("Night light", night.on, Act::Night(!night.on)),
        switch("Pause", night.paused, Act::NightPause(!night.paused)),
        Piece::Slider(slide("nightWarm", st)),
        label("When"),
        Piece::Choice {
            key: "nightWhen",
            words: ["By hand", "With the sun", "Hours"].map(String::from).into(),
            chosen: when.iter().position(|w| *w == night.when).unwrap_or(0),
            acts: when.map(Act::NightWhen).into(),
        },
    ];
    if night.when != When::Never {
        out.push(Piece::Sky(night.clone()));
    }
    out.push(switch("Adaptive", night.adaptive, Act::NightAdaptive(!night.adaptive)));
    out.push(note(super::ADAPTIVE_NOTE));
    out
}

/// Home, twice and small, with what is set under it; and which applications do not stand there.
fn home(st: &Status) -> Vec<P> {
    let look = fp::look();
    let (list, field) = (look.is("home", "index"), look.is("searchBar", "always"));
    let key = match look.settings.get("agentKey") {
        "off" => 0,
        "thumb" => 2,
        "bar" => 3,
        _ => 1,
    };
    let tile = |name: &str, is: bool, to: &str| Tile::new(Face::Home { list: is, field, key }, name, list == is, Act::Set("home", to.into()));
    let mut out = vec![
        Piece::Tiles { key: "home", across: 2, high: 204.0, all: vec![tile("Tiles", false, "bento"), tile("List", true, "index")] },
        wears("Search field", "searchBar", "always", "pull"),
        label("Violet\u{2019}s key"),
        picks("agentKey", &[("off", "None"), ("capsule", "Middle"), ("thumb", "Right"), ("bar", "Wide")]),
        Piece::Gap,
    ];
    if st.on_home.is_some() {
        let away = away(st).count();
        out.push(leads("Apps on Home", if away == 0 { "All".into() } else { format!("{away} not there") }, Act::Goto(Page::Apps, NOT_ON_HOME.into())));
    }
    out
}

/// Her Mac; what she may do; how one calls her; who answers.
fn agent(st: &Status) -> Vec<P> {
    let calls = |name: &str, key: &'static str| switch(name, !fp::look().is(key, "off"), Act::Switch { key, on: "on", off: "off" });
    let mut out = Vec::new();
    if st.phone_signed_in && st.agent_paired {
        out.push(Piece::Choice {
            key: "violetRoute",
            words: vec!["Violet".into(), "Violet + Mac".into()],
            chosen: usize::from(!st.phone_selected),
            acts: vec![Act::AgentAt("phone"), Act::AgentAt("mac")],
        });
    }
    if st.phone_signed_in {
        out.push(leads("ChatGPT", "Signed in", Act::AgentAt("account")));
    } else if st.phone_available {
        out.extend([label("On this phone"), note("Talk to Violet and build apps with ChatGPT. No Mac needed."),
                    key("Sign in with ChatGPT", Front::None, Fill::Full, Act::AgentAt("signin"))]);
    }
    if st.agent_paired {
        out.push(Piece::Row(Row::new(if st.mac_name.is_empty() { "Your Mac" } else { &st.mac_name }).key("mac").value("Paired").leads(Act::Open(Page::Mac))));
    } else {
        out.extend([label("Violet for Mac"), note("Use Inkling on your Mac or ChatGPT, and get Violet Shield."),
                    key("Pair a Mac", Front::None, if st.phone_available { Fill::Grey } else { Fill::Full }, Act::AgentAt("pair"))]);
    }
    if st.phone_signed_in || st.agent_paired {
        let now = if !st.model.is_empty() { &st.model } else if st.phone_selected { "ChatGPT" } else { "On your Mac" };
        out.extend([label("Brain"), leads(title(Page::Model), now, if st.models.is_empty() || st.phone_selected { Act::AgentAt("model") } else { Act::Open(Page::Model) })]);
    }
    if st.phone_available {
        let voices = fp::look::PHONE_VOICES;
        let saved = fp::look().settings.get("agentVoice");
        out.push(label("Voice"));
        out.push(Piece::Choice {
            key: "agentVoice",
            words: voices.iter().map(|v| {
                let mut name = v.to_string();
                name[..1].make_ascii_uppercase();
                name
            }).collect(),
            chosen: voices.iter().position(|&name| name == saved).unwrap_or(0),
            acts: voices.iter().map(|&name| Act::Set("agentVoice", name.into())).collect(),
        });
    }
    out.extend([label("Talk to Violet"), calls("Use the side button", "agentHold"), calls("Swipe in from the right edge", "agentEdge"),
                label("Permissions"), switch("See the screen", st.screen_access, Act::ScreenAccess(!st.screen_access))]);
    for (cap, words) in [("mic", "Use the microphone"), ("camera", "Use the camera"), ("location", "Use your location")] {
        if let Some(p) = st.powers.iter().flatten().find(|p| p.app == "agent" && p.cap == cap) {
            let on = p.answer != Answer::Deny;
            out.push(switch(words, on, Act::Grant(p.app.clone(), cap, !on)));
        }
    }
    out.push(label("Apps and replies"));
    out.push(wears("Install apps when ready", "agentAutoApps", "on", "off"));
    if st.agent_paired { out.push(wears("Speak replies to Mac messages", "agentSpeakMac", "on", "off")); }
    out
}
/// Who answers, of those one can have, and how long it thinks.
fn models(st: &Status) -> Vec<P> {
    let one = |m: &pages::Model| Piece::Row(Row::new(m.name.clone()).value(m.line.clone()).end(End::Check(m.on)).act(Act::Model(m.id.clone())));
    let (thinks, answer): (Vec<_>, Vec<_>) = st.models.iter().partition(|g| g.label == "Thinking");
    let mut out: Vec<P> = answer.iter().flat_map(|g| &g.rows).filter(|m| m.can).map(one).collect();
    if let Some(steps) = thinks.first().and_then(|g| steps(g)) {
        out.extend([Piece::Gap, Piece::Slider(steps)]);
    }
    out
}
const THINKING: &str = "Thinking";
/// The slider goes by this name, and by how many levels it has: with another model it is another one.
const THINKS: [&str; 7] = ["thinks 2", "thinks 3", "thinks 4", "thinks 5", "thinks 6", "thinks 7", "thinks 8"];
/// How long the chosen model thinks: a slider with a stop for each of its levels, the level's own word at its end. (27 December, late, the owner: "what happened to my requested model thinking
/// level slider that we need?" It was three fields beside each other. In her own field it is a slider as well, with the same words: agent/src/pages/hard.rs.)
fn steps(g: &pages::Models) -> Option<Slide> {
    let all: Vec<&pages::Model> = g.rows.iter().filter(|m| m.can).collect();
    let (key, steps) = (*THINKS.get(all.len().checked_sub(2)?)?, all.len() - 1);
    let chosen = all.iter().position(|m| m.on)?;
    Some(Slide { key, name: THINKING, steps: steps as u32, level: chosen as f32 / steps as f32, says: Says::Words(all.iter().map(|m| m.name.clone()).collect()) })
}
/// The level at such a place of that slider, by its id, if it is another than the one that is chosen. None: `key` is no slider of that kind either.
pub fn thinks_at(key: &str, level: f32, st: &Status) -> Option<Option<String>> {
    let steps = THINKS.iter().position(|k| *k == key)? + 1;
    let mut all = st.models.iter().filter(|g| g.label == "Thinking").flat_map(|g| &g.rows).filter(|m| m.can);
    Some(all.nth((level.clamp(0.0, 1.0) * steps as f32).round() as usize).filter(|m| !m.on).map(|m| m.id.clone()))
}

const CALLS: &str = "Data only. This phone cannot call, text or reach 911.";
fn mobile_says(st: &Status) -> String {
    match st.cell_sim.as_str() {
        "absent" => "No SIM card".into(),
        "pin" => "The SIM card asks for its PIN".into(),
        "puk" => "The SIM card is blocked".into(),
        "error" => "The SIM card cannot be read".into(),
        _ if !st.cell_enabled => "Off".into(),
        _ if st.cell_carrier.is_empty() => "On".into(),
        _ => st.cell_carrier.clone(),
    }
}
/// As Wi-Fi: its switch, and under it who it is connected with.
fn cellular(st: &Status, seen: &Seen) -> Vec<P> {
    let card = |is: &str| Piece::Row(Row::new("SIM card").value(is));
    match st.cell_sim.as_str() {
        "absent" => return vec![card("None"), note("Put one in to go online with it."), note(CALLS)],
        "puk" => return vec![card("Blocked"), note("Your carrier has the PUK that opens it."), note(CALLS)],
        "error" => return vec![card("Cannot be read"), note("Take it out and put it in again."), note(CALLS)],
        "pin" => return pin(card("Locked"), seen, &st.sim_says),
        _ => {}
    }
    let on = st.cell_enabled;
    let mut out = vec![switch(title(Page::Cellular), on, Act::Cellular(!on))];
    if on {
        let there = cell_online(st);
        let (away, fails) = (st.cell_reg == "roaming", st.cell_reg == "denied" || st.cell_state == "error");
        let row = Row::new(if st.cell_carrier.is_empty() { "SIM card" } else { &st.cell_carrier }).key("carrier").line(match (away, st.cell_reg.as_str()) {
            (true, _) => "Abroad: data can cost more",
            (_, "denied") => "It does not let this phone in",
            _ => "",
        });
        out.extend([
            Piece::Label { key: "carrier", text: if there { "Connected" } else if fails { "Not connected" } else { "Connecting" }.into(), going: false },
            Piece::Row(row.end(if there { End::Bars(st.cell_bars) } else if fails { End::None } else { End::Going })),
        ]);
        if there {
            out.push(test(&st.net));
        }
    }
    if let Some(allowed) = st.meter_allowed {
        out.push(switch("Stop at 100 MB a day", allowed, Act::Meter(!allowed)));
    }
    // (for everybody else "Automatic" is right)
    if on && st.cell_sim == "ready" && st.cell_state == "error" {
        out.push(label("If it does not connect"));
        out.extend(access_points(st));
    }
    out.push(note(CALLS));
    out
}
fn pin(card: P, seen: &Seen, says: &str) -> Vec<P> {
    let digits = seen.pin.len();
    vec![
        card,
        Piece::Field { name: String::new(), text: "\u{2022}".repeat(digits), hint: "PIN".into(), caret: false, act: None, pill: None },
        if says.is_empty() { note("After three wrong ones the card is blocked.") } else { Piece::Fault(says.into()) },
        Piece::Pad { acts: (0..12).map(Act::Pin).collect(), ready: digits >= 4, word: "Open" },
    ]
}
fn access_points(st: &Status) -> Vec<P> {
    let chosen = match st.cell_apn.as_str() {
        "fast.t-mobile.com" => 1,
        "wholesale" => 2,
        _ => 0,
    };
    ["Automatic", "fast.t-mobile.com", "wholesale"].into_iter().enumerate().map(|(i, name)| Piece::Row(Row::new(name).end(End::Check(i == chosen)).act(Act::Choose("apnPreset", i)))).collect()
}
/// How fast it is, asked for and answered in the same row.
fn test(net: &Outcome) -> P {
    Piece::Row(tested(net, Act::Retest))
}
/// The same on Wi-Fi's page of a network (wifi/page.rs).
pub fn tested<A>(net: &Outcome, act: A) -> Row<A> {
    let row = Row::new("Test the connection");
    if net.running { row.end(End::Going) } else { row.value(net.says().unwrap_or_default()).act(act) }
}

pub const NOT_ON_HOME: &str = "Not on Home";
/// The applications Home does not show, and that one could miss there (a game lives in the Arcade).
fn away(st: &Status) -> impl Iterator<Item = &Installed> {
    st.installed.iter().chain(&st.built_in).filter(|a| !on_home(st, &a.name) && !games::is_game(&a.name))
}
fn on_home(st: &Status, app: &str) -> bool {
    st.on_home.as_ref().is_none_or(|on| on.contains(app)) || phone::stays_on_home(app)
}
/// Those that were stopped, those one may miss on Home, what they may use; and all of them, each with its page.
fn apps(st: &Status) -> Vec<P> {
    let mut out = Vec::new();
    let mut group = |name: &str, rows: Vec<P>| if !rows.is_empty() { out.push(label(name)); out.extend(rows) };
    group("Stopped", st.frozen.iter().map(|name| Piece::Row(Row::new(titled(st, name)).sign(sign_of(name, &titled(st, name))).end(End::Pill("Let it run")).act(Act::Release(name.clone())))).collect());
    group(NOT_ON_HOME, away(st).map(|a| Piece::Row(Row::new(a.title.clone()).key(format!("away {}", a.name)).sign(sign_of(&a.name, &a.title)).end(End::Pill("Put on Home")).act(Act::OnHome(a.name.clone(), true)))).collect());
    let mut permissions = uses(st);
    if let Some(on) = st.auto_internet {
        permissions.insert(0, switch("Allow internet automatically", on, Act::AutoInternet(!on)));
    }
    group(MAY_USE, permissions);
    let there = |all: &[Installed]| -> Vec<P> { all.iter().map(|a| Piece::Row(one(a))).collect() };
    let none = st.installed.is_empty().then(|| key("Make an app", Front::Ring, Fill::Full, Act::Build));
    group("Yours", there(&st.installed).into_iter().chain(none).collect());
    group("Came with the phone", there(&st.built_in));
    if st.shield_known {
        out.extend([Piece::Gap, leads(title(Page::Shield), if st.shield_on { "On" } else { "Off" }, Act::Open(Page::Shield))]);
    }
    out
}
/// One of them, and behind it its page.
fn one(a: &Installed) -> R {
    Row::new(a.title.clone()).key(format!("app {}", a.name)).sign(sign_of(&a.name, &a.title)).leads(Act::About(Page::App, a.name.clone()))
}
/// What it is called, wherever its name comes from.
fn titled(st: &Status, name: &str) -> String {
    app_named(st, name).map_or_else(|| pages::app_title(name, &st.installed), |a| a.title.clone())
}
/// All there is to say of one: whether it stands on Home, what it may do, how large it is.
fn app(st: &Status, id: &str) -> Vec<P> {
    let Some(a) = app_named(st, id) else { return vec![note("It is not on this phone any more.")] };
    let mut out = Vec::new();
    if let Some(on) = st.on_home.as_ref().map(|on| on.contains(id)).filter(|_| !phone::stays_on_home(id)) {
        out.push(switch("On Home", on, Act::OnHome(id.into(), !on)));
    }
    out.push(leads("Open", "", Act::StartApp(id.into())));
    let may: Vec<P> = st.powers.iter().flatten().filter(|p| p.app == id).map(|p| Piece::Row(grant(p, pages::power_words(p.cap).1.into()))).collect();
    if !may.is_empty() {
        out.push(label("It may"));
        out.extend(may);
    }
    let mine = st.installed.iter().position(|i| i.name == id);
    if a.bytes > 0 || mine.is_some() {
        out.push(Piece::Gap);
    }
    if a.bytes > 0 {
        out.push(Piece::Row(Row::new("Size").value(phone::size(a.bytes))));
    }
    out.extend(mine.map(|i| does("Delete this app", Act::AskDelete(i))));
    out
}
/// One thing an application may do. (On again, it asks the next time: only the system's own question allows.)
fn grant(p: &pages::Power, name: String) -> R {
    let on = p.answer != Answer::Deny;
    Row::new(name).line(if p.answer == Answer::Ask { "Asks first" } else { "" }).end(End::Switch(on)).act(Act::Grant(p.app.clone(), p.cap, !on))
}

pub const MAY_USE: &str = "What they may use";
const DETAILS: &str = "Details";
/// Everything somebody asked for, with how many have it; behind each, who that is.
fn uses(st: &Status) -> Vec<P> {
    let Some(all) = &st.powers else { return Vec::new() };
    let who = |cap: &str| all.iter().filter(|p| p.cap == cap).collect::<Vec<_>>();
    let row = |cap: &str| {
        let (name, _, sign) = pages::power_words(cap);
        let much = who(cap).iter().filter(|p| p.answer == Answer::Allow).count();
        Piece::Row(Row::new(name).key(format!("use {cap}")).sign(Sign::of(sign)).value(if much == 0 { "None".into() } else { count(much, "app") }).leads(Act::About(Page::May, cap.into())))
    };
    pages::PRIVACY.iter().map(|p| p.0).filter(|cap| !who(cap).is_empty()).map(row).collect()
}
fn may(st: &Status, cap: &str) -> Vec<P> {
    st.powers.iter().flatten().filter(|p| p.cap == cap).map(|p| Piece::Row(grant(p, p.title.clone()).key(format!("may {}", p.app)).sign(sign_of(&p.app, &p.title)))).collect()
}
/// The Mac that watches what the applications do, and what it does about it.
fn shield(st: &Status) -> Vec<P> {
    let on = st.shield_on;
    let line = match (on, st.agent_paired, st.shield_linked) {
        (_, false, _) => "Pair a Mac with Violet first",
        (true, _, false) => "The Mac is not there",
        _ => "",
    };
    let mut out = vec![Piece::Row(Row::new(WATCHES).line(line).end(End::Switch(on)).off(!st.agent_paired && !on).act(Act::Shield(!on)))];
    if let Some(chosen) = st.shield_mode.filter(|_| on) {
        out.push(label(BREAKS));
        let ways = [("Only tell my Mac", "Nothing is stopped"), ("Stop it", "If I added it, until I let it run again"), ("Stop any app", "Also those that came with the phone")];
        out.extend(ways.iter().enumerate().map(|(i, (name, line))| Piece::Row(Row::new(*name).line(*line).end(End::Check(i == chosen)).act(Act::Choose("shieldMode", i)))));
    }
    out
}
const WATCHES: &str = "My Mac watches what apps do";
const BREAKS: &str = "When an app breaks a rule";

fn battery(st: &Status) -> Vec<P> {
    let percent = charge(st).percent;
    let (name, line) = pages::battery_tells(st);
    vec![Piece::Level { percent }, Piece::Say { name, line }, leads(DETAILS, "", Act::Open(Page::Measured))]
}
/// What of it is measured, for whoever wants to know that: how it went in the last half hour, and what the phone reads now. (It has a page of its own: on the first one stand two things, how full it is and how long that lasts, and here every
/// figure is another one three seconds later.)
fn measured(st: &Status) -> Vec<P> {
    let r = &st.readings;
    let mut out = vec![label("The last half hour")];
    out.push(st.history.course().map_or_else(|| note("The level cannot be read now."), Piece::Course));
    let from = r.comes_from().map(|from| ("Charged from".to_string(), from.to_string()));
    out.extend([label("Measured now"), Piece::Facts(r.rows().into_iter().map(|(name, value)| (name.to_string(), value)).chain(from).collect())]);
    if r.made_up() {
        out.push(note("This is an emulator: its battery is made up."));
    }
    out
}

/// Show total space used and break it down by category.
fn storage(st: &Status) -> Vec<P> {
    let Some(r) = st.room else { return vec![note("This phone cannot measure its storage yet.")] };
    vec![
        Piece::Used { used: phone::size(r.used()), of: format!("used of {}", phone::size(r.all())), free: format!("{} free", phone::size(r.free())) },
        Piece::Row(Row::new("Files").value(phone::size(r.files - r.files_free))),
        leads("Apps", phone::size(r.apps - r.apps_free), Act::Open(Page::Sizes)),
        Piece::Row(Row::new("System").value(phone::size(r.system))),
        note("The system is there twice: the one that runs, and the one it can go back to."),
        leads(title(Page::Memory), "", Act::Open(Page::Memory)),
    ]
}
/// What is in memory now: how much is used, the applications that run, the largest first, and those that were closed to make room.
fn memory(st: &Status) -> Vec<P> {
    use crate::memory::{format_kib, Pressure};
    let Some(r) = &st.memory else { return vec![note("This phone does not say what its memory holds.")] };
    let mut out = vec![
        Piece::Used { used: format_kib(r.used_kib()), of: format!("used of {}", format_kib(r.pool_kib())), free: format!("{} free", format_kib(r.free_kib)) },
        note(match r.pressure {
            Pressure::Normal => "There is enough room.",
            Pressure::Low => "It gets tight: apps that wait are closed soon.",
            Pressure::Critical => "It is full: apps that wait are closed now.",
        }),
    ];
    if !r.apps.is_empty() {
        out.push(Piece::label("Running"));
        out.extend(r.apps.iter().map(|a| Piece::Row(Row::new(a.title.clone()).key(format!("runs {}", a.owner)).sign(sign_of(&a.owner, &a.title)).line(a.caption()).value(format_kib(a.total_kib())))));
    }
    if !r.closed.is_empty() {
        out.push(Piece::label("Closed to make room"));
        out.extend(r.closed.iter().enumerate().map(|(n, a)| Piece::Row(Row::new(a.title.clone()).key(format!("closed {n} {}", a.name)).sign(sign_of(&a.name, &a.title)).line(a.caption()).value(format_kib(a.kib)))));
    }
    out
}
/// Which of them takes how much, the largest first. (Here it is about what can go: what came with the phone cannot.)
fn sizes(st: &Status) -> Vec<P> {
    let by = |all: &[Installed]| -> Vec<P> {
        let mut all: Vec<&Installed> = all.iter().filter(|a| a.bytes > 0).collect();
        all.sort_by_key(|a| std::cmp::Reverse(a.bytes));
        all.into_iter().map(|a| Piece::Row(one(a).value(phone::size(a.bytes)))).collect()
    };
    [("Yours", by(&st.installed)), ("Came with the phone", by(&st.built_in))].into_iter().filter(|g| !g.1.is_empty()).flat_map(|(name, rows)| std::iter::once(label(name)).chain(rows)).collect()
}

fn problems(st: &Status) -> Vec<P> {
    let (code, tip) = pages::problem(st.incident.as_deref());
    let mut out = vec![
        Piece::Row(Row::new("Latest code").value(code)), note(tip),
    ];
    if st.repeats > 1 {
        out.push(Piece::Row(Row::new("Occurrences").value(st.repeats.to_string())));
    }
    out.push(leads(title(Page::ProblemDetails), "", Act::Open(Page::ProblemDetails)));
    if let Some((name, _, act)) = super::problem_step(code) {
        out.push(leads(name, "", act));
    }
    out.extend([
        note("Only the code and count can survive a restart. Nothing is sent automatically."),
        label("Report from another device"),
        Piece::Row(Row::new("Private email").value("bugs@tellviolet.com")),
        note("For a public report, open Issues in Immortal-Protocols/VioletOS on GitHub. On Mac, choose Report a Problem from the Help menu in Violet Agent."),
        note("Include the code and steps. Leave out private information, passwords and logs."),
    ]);
    if st.incident.is_some() {
        out.push(does("Clear code", Act::AskClearIncident));
    }
    out
}

fn system(st: &Status) -> Vec<P> {
    let says = match update(st) {
        Update::Ready => "Restart to begin".into(),
        Update::Comes(_, share) => format!("{share}%"),
        _ if st.version.zip(st.newest).is_some() => "Up to date".into(),
        _ => String::new(),
    };
    let mut out = vec![Piece::Figure { value: violet_n(st.version), line: model_name(), hold: Some(Act::Open(Page::Dev)) }];
    match update(st) {
        Update::New(v) => out.extend([key(format!("Install Violet {v}"), Front::None, Fill::Full, Act::Install), Piece::Gap]),
        _ => out.push(leads("Software update", says, Act::System(Section::Updates))),
    }
    let clock = pages::time_in(st, st.city).map_or_else(String::new, |t| format!(", {}", t.0));
    out.extend([
        leads(title(Page::Time), format!("{}{clock}", CITIES[st.city.min(CITIES.len() - 1)]), Act::Open(Page::Time)),
        leads(title(Page::Keyboard), written(), Act::Open(Page::Keyboard)),
        leads(title(Page::Problems), "", Act::Open(Page::Problems)),
        Piece::Gap,
        Piece::Keys([("Restart".into(), Act::AskRestart), ("Power off".into(), Act::AskPowerOff)]),
    ]);
    out
}

fn time(st: &Status) -> Vec<P> {
    let (value, line) = pages::time_in(st, st.city).unwrap_or(("\u{2013}:\u{2013}\u{2013}".into(), "It comes from the internet".into()));
    vec![Piece::Figure { value, line, hold: None }, switch("24-hour time", st.all_day, Act::AllDay(!st.all_day)), leads("City", CITIES[st.city.min(CITIES.len() - 1)], Act::AskCity)]
}
/// The cities that begin so (or whose land does), the best of them last, next to the field.
pub fn cities(asked: &str, st: &Status) -> Vec<P> {
    let asked = asked.trim().to_lowercase();
    if asked.is_empty() {
        return Vec::new();
    }
    let begins = |name: &str| name.split([' ', '-']).any(|w| w.to_lowercase().starts_with(&asked)) || name.to_lowercase().starts_with(&asked);
    let mut all: Vec<(u8, usize)> = (0..CITIES.len()).filter_map(|i| Some((if CITIES[i].to_lowercase().starts_with(&asked) { 0 } else if begins(CITIES[i]) { 1 } else if begins(violet::time::land(i)) { 2 } else { return None }, i))).collect();
    all.sort();
    all.truncate(MOST);
    let one = |i: usize| Piece::Row(Row::new(CITIES[i]).line(violet::time::land(i)).value(pages::time_in(st, i).map_or_else(String::new, |t| t.0)).act(Act::City(i)));
    all.into_iter().rev().map(|a| one(a.1)).collect()
}

/// What the keyboard writes now.
fn written() -> &'static str {
    tongue::now().name
}
/// The keyboards that are on this phone, as its own sign lists them (violet::keyboard `choose`); and what it writes and knows.
fn keyboard(st: &Status) -> Vec<P> {
    let (keys, more): (Vec<Board>, Vec<Board>) = st.boards.iter().partition(|b| b.key == boards::KEYS[0].key);
    let mut out: Vec<P> = keys.into_iter().map(|b| Piece::Row(Row::new(b.name).end(End::Check(b.on())).act(Act::Board(b)))).collect();
    out.extend(more.into_iter().map(|b| switch(b.name, b.on(), Act::Board(b))));
    out.extend([Piece::Gap, leads(title(Page::Languages), written(), Act::Open(Page::Languages))]);
    // (names and words it has picked up from whoever writes here: violet/src/keyboard/learned.rs)
    out.push(does("Forget learned words", Act::AskForgetWords));
    out
}
/// Which of them the globe under the keys offers. The last one that is on stays on.
fn languages(st: &Status) -> Vec<P> {
    let is_on = |id: &str| st.tongues.contains(&id);
    let one = |t: &tongue::Tongue| Piece::Row(Row::new(t.name).end(End::Switch(is_on(t.id))).off(is_on(t.id) && st.tongues.len() < 2).act(Act::Tongue(t.id, !is_on(t.id))));
    let (words, letters): (Vec<_>, Vec<_>) = tongue::ALL[1..].iter().partition(|t| t.words.is_some());
    let mut out: Vec<P> = words.into_iter().map(one).collect();
    out.push(note("With both on, the globe on the keyboard also offers the two at once."));
    out.push(label("Letters only"));
    out.extend(letters.into_iter().map(one));
    out.push(note("The phone knows no words in these. It writes what you type."));
    out
}

/// What only helps somebody who repairs the phone, and what only few would set.
fn developers(st: &Status) -> Vec<P> {
    let mut out: Vec<P> = st.dev.iter().flat_map(|(group, facts)| [label(group), Piece::Facts(facts.clone())]).collect();
    if st.cell_available {
        out.push(label("Access point"));
        out.extend(access_points(st));
        out.push(label("IP version"));
        out.push(chooses("ipFamily", &["IPv6", "Both", "IPv4"], match st.cell_ip_mode.as_str() {
            "v4v6" => 1,
            "v4" => 2,
            _ => 0,
        }));
    }
    out.extend([label("Look"), Piece::Slider(slide("seam", st))]);
    out
}

// ---------------------------------------------------------------- the search

/// What else a thing may be called: as other phones call it, and as Settings called it before.
const WORDS: &[(&str, &str)] = &[
    ("Wi-Fi", "wlan network networks internet wireless password join scan"),
    ("Bluetooth", "headphones keyboard mouse pair devices nearby"),
    ("Mobile data", "cellular sim lte 4g carrier connections pin"),
    ("VPN", "wireguard tunnel"),
    ("Test the connection", "speed ping names page round trip network fast"),
    ("Stop at 100 MB a day", "meter limit data control"),
    ("Display", "look appearance light dark theme colours colors brightness screen"),
    ("Dark", "appearance black night light white look theme mode"),
    ("Brightness", "light sun screen display"),
    ("Night light", "night shift blue light filter warm amber evening sunset eyes sleep moon"),
    ("Warmth", "night light blue amber colour"),
    ("Adaptive", "night light ambient sensor"),
    ("Pause", "pause night light resume"),
    ("When the night light is on", "sunset sunrise schedule hours automatic by itself hand"),
    ("Reduce motion", "animations animation move"),
    (TEXT_SIZE, "font letters larger smaller large small read type"),
    ("Home screen", "tiles list layout icons launcher"),
    ("Tiles or a list", "layout home bento index"),
    ("Search field", "home bar"),
    ("Violet\u{2019}s key", "agent button home middle wide right"),
    ("Apps on Home", "missing gone lost add show put back tile"),
    ("Spacing in apps", "gap between tiles everywhere boxes"),
    ("Sound", "touch volume loud quiet silent mute"),
    ("Audio", "speaker mic microphone headset headphones input output"),
    ("Volume", "sound loud quiet silent mute"),
    ("Vibration", "touch signals haptics haptic buzz tap feedback"),
    ("Violet", "agent assistant ai mac summon she"),
    ("Your Mac", "agent violet computer pair unpair"),
    ("Model", "chatgpt gpt ai bro violet who answers"),
    (THINKING, "how long hard she thinks effort model violet"),
    ("Sign in with ChatGPT", "account phone login"),
    ("Pair a Mac", "computer code qr with your"),
    ("Unpair this Mac", "computer remove forget"),
    ("See the screen", "access allow sharing screenshot mac"),
    ("Use the microphone", "violet hear voice talk listen through the microphone"),
    ("Use the camera", "violet see look through the camera"),
    ("Install apps when ready", "agent build automatic by itself new app install apps when they are ready"),
    ("Use the side button", "power key agent summon talk use the side key"),
    ("Swipe in from the right edge", "agent summon open"),
    ("Lock", "passcode finger security privacy screen"),
    ("Passcode", "code pin password lock screen turn off set"),
    ("Change passcode", "code pin password"),
    ("Fingers", "fingerprint finger thumb touch id unlock add"),
    ("Open the phone with a finger", "fingerprint thumb touch id unlock"),
    ("A computer may use this phone", "usb access cable adb debugging"),
    ("Apps", "applications delete remove uninstall installed permissions privacy"),
    (MAY_USE, "app permissions privacy allow microphone camera location position gps internet who"),
    ("Violet Shield", "security protection phone link"),
    (WATCHES, "violet shield phone link security protection"),
    (BREAKS, "violet shield protection monitor enforce strict"),
    ("Battery", "charge charging power per cent percent"),
    (DETAILS, "battery voltage volts current temperature warm charge history measured mah ma"),
    ("Storage", "space memory disk used free full room size files"),
    ("Memory", "ram running apps free closed pressure"),
    ("System", "about phone device information version violetos"),
    ("Report a problem", "bug crash error help support problem failure"),
    ("Software update", "updates version new upgrade download install system"),
    ("Date and time", "clock hour zone city"),
    ("City", "clock zone time where"),
    ("24-hour time", "clock twelve"),
    ("Keyboard", "keys typing globe letters layout"),
    ("Liquid words", "keyboard suggestions"),
    ("More keyboards", "store get new keys"),
    ("Languages", "language keyboard layout qwerty qwertz azerty accents umlauts write"),
    ("English", "language keyboard"),
    ("Deutsch", "german language keyboard umlauts qwertz"),
    ("Français", "french language keyboard francais azerty"),
    ("Español", "spanish language keyboard espanol"),
    ("Italiano", "italian language keyboard"),
    ("Português", "portuguese language keyboard portugues"),
    ("Nederlands", "dutch language keyboard"),
    ("Svenska", "swedish language keyboard"),
    ("Dansk", "danish language keyboard"),
    ("Norsk", "norwegian language keyboard"),
    ("Forget learned words", "keyboard typing autocorrect correction suggestions dictionary reset"),
    ("Restart", "reboot power turn off"),
    ("Power off", "shut down turn off switch"),
    ("For developers", "kernel sel4 temperature current signal sensor address channel relay board debug"),
    ("Access point", "apn carrier"),
    ("IP version", "ipv4 ipv6 apn"),
    ("Hotspot", "share internet tethering"),
    ("Flight mode", "airplane plane"),
];

const SMALL: [&str; 10] = ["a", "and", "for", "in", "my", "of", "on", "the", "to", "your"];

/// How well `name` (and what else it is called) answers `asked`, every word of it: 3 it begins so, 2 its words do, 1 it is also called
/// so, 0 not at all.
fn answers(asked: &str, name: &str) -> u8 {
    let also = WORDS.iter().filter(|w| w.0 == name).map(|w| w.1).collect::<Vec<_>>().join(" ");
    let name = name.to_lowercase();
    if name.starts_with(asked) {
        return 3;
    }
    let words = |t: &str| t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect::<Vec<_>>();
    let (mut asked, own) = (words(asked), words(&name));
    // ("sound and touch": the small words say nothing of the thing)
    if asked.iter().any(|w| !SMALL.contains(&w.as_str())) {
        asked.retain(|w| !SMALL.contains(&w.as_str()));
    }
    let begins = |all: &[String], w: &str| all.iter().any(|x| x.starts_with(w));
    if !asked.is_empty() && asked.iter().all(|w| begins(&own, w)) {
        return 2;
    }
    let also: Vec<String> = words(&also).into_iter().chain(own).collect();
    u8::from(!asked.is_empty() && asked.iter().map(String::len).sum::<usize>() > 2 && asked.iter().all(|w| begins(&also, w)))
}

/// How many are shown: as many as stand over the keyboard.
const MOST: usize = 5;

/// What the pages that hold a device of their own have (Wi-Fi's, Lock's): what can be switched is that switch, the rest leads there.
fn elsewhere(st: &Status) -> Vec<R> {
    let there = |name: &str, under: &str, section: Section| Row::new(name).line(under).act(Act::GotoIn(section, name.into()));
    let mut out = vec![Row::new("Passcode").line("Lock").end(End::Switch(st.passcode)).act(Act::Passcode(if st.passcode { "off" } else { "set" }))];
    if st.passcode {
        out.push(Row::new("Change passcode").line("Lock").act(Act::Passcode("set")));
    }
    if st.fp_ready {
        out.push(there("Fingers", "Lock", Section::Fingerprint));
        out.push(there("Open the phone with a finger", "Lock", Section::Fingerprint));
    }
    if st.usb_here {
        out.push(Row::new("A computer may use this phone").line("Lock").end(End::Switch(st.usb_on)).act(Act::Usb(!st.usb_on)));
    }
    if !matches!(st.vpn.as_str(), "") {
        out.push(there("VPN", "Wi-Fi", Section::Wifi));
    }
    out
}
/// What a choice and boxes beside each other are called, that say it with their form alone.
fn called(key: &str) -> Option<&'static str> {
    Some(match key {
        "home" => "Tiles or a list",
        "agentKey" => "Violet\u{2019}s key",
        "nightWhen" => "When the night light is on",
        "audioInput" => "Microphone",
        "audioOutput" => "Output",
        "ipFamily" => "IP version",
        _ => return None,
    })
}

/// What a search finds, the best of it last, next to the field: a switch and a slider themselves, what they are part of under
/// their name; everything else a row that leads there and lights it up.
pub fn found(asked: &str, st: &Status) -> Vec<P> {
    let asked = asked.trim().to_lowercase();
    if asked.is_empty() {
        return Vec::new();
    }
    let mut all: Vec<(u8, P)> = Vec::new();
    let mut add = |n: u8, piece: P| if n > 0 { all.push((n, piece)) };
    for (group, rows) in groups(st) {
        for r in rows {
            // (what it says now stands on the first page; here it is said where it is)
            add(answers(&asked, &r.name), Piece::Row(r.line(group)));
        }
    }
    let dark = fp::look().settings.dark_appearance();
    add(answers(&asked, "Dark"), Piece::Row(Row::new("Dark").line("Display").end(End::Switch(dark)).act(Act::Set("appearance", if dark { "light" } else { "dark" }.into()))));
    // (what the phone cannot do yet does not stand on the first page; one who asks for it finds out)
    for (p, sign) in [(Page::Hotspot, "hotspot"), (Page::Flight, "plane")] {
        add(answers(&asked, title(p)), Piece::Row(Row::new(title(p)).sign(Sign::Own(sign)).line("Not built yet").act(Act::Open(p))));
    }
    for r in elsewhere(st) {
        add(answers(&asked, &r.name), Piece::Row(r));
    }
    add(answers(&asked, title(Page::Dev)), Piece::Row(Row::new(title(Page::Dev)).line("System").act(Act::Open(Page::Dev))));
    for a in st.installed.iter().chain(&st.built_in) {
        let row = Row::new(a.title.clone()).sign(sign_of(&a.name, &a.title));
        // (one that somebody misses on Home can be put there from here)
        add(answers(&asked, &a.title), Piece::Row(match on_home(st, &a.name) || games::is_game(&a.name) {
            true => row.line("Apps").act(Act::About(Page::App, a.name.clone())),
            false => row.line(NOT_ON_HOME).end(End::Pill("Put on Home")).act(Act::OnHome(a.name.clone(), true)),
        }));
    }
    for p in PAGES.into_iter().filter(|p| !matches!(p, Page::Apps | Page::Storage) && here(*p, st)) {
        let at = heading(p, st, &Seen::default());
        let there = |name: &str, light: &str| Piece::Row(Row::new(name).line(at.clone()).act(Act::Goto(p, light.into())));
        for piece in page(p, st, &Seen::default()) {
            match piece {
                Piece::Label { text, .. } if text == "Access point" => add(answers(&asked, &text), there(&text, &text)),
                Piece::Choice { key, .. } | Piece::Tiles { key, .. } => {
                    if let Some(name) = called(key) {
                        add(answers(&asked, name), there(name, key));
                    }
                }
                // (one of several goes by the name of its page, and a finger does not switch it from here)
                Piece::Row(Row { end: End::Check(_), .. }) => {}
                Piece::Row(r) if r.key == "mac" => add(answers(&asked, "Your Mac").max(answers(&asked, &r.name)), Piece::Row(Row { line: at.clone(), value: String::new(), leads: false, ..r })),
                // (what is so now says nothing of the thing)
                Piece::Row(r) if r.act.is_none() || r.key == "carrier" => {}
                Piece::Row(r) => {
                    let name = r.name.clone();
                    // (one with a page and a switch is that switch here, with what it does next)
                    let (line, act) = if r.also.is_some() { (r.line.clone(), r.also.clone()) } else { (String::new(), r.act.clone()) };
                    let line = if line.is_empty() || name != "Night light" { at.clone() } else { line };
                    add(answers(&asked, &name), Piece::Row(Row { line, act, also: None, leads: false, value: String::new(), ..r }));
                }
                Piece::Slider(slide) => add(answers(&asked, slide.name), Piece::Slider(slide)),
                Piece::Key { word, act: Some(act), .. } if p == Page::Agent => add(answers(&asked, &word), Piece::Row(Row::new(word).line(at.clone()).act(act))),
                Piece::Keys(keys) => keys.into_iter().for_each(|(name, act)| add(answers(&asked, &name), Piece::Row(Row::new(name).line(at.clone()).act(act)))),
                _ => {}
            }
        }
    }
    if st.powers.as_ref().is_some_and(|p| !p.is_empty()) {
        add(answers(&asked, MAY_USE), Piece::Row(Row::new(MAY_USE).line("Apps").act(Act::Goto(Page::Apps, MAY_USE.into()))));
    }
    if st.shield_known {
        for (name, light) in [(title(Page::Shield), ""), (WATCHES, WATCHES), (BREAKS, BREAKS)].into_iter().filter(|(name, _)| *name != BREAKS || st.shield_on && st.shield_mode.is_some()) {
            let line = if name == title(Page::Shield) { "Apps" } else { title(Page::Shield) };
            add(answers(&asked, name), Piece::Row(Row::new(name).line(line).act(Act::Goto(Page::Shield, light.into()))));
        }
    }
    // (a thing and its switch are said once, by the switch; the same thing under the same roof too)
    let name = |p: &P| if let Piece::Row(r) = p { r.name.clone() } else { String::new() };
    let switched: Vec<String> = all.iter().filter(|(_, p)| matches!(p, Piece::Row(r) if matches!(r.end, End::Switch(_)))).map(|(_, p)| name(p)).collect();
    let mut seen: Vec<(String, String)> = Vec::new();
    all.retain(|(_, piece)| {
        let Piece::Row(r) = piece else { return true };
        let is = (r.name.clone(), r.line.clone());
        let new = !seen.contains(&is) && (matches!(r.end, End::Switch(_)) || !switched.contains(&r.name));
        seen.push(is);
        new
    });
    all.sort_by_key(|f| std::cmp::Reverse(f.0));
    all.truncate(MOST);
    all.into_iter().rev().map(|f| f.1).collect()
}

/// Whether the phone has what this page is about.
fn here(page: Page, st: &Status) -> bool {
    match page {
        Page::Cellular => st.cell_available,
        Page::Storage => st.room.is_some(),
        Page::Mac => st.agent_paired,
        _ => true,
    }
}

#[cfg(test)]
#[path = "places_tests.rs"]
mod tests;
