//! Bluetooth's pages in Studio (675 of the canvas, as rows since version 23): the devices this phone knows, behind each its own page, and those near, which one pairs. There is no switch: it
//! runs while Wi-Fi is on, and nothing can turn it off by itself. It looks for what is near as long as the page is open.
use super::*;
use crate::{
    faceplate::Action,
    leaf::Did,
    sheet::{self, End, Piece, Row, Sheet, Sign},
};
use std::time::{Duration, Instant};

#[derive(Clone, PartialEq, Debug)]
pub(super) enum Act {
    /// A device by its address: the list may change under a finger.
    Open(String, bool),
    Pair(String, bool),
    Connect(String),
    Disconnect,
    Output,
    AskForget(String, bool),
    WifiOn,
    Retry,
}

/// Between two looks around (each is 12 seconds long).
const RESTS: Duration = Duration::from_secs(6);

type P = Piece<Act>;

/// What it is, as far as its name says so.
fn sign(name: &str, hid: bool) -> Sign {
    let name = name.to_lowercase();
    let is = |words: &[&str]| words.iter().any(|w| name.contains(w));
    Sign::Own(match () {
        _ if is(&["mouse", "trackpad", "trackball"]) => "mouse",
        _ if hid || is(&["keyboard"]) => "keyboard",
        _ if is(&["head", "buds", "earph", "airpod"]) => "headphones",
        _ if is(&["speaker", "sound", "boom", "home"]) => "loudspeaker",
        _ => "bluetooth",
    })
}

impl App {
    fn pieces(&self) -> Vec<P> {
        let (m, note) = (&self.model, |text: &str| Piece::Note(text.into()));
        if !m.ready {
            return match (m.down, self.dev.is_some()) {
                (true, _) => vec![Piece::Row(Row::new("Wi-Fi is off").end(End::Pill("Turn on")).act(Act::WifiOn)), note("Bluetooth is on while Wi-Fi is on.")],
                (_, true) => vec![Piece::Row(Row::new("Bluetooth starts").end(End::Going))],
                // The host returns EBUSY until it can read the bond store,
                // or if all its client slots are occupied. Retry only on tap.
                _ if m.open_error == Some(io::ErrorKind::ResourceBusy) =>
                    vec![Piece::Row(Row::new("Bluetooth is busy").end(End::Pill("Retry")).act(Act::Retry))],
                _ => vec![note("Bluetooth is not available.")],
            };
        }
        let mut out = Vec::new();
        if !m.unavailable {
            let destination = m.connected.as_ref().filter(|_| m.active).map_or_else(|| m.local().to_string(), |a| m.name(a));
            out.push(Piece::Row(Row::new("Audio output").value(destination).leads(Act::Output)));
        }
        if !m.bonds.is_empty() {
            out.push(Piece::label("Yours"));
            out.extend(m.bonds.iter().map(|b| {
                let row = Row::new(b.name.clone()).key(format!("device {}{}", b.addr, if b.audio { "/audio" } else { "" }))
                    .sign(sign(&b.name, b.hid)).leads(Act::Open(b.addr.clone(), b.audio));
                Piece::Row(if b.audio && m.connected.as_ref() != Some(&b.addr) {
                    if m.connecting.as_ref() == Some(&b.addr) { row.end(End::Going) }
                    else { row.also(End::Pill("Connect"), Act::Connect(b.addr.clone())) }
                } else if b.audio { row.value("Connected") } else { row })
            }));
        }
        out.push(Piece::Label { key: "near", text: "Near".into(), going: self.scanning() });
        // (one that is paired goes up to the others: it is the same row there)
        out.extend(m.nearby.iter().map(|n| {
            let row = Row::new(n.name.clone()).key(format!("device {}{}", n.addr, if n.audio { "/audio" } else { "" })).sign(sign(&n.name, false));
            let going = if n.audio { m.connecting.as_deref() } else { m.pairing.as_deref() } == Some(n.addr.as_str());
            Piece::Row(if going { row.end(End::Going) } else { row.end(End::Pill("Pair")).act(Act::Pair(n.addr.clone(), n.audio)) })
        }));
        if m.nearby.is_empty() {
            out.push(note("What you want to pair has to be ready for it."));
        }
        out
    }
    /// The page in view, or (`under`) the one it lies on.
    fn sheet_of(&self, under: bool) -> Sheet<Act> {
        let f = &self.pages.f;
        match self.model.bonds.iter().find(|b| b.addr == self.open && b.audio == self.open_audio).filter(|_| !under) {
            None => Sheet::lay(f, "Bluetooth", self.pieces(), sheet::FOOT),
            Some(b) => {
                let mut pieces = Vec::new();
                if b.audio {
                    if self.model.connected.as_ref() == Some(&b.addr) {
                        pieces.push(Piece::Row(Row::new("Audio output").leads(Act::Output)));
                        pieces.push(Piece::Row(Row::new("Disconnect").act(Act::Disconnect)));
                    } else {
                        pieces.push(Piece::Row(Row::new("Connect").act(Act::Connect(b.addr.clone()))));
                    }
                }
                pieces.push(Piece::Row(Row::new("Forget this device").act(Act::AskForget(b.addr.clone(), b.audio))));
                if b.hid { pieces.push(Piece::Note("It connects by itself when it is near.".into())); }
                Sheet::lay(f, b.name.clone(), pieces, sheet::FOOT)
            }
        }
    }
    fn sheet(&self) -> Sheet<Act> {
        self.sheet_of(false)
    }
    /// The devices again.
    fn close(&mut self) {
        self.open.clear();
        self.pages.go(0);
    }
    /// The page over them was drawn away.
    pub fn left(&mut self) {
        self.open.clear();
        self.pages.left(0);
    }

