//! The system's parts, as the reference draws them (src/components/*.js, src/patterns/screen.js).
//! Every measure is a token or follows from the look in use; positions are logical pixels.
//! A part that is a box (a list, a key, a field, a slider, a switch) is drawn in the roles of
//! the boxes (`b()`); print that stands on the ground although its part is a box (the label
//! over a list, the note under a choice) is printed in the ground's ink (`g()`).
use super::tokens::{device::HANDSET, layout, size, space};
use super::{art, b, bounds, g, icon, look, picture, plate, px, t, Hold, Roles, Style, Typography, SCALE};
use crate::{Canvas, Color, Rect};

pub const W: f32 = HANDSET.width;
pub const H: f32 = HANDSET.height;
/// Where a screen's own drawing begins: under the band.
pub const TOP: f32 = HANDSET.safe_top;
/// A part that spans the screen: the margin at either side.
pub const FULL: f32 = W - 2.0 * layout::MARGIN;

/// Break a text into lines no wider than `width`.
pub fn wrap(f: &Typography, style: Style, text: &str, width: f32) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for word in paragraph.split_whitespace() {
            let trial = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if !line.is_empty() && f.width(style, &trial) > width {
                lines.push(std::mem::take(&mut line));
                line = word.to_string();
            } else {
                line = trial;
            }
        }
        lines.push(line);
    }
    lines
}

/// A caption as the screens set it: the caption style with the tracking it inherits from the
/// screen's own text (label), which is what the reference measures (−0.112 px at 12 px).
pub fn caption_style() -> Style {
    let (caption, label) = (t().caption, t().label);
    Style { tracking_em: label.tracking_em * label.size / caption.size, ..caption }
}

/// The colour of a well: what `recess` means on the surface a control sits on. In a box it
/// is the box's well, on the ground the recess of the boxes' dress (`ctx('recess')` in the
/// reference is the part's own, a box's): with a chosen dark dress the ground's recess was the
/// tone of the box key, and the thumb of a segmented control or a switch's knob vanished in it.
pub fn well(on_box: bool) -> Color {
    if on_box { b().key_well } else { b().recess }
}

/// The fill of a key in the well tone (Calculator's AC, ± and %): the boxes' recess, unless
/// that is the ground itself (the darkest pair: the key would vanish), then the ground's.
pub fn well_key() -> Color {
    if b().recess != g().chassis { b().recess } else { g().recess }
}

/// A key in a well, pressed: it sinks into the recess. Where the dress has no step between
/// the two (the darkest pair, 950 and 900: the well is the recess) it takes the pressed tone
/// of a key instead, so the press still shows.
pub fn sunk() -> Color {
    let bx = b();
    if bx.recess != bx.key_well { bx.recess } else { bx.key_pressed }
}

// ---------------------------------------------------------------- the screen

pub fn ground(cv: &mut Canvas) {
    cv.fill(cv.bounds(), g().chassis);
}

/// The square key at the top left that goes back: 32 by 32, 8 under the band.
pub const BACK: (f32, f32, f32) = (layout::MARGIN, TOP + space::S8, size::CONTROL_SM);

pub fn back(cv: &mut Canvas, pressed: bool) {
    square_key(cv, BACK.0, BACK.1, "chevron-left", pressed);
}

/// A touch counts on the key and on the minimum target round it.
pub fn back_hit(x: f32, y: f32) -> bool {
    let grow = (size::TARGET - BACK.2) / 2.0;
    x >= BACK.0 - grow && x < BACK.0 + BACK.2 + grow + space::S16 && y >= TOP && y < BACK.1 + BACK.2 + grow
}

/// A small square key (32) with a 16 px icon: back, close, delete, more.
pub fn square_key(cv: &mut Canvas, x: f32, y: f32, name: &str, pressed: bool) {
    let side = size::CONTROL_SM;
    super::plate(cv, bounds(x, y, side, side), if pressed { b().key_pressed } else { b().key });
    icon(cv, name, x + (side - size::ICON_XS) / 2.0, y + (side - size::ICON_XS) / 2.0, size::ICON_XS, b().ink_1);
}

/// Where the name of a screen stands and where what follows it begins: on a first screen
/// 16 under the band, on a page 16 under the bar that holds the back key.
pub fn title_top(page: bool) -> f32 {
    TOP + if page { size::CONTROL_MD } else { 0.0 } + layout::STACK_MD
}

/// The name of an application's screen, alone (`fp-heading kind="title"`). Returns its foot.
pub fn title(cv: &mut Canvas, f: &Typography, text: &str, page: bool) -> f32 {
    let (style, top) = (t().readout_md, title_top(page));
    f.label(cv, style, text, layout::INSET, top, g().ink_1);
    top + style.line
}

/// The head of a screen with a pinned title (Round 23, src/patterns/screen.js): the title, 8
/// (`stack-sm`), what follows it in the head (a search field, the words for the agent), then
/// 16 (`stack-md`) to what scrolls. "There should be a universal padding": every application's.
/// Where what follows the title stands.
pub fn head_follows(page: bool) -> f32 {
    title_top(page) + t().readout_md.line + layout::STACK_SM
}

/// Where what scrolls begins under the head: 16 under what follows the title, `follows` high
/// (a search field: `size::CONTROL_MD`). With nothing after the title (0), 16 under the title.
pub fn head_foot(page: bool, follows: f32) -> f32 {
    if follows > 0.0 {
        head_follows(page) + follows + layout::STACK_MD
    } else {
        title_top(page) + t().readout_md.line + layout::STACK_MD
    }
}

/// A head with its search field: the title, 8, the field across the screen. Returns where
/// what scrolls begins (16 under the field).
#[allow(clippy::too_many_arguments)]
pub fn head_search(cv: &mut Canvas, f: &Typography, name: &str, page: bool, placeholder: &str, text: &str, caret: bool) -> f32 {
    title(cv, f, name, page);
    search(cv, f, layout::MARGIN, head_follows(page), FULL, placeholder, text, caret);
    head_foot(page, size::CONTROL_MD)
}

