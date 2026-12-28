//! Exercise the same renderer and fonts through a size switch and back. Each app's test
//! holds its normal look lock. Optionally keep the scanouts for compare_faceplate.py.
use violet::faceplate::look::{settings_from, wear, Settings};
use violet::{Canvas, H, W};

fn capture(pass: &str, app: &str, form: &str, scale: &str, cv: &Canvas) {
    if let Some(out) = std::env::var_os("VIOLET_APPEARANCE_CAPTURES") {
        let dir = std::path::PathBuf::from(out).join(pass);
        std::fs::create_dir_all(&dir).unwrap();
        let bytes: Vec<u8> = cv.px.iter().flat_map(|pixel| pixel.to_le_bytes()).collect();
        std::fs::write(dir.join(format!("{app}-{form}-{}.bgra", scale.trim_end_matches('%'))), bytes).unwrap();
    }
}

pub fn verify(app: &str, mut draw: impl FnMut(&mut Canvas)) {
    for (form, theme) in [("faceplate", "ivory"), ("studio", "studio")] {
        let mut render = |scale: &str| {
            // Freeze animated artwork (notably Music's Studio genre sketches) so a change
            // of animation frame cannot be mistaken for a text layout difference.
            wear(settings_from(&[("form", form), ("theme", theme), ("typeScale", scale), ("reduce", "on")]));
            let mut cv = Canvas::new(W, H);
            draw(&mut cv);
            cv
        };
        for (scale, other) in [("90%", "100%"), ("100%", "125%"), ("125%", "90%")] {
            let before = render(scale);
            assert!(before.px[..] != render(other).px[..], "{app} {form}: {scale} and {other} look identical");
            let after = render(scale);
            assert!(before.px[..] == after.px[..], "{app} {form}: {scale} changed on return");
            capture("before", app, form, scale, &before);
            capture("after", app, form, scale, &after);
        }
    }
    wear(Settings::default());
}
