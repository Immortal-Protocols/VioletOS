//! Settings › Bluetooth: the system's Bluetooth host through
//! /dev/violet/bluetooth (services/bluetooth/README.md has its lines).
//!
//! - The devices the phone is bonded with, from `bonds`; tap one for its page,
//!   then **Forget this device**, which asks first (a dialog), and the host
//!   deletes its keys.
//! - Devices nearby while the page is open (`scan on`): the ones that take
//!   connections and say their name. Tap one to pair: the host connects and
//!   pairs, and the six digits to compare (or to type on a keyboard) are
//!   shown by the system's own prompt (Display's trusted UI), never by this
//!   app. Settings only hears `paired` or `pair-failed`, and says it in a
//!   notice.
//!
//! The page is Faceplate's (os/apps/handset.js `bt`, `device`): rows in lists, a
//! lamp and a word for the state, a spinner while it pairs or scans. Bluetooth has
//! no switch here: it runs while Wi-Fi is on and cannot be turned off by itself (the page says
//! so while it is off: the controller is in the Wi-Fi chip, started for a scan or a join).
//!
//! The parsing and the page's state are plain code (`Model`), tested here;
//! the device is only opened in `App::enter`.
use std::fs::File;
use std::io::{Read, Write};

use super::faceplate::{self as fpage, Dialog, Lamp, Notice};
use violet::faceplate::{
    self as fp,
    parts::{self, Row, Tone, Trail, FULL, H},
    tokens::{device::HANDSET, layout},
    Typography,
};
use violet::{Canvas, Fonts};

const DEVICE: &str = "/dev/violet/bluetooth";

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
    /// A bonded device opened (its index).
    pub open: Option<usize>,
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
            // The answer to "status", asked as the page opens: a controller that has not been on
            // since the phone started says nothing by itself (only its going off is announced).
            ["status", state, ..] => {
                self.ready = *state == "ready";
                self.down = *state == "down";
                if self.down {
                    self.nearby.clear();
                }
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
                // a device paired
                violet::faceplate::feel::haptic("success");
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
    /// How far the back key has gone down: on the spring `press`, not in one frame.
    presses: parts::Presses,
    pub exit: bool,
    scan_until: Option<std::time::Instant>,
    fonts: Typography,
    /// "Forget {name}?", asked before the keys are deleted.
    dialog: Option<Dialog>,
    /// The dialog answered or cancelled, falling away (round 27: on the glide).
    closing: Option<Dialog>,
    /// What the host last said that the user should hear (paired, failed).
    notice: Option<Notice>,
}

/// What the page says while the controller is off: why, and what turns it on.
pub const OFF: &str = "Bluetooth shares the Wi-Fi chip. Connect to Wi-Fi to enable Bluetooth.";

