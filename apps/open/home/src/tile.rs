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
    fp::tile(canvas, if inset { r.inset(fp::px(fp::tokens::press::TRAVEL)) } else { r }, fill);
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
    // optical alignment: on a tile the picture meets the left and the bottom edge of
    // the padding box by what is lit in it; in a row the right edge and the middle
    let (pic_x, pic_y, hold) = if bar {
        (x + w - layout::PAD_LG - side, y + ((h - side) / 2.0).round(), (fp::Hold::End, fp::Hold::Centre))
    } else {
        (x + layout::PAD_LG, y + h - layout::PAD_LG - side, (fp::Hold::Start, fp::Hold::End))
    };
    let label_top = if bar { y + (h - style.line) / 2.0 } else { y + layout::PAD_LG };
    let label_edge = if bar { fp::px(pic_x - layout::SEAM) } else { r.x1 - fp::px(layout::PAD_LG) };
    let label_clip = visible.intersect(Rect::new(r.x0, r.y0, label_edge, r.y1));
    let label_band = Rect::new(r.x0, fp::px(label_top - 4.0), label_edge, fp::px(label_top + style.line + 4.0));
    if label_band.touches(label_clip) {
        canvas.set_clip(label_clip);
        if rigid {
            rigid_label(canvas, fonts, style.into(), face.label, x + layout::PAD_LG, label_top, r.y0, ink);
        } else {
            fonts.label(canvas, style, face.label, x + layout::PAD_LG, label_top, ink);
        }
        canvas.set_clip(visible);
    }
    if face.running && !bar {
        let lamp = size::LAMP_MD / 2.0;
        let lx = (x + w - layout::PAD_LG - lamp) * fp::SCALE;
        let ly = (y + layout::PAD_LG + layout::SEAM + lamp) * fp::SCALE;
        let lr = lamp * fp::SCALE;
        let lamp_box = Rect::new((lx - lr).floor() as i32 - 1, (ly - lr).floor() as i32 - 1, (lx + lr).ceil() as i32 + 1, (ly + lr).ceil() as i32 + 1);
        if lamp_box.touches(visible) {
            canvas.circle(lx, ly, lr, boxes.accent);
        }
    }
    if !face.bare {
        canvas.set_clip(visible.intersect(r));
        fp::picture(canvas, face.picture, face.frame, pic_x, pic_y, side, hold, ink, face.live);
        canvas.set_clip(visible);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face() -> Face<'static> {
        Face { label: "Calculator", picture: "calculator", frame: 0, live: None, pressed: false, lead: false, running: true, index: false, bare: false }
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
}
