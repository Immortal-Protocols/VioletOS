//! The menu in Studio under a finger: its pages one over the other (places.rs says what stands on each, leaf.rs how one answers), the
//! search and "Add a setting" at the foot of the first one, the questions it asks and what comes of a touch. The city of the clock is looked for the same way, with a
//! field over the keyboard and what was found over that.
//!
//! When the page is made light or dark, all of the glass goes from the one into the other at once: the runtime does that, for every application (runtime/open/turn.rs).
use super::{look, places::{self, Seen}, Act, Action, Dialog, Notice, Page, Status, Tone};
use crate::{
    leaf::{still, Did, Leaf},
    pages::{self, When},
    sheet::{self, Piece, Sheet},
    studio::{self as s, Fill, Front},
};
use fp::{
    spring::{spring, Motion},
    studio as st,
    tokens::Spring,
    touch::Touch,
    Typography,
};
use std::time::{Duration, Instant};
use violet::{
    device::*,
    faceplate as fp,
    keyboard::{self, tongue, Key, Keyboard},
    mix, select, Canvas, Fonts, Rect,
};

/// The black key at the foot begins here, and goes so far to the right while one searches.
const ADD_X: f32 = 72.0;
const AWAY: f32 = 292.0;
/// The search at the foot: a round key, open as wide as this.
const OPEN_W: f32 = 336.0;
/// What was found stands so far over the field, and never higher than this.
const OVER: f32 = s::APART;
/// And the field so far over the keyboard's tray: as far as over the glass's foot, so both go one way.
const RIDES: f32 = 800.0 - s::FOOT_Y - s::FOOT_H;
const HIGHEST: f32 = 44.0;
/// The last thing of the first page ends so far over the foot.
const LAST: f32 = 24.0;
const OPENS: Spring = spring(0.34, 1.0);
const SHOWS: Spring = spring(0.30, 1.0);
/// Of the page and of what was found so much is seen in the picture in which the one takes the place of the other. (It was nothing until version 28: a picture with nothing on it but the field.)
const LEAST: f32 = 0.22;

struct Open {
    page: Page,
    /// What it is about, and what is typed on it.
    seen: Seen,
    leaf: Leaf,
}

/// What floats at the foot of the first page.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Foot {
    /// The round key; open, the field itself.
    Field,
    /// Its cross.
    Close,
    /// "Add a setting".
    Add,
}

struct Find {
    on: bool,
    /// A city is looked for, not a setting: on its page there is no key for it at the foot, so the field comes with the keyboard.
    city: bool,
    text: String,
    /// How far the field is open, and how much of what was found is there.
    open: Motion,
    shows: Motion,
    keys: Keyboard,
    /// The finger that is down came down on the keyboard.
    typed: bool,
    leaf: Leaf,
    /// Its list is to stand at its end again (what fits best stands there).
    anew: bool,
    /// The caret, and what is taken of the words.
    field: violet::select::Field,
}
impl Find {
    fn new() -> Self {
        Find { on: false, city: false, text: String::new(), open: Motion::at(0.0), shows: Motion::at(0.0), keys: Keyboard::with_action("search").leading(), typed: false, leaf: Leaf::new(false), anew: true, field: Default::default() }
    }
}

pub struct Rooms {
    /// When the touch that is handled was sampled (`Event::t_us`).
    pub stamp: u64,
    f: Typography,
    born: Instant,
    /// The moment a picture is made for, in a test: two of the same moment are the same.
    #[cfg(test)]
    stands: Option<f64>,
    stack: Vec<Open>,
    /// A page was opened (true) or left (false): the next frame slides.
    slide: Option<bool>,
    find: Find,
    /// What is held at the foot, and where the finger came down.
    foot: Option<(Foot, f32, f32)>,
    press: Touch<Foot>,
    presses: bool,
    dialog: Option<(Dialog, Action)>,
    /// Answered, it falls away; what it was answered with is done once it has gone.
    closing: Option<(Dialog, Option<Action>)>,
    answered: Option<Action>,
    /// Said here where there is no top edge to say it.
    notice: Option<Notice>,
}

impl Rooms {
    pub fn new() -> Self {
        let root = Open { page: Page::Root, seen: Seen::default(), leaf: Leaf::new(false) };
        Rooms {
            stamp: 0,
            f: Typography::load(),
            born: Instant::now(),
            #[cfg(test)]
            stands: None,
            stack: vec![root],
            slide: None,
            find: Find::new(),
            foot: None,
            press: Touch::default(),
            presses: false,
            dialog: None,
            closing: None,
            answered: None,
            notice: None,
        }
    }

