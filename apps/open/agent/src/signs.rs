//! The line signs of the agent's screens, from the design's own paths (companion/mac/taste/os-store/v8/parts.js `P7`, and v12/signs.js `SG12` where that has them): 24 on
//! 24, one stroke with round ends. Each is worked out once for its size as coverage, then laid down in any ink.
use std::{cell::RefCell, rc::Rc};
use violet::{faceplate::{line, SCALE}, Canvas, Color};

/// The strokes of a sign as path data; `#` before one: it is filled as well.
fn paths(name: &str) -> &'static [&'static str] {
    match name {
        "left" => &["M14.5 5.5L8 12l6.5 6.5"],
        "right" => &["M9.5 5.5L16 12l-6.500 6.500"],
        "plus" => &["M12 5v14M5 12h14"],
        "x" => &["M6.500 6.500l11 11M17.500 6.500l-11 11"],
        "check" => &["M5.200 12.500l4.500 4.500L18.800 7.700"],
        "up" => &["M12 19V5.300M6 11.200l6-6 6 6"],
        "search" => &["M17.1 10.8a6.300 6.300 0 1 1-12.600 0a6.300 6.300 0 1 1 12.600 0Z", "M15.600 15.600L20 20"],
        "get" => &["M12 4.500v11M7 11l5 5 5-5M5 20h14"],
        // (once more: a round that runs straight into the corner of its head, which stands even on both sides of it)
        "turn" => &["M20.500 4.300v4.600h-4.600", "M20.500 8.900L17.700 6.100A8.200 8.200 0 1 0 20 13.800"],
        // (two that come out of one, as at the thumb and on Home: topedge/src/signs.rs)
        "fork" => &[
            "M9.100 6.400a2.300 2.300 0 1 1-4.600 0a2.300 2.300 0 1 1 4.600 0z",
            "M19.500 6.400a2.300 2.300 0 1 1-4.600 0a2.300 2.300 0 1 1 4.600 0z",
            "M14.300 17.600a2.300 2.300 0 1 1-4.600 0a2.300 2.300 0 1 1 4.600 0z",
            "M6.800 8.700v.9a2.900 2.900 0 0 0 2.900 2.900h4.600a2.900 2.900 0 0 0 2.900-2.900v-.9M12 12.500v2.800",
        ],
        "chats" => &["M4.500 8.300h15M4.500 15.700h9.500"],
        "new" => &["M19.300 12.700V17a2.500 2.500 0 0 1-2.500 2.500H7A2.500 2.500 0 0 1 4.500 17V7.200A2.500 2.500 0 0 1 7 4.700h4.300", "M10 14l.6-2.600L17.900 4.100a1.450 1.450 0 0 1 2.100 2.100l-7.400 7.300z"],
        "qr" => &[
            "M6.100 4.500h2.800a1.600 1.600 0 0 1 1.600 1.600v2.800a1.600 1.600 0 0 1-1.600 1.600h-2.800a1.600 1.600 0 0 1-1.600-1.600v-2.800a1.600 1.600 0 0 1 1.600-1.600z",
            "M15.100 4.500h2.800a1.600 1.600 0 0 1 1.600 1.600v2.800a1.600 1.600 0 0 1-1.600 1.600h-2.800a1.600 1.600 0 0 1-1.600-1.600v-2.800a1.600 1.600 0 0 1 1.600-1.600z",
            "M6.100 13.500h2.800a1.600 1.600 0 0 1 1.600 1.600v2.800a1.600 1.600 0 0 1-1.600 1.600h-2.800a1.600 1.600 0 0 1-1.600-1.600v-2.800a1.600 1.600 0 0 1 1.600-1.600z",
            "M13.800 13.800h2.200v2.200M19.300 13.800v2.700M13.800 19.300h2.700M19.300 19.200v.1",
        ],
        "mic" => &["M12 3.700a3.100 3.100 0 0 1 3.100 3.100v4.700a3.100 3.100 0 0 1-6.200 0V6.800a3.100 3.100 0 0 1 3.100-3.100z", "M5.400 11.700a6.600 6.600 0 0 0 13.200 0M12 18.300v2"],
        "voice" => &["M4.600 10.700v2.600M8.300 8v8M12 5v14M15.700 8v8M19.400 10.700v2.600"],
        "stop" => &["#M9.600 7.600h4.800a2 2 0 0 1 2 2v4.800a2 2 0 0 1-2 2h-4.800a2 2 0 0 1-2-2v-4.800a2 2 0 0 1 2-2z"],
        "star" => &["M12 4l2.500 5.200 5.700.8-4.100 4 1 5.700-5.100-2.700L6.900 19.700l1-5.700-4.100-4 5.700-.8z"],
        "app" => &[
            "M6.400 4.500h2.500a1.900 1.900 0 0 1 1.900 1.900v2.500a1.900 1.900 0 0 1-1.900 1.900h-2.500a1.900 1.900 0 0 1-1.900-1.900v-2.500a1.900 1.900 0 0 1 1.900-1.900z",
            "M15.100 4.500h2.500a1.900 1.900 0 0 1 1.900 1.900v2.500a1.900 1.900 0 0 1-1.900 1.900h-2.500a1.900 1.900 0 0 1-1.900-1.900v-2.500a1.900 1.900 0 0 1 1.900-1.900z",
            "M6.400 13.200h2.500a1.900 1.900 0 0 1 1.900 1.900v2.500a1.900 1.900 0 0 1-1.900 1.900h-2.500a1.900 1.900 0 0 1-1.900-1.900v-2.500a1.900 1.900 0 0 1 1.900-1.900z",
            "M16.350 13.400v6M13.350 16.400h6",
        ],
        // (these two and "turn" are one family, under an answer: the same weight, the same room between two lines, and as large as the eye takes them for)
        "copy" => &["M12.100 8.900h5.200a3.100 3.100 0 0 1 3.100 3.100v5.300a3.100 3.100 0 0 1-3.100 3.100h-5.200a3.100 3.100 0 0 1-3.100-3.100v-5.300a3.100 3.100 0 0 1 3.100-3.100z", "M5.700 15.050A2.700 2.700 0 0 1 3.600 12.400V6.700A3.100 3.100 0 0 1 6.700 3.600h5.700a2.700 2.700 0 0 1 2.650 2.100"],
        "sound" => &["M3.500 10.300a1.200 1.200 0 0 1 1.200-1.200h2.300L10.900 5.700a.8 .8 0 0 1 1.330.600v11.400a.8 .8 0 0 1-1.330.600L7 14.900h-2.300a1.200 1.200 0 0 1-1.200-1.200z", "M15.900 9.300a4.100 4.100 0 0 1 0 5.400M18.500 6.700a7.900 7.900 0 0 1 0 10.600"],
        "photo" => &["M6.800 5.500h10.400a2.800 2.800 0 0 1 2.800 2.800v7.400a2.800 2.800 0 0 1-2.800 2.800h-10.400a2.800 2.800 0 0 1-2.800-2.800v-7.400a2.800 2.800 0 0 1 2.800-2.800z", "M10.500 10.300a1.500 1.500 0 1 1-3 0a1.500 1.500 0 1 1 3 0z", "M4.500 16.500l4.300-3.800 3 2.600 3.600-3.600 4.300 4"],
        "screen" => &["M9.800 3.700h4.400a2.800 2.800 0 0 1 2.800 2.800v11a2.800 2.800 0 0 1-2.800 2.800h-4.400a2.800 2.800 0 0 1-2.800-2.800v-11a2.800 2.800 0 0 1 2.800-2.800z", "M10.900 17.300h2.200"],
        "wifi" => &["M3.800 9.700a11.800 11.800 0 0 1 16.400 0M6.900 13a7.300 7.300 0 0 1 10.200 0M12 17.600h.1"],
        "bin" => &["M4.700 7h14.600", "M9.200 7V5.900a1.700 1.700 0 0 1 1.700-1.700h2.200a1.700 1.700 0 0 1 1.700 1.700V7", "M6.500 7l.8 10.700a2.300 2.300 0 0 0 2.300 2.100h4.800a2.300 2.300 0 0 0 2.300-2.100L17.500 7", "M10.200 11.200v4.400M13.800 11.200v4.400"],
        "cam" => &["M8.500 6.500L10 4.500h4l1.500 2H18A2.500 2.500 0 0 1 20.500 9v8a2.500 2.500 0 0 1-2.500 2.500H6A2.500 2.500 0 0 1 3.500 17V9A2.500 2.500 0 0 1 6 6.500z", "M15.500 13a3.500 3.500 0 1 1-7 0a3.500 3.500 0 1 1 7 0z"],
        _ => &[],
    }
}

