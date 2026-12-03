//! Home's power sheet, which the held power key brings up (runtime/open/power.rs
//! sends KEY_POWER to Home), in the look's own tones.
use violet::{Canvas, Fonts, Rect, H, W};

use crate::ui::center_baseline;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SheetHit {
    Off,
    Cancel,
}

/// The sheet the held power key brings up.
#[derive(Clone, Default)]
pub struct Sheet {
    pub pressed: Option<SheetHit>,
    /// Power off was chosen: the phone is going down.
    pub going: bool,
}

pub const CARD: Rect = Rect::new(56, 520, W as i32 - 56, 1000);
pub const OFF: Rect = Rect::new(96, 700, W as i32 - 96, 804);
pub const CANCEL: Rect = Rect::new(96, 836, W as i32 - 96, 940);

pub fn sheet_hit(x: i32, y: i32) -> Option<SheetHit> {
    if OFF.contains(x, y) {
        Some(SheetHit::Off)
    } else if CANCEL.contains(x, y) {
        Some(SheetHit::Cancel)
    } else {
        None
    }
}

pub fn draw_sheet(c: &mut Canvas, f: &Fonts, s: &Sheet) {
    // in the look's own tones, light or dark (the design's hold-to-power-off sheet of 0.22 is
    // still to come): the scrim, a box with no line round it, the fault key and a plain key
    let fp = violet::faceplate::look();
    let (g, b) = (&fp.ground, &fp.boxes);
    c.round_rect_alpha(Rect::new(0, 0, W as i32, H as i32), 0.0, g.scrim | 0xff00_0000, (g.scrim >> 24) as f32 / 255.0);
    if s.going {
        f.bold(40.0).centered(c, "Powering off…", 0, W as i32, H as i32 / 2, g.ink_1);
        return;
    }
    c.round_rect(CARD, 32.0, b.key);
    f.bold(44.0).centered(c, "Power", CARD.x0, CARD.x1, CARD.y0 + 114, b.ink_1);

    let face = f.bold(30.0);
    let pressed = |h| s.pressed == Some(h);

    let off_bg = if pressed(SheetHit::Off) { b.fault_pressed } else { b.fault };
    c.round_rect(OFF, 16.0, off_bg);
    face.centered(c, "Power off", OFF.x0, OFF.x1, center_baseline(&face, OFF), b.on_fault);

    let cancel_bg = if pressed(SheetHit::Cancel) { b.key_pressed } else { b.key_well };
    c.round_rect(CANCEL, 16.0, cancel_bg);
    face.centered(c, "Cancel", CANCEL.x0, CANCEL.x1, center_baseline(&face, CANCEL), b.ink_1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheet_buttons() {
        let _look = violet::faceplate::look::hold_worn();
        assert_eq!(sheet_hit(360, 750), Some(SheetHit::Off));
        assert_eq!(sheet_hit(360, 888), Some(SheetHit::Cancel));
        assert_eq!(sheet_hit(360, 300), None);
        assert!(OFF.y1 < CANCEL.y0 && CANCEL.y1 < CARD.y1);
    }
}