    fn top(&self) -> &Open {
        self.stack.last().expect("the first page is always there")
    }
    pub fn page(&self) -> Page {
        self.top().page
    }
    fn root(&self) -> bool {
        self.stack.len() == 1
    }
    /// A page over the first one, and no question over it: it can be drawn away.
    pub fn deep(&self) -> bool {
        !self.root() && self.dialog.is_none() && self.closing.is_none()
    }
    pub fn typing(&self) -> bool {
        self.find.on
    }
    /// Its state changes by the second.
    pub fn on_link(&self) -> bool {
        matches!(self.page(), Page::Cellular | Page::Dev)
    }
    /// What runs is asked for, by the second (`/dev/violet/sys memory`).
    pub fn on_memory(&self) -> bool {
        self.page() == Page::Memory
    }
    /// It says who may use what.
    pub fn on_privacy(&self) -> bool {
        self.root() || matches!(self.page(), Page::Apps | Page::App | Page::May | Page::Sizes | Page::Agent)
    }

    // ------------------------------------------------------------ what stands there

    fn sheet(&self, st: &Status) -> Sheet<Act> {
        let open = self.top();
        let foot = if open.page == Page::Root { 800.0 - s::FOOT_Y + LAST } else { sheet::FOOT };
        let sheet = Sheet::lay(&self.f, places::heading(open.page, st, &open.seen), places::page(open.page, st, &open.seen), foot);
        if self.finds() { sheet.over(self.field_y(), self.find.keys_top()) } else { sheet }
    }
    /// The field is on the glass, or on its way.
    fn finds(&self) -> bool {
        self.root() || self.find.city && self.find.keys_seen()
    }
    /// The top of the field: at the foot, or over the keyboard (which brings the city's along).
    fn field_y(&self) -> f32 {
        // (it stands on the keys, and they go as far as it does: `search`)
        self.find.keys_top() - RIDES - s::FOOT_H
    }
    /// What was found, its end over the field; None: nothing is asked.
    fn results(&self, st: &Status) -> Option<Sheet<Act>> {
        let asked = self.find.text.trim();
        if asked.is_empty() {
            return None;
        }
        let mut found = if self.find.city { places::cities(asked, st) } else { places::found(asked, st) };
        if found.is_empty() {
            let name = format!("Nothing found for \u{201c}{asked}\u{201d}");
            found = vec![Piece::Nothing { ring: false, name, line: if self.find.city { "Try a larger city near you.".into() } else { "Violet can add it.".into() } }];
            if !self.find.city {
                found.push(Piece::Key { word: "Add it with Violet".into(), front: Front::Ring, fill: Fill::Full, act: Some(Act::Ask) });
            }
        }
        let mut sheet = Sheet::lay(&self.f, "", found, 0.0);
        let end = self.field_y() - OVER;
        let first = sheet.put.first().map_or(0.0, |q| q.y);
        // (more than there is room for scrolls, and begins at its end)
        sheet.lower((end - sheet.height).max(HIGHEST - first));
        sheet.height += 800.0 - end;
        Some(sheet.over(self.field_y(), self.find.keys_top()))
    }

    // ------------------------------------------------------------ opening and leaving

