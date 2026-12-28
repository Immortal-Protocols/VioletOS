//! What her ring goes over into: the line round what it will be. Each begins in the middle of its top and runs clockwise, so whatever closes along it closes as a clock does, and a place on
//! it is said in rounds, 0 to 1, for all of them alike.
use crate::corner::{stretch, CURVE};
use std::f32::consts::{FRAC_PI_2, TAU};
use std::sync::OnceLock;

/// The line round something. All of them are 1 high.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Outline {
    /// What is fetched has no shape of its own: it stays the circle of her ring.
    Circle,
    /// A tile of Home, with Home's own corner.
    Tile,
    /// The same as a sign among others: so small it needs a rounder one to look as round.
    Sign,
    Phone,
}
/// A tile of Home is so wide, and that is its corner (points); a phone is so wide and has such a corner where it is 1 high: as the stores draw one (shop/pics.rs), a little rounder, for dust makes
/// a bend look tighter than it is.
pub const TILE: (f32, f32) = (166., 23.);
const PHONE: (f32, f32) = (0.472, 0.082);
const SIGN: f32 = 0.25;

/// A place on it, and which way is out there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub nx: f32,
    pub ny: f32,
}

const N: usize = 720;
type Table = [Place; N];

impl Outline {
    pub fn wide(self) -> f32 {
        if self == Outline::Phone { PHONE.0 } else { 1. }
    }
    /// The corner of its box, where it is `high`; a circle's is half of that.
    pub fn corner(self, high: f32) -> f32 {
        high * match self {
            Outline::Circle => 0.5,
            Outline::Tile => TILE.1 / TILE.0,
            Outline::Sign => SIGN,
            Outline::Phone => PHONE.1,
        }
    }
    /// How long it is.
    pub fn long(self) -> f32 {
        static LONG: OnceLock<[f32; 3]> = OnceLock::new();
        let long = LONG.get_or_init(|| [Outline::Tile, Outline::Sign, Outline::Phone].map(|o| length(&line(o.wide(), o.corner(1.)))));
        self.table().map_or(TAU / 2., |t| long[t])
    }
    /// Which of the tables it has; a circle needs none.
    fn table(self) -> Option<usize> {
        match self {
            Outline::Circle => None,
            Outline::Tile => Some(0),
            Outline::Sign => Some(1),
            Outline::Phone => Some(2),
        }
    }
    /// The place `round` of the way round it from the middle of its top.
    pub fn at(self, round: f32) -> Place {
        static TABLES: [OnceLock<Table>; 3] = [const { OnceLock::new() }; 3];
        let Some(table) = self.table() else {
            let (s, c) = (round * TAU).sin_cos();
            return Place { x: s / 2., y: -c / 2., nx: s, ny: -c };
        };
        let table = TABLES[table].get_or_init(|| evenly(&line(self.wide(), self.corner(1.))));
        let at = round.rem_euclid(1.) * N as f32;
        let (a, b, k) = (&table[at as usize % N], &table[(at as usize + 1) % N], at.fract());
        let mix = |a: f32, b: f32| a + (b - a) * k;
        Place { x: mix(a.x, b.x), y: mix(a.y, b.y), nx: mix(a.nx, b.nx), ny: mix(a.ny, b.ny) }
    }
}

