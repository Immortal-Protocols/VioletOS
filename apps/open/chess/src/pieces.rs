//! The pieces as round 41 draws them (os/apps/chess.js `sketch`, the default of `chessPieces`): one line
//! figure each on 24, filled white or black, roughened by a turbulence that displaces it; White traced a
//! second time a hair apart. (9 Dec, faceplate 3c69650, the owner: "too rough ... just make them black":
//! the turbulence slower and lighter, .2 and .7 for .32 and 1.2, and Black solid ink, nothing inside.) A filter of the browser's (feTurbulence, feDisplacementMap) makes the line what it is,
//! so the figures are the browser's own pixels: tools/chess_pieces.mjs draws every figure at every size the
//! game shows it, in Studio and in Faceplate's form, and tools/chess_pieces.py keeps each as a premultiplied
//! grey and a coverage per device pixel (apps/open/chess/pieces.bin, 64 figures, about 56 KB, 10 KB packed).
//!
//! At rest a figure is set on the device pixels the browser set it on: its box's top-left floored to a whole
//! device pixel, plus the offset the picture was read at, exactly. A figure on its way (gliding, carried,
//! going back, taken and going small) is its picture scaled, read between pixels: as the browser shows a
//! figure whose `scale` moves (it is a layer of its own, `will-change: transform`: the picture drawn once and
//! scaled, not drawn again at each size).
use std::sync::OnceLock;
use violet::{Canvas, Color};

const DATA: &[u8] = include_bytes!("../pieces.bin");

/// Where a figure stands, which says its size: on the board, the king in a side's bar (32), what a side has
/// taken (16), and in the sheet of what a pawn becomes (48).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Set {
    Board = 0,
    Bar = 1,
    Took = 2,
    Pick = 3,
}

struct Picture {
    /// 0 Studio, 1 Faceplate's own form.
    form: u8,
    set: u8,
    piece: u8,
    /// The box's side in device px.
    side: f32,
    /// The picture's top-left from the box's top-left floored to a whole device pixel.
    dx: i32,
    dy: i32,
    /// Where the box stood past a whole device pixel when it was drawn.
    phase: (f32, f32),
    w: usize,
    h: usize,
    /// Premultiplied grey and coverage, row by row.
    px: Vec<[u8; 2]>,
}

fn pictures() -> &'static [Picture] {
    static ALL: OnceLock<Vec<Picture>> = OnceLock::new();
    ALL.get_or_init(|| parse(DATA))
}

fn parse(data: &[u8]) -> Vec<Picture> {
    let mut out = Vec::new();
    if data.len() < 6 || &data[..4] != b"CHP1" {
        return out;
    }
    let u16_at = |i: usize| u16::from_le_bytes([data[i], data[i + 1]]);
    let count = u16_at(4) as usize;
    let mut i = 6;
    for _ in 0..count {
        let (form, set, piece) = (data[i], data[i + 1], data[i + 2]);
        let side = u16_at(i + 3) as f32 / 100.0;
        let phase = (data[i + 5] as f32 / 100.0, data[i + 6] as f32 / 100.0);
        let (dx, dy) = (u16_at(i + 7) as i16 as i32, u16_at(i + 9) as i16 as i32);
        let (w, h) = (u16_at(i + 11) as usize, u16_at(i + 13) as usize);
        let len = u32::from_le_bytes([data[i + 15], data[i + 16], data[i + 17], data[i + 18]]) as usize;
        i += 19;
        let mut px = Vec::with_capacity(w * h);
        for run in data[i..i + len].chunks_exact(3) {
            px.extend(std::iter::repeat_n([run[1], run[2]], run[0] as usize));
        }
        i += len;
        out.push(Picture { form, set, piece, side, dx, dy, phase, w, h, px });
    }
    out
}

/// The picture of `piece` for a box `side` device px across: the one drawn for this form and place, else the
/// same place in the other form, else the board's (scaled).
fn picture(piece: u8, studio: bool, set: Set) -> Option<&'static Picture> {
    let form = if studio { 0 } else { 1 };
    let all = pictures();
    let find = |f: u8, s: Set| all.iter().find(|p| p.piece == piece && p.form == f && p.set == s as u8);
    find(form, set).or_else(|| find(1 - form, set)).or_else(|| find(form, Set::Board))
}

/// Is there a picture of every figure at every place in both forms.
#[cfg(test)]
pub fn complete() -> bool {
    [0u8, 1].iter().all(|&form| {
        [(Set::Board, "prnbqkPRNBQK"), (Set::Bar, "kK"), (Set::Took, "qrbnpQRBNP"), (Set::Pick, "qrbnQRBN")]
            .iter()
            .all(|(set, pieces)| pieces.bytes().all(|c| pictures().iter().any(|p| p.form == form && p.set == *set as u8 && p.piece == c)))
    })
}

