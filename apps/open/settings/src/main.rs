//! Settings: Wi-Fi, Bluetooth, mobile data, the display, sound, Home, Violet and
//! her model, the passcode, the fingers, what each application may do, the
//! applications, battery, storage, the clock's city, restart and power off.
//! Everything but Wi-Fi, Bluetooth, Lock (the fingers) and the software update
//! is a page of the menu (faceplate.rs; in Studio its pages are
//! faceplate/places.rs, made of sheet.rs and studio.rs, under the finger
//! leaf.rs). What stands where, and why: docs/design/os-store/settings.md.
mod battery;
mod before;
mod bluetooth;
mod carry;
mod dev;
mod fingerprint;
mod memory;
mod pages;
mod faceplate;
mod wifi;
mod wifi_ui;
mod fetch;
mod nettest;
mod updates;
mod leaf;
mod night;
mod sheet;
mod signs;
mod stack;
mod studio;
// (how the runtime turns light into dark, as the phone has it: rooms_tests.rs)
#[cfg(test)]
extern crate alloc;
#[cfg(test)]
#[allow(dead_code, unused_imports, unexpected_cfgs)]
#[path = "../../../../runtime/open/motion_draw.rs"]
mod motion_draw;
#[cfg(test)]
#[allow(dead_code)]
#[path = "../../../../runtime/open/turn.rs"]
mod turn;

use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use pages::{Section, Status};
use violet::keyboard::boards;
use violet::device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};
use violet::faceplate::{ask, swipe::{Moved, Swipe}};
use violet::shop::turn::{compose, Slide};
use violet::{Canvas, Fonts, Screen, CITIES};

/// Settings' saved Phone Internet choice, which the runtime restores after a
/// restart (runtime/open/wifi.rs): "on CODE" or "off CODE".
const RELAY_SAVED: &str = "/data/relay";

/// The signs of a pairing code and how many it has (runtime/protocol.rs RELAY_ALPHABET, RELAY_CODE_LEN).
const CODE_SIGNS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const CODE_LEN: usize = 20;
/// A new pairing code: none without random numbers, for the phone's network is only as closed as its code is hard to guess.
fn new_code() -> String {
    use std::io::Read;
    let mut bytes = [0u8; CODE_LEN];
    match std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut bytes)) {
        Ok(()) => bytes.iter().map(|b| CODE_SIGNS[usize::from(b & 31)] as char).collect(),
        Err(_) => String::new(),
    }
}

/// What /data/relay holds: "on CODE" or "off CODE", and " again" while the iPhone still has the code of before.
#[derive(Debug, PartialEq)]
struct Pairing {
    on: bool,
    /// None: there is none, or it is of the time when the network was open. A new one is made, and nothing is turned on with it: the iPhone does not know it.
    code: Option<String>,
    again: bool,
}
impl Pairing {
    fn read(saved: &str) -> Pairing {
        let mut words = saved.split_whitespace();
        let on = words.next() == Some("on");
        let saved = words.next();
        let code = saved.filter(|c| c.len() == CODE_LEN && c.bytes().all(|b| CODE_SIGNS.contains(&b))).map(String::from);
        let again = words.next() == Some("again") || (on && saved.is_some() && code.is_none());
        Pairing { on: on && code.is_some(), code, again }
    }
    fn text(on: bool, code: &str, again: bool) -> String {
        format!("{} {code}{}\n", if on { "on" } else { "off" }, if again { " again" } else { "" })
    }
}

/// Where another app wants Settings to open.
#[derive(Clone, Debug, PartialEq)]
enum Asked {
    /// A page of its own, and whether the update starts at once.
    Section(Section, bool),
    /// What stands on such a page: "iphone", "vpn", "passcode", "usb" (places.rs `section_named`).
    At(Section, String),
    /// A page of the menu: "battery", "storage", "agent", "sound", "display" … (places.rs `by_name`).
    Page(String),
}
fn asked(word: &str) -> Option<Asked> {
    Some(match word.trim() {
        "" | "-" | "error" => return None,
        "wifi" => Asked::Section(Section::Wifi, false),
        "bluetooth" => Asked::Section(Section::Bluetooth, false),
        "output" => Asked::Section(Section::Bluetooth, true),
        "fingerprint" => Asked::Section(Section::Fingerprint, false),
        "updates" => Asked::Section(Section::Updates, false),
        "updates-start" => Asked::Section(Section::Updates, true),
        page => match faceplate::section_named(page).filter(|_| studio::on()) {
            Some(section) => Asked::At(section, page.into()),
            None => Asked::Page(page.into()),
        },
    })
}
/// The page another app asked Settings to open at ("ui.settings", an in-RAM
/// setting; Home sets "wifi", "updates", or "updates-start", the top edge "wifi" or "bluetooth"), taken once.
fn requested() -> Option<Asked> {
    let at = asked(&violet::sys("get ui.settings"))?;
    let _ = violet::sys("set ui.settings -");
    Some(at)
}

/// The applications that came with the phone, by the names the pages use, with their sizes. (Settings itself and the agent are what one
/// has them in hand with: they stand nowhere to be shown or opened from here.)
fn built_in() -> Vec<pages::Installed> {
    let list = std::fs::read_to_string("/apps/.home").unwrap_or_default();
    let mut all: Vec<pages::Installed> = list
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .filter(|(name, _)| !matches!(*name, "settings" | "agent"))
        .map(|(name, title)| pages::Installed { name: name.into(), title: pages::called(name, title), bytes: std::fs::metadata(format!("/apps/{name}")).map_or(0, |m| m.len()) })
        .collect();
    all.sort_by_key(|a| a.title.to_lowercase());
    all
}

fn status(mut history: battery::History) -> Status {
    let sh = violet::fields(&violet::sys("shield"));
    let bt = violet::fields(&violet::sys("bluetooth"));
    let st = violet::fields(&violet::sys("status"));
    let pw = violet::fields(&violet::sys("power"));
    let battery = battery::level(&st, &pw);
    let visible = st.get("focused").is_some_and(|s| s == "1") && !pw.get("screen").is_some_and(|s| s == "0");
    history.record(Instant::now(), if visible { battery } else { -1 });
    // what the shield does is asked only while it is on: the page shows it then alone
    let on = sh.get("on").is_some_and(|v| v == "1");
    let screen = violet::fields(&violet::sys("screen-access status"));
    let usb = violet::fields(&violet::sys("usb"));
    let (fp_ready, fp_enrolled, fp_unlock) = fingerprint::probe_summary();
    let mut out = Status {
        shield_mode: if on { pages::parse_shield_mode(&violet::sys("shield-mode")) } else { None },
        uses: None,
        incident: st.get("incident").cloned(),
        repeats: st.get("repeats").and_then(|s| s.parse().ok()).unwrap_or(0),
        details: Vec::new(),
        usb_phase: st.get("usb_phase").and_then(|s| s.parse().ok()),
        wifi: wifi::App::summary(),
        vpn: violet::sys("vpn status").trim().into(),
        bt_on: bt.get("on").is_some_and(|v| v == "1"),
        bt_missing: bt.get("here").is_some_and(|v| v == "0"),
        bt_open: bt.get("open").is_some_and(|v| v == "1"),
        bt_bonds: bt.get("bonds").and_then(|v| v.parse().ok()).unwrap_or(0),
        shield_known: sh.contains_key("linked"),
        shield_on: sh.get("on").is_some_and(|v| v == "1"),
        shield_linked: sh.get("linked").is_some_and(|v| v == "1"),
        shield_rules: sh.get("rules").and_then(|v| v.parse().ok()).unwrap_or(0),
        frozen: sh.get("frozen").filter(|v| *v != "-").map(|v| v.split(',').map(String::from).collect()).unwrap_or_default(),
        relay: String::new(),
        relay_failure: 0,
        relay_on: false,
        relay_again: false,
        code: String::new(),
        battery,
        readings: battery::Readings::parse(&st, &pw),
        history,
        charge: pw.get("charge").cloned().unwrap_or_default(),
        volume: st.get("volume").and_then(|v| v.parse().ok()).unwrap_or(-1),
        brightness: violet::sys("brightness").trim().parse::<u8>().ok().filter(|&b| b <= 100).unwrap_or(100),
        city: violet::sys("get time.city").parse().ok().filter(|&n: &usize| n < CITIES.len()).unwrap_or(0),
        clock_set: violet::time::network_time().is_some(),
        minute: violet::time::now_utc() / 60,
        installed: pages::parse_installed(&violet::sys("installed")),
        passcode: violet::fields(&violet::sys("passcode")).get("set").is_some_and(|v| v == "1"),
        fp_ready,
        fp_enrolled,
        fp_unlock,
        update_ready: false,
        agent_paired: violet::sys("get agent.ui").starts_with("1|"),
        usb_here: usb.get("here").is_some_and(|v| v == "1"),
        usb_on: usb.get("on").is_some_and(|v| v == "1"),
        screen_access: screen.get("on").is_some_and(|v| v == "1"),
        screen_pair_ready: screen.get("paired").is_some_and(|v| v == "1"),
        screen_save_failed: screen.get("save_failed").is_some_and(|v| v == "1"),
        relay_at: faceplate::relay_host(&violet::sys("get relay")),
        wifi_up: violet::wifi::state().connected != 0,
        all_day: matches!(violet::sys("get time.24h").trim(), "1" | "on" | "true"),
        warm: pw.get("temp_mc").filter(|_| pw.get("sensor").is_some_and(|v| v == "1")).and_then(|v| v.parse::<i32>().ok()).map(|mc| (mc as f32 / 1000.0).round() as i32),
        source: pw.get("source").cloned().unwrap_or_default(),
        charge_ma: pw.get("charge_ma").and_then(|v| v.parse().ok()).unwrap_or(0),
        drain: pages::parse_drain(&pw),
        version: option_env!("VIOLET_SYSTEM_VERSION").and_then(|v| v.trim().parse().ok()),
        newest: violet::sys("get top.update").trim().parse().ok(),
        update: Some(violet::sys("get ui.update")).filter(|u| !u.starts_with("error") && u != "-").unwrap_or_default(),
        ..Status::default()
    };
    out.wifi_off = violet::fields(&violet::sys("wifi")).get("paused").is_some_and(|v| v == "1");
    let get = |key: &str| violet::sys(&format!("get fp.{key}"));
    out.night = pages::Night::of(&violet::sys("night"), &get("nightLight"), &get("nightWhen"), &get("nightHours"), out.clock_set.then(|| pages::minute_of_day(out.minute, out.city)).flatten(), out.all_day);
    out.tongues = violet::keyboard::tongue::on().iter().map(|t| t.id).collect();
    out.boards = [&boards::KEYS[..], &boards::MORE].iter().flat_map(|all| boards::here(all)).collect();
    out.model = pages::plain(&violet::sys("get agent.model"));
    out.models = std::fs::read_to_string("/tmp/.agent-models.json").map(|t| pages::parse_models(&t)).unwrap_or_default();
    out.meter_allowed = violet::fields(&violet::sys("meter")).get("allowed").map(|s| s == "1");
    pages::cellular_status_parse(&mut out, &violet::sys("cellular"));
    out
}

/// What Home says of its tiles, and what was switched since: written here and in My Violet, done by Home when it is seen again (home/src/edit.rs `wanted`).
const TILES: &str = "/tmp/.home-tiles";
const WANTS: &str = "/tmp/.home-wants";
/// Every application goes by the name Home shows: the one somebody gave it ("fp.names.ID=…", a space is a `+`), else the phone's own for it.
fn named(built_in: &mut [pages::Installed], installed: &mut [pages::Installed]) {
    let given = violet::top::all("get-prefix fp.names.");
    let given = given.lines().filter_map(|l| l.trim().strip_prefix("fp.names.")?.split_once('=')).filter(|(_, n)| !matches!(n.trim(), "" | "-"));
    let given: std::collections::HashMap<&str, String> = given.map(|(id, n)| (id, n.trim().replace('+', " ").replace("%2B", "+").replace("%25", "%"))).collect();
    for a in built_in.iter_mut().chain(installed) {
        a.title = given.get(a.name.as_str()).cloned().unwrap_or_else(|| pages::called(&a.name, &a.title));
    }
}

fn relay_state(s: &mut Status) {
    let r = violet::fields(&violet::sys("relay"));
    s.relay = r.get("state").cloned().unwrap_or_else(|| "unavailable".into());
    s.relay_failure = r.get("failure").and_then(|v| v.parse().ok()).unwrap_or(0);
}

