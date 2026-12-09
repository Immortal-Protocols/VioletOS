//! The system's keyboard (HANDOFF 5.7; src/components/keyboard.js in the Faceplate
//! reference): four rows on measured proportions, and a touch model in which no touch is
//! lost, a touch is weighed rather than taken at its word, and a letter is written when
//! the finger lifts. Every printable ASCII character can be typed: the reference's two
//! layers and, behind the `#+=` key it draws, the signs they leave out.
use std::cell::OnceCell;
use std::time::{Duration, Instant};

use crate::device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};
use crate::faceplate::{self as fp, tokens::{device, layout as grid, size, space}, Typography};
use crate::{Canvas, Fonts, Rect, W};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Key {
    Char(char),
    /// A character from a Bluetooth keyboard, as typed (its case is its own).
    Typed(char),
    Shift,
    Back,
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
    /// The key it will write, or act on; none once it has slid off the top of the tray.
    key: Option<Key>,
    /// Where it came down and where it was last seen, in logical pixels of the tray.
    from: (f32, f32),
    last: (f32, f32),
    /// It has slid: from then on it takes the letter under it, with no weighing.
    aimed: bool,
    /// When delete repeats next.
    repeat: Option<Instant>,
    /// It has slid off the top of the tray: nothing is written, even if it comes back.
    gone: bool,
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
    /// How far the tray is still down, 1 to 0 (0: up, where a new keyboard stands).
    sunk: fp::spring::Glide,
    /// `show` or `hide` has been called: the application moves it.
    shown_once: bool,
}

// The proportions (the reference's keyboard.js): the gap is a fifth of a key, rows are twice
// the gap apart, so ten columns of key + gap fill the width. Round 18: 8 at each side (half a
// gap before), a letter key 29 wide.
// (8 Dec) Studio's keyboard (faceplate owner-agent-typing, os/looks.css `[data-form="studio"] fp-keyboard`):
// keys 40 high, 8 apart and 8 from the sides, rows 12 apart, corners 12; the tray 224 high
const GAP: f32 = 8.0;
const SIDE: f32 = space::S8;
const KEY_W: f32 = (device::HANDSET.width - 2.0 * SIDE - 9.0 * GAP) / 10.0;
const KEY_H: f32 = 40.0;
const ROW_GAP: f32 = space::S12;
const PAD_TOP: f32 = space::S8;
pub const HEIGHT: f32 = PAD_TOP + 4.0 * KEY_H + 3.0 * ROW_GAP + space::S8 + device::HANDSET.safe_bottom;
pub const TOP: i32 = ((device::HANDSET.height - HEIGHT) * fp::SCALE) as i32;
/// The tray's two top corners (device px): a key's corner plus the room between the keys and
/// the tray's edge (Faceplate c4a31a6). What is under them is whatever the keyboard is drawn
/// over: a keyboard drawn apart and put in place must have that under its corners first.
pub const TRAY_CORNER: i32 = ((CORNER + PAD_TOP) * fp::SCALE) as i32;
/// A thumb lands a little under what it aims at: a touch is read this much higher than it fell.
const LIFT: f32 = 2.0;
/// A finger that has travelled this far since it came down is aiming again.
const AIM: f32 = 6.0;
/// The letter above the finger stays this long after the finger has lifted.
const LINGER: Duration = Duration::from_millis(70);
const REPEAT_AFTER: Duration = Duration::from_millis(400);
const REPEAT_EVERY: Duration = Duration::from_millis(60);
/// The handset's touch reports one finger. A second thumb that comes down while the first
/// is still there shows as one jump of the point: farther than this in one step is taken as
/// a second finger (two columns of keys; no finger slides that far between two reports).
const SECOND_FINGER: f32 = 2.0 * (KEY_W + GAP);
const WORDS: &str = include_str!("faceplate/keyboard_words.txt");

fn tray_top() -> f32 {
    device::HANDSET.height - HEIGHT
}

