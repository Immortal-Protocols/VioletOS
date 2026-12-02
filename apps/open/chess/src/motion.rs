//! How the pieces and the points of Chess move, as functions of time (os/apps/chess.js;
//! HANDOFF 7, Chess). Nothing here draws or reads a clock, so all of it can be checked.
use violet::faceplate::{spring::ease, tokens::duration};
use violet::Color;

/// A move glides: this long, a little larger on the way.
pub const GLIDE_MS: f32 = 260.0;
pub const GLIDE_LIFT: f32 = 1.2;
/// A carried piece follows the finger at this size, this far above the touch, after the
/// finger has gone this far; set down or let go it settles in this time.
pub const CARRY_SCALE: f32 = 1.35;
pub const CARRY_LIFT: f32 = 14.0;
pub const CARRY_SLOP: f32 = 6.0;
pub const SETTLE_MS: f32 = 200.0;
/// A taken piece stays where it stood for a moment, then goes small and is gone.
pub const TAKEN_WAIT_MS: f32 = 110.0;
pub const TAKEN_MS: f32 = duration::BASE;
pub const TAKEN_SMALL: f32 = 0.3;
/// A point where the piece may go grows from nothing in this time, this much later for
/// each square of distance; under a carried piece it is this large.
pub const POP_MS: f32 = duration::QUICK;
pub const POP_STEP_MS: f32 = 22.0;
pub const POP_UNDER: f32 = 1.6;
/// The bar of the side to move lights in this time.
pub const TURN_MS: f32 = duration::BASE;

/// A CSS `cubic-bezier(x1, y1, x2, y2)` at the share `t` of its time.
fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let at = |s: f32, a: f32, b: f32| 3.0 * (1.0 - s) * (1.0 - s) * s * a + 3.0 * (1.0 - s) * s * s * b + s * s * s;
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if at(mid, x1, x2) < t {
            lo = mid
        } else {
            hi = mid
        }
    }
    at((lo + hi) / 2.0, y1, y2)
}

/// Two tones mixed as the reference's browser mixes them (`color-mix(in srgb, …)`): every
/// channel on its own, rounded to the nearest step. `share` is how much of `b`.
pub fn blend(a: Color, b: Color, share: f32) -> Color {
    let share = share.clamp(0.0, 1.0);
    let mut out = 0xff00_0000;
    for shift in [16, 8, 0] {
        let (x, y) = (((a >> shift) & 0xff) as f32, ((b >> shift) & 0xff) as f32);
        out |= ((x + (y - x) * share).round() as u32).min(255) << shift;
    }
    out
}

/// A piece on its way to its new square: (how much of the way is still to go, its size).
/// None once it has arrived.
pub fn glide(elapsed_ms: f32, lift: f32) -> Option<(f32, f32)> {
    if elapsed_ms >= GLIDE_MS {
        return None;
    }
    let p = ease(elapsed_ms.max(0.0) / GLIDE_MS);
    Some((1.0 - p, lift + (1.0 - lift) * p))
}

/// A carried piece set down or sent back: (how much of the way back is still to go, its
/// size from 1.35 to 1). None once it rests.
pub fn settle(elapsed_ms: f32) -> Option<(f32, f32)> {
    if elapsed_ms >= SETTLE_MS {
        return None;
    }
    let p = ease(elapsed_ms.max(0.0) / SETTLE_MS);
    Some((1.0 - p, CARRY_SCALE + (1.0 - CARRY_SCALE) * p))
}

/// A taken piece: (its size, how much of it is still seen). `waits` is false when the
/// piece that took it was carried there. None once it is gone.
pub fn taken(elapsed_ms: f32, waits: bool) -> Option<(f32, f32)> {
    let t = elapsed_ms - if waits { TAKEN_WAIT_MS } else { 0.0 };
    if t >= TAKEN_MS {
        return None;
    }
    if t <= 0.0 {
        return Some((1.0, 1.0));
    }
    let p = bezier(0.4, 0.0, 1.0, 1.0, t / TAKEN_MS);
    Some((1.0 + (TAKEN_SMALL - 1.0) * p, 1.0 - p))
}

