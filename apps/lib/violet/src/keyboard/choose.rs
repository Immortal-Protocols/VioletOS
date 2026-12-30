//! What the two signs under the keys open (../faceplate/menu.rs): the keyboard at the right the keyboards that are on this phone, the globe at the left the languages that are switched on, and the emoji. What is chosen is seen at once, in the
//! keyboard behind it.
use super::*;
use crate::faceplate::{menu::{Did, Menu, Row, Tones}, pours::Shape};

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
/// The key it comes out of is what the sign stands on: as round as that, in the tray's own grey. While the keyboard steps back it stays as it was, with its sign, so one sees where all this came from. (28 December, the owner: "the icon
/// glitches". The sign got larger under the finger and was small again in one picture, and it went pale with the letters.)
const SPOT: f32 = 34.0;
/// So far over the sign's middle the card ends: as far from that as it stands from the side of the glass.
const OVER_SIGN: f32 = SPOT / 2.0 + 10.0;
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
        // (its tone is said as it is drawn: that may be another page's)
        let key = Shape::round([x + (w - SPOT) / 2.0, y + (h - SPOT) / 2.0, SPOT, SPOT], 0);
        let menu = Menu::open(f, rows, key, [x, y, w, h], y + h / 2.0 - OVER_SIGN);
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
            Did::Left => { self.menu.closes(); glass::over::ends(); None }
            // (it stays for a moment, so that one sees what one chose)
            Did::Chose(n) => { glass::over::ends(); self.acts.get(n).copied() }
        }
    }
    /// Another one is in use now: the check is there before the card goes.
    pub fn says(&mut self, emoji: bool, page: Page) {
        self.menu.says(rows(self.of, emoji, page).into_iter().map(|r| r.0).collect());
    }
    /// True: it is another picture. (Somebody else has the glass, or nobody asked for this keyboard for a while: then it is gone.)
    pub fn tick(&mut self, now: Instant) -> bool {
        let dt = now.saturating_duration_since(self.at).as_secs_f32().min(0.05);
        self.at = now;
        if !self.menu.goes() {
            if !glass::over::stands() {
                self.menu.leaves();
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
/// By day the grey of all that floats, the tray's own; so that the card is seen on that, the keyboard steps back meanwhile (`Tray::back`). In the dark a keyboard that has stepped back is hardly darker than the tray: there the card is as light
/// as the App Store's bar, and so is what is chosen in it (shop/bar.rs). It comes out of the tray's tone all the same.
pub(super) const fn tones(dark: bool) -> Tones {
    let [tray, row, ink] = floats(dark);
    if dark { Tones { key: tray, card: 0xFF2E_2E2E, row: 0xFF54_5454, ink } } else { Tones { key: tray, card: tray, row, ink } }
}

#[cfg(test)]
mod tests;
