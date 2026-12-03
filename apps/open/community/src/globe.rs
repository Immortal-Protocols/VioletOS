//! The Earth as dots (HANDOFF round 25, "Community"; `landDots`, `turn` and `draw` in
//! os/apps/community.js at a4d9ef6).
//!
//! The ball is a disc in the tone of a box. The land is 5,600 points spread evenly over the
//! ball (a spiral: point i at height 1 − (2i + 1) / N, turned 2.39996323 a step), kept where
//! they lie on land, each a dot of 0.55 to 1.3 by how squarely it faces you. Which points
//! are land was worked out once by tools/community_data.py (data/land.bits, from the design's
//! Natural Earth land); their places are computed here, once, from their numbers.
//!
//! A contributor with a place is a dot of 2.4 with a rim there. One at work now is 3.8 in the
//! accent, a ring goes out from them every two seconds (from 4 to 20, fading), and the land
//! within 17° of them is lit in the accent, strongest at the middle, breathing.
//!
//! These numbers stand in the handoff's prose and the reference's code only (they are not in
//! handoff/data/interactions.json), so they are written here, each once.
use std::f64::consts::{PI, TAU};
use std::sync::OnceLock;
use violet::faceplate::{self as fp, SCALE};
use violet::{mix, Canvas, Color, Rect};

/// How many points are spread over the ball, and how far each is turned from the last.
pub const POINTS: usize = 5600;
const STEP: f64 = 2.39996323;
/// The globe turns by itself this fast (rad a second) …
pub const SPIN: f32 = 0.05;
/// … and the finger tilts it at most this far either way (rad).
pub const TILT_MOST: f32 = 1.2;
/// How it stands when the application opens (`yaw`, `tilt` in the reference).
pub const YAW: f32 = -0.4;
pub const TILT: f32 = 0.32;
/// The ball's radius, as a share of the shorter side of its room.
const SHARE: f32 = 0.46;
/// A land dot: 0.55 at the rim, 1.3 facing you; drawn at 0.62 of the land's ink.
const LAND_LEAST: f32 = 0.55;
const LAND_MORE: f32 = 0.75;
const LAND_INK: f32 = 0.62;
/// Land within this (the cosine of 17°) of someone at work is lit.
const LIT: f32 = 0.955;
/// A contributor's dot, and one at work now; the rim round each; a chosen one is larger.
const DOT: f32 = 2.4;
const HOT: f32 = 3.8;
const RIM: f32 = 1.4;
const CHOSEN: f32 = 1.5;
/// The ring of one at work: from 4 to 20 every two seconds, 1.4 wide, fading from 0.8.
const RING_FROM: f32 = 4.0;
const RING_TO: f32 = 20.0;
const RING_EVERY: f32 = 2.0;
const RING_WIDTH: f32 = 1.4;
/// A touch finds the nearest dot within this.
pub const REACH: f32 = 26.0;

static LAND: &[u8; POINTS / 8] = include_bytes!("../data/land.bits");

/// A point on the ball from its latitude and longitude (radians): x east, y north, z toward
/// the meridian of Greenwich at the equator (`unit` of os/earth.js).
pub fn unit(lat: f64, lon: f64) -> [f32; 3] {
    let c = lat.cos();
    [(c * lon.sin()) as f32, lat.sin() as f32, (c * lon.cos()) as f32]
}

/// Point `i` of the spiral.
pub fn spiral(i: usize) -> [f32; 3] {
    let y = 1.0 - (2.0 * (i as f64 + 0.5)) / POINTS as f64;
    let lon = ((i as f64 * STEP) % TAU + TAU) % TAU - PI;
    unit(y.asin(), lon)
}

/// The points that lie on land, computed the first time they are asked for.
pub fn land() -> &'static [[f32; 3]] {
    static DOTS: OnceLock<Vec<[f32; 3]>> = OnceLock::new();
    DOTS.get_or_init(|| (0..POINTS).filter(|&i| LAND[i >> 3] >> (i & 7) & 1 == 1).map(spiral).collect())
}

