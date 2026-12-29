//! (8 Dec) Settings in Studio, the design system the owner chose for the whole phone (faceplate
//! os/apps/settings.js with os/looks.css `[data-form="studio"]`, docs/studio.md): every list is
//! rows of tiles a seam apart, 64 high and 86 with a second line (9 Dec: one rule for every page;
//! every line of words one line, cut with "…"), the words 26 in, a group's name, a note and the
//! name of a bar or a choice 28 in and 12 above it, a page's
//! name 17 and centred, the back key a grey key of 44, the choices the places' container, the
//! bars thick with a thin figure, and on the first page the dark key "Add a setting" with the
//! agent's ring, what scrolls fading out over its last 40 above it. Measured on the design's
//! pictures (handoff/screens/owner-settings, and the pages as the design draws them).
use violet::faceplate::{
    self as fp,
    parts::{self, Row, Trail},
    studio as st, Typography,
};
use violet::{Canvas, Color};

#[cfg(test)]
#[path = "../../../tests/live_appearance.rs"]
mod live_appearance;

#[test]
fn live_appearance_settings_look() {
    let _held = fp::look::hold_worn();
    let st = crate::pages::Status::default();
    let fonts = violet::Fonts::faceplate();
    let typography = Typography::load();
    let sizes = fp::look::OPTIONS.iter().find(|(key, _)| *key == "typeScale").unwrap().1;
    let mut classic = crate::faceplate::Menu::new();
    classic.open("look");
    let mut studio = crate::faceplate::Menu::new();
    studio.open("type");
    live_appearance::verify("settings", |cv| {
        // Each label must fit its own segment, including the largest size in Studio.
        let cell = (W - 8.0) / sizes.len() as f32;
        assert!(sizes.iter().all(|name| typography.width(fp::t().label, name) <= cell));
        let menu = if on() { &mut studio } else { &mut classic };
        menu.draw(cv, &st, &fonts);
    });
}

/// The rows' column: 12 in from the screen's edges, 336 wide.
pub const X: f32 = 12.0;
pub const W: f32 = 336.0;
/// A row's words (and its icon) stand 26 in from its edges (`--fp-row-pad-x`).
pub const IN: f32 = 26.0;
/// (9 Dec, the owner: "the containers don't follow consistent padding") A row is 64 high, 86 with
/// its second line (faceplate os/looks.css: `fp-row[caption]` 86): every row of every page, a row
/// of a choice too (no small rows in Studio).
pub const ROW: f32 = 64.0;
pub const ROW_TWO: f32 = 86.0;
/// A group's name: 28 in, 12 above it, 8 over its rows (`--fp-list-label-in`, `-top`).
pub const LABEL_IN: f32 = 28.0;
const LABEL_TOP: f32 = 12.0;
const LABEL_GAP: f32 = 8.0;
pub const LINE: f32 = 20.0;
const ICON: f32 = 24.0;
const CHEVRON: f32 = 16.0;
const CHECK: f32 = 20.0;
/// A value stands 12 before what ends its row (or 12 before the words' edge).
const VALUE_GAP: f32 = 12.0;
/// The soft switch (fp-switch data-style="soft"): a slot 48 × 28, a knob 20, 4 of air.
pub const SWITCH: (f32, f32) = (48.0, 28.0);
const SLOT_OFF: Color = 0xFFD4D4D4;
const SLOT_ON: Color = 0xFF1C1C1C;
/// The places' container for a choice of a few (`fp-segmented` in Studio): 56 high.
pub const SEG_H: f32 = 56.0;
/// A bar (fp-slider in Studio): 64 high, its fill the level grey with a corner of 12.
pub const BAR_H: f32 = 64.0;
const LEVEL: Color = 0xFFA6A6A6;
/// The name of a page: its line's top, on the first page and on a page of its own.
const NAME_ROOT: f32 = 60.0;
const NAME_PAGE: f32 = 92.0;
/// The search field of the first page.
pub const SEARCH_Y: f32 = 122.0;
/// Where what scrolls begins: 24 under the search field, 32 under a page's name.
pub const ROOT_TOP: f32 = 198.0;
pub const PAGE_TOP: f32 = 146.0;
/// The back key: 44, a key's corner, 12 in and 38 down.
const BACK: (f32, f32, f32) = (12.0, 38.0, 44.0);
/// The key at the foot: 63 high, 19 corner, black.
pub const KEY_H: f32 = 63.0;
/// The window's foot stands 4 above the key (what scrolls runs on under it: fp::studio::foot_edge).
pub const FADE_GAP: f32 = 4.0;
/// A page without a key at its foot: its window ends 16 above the bottom edge.
pub const PAGE_FOOT: f32 = 16.0;
const RING: f32 = 28.0;

