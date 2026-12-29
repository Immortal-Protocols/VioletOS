//! The Earth at night (HANDOFF round 27, "Community"; `landDots`, `SUN`, `draw` and `tick` in
//! os/apps/community.js at a445383).
//!
//! The ball is a disc in the strong tone, as wide as the boxes, like the grille of a
//! loudspeaker set into the casing; nothing is drawn beyond it. The land is dots in rows along
//! the parallels, 2.1° from row to row, the dots of a row 2.1° of a great circle apart, every
//! other row shifted by half (`grid`); which of them lie on land was worked out once by
//! tools/community_data.py (data/land.bits, from the design's Natural Earth land). A dot is as
//! large and as clear as its side of the ball is lit (light from the upper left): radius
//! 0.42 + 0.95 × lit, in three strengths by how lit it is, so the ball is round without a
//! gradient.
//!
//! A contributor with a place is a point of light (2.1, in the ball's print). One at work now
//! is 3.6 in the accent with a breathing glow of the accent round it, the land within about 13°
//! lit in the accent and fading with distance, and a ring that runs out every two seconds on
//! the exponential curve. When someone begins, their glow flares once. The chosen one has a
//! ring of 9.
//!
//! These numbers stand in the handoff's prose and the reference's code only (they are not in
//! handoff/data/interactions.json), so they are written here, each once.
use std::f64::consts::PI;
use std::sync::OnceLock;
use violet::faceplate::{self as fp, SCALE};
use violet::{Canvas, Color, Rect};

/// The grid of the land (degrees): rows from −88 to 88, this far apart, and the dots of a row
/// this far apart along it.
pub const STEP: f64 = 2.1;
const FIRST_ROW: f64 = -88.0;
/// How many points the grid has (tools/community_data.py says so when it writes the bits).
pub const GRID: usize = 9349;
/// The globe turns by itself this fast (rad a second) …
pub const SPIN: f32 = 0.05;
/// … let go, it keeps the hand's speed, at most this (rad a second), and falls back to its own
/// turning with this time constant (s);
pub const THROWN_MOST: f32 = 4.0;
pub const FALL_BACK: f32 = 0.7;
/// … and the finger tilts it at most this far either way (rad).
pub const TILT_MOST: f32 = 1.2;
/// How it stands when the application opens (`yaw`, `tilt` in the reference).
pub const YAW: f32 = -0.4;
pub const TILT: f32 = 0.32;
/// Where the light comes from, as the screen sees it (x right, y up, z toward you).
const SUN: [f32; 3] = [-0.5, 0.48, 0.72];
/// A land dot: radius 0.42 + 0.95 × lit; drawn at 0.92 above lit 0.72, 0.6 above 0.42, else 0.3.
const LAND_LEAST: f32 = 0.42;
const LAND_MORE: f32 = 0.95;
const BANDS: [(f32, f32); 3] = [(0.72, 0.92), (0.42, 0.6), (f32::NEG_INFINITY, 0.3)];
/// Land within this (the cosine of about 13°) of someone at work is lit in the accent.
const WARM: f32 = 0.972;
/// A contributor's point, and one at work now; the chosen one is this much larger and has a
/// ring of 9, 1.25 wide.
const DOT: f32 = 2.1;
const HOT: f32 = 3.6;
const CHOSEN: f32 = 1.2;
const CHOSEN_RING: f32 = 9.0;
const CHOSEN_WIDTH: f32 = 1.25;
/// The glow of one at work: 20 to 26 wide (breathing), 0.62 at the middle, 0.22 at 0.35 of the
/// way, nothing at its edge. A flare makes it 2.4 times as wide and 0.3 stronger, gone on the
/// exponential curve with this time constant (s): back in about a quarter of a second.
const GLOW: f32 = 20.0;
const GLOW_BREATH: f32 = 6.0;
const GLOW_MIDDLE: f32 = 0.62;
const GLOW_KNEE: (f32, f32) = (0.35, 0.22);
const FLARE_WIDER: f32 = 1.4;
const FLARE_STRONGER: f32 = 0.3;
pub const FLARE_TAU: f32 = 0.26;
/// The ring of one at work: every two seconds from 4 out to 26 on the exponential curve.
const RING_FROM: f32 = 4.0;
const RING_OUT: f32 = 22.0;
const RING_EVERY: f32 = 2.0;
/// A touch finds the nearest point within this.
pub const REACH: f32 = 26.0;

