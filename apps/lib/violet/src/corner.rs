//! Corners, and how they stand inside each other.
//!
//! A corner here is not a circle set on two straight lines: its bend begins at nothing (a superellipse), so no point shows
//! where the straight line ends. And one rule for nesting, the one Apple's sheets follow (measured on iOS 27: a sheet stands
//! 8 in from the glass, its corner is the glass's less 8, the key in it has the sheet's corner less the room round it):
//!
//! > what stands inside something has its corner less the gap between them, and the same curve.
//!
//! So the gap is the same along the whole bend. A corner is named by how round it looks: the radius of the circle that cuts
//! as much off at 45 degrees. (companion/mac/taste/os-store, version 8, 174 and 175.)
use crate::canvas::{Canvas, Color, Rect};
use std::{cell::RefCell, rc::Rc};

/// The curve: |x|^N + |y|^N = 1. 2 is a circle.
pub const CURVE: f32 = 2.639;
/// A key's, whose sides are too short for the long bend.
pub const KEY_CURVE: f32 = 2.2;

/// The radius the curve needs to look as round as a circle of radius 1.
pub fn stretch(n: f32) -> f32 {
    (1.0 - 0.5f32.sqrt()) / (1.0 - 0.5f32.powf(1.0 / n))
}

/// The lower right corner of a box, `side` square: how much of each pixel is inside (255 all of it).
struct Bend {
    side: usize,
    cover: Vec<u8>,
}

/// How far (x, y) from the centre of the bend lies outside the curve, in the same length as `r`.
pub(crate) fn outside(x: f32, y: f32, r: f32, n: f32) -> f32 {
    let (u, v) = (x / r, y / r);
    let g = u.powf(n) + v.powf(n);
    if g <= 0.0 {
        return -r;
    }
    let slope = (u.powf(2.0 * n - 2.0) + v.powf(2.0 * n - 2.0)).sqrt() / g.powf((n - 1.0) / n);
    r * (g.powf(1.0 / n) - 1.0) / slope.max(1e-4)
}

