//! The lock and the passcode on the phone, in the phone's own letters. Which keys there are, where a touch is on one, when it counts and what a passcode is worth is trusted.rs, unchanged: every key here is drawn within the rectangle it is judged
//! by. (Until 28 December the phone had the plain look here, capitals of five by seven points in boxes, and it stood there in one picture and was gone in one.)
//!
//! It comes and goes as a question does (ask_card.rs): the black round the camera gets as large as the glass, what is written goes with it, and the page behind gets darker until it is under it. It is black over every page.
//! Nothing is painted round the camera that says that it is genuine: no ring and no disk, here as anywhere (README, "What is enforced today").
use super::ask_card::{sheet, Body, Carried, Way, BLACK, GREY, QUESTION, SECOND, WHITE, WHY};
use super::prompt_type::{self, Face};
use super::things::{things, Stands, Things};
use super::{join, sinf, trusted, Hardware, Pen, W};
use trusted::Mode;

/// What stands there: all of it that is seen, and nothing of a passcode but how many characters were typed.
#[derive(Clone, Copy)]
pub struct Pad {
    pub mode: Mode,
    pub keyboard: bool,
    pub shift: bool,
    /// In the plain look's words (trusted.rs `Pass`).
    pub title: &'static str,
    pub note: &'static str,
    /// Seconds until another try.
    pub wait: u64,
    pub notes: u32,
    pub warnings: u32,
    pub finger: &'static str,
    pub typed: u32,
    /// How long ago it was wrong (s), as long as that is shown.
    pub wrong: Option<f32>,
}
/// So long the dots shake after a wrong passcode; how often, and how far (device px).
pub const SHAKES: f32 = 0.40;
const TIMES: f32 = 3.0;
const FAR: f32 = 22.0;

/// The figures on the keys: those of a pairing, so much smaller.
const FIGURES: Face = prompt_type::face(3);
const FIGURE: f32 = 0.58;
/// A key of the pad is as large as this, in the middle of its rectangle.
const ROUND: u32 = 136;
/// Where the lines stand: what it wants, the dots, what is to be said of it, and three more.
const TITLE_Y: u32 = 226;
const DOTS_Y: u32 = 320;
const NOTE_Y: u32 = 372;
const MORE_Y: u32 = 452;

/// A line of the plain look as it is said here: only its first letter is large.
fn said(text: &str, out: &mut [u8; 40]) -> usize {
    let n = text.len().min(out.len());
    for (k, (to, b)) in out.iter_mut().zip(text.bytes().take(n)).enumerate() {
        *to = if k == 0 { b } else { b.to_ascii_lowercase() };
    }
    n
}