pub fn on() -> bool {
    st::on()
}

/// The gap between tiles (Settings › Design › Spacing › Gap between tiles, everywhere).
pub fn seam() -> f32 {
    st::gap()
}

fn ink() -> Color {
    fp::b().ink_1
}

fn ink_2() -> Color {
    fp::b().ink_2
}

/// Where a row's text ends, for wrapping its caption: what its icon, value and trail leave.
fn text_width(f: &Typography, row: &Row) -> f32 {
    let mut w = W - 2.0 * IN;
    if row.icon.is_some() {
        w -= ICON + 12.0;
    }
    if let Some(v) = &row.value {
        w -= f.width(fp::t().label, v).min(W / 2.0) + VALUE_GAP;
    }
    w - trail_width(row.trail) - if row.trail == Trail::None { 0.0 } else { VALUE_GAP }
}

fn trail_width(trail: Trail) -> f32 {
    match trail {
        Trail::None => 0.0,
        Trail::Chevron => CHEVRON,
        Trail::Check(_) => CHECK,
        Trail::Switch(_) => SWITCH.0,
    }
}

/// A row's second line: one line, cut with "…" at the room its row leaves it (never wrapped).
fn caption_lines(f: &Typography, row: &Row) -> Vec<String> {
    row.caption.as_ref().filter(|c| !c.trim().is_empty()).map(|c| vec![parts::one_line_text(f, fp::t().caption, c, text_width(f, row))]).unwrap_or_default()
}

pub fn row_height(_f: &Typography, row: &Row) -> f32 {
    if row.caption.as_ref().is_some_and(|c| !c.trim().is_empty()) { ROW_TWO } else { ROW }
}

/// The room a group's name takes over its rows.
pub fn label_height() -> f32 {
    LABEL_TOP + LINE + LABEL_GAP
}

/// A list of rows, each its own tile a seam apart, its name over it when it has one.
pub fn list_height(f: &Typography, label: bool, rows: &[Row]) -> f32 {
    let n = rows.len() as f32;
    (if label { label_height() } else { 0.0 }) + rows.iter().map(|r| row_height(f, r)).sum::<f32>() + seam() * (n - 1.0).max(0.0)
}

/// Draw a list at `y`: its name, its rows. Returns the top of each row and the foot of the
/// last; `pressed` is the row under the finger.
pub fn list(cv: &mut Canvas, f: &Typography, y: f32, label: Option<&str>, rows: &[Row], pressed: Option<usize>) -> Vec<f32> {
    list_toned(cv, f, y, label, rows, |i| if pressed == Some(i) { 1.0 } else { 0.0 })
}

/// The same with each row's press as it stands (9 Dec, item 38: `tone(i)` how much of its
/// pressed grey row `i` shows: all at once under the finger, fading back once let go).
pub fn list_toned(cv: &mut Canvas, f: &Typography, y: f32, label: Option<&str>, rows: &[Row], tone: impl Fn(usize) -> f32) -> Vec<f32> {
    if let Some(label) = label {
        st::words(cv, f, label, X + LABEL_IN, y + LABEL_TOP, W - 2.0 * LABEL_IN, ink_2());
    }
    let tops = row_tops(f, y, label.is_some(), rows);
    for (i, r) in rows.iter().enumerate() {
        row(cv, f, tops[i], r, tone(i));
    }
    tops
}

/// The top of each row of a list at `y` (as `list` places them) and the foot of the last.
pub fn row_tops(f: &Typography, y: f32, label: bool, rows: &[Row]) -> Vec<f32> {
    let mut top = y + if label { label_height() } else { 0.0 };
    let mut tops = Vec::with_capacity(rows.len() + 1);
    for (i, r) in rows.iter().enumerate() {
        if i > 0 {
            top += seam();
        }
        tops.push(top);
        top += row_height(f, r);
    }
    tops.push(top);
    tops
}