/// Every key on a page and its rectangle in logical pixels of the screen.
fn keys(page: Page, address: bool) -> Vec<(Key, f32, f32, f32, f32)> {
    let letters: [&str; 3] = match page {
        Page::Letters => ["qwertyuiop", "asdfghjkl", "zxcvbnm"],
        Page::Numbers => ["1234567890", "-/:;()&@\"", ".,?!'#+"],
        Page::Symbols => ["[]{}%^*=_\\", "|~<>$`", ".,?!'#+"],
    };
    let width = device::HANDSET.width;
    let row_y = |row: usize| tray_top() + PAD_TOP + row as f32 * (KEY_H + ROW_GAP);
    let mut out = Vec::new();
    for (row, line) in letters.iter().enumerate().take(2) {
        let count = line.chars().count() as f32;
        let mut x = (width - count * KEY_W - (count - 1.0) * GAP) / 2.0;
        for c in line.chars() {
            out.push((Key::Char(c), x, row_y(row), KEY_W, KEY_H));
            x += KEY_W + GAP;
        }
    }
    // shift and delete: what the third row leaves, less twice the gap towards the letters
    let side = 1.5 * KEY_W - 0.5 * GAP;
    let left = match page {
        Page::Letters => Key::Shift,
        Page::Numbers => Key::Page(Page::Symbols),
        Page::Symbols => Key::Page(Page::Numbers),
    };
    out.push((left, SIDE, row_y(2), side, KEY_H));
    let mut x = SIDE + side + 2.0 * GAP;
    for c in letters[2].chars() {
        out.push((Key::Char(c), x, row_y(2), KEY_W, KEY_H));
        x += KEY_W + GAP;
    }
    out.push((Key::Back, width - SIDE - side, row_y(2), side, KEY_H));
    // the bottom row is symmetric: two and a half columns, what is left, two and a half
    let wide = 2.5 * KEY_W + 1.5 * GAP;
    let layer = Key::Page(if page == Page::Letters { Page::Numbers } else { Page::Letters });
    out.push((layer, SIDE, row_y(3), wide, KEY_H));
    let (space_x, mut space_w) = (SIDE + wide + GAP, width - 2.0 * SIDE - 2.0 * wide - 2.0 * GAP);
    if address {
        // a field for an address has the point and the stroke beside the space bar
        space_w -= 2.0 * (KEY_W + GAP);
        out.push((Key::Char('.'), space_x + space_w + GAP, row_y(3), KEY_W, KEY_H));
        out.push((Key::Char('/'), space_x + space_w + 2.0 * GAP + KEY_W, row_y(3), KEY_W, KEY_H));
    }
    out.push((Key::Space, space_x, row_y(3), space_w, KEY_H));
    out.push((Key::Go, width - SIDE - wide, row_y(3), wide, KEY_H));
    out
}

/// Every key on the page and where it is, in device pixels.
fn layout(page: Page, address: bool) -> Vec<(Key, Rect)> {
    keys(page, address).into_iter().map(|(key, x, y, w, h)| (key, fp::bounds(x, y, w, h))).collect()
}

fn is_letter(key: Key) -> bool {
    matches!(key, Key::Char(_))
}

