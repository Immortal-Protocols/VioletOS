//! Bake the edit menu from the Studio type and line artwork. From the repo root,
//! cargo run --manifest-path apps/Cargo.toml -p violet --example edit_art -- runtime/open/edit-art.bin
use violet::{
    faceplate::{self as fp, studio, Style, Typography},
    Canvas,
};

fn main() {
    let fonts = Typography::load();
    let style = Style {
        size: 15.,
        ..fp::look::STUDIO_TYPE.body
    };
    let mut widths = Vec::new();
    let mut offsets = Vec::new();
    let mut runs = Vec::new();
    for (symbol, label) in [
        ("", "Select All"),
        ("", "Copy"),
        ("", "Copy All"),
        ("", "Cut"),
        ("", "Paste"),
        ("", "Undo"),
        ("more", ""),
        ("chevron-right", ""),
        ("chevron-left", ""),
        ("copy", "Copy"),
        ("paste", "Paste"),
    ] {
        let mut cv = Canvas::new(160, 44);
        let glyph = if symbol.is_empty() { 0. } else { 20. };
        let pad = if glyph > 0. && !label.is_empty() { 5. } else { 0. };
        let width = fonts.width(style, label) + glyph + pad;
        assert!(width <= 80.);
        let x = (40. - width * 0.5).round();
        if glyph > 0. {
            let ops: &[(char, &[f32])] = match symbol {
                "paste" => &[
                    ('r', &[5., 4.5, 14., 16., 2.5]),
                    ('r', &[9., 2.5, 6., 4., 1.5]),
                    ('l', &[9., 11., 15., 11.]),
                    ('l', &[9., 15., 13., 15.]),
                ],
                _ => fp::art::line(symbol),
            };
            let size = if symbol.starts_with("chevron") { 15. } else { glyph };
            fp::drawing(
                &mut cv,
                ops,
                x + (glyph - size) / 2.,
                (22. - size) / 2.,
                size,
                1.45,
                studio::GROUND,
            );
        }
        if !label.is_empty() {
            fonts.label(&mut cv, style, label, x + glyph + pad, 1., studio::GROUND);
        }
        widths.push((width.ceil() as u8) * 2);
        // One offset per scanline, followed by lossless (length, ink) runs.
        for row in cv.px.chunks_exact(160) {
            offsets.extend_from_slice(&u16::try_from(runs.len()).unwrap().to_le_bytes());
            let mut start = 0;
            while start < row.len() {
                let ink = row[start] as u8;
                let n = row[start..].iter().take_while(|c| **c as u8 == ink).count();
                runs.extend_from_slice(&[n as u8, ink]);
                start += n;
            }
        }
    }
    widths.extend(offsets);
    widths.extend(runs);
    std::fs::write(std::env::args().nth(1).unwrap(), widths).unwrap();
}
