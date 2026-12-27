//! A fixed-size title card for the development handset. One byte per pixel
//! and a 256-entry BGRX palette. No dimensions or offsets from the app.
const WIDTH: usize = 720;
const ROWS: usize = 1528;
const PALETTE: usize = 256 * 4;
pub const BYTES: usize = PALETTE + WIDTH * ROWS;

pub fn draw(bytes: &[u8], surface: &mut [u32]) -> bool {
    if bytes.len() != BYTES || surface.len() != WIDTH * ROWS {
        return false;
    }
    let (colors, pixels) = bytes.split_at(PALETTE);
    let mut palette = [0u32; 256];
    for (dst, c) in palette.iter_mut().zip(colors.chunks_exact(4)) {
        *dst = u32::from_le_bytes([c[0], c[1], c[2], 255]);
    }
    for (out, &index) in surface.iter_mut().zip(pixels) {
        *out = palette[index as usize];
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_only_app_rows_in_order_and_forces_opaque() {
        let mut bytes = vec![0; BYTES];
        bytes[1020..1024].copy_from_slice(&[10, 20, 30, 0]);
        bytes[PALETTE] = 255;
        bytes[BYTES - 1] = 255;
        let mut screen = vec![13; WIDTH * 1600];
        assert!(draw(&bytes, &mut screen[72 * WIDTH..]));
        assert!(screen[..72 * WIDTH].iter().all(|&v| v == 13));
        assert_eq!(screen[72 * WIDTH], 0xff1e140a);
        assert_eq!(screen[72 * WIDTH + 1], 0xff000000);
        assert_eq!(screen.last(), Some(&0xff1e140a));
    }

    #[test]
    fn malformed_card_or_target_leaves_screen_untouched() {
        let bytes = vec![0; BYTES + 1];
        let mut screen = vec![7; WIDTH * ROWS];
        assert!(!draw(&bytes, &mut screen));
        assert!(!draw(&bytes[..BYTES-1], &mut screen));
        assert!(!draw(&bytes[..BYTES], &mut screen[1..]));
        assert!(screen.iter().all(|&v| v == 7));
    }
}