impl Bend {
    fn new(r: f32, n: f32) -> Bend {
        let side = r.ceil().max(0.0) as usize;
        let mut cover = vec![0u8; side * side];
        // (the bend's centre lies r from both edges)
        let from = side as f32 - r;
        // how far the curve reaches in the row `y` under that centre
        let reach = |y: f32| if y >= r { 0.0 } else { r * (1.0 - (y.max(0.0) / r).powf(n)).max(0.0).powf(1.0 / n) };
        for j in 0..side {
            // (what is a pixel and a half within it is whole, and as far outside empty: only what lies between is asked for, six pixels of a row and not ninety: a card that grows has another bend in every picture)
            let y = j as f32 + 0.5 - from;
            let (whole, empty) = (reach(y + 1.5) - 1.5 + from, reach(y - 1.5) + 1.5 + from);
            let whole = if y + 1.5 >= r { 0 } else { whole.max(0.0) as usize }.min(side);
            cover[j * side..j * side + whole].fill(255);
            for i in whole..side.min(empty.max(0.0) as usize + 1) {
                let x = i as f32 + 0.5 - from;
                let d = if x <= 0.0 && y <= 0.0 { -1.0 } else { outside(x.max(0.0), y.max(0.0), r, n) };
                cover[j * side + i] = ((0.5 - d).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            }
        }
        Bend { side, cover }
    }
}

thread_local! {
    /// The bends drawn lately: a page has four or five kinds of them, and draws them in every frame.
    static BENDS: RefCell<Vec<((u32, u32), Rc<Bend>)>> = const { RefCell::new(Vec::new()) };
}
fn bend(r: f32, n: f32) -> Rc<Bend> {
    let key = ((r * 16.0).round() as u32, (n * 256.0).round() as u32);
    BENDS.with(|b| {
        let mut b = b.borrow_mut();
        if let Some(at) = b.iter().position(|(k, _)| *k == key) {
            let hit = b.remove(at);
            let out = hit.1.clone();
            b.push(hit);
            return out;
        }
        if b.len() >= 24 {
            b.remove(0);
        }
        let new = Rc::new(Bend::new(r, n));
        b.push((key, new.clone()));
        new
    })
}

/// The columns of row `y` of a box `r` that are inside it whole, and the coverage of the pixels before and after them:
/// for pictures that are cut to a corner. None outside its rows.
pub struct Cut {
    bend: Rc<Bend>,
    r: Rect,
}
impl Cut {
    pub fn new(r: Rect, corner: f32, n: f32) -> Cut {
        let most = r.width().min(r.height()) as f32 / 2.0;
        Cut { bend: bend((corner * stretch(n)).min(most), n), r }
    }
    /// How much of pixel (x, y) is inside, 0 to 255.
    pub fn at(&self, x: i32, y: i32) -> u8 {
        if !self.r.contains(x, y) {
            return 0;
        }
        let s = self.bend.side as i32;
        let far = |v: i32, a: i32, b: i32| (s - 1 - (v - a)).max(s - (b - v));
        let (i, j) = (far(x, self.r.x0, self.r.x1), far(y, self.r.y0, self.r.y1));
        if i < 0 || j < 0 {
            return 255;
        }
        self.bend.cover[j as usize * self.bend.side + i as usize]
    }
    /// The columns of row `y` that need no asking: all of each is inside.
    pub fn whole(&self, y: i32) -> (i32, i32) {
        if y < self.r.y0 || y >= self.r.y1 {
            return (self.r.x0, self.r.x0);
        }
        let s = self.bend.side as i32;
        let j = (s - 1 - (y - self.r.y0)).max(s - (self.r.y1 - y));
        if j < 0 {
            return (self.r.x0, self.r.x1);
        }
        let row = &self.bend.cover[j as usize * self.bend.side..(j as usize + 1) * self.bend.side];
        let inside = row.iter().take_while(|&&a| a == 255).count() as i32;
        let a = self.r.x0 + s - inside;
        let b = self.r.x1 - s + inside;
        (a, b.max(a))
    }
}

impl Canvas {
    /// A box whose corners bend softly and look as round as `corner` (device pixels).
    pub fn soft_rect(&mut self, r: Rect, corner: f32, c: Color) {
        self.soft_rect_in(r, corner, CURVE, c)
    }

    pub fn soft_rect_in(&mut self, r: Rect, corner: f32, n: f32, c: Color) {
        if !r.touches(self.clip()) || r.is_empty() {
            return;
        }
        let most = r.width().min(r.height()) as f32 / 2.0;
        let b = bend((corner * stretch(n)).min(most), n);
        let s = b.side as i32;
        let mut line = vec![0u8; 2 * b.side];
        let mid = Rect::new(r.x0, r.y0 + s, r.x1, r.y1 - s);
        self.fill_over(mid, c);
        for j in 0..s {
            let row = &b.cover[j as usize * b.side..(j as usize + 1) * b.side];
            for (i, &a) in row.iter().enumerate() {
                line[b.side - 1 - i] = a;
                line[b.side + i] = a;
            }
            let overlap = (2 * s - r.width()).max(0) as usize;
            for y in [r.y0 + s - 1 - j, r.y1 - s + j] {
                self.blend_row(r.x0, y, &line[..b.side], c);
                self.fill_over(Rect::new(r.x0 + s, y, r.x1 - s, y + 1), c);
                self.blend_row(r.x1 - s + overlap as i32, y, &line[b.side + overlap..], c);
                if r.y1 - s + j == r.y0 + s - 1 - j {
                    break;
                }
            }
        }
    }

    /// Filled with the colour's own opacity (0 and 255 both mean all of it, as for text).
    fn fill_over(&mut self, r: Rect, c: Color) {
        match c >> 24 {
            0 | 254 | 255 => self.fill(r, crate::canvas::whole(c)),
            a => {
                for y in r.y0.max(self.clip().y0)..r.y1.min(self.clip().y1) {
                    self.blend_span8(y, r.x0, r.x1, c, a as u8);
                }
            }
        }
    }
}

#[cfg(test)]
mod asked;
#[cfg(test)]
mod tests {
    use super::*;

