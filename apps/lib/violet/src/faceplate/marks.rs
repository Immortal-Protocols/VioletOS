//! (8 Dec) The marker pictures: the design's rough marker icons (src/icons/art.js in Faceplate), every
//! frame of every film flattened into polylines on a 100 grid by tools/import_faceplate.py (marks).
//! Read once from /etc/marks/marks.bin in the image (the host build carries its own copy), drawn as
//! round-capped lines. A picture draws itself once (frames 1 … from − 1), then boils, or, for the
//! ones that turn (the flag, the record, the voice …), plays its film for as long as it is shown.
//!
//! (9 Dec, the owner: they "wobble too much and look too perfect, not like they do in the browser …
//! don't recreate, use the exact code") Where Chrome has drawn the film at the size asked for, the
//! picture is the browser's own pixels: tools/render_marks.mjs renders every frame from the design's
//! art.js (its strokes and its torn edge, the feTurbulence/feDisplacementMap filter) at the sizes the
//! handset draws pictures (32 and 48), as 8-bit coverage, one file a size (/etc/marks/pixels-<side>.bin);
//! the ink is laid with it here. The strokes stay for any other size. When a frame shows is `at`: the
//! design's own play (src/components/dots.js `play`, `_rested`) as a function of time.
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

/// Draw frame `frame` of a picture in a box `side` square at (x, y), in `color`: the browser's
/// pixels where there are some for this size, else the strokes.
pub fn draw(cv: &mut Canvas, name: &str, frame: usize, x: f32, y: f32, side: f32, color: Color) -> bool {
    if pixels::draw(cv, name, frame, x, y, side, color) {
        return true;
    }
    strokes(cv, name, frame, x, y, side, color)
}