/// What scrolls, cut round, and soft at its top once it has been scrolled (Round 23,
/// `fp-screen window`, `interactions.windowEdge`): what passes the window's top edge goes out
/// of focus and thins into the ground over its first 16, all of it coming in over the first 24
/// of scrolling. Call it where `round_window` was called, after the content is drawn, with
/// the list's offset (`Scroller::offset`). At the foot a window ends as before.
pub fn scroll_window(cv: &mut Canvas, x: f32, y: f32, w: f32, h: f32, scroll: f32) {
    super::window::soften(cv, x, y, w, h, scroll);
    round_window(cv, x, y, w, h);
}

/// What scrolls is cut round: paint the four corners of a window back in the ground's tone
/// after its content is drawn (a canvas clips to straight edges only).
pub fn round_window(cv: &mut Canvas, x: f32, y: f32, w: f32, h: f32) {
    let r = look().corner.plate * SCALE;
    let frame = bounds(x, y, w, h).intersect(cv.bounds());
    let ri = r.ceil() as i32;
    let ground = g().chassis;
    for (cx, cy, x0, y0) in [
        (frame.x0 as f32 + r, frame.y0 as f32 + r, frame.x0, frame.y0),
        (frame.x1 as f32 - r, frame.y0 as f32 + r, frame.x1 - ri, frame.y0),
        (frame.x0 as f32 + r, frame.y1 as f32 - r, frame.x0, frame.y1 - ri),
        (frame.x1 as f32 - r, frame.y1 as f32 - r, frame.x1 - ri, frame.y1 - ri),
    ] {
        for py in y0..y0 + ri {
            for qx in x0..x0 + ri {
                let d = ((qx as f32 + 0.5 - cx).powi(2) + (py as f32 + 0.5 - cy).powi(2)).sqrt() - r;
                let outside = (d + 0.5).clamp(0.0, 1.0);
                if outside > 0.0 {
                    cv.blend(qx, py, ground, outside);
                }
            }
        }
    }
}

/// A hairline between two rows of one plate.
pub fn hairline(cv: &mut Canvas, x: f32, y: f32, w: f32, roles: &Roles) {
    let tone = roles.line;
    cv.round_rect_alpha(bounds(x, y - size::STROKE_HAIR, w, size::STROKE_HAIR), 0.0, tone, (tone >> 24) as f32 / 255.0);
}

// ---------------------------------------------------------------- rows and lists

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Trail {
    None,
    /// Opens a page.
    Chevron,
    /// The switch, with how far it is on (0 to 1).
    Switch(f32),
    /// One of several: the check, shown on the chosen one, its place kept on the others.
    Check(bool),
}

#[derive(Clone, Debug)]
pub struct Row {
    pub label: String,
    pub icon: Option<&'static str>,
    pub caption: Option<String>,
    pub value: Option<String>,
    pub trail: Trail,
    /// A low row (44): one of several options.
    pub small: bool,
    pub disabled: bool,
}

impl Row {
    pub fn new(label: impl Into<String>) -> Self {
        Self { label: label.into(), icon: None, caption: None, value: None, trail: Trail::None, small: false, disabled: false }
    }
    pub fn icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }
    pub fn caption(mut self, text: impl Into<String>) -> Self {
        self.caption = Some(text.into());
        self
    }
    pub fn value(mut self, text: impl Into<String>) -> Self {
        let text = text.into();
        self.value = (!text.is_empty()).then_some(text);
        self
    }
    pub fn trail(mut self, trail: Trail) -> Self {
        self.trail = trail;
        self
    }
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }

    /// What is left for label and caption in a list `w` wide.
    fn text_width(&self, f: &Typography, w: f32) -> f32 {
        let mut width = w - 2.0 * layout::PAD_LG;
        if self.icon.is_some() {
            width -= size::ICON_MD + space::S12;
        }
        if let Some(value) = &self.value {
            width -= f.width(t().label, value).min(w / 2.0) + space::S12;
        }
        width -= match self.trail {
            Trail::None => 0.0,
            Trail::Chevron => size::ICON_XS + space::S12,
            Trail::Check(_) => size::ICON_SM + space::S12,
            Trail::Switch(_) => switch_size().0 + space::S12,
        };
        width
    }

    pub fn height(&self, f: &Typography, w: f32) -> f32 {
        let (min, pad) = if self.small { (size::ROW_SM, space::S4) } else { (look().row, space::S8) };
        let caption = self.caption.as_ref().map_or(0.0, |c| wrap(f, t().caption, c, self.text_width(f, w)).len() as f32 * t().caption.line);
        min.max(2.0 * pad + t().label.line + caption)
    }
}

/// The height of a list of rows.
pub fn list_height(f: &Typography, rows: &[Row], w: f32) -> f32 {
    rows.iter().map(|r| r.height(f, w)).sum()
}

