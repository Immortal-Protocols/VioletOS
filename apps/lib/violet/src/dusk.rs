//! Light pages in another light, and in the dark. The stores, Settings and My Violet are drawn on white, in Violet's own greys. In a look
//! whose light is not white each of those greys comes in that look's own tone (`by_day`). With dark pages on, each of the stores' greys is
//! exchanged for the one that has its part in the one scale of dark (faceplate::dark), and that happens where a colour comes onto a
//! canvas: so an edge, a word that fades and what lies half over something are made of the dark ones, and are right by themselves.
//! A colour stays the colour it is, and so does everything whose top byte says that it is meant as it stands (`canvas::PICTURE`): a
//! photograph, another phone's screen, what is drawn for the dark already.
use crate::{canvas::PICTURE, Color};

/// Light and dark, one part after the other: words and the key that does it, a sign, that key under a finger, what stands behind a name
/// (in a tile, on the page), a hint, a chip under a finger, a chip, a field, a tile, an empty phone, the page.
const PARTS: [(u8, u8); 12] =
    [(0x00, 0xF2), (0x1C, 0xE2), (0x26, 0xD9), (0x6A, 0x9E), (0x70, 0x9A), (0x8F, 0x73), (0xCF, 0x30), (0xDF, 0x24), (0xE8, 0x1E), (0xF0, 0x17), (0xF4, 0x12), (0xFF, 0x00)];

/// The same on what lies over a page, a pop-up: its ground is a box, and what stands on it is a step lighter.
const PARTS_ABOVE: [(u8, u8); 12] =
    [(0x00, 0xF2), (0x1C, 0xE2), (0x26, 0xD9), (0x6A, 0x9E), (0x70, 0x9A), (0x8F, 0x73), (0xCF, 0x3A), (0xDF, 0x31), (0xE8, 0x2A), (0xF0, 0x23), (0xF4, 0x1F), (0xFF, 0x17)];

static TABLES: [[u8; 256]; 2] = [between(&PARTS), between(&PARTS_ABOVE)];

/// Every grey between two of them lies between theirs.
const fn between(parts: &[(u8, u8); 12]) -> [u8; 256] {
    let mut out = [0; 256];
    let mut n = 0;
    while n + 1 < parts.len() {
        let ((a, x), (b, y)) = (parts[n], parts[n + 1]);
        let mut v = a as i32;
        while v <= b as i32 {
            let far = (b - a) as i32;
            out[v as usize] = (x as i32 + ((y as i32 - x as i32) * (v - a as i32) * 2 - far) / (2 * far)) as u8;
            v += 1;
        }
        out[a as usize] = x;
        out[b as usize] = y;
        n += 1;
    }
    out
}
/// How a canvas takes the light's colours.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Dusk {
    /// As they are.
    #[default]
    Light,
    Page,
    /// What is drawn lies over a page.
    Above,
}
/// The light's greys in the tones of the look that is worn (`look::by_day`): each grey, and whether there are any.
mod day {
    use super::Color;
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
    static TONES: [AtomicU32; 256] = [const { AtomicU32::new(0) }; 256];
    // (a test that wears something does not dress the canvases of all the others)
    #[cfg(not(test))]
    static ON: AtomicBool = AtomicBool::new(false);
    #[cfg(test)]
    thread_local!(static ON: AtomicBool = const { AtomicBool::new(false) });

