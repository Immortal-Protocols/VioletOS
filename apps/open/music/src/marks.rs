//! The marks of the genres: wonderdawg's station drawings in dots of ten sizes (round 27).
//!
//! wonderdawg's design is the station artwork of Locomo Music (an instrument or a thing for
//! each of the eighteen stations: a synthesiser, a conga, a mixer, a keyboard, guitars, an
//! amplifier, a safety pin, a boombox, a cassette, a hat, a saxophone ...; CC0). The owner,
//! round 27: "you did a bad job at one to one translating the Locomo SVGs into the dotted
//! design, try that again." Dots that are on or off cannot carry these drawings, so a dot has
//! a size: every mark is GRID rows of GRID figures (40 from round 29), 0 (no dot) to 9 (a full one, radius 0.46 of
//! the pitch), the design's own (os/data/genre-marks.json, handoff/data/genres.json), brought
//! here by tools/genre_marks.py (marks_data.rs). On a genre's tile the mark is 85 across (pitch
//! 1.77), drawn in the tile's ink as round dots whatever shape of dot Settings chooses (the
//! design cuts the ink with a picture of circles, `markUrl()` in os/genres.js).
//!
//! 2304 dots of a size each are too many to draw one by one for every tile of every frame: a
//! mark is drawn once per size into a mask of coverage (device pixels, kept), and a tile lays
//! its ink through that mask, a row at a time.
//!
//! A genre that is not one of the eighteen takes one of the six earlier station emblems
//! (style.rs `station_emblem`), its dots all full.
use crate::marks_data::{FAVORITES_MARK, FULL, MARKS};
use std::{collections::HashMap, sync::{Arc, Mutex}};
use violet::faceplate as fp;
use violet::{Canvas, Color};

/// The dots across and down.
pub const GRID: usize = crate::marks_data::GRID;

/// A mark: the figure (0 to 9) of every cell, row by row.
pub type Figures = [[u8; GRID]; GRID];

/// Cache key for the Favorites heart-headphones mark.
const FAVORITES_CACHE_KEY: usize = usize::MAX;

/// The heart-headphones Favorites mark (40 x 40 in ten dot sizes).
pub fn favorites_figures() -> Figures {
    let mut out = [[0u8; GRID]; GRID];
    for (row, line) in out.iter_mut().zip(FAVORITES_MARK.iter()) {
        for (cell, &c) in row.iter_mut().zip(line.iter()) {
            *cell = c.saturating_sub(b'0').min(9);
        }
    }
    out
}

/// The mark of the genre at `index` in the stations.
pub fn figures(index: usize) -> Figures {
    if let Some(mark) = MARKS.get(index) {
        let mut out = [[0u8; GRID]; GRID];
        for (row, line) in out.iter_mut().zip(mark.iter()) {
            for (cell, &c) in row.iter_mut().zip(line.iter()) {
                *cell = c.saturating_sub(b'0').min(9);
            }
        }
        return out;
    }
    emblem(index)
}

/// One of the six earlier emblems, for a genre beyond the eighteen: full dots where it is.
pub fn emblem(index: usize) -> Figures {
    let mut rows = [[0u8; GRID]; GRID];
    // the emblem spans −1..1 round its middle (wonderdawg's r); a dot is lit where its centre
    // falls in a shape, and a stroke is at least a dot wide so no line breaks up
    let pitch = 2.0 * SPAN / GRID as f32;
    for (row, cells) in rows.iter_mut().enumerate() {
        for (col, cell) in cells.iter_mut().enumerate() {
            let u = -SPAN + (col as f32 + 0.5) * pitch;
            let v = -SPAN + (row as f32 + 0.5) * pitch;
            if lit(index % 6, u, v, pitch) {
                *cell = 9;
            }
        }
    }
    rows
}

/// A little room round the emblem: its rings and rays reach r.
const SPAN: f32 = 1.06;

