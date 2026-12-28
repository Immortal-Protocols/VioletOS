//! What the two signs under the keys open (../faceplate/menu.rs): the keyboard at the right the keyboards that are on this phone, the globe at the left the languages that are switched on, and the emoji. What is chosen is seen at once, in the
//! keyboard behind it.
use super::*;
use crate::faceplate::menu::{Did, Menu, Row, Tones};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Act {
    Board(boards::Board),
    Tongue(&'static str),
    Emoji,
    /// A page of Settings, by its name there.
    Settings(&'static str),
}
pub(super) struct Choose {
    pub menu: Menu,
    acts: Vec<Act>,
    /// The sign it came out of.
    pub of: Key,
    at: Instant,
}
/// So far over the sign's middle the card ends.
const OVER_SIGN: f32 = 27.0;
/// While it only stands it says so often that it still does (`device::over`).
const STANDS: Duration = Duration::from_millis(350);

/// What stands in it. `emoji`: they can be typed here; `page`: they are what is open.
fn rows(of: Key, emoji: bool, page: Page) -> Vec<(Row, Act)> {
    if of == Key::Next {
        let open = page == Page::Emoji;
        let mut all: Vec<(Row, Act)> = tongue::choices().into_iter().map(|t| (Row::new(t.name, !open && t.id == tongue::now().id), Act::Tongue(t.id))).collect();
        all.extend(emoji.then(|| (Row::new("Emoji", open).apart(), Act::Emoji)));
        let last = Row::new("Languages\u{2026}", false);
        all.push((if emoji { last } else { last.apart() }, Act::Settings("languages")));
        return all;
    }
    let row = |b: boards::Board| (Row::new(b.name, b.on()), Act::Board(b));
    let mut all: Vec<_> = boards::here(&boards::KEYS).into_iter().map(row).collect();
    all.extend(boards::here(&boards::MORE).into_iter().enumerate().map(|(n, b)| { let (r, a) = row(b); (if n == 0 { r.apart() } else { r }, a) }));
    all.push((Row::new("Keyboard settings", false).apart(), Act::Settings("keyboard")));
    all
}

impl Choose {
    pub fn open(of: Key, emoji: bool, page: Page, f: &Typography, now: Instant) -> Choose {
        let (rows, acts): (Vec<Row>, Vec<Act>) = rows(of, emoji, page).into_iter().unzip();
        let (_, x, y, w, h) = *signs().iter().find(|s| s.0 == of).unwrap_or(&signs()[0]);
        glass::over::claims();
        let menu = Menu::open(f, rows, [x, y, w, h], y + h / 2.0 - OVER_SIGN, fp::look().is("reduce", "on"));
        Choose { menu, acts, of, at: now }
    }
    /// Nobody has asked for this keyboard for so long: its page is another one, or uses it no more. What stood there then has gone, and takes no touch.
    pub fn forgotten(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.at) > glass::over::LASTS
    }
    /// A touch (points of the glass). What it chose.
    pub fn touch(&mut self, kind: u16, x: f32, y: f32) -> Option<Act> {
        match self.menu.touch(kind, x, y) {
            Did::Nothing => None,
            Did::Left => { self.closes(); None }
            Did::Chose(n) => { self.closes(); self.acts.get(n).copied() }
        }
    }
    pub fn closes(&mut self) {
        self.menu.closes(fp::look().is("reduce", "on"));
        glass::over::ends();
    }
    /// True: it is another picture. (Somebody else has the glass, or nobody asked for this keyboard for a while: then it is gone.)
    pub fn tick(&mut self, now: Instant) -> bool {
        let dt = now.saturating_duration_since(self.at).as_secs_f32().min(0.05);
        self.at = now;
        if !self.menu.goes() {
            if !glass::over::stands() {
                self.menu.closes(true);
                return true;
            }
            glass::over::claims();
        }
        let moves = self.menu.moving();
        self.menu.step(dt);
        moves
    }
    pub fn next(&self) -> Instant {
        Instant::now() + if self.menu.moving() { crate::frame::due().max(Duration::from_millis(2)) } else { STANDS }
    }
}
impl Drop for Choose {
    fn drop(&mut self) {
        glass::over::ends();
    }
}
/// The grey of all that floats: the tray's own. So that the card is seen on that, the keyboard steps back meanwhile (`Tray::back`).
pub(super) const fn tones(dark: bool) -> Tones {
    let [card, row, ink] = floats(dark);
    Tones { card, row, ink }
}

#[cfg(test)]
mod tests;