/// A list: one plate, its rows divided by hairlines. `pressed` is the row under the finger.
/// Returns the top of each row and the foot of the list.
pub fn list(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, rows: &[Row], pressed: Option<usize>) -> Vec<f32> {
    let bx = b();
    let total = list_height(f, rows, w);
    super::tile(cv, bounds(x, y, w, total), bx.key);
    let mut tops = Vec::with_capacity(rows.len() + 1);
    let mut top = y;
    for (i, row) in rows.iter().enumerate() {
        let h = row.height(f, w);
        tops.push(top);
        if pressed == Some(i) {
            // a pressed row takes the pressed tone inside the plate's own corners
            let clip = cv.clip();
            cv.set_clip(clip.intersect(bounds(x, top, w, h)));
            super::tile(cv, bounds(x, y, w, total), bx.key_pressed);
            cv.set_clip(clip);
        }
        let ink = if row.disabled { bx.ink_4 } else { bx.ink_1 };
        let mut left = x + layout::PAD_LG;
        if let Some(name) = row.icon {
            icon(cv, name, left, top + (h - size::ICON_MD) / 2.0, size::ICON_MD, ink);
            left += size::ICON_MD + space::S12;
        }
        let caption_lines = row.caption.as_ref().map(|c| wrap(f, t().caption, c, row.text_width(f, w))).unwrap_or_default();
        let block = t().label.line + caption_lines.len() as f32 * t().caption.line;
        let text_top = top + (h - block) / 2.0;
        f.label(cv, t().label, &row.label, left, text_top, ink);
        for (n, line) in caption_lines.iter().enumerate() {
            f.label(cv, t().caption, line, left, text_top + t().label.line + n as f32 * t().caption.line, if row.disabled { bx.ink_4 } else { bx.ink_2 });
        }
        let mut right = x + w - layout::PAD_LG;
        match row.trail {
            Trail::None => {}
            Trail::Chevron => {
                icon(cv, "chevron-right", right - size::ICON_XS, top + (h - size::ICON_XS) / 2.0, size::ICON_XS, bx.ink_3);
                right -= size::ICON_XS + space::S12;
            }
            Trail::Check(shown) => {
                if shown {
                    icon(cv, "check", right - size::ICON_SM, top + (h - size::ICON_SM) / 2.0, size::ICON_SM, bx.ink_1);
                }
                right -= size::ICON_SM + space::S12;
            }
            Trail::Switch(on) => {
                let (sw, sh) = switch_size();
                switch(cv, right - sw, top + (h - sh) / 2.0, on, false, true);
                right -= sw + space::S12;
            }
        }
        if let Some(value) = &row.value {
            f.label_end(cv, t().label, value, right, top + (h - t().label.line) / 2.0, if row.disabled { bx.ink_4 } else { bx.ink_2 });
        }
        top += h;
        if i + 1 < rows.len() {
            hairline(cv, x + layout::PAD_LG, top, w - 2.0 * layout::PAD_LG, bx);
        }
    }
    tops.push(top);
    tops
}

/// The label over a list or a choice, or a note under one: a caption, 12 in from the part,
/// printed in the ground's second ink. Returns its height.
pub fn note(cv: &mut Canvas, f: &Typography, text: &str, x: f32, y: f32, w: f32) -> f32 {
    let style = caption_style();
    let lines = wrap(f, style, text, w - 2.0 * layout::PAD);
    for (i, line) in lines.iter().enumerate() {
        f.label(cv, style, line, x + layout::PAD, y + i as f32 * style.line, g().ink_2);
    }
    lines.len() as f32 * style.line
}

pub fn note_height(f: &Typography, text: &str, w: f32) -> f32 {
    wrap(f, caption_style(), text, w - 2.0 * layout::PAD).len() as f32 * caption_style().line
}

/// How far apart two groups an application labels itself stand (`.app-group`, Round 23).
pub const GROUP_GAP: f32 = space::S24;

/// The label over a group an application sets itself (Round 23, `.app-cap` in os/os.css): the
/// list's own rule, one for every application. `caption` with its own tracking, the ground's
/// second ink, as far in as a box's content (12), 8 over its group; groups are `GROUP_GAP`
/// apart. `x` and `w` are the group's. Returns where the group begins.
pub fn group_label(cv: &mut Canvas, f: &Typography, text: &str, x: f32, y: f32, w: f32) -> f32 {
    let style = t().caption;
    let lines = wrap(f, style, text, w - 2.0 * layout::PAD);
    for (i, line) in lines.iter().enumerate() {
        f.label(cv, style, line, x + layout::PAD, y + i as f32 * style.line, g().ink_2);
    }
    y + group_label_height(f, text, w)
}

/// The room a group's label takes, the 8 under it included.
pub fn group_label_height(f: &Typography, text: &str, w: f32) -> f32 {
    let style = t().caption;
    wrap(f, style, text, w - 2.0 * layout::PAD).len() as f32 * style.line + space::S8
}

/// A name on one line (Round 23, `.clip`): it never wraps, and too long it ends in an ellipsis.
#[allow(clippy::too_many_arguments)]
pub fn clip(cv: &mut Canvas, f: &Typography, style: Style, text: &str, x: f32, top: f32, w: f32, ink: Color) {
    let line: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    f.label(cv, style, &f.fit(style, &line, w), x, top, ink);
}

// ---------------------------------------------------------------- the switch (HANDOFF 5.6)

/// The cut of the ink switch: thumb width, thumb height, the air round it, its travel, and
/// the slot's corner as a share of a key's (src/components/switch.js).
fn switch_cut() -> (f32, f32, f32, f32, f32) {
    match look().settings.get("switchStyle") {
        "tight" => (space::S20 + space::S2, space::S20 + space::S2, size::STROKE_BOLD, space::S20 + space::S2, 0.5),
        "slim" => (space::S20 + space::S2, space::S16 + space::S2, size::STROKE_BOLD, space::S20, 0.625),
        "soft" => (space::S20, space::S20, space::S4, space::S20, 1.5),
        _ => (space::S24, space::S20, space::S4, space::S20, 0.75),
    }
}

pub fn switch_size() -> (f32, f32) {
    let (tw, thumb, inset, travel, _) = switch_cut();
    (tw + travel + 2.0 * inset, thumb + 2.0 * inset)
}

/// A slot that turns black when on, with a light knob in it. `on` runs from 0 to 1 with the
/// knob; `on_box` says whether it sits in a box (a row) or on the ground.
pub fn switch(cv: &mut Canvas, x: f32, y: f32, on: f32, held: bool, on_box: bool) {
    let (tw, thumb, inset, travel, share) = switch_cut();
    let (w, h) = switch_size();
    let r = look().corner.key * share;
    let bx = b();
    let slot = bounds(x, y, w, h);
    cv.round_rect(slot, r * SCALE, well(on_box));
    cv.round_rect_alpha(slot, r * SCALE, bx.strong, on.clamp(0.0, 1.0));
    let knob = bounds(x + inset + on.clamp(0.0, 1.0) * travel, y + inset, tw, thumb);
    cv.round_rect(knob, (r - inset).max(size::STROKE_HAIR) * SCALE, if held { bx.key_pressed } else { bx.key });
}

// ---------------------------------------------------------------- one of a few (fp-segmented)

