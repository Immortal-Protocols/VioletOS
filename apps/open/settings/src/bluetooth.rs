//! Settings › Bluetooth: the system's Bluetooth host through
//! /dev/violet/bluetooth (services/bluetooth/README.md has its lines).
//!
//! - The devices the phone is bonded with, from `bonds`; tap one, then
//!   **Forget** (tap twice), and the host deletes its keys.
//! - Devices nearby while the page is open (`scan on`): the ones that take
//!   connections and say their name. Tap one to pair: the host connects and
//!   pairs, and the six digits to compare (or to type on a keyboard) are
//!   shown by the system's own prompt (Display's trusted UI), never by this
//!   app. Settings only hears `paired` or `pair-failed`.
//!
//! The parsing and the page's state are plain code (`Model`), tested here;
//! the device is only opened in `App::enter`.
use std::fs::File;
use std::io::{Read, Write};

use violet::{rgb, Canvas, Color, Fonts, Rect, HOME_BOX, W};

// Swiss Editorial Light tokens
const PAPER: Color = rgb(246, 245, 241);
const PAPER_RAISED: Color = rgb(255, 255, 255);
const PAPER_PRESSED: Color = rgb(234, 232, 225);
const CARD_BORDER: Color = rgb(231, 229, 222);
const CREAM: Color = rgb(21, 21, 20);
const MUTED: Color = rgb(109, 107, 100);
const VIOLET: Color = rgb(43, 80, 216);
const ALERT: Color = rgb(200, 56, 56);

fn slab(c: &mut Canvas, r: Rect, radius: f32, bg: Color) {
    c.round_rect(r, radius, CARD_BORDER);
    c.round_rect(r.inset(1), (radius - 1.0).max(1.0), bg);
}

const DEVICE: &str = "/dev/violet/bluetooth";
const LIST_TOP: i32 = 470;
const ROW_H: i32 = 118;
pub const SCAN: Rect = Rect::new(60, 1440, W as i32 - 60, 1550);

