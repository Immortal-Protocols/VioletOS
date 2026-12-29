//! The two signs of the phone's line that stand elsewhere as well: Wi-Fi, and the bolt of what charges. One drawing of each, in every size and place: Display has the same two in its line (tools/build_faceplate_band.py works
//! them out there, as it has no room for this; the test here holds the two together).
//!
//! 28 December, the owner: "our wifi icon looks bad", and "the lightning bolt has no nice corner radius and the space around it also not". Both were measured against the system's own signs in proportion, never point by point.
//! Theirs, on the Mac: Wi-Fi 0.73 times as high as wide, its lines 0.136 of that width and the gaps 0.126, open 42 degrees to each side; the bolt 0.63 times as wide as high, its edges leaning by 20 and 39 degrees, round by 0.03 of its height,
//! the gap round it a tenth. Ours: 0.74, 0.147, 0.118 and 42 (it was 1.7 of line to 2.7 of gap, with a dot of nothing under it); and 0.65, 19 and 37.5, 0.05, with a gap of 1.3 in 16. The outlines are ours, made of a few numbers.
//!
//! Each is a distance to its shape, in points, so that it is smooth at any size, and a gap round it is as wide everywhere and follows its corners.
use super::SCALE;
use crate::{Canvas, Color};
use std::sync::OnceLock;

/// Wi-Fi: so wide and so high; three parts of one round whose middle is at its foot, from how far to how far each reaches and how round its corners are, open so many degrees to each side.
pub const WIFI: (f32, f32) = (17.0, 13.0);
const PARTS: [(f32, f32, f32); 3] = [(0.0, 4.0, 0.8), (6.0, 8.5, 1.0), (10.5, 13.0, 1.0)];
const OPENS: f32 = 42.0;
/// What is there but not lit, as in the signal beside it.
const PALE: f32 = 0.24;

/// How far (x, y), from the middle of a round and up, lies from a part of it with corners round by `q`: from the part that is `q` smaller all round, less `q`.
fn sector(x: f32, y: f32, (r0, r1, q): (f32, f32, f32)) -> f32 {
    let (s, c) = OPENS.to_radians().sin_cos();
    let (x, r) = (x.abs(), x.hypot(y));
    let (side, along) = (x * c - y * s, x * s + y * c);
    if side <= -q {
        let d = (r - (r1 - q)).max(side + q);
        return if r0 > 0.0 { d.max(r0 + q - r) } else { d } - q;
    }
    let t0 = if r0 > 0.0 { ((r0 + q) * (r0 + q) - q * q).sqrt() } else { q * c / s };
    let t = along.max(t0).min(((r1 - q) * (r1 - q) - q * q).sqrt());
    (side + q).hypot(along - t) - q
}

/// What Wi-Fi is doing, all of it out of the one drawing.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Wifi {
    /// There, this strong: 1 its foot alone, 3 all of it.
    On(u8),
    /// Joining a network, for so many seconds: its parts come up one after the other, from the foot out, and go again.
    Joins(f32),
    /// Joined, and nothing behind it: pale, with the mark that something is to be known.
    Nowhere,
    Off,
}
impl Wifi {
    /// How much each part is lit, from the foot out.
    fn lit(self) -> [f32; 3] {
        let lit = |on: f32| PALE + (1.0 - PALE) * on;
        match self {
            Wifi::On(n) => [0, 1, 2].map(|k| lit(f32::from(u8::from(k < n.max(1))))),
            Wifi::Joins(t) => [0.0, 0.16, 0.32].map(|late| {
                let at = (t - late).rem_euclid(1.4) / 1.4;
                // (up over a quarter of the round, there for a half, and gone)
                lit(super::spring::smoothstep(0.0, 0.25, at) * (1.0 - super::spring::smoothstep(0.6, 0.95, at)))
            }),
            Wifi::Nowhere | Wifi::Off => [PALE; 3],
        }
    }
}

