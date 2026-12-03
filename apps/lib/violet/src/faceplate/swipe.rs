//! One trailing delete action, shared by Notes and Recorder.
use super::{
    bounds, icon, plate,
    spring::Motion,
    tokens::{layout, size, spring},
    SCALE,
};
use crate::{Canvas, Rect};
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct SwipeRow {
    row: Option<(usize, Rect)>,
    origin: (i32, i32),
    offset: Motion,
    expansion: Motion,
    start: f32,
    dragging: bool,
    full: bool,
    deleting: Option<Instant>,
    sample: Option<(Instant, i32)>,
    speed: f32,
}

impl SwipeRow {
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    pub fn animating(&self) -> bool {
        self.offset.moving() || self.expansion.moving() || self.deleting.is_some()
    }
    pub fn committed(&self) -> Option<usize> {
        self.deleting.and(self.row.map(|(id, _)| id))
    }
    pub fn advance(&mut self) -> Option<usize> {
        let now = Instant::now();
        self.offset.advance(now, &spring::SNAP, 0.05);
        self.expansion.advance(now, &spring::MOVE, 0.002);
        if self
            .deleting
            .is_some_and(|at| at.elapsed() >= Duration::from_millis(480))
        {
            let id = self.committed();
            self.clear();
            return id;
        }
        None
    }
    /// The row has left (or come back under the finger); `feel`: a commit as it leaves, a
    /// tick as it comes back (swipe.js `setFull`).
    fn set_full(&mut self, full: bool, feel: bool) {
        if self.full != full {
            self.full = full;
            if feel {
                super::feel::haptic(if full { "commit" } else { "tick" });
            }
            self.expansion
                .to(if full { 1. } else { 0. }, self.expansion.velocity);
        }
    }
    fn rest(rect: Rect) -> f32 {
        (rect.height() as f32 / SCALE).min(size::CONTROL_LG) + layout::SEAM
    }
    pub fn begin(&mut self, target: Option<(usize, Rect)>, x: i32, y: i32) {
        if self.deleting.is_some() {
            return;
        }
        if target.map(|(id, _)| id) != self.row.map(|(id, _)| id) {
            self.clear();
        }
        self.row = target;
        self.origin = (x, y);
        self.start = self.offset.value;
        self.offset.set(self.start);
        self.dragging = false;
        self.sample = Some((Instant::now(), x));
        self.speed = 0.;
    }
    pub fn follow(&mut self, x: i32, y: i32) -> bool {
        if self.deleting.is_some() {
            return true;
        }
        let Some((_, r)) = self.row else { return false };
        let dx = (x - self.origin.0) as f32 / SCALE;
        let dy = (y - self.origin.1) as f32 / SCALE;
        if !self.dragging {
            if dy.abs() > 8. && dy.abs() >= dx.abs() {
                self.clear();
                return false;
            }
            if dx.abs() < 8. || dy.abs() >= dx.abs() {
                return false;
            }
            self.dragging = true;
        }
        let now = Instant::now();
        if let Some((at, px)) = self.sample {
            if x != px {
                self.speed =
                    (x - px) as f32 / (SCALE * now.duration_since(at).as_secs_f32().max(0.001));
                self.sample = Some((now, x));
            }
        }
        let width = r.width() as f32 / SCALE;
        let raw = self.start + dx;
        self.offset.set(if raw > 0. {
            raw * width * 0.2 / (width + 0.2 * raw)
        } else {
            raw
        });
        self.set_full(
            dx.abs() > 8.
                && -raw > Self::rest(r)
                && (-raw > width - 30. || (x - r.x0) as f32 / SCALE < width * 0.2),
            true,
        );
        true
    }
    /// Returns true when this gesture owns the release.
    pub fn release(&mut self, x: i32, y: i32) -> bool {
        if self.deleting.is_some() {
            return true;
        }
        let Some((_, r)) = self.row else { return false };
        if self.dragging {
            if self.full {
                // let go far enough: the row is deleted (swipe.js `remove`)
                super::feel::haptic("commit");
                self.deleting = Some(Instant::now());
            } else {
                let recent = self
                    .sample
                    .is_some_and(|(at, _)| at.elapsed() <= Duration::from_millis(85));
                let v = if recent { self.speed } else { 0. };
                let rest = Self::rest(r);
                let open = if v.abs() > 40. {
                    v < 0.
                } else {
                    -self.offset.value > rest / 2.
                };
                self.offset.to(
                    if open && -self.offset.value > 8. {
                        -rest
                    } else {
                        0.
                    },
                    v,
                );
            }
            self.dragging = false;
            return true;
        }
        if self.offset.value < 0. && r.contains(x, y) {
            if x > r.x1 + ((self.offset.value + layout::SEAM) * SCALE) as i32 {
                self.set_full(true, false);
                super::feel::haptic("commit");
                self.deleting = Some(Instant::now());
            } else {
                self.set_full(false, false);
                self.offset.to(0., 0.);
            }
            return true;
        }
        self.clear();
        false
    }
    pub fn draw(&self, cv: &mut Canvas) {
        let Some((_, rect)) = self.row else { return };
        let clip = cv.clip().intersect(cv.bounds());
        let r = rect.intersect(clip);
        if r.is_empty() {
            return;
        }
        let raw = self.offset.value * SCALE;
        let expansion = self.expansion.value;
        let offset =
            (raw + (-rect.width() as f32 - layout::SEAM * SCALE - raw) * expansion).round() as i32;
        let distance = offset.unsigned_abs().min(r.width() as u32) as usize;
        if distance == 0 {
            return;
        }
        let width = r.width() as usize;
        for y in r.y0..r.y1 {
            let start = y as usize * cv.w + r.x0 as usize;
            let line = &mut cv.px[start..start + width];
            if offset < 0 {
                line.copy_within(distance.., 0);
                line[width - distance..].fill(super::g().chassis);
            } else {
                line.copy_within(..width - distance, distance);
                line[..distance].fill(super::g().chassis);
            }
        }
        if offset >= 0 {
            return;
        }
        let cut = (r.x1 + offset + (layout::SEAM * SCALE) as i32).clamp(r.x0, r.x1);
        let action = Rect::new(cut, r.y0, r.x1, r.y1);
        plate(cv, action, super::g().fault);
        let span = action.width() as f32 / SCALE;
        if span >= 24. {
            let mid = (span - 24.) / 2.;
            let left = cut as f32 / SCALE + mid + (mid.min(24.) - mid) * expansion;
            let top = (rect.y0 + rect.y1) as f32 / (2. * SCALE) - 12.;
            cv.set_clip(clip.intersect(bounds(left, top, 24., 24.)));
            icon(cv, "trash", left, top, 24., super::g().on_fault);
            cv.set_clip(clip);
        }
        if let Some(at) = self.deleting {
            let t = ((at.elapsed().as_secs_f32() - 0.18) / 0.30).clamp(0., 1.);
            let removed = ((r.height() + (layout::SEAM * SCALE) as i32) as f32
                * (1. - (1. - t).powi(3)))
            .round() as i32;
            for y in r.y0..clip.y1 {
                let dest = y as usize * cv.w + r.x0 as usize;
                let from = dest + removed as usize * cv.w;
                if y + removed < clip.y1 {
                    cv.px.copy_within(from..from + width, dest);
                } else {
                    cv.px[dest..dest + width].fill(super::g().chassis);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faceplate::feel;

    /// swipe.js: crossing the full-swipe line the row leaves with a commit and comes back
    /// under the finger with a tick; let go while it has left, it is deleted with a commit.
    #[test]
    fn a_row_swiped_far_enough_commits_and_back_ticks() {
        feel::record(true);
        let row = Rect::new(24, 400, 696, 532);
        let mut s = SwipeRow::default();
        s.begin(Some((0, row)), 680, 460);
        let mut felt = Vec::new();
        for x in (100..=680).rev().step_by(40) {
            s.follow(x, 460);
            felt.extend(feel::take());
        }
        assert_eq!(felt, ["commit"], "the row leaves");
        s.follow(600, 460);
        assert_eq!(feel::take(), ["tick"], "and comes back under the finger");
        s.follow(60, 460);
        feel::take();
        assert!(s.release(60, 460));
        assert_eq!(feel::take(), ["commit"], "let go: deleted");
        assert!(s.committed() == Some(0));
        feel::record(false);
    }
}
