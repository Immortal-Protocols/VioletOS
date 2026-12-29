//! Lock in Studio (685 and 686 of the canvas, as rows since version 23): the three ways into the phone, one under the other: the passcode, the fingers, each a row that gets dark when it is
//! recognised, and the cable. Behind each finger is its own page; over the first one also lies the one on which a finger is learned, and the one it gets its name on. The sensor is
//! fingerprint.rs, the same for both forms; the passcode and the cable are the system's, and what is asked of them goes back to the menu (`wants`).
use super::*;
use crate::{
    faceplate::Action,
    leaf::Did,
    sheet::{self, End, Picture, Piece, Row, Sheet},
    studio::{self as s, Fill, Front},
};

/// What the menu knows of the cable (main.rs `see`).
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Sees {
    pub usb_here: bool,
    pub usb_on: bool,
    /// Turned off, and the phone could not keep that.
    pub usb_unsaved: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Act {
    Passcode(&'static str),
    Unlock,
    Open(u32),
    Add,
    Rename,
    AskRemove,
    /// It is this finger; or it gets a name of its own.
    Called(&'static str),
    OwnName,
    Clear,
    Usb(bool),
}

type P = Piece<Act>;
/// The fingers one opens a phone with.
const FINGERS: [&str; 4] = ["Right thumb", "Right index", "Left thumb", "Left index"];

fn key(word: &str, fill: Fill, act: Act) -> P {
    Piece::Key { word: word.into(), front: Front::None, fill, act: Some(act) }
}

impl<B: Bio, S: Sys> FingerprintApp<B, S> {
    fn main_pieces(&self) -> Vec<P> {
        let set = self.passcode_set;
        let switch = |name: &str, on: bool, act: Act| Piece::Row(Row::new(name).end(End::Switch(on)).act(act));
        let mut out = vec![switch("Passcode", set, Act::Passcode(if set { "off" } else { "set" }))];
        if set {
            out.push(Piece::Row(Row::new("Change passcode").act(Act::Passcode("set"))));
        }
        out.push(Piece::label("Fingers"));
        if self.status.ready {
            out.extend(self.fingers());
        } else {
            out.push(Piece::Note("The sensor does not answer.".into()));
        }
        let see = self.sees;
        if see.usb_here {
            out.extend([Piece::label("Cable"), switch("A computer may use this phone", see.usb_on, Act::Usb(!see.usb_on))]);
            if see.usb_on {
                out.push(Piece::Note("While it is unlocked and on the cable.".into()));
            } else if see.usb_unsaved {
                out.push(Piece::Fault("This could not be saved. It may be on again after a restart.".into()));
            }
        }
        out
    }
    /// What they are for; those it knows, and one more.
    fn fingers(&self) -> Vec<P> {
        let (ids, can) = (&self.status.ids, self.can_unlock());
        let known = |id: &u32| Row::new(self.finger_name(*id)).key(format!("finger {id}")).lit(self.matched.is_some_and(|m| m.0 == *id)).leads(Act::Open(*id));
        let opens = Row::new("Open the phone with a finger").end(End::Switch(can && self.unlock_enabled)).off(!can).act(Act::Unlock);
        let more = (ids.len() < MAX_FINGERS).then(|| Row::new("Add a finger").leads(Act::Add));
        let mut out: Vec<P> = std::iter::once(opens).chain(ids.iter().map(known)).chain(more).map(Piece::Row).collect();
        // (the sensor listens while this page is open)
        out.push(match self.verify_note {
            Some((why, true, _)) => Piece::Fault(said(why)),
            _ if !self.passcode_set => Piece::Note("It needs a passcode as well: that is asked for after a restart.".into()),
            _ if ids.is_empty() => Piece::Note("Up to five fingers. They never leave this phone.".into()),
            _ => Piece::Note("Touch the side key to see which one it is.".into()),
        });
        out
    }
    /// What can be done with one of them.
    fn finger_pieces() -> Vec<P> {
        vec![Piece::Row(Row::new("Rename").leads(Act::Rename)), Piece::Gap, Piece::Row(Row::new("Remove this finger").act(Act::AskRemove))]
    }

    fn enroll_pieces(&self) -> Vec<P> {
        let scene = |share: f32, name: &str, line: &str| Piece::Scene { picture: Picture::Finger(share), name: name.into(), line: line.into() };
        let share = self.progress_anim.target.clamp(0.0, 1.0);
        if let Some(why) = &self.enroll_error {
            // (the sensor's own words are for the log)
            let line = if why.contains("canceled") { "It was stopped." } else { "The sensor lost it on the way." };
            return vec![scene(share, "Not added", line), key("Try again", Fill::Full, Act::Add)];
        }
        if self.enroll_done.is_some() {
            let pair = |a: &'static str, b: &'static str| Piece::Keys([(a.into(), Act::Called(a)), (b.into(), Act::Called(b))]);
            return vec![scene(1.0, "Added", "Which finger is it?"), pair(FINGERS[0], FINGERS[1]), pair(FINGERS[2], FINGERS[3]), key("Another name", Fill::Grey, Act::OwnName)];
        }
        let begun = self.status.enrol_steps > 0;
        let line = match (self.verify_note.is_some(), begun) {
            (true, _) => "Move your finger a little and cover the key.",
            (_, true) => "Lift your finger, then touch it once more.",
            _ => "Rest your finger on it, do not press.",
        };
        vec![scene(share, if begun { "Again" } else { "Touch the side key" }, line)]
    }

    fn sheet_of(&self, screen: &Screen) -> Sheet<Act> {
        let f = &self.pages.f;
        match screen {
            Screen::Main => Sheet::lay(f, "Lock", self.main_pieces(), sheet::FOOT),
            Screen::Detail(id) => Sheet::lay(f, self.finger_name(*id), Self::finger_pieces(), sheet::FOOT),
            Screen::Enroll => Sheet::lay(f, "Add a finger", self.enroll_pieces(), sheet::FOOT),
            Screen::Rename(id) => {
                let text = self.rename_text.clone();
                let pill = (!text.is_empty()).then_some(("Clear", Act::Clear));
                let field = Piece::Field { name: String::new(), text, hint: format!("Finger {id}"), caret: true, act: None, pill };
                let keys = self.keyboard.top();
                Sheet::lay(f, "Name of the finger", vec![field], 800.0 - keys + s::APART).over(keys, keys)
            }
        }
    }
    fn sheet(&self) -> Sheet<Act> {
        self.sheet_of(&self.screen)
    }
    /// The page of the finger that was opened, or the first one.
    fn beneath(&self) -> Screen {
        self.opened.map_or(Screen::Main, Screen::Detail)
    }
    /// How many pages lie over the first one: a name is given on the page of a finger, or to one that was just learned.
    fn depth(&self) -> usize {
        match self.screen {
            Screen::Main => 0,
            Screen::Rename(_) if self.opened.is_some() => 2,
            _ => 1,
        }
    }

    pub(super) fn draw_studio(&self, cv: &mut Canvas, old: &Fonts) {
        if matches!(self.screen, Screen::Rename(_)) {
            self.field.dark(s::dark());
            self.field.around(cv, &self.pages.f, &self.rename_text, |cv| self.pages.draw(cv, &self.sheet()));
            if s::dark() { self.keyboard.draw_dark(cv, old) } else { self.keyboard.draw(cv, old) }
        } else {
            self.pages.draw(cv, &self.sheet());
        }
        self.pages.draw_over(cv);
    }
    pub fn draw_under(&self, cv: &mut Canvas) {
        self.pages.draw_under(cv, &self.sheet_of(&if self.depth() > 1 { self.beneath() } else { Screen::Main }));
    }
    pub fn lively(&self) -> Vec<violet::Rect> {
        let name = if matches!(self.screen, Screen::Rename(_)) { self.field.lives(&self.rename_text) } else { Vec::new() };
        self.pages.lively(&self.sheet()).into_iter().chain(name).collect()
    }
    pub fn wait(&self) -> Option<Duration> {
        // (its keyboard goes on by itself as well: a word that is thought about, a delete that is held)
        let keys = self.keyboard.next_tick().map(|at| at.saturating_duration_since(std::time::Instant::now()));
        self.pages.wait().into_iter().chain(self.field.due().into_iter().chain(keys).filter(|_| matches!(self.screen, Screen::Rename(_)))).min()
    }
    /// The page in view was drawn away.
    pub fn left(&mut self) {
        self.back();
        self.pages.left(self.depth());
    }
    /// What was looked for is lit.
    pub fn find(&mut self, name: &str) {
        let sheet = self.sheet();
        self.pages.light(&sheet, name);
    }

    pub(super) fn tick_studio(&mut self) -> bool {
        // (one that is not there any more has no page)
        if self.opened.is_some_and(|id| !self.status.ids.contains(&id)) {
            (self.opened, self.screen) = (None, Screen::Main);
        }
        self.pages.go(self.depth());
        // (the keyboard's own time: a key that is held, its menus. Until 28 December nobody gave it that here)
        let names = matches!(self.screen, Screen::Rename(_));
        let (keys, again) = if names { self.keyboard.tick() } else { Default::default() };
        let typed = again || !keys.is_empty();
        keys.into_iter().for_each(|key| self.hardware_key(key));
        let name = matches!(self.screen, Screen::Rename(_)) && self.field.step(&self.rename_text, &self.keyboard) | typed;
        if self.field.took() {
            self.pages.cancel();
        }
        self.pages.tick(&self.sheet()) | name
    }
    pub(super) fn touch_studio(&mut self, kind: u16, x: i32, y: i32, t_us: u64) {
        let on_keys = matches!(self.screen, Screen::Rename(_)) && (self.typing || kind == TOUCH_DOWN && y as f32 >= self.keyboard.top() * fp::SCALE);
        if on_keys {
            self.typing = kind != TOUCH_UP;
            let text = self.field.before(&self.rename_text).to_string();
            for key in self.keyboard.touch(kind, x, y, &text) {
                self.hardware_key(key);
            }
            self.pages.go(self.depth());
            return;
        }
        if matches!(self.screen, Screen::Rename(_)) && self.field.touch(&mut self.rename_text, kind, x as f32 / fp::SCALE, y as f32 / fp::SCALE).is_some() {
            return self.pages.cancel();
        }
        if let Some(did) = self.pages.touch(&self.sheet(), kind, x, y, t_us) {
            self.follow(did);
        }
    }

    /// To the page under this one; what was going on here ends.
    fn back(&mut self) {
        match self.screen {
            Screen::Main => {
                self.leave();
                self.exit = true;
            }
            Screen::Detail(_) => (self.opened, self.screen) = (None, Screen::Main),
            Screen::Enroll => self.finish_enroll(true),
            Screen::Rename(_) => {
                self.screen = self.beneath();
                self.sync_sensor_mode();
            }
        }
    }
    /// The page on which finger `id` gets a name of its own.
    fn names(&mut self, id: u32, now: String) {
        self.rename_text = now;
        self.field.clear();
        self.keyboard.stand();
        self.screen = Screen::Rename(id);
        self.sync_sensor_mode();
    }

    fn follow(&mut self, did: Did<Act>) {
        match did {
            Did::Back => self.back(),
            Did::Yes => {
                if let Some(id) = self.opened.take() {
                    self.delete_finger(id);
                }
            }
            Did::Slid(..) | Did::Rests(..) | Did::Hours(..) | Did::Chose(_) => {}
            Did::Act(act) => match act {
                Act::Passcode(what) => self.pending_passcode = Some(what),
                Act::Unlock => self.toggle_unlock(),
                Act::Open(id) => (self.opened, self.screen) = (Some(id), Screen::Detail(id)),
                Act::Add => self.start_enroll(),
                Act::Called(name) => {
                    if let Some(id) = self.enroll_done {
                        self.labels.insert(id, name.into());
                        let _ = self.sys.save_labels(&format_labels(&self.labels));
                    }
                    self.finish_enroll(false);
                }
                Act::OwnName => {
                    if let Some(id) = self.enroll_done {
                        self.finish_enroll(false);
                        self.names(id, String::new());
                    }
                }
                Act::Rename => {
                    if let Some(id) = self.opened {
                        self.names(id, self.finger_name(id));
                    }
                }
                Act::Clear => self.rename_text.clear(),
                Act::AskRemove => {
                    if let Some(id) = self.opened {
                        self.pages.ask(format!("Remove {}?", self.finger_name(id)), "This finger will no longer open the phone.", "Remove");
                        self.sync_sensor_mode();
                    }
                }
                Act::Usb(on) => self.wants = Some(Action::Usb(on)),
            },
        }
        self.pages.go(self.depth());
    }
    /// What Settings' page for developers says of the sensor.
    pub fn facts(&mut self) -> Vec<(String, String)> {
        let at = self.bio.status().unwrap_or_default();
        if !at.ready {
            return Vec::new();
        }
        let fact = |name: &str, value: String| (name.to_string(), value);
        vec![
            fact("Sensor", format!("0x{:x}", at.hwid)),
            fact("Stored", format!("{} of {MAX_FINGERS}, {}", at.ids.len(), violet::phone::size(at.db_bytes.into()))),
            fact("Secure storage", if at.hat_ready || at.km_ready { "Ready" } else { "Starting" }.into()),
        ]
    }
}

/// What the sensor says, as these pages say it.
fn said(why: &str) -> String {
    match why {
        "Touch the sensor firmly" => "Rest your finger on the side key a little firmer.".into(),
        w if w.starts_with("Not recognized") => "Not recognised. Try again.".into(),
        w => format!("{w}."),
    }
}

#[cfg(test)]
#[path = "page_tests.rs"]
mod tests;
