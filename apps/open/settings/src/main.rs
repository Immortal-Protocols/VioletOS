//! Settings: Wi-Fi, Bluetooth, the phone link (Violet Shield and Phone
//! internet), the clock's city, the applications Violet Agent built, the
//! passcode, power off, and About. Everything but Wi-Fi, Bluetooth and Updates
//! is a page of the Faceplate menu (faceplate.rs).
mod bluetooth;
mod pages;
mod faceplate;
mod wifi;
mod wifi_ui;
mod fetch;
mod updates;

use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use pages::{Section, Status};
use violet::device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};
use violet::{Canvas, Fonts, Screen, CITIES};

/// Settings' saved Phone Internet choice, which the runtime restores after a
/// restart (runtime/open/wifi.rs): "on CODE" or "off CODE".
const RELAY_SAVED: &str = "/data/relay";

fn new_code() -> String {
    let mut bytes = [0u8; 6];
    if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
        use std::io::Read;
        let _ = f.read_exact(&mut bytes);
    }
    bytes.iter().map(|b| format!("{b:02X}")).collect()
}

fn status() -> Status {
    let sh = violet::fields(&violet::sys("shield"));
    let bt = violet::fields(&violet::sys("bluetooth"));
    let st = violet::fields(&violet::sys("status"));
    let pw = violet::fields(&violet::sys("power"));
    let percent = |v: Option<&String>| v.and_then(|v| v.parse().ok()).filter(|b| (0..=100).contains(b));
    // what the shield does is asked only while it is on: the page shows it then alone
    let on = sh.get("on").is_some_and(|v| v == "1");
    Status {
        shield_mode: if on { pages::parse_shield_mode(&violet::sys("shield-mode")) } else { None },
        uses: None,
        usb_phase: st.get("usb_phase").and_then(|s| s.parse().ok()),
        wifi: wifi::App::summary(),
        bt_on: bt.get("on").is_some_and(|v| v == "1"),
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
        code: String::new(),
        battery: percent(st.get("battery")).or_else(|| percent(pw.get("battery"))).unwrap_or(-1),
        charge: pw.get("charge").cloned().unwrap_or_default(),
        volume: st.get("volume").and_then(|v| v.parse().ok()).unwrap_or(-1),
        brightness: violet::sys("brightness").trim().parse::<u8>().ok().filter(|&b| b <= 100).unwrap_or(100),
        city: violet::sys("get time.city").parse().ok().filter(|&n: &usize| n < CITIES.len()).unwrap_or(0),
        clock_set: violet::time::network_time().is_some(),
        minute: violet::time::now_utc() / 60,
        installed: pages::parse_installed(&violet::sys("installed")),
        passcode: violet::fields(&violet::sys("passcode")).get("set").is_some_and(|v| v == "1"),
        update_ready: false,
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
    code: String,
    relay_on: bool,
    /// The system's keypad was asked to set or remove the passcode: what it was before.
    passcode_asked: Option<(&'static str, bool)>,
}

impl App {
    /// Keep the choice and the code; false when /data could not take them.
    fn keep_relay(&self) -> bool {
        let text = format!("{} {}\n", if self.relay_on { "on" } else { "off" }, self.code);
        std::fs::write(RELAY_SAVED, text).is_ok()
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
    }

    fn refresh(&mut self) {
        self.status = status();
        if self.section == Section::Menu {
            relay_state(&mut self.status);
        }
        // the application whose page is open: what it may use
        self.status.uses = self.menu.app().map(|name| pages::Uses { may: pages::parse_uses(&violet::sys(&pages::uses_command(&name))), name });
        self.status.relay_on = self.relay_on;
        self.status.code = self.code.clone();
        self.status.update_ready = self.updates.ready();
    }

    /// What a touch on the menu asked for.
    fn act(&mut self, action: faceplate::Action) {
        use faceplate::Action;
        match action {
            Action::System(section) => self.go(section),
            Action::Brightness(pct) => self.set_brightness(pct),
            Action::OpenAgent => {
                let _ = violet::sys("open /apps/agent");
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
            Action::Relay(on) => {
                let answer = if on { violet::sys(&format!("relay on {}", self.code)) } else { violet::sys("relay off") };
                if answer == "ok" {
                    self.relay_on = on;
                    self.save_relay();
                    println!("settings: phone internet {}", if on { "on" } else { "off" });
                } else {
                    self.menu.tell("The radio is busy", "try again in a moment");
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
            Action::Uninstall(names) => {
                for name in &names {
                    let answer = violet::sys(&format!("uninstall {name}"));
                    println!("settings: uninstall {name} -> {answer}");
                    if answer != "ok" {
                        let title = self.status.installed.iter().find(|a| &a.name == name).map_or(name.clone(), |a| a.title.clone());
                        self.menu.tell(format!("Could not delete {title}"), "");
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
                self.updates.touch(kind, x, y);
                if self.updates.exit {
                    self.go(Section::Menu);
                }
            }
            Section::Wifi => {
                self.wifi.touch(kind, x, y);
                if self.wifi.exit {
                    self.go(Section::Menu);
                }
            }
            Section::Bluetooth => {
                self.bt.touch(kind, x, y);
                if self.bt.exit {
                    self.go(Section::Menu);
                }
            }
        }
        true
    }
}

/// A page drawn back by the finger from the left edge (Faceplate round 21, pane.js; as
/// Notes does): it follows the finger one to one, the wrong way it resists; let go, it
/// leaves when its momentum points past half the width; it glides there (round 27).
struct EdgeDrag {
    /// Where a finger came down in the strip at the left edge, on a page that can go back.
    from: Option<(f32, f32)>,
    /// The page's left edge, in the panel's pixels, while it is held; with its trail of
    /// (time, finger x in logical pixels) for the speed.
    at: Option<f32>,
    trail: Vec<(Instant, f32)>,
}

impl EdgeDrag {
    /// How fast the finger went over the last 100 ms (gesture.VELOCITY_WINDOW), logical px/s.
    fn speed(&self) -> f32 {
        use violet::faceplate::tokens::gesture;
        let window = Duration::from_millis(gesture::VELOCITY_WINDOW as u64);
        let Some(&(last, x1)) = self.trail.last() else { return 0.0 };
        let Some(&(first, x0)) = self.trail.iter().find(|(at, _)| last.duration_since(*at) <= window) else { return 0.0 };
        let dt = last.duration_since(first).as_secs_f32();
        if dt > 0.0 { (x1 - x0) / dt } else { 0.0 }
    }
}

/// The page with its left edge at `split` (panel pixels) over the page under it, which
/// gives way by 0.3 of the travel (interactions.push.UNDER).
fn compose(c: &mut Canvas, page: &Canvas, under: &Canvas, split: f32) {
    let (w, h) = (violet::W, violet::H);
    let split = (split.round().max(0.0) as usize).min(w);
    let shift = ((w - split) as f32 * violet::faceplate::interactions::push::UNDER).round() as usize;
    for y in 0..h {
        let row = y * w;
        c.px[row..row + split].copy_from_slice(&under.px[row + shift..row + shift + split]);
        c.px[row + split..row + w].copy_from_slice(&page.px[row..row + w - split]);
    }
}

fn main() {
    let mut screen = Screen::open().expect("no screen");
    let events = violet::events().expect("no events");
    let fonts = Fonts::faceplate();
    let mut c = screen.canvas();
    let saved = std::fs::read_to_string(RELAY_SAVED).unwrap_or_default();
    let mut words = saved.split_whitespace();
    let relay_on = words.next() == Some("on");
    let code = words.next().filter(|c| c.len() == 12).map(String::from).unwrap_or_else(new_code);
    let mut app = App {
        menu: faceplate::Menu::new(),
        section: Section::Menu,
        status: status(),
        wifi: wifi::App::new(),
        bt: bluetooth::App::new(),
        updates: updates::App::new(),
        code,
        relay_on,
        passcode_asked: None,
    };
    if saved.is_empty() {
        app.keep_relay();
    }
    app.refresh();
    println!("settings: ready, city={}", CITIES[app.status.city]);
    let draw = |c: &mut Canvas, app: &App| {
        match app.section {
            Section::Menu => app.menu.draw(c, &app.status, &fonts),
            Section::Wifi => app.wifi.draw(c, &fonts),
            Section::Bluetooth => app.bt.draw(c, &fonts),
            Section::Updates => app.updates.draw(c, &fonts),
        }
    };
    // A page from the right, and back (Faceplate round 27, the one movement): the page glides,
    // x(t) = 1 − e^(−t / tau), tau 0.085 s coming in and 0.07 s going out (spring::Glide),
    // full speed at the first frame and never past its place; what lies under it gives way
    // the other way by 0.3 of its travel (interactions.push.under). One frame for each frame
    // of the panel.
    let slide = |screen: &mut Screen, c: &mut Canvas, from: &Canvas, to: &Canvas, push: bool| {
        use violet::faceplate::{interactions, spring::Glide};
        let (w, h) = (violet::W, violet::H);
        // the page's left edge, in device pixels: from the right edge in, or out to it
        let mut x = Glide::at(if push { w as f32 } else { 0.0 });
        x.to(if push { 0.0 } else { w as f32 }, push, 0.0, Instant::now());
        let (page, under) = if push { (to, from) } else { (from, to) };
        loop {
            x.advance(Instant::now());
            let split = (x.value.round().max(0.0) as usize).min(w);
            let shift = ((w - split) as f32 * interactions::push::UNDER).round() as usize;
            for y in 0..h {
                let row = y * w;
                c.px[row..row + split].copy_from_slice(&under.px[row + shift..row + shift + split]);
                c.px[row + split..row + w].copy_from_slice(&page.px[row..row + w - split]);
            }
            screen.show_all(c);
            if !x.moving() {
                break;
            }
            if screen.wait_vsync().is_none() {
                std::thread::sleep(Duration::from_millis(16));
            }
        }
    };
    let mut edge = EdgeDrag { from: None, at: None, trail: Vec::new() };
    let mut from_buf = Canvas::new(violet::W, violet::H);
    let mut to_buf = Canvas::new(violet::W, violet::H);
    let mut last_section = app.section;
    let mut dirty = true;
    let mut last_poll = Instant::now();
    let mut wifi_poll = Instant::now();
    loop {
        if dirty {
            if app.section != last_section && (last_section == Section::Menu || app.section == Section::Menu) {
                let push = last_section == Section::Menu;
                from_buf.px.copy_from_slice(&c.px);
                draw(&mut to_buf, &app);
                slide(&mut screen, &mut c, &from_buf, &to_buf, push);
                c.px.copy_from_slice(&to_buf.px);
                last_section = app.section;
            } else if let Some(push) = app.menu.take_slide().filter(|_| app.section == Section::Menu) {
                // a page of Settings arrives from the right and leaves to the right
                from_buf.px.copy_from_slice(&c.px);
                draw(&mut to_buf, &app);
                slide(&mut screen, &mut c, &from_buf, &to_buf, push);
                c.px.copy_from_slice(&to_buf.px);
            } else {
                draw(&mut c, &app);
                screen.show_all(&c);
                last_section = app.section;
            }
            dirty = false;
        }
        if (app.section == Section::Menu && app.menu.animating()) || (app.section == Section::Bluetooth && app.bt.moving()) {
            // a thumb is on its way: one frame at a time until it rests
            dirty = true;
        }
        let animating = (app.section == Section::Wifi && app.wifi.animating())
            || app.section == Section::Bluetooth
            || (app.section == Section::Updates && app.updates.animating());
        if app.section == Section::Menu {
            dirty |= app.menu.tick();
            // a dialog's answer is done once the dialog has fallen away (round 27)
            if let Some(action) = app.menu.answered() {
                app.act(action);
                dirty = true;
            }
        }
        let timeout = if dirty { violet::frame::due() } else if animating { Duration::from_millis(120) } else { Duration::from_secs(1) };
        let timeout = app.menu.wait().filter(|_| app.section == Section::Menu).map_or(timeout, |w| w.min(timeout));
        let mut next = match events.recv_timeout(timeout) {
            Ok(e) => Some(e),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        // Handle everything that queued up, then draw once.
        while let Some(e) = next {
            if e.focus_gained() {
                violet::faceplate::refresh();
                let section = app.section;
                app.go(section);
                if let Some((kind, was)) = app.passcode_asked.take() {
                    // the design's notices at the end of a passcode flow (os/system.js)
                    match (kind, was, app.status.passcode) {
                        ("off", true, false) => app.menu.tell("Passcode off", ""),
                        ("set", false, true) => app.menu.tell("Passcode set", ""),
                        _ => {}
                    }
                }
                dirty = true;
            } else if matches!(e.kind, TOUCH_DOWN | TOUCH_MOVE | TOUCH_UP) {
                use violet::faceplate::{interactions::push, spring::{project, rubberband, Glide}, tokens::gesture, SCALE};
                app.menu.stamp = e.t_us;
                let (lx, ly) = (e.x as f32 / SCALE, e.y as f32 / SCALE);
                if e.kind == TOUCH_DOWN {
                    edge.from = (app.section == Section::Menu && app.menu.deep() && lx < gesture::EDGE_WIDTH).then_some((lx, ly));
                    edge.at = None;
                }
                if let (TOUCH_MOVE, Some((sx, sy))) = (e.kind, edge.from) {
                    let (dx, dy) = (lx - sx, ly - sy);
                    if edge.at.is_none() && dx > gesture::SLOP && dx > dy.abs() {
                        // the page lets go of the touch and follows the finger
                        app.menu.cancel_touch();
                        draw(&mut from_buf, &app);
                        let st = app.status.clone();
                        app.menu.draw_under(&mut to_buf, &st, &fonts);
                        edge.trail.clear();
                    }
                    if edge.at.is_some() || (dx > gesture::SLOP && dx > dy.abs()) {
                        let x = if dx < 0.0 { rubberband(dx, violet::W as f32 / SCALE) } else { dx };
                        edge.at = Some(x * SCALE);
                        edge.trail.push((Instant::now(), lx));
                        compose(&mut c, &from_buf, &to_buf, x * SCALE);
                        screen.show_all(&c);
                        next = events.try_recv().ok();
                        continue;
                    }
                }
                if let (TOUCH_UP, Some(at)) = (e.kind, edge.at) {
                    edge.from = None;
                    edge.at = None;
                    let speed = edge.speed();
                    let w = violet::W as f32;
                    let leave = at / SCALE + project(speed, gesture::DECELERATION_FAST) > w / SCALE * push::DISMISS;
                    // let go far enough: the page goes, and that is felt (pane.js)
                    if leave {
                        violet::faceplate::feel::haptic("tick");
                    }
                    // round 27: let go, the page glides out (closing) or back (opening); a hand
                    // faster than the curve begins shortens it, so nothing jumps and nothing
                    // passes its place (the bouncing `push.thrown` is gone)
                    let mut m = Glide::at(at);
                    m.to(if leave { w } else { 0.0 }, !leave, speed * SCALE, Instant::now());
                    loop {
                        m.advance(Instant::now());
                        compose(&mut c, &from_buf, &to_buf, m.value.clamp(0.0, w));
                        screen.show_all(&c);
                        if !m.moving() {
                            break;
                        }
                        if screen.wait_vsync().is_none() {
                            std::thread::sleep(Duration::from_millis(16));
                        }
                    }
                    if leave {
                        app.menu.back();
                        let _ = app.menu.take_slide();
                    }
                    dirty = true;
                    next = events.try_recv().ok();
                    continue;
                }
                dirty |= app.touch(e.kind, e.x, e.y);
            } else if app.section==Section::Menu && app.menu.typing && violet::keyboard::from_event(&e).is_some(){app.menu.key(violet::keyboard::from_event(&e).unwrap()); dirty=true;
            } else if let (Section::Wifi, Some(k)) = (app.section, violet::keyboard::from_event(&e)) {
                // A Bluetooth keyboard types the password too.
                app.wifi.hardware_key(k);
                dirty = true;
            }
            next = events.try_recv().ok();
        }
        if app.section == Section::Updates {
            // The download runs in its own thread; follow its progress.
            dirty = true;
        } else if app.section == Section::Wifi {
            dirty |= app.wifi.tick(&mut wifi_poll);
        } else if app.section == Section::Bluetooth {
            dirty |= app.bt.tick();
        } else if last_poll.elapsed() >= Duration::from_secs(if app.menu.on_link() { 1 } else { 3 }) {
            last_poll = Instant::now();
            let before = app.status.clone();
            app.refresh();
            dirty |= before != app.status;
        }
    }
}

#[cfg(test)]
mod preview {
    use super::*;

    fn status() -> Status {
        Status {
            shield_mode: Some(1), uses: None,
            wifi: "LouieDog".into(), bt_on: true, bt_open: false, bt_bonds: 1, shield_known: true, shield_on: true, shield_linked: true, shield_rules: 3,
            usb_phase: None, frozen: vec![], relay: "off".into(), relay_failure: 0, relay_on: false, code: "3FA94C0B17DE".into(), battery: 82, charge: "charging".into(), volume: 8, brightness: 100, city: 1,
            clock_set: true, minute: 29_924_807, // 2026-11-24 02:47 UTC
            installed: pages::parse_installed("scorekeeper\t412345\tScorekeeper\ntips\t300000\tTip Calculator\n"),
            passcode: true,
            update_ready: false,
        }
    }

    #[test]
    fn installed_lines() {
        let a = pages::parse_installed("dice\t2048\tDice\nbad\nraw\t10\t\npython\t5000000\tPython\tpackage\n.free\t9000\t\n");
        assert_eq!(a.len(), 2);
        assert_eq!(a[0].title, "Dice");
        assert_eq!(a[1].title, "raw");
    }

    /// handset.js `linkValue`: the Shield's word only while it is on, "Internet on" while the
    /// phone shares or waits to.
    #[test]
    fn the_phone_link_row_says_what_is_shared() {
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
