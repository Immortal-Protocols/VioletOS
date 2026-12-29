//! What the pages of My Violet are drawn with (companion/mac/taste/os-store, v13/hub.css and v12/look.css for the measures): rows 8 from the
//! glass and 4 apart, what is said in them 24 in. Their tones are violet::shop's, which the page of an app one made has in the App Store too.
use std::sync::OnceLock;
use std::time::Instant;
use violet::{
    faceplate::{self as fp, focus, sets, studio as st, touch::Pressed, Style, Typography, SCALE},
    http::inflate_zlib_with_limit,
    shop::parts as p,
    Canvas, Color, Rect,
};

pub use p::{body, thin, title};

// The rules of room are the whole phone's (faceplate/studio.rs): a row of one line, what is said in it from its edges and after its sign, between two rows and two groups, and under
// the name of one.
pub use st::{APART, BESIDE, GAP, IN, LINE_H as ROW, ROW_RADIUS as ROW_CORNER, UNDER};
pub const X: f32 = st::EDGE;
pub const W: f32 = 360.0 - 2.0 * X;

pub use violet::shop::tones::{between, Tones, DARK, LIGHT};

pub fn dark() -> bool {
    fp::look().settings.dark_appearance()
}
pub fn still() -> bool {
    fp::look().settings.is("reduce", "on")
}
pub fn tones(dark: bool) -> &'static Tones {
    if dark { &DARK } else { &LIGHT }
}

/// A line from the left, cut where `w` ends.
pub fn words(cv: &mut Canvas, f: &Typography, text: &str, x: f32, top: f32, w: f32, ink: Color) {
    p::words(cv, f, text, x, top, w, ink);
}
/// A line that ends at `right`.
pub fn ends(cv: &mut Canvas, f: &Typography, style: Style, text: &str, right: f32, top: f32, ink: Color) {
    f.label_end(cv, style, text, right, top, ink);
}

/// The way back: a round key 44 across with its line sign, in one grey whatever passes under it, and nothing round it.
pub fn back(cv: &mut Canvas, t: &Tones, [x, y, ..]: [f32; 4], pressed: Pressed) {
    let (cx, cy, r) = pressed.circle(x + 22.0, y + 22.0, 22.0);
    cv.circle(cx * SCALE, cy * SCALE, r * SCALE, between(t.tile, t.down, pressed.tone));
    let side = 21.0 * pressed.scale(44.0, 44.0);
    p::icon_about(cv, "left", [cx, cy], side, 1.6, t.ink);
}

/// A sign of the marker in a row, `at` seconds after its page came up: it moves a little, and rests.
pub fn sign(cv: &mut Canvas, t: &Tones, name: &str, x: f32, y: f32, at: f64) {
    match OWN.iter().position(|n| *n == name) {
        Some(n) => own_sign(cv, t, n, x, y, at),
        None => p::sign(cv, name, x, y, SIGN, at, still(), t.mark),
    }
}
pub const SIGN: f32 = 28.0;

/// The signs the toolkit does not have, in the same hand: Chrome's own pixels of the canvas's drawings (v10/marks.js, v11/signs.js, and
/// v13/hub.js for the laptop), made as tools/render_signs.mjs makes the stores' signs. Three frames of each, the first at rest, each a box
/// of 56 by 56 pixels with a byte for one.
const OWN: [&str; 4] = ["battery", "drive", "model", "laptop"];
const FRAMES: usize = 3;
fn own_sign(cv: &mut Canvas, t: &Tones, n: usize, x: f32, y: f32, at: f64) {
    const SIDE: usize = (SIGN * SCALE) as usize;
    const SIZE: usize = SIDE * SIDE;
    static ALL: OnceLock<Vec<u8>> = OnceLock::new();
    // (with an icon set of the OS Store on the phone it is that set's, if it has one)
    if let Some(of) = sets::on().filter(|of| sets::has(of, OWN[n])) {
        let moves = if still() { 0 } else { p::boils(at, sets::MOVES) };
        sets::draw(cv, of, OWN[n], sets::Pose::Moves(moves), x * SCALE, y * SCALE, SIGN * SCALE, t.mark);
        return;
    }
    let all = ALL.get_or_init(|| inflate_zlib_with_limit(include_bytes!("../signs-56.bin"), OWN.len() * FRAMES * SIZE).unwrap_or_default());
    let frame = n * FRAMES + if still() { 0 } else { p::boils(at, FRAMES) };
    let (left, top) = ((x * SCALE).round() as i32, (y * SCALE).round() as i32);
    for (row, line) in all.get(frame * SIZE..(frame + 1) * SIZE).unwrap_or(&[]).chunks_exact(SIDE).enumerate() {
        cv.blend_row(left, top + row as i32, line, t.mark);
    }
}

