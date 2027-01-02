//! Text in the Go fonts (BSD licence, fonts/LICENSE), rasterized by fontdue.
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::canvas::{Canvas, Color};
use crate::emoji::{self, Unit};

struct Glyph {
    metrics: fontdue::Metrics,
    coverage: Vec<u8>,
}

const MAX_GLYPH_CACHE: usize = 4096;
const MAX_ADVANCE_CACHE: usize = 4096;

/// Byte ends of text characters and complete supported emoji, for fields that wrap inside words.
/// A wrapping unit, not the logical character boundary (see `crate::boundary`):
/// consolidating the two is the next step, with the wrapping rules.
pub fn cluster_ends(text: &str) -> impl Iterator<Item = usize> + '_ {
    let mut at = 0;
    std::iter::from_fn(move || {
        let rest = &text[at..];
        let first = rest.chars().next()?;
        let size = emoji::prefix(rest).map_or(first.len_utf8(), |(size, _)| size);
        at += size;
        while let Some(next) = text[at..].chars().next().filter(|&c| {
            matches!(c, '\u{0300}'..='\u{036f}' | '\u{3099}'..='\u{309a}'
                | '\u{fe00}'..='\u{fe0f}' | '\u{ff9e}'..='\u{ff9f}'
                | '\u{e0100}'..='\u{e01ef}')
        }) {
            at += next.len_utf8();
        }
        Some(at)
    })
}

/// One font file, parsed when text in it is first drawn (parsing every outline took most of
/// an application's start: `start:` in the log), and its rasterized glyphs.
pub(crate) struct Family {
    name: &'static str,
    load: Box<dyn Fn() -> Option<std::borrow::Cow<'static, [u8]>>>,
    /// A fallback family may be absent or unreadable (a Japanese-enabled build on an image
    /// without the Japanese font): it then simply has no glyphs, and text
    /// falls back to the primary face, as with the emoji atlas. A required
    /// family missing or unreadable is an image inconsistency and panics.
    optional: bool,
    parsed: std::cell::OnceCell<Option<fontdue::Font>>,
    cache: RefCell<HashMap<(char, u32), Rc<Glyph>>>,
    advances: RefCell<HashMap<(char, u32), f32>>,
}

impl Family {
    fn has_glyph(&self, ch: char) -> bool {
        self.try_font().map_or(false, |font| font.has_glyph(ch))
    }

    /// The parsed font, or None for an absent optional family. Loading is
    /// attempted once; a font installed later is picked up on restart.
    fn try_font(&self) -> Option<&fontdue::Font> {
        self.parsed
            .get_or_init(|| {
                let parsed = (self.load)().and_then(|bytes| {
                    fontdue::Font::from_bytes(&*bytes, fontdue::FontSettings::default()).ok()
                });
                if parsed.is_none() && !self.optional {
                    panic!("missing or unreadable font {}", self.name);
                }
                parsed
            })
            .as_ref()
    }

    fn font(&self) -> &fontdue::Font {
        // Only reached for a required family, or one has_glyph vouched for.
        self.try_font()
            .unwrap_or_else(|| panic!("optional font {} accessed without has_glyph", self.name))
    }
}

/// The three weights, loaded once.
#[derive(Clone)]
pub struct Fonts {
    regular: Rc<Family>,
    medium: Rc<Family>,
    bold: Rc<Family>,
    fallback_regular: Rc<[Rc<Family>]>,
    fallback_bold: Rc<[Rc<Family>]>,
}

thread_local! {
    static FAMILIES: RefCell<HashMap<&'static str, Rc<Family>>> = RefCell::new(HashMap::new());
}

/// Discard the old scale's bitmaps and widths, retaining parsed outlines and live faces.
pub(crate) fn clear_sizes() {
    FAMILIES.with(|all| {
        for family in all.borrow().values() {
            family.cache.borrow_mut().clear();
            family.advances.borrow_mut().clear();
        }
    });
}

