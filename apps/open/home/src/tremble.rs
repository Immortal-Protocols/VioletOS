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
    let t = t_ms / 1000.0 + STAGGER_S * i as f64;
    let ways = t / WAY_S;
    let n = ways.floor();
    let mut k = ways - n;
    if (n as i64).rem_euclid(2) == 1 {
        k = 1.0 - k;
    }
    (-TURN + 2.0 * TURN * ease_in_out(k)).to_radians()
}

/// Draw into `out` the area `area` of `flat` with every tile of `tiles` turned by its angle.
pub fn compose(out: &mut Canvas, flat: &Canvas, tiles: &[Rect], area: Rect, t_ms: f64, ground: u32) {
    let w = out.w;
    for y in area.y0..area.y1 {
        let row = y as usize * w;
        out.px[row + area.x0 as usize..row + area.x1 as usize].copy_from_slice(&flat.px[row + area.x0 as usize..row + area.x1 as usize]);
    }
    // first the ground under every tile's room, then each tile turned (a tile's room overlaps
    // only the seams round it)
    for (i, r) in tiles.iter().enumerate() {
        let room = r.inset(-ROOM).intersect(area);
        if room.is_empty() {
            continue;
        }
        let g = ground;
        let a = angle(i, t_ms);
        let (s, c) = (a.sin() as f32, a.cos() as f32);
        let (cx, cy) = ((r.x0 + r.x1) as f32 / 2.0, (r.y0 + r.y1) as f32 / 2.0);
        for y in room.y0..room.y1 {
            let dy = y as f32 + 0.5 - cy;
            let row = y as usize * w;
            for x in room.x0..room.x1 {
                let dx = x as f32 + 0.5 - cx;
                // where this pixel was before the turn
                let sx = c * dx + s * dy + cx - 0.5;
                let sy = -s * dx + c * dy + cy - 0.5;
                let (x0, y0) = (sx.floor(), sy.floor());
                let (fx, fy) = (sx - x0, sy - y0);
                let (x0, y0) = (x0 as i32, y0 as i32);
                let inside = |px: i32, py: i32| px >= r.x0 && px < r.x1 && py >= r.y0.max(area.y0) && py < r.y1.min(area.y1);
                let at = |px: i32, py: i32| if inside(px, py) { flat.get(px, py) } else { g };
                let (p00, p10, p01, p11) = (at(x0, y0), at(x0 + 1, y0), at(x0, y0 + 1), at(x0 + 1, y0 + 1));
                out.px[row + x as usize] = bilinear(p00, p10, p01, p11, fx, fy);
            }
        }
    }
}

fn bilinear(a: u32, b: u32, c: u32, d: u32, fx: f32, fy: f32) -> u32 {
    let (wa, wb, wc, wd) = ((1.0 - fx) * (1.0 - fy), fx * (1.0 - fy), (1.0 - fx) * fy, fx * fy);
    let ch = |shift: u32| {
        let v = |p: u32| ((p >> shift) & 0xff) as f32;
        ((v(a) * wa + v(b) * wb + v(c) * wc + v(d) * wd).round().clamp(0.0, 255.0) as u32) << shift
    };
    0xff00_0000 | ch(16) | ch(8) | ch(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tile_turns_seven_tenths_of_a_degree_each_way_in_014_s() {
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

    #[test]
    fn a_turned_tile_keeps_its_middle_and_moves_its_corners() {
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
