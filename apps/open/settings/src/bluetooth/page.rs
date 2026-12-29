//! Bluetooth's pages in Studio (675 of the canvas, as rows since version 23): what the sound plays on, where there is a choice; the devices this phone knows, behind each its own page; and those
//! near, which one pairs. Headphones are connected with the word at the end of their row, and disconnected on their page. There is no switch: it is on while somebody needs it, and nothing can
//! turn it off by itself. It looks for what is near as long as the page is open.
use super::*;
use crate::{
    faceplate::Action,
    leaf::Did,
    sheet::{self, End, Piece, Row, Sheet, Sign},
};

#[derive(Clone, PartialEq, Debug)]
pub(super) enum Act {
    /// What the sound plays on.
    Output,
    /// A device by its address: the list may change under a finger.
    Open(Id),
    Pair(Id),
    /// Headphones this phone knows.
    Connect(String),
    Disconnect,
    AskForget(Id),
    WifiOn,
    /// It did not start: once more.
    Again,
}

/// Between two looks around (each is 12 seconds long).
const RESTS: Duration = Duration::from_secs(6);
/// The controller takes a moment to start; after so long it will not.
const STARTS: Duration = Duration::from_secs(12);

const FAR: &str = "Couldn\u{2019}t reach the headphones";

type P = Piece<Act>;

/// What it is, as far as its name says so.
fn sign(name: &str, hid: bool, audio: bool) -> Sign {
    let name = name.to_lowercase();
    let is = |words: &[&str]| words.iter().any(|w| name.contains(w));
    Sign::Own(match () {
        _ if is(&["mouse", "trackpad", "trackball"]) => "mouse",
        _ if hid || is(&["keyboard"]) => "keyboard",
        _ if is(&["head", "buds", "earph", "airpod"]) => "headphones",
        _ if is(&["speaker", "sound", "boom", "home"]) => "loudspeaker",
        _ if audio => "headphones",
        _ => "bluetooth",
    })
}

/// Which row a device has, in whatever group it stands.
fn key_of(id: &Id) -> String {
    format!("{} {}", if id.1 { "headphones" } else { "device" }, id.0)
}