    fn push(&mut self, page: Page) {
        self.push_about(page, String::new());
    }
    fn push_about(&mut self, page: Page, about: String) {
        println!("settings: {page:?} {about}");
        self.find = Find::new();
        if let Some(under) = self.stack.last_mut() {
            under.leaf.leads();
        }
        self.stack.push(Open { page, seen: Seen { about, ..Seen::default() }, leaf: Leaf::new(true) });
        self.born = Instant::now();
        self.slide = Some(true);
    }
    /// Another application asked for this page: it stands there at once, the first one under it.
    pub fn show(&mut self, page: Page, st: &Status, light: &str) {
        self.stack.truncate(1);
        // (without a list of the models there is nothing to choose from: what there is to know of them stands with Violet)
        self.push(if page == Page::Model && st.models.is_empty() { Page::Agent } else { page });
        self.lights(st, light);
        self.slide = None;
    }
    /// What was looked for stands in the middle of the page in view and is lit.
    fn lights(&mut self, st: &Status, name: &str) {
        if name.is_empty() {
            return;
        }
        let sheet = self.sheet(st);
        if let Some(open) = self.stack.last_mut() {
            open.leaf.light(&sheet, name);
        }
    }
    pub fn back(&mut self) -> bool {
        if self.root() {
            return false;
        }
        self.stack.pop();
        self.find = Find::new();
        self.slide = Some(false);
        true
    }
    pub fn take_slide(&mut self) -> Option<bool> {
        self.slide.take()
    }
    /// The page that another application asked for slides in, as one that is touched does.
    #[cfg(test)]
    pub fn slides(&mut self) {
        self.slide = Some(true);
    }
    /// The page of that name over the one in view, as a touch on its row opens it.
    #[cfg(test)]
    pub fn lies_over(&mut self, name: &str) {
        self.push(if name == "mac" { Page::Mac } else { places::by_name(name).expect("a page").0 });
    }
    /// Settings is seen anew: nothing is held, asked or searched for.
    pub fn reset(&mut self) {
        self.find = Find::new();
        self.cancel();
        self.dialog = None;
        if let Some((_, then)) = self.closing.take() {
            self.answered = then.or(self.answered.take());
        }
    }
    /// Something else took the finger.
    /// The finger that is down may still swipe the page back (leaf.rs `free`).
    pub fn free(&self) -> bool {
        self.deep() && !self.find.on && self.foot.is_none() && self.stack.last().is_some_and(|open| open.leaf.free())
    }
    pub fn cancel(&mut self) {
        self.find.field.cancel();
        self.cancel_all_but_the_field();
    }
    fn cancel_all_but_the_field(&mut self) {
        self.foot = None;
        self.press.rest();
        self.find.typed = false;
        self.find.keys.cancel_emoji_touch();
        self.find.leaf.cancel();
        if let Some(open) = self.stack.last_mut() {
            open.leaf.cancel();
        }
    }

    /// Say something, where the phone says things.
    pub fn tell(&mut self, name: impl Into<String>, line: impl Into<String>) {
        self.notice = said(&name.into(), &line.into(), self.notice.take());
    }
    pub fn answered(&mut self) -> Option<Action> {
        self.answered.take()
    }

    // ------------------------------------------------------------ the search

    fn search(&mut self, on: bool) {
        self.find.on = on;
        if on {
            self.find.text.clear();
            // (one that still goes turns round where it is)
            if !self.find.keys.moving() {
                let keys = Keyboard::with_action(if self.find.city { "done" } else { "search" }).leading();
                // (the field rests at the page's foot, and goes up with them; a city's comes up from under the glass with them)
                self.find.keys = if self.find.city { keys.carrying(RIDES + s::FOOT_H) } else { keys.travels(keyboard::FOOT_WAY) };
            }
            self.find.field.clear();
            self.find.keys.show();
        } else {
            self.find.keys.hide();
        }
        if self.find.city {
            self.find.open.set(1.0);
        } else {
            go(&mut self.find.open, on);
        }
        if !on {
            go(&mut self.find.shows, false);
        }
    }
    /// A key of the keyboard, the phone's or a real one.
    pub fn key(&mut self, key: Key) {
        if !self.find.on || self.find.keys.emoji_search_input(key) {
            return;
        }
        if key == Key::Go {
            return if self.find.city { self.search(false) } else { self.find.keys.hide() };
        }
        self.find.field.press(&mut self.find.keys, key, &mut self.find.text, 64);
        self.asks();
    }
    /// What is looked for is another one.
    fn asks(&mut self) {
        self.find.anew = true;
        let there = !self.find.text.trim().is_empty();
        go(&mut self.find.shows, there);
    }

    /// What of the foot is under (x, y).
    fn foot_at(&self, x: f32, y: f32) -> Option<Foot> {
        let top = self.field_y();
        if !(top - 4.0..top + s::FOOT_H + 12.0).contains(&y) {
            return None;
        }
        if self.find.on {
            return (s::FLOAT..s::FLOAT + OPEN_W).contains(&x).then_some(if x >= s::FLOAT + OPEN_W - s::FOOT_H { Foot::Close } else { Foot::Field });
        }
        Some(if x < ADD_X - 2.0 { Foot::Field } else { Foot::Add })
    }

    // ------------------------------------------------------------ a finger

