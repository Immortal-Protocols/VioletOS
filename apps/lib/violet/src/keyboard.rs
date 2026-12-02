//! An on-screen keyboard for text fields: every printable ASCII character, on
//! three pages (letters, numbers and symbols, more symbols).
use std::cell::OnceCell;
use crate::{Canvas, Fonts, Rect, W};
use crate::faceplate::{self as fp, tokens::{device, layout as grid, press, size, space}, Typography};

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
    /// Capitalise the next letter.
    Once,
    Locked,
}

#[derive(Default)]
pub struct Keyboard {
    address: bool,
    typeface: OnceCell<Typography>,
    action: Option<&'static str>,
    pub page: Page,
    pub shift: Shift,
    /// The key under the finger.
    pub pressed: Option<Key>,
}

const HEIGHT: f32 = 4.0 * size::TARGET + 5.0 * space::S8 + device::HANDSET.safe_bottom;
pub const TOP: i32 = ((device::HANDSET.height - HEIGHT) * fp::SCALE) as i32;
const WORDS: &str = include_str!("faceplate/keyboard_words.txt");

fn chars(s: &str) -> Vec<(Key, f32)> {
    s.chars().map(|c| (Key::Char(c), 1.0)).collect()
}

/// The keys of each row on a page, with their widths in key units.
fn rows(page: Page, address: bool) -> [Vec<(Key, f32)>; 4] {
    let bottom = |mode: Page| {
        if address {
            vec![(Key::Page(mode), 2.0), (Key::Space, 3.0), (Key::Char('.'), 1.0),
                 (Key::Char('/'), 1.0), (Key::Go, 2.0)]
        } else {
            vec![(Key::Page(mode), 2.0), (Key::Space, 1.0), (Key::Go, 2.5)]
        }
    };
    let punctuation = |mode: Page| {
        let mut r = vec![(Key::Page(mode), 1.5)];
        r.extend(chars(".,?!'"));
        r.push((Key::Back, 1.5));
        r
    };
    match page {
        Page::Letters => {
            let mut third = vec![(Key::Shift, 1.5)];
            third.extend(chars("zxcvbnm"));
            third.push((Key::Back, 1.5));
            [chars("qwertyuiop"), chars("asdfghjkl"), third, bottom(Page::Numbers)]
        }
        Page::Numbers => [chars("1234567890"), chars("-/:;()$&@\""), punctuation(Page::Symbols), bottom(Page::Letters)],
        Page::Symbols => [chars("[]{}#%^*+="), chars("_\\|~<>`"), punctuation(Page::Numbers), bottom(Page::Letters)],
    }
}

/// Every key on the page and where it is.
fn layout(page: Page, address: bool) -> Vec<(Key, Rect)> {
    let width = device::HANDSET.width - 2.0 * grid::SEAM_TIGHT;
    let gap = grid::SEAM;
    let unit = (width - 9.0 * gap) / 10.0;
    let mut out = Vec::new();
    for (row, keys) in rows(page, address).iter().enumerate() {
        let widths: Vec<Option<f32>> = keys.iter().map(|&(key, _)| match key {
            Key::Char(_) => Some(unit),
            Key::Page(_) if row == 3 => Some(2.0 * unit + gap),
            Key::Go => Some(2.5 * unit + 2.0 * gap),
            _ => None,
        }).collect();
        let fixed_width = widths.iter().flatten().sum::<f32>() + gap * (keys.len() - 1) as f32;
        let flex = widths.iter().filter(|w| w.is_none()).count();
        let spare = width - fixed_width;
        let mut x = grid::SEAM_TIGHT + if flex == 0 { spare / 2.0 } else { 0.0 };
        let y = TOP as f32 / fp::SCALE + space::S8 + row as f32 * (size::TARGET + space::S8);
        for (&(key, _), width) in keys.iter().zip(widths) {
            let w = width.unwrap_or_else(|| spare / flex as f32);
            out.push((key, fp::bounds(x, y, w, size::TARGET)));
            x += w + gap;
        }
    }
    out
}

impl Keyboard {
    pub fn address() -> Self {
        Self { address: true, action: Some("go"), ..Self::default() }
    }

    pub fn with_action(label: &'static str) -> Self {
        Self { action: Some(label), ..Self::default() }
    }

    /// Exact targets for passwords, codes, addresses and function keys.
    pub fn key_at(&self, x: i32, y: i32) -> Option<Key> {
        if y < TOP { return None; }
        layout(self.page, self.address).into_iter().find(|(_, r)| r.contains(x, y)).map(|(k, _)| k)
    }