/// The numbers and letters of path data, one after the other.
struct Data<'a>(&'a [u8]);
impl Data<'_> {
    fn skip(&mut self) {
        while self.0.first().is_some_and(|b| matches!(b, b' ' | b',')) {
            self.0 = &self.0[1..];
        }
    }
    fn letter(&mut self) -> Option<u8> {
        self.skip();
        let b = *self.0.first().filter(|b| b.is_ascii_alphabetic())?;
        self.0 = &self.0[1..];
        Some(b)
    }
    fn number(&mut self) -> Option<f32> {
        self.skip();
        let (mut n, mut point) = (0, false);
        while let Some(&b) = self.0.get(n) {
            match b {
                b'-' | b'+' if n == 0 => {}
                b'.' if !point => point = true,
                b'0'..=b'9' => {}
                _ => break,
            }
            n += 1;
        }
        let v = std::str::from_utf8(&self.0[..n]).ok()?.parse().ok()?;
        self.0 = &self.0[n..];
        Some(v)
    }
}

type P = (f32, f32);

/// An arc of the ellipse's kind paths have, for circles: from `a` to `b` round a centre of its own, as short straight pieces.
fn arc(out: &mut Vec<P>, a: P, b: P, r: f32, large: bool, sweep: bool) {
    let (dx, dy) = ((a.0 - b.0) / 2., (a.1 - b.1) / 2.);
    let half = dx * dx + dy * dy;
    if half < 1e-9 {
        return;
    }
    let r = r.max(half.sqrt());
    let k = ((r * r - half).max(0.) / half).sqrt() * if large == sweep { -1. } else { 1. };
    let (cx, cy) = ((a.0 + b.0) / 2. + k * dy, (a.1 + b.1) / 2. - k * dx);
    let (from, to) = ((a.1 - cy).atan2(a.0 - cx), (b.1 - cy).atan2(b.0 - cx));
    let turn = std::f32::consts::TAU;
    let way = if sweep { (to - from).rem_euclid(turn) } else { -(from - to).rem_euclid(turn) };
    let n = (way.abs() / 0.16).ceil().max(1.) as usize;
    out.extend((1..=n).map(|i| from + way * i as f32 / n as f32).map(|t| (cx + r * t.cos(), cy + r * t.sin())));
}

