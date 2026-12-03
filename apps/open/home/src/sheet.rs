//! Home's power sheet, which the held power key brings up (runtime/open/power.rs
//! sends KEY_POWER to Home), in the look's own tones.
use std::time::Instant;
use violet::faceplate::spring::Glide;
use violet::{Canvas, Fonts, Rect, H, W};

use crate::ui::center_baseline;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SheetHit {
    Off,
    Cancel,
}

/// The sheet the held power key brings up. It rises from below the glass over its scrim and
/// goes down again on the one movement of what opens and closes (`spring::Glide`, 0.35 s
/// opening, 0.32 s closing, no bounce); the scrim comes and goes with where the card is, not
/// on a clock of its own (fp-sheet: "the scrim fades with the position").
#[derive(Clone, Default)]
pub struct Sheet {
    pub pressed: Option<SheetHit>,
    /// Power off was chosen: the phone is going down.
    pub going: bool,
    /// Where the card is: 0 standing, 1 gone below the glass.
    pub y: Glide,
    /// On its way down: once there, the sheet is gone.
    pub closing: bool,
}

impl Sheet {
    /// Brought up now, from below the glass.
    pub fn rising(now: Instant) -> Sheet {
        let mut y = Glide::at(1.0);
        y.to(0.0, true, 0.0, now);
        Sheet { y, ..Default::default() }
    }

    /// Sent down from where it is.
    pub fn close(&mut self, now: Instant) {
        self.closing = true;
        self.pressed = None;
        self.y.to(1.0, false, 0.0, now);
    }

    /// Brought up again on its way down.
    pub fn reopen(&mut self, now: Instant) {
        self.closing = false;
        self.y.to(0.0, true, 0.0, now);
    }

    pub fn moving(&self) -> bool {
        self.y.moving()
    }

    /// How far below its place the card is drawn (device px).
    pub fn drop_px(&self) -> i32 {
        (self.y.value.clamp(0.0, 1.0) * (H as i32 - CARD.y0) as f32).round() as i32
    }

    /// How much of the scrim is laid, 0 to 1.
    pub fn scrim(&self) -> f32 {
        1.0 - self.y.value.clamp(0.0, 1.0)
    }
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
    c.round_rect_alpha(Rect::new(0, 0, W as i32, H as i32), 0.0, g.scrim | 0xff00_0000, (g.scrim >> 24) as f32 / 255.0 * s.scrim());
    if s.going {
        f.bold(40.0).centered(c, "Powering off…", 0, W as i32, H as i32 / 2, g.ink_1);
        return;
    }
    let dy = s.drop_px();
    let (card, off, cancel) = (CARD.offset(0, dy), OFF.offset(0, dy), CANCEL.offset(0, dy));
    if card.y0 >= H as i32 {
        return;
    }
    c.round_rect(card, 32.0, b.key);
    f.bold(44.0).centered(c, "Power", card.x0, card.x1, card.y0 + 114, b.ink_1);

    let face = f.bold(30.0);
    let pressed = |h| s.pressed == Some(h);

    let off_bg = if pressed(SheetHit::Off) { b.fault_pressed } else { b.fault };
    c.round_rect(off, 16.0, off_bg);
    face.centered(c, "Power off", off.x0, off.x1, center_baseline(&face, off), b.on_fault);

    let cancel_bg = if pressed(SheetHit::Cancel) { b.key_pressed } else { b.key_well };
    c.round_rect(cancel, 16.0, cancel_bg);
    face.centered(c, "Cancel", cancel.x0, cancel.x1, center_baseline(&face, cancel), b.ink_1);
}

/// A frame of the sheet over `under` (Home as it stood when the sheet came, sharp), within
/// `clip`: nothing of Home is drawn anew (a whole drawing for every touch on the sheet held
/// its keys' press 70 to 85 ms).
pub fn frame(c: &mut Canvas, under: &Canvas, f: &Fonts, s: &Sheet, clip: Rect) {
    let clip = clip.intersect(c.bounds()).intersect(under.bounds());
    if clip.is_empty() || under.w != c.w {
        return;
    }
    c.set_clip(clip);
    // (only what is inside `clip`: whole rows would leave Home without its scrim beside it)
    let (x0, x1) = (clip.x0 as usize, clip.x1 as usize);
    for y in clip.y0 as usize..clip.y1 as usize {
        let row = y * c.w;
        c.px[row + x0..row + x1].copy_from_slice(&under.px[row + x0..row + x1]);
    }
    draw_sheet(c, f, s);
    c.reset_clip();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// It rises from below the glass on the glide with its scrim coming as it comes, and goes
    /// down again the same way (home-17).
    #[test]
    fn the_sheet_rises_with_its_scrim_and_goes_down_again() {
        use std::time::Duration;
        let t0 = Instant::now();
        let mut s = Sheet::rising(t0);
        assert!(s.moving());
        assert_eq!((s.drop_px(), s.scrim()), (H as i32 - CARD.y0, 0.0));
        let mut last = s.drop_px();
        for ms in (16..1000).step_by(16) {
            s.y.advance(t0 + Duration::from_millis(ms));
            assert!(s.drop_px() <= last, "it only rises");
            assert!((s.scrim() - (1.0 - s.y.value)).abs() < 1e-6);
            last = s.drop_px();
        }
        assert!(!s.moving() && s.drop_px() == 0 && s.scrim() == 1.0);
        let t1 = Instant::now();
        s.close(t1);
        assert!(s.closing && s.moving());
        s.y.advance(t1 + Duration::from_millis(100));
        assert!(s.drop_px() > 0 && s.scrim() < 1.0);
        s.y.advance(t1 + Duration::from_secs(2));
        assert!(!s.moving() && s.scrim() == 0.0);
    }

    /// A key pressed on the sheet at rest redraws the card alone over Home as it was, and
    /// nothing beside the card: the rows beside it keep their scrim.
    #[test]
    fn a_frame_of_the_card_leaves_what_is_beside_it() {
        let _look = violet::faceplate::look::hold_worn();
        let fonts = Fonts::faceplate();
        let mut c = Canvas::new(W, H);
        c.fill(c.bounds(), 0xff11_2233);
        let mut under = Canvas::new(W, H);
        under.fill(under.bounds(), 0xffaa_bbcc);
        let mut s = Sheet::default();
        s.pressed = Some(SheetHit::Cancel);
        frame(&mut c, &under, &fonts, &s, CARD);
        let mid = (CARD.y0 + CARD.y1) / 2;
        assert_eq!(c.get(10, mid), 0xff11_2233, "beside the card");
        assert_eq!(c.get(W as i32 / 2, CARD.y0 - 10), 0xff11_2233, "above it");
        assert_ne!(c.get(W as i32 / 2, mid), 0xff11_2233, "the card");
    }

    #[test]
    fn sheet_buttons() {
        let _look = violet::faceplate::look::hold_worn();
        assert_eq!(sheet_hit(360, 750), Some(SheetHit::Off));
        assert_eq!(sheet_hit(360, 888), Some(SheetHit::Cancel));
        assert_eq!(sheet_hit(360, 300), None);
        assert!(OFF.y1 < CANCEL.y0 && CANCEL.y1 < CARD.y1);
    }
}
