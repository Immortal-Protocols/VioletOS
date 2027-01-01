//! Letters for Python apps, drawn on the phone. `violet_font.bin` there holds their sizes and places and two
//! small fonts of only these letters (tools/build_python_package.py `phone_font`): the drawn letters, by the
//! same rasterizer at the same sizes, were 2.2 MB of every image and of every Python app that wrote text.
use std::sync::OnceLock;

/// The font of a weight, parsed from `file` when its first letter is drawn. None if it is no font.
fn font(bold: bool, file: &[u8]) -> Option<&'static fontdue::Font> {
    static FONTS: [OnceLock<Option<fontdue::Font>>; 2] = [OnceLock::new(), OnceLock::new()];
    FONTS[bold as usize].get_or_init(|| load(file)).as_ref()
}

fn load(bytes: &[u8]) -> Option<fontdue::Font> {
    fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default()).ok()
}

/// A letter's coverage, a byte a pixel, rows top to bottom: into `out` if it is exactly `len` bytes.
fn draw(font: &fontdue::Font, letter: u32, size: u16, out: &mut [u8]) -> bool {
    let Some(letter) = char::from_u32(letter) else { return false };
    let at = font.metrics(letter, size as f32);
    if at.width * at.height != out.len() {
        return false;
    }
    out.copy_from_slice(&font.rasterize(letter, size as f32).1);
    true
}

// _violet_font.c holds `file` and `out`, `len` bytes of its own, until return.
#[no_mangle]
pub unsafe extern "C" fn violet_font_draw(bold: bool, file: *const u8, file_len: usize, size: u16, letter: u32, out: *mut u8, len: usize) -> bool {
    font(bold, std::slice::from_raw_parts(file, file_len))
        .is_some_and(|font| draw(font, letter, size, std::slice::from_raw_parts_mut(out, len)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_letter_fills_exactly_the_space_its_place_gives() {
        let font = load(include_bytes!("../fonts/Go-Regular.ttf")).unwrap();
        let at = font.metrics('g', 40.0);
        let mut out = vec![0; at.width * at.height];
        assert!(draw(&font, 'g' as u32, 40, &mut out));
        assert_eq!(out, font.rasterize('g', 40.0).1);
        out.push(7);
        assert!(!draw(&font, 'g' as u32, 40, &mut out));
        assert!(!draw(&font, 0xd800, 40, &mut out));
        assert_eq!(out.last(), Some(&7));
    }
}