/// The family of a named font file, one for the whole application (the Faceplate faces and the
/// keyboard's fonts are the same files: they were parsed twice), parsed on first use.
pub(crate) fn family_named(key: &'static str, load: impl Fn() -> std::borrow::Cow<'static, [u8]> + 'static) -> Rc<Family> {
    family_named_with(key, false, move || Some(load()))
}

/// A family that may be absent or unreadable; see `Family::optional`.
fn family_named_optional(key: &'static str, load: impl Fn() -> Option<std::borrow::Cow<'static, [u8]>> + 'static) -> Rc<Family> {
    family_named_with(key, true, load)
}

fn family_named_with(key: &'static str, optional: bool, load: impl Fn() -> Option<std::borrow::Cow<'static, [u8]>> + 'static) -> Rc<Family> {
    FAMILIES.with(|all| {
        let mut all = all.borrow_mut();
        if let Some(family) = all.get(key) {
            debug_assert_eq!(family.optional, optional, "font {key} registered as both required and optional");
            return family.clone();
        }
        let family = Rc::new(Family {
            name: key,
            load: Box::new(load),
            optional,
            parsed: Default::default(),
            cache: RefCell::new(HashMap::new()),
            advances: RefCell::new(HashMap::new()),
        });
        all.insert(key, family.clone());
        family
    })
}

// Image builds ship one copy of each font in /etc. Standalone SDK clients still embed theirs.
macro_rules! family_file {
    ($name:literal) => {{
        #[cfg(feature = "image-fonts")]
        let loaded = family_named(concat!("/etc/fonts/", $name), || {
            std::borrow::Cow::Owned(std::fs::read(concat!("/etc/fonts/", $name)).expect(concat!("missing ", $name)))
        });
        #[cfg(not(feature = "image-fonts"))]
        let loaded = family_named(concat!("/etc/fonts/", $name), || std::borrow::Cow::Borrowed(&include_bytes!(concat!("../fonts/", $name))[..]));
        loaded
    }};
}

/// Like `family_file!`, for a fallback font an image may not ship.
macro_rules! family_file_optional {
    ($name:literal) => {{
        #[cfg(feature = "image-fonts")]
        let loaded = family_named_optional(concat!("/etc/fonts/", $name), || {
            std::fs::read(concat!("/etc/fonts/", $name)).ok().map(std::borrow::Cow::Owned)
        });
        #[cfg(not(feature = "image-fonts"))]
        let loaded = family_named_optional(concat!("/etc/fonts/", $name), || {
            Some(std::borrow::Cow::Borrowed(&include_bytes!(concat!("../fonts/", $name))[..]))
        });
        loaded
    }};
}

/// The fallback families for characters the primary faces lack: with the ja-font
/// feature, M PLUS 1p (OFL 1.1, fonts/MPLUS1p-OFL.txt); otherwise none, and text
/// rendering never looks beyond the primary face.
fn default_fallbacks() -> (Rc<[Rc<Family>]>, Rc<[Rc<Family>]>) {
    #[cfg(feature = "ja-font")]
    {
        let regular = family_file_optional!("MPLUS1p-Regular.ttf");
        let bold = family_file_optional!("MPLUS1p-Bold.ttf");
        (Rc::from([regular]), Rc::from([bold]))
    }
    #[cfg(not(feature = "ja-font"))]
    {
        (Rc::from([]), Rc::from([]))
    }
}

impl Fonts {
    pub fn load() -> Fonts {
        crate::frame::start_mark("old fonts begin");
        let (fallback_regular, fallback_bold) = default_fallbacks();
        let me = Fonts {
            regular: family_file!("Go-Regular.ttf"),
            medium: family_file!("Go-Medium.ttf"),
            bold: family_file!("Go-Bold.ttf"),
            fallback_regular,
            fallback_bold,
        };
        crate::frame::start_mark("old fonts");
        me
    }
    pub fn faceplate() -> Fonts {
        let medium=family_file!("faceplate/Inter-Medium.ttf");
        let (fallback_regular, fallback_bold) = default_fallbacks();
        Fonts{regular:family_file!("faceplate/Inter-Regular.ttf"),medium:medium.clone(),bold:medium,fallback_regular,fallback_bold}
    }
    /// The browser uses regular for its toolbar and bold for emphasis.
    /// Share the regular family wherever UI helpers ask for medium.
    pub fn regular_and_bold() -> Fonts {
        let regular = family_file!("Go-Regular.ttf");
        let (fallback_regular, fallback_bold) = default_fallbacks();
        Fonts {
            medium: regular.clone(),
            regular,
            bold: family_file!("Go-Bold.ttf"),
            fallback_regular,
            fallback_bold,
        }
    }