    pub fn touch(&mut self, st: &Status, kind: u16, px: i32, py: i32) -> Option<Action> {
        let (x, y) = (px as f32 / fp::SCALE, py as f32 / fp::SCALE);
        let now = Instant::now();
        let t_us = fp::scroll::stamp(self.stamp, now);
        if self.find.on && (self.find.typed || kind == TOUCH_DOWN && y >= self.find.keys_top()) {
            self.find.typed = kind != TOUCH_UP;
            let text = self.find.field.before(&self.find.text).to_string();
            for key in self.find.keys.touch(kind, px, py, &text) {
                self.key(key);
            }
            return None;
        }
        // a finger on the words of the field, or on what is taken of them
        if self.find.on && self.dialog.is_none() {
            if let Some(did) = self.find.field.touch(&mut self.find.text, kind, x, y) {
                self.cancel_all_but_the_field();
                match did {
                    violet::select::Did::Caret(_) => self.find.keys.show(),
                    violet::select::Did::Put { .. } => self.asks(),
                    _ => {}
                }
                return None;
            }
        }
        if self.closing.is_some() {
            return None;
        }
        if let Some((dialog, _)) = self.dialog.as_mut() {
            dialog.stamp = self.stamp;
            let yes = dialog.touch(&self.f, kind, x, y)?;
            let (dialog, then) = self.dialog.take()?;
            dialog.close();
            self.closing = Some((dialog, yes.then_some(then)));
            return None;
        }
        if self.root() || self.find.on {
            if kind == TOUCH_DOWN {
                self.foot = self.foot_at(x, y).map(|f| (f, x, y));
                if let Some((held, ..)) = self.foot {
                    self.press.down(held);
                    fp::feel::haptic("press");
                }
            }
            if let Some((held, fx, fy)) = self.foot {
                if (x - fx).hypot(y - fy) > fp::tokens::press::CANCEL_DISTANCE && self.foot_at(x, y) != Some(held) {
                    self.foot = None;
                    self.press.up();
                } else if kind == TOUCH_UP {
                    self.foot = None;
                    self.press.up();
                    self.at_the_foot(held);
                }
                return None;
            }
            if self.find.on {
                let Some(found) = self.results(st) else {
                    // (beside the field, with nothing asked yet: never mind)
                    if kind == TOUCH_UP {
                        self.search(false);
                    }
                    return None;
                };
                let did = self.find.leaf.touch(&found, kind, x, y, t_us);
                return self.follow(did?, st);
            }
        }
        let sheet = self.sheet(st);
        let did = self.stack.last_mut()?.leaf.touch(&sheet, kind, x, y, t_us);
        self.follow(did?, st)
    }

    fn at_the_foot(&mut self, held: Foot) {
        match held {
            Foot::Field if !self.find.on => self.search(true),
            Foot::Field => self.find.keys.show(),
            Foot::Close => self.search(false),
            Foot::Add => {
                fp::leads::touched([ADD_X, self.field_y(), 360.0 - s::FLOAT - ADD_X, s::FOOT_H], s::FOOT_H / 2.0);
                self.add("");
            }
        }
    }

    /// Violet adds a setting: this one, or she asks which. (27 December: with nothing looked for she opened with the last talk, and did not know what for.)
    fn add(&self, which: &str) {
        if let Err(e) = fp::ask_agent(&format!("Add a setting: {which}")) {
            println!("settings: Violet is not asked: {e}");
        }
    }

    fn follow(&mut self, did: Did<Act>, st: &Status) -> Option<Action> {
        match did {
            Did::Back => {
                self.back();
                None
            }
            Did::Act(act) => self.does(act, st),
            Did::Yes | Did::Chose(_) => None,
            Did::Hours(from, to) => {
                let hours = pages::Night::setting((from, to));
                for key in ["nightHours", "nightWhen"] {
                    let _ = violet::sys(&format!("set fp.{key} {hours}"));
                }
                Some(Action::App)
            }
            // (the light shows how warm it is while a finger looks for it, also when it is off; what is kept is said once)
            Did::Slid("nightWarm", level) => {
                let _ = violet::sys(&format!("warm {}", (level * 100.0).round()));
                None
            }
            Did::Rests("nightWarm", level) => {
                let _ = violet::sys(&format!("set fp.nightWarm {}", (level * 100.0).round()));
                Some(Action::App)
            }
            // (how long she thinks is said once, when the finger leaves it)
            Did::Slid(key, level) if places::thinks_at(key, level, st).is_some() => None,
            Did::Rests(key, level) if places::thinks_at(key, level, st).is_some() => self.does(Act::Model(places::thinks_at(key, level, st)??), st),
            Did::Slid(key, level) | Did::Rests(key, level) => match key {
                "brightness" => Some(Action::Brightness((level * 100.0).round() as u8)),
                "volume" => {
                    let _ = violet::sys(&format!("volume {}", (level * fp::slider::STEPS as f32).round() as u32));
                    Some(Action::Sound)
                }
                key => {
                    look::set(key, places::spacing_at(key, level));
                    None
                }
            },
        }
    }

    fn ask(&mut self, name: impl Into<String>, line: &str, yes: &'static str, then: Action) {
        self.dialog = Some((Dialog::new(name, line, yes, Tone::Fault), then));
    }

