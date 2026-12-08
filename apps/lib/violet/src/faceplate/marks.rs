//! (8 Dec) The marker pictures: the design's rough marker icons (src/icons/art.js in Faceplate), every
//! frame of every film flattened into polylines on a 100 grid by tools/import_faceplate.py (marks).
//! Read once from /etc/marks/marks.bin in the image (the host build carries its own copy), drawn as
//! round-capped lines. A picture draws itself once (frames 1 … from − 1), then boils, or, for the
//! ones that turn (the flag, the record, the voice …), plays its film for as long as it is shown.
use crate::canvas::{Canvas, Color};
use std::cell::OnceCell;

pub struct Film {
    pub name: String,
    pub fps: f64,
    pub from: usize,
    pub turns: bool,
    frames: Vec<(usize, usize)>, // byte ranges of each frame
}

struct Marks {
    data: Vec<u8>,
    films: Vec<Film>,
}

thread_local! {
    static MARKS: OnceCell<Marks> = const { OnceCell::new() };
}

fn load() -> Vec<u8> {
    #[cfg(feature = "image-fonts")]
    {
        std::fs::read("/etc/marks/marks.bin").unwrap_or_default()
    }
    #[cfg(not(feature = "image-fonts"))]
    {
        include_bytes!("../../marks/marks.bin").to_vec()
    }
}

fn parse(data: Vec<u8>) -> Marks {
    let mut films = Vec::new();
    let rd16 = |d: &[u8], i: usize| u16::from_le_bytes([d[i], d[i + 1]]) as usize;
    if data.len() < 6 || &data[..4] != b"MRK1" {
        return Marks { data, films };
    }
    let count = rd16(&data, 4);
    let mut i = 6;
    for _ in 0..count {
        let n = data[i] as usize;
        let name = String::from_utf8_lossy(&data[i + 1..i + 1 + n]).into_owned();
        i += 1 + n;
        let fps = data[i] as f64 / 4.0;
        let from = rd16(&data, i + 1);
        let turns = data[i + 3] == 1;
        let frames_n = rd16(&data, i + 4);
        i += 6;
        let mut frames = Vec::with_capacity(frames_n);
        for _ in 0..frames_n {
            let start = i;
            let strokes = rd16(&data, i);
            let dots = rd16(&data, i + 2);
            i += 4;
            for _ in 0..strokes {
                let pts = rd16(&data, i + 1);
                i += 3 + pts * 2;
            }
            i += dots * 4;
            frames.push((start, i));
        }
        films.push(Film { name, fps, from, turns, frames });
    }
    Marks { data, films }
}

fn with<R>(f: impl FnOnce(&Marks) -> R) -> R {
    MARKS.with(|cell| f(cell.get_or_init(|| parse(load()))))
}

/// Whether the icon theme is one of the marker sets the handset draws from these pictures.
pub fn on(theme: &str) -> bool {
    matches!(theme, "rough" | "marker" | "sketch" | "scrawl")
}

/// (fps, frames, from, turns) of a picture, if there is one.
pub fn film(name: &str) -> Option<(f64, usize, usize, bool)> {
    with(|m| m.films.iter().find(|f| f.name == name).map(|f| (f.fps, f.frames.len(), f.from, f.turns)))
}

fn coord(v: u8) -> f32 {
    v as f32 / 2.0 - 14.0
}

/// Draw frame `frame` of a picture in a box `side` square at (x, y), in `color`.
pub fn draw(cv: &mut Canvas, name: &str, frame: usize, x: f32, y: f32, side: f32, color: Color) -> bool {
    with(|m| {
        let Some(f) = m.films.iter().find(|f| f.name == name) else { return false };
        if f.frames.is_empty() {
            return false;
        }
        let (start, end) = f.frames[frame % f.frames.len()];
        let d = &m.data[start..end];
        let k = side / 100.0;
        let rd16 = |i: usize| u16::from_le_bytes([d[i], d[i + 1]]) as usize;
        let (strokes, dots) = (rd16(0), rd16(2));
        let mut i = 4;
        for _ in 0..strokes {
            let w = (d[i] as f32 / 10.0 * k).max(1.0);
            let pts = rd16(i + 1);
            i += 3;
            let mut last: Option<(f32, f32)> = None;
            for _ in 0..pts {
                let p = (x + coord(d[i]) * k, y + coord(d[i + 1]) * k);
                if let Some(a) = last {
                    cv.line(a.0, a.1, p.0, p.1, w, color);
                }
                last = Some(p);
                i += 2;
            }
        }
        for _ in 0..dots {
            let (cx, cy, r, filled) = (x + coord(d[i]) * k, y + coord(d[i + 1]) * k, d[i + 2] as f32 / 10.0 * k, d[i + 3] == 1);
            if filled {
                cv.circle(cx, cy, r, color);
            } else {
                cv.ring(cx, cy, r, (2.2 * k).max(1.0), color);
            }
            i += 4;
        }
        true
    })
}
