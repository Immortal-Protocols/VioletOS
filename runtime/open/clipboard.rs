//! The only clipboard. Descriptors never hold pending replies. A real
//! button release or keyboard chord grants one transfer to the current pid.
use super::abi::{EVENT_KEY_DOWN, EVENT_KEY_UP};
use alloc::vec::Vec;

pub const MAX: usize = 16384;
const SELECT: u16 = 1;
const COPY: u16 = 2;
const ALL: u16 = 3;
const CUT: u16 = 4;
const PASTE: u16 = 5;
const UNDO: u16 = 6;
const MORE: u16 = 7;
// 44 pt pill centred in a 60 pt touch band, with space for both handles.
const HEIGHT: i32 = 120;
const PILL: i32 = 88;
const INK: &[u8] = include_bytes!("edit-art.bin");
// Keep the Studio masks within Open's fixed package window. Decode only
// visible scanlines, once per cell, with no heap allocation during drawing.
fn scanline(action: u16, row: i32, dst: &mut [u8; 144]) {
    let i = 7 + ((action as usize - 1) * 40 + row as usize) * 2;
    let mut src = 7 + 7 * 40 * 2 + u16::from_le_bytes([INK[i], INK[i + 1]]) as usize;
    let mut x = 0;
    while x < dst.len() {
        let end = x + INK[src] as usize;
        dst[x..end].fill(INK[src + 1]);
        x = end;
        src += 2;
    }
}

#[derive(Default)]
pub struct Clipboard {
    text: Vec<u8>,
    grant: Option<(u32, u16, u64)>,
    mods: u8,
    menu: Option<Menu>,
    // A contact belongs to the system until lift, even if its menu closes
    // or its app loses focus. Some controllers omit the primary slot ID.
    primary: Option<u8>,
    hidden_slots: u16,
    dirty: Option<[u32; 4]>,
}

/// Removed from the clipboard before looking at the caller's buffer.
/// A bad address drops this permit, and commit takes it by value.
pub struct WritePermit(usize);

