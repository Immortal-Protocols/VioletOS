//! The genres drawn by hand (faceplate os/genre-sketch.js, round 42): one instrument each on a
//! 64 grid, drawn as a marker draws, one weight (3.2) with round ends and a second pass a little
//! apart (1.2 at 35 %, moved 1 and 0.8). The reference roughens them with a turbulence filter
//! whose noise changes `genre_sketch::FPS` times a second through `SEEDS` seeds, so the drawings
//! boil (8 Dec, the owner: "make music icons animate"); here the points of the lines are moved by
//! a smooth noise of the same scale, one noise a seed.
//!
//! Every drawing is made once a size and a seed into a mask of coverage (`Masks`), then only
//! laid on the screen: a boil step of a page of genres is a few copies of a mask, no lines.
use super::sketch_data::SKETCHES;
use violet::{
    faceplate::{interactions::genre_sketch, SCALE},
    Canvas, Color,
};

/// The seeds the noise steps through, and how many steps a second.
pub const SEEDS: usize = genre_sketch::SEEDS as usize;
pub const FPS: f32 = genre_sketch::FPS;
/// The weight of the line and of its second pass, on 64; the second pass's share and its move.
const WEIGHT: f32 = 3.2;
const HAIR: f32 = 1.2;
const HAIR_SHARE: f32 = 0.35;
const HAIR_MOVE: (f32, f32) = (1.0, 0.8);
/// The noise: how fine (a turn of it every 1 / 0.09 units, `baseFrequency`) and how far it moves
/// a point (`feDisplacementMap scale` 2.2: half of it either way).
const FREQUENCY: f32 = 0.09;
const REACH: f32 = 1.1;

/// Which drawing a genre has (the table's own order; a genre it does not know is House's).
pub fn index(name: &str) -> usize {
    SKETCHES.iter().position(|(n, _)| *n == name).or_else(|| SKETCHES.iter().position(|(n, _)| *n == "House")).unwrap_or(0)
}

/// Which of the three noises a genre takes (the reference: the sum of its letters, mod 3), so
/// neighbours do not move in step.
pub fn phase(name: &str) -> usize {
    name.chars().map(|c| c as usize).sum::<usize>() % 3
}

/// The seed shown at `t` seconds by a drawing of `phase`.
pub fn seed_at(t: f64, phase: usize) -> usize {
    ((t * FPS as f64) as usize + phase) % SEEDS
}

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374761393) ^ (y as u32).wrapping_mul(668265263) ^ seed.wrapping_mul(2246822519);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^= h >> 16;
    (h & 0xffff) as f32 / 65535.0 * 2.0 - 1.0
}

/// Smooth value noise, -1 to 1.
fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let (x0, y0) = (x.floor(), y.floor());
    let (fx, fy) = (x - x0, y - y0);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let (ix, iy) = (x0 as i32, y0 as i32);
    let a = hash(ix, iy, seed) + (hash(ix + 1, iy, seed) - hash(ix, iy, seed)) * sx;
    let b = hash(ix, iy + 1, seed) + (hash(ix + 1, iy + 1, seed) - hash(ix, iy + 1, seed)) * sx;
    a + (b - a) * sy
}

