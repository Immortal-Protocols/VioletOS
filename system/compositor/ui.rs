//! What Display draws itself: the band, the lock screen, the passcode pad
//! and keyboard, and the prompts (the rules are trusted.rs). Every rectangle
//! is clipped to the rows that are the system's (scene.rs `system_region`),
//! so nothing here can reach the client's rows while an app is shown, and
//! nothing a client presents can reach these: Display alone writes scanout.
//! The font is the system's 5 x 7 one (src/glyphs.h), from the board.
use super::display::Hardware;
use super::scene::{Rect, H, W};
use super::trusted::{self, Ask, Mode, Ui, BAND_H, PROMPT_H, PROMPT_Y};

pub const BG: u32 = 0xff191620;
pub const PANEL: u32 = 0xff302a39;
pub const INK: u32 = 0xffeeeaf8;
pub const ACCENT: u32 = 0xffd1b0fe;
pub const ALERT: u32 = 0xffff5a5f;
pub const OK_GREEN: u32 = 0xff6ee7a8;
pub const AMBER: u32 = 0xffeeb264;
pub const BAND_BG: u32 = 0xff0c0a10;
pub const HOME_BAND_BG: u32 = 0xfff6f5f1;
pub const HOME_MIC_GREEN: u32 = 0xff1f7a4c;

/// Drawing clipped to `clip`, straight into scanout.
pub struct Pen<'a, B: Hardware> {
    pub hw: &'a mut B,
    pub clip: Rect,
}

impl<B: Hardware> Pen<'_, B> {
    pub fn rect(&mut self, x: u32, y: u32, w: u32, h: u32, color: u32) {
        let r = Rect::new(x, y, x.saturating_add(w), y.saturating_add(h)).intersect(&self.clip);
        if r.is_empty() {
            return;
        }
        let screen = self.hw.scanout();
        for row in r.y0..r.y1 {
            if let Some(d) = screen.get_mut((row * W + r.x0) as usize..(row * W + r.x1) as usize) {
                super::blit::fill(d, color);
            }
        }
    }
    pub fn text(&mut self, x: u32, y: u32, s: &[u8], scale: u32, color: u32) {
        for (n, &c) in s.iter().enumerate() {
            let Some(g) = self.hw.glyph(c.to_ascii_uppercase()) else { continue };
            for (col, &bits) in g.iter().enumerate() {
                for bit in 0..7 {
                    if bits & (1 << bit) != 0 {
                        self.rect(x + (6 * n as u32 + col as u32) * scale, y + bit * scale, scale, scale, color);
                    }
                }
            }
        }
    }
    pub fn centered(&mut self, y: u32, s: &[u8], scale: u32, color: u32) {
        let w = (s.len() as u32 * 6 * scale).min(W);
        self.text((W - w) / 2, y, s, scale, color);
    }
}

/// MIC and CAM in the band while an app holds them.
fn lamps<B: Hardware>(p: &mut Pen<B>, indicators: u32, mic_x: u32, cam_x: u32) {
    if indicators & 1 != 0 {
        p.text(mic_x, 44, b"MIC", 3, OK_GREEN);
    }
    if indicators & 2 != 0 {
        p.text(cam_x, 44, b"CAM", 3, ALERT);
    }
}

/// The band while system UI is up: the accent colour no app can put there
/// (no app's pixels reach these rows at all), and still MIC and CAM.
pub fn band_system<B: Hardware>(p: &mut Pen<B>, mode: Mode, indicators: u32) {
    p.rect(0, 0, W, BAND_H, ACCENT);
    p.text(16, 44, b"VIOLET SYSTEM", 3, BG);
    let what: &[u8] = match mode {
        Mode::Lock => b"LOCKED",
        Mode::Entry => b"PASSCODE",
        _ => b"PERMISSION",
    };
    p.text(W - 16 - what.len() as u32 * 18, 44, what, 3, BG);
    if indicators != 0 {
        p.rect(282, 40, 144, 28, BG);
    }
    lamps(p, indicators, 290, 362);
}