impl Clipboard {
    pub fn issue(&mut self, pid: u32, code: u16, now: u64) {
        self.grant = matches!(code, COPY | ALL | CUT | PASTE).then_some((pid, code, now));
        self.close(now);
    }
    /// A failed transfer by the intended recipient spends its authorization.
    /// Another process cannot spend it by probing an inherited descriptor.
    fn take_grant(&mut self, front: Option<u32>) -> Option<(u16, u64)> {
        let (pid, code, at) = self.grant?;
        if front != Some(pid) { return None; }
        self.grant = None;
        Some((code, at))
    }
    pub fn reject_transfer(&mut self, front: Option<u32>) {
        let _ = self.take_grant(front);
    }
    fn consume(&mut self, front: Option<u32>, paste: bool, now: u64) -> bool {
        self.take_grant(front).is_some_and(|(code, at)| {
            (code == PASTE) == paste && now.wrapping_sub(at) < 1_000_000_000
        })
    }
    pub fn begin_write(&mut self, front: Option<u32>, now: u64, writable: bool, len: usize) -> Option<WritePermit> {
        (self.consume(front, false, now) && writable && (1..=MAX).contains(&len)).then_some(WritePermit(len))
    }
    pub fn commit(&mut self, permit: WritePermit, data: &[u8]) -> bool {
        if data.len() != permit.0 || core::str::from_utf8(data).is_err() {
            return false;
        }
        self.text.fill(0);
        self.text.clear();
        self.text.extend_from_slice(data);
        true
    }
    pub fn read(&mut self, front: Option<u32>, len: usize, now: u64, readable: bool) -> Option<&[u8]> {
        if !self.consume(front, true, now) || !readable || len < self.text.len() {
            return None;
        }
        Some(&self.text)
    }
    /// Focus, lock, modal coverage, exec and exit revoke the destination,
    /// never the text. Held modifiers cannot migrate to another app.
    pub fn blur(&mut self) {
        *self = Self {
            text: core::mem::take(&mut self.text),
            primary: self.primary,
            hidden_slots: self.hidden_slots,
            ..Self::default()
        };
    }
    pub fn key(&mut self, kind: u16, code: u16) -> Option<u16> {
        if !matches!(kind, EVENT_KEY_DOWN | EVENT_KEY_UP) || code & 0xff00 != 0x100 {
            return None;
        }
        let usage = code & 255;
        if (0xe0..=0xe7).contains(&usage) {
            let bit = 1 << (usage - 0xe0);
            if kind == EVENT_KEY_DOWN {
                self.mods |= bit;
            } else {
                self.mods &= !bit;
            }
            return None;
        }
        if kind != EVENT_KEY_DOWN {
            return None;
        }
        self.grant = None;
        if self.mods & 0x99 == 0 || self.mods & 0x44 != 0 {
            return None;
        }
        match (usage, self.mods & 0x22 != 0) {
            (4, false) => Some(SELECT),
            (6, false) => Some(COPY),
            (6, true) => Some(ALL),
            (27, false) => Some(CUT),
            (25, false) => Some(PASTE),
            (29, false) => Some(UNDO),
            _ => None,
        }
    }
    pub fn open(&mut self, mask: u16, anchor: [i32; 4], reduced: bool, now: u64) -> bool {
        if self.primary.is_some() {
            return false;
        }
        let [l, t, r, b] = anchor;
        if l < 0 || l > r || r > 720 || t < 0 || t > b || b > 1600 || mask & !0xfe != 0 {
            return false;
        }
        // Clients describe the field. Only the system knows whether Paste
        // is useful. Keep the reply identical even for a paste-only field.
        // Older clients also request the hardware-only Copy All and Undo.
        let mut visible = mask & !((1 << ALL) | (1 << UNDO));
        if self.text.is_empty() {
            visible &= !(1 << PASTE);
        }
        let above = t >= 392 || b + HEIGHT + 16 > 1120;
        let top = if above { t - 16 - HEIGHT } else { b + 16 };
        if top < 48 || top + HEIGHT > 1488 {
            return false;
        }
        if visible == 0 {
            self.grant = None;
            self.close(now);
            return true;
        }
        let mut next = Menu::new(visible, (l + r) / 2, top, above, reduced, now);
        if let Some(last) = self.menu.take() {
            self.damage(last.bounds());
            if !reduced && last.above == next.above && (last.top - next.top).abs() < HEIGHT {
                next.start = last.sample(now);
            }
        }
        self.grant = None;
        self.damage(next.bounds());
        self.menu = Some(next);
        true
    }
    pub fn showing(&self) -> bool {
        self.menu.as_ref().is_some_and(|m| !m.closing)
    }
    pub fn close(&mut self, now: u64) {
        if let Some(m) = self.menu.as_mut().filter(|m| !m.closing) {
            m.start = m.sample(now);
            m.since = now;
            m.next = Some(now);
            m.closing = true;
            m.held = None;
            let b = m.bounds();
            self.damage(b);
        }
    }
    pub fn cancel_contact(&mut self) {
        self.primary = None;
        let Some(m) = &mut self.menu else { return };
        if m.held.take().is_some() {
            let b = m.bounds();
            self.damage(b);
        }
    }
    /// Only Display's reports. A gesture, app event, lost lift or benchmark
    /// injection must never substitute for a tap. Some(0) consumes a press.
    pub fn touch(&mut self, x: i32, y: i32, down: bool, slot: Option<u8>, held_by_app: bool, now: u64) -> Option<u16> {
        let captured = self.primary.is_some();
        if !captured && down && !held_by_app {
            // A fresh primary down can reuse an ID from an earlier snapshot.
            if let Some(id) = slot.filter(|&id| id < 16) {
                self.hidden_slots &= !(1 << id);
            }
        }
        let action = self.menu_touch(x, y, down, held_by_app, now);
        if !captured && action.is_none() {
            return None;
        }
        if down {
            let id = *self.primary.get_or_insert(slot.unwrap_or(u8::MAX));
            if id < 16 { self.hidden_slots |= 1 << id; }
        } else {
            self.primary = None;
        }
        Some(action.unwrap_or(0))
    }

