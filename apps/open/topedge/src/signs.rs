//! The signs of the liquid and the control center, all by one hand (25 December, the owner: "the icons in the dynamic control island are not
//! that good looking"): 24 by 24, one line of even weight with round ends, no thin tails; what can be on is filled when it is.
//!
//! Each is a distance to its shape, not a line painted over a filling: an outline that fills has one edge, and there is no seam in it.
use violet::{faceplate::SCALE, Canvas, Color};

type P = (f32, f32);

fn seg(p: P, a: P, b: P) -> f32 {
    let (pa, ba) = ((p.0 - a.0, p.1 - a.1), (b.0 - a.0, b.1 - a.1));
    let h = ((pa.0 * ba.0 + pa.1 * ba.1) / (ba.0 * ba.0 + ba.1 * ba.1).max(1e-6)).clamp(0.0, 1.0);
    (pa.0 - ba.0 * h).hypot(pa.1 - ba.1 * h)
}
fn path(p: P, points: &[P]) -> f32 {
    points.windows(2).map(|w| seg(p, w[0], w[1])).fold(f32::MAX, f32::min)
}
/// To the line of an arc round `c`, open by `half` degrees to each side of straight up (turned by `turn`).
fn arc(p: P, c: P, r: f32, turn: f32, half: f32) -> f32 {
    let (s, k) = turn.to_radians().sin_cos();
    let (x, y) = (p.0 - c.0, p.1 - c.1);
    // (turned back so that the arc's middle is up)
    let (x, y) = ((x * k + y * s).abs(), -(y * k - x * s));
    let (es, ec) = half.to_radians().sin_cos();
    if x * ec > y * es && half < 180.0 { (x - es * r).hypot(y - ec * r) } else { (x.hypot(y) - r).abs() }
}
fn disc(p: P, c: P, r: f32) -> f32 {
    (p.0 - c.0).hypot(p.1 - c.1) - r
}
fn boxed(p: P, c: P, half: P, r: f32) -> f32 {
    let q = ((p.0 - c.0).abs() - half.0 + r, (p.1 - c.1).abs() - half.1 + r);
    q.0.max(0.0).hypot(q.1.max(0.0)) + q.0.max(q.1).min(0.0) - r
}
/// A closed shape by its corners.
fn many(p: P, v: &[P]) -> f32 {
    let (mut d, mut s) = (f32::MAX, 1.0);
    for i in 0..v.len() {
        let (a, b) = (v[i], v[(i + v.len() - 1) % v.len()]);
        d = d.min(seg(p, a, b));
        let (c0, c1, c2) = (p.1 >= a.1, p.1 < b.1, (b.0 - a.0) * (p.1 - a.1) > (b.1 - a.1) * (p.0 - a.0));
        if (c0 && c1 && c2) || (!c0 && !c1 && !c2) {
            s = -s;
        }
    }
    s * d
}
/// A disc of radius `ra` with another of `rb`, `d` to its right, taken out of it.
fn moon(p: P, d: f32, ra: f32, rb: f32) -> f32 {
    let y = p.1.abs();
    let a = (ra * ra - rb * rb + d * d) / (2.0 * d);
    let b = (ra * ra - a * a).max(0.0).sqrt();
    if d * (p.0 * b - y * a) > d * d * (b - y).max(0.0) {
        return (p.0 - a).hypot(y - b);
    }
    (p.0.hypot(y) - ra).max(-((p.0 - d).hypot(y) - rb))
}

/// The line round a shape, `h` to each side of its edge, and of its inside as much as `full` says: from the line inwards.
fn lined(d: f32, h: f32, full: f32) -> f32 {
    let deep = h + full * 9.0;
    (d - h).max(-(d + deep) - if full >= 0.999 { 99.0 } else { 0.0 })
}

