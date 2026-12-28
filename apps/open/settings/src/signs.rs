//! The signs of Settings' rows, in the marker's hand: wifi, battery, a plug, a key ... (companion/mac/taste/os-store, v10/marks.js and
//! v11/signs.js, v22/settings/signs.js). They are Chrome's own pixels at the one size a row draws them (34 points), as the stores' signs are:
//! `node tools/render_signs.mjs settings` writes signs-68.bin (and the finger that fills, larger) in the format marks.rs of the toolkit describes
//! (MKP2), three frames each: at rest, and twice no farther than half a point from there. On the first page they move as the stores' signs do
//! (`violet::shop::parts::boils`): six steps a second, for two seconds after it came up, and then they stand. On the pages over it they stand: a page that comes from the side would seem to
//! shift as it comes to rest. With an icon set of the OS Store on the phone they are that set's.
use violet::{
    faceplate::{line, sets, SCALE},
    shop::parts::boils,
    Canvas, Color,
};

/// How large a sign is in a row (points), and the finger that fills while it is learned.
pub const SIDE: f32 = 34.0;
pub const LARGE: f32 = 168.0;

struct Film {
    name: &'static str,
    /// Where its picture begins, from the sign's own corner, and how large it is (device pixels).
    at: (i32, i32),
    w: usize,
    h: usize,
    frames: Vec<u16>,
    cover: Vec<u8>,
}

fn films(file: &'static [u8]) -> Vec<Film> {
    let word = |i: usize| file.get(i..i + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]));
    let (mut out, mut i) = (Vec::new(), 6);
    for _ in 0..if file.starts_with(b"MKP2") { word(4) } else { 0 } {
        let n = file.get(i).map_or(0, |n| *n as usize);
        let name = file.get(i + 1..i + 1 + n).and_then(|b| std::str::from_utf8(b).ok()).unwrap_or("");
        i += 1 + n;
        let (x, y, w, h, count) = (word(i + 2) as i16, word(i + 4) as i16, word(i + 6) as usize, word(i + 8) as usize, word(i + 10) as usize);
        let frames = (0..count).map(|k| word(i + 14 + 2 * k)).collect();
        i += 14 + 2 * count;
        let len = word(i) as usize | (word(i + 2) as usize) << 16;
        let Some(cover) = file.get(i + 4..i + 4 + len).and_then(|z| miniz_oxide::inflate::decompress_to_vec(z).ok()) else { break };
        i += 4 + len;
        out.push(Film { name, at: (x.into(), y.into()), w, h, frames, cover });
    }
    out
}

type Films = std::sync::OnceLock<Vec<Film>>;

/// The sign `name` with its left top at (x, y), `t` seconds after its page came up. False: there is none of that name.
pub fn draw(cv: &mut Canvas, name: &str, x: f32, y: f32, t: f64, ink: Color) -> bool {
    static ROWS: Films = Films::new();
    if worn(cv, name, x, y, SIDE, t, ink) {
        return true;
    }
    if name == "wifi" {
        // (the phone's one drawing of it, as in the line at the top: 28 December, the owner, "our wifi icon looks bad". It stands still)
        let side = 32.0;
        line::wifi_in(cv, x + (SIDE - side) / 2.0, y + (SIDE - side) / 2.0, side, ink, line::Wifi::On(3));
        return true;
    }
    draw_of(ROWS.get_or_init(|| films(include_bytes!("../signs-68.bin"))), cv, name, x, y, t, ink)
}
/// The same large, of which there is the finger alone.
pub fn draw_large(cv: &mut Canvas, x: f32, y: f32, t: f64, ink: Color) {
    static FINGER: Films = Films::new();
    let _ = worn(cv, "finger", x, y, LARGE, t, ink) || draw_of(FINGER.get_or_init(|| films(include_bytes!("../finger-336.bin"))), cv, "finger", x, y, t, ink);
}
/// The sign of the icon set that is on the phone. False: none is, or it has none of that name.
fn worn(cv: &mut Canvas, name: &str, x: f32, y: f32, side: f32, t: f64, ink: Color) -> bool {
    sets::on().is_some_and(|of| sets::draw(cv, of, name, sets::Pose::Moves(boils(t, sets::MOVES)), x * SCALE, y * SCALE, side * SCALE, ink))
}
fn draw_of(all: &[Film], cv: &mut Canvas, name: &str, x: f32, y: f32, t: f64, ink: Color) -> bool {
    let Some(f) = all.iter().find(|f| f.name == name) else { return false };
    let size = f.w * f.h;
    let cover = f.frames.get(boils(t, f.frames.len())).and_then(|&k| f.cover.get(k as usize * size..(k as usize + 1) * size));
    let (left, top) = ((x * SCALE).round() as i32 + f.at.0, (y * SCALE).round() as i32 + f.at.1);
    for (row, line) in cover.unwrap_or(&[]).chunks_exact(f.w.max(1)).enumerate() {
        cv.blend_row(left, top + row as i32, line, ink);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sign_a_row_asks_for_is_there_and_moves_and_rests() {
        let _held = violet::faceplate::look::hold_worn();
        for name in ["wifi", "bluetooth", "bars", "relay", "vpn", "sun", "home", "volume", "model", "lock", "finger", "key", "shield", "cable", "four", "battery", "drive", "update", "clock", "info", "hotspot", "plane", "place", "mic", "camera", "globe", "keyboard", "mouse", "headphones", "loudspeaker"] {
            let shot = |t: f64| {
                let mut cv = Canvas::new(120, 120);
                assert!(draw(&mut cv, name, 13.0, 13.0, t, 0xFFFF_FFFF), "{name}");
                cv.px.to_vec()
            };
            let (a, b) = (shot(0.0), shot(0.2));
            assert!(a.iter().filter(|p| **p & 0xff > 0x80).count() > 150, "{name} is drawn");
            if name == "wifi" {
                assert!(a == b, "it is the line's own sign, and stands");
                continue;
            }
            assert!(a != b, "{name} moves");
            assert_eq!(b, shot(0.32), "{name}: six steps a second");
            assert_eq!(a, shot(0.55), "{name}: and is where it was");
            assert!(a == shot(2.05) && a == shot(9.2), "{name}: after two seconds it stands");
        }
        assert!(!draw(&mut Canvas::new(8, 8), "nothing of the kind", 0.0, 0.0, 0.0, 0));
    }
}
