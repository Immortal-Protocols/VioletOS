//! The system's keyboard (HANDOFF 5.7; src/components/keyboard.js in the Faceplate
//! reference): four rows on measured proportions, and a touch model in which no touch is
//! lost, a touch is weighed rather than taken at its word, and a letter is written when
//! the finger lifts. Every printable ASCII character can be typed: the reference's two
//! layers and, behind the `#+=` key it draws, the signs they leave out.
use std::cell::OnceCell;
use std::time::{Duration, Instant};

use crate::device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};
use crate::faceplate::{self as fp, interactions::keyboard as ik, tokens::{device, layout as grid, size, space}, Typography};
use crate::{Canvas, Fonts, Rect, W};
mod emoji_picker;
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
    Page(Page),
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
    pub page: Page,
    pub shift: Shift,
    /// Take every touch at its word: codes and passwords.
    pub exact: bool,
    held: Option<Held>,
    /// The letter above the finger stays a moment after the finger has lifted.
    shown: Option<(Key, Instant)>,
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
    /// The arrow on the shift key on its way: how full it is and how large (`tick` moves it; before the first one it rests).
    arrow: Option<(fp::spring::Motion, fp::spring::Motion)>,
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
}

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
    /// The tone of a key on black.
    dark: u32,
}
const OWN: Board = Board { gap: 5.35, key_h: 41.0, row_gap: 10.0, corner: 9.0, over: 10.0, under: 14.0, side_key: 43.4, dark: 0xFF2B_2B2B };
const ROUND: Board = Board { gap: 4.6, key_h: 42.0, row_gap: 8.0, corner: 13.0, over: 14.0, under: 12.0, side_key: 42.5, dark: 0xFF26_2626 };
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
/// How far under the tray's top the first row of keys begins.
pub fn over() -> f32 {
    board().over
}
/// The one this phone wears.
fn board() -> &'static Board {
    if fp::look().is("keyboard", "round") { &ROUND } else { &OWN }
}
/// The letters, and the words and figures on the other keys.
pub const LETTER: f32 = 22.0;
pub const WORD: f32 = ik::FN_LETTER;
/// The letter over a finger (version 14 of the canvas, 396): one soft shape that grows out of its key. Its head is `HEAD` wide and high, with
/// round shoulders of `HEAD_R`, and begins `OVER` over the key; from `NECK.0` over its foot to `NECK.1` under the key's top its sides run into
/// the key's, in one curve each. A letter of `HEAD_LETTER` has 13 round it; the head keeps `EDGE` from the screen's sides.
/// (It was 51 by 50 with corners of 10 and a neck of 10, and stood in a haze. 25 December, the owner: "the keyboard ... can have better,
/// smoother edges and padding on the touch when clicking a letter".)
const HEAD: (f32, f32) = (54.0, 56.0);
const HEAD_R: f32 = 22.0;
const OVER: f32 = 12.0;
const NECK: (f32, f32) = (16.0, 14.0);
const HEAD_LETTER: f32 = 30.0;
const EDGE: f32 = 5.0;
/// A pressed key, and the shape over it: one tone darker than the keys (lighter on the agent's black).
const PRESSED: u32 = 0xFFDE_DEDE;
/// How high it is, whichever of the two it is: they stand in the same room, so no page is laid out anew and nothing over the keys moves when one puts on the other.
pub const HEIGHT: f32 = OWN.height();
const _: () = assert!(OWN.height() == ROUND.height());
pub const TOP: i32 = ((device::HANDSET.height - HEIGHT) * fp::SCALE) as i32;
/// The tray's two top corners (device px): a key's corner plus the room between the keys and
/// the tray's edge (Faceplate c4a31a6), of the rounder one. What is under them is whatever the keyboard is drawn
/// over: a keyboard drawn apart and put in place must have that under its corners first.
pub const TRAY_CORNER: i32 = ((ROUND.corner + ROUND.over) * fp::SCALE) as i32;
/// A thumb lands a little under what it aims at: a touch is read this much higher than it fell.
const LIFT: f32 = 2.0;
/// A finger that has travelled this far since it came down is aiming again.
const AIM: f32 = 6.0;
/// The letter above the finger stays this long after the finger has lifted.
const LINGER: Duration = Duration::from_millis(60);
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
/// Delete that is held goes on by itself from here on. (Until 27 December 2026 after 0.4: a slow tap took two letters. An iPhone waits for 0.5.)
const REPEAT_AFTER: Duration = Duration::from_millis(500);
const REPEAT_EVERY: Duration = Duration::from_millis(60);
/// Delete held this long takes whole words (about twenty letters one at a time first), one
/// every `WORD_EVERY`: slower than letters, so the eye can follow each word go.
const WORDS_AFTER: Duration = Duration::from_millis(1700);
const WORD_EVERY: Duration = Duration::from_millis(150);
/// A second space within this of the first ends the sentence (a double tap's usual limit).
const DOUBLE_SPACE: Duration = Duration::from_millis(500);
/// The handset's touch reports one finger. A second thumb that comes down while the first
/// is still there shows as one jump of the point: farther than this in one step is taken as
/// a second finger (two columns of keys; no finger slides that far between two reports).
const SECOND_FINGER: f32 = 2.0 * OWN.column();
const WORDS: &str = include_str!("faceplate/keyboard_words.txt");

fn tray_top() -> f32 {
    device::HANDSET.height - HEIGHT
}