/// One row: a tile, its icon and words 26 in, its caption under its name, its value and what
/// ends it (a chevron, a check, the soft switch) at its right. Returns its height.
pub fn row(cv: &mut Canvas, f: &Typography, y: f32, r: &Row, pressed: impl Into<f32>) -> f32 {
    let h = row_height(f, r);
    st::tile(cv, X, y, W, h, st::pressed_fill(fp::b().key, st::PRESSED, pressed));
    let (first, second) = if r.disabled { (fp::b().ink_4, fp::b().ink_4) } else { (ink(), ink_2()) };
    let mut left = X + IN;
    if let Some(name) = r.icon {
        fp::icon(cv, name, left, y + (h - ICON) / 2.0, ICON, first);
        left += ICON + 12.0;
    }
    let lines = caption_lines(f, r);
    let top = y + ((h - LINE * (1 + lines.len()) as f32) / 2.0).round();
    let style = fp::t().label;
    let right = X + W - IN;
    match r.trail {
        Trail::None => {}
        Trail::Chevron => fp::icon(cv, "chevron-right", right - CHEVRON, y + (h - CHEVRON) / 2.0, CHEVRON, second),
        Trail::Check(shown) => {
            if shown {
                fp::icon(cv, "check", right - CHECK, y + (h - CHECK) / 2.0, CHECK, first);
            }
        }
        Trail::Switch(on) => switch(cv, right - SWITCH.0, y + (h - SWITCH.1) / 2.0, on, r.held),
    }
    let right = right - trail_width(r.trail) - VALUE_GAP;
    let mut room = right - left;
    if let Some(value) = &r.value {
        // a value never runs into the name: it gives way first, down to a quarter of the row
        let v = f.fit(style, value, (room - f.width(style, &r.label) - VALUE_GAP).max(W / 4.0));
        let vw = f.width(style, &v);
        f.label(cv, style, &v, right - vw, top, second);
        room -= vw + VALUE_GAP;
    }
    parts::clip(cv, f, style, &r.label, left, top, room, first);
    for (i, line) in lines.iter().enumerate() {
        f.label(cv, fp::t().caption, line, left, top + LINE * (i + 1) as f32, second);
    }
    h
}

/// The soft switch: a round slot, grey when off and black when on (`on` runs from 0 to 1 with
/// the knob), a round light knob of 20 in it. Held (`held` 0 to 1, on the spring `press`) the
/// knob widens toward its travel into a capsule, its far end where it will be, and takes the
/// pressed tone (switch.js, press.stretch).
pub fn switch(cv: &mut Canvas, x: f32, y: f32, on: f32, held: f32) {
    let on = on.clamp(0.0, 1.0);
    let s = fp::SCALE;
    let slot = st::rect(x, y, SWITCH.0, SWITCH.1);
    cv.round_rect(slot, SWITCH.1 / 2.0 * s, SLOT_OFF);
    if on > 0.0 {
        cv.round_rect_alpha(slot, SWITCH.1 / 2.0 * s, SLOT_ON, on);
    }
    let fill = if held > 0.5 { st::PRESSED } else { fp::b().key };
    let grow = parts::knob_stretch(held, 20.0);
    if grow < 0.05 {
        cv.circle((x + 14.0 + 20.0 * on) * s, (y + 14.0) * s, 10.0 * s, fill);
    } else {
        cv.round_rect(st::rect(x + 4.0 + (20.0 - grow) * on, y + 4.0, 20.0 + grow, 20.0), 10.0 * s, fill);
    }
}

/// A choice of a few as the places' container: #F0F0F0, 56 high, the chosen one a white tile
/// 4 in (corner 19), its word in ink, the others in the second ink. `at` is where the white
/// tile stands (it glides).
#[allow(clippy::too_many_arguments)]
pub fn seg(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, options: &[&str], at: f32, chosen: usize) {
    st::tile(cv, x, y, w, SEG_H, fp::b().key);
    let cell = (w - 8.0) / options.len().max(1) as f32;
    cv.round_rect(st::rect(x + 4.0 + cell * at, y + 4.0, cell, SEG_H - 8.0), st::KEY_RADIUS * fp::SCALE, st::GROUND);
    for (i, o) in options.iter().enumerate() {
        let left = x + 4.0 + cell * i as f32;
        f.label_mid(cv, fp::t().label, o, left, left + cell, y + (SEG_H - LINE) / 2.0, if i == chosen { ink() } else { ink_2() });
    }
}