struct App {
    menu: faceplate::Menu,
    section: Section,
    status: Status,
    wifi: wifi::App,
    bt: bluetooth::App,
    updates: updates::App,
    fp: fingerprint::App,
    code: String,
    relay_on: bool,
    /// The code was replaced by one the iPhone does not have (`Pairing::again`).
    relay_again: bool,
    /// The system's keypad was asked to set or remove the passcode: what it was before.
    passcode_asked: Option<(&'static str, bool)>,
    screen_access_asked: bool,
    /// The application deleted last, by its name and its title, for whoever wants it back.
    deleted: Option<(String, String)>,
    /// USB access went off and that was not saved.
    usb_unsaved: bool,
    /// The connection test (Settings › Mobile data › Test the connection).
    test: nettest::Test,
    /// The applications that came with the phone: they do not change while it runs.
    built_in: Vec<pages::Installed>,
    /// Who was turned on again on App permissions: asked the next time, and shown there until then.
    asks: Vec<(String, &'static str)>,
    /// How much room there was, and when that was asked: it is a walk through Storage, and it changes slowly.
    room: Option<(Option<pages::Room>, Instant)>,
    /// What the phone says is still to be asked for: a page is on its way off the menu (`go_back`).
    late: bool,
    /// Since when it has not been online, by none of its ways.
    offline: Option<Instant>,
    /// The SIM card was given a PIN: when.
    pin_given: Option<Instant>,
    /// The model, or how long it thinks, that was chosen here last, and when: until the agent's list says so too it is said here.
    model_asked: Option<(String, Instant)>,
}

/// The agent takes so long at the most to write its list anew.
const MODEL_TAKES: Duration = Duration::from_secs(4);
/// So long without a network is something to be told: a phone that wakes is not online for a moment.
const OFFLINE: Duration = Duration::from_secs(12);
/// A SIM card that still asks for its PIN after so long was given a wrong one.
const PIN_TAKES: Duration = Duration::from_secs(5);

impl App {
    /// Keep the choice and the code; false when /data could not take them.
    fn keep_relay(&self) -> bool {
        std::fs::write(RELAY_SAVED, Pairing::text(self.relay_on, &self.code, self.relay_again)).is_ok()
    }

    fn save_relay(&mut self) {
        if !self.keep_relay() {
            self.menu.tell("Could not save the code", "");
        }
    }

    fn go(&mut self, section: Section) {
        println!("settings: {:?}", section);
        self.section = section;
        if section == Section::Menu {
            self.menu.reset();
        }
        self.late = false;
        self.refresh();
        if section == Section::Wifi {
            self.wifi.enter();
        }
        if section == Section::Bluetooth {
            self.bt.enter();
        } else {
            self.bt.leave();
        }
        if section == Section::Updates {
            self.updates.enter();
        }
        if section == Section::Fingerprint {
            self.fp.enter(self.status.passcode);
        } else {
            self.fp.leave();
        }
    }

    fn refresh(&mut self) {
        self.status = status(std::mem::take(&mut self.status.history));
        if self.status.screen_save_failed {
            self.menu.tell("Screen access stayed off", "The permission could not be saved");
        }
        if self.section == Section::Menu || studio::on() {
            relay_state(&mut self.status);
        }
        // the application whose page is open: what it may use
        self.status.uses = self.menu.app().map(|name| {
            let answer = violet::sys(&pages::uses_command(&name));
            pages::Uses { may: pages::parse_uses(&answer), all: pages::parse_answers(&answer), name }
        });
        if studio::on() {
            self.status.built_in.clone_from(&self.built_in);
            named(&mut self.status.built_in, &mut self.status.installed);
            self.status.room = self.room();
            let file = |path: &str| std::fs::read_to_string(path).unwrap_or_default();
            self.status.on_home = pages::parse_home(&file(TILES), &file(WANTS));
            self.status.offline = self.is_offline();
            self.status.sim_says = self.sim_says();
        }
        self.model_asked.take_if(|(_, at)| at.elapsed() > MODEL_TAKES);
        if let Some((id, _)) = &self.model_asked {
            pages::choose(&mut self.status.models, id);
        }
        self.usb_unsaved &= !self.status.usb_on;
        self.status.usb_unsaved = self.usb_unsaved;
        self.status.relay_on = self.relay_on;
        self.status.relay_again = self.relay_again;
        self.status.code = self.code.clone();
        self.status.update_ready = self.updates.ready();
        self.status.net = self.test.outcome();
        // Memory open: pool usage, per-app memory, pressure and recent closings
        if self.section == Section::Menu && self.menu.on_details() {
            self.status.details = pages::problem_details(&violet::sys("incident details"));
        }
        if self.menu.on_memory() {
            self.status.memory = memory::read(&self.status.installed);
        }
        // Privacy open: every application's answers (runtime/open/manifest.rs `consents`)
        if self.menu.on_privacy() {
            self.status.auto_internet = match violet::sys("auto-internet").trim() {
                "on" => Some(true),
                "off" => Some(false),
                _ => None,
            };
            self.status.consents = pages::parse_consents(&violet::sys("consents"), &self.status.installed);
            let answered = |a: &(String, &str)| self.status.consents.iter().flatten().any(|c| c.name == a.0 && c.cap == a.1);
            self.asks.retain(|a| !answered(a));
            self.status.asks.clone_from(&self.asks);
            if studio::on() {
                let all: Vec<pages::Installed> = self.status.installed.iter().chain(&self.status.built_in).cloned().collect();
                self.status.powers = pages::parse_powers(&violet::top::all("consents"), &all);
            }
        }
        if studio::on() && self.section == Section::Menu && self.menu.rooms.page() == faceplate::Page::Dev {
            self.status.dev = dev::facts(&self.status, &mut self.fp, &self.bt);
        }
        self.see();
    }

    /// By none of its ways, and not only for a moment.
    fn is_offline(&mut self) -> bool {
        let st = &self.status;
        let on = st.wifi_up || st.cell_enabled && faceplate::cell_online(st) || st.relay == "online";
        self.offline = if on { None } else { self.offline.or_else(|| Some(Instant::now())) };
        self.offline.is_some_and(|at| at.elapsed() > OFFLINE)
    }
    /// What there is to say of the PIN the SIM card was given last.
    fn sim_says(&mut self) -> String {
        if self.status.cell_sim != "pin" {
            self.pin_given = None;
        }
        match self.pin_given {
            Some(at) if at.elapsed() > PIN_TAKES => "That was not its PIN.".into(),
            _ => String::new(),
        }
    }
    /// The pages that hold a device of their own are told what the menu knows that stands on them too. Whether that is another than before.
    fn see(&mut self) -> bool {
        let st = &self.status;
        let wifi = wifi::Sees { relay: st.relay.clone(), relay_on: self.relay_on, relay_again: self.relay_again, relay_failed: st.relay_failure != 0, relay_problem: pages::relay_problem(st.relay_failure), code: self.code.clone(), vpn: st.vpn.clone(), net: self.test.outcome() };
        let lock = fingerprint::Sees { usb_here: st.usb_here, usb_on: st.usb_on, usb_unsaved: self.usb_unsaved };
        self.fp.passcode_set = st.passcode;
        let same = self.wifi.sees == wifi && self.fp.sees == lock;
        (self.wifi.sees, self.fp.sees) = (wifi, lock);
        !same
    }
    /// The same while such a page is in view: what of it changes there is asked for alone.
    fn look(&mut self) -> bool {
        if self.section == Section::Wifi {
            relay_state(&mut self.status);
            self.status.vpn = violet::sys("vpn status").trim().into();
        } else if self.section == Section::Fingerprint {
            let usb = violet::fields(&violet::sys("usb"));
            self.status.usb_on = usb.get("on").is_some_and(|v| v == "1");
        }
        self.see()
    }

    fn room(&mut self) -> Option<pages::Room> {
        let old = self.room.as_ref().is_none_or(|(_, at)| at.elapsed() > Duration::from_secs(20));
        if old {
            self.room = Some((pages::Room::parse(&violet::sys("storage")), Instant::now()));
        }
        self.room.and_then(|r| r.0)
    }

    /// Open where another app asked for. False: there is no such page.
    fn open_at(&mut self, at: Asked) -> bool {
        match at {
            Asked::Section(Section::Bluetooth, _) if studio::on() && self.status.bt_missing => self.open_at(Asked::Page("no-bluetooth".into())),
            Asked::Section(section, start) => {
                self.go(section);
                if start && section == Section::Bluetooth { self.bt.show_output(); }
                if start && section == Section::Updates {
                    self.updates.start();
                }
                true
            }
            Asked::At(section, name) => {
                let name = match name.as_str() {
                    "iphone" => wifi::RELAY,
                    "vpn" => "VPN",
                    "usb" => "A computer may use this phone",
                    _ => "Passcode",
                };
                self.go(section);
                self.find(name);
                true
            }
            Asked::Page(name) => {
                if self.section != Section::Menu {
                    self.go(Section::Menu);
                }
                let there = self.menu.show(&name, &self.status);
                if there {
                    // (some pages ask for more than the first one)
                    self.refresh();
                }
                there
            }
        }
    }

    /// What was looked for on a page that holds a device of its own is lit, or open.
    fn find(&mut self, name: &str) {
        match self.section {
            Section::Wifi => self.wifi.find(name),
            Section::Fingerprint => self.fp.find(name),
            _ => {}
        }
    }

    /// What moves by itself on the page in view (a sign, the ring), while nothing else does.
    fn lively(&self) -> Vec<violet::Rect> {
        match self.section {
            Section::Menu if studio::on() => self.menu.rooms.lively(&self.status),
            Section::Wifi if studio::on() => self.wifi.lively(),
            Section::Bluetooth if studio::on() => self.bt.lively(),
            Section::Updates if studio::on() => self.updates.lively(),
            Section::Fingerprint if studio::on() => self.fp.lively(),
            _ => Vec::new(),
        }
    }

    /// How long a frame of that stands.
    fn breath(&self) -> Duration {
        if studio::on() && self.section == Section::Updates && self.updates.flies() { BREATH / 2 } else { BREATH }
    }

    /// The pages of the section in view, where it has its own, in Studio: its first one, and one that may lie over it.
    fn pages(&mut self) -> Option<&mut stack::Stack> {
        match self.section {
            _ if !studio::on() => None,
            Section::Menu => None,
            Section::Wifi => Some(&mut self.wifi.pages),
            Section::Bluetooth => Some(&mut self.bt.pages),
            Section::Updates => Some(&mut self.updates.pages),
            Section::Fingerprint => Some(&mut self.fp.pages),
        }
    }
    fn over(&mut self) -> bool {
        self.pages().is_some_and(|p| p.over())
    }
    /// A page was opened (true) or left (false) since the last frame.
    fn take_slide(&mut self) -> Option<bool> {
        if self.section == Section::Menu { self.menu.take_slide() } else { self.pages()?.take_slide() }
    }
    /// How long until something happens by itself on the page in view.
    fn wait(&mut self) -> Option<Duration> {
        match self.section {
            Section::Menu => self.menu.wait(),
            Section::Wifi if studio::on() => self.wifi.wait(),
            Section::Fingerprint if studio::on() => self.fp.wait(),
            _ => self.pages()?.wait(),
        }
    }

    /// What a touch on the menu asked for.
    fn act(&mut self, action: faceplate::Action) {
        use faceplate::Action;
        match action {
            Action::System(section) => self.go(section),
            Action::GotoIn(section, name) => {
                self.go(section);
                self.find(&name);
            }
            Action::Install => {
                self.go(Section::Updates);
                self.updates.ask_install();
            }
            Action::Online => {
                let answer = violet::sys("wifi resume");
                println!("settings: Wi-Fi on -> {}", answer.trim());
                self.refresh();
            }
            Action::Pin(digits) => {
                // (whether it was the right one is seen by what the card asks for then)
                let answer = violet::sys(&format!("cellular pin {digits}"));
                match answer.trim() {
                    "ok" => self.pin_given = Some(Instant::now()),
                    "error busy" => self.menu.tell("The SIM card is busy", "Try again in a moment"),
                    _ => self.menu.tell("The SIM card did not take it", "Try again in a moment"),
                }
                self.refresh();
            }
            // Home does it when it is seen again
            Action::OnHome(name, on) => {
                let wants = std::fs::read_to_string(WANTS).unwrap_or_default() + if on { "+ " } else { "- " } + &name + "\n";
                println!("settings: {name} {}", if on { "on Home" } else { "off Home" });
                if std::fs::write(WANTS, wants).is_err() {
                    let title = pages::app_title(&name, &self.status.installed);
                    self.menu.tell(format!("Could not change {title}"), "Try again in a moment");
                }
                self.refresh();
            }
            // (it comes out of what was touched, and goes back into it: faceplate/leads.rs)
            Action::Start(name) => {
                if !violet::faceplate::leads::to(&name) && violet::sys(&format!("open /apps/{name}")).trim().starts_with("error") {
                    self.menu.tell("It could not be opened", "Try again in a moment");
                }
            }
            Action::Brightness(pct) => self.set_brightness(pct),
            Action::PreviewWarmth(pct) => {
                self.status.night.warm = pct;
                let _ = violet::sys(&format!("warm {pct}"));
            }
            Action::NightSetting(key, value) => {
                let saved = |name| violet::sys(&format!("set fp.{name} {value}")).trim() == "ok";
                if !saved(key) || (key == "nightHours" && !saved("nightWhen")) {
                    self.menu.tell("Could not save Night light", "Try again in a moment");
                }
                self.refresh();
            }
            // (she comes out of the row that was touched: faceplate/leads.rs)
            Action::OpenAgent => {
                let _ = violet::faceplate::request_open("agent");
            }
            Action::AgentAt(at) => {
                let _ = violet::sys(&format!("set ui.agent {at}"));
                let _ = violet::faceplate::request_open("agent");
            }
            Action::Model(id) => {
                let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis();
                if violet::sys(&format!("set agent.cmd settings{ms}:model={id}")).trim() != "ok" {
                    self.menu.tell("Could not change the model", "Try again in a moment");
                } else {
                    self.model_asked = Some((id, Instant::now()));
                }
                self.refresh();
            }
            Action::AllDay(on) => {
                if violet::sys(if on { "set time.24h 1" } else { "set time.24h 0" }).trim() != "ok" {
                    self.menu.tell("Could not change the clock", "Try again in a moment");
                }
                self.refresh();
            }
            Action::ForgetWords => {
                // (each application keeps its own words, and drops what it learned under another number: violet/src/keyboard/learned.rs)
                let number: u32 = violet::sys("get fp.forgot").trim().parse().unwrap_or(0);
                if violet::sys(&format!("set fp.forgot {}", number.wrapping_add(1))).trim() != "ok" {
                    self.menu.tell("Could not forget them", "Try again in a moment");
                }
            }
            Action::Restart => {
                let answer = violet::sys("power reboot");
                println!("settings: restart -> {answer}");
                if answer != "ok" {
                    self.menu.tell("Could not restart", "Try again in a moment");
                }
            }
            Action::UnpairAgent => {
                let answer = violet::sys("agent-unpair");
                if answer.trim() == "ok" {
                    let _ = violet::sys("open /apps/agent");
                } else {
                    self.menu.tell("Could not unpair", "Try again in a moment");
                }
            }
            Action::VpnOpen => {
                let answer = violet::sys("open /apps/wireguard");
                if answer.trim().starts_with("error") { self.menu.tell("WireGuard is unavailable", ""); }
            }
            Action::VpnStop => {
                if violet::sys("vpn stop").trim() != "ok" { self.menu.tell("Could not disconnect VPN", ""); }
                self.refresh();
            }
            Action::Sound => self.refresh(),
            Action::Shield(on) => {
                let answer = violet::sys(if on { "shield-link on" } else { "shield-link off" });
                println!("settings: Violet Shield {} -> {answer}", if on { "on" } else { "off" });
                match answer.as_str() {
                    "ok saved" => {}
                    "ok unsaved" => self.menu.tell("Could not save", "this lasts until a restart"),
                    _ => self.menu.tell("Could not change Violet Shield", ""),
                }
                self.refresh();
            }
            Action::ScreenAccess(on) => {
                let answer = violet::sys(if on { "screen-access on" } else { "screen-access off" });
                match answer.as_str() {
                    "pending" => self.screen_access_asked = true,
                    "ok" => {}
                    "error revocation not saved" => self.menu.tell("Screen access is off for now", "Could not save Off for the next restart"),
                    "error pair first" => self.menu.tell("Pair Violet Agent with your Mac first", ""),
                    _ => self.menu.tell("Could not change screen access", "Try again in a moment"),
                }
                self.refresh();
            }
            // On is Display's question, over this screen: what came of it is read when Settings is
            // in front again. Off needs nothing.
            Action::Usb(on) => {
                let answer = violet::sys(if on { "usb on" } else { "usb off" });
                println!("settings: usb access {} -> {answer}", if on { "on" } else { "off" });
                match answer.as_str() {
                    "ok" => self.usb_unsaved = false,
                    "ok pending" => {}
                    "error not saved" => self.usb_unsaved = true,
                    "error no storage" => self.menu.tell("Could not change USB access", "This phone has no storage to keep it on"),
                    _ => self.menu.tell("Could not change USB access", "Try again in a moment"),
                }
                self.refresh();
            }
            Action::Relay(on) => {
                let answer = if on { violet::sys(&format!("relay on {}", self.code)) } else { violet::sys("relay off") };
                if answer == "ok" {
                    self.relay_on = on;
                    self.relay_again &= !on;
                    self.save_relay();
                    println!("settings: phone internet {}", if on { "on" } else { "off" });
                } else {
                    self.menu.tell("The radio is busy", "try again in a moment");
                }
                self.refresh();
            }
            Action::AutoInternet(on) => {
                if violet::sys(if on { "auto-internet on" } else { "auto-internet off" }).trim() != "ok" {
                    self.menu.tell("Could not save internet setting", "Try again in a moment");
                }
                self.refresh();
            }
            Action::Meter(on) => {
                let answer = violet::sys(if on { "meter allow" } else { "meter revoke" });
                if answer == violet::TOUCH_THE_PHONE {
                    let (title, note) = violet::A_HAND_LINES;
                    self.menu.tell(title, note);
                } else if answer != "ok" {
                    self.menu.tell("Could not save permission", "Try again in a moment");
                }
                self.refresh();
            }
            Action::Cellular(on) => {
                let answer = violet::sys(if on { "cellular on" } else { "cellular off" });
                println!("settings: cellular {} -> {answer}", if on { "on" } else { "off" });
                if answer != "ok" {
                    self.menu.tell("Could not change Mobile data", "");
                }
                self.refresh();
            }
            Action::CellularApnPreset(i) => {
                let cmd = match i {
                    1 => "cellular apn fast.t-mobile.com v6",
                    2 => "cellular apn wholesale v4",
                    _ => "cellular apn auto",
                };
                if violet::sys(cmd) != "ok" {
                    self.menu.tell("Could not update APN", "");
                }
                self.refresh();
            }
            Action::CellularIpFamily(i) => {
                let fam = match i {
                    1 => "v4v6",
                    2 => "v4",
                    _ => "v6",
                };
                let apn = if self.status.cell_apn.is_empty() { "fast.t-mobile.com" } else { &self.status.cell_apn };
                if violet::sys(&format!("cellular apn {apn} {fam}")) != "ok" {
                    self.menu.tell("Could not update IP version", "");
                }
                self.refresh();
            }
            Action::NewCode => {
                self.code = new_code();
                self.save_relay();
                self.refresh();
            }
            Action::City(i) => {
                if violet::sys(&format!("set time.city {i}")) == "ok" {
                    self.status.city = i;
                    println!("settings: time city {}", CITIES[i]);
                }
            }
            Action::RestoreHome(name) => {
                let answer = violet::sys(&format!("set home.restore {name}"));
                if answer == "ok" {
                    let opened = violet::sys("home");
                    if opened != "ok" {
                        self.menu.tell("Could not open Home", opened.trim());
                    }
                } else {
                    self.menu.tell("Could not show the app on Home", answer.trim());
                }
            }
            Action::Uninstall(names) => {
                for name in &names {
                    let title = self.status.installed.iter().find(|a| &a.name == name).map_or(name.clone(), |a| a.title.clone());
                    // (one alone can be taken back for a while: the top edge says so)
                    let answer = violet::sys(&format!("uninstall {name}{}", if names.len() == 1 && studio::on() { " undo" } else { "" }));
                    println!("settings: uninstall {name} -> {answer}");
                    match answer.trim() {
                        said @ ("ok undo" | "ok") if studio::on() => {
                            ask::deleted(name, &title, said == "ok undo");
                            self.deleted = Some((name.clone(), title));
                        }
                        "ok" => {}
                        why => self.menu.tell(format!("Could not delete {title}"), why),
                    }
                }
                self.refresh();
                // its own page goes when the application has gone (handset.js `appdel`)
                if self.menu.app().is_some_and(|open| !self.status.installed.iter().any(|a| a.name == open)) {
                    self.menu.back();
                    self.refresh();
                }
            }
            Action::App => self.refresh(),
            Action::May(name, cap, allow) => {
                let answer = violet::sys(&pages::may_command(&name, cap, allow));
                println!("settings: {name} may use {cap}: {allow} -> {answer}");
                self.refresh();
            }
            Action::ShieldMode(i) => {
                let (_, word, _) = pages::SHIELD_MODES[i.min(pages::SHIELD_MODES.len() - 1)];
                let answer = violet::sys(&format!("shield-mode {word}"));
                println!("settings: shield mode {word} -> {answer}");
                match answer.as_str() {
                    "ok saved" => {}
                    "ok unsaved" => self.menu.tell("Could not save", "this lasts until a restart"),
                    _ => self.menu.tell("Could not change Violet Shield", ""),
                }
                self.refresh();
            }
            Action::Release(name) => {
                let answer = violet::sys(&format!("shield-release {name}"));
                println!("settings: release {name} -> {answer}");
                // (handset.js `release`: the notice "{name} · runs again")
                if answer == "ok" {
                    self.menu.tell(name, "runs again");
                } else {
                    self.menu.tell(format!("Could not release {name}"), "");
                }
                self.refresh();
            }
            Action::Lock => {
                // the system's lock screen takes the screen (sysui.rs: Settings in front)
                let answer = violet::sys("lock");
                println!("settings: lock now -> {answer}");
            }
            // The runtime takes the screen and asks for the digits itself; Settings hears
            // FOCUS_GAINED when it is done, and says what changed.
            Action::Passcode(kind) => {
                let answer = violet::sys(&format!("passcode {kind}"));
                println!("settings: passcode {kind} -> {answer}");
                if answer == "ok" {
                    self.passcode_asked = Some((kind, self.status.passcode));
                } else {
                    self.menu.tell("Could not start", "try again");
                }
            }
            Action::NetTest => {
                // (without a network there is nothing to test: the page says what to turn on)
                self.refresh();
                if faceplate::has_network(&self.status) {
                    self.test.start();
                    self.refresh();
                }
            }
            Action::Consent(name, cap, allow) => {
                let answer = violet::sys(&pages::may_command(&name, cap, allow));
                println!("settings: {name} {cap}: {} -> {answer}", if allow { "asks again" } else { "taken back" });
                let title = pages::app_title(&name, &self.status.installed);
                if answer != "ok" {
                    self.menu.tell(format!("Could not change {title}"), "");
                } else if allow {
                    self.asks.retain(|a| a != &(name.clone(), cap));
                    self.asks.push((name, cap));
                    if !studio::on() {
                        self.menu.tell(title, "asks the next time it needs it");
                    }
                }
                self.refresh();
            }
            Action::ClearIncident => {
                if violet::sys("incident clear") != "ok" {
                    self.menu.tell("Could not clear the code", "Try again on the phone");
                }
                self.refresh();
            }
            Action::PowerOff => {
                println!("settings: powering off");
                let answer = violet::sys("power off");
                // Still here: the phone did not go down.
                println!("settings: power off -> {answer}");
                if answer != "ok" {
                    self.menu.tell("Could not power off", "");
                }
            }
        }
    }

    fn set_brightness(&mut self, pct: u8) {
        let pct = pct.clamp(5, 100);
        if let Ok(applied) = violet::sys(&format!("brightness {pct}")).trim().parse::<u8>() {
            self.status.brightness = applied;
        } else {
            self.status.brightness = pct;
        }
        println!("settings: brightness {}%", self.status.brightness);
    }

    /// The page in view is over another and can be drawn back from the left edge: a page of
    /// the menu over another, or Wi-Fi, Bluetooth and Updates (pages over the menu) at their
    /// first page.
    fn can_go_back(&mut self) -> bool {
        if self.over() {
            return true;
        }
        match self.section {
            Section::Menu => self.menu.deep(),
            Section::Wifi => self.wifi.at_top(),
            Section::Bluetooth => self.bt.at_top(),
            Section::Updates => self.updates.at_top(),
            Section::Fingerprint => self.fp.at_top(),
        }
    }

    /// The page in view.
    fn draw(&self, cv: &mut Canvas, fonts: &Fonts) {
        match self.section {
            Section::Menu => self.menu.draw(cv, &self.status, fonts),
            Section::Wifi => self.wifi.draw(cv, fonts),
            Section::Bluetooth => self.bt.draw(cv, fonts),
            Section::Updates => self.updates.draw(cv, fonts),
            Section::Fingerprint => self.fp.draw(cv, fonts),
        }
    }

    /// The page in view, nothing on it pressed.
    fn draw_unpressed(&mut self, cv: &mut Canvas, fonts: &Fonts) {
        let st = self.status.clone();
        match self.section {
            Section::Menu => self.menu.draw_unpressed(cv, &st, fonts),
            Section::Wifi => self.wifi.draw(cv, fonts),
            Section::Bluetooth => self.bt.draw(cv, fonts),
            Section::Updates => self.updates.draw(cv, fonts),
            Section::Fingerprint => self.fp.draw(cv, fonts),
        }
    }

    /// The page under the one in view, as it stands.
    fn draw_under(&mut self, cv: &mut Canvas, fonts: &Fonts) {
        let st = self.status.clone();
        let over = self.over();
        match self.section {
            Section::Menu => self.menu.draw_under(cv, &st, fonts),
            Section::Wifi if over => self.wifi.draw_under(cv),
            Section::Bluetooth if over => self.bt.draw_under(cv),
            Section::Fingerprint if over => self.fp.draw_under(cv),
            _ => self.menu.draw_unpressed(cv, &st, fonts),
        }
    }

    /// The finger that is down may still swipe the page back, wherever on it that is: it has not begun to scroll, and it is on nothing
    /// that goes sideways itself.
    fn free(&mut self) -> bool {
        if self.section == Section::Menu { self.menu.free() } else { self.pages().is_some_and(|p| p.free()) }
    }

    /// The finger that is down now draws the page back: nothing it touched is pressed.
    fn cancel_touch(&mut self) {
        match self.section {
            Section::Menu => self.menu.cancel_touch(),
            Section::Wifi => self.wifi.cancel_touch(),
            Section::Bluetooth => self.bt.cancel_touch(),
            Section::Updates => self.updates.cancel_touch(),
            Section::Fingerprint => self.fp.cancel_touch(),
        }
    }

    /// Back to the page under the one in view, at once (the drag back let it go).
    fn go_back(&mut self) {
        let over = self.over();
        match self.section {
            Section::Menu => {
                self.menu.back();
                let _ = self.menu.take_slide();
            }
            Section::Wifi if over => self.wifi.left(),
            Section::Bluetooth if over => self.bt.left(),
            Section::Fingerprint if over => self.fp.left(),
            _ => {
                // (`go`, but what the phone says is asked for when the page has gone, `came`: it is some thirty questions, and the first picture after the
                // finger lifted waited for them)
                println!("settings: {:?}", Section::Menu);
                self.section = Section::Menu;
                self.menu.reset();
                self.bt.leave();
                self.fp.leave();
                self.late = true;
            }
        }
    }
    /// The page that was drawn away has gone.
    fn came(&mut self) {
        if std::mem::take(&mut self.late) {
            self.refresh();
        }
    }

    /// True when the screen needs drawing.
    fn touch(&mut self, kind: u16, x: i32, y: i32) -> bool {
        match self.section {
            Section::Menu => {
                let status = self.status.clone();
                if let Some(action) = self.menu.touch(&status, kind, x, y) {
                    self.act(action);
                }
                // (a touch-down is drawn too: a row or key shows its press the moment the finger lands)
            }
            Section::Updates => {
                self.updates.touch(kind, x, y, self.menu.stamp);
                if self.updates.exit {
                    self.go(Section::Menu);
                }
            }
            Section::Wifi => {
                self.wifi.touch(kind, x, y, self.menu.stamp);
                if let Some(action) = self.wifi.wants.take() {
                    self.act(action);
                }
                if self.wifi.exit {
                    self.go(Section::Menu);
                }
            }
            Section::Bluetooth => {
                self.bt.touch(kind, x, y, self.menu.stamp);
                if let Some(action) = self.bt.wants.take() {
                    self.act(action);
                }
                if self.bt.exit {
                    self.go(Section::Menu);
                }
            }
            Section::Fingerprint => {
                self.fp.touch(kind, x, y, self.menu.stamp);
                if let Some(kind) = self.fp.pending_passcode.take() {
                    self.act(faceplate::Action::Passcode(kind));
                }
                if let Some(action) = self.fp.wants.take() {
                    self.act(action);
                }
                if self.fp.exit {
                    self.go(Section::Menu);
                }
            }
        }
        true
    }
}

/// The pages that move, as Settings' loop keeps them: one on its way by itself (`slide`) or with the finger that has it (`swipe`: from the left edge or from anywhere else on
/// the page, but on what takes a finger sideways itself), and the two pictures they are made of.
struct Pages {
    slide: Option<Slide>,
    swipe: Swipe,
    /// The finger came down in the middle of the page: both are drawn only once it is clear that it swipes.
    inside: bool,
    top: Canvas,
    under: Canvas,
    /// `under` is the page under the one in view, drawn while nothing moved.
    ready: bool,
    /// The section drawn last.
    section: Section,
}

impl Pages {
    fn new(section: Section) -> Pages {
        Pages { slide: None, swipe: Swipe::default(), inside: false, top: Canvas::new(violet::W, violet::H), under: Canvas::new(violet::W, violet::H), ready: false, section }
    }
    /// One is on its way, or a finger has it.
    fn on_their_way(&self) -> bool {
        self.slide.is_some() || self.swipe.has()
    }
    /// The next picture is another: it goes by itself, or with a finger that has not come to rest.
    fn wants(&self) -> bool {
        self.slide.is_some() || self.swipe.wants()
    }
    /// The picture of `now`, on `c`. None: no page is on its way; true: it is where it went.
    fn picture(&mut self, c: &mut Canvas, now: Instant) -> Option<bool> {
        if let Some(s) = &mut self.slide {
            s.x.advance(now);
            compose(c, &self.top, &self.under, s.x.value.clamp(0.0, violet::W as f32));
            let there = !s.x.moving();
            if there {
                self.slide = None;
            }
            return Some(there);
        }
        let at = self.swipe.picture(now)?;
        compose(c, &self.top, &self.under, at);
        Some(false)
    }
    /// Nobody has it any more, and it is in its place.
    fn let_go(&mut self) -> bool {
        let had = self.swipe.has();
        self.swipe.none();
        had
    }
}

/// What a touch came to.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Touched {
    /// The finger has a page, or caught one on its way: where that is, the next picture says.
    Held,
    /// A page was let go and glides on (the loop draws it).
    LetGo,
    /// The app's own touch: whether the screen needs drawing.
    App(bool),
}

/// A touch as Settings' loop takes it from the system (and as the tests feed it): on a page
/// that can go back, a finger that goes across to the right draws it back (os/pane.js; iOS's rule,
/// `back::release`), from the strip at the left edge at once; anything else is the app's. (9 Dec: Wi-Fi, Bluetooth and Updates are
/// pages over the menu too; before, only the menu's own pages could be drawn back, and a
/// swipe from the edge of Wi-Fi was a tap on the row under the finger.)
fn touch_event(app: &mut App, p: &mut Pages, fonts: &Fonts, (kind, ex, ey): (u16, i32, i32), t_us: u64, now: Instant) -> Touched {
    use violet::faceplate::SCALE;
    let (lx, ly) = (ex as f32 / SCALE, ey as f32 / SCALE);
    let deep = app.can_go_back();
    if kind == TOUCH_DOWN {
        if let Some(held) = p.swipe.lifts(now) {
            // (the finger that had it never lifted)
            p.slide = Some(arrive(held.at, 0.0, now));
        }
        match p.slide.as_mut() {
            // a page on its way in (or back) is caught by the strip at its left edge, where it
            // is; the finger then carries it
            Some(s) if deep => {
                if let Some(x) = s.catch(lx) {
                    app.cancel_touch();
                    p.slide = None;
                    p.swipe = Swipe::caught(lx, ly, t_us, x);
                    return Touched::Held;
                }
                // (from anywhere else on it it is swiped back as well, before it is there)
                if s.comes() {
                    (p.swipe, p.inside) = (Swipe::down(lx, ly, t_us), true);
                }
            }
            Some(_) => {}
            None if deep => {
                p.swipe = Swipe::down(lx, ly, t_us);
                p.inside = lx >= violet::faceplate::back::edge();
                // the page and the one under it are drawn now, while nothing moves, so the
                // first picture of the drag is only put together
                if !p.inside {
                    draw_both(app, p, fonts);
                }
            }
            None => {}
        }
    }
    if kind == TOUCH_MOVE && p.swipe.may() {
        if p.inside && !p.swipe.has() && !app.free() {
            // (a list goes with it, or a slider)
            p.swipe.none();
        }
        match p.swipe.moved(lx, ly, t_us) {
            Moved::Not => {}
            Moved::Begins => {
                // the page lets go of the touch and goes with the finger (on its way in, it waits where it is
                // until the finger has gone as far)
                app.cancel_touch();
                if let Some(s) = p.slide.take() {
                    p.swipe.begins_at(s.x.value);
                }
                if p.inside {
                    draw_both(app, p, fonts);
                }
                return Touched::Held;
            }
            Moved::Goes => return Touched::Held,
        }
    }
    if let Some(held) = if kind == TOUCH_UP { p.swipe.up(lx, ly, t_us, now) } else { None } {
        // a page caught on its way and let go where it was caught was tapped, not drawn: it goes
        // on arriving, and the tap is the page's, where the finger is on it
        if held.tapped {
            p.slide = Some(arrive(held.at, 0.0, now));
            let x = ex - held.at.round() as i32;
            app.touch(TOUCH_DOWN, x, ey);
            return Touched::App(app.touch(TOUCH_UP, x, ey));
        }
        // let go far enough: the page goes, and that is felt (pane.js); it glides out
        // (closing) or back (opening) from where it is seen, at the hand's speed
        if held.leaves {
            app.go_back();
            p.ready = false;
            p.section = app.section;
            p.slide = Some(Slide::leave(held.at, held.speed * SCALE, held.since));
        } else {
            p.slide = Some(arrive(held.at, held.speed * SCALE, held.since));
        }
        return Touched::LetGo;
    }
    Touched::App(app.touch(kind, ex, ey))
}

/// The page in view, nothing on it pressed, and the one under it, if that is not there yet.
fn draw_both(app: &mut App, p: &mut Pages, fonts: &Fonts) {
    leaf::at_once(|| {
        app.draw_unpressed(&mut p.top, fonts);
        if !std::mem::replace(&mut p.ready, true) {
            app.draw_under(&mut p.under, fonts);
        }
    });
}

/// The picture of `now` while a page moves, on `c`, or begins to because another one was opened or left (`dirty`: what the app shows changed since the last picture). None:
/// none does, the page is drawn as it is; true: it is where it went.
fn turn(app: &mut App, p: &mut Pages, fonts: &Fonts, c: &mut Canvas, dirty: bool, now: Instant) -> Option<bool> {
    let asked = if !dirty {
        None
    } else if app.section != p.section && (p.section == Section::Menu || app.section == Section::Menu) {
        Some(p.section == Section::Menu)
    } else {
        // a page of Settings arrives from the right and leaves to the right
        app.take_slide()
    };
    // (Reduce motion: the page stands there)
    p.ready &= asked.is_none() && p.slide.is_none();
    let asked = asked.filter(|_| !(studio::on() && leaf::still()));
    match (asked, p.slide.as_mut()) {
        // the page that is arriving is sent back: it turns where it is
        (Some(false), Some(s)) if s.comes() => {
            leaf::at_once(|| app.draw(&mut p.under, fonts));
            turn_back(s, now);
        }
        (Some(push), _) => {
            p.let_go();
            if push {
                p.under.px.copy_from_slice(&c.px);
                leaf::at_once(|| app.draw(&mut p.top, fonts));
                p.slide = Some(arrive(violet::W as f32, 0.0, now));
            } else {
                p.top.px.copy_from_slice(&c.px);
                leaf::at_once(|| app.draw(&mut p.under, fonts));
                p.slide = Some(Slide::leave(0.0, 0.0, now));
            }
        }
        // what the app shows changed while a page moves: that page is drawn again
        (None, Some(s)) if dirty => leaf::at_once(|| app.draw(if s.comes() { &mut p.top } else { &mut p.under }, fonts)),
        _ => {}
    }
    p.section = app.section;
    let comes = p.slide.as_ref().is_some_and(Slide::comes);
    let there = p.picture(c, now);
    if there == Some(true) {
        // (what a network was asked for can be there before its page is: the emulator's test waits for both)
        if comes && app.section == Section::Wifi {
            println!("settings: Wi-Fi shown");
        }
        app.came();
    }
    there
}

/// A page comes to its place from `from`, at `speed` (panel px a second): a finger's when it let the page go, whichever way that went (let go still moving right, the page goes on with the hand,
/// turns and comes back), or 0 from rest. It is laid on whole pixels, so its last ones it goes one in every picture, and then it is there (`Glide::evenly`): it does not creep over them.
fn arrive(from: f32, speed: f32, now: Instant) -> Slide {
    let mut s = Slide::arrive(from, 0.0, now);
    s.x = s.x.evenly(60.0);
    s.x.release(0.0, true, speed, now);
    s
}
/// One that is on its way in is sent back at once: it turns where it is, with the speed it has.
fn turn_back(s: &mut Slide, now: Instant) {
    let at = s.x.advance(now);
    *s = Slide::leave(at, s.x.speed_now(now), now);
}

fn main() {
    violet::faceplate::look::dark_too();
    violet::faceplate::look::by_day();
    let mut screen = Screen::open().expect("no screen");
    let events = violet::events().expect("no events");
    let fonts = Fonts::faceplate();
    let mut c = screen.canvas();
    let saved = std::fs::read_to_string(RELAY_SAVED).unwrap_or_default();
    let Pairing { on: relay_on, code: kept, again: relay_again } = Pairing::read(&saved);
    let made = kept.is_none();
    let code = kept.unwrap_or_else(new_code);
    let mut app = App {
        menu: faceplate::Menu::new(),
        section: Section::Menu,
        status: status(Default::default()),
        wifi: wifi::App::new(),
        bt: bluetooth::App::new(),
        updates: updates::App::new(),
        fp: fingerprint::App::new(),
        code,
        relay_on,
        relay_again,
        passcode_asked: None,
        screen_access_asked: false,
            deleted: None,
        usb_unsaved: false,
        test: nettest::Test::default(),
        built_in: built_in(),
        asks: Vec::new(),
        room: None,
        late: false,
        offline: None,
        pin_given: None,
        model_asked: None,
    };
    if made {
        app.keep_relay();
    }
    app.refresh();
    if let Some(at) = requested() {
        app.open_at(at);
    }
    println!("settings: ready, city={}", CITIES[app.status.city]);
    // A page from the right, and back (spring::Glide, the one movement): it is drawn one frame
    // at a time in the loop, so the touches go on being read while it moves; what lies under it
    // gives way the other way by 0.3 of its travel (interactions.push.under).
    let mut pages = Pages::new(app.section);
    let mut dirty = true;
    let mut last_poll = Instant::now();
    let mut wifi_poll = Instant::now();
    // an event was handled since the last frame was drawn
    let mut touched = true;
    // something besides the offer's film asked for the next frame (a movement under way or just
    // ended, a dialog's answer, a status that changed): it is drawn whole
    let mut others = true;
    // another application is in front
    let mut behind = false;
    let mut root_shown = false;
    // when the signs of the page in view take their next frame
    let mut breath = Instant::now();
    // a picture was said to be due as the loop went to sleep (`due` says "now" once for each)
    let mut said = false;
    loop {
        if !dirty && !pages.wants() {
            let (another, more) = to_now(&mut app, behind);
            (dirty, others) = (another, others || more);
        }
        // a picture is drawn when one is due, on the panel's grid, however many touches came since the last
        let (wants, said_so) = (dirty || pages.wants(), std::mem::take(&mut said));
        let early = if wants && !said_so { violet::frame::due() } else { Duration::ZERO };
        if !dirty && !pages.on_their_way() && !behind && Instant::now() >= breath {
            // what moves by itself (the signs for a moment, a ring) is drawn again alone, and shown
            for part in app.lively() {
                c.set_clip(part);
                app.draw(&mut c, &fonts);
                c.reset_clip();
                violet::frame::paced();
                screen.show(&c, part);
            }
            breath = Instant::now() + app.breath();
        }
        if !dirty && !pages.ready && !pages.on_their_way() && !behind && !pages.swipe.may() && breath <= Instant::now() + BREATH / 2 && app.can_go_back() {
            leaf::at_once(|| app.draw_under(&mut pages.under, &fonts));
            pages.ready = true;
        }
        if wants && early.is_zero() {
            // the instant of the frame being drawn, on the panel's grid (diag-perf M1): what moves, or
            // goes with a finger, is where it is then
            let now = violet::frame::time();
            others |= to_now(&mut app, behind).1;
            match turn(&mut app, &mut pages, &fonts, &mut c, dirty, now) {
                Some(there) => {
                    screen.show_all(&c);
                    // at rest the screen is the page the app shows: drawn whole once more
                    dirty = there;
                    others = true;
                }
                None => {
                    let alone = !touched && !others && app.section == Section::Menu;
                    match alone.then(|| app.menu.film_rows(&app.status)).flatten() {
                        // the offer's film alone (perf-8): drawn in its rows and only they are
                        // shown, at its own 12 frames a second, not a movement for the meter
                        Some(rows) => {
                            c.set_clip(rows);
                            app.draw(&mut c, &fonts);
                            c.reset_clip();
                            if !rows.is_empty() {
                                violet::frame::paced();
                                screen.show(&c, rows);
                            }
                        }
                        None => {
                            if alone && app.menu.film_only() {
                                // (the film alone under something that stands still over it)
                                violet::frame::paced();
                            }
                            app.draw(&mut c, &fonts);
                            screen.show_all(&c);
                            // Settings can start and draw while Home warms it in the background.
                            if !root_shown && app.section == Section::Menu
                                && violet::fields(&violet::sys("status")).get("focused").is_some_and(|v| *v == "1")
                            {
                                root_shown = true;
                                println!("settings: root shown, city={}", CITIES[app.status.city]);
                            }
                        }
                    }
                    dirty = false;
                    touched = false;
                    others = false;
                    breath = Instant::now() + app.breath();
                }
            }
        }
        let moving = match app.section {
            Section::Menu => app.menu.animating(),
            Section::Bluetooth => app.bt.moving(),
            // a key on its way down or back
            Section::Wifi => app.wifi.moving(),
            Section::Updates => app.updates.moving(),
            Section::Fingerprint => app.fp.moving(),
        };
        if moving {
            // a thumb or a key is on its way: one frame at a time until it rests
            dirty = true;
            others = true;
        }
        let animating = (app.section == Section::Wifi && app.wifi.animating())
            || (app.section == Section::Bluetooth && !studio::on())
            || (app.section == Section::Updates && app.updates.animating())
            || (app.section == Section::Fingerprint && app.fp.animating());
        let timeout = if !early.is_zero() { early } else if dirty || pages.wants() { due(&mut said) } else if animating { Duration::from_millis(120) } else { Duration::from_secs(1) };
        let timeout = app.wait().filter(|_| !behind).map_or(timeout, |w| w.min(timeout));
        let timeout = if behind || pages.on_their_way() || app.lively().is_empty() { timeout } else { timeout.min(breath.saturating_duration_since(Instant::now())) };
        let mut next = match events.recv_timeout(timeout) {
            Ok(e) => Some(e),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        // Handle everything that queued up, then draw once.
        touched |= next.is_some();
        while let Some(e) = next {
            if e.kind == violet::device::LIFECYCLE && e.value == violet::device::FOCUS_LOST {
                behind = true;
                app.status.history.set_behind(behind);
                // (a page the finger had as it went is in its place)
                dirty |= pages.let_go();
                app.menu.cancel_emoji_touch();
                if app.section == Section::Fingerprint {
                    app.fp.set_behind(true, app.status.passcode);
                }
            } else if e.look_changed() {
                // (its page stands as it is, and is drawn in the other look, behind another application too)
                violet::faceplate::refresh();
                pages.ready = false;
                (dirty, others) = (true, true);
            } else if e.focus_gained() {
                behind = false;
                app.status.history.set_behind(behind);
                pages.ready = false;
                violet::frame::refresh_appearance(&e);
                let screen_asked = std::mem::take(&mut app.screen_access_asked);
                if requested().is_some_and(|at| app.open_at(at)) {
                    // (it stands where it was asked to)
                } else if screen_asked {
                    app.refresh();
                } else {
                    app.refresh();
                    // First focus can follow a request to show the output
                    // sheet. Keep its state and drain pending host events.
                    if app.section == Section::Fingerprint {
                        app.fp.set_behind(false, app.status.passcode);
                    } else if app.section != Section::Bluetooth {
                        app.go(app.section);
                    }
                }
                if let Some((kind, was)) = app.passcode_asked.take() {
                    // the design's notices at the end of a passcode flow (os/system.js)
                    match (kind, was, app.status.passcode) {
                        ("off", true, false) => {
                            let _ = violet::sys("set fp.unlock 0");
                            app.refresh();
                            if app.section == Section::Fingerprint {
                                app.fp.set_behind(false, false);
                            }
                            app.menu.tell("Passcode off", "");
                        }
                        ("set", false, true) => app.menu.tell("Passcode set", ""),
                        _ => {}
                    }
                }
                dirty = true;
            } else if e.kind == violet::device::TOP {
                for (key, what) in violet::top::answers() {
                    if let Some((name, title)) = app.deleted.take_if(|_| ask::is_undo(&key, &what)) {
                        let answer = violet::sys(&format!("uninstall undo {name}"));
                        println!("settings: take {name} back -> {}", answer.trim());
                        if answer.trim() == "ok" { ask::is_back(&name, &title) } else { ask::too_late() }
                        app.refresh();
                        dirty = true;
                    }
                }
            } else if matches!(e.kind, TOUCH_DOWN | TOUCH_MOVE | TOUCH_UP) {
                app.menu.stamp = e.t_us;
                let now = Instant::now();
                let t_us = violet::faceplate::scroll::stamp(e.t_us, now);
                match touch_event(&mut app, &mut pages, &fonts, (e.kind, e.x, e.y), t_us, now) {
                    // the finger has a page, or let go of one that glides on: the next picture that is due shows it
                    Touched::Held | Touched::LetGo => {
                        next = events.try_recv().ok();
                        continue;
                    }
                    Touched::App(d) => dirty |= d,
                }
            } else if app.section==Section::Menu && app.menu.typing() && violet::keyboard::from_event(&e).is_some(){app.menu.key(violet::keyboard::from_event(&e).unwrap()); dirty=true;
            } else if let (Section::Wifi, Some(k)) = (app.section, violet::keyboard::from_event(&e)) {
                // A Bluetooth keyboard types the password too.
                app.wifi.hardware_key(k);
                dirty = true;
            } else if let (Section::Fingerprint, Some(k)) = (app.section, violet::keyboard::from_event(&e)) {
                app.fp.hardware_key(k);
                dirty = true;
            }
            next = events.try_recv().ok();
        }
        if studio::on() && !behind && matches!(app.section, Section::Wifi | Section::Fingerprint) && last_poll.elapsed() >= Duration::from_secs(1) {
            last_poll = Instant::now();
            dirty |= app.look();
        }
        if app.section == Section::Updates {
            // The download runs in its own thread; follow its progress.
            dirty |= !studio::on();
            if !behind {
                dirty |= app.updates.tick();
            }
        } else if app.section == Section::Wifi {
            dirty |= app.wifi.tick(&mut wifi_poll);
        } else if app.section == Section::Bluetooth {
            dirty |= app.bt.tick();
        } else if app.section == Section::Fingerprint {
            dirty |= app.fp.tick();
            if let Some(kind) = app.fp.pending_passcode.take() {
                app.act(faceplate::Action::Passcode(kind));
            }
            if app.fp.exit {
                app.go(Section::Menu);
            }
        } else if last_poll.elapsed() >= Duration::from_secs(if app.menu.on_link() || app.menu.on_memory() { 1 } else { 3 }) {
            last_poll = Instant::now();
            let before = app.status.clone();
            app.refresh();
            if before != app.status {
                dirty = true;
                others = true;
            }
        }
    }
}

/// The settings go on to this moment: what moves by itself or with a finger, a key held down, a tap whose flash is over, the answer to a dialog that has fallen away.
/// Whether the picture is another, and of more than the offer's film.
fn to_now(app: &mut App, behind: bool) -> (bool, bool) {
    if app.section != Section::Menu {
        return (false, false);
    }
    let ticked = app.menu.tick(&app.status);
    // a quick tap in the list, its press shown for a flash, is acted on now (9 Dec)
    let flashed = app.menu.flashed(&app.status);
    // a dialog's answer is done once the dialog has fallen away (round 27)
    let answered = app.menu.answered().map(|action| app.act(action)).is_some();
    // behind another application the offer's film does not play on: no frame, and no
    // wake, for it alone (the search is cleared when Settings comes back)
    (ticked && !(behind && app.menu.film_only()) || flashed || answered, flashed || answered)
}

/// How long until the next picture is due, and whether that is now.
fn due(now: &mut bool) -> Duration {
    let wait = violet::frame::due();
    *now = wait.is_zero();
    wait
}

/// How long a frame of what moves by itself stands: the light in Violet's ring goes round in thirty a second (a sign needs ten).
const BREATH: Duration = Duration::from_micros(33_333);

/// The swipe back fed as the phone feeds it: device px and the touch's own times through
/// `touch_event`, the loop's entry point (9 Dec: on the phone, a swipe from the left edge of
/// Settings › Wi-Fi did not move the page and was taken as a tap on the row under the finger).
#[cfg(test)]
mod swipe_back {
    use super::*;
    use violet::device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};

    fn app() -> App {
        App {
            menu: faceplate::Menu::new(),
            section: Section::Menu,
            status: Status::default(),
            wifi: wifi::App::new(),
            bt: bluetooth::App::new(),
            updates: updates::App::new(),
            fp: fingerprint::App::new(),
            code: "3FA94C0B17DEHJKMNPQR".into(),
            relay_on: false,
            relay_again: false,
            passcode_asked: None,
            screen_access_asked: false,
            deleted: None,
            usb_unsaved: false,
            test: nettest::Test::default(),
            built_in: Vec::new(),
            asks: Vec::new(),
            room: None,
            late: false,
            offline: None,
            pin_given: None,
            model_asked: None,
        }
    }

    /// A code of the time when the network was open is never used again: a new one is made, Phone
    /// internet stays off, and the page asks to pair again until it is turned on.
    #[test]
    fn an_old_pairing_code_is_replaced_and_asks_for_a_new_pairing() {
        let new = "3FA94C0B17DEHJKMNPQR";
        assert_eq!(Pairing::read("on 3FA94C0B17DE\n"), Pairing { on: false, code: None, again: true });
        assert_eq!(Pairing::read("off 3FA94C0B17DE\n"), Pairing { on: false, code: None, again: false });
        assert_eq!(Pairing::read(""), Pairing { on: false, code: None, again: false });
        for bad in ["on 3FA94C0B17DEHJKMNPQ\n", "on 3FA94C0B17DEHJKMNPQRS\n", "on 3fa94c0b17dehjkmnpqr\n", "on 3FA94C0B17DEHJKMNPQU\n"] {
            assert_eq!(Pairing::read(bad).code, None, "{bad}");
            assert!(!Pairing::read(bad).on, "{bad}");
        }
        for (on, again) in [(true, false), (false, true), (false, false)] {
            assert_eq!(Pairing::read(&Pairing::text(on, new, again)), Pairing { on, code: Some(new.into()), again });
        }
        let made = new_code();
        assert_eq!(Pairing::read(&Pairing::text(true, &made, false)).code.as_deref(), Some(&made[..]));
        assert_ne!(made, new_code());
    }

    /// What the loop keeps, and the picture it shows.
    struct Lp { pages: Pages, c: Canvas }

    impl Lp {
        fn new(app: &App) -> Self {
            Lp { pages: Pages::new(app.section), c: Canvas::new(violet::W, violet::H) }
        }
        fn touch(&mut self, app: &mut App, fonts: &Fonts, kind: u16, x: i32, y: i32, t_ms: u64) -> Touched {
            touch_event(app, &mut self.pages, fonts, (kind, x, y), t_ms * 1000, Instant::now())
        }
        /// The next picture, when the finger has been where it is for long.
        fn picture(&mut self, app: &mut App, fonts: &Fonts) -> f32 {
            turn(app, &mut self.pages, fonts, &mut self.c, false, Instant::now());
            self.pages.swipe.picture(Instant::now()).unwrap_or(0.0)
        }
    }

    /// Settings with a page open, as its loop runs it (violet::faceplate::swiped).
    struct Runs { app: App, pages: Pages, c: Canvas, fonts: Fonts, dirty: bool }
    impl Runs {
        fn new(mut app: App) -> Runs {
            let fonts = Fonts::faceplate();
            let mut c = Canvas::new(violet::W, violet::H);
            app.menu.take_slide();
            app.draw(&mut c, &fonts);
            Runs { pages: Pages::new(app.section), app, c, fonts, dirty: false }
        }
    }
    impl violet::faceplate::swiped::Page for Runs {
        fn touch(&mut self, kind: u16, x: i32, y: i32, t_us: u64, now: Instant) {
            self.app.menu.stamp = t_us;
            if let Touched::App(d) = touch_event(&mut self.app, &mut self.pages, &self.fonts, (kind, x, y), t_us, now) {
                self.dirty |= d;
            }
        }
        fn picture(&mut self, now: Instant) -> Option<f32> {
            let there = turn(&mut self.app, &mut self.pages, &self.fonts, &mut self.c, self.dirty, now);
            self.dirty = there == Some(true);
            if there.is_none() {
                self.app.draw(&mut self.c, &self.fonts);
            }
            there.filter(|there| !there)?;
            self.pages.swipe.picture(now).or(self.pages.slide.as_ref().map(|s| s.x.value))
        }
        fn wants(&self) -> bool {
            self.dirty || self.pages.wants()
        }
        fn glass(&self) -> &Canvas {
            &self.c
        }
        fn whole(&mut self) -> Canvas {
            let mut c = Canvas::new(violet::W, violet::H);
            self.app.draw(&mut c, &self.fonts);
            c
        }
        /// (the row that led to the page lets go, and the signs move for a moment)
        fn lives(&self) -> usize {
            8_000
        }
    }

    /// 27 December: a page goes with the finger as even as the pictures come, rests where it rests, goes on as it went when it is let go, is gone soon, and nothing of it is
    /// seen after that. (SWIPES=DIR: as pictures.)
    #[test]
    fn a_page_goes_with_the_finger_as_even_as_the_pictures_come() {
        use violet::faceplate::swiped::{comes_back, goes_back};
        let _look = violet::faceplate::look::hold_worn();
        for (form, x) in [("studio", 6.0), ("studio", 150.0), ("faceplate", 6.0)] {
            violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", form), ("look", if form == "studio" { "Studio" } else { "Faceplate" }), ("theme", if form == "studio" { "studio" } else { "ivory" })]));
            let display = || {
                let mut app = app();
                app.menu.open("display");
                Runs::new(app)
            };
            let wifi = || {
                let mut app = app();
                app.go(Section::Wifi);
                app.wifi.show(&["SugarCat", "Harbour", "Low sun", "Glass", "Meridian", "Slow lane", "Paper kite", "North wall", "Tin roof", "Half light"]);
                Runs::new(app)
            };
            goes_back(display, &format!("settings-display-{form}-{x}"), x, 420.0);
            goes_back(wifi, &format!("settings-wifi-{form}-{x}"), x, 420.0);
            comes_back(wifi, &format!("settings-wifi-stays-{form}-{x}"), x, 420.0);
        }
    }

    /// A page that is opened, and one that is left, comes to rest where it is drawn: between the last picture of its way and the first at rest no word and no sign goes anywhere, and the one under it
    /// is as it was. (The owner, 27 December: "before settling, icons and text shift position by a few pixels". SETTINGS_FILM=DIR: as pictures.)
    #[test]
    fn a_page_comes_to_rest_where_it_is_drawn() {
        let _look = violet::faceplate::look::hold_worn();
        let film = std::env::var("SETTINGS_FILM").ok();
        for dark in [false, true] {
            violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("appearance", if dark { "dark" } else { "light" })]));
            let fonts = Fonts::faceplate();
            type Open = fn(&mut App);
            let pages: [(&str, Open); 3] = [("lock", |a| a.go(Section::Fingerprint)), ("agent", |a| assert!(a.menu.show("agent", &Status::default()))), ("time", |a| assert!(a.menu.show("time", &Status::default())))];
            for (name, open) in pages {
                let mut app = app();
                app.status = Status { agent_paired: true, ..Status::default() };
                let (mut c, mut p) = (Canvas::new(violet::W, violet::H), Pages::new(app.section));
                app.draw(&mut c, &fonts);
                let start = Instant::now();
                let mut n = 0u32;
                // the picture that is carried, the page as it stands there afterwards, and how far it had to go still in the last picture
                let mut goes = |app: &mut App, p: &mut Pages, c: &mut Canvas, way: &str| {
                    let (mut dirty, mut left, mut waits) = (true, f32::MAX, 0);
                    for k in 0..90 {
                        let now = start + Duration::from_micros(16_667 * u64::from(n));
                        violet::frame::stands_at(Some(now));
                        n += 1;
                        let there = turn(app, p, &fonts, c, dirty, now);
                        dirty = false;
                        if there.is_none() {
                            app.draw(c, &fonts);
                        }
                        if let Some(dir) = &film {
                            let mut out = format!("P6 {} {} 255\n", c.w, c.h).into_bytes();
                            out.extend(c.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
                            std::fs::write(format!("{dir}/page-{name}-{way}{}-{k:03}.ppm", if dark { "-dark" } else { "" }), out).unwrap();
                        }
                        match &p.slide {
                            Some(s) => {
                                let was = std::mem::replace(&mut left, if s.comes() { s.x.value } else { violet::W as f32 - s.x.value });
                                waits += u32::from(k > 1 && was.round() == left.round());
                                assert_eq!(waits, 0, "{name} {way}: picture {k} is the one before once more, {left} from its place");
                            }
                            None if there.is_none() => return (if way == "comes" { p.top.px.to_vec() } else { p.under.px.to_vec() }, c.px.to_vec(), left),
                            None => {}
                        }
                    }
                    panic!("it never rests");
                };
                // (what the menu has opened slides as a touch has it slide)
                open(&mut app);
                if app.section == Section::Menu {
                    app.menu.rooms.slides();
                }
                for way in ["comes", "goes"] {
                    let (carried, rests, left) = goes(&mut app, &mut p, &mut c, way);
                    let others: Vec<(usize, usize)> = (0..rests.len()).filter(|&i| (0..3).any(|s| (carried[i] >> (8 * s) & 255).abs_diff(rests[i] >> (8 * s) & 255) > 6)).map(|i| (i % violet::W / 2, i / violet::W / 2)).collect();
                    // (on the first page the ring of its key goes on, and the signs begin to move)
                    let by_itself = |(x, y): (usize, usize)| way == "goes" && ((20..68).contains(&x) || y > 720);
                    let odd: Vec<_> = others.iter().filter(|at| !by_itself(**at)).take(8).collect();
                    assert!(odd.is_empty(), "{name} {way}, dark {dark}: at rest it is another at {odd:?}");
                    assert!(way == "goes" || left < 1.6, "{name}: the last of its way is {left}");
                    if way == "comes" {
                        if app.section == Section::Menu { assert!(app.menu.back()) } else { app.go(Section::Menu) }
                    }
                }
                violet::frame::stands_at(None);
            }
        }
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
    }

    /// What changes with a page that is left (another model was chosen, the Mac was unpaired) is so on the page under it as that comes into view: nothing on it goes anywhere, neither while it
    /// slides nor when it is there.
    #[test]
    fn a_page_that_comes_into_view_is_as_it_is_now() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio")]));
        let fonts = Fonts::faceplate();
        let model = |id: &str, on: bool| pages::Model { id: id.into(), name: id.into(), line: String::new(), on, can: true, title: String::new(), ask: String::new() };
        type Change = fn(&mut App);
        let changes: [(&str, Change); 3] = [("model", |a| pages::choose(&mut a.status.models, "Terra")), ("mac", |a| a.status.agent_paired = false), ("mac", |a| a.status.model = "Terra".into())];
        // (with the page, and while it goes already)
        for (n, (over, change), late) in changes.into_iter().enumerate().flat_map(|(n, c)| [(n, c, false), (n, c, true)]) {
            let mut app = app();
            app.status = Status { agent_paired: true, model: "Sol".into(), models: vec![pages::Models { label: "ChatGPT".into(), rows: vec![model("Sol", true), model("Terra", false)] }], ..Status::default() };
            let st = app.status.clone();
            assert!(app.menu.show("agent", &st));
            let (mut c, mut p, start) = (Canvas::new(violet::W, violet::H), Pages::new(app.section), Instant::now());
            app.draw(&mut c, &fonts);
            app.menu.rooms.lies_over(over);
            app.draw(&mut c, &fonts);
            app.menu.take_slide();
            assert!(app.menu.back());
            if !late {
                change(&mut app);
            }
            let mut dirty = true;
            for k in 0..90u64 {
                let now = start + Duration::from_micros(16_667 * k);
                violet::frame::stands_at(Some(now));
                if late && k == 3 {
                    change(&mut app);
                    dirty = true;
                }
                if turn(&mut app, &mut p, &fonts, &mut c, std::mem::take(&mut dirty), now).is_none() {
                    break;
                }
            }
            let slid = c.px.to_vec();
            app.draw(&mut c, &fonts);
            assert!(slid == c.px.to_vec(), "{n}, late {late}: it is another page once it is there");
            let there = c.px.to_vec();
            violet::frame::stands_at(Some(start + Duration::from_secs(4)));
            app.draw(&mut c, &fonts);
            assert!(there == c.px.to_vec(), "{n}, late {late}: and it goes on changing");
            violet::frame::stands_at(None);
        }
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
    }

    /// The coordinator's injection on the phone (fogona-host touch): down at 24, 800, moves to
    /// 30, 50, 80, 120, 170, 230 and 300 every 40 ms, up at 300 (device px, 720 wide).
    fn the_phones_swipe(app: &mut App, lp: &mut Lp, fonts: &Fonts, from: i32) -> Vec<Touched> {
        let mut out = vec![lp.touch(app, fonts, TOUCH_DOWN, from, 800, 0)];
        for (i, x) in [30, 50, 80, 120, 170, 230, 300].into_iter().enumerate() {
            out.push(lp.touch(app, fonts, TOUCH_MOVE, x, 800, 40 * (i as u64 + 1)));
        }
        out
    }

    /// (26 December, the owner: "swiping to left sometimes isn't smooth, I wanted this to be universally in place": a finger that came down a
    /// little further in than the edge did nothing at all.) From the middle of a page it goes back as from its edge; up and down it scrolls, a
    /// touch is a touch, and to the left nothing goes.
    #[test]
    fn a_page_is_swiped_back_from_anywhere_on_it() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio")]));
        let fonts = Fonts::faceplate();
        let names = ["SugarCat", "Harbour", "Low sun", "Glass", "Meridian", "Slow lane", "Paper kite", "North wall", "Tin roof", "Half light"];
        let page = || {
            let mut app = app();
            app.go(Section::Wifi);
            app.wifi.show(&names);
            let mut lp = Lp::new(&app);
            app.wifi.draw(&mut lp.c, &fonts);
            (app, lp)
        };
        let way = |by: (i32, i32)| {
            let (mut app, mut lp) = page();
            let mut got = vec![lp.touch(&mut app, &fonts, TOUCH_DOWN, 300, 900, 0)];
            for i in 1..=10 {
                got.push(lp.touch(&mut app, &fonts, TOUCH_MOVE, 300 + by.0 * i, 900 + by.1 * i, 16 * i as u64));
            }
            let held = lp.pages.swipe.has().then(|| lp.picture(&mut app, &fonts));
            got.push(lp.touch(&mut app, &fonts, TOUCH_UP, 300 + by.0 * 10, 900 + by.1 * 10, 170));
            (app, lp, got, held)
        };
        let (app, lp, got, held) = way((34, 3));
        assert!(got[2..11].iter().all(|t| *t == Touched::Held) && got[11] == Touched::LetGo, "{got:?}");
        assert!((held.unwrap() - 340.0).abs() < 2.0, "it is as far as the finger: {held:?}");
        assert!(app.section == Section::Menu && app.wifi.at_top() && lp.pages.slide.is_some_and(|s| !s.comes()), "and it goes");
        for by in [(2, -30), (-34, 2), (14, 30), (0, 0)] {
            let (app, lp, got, held) = way(by);
            assert!(held.is_none() && lp.pages.slide.is_none() && app.section == Section::Wifi && got.iter().all(|t| matches!(t, Touched::App(_))), "{by:?}: {got:?}");
        }
    }

    /// A page that is still on its way in is swiped back as well, from anywhere on it: it stays where it is until the finger has gone as far, and goes with it from there.
    #[test]
    fn a_page_on_its_way_in_is_swiped_back_too() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio")]));
        let fonts = Fonts::faceplate();
        let mut app = app();
        let mut lp = Lp::new(&app);
        app.draw(&mut lp.c, &fonts);
        app.go(Section::Wifi);
        app.wifi.show(&["SugarCat", "Harbour", "Low sun"]);
        let t0 = Instant::now();
        assert_eq!(turn(&mut app, &mut lp.pages, &fonts, &mut lp.c, true, t0), Some(false));
        turn(&mut app, &mut lp.pages, &fonts, &mut lp.c, false, t0 + Duration::from_millis(130));
        let at = lp.pages.slide.as_ref().unwrap().x.value;
        assert!((40.0..400.0).contains(&at), "{at}");
        assert!(matches!(lp.touch(&mut app, &fonts, TOUCH_DOWN, 400, 900, 0), Touched::App(_)));
        for i in 1..=3 {
            lp.touch(&mut app, &fonts, TOUCH_MOVE, 400 + 14 * i, 902, 8 * i as u64);
        }
        assert!(lp.pages.swipe.has() && lp.pages.slide.is_none());
        assert_eq!(lp.pages.swipe.picture(Instant::now()), Some(at), "it waits for the finger");
        for i in 4..=20 {
            let _ = lp.touch(&mut app, &fonts, TOUCH_MOVE, 400 + 14 * i, 904, 8 * i as u64);
        }
        assert!(lp.picture(&mut app, &fonts) >= at.max(260.0));
        assert_eq!(lp.touch(&mut app, &fonts, TOUCH_UP, 690, 904, 168), Touched::LetGo);
        assert!(app.section == Section::Menu && lp.pages.slide.is_some_and(|s| !s.comes()));
    }

    /// Whoever swipes back once more than there are pages opens nothing (27 December: a swipe to the right over "Home screen" opened it): a finger that goes clearly across a row of the first
    /// page presses nothing, unless it comes back; a tap opens it.
    #[test]
    fn a_finger_across_a_row_of_the_first_page_opens_nothing() {
        let _look = violet::faceplate::look::hold_worn();
        for form in ["studio", "faceplate"] {
            violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", form), ("look", if form == "studio" { "Studio" } else { "Faceplate" }), ("theme", if form == "studio" { "studio" } else { "ivory" })]));
            let fonts = Fonts::faceplate();
            // (how far across it is in ten touches; whether a page opened)
            let opens = |y: i32, way: [i32; 10]| {
                let mut app = app();
                let mut lp = Lp::new(&app);
                app.draw(&mut lp.c, &fonts);
                lp.touch(&mut app, &fonts, TOUCH_DOWN, 200, y, 1);
                for (i, by) in way.iter().enumerate() {
                    let _ = lp.touch(&mut app, &fonts, TOUCH_MOVE, 200 + by, y + 3, 17 + 16 * i as u64);
                }
                lp.touch(&mut app, &fonts, TOUCH_UP, 200 + way[9], y + 3, 180);
                std::thread::sleep(violet::faceplate::scroll::FLASH + Duration::from_millis(5));
                to_now(&mut app, false);
                app.can_go_back()
            };
            let rows: Vec<i32> = (300..1300).step_by(90).filter(|y| opens(*y, [0; 10])).collect();
            assert!(rows.len() > 2, "{form}: {rows:?}");
            for y in rows {
                for far in [260, -90] {
                    assert!(!opens(y, std::array::from_fn(|i| far * (i as i32 + 1) / 10)), "{form}: from {y} by {far}");
                }
                assert!(opens(y, [30, 60, 90, 120, 120, 90, 60, 30, 8, 4]), "{form}: from {y} there and back");
            }
        }
    }

    #[test]
    fn wifi_is_drawn_back_by_its_left_edge_and_the_row_under_the_finger_is_not_tapped() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        let fonts = Fonts::faceplate();
        for from in [24, 4] {
            let mut app = app();
            app.go(Section::Wifi);
            app.wifi.show(&["SugarCat", "Harbour", "Low sun", "Glass", "Meridian", "Slow lane", "Paper kite", "North wall", "Tin roof", "Half light"]);
            assert!(app.can_go_back(), "Wi-Fi is a page over the menu");
            let mut lp = Lp::new(&app);
            let got = the_phones_swipe(&mut app, &mut lp, &fonts, from);
            // the touch-down is the row's (it shows its press); from the first move past the slop
            // the page is the finger's
            assert_eq!(got[0], Touched::App(true));
            assert!(got[2..].iter().all(|t| *t == Touched::Held), "{got:?}");
            // held at 300: the page's left edge as far as the finger has gone (device px)
            assert!(lp.pages.swipe.has(), "the finger has the page");
            let at = lp.picture(&mut app, &fonts);
            assert!((at - (300 - from) as f32).abs() < 1.0, "{at}");
            // the picture shows it: Wi-Fi's own from that column on
            let col = at.round() as usize + 8;
            assert_eq!(lp.c.px[400 * violet::W + col], lp.pages.top.px[400 * violet::W + col - at.round() as usize]);
            // let go: it leaves to the menu, gliding from where it is, and nothing was tapped
            assert_eq!(lp.touch(&mut app, &fonts, TOUCH_UP, 300, 800, 320), Touched::LetGo);
            assert_eq!(app.section, Section::Menu, "back on the menu");
            assert!(app.wifi.at_top(), "no password card was opened");
            assert!(lp.pages.slide.as_ref().is_some_and(|s| !s.comes() && s.x.value == at), "the page glides out from where it was let go");
        }
    }

    #[test]
    fn battery_swipes_back_to_settings_in_both_forms() {
        use violet::faceplate::look;
        let _held = look::hold_worn();
        for form in ["faceplate", "studio"] {
            look::wear(look::settings_from(&[("form", form)]));
            let fonts = Fonts::faceplate();
            let mut app = app();
            app.menu.open("battery");
            assert!(app.can_go_back());
            let mut lp = Lp::new(&app);
            let got = the_phones_swipe(&mut app, &mut lp, &fonts, 24);
            assert!(got[2..].iter().all(|t| *t == Touched::Held), "{got:?}");
            assert_eq!(lp.touch(&mut app, &fonts, TOUCH_UP, 300, 800, 320), Touched::LetGo);
            assert!(!app.menu.deep());
        }
        look::wear(look::Settings::default());
    }

    #[test]
    fn a_page_of_the_menu_is_drawn_back_the_same_way() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        let fonts = Fonts::faceplate();
        let mut app = app();
        app.menu.open("display");
        assert!(app.can_go_back());
        let mut lp = Lp::new(&app);
        let got = the_phones_swipe(&mut app, &mut lp, &fonts, 24);
        assert!(got[2..].iter().all(|t| *t == Touched::Held), "{got:?}");
        assert_eq!(lp.touch(&mut app, &fonts, TOUCH_UP, 300, 800, 320), Touched::LetGo);
        assert!(!app.menu.deep(), "back on the first page");
    }

    /// What the pages of a swipe cost to draw, one over the other: `cargo test --release -p settings -- --ignored what_a_page_costs --nocapture`
    #[test]
    #[ignore]
    fn what_a_page_costs() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio")]));
        let fonts = Fonts::faceplate();
        let mut c = Canvas::new(violet::W, violet::H);
        for name in ["display", "night", "home", "storage", "agent", "permissions", "time", "about", "wifi", "updates"] {
            let mut app = app();
            match name {
                "wifi" => {
                    app.go(Section::Wifi);
                    app.wifi.show(&["SugarCat", "Harbour", "Low sun", "Glass", "Meridian", "Slow lane", "Paper kite", "North wall", "Tin roof", "Half light"]);
                }
                "updates" => app.go(Section::Updates),
                page => app.menu.open(page),
            }
            let mut ms = |draw: &mut dyn FnMut(&mut App, &mut Canvas)| {
                (0..3).for_each(|_| draw(&mut app, &mut c));
                let t = Instant::now();
                (0..20).for_each(|_| draw(&mut app, &mut c));
                t.elapsed().as_secs_f64() * 1000.0 / 20.0
            };
            let (front, under) = (ms(&mut |a, c| a.draw_unpressed(c, &fonts)), ms(&mut |a, c| a.draw_under(c, &fonts)));
            println!("{name:>10}: the page {front:.2} ms, the one under it {under:.2} ms");
        }
    }

    /// CI's QEMU test (targets/qemu/test_open_apps.py `back`): a tap at (100, 113), the press and
    /// the release queued together, takes Wi-Fi back to the menu, in either look.
    #[test]
    fn the_back_key_tapped_takes_wifi_back_to_the_menu() {
        let fonts = Fonts::faceplate();
        for studio in [false, true] {
            let _look = violet::faceplate::look::hold_worn();
            violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", if studio { "studio" } else { "faceplate" })]));
            let mut app = app();
            app.go(Section::Wifi);
            app.wifi.show(&["SugarCat", "Harbour", "Low sun"]);
            let mut lp = Lp::new(&app);
            let down = lp.touch(&mut app, &fonts, TOUCH_DOWN, 100, 113, 0);
            let up = lp.touch(&mut app, &fonts, TOUCH_UP, 100, 113, 0);
            assert_eq!(app.section, Section::Menu, "studio {studio}: {down:?} {up:?}");
        }
    }

    /// A tap on Wi-Fi's back key while the page still slides in: the finger lands on
    /// the page's strip, is not moved, and the tap is the page's: back to the menu, and the page
    /// that was arriving turns back.
    #[test]
    fn a_tap_on_a_page_still_arriving_is_the_pages_tap() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        let fonts = Fonts::faceplate();
        let mut app = app();
        app.go(Section::Wifi);
        app.wifi.show(&["SugarCat", "Harbour", "Low sun"]);
        let mut lp = Lp::new(&app);
        // Wi-Fi's left edge 40 device px in, on its way to 0
        lp.pages.slide = Some(arrive(40.0, 0.0, Instant::now()));
        let down = lp.touch(&mut app, &fonts, TOUCH_DOWN, 100, 113, 0);
        assert_eq!(down, Touched::Held, "the strip catches the page");
        let up = lp.touch(&mut app, &fonts, TOUCH_UP, 100, 113, 0);
        assert!(matches!(up, Touched::App(_)), "{up:?}");
        assert_eq!(app.section, Section::Menu, "the back key was tapped");
        assert!(lp.pages.slide.is_some(), "the page goes on from where it was");
        assert!(!lp.pages.swipe.has() && !lp.pages.swipe.may());
    }

    /// (9 Dec) Wi-Fi drawn back a little and let go while the finger still moves right, slowly
    /// enough that it comes back (iOS's rule, fp::back): the page goes on with the hand, turns
    /// and comes back to its place; its speed at the release is the hand's, no frame stands
    /// still and it never passes its place (Slide::arrive stopped it dead: Glide::to takes a
    /// hand only toward the target).
    #[test]
    fn let_go_still_moving_right_the_page_goes_on_with_the_hand_turns_and_comes_back() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        use std::time::Duration;
        use violet::faceplate::SCALE;
        let fonts = Fonts::faceplate();
        let mut app = app();
        app.go(Section::Wifi);
        app.wifi.show(&["SugarCat", "Harbour", "Low sun"]);
        let mut lp = Lp::new(&app);
        // down at 24 and right 8 device px every 16 ms (250 logical px a second), to 120
        assert_eq!(lp.touch(&mut app, &fonts, TOUCH_DOWN, 24, 800, 0), Touched::App(true));
        for k in 1..=12u64 {
            lp.touch(&mut app, &fonts, TOUCH_MOVE, 24 + 8 * k as i32, 800, 16 * k);
        }
        let at = lp.picture(&mut app, &fonts);
        assert_eq!(lp.touch(&mut app, &fonts, TOUCH_UP, 120, 800, 16 * 12), Touched::LetGo);
        let t0 = Instant::now();
        assert_eq!(app.section, Section::Wifi, "not far enough: it comes back");
        let s = lp.pages.slide.as_mut().expect("the page glides back from where it was let go");
        assert!(s.comes() && s.x.target == 0.0);
        // the hand's speed, right: 250 logical px a second
        let hand = 250.0 * SCALE;
        let v = s.x.speed_now(t0);
        assert!((v - hand).abs() < 0.1 * hand, "{v} {hand}");
        let (mut last, mut peak) = (at, at);
        for k in 1..=120u64 {
            let x = s.x.advance(t0 + Duration::from_millis(8 * k));
            assert!(x >= 0.0, "past its place: {x}");
            if !s.x.moving() {
                assert_eq!(x, 0.0);
                break;
            }
            assert!(x != last, "frame {k} stood still at {x}");
            peak = peak.max(x);
            last = x;
        }
        assert!(peak > at, "it went on to the right before it turned: {peak} {at}");
        assert!(!s.x.moving() && s.x.value == 0.0);
    }

    #[test]
    fn outside_the_strip_or_on_the_menu_itself_it_is_the_apps_touch() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        let fonts = Fonts::faceplate();
        let mut app = app();
        app.go(Section::Wifi);
        let mut lp = Lp::new(&app);
        // down 40 logical px in: past the strip (36), so a swipe there is not the edge's
        assert_eq!(lp.touch(&mut app, &fonts, TOUCH_DOWN, 80, 800, 0), Touched::App(true));
        assert_eq!(lp.touch(&mut app, &fonts, TOUCH_MOVE, 300, 800, 40), Touched::App(true));
        let mut app2 = super::swipe_back::app();
        let mut lp2 = Lp::new(&app2);
        assert!(!app2.can_go_back(), "the first page of Settings has nothing under it");
        assert_eq!(lp2.touch(&mut app2, &fonts, TOUCH_DOWN, 24, 800, 0), Touched::App(true));
    }

    #[test]
    fn memory_report_refreshes_only_while_memory_page_is_open() {
        let mut app = app();
        app.refresh();
        assert!(!app.menu.on_memory());
        assert!(app.status.memory.is_none(), "root page must not poll memory");
        app.menu.open("memory");
        assert!(app.menu.on_memory());
        app.refresh();
        let report = app.status.memory.as_ref().expect("sample memory report while open");
        assert!(!report.apps.is_empty());
        app.menu.back();
        assert!(!app.menu.on_memory());
        app.refresh();
        assert!(app.status.memory.is_none(), "leaving Memory stops polling memory");
    }
}

