//! What the screens of this application need and the system's shared parts do not give:
//! a key in the reference's four sizes, a tone laid over what is there, the baseline of a
//! line, a sheet's stack, a menu, a notice. Every measure is a token or follows from the look.
use violet::{
    faceplate::{
        self as fp,
        parts::{self, Row, Tone},
        tokens::{layout, press, size, space},
        Roles, Style, Typography,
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

/// Several such tones drawn one over the other on a canvas that is then laid on a ground:
/// the canvas keeps them premultiplied, eight bits a channel, as the reference's does.
pub fn stack(ground: Color, tones: &[Color]) -> Color {
    let div = |v: u32| (v + 127) / 255;
    let mut held = [0u32; 4];
    for tone in tones {
        let a = tone >> 24;
        for (i, shift) in [16u32, 8, 0].into_iter().enumerate() {
            held[i] = div(((tone >> shift) & 255) * a) + div(held[i] * (255 - a));
        }
        held[3] = a + div(held[3] * (255 - a));
    }
    let channel = |i: usize, shift: u32| (held[i] + div(((ground >> shift) & 255) * (255 - held[3]))).min(255) << shift;
    0xff00_0000 | channel(0, 16) | channel(1, 8) | channel(2, 0)
}

/// The advance of the face's tabular figures, in em (Space Grotesk's `tnum`, 620 of 1000
/// units): the rasteriser here does not read the feature, so a running time sets each
/// figure in a cell of this width, as the reference's `tabular-nums` does.
const TABULAR_EM: f32 = 0.62;

/// The width a figure takes in a style when figures are of one width, tracking included.
pub fn tabular(style: Style) -> f32 {
    (TABULAR_EM + style.tracking_em) * style.size
}

/// Lay a tone over everything in a rectangle (device pixels).
pub fn tint(cv: &mut Canvas, r: Rect, tone: Color) {
    let r = r.intersect(cv.clip()).intersect(cv.bounds());
    for y in r.y0..r.y1 {
        let row = y as usize * cv.w;
        for px in &mut cv.px[row + r.x0 as usize..row + r.x1.max(r.x0) as usize] {
            *px = over(*px, tone);
        }
    }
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

/// Where the deck of large keys begins when it holds `rows` rows of them.
pub fn deck_top(rows: usize) -> f32 {
    H - fp::tokens::device::HANDSET.safe_bottom - rows as f32 * fp::look().key - (rows as f32 - 1.0) * layout::SEAM
}

/// The four sizes of a key (src/components/button.js).
#[allow(dead_code)]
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
    /// The width of a key that is as wide as its word.
    pub fn width(self, f: &Typography, word: &str) -> f32 {
        (f.width(self.style(), word) + 2.0 * self.pad()).max(self.height())
    }
}

/// A key: a word, an icon, or both in the middle; with `keys: split` the word at the left and
/// the icon, a little smaller, at the right. Pressed, it takes the pressed tone and travels.
#[allow(clippy::too_many_arguments)]
pub fn key(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, size: Size, word: &str, glyph: Option<&str>, tone: Tone, pressed: bool) {
    key_toned(cv, f, x, y, w, size.height(), size, word, glyph, tone, pressed)
}

/// The same key gone down `travel` (fp::parts::Presses: on the spring `press`).
#[allow(clippy::too_many_arguments)]
pub fn key_moving(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, size: Size, word: &str, glyph: Option<&str>, tone: Tone, pressed: bool, travel: f32) {
    let h = size.height();
    parts::key_plate(cv, fp::bounds(x + travel, y + travel, w - 2.0 * travel, h - 2.0 * travel), tone, pressed);
    key_in_moving(cv, f, x, y, w, h, size, word, glyph, None, parts::key_tones(tone, pressed).1, travel)
}

/// A key in a tone, `h` high: its plate is the system's own (`parts::key_plate`), so the
/// accent key is lit from its corner and grained as the look has it (round 25, `accentKey`).
#[allow(clippy::too_many_arguments)]
pub fn key_toned(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, h: f32, size: Size, word: &str, glyph: Option<&str>, tone: Tone, pressed: bool) {
    let travel = if pressed { press::TRAVEL } else { 0.0 };
    parts::key_plate(cv, fp::bounds(x + travel, y + travel, w - 2.0 * travel, h - 2.0 * travel), tone, pressed);
    key_in(cv, f, x, y, w, h, size, word, glyph, None, parts::key_tones(tone, pressed).1, pressed)
}

/// The same key in tones of the caller's choosing (a key set into a box, a key that cannot be pressed).
#[allow(clippy::too_many_arguments)]
pub fn key_in(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, h: f32, size: Size, word: &str, glyph: Option<&str>, fill: Option<Color>, ink: Color, pressed: bool) {
    key_in_moving(cv, f, x, y, w, h, size, word, glyph, fill, ink, if pressed { press::TRAVEL } else { 0.0 })
}

/// The same key gone down `travel` (fp::parts::Presses: on the spring `press`).
#[allow(clippy::too_many_arguments)]
pub fn key_in_moving(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, h: f32, size: Size, word: &str, glyph: Option<&str>, fill: Option<Color>, ink: Color, travel: f32) {
    if let Some(fill) = fill {
        fp::plate(cv, fp::bounds(x + travel, y + travel, w - 2.0 * travel, h - 2.0 * travel), fill);
    }
    // pressed, its word and icon are drawn `k` the size round the key's middle (parts::key;
    // the owner, 3 December)
    let k = (h - 2.0 * travel) / h;
    let (x, y, w, h) = (x + w * (1.0 - k) / 2.0, y + h * (1.0 - k) / 2.0, w * k, h * k);
    let (side, pad, gap) = (size.icon() * k, size.pad() * k, size.gap() * k);
    if word.is_empty() {
        if let Some(name) = glyph {
            fp::icon(cv, name, x + (w - side) / 2.0, y + (h - side) / 2.0, side, ink);
        }
        return;
    }
    let base = size.style();
    let style = fp::Style { size: base.size * k, line: base.line * k, ..base };
    let text_w = f.width(style, word);
    let top = y + (h - style.line) / 2.0;
    match glyph {
        None => f.label(cv, style, word, x + (w - text_w) / 2.0, top, ink),
        Some(name) if fp::look().is("keys", "split") => {
            let small = side * fp::look().key_icon_scale;
            f.label(cv, style, word, x + pad, top, ink);
            let right = x + w - pad - side;
            fp::icon(cv, name, right + (side - small) / 2.0, y + (h - small) / 2.0, small, ink);
        }
        Some(name) => {
            let left = x + (w - side - gap - text_w) / 2.0;
            fp::icon(cv, name, left, y + (h - side) / 2.0, side, ink);
            f.label(cv, style, word, left + side + gap, top, ink);
        }
    }
}

/// The two-tone heading: what this is in the first ink, what it means under it in the third,
/// at one size (`fp-heading`). Returns its foot.
pub fn heading(cv: &mut Canvas, f: &Typography, primary: &str, secondary: &str, top: f32) -> f32 {
    let style = fp::t().readout_sm;
    let width = W - 2.0 * layout::INSET;
    f.label(cv, style, &f.fit(style, primary, width), layout::INSET, top, fp::g().ink_1);
    f.label(cv, style, &f.fit(style, secondary, width), layout::INSET, top + style.line, fp::g().ink_3);
    top + 2.0 * style.line
}

/// Nothing to show (`fp-empty`): a large icon and a two-tone heading, on the ground.
pub fn empty(cv: &mut Canvas, f: &Typography, glyph: &str, primary: &str, secondary: &str, x: f32, top: f32) {
    fp::icon(cv, glyph, x, top, size::ICON_XL, fp::g().ink_3);
    let style = fp::t().readout_sm;
    let y = top + size::ICON_XL + layout::STACK_MD;
    f.label(cv, style, primary, x, y, fp::g().ink_1);
    f.label(cv, style, secondary, x, y + style.line, fp::g().ink_3);
}

// ---------------------------------------------------------------- what lies over a screen

/// The scrim's tone (opaque) and its weight for `mix_w` (0 to 256) when it is `share` of the
/// way in: the tone's own opacity times the share, rounded to eight bits as a canvas holds it.
pub fn scrim_weight(share: f32) -> (Color, u32) {
    let tone = fp::g().scrim;
    let alpha = ((tone >> 24) as f32 * share.clamp(0.0, 1.0)).round() as u32;
    (tone | 0xff00_0000, (alpha * 256 + 127) / 255)
}

/// The scrim under a sheet, laid over what is drawn (within the clip): one packed blend a
/// pixel (perf-6: `tint` took six divisions a pixel, 0.67 ms a screen on the Mac against
/// 0.18). It differs from laying the tone with `over` by at most one level a channel.
pub fn scrim(cv: &mut Canvas, share: f32) {
    let (tone, w) = scrim_weight(share);
    if w == 0 {
        return;
    }
    let r = cv.clip().intersect(cv.bounds());
    let width = cv.w;
    for y in r.y0..r.y1 {
        let row = y as usize * width;
        for px in &mut cv.px[row + r.x0 as usize..row + r.x1.max(r.x0) as usize] {
            *px = violet::canvas::mix_w(*px, tone, w);
        }
    }
}

/// The page under a sheet put on the screen with the scrim laid over it, in one pass that is
/// also the copy (perf-6): the page does not change while the sheet moves over it.
pub fn scrim_over(cv: &mut Canvas, page: &Canvas, share: f32) {
    let (tone, w) = scrim_weight(share);
    if w == 0 {
        cv.px.copy_from_slice(&page.px);
        return;
    }
    for (d, s) in cv.px.iter_mut().zip(page.px.iter()) {
        *d = violet::canvas::mix_w(*s, tone, w);
    }
}

/// One part of a sheet: sheets are stacks of ordinary parts, 2 apart, with no box round them.
#[derive(Clone, Debug)]
pub enum Part {
    /// A plate that says what is asked: a line in `title`, and under it what follows from it.
    Message { title: String, text: String },
    /// A text field with its label; the caret stands after the text.
    Field { label: &'static str, value: String },
    /// A bar that fills from the left: value, unit, icon.
    Bar { share: f32, value: String, unit: &'static str, glyph: &'static str },
    Rows(Vec<Row>),
    Key { word: &'static str, tone: Tone },
}

/// The lines of a message, wrapped once for as long as its text and the look stay (a sheet is
/// drawn every frame it moves: perf-12 wrapped it twice a part a frame).
fn message_lines<R>(f: &Typography, text: &str, read: impl FnOnce(&[String]) -> R) -> R {
    thread_local! {
        static LAST: std::cell::RefCell<(String, f32, f32, Vec<String>)> = const { std::cell::RefCell::new((String::new(), 0.0, 0.0, Vec::new())) };
    }
    let style = fp::t().label;
    LAST.with_borrow_mut(|(said, size, line, lines)| {
        if said != text || *size != style.size || *line != style.line || (lines.is_empty() && !text.is_empty()) {
            *lines = parts::wrap(f, style, text, parts::FULL - 2.0 * layout::PAD_LG);
            said.clear();
            said.push_str(text);
            (*size, *line) = (style.size, style.line);
        }
        read(lines)
    })
}

impl Part {
    pub fn height(&self, f: &Typography) -> f32 {
        match self {
            Part::Message { text, .. } => 2.0 * space::S24 + fp::t().title.line + layout::STACK_SM + message_lines(f, text, |l| l.len()) as f32 * fp::t().label.line,
            Part::Field { .. } => size::CONTROL_LG,
            Part::Bar { .. } => size::CONTROL_MD,
            Part::Rows(rows) => parts::list_height(f, rows, parts::FULL),
            Part::Key { .. } => Size::Lg.height(),
        }
    }
}

/// Where each part of a sheet stands when its foot is at `foot`: the tops, in order.
pub fn sheet_tops(f: &Typography, parts_: &[Part], foot: f32) -> Vec<f32> {
    let total: f32 = parts_.iter().map(|p| p.height(f)).sum::<f32>() + (parts_.len().max(1) - 1) as f32 * layout::SEAM_TIGHT;
    let mut y = foot - total;
    parts_
        .iter()
        .map(|p| {
            let top = y;
            y += p.height(f) + layout::SEAM_TIGHT;
            top
        })
        .collect()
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

/// Draw a sheet's stack over the screen as it is. `pressed` is the part under the finger.
pub fn sheet(cv: &mut Canvas, k: &Kit, parts_: &[Part], foot: f32, pressed: Option<usize>, grab: bool) {
    let f = &k.f;
    let bx = fp::b();
    let x = layout::MARGIN;
    let tops = sheet_tops(f, parts_, foot);
    if grab {
        if let Some(top) = tops.first() {
            fp::inner(cv, fp::bounds((W - space::S32) / 2.0, top - 2.0 * space::S4, space::S32, space::S4), bx.key);
        }
    }
    for (i, (part, top)) in parts_.iter().zip(&tops).enumerate() {
        let top = *top;
        match part {
            Part::Message { title, text } => {
                fp::tile(cv, fp::bounds(x, top, parts::FULL, part.height(f)), bx.key);
                f.label(cv, fp::t().title, title, x + layout::PAD_LG, top + space::S24, bx.ink_1);
                message_lines(f, text, |lines| {
                    for (n, line) in lines.iter().enumerate() {
                        f.label(cv, fp::t().label, line, x + layout::PAD_LG, top + space::S24 + fp::t().title.line + layout::STACK_SM + n as f32 * fp::t().label.line, bx.ink_2);
                    }
                });
            }
            Part::Field { label, value } => {
                let h = part.height(f);
                fp::tile(cv, fp::bounds(x, top, parts::FULL, h), bx.key);
                f.label(cv, fp::t().caption, label, x + layout::PAD, top + layout::PAD, bx.ink_2);
                let style = fp::t().body;
                let line_top = top + h - layout::PAD - style.line;
                let shown = tail(f, style, value, parts::FULL - 2.0 * layout::PAD - space::S4);
                f.label(cv, style, shown, x + layout::PAD, line_top, bx.ink_1);
                cv.fill(fp::bounds(x + layout::PAD + f.width(style, shown), line_top, size::STROKE_MARK / 2.0 + 0.5, style.line), bx.accent);
            }
            Part::Bar { share, value, unit, glyph } => bar(cv, f, x, top, parts::FULL, *share, value, unit, glyph, k),
            Part::Rows(rows) => {
                parts::list(cv, f, x, top, parts::FULL, rows, None);
            }
            Part::Key { word, tone } => key(cv, f, x, top, parts::FULL, Size::Lg, word, None, *tone, pressed == Some(i)),
        }
    }
}

/// The end of a text that fits in `width`: a field shows where the caret is.
fn tail<'a>(f: &Typography, style: Style, text: &'a str, width: f32) -> &'a str {
    let mut from = 0;
    while f.width(style, &text[from..]) > width {
        from += text[from..].chars().next().map_or(1, char::len_utf8);
    }
    &text[from..]
}

/// One line of a menu.
#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub word: &'static str,
    /// Its icon, or none: a line that destroys carries the red lamp instead.
    pub glyph: Option<&'static str>,
}

/// The frame of a menu that opens at a key: above it if there is no room below, its right
/// edge on the key's if it would run off the screen (`openAt` in src/components/menu.js).
pub fn menu_frame(f: &Typography, items: &[Item], anchor: (f32, f32, f32, f32)) -> (f32, f32, f32, f32) {
    let (ax, ay, aw, ah) = anchor;
    let widest = items.iter().map(|i| f.width(fp::t().label, i.word)).fold(0.0, f32::max);
    let w = (2.0 * layout::PAD_LG + size::ICON_SM + space::S12 + widest).ceil().max(2.0 * module() + layout::SEAM).min(parts::FULL);
    let h = items.len() as f32 * size::ROW_SM;
    let below = ay + ah + layout::SEAM + h <= H - layout::MARGIN;
    let left = ax + w <= W - layout::MARGIN;
    let x = (if left { ax } else { ax + aw - w }).clamp(layout::MARGIN, (W - layout::MARGIN - w).max(layout::MARGIN));
    let y = if below { ay + ah + layout::SEAM } else { (ay - layout::SEAM - h).max(layout::MARGIN) };
    (x, y, w, h)
}

/// A menu: what floats is the strong surface, with no scrim (`fp-menu`).
pub fn menu(cv: &mut Canvas, f: &Typography, items: &[Item], frame: (f32, f32, f32, f32), pressed: Option<usize>) {
    let (x, y, w, h) = frame;
    let bx: &Roles = fp::b();
    let plate = fp::bounds(x, y, w, h);
    fp::tile(cv, plate, bx.strong);
    for (i, item) in items.iter().enumerate() {
        let top = y + i as f32 * size::ROW_SM;
        if pressed == Some(i) {
            let clip = cv.clip();
            cv.set_clip(clip.intersect(fp::bounds(x, top, w, size::ROW_SM)));
            fp::tile(cv, plate, bx.strong_well);
            cv.set_clip(clip);
        }
        let lead = x + layout::PAD_LG;
        match item.glyph {
            Some(name) => fp::icon(cv, name, lead, top + (size::ROW_SM - size::ICON_SM) / 2.0, size::ICON_SM, bx.on_strong),
            None => parts::lamp(cv, lead + size::ICON_SM / 2.0, top + size::ROW_SM / 2.0, size::LAMP_SM, bx.fault),
        }
        f.label(cv, fp::t().label, item.word, lead + size::ICON_SM + space::S12, top + (size::ROW_SM - fp::t().label.line) / 2.0, bx.on_strong);
        if i + 1 < items.len() {
            tint(cv, fp::bounds(x, top + size::ROW_SM - size::STROKE_HAIR, w, size::STROKE_HAIR), bx.strong_line);
        }
    }
}

/// What the system has to say (os/isle.js): one line and, when something can be taken back,
/// one key, in the tone of a pressed box (round 18; `parts::notice`). Returns its key's frame.
pub fn notice(cv: &mut Canvas, f: &Typography, heading: &str, message: &str, action: Option<&str>, pressed: bool) -> Option<(f32, f32, f32, f32)> {
    parts::notice(cv, f, heading, message, action, pressed, parts::NOTICE_TOP)
}

/// Cut the corners of a rectangle (device pixels) round with the corner of a key, by painting
/// them back in the ground's tone: what a row is swiped aside in is clipped to the row's own
/// rounded rectangle (HANDOFF 5.8).
pub fn round_corners(cv: &mut Canvas, frame: Rect) {
    let r = fp::look().corner.key * fp::SCALE;
    let ri = r.ceil() as i32;
    let ground = fp::g().chassis;
    for (cx, cy, x0, y0) in [
        (frame.x0 as f32 + r, frame.y0 as f32 + r, frame.x0, frame.y0),
        (frame.x1 as f32 - r, frame.y0 as f32 + r, frame.x1 - ri, frame.y0),
        (frame.x0 as f32 + r, frame.y1 as f32 - r, frame.x0, frame.y1 - ri),
        (frame.x1 as f32 - r, frame.y1 as f32 - r, frame.x1 - ri, frame.y1 - ri),
    ] {
        for y in y0..y0 + ri {
            for x in x0..x0 + ri {
                let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt() - r;
                cv.blend(x, y, ground, (d + 0.5).clamp(0.0, 1.0));
            }
        }
    }
}

/// A pane that arrives over a screen (os/pane.js): from the right when it goes deeper, from
/// the bottom when it is a task. `shown` is the screen as it stood, `pane` the one arriving
/// or leaving, `offset` how far the pane still is from its place, in device pixels.
pub fn slide(cv: &mut Canvas, under: &[Color], pane: &[Color], offset: i32, from_right: bool) {
    let (w, h) = (cv.w, cv.h);
    if from_right {
        let off = offset.clamp(0, w as i32) as usize;
        // (9 Dec) the page under it dimmed, with the page's shadow, as iOS (fp::back::Shade)
        let shade = violet::faceplate::back::Shade::new(off, w);
        for y in 0..h {
            let row = y * w;
            shade.copy(&mut cv.px[row..row + off], &under[row..row + off]);
            cv.px[row + off..row + w].copy_from_slice(&pane[row..row + w - off]);
        }
    } else {
        let off = offset.clamp(0, h as i32) as usize;
        cv.px[..off * w].copy_from_slice(&under[..off * w]);
        cv.px[off * w..].copy_from_slice(&pane[..(h - off) * w]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use violet::faceplate::look::{settings_from, wear};

    #[test]
    fn a_tone_with_its_own_opacity_lies_on_the_chassis_as_the_reference_shows_it() {
        // handoff/screens/recorder-recording.png: `line` on the ivory chassis is 201 200 193,
        // `line-strong` 171 169 164, and a tick of `line-strong` over the hairline 154 153 147
        let (chassis, line, strong) = (0xffe0dfd8, 0x1f1f1d1c, 0x471f1d1c);
        assert_eq!(over(chassis, line), 0xffc9c8c1);
        assert_eq!(over(chassis, strong), 0xffaba9a4);
        assert_eq!(stack(chassis, &[line]), 0xffc9c8c1);
        assert_eq!(stack(chassis, &[line, strong]), 0xff9a9993);
        assert_eq!(over(chassis, 0xff123456), 0xff123456);
    }

    #[test]
    fn keys_and_decks_measure_as_the_reference_s() {
        wear(settings_from(&[]));
        // handoff/screens/recorder-detail.json: "0:00.0" in readout-lg is 116.52 wide in the
        // design's Space Grotesk; the phone carries Inter alone since Studio came to it
        // (552178de: Typography::load), where the same figures in Inter Light 44 are 120.76
        let f = Typography::load();
        let style = fp::t().readout_lg;
        let width = 4.0 * tabular(style) + f.width(style, ":") + f.width(style, ".");
        assert!((width - 120.76).abs() < 0.1, "{width}");
        assert_eq!(module(), 81.0);
        assert_eq!(columns(0, 3), (12.0, 251.0));
        assert_eq!(columns(3, 1), (267.0, 81.0));
        assert_eq!(deck_top(1), 707.0);
        assert_eq!(deck_top(2), 622.0);
        assert_eq!((Size::Key.icon(), Size::Lg.icon(), Size::Md.icon(), Size::Sm.icon()), (32.0, 24.0, 20.0, 16.0));
        // compact keys are a third lower; Home is not this application
        wear(settings_from(&[("density", "compact")]));
        assert_eq!((Size::Key.height(), Size::Lg.height(), deck_top(1)), (56.0, 52.0, 732.0));
        wear(settings_from(&[]));
    }

    #[test]
    fn a_menu_opens_above_a_key_at_the_foot_and_keeps_inside_the_screen() {
        wear(settings_from(&[]));
        let f = Typography::load();
        let items = [Item { word: "Rename", glyph: Some("edit") }, Item { word: "Delete", glyph: None }];
        let (x, y, w, h) = menu_frame(&f, &items, (267.0, 707.0, 81.0, 81.0));
        assert_eq!((w, h), (166.0, 88.0));
        assert_eq!((x + w, y + h), (348.0, 703.0));
    }

    /// perf-6: the scrim laid with one packed blend a pixel (and laid while the page is copied)
    /// is the scrim laid with `over`, within one level a channel.
    #[test]
    fn the_quick_scrim_is_the_scrim() {
        wear(settings_from(&[]));
        let mut page = Canvas::new(64, 64);
        for (i, p) in page.px.iter_mut().enumerate() {
            *p = 0xff00_0000 | (i as u32).wrapping_mul(2_654_435_761) & 0x00ff_ffff;
        }
        for share in [0.0, 0.1, 0.37, 0.5, 0.92, 1.0] {
            let tone = fp::g().scrim;
            let alpha = ((tone >> 24) as f32 * share).round() as u32;
            let mut slow = Canvas::new(64, 64);
            slow.px.copy_from_slice(&page.px);
            let all = slow.bounds();
            tint(&mut slow, all, (tone & 0x00ff_ffff) | alpha << 24);
            let mut quick = Canvas::new(64, 64);
            quick.px.copy_from_slice(&page.px);
            scrim(&mut quick, share);
            let mut over_copy = Canvas::new(64, 64);
            scrim_over(&mut over_copy, &page, share);
            assert!(quick.px[..] == over_copy.px[..]);
            for (a, b) in slow.px.iter().zip(quick.px.iter()) {
                for shift in [0, 8, 16] {
                    let (a, b) = ((a >> shift) & 0xff, (b >> shift) & 0xff);
                    assert!(a.abs_diff(b) <= 1, "{share}: {a} {b}");
                }
            }
        }
    }

    #[test]
    fn a_sheet_stands_on_its_foot_with_its_parts_two_apart() {
        wear(settings_from(&[]));
        let f = Typography::load();
        let parts_ = [Part::Key { word: "Save", tone: Tone::Strong }, Part::Key { word: "Cancel", tone: Tone::Key }];
        assert_eq!(sheet_tops(&f, &parts_, 788.0), vec![658.0, 724.0]);
    }
}
