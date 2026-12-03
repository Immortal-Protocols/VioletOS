//! Settings: Wi-Fi, Bluetooth, the phone link (Violet Shield and Phone
//! Internet), the clock's city, the apps Violet Agent built, the passcode,
//! power off, and About.
mod bluetooth;
mod pages;
mod faceplate;
mod wifi;
mod wifi_ui;
mod fetch;
mod updates;

use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use pages::{Hit, Section, Status, MENU};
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
    Status {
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
        battery: percent(st.get("battery")).or_else(|| percent(pw.get("battery"))).unwrap_or(-1),
        charge: pw.get("charge").cloned().unwrap_or_default(),
        volume: st.get("volume").and_then(|v| v.parse().ok()).unwrap_or(-1),
        brightness: violet::sys("brightness").trim().parse::<u8>().ok().filter(|&b| b <= 100).unwrap_or(100),
        city: violet::sys("get time.city").parse().ok().filter(|&n: &usize| n < CITIES.len()).unwrap_or(0),
        clock_set: violet::time::network_time().is_some(),
        minute: violet::time::now_utc() / 60,
        installed: pages::parse_installed(&violet::sys("installed")),
        passcode: violet::fields(&violet::sys("passcode")).get("set").is_some_and(|v| v == "1"),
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
    pressed: Option<Hit>,
    down: Option<(i32, i32)>,
    confirm: Option<usize>,
    note: String,
}

