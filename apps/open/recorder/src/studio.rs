//! The Recorder's first page in Studio (os/studio.js `head`, os/apps/recorder.js; measured on
//! handoff/screens/owner-recorder): its name small and centred, the time recorded in the thin
//! figures and in how many recordings, the search field, the recordings as rows (the name and
//! the length, the day small at the right), and the black Record key at the foot with a white
//! dot. Everything else of the Recorder is the system's own, dressed by the look.
use violet::faceplate::{self as fp, studio as st, tokens::size, Style, Typography};
use violet::{Canvas, Color};

/// Studio is the design in use.
pub fn on() -> bool {
    st::on()
}

/// Where the parts of the first page stand (owner-recorder.json): the name's line from 60, the
/// figure's from 130, what it counts from 199.5, the field at 276 (52 high), the list from 344.
pub const NAME_TOP: f32 = 60.0;
pub const FIGURE_TOP: f32 = 130.0;
pub const COUNTS_TOP: f32 = 199.5;
pub const SEARCH_TOP: f32 = 276.0;
pub const LIST_TOP: f32 = SEARCH_TOP + st::FIELD_H + 16.0;
/// The Record key: 63 high, its foot 21 over the bottom edge (716 … 779).
pub const KEY_FOOT: f32 = 12.0; // (9 Dec, interactions.foot: 12 under the key, as at its sides)
/// A row's words stand 24 in from its sides (`--fp-pad-lg` in Studio).
pub const ROW_IN: f32 = 24.0;

/// The time recorded, minutes and seconds of two figures each (os/pane.js `mmss`).
pub fn mmss(seconds: f32) -> String {
    let s = seconds.max(0.0).round() as u32;
    format!("{:02}:{:02}", s / 60, s % 60)
}

/// What the figure counts.
pub fn counts(n: usize) -> String {
    format!("recorded in {n} {}", if n == 1 { "recording" } else { "recordings" })
}

/// The head of the page: name, figure, what it counts.
pub fn head(cv: &mut Canvas, f: &Typography, figure: &str, counted: &str) {
    st::name(cv, f, "Recorder", NAME_TOP);
    f.label_mid(cv, fp::t().readout_xl, figure, 0.0, 360.0, FIGURE_TOP, fp::g().ink_1);
    f.label_mid(cv, st::text_style(), counted, 0.0, 360.0, COUNTS_TOP, fp::g().ink_2);
}

/// The magnifier's ink: a grey between the two inks (the reference's darkest is #3a3a3a).
const LENS: Color = 0xFF3A3A3A;
/// The grey disc that clears the field.
const CLEAR: Color = 0xFFD4D4D4;

/// The search field (studio's, with the print as the reference's picture has it: the words that
/// say what is searched in the second ink, what is typed in the first, a grey disc that clears).
#[allow(clippy::too_many_arguments)]
pub fn search(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, placeholder: &str, text: &str, caret: bool) {
    let s = fp::SCALE;
    cv.round_rect(st::rect(x, y, w, st::FIELD_H), st::KEY_RADIUS * s, st::FIELD);
    // the magnifier: the system's search icon, 16, in the middle of the field's height, 18 in
    fp::icon(cv, "search", x + 18.0, y + (st::FIELD_H - 16.0) / 2.0, 16.0, LENS);
    let (left, top) = (x + 46.0, y + 17.0);
    let room = w - 46.0 - if text.is_empty() { 16.0 } else { 52.0 };
    if text.is_empty() {
        st::words(cv, f, placeholder, left, top, room, fp::g().ink_2);
    } else {
        st::words(cv, f, text, left, top, room, fp::g().ink_1);
        let (kx, ky) = (x + w - 12.0 - 14.0, y + st::FIELD_H / 2.0);
        cv.circle(kx * s, ky * s, 14.0 * s, CLEAR);
        fp::icon(cv, "close", kx - size::ICON_XS / 2.0, ky - size::ICON_XS / 2.0, size::ICON_XS, fp::g().ink_1);
    }
    if caret {
        let at = left + if text.is_empty() { 0.0 } else { f.width(st::text_style(), text).min(room) };
        cv.fill(fp::bounds(at, top - 1.0, 1.5, 22.0), st::KEY);
    }
}

