//! What the pages that draw themselves (Wi-Fi, Bluetooth, Updates, Fingerprint) have in common in the form before Studio, which the
//! QEMU image and the host tests wear (`studio::on`: no). In Studio they are sheets (sheet.rs, stack.rs).
use violet::faceplate::{
    self as fp,
    parts::{self, Row, FULL},
    tokens::layout,
    Typography,
};
use violet::Canvas;

/// Fingerprint's own: a label stands 28 in and takes 40 over its rows, a key is 63 high, a page ends 16 above the screen's foot.
pub const LABEL_IN: f32 = 28.0;
pub const LABEL_H: f32 = 40.0;
pub const KEY_H: f32 = 63.0;
pub const PAGE_FOOT: f32 = 16.0;

/// A page's head: the square back key and the large name.
pub fn head(cv: &mut Canvas, f: &Typography, title: &str, pressed: bool, travel: f32) {
    parts::back_moving(cv, pressed, travel);
    parts::title(cv, f, &f.fit(fp::t().readout_md, title, FULL - layout::INSET), true);
}

/// A list on its plate: the top of each row, and the foot of the last.
pub fn list(cv: &mut Canvas, f: &Typography, x: f32, y: f32, rows: &[Row], pressed: Option<usize>) -> Vec<f32> {
    parts::list(cv, f, x, y, FULL, rows, pressed)
}
pub fn list_height(f: &Typography, rows: &[Row]) -> f32 {
    parts::list_height(f, rows, FULL)
}

/// The name over a list, its line's top at `y`.
pub fn label(cv: &mut Canvas, f: &Typography, text: &str, x: f32, y: f32) {
    parts::note(cv, f, text, x, y, FULL);
}