/// Path data as lines of straight pieces.
fn lines(data: &str) -> Vec<Vec<P>> {
    let mut d = Data(data.as_bytes());
    let (mut out, mut run): (Vec<Vec<P>>, Vec<P>) = (Vec::new(), Vec::new());
    let (mut at, mut letter): (P, u8) = ((0., 0.), 0);
    loop {
        if let Some(l) = d.letter() {
            letter = l;
            if l.eq_ignore_ascii_case(&b'z') {
                if let Some(&first) = run.first() {
                    run.push(first);
                    at = first;
                }
                continue;
            }
        }
        let own = letter.is_ascii_lowercase();
        let from = if own { at } else { (0., 0.) };
        let point = |d: &mut Data| Some((from.0 + d.number()?, from.1 + d.number()?));
        let next = match letter.to_ascii_lowercase() {
            b'h' => d.number().map(|x| (from.0 + x, at.1)),
            b'v' => d.number().map(|y| (at.0, from.1 + y)),
            b'a' => (|| {
                let (r, _, _) = (d.number()?, d.number()?, d.number()?);
                let (large, sweep) = (d.number()? != 0., d.number()? != 0.);
                let to = point(&mut d)?;
                arc(&mut run, at, to, r, large, sweep);
                Some(to)
            })(),
            _ => point(&mut d),
        };
        let Some(to) = next else { break };
        if letter.eq_ignore_ascii_case(&b'm') {
            out.push(std::mem::take(&mut run));
            // (what follows a move without a letter of its own is a line)
            letter = if own { b'l' } else { b'L' };
        }
        run.push(to);
        at = to;
    }
    out.push(run);
    out.retain(|r| r.len() > 1);
    out
}

/// A sign at a size: its coverage, `side` device pixels across with `PAD` round it.
struct Mask {
    side: usize,
    cover: Vec<u8>,
}
const PAD: i32 = 3;