/// Whether the point (u, v) is in emblem `which` (y downward, as wonderdawg drew it). His
/// strokes were 3 and 2.2 px at r = 24: as shares of r.
fn lit(which: usize, u: f32, v: f32, pitch: f32) -> bool {
    let stroke = |w: f32| (w / 24.0 / 2.0).max(pitch * 0.5);
    let d = (u * u + v * v).sqrt();
    let disc = |cx: f32, cy: f32, r: f32| ((u - cx) * (u - cx) + (v - cy) * (v - cy)).sqrt() <= r;
    let ring = |r: f32, w: f32| (d - r).abs() <= stroke(w);
    let segment = |x0: f32, y0: f32, x1: f32, y1: f32, w: f32| {
        let (dx, dy) = (x1 - x0, y1 - y0);
        let t = (((u - x0) * dx + (v - y0) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        let (px, py) = (x0 + dx * t - u, y0 + dy * t - v);
        (px * px + py * py).sqrt() <= stroke(w)
    };
    match which {
        // concentric vinyl rings: r and 0.62 r, and a disc of 0.24 r
        0 => ring(1.0, 3.0) || ring(0.62, 2.2) || d <= 0.24,
        // sound bars: five bars 7 wide, 0.4 r apart, half-heights 0.45, 0.9, 0.65, 1, 0.55
        1 => [0.45f32, 0.90, 0.65, 1.0, 0.55].iter().enumerate().any(|(i, h)| {
            let x = -0.8 + i as f32 * 0.4;
            segment(x, -h + 0.12, x, h - 0.12, 7.0)
        }),
        // a diamond with a core
        2 => u.abs() + v.abs() <= 1.0 && d > 0.34,
        // two notes: their heads, their stems and the beam
        3 => {
            disc(-0.36, 0.42, 0.30)
                || disc(0.36, 0.28, 0.30)
                || segment(-0.12, 0.36, -0.12, -0.68, 3.5)
                || segment(0.60, 0.22, 0.60, -0.82, 3.5)
                || segment(-0.12, -0.68, 0.60, -0.82, 5.0)
        }
        // a sunburst: a disc of 0.36 r and eight rays from 0.52 r to r
        4 => {
            d <= 0.36
                || (0..8).any(|i| {
                    let a = i as f32 * core::f32::consts::FRAC_PI_4;
                    let (s, c) = a.sin_cos();
                    segment(c * 0.52, s * 0.52, c, s, 3.0)
                })
        }
        // pulse arcs: a disc of 0.24 r and two arcs over it, 0.58 r and 0.94 r round it
        _ => {
            let (cx, cy) = (0.0, 0.35);
            let r = ((u - cx) * (u - cx) + (v - cy) * (v - cy)).sqrt();
            let a = (v - cy).atan2(u - cx);
            let on_arc = |radius: f32| (r - radius).abs() <= stroke(3.0) && (-2.5..=-0.64).contains(&a);
            disc(cx, cy, 0.24) || on_arc(0.58) || on_arc(0.94)
        }
    }
}

/// The coverage of a mark drawn `side` device pixels across: `side` rows of `side` values,
/// 255 where a dot covers the pixel wholly.
pub struct Mask {
    pub side: usize,
    pub rows: Vec<u8>,
}

/// How finely a pixel is sampled across and down to find how much of it a dot covers.
const SAMPLES: usize = 4;

/// The coverage of `figures` drawn `side` device pixels across: every dot a circle of radius
/// FULL × pitch × figure / 9 in the middle of its cell (the dots of one mark never touch:
/// a full one is 0.92 of its cell across).
pub fn mask_of(figures: &Figures, side: usize) -> Mask {
    let mut rows = vec![0u8; side * side];
    let pitch = side as f32 / GRID as f32;
    let step = 1.0 / SAMPLES as f32;
    for (y, line) in figures.iter().enumerate() {
        for (x, &figure) in line.iter().enumerate() {
            if figure == 0 {
                continue;
            }
            let r = FULL * pitch * figure as f32 / 9.0;
            let (cx, cy) = ((x as f32 + 0.5) * pitch, (y as f32 + 0.5) * pitch);
            let (x0, x1) = (((cx - r).floor().max(0.0)) as usize, ((cx + r).ceil() as usize).min(side));
            let (y0, y1) = (((cy - r).floor().max(0.0)) as usize, ((cy + r).ceil() as usize).min(side));
            for py in y0..y1 {
                for px in x0..x1 {
                    let mut inside = 0;
                    for sy in 0..SAMPLES {
                        let dy = py as f32 + (sy as f32 + 0.5) * step - cy;
                        for sx in 0..SAMPLES {
                            let dx = px as f32 + (sx as f32 + 0.5) * step - cx;
                            if dx * dx + dy * dy <= r * r {
                                inside += 1;
                            }
                        }
                    }
                    if inside > 0 {
                        let a = (inside * 255 / (SAMPLES * SAMPLES)) as u8;
                        let cell = &mut rows[py * side + px];
                        *cell = cell.saturating_add(a);
                    }
                }
            }
        }
    }
    Mask { side, rows }
}

/// The masks drawn so far, by genre and size in device pixels: one store for the app, so the
/// masks can be made on a thread of their own before they are needed (`warm`).
static MASKS: Mutex<Option<HashMap<(usize, usize), Arc<Mask>>>> = Mutex::new(None);

fn kept(index: usize, side: usize) -> Option<Arc<Mask>> {
    MASKS.lock().ok()?.as_ref()?.get(&(index, side)).cloned()
}

fn keep(index: usize, side: usize, mask: Arc<Mask>) {
    if let Ok(mut all) = MASKS.lock() {
        all.get_or_insert_with(HashMap::new).insert((index, side), mask);
    }
}

/// The mask of genre `index` at `side` device pixels, made the first time it is asked for.
pub fn mask(index: usize, side: usize) -> Arc<Mask> {
    if let Some(m) = kept(index, side) {
        return m;
    }
    let m = Arc::new(mask_of(&figures(index), side));
    keep(index, side, m.clone());
    m
}

/// Make the masks of the eighteen genres at a tile's size on a thread of their own, when
/// Music starts: made while a tile scrolled into view, each cost the scroll its frames (the
/// owner's phone, 3 December: Music moved at about 50 a second, frames up to 64 ms late).
pub fn warm(side: f32) {
    let n = fp::px(side).max(1) as usize;
    let _ = std::thread::Builder::new().name("marks".into()).spawn(move || {
        for index in 0..MARKS.len() {
            if kept(index, n).is_none() {
                keep(index, n, Arc::new(mask_of(&figures(index), n)));
            }
        }
    });
}

/// Draw the mark of genre `index` in a square `side` logical px at (x, y), in `color`.
pub fn draw(canvas: &mut Canvas, index: usize, x: f32, y: f32, side: f32, color: Color) {
    let n = fp::px(side).max(1) as usize;
    let (ox, oy) = (fp::px(x), fp::px(y));
    let m = mask(index, n);
    for (row, line) in m.rows.chunks_exact(m.side).enumerate() {
        canvas.blend_row(ox, oy + row as i32, line, color);
    }
}

/// Draw the Favorites heart-headphones mark in a square `side` logical px at (x, y), in `color`.
pub fn draw_favorites(canvas: &mut Canvas, x: f32, y: f32, side: f32, color: Color) {
    let n = fp::px(side).max(1) as usize;
    let (ox, oy) = (fp::px(x), fp::px(y));
    let m = if let Some(cached) = kept(FAVORITES_CACHE_KEY, n) {
        cached
    } else {
        let built = Arc::new(mask_of(&favorites_figures(), n));
        keep(FAVORITES_CACHE_KEY, n, built.clone());
        built
    };
    for (row, line) in m.rows.chunks_exact(m.side).enumerate() {
        canvas.blend_row(ox, oy + row as i32, line, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dots(f: &Figures) -> usize {
        f.iter().flatten().filter(|&&c| c > 0).count()
    }

    #[test]
    fn eighteen_marks_each_its_own_in_ten_sizes() {
        let all: Vec<_> = (0..18).map(figures).collect();
        for (i, a) in all.iter().enumerate() {
            let n = dots(a);
            assert!((150..GRID * GRID).contains(&n), "mark {i}: {n} dots");
            assert!(a.iter().flatten().all(|&c| c <= 9));
            for b in &all[i + 1..] {
                assert_ne!(a, b);
            }
        }
        // the dots have sizes: every figure from 2 to 9 is used somewhere (nothing under an
        // eighth of a cell is a dot, and 9 × 0.125^0.75 rounds to 2)
        for figure in 2..=9u8 {
            assert!(all.iter().any(|m| m.iter().flatten().any(|&c| c == figure)), "no dot of size {figure}");
        }
    }

    #[test]
    fn the_marks_are_the_design_s() {
        // handoff/data/genres.json at 483196f (round 29, 40 x 40): Boom Bap's boombox, its
        // handle the first row of dots, at row 8 from column 9, and the body's edge at row 13
        let boom = figures(7);
        assert!(boom[..8].iter().flatten().all(|&c| c == 0));
        assert_eq!(&boom[8][9..14], &[7, 9, 9, 9, 9]);
        assert_eq!(&boom[13][..2], &[6, 0]);
    }

    #[test]
    fn six_emblems_for_genres_beyond_the_eighteen() {
        let all: Vec<_> = (0..6).map(emblem).collect();
        for (i, a) in all.iter().enumerate() {
            let n = dots(a);
            assert!((100..1600).contains(&n), "mark {i}: {n} dots");
            for b in &all[i + 1..] {
                assert_ne!(a, b);
            }
        }
        assert_eq!(figures(18), emblem(0));
        assert_eq!(figures(23), emblem(5));
    }

    #[test]
    fn a_dot_is_as_large_as_its_figure() {
        // one full dot and one of figure 3 in a mark GRID device px across (pitch 1): the full
        // one covers about π 0.46², the small one a ninth of that
        let mut f = [[0u8; GRID]; GRID];
        f[10][10] = 9;
        f[20][20] = 3;
        let m = mask_of(&f, GRID * 8);
        let area = |r0: usize, c0: usize| -> f32 { (r0 * 8..r0 * 8 + 8).flat_map(|y| (c0 * 8..c0 * 8 + 8).map(move |x| (y, x))).map(|(y, x)| m.rows[y * m.side + x] as f32 / 255.0).sum::<f32>() / 64.0 };
        let full = core::f32::consts::PI * FULL * FULL;
        assert!((area(10, 10) - full).abs() < 0.03, "{}", area(10, 10));
        assert!((area(20, 20) - full / 9.0).abs() < 0.02, "{}", area(20, 20));
        assert_eq!(area(30, 30), 0.0);
    }

    #[test]
    fn a_mask_is_made_once_per_size() {
        let a = mask(3, 170);
        let b = mask(3, 170);
        assert!(Arc::ptr_eq(&a, &b));
        assert_eq!(a.rows.len(), 170 * 170);
        assert!(!Arc::ptr_eq(&a, &mask(3, 96)));
    }

    /// The marks as text, to look at: `cargo test -p music marks -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn print_the_marks() {
        for i in 0..18 {
            println!("mark {i}");
            for row in figures(i) {
                println!("{}", row.iter().map(|&c| if c == 0 { ' ' } else { (b'0' + c) as char }).collect::<String>());
            }
        }
    }
}
