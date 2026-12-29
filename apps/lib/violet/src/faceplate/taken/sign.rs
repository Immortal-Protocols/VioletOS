//! What stands in the black a row goes under: our small bin, and once the row is swallowed our arrow back (959 of the canvas; the owner, 28 December: "a small trash icon like Apple has there, that smoothly appears as the liquid
//! thing on the side grows, and then turns into the undo icon when it got sucked into the edge").
//!
//! It is one line, the bin's and the arrow's, and the one is drawn over into the other: **the lid bends into the arrow's bow, the right side of the bin and its foot are the rest of that, its left side draws in.** The handle lies down
//! on the lid, the two ribs sink into the foot, and where the lid began the arrow's two short lines come out. No part of it is another part's shadow, nothing turns, and no point goes further than a quarter of the sign.
//!
//! The bin and the arrow are those of our keys (shop/parts.rs `runs`, "bin" and "undo"), so at rest it is those.
use super::super::flower::stroke;
use super::between;
use super::super::SCALE;
use crate::{Canvas, Color};
use std::cell::RefCell;

/// The field they are drawn on, how thick their line is on a sign of 20 points, and how far the lid lifts where letting go sends the row on (rad).
const FIELD: f32 = 24.0;
const LINE: f32 = 1.55;
const LIFTS: f32 = 0.21;
/// Where the lid is hinged, and how high the handle is.
const HINGE: (f32, f32) = (17.5, 7.0);
const HANDLE: f32 = 2.5;
/// The arrow is drawn a little lower on its field than the bin: by so much of that it is lifted, and both have their middle in the middle.
const LOWER: (f32, f32) = (0.25, 1.3);
/// So much of the change is over when the handle and the ribs are gone, and when the arrow's two short lines begin to come.
const GONE: f32 = 0.55;
const COME: f32 = 0.40;

/// The long line: the bin's corners, as many points as lie between each and the next, and between which angles of the arrow's bow those come to lie.
const BIN: [(f32, f32); 6] = [(4.5, 7.0), (19.5, 7.0), (17.5, 7.0), (16.6, 20.0), (7.4, 20.0), (6.5, 7.0)];
const BOW: ((f32, f32), f32, [f32; 6]) = ((12.06, 13.56), 8.0, [206.5, 312.0, 318.0, 400.0, 500.0, 526.0]);
const N: [usize; 5] = [20, 2, 16, 12, 14];
const ALL: usize = 65;

thread_local! {
    static COVER: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// The lines of it, on its field: `lid`: how far that is lifted, `back`: how far it is the arrow (0 to 1 each); `put` gets each line and how much of its thickness there is.
pub(super) fn lines(lid: f32, back: f32, mut put: impl FnMut(&[(f32, f32)], f32)) {
    let (sin, cos) = (LIFTS * lid * (1.0 - back)).sin_cos();
    let lifted = |(x, y): (f32, f32)| {
        let (dx, dy) = (x - HINGE.0, y - HINGE.1);
        (HINGE.0 + dx * cos - dy * sin, HINGE.1 + dx * sin + dy * cos)
    };
    let of = |part: usize, u: f32| {
        let (a, b) = (BIN[part], BIN[part + 1]);
        let bin = (between(a.0, b.0, u), between(a.1, b.1, u));
        let bin = if part < 2 { lifted(bin) } else { bin };
        let (s, c) = between(BOW.2[part], BOW.2[part + 1], u).to_radians().sin_cos();
        (between(bin.0, BOW.0.0 + BOW.1 * c, back), between(bin.1, BOW.0.1 + BOW.1 * s, back))
    };
    let mut long = [(0.0f32, 0.0f32); ALL];
    let mut i = 0;
    for (part, n) in N.into_iter().enumerate() {
        for k in 0..n {
            long[i] = of(part, k as f32 / n as f32);
            i += 1;
        }
    }
    long[ALL - 1] = of(4, 1.0);
    put(&long, 1.0);
    let stays = 1.0 - (back / GONE).min(1.0);
    if stays > 0.0 {
        // (the handle stands on the lid, wherever that is by now)
        let (a, d) = (of(0, 5.0 / 15.0), of(0, 10.0 / 15.0));
        let up = |p: (f32, f32)| (p.0 + HANDLE * stays * sin, p.1 - HANDLE * stays * cos);
        put(&[a, up(a), up(d), d], 1.0);
        // (the ribs sink into the foot: drawn in where they are they would be two dots under a line, and look at one)
        for x in [10.3, 13.7] {
            let foot = of(3, (16.6 - x) / 9.2);
            put(&[11.0, 16.5].map(|y| (between(foot.0, x, stays), between(foot.1, y, stays))), 1.0);
        }
    }
    let comes = ((back - COME) / (1.0 - COME)).clamp(0.0, 1.0);
    if comes > 0.0 {
        let at = (4.5, between(7.0, 10.0, back));
        put(&[(at.0, at.1 - 5.0 * comes), at, (at.0 + 5.0 * comes, at.1)], (comes * 4.0).min(1.0));
    }
}

/// It, its middle at (x, y) and `side` across (points), so much of it `there`, in `ink`.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw(cv: &mut Canvas, (x, y): (f32, f32), side: f32, lid: f32, back: f32, there: f32, ink: Color) {
    if side < 1.0 || there < 0.01 {
        return;
    }
    let (k, half) = (side / FIELD * SCALE, side * SCALE / 2.0 + 4.0);
    let corner = ((x * SCALE - half).floor(), (y * SCALE - half).floor());
    let w = (2.0 * half).ceil() as usize + 1;
    let at = |p: (f32, f32)| ((p.0 - FIELD / 2.0) * k + x * SCALE - corner.0, (p.1 - FIELD / 2.0 - between(LOWER.0, LOWER.1, back.clamp(0.0, 1.0))) * k + y * SCALE - corner.1);
    COVER.with_borrow_mut(|cover| {
        cover.clear();
        cover.resize(w * w, 0);
        lines(lid.clamp(0.0, 1.0), back.clamp(0.0, 1.0), |line, thick| {
            for s in line.windows(2) {
                stroke(cover, w, at(s[0]), at(s[1]), thick * LINE * side / 20.0 * SCALE / 2.0);
            }
        });
        let there = (there.min(1.0) * 256.0) as u32;
        for (row, line) in cover.chunks_exact_mut(w).enumerate() {
            if there < 256 {
                line.iter_mut().for_each(|c| *c = (u32::from(*c) * there >> 8) as u8);
            }
            cv.blend_row(corner.0 as i32, corner.1 as i32 + row as i32, line, ink);
        }
    });
}