pub fn seg_at(x: f32, left: f32, w: f32, count: usize) -> usize {
    (((x - left - 4.0) / ((w - 8.0) / count.max(1) as f32)).floor().max(0.0) as usize).min(count.saturating_sub(1))
}

/// A bar: a tile 64 high, the share filled in the level grey (its right end round by 12),
/// the figure thin 26 in with its unit after it, a picture 26 from the right when it has one.
#[allow(clippy::too_many_arguments)]
pub fn bar(cv: &mut Canvas, f: &Typography, x: f32, y: f32, w: f32, share: f32, value: &str, unit: &str, glyph: Option<&'static str>) {
    let s = fp::SCALE;
    st::tile(cv, x, y, w, BAR_H, fp::b().key);
    let fill = (w * share.clamp(0.0, 1.0)).round();
    if fill > 0.0 {
        let clip = cv.clip();
        // the left end is the bar's own corner, the right end the inner corner (12)
        let r = st::ROW_RADIUS;
        cv.set_clip(clip.intersect(st::rect(x, y, fill.min(r), BAR_H)));
        cv.round_rect(st::rect(x, y, fill.max(2.0 * r), BAR_H), r * s, LEVEL);
        if fill > r {
            cv.set_clip(clip.intersect(st::rect(x + r, y, fill - r, BAR_H)));
            cv.round_rect(st::rect(x, y, fill, BAR_H), 12.0 * s, LEVEL);
        }
        cv.set_clip(clip);
    }
    let big = fp::t().readout_sm;
    let top = y + (BAR_H - big.line) / 2.0;
    // (9 Dec) the figure and the picture 26 in, as a row's words (faceplate os/looks.css: fp-slider's pads 26)
    f.label(cv, big, value, x + IN, top, ink());
    let micro = fp::t().micro;
    let unit_top = top + (big.line - micro.line) / 2.0 + (big.size - micro.size) * 0.36;
    f.label(cv, micro, unit, x + IN + f.width(big, value) + 2.0, unit_top, ink());
    if let Some(g) = glyph {
        fp::icon(cv, g, x + w - IN - ICON, y + (BAR_H - ICON) / 2.0, ICON, ink());
    }
}

/// The head of the first page, scrolled `dy` (os/studio.js `head`): its name, its search field.
pub fn root_head(cv: &mut Canvas, f: &Typography, text: &str, caret: bool, dy: f32) {
    page_name(cv, f, "Settings", NAME_ROOT + dy);
    search(cv, f, text, caret, dy);
}

/// The name of a page, 17, centred.
pub fn name(cv: &mut Canvas, f: &Typography, text: &str, root: bool) {
    page_name(cv, f, text, if root { NAME_ROOT } else { NAME_PAGE });
}

// Studio's stock name and figure assume a white page. Settings also has
// dark grounds, where those same black glyphs would disappear.
fn page_name(cv: &mut Canvas, f: &Typography, text: &str, y: f32) {
    if fp::look().dark {
        f.label_mid(cv, fp::t().title, text, X, X + W, y, fp::g().ink_1);
    } else {
        st::name(cv, f, text, y);
    }
}

/// The back key: grey, 44, a key's corner, the chevron 16 in it; it goes down under the finger.
pub fn back(cv: &mut Canvas, pressed: bool, travel: f32) {
    let (x, y, side) = BACK;
    let t = travel;
    cv.round_rect(st::rect(x + t, y + t, side - 2.0 * t, side - 2.0 * t), (st::KEY_RADIUS - t) * fp::SCALE, if pressed { st::PRESSED } else { fp::b().key });
    fp::icon(cv, "chevron-left", x + (side - CHEVRON) / 2.0, y + (side - CHEVRON) / 2.0, CHEVRON, ink());
}

/// (9 Dec, night) The back key floating over the rows that run on under it: `over` (0 to 1, the
/// head edge's share) turns it white with a one-point ring of 8 % ink, as Music's (st::round_key_over).
pub fn back_over(cv: &mut Canvas, pressed: bool, travel: f32, over: f32) {
    let over = over.clamp(0.0, 1.0);
    if over <= 0.0 {
        return back(cv, pressed, travel);
    }
    let (x, y, side) = BACK;
    let t = travel;
    cv.round_rect(st::rect(x + t - 1.0, y + t - 1.0, side - 2.0 * t + 2.0, side - 2.0 * t + 2.0), (st::KEY_RADIUS - t + 1.0) * fp::SCALE, violet::mix(st::GROUND, violet::mix(st::GROUND, 0xFF000000, 0.08), over));
    let rest = violet::mix(fp::b().key, st::GROUND, over);
    cv.round_rect(st::rect(x + t, y + t, side - 2.0 * t, side - 2.0 * t), (st::KEY_RADIUS - t) * fp::SCALE, if pressed { st::PRESSED } else { rest });
    fp::icon(cv, "chevron-left", x + (side - CHEVRON) / 2.0, y + (side - CHEVRON) / 2.0, CHEVRON, ink());
}

