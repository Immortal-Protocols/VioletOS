//! The system's keyboard (HANDOFF 5.7; src/components/keyboard.js in the Faceplate
//! reference): four rows on measured proportions, and a touch model in which no touch is
//! lost, a touch is weighed rather than taken at its word, and a letter is written when
//! the finger lifts. Every printable ASCII character can be typed: the reference's two
//! layers and, behind the `#+=` key it draws, the signs they leave out.
use std::cell::{Cell, OnceCell};
use std::time::{Duration, Instant};

use crate::device::{glass, TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};
use crate::faceplate::{self as fp, interactions::keyboard as ik, tokens::{device, layout as grid, size}, Typography};
use crate::{Canvas, Fonts, Rect, W};
#[cfg(test)]
mod bench;
pub mod boards;
mod choose;
mod emoji_picker;
mod guess;
mod learned;
mod lexicon;
mod liquid;
mod offers;
mod row;
mod said;
pub mod tongue;
use emoji_picker::Picker;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Char(char),
    /// A character from a Bluetooth keyboard, as typed (its case is its own).
    Typed(char),
    Emoji(&'static str),
    Shift,
    Back,
    /// Delete held on: the word before the caret, and the spaces after it.
    BackWord,
    Space,
    Go,
    /// A word over the keys was tapped: which of the three (`row`). `SETTLES`: what is being written is sent now, and gets the word a space would write.
    Word(u8),
    Page(Page),
    /// The globe under the keys: the languages, and the emoji (choose.rs).
    Next,
    /// The sign of a keyboard, under them at the right: the keyboards that are on this phone (choose.rs).
    Mod,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Page {
    #[default]
    Letters,
    Numbers,
    Symbols,
    Emoji,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Shift {
    #[default]
    Off,
    /// The next letter is a capital. It lets go after one letter.
    Once,
    /// Every letter is, until it is touched again: it was touched twice.
    Locked,
}
impl Shift {
    /// Touched now, `soon` after the last time.
    fn touched(self, soon: bool) -> Shift {
        match self {
            Shift::Locked => Shift::Off,
            _ if soon => Shift::Locked,
            Shift::Off => Shift::Once,
            Shift::Once => Shift::Off,
        }
    }
    /// After a letter.
    fn wrote(self) -> Shift {
        if self == Shift::Locked { self } else { Shift::Off }
    }
}

/// A finger that is down.
#[derive(Clone, Copy, Debug)]
struct Held {
    /// The key it will write, or act on; none once it has slid off the top of the tray, or off the key at its foot.
    key: Option<Key>,
    /// Where it came down and where it was last seen, in logical pixels of the tray.
    from: (f32, f32),
    last: (f32, f32),
    /// It has slid: from then on it takes the letter under it, with no weighing. (Of one that leads the caret: it has set off.)
    aimed: bool,
    /// When delete repeats next.
    repeat: Option<Instant>,
    /// From when a held delete takes whole words.
    words: Option<Instant>,
    /// It has slid off the top of the tray: nothing is written, even if it comes back.
    gone: bool,
    /// It came down on a space bar that is written as it lifts.
    space: bool,
    /// It leads the caret, since then.
    since: Option<Instant>,
    /// From when on that leads the caret: never, once the finger went further than `STILL`.
    leads: Option<Instant>,
    /// That moment has come, and all that waited to be heard then has been heard.
    sure: bool,
    /// When this keyboard was told of it last.
    told: Instant,
    /// When the key it is on now was pressed.
    came: Instant,
}

impl Held {
    /// It leads the caret by now, has led it nowhere, and has only just begun to: that was a tap.
    fn only_slow(&self, now: Instant) -> bool {
        !self.aimed && self.since.is_some_and(|at| now.saturating_duration_since(at) <= SLOW)
    }
    /// How far a finger that is at (x, y) now has led the caret: what goes beyond the place it rested on.
    fn leads_by(&mut self, x: f32, y: f32) -> (f32, f32) {
        self.last = (x, y);
        let (dx, dy) = (x - self.from.0, y - self.from.1);
        if self.aimed {
            return (dx, dy);
        }
        let far = dx.hypot(dy);
        if far <= RESTS {
            return (0.0, 0.0);
        }
        // (it sets off from the edge of that place, without a jump)
        self.aimed = true;
        self.from = (self.from.0 + dx / far * RESTS, self.from.1 + dy / far * RESTS);
        (x - self.from.0, y - self.from.1)
    }
}

#[derive(Default)]
pub struct Keyboard {
    address: bool,
    typeface: OnceCell<Typography>,
    action: Option<&'static str>,
    open_settings: Option<fn() -> bool>,
    pub page: Page,
    pub shift: Shift,
    /// Take every touch at its word: codes and passwords.
    pub exact: bool,
    held: Option<Held>,
    /// The key that is seen pressed, its letter over it: as long as the finger is there (None), and after a very short tap until then (`SEEN`).
    shown: Option<(Key, Option<Instant>)>,
    /// The key under the finger, for applications that draw a press themselves.
    pub pressed: Option<Key>,
    /// How far the tray is still down, 1 to 0 (0: up, where a new keyboard stands); and its own time, which goes `pace` as fast as everybody's.
    sunk: fp::spring::Glide,
    time: Time,
    /// `show` or `hide` has been called: the application moves it.
    shown_once: bool,
    emoji: Picker,
    emoji_disabled: bool,
    /// What rides on the tray's top edge, logical px (`carrying`): the tray travels that much
    /// further, so what stands on it comes up from under the bottom edge with it.
    carry: f32,
    /// How far what stands on the keys goes, from its rest at the foot of the page (`travels`); None: as far as the tray is high.
    goes: Option<f32>,
    /// When the space just written was written: a second one soon after ends the sentence.
    last_space: Option<Instant>,
    /// Shift is on because a sentence ended, not because it was pressed: delete lets it go.
    auto_shift: bool,
    /// What the letter under the finger offers, once it was held for long enough (`offers`).
    offers: Option<offers::Offers>,
    /// What one of the signs under the keys has opened; and that it has gone, until the picture without it is made.
    choose: Option<Box<choose::Choose>>,
    uncovers: Cell<bool>,
    /// When shift was touched last: a second time soon after that locks it.
    shifted: Option<Instant>,
    /// The space bar, held, leads the caret (`leading`).
    leading: bool,
    /// How far the finger has led it, and where it was in the last moments (`ROLLS`).
    led: Option<(f32, f32)>,
    way: Vec<(Instant, (f32, f32))>,
    /// Where that was at the last touch, what of it has not become a step yet, and when (`touch_with_caret`).
    scrub: Option<(f32, f32, Instant)>,
    /// That finger has lifted, and so many turns are left in which `lead` still says where the caret is to stay.
    lifts: u8,
    /// When a finger lifted last from a key.
    lifted: Option<Instant>,
    /// How far its letters have gone meanwhile: 0, all of them are there.
    bare: fp::spring::Motion,
    /// How it looked in its last picture.
    drawn: Cell<Option<Face>>,
    /// And how far the space bar had led the caret then.
    heard: Cell<Option<(f32, f32)>>,
    /// The words over the keys, once somebody writes where there are any (`thinks`); and that there are none here.
    row: Option<Box<row::Row>>,
    /// On which keys and in which language it thinks.
    worn: Option<(&'static str, &'static str)>,
    wordless: bool,
    /// What the field has said that stands before the caret and right behind it (`sees`).
    told: std::cell::RefCell<Option<(String, Option<char>)>>,
    /// Words the application knows (`knows`).
    given: Vec<String>,
}
/// Not a word of the row, but the one a space would write, without the space: before what is written is sent.
const SETTLES: u8 = 9;
/// What there is to see of it that a touch changes.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Face(Page, Shift, Option<Key>, Option<Key>, [f32; 3], u32, [Option<usize>; 2]);

// The proportions (the reference's keyboard.js): the gap is a fifth of a key, rows are twice
// the gap apart, so ten columns of key + gap fill the width. Round 18: 8 at each side (half a
// gap before), a letter key 29 wide.
// (8 Dec) Studio's keyboard (faceplate owner-agent-typing, os/looks.css `[data-form="studio"] fp-keyboard`):
// keys 40 high, 8 apart and 8 from the sides, rows 12 apart, corners 12; the tray 224 high
// (9 Dec, the owner: "a 1:1 clone of the iPhone keyboard, only the colours ours; keys connected when
// tapping; more top padding") the iPhone 17's keyboard measured in the iOS 27 simulator and scaled to
// 360 (faceplate os/interactions.js › keyboard): keys 30 x 38.5, 5.4 apart, rows 9.85 apart, 6 at the
// sides, 20 above the keys and 14 under them; shift and delete 41 wide, 12.2 from the letters
// (the numbers are the generated `fp::interactions::keyboard`)
// (28 December, the owner: "look at the iPhone's keyboard and refine ours: roundness, spacing, padding, all of that". Measured again in iOS 27, at 360: keys 30 x 38.4, corners 8, rows 9.9 apart, every key
// in one tone, letters 22.4. Ours are that and rounder, higher, and closer to each other: 897 of the canvas)
// (28 December, later, of these: "Is good: 896 Keyboard: one tone, larger letters and put 897 Keyboard: rounder, closer in the store". So the phone's own is the iPhone's measures with every key in one tone and
// letters of 22 (`OWN`), and what was built that morning is Round keys, for whoever has that from the OS Store (`ROUND`; `fp.keyboard` = round))
// (28 December, on the phone, of those: "I don't like the new keyboard. I want the keyboard to sit on the background with the edge like exactly as on iOS, and I believe our font size for the keyboard is slightly too large for the
// letters". So it stands on a tray again (`Tray`), as wide as the glass and down to its foot, and all of it is the iPhone's, measured at 402 points and scaled to 360: 22.5 over the keys (25.3), keys 38.5 high (43), a row each 48.5
// (54), and 63.5 under the last row (71), where the iPhone has its globe and its microphone and we have nothing; letters of 20. Round keys stand on the same tray)
// (28 December, later: "creating an Apple level, fully working auto complete and suggestion system for the keyboard". The iPhone has its words between the tray's edge and the first row, in 45 of 402, 40.5 of 360: that is all
// that is new of the tray, 24 more over the keys (`row::ROOM`), and every key stands where it stood)
const SIDE: f32 = ik::SIDE;
/// One of the phone's keyboards: how its keys stand.
struct Board {
    gap: f32,
    key_h: f32,
    row_gap: f32,
    corner: f32,
    /// Over the first row, and under the last (over the glass's own foot).
    over: f32,
    under: f32,
    /// Shift and delete.
    side_key: f32,
    /// The letters lie on the tray itself, with no box round them.
    open: bool,
    /// Every key is black, by day too.
    black: bool,
}
const OWN: Board = Board { gap: 5.35, key_h: 38.5, row_gap: 10.0, corner: 8.0, over: row::ROOM, under: 51.5, side_key: 43.4, open: false, black: false };
const ROUND: Board = Board { gap: 4.6, key_h: 42.0, row_gap: 8.0, corner: 13.0, over: row::ROOM - 2.5, under: 46.0, side_key: 42.5, ..OWN };
// (28 December, version 27, for whoever has them from the OS Store: only how the keys stand, their form and their tone.)
/// Close keys: as large as there is room for, a hair apart, like one slab that is cut into keys.
const CLOSE: Board = Board { gap: 1.5, key_h: 44.0, row_gap: 1.5, corner: 5.0, over: row::ROOM, under: 55.0, side_key: 50.9, ..OWN };
/// Open letters: only what does something stands in a box.
const OPEN: Board = Board { open: true, ..OWN };
/// Black keys: white letters on black.
const BLACK: Board = Board { black: true, ..OWN };
/// What it stands on, and the tones of all that: our greys, as light as the iPhone's, without their blue.
struct Tray {
    tone: u32,
    key: u32,
    /// A key that is pressed.
    pressed: u32,
    /// The letter over a finger: at its upper edge, below, and one pixel along its outline (the same: none). And the key of that letter meanwhile, its edge, and how much of the ink its letter keeps.
    head: [u32; 3],
    under: (u32, u32, f32),
    /// The one of what a held letter offers that the finger is on.
    offered: u32,
    ink: u32,
    /// What is written on a key, where that is not the ink of the tray.
    letter: u32,
    /// The key at the foot where it does what the page is for (it searches, it sends).
    acts: (u32, u32),
    acts_pressed: u32,
}
const LIGHT: Tray = Tray { tone: 0xFFE3_E3E3, key: 0xFFFF_FFFF, pressed: 0xFFC8_C8C8, head: [0xFFFF_FFFF; 3], under: (0xFFE5_E5E5, 0xFFEC_ECEC, 1.0), offered: 0xFFE3_E3E3, ink: 0xFF0F_0F0F, letter: 0xFF0F_0F0F, acts: (0xFF00_0000, 0xFFFF_FFFF), acts_pressed: 0xFF26_2626 };
const DARK: Tray = Tray { tone: 0xFF22_2222, key: 0xFF46_4646, pressed: 0xFF6C_6C6C, head: [0xFF50_5050, 0xFF54_5454, 0xFF4A_4A4A], under: (0xFF3F_3F3F, 0xFF41_4141, 0.88), offered: 0xFF7A_7A7A, ink: 0xFFFF_FFFF, letter: 0xFFFF_FFFF, acts: (0xFFFF_FFFF, 0xFF00_0000), acts_pressed: 0xFFD4_D4D4 };
/// The same with black keys: what one presses gets lighter, and the key that acts is white.
const BLACKS: [Tray; 2] = {
    const fn on(tray: Tray) -> Tray {
        Tray { key: 0xFF00_0000, pressed: 0xFF4A_4A4A, head: [0xFF2C_2C2C, 0xFF30_3030, 0xFF3E_3E3E], under: (0xFF3A_3A3A, 0xFF46_4646, 1.0), offered: 0xFF66_6666, letter: 0xFFFF_FFFF, acts: (0xFFFF_FFFF, 0xFF00_0000), acts_pressed: 0xFFD4_D4D4, ..tray }
    }
    [on(LIGHT), on(DARK)]
};
/// The tray and the keys this phone wears, by day or in the dark.
fn tray(dark: bool) -> &'static Tray {
    static ALL: [Tray; 4] = { let [day, night] = BLACKS; [LIGHT, DARK, day, night] };
    &ALL[usize::from(dark) + if board().black { 2 } else { 0 }]
}
/// The one grey of all that floats over a page: the tray's, what is chosen on it, and what is written there; by day or in the dark. (Said as they are: `Canvas::as_it_is`.)
pub const fn floats(dark: bool) -> [u32; 3] {
    let tray = if dark { DARK } else { LIGHT };
    [tray.tone, tray.key, tray.ink]
}
/// How round its two upper corners are: as round as the glass itself. (With our curve that is the iPhone's to half a point, all along the bend.)
const TRAY_ROUND: f32 = device::HANDSET.corner;
impl Tray {
    /// It and all that stands on it, `k` of the way back from what floats over it: darker, its letters paler. (No veil over the glass, and no shadow of the card.)
    fn back(&self, k: f32, night: bool) -> Tray {
        let dim = |tone: u32| crate::mix(tone, 0xFF00_0000, k * if night { 0.42 } else { 0.085 }) | 0xFF00_0000;
        let pale = |ink: u32, on: u32| crate::mix(dim(ink), dim(on), 0.30 * k) | 0xFF00_0000;
        Tray { tone: dim(self.tone), key: if night { crate::mix(self.key, 0xFF00_0000, 0.54 * k) | 0xFF00_0000 } else { dim(self.key) }, pressed: dim(self.pressed), head: self.head, under: self.under, offered: self.offered, ink: pale(self.ink, self.tone), letter: pale(self.letter, self.key), acts: (dim(self.acts.0), pale(self.acts.1, self.acts.0)), acts_pressed: dim(self.acts_pressed) }
    }
    /// It, from the row `top` (device pixels) down to the foot, in one grey. Beside its round corners is the page. (For an evening a hairline and a light ran along its edge, as on the iPhone. The owner: "we don't need the glass optic
    /// border line, remove that".)
    fn draw(&self, c: &mut Canvas, top: i32) {
        c.soft_rect(Rect::new(0, top, W as i32, c.bounds().y1 + 2 * TRAY_CORNER), TRAY_ROUND * fp::SCALE, self.tone);
    }
}

/// The two signs in the room under the keys, where the iPhone has its globe and its microphone: the middle of each so far from its side of the glass and over its foot, so large, and so far round it a finger has it. They are in the ink of
/// the letters and stand in no box. (They were a little paler. The owner, 28 December: "these icons can be in the strong color, don't have to be this off grey".)
const SIGNS: (f32, f32) = (38.0, 36.0);
const SIGN: f32 = 24.0;
const SIGN_REACH: f32 = 22.0;
/// (as thick as the lines of shift and delete; the net on the globe is finer, or it would be twice as dark as the keyboard beside it)
const SIGN_LINE: f32 = 1.5;
const NET_LINE: f32 = 1.0;
fn signs() -> [(Key, f32, f32, f32, f32); 2] {
    let y = device::HANDSET.height - SIGNS.1;
    [(Key::Next, SIGNS.0), (Key::Mod, device::HANDSET.width - SIGNS.0)].map(|(key, x)| (key, x - SIGN_REACH, y - SIGN_REACH, 2.0 * SIGN_REACH, 2.0 * SIGN_REACH))
}
/// The frame of the small keyboard, along the middle of its line: half as wide and half as high, and its corner. (As much to the eye as the globe beside it.)
const KEYS_W: f32 = 11.25;
const KEYS_H: f32 = 8.25;
const KEYS_R: f32 = 3.5;
fn is_sign(key: Key) -> bool {
    matches!(key, Key::Next | Key::Mod)
}
/// How far (x, y) is outside the lines of one, both counted from its middle (points).
fn sign_away(key: Key, x: f32, y: f32) -> f32 {
    let seg = |p: (f32, f32), a: (f32, f32), b: (f32, f32)| {
        let (px, py, bx, by) = (p.0 - a.0, p.1 - a.1, b.0 - a.0, b.1 - a.1);
        let t = ((px * bx + py * by) / (bx * bx + by * by)).clamp(0.0, 1.0);
        (px - bx * t).hypot(py - by * t)
    };
    let half = SIGN_LINE / 2.0;
    if key == Key::Next {
        // the round of the globe, its middle line, one more on each side of that (two bows of larger rounds), and three lines across
        const R: f32 = 10.25;
        let all = (x.hypot(y) - R).abs();
        let inside = x.hypot(y) - R;
        let bow = {
            // (through both poles, and 4.5 from the middle half way)
            let (deep, r) = (4.6, (R * R + 4.6 * 4.6) / (2.0 * 4.6));
            ((x.abs() + r - deep).hypot(y) - r).abs()
        };
        let lines = x.abs().min(y.abs()).min((y.abs() - 5.0).abs()).min(bow);
        return (all - half).min(lines.max(inside) - NET_LINE / 2.0);
    }
    // a keyboard: its frame, two rows of keys and the space bar under them (28 December, of the pencil of Mod that stood here: "I don't like the pencil, rather actually a keyboard icon")
    let (fx, fy) = (x.abs() - (KEYS_W - KEYS_R), y.abs() - (KEYS_H - KEYS_R));
    let frame = fx.max(0.0).hypot(fy.max(0.0)) + fx.max(fy).min(0.0) - KEYS_R;
    let dot = |at: f32, up: f32| (x.abs() - at).hypot(y - up);
    let dots = [-3.75, -0.25].into_iter().flat_map(|up| [dot(0.0, up), dot(3.5, up), dot(7.0, up)]).fold(f32::MAX, f32::min) - 1.0;
    (frame.abs() - half).min(dots).min(seg((x, y), (-3.5, 3.5), (3.5, 3.5)) - half)
}
/// It where it rests, drawn once.
fn sign_of(key: Key) -> std::rc::Rc<fp::carried::Mask> {
    use fp::carried::Mask;
    thread_local!(static ALL: OnceCell<[std::rc::Rc<Mask>; 2]> = const { OnceCell::new() });
    ALL.with(|all| {
        let all = all.get_or_init(|| signs().map(|(key, x, y, w, h)| {
            let (mx, my, room) = (x + w / 2.0, y + h / 2.0, SIGN / 2.0 + 1.0);
            std::rc::Rc::new(Mask::of(fp::bounds(mx - room, my - room, 2.0 * room, 2.0 * room), |cv, dx, dy| {
                for y in 0..cv.h as i32 {
                    for x in 0..cv.w as i32 {
                        let at = |v: i32, by: i32, m: f32| (v - by) as f32 / fp::SCALE + 0.5 / fp::SCALE - m;
                        cv.blend(x, y, 0xFFFF_FFFF, (0.5 - sign_away(key, at(x, dx, mx), at(y, dy, my)) * fp::SCALE).clamp(0.0, 1.0));
                    }
                }
            }))
        }));
        all[usize::from(key == Key::Mod)].clone()
    })
}
impl Board {
    const fn key_w(&self) -> f32 {
        (device::HANDSET.width - 2.0 * SIDE - 9.0 * self.gap) / 10.0
    }
    /// From one column to the next.
    const fn column(&self) -> f32 {
        self.key_w() + self.gap
    }
    const fn height(&self) -> f32 {
        self.over + 4.0 * self.key_h + 3.0 * self.row_gap + self.under + device::HANDSET.safe_bottom
    }
    /// From shift to the third row's letters: they stand a column and a half in.
    const fn side_gap(&self) -> f32 {
        1.5 * self.column() - self.side_key
    }
}
/// The one this phone wears.
fn board() -> &'static Board {
    match fp::look().settings.get("keyboard") {
        "round" => &ROUND,
        "close" => &CLOSE,
        "open" => &OPEN,
        "black" => &BLACK,
        _ => &OWN,
    }
}
/// The letters, and the words and figures on the other keys.
pub const LETTER: f32 = ik::LETTER;
pub const WORD: f32 = 14.5;
/// The sign in the key of the emoji.
const FACE: f32 = 17.0;
/// The letter over a finger: a head that floats over its key, `HEAD` wide and high, its foot `OVER` over the key; at the sides of the glass it moves in until it is flush with them. (28 December 2026, the owner, of the one that grew out of its
/// key by a neck: "it has a weird shape"; and of the next, with small corners and a gap cut round it: "not what the iOS keyboard on the iPhone looks like, the exact shape and look of that".) So this one is the iPhone's, measured at its full
/// resolution (iOS 27, 402 points wide) and made as much smaller as all of the keyboard is: 58 by 65.7 there, 2.9 over a key of 33.3 by 43.
const HEAD: (f32, f32) = (52.0, 59.0);
const OVER: f32 = 2.5;
/// Its corners: a bend that begins so far from each corner, on this curve. (`its_corners_are_the_measured_ones`)
const HEAD_BEND: f32 = 16.9;
const HEAD_CURVE: f32 = 2.92;
/// Its letter, and how far over the head's foot that stands: a "b" is 24 high, with 17.6 over it.
const HEAD_LETTER: f32 = 33.0;
const HEAD_LINE: f32 = 17.2;
/// Round it all is a little darker, as if it stood higher than that: no line, and no shadow one could point at. By so much right beside it (more under it, less over it), and running out evenly to nothing at `SOFT` points.
const HEIGHT_SEEN: f32 = 0.034;
const HEIGHT_BELOW: f32 = 0.006;
const SOFT: f32 = 23.0;
/// So much of the head is a little darker at first, from its upper edge on, where it has a second tone.
const HEAD_LIGHT: f32 = 20.0;
/// How high it is, whichever of the two it is: they stand in the same room, so no page is laid out anew and nothing over the keys moves when one puts on the other.
pub const HEIGHT: f32 = OWN.height();
const _: () = assert!(OWN.height() == ROUND.height() && OWN.height() == CLOSE.height());
/// While a menu of it stands every touch is told as so far down on the keyboard (points; device.rs `over`): whoever says where its room is, says it with this.
pub const BELOW: f32 = glass::over::BELOW as f32 / fp::SCALE;
pub const TOP: i32 = ((device::HANDSET.height - HEIGHT) * fp::SCALE) as i32;
/// In so many rows of the glass from the tray's top on there is something of the page beside its round corners (device px). It is whatever the keyboard is drawn over: a page goes on that far under it, and one that is drawn apart and
/// put in place must have that under its corners first.
pub const TRAY_CORNER: i32 = (1.5 * TRAY_ROUND * fp::SCALE) as i32;
/// A thumb lands a little under what it aims at: a touch is read this much higher than it fell.
const LIFT: f32 = 2.0;
/// A finger that has travelled this far since it came down is aiming again.
const AIM: f32 = 6.0;
/// A key that is pressed, and the letter over it, is seen for so long at least, two or three pictures, however short the tap; and one that was longer goes in the very picture of the lift. (Until 28 December 2026 a letter stayed 60 ms more
/// after every lift, 61 to 76 with the picture that takes it away. The owner: "on holding a letter yes, that's good, but for just tapping it should be faster and stay there less long, like on the iPhone".)
const SEEN: Duration = Duration::from_millis(45);
/// A space bar held this long leads the caret, if the finger stayed within `STILL` of where it came down; and so much later where it came down right after another key, in
/// the middle of a word. (27 December 2026, the owner: "the curosr somteims is atuoamtically swithcing when you just very slightly tap the spacebar". An iPhone takes
/// 0.375 within 16 of its points, and 0.4 more if a key was lifted in the last 0.375.)
const LEAD_AFTER: Duration = Duration::from_millis(350);
const LEAD_LATER: Duration = Duration::from_millis(400);
const STILL: f32 = 8.0;
/// So long before that it asks to be woken: an application that was busy with a picture has not heard yet that the finger lifted. It hears that first.
const HEARS: Duration = Duration::from_millis(12);
/// One that lifts so soon after that, and has led nothing yet, was a slow tap: the space is written all the same.
const SLOW: Duration = Duration::from_millis(250);
/// A finger that rests is never quite still. One that leads sets off with what goes beyond this; and as it lifts it rolls: what it did in its last moment is not meant, if
/// that was no more than so far.
const RESTS: f32 = 3.0;
const ROLLS: (Duration, f32) = (Duration::from_millis(60), 5.0);
/// From the space bar a finger slides to a letter it is on, not to one it is only near to, and no nearer than this to where it came down.
const LEAVES: f32 = 12.0;
/// One that gets from it to a letter in one step of this, or from a letter to it, is another finger: the middles of the two rows lie 48 apart.
const HOPS: f32 = 28.0;
/// So far the finger goes for one sign, in a field that has only a caret (`touch_with_caret`).
const CARET_STEP: f32 = 8.0;
/// The keys' letters go in this time while the caret is led, and come back.
const BARES: fp::tokens::Spring = fp::spring::spring(0.16, 1.0);
/// And the keys go so far towards the tray.
const BARE_PALER: f32 = 0.55;
/// The glass says that no finger is down, and for so long nobody has told the keyboard: the lift went to somebody else (a page that is pushed aside, a box that closed), and the key is let go of. It writes nothing:
/// what the finger did in the end was not typing.
const LOST: Duration = Duration::from_millis(240);
/// Delete that is held goes on by itself from here on. (Until 27 December 2026 after 0.4: a slow tap took two letters. An iPhone waits for 0.5.)
const REPEAT_AFTER: Duration = Duration::from_millis(500);
const REPEAT_EVERY: Duration = Duration::from_millis(60);
/// Delete held this long takes whole words (about twenty letters one at a time first), one
/// every `WORD_EVERY`: slower than letters, so the eye can follow each word go.
const WORDS_AFTER: Duration = Duration::from_millis(1700);
const WORD_EVERY: Duration = Duration::from_millis(150);
/// A second space within this of the first ends the sentence (a double tap's usual limit).
const DOUBLE_SPACE: Duration = Duration::from_millis(500);
/// And a second touch of shift within this locks it.
const DOUBLE_SHIFT: Duration = Duration::from_millis(300);
/// The handset's touch reports one finger. A second thumb that comes down while the first
/// is still there shows as one jump of the point: farther than this in one step is taken as
/// a second finger (two columns of keys; no finger slides that far between two reports).
const SECOND_FINGER: f32 = 2.0 * OWN.column();
const WORDS: &str = include_str!("faceplate/keyboard_words.txt");

fn tray_top() -> f32 {
    device::HANDSET.height - HEIGHT
}

/// Every key on a page and its rectangle in logical pixels of the screen, for what one says to people.
#[cfg(any(test, all(target_os = "macos", violet_mac_host)))]
fn keys(page: Page, address: bool, emoji: bool) -> Vec<(Key, f32, f32, f32, f32)> {
    keys_for(page, address, emoji, address)
}
/// The same; `plain`: for a code, a password or an address, which have no letters with marks.
fn keys_for(page: Page, address: bool, emoji: bool, plain: bool) -> Vec<(Key, f32, f32, f32, f32)> {
    let letters: [String; 3] = match page {
        Page::Letters => tongue::now().rows(plain),
        Page::Numbers => ["1234567890", "-/:;()&@\"", ".,?!'#+"].map(String::from),
        Page::Symbols => ["[]{}%^*=_\\", "|~<>$`", ".,?!'#+"].map(String::from),
        // (the emoji have keys of their own: emoji_picker.rs)
        Page::Emoji => return signs().into(),
    };
    let width = device::HANDSET.width;
    let b = board();
    let (key_w, key_h, gap) = (b.key_w(), b.key_h, b.gap);
    let row_y = |row: usize| tray_top() + b.over + row as f32 * (key_h + b.row_gap);
    let mut out = Vec::new();
    for (row, line) in letters.iter().enumerate().take(2) {
        let count = line.chars().count() as f32;
        // (a language with more letters has narrower keys in that row: eleven stand from side to side as ten do)
        let key_w = key_w.min((width - 2.0 * SIDE - (count - 1.0) * gap) / count);
        let mut x = (width - count * key_w - (count - 1.0) * gap) / 2.0;
        for c in line.chars() {
            out.push((Key::Char(c), x, row_y(row), key_w, key_h));
            x += key_w + gap;
        }
    }
    // shift and delete: what the third row leaves, less twice the gap towards the letters
    let side = b.side_key;
    let left = match page {
        Page::Letters => Key::Shift,
        Page::Numbers => Key::Page(Page::Symbols),
        Page::Symbols => Key::Page(Page::Numbers),
        Page::Emoji => unreachable!(),
    };
    out.push((left, SIDE, row_y(2), side, key_h));
    let mut x = SIDE + side + b.side_gap();
    for c in letters[2].chars() {
        out.push((Key::Char(c), x, row_y(2), key_w, key_h));
        x += key_w + gap;
    }
    out.push((Key::Back, width - SIDE - side, row_y(2), side, key_h));
    // the bottom row is symmetric: two and a half columns, what is left, two and a half
    let wide = 2.5 * key_w + 1.5 * gap;
    let layer = Key::Page(if page == Page::Letters { Page::Numbers } else { Page::Letters });
    if emoji && !address {
        // (both as wide)
        let each = (wide - gap) / 2.0;
        out.push((layer, SIDE, row_y(3), each, key_h));
        out.push((Key::Page(Page::Emoji), SIDE + each + gap, row_y(3), each, key_h));
    } else {
        out.push((layer, SIDE, row_y(3), wide, key_h));
    }
    let (space_x, mut space_w) = (SIDE + wide + gap, width - 2.0 * SIDE - 2.0 * wide - 2.0 * gap);
    if address {
        // a field for an address has the point and the stroke beside the space bar
        space_w -= 2.0 * (key_w + gap);
        out.push((Key::Char('.'), space_x + space_w + gap, row_y(3), key_w, key_h));
        out.push((Key::Char('/'), space_x + space_w + 2.0 * gap + key_w, row_y(3), key_w, key_h));
    }
    out.push((Key::Space, space_x, row_y(3), space_w, key_h));
    out.push((Key::Go, width - SIDE - wide, row_y(3), wide, key_h));
    out.extend(signs());
    out
}