    fn does(&mut self, act: Act, st: &Status) -> Option<Action> {
        match act {
            Act::Open(page) => {
                self.push(page);
                Some(Action::App)
            }
            Act::Goto(page, name) => {
                self.push(page);
                self.lights(st, &name);
                Some(Action::App)
            }
            Act::System(section) => {
                self.find = Find::new();
                Some(Action::System(section))
            }
            Act::GotoIn(section, name) => {
                self.find = Find::new();
                Some(Action::GotoIn(section, name))
            }
            Act::Install => {
                self.find = Find::new();
                Some(Action::Install)
            }
            Act::About(page, about) => {
                self.push_about(page, about);
                Some(Action::App)
            }
            Act::Pin(key) => {
                let pin = &mut self.stack.last_mut()?.seen.pin;
                match key {
                    9 => drop(pin.pop()),
                    11 => return Some(Action::Pin(std::mem::take(pin))),
                    _ if pin.len() < 8 => pin.push_str(&((key + 1) % 11).to_string()),
                    _ => {}
                }
                None
            }
            Act::AskCity => {
                self.find.city = true;
                self.search(true);
                None
            }
            Act::City(i) => {
                if self.find.city {
                    self.search(false);
                }
                Some(Action::City(i))
            }
            Act::Online => Some(Action::Online),
            Act::OnHome(name, on) => Some(Action::OnHome(name, on)),
            Act::Start(name) => Some(Action::Start(name.into())),
            Act::StartApp(name) => Some(Action::Start(name)),
            Act::Switch { key, on, off } => {
                let to = if fp::look().settings.is(key, off) { on } else { off };
                look::set(key, to);
                None
            }
            Act::Night(on) => {
                let _ = violet::sys(if on { "set fp.nightLight 1" } else { "set fp.nightLight 0" });
                Some(Action::App)
            }
            Act::NightWhen(when) => {
                let word = match when {
                    When::Never => "-".into(),
                    When::Sun => "sun".into(),
                    When::Hours => pages::Night::setting(st.night.hours),
                };
                let _ = violet::sys(&format!("set fp.nightWhen {word}"));
                Some(Action::App)
            }
            Act::Set("appearance", to) => {
                look::dress(&to);
                None
            }
            Act::Set(key, to) => {
                look::set(key, &to);
                None
            }
            Act::AgentAt(at) => Some(Action::AgentAt(at)),
            Act::OpenAgent => Some(Action::OpenAgent),
            Act::Model(id) => {
                let Some(m) = st.models.iter().flat_map(|g| &g.rows).find(|m| m.id == id && !m.ask.is_empty()) else { return Some(Action::Model(id)) };
                let title = if m.title.is_empty() { format!("Switch to {}?", m.name) } else { m.title.clone() };
                self.dialog = Some((Dialog::new(title, m.ask.clone(), "Switch", Tone::Strong).no("Not now"), Action::Model(id)));
                None
            }
            Act::TryAgent => {
                if st.agent_paired {
                    let _ = violet::sys(&format!("set agent.cmd settings{}:talk", since_1970()));
                    None
                } else {
                    Some(Action::OpenAgent)
                }
            }
            Act::Ask => {
                self.add(self.find.text.trim());
                None
            }
            Act::Build => {
                let _ = fp::ask_agent("Build an application");
                None
            }
            Act::BuildPart(name) => {
                let _ = fp::ask_agent(&format!("Build {name} for this phone"));
                None
            }
            Act::AskUnpairAgent => {
                self.ask("Unpair this Mac?", "Violet stops working until you pair one again.", "Unpair", Action::UnpairAgent);
                None
            }
            Act::VpnOpen => Some(Action::VpnOpen),
            Act::VpnStop => {
                self.ask("Turn off the VPN?", "The phone goes online without it.", "Turn off", Action::VpnStop);
                None
            }
            Act::AskDelete(i) => {
                let a = st.installed.get(i)?;
                let ask = Dialog::new(format!("Delete {}?", a.title), "What you saved in it goes with it.", "Delete", Tone::Fault).no("Keep").about(&a.name);
                self.dialog = Some((ask, Action::Uninstall(vec![a.name.clone()])));
                None
            }
            Act::AskRestart => {
                self.ask("Restart?", "It takes about a minute.", "Restart", Action::Restart);
                None
            }
            Act::Board(board) => {
                board.turns();
                Some(Action::App)
            }
            Act::Tongue(id, on) => {
                tongue::switch(id, on);
                Some(Action::App)
            }
            Act::AskForgetWords => {
                self.ask("Forget learned words?", "The names and words the keyboard has picked up from you go.", "Forget", Action::ForgetWords);
                None
            }
            Act::AskPowerOff => {
                self.ask("Power off?", "The side key turns it on again.", "Power off", Action::PowerOff);
                None
            }
            Act::RestoreHome(i) => st.installed.get(i).map(|a| Action::RestoreHome(a.name.clone())),
            Act::Shield(on) => Some(Action::Shield(on)),
            Act::Release(name) => Some(Action::Release(name)),
            Act::ScreenAccess(on) => Some(Action::ScreenAccess(on)),
            Act::Usb(on) => Some(Action::Usb(on)),
            Act::Relay(on) => Some(Action::Relay(on)),
            Act::NewCode => Some(Action::NewCode),
            Act::Cellular(on) => Some(Action::Cellular(on)),
            Act::Meter(on) => Some(Action::Meter(on)),
            Act::AllDay(on) => Some(Action::AllDay(on)),
            Act::Passcode(what) => Some(Action::Passcode(what)),
            Act::Lock => Some(Action::Lock),
            Act::Grant(name, cap, allow) => Some(Action::Consent(name, cap, allow)),
            Act::Retest => Some(Action::NetTest),
            Act::Choose("shieldMode", i) => Some(Action::ShieldMode(i)),
            Act::Choose("apnPreset", i) => Some(Action::CellularApnPreset(i)),
            Act::Choose("ipFamily", i) => Some(Action::CellularIpFamily(i)),
            // (the form before Studio's alone)
            Act::None | Act::Choose(..) | Act::UsePreset(_) | Act::SavePreset | Act::DropPreset(_) | Act::AskDeleteAll | Act::OpenApp(_) | Act::May(..) | Act::Roaming => None,
        }
    }

