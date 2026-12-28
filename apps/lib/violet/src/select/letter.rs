//! A letter over the finger (495 of the canvas), in the place of the lens: whoever has it from the OS Store (`fp.lens` = `letter`). The owner, 26 December, of the letter over a key of the keyboard and of this one: liked, and "without the
//! foot". It is no glass: one soft shape in one tone, and in it the line one is in, set larger, with what is taken and the place that is meant. It stands where the lens stands, as large and as long, so whoever says what is drawn
//! anew (`Take::boxes`) says the same of both.
use super::Text;
use crate::{
    canvas::mix_w,
    dusk,
    faceplate::{self as fp, Style, Typography, SCALE},
    Canvas, Color, Rect,
};

/// Its corner; and what runs out of it goes softly over so much, from here on inwards.
const ROUND: f32 = 21.0;
const SOFT: f32 = 16.0;
const IN: f32 = 5.0;
/// Its ground, what is taken on it, the letters, the place that is meant.
struct Tones {
    head: Color,
    taken: Color,
    ink: Color,
    place: Color,
}
const LIGHT: Tones = Tones { head: 0xFFDE_DEDE, taken: 0xFFC4_C4C4, ink: 0xFF0F_0F0F, place: 0xFF00_0000 };
const DARK: Tones = Tones { head: dusk::own(0x30_3030), taken: dusk::own(0x4C_4C4C), ink: dusk::own(0xEC_ECEC), place: dusk::own(0xFF_FFFF) };

/// What it shows: line `n` of the text, the place in it over the finger (`at`, points from the line's beginning), what of the line is taken, and where in it the caret or an end of that stands.
pub(super) struct Shows {
    pub n: usize,
    pub at: f32,
    pub taken: Option<(f32, f32)>,
    pub ends: [Option<f32>; 2],
}

/// Draw it in the box `[left, top, right, foot]` (device pixels), everything in it `times` as large. (How much of it is there is the caller's: `as_one`.)
pub(super) fn letter(cv: &mut Canvas, f: &Typography, t: &Text, shows: &Shows, [l, top, r, foot]: [f32; 4], times: f32, night: bool) {
    let tones = if night { &DARK } else { &LIGHT };
    let room = Rect::new(l.round() as i32, top.round() as i32, r.round() as i32, foot.round() as i32);
    cv.soft_rect(room, (ROUND * SCALE).min(room.height() as f32 / 2.0), tones.head);
    let large = Style { size: t.style.size * times, line: t.style.line * times, ..t.style };
    let clip = cv.clip();
    // (inside its round corners: a line is lower than they are)
    let inner = Rect::new(room.x0 + fp::px(IN), room.y0, room.x1 - fp::px(IN), room.y1).intersect(clip);
    if inner.is_empty() {
        return;
    }
    cv.set_clip(inner);
    let left = fp::snap((l + r) / 2.0 / SCALE - shows.at * times);
    let y = fp::snap(((top + foot) / SCALE - large.line) / 2.0);
    if let Some((a, b)) = shows.taken {
        cv.fill(fp::bounds(left + a * times, y, (b - a) * times, large.line), tones.taken);
    }
    f.label(cv, large, &t.shown(shows.n), left, y, tones.ink);
    for at in shows.ends.into_iter().flatten() {
        cv.fill(fp::bounds(fp::snap(left + at * times - 1.0), y, 2.0, large.line), tones.place);
    }
    let (soft, head) = (fp::px(SOFT), cv.toned(tones.head));
    // (the rows of its line alone: over and under them its corners are round)
    for y in fp::px(y).max(inner.y0)..fp::px(y + large.line).min(inner.y1) {
        for i in 0..soft {
            let w = 256 - (256 * i / soft) as u32;
            for x in [room.x0 + fp::px(IN) + i, room.x1 - fp::px(IN) - 1 - i] {
                if x >= inner.x0 && x < inner.x1 {
                    let p = &mut cv.px[y as usize * cv.w + x as usize];
                    if *p & 0xFF_FFFF != head & 0xFF_FFFF {
                        *p = mix_w(*p, head, w) | 0xFF00_0000;
                    }
                }
            }
        }
    }
    cv.set_clip(clip);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::select::Line;

    /// It is one shape in one tone, light and dark; the place that is meant stands in its middle; nothing of the line stands out of it, not even at its corners; and what is under it does not show through. (SELECT_SHOTS=DIR: DIR/letter-*.ppm)
    #[test]
    fn the_letter_stands_in_its_shape_with_the_place_in_the_middle() {
        let f = Typography::load();
        let said = "The pump behind the school works again and is loud";
        let lines = [Line { from: 0, to: said.len(), x: 24.0, y: 120.0 }];
        let style = Style { mono: false, size: 17.0, line: 24.0, weight: 400, tracking_em: 0.0, uppercase: false };
        let t = Text::read(1, said, &lines, style, [0.0, 0.0, 360.0, 200.0]);
        for (night, ground) in [(false, 0xFFFF_FFFFu32), (true, 0xFF00_0000)] {
            for (n, until) in ["The pu", "The pump behind", said].into_iter().enumerate() {
                let at = f.width(style, until);
                let mut cv = Canvas::new(720, 400);
                cv.fill(cv.bounds(), ground);
                f.label(&mut cv, style, said, 24.0, 120.0, if night { 0xFFFF_FFFF } else { 0xFF00_0000 });
                let page = cv.px.to_vec();
                let b = [236.0, 118.0, 484.0, 210.0];
                letter(&mut cv, &f, &t, &Shows { n: 0, at, taken: Some((at - 40.0, at)), ends: [Some(at), None] }, b, 1.25, night);
                let mut shape = Canvas::new(720, 400);
                shape.fill(shape.bounds(), ground);
                shape.soft_rect(Rect::new(236, 118, 484, 210), ROUND * SCALE, 0xFF80_8080);
                for (i, (p, was)) in cv.px.iter().zip(&page).enumerate() {
                    assert!(p == was || shape.px[i] & 0xFF_FFFF != ground & 0xFF_FFFF, "{n}: a pixel at {} {} is out of it", i % 720, i / 720);
                }
                let mid = cv.px[164 * 720 + 360] & 0xFF_FFFF;
                assert_eq!(mid, if night { 0xFF_FFFF } else { 0 }, "{n}: the place is in the middle");
                assert_eq!(cv.px[164 * 720 + 238] & 0xFF, if night { 0x30 } else { 0xDE }, "its ends are its own tone");
                if let Ok(dir) = std::env::var("SELECT_SHOTS") {
                    let mut out = b"P6 720 400 255\n".to_vec();
                    out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
                    std::fs::write(format!("{dir}/letter-{n}{}.ppm", if night { "-dark" } else { "" }), out).unwrap();
                }
            }
        }
    }
}
