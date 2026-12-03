//! The marks of the genres, in dots on a fine grid.
//!
//! The owner, 3 December: "expand the dotted grid so it has more resolution, more dots, and
//! then make the design wonderdawg had for the icons of the genres, in the dotted style".
//! wonderdawg's design is the station artwork of Locomo Music (an instrument or a thing for
//! each of the eighteen stations: a synthesiser, a conga, a mixer, a keyboard, guitars, an
//! amplifier, a safety pin, a boombox, a cassette, a hat, a saxophone ...; CC0). Its masks are
//! sampled onto a grid of 32 by 32 by tools/genre_marks.py (marks_data.rs): four times the dots
//! of an application's picture (16 by 16), each dot the system's own (fp::matrix, the shape
//! Settings chooses, never melted into lines). A genre that is not one of the eighteen takes
//! one of his six earlier station emblems (style.rs `station_emblem`), drawn here the same way.
use violet::faceplate::{self as fp, Dots, Hold};
use violet::{Canvas, Color};

/// The dots across and down.
pub const GRID: usize = 32;

/// The mark of the genre at `index` in the stations: its rows, the lowest bit the left dot.
pub fn rows(index: usize) -> [u32; GRID] {
    if let Some(mark) = crate::marks_data::MARKS.get(index) {
        return *mark;
    }
    emblem(index)
}

/// One of the six earlier emblems, for a genre beyond the eighteen.
pub fn emblem(index: usize) -> [u32; GRID] {
    let mut rows = [0u32; GRID];
    // the emblem spans −1..1 round its middle (wonderdawg's r); a dot is lit where its centre
    // falls in a shape, and a stroke is at least a dot wide so no line breaks up
    let pitch = 2.0 * SPAN / GRID as f32;
    for (row, bits) in rows.iter_mut().enumerate() {
        for col in 0..GRID {
            let u = -SPAN + (col as f32 + 0.5) * pitch;
            let v = -SPAN + (row as f32 + 0.5) * pitch;
            if lit(index % 6, u, v, pitch) {
                *bits |= 1 << col;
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

/// Draw the mark of genre `index` in a square `side` logical px at (x, y), in `color`.
pub fn draw(canvas: &mut Canvas, index: usize, x: f32, y: f32, side: f32, color: Color) {
    let rows = rows(index);
    let shape = fp::look().settings.get("dots");
    fp::matrix(canvas, &rows, GRID, x, y, side, color, Dots { shape, join: "dots", hold: (Hold::Start, Hold::End), live: None, alpha: 1.0 });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eighteen_marks_each_its_own() {
        let all: Vec<_> = (0..18).map(rows).collect();
        for (i, a) in all.iter().enumerate() {
            let lit: u32 = a.iter().map(|r| r.count_ones()).sum();
            assert!((40..900).contains(&lit), "mark {i}: {lit} dots");
            for b in &all[i + 1..] {
                assert_ne!(a, b);
            }
        }
    }

    #[test]
    fn six_emblems_for_genres_beyond_the_eighteen() {
        let all: Vec<_> = (0..6).map(emblem).collect();
        for (i, a) in all.iter().enumerate() {
            let lit: u32 = a.iter().map(|r| r.count_ones()).sum();
            assert!((60..700).contains(&lit), "mark {i}: {lit} dots");
            for b in &all[i + 1..] {
                assert_ne!(a, b);
            }
        }
        assert_eq!(rows(18), emblem(0));
        assert_eq!(rows(23), emblem(5));
    }

    #[test]
    fn the_rings_are_unbroken() {
        // the outer ring of the vinyl lights a dot in every column it crosses at its top
        let r = emblem(0);
        let top = r.iter().position(|row| *row != 0).unwrap();
        assert!(top <= 2, "the ring reaches the top: {top}");
        assert!(r[GRID / 2] & 1 != 0 || r[GRID / 2] & 2 != 0, "and the left side");
    }

    /// The marks as text, to look at: `cargo test -p music marks -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn print_the_marks() {
        for i in 0..6 {
            println!("mark {i}");
            for row in rows(i) {
                println!("{}", (0..GRID).map(|c| if row >> c & 1 == 1 { '●' } else { '·' }).collect::<String>());
            }
        }
    }
}