/// A trough with one thumb. `at` is where the thumb stands, in segments (it glides between
/// two when the choice changes); `chosen` whose word is printed in the first ink.
#[allow(clippy::too_many_arguments)]
pub fn segmented(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, options: &[&str], at: f32, chosen: usize, on_box: bool) {
    let (h, inset) = (size::CONTROL_MD, space::S4);
    let bx = b();
    super::plate(cv, bounds(x, y, w, h), well(on_box));
    let cell = (w - 2.0 * inset) / options.len() as f32;
    super::inner(cv, bounds(x + inset + at * cell, y + inset, cell, h - 2.0 * inset), if on_box { bx.key } else { bx.key });
    let (ink_on, ink_off) = if on_box { (bx.ink_1, bx.ink_2) } else { (bx.ink_1, g().ink_2) };
    for (i, option) in options.iter().enumerate() {
        let left = x + inset + i as f32 * cell;
        f.label_mid(cv, t().label, option, left, left + cell, y + (h - t().label.line) / 2.0, if i == chosen { ink_on } else { ink_off });
    }
}

pub fn segment_at(x: f32, left: f32, w: f32, count: usize) -> usize {
    (((x - left - space::S4) / ((w - 2.0 * space::S4) / count as f32)).floor().max(0.0) as usize).min(count - 1)
}

// ---------------------------------------------------------------- fields

/// The tone of a field that is searched or asked in (Round 23, `--fp-key-field`): a shade off
/// the boxes it stands among, so it is found at a glance and never shouts. Stone 50 where a box
/// is #F3F2ED; with chosen colours the pressed step under light boxes, the well's under dark
/// ones (os/colours.js). A field set into a box that has its own context (the map's tray)
/// keeps that context's tone instead, and is not drawn with this.
pub fn field_tone() -> Color {
    // the owner (round 23): "the search bar should always have a bit more contrast compared to
    // the other widgets ... very, very subtle". Where the rule gives the ground itself (the
    // darkest pair, 950 and 900) the field takes the pressed step instead, so it never vanishes
    let field = b().key_field;
    if field == g().chassis { b().key_pressed } else { field }
}

/// A search field: 48 high, no icon; the placeholder says what it searches. With the caret
/// in it the accent caret stands after what is typed. Its plate is `field_tone`.
#[allow(clippy::too_many_arguments)]
pub fn search(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, placeholder: &str, text: &str, caret: bool) {
    let bx = b();
    let h = size::CONTROL_MD;
    super::plate(cv, bounds(x, y, w, h), field_tone());
    let top = y + (h - t().label.line) / 2.0;
    let left = x + space::S16;
    if text.is_empty() {
        // (round 24: the words that say what is searched are the third ink; the fourth was too
        // faint on the field's own tone)
        f.label(cv, t().label, placeholder, left, top, bx.ink_3);
    } else {
        f.label(cv, t().label, &f.fit(t().label, text, w - space::S16 - size::CONTROL_MD), left, top, bx.ink_1);
        // the key that clears the field, always in its box (round 24, fp-button variant
        // "well"): a square of 32 in the well's tone, 8 from the field's right, top and bottom
        // edges, the cross in it
        let key = bounds(x + w - space::S8 - size::CONTROL_SM, y + space::S8, size::CONTROL_SM, size::CONTROL_SM);
        super::plate(cv, key, well(true));
        icon(cv, "close", x + w - space::S8 - size::CONTROL_SM + (size::CONTROL_SM - size::ICON_XS) / 2.0, y + (h - size::ICON_XS) / 2.0, size::ICON_XS, bx.ink_1);
    }
    if caret {
        let at = left + if text.is_empty() { 0.0 } else { f.width(t().label, text).min(w - space::S16 - size::CONTROL_MD) };
        cv.fill(bounds(at, y + (h - t().label.line) / 2.0 - 1.0, size::STROKE_MARK / 2.0 + 0.5, t().label.line + 2.0), bx.accent);
    }
}

/// Is a touch on the clear key of a search field that holds text.
pub fn search_clear_hit(x: f32, field_x: f32, w: f32) -> bool {
    x >= field_x + w - size::TARGET
}

// ---------------------------------------------------------------- the notice (os/isle.js)

/// The tone of what comes out of the top edge (a notice, the agent's island): a box of the
/// screen it stands on, one small step off (round 18). On a light screen the tone a box has
/// while pressed; on a dark one darker than a box, 42 % of the box's tone and 58 % of the
/// ground's.
pub fn raised() -> Color {
    if look().dark { crate::mix(g().chassis, b().key, 0.42) } else { b().key_pressed }
}

/// Where a notice stands at rest. The reference sets it 12 under the top edge (round 18);
/// on the handset the top 36 are the band, which Display draws over every application, so
/// here it stands 12 under the band.
pub const NOTICE_TOP: f32 = TOP + space::S12;
pub const NOTICE_HIGH: f32 = space::S40;

/// The frames of a notice whose top is at `y`: its plate and its key, if it has one (logical
/// pixels, (x, y, width, height)). One line and, when something can be taken back, one key.
pub fn notice_frames(f: &Typography, heading: &str, message: &str, action: Option<&str>, y: f32) -> ((f32, f32, f32, f32), Option<(f32, f32, f32, f32)>) {
    let style = t().label;
    let pad = space::S16;
    let key_w = action.map(|word| f.width(style, word) + 2.0 * space::S12);
    let trail = key_w.map_or(pad, |w| space::S16 + w + space::S4);
    let said = f.width(style, &f.fit(style, heading, FULL - pad - trail));
    let text_w = if message.is_empty() { said } else { (said + f.width(style, " ") + f.width(style, message)).min(FULL - pad - trail) };
    // (the plate is its content rounded up, and one more at each side, as the reference measures it)
    let w = ((pad + text_w + trail).ceil() + 2.0).min(FULL);
    let x = (W - w) / 2.0;
    let key = key_w.map(|kw| (x + w - 1.0 - space::S4 - kw, y + (NOTICE_HIGH - size::CONTROL_SM) / 2.0, kw, size::CONTROL_SM));
    ((x, y, w, NOTICE_HIGH), key)
}