    /// Filter the independent slot snapshot before counting contacts. A
    /// secondary finger on the menu cannot authorize an edit, or start an
    /// app gesture by sliding off the menu. Existing app drags keep ownership.
    pub fn filter_slots(&mut self, slots: impl Iterator<Item = (u8, i32, i32, bool)>) -> u16 {
        let mut hidden = 0;
        for (id, x, y, app_held) in slots {
            if id >= 16 { continue; }
            let owned = self.primary == Some(id) || self.hidden_slots & (1 << id) != 0;
            let on_menu = self.menu.as_ref().is_some_and(|m| !m.closing && m.hit(x, y).is_some());
            if owned || (!app_held && (self.primary == Some(u8::MAX) || on_menu)) {
                hidden |= 1 << id;
            }
        }
        self.hidden_slots = hidden;
        hidden
    }

    fn menu_touch(&mut self, x: i32, y: i32, down: bool, held_by_app: bool, now: u64) -> Option<u16> {
        if held_by_app {
            return None;
        } // lift of the initial long press
        if down {
            self.grant = None;
        }
        let m = self.menu.as_mut().filter(|m| !m.closing)?;
        let b = m.bounds();
        let hit = m.hit(x, y);
        if let Some((code, inside)) = m.held {
            if !down {
                let release = if (x, y) == (0, 0) { inside } else { hit == Some(code) };
                m.held = None;
                self.damage(b);
                return Some(if release { code } else { 0 });
            }
            if inside != (hit == Some(code)) {
                m.held = Some((code, !inside));
                self.damage(b);
            }
            return Some(0);
        }
        if !down {
            return None;
        }
        if let Some(code) = hit {
            // A repositioned button cannot claim a tap before its label appears.
            let ready = m.visible_at.is_some_and(|at| now.saturating_sub(at) >= 65_000_000);
            m.held = Some((if ready { code } else { 0 }, ready));
            self.damage(b);
            return Some(0);
        }
        self.close(now);
        None
    }
    fn damage(&mut self, b: [u32; 4]) {
        self.dirty = Some(
            self.dirty
                .map_or(b, |a| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]),
        );
    }
    pub fn deadline(&self) -> Option<u64> {
        self.menu.as_ref().and_then(|m| m.next)
    }
    pub fn tick(&mut self, now: u64) -> Option<[u32; 4]> {
        if let Some(m) = self.menu.as_mut().filter(|m| m.next.is_some_and(|t| t <= now)) {
            let b = m.bounds();
            let done = m.reduced || now.saturating_sub(m.since) >= if m.closing { 150_000_000 } else { 260_000_000 };
            m.next = (!done).then_some(now + 8_333_333);
            m.progress = if done { 1. } else { m.sample(now).0 };
            if done && m.closing {
                self.menu = None;
            }
            self.damage(b);
        }
        self.dirty.take()
    }
    /// Composite the system-owned menu after copying app pixels. Never trust
    /// a drawing or a hit-test supplied by an app for the Paste button.
    pub fn draw(&mut self, clip: [u32; 4], now: u64, mut pixel: impl FnMut(usize, usize, u32, u32)) {
        let Some(m) = &mut self.menu else { return };
        let p = m.progress.clamp(0., 1.);
        if p <= 0. {
            return;
        }
        // The shell lifts from the selection. Keep glyphs at native resolution
        // throughout, without stretching the letters or changing their baseline.
        let travel = 1. - p;
        let w = m.width - (m.width as f32 * 0.14 * travel) as i32;
        let h = PILL - (12. * travel) as i32;
        let x = m.left + (m.origin - m.left) * (m.width - w) / m.width;
        let y = m.top + (HEIGHT - h) / 2 + ((if m.above { 10. } else { -10. }) * travel) as i32;
        let reveal = ((p - 0.32) * 1.65).clamp(0., 1.);
        let [x0, y0, x1, y1] = clip.map(|a| a as i32);
        if x0 <= x && x1 >= x + w && y0 <= y && y1 >= y + h && p >= 0.94 && m.visible_at.is_none() {
            m.visible_at = Some(now);
        }
        let r = h.min(w) / 2;
        for j in y.max(y0)..(y + h).min(y1) {
            let row = j - y - h / 2;
            let dy = (j - y).max(h - 1 - (j - y)) - (h - 1 - r);
            let mut col = 0;
            let mut decoded = 0;
            let mut mask = [0u8; 144];
            for i in x.max(x0)..(x + w).min(x1) {
                let dx = (i - x).max(w - 1 - (i - x)) - (w - 1 - r);
                let edge = if dx > 0 && dy > 0 {
                    ((r * r + r - dx * dx - dy * dy) * 128 / r).clamp(0, 256)
                } else {
                    256
                };
                if edge == 0 {
                    continue;
                }
                let u = i - m.left;
                while col + 1 < m.count && u >= m.cells[col].1 {
                    col += 1;
                }
                let (action, right) = m.cells[col];
                let left = if col == 0 { 0 } else { m.cells[col - 1].1 };
                let bg = if m.held == Some((action, true)) { 224 } else { 240 };
                // Inset the outer labels from the rounded caps. The dividers sit
                // at the centres of the spaces between adjacent labels.
                let centre = (left + right) / 2 + if col == 0 { 6 } else { 0 }
                    - if col + 1 == m.count { 6 } else { 0 };
                let (a, b) = (u - centre + 72, row + 20);
                let ink = if (0..144).contains(&a) && (0..40).contains(&b) {
                    if action != decoded {
                        scanline(action, b, &mut mask);
                        decoded = action;
                    }
                    mask[a as usize] as u32
                } else {
                    0
                };
                let ink = if col > 0 && u == left && (-16..16).contains(&row) {
                    30
                } else {
                    ink
                };
                let tone = bg * (255 - (ink as f32 * reveal) as u32) / 255;
                pixel(i as usize, j as usize, tone, (edge as f32 * p) as u32);
            }
        }
    }
}
struct Menu {
    cells: [(u16, i32); 5],
    count: usize,
    left: i32,
    top: i32,
    width: i32,
    origin: i32,
    above: bool,
    held: Option<(u16, bool)>,
    visible_at: Option<u64>,
    since: u64,
    next: Option<u64>,
    start: (f32, f32),
    progress: f32,
    reduced: bool,
    closing: bool,
}
impl Menu {
    fn new(mask: u16, origin: i32, top: i32, above: bool, reduced: bool, now: u64) -> Self {
        let mut cells = [(0, 0); 5];
        let mut width = 0;
        let mut count = 0;
        // Paste leads only when a transfer is possible. Keep the other
        // actions in place relative to one another as the range changes.
        let total = mask.count_ones() as usize;
        // Keep the same layout when a hardware key raises the slider mid-tap.
        // Its ink is composited last, and its entire drag area stays reachable.
        use super::volume_hud::{METER, TOUCH_LEFT};
        let beside = top < METER[3] as i32 && top + HEIGHT > METER[1] as i32;
        let right = if beside { TOUCH_LEFT - 8 } else { 696 };
        let padding = if beside && total == 5 { 46 } else { 52 };
        for code in [PASTE, COPY, SELECT, CUT, MORE] {
            if mask & (1 << code) == 0 {
                continue;
            }
            // Only the five-action menu needs tighter spacing beside the rail.
            let ink = INK[code as usize - 1] as i32;
            width += ink + padding;
            if count == 0 { width += 12; }
            if count + 1 == total { width += 12; }
            cells[count] = (code, width);
            count += 1;
        }
        // Even all five actions (including link options) fit between
        // the Studio margins. Short menus stay centred on the word.
        let left = (origin - width / 2).clamp(24, right - width);
        Self {
            cells,
            count,
            left,
            top,
            width,
            origin: origin.clamp(left, left + width),
            above,
            held: None,
            visible_at: None,
            since: now,
            next: Some(now),
            start: (0., 3.5),
            progress: 0.,
            reduced,
            closing: false,
        }
    }
    fn bounds(&self) -> [u32; 4] {
        [self.left - 8, self.top, self.left + self.width + 8, self.top + HEIGHT].map(|a| a as u32)
    }
    fn hit(&self, x: i32, y: i32) -> Option<u16> {
        if x < self.left || !(self.top..self.top + HEIGHT).contains(&y) {
            return None;
        }
        self.cells[..self.count]
            .iter()
            .find(|c| x - self.left < c.1)
            .map(|c| c.0)
    }
    fn sample(&self, now: u64) -> (f32, f32) {
        let target = if self.closing { 0. } else { 1. };
        if self.reduced || self.next.is_none() {
            return (target, 0.);
        }
        let dt = now.saturating_sub(self.since) as f32 * 1e-9;
        let (x, v) = super::app_motion::edit_spring(self.start.0 - target, self.start.1, dt, self.closing);
        (x + target, v)
    }
}