    #[cfg(not(test))]
    #[inline]
    pub fn on() -> bool {
        ON.load(Relaxed)
    }
    #[cfg(test)]
    pub fn on() -> bool {
        ON.with(|on| on.load(Relaxed))
    }
    pub fn put(on: bool) {
        #[cfg(not(test))]
        ON.store(on, Relaxed);
        #[cfg(test)]
        ON.with(|o| o.store(on, Relaxed));
    }
    pub fn tone(grey: u32) -> Color {
        TONES[grey as usize & 255].load(Relaxed)
    }
    pub fn set(grey: usize, tone: Color) {
        TONES[grey].store(tone & 0xFF_FFFF, Relaxed);
    }
}
/// From now on what is drawn in the light's greys comes in these, every grey between two of them between theirs; None: as it is.
pub fn by_day(parts: Option<&[(u8, Color); 11]>) {
    if let Some(parts) = parts {
        for pair in parts.windows(2) {
            let ((a, x), (b, y)) = (pair[0], pair[1]);
            for v in a..=b {
                day::set(v as usize, if v == b { y } else { crate::canvas::mix_w(x, y, u32::from(v - a) * 256 / u32::from(b - a)) });
            }
        }
    }
    day::put(parts.is_some());
}
/// Whether they do.
pub fn day_is_worn() -> bool {
    day::on()
}
/// So far from grey (the largest part of a colour less the smallest) it is a colour, and stays.
const COLOUR: u32 = 48;

/// A colour that is meant as it stands.
pub const fn own(c: Color) -> Color {
    PICTURE | c & 0xFF_FFFF
}