/// Every key on the page and where it is, in device pixels (for the tests and the Mac host's
/// typed keys).
#[cfg(any(test, all(target_os = "macos", violet_mac_host)))]
fn layout(page: Page, address: bool, emoji: bool) -> Vec<(Key, Rect)> {
    keys(page, address, emoji).into_iter().map(|(key, x, y, w, h)| (key, fp::bounds(x, y, w, h))).collect()
}

/// Where the letters are, for whoever thinks about where the fingers were.
fn grid() -> guess::Grid {
    let all = keys_for(Page::Letters, false, false, false);
    let mut at = [(0.0, 0.0); 26];
    for &(key, x, y, w, h) in &all {
        if let Key::Char(c @ 'a'..='z') = key {
            at[(c as u8 - b'a') as usize] = (x + w / 2.0, y + h / 2.0);
        }
    }
    let b = board();
    guess::Grid { at, wide: b.column(), high: b.key_h + b.row_gap }
}

fn is_letter(key: Key) -> bool {
    matches!(key, Key::Char(_))
}

/// The key a point is on, not only near to.
fn key_on(keys: &[(Key, f32, f32, f32, f32)], x: f32, y: f32) -> Option<Key> {
    keys.iter().find(|k| (k.1..k.1 + k.3).contains(&x) && (k.2..k.2 + k.4).contains(&y)).map(|k| k.0)
}

/// `nearest()` of the reference: the key the point is in, else the key whose edge is closest, of those that `may` be meant.
/// With this no touch on the tray is lost.
fn nearest(keys: &[(Key, f32, f32, f32, f32)], x: f32, y: f32, may: impl Fn(Key) -> bool) -> Option<Key> {
    let mut best = None;
    let mut top = f32::INFINITY;
    for &(key, kx, ky, w, h) in keys {
        if !may(key) {
            continue;
        }
        let dx = (kx - x).max(0.0).max(x - (kx + w));
        let dy = (ky - y).max(0.0).max(y - (ky + h));
        let d = dx * dx + dy * dy;
        if d < top {
            top = d;
            best = Some(key);
        }
    }
    best
}

/// `likely()` of the reference: how likely each letter is to come next after what is
/// written, from the most used words (most used first).
fn likely(context: &str) -> Option<[f32; 26]> {
    let prefix = context.rsplit(|c: char| !c.is_ascii_alphabetic()).next().unwrap_or("").to_ascii_lowercase();
    let mut weights = [0.0f32; 26];
    for (rank, word) in WORDS.split_ascii_whitespace().enumerate() {
        if let Some(next) = word.strip_prefix(prefix.as_str()).and_then(|rest| rest.bytes().next()).filter(u8::is_ascii_lowercase) {
            weights[(next - b'a') as usize] += 1.0 / (rank + 12) as f32;
        }
    }
    let total: f32 = weights.iter().sum();
    (total > 0.0).then(|| weights.map(|w| w / total))
}

/// `meant()` of the reference: among the letter keys, the one that is nearest the touch and
/// likeliest to come next. A touch within the middle 56 % of a key is that key.
fn meant(keys: &[(Key, f32, f32, f32, f32)], x: f32, y: f32, prior: Option<&[f32; 26]>) -> Option<Key> {
    let mut best = None;
    let mut top = 0.0;
    for &(key, kx, ky, w, h) in keys {
        let Key::Char(ch) = key else { continue };
        let (dx, dy) = ((x - (kx + w / 2.0)) / w, (y - (ky + h / 2.0)) / h);
        if dx.abs() < 0.28 && dy.abs() < 0.28 {
            return Some(key);
        }
        let near = (-(dx * dx) / (2.0 * 0.62 * 0.62) - (dy * dy) / (2.0 * 0.58 * 0.58)).exp();
        // (a letter with a mark is as likely as the one under it, and a little less)
        let p = prior.zip(tongue::base(ch)).map_or(0.0, |(p, c)| p[c as usize - 'a' as usize] * if c == ch { 1.0 } else { 0.5 });
        let score = near * (0.35 + 2.4 * p);
        if score > top {
            top = score;
            best = Some(key);
        }
    }
    best
}

/// A second space after a word ends the sentence: "word " becomes "word. ". Only after a plain
/// word: letters and digits, with the apostrophe and hyphen of "don't" and "well-known", and an
/// opening bracket or quote before it. Not after punctuation, a second space, or a word with
/// `.`, `/`, `:`, `@` or `_` in it (an address, a path, code). False, and the text untouched,
/// where it does not apply.
fn end_sentence(text: &mut String) -> bool {
    let Some(before) = text.strip_suffix(' ') else { return false };
    let word = before.rsplit(char::is_whitespace).next().unwrap_or("");
    let word = word.trim_start_matches(['(', '[', '"', '\'', '“', '‘']);
    let plain = word.chars().all(|c| c.is_alphanumeric() || matches!(c, '\'' | '’' | '-'));
    if !plain || !word.chars().last().is_some_and(char::is_alphanumeric) {
        return false;
    }
    // (the space is one byte, so the point goes on a character boundary)
    text.insert(text.len() - 1, '.');
    true
}

/// Delete held on takes the word before the caret and any spaces after it, and never more: the
/// space before the word stays. False on text that is empty.
fn delete_word(text: &mut String) -> bool {
    if text.is_empty() {
        return false;
    }
    let kept = text.trim_end_matches(char::is_whitespace);
    let start = kept.char_indices().rev().find(|(_, c)| c.is_whitespace()).map_or(0, |(i, c)| i + c.len_utf8());
    text.truncate(start);
    true
}

/// The room under a screen's deck while the keyboard is `up` (0 to 1): the bottom safe area
/// stays between it and the tray, so what stands there goes exactly as far as the keyboard does. (It closed to 8 until there was a tray one sees.)
pub fn foot(_up: f32) -> f32 {
    device::HANDSET.safe_bottom
}

/// The height of the large key at the foot of a screen while the keyboard is `up`: a module
/// at rest, a control's height with the keyboard up, and between the two the same movement.
pub fn key_height(module: f32, up: f32) -> f32 {
    module - (module - size::CONTROL_MD) * up.clamp(0.0, 1.0)
}

/// How it comes and how it goes (seconds; canvas 907). The owner, 28 December: "for closing the keyboard the animation in your preview is feeling rigid and not smooth, the easing though". It, and whatever stands on it or makes
/// room for it, are one thing on one movement: critically damped, nothing passes its place, nothing arrives later than another; asked the other way in the middle it turns round with the speed it has.
pub const COMES: f32 = 0.40;
pub const GOES: f32 = 0.36;
/// So many times as fast as everything else that opens and closes (`Glide`) that is: for what moves with a keyboard it draws itself.
pub fn pace(comes: bool) -> f32 {
    if comes { fp::spring::GLIDE_OPEN / COMES } else { fp::spring::GLIDE_CLOSE / GOES }
}
/// The keyboard's own time, for a `Glide` that is to be as long as it: what that is at a moment.
#[derive(Clone, Copy, Default, Debug)]
pub struct Time(Option<(Instant, Instant, f32)>);
impl Time {
    pub fn own(&self, now: Instant) -> Instant {
        self.0.map_or(now, |(own, at, pace)| own + now.saturating_duration_since(at).mul_f32(pace))
    }
    /// It comes (or goes) from `now` on, and `moves` already: the moment in its own time it does that at.
    pub fn begins(&mut self, comes: bool, moves: bool, now: Instant) -> Instant {
        let own = if moves { self.own(now) } else { now };
        self.0 = Some((own, now, pace(comes)));
        own
    }
}
/// How far a thing goes that stands as far over the glass's foot at rest as over the tray then (`foot`): as far as the tray.
pub const FOOT_WAY: f32 = HEIGHT;

/// What makes room for the keyboard but does not stand on it, a page or the text of a note, goes from one place to another with it: it sets off with the keyboard, is as far as that is at every moment, turns with it, and is
/// there with it.
#[derive(Clone, Copy, Default, Debug)]
pub struct Rides {
    on: bool,
    from: f32,
    to: f32,
    /// How far the keyboard was up as this set off, and how far it will be.
    at: f32,
    goal: f32,
}
impl Rides {
    /// From where it is to `to`, with the way `keys` have just been sent (`show`, `hide`).
    pub fn sends(&mut self, from: f32, to: f32, keys: &Keyboard) {
        // (on its way already it is as far as the keys are now, which were told a moment ago: `from` is where it was in the last picture)
        let from = if self.on { self.with(keys.up()) } else { from };
        *self = Rides { on: from != to, from, to, at: keys.up(), goal: 1.0 - keys.sunk.target };
    }
    /// Somebody else has it now: a finger.
    pub fn stops(&mut self) {
        self.on = false;
    }
    pub fn goes(&self) -> bool {
        self.on
    }
    /// Where it is now. None: it does not go with them.
    pub fn now(&mut self, keys: &Keyboard) -> Option<f32> {
        if !self.on {
            return None;
        }
        self.on = keys.moving() && (self.goal - self.at).abs() > 1e-3;
        Some(if self.on { self.with(keys.up()) } else { self.to })
    }
    fn with(&self, up: f32) -> f32 {
        let way = self.goal - self.at;
        if way.abs() > 1e-3 { self.from + (self.to - self.from) * (up - self.at) / way } else { self.to }
    }
}

impl Keyboard {
    /// Bring the tray up from the bottom edge. An application that never calls `show` or
    /// `hide` has its keyboard standing, as before.
    pub fn show(&mut self) {
        if !self.sunk.moving() && self.sunk.value == 0.0 && self.sunk.target == 0.0 && !self.shown_once {
            self.sunk.set(1.0);
        }
        self.shown_once = true;
        if let Some(row) = self.row.as_mut() {
            // (Settings may have had all of it forgotten since)
            row.forgets();
        }
        self.glide(0.0);
    }

    /// Let it fall back under the edge.
    pub fn hide(&mut self) {
        self.shown_once = true;
        if self.page == Page::Emoji { self.page = Page::Letters; }
        // (one that goes has no finger any more, whatever that still does: nothing stays pressed for the next time, and no delete runs on)
        self.cancel();
        if let Some(row) = self.row.as_mut() {
            row.keeps();
        }
        self.glide(1.0);
    }

    /// Up (0) opens, down (1) closes; asked again for where it is already going, it goes on.
    fn glide(&mut self, to: f32) {
        if self.sunk.target != to || (!self.sunk.moving() && self.sunk.value != to) {
            if fp::look().is("reduce", "on") {
                return self.sunk.set(to);
            }
            // (it says how long a point is: `Glide::evenly`)
            let own = self.time.begins(to == 0.0, self.sunk.moving(), crate::frame::time());
            self.sunk = self.sunk.evenly(30.0 / (self.way() * pace(to == 0.0)));
            self.sunk.to(to, to == 0.0, 0.0, own);
        }
    }

    /// What stands on the keyboard goes so far (points), so it does too: then both keep the same distance all the way. (Never less far than the tray is high: its edge would be seen at rest.)
    pub fn travels(mut self, px: f32) -> Self {
        self.goes = Some(px.max(HEIGHT));
        self
    }
    fn way(&self) -> f32 {
        self.goes.unwrap_or(HEIGHT) + self.carry
    }

    /// (9 Dec) A part `px` high (logical) rides on the tray's top edge, as Settings › Wi-Fi's
    /// password card does 12 over the keys: the tray rises from that much further under the
    /// bottom edge and falls as far, on its own movement (`COMES`, `GOES`),
    /// so the part comes and goes with it and never stands on the screen before the tray comes
    /// (iOS: the card and the keyboard rise together). `up` is the share of that way.
    pub fn carrying(mut self, px: f32) -> Self {
        self.carry = px.max(0.0);
        self
    }

    /// Where the tray's top edge is drawn now, logical px from the top of the screen, on whole
    /// device pixels as it is drawn: `TOP` when it is up, lower while it rises or falls.
    pub fn top(&self) -> f32 {
        TOP as f32 / fp::SCALE + fp::snap(self.drop())
    }

    /// Stand up at once, with no movement.
    pub fn stand(&mut self) {
        self.shown_once = true;
        self.sunk.set(0.0);
    }

    /// Gone at once, with no movement.
    pub fn gone(&mut self) {
        self.hide();
        self.sunk.set(1.0);
    }

    /// How far it is up, 0 to 1 (`--kbp` in the reference).
    pub fn up(&self) -> f32 {
        (1.0 - self.sunk.value).clamp(0.0, 1.0)
    }

    /// Whether any of it is in view.
    pub fn in_view(&self) -> bool {
        self.sunk.value < 0.999
    }

    pub fn moving(&self) -> bool {
        self.sunk.moving()
    }

    /// One frame of its rise or fall.
    pub fn advance(&mut self, now: Instant) {
        self.sunk.advance(self.time.own(now));
    }

    /// How far it is drawn below its place, in logical pixels.
    fn drop(&self) -> f32 {
        self.sunk.value.max(0.0) * self.way()
    }

    pub fn address() -> Self {
        Self { address: true, action: Some("go"), exact: true, ..Self::default() }
    }

    pub fn with_action(label: &'static str) -> Self {
        Self { action: Some(label), ..Self::default() }
    }

    /// Home can launch Settings itself. Other apps delegate to Home as usual.
    pub fn with_settings_launcher(mut self, launch: fn() -> bool) -> Self {
        self.open_settings = Some(launch);
        self
    }

    /// What the key at its foot says from now on.
    pub fn acts(&mut self, label: &'static str) { self.action = Some(label); }

    /// Keep the original keyboard layout for fields which only accept ordinary text.
    pub fn without_emoji(mut self) -> Self { self.emoji_disabled = true; self }

    /// Held, the space bar leads the caret, as on an iPhone: `lead` says how far, and no space is written. (One that is only pressed is
    /// written when the finger lifts then, as a letter is, whatever the finger did on it.)
    pub fn leading(mut self) -> Self { self.leading = true; self }
    /// How far the finger on the space bar went since it began to lead the caret (points). None: it does not.
    pub fn lead(&self) -> Option<(f32, f32)> { self.led }
    /// It is written, or done, when the finger lifts. (What the key at the foot does cannot be taken back: a message is sent. Until 27 December 2026 it was done as the
    /// finger came down.)
    fn waits(&self, key: Key) -> bool { is_letter(key) || matches!(key, Key::Go | Key::Word(_)) || self.leading && key == Key::Space }

    /// The words over the keys are for what people say to each other: a field for a code, an address, a key or a link has none, and says so with this. (`exact` and `address` say it as well.)
    pub fn without_words(mut self) -> Self { self.wordless = true; self }
    fn thinks(&self) -> bool { !self.exact && !self.address && !self.wordless && tongue::now().words.is_some() }
    /// What is written here: something that is sent or stays, or only what one looks for, or a name.
    fn is_for(&self) -> guess::For {
        if self.action.is_none_or(|a| a.eq_ignore_ascii_case("return") || a.eq_ignore_ascii_case("send")) { guess::For::Talk } else { guess::For::Careful }
    }
    /// What stands before the caret now, and what is right behind it: a field says so once a turn (`select::Field::step`), so that the words over the keys are right before anything is touched. Costs nothing where nothing has changed.
    pub fn sees(&self, before: &str, after: Option<char>) {
        if !self.thinks() {
            return;
        }
        let before = row::end_of(before);
        let mut told = self.told.borrow_mut();
        if told.as_ref().is_none_or(|t| t.0 != before || t.1 != after) {
            *told = Some((before.to_string(), after));
        }
    }
    /// Words the application knows, beside the ones everybody knows: the names of applications, of people one writes to. Nothing of them is kept.
    pub fn knows(&mut self, words: Vec<String>) {
        if let Some(row) = self.row.as_mut() {
            row.knows(&words);
        }
        self.given = words;
    }
    /// Delete would bring back what was typed, right here: the keyboard has just written another word for it.
    pub fn brings_back(&self, before: &str) -> bool {
        self.row.as_ref().is_some_and(|r| r.can_bring_back(before))
    }
    fn wakes_row(&mut self) {
        // (another language, or keys that stand somewhere else: it thinks anew, with what it has learned)
        let worn = (fp::look().settings.get("keyboard"), tongue::now().id);
        if self.worn.replace(worn).is_some_and(|was| was != worn) {
            if let Some(mut row) = self.row.take() {
                row.keeps();
            }
        }
        if self.row.is_none() && self.thinks() {
            self.row = row::Row::new(grid(), self.is_for(), tongue::now().words.flatten()).map(Box::new);
            match self.row.as_mut() {
                Some(row) => row.knows(&self.given),
                // (this phone has no words)
                None => self.wordless = true,
            }
        }
    }

    /// Its keys on that page.
    fn all(&self, page: Page) -> Vec<(Key, f32, f32, f32, f32)> {
        keys_for(page, self.address, self.emoji_allowed(), self.exact || self.address)
    }
    fn emoji_allowed(&self) -> bool { !self.exact && !self.address && !self.emoji_disabled && crate::emoji::available() }

    /// Exact targets: the key under a point, with no weighing (device pixels).
    pub fn key_at(&self, x: i32, y: i32) -> Option<Key> {
        if y < TOP {
            return None;
        }
        nearest(&self.all(self.page), x as f32 / fp::SCALE, y as f32 / fp::SCALE, |_| true)
    }

    /// The key a touch at a point means, given the text before the caret (device pixels).
    pub fn key_for_text(&self, x: i32, y: i32, context: &str) -> Option<Key> {
        if y < TOP {
            return None;
        }
        self.read(x as f32 / fp::SCALE, y as f32 / fp::SCALE, context)
    }

    /// Which key a touch that fell at (x, y) meant: steps 1 to 5 of HANDOFF 5.7.
    fn read(&self, x: f32, y: f32, context: &str) -> Option<Key> {
        let all = self.all(self.page);
        if let Some(n) = self.row.as_ref().and_then(|r| r.hit(self.typeface.get_or_init(Typography::load), x, y - tray_top())) {
            return Some(Key::Word(n));
        }
        let y = if self.exact { y } else { y - LIFT };
        let hit = nearest(&all, x, y, |_| true)?;
        if is_letter(hit) && self.page == Page::Letters && !self.exact {
            let next = self.row.as_ref().map_or_else(|| likely(context), |r| r.letters(context));
            return meant(&all, x, y, next.as_ref()).or(Some(hit));
        }
        Some(hit)
    }

    /// A touch on the keyboard. Hand it every touch that begins on the tray (device pixels)
    /// and the text before the caret; it returns the keys to apply with `press`, in order: a
    /// letter and the action key when the finger lifts (or when a second finger comes down),
    /// delete at once, and space at once or, where it leads the caret (`leading`), as a letter.
    /// Shift and the layer key are handled here and not returned.
    pub fn touch(&mut self, kind: u16, x: i32, y: i32, context: &str) -> Vec<Key> {
        self.touch_at(kind, x, y, context, Instant::now())
    }

    /// For a field of your own without `select::Field`: pass all of its text and its caret (a place in its bytes). The space is written on lift; held, it leads the
    /// caret by one sign for every `CARET_STEP` the finger goes across, twice as many when it goes quickly. Draw anew on movement, call `tick` as ever, and apply
    /// the keys that come back with `press_with_caret`, in order.
    pub fn touch_with_caret(&mut self, kind: u16, x: i32, y: i32, text: &str, caret: &mut usize) -> Vec<Key> {
        self.touch_with_caret_at(kind, x, y, text, caret, Instant::now())
    }

    fn touch_with_caret_at(&mut self, kind: u16, x: i32, y: i32, text: &str, caret: &mut usize, now: Instant) -> Vec<Key> {
        self.leading = true;
        *caret = crate::boundary::place(text, *caret);
        let out = self.touch_at(kind, x, y, &text[..*caret], now);
        let Some((by, _)) = self.led else {
            self.scrub = None;
            return out;
        };
        let (seen, left, last) = self.scrub.unwrap_or((0.0, 0.0, now));
        let dx = by - seen;
        let quick = dx.abs() / now.saturating_duration_since(last).as_secs_f32().max(0.008) > 480.0;
        let mut remaining = left + dx * if quick && self.scrub.is_some() { 2.0 } else { 1.0 };
        while remaining.abs() >= CARET_STEP {
            let next = if remaining < 0.0 {
                (*caret > 0).then(|| crate::boundary::prev(text, *caret))
            } else {
                (*caret < text.len()).then(|| crate::boundary::next(text, *caret))
            };
            // (at an end no more ticks, and no way to take back when the finger turns round)
            let Some(next) = next else { remaining = 0.0; break };
            *caret = next;
            fp::feel::haptic("tick");
            remaining -= CARET_STEP.copysign(remaining);
        }
        self.scrub = Some((by, remaining, now));
        out
    }

    /// `touch` as at `now`: with it a test types for minutes in no time.
    pub fn touch_at(&mut self, kind: u16, x: i32, y: i32, context: &str, now: Instant) -> Vec<Key> {
        self.wakes_row();
        // (all of the glass is a menu's while one stands: device.rs `over`)
        let y = if y >= glass::over::BELOW / 2 { y - glass::over::BELOW } else { y };
        if self.choose.as_ref().is_some_and(|m| m.forgotten(now)) {
            self.menu_goes();
        }
        let down = self.drop();
        if let Some(menu) = self.choose.as_mut() {
            if let Some(act) = menu.touch(kind, x as f32 / fp::SCALE, y as f32 / fp::SCALE - down) {
                self.chosen(act);
            }
            if kind == TOUCH_UP || self.choose.as_ref().is_some_and(|m| m.menu.goes()) {
                (self.held, self.pressed) = (None, None);
            }
            return Vec::new();
        }
        if y < 0 {
            return Vec::new();
        }
        if let Some(row) = self.row.as_mut().filter(|_| kind == TOUCH_DOWN) {
            let after = self.told.borrow().as_ref().filter(|t| t.0 == row::end_of(context)).and_then(|t| t.1);
            row.sees(context, after, now);
        }
        // (read against the keys where they are drawn: while the tray rises they are lower)
        let (x, y) = (x as f32 / fp::SCALE, y as f32 / fp::SCALE - self.drop());
        if self.page == Page::Emoji {
            // (the signs under them are the keyboard's own)
            let sign = kind == TOUCH_DOWN && !self.emoji.has(x, y) && key_on(&signs(), x, y).is_some();
            if !self.emoji_allowed() { self.page = Page::Letters; }
            else if !sign {
                return match self.emoji.touch(kind, x, y) {
                    Some(Key::Page(page)) => { self.page = page; Vec::new() }
                    Some(key) => vec![key],
                    None => Vec::new(),
                };
            }
        }
        let mut out = Vec::new();
        match kind {
            TOUCH_DOWN => {
                // (how long it stays is counted from when it came down, not from when anybody had time for it)
                let since = glass::finger().filter(|g| g.0).map_or(now, |g| g.1.min(now));
                self.down(x, y, context, now, since, &mut out)
            }
            TOUCH_MOVE => {
                let Some(mut held) = self.held else { return out };
                held.told = now;
                let step = (x - held.last.0).hypot(y - held.last.1);
                if self.led.is_some() {
                    // (a finger goes from place to place. One that is on another key at once is another one, and the panel has not said that the first had lifted: that
                    // was a tap, and the caret stays where it is. It flew off, by twice as far as the two keys are apart)
                    if step > SECOND_FINGER && y >= tray_top() {
                        out.extend(held.key.filter(|_| !held.aimed));
                        self.held = None;
                        self.down(x, y, context, now, now, &mut out);
                        return out;
                    }
                    self.led = Some(held.leads_by(x, y));
                    self.held = Some(held);
                    // (the last place before its last moment is kept, and all since)
                    let old = self.way.iter().rposition(|w| now.saturating_duration_since(w.0) >= ROLLS.0).unwrap_or(0);
                    self.way.drain(..old);
                    self.way.extend(self.led.map(|by| (now, by)));
                    return out;
                }
                if let Some(offers) = self.offers.as_mut() {
                    // (it goes along what the letter offers, wherever it is)
                    held.last = (x, y);
                    self.held = Some(held);
                    if offers.goes(x) {
                        fp::feel::haptic("tick");
                    }
                    return out;
                }
                let all = self.all(self.page);
                // a space bar is left only on a letter: a thumb that rolls over its edge still means it
                let (rests, on) = (held.space && !held.aimed, key_on(&all, x, y));
                let reaches = rests && on.is_some_and(is_letter);
                let hops = step > HOPS && (reaches || !held.aimed && held.key.is_some_and(is_letter) && on == Some(Key::Space));
                // (only a touch that lands on the tray is a second thumb: one that jumps above it
                // is the same finger sliding away, and types nothing)
                if (step > SECOND_FINGER || hops) && y >= tray_top() {
                    // a second thumb: the letter under the first is written at once
                    self.down(x, y, context, now, now, &mut out);
                    return out;
                }
                held.last = (x, y);
                let far = (x - held.from.0).hypot(y - held.from.1);
                held.leads = held.leads.filter(|_| far <= STILL);
                if let Some(Key::Word(n)) = held.key {
                    // along the words it is on the next one, and that is felt; off the row nothing is written, even if the finger comes back
                    held.gone = !(-12.0..row::ROOM + 8.0).contains(&(y - tray_top()));
                    let on = self.row.as_ref().and_then(|r| r.hit(self.typeface.get_or_init(Typography::load), x, row::ROOM / 2.0)).unwrap_or(n);
                    held.key = Some(Key::Word(on)).filter(|_| !held.gone);
                    if on != n && !held.gone {
                        fp::feel::haptic("tick");
                    }
                } else if held.key == Some(Key::Go) {
                    // off the key at the foot nothing is done, even if the finger comes back
                    held.gone = nearest(&all, x, y, |_| true) != Some(Key::Go);
                    held.key = held.key.filter(|_| !held.gone);
                } else if held.key.is_none_or(|k| self.waits(k)) {
                    held.gone |= y - tray_top() < -HEIGHT * 0.2;
                    held.aimed |= held.gone || if rests { reaches && far >= LEAVES } else { far >= AIM };
                    if held.aimed {
                        let was = held.key;
                        held.key = if held.gone {
                            None // off the top: nothing will be written, even if it comes back
                        } else {
                            nearest(&all, x, y, |k| is_letter(k) || held.space && k == Key::Space)
                        };
                        // the finger has slid onto another letter: it is felt, as a key is
                        if held.key.is_some() && held.key != was {
                            held.came = now;
                            fp::feel::haptic("tick");
                        }
                    }
                }
                self.held = Some(held);
                self.pressed = held.key;
                if let Some(key) = held.key.filter(|k| is_letter(*k)) {
                    self.shown = Some((key, None));
                } else if held.aimed {
                    self.shown = None;
                }
            }
            TOUCH_UP => {
                let mut held = self.held.take();
                if let (Some(offers), Some(held)) = (self.offers.take(), held.as_mut()) {
                    held.key = Some(Key::Char(offers.means()));
                    // (it is seen no longer than the finger is there)
                    held.came = now - SEEN;
                    held.aimed = true;
                }
                let led = self.led.is_some();
                self.lifted = held.map(|_| now).or(self.lifted);
                if self.led.is_some() && !held.is_some_and(|h| h.only_slow(now)) {
                    self.lift(now);
                } else if let Some(key) = held.and_then(|h| h.key).filter(|k| self.waits(*k)) {
                    if let Some(row) = self.row.as_mut().filter(|_| key == Key::Go) {
                        // (what is sent is what a space would have made of it)
                        if row.changes(context) { out.push(Key::Word(SETTLES)) } else { row.sent(context) }
                    }
                    self.lands(held, key);
                    out.push(key);
                    self.led = None;
                }
                self.pressed = None;
                // (the emoji have a clock of their own)
                self.shown = held.filter(|_| !led && !self.emoji_open()).and_then(|h| h.key.map(|key| (key, h.came + SEEN))).filter(|s| s.1 > now).map(|(key, until)| (key, Some(until)));
            }
            _ => {}
        }
        out
    }

    /// One of the signs under the keys is touched: its menu opens at once, under the same finger.
    fn chooses(&mut self, of: Key, now: Instant) {
        self.cancel();
        let f = self.typeface.get_or_init(Typography::load);
        self.choose = Some(Box::new(choose::Choose::open(of, self.emoji_allowed(), self.page, f, now)));
        self.pressed = Some(of);
    }
    fn chosen(&mut self, act: choose::Act) {
        fp::feel::haptic("commit");
        match act {
            choose::Act::Board(b) => b.turns(),
            choose::Act::Tongue(id) => {
                self.page = Page::Letters;
                tongue::choose(id);
            }
            choose::Act::Emoji => {
                self.page = Page::Emoji;
                self.emoji.open();
            }
            choose::Act::Settings(page) => {
                let reply = crate::sys(&format!("set ui.settings {page}"));
                if let Some(launch) = self.open_settings {
                    if reply.trim() == "ok" && !launch() {
                        let _ = crate::sys("set ui.settings -");
                    }
                } else if let Err(e) = fp::request_open("settings") {
                    println!("keyboard: {e}");
                }
            }
        }
        let (emoji, page) = (self.emoji_allowed(), self.page);
        if let Some(menu) = self.choose.as_mut() {
            menu.says(emoji, page);
        }
    }
    /// A menu of it stands over the page: whoever draws only what is under the keyboard's edge draws all of the page meanwhile, and once more when it has gone.
    pub fn reaches_over(&self) -> bool {
        self.choose.is_some() || self.uncovers.get()
    }
    fn menu_goes(&mut self) {
        if self.choose.take().is_some() {
            self.uncovers.set(true);
        }
    }

    /// An emoji page owns its gestures while it is open, including search and paging.
    pub fn emoji_open(&self) -> bool { self.page == Page::Emoji && self.emoji_allowed() }

    pub fn cancel_emoji_touch(&mut self) { self.emoji.cancel_touch(); }

    /// Route hardware keys to the picker's private search before applying an app action.
    pub fn emoji_search_input(&mut self, key: Key) -> bool {
        self.emoji_open() && self.emoji.search_key(key)
    }

    /// The finger that led the caret has lifted. As it does so it rolls: the caret stays where it stood a moment before, unless that was a real way.
    fn lift(&mut self, now: Instant) {
        let was = self.way.iter().rev().find(|w| now.saturating_duration_since(w.0) >= ROLLS.0).map_or((0.0, 0.0), |w| w.1);
        let far = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).hypot(a.1 - b.1);
        let rolled = self.led.is_some_and(|by| by != was) && self.way.iter().filter(|w| now.saturating_duration_since(w.0) < ROLLS.0).all(|w| far(w.1, was) <= ROLLS.1);
        self.way.clear();
        // (the application turns once and asks where it stands, and then it is over)
        (self.led, self.lifts) = if rolled { (Some(was), 2) } else { (None, 0) };
    }

