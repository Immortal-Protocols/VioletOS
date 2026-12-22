//! Bake the single-line Studio actions used by the system clipboard.
//! cargo run --manifest-path apps/Cargo.toml -p violet --example edit_art -- runtime/open/edit-art.bin
use violet::{
    faceplate::{self as fp, studio, Typography},
    Canvas,
};

fn main() {
    let fonts = Typography::load();
    let style = fp::look::STUDIO_TYPE.body;
    let mut widths = Vec::new();
    let mut offsets = Vec::new();
    let mut runs = Vec::new();
    for label in [
        "Select All",
        "Copy",
        "Copy All",
        "Cut",
        "Paste",
        "undo",
        "more",
    ] {
        let mut cv = Canvas::new(144, 40);
        let width = match label {
            "undo" | "more" => {
                fp::drawing(
                    &mut cv,
                    fp::art::line(label),
                    26.,
                    0.,
                    20.,
                    1.65,
                    studio::GROUND,
                );
                20.
            }
            _ => {
                let w = fonts.width(style, label);
                fonts.label(&mut cv, style, label, 36. - w * 0.5, 0., studio::GROUND);
                w
            }
        };
        assert!(width <= 71.);
        widths.push(width.ceil() as u8 * 2);
        // One offset per scanline, followed by lossless (length, ink) runs.
        for row in cv.px.chunks_exact(144) {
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
