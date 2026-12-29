//! The greys of Home's own pages beside its tiles: search, Rename, the cards of an update and of what the Mac offers, what is new. On a
//! light page Studio's, in the tones of the look that is worn (look `of_day`: beside ivory tiles they are ivory), on a dark one the
//! system's one scale (faceplate::dark). The names are Studio's.
use std::cell::Cell;
use violet::faceplate::{self as fp, dark, look::of_day, studio as st};
use violet::Color;

#[derive(Clone, Copy)]
pub struct Dress {
    pub ground: Color,
    pub tile: Color,
    pub pressed: Color,
    pub field: Color,
    pub ink: Color,
    /// Words that are not the point, on a box and on the page; a hint.
    pub tile_ink: Color,
    pub soft: Color,
    pub faint: Color,
    pub key: Color,
    pub key_pressed: Color,
    pub on_key: Color,
    /// A line still to go, or that is only there.
    pub track: Color,
}

const LIGHT: Dress = Dress {
    ground: st::GROUND,
    tile: st::TILE,
    pressed: st::PRESSED,
    field: st::FIELD,
    ink: st::INK,
    tile_ink: st::TILE_INK,
    soft: st::SOFT,
    faint: st::FAINT,
    key: st::KEY,
    key_pressed: st::KEY_PRESSED,
    on_key: st::ON_KEY,
    track: 0xFFD6_D6D6,
};
const DARK: Dress = Dress {
    ground: dark::BLACK,
    tile: dark::BOX,
    pressed: dark::KEY,
    field: dark::BOX,
    ink: dark::WORDS,
    tile_ink: dark::SECOND,
    soft: dark::SECOND,
    faint: dark::HINT,
    key: dark::WHITE,
    key_pressed: dark::WHITE_DOWN,
    on_key: dark::BLACK,
    track: dark::DOWN,
};

pub fn t() -> Dress {
    // (worked out once for each look: a frame asks for them fifty times)
    thread_local!(static LAST: Cell<Option<(*const fp::look::Look, Dress)>> = const { Cell::new(None) });
    let look = fp::look();
    if look.settings.dark_appearance() {
        return DARK;
    }
    match LAST.get() {
        Some((of, dress)) if std::ptr::eq(of, look) => dress,
        _ => {
            let l = &LIGHT;
            let [ground, tile, pressed, field, tile_ink, track] = [l.ground, l.tile, l.pressed, l.field, l.tile_ink, l.track].map(of_day);
            // (words on a black key stay white)
            let dress = Dress { ground, tile, pressed, field, tile_ink, track, ..*l };
            LAST.set(Some((look, dress)));
            dress
        }
    }
}
