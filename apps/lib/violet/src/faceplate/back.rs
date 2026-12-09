//! The swipe back from the left edge, as iOS's interactive pop (faceplate os/pane.js ›
//! backStats; the numbers in `interactions::swipe_back`, measured on the iOS 27 simulator and
//! read out of UIKitCore: -[_UINavigationInteractiveTransitionBase
//! popGesture:withRemainingDuration:shouldPopWithVelocity:] and _updateStatistics).
//!
//! The owner (9 Dec): "swiping towards right at the left edge is not responsive enough, you have
//! to move your thumb a long way for it to not snap back". It was a 20 px strip, and a page let
//! go left only if where it was plus 0.099 s of its speed passed half the width. iOS starts in a
//! strip a tenth of the width wide (36 on 360), looks 0.35 s ahead (3.5 times as far) and counts
//! the finger's acceleration, leaves past 187.5 px (half the width at most), and throws a quick
//! flick 4.25 times as fast.
use super::interactions::swipe_back as sb;
use super::spring::Tracker;

/// The strip at the left edge a swipe back starts in, logical px (36 on 360).
pub fn edge() -> f32 {
    sb::EDGE * super::parts::W
}

/// Let go: whether the page leaves, and the speed it goes with (the tracker's units a second).
/// `share` is where the page's left edge is, as a share of the width; `width` is the width in
/// the tracker's units (logical or device px, whichever the app fed it).
///
/// It leaves when share + V·T + ½·A·T² passes min(187.5 / width, 0.5) (in logical px), V and A
/// the means of the last three samples' speed and acceleration in widths a second, each
/// sample's acceleration within `JERK` of the one before; with fewer than three samples, when
/// it is going right at all (or already past the line). Let go while it is still a flick (its mean speed never under 1.5
/// widths a second since it got going), it goes 4.25 times as fast as the finger.
pub fn release(trail: &Tracker, share: f32, width: f32) -> (bool, f32) {
    let w = width.max(1.0);
    let mut vs = [0.0f32; 3];
    let mut accs = [0.0f32; 3];
    let (mut n, mut a, mut last): (usize, f32, Option<(u64, f32)>) = (0, 0.0, None);
    for (t, _, v) in trail.history() {
        let v = v / w;
        if let Some((pt, pv)) = last {
            let dt = t.saturating_sub(pt) as f32 / 1e6;
            let mut na = if dt > 0.0 { (v - pv) / dt } else { a };
            if (na - a).abs() > sb::JERK {
                na = a + sb::JERK * (na - a).signum();
            }
            a = na;
        }
        vs[n % 3] = v;
        accs[n % 3] = a;
        n += 1;
        last = Some((t, v));
    }
    let k = n.min(3).max(1) as f32;
    let (v_mean, a_mean) = (vs.iter().sum::<f32>() / k, accs.iter().sum::<f32>() / k);
    let line = (sb::LEAVE / super::parts::W).min(0.5);
    let leaves = if n < sb::SAMPLES as usize {
        // (too few samples to judge its speed: going right at all, as iOS, or already past the line)
        v_mean > 0.0 || share > line
    } else {
        let t = sb::AHEAD;
        share + v_mean * t + 0.5 * a_mean * t * t > line
    };
    let speed = last.map_or(trail.velocity().0, |(_, v)| v * w);
    let flick = trail.slowest().is_some_and(|s| s >= sb::FLICK_BELOW * w);
    (leaves, speed * if flick { sb::FLICK_BOOST } else { 1.0 })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A finger from 0 at `speed` (widths a second) to `to` (a share of 360) or just past it, a
    /// sample every 8 ms (the Moto's touch), then `then` samples of (dt ms, speed widths/s).
    fn swipe(speed: f32, to: f32, then: &[(u64, f32)]) -> (Tracker, f32) {
        let w = super::super::parts::W;
        let mut t = Tracker::default();
        let (mut us, mut x) = (0u64, 0.0f32);
        t.start(us, x, 400.0);
        while x < to * w {
            us += 8_000;
            x += speed * w * 0.008; // (whole steps: a last short one would be the finger slowing down)
            t.add(us, x, 400.0);
        }
        for &(ms, v) in then {
            us += ms * 1000;
            x += v * w * ms as f32 / 1000.0;
            t.add(us, x, 400.0);
        }
        (t, x / w)
    }

    #[test]
    fn the_edge_strip_is_a_tenth_of_the_width() {
        assert_eq!(edge(), 36.0);
    }

    #[test]
    fn held_short_of_half_it_comes_back_past_half_it_leaves() {
        // (iOS: held at 0.44 it came back, at 0.53 it left; on 360 the line is half the width)
        let creep = [(16, 0.05); 6];
        let (t, at) = swipe(1.5, 0.45, &creep);
        assert!(!release(&t, at, 360.0).0, "at {at}");
        let (t, at) = swipe(1.5, 0.53, &creep);
        assert!(release(&t, at, 360.0).0, "at {at}");
    }

    #[test]
    fn a_short_quick_swipe_leaves_where_the_old_rule_snapped_back() {
        // (iOS: from 0.13 at 373 pt/s (0.93 widths/s) it came back; at 503 (1.25) it left;
        // from 0.31 at 296 (0.74) it left. The old rule needed 0.5 − 0.099·v: all three came back)
        let (t, at) = swipe(0.93, 0.13, &[]);
        assert!(!release(&t, at, 360.0).0);
        let (t, at) = swipe(1.25, 0.13, &[]);
        assert!(release(&t, at, 360.0).0);
        let (t, at) = swipe(0.74, 0.31, &[]);
        assert!(release(&t, at, 360.0).0);
    }

    #[test]
    fn turned_back_it_comes_back_even_past_half() {
        let (t, at) = swipe(1.7, 0.64, &[(8, -0.84), (8, -0.84), (8, -0.84), (8, -0.84), (8, -0.84), (8, -0.84)]);
        assert!(at > 0.5);
        assert!(!release(&t, at, 360.0).0);
    }

    #[test]
    fn a_flick_leaves_four_and_a_quarter_times_as_fast() {
        let (t, at) = swipe(2.5, 0.2, &[]);
        let (leaves, speed) = release(&t, at, 360.0);
        assert!(leaves);
        assert!((speed - 2.5 * 360.0 * 4.25).abs() < 0.05 * speed, "speed {speed}");
        // slower than 1.5 widths a second it is not a flick: it goes at the finger's speed
        let (t, at) = swipe(1.25, 0.2, &[]);
        let (_, speed) = release(&t, at, 360.0);
        assert!((speed - 1.25 * 360.0).abs() < 0.05 * 1.25 * 360.0, "speed {speed}");
    }

    #[test]
    fn in_device_px_it_decides_the_same() {
        let w = super::super::parts::W * 2.0;
        let mut t = Tracker::default();
        let (mut us, mut x) = (0u64, 0.0f32);
        t.start(us, x, 800.0);
        while x < 0.31 * w {
            us += 8_000;
            x += 0.74 * w * 0.008;
            t.add(us, x, 800.0);
        }
        assert!(release(&t, x / w, w).0);
    }
}