    /// A letter is written: where its finger came down. (One that slid to it means it, wherever that was.)
    fn lands(&mut self, held: Option<Held>, key: Key) {
        if let (Some(row), Key::Char(c), Page::Letters, Some(held)) = (self.row.as_mut(), key, self.page, held) {
            row.lands(c, (!held.aimed && c.is_ascii()).then_some((held.from.0, held.from.1 - LIFT)));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn down(&mut self, x: f32, y: f32, context: &str, now: Instant, since: Instant, out: &mut Vec<Key>) {
        let offered = self.offers.take().map(|o| Key::Char(o.means()));
        // the letter still under a finger is written first, so fast typing never drops or swaps
        if let Some(mut held) = self.held.take() {
            held.key = offered.or(held.key);
            if let Some(key) = held.key.filter(|k| self.waits(*k)) {
                self.lands(Some(held), key);
                out.push(key);
            }
            self.lifted = Some(now);
        }
        (self.led, self.lifts) = (None, 0);
        self.way.clear();
        // (what has just been written counts for the weighing of this touch)
        let written: String = out.iter().filter_map(|k| match k { Key::Char(c) => Some(*c), Key::Space => Some(' '), _ => None }).collect();
        let Some(key) = self.read(x, y, &format!("{context}{written}")) else { return };
        // every key is felt as it goes down (keyboard.js: one tick on pointerdown)
        fp::feel::haptic("tick");
        let mut held = Held { key: Some(key), from: (x, y), last: (x, y), aimed: false, repeat: None, words: None, gone: false, space: false, since: None, leads: None, sure: false, told: now, came: now };
        self.pressed = Some(key);
        self.shown = None;
        match key {
            Key::Shift => {
                self.turns_shift(now);
            }
            Key::Page(Page::Emoji) => {
                self.page = Page::Emoji;
                self.emoji.open();
                self.pressed = None;
                return;
            }
            Key::Page(page) => self.page = page,
            Key::Char(_) => self.shown = Some((key, None)),
            Key::Back => {
                out.push(key);
                held.repeat = Some(since + REPEAT_AFTER);
                held.words = Some(since + WORDS_AFTER);
            }
            Key::Space if self.leading => {
                let types = self.lifted.is_some_and(|at| now.saturating_duration_since(at) < LEAD_AFTER);
                held.space = true;
                held.leads = Some(since + LEAD_AFTER + if types { LEAD_LATER } else { Duration::ZERO } - HEARS);
            }
            Key::Next | Key::Mod => return self.chooses(key, now),
            // (done as it lifts)
            Key::Go | Key::Word(_) => {}
            _ => out.push(key),
        }
        self.held = Some(held);
    }

    /// Call while the keyboard is up: delete repeats while it is held, and the letter above
    /// the finger goes when its moment is over. Returns keys to apply, and whether the
    /// keyboard needs to be drawn again.
    pub fn tick(&mut self) -> (Vec<Key>, bool) {
        self.tick_at(Instant::now())
    }

    /// `tick` as at `now`: an application's tests drive a held key with it, with no sleep.
    pub fn tick_at(&mut self, now: Instant) -> (Vec<Key>, bool) {
        let mut redraw = false;
        if self.choose.as_ref().is_some_and(|m| m.forgotten(now)) {
            self.menu_goes();
            redraw = true;
        }
        if let Some(menu) = self.choose.as_mut() {
            redraw |= menu.tick(now);
            if menu.menu.gone() {
                self.menu_goes();
                self.pressed = None;
                redraw = true;
            }
        }
        if self.emoji_open() {
            let (out, again) = self.emoji.tick_at(now);
            return (out, again || redraw);
        }
        let mut out = Vec::new();
        // (one that nobody has ever sent anywhere stands there from the beginning, seen or not: it wakes when somebody writes)
        if self.in_view() && self.sunk.target < 0.5 && (self.shown_once || self.told.borrow().is_some()) {
            self.wakes_row();
        }
        let (drawn, on_word) = (self.keys_are_drawn(), self.held.is_some_and(|h| matches!(h.key, Some(Key::Word(_)))));
        let down = self.word_down();
        if let Some(row) = self.row.as_mut() {
            if let Some((before, after)) = self.told.borrow().as_ref() {
                row.sees(before, *after, now);
            }
            redraw |= row.tick(self.typeface.get_or_init(Typography::load), now, drawn, on_word, down);
        }
        // (what the glass says is newer than what the application has told: that may still be busy with a picture. A finger that has lifted holds nothing any more, though the word of it is on its way)
        let glass = glass::finger();
        let until = glass.filter(|g| !g.0).map_or(now, |g| g.1.min(now));
        if let Some(held) = self.held.as_mut() {
            // (and one that came down since is another one: it has not stayed yet)
            if let (Some(at), Some((true, since))) = (held.repeat, glass) {
                held.repeat = Some(at.max(since + REPEAT_AFTER));
            }
            // letters at first, then whole words: each repeat is one or the other, by when it falls
            while let Some(at) = held.repeat.filter(|at| *at <= until) {
                let words = held.words.is_some_and(|from| at >= from);
                out.push(if words { Key::BackWord } else { Key::Back });
                held.repeat = Some(at + if words { WORD_EVERY } else { REPEAT_EVERY });
            }
        }
        if self.held.is_some_and(|h| glass.is_some_and(|(down, at)| !down && now >= at.max(h.told) + LOST)) {
            self.cancel();
            redraw = true;
        }
        // a letter that is held offers others
        if let Some(Key::Char(c)) = self.held.filter(|h| self.offers.is_none() && !self.exact && !self.address && !h.gone && now >= h.came + offers::HOLDS && glass.is_none_or(|g| g.0)).and_then(|h| h.key) {
            let key = self.all(self.page).into_iter().find(|k| k.0 == Key::Char(c));
            self.offers = key.and_then(|(_, x, y, w, _)| offers::Offers::of(c, (x, y, w)));
            if self.offers.is_some() {
                fp::feel::haptic("tick");
                redraw = true;
            }
        }
        if self.held.is_none() && self.shown.is_some_and(|(_, until)| until.is_none_or(|at| at <= now)) {
            self.shown = None;
            redraw = true;
        }
        // a held space bar: from here on the finger leads the caret, once it is sure that there still is one
        if let Some(held) = self.held.as_mut().filter(|h| h.leads.is_some_and(|at| at <= now)) {
            // (it rests there only since it came down, by the glass. One that lifted meanwhile was a tap, and another one that came down since has not rested yet)
            let rests = glass.is_none_or(|(down, at)| down && now >= at + LEAD_AFTER - HEARS);
            if !rests {
                held.leads = glass.filter(|g| g.0).map(|g| g.1 + LEAD_AFTER - HEARS);
            } else if held.sure {
                (held.leads, held.from, held.since) = (None, held.last, Some(now));
                self.led = Some((0.0, 0.0));
                self.way = vec![(now, (0.0, 0.0))];
                redraw = true;
            } else {
                (held.leads, held.sure) = (Some(now + HEARS), true);
            }
        }
        // (and one that has lifted leads it no more, as soon as the application knows where it stays)
        if self.lifts > 0 {
            self.lifts -= 1;
            self.led = self.led.filter(|_| self.lifts > 0);
            redraw = true;
        }
        let bare = if self.led.is_some() { 1.0 } else { 0.0 };
        if self.bare.target != bare && fp::look().is("reduce", "on") {
            self.bare.set(bare);
            redraw = true;
        }
        self.bare.aim_at(bare, now);
        redraw |= self.bare.moving();
        self.bare.advance(now, &BARES, 0.01);
        (out, redraw)
    }

    /// The place of the word over the keys a finger is on.
    fn word_down(&self) -> Option<u8> {
        match self.pressed { Some(Key::Word(n)) if n < 3 => Some(n), _ => None }
    }
    /// It is seen pressed: a finger is on it, or was a moment ago.
    fn is_down(&self, key: Key) -> bool {
        self.pressed == Some(key) || self.shown.is_some_and(|s| s.0 == key)
    }

    /// The globe and the small keyboard, `drop` below their place; `bare` of them has gone, as of the letters.
    fn draw_signs(&self, c: &mut Canvas, drop: f32, tones: &Tray, bare: f32) {
        for (key, ..) in signs() {
            sign_of(key).lay(c, [0.0, fp::px(drop) as f32], 1.0, crate::mix(tones.tone, tones.ink, 1.0 - bare) | 0xFF00_0000);
        }
    }

    /// Shift is touched. The arrow is filled, or only its line, in the very next picture. (28 December 2026, the owner: "it should just become active filled or just border, don't have a scale in on the fill". Until then it filled from its middle
    /// and swung.)
    fn turns_shift(&mut self, now: Instant) {
        let soon = self.shifted.is_some_and(|at| now.saturating_duration_since(at) <= DOUBLE_SHIFT);
        self.shift = self.shift.touched(soon);
        // (a third touch is a new one)
        self.shifted = (!soon).then_some(now);
        self.auto_shift = false;
    }

    fn face(&self) -> Face {
        Face(self.page, self.shift, self.pressed, self.shown.map(|s| s.0), [self.bare.value, self.sunk.value, self.choose.as_ref().map_or(0.0, |m| m.menu.far())], self.row.as_ref().map_or(0, |r| r.turn), [self.offers.as_ref().map(|o| o.at), self.choose.as_ref().and_then(|m| m.menu.at()).or(self.uncovers.get().then_some(usize::MAX))])
    }
    /// It looks as it did in its last picture: an application need not make another one of it. (A finger that rests on a key is told of a hundred times a second, and nothing of it is to be seen. One that
    /// draws each time has soon more to draw than time, and the key stays pressed long after the finger has gone.)
    ///
    /// While the space bar leads the caret nothing of the keys changes, but the caret goes with the finger: that is another picture as well, until one has been made. (Notes took it for none, and there the caret stood still however far the finger went: the
    /// owner, 28 December. `keys_are_drawn` is for a page that turns its field in every pass of its loop, and asks only whether to draw the keys.)
    pub fn is_drawn(&self) -> bool {
        self.keys_are_drawn() && self.led == self.heard.get()
    }
    pub fn keys_are_drawn(&self) -> bool {
        !self.emoji_open() && self.drawn.get() == Some(self.face())
    }

    /// The finger was taken away with no lift (Home's gesture, the screen lost the front): the
    /// key under it is let go and writes nothing, and a held delete stops.
    pub fn cancel(&mut self) {
        self.emoji.cancel_touch();
        self.held = None;
        self.menu_goes();
        self.offers = None;
        self.pressed = None;
        self.shown = None;
        (self.led, self.lifts) = (None, 0);
        self.way.clear();
    }

    /// When `tick` next has something to do, if it has.
    pub fn next_tick(&self) -> Option<Instant> {
        let menu = self.choose.as_ref().map(|m| m.next());
        if self.emoji_open() { return self.emoji.next_tick().into_iter().chain(menu).min(); }
        let repeat = self.held.and_then(|h| h.repeat);
        let linger = self.shown.filter(|_| self.held.is_none()).map(|(_, until)| until.unwrap_or_else(Instant::now));
        let glass = glass::finger().filter(|g| !g.0);
        let repeat = repeat.filter(|at| glass.is_none_or(|g| *at <= g.1));
        let lost = self.held.zip(glass).map(|(h, g)| g.1.max(h.told) + LOST);
        let holds = self.held.filter(|h| self.offers.is_none() && !self.exact && !self.address && !h.gone && matches!(h.key, Some(Key::Char(c)) if !tongue::now().offers(c).is_empty())).map(|h| h.came + offers::HOLDS);
        let leads = self.held.and_then(|h| h.leads).or((self.lifts > 0).then(Instant::now));
        let bare = (self.bare.moving() || (self.bare.target > 0.5) != self.led.is_some()).then(|| Instant::now() + crate::frame::due().max(Duration::from_millis(2)));
        let words = self.row.as_ref().and_then(|r| r.next(self.keys_are_drawn(), self.word_down()));
        [repeat, linger, leads, holds, bare, lost, words, menu].into_iter().flatten().min()
    }

    /// Apply a key to the text. Returns false for a key that changed nothing.
    pub fn press(&mut self, key: Key, text: &mut String, max: usize) -> bool {
        self.press_at(key, text, max, Instant::now())
    }

    /// Edit just the prefix before the caret, reserving room for the unchanged suffix.
    /// This keeps the existing word delete, emoji and double-space rules in one place.
    pub fn press_with_caret(&mut self, key: Key, text: &mut String, caret: &mut usize, max: usize) -> bool {
        *caret = crate::boundary::place(text, *caret);
        let suffix = text.split_off(*caret);
        let changed = self.press(key, text, max.saturating_sub(suffix.len()));
        *caret = text.len();
        text.push_str(&suffix);
        changed
    }

    fn press_at(&mut self, key: Key, text: &mut String, max: usize, now: Instant) -> bool {
        if self.emoji_search_input(key) {
            return true;
        }
        let was = text.len();
        let did = self.writes(key, text, max, now);
        if let Some(row) = self.row.as_mut().filter(|_| !matches!(key, Key::Shift | Key::Page(_) | Key::Next | Key::Mod | Key::Go)) {
            row.pressed(key, was, text, now);
            *self.told.borrow_mut() = None;
        }
        did
    }

    fn writes(&mut self, key: Key, text: &mut String, max: usize, now: Instant) -> bool {
        self.wakes_row();
        // (only a space right after a space ends a sentence)
        let last_space = if key == Key::Space { self.last_space.take() } else { None };
        if !matches!(key, Key::Shift | Key::Page(_)) {
            self.last_space = None;
        }
        // a capital the keyboard chose goes with the full stop that brought it
        if matches!(key, Key::Back | Key::BackWord) && std::mem::take(&mut self.auto_shift) {
            self.shift = Shift::Off;
        }
        let spaced = self.row.as_mut().is_some_and(|r| std::mem::take(&mut r.spaced));
        match key {
            Key::Word(SETTLES) => {
                let Some(row) = self.row.as_mut() else { return false };
                let did = row.settles(text, max + 1);
                row.sent(text);
                return did;
            }
            Key::Word(n) => {
                let Some(row) = self.row.as_mut() else { return false };
                if !row.writes(n, text, max) {
                    return false;
                }
                row.spaced = true;
                self.shift = self.shift.wrote();
                self.auto_shift = false;
            }
            Key::Char(c) => {
                if text.len() + c.len_utf8() > max {
                    return false;
                }
                if row::ends(c) {
                    if let Some(row) = self.row.as_mut() {
                        // (the space came with a word that was tapped: a full stop goes before it)
                        if spaced && text.ends_with(' ') && c != '"' {
                            text.pop();
                        } else if row.settles(text, max) || !text.ends_with(' ') {
                            row.wrote(text);
                        }
                    }
                }
                let upper = self.page == Page::Letters && self.shift != Shift::Off;
                text.push(if upper { tongue::capital(c) } else { c });
                if self.page == Page::Letters { self.shift = self.shift.wrote(); }
                self.auto_shift = false;
            }
            Key::Space => {
                if text.len() >= max {
                    return false;
                }
                // (a word that was tapped has brought its space already)
                if spaced && text.ends_with(' ') {
                    self.last_space = Some(now);
                    return true;
                }
                if let Some(row) = self.row.as_mut() {
                    row.settles(text, max);
                    row.wrote(text);
                }
                // (codes, passwords and addresses are taken as typed)
                let sentences = !self.exact && !self.address;
                if sentences && last_space.is_some_and(|at| now.saturating_duration_since(at) <= DOUBLE_SPACE) && end_sentence(text) {
                    self.shift = Shift::Once;
                    self.auto_shift = true;
                } else {
                    text.push(' ');
                    self.last_space = Some(now);
                }
            }
            Key::Typed(c) => {
                if text.len() + c.len_utf8() > max {
                    return false;
                }
                text.push(c);
                // the sentence has begun on the hardware keyboard, in its own case: the capital
                // the full stop asked for is no longer owed to the next tap
                if c.is_alphanumeric() && std::mem::take(&mut self.auto_shift) {
                    self.shift = Shift::Off;
                }
            }
            Key::Emoji(value) => {
                if !self.emoji_allowed() || text.len() + value.len() > max ||
                    crate::emoji::prefix(value).is_none_or(|(size, _)| size != value.len()) { return false; }
                text.push_str(value);
                self.emoji.remember(value);
            }
            Key::Back if self.row.as_mut().is_some_and(|r| r.brings_back(text)) => {}
            // One logical character, whether or not emoji may be typed here:
            // what may be entered and what one Backspace takes are separate.
            Key::Back => return crate::boundary::pop(text),
            Key::BackWord => return delete_word(text),
            Key::Go | Key::Next | Key::Mod => return false,
            Key::Shift => {
                self.turns_shift(now);
            }
            Key::Page(Page::Emoji) => {
                if !self.emoji_allowed() { return false; }
                self.page = Page::Emoji;
                self.emoji.open();
            }
            Key::Page(p) => self.page = p,
        }
        true
    }

    pub fn draw(&self, c: &mut Canvas, _fonts: &Fonts) { self.draw_with_appearance(c, false, false, true); }
    /// (9 Dec) Home's search, in Studio: the keyboard on its grey tray (#C8C8C8, keys #F0F0F0), as the
    /// design draws it there (owner-keyboard); everywhere else the light tray (owner-rename, the agent).
    pub fn draw_grey(&self, c: &mut Canvas, _fonts: &Fonts) { self.draw_with_appearance(c, false, true, true); }
    /// Under the agent's screen the keyboard takes the agent's appearance.
    pub fn draw_dark(&self, c: &mut Canvas, _fonts: &Fonts) { self.draw_with_appearance(c, true, false, true); }
    /// The same without the letter that stands large over a pressed key: for a page that has something right above the keys
    /// (a field) and draws that letter over it, last of all, with `draw_letter`.
    pub fn draw_dark_keys(&self, c: &mut Canvas) { self.draw_with_appearance(c, true, false, false); }
    /// The letter over the pressed key alone (25 Dec: a field above the keys cut it off).
    pub fn draw_letter(&self, c: &mut Canvas, dark: bool) {
        self.draw_menu(c, dark);
        let Some((key @ Key::Char(ch), _)) = self.shown else { return };
        let upper = self.page == Page::Letters && self.shift != Shift::Off;
        let more = self.offers.as_ref();
        let all = self.all(if self.page == Page::Emoji { Page::Letters } else { self.page });
        let Some(&(_, x, y, w, _)) = all.iter().find(|k| k.0 == key) else { return };
        let fonts = self.typeface.get_or_init(Typography::load);
        let drop = fp::snap(self.drop());
        let shift = c.shift_by(fp::px(drop));
        let text = if upper { tongue::capital(ch).to_string() } else { ch.to_string() };
        let over = |c: &mut Canvas, tones: &Tray| match more {
            Some(more) => more.draw(c, fonts, drop, upper, tones),
            None => head_over(c, fonts, x, y + drop, w, &text, tones),
        };
        if c.is_dark() && !dark {
            c.as_it_is(|c| over(c, tray(true)));
        } else {
            over(c, tray(dark));
        }
        c.set_shift_y(shift);
    }
    /// What one of the signs has opened, over everything else.
    fn draw_menu(&self, c: &mut Canvas, dark: bool) {
        let Some(menu) = self.choose.as_ref() else { return };
        let (f, down) = (self.typeface.get_or_init(Typography::load), fp::snap(self.drop()));
        let shift = c.shift_by(fp::px(down));
        let night = c.is_dark();
        // (its sign stands on it as it always does: at its place, in all of its ink)
        let draw = |c: &mut Canvas| {
            let (tones, down) = (choose::tones(dark || night), fp::px(down));
            menu.menu.draw(c, f, down, &tones);
            sign_of(menu.of).lay(c, [0.0, down as f32], 1.0, tones.ink);
        };
        if night && !dark { c.as_it_is(draw) } else { draw(c) }
        c.set_shift_y(shift);
    }
    fn draw_with_appearance(&self, c: &mut Canvas, opposite: bool, grey: bool, letter: bool) {
        self.uncovers.set(false);
        self.drawn.set(Some(self.face()));
        self.heard.set(self.led);
        // The keyboard is a part: every tone of it is the boxes' dress (`ctx()` in the
        // reference), the tray their recess. (Its tray was the ground's recess, which under a
        // chosen dark dress is the tone of the letter keys: the keys vanished into it.) Under the
        // agent's screen all of it is the agent's dress.
        let look = fp::look();
        // (8 Dec) in Studio the keyboard is the same light tray everywhere, under the agent's black
        // screen too (faceplate owner-agent-typing): #E8E8E8, white letters, flat function keys,
        // the key that sends near black
        // (9 Dec, the owner: "some screens have the updated keyboard, other search bars don't") the
        // phone's keyboard is the iPhone's in every app, whatever look an app has read
        let studio = look.settings.studio() || crate::faceplate::look::on_phone();
        // (9 Dec) under the agent's black screen the light tray (#E8E8E8, white keys); on a white page the
        // grey one (#C8C8C8, keys in the tiles' #F0F0F0, function keys #D4D4D4): both as the design draws them
        // (owner-agent-typing, owner-keyboard)
        let _ = grey; // (the grey tray and the light one are the same in Studio)
        // (the dark keyboard: asked for, `draw_dark`, under the agent's screen)
        let asked_dark = opposite;
        let opposite = opposite && !studio;
        let (ground, boxes) = if opposite { (&look.opposite_part, &look.opposite_part) } else { (&look.boxes, &look.boxes) };
        // (on a page in the dark it is the dark one, whoever drew that page, and its tones are what they say)
        if studio && c.is_dark() {
            c.as_it_is(|c| self.draw_on(c, letter, Some(true), ground, boxes));
        } else {
            self.draw_on(c, letter, studio.then_some(asked_dark), ground, boxes);
        }
        if letter {
            self.draw_menu(c, asked_dark);
        }
    }
    /// `dark`: the phone's own, by day or in the dark. None: in the look `boxes` say.
    fn draw_on(&self, c: &mut Canvas, letter: bool, dark: Option<bool>, ground: &fp::themes::Roles, boxes: &fp::themes::Roles) {
        let (studio, night) = (dark.is_some(), dark == Some(true));
        // (the emoji have their fields on the tray, whatever the keys are)
        let tray = dark.map(|night| if self.emoji_open() { if night { &DARK } else { &LIGHT } } else { tray(night) });
        // (what one of the signs has opened stands over it)
        let far = self.choose.as_ref().map_or(0.0, |m| m.menu.far());
        let back = tray.filter(|_| far > 0.0).map(|t| t.back(far, night));
        let tray = back.as_ref().or(tray);
        let tones = tray.unwrap_or(&LIGHT);
        #[cfg(all(target_os = "macos", violet_mac_host))]
        mac_synth::record_draw(self.page, self.address, self.shift, self.emoji_allowed());
        let fonts = self.typeface.get_or_init(Typography::load);
        // on its way up or down on whole device pixels, its letters moved with their keys pixel
        // for pixel (diag-look: they stepped a logical pixel at a time against them)
        let drop = fp::snap(self.drop());
        let shift = c.shift_by(fp::px(drop));
        // (its two top corners round, Faceplate c4a31a6, the owner: "rounded corners at the top edge instead of just a straight hard edge")
        let top = TOP + fp::px(drop);
        if let Some(tray) = tray {
            tray.draw(c, top);
        } else {
            c.round_rect(Rect::new(0, top, W as i32, top + 2 * TRAY_CORNER), TRAY_CORNER as f32, ground.recess);
            c.fill(Rect::new(0, top + TRAY_CORNER, W as i32, c.bounds().y1), ground.recess);
        }
        // (what the card of one of the signs hides goes with its coming: `Menu::spares`)
        let spares = |place: [f32; 4]| self.choose.as_ref().filter(|_| studio && far > 0.0).map_or(1.0, |m| m.menu.spares(place));
        if self.emoji_open() {
            let (ink, field, pressed, muted) = if studio { (tones.ink, tones.key, tones.pressed, if night { 0xffb8b8b8 } else { 0xff707070 }) }
                else { (boxes.ink_1, boxes.key, boxes.key_pressed, boxes.ink_2) };
            self.emoji.draw(c, fonts, drop, [ink, field, pressed, muted, tones.tone], &spares);
            self.draw_signs(c, drop, tones, 0.0);
            c.set_shift_y(shift);
            return;
        }
        let upper = self.page == Page::Letters && self.shift != Shift::Off;
        let page = if self.page == Page::Emoji { Page::Letters } else { self.page };
        let all = self.all(page);
        let board = board();
        let bare = self.bare.value.clamp(0.0, 1.0);
        self.draw_signs(c, drop, tones, bare);
        if let Some(row) = self.row.as_ref().filter(|_| studio) {
            let down = (0..3).find(|n| self.is_down(Key::Word(*n)));
            row.draw(c, fonts, tray_top() + drop, (tones.tone, if board.black { floats(night)[1] } else { tones.key }), tones.ink, down, &|place| (1.0 - bare) * spares(place));
        }
        for &(key, x, y, w, h) in all.iter().filter(|k| !is_sign(k.0)) {
            let stays = spares([x, y, w, h]);
            if stays < 0.004 {
                continue;
            }
            let y = y + drop;
            let down = self.is_down(key);
            // (9 Dec) in Studio shift stays a white key when on, its arrow filled (the iPhone's)
            // (and the key at the foot is as the others are where it only ends the line)
            let acts = self.action.is_some_and(|a| !a.eq_ignore_ascii_case("return"));
            let strong = key == Key::Go && (acts || !studio) || (key == Key::Shift && self.shift != Shift::Off && !studio);
            let function = !matches!(key, Key::Char(_) | Key::Space);
            let bg = if studio {
                match (strong, down) {
                    (true, false) => tones.acts.0,
                    (true, true) => tones.acts_pressed,
                    (false, true) if is_letter(key) => tones.under.0,
                    (false, true) => tones.pressed,
                    (false, false) => tones.key,
                }
            } else {
                match (strong, function, down) {
                    (true, _, true) => ground.strong_pressed,
                    (true, _, _) => ground.strong,
                    // shift, delete and the layer key have their own tone (Round 22, key-quiet),
                    // `level` pressed
                    (_, true, true) => boxes.level,
                    (_, _, true) => boxes.key_pressed,
                    (_, true, _) => boxes.key_quiet,
                    _ => boxes.key,
                }
            };
            // (while the space bar leads the caret all of them are one, the one under the finger and the one at the foot too, and hardly stand off the tray)
            let bg = if studio && bare > 0.0 { crate::mix(crate::mix(bg, tones.key, bare), tones.tone, BARE_PALER * bare) | 0xFF00_0000 } else { bg };
            let bg = if stays < 1.0 { crate::mix(tones.tone, bg, stays) | 0xFF00_0000 } else { bg };
            // (letters with no box round them, and shift and delete beside them)
            let open = board.open && (is_letter(key) || matches!(key, Key::Shift | Key::Back));
            let ink = if studio { if strong { tones.acts.1 } else if down && is_letter(key) { crate::mix(tones.under.0, tones.letter, tones.under.2) | 0xFF00_0000 } else if board.open && open { tones.ink } else { tones.letter } } else if strong { ground.on_strong } else if function && down { boxes.on_level } else { boxes.ink_1 };
            // a pressed key is drawn a little smaller and is still the same target
            let k = if down && !studio { 0.94 } else { 1.0 }; // (Studio: no shrink, the callout says it)
            let place = fp::bounds(x + w * (1.0 - k) / 2.0, y + h * (1.0 - k) / 2.0, w * k, h * k);
            if open && !down {
            } else if studio && down && is_letter(key) {
                // (a hair of light along its edge)
                c.soft_rect(place, board.corner * fp::SCALE, tones.under.1);
                c.soft_rect(place.inset(1), board.corner * fp::SCALE - 1.0, bg);
            } else if studio { c.soft_rect(place, board.corner * fp::SCALE, bg) } else { c.round_rect(place, ik::CORNER * fp::SCALE, bg) }
            // (while the space bar leads the caret the keys are bare)
            // (a picture goes by its opacity)
            let ink = match key {
                Key::Page(Page::Emoji) if bare <= 0.0 && far > 0.0 => ink & 0xff_ffff | (((1.0 - 0.45 * far) * stays * 253.0) as u32).max(1) << 24,
                _ if bare <= 0.0 && stays < 1.0 => crate::mix(tones.tone, ink, stays) | 0xFF00_0000,
                _ if bare <= 0.0 => ink,
                Key::Page(Page::Emoji) if bare >= 0.98 => continue,
                Key::Page(Page::Emoji) => ink & 0xff_ffff | (((1.0 - bare) * 253.0) as u32).max(1) << 24,
                _ => crate::mix(ink, bg, bare) | 0xFF00_0000,
            };
            let (mx, my) = (x + w / 2.0, y + h / 2.0);
            if studio && matches!(key, Key::Shift | Key::Back) {
                if key == Key::Shift {
                    shift_glyph(c, mx, my, self.shift, ink);
                } else {
                    delete_glyph(c, mx, my, ink);
                }
                continue;
            }
            let symbol = match key { Key::Shift => Some("arrow-up"), Key::Back => Some("arrow-left"), _ => None };
            if let Some(name) = symbol {
                fp::icon(c, name, mx - size::ICON_SM / 2.0, my - size::ICON_SM / 2.0, size::ICON_SM, ink);
                continue;
            }
            // (a letter is written into a small buffer: the keyboard is drawn at every frame it
            // rises or falls, and a string a key was thirty allocations a frame, perf-12)
            let mut one = [0u8; 4];
            let go;
            let label: &str = match key {
                Key::Char(ch) if upper => tongue::capital(ch).encode_utf8(&mut one),
                Key::Char(ch) => ch.encode_utf8(&mut one),
                Key::Page(Page::Letters) => "abc",
                Key::Page(Page::Numbers) => "123",
                Key::Page(Page::Symbols) => "#+=",
                Key::Page(Page::Emoji) => "😊",
                Key::Go => {
                    go = self.action.unwrap_or("return").to_ascii_lowercase();
                    &go
                }
                _ => continue,
            };
            // a letter stands in the middle of its key by its body, not by its line: 1 px up
            let (style, lift) = if studio { (fp::Style { mono: false, size: if key == Key::Page(Page::Emoji) { FACE } else if function { WORD } else { LETTER }, line: 24.0, weight: 400, tracking_em: 0.0, uppercase: false }, if function { 0.0 } else { 2.0 }) } // (letters' line box 5.25 under the key's top, as owner-wifi-password measures)
                else if function { (fp::t().caption.into(), 0.0) } else { (fp::t().heading.into(), grid::SEAM_TIGHT / 2.0) };
            fonts.label_mid(c, style, label, x, x + w, my - style.line / 2.0 - lift, ink);
        }
        // the letter under the finger, shown above it: the finger hides the key it is on
        if let Some((key, _)) = self.shown.filter(|s| letter && is_letter(s.0)) {
            if studio {
                if let Some(more) = &self.offers {
                    more.draw(c, fonts, drop, upper, tones);
                } else if let (Some(&(_, x, y, w, _)), Key::Char(ch)) = (all.iter().find(|k| k.0 == key), key) {
                    let text = if upper { tongue::capital(ch).to_string() } else { ch.to_string() };
                    head_over(c, fonts, x, y + drop, w, &text, tones);
                }
                c.set_shift_y(shift);
                return;
            }
            if let Some(&(_, x, y, w, _)) = all.iter().find(|k| k.0 == key) {
                let (pw, ph) = (board.key_h, size::TARGET + grid::SEAM);
                let px = (x + w / 2.0 - pw / 2.0).clamp(SIDE, device::HANDSET.width - pw - SIDE);
                let py = y + drop - board.gap - ph;
                c.round_rect(fp::bounds(px, py, pw, ph), board.corner * fp::SCALE, ground.strong);
                if let Key::Char(ch) = key {
                    let text = if upper { tongue::capital(ch).to_string() } else { ch.to_string() };
                    fonts.label_mid(c, fp::t().title, &text, px, px + pw, py + (ph - fp::t().title.line) / 2.0, ground.on_strong);
                }
            }
        }
        c.set_shift_y(shift);
    }
}

/// The iPhone's shift: an arrow in a box of 24, its line 1.5 thick (faceplate keyboard.js `.ig`): its line alone, or all of it full where shift is on, and where it is locked with a short line under it. Line and filling are one shape, worked
/// out by how far each dot is from the arrow's edge: full it ends where the line ended, and no line, no seam and no corner is to be seen in it (25 December).
fn shift_glyph(c: &mut Canvas, mx: f32, my: f32, shift: Shift, ink: crate::canvas::Color) {
    /// Half its line; and of the one under it, how long half of that is, and how far down.
    const HALF: f32 = 0.75;
    const UNDER: (f32, f32, f32) = (1.0, 3.75, 8.0);
    // (with the line under it, it stands a little higher, and its stem is shorter: all of it is as high as before)
    let (up, stem) = if shift == Shift::Locked { (1.0, 4.0) } else { (0.0, 8.0) };
    let arrow = [(0.0, -8.5 - up), (8.5, -up), (4.0, -up), (4.0, stem), (-4.0, stem), (-4.0, -up), (-8.5, -up)];
    let s = fp::SCALE;
    // how far (x, y) is outside the arrow; less than nothing: inside it
    let edge = |x: f32, y: f32| {
        let (mut near, mut inside) = (f32::MAX, false);
        for i in 0..arrow.len() {
            let ((ax, ay), (bx, by)) = (arrow[i], arrow[(i + 1) % arrow.len()]);
            let (dx, dy) = (bx - ax, by - ay);
            let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            near = near.min((x - ax - t * dx).powi(2) + (y - ay - t * dy).powi(2));
            if (ay > y) != (by > y) && x < (bx - ax) * (y - ay) / (by - ay) + ax {
                inside = !inside;
            }
        }
        if inside { -near.sqrt() } else { near.sqrt() }
    };
    let reach = (11.0 * s) as i32;
    let (cx, cy) = ((mx * s).round() as i32, (my * s).round() as i32);
    let mut row = vec![0u8; 2 * reach as usize];
    for dy in -reach..reach {
        for (i, v) in row.iter_mut().enumerate() {
            let (x, y) = (((i as i32 - reach) as f32 + 0.5) / s, (dy as f32 + 0.5) / s);
            let out = edge(x, y);
            let mut within = HALF - if shift == Shift::Off { out.abs() } else { out };
            if shift == Shift::Locked {
                within = within.max(UNDER.0 - (x.abs() - UNDER.1).max(0.0).hypot(y - UNDER.2));
            }
            *v = ((0.5 + within * s).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        }
        c.blend_row(cx - reach, cy + dy, &row, ink);
    }
}

/// The iPhone's delete: the tag pointing left with its cross.
fn delete_glyph(c: &mut Canvas, mx: f32, my: f32, ink: crate::canvas::Color) {
    let s = fp::SCALE;
    // (the middle of the tag, from its tip to its end, is the middle of the key)
    let p = |x: f32, y: f32| ((mx + (x - 11.75)) * s, (my + (y - 12.0)) * s);
    let tag = [p(8.5, 5.0), p(19.5, 5.0), p(21.0, 6.5), p(21.0, 17.5), p(19.5, 19.0), p(8.5, 19.0), p(2.5, 12.0)];
    for i in 0..tag.len() {
        let (a, b) = (tag[i], tag[(i + 1) % tag.len()]);
        c.line(a.0, a.1, b.0, b.1, 1.5 * s, ink);
    }
    for (a, b) in [(p(11.0, 9.2), p(16.6, 14.8)), (p(16.6, 9.2), p(11.0, 14.8))] {
        c.line(a.0, a.1, b.0, b.1, 1.5 * s, ink);
    }
}

/// How much darker each pixel round the head is (of 65536), from its left upper corner less `SOFT` on; as wide, and so many rows. It is always the same, so it is worked out once.
struct Height {
    out: i32,
    wide: usize,
    by: Vec<u16>,
}
fn height_seen() -> std::rc::Rc<Height> {
    thread_local!(static ONCE: OnceCell<std::rc::Rc<Height>> = const { OnceCell::new() });
    ONCE.with(|h| h.get_or_init(|| {
        let (w, h, out) = (HEAD.0 * fp::SCALE, HEAD.1 * fp::SCALE, (SOFT * fp::SCALE).ceil() as i32);
        let (wide, high, bend) = (w as i32 + 2 * out, h as i32 + 2 * out, HEAD_BEND * fp::SCALE);
        let by = (0..high).flat_map(|y| (0..wide).map(move |x| (x, y))).map(|(x, y)| {
            let (dx, dy) = ((x - out) as f32 + 0.5 - w / 2.0, (y - out) as f32 + 0.5 - h / 2.0);
            let (u, v) = (dx.abs() - w / 2.0 + bend, dy.abs() - h / 2.0 + bend);
            let far = if u > 0.0 && v > 0.0 { crate::corner::outside(u, v, bend, HEAD_CURVE) } else { u.max(v) - bend };
            // (what it covers itself is nobody's to darken)
            if far < -0.5 {
                return 0;
            }
            let there = (1.0 - far.max(0.0) / (SOFT * fp::SCALE)).max(0.0).powf(1.3);
            ((HEIGHT_SEEN + HEIGHT_BELOW * (dy / (h / 2.0)).clamp(-1.0, 1.0)) * there * 65_536.0) as u16
        }).collect();
        std::rc::Rc::new(Height { out, wide: wide as usize, by })
    }).clone())
}
/// Which of sixteen pixels takes the next tone first.
const SPREAD: [[u32; 4]; 4] = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]];
/// The letter over its key, whose box this is.
#[allow(clippy::too_many_arguments)]
fn head_over(c: &mut Canvas, fonts: &Typography, kx: f32, ky: f32, kw: f32, text: &str, tones: &Tray) {
    let (w, h) = HEAD;
    let (x, y) = (fp::snap((kx + kw / 2.0 - w / 2.0).clamp(0.0, device::HANDSET.width - w)), fp::snap(ky - OVER - h));
    head_in(c, fp::bounds(x, y, w, h), HEAD_BEND * fp::SCALE / crate::corner::stretch(HEAD_CURVE), HEAD_CURVE, tones);
    let style = fp::Style { mono: false, size: HEAD_LETTER, line: 40.0, weight: 400, tracking_em: 0.0, uppercase: false };
    // (its line stands where it stands, whatever the letter: 32 under the top of its box)
    fonts.label_mid(c, style, text, x, x + w, y + h - HEAD_LINE - 32.0, tones.letter);
}

/// A head by itself, as high as `HEAD` and at least as wide, and what is round it a little darker.
fn head_in(c: &mut Canvas, head: Rect, corner: f32, curve: f32, tones: &Tray) {
    let (seen, clip) = (height_seen(), c.clip());
    let (x0, y0) = (head.x0 - seen.out, head.y0 + c.shift_y() - seen.out);
    // (where one is wider the middle of what is known of a narrow one is as much longer)
    let (half, more) = (seen.wide / 2, (head.width() as usize + 2 * seen.out as usize).saturating_sub(seen.wide));
    let (from, to) = (clip.x0.max(x0), clip.x1.min(x0 + (seen.wide + more) as i32));
    if from >= to {
        return;
    }
    for (n, row) in seen.by.chunks_exact(seen.wide).enumerate() {
        let y = y0 + n as i32;
        if !(clip.y0..clip.y1).contains(&y) {
            continue;
        }
        // (it is nine tones on forty-six pixels: what is left over of a tone goes to one more or fewer of the pixels, or one would see where each begins)
        let spread = &SPREAD[(y & 3) as usize];
        let at = y as usize * c.w;
        for (x, p) in (from..).zip(&mut c.px[at + from as usize..at + to as usize]) {
            let k = (x - x0) as usize;
            let by = row[if k < half { k } else { k.saturating_sub(more).max(half) }];
            if by == 0 {
                continue;
            }
            let over = spread[(x & 3) as usize] * 4096 + 2048;
            let less = |shift: u32| { let v = *p >> shift & 255; (v - (v * u32::from(by) + over >> 16)) << shift };
            *p = 0xFF00_0000 | less(16) | less(8) | less(0);
        }
    }
    let [top, tone, edge] = tones.head;
    c.soft_rect_in(head, corner, curve, edge);
    if edge != tone {
        // (it is a little darker where it begins, and has a line of a pixel)
        let (inner, clip, deep) = (head.inset(1), c.clip(), (HEAD_LIGHT * fp::SCALE) as i32);
        let shift = c.shift_y();
        for band in 0..=4 {
            let (a, b) = (inner.y0 + deep * band / 5, if band == 4 { inner.y1 } else { inner.y0 + deep * (band + 1) / 5 });
            c.set_clip(Rect::new(inner.x0, a + shift, inner.x1, b + shift).intersect(clip));
            c.soft_rect_in(inner, corner - 1.0, curve, crate::mix(top, tone, band as f32 / 4.0) | 0xFF00_0000);
        }
        c.set_clip(clip);
    }
}

#[cfg(test)]
mod shift_tests;
#[cfg(test)]
mod way_tests;
#[cfg(test)]
mod tests {
    use super::*;