    // ------------------------------------------------------------ time

    /// One turn of the loop. True: it is to be drawn again.
    pub fn tick(&mut self, st: &Status) -> bool {
        let now = violet::frame::time();
        let mut drawn = self.notice.as_mut().is_some_and(|n| n.step(now));
        self.presses = !self.press.stepped(now).is_empty();
        drawn |= self.presses;
        if self.notice.as_ref().is_some_and(Notice::gone) {
            self.notice = None;
            drawn = true;
        }
        if self.closing.as_ref().is_some_and(|(d, _)| d.gone()) {
            self.answered = self.closing.take().and_then(|c| c.1);
            drawn = true;
        }
        if self.find.keys.moving() {
            self.find.keys.advance(now);
            drawn = true;
        }
        if self.find.on {
            let (keys, again) = self.find.keys.tick();
            drawn |= again || !keys.is_empty();
            for key in keys {
                self.key(key);
            }
            drawn |= self.find.field.step(&self.find.text, &self.find.keys);
            if self.find.field.took() {
                self.cancel_all_but_the_field();
            }
        }
        for (m, way) in [(&mut self.find.open, &OPENS), (&mut self.find.shows, &SHOWS)] {
            if m.moving() {
                m.advance(now, way, 0.002);
                drawn = true;
            }
        }
        if let Some(found) = self.results(st) {
            if std::mem::take(&mut self.find.anew) || self.find.keys.moving() {
                self.find.leaf.put(found.max());
            }
            drawn |= self.find.leaf.tick(&found);
        }
        let sheet = self.sheet(st);
        if let Some(act) = self.stack.last_mut().and_then(|o| o.leaf.held(&sheet)) {
            self.answered = self.does(act, st);
            return true;
        }
        drawn | self.stack.last_mut().is_some_and(|o| o.leaf.tick(&sheet))
    }
    pub fn moving(&self) -> bool {
        self.top().leaf.moving()
            || self.presses
            || self.find.open.moving()
            || self.find.shows.moving()
            || self.find.keys.moving()
            || self.find.on && (self.find.leaf.moving() || self.find.field.moving())
            || self.dialog.as_ref().is_some_and(|(d, _)| d.moving())
            || self.closing.is_some()
            || self.notice.as_ref().is_some_and(Notice::moving)
    }
    pub fn wait(&self) -> Option<Duration> {
        let now = Instant::now();
        let keys = self.find.keys.next_tick().filter(|_| self.find.on).map(|at| at.saturating_duration_since(now));
        let notice = self.notice.as_ref().and_then(|n| n.due(now));
        let field = self.find.field.due().filter(|_| self.find.on);
        [keys, notice, field, self.top().leaf.holds()].into_iter().flatten().min()
    }
    /// The seconds its signs are at.
    fn at(&self) -> f64 {
        #[cfg(test)]
        if let Some(at) = self.stands {
            return at;
        }
        if still() { 0.0 } else { self.born.elapsed().as_secs_f64() + 0.001 }
    }
    /// Where on the glass something moves by itself while nothing else does: the signs' column in one, a ring by itself.
    pub fn lively(&self, st: &Status) -> Vec<Rect> {
        if still() || self.moving() || self.dialog.is_some() || self.notice.is_some() {
            return Vec::new();
        }
        let (results, signs) = (if self.find.on { self.results(st) } else { None }, self.at() < violet::shop::parts::RESTS);
        let mut parts = match &results {
            Some(found) => found.lively(self.find.leaf.off(), signs),
            None => self.sheet(st).lively(self.top().leaf.off(), signs && self.root()),
        };
        if self.root() && !self.find.on {
            parts.push(st::rect(ADD_X, s::FOOT_Y, 360.0 - s::FLOAT - ADD_X, s::FOOT_H));
        }
        if self.find.on {
            parts.extend(self.find.field.lives(&self.find.text));
        }
        gather(parts)
    }

