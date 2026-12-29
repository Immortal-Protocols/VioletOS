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

/// A tile a quarter of the glass wide: what is on it stands in its middle, on the lines where the name and the picture of every other tile stand (version 26).
pub fn narrow(width: usize) -> bool {
    width == 1
}
/// So much stays free at both sides of what is written on such a tile.
const NARROW_IN: f32 = 6.0;
/// The name on a tile a quarter wide: in one line or in two, whole words only. None: it has no room, and the picture says which app it is.
pub fn short(fonts: &Typography, style: fp::Style, name: &str, w: f32) -> Option<Vec<String>> {
    let room = w - 2.0 * NARROW_IN;
    let fits = |s: &str| fonts.width(style, s) <= room;
    if fits(name) {
        return Some(vec![name.into()]);
    }
    let words: Vec<&str> = name.split_whitespace().collect();
    (1..words.len()).map(|n| vec![words[..n].join(" "), words[n..].join(" ")]).find(|two| two.iter().all(|l| fits(l)))
}
/// Whether (x, y), points from the upper left corner of a tile `w` wide, is on its name, with a little round it for a finger.
#[allow(dead_code)] // (the Arcade's tiles have no other name)
pub fn on_name(fonts: &Typography, name: &str, width: usize, w: f32, [x, y]: [f32; 2]) -> bool {
    const ROUND: f32 = 12.0;
    let style = if width == 4 { fp::t().title } else { fp::t().heading };
    let (left, wide, lines) = if narrow(width) {
        match short(fonts, style.into(), name, w) {
            Some(lines) => (0.0, w, lines.len()),
            None => return false,
        }
    } else {
        (pad(), fonts.width(style, name), 1)
    };
    (left - ROUND..left + wide + ROUND).contains(&x) && (0.0..pad() + style.line * lines as f32 + ROUND).contains(&y)
}
/// Where a tile's picture stands, `side` across, in its box `w` by `h` (points), moved so that what one sees of it stands there (`optical`): from its left and from its top.
pub fn stands(name: &str, width: usize, side: f32, w: f32, h: f32) -> (f32, f32) {
    let (dx, dy) = optical(name, side);
    let left = if !narrow(width) {
        pad() + dx
    } else {
        let [left, _, right, _] = if fp::is_drawn(name) { fp::kit::seen_of(name, side) } else { [0.0, 0.0, side, 0.0] };
        fp::snap((w - left - right) / 2.0)
    };
    (left, h - pad() - side + dy)
}

/// How far in a tile's name and picture stand: Studio sets them 24 in (`--fp-pad-lg: 24px`).
pub fn pad() -> f32 {
    if fp::look().settings.studio() { 24.0 } else { layout::PAD_LG }
}