    pub fn regular(&self, size: f32) -> Face {
        Face { family: self.regular.clone(), fallbacks: self.fallback_regular.clone(), size }
    }
    pub fn medium(&self, size: f32) -> Face {
        Face { family: self.medium.clone(), fallbacks: self.fallback_regular.clone(), size }
    }
    pub fn bold(&self, size: f32) -> Face {
        Face { family: self.bold.clone(), fallbacks: self.fallback_bold.clone(), size }
    }
}

/// A font at a pixel size.
#[derive(Clone)]
pub struct Face {
    family: Rc<Family>,
    fallbacks: Rc<[Rc<Family>]>,
    size: f32,
}

impl Face {
    /// A named font file's face, shared and parsed on first use (`family_named`).
    pub(crate) fn named(key: &'static str, load: impl Fn() -> std::borrow::Cow<'static, [u8]> + 'static) -> Face {
        Face { family: family_named(key, load), fallbacks: default_fallbacks().0, size: 1.0 }
    }

    pub(crate) fn resized(&self, size: f32) -> Face {
        Face { family: self.family.clone(), fallbacks: self.fallbacks.clone(), size }
    }

    /// The family that draws ch, and the character it draws: the primary face when it
    /// has the glyph, else the first fallback that does, else U+FFFD in the primary
    /// face (or a fallback), else the primary face's .notdef.
    fn resolve(&self, ch: char) -> (&Rc<Family>, char) {
        if self.fallbacks.is_empty() || self.family.has_glyph(ch) {
            return (&self.family, ch);
        }
        for fallback in self.fallbacks.iter() {
            if fallback.has_glyph(ch) {
                return (fallback, ch);
            }
        }
        if self.family.has_glyph('\u{fffd}') {
            (&self.family, '\u{fffd}')
        } else if let Some(fallback) = self.fallbacks.iter().find(|f| f.has_glyph('\u{fffd}')) {
            (fallback, '\u{fffd}')
        } else {
            (&self.family, ch)
        }
    }

    fn advance_in(&self, family: &Rc<Family>, ch: char) -> f32 {
        let key = (ch, (self.size * 4.0) as u32);
        if let Some(&adv) = family.advances.borrow().get(&key) {
            return adv;
        }
        let adv = family.font().metrics(ch, self.size).advance_width;
        let mut map = family.advances.borrow_mut();
        if map.len() >= MAX_ADVANCE_CACHE {
            map.clear();
        }
        map.insert(key, adv);
        adv
    }

    fn glyph(&self, ch: char) -> Rc<Glyph> {
        let (family, draw_ch) = self.resolve(ch);
        self.glyph_in(family, draw_ch)
    }

    fn glyph_in(&self, family: &Rc<Family>, ch: char) -> Rc<Glyph> {
        let key = (ch, (self.size * 4.0) as u32);
        if let Some(g) = family.cache.borrow().get(&key) {
            return g.clone();
        }
        let (metrics, coverage) = family.font().rasterize(ch, self.size);
        let adv = metrics.advance_width;
        let g = Rc::new(Glyph { metrics, coverage });
        let mut cache = family.cache.borrow_mut();
        if cache.len() >= MAX_GLYPH_CACHE {
            cache.clear();
        }
        cache.insert(key, g.clone());
        drop(cache);
        let mut advs = family.advances.borrow_mut();
        if advs.len() >= MAX_ADVANCE_CACHE {
            advs.clear();
        }
        advs.insert(key, adv);
        g
    }

    pub fn size(&self) -> f32 {
        self.size
    }