pub fn back_hit(x: f32, y: f32) -> bool {
    let (bx, by, side) = BACK;
    x >= bx - 4.0 && x < bx + side + 16.0 && y >= by - 8.0 && y < by + side + 8.0
}

/// The search field of the first page (`fp-search` in Studio): the field's grey, 52 high, the
/// magnifier 18 in at half the ink (os/looks.css), the words 46 in in the second ink; the
/// caret while it is typed in, and the clear key, a grey disc with a white cross, while it holds
/// words.
pub fn search(cv: &mut Canvas, f: &Typography, text: &str, caret: bool, dy: f32) {
    let s = fp::SCALE;
    let (x, y, h) = (X, SEARCH_Y + dy, st::FIELD_H);
    cv.round_rect(st::rect(x, y, W, h), st::KEY_RADIUS * s, st::FIELD);
    // the magnifier: the design's 24-point drawing set at 18 (a ring of 6.5 at 10.5, a handle
    // from 15.5 to 20, a stroke of 1.8), black at half on the field
    let k = 18.0 / 24.0;
    let (ox, oy) = (x + 18.0, y + (h - 18.0) / 2.0);
    let mark = violet::mix(st::FIELD, 0xFF000000, 0.5);
    cv.ring((ox + 10.5 * k) * s, (oy + 10.5 * k) * s, 6.5 * k * s, 1.8 * k * s, mark);
    cv.line((ox + 15.5 * k) * s, (oy + 15.5 * k) * s, (ox + 20.0 * k) * s, (oy + 20.0 * k) * s, 1.8 * k * s, mark);
    let style = fp::t().label;
    // (the design's words stand a point under the middle of the field)
    let top = y + (h - LINE) / 2.0 + 1.0;
    let shown = if text.is_empty() { String::new() } else { f.fit(style, text, W - 46.0 - 52.0) };
    if text.is_empty() {
        f.label(cv, style, "Search settings", x + 46.0, top, ink_2());
    } else {
        f.label(cv, style, &shown, x + 46.0, top, ink());
        let (cx, cy) = (x + W - 30.0, y + h / 2.0);
        cv.circle(cx * s, cy * s, 11.0 * s, 0xFFB3B3B3);
        let d = 3.5;
        cv.line((cx - d) * s, (cy - d) * s, (cx + d) * s, (cy + d) * s, 1.6 * s, 0xFFFFFFFF);
        cv.line((cx - d) * s, (cy + d) * s, (cx + d) * s, (cy - d) * s, 1.6 * s, 0xFFFFFFFF);
    }
    if caret {
        let at = x + 46.0 + if shown.is_empty() { 0.0 } else { f.width(style, &shown) };
        cv.fill(st::rect(at, top - 1.0, 1.5, LINE + 2.0), ink());
    }
}

/// The bar that hands a search that found nothing to the agent (`os.offer` in Studio): a tile
/// 64 high, the agent's ring 18 in, "Add" and the words, the black round key with the arrow.
pub const OFFER_H: f32 = 64.0;

pub fn offer(cv: &mut Canvas, f: &Typography, y: f32, words: &str, pressed: bool) {
    let s = fp::SCALE;
    st::tile(cv, X, y, W, OFFER_H, if pressed { st::PRESSED } else { fp::b().key });
    fp::ring::draw(cv, X + 18.0 + 15.0, y + OFFER_H / 2.0, 30.0, fp::ring::Mode::Hand, 0.0, ink());
    let style = fp::t().label;
    let top = y + (OFFER_H - LINE) / 2.0;
    let left = X + 62.0;
    f.label(cv, style, "Add", left, top, ink_2());
    let at = left + f.width(style, "Add ");
    let quoted = format!("\u{201c}{words}\u{201d}");
    f.label(cv, style, &f.fit(style, &quoted, X + W - 10.0 - 44.0 - 14.0 - at), at, top, ink());
    let (cx, cy) = (X + W - 10.0 - 22.0, y + OFFER_H / 2.0);
    cv.circle(cx * s, cy * s, 22.0 * s, st::KEY);
    fp::icon(cv, "arrow-right", cx - 10.0, cy - 10.0, 20.0, st::ON_KEY);
}