    /// The lower right bend as points, its box `inset` inside one of 400.
    fn points(corner: f32, n: f32, inset: f32) -> Vec<(f32, f32)> {
        let (r, e) = (corner * stretch(n), 400.0 - inset);
        let mut p: Vec<(f32, f32)> = (0..200).map(|i| (e, e - r - 100.0 + i as f32 / 2.0)).collect();
        p.extend((0..=2000).map(|i| (i as f32 / 2000.0 * std::f32::consts::FRAC_PI_2).sin_cos()).map(|(s, c)| (e - r + r * c.max(0.0).powf(2.0 / n), e - r + r * s.powf(2.0 / n))));
        p.extend((0..200).map(|i| (e - r - i as f32 / 2.0, e)));
        p
    }
    fn gap(outer: f32, inner: f32, gap: f32, n: f32) -> (f32, f32) {
        let o = points(outer, CURVE, 0.0);
        let d = points(inner, n, gap).iter().map(|a| o.iter().map(|b| (a.0 - b.0).hypot(a.1 - b.1)).fold(f32::MAX, f32::min)).collect::<Vec<_>>();
        (d.iter().copied().fold(f32::MAX, f32::min), d.iter().copied().fold(0.0, f32::max))
    }

    /// The owner: "it has not uniform paddings to the left, to the bottom left and right."
    #[test]
    fn the_gap_between_nested_corners_is_even_along_the_whole_bend() {
        for (outer, inner, g, n, most) in [(39.0, 31.0, 8.0, CURVE, 0.2), (31.0, 23.0, 8.0, CURVE, 0.2), (39.0, 27.0, 12.0, KEY_CURVE, 0.75), (41.0, 27.0, 14.0, CURVE, 0.3), (33.0, 19.0, 14.0, 2.0, 0.6), (37.0, 23.0, 14.0, 2.0, 0.6)] {
            let (lo, hi) = gap(outer, inner, g, n);
            assert!(g - lo <= most && hi - g <= 0.05 + most, "{outer} round {inner} with {g} between: {lo} to {hi}");
        }
        // what it was: a sheet of 49 round keys of 26 to 30, 12 between
        let (lo, hi) = gap(62.0 / stretch(CURVE), 34.0 / stretch(2.38), 12.0, 2.38);
        assert!(hi - lo > 3.0, "{lo} to {hi}");
    }

    #[test]
    fn a_soft_box_is_the_same_on_all_sides_and_whole_inside() {
        let mut cv = Canvas::new(300, 260);
        cv.fill(cv.bounds(), 0xffffffff);
        cv.soft_rect(Rect::new(20, 30, 281, 231), 46.0, 0xff000000);
        for y in 0..201 {
            for x in 0..261 {
                let p = |x: i32, y: i32| cv.get(20 + x, 30 + y) & 255;
                assert_eq!(p(x, y), p(260 - x, y), "{x},{y}");
                assert_eq!(p(x, y), p(x, 200 - y), "{x},{y}");
            }
        }
        assert_eq!((cv.get(150, 30) & 255, cv.get(20, 130) & 255, cv.get(150, 29) & 255), (0, 0, 255));
        assert!(cv.get(20, 30) & 255 == 255, "the corner itself is empty");
        // as round as a circle of 46 at 45 degrees
        let cut = (0..60).find(|&i| cv.get(20 + i, 30 + i) & 255 < 128).unwrap() as f32;
        assert!((cut - 46.0 * (1.0 - 0.5f32.sqrt())).abs() < 1.0, "{cut}");
    }

    #[test]
    fn a_cut_agrees_with_the_box_it_cuts() {
        let r = Rect::new(7, 9, 128, 160);
        let mut cv = Canvas::new(140, 170);
        cv.fill(cv.bounds(), 0xff000000);
        cv.soft_rect(r, 24.0, 0xffffffff);
        let cut = Cut::new(r, 24.0, CURVE);
        for y in 0..170 {
            let (a, b) = cut.whole(y);
            for x in 0..140 {
                let (want, got) = (cv.get(x, y) & 255, cut.at(x, y) as u32);
                assert!(want.abs_diff(got) <= 2, "{x},{y}: {want} and {got}");
                assert!(!(a..b).contains(&x) || got == 255, "{x},{y}");
            }
        }
    }
}
