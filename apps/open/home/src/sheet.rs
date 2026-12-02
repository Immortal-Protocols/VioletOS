//! Home's power sheet, which the held power key brings up (runtime/open/power.rs
//! sends KEY_POWER to Home). Styled in Swiss Editorial Light to match Home.
use violet::{rgb, Canvas, Fonts, Rect, H, W};

use crate::ui::{center_baseline, swiss_card, CARD_BORDER, CARD_WHITE, DANGER, INK, MUTED, OPEN_BG};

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
    c.round_rect_alpha(Rect::new(0, 0, W as i32, H as i32), 0.0, INK, 0.52);
    if s.going {
        f.bold(40.0).centered(c, "Powering off…", 0, W as i32, H as i32 / 2, CARD_WHITE);
        return;
    }
    swiss_card(c, CARD, 32.0);
    f.bold(17.0).centered(c, "SYSTEM", CARD.x0, CARD.x1, CARD.y0 + 52, MUTED);
    f.bold(44.0).centered(c, "Power", CARD.x0, CARD.x1, CARD.y0 + 114, INK);

    let face = f.bold(30.0);
    let pressed = |h| s.pressed == Some(h);

    let off_bg = if pressed(SheetHit::Off) { rgb(164, 42, 42) } else { DANGER };
    c.round_rect(OFF, OFF.height() as f32 * 0.5, off_bg);
    face.centered(c, "Power off", OFF.x0, OFF.x1, center_baseline(&face, OFF), CARD_WHITE);

    let cancel_bg = if pressed(SheetHit::Cancel) { CARD_BORDER } else { OPEN_BG };
    c.round_rect(CANCEL, CANCEL.height() as f32 * 0.5, cancel_bg);
    face.centered(c, "Cancel", CANCEL.x0, CANCEL.x1, center_baseline(&face, CANCEL), INK);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheet_buttons() {
        assert_eq!(sheet_hit(360, 750), Some(SheetHit::Off));
        assert_eq!(sheet_hit(360, 888), Some(SheetHit::Cancel));
        assert_eq!(sheet_hit(360, 300), None);
        assert!(OFF.y1 < CANCEL.y0 && CANCEL.y1 < CARD.y1);
    }
}