    /// One for what fingers do and what a key writes, letter by letter: without the words over the keys, which would write another word for a mistake that a test makes on purpose.
    fn plain() -> Keyboard {
        Keyboard::default().without_words()
    }

    fn at(key: Key) -> (i32, i32) {
        let (_, r) = layout(Page::Letters, false, true).into_iter().find(|(k, _)| *k == key).unwrap();
        ((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2)
    }

    /// The space bar held, in a field that has only a caret: the finger goes to `ways` (steps of `CARET_STEP`, from where it set off) at so many ms, where the caret is then, and how
    /// many ticks each was felt as.
    fn scrubs(text: &str, caret: &mut usize, ways: &[(f32, u64)]) -> (Keyboard, Vec<usize>, Vec<usize>) {
        let (x, y) = at(Key::Space);
        let (mut kb, t) = (Keyboard::default(), Instant::now());
        let ms = |n: u64| t + Duration::from_millis(n);
        assert!(kb.touch_with_caret_at(TOUCH_DOWN, x, y, text, caret, t).is_empty());
        for n in [350 - HEARS.as_millis() as u64, 350] {
            kb.tick_at(ms(n));
        }
        assert_eq!(kb.lead(), Some((0.0, 0.0)));
        let (mut stood, mut felt) = (Vec::new(), Vec::new());
        fp::feel::take();
        for &(way, n) in ways {
            // (it sets off from the edge of the place it rested on)
            let dx = if way == 0.0 { 0 } else { fp::px(way * CARET_STEP + RESTS.copysign(ways[0].0)) };
            assert!(kb.touch_with_caret_at(TOUCH_MOVE, x + dx, y, text, caret, ms(n)).is_empty());
            stood.push(*caret);
            // (taken each time: here no time goes by between two)
            felt.push(fp::feel::take().len());
        }
        (kb, stood, felt)
    }

    #[test]
    fn in_a_field_of_ones_own_the_held_space_moves_by_whole_signs_and_ticks_for_each() {
        use crate::faceplate::feel;
        let text = format!("é{}猫", "👨‍👩‍👧‍👦");
        let mut caret = text.len();
        feel::record(true);
        let (_, stood, felt) = scrubs(&text, &mut caret, &[(-1.0, 400), (-2.0, 440), (-3.0, 480), (-4.0, 520), (-3.0, 560), (-2.0, 600)]);
        assert_eq!(stood, [text.len() - 3, 2, 0, 0, 2, text.len() - 3]);
        assert!(stood.iter().all(|&at| text.is_char_boundary(at)));
        assert_eq!(felt, [1, 1, 1, 0, 1, 1], "one for every step there was");
        feel::record(false);
    }

    #[test]
    fn a_quick_finger_leads_twice_as_far_and_the_lift_writes_no_space() {
        let mut caret = 0;
        let (mut kb, stood, _) = scrubs("abcdefghij", &mut caret, &[(1.0, 400), (1.5, 440), (2.0, 480), (3.0, 490), (6.0, 700)]);
        assert_eq!(stood, [1, 1, 2, 4, 7]);
        let (x, y) = at(Key::Space);
        assert!(kb.touch_with_caret_at(TOUCH_UP, x, y, "abcdefghij", &mut caret, Instant::now() + Duration::from_secs(2)).is_empty());
        // and one that is only tapped is a space, and moves nothing
        let mut kb = Keyboard::default();
        let t = Instant::now();
        assert!(kb.touch_with_caret_at(TOUCH_DOWN, x, y, "hello", &mut caret, t).is_empty());
        let before = caret;
        assert_eq!(kb.touch_with_caret_at(TOUCH_UP, x, y, "hello", &mut caret, t + Duration::from_millis(80)), [Key::Space]);
        assert_eq!(caret, before.min(5));
    }

    #[test]
    fn editing_at_a_caret_preserves_the_suffix_and_the_whole_field_limit() {
        let mut kb = Keyboard::default();
        let mut text = String::from("é猫");
        let mut caret = 2;
        assert!(!kb.press_with_caret(Key::Typed('x'), &mut text, &mut caret, 5));
        assert!(kb.press_with_caret(Key::Typed('x'), &mut text, &mut caret, 6));
        assert_eq!((&*text, caret), ("éx猫", 3));
        assert!(kb.press_with_caret(Key::BackWord, &mut text, &mut caret, 6));
        assert_eq!((&*text, caret), ("猫", 0));
        assert!(!kb.press_with_caret(Key::Back, &mut text, &mut caret, 6));
        caret = usize::MAX;
        assert!(kb.press_with_caret(Key::Char('y'), &mut text, &mut caret, 6));
        assert_eq!((&*text, caret), ("猫y", 4));
    }

    #[test]
    fn emoji_page_types_sequences_atomically_and_keeps_search_private() {
        let mut kb = Keyboard::default();
        let (x, y) = at(Key::Page(Page::Emoji));
        assert!(kb.touch(TOUCH_DOWN, x, y, "").is_empty());
        assert!(kb.emoji_open());
        assert!(kb.touch(TOUCH_UP, x, y, "").is_empty());
        let x = fp::px(27.0);
        let y = fp::px(tray_top() + 66.0);
        assert!(kb.touch(TOUCH_DOWN, x, y, "").is_empty());
        let picked = kb.touch(TOUCH_UP, x, y, "");
        assert_eq!(picked, vec![Key::Emoji("😀")]);
        let mut text = String::from("a");
        assert!(!kb.press(picked[0], &mut text, 4));
        assert_eq!(text, "a");
        assert!(kb.press(Key::Emoji("👨‍👩‍👧‍👦"), &mut text, 128));
        assert!(kb.press(Key::Back, &mut text, 128));
        assert_eq!(text, "a");
        let query_y = fp::px(tray_top() + 32.0);
        kb.touch(TOUCH_DOWN, fp::px(30.0), query_y, "a");
        kb.touch(TOUCH_UP, fp::px(30.0), query_y, "a");
        for ch in "heart red".chars() { assert!(kb.emoji_search_input(Key::Typed(ch))); }
        // The new whole-word key must be consumed by the picker, not the draft.
        assert!(kb.press(Key::BackWord, &mut text, 128));
        assert_eq!(text, "a");
        assert!(kb.emoji_search_input(Key::Go));
        let (back_x, back_y) = (fp::px(device::HANDSET.width - SIDE - OWN.side_key / 2.0), fp::px(tray_top() + OWN.over + 3.0 * (OWN.key_h + OWN.row_gap) + OWN.key_h / 2.0));
        assert_eq!(kb.touch(TOUCH_DOWN, back_x, back_y, "a"), vec![Key::Back]);
        let next = kb.next_tick().unwrap();
        assert_eq!(kb.tick_at(next).0, vec![Key::Back]);
        kb.cancel();
        assert_eq!(kb.next_tick(), None);
        assert!(kb.tick_at(next + Duration::from_secs(2)).0.is_empty());
        assert_eq!(text, "a");
        let mut secure = Keyboard::default().without_emoji();
        assert!(!secure.press(Key::Page(Page::Emoji), &mut text, 128));
        assert!(!secure.press(Key::Emoji("😀"), &mut text, 128));
        text = "❤️".to_string();
        assert!(secure.press(Key::Back, &mut text, 128));
        // One logical character goes, even where emoji may not be typed.
        assert_eq!(text, "");
    }

    /// (The owner, 28 December: "Is good: 896 Keyboard: one tone, larger letters and put 897 Keyboard: rounder, closer in the store".) Both stand in the same room, so nothing over the keys moves when one puts on the other.
    #[test]
    fn the_keys_measure_as_the_canvas_says() {
        let _look = fp::look::hold_worn();
        let near = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 0.03 && (a.1 - b.1).abs() < 0.03;
        let own = [(Key::Char('q'), (6.0, 29.985)), (Key::Char('a'), (23.67, 29.985)), (Key::Shift, (6.0, 43.4)), (Key::Char('z'), (59.0, 29.985)), (Key::Back, (310.6, 43.4)), (Key::Page(Page::Numbers), (6.0, 38.82)),
            (Key::Page(Page::Emoji), (50.17, 38.82)), (Key::Space, (94.34, 171.33)), (Key::Go, (271.01, 82.99))];
        let round = [(Key::Char('q'), (6.0, 30.66)), (Key::Char('a'), (23.63, 30.66)), (Key::Shift, (6.0, 42.5)), (Key::Char('z'), (58.89, 30.66)), (Key::Back, (311.5, 42.5)), (Key::Page(Page::Numbers), (6.0, 39.47)),
            (Key::Page(Page::Emoji), (50.07, 39.47)), (Key::Space, (94.15, 171.7)), (Key::Go, (270.45, 83.55))];
        // (the first row begins so far under the tray's top, the last ends so far over the glass's end; from row to row)
        for (looks, want, rows) in [(&[][..], own, [46.5, 63.5, 48.5]), (&[("keyboard", "round")], round, [44.0, 58.0, 50.0])] {
            fp::look::wear(fp::look::settings_from(looks));
            let all = keys(Page::Letters, false, true);
            let of = |key| *all.iter().find(|k| k.0 == key).unwrap();
            let x_of = |key| (of(key).1, of(key).3);
            for (key, want) in want {
                assert!(near(x_of(key), want), "{looks:?} {key:?}: {:?} {want:?}", x_of(key));
            }
            let (top, end) = (of(Key::Char('q')).2, of(Key::Space).2 + of(Key::Space).4);
            assert!(near((top - tray_top(), 800.0 - end), (rows[0], rows[1])) && (of(Key::Char('a')).2 - top - rows[2]).abs() < 0.01, "{looks:?}: {top} {end}");
            // the third row is as far from shift as from delete
            let end = |c| { let (x, w) = x_of(Key::Char(c)); x + w };
            assert!((x_of(Key::Char('z')).0 - end_of(x_of(Key::Shift)) - (x_of(Key::Back).0 - end('m'))).abs() < 0.02);
            // and every touch on it is a key, as on the other
            assert!((0..360).step_by(7).all(|x| (tray_top() as i32 + 1..800).step_by(7).all(|y| nearest(&all, x as f32, y as f32, |_| true).is_some())));
        }
        fp::look::wear(fp::look::Settings::default());
    }
    fn end_of((x, w): (f32, f32)) -> f32 {
        x + w
    }

    /// The owner, 28 December: "I want the keyboard to sit on the background with the edge like exactly as on iOS". The tray is as wide as the glass and goes down to its foot, in every picture of its way; its upper corners are round, and
    /// beside them is the page, whatever that is; no line runs along its edge ("we don't need the glass optic border line, remove that"); nothing of the page is seen through it; and the keys stand out from it. By day, in the dark, and on a page that is only turned dark.
    #[test]
    fn it_stands_on_a_tray_with_round_corners_and_the_page_beside_them() {
        let _look = fp::look::hold_worn();
        fp::look::wear(fp::look::settings_from(fp::look::PHONE_BASE));
        let page = |x: i32, y: i32| 0xFF00_0000 | ((x * 7 + y * 13) as u32 & 255) << 16 | ((x * 3) as u32 & 255) << 8 | (y as u32 * 5 & 255);
        for (dark, tones) in [(false, &LIGHT), (true, &DARK)] {
            let mut kb = Keyboard::with_action("return");
            kb.show();
            for sunk in [0.0, 0.013, 0.25, 0.5, 0.9, 0.999] {
                kb.sunk.set(sunk);
                let mut c = Canvas::new(720, 1600);
                for y in 0..1600 {
                    for x in 0..720 {
                        c.px[(y * 720 + x) as usize] = page(x, y);
                    }
                }
                if dark { kb.draw_dark(&mut c, &Fonts::faceplate()) } else { kb.draw(&mut c, &Fonts::faceplate()) }
                let top = fp::px(kb.top());
                assert_eq!(top, TOP + fp::px(sunk * HEIGHT), "it goes as far as it is high");
                assert!((0..top).all(|y| (0..720).all(|x| c.get(x, y) == page(x, y))), "over it is the page");
                if top + TRAY_CORNER >= 1600 {
                    continue;
                }
                assert!((0..5).all(|x| c.get(x, top + 1) == page(x, top + 1) && c.get(719 - x, top + 1) == page(719 - x, top + 1)), "{dark} {sunk}: and beside its corners");
                assert!((80..640).step_by(7).all(|x| (0..12).all(|n| c.get(x, top + n) == tones.tone)), "one grey from its first row on: no line along its edge");
                // (from where the corners have run out on, nothing is the page's)
                let greys = |x: i32, y: i32| { let p = c.get(x, y); (p >> 16 & 255).abs_diff(p & 255) <= 1 && (p >> 8 & 255).abs_diff(p & 255) <= 1 };
                assert!((top + TRAY_CORNER..1600).all(|y| greys(0, y) && greys(3, y) && c.get(0, y) == tones.tone && c.get(719, y) == tones.tone), "{dark} {sunk}: down to the foot");
                // (each row of a corner has more of the tray than the one over it)
                let from = |y: i32| (0..720).find(|x| c.get(*x, y) != page(*x, y)).unwrap();
                assert!((top..top + TRAY_CORNER).collect::<Vec<_>>().windows(2).all(|w| from(w[0]) >= from(w[1])));
            }
            kb.stand();
            let mut c = Canvas::new(720, 1600);
            c.fill(c.bounds(), 0xFFFF_FFFF);
            if dark { kb.draw_dark(&mut c, &Fonts::faceplate()) } else { kb.draw(&mut c, &Fonts::faceplate()) }
            for key in [Key::Char('g'), Key::Shift, Key::Space, Key::Go] {
                let (_, r) = layout(Page::Letters, false, true).into_iter().find(|(k, _)| *k == key).unwrap();
                assert_eq!((c.get(r.x0 + 12, r.y0 + 6), c.get((r.x0 + r.x1) / 2, r.y1 + 6)), (tones.key, tones.tone), "{key:?}: one tone, on the tray");
            }
        }
        // the key that does what the page is for is black (white in the dark)
        for (word, tone) in [("search", LIGHT.acts.0), ("send", LIGHT.acts.0), ("return", LIGHT.key)] {
            let mut c = Canvas::new(720, 1600);
            let kb = Keyboard::with_action(word);
            kb.draw(&mut c, &Fonts::faceplate());
            let (_, r) = layout(Page::Letters, false, true).into_iter().find(|(k, _)| *k == Key::Go).unwrap();
            assert_eq!(c.get(r.x0 + 14, r.y0 + 8), tone, "{word}");
        }
        fp::look::wear(fp::look::Settings::default());
    }

    /// The owner, 28 December: the space at the right of delete, and at the left of what goes back. Every key at an end of its row is as far from the glass's edge as the one at the other end; the third and the last row begin and end
    /// where the first one does; and what is drawn in shift and delete stands in the middle of its key.
    #[test]
    fn at_both_edges_the_keys_have_the_same_room() {
        let _look = fp::look::hold_worn();
        for looks in [&[][..], &[("keyboard", "round")]] {
            fp::look::wear(fp::look::settings_from(looks));
            for page in [Page::Letters, Page::Numbers, Page::Symbols] {
                for (address, emoji) in [(false, true), (false, false), (true, false)] {
                    let all = keys(page, address, emoji);
                    let mut rows: Vec<f32> = all.iter().map(|k| k.2).collect();
                    rows.dedup();
                    rows.sort_by(f32::total_cmp);
                    rows.dedup();
                    for y in rows {
                        let row = all.iter().filter(|k| k.2 == y);
                        let (l, r) = row.fold((f32::MAX, 0f32), |(l, r), k| (l.min(k.1), r.max(k.1 + k.3)));
                        assert!((l - (360.0 - r)).abs() < 0.02, "{looks:?} {page:?}: {l} at the left, {} at the right", 360.0 - r);
                    }
                    let edge = |key: Key| all.iter().find(|k| k.0 == key).map(|k| k.1.min(360.0 - k.1 - k.3));
                    assert!([Key::Back, Key::Go, all[0].0].into_iter().filter_map(edge).all(|e| (e - SIDE).abs() < 0.02), "{page:?}");
                }
            }
            let mut c = Canvas::new(720, 1600);
            let mut kb = Keyboard::default();
            kb.stand();
            kb.draw_dark(&mut c, &Fonts::faceplate());
            for key in [Key::Shift, Key::Back] {
                let (_, r) = layout(Page::Letters, false, true).into_iter().find(|(k, _)| *k == key).unwrap();
                let ink: Vec<(i32, i32)> = (r.y0 + 6..r.y1 - 6).flat_map(|y| (r.x0 + 8..r.x1 - 8).map(move |x| (x, y))).filter(|(x, y)| c.get(*x, *y) & 255 > 0x90).collect();
                let (l, r_) = (ink.iter().map(|p| p.0).min().unwrap() - r.x0, r.x1 - 1 - ink.iter().map(|p| p.0).max().unwrap());
                assert!((l - r_).abs() <= 1, "{key:?}: {l} pixels before it, {r_} behind it");
            }
        }
        fp::look::wear(fp::look::Settings::default());
    }

    /// The owner, 28 December: "we should add the globe that Apple also has, at the left side bottom of the keyboard, and on the right side I want a mod-like looking button". Both stand alike, on the tray and in no box, clear of the last row of
    /// keys, and answer the finger. (What each opens: choose/tests.rs.)
    #[test]
    fn under_the_keys_are_the_globe_and_a_small_keyboard() {
        let _look = fp::look::hold_worn();
        fp::look::wear(fp::look::settings_from(fp::look::PHONE_BASE));
        let [l, r] = signs();
        assert!((l.1 - (360.0 - r.1 - r.3)).abs() < 0.01 && (l.2, l.3, l.4) == (r.2, r.3, r.4) && l.3 >= 44.0);
        let middle = |k: (Key, f32, f32, f32, f32)| (fp::px(k.1 + k.3 / 2.0), fp::px(k.2 + k.4 / 2.0));
        for dark in [false, true] {
            let tones = if dark { &DARK } else { &LIGHT };
            let picture = |kb: &Keyboard| {
                let mut c = Canvas::new(720, 1600);
                if dark { kb.draw_dark(&mut c, &Fonts::faceplate()) } else { kb.draw(&mut c, &Fonts::faceplate()) }
                c
            };
            let ink = |c: &Canvas, k: (Key, f32, f32, f32, f32)| {
                let r = fp::bounds(k.1, k.2, k.3, k.4);
                let all: Vec<(i32, i32)> = (r.y0..r.y1).flat_map(|y| (r.x0..r.x1).map(move |x| (x, y))).filter(|(x, y)| c.get(*x, *y) != tones.tone).collect();
                let (x, y) = (all.iter().map(|p| p.0), all.iter().map(|p| p.1));
                [x.clone().min().unwrap(), y.clone().min().unwrap(), x.max().unwrap() + 1, y.max().unwrap() + 1]
            };
            let c = picture(&Keyboard::default());
            for k in [l, r] {
                let (b, (x, y)) = (ink(&c, k), middle(k));
                assert!((b[0] + b[2] - 2 * x).abs() <= 2 && (b[1] + b[3] - 2 * y).abs() <= 2, "{:?} {dark}: in the middle of its place, {b:?}", k.0);
                assert!((40..=48).contains(&(b[2] - b[0])) && (30..=48).contains(&(b[3] - b[1])), "{:?}: {b:?}", k.0);
                assert!(b[1] > fp::px(800.0 - OWN.under - 12.0) + 6, "clear of the last row");
            }
            let mut kb = Keyboard::default();
            kb.touch(TOUCH_DOWN, middle(r).0, middle(r).1, "");
            assert!(picture(&kb).px[..] != c.px[..], "pressed one sees it");
        }
        fp::look::wear(fp::look::Settings::default());
    }

    // ---------------------------------------------------------------- the words over the keys

    /// One writes on the glass as an application has it: a letter down and up, the text before it told, and a turn of the loop in between.
    struct Types {
        kb: Keyboard,
        text: String,
        now: Instant,
    }
    impl Types {
        fn new(kb: Keyboard) -> Types {
            let mut t = Types { kb, text: String::new(), now: Instant::now() };
            t.kb.stand();
            t
        }
        fn at(&mut self, x: f32, y: f32) {
            for (kind, ms) in [(TOUCH_DOWN, 30), (TOUCH_UP, 50)] {
                self.now += Duration::from_millis(ms);
                for key in self.kb.touch_at(kind, fp::px(x), fp::px(y), &self.text, self.now) {
                    if key == Key::Go { self.text.push('>') } else { self.kb.press_at(key, &mut self.text, 400, self.now); }
                }
            }
        }
        fn key(&mut self, key: Key) {
            let all = keys(self.kb.page, self.kb.address, self.kb.emoji_allowed());
            let k = all.iter().find(|k| k.0 == key).unwrap_or_else(|| panic!("{key:?}"));
            self.at(k.1 + k.3 / 2.0, k.2 + k.4 / 2.0);
        }
        fn types(&mut self, what: &str) -> &mut Self {
            for c in what.chars() {
                match c {
                    ' ' => self.key(Key::Space),
                    '.' | ',' | '!' | '?' => {
                        self.key(Key::Page(Page::Numbers));
                        self.key(Key::Char(c));
                        self.key(Key::Page(Page::Letters));
                    }
                    _ => self.key(Key::Char(c)),
                }
            }
            self
        }
        /// The three words, as they stand there after a moment (`*`: that is what a space writes).
        fn row(&mut self) -> [String; 3] {
            self.now += Duration::from_millis(100);
            self.kb.tick_at(self.now);
            self.now += Duration::from_millis(200);
            self.kb.tick_at(self.now);
            self.kb.row.as_ref().map_or_else(Default::default, |r| r.shows())
        }
        fn taps(&mut self, n: usize) {
            self.at([64.0, 180.0, 296.0][n], tray_top() + 18.0);
        }
    }

    /// The owner, 28 December: "creating an Apple level, fully working autocomplete and suggestion system for the keyboard, integrated in the OS". And what they had typed on the phone that day: "leandef geht navh hajsd".
    #[test]
    fn a_space_writes_what_was_meant_in_the_same_picture() {
        let mut t = Types::new(Keyboard::default());
        t.types("leandef");
        assert_eq!(t.text, "leandef", "letters stand as they are typed");
        let row = t.row();
        assert_eq!((row[0].as_str(), row[1].as_str()), ("„leandef“", "Leander*"), "{row:?}");
        t.types(" geht navh hajsd ");
        assert_eq!(t.text, "Leander geht nach Hause ");
        // a full stop does it too, and so does what is sent
        let mut t = Types::new(Keyboard::with_action("send"));
        t.types("wir sehrn uns morgrn.");
        assert_eq!(t.text, "Wir sehen uns morgen.");
        let mut t = Types::new(Keyboard::with_action("send"));
        t.types("bis spatrr");
        t.key(Key::Go);
        assert_eq!(t.text, "Bis später>", "sent without a space");
    }

    #[test]
    fn a_tap_writes_a_word_and_its_space() {
        let mut t = Types::new(Keyboard::default());
        t.types("wir treffen uns am woch");
        let row = t.row();
        let n = row.iter().position(|w| w == "Wochenende").unwrap_or_else(|| panic!("{row:?}"));
        t.taps(n);
        assert_eq!(t.text, "Wir treffen uns am Wochenende ");
        // the space is there already; and before a full stop it goes
        t.types(" ");
        assert_eq!(t.text, "Wir treffen uns am Wochenende ");
        let mut t = Types::new(Keyboard::default());
        t.types("guten morg");
        let row = t.row();
        t.taps(row.iter().position(|w| w.starts_with("Morgen") || w.starts_with("morgen")).unwrap_or_else(|| panic!("{row:?}")));
        t.types("!");
        assert_eq!(t.text.to_lowercase(), "guten morgen!");
        // what was typed is a tap away as well, and from then on it is a word
        let mut t = Types::new(Keyboard::default());
        t.types("ich heisse mofli");
        let row = t.row();
        if row[0].starts_with('„') {
            t.taps(0);
            assert_eq!(t.text, "Ich heiße mofli ");
        }
        // off its word a finger writes nothing
        let mut t = Types::new(Keyboard::default());
        t.types("guten ");
        assert!(t.row().iter().all(|w| !w.is_empty()));
        let (x, y) = (fp::px(180.0), fp::px(tray_top() + 18.0));
        t.kb.touch(TOUCH_DOWN, x, y, "Guten ");
        assert_eq!(t.kb.pressed, Some(Key::Word(1)));
        t.kb.touch(TOUCH_MOVE, x, y + 120, "Guten ");
        t.kb.touch(TOUCH_MOVE, x, y, "Guten ");
        assert!(t.kb.pressed.is_none() && t.kb.touch(TOUCH_UP, x, y, "Guten ").is_empty());
        // and along the words it is on the one it goes to, each felt once, and that one is written
        fp::feel::record(true);
        t.kb.touch(TOUCH_DOWN, x, y, "Guten ");
        fp::feel::take();
        for k in 1..=24 {
            t.kb.touch(TOUCH_MOVE, x - fp::px(5.0) * k, y, "Guten ");
        }
        assert_eq!((t.kb.pressed, fp::feel::take()), (Some(Key::Word(0)), vec!["tick"]));
        for k in 1..=48 {
            t.kb.touch(TOUCH_MOVE, x - fp::px(120.0) + fp::px(5.0) * k, y, "Guten ");
        }
        // (two so soon after each other are one: feel.rs `passes`)
        assert!(t.kb.pressed == Some(Key::Word(2)) && !fp::feel::take().is_empty());
        fp::feel::record(false);
        assert_eq!(t.kb.touch(TOUCH_UP, x + fp::px(120.0), y, "Guten "), [Key::Word(2)]);
    }

    #[test]
    fn delete_right_after_brings_back_what_was_typed_and_it_stays() {
        let mut t = Types::new(Keyboard::default());
        t.types("ich gehe navh ");
        assert_eq!(t.text, "Ich gehe nach ");
        t.key(Key::Back);
        assert_eq!(t.text, "Ich gehe navh", "what was typed is back");
        t.types(" ");
        assert_eq!(t.text, "Ich gehe navh ", "and is not changed again");
        t.types("hause ");
        assert_eq!(t.text, "Ich gehe navh Hause ");
        // later on delete is only delete
        t.key(Key::Back);
        t.key(Key::Back);
        let was = t.text.clone();
        t.key(Key::Back);
        assert_eq!(t.text.len() + 1, was.len());
    }

    /// Codes, passwords, addresses, and whatever says that it has none: no words, and every letter as it is.
    #[test]
    fn where_no_words_are_wanted_there_are_none() {
        for kb in [Keyboard::address(), Keyboard { exact: true, ..Keyboard::default() }, Keyboard::with_action("join").without_words()] {
            let mut t = Types::new(kb);
            t.types("navh hajsd ");
            assert_eq!(t.text, "navh hajsd ");
            assert_eq!(t.row(), ["", "", ""]);
            assert!(t.kb.row.is_none());
        }
        // in a search a plain mistake is mended, and all else stays as it is: names, and small letters
        let mut t = Types::new(Keyboard::with_action("search"));
        t.types("gute rezeote haus kowalczyk ");
        assert_eq!(t.text, "gute Rezepte haus kowalczyk ");
    }

    /// In the middle of a word nothing is proposed, and nothing is changed.
    #[test]
    fn in_the_middle_of_a_word_it_keeps_still() {
        let mut t = Types::new(Keyboard::default());
        t.kb.sees("Ich gehe navh", Some('x'));
        assert_eq!(t.row(), ["", "", ""]);
        t.kb.sees("Ich gehe navh", Some(' '));
        assert_eq!(t.row()[1], "nach*");
    }

    /// A key is never late for the words: until a letter has been drawn, and a moment after that, nothing is thought about it; a turn in which nothing is to be done asks for no picture.
    #[test]
    fn the_words_come_after_the_letter_and_ask_for_no_picture_without_a_reason() {
        let _look = fp::look::hold_worn();
        fp::look::wear(fp::look::settings_from(fp::look::PHONE_BASE));
        let mut c = Canvas::new(720, 1600);
        let mut t = Types::new(Keyboard::default());
        t.kb.draw(&mut c, &Fonts::faceplate());
        t.types("ha");
        let after = t.now + Duration::from_millis(5);
        assert!(t.kb.tick_at(after).0.is_empty() && t.kb.row.as_ref().unwrap().shows() == ["", "", ""], "and nothing is thought before that");
        t.kb.draw(&mut c, &Fonts::faceplate());
        assert!(t.kb.next_tick().is_some());
        let mut pictures = 0;
        for n in 0..60 {
            if t.kb.tick_at(t.now + Duration::from_millis(30 + 16 * n)).1 {
                pictures += 1;
                t.kb.draw(&mut c, &Fonts::faceplate());
            }
        }
        assert!(t.kb.row.as_ref().unwrap().shows()[1].len() > 2);
        assert!((1..=14).contains(&pictures), "{pictures} pictures for one row");
        assert!(t.kb.is_drawn() && t.kb.next_tick().is_none(), "and then it rests");
        fp::look::wear(fp::look::Settings::default());
    }

    /// The row stands between the tray's edge and the keys, light and dark, on both keyboards: nothing of it touches a key, a word is never cut off by the line beside it, and a word too long for its third gets a half.
    #[test]
    fn the_words_have_their_place_over_the_keys() {
        let _look = fp::look::hold_worn();
        for looks in [&[][..], &[("keyboard", "round")]] {
            fp::look::wear(fp::look::settings_from(&[fp::look::PHONE_BASE, looks].concat()));
            for (dark, tones) in [(false, &LIGHT), (true, &DARK)] {
                for text in ["leandef", "vorstellungsgesprachr", "guten ", "i"] {
                    let mut t = Types::new(Keyboard::default());
                    t.types(text);
                    let words = t.row().iter().filter(|w| !w.is_empty()).count();
                    assert!(words >= 2, "{text}");
                    let mut c = Canvas::new(720, 1600);
                    c.fill(c.bounds(), if dark { 0xFF00_0000 } else { 0xFFFF_FFFF });
                    if dark { t.kb.draw_dark(&mut c, &Fonts::faceplate()) } else { t.kb.draw(&mut c, &Fonts::faceplate()) }
                    let first = fp::px(tray_top() + board().over);
                    let inked: Vec<i32> = (TOP + 4..first).filter(|y| (80..640).any(|x| c.get(x, *y) != tones.tone)).collect();
                    let (from, to) = (inked[0] - TOP, first - inked[inked.len() - 1]);
                    assert!(from >= 14 && to >= 10, "{looks:?} {text}: {from} over it, {to} under it");
                    // (a column with nothing in it on both sides of every line)
                    let empty = |x: i32| (TOP + 4..first).all(|y| c.get(x, y) == tones.tone);
                    let lines: Vec<i32> = (12..708).filter(|x| (TOP + 26..TOP + 56).all(|y| c.get(*x, y) != tones.tone)).collect();
                    for x in lines.iter().filter(|x| empty(**x - 1) || empty(**x + 1)) {
                        assert!((1..10).all(|d| empty(x - d) && empty(x + d)), "{text}: the line at {x} is too close to a word");
                    }
                }
            }
        }
        fp::look::wear(fp::look::Settings::default());
    }

    /// The row and what is right under it, as it is at `t.now` (device pixels: 720 by 100).
    fn row_of(t: &mut Types, dark: bool) -> Vec<u32> {
        t.kb.tick_at(t.now);
        let mut c = Canvas::new(720, 1600);
        c.fill(c.bounds(), if dark { 0xFF00_0000 } else { 0xFFFF_FFFF });
        if dark { t.kb.draw_dark(&mut c, &Fonts::faceplate()) } else { t.kb.draw(&mut c, &Fonts::faceplate()) }
        c.px[TOP as usize * 720..(TOP as usize + 100) * 720].to_vec()
    }
    /// Not the word changes but its letters. What is typed one letter after the other: the letters that were there stay there, in all of their ink, and glide by no more than two pixels from one picture to the next; new ones come from the left
    /// to the right, and within half a second all of it stands, as sharp as any other line and to the pixel where that would be. Then nothing is drawn any more.
    #[test]
    fn a_word_over_the_keys_changes_letter_by_letter() {
        let _look = fp::look::hold_worn();
        fp::look::wear(fp::look::settings_from(fp::look::PHONE_BASE));
        let ink = |row: &[u32], x: std::ops::Range<usize>| (16..76).flat_map(|y| x.clone().map(move |x| (x, y))).map(|(x, y)| (LIGHT.tone & 255).saturating_sub(row[y * 720 + x] & 255) as f32 / 255.0).collect::<Vec<_>>();
        let light = |v: &[f32]| v.iter().sum::<f32>();
        // its middle place, between the two lines
        let place = 248..472;
        let mut t = Types::new(Keyboard::default());
        t.types("leande");
        t.row();
        for _ in 0..60 { t.now += Duration::from_millis(16); t.kb.tick_at(t.now); }
        for (letter, long) in [("f", "Leander"), (" ", "geht"), ("g", "geht"), ("e", "geht")] {
            let all = row_of(&mut t, false);
            let (first, whole) = (ink(&all, place.clone()), light(&ink(&all, 0..720)));
            t.types(letter);
            let (mut was, mut pictures, mut least) = (row_of(&mut t, false), 0, f32::MAX);
            let mut others = 0;
            for n in 0..45 {
                t.now += Duration::from_micros(16_667);
                let is = row_of(&mut t, false);
                least = least.min(light(&ink(&is, place.clone())));
                let far = light(&ink(&is, 0..720).iter().zip(ink(&was, 0..720)).map(|(a, b)| (a - b).abs()).collect::<Vec<_>>());
                // (in one picture never more than a part of what stands there is another)
                assert!(far < 0.42 * whole, "{letter:?} {n}: {far} is another at once");
                others += usize::from(is != was);
                if is != was { pictures = n + 1 }
                was = is;
            }
            assert!(pictures <= 33 && others <= pictures, "{letter:?}: it takes {pictures} pictures");
            assert!(t.kb.row.as_ref().unwrap().shows()[1].starts_with(long), "{:?}", t.kb.row.as_ref().unwrap().shows());
            if letter == "f" || letter == "e" {
                assert!(least > 0.97 * light(&first), "{letter:?}: a letter that stays stays as it is: {least} of {}", light(&first));
            }
            // at rest it is what is there with the first picture of a keyboard that comes over the same text
            let mut anew = Types::new(Keyboard::default());
            anew.text = t.text.clone();
            anew.kb.row = None;
            t.kb.tick_at(t.now);
            assert!(t.kb.row.as_ref().unwrap().next(true, None).is_none(), "{letter:?}: and then it rests");
            let shows = t.kb.row.as_ref().unwrap().shows();
            let mut line = Canvas::new(720, 1600);
            line.fill(line.bounds(), LIGHT.tone);
            let f = Typography::load();
            let style = fp::Style { mono: false, size: 16.0, line: 24.0, weight: 400, tracking_em: 0.0, uppercase: false };
            let k = if shows[1].ends_with('*') { 1.0 } else { 0.62 };
            f.label_mid(&mut line, style, shows[1].trim_end_matches('*'), 122.0, 238.0, tray_top() + board().over / 2.0 - 12.0, crate::mix(LIGHT.tone, LIGHT.ink, k) | 0xFF00_0000);
            let band = &line.px[TOP as usize * 720..(TOP as usize + 100) * 720];
            assert!((16..76).all(|y| place.clone().all(|x| was[y * 720 + x] == band[y * 720 + x])), "{letter:?}: it stands where a line does, to the pixel");
        }
        fp::look::wear(fp::look::Settings::default());
    }

    /// (28 December) A letter begins where there is room: not under the closing mark that has yet to make way for it, nor on a letter that goes. While somebody types, in no picture two of them are read at one place.
    #[test]
    fn no_letter_comes_under_the_closing_mark() {
        let _look = fp::look::hold_worn();
        fp::look::wear(fp::look::settings_from(fp::look::PHONE_BASE));
        let mut t = Types::new(Keyboard::default());
        t.row();
        for (n, letter) in "howaryoulande".chars().enumerate() {
            t.types(&letter.to_string());
            for _ in 0..6 + n % 3 {
                t.now += Duration::from_micros(16_667);
                t.kb.tick_at(t.now);
                assert!(t.kb.row.as_ref().unwrap().reads_apart(t.now), "{:?}", t.text);
            }
        }
        fp::look::wear(fp::look::Settings::default());
    }

    /// For the eye: WORDS_FILM=DIR writes the row over the keys while somebody types and takes letters back, 60 a second, grey, 720 by 100.
    #[test]
    fn films_of_the_row() {
        let Ok(dir) = std::env::var("WORDS_FILM") else { return };
        let _look = fp::look::hold_worn();
        fp::look::wear(fp::look::settings_from(fp::look::PHONE_BASE));
        for dark in [false, true] {
            let mut t = Types::new(Keyboard::with_action("send"));
            t.row();
            let mut film = Vec::new();
            for step in "how are yo<<our".chars() {
                let key = match step { ' ' => Key::Space, '<' => Key::Back, c => Key::Char(c) };
                let k = *keys(t.kb.page, false, true).iter().find(|k| k.0 == key).unwrap();
                for n in 0..9 {
                    t.now += Duration::from_micros(16_667);
                    if n == 0 || n == 5 {
                        for key in t.kb.touch_at(if n == 0 { TOUCH_DOWN } else { TOUCH_UP }, fp::px(k.1 + k.3 / 2.0), fp::px(k.2 + k.4 / 2.0), &t.text, t.now) {
                            t.kb.press_at(key, &mut t.text, 400, t.now);
                        }
                    }
                    film.extend(row_of(&mut t, dark).iter().map(|p| *p as u8));
                }
            }
            for _ in 0..40 {
                t.now += Duration::from_micros(16_667);
                film.extend(row_of(&mut t, dark).iter().map(|p| *p as u8));
            }
            std::fs::write(format!("{dir}/words-{}.raw", if dark { "dark" } else { "light" }), film).unwrap();
        }
        fp::look::wear(fp::look::Settings::default());
    }

    /// Two thumbs that type fast: nothing of what stays is ever drawn anew, and nothing waits. Whatever is typed in between, each word stands at the latest half a second after the last letter; and with less movement it is there at once.
    #[test]
    fn however_fast_one_types_the_words_go_on_from_where_they_are() {
        let _look = fp::look::hold_worn();
        for still in [false, true] {
            fp::look::wear(fp::look::settings_from(&[fp::look::PHONE_BASE, if still { &[("reduce", "on")][..] } else { &[] }].concat()));
            let mut t = Types::new(Keyboard::default());
            t.row();
            let left = |row: &[u32]| (16..76).flat_map(|y| (14..230).map(move |x| y * 720 + x)).filter(|i| row[*i] & 255 < 150).count();
            let (mut most, mut own) = (0, Vec::new());
            for letter in "vorstellung".chars() {
                let k = *keys(Page::Letters, false, true).iter().find(|k| k.0 == Key::Char(letter)).unwrap();
                for n in 0..5 {
                    if n == 0 || n == 3 {
                        for key in t.kb.touch_at(if n == 0 { TOUCH_DOWN } else { TOUCH_UP }, fp::px(k.1 + k.3 / 2.0), fp::px(k.2 + k.4 / 2.0), &t.text, t.now) {
                            t.kb.press_at(key, &mut t.text, 400, t.now);
                        }
                        t.kb.shown = None;
                    }
                    t.now += Duration::from_micros(16_667);
                    let is = left(&row_of(&mut t, false));
                    own.push(is);
                    most = most.max(is);
                }
            }
            // (what one types stands at the left: there is more and more of it)
            let late = &own[20..];
            assert!(late.windows(6).all(|w| w[5] as f32 >= w[0] as f32 * 0.8), "{still}: {own:?}");
            let mut last = row_of(&mut t, false);
            let mut settles = 0;
            for n in 0..40 {
                t.now += Duration::from_micros(16_667);
                let is = row_of(&mut t, false);
                if is != last { settles = n + 1 }
                last = is;
            }
            assert!(settles <= if still { 3 } else { 32 }, "{still}: {settles} pictures after the last letter");
        }
        fp::look::wear(fp::look::Settings::default());
    }

    /// The likely word lies in the keyboard's own liquid, where that look is on ("Liquid words"; canvas 962): the tray's edge sinks round it, in the colour of the page over it (liquid/tests.rs asks for that). It comes in one movement and does not cut a letter, runs from word
    /// to word under a finger, goes with the word at the space, and then the keyboard is what it is without it, to the pixel. At rest nothing is drawn. (`LIQUID=FILE`: every third picture, one under the other.)
    #[test]
    fn the_word_a_space_writes_lies_in_the_keyboards_own_liquid() {
        let _look = fp::look::hold_worn();
        let wears = |words| fp::look::wear(fp::look::settings_from(&[fp::look::PHONE_BASE, &[("words", words)][..]].concat()));
        // (over a page in a colour, so that one sees whose each pixel is)
        let page_of = |dark: bool| if dark { 0xFF10_2A48u32 } else { 0xFF30_90D0 };
        let row = |t: &mut Types, dark: bool| {
            t.kb.tick_at(t.now);
            let mut c = Canvas::new(720, 1600);
            c.fill(c.bounds(), page_of(dark));
            if dark { t.kb.draw_dark(&mut c, &Fonts::faceplate()) } else { t.kb.draw(&mut c, &Fonts::faceplate()) }
            c.px[(TOP as usize - 8) * 720..(TOP as usize + 100) * 720].to_vec()
        };
        let at = |v: &[u32], x: usize, y: usize| v[(y + 8) * 720 + x];
        let goes = |t: &mut Types| t.now += Duration::from_micros(16_667);
        let (mut shot, mut film) = (0, Vec::new());
        for dark in [false, true] {
            let (page, tray) = (page_of(dark), if dark { DARK.tone } else { LIGHT.tone });
            let key = page;
            let mut keeps = |v: &[u32]| {
                if shot % 3 == 0 && std::env::var("LIQUID").is_ok() { film.extend(v.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8])) }
                shot += 1;
            };
            // how deep it is over the middle of the glass, or another place: so many rows are in the colour of the page
            let deep = |v: &[u32], x: usize| (0..92).rev().find(|y| at(v, x, *y) == key).map_or(0, |y| y + 1);
            // (the dots that are all ink, whatever they stand on)
            let letters = |v: &[u32]| (20..76).flat_map(|y| (290..430).map(move |x| (x, y))).filter(|(x, y)| (at(v, *x, *y) & 255).abs_diff(if dark { 255 } else { 15 }) < 6).count();
            wears("plain");
            let mut plain = Types::new(Keyboard::default());
            plain.types("ich gehe navh");
            (0..60).for_each(|_| { goes(&mut plain); plain.kb.tick_at(plain.now); });
            let without = row(&mut plain, dark);
            assert_eq!((deep(&without, 360), at(&without, 360, 3)), (0, tray), "off, there is none of it");

            wears("liquid");
            let mut t = Types::new(Keyboard::default());
            t.types("ich gehe ");
            t.row();
            t.types("navh");
            let (mut was, mut came, mut least, mut turns) = (0, None, usize::MAX, 0);
            for n in 0..60 {
                goes(&mut t);
                let v = row(&mut t, dark);
                keeps(&v);
                let d = deep(&v, 360);
                turns += usize::from(d < was);
                if d > 0 && came.is_none() { came = Some(n) }
                // (once its letters are there none of them is cut)
                if n > 26 { least = least.min(letters(&v)) }
                was = d;
            }
            let rests = row(&mut t, dark);
            assert_eq!(t.kb.row.as_ref().unwrap().shows()[1], "nach*");
            assert!((82..=84).contains(&was) && turns == 0 && came.is_some_and(|n| (6..=22).contains(&n)), "{dark}: {was} deep, {turns} times back, there after {came:?} pictures");
            assert!(least as f32 > 0.97 * letters(&without) as f32, "{dark}: {least} of {}", letters(&without));
            // what is not near it is as it was, the keys and the page too
            for y in 0..108 {
                for x in (0..210).chain(510..720) {
                    assert_eq!(rests[y * 720 + x], without[y * 720 + x], "{dark}: {x}, {y}");
                }
            }
            assert!(rests[92 * 720 + 8 * 720..].iter().eq(&without[92 * 720 + 8 * 720..]));
            // only its colour, the tray's, the letters', and what is between them
            let ends = [16, 8, 0].map(|n| { let all = [page, tray, if dark { DARK.ink } else { LIGHT.ink }].map(|c| c >> n & 255); (*all.iter().min().unwrap(), *all.iter().max().unwrap()) });
            assert!((210..510).all(|x| (0..92).all(|y| { let p = at(&rests, x, y); [16, 8, 0].iter().zip(ends).all(|(n, (lo, hi))| (lo..=hi).contains(&(p >> n & 255))) })));
            assert!(t.kb.row.as_ref().unwrap().next(true, None).is_none(), "{dark}: and then it rests");
            goes(&mut t);
            assert!(!t.kb.tick_at(t.now).1 && row(&mut t, dark) == rests);

            // a finger on what was typed calls it there: it runs along the edge, and in no picture more than a part of it is somewhere else. At the end it is out at the side of the glass, and the tray still has its corner
            let (x, y) = (64.0, tray_top() + 18.0);
            t.kb.touch_at(TOUCH_DOWN, fp::px(x), fp::px(y), &t.text, t.now);
            let (mut was, mut far) = (rests.clone(), 0);
            for _ in 0..60 {
                goes(&mut t);
                let v = row(&mut t, dark);
                keeps(&v);
                far = far.max(v.iter().zip(&was).filter(|(a, b)| a != b).count());
                for y in 0..64 {
                    for x in (0..64).chain(656..720) {
                        let (is, out) = (at(&v, x, y), at(&without, x, y));
                        if out == page {
                            assert_eq!(is, page, "{dark}: the page beside the corner stays the page's: {x}, {y}");
                        }
                    }
                }
                was = v;
            }
            assert!((78..=84).contains(&deep(&was, 150)) && deep(&was, 360) == 0 && far < 16_000, "{dark}: {} deep, {far} pixels in one picture", deep(&was, 150));
            assert!((20..80).all(|y| at(&was, 1, y + 8) == key || y < 60), "to the side of the glass");
            assert!(t.kb.row.as_ref().unwrap().next(true, Some(0)).is_none());
            // it slides off the row: nothing is written, and it goes back
            t.kb.touch_at(TOUCH_MOVE, fp::px(x), fp::px(y - 60.0), &t.text, t.now);
            for _ in 0..60 { goes(&mut t); t.kb.tick_at(t.now); }
            for key in t.kb.touch_at(TOUCH_UP, fp::px(x), fp::px(y - 60.0), &t.text, t.now) { t.kb.press_at(key, &mut t.text, 400, t.now); }
            for _ in 0..3 { goes(&mut t); t.kb.tick_at(t.now); }
            assert_eq!(t.text, "Ich gehe navh");
            assert!(row(&mut t, dark) == rests, "{dark}: it is where it was");

            // the space: the word is in the text at once, goes up in the row and is not there twice; then the keyboard is as it is without the liquid
            t.types(" ");
            assert_eq!(t.text, "Ich gehe nach ");
            for _ in 0..45 { goes(&mut t); keeps(&row(&mut t, dark)); }
            let after = row(&mut t, dark);
            wears("plain");
            plain.types(" ");
            (0..60).for_each(|_| { goes(&mut plain); plain.kb.tick_at(plain.now); });
            assert!(after == row(&mut plain, dark), "{dark}: nothing of it stays");
        }
        if let Ok(file) = std::env::var("LIQUID") {
            std::fs::write(file, [format!("P6 720 {} 255\n", film.len() / 2160).as_bytes(), &film].concat()).unwrap();
        }
        // on the rounder keyboard, whose row is lower, it leaves the keys as much room; and with less movement it is there at once, and gone at once
        fp::look::wear(fp::look::settings_from(&[fp::look::PHONE_BASE, &[("words", "liquid"), ("keyboard", "round"), ("reduce", "on")][..]].concat()));
        let mut t = Types::new(Keyboard::default());
        t.types("ich gehe ");
        t.row();
        let deep = |v: &[u32]| (0..86).rev().find(|y| at(v, 360, *y) == page_of(false)).map_or(0, |y| y + 1);
        assert_eq!(deep(&row(&mut t, false)), 0);
        t.types("navh");
        t.row();
        let v = row(&mut t, false);
        assert!(deep(&v) == ((ROUND.over - 5.0) * fp::SCALE) as usize && at(&v, 360, ((ROUND.over - 2.0) * fp::SCALE) as usize) == LIGHT.tone, "{}", deep(&v));
        t.types(" ");
        t.row();
        assert_eq!(deep(&row(&mut t, false)), 0);
        fp::look::wear(fp::look::Settings::default());
    }