#[cfg(test)]
mod preview {
    use super::*;

    fn status() -> Status {
        Status {
            shield_mode: Some(1), uses: None,
            wifi: "LouieDog".into(), bt_on: true, bt_open: false, bt_bonds: 1, shield_known: true, shield_on: true, shield_linked: true, shield_rules: 3,
            incident: None, repeats: 0, details: Vec::new(), usb_phase: None, frozen: vec![], relay: "off".into(), relay_failure: 0, relay_on: false, relay_again: false, code: "3FA94C0B17DEHJKMNPQR".into(), battery: 82, charge: "charging".into(), volume: 8, brightness: 100, city: 1,
            clock_set: true, minute: 29_924_807, // 2026-11-24 02:47 UTC
            installed: pages::parse_installed("scorekeeper\t412345\tScorekeeper\ntips\t300000\tTip Calculator\n"),
            passcode: true,
            update_ready: false,
            agent_paired: false, screen_access: false, screen_pair_ready: false, screen_save_failed: false,
            relay_at: "relay.chariots.sh".into(),
            ..Status::default()
        }
    }

    /// A page drawn back by the edge follows from where it stood, soon as far as the finger; its
    /// speed is read from the touch's own times; caught on its way and let go still, it goes
    /// on to its place.
    #[test]
    fn music_output_shortcut_uses_the_existing_bluetooth_launcher() {
        assert_eq!(asked("output"), Some(Asked::Section(Section::Bluetooth, true)));
        assert_eq!(asked("bluetooth"), Some(Asked::Section(Section::Bluetooth, false)));
        assert_eq!(asked("output extra"), Some(Asked::Page("output extra".into())));
    }

