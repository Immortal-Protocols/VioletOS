//! What the screens of this application need and the system's shared parts do not give:
//! a key in the reference's four sizes, a bar one control high, a tone laid over a ground,
//! the baseline of a line, a pane that arrives. Every measure is a token or follows from the
//! look. (The Recorder carries the same few helpers: the shared parts are not this
//! application's to change.)
use violet::{
    faceplate::{
        self as fp,
        parts::{self, Tone},
        tokens::{layout, press, size, space},
        Style, Typography,
    },
    Canvas, Color, Fonts, Rect,
};

pub const W: f32 = parts::W;
pub const H: f32 = parts::H;

pub struct Kit {
    pub f: Typography,
    /// The same faces again, for what `Typography` keeps to itself: ascent and descent.
    metrics: Fonts,
}

impl Kit {
    pub fn load() -> Self {
        Self { f: Typography::load(), metrics: Fonts::faceplate() }
    }

    /// The faces themselves, for the shared keyboard.
    pub fn fonts(&self) -> &Fonts {
        &self.metrics
    }

    /// How far under the top of its line a style's baseline stands, as `Typography::label` sets it.
    pub fn baseline(&self, style: Style) -> f32 {
        let (ascent, descent) = self.metrics.regular(style.size * fp::SCALE).line_metrics();
        let (ascent, descent) = ((ascent / fp::SCALE).round(), (descent / fp::SCALE).round());
        ((style.line - (ascent + descent)) / 2.0).floor() + ascent
    }

    /// A line set so that its baseline is the one of another line (`align-items: baseline`).
    pub fn top_beside(&self, style: Style, other: Style, other_top: f32) -> f32 {
        other_top + self.baseline(other) - self.baseline(style)
    }
}

/// A tone that carries its own opacity, laid over a ground, as a canvas lays it: both
/// premultiplied and rounded to eight bits (so `line` on the chassis is the reference's grey).
pub fn over(ground: Color, tone: Color) -> Color {
    let a = tone >> 24;
    if a == 255 {
        return tone;
    }
    let channel = |shift: u32| {
        let (c, g) = ((tone >> shift) & 255, (ground >> shift) & 255);
        (((c * a + 127) / 255 + (g * (255 - a) + 127) / 255).min(255)) << shift
    };
    0xff00_0000 | channel(16) | channel(8) | channel(0)
}

/// The module: one of the four columns of the screen.
pub fn module() -> f32 {
    fp::tokens::module(W, layout::COLS_COMPACT)
}

/// The left edge and the width of a part that spans `span` columns from column `col`.
pub fn columns(col: usize, span: usize) -> (f32, f32) {
    let u = module();
    (layout::MARGIN + col as f32 * (u + layout::SEAM), span as f32 * u + (span as f32 - 1.0) * layout::SEAM)
}

/// Where the screen's own parts end: over the bottom safe area.
pub fn foot() -> f32 {
    H - fp::tokens::device::HANDSET.safe_bottom
}

/// The four sizes of a key (src/components/button.js).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Size {
    Sm,
    Md,
    Lg,
    Key,
}

impl Size {
    pub fn height(self) -> f32 {
        match self {
            Size::Sm => size::CONTROL_SM,
            Size::Md => size::CONTROL_MD,
            Size::Lg => fp::look().control_lg,
            Size::Key => fp::look().key,
        }
    }
    fn icon(self) -> f32 {
        match self {
            Size::Sm => size::ICON_XS,
            Size::Md => size::ICON_SM,
            Size::Lg => size::ICON_MD,
            Size::Key => size::ICON_LG,
        }
    }
    fn style(self) -> Style {
        match self {
            Size::Sm => fp::t().caption,
            Size::Key => fp::look().key_text(),
            _ => fp::t().label,
        }
    }
    fn pad(self) -> f32 {
        match self {
            Size::Sm => space::S12,
            Size::Md => space::S20,
            _ => space::S24,
        }
    }
    fn gap(self) -> f32 {
        if self == Size::Sm { space::S4 } else { space::S8 }
    }
}

/// A key: a word, an icon, or both in the middle; with `keys: split` the word at the left and
/// the icon, a little smaller, at the right. Pressed, it takes the pressed tone and travels.
#[allow(dead_code, clippy::too_many_arguments)]
pub fn key(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, size: Size, word: &str, glyph: Option<&str>, tone: Tone, pressed: bool) {
    key_toned(cv, f, x, y, w, size.height(), size, word, glyph, tone, pressed)
}