/// A field on a page (About › Name): the field's grey, 52 high, what is typed 20 in in the
/// first ink, or what stands when it is left empty in the second; the caret while it is typed in.
pub const FIELD_H: f32 = st::FIELD_H;

pub fn field(cv: &mut Canvas, f: &Typography, y: f32, placeholder: &str, text: &str, caret: bool) {
    let (x, h) = (X, FIELD_H);
    cv.round_rect(st::rect(x, y, W, h), st::KEY_RADIUS * fp::SCALE, st::FIELD);
    let style = fp::t().label;
    // (the words stand a point under the middle of the field, as the search field's do)
    let top = y + (h - LINE) / 2.0 + 1.0;
    let shown = if text.is_empty() { String::new() } else { f.fit(style, text, W - 40.0) };
    if text.is_empty() {
        f.label(cv, style, placeholder, x + 20.0, top, ink_2());
    } else {
        f.label(cv, style, &shown, x + 20.0, top, ink());
    }
    if caret {
        let at = x + 20.0 + if shown.is_empty() { 0.0 } else { f.width(style, &shown) };
        cv.fill(st::rect(at, top - 1.0, 1.5, LINE + 2.0), ink());
    }
}

pub fn search_hit(y: f32) -> bool {
    (SEARCH_Y..SEARCH_Y + st::FIELD_H).contains(&y)
}

pub fn clear_hit(x: f32) -> bool {
    x >= X + W - 52.0
}

/// (9 Dec, os/looks.css `.st-cellfig`) A page's one figure (Mobile data, the connection test):
/// 24 above it, the figure thin and centred with its unit in the faint ink (64 high), 6, what it
/// counts in the soft ink (14/20), 32 under it.
pub const FIGURE_H: f32 = 24.0 + 64.0 + 6.0 + LINE + 32.0;

pub fn figure(cv: &mut Canvas, f: &Typography, y: f32, value: &str, unit: &str, say: &str) {
    let soft = if fp::look().dark {
        let style = fp::Style { tracking_em: -0.01, ..fp::t().readout_xl };
        let wide = f.width(style, value);
        let x = (X + (W - wide - f.width(style, unit)) / 2.0).round();
        f.label(cv, style, value, x, y + 24.0, fp::g().ink_1);
        f.label(cv, style, unit, x + wide, y + 24.0, fp::g().ink_2);
        fp::g().ink_2
    } else {
        st::figure(cv, f, value, unit, y + 24.0);
        st::SOFT
    };
    // (one line, cut with "…" at the column's width: never two)
    parts::one_line_mid(cv, f, st::text_style(), say, X + 12.0, X + W - 12.0, y + 24.0 + 64.0 + 6.0, soft);
}

/// (9 Dec) Words on the page, not in a tile (a note under a list, what a choice does): the caption
/// in the second ink, 28 in from the column's sides as a group's name, wrapped. Returns its height.
pub fn note(cv: &mut Canvas, f: &Typography, text: &str, y: f32) -> f32 {
    let style = parts::caption_style();
    let lines = parts::wrap(f, style, text, W - 2.0 * LABEL_IN);
    for (i, line) in lines.iter().enumerate() {
        f.label(cv, style, line, X + LABEL_IN, y + i as f32 * style.line, ink_2());
    }
    lines.len() as f32 * style.line
}

pub fn note_height(f: &Typography, text: &str) -> f32 {
    parts::wrap(f, parts::caption_style(), text, W - 2.0 * LABEL_IN).len() as f32 * parts::caption_style().line
}

/// (9 Dec) The name of a part that is not a list (a bar, a choice): where a list's name stands,
/// 12 under what is above it, 28 in; returns where the part itself begins (8 under the name).
pub fn part_name(cv: &mut Canvas, f: &Typography, text: &str, y: f32) -> f32 {
    st::words(cv, f, text, X + LABEL_IN, y + LABEL_TOP, W - 2.0 * LABEL_IN, ink_2());
    y + label_height()
}