    /// Whoever types on is left alone: a correction that is right for one letter only calls nothing, one that stays is there while one still types, and all of it costs less than a thousandth of a second.
    #[test]
    fn the_liquid_waits_for_a_word_that_stays() {
        let _look = fp::look::hold_worn();
        fp::look::wear(fp::look::settings_from(&[fp::look::PHONE_BASE, &[("words", "liquid")][..]].concat()));
        let mut c = Canvas::new(720, 1600);
        let fonts = Fonts::faceplate();
        for (each, text) in [(5, "gartenhaus"), (8, "gartenhaus"), (12, "gartenhaus")] {
            let mut t = Types::new(Keyboard::default());
            t.types("geht ");
            let (mut there, mut comes, mut was) = (Vec::new(), 0, false);
            for letter in text.chars() {
                let k = *keys(Page::Letters, false, true).iter().find(|k| k.0 == Key::Char(letter)).unwrap();
                for n in 0..each {
                    if n == 0 || n == 3 {
                        for key in t.kb.touch_at(if n == 0 { TOUCH_DOWN } else { TOUCH_UP }, fp::px(k.1 + k.3 / 2.0), fp::px(k.2 + k.4 / 2.0), &t.text, t.now) {
                            t.kb.press_at(key, &mut t.text, 400, t.now);
                        }
                    }
                    t.now += Duration::from_micros(16_667);
                    t.kb.tick_at(t.now);
                    let is = t.kb.row.as_ref().unwrap().lies();
                    comes += usize::from(is && !was);
                    was = is;
                }
                there.push((t.kb.row.as_ref().unwrap().shows()[1].clone(), was));
            }
            println!("{each} pictures a letter: {there:?}");
            assert!(comes <= 1, "{each}: it comes and goes {comes} times: {there:?}");
        }
        // what a picture of it takes more than one without
        let mut t = Types::new(Keyboard::default());
        t.types("ich gehe navh");
        (0..12).for_each(|_| { t.now += Duration::from_micros(16_667); t.kb.tick_at(t.now); });
        let mut most: Vec<f64> = (0..30).map(|n| {
            t.now += Duration::from_micros(16_667);
            t.kb.tick_at(t.now);
            (0..5).map(|_| { let at = Instant::now(); t.kb.row.as_ref().unwrap().draw(&mut c, &Typography::load(), tray_top(), (LIGHT.tone, LIGHT.key), LIGHT.ink, None, &|_| 1.0); at.elapsed().as_secs_f64() * 1e3 }).fold(if n < 0 { 0.0 } else { f64::MAX }, f64::min)
        }).collect();
        most.sort_by(f64::total_cmp);
        t.kb.draw(&mut c, &fonts);
        println!("the row with it: {:.3} ms a picture, {:.3} at most", most[15], most[29]);
        assert!(most[29] < 1.0, "{most:?}");
        fp::look::wear(fp::look::Settings::default());
    }