/// What a colour is in the dark; its own opacity stays.
pub fn of(c: Color) -> Color {
    taken(c, Dusk::Page)
}
#[inline]
pub(crate) fn taken(c: Color, by: Dusk) -> Color {
    let table = match by {
        // (by day only what is a grey itself: a colour that is nearly one is of the look already)
        Dusk::Light if day::on() && c >> 8 & 255 == c & 255 && c >> 16 & 255 == c & 255 && (c & PICTURE != PICTURE || c >> 24 == 0xFF) => return c & 0xFF00_0000 | day::tone(c & 255),
        Dusk::Light => return c,
        Dusk::Page => &TABLES[0],
        Dusk::Above => &TABLES[1],
    };
    let (r, g, b) = (c >> 16 & 255, c >> 8 & 255, c & 255);
    if r == g && g == b {
        return if c & PICTURE == PICTURE && c >> 24 != 0xFF { c } else { c & 0xFF00_0000 | table[r as usize] as u32 * 0x01_0101 };
    }
    if c >> 24 == PICTURE >> 24 {
        return c;
    }
    let (low, high) = (r.min(g).min(b), r.max(g).max(b));
    let far = (high - low).min(COLOUR) * 256 / COLOUR;
    c & 0xFF00_0000 | crate::canvas::mix_w(table[(low + high) as usize / 2] as u32 * 0x01_0101, c, far) & 0xFF_FFFF
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        faceplate::{dark, studio as st},
        Canvas, Rect,
    };

    #[test]
    fn every_part_of_a_light_page_has_its_own_in_the_dark() {
        assert_eq!(of(st::GROUND), dark::BLACK);
        assert_eq!(of(st::TILE), dark::BOX);
        assert_eq!(of(0xFF70_7070), dark::SECOND);
        assert_eq!(of(0xFF8F_8F8F), dark::HINT);
        assert_eq!(of(st::KEY_PRESSED), dark::WHITE_DOWN);
        assert_eq!(of(st::INK) & 255, 0xF2);
        // the darker of two stays the lighter, one step after the other
        assert!((0..255u32).all(|v| of(0xFF00_0000 | v * 0x01_0101) & 255 >= of(0xFF00_0000 | (v + 1) * 0x01_0101) & 255));
        // a colour is no grey, an ink half there stays half there, and what is meant as it stands stands
        assert_eq!(of(0xFF20_A0C0), 0xFF20_A0C0);
        assert_eq!(of(0x8F00_0000), 0x8FF2_F2F2);
        assert_eq!((of(own(0xFF_FFFF)), of(own(0x40_4041))), (0xFEFF_FFFF, 0xFE40_4041));
        // a pop-up is a box, and its keys are keys
        assert_eq!((taken(st::GROUND, Dusk::Above), taken(st::TILE, Dusk::Above)), (dark::BOX, dark::KEY));
    }

    #[test]
    fn by_day_a_grey_comes_in_the_tone_of_the_look_and_nothing_else_does() {
        let ivory = [0x00, 0x26, 0x5C, 0x7A, 0xA6, 0xC8, 0xDF, 0xE8, 0xF0, 0xF4, 0xFF].map(|v: u8| (v, if v < 0x5C { 0xFF00_0000 | v as u32 * 0x01_0101 } else { 0xFF00_0000 | (v as u32 - 6) << 16 | (v as u32 - 7) << 8 | (v as u32 - 14) }));
        by_day(Some(&ivory));
        let mut c = Canvas::new(40, 40);
        c.fill(c.bounds(), st::GROUND);
        assert_eq!(c.get(2, 2), 0xFFF9_F8F1, "the page");
        c.soft_rect(Rect::new(4, 4, 36, 36), 9.0, st::TILE);
        assert_eq!(c.get(20, 20), 0xFFEA_E9E2, "a box");
        assert_eq!((c.toned(st::INK), c.toned(0x8F00_0000)), (0xFF00_0000, 0x8F00_0000), "words are black, and half of black is half of black");
        assert_eq!((c.toned(0xFF20_A0C0), c.toned(0xFFF3_F2ED)), (0xFF20_A0C0, 0xFFF3_F2ED), "a colour, and what is of the look already");
        assert_eq!(c.toned(own(0xFF_FFFF)), own(0xFF_FFFF), "what is meant as it stands");
        assert!(!c.is_dark() && !c.in_the_dark(true) && c.toned(st::GROUND) & 0xFF_FFFF == 0, "the dark is the dark");
        by_day(None);
        assert!(c.in_the_dark(false));
        assert_eq!(c.toned(st::TILE), st::TILE);
    }

    /// Each way a colour comes onto a canvas exchanges it, and exactly once.
    #[test]
    fn whatever_is_drawn_is_exchanged_once() {
        let r = Rect::new(4, 4, 36, 36);
        let ways: [(&str, &dyn Fn(&mut Canvas, Color)); 9] = [
            ("fill", &|c, k| c.fill(r, k)),
            ("a box", &|c, k| c.round_rect(r, 9.0, k)),
            ("half a box", &|c, k| c.round_rect_alpha(r, 9.0, k, 0.5)),
            ("a soft box", &|c, k| c.soft_rect(r, 9.0, k)),
            ("a disc", &|c, k| c.circle(20.0, 20.0, 12.0, k)),
            ("a ring", &|c, k| c.ring(20.0, 20.0, 12.0, 3.0, k)),
            ("a line", &|c, k| c.line(6.0, 8.0, 34.0, 30.0, 3.0, k)),
            ("words", &|c, k| c.blend_row(6, 20, &[255, 128, 64, 255], k)),
            ("a span", &|c, k| c.blend_span8(20, 4, 36, k, 77)),
        ];
        for (what, draw) in ways {
            for ink in [st::INK, st::TILE, 0xFF70_7070, 0xFF20_A0C0] {
                let (mut light, mut want) = (Canvas::new(40, 40), Canvas::new(40, 40));
                assert!(!light.in_the_dark(true));
                light.fill(light.bounds(), st::GROUND);
                want.fill(want.bounds(), of(st::GROUND));
                draw(&mut light, ink);
                draw(&mut want, of(ink));
                assert!(light.px.iter().zip(want.px.iter()).all(|(a, b)| a & 0xFF_FFFF == b & 0xFF_FFFF), "{what} in {ink:x}");
            }
        }
        // what is meant as it stands comes as it is, and off is off
        let mut c = Canvas::new(40, 40);
        c.in_the_dark(true);
        c.soft_rect(r, 9.0, own(0xFFFF_FFFF));
        assert_eq!(c.get(20, 20) & 0xFF_FFFF, 0xFF_FFFF);
        assert!(c.in_the_dark(false));
        c.fill(r, st::TILE);
        assert_eq!(c.get(20, 20), st::TILE);
    }
}