/// Every key on a page and its rectangle in logical pixels of the screen.
fn keys(page: Page, address: bool, emoji: bool) -> Vec<(Key, f32, f32, f32, f32)> {
    let letters: [&str; 3] = match page {
        Page::Letters => ["qwertyuiop", "asdfghjkl", "zxcvbnm"],
        Page::Numbers => ["1234567890", "-/:;()&@\"", ".,?!'#+"],
        Page::Symbols => ["[]{}%^*=_\\", "|~<>$`", ".,?!'#+"],
        Page::Emoji => return Vec::new(),
    };
    let width = device::HANDSET.width;
    let b = board();
    let (key_w, key_h, gap) = (b.key_w(), b.key_h, b.gap);
    let row_y = |row: usize| tray_top() + b.over + row as f32 * (key_h + b.row_gap);
    let mut out = Vec::new();
    for (row, line) in letters.iter().enumerate().take(2) {
        let count = line.chars().count() as f32;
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
    out
}

/// Every key on the page and where it is, in device pixels (for the tests and the Mac host's
/// typed keys).
#[cfg(any(test, all(target_os = "macos", violet_mac_host)))]
fn layout(page: Page, address: bool, emoji: bool) -> Vec<(Key, Rect)> {
    keys(page, address, emoji).into_iter().map(|(key, x, y, w, h)| (key, fp::bounds(x, y, w, h))).collect()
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
        let p = prior.filter(|_| ch.is_ascii_lowercase()).map_or(0.0, |p| p[ch as usize - 'a' as usize]);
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
/// closes to one small step, so the large key rides on the keyboard's top edge.
pub fn foot(up: f32) -> f32 {
    let safe = device::HANDSET.safe_bottom;
    safe - (safe - space::S8) * up.clamp(0.0, 1.0)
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
/// How far a thing goes that stands on the glass's foot at rest and 8 over the keys' tray then (`foot`).
pub const FOOT_WAY: f32 = HEIGHT - (device::HANDSET.safe_bottom - space::S8);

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
        self.glide(0.0);
    }

    /// Let it fall back under the edge.
    pub fn hide(&mut self) {
        self.shown_once = true;
        if self.page == Page::Emoji { self.page = Page::Letters; self.emoji.cancel_touch(); }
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

    /// What stands on the keys goes so far (points), so they do too: then both keep the same distance all the way. (The keys are off the glass at rest from `HEIGHT` less what is over their first row on.)
    pub fn travels(mut self, px: f32) -> Self {
        self.goes = Some(px);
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

    /// Where its own ground begins now, which is the page's: what goes on under it ends there.
    pub fn edge(&self) -> f32 {
        TOP as f32 / fp::SCALE + fp::snap(self.sunk.value.max(0.0) * (HEIGHT + self.carry))
    }

    /// Stand up at once, with no movement.
    pub fn stand(&mut self) {
        self.shown_once = true;
        self.sunk.set(0.0);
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
    fn waits(&self, key: Key) -> bool { is_letter(key) || key == Key::Go || self.leading && key == Key::Space }

    fn emoji_allowed(&self) -> bool { !self.exact && !self.address && !self.emoji_disabled && crate::emoji::available() }

    /// Exact targets: the key under a point, with no weighing (device pixels).
    pub fn key_at(&self, x: i32, y: i32) -> Option<Key> {
        if y < TOP {
            return None;
        }
        nearest(&keys(self.page, self.address, self.emoji_allowed()), x as f32 / fp::SCALE, y as f32 / fp::SCALE, |_| true)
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
        let all = keys(self.page, self.address, self.emoji_allowed());
        let y = if self.exact { y } else { y - LIFT };
        let hit = nearest(&all, x, y, |_| true)?;
        if is_letter(hit) && self.page == Page::Letters && !self.exact {
            return meant(&all, x, y, likely(context).as_ref()).or(Some(hit));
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
        *caret = text.floor_char_boundary(*caret);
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
                crate::emoji::last_start(&text[..*caret])
            } else {
                crate::text::cluster_ends(&text[*caret..]).next().map(|len| *caret + len)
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
        // (read against the keys where they are drawn: while the tray rises they are lower)
        let (x, y) = (x as f32 / fp::SCALE, y as f32 / fp::SCALE - self.drop());
        if self.page == Page::Emoji {
            if !self.emoji_allowed() { self.page = Page::Letters; }
            else {
                return match self.emoji.touch(kind, x, y) {
                    Some(Key::Page(page)) => { self.page = page; Vec::new() }
                    Some(key) => vec![key],
                    None => Vec::new(),
                };
            }
        }
        let mut out = Vec::new();
        match kind {
            TOUCH_DOWN => self.down(x, y, context, now, &mut out),
            TOUCH_MOVE => {
                let Some(mut held) = self.held else { return out };
                let step = (x - held.last.0).hypot(y - held.last.1);
                if self.led.is_some() {
                    // (a finger goes from place to place. One that is on another key at once is another one, and the panel has not said that the first had lifted: that
                    // was a tap, and the caret stays where it is. It flew off, by twice as far as the two keys are apart)
                    if step > SECOND_FINGER && y >= tray_top() {
                        out.extend(held.key.filter(|_| !held.aimed));
                        self.held = None;
                        self.down(x, y, context, now, &mut out);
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
                let all = keys(self.page, self.address, self.emoji_allowed());
                // a space bar is left only on a letter: a thumb that rolls over its edge still means it
                let (rests, on) = (held.space && !held.aimed, key_on(&all, x, y));
                let reaches = rests && on.is_some_and(is_letter);
                let hops = step > HOPS && (reaches || !held.aimed && held.key.is_some_and(is_letter) && on == Some(Key::Space));
                // (only a touch that lands on the tray is a second thumb: one that jumps above it
                // is the same finger sliding away, and types nothing)
                if (step > SECOND_FINGER || hops) && y >= tray_top() {
                    // a second thumb: the letter under the first is written at once
                    self.down(x, y, context, now, &mut out);
                    return out;
                }
                held.last = (x, y);
                let far = (x - held.from.0).hypot(y - held.from.1);
                held.leads = held.leads.filter(|_| far <= STILL);
                if held.key == Some(Key::Go) {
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
                            fp::feel::haptic("tick");
                        }
                    }
                }
                self.held = Some(held);
                self.pressed = held.key;
                if let Some(key) = held.key.filter(|k| is_letter(*k)) {
                    self.shown = Some((key, now + Duration::from_secs(3600)));
                } else if held.aimed {
                    self.shown = None;
                }
            }
            TOUCH_UP => {
                let held = self.held.take();
                self.lifted = held.map(|_| now).or(self.lifted);
                if self.led.is_some() && !held.is_some_and(|h| h.only_slow(now)) {
                    self.lift(now);
                } else if let Some(key) = held.and_then(|h| h.key).filter(|k| self.waits(*k)) {
                    out.push(key);
                    self.shown = Some((key, now + LINGER)).filter(|_| is_letter(key));
                    self.led = None;
                }
                self.pressed = None;
            }
            _ => {}
        }
        out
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

    fn down(&mut self, x: f32, y: f32, context: &str, now: Instant, out: &mut Vec<Key>) {
        // the letter still under a finger is written first, so fast typing never drops or swaps
        if let Some(held) = self.held.take() {
            out.extend(held.key.filter(|k| self.waits(*k)));
            self.lifted = Some(now);
        }
        (self.led, self.lifts) = (None, 0);
        self.way.clear();
        // (what has just been written counts for the weighing of this touch)
        let written: String = out.iter().filter_map(|k| match k { Key::Char(c) => Some(*c), Key::Space => Some(' '), _ => None }).collect();
        let Some(key) = self.read(x, y, &format!("{context}{written}")) else { return };
        // every key is felt as it goes down (keyboard.js: one tick on pointerdown)
        fp::feel::haptic("tick");
        let mut held = Held { key: Some(key), from: (x, y), last: (x, y), aimed: false, repeat: None, words: None, gone: false, space: false, since: None, leads: None, sure: false };
        self.pressed = Some(key);
        self.shown = None;
        match key {
            Key::Shift => {
                self.shift = if self.shift == Shift::Off { Shift::Once } else { Shift::Off };
                self.auto_shift = false;
            }
            Key::Page(Page::Emoji) => {
                self.page = Page::Emoji;
                self.emoji.open();
                self.pressed = None;
                return;
            }
            Key::Page(page) => self.page = page,
            Key::Char(_) => self.shown = Some((key, now + Duration::from_secs(3600))),
            Key::Back => {
                out.push(key);
                held.repeat = Some(now + REPEAT_AFTER);
                held.words = Some(now + WORDS_AFTER);
            }
            Key::Space if self.leading => {
                let types = self.lifted.is_some_and(|at| now.saturating_duration_since(at) < LEAD_AFTER);
                held.space = true;
                held.leads = Some(now + LEAD_AFTER + if types { LEAD_LATER } else { Duration::ZERO } - HEARS);
            }
            Key::Go => {}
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
        if self.emoji_open() { return self.emoji.tick_at(now); }
        let mut out = Vec::new();
        let mut redraw = false;
        if let Some(held) = self.held.as_mut() {
            // letters at first, then whole words: each repeat is one or the other, by when it falls
            while let Some(at) = held.repeat.filter(|at| *at <= now) {
                let words = held.words.is_some_and(|from| at >= from);
                out.push(if words { Key::BackWord } else { Key::Back });
                held.repeat = Some(at + if words { WORD_EVERY } else { REPEAT_EVERY });
            }
        }
        if self.held.is_none() && self.shown.is_some_and(|(_, until)| until <= now) {
            self.shown = None;
            redraw = true;
        }
        // a held space bar: from here on the finger leads the caret, once it is sure that there still is one
        if let Some(held) = self.held.as_mut().filter(|h| h.leads.is_some_and(|at| at <= now)) {
            if held.sure {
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
        redraw |= self.turn_arrow(now);
        (out, redraw)
    }

    /// The arrow on the shift key follows the shift: it fills from its middle and swings once, or empties. True while it moves.
    fn turn_arrow(&mut self, now: Instant) -> bool {
        use fp::spring::Motion;
        let on = if self.shift == Shift::Off { 0.0 } else { 1.0 };
        let (full, size) = self.arrow.get_or_insert_with(|| (Motion::at(on), Motion::at(1.0)));
        if full.target != on {
            if fp::look().settings.is("reduce", "on") {
                full.set(on);
                size.set(1.0);
                return true;
            }
            full.aim_at(on, now);
            if on > 0.0 {
                size.set(ARROW_SMALL);
                size.aim_at(1.0, now);
            }
        }
        let moves = full.moving() || size.moving();
        full.advance(now, &ARROW_FILLS, 0.004);
        size.advance(now, &ARROW_SWINGS, 0.002);
        moves
    }
    fn arrow_moves(&self) -> bool {
        self.arrow.is_some_and(|(full, size)| full.moving() || size.moving())
    }

    /// The finger was taken away with no lift (Home's gesture, the screen lost the front): the
    /// key under it is let go and writes nothing, and a held delete stops.
    pub fn cancel(&mut self) {
        self.emoji.cancel_touch();
        self.held = None;
        self.pressed = None;
        self.shown = None;
        (self.led, self.lifts) = (None, 0);
        self.way.clear();
    }

    /// When `tick` next has something to do, if it has.
    pub fn next_tick(&self) -> Option<Instant> {
        if self.emoji_open() { return self.emoji.next_tick(); }
        let repeat = self.held.and_then(|h| h.repeat);
        let linger = self.shown.filter(|_| self.held.is_none()).map(|(_, until)| until);
        let leads = self.held.and_then(|h| h.leads).or((self.lifts > 0).then(Instant::now));
        let arrow = (self.arrow_moves() || self.bare.moving() || (self.bare.target > 0.5) != self.led.is_some()).then(|| Instant::now() + crate::frame::due().max(Duration::from_millis(2)));
        [repeat, linger, leads, arrow].into_iter().flatten().min()
    }

    /// Apply a key to the text. Returns false for a key that changed nothing.
    pub fn press(&mut self, key: Key, text: &mut String, max: usize) -> bool {
        self.press_at(key, text, max, Instant::now())
    }

    /// Edit just the prefix before the caret, reserving room for the unchanged suffix.
    /// This keeps the existing word delete, emoji and double-space rules in one place.
    pub fn press_with_caret(&mut self, key: Key, text: &mut String, caret: &mut usize, max: usize) -> bool {
        *caret = text.floor_char_boundary(*caret);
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
        // (only a space right after a space ends a sentence)
        let last_space = if key == Key::Space { self.last_space.take() } else { None };
        if !matches!(key, Key::Shift | Key::Page(_)) {
            self.last_space = None;
        }
        // a capital the keyboard chose goes with the full stop that brought it
        if matches!(key, Key::Back | Key::BackWord) && std::mem::take(&mut self.auto_shift) {
            self.shift = Shift::Off;
        }
        match key {
            Key::Char(c) => {
                if text.len() + c.len_utf8() > max {
                    return false;
                }
                let upper = self.page == Page::Letters && self.shift != Shift::Off;
                text.push(if upper { c.to_ascii_uppercase() } else { c });
                self.shift = Shift::Off;
                self.auto_shift = false;
            }
            Key::Space => {
                if text.len() >= max {
                    return false;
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
            Key::Back => return if self.emoji_allowed() { crate::emoji::pop(text) } else { text.pop().is_some() },
            Key::BackWord => return delete_word(text),
            Key::Go => return false,
            Key::Shift => {
                self.shift = if self.shift == Shift::Off { Shift::Once } else { Shift::Off };
                self.auto_shift = false;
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
        let Some((key @ Key::Char(ch), _)) = self.shown else { return };
        let upper = self.page == Page::Letters && self.shift != Shift::Off;
        let all = keys(if self.page == Page::Emoji { Page::Letters } else { self.page }, self.address, self.emoji_allowed());
        let Some(&(_, x, y, w, h)) = all.iter().find(|k| k.0 == key) else { return };
        let fonts = self.typeface.get_or_init(Typography::load);
        let drop = fp::snap(self.drop());
        let shift = c.shift_by(fp::px(drop));
        let text = if upper { ch.to_ascii_uppercase().to_string() } else { ch.to_string() };
        balloon(c, fonts, x, y + drop, w, h, &text, dark);
        c.set_shift_y(shift);
    }
    fn draw_with_appearance(&self, c: &mut Canvas, opposite: bool, grey: bool, letter: bool) {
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
        #[cfg(all(target_os = "macos", violet_mac_host))]
        mac_synth::record_draw(self.page, self.address, self.shift, self.emoji_allowed());
        let fonts = self.typeface.get_or_init(Typography::load);
        // on its way up or down on whole device pixels, its letters moved with their keys pixel
        // for pixel (diag-look: they stepped a logical pixel at a time against them)
        let drop = fp::snap(self.drop());
        let shift = c.shift_by(fp::px(drop));
        // the tray, its two top corners round (Faceplate c4a31a6, the owner: "rounded corners at
        // the top edge instead of just a straight hard edge"): a key's corner plus the room
        // between the keys and the tray's edge, so the tray's corner and the first key's corner
        // are concentric
        let top = fp::px(self.edge().min(TOP as f32 / fp::SCALE + drop));
        let r = TRAY_CORNER;
        // (9 Dec, night, the owner: "on the agent screen the keyboard should have a darker tone, because the
        // agent is dark"; faceplate a9811ff) under the agent's screen, the iPhone's dark keyboard
        let dark = studio && asked_dark;
        // (24 Dec, the owner: "I don't like the keyboard ... it's cut off and it has like a hard edge") only its keys: they stand
        // on the page itself, so there is no panel and no edge. The page's ground is laid under them, for what scrolls there.
        let tray = if dark { DARK.tray } else if studio { crate::faceplate::studio::GROUND } else { ground.recess };
        c.round_rect(Rect::new(0, top, W as i32, top + 2 * r), r as f32, tray);
        c.fill(Rect::new(0, top + r, W as i32, c.bounds().y1), tray);
        if self.emoji_open() {
            let (ink, field, pressed, muted) = if dark { (0xffffffff, board().dark, DARK.pressed, 0xffb8b8b8) }
                else if studio { (0xff000000, crate::faceplate::studio::TILE, 0xffdcdcdc, 0xff707070) }
                else { (boxes.ink_1, boxes.key, boxes.key_pressed, boxes.ink_2) };
            self.emoji.draw(c, fonts, drop, ink, field, pressed, muted);
            c.set_shift_y(shift);
            return;
        }
        let upper = self.page == Page::Letters && self.shift != Shift::Off;
        let page = if self.page == Page::Emoji { Page::Letters } else { self.page };
        let all = keys(page, self.address, self.emoji_allowed());
        let board = board();
        let bare = self.bare.value.clamp(0.0, 1.0);
        for &(key, x, y, w, h) in &all {
            let y = y + drop;
            let down = self.pressed == Some(key);
            // (9 Dec) in Studio shift stays a white key when on, its arrow filled (the iPhone's)
            let strong = key == Key::Go || (key == Key::Shift && self.shift != Shift::Off && !studio);
            let function = !matches!(key, Key::Char(_) | Key::Space);
            let bg = if studio {
                // (9 Dec) the iPhone's: every key white on the grey tray, pressed #D4D4D4, the one black key
                match (strong, down, dark) {
                    (true, true, true) => 0xFFD4D4D4,
                    (true, false, true) => 0xFFFFFFFF,
                    (false, true, true) => DARK.pressed,
                    (false, false, true) => board.dark,
                    (true, true, _) => 0xFF262626,
                    (true, false, _) => 0xFF000000,
                    (false, true, _) => PRESSED,
                    (false, false, _) => crate::faceplate::studio::TILE,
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
            let ink = if dark { if strong { 0xFF000000 } else { 0xFFFFFFFF } } else if studio { if strong { 0xFFFFFFFF } else { 0xFF0F0F0F } } else if strong { ground.on_strong } else if function && down { boxes.on_level } else { boxes.ink_1 };
            // a pressed key is drawn a little smaller and is still the same target
            let k = if down && !studio { 0.94 } else { 1.0 }; // (Studio: no shrink, the callout says it)
            let place = fp::bounds(x + w * (1.0 - k) / 2.0, y + h * (1.0 - k) / 2.0, w * k, h * k);
            if studio { c.soft_rect(place, board.corner * fp::SCALE, bg) } else { c.round_rect(place, ik::CORNER * fp::SCALE, bg) }
            // (while the space bar leads the caret the keys are bare)
            // (a picture goes by its opacity)
            let ink = match key {
                _ if bare <= 0.0 => ink,
                Key::Page(Page::Emoji) if bare >= 0.98 => continue,
                Key::Page(Page::Emoji) => ink & 0xff_ffff | (((1.0 - bare) * 253.0) as u32).max(1) << 24,
                _ => crate::mix(ink, bg, bare) | 0xFF00_0000,
            };
            let (mx, my) = (x + w / 2.0, y + h / 2.0);
            if studio && matches!(key, Key::Shift | Key::Back) {
                if key == Key::Shift {
                    let rests = if self.shift == Shift::Off { 0.0 } else { 1.0 };
                    let (full, size) = self.arrow.map_or((rests, 1.0), |(full, size)| (full.value.clamp(0.0, 1.0), size.value));
                    shift_glyph(c, mx, my, full, size, ink);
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
                Key::Char(ch) if upper => ch.to_ascii_uppercase().encode_utf8(&mut one),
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
            let (style, lift) = if studio { (fp::Style { mono: false, size: if function { WORD } else { LETTER }, line: 24.0, weight: 400, tracking_em: 0.0, uppercase: false }, if function { 0.0 } else { 2.0 }) } // (letters' line box 5.25 under the key's top, as owner-wifi-password measures)
                else if function { (fp::t().caption.into(), 0.0) } else { (fp::t().heading.into(), grid::SEAM_TIGHT / 2.0) };
            fonts.label_mid(c, style, label, x, x + w, my - style.line / 2.0 - lift, ink);
        }
        // the letter under the finger, shown above it: the finger hides the key it is on
        if let Some((key, _)) = self.shown.filter(|_| letter) {
            if studio {
                if let (Some(&(_, x, y, w, h)), Key::Char(ch)) = (all.iter().find(|k| k.0 == key), key) {
                    let text = if upper { ch.to_ascii_uppercase().to_string() } else { ch.to_string() };
                    balloon(c, fonts, x, y + drop, w, h, &text, studio && asked_dark);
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
                    let text = if upper { ch.to_ascii_uppercase().to_string() } else { ch.to_string() };
                    fonts.label_mid(c, fp::t().title, &text, px, px + pw, py + (ph - fp::t().title.line) / 2.0, ground.on_strong);
                }
            }
        }
        c.set_shift_y(shift);
    }
}

const ARROW_FILLS: fp::tokens::Spring = fp::spring::spring(0.18, 1.0);
const ARROW_SWINGS: fp::tokens::Spring = fp::spring::spring(0.32, 0.40);
const ARROW_SMALL: f32 = 0.82;

/// The iPhone's shift: an arrow in a box of 24, its line 1.5 thick (faceplate keyboard.js `.ig`), `full` from 0 (its line alone) to 1
/// (shift is on), `size` 1 at rest. The line and what fills it are worked out as one shape, by how far each dot is from the arrow's edge:
/// it fills from its deepest place towards all sides at once and meets the line everywhere in the same moment; full it ends where the
/// line ended, and no line, no seam and no corner is to be seen in it (25 December).
fn shift_glyph(c: &mut Canvas, mx: f32, my: f32, full: f32, size: f32, ink: crate::canvas::Color) {
    const ARROW: [(f32, f32); 7] = [(0.0, -8.5), (8.5, 0.0), (4.0, 0.0), (4.0, 8.0), (-4.0, 8.0), (-4.0, 0.0), (-8.5, 0.0)];
    /// Half its line, and how deep it is where the filling begins.
    const HALF: f32 = 0.75;
    const DEEP: f32 = 4.9;
    let (s, k) = (fp::SCALE, size.max(0.05));
    // how far (x, y) is outside the arrow; less than nothing: inside it
    let edge = |x: f32, y: f32| {
        let (mut near, mut inside) = (f32::MAX, false);
        for i in 0..ARROW.len() {
            let ((ax, ay), (bx, by)) = (ARROW[i], ARROW[(i + 1) % ARROW.len()]);
            let (dx, dy) = (bx - ax, by - ay);
            let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            near = near.min((x - ax - t * dx).powi(2) + (y - ay - t * dy).powi(2));
            if (ay > y) != (by > y) && x < (bx - ax) * (y - ay) / (by - ay) + ax {
                inside = !inside;
            }
        }
        if inside { -near.sqrt() } else { near.sqrt() }
    };
    let reach = (11.0 * k * s).ceil() as i32;
    let (cx, cy) = ((mx * s).round() as i32, (my * s).round() as i32);
    let mut row = vec![0u8; 2 * reach as usize];
    for dy in -reach..reach {
        for (i, v) in row.iter_mut().enumerate() {
            let (x, y) = (((i as i32 - reach) as f32 + 0.5) / s / k, (dy as f32 + 0.5) / s / k);
            let out = edge(x, y);
            let (line, fill) = (HALF - out.abs(), HALF * full - out - DEEP * (1.0 - full));
            *v = ((0.5 + line.max(fill) * s * k).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        }
        c.blend_row(cx - reach, cy + dy, &row, ink);
    }
}

/// The iPhone's delete: the tag pointing left with its cross.
fn delete_glyph(c: &mut Canvas, mx: f32, my: f32, ink: crate::canvas::Color) {
    let s = fp::SCALE;
    let p = |x: f32, y: f32| ((mx + (x - 12.0)) * s, (my + (y - 12.0)) * s);
    let tag = [p(8.5, 5.0), p(19.5, 5.0), p(21.0, 6.5), p(21.0, 17.5), p(19.5, 19.0), p(8.5, 19.0), p(2.5, 12.0)];
    for i in 0..tag.len() {
        let (a, b) = (tag[i], tag[(i + 1) % tag.len()]);
        c.line(a.0, a.1, b.0, b.1, 1.5 * s, ink);
    }
    for (a, b) in [(p(11.0, 9.2), p(16.6, 14.8)), (p(16.6, 9.2), p(11.0, 14.8))] {
        c.line(a.0, a.1, b.0, b.1, 1.5 * s, ink);
    }
}

/// (9 Dec, night) The iPhone's dark keyboard under the agent's screen (faceplate a9811ff).
/// (The keys' own tone is the board's.)
struct Dark { tray: u32, pressed: u32 }
const DARK: Dark = Dark { tray: 0xFF000000, pressed: 0xFF3E3E3E };

/// The key and the letter over it, one shape in one tone: the head, the two curves into the key, and the key's own foot.
#[allow(clippy::too_many_arguments)]
fn balloon(c: &mut Canvas, fonts: &Typography, kx: f32, ky: f32, kw: f32, kh: f32, text: &str, dark: bool) {
    let s = fp::SCALE;
    let (bw, bh) = HEAD;
    let hx = (kx + kw / 2.0 - bw / 2.0).clamp(EDGE, device::HANDSET.width - EDGE - bw);
    let (ht, hb) = (ky - OVER - bh, ky - OVER);
    let tone = if dark { DARK.pressed } else { PRESSED };
    let (y0, y1) = (((hb - NECK.0) * s).round() as i32, ((ky + NECK.1) * s).round() as i32);
    // the head down to where its sides begin to run in, and the key from where they have arrived
    let clip = c.clip();
    c.set_clip(Rect { y1: y0, ..clip }.intersect(clip));
    c.soft_rect(fp::bounds(hx, ht, bw, bh + 2.0 * HEAD_R), HEAD_R * s, tone);
    c.set_clip(Rect { y0: y1, ..clip }.intersect(clip));
    c.soft_rect(fp::bounds(kx, ky, kw, kh), board().corner * s, tone);
    c.set_clip(clip);
    for y in y0..y1 {
        // 0 at the head, 1 at the key: it leaves the one and meets the other without a bend
        let t = (y as f32 + 0.5 - y0 as f32) / (y1 - y0) as f32;
        let e = t * t * t * (t * (6.0 * t - 15.0) + 10.0);
        let (l, r) = ((hx + (kx - hx) * e) * s, (hx + bw + (kx + kw - hx - bw) * e) * s);
        let (li, ri) = (l.ceil() as i32, r.floor() as i32);
        c.fill(Rect::new(li, y, ri, y + 1), tone);
        c.blend(li - 1, y, tone, li as f32 - l);
        c.blend(ri, y, tone, r - ri as f32);
    }
    let style = fp::Style { mono: false, size: HEAD_LETTER, line: 38.0, weight: 400, tracking_em: 0.0, uppercase: false };
    fonts.label_mid(c, style, text, hx, hx + bw, ht + (bh - style.line) / 2.0, if dark { 0xFFFFFFFF } else { 0xFF000000 });
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let query_y = fp::px(tray_top() + 20.0);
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
        assert_eq!(text, "❤");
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
        for (looks, want, rows) in [(&[][..], own, [10.0, 26.0, 51.0]), (&[("keyboard", "round")], round, [14.0, 24.0, 50.0])] {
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
                for (n, page) in [Page::Letters, Page::Numbers].into_iter().enumerate() {
                    let mut kb = Keyboard { page, action: Some("send"), ..Keyboard::default() };
                    if n == 0 {
                        kb.shown = Some((Key::Char('g'), Instant::now()));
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

    /// The owner, 28 December: "for closing the keyboard the animation is feeling rigid and not smooth". Coming, going and turned round in the middle, what stands on it keeps its distance to it in every picture, what makes room for it has
    /// done as much of its way as it, nothing passes its place, and turning it keeps the speed it had: from picture to picture that changes little.
    #[test]
    fn what_stands_on_it_and_what_makes_room_for_it_go_with_it() {
        let _look = fp::look::hold_worn();
        for way in [HEIGHT, FOOT_WAY, HEIGHT - 10.0] {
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
                    assert!((0.0..=1.0).contains(&kb.up()) && kb.edge() >= kb.top() - 0.26 - (HEIGHT - way).max(0.0));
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
        // the key above it: a module at rest, a control's height up; the room under it 12 to 8
        assert_eq!((key_height(81.0, 0.0), key_height(81.0, 1.0), key_height(81.0, 0.5)), (81.0, 48.0, 64.5));
        assert_eq!((foot(0.0), foot(1.0)), (device::HANDSET.safe_bottom, 8.0));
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
        let mut kb = Keyboard::default();
        assert_eq!(kb.touch(TOUCH_DOWN, x, y, ""), vec![Key::Space]);
        assert_eq!((kb.tick_at(Instant::now() + Duration::from_secs(2)).0, kb.lead()), (vec![], None));
        assert!(kb.touch(TOUCH_UP, x, y, "").is_empty());
        // asked for, a short one is written as it lifts, and in its order with a second thumb
        let mut kb = Keyboard::default().leading();
        assert!(kb.touch(TOUCH_DOWN, x, y, "").is_empty());
        assert_eq!(kb.touch(TOUCH_UP, x, y, ""), vec![Key::Space]);
        let (gx, gy) = at(Key::Char('g'));
        kb.touch(TOUCH_DOWN, x, y, "");
        assert_eq!(kb.touch(TOUCH_MOVE, gx, gy - fp::px(1.0), ""), if (gx - x).abs() as f32 > SECOND_FINGER * fp::SCALE || (gy - y).abs() as f32 > SECOND_FINGER * fp::SCALE { vec![Key::Space] } else { vec![] });
        assert_eq!(kb.touch(TOUCH_UP, gx, gy, "").len(), 1);
        // held it leads, says how far the finger went, and writes nothing
        let mut kb = Keyboard::default().leading();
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
            let mut kb = Keyboard::default().leading();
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
            let mut kb = Keyboard::default().leading();
            kb.touch_at(TOUCH_DOWN, x, y, "", ms(0));
            (1..lifts / 8).for_each(|n| drop(kb.tick_at(ms(8 * n))));
            kb.touch_at(TOUCH_MOVE, x + 3, y - 2, "", ms(lifts - 4));
            assert_eq!((kb.touch_at(TOUCH_UP, x + 3, y - 2, "", ms(lifts)), kb.lead()), (wrote, None), "after {lifts} ms");
        }
        assert_eq!(held((x, y), (x + fp::px(8.5), y)), (false, vec![Key::Space]), "nothing is led and the space is written, however long it stays");
        assert_eq!(held((x, y), (x - fp::px(60.0), y)), (false, vec![Key::Space]));
        // an application that was busy for a while hears first that the finger has lifted
        let mut kb = Keyboard::default().leading();
        kb.touch_at(TOUCH_DOWN, x, y, "", ms(0));
        assert_eq!((kb.tick_at(ms(900)), kb.lead()), ((vec![], false), None));
        assert_eq!(kb.touch_at(TOUCH_UP, x, y, "", ms(901)), vec![Key::Space]);
        // in the middle of a word, right after another key, it takes longer
        let (gx, gy) = at(Key::Char('g'));
        for (after, leads) in [(200, 750), (340, 750), (360, 350)] {
            let mut kb = Keyboard::default().leading();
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
            let mut w = Writes { kb: Keyboard::default().leading(), field: crate::select::Field::new(4000), text: format!("{before}{after}"), f: Typography::load(), cv: Canvas::new(720, 200), now, turned: now, keys: Vec::new(), led: false };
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
        let mut kb = Keyboard::with_action("send");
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

    /// The owner, 25 December: "the shift key ... edged lines on its filled out design". Full, the arrow is one shape that ends where its
    /// line ended; it fills from its middle, swings once and rests. (SHIFT_PICTURE=FILE.ppm: every state on a light key and a dark one.)
    #[test]
    fn the_shift_key_fills_in_one_shape_and_swings_once() {
        const N: usize = 64;
        let arrow = |full: f32, size: f32| {
            let mut c = Canvas::new(N, N);
            c.fill(c.bounds(), 0xFFFF_FFFF);
            shift_glyph(&mut c, 16.0, 16.0, full, size, 0xFF00_0000);
            c.px.iter().map(|p| 255 - (p & 255) as i32).collect::<Vec<_>>()
        };
        let (line, full) = (arrow(0.0, 1.0), arrow(1.0, 1.0));
        let mut half_lit = 0;
        for i in 0..N * N {
            let (x, y) = (i % N, i / N);
            // where the line's outer edge is, the full one's is: outside of it nothing, and on it as much
            let outside = |v: &[i32]| (0..x).all(|k| v[y * N + k] == 0) || (x + 1..N).all(|k| v[y * N + k] == 0);
            if outside(&line) {
                assert!((line[i] - full[i]).abs() <= 1, "{x} {y}: {} {}", line[i], full[i]);
            }
            // inside there is nothing but ink: a dot is only half lit at the edge
            let around = [i.wrapping_sub(1), i + 1, i.wrapping_sub(N), i + N].iter().filter(|k| full.get(**k).is_some_and(|v| *v < 128)).count();
            half_lit += usize::from(full[i] > 0 && full[i] < 255 && around == 0);
        }
        assert_eq!(half_lit, 0, "a seam in it");
        let sum = |full: f32| arrow(full, 1.0).iter().sum::<i32>();
        let way: Vec<i32> = (0..=20).map(|i| sum(i as f32 / 20.0)).collect();
        assert!(way.windows(2).all(|w| w[1] >= w[0]) && way[20] > way[0] * 3 / 2, "{way:?}");
        assert!(arrow(0.4, 1.0)[31 * N + 32] == 255 && arrow(0.0, 1.0)[31 * N + 32] == 0, "from its middle");
        assert!(arrow(0.0, 1.0) == line && (0..N * N).all(|i| arrow(0.02, 1.0)[i] == line[i]), "and at first there is only the line");

        // pressed: it goes there by itself, asks for frames meanwhile, and then for none
        let _look = fp::look::hold_worn();
        let begin = Instant::now();
        let mut k = Keyboard::default();
        assert_eq!((k.tick_at(begin).1, k.next_tick()), (false, None), "it rests");
        k.press(Key::Shift, &mut String::new(), 9);
        let mut sizes = Vec::new();
        for ms in (0..1200).step_by(16) {
            let moves = k.tick_at(begin + Duration::from_millis(ms)).1;
            assert!(moves || ms > 300, "at {ms}");
            sizes.push(k.arrow.unwrap());
            if moves {
                assert!(k.next_tick().is_some() || ms > 300);
            }
        }
        assert_eq!((k.next_tick(), sizes.last().map(|a| (a.0.value, a.1.value))), (None, Some((1.0, 1.0))));
        let most = sizes.iter().map(|a| a.1.value).fold(0.0, f32::max);
        assert!((1.02..1.08).contains(&most) && sizes[13].0.value > 0.95, "{most} {}", sizes[13].0.value);
        // a letter lets go of it
        k.press(Key::Char('a'), &mut String::new(), 9);
        (0..60).for_each(|i| drop(k.tick_at(begin + Duration::from_millis(1300 + 16 * i))));
        assert_eq!((k.next_tick(), k.arrow.unwrap().0.value), (None, 0.0));

        let Ok(file) = std::env::var("SHIFT_PICTURE") else { return };
        let mut c = Canvas::new(7 * 96, 2 * 92);
        for (row, (key, ink)) in [(crate::faceplate::studio::TILE, 0xFF0F_0F0F), (OWN.dark, 0xFFFF_FFFF)].into_iter().enumerate() {
            c.fill(Rect::new(0, 92 * row as i32, 7 * 96, 92 * (row as i32 + 1)), if row == 0 { 0xFFFF_FFFF } else { 0xFF00_0000 });
            for (n, (full, size)) in [(0.0, 1.0), (0.25, 0.86), (0.5, 0.94), (0.8, 1.02), (1.0, 1.05), (1.0, 1.0), (0.4, 1.0)].into_iter().enumerate() {
                let (x, y) = (3.5 + 48.0 * n as f32, 4.0 + 46.0 * row as f32);
                c.soft_rect(fp::bounds(x, y, OWN.side_key, OWN.key_h), OWN.corner * fp::SCALE, key);
                shift_glyph(&mut c, x + 20.5, y + 19.25, full, size, ink);
            }
        }
        let mut raw = format!("P6 {} {} 255\n", c.w, c.h).into_bytes();
        raw.extend(c.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
        std::fs::write(file, raw).unwrap();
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

    /// The letter over a finger stands in one shape with its key: no corner and no step on its sides, and no haze round it.
    #[test]
    fn a_letter_stands_over_its_key_in_one_soft_shape() {
        let fonts = Typography::load();
        for key in ['g', 'q', 'p'] {
            let (_, r) = layout(Page::Letters, false, true).into_iter().find(|(k, _)| *k == Key::Char(key)).unwrap();
            let k = [r.x0, r.y0, r.width(), r.height()].map(|v| v as f32 / fp::SCALE);
            let mut c = Canvas::new(720, 1600);
            c.fill(c.bounds(), 0xFFFF_FFFF);
            balloon(&mut c, &fonts, k[0], k[1], k[2], k[3], "", false);
            // how far each row is covered, from its left end to its right one, to a part of a pixel
            let rows: Vec<(f32, f32)> = (r.y0 - (2.0 * (OVER + HEAD.1 - HEAD_R - 6.0)) as i32..r.y1 - 26).map(|y| {
                let part = |x: i32| (255 - (c.get(x, y) & 255)) as f32 / (255 - (PRESSED & 255)) as f32;
                let (a, b) = ((0..720).find(|x| part(*x) > 0.0).unwrap(), (0..720).rev().find(|x| part(*x) > 0.0).unwrap());
                (a as f32 + 1.0 - part(a), b as f32 + part(b))
            }).collect();
            assert!((rows[0].1 - rows[0].0 - 2.0 * HEAD.0).abs() < 1.0, "{key}: its head is whole: {:?}", rows[0]);
            assert!(rows[0].0 >= 2.0 * EDGE - 0.5 && rows[0].1 <= 720.0 - 2.0 * EDGE + 0.5, "and on the glass");
            let last = rows[rows.len() - 1];
            assert!((last.0 - r.x0 as f32).abs() < 0.6 && (last.1 - r.x1 as f32).abs() < 0.6, "{key}: it ends as its key: {last:?}");
            for w in rows.windows(3) {
                for f in [|r: &(f32, f32)| r.0, |r: &(f32, f32)| r.1] {
                    let (a, b, c) = (f(&w[0]), f(&w[1]), f(&w[2]));
                    assert!((b - a).abs() < 1.2 && (c - 2.0 * b + a).abs() < 0.2, "{key}: a step in its side: {a} {b} {c}");
                }
            }
        }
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
        let mut k = Keyboard::default();
        let mut s = two_spaces(&mut k, "hello", QUICK);
        assert_eq!(s, "hello. ");
        assert_eq!(k.shift, Shift::Once);
        for key in [Key::Char('w'), Key::Char('e')] {
            k.press(key, &mut s, 256);
        }
        assert_eq!(s, "hello. We", "one capital, then it lets go");
        // the full stop ends a sentence once: a third space is a space
        let mut k = Keyboard::default();
        let mut s = two_spaces(&mut k, "hello", QUICK);
        k.press(Key::Space, &mut s, 256);
        assert_eq!(s, "hello.  ");
    }

    #[test]
    fn two_slow_spaces_are_two_spaces() {
        let mut k = Keyboard::default();
        assert_eq!(two_spaces(&mut k, "hello", DOUBLE_SPACE + Duration::from_millis(1)), "hello  ");
        assert_eq!(k.shift, Shift::Off);
        // and at the limit it is still a double tap
        assert_eq!(two_spaces(&mut Keyboard::default(), "hello", DOUBLE_SPACE), "hello. ");
    }

    #[test]
    fn a_short_word_or_one_of_any_script_ends_a_sentence_too() {
        for (text, want) in [("I", "I. "), ("ok 2", "ok 2. "), ("don't", "don't. "), ("well-known", "well-known. "), ("(café", "(café. "),
            ("“naïve", "“naïve. "), ("日本語", "日本語. "), ("ελληνικά", "ελληνικά. "), ("line\nend", "line\nend. ")] {
            assert_eq!(two_spaces(&mut Keyboard::default(), text, QUICK), want, "{text:?}");
        }
    }

    #[test]
    fn never_after_punctuation_more_spaces_an_address_a_path_or_code() {
        for text in ["", " ", "hi  ", "Hi!", "end.", "what?", "so,", "(aside)", "\"quoted\"", "see:", "👋", "example.com", "www.violet.io",
            "~/src/app", "C:\\Users", "user@mail", "snake_case", "http://x", "v1.2", "-"] {
            assert_eq!(two_spaces(&mut Keyboard::default(), text, QUICK), format!("{text}  "), "{text:?}");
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
            let mut k = Keyboard::default();
            let mut s = "hello".to_string();
            k.press_at(Key::Space, &mut s, 256, t0);
            k.press_at(between, &mut s, 256, t0);
            let before = s.clone();
            k.press_at(Key::Space, &mut s, 256, t0 + QUICK);
            assert_eq!(s, format!("{before} "), "{between:?}");
        }
        // shift and the layer key write nothing, so the double tap goes on through them
        let mut k = Keyboard::default();
        let mut s = "hello".to_string();
        for key in [Key::Space, Key::Page(Page::Numbers), Key::Page(Page::Letters), Key::Space] {
            k.press_at(key, &mut s, 256, t0);
        }
        assert_eq!(s, "hello. ");
    }

    #[test]
    fn a_letter_from_a_bluetooth_keyboard_takes_the_full_stops_capital() {
        // (PR #353 review) two spaces tapped, a lowercase `w` on Bluetooth, an `o` tapped
        let mut k = Keyboard::default();
        let mut s = two_spaces(&mut k, "hello", QUICK);
        k.press(Key::Typed('w'), &mut s, 256);
        k.press(Key::Char('o'), &mut s, 256);
        assert_eq!(s, "hello. wo", "the hardware letter keeps its case, the tap is not a capital");
        // a capital on the hardware keyboard is its own too
        let mut k = Keyboard::default();
        let mut s = two_spaces(&mut k, "hello", QUICK);
        for key in [Key::Typed('W'), Key::Char('e')] {
            k.press(key, &mut s, 256);
        }
        assert_eq!(s, "hello. We");
        // punctuation typed on it leaves the capital owed: `. "Hi`
        let mut k = Keyboard::default();
        let mut s = two_spaces(&mut k, "hello", QUICK);
        for key in [Key::Typed('"'), Key::Char('h')] {
            k.press(key, &mut s, 256);
        }
        assert_eq!(s, "hello. \"H");
        // and a shift the writer pressed is theirs: a hardware letter does not take it
        let mut k = Keyboard::default();
        let mut s = String::from("a");
        for key in [Key::Shift, Key::Typed('b'), Key::Char('c')] {
            k.press(key, &mut s, 256);
        }
        assert_eq!(s, "abC");
    }

    #[test]
    fn the_full_stop_keeps_to_the_fields_length() {
        let mut k = Keyboard::default();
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
        let mut k = Keyboard::default();
        let mut s = two_spaces(&mut k, "hello", QUICK);
        assert!(k.press(Key::Back, &mut s, 256));
        assert_eq!((s.as_str(), k.shift), ("hello.", Shift::Off));
        // once it is let go, a shift pressed afterwards is the writer's own
        k.press(Key::Shift, &mut s, 256);
        k.press(Key::Back, &mut s, 256);
        assert_eq!((s.as_str(), k.shift), ("hello", Shift::Once));
        // and a shift pressed over the full stop's makes it theirs
        let mut k = Keyboard::default();
        let mut s = two_spaces(&mut k, "hello", QUICK);
        k.press(Key::Shift, &mut s, 256);
        k.press(Key::Shift, &mut s, 256);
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
            let (mut kb, (x, y)) = (Keyboard::default().leading(), at(key));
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