/// Draw a notice with its top at `y` (`NOTICE_TOP` at rest; less while it comes in or goes).
/// Returns its key's frame. Print `ink-1` and `ink-2` of the box, the key `level-soft`.
#[allow(clippy::too_many_arguments)]
pub fn notice(cv: &mut Canvas, f: &Typography, heading: &str, message: &str, action: Option<&str>, pressed: bool, y: f32) -> Option<(f32, f32, f32, f32)> {
    let ((x, y, w, h), key) = notice_frames(f, heading, message, action, y);
    let style = t().label;
    let bx = b();
    cv.round_rect(bounds(x, y, w, h), space::S12 * SCALE, raised());
    let pad = space::S16;
    let room = w - 2.0 - pad - key.map_or(pad, |(_, _, kw, _)| space::S16 + kw + space::S4);
    let heading = f.fit(style, heading, room);
    let top = y + (h - style.line) / 2.0;
    let left = x + 1.0 + pad;
    f.label(cv, style, &heading, left, top, bx.ink_1);
    let said = f.width(style, &heading) + f.width(style, " ");
    if !message.is_empty() && room - said > 0.0 {
        f.label(cv, style, &f.fit(style, message, room - said), left + said, top, bx.ink_2);
    }
    if let (Some((kx, ky, kw, kh)), Some(word)) = (key, action) {
        cv.round_rect(bounds(kx, ky, kw, kh), (space::S12 - space::S4) * SCALE, if pressed { bx.level } else { bx.level_soft });
        f.label_mid(cv, style, word, kx, kx + kw, ky + (kh - style.line) / 2.0, bx.ink_1);
    }
    key
}

// ---------------------------------------------------------------- keys (fp-button)

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tone {
    Key,
    Well,
    Strong,
    Accent,
    Fault,
    Quiet,
}

/// The fill and the print of a key in a tone.
pub fn key_tones(tone: Tone, pressed: bool) -> (Option<Color>, Color) {
    let bx = b();
    match (tone, pressed) {
        (Tone::Key, false) => (Some(bx.key), bx.ink_1),
        (Tone::Key, true) => (Some(bx.key_pressed), bx.ink_1),
        (Tone::Well, false) => (Some(well_key()), bx.ink_1),
        (Tone::Well, true) => (Some(crate::mix(well_key(), bx.ink_1, 0.3)), bx.ink_1),
        (Tone::Strong, false) => (Some(bx.strong), bx.on_strong),
        (Tone::Strong, true) => (Some(bx.strong_pressed), bx.on_strong),
        (Tone::Accent, false) => (Some(bx.accent), bx.on_accent),
        (Tone::Accent, true) => (Some(bx.accent_pressed), bx.on_accent),
        (Tone::Fault, false) => (Some(bx.fault), bx.on_fault),
        (Tone::Fault, true) => (Some(bx.fault_pressed), bx.on_fault),
        (Tone::Quiet, false) => (None, g().ink_1),
        (Tone::Quiet, true) => (Some(g().line), g().ink_1),
    }
}

/// A key with a word, an icon, or both. A key one module high (a large key) sets its word in
/// `title` (in `heading` when keys are compact); with `keys: split` the word stands at the
/// left and the icon, a little smaller, at the right. A pressed key travels 2 px per edge.
#[allow(clippy::too_many_arguments)]
pub fn key(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, h: f32, word: &str, glyph: Option<&str>, tone: Tone, pressed: bool) {
    let (fill, ink) = key_tones(tone, pressed);
    let travel = if pressed { super::tokens::press::TRAVEL } else { 0.0 };
    if let Some(fill) = fill {
        super::plate(cv, bounds(x + travel, y + travel, w - 2.0 * travel, h - 2.0 * travel), fill);
    }
    let large = h > size::CONTROL_LG || (h >= look().key && word.len() > 0 && h >= super::looks::COMPACT_KEY);
    let style = if h <= size::CONTROL_SM { t().caption } else if large { look().key_text() } else { t().label };
    let (pad, gap) = if h <= size::CONTROL_SM { (space::S12, space::S4) } else if h >= size::CONTROL_LG { (space::S24, space::S8) } else { (space::S20, space::S8) };
    // the icon by the key's size, as the reference measures it: 32 in a large key, 24 in a
    // 64 key, 20 in a 48 key, 16 in a small one
    let side = if h <= size::CONTROL_SM { size::ICON_XS } else if large { size::ICON_LG } else if h >= size::CONTROL_LG { size::ICON_MD } else { size::ICON_SM };
    if word.is_empty() {
        if let Some(name) = glyph {
            icon(cv, name, x + (w - side) / 2.0, y + (h - side) / 2.0, side, ink);
        }
        return;
    }
    let text_w = f.width(style, word);
    let top = y + (h - style.line) / 2.0;
    match glyph {
        None => f.label(cv, style, word, x + (w - text_w) / 2.0, top, ink),
        Some(name) if look().is("keys", "split") && w > 2.0 * h => {
            let small = side * look().key_icon_scale;
            f.label(cv, style, word, x + pad, top, ink);
            let right = x + w - pad - side;
            icon(cv, name, right + (side - small) / 2.0, y + (h - small) / 2.0, small, ink);
        }
        Some(name) => {
            let left = x + (w - side - gap - text_w) / 2.0;
            icon(cv, name, left, y + (h - side) / 2.0, side, ink);
            f.label(cv, style, word, left + side + gap, top, ink);
        }
    }
}