    // ------------------------------------------------------------ how it looks

    pub fn draw(&self, cv: &mut Canvas, st: &Status, old: &Fonts) {
        self.draw_page(cv, st, old);
        let f = &self.f;
        if let Some(d) = self.dialog.as_ref().map(|d| &d.0).or(self.closing.as_ref().map(|c| &c.0)) {
            d.draw(cv, f);
        }
        if let Some(n) = &self.notice {
            n.draw(cv, f);
        }
    }
    fn draw_page(&self, cv: &mut Canvas, st: &Status, old: &Fonts) {
        let (f, at, top, sheet) = (&self.f, self.at(), self.top(), self.sheet(st));
        if !self.finds() {
            return top.leaf.draw(cv, f, &sheet, at);
        }
        let shows = self.find.shows.value.clamp(0.0, 1.0);
        let veil = |cv: &mut Canvas, a: f32| {
            if a > 0.0 {
                cv.round_rect_alpha(cv.bounds(), 0.0, s::t().page, a.min(1.0));
            }
        };
        // (the page goes before what was found comes, and back the same way; and the one is there in the picture after the other, each with as much of it as is still seen: `LEAST`)
        let results = self.results(st).filter(|_| shows >= 0.5);
        let (leaf, sheet) = results.as_ref().map_or((&top.leaf, &sheet), |found| (&self.find.leaf, found));
        leaf.meet(sheet, cv);
        let soft = leaf.edges(sheet).under(cv);
        s::ground(cv);
        let part = if results.is_some() { shows * 2.0 - 1.0 } else { 1.0 - shows * 2.0 };
        let there = LEAST + (1.0 - LEAST) * part;
        leaf.paint(cv, f, sheet, leaf.off() - if results.is_some() { 14.0 * (1.0 - part) } else { 0.0 }, at);
        veil(cv, 1.0 - there);
        soft.lay(cv);
        if top.leaf.back {
            top.leaf.draw_back(cv);
        }
        if self.find.on {
            self.find.field.dark(s::dark());
            self.find.field.awake(self.find.keys.up() > 0.5);
            self.find.field.around(cv, f, &self.find.text, |cv| self.draw_foot(cv, leaf.off(), at));
        } else {
            // (closed, its words go as they stood)
            self.find.field.bare(&self.find.text, || self.draw_foot(cv, leaf.off(), at));
        }
        if self.find.keys_seen() {
            if s::dark() { self.find.keys.draw_dark(cv, old) } else { self.find.keys.draw(cv, old) }
        }
    }