/// The line round a box `w` wide and 1 high, whose corners bend as every corner of the system does (corner.rs).
fn line(w: f32, corner: f32) -> Vec<(f32, f32)> {
    let r = (corner * stretch(CURVE)).min(w / 2.).min(0.5);
    // the corner at the right of its top; the others are that one turned over
    let bend: Vec<(f32, f32)> = (0..=60).map(|i| (i as f32 / 60. * FRAC_PI_2).sin_cos()).map(|(s, c)| (w / 2. - r + r * s.max(0.).powf(2. / CURVE), -0.5 + r - r * c.max(0.).powf(2. / CURVE))).collect();
    let back = |sx: f32, sy: f32| bend.iter().rev().map(move |p| (p.0 * sx, p.1 * sy));
    let on = |sx: f32, sy: f32| bend.iter().map(move |p| (p.0 * sx, p.1 * sy));
    [(0., -0.5)].into_iter().chain(on(1., 1.)).chain(back(1., -1.)).chain(on(-1., -1.)).chain(back(-1., 1.)).chain([(0., -0.5)]).collect()
}
fn length(line: &[(f32, f32)]) -> f32 {
    line.windows(2).map(|p| (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1)).sum()
}
/// As many places on it as there are in a table, all as far apart.
fn evenly(line: &[(f32, f32)]) -> Table {
    let apart = length(line) / N as f32;
    let (mut at, mut left, mut i) = (Vec::with_capacity(N), 0., 0);
    while at.len() < N {
        let (a, b) = (line[i], line[(i + 1).min(line.len() - 1)]);
        let long = (b.0 - a.0).hypot(b.1 - a.1);
        if left <= long && long > 0. {
            at.push((a.0 + (b.0 - a.0) * left / long, a.1 + (b.1 - a.1) * left / long));
            left += apart;
        } else if i + 2 < line.len() {
            left -= long;
            i += 1;
        } else {
            // (what is lost in adding up so many short ways)
            at.push(line[0]);
        }
    }
    std::array::from_fn(|k| {
        let (before, after) = (at[(k + N - 2) % N], at[(k + 2) % N]);
        let (dx, dy) = (after.0 - before.0, after.1 - before.1);
        let l = dx.hypot(dy).max(1e-6);
        // (it runs clockwise: out is to its left)
        Place { x: at[k].0, y: at[k].1, nx: dy / l, ny: -dx / l }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each begins in the middle of its top, runs clockwise, has all its places as far apart and ends where it began; and out is out.
    #[test]
    fn every_outline_runs_clockwise_from_the_middle_of_its_top() {
        for o in [Outline::Circle, Outline::Tile, Outline::Sign, Outline::Phone] {
            let w = o.wide();
            let quarter = |k: f32| (o.at(k).x, o.at(k).y);
            assert!(quarter(0.).0.abs() < 0.004 && (quarter(0.).1 + 0.5).abs() < 0.002 && quarter(0.5).0.abs() < 0.006 && (quarter(0.5).1 - 0.5).abs() < 0.002, "{o:?}: {:?} {:?}", quarter(0.), quarter(0.5));
            assert!((quarter(0.25).0 - w / 2.).abs() < 0.002 && quarter(0.25).1.abs() < 0.006 && (quarter(0.75).0 + w / 2.).abs() < 0.002, "{o:?}: a quarter round it is at its right");
            let all: Vec<Place> = (0..400).map(|i| o.at(i as f32 / 400.)).collect();
            for (i, p) in all.iter().enumerate() {
                let q = all[(i + 1) % 400];
                let far = (q.x - p.x).hypot(q.y - p.y);
                assert!((far - o.long() / 400.).abs() < o.long() / 400. * 0.06, "{o:?} {i}: {far}");
                assert!(p.x.abs() <= w / 2. + 1e-3 && p.y.abs() <= 0.5 + 1e-3 && (p.nx.hypot(p.ny) - 1.).abs() < 0.02 && p.x * p.nx + p.y * p.ny > 0.1, "{o:?} {i}: {p:?}");
            }
        }
    }

    /// The line runs along the edge of the tile Home draws, and of its corner.
    #[test]
    fn the_outline_of_a_tile_is_its_edge() {
        let (side, k) = (332, 332.);
        let mut cv = crate::Canvas::new(side + 40, side + 40);
        cv.soft_rect(crate::Rect::new(20, 20, 20 + side as i32, 20 + side as i32), Outline::Tile.corner(k), 0xffff_ffff);
        for i in 0..400 {
            let p = Outline::Tile.at(i as f32 / 400.);
            let seen = |off: f32| cv.get((20. + k / 2. + p.x * k + p.nx * off) as i32, (20. + k / 2. + p.y * k + p.ny * off) as i32) & 0xff;
            assert!(seen(-2.) > 200 && seen(2.) < 60, "{i}: {} inside, {} outside", seen(-2.), seen(2.));
        }
    }
}