    /// Natural-language input: settle ambiguous touches using the prefix at the caret.
    pub fn key_for_text(&self, x: i32, y: i32, context: &str) -> Option<Key> {
        let exact = self.key_at(x, y);
        if y < TOP || self.page != Page::Letters || self.address || exact.is_some_and(|k| !matches!(k, Key::Char(_))) {
            return exact;
        }
        let prefix = context.rsplit(|c: char| !c.is_ascii_alphabetic()).next().unwrap_or("").to_ascii_lowercase();
        let mut weights = [0.0f64; 26];
        for (rank, word) in WORDS.split_ascii_whitespace().enumerate() {
            if let Some(next) = word.strip_prefix(&prefix).and_then(|rest| rest.bytes().next()) {
                weights[(next - b'a') as usize] += 1.0 / (rank + 12) as f64;
            }
        }
        let total = weights.iter().sum::<f64>();
        let mut best = None;
        let mut top = 0.0;
        let mut near_row = false;
        for (key, r) in layout(Page::Letters, false) {
            let Key::Char(ch) = key else { continue };
            let dx = (x as f64 - (r.x0 + r.x1) as f64 / 2.0) / r.width() as f64;
            let dy = (y as f64 - (r.y0 + r.y1) as f64 / 2.0) / r.height() as f64;
            if dx.abs() < 0.28 && dy.abs() < 0.28 { return Some(key); }
            near_row |= dx.abs() < 1.0 && dy.abs() < 1.0;
            let prior = if total > 0.0 { weights[ch as usize - 'a' as usize] / total } else { 0.0 };
            let near = (-dx * dx / (2.0 * 0.62 * 0.62) - dy * dy / (2.0 * 0.58 * 0.58)).exp();
            let score = near * (0.35 + 2.4 * prior);
            if score > top { best = Some(key); top = score; }
        }
        if exact.is_some() || near_row { best } else { None }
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
                if self.shift == Shift::Once {
                    self.shift = Shift::Off;
                }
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
            Key::Shift => {
                self.shift = match self.shift {
                    Shift::Off => Shift::Once,
                    Shift::Once => Shift::Locked,
                    Shift::Locked => Shift::Off,
                }
            }
            Key::Page(p) => self.page = p,
        }
        true
    }

    pub fn draw(&self, c: &mut Canvas, _fonts: &Fonts) { self.draw_with_appearance(c, false); }
    pub fn draw_dark(&self, c: &mut Canvas, _fonts: &Fonts) { self.draw_with_appearance(c, true); }
    fn draw_with_appearance(&self, c: &mut Canvas, dark: bool) {
        // Under chosen colours the tray is the ground's recess, the letter keys the box's key,
        // the function keys the ground; under the agent's screen all of it is the agent's dress.
        let look = fp::look();
        let (ground, boxes) = if dark { (&look.opposite, &look.opposite) } else { (&look.ground, &look.boxes) };
        #[cfg(all(target_os = "macos", violet_mac_host))]
        mac_synth::record_draw(self.page, self.address, self.shift);
        let fonts = self.typeface.get_or_init(Typography::load);
        c.fill(Rect::new(0, TOP, W as i32, c.bounds().y1), ground.recess);
        for (key, r) in layout(self.page, self.address) {
            let down = self.pressed == Some(key);
            let strong = key == Key::Go || (key == Key::Shift && self.shift != Shift::Off);
            let function = !matches!(key, Key::Char(_) | Key::Space);
            let bg = match (strong, function, down) {
                (true, _, true) => ground.strong_pressed,
                (true, _, _) => ground.strong,
                (_, true, true) => ground.level_soft,
                (_, _, true) => boxes.key_pressed,
                (_, true, _) => ground.chassis,
                _ => boxes.key,
            };
            let ink = if strong { ground.on_strong } else if function { ground.ink_1 } else { boxes.ink_1 };
            fp::plate(c, if down { r.inset(fp::px(press::TRAVEL)) } else { r }, bg);
            let x = (r.x0 + r.x1) as f32 / (2.0 * fp::SCALE);
            let y = (r.y0 + r.y1) as f32 / (2.0 * fp::SCALE);
            let symbol = match key { Key::Shift => Some("arrow-up"), Key::Back => Some("arrow-left"), _ => None };
            if let Some(name) = symbol {
                fp::icon(c, name, x - size::ICON_SM / 2.0, y - size::ICON_SM / 2.0, size::ICON_SM, ink);
                continue;
            }
            let label = match key {
                Key::Char(ch) if self.shift != Shift::Off => ch.to_ascii_uppercase().to_string(),
                Key::Char(ch) => ch.to_string(),
                Key::Page(Page::Letters) => "abc".into(),
                Key::Page(Page::Numbers) => "123".into(),
                Key::Page(Page::Symbols) => "#+=".into(),
                Key::Go => self.action.unwrap_or("return").into(),
                _ => continue,
            };
            let style = || if function { fp::t().caption } else { fp::t().body };
            fonts.label(c, style(), &label, x - fonts.width(style(), &label) / 2.0, y - style().line / 2.0, ink);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn shift_capitalises_one_letter_unless_locked() {
        let mut k = Keyboard::default();
        let mut s = String::new();
        for key in [Key::Shift, Key::Char('a'), Key::Char('b'), Key::Shift, Key::Shift, Key::Char('c'), Key::Char('d')] {
            k.press(key, &mut s, 63);
        }
        assert_eq!(s, "AbCD");
        k.press(Key::Back, &mut s, 63);
        assert_eq!(s, "AbC");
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
                            st.shift = match st.shift {
                                Shift::Off => Shift::Once,
                                Shift::Once => Shift::Locked,
                                Shift::Locked => Shift::Off,
                            };
                            if want_upper != (st.shift != Shift::Off) {
                                taps.push(sp);
                                st.shift = Shift::Off;
                            }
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
        let ev = |kind, code, value| crate::Event { kind, code, x: 0, y: 0, value };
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