/// How much of the ink lies at (x, y) of the sign, in its own points; `px` is a device pixel there.
fn wifi_at(x: f32, y: f32, px: f32, is: Wifi) -> f32 {
    let cover = |d: f32| (0.5 - d / px).clamp(0.0, 1.0);
    let of: [f32; 3] = [0, 1, 2].map(|k: usize| sector(x - WIFI.0 / 2.0, WIFI.1 - y, PARTS[k]));
    let all = of.iter().zip(is.lit()).map(|(d, lit)| cover(*d) * lit).fold(0.0, f32::max);
    // What is said of it lies over it, and nothing is cut out of the sign for that: pale as it is one sees both, and no crumbs of its parts are left beside a stroke. (28 December, the owner, of one that was cut: "the line saying
    // wifi off has weird spacing, it is clearly longer at the bottom than top".)
    let mark = match is {
        Wifi::Off => bar(x, y, (MIDDLE.0 - STROKE, MIDDLE.1 - STROKE), (MIDDLE.0 + STROKE, MIDDLE.1 + STROKE), 0.95),
        Wifi::Nowhere => bar(x, y, (MIDDLE.0, 1.2), (MIDDLE.0, 7.0), 1.2).min((x - MIDDLE.0).hypot(y - 11.0) - 1.4),
        _ => return all,
    };
    all.max(cover(mark))
}
/// The middle of what one sees of the sign. The stroke that says it is off goes through it, and reaches over the sign as far above as below.
const MIDDLE: (f32, f32) = (8.5, 6.3);
const STROKE: f32 = 6.9;
fn bar(x: f32, y: f32, a: (f32, f32), b: (f32, f32), half: f32) -> f32 {
    let (px, py, bx, by) = (x - a.0, y - a.1, b.0 - a.0, b.1 - a.1);
    let t = ((px * bx + py * by) / (bx * bx + by * by)).clamp(0.0, 1.0);
    (px - bx * t).hypot(py - by * t) - half
}

/// Wi-Fi, `wide` points wide (it is `wide * 13 / 17` high), its left top at (x, y).
pub fn wifi(cv: &mut Canvas, x: f32, y: f32, wide: f32, ink: Color, is: Wifi) {
    let k = wide / WIFI.0;
    // (the stroke reaches a little over its field)
    let over = if is == Wifi::Off { 2.0 * k } else { 0.0 };
    lay(cv, x - over, y - over, (wide + 2.0 * over, WIFI.1 * k + 2.0 * over), ink, |x, y| wifi_at((x - over) / k, (y - over) / k, 1.0 / (SCALE * k), is));
}
/// The same in the middle of a field of `side`, as large in it as a line sign of 24 is.
pub fn wifi_in(cv: &mut Canvas, x: f32, y: f32, side: f32, ink: Color, is: Wifi) {
    let wide = side * 19.0 / 24.0;
    wifi(cv, x + (side - wide) / 2.0, y + (side - wide * WIFI.1 / WIFI.0) / 2.0, wide, ink, is);
}
/// How far (x, y) of a field of 24 lies from the sign (for what is drawn by its distance: the control center's signs), all of it lit.
pub fn wifi_away(x: f32, y: f32) -> f32 {
    let k = 19.0 / 24.0 * 24.0 / WIFI.0;
    let (x, y) = ((x - 12.0) / k, (y - 12.0) / k + WIFI.1 / 2.0);
    PARTS.iter().map(|part| sector(x, WIFI.1 - y, *part)).fold(f32::MAX, f32::min) * k
}

/// The bolt is so high in the line at the top, 1.5 out of the charge's body at either end; how its two edges lean (degrees), where they cross its middle, how far over that its arm lies, and how round its point, its nook and its arm are (parts of its height). Turned about its middle it is itself.
pub const BOLT: f32 = 16.0;
const LEANS: (f32, f32) = (19.0, 37.5);
const AT: (f32, f32) = (0.285, 0.012);
const ARM: f32 = 0.098;
const ROUND: [f32; 3] = [0.052, 0.022, 0.055];

/// Its outline, every corner a piece of a circle, from its middle.
fn outline() -> &'static [(f32, f32)] {
    static LINE: OnceLock<Vec<(f32, f32)>> = OnceLock::new();
    LINE.get_or_init(|| {
        let (inner, outer) = (LEANS.0.to_radians().tan(), LEANS.1.to_radians().tan());
        let top = -(AT.0 + AT.1) / (outer - inner);
        let half = [(-AT.0 - top * outer, top), (AT.1 + ARM * inner, -ARM), (AT.0 + ARM * outer, -ARM)];
        let all: Vec<(f32, f32)> = half.into_iter().chain(half.map(|(x, y)| (-x, -y))).collect();
        let mut line = Vec::new();
        for i in 0..6 {
            let (a, b, c, q) = (all[(i + 5) % 6], all[i], all[(i + 1) % 6], ROUND[i % 3]);
            let to = |p: (f32, f32)| {
                let l = (p.0 - b.0).hypot(p.1 - b.1);
                ((p.0 - b.0) / l, (p.1 - b.1) / l)
            };
            let (u, v) = (to(a), to(c));
            let wedge = (u.0 * v.0 + u.1 * v.1).acos() / 2.0;
            let k = q / wedge.sin() / (u.0 + v.0).hypot(u.1 + v.1);
            let (m, t) = ((b.0 + (u.0 + v.0) * k, b.1 + (u.1 + v.1) * k), q / wedge.tan());
            let at = |w: (f32, f32)| (b.1 + w.1 * t - m.1).atan2(b.0 + w.0 * t - m.0);
            let from = at(u);
            let turn = (at(v) - from + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            line.extend((0..=10).map(|n| (from + turn * n as f32 / 10.0).sin_cos()).map(|(s, c)| (m.0 + q * c, m.1 + q * s)));
        }
        let s = BOLT / 2.0 / line.iter().map(|p| p.1).fold(0.0, f32::max);
        line.iter().map(|p| (p.0 * s, p.1 * s)).collect()
    })
}
/// How far (x, y) lies from the bolt whose middle is (0, 0) and which is `BOLT` high; under 0 inside it.
pub fn bolt_away(x: f32, y: f32) -> f32 {
    let line = outline();
    let (mut least, mut inside) = (f32::MAX, false);
    for (n, b) in line.iter().enumerate() {
        let a = line[(n + line.len() - 1) % line.len()];
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy).max(1e-12)).clamp(0.0, 1.0);
        least = least.min((x - a.0 - t * dx).hypot(y - a.1 - t * dy));
        if (a.1 <= y) != (b.1 <= y) && x < a.0 + (y - a.1) * dx / dy {
            inside = !inside;
        }
    }
    if inside { -least } else { least }
}
/// The bolt, `high` points high, its middle at (x, y).
pub fn bolt(cv: &mut Canvas, x: f32, y: f32, high: f32, ink: Color) {
    let k = high / BOLT;
    let (w, h) = (high * 0.7, high + 1.0);
    lay(cv, x - w / 2.0, y - h / 2.0, (w, h), ink, |px, py| (0.5 - bolt_away((px - w / 2.0) / k, (py - h / 2.0) / k) * k * SCALE).clamp(0.0, 1.0));
}

