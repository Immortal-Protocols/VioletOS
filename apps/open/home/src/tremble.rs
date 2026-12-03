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
    compose_with(out, flat, tiles, area, ground, |i| angle(i, t_ms))
}

/// Draw into `out` the area `area` of `flat` with the tile `i` of `tiles` turned by `angle(i)`.
/// (Bilinear in whole numbers, two channels at a time; the inside of a tile, where no sample
/// can fall outside it, without a test per pixel: 43 ms a frame on the phone became a few.)
pub fn compose_with(out: &mut Canvas, flat: &Canvas, tiles: &[Rect], area: Rect, ground: u32, angle: impl Fn(usize) -> f64) {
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
        // the part of the tile every sample stays in: its own rows and columns less the most
        // a turn of 0.7° moves a pixel, and the area's own top and foot
        let keep = Rect::new(r.x0, r.y0.max(area.y0), r.x1, r.y1.min(area.y1));
        let margin = ((r.width().max(r.height()) as f32 / 2.0) * s.abs()).ceil() as i32 + 2;
        let safe = keep.inset(margin);
        // the source point steps by (cos, −sin) along a row: in 16.16 fixed point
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
                    // (inside `safe` every sample and its neighbours are in the tile)
                    let (p00, p10, p01, p11) = unsafe { (*src.get_unchecked(at), *src.get_unchecked(at + 1), *src.get_unchecked(at + w), *src.get_unchecked(at + w + 1)) };
                    // most of a tile is its plate: four equal neighbours need no mixing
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
mod tests {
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
    }
}