    /// `cargo test --release -p violet how_long_the_words_take -- --ignored --nocapture`: a picture of the keyboard with the row at rest, and while all of its three words change. A phone takes 10 to 15 times as long.
    #[test]
    #[ignore = "a measurement, not a check"]
    fn how_long_the_words_take() {
        let _look = fp::look::hold_worn();
        fp::look::wear(fp::look::settings_from(fp::look::PHONE_BASE));
        let mut c = Canvas::new(720, 1600);
        let fonts = Fonts::faceplate();
        let mut t = Types::new(Keyboard::default());
        t.types("leande");
        for _ in 0..60 { t.now += Duration::from_millis(16); t.kb.tick_at(t.now); }
        let best = |t: &mut Types, c: &mut Canvas, step: u64| (0..200).map(|_| { t.now += Duration::from_micros(step); let at = Instant::now(); t.kb.tick_at(t.now); let ticked = at.elapsed(); t.kb.draw(c, &fonts); (ticked.as_secs_f64() * 1e3, at.elapsed().as_secs_f64() * 1e3) }).fold((f64::MAX, f64::MAX), |a, b| (a.0.min(b.0), a.1.min(b.1)));
        println!("at rest: {:.3} ms a picture", best(&mut t, &mut c, 16_667).1);
        let (x, y) = at(Key::Char('g'));
        let mut held = plain();
        held.touch(TOUCH_DOWN, x, y, "");
        let draws = |kb: &Keyboard, c: &mut Canvas| (0..200).map(|_| { let at = Instant::now(); kb.draw(c, &fonts); at.elapsed().as_secs_f64() * 1e3 }).fold(f64::MAX, f64::min);
        println!("the keys: {:.3} ms a picture, with a letter over a finger {:.3}", draws(&plain(), &mut c), draws(&held, &mut c));
        let mut worst = (0.0f64, 0.0f64);
        for letter in [" ", "h", "a", "u", "s", " ", "v", "o", "r"] {
            t.types(letter);
            for _ in 0..12 {
                t.now += Duration::from_micros(16_667);
                let at = Instant::now();
                t.kb.tick_at(t.now);
                let ticked = at.elapsed().as_secs_f64() * 1e3;
                t.kb.draw(&mut c, &fonts);
                worst = (worst.0.max(ticked), worst.1.max(at.elapsed().as_secs_f64() * 1e3));
            }
        }
        println!("while they change: {:.3} ms a picture at worst, {:.3} of that before it is drawn (with what is thought)", worst.1, worst.0);
        fp::look::wear(fp::look::Settings::default());
    }

    /// For the eye: KEYBOARD_LETTERS=DIR writes the row, sixty pictures a second, while a sentence is typed (150 ms a letter), one under the other in columns of 30.
    #[test]
    fn pictures_of_the_letters() {
        let Ok(dir) = std::env::var("KEYBOARD_LETTERS") else { return };
        let _look = fp::look::hold_worn();
        fp::look::wear(fp::look::settings_from(fp::look::PHONE_BASE));
        for (name, text, every) in [("rests", "l     e     a     n     d", 150), ("types", "leandef geht", 150), ("fast", "vorstellung", 90)] {
            let mut t = Types::new(Keyboard::default());
            t.row();
            let mut all = Vec::new();
            for ch in text.chars() {
                let rests = ch == ' ' && name == "rests";
                for n in 0..every / 16 {
                    // (a finger is on each key for half of the time)
                    if !rests && (n == 0 || n == every / 32) {
                        let k = *keys(Page::Letters, false, true).iter().find(|k| k.0 == if ch == ' ' { Key::Space } else { Key::Char(ch) }).unwrap();
                        let kind = if n == 0 { TOUCH_DOWN } else { TOUCH_UP };
                        for key in t.kb.touch_at(kind, fp::px(k.1 + k.3 / 2.0), fp::px(k.2 + k.4 / 2.0), &t.text, t.now) {
                            t.kb.press_at(key, &mut t.text, 400, t.now);
                        }
                        t.kb.shown = None;
                    }
                    all.push(row_of(&mut t, false));
                    t.now += Duration::from_micros(16_667);
                }
            }
            let (rows, columns) = (30, all.len().div_ceil(30));
            let mut out = vec![0xFF80_3030u32; columns * 730 * rows * 104];
            for (n, row) in all.iter().enumerate() {
                let (x, y) = (n / rows * 730, n % rows * 104);
                (0..100).for_each(|k| out[(y + k) * columns * 730 + x..][..720].copy_from_slice(&row[k * 720..][..720]));
            }
            let mut raw = format!("P6 {} {} 255\n", columns * 730, rows * 104).into_bytes();
            raw.extend(out.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
            std::fs::write(format!("{dir}/letters-{name}.ppm"), raw).unwrap();
        }
        fp::look::wear(fp::look::Settings::default());
    }

    /// For the eye: KEYBOARD_ROW=DIR writes the row while the owner's sentence is typed, light and dark.
    #[test]
    fn pictures_of_the_words() {
        let Ok(dir) = std::env::var("KEYBOARD_ROW") else { return };
        let _look = fp::look::hold_worn();
        // (for the canvas: every letter of it, under the finger and after, and the keyboard with no words)
        fp::look::wear(fp::look::settings_from(fp::look::PHONE_BASE));
        for dark in [false, true] {
            let name = if dark { "dark" } else { "light" };
            let f = Typography::load();
            // (from 400 on, a byte a pixel: nothing here has a colour)
            let grey = |kb: &Keyboard, text: &str, field: bool| {
                let mut c = Canvas::new(720, 1600);
                c.fill(c.bounds(), if dark { 0xFF00_0000 } else { 0xFFFF_FFFF });
                if field {
                    let top = tray_top() - 12.0 - 56.0;
                    let style = fp::Style { mono: false, size: 16.0, line: 24.0, weight: 400, tracking_em: 0.0, uppercase: false };
                    c.soft_rect(fp::bounds(8.0, top, 344.0, 56.0), 56.0, if dark { 0xFF17_1717 } else { 0xFFF0_F0F0 });
                    let ink = if dark { 0xFFFF_FFFF } else { 0xFF0F_0F0F };
                    f.label(&mut c, style, text, 32.0, top + 16.0, ink);
                    c.soft_rect(fp::bounds(32.0 + f.width(style, text) + 0.5, top + 18.0, 2.0, 20.0), 2.0, ink);
                }
                if dark { kb.draw_dark(&mut c, &Fonts::faceplate()) } else { kb.draw(&mut c, &Fonts::faceplate()) }
                c.px[800 * 720..].iter().map(|p| *p as u8).collect::<Vec<u8>>()
            };
            let mut none = Keyboard::with_action("send").without_words();
            none.stand();
            std::fs::write(format!("{dir}/none-{name}.gray"), grey(&none, "", false)).unwrap();
            // the film: sixty pictures a second, each with how long it stands (sixtieths), one after the other
            let mut t = Types::new(Keyboard::with_action("send"));
            t.kb.show();
            t.kb.stand();
            t.row();
            let (mut film, mut stands, mut was) = (Vec::new(), Vec::<u32>::new(), Vec::new());
            let mut goes = |t: &mut Types, n: usize| for _ in 0..n {
                t.now += Duration::from_micros(16_667);
                for key in t.kb.tick_at(t.now).0 {
                    t.kb.press_at(key, &mut t.text, 400, t.now);
                }
                let is = grey(&t.kb, &t.text, true);
                if is == was { *stands.last_mut().unwrap() += 1 } else { film.extend_from_slice(&is); stands.push(1); was = is }
            };
            goes(&mut t, 50);
            let said = "leandef geht navh hajsd ";
            for (n, letter) in said.chars().enumerate() {
                let key = if letter == ' ' { Key::Space } else { Key::Char(letter) };
                let k = *keys(Page::Letters, false, true).iter().find(|k| k.0 == key).unwrap();
                for (kind, rests) in [(TOUCH_DOWN, 5), (TOUCH_UP, 5)] {
                    for key in t.kb.touch_at(kind, fp::px(k.1 + k.3 / 2.0), fp::px(k.2 + k.4 / 2.0), &t.text, t.now) {
                        t.kb.press_at(key, &mut t.text, 400, t.now);
                    }
                    goes(&mut t, rests);
                }
                // (a rest before each space, to see what it will write, and after it)
                if letter == ' ' || said[n + 1..].starts_with(' ') { goes(&mut t, if n + 1 == said.len() { 130 } else { 50 }) }
            }
            std::fs::write(format!("{dir}/film-{name}.gray"), film).unwrap();
            std::fs::write(format!("{dir}/film-{name}.txt"), stands.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(" ")).unwrap();
        }
        for which in ["own", "round"] {
            fp::look::wear(fp::look::settings_from(&[fp::look::PHONE_BASE, &[("keyboard", which)]].concat()));
            for dark in [false, true] {
                let mut t = Types::new(Keyboard::with_action("send"));
                for (n, part) in ["", "leandef", " ", "geht", " na", "vh", " ", "hajsd", " ", "vorstellungsgesprach", " ", "sounds goid", " to me i thi"].iter().enumerate() {
                    if n == 9 || n == 11 {
                        t = Types::new(Keyboard::with_action("send"));
                    }
                    t.types(part);
                    t.row();
                    let mut c = Canvas::new(720, 1600);
                    c.fill(c.bounds(), if dark { 0xFF00_0000 } else { 0xFFFF_FFFF });
                    if dark { t.kb.draw_dark(&mut c, &Fonts::faceplate()) } else { t.kb.draw(&mut c, &Fonts::faceplate()) }
                    let mut raw = format!("P6 720 {} 255\n", 1600 - TOP + 40).into_bytes();
                    raw.extend(c.px[(TOP as usize - 40) * 720..].iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
                    std::fs::write(format!("{dir}/row-{which}-{}-{n:02}.ppm", if dark { "dark" } else { "light" }), raw).unwrap();
                }
            }
        }
        fp::look::wear(fp::look::Settings::default());
    }

    /// For the eye: KEYBOARD_SHOTS=DIR writes both keyboards, light and dark, at rest and with a letter under the finger.
    #[test]
    fn pictures_of_both() {
        let Ok(dir) = std::env::var("KEYBOARD_SHOTS") else { return };
        let _look = fp::look::hold_worn();
        for which in ["own", "round"] {
            fp::look::wear(fp::look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("keyboard", which)]));
            for dark in [false, true] {
                let mut c = Canvas::new(720, 2 * HEIGHT as usize * 2 + 200);
                c.fill(c.bounds(), if dark { 0xFF00_0000 } else { 0xFFFF_FFFF });
                let mut own = Canvas::new(720, 1600);
                for (n, page) in [Page::Letters, Page::Emoji].into_iter().enumerate() {
                    let mut kb = Keyboard { page, action: Some("send"), ..Keyboard::default() };
                    if n == 0 {
                        kb.shown = Some((Key::Char('g'), None));
                        kb.pressed = Some(Key::Char('g'));
                    }
                    own.fill(own.bounds(), if dark { 0xFF00_0000 } else { 0xFFFF_FFFF });
                    if dark { kb.draw_dark(&mut own, &Fonts::faceplate()) } else { kb.draw(&mut own, &Fonts::faceplate()) }
                    let (from, high) = (TOP as usize - 80, HEIGHT as usize * 2 + 80);
                    let to = n * (high + 20);
                    c.px[to * 720..(to + high) * 720].copy_from_slice(&own.px[from * 720..(from + high) * 720]);
                }
                let mut raw = format!("P6 {} {} 255\n", c.w, c.h).into_bytes();
                raw.extend(c.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
                std::fs::write(format!("{dir}/{which}-{}.ppm", if dark { "dark" } else { "light" }), raw).unwrap();
            }
        }
        fp::look::wear(fp::look::Settings::default());
    }

    /// How long a picture of it takes (KEYBOARD_COST=1).
    #[test]
    fn what_a_picture_of_it_costs() {
        if std::env::var("KEYBOARD_COST").is_err() { return }
        let _look = fp::look::hold_worn();
        fp::look::wear(fp::look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio")]));
        let mut c = Canvas::new(720, 1600);
        let mut kb = Keyboard::default();
        kb.stand();
        let fonts = Fonts::faceplate();
        kb.draw_dark(&mut c, &fonts);
        let at = Instant::now();
        for _ in 0..100 { kb.draw_dark(&mut c, &fonts) }
        let mut said = format!("KEYS {:?}\n", at.elapsed() / 100);
        let at = Instant::now();
        for _ in 0..100 { c.fill(Rect::new(0, TOP, 720, 1600), 0xff00_0000) }
        said += &format!("FILL {:?}\n", at.elapsed() / 100);
        let at = Instant::now();
        for _ in 0..1000 { std::hint::black_box(likely("What is th")); }
        said += &format!("LIKELY {:?}\n", at.elapsed() / 1000);
        std::fs::write(std::env::var("KEYBOARD_COST").unwrap(), said).unwrap();
        fp::look::wear(fp::look::Settings::default());
    }

    /// For the canvas (KEYBOARD_FILM=DIR): both keyboards on their tray, by day and in the dark, and how far up they are in every picture of coming and going.
    #[test]
    fn a_film_of_it_coming_and_going() {
        let Ok(dir) = std::env::var("KEYBOARD_FILM") else { return };
        let _look = fp::look::hold_worn();
        for which in ["own", "round"] {
            fp::look::wear(fp::look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("keyboard", which)]));
            for (name, dark, word) in [("light", false, "search"), ("dark", true, "send"), ("return", false, "return")] {
                let mut t = Types::new(Keyboard::with_action(word));
                t.kb.show();
                t.kb.stand();
                t.row();
                let kb = t.kb;
                let mut c = Canvas::new(720, 1600);
                c.fill(c.bounds(), if dark { 0xFF00_0000 } else { 0xFFFF_FFFF });
                if dark { kb.draw_dark(&mut c, &Fonts::faceplate()) } else { kb.draw(&mut c, &Fonts::faceplate()) }
                let mut raw = format!("P6 720 {} 255\n", 1600 - TOP).into_bytes();
                raw.extend(c.px[TOP as usize * 720..].iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
                std::fs::write(format!("{dir}/tray-{which}-{name}.ppm"), raw).unwrap();
            }
        }
        let (mut kb, mut now, mut said) = (Keyboard::default(), crate::frame::time(), String::new());
        for up in [true, false] {
            crate::frame::stands_at(Some(now));
            if up { kb.show() } else { kb.hide() }
            let mut way = Vec::new();
            while kb.moving() {
                now += Duration::from_micros(16_667);
                crate::frame::stands_at(Some(now));
                kb.advance(now);
                way.push(format!("{:.4}", kb.up()));
            }
            said += &format!("{} [{}]\n", if up { "comes" } else { "goes" }, way.join(","));
        }
        crate::frame::stands_at(None);
        std::fs::write(format!("{dir}/way.txt"), said).unwrap();
        fp::look::wear(fp::look::Settings::default());
    }

    /// The owner, 28 December: "for closing the keyboard the animation is feeling rigid and not smooth". Coming, going and turned round in the middle, what stands on it keeps its distance to it in every picture, what makes room for it has
    /// done as much of its way as it, nothing passes its place, and turning it keeps the speed it had: from picture to picture that changes little.
    #[test]
    fn what_stands_on_it_and_what_makes_room_for_it_go_with_it() {
        let _look = fp::look::hold_worn();
        for way in [HEIGHT, FOOT_WAY, HEIGHT + 20.0] {
            let mut kb = Keyboard::default().travels(way);
            let (mut now, mut page) = (crate::frame::time(), Rides::default());
            crate::frame::stands_at(Some(now));
            let mut off = 0.0;
            // (up; and before it is there down; and before that is done up again; then down to the end)
            for (up, pictures) in [(true, 9), (false, 7), (true, 90), (false, 90)] {
                if up { kb.show() } else { kb.hide() }
                page.sends(off, if up { 120.0 } else { 0.0 }, &kb);
                let (mut last, mut speed) = (kb.up(), None::<f32>);
                for k in 0..pictures {
                    now += Duration::from_micros(16_667);
                    crate::frame::stands_at(Some(now));
                    kb.advance(now);
                    off = page.now(&kb).unwrap_or(off);
                    // (a key that stands 12 over the glass's foot at rest)
                    let field = 788.0 - way * kb.up();
                    assert!((kb.top() - field - (TOP as f32 / fp::SCALE - (788.0 - way))).abs() <= 0.26, "{way} {up} {k}: {} {field}", kb.top());
                    assert!((off - 120.0 * kb.up()).abs() < 0.05, "{way} {up} {k}: {off} at {}", kb.up());
                    assert!((0.0..=1.0).contains(&kb.up()));
                    let goes = kb.up() - last;
                    if let Some(was) = speed {
                        assert!((goes - was).abs() < 0.05, "{way} {up} {k}: from {was} to {goes} in one picture");
                    }
                    (last, speed) = (kb.up(), Some(goes));
                }
            }
            assert!(!kb.moving() && kb.up() == 0.0 && page.now(&kb).is_none());
        }
        crate::frame::stands_at(None);
        // (somebody who wants nothing to move)
        fp::look::wear(fp::look::settings_from(&[("reduce", "on")]));
        let mut kb = Keyboard::default();
        kb.show();
        assert!(!kb.moving() && kb.up() == 1.0);
        fp::look::wear(fp::look::Settings::default());
    }

    #[test]
    fn it_rises_on_the_glide_without_a_bounce_and_the_large_key_moves_with_it() {
        let kb = Keyboard::default();
        // an application that never moves it has it standing
        assert_eq!((kb.up(), kb.in_view()), (1.0, true));
        let mut kb = Keyboard::default();
        // (from the instant the glide begins at: the frame clock's, as below)
        let t0 = crate::frame::time();
        kb.show();
        assert!(kb.up() < 0.01);
        let (open, close) = (COMES, GOES);
        let (mut last, mut t) = (0.0, 0.0);
        let (mut first, mut at_response) = (None, None);
        while kb.moving() && t < 2.0 {
            t += 1.0 / 120.0;
            kb.advance(t0 + Duration::from_secs_f32(t));
            assert!(kb.up() >= last && kb.up() <= 1.0, "no bounce");
            if first.is_none() && t >= 1.0 / 60.0 {
                first = Some(kb.up());
            }
            if at_response.is_none() && t >= open {
                at_response = Some(kb.up());
            }
            last = kb.up();
        }
        // from rest: under a tenth of the way at the first frame, nine tenths or more after one
        // response (0.40 s), all of it within two
        assert!(first.is_some_and(|v| v < 0.1), "{first:?}");
        assert!(at_response.is_some_and(|v| v >= 0.9), "{at_response:?}");
        assert!(kb.up() == 1.0 && t < 2.0 * open, "{t}");
        // down on the closing glide, on its own response (0.36 s); from the instant the glide
        // begins at, the frame clock's (it is on the panel's grid, up to a frame before now: from
        // `Instant::now()` the first 16 ms were up to 32 and it was under 0.9 now and then)
        let t1 = crate::frame::time();
        kb.hide();
        kb.advance(t1 + Duration::from_millis(16));
        assert!(kb.up() > 0.9 && kb.up() < 1.0, "{}", kb.up());
        kb.advance(t1 + Duration::from_secs_f32(close));
        assert!(kb.up() <= 0.1 && kb.moving(), "{}", kb.up());
        // asked again on its way, it does not begin again
        let mid = kb.up();
        kb.hide();
        assert!((kb.up() - mid).abs() < 0.02);
        kb.show();
        // the key above it: a module at rest, a control's height up; the room under it is the same all the way
        assert_eq!((key_height(81.0, 0.0), key_height(81.0, 1.0), key_height(81.0, 0.5)), (81.0, 48.0, 64.5));
        assert_eq!((foot(0.0), foot(1.0)), (device::HANDSET.safe_bottom, device::HANDSET.safe_bottom));
        kb.hide();
        assert!(kb.moving() && kb.sunk.target == 1.0);
    }

    #[test]
    fn a_finger_that_slides_off_the_top_writes_nothing_even_if_it_comes_back() {
        let mut kb = Keyboard::default();
        let (qx, qy) = at(Key::Char('g'));
        kb.touch(TOUCH_DOWN, qx, qy, "");
        // up and back down again, the way a finger slides: in small steps
        let high = TOP - fp::px(120.0);
        let steps = 40;
        for k in (1..=steps).chain((0..steps).rev()) {
            assert!(kb.touch(TOUCH_MOVE, qx, qy + (high - qy) * k / steps, "").is_empty());
        }
        assert!(kb.touch(TOUCH_UP, qx, qy, "").is_empty());
    }

    #[test]
    fn a_held_space_bar_leads_the_caret_where_an_application_wants_it() {
        let (x, y) = at(Key::Space);
        // as ever: it is written as the finger comes down, and holding it does nothing
        let mut kb = plain();
        assert_eq!(kb.touch(TOUCH_DOWN, x, y, ""), vec![Key::Space]);
        assert_eq!((kb.tick_at(Instant::now() + Duration::from_secs(2)).0, kb.lead()), (vec![], None));
        assert!(kb.touch(TOUCH_UP, x, y, "").is_empty());
        // asked for, a short one is written as it lifts, and in its order with a second thumb
        let mut kb = plain().leading();
        assert!(kb.touch(TOUCH_DOWN, x, y, "").is_empty());
        assert_eq!(kb.touch(TOUCH_UP, x, y, ""), vec![Key::Space]);
        let (gx, gy) = at(Key::Char('g'));
        kb.touch(TOUCH_DOWN, x, y, "");
        assert_eq!(kb.touch(TOUCH_MOVE, gx, gy - fp::px(1.0), ""), if (gx - x).abs() as f32 > SECOND_FINGER * fp::SCALE || (gy - y).abs() as f32 > SECOND_FINGER * fp::SCALE { vec![Key::Space] } else { vec![] });
        assert_eq!(kb.touch(TOUCH_UP, gx, gy, "").len(), 1);
        // held it leads, says how far the finger went, and writes nothing
        let mut kb = plain().leading();
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        kb.touch_at(TOUCH_DOWN, x, y, "", ms(0));
        kb.touch_at(TOUCH_MOVE, x + 6, y, "", ms(40));
        assert_eq!(kb.next_tick(), Some(ms(350) - HEARS), "it wakes for it");
        assert_eq!((kb.tick_at(ms(350) - HEARS), kb.lead(), kb.next_tick()), ((vec![], false), None, Some(ms(350))), "first it hears what waits");
        assert_eq!((kb.tick_at(ms(350)), kb.lead()), ((vec![], true), Some((0.0, 0.0))));
        // (what a finger does that rests is not a way)
        kb.touch_at(TOUCH_MOVE, x + 10, y + 3, "", ms(400));
        assert_eq!(kb.lead(), Some((0.0, 0.0)));
        // (a finger goes from place to place)
        for n in 1..=7 {
            assert!(kb.touch_at(TOUCH_MOVE, x + 6 - fp::px(29.0) * n, y, "", ms(400 + 8 * n as u64)).is_empty());
        }
        assert_eq!(kb.lead(), Some((-200.0, 0.0)));
        for n in 1..=10 {
            kb.touch_at(TOUCH_MOVE, x + 6 - fp::px(203.0), y - fp::px(30.0) * n, "", ms(460 + 6 * n as u64));
        }
        assert_eq!(kb.lead(), Some((-200.0, -300.0)), "wherever it goes, above the keys too");
        assert_eq!((kb.touch_at(TOUCH_UP, x, y, "", ms(530)), kb.lead()), (vec![], None));
        // its letters go meanwhile, and are back after it
        (0..60).for_each(|n| drop(kb.tick_at(ms(540 + 16 * n))));
        assert_eq!((kb.bare.value, kb.next_tick()), (0.0, None));
        kb.touch_at(TOUCH_DOWN, x, y, "", ms(3000));
        kb.tick_at(kb.next_tick().unwrap());
        kb.tick_at(kb.next_tick().unwrap());
        assert!(kb.lead().is_some());
        kb.cancel();
        assert_eq!((kb.lead(), kb.touch_at(TOUCH_UP, x, y, "", ms(3500))), (None, vec![]));
    }

    /// The owner, 27 December 2026: "the curosr somteims is atuoamtically swithcing when you just very slightly tap the spacebar".
    #[test]
    fn a_space_bar_leads_only_a_finger_that_stays_where_it_came_down() {
        let (x, y) = at(Key::Space);
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        let held = |from: (i32, i32), to: (i32, i32)| {
            let mut kb = plain().leading();
            kb.touch_at(TOUCH_DOWN, from.0, from.1, "", ms(0));
            kb.touch_at(TOUCH_MOVE, to.0, to.1, "", ms(100));
            // (and back again: once it went, it is no finger that stays)
            kb.touch_at(TOUCH_MOVE, from.0, from.1, "", ms(200));
            (1..60).for_each(|n| drop(kb.tick_at(ms(16 * n))));
            let led = kb.lead().is_some();
            (led, kb.touch_at(TOUCH_UP, from.0, from.1, "", ms(1000)))
        };
        assert_eq!(held((x, y), (x + fp::px(7.9), y)), (true, vec![]));
        // one that lifts right after that, and has led nothing, was a slow tap
        for (lifts, wrote) in [(340, vec![Key::Space]), (420, vec![Key::Space]), (590, vec![Key::Space]), (700, vec![])] {
            let mut kb = plain().leading();
            kb.touch_at(TOUCH_DOWN, x, y, "", ms(0));
            (1..lifts / 8).for_each(|n| drop(kb.tick_at(ms(8 * n))));
            kb.touch_at(TOUCH_MOVE, x + 3, y - 2, "", ms(lifts - 4));
            assert_eq!((kb.touch_at(TOUCH_UP, x + 3, y - 2, "", ms(lifts)), kb.lead()), (wrote, None), "after {lifts} ms");
        }
        assert_eq!(held((x, y), (x + fp::px(8.5), y)), (false, vec![Key::Space]), "nothing is led and the space is written, however long it stays");
        assert_eq!(held((x, y), (x - fp::px(60.0), y)), (false, vec![Key::Space]));
        // an application that was busy for a while hears first that the finger has lifted
        let mut kb = plain().leading();
        kb.touch_at(TOUCH_DOWN, x, y, "", ms(0));
        assert_eq!((kb.tick_at(ms(900)), kb.lead()), ((vec![], false), None));
        assert_eq!(kb.touch_at(TOUCH_UP, x, y, "", ms(901)), vec![Key::Space]);
        // in the middle of a word, right after another key, it takes longer
        let (gx, gy) = at(Key::Char('g'));
        for (after, leads) in [(200, 750), (340, 750), (360, 350)] {
            let mut kb = plain().leading();
            kb.touch_at(TOUCH_DOWN, gx, gy, "", ms(0));
            kb.touch_at(TOUCH_UP, gx, gy, "", ms(50));
            let down = 50 + after;
            kb.touch_at(TOUCH_DOWN, x, y, "", ms(down));
            let first = (0..1000).find(|n| {
                kb.tick_at(ms(down + n));
                kb.lead().is_some()
            });
            assert!(first.is_some_and(|n| (leads..leads + 3).contains(&n)), "{after} ms after a key: {first:?}");
        }
    }

    #[test]
    fn over_the_edge_of_the_space_bar_it_is_still_the_space_bar_and_on_a_letter_it_is_that_letter() {
        let (x, y) = at(Key::Space);
        let r = layout(Page::Letters, false, true).into_iter().find(|k| k.0 == Key::Space).unwrap().1;
        let slide = |from: (i32, i32), way: &[(i32, i32)]| {
            let mut kb = Keyboard::default().leading();
            let mut out = kb.touch(TOUCH_DOWN, from.0, from.1, "");
            let mut last = from;
            for to in way {
                // (in steps, as a finger slides)
                for n in 1..=12 {
                    out.extend(kb.touch(TOUCH_MOVE, last.0 + (to.0 - last.0) * n / 12, last.1 + (to.1 - last.1) * n / 12, ""));
                }
                last = *to;
            }
            assert!(out.is_empty(), "nothing before it lifts");
            kb.touch(TOUCH_UP, last.0, last.1, "")
        };
        // up into the gap under the letters, down into the glass's edge, over the key beside it
        for to in [(x, r.y0 - fp::px(7.0)), (x, r.y1 + fp::px(20.0)), (r.x0 - fp::px(20.0), y), (r.x1 + fp::px(30.0), y)] {
            assert_eq!(slide((x, y), &[to]), vec![Key::Space], "{to:?}");
        }
        assert_eq!(slide((x, r.y0 + 2), &[(x, r.y0 - fp::px(7.0))]), vec![Key::Space], "from its very edge, too");
        // a finger that goes to a letter means that, wherever it goes on to; and back on the bar it is a space again
        let (b, m) = (at(Key::Char('b')), at(Key::Char('m')));
        assert_eq!([slide((x, y), &[b]), slide((x, y), &[b, m]), slide((x, y), &[b, (x, y)])], [vec![Key::Char('b')], vec![Key::Char('m')], vec![Key::Space]]);
        // off the top nothing is written
        assert_eq!(slide((x, y), &[(x, TOP - fp::px(120.0))]), vec![]);
        // a letter's own finger never becomes a space, as ever
        assert_eq!(slide(b, &[(b.0, y)]), vec![Key::Char('b')]);
    }

    /// Hands that differ from tap to tap, the same in every run.
    struct Hands(u64);
    impl Hands {
        fn next(&mut self) -> f32 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (self.0 >> 40) as f32 / (1u64 << 24) as f32
        }
        fn from(&mut self, a: f32, b: f32) -> f32 {
            a + (b - a) * self.next()
        }
    }
    /// Somebody who writes in a field, with an application round it that turns once every 16 ms.
    struct Writes {
        kb: Keyboard,
        field: crate::select::Field,
        text: String,
        f: Typography,
        cv: Canvas,
        now: Instant,
        turned: Instant,
        /// What the keyboard gave, and whether the caret was ever led.
        keys: Vec<Key>,
        led: bool,
    }
    impl Writes {
        fn new(before: &str, after: &str) -> Writes {
            let now = crate::frame::time() + Duration::from_secs(1);
            let mut w = Writes { kb: plain().leading(), field: crate::select::Field::new(4000), text: format!("{before}{after}"), f: Typography::load(), cv: Canvas::new(720, 200), now, turned: now, keys: Vec::new(), led: false };
            w.turn();
            // the caret stands where one wants it: a finger that stays leads it there
            let x = 20.0 + w.f.width(fp::t().label, before);
            w.field.touch(&mut w.text, TOUCH_DOWN, x, 60.0);
            for _ in 0..40 {
                w.turn();
            }
            w.field.touch(&mut w.text, TOUCH_MOVE, x + 0.5, 60.0);
            w.field.touch(&mut w.text, TOUCH_UP, x + 0.5, 60.0);
            w.turn();
            assert_eq!(w.field.before(&w.text), before);
            w
        }
        fn turn(&mut self) {
            let (keys, _) = self.kb.tick_at(self.now);
            self.press(keys);
            self.led |= self.kb.lead().is_some();
            self.field.step_at(&self.text, &self.kb, self.now);
            let Writes { field, text, f, cv, .. } = self;
            field.around(cv, f, text, |_| crate::select::here(f, fp::t().label, text, 20.0, 50.0, 4000.0));
            self.turned = self.now;
        }
        fn press(&mut self, keys: Vec<Key>) {
            for key in keys {
                self.field.press(&mut self.kb, key, &mut self.text, 4000);
                self.keys.push(key);
            }
        }
        /// The panel says where a finger is (points), `after` ms later; the application turns meanwhile, as it does.
        fn touch(&mut self, kind: u16, (x, y): (f32, f32), after: u64) {
            for _ in 0..after {
                self.now += Duration::from_millis(1);
                if self.now >= self.turned + Duration::from_millis(16) {
                    self.turn();
                }
            }
            let before = self.field.before(&self.text).to_string();
            let keys = self.kb.touch_at(kind, fp::px(x), fp::px(y), &before, self.now);
            self.press(keys);
        }
        /// A tap of so many ms, from `at` to `to`. Where it lifted.
        fn tap(&mut self, at: (f32, f32), to: (f32, f32), ms: u64) {
            self.touch(TOUCH_DOWN, at, 0);
            for n in 1..=ms / 8 {
                let k = n as f32 / (ms / 8) as f32;
                self.touch(TOUCH_MOVE, (at.0 + (to.0 - at.0) * k, at.1 + (to.1 - at.1) * k), 8);
            }
            self.touch(TOUCH_UP, to, ms % 8);
        }
    }
    /// What the panel says of fingers, moment by moment (ms), told to an application that takes `draws` ms for a picture, and hears nothing meanwhile: all that waited then (`all`), or one thing for each
    /// turn. What the glass knows it knows at once. Afterwards 600 ms go by.
    fn told_late(w: &mut Writes, says: &[(u64, u16, (f32, f32))], draws: u64, all: bool) {
        use crate::device::glass::TOLD;
        let (from, mut end) = (w.now, 0);
        let ms = |n: u64| from + Duration::from_millis(n);
        let (mut heard, mut at) = (0, 0);
        while at < end || heard < says.len() {
            let glass = says.iter().take_while(|s| s.0 <= at).filter(|s| s.1 != TOUCH_MOVE).last();
            TOLD.set(glass.map(|s| (s.1 == TOUCH_DOWN, ms(s.0))));
            w.now = ms(at).max(w.now);
            w.turn();
            // (a picture is made: its time goes by)
            at += draws;
            w.now = ms(at);
            let waits = says.iter().skip(heard).take_while(|s| s.0 <= at).count();
            if waits > 0 {
                end = at + 600;
            }
            for &(_, kind, to) in says.iter().skip(heard).take(if all { waits } else { waits.min(1) }) {
                w.touch(kind, to, 0);
                heard += 1;
            }
        }
        TOLD.set(None);
        // (a tap that came all at once is seen for a moment)
        w.now += SEEN;
        w.turn();
        assert_eq!((w.kb.pressed, w.kb.shown, w.kb.held.map(|h| h.key), w.kb.next_tick()), (None, None, None, None), "nothing is left of any key");
    }

