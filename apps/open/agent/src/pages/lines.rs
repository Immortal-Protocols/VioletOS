//! The sign in a white round key. What one can do there changes while one writes and while she answers, and one sign goes as the next one comes: the bars of the voice, the arrow that sends, the square that stops,
//! the cross that ends a talk. (28 December, the owner, of the lines that turned into each other: "the voice icon to the arrow should just have a soft nice scale or something, pop in but subtle, but I don't like the
//! morph animation".)
//!
//! - The one that goes gets smaller, to seven tenths, and is away in 0.10 s. The one that comes begins when the other is half gone, at seven tenths of its size, and is there 0.16 s later; it passes its size by less
//!   than three hundredths, once. Nothing is out of focus, and the key itself does not move.
//! - Each sign goes from as much of it as there is (`Turning`): a letter that is written and taken back at once turns the sign back on its way.
//! - It is drawn once, as every sign is, and that picture gets larger: at rest it is that sign to the pixel.
//!
//! The microphone becomes the wave as it begins to hear (`hears`), and nothing of it breaks or turns: **its body stays and is the middle bar**, its foot is drawn up into the bow, the bow opens there and is drawn up into its two
//! ends, and those are the bars beside the middle one: they stood there already. Only the outer two grow from nothing. Back it goes the same way. (28 December, the owner: "the dictation icon morphing doesn't look that nice". It broke into two halves then, and in ten of the pictures between there were five
//! beans, neither a microphone nor a wave.)
use super::*;
use fp::{carried::Mask, spring::{spring, Motion}, tokens::Spring};
use std::f32::consts::FRAC_PI_2;

/// The microphone is the wave in a quarter of a second (nine tenths of it), and never passes that: the spring's three poles (spring.rs) set it off from nothing, and it brakes steadily. (It was 0.30 with a swing: the dots
/// went too far apart, and back.)
pub const TURNS: Spring = spring(0.40, 1.);

/// The signs there are; the last one is none: the last word is still on its way, and the small ring turns there.
const SIGNS: [&str; 5] = ["voice", "up", "stop", "x", ""];
/// A sign that is not there is so large; one that goes is away in so long (s); one that comes waits until there is no more than this of the other.
const SMALL: f32 = 0.7;
const GOES: f32 = 0.10;
const HALF: f32 = 0.5;
const COMES: Spring = spring(0.34, 0.62);

/// A sign, and those before it as far as they are still there.
#[derive(Clone, Copy)]
pub struct Turning {
    is: usize,
    /// How much there is of each (0 to 1, and a little more as it passes its size), and how large its box and how thick its lines are (points).
    there: [Motion; SIGNS.len()],
    looks: [(f32, f32); SIGNS.len()],
    /// When it was moved last, while something of it is on its way; and since when it is this sign.
    at: Option<Instant>,
    since: Option<Instant>,
}
fn number(sign: &str) -> usize {
    SIGNS.iter().position(|s| *s == sign).unwrap_or(SIGNS.len() - 1)
}
impl Turning {
    /// This sign, and none before it.
    pub fn of(sign: &str, look: (f32, f32)) -> Turning {
        let is = number(sign);
        Turning { is, there: std::array::from_fn(|i| Motion::at(f32::from(u8::from(i == is)))), looks: [look; SIGNS.len()], at: None, since: None }
    }
    pub fn is(&self) -> &'static str {
        SIGNS[self.is]
    }
    /// From now on it is this one.
    pub fn turn(&mut self, sign: &str, look: (f32, f32), now: Instant) {
        let to = number(sign);
        if self.is != to {
            (self.is, self.since) = (to, Some(now));
            self.looks[to] = look;
            self.at = self.at.or(Some(now));
        }
    }
    /// One picture further. True while it is on its way.
    pub fn step(&mut self, now: Instant) -> bool {
        let Some(at) = self.at.replace(now) else {
            self.at = None;
            return false;
        };
        let dt = now.saturating_duration_since(at).as_secs_f32();
        let mut others = 0f32;
        for (_, m) in self.there.iter_mut().enumerate().filter(|(i, _)| *i != self.is) {
            m.set((m.value - dt / GOES).max(0.));
            others = others.max(m.value);
        }
        let own = &mut self.there[self.is];
        if own.value > 0. || others <= HALF {
            own.target = 1.;
            own.step(dt, &COMES, 0.004);
        }
        if own.value == 1. && others == 0. {
            self.at = None;
        }
        true
    }
    #[cfg(test)]
    pub fn moves(&self) -> bool {
        self.at.is_some()
    }
    /// It has been this sign for so many seconds. (One that never turned: for ever.)
    pub fn stood(&self, now: Instant) -> f32 {
        self.since.map_or(f32::MAX, |at| now.saturating_duration_since(at).as_secs_f32())
    }
    /// How much there is of the small ring that turns, where there is no sign.
    pub fn waits(&self) -> f32 {
        self.there[SIGNS.len() - 1].value.clamp(0., 1.)
    }
}