    #[test]
    fn the_edge_drag_goes_as_far_as_the_finger_and_reads_the_touch_times() {
        use violet::{faceplate::SCALE, shop::turn::Edge};
        let mut e = Edge::down(10.0, 400.0, 0);
        assert_eq!(e.follow(16.0, 401.0, 16_000), None, "under the slop");
        let at = e.follow(40.0, 402.0, 32_000).unwrap();
        assert!((at / SCALE - violet::faceplate::back::along(30.0)).abs() < 1e-3, "{}", at / SCALE);
        for (x, t_us) in [(57.5, 40_000), (75.0, 48_000), (92.5, 56_000)] {
            e.follow(x, 402.0, t_us);
        }
        let at = e.follow(110.0, 402.0, 64_000).unwrap();
        assert!((at / SCALE - 100.0).abs() < 1e-3);
        // read from the stamps, not from when they were handled: the last 70 logical px in 32 ms (a
        // line through the touches of the last 45),
        // and a flick (never under 1.5 widths a second), so it leaves 4.25 times as fast (iOS's
        // swipe back, violet::faceplate::back)
        e.trail.add(64_000, 110.0, 402.0);
        let (leave, speed) = e.release(at);
        assert!((speed - 70.0 / 0.032 * 4.25).abs() < 1.0 && leave, "{speed}");
        // a vertical start is not the edge's, even if it turns sideways later
        let mut e = Edge::down(10.0, 400.0, 0);
        assert_eq!(e.follow(12.0, 430.0, 16_000), None);
        assert_eq!(e.follow(60.0, 432.0, 32_000), None);
        // caught on its way in at 200 panel px and let go still: on to its place
        let mut s = arrive(violet::W as f32, 0.0, Instant::now());
        s.x.set(200.0);
        s.x.to(0.0, true, 0.0, Instant::now());
        assert_eq!(s.catch(50.0), None, "away from its edge");
        let x = s.catch(105.0).expect("on its edge");
        assert!(x == 200.0 && !s.x.moving());
        let mut e = Edge::caught(105.0, 400.0, 0, x);
        e.follow(106.0, 400.0, 16_000);
        assert!(e.tapped() && e.release(e.at.unwrap()) == (false, 0.0));
        // a page leaving cannot be caught: the app already shows the one under it
        let mut s = Slide::leave(100.0, 0.0, Instant::now());
        assert_eq!(s.catch(55.0), None);
    }

