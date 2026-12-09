//! One of Home's tiles (`fp-app`): its box, its name, its lamp and its picture, laid out for
//! the columns and rows it takes. Home draws its tiles with it and the Arcade, whose tiles are
//! Home's own (Round 25), takes this file in with `#[path]`; so it uses nothing of either.
//! (The key a tile carries in edit mode is each one's own: Home's changes the size, the
//! Arcade's puts the game on Home.)
use violet::faceplate::{
    self as fp,
    tokens::{layout, size, space},
    Typography,
};
use violet::{Canvas, Color, Rect};

/// What a tile shows.
pub struct Face<'a> {
    /// its name, as it is printed
    pub label: &'a str,
    /// the name of its picture, and the frame of its film
    pub picture: &'a str,
    pub frame: usize,
    /// the picture moves with a sound
    pub live: Option<&'a fp::Live>,
    pub pressed: bool,
    /// the first tile in the black of a strong key (`tones: lead`)
    pub lead: bool,
    /// its application runs: a lamp at the top right
    pub running: bool,
    /// A recently installed app has an accent outline and label until it opens.
    pub new_install: bool,
    /// a row of the index layout: its name in `readout-sm`
    pub index: bool,
    /// the picture left out (a row's, while Home is edited: its key stands there)
    pub bare: bool,
}

/// The picture on a tile: 32 in a row, 48 on a tile, and on the full-width tile 48 or 64
/// by the setting `fullIcon`.
pub fn picture_side(width: usize, height: usize) -> f32 {
    if height == 1 {
        size::ICON_LG
    } else if width == 4 && fp::look().is("fullIcon", "large") {
        space::S64
    } else {
        space::S48
    }
}

/// How far in a tile's name and picture stand: Studio sets them 24 in (`--fp-pad-lg: 24px`).
pub fn pad() -> f32 {
    if fp::look().settings.studio() { 24.0 } else { layout::PAD_LG }
}

/// The fill and the print of a tile.
pub fn tones(lead: bool, pressed: bool) -> (Color, Color) {
    let boxes = &fp::look().boxes;
    match (lead, pressed) {
        (true, false) => (boxes.strong, boxes.on_strong),
        (true, true) => (boxes.strong_pressed, boxes.on_strong),
        (false, false) => (boxes.key, boxes.ink_2),
        (false, true) => (boxes.key_pressed, boxes.ink_1),
    }
}

/// Draw the tile whose box is `r`, laid out for `width` columns and `height` rows (a row of
/// one module or a tile of two), within `visible`. The box changes its real width and height
/// as it is given; the name and the picture stay in their corners.
#[allow(dead_code)]
pub fn draw(canvas: &mut Canvas, fonts: &Typography, r: Rect, dims: (usize, usize), face: &Face, visible: Rect) {
    draw_with(canvas, fonts, r, dims, face, visible, face.pressed)
}

/// `draw`, the box drawn in by the press's travel or not (`inset`): Home's pressed tile has
/// the pressed tones in its full box, and the whole of it is made smaller by the press spring
/// (home's press.rs), as the reference's `pressable` scales the whole key.
#[allow(dead_code)]
pub fn draw_with(canvas: &mut Canvas, fonts: &Typography, r: Rect, dims: (usize, usize), face: &Face, visible: Rect, inset: bool) {
    draw_tile(canvas, fonts, r, dims, face, visible, inset, false)
}

/// `draw_with` for a tile whose box at rest begins on an even device row (Home's grid: every
/// row of it does), its name held in its box whatever row the box is moved to: a scrolled
/// Home moves every tile by whole device pixels, its name with it (`rigid_label`).
#[allow(dead_code)]
pub fn draw_moved(canvas: &mut Canvas, fonts: &Typography, r: Rect, dims: (usize, usize), face: &Face, visible: Rect, inset: bool) {
    draw_tile(canvas, fonts, r, dims, face, visible, inset, true)
}