/// A key in a tone, `h` high: its plate is the system's own (`parts::key_plate`), so the
/// accent key is lit from its corner and grained as the look has it (round 25, `accentKey`).
#[allow(dead_code, clippy::too_many_arguments)]
pub fn key_toned(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, h: f32, size: Size, word: &str, glyph: Option<&str>, tone: Tone, pressed: bool) {
    key_toned_moving(cv, f, x, y, w, h, size, word, glyph, tone, pressed, if pressed { press::TRAVEL } else { 0.0 })
}

/// The same key gone down `travel` (fp::parts::Presses: on the spring `press`).
#[allow(clippy::too_many_arguments)]
pub fn key_toned_moving(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, h: f32, size: Size, word: &str, glyph: Option<&str>, tone: Tone, pressed: bool, travel: f32) {
    parts::key_plate(cv, fp::bounds(x + travel, y + travel, w - 2.0 * travel, h - 2.0 * travel), tone, pressed);
    key_in_moving(cv, f, x, y, w, h, size, word, glyph, None, parts::key_tones(tone, pressed).1, travel)
}

/// The same key in tones of the caller's choosing (a key set into a box, a key that cannot be
/// pressed), gone down `travel` (fp::parts::Presses: on the spring `press`).
#[allow(clippy::too_many_arguments)]
pub fn key_in_moving(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, h: f32, size: Size, word: &str, glyph: Option<&str>, fill: Option<Color>, ink: Color, travel: f32) {
    if let Some(fill) = fill {
        fp::plate(cv, fp::bounds(x + travel, y + travel, w - 2.0 * travel, h - 2.0 * travel), fill);
    }
    let side = size.icon();
    if word.is_empty() {
        if let Some(name) = glyph {
            fp::icon(cv, name, x + (w - side) / 2.0, y + (h - side) / 2.0, side, ink);
        }
        return;
    }
    let style = size.style();
    let text_w = f.width(style, word);
    let top = y + (h - style.line) / 2.0;
    match glyph {
        None => f.label(cv, style, word, x + (w - text_w) / 2.0, top, ink),
        Some(name) if fp::look().is("keys", "split") => {
            let small = side * fp::look().key_icon_scale;
            f.label(cv, style, word, x + size.pad(), top, ink);
            let right = x + w - size.pad() - side;
            fp::icon(cv, name, right + (side - small) / 2.0, y + (h - small) / 2.0, small, ink);
        }
        Some(name) => {
            let left = x + (w - side - size.gap() - text_w) / 2.0;
            fp::icon(cv, name, left, y + (h - side) / 2.0, side, ink);
            f.label(cv, style, word, left + side + size.gap(), top, ink);
        }
    }
}

/// A bar that fills from the left, one control high (`fp-slider size="md"`): the value in
/// `title` with its unit at the left, the icon (which may follow the value) at the right.
#[allow(clippy::too_many_arguments)]
pub fn bar(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, share: f32, value: &str, unit: &str, glyph: &'static str, k: &Kit) {
    let bx = fp::b();
    let h = size::CONTROL_MD;
    let frame = fp::bounds(x, y, w, h);
    fp::tile(cv, frame, bx.key);
    let clip = cv.clip();
    cv.set_clip(clip.intersect(Rect::new(frame.x0, frame.y0, fp::px(x + w * share.clamp(0.0, 1.0)), frame.y1)));
    fp::tile(cv, frame, bx.level);
    cv.set_clip(clip);
    let (figure, small) = (fp::t().title, fp::t().micro);
    let top = y + (h - figure.line) / 2.0;
    f.label(cv, figure, value, x + layout::PAD, top, bx.ink_1);
    f.label(cv, small, unit, x + layout::PAD + f.width(figure, value) + space::S2, k.top_beside(small, figure, top), bx.ink_1);
    fp::icon(cv, parts::following(glyph, share), x + w - layout::PAD_LG - size::ICON_MD, y + (h - size::ICON_MD) / 2.0, size::ICON_MD, bx.ink_1);
}