/// One thing on the page: a label over a list, a list, or a line for an empty list.
enum Block {
    Label(&'static str, f32),
    List { y: f32, rows: Vec<Row>, hits: Vec<Option<Hit>>, lamps: Vec<Lamp>, spin: Vec<bool> },
    Empty(&'static str, f32),
}

/// Where the page's parts begin: under the name of the page (as every Settings page).
fn window_top() -> f32 {
    if super::studio::on() {
        return super::studio::PAGE_TOP;
    }
    parts::title_top(true) + fp::t().readout_md.line + layout::STACK_MD
}

impl App {
    pub fn new() -> App {
        App { model: Model::default(), dev: None, pressed: None, presses: parts::Presses::default(), exit: false, scan_until: None, fonts: Typography::load(), dialog: None, closing: None, notice: None }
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
        self.dialog = None;
        self.closing = None;
        self.notice = None;
        // (the page is seen anew: the back key, held as it went, is at rest)
        self.presses.clear();
        self.model = Model::default();
        self.dev = std::fs::OpenOptions::new().read(true).write(true).custom_flags(0o4000).open(DEVICE).ok();
        if self.dev.is_none() {
            self.model.note = "Bluetooth is not available".into();
            self.model.note_bad = true;
            return;
        }
        // (whether the controller is on, starting or off: `Model::line`)
        self.say("status");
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
    /// A dialog rising or falling away, a notice coming or going, the back key going down or
    /// coming back: it needs every frame.
    pub fn moving(&self) -> bool {
        self.presses.moving() | self.dialog.as_ref().is_some_and(Dialog::moving) || self.closing.is_some() || self.notice.as_ref().is_some_and(Notice::moving)
    }
    /// Reads what the host said. True when something changed.
    pub fn tick(&mut self) -> bool {
        let mut changed = false;
        let mut buf = [0u8; 1024];
        let said = self.model.note.clone();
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
        // a result of pairing is a notice from the top edge (handset.js: "Paired with {name}")
        if self.model.note != said && !self.model.note.is_empty() && self.model.pairing.is_none() {
            self.notice = Some(Notice::new(self.model.note.clone(), "", self.notice.take()));
        }
        // it comes out of the island and goes back on the glide (round 27)
        changed |= self.notice.as_mut().is_some_and(|n| n.step(violet::frame::time()));
        if self.notice.as_ref().is_some_and(Notice::gone) {
            self.notice = None;
            changed = true;
        }
        if self.closing.as_ref().is_some_and(Dialog::gone) {
            self.closing = None;
            changed = true;
        }
        if self.scan_until.is_some_and(|t| std::time::Instant::now() > t) && self.model.pairing.is_none() {
            self.scan_until = None;
            self.say("scan off");
            changed = true;
        }
        changed
    }

    /// The page as blocks, top to bottom, in logical pixels.
    fn plan(&self) -> Vec<Block> {
        let f = &self.fonts;
        let m = &self.model;
        let gap = layout::STACK_LG;
        let label_gap = layout::STACK_SM;
        let mut out = Vec::new();
        let mut y = window_top();
        let list = |out: &mut Vec<Block>, y: &mut f32, rows: Vec<(Row, Option<Hit>, Lamp, bool)>| {
            let h = super::studio::list_height_any(f, &rows.iter().map(|r| r.0.clone()).collect::<Vec<_>>());
            let (rows, rest): (Vec<Row>, Vec<_>) = rows.into_iter().map(|(r, hit, lamp, spin)| (r, (hit, lamp, spin))).unzip();
            let hits = rest.iter().map(|r| r.0).collect();
            let lamps = rest.iter().map(|r| r.1).collect();
            let spin = rest.iter().map(|r| r.2).collect();
            out.push(Block::List { y: *y, rows, hits, lamps, spin });
            *y += h;
        };
        if let Some(b) = m.open.and_then(|i| m.bonds.get(i)) {
            let kind = if b.hid { Row::new("Keyboard or mouse").caption("reconnects by itself") } else { Row::new("Paired") };
            list(&mut out, &mut y, vec![(kind, None, Lamp::Link, false), (Row::new("Address").value(b.addr.clone()), None, Lamp::None, false)]);
            y += gap;
            list(&mut out, &mut y, vec![(Row::new("Forget this device").icon("trash"), Some(Hit::Forget), Lamp::None, false)]);
            return out;
        }
        let (caption, lamp) = if m.ready {
            ("Pair keyboards, mice and other devices below", Lamp::On)
        } else if m.down {
            // (the controller is in the Wi-Fi chip, which Radio starts for a scan or a join)
            (OFF, Lamp::None)
        } else if self.dev.is_none() {
            ("Not available on this phone", Lamp::None)
        } else {
            ("", Lamp::Busy)
        };
        // Off: the word the Settings menu has on its Bluetooth row, with why and what to do. A
        // row of Studio keeps its caption to one line, so there the words stand under the row,
        // wrapped, as a note under a list does.
        let under = m.down && super::studio::on();
        let state = if caption.is_empty() || under { Row::new("Bluetooth") } else { Row::new("Bluetooth").caption(caption) };
        let state = if m.down { state.value("Off") } else { state };
        list(&mut out, &mut y, vec![(state, None, lamp, false)]);
        if under {
            y += label_gap;
            out.push(Block::Empty(OFF, y));
        }
        if !m.ready {
            return out;
        }
        y += gap + super::studio::label_top();
        out.push(Block::Label("My devices", y));
        y += parts::caption_style().line + label_gap;
        if m.bonds.is_empty() {
            out.push(Block::Empty("None yet", y));
            y += if super::studio::on() { super::studio::LINE } else { fp::t().readout_sm.line };
        } else {
            let rows = m.bonds.iter().enumerate().map(|(i, b)| (Row::new(b.name.clone()).caption(if b.hid { "Keyboard or mouse" } else { "Paired" }).trail(Trail::Chevron), Some(Hit::Bond(i)), Lamp::None, false)).collect();
            list(&mut out, &mut y, rows);
        }
        y += gap + super::studio::label_top();
        let scanning = self.scanning();
        out.push(Block::Label(if scanning { "Nearby \u{b7} looking\u{2026}" } else { "Nearby" }, y));
        y += parts::caption_style().line + label_gap;
        // as many as stand above Scan again
        let scan_h = Row::new("Scan again").icon("refresh").height(f, FULL);
        let room = H - HANDSET.safe_bottom - gap - scan_h - gap - y;
        let fits = ((room + super::studio::pitch(0.0)) / super::studio::pitch(fp::look().row)).floor().max(0.0) as usize;
        if m.nearby.is_empty() {
            out.push(Block::Empty(if scanning { "Looking for devices" } else { "No devices found" }, y));
            y += if super::studio::on() { super::studio::LINE } else { fp::t().readout_sm.line };
        } else {
            let rows = m
                .nearby
                .iter()
                .take(fits.max(1))
                .enumerate()
                .map(|(i, n)| {
                    let here = m.pairing.as_deref() == Some(n.addr.as_str());
                    // (pairing: an empty trail of the spinner's width keeps the value left of it)
                    let row = Row::new(n.name.clone()).value(if here { "pairing\u{2026}" } else { "pair" });
                    (if here { row.trail(Trail::Check(false)) } else { row }, Some(Hit::Near(i)), Lamp::None, here)
                })
                .collect();
            list(&mut out, &mut y, rows);
        }
        y += gap;
        list(&mut out, &mut y, vec![(Row::new(if scanning { "Scanning\u{2026}" } else { "Scan again" }).icon("refresh"), Some(Hit::Scan), Lamp::None, scanning)]);
        out
    }

    /// What is under a point, in logical pixels.
    pub fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        if super::studio::back_hit_any(x, y) {
            return Some(Hit::Back);
        }
        if !(layout::MARGIN..layout::MARGIN + FULL).contains(&x) {
            return None;
        }
        for block in self.plan() {
            if let Block::List { y: top, rows, hits, .. } = block {
                let mut edge = top;
                for (row, hit) in rows.iter().zip(hits) {
                    let h = super::studio::row_height_any(&self.fonts, row);
                    // (in Studio a touch in the seam under a row is that row's)
                    if y >= edge && y < edge + super::studio::pitch(h) {
                        return hit;
                    }
                    edge += super::studio::pitch(h);
                }
            }
        }
        None
    }

    pub fn touch(&mut self, kind: u16, x: i32, y: i32) {
        use violet::device::{TOUCH_DOWN, TOUCH_UP};
        let (x, y) = (x as f32 / fp::SCALE, y as f32 / fp::SCALE);
        if self.closing.is_some() && self.dialog.is_none() {
            // it is still falling away over its scrim: nothing under it is touched
            return;
        }
        if let Some(dialog) = self.dialog.as_mut() {
            let Some(yes) = dialog.touch(&self.fonts, kind, x, y) else { return };
            if let Some(dialog) = self.dialog.take() {
                dialog.close();
                self.closing = Some(dialog);
            }
            if yes {
                if let Some(b) = self.model.open.and_then(|i| self.model.bonds.get(i)).cloned() {
                    self.say(&format!("forget {}", b.addr));
                }
            }
            return;
        }
        match kind {
            TOUCH_DOWN => {
                self.pressed = self.hit(x, y);
                // the back key is square: felt as it goes down
                if self.pressed == Some(Hit::Back) {
                    violet::faceplate::feel::haptic("press");
                }
            }
            TOUCH_UP => {
                let Some(h) = self.pressed.take() else { return };
                if self.hit(x, y) != Some(h) {
                    return;
                }
                match h {
                    Hit::Back if self.model.open.is_some() => self.model.open = None,
                    Hit::Back => {
                        self.leave();
                        self.exit = true;
                    }
                    Hit::Bond(i) => self.model.open = Some(i),
                    Hit::Forget => {
                        if let Some(b) = self.model.open.and_then(|i| self.model.bonds.get(i)) {
                            self.dialog = Some(Dialog::new(format!("Forget {}?", b.name), "It has to be paired again before it can be used.", "Forget", Tone::Fault));
                        }
                    }
                    Hit::Near(i) if self.model.pairing.is_none() => {
                        if let Some(n) = self.model.nearby.get(i).cloned() {
                            self.model.pairing = Some(n.addr.clone());
                            self.model.note = format!("Pairing with {}\u{2026}", n.name);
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

    /// At its first page (no device opened, nothing asked), where the left edge draws it
    /// back to the menu.
    pub fn at_top(&self) -> bool {
        self.model.open.is_none() && self.dialog.is_none()
    }

    pub fn draw(&self, c: &mut Canvas, _old: &Fonts) {
        let f = &self.fonts;
        let m = &self.model;
        parts::ground(c);
        let back = self.pressed == Some(Hit::Back);
        let title = m.open.and_then(|i| m.bonds.get(i)).map_or("Bluetooth".to_string(), |b| b.name.clone());
        super::studio::head(c, f, &title, back, self.presses.travel(0, back));
        let x = layout::MARGIN;
        for block in self.plan() {
            match block {
                Block::Label(text, y) => super::studio::label_any(c, f, text, x, y),
                // (9 Dec) in Studio a group with nothing in it says so in one soft line, 28 in (as Wi-Fi's)
                Block::Empty(text, y) if super::studio::on() => {
                    super::studio::note(c, f, text, y);
                }
                Block::Empty(text, y) => f.label(c, fp::t().readout_sm, text, x + layout::PAD, y, fp::g().ink_1),
                Block::List { y, rows, hits, lamps, spin } => {
                    let pressed = self.pressed.and_then(|p| hits.iter().position(|h| *h == Some(p)));
                    let tops = super::studio::list_any(c, f, x, y, &rows, pressed);
                    for i in 0..rows.len() {
                        let h = super::studio::row_span(&tops, i);
                        fpage::row_lamp(c, x, FULL, tops[i], h, lamps[i]);
                        if spin[i] {
                            fpage::row_spinner(c, x, FULL, tops[i], h);
                        }
                    }
                }
            }
        }
        fp::home_indicator(c);
        if let Some(d) = self.dialog.as_ref().or(self.closing.as_ref()) {
            d.draw(c, f);
        }
        if let Some(n) = &self.notice {
            n.draw(c, f);
        }
    }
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
        // What the page asks as it opens: a controller that was never on says "down" only then.
        let mut m = Model::default();
        assert!(!m.ready && !m.down, "nothing known yet");
        m.line("status down 00:00:00:00:00:00/p links=0 bonds=0");
        assert!(!m.ready && m.down);
        m.line("status starting 00:00:00:00:00:00/p links=0 bonds=0");
        assert!(!m.ready && !m.down);
        m.line("status ready 00:00:46:76:63:01/p links=0 bonds=1");
        assert!(m.ready && !m.down);
    }

    /// SETTINGS_PREVIEW=dir also draws this page (bluetooth-*.rgba).
    #[test]
    fn preview() {
        let Ok(dir) = std::env::var("SETTINGS_PREVIEW") else { return };
        let fonts = Fonts::load();
        let mut app = App::new();
        for l in ["ready 00:00:46:76:63:01/p", "bond e1:00:00:00:00:0b/p hid authenticated 4b6579626f617264",
                  "adv d0:01:02:03:04:05/p -60 4 04094d6163", "adv c0:01:02:03:04:06/r -70 4 0609536570656b"] {
            app.model.line(l);
        }
        let mut c = Canvas::new(violet::W, violet::H);
        for (name, open) in [("bluetooth-list", None), ("bluetooth-device", Some(0))] {
            app.model.open = open;
            app.draw(&mut c, &fonts);
            let bytes: Vec<u8> = c.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]).collect();
            std::fs::write(format!("{dir}/{name}.rgba"), bytes).unwrap();
        }
        // The page while the controller is off, in the phone's look (Studio).
        let _l = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("seam", "4"), ("switchStyle", "soft")]));
        let mut app = App::new();
        app.model.line("status down 00:00:00:00:00:00/p links=0 bonds=0");
        app.draw(&mut c, &fonts);
        let bytes: Vec<u8> = c.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]).collect();
        std::fs::write(format!("{dir}/bluetooth-off.rgba"), bytes).unwrap();
    }
}