/// How the ball is turned: about its axis (yaw), then toward you (tilt).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    pub yaw: f32,
    pub tilt: f32,
}

impl Default for Turn {
    fn default() -> Self {
        Self { yaw: YAW, tilt: TILT }
    }
}

impl Turn {
    /// The finger has moved (dx, dy) logical pixels from where it came down, on a ball of
    /// radius `r`, which then stood at `from`: it turns with the finger.
    pub fn dragged(from: Turn, dx: f32, dy: f32, r: f32) -> Turn {
        Turn { yaw: from.yaw - dx / r, tilt: (from.tilt + dy / r).clamp(-TILT_MOST, TILT_MOST) }
    }

    fn rotor(&self) -> (f32, f32, f32, f32) {
        (self.yaw.cos(), self.yaw.sin(), self.tilt.cos(), self.tilt.sin())
    }
}

#[inline]
fn turn(p: [f32; 3], (cy, sy, ct, st): (f32, f32, f32, f32)) -> [f32; 3] {
    let (x, z) = (p[0] * cy - p[2] * sy, p[0] * sy + p[2] * cy);
    [x, p[1] * ct - z * st, p[1] * st + z * ct]
}

/// The ball in its room (logical pixels): its middle and its radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ball {
    pub cx: f32,
    pub cy: f32,
    pub r: f32,
}

impl Ball {
    pub fn in_room(x: f32, y: f32, w: f32, h: f32) -> Ball {
        Ball { cx: x + w / 2.0, cy: y + h / 2.0, r: w.min(h) * SHARE }
    }
}

/// A contributor on the globe: where they work from, whether they are at work now, and their
/// number in the list (it sets when their ring goes out).
#[derive(Clone, Copy, Debug)]
pub struct Mark {
    pub at: [f32; 3],
    pub on: bool,
    pub id: usize,
}

/// Where a mark stands on the screen (logical px) and how squarely it faces you, or None
/// behind the ball.
#[inline]
fn place(ball: Ball, rot: (f32, f32, f32, f32), at: [f32; 3]) -> Option<(f32, f32, f32)> {
    let q = turn(at, rot);
    (q[2] > 0.05).then(|| (ball.cx + q[0] * ball.r, ball.cy - q[1] * ball.r, q[2]))
}

/// Where each mark stands on the screen now, or None behind the ball.
#[cfg(test)]
pub fn placed(ball: Ball, turn_now: Turn, marks: &[Mark]) -> Vec<Option<(f32, f32, f32)>> {
    let rot = turn_now.rotor();
    marks.iter().map(|m| place(ball, rot, m.at)).collect()
}

/// The mark nearest a touch at (x, y), within reach.
pub fn hit(ball: Ball, turn_now: Turn, marks: &[Mark], x: f32, y: f32) -> Option<usize> {
    let rot = turn_now.rotor();
    let mut best = None;
    let mut reach = REACH;
    for (i, m) in marks.iter().enumerate() {
        if let Some((mx, my, _)) = place(ball, rot, m.at) {
            let d = (mx - x).hypot(my - y);
            if d < reach {
                reach = d;
                best = Some(i);
            }
        }
    }
    best
}

/// How strongly a point of the land is lit by those at work (`hot`): 0 beyond 17°, 1 under them.
pub fn glow<'a>(p: [f32; 3], hot: impl IntoIterator<Item = &'a [f32; 3]>) -> f32 {
    let mut lit = 0.0f32;
    for a in hot {
        let d = p[0] * a[0] + p[1] * a[1] + p[2] * a[2];
        if d > LIT {
            lit = lit.max((d - LIT) / (1.0 - LIT));
        }
    }
    lit
}

