//! Software update in Studio (692 of the canvas): the version it is about, large, what there is to say of it, and the one thing to do; and, while a system is built or
//! installed, Violet's dots, which put the phone together meanwhile (violet::faceplate::made; the owner, 27 December: "I like the animation, that's cool"), and how far that is. Once it is in its place
//! the outline closes in front of whoever looks on, and is the phone. Fetching, checking and installing are updates.rs, the same for both forms; what of a system the Mac built,
//! or of one that is only being tried, can be kept or left stands here too.
use super::*;
use std::{cell::RefCell, rc::Rc};
use violet::faceplate::made::{Form, Made, Moves, Stands, Thing, What};
use crate::{
    leaf::Did,
    pages::size,
    sheet::{self, Picture, Piece, Row, Sheet},
    studio::{Fill, Front},
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Act {
    Check,
    AskInstall,
    Restart,
    Mac(MacKey),
}

/// A whole system the agent brings from the Mac now ("agent.offer": "os|installing|45|Yellow~Music~Card").
#[derive(Clone, PartialEq, Debug)]
pub struct Offer {
    does: &'static str,
    share: f32,
    title: String,
}
impl Offer {
    pub fn read(raw: &str) -> Option<Offer> {
        let mut words = raw.trim().splitn(4, '|');
        if !words.next()?.starts_with("os") {
            return None;
        }
        let does = match words.next()? {
            "building" => "Building",
            "installing" | "verifying" => "Installing",
            _ => return None,
        };
        let share = words.next()?.parse::<u8>().ok()?.min(100) as f32 / 100.0;
        Some(Offer { does, share, title: words.next().unwrap_or("").trim().replace('~', " ") }).filter(|o| !o.title.is_empty() && o.title != "-")
    }
}

type P = Piece<Act>;
fn key(word: &str, fill: Fill, act: Act) -> P {
    Piece::Key { word: word.into(), front: Front::None, fill, act: Some(act) }
}
fn violet_n(v: Option<u32>) -> String {
    v.map_or_else(|| "Violet".into(), |v| format!("Violet {v}"))
}
/// The version it is about, large, and what there is to say of it.
fn about(v: Option<u32>, line: impl Into<String>) -> P {
    Piece::Figure { value: violet_n(v), line: line.into(), hold: None }
}

/// It is in its place, a picture further: the outline closes and becomes the phone, its screen in the grey of a tile.
fn is_done(made: &mut Made, dt: f32) {
    if made.stands() != Stands::Done {
        made.becomes(Thing { fill: crate::studio::t().tile, sign: String::new() });
    }
    made.step(1.0, Stands::Done, dt);
}

/// How often what others say of an update is looked at while the page is open.
const HEARS_EVERY: std::time::Duration = std::time::Duration::from_secs(1);

impl App {
    /// How far a system on its way is, 0 to 1: one the phone fetches, or one of the Mac's.
    fn share(&self) -> Option<f32> {
        if let Some(o) = &self.offer {
            return Some(o.share);
        }
        match self.phase() {
            Phase::Checking if self.installs => Some(0.0),
            Phase::Downloading { done, total } => Some(done as f32 / total.max(1) as f32 * 0.8),
            Phase::Verifying { done, total } => Some(0.8 + done as f32 / total.max(1) as f32 * 0.2),
            _ => None,
        }
    }

    /// The phone, as far as it is put together: from her ring on, if it begins in front of somebody.
    fn made(&self, share: f32) -> &Rc<RefCell<Made>> {
        self.made.get_or_init(|| {
            let side = crate::signs::LARGE;
            Rc::new(RefCell::new(if share > 0.1 { Made::at(What::Phone, Form::Large, side, share) } else { Made::begins(What::Phone, Form::Large, side) }))
        })
    }
    /// Something of it is on its way: it has every picture of the panel.
    pub fn flies(&self) -> bool {
        self.made.get().is_some_and(|m| m.borrow().moves() == Moves::Flies)
    }

    /// The newer version that is there, and how large it is, as far as it is known.
    fn new_one(&self) -> Option<(u32, u64)> {
        match self.phase() {
            Phase::Found(v, bytes) => Some((v, bytes)),
            Phase::Idle | Phase::Failed(_) => self.newest.filter(|new| self.system.is_some_and(|runs| *new > runs)).map(|v| (v, 0)),
            _ => None,
        }
    }

    fn pieces(&self) -> Vec<P> {
        let phase = self.phase();
        if let Some(share) = self.share() {
            let name = match &self.offer {
                Some(o) => format!("{} {}", o.does, o.title),
                None => format!("Installing {}", self.target.map_or("the new version".into(), |v| format!("Violet {v}"))),
            };
            let then = if self.then_restart { "The phone restarts when it is done." } else { "You can use the phone meanwhile." };
            return vec![Piece::Scene { picture: Picture::Made(self.made(share).clone()), name, line: format!("{}%\n{then}", (share * 100.0).round()) }];
        }
        // (it was put together here: now it is the phone, and what one can do stands under it)
        if let (Phase::Ready(v), Some(made)) = (&phase, self.made.get()) {
            let line = if self.then_restart { "The phone restarts now" } else { "It is in place, and begins with a restart" };
            let scene = Piece::Scene { picture: Picture::Made(made.clone()), name: violet_n(Some(*v)), line: line.into() };
            return [scene].into_iter().chain((!self.then_restart).then(|| key("Restart", Fill::Full, Act::Restart))).collect();
        }
        let mut out = Vec::new();
        let ready = matches!(phase, Phase::Ready(_));
        if let Phase::Ready(v) = phase {
            out.extend([about(Some(v), "It is in place, and begins with a restart"), key("Restart", Fill::Full, Act::Restart)]);
        } else if let Some(runs_well) = self.trying {
            out.push(about(self.system, if runs_well { "It runs, until the next restart" } else { "It starts" }));
            if runs_well {
                out.push(key("Keep this version", Fill::Full, Act::Mac(MacKey::Keep)));
                out.push(key("Go back now", Fill::Grey, Act::Mac(MacKey::Restart)));
            }
            out.push(Piece::Note("If you do not keep it, the next restart goes back to the version from before. Files you change stay.".into()));
        } else if let Some((v, bytes)) = self.new_one() {
            let much = if bytes > 0 { format!("{}, and it", size(bytes)) } else { "It".into() };
            out.extend([about(Some(v), format!("{much} restarts once")), key("Install and restart", Fill::Full, Act::AskInstall)]);
        } else {
            let checking = phase == Phase::Checking;
            let line = match (&phase, URL.is_some()) {
                (Phase::UpToDate(_), _) => "There is no newer one",
                _ if checking => "Looking for a newer one",
                (_, false) => "New versions come from your Mac",
                _ => "It runs on this phone",
            };
            out.push(about(self.system, line));
            if checking {
                out.push(Piece::Key { word: String::new(), front: Front::Going, fill: Fill::Off, act: None });
            } else if URL.is_some() {
                out.push(key("Look for a newer one", Fill::Grey, Act::Check));
            }
        }
        if let Some((first, second)) = self.tapped().map(tapped_lines) {
            out.push(Piece::Fault(format!("{first}. {second}.")));
        } else if let Phase::Failed(why) = &phase {
            // (the form before Studio names its key)
            out.push(Piece::Fault(why.replace("Tap Download and install to try again.", "Try again.")));
        }
        if self.trying.is_some() {
            return out;
        }
        if let Some(build) = &self.custom_build {
            out.extend([Piece::label("From your Mac"), Piece::Row(Row::new(build.title.clone()).value(build.mac_name.clone()))]);
        } else if !self.keys().is_empty() {
            out.push(Piece::label("Another one"));
        }
        let before = self.custom_build.as_ref().is_some_and(|b| b.before);
        for key in self.keys() {
            out.push(match key {
                // (a whole system is left once: not while another waits for the restart)
                _ if self.leaving.load(Ordering::Relaxed) || self.whole() && ready => continue,
                MacKey::GoBack => Piece::Row(Row::new(if before { "Go back to your build from before" } else { "Go back to the version from before" }).act(Act::Mac(*key))),
                MacKey::Official => Piece::Row(Row::new("Return to the official Violet").act(Act::Mac(*key))),
                MacKey::Keep | MacKey::Restart => continue,
            });
        }
        if self.whole() && URL.is_none() {
            out.push(Piece::Note("The official Violet comes over the cable from your Mac.".into()));
        }
        out
    }

    fn sheet(&self) -> Sheet<Act> {
        Sheet::lay(&self.pages.f, "Software update", self.pieces(), sheet::FOOT)
    }

    pub(super) fn draw_studio(&self, c: &mut Canvas) {
        self.pages.draw(c, &self.sheet());
        self.pages.draw_over(c);
    }
    pub fn lively(&self) -> Vec<violet::Rect> {
        self.pages.lively(&self.sheet())
    }

    /// One turn of the loop while the page is looked at: true when it is to be drawn again.
    pub(super) fn tick_studio(&mut self) -> bool {
        if self.heard_at.elapsed() >= HEARS_EVERY {
            self.heard_at = std::time::Instant::now();
            self.offer = Offer::read(&violet::sys("get agent.offer"));
            self.newest = violet::sys("get top.update").trim().parse().ok().or(self.newest);
        }
        if let Phase::Found(v, _) | Phase::Ready(v) = self.phase() {
            self.target = Some(v);
        }
        let (dt, ready) = (self.grew.elapsed().as_secs_f32(), matches!(self.phase(), Phase::Ready(_)));
        if let Some(share) = self.share() {
            self.made(share).borrow_mut().step(share, Stands::Goes, dt);
        } else {
            match self.made.get().filter(|_| ready) {
                Some(made) => is_done(&mut made.borrow_mut(), dt),
                None => self.made = Default::default(),
            }
            self.installs = false;
        }
        self.grew = std::time::Instant::now();
        // (once one has seen that it is done)
        if self.then_restart && ready && self.made.get().is_none_or(|m| m.borrow().moves() == Moves::Still) {
            self.then_restart = false;
            self.restart();
        }
        let sheet = self.sheet();
        let drawn = self.pages.tick(&sheet);
        let now = (self.phase(), self.offer.clone(), self.newest, self.tapped());
        let changed = self.shown.as_ref() != Some(&now);
        self.shown = Some(now);
        drawn || changed
    }

    pub(super) fn touch_studio(&mut self, kind: u16, x: i32, y: i32, t_us: u64) {
        if let Some(did) = self.pages.touch(&self.sheet(), kind, x, y, t_us) {
            self.follow(did);
        }
    }

    fn follow(&mut self, did: Did<Act>) {
        match did {
            Did::Back => {
                self.then_restart = false;
                self.exit = true;
            }
            Did::Act(Act::Check) => self.check(),
            Did::Act(Act::Restart) => self.restart(),
            Did::Act(Act::AskInstall) => self.ask_install(),
            Did::Act(act @ Act::Mac(MacKey::Official)) => {
                let line = if self.whole() { "The phone restarts once. Your apps and files stay." } else { "What your Mac changed goes." };
                self.pages.ask("Return to the official Violet?", line, "Return");
                self.asked = Some(act);
            }
            Did::Act(Act::Mac(key)) => self.mac(key),
            Did::Yes => match self.asked.take() {
                Some(Act::AskInstall) => self.install(),
                // (over a whole system the official one is installed; apps over the phone's own are just taken off)
                Some(Act::Mac(MacKey::Official)) if self.whole() => self.install(),
                Some(Act::Mac(key)) => self.mac(key),
                _ => {}
            },
            Did::Slid(..) | Did::Rests(..) | Did::Hours(..) | Did::Chose(_) => {}
        }
    }

    /// The question before it is installed (the first page's "Install" leads here).
    pub fn ask_install(&mut self) {
        if let Some((v, _)) = self.new_one() {
            self.pages.ask(format!("Install Violet {v}?"), "The phone restarts once. Your apps and files stay.", "Install");
            self.asked = Some(Act::AskInstall);
        }
    }
    fn install(&mut self) {
        self.target = self.new_one().map(|n| n.0).or(self.target);
        self.start();
        self.installs = self.busy();
        self.then_restart = self.installs;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faceplate::rooms::tests::{shot, studio};
    use violet::faceplate::look;

    fn drawn(app: &App) -> Canvas {
        let mut c = Canvas::new(violet::W, violet::H);
        app.draw(&mut c, &Fonts::faceplate());
        c
    }
    fn app(phase: Phase) -> App {
        let mut a = App::new();
        *a.phase.lock().unwrap() = phase;
        (a.system, a.target) = (Some(20), Some(21));
        a
    }
    /// The words of its boxes and keys, top to bottom.
    fn words(app: &App) -> Vec<String> {
        app.pieces()
            .into_iter()
            .filter_map(|p| match p {
                Piece::Row(r) if r.value.is_empty() => Some(r.name),
                Piece::Row(r) => Some(format!("{}: {}", r.name, r.value)),
                Piece::Key { word, .. } => Some(format!("[{word}]")),
                Piece::Figure { value, line, .. } | Piece::Scene { name: value, line, .. } => Some(format!("{value}: {line}")),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn the_page_says_where_the_phone_stands() {
        let _held = look::hold_worn();
        let server = URL.is_some();
        for dark in [false, true] {
            studio(dark);
            let name = |n: &str| format!("up-{n}{}", if dark { "-dark" } else { "" });
            let check = if server { vec!["[Look for a newer one]".to_string()] } else { vec![] };
            let with = |first: &str| [vec![first.to_string()], check.clone()].concat();
            let idle = app(Phase::Idle);
            let says = if server { "Violet 20: It runs on this phone" } else { "Violet 20: New versions come from your Mac" };
            assert_eq!(words(&idle), with(says));
            shot(&drawn(&idle), &name("idle"));
            assert_eq!(words(&app(Phase::UpToDate(20))), with("Violet 20: There is no newer one"));
            let found = app(Phase::Found(21, 48_100_000));
            assert_eq!(words(&found), ["Violet 21: 48 MB, and it restarts once", "[Install and restart]"]);
            shot(&drawn(&found), &name("found"));
            // Home was told of a newer one: it stands there without a look
            assert_eq!(words(&App { newest: Some(21), ..app(Phase::Idle) }), ["Violet 21: It restarts once", "[Install and restart]"]);
            assert_eq!(words(&App { newest: Some(20), ..app(Phase::Idle) }), with(says));
            let busy = app(Phase::Downloading { done: 1, total: 2 });
            assert_eq!(words(&busy), ["Installing Violet 21: 40%\nYou can use the phone meanwhile."]);
            shot(&drawn(&busy), &name("installing"));
            assert_eq!(words(&app(Phase::Ready(21))), ["Violet 21: It is in place, and begins with a restart", "[Restart]"]);
            shot(&drawn(&app(Phase::Ready(21))), &name("ready"));
            let failed = app(Phase::Failed(INTERRUPTED_MSG.into()));
            assert_eq!(words(&failed), with(says));
            shot(&drawn(&failed), &name("failed"));
            // the Mac's: one that is being installed, and one that runs
            let mut mac = app(Phase::Idle);
            mac.offer = Offer::read("os|building|62|Yellow~Music~Card");
            assert!(words(&mac)[0].starts_with("Building Yellow Music Card: 62%"));
            shot(&drawn(&mac), &name("building"));
            let mut mine = app(Phase::Idle);
            mine.custom_build = CustomBuild::parse_setting("Studio~Mac|My~system|b");
            mine.can_back = true;
            assert!(words(&mine).ends_with(&["My system: Studio Mac".to_string(), "Go back to the version from before".into()]) || server);
            shot(&drawn(&mine), &name("mine"));
            for (runs_well, name_of) in [(false, "starting"), (true, "trial")] {
                let trial = App { trying: Some(runs_well), ..app(Phase::Idle) };
                assert_eq!(words(&trial).len(), if runs_well { 3 } else { 1 }, "kept or left once it is known to run well");
                shot(&drawn(&trial), &name(name_of));
            }
        }
        look::wear(look::Settings::default());
    }

    /// While a system is installed Violet's dots put the phone together. All that moves is where the page says so; it has every picture of the panel only while something flies, and it is
    /// gone with the work.
    #[test]
    fn the_phone_is_put_together_while_it_is_installed() {
        let _held = look::hold_worn();
        studio(false);
        let mut busy = app(Phase::Downloading { done: 5, total: 100 });
        busy.tick_studio();
        assert!(busy.flies(), "her ring comes, in front of somebody");
        let mut was = drawn(&busy);
        let far = |a: &App| a.made.get().map(|m| m.borrow().far());
        let (mut flew, mut lived) = (0, 0);
        for n in 0..1500 {
            let share = if n < 120 { 0.04 } else { 0.72 };
            busy.made(share).borrow_mut().step(share, Stands::Goes, 1.0 / 60.0);
            if busy.flies() { flew += 1 } else { lived += 1 }
            if n % 20 == 0 {
                let (parts, is) = (busy.lively(), drawn(&busy));
                assert_eq!(parts.len(), 1);
                for (i, _) in was.px.iter().zip(is.px.iter()).enumerate().filter(|(_, (a, b))| a != b) {
                    assert!(parts[0].contains((i % violet::W) as i32, (i / violet::W) as i32), "{n}: what moved there is not drawn again");
                }
                was = is;
            }
        }
        assert!(flew > 300 && lived > 200 && !busy.flies(), "{flew} pictures of something that flies, and {lived} of what only lives");
        assert!(far(&busy).is_some_and(|f| (f - 0.72).abs() < 0.01));
        shot(&was, "up-made");
        // it is in its place: it closes, and is the phone; what one can do stands under it, and nothing moves any more
        *busy.phase.lock().unwrap() = Phase::Ready(21);
        busy.tick_studio();
        let made = || busy.made.get().unwrap().borrow_mut();
        let mut n = 0;
        while made().moves() != Moves::Still {
            is_done(&mut made(), 1.0 / 60.0);
            n += 1;
            assert!(n < 300, "it comes to rest");
            if n % 20 == 0 {
                shot(&drawn(&busy), &format!("up-done-{:02}", n / 20));
            }
        }
        assert!(n > 100 && made().is_it().is_some() && busy.lively().is_empty() && !busy.flies());
        assert_eq!(words(&busy), ["Violet 21: It is in place, and begins with a restart", "[Restart]"]);
        // and with the page left or another thing to say it is gone
        *busy.phase.lock().unwrap() = Phase::UpToDate(21);
        busy.tick_studio();
        assert!(far(&busy).is_none());
        look::wear(look::Settings::default());
    }

    /// What the Mac's agent says is read as far as it is about a whole system on its way.
    #[test]
    fn a_system_from_the_mac_is_told_from_everything_else() {
        for (raw, is) in [("os|installing|45|Night", true), ("os|building|0|Night", true), ("os|verifying|101|Night", true), ("app|installing|45|Night", false), ("os|ready|0|Night", false), ("os|installing|45|-", false), ("-", false), ("", false)] {
            assert_eq!(Offer::read(raw).is_some(), is, "{raw}");
        }
        assert_eq!(Offer::read("os|verifying|101|Night"), None.or(Offer::read("os|installing|100|Night")));
    }

    /// Restarting is what was asked for, installing asks first, and nothing happens on Cancel.
    #[test]
    fn installing_asks_first() {
        let _held = look::hold_worn();
        studio(false);
        let mut a = app(Phase::Found(21, 48_100_000));
        let _ = drawn(&a);
        let sheet = a.sheet();
        let q = sheet.put.iter().find(|q| matches!(q.piece, Piece::Key { .. })).unwrap();
        let at = (360, ((q.y + q.h / 2.0) * violet::faceplate::SCALE) as i32);
        a.touch(TOUCH_DOWN, at.0, at.1, 0);
        a.touch(TOUCH_UP, at.0, at.1, 0);
        std::thread::sleep(violet::faceplate::scroll::FLASH + std::time::Duration::from_millis(5));
        a.tick_studio();
        assert!(a.pages.asks() && a.asked == Some(Act::AskInstall) && !a.installs);
        look::wear(look::Settings::default());
    }

    #[test]
    fn a_look_at_the_feed_finds_what_is_newer() {
        let feed = |version| Feed { board: "play".into(), version, bundle_url: "https://x/y.vota".into(), bundle_size: 48_000_512, manifest: [0; 512] };
        assert_eq!(judge(&feed(21), Some(20), false), Phase::Found(21, 48_000_512));
        assert_eq!(judge(&feed(20), Some(20), false), Phase::UpToDate(20));
        assert_eq!(judge(&feed(20), Some(20), true), Phase::Found(20, 48_000_512), "the official one over the Mac's");
        assert_eq!(judge(&feed(19), Some(20), true), Phase::UpToDate(20), "never an older one");
        assert_eq!(judge(&feed(21), None, false), Phase::Found(21, 48_000_512));
    }
}