/// `k` of a sign in the middle of `at`, its box and its lines as large as `look` says.
fn one(p: &mut Pen, sign: &'static str, look: (f32, f32), k: f32, at: Box4, ink: u32) {
    if sign.is_empty() || k <= 0. {
        return;
    }
    if k == 1. {
        return p.sign_in(sign, at, look.0, look.1, ink);
    }
    let s = fp::SCALE;
    // (its picture stands round the canvas's corner, and is carried from there to the middle of the key)
    let half = look.0 / 2.;
    let its = Mask::of(fp::bounds(-half - 2., -half - 2., look.0 + 4., look.0 + 4.), |cv, dx, dy| crate::signs::draw(cv, sign, dx as f32 / s - half, dy as f32 / s - half, look.0, look.1, WHITE));
    let to = [(at.0 + at.2 / 2.) * s, (at.1 + p.down + at.3 / 2.) * s];
    its.lay_sized(p.cv, [0.; 2], SMALL + (1. - SMALL) * k, to, k.min(1.) * p.seen, ink);
}
/// The sign as it is at this moment, in the middle of `at`, `size` times as large: under a finger it gives in with its key.
pub fn draw(p: &mut Pen, sign: &Turning, at: Box4, size: f32, ink: u32) {
    for (i, m) in sign.there.iter().enumerate() {
        one(p, SIGNS[i], (sign.looks[i].0 * size, sign.looks[i].1 * size), m.value, at, ink);
    }
}
/// The key goes from one place to another, and is `k` of the way there: the sign `from` it had, that goes, and the one it has there.
pub fn draw_between(p: &mut Pen, (from, look): (&'static str, (f32, f32)), to: &Turning, k: f32, at: Box4, size: f32, ink: u32) {
    let of = |look: (f32, f32)| (look.0 * size, look.1 * size);
    let end = to.looks[to.is];
    if from == to.is() {
        return one(p, from, of((menus::between(look.0, end.0, k), menus::between(look.1, end.1, k))), 1., at, ink);
    }
    let (goes, comes) = (1. - menus::part(k, 0., 0.4), menus::part(k, 0.2, 1.));
    one(p, from, of(look), goes, at, ink);
    for (i, m) in to.there.iter().enumerate() {
        one(p, SIGNS[i], of(to.looks[i]), m.value * comes, at, ink);
    }
}

/// How much of each pixel is covered, by whatever covers most of it.
struct Cover {
    at: (i32, i32),
    w: usize,
    px: Vec<u8>,
}
impl Cover {
    /// Room for what lies at most `reach` from `middle` (device pixels).
    fn new(middle: (f32, f32), reach: f32) -> Cover {
        let from = ((middle.0 - reach).floor() as i32, (middle.1 - reach).floor() as i32);
        let w = (2. * reach).ceil() as usize + 2;
        Cover { at: from, w, px: vec![0; w * w] }
    }
    /// `far` says how far outside a point is (less than nothing: inside), asked in the box from `a` to `b` and a pixel round it.
    fn add(&mut self, a: (f32, f32), b: (f32, f32), far: impl Fn(f32, f32) -> f32) {
        let most = self.w as i32;
        let span = |a: f32, b: f32, at: i32| ((a - 1.).floor() as i32 - at).clamp(0, most)..((b + 1.).ceil() as i32 - at).clamp(0, most);
        for y in span(a.1, b.1, self.at.1) {
            for x in span(a.0, b.0, self.at.0) {
                let d = far((x + self.at.0) as f32 + 0.5, (y + self.at.1) as f32 + 0.5);
                let px = &mut self.px[y as usize * self.w + x as usize];
                *px = (*px).max(((0.5 - d).clamp(0., 1.) * 255. + 0.5) as u8);
            }
        }
    }
    /// A line from `a` to `b` with round ends, `r` to each side.
    fn line(&mut self, a: (f32, f32), b: (f32, f32), r: f32) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let long = (dx * dx + dy * dy).max(1e-9);
        self.add((a.0.min(b.0) - r, a.1.min(b.1) - r), (a.0.max(b.0) + r, a.1.max(b.1) + r), |x, y| {
            let t = (((x - a.0) * dx + (y - a.1) * dy) / long).clamp(0., 1.);
            (x - a.0 - t * dx).hypot(y - a.1 - t * dy) - r
        });
    }
    fn lay(&self, cv: &mut Canvas, ink: u32) {
        for (row, y) in self.px.chunks_exact(self.w).zip(self.at.1..) {
            cv.blend_row(self.at.0, y, row, ink);
        }
    }
}