impl App {
    fn view(&self) -> pages::View<'_> {
        pages::View {
            section: self.section,
            status: &self.status,
            code: &self.code,
            relay_on: self.relay_on,
            pressed: self.pressed,
            confirm: self.confirm,
            note: &self.note,
        }
    }

    fn save_relay(&mut self) {
        let text = format!("{} {}\n", if self.relay_on { "on" } else { "off" }, self.code);
        if std::fs::write(RELAY_SAVED, text).is_err() {
            self.note = "Couldn't save the code".into();
        }
    }

    fn go(&mut self, section: Section) {
        println!("settings: {:?}", section);
        self.section = section;
        if section == Section::Menu {self.menu.reset();}
        self.confirm = None;
        self.note.clear();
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
        if self.section == Section::PhoneLink || self.section == Section::Menu {
            relay_state(&mut self.status);
        }
    }

    fn activate(&mut self, hit: Hit) {
        match hit {
            // Saved settings and Phone Internet are managed by the runtime.
            // Release this screen's memory when the user returns to Home.
            Hit::Back if self.section == Section::Menu => std::process::exit(0),
            Hit::Back => self.go(Section::Menu),
            Hit::PowerOff if self.confirm == Some(pages::CONFIRM_POWER) => {
                self.confirm = None;
                println!("settings: powering off");
                let answer = violet::sys("power off");
                // Still here: the phone did not go down.
                println!("settings: power off -> {answer}");
                if answer != "ok" {
                    self.note = "Couldn’t power off".into();
                }
            }
            Hit::PowerOff => self.confirm = Some(pages::CONFIRM_POWER),
            Hit::Row(i) => self.go(MENU[i].0),
            Hit::Shield => {
                let on = !self.status.shield_on;
                let answer = violet::sys(if on { "shield-link on" } else { "shield-link off" });
                println!("settings: Violet Shield {} -> {answer}", if on { "on" } else { "off" });
                self.note = match answer.as_str() {
                    "ok saved" => String::new(),
                    "ok unsaved" => "Couldn't save: this lasts until restart".into(),
                    _ => "Couldn't change Violet Shield".into(),
                };
                self.refresh();
            }
            Hit::Relay => {
                let answer = if self.relay_on { violet::sys("relay off") } else { violet::sys(&format!("relay on {}", self.code)) };
                if answer == "ok" {
                    self.relay_on = !self.relay_on;
                    self.note.clear();
                    self.save_relay();
                    println!("settings: phone internet {}", if self.relay_on { "on" } else { "off" });
                } else {
                    self.note = "The radio is busy. Try again in a moment.".into();
                }
                relay_state(&mut self.status);
            }
            Hit::NewCode => {
                self.code = new_code();
                self.save_relay();
            }
            Hit::City(i) => {
                if violet::sys(&format!("set time.city {i}")) == "ok" {
                    self.status.city = i;
                    println!("settings: time city {}", CITIES[i]);
                }
            }
            Hit::Delete(i) if self.confirm == Some(i) => {
                self.confirm = None;
                let Some(a) = self.status.installed.get(i).cloned() else { return };
                self.uninstall(&[a]);
            }
            Hit::DeleteAll if self.confirm == Some(usize::MAX) => {
                self.confirm = None;
                let all = self.status.installed.clone();
                self.uninstall(&all);
            }
            Hit::Delete(i) => self.confirm = Some(i),
            Hit::DeleteAll => self.confirm = Some(usize::MAX),
            // The runtime takes the screen and asks for the digits itself;
            // Settings hears FOCUS_GAINED when it is done, and refreshes.
            Hit::PassSet | Hit::PassOff => {
                let answer = violet::sys(if hit == Hit::PassSet { "passcode set" } else { "passcode off" });
                println!("settings: passcode {} -> {}", if hit == Hit::PassSet { "set" } else { "off" }, answer);
                self.note = if answer == "ok" { String::new() } else { "Couldn't start. Try again.".into() };
            }
            Hit::BrightnessPreset(pct) => self.set_brightness(pct),
            Hit::BrightnessBar => {
                if let Some((x, _)) = self.down {
                    self.set_brightness(pages::brightness_from_x(x));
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

    fn uninstall(&mut self, apps: &[pages::Installed]) {
        self.note.clear();
        for a in apps {
            let answer = violet::sys(&format!("uninstall {}", a.name));
            println!("settings: uninstall {} -> {}", a.name, answer);
            if answer != "ok" {
                self.note = format!("Couldn't delete {}", a.title);
            }
        }
        self.refresh();
    }

    /// True when the screen needs drawing.
    fn touch(&mut self, kind: u16, x: i32, y: i32) -> bool {
        if self.section==Section::Menu {
            let status = self.status.clone();
            match self.menu.touch(&status,kind,x,y) {
                Some(faceplate::Action::System(section))=>self.go(section),
                Some(faceplate::Action::Brightness(pct))=>self.set_brightness(pct),
                Some(faceplate::Action::OpenAgent)=>{let _=violet::sys("open /apps/agent");},
                Some(faceplate::Action::Sound)=>self.refresh(), _=>{}
            }
            // (a touch-down is drawn too: a row or key shows its press the moment the finger lands)
            return true;
        }
        if self.section == Section::Updates {
            self.updates.touch(kind, x, y);
            if self.updates.exit {
                self.go(Section::Menu);
            }
            return true;
        }
        if self.section == Section::Wifi {
            self.wifi.touch(kind, x, y);
            if self.wifi.exit {
                self.go(Section::Menu);
            }
            return true;
        }
        if self.section == Section::Bluetooth {
            self.bt.touch(kind, x, y);
            if self.bt.exit {
                self.go(Section::Menu);
            }
            return true;
        }
        match kind {
            TOUCH_DOWN => {
                self.down = Some((x, y));
                self.pressed = pages::hit(&self.view(), x, y);
                if self.pressed == Some(Hit::BrightnessBar) {
                    self.set_brightness(pages::brightness_from_x(x));
                }
                if self.pressed.is_none() && !matches!(self.confirm, None) {
                    self.confirm = None;
                }
            }
            TOUCH_MOVE => {
                self.down = Some((x, y));
                if self.pressed == Some(Hit::BrightnessBar) {
                    self.set_brightness(pages::brightness_from_x(x));
                } else if self.pressed.is_some() && pages::hit(&self.view(), x, y) != self.pressed {
                    self.pressed = None;
                }
            }
            TOUCH_UP => {
                if let Some(h) = self.pressed.take() {
                    self.activate(h);
                }
            }
            _ => return false,
        }
        true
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
        pressed: None,
        down: None,
        confirm: None,
        note: String::new(),
    };
    if saved.is_empty() {
        app.save_relay();
    }
    relay_state(&mut app.status);
    println!("settings: ready, city={}", CITIES[app.status.city]);
    let draw = |c: &mut Canvas, app: &App| {
        if app.section == Section::Menu {app.menu.draw(c,&app.status,&fonts)} else if app.section == Section::Wifi {
            app.wifi.draw(c, &fonts);
        } else if app.section == Section::Bluetooth {
            app.bt.draw(c, &fonts);
        } else if app.section == Section::Updates {
            app.updates.draw(c, &fonts);
        } else {
            pages::draw(c, &fonts, &app.view());
        }
    };
    let slide = |screen: &mut Screen, c: &mut Canvas, from: &Canvas, to: &Canvas, push: bool| {
        let w = violet::W;
        let h = violet::H;
        // one frame for each frame of the panel, each drawn for the time that has passed
        let start = Instant::now();
        let dur = Duration::from_millis(190);
        loop {
            let t = (start.elapsed().as_secs_f32() / dur.as_secs_f32()).clamp(0.0, 1.0);
            let e = 1.0 - (1.0 - t).powi(3); // ease-out cubic
            let (bg_src, fg_src, bg_off, fg_x) = if push {
                // Outgoing menu glides -26% left; incoming subpage slides in from right
                (from, to, -((e * (w as f32 * 0.26)) as isize), ((1.0 - e) * w as f32) as usize)
            } else {
                // Outgoing subpage slides out right; incoming menu glides in from -26%
                (to, from, -(((1.0 - e) * (w as f32 * 0.26)) as isize), (e * w as f32) as usize)
            };
            let split = fg_x.min(w);
            for y in 0..h {
                let row = y * w;
                // Left portion: parallax background screen
                for x in 0..split {
                    let sx = (x as isize - bg_off).clamp(0, (w - 1) as isize) as usize;
                    c.px[row + x] = bg_src.px[row + sx];
                }
                // Right portion: sliding foreground screen
                if split < w {
                    let count = w - split;
                    c.px[row + split..row + w].copy_from_slice(&fg_src.px[row..row + count]);
                }
            }
            screen.show_all(c);
            if t >= 1.0 {
                break;
            }
            if screen.wait_vsync().is_none() {
                std::thread::sleep(Duration::from_millis(16));
            }
        }
    };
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
        if app.section == Section::Menu && app.menu.animating() {
            // a thumb is on its way: one frame at a time until it rests
            dirty = true;
        }
        let animating = (app.section == Section::Wifi && app.wifi.animating())
            || app.section == Section::Bluetooth
            || (app.section == Section::Updates && app.updates.animating());
        if app.section == Section::Menu {
            dirty |= app.menu.tick();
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
                app.pressed = None;
                let section = app.section;
                app.go(section);
                dirty = true;
            } else if matches!(e.kind, TOUCH_DOWN | TOUCH_MOVE | TOUCH_UP) {
                app.menu.stamp = e.t_us;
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
        } else if last_poll.elapsed() >= Duration::from_secs(if app.section == Section::PhoneLink { 1 } else { 3 }) {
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
            wifi: "LouieDog".into(), bt_on: true, bt_open: false, bt_bonds: 1, shield_known: true, shield_on: true, shield_linked: true, shield_rules: 3,
            usb_phase: None, frozen: vec![], relay: "off".into(), relay_failure: 0, battery: 82, charge: "charging".into(), volume: 8, brightness: 100, city: 1,
            clock_set: true, minute: 29_924_807, // 2026-11-24 02:47 UTC
            installed: pages::parse_installed("scorekeeper\t412345\tScorekeeper\ntips\t300000\tTip Calculator\n"),
            passcode: true,
        }
    }

    #[test]
    fn installed_lines() {
        let a = pages::parse_installed("dice\t2048\tDice\nbad\nraw\t10\t\npython\t5000000\tPython\tpackage\n.free\t9000\t\n");
        assert_eq!(a.len(), 2);
        assert_eq!(a[0].title, "Dice");
        assert_eq!(a[1].title, "raw");
    }

    #[test]
    fn shield_is_off_until_turned_on_here() {
        let mut s = status();
        s.shield_on = false;
        s.shield_linked = false;
        assert_eq!(pages::menu_value(&s, Section::PhoneLink), ("Shield off".into(), false));
        let v = pages::View { section: Section::PhoneLink, status: &s, code: "3FA94C0B17DE", relay_on: false, pressed: None, confirm: None, note: "" };
        let b = pages::SHIELD_BUTTON;
        assert_eq!(pages::hit(&v, b.x0 + 10, b.y0 + 10), Some(Hit::Shield));
        s.shield_on = true;
        s.shield_linked = true;
        assert_eq!(pages::menu_value(&s, Section::PhoneLink), ("Shield linked".into(), true));
    }

    #[test]
    fn time_page_lines() {
        let mut s = status();
        // Oakland, the evening before in Pacific standard time.
        assert_eq!(pages::time_lines(&s), ("18:47 · Nov 23, Mon · PST (UTC-8)".into(), "Set from the network"));
        s.city = 18; // Mumbai
        assert_eq!(pages::time_lines(&s).0, "8:17 · Nov 24, Tue · IST (UTC+5:30)");
        s.city = 13; // London, in July: summer time
        s.minute = 29_704_800; // 2026-06-24 08:00 UTC
        assert_eq!(pages::time_lines(&s).0, "9:00 · Jun 24, Wed · BST (UTC+1)");
        // Before the network has answered, the build-time clock is not shown as the time.
        s.clock_set = false;
        assert_eq!(pages::time_lines(&s).0, "Clock not set");
    }

    /// SETTINGS_PREVIEW=dir cargo test -p settings writes each page as raw 720x1600 RGBA.
    #[test]
    fn preview() {
        let Ok(dir) = std::env::var("SETTINGS_PREVIEW") else { return };
        let fonts = Fonts::faceplate();
        let s = status();
        let mut c = Canvas::new(violet::W, violet::H);
        for (name, section) in [("menu", Section::Menu), ("phone", Section::PhoneLink),
                                ("time", Section::Time), ("apps", Section::AgentApps), ("passcode", Section::Passcode), ("about", Section::About), ("power", Section::Power)] {
            let v = pages::View { section, status: &s, code: "3FA94C0B17DE", relay_on: false, pressed: None, confirm: Some(1), note: "" };
            pages::draw(&mut c, &fonts, &v);
            let bytes: Vec<u8> = c.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]).collect();
            std::fs::write(format!("{dir}/{name}.rgba"), bytes).unwrap();
        }
    }
}