/// How far a drawn sign moves (right and down, points) so that what one sees of it begins where the name over it does, and ends where the padding does: its drawing leaves up to a quarter of its
/// box free on that side. (27 December: a sign stood 6 to 12 further in than its name, each by another amount. A picture in dots is held there by its dots, `Hold`.)
pub fn optical(name: &str, side: f32) -> (f32, f32) {
    if !fp::look().settings.studio() || !fp::is_drawn(name) {
        return (0.0, 0.0);
    }
    let [left, _, _, low] = fp::kit::seen_of(name, side);
    (fp::snap(-left), fp::snap(side - low))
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

/// The ink of an application's picture on it. (8 Dec: Studio has it half way from the name's grey to the ink: faceplate os/looks.css, the
/// owner: "slightly darker")
pub fn picture_ink(lead: bool, pressed: bool) -> Color {
    let ink = tones(lead, pressed).1;
    if fp::look().settings.studio() && !lead { violet::canvas::mix(ink, fp::look().boxes.ink_1, 0.5) } else { ink }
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
    // (its letter, if it has no other sign, is that of the name it has here)
    fp::initial::called(face.picture, face.label);
    canvas.set_clip(visible);
    let frame = if inset { r.inset(fp::px(fp::tokens::press::TRAVEL)) } else { r };
    // (Studio's accent is black: on its dark tiles "New" and the line round it were not to be seen)
    let news = if fp::look().settings.studio() { boxes.ink_1 } else { boxes.accent };
    if face.new_install {
        let stroke = fp::px(1.0);
        let radius = fp::look().corner.tile * fp::SCALE;
        fp::tile(canvas, frame, news);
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
    // (8 Dec) Studio sets a tile's name and picture 24 in (`--fp-pad-lg: 24px`)
    let pad = pad();
    let pic_ink = picture_ink(face.lead, face.pressed);
    // optical alignment: on a tile the picture meets the left and the bottom edge of
    // the padding box by what is lit in it; in a row the right edge and the middle
    let middle = ((h - side) / 2.0).round();
    let (pic_x, pic_y, hold) = if bar {
        (x + w - pad - side, y + middle, (fp::Hold::End, fp::Hold::Centre))
    } else {
        let (dx, dy) = stands(face.picture, width, side, w, h);
        (x + dx, y + dy, (if narrow(width) { fp::Hold::Centre } else { fp::Hold::Start }, fp::Hold::End))
    };
    let label_top = if bar { y + (h - style.line) / 2.0 } else { y + pad };
    if narrow(width) {
        // (what is new has its line round it, and that is all there is room for)
        canvas.set_clip(visible.intersect(r));
        for (n, line) in short(fonts, style.into(), face.label, w).into_iter().flatten().enumerate() {
            let (lx, top) = (x + (w - fonts.width(style, &line)) / 2.0, label_top + style.line * n as f32);
            if rigid {
                rigid_label(canvas, fonts, style.into(), &line, lx, top, r.y0, ink);
            } else {
                fonts.label(canvas, style, &line, lx, top, ink);
            }
        }
        if !face.bare {
            draw_picture(canvas, face.label, face.picture, face.frame, pic_x, pic_y, side, hold, pic_ink, face.live);
        }
        canvas.set_clip(visible);
        return;
    }
    let edge = if bar { pic_x - layout::SEAM } else { x + w - pad };
    let badge_style = fp::t().caption;
    let label_x = x + pad;
    // ("New" stands after the name; where that has no room beside it, at the tile's foot, across from its picture: a name is never cut for it)
    let beside = edge - fonts.width(badge_style, "New") - space::S8;
    let below = face.new_install && !bar && label_x + fonts.width(style, face.label) > beside;
    let label_edge = if face.new_install && !below { beside } else { edge };
    let fitted;
    let label = if face.new_install {
        fitted = fonts.fit(style, face.label, (label_edge - label_x).max(0.));
        fitted.as_str()
    } else {
        face.label
    };
    let clip_edge = if face.new_install && !below {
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
        let badge_top = if below { y + h - pad - badge_style.line } else { label_top + (style.line - badge_style.line) / 2.0 };
        if rigid {
            rigid_label(canvas, fonts, badge_style.into(), "New", badge_x, badge_top, r.y0, news);
        } else {
            fonts.label(canvas, badge_style, "New", badge_x, badge_top, news);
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

/// Draw an application's picture: the sign it has everywhere (faceplate/initial.rs: its owner's drawing, ours, or its letter). In the looks before Studio, which are made of dots: Faceplate's
/// artwork when present, otherwise the Store's dot-matrix picture, and else its letter all the same, so newly installed apps never appear blank or panic.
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
    fp::initial::called(name, label);
    let look = fp::look();
    let settings = &look.settings;
    if settings.studio() || has_faceplate_art(name, frame, side) {
        fp::picture(canvas, name, frame, x, y, side, hold, color, live);
        return;
    }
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
    fp::marks::draw(canvas, &fp::initial::written(label, name), 0, x * fp::SCALE, y * fp::SCALE, side * fp::SCALE, color);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn face() -> Face<'static> {
        Face { label: "Calculator", picture: "calculator", frame: 0, live: None, pressed: false, lead: false, running: true, new_install: false, index: false, bare: false }
    }

    /// (25 December, seen on the emulator) "New" is to be read and its line to be seen on a light tile as on a dark one.
    #[test]
    fn a_new_app_says_so_on_a_dark_tile_too() {
        let _look = violet::faceplate::look::hold_worn();
        let fonts = Typography::load();
        let luma = |p: u32| ((p >> 16 & 255) * 299 + (p >> 8 & 255) * 587 + (p & 255) * 114) as i32 / 1000;
        for appearance in ["light", "dark"] {
            violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", "studio"), ("theme", "studio"), ("appearance", appearance)]));
            let mut c = Canvas::new(720, 800);
            let r = Rect::new(24, 80, 24 + 330, 80 + 330);
            c.fill(c.bounds(), fp::look().ground.chassis);
            let all = c.bounds();
            draw_moved(&mut c, &fonts, r, (2, 2), &Face { new_install: true, ..face() }, all, false);
            let at = |x: i32, y: i32| luma(c.px[y as usize * 720 + x as usize]);
            let tile = at(r.x0 + 165, r.y0 + 165);
            let word = (r.x1 - 110..r.x1 - 44).flat_map(|x| (r.y0 + 44..r.y0 + 90).map(move |y| (x, y))).map(|(x, y)| (at(x, y) - tile).abs()).max().unwrap();
            assert!(word > 150 && (at(r.x0 + 165, r.y0) - tile).abs() > 150, "{appearance}: {word}, the line {}", at(r.x0 + 165, r.y0) - tile);
        }
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
    }

    /// A name is as whole on a new app's tile as later; "New" stands across from its picture where the name has no room for it beside.
    #[test]
    fn new_never_cuts_a_name() {
        let _look = violet::faceplate::look::hold_worn();
        violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", "studio"), ("theme", "studio")]));
        let fonts = Typography::load();
        let r = Rect::new(24, 80, 24 + 332, 80 + 332);
        for (label, beside) in [("Tide", true), ("Mulholland Drive", false)] {
            let draw = |new_install: bool| {
                let mut c = Canvas::new(720, 800);
                c.fill(c.bounds(), fp::look().ground.chassis);
                let all = c.bounds();
                draw_moved(&mut c, &fonts, r, (2, 2), &Face { new_install, label, ..face() }, all, false);
                c
            };
            let (new, old) = (draw(true), draw(false));
            let differs = |a: Rect| (a.y0..a.y1).any(|y| (a.x0..a.x1).any(|x| new.get(x, y) != old.get(x, y)));
            let name = Rect::new(r.x0 + 40, r.y0 + 40, r.x1 - 40, r.y0 + 96);
            let foot = Rect::new(r.x1 - 120, r.y1 - 100, r.x1 - 40, r.y1 - 40);
            assert_eq!((differs(name), differs(foot)), (beside, !beside), "{label}");
        }
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
    }

    /// On a tile a quarter wide the sign is always there, in the middle of it, on the line where all signs stand; the name over it as long as it has room, in whole words, in the middle too and clear of both sides.
    #[test]
    fn a_quarter_has_the_sign_and_a_name_that_fits() {
        let _look = fp::look::hold_worn();
        fp::look::wear(fp::look::settings_from(&fp::look::PHONE_BASE));
        let fonts = Typography::load();
        let (w, h) = (162, 332);
        let style = fp::t().heading;
        let lines = |name: &str| short(&fonts, style.into(), name, 81.0).map_or(0, |l| l.len());
        assert_eq!(["Notes", "Settings", "Calculator", "Compass", "App Store", "Tide Table", "Neon Siege Breaker", "Hypernova", "Donaudampfschifffahrt"].map(lines), [1, 1, 1, 1, 1, 2, 0, 0, 0]);
        for (name, label) in [("notes", "Notes"), ("compass", "Compass"), ("maps", "Maps"), ("weather", "Tide Table"), ("x", "Donaudampfschifffahrt")] {
            let mut cv = Canvas::new(w, h);
            cv.fill(cv.bounds(), 0xFFFF_FFFF);
            let all = cv.bounds();
            let face = Face { label, picture: name, frame: 0, live: None, pressed: false, lead: false, running: false, new_install: false, index: false, bare: false };
            draw_moved(&mut cv, &fonts, all, (1, 2), &face, all, false);
            let ink = |y0: i32, y1: i32| {
                let on: Vec<i32> = (0..w as i32).filter(|x| (y0..y1).any(|y| cv.get(*x, y) & 255 < 0xA0)).collect();
                on.first().map(|a| (*a, w as i32 - 1 - on[on.len() - 1]))
            };
            let sign = ink(180, 300).unwrap();
            assert!((sign.0 - sign.1).abs() <= 4 && sign.0 >= 16, "{name}: its sign is in the middle: {sign:?}");
            match ink(40, 130) {
                Some((a, b)) => assert!((a - b).abs() <= 6 && a >= 12, "{label}: {a} and {b}"),
                None => assert_eq!(lines(label), 0, "{label}"),
            }
        }
        fp::look::wear(fp::look::Settings::default());
    }

    /// A sign begins where the name over it begins, and ends as far from the foot of its tile, whichever set of signs is on.
    #[test]
    fn a_sign_stands_under_its_name() {
        let _look = violet::faceplate::look::hold_worn();
        let fonts = Typography::load();
        for icons in ["rough"].into_iter().chain(violet::faceplate::sets::NAMES) {
            violet::faceplate::look::wear(violet::faceplate::look::settings_from(&[("form", "studio"), ("theme", "studio"), ("iconTheme", icons)]));
            for picture in ["missions", "store", "osstore", "arcade", "settings", "music", "recorder", "compass", "calculator", "notes", "maps", "health"] {
                let mut c = Canvas::new(720, 800);
                let all = c.bounds();
                let r = Rect::new(24, 80, 24 + 330, 80 + 330);
                draw_moved(&mut c, &fonts, r, (2, 2), &Face { picture, ..face() }, all, false);
                let (fill, half) = (c.get(r.x0 + 165, r.y0 + 20) & 255, 48);
                let seen: Vec<(i32, i32)> = (r.y0 + 120..r.y1).flat_map(|y| (r.x0..r.x1).map(move |x| (x, y))).filter(|&(x, y)| {
                    // (the corners of the tile are not of it)
                    (r.x0 + 24..r.x1 - 24).contains(&x) && y < r.y1 - 24 && fill.abs_diff(c.get(x, y) & 255) > half
                }).collect();
                let (left, foot) = (seen.iter().map(|p| p.0).min().unwrap(), seen.iter().map(|p| p.1 + 1).max().unwrap());
                assert!((left - r.x0 - 48).abs() <= 2 && (r.y1 - foot - 48).abs() <= 2, "{icons} {picture}: {} in, {} over the foot (px)", left - r.x0, r.y1 - foot);
            }
        }
        violet::faceplate::look::wear(violet::faceplate::look::Settings::default());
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