/// The side of the box a figure was drawn in at a place, in logical px (the board's as the browser lays it
/// out: 82 % of a square, on its grid of 1/64 px).
pub fn side_of(cell: f32) -> f32 {
    (cell * 0.82 * 64.0).floor() / 64.0
}

/// Draw `piece` in its box of `side` logical px whose top-left is (x, y), at `scale` round the box's middle,
/// `seen` of it (1 whole, 0 gone).
#[allow(clippy::too_many_arguments)]
pub fn draw(cv: &mut Canvas, piece: u8, studio: bool, set: Set, x: f32, y: f32, side: f32, scale: f32, seen: f32) {
    let Some(p) = picture(piece, studio, set) else { return };
    let s = violet::faceplate::SCALE;
    let (bx, by, bs) = (x * s, y * s, side * s);
    if seen <= 0.0 {
        return;
    }
    if (scale - 1.0).abs() < 1e-4 && (bs - p.side).abs() < 0.02 && seen >= 1.0 {
        blit(cv, p, bx.floor() as i32 + p.dx, by.floor() as i32 + p.dy);
    } else {
        // the picture scaled round the box's middle: k device px of the box for each of the picture's
        let k = bs * scale / p.side;
        let (ox, oy) = (bx + bs / 2.0 - bs * scale / 2.0, by + bs / 2.0 - bs * scale / 2.0);
        scaled(cv, p, ox, oy, k, seen);
    }
}

/// Over what is there: grey + what is there × (1 − coverage), as the browser lays a layer over its page. On a dark page the figures are drawn with a white pencil on black (`dark`): line and
/// paper change places.
#[inline]
fn over(under: Color, g: u32, a: u32, dark: bool) -> Color {
    let g = if dark { a.saturating_sub(g) * 0xF2 / 255 } else { g };
    let lay = |c: u32| (g + (c * (255 - a) + 127) / 255).min(255);
    0xff00_0000 | lay((under >> 16) & 255) << 16 | lay((under >> 8) & 255) << 8 | lay(under & 255)
}

fn blit(cv: &mut Canvas, p: &Picture, x0: i32, y0: i32) {
    let (clip, dark) = (cv.clip(), cv.is_dark());
    let w = cv.w;
    for j in 0..p.h {
        let y = y0 + j as i32;
        if y < clip.y0 || y >= clip.y1 {
            continue;
        }
        for i in 0..p.w {
            let x = x0 + i as i32;
            if x < clip.x0 || x >= clip.x1 {
                continue;
            }
            let [g, a] = p.px[j * p.w + i];
            if a == 0 {
                continue;
            }
            let at = y as usize * w + x as usize;
            cv.px[at] = over(cv.px[at], g as u32, a as u32, dark);
        }
    }
}