/// A disc drawn at an opacity, its edge smoothed (device pixels).
fn disc(cv: &mut Canvas, cx: f32, cy: f32, r: f32, c: Color, alpha: f32) {
    if alpha >= 1.0 {
        cv.circle(cx, cy, r, c);
        return;
    }
    let area = Rect::new((cx - r - 1.0).floor() as i32, (cy - r - 1.0).floor() as i32, (cx + r + 1.0).ceil() as i32, (cy + r + 1.0).ceil() as i32).intersect(cv.clip());
    for y in area.y0..area.y1 {
        let dy = y as f32 + 0.5 - cy;
        for x in area.x0..area.x1 {
            let d = (x as f32 + 0.5 - cx).hypot(dy) - r;
            let cover = (0.5 - d).clamp(0.0, 1.0);
            if cover > 0.0 {
                cv.blend(x, y, c, cover * alpha);
            }
        }
    }
}

/// A ring drawn at an opacity (device pixels).
fn ring(cv: &mut Canvas, cx: f32, cy: f32, r: f32, width: f32, c: Color, alpha: f32) {
    let e = r + width / 2.0 + 1.0;
    let area = Rect::new((cx - e).floor() as i32, (cy - e).floor() as i32, (cx + e).ceil() as i32, (cy + e).ceil() as i32).intersect(cv.clip());
    let inner = (r - width / 2.0 - 1.0).max(0.0);
    for y in area.y0..area.y1 {
        let dy = y as f32 + 0.5 - cy;
        for x in area.x0..area.x1 {
            let dist = (x as f32 + 0.5 - cx).hypot(dy);
            if dist < inner {
                continue;
            }
            let cover = (0.5 - ((dist - r).abs() - width / 2.0)).clamp(0.0, 1.0);
            if cover > 0.0 {
                cv.blend(x, y, c, cover * alpha);
            }
        }
    }
}