static LAND: &[u8; GRID.div_ceil(8)] = include_bytes!("../data/land.bits");

/// A point on the ball from its latitude and longitude (radians): x east, y north, z toward
/// the meridian of Greenwich at the equator (`unit` of os/earth.js).
pub fn unit(lat: f64, lon: f64) -> [f32; 3] {
    let c = lat.cos();
    [(c * lon.sin()) as f32, lat.sin() as f32, (c * lon.cos()) as f32]
}

/// The grid of `landDots`, row by row from the south (degrees: latitude, longitude). The
/// latitude is summed 2.1 at a time, as the reference does, so the rows fall where its do.
pub fn grid() -> Vec<(f64, f64)> {
    let rad = PI / 180.0;
    let mut out = Vec::with_capacity(GRID);
    let mut lat = FIRST_ROW;
    while lat <= -FIRST_ROW {
        let n = ((360.0 * (lat * rad).cos() / STEP + 0.5).floor() as i64).max(1);
        let shift = if ((lat / STEP + 0.5).floor() as i64) & 1 == 1 { 0.5 } else { 0.0 };
        out.extend((0..n).map(|i| (lat, -180.0 + ((i as f64 + shift) * 360.0) / n as f64)));
        lat += STEP;
    }
    out
}

/// The points of the grid that lie on land, computed the first time they are asked for.
pub fn land() -> &'static [[f32; 3]] {
    static DOTS: OnceLock<Vec<[f32; 3]>> = OnceLock::new();
    DOTS.get_or_init(|| {
        let rad = PI / 180.0;
        grid().into_iter().enumerate().filter(|&(i, _)| LAND[i >> 3] >> (i & 7) & 1 == 1).map(|(_, (lat, lon))| unit(lat * rad, lon * rad)).collect()
    })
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

/// The speed of the globe's own turning `dt` seconds on: it falls back from `speed` (a hand's)
/// to `SPIN` with the time constant `FALL_BACK`.
pub fn fall_back(speed: f32, dt: f32) -> f32 {
    speed + (SPIN - speed) * (1.0 - (-dt / FALL_BACK).exp())
}

#[inline]
fn turn(p: [f32; 3], (cy, sy, ct, st): (f32, f32, f32, f32)) -> [f32; 3] {
    let (x, z) = (p[0] * cy - p[2] * sy, p[0] * sy + p[2] * cy);
    [x, p[1] * ct - z * st, p[1] * st + z * ct]
}

/// How much light a point turned toward the screen as `q` has: its side toward the light,
/// dimmed toward the rim.
#[inline]
pub fn lit(q: [f32; 3]) -> f32 {
    static SUN_UNIT: OnceLock<[f32; 3]> = OnceLock::new();
    let s = SUN_UNIT.get_or_init(|| {
        let l = (SUN[0] * SUN[0] + SUN[1] * SUN[1] + SUN[2] * SUN[2]).sqrt();
        [SUN[0] / l, SUN[1] / l, SUN[2] / l]
    });
    (q[0] * s[0] + q[1] * s[1] + q[2] * s[2]).max(0.0) * (q[2] * 3.0).min(1.0)
}

/// Which of the three strengths a land dot lit `lit` is drawn at.
pub fn band(lit: f32) -> usize {
    BANDS.iter().position(|&(above, _)| lit > above).unwrap_or(BANDS.len() - 1)
}

/// The ball in its room (logical pixels): its middle and its radius.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ball {
    pub cx: f32,
    pub cy: f32,
    pub r: f32,
}

impl Ball {
    /// The ball as wide as its room (the boxes' width) and at most 2 short of its height.
    pub fn in_room(x: f32, y: f32, w: f32, h: f32) -> Ball {
        Ball { cx: x + w / 2.0, cy: y + h / 2.0, r: (w / 2.0).min(h / 2.0 - 2.0) }
    }
}

/// A contributor on the globe: where they work from, whether they are at work now, their
/// number in the list (it sets when their ring goes out and how their glow breathes), and when
/// (the globe's clock, s) they last began.
#[derive(Clone, Copy, Debug)]
pub struct Mark {
    pub at: [f32; 3],
    pub on: bool,
    pub id: usize,
    pub began: Option<f32>,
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

/// How strongly a point of the land is lit by those at work (`hot`): 0 beyond about 13°, 1
/// under them.
pub fn glow<'a>(p: [f32; 3], hot: impl IntoIterator<Item = &'a [f32; 3]>) -> f32 {
    let mut lit = 0.0f32;
    for a in hot {
        let d = p[0] * a[0] + p[1] * a[1] + p[2] * a[2];
        if d > WARM {
            lit = lit.max((d - WARM) / (1.0 - WARM));
        }
    }
    lit
}