/// Coverage of a line with round ends of `width` (device px) into `buf` (side × side), the
/// most of what is there and what it adds: overlapping ends do not darken.
fn capsule(buf: &mut [u8], side: usize, (x0, y0): (f32, f32), (x1, y1): (f32, f32), width: f32) {
    let r = width / 2.0;
    let (lx, ly) = ((x0.min(x1) - r - 1.0).floor().max(0.0) as usize, (y0.min(y1) - r - 1.0).floor().max(0.0) as usize);
    let (hx, hy) = (((x0.max(x1) + r + 1.0).ceil() as usize).min(side), ((y0.max(y1) + r + 1.0).ceil() as usize).min(side));
    let (dx, dy) = (x1 - x0, y1 - y0);
    let l2 = dx * dx + dy * dy;
    for y in ly..hy {
        let py = y as f32 + 0.5;
        for x in lx..hx {
            let px = x as f32 + 0.5;
            let t = if l2 > 0.0 { (((px - x0) * dx + (py - y0) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
            let (ex, ey) = (px - x0 - t * dx, py - y0 - t * dy);
            let d = (ex * ex + ey * ey).sqrt() - r;
            let cov = (0.5 - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                let v = &mut buf[y * side + x];
                *v = (*v).max((cov * 255.0 + 0.5) as u8);
            }
        }
    }
}

/// A drawing `side` device px square at one seed of its noise, as coverage (0 to 255).
pub fn render(index: usize, side: usize, seed: usize) -> Vec<u8> {
    let (_, lines) = SKETCHES[index.min(SKETCHES.len() - 1)];
    let k = side as f32 / 64.0;
    let seed = 4 + 5 * seed as u32; // the reference's seeds: 4, 9, 14, 19
    let moved = |&(x, y): &(f32, f32)| {
        let (nx, ny) = (x * FREQUENCY, y * FREQUENCY);
        (x + REACH * noise(nx, ny, seed), y + REACH * noise(nx + 31.7, ny + 17.3, seed ^ 0x5bd1))
    };
    let (mut line, mut hair) = (vec![0u8; side * side], vec![0u8; side * side]);
    for points in lines.iter() {
        let at: Vec<(f32, f32)> = points.iter().map(moved).collect();
        for pair in at.windows(2) {
            let (a, b) = ((pair[0].0 * k, pair[0].1 * k), (pair[1].0 * k, pair[1].1 * k));
            capsule(&mut line, side, a, b, WEIGHT * k);
            let (mx, my) = (HAIR_MOVE.0 * k, HAIR_MOVE.1 * k);
            capsule(&mut hair, side, (a.0 + mx, a.1 + my), (b.0 + mx, b.1 + my), HAIR * k);
        }
    }
    // the second pass under the first, at its share: 1 − (1 − a)(1 − 0.35 b)
    for (l, h) in line.iter_mut().zip(&hair) {
        let (a, b) = (*l as f32 / 255.0, *h as f32 / 255.0 * HAIR_SHARE);
        *l = ((1.0 - (1.0 - a) * (1.0 - b)) * 255.0 + 0.5) as u8;
    }
    line
}

/// The drawings made so far: (drawing, side in device px, seed) → coverage.
#[derive(Default)]
pub struct Masks {
    made: Vec<((usize, usize, usize), Vec<u8>)>,
}

impl Masks {
    fn get(&mut self, index: usize, side: usize, seed: usize) -> &[u8] {
        let key = (index, side, seed);
        let at = match self.made.iter().position(|(k, _)| *k == key) {
            Some(at) => at,
            None => {
                // (a handful of sizes are ever asked for; a size seen once is let go first)
                if self.made.len() >= 18 * SEEDS * 2 {
                    self.made.remove(0);
                }
                self.made.push((key, render(index, side, seed)));
                self.made.len() - 1
            }
        };
        &self.made[at].1
    }

    /// Lay drawing `index` at `seed` over the canvas, `side` points square at (x, y), in `ink`.
    pub fn draw(&mut self, cv: &mut Canvas, index: usize, seed: usize, x: f32, y: f32, side: f32, ink: Color) {
        let n = (side * SCALE).round() as usize;
        let (x0, y0) = ((x * SCALE).round() as i32, (y * SCALE).round() as i32);
        let clip = cv.clip();
        if y0 + n as i32 <= clip.y0 || y0 >= clip.y1 {
            return;
        }
        let mask = self.get(index, n, seed);
        for row in 0..n {
            cv.blend_row(x0, y0 + row as i32, &mask[row * n..(row + 1) * n], ink);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_genre_has_its_drawing() {
        assert_eq!(SKETCHES.len(), 18);
        assert_eq!(index("Lo-Fi Hip-Hop"), 8);
        assert_eq!(index("Polka"), index("House"));
        // the reference's three noises: the letters of "House" sum to 516
        assert_eq!(phase("House"), 516 % 3);
    }

    #[test]
    fn the_noise_moves_a_point_a_little_and_smoothly() {
        let (a, b) = (noise(1.0, 1.0, 4), noise(1.05, 1.0, 4));
        assert!(a.abs() <= 1.0 && (a - b).abs() < 0.2);
        assert_ne!(render(0, 64, 0), render(0, 64, 1), "a new seed is a new drawing");
        let ink = render(0, 176, 0).iter().filter(|&&v| v > 128).count();
        assert!(ink > 1500 && ink < 12000, "{ink}");
    }
}
