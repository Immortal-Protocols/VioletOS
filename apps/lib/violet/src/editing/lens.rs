//! Magnify the painted field, including the live caret, selection and handles.
//! The glass and the point under it have different constraints at screen edges.

use crate::{canvas::mix_w, faceplate::SCALE, Canvas, Color, Rect};
use std::cell::RefCell;

// Approximate settled geometry in points, measured in UITextView and Safari
// on an iPhone 17 simulator. The outline breathes slightly during a drag.
const WIDTH: f32 = 120.;
const HEIGHT: f32 = 84.;
const ZOOM: f32 = 1.24;
const LIFT: f32 = 75.;

#[derive(Default)]
pub(super) struct Glass {
    // Snapshot only the sampled patch. A growing or collapsing lens can cover
    // its own source, and a shadow drawn first would feed into the next row.
    patch: RefCell<Vec<Color>>,
}

struct Placement {
    x: f32,
    y: f32,
    radius: f32,
    straight: f32,
    source_x: f32,
    source_y: f32,
    zoom: f32,
}

impl Placement {
    fn new(focus: (f32, f32), follow_y: f32, progress: f32, width: f32) -> Self {
        let (x, y) = focus;
        let inset = (WIDTH * 0.5 + 6.).min(width * 0.5);
        let centre = x.clamp(inset, width - inset);
        let raised = (follow_y - LIFT).max(crate::faceplate::parts::TOP + 1. + HEIGHT * 0.5);
        // The opening grows out of the actual contact. Only the housing is
        // inset. At rest the insertion bar and its image share one x coordinate.
        let scale = 0.16 + 0.84 * progress;
        Self {
            x: (x + (centre - x) * scale) * SCALE,
            y: (y + (raised - y) * progress) * SCALE,
            radius: HEIGHT * 0.5 * scale * SCALE,
            straight: (WIDTH - HEIGHT) * 0.5 * scale * SCALE,
            source_x: (x + (centre - x) / ZOOM) * SCALE,
            source_y: y * SCALE,
            zoom: ZOOM * scale,
        }
    }
}