/// Draw the globe (its ball in logical px) at `t` seconds: the ball, the land, the
/// people. `chosen` is the mark that was touched.
pub fn draw(cv: &mut Canvas, ball: Ball, turn_now: Turn, marks: &[Mark], chosen: Option<usize>, t: f32) {
    let bx = fp::b();
    let (sea, ink, dot, accent) = (bx.key, mix(bx.key, bx.ink_2, LAND_INK), bx.ink_1, bx.accent);
    let (cx, cy, r) = (ball.cx * SCALE, ball.cy * SCALE, ball.r * SCALE);
    cv.circle(cx, cy, r, sea);
    let rot = turn_now.rotor();
    // nothing is gathered for a frame: those at work are read from the marks as they are
    let hot = || marks.iter().filter(|m| m.on).map(|m| &m.at);
    let any_hot = marks.iter().any(|m| m.on);
    for &p in land() {
        let q = turn(p, rot);
        if q[2] <= 0.02 {
            continue;
        }
        let (x, y) = (cx + q[0] * r, cy - q[1] * r);
        let lit = if any_hot { glow(p, hot()) } else { 0.0 };
        if lit > 0.04 {
            // the land round someone at work: in the accent, larger, and breathing
            let size = (0.7 + 0.9 * q[2]) * (1.0 + 0.5 * lit + 0.12 * (t * 2.4 + q[0] * 9.0).sin());
            cv.circle(x, y, size * SCALE, mix(sea, accent, 0.35 + 0.65 * lit));
        } else {
            // every dot a little smaller toward the rim, as a ball's are
            cv.circle(x, y, (LAND_LEAST + LAND_MORE * q[2]) * SCALE, ink);
        }
    }
    for (i, m) in marks.iter().enumerate() {
        let Some((x, y, z)) = place(ball, rot, m.at) else { continue };
        let big = if chosen == Some(i) { CHOSEN } else { 0.0 };
        let (x, y) = (x * SCALE, y * SCALE);
        if m.on {
            let u = ((t + m.id as f32 * 0.37).rem_euclid(RING_EVERY)) / RING_EVERY;
            ring(cv, x, y, (RING_FROM + u * (RING_TO - RING_FROM)) * SCALE, RING_WIDTH * SCALE, accent, (1.0 - u) * 0.8 * z);
        }
        let alpha = 0.35 + 0.65 * z;
        let size = if m.on { HOT } else { DOT } + big;
        disc(cv, x, y, (size + RIM) * SCALE, sea, alpha);
        disc(cv, x, y, size * SCALE, if m.on { accent } else { dot }, alpha);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_land_is_a_quarter_of_the_spiral_and_lies_where_the_continents_are() {
        let land = land();
        // tools/community_data.py keeps 1,600 of the 5,600 points (land is 29 % of the Earth)
        assert_eq!(land.len(), 1600);
        assert!(land.iter().all(|p| ((p[0] * p[0] + p[1] * p[1] + p[2] * p[2]) - 1.0).abs() < 1e-5));
        // near the middle of Africa there is land, in the middle of the Pacific none
        let near = |lat: f64, lon: f64| {
            let a = unit(lat.to_radians(), lon.to_radians());
            land.iter().any(|p| p[0] * a[0] + p[1] * a[1] + p[2] * a[2] > (4.0f32).to_radians().cos())
        };
        assert!(near(5.0, 20.0) && near(-15.0, -55.0) && near(55.0, 90.0));
        assert!(!near(0.0, -150.0) && !near(-40.0, -20.0));
    }

    #[test]
    fn the_spiral_runs_from_the_north_pole_to_the_south_evenly() {
        let (first, last) = (spiral(0), spiral(POINTS - 1));
        assert!(first[1] > 0.9998 && last[1] < -0.9998);
        // the middle point lies on the equator
        assert!(spiral(POINTS / 2)[1].abs() < 1e-3);
    }

    #[test]
    fn the_finger_turns_the_ball_and_the_tilt_is_held_within_its_bounds() {
        let from = Turn::default();
        let t = Turn::dragged(from, 33.0, 0.0, 165.0);
        assert!((t.yaw - (YAW - 0.2)).abs() < 1e-6 && t.tilt == TILT);
        assert_eq!(Turn::dragged(from, 0.0, 1000.0, 165.0).tilt, TILT_MOST);
        assert_eq!(Turn::dragged(from, 0.0, -1000.0, 165.0).tilt, -TILT_MOST);
    }

    #[test]
    fn a_point_faces_you_or_lies_behind_the_ball() {
        let ball = Ball::in_room(0.0, 186.0, 360.0, 449.0);
        assert_eq!(ball, Ball { cx: 180.0, cy: 410.5, r: 360.0 * SHARE });
        // turned by the yaw alone, the longitude −yaw stands in the middle
        let straight = Turn { yaw: YAW, tilt: 0.0 };
        let marks = [Mark { at: unit(0.0, YAW as f64), on: false, id: 0 }, Mark { at: unit(0.0, YAW as f64 + std::f64::consts::PI), on: false, id: 1 }];
        let at = placed(ball, straight, &marks);
        let (x, y, z) = at[0].unwrap();
        assert!((x - 180.0).abs() < 1e-3 && (y - 410.5).abs() < 1e-3 && (z - 1.0).abs() < 1e-5);
        assert!(at[1].is_none());
        // a touch finds the nearest within reach, and nothing further off
        assert_eq!(hit(ball, straight, &marks, 190.0, 420.0), Some(0));
        assert_eq!(hit(ball, straight, &marks, 180.0 + REACH + 1.0, 410.5), None);
    }

    #[test]
    fn the_land_round_someone_at_work_is_lit_strongest_at_the_middle() {
        let here = unit(52.52f64.to_radians(), 13.4f64.to_radians());
        assert_eq!(glow(here, &[here]), 1.0);
        let ten = unit(42.52f64.to_radians(), 13.4f64.to_radians());
        let lit = glow(ten, &[here]);
        assert!(lit > 0.0 && lit < 1.0);
        let thirty = unit(22.52f64.to_radians(), 13.4f64.to_radians());
        assert_eq!(glow(thirty, &[here]), 0.0);
        assert_eq!(glow(here, &[]), 0.0);
    }
}