/// How large the microphone stands in its key, and how thick its lines are (points).
const MIC: (f32, f32) = (22., 1.65);
/// On its field of 24, from the middle of that: its body (half as wide and half as high as its line goes, and how far up its middle is), its bow (how round, and how far up the middle of that is), and where its foot ends.
const BODY: (f32, f32, f32) = (3.1, 5.45, -2.85);
const BOW: (f32, f32) = (6.6, -0.3);
const FOOT: f32 = 8.3;
/// What happens when, on the way from the microphone (0) to the wave (1): its foot is drawn in, its bow after that, and as that is short it gets as thick as a bar; the body is as slim as one
/// from then on; the outer two grow from here to there.
const FOOT_IN: f32 = 0.14;
const BOW_IN: (f32, f32) = (0.14, 0.72);
const THICK: (f32, f32) = (0.40, 0.86);
const SLIM: f32 = 0.62;
const OUTER: (f32, f32) = (0.40, 1.);
/// The microphone in the middle of `at`, `k` of the way to five bars `apart` from each other, each as wide and as high as `bars` says (points).
pub fn hears(p: &mut Pen, at: Box4, k: f32, bars: [(f32, f32); 5], apart: f32, ink: u32) {
    let s = fp::SCALE;
    let middle = ((at.0 + at.2 / 2.) * s, (at.1 + p.down + at.3 / 2.) * s);
    let mut cover = Cover::new(middle, (2. * apart + MIC.0 / 2.) * s);
    let on = |x: f32, y: f32| (middle.0 + x * s, middle.1 + y * s);
    let (of, line, k) = (MIC.0 / 24., MIC.1 / 2., k.clamp(0., 1.));
    let part = |from: f32, to: f32| ((k - from) / (to - from)).clamp(0., 1.);
    // ---- the body: one round shape from the first picture to the last. It gets slim, so there is no room left in it, and as high as its bar
    let slim = part(0., SLIM);
    let half = (menus::between(BODY.0 * of + line, bars[2].0 / 2., slim), menus::between(BODY.1 * of + line, bars[2].1.max(bars[2].0) / 2., k));
    let thick = menus::between(2. * line, half.0.max(2. * line) + 0.5, slim);
    let (_, y) = on(0., BODY.2 * of * (1. - k));
    let long = (half.1 - half.0).max(0.) * s;
    cover.add((middle.0 - half.0 * s, y - half.1 * s), (middle.0 + half.0 * s, y + half.1 * s), |px, py| {
        let far = (px - middle.0).hypot(((py - y).abs() - long).max(0.)) - half.0 * s;
        far.max(-far - thick * s)
    });
    // ---- the foot, up into the bow
    let foot = part(0., FOOT_IN);
    if foot < 1. {
        cover.line(on(0., (BOW.0 + BOW.1) * of), on(0., menus::between(FOOT, BOW.0 + BOW.1, foot) * of), line * s);
    }
    // ---- the bow opens there, and each half of it is drawn up into its end: that is a bar of the wave
    let goes = part(BOW_IN.0, BOW_IN.1);
    for (i, side) in [(1, -1f32), (3, 1.)] {
        let (wide, high) = bars[i];
        let r = menus::between(line, wide / 2., part(THICK.0, THICK.1)) * s;
        let up = (high - wide).max(0.) / 2. * k;
        // (a point of its half, `u` of the way from the end to the foot)
        let point = |u: f32| {
            let (sin, cos) = (FRAC_PI_2 * u * (1. - goes)).sin_cos();
            let along = menus::between(-up, up, u);
            on(side * menus::between(BOW.0 * of * cos, apart, k), menus::between((BOW.1 + BOW.0 * sin) * of, along, k))
        };
        (0..16).for_each(|n| cover.line(point(n as f32 / 16.), point((n + 1) as f32 / 16.), r));
    }
    // ---- the outer two, each in its place
    let there = part(OUTER.0, OUTER.1);
    for i in [0, 4].into_iter().filter(|_| there > 0.) {
        let (wide, high) = bars[i];
        let (x, up) = ((i as f32 - 2.) * apart, (high - wide).max(0.) / 2. * there);
        cover.line(on(x, -up), on(x, up), wide / 2. * there * s);
    }
    let ink = p.ink(ink);
    cover.lay(p.cv, ink);
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOOK: (f32, f32) = (22., 1.8);
    const KEY: Box4 = (8., 8., 44., 44.);

    fn page() -> Canvas {
        let mut c = Canvas::new(120, 120);
        c.fill(c.bounds(), WHITE);
        c
    }
    fn drawn(f: &Typography, sign: &Turning) -> Canvas {
        let (view, mut c) = (View::new(), page());
        draw(&mut Pen::new(&mut c, f, &view, Instant::now(), false), sign, KEY, 1., BLACK);
        c
    }
    /// The most one pixel of them differs.
    fn apart(a: &Canvas, b: &Canvas) -> u32 {
        a.px.iter().zip(b.px.iter()).map(|(a, b)| (a & 255).abs_diff(b & 255)).max().unwrap()
    }
    /// The sheet of all ways, picture by picture, with AGENT_SCREEN_OUT.
    fn picture(name: &str, shots: &[Canvas]) {
        let Ok(dir) = std::env::var("AGENT_SCREEN_OUT") else { return };
        let (w, h) = (120 * shots.len(), 120);
        let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
        for y in 0..h {
            for c in shots {
                out.extend(c.px[y * 120..(y + 1) * 120].iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
            }
        }
        std::fs::write(format!("{dir}/lines-{name}.ppm"), out).unwrap();
    }

    /// At rest they are the signs as every other sign is drawn, to the pixel, and so they are in the last picture of the way.
    #[test]
    fn a_sign_goes_and_the_next_one_comes() {
        let f = Typography::load();
        for (from, to) in SIGNS.iter().flat_map(|a| SIGNS.iter().map(move |b| (*a, *b))).filter(|(a, b)| a != b) {
            let begin = Instant::now();
            let mut t = Turning::of(from, LOOK);
            for sign in [from, to].into_iter().filter(|s| !s.is_empty()) {
                let mut own = page();
                crate::signs::draw(&mut own, sign, 19., 19., LOOK.0, LOOK.1, BLACK);
                assert_eq!(apart(&own, &drawn(&f, &Turning::of(sign, LOOK))), 0, "{sign}");
            }
            t.turn(to, LOOK, begin);
            assert_eq!(apart(&drawn(&f, &t), &drawn(&f, &Turning::of(from, LOOK))), 0, "{from} to {to} begins where it was");
            let of = |t: &Turning, s: &str| t.there[number(s)].value;
            let (mut shots, mut n, mut most, mut whole) = (vec![drawn(&f, &t)], 0, 0f32, 0);
            while t.moves() {
                n += 1;
                t.step(begin + Duration::from_secs_f32(n as f32 / 60.));
                let (goes, comes) = (of(&t, from), of(&t, to));
                assert!(comes == 0. || goes <= HALF, "{from} to {to}, picture {n}: {goes} of the one is there as the other one comes");
                assert!(n < 7 || goes == 0., "{from} to {to}, picture {n}: it is away after a tenth of a second");
                if comes >= 1. && whole == 0 {
                    whole = n;
                }
                most = most.max(comes);
                shots.push(drawn(&f, &t));
                assert!(n < 40, "{from} to {to} never comes to rest");
            }
            assert!((11..=15).contains(&whole), "{from} to {to}: it is there after {whole} pictures");
            // (it passes its size, by less than four hundredths)
            let size = SMALL + (1. - SMALL) * most;
            assert!((1.01..1.04).contains(&size), "{from} to {to}: {size}");
            let last = &shots[shots.len() - 1];
            assert_eq!(apart(last, &drawn(&f, &Turning::of(to, LOOK))), 0, "{from} to {to}: the last picture of the way is the one at rest");
            assert!(apart(last, &shots[shots.len() - 2]) < 14, "{from} to {to}: {} in the last picture", apart(last, &shots[shots.len() - 2]));
            picture(&format!("{}-{}", if from.is_empty() { "none" } else { from }, if to.is_empty() { "none" } else { to }), &shots);
        }
    }

    /// One letter, and it is taken back at once: the sign turns round where it is, whenever that is, and no sign is there or away at once.
    #[test]
    fn it_turns_back_on_its_way() {
        for back in 2..16 {
            let begin = Instant::now();
            let at = |n: usize| begin + Duration::from_secs_f32(n as f32 / 60.);
            let mut t = Turning::of("voice", LOOK);
            t.turn("up", LOOK, begin);
            let mut was = t.there.map(|m| m.value);
            for n in 1..60 {
                if n == back {
                    t.turn("voice", LOOK, at(n - 1));
                }
                t.step(at(n));
                let is = t.there.map(|m| m.value);
                assert!(is.iter().zip(&was).all(|(a, b)| (a - b).abs() < 0.21), "back at {back}, picture {n}: {was:?} to {is:?}");
                was = is;
            }
            assert!(!t.moves() && was == [1., 0., 0., 0., 0.] && t.is() == "voice", "{was:?}");
        }
    }

    /// The key goes from the field to the bar one talks with: both ends are the sign of that end, and between them there is never much of both.
    #[test]
    fn on_the_way_to_another_place_one_goes_and_the_other_comes() {
        let f = Typography::load();
        let at = |from: &'static str, to: &str, k: f32| {
            let (view, mut c) = (View::new(), page());
            draw_between(&mut Pen::new(&mut c, &f, &view, Instant::now(), false), (from, LOOK), &Turning::of(to, (24., 1.8)), k, KEY, 1., BLACK);
            c
        };
        for (from, to) in [("voice", "x"), ("up", "stop"), ("stop", "stop"), ("", "x")] {
            assert_eq!(apart(&at(from, to, 0.), &drawn(&f, &Turning::of(from, LOOK))), 0, "{from} to {to}");
            assert_eq!(apart(&at(from, to, 1.), &drawn(&f, &Turning::of(to, (24., 1.8)))), 0, "{from} to {to}");
        }
    }

    /// The microphone is the sign it always was, becomes five dots, and no picture on that way is far from the one before it. Its body is there in every one of them, whole and in the middle, and only gets smaller; what else there is
    /// of the microphone goes before the outer dots come.
    #[test]
    fn the_microphone_becomes_the_wave() {
        let (f, view, now) = (Typography::load(), View::new(), Instant::now());
        let shots: Vec<Canvas> = (0..=20).map(|n| {
            let mut c = page();
            hears(&mut Pen::new(&mut c, &f, &view, now, false), KEY, n as f32 / 20., [(4., 4.); 5], 6.5, BLACK);
            c
        }).collect();
        picture("mic", &shots);
        // (and as it is on the glass, a picture every 60th of a second: there, a voice, and back)
        let (mut m, mut film, begin) = (Motion::at(0.), Vec::new(), now);
        for n in 0..72 {
            let at = begin + Duration::from_secs_f32(n as f32 / 60.);
            m.aim_at(f32::from(u8::from(n < 44)), at);
            m.advance(at, &TURNS, 0.002);
            let voice = if (20..56).contains(&n) { ((n - 20) as f32 * 0.35).sin().max(0.) } else { 0. };
            let mut c = page();
            hears(&mut Pen::new(&mut c, &f, &view, now, false), KEY, m.value, [0.5, 0.8, 1., 0.8, 0.5].map(|b| (4., 4. + 10. * b * voice)), 6.5, BLACK);
            film.push(c);
        }
        picture("mic-film", &film);
        let mut own = page();
        crate::signs::draw(&mut own, "mic", 19., 19., MIC.0, MIC.1, BLACK);
        assert!(apart(&own, &shots[0]) <= 16, "the microphone: {}", apart(&own, &shots[0]));
        for w in shots.windows(2) {
            let moved = w[0].px.iter().zip(w[1].px.iter()).map(|(a, b)| (a & 255).abs_diff(b & 255)).sum::<u32>() as f32 / 255.;
            assert!(moved < 110., "{moved}");
        }
        // (its body: what is dark in the middle column is one piece under the open middle of it, and as wide as it is high at the end)
        let mut was = f32::MAX;
        // (and it falls into no more pieces than the microphone and the wave have between them: the bow's halves, the body, and in the end the two outer ones)
        let pieces = |c: &Canvas| {
            let mut seen: Vec<bool> = c.px.iter().map(|p| p & 255 > 110).collect();
            let mut n = 0;
            for i in 0..seen.len() {
                let mut next = vec![i];
                n += usize::from(!seen[i]);
                while let Some(i) = next.pop() {
                    if !std::mem::replace(&mut seen[i], true) {
                        next.extend([i - 1, i + 1, i - 120, i + 120, i - 121, i - 119, i + 119, i + 121]);
                    }
                }
            }
            n
        };
        let all: Vec<usize> = shots.iter().map(&pieces).collect();
        assert!(all[0] == 2 && all[20] == 5 && all.windows(2).all(|w| w[1] >= w[0]), "{all:?}");
        for (n, c) in shots.iter().enumerate() {
            let dark = |x: usize, y: usize| c.px[y * 120 + x] & 255 < 128;
            // (from the outer edge of the body on the one side to that on the other, on the line where it is widest)
            let y = 60 - (2.61 * 2. * (1. - n as f32 / 20.)).round() as usize;
            let (left, right) = ((44..60).find(|x| (*x..56).all(|x| dark(x, y)) || dark(*x, y) && *x >= 52).unwrap(), (60..76).rev().find(|x| dark(*x, y) && *x <= 67).unwrap());
            let wide = (right - left + 1) as f32;
            assert!(wide <= was + 1. && (left + right).abs_diff(119) <= 1, "picture {n}: the body from {left} to {right}");
            was = wide;
            assert!(n < 11 || (55..66).all(|y| dark(59, y) || (y as f32 - 60.).abs() > 2.), "picture {n}: it is full");
        }
        // (five of them, 4 across and evenly apart, on the line of the key's middle)
        let line = &shots[20].px[60 * 120..61 * 120];
        let dark: Vec<usize> = (0..120).filter(|x| line[*x] & 255 < 128).collect();
        let dots = 1 + dark.windows(2).filter(|w| w[1] - w[0] > 1).count();
        assert!(dots == 5 && (36..=42).contains(&dark.len()), "{dark:?}");
    }

    /// What it costs, for a look at it (`--nocapture`): a phone is some fifteen times slower.
    #[test]
    fn what_a_turning_sign_costs() {
        let (f, view, now) = (Typography::load(), View::new(), Instant::now());
        let mut c = page();
        let mut p = Pen::new(&mut c, &f, &view, now, false);
        let begin = Instant::now();
        for n in 0..200 {
            draw_between(&mut p, ("voice", LOOK), &Turning::of("up", LOOK), n as f32 / 200., KEY, 1., BLACK);
        }
        println!("a sign that turns: {:?} a picture", begin.elapsed() / 200);
        let begin = Instant::now();
        for n in 0..200 {
            hears(&mut p, KEY, n as f32 / 200., [(4., 4.); 5], 6.5, BLACK);
        }
        println!("the microphone: {:?} a picture", begin.elapsed() / 200);
    }
}