// ---------------------------------------------------------------- words that change

/// Where a line stands from the point it is given.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum From {
    Middle,
    Right,
}

/// One line whose words change: the old ones go out of focus as the new ones come into it, on the same spot.
#[derive(Clone, Debug, Default)]
pub struct Say {
    now: String,
    was: String,
    began: Option<Instant>,
}
const SWAPS: f32 = 0.22;
pub const BLUR: f32 = 5.0;

impl Say {
    /// It says `text` from now on; at once the first time, and for somebody who wants nothing to move.
    pub fn set(&mut self, text: &str, now: Instant) {
        if self.now == text {
            return;
        }
        let first = self.now.is_empty() && self.was.is_empty();
        self.was = std::mem::replace(&mut self.now, text.into());
        self.began = (!first && !still()).then_some(now);
    }
    pub fn moving(&self, now: Instant) -> bool {
        self.began.is_some_and(|b| now.saturating_duration_since(b).as_secs_f32() < SWAPS)
    }
    /// What it said before and what it says now, and how much of the second is there.
    pub fn both(&self, now: Instant) -> (&str, &str, f32) {
        let k = self.began.map_or(1.0, |b| (now.saturating_duration_since(b).as_secs_f32() / SWAPS).clamp(0.0, 1.0));
        (&self.was, &self.now, k * k * (3.0 - 2.0 * k))
    }
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, cv: &mut Canvas, f: &Typography, style: Style, from: From, x: f32, top: f32, w: f32, ink: Color, now: Instant) {
        let (was, is, k) = self.both(now);
        if k < 1.0 {
            line(cv, f, style, was, from, x, top, w, ink, 1.0 - k);
        }
        line(cv, f, style, is, from, x, top, w, ink, k);
    }
}

/// A line of words, `seen` of it there: out of focus as it comes and goes.
#[allow(clippy::too_many_arguments)]
pub fn line(cv: &mut Canvas, f: &Typography, style: Style, text: &str, from: From, x: f32, top: f32, w: f32, ink: Color, seen: f32) {
    if text.is_empty() || seen <= 0.0 {
        return;
    }
    let text = f.fit(style, text, w);
    let wide = f.width(style, &text);
    let x = match from {
        From::Middle => ((x - wide / 2.0) * SCALE).round() / SCALE,
        From::Right => x - wide,
    };
    if seen >= 1.0 {
        f.label(cv, style, &text, x, top, ink);
        return;
    }
    let room: Rect = st::rect(x - 2.0, top - 1.0, wide + 4.0, style.line + 2.0);
    focus::soft(cv, room, BLUR * (1.0 - seen), seen, ink, |own, dx, dy| {
        f.label(own, style, &text, x + dx as f32 / SCALE, top + dy as f32 / SCALE, 0xFFFF_FFFF);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use violet::faceplate::look;

    /// Each of them is there, stays in its box, moves for two seconds, and stands again as it did.
    #[test]
    fn the_signs_of_the_rows() {
        let _held = look::hold_worn();
        for worn in ["marker", "thread"] {
            look::wear(look::settings_from(&[("form", "studio"), ("iconTheme", worn)]));
            for name in OWN.into_iter().chain(["four", "look", "time", "system"]) {
                let shot = |at: f64| {
                    let mut cv = Canvas::new(80, 80);
                    cv.px.fill(0xFFFF_FFFF);
                    sign(&mut cv, &LIGHT, name, 6.0, 6.0, at);
                    cv
                };
                let ink = |cv: &Canvas, x: i32, y: i32| cv.get(x, y) & 0xFF < 0x80;
                let (rest, moved) = (shot(9.0), shot(0.2));
                let lit = (0..80 * 80).filter(|i| ink(&rest, i % 80, i / 80)).count();
                assert!(lit > 150, "{worn} {name}: {lit}");
                assert!((0..80).all(|i| [(i, 8), (i, 71), (8, i), (71, i)].iter().all(|(x, y)| !ink(&rest, *x, *y))), "{worn} {name} leaves its box");
                assert!(rest.px[..] == shot(20.0).px[..] && (worn != "marker" || rest.px[..] != moved.px[..]), "{worn} {name}");
            }
        }
        look::wear(look::Settings::default());
    }
}