/// `nearest()` of the reference: the key the point is in, else the key whose edge is closest.
/// With this no touch on the tray is lost.
fn nearest(keys: &[(Key, f32, f32, f32, f32)], x: f32, y: f32, letters_only: bool) -> Option<Key> {
    let mut best = None;
    let mut top = f32::INFINITY;
    for &(key, kx, ky, w, h) in keys {
        if letters_only && !is_letter(key) {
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

// The tray rises and falls on the one movement (round 27, `glide`): x(t) = 1 − e^(−t / tau),
// tau 0.085 s up and 0.07 s down; full speed at once, a long soft end, never past its place.
// (Round 18's springs, 0.4 up and 0.32 down from standstill, are gone.)
/// The keys keep their own corner whatever the look says: "round" does not reach the keyboard.
const CORNER: f32 = 12.0;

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
        self.glide(1.0);
    }

    /// Up (0) opens, down (1) closes; asked again for where it is already going, it goes on.
    fn glide(&mut self, to: f32) {
        if self.sunk.target != to || (!self.sunk.moving() && self.sunk.value != to) {
            self.sunk.to(to, to == 0.0, 0.0, crate::frame::time());
        }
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
        self.sunk.advance(now);
    }

    /// How far it is drawn below its place, in logical pixels.
    fn drop(&self) -> f32 {
        self.sunk.value.max(0.0) * HEIGHT
    }

    pub fn address() -> Self {
        Self { address: true, action: Some("go"), exact: true, ..Self::default() }
    }

    pub fn with_action(label: &'static str) -> Self {
        Self { action: Some(label), ..Self::default() }
    }

    /// Exact targets: the key under a point, with no weighing (device pixels).
    pub fn key_at(&self, x: i32, y: i32) -> Option<Key> {
        if y < TOP {
            return None;
        }
        nearest(&keys(self.page, self.address), x as f32 / fp::SCALE, y as f32 / fp::SCALE, false)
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
        let all = keys(self.page, self.address);
        let y = if self.exact { y } else { y - LIFT };
        let hit = nearest(&all, x, y, false)?;
        if is_letter(hit) && self.page == Page::Letters && !self.exact {
            return meant(&all, x, y, likely(context).as_ref()).or(Some(hit));
        }
        Some(hit)
    }

    /// A touch on the keyboard. Hand it every touch that begins on the tray (device pixels)
    /// and the text before the caret; it returns the keys to apply with `press`, in order: a
    /// letter when the finger lifts (or when a second finger comes down), space, delete and
    /// the action key at once. Shift and the layer key are handled here and not returned.
    pub fn touch(&mut self, kind: u16, x: i32, y: i32, context: &str) -> Vec<Key> {
        // (read against the keys where they are drawn: while the tray rises they are lower)
        let (x, y) = (x as f32 / fp::SCALE, y as f32 / fp::SCALE - self.drop());
        let mut out = Vec::new();
        let now = Instant::now();
        match kind {
            TOUCH_DOWN => self.down(x, y, context, now, &mut out),
            TOUCH_MOVE => {
                let Some(held) = self.held else { return out };
                // (only a touch that lands on the tray is a second thumb: one that jumps above it
                // is the same finger sliding away, and types nothing)
                if (x - held.last.0).hypot(y - held.last.1) > SECOND_FINGER && y >= tray_top() {
                    // a second thumb: the letter under the first is written at once
                    self.down(x, y, context, now, &mut out);
                    return out;
                }
                let mut held = Held { last: (x, y), ..held };
                if held.key.is_none_or(is_letter) && (held.aimed || (x - held.from.0).hypot(y - held.from.1) >= AIM) {
                    held.aimed = true;
                    held.gone |= y - tray_top() < -HEIGHT * 0.2;
                    let was = held.key;
                    held.key = if held.gone {
                        None // off the top: nothing will be written, even if it comes back
                    } else {
                        nearest(&keys(self.page, self.address), x, y, true)
                    };
                    // the finger has slid onto another letter: it is felt, as a key is
                    if held.key.is_some() && held.key != was {
                        fp::feel::haptic("tick");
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
                if let Some(held) = self.held.take() {
                    if let Some(key) = held.key.filter(|k| is_letter(*k)) {
                        out.push(key);
                        self.shown = Some((key, now + LINGER));
                    }
                }
                self.pressed = None;
            }
            _ => {}
        }
        out
    }

    fn down(&mut self, x: f32, y: f32, context: &str, now: Instant, out: &mut Vec<Key>) {
        // the letter still under a finger is written first, so fast typing never drops or swaps
        if let Some(key) = self.held.take().and_then(|h| h.key).filter(|k| is_letter(*k)) {
            out.push(key);
        }
        // (what has just been written counts for the weighing of this touch)
        let written: String = out.iter().filter_map(|k| if let Key::Char(c) = k { Some(*c) } else { None }).collect();
        let Some(key) = self.read(x, y, &format!("{context}{written}")) else { return };
        // every key is felt as it goes down (keyboard.js: one tick on pointerdown)
        fp::feel::haptic("tick");
        let mut held = Held { key: Some(key), from: (x, y), last: (x, y), aimed: false, repeat: None, gone: false };
        self.pressed = Some(key);
        self.shown = None;
        match key {
            Key::Shift => self.shift = if self.shift == Shift::Off { Shift::Once } else { Shift::Off },
            Key::Page(page) => self.page = page,
            Key::Char(_) => self.shown = Some((key, now + Duration::from_secs(3600))),
            Key::Back => {
                out.push(key);
                held.repeat = Some(now + REPEAT_AFTER);
            }
            _ => out.push(key),
        }
        self.held = Some(held);
    }

    /// Call while the keyboard is up: delete repeats while it is held, and the letter above
    /// the finger goes when its moment is over. Returns keys to apply, and whether the
    /// keyboard needs to be drawn again.
    pub fn tick(&mut self) -> (Vec<Key>, bool) {
        let now = Instant::now();
        let mut out = Vec::new();
        let mut redraw = false;
        if let Some(held) = self.held.as_mut() {
            while held.repeat.is_some_and(|at| at <= now) {
                out.push(Key::Back);
                held.repeat = held.repeat.map(|at| at + REPEAT_EVERY);
            }
        }
        if self.held.is_none() && self.shown.is_some_and(|(_, until)| until <= now) {
            self.shown = None;
            redraw = true;
        }
        (out, redraw)
    }

    /// When `tick` next has something to do, if it has.
    pub fn next_tick(&self) -> Option<Instant> {
        let repeat = self.held.and_then(|h| h.repeat);
        let linger = self.shown.filter(|_| self.held.is_none()).map(|(_, until)| until);
        [repeat, linger].into_iter().flatten().min()
    }

    /// Apply a key to the text. Returns false for a key that changed nothing.
    pub fn press(&mut self, key: Key, text: &mut String, max: usize) -> bool {
        match key {
            Key::Char(c) => {
                if text.len() >= max {
                    return false;
                }
                let upper = self.page == Page::Letters && self.shift != Shift::Off;
                text.push(if upper { c.to_ascii_uppercase() } else { c });
                self.shift = Shift::Off;
            }
            Key::Space => {
                if text.len() >= max {
                    return false;
                }
                text.push(' ');
            }
            Key::Typed(c) => {
                if text.len() + c.len_utf8() > max {
                    return false;
                }
                text.push(c);
            }
            Key::Back => return text.pop().is_some(),
            Key::Go => return false,
            Key::Shift => self.shift = if self.shift == Shift::Off { Shift::Once } else { Shift::Off },
            Key::Page(p) => self.page = p,
        }
        true
    }

    pub fn draw(&self, c: &mut Canvas, _fonts: &Fonts) { self.draw_with_appearance(c, false, false); }
    /// (9 Dec) Home's search, in Studio: the keyboard on its grey tray (#C8C8C8, keys #F0F0F0), as the
    /// design draws it there (owner-keyboard); everywhere else the light tray (owner-rename, the agent).
    pub fn draw_grey(&self, c: &mut Canvas, _fonts: &Fonts) { self.draw_with_appearance(c, false, true); }
    /// Under the agent's screen the keyboard takes the agent's appearance.
    pub fn draw_dark(&self, c: &mut Canvas, _fonts: &Fonts) { self.draw_with_appearance(c, true, false); }
    fn draw_with_appearance(&self, c: &mut Canvas, opposite: bool, grey: bool) {
        // The keyboard is a part: every tone of it is the boxes' dress (`ctx()` in the
        // reference), the tray their recess. (Its tray was the ground's recess, which under a
        // chosen dark dress is the tone of the letter keys: the keys vanished into it.) Under the
        // agent's screen all of it is the agent's dress.
        let look = fp::look();
        // (8 Dec) in Studio the keyboard is the same light tray everywhere, under the agent's black
        // screen too (faceplate owner-agent-typing): #E8E8E8, white letters, flat function keys,
        // the key that sends near black
        let studio = look.settings.studio();
        // (9 Dec) under the agent's black screen the light tray (#E8E8E8, white keys); on a white page the
        // grey one (#C8C8C8, keys in the tiles' #F0F0F0, function keys #D4D4D4): both as the design draws them
        // (owner-agent-typing, owner-keyboard)
        let under_agent = !grey;
        let opposite = opposite && !studio;
        let (ground, boxes) = if opposite { (&look.opposite_part, &look.opposite_part) } else { (&look.boxes, &look.boxes) };
        #[cfg(all(target_os = "macos", violet_mac_host))]
        mac_synth::record_draw(self.page, self.address, self.shift);
        let fonts = self.typeface.get_or_init(Typography::load);
        // on its way up or down on whole device pixels, its letters moved with their keys pixel
        // for pixel (diag-look: they stepped a logical pixel at a time against them)
        let drop = fp::snap(self.drop());
        let shift = c.shift_by(fp::px(drop));
        // the tray, its two top corners round (Faceplate c4a31a6, the owner: "rounded corners at
        // the top edge instead of just a straight hard edge"): a key's corner plus the room
        // between the keys and the tray's edge, so the tray's corner and the first key's corner
        // are concentric
        let top = TOP + (drop * fp::SCALE) as i32;
        let r = TRAY_CORNER;
        let tray = if studio { if under_agent { 0xFFE8E8E8 } else { 0xFFC8C8C8 } } else { ground.recess };
        c.round_rect(Rect::new(0, top, W as i32, top + 2 * r), r as f32, tray);
        c.fill(Rect::new(0, top + r, W as i32, c.bounds().y1), tray);
        let upper = self.page == Page::Letters && self.shift != Shift::Off;
        let all = keys(self.page, self.address);
        for &(key, x, y, w, h) in &all {
            let y = y + drop;
            let down = self.pressed == Some(key);
            let strong = key == Key::Go || (key == Key::Shift && self.shift != Shift::Off);
            let function = !matches!(key, Key::Char(_) | Key::Space);
            let bg = if studio {
                match (strong, function, down) {
                    (true, _, true) => 0xFF424242,
                    (true, _, _) => 0xFF1C1C1C,
                    (_, true, true) => if under_agent { 0xFFD4D4D4 } else { 0xFFB4B4B4 },
                    (_, _, true) => if under_agent { 0xFFE0E0E0 } else { 0xFFDCDCDC },
                    (_, true, _) => if under_agent { 0xFFE8E8E8 } else { 0xFFD4D4D4 },
                    _ => if under_agent { 0xFFFFFFFF } else { 0xFFF0F0F0 },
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
            let ink = if studio { if strong { 0xFFFFFFFF } else { 0xFF0F0F0F } } else if strong { ground.on_strong } else if function && down { boxes.on_level } else { boxes.ink_1 };
            // a pressed key is drawn a little smaller and is still the same target
            let k = if down { 0.94 } else { 1.0 };
            c.round_rect(fp::bounds(x + w * (1.0 - k) / 2.0, y + h * (1.0 - k) / 2.0, w * k, h * k), CORNER * fp::SCALE, bg);
            let (mx, my) = (x + w / 2.0, y + h / 2.0);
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
                Key::Go => {
                    go = self.action.unwrap_or("return").to_ascii_lowercase();
                    &go
                }
                _ => continue,
            };
            // a letter stands in the middle of its key by its body, not by its line: 1 px up
            let (style, lift) = if function { (fp::t().caption, 0.0) } else { (fp::t().heading, grid::SEAM_TIGHT / 2.0) };
            fonts.label_mid(c, style, label, x, x + w, my - style.line / 2.0 - lift, ink);
        }
        // the letter under the finger, shown above it: the finger hides the key it is on
        if let Some((key, _)) = self.shown {
            if let Some(&(_, x, y, w, _)) = all.iter().find(|k| k.0 == key) {
                let (pw, ph) = (KEY_H, size::TARGET + grid::SEAM);
                let px = (x + w / 2.0 - pw / 2.0).clamp(SIDE, device::HANDSET.width - pw - SIDE);
                let py = y + drop - GAP - ph;
                c.round_rect(fp::bounds(px, py, pw, ph), CORNER * fp::SCALE, ground.strong);
                if let Key::Char(ch) = key {
                    let text = if upper { ch.to_ascii_uppercase().to_string() } else { ch.to_string() };
                    fonts.label_mid(c, fp::t().title, &text, px, px + pw, py + (ph - fp::t().title.line) / 2.0, ground.on_strong);
                }
            }
        }
        c.set_shift_y(shift);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(key: Key) -> (i32, i32) {
        let (_, r) = layout(Page::Letters, false).into_iter().find(|(k, _)| *k == key).unwrap();
        ((r.x0 + r.x1) / 2, (r.y0 + r.y1) / 2)
    }

    #[test]
    fn the_keys_measure_as_the_handoff_says() {
        // (8 Dec, Studio's keyboard everywhere, faceplate studio-os: keys 40 high, 8 apart, corners 12)
        // a letter 27.2 × 40, 8 apart, 8 at the sides, the tray 224 high
        let near = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01;
        assert_eq!((KEY_W, KEY_H, GAP, SIDE, HEIGHT), (27.2, 40.0, 8.0, 8.0, 224.0));
        let all = keys(Page::Letters, false);
        let x_of = |key| all.iter().find(|k| k.0 == key).map(|k| (k.1, k.3)).unwrap();
        for (key, want) in [(Key::Char('q'), (8.0, 27.2)), (Key::Char('a'), (25.6, 27.2)), (Key::Shift, (8.0, 36.8)), (Key::Char('z'), (60.8, 27.2)),
            (Key::Back, (315.2, 36.8)), (Key::Page(Page::Numbers), (8.0, 80.0)), (Key::Space, (96.0, 168.0)), (Key::Go, (272.0, 80.0))] {
            assert!(near(x_of(key), want), "{key:?}: {:?} {want:?}", x_of(key));
        }
    }


    #[test]
    fn it_rises_on_the_glide_without_a_bounce_and_the_large_key_moves_with_it() {
        let kb = Keyboard::default();
        // an application that never moves it has it standing
        assert_eq!((kb.up(), kb.in_view()), (1.0, true));
        let mut kb = Keyboard::default();
        let t0 = Instant::now();
        kb.show();
        assert!(kb.up() < 0.01);
        let (open, close) = (fp::spring::GLIDE_OPEN, fp::spring::GLIDE_CLOSE);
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
        // response (0.35 s), all of it within two
        assert!(first.is_some_and(|v| v < 0.1), "{first:?}");
        assert!(at_response.is_some_and(|v| v >= 0.9), "{at_response:?}");
        assert!(kb.up() == 1.0 && t < 2.0 * open, "{t}");
        // down on the closing glide, on its own response (0.32 s)
        let t1 = Instant::now();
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
            for (key, r) in layout(page, false) {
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
        for (key, r) in layout(Page::Letters, false) {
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
                let (_, r) = layout(page, true).into_iter().rev().find(|(k, _)| *k == key).unwrap();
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
    }

    static ACTIVE_KB: Mutex<Option<DrawnKb>> = Mutex::new(None);

    pub fn mark_handles_hw() {
        HANDLES_HW.store(true, Ordering::Relaxed);
    }

    pub fn record_draw(page: Page, address: bool, shift: Shift) {
        DREW_THIS_FRAME.store(true, Ordering::Relaxed);
        if let Ok(mut g) = ACTIVE_KB.lock() {
            *g = Some(DrawnKb { page, address, shift });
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

    fn key_center(page: Page, address: bool, target: Key) -> Option<(i32, i32)> {
        layout(page, address)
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
        let mut taps = Vec::new();

        let switch_page = |cur: &mut DrawnKb, want: Page, out: &mut Vec<(i32, i32)>| -> bool {
            if cur.page == want {
                return true;
            }
            if let Some(pt) = key_center(cur.page, cur.address, Key::Page(want)) {
                out.push(pt);
                cur.page = want;
                return true;
            }
            let mid = if cur.page == Page::Letters { Page::Numbers } else { Page::Letters };
            if let Some(pt1) = key_center(cur.page, cur.address, Key::Page(mid)) {
                out.push(pt1);
                cur.page = mid;
                if let Some(pt2) = key_center(cur.page, cur.address, Key::Page(want)) {
                    out.push(pt2);
                    cur.page = want;
                    return true;
                }
            }
            false
        };

        match (e.kind, e.code) {
            (KEY_DOWN, KEY_BACKSPACE) => {
                if let Some(pt) = key_center(st.page, st.address, Key::Back) {
                    taps.push(pt);
                    return Some(taps);
                }
                if switch_page(st, Page::Letters, &mut taps) {
                    if let Some(pt) = key_center(st.page, st.address, Key::Back) {
                        taps.push(pt);
                        return Some(taps);
                    }
                }
                None
            }
            (KEY_DOWN, KEY_ENTER) => {
                key_center(st.page, st.address, Key::Go).map(|pt| vec![pt])
            }
            (TEXT, _) => {
                let ch = char::from_u32(e.value as u32)?;
                if ch == ' ' {
                    return key_center(st.page, st.address, Key::Space).map(|pt| vec![pt]);
                }
                if ch.is_ascii_alphabetic() {
                    if !switch_page(st, Page::Letters, &mut taps) {
                        return None;
                    }
                    let want_upper = ch.is_ascii_uppercase();
                    if want_upper != (st.shift != Shift::Off) {
                        if let Some(sp) = key_center(Page::Letters, st.address, Key::Shift) {
                            taps.push(sp);
                            st.shift = if st.shift == Shift::Off { Shift::Once } else { Shift::Off };
                        }
                    }
                    if let Some(pt) = key_center(Page::Letters, st.address, Key::Char(ch.to_ascii_lowercase())) {
                        taps.push(pt);
                        if st.shift == Shift::Once {
                            st.shift = Shift::Off;
                        }
                        return Some(taps);
                    }
                    return None;
                }
                for page in [st.page, Page::Numbers, Page::Symbols, Page::Letters] {
                    if let Some(pt) = key_center(page, st.address, Key::Char(ch)) {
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