impl App {
    fn pieces(&self) -> Vec<P> {
        let (m, note) = (&self.model, |text: &str| Piece::Note(text.into()));
        if !m.ready {
            return match self.dev.is_some() || m.down {
                _ if m.down && self.with_wifi => vec![Piece::Row(Row::new("Wi-Fi is off").end(End::Pill("Turn on")).act(Act::WifiOn)), note("Bluetooth is on while Wi-Fi is on.")],
                true if self.starts() => vec![Piece::Row(Row::new("Bluetooth starts").end(End::Going))],
                true => vec![Piece::Row(Row::new("Bluetooth did not start").end(End::Pill("Try again")).act(Act::Again))],
                false => vec![note("Bluetooth is not available.")],
            };
        }
        let mut out = Vec::new();
        if m.bonds.iter().any(|b| b.audio) || m.connected.is_some() {
            let on = m.connected.as_deref().filter(|_| m.active).map_or_else(|| m.local().into(), |addr| m.name(addr));
            out.push(Piece::Row(Row::new(output::PLAYS).key("output").value(on).leads(Act::Output)));
        }
        if !m.bonds.is_empty() {
            out.push(Piece::label("Yours"));
            out.extend(m.bonds.iter().map(|b| Piece::Row(self.known(b))));
        }
        out.push(Piece::Label { key: "near", text: "Near".into(), going: self.scanning() });
        // (one that is paired goes up to the others: it is the same row there)
        out.extend(m.nearby.iter().map(|n| {
            let id = (n.addr.clone(), n.audio);
            let row = Row::new(n.name.clone()).key(key_of(&id)).sign(sign(&n.name, false, n.audio));
            let (paired, later) = (if n.audio { &m.connecting } else { &m.pairing }, self.later.as_ref().filter(|_| n.audio));
            Piece::Row(if paired.as_ref().or(later) == Some(&n.addr) { row.end(End::Going) } else { row.end(End::Pill("Pair")).act(Act::Pair(id)) })
        }));
        if m.nearby.is_empty() {
            out.push(note("What you want to pair has to be ready for it."));
        }
        if m.unavailable {
            out.push(note("This phone plays no sound over Bluetooth."));
        }
        out
    }
    /// It may still be starting.
    fn starts(&self) -> bool {
        self.since.elapsed() < STARTS
    }
    /// One this phone knows: a page lies behind it. Headphones say whether they are connected, or that they can be.
    fn known(&self, b: &Bonded) -> Row<Act> {
        let (m, id) = (&self.model, (b.addr.clone(), b.audio));
        let row = Row::new(b.name.clone()).key(key_of(&id)).sign(sign(&b.name, b.hid, b.audio)).leads(Act::Open(id));
        match () {
            _ if !b.audio => row,
            _ if m.connecting.as_ref() == Some(&b.addr) => row.end(End::Going),
            _ if m.connected.as_ref() == Some(&b.addr) => row.value("Connected"),
            _ if m.unavailable => row,
            _ => row.also(End::Pill("Connect"), Act::Connect(b.addr.clone())),
        }
    }
    fn device(&self, b: &Bonded) -> Vec<P> {
        let (m, mut out) = (&self.model, Vec::new());
        if b.audio && !m.unavailable {
            out.push(Piece::Row(match () {
                _ if m.connecting.as_ref() == Some(&b.addr) => Row::new("Connecting").key("link").end(End::Going),
                _ if m.connected.as_ref() == Some(&b.addr) => Row::new("Disconnect").key("link").act(Act::Disconnect),
                _ => Row::new("Connect").key("link").act(Act::Connect(b.addr.clone())),
            }));
            out.push(Piece::Gap);
        }
        out.push(Piece::Row(Row::new("Forget this device").act(Act::AskForget((b.addr.clone(), b.audio)))));
        if b.hid {
            out.push(Piece::Note("It connects by itself when it is near.".into()));
        }
        out
    }
    fn bond(&self, id: &Option<Id>) -> Option<&Bonded> {
        id.as_ref().and_then(|(addr, audio)| self.model.bonds.iter().find(|b| b.addr == *addr && b.audio == *audio))
    }
    /// The page in view, or (`under`) the one it lies on.
    fn sheet_of(&self, under: bool) -> Sheet<Act> {
        let f = &self.pages.f;
        match self.bond(&self.open).filter(|_| !under) {
            None => Sheet::lay(f, "Bluetooth", self.pieces(), sheet::FOOT),
            Some(b) => Sheet::lay(f, b.name.clone(), self.device(b), sheet::FOOT),
        }
    }
    fn sheet(&self) -> Sheet<Act> {
        self.sheet_of(false)
    }
    /// The devices again.
    fn close(&mut self) {
        self.open = None;
        self.pages.go(0);
    }
    /// The page over them was drawn away.
    pub fn left(&mut self) {
        self.open = None;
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
        self.pages.lively(&self.sheet())
    }
    pub(super) fn tick_studio(&mut self) -> bool {
        let started = self.starts();
        let busy = self.model.pairing.is_some() || self.model.connecting.is_some();
        if self.scan_until.is_some() || busy {
            self.rests = Some(Instant::now());
        }
        if self.model.ready && !self.behind && !busy && self.rests.is_none_or(|at| at.elapsed() > RESTS) {
            self.scan();
            self.rests = Some(Instant::now());
        }
        // (heard of again, they are paired; not within this look, they are not near any more)
        if let Some(addr) = self.later.take() {
            match self.scan_until {
                _ if self.model.found(&addr) => self.connect(&addr),
                Some(_) => self.later = Some(addr),
                None => self.pages.say(FAR, ""),
            }
        }
        // (forgotten, it has no page any more)
        if self.open.is_some() && self.bond(&self.open).is_none() {
            self.close();
        }
        self.pages.tick(&self.sheet()) | (started != std::mem::replace(&mut self.starting, started))
    }
    pub(super) fn touch_studio(&mut self, kind: u16, x: i32, y: i32, t_us: u64) {
        if let Some(did) = self.pages.touch(&self.sheet(), kind, x, y, t_us) {
            self.follow(did);
        }
    }
    fn follow(&mut self, did: Did<Act>) {
        match did {
            Did::Back if self.open.is_none() => {
                self.leave();
                self.exit = true;
            }
            Did::Back => self.close(),
            Did::Yes => {
                if let Some((addr, audio)) = self.asks.take() {
                    self.say(&format!("{}forget {addr}", if audio { "audio " } else { "" }));
                }
            }
            Did::Chose(n) => self.plays_on(n),
            Did::Act(Act::Output) => self.show_output(),
            Did::Act(Act::Open(id)) => {
                self.open = Some(id);
                self.pages.go(1);
            }
            Did::Act(Act::Pair(_) | Act::Connect(_)) if self.model.pairing.is_some() || self.model.connecting.is_some() || self.later.is_some() => {}
            // (the host names them by what it has found: a look that has just begun has found nobody yet)
            Did::Act(Act::Pair((addr, true))) if self.scan_until.is_some() && !self.model.found(&addr) => self.later = Some(addr),
            Did::Act(Act::Pair((addr, true)) | Act::Connect(addr)) => self.connect(&addr),
            Did::Act(Act::Pair((addr, false))) => self.pair(&addr),
            Did::Act(Act::Disconnect) => self.say("audio disconnect"),
            Did::Act(Act::AskForget(id)) => {
                self.asks = Some(id);
                if let Some(b) = self.bond(&self.asks) {
                    let name = b.name.clone();
                    self.pages.ask(format!("Forget {name}?"), "You have to pair it again to use it.", "Forget");
                }
            }
            Did::Act(Act::Again) => self.enter(),
            Did::Act(Act::WifiOn) => self.wants = Some(Action::Online),
            Did::Slid(..) | Did::Rests(..) | Did::Hours(..) => {}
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

    /// The box over the page has come up, and is answered with its right key; or with row `n` of it.
    fn yes(app: &mut App) {
        tap(app, 270.0, 750.0);
    }
    fn tap(app: &mut App, x: f32, y: f32) {
        ends(app);
        assert!(app.pages.asks());
        std::thread::sleep(Duration::from_millis(420));
        let _ = drawn(app);
        for kind in [TOUCH_DOWN, TOUCH_UP] {
            app.touch(kind, (x * fp::SCALE) as i32, (y * fp::SCALE) as i32, 0);
        }
        ends(app);
    }
    /// Everything has come to its place.
    fn ends(app: &mut App) {
        for _ in 0..90 {
            let _ = drawn(app);
            app.tick();
            if !app.moving() {
                return;
            }
            std::thread::sleep(Duration::from_millis(12));
        }
        panic!("it never rests");
    }

    /// Headphones: found, paired, connected, what the sound plays on, and gone again. Each of them is said by the host before it stands there.
    #[test]
    fn headphones_are_paired_connected_and_chosen() {
        let _held = look::hold_worn();
        for dark in [false, true] {
            studio(dark);
            let name = |n: &str| format!("{n}{}", if dark { "-dark" } else { "" });
            let mut app = App::new();
            // it starts; it does not; once more
            app.model.line("status down 00:00:00:00:00:00/p links=0 bonds=0");
            ends(&mut app);
            shot(&drawn(&app), &name("bt-starts"));
            app.since = Instant::now() - STARTS;
            ends(&mut app);
            shot(&drawn(&app), &name("bt-failed"));
            touch(&mut app, |a| *a == Act::Again);
            assert!(app.starts() && !app.model.down);
            for l in ["ready 00:00:46:76:63:01/p", "bonds 0", "scanning on", "audio scanning on"] {
                app.model.line(l);
            }
            app.scan();
            ends(&mut app);
            shot(&drawn(&app), &name("bt-nobody"));
            for l in ["audio found 02:02:03:04:05:06/p 53747564696f204865616470686f6e6573", "audio found 02:02:03:04:05:07/p 30323a30323a30333a30343a30353a30372f70", "adv c0:01:02:03:04:06/r -70 4 09094b6579626f617264"] {
                app.model.line(l);
            }
            ends(&mut app);
            assert_eq!(app.model.nearby.iter().map(|n| n.name.as_str()).collect::<Vec<_>>(), ["Studio Headphones", "02:02:03:04:05:07", "Keyboard"]);
            shot(&drawn(&app), &name("bt-near"));
            let studio = |a: &Act, of: fn(Id) -> Act| *a == of(("02:02:03:04:05:06/p".into(), true));
            // a look that begins anew: the host forgot what it had found. They are paired as soon as it has found them again
            app.scan();
            touch(&mut app, |a| studio(a, Act::Pair));
            assert!(app.later.is_some() && app.sent.last().map(String::as_str) != Some("audio connect 02:02:03:04:05:06/p"));
            app.model.line("audio found 02:02:03:04:05:06/p 53747564696f204865616470686f6e6573");
            ends(&mut app);
            assert_eq!((app.sent.last().map(String::as_str), app.later.is_none(), app.scan_until), (Some("audio connect 02:02:03:04:05:06/p"), true, None));
            app.model.line("audio connecting 02:02:03:04:05:06/p");
            app.model.line("audio scanning off");
            app.model.line("scanning off");
            ends(&mut app);
            shot(&drawn(&app), &name("bt-connecting"));
            let sent = app.sent.len();
            app.rests = Instant::now().checked_sub(3 * RESTS);
            ends(&mut app);
            assert_eq!(app.sent.len(), sent, "nobody looks around while it connects");
            // paired, it goes up; a bond is not a connection, nor that what the sound plays on
            for l in ["audio paired 02:02:03:04:05:06/p", "audio bond 02:02:03:04:05:06/p 53747564696f204865616470686f6e6573"] {
                app.model.line(l);
            }
            let known = |app: &App| app.sheet().put.iter().filter_map(|q| if let Piece::Row(r) = &q.piece { (r.name == "Studio Headphones").then(|| (r.end, r.value.clone())) } else { None }).collect::<Vec<_>>();
            let plays = |app: &App| app.sheet().put.iter().find_map(|q| if let Piece::Row(r) = &q.piece { (r.key == "output").then(|| r.value.clone()) } else { None });
            assert_eq!((known(&app), plays(&app).as_deref()), (vec![(End::Going, String::new())], Some("This phone")));
            app.model.line("audio connected 02:02:03:04:05:06/p");
            app.model.line("audio active 02:02:03:04:05:06/p");
            assert_eq!((known(&app), plays(&app).as_deref()), (vec![(End::None, "Connected".into())], Some("Studio Headphones")));
            ends(&mut app);
            shot(&drawn(&app), &name("bt-connected"));
            // the box: the check waits for the host
            touch(&mut app, |a| *a == Act::Output);
            ends(&mut app);
            shot(&drawn(&app), &name("bt-output"));
            tap(&mut app, 100.0, 710.0);
            assert_eq!((app.sent.last().map(String::as_str), app.pages.asks(), plays(&app).as_deref()), (Some("audio select speaker"), false, Some("Studio Headphones")));
            app.model.line("audio speaker 02:02:03:04:05:06/p");
            assert_eq!((known(&app)[0].1.as_str(), plays(&app).as_deref()), ("Connected", Some("This phone")));
            touch(&mut app, |a| *a == Act::Output);
            tap(&mut app, 100.0, 760.0);
            assert_eq!(app.sent.last().map(String::as_str), Some("audio select headphones"));
            app.model.line("audio active 02:02:03:04:05:06/p");
            // while the sound plays on them nobody looks for more headphones
            app.sent.clear();
            app.rests = Instant::now().checked_sub(3 * RESTS);
            app.tick();
            assert_eq!(app.sent, ["scan on"]);
            // its page
            touch(&mut app, |a| studio(a, Act::Open));
            shot(&drawn(&app), &name("bt-headphones"));
            touch(&mut app, |a| *a == Act::Disconnect);
            assert_eq!(app.sent.last().map(String::as_str), Some("audio disconnect"));
            app.model.line("audio disconnected 02:02:03:04:05:06/p");
            ends(&mut app);
            touch(&mut app, |a| *a == Act::Connect("02:02:03:04:05:06/p".into()));
            assert_eq!(app.sent.last().map(String::as_str), Some("audio connect 02:02:03:04:05:06/p"));
            app.model.line("audio connecting 02:02:03:04:05:06/p");
            app.model.line("audio failed 02:02:03:04:05:06/p timeout");
            app.close();
            ends(&mut app);
            assert_eq!(known(&app), [(End::Pill("Connect"), String::new())]);
            shot(&drawn(&app), &name("bt-known"));
            // opened by Music it waits for what there is to choose from
            let mut app = App::new();
            app.show_output();
            app.tick();
            assert!(!app.pages.asks() && app.moving());
            app.model.line("bonds 0");
            for l in ["audio bond 02:02:03:04:05:06/p 53747564696f204865616470686f6e6573", "audio bond 02:02:03:04:05:08/p 4b69746368656e20537065616b6572"] {
                app.model.line(l);
            }
            app.tick();
            std::thread::sleep(2 * Duration::from_millis(60));
            app.tick();
            assert!(app.pages.asks());
            ends(&mut app);
            shot(&drawn(&app), &name("bt-choose"));
            // what becomes of it is written in it as long as it stands there
            app.model.line("ready 00:00:46:76:63:01/p");
            app.model.line("audio connecting 02:02:03:04:05:08/p");
            ends(&mut app);
            shot(&drawn(&app), &name("bt-choose-connecting"));
        }
        look::wear(look::Settings::default());
    }

    #[test]
    fn a_device_is_paired_opened_and_forgotten() {
        let _held = look::hold_worn();
        for dark in [false, true] {
            studio(dark);
            let name = |n: &str| format!("{n}{}", if dark { "-dark" } else { "" });
            let mut app = App::new();
            shot(&drawn(&app), &name("bt-none"));
            (app.with_wifi, app.since) = (true, Instant::now());
            app.model.line("down");
            rest(&mut app);
            shot(&drawn(&app), &name("bt-off"));
            touch(&mut app, |a| *a == Act::WifiOn);
            assert_eq!(app.wants.take(), Some(Action::Online), "it is on with Wi-Fi, and that is what one is offered");
            for l in ["ready 00:00:46:76:63:01/p", "bond e1:00:00:00:00:0b/p hid authenticated 4b6579626f617264", "bond e1:00:00:00:00:0c/p app authenticated 4d6f757365",
                      "adv d0:01:02:03:04:05/p -60 4 0b094865616470686f6e6573", "adv c0:01:02:03:04:06/r -70 4 0809537065616b6572"] {
                app.model.line(l);
            }
            app.pages = Stack::new();
            app.scan();
            shot(&drawn(&app), &name("bt-full"));
            touch(&mut app, |a| matches!(a, Act::Pair(at) if at.0.starts_with("d0")));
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
            touch(&mut app, |a| matches!(a, Act::Open(at) if at.0.ends_with("0b/p")));
            assert_eq!((app.open.clone(), app.pages.take_slide(), app.sheet().name.as_str()), (Some(("e1:00:00:00:00:0b/p".into(), false)), Some(true), "Keyboard"));
            shot(&drawn(&app), &name("bt-device"));
            touch(&mut app, |a| matches!(a, Act::AskForget(_)));
            yes(&mut app);
            assert_eq!(app.sent.last().map(String::as_str), Some("forget e1:00:00:00:00:0b/p"));
            touch(&mut app, |a| matches!(a, Act::AskForget(_)));
            assert!(app.pages.asks() && app.model.bonds.len() == 3 && !app.at_top(), "asked first");
            app.model.line("forgot e1:00:00:00:00:0b/p");
            app.tick_studio();
            assert_eq!((app.model.bonds.len(), app.open.clone(), app.pages.take_slide()), (2, None, Some(false)), "and its page goes with it");
        }
        look::wear(look::Settings::default());
    }

    #[test]
    fn a_device_shows_what_it_is() {
        for (name, hid, audio, is) in [("Magic Mouse", true, false, "mouse"), ("MX Keys", true, false, "keyboard"), ("AirPods Pro", false, false, "headphones"), ("Living room speaker", false, true, "loudspeaker"), ("WH-1000", false, true, "headphones"), ("Thermometer", false, false, "bluetooth")] {
            assert_eq!(sign(name, hid, audio), Sign::Own(is), "{name}");
        }
    }
}