/// One picture of it.
pub struct Page<'a> {
    pad: &'a Pad,
    pub body: Body,
    carried: Option<Carried>,
    seen: f32,
}
impl<'a> Page<'a> {
    /// `from`: the black it comes out of.
    pub fn new(pad: &'a Pad, way: &Way, from: &Body) -> Page<'a> {
        let body = from.over_all(way.at);
        let (seen, soft) = way.clear();
        let open = *way == Way::OPEN;
        Page { pad, body, carried: (!open).then(|| sheet(way.at, soft)), seen: if open { 1.0 } else { seen } }
    }
    pub fn rows(&self) -> u32 {
        (self.body.h + 2.0) as u32
    }
    /// Where what stands on it stands in this picture.
    pub fn stands(&self) -> Stands<'_> {
        Stands { share: (self.seen * 256.0 + 0.5) as u32, by: self.carried.as_ref() }
    }
    /// The rows of all of it that are in the pen's clip.
    pub fn draw<B: Hardware>(&self, p: &mut Pen<B>) {
        for y in p.clip.y0..p.clip.y1.min(self.rows()) {
            self.body.row(p, y);
        }
        things().begin(|t| self.lay(t));
        things().draw(p, self.stands());
    }
    /// What stands on it.
    pub fn lay(&self, t: &mut Things) {
        let pad = self.pad;
        let mut line = [0u8; 40];
        let title: &[u8] = if pad.mode == Mode::Lock && pad.title == "LOCKED" {
            b"Enter your passcode"
        } else {
            let n = said(pad.title, &mut line);
            &line[..n]
        };
        QUESTION.centre(t, TITLE_Y, title, WHITE);
        self.dots(t);
        // what is to be said of it
        let (mut line, mut digits) = ([0u8; 40], [0u8; 20]);
        let n = if pad.wait > 0 { join(&mut line, &[b"Try again in ", trusted::dec(pad.wait, &mut digits), b" s"]) } else { said(pad.note, &mut line) };
        WHY.centre(t, NOTE_Y, &line[..n], SECOND);
        let mut y = MORE_Y;
        let mut more = |t: &mut Things, parts: &[&[u8]]| {
            let mut line = [0u8; 40];
            let n = join(&mut line, parts);
            WHY.centre(t, y, &line[..n], SECOND);
            y += WHY.line;
        };
        if pad.mode == Mode::Lock {
            if pad.notes > 0 {
                more(t, &[trusted::dec(pad.notes as u64, &mut digits), if pad.notes == 1 { b" notification" } else { b" notifications" }]);
            }
            if pad.warnings > 0 {
                more(t, &[trusted::dec(pad.warnings as u64, &mut digits), if pad.warnings == 1 { b" warning of the Shield" } else { b" warnings of the Shield" }]);
            }
            let mut line = [0u8; 40];
            let n = said(pad.finger, &mut line);
            if n > 0 {
                more(t, &[&line[..n]]);
            }
        } else {
            more(t, &[b"This is the phone itself."]);
            more(t, &[b"No app sees these keys."]);
        }
        let cancel = pad.mode == Mode::Entry;
        if pad.keyboard {
            for (k, r) in trusted::kb_keys(cancel).map(trusted::kb_key) {
                self.key(t, k, r);
            }
        } else {
            for n in trusted::pad_keys(cancel) {
                self.key(t, trusted::pad_key(n), trusted::pad_rect(n));
            }
        }
    }
    /// One for each character. After a wrong one they shake, once and shortly, and are gone.
    fn dots(&self, t: &mut Things) {
        let n = self.pad.typed;
        let (pitch, wide) = if n > 14 { (20, 12) } else { (44, 20) };
        let (aside, light) = self.pad.wrong.map_or((0.0, 1.0), |t| {
            let k = (t / SHAKES).clamp(0.0, 1.0);
            (FAR * sinf(k * TIMES * core::f32::consts::TAU) * (1.0 - k), 1.0 - ((k - 0.7) / 0.3).clamp(0.0, 1.0))
        });
        let from = (W as f32 - (n * pitch) as f32) / 2.0 + aside;
        let tone = prompt_type::blend(BLACK, WHITE, (light * 255.0) as u32);
        for k in 0..n {
            let x = from + (k * pitch) as f32 + (pitch - wide) as f32 / 2.0;
            t.key([x, (DOTS_Y - wide / 2) as f32, wide as f32, wide as f32], wide as f32 / 2.0, tone);
        }
    }
    fn key(&self, t: &mut Things, code: u8, [x, y, w, h]: [u32; 4]) {
        let pad = self.pad;
        let white = code == trusted::OK || code == trusted::SHIFT && pad.shift;
        let (tone, ink) = if white { (WHITE, BLACK) } else { (GREY, WHITE) };
        let word: &[u8] = match code {
            trusted::DEL => b"Delete",
            trusted::OK => b"OK",
            trusted::CANCEL => b"Cancel",
            trusted::SWITCH => if pad.keyboard { b"123" } else { b"ABC" },
            trusted::SHIFT => b"Shift",
            _ => b"",
        };
        // (round on the pad; a box on the keyboard, whose keys are narrow; and what is a word there and no key stands on nothing)
        let ([kx, ky, kw, kh], r) = match code {
            trusted::CANCEL => ([x, y, w, h], h / 2),
            trusted::SWITCH => ([x + (w - 160) / 2, y + (h - 80) / 2, 160, 80], 40),
            _ if pad.keyboard => ([x, y, w, h], 20),
            _ => ([x + (w - ROUND) / 2, y + (h - ROUND) / 2, ROUND, ROUND], ROUND / 2),
        };
        if code != trusted::DEL || pad.keyboard {
            t.key([kx as f32, ky as f32, kw as f32, kh as f32], r as f32, tone);
        }
        let middle = ((2 * x + w) * 8) as i32;
        if !word.is_empty() {
            let face = if pad.keyboard && matches!(code, trusted::DEL | trusted::SHIFT) { &WHY } else { &QUESTION };
            face.print(t, middle - face.width(word) as i32 / 2, y + (h - face.line) / 2, word, ink, None);
        } else if code < 10 && !pad.keyboard {
            // (a figure, smaller than it is kept, about the middle of its key)
            let at = ((2 * x + w) as f32 / 2.0, (2 * y + h) as f32 / 2.0);
            let glyph = [b'0' + code];
            FIGURES.print(t, middle - FIGURES.width(&glyph) as i32 / 2, y + (h - FIGURES.line) / 2, &glyph, ink, Some((FIGURE, at)));
        } else {
            let glyph = [if code < 10 { b'0' + code } else if pad.shift { code.to_ascii_uppercase() } else { code }];
            QUESTION.print(t, middle - QUESTION.width(&glyph) as i32 / 2, y + (h - QUESTION.line) / 2, &glyph, ink, None);
        }
    }
}

#[cfg(test)]
#[path = "tests/pad_page.rs"]
mod tests;