/// A name set in the box that begins on device row `box_top`, `top` (logical) being where the
/// line begins there. `Typography::label` sets a line on whole logical pixels, two device rows,
/// so a box moved by an odd number of rows had its name a row off where it stands in the box
/// at rest: Home scrolled by whole device pixels showed its names stepping against their
/// boxes, and the strip drawn as it scrolled tore a name drawn half before and half after
/// (diag-perf perf-3, the owner's "flickering pixel shift"). On an odd row the line is set
/// through a view of the canvas one row lower, as in the box one row higher (even), so it
/// lands with the box exactly as it stands in it at rest; the canvas's first row, which no
/// view one row lower reaches, through two rows of its own whose second is that row (a name
/// cut there was copied down with the rows as Home scrolled back, a torn line).
#[allow(clippy::too_many_arguments)]
pub fn rigid_label(canvas: &mut Canvas, fonts: &Typography, style: fp::Style, text: &str, x: f32, top: f32, box_top: i32, ink: Color) {
    if box_top.rem_euclid(2) == 0 || canvas.h < 2 {
        fonts.label(canvas, style, text, x, top, ink);
        return;
    }
    let (w, h, clip) = (canvas.w, canvas.h, canvas.clip());
    {
        // SAFETY: the view covers rows 1.. of `canvas`'s own pixels, which stay mapped while it
        // is borrowed here; nothing else touches `canvas` until the view is gone, and the view
        // owns nothing (it frees nothing when it goes).
        let mut view = unsafe { Canvas::from_raw(canvas.px.as_mut_ptr().add(w), w, h - 1) };
        view.set_clip(clip.offset(0, -1));
        fonts.label(&mut view, style, text, x, top - 0.5, ink);
    }
    if clip.y0 <= 0 && clip.y1 > 0 && !clip.is_empty() {
        let mut two = Canvas::new(w, 2);
        two.px[w..].copy_from_slice(&canvas.px[..w]);
        two.set_clip(Rect::new(clip.x0, 1, clip.x1, 2));
        fonts.label(&mut two, style, text, x, top + 0.5, ink);
        canvas.px[..w].copy_from_slice(&two.px[w..]);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_tile(canvas: &mut Canvas, fonts: &Typography, r: Rect, (width, height): (usize, usize), face: &Face, visible: Rect, inset: bool, rigid: bool) {
    let boxes = &fp::look().boxes;
    let (fill, ink) = tones(face.lead, face.pressed);
    canvas.set_clip(visible);
    let frame = if inset { r.inset(fp::px(fp::tokens::press::TRAVEL)) } else { r };
    if face.new_install {
        let stroke = fp::px(1.0);
        let radius = fp::look().corner.tile * fp::SCALE;
        fp::tile(canvas, frame, boxes.accent);
        canvas.round_rect(frame.inset(stroke), (radius - stroke as f32).max(0.0), fill);
    } else {
        fp::tile(canvas, frame, fill);
    }
    let x = r.x0 as f32 / fp::SCALE;
    let y = r.y0 as f32 / fp::SCALE;
    let w = r.width() as f32 / fp::SCALE;
    let h = r.height() as f32 / fp::SCALE;
    let bar = height == 1;
    let style = if face.index {
        fp::t().readout_sm
    } else if !bar && width == 4 {
        fp::t().title
    } else {
        fp::t().heading
    };
    let side = picture_side(width, height);
    // (8 Dec) Studio sets a tile's name and picture 24 in (`--fp-pad-lg: 24px`), and its picture half
    // way from the name's grey to the ink (faceplate os/looks.css, the owner: "slightly darker")
    let studio = fp::look().settings.studio();
    let pad = pad();
    let pic_ink = if studio && !face.lead { violet::canvas::mix(ink, boxes.ink_1, 0.5) } else { ink };
    // optical alignment: on a tile the picture meets the left and the bottom edge of
    // the padding box by what is lit in it; in a row the right edge and the middle
    // (9 Dec: in Studio a row's picture is centred on a device pixel, as the page centres it: 404.5
    // on Home, not 405)
    let middle = if studio { ((h - side) / 2.0 * fp::SCALE).round() / fp::SCALE } else { ((h - side) / 2.0).round() };
    let (pic_x, pic_y, hold) = if bar {
        (x + w - pad - side, y + middle, (fp::Hold::End, fp::Hold::Centre))
    } else {
        (x + pad, y + h - pad - side, (fp::Hold::Start, fp::Hold::End))
    };
    let label_top = if bar { y + (h - style.line) / 2.0 } else { y + pad };
    let edge = if bar { pic_x - layout::SEAM } else { x + w - pad };
    let badge_style = fp::t().caption;
    let label_x = x + pad;
    let label_edge = if face.new_install {
        edge - fonts.width(badge_style, "New") - space::S8
    } else {
        edge
    };
    let fitted;
    let label = if face.new_install {
        fitted = fonts.fit(style, face.label, (label_edge - label_x).max(0.));
        fitted.as_str()
    } else {
        face.label
    };
    let clip_edge = if face.new_install {
        fp::px(label_edge)
    } else if bar {
        fp::px(pic_x - layout::SEAM)
    } else {
        r.x1 - fp::px(pad)
    };
    canvas.set_clip(visible.intersect(Rect::new(r.x0, r.y0, clip_edge, r.y1)));
    if rigid {
        rigid_label(canvas, fonts, style.into(), label, label_x, label_top, r.y0, ink);
    } else {
        fonts.label(canvas, style, label, label_x, label_top, ink);
    }
    canvas.set_clip(visible);
    if face.new_install {
        let badge_x = edge - fonts.width(badge_style, "New");
        let badge_top = label_top + (style.line - badge_style.line) / 2.0;
        if rigid {
            rigid_label(canvas, fonts, badge_style.into(), "New", badge_x, badge_top, r.y0, boxes.accent);
        } else {
            fonts.label(canvas, badge_style, "New", badge_x, badge_top, boxes.accent);
        }
    } else if face.running && !bar && !fp::look().settings.studio() { // (9 Dec, the owner: "remove the dot that's on Home next to the apps": no lamp on a tile in Studio)
        let lamp = size::LAMP_MD / 2.0;
        canvas.circle(
            (x + w - layout::PAD_LG - lamp) * fp::SCALE,
            (y + layout::PAD_LG + layout::SEAM + lamp) * fp::SCALE,
            lamp * fp::SCALE,
            boxes.accent,
        );
    }
    if !face.bare {
        canvas.set_clip(visible.intersect(r));
        draw_picture(canvas, face.label, face.picture, face.frame, pic_x, pic_y, side, hold, pic_ink, face.live);
        canvas.set_clip(visible);
    }
}

/// Draw an application's picture: Faceplate's built-in/user-drawn artwork when present,
/// otherwise the Store's dot-matrix picture or a clean dot-matrix monogram so newly installed
/// apps never appear blank or panic.
#[allow(clippy::too_many_arguments)]
pub fn draw_picture(
    canvas: &mut Canvas,
    label: &str,
    name: &str,
    frame: usize,
    x: f32,
    y: f32,
    side: f32,
    hold: (fp::Hold, fp::Hold),
    color: Color,
    live: Option<&fp::Live>,
) {
    if has_faceplate_art(name, frame, side) {
        fp::picture(canvas, name, frame, x, y, side, hold, color, live);
        return;
    }
    let look = fp::look();
    let settings = &look.settings;
    let pixel = settings.is("iconTheme", "pixel");
    let join = match settings.get("join") {
        "chosen" => "",
        other => other,
    };
    let how = fp::Dots {
        shape: if pixel { "pixel" } else { settings.get("dots") },
        join: if pixel { "" } else { join },
        hold,
        live: if pixel { None } else { live },
        alpha: 1.0,
    };
    let (x, y) = (fp::snap(x), fp::snap(y));
    if let Some(rows16) = rule_picture(name) {
        if side <= size::ICON_LG {
            let small = fp::own_small(&rows16);
            fp::matrix(canvas, &small, 9, x, y, side, color, how);
        } else {
            let wide: Vec<u32> = rows16.iter().map(|&r| r as u32).collect();
            fp::matrix(canvas, &wide, 16, x, y, side, color, how);
        }
        return;
    }
    let ch = monogram_char(label, name);
    let glyph = glyph_5x7(ch);
    if side <= size::ICON_LG {
        let mut rows = [0u32; 9];
        for (dy, &bits) in glyph.iter().enumerate() {
            rows[1 + dy] = (bits as u32) << 2;
        }
        fp::matrix(canvas, &rows, 9, x, y, side, color, how);
    } else {
        let mut rows = [0u32; 16];
        rows[0] = 0x3ffe;
        rows[14] = 0x3ffe;
        for row in &mut rows[1..14] {
            *row = 0x4001;
        }
        for (dy, &bits) in glyph.iter().enumerate() {
            rows[4 + dy] |= (bits as u32) << 5;
        }
        fp::matrix(canvas, &rows, 16, x, y, side, color, how);
    }
}

fn has_faceplate_art(name: &str, frame: usize, side: f32) -> bool {
    let look = fp::look();
    if look.own_icon(name).is_some() {
        return true;
    }
    let pic = fp::picture_name(name);
    // (9 Dec) in a marker set the design's own drawings come first (fp::picture draws them):
    // My Violet has only that one, and stood on the phone as upstream's dotted initial
    if fp::marks::on(look.settings.get("iconTheme")) && fp::marks::film(&pic).is_some() {
        return true;
    }
    let fine = look.settings.is("iconTheme", "pixel")
        && pic != "build"
        && look.settings.is("pixelGrid", "fine");
    if side <= size::ICON_LG
        && ((frame > 0 && fp::art::small_film(&pic).is_some())
            || (fine && fp::art::pixel_small(&pic).is_some())
            || fp::art::small(&pic).is_some())
    {
        return true;
    }
    (fine && fp::art::pixel_film(&pic).is_some()) || fp::art::film(&pic).is_some()
}

fn rule_picture(name: &str) -> Option<[u16; 16]> {
    type Rule = fn(f32, f32, f32, f32, f32) -> bool;
    fn between(v: f32, a: f32, b: f32) -> bool {
        v >= a && v <= b
    }
    let rule: Rule = match name {
        "moonlander" => |_, y, dx, _, _| {
            (between(y, 3.0, 7.0) && dx.hypot(y - 7.0) <= 4.6)
                || (between(y, 8.0, 9.0) && dx.abs() <= 4.5)
                || (between(y, 10.0, 12.0) && (dx.abs() - (2.5 + (y - 9.0))).abs() <= 0.6)
                || (y == 13.0 && (dx.abs() - 6.0).abs() <= 1.2)
                || (between(y, 11.0, 12.0) && dx.abs() <= 0.6)
        },
        "hypernova" => |_, _, dx, dy, d| {
            d <= 2.2
                || (between(d, 4.0, 7.4)
                    && (dx.abs() <= 0.6 || dy.abs() <= 0.6 || (dx.abs() - dy.abs()).abs() <= 0.6)
                    && (d.round() as i32) % 2 == 0)
        },
        "orbit" => |x, y, dx, dy, d| {
            d <= 2.3 || (dx.hypot(dy * 2.1) - 6.6).abs() <= 0.55 || (x - 13.0).hypot(y - 5.5) <= 1.2
        },
        "stack" => |x, y, _, _, _| {
            (between(y, 2.0, 4.0) && between(x, 5.0, 10.0))
                || (between(y, 6.0, 8.0) && between(x, 3.0, 12.0))
                || (between(y, 10.0, 13.0) && between(x, 1.0, 14.0))
        },
        "bastion" => |_, y, dx, _, _| {
            (between(y, 6.0, 13.0) && dx.abs() <= 5.5 && !(between(y, 9.0, 13.0) && dx.abs() <= 1.5))
                || (between(y, 2.0, 5.0)
                    && [1.5f32, 5.5].iter().any(|c| (dx.abs() - c).abs() <= 0.6)
                    && dx.abs() <= 6.0)
        },
        "skybreak" => |_, y, dx, _, _| {
            between(y, 2.0, 12.0)
                && dx.abs() <= (y - 2.0) * 0.62 + 0.4
                && !(y >= 9.0 && dx.abs() <= (y - 9.0) * 0.7)
        },
        "violetcity" => |x, y, _, _, _| {
            (between(x, 1.0, 4.0) && y >= 7.0)
                || (between(x, 6.0, 9.0) && y >= 2.0)
                || (between(x, 11.0, 14.0) && y >= 5.0)
        },
        "dice" => |_, _, dx, dy, _| {
            let edge = dx.abs().max(dy.abs());
            edge <= 6.5
                && !(edge <= 5.4
                    && ![(-3.0f32, -3.0f32), (3.0, -3.0), (0.0, 0.0), (-3.0, 3.0), (3.0, 3.0)]
                        .iter()
                        .any(|(a, b)| (dx - a).hypot(dy - b) <= 1.1))
        },
        "scorekeeper" => |x, y, _, _, _| {
            between(y, 3.0, 12.0)
                && ((between(x, 2.0, 6.0) && (y == 3.0 || y == 12.0 || x == 2.0 || x == 6.0))
                    || (between(x, 9.0, 13.0)
                        && (x == 13.0 || y == 3.0 || y == 7.0 || y == 8.0 || y == 12.0 || (x == 9.0 && y >= 8.0))))
        },
        "missions" => |x, y, _, _, _| {
            (between(x, 2.0, 3.0) && between(y, 1.0, 14.0))
                || (between(x, 2.0, 13.0) && (between(y, 2.0, 3.0) || between(y, 7.0, 8.0)))
                || ((y == 4.0 || y == 6.0) && between(x, 11.0, 12.0))
                || (y == 5.0 && (between(x, 6.0, 7.0) || between(x, 10.0, 11.0)))
                || (between(y, 13.0, 14.0) && between(x, 1.0, 6.0))
        },
        _ => return None,
    };
    let mut rows = [0u16; 16];
    for (y, row) in rows.iter_mut().enumerate() {
        for x in 0..16 {
            let (fx, fy) = (x as f32, y as f32);
            let (dx, dy) = (fx - 7.5, fy - 7.5);
            if rule(fx, fy, dx, dy, dx.hypot(dy)) {
                *row |= 1 << x;
            }
        }
    }
    Some(rows)
}

fn monogram_char(label: &str, name: &str) -> char {
    label
        .chars()
        .chain(name.chars())
        .find(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .unwrap_or('*')
}

#[rustfmt::skip]
fn glyph_5x7(c: char) -> [u8; 7] {
    match c {
        '0' => [0x0e, 0x11, 0x19, 0x15, 0x13, 0x11, 0x0e],
        '1' => [0x04, 0x06, 0x04, 0x04, 0x04, 0x04, 0x0e],
        '2' => [0x0e, 0x11, 0x10, 0x08, 0x04, 0x02, 0x1f],
        '3' => [0x0e, 0x11, 0x10, 0x0c, 0x10, 0x11, 0x0e],
        '4' => [0x08, 0x0c, 0x0a, 0x09, 0x1f, 0x08, 0x08],
        '5' => [0x1f, 0x01, 0x0f, 0x10, 0x10, 0x11, 0x0e],
        '6' => [0x0c, 0x02, 0x01, 0x0f, 0x11, 0x11, 0x0e],
        '7' => [0x1f, 0x10, 0x08, 0x04, 0x02, 0x02, 0x02],
        '8' => [0x0e, 0x11, 0x11, 0x0e, 0x11, 0x11, 0x0e],
        '9' => [0x0e, 0x11, 0x11, 0x1e, 0x10, 0x08, 0x06],
        'A' => [0x0e, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11],
        'B' => [0x0f, 0x11, 0x11, 0x0f, 0x11, 0x11, 0x0f],
        'C' => [0x0e, 0x11, 0x01, 0x01, 0x01, 0x11, 0x0e],
        'D' => [0x0f, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0f],
        'E' => [0x1f, 0x01, 0x01, 0x0f, 0x01, 0x01, 0x1f],
        'F' => [0x1f, 0x01, 0x01, 0x0f, 0x01, 0x01, 0x01],
        'G' => [0x0e, 0x11, 0x01, 0x1d, 0x11, 0x11, 0x0e],
        'H' => [0x11, 0x11, 0x11, 0x1f, 0x11, 0x11, 0x11],
        'I' => [0x0e, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0e],
        'J' => [0x1e, 0x10, 0x10, 0x10, 0x11, 0x11, 0x0e],
        'K' => [0x11, 0x09, 0x05, 0x03, 0x05, 0x09, 0x11],
        'L' => [0x01, 0x01, 0x01, 0x01, 0x01, 0x01, 0x1f],
        'M' => [0x11, 0x1b, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x13, 0x15, 0x19, 0x11, 0x11, 0x11],
        'O' => [0x0e, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e],
        'P' => [0x0f, 0x11, 0x11, 0x0f, 0x01, 0x01, 0x01],
        'Q' => [0x0e, 0x11, 0x11, 0x11, 0x15, 0x09, 0x16],
        'R' => [0x0f, 0x11, 0x11, 0x0f, 0x05, 0x09, 0x11],
        'S' => [0x0e, 0x11, 0x01, 0x0e, 0x10, 0x11, 0x0e],
        'T' => [0x1f, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0e],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x0a, 0x0a, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1b, 0x11],
        'X' => [0x11, 0x11, 0x0a, 0x04, 0x0a, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0a, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1f, 0x10, 0x08, 0x04, 0x02, 0x01, 0x1f],
        _ => [0x04, 0x04, 0x0e, 0x1f, 0x0e, 0x04, 0x04],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face() -> Face<'static> {
        Face { label: "Calculator", picture: "calculator", frame: 0, live: None, pressed: false, lead: false, running: true, new_install: false, index: false, bare: false }
    }

    /// A tile moved down by one device row is the same tile one row lower, its name too (it
    /// stepped a row against its box when the box began on an odd row: diag-perf perf-3).
    #[test]
    fn a_tile_moved_a_row_is_the_same_tile_a_row_lower() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        let fonts = Typography::load();
        let (w, h) = (720usize, 800usize);
        let chassis = fp::look().ground.chassis;
        for dims in [(2usize, 2usize), (4, 2), (2, 1)] {
            let r = Rect::new(24, 400, 24 + 330, 400 + if dims.1 == 2 { 330 } else { 162 });
            let draw = |moved: bool, dy: i32| {
                let mut c = Canvas::new(w, h);
                c.fill(c.bounds(), chassis);
                let all = c.bounds();
                if moved {
                    draw_moved(&mut c, &fonts, r.offset(0, dy), dims, &face(), all, false);
                } else {
                    draw_with(&mut c, &fonts, r.offset(0, dy), dims, &face(), all, false);
                }
                c
            };
            let rows = |c: &Canvas, from: i32| -> Vec<u32> { c.px[from as usize * w..(from + r.height() + 2) as usize * w].to_vec() };
            for dy in [1, 3, -1] {
                let (a, b) = (draw(true, 0), draw(true, dy));
                assert!(rows(&a, r.y0 - 1) == rows(&b, r.y0 - 1 + dy), "{dims:?} moved {dy}: not the same picture");
            }
            // at rest (an even row) it is the tile as it always was
            assert!(draw(true, 0).px[..] == draw(false, 0).px[..]);
            assert!(draw(true, 2).px[..] == draw(false, 2).px[..]);
            // the name alone set by the line's own rule stepped against the box
            let (a, b) = (draw(false, 0), draw(false, 1));
            assert!(rows(&a, r.y0 - 1) != rows(&b, r.y0));
        }
    }

    #[test]
    fn newly_installed_and_store_apps_render_fallback_icons_without_panicking() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
        let fonts = Typography::load();
        let chassis = fp::look().ground.chassis;
        for (label, name) in [
            ("Kino", "kino"),
            ("Missions", "missions"),
            ("TV", "afterglow"),
            ("WifiSpeed", "wifispeed"),
            ("Custom App", "customapp"),
            ("Moon Lander", "moonlander"),
            ("Hypernova", "hypernova"),
            ("", ""),
            ("99x", "99x"),
            ("αβ", "sym"),
        ] {
            for dims in [(4usize, 2usize), (2, 2), (2, 1)] {
                let mut c = Canvas::new(400, 400);
                c.fill(c.bounds(), chassis);
                let r = Rect::new(20, 20, 350, if dims.1 == 2 { 350 } else { 180 });
                let face = Face {
                    label,
                    picture: name,
                    frame: 0,
                    live: None,
                    pressed: false,
                    lead: false,
                    running: false,
                    new_install: false,
                    index: false,
                    bare: false,
                };
                let all = c.bounds();
                draw_moved(&mut c, &fonts, r, dims, &face, all, false);
                let icon_region = if dims.1 == 1 {
                    Rect::new(r.x1 - 120, r.y0 + 10, r.x1 - 10, r.y1 - 10)
                } else {
                    Rect::new(r.x0 + 10, r.y1 - 140, r.x0 + 150, r.y1 - 10)
                };
                let has_ink = (icon_region.y0..icon_region.y1).any(|y| {
                    (icon_region.x0..icon_region.x1).any(|x| c.get(x, y) != fp::look().boxes.key)
                });
                assert!(has_ink, "expected fallback icon ink for {name} ({dims:?})");
            }
        }
    }
}
