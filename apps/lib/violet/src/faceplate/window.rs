//! The soft edge of a window (Round 23: `fp-screen window`, its part `soft` in os/os.css,
//! `interactions.windowEdge`) is withdrawn (round 27, HANDOFF 0: "A window has no blurred
//! edge"). What scrolls in a window inside an application is cut by the window's round corners
//! (`parts::round_window`) and by nothing else; the one blur of the system is Home's, under the
//! status bar (`soft.rs`). `interactions::window_edge` is kept only as a record.
//!
//! What is left here answers the callers that still ask: how far the edge would have come in,
//! and a `soften` that leaves the window as it is drawn.
use super::interactions::window_edge as edge;
use crate::Canvas;

/// How far the withdrawn edge would have come in when the list has scrolled `scroll`
/// (logical px): 0 at the start, 1 once the list has scrolled 24. Nothing is drawn by it.
pub fn amount(scroll: f32) -> f32 {
    if scroll.is_finite() { (scroll / edge::APPEARS).clamp(0.0, 1.0) } else { 0.0 }
}

/// Round 27: nothing. A window is not softened at its top, however far its list has scrolled.
pub fn soften(_cv: &mut Canvas, _x: f32, _y: f32, _w: f32, _h: f32, _scroll: f32) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scrolled_window_is_left_as_it_is_drawn() {
        assert_eq!((amount(0.0), amount(12.0), amount(44.0), amount(f32::NAN)), (0.0, 0.5, 1.0, 0.0));
        let mut cv = Canvas::new(720, 200);
        for (k, p) in cv.px.iter_mut().enumerate() {
            *p = if (k % 720) / 20 % 2 == 0 { 0xffff_ffff } else { 0xff00_0000 };
        }
        let before: Vec<u32> = cv.px.to_vec();
        soften(&mut cv, 12.0, 20.0, 336.0, 60.0, 44.0);
        assert_eq!(&cv.px[..], &before[..]);
    }
}
