//! Edit mode's tremble, as the reference has it (os/os.css `os-tremble`): every tile turns
//! from −0.7° to 0.7° and back, 0.14 s each way on `ease-in-out`, the tile with index `i`
//! 0.037 s × i ahead of the first. The whole tile turns about its middle: its plate, its
//! name, its picture and its key.
//!
//! Home is drawn once without the movement (`flat`); each frame turns every tile's part of
//! it on its own middle (bilinear), the ground between them as it is. The tiles stand on the
//! ground, so what a tile's turn uncovers is ground.
use violet::{Canvas, Rect};

/// How far a tile turns either way, in degrees, and the time of one way.
const TURN: f64 = 0.7;
const WAY_S: f64 = 0.14;
const STAGGER_S: f64 = 0.037;
/// The room round a tile its corners may turn into (device pixels).
const ROOM: i32 = 4;

/// CSS `ease-in-out`: cubic-bezier(0.42, 0, 0.58, 1).
fn ease_in_out(x: f64) -> f64 {
    let (x1, x2) = (0.42, 0.58);
    let bx = |t: f64| 3.0 * (1.0 - t) * (1.0 - t) * t * x1 + 3.0 * (1.0 - t) * t * t * x2 + t * t * t;
    let by = |t: f64| 3.0 * (1.0 - t) * t * t + t * t * t;
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..30 {
        let mid = (lo + hi) / 2.0;
        if bx(mid) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    by((lo + hi) / 2.0)
}

/// The turn of tile `i` at `t_ms` after the trembling began, in radians.
pub fn angle(i: usize, t_ms: f64) -> f64 {
    turn(i, t_ms, WAY_S, false)
}

/// The turn of tile `i` at `t_ms` when one way takes `way_s`; `reverse` is CSS
/// `alternate-reverse`, the first way from 0.7° to −0.7° (the Arcade's every second tile).
pub fn turn(i: usize, t_ms: f64, way_s: f64, reverse: bool) -> f64 {
    let t = t_ms / 1000.0 + STAGGER_S * i as f64;
    let ways = t / way_s;
    let n = ways.floor();
    let mut k = ways - n;
    if ((n as i64).rem_euclid(2) == 1) != reverse {
        k = 1.0 - k;
    }
    (-TURN + 2.0 * TURN * ease_in_out(k)).to_radians()
}

/// Draw into `out` the area `area` of `flat` with every tile of `tiles` turned by its angle
/// (Home's: `angle(i, t_ms)`).
#[allow(dead_code)]
pub fn compose(out: &mut Canvas, flat: &Canvas, tiles: &[Rect], area: Rect, t_ms: f64, ground: u32) {
    // (10 Dec: a frame every 25 ms on the phone, all of it this) the rows in three bands, two of them
    // on threads of their own: the runtime runs the app in front's other threads on the two big cores
    // beside its own (runtime sys.rs `tier_thread`). Each band writes only its own rows of `out` and
    // reads `flat`, which nothing writes meanwhile.
    const BANDS: i32 = 3;
    let h = area.height();
    if h < 3 * 64 || out.w != flat.w || out.h != flat.h {
        return compose_with(out, flat, tiles, area, ground, |i| angle(i, t_ms));
    }
    let band = |b: i32| Rect::new(area.x0, area.y0 + h * b / BANDS, area.x1, area.y0 + h * (b + 1) / BANDS);
    let (w, hh) = (out.w, out.h);
    let (dst, src) = (out.px.as_mut_ptr() as usize, flat.px.as_ptr() as usize);
    std::thread::scope(|scope| {
        for b in 1..BANDS {
            let r = band(b);
            scope.spawn(move || {
                // SAFETY: the bands' rows are disjoint and both buffers outlive the scope
                let (mut o, f) = unsafe { (Canvas::from_raw(dst as *mut u32, w, hh), Canvas::from_raw(src as *mut u32, w, hh)) };
                compose_rows(&mut o, &f, tiles, area, r, ground, |i| angle(i, t_ms));
            });
        }
        let mut o = unsafe { Canvas::from_raw(dst as *mut u32, w, hh) };
        let f = unsafe { Canvas::from_raw(src as *mut u32, w, hh) };
        compose_rows(&mut o, &f, tiles, area, band(0), ground, |i| angle(i, t_ms));
    });
}

/// Draw into `out` the area `area` of `flat` with the tile `i` of `tiles` turned by `angle(i)`.
/// (Bilinear in whole numbers, two channels at a time; the inside of a tile, where no sample
/// can fall outside it, without a test per pixel: 43 ms a frame on the phone became a few.
/// Where the four pixels a sample falls between are one colour, so is the sample: along a row
/// a run of such pixels (most of a tile is its plate) is laid at once, as far as the two rows
/// of the picture under it stay that colour and the sample stays between those two rows; the
/// pixels laid are the ones a sample each would give.)
pub fn compose_with(out: &mut Canvas, flat: &Canvas, tiles: &[Rect], area: Rect, ground: u32, angle: impl Fn(usize) -> f64) {
    compose_rows(out, flat, tiles, area, area, ground, angle)
}

/// `compose_with`, writing only the rows of `rows` (a band of `area`; the tiles sample as in all of it).
pub fn compose_rows(out: &mut Canvas, flat: &Canvas, tiles: &[Rect], area: Rect, rows: Rect, ground: u32, angle: impl Fn(usize) -> f64) {
    let w = out.w;
    // the picture as it stands, but where a tile's room is (every pixel of which its turned
    // tile sets below)
    let rooms: Vec<Rect> = tiles.iter().map(|r| r.inset(-ROOM).intersect(area)).filter(|r| !r.is_empty()).collect();
    let band = area.intersect(rows);
    let rooms: Vec<Rect> = rooms.iter().map(|r| r.intersect(band)).filter(|r| !r.is_empty()).collect();
    copy_around(out, flat, band, &rooms);
    let src: &[u32] = &flat.px;
    for (i, r) in tiles.iter().enumerate() {
        let room = r.inset(-ROOM).intersect(area);
        if room.is_empty() {
            continue;
        }
        let a = angle(i);
        let (s, c) = (a.sin() as f32, a.cos() as f32);
        let (cx, cy) = ((r.x0 + r.x1) as f32 / 2.0, (r.y0 + r.y1) as f32 / 2.0);
        // the tile's own pixels, within the area's top and foot: a sample outside them is ground
        let keep = Rect::new(r.x0, r.y0.max(area.y0), r.x1, r.y1.min(area.y1)).intersect(flat.bounds());
        // the source point steps by (cos, −sin) along a row: in 16.16 fixed point
        let (step_x, step_y) = ((c * 65536.0) as i32, (-s * 65536.0) as i32);
        // (a sample by the tile's edge: what lies outside the tile is ground)
        let edge = |sx: i32, sy: i32| {
            let (x0, y0) = (sx >> 16, sy >> 16);
            // (all four outside it: ground, as the four mixed would give)
            if y0 + 1 < keep.y0 || y0 >= keep.y1 || x0 + 1 < keep.x0 || x0 >= keep.x1 {
                return 0xff00_0000 | ground;
            }
            let (wx, wy) = (((sx >> 8) & 0xff) as u32, ((sy >> 8) & 0xff) as u32);
            let get = |px: i32, py: i32| {
                if px >= keep.x0 && px < keep.x1 && py >= keep.y0 && py < keep.y1 { src[py as usize * w + px as usize] } else { ground }
            };
            lerp4(get(x0, y0), get(x0 + 1, y0), get(x0, y0 + 1), get(x0 + 1, y0 + 1), wx, wy)
        };
        for y in room.y0.max(band.y0)..room.y1.min(band.y1) {
            let dy = y as f32 + 0.5 - cy;
            let row = y as usize * w;
            let dx0 = room.x0 as f32 + 0.5 - cx;
            let mut sx = ((c * dx0 + s * dy + cx - 0.5) * 65536.0) as i32;
            let mut sy = ((-s * dx0 + c * dy + cy - 0.5) * 65536.0) as i32;
            // the row's columns whose four samples are all inside the tile: from where the
            // sample has come into it to where it would leave it, either way (the sample moves
            // by whole steps along the row, so the columns are found from those steps exactly)
            let (sa, sb) = inside(sx, sy, step_x, step_y, keep, room.width());
            let (sa, sb) = (room.x0 + sa, room.x0 + sb);
            let dst = &mut out.px[row + room.x0 as usize..row + room.x1 as usize];
            let mut x = room.x0;
            while x < sa {
                dst[(x - room.x0) as usize] = edge(sx, sy);
                sx += step_x;
                sy += step_y;
                x += 1;
            }
            while x < sb {
                let (x0, y0) = (sx >> 16, sy >> 16);
                let at = y0 as usize * w + x0 as usize;
                // (between `sa` and `sb` every sample and its neighbours are in the tile)
                let (p00, p10, p01, p11) = unsafe { (*src.get_unchecked(at), *src.get_unchecked(at + 1), *src.get_unchecked(at + w), *src.get_unchecked(at + w + 1)) };
                let k = (x - room.x0) as usize;
                if p00 == p10 && p00 == p01 && p00 == p11 {
                    // the samples after it that stay between the same two rows, and inside;
                    // the n-th of them falls between columns no further than n on: while both
                    // rows are this colour that far, it is this colour
                    let further = ((sb - x - 1) as usize).min(rows_held(sy, step_y) - 1).min(src.len().saturating_sub(at + w + 2));
                    let n = same_run(&src[at + 2..at + 2 + further], &src[at + w + 2..at + w + 2 + further], p00);
                    dst[k..k + 1 + n].fill(p00);
                    let go = n as i32 + 1;
                    sx += step_x * go;
                    sy += step_y * go;
                    x += go;
                } else {
                    let (wx, wy) = (((sx >> 8) & 0xff) as u32, ((sy >> 8) & 0xff) as u32);
                    dst[k] = lerp4(p00, p10, p01, p11, wx, wy);
                    sx += step_x;
                    sy += step_y;
                    x += 1;
                }
            }
            while x < room.x1 {
                dst[(x - room.x0) as usize] = edge(sx, sy);
                sx += step_x;
                sy += step_y;
                x += 1;
            }
        }
    }
}

/// `from`'s pixels into `out` within `area`, but those inside any of `holes` (which the caller
/// sets itself, every pixel of them).
pub fn copy_around(out: &mut Canvas, from: &Canvas, area: Rect, holes: &[Rect]) {
    let w = out.w;
    let mut spans: Vec<(i32, i32)> = Vec::with_capacity(holes.len());
    for y in area.y0..area.y1 {
        let row = y as usize * w;
        spans.clear();
        spans.extend(holes.iter().filter(|r| y >= r.y0 && y < r.y1 && r.x0 < r.x1).map(|r| (r.x0.max(area.x0), r.x1.min(area.x1))));
        spans.sort_unstable();
        let mut x = area.x0;
        for &(a, b) in spans.iter().chain(std::iter::once(&(area.x1, area.x1))) {
            if a > x {
                out.px[row + x as usize..row + a as usize].copy_from_slice(&from.px[row + x as usize..row + a as usize]);
            }
            x = x.max(b);
        }
    }
}

/// The samples `k` of a row (of `len`), at (`sx` + k·`step_x`, `sy` + k·`step_y`) in 16.16,
/// whose four pixels are all within `keep`: from the first to the one after the last (none if
/// they are the same). `step_x` is never below 0.
fn inside(sx: i32, sy: i32, step_x: i32, step_y: i32, keep: Rect, len: i32) -> (i32, i32) {
    let (sx, sy, step_x, step_y) = (sx as i64, sy as i64, step_x as i64, step_y as i64);
    let one = |v: i32| (v as i64) << 16;
    // the first k from which s + k·step is at least v (it only grows), or below v (it only
    // falls)
    let at_least = |s: i64, step: i64, v: i64| -> i64 {
        if s >= v {
            0
        } else if step > 0 {
            (v - s + step - 1) / step
        } else {
            i64::MAX
        }
    };
    let below = |s: i64, step: i64, v: i64| -> i64 {
        if s < v {
            0
        } else if step < 0 {
            (s - v) / -step + 1
        } else {
            i64::MAX
        }
    };
    // a sample's columns x0 and x0 + 1 within keep: keep.x0 ≤ x0 ≤ keep.x1 − 2; its rows alike
    let (x_from, x_to) = (at_least(sx, step_x, one(keep.x0)), at_least(sx, step_x, one(keep.x1 - 1)));
    let (y_from, y_to) = if step_y >= 0 {
        (at_least(sy, step_y, one(keep.y0)), at_least(sy, step_y, one(keep.y1 - 1)))
    } else {
        (below(sy, step_y, one(keep.y1 - 1)), below(sy, step_y, one(keep.y0)))
    };
    let from = x_from.max(y_from).min(len as i64);
    let to = x_to.min(y_to).min(len as i64).max(from);
    (from as i32, to as i32)
}

/// How many samples from `sy` on, stepping by `step_y` (16.16), stay between the same two
/// rows of the picture (this one included).
#[inline(always)]
fn rows_held(sy: i32, step_y: i32) -> usize {
    let f = sy & 0xffff;
    match step_y {
        0 => usize::MAX,
        s if s < 0 => (f / -s) as usize + 1,
        s => ((0xffff - f) / s) as usize + 1,
    }
}

/// How many pixels from the start of `top` and `bottom` (as long as each other) are both `c`.
#[inline(always)]
pub(crate) fn same_run(top: &[u32], bottom: &[u32], c: u32) -> usize {
    let n = top.len().min(bottom.len());
    let mut i = 0;
    while i + 8 <= n {
        let mut all = true;
        for j in 0..8 {
            all &= (top[i + j] == c) & (bottom[i + j] == c);
        }
        if !all {
            break;
        }
        i += 8;
    }
    while i < n && top[i] == c && bottom[i] == c {
        i += 1;
    }
    i
}

/// Two pixels mixed by `k` of 256, red and blue together, then green.
#[inline(always)]
fn lerp2(a: u32, b: u32, k: u32) -> u32 {
    let rb = ((a & 0x00ff_00ff) * (256 - k) + (b & 0x00ff_00ff) * k) >> 8 & 0x00ff_00ff;
    let g = ((a & 0x0000_ff00) * (256 - k) + (b & 0x0000_ff00) * k) >> 8 & 0x0000_ff00;
    rb | g
}

#[inline(always)]
fn lerp4(p00: u32, p10: u32, p01: u32, p11: u32, wx: u32, wy: u32) -> u32 {
    0xff00_0000 | lerp2(lerp2(p00, p10, wx), lerp2(p01, p11, wx), wy)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn a_tile_turns_seven_tenths_of_a_degree_each_way_in_014_s() {
        let _look = violet::faceplate::look::hold_worn();
        let deg = |i, t| angle(i, t).to_degrees();
        assert!((deg(0, 0.0) + 0.7).abs() < 1e-6);
        assert!((deg(0, 140.0) - 0.7).abs() < 1e-6);
        assert!((deg(0, 280.0) + 0.7).abs() < 1e-6);
        assert!(deg(0, 70.0).abs() < 1e-3, "half way it stands straight");
        // the next tile is 37 ms ahead
        assert!((deg(1, 0.0) - deg(0, 37.0)).abs() < 1e-9);
        // ease-in-out: slow at the ends
        assert!(deg(0, 14.0) < -0.6);
    }

    /// The Arcade's every second tile (os/apps/arcade.js): `alternate-reverse` over 0.16 s,
    /// from 0.7° to −0.7° first; the same tile on the plain way as Home's at 0.14 s.
    #[test]
    fn a_reversed_tile_turns_the_other_way_first() {
        let _look = violet::faceplate::look::hold_worn();
        let deg = |i, t, way, rev| turn(i, t, way, rev).to_degrees();
        assert!((deg(0, 0.0, 0.16, true) - 0.7).abs() < 1e-6);
        assert!((deg(0, 160.0, 0.16, true) + 0.7).abs() < 1e-6);
        assert!((deg(0, 320.0, 0.16, true) - 0.7).abs() < 1e-6);
        assert!((deg(1, 50.0, 0.14, false) - angle(1, 50.0).to_degrees()).abs() < 1e-12);
        assert!((deg(1, 0.0, 0.16, true) - deg(0, 37.0, 0.16, true)).abs() < 1e-9, "37 ms ahead");
    }

    #[test]
    fn a_turned_tile_keeps_its_middle_and_moves_its_corners() {
        let _look = violet::faceplate::look::hold_worn();
        let mut flat = Canvas::new(violet::W, violet::H);
        flat.fill(flat.bounds(), 0xff20_2020);
        let tile = Rect::new(100, 300, 440, 560);
        flat.fill(tile, 0xffe0_e0e0);
        let mut out = Canvas::new(violet::W, violet::H);
        compose(&mut out, &flat, &[tile], Rect::new(0, 0, violet::W as i32, violet::H as i32), 0.0, 0xff20_2020);
        assert_eq!(out.get(270, 430), 0xffe0_e0e0, "the middle stays");
        // at −0.7° the right edge leans: near its top it stands out past the column 439, near
        // its bottom it draws in
        let tl = (out.get(439, 310) >> 16) & 0xff;
        let bl = (out.get(439, 550) >> 16) & 0xff;
        assert!(tl != bl, "the corners move apart: {tl} {bl}");
    }

    /// The tremble as it was drawn before runs of one colour were laid at once (a sample a
    /// pixel): what it draws now has to be this, pixel for pixel.
    pub(crate) fn compose_a_sample_a_pixel(out: &mut Canvas, flat: &Canvas, tiles: &[Rect], area: Rect, ground: u32, angle: impl Fn(usize) -> f64) {
        let w = out.w;
        for y in area.y0..area.y1 {
            let row = y as usize * w;
            out.px[row + area.x0 as usize..row + area.x1 as usize].copy_from_slice(&flat.px[row + area.x0 as usize..row + area.x1 as usize]);
        }
        let src: &[u32] = &flat.px;
        for (i, r) in tiles.iter().enumerate() {
            let room = r.inset(-ROOM).intersect(area);
            if room.is_empty() {
                continue;
            }
            let a = angle(i);
            let (s, c) = (a.sin() as f32, a.cos() as f32);
            let (cx, cy) = ((r.x0 + r.x1) as f32 / 2.0, (r.y0 + r.y1) as f32 / 2.0);
            let keep = Rect::new(r.x0, r.y0.max(area.y0), r.x1, r.y1.min(area.y1));
            let margin = ((r.width().max(r.height()) as f32 / 2.0) * s.abs()).ceil() as i32 + 2;
            let safe = keep.inset(margin);
            let (step_x, step_y) = ((c * 65536.0) as i32, (-s * 65536.0) as i32);
            for y in room.y0..room.y1 {
                let dy = y as f32 + 0.5 - cy;
                let row = y as usize * w;
                let dx0 = room.x0 as f32 + 0.5 - cx;
                let mut sx = ((c * dx0 + s * dy + cx - 0.5) * 65536.0) as i32;
                let mut sy = ((-s * dx0 + c * dy + cy - 0.5) * 65536.0) as i32;
                let in_rows = y >= safe.y0 && y < safe.y1;
                let dst = &mut out.px[row + room.x0 as usize..row + room.x1 as usize];
                for (k, px) in dst.iter_mut().enumerate() {
                    let x = room.x0 + k as i32;
                    let (x0, y0) = (sx >> 16, sy >> 16);
                    let (wx, wy) = (((sx >> 8) & 0xff) as u32, ((sy >> 8) & 0xff) as u32);
                    *px = if in_rows && x >= safe.x0 && x < safe.x1 {
                        let at = y0 as usize * w + x0 as usize;
                        let (p00, p10, p01, p11) = (src[at], src[at + 1], src[at + w], src[at + w + 1]);
                        if p00 == p10 && p00 == p01 && p00 == p11 { p00 } else { lerp4(p00, p10, p01, p11, wx, wy) }
                    } else {
                        let get = |px: i32, py: i32| {
                            if px >= keep.x0 && px < keep.x1 && py >= keep.y0 && py < keep.y1 { src[py as usize * w + px as usize] } else { ground }
                        };
                        lerp4(get(x0, y0), get(x0 + 1, y0), get(x0, y0 + 1), get(x0 + 1, y0 + 1), wx, wy)
                    };
                    sx += step_x;
                    sy += step_y;
                }
            }
        }
    }

    /// Runs of one colour laid at once give the very pixels a sample a pixel gave: on plates
    /// with print, stripes either way and lone pixels, a tile at the area's top and foot, at
    /// both ends of the turn, straight, and everywhere between.
    #[test]
    fn a_run_of_one_colour_is_the_samples_it_stands_for() {
        let _look = violet::faceplate::look::hold_worn();
        let ground = 0xff20_2020;
        let mut flat = Canvas::new(violet::W, violet::H);
        flat.fill(flat.bounds(), ground);
        let mut tiles = Vec::new();
        let mut seed = 7u32;
        for r in 0..8 {
            for c in 0..2 {
                let t = Rect::new(24 + c * 344, 120 + r * 204, 24 + c * 344 + 336 - (r % 3) * 100, 120 + r * 204 + 196 - (r % 2) * 90);
                flat.fill(t, 0xffe0_e0e0 + r as u32);
                // print, stripes across and down, and lone pixels
                // (the last row runs past the foot of the screen)
                for y in (t.y0 + 20..(t.y1 - 20).min(violet::H as i32)).step_by(3) {
                    for x in (t.x0 + 20..t.x0 + 140).step_by(2) {
                        flat.px[y as usize * violet::W + x as usize] = 0xff30_3030;
                    }
                }
                flat.fill(Rect::new(t.x0 + 150, t.y0 + 30, t.x0 + 154, t.y1 - 10), 0xff80_4020);
                flat.fill(Rect::new(t.x0 + 10, t.y0 + 60, t.x1 - 10, t.y0 + 61), 0xff10_8040);
                for _ in 0..200 {
                    seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                    let (x, y) = (t.x0 + (seed >> 8) as i32 % t.width(), (t.y0 + (seed >> 20) as i32 % t.height()).min(violet::H as i32 - 1));
                    flat.px[y as usize * violet::W + x as usize] = seed | 0xff00_0000;
                }
                tiles.push(t);
            }
        }
        let area = Rect::new(0, 144, violet::W as i32, violet::H as i32);
        let (mut a, mut b) = (Canvas::new(violet::W, violet::H), Canvas::new(violet::W, violet::H));
        for k in 0..90 {
            let t_ms = k as f64 * 3.7;
            compose(&mut a, &flat, &tiles, area, t_ms, ground);
            compose_a_sample_a_pixel(&mut b, &flat, &tiles, area, ground, |i| angle(i, t_ms));
            assert!(a.px[..] == b.px[..], "at {t_ms} ms the turned tiles are not the samples' own");
        }
        for deg in [0.0f64, 0.7, -0.7, 0.01, -0.01, 0.35] {
            compose_with(&mut a, &flat, &tiles, area, ground, |_| deg.to_radians());
            compose_a_sample_a_pixel(&mut b, &flat, &tiles, area, ground, |_| deg.to_radians());
            assert!(a.px[..] == b.px[..], "turned {deg}°");
        }
    }
}

#[cfg(test)]
mod bench {
    use super::*;

    #[test]
    #[ignore]
    fn how_long_a_frame_of_trembling_takes() {
        let mut flat = Canvas::new(violet::W, violet::H);
        flat.fill(flat.bounds(), 0xff20_2020);
        let mut tiles = Vec::new();
        for r in 0..7 {
            for c in 0..2 {
                let t = Rect::new(24 + c * 344, 160 + r * 204, 24 + c * 344 + 336, 160 + r * 204 + 196);
                flat.fill(t, 0xffe0_e0e0);
                // a name and a picture: about a sixth of a tile is print
                for y in (t.y0 + 20..t.y1 - 20).step_by(3) {
                    for x in (t.x0 + 20..t.x0 + 140).step_by(2) {
                        flat.px[y as usize * violet::W + x as usize] = 0xff30_3030;
                    }
                }
                tiles.push(t);
            }
        }
        let mut out = Canvas::new(violet::W, violet::H);
        let area = Rect::new(0, 144, violet::W as i32, violet::H as i32);
        let t0 = std::time::Instant::now();
        for k in 0..60 {
            compose(&mut out, &flat, &tiles, area, k as f64 * 16.7, 0xff20_2020);
        }
        println!("a frame of trembling: {:.2} ms", t0.elapsed().as_secs_f64() * 1000.0 / 60.0);
        let t0 = std::time::Instant::now();
        for k in 0..60 {
            super::tests::compose_a_sample_a_pixel(&mut out, &flat, &tiles, area, 0xff20_2020, |i| angle(i, k as f64 * 16.7));
        }
        println!("a frame of trembling, a sample a pixel (as before): {:.2} ms", t0.elapsed().as_secs_f64() * 1000.0 / 60.0);
    }
}