/// The large key of a deck, with its picture and its word (`fp-button size="key"`): the
/// plate, its tone and its travel are the shared key's. It keeps the large picture and the
/// word of a large key at any height (over the keyboard it is a control high, and the shared
/// key would then set it as a small one), and the word keeps the tracking of `title` at
/// whatever size the look gives it, as in the reference. Centred, or with `keys: split` the
/// word at the left and the picture, a little smaller, at the right.
#[allow(clippy::too_many_arguments)]
pub fn large_key(cv: &mut Canvas, f: &Typography, (x, y, w, h): (f32, f32, f32, f32), word: &str, glyph: &str, tone: Tone, pressed: bool) {
    key(cv, f, x, y, w, h, "", None, tone, pressed);
    let ink = key_tones(tone, pressed).1;
    let look = look();
    let style = Style { tracking_em: t().title.tracking_em, ..look.key_text() };
    let (side, gap, pad) = (size::ICON_LG, space::S8, space::S24);
    let top = y + (h - style.line) / 2.0;
    if look.is("keys", "split") {
        let small = side * look.key_icon_scale;
        f.label(cv, style, word, x + pad, top, ink);
        icon(cv, glyph, x + w - pad - side + (side - small) / 2.0, y + (h - small) / 2.0, small, ink);
    } else {
        let left = x + (w - side - gap - f.width(style, word)) / 2.0;
        icon(cv, glyph, left, y + (h - side) / 2.0, side, ink);
        f.label(cv, style, word, left + side + gap, top, ink);
    }
}

// ---------------------------------------------------------------- the bar that hands a search to the agent (os.offer)

/// A dot of the build picture is as large as it is surrounded: by none, one … four lit
/// neighbours (`soft` in src/components/dots.js).
const SOFT: [f32; 5] = [0.5, 0.64, 0.8, 0.96, 1.1];

/// The build picture, playing: the film on nine dots, every dot as large as it is surrounded.
/// The shared pictures have no such dot, so the round shapes are drawn here; any other shape
/// of dot is left to the shared picture.
fn build_picture(cv: &mut Canvas, frame: usize, x: f32, y: f32, side: f32, color: Color) {
    let share = match look().settings.get("dots") {
        "round" => art::DOT_ROUND,
        "bold" => art::DOT_BOLD,
        "fine" => art::DOT_FINE,
        _ => 0.0,
    };
    let Some((_, frames)) = art::small_film("build").filter(|_| share > 0.0) else {
        picture(cv, "build", frame, x, y, side, (Hold::Grid, Hold::Grid), color, None);
        return;
    };
    let rows = &frames[frame % frames.len()];
    let lit = |cx: i32, cy: i32| (0..9).contains(&cx) && (0..9).contains(&cy) && rows[cy as usize] >> cx & 1 == 1;
    let pitch = side / 9.0;
    for cy in 0..9 {
        for cx in 0..9 {
            if !lit(cx, cy) {
                continue;
            }
            let near = [(-1, 0), (1, 0), (0, -1), (0, 1)].iter().filter(|(dx, dy)| lit(cx + dx, cy + dy)).count();
            let r = share * pitch / 2.0 * SOFT[near];
            cv.circle((x + (cx as f32 + 0.5) * pitch) * SCALE, (y + (cy as f32 + 0.5) * pitch) * SCALE, r * SCALE, color);
        }
    }
}

/// How high the bar is: the look's large control (64; 52 when compact).
pub fn offer_height() -> f32 {
    look().control_lg
}

/// The frame of the build film `elapsed_ms` after the bar appeared (`fp-dots playing`): frame 0
/// first, then 1 … n − 1 looped at the film's 12 a second.
pub fn offer_frame(elapsed_ms: f64) -> usize {
    let Some((fps, frames)) = art::small_film("build") else { return 0 };
    let n = frames.len();
    if n < 2 || elapsed_ms < 0.0 {
        return 0;
    }
    let i = (elapsed_ms * fps / 1000.0) as usize;
    if i == 0 {
        0
    } else {
        1 + (i - 1) % (n - 1)
    }
}

/// What a search that found nothing offers instead (os.offer in os/shell.js, .os-offer in
/// os/os.css), in every application: one bar that hands the words to the agent, the whole of
/// it the key. At the left the build picture playing, then the verb in ink-2 and the words in
/// quotation marks in ink-1, at the right a key-well key with the arrow. `in_tray`: set into a
/// box (Maps' tray), the bar is key-well and its key key. `pressed`: the small key takes
/// recess; the bar does not move.
#[allow(clippy::too_many_arguments)]
pub fn offer(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, verb: &str, words: &str, frame: usize, in_tray: bool, pressed: bool) {
    let bx = b();
    let h = offer_height();
    let (square, gap, side) = (space::S40, space::S12, size::ICON_LG);
    plate(cv, bounds(x, y, w, h), if in_tray { bx.key_well } else { bx.key });
    build_picture(cv, frame, x + gap + (square - side) / 2.0, y + (h - side) / 2.0, side, bx.ink_1);
    let heading = t().heading;
    let (text_x, room, top) = (x + gap + square + gap, w - 2.0 * (gap + square + gap), y + (h - heading.line) / 2.0);
    f.label(cv, heading, verb, text_x, top, bx.ink_2);
    let lead = f.width(heading, &format!("{verb} "));
    f.label(cv, heading, &f.fit(heading, &format!("\u{201c}{words}\u{201d}"), room - lead), text_x + lead, top, bx.ink_1);
    let (kx, ky) = (x + w - gap - square, y + (h - square) / 2.0);
    plate(cv, bounds(kx, ky, square, square), if pressed { sunk() } else if in_tray { bx.key } else { bx.key_well });
    let glyph = size::ICON_SM;
    icon(cv, "arrow-right", kx + (square - glyph) / 2.0, ky + (square - glyph) / 2.0, glyph, bx.ink_1);
}

/// The whole bar is its key.
pub fn offer_hit(x: f32, y: f32, bar_x: f32, bar_y: f32, w: f32) -> bool {
    x >= bar_x && x < bar_x + w && y >= bar_y && y < bar_y + offer_height()
}

/// The bar's film: started when the bar appears, and again whenever its words change (the
/// reference draws the bar anew on every input; fp-dots then starts at frame 0).
#[derive(Default, Debug)]
pub struct OfferClock(Option<(std::time::Instant, String)>);

impl OfferClock {
    /// `Some(words)` while the bar is shown, `None` when it is not. True while it plays.
    pub fn track(&mut self, words: Option<&str>) -> bool {
        self.0 = match (words, self.0.take()) {
            (Some(w), Some((at, old))) if old == w => Some((at, old)),
            (Some(w), _) => Some((std::time::Instant::now(), w.to_string())),
            (None, _) => None,
        };
        self.0.is_some()
    }