/// A group nothing stands in: its name where a list's name stands, one soft line under it.
pub fn quiet(cv: &mut Canvas, f: &Typography, y: f32, label: &str, line: &str) {
    st::words(cv, f, label, X + LABEL_IN, y + LABEL_TOP, W - 2.0 * LABEL_IN, ink_2());
    st::words(cv, f, line, X + LABEL_IN, y + label_height(), W - 2.0 * LABEL_IN, st::FAINT);
}

/// The dark key at the foot, "Add a setting", the agent's ring before its word.
pub fn foot_key(cv: &mut Canvas, f: &Typography, y: f32, word: &str, pressed: impl Into<f32>, t: f64) {
    st::key(cv, f, X, y, W, KEY_H, word, true, pressed, RING, |cv, x, top, side, ink| {
        fp::ring::draw(cv, x + side / 2.0, top + side / 2.0, side, fp::ring::Mode::Hand, t, ink);
    });
}

/// (9 Dec, evening, items 40 and 8; faceplate 3b48da0 interactions.scrollEdge) the scroll edges of
/// a page scrolled `off` of `max`: the ground under the band or the pinned head where what scrolls
/// is first seen (`reach`), and over the last of what runs on under the key at the foot (`foot`: its
/// top), each only while something is under it.
pub fn edges(cv: &mut Canvas, reach: f32, foot: Option<f32>, off: f32, max: f32) {
    let (head, low) = st::edges(off, max);
    st::head_edge_at(cv, reach, head);
    if let Some(top) = foot {
        st::foot_edge(cv, top, low);
    }
}

// ------------------------------------------------ the pages drawn on their own (Wi-Fi, Bluetooth, Updates)

/// A page's head: in Studio the grey back key and the name centred, else the square key and
/// the large name.
pub fn head(cv: &mut Canvas, f: &Typography, title: &str, pressed: bool, travel: f32) {
    if on() {
        back(cv, pressed, travel);
        name(cv, f, &f.fit(fp::t().title, title, W - 2.0 * 56.0), false);
    } else {
        parts::back_moving(cv, pressed, travel);
        parts::title(cv, f, &f.fit(fp::t().readout_md, title, parts::FULL - fp::tokens::layout::INSET), true);
    }
}

/// A touch on a page's back key.
pub fn back_hit_any(x: f32, y: f32) -> bool {
    if on() {
        back_hit(x, y)
    } else {
        parts::back_hit(x, y)
    }
}

/// A list without a name: Studio's tiles, or Faceplate's plate. The top of each row and the
/// foot of the last (in Studio a seam stands between two rows: `row_span` gives a row's own
/// height).
pub fn list_any(cv: &mut Canvas, f: &Typography, x: f32, y: f32, rows: &[Row], pressed: Option<usize>) -> Vec<f32> {
    if on() {
        list(cv, f, y, None, rows, pressed)
    } else {
        parts::list(cv, f, x, y, parts::FULL, rows, pressed)
    }
}

pub fn list_height_any(f: &Typography, rows: &[Row]) -> f32 {
    if on() {
        list_height(f, false, rows)
    } else {
        parts::list_height(f, rows, parts::FULL)
    }
}

/// The height of row `i` of a list whose tops `list_any` gave.
pub fn row_span(tops: &[f32], i: usize) -> f32 {
    let h = tops[i + 1] - tops[i];
    if on() && i + 2 < tops.len() {
        h - seam()
    } else {
        h
    }
}

/// The height of one row as it is drawn.
pub fn row_height_any(f: &Typography, row: &Row) -> f32 {
    if on() {
        row_height(f, row)
    } else {
        row.height(f, parts::FULL)
    }
}

/// The distance from one row's top to the next one's in a list of rows of one height.
pub fn pitch(h: f32) -> f32 {
    if on() {
        h + seam()
    } else {
        h
    }
}

/// The name over a list, its line's top at `y` (in Studio 28 in, else the caption 12 in).
pub fn label_any(cv: &mut Canvas, f: &Typography, text: &str, x: f32, y: f32) {
    if on() {
        st::words(cv, f, text, X + LABEL_IN, y, W - 2.0 * LABEL_IN, ink_2());
    } else {
        parts::note(cv, f, text, x, y, parts::FULL);
    }
}

/// What stands above a list's name besides the gap between parts (Studio's 12).
pub fn label_top() -> f32 {
    if on() {
        LABEL_TOP
    } else {
        0.0
    }
}