    /// The owner, 28 December: "when tapping the letters on the keyboard it is just stuck there. and cursor jumps around". Two hundred letters with two thumbs, the next one down before the last one is up, as the
    /// panel tells of that (the first one's lift and the second one's landing in one breath), and as one that knows only one finger does (it leaps); to an application that is quick, and to one that is slow and
    /// hears late. All of it is written in its order, the caret is behind it, it never went anywhere by itself, and no key is left.
    #[test]
    fn two_hundred_letters_with_two_thumbs_are_all_there_and_no_key_stays() {
        let mut hands = Hands(26);
        let words = "the quick brown fox jumps over the lazy dog and packs my box with five dozen liquor jugs while a wizard makes toxic brew for the evil queen and jack both thumbs down on the glass at once all day long and it goes on";
        assert!(words.len() > 200);
        for leaps in [false, true] {
            for (draws, all) in [(8, true), (60, true), (140, true), (30, false)] {
                let mut w = Writes::new("", "");
                let (mut says, mut at) = (Vec::new(), 0);
                let key = |c: char| if c == ' ' { Key::Space } else { Key::Char(c) };
                let mut last = None;
                for (n, c) in words.chars().enumerate() {
                    let to = on(key(c), &mut hands, 10.0);
                    // (one that leaps by less than two keys is the same finger, as far as such a panel knows: there it lifts between them)
                    let two = leaps && last.is_some_and(|(x, y): (f32, f32)| (to.0 - x).hypot(to.1 - y) > SECOND_FINGER + 2.0);
                    if let Some(from) = last.filter(|_| !two) {
                        says.push((at, TOUCH_UP, from));
                    }
                    says.push((at, if two { TOUCH_MOVE } else { TOUCH_DOWN }, to));
                    // it rests, and rolls a little
                    for k in 1..=3 {
                        says.push((at + 14 * k, TOUCH_MOVE, (to.0 + 0.4 * k as f32, to.1 - 0.5)));
                    }
                    at += 55 + n as u64 % 5 * 6;
                    last = Some((to.0 + 1.2, to.1 - 0.5));
                }
                says.push((at, TOUCH_UP, last.unwrap()));
                told_late(&mut w, &says, draws, all);
                assert_eq!((w.text.as_str(), w.field.at(&w.text), w.led), (words, words.len(), false), "leaps {leaps}, {draws} ms a picture, all at once {all}");
            }
        }
    }

    /// A tap is a tap, however late the application hears that it is over: the space bar does not lead the caret away meanwhile, and delete takes one letter.
    #[test]
    fn a_busy_application_does_not_make_a_long_press_of_a_tap() {
        let mut hands = Hands(3);
        for all in [true, false] {
            for draws in [16, 120, 420, 900] {
                let mut w = Writes::new("one two", " three");
                let (space, back) = (on(Key::Space, &mut hands, 12.0), on(Key::Back, &mut hands, 8.0));
                let mut says = Vec::new();
                for (n, to) in [space, back, back, space].into_iter().enumerate() {
                    let at = 1000 * n as u64;
                    says.push((at, TOUCH_DOWN, to));
                    says.extend((1..9).map(|k| (at + 8 * k, TOUCH_MOVE, (to.0 + k as f32 * 0.6, to.1))));
                    says.push((at + 80, TOUCH_UP, (to.0 + 5.0, to.1)));
                }
                told_late(&mut w, &says, draws, all);
                assert_eq!((w.text.as_str(), w.led), ("one tw  three", false), "{draws} ms a picture, all at once {all}");
            }
        }
        // one that is really held does what it did, and stops where the finger has gone
        let mut w = Writes::new("a word that goes away", "");
        let back = on(Key::Back, &mut hands, 8.0);
        told_late(&mut w, &[(0, TOUCH_DOWN, back), (625, TOUCH_UP, back)], 200, true);
        assert_eq!(w.text, "a word that goes a", "one, and then at 0.50 and 0.56, before it had time to hear");
    }

    /// The lift went to somebody else, or nobody said it: the key does not stay, writes nothing, and what comes next is only that.
    #[test]
    fn a_lift_that_never_comes_leaves_no_key_behind() {
        use crate::device::glass::TOLD;
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        for key in [Key::Char('g'), Key::Back, Key::Space, Key::Go, Key::Shift] {
            let mut kb = plain().leading();
            let (x, y) = at(key);
            TOLD.set(Some((true, ms(0))));
            kb.touch_at(TOUCH_DOWN, x, y, "", ms(0));
            assert!(!kb.tick_at(ms(40)).1 && kb.pressed == Some(key));
            TOLD.set(Some((false, ms(60))));
            let due = kb.next_tick().expect("it asks to be woken");
            assert_eq!(due, ms(60) + LOST);
            assert!(kb.pressed.is_some() && kb.tick_at(ms(200)).0.is_empty() && kb.pressed.is_some(), "the word of it may be on its way");
            assert_eq!(kb.tick_at(due), (vec![], true), "{key:?}");
            assert_eq!((kb.pressed, kb.shown, kb.lead()), (None, None, None));
            assert_eq!(kb.tick_at(ms(9000)).0, vec![], "and no delete runs on");
            let (x, y) = at(Key::Char('d'));
            TOLD.set(Some((true, ms(9000))));
            assert_eq!(kb.touch_at(TOUCH_DOWN, x, y, "", ms(9000)), vec![]);
            assert_eq!(kb.touch_at(TOUCH_UP, x, y, "", ms(9040)), vec![Key::Char('d')]);
            TOLD.set(None);
        }
    }

    /// Closed with a finger on it (a message was sent, a page came): when it comes again no key is down, and a delete that was held has not gone on meanwhile.
    #[test]
    fn closed_with_a_key_down_it_comes_back_with_none() {
        let t0 = Instant::now();
        for key in [Key::Char('g'), Key::Back] {
            let mut kb = Keyboard::default();
            kb.stand();
            let (x, y) = at(key);
            kb.touch_at(TOUCH_DOWN, x, y, "", t0);
            kb.hide();
            assert_eq!((kb.pressed, kb.shown), (None, None));
            assert_eq!(kb.tick_at(t0 + Duration::from_secs(5)).0, vec![], "{key:?}");
            // (the lift comes after all)
            assert_eq!(kb.touch_at(TOUCH_UP, x, y, "", t0 + Duration::from_secs(5)), vec![]);
            kb.stand();
            assert_eq!((kb.pressed, kb.shown), (None, None));
        }
    }

    /// A finger that rests is told of a hundred times a second: there is another picture only where a key goes down, is left for another one, or comes up.
    #[test]
    fn a_finger_that_rests_on_a_key_asks_for_no_picture() {
        let _look = fp::look::hold_worn();
        let (mut kb, mut c, fonts) = (plain(), Canvas::new(720, 1600), Fonts::faceplate());
        kb.tick();
        let mut draw = |kb: &Keyboard| {
            let had = kb.is_drawn();
            kb.draw_dark(&mut c, &fonts);
            assert!(kb.is_drawn());
            !had
        };
        assert!(draw(&kb));
        let (x, y) = at(Key::Char('g'));
        kb.touch(TOUCH_DOWN, x, y, "");
        assert!(draw(&kb), "it goes down");
        for n in 0..8 {
            kb.touch(TOUCH_MOVE, x + n, y - n / 2, "");
            assert!(!draw(&kb));
        }
        let (h, y) = at(Key::Char('h'));
        kb.touch(TOUCH_MOVE, h, y, "");
        assert!(draw(&kb), "another one");
        kb.touch(TOUCH_UP, h, y, "");
        assert!(draw(&kb), "it is up");
        std::thread::sleep(SEEN + Duration::from_millis(5));
        kb.tick();
        assert!(draw(&kb), "and its letter goes");
        assert!(!draw(&kb));
    }