/// A pane that arrives over a screen (os/pane.js): from the right when it goes deeper, from
/// the bottom when it is a task. `shown` is the screen as it stood, `pane` the one arriving
/// or leaving, `offset` how far the pane still is from its place, in device pixels. What lies
/// under a page from the right gives way by 0.3 of the page's travel, one movement with it
/// (HANDOFF Round 21, `interactions.push`). A negative `offset` is a pane drawn the wrong way
/// by a finger (it resists, os/pane.js's rubber band): it is drawn that far past its place,
/// and the edge it uncovers shows what lies under it there.
pub fn slide(cv: &mut Canvas, under: &[Color], pane: &[Color], offset: i32, from_right: bool) {
    let (w, h) = (cv.w, cv.h);
    if offset < 0 {
        if from_right {
            let o = (offset.unsigned_abs() as usize).min(w);
            for y in 0..h {
                let row = y * w;
                cv.px[row..row + w - o].copy_from_slice(&pane[row + o..row + w]);
                cv.px[row + w - o..row + w].copy_from_slice(&under[row + w - o..row + w]);
            }
        } else {
            let o = (offset.unsigned_abs() as usize).min(h);
            cv.px[..(h - o) * w].copy_from_slice(&pane[o * w..]);
            cv.px[(h - o) * w..].copy_from_slice(&under[(h - o) * w..]);
        }
        return;
    }
    if from_right {
        let off = offset.clamp(0, w as i32) as usize;
        let give = ((w - off) as f32 * 0.3).round() as usize;
        // (9 Dec) the page under it dimmed, with the page's shadow, as iOS (fp::back::Shade)
        let shade = violet::faceplate::back::Shade::new(off, w);
        for y in 0..h {
            let row = y * w;
            shade.copy(&mut cv.px[row..row + off], &under[row + give..row + give + off]);
            cv.px[row + off..row + w].copy_from_slice(&pane[row..row + w - off]);
        }
    } else {
        let off = offset.clamp(0, h as i32) as usize;
        cv.px[..off * w].copy_from_slice(&under[..off * w]);
        cv.px[off * w..].copy_from_slice(&pane[..(h - off) * w]);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use violet::faceplate::look::{settings_from, wear};

    /// The look a test wears is the process's own: tests that wear one take turns.
    pub fn wearing() -> std::sync::MutexGuard<'static, ()> {
        static LOOK: std::sync::Mutex<()> = std::sync::Mutex::new(());
        LOOK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Pulled the wrong way (up, or to the left) a pane is drawn that far past its place, as
    /// the finger's rubber band has it, with what lies under it in the edge it uncovers.
    #[test]
    fn a_pane_drawn_the_wrong_way_is_drawn_past_its_place() {
        let mut cv = Canvas::new(8, 6);
        let under: Vec<Color> = (0..48).map(|i| 1000 + i).collect();
        let pane: Vec<Color> = (0..48).map(|i| i).collect();
        // up by 2 rows: the pane's third row is at the top, the under's last two at the foot
        slide(&mut cv, &under, &pane, -2, false);
        assert_eq!(cv.px[0], pane[16]);
        assert_eq!(cv.px[3 * 8 + 5], pane[5 * 8 + 5]);
        assert_eq!(cv.px[4 * 8], under[4 * 8]);
        assert_eq!(cv.px[47], under[47]);
        // left by 3 columns: each row starts with the pane's fourth pixel, ends with the under's
        slide(&mut cv, &under, &pane, -3, true);
        assert_eq!(cv.px[8], pane[8 + 3]);
        assert_eq!(cv.px[8 + 4], pane[8 + 7]);
        assert_eq!(cv.px[8 + 5], under[8 + 5]);
        // and at or past its place as it was
        slide(&mut cv, &under, &pane, 0, false);
        assert!(cv.px[..] == pane[..]);
    }

    #[test]
    fn a_tone_with_its_own_opacity_lies_on_a_box_as_the_reference_shows_it() {
        // handoff/screens/music-player.png: a second to come on the tape scale is 184 183 179
        assert_eq!(over(0xfff3f2ed, 0x471f1d1c), 0xffb8b7b3);
        assert_eq!(over(0xfff3f2ed, 0xff123456), 0xff123456);
    }

    #[test]
    fn keys_measure_as_the_reference_s() {
        let _look = wearing();
        wear(settings_from(&[]));
        assert_eq!((module(), foot()), (81.0, 788.0));
        assert_eq!((columns(0, 1), columns(1, 2), columns(3, 1)), ((12.0, 81.0), (97.0, 166.0), (267.0, 81.0)));
        assert_eq!((Size::Key.icon(), Size::Lg.icon(), Size::Md.icon(), Size::Sm.icon()), (32.0, 24.0, 20.0, 16.0));
        wear(settings_from(&[("density", "compact")]));
        assert_eq!((Size::Key.height(), Size::Lg.height()), (56.0, 52.0));
        wear(settings_from(&[]));
    }
}