impl Mask {
    /// `aside`: how far beside a whole pixel its box begins.
    fn new(name: &str, side: f32, width: f32, aside: P) -> Mask {
        let whole = side.ceil() as usize + 2 * PAD as usize;
        let k = side / 24.;
        let mut far = vec![f32::MAX; whole * whole];
        for path in paths(name) {
            let (fill, data) = path.strip_prefix('#').map_or((false, *path), |d| (true, d));
            for run in lines(data) {
                let run: Vec<P> = run.iter().map(|p| (p.0 * k + PAD as f32 + aside.0, p.1 * k + PAD as f32 + aside.1)).collect();
                for (i, far) in far.iter_mut().enumerate() {
                    let p = ((i % whole) as f32 + 0.5, (i / whole) as f32 + 0.5);
                    let mut inside = false;
                    for w in run.windows(2) {
                        let ((ax, ay), (bx, by)) = (w[0], w[1]);
                        let (dx, dy) = (bx - ax, by - ay);
                        let t = (((p.0 - ax) * dx + (p.1 - ay) * dy) / (dx * dx + dy * dy).max(1e-9)).clamp(0., 1.);
                        *far = far.min((p.0 - ax - t * dx).hypot(p.1 - ay - t * dy) - width / 2.);
                        inside ^= (ay > p.1) != (by > p.1) && p.0 < ax + (p.1 - ay) / (by - ay) * dx;
                    }
                    if fill && inside {
                        *far = -1.;
                    }
                }
            }
        }
        Mask { side: whole, cover: far.iter().map(|d| ((0.5 - d).clamp(0., 1.) * 255. + 0.5) as u8).collect() }
    }
}