/// Frame `frame` of a picture as its strokes (the size has no pixels, or the picture none).
pub fn strokes(cv: &mut Canvas, name: &str, frame: usize, x: f32, y: f32, side: f32, color: Color) -> bool {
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

/// The browser's pixels of the films (tools/render_marks.mjs): for each size a file of its
/// films, each film's frames as 8-bit coverage in one raw DEFLATE stream, read when a picture of
/// that size is first drawn and a film inflated whole when it is first drawn (Home's pictures
/// some 1.3 MB inflated; past `KEPT` bytes the film drawn longest ago is let go).
///
/// Format (little endian): b"MKP2", u16 films; per film: u8 name length, name, u16 side (device
/// px), i16 x, i16 y (the bitmap's top left from the box's), u16 w, u16 h, u16 frames, u16 kept,
/// per frame u16 (its kept frame), u32 length, the kept frames' w × h coverage as raw DEFLATE.
/// The handset's DEFLATE decoder (the boot image's ramdisk is inflated with it), so the
/// applications that draw pictures carry no other.
#[allow(dead_code)]
#[path = "../../../../../runtime/open/inflate.rs"]
mod inflate;

pub mod pixels {
    use crate::canvas::{Canvas, Color};
    use std::cell::RefCell;

    use super::inflate;

    /// The sizes there are pixels for (device px): 32 and 48 a side.
    pub const SIDES: [u16; 2] = [64, 96];

    struct Film {
        name: String,
        ox: i32,
        oy: i32,
        w: usize,
        h: usize,
        frames: Vec<u16>,
        kept: usize,
        stream: (usize, usize),
    }

    struct Size {
        side: u16,
        data: Vec<u8>,
        films: Vec<Film>,
    }

    #[derive(Default)]
    struct Store {
        sizes: Vec<Size>,
        /// films inflated: (side, film), their kept frames one after another, when last drawn
        open: Vec<((u16, usize), Vec<u8>, u64)>,
        clock: u64,
    }

    thread_local! {
        static STORE: RefCell<Store> = RefCell::new(Store::default());
    }

    /// Bytes of inflated films kept at most.
    const KEPT: usize = 4 << 20;

    fn load(side: u16) -> Vec<u8> {
        #[cfg(feature = "image-fonts")]
        {
            std::fs::read(format!("/etc/marks/pixels-{side}.bin")).unwrap_or_default()
        }
        #[cfg(not(feature = "image-fonts"))]
        {
            match side {
                64 => include_bytes!("../../marks/pixels-64.bin").to_vec(),
                96 => include_bytes!("../../marks/pixels-96.bin").to_vec(),
                _ => Vec::new(),
            }
        }
    }

    fn parse(side: u16, data: Vec<u8>) -> Size {
        let mut films = Vec::new();
        let u16_at = |d: &[u8], i: usize| u16::from_le_bytes([d[i], d[i + 1]]);
        let count = if data.len() >= 6 && &data[..4] == b"MKP2" { u16_at(&data, 4) as usize } else { 0 };
        let mut i = 6;
        for _ in 0..count {
            let Some(&n) = data.get(i) else { break };
            let n = n as usize;
            if i + 1 + n + 14 > data.len() {
                break;
            }
            let name = String::from_utf8_lossy(&data[i + 1..i + 1 + n]).into_owned();
            i += 1 + n;
            let at = |k: usize| u16_at(&data, i + k);
            let (s, ox, oy, w, h, frames_n, kept) = (at(0), at(2) as i16, at(4) as i16, at(6) as usize, at(8) as usize, at(10) as usize, at(12) as usize);
            i += 14;
            if i + 2 * frames_n + 4 > data.len() {
                break;
            }
            let frames: Vec<u16> = (0..frames_n).map(|k| u16_at(&data, i + 2 * k)).collect();
            i += 2 * frames_n;
            let len = u32::from_le_bytes([data[i], data[i + 1], data[i + 2], data[i + 3]]) as usize;
            i += 4;
            let stream = (i, (i + len).min(data.len()));
            i += len;
            if s == side && frames.iter().all(|&k| (k as usize) < kept) {
                films.push(Film { name, ox: ox as i32, oy: oy as i32, w, h, frames, kept, stream });
            }
        }
        Size { side, data, films }
    }

    /// Whether there are pixels of `name` for a box `side` device px across.
    pub fn has(name: &str, side: f32) -> bool {
        let Some(side) = whole(side) else { return false };
        STORE.with(|s| {
            let mut s = s.borrow_mut();
            let k = size(&mut s, side);
            s.sizes[k].films.iter().any(|f| f.name == name)
        })
    }

    /// The size a box `side` device px across is, if there are pixels for it.
    fn whole(side: f32) -> Option<u16> {
        let r = side.round();
        SIDES.iter().copied().find(|&s| s as f32 == r && (side - r).abs() < 0.01)
    }

    fn size(s: &mut Store, side: u16) -> usize {
        if let Some(k) = s.sizes.iter().position(|z| z.side == side) {
            return k;
        }
        s.sizes.push(parse(side, load(side)));
        s.sizes.len() - 1
    }

    /// Lay `color` with the browser's coverage of frame `frame` of `name`, its box `side` device
    /// px across at (x, y) (on whole device pixels, as the page puts it). False when there are no
    /// pixels for this picture at this size.
    pub fn draw(cv: &mut Canvas, name: &str, frame: usize, x: f32, y: f32, side: f32, color: Color) -> bool {
        let Some(side) = whole(side) else { return false };
        STORE.with(|cell| {
            let mut s = cell.borrow_mut();
            let k = size(&mut s, side);
            let Some(fi) = s.sizes[k].films.iter().position(|f| f.name == name) else { return false };
            let (ox, oy, w, h, kept, at) = {
                let f = &s.sizes[k].films[fi];
                (f.ox, f.oy, f.w, f.h, f.kept, f.frames.get(frame % f.frames.len().max(1)).copied())
            };
            let Some(at) = at else { return false };
            if w == 0 || h == 0 {
                return false;
            }
            s.clock += 1;
            let now = s.clock;
            let key = (side, fi);
            let open = match s.open.iter().position(|(k2, _, _)| *k2 == key) {
                Some(open) => open,
                None => {
                    let (a, b) = s.sizes[k].films[fi].stream;
                    let mut all = vec![0u8; w * h * kept];
                    if inflate::inflate_into(&s.sizes[k].data[a..b], &mut all) != Ok(w * h * kept) {
                        return false;
                    }
                    // (past KEPT, the films drawn longest ago are let go)
                    while !s.open.is_empty() && s.open.iter().map(|o| o.1.len()).sum::<usize>() + all.len() > KEPT {
                        let oldest = s.open.iter().enumerate().min_by_key(|(_, o)| o.2).map_or(0, |(i, _)| i);
                        s.open.swap_remove(oldest);
                    }
                    s.open.push((key, all, now));
                    s.open.len() - 1
                }
            };
            s.open[open].2 = now;
            let (x0, y0) = (x.round() as i32 + ox, y.round() as i32 + oy);
            let cov = &s.open[open].1[at as usize * w * h..(at as usize + 1) * w * h];
            for row in 0..h {
                cv.blend_row(x0, y0 + row as i32, &cov[row * w..(row + 1) * w], color);
            }
            true
        })
    }
}

/// (9 Dec) How the design plays a picture of drawings (src/components/dots.js): which frame shows
/// `elapsed_ms` after the picture was put on the screen.
///
/// A picture that turns (its film plays for as long as it is shown: the flag, the record, the voice
/// …; `<fp-dots playing>`), or whose application is doing something, starts at once: frame k for
/// the k-th interval (0, the picture at rest, then the drawing, 1 … from − 1, then the film), and
/// after the last frame its film again and again, from … frames − 1.
///
/// Any other is put down at rest and played once `APPEAR_MS` later (Home's tile: `fp-app` mounts,
/// then `play()` after 250 ms and its delay, which `elapsed_ms` already counts): frame 0 for an
/// interval, the drawing, the boil, the rest copy, and back to frame 0. There it rests; with
/// `fidget` (Home with motion always: `rest="3"`, which the film's own fidget overrides) it plays
/// its boil again after 3 to 9 s (interactions.artIcons.fidget), frame 0 for an interval then
/// from … frames − 1, then rests again for another 3 to 9 s. The page draws each wait at random;
/// here each picture's waits come from its name, two by two, so that a pair of waits always lasts
/// fidget[0] + fidget[1] and the frame is found without counting the waits before it.
pub const APPEAR_MS: f64 = 250.0;

/// The frame `elapsed_ms` in, and how long (ms) until another frame shows (None: never).
#[allow(clippy::too_many_arguments)]
pub fn at(name: &str, fps: f64, count: usize, from: usize, turns: bool, elapsed_ms: f64, fidget: bool) -> (usize, Option<f64>) {
    let b = 1000.0 / fps.max(0.25);
    if count < 2 {
        return (0, None);
    }
    let from = from.clamp(1, count - 1);
    if turns {
        if elapsed_ms < 0.0 {
            // (not shown yet, then its first interval at rest)
            return (0, Some(b - elapsed_ms));
        }
        let k = (elapsed_ms / b).floor();
        let left = b * (k + 1.0) - elapsed_ms;
        let k = k as usize;
        let frame = if k < count { k } else { from + (k - count) % (count - from) };
        return (frame, Some(left));
    }
    let t = elapsed_ms - APPEAR_MS;
    if t < b {
        // frame 0 until the first step of the play
        return (0, Some(b - t));
    }
    let k = (t / b).floor();
    if (k as usize) < count {
        return (k as usize, Some(b * (k + 1.0) - t));
    }
    let t = t - count as f64 * b;
    if !fidget {
        return (0, None);
    }
    let (lo, hi) = (crate::faceplate::interactions::art_icons::FIDGET[0] as f64 * 1000.0, crate::faceplate::interactions::art_icons::FIDGET[1] as f64 * 1000.0);
    // a fidget: frame 0 for an interval, then the boil (from … count − 1)
    let play = (count - from + 1) as f64 * b;
    let pair = lo + hi + 2.0 * play;
    let m = (t / pair).floor();
    let u = unit(name, m as u64);
    let first = lo + (hi - lo) * u;
    let second = lo + hi - first;
    let mut w = t - m * pair;
    for wait in [first, second] {
        if w < wait {
            return (0, Some(wait - w + b));
        }
        w -= wait;
        if w < play {
            let k = (w / b).floor();
            let left = b * (k + 1.0) - w;
            if k < 1.0 {
                return (0, Some(left));
            }
            let frame = from + k as usize - 1;
            // after the last frame of the boil the picture rests: the next change is after the wait
            return (frame, Some(left));
        }
        w -= play;
    }
    (0, Some(0.5))
}

/// A number in 0 … 1 from a picture's name and the pair of waits it is in.
fn unit(name: &str, pair: u64) -> f64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in name.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01b3);
    }
    let mut z = h ^ pair.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 53) as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_that_turns_starts_at_rest_draws_itself_then_plays_its_film_again_and_again() {
        let (fps, count, from) = (8.0, 15, 7);
        let b = 1000.0 / fps;
        let f = |k: f64| at("missions", fps, count, from, true, (k + 0.5) * b, false).0;
        assert_eq!(f(0.0), 0);
        assert_eq!(f(1.0), 1);
        assert_eq!(f((from - 1) as f64), from - 1);
        assert_eq!(f((count - 1) as f64), count - 1);
        assert_eq!(f(count as f64), from);
        assert_eq!(f((2 * count - from) as f64), from);
        assert!(at("missions", fps, count, from, true, 10.0, false).1.is_some_and(|ms| (ms - (b - 10.0)).abs() < 1e-6));
    }

    #[test]
    fn a_still_picture_waits_draws_itself_once_rests_and_fidgets_after_three_to_nine_seconds() {
        let (fps, count, from) = (9.0, 12, 7);
        let b = 1000.0 / fps;
        let f = |t: f64, fidget: bool| at("compass", fps, count, from, false, t, fidget);
        // put down at rest; played APPEAR_MS later, its first frame still the rest
        assert_eq!(f(0.0, true), (0, Some(APPEAR_MS + b)));
        assert_eq!(f(APPEAR_MS + 0.5 * b, true).0, 0);
        assert_eq!(f(APPEAR_MS + 1.5 * b, true).0, 1);
        assert_eq!(f(APPEAR_MS + (count as f64 - 0.5) * b, true).0, count - 1);
        // played once: at rest for good
        assert_eq!(f(APPEAR_MS + (count as f64 + 0.5) * b, false), (0, None));
        // with a fidget: every boil comes 3 to 9 s after the last, shows from … count − 1, then rests
        let end = APPEAR_MS + count as f64 * b;
        let (mut t, mut last_end, mut boils) = (end, end, 0);
        while t < end + 120_000.0 {
            let (frame, next) = f(t, true);
            let next = next.expect("a fidget always comes again");
            if frame == from {
                let wait = t - last_end - b;
                assert!((2999.0..=9001.0).contains(&wait), "waited {wait}");
                boils += 1;
                for k in 0..count - from {
                    assert_eq!(f(t + (k as f64 + 0.5) * b, true).0, from + k);
                }
                last_end = t + (count - from) as f64 * b;
            }
            t += next + 0.01;
        }
        assert!((12..=40).contains(&boils), "{boils} boils in two minutes");
    }

    #[test]
    fn the_browsers_pixels_are_there_for_the_sizes_the_handset_draws_and_lay_ink() {
        for side in pixels::SIDES {
            assert!(pixels::has("missions", side as f32), "missions at {side}");
            assert!(pixels::has("compass", side as f32), "compass at {side}");
        }
        assert!(!pixels::has("missions", 100.0));
        let mut cv = Canvas::new(200, 200);
        cv.fill(cv.bounds(), 0xfff0_f0f0);
        assert!(draw(&mut cv, "missions", 0, 50.0, 50.0, 96.0, 0xff35_3535));
        let inked = (0..200).flat_map(|y| (0..200).map(move |x| (x, y))).filter(|&(x, y)| cv.get(x, y) & 0xff < 0x60).count();
        assert!(inked > 300, "{inked} pixels inked");
        // a size without pixels is drawn as strokes
        assert!(draw(&mut cv, "missions", 0, 50.0, 50.0, 90.0, 0xff35_3535));
    }
}