/// How far `p` is from the sign, in its 24. `h` half the line's width, `full` how much of it is filled (or, of an eye, how far it is open).
fn away(name: &str, p: P, h: f32, full: f32) -> f32 {
    match name {
        "wifi" => {
            let c = (12.0, 18.4);
            let arcs = [4.6, 8.9, 13.1].map(|r| arc(p, c, r, 0.0, 43.0) - h).into_iter().fold(f32::MAX, f32::min);
            arcs.min(disc(p, c, h * 1.4))
        }
        "blue" => path(p, &[(7.3, 7.6), (16.7, 16.2), (12.0, 20.6), (12.0, 3.4), (16.7, 7.8), (7.3, 16.4)]) - h,
        // (its opening looks up to the right)
        "night" => {
            let (x, y) = (p.0 - 11.2, p.1 - 12.7);
            let (s, k) = (-42.0f32).to_radians().sin_cos();
            lined(moon((x * k + y * s, y * k - x * s), 6.6, 7.9, 6.7) - 0.7, h, full)
        }
        "hush" => {
            let bell = {
                let dome = disc(p, (12.0, 9.6), 5.4);
                let body = many(p, &[(6.6, 9.6), (17.4, 9.6), (17.8, 13.0), (19.4, 16.2), (4.6, 16.2), (6.2, 13.0)]);
                dome.min(body) - 0.4
            };
            let whole = lined(bell, h, full).min(seg(p, (10.3, 19.9), (13.7, 19.9)) - h);
            let slash = seg(p, (4.0, 4.0), (20.0, 20.0));
            whole.max(h * 2.7 - slash).min(slash - h)
        }
        "dark" => {
            let round = disc(p, (12.0, 12.0), 7.9);
            // (the half reaches under the line: two edges that only touch would show a hair of dark between them)
            let half = round.max(12.0 - p.0);
            (round.abs() - h).min(half)
        }
        "sun" => {
            let q = (p.0 - 12.0, p.1 - 12.0);
            // (eight rays are one, folded)
            let at = q.1.atan2(q.0);
            let near = (at / std::f32::consts::FRAC_PI_4).round() * std::f32::consts::FRAC_PI_4;
            let (s, k) = near.sin_cos();
            let ray = seg((q.0 * k + q.1 * s, q.1 * k - q.0 * s), (7.6, 0.0), (9.2, 0.0)) - h;
            (disc(p, (12.0, 12.0), 4.4)).min(ray)
        }
        "sound" | "mute" => {
            let horn = many(p, &[(4.6, 9.9), (4.6, 14.1), (7.4, 14.1), (11.4, 17.4), (11.4, 6.6), (7.4, 9.9)]) - 0.9;
            let c = (11.6, 12.0);
            let waves = |open: f32| arc(p, c, 4.7, 90.0, open).min(arc(p, c, 8.6, 90.0, open)) - h;
            if name == "sound" {
                return horn.min(waves(45.0));
            }
            // (`full`: how silent it is. Its waves close, and then it is crossed out, one stroke after the other)
            let k = |from: f32, to: f32| ((full - from) / (to - from)).clamp(0.0, 1.0);
            let stroke = |a: P, b: P, k: f32| if k > 0.0 { seg(p, a, (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k)) - h } else { f32::MAX };
            let there = if k(0.0, 0.4) < 1.0 { waves(45.0 * (1.0 - k(0.0, 0.4))) + (2.0 * h + 0.4) * k(0.2, 0.4) } else { f32::MAX };
            horn.min(there).min(stroke((15.6, 9.6), (20.4, 14.4), k(0.36, 0.7))).min(stroke((20.4, 9.6), (15.6, 14.4), k(0.66, 1.0)))
        }
        "pause" => boxed(p, (8.9, 12.0), (1.7, 6.0), 1.0).min(boxed(p, (15.1, 12.0), (1.7, 6.0), 1.0)),
        "play" => many(p, &[(8.7, 6.9), (8.7, 17.1), (17.0, 12.0)]) - 1.2,
        "next" => (many(p, &[(6.4, 7.6), (6.4, 16.4), (13.6, 12.0)]) - 1.2).min(boxed(p, (17.6, 12.0), (1.2, 5.6), 1.0)),
        "stop" => boxed(p, (12.0, 12.0), (5.4, 5.4), 1.9),
        // two sheets, the one behind seen past the other's corner
        "copy" => {
            let (front, back) = (boxed(p, (14.4, 14.4), (5.8, 5.8), 3.4), boxed(p, (9.6, 9.6), (5.8, 5.8), 3.4));
            (front.abs() - h).min((back.abs() - h).max(h * 2.4 - front))
        }
        "plus" => path(p, &[(12.0, 5.2), (12.0, 18.8)]).min(path(p, &[(5.2, 12.0), (18.8, 12.0)])) - h,
        "mic" => {
            let cup = arc(p, (12.0, 11.6), 6.6, 180.0, 88.0);
            (boxed(p, (12.0, 9.1), (3.1, 5.4), 3.1).abs() - h).min(cup - h).min(seg(p, (12.0, 18.2), (12.0, 20.3)) - h)
        }
        // (`full`: how much of it is drawn yet, along its line)
        "check" => {
            let (a, b, c): (P, P, P) = ((5.2, 12.6), (9.9, 17.2), (18.8, 7.4));
            let (first, second) = (6.58, 13.24);
            let far = full.clamp(0.0, 1.0) * (first + second);
            let on = |a: P, b: P, k: f32| (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k);
            if far <= first { seg(p, a, on(a, b, far / first)) - h } else { path(p, &[a, b, on(b, c, (far - first) / second)]) - h }
        }
        "cross" => path(p, &[(6.6, 6.6), (17.4, 17.4)]).min(path(p, &[(17.4, 6.6), (6.6, 17.4)])) - h,
        "bolt" => many(p, &[(13.4, 3.9), (6.4, 13.2), (11.2, 13.2), (10.6, 20.1), (17.6, 10.8), (12.8, 10.8)]) - 0.6,
        // a stopwatch: its hand up, its knob over it
        "timer" => (disc(p, (12.0, 13.6), 7.3).abs() - h).min(path(p, &[(12.0, 10.0), (12.0, 13.6)]) - h).min(seg(p, (9.9, 3.2), (14.1, 3.2)) - h),
        "mac" => (boxed(p, (12.0, 10.4), (7.0, 4.9), 1.8).abs() - h).min(seg(p, (3.2, 18.5), (20.8, 18.5)) - h),
        // a voice: five bars
        "voice" => [(4.4, 1.7), (8.2, 4.6), (12.0, 7.4), (15.8, 4.6), (19.6, 1.7)].map(|(x, k)| seg(p, (x, 12.0 - k), (x, 12.0 + k)) - h).into_iter().fold(f32::MAX, f32::min),
        "pen" => {
            // along its own length
            let (s, k) = 45f32.to_radians().sin_cos();
            let q = (p.0 - 12.0, p.1 - 12.0);
            let q = (q.0 * k - q.1 * s, q.0 * s + q.1 * k);
            let shaft = many(q, &[(-9.4, 0.0), (-5.6, -2.5), (7.4, -2.5), (7.4, 2.5), (-5.6, 2.5)]) - 0.9;
            (shaft.abs() - h).min(seg(q, (4.0, -2.5), (4.0, 2.5)) - h)
        }
        "eye" => {
            // two bows; `full` opens them
            let open = full.clamp(0.0, 1.0);
            let deep = 0.4 + 5.6 * open;
            let r = (81.0 + deep * deep) / (2.0 * deep);
            let lens = disc((p.0, 12.0 - (p.1 - 12.0).abs()), (12.0, 12.0 - deep + r), r);
            let sight = if open > 0.05 { disc(p, (12.0, 12.0), 2.9 * open) } else { f32::MAX };
            // (the ball does not look over the lids)
            (lens.abs() - h).min(sight.max(lens + h))
        }
        // a new app: three that are there, and where the fourth comes (as "New app" has in the agent)
        "build" => {
            let there = [(7.4, 7.4), (16.6, 7.4), (7.4, 16.6)].map(|c| boxed(p, c, (3.4, 3.4), 1.7).abs() - h).into_iter().fold(f32::MAX, f32::min);
            there.min(path(p, &[(16.6, 13.2), (16.6, 20.0)]).min(path(p, &[(13.2, 16.6), (20.0, 16.6)])) - h)
        }
        // a keyboard: its edge, a row of keys and the space bar
        "keys" => {
            let row = [7.0, 10.33, 13.67, 17.0].map(|x| disc(p, (x, 9.4), h * 1.12)).into_iter().fold(f32::MAX, f32::min);
            (boxed(p, (12.0, 12.0), (9.4, 7.0), 3.0).abs() - h).min(row).min(seg(p, (9.0, 14.8), (15.0, 14.8)) - h)
        }
        "search" => (disc(p, (10.6, 10.6), 6.1).abs() - h).min(seg(p, (15.2, 15.2), (19.8, 19.8)) - h),
        "ears" => (arc(p, (12.0, 13.0), 7.6, 0.0, 92.0) - h).min(boxed(p, (5.6, 15.9), (1.9, 3.3), 1.6)).min(boxed(p, (18.4, 15.9), (1.9, 3.3), 1.6)),
        _ => f32::MAX,
    }
}

