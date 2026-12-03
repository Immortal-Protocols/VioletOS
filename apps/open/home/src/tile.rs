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
pub fn draw_with(canvas: &mut Canvas, fonts: &Typography, r: Rect, (width, height): (usize, usize), face: &Face, visible: Rect, inset: bool) {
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
    canvas.set_clip(visible.intersect(Rect::new(r.x0, r.y0, label_edge, r.y1)));
    fonts.label(canvas, style, face.label, x + layout::PAD_LG, label_top, ink);
    canvas.set_clip(visible);
    if face.running && !bar {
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
        fp::picture(canvas, face.picture, face.frame, pic_x, pic_y, side, hold, ink, face.live);
        canvas.set_clip(visible);
    }
}