    pub fn ascent(&self) -> i32 {
        self.family.font().horizontal_line_metrics(self.size).map_or(self.size * 0.8, |m| m.ascent).round() as i32
    }
    pub fn descent(&self) -> i32 {
        self.family.font().horizontal_line_metrics(self.size).map_or(-self.size * 0.2, |m| m.descent).round() as i32
    }

    /// Ascent and descent (both positive) at this size, not rounded.
    pub fn line_metrics(&self) -> (f32, f32) {
        self.family.font().horizontal_line_metrics(self.size).map_or((self.size * 0.8, self.size * 0.2), |m| (m.ascent, -m.descent))
    }

    /// How high a capital is, not rounded.
    pub fn capital(&self) -> f32 {
        self.family.font().metrics('H', self.size).bounds.height
    }

    /// Draw s with its baseline at y; returns the x where it ended.
    pub fn draw(&self, c: &mut Canvas, s: &str, x: i32, y: i32, color: Color) -> i32 {
        self.draw_run(c, s, x, y, color, 0.0, false)
    }

    pub(crate) fn draw_run(&self, c: &mut Canvas, s: &str, x: i32, y: i32, color: Color, tracking: f32, kern: bool) -> i32 {
        self.lay_run(c, s, x, y, color, tracking, kern, |c, x, y, row| c.blend_row(x, y, row, color))
    }

    /// The same line, each row of each of its letters laid down by `lay`: where it begins, and how much of each pixel is letter.
    /// (`color` is for what comes as a picture, an emoji.)
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn lay_run(&self, c: &mut Canvas, s: &str, x: i32, y: i32, color: Color, tracking: f32, kern: bool, mut lay: impl FnMut(&mut Canvas, i32, i32, &[u8])) -> i32 {
        let mut previous: Option<(&Rc<Family>, char)> = None;
        let mut pen = x as f32;
        let clip = c.clip();
        // A line wholly above or below the clip only needs its advance.
        let (top, bottom) = (y - (self.size * 1.5) as i32, y + (self.size * 0.6) as i32 + 1);
        let visible = bottom > clip.y0 && top < clip.y1;
        for unit in emoji::units(s) {
            let ch = match unit {
                Unit::Emoji(glyph) => {
                    if visible {
                        let size = self.size.round() as i32;
                        emoji::draw(c, glyph, pen.round() as i32, y - (size * 11 / 12), size, color);
                    }
                    pen += self.size + tracking;
                    previous = None;
                    continue;
                }
                Unit::Text(ch) => ch,
            };
            let (target, draw_ch) = self.resolve(ch);
            if kern {
                if let Some((prev_family, last)) = previous {
                    if Rc::ptr_eq(prev_family, target) {
                        pen += target.font().horizontal_kern(last, draw_ch, self.size).unwrap_or(0.0);
                    }
                }
            }
            previous = Some((target, draw_ch));
            if !visible {
                pen += self.advance_in(target, draw_ch) + tracking;
                continue;
            }
            let g = self.glyph_in(target, draw_ch);
            let m = &g.metrics;
            let gx = (pen + m.xmin as f32).round() as i32;
            let gy = y - m.ymin - m.height as i32;
            let r = crate::canvas::Rect::new(gx, gy, gx + m.width as i32, gy + m.height as i32);
            if r.touches(clip) {
                for row in 0..m.height {
                    lay(c, gx, gy + row as i32, &g.coverage[row * m.width..(row + 1) * m.width]);
                }
            }
            pen += m.advance_width + tracking;
        }
        pen.round() as i32
    }