pub fn known(name: &str) -> bool {
    away(name, (12.0, 12.0), 0.9, 1.0) < 1e6
}

/// A sign in a field of `side` points whose left top is at (x, y); `width` its line in points.
#[allow(clippy::too_many_arguments)]
pub fn draw(cv: &mut Canvas, name: &str, x: f32, y: f32, side: f32, width: f32, ink: Color, full: f32) {
    let k = side * SCALE / 24.0;
    let h = width * SCALE / k / 2.0;
    let clip = cv.clip();
    let (x, y) = (x * SCALE, y * SCALE);
    let (x0, x1) = ((x.floor() as i32 - 2).max(clip.x0), ((x + 24.0 * k).ceil() as i32 + 2).min(clip.x1));
    let (y0, y1) = ((y.floor() as i32 - 2).max(clip.y0), ((y + 24.0 * k).ceil() as i32 + 2).min(clip.y1));
    for py in y0..y1 {
        for px in x0..x1 {
            let p = ((px as f32 + 0.5 - x) / k, (py as f32 + 0.5 - y) / k);
            let d = away(name, p, h, full) * k;
            if d < 0.5 {
                cv.blend(px, py, ink, (0.5 - d).min(1.0));
            }
        }
    }
}

#[cfg(test)]
pub const ALL: [&str; 28] = ["build", "keys", "copy", "mic", "plus", "search", "timer", "wifi", "blue", "night", "hush", "dark", "sun", "sound", "mute", "pause", "play", "next", "stop", "check", "cross", "bolt", "mac", "voice", "pen", "eye", "ears", "none"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sign_that_fills_has_no_seam() {
        for name in ["night", "hush"] {
            // the more it is filled, the more of every pixel is covered: nothing gets lighter between line and filling
            let mut last: Option<Canvas> = None;
            for i in 0..=20 {
                let mut cv = Canvas::new(120, 120);
                draw(&mut cv, name, 6.0, 6.0, 48.0, 3.0, 0xFFFF_FFFF, i as f32 / 20.0);
                if let Some(was) = &last {
                    let worse = cv.px.iter().zip(was.px.iter()).filter(|(a, b)| (*a & 255) + 1 < (*b & 255)).count();
                    assert_eq!(worse, 0, "{name} at {i}");
                }
                last = Some(cv);
            }
            // and full: inside its edge every pixel is whole
            let cv = last.unwrap();
            let h = 1.5 * 24.0 / 48.0;
            let holes = (0..120 * 120).filter(|i| {
                let p = (((i % 120) as f32 + 0.5 - 12.0) / 4.0, ((i / 120) as f32 + 0.5 - 12.0) / 4.0);
                away(name, p, h, 1.0) < -0.2 && cv.px[*i] & 255 != 255
            }).count();
            assert_eq!(holes, 0, "{name}");
        }
    }

    /// `cargo test -p topedge -- --ignored sheet`: all of them, off and on, in three sizes, for the eye.
    #[test]
    #[ignore]
    fn sheet() {
        let n = ALL.len() - 1;
        let (w, h) = (n * 110, 420);
        let mut cv = Canvas::new(w, h);
        cv.fill(cv.bounds(), 0xFF00_0000);
        for (i, name) in ALL.iter().take(n).enumerate() {
            let x = 8.0 + 55.0 * i as f32;
            draw(&mut cv, name, x, 8.0, 40.0, 3.0, 0xFFFF_FFFF, if *name == "eye" { 1.0 } else { 0.0 });
            draw(&mut cv, name, x, 58.0, 40.0, 3.0, 0xFFFF_FFFF, if *name == "eye" { 0.4 } else { 1.0 });
            draw(&mut cv, name, x + 7.0, 112.0, 26.0, 1.9, 0xFFFF_FFFF, if *name == "eye" { 1.0 } else { 0.0 });
            draw(&mut cv, name, x + 10.0, 150.0, 20.0, 1.7, 0xFFFF_FFFF, 1.0);
        }
        let mut out = format!("P6 {w} {h} 255\n").into_bytes();
        cv.px.iter().for_each(|p| out.extend([(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
        std::fs::write(std::env::var("SHEET").unwrap_or("/tmp/signs.ppm".into()), out).unwrap();
    }
}
