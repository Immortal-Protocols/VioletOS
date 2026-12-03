//! One trailing delete action, shared by Notes and Recorder.
use super::{
    bounds, icon, plate,
    spring::{ease, Motion, Tracker},
    tokens::{layout, size, spring},
    SCALE,
};
use crate::{mix, Canvas, Rect};
use std::time::{Duration, Instant};

/// The drag starts after this many logical px (swipe.js `drag(.., { slop: 8 })`).
const SLOP: f32 = 8.;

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
    /// the finger's samples since the touch-down, by the touch's own times (gesture.js Tracker)
    trail: Tracker,
    /// a row that was open and is closing on `snap` while another is touched or the list
    /// scrolls (swipe.js `close()`): its place, where it is and its box
    closing: Option<(usize, Rect, Motion, Motion)>,
}

impl SwipeRow {
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    /// Close an open row on its spring (swipe.js `close()`), as a scroll or another touch
    /// does; `clear` drops it at once.
    pub fn close(&mut self) {
        if self.deleting.is_none() {
            self.let_go(0.);
        }
    }
    /// A row is under a finger, open, on its way or being deleted: what it shows may change
    /// with any touch or frame (a screen that draws only what moved draws its row then).
    pub fn engaged(&self) -> bool {
        self.dragging || self.animating() || self.offset.value != 0. || self.expansion.value != 0.
    }
    pub fn animating(&self) -> bool {
        self.offset.moving() || self.expansion.moving() || self.deleting.is_some() || self.closing.is_some()
    }
    pub fn committed(&self) -> Option<usize> {
        self.deleting.and(self.row.map(|(id, _)| id))
    }
    pub fn advance(&mut self) -> Option<usize> {
        let now = crate::frame::time();
        self.offset.advance(now, &spring::SNAP, 0.05);
        self.expansion.advance(now, &spring::MOVE, 0.002);
        if let Some((_, _, offset, expansion)) = self.closing.as_mut() {
            offset.advance(now, &spring::SNAP, 0.05);
            expansion.advance(now, &spring::MOVE, 0.002);
            if !offset.moving() && !expansion.moving() {
                self.closing = None;
            }
        }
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
    /// Let the touched row go: if it is open it closes on `snap` from where it is, with the
    /// speed it has (swipe.js `close(v)`), in its own slot, while a new touch begins.
    fn let_go(&mut self, velocity: f32) {
        if let Some((id, rect)) = self.row.take() {
            let (mut offset, mut expansion) = (self.offset, self.expansion);
            if offset.value != 0. || offset.moving() || expansion.value != 0. {
                offset.to(0., velocity);
                expansion.to(0., expansion.velocity);
                self.closing = Some((id, rect, offset, expansion));
            }
        }
        let (closing, trail) = (self.closing.take(), self.trail);
        self.clear();
        self.closing = closing;
        self.trail = trail;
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
    /// A finger comes down at (x, y) device px, at `t_us` (the touch's own time,
    /// `scroll::stamp`), on `target` (or on no row).
    pub fn begin(&mut self, target: Option<(usize, Rect)>, x: i32, y: i32, t_us: u64) {
        if self.deleting.is_some() {
            return;
        }
        let id = target.map(|(id, _)| id);
        if id != self.row.map(|(id, _)| id) {
            // another row (or none): an open one closes on its spring, never in one frame
            self.let_go(0.);
            // the row that is closing, touched again, is caught where it is
            if let Some((cid, _, offset, expansion)) = self.closing {
                if Some(cid) == id {
                    self.offset = offset;
                    self.expansion = expansion;
                    self.expansion.set(self.expansion.value);
                    self.closing = None;
                }
            }
        }
        self.row = target;
        self.origin = (x, y);
        self.start = self.offset.value;
        self.offset.set(self.start);
        self.dragging = false;
        self.trail.start(t_us, x as f32 / SCALE, y as f32 / SCALE);
    }
    pub fn follow(&mut self, x: i32, y: i32, t_us: u64) -> bool {
        if self.deleting.is_some() {
            return true;
        }
        let Some((_, r)) = self.row else { return false };
        self.trail.add(t_us, x as f32 / SCALE, y as f32 / SCALE);
        let dx = (x - self.origin.0) as f32 / SCALE;
        let dy = (y - self.origin.1) as f32 / SCALE;
        if !self.dragging {
            if dy.abs() > SLOP && dy.abs() >= dx.abs() {
                // the list scrolls: an open row closes on its spring
                self.let_go(0.);
                return false;
            }
            if dx.abs() < SLOP || dy.abs() >= dx.abs() {
                return false;
            }
            self.dragging = true;
            // the slop is taken out, so the row does not jump when the drag is recognised
            // (gesture.js drag: ox = sign · min(slop, |dx|))
            self.origin.0 += (dx.signum() * SLOP.min(dx.abs()) * SCALE).round() as i32;
        }
        let dx = (x - self.origin.0) as f32 / SCALE;
        let width = r.width() as f32 / SCALE;
        let raw = self.start + dx;
        self.offset.set(if raw > 0. {
            raw * width * 0.2 / (width + 0.2 * raw)
        } else {
            raw
        });
        self.set_full(
            dx.abs() > SLOP
                && -raw > Self::rest(r)
                && (-raw > width - 30. || (x - r.x0) as f32 / SCALE < width * 0.2),
            true,
        );
        true
    }
    /// Returns true when this gesture owns the release.
    pub fn release(&mut self, x: i32, y: i32, t_us: u64) -> bool {
        if self.deleting.is_some() {
            return true;
        }
        let Some((_, r)) = self.row else { return false };
        if self.dragging {
            self.trail.add(t_us, x as f32 / SCALE, y as f32 / SCALE);
            if self.full {
                // let go far enough: the row is deleted (swipe.js `remove`)
                super::feel::haptic("commit");
                self.deleting = Some(Instant::now());
            } else {
                let v = self.trail.velocity().0;
                let rest = Self::rest(r);
                let open = if v.abs() > 40. {
                    v < 0.
                } else {
                    -self.offset.value > rest / 2.
                };
                self.offset.to(
                    if open && -self.offset.value > SLOP {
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
        // a touch outside the open row: it closes on its spring (swipe.js window pointerdown)
        self.let_go(0.);
        false
    }
    pub fn draw(&self, cv: &mut Canvas) {
        if let Some((_, rect, offset, expansion)) = self.closing {
            Self::draw_row(cv, rect, offset.value, expansion.value, None);
        }
        if let Some((_, rect)) = self.row {
            Self::draw_row(cv, rect, self.offset.value, self.expansion.value, self.deleting);
        }
    }
    fn draw_row(cv: &mut Canvas, rect: Rect, offset: f32, expansion: f32, deleting: Option<Instant>) {
        let clip = cv.clip().intersect(cv.bounds());
        let r = rect.intersect(clip);
        if r.is_empty() {
            return;
        }
        let raw = offset * SCALE;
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
        // deleting: the row closes up over 300 ms after 180 on the design's (0.2, 0, 0, 1) and
        // its box fades by the same curve (swipe.js: height and opacity to 0 together)
        let closed = deleting.map(|at| ease((at.elapsed().as_secs_f32() - 0.18) / 0.30));
        let gone = closed.unwrap_or(0.);
        let chassis = super::g().chassis;
        let cut = (r.x1 + offset + (layout::SEAM * SCALE) as i32).clamp(r.x0, r.x1);
        let action = Rect::new(cut, r.y0, r.x1, r.y1);
        plate(cv, action, mix(super::g().fault, chassis, gone));
        let span = action.width() as f32 / SCALE;
        if span >= 24. {
            let mid = (span - 24.) / 2.;
            let left = cut as f32 / SCALE + mid + (mid.min(24.) - mid) * expansion;
            let top = (rect.y0 + rect.y1) as f32 / (2. * SCALE) - 12.;
            cv.set_clip(clip.intersect(bounds(left, top, 24., 24.)));
            icon(cv, "trash", left, top, 24., mix(super::g().on_fault, chassis, gone));
            cv.set_clip(clip);
        }
        if let Some(t) = closed {
            let removed = ((r.height() + (layout::SEAM * SCALE) as i32) as f32 * t).round() as i32;
            for y in r.y0..clip.y1 {
                let dest = y as usize * cv.w + r.x0 as usize;
                let from = dest + removed as usize * cv.w;
                if y + removed < clip.y1 {
                    cv.px.copy_within(from..from + width, dest);
                } else {
                    cv.px[dest..dest + width].fill(chassis);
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
        s.begin(Some((0, row)), 680, 460, 1_000);
        let mut felt = Vec::new();
        let mut t = 1_000;
        for x in (100..=680).rev().step_by(40) {
            t += 8_000;
            s.follow(x, 460, t);
            felt.extend(feel::take());
        }
        assert_eq!(felt, ["commit"], "the row leaves");
        s.follow(600, 460, t + 8_000);
        assert_eq!(feel::take(), ["tick"], "and comes back under the finger");
        s.follow(60, 460, t + 16_000);
        feel::take();
        assert!(s.release(60, 460, t + 24_000));
        assert_eq!(feel::take(), ["commit"], "let go: deleted");
        assert!(s.committed() == Some(0));
        feel::record(false);
    }

    /// The row follows from where the drag is recognised: the slop does not show as a jump.
    #[test]
    fn the_drag_starts_without_the_slop_as_a_jump() {
        let row = Rect::new(24, 400, 696, 532);
        let mut s = SwipeRow::default();
        s.begin(Some((0, row)), 600, 460, 0);
        // 7 logical px: nothing moves yet
        assert!(!s.follow(600 - (7. * SCALE) as i32, 460, 8_000));
        assert_eq!(s.offset.value, 0.);
        // 12 px: the drag is recognised and the row is 4 px along, not 12
        assert!(s.follow(600 - (12. * SCALE) as i32, 460, 16_000));
        assert!((s.offset.value + 4.).abs() < 0.6, "{}", s.offset.value);
        // and from then on one to one
        assert!(s.follow(600 - (40. * SCALE) as i32, 460, 24_000));
        assert!((s.offset.value + 32.).abs() < 0.6, "{}", s.offset.value);
    }

    /// An open row touched elsewhere, or a list scroll starting on it, closes on `snap`,
    /// not in one frame; touched again while it closes it is caught where it is.
    #[test]
    fn an_open_row_closes_on_its_spring() {
        let a = Rect::new(24, 400, 696, 532);
        let b = Rect::new(24, 540, 696, 672);
        let mut s = SwipeRow::default();
        s.begin(Some((0, a)), 600, 460, 0);
        s.follow(500, 460, 16_000);
        s.follow(400, 460, 32_000);
        s.release(400, 460, 140_000);
        s.offset.set(-72.);
        // another row is touched: the first is still open this frame, closing
        s.begin(Some((1, b)), 600, 600, 200_000);
        let (id, _, offset, _) = s.closing.expect("the open row closes in its own slot");
        assert_eq!(id, 0);
        assert!(offset.value == -72. && offset.moving() && offset.target == 0.);
        assert!(s.animating());
        // touched again while it closes, it is caught where it is
        s.begin(Some((0, a)), 600, 460, 220_000);
        assert!(s.closing.is_none() && s.offset.value == -72. && !s.offset.moving());
        // a vertical start on it lets the list scroll and the row closes on its spring
        assert!(!s.follow(600, 460 + (20. * SCALE) as i32, 240_000));
        let (_, _, offset, _) = s.closing.expect("closing");
        assert!(offset.value == -72. && offset.target == 0.);
        // and a release outside it does the same
        let mut s = SwipeRow::default();
        s.begin(Some((0, a)), 600, 460, 0);
        s.offset.set(-72.);
        s.begin(None, 300, 1200, 10_000);
        assert!(!s.release(300, 1200, 20_000));
        assert!(s.closing.is_some());
    }

    /// Let go part way, the speed is the last 100 ms of the touch's own times.
    #[test]
    fn the_release_speed_is_read_over_the_window_by_the_touch_times() {
        let row = Rect::new(24, 400, 696, 532);
        let mut s = SwipeRow::default();
        s.begin(Some((0, row)), 600, 460, 0);
        let mut t = 0;
        let mut x = 600;
        for _ in 0..10 {
            t += 10_000;
            x -= 8;
            s.follow(x, 460, t);
        }
        // 8 device px each 10 ms = 400 logical px a second, leftward
        let (vx, _) = s.trail.velocity();
        assert!((vx + 8. / SCALE / 0.01).abs() < 1.0, "{vx}");
        s.release(x, 460, t + 10_000);
        assert!(s.offset.target < 0., "a leftward release opens it");
    }

    #[test]
    fn a_deleted_row_closes_on_the_designs_curve() {
        // (0.2, 0, 0, 1) is well ahead of 1 − (1 − t)³ early on
        assert!(ease(0.2) > 1. - 0.8f32.powi(3));
    }
}