/// The band over an app: its name as the Open Runtime gives it (the image's
/// title, or its file name with INSTALLED for one the Agent installed),
/// and MIC and CAM. With no app in front (the app list), the band is bare.
pub fn band_app<B: Hardware>(p: &mut Pen<B>, title: &[u8], installed: bool, indicators: u32) {
    if !installed && title.eq_ignore_ascii_case(b"Home") {
        p.rect(0, 0, W, BAND_H, HOME_BAND_BG);
        if indicators & 1 != 0 {
            p.text(W - 16 - 3 * 18, 44, b"MIC", 3, HOME_MIC_GREEN);
        }
        if indicators & 2 != 0 {
            p.text(W - 16 - 7 * 18, 44, b"CAM", 3, ALERT);
        }
        return;
    }
    p.rect(0, 0, W, BAND_H, BAND_BG);
    p.text(16, 44, title, 3, INK);
    if installed {
        p.text(16 + (title.len() as u32 + 1) * 18, 47, b"INSTALLED", 2, AMBER);
    }
    lamps(p, indicators, W - 16 - 3 * 18, W - 16 - 7 * 18);
}

/// The lock screen or the passcode pad, below the band. `wait`: seconds of
/// back-off left; `notes` and `warnings`: counts the lock screen shows (never
/// who sent a notification or what it says).
pub fn overlay<B: Hardware>(p: &mut Pen<B>, ui: &Ui, mode: Mode, wait: u64, notes: u32, warnings: u32) {
    let pass = &ui.pass;
    p.rect(0, BAND_H, W, H - BAND_H, BG);
    p.centered(150, pass.title().as_bytes(), 5, INK);
    let mut digits = [0u8; 20];
    let mut line = [0u8; 40];
    let n = if wait > 0 {
        join(&mut line, &[b"TRY AGAIN IN ", trusted::dec(wait, &mut digits), b" S"])
    } else {
        join(&mut line, &[pass.note.as_bytes()])
    };
    p.centered(250, &line[..n], 3, ALERT);
    // A dot per character: smaller ones for a long passcode.
    let n = pass.digits.len as u32;
    let pitch = if n > 14 { 20 } else { 48 };
    let x0 = 360u32.saturating_sub((n * pitch) / 2);
    for k in 0..n {
        p.rect(x0 + k * pitch + pitch / 5, 330, pitch * 5 / 8, pitch * 5 / 8, ACCENT);
    }
    if mode == Mode::Lock {
        if notes > 0 {
            let mut buf = [0u8; 40];
            let n = if notes == 1 {
                join(&mut buf, &[b"1 NOTIFICATION"])
            } else {
                join(&mut buf, &[trusted::dec(notes as u64, &mut digits), b" NOTIFICATIONS"])
            };
            p.centered(440, &buf[..n], 3, INK);
        }
        if warnings > 0 {
            let mut buf = [0u8; 40];
            let n = join(&mut buf, &[b"SHIELD WARNINGS: ", trusted::dec(warnings as u64, &mut digits)]);
            p.centered(490, &buf[..n], 3, AMBER);
        }
    } else {
        p.centered(440, b"ON THE SYSTEM KEYPAD", 3, ACCENT);
        p.centered(480, b"NO APP SEES THESE KEYS", 3, ACCENT);
    }
    let cancel = mode == Mode::Entry;
    let shift = pass.shift;
    let key = |p: &mut Pen<B>, key: u8, [x, y, w, h]: [u32; 4]| {
        let lit = key == trusted::SHIFT && shift;
        p.rect(x, y, w, h, if lit { ACCENT } else { PANEL });
        let glyph = [if key < 10 { b'0' + key } else { key }];
        let (label, scale): (&[u8], u32) = match key {
            trusted::DEL => (b"DEL", if pass.keyboard { 3 } else { 4 }),
            trusted::OK => (b"OK", 5),
            trusted::CANCEL => (b"CANCEL", 4),
            trusted::SWITCH => (if pass.keyboard { b"123" } else { b"ABC" }, 4),
            trusted::SHIFT => (b"SHIFT", 3),
            _ => (&glyph, if pass.keyboard { 5 } else { 7 }),
        };
        // Letters are drawn as capitals (the system font has no others);
        // they type in lower case unless SHIFT is lit, and in the accent
        // colour while it is.
        let ink = if lit { BG } else if shift && key.is_ascii_lowercase() { ACCENT } else { INK };
        let tw = (label.len() as u32 * 6 * scale).saturating_sub(scale);
        p.text(x + w.saturating_sub(tw) / 2, y + h.saturating_sub(7 * scale) / 2, label, scale, ink);
    };
    if pass.keyboard {
        for n in trusted::kb_keys(cancel) {
            let (k, r) = trusted::kb_key(n);
            key(p, k, r);
        }
    } else {
        for n in trusted::pad_keys(cancel) {
            key(p, trusted::pad_key(n), trusted::pad_rect(n));
        }
    }
}