/// The size of a point `far` squares from the piece, so long after the piece was touched:
/// the points open one after the other, the nearest first.
pub fn pop(elapsed_ms: f32, far: usize) -> f32 {
    let t = (elapsed_ms - far as f32 * POP_STEP_MS) / POP_MS;
    if t <= 0.0 { 0.0 } else { ease(t) }
}

/// How long the points of a piece take to open, the farthest `far` squares away.
pub fn pop_ms(far: usize) -> f32 {
    POP_MS + far as f32 * POP_STEP_MS
}

/// How far a bar has gone from one state to the other.
pub fn turn(elapsed_ms: f32) -> f32 {
    ease(elapsed_ms / TURN_MS)
}

/// How far apart two squares are, as a king counts.
pub fn far(a: usize, b: usize) -> usize {
    (a % 8).abs_diff(b % 8).max((a / 8).abs_diff(b / 8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_move_is_two_oranges_as_the_reference_mixes_them() {
        // handoff/screens/chess-played.png: key with 20 % and with 46 % accent
        let (key, accent) = (0xffF3F2ED, 0xffE0683A);
        assert_eq!(blend(key, accent, 0.20) & 0xffffff, 0xEFD6C9);
        assert_eq!(blend(key, accent, 0.46) & 0xffffff, 0xEAB39B);
        assert_eq!(blend(key, accent, 0.0), key);
        assert_eq!(blend(key, accent, 1.0), accent);
    }

    #[test]
    fn a_move_glides_in_260_ms_a_little_larger_on_the_way() {
        let (to_go, size) = glide(0.0, GLIDE_LIFT).unwrap();
        assert!((to_go - 1.0).abs() < 1e-3 && (size - 1.2).abs() < 1e-3);
        let (to_go, size) = glide(130.0, GLIDE_LIFT).unwrap();
        assert!(to_go < 0.2 && size > 1.0 && size < 1.05, "most of the way is done by half the time");
        assert_eq!(glide(260.0, GLIDE_LIFT), None);
        // the rook of a castling glides at its own size
        assert_eq!(glide(100.0, 1.0).unwrap().1, 1.0);
    }

    #[test]
    fn a_carried_piece_settles_from_its_size_in_200_ms() {
        assert!((settle(0.0).unwrap().1 - 1.35).abs() < 1e-3);
        assert!(settle(199.0).unwrap().1 < 1.01);
        assert_eq!(settle(200.0), None);
    }

    #[test]
    fn a_taken_piece_waits_then_goes_small_and_is_gone() {
        assert_eq!(taken(0.0, true), Some((1.0, 1.0)));
        assert_eq!(taken(110.0, true), Some((1.0, 1.0)));
        let (size, seen) = taken(220.0, true).unwrap();
        assert!(size < 1.0 && size > 0.3 && seen < 1.0 && seen > 0.0);
        assert_eq!(taken(330.0, true), None);
        // taken by a carried piece it does not wait
        assert!(taken(60.0, false).unwrap().1 < 1.0);
        assert_eq!(taken(220.0, false), None);
    }

    #[test]
    fn the_points_open_from_the_piece_outward() {
        // each grows in 140 ms, 22 ms later per square of distance
        assert_eq!(pop(0.0, 1), 0.0);
        assert_eq!(pop(21.0, 1), 0.0);
        assert!(pop(60.0, 1) > pop(60.0, 2));
        assert!((pop(162.0, 1) - 1.0).abs() < 1e-3);
        assert!(pop(162.0, 3) < 1.0);
        assert_eq!(pop_ms(7), 294.0);
        assert_eq!(far(52, 36), 2);
        assert_eq!(far(0, 63), 7);
        assert_eq!(far(60, 62), 2);
    }
}
