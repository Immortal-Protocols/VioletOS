//! (8 Dec) The marker pictures: the design's rough marker icons (src/icons/art.js in Faceplate), every
//! frame of every film flattened into polylines on a 100 grid by tools/import_faceplate.py (marks; 9 Dec:
//! MRK2, each point a step from the last).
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
    if data.len() < 6 || &data[..4] != b"MRK2" {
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
                i += if pts > 0 { 3 + 2 } else { 3 };
                for _ in 1..pts {
                    i += if data[i] == 0x80 { 4 } else { 2 };
                }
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
            if pts == 0 {
                continue;
            }
            // (MRK2: the first point where it is, each next as a step from the last, or after -128, 0
            // where it is)
            let (mut qx, mut qy) = (d[i], d[i + 1]);
            i += 2;
            let mut last = (x + coord(qx) * k, y + coord(qy) * k);
            for _ in 1..pts {
                if d[i] == 0x80 {
                    (qx, qy) = (d[i + 2], d[i + 3]);
                    i += 4;
                } else {
                    (qx, qy) = (qx.wrapping_add(d[i]), qy.wrapping_add(d[i + 1]));
                    i += 2;
                }
                let p = (x + coord(qx) * k, y + coord(qy) * k);
                cv.line(last.0, last.1, p.0, p.1, w, color);
                last = p;
            }
        }
        // (9 Dec) a picture's dots are not drawn: in the page every <circle> of an <fp-dots> is scaled
        // to 0 by its own styles, so the browser never shows them
        let _ = (dots, i);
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
/// Raw DEFLATE (RFC 1951) into a buffer that holds all of it, as runtime/open/inflate.rs decodes
/// the boot image's ramdisk, kept small: every application that draws a picture carries it (the
/// loader's room under the ABL's FDT is a few KiB).
mod inflate {
    struct Bits<'a> {
        src: &'a [u8],
        at: usize,
        bits: u32,
        n: u32,
    }

    impl Bits<'_> {
        fn take(&mut self, k: u32) -> Option<u32> {
            while self.n < k {
                self.bits |= (*self.src.get(self.at)? as u32) << self.n;
                self.at += 1;
                self.n += 8;
            }
            let v = self.bits & ((1 << k) - 1);
            self.bits >>= k;
            self.n -= k;
            Some(v)
        }
    }

    /// A canonical Huffman code: how many codes of each length, the symbols in code order.
    struct Code {
        count: [u16; 16],
        sym: [u16; 320],
    }

    fn code(lengths: &[u8]) -> Code {
        let mut c = Code { count: [0; 16], sym: [0; 320] };
        let mut next = [0u16; 16];
        for &l in lengths {
            c.count[l as usize & 15] += 1;
        }
        c.count[0] = 0;
        for l in 1..16 {
            next[l] = next[l - 1] + c.count[l - 1];
        }
        for (s, &l) in lengths.iter().enumerate() {
            if l != 0 {
                c.sym[next[l as usize & 15] as usize] = s as u16;
                next[l as usize & 15] += 1;
            }
        }
        c
    }

    fn decode(c: &Code, b: &mut Bits) -> Option<usize> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for l in 1..16 {
            code |= b.take(1)? as i32;
            let n = c.count[l] as i32;
            if code - n < first {
                return Some(*c.sym.get((index + code - first) as usize)? as usize);
            }
            index += n;
            first = (first + n) << 1;
            code <<= 1;
        }
        None
    }

    /// Decode `src` into `out`; the bytes written.
    pub fn into(src: &[u8], out: &mut [u8]) -> Option<usize> {
        let mut b = Bits { src, at: 0, bits: 0, n: 0 };
        let mut o = 0;
        loop {
            let last = b.take(1)?;
            let kind = b.take(2)?;
            if kind == 0 {
                b.bits = 0;
                b.n = 0;
                let len = b.take(16)? as usize;
                b.take(16)?;
                out.get_mut(o..o + len)?.copy_from_slice(src.get(b.at..b.at + len)?);
                b.at += len;
                o += len;
            } else {
                let mut lengths = [0u8; 320];
                let (lit, dist) = if kind == 1 {
                    for (i, l) in lengths.iter_mut().enumerate() {
                        *l = if i < 144 { 8 } else if i < 256 { 9 } else if i < 280 { 7 } else if i < 288 { 8 } else { 5 };
                    }
                    (288, 30)
                } else {
                    let (hlit, hdist, hclen) = (b.take(5)? as usize + 257, b.take(5)? as usize + 1, b.take(4)? as usize + 4);
                    let mut cl = [0u8; 19];
                    for &k in [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15].iter().take(hclen) {
                        cl[k] = b.take(3)? as u8;
                    }
                    let cl = code(&cl);
                    let mut i = 0;
                    while i < hlit + hdist {
                        let s = decode(&cl, &mut b)?;
                        let (v, r) = match s {
                            0..=15 => (s as u8, 1),
                            16 => (*lengths.get(i.checked_sub(1)?)?, 3 + b.take(2)? as usize),
                            17 => (0, 3 + b.take(3)? as usize),
                            _ => (0, 11 + b.take(7)? as usize),
                        };
                        lengths.get_mut(i..i + r)?.fill(v);
                        i += r;
                    }
                    lengths.copy_within(hlit..hlit + hdist, 288);
                    lengths[hlit..288].fill(0);
                    (288, hdist)
                };
                let (lc, dc) = (code(&lengths[..lit]), code(&lengths[288..288 + dist]));
                loop {
                    let s = decode(&lc, &mut b)?;
                    if s < 256 {
                        *out.get_mut(o)? = s as u8;
                        o += 1;
                    } else if s == 256 {
                        break;
                    } else {
                        const LEN: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
                        const DIST: [u16; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
                        let i = s - 257;
                        let len = *LEN.get(i)? as usize + b.take(if (8..28).contains(&i) { (i as u32 - 4) / 4 } else { 0 })? as usize;
                        let d = decode(&dc, &mut b)?;
                        let back = *DIST.get(d)? as usize + b.take(if d >= 4 { (d as u32 - 2) / 2 } else { 0 })? as usize;
                        let from = o.checked_sub(back)?;
                        for k in 0..len {
                            *out.get_mut(o + k)? = out[from + k];
                        }
                        o += len;
                    }
                }
            }
            if last == 1 {
                return Some(o);
            }
        }
    }
}