    /// Only the units `part` of the line `s` (a unit is a letter or an emoji), each exactly where the whole line has it.
    pub(crate) fn draw_part(&self, c: &mut Canvas, s: &str, x: i32, y: i32, color: Color, tracking: f32, part: std::ops::Range<usize>) {
        let (mut previous, mut pen): (Option<(&Rc<Family>, char)>, f32) = (None, x as f32);
        for (i, unit) in emoji::units(s).enumerate() {
            if i >= part.end {
                break;
            }
            let ch = match unit {
                Unit::Emoji(glyph) => {
                    if part.contains(&i) {
                        let size = self.size.round() as i32;
                        emoji::draw(c, glyph, pen.round() as i32, y - (size * 11 / 12), size, color);
                    }
                    pen += self.size + tracking;
                    previous = None;
                    continue;
                }
                Unit::Text(ch) => ch,
            };
            let (target, draw_ch) = self.resolve(ch);
            if let Some((prev_family, last)) = previous {
                if Rc::ptr_eq(prev_family, target) {
                    pen += target.font().horizontal_kern(last, draw_ch, self.size).unwrap_or(0.0);
                }
            }
            previous = Some((target, draw_ch));
            if !part.contains(&i) {
                pen += self.advance_in(target, draw_ch) + tracking;
                continue;
            }
            let g = self.glyph_in(target, draw_ch);
            let m = &g.metrics;
            let (gx, gy) = ((pen + m.xmin as f32).round() as i32, y - m.ymin - m.height as i32);
            for row in 0..m.height {
                c.blend_row(gx, gy + row as i32, &g.coverage[row * m.width..(row + 1) * m.width], color);
            }
            pen += m.advance_width + tracking;
        }
    }

    pub(crate) fn tracked_width(&self, s: &str, tracking: f32) -> f32 {
        let mut wide = 0.0;
        self.steps(s, tracking, |_, to| wide = to);
        wide
    }

    /// Where each letter of a line ends, one after the other: its place in the text, and how far along the line that is.
    pub(crate) fn steps(&self, s: &str, tracking: f32, mut each: impl FnMut(usize, f32)) {
        let (mut previous, mut wide): (Option<(&Rc<Family>, char)>, f32) = (None, 0.0);
        for (end, unit) in emoji::units_to(s) {
            wide += match unit {
                Unit::Emoji(_) => { previous = None; self.size + tracking }
                Unit::Text(ch) => {
                    let (target, draw_ch) = self.resolve(ch);
                    let kern = previous
                        .filter(|(prev_family, _)| Rc::ptr_eq(prev_family, target))
                        .and_then(|(_, last)| target.font().horizontal_kern(last, draw_ch, self.size))
                        .unwrap_or(0.0);
                    previous = Some((target, draw_ch));
                    self.advance_in(target, draw_ch) + tracking + kern
                }
            };
            each(end, wide);
        }
    }

    pub fn width(&self, s: &str) -> i32 {
        emoji::units(s).map(|unit| match unit {
            Unit::Emoji(_) => self.size,
            Unit::Text(ch) => {
                let (target, draw_ch) = self.resolve(ch);
                self.advance_in(target, draw_ch)
            }
        }).sum::<f32>().round() as i32
    }

    /// Draw s centred between x0 and x1.
    pub fn centered(&self, c: &mut Canvas, s: &str, x0: i32, x1: i32, y: i32, color: Color) {
        self.draw(c, s, x0 + (x1 - x0 - self.width(s)) / 2, y, color);
    }

