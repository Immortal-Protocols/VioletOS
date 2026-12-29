//! Clip opaque rasters before sampling. The camera, worker queue and
//! transition lifetimes remain independent of visibility decisions.
use super::{exposed, fade::Fades, map, Camera, Canvas, Layer, Rect};
use std::time::Instant;

pub(super) struct Layers<'a> {
    pub front: &'a Layer,
    pub previous: Option<&'a Layer>,
    pub overview: Option<&'a Layer>,
    pub fades: &'a Fades,
    pub land: violet::Color,
}

impl Layers<'_> {
    pub fn paint(&self, cv: &mut Canvas, cam: &Camera, now: Instant, weight: u32) {
        let clip = cv.clip();
        let visible = clip.intersect(map());
        let front = self.front.bounds(cam).intersect(visible);
        let old = self
            .previous
            .map_or(Rect::default(), |layer| layer.bounds(cam));

        // Outside the new grid the previous scale is always opaque.
        for strip in exposed(visible, front) {
            if strip.is_empty() {
                continue;
            }
            let sharp = old.intersect(strip);
            for gap in exposed(strip, sharp) {
                if gap.is_empty() {
                    continue;
                }
                cv.set_clip(gap);
                if let Some(wide) = self.overview {
                    for blank in exposed(gap, wide.bounds(cam).intersect(gap)) {
                        if !blank.is_empty() {
                            cv.fill(blank, self.land);
                        }
                    }
                    wide.paint(cv, cam, 256);
                } else {
                    cv.fill(gap, self.land);
                }
            }
            if let Some(layer) = self.previous.filter(|_| !sharp.is_empty()) {
                cv.set_clip(sharp);
                layer.paint(cv, cam, 256);
            }
        }

        // At full opacity only the exposed part of the new grid can
        // contribute. At any intermediate weight we need both samples.
        let overlap = front.intersect(old);
        if weight == 256 && !overlap.is_empty() {
            count!(SKIP_COVERED, 1);
            for strip in exposed(front, overlap) {
                if !strip.is_empty() {
                    cv.set_clip(strip);
                    self.front.paint(cv, cam, 256);
                }
            }
        } else if !front.is_empty() {
            cv.set_clip(front);
            self.front.paint(cv, cam, 256);
        }
        cv.set_clip(clip);
        self.fades.show(cv, cam, now, self.overview);
        if let Some(layer) = self.previous.filter(|_| weight > 0 && !overlap.is_empty()) {
            cv.set_clip(overlap);
            layer.paint(cv, cam, weight);
            cv.set_clip(clip);
        }
    }
}

#[test]
fn clipped_layers_match_full_overdraw_at_every_opacity() {
    use super::{corner, Tile};
    let cam = Camera {
        x: 0.,
        y: 0.,
        z: 0.5,
    };
    let (x, y) = corner(&cam, cam.z);
    let solid = |area: Rect, color| {
        let at = area.offset(x as i32, y as i32);
        let mut image = Canvas::new(at.width() as usize, at.height() as usize);
        image.px.fill(color);
        Layer {
            area: at,
            z: cam.z,
            tiles: vec![Tile { at, image }],
        }
    };
    let front = solid(Rect::new(8, 78, 40, 100), 0xff336699);
    let wide = solid(Rect::new(5, 76, 43, 110), 0xff882244);
    let mut cv = Canvas::new(48, 120);
    let clip = Rect::new(2, 74, 46, 114);
    cv.set_clip(clip);
    for area in [
        Rect::new(0, 72, 48, 120),
        Rect::new(21, 86, 45, 114),
        Rect::new(50, 72, 80, 90),
    ] {
        let old = solid(area, 0xff449922);
        let layers = Layers {
            front: &front,
            previous: Some(&old),
            overview: Some(&wide),
            fades: &Fades::default(),
            land: 0xffccbbaa,
        };
        for w in 0..=256 {
            cv.px.fill(0);
            layers.paint(&mut cv, &cam, Instant::now(), w);
            assert_eq!(cv.clip(), clip);
            for y in 0..120 {
                for x in 0..48 {
                    let expected = if !clip.contains(x, y) {
                        0
                    } else if front.bounds(&cam).contains(x, y) {
                        violet::canvas::mix_w(
                            0xff336699,
                            0xff449922,
                            if area.contains(x, y) { w } else { 0 },
                        )
                    } else if area.contains(x, y) {
                        0xff449922
                    } else if wide.bounds(&cam).contains(x, y) {
                        0xff882244
                    } else {
                        layers.land
                    };
                    assert_eq!(
                        cv.px[y as usize * cv.w + x as usize],
                        expected,
                        "at {x},{y} weight {w}"
                    );
                }
            }
        }
    }
}
