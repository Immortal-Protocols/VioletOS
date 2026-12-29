//! The tones of a page that is drawn for light and for dark alike (My Violet, and the page of an app one made: `product`). The light greys are the stores', the dark ones
//! the system's one scale (faceplate::dark).
use super::parts as p;
use crate::{
    dusk::own,
    faceplate::{dark, studio as st},
    mix, Color,
};

pub struct Tones {
    pub page: Color,
    pub tile: Color,
    /// A row under a finger, and a round key.
    pub key: Color,
    pub down: Color,
    pub ink: Color,
    /// Words that are not the point, in a box and on the page.
    pub soft: Color,
    pub quiet: Color,
    /// The one strong thing, the same under a finger, and what stands on it.
    pub full: Color,
    pub full_down: Color,
    pub on: Color,
    pub slot: Color,
    pub knob: Color,
    /// A small key in a row, the same under a finger; and a thin line between two things on the page.
    pub pill: Color,
    pub pill_down: Color,
    pub line: Color,
    /// The marker's ink.
    pub mark: Color,
}

pub const LIGHT: Tones = Tones {
    page: st::GROUND,
    tile: st::TILE,
    key: 0xFFE4_E4E4,
    down: 0xFFD6_D6D6,
    ink: st::INK,
    soft: p::SOFT_TILE,
    quiet: p::SOFT,
    full: st::KEY,
    full_down: st::KEY_PRESSED,
    on: st::ON_KEY,
    slot: 0xFFD2_D2D2,
    knob: 0xFFFF_FFFF,
    pill: p::PILL,
    pill_down: 0xFFCF_CFCF,
    // (on an ivory page as well: a lighter one is lost there)
    line: 0xFFC8_C8C8,
    mark: p::MARK,
};
/// The dark pages, and the one that is black on every phone: Violet's own. They are meant as they stand, whatever tone the light has that is
/// worn (violet::dusk).
pub const DARK: Tones = Tones {
    page: own(dark::BLACK),
    tile: own(dark::BOX),
    key: own(dark::KEY),
    down: own(dark::DOWN),
    ink: own(dark::WORDS),
    soft: own(dark::SECOND),
    quiet: own(dark::SECOND),
    full: own(dark::WHITE),
    full_down: own(dark::WHITE_DOWN),
    on: own(dark::BLACK),
    slot: own(dark::DOWN),
    knob: own(dark::SECOND),
    pill: own(dark::KEY),
    pill_down: own(dark::DOWN),
    line: own(dark::KEY),
    mark: own(dark::WORDS),
};
impl Tones {
    pub fn dark(&self) -> bool {
        self.page & 0xFF_FFFF == 0
    }
}
/// Between two tones of a page; what is meant as it stands stays so.
pub fn between(a: Color, b: Color, k: f32) -> Color {
    a & 0xFF00_0000 | mix(a, b, k) & 0xFF_FFFF
}