/// A recording's row: a tile 68 high with the key's corner, its name at 24 in and 12 down,
/// the day (fine print) at the right on the name's baseline, the length under the name.
#[allow(clippy::too_many_arguments)]
pub fn row(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, h: f32, title: &str, date: &str, length: &str, date_top: f32, pressed: bool) {
    cv.round_rect(st::rect(x, y, w, h), st::KEY_RADIUS * fp::SCALE, if pressed { st::PRESSED } else { st::TILE });
    let (left, right, top) = (x + ROW_IN, x + w - ROW_IN, y + 12.0);
    let fine = fp::t().fine;
    f.label(cv, st::text_style(), title, left, top, fp::g().ink_1);
    f.label_end(cv, fine, date, right, date_top, fp::g().ink_2);
    f.label(cv, st::text_style(), length, left, top + 24.0, fp::g().ink_2);
}

/// The black key across the foot: the white dot of the record icon (a box of 32 drawn at 0.8,
/// `--fp-keys-icon-scale`), 8, and the word in 15/20, the two centred together.
#[allow(clippy::too_many_arguments)]
pub fn record_key(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, h: f32, word: &str, travel: f32, pressed: impl Into<f32>) {
    let t = travel;
    // (9 Dec, item 38) its pressed black at once, fading back once let go (`Presses::tone`)
    cv.round_rect(st::rect(x + t, y + t, w - 2.0 * t, h - 2.0 * t), st::KEY_RADIUS * fp::SCALE, st::pressed_fill(st::KEY, st::KEY_PRESSED, pressed));
    let style = Style { size: 15.0, line: 20.0, ..st::text_style() };
    let (side, gap) = (32.0, 8.0);
    let tw = if word.is_empty() { 0.0 } else { gap + f.width(style, word) };
    let left = x + (w - side - tw) / 2.0;
    // (the record icon is a disc of 6 on its 24: 6.4 drawn at 0.8 in 32)
    let s = fp::SCALE;
    cv.circle((left + side / 2.0) * s, (y + h / 2.0) * s, 6.4 * s, st::ON_KEY);
    if !word.is_empty() {
        f.label(cv, style, word, left + side + gap, y + ((h - style.line) / 2.0).round(), st::ON_KEY);
    }
}

/// A recording's page (round 42): its name centred in 17/22 over its day and length in the
/// third ink (`[data-form="studio"] .app-pane fp-heading[data-title]`). The two lines' height.
pub const HEADING_LINE: f32 = 22.0;

pub fn heading(cv: &mut Canvas, f: &Typography, primary: &str, secondary: &str, top: f32) {
    let style = Style { size: 17.0, line: HEADING_LINE, ..fp::t().title };
    let width = 360.0 - 2.0 * 24.0;
    f.label_mid(cv, style, &f.fit(style, primary, width), 0.0, 360.0, top, fp::g().ink_1);
    f.label_mid(cv, style, &f.fit(style, secondary, width), 0.0, 360.0, top + HEADING_LINE, fp::g().ink_3);
}

/// The back key of a page in Studio: 44 (`--fp-size-control-sm` in Studio, round 39) with the
/// key's corner, 12 in and 38 down, the chevron (16) in its middle.
pub const BACK: (f32, f32, f32) = (12.0, 38.0, 44.0);

pub fn back(cv: &mut Canvas, pressed: bool, travel: f32) {
    let (x, y, side) = BACK;
    let t = travel;
    cv.round_rect(st::rect(x + t, y + t, side - 2.0 * t, side - 2.0 * t), st::KEY_RADIUS * fp::SCALE, if pressed { st::PRESSED } else { st::TILE });
    let icon = 16.0 * (side - 2.0 * t) / side;
    fp::icon(cv, "chevron-left", x + (side - icon) / 2.0, y + (side - icon) / 2.0, icon, fp::g().ink_1);
}

/// The two keys of a recording's page: Play is the black one, the key that holds the rest grey
/// (`[data-form="studio"] .rc-deck [data-act="play"|"more"]`): fill and ink, pressed or not.
pub fn play_tones(pressed: bool) -> (Color, Color) {
    (if pressed { st::KEY_PRESSED } else { st::KEY }, st::ON_KEY)
}

pub fn more_tones(pressed: bool) -> (Color, Color) {
    (if pressed { st::PRESSED } else { st::TILE }, st::INK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_head_says_the_time_recorded_and_in_how_many() {
        assert_eq!((mmss(46.0), mmss(0.0), mmss(754.4)), ("00:46".to_string(), "00:00".to_string(), "12:34".to_string()));
        assert_eq!((counts(1), counts(2)), ("recorded in 1 recording".to_string(), "recorded in 2 recordings".to_string()));
        assert_eq!(LIST_TOP, 344.0);
    }
}