/// A prompt, over whatever the screen showed (`clear`: the lock screen or
/// the pad was up, and goes from around it).
pub fn prompt<B: Hardware>(p: &mut Pen<B>, ask: &Ask, clear: bool) {
    if clear {
        p.rect(0, BAND_H, W, H - BAND_H, BG);
    }
    let (y, h) = (PROMPT_Y, PROMPT_H);
    p.rect(40, y, 640, h, ACCENT);
    p.rect(46, y + 6, 628, h - 12, PANEL);
    p.centered(y + 40, b"VIOLET SYSTEM", 3, ACCENT);
    if ask.cap == trusted::CAP_PAIR {
        return pair_prompt(p, ask);
    }
    let title: &[u8] = if ask.len == 0 { b"AN APP" } else { ask.title() };
    p.centered(y + 110, title, 5, INK);
    if ask.installed || ask.len == 0 {
        p.centered(y + 170, b"INSTALLED BY VIOLET AGENT", 2, AMBER);
    }
    p.centered(y + 220, b"WANTS TO", 3, INK);
    p.centered(y + 260, trusted::cap_words(ask.cap).unwrap_or("").as_bytes(), 3, INK);
    for (b, label, bg, ink) in [(trusted::DENY, &b"DENY"[..], BG, INK), (trusted::ALLOW, &b"ALLOW"[..], ACCENT, BG)] {
        let [x, by, w, bh] = trusted::prompt_rect(b);
        p.rect(x, by, w, bh, bg);
        let tw = label.len() as u32 * 24 - 4;
        p.text(x + (w - tw) / 2, by + (bh - 28) / 2, label, 4, ink);
    }
}

/// Pairing a Bluetooth device: its name, the six digits to compare (or to
/// type on it), CANCEL and PAIR (trusted.rs DENY and ALLOW).
fn pair_prompt<B: Hardware>(p: &mut Pen<B>, ask: &Ask) {
    let y = PROMPT_Y;
    p.centered(y + 100, b"PAIR WITH", 3, INK);
    let title: &[u8] = if ask.len == 0 { b"A DEVICE" } else { ask.title() };
    p.centered(y + 150, title, 5, INK);
    let (one, two): (&[u8], &[u8]) = match ask.kind {
        trusted::PAIR_NUMERIC => (b"PAIR ONLY IF THE OTHER", b"DEVICE SHOWS THIS CODE"),
        trusted::PAIR_PASSKEY => (b"TYPE THIS CODE ON IT", b"THEN PRESS ITS ENTER KEY"),
        _ => (b"IT SHOWS NO CODE: PAIR ONLY", b"IF YOU ARE PAIRING IT NOW"),
    };
    if ask.kind != trusted::PAIR_JUST_WORKS && ask.code.iter().all(|c| c.is_ascii_digit()) {
        p.centered(y + 230, &ask.code, 8, ACCENT);
    }
    p.centered(y + 310, one, 2, INK);
    p.centered(y + 340, two, 2, INK);
    for (b, label, bg, ink) in [(trusted::DENY, &b"CANCEL"[..], BG, INK), (trusted::ALLOW, &b"PAIR"[..], ACCENT, BG)] {
        let [x, by, w, bh] = trusted::prompt_rect(b);
        p.rect(x, by, w, bh, bg);
        let tw = label.len() as u32 * 24 - 4;
        p.text(x + (w - tw) / 2, by + (bh - 28) / 2, label, 4, ink);
    }
}

/// `parts` one after another into `out`; how many bytes.
fn join(out: &mut [u8], parts: &[&[u8]]) -> usize {
    let mut n = 0;
    for part in parts {
        for &b in part.iter() {
            if n < out.len() {
                out[n] = b;
                n += 1;
            }
        }
    }
    n
}
