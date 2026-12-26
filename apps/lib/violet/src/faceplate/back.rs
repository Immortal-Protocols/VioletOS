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

fn threshold() -> f32 {
    (sb::LEAVE / super::parts::W).min(0.5)
}

/// Feel the distance threshold while dragging, in logical or device pixels.
/// Only the finger calls this. A throw or a spring passing the line stays quiet.
pub fn detent(previous: f32, next: f32, width: f32) {
    let line = threshold() * width;
    if (previous > line) != (next > line) {
        super::feel::haptic(if next > line { "press" } else { "tick" });
    }
}

/// Finish a drag that used `detent`. A short flick can pop the page on speed
/// alone. Give it the usual release tick, without repeating a distance detent.
pub fn finish(trail: &Tracker, share: f32, width: f32) -> (bool, f32) {
    let result = release(trail, share, width);
    if result.0 && share <= threshold() {
        super::feel::haptic("tick");
    }
    result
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
    let line = threshold();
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

/// How many device columns iOS's shadow left of the page takes (9 logical px).
pub const SHADOW_COLUMNS: usize = (sb::shadow::WIDTH * super::SCALE) as usize;

/// The shadow's alpha column by column, outer side first (a straight line from `FROM` to `TO`
/// against the page), in 1/65536: worked out once, when the system is built.
const SHADOW_RAMP: [u32; SHADOW_COLUMNS] = {
    let mut r = [0u32; SHADOW_COLUMNS];
    let mut i = 0;
    while i < SHADOW_COLUMNS {
        let a = sb::shadow::FROM + (sb::shadow::TO - sb::shadow::FROM) * (i as f32 + 0.5) / SHADOW_COLUMNS as f32;
        r[i] = (a * 65536.0) as u32;
        i += 1;
    }
    r
};

/// What iOS lays over the page under one from the right (9 Dec, faceplate os/pane.js and
/// interactions.swipeBack): black at `DIM` × the share still covered, and the shadow left of
/// the page's edge at the share uncovered. Both are straight lines in where the page is. One
/// pass over the uncovered part, a multiply a pixel (a factor in 1/256 for the dimming and one
/// a column for the shadow's band), fused into the copy where the apps copy the page under.
#[derive(Clone, Copy, Debug)]
pub struct Shade {
    /// the dimming's factor (256: none) and the factor of each of the shadow's columns
    body: u32,
    edge: [u32; SHADOW_COLUMNS],
}

impl Shade {
    /// The page's left edge at `split` device px on a screen `w` wide.
    pub fn new(split: usize, w: usize) -> Self {
        let share = (split as f32 / w.max(1) as f32).clamp(0.0, 1.0);
        let keep = 1.0 - sb::DIM * (1.0 - share);
        let body = (256.0 * keep).round() as u32;
        let mut edge = [0u32; SHADOW_COLUMNS];
        let op = (share * 65536.0) as u32;
        for (e, a) in edge.iter_mut().zip(SHADOW_RAMP) {
            // (1 − share·alpha) of what the dimming left, in 1/256
            *e = (body * (65536 - ((op as u64 * a as u64) >> 16) as u32)) >> 16;
        }
        Shade { body, edge }
    }

    /// Nothing to do: the page covers the screen (no part uncovered), or it has gone.
    pub fn none(&self) -> bool {
        self.body >= 256 && self.edge.iter().all(|&e| e >= 256)
    }

    /// The uncovered part of one row (columns 0 to the page's edge), shaded where it stands.
    pub fn row(&self, under: &mut [u32]) {
        let n = under.len();
        let s = n.min(SHADOW_COLUMNS);
        let (body, edge) = under.split_at_mut(n - s);
        if self.body < 256 {
            for p in body {
                *p = mul(*p, self.body);
            }
        }
        for (p, &f) in edge.iter_mut().zip(&self.edge[SHADOW_COLUMNS - s..]) {
            *p = mul(*p, f);
        }
    }

    /// Copy the uncovered part of one row from the page under (`src`) to the screen (`dst`),
    /// shaded on the way: the one pass the copy already was.
    pub fn copy(&self, dst: &mut [u32], src: &[u32]) {
        let n = dst.len().min(src.len());
        let s = n.min(SHADOW_COLUMNS);
        if self.body < 256 {
            for (d, &p) in dst[..n - s].iter_mut().zip(&src[..n - s]) {
                *d = mul(p, self.body);
            }
        } else {
            dst[..n - s].copy_from_slice(&src[..n - s]);
        }
        for ((d, &p), &f) in dst[n - s..n].iter_mut().zip(&src[n - s..n]).zip(&self.edge[SHADOW_COLUMNS - s..]) {
            *d = mul(p, f);
        }
    }
}

/// A pixel's colour times f / 256 (f at most 256), its alpha kept: two multiplies.
#[inline(always)]
fn mul(p: u32, f: u32) -> u32 {
    let rb = (((p & 0x00ff_00ff) * f) >> 8) & 0x00ff_00ff;
    let g = (((p & 0x0000_ff00) * f) >> 8) & 0x0000_ff00;
    (p & 0xff00_0000) | rb | g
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
    fn crossing_the_back_line_snaps_once_and_retreat_ticks() {
        use super::super::feel;
        feel::record(true);
        for width in [360.0, 720.0] {
            let half = width / 2.0;
            detent(0.0, half, width);
            assert!(feel::take().is_empty());
            detent(half, half + 1.0, width);
            assert_eq!(feel::take(), ["press"]);
            detent(half + 1.0, width, width);
            assert!(feel::take().is_empty());
            detent(width, half, width);
            assert_eq!(feel::take(), ["tick"]);
        }
        feel::record(false);
    }

    #[test]
    fn only_a_short_successful_flick_needs_a_release_tick() {
        use super::super::feel;
        feel::record(true);
        for (speed, share, leaves, tick) in [(0.93, 0.13, false, false), (1.25, 0.13, true, true), (1.5, 0.6, true, false)] {
            let (trail, at) = swipe(speed, share, &[]);
            assert_eq!(finish(&trail, at, 360.0).0, leaves);
            assert_eq!(feel::take(), if tick { &["tick"][..] } else { &[] });
        }
        feel::record(false);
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
    #[test]
    fn the_page_under_is_dimmed_in_a_straight_line_and_the_shadow_rides_at_the_edge() {
        let w = 720;
        let white = 0xffff_ffffu32;
        // the page covering everything: nothing to do; gone: nothing either but the shadow
        assert!(Shade::new(0, w).body == 230 || Shade::new(0, w).body == 231);
        let half = Shade::new(360, w);
        // half uncovered: black at 0.05 over the page under it (256 · 0.95 = 243)
        assert_eq!(half.body, 243);
        let mut row = vec![white; 360];
        half.row(&mut row);
        assert_eq!(row[0] & 0xff, (255 * 243) >> 8);
        // the band: 18 columns against the page, darker towards it, at half its alpha
        assert_eq!(SHADOW_COLUMNS, 18);
        let band: Vec<u32> = row[360 - 18..].iter().map(|p| p & 0xff).collect();
        assert!(band.windows(2).all(|p| p[0] >= p[1]), "{band:?}");
        let inner = 255.0 * 0.95 * (1.0 - 0.5 * 0.071);
        assert!(((band[17] as f32) - inner).abs() <= 1.5, "{} {inner}", band[17]);
        assert_eq!(row[0] >> 24, 0xff, "its alpha is kept");
        // the fused copy does the same
        let src = vec![white; 360];
        let mut dst = vec![0u32; 360];
        half.copy(&mut dst, &src);
        assert_eq!(dst, row);
        // the page all but gone: no dimming, the whole band
        let gone = Shade::new(719, w);
        assert_eq!(gone.body, 256);
        assert!(!gone.none());
    }

    /// The cost of the shading on the host: a full screen composed (the page under copied and
    /// shaded, the page over it copied) against the plain copy it was.
    /// `cargo test --release -p violet -- --ignored shading_cost --nocapture`
    #[test]
    #[ignore]
    fn shading_cost() {
        let (w, h) = (720usize, 1600usize);
        let under: Vec<u32> = (0..w * h).map(|i| 0xff00_0000 | (i as u32).wrapping_mul(2654435761) >> 8).collect();
        let page = under.clone();
        let mut out = vec![0u32; w * h];
        let frames = 200;
        for (name, shaded) in [("plain copy", false), ("copy and shade", true)] {
            let t = std::time::Instant::now();
            for k in 0..frames {
                let split = 40 + (k * 3) % 640;
                let shift = ((w - split) as f32 * 0.3).round() as usize;
                let shade = Shade::new(split, w);
                for y in 0..h {
                    let row = y * w;
                    if shaded {
                        shade.copy(&mut out[row..row + split], &under[row + shift..row + shift + split]);
                    } else {
                        out[row..row + split].copy_from_slice(&under[row + shift..row + shift + split]);
                    }
                    out[row + split..row + w].copy_from_slice(&page[row..row + w - split]);
                }
            }
            let ms = t.elapsed().as_secs_f64() * 1000.0 / frames as f64;
            println!("{name}: {ms:.3} ms a frame (720 x 1600, the page anywhere)");
            std::hint::black_box(&out);
        }
    }
}