/// The glow round one at work, `s` of the way from its middle to its edge (the stops of the
/// reference's radial gradient), flared by `flare` (1 just begun, 0 long since).
pub fn glow_at(s: f32, flare: f32) -> f32 {
    let middle = GLOW_MIDDLE + FLARE_STRONGER * flare;
    let (knee, at_knee) = GLOW_KNEE;
    if s <= 0.0 {
        middle
    } else if s < knee {
        middle + (at_knee - middle) * s / knee
    } else if s < 1.0 {
        at_knee * (1.0 - (s - knee) / (1.0 - knee))
    } else {
        0.0
    }
}

/// The ring of one at work `u` of the way through its two seconds: its radius, its width and
/// how strong it is (before the rim dims it).
pub fn ring_at(u: f32) -> (f32, f32, f32) {
    let e = 1.0 - (-u * 4.0).exp();
    (RING_FROM + e * RING_OUT, 1.5 * (1.0 - u) + 0.3, (1.0 - u).powf(1.5))
}

/// Paint round (cx, cy) (device px) out to `reach`: `cover(d)` says how much of a pixel at
/// distance d from the middle is painted. Nothing beyond the ball (device px) is touched.
#[inline]
fn paint(cv: &mut Canvas, ball: (f32, f32, f32), cx: f32, cy: f32, reach: f32, c: Color, cover: impl Fn(f32) -> f32) {
    let (bx, by, br) = ball;
    let area = Rect::new((cx - reach).floor() as i32, (cy - reach).floor() as i32, (cx + reach).ceil() as i32 + 1, (cy + reach).ceil() as i32 + 1).intersect(cv.clip());
    // only what reaches the ball's rim is cut by it
    let near_rim = (cx - bx).hypot(cy - by) + reach + 1.0 > br;
    for y in area.y0..area.y1 {
        let dy = y as f32 + 0.5 - cy;
        for x in area.x0..area.x1 {
            let dx = x as f32 + 0.5 - cx;
            let mut a = cover((dx * dx + dy * dy).sqrt());
            if a <= 0.0 {
                continue;
            }
            if near_rim {
                a *= (br - (x as f32 + 0.5 - bx).hypot(y as f32 + 0.5 - by) + 0.5).clamp(0.0, 1.0);
            }
            cv.blend(x, y, c, a);
        }
    }
}

/// A disc of radius r (device px) at an opacity, its edge smoothed.
#[inline]
fn disc(cv: &mut Canvas, ball: (f32, f32, f32), cx: f32, cy: f32, r: f32, c: Color, alpha: f32) {
    paint(cv, ball, cx, cy, r + 1.0, c, |d| (r + 0.5 - d).clamp(0.0, 1.0) * alpha);
}

/// A ring of radius r and a width (device px) at an opacity.
fn ring(cv: &mut Canvas, ball: (f32, f32, f32), cx: f32, cy: f32, r: f32, width: f32, c: Color, alpha: f32) {
    let half = width / 2.0;
    paint(cv, ball, cx, cy, r + half + 1.0, c, |d| (half + 0.5 - (d - r).abs()).clamp(0.0, 1.0) * alpha);
}