    /// Shorten s with an ellipsis until it fits in width pixels.
    pub fn fit(&self, s: &str, width: i32) -> String {
        if self.width(s) <= width {
            return s.to_string();
        }
        let mut text = s.to_string();
        while crate::boundary::pop(&mut text) && !text.is_empty() {
            let t = text.trim_end().to_string() + "…";
            if self.width(&t) <= width {
                return t;
            }
        }
        "…".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rect;

    #[test]
    fn switching_text_size_drops_glyphs_and_widths_but_keeps_the_parsed_family() {
        use crate::faceplate::look::{hold_worn, settings_from, wear, Settings};
        let _held = hold_worn();
        wear(Settings::default());
        let face = Fonts::faceplate().regular(30.0);
        let glyph = Rc::downgrade(&face.glyph('A'));
        let parsed = face.family.font();
        wear(settings_from(&[("typeScale", "100%")]));
        assert!(glyph.upgrade().is_some(), "an equivalent size keeps cached text");
        assert!(!face.family.advances.borrow().is_empty());
        wear(settings_from(&[("typeScale", "125%")]));
        assert!(glyph.upgrade().is_none());
        assert!(face.family.advances.borrow().is_empty());
        assert!(std::ptr::eq(parsed, face.family.font()));
        wear(Settings::default());
    }

    #[test]
    fn color_sequences_have_one_advance_and_respect_the_clip() {
        let face = Fonts::load().regular(48.0);
        let value = "A👨‍👩‍👧‍👦❤️";
        let advance = face.width("A") + 96;
        assert_eq!(face.width(value), advance);
        let mut canvas = Canvas::new(240, 100);
        canvas.fill(canvas.bounds(), 0xfff0_f0f0);
        canvas.set_clip(Rect::new(20, 0, 220, 100));
        assert_eq!(face.draw(&mut canvas, value, 0, 60, 0xff00_0000), advance);
        let mut colors = std::collections::HashSet::new();
        for y in 0..100 {
            for x in 0..240 {
                if !(20..220).contains(&x) { assert_eq!(canvas.get(x, y), 0xfff0_f0f0); }
                else { colors.insert(canvas.get(x, y)); }
            }
        }
        assert!(colors.len() > 8);
        assert_eq!(face.fit("A👨‍👩‍👧‍👦❤️", face.width("A…")), "A…");
    }

    #[test]
    fn combining_marks_and_selectors_stay_with_their_base() {
        let text = "か\u{3099}葛\u{e0100}ｶ\u{ff9e}x";
        let ends: Vec<usize> = cluster_ends(text).collect();
        assert_eq!(ends, vec![6, 13, 19, 20]);
    }

    #[cfg(feature = "ja-font")]
    #[test]
    fn japanese_text_falls_back_and_measures_fullwidth() {
        let face = Fonts::load().regular(20.0);
        assert_eq!(face.width("あ"), 20);
        assert_eq!(face.width("漢字"), 40);
        assert!(face.width("Violet日本語") > face.width("Violet"));
        let bold = Fonts::load().bold(20.0);
        assert_eq!(bold.width("あ"), 20);
        // A character no face carries resolves to U+FFFD, not a blank.
        assert_eq!(face.width("\u{10fffd}"), face.width("\u{fffd}"));
    }

    fn test_family(optional: bool, load: impl Fn() -> Option<std::borrow::Cow<'static, [u8]>> + 'static) -> Rc<Family> {
        Rc::new(Family {
            name: "test",
            load: Box::new(load),
            optional,
            parsed: Default::default(),
            cache: RefCell::new(HashMap::new()),
            advances: RefCell::new(HashMap::new()),
        })
    }

    #[test]
    fn missing_or_unreadable_fallback_font_does_not_crash() {
        // A Japanese-enabled build on an image without the Japanese font:
        // measuring and drawing Japanese text uses the primary face
        // (U+FFFD, or its .notdef) instead of panicking, for both weights.
        for (bold, load) in [
            (false, None),
            (true, Some(std::borrow::Cow::Owned(b"not a font".to_vec()))),
        ] {
            let primary = if bold {
                test_family(false, || {
                    Some(std::borrow::Cow::Borrowed(&include_bytes!("../fonts/Go-Bold.ttf")[..]))
                })
            } else {
                test_family(false, || {
                    Some(std::borrow::Cow::Borrowed(&include_bytes!("../fonts/Go-Regular.ttf")[..]))
                })
            };
            let loads = Rc::new(std::cell::Cell::new(0));
            let counted = loads.clone();
            let fallback = test_family(true, move || {
                counted.set(counted.get() + 1);
                load.clone()
            });
            let face = Face { family: primary, fallbacks: Rc::from([fallback]), size: 20.0 };
            assert_eq!(face.width("あ"), face.width("\u{fffd}"));
            assert_eq!(face.width("aあb"), face.width("a") + face.width("あ") + face.width("b"));
            let mut canvas = Canvas::new(120, 40);
            assert_eq!(face.draw(&mut canvas, "aあb", 0, 30, 0xff00_0000), face.width("aあb"));
            assert_eq!(loads.get(), 1, "an absent fallback is not retried per character");
        }
    }

    #[test]
    #[should_panic(expected = "missing or unreadable font")]
    fn missing_required_font_still_panics() {
        let required = test_family(false, || None);
        let _ = required.has_glyph('a');
    }
}