impl Glass {
    pub(super) fn draw(
        &self,
        cv: &mut Canvas,
        focus: (f32, f32),
        follow_y: f32,
        progress: f32,
        viewport: Option<(f32, f32)>,
    ) {
        let k = progress.clamp(0., 1.);
        if k < 0.01 || cv.clip().is_empty() {
            return;
        }
        let g = Placement::new(focus, follow_y, k, cv.w as f32 / SCALE);
        let half = g.straight + g.radius;
        let blur = 11. * SCALE;
        let bounds = Rect::new(
            (g.x - half - blur).floor() as i32,
            (g.y - g.radius - blur).floor() as i32,
            (g.x + half + blur).ceil() as i32,
            (g.y + g.radius + blur * 1.5).ceil() as i32,
        )
        .intersect(cv.clip());
        if bounds.is_empty() {
            return;
        }

        let sw = (WIDTH * SCALE / ZOOM).ceil() as i32 / 2 + 4;
        let sh = (HEIGHT * SCALE / ZOOM).ceil() as i32 / 2 + 4;
        let left = g.source_x.floor() as i32 - sw;
        let top = g.source_y.floor() as i32 - sh;
        let stride = (2 * sw) as usize;
        let mut pixels = self.patch.borrow_mut();
        pixels.resize(stride * (2 * sh) as usize, 0);
        // Leave room for both handles on the first and last visible lines.
        // Extend the editor background into the rim, keeping headers out.
        let last = cv.h as i32 - 1;
        let (lo, hi) = viewport.map_or((0, last), |(t, b)| {
            (((t - 6.) * SCALE) as i32, ((b + 6.) * SCALE) as i32)
        });
        let lo = lo.clamp(0, last);
        let hi = hi.clamp(lo, last);
        for (row, dest) in pixels.chunks_exact_mut(stride).enumerate() {
            let sy = (top + row as i32).clamp(lo, hi);
            let i = sy as usize * cv.w;
            if left >= 0 && left + 2 * sw <= cv.w as i32 {
                let a = i + left as usize;
                dest.copy_from_slice(&cv.px[a..a + stride]);
            } else {
                for (pos, pixel) in dest.iter_mut().enumerate() {
                    *pixel = cv.get((left + pos as i32).clamp(0, cv.w as i32 - 1), sy);
                }
            }
        }

        let inv = g.zoom.recip();
        let sx = g.source_x - left as f32 - 0.5;
        let sy = g.source_y - top as f32 - 0.5;
        for y in bounds.y0..bounds.y1 {
            let dy = y as f32 + 0.5 - g.y;
            let shadow_y = dy - 4. * SCALE;
            for x in bounds.x0..bounds.x1 {
                let dx = x as f32 + 0.5 - g.x;
                let cap = (dx.abs() - g.straight).max(0.);
                let d = (cap * cap + dy * dy).sqrt() - g.radius;
                if d > 0.5 {
                    let outside = (cap * cap + shadow_y * shadow_y).sqrt() - g.radius;
                    let fade = (1. - outside / blur).clamp(0., 1.);
                    cv.blend(x, y, 0xff000000, 0.085 * k * fade * fade);
                    continue;
                }
                // Bend just the last few pixels into the rim. Keep the text
                // and insertion point in the middle free of distortion.
                let rim = (1. + d / (5. * SCALE)).clamp(0., 1.);
                let bend = 1. - 0.042 * rim * rim * rim;
                let u = (sx + dx * inv * bend).clamp(0., (2 * sw - 2) as f32);
                let v = (sy + dy * inv * bend).clamp(0., (2 * sh - 2) as f32);
                let ix = u as usize;
                let iy = v as usize;
                let a = ((u - ix as f32) * 256.) as u32;
                let b = ((v - iy as f32) * 256.) as u32;
                let p = iy * stride + ix;
                let q = p + stride;
                let near = mix_w(pixels[p], pixels[p + 1], a);
                let far = mix_w(pixels[q], pixels[q + 1], a);
                let mut color = mix_w(near, far, b);
                let line = (1.5 + d).clamp(0., 1.);
                if rim > 0. {
                    color = crate::mix(color, 0xff000000, rim * 0.035 + line * 0.14);
                }
                cv.blend(x, y, color, k * (0.5 - d).min(1.));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faceplate::bounds;

    #[test]
    fn insertion_bar_is_above_the_same_column_even_when_the_glass_stops_at_an_edge() {
        let glass = Glass::default();
        for x in [24., 60., 180., 302., 334.] {
            let mut cv = Canvas::new(720, 1600);
            cv.fill(cv.bounds(), 0xffffffff);
            cv.fill(bounds(x - 1., 148., 2., 20.), 0xff000000);
            glass.draw(&mut cv, (x, 158.), 158., 1., None);
            let marker = (x * SCALE) as i32;
            assert_eq!(cv.get(marker, 166), 0xff000000);
            assert_eq!(cv.get(marker - 6, 166), 0xffffffff);
            assert_eq!(cv.get(marker + 6, 166), 0xffffffff);
            assert_eq!(cv.get(marker, 316), 0xff000000);
        }
    }

    #[test]
    fn samples_the_surrounding_lines_and_respects_the_dirty_rectangle() {
        let mut cv = Canvas::new(720, 1600);
        cv.fill(cv.bounds(), 0xffffffff);
        cv.fill(bounds(156., 175., 48., 10.), 0xff776655);
        cv.fill(bounds(156., 215., 48., 10.), 0xff334455);
        cv.set_clip(Rect::new(345, 150, 390, 350));
        Glass::default().draw(&mut cv, (180., 200.), 200., 1., None);
        assert_eq!(cv.get(360, 200), 0xff776655);
        assert_eq!(cv.get(360, 300), 0xff334455);
        assert_eq!(cv.get(338, 200), 0xffffffff);
    }

    #[test]
    fn note_header_is_kept_out_of_the_first_line() {
        let mut cv = Canvas::new(720, 1600);
        cv.fill(cv.bounds(), 0xffffffff);
        cv.fill(bounds(0., 100., 360., 16.), 0xffaa0000);
        cv.fill(bounds(179., 128., 2., 20.), 0xff000000);
        Glass::default().draw(&mut cv, (180., 138.), 138., 1., Some((128., 560.)));
        assert_eq!(cv.get(360, 98), 0xffffffff);
        assert_eq!(cv.get(360, 158), 0xff000000);
    }

    #[test]
    fn the_first_three_lines_move_the_lens_instead_of_sharing_one_height() {
        let top = |y| Placement::new((150., y), y, 1., 360.).y / SCALE;
        assert_eq!([top(138.), top(158.), top(178.)], [79., 83., 103.]);
        let mut cv = Canvas::new(720, 1600);
        let glass = Glass::default();
        for k in [0.02, 0.5, 1., 0.42, 0.13] {
            for x in [0., 360.] {
                glass.draw(&mut cv, (x, 22.), 22., k, None);
            }
        }
    }
}