    pub(super) fn draw_studio(&self, c: &mut Canvas) {
        self.pages.draw(c, &self.sheet());
        self.pages.draw_over(c);
    }
    pub fn draw_under(&self, c: &mut Canvas) {
        self.pages.draw_under(c, &self.sheet_of(true));
    }
    pub fn lively(&self) -> Vec<violet::Rect> {
        if self.output.visible() || self.feedback.width.moving() {
            vec![fp::studio::rect(0., 0., 360., 800.)]
        } else { self.pages.lively(&self.sheet()) }
    }
    pub(super) fn tick_studio(&mut self) -> bool {
        if self.model.ready && !self.scanning() && self.scan_until.is_none() && self.model.connecting.is_none() && self.model.pairing.is_none() && self.rests.is_none_or(|at| at.elapsed() > RESTS) {
            self.scan();
        }
        if self.scanning() {
            self.rests = Some(Instant::now());
        }
        // (forgotten, it has no page any more)
        if !self.open.is_empty() && !self.model.bonds.iter().any(|b| b.addr == self.open && b.audio == self.open_audio) {
            self.close();
        }
        self.pages.tick(&self.sheet())
    }
    pub(super) fn touch_studio(&mut self, kind: u16, x: i32, y: i32, t_us: u64) {
        if let Some(did) = self.pages.touch(&self.sheet(), kind, x, y, t_us) {
            self.follow(did);
        }
    }
    fn follow(&mut self, did: Did<Act>) {
        match did {
            Did::Back if self.open.is_empty() => {
                self.leave();
                self.exit = true;
            }
            Did::Back => self.close(),
            Did::Yes => {
                let addr = std::mem::take(&mut self.asks);
                if self.model.bonds.iter().any(|b| b.addr == addr && b.audio == self.asks_audio) {
                    self.say(&format!("{}forget {addr}", if self.asks_audio { "audio " } else { "" }));
                }
            }
            Did::Act(Act::Open(addr, audio)) => {
                self.open = addr;
                self.open_audio = audio;
                self.pages.go(1);
            }
            Did::Act(Act::Pair(addr, true)) if self.model.pairing.is_none() => self.connect(&addr),
            Did::Act(Act::Pair(addr, false)) if self.model.pairing.is_none() => self.pair(&addr),
            Did::Act(Act::AskForget(addr, audio)) => {
                if let Some(b) = self.model.bonds.iter().find(|b| b.addr == addr && b.audio == audio) {
                    self.pages.ask(format!("Forget {}?", b.name), "You have to pair it again to use it.", "Forget");
                    self.asks = addr;
                    self.asks_audio = audio;
                }
            }
            Did::Act(Act::Connect(addr)) => self.connect(&addr),
            Did::Act(Act::Disconnect) => self.say("audio disconnect"),
            Did::Act(Act::Output) => self.show_output(),
            Did::Act(Act::WifiOn) => self.wants = Some(Action::Online),
            Did::Act(Act::Retry) => self.enter(),
            Did::Act(Act::Pair(..)) | Did::Slid(..) | Did::Rests(..) | Did::Hours(..) => {}
        }
    }
    /// The devices' own numbers, for Settings' page for developers.
    pub fn facts(&self) -> Vec<(String, String)> {
        self.model.bonds.iter().map(|b| (b.name.clone(), b.addr.split('/').next().unwrap_or(&b.addr).to_uppercase())).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faceplate::rooms::tests::{shot, studio};
    use violet::{device::*, faceplate::look};

    fn drawn(app: &App) -> Canvas {
        let mut c = Canvas::new(violet::W, violet::H);
        app.draw(&mut c, &Fonts::faceplate());
        c
    }
    /// A finger on the part that does what is wanted; what that opens is there.
    fn touch(app: &mut App, want: impl Fn(&Act) -> bool) {
        rest(app);
        let sheet = app.sheet();
        let (n, i) = (0..sheet.put.len()).flat_map(|n| (0..8).map(move |i| (n, i))).find(|(n, i)| sheet.act(*n, *i).is_some_and(&want)).expect("such a part");
        let (q, at) = (&sheet.put[n], sheet.put[n].piece.spots(sheet.put[n].h)[i].at);
        let (x, y) = (((at[0] + at[2] / 2.0) * fp::SCALE) as i32, ((q.y + at[1] + at[3] / 2.0 - app.pages.off()) * fp::SCALE) as i32);
        app.touch(TOUCH_DOWN, x, y, 0);
        app.touch(TOUCH_UP, x, y, 0);
        rest(app);
    }
    fn rest(app: &mut App) {
        for _ in 0..70 {
            let _ = drawn(app);
            app.tick_studio();
            if !app.pages.moving() {
                break;
            }
            std::thread::sleep(Duration::from_millis(12));
        }
    }

    #[test]
    fn a_busy_host_can_be_retried_without_claiming_the_driver_is_missing() {
        let mut app = App::new();
        app.enter_with(Err(io::ErrorKind::ResourceBusy.into()));
        assert!(matches!(app.pieces().as_slice(), [Piece::Row(row)]
            if row.name == "Bluetooth is busy" && row.act == Some(Act::Retry)));
        app.enter_with(Err(io::ErrorKind::PermissionDenied.into()));
        assert!(matches!(app.pieces().as_slice(), [Piece::Note(message)]
            if message == "Bluetooth is not available."));
    }

    #[test]
    fn a_device_is_paired_opened_and_forgotten() {
        let _held = look::hold_worn();
        for dark in [false, true] {
            studio(dark);
            let name = |n: &str| format!("{n}{}", if dark { "-dark" } else { "" });
            let mut app = App::new();
            shot(&drawn(&app), &name("bt-none"));
            app.model.line("down");
            rest(&mut app);
            shot(&drawn(&app), &name("bt-off"));
            touch(&mut app, |a| *a == Act::WifiOn);
            assert_eq!(app.wants.take(), Some(Action::Online), "it is on with Wi-Fi, and that is what one is offered");
            app.scan();
            for l in ["ready 00:00:46:76:63:01/p", "bond e1:00:00:00:00:0b/p hid authenticated 4b6579626f617264", "bond e1:00:00:00:00:0c/p app authenticated 4d6f757365",
                      "adv d0:01:02:03:04:05/p -60 4 0b094865616470686f6e6573", "adv c0:01:02:03:04:06/r -70 4 0809537065616b6572"] {
                app.model.line(l);
            }
            app.pages = Stack::new();
            shot(&drawn(&app), &name("bt-full"));
            touch(&mut app, |a| matches!(a, Act::Pair(at, false) if at.starts_with("d0")));
            assert_eq!(app.model.pairing.as_deref(), Some("d0:01:02:03:04:05/p"));
            shot(&drawn(&app), &name("bt-pairing"));
            app.model.line("pair-failed d0:01:02:03:04:05/p 0c");
            // paired, it is the same row, and goes up to the others
            let row = |app: &App| app.sheet().put.iter().position(|q| matches!(&q.piece, Piece::Row(r) if r.name == "Headphones")).map(|n| (n, app.sheet().put[n].tag)).expect("it stands there");
            let near = row(&app);
            app.model.line("bond d0:01:02:03:04:05/p app authenticated 4865616470686f6e6573");
            assert!(row(&app).0 < near.0 && row(&app).1 == near.1);
            rest(&mut app);
            app.pages.take_slide();
            touch(&mut app, |a| matches!(a, Act::Open(at, false) if at.ends_with("0b/p")));
            assert_eq!((app.open.as_str(), app.pages.take_slide(), app.sheet().name.as_str()), ("e1:00:00:00:00:0b/p", Some(true), "Keyboard"));
            shot(&drawn(&app), &name("bt-device"));
            touch(&mut app, |a| matches!(a, Act::AskForget(..)));
            assert!(app.pages.asks() && app.model.bonds.len() == 3 && !app.at_top(), "asked first");
            app.model.line("forgot e1:00:00:00:00:0b/p");
            app.tick_studio();
            assert_eq!((app.model.bonds.len(), app.open.as_str(), app.pages.take_slide()), (2, "", Some(false)), "and its page goes with it");
        }
        look::wear(look::Settings::default());
    }

    #[test]
    fn studio_headphone_controls_use_host_audio_and_keep_confirmation() {
        use std::io::{Seek, SeekFrom, Read};
        let _held = look::hold_worn();
        studio(false);
        let path = std::env::temp_dir().join(format!("violet-headphone-ui-{}", std::process::id()));
        let mut commands = std::fs::OpenOptions::new().read(true).write(true).create_new(true).open(&path).unwrap();
        let mut app = App::new();
        app.dev = Some(commands.try_clone().unwrap());
        app.model.line("ready 00:00:46:76:63:01/p");
        app.scan();
        app.model.line("audio found a/p 42756473");
        touch(&mut app, |a| matches!(a, Act::Pair(addr, true) if addr == "a/p"));
        assert!(!app.model.active, "only a host reply confirms the destination");
        app.model.line("bond a/p hid authenticated 4b6579626f617264");
        app.model.line("audio bond a/p 42756473");
        app.model.line("audio active a/p");
        touch(&mut app, |a| matches!(a, Act::Open(addr, true) if addr == "a/p"));
        assert_eq!(app.sheet().name, "Buds");
        assert!(app.sheet().put.iter().enumerate().any(|(n, _)| app.sheet().act(n, 0) == Some(&Act::Disconnect)));
        app.follow(Did::Act(Act::Output));
        assert!(app.output.visible() && !app.at_top());
        app.output.rise.set(0.);
        touch(&mut app, |a| matches!(a, Act::AskForget(addr, true) if addr == "a/p"));
        commands.seek(SeekFrom::Start(0)).unwrap();
        let mut before = String::new(); commands.read_to_string(&mut before).unwrap();
        assert!(!before.contains("forget"));
        app.follow(Did::Yes);
        commands.seek(SeekFrom::Start(0)).unwrap();
        let mut after = String::new(); commands.read_to_string(&mut after).unwrap();
        assert!(after.contains("audio connect a/p\n") && after.contains("audio forget a/p\n"));
        assert!(!after.lines().any(|line| line == "pair a/p" || line == "forget a/p"));
        drop(app); drop(commands); std::fs::remove_file(path).unwrap();
        look::wear(look::Settings::default());
    }

    #[test]
    fn a_device_shows_what_it_is() {
        for (name, hid, is) in [("Magic Mouse", true, "mouse"), ("MX Keys", true, "keyboard"), ("AirPods Pro", false, "headphones"), ("Living room speaker", false, "loudspeaker"), ("Thermometer", false, "bluetooth")] {
            assert_eq!(sign(name, hid), Sign::Own(is), "{name}");
        }
    }
}