/// A field of the page, each of its pixels covered as `at` says of its middle (points from the field's left top).
fn lay(cv: &mut Canvas, x: f32, y: f32, (w, h): (f32, f32), ink: Color, at: impl Fn(f32, f32) -> f32) {
    let clip = cv.clip();
    let (x, y) = (x * SCALE, y * SCALE);
    for py in (y.floor() as i32).max(clip.y0)..((y + h * SCALE).ceil() as i32).min(clip.y1) {
        for px in (x.floor() as i32).max(clip.x0)..((x + w * SCALE).ceil() as i32).min(clip.x1) {
            let a = at((px as f32 + 0.5 - x) / SCALE, (py as f32 + 0.5 - y) / SCALE);
            if a > 0.0 {
                cv.blend(px, py, ink, a);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The phone's own line has the same two: its picture of them (system/compositor/faceplate-band.alpha) is what is drawn here, to a hair.
    #[test]
    fn display_s_line_has_the_same_two() {
        let band = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../system/compositor/faceplate-band.alpha");
        let Ok(b) = std::fs::read(band) else { return };
        let [time_w, time_h, wifi_w, wifi_h, lte, nosim, bolt_w, bolt_h] = [4, 5, 6, 7, 8, 9, 10, 11].map(|i| b[i] as usize);
        let at = 60 + 11 * time_w * time_h;
        for (i, is) in b[at..at + wifi_w * wifi_h].iter().enumerate() {
            let (x, y) = ((i % wifi_w) as f32 / 2.0 + 0.25, (i / wifi_w) as f32 / 2.0 + 0.25);
            assert!((wifi_at(x, y, 0.5, Wifi::On(3)) * 255.0 - *is as f32).abs() < 2.0, "Wi-Fi at {x}, {y}");
        }
        let at = at + wifi_w * wifi_h + (lte + nosim) * time_h;
        for (i, is) in b[at..at + bolt_w * bolt_h].iter().enumerate() {
            let (x, y) = (((i % bolt_w) as f32 + 0.5 - bolt_w as f32 / 2.0) / 2.0, ((i / bolt_w) as f32 + 0.5 - bolt_h as f32 / 2.0) / 2.0);
            assert!(((128.0 + 64.0 * bolt_away(x, y)).clamp(0.0, 255.0) - *is as f32).abs() < 2.0, "the bolt at {x}, {y}");
        }
    }

    /// Wi-Fi's three parts are of one weight and stand apart by one gap, the same to both sides, and nothing of it is cut off by its field; what is lit says how strong it is.
    #[test]
    fn wifi_is_three_parts_of_one_weight() {
        let on = |x: f32, y: f32| wifi_at(x, y, 0.1, Wifi::On(3)) > 0.5;
        let (mut runs, mut was) = (Vec::new(), false);
        for n in 0..1300 {
            let is = on(8.5, n as f32 / 100.0 + 0.005);
            if is != was {
                runs.push(n as f32 / 100.0);
            }
            was = is;
        }
        let long: Vec<f32> = runs.windows(2).map(|w| w[1] - w[0]).collect();
        assert!((long[0] - 2.5).abs() < 0.03 && (long[2] - 2.5).abs() < 0.03 && (long[1] - 2.0).abs() < 0.03 && (long[3] - 2.0).abs() < 0.03 && long[4] > 3.4, "{long:?}");
        for n in 0..400 {
            let (x, y) = ((n * 37 % 170) as f32 / 20.0, (n * 53 % 260) as f32 / 20.0);
            assert!((wifi_at(8.5 - x, y, 0.5, Wifi::On(3)) - wifi_at(8.5 + x, y, 0.5, Wifi::On(3))).abs() < 0.01);
        }
        assert!((0..26).all(|n| wifi_at(-0.25, n as f32 / 2.0 + 0.25, 0.5, Wifi::On(3)) < 0.05), "cut off at its side");
        let mid = |is: Wifi| [11.0, 5.75, 1.25].map(|y| (wifi_at(8.5, y, 0.5, is) * 100.0).round());
        assert_eq!([1, 2, 3].map(|n| mid(Wifi::On(n))), [[100.0, 24.0, 24.0], [100.0, 100.0, 24.0], [100.0; 3]]);
        // off: the stroke reaches as far over the sign above as below, and to its left as to its right; and what is under it is all of the sign
        let stroke = |x: f32, y: f32| wifi_at(x, y, 0.1, Wifi::Off) > 0.9;
        let all = |of: &dyn Fn(f32, f32) -> bool| (-40..240).flat_map(|x| (-40..200).map(move |y| (x as f32 / 10.0, y as f32 / 10.0))).filter(|(x, y)| of(*x, *y)).fold([99.0f32, 99.0, -99.0, -99.0], |b, (x, y)| [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]);
        let (over, sign) = (all(&stroke), all(&on));
        assert!(((sign[1] - over[1]) - (over[3] - sign[3])).abs() < 0.25 && sign[1] - over[1] > 1.0, "{over:?} over {sign:?}");
        assert!(((over[0] + over[2]) - (sign[0] + sign[2])).abs() < 0.25, "{over:?} over {sign:?}");
        assert!((0..170).flat_map(|x| (0..130).map(move |y| (x as f32 / 10.0, y as f32 / 10.0))).all(|(x, y)| wifi_at(x, y, 0.1, Wifi::Off) >= wifi_at(x, y, 0.1, Wifi::On(3)) * PALE - 0.001), "nothing is cut out of it");
        // joining: never more than a part of the way from one picture to the next
        let lit = |n: usize| Wifi::Joins(n as f32 / 60.0).lit();
        assert!((0..200).all(|n| lit(n).iter().zip(lit(n + 1)).all(|(a, b)| (a - b).abs() < 0.12)));
    }

    /// Every corner of the bolt is round, and so is the gap round it: nowhere on its outline does its edge turn at once.
    #[test]
    fn the_bolt_has_no_sharp_corner() {
        let line = outline();
        let way = |n: usize| {
            let (a, b) = (line[n % line.len()], line[(n + 1) % line.len()]);
            (b.1 - a.1).atan2(b.0 - a.0)
        };
        let most = (0..line.len()).map(|n| ((way(n + 1) - way(n) + 9.42478).rem_euclid(6.28319) - 3.14159).abs()).fold(0.0, f32::max);
        assert!(most < 0.32, "{most}");
        let wide = line.iter().map(|p| p.0).fold(0.0, f32::max) * 2.0;
        assert!((0.62..0.67).contains(&(wide / BOLT)), "{}", wide / BOLT);
    }

    /// LINE_SHOTS=DIR: both, large and as large as they stand anywhere, on white and on black.
    #[test]
    fn how_they_look() {
        let Ok(dir) = std::env::var("LINE_SHOTS") else { return };
        let mut cv = Canvas::new(1400, 560);
        for (n, (ground, ink)) in [(0xFFFF_FFFF, 0xFF0F_0F0F), (0xFF00_0000, 0xFFFF_FFFF)].into_iter().enumerate() {
            let y = n as f32 * 140.0;
            cv.fill(crate::Rect::new(0, n as i32 * 280, 1400, n as i32 * 280 + 280), ground);
            for (k, is) in [Wifi::On(3), Wifi::On(2), Wifi::On(1), Wifi::Joins(0.3), Wifi::Nowhere, Wifi::Off].into_iter().enumerate() {
                let x = 14.0 + 98.0 * k as f32;
                wifi(&mut cv, x, y + 14.0, 85.0, ink, is);
                wifi(&mut cv, x, y + 100.0, 17.0, ink, is);
                wifi_in(&mut cv, x + 30.0, y + 96.0, 24.0, ink, is);
            }
            bolt(&mut cv, 640.0, y + 50.0, 70.0, ink);
            bolt(&mut cv, 640.0, y + 110.0, 14.0, ink);
        }
        let mut out = b"P6 1400 560 255\n".to_vec();
        cv.px.iter().for_each(|p| out.extend([(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
        std::fs::write(format!("{dir}/line.ppm"), out).unwrap();
    }
}