/// Draw the globe (its ball in logical px) at `t` seconds of its clock: the ball, the land,
/// the people. `chosen` is the mark that was touched. The room round the ball is left as it is.
pub fn draw(cv: &mut Canvas, ball: Ball, turn_now: Turn, marks: &[Mark], chosen: Option<usize>, t: f32) {
    let bx = fp::b();
    // (it is the Earth at night, on a dark page as well: there a ball in the grey of the boxes)
    let own = violet::dusk::own;
    let (sea, land_ink, hot_ink) = match (fp::studio::on(), fp::look::exchanged()) {
        (true, true) => (own(fp::dark::BOX), own(fp::dark::WORDS), own(fp::dark::WHITE)),
        (true, false) => (fp::studio::KEY, fp::studio::ON_KEY, fp::studio::ON_KEY),
        _ => (bx.strong, bx.on_strong, bx.accent),
    };
    let (cx, cy, r) = (ball.cx * SCALE, ball.cy * SCALE, ball.r * SCALE);
    let rim = (cx, cy, r);
    cv.circle(cx, cy, r, sea);
    let rot = turn_now.rotor();
    // those at work are read from the marks as they are; nothing is gathered for a frame
    let any_hot = marks.iter().any(|m| m.on);
    for &p in land() {
        let q = turn(p, rot);
        if q[2] <= 0.03 {
            continue;
        }
        let (x, y) = (cx + q[0] * r, cy - q[1] * r);
        let light = lit(q);
        let warm = if any_hot { glow(p, marks.iter().filter(|m| m.on).map(|m| &m.at)) } else { 0.0 };
        if warm > 0.04 {
            // the land round someone at work: in the accent, larger, and breathing
            let size = (0.6 + LAND_MORE * light.max(0.45)) * (1.0 + 0.45 * warm + 0.1 * (t * 2.4 + q[0] * 9.0).sin());
            disc(cv, rim, x, y, size * SCALE, hot_ink, 0.4 + 0.6 * warm);
        } else {
            disc(cv, rim, x, y, (LAND_LEAST + LAND_MORE * light) * SCALE, land_ink, BANDS[band(light)].1);
        }
    }
    for (i, m) in marks.iter().enumerate() {
        let Some((x, y, z)) = place(ball, rot, m.at) else { continue };
        let (x, y) = (x * SCALE, y * SCALE);
        let near = (z * 2.2).min(1.0);
        let big = chosen == Some(i);
        if m.on {
            let flare = m.began.map_or(0.0, |b| (-(t - b).max(0.0) / FLARE_TAU).exp());
            let wide = (GLOW + GLOW_BREATH * (t * 1.7 + m.id as f32).sin()) * (1.0 + FLARE_WIDER * flare) * SCALE;
            paint(cv, rim, x, y, wide, hot_ink, |d| glow_at(d / wide, flare) * near);
            let u = (t + m.id as f32 * 0.37).rem_euclid(RING_EVERY) / RING_EVERY;
            let (radius, width, strength) = ring_at(u);
            ring(cv, rim, x, y, radius * SCALE, width * SCALE, hot_ink, strength * near);
        }
        let ink = if m.on { hot_ink } else { land_ink };
        let size = if m.on { HOT } else { DOT } + if big { CHOSEN } else { 0.0 };
        disc(cv, rim, x, y, size * SCALE, ink, near);
        if big {
            ring(cv, rim, x, y, CHOSEN_RING * SCALE, CHOSEN_WIDTH * SCALE, ink, near);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_land_lies_in_rows_along_the_parallels_where_the_continents_are() {
        // the grid is the reference's: 9,349 points, of which tools/community_data.py keeps
        // 2,658 on land (a little under a third: the rows are fuller toward the poles' land)
        let g = grid();
        assert_eq!(g.len(), GRID);
        assert_eq!(g.first().map(|p| p.0), Some(-88.0));
        // every other row is shifted by half a step
        let rows: Vec<f64> = g.iter().map(|p| p.0).fold(Vec::new(), |mut v, lat| {
            if v.last() != Some(&lat) {
                v.push(lat)
            }
            v
        });
        assert_eq!(rows.len(), 84);
        let first_of = |lat: f64| g.iter().find(|p| p.0 == lat).unwrap().1;
        assert_eq!(first_of(rows[0]), -180.0);
        assert!(first_of(rows[1]) > -180.0);
        // along the equator's row the dots are 2.1° apart, give or take the rounding
        let eq = rows.iter().min_by(|a, b| a.abs().total_cmp(&b.abs())).copied().unwrap();
        let n = g.iter().filter(|p| p.0 == eq).count();
        assert!((360.0 / n as f64 - STEP).abs() < 0.01);
        let land = land();
        assert_eq!(land.len(), 2658);
        assert!(land.iter().all(|p| ((p[0] * p[0] + p[1] * p[1] + p[2] * p[2]) - 1.0).abs() < 1e-5));
        // near the middle of Africa there is land, in the middle of the Pacific none
        let near = |lat: f64, lon: f64| {
            let a = unit(lat.to_radians(), lon.to_radians());
            land.iter().any(|p| p[0] * a[0] + p[1] * a[1] + p[2] * a[2] > (2.5f32).to_radians().cos())
        };
        assert!(near(5.0, 20.0) && near(-15.0, -55.0) && near(55.0, 90.0));
        assert!(!near(0.0, -150.0) && !near(-40.0, -20.0));
    }

    #[test]
    fn a_dot_is_as_large_and_as_clear_as_its_side_is_lit() {
        // facing the light: lit fully, the brightest band; facing away: none, the faintest
        let l = (SUN[0] * SUN[0] + SUN[1] * SUN[1] + SUN[2] * SUN[2]).sqrt();
        let toward = [SUN[0] / l, SUN[1] / l, SUN[2] / l];
        assert!((lit(toward) - 1.0).abs() < 1e-5);
        assert_eq!(band(lit(toward)), 0);
        assert_eq!(lit([0.6, -0.6, 0.53]), 0.0);
        assert_eq!(band(0.0), 2);
        assert_eq!((band(0.5), band(0.42), band(0.73)), (1, 2, 0));
        // at the rim the light thins away
        assert!(lit([-0.99, 0.0, 0.1]) < lit([-0.9, 0.0, 0.43]));
    }

    #[test]
    fn the_glow_and_the_ring_of_one_at_work() {
        assert!((glow_at(0.0, 0.0) - 0.62).abs() < 1e-6 && (glow_at(0.35, 0.0) - 0.22).abs() < 1e-6);
        assert_eq!(glow_at(1.0, 0.0), 0.0);
        assert!((glow_at(0.0, 1.0) - 0.92).abs() < 1e-6);
        // the ring runs out from 4 toward 26, fast at first, and is gone by the next
        let (r0, _, a0) = ring_at(0.0);
        let (r1, _, a1) = ring_at(0.5);
        let (r2, _, a2) = ring_at(0.999);
        assert!(r0 == 4.0 && a0 == 1.0);
        assert!(r1 - r0 > (r2 - r1) * 3.0 && r2 < 26.0 && r2 > 25.5);
        assert!(a1 < a0 && a2 < 0.001);
    }

    #[test]
    fn let_go_it_falls_back_to_its_own_turning() {
        assert_eq!(fall_back(SPIN, 0.1), SPIN);
        let after = fall_back(4.0, FALL_BACK);
        assert!((after - (SPIN + (4.0 - SPIN) / std::f32::consts::E)).abs() < 1e-4);
        let mut s = 4.0;
        for _ in 0..600 {
            s = fall_back(s, 1.0 / 60.0);
        }
        assert!((s - SPIN).abs() < 1e-3);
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
        // as wide as the boxes: the room is 336 wide, the ball 168 round
        let ball = Ball::in_room(12.0, 186.0, 336.0, 449.0);
        assert_eq!(ball, Ball { cx: 180.0, cy: 410.5, r: 168.0 });
        // turned by the yaw alone, the longitude of the yaw stands in the middle
        let straight = Turn { yaw: YAW, tilt: 0.0 };
        let marks = [Mark { at: unit(0.0, YAW as f64), on: false, id: 0, began: None }, Mark { at: unit(0.0, YAW as f64 + std::f64::consts::PI), on: false, id: 1, began: None }];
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
        let eight = unit(44.52f64.to_radians(), 13.4f64.to_radians());
        let lit = glow(eight, &[here]);
        assert!(lit > 0.0 && lit < 1.0);
        let fifteen = unit(37.52f64.to_radians(), 13.4f64.to_radians());
        assert_eq!(glow(fifteen, &[here]), 0.0);
        assert_eq!(glow(here, &[]), 0.0);
    }

    #[test]
    fn nothing_is_drawn_beyond_the_ball() {
        // (the colours do not matter here: only where something is painted)
        let ball = Ball::in_room(12.0, 186.0, 336.0, 449.0);
        let mut cv = Canvas::new(violet::W, violet::H);
        let ground = 0xff12_3456;
        cv.fill(cv.bounds(), ground);
        // someone at work on the rim, chosen: their glow and ring would reach past it
        let rim = Mark { at: unit(0.0, (YAW as f64) + 1.5), on: true, id: 0, began: Some(0.0) };
        draw(&mut cv, ball, Turn { yaw: YAW, tilt: 0.0 }, &[rim], Some(0), 0.05);
        let (cx, cy, r) = (ball.cx * SCALE, ball.cy * SCALE, ball.r * SCALE);
        for y in 0..violet::H {
            for x in 0..violet::W {
                if (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy) > r + 1.0 {
                    assert_eq!(cv.px[y * violet::W + x], ground, "({x}, {y})");
                }
            }
        }
    }
}