pub mod pixels {
    use super::inflate;
    use crate::canvas::{Canvas, Color};
    use std::cell::RefCell;

    /// The sizes there are pixels for (device px): the app pictures at 32 and 48 a side, Music's
    /// genres at 56 (a genre's pill, faceplate 8157a77) and at 112 (the head of a genre's page and of
    /// Favourites', 9 Dec night: drawn from the pill's they were blocks).
    pub const SIDES: [u16; 4] = [64, 96, 112, 224];

    struct Film {
        /// where its name, its frames' table and its stream are in the file
        name: (usize, usize),
        table: usize,
        frames: usize,
        stream: (usize, usize),
        ox: i32,
        oy: i32,
        w: usize,
        h: usize,
        kept: usize,
        /// its kept frames inflated, once drawn
        open: Option<Vec<u8>>,
    }

    struct Size {
        side: u16,
        data: Vec<u8>,
        films: Vec<Film>,
    }

    thread_local! {
        static SIZES: RefCell<Vec<Size>> = const { RefCell::new(Vec::new()) };
    }

    /// Bytes of inflated films kept at most (Home's pictures are some 1.3 MB); past it the others
    /// are let go.
    const KEPT: usize = 4 << 20;

    fn load(side: u16) -> Vec<u8> {
        #[cfg(feature = "image-fonts")]
        let file = match side {
            64 => std::fs::read("/etc/marks/pixels-64.bin"),
            96 => std::fs::read("/etc/marks/pixels-96.bin"),
            112 => std::fs::read("/etc/marks/pixels-112.bin"),
            224 => std::fs::read("/etc/marks/pixels-224.bin"),
            _ => return Vec::new(),
        };
        #[cfg(not(feature = "image-fonts"))]
        let file: std::io::Result<Vec<u8>> = Ok(match side {
            64 => include_bytes!("../../marks/pixels-64.bin").to_vec(),
            96 => include_bytes!("../../marks/pixels-96.bin").to_vec(),
            112 => include_bytes!("../../marks/pixels-112.bin").to_vec(),
            224 => include_bytes!("../../marks/pixels-224.bin").to_vec(),
            _ => return Vec::new(),
        });
        file.unwrap_or_default()
    }