    /// The search and "Add a setting": over a page scrolled by `off`; nothing stands round them.
    fn draw_foot(&self, cv: &mut Canvas, off: f32, at: f64) {
        let (f, t, y) = (&self.f, s::t(), fp::snap(self.field_y()));
        let open = self.find.open.value.clamp(0.0, 1.0);
        let press = |k: Foot| self.press.of(&k);
        self.clear_between(cv, y, open);
        if open < 1.0 {
            let pressed = press(Foot::Add);
            let (paint, ink) = s::key_tones(Fill::Full, pressed.tone);
            let (x, y, w, h) = pressed.rect(fp::snap(ADD_X + AWAY * open), y, 360.0 - s::FLOAT - ADD_X, s::FOOT_H);
            cv.round_rect(st::rect(x, y, w, h), h / 2.0 * fp::SCALE, paint);
            s::key_words(cv, f, x, y, w, h, (s::key_style(), "Add a setting"), Front::Ring, at, ink);
        }
        let w = s::FOOT_H + (OPEN_W - s::FOOT_H) * open;
        // (the round key answers whole; open it is a field, and stays where it is)
        let pressed = if self.find.on { Default::default() } else { press(Foot::Field) };
        let (px, py, pw, ph) = pressed.rect(s::FLOAT, y, w, s::FOOT_H);
        cv.round_rect(st::rect(px, py, pw, ph), ph / 2.0 * fp::SCALE, mix(t.tile, t.down, pressed.tone));
        s::icon(cv, "search", s::FLOAT + 18.0, y + 18.0, 20.0, 1.7, t.ink);
        // (nothing of it is seen before there is room for it)
        let there = |from: f32, to: f32| ((open - from) / (to - from)).clamp(0.0, 1.0);
        let words = there(0.4, 0.85);
        if words > 0.0 {
            // (they come and go where they stand, and ride with the field)
            let clip = cv.clip();
            cv.set_clip(clip.intersect(st::rect(s::FLOAT + 48.0, y, (w - 48.0 - s::FOOT_H).max(0.0), s::FOOT_H)));
            let (left, top, room, text) = (s::FLOAT + 48.0, y + 18.0, OPEN_W - 48.0 - s::FOOT_H, &self.find.text);
            fp::riding(cv, y, |cv| {
                if text.is_empty() {
                    select::hint(cv, f, s::body(), if self.find.city { "Type a city" } else { "Search settings" }, left, top, room, mix(t.tile, t.soft, words));
                }
                select::words(cv, f, s::body(), text, left, top, room, mix(t.tile, t.ink, words));
            });
            cv.set_clip(clip);
        }
        self.draw_cross(cv, y, w, there(0.55, 0.9));
    }
    /// Between the round key and the black one nothing of what goes under them is seen: a letter that stands there looks like dirt. (It gets pale from their top down, so it has no edge.)
    fn clear_between(&self, cv: &mut Canvas, y: f32, open: f32) {
        let (from, to) = (fp::px(s::FLOAT + s::FOOT_H / 2.0), fp::px(ADD_X + s::FOOT_H / 2.0));
        for row in fp::px(y)..fp::px(y + s::FOOT_H) {
            let down = (row - fp::px(y)) as f32 / fp::SCALE;
            let pale = fp::spring::smoothstep(0.0, 14.0, down) * (1.0 - open);
            cv.blend_span_weight(row, from, to, s::t().page, (pale * 256.0) as u32);
        }
    }
    fn draw_cross(&self, cv: &mut Canvas, y: f32, w: f32, there: f32) {
        let t = s::t();
        if there > 0.0 {
            s::icon(cv, "x", s::FLOAT + w - 37.0, y + 19.0, 18.0, 1.7, mix(mix(t.tile, t.ink, there), t.soft, self.press.of(&Foot::Close).tone));
        }
    }

    /// The page in view as it looks with nothing held.
    pub fn draw_unpressed(&mut self, cv: &mut Canvas, st: &Status, old: &Fonts) {
        self.cancel();
        self.draw(cv, st, old);
    }
    /// The page under the one in view.
    pub fn draw_under(&mut self, cv: &mut Canvas, st: &Status, old: &Fonts) {
        if self.root() {
            return;
        }
        if let Some(top) = self.stack.pop() {
            self.draw(cv, st, old);
            self.stack.push(top);
        }
    }
}

impl Find {
    /// (a keyboard that was never shown takes itself for one that stands)
    fn keys_seen(&self) -> bool {
        (self.on || self.keys.moving()) && self.keys.in_view()
    }
    fn keys_top(&self) -> f32 {
        if self.keys_seen() { self.keys.top() } else { 800.0 }
    }
}

fn go(m: &mut Motion, on: bool) {
    let to = f32::from(u8::from(on));
    if still() {
        m.set(to);
    } else {
        m.aim(to);
    }
}

/// Parts of the glass that stand over each other, as one.
fn gather(parts: Vec<Rect>) -> Vec<Rect> {
    let mut out: Vec<Rect> = Vec::new();
    for r in parts {
        match out.iter_mut().find(|o| o.x0 == r.x0 && o.x1 == r.x1) {
            Some(o) => *o = o.union(r),
            None => out.push(r),
        }
    }
    out
}

fn since_1970() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis()
}

/// Said at the phone's top edge; where there is none, over the page (what is handed back, in place of `was`).
pub fn said(name: &str, line: &str, was: Option<Notice>) -> Option<Notice> {
    if violet::top::say("settings", &violet::top::Say::note(name, line)) {
        return None;
    }
    Some(Notice::new(name, line, was))
}

#[cfg(test)]
#[path = "rooms_tests.rs"]
pub mod tests;