/// The picture with its box's top-left at (ox, oy) device px, `k` times its size, read between its pixels.
fn scaled(cv: &mut Canvas, p: &Picture, ox: f32, oy: f32, k: f32, seen: f32) {
    // a pixel of the picture covers, in its box, [dx + i − phase, dx + i + 1 − phase)
    let (left, top) = (p.dx as f32 - p.phase.0, p.dy as f32 - p.phase.1);
    let (clip, dark) = (cv.clip(), cv.is_dark());
    let x0 = ((ox + left * k).floor() as i32 - 1).max(clip.x0);
    let y0 = ((oy + top * k).floor() as i32 - 1).max(clip.y0);
    let x1 = ((ox + (left + p.w as f32) * k).ceil() as i32 + 1).min(clip.x1);
    let y1 = ((oy + (top + p.h as f32) * k).ceil() as i32 + 1).min(clip.y1);
    let sample = |i: i32, j: i32| -> [f32; 2] {
        if i < 0 || j < 0 || i >= p.w as i32 || j >= p.h as i32 {
            [0.0, 0.0]
        } else {
            let [g, a] = p.px[j as usize * p.w + i as usize];
            [g as f32, a as f32]
        }
    };
    let w = cv.w;
    for y in y0..y1 {
        let v = (y as f32 + 0.5 - oy) / k - top - 0.5;
        let (j, fy) = (v.floor() as i32, v - v.floor());
        for x in x0..x1 {
            let u = (x as f32 + 0.5 - ox) / k - left - 0.5;
            let (i, fx) = (u.floor() as i32, u - u.floor());
            let (a, b, c, d) = (sample(i, j), sample(i + 1, j), sample(i, j + 1), sample(i + 1, j + 1));
            let mixed = |n: usize| (a[n] * (1.0 - fx) + b[n] * fx) * (1.0 - fy) + (c[n] * (1.0 - fx) + d[n] * fx) * fy;
            let (g, al) = (mixed(0) * seen, mixed(1) * seen);
            if al < 0.5 {
                continue;
            }
            let at = y as usize * w + x as usize;
            cv.px[at] = over(cv.px[at], g.round() as u32, al.round().min(255.0) as u32, dark);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_figure_is_there_at_every_place_in_both_forms() {
        assert_eq!(pictures().len(), 64);
        assert!(complete());
        // the board's figures are the browser's boxes: 82 % of a square of 43 (Studio) and of 42, on 1/64 px
        assert_eq!(side_of(43.0), 35.25);
        assert_eq!(side_of(42.0), 34.4375);
        let rook = picture(b'r', true, Set::Board).unwrap();
        assert_eq!(rook.side, 70.5);
        assert_eq!(picture(b'K', false, Set::Board).unwrap().side, 68.88);
        assert_eq!(picture(b'k', true, Set::Bar).unwrap().side, 64.0);
        assert_eq!(picture(b'p', true, Set::Took).unwrap().side, 32.0);
        assert_eq!(picture(b'N', true, Set::Pick).unwrap().side, 96.0);
    }

    #[test]
    fn white_is_paper_inside_the_line_and_black_is_ink() {
        // the middle of a rook's body: white's is white, black's is black, both whole
        let at = |p: &Picture, fx: f32, fy: f32| p.px[((p.h as f32 * fy) as usize) * p.w + (p.w as f32 * fx) as usize];
        let (white, black) = (picture(b'R', true, Set::Board).unwrap(), picture(b'r', true, Set::Board).unwrap());
        assert_eq!(at(white, 0.5, 0.55), [255, 255]);
        assert_eq!(at(black, 0.5, 0.55)[1], 255);
        assert!(at(black, 0.5, 0.55)[0] < 40);
        // nothing is drawn outside the line: the corners of a picture are empty
        assert_eq!(white.px[0], [0, 0]);
        // premultiplied: no grey is more than its coverage
        assert!(pictures().iter().all(|p| p.px.iter().all(|&[g, a]| g <= a)));
    }

    #[test]
    fn at_rest_a_figure_lands_on_the_pixels_it_was_read_from() {
        // a white rook on a square of #F4F4F4 at a1 of Studio's board (8 + 3.875, 469.5 + 3.875)
        let mut cv = Canvas::new(violet::W, violet::H);
        cv.fill(cv.bounds(), 0xFFF4F4F4);
        draw(&mut cv, b'R', true, Set::Board, 11.875, 473.375, 35.25, 1.0, 1.0);
        let p = picture(b'R', true, Set::Board).unwrap();
        let (x0, y0) = ((11.875f32 * 2.0).floor() as i32 + p.dx, (473.375f32 * 2.0).floor() as i32 + p.dy);
        for (j, row) in p.px.chunks(p.w).enumerate() {
            for (i, &[g, a]) in row.iter().enumerate() {
                let want = g as u32 + (0xF4 * (255 - a as u32) + 127) / 255;
                assert_eq!(cv.get(x0 + i as i32, y0 + j as i32) & 0xff, want);
            }
        }
    }

    #[test]
    fn a_scaled_figure_keeps_its_middle_and_grows_round_it() {
        let ink = |cv: &Canvas| {
            let (mut n, mut sx, mut sy) = (0f32, 0f32, 0f32);
            for y in 0..violet::H as i32 {
                for x in 0..violet::W as i32 {
                    if cv.get(x, y) & 0xff < 128 {
                        n += 1.0;
                        sx += x as f32;
                        sy += y as f32;
                    }
                }
            }
            (n, sx / n, sy / n)
        };
        let mut small = Canvas::new(violet::W, violet::H);
        small.fill(small.bounds(), 0xFFFFFFFF);
        draw(&mut small, b'q', true, Set::Board, 100.0, 300.0, 35.25, 1.0, 1.0);
        let mut large = Canvas::new(violet::W, violet::H);
        large.fill(large.bounds(), 0xFFFFFFFF);
        draw(&mut large, b'q', true, Set::Board, 100.0, 300.0, 35.25, 1.35, 1.0);
        let ((n0, x0, y0), (n1, x1, y1)) = (ink(&small), ink(&large));
        // 1.35 times as wide and as high: about 1.8 times the ink, round the same middle
        assert!((n1 / n0 - 1.35 * 1.35).abs() < 0.15, "{}", n1 / n0);
        assert!((x1 - x0).abs() < 1.5 && (y1 - y0).abs() < 1.5, "{x0},{y0} -> {x1},{y1}");
        // gone: nothing is drawn
        let mut gone = Canvas::new(violet::W, violet::H);
        gone.fill(gone.bounds(), 0xFFFFFFFF);
        draw(&mut gone, b'q', true, Set::Board, 100.0, 300.0, 35.25, 0.3, 0.0);
        assert_eq!(ink(&gone).0, 0.0);
    }
}