    pub fn frame(&self) -> usize {
        self.0.as_ref().map_or(0, |(at, _)| offer_frame(offer_held().unwrap_or_else(|| at.elapsed().as_secs_f64() * 1000.0)))
    }

    /// The film is shown and moves (it needs a frame now and then).
    pub fn playing(&self) -> bool {
        self.0.is_some() && offer_held().is_none()
    }
}

/// For the pictures of the reference's scenes on the Mac: the film held at one moment
/// (`VIOLET_OFFER_HOLD_MS`), so that the same frame is drawn every time and nothing moves.
#[cfg(target_os = "macos")]
fn offer_held() -> Option<f64> {
    static HELD: std::sync::OnceLock<Option<f64>> = std::sync::OnceLock::new();
    *HELD.get_or_init(|| std::env::var("VIOLET_OFFER_HOLD_MS").ok().and_then(|v| v.parse().ok()))
}

#[cfg(not(target_os = "macos"))]
fn offer_held() -> Option<f64> {
    None
}

// ---------------------------------------------------------------- how much (fp-slider, bar)

/// The icon of a slider that follows its value (HANDOFF 4.4).
pub fn following(name: &'static str, share: f32) -> &'static str {
    let forms: &[&str] = match name {
        "sun" => &["moon", "sun-dim", "sun-half", "sun"],
        "volume" => &["volume-off", "volume-low", "volume"],
        _ => return name,
    };
    if share <= 0.0 {
        return forms[0];
    }
    let n = forms.len();
    forms[(1 + (share * (n as f32 - 1.0) - 0.000001).floor() as usize).min(n - 1)]
}

/// A bar that fills from the left: the value at the left, the icon at the right.
#[allow(clippy::too_many_arguments)]
pub fn slider(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, share: f32, value: &str, unit: &str, glyph: &'static str) {
    let bx = b();
    let h = size::CONTROL_LG;
    let frame = bounds(x, y, w, h);
    super::tile(cv, frame, bx.key);
    let clip = cv.clip();
    cv.set_clip(clip.intersect(Rect::new(frame.x0, frame.y0, px(x + w * share.clamp(0.0, 1.0)), frame.y1)));
    super::tile(cv, frame, bx.level);
    cv.set_clip(clip);
    let top = y + (h - t().readout_sm.line) / 2.0;
    f.label(cv, t().readout_sm, value, x + layout::PAD, top, bx.ink_1);
    // the unit shares the figure's baseline
    let unit_top = top + (t().readout_sm.line - t().micro.line) / 2.0 + (t().readout_sm.size - t().micro.size) * 0.36;
    f.label(cv, t().micro, unit, x + layout::PAD + f.width(t().readout_sm, value) + space::S2, unit_top, bx.ink_1);
    icon(cv, following(glyph, share), x + w - layout::PAD_LG - size::ICON_MD, y + (h - size::ICON_MD) / 2.0, size::ICON_MD, bx.ink_1);
}

// ---------------------------------------------------------------- small things

/// A status dot.
pub fn lamp(cv: &mut Canvas, cx: f32, cy: f32, side: f32, tone: Color) {
    cv.circle(cx * SCALE, cy * SCALE, side / 2.0 * SCALE, tone);
}

#[cfg(test)]
mod tests {

    #[test]
    fn the_offer_film_shows_its_rest_pose_first_then_loops_past_it() {
        // 49 frames at 12 a second: frame 0 first, then 1 … 48 and round again, never 0
        assert_eq!(offer_frame(0.0), 0);
        assert_eq!(offer_frame(84.0), 1);
        assert_eq!(offer_frame(4001.0), 48);
        assert_eq!(offer_frame(4085.0), 1);
        assert!((84..8000).all(|ms| (1..49).contains(&offer_frame(ms as f64))));
    }

    #[test]
    fn the_offer_clock_starts_again_when_the_words_change() {
        let mut c = OfferClock::default();
        assert!(!c.playing());
        assert!(c.track(Some("tides")));
        let first = c.0.as_ref().unwrap().0;
        std::thread::sleep(std::time::Duration::from_millis(2));
        c.track(Some("tides"));
        assert_eq!(c.0.as_ref().unwrap().0, first, "the same words: the film goes on");
        c.track(Some("tide"));
        assert!(c.0.as_ref().unwrap().0 > first, "other words: it starts again");
        assert!(!c.track(None) && !c.playing());
    }

    use super::*;
    use crate::faceplate::look::{settings_from, wear};

    #[test]
    fn a_notice_measures_as_the_reference_and_takes_the_tone_of_a_pressed_box() {
        crate::faceplate::look::wear(crate::faceplate::look::settings_from(&[]));
        let f = Typography::load();
        // handoff/screens/notice.json at 0.19: the plate 184 wide, the key 59.13 wide and 4 in
        let ((x, _, w, h), key) = notice_frames(&f, "Note deleted", "", Some("Undo"), NOTICE_TOP);
        let (kx, ky, kw, kh) = key.unwrap();
        assert!((w - 184.0).abs() <= 1.0 && (x - 88.0).abs() <= 0.5 && h == 40.0, "{x} {w}");
        assert!((kw - 59.13).abs() < 0.3 && (kx - 207.75).abs() < 1.0 && kh == 32.0, "{kx} {kw}");
        assert_eq!(ky - NOTICE_TOP, 4.0);
        assert_eq!(raised(), b().key_pressed);
        crate::faceplate::look::wear(crate::faceplate::look::settings_from(&[("ground", "850"), ("box", "700")]));
        assert_eq!(raised(), crate::mix(g().chassis, b().key, 0.42));
        crate::faceplate::look::wear(crate::faceplate::look::settings_from(&[]));
    }

    #[test]
    fn the_head_is_title_8_field_16_as_the_reference_measures_it() {
        wear(settings_from(&[]));
        // handoff/screens/settings.json at f0176a7: the field at 98, the first plate at 162
        assert_eq!(head_follows(false), 98.0);
        assert_eq!(head_foot(false, size::CONTROL_MD), 162.0);
        // with nothing after the title, 16 under it (a page's head)
        assert_eq!(head_foot(true, 0.0), title_top(true) + t().readout_md.line + layout::STACK_MD);
    }

    #[test]
    fn a_group_label_is_a_caption_8_over_its_group() {
        wear(settings_from(&[]));
        let f = Typography::load();
        // handoff/screens/icons.json at f0176a7: "Applications" at 162, 16 high, its group at 186
        let mut cv = Canvas::new(720, 400);
        assert_eq!(group_label(&mut cv, &f, "Applications", layout::MARGIN, 162.0, FULL), 186.0);
        assert_eq!(GROUP_GAP, 24.0);
    }

    #[test]
    fn the_search_field_is_a_shade_off_the_boxes() {
        // the light default: stone 50 where a box is #F3F2ED; the dark: stone 850 where a box is 800
        wear(settings_from(&[]));
        assert_eq!(field_tone(), b().key_pressed);
        assert_ne!(field_tone(), b().key);
        wear(settings_from(&[("appearance", "dark")]));
        assert_eq!(field_tone(), b().key_well);
        assert_ne!(field_tone(), b().key);
        wear(settings_from(&[]));
    }

    /// Settings' first page scrolled by 44 (handoff/screens/settings-scrolled at f0176a7), drawn
    /// with the shared parts into `VIOLET_DRAW_TO` (720 × 1600, 0xAARRGGBB, little-endian), in
    /// the look `VIOLET_DRAW_LOOK` (`dark` or `elfenbein`; the reference's when unset).
    #[test]
    #[ignore]
    fn draw_a_scrolled_window() {
        let Ok(out) = std::env::var("VIOLET_DRAW_TO") else { return };
        let pairs: &[(&str, &str)] = match std::env::var("VIOLET_DRAW_LOOK").as_deref() {
            Ok("dark") => &[("appearance", "dark"), ("ground", "950"), ("box", "900")],
            Ok("elfenbein") => &[("ground", "100"), ("box", "0")],
            _ => &[],
        };
        wear(settings_from(pairs));
        let f = Typography::load();
        let mut cv = Canvas::new(720, 1600);
        ground(&mut cv);
        let foot = head_search(&mut cv, &f, "Settings", false, "Search settings", "", false);
        let scroll = 44.0;
        let bottom = H - HANDSET.safe_bottom;
        let clip = cv.clip();
        cv.set_clip(clip.intersect(bounds(layout::MARGIN, foot, FULL, bottom - foot)));
        let groups: [&[Row]; 3] = [
            &[Row::new("Wi-Fi").icon("wifi").value("Studio").trail(Trail::Chevron), Row::new("Bluetooth").icon("bluetooth").value("Braun LE 1").trail(Trail::Chevron), Row::new("Hotspot").icon("hotspot").value("Off").trail(Trail::Chevron), Row::new("Flight mode").icon("flight").trail(Trail::Switch(0.0))],
            &[Row::new("Agent").icon("agent").value("On").trail(Trail::Chevron), Row::new("Applications").icon("apps").value("8").trail(Trail::Chevron)],
            &[Row::new("Look").icon("look").value("Faceplate").trail(Trail::Chevron), Row::new("Display").icon("sun").trail(Trail::Chevron), Row::new("Sound").icon("volume").trail(Trail::Chevron), Row::new("Touch").icon("touch").trail(Trail::Chevron), Row::new("Privacy").icon("lock").trail(Trail::Chevron)],
        ];
        let mut y = foot - scroll;
        for rows in groups {
            let tops = list(&mut cv, &f, layout::MARGIN, y, FULL, rows, None);
            y = tops[tops.len() - 1] + GROUP_GAP;
        }
        cv.set_clip(clip);
        scroll_window(&mut cv, layout::MARGIN, foot, FULL, bottom - foot, scroll);
        let bytes: Vec<u8> = cv.px.iter().flat_map(|p| p.to_le_bytes()).collect();
        std::fs::write(out, bytes).unwrap();
        wear(settings_from(&[]));
    }

    #[test]
    #[ignore]
    fn print_the_field_tone_of_chosen_colours() {
        // os/colours.js: key-field is the pressed step under light boxes, the well's under dark
        for pairs in [&[("ground", "100"), ("box", "0")][..], &[("appearance", "dark"), ("ground", "950"), ("box", "900")][..], &[("ground", "800"), ("box", "700")][..], &[("ground", "300"), ("box", "100")][..], &[("ground", "600"), ("box", "400")][..], &[("ground", "850"), ("box", "100")][..]] {
            wear(settings_from(pairs));
            let bx = b();
            println!("{pairs:?}: key {:08x} pressed {:08x} well {:08x} key_field {:08x}", bx.key, bx.key_pressed, bx.key_well, bx.key_field);
        }
        wear(settings_from(&[]));
    }

    #[test]
    fn the_four_cuts_of_the_switch_measure_as_the_handoff_says() {
        // ink 52 × 28 · tight 50 × 28 · slim 48 × 24 · soft 48 × 28 (HANDOFF 5.6)
        for (cut, size) in [("ink", (52.0, 28.0)), ("tight", (50.0, 28.0)), ("slim", (48.0, 24.0)), ("soft", (48.0, 28.0))] {
            wear(settings_from(&[("switchStyle", cut)]));
            assert_eq!(switch_size(), size, "{cut}");
        }
        wear(settings_from(&[]));
    }

    #[test]
    fn an_icon_follows_its_value() {
        assert_eq!(following("sun", 0.0), "moon");
        assert_eq!(following("sun", 0.2), "sun-dim");
        assert_eq!(following("sun", 0.66), "sun-half");
        assert_eq!(following("sun", 1.0), "sun");
        assert_eq!(following("volume", 0.5), "volume-low");
        assert_eq!(following("volume", 0.51), "volume");
    }

    #[test]
    fn a_touch_finds_its_segment() {
        assert_eq!(segment_at(20.0, 12.0, 336.0, 5), 0);
        assert_eq!(segment_at(340.0, 12.0, 336.0, 5), 4);
        assert_eq!(segment_at(181.0, 12.0, 336.0, 2), 1);
    }
}