#[derive(Clone, Debug, PartialEq)]
pub struct Bonded {
    pub addr: String,
    pub name: String,
    pub hid: bool,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Nearby {
    pub addr: String,
    pub name: String,
    pub rssi: i32,
}

/// What the page knows, from the host's lines.
#[derive(Default, Debug)]
pub struct Model {
    pub ready: bool,
    pub down: bool,
    pub bonds: Vec<Bonded>,
    pub nearby: Vec<Nearby>,
    /// The address being paired.
    pub pairing: Option<String>,
    pub note: String,
    pub note_bad: bool,
    /// A bonded device opened (its index), and whether Forget was tapped once.
    pub open: Option<usize>,
    pub confirm: bool,
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}
/// The complete or short local name in advertising data.
pub fn adv_name(data: &[u8]) -> Option<String> {
    let mut i = 0;
    while i + 1 < data.len() {
        let l = data[i] as usize;
        if l == 0 || i + 1 + l > data.len() {
            break;
        }
        if matches!(data[i + 1], 0x08 | 0x09) {
            return String::from_utf8(data[i + 2..i + 1 + l].to_vec()).ok().filter(|n| !n.trim().is_empty());
        }
        i += 1 + l;
    }
    None
}
/// What a Pairing Failed reason (or our own refusal) means to a person.
pub fn failure(code: &str) -> String {
    match code {
        "0c" => "The codes did not match, or you said no.".into(),
        "01" => "Pairing was cancelled.".into(),
        "03" => "It only offers older pairing, which VioletOS does not use.".into(),
        "05" => "It does not take pairing.".into(),
        "06" => "It wants shorter keys than VioletOS allows.".into(),
        "08" => "Pairing stopped. Try again.".into(),
        "0b" => "The keys did not check out. Try again.".into(),
        "0e" => "It is paired already. Forget it here first, then pair again.".into(),
        _ => format!("Pairing failed ({code})."),
    }
}

impl Model {
    /// One line from the host.
    pub fn line(&mut self, l: &str) {
        let w: Vec<&str> = l.split(' ').collect();
        match w.as_slice() {
            ["ready", ..] => {
                self.ready = true;
                self.down = false;
            }
            ["down"] => {
                self.ready = false;
                self.down = true;
                self.nearby.clear();
            }
            ["adv", addr, rssi, _kind, data] => {
                let Some(name) = unhex(data).and_then(|d| adv_name(&d)) else { return };
                let rssi = rssi.parse().unwrap_or(-127);
                if self.bonds.iter().any(|b| b.addr == *addr) {
                    return;
                }
                let full = self.nearby.len() >= 20;
                match self.nearby.iter_mut().find(|n| n.addr == *addr) {
                    Some(n) => {
                        n.rssi = rssi;
                        n.name = name;
                    }
                    None if !full => self.nearby.push(Nearby { addr: addr.to_string(), name, rssi }),
                    None => {}
                }
                self.nearby.sort_by(|a, b| b.rssi.cmp(&a.rssi));
            }
            ["bond", addr, kind, _auth, name] => {
                let name = unhex(name).and_then(|n| String::from_utf8(n).ok()).filter(|n| !n.is_empty()).unwrap_or_else(|| addr.to_string());
                let b = Bonded { addr: addr.to_string(), name, hid: *kind == "hid" };
                match self.bonds.iter_mut().find(|x| x.addr == b.addr) {
                    Some(x) => *x = b,
                    None => self.bonds.push(b),
                }
                self.nearby.retain(|n| n.addr != *addr);
            }
            ["paired", addr] => {
                self.pairing = None;
                let name = self.nearby.iter().find(|n| n.addr == *addr).map_or_else(|| addr.to_string(), |n| n.name.clone());
                self.note = format!("Paired with {name}");
                self.note_bad = false;
            }
            ["pair-failed", _addr, code] => {
                self.pairing = None;
                self.note = failure(code);
                self.note_bad = true;
            }
            ["forgot", addr] => {
                self.bonds.retain(|b| b.addr != *addr);
                self.open = None;
                self.confirm = false;
            }
            ["error", "connect", ..] => {
                self.pairing = None;
                self.note = "Couldn't reach it. Is it nearby and ready to pair?".into();
                self.note_bad = true;
            }
            ["error", "busy"] => {
                self.pairing = None;
                self.note = "Bluetooth is busy. Try again in a moment.".into();
                self.note_bad = true;
            }
            _ => {}
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Back,
    Bond(usize),
    Near(usize),
    Forget,
    Scan,
}

pub struct App {
    pub model: Model,
    dev: Option<File>,
    pub pressed: Option<Hit>,
    pub exit: bool,
    scan_until: Option<std::time::Instant>,
}

pub fn row(i: usize) -> Rect {
    let y = LIST_TOP + i as i32 * ROW_H;
    Rect::new(40, y, W as i32 - 40, y + ROW_H - 12)
}
/// Nearby device `j`, below `bonds` rows of bonded ones (at least one: "None yet").
pub fn near_row(bonds: usize, j: usize) -> Rect {
    let r = row(bonds.max(1) + j);
    Rect::new(r.x0, r.y0 + 50, r.x1, r.y1 + 50)
}
/// At most this many nearby devices fit above the Scan button.
pub const NEAR_SHOWN: usize = 6;
const FORGET: Rect = Rect::new(40, 520, W as i32 - 40, 630);

impl App {
    pub fn new() -> App {
        App { model: Model::default(), dev: None, pressed: None, exit: false, scan_until: None }
    }
    fn say(&mut self, line: &str) {
        println!("settings: bluetooth {line}");
        if let Some(d) = self.dev.as_mut() {
            let _ = d.write_all(format!("{line}\n").as_bytes());
        }
    }
    /// The page opens: the device, the bonds, a scan.
    pub fn enter(&mut self) {
        use std::os::unix::fs::OpenOptionsExt;
        self.exit = false;
        self.model = Model::default();
        self.dev = std::fs::OpenOptions::new().read(true).write(true).custom_flags(0o4000).open(DEVICE).ok();
        if self.dev.is_none() {
            self.model.note = "Bluetooth is not available".into();
            self.model.note_bad = true;
            return;
        }
        self.say("bonds");
        self.scan();
    }
    fn scan(&mut self) {
        self.say("scan on");
        self.scan_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(12));
    }
    /// The page closes: the device goes (and with it the scan).
    pub fn leave(&mut self) {
        self.dev = None;
    }
    pub fn scanning(&self) -> bool {
        self.scan_until.is_some()
    }
    /// Reads what the host said. True when something changed.
    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        let mut buf = [0u8; 1024];
        while let Some(d) = self.dev.as_mut() {
            match d.read(&mut buf) {
                Ok(n) if n > 0 => {
                    for l in String::from_utf8_lossy(&buf[..n]).lines() {
                        let was_ready = self.model.ready;
                        self.model.line(l.trim());
                        // The host came up after the page asked: ask again.
                        if self.model.ready && !was_ready {
                            self.say("bonds");
                            self.say("scan on");
                        }
                        if l.starts_with("paired") {
                            self.say("bonds");
                        }
                    }
                    changed = true;
                }
                _ => break,
            }
        }
        if self.scan_until.is_some_and(|t| std::time::Instant::now() > t) && self.model.pairing.is_none() {
            self.scan_until = None;
            self.say("scan off");
            changed = true;
        }
        changed
    }
    pub fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        if HOME_BOX.contains(x, y) {
            return Some(Hit::Back);
        }
        if self.model.open.is_some() {
            return FORGET.contains(x, y).then_some(Hit::Forget);
        }
        if SCAN.contains(x, y) {
            return Some(Hit::Scan);
        }
        let rows = self.model.bonds.len();
        let shown = self.model.nearby.len().min(NEAR_SHOWN.saturating_sub(rows.saturating_sub(1)));
        (0..rows).find(|&i| row(i).contains(x, y)).map(Hit::Bond).or_else(|| (0..shown).find(|&j| near_row(rows, j).contains(x, y)).map(Hit::Near))
    }
    pub fn touch(&mut self, kind: u16, x: i32, y: i32) {
        use violet::device::{TOUCH_DOWN, TOUCH_UP};
        match kind {
            TOUCH_DOWN => self.pressed = self.hit(x, y),
            TOUCH_UP => {
                let Some(h) = self.pressed.take() else { return };
                if self.hit(x, y) != Some(h) {
                    return;
                }
                match h {
                    Hit::Back if self.model.open.is_some() => {
                        self.model.open = None;
                        self.model.confirm = false;
                    }
                    Hit::Back => {
                        self.leave();
                        self.exit = true;
                    }
                    Hit::Bond(i) => self.model.open = Some(i),
                    Hit::Forget if self.model.confirm => {
                        if let Some(b) = self.model.open.and_then(|i| self.model.bonds.get(i)).cloned() {
                            self.say(&format!("forget {}", b.addr));
                        }
                    }
                    Hit::Forget => self.model.confirm = true,
                    Hit::Near(i) if self.model.pairing.is_none() => {
                        if let Some(n) = self.model.nearby.get(i).cloned() {
                            self.model.pairing = Some(n.addr.clone());
                            self.model.note = format!("Pairing with {}…", n.name);
                            self.model.note_bad = false;
                            self.say(&format!("pair {}", n.addr));
                        }
                    }
                    Hit::Scan => self.scan(),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    pub fn draw(&self, c: &mut Canvas, f: &Fonts) {
        draw(c, f, &self.model, self.pressed, self.scanning());
    }
}

pub fn draw(c: &mut Canvas, f: &Fonts, m: &Model, pressed: Option<Hit>, scanning: bool) {
    c.fill(c.bounds(), PAPER);
    let bg = |h: Hit| if pressed == Some(h) { PAPER_PRESSED } else { PAPER_RAISED };
    if let Some(i) = m.open {
        let Some(b) = m.bonds.get(i) else { return };
        f.bold(24.0).draw(c, "< Bluetooth", 34, 130, if pressed == Some(Hit::Back) { VIOLET } else { CREAM });
        let bw = f.bold(18.0).width("VIOLET OS");
        f.bold(18.0).draw(c, "VIOLET OS", W as i32 - 34 - bw, 128, MUTED);
        let title = f.bold(48.0);
        title.draw(c, &title.fit(&b.name, W as i32 - 68), 34, 204, CREAM);
        let kind = if b.hid { "Keyboard or mouse · reconnects by itself" } else { "Paired" };
        f.regular(25.0).draw(c, kind, 36, 256, MUTED);
        f.regular(23.0).draw(c, &b.addr, 36, 298, MUTED);
        slab(c, FORGET, 22.0, bg(Hit::Forget));
        let label = if m.confirm { "Tap again to forget" } else { "Forget this device" };
        f.bold(30.0).centered(c, label, FORGET.x0, FORGET.x1, FORGET.y0 + 66, ALERT);
        return;
    }
    f.bold(24.0).draw(c, "< Settings", 34, 130, if pressed == Some(Hit::Back) { VIOLET } else { CREAM });
    let bw = f.bold(18.0).width("VIOLET OS");
    f.bold(18.0).draw(c, "VIOLET OS", W as i32 - 34 - bw, 128, MUTED);
    f.bold(48.0).draw(c, "Bluetooth", 34, 204, CREAM);
    let card = Rect::new(40, 220, W as i32 - 40, 360);
    slab(c, card, 30.0, PAPER_RAISED);
    let (head, line) = if m.ready {
        ("On", if m.note.is_empty() { "Pair keyboards, mice and other devices below" } else { m.note.as_str() })
    } else if m.down {
        ("Off", "It runs while Wi-Fi is on (it shares the chip)")
    } else {
        ("Starting…", if m.note.is_empty() { "" } else { m.note.as_str() })
    };
    f.medium(36.0).draw(c, head, 80, 290, if m.ready { VIOLET } else { CREAM });
    let small = f.regular(25.0);
    small.draw(c, &small.fit(line, card.width() - 80), 80, 334, if m.note_bad { ALERT } else { MUTED });
    let label = f.medium(23.0);
    label.draw(c, "MY DEVICES", 48, LIST_TOP - 20, MUTED);
    let (name, sub) = (f.medium(33.0), f.regular(24.0));
    for (i, b) in m.bonds.iter().enumerate() {
        let r = row(i);
        slab(c, r, 24.0, bg(Hit::Bond(i)));
        name.draw(c, &name.fit(&b.name, r.width() - 120), r.x0 + 32, r.y0 + 50, CREAM);
        sub.draw(c, if b.hid { "Keyboard or mouse" } else { "Paired" }, r.x0 + 32, r.y0 + 88, MUTED);
    }
    if m.bonds.is_empty() {
        sub.draw(c, "None yet", 48, LIST_TOP + 40, MUTED);
    }
    let top = near_row(m.bonds.len(), 0).y0;
    label.draw(c, if scanning { "NEARBY · LOOKING…" } else { "NEARBY" }, 48, top - 20, MUTED);
    let shown = NEAR_SHOWN.saturating_sub(m.bonds.len().saturating_sub(1));
    for (i, n) in m.nearby.iter().take(shown).enumerate() {
        let r = near_row(m.bonds.len(), i);
        slab(c, r, 24.0, bg(Hit::Near(i)));
        name.draw(c, &name.fit(&n.name, r.width() - 120), r.x0 + 32, r.y0 + 50, CREAM);
        let state = if m.pairing.as_deref() == Some(n.addr.as_str()) { "Pairing…" } else { "Tap to pair" };
        sub.draw(c, state, r.x0 + 32, r.y0 + 88, if m.pairing.is_some() { VIOLET } else { MUTED });
    }
    if m.nearby.is_empty() && m.ready {
        sub.draw(c, if scanning { "Looking for devices…" } else { "No devices found" }, 48, top + 44, MUTED);
    }
    slab(c, SCAN, 30.0, bg(Hit::Scan));
    f.bold(34.0).centered(c, if scanning { "Scanning…" } else { "Scan again" }, SCAN.x0, SCAN.x1, SCAN.y0 + 70, if scanning { MUTED } else { CREAM });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_become_the_page() {
        let mut m = Model::default();
        m.line("ready 00:00:46:76:63:01/p");
        assert!(m.ready);
        // A name in the scan response; an unnamed advertiser is not listed.
        m.line("adv d0:01:02:03:04:05/p -60 4 0409 4d6163");
        m.line("adv d0:01:02:03:04:05/p -60 4 04094d6163");
        m.line("adv c4:00:00:00:00:01/r -40 0 020106");
        m.line("adv e1:00:00:00:00:0b/p -45 4 09094b6579626f617264");
        assert_eq!(m.nearby.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), ["Keyboard", "Mac"]);
        m.line(&format!("bond e1:00:00:00:00:0b/p hid authenticated {}", "4b6579626f617264"));
        assert_eq!(m.bonds, [Bonded { addr: "e1:00:00:00:00:0b/p".into(), name: "Keyboard".into(), hid: true }]);
        assert_eq!(m.nearby.len(), 1, "a bonded device is not offered again");
        m.pairing = Some("d0:01:02:03:04:05/p".into());
        m.line("pair-failed d0:01:02:03:04:05/p 0c");
        assert_eq!((m.pairing.clone(), m.note.as_str(), m.note_bad), (None, "The codes did not match, or you said no.", true));
        m.line("paired d0:01:02:03:04:05/p");
        assert_eq!(m.note, "Paired with Mac");
        m.line("forgot e1:00:00:00:00:0b/p");
        assert!(m.bonds.is_empty());
        m.line("down");
        assert!(!m.ready && m.down && m.nearby.is_empty());
    }

    /// SETTINGS_PREVIEW=dir also draws this page (bluetooth-*.rgba).
    #[test]
    fn preview() {
        let Ok(dir) = std::env::var("SETTINGS_PREVIEW") else { return };
        let fonts = Fonts::load();
        let mut m = Model::default();
        for l in ["ready 00:00:46:76:63:01/p", "bond e1:00:00:00:00:0b/p hid authenticated 4b6579626f617264",
                  "adv d0:01:02:03:04:05/p -60 4 04094d6163", "adv c0:01:02:03:04:06/r -70 4 0609536570656b"] {
            m.line(l);
        }
        let mut c = Canvas::new(violet::W, violet::H);
        for (name, open) in [("bluetooth-list", None), ("bluetooth-device", Some(0))] {
            m.open = open;
            draw(&mut c, &fonts, &m, None, true);
            let bytes: Vec<u8> = c.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]).collect();
            std::fs::write(format!("{dir}/{name}.rgba"), bytes).unwrap();
        }
    }
}
