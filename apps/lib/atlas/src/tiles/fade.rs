//! Keep the previous raster in world coordinates. Both sides of the
//! transition follow the same camera, including during a fling or zoom.
use super::{exposed, map, Camera, Canvas, Layer, Tile};
use crate::FADE_TIME as LENGTH;
use std::time::Instant;

#[derive(Default)]
pub(super) struct Fades(Vec<Batch>);

struct Batch {
    start: Instant,
    old: Layer,
    new: Layer,
}

impl Fades {
    pub fn held_cells(&self) -> usize {
        self.0.iter().map(|batch| batch.old.tiles.len()).sum()
    }

    pub fn begin(
        &mut self,
        now: Instant,
        cam: &Camera,
        front: &Layer,
        next: &Layer,
        retired: &mut Vec<Tile>,
        overview: Option<&Layer>,
    ) {
        let visible = next.bounds(cam).intersect(map());
        if visible.is_empty() {
            return;
        }
        let mut old = Layer {
            z: front.z,
            area: front.area,
            tiles: Vec::new(),
        };
        let origin = super::corner(cam, front.z);
        for i in (0..retired.len()).rev() {
            let at = retired[i].at;
            if !super::project(at, origin, cam.z / front.z)
                .intersect(visible)
                .is_empty()
            {
                old.tiles.push(retired.swap_remove(i));
            }
        }
        let covered = front.bounds(cam).intersect(visible);
        if old.tiles.is_empty() && (covered == visible || overview.is_none()) {
            return;
        }
        self.0.push(Batch {
            start: now,
            old,
            new: Layer {
                z: next.z,
                area: next.area,
                tiles: Vec::new(),
            },
        });
    }

    pub fn advance(&mut self, now: Instant, mut recycle: impl FnMut(Vec<Tile>)) -> bool {
        let redraw = !self.0.is_empty();
        while self
            .0
            .first()
            .is_some_and(|b| now.saturating_duration_since(b.start) >= LENGTH)
        {
            let old = self.0.remove(0).old.tiles;
            if !old.is_empty() {
                recycle(old);
            }
        }
        redraw
    }

    pub fn show(&self, cv: &mut Canvas, camera: &Camera, now: Instant, overview: Option<&Layer>) {
        let clip = cv.clip();
        // Recreate what was visible before each replacement, newest first.
        for b in self.0.iter().rev() {
            let elapsed = now.saturating_duration_since(b.start);
            if elapsed >= LENGTH {
                continue;
            }
            let weight = 256 - (elapsed.as_micros() * 256 / LENGTH.as_micros()) as u32;
            let visible = b.new.bounds(camera).intersect(map()).intersect(clip);
            if visible.is_empty() {
                continue;
            }
            cv.set_clip(visible);
            b.old.paint(cv, camera, weight);
            if let Some(coarse) = overview {
                for strip in exposed(visible, b.old.bounds(camera).intersect(visible)) {
                    if !strip.is_empty() {
                        cv.set_clip(strip);
                        coarse.paint(cv, camera, weight);
                    }
                }
            }
        }
        cv.set_clip(clip);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{corner, project, Rect};
    use super::*;
    use std::time::Duration;

    fn layer(area: Rect, z: f64) -> Layer {
        Layer {
            area,
            z,
            tiles: Vec::new(),
        }
    }

    fn black(at: Rect) -> Tile {
        let mut image = Canvas::new(at.width() as usize, at.height() as usize);
        image.px.fill(0xff000000);
        Tile { at, image }
    }

    #[test]
    fn world_pixels_fade_across_pan_and_zoom() {
        let mut fades = Fades::default();
        let start = Instant::now();
        let cam = Camera {
            x: 0.,
            y: 0.,
            z: 0.5,
        };
        let area = Rect::new(-96, -32, 96, 32);
        let mut old = vec![
            black(Rect::new(-96, -32, -32, 32)),
            black(Rect::new(-32, -32, 32, 32)),
            black(Rect::new(32, -32, 96, 32)),
        ];
        fades.begin(
            start,
            &cam,
            &layer(area, 0.5),
            &layer(Rect::new(-192, -64, 192, 64), 1.),
            &mut old,
            None,
        );
        assert!(old.is_empty());
        let mut cv = Canvas::new(violet::device::W, violet::device::H);
        for step in 0..=8 {
            let at = start + Duration::from_millis(step * 15);
            let cam = Camera {
                x: step as f64 * 8.,
                z: 0.5 + step as f64 / 16.,
                ..cam
            };
            cv.px.fill(0xffffffff);
            fades.show(&mut cv, &cam, at, None);
            let dst = project(area, corner(&cam, 0.5), cam.z / 0.5);
            let row = dst.y0 as usize * cv.w;
            for x in dst.x0..dst.x1 {
                let pixel = cv.px[row + x as usize] as u8;
                assert!((pixel as i32 - (step * 255 / 8) as i32).abs() <= 1);
            }
            assert_eq!(cv.px[row + dst.x1 as usize], 0xffffffff);
        }
        let mut recycled = 0;
        assert!(fades.advance(start + LENGTH, |cells| recycled += cells.len()));
        assert_eq!(recycled, 3);
        assert!(!fades.advance(start + LENGTH, |_| panic!()));
    }

    #[test]
    fn incoming_strip_blends_from_overview_only_outside_the_old_grid() {
        let mut fades = Fades::default();
        let cam = Camera {
            x: 0.,
            y: 0.,
            z: 0.5,
        };
        let start = Instant::now();
        let area = Rect::new(-100, -100, 100, 100);
        let mut overview = layer(area, 0.25);
        overview.tiles.push(black(area));
        fades.begin(
            start,
            &cam,
            &layer(Rect::new(-100, -100, 0, 100), 0.5),
            &layer(area, 0.5),
            &mut Vec::new(),
            Some(&overview),
        );
        let mut cv = Canvas::new(violet::device::W, violet::device::H);
        cv.px.fill(0xffffffff);
        let mid = project(Rect::new(0, 0, 1, 1), corner(&cam, cam.z), 1.);
        let at = mid.y0 as usize * cv.w + mid.x0 as usize;
        fades.show(&mut cv, &cam, start + LENGTH / 2, Some(&overview));
        assert_eq!(cv.px[at - 1], 0xffffffff);
        assert_eq!(cv.px[at], 0xff808080);
        assert_eq!(cv.px[at + 100], 0xffffffff);
    }
}