type Key = (&'static str, u32, u32, [i32; 2]);
thread_local! {
    /// The signs drawn so far: a page has a dozen, each in one or two sizes.
    static MASKS: RefCell<Vec<(Key, Rc<Mask>)>> = const { RefCell::new(Vec::new()) };
}

/// Draw `name` with its box `side` across at (x, y), its line `width` thick (all in points). It lies on whole pixels.
pub fn draw(cv: &mut Canvas, name: &'static str, x: f32, y: f32, side: f32, width: f32, ink: Color) {
    lay(cv, name, [(x * SCALE).round() as i32 * 4, (y * SCALE).round() as i32 * 4], side, width, ink);
}
/// The same to a quarter of a pixel: the sign of a key that gives in or leans under a finger stays in the middle of it. (On whole pixels it went to one side by half of one, and back, with every
/// step it got smaller by.)
pub fn draw_near(cv: &mut Canvas, name: &'static str, x: f32, y: f32, side: f32, width: f32, ink: Color) {
    lay(cv, name, [x, y].map(|v| (v * SCALE * 4.).round() as i32), side, width, ink);
}
/// How far a sign has to go, on its field of 24, for its middle to be in the middle of a round key. (28 December, the owner: the padding of the round back key "is not good". Its arrow stood more than half a point to the left.)
pub fn beside(name: &'static str) -> P {
    thread_local!(static BESIDE: RefCell<Vec<(&'static str, P)>> = const { RefCell::new(Vec::new()) });
    BESIDE.with_borrow_mut(|all| {
        if let Some(b) = all.iter().find(|b| b.0 == name) {
            return b.1;
        }
        let points = paths(name).iter().flat_map(|p| lines(p.trim_start_matches('#'))).flatten();
        let e = points.fold([24f32, 24., 0., 0.], |e, (x, y)| [e[0].min(x), e[1].min(y), e[2].max(x), e[3].max(y)]);
        let by = if e[0] > e[2] { (0., 0.) } else { (12. - (e[0] + e[2]) / 2., 12. - (e[1] + e[3]) / 2.) };
        all.push((name, by));
        by
    })
}
/// Its left and top in quarters of a pixel.
fn lay(cv: &mut Canvas, name: &'static str, at: [i32; 2], side: f32, width: f32, ink: Color) {
    if name == "wifi" {
        // (the phone's one drawing of it, as in the line at the top)
        let [x, y] = at.map(|v| v as f32 / 4. / SCALE);
        return line::wifi_in(cv, x, y, side, ink, line::Wifi::On(3));
    }
    let (side, width) = (side * SCALE, width * SCALE);
    let aside = at.map(|v| v.rem_euclid(4));
    let key = (name, (side * 4.).round() as u32, (width * 8.).round() as u32, aside);
    let mask = MASKS.with_borrow_mut(|all| match all.iter().find(|m| m.0 == key) {
        Some(m) => m.1.clone(),
        None => {
            if all.len() >= 64 {
                all.remove(0);
            }
            all.push((key, Rc::new(Mask::new(name, side, width, (aside[0] as f32 / 4., aside[1] as f32 / 4.)))));
            all[all.len() - 1].1.clone()
        }
    });
    let [x, y] = at.map(|v| v.div_euclid(4) - PAD);
    for (row, line) in mask.cover.chunks_exact(mask.side).enumerate() {
        cv.blend_row(x, y + row as i32, line, ink);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [&str; 25] = ["bin", "wifi", "left", "right", "plus", "x", "check", "up", "search", "get", "turn", "fork", "chats", "new", "qr", "mic", "voice", "stop", "star", "app", "cam", "copy", "sound", "photo", "screen"];

    /// In a round key each stands in the middle: as much room at its left as at its right, over it as under it.
    #[test]
    fn in_a_key_every_sign_stands_in_the_middle() {
        for name in ALL {
            let mut cv = Canvas::new(88, 88);
            cv.fill(cv.bounds(), 0xFF00_0000);
            let (dx, dy) = beside(name);
            draw_near(&mut cv, name, 12. + dx * 20. / 24., 12. + dy * 20. / 24., 20., 1.6, 0xFFFF_FFFF);
            let lit: Vec<(usize, usize)> = (0..88 * 88).filter(|i| cv.px[*i] & 255 > 0x70).map(|i| (i % 88, i / 88)).collect();
            let ends = |of: fn(&(usize, usize)) -> usize| (lit.iter().map(of).min().unwrap(), 87 - lit.iter().map(of).max().unwrap());
            for (a, b) in [ends(|p| p.0), ends(|p| p.1)] {
                assert!(a.abs_diff(b) <= 1, "{name}: {a} and {b} pixels");
            }
        }
    }

    #[test]
    fn every_sign_can_be_read_and_stays_in_its_box() {
        for name in ALL {
            let all: Vec<P> = paths(name).iter().flat_map(|p| lines(p.trim_start_matches('#'))).flatten().collect();
            assert!(all.len() > 2, "{name}");
            assert!(all.iter().all(|p| (2.5..22.).contains(&p.0) && (2.5..22.).contains(&p.1)), "{name}: {all:?}");
        }
        assert!(paths("nothing").is_empty());
    }

    #[test]
    fn a_path_is_read_as_a_browser_reads_it() {
        assert_eq!(lines("M12 5v14M5 12h14"), vec![vec![(12., 5.), (12., 19.)], vec![(5., 12.), (19., 12.)]]);
        assert_eq!(lines("M5 12.5l4.7 4.7L19 7.5")[0][1], (9.7, 17.2));
        // numbers that lean on each other, and the way back to the first point
        assert_eq!(lines("M1 1l.5.5-1 0z"), vec![vec![(1., 1.), (1.5, 1.5), (0.5, 1.5), (1., 1.)]]);
        // half a circle ends where it says and bulges to its side
        let half = &lines("M9 12a3 3 0 0 1 6 0")[0];
        let (last, top) = (half[half.len() - 1], half.iter().map(|p| p.1).fold(f32::MAX, f32::min));
        assert!((last.0 - 15.).abs() < 1e-3 && (last.1 - 12.).abs() < 1e-3 && (top - 9.).abs() < 0.05, "{last:?} {top}");
    }

    /// A key gives in, and its sign with it, a quarter of a point at a time: the sign's middle stays where it is.
    #[test]
    fn a_sign_that_gets_smaller_stays_in_the_middle_of_its_key() {
        for name in ["plus", "stop", "x"] {
            for quarter in 0..8 {
                let side = 22. - quarter as f32 / 4.;
                let mut cv = Canvas::new(120, 120);
                draw_near(&mut cv, name, 30. - side / 2., 30. - side / 2., side, 1.8, 0xffff_ffff);
                let all = |f: fn(i32, i32) -> i32| (0..120 * 120).map(|i| (i % 120, i / 120)).map(|(x, y)| (f(x, y) as f32 + 0.5) * (cv.get(x, y) & 255) as f32).sum::<f32>() / cv.px.iter().map(|p| (p & 255) as f32).sum::<f32>();
                let (x, y) = (all(|x, _| x), all(|_, y| y));
                assert!((x - 60.).abs() < 0.1 && (y - 60.).abs() < 0.1, "{name}, {side} across: its middle is at {x}, {y}");
            }
        }
    }

    #[test]
    fn a_sign_is_as_heavy_as_its_line() {
        let mut cv = Canvas::new(80, 80);
        draw(&mut cv, "plus", 8., 8., 20., 1.6, 0xffff_ffff);
        // the upright of the plus: 3.2 device px across, its middle at 8 + 10
        let across: f32 = (0..80).map(|x| (cv.get(x, 28) & 255) as f32 / 255.).sum();
        assert!((across - 3.2).abs() < 0.3, "{across}");
        assert!(cv.get(36, 36) & 255 == 255 && cv.get(20, 20) & 255 == 0);
        let mut full = Canvas::new(80, 80);
        draw(&mut full, "stop", 8., 8., 24., 1.8, 0xffff_ffff);
        assert!(full.get(40, 40) & 255 == 255, "a stop is filled");
    }
}