    /// A page sent back while it still arrives turns where it is, with the speed it has.
    #[test]
    fn a_page_sent_back_on_its_way_turns_with_its_speed() {
        use std::time::Duration;
        let t0 = Instant::now();
        let mut s = arrive(violet::W as f32, 0.0, t0);
        let t1 = t0 + Duration::from_millis(80);
        let at = s.x.advance(t1);
        turn_back(&mut s, t1);
        assert!(!s.comes() && s.x.target >= violet::W as f32);
        // it carries on a moment the way it was going, then turns: no jump, no stop
        let next = s.x.advance(t1 + Duration::from_millis(8));
        assert!(next < at && at - next < 40.0, "{at} {next}");
    }

    #[test]
    fn installed_lines() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        let a = pages::parse_installed("dice\t2048\tDice\nbad\nraw\t10\t\npython\t5000000\tPython\tpackage\n.free\t9000\t\n");
        assert_eq!(a.len(), 2);
        assert_eq!(a[0].title, "Dice");
        assert_eq!(a[1].title, "raw");
    }

    /// handset.js `linkValue`: the Shield's word only while it is on, "Internet on" while the
    /// phone shares or waits to.
    #[test]
    fn the_phone_link_row_says_what_is_shared() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        let mut s = status();
        assert_eq!(pages::link_value(&s), "Shield linked");
        s.shield_linked = false;
        assert_eq!(pages::link_value(&s), "Shield waiting");
        s.shield_on = false;
        assert_eq!(pages::link_value(&s), "Not linked");
        s.relay = "waiting".into();
        assert_eq!(pages::link_value(&s), "Internet on");
        s.relay = "starting".into();
        s.shield_on = true;
        s.shield_linked = true;
        assert_eq!(pages::link_value(&s), "Shield linked · Starting");
        // froze: the design says waiting
        s.frozen = vec!["Maps".into()];
        assert_eq!(pages::link_value(&s), "Shield waiting · Starting");
    }

    #[test]
    fn time_page_lines() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        let mut s = status();
        // Oakland, the evening before in Pacific standard time.
        assert_eq!(pages::clock(&s), Some(("18:47".into(), "mon 23 november · oakland".into())));
        s.city = 18; // Mumbai
        assert_eq!(pages::clock(&s).unwrap().0, "8:17");
        s.city = 13; // London, in July: summer time
        s.minute = 29_704_800; // 2026-06-24 08:00 UTC
        assert_eq!(pages::clock(&s), Some(("9:00".into(), "wed 24 june · london".into())));
        // Before the network has answered, the build-time clock is not shown as the time.
        s.clock_set = false;
        assert_eq!(pages::clock(&s), None);
    }
}