    fn parse(side: u16, data: Vec<u8>) -> Size {
        let mut films = Vec::new();
        let at = |i: usize| data.get(i..i + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]) as usize);
        let count = if data.starts_with(b"MKP2") { at(4) } else { 0 };
        let mut i = 6;
        for _ in 0..count {
            let n = data.get(i).copied().unwrap_or(0) as usize;
            let name = (i + 1, i + 1 + n);
            i += 1 + n;
            let (s, frames, kept) = (at(i), at(i + 10), at(i + 12));
            let film = Film { name, table: i + 14, frames, stream: (0, 0), ox: at(i + 2) as i16 as i32, oy: at(i + 4) as i16 as i32, w: at(i + 6), h: at(i + 8), kept, open: None };
            i += 14 + 2 * frames;
            let len = at(i) | at(i + 2) << 16;
            let stream = (i + 4, i + 4 + len);
            i = stream.1;
            if i > data.len() || s != side as usize {
                break;
            }
            films.push(Film { stream, ..film });
        }
        Size { side, data, films }
    }

    /// The size a box `side` device px across is, if there are pixels for it.
    fn whole(side: f32) -> Option<u16> {
        let r = side.round();
        SIDES.iter().copied().find(|&s| s as f32 == r && (side - r).abs() < 0.01)
    }

    /// Whether there are pixels of `name` for a box `side` device px across.
    pub fn has(name: &str, side: f32) -> bool {
        let Some(side) = whole(side) else { return false };
        SIZES.with(|cell| {
            let mut sizes = cell.borrow_mut();
            let z = size(&mut sizes, side);
            z.films.iter().any(|f| &z.data[f.name.0..f.name.1] == name.as_bytes())
        })
    }

    fn size(sizes: &mut Vec<Size>, side: u16) -> &mut Size {
        let k = match sizes.iter().position(|z| z.side == side) {
            Some(k) => k,
            None => {
                sizes.push(parse(side, load(side)));
                sizes.len() - 1
            }
        };
        &mut sizes[k]
    }

    /// Frame `frame` of `name` at `side` (device px) as `(x, y, w, h, coverage)`, handed to `then`.
    fn with_frame<R>(name: &str, frame: usize, side: u16, then: impl FnOnce(i32, i32, usize, usize, &[u8]) -> R) -> Option<R> {
        SIZES.with(|cell| {
            let mut sizes = cell.borrow_mut();
            let held: usize = sizes.iter().flat_map(|z| &z.films).filter_map(|f| f.open.as_ref()).map(Vec::len).sum();
            let z = size(&mut sizes, side);
            let fi = z.films.iter().position(|f| &z.data[f.name.0..f.name.1] == name.as_bytes())?;
            let f = &z.films[fi];
            let n = f.w * f.h;
            if f.frames == 0 || n == 0 {
                return None;
            }
            let t = f.table + 2 * (frame % f.frames);
            let at = u16::from_le_bytes([z.data[t], z.data[t + 1]]) as usize;
            if at >= f.kept {
                return None;
            }
            if f.open.is_none() {
                let mut all = vec![0u8; n * f.kept];
                if inflate::into(&z.data[f.stream.0..f.stream.1], &mut all) != Some(all.len()) {
                    return None;
                }
                if held + all.len() > KEPT {
                    // (the films inflated before are let go; they are inflated again when drawn)
                    z.films.iter_mut().for_each(|f| f.open = None);
                }
                z.films[fi].open = Some(all);
            }
            let f = &z.films[fi];
            let all = f.open.as_ref()?;
            Some(then(f.ox, f.oy, f.w, f.h, &all[at * n..(at + 1) * n]))
        })
    }

    /// Lay `color` with the browser's coverage of frame `frame` of `name`, its box `side` device
    /// px across at (x, y) (on whole device pixels, as the page puts it). False when there are no
    /// pixels for this picture at this size.
    pub fn draw(cv: &mut Canvas, name: &str, frame: usize, x: f32, y: f32, side: f32, color: Color) -> bool {
        let Some(side) = whole(side) else { return false };
        with_frame(name, frame, side, |ox, oy, w, _, cov| {
            let (x0, y0) = (x.round() as i32 + ox, y.round() as i32 + oy);
            for (row, line) in cov.chunks_exact(w).enumerate() {
                cv.blend_row(x0, y0 + row as i32, line, color);
            }
        })
        .is_some()
    }

    /// The pixels of `name` made at `from` (device px) laid over a box `side` across, scaled
    /// (bilinear): for a size the design no longer has (Music's old genre tiles, until its pills
    /// are ported). False when there are none.
    pub fn draw_scaled(cv: &mut Canvas, name: &str, frame: usize, x: f32, y: f32, side: f32, from: u16, color: Color) -> bool {
        let k = side / from as f32;
        with_frame(name, frame, from, |ox, oy, w, h, cov| {
            let (x0, y0) = ((x + ox as f32 * k).floor() as i32, (y + oy as f32 * k).floor() as i32);
            let (tw, th) = ((w as f32 * k).ceil() as i32 + 2, (h as f32 * k).ceil() as i32 + 2);
            let at = |px: i32, py: i32| if px < 0 || py < 0 || px >= w as i32 || py >= h as i32 { 0.0 } else { cov[py as usize * w + px as usize] as f32 };
            let mut line = vec![0u8; tw as usize];
            for ty in 0..th {
                let sy = ((y0 + ty) as f32 + 0.5 - y) / k - oy as f32 - 0.5;
                let (fy, py) = (sy - sy.floor(), sy.floor() as i32);
                for (tx, v) in line.iter_mut().enumerate() {
                    let sx = ((x0 + tx as i32) as f32 + 0.5 - x) / k - ox as f32 - 0.5;
                    let (fx, px) = (sx - sx.floor(), sx.floor() as i32);
                    let top = at(px, py) * (1.0 - fx) + at(px + 1, py) * fx;
                    let bottom = at(px, py + 1) * (1.0 - fx) + at(px + 1, py + 1) * fx;
                    *v = (top * (1.0 - fy) + bottom * fy + 0.5) as u8;
                }
                cv.blend_row(x0, y0 + ty, &line, color);
            }
        })
        .is_some()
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
        // (the app pictures at 32 and 48; the other sizes are Music's genres)
        for side in [64u16, 96] {
            assert!(pixels::has("missions", side as f32), "missions at {side}");
            assert!(pixels::has("compass", side as f32), "compass at {side}");
        }
        assert!(!pixels::has("missions", 100.0));
        let mut cv = Canvas::new(200, 200);
        cv.fill(cv.bounds(), 0xfff0_f0f0);
        assert!(draw(&mut cv, "missions", 0, 50.0, 50.0, 96.0, 0xff35_3535));
        let inked = (0..200).flat_map(|y| (0..200).map(move |x| (x, y))).filter(|&(x, y)| cv.get(x, y) & 0xff < 0x60).count();
        assert!(inked > 300, "{inked} pixels inked");
        // every film of every size inflates whole, to the byte, frame by frame as Chrome drew it
        for side in [64u16, 96] {
            for name in ["missions", "music", "compass", "health", "calculator", "browser", "settings", "myviolet"] {
                for frame in 0..40 {
                    let mut cv = Canvas::new(200, 200);
                    assert!(pixels::draw(&mut cv, name, frame, 50.0, 50.0, side as f32, 0xff00_0000), "{name} {frame} at {side}");
                }
            }
        }
        // a size without pixels is drawn as strokes
        assert!(draw(&mut cv, "missions", 0, 50.0, 50.0, 90.0, 0xff35_3535));
    }
}