    /// One key touched for so long, over a glass that has sixty pictures a second and begins one so long after the finger came: in how many pictures the key is pressed (its letter over it, where it has one), and how long after the lift
    /// (milliseconds) the first one without it is there.
    fn seen(key: Key, stays: u64, begins: u64) -> (usize, f32) {
        let (_, r) = layout(Page::Letters, false, true).into_iter().find(|(k, _)| *k == key).unwrap();
        let (x, y) = ((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2);
        let (mut kb, start) = (plain().leading(), Instant::now());
        let up = |kb: &Keyboard| kb.shown.is_some_and(|s| s.0 == key) || kb.pressed == Some(key);
        let mut pictures = 0;
        // (a quarter of a millisecond each)
        for n in 0..4 * (stays + 400) {
            let now = start + Duration::from_micros(250 * n);
            if n == 0 { kb.touch_at(TOUCH_DOWN, x, y, "", now); }
            if n == 4 * stays { kb.touch_at(TOUCH_UP, x, y, "", now); }
            kb.tick_at(now);
            let at = n as f32 / 4.0 - begins as f32;
            if at >= 0.0 && (at / 16.667).floor() != ((at - 0.25) / 16.667).floor() {
                if up(&kb) {
                    pictures += 1;
                } else if n >= 4 * stays {
                    return (pictures, n as f32 / 4.0 - stays as f32);
                }
            }
        }
        panic!("it never goes");
    }

    /// The owner, 28 December 2026: "when just tapping a button the feedback that the letter pops up and holds there is too long. On holding a letter yes, that's good, but for just tapping it should be faster and stay there less long".
    /// It is there in the first picture of the touch and as long as the finger is; after the lift it is gone in the next picture there is, 0 to 16 ms later (61 to 76 before), but for a tap so short that nobody would have seen it. The grey of
    /// the key goes with it, and the keys without a letter do the same (a tap of 10 ms on the space bar was seen in one picture or none).
    #[test]
    fn a_tapped_letter_is_there_as_long_as_the_finger_is() {
        for stays in [5, 10, 20, 35, 50, 70, 90, 120, 200, 600] {
            for key in [Key::Char('g'), Key::Space, Key::Back, Key::Shift] {
                let all: Vec<(usize, f32)> = (0..17).map(|begins| seen(key, stays, begins)).collect();
                let least = |of: &dyn Fn(&(usize, f32)) -> f32| all.iter().map(of).fold(f32::MAX, f32::min);
                let most = |of: &dyn Fn(&(usize, f32)) -> f32| all.iter().map(of).fold(0.0, f32::max);
                let (few, many, soon, late) = (least(&|a| a.0 as f32), most(&|a| a.0 as f32), least(&|a| a.1), most(&|a| a.1));
                println!("{key:?} {stays} ms: {few} to {many} pictures, gone {soon:.0} to {late:.0} ms after the lift");
                let longer = SEEN.as_millis() as f32 - stays as f32;
                assert!(few >= 2.0 && late <= longer.max(0.0) + 17.0, "{key:?} {stays}: {few} pictures, {late} ms");
            }
        }
    }

    /// One thumb after the other, or both: there is never more than one letter over the keys, and the one before has gone as the next one comes.
    #[test]
    fn the_next_letter_takes_the_place_of_the_one_before() {
        let start = Instant::now();
        let ms = |n: u64| start + Duration::from_millis(n);
        let mut kb = plain().leading();
        let ((ax, ay), (bx, by)) = (at(Key::Char('g')), at(Key::Char('o')));
        let shown = |kb: &Keyboard| (kb.shown.map(|s| s.0), kb.is_down(Key::Char('g')), kb.is_down(Key::Char('o')));
        // a very short tap, and the next one while the first would still be seen
        kb.touch_at(TOUCH_DOWN, ax, ay, "", ms(0));
        kb.touch_at(TOUCH_UP, ax, ay, "", ms(12));
        assert_eq!(shown(&kb), (Some(Key::Char('g')), true, false));
        kb.touch_at(TOUCH_DOWN, bx, by, "g", ms(20));
        assert_eq!(shown(&kb), (Some(Key::Char('o')), false, true));
        // the other thumb lands while this one still rests
        assert_eq!(kb.touch_at(TOUCH_MOVE, ax, ay, "g", ms(60)), [Key::Char('o')]);
        assert_eq!(shown(&kb), (Some(Key::Char('g')), true, false));
        // held it stays, slid onto the next key it goes along, and goes with the finger
        kb.tick_at(ms(900));
        assert_eq!(shown(&kb), (Some(Key::Char('g')), true, false));
        kb.touch_at(TOUCH_UP, ax, ay, "go", ms(901));
        assert_eq!((kb.shown, kb.pressed, kb.next_tick()), (None, None, None));
    }

    /// A key's box in points, and a place on it, no nearer to its edge than so.
    fn on(key: Key, hands: &mut Hands, edge: f32) -> (f32, f32) {
        let (_, r) = layout(Page::Letters, false, true).into_iter().find(|(k, _)| *k == key).unwrap();
        let [x0, y0, x1, y1] = [r.x0, r.y0, r.x1, r.y1].map(|v| v as f32 / fp::SCALE);
        (hands.from(x0 + edge, x1 - edge), hands.from(y0 + edge, y1 - edge))
    }

    /// The owner, 27 December 2026: "the curosr somteims is atuoamtically swithcing when you just very slightly tap the spacebar". Taps as people make them: 40 to 180 ms,
    /// and up to 9 points of way on the glass, from anywhere on the bar in any direction.
    #[test]
    fn hundreds_of_taps_on_the_space_bar_are_a_space_each_and_none_moves_the_caret() {
        let mut hands = Hands(27);
        let mut w = Writes::new("the tide comes", " in at noon");
        // (a second one soon after the first ends the sentence, as ever)
        let wrote = |before: &str, now: &str| now == format!("{before} ") || now == format!("{}. ", before.trim_end());
        for n in 0..600 {
            w.keys.clear();
            let (before, after) = (w.field.before(&w.text).to_string(), w.text[w.field.before(&w.text).len()..].to_string());
            let (at, way, turn) = (on(Key::Space, &mut hands, 0.6), hands.from(0.0, 9.0), hands.from(0.0, std::f32::consts::TAU));
            let ms = hands.from(40.0, 180.0) as u64;
            w.tap(at, (at.0 + way * turn.cos(), at.1 + way * turn.sin()), ms);
            assert_eq!(w.keys, [Key::Space], "tap {n}: {ms} ms, {way} points from {at:?}");
            assert!(wrote(&before, w.field.before(&w.text)), "{:?}", w.field.before(&w.text));
            assert_eq!(&w.text[w.field.before(&w.text).len()..], after, "the caret stands right behind it");
            // now and then a letter follows, or a pause
            w.now += Duration::from_millis(hands.from(20.0, 700.0) as u64);
            if hands.next() < 0.4 {
                let at = on(Key::Char('a'), &mut hands, 9.0);
                w.tap(at, at, 60);
            }
        }
        assert!(!w.led, "and it never led it");
        // slower than anybody means to tap, and still a space each
        for ms in (350..580).step_by(23) {
            w.keys.clear();
            let (before, at, way) = (w.field.before(&w.text).to_string(), on(Key::Space, &mut hands, 6.0), hands.from(0.0, 6.0));
            let after = w.text[before.len()..].to_string();
            w.now += Duration::from_millis(900);
            w.tap(at, (at.0 + way, at.1), if way > 2.5 { ms.min(340) } else { ms });
            assert!(w.keys == [Key::Space] && wrote(&before, w.field.before(&w.text)) && w.text.ends_with(&after), "{ms} ms: {:?}", w.keys);
        }
        // a panel that never says that the finger lifted: the next key is where the caret was, and the caret does not fly off with it
        for next in ['p', 'h', 'q'] {
            let (before, at) = (w.field.before(&w.text).to_string(), on(Key::Space, &mut hands, 12.0));
            let after = w.text[before.len()..].to_string();
            w.touch(TOUCH_DOWN, at, 900);
            let to = on(Key::Char(next), &mut hands, 12.0);
            w.touch(TOUCH_MOVE, to, 1400);
            w.touch(TOUCH_UP, to, 60);
            let now = w.field.before(&w.text);
            assert!(wrote(&before, now.trim_end_matches(|c: char| c.eq_ignore_ascii_case(&next))) && w.text.ends_with(&after), "{now:?}");
        }
    }

    /// Two thumbs, the second one down before the first is up: one panel says that the first lifted and the second came down, the other only that the finger is somewhere else.
    #[test]
    fn a_space_in_the_middle_of_fast_typing_is_a_space_whichever_way_the_panel_tells_of_the_second_thumb() {
        const SAID: &str = "we go down to the sea and swim until noon then back again in a boat";
        let key = |c: char| if c == ' ' { Key::Space } else { Key::Char(c) };
        for jumps in [false, true] {
            for run in 0..20 {
                let mut hands = Hands(1000 + run);
                let mut w = Writes::new("", "");
                let all: Vec<char> = SAID.chars().collect();
                let mut held: Option<(f32, f32)> = None;
                for (n, &c) in all.iter().enumerate() {
                    let at = on(key(c), &mut hands, 8.0);
                    match held {
                        // (it is seen where the second one is: the first has gone, for all the panel says)
                        Some(_) if jumps => w.touch(TOUCH_MOVE, at, 4),
                        Some(was) => {
                            w.touch(TOUCH_UP, was, 4);
                            w.touch(TOUCH_DOWN, at, 0);
                        }
                        None => w.touch(TOUCH_DOWN, at, hands.from(30.0, 90.0) as u64),
                    }
                    // it rolls a little while it is down
                    let to = (at.0 + hands.from(-3.0, 3.0), at.1 + hands.from(-3.0, 3.0));
                    w.touch(TOUCH_MOVE, to, hands.from(15.0, 60.0) as u64);
                    // the next one comes before it lifts, if it is one the panel can tell from a finger that slides
                    let far = all.get(n + 1).is_some_and(|next| {
                        let ((a, b), space) = (([c, *next].map(|c| on(key(c), &mut Hands(1), 14.0))).into(), c == ' ' || *next == ' ');
                        let (a, b): ((f32, f32), (f32, f32)) = (a, b);
                        !jumps || space && c != *next || (a.0 - b.0).hypot(a.1 - b.1) > SECOND_FINGER + 24.0
                    });
                    held = (far && hands.next() < 0.7).then_some(to);
                    if held.is_none() {
                        w.touch(TOUCH_UP, to, 8);
                    }
                }
                if let Some(at) = held {
                    w.touch(TOUCH_UP, at, 20);
                }
                assert_eq!((w.text.as_str(), w.led), (SAID, false), "run {run}, jumps: {jumps}");
            }
        }
    }

    #[test]
    fn a_finger_that_rolls_as_it_lifts_leaves_the_caret_where_it_led_it() {
        let (x, y) = at(Key::Space);
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        let led = |ends: &[(u64, f32)]| {
            let mut kb = Keyboard::default().leading();
            kb.touch_at(TOUCH_DOWN, x, y, "", ms(0));
            kb.tick_at(ms(340));
            kb.tick_at(ms(360));
            for n in 1..=40 {
                kb.touch_at(TOUCH_MOVE, x - fp::px(n as f32), y, "", ms(360 + 8 * n));
            }
            let mut t = 680;
            for &(after, by) in ends {
                t += after;
                kb.touch_at(TOUCH_MOVE, x - fp::px(40.0 - by), y, "", ms(t));
            }
            kb.touch_at(TOUCH_UP, x, y, "", ms(t + 8));
            // (one turn of the application, in which it asks; and one in which it is over)
            let wakes = kb.next_tick().is_some();
            kb.tick_at(ms(t + 9));
            let stays = kb.lead();
            assert!(wakes || stays.is_none());
            kb.tick_at(ms(t + 20));
            assert_eq!((kb.lead(), kb.touch_at(TOUCH_DOWN, x, y, "", ms(t + 900))), (None, vec![]));
            stays
        };
        assert_eq!(led(&[(300, 2.0), (8, 4.5)]), Some((-37.0, 0.0)), "it rested, and what it did then was the lifting");
        assert_eq!(led(&[(300, 12.0), (8, 24.0)]), None, "a real way is one");
        assert_eq!(led(&[]), None, "one that lifts as it goes stops where it is");
    }

    #[test]
    fn the_key_at_the_foot_is_done_as_the_finger_lifts_and_not_if_it_slid_off() {
        let (x, y) = at(Key::Go);
        let mut kb = Keyboard::with_action("send").without_words();
        assert_eq!((kb.touch(TOUCH_DOWN, x, y, "hi"), kb.pressed), (vec![], Some(Key::Go)));
        kb.touch(TOUCH_MOVE, x + 5, y - 7, "hi");
        assert_eq!((kb.pressed, kb.touch(TOUCH_UP, x, y, "hi"), kb.pressed), (Some(Key::Go), vec![Key::Go], None));
        // off it, it is let go of, also where the finger comes back or ends on a letter
        for ends in [(x, y), at(Key::Char('m')), at(Key::Space)] {
            kb.touch(TOUCH_DOWN, x, y, "hi");
            for n in (0..=10).chain((0..10).rev()) {
                assert!(kb.touch(TOUCH_MOVE, x, y - fp::px(6.0) * n, "hi").is_empty());
            }
            for n in 1..=12 {
                assert!(kb.touch(TOUCH_MOVE, x + (ends.0 - x) * n / 12, y + (ends.1 - y) * n / 12, "hi").is_empty());
            }
            assert_eq!((kb.pressed, kb.touch(TOUCH_UP, ends.0, ends.1, "hi")), (None, vec![]), "{ends:?}");
        }
        // with another thumb already on the next letter it is done before that
        kb.touch(TOUCH_DOWN, x, y, "hi");
        let (hx, hy) = at(Key::Char('h'));
        assert_eq!((kb.touch(TOUCH_DOWN, hx, hy, "hi"), kb.touch(TOUCH_UP, hx, hy, "")), (vec![Key::Go], vec![Key::Char('h')]));
    }

    #[test]
    fn a_jump_above_the_tray_is_not_a_second_thumb() {
        let mut kb = Keyboard::default();
        let (x, y) = at(Key::Char('v'));
        kb.touch(TOUCH_DOWN, x, y, "");
        // the swipe Home's finger leaving upward in one report
        assert!(kb.touch(TOUCH_MOVE, x, TOP - fp::px(300.0), "").is_empty());
        assert!(kb.touch(TOUCH_UP, x, TOP - fp::px(300.0), "").is_empty());
    }

    #[test]
    fn while_it_rises_a_touch_is_read_where_the_keys_are_drawn() {
        let mut kb = Keyboard::default();
        kb.show();
        kb.sunk.set(0.5);
        let (x, y) = at(Key::Char('g'));
        let drawn = y + fp::px(HEIGHT * 0.5);
        kb.touch(TOUCH_DOWN, x, drawn, "");
        assert_eq!(kb.touch(TOUCH_UP, x, drawn, ""), vec![Key::Char('g')]);
    }

    #[test]
    fn every_printable_character_can_be_typed() {
        let mut typed = std::collections::HashSet::new();
        for page in [Page::Letters, Page::Numbers, Page::Symbols] {
            for (key, r) in layout(page, false, true) {
                assert!(r.x0 >= 0 && r.x1 <= W as i32, "{key:?} is off screen");
                if let Key::Char(c) = key {
                    typed.insert(c);
                    typed.insert(c.to_ascii_uppercase());
                }
            }
        }
        typed.insert(' ');
        for b in 32u8..127 {
            assert!(typed.contains(&(b as char)), "{:?} cannot be typed", b as char);
        }
    }

    #[test]
    fn keys_are_found_where_they_are_drawn() {
        let k = Keyboard::default();
        for (key, r) in layout(Page::Letters, false, true) {
            assert_eq!(k.key_at((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2), Some(key));
        }
        assert_eq!(k.key_at(360, 900), None);
    }

    #[test]
    fn no_touch_on_the_tray_is_lost() {
        let k = Keyboard::default();
        // the gap between q and w, the room beside the second row, the padding at the foot
        let (qx, qy) = at(Key::Char('q'));
        assert!(matches!(k.key_at(qx + 32, qy), Some(Key::Char('q' | 'w'))));
        let (ax, ay) = at(Key::Char('a'));
        assert_eq!(k.key_at(ax - 60, ay), Some(Key::Char('a')));
        assert_eq!(k.key_at(360, 1598), Some(Key::Space));
    }

    #[test]
    fn address_keys_are_visible_and_tappable_on_every_page() {
        for page in [Page::Letters, Page::Numbers, Page::Symbols] {
            let keyboard = Keyboard { page, ..Keyboard::address() };
            for key in [Key::Char('.'), Key::Char('/'), Key::Go] {
                let (_, r) = layout(page, true, false).into_iter().rev().find(|(k, _)| *k == key).unwrap();
                assert!(r.x0 >= 0 && r.x1 <= W as i32);
                assert_eq!(keyboard.key_at((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2), Some(key));
            }
        }
    }

    #[test]
    fn shift_capitalises_one_letter_and_lets_go() {
        let mut k = Keyboard::default();
        let mut s = String::new();
        for key in [Key::Shift, Key::Char('a'), Key::Char('b'), Key::Shift, Key::Shift, Key::Char('c'), Key::Shift, Key::Char('d')] {
            k.press(key, &mut s, 63);
        }
        assert_eq!(s, "AbcD");
        k.press(Key::Back, &mut s, 63);
        assert_eq!(s, "Abc");
    }

    /// The keyboard with a finger on `key`, and where the head over it has to be (device pixels).
    fn pressed(key: char, dark: bool) -> (Canvas, Rect, Rect) {
        let (_, r) = layout(Page::Letters, false, true).into_iter().find(|(k, _)| *k == Key::Char(key)).unwrap();
        let mut kb = plain();
        kb.touch(TOUCH_DOWN, (r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2, "");
        let mut c = Canvas::new(720, 1600);
        c.fill(c.bounds(), if dark { 0xFF00_0000 } else { 0xFFFF_FFFF });
        if dark { kb.draw_dark(&mut c, &Fonts::faceplate()) } else { kb.draw(&mut c, &Fonts::faceplate()) }
        let (w, h) = ((2.0 * HEAD.0) as i32, (2.0 * HEAD.1) as i32);
        let x = ((r.x0 + r.x1) / 2 - w / 2).clamp(0, 720 - w);
        let foot = r.y0 - (2.0 * OVER) as i32;
        (c, Rect::new(x, foot - h, x + w, foot), r)
    }
    /// The outline of the letter over a key, against what was measured on the iPhone (how far in from its side, so far over its foot, there), every point within 0.35 of those. The side is straight from 14.5 on.
    #[test]
    fn its_corners_are_the_measured_ones() {
        let _look = fp::look::hold_worn();
        fp::look::wear(fp::look::settings_from(fp::look::PHONE_BASE));
        let there = 402.0 / 360.0;
        // (by day, where it has no line of its own; 'b' has the tray behind both of its lower corners)
        let (c, head, _) = pressed('b', false);
        let tone = |x: i32, y: i32| (c.get(x, y) & 255) as f32;
        let inset = |far: f32, right: bool| {
            // (what a row covers, between the two rows that lie round it)
            let row = |n: i32| {
                let y = head.y1 - 1 - n;
                let behind = tone(if right { head.x1 + 1 } else { head.x0 - 2 }, y);
                (0..40).map(|k| { let x = if right { head.x1 - 1 - k } else { head.x0 + k }; ((tone(x, y) - behind) / (255.0 - behind)).clamp(0.0, 1.0) }).fold(40.0, |a, k| a - k) / 2.0
            };
            let n = far / there * 2.0 - 0.5;
            let (a, k) = (n.floor() as i32, n - n.floor());
            (row(a.max(0)) * (1.0 - k) + row(a + 1) * k) * there
        };
        for (far, want) in [(1.0, 9.3), (2.0, 6.7), (3.0, 5.0), (4.0, 4.0), (5.0, 3.3), (6.0, 2.7), (7.0, 2.0), (7.7, 1.7)] {
            for right in [false, true] {
                let is = inset(far, right);
                assert!((is - want).abs() <= 0.35, "{far} over its foot it is {is} in, there {want}");
            }
        }
        assert!(inset(15.5, false) < 0.4 && inset(15.5, true) < 0.4, "and its side is straight");
        fp::look::wear(fp::look::Settings::default());
    }
    #[test]
    fn letter_popup_outside_a_partial_redraw_leaves_pixels_untouched() {
        let mut c = Canvas::new(720, 1600);
        let before = c.px.to_vec();
        for x in [0., 320.] {
            c.set_clip(fp::bounds(x, 0., 40., 800.));
            head_over(&mut c, &Typography::load(), 160., 550., 40., "o", &LIGHT);
            assert!(c.px[..] == before[..]);
        }
    }

    /// The letter over a finger is a head that lies straight on the keys: no gap and no ring round it, only that it all gets a little darker toward it, by no more than four in a hundred and without an edge. It stays on the glass and is flush
    /// with it at the sides, its letter is in its middle with its line where every letter's is, and the key under it has nearly the tray's tone.
    #[test]
    fn a_letter_stands_over_its_key_in_a_head_that_lies_on_the_keys() {
        let _look = fp::look::hold_worn();
        fp::look::wear(fp::look::settings_from(fp::look::PHONE_BASE));
        for (dark, tones) in [(false, &LIGHT), (true, &DARK)] {
            let mut bare = Canvas::new(720, 1600);
            bare.fill(bare.bounds(), if dark { 0xFF00_0000 } else { 0xFFFF_FFFF });
            if dark { plain().draw_dark(&mut bare, &Fonts::faceplate()) } else { plain().draw(&mut bare, &Fonts::faceplate()) }
            let mut lines = Vec::new();
            for key in ['g', 'q', 'p', 't', 'm', 'b'] {
                let (c, head, r) = pressed(key, dark);
                let is = |x: i32, y: i32| (c.get(x, y) & 255) as i32;
                assert!(head.x0 >= 0 && head.x1 <= 720 && (key != 'q' || head.x0 <= 4) && (key != 'p' || head.x1 >= 716), "{key}: {head:?}");
                // whatever is round it is what was there, a little darker, and darker the nearer
                for n in 1..=44 {
                    for (x, y) in [(head.x0 - n, head.y0 + 60), (head.x1 - 1 + n, head.y0 + 60), (head.x0 + 40, head.y0 - n)] {
                        if !(0..720).contains(&x) || y < 0 { continue }
                        let (was, now) = ((bare.get(x, y) & 255) as f32, is(x, y) as f32);
                        assert!(now <= was && now >= was * 0.96 - 1.0, "{key} {dark}: {n} beside it {was} is {now}");
                    }
                }
                for (x, y) in [(head.x0 + 1, head.y0 + 60), (head.x1 - 2, head.y0 + 60), (head.x0 + 52, head.y1 - 2)] {
                    assert!(is(x, y).abs_diff((tones.head[1] & 255) as i32) <= 2, "{key} {dark}: right inside it has its own tone: {}", is(x, y));
                }
                // the letter: in its middle, and on the one line
                let ink: Vec<(i32, i32)> = (head.y0..head.y1).flat_map(|b| (head.x0..head.x1).map(move |a| (a, b))).filter(|(a, b)| is(*a, *b).abs_diff((tones.ink & 255) as i32) < 60).collect();
                let (l, m) = (ink.iter().map(|p| p.0).min().unwrap(), ink.iter().map(|p| p.0).max().unwrap() + 1);
                assert!((l + m - head.x0 - head.x1).abs() <= 6 && l > head.x0 + 18 && m < head.x1 - 18, "{key}: {l} to {m} in {head:?}");
                if "mbt".contains(key) { lines.push(head.y1 - 1 - ink.iter().map(|p| p.1).max().unwrap()) }
                if key == 'b' {
                    let high = ink.iter().map(|p| p.1).max().unwrap() - ink.iter().map(|p| p.1).min().unwrap() + 1;
                    assert!((high as f32 / 2.0 - 24.1).abs() <= 0.8, "a b is {high} high");
                }
                assert!(is(r.x0 + 10, r.y1 - 20).abs_diff((tones.under.0 & 255) as i32) <= 1, "{key}: its key");
            }
            assert!(lines.iter().max().unwrap() - lines.iter().min().unwrap() <= 1 && (lines[0] as f32 / 2.0 - 17.1).abs() <= 0.8, "{lines:?}");
        }
        fp::look::wear(fp::look::Settings::default());
    }
    /// It is there in all of its size with the first picture after the finger, on another key with the first after that, and gone from one to the next.
    #[test]
    fn a_letter_over_a_key_comes_and_goes_in_one_picture() {
        let _look = fp::look::hold_worn();
        fp::look::wear(fp::look::settings_from(fp::look::PHONE_BASE));
        let picture = |kb: &mut Keyboard, now: Instant| {
            kb.tick_at(now);
            let mut c = Canvas::new(720, 1600);
            kb.draw(&mut c, &Fonts::faceplate());
            c.px.to_vec()
        };
        let mut kb = plain();
        let mut now = Instant::now();
        let rest = picture(&mut kb, now);
        let mut seen = Vec::new();
        for (kind, key) in [(TOUCH_DOWN, 'g'), (TOUCH_MOVE, 'j'), (TOUCH_MOVE, 'b')] {
            let (x, y) = at(Key::Char(key));
            now += Duration::from_millis(16);
            kb.touch_at(kind, x, y, "", now);
            let first = picture(&mut kb, now);
            now += Duration::from_millis(160);
            assert!(first == picture(&mut kb, now) && first != rest && !seen.contains(&first), "{key}: with the first picture it is all there");
            seen.push(first);
        }
        let (x, y) = at(Key::Char('b'));
        kb.touch_at(TOUCH_UP, x, y, "", now);
        let last: Vec<bool> = (0..8).map(|_| { now += Duration::from_millis(16); picture(&mut kb, now) }).map(|p| { assert!(p == rest || p == seen[2], "and nothing in between"); p == rest }).collect();
        assert!(last[7] && last.windows(2).all(|w| w[1] || !w[0]), "{last:?}");
        fp::look::wear(fp::look::Settings::default());
    }
    /// For the eye: KEYBOARD_HEADS=DIR writes the keyboard with a finger on each of q, g, p and b, by day and in the dark.
    #[test]
    fn pictures_of_the_heads() {
        let Ok(dir) = std::env::var("KEYBOARD_HEADS") else { return };
        let _look = fp::look::hold_worn();
        fp::look::wear(fp::look::settings_from(fp::look::PHONE_BASE));
        for dark in [false, true] {
            for key in ['q', 'g', 'p', 'b'] {
                let (c, head, r) = pressed(key, dark);
                let mut raw = format!("P6 720 1600 255\n").into_bytes();
                raw.extend(c.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
                std::fs::write(format!("{dir}/head-{}-{key}.ppm", if dark { "dark" } else { "light" }), raw).unwrap();
                println!("HEAD {key} {dark} {head:?} {r:?}");
            }
        }
        fp::look::wear(fp::look::Settings::default());
    }

    #[test]
    fn a_letter_is_written_when_the_finger_lifts() {
        let mut k = Keyboard::default();
        let (x, y) = at(Key::Char('h'));
        assert!(k.touch(TOUCH_DOWN, x, y, "").is_empty());
        assert_eq!(k.shown.map(|s| s.0), Some(Key::Char('h')), "the letter stands above the finger");
        assert_eq!(k.touch(TOUCH_UP, x, y, ""), vec![Key::Char('h')]);
        // space acts on touch-down
        let (sx, sy) = at(Key::Space);
        assert_eq!(k.touch(TOUCH_DOWN, sx, sy, "h"), vec![Key::Space]);
        assert!(k.touch(TOUCH_UP, sx, sy, "h ").is_empty());
    }

    #[test]
    fn a_finger_that_slides_is_aiming_again() {
        let mut k = Keyboard::default();
        let (x, y) = at(Key::Char('h'));
        let (jx, jy) = at(Key::Char('j'));
        k.touch(TOUCH_DOWN, x, y, "");
        // under 6 px nothing changes
        k.touch(TOUCH_MOVE, x + 8, y, "");
        assert_eq!(k.pressed, Some(Key::Char('h')));
        for step in 1..=6 {
            k.touch(TOUCH_MOVE, x + (jx - x) * step / 6, jy, "");
        }
        assert_eq!(k.touch(TOUCH_UP, jx, jy, ""), vec![Key::Char('j')]);
        // sliding off the top of the tray writes nothing
        k.touch(TOUCH_DOWN, x, y, "");
        for step in 1..=20 {
            k.touch(TOUCH_MOVE, x, y - step * 40, "");
        }
        assert!(k.touch(TOUCH_UP, x, TOP - 400, "").is_empty());
    }

    /// keyboard.js: a key is felt as it goes down, and again as a sliding finger reaches
    /// another letter; nothing as it lifts.
    #[test]
    fn a_key_ticks_as_it_goes_down_and_as_the_finger_slides_onto_another() {
        use crate::faceplate::feel;
        feel::record(true);
        let mut k = Keyboard::default();
        let (x, y) = at(Key::Char('h'));
        let (jx, jy) = at(Key::Char('j'));
        k.touch(TOUCH_DOWN, x, y, "");
        assert_eq!(feel::take(), ["tick"]);
        k.touch(TOUCH_MOVE, x + 8, y, "");
        assert_eq!(feel::take(), Vec::<&str>::new(), "aiming within the key: nothing");
        let mut felt = Vec::new();
        for step in 1..=6 {
            k.touch(TOUCH_MOVE, x + (jx - x) * step / 6, jy, "");
            felt.extend(feel::take());
        }
        assert_eq!(felt, ["tick"], "one letter reached, one tick");
        k.touch(TOUCH_UP, jx, jy, "");
        assert_eq!(feel::take(), Vec::<&str>::new());
        feel::record(false);
    }

    #[test]
    fn a_second_thumb_writes_the_first_letter_at_once() {
        let mut k = Keyboard::default();
        let (tx, ty) = at(Key::Char('t'));
        let (hx, hy) = at(Key::Char('h'));
        k.touch(TOUCH_DOWN, tx, ty, "");
        // a second finger down while the first is still there
        assert_eq!(k.touch(TOUCH_DOWN, hx, hy, ""), vec![Key::Char('t')]);
        assert_eq!(k.touch(TOUCH_UP, hx, hy, "t"), vec![Key::Char('h')]);
        // the same when the handset shows it as one jump of the point
        let (ex, ey) = at(Key::Char('e'));
        let (px, py) = at(Key::Char('p'));
        k.touch(TOUCH_DOWN, ex, ey, "");
        assert_eq!(k.touch(TOUCH_MOVE, px, py, ""), vec![Key::Char('e')]);
        assert_eq!(k.touch(TOUCH_UP, px, py, "e"), vec![Key::Char('p')]);
    }

    #[test]
    fn a_touch_is_weighed_by_what_is_likely_to_come_next() {
        let k = Keyboard::default();
        // on the edge between "r" and "e": after "wat" the likelier letter wins …
        let (rx, ry) = at(Key::Char('r'));
        let (ex, _) = at(Key::Char('e'));
        let edge = (rx + ex) / 2 + 2;
        assert_eq!(k.key_for_text(edge, ry, "wat"), Some(Key::Char('e')));
        // … but a touch in the heart of a key is always that key, so any word can be written
        assert_eq!(k.key_for_text(rx, ry, "wat"), Some(Key::Char('r')));
        // and with `exact` (codes, passwords) nothing is weighed
        let exact = Keyboard { exact: true, ..Keyboard::default() };
        assert_eq!(exact.key_for_text(edge, ry, "wat"), Some(Key::Char('r')));
    }

    #[test]
    fn delete_repeats_while_it_is_held() {
        let mut k = Keyboard::default();
        let (x, y) = at(Key::Back);
        assert_eq!(k.touch(TOUCH_DOWN, x, y, "abc"), vec![Key::Back]);
        assert!(k.next_tick().is_some());
        k.held.as_mut().unwrap().repeat = Some(Instant::now() - Duration::from_millis(130));
        let (keys, _) = k.tick();
        assert_eq!(keys.len(), 3, "one at once and one every 60 ms since");
        k.touch(TOUCH_UP, x, y, "");
        assert!(k.tick().0.is_empty());
    }

    /// Two spaces typed into `text` on `kb`, `apart` from each other.
    fn two_spaces(kb: &mut Keyboard, text: &str, apart: Duration) -> String {
        let mut s = text.to_string();
        let t0 = Instant::now();
        kb.press_at(Key::Space, &mut s, 256, t0);
        kb.press_at(Key::Space, &mut s, 256, t0 + apart);
        s
    }

    const QUICK: Duration = Duration::from_millis(200);

    #[test]
    fn two_quick_spaces_after_a_word_end_the_sentence_and_the_next_letter_is_a_capital() {
        let mut k = plain();
        let mut s = two_spaces(&mut k, "hello", QUICK);
        assert_eq!(s, "hello. ");
        assert_eq!(k.shift, Shift::Once);
        for key in [Key::Char('w'), Key::Char('e')] {
            k.press(key, &mut s, 256);
        }
        assert_eq!(s, "hello. We", "one capital, then it lets go");
        // the full stop ends a sentence once: a third space is a space
        let mut k = plain();
        let mut s = two_spaces(&mut k, "hello", QUICK);
        k.press(Key::Space, &mut s, 256);
        assert_eq!(s, "hello.  ");
    }

    #[test]
    fn two_slow_spaces_are_two_spaces() {
        let mut k = plain();
        assert_eq!(two_spaces(&mut k, "hello", DOUBLE_SPACE + Duration::from_millis(1)), "hello  ");
        assert_eq!(k.shift, Shift::Off);
        // and at the limit it is still a double tap
        assert_eq!(two_spaces(&mut plain(), "hello", DOUBLE_SPACE), "hello. ");
    }

    #[test]
    fn a_short_word_or_one_of_any_script_ends_a_sentence_too() {
        for (text, want) in [("I", "I. "), ("ok 2", "ok 2. "), ("don't", "don't. "), ("well-known", "well-known. "), ("(café", "(café. "),
            ("“naïve", "“naïve. "), ("日本語", "日本語. "), ("ελληνικά", "ελληνικά. "), ("line\nend", "line\nend. ")] {
            assert_eq!(two_spaces(&mut plain(), text, QUICK), want, "{text:?}");
        }
    }

    #[test]
    fn never_after_punctuation_more_spaces_an_address_a_path_or_code() {
        for text in ["", " ", "hi  ", "Hi!", "end.", "what?", "so,", "(aside)", "\"quoted\"", "see:", "👋", "example.com", "www.violet.io",
            "~/src/app", "C:\\Users", "user@mail", "snake_case", "http://x", "v1.2", "-"] {
            assert_eq!(two_spaces(&mut plain(), text, QUICK), format!("{text}  "), "{text:?}");
        }
    }

    #[test]
    fn codes_passwords_addresses_and_a_bluetooth_keyboard_are_taken_as_typed() {
        let mut exact = Keyboard { exact: true, ..Keyboard::default() };
        assert_eq!(two_spaces(&mut exact, "pass", QUICK), "pass  ");
        assert_eq!(two_spaces(&mut Keyboard::address(), "find", QUICK), "find  ");
        // a hardware keyboard has its own full stop
        let mut k = Keyboard::default();
        let mut s = "hello".to_string();
        k.press(Key::Typed(' '), &mut s, 256);
        k.press(Key::Typed(' '), &mut s, 256);
        assert_eq!(s, "hello  ");
    }

    #[test]
    fn anything_typed_between_the_spaces_lets_the_first_go() {
        let t0 = Instant::now();
        for between in [Key::Back, Key::Char('a'), Key::Typed('b'), Key::Go] {
            let mut k = plain();
            let mut s = "hello".to_string();
            k.press_at(Key::Space, &mut s, 256, t0);
            k.press_at(between, &mut s, 256, t0);
            let before = s.clone();
            k.press_at(Key::Space, &mut s, 256, t0 + QUICK);
            assert_eq!(s, format!("{before} "), "{between:?}");
        }
        // shift and the layer key write nothing, so the double tap goes on through them
        let mut k = plain();
        let mut s = "hello".to_string();
        for key in [Key::Space, Key::Page(Page::Numbers), Key::Page(Page::Letters), Key::Space] {
            k.press_at(key, &mut s, 256, t0);
        }
        assert_eq!(s, "hello. ");
    }

    #[test]
    fn a_letter_from_a_bluetooth_keyboard_takes_the_full_stops_capital() {
        // (PR #353 review) two spaces tapped, a lowercase `w` on Bluetooth, an `o` tapped
        let mut k = plain();
        let mut s = two_spaces(&mut k, "hello", QUICK);
        k.press(Key::Typed('w'), &mut s, 256);
        k.press(Key::Char('o'), &mut s, 256);
        assert_eq!(s, "hello. wo", "the hardware letter keeps its case, the tap is not a capital");
        // a capital on the hardware keyboard is its own too
        let mut k = plain();
        let mut s = two_spaces(&mut k, "hello", QUICK);
        for key in [Key::Typed('W'), Key::Char('e')] {
            k.press(key, &mut s, 256);
        }
        assert_eq!(s, "hello. We");
        // punctuation typed on it leaves the capital owed: `. "Hi`
        let mut k = plain();
        let mut s = two_spaces(&mut k, "hello", QUICK);
        for key in [Key::Typed('"'), Key::Char('h')] {
            k.press(key, &mut s, 256);
        }
        assert_eq!(s, "hello. \"H");
        // and a shift the writer pressed is theirs: a hardware letter does not take it
        let mut k = plain();
        let mut s = String::from("a");
        for key in [Key::Shift, Key::Typed('b'), Key::Char('c')] {
            k.press(key, &mut s, 256);
        }
        assert_eq!(s, "abC");
    }

    #[test]
    fn the_full_stop_keeps_to_the_fields_length() {
        let mut k = plain();
        let mut s = "abc".to_string();
        let t0 = Instant::now();
        assert!(k.press_at(Key::Space, &mut s, 4, t0));
        assert!(!k.press_at(Key::Space, &mut s, 4, t0 + QUICK), "full: nothing changes");
        assert_eq!((s.as_str(), k.shift), ("abc ", Shift::Off));
        let mut s = "abc".to_string();
        k.press_at(Key::Space, &mut s, 5, t0);
        assert!(k.press_at(Key::Space, &mut s, 5, t0 + QUICK));
        assert_eq!(s, "abc. ");
    }

    #[test]
    fn delete_takes_back_the_capital_the_full_stop_brought_but_not_one_pressed() {
        let mut k = plain();
        let mut s = two_spaces(&mut k, "hello", QUICK);
        assert!(k.press(Key::Back, &mut s, 256));
        assert_eq!((s.as_str(), k.shift), ("hello.", Shift::Off));
        // once it is let go, a shift pressed afterwards is the writer's own
        k.press(Key::Shift, &mut s, 256);
        k.press(Key::Back, &mut s, 256);
        assert_eq!((s.as_str(), k.shift), ("hello", Shift::Once));
        // and a shift pressed over the full stop's makes it theirs
        let mut k = plain();
        let mut s = two_spaces(&mut k, "hello", QUICK);
        // (not twice so soon that it locks)
        k.press_at(Key::Shift, &mut s, 256, Instant::now());
        k.press_at(Key::Shift, &mut s, 256, Instant::now() + 2 * DOUBLE_SHIFT);
        k.press(Key::Back, &mut s, 256);
        assert_eq!(k.shift, Shift::Once);
    }

    #[test]
    fn a_word_is_deleted_back_to_the_space_before_it_and_never_further() {
        for (text, want) in [("hello", ""), ("hello world", "hello "), ("hello world   ", "hello "), ("one  two", "one  "), ("   ", ""),
            ("a", ""), ("Hi. There", "Hi. "), ("line\nnext", "line\n"), ("café crème", "café "), ("hi 👋🏽", "hi "), ("日本 語", "日本 "),
            ("x\u{a0}y", "x\u{a0}")] {
            let mut s = text.to_string();
            assert!(delete_word(&mut s), "{text:?}");
            assert_eq!(s, want, "{text:?}");
        }
        let mut empty = String::new();
        assert!(!delete_word(&mut empty) && empty.is_empty());
        assert!(!Keyboard::default().press(Key::BackWord, &mut empty, 256));
    }

    /// What happens by itself happens later than anybody taps: a slow tap is one letter, one delete, one capital.
    #[test]
    fn a_slow_tap_does_a_key_once() {
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        for (key, wrote) in [(Key::Back, vec![Key::Back]), (Key::Char('e'), vec![Key::Char('e')]), (Key::Shift, vec![]), (Key::Space, vec![Key::Space]), (Key::Go, vec![Key::Go])] {
            let (mut kb, (x, y)) = (plain().leading(), at(key));
            let mut out = kb.touch_at(TOUCH_DOWN, x, y, "abc", ms(0));
            for n in 1..=48 {
                out.extend(kb.tick_at(ms(10 * n)).0);
            }
            out.extend(kb.touch_at(TOUCH_UP, x, y, "abc", ms(485)));
            assert_eq!((out, kb.shift), (wrote, if key == Key::Shift { Shift::Once } else { Shift::Off }), "{key:?}");
        }
    }

    #[test]
    fn delete_held_takes_letters_at_first_then_whole_words() {
        let mut k = Keyboard::default();
        let (x, y) = at(Key::Back);
        assert_eq!(k.touch(TOUCH_DOWN, x, y, "text"), vec![Key::Back]);
        let t0 = k.held.unwrap().repeat.unwrap() - REPEAT_AFTER;
        // letters every 60 ms from 500 ms: twenty of them before words begin
        let (keys, _) = k.tick_at(t0 + WORDS_AFTER - Duration::from_millis(1));
        assert_eq!(keys, vec![Key::Back; 20]);
        // from then on a word every 150 ms
        let (keys, _) = k.tick_at(t0 + WORDS_AFTER + 2 * WORD_EVERY);
        assert_eq!(keys, vec![Key::BackWord; 3]);
        assert_eq!(k.next_tick(), Some(t0 + WORDS_AFTER + 3 * WORD_EVERY));
        // lifted, it stops; held again, it starts with letters again
        k.touch(TOUCH_UP, x, y, "");
        assert!(k.tick_at(t0 + Duration::from_secs(10)).0.is_empty());
        k.touch(TOUCH_DOWN, x, y, "text");
        let t1 = k.held.unwrap().repeat.unwrap() - REPEAT_AFTER;
        assert_eq!(k.tick_at(t1 + REPEAT_AFTER).0, vec![Key::Back]);
    }

    #[test]
    fn delete_held_over_any_text_empties_it_and_stops_there() {
        let mut k = Keyboard::default();
        let (x, y) = at(Key::Back);
        let mut s = String::from("Grüße aus 東京 👋🏽, the quick brown fox  jumps\nover the lazy dog. Again and again and again");
        for key in k.touch(TOUCH_DOWN, x, y, &s) {
            k.press(key, &mut s, 256);
        }
        let t0 = k.held.unwrap().repeat.unwrap() - REPEAT_AFTER;
        let mut was = s.chars().count();
        let mut t = t0;
        while t < t0 + Duration::from_secs(30) {
            t += Duration::from_millis(16);
            for key in k.tick_at(t).0 {
                let changed = k.press(key, &mut s, 256);
                assert_eq!(changed, was > 0, "{key:?} at {:?}", t - t0);
                let now = s.chars().count();
                assert!(now < was || was == 0, "each delete takes something while there is text");
                was = now;
            }
        }
        assert!(s.is_empty());
    }
}

/// A Bluetooth keyboard's event as a key of this keyboard, for the same
/// text field: a typed character (EVENT_TEXT), Backspace and Enter. Its
/// other keys and every touch are None.
pub fn from_event(e: &crate::Event) -> Option<Key> {
    #[cfg(all(target_os = "macos", violet_mac_host))]
    mac_synth::mark_handles_hw();
    use crate::device::{KEY_BACKSPACE, KEY_DOWN, KEY_ENTER, TEXT};
    match (e.kind, e.code) {
        (TEXT, _) => char::from_u32(e.value as u32).filter(|c| !c.is_control()).map(Key::Typed),
        (KEY_DOWN, KEY_BACKSPACE) => Some(Key::Back),
        (KEY_DOWN, KEY_ENTER) => Some(Key::Go),
        _ => None,
    }
}

#[cfg(all(target_os = "macos", violet_mac_host))]
pub(crate) mod mac_synth {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;

    use super::{layout, Key, Page, Shift, TOP};
    use crate::canvas::Rect;
    use crate::device::{Event, KEY_BACKSPACE, KEY_DOWN, KEY_ENTER, TEXT};

    static HANDLES_HW: AtomicBool = AtomicBool::new(false);
    static DREW_THIS_FRAME: AtomicBool = AtomicBool::new(false);

    struct DrawnKb {
        page: Page,
        address: bool,
        shift: Shift,
        emoji: bool,
    }

    static ACTIVE_KB: Mutex<Option<DrawnKb>> = Mutex::new(None);

    pub fn mark_handles_hw() {
        HANDLES_HW.store(true, Ordering::Relaxed);
    }

    pub fn record_draw(page: Page, address: bool, shift: Shift, emoji: bool) {
        DREW_THIS_FRAME.store(true, Ordering::Relaxed);
        if let Ok(mut g) = ACTIVE_KB.lock() {
            *g = Some(DrawnKb { page, address, shift, emoji });
        }
    }

    /// Called by `mac_host::Screen::show` after presenting a region.
    /// If the keyboard area was redrawn without calling `Keyboard::draw`, clear `ACTIVE_KB`
    /// so subsequent keystrokes never synthesize phantom touches after the keyboard closes.
    pub fn on_present(r: Rect) {
        let drew = DREW_THIS_FRAME.swap(false, Ordering::Relaxed);
        if !drew && r.y0 <= TOP && r.y1 >= TOP + 200 {
            if let Ok(mut g) = ACTIVE_KB.lock() {
                *g = None;
            }
        }
    }

    fn key_center(page: Page, address: bool, emoji: bool, target: Key) -> Option<(i32, i32)> {
        layout(page, address, emoji)
            .into_iter()
            .find(|(k, _)| *k == target)
            .map(|(_, r)| ((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2))
    }

    pub fn translate(e: &Event) -> Option<Vec<(i32, i32)>> {
        if HANDLES_HW.load(Ordering::Relaxed) {
            return None;
        }
        let mut guard = ACTIVE_KB.lock().ok()?;
        let st = guard.as_mut()?;
        if st.page == Page::Emoji { return None; }
        let mut taps = Vec::new();

        let switch_page = |cur: &mut DrawnKb, want: Page, out: &mut Vec<(i32, i32)>| -> bool {
            if cur.page == want {
                return true;
            }
            if let Some(pt) = key_center(cur.page, cur.address, cur.emoji, Key::Page(want)) {
                out.push(pt);
                cur.page = want;
                return true;
            }
            let mid = if cur.page == Page::Letters { Page::Numbers } else { Page::Letters };
            if let Some(pt1) = key_center(cur.page, cur.address, cur.emoji, Key::Page(mid)) {
                out.push(pt1);
                cur.page = mid;
                if let Some(pt2) = key_center(cur.page, cur.address, cur.emoji, Key::Page(want)) {
                    out.push(pt2);
                    cur.page = want;
                    return true;
                }
            }
            false
        };

        match (e.kind, e.code) {
            (KEY_DOWN, KEY_BACKSPACE) => {
                if let Some(pt) = key_center(st.page, st.address, st.emoji, Key::Back) {
                    taps.push(pt);
                    return Some(taps);
                }
                if switch_page(st, Page::Letters, &mut taps) {
                    if let Some(pt) = key_center(st.page, st.address, st.emoji, Key::Back) {
                        taps.push(pt);
                        return Some(taps);
                    }
                }
                None
            }
            (KEY_DOWN, KEY_ENTER) => {
                key_center(st.page, st.address, st.emoji, Key::Go).map(|pt| vec![pt])
            }
            (TEXT, _) => {
                let ch = char::from_u32(e.value as u32)?;
                if ch == ' ' {
                    return key_center(st.page, st.address, st.emoji, Key::Space).map(|pt| vec![pt]);
                }
                if ch.is_ascii_alphabetic() {
                    if !switch_page(st, Page::Letters, &mut taps) {
                        return None;
                    }
                    let want_upper = ch.is_ascii_uppercase();
                    if want_upper != (st.shift != Shift::Off) {
                        if let Some(sp) = key_center(Page::Letters, st.address, st.emoji, Key::Shift) {
                            taps.push(sp);
                            st.shift = if st.shift == Shift::Off { Shift::Once } else { Shift::Off };
                        }
                    }
                    if let Some(pt) = key_center(Page::Letters, st.address, st.emoji, Key::Char(ch.to_ascii_lowercase())) {
                        taps.push(pt);
                        if st.shift == Shift::Once {
                            st.shift = Shift::Off;
                        }
                        return Some(taps);
                    }
                    return None;
                }
                for page in [st.page, Page::Numbers, Page::Symbols, Page::Letters] {
                    if let Some(pt) = key_center(page, st.address, st.emoji, Key::Char(ch)) {
                        if switch_page(st, page, &mut taps) {
                            taps.push(pt);
                            return Some(taps);
                        }
                    }
                }
                None
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod hardware {
    use super::*;
    #[test]
    fn a_bluetooth_keyboard_types_into_the_same_field() {
        let ev = |kind, code, value| crate::Event { t_us: 0, kind, code, x: 0, y: 0, value };
        let mut k = Keyboard::default();
        let mut text = String::new();
        for e in [ev(8, 0, 'H' as i32), ev(8, 0, 'i' as i32), ev(4, 0x12a, 0), ev(8, 0, '!' as i32), ev(8, 0, 9)] {
            if let Some(key) = from_event(&e) {
                k.press(key, &mut text, 63);
            }
        }
        assert_eq!(text, "H!");
        assert_eq!(from_event(&ev(4, 0x128, 0)), Some(Key::Go));
        assert_eq!(from_event(&ev(1, 0, 0)), None);
    }
}
