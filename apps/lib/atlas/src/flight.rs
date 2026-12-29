//! Programmatic moves across many screens. Camera samples are continuous,
//! but the source only needs the overview and the arrival view.
use super::camera::{Camera, HEIGHT, PEEK, WIDTH};
use std::time::Instant;

#[derive(Clone, Copy)]
pub struct Flight {
    from: Camera,
    pub end: Camera,
    overview: Camera,
    start: Instant,
    seconds: f64,
    last: Instant,
    waiting: f64,
}

fn ease(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Flight {
    pub fn new(from: Camera, end: Camera, start: Instant) -> Option<Self> {
        let dx = end.x - from.x;
        let dy = end.y - from.y;
        let screens = (dx.abs() / f64::from(WIDTH)).max(dy.abs() / f64::from(HEIGHT - PEEK));
        if screens * from.z.max(end.z) < 1.0 {
            return None;
        }
        let overview = Camera {
            x: from.x + dx / 2.,
            y: from.y + dy / 2.,
            // Leave room for markers and the tray at both ends.
            z: (0.76 / screens).min(from.z).min(end.z),
        };
        let octaves = (from.z / overview.z).log2() + (end.z / overview.z).log2();
        Some(Self {
            from,
            end,
            overview,
            start,
            last: start,
            waiting: 0.,
            seconds: (1.0 + 0.12 * octaves).min(2.),
        })
    }

    /// Enclose the widest viewport at both extrema. All intermediate centres
    /// lie on their segment and all other scales show less ground.
    pub fn corridor(&self) -> Camera {
        let dx = (self.end.x - self.from.x).abs() * self.overview.z;
        let dy = (self.end.y - self.from.y).abs() * self.overview.z;
        let margin = (dx / f64::from(WIDTH)).max(dy / f64::from(HEIGHT - PEEK));
        Camera {
            z: self.overview.z / (1.02 + margin),
            ..self.overview
        }
    }

    /// Keep input interruptible. Ease into the departure while preparing
    /// coverage, then resume without accumulating time debt. Missing data
    /// must never trap an offline user at the departure point.
    pub fn advance(
        &mut self,
        now: Instant,
        covered: bool,
        outruns: impl FnOnce(&Camera) -> bool,
    ) -> Option<Camera> {
        let dt = now.saturating_duration_since(self.last);
        self.last = now;
        let step = dt.min(std::time::Duration::from_millis(64));
        let elapsed = now.saturating_duration_since(self.start).saturating_sub(dt);
        let mut next = elapsed + step;
        if !covered && self.waiting < 2. && elapsed.as_secs_f64() < self.seconds * 0.1 {
            self.waiting += dt.as_secs_f64();
            let limit = std::time::Duration::from_secs_f64(self.seconds * 0.1);
            next = next.min(elapsed + (limit - elapsed) / 3);
        }
        // Preview the next pose before committing it. Spend at most a
        // quarter step on an exposed edge until the sharper grid arrives.
        if covered && self.sample(self.start + next).as_ref().is_some_and(outruns) {
            next = elapsed + step / 4;
        }
        self.start = now - next;
        self.sample(now)
    }

    fn progress(&self, now: Instant) -> f64 {
        now.saturating_duration_since(self.start).as_secs_f64() / self.seconds
    }

    pub fn sample(&self, now: Instant) -> Option<Camera> {
        let t = self.progress(now);
        if t >= 1. {
            return None;
        }
        // Move sideways only as the view opens, and slow down before
        // descending. At half time both endpoints fit in the viewport.
        let u = ease((t - 0.31) / 0.38);
        let z = self.overview.z
            * (self.from.z / self.overview.z).powf(1. - ease(t / 0.44))
            * (self.end.z / self.overview.z).powf(ease((t - 0.60) / 0.40));
        Some(Camera {
            x: self.from.x + (self.end.x - self.from.x) * u,
            y: self.from.y + (self.end.y - self.from.y) * u,
            z,
        })
    }

    pub fn raster(&self, now: Instant) -> Camera {
        // Prepare progressively wider grids from the departure vectors.
        // Never stretch the city-scale bitmap across a street-scale view.
        let t = self.progress(now);
        let ratio = self.from.z / self.overview.z;
        if t < 0.16 && ratio > 6. {
            Camera {
                z: (self.from.z * self.overview.z).sqrt(),
                ..self.from
            }
        } else if t < 0.28 && ratio > 12. {
            Camera {
                z: self.overview.z * 2.25,
                ..self.from
            }
        } else if t < 0.5 {
            self.overview
        } else {
            self.end
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn slow_grid_reduces_the_step_without_jumping_afterwards() {
        let start = Instant::now();
        let mut f = Flight::new(
            Camera {
                x: 3000.,
                y: 0.,
                z: 3.2,
            },
            Camera {
                x: 0.,
                y: 0.,
                z: 0.24,
            },
            start,
        )
        .unwrap();
        let original = f;
        let at = |ms| start + Duration::from_millis(ms);
        assert_eq!(f.advance(at(64), true, |_| true), original.sample(at(16)));
        assert_eq!(f.advance(at(80), true, |_| false), original.sample(at(32)));
    }

    #[test]
    fn slow_painter_cannot_skip_the_corridor_or_block_offline_forever() {
        let now = Instant::now();
        let end = Camera {
            x: 0.,
            y: 0.,
            z: 0.24,
        };
        for (x, y) in [(3000., 0.), (0., -4300.), (-3500., 2600.)] {
            let mut f = Flight::new(Camera { x, y, z: 3.2 }, end, now).unwrap();
            let [w, s, e, n] = f.corridor().bounds(0.);
            for i in 0..100 {
                let c = f
                    .sample(now + Duration::from_secs_f64(f.seconds * i as f64 / 100.))
                    .unwrap();
                let [a, b, c, d] = c.bounds(0.);
                assert!(w <= a && s <= b && e >= c && n >= d);
            }
            for i in 1..=15 {
                let c = f
                    .advance(now + Duration::from_millis(i * 100), false, |_| false)
                    .unwrap();
                assert!(c.z > 1.9);
            }
            let mut offline = f;
            assert!(
                f.advance(now + Duration::from_millis(2200), true, |_| false)
                    .unwrap()
                    .z
                    > 1.
            );
            assert!((16..80).any(|i| offline
                .advance(now + Duration::from_millis(i * 100), false, |_| false)
                .is_none()));
        }
    }

    #[test]
    fn overview_fits_both_points_before_arrival_on_each_axis() {
        let now = Instant::now();
        let end = Camera {
            x: 0.,
            y: 0.,
            z: 0.24,
        };
        for (x, y) in [(3000., 0.), (0., -4300.), (-3500., 2600.)] {
            let from = Camera { x, y, z: 3.2 };
            let f = Flight::new(from, end, now).unwrap();
            let at = |t| now + Duration::from_secs_f64(f.seconds * t);
            assert_eq!(f.sample(at(0.2)).unwrap().x, x);
            let wide = f.sample(at(0.5)).unwrap();
            for point in [from, end] {
                let (x, y) = wide.to_px(point.x, point.y);
                assert!(
                    x > 0.
                        && x < WIDTH
                        && y > super::super::camera::TOP
                        && y < super::super::camera::BOTTOM - PEEK
                );
            }
            assert_eq!(f.raster(at(0.6)), end);
            assert!(f.sample(at(0.8)).unwrap().z > wide.z);
            assert!(f.sample(at(1.01)).is_none());
        }
        assert!(Flight::new(Camera { x: 40., ..end }, end, now).is_none());
    }
}
