//! The code that pairs the agent with a Mac, in the system's dots (round 26: os/apps/handset.js
//! `pairing` › `code`, os/os.css `.hs-plate[data-mode="code"]` and `.hs-ring`, at a445383).
//!
//! The content and the error correction are the port's own (the pairing address, level M by
//! the standard) with the standard's quiet zone of four modules inside the square. What is new
//! is the drawing: every module a round dot 0.9 of its place across; the three corner marks a
//! rounded frame (7 × 7, corner 2.1) round a rounded core (3 × 3, corner 0.9), the shape of a
//! key. It arrives from the middle outward in ten rings 28 ms apart, each growing from 0.82 of
//! its size and fading in on the exponential curve. A reader still takes it as any code: the
//! dots are large enough to be read as full modules (the test below reads it back with the
//! decoder the camera uses).
use violet::{faceplate::SCALE, Canvas, Color, Rect};

/// The standard's quiet zone round the code, in modules (`n = c.size + 8`).
pub const QUIET: i32 = 4;
/// A module's dot, of its place across (handset.js: `R = 0.45`, a radius).
pub const DOT: f32 = 0.9;
/// A corner mark, outward in: the frame in ink, the paper inside it, the core in ink, each
/// (inset from the mark's corner, side, corner radius) in modules.
const MARK: [(f32, f32, f32); 3] = [(0.0, 7.0, 2.1), (1.0, 5.0, 1.25), (2.0, 3.0, 0.9)];
/// The light plate under the code is this many modules of the screen high (`--fp-u * 3.6`);
/// the code is as high as the plate and square, in its middle.
pub const PLATE_MODULES: f32 = 3.6;

/// How it arrives (`.hs-ring`): ten rings by distance from the middle (a module at distance d
/// is in ring `floor(d / (mid · 1.42) · 10)`, at most the last; the corner marks are the last
/// ring), each starting 28 ms after the one inside it, the first 120 ms after the code is shown,
/// each over 0.5 s from 0.82 of its size and nothing to its size and full.
pub const RINGS: usize = 10;
const REACH: f32 = 1.42;
const DELAY: f32 = 0.12;
const GAP: f32 = 0.028;
const TIME: f32 = 0.5;
const FROM: f32 = 0.82;
/// The exponential curve as os.css writes it for this (`linear(…)`, points evenly over TIME).
const CURVE: [f32; 14] = [0.0, 0.3, 0.51, 0.66, 0.76, 0.83, 0.88, 0.92, 0.94, 0.96, 0.97, 0.98, 0.99, 1.0];

/// Seconds from the code being shown until its last ring has arrived.
pub fn arrival() -> f32 {
    DELAY + GAP * (RINGS - 1) as f32 + TIME
}

/// How far ring `g` has come `t` seconds after the code was shown, 0 to 1.
pub fn ring_progress(g: usize, t: f32) -> f32 {
    let u = ((t - DELAY - GAP * g as f32) / TIME).clamp(0.0, 1.0) * (CURVE.len() - 1) as f32;
    let i = (u.floor() as usize).min(CURVE.len() - 2);
    CURVE[i] + (CURVE[i + 1] - CURVE[i]) * (u - i as f32)
}

/// The modules of the code for `text` (level M), or None when it does not fit a code.
pub struct Code {
    size: i32,
    dark: Vec<bool>,
}

impl Code {
    pub fn new(text: &str) -> Option<Code> {
        let q = qrcodegen::QrCode::encode_text(text, qrcodegen::QrCodeEcc::Medium).ok()?;
        let size = q.size();
        let dark = (0..size * size).map(|i| q.get_module(i % size, i / size)).collect();
        Some(Code { size, dark })
    }

    /// Modules a side (without the quiet zone).
    #[cfg(test)]
    pub fn size(&self) -> i32 {
        self.size
    }

    fn at(&self, x: i32, y: i32) -> bool {
        self.dark[(y * self.size + x) as usize]
    }

    /// In one of the three corner marks (drawn as marks, not as dots).
    fn in_mark(&self, x: i32, y: i32) -> bool {
        let far = self.size - 7;
        (x < 7 && y < 7) || (x >= far && y < 7) || (x < 7 && y >= far)
    }

    /// The ring a module arrives with.
    pub fn ring(&self, x: i32, y: i32) -> usize {
        let mid = (self.size - 1) as f32 / 2.0;
        let d = ((x as f32 - mid).powi(2) + (y as f32 - mid).powi(2)).sqrt();
        ((d / (mid * REACH) * RINGS as f32).floor() as usize).min(RINGS - 1)
    }

    /// Draw it in a square of `side` at (x, y) (logical px), the quiet zone included: the dots
    /// and the marks in `ink`, the marks' paper in `paper` (the plate's own tone). `shown` is
    /// how long ago it was shown (None: it stands, as with reduced motion).
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, cv: &mut Canvas, x: f32, y: f32, side: f32, ink: Color, paper: Color, shown: Option<f32>) {
        let n = (self.size + 2 * QUIET) as f32;
        let m = side * SCALE / n;
        let (ox, oy) = (x * SCALE, y * SCALE);
        let r = DOT / 2.0;
        // each ring grows from the middle of what it holds (`transform-box: fill-box`)
        let mut boxes = [(f32::MAX, f32::MAX, f32::MIN, f32::MIN); RINGS];
        for my in 0..self.size {
            for mx in 0..self.size {
                if self.at(mx, my) && !self.in_mark(mx, my) {
                    let b = &mut boxes[self.ring(mx, my)];
                    let (cx, cy) = (mx as f32 + 0.5, my as f32 + 0.5);
                    *b = (b.0.min(cx - r), b.1.min(cy - r), b.2.max(cx + r), b.3.max(cy + r));
                }
            }
        }
        // the marks are one group, the last ring, round the middle of the code
        let middle = self.size as f32 / 2.0;
        let state = |g: usize, centre: (f32, f32)| -> (f32, f32, (f32, f32)) {
            let p = shown.map_or(1.0, |t| ring_progress(g, t));
            (p, FROM + (1.0 - FROM) * p, centre)
        };
        // a point of the code (modules from its first module) on the screen, in device px,
        // drawn at `scale` round `centre`
        let place = |(px, py): (f32, f32), scale: f32, (cx, cy): (f32, f32)| {
            (ox + (QUIET as f32 + cx + (px - cx) * scale) * m, oy + (QUIET as f32 + cy + (py - cy) * scale) * m)
        };
        for my in 0..self.size {
            for mx in 0..self.size {
                if !self.at(mx, my) || self.in_mark(mx, my) {
                    continue;
                }
                let g = self.ring(mx, my);
                let b = boxes[g];
                let (alpha, scale, centre) = state(g, ((b.0 + b.2) / 2.0, (b.1 + b.3) / 2.0));
                if alpha <= 0.0 {
                    continue;
                }
                let (cx, cy) = place((mx as f32 + 0.5, my as f32 + 0.5), scale, centre);
                dot(cv, cx, cy, r * m * scale, ink, alpha);
            }
        }
        let (alpha, scale, centre) = state(RINGS - 1, (middle, middle));
        if alpha <= 0.0 {
            return;
        }
        let far = (self.size - 7) as f32;
        for (mx, my) in [(0.0, 0.0), (far, 0.0), (0.0, far)] {
            for (i, (inset, s, corner)) in MARK.iter().enumerate() {
                let (x0, y0) = place((mx + inset, my + inset), scale, centre);
                let (x1, y1) = place((mx + inset + s, my + inset + s), scale, centre);
                let frame = Rect::new(x0.round() as i32, y0.round() as i32, x1.round() as i32, y1.round() as i32);
                // the paper is the plate's own tone: drawn whole, it shows the plate through the
                // frame as the group's opacity does
                let (tone, a) = if i == 1 { (paper, 1.0) } else { (ink, alpha) };
                cv.round_rect_alpha(frame, corner * m * scale, tone, a);
            }
        }
    }
}

/// A round dot at (cx, cy) of radius r (device px) in `c` at `alpha`.
fn dot(cv: &mut Canvas, cx: f32, cy: f32, r: f32, c: Color, alpha: f32) {
    if alpha >= 1.0 {
        cv.circle(cx, cy, r, c);
        return;
    }
    let area = Rect::new((cx - r - 1.0).floor() as i32, (cy - r - 1.0).floor() as i32, (cx + r + 1.0).ceil() as i32, (cy + r + 1.0).ceil() as i32).intersect(cv.clip());
    for y in area.y0..area.y1 {
        for x in area.x0..area.x1 {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt() - r;
            cv.blend(x, y, c, alpha * (0.5 - d).clamp(0.0, 1.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str = "violet-agent:1?r=https://example.apps.chariots.sh&k=nif642QP8M59daxr5YLqmjdgUWfZVPTYZFsd-zX23_Y&s=Cgs7s24Ubm5GCft4oiKaZJgeb61R67Vkao0TtA2kv0U&n=Moto";

    /// The code as the pairing screen draws it (pair-code.json: the plate 336 × 292 at (12, 204),
    /// the code its height, in the middle). A reader samples each module near its middle: every
    /// sample reads as the module is, in the middle and a third of a module off it each way, and
    /// what is sampled decodes to the address (the camera's decoder, rqrr, given the samples as
    /// squares: it does not find dotted marks on its own; the Mac's reader, Core Image, reads the
    /// drawing itself: `AGENT_CODE_OUT=… cargo test -p agent dotted`, then the design's
    /// tools/readqr.swift on the picture).
    #[test]
    fn the_dotted_code_reads_back() {
        reads_back(URL);
        // the phone's own relay makes a larger code, finer modules
        reads_back("violet-agent:1?r=https://agent-2af29451c05342fcbb9db79b4df48ce1.apps.chariots.sh&k=nif642QP8M59daxr5YLqmjdgUWfZVPTYZFsd-zX23_Y&s=Cgs7s24Ubm5GCft4oiKaZJgeb61R67Vkao0TtA2kv0U&n=Moto");
    }

    fn reads_back(url: &str) {
        let (paper, ink) = (0xfff1_f0ef, 0xff1e_1e1d);
        let side = violet::faceplate::tokens::module(360.0, 4.0) * PLATE_MODULES;
        let code = Code::new(url).unwrap();
        let mut cv = Canvas::new(720, 1600);
        cv.fill(cv.bounds(), 0xff1e_1e1d);
        cv.round_rect(violet::faceplate::bounds(12.0, 204.0, 336.0, side), 16.0, paper);
        let left = 12.0 + (336.0 - side) / 2.0;
        code.draw(&mut cv, left, 204.0, side, ink, paper, None);
        let grey = |x: f32, y: f32| (cv.get(x as i32, y as i32) >> 8) as u8;
        if let Ok(out) = std::env::var("AGENT_CODE_OUT") {
            let mut pgm = b"P5\n720 1600\n255\n".to_vec();
            pgm.extend((0..1600).flat_map(|y| (0..720).map(move |x| (x, y))).map(|(x, y)| grey(x as f32, y as f32)));
            std::fs::write(out, pgm).unwrap();
        }
        let (n, size) = (code.size() + 2 * QUIET, code.size());
        let m = side * SCALE / n as f32;
        let mut read = vec![false; (size * size) as usize];
        for my in 0..size {
            for mx in 0..size {
                let (cx, cy) = (left * SCALE + (mx + QUIET) as f32 * m + m / 2.0, 204.0 * SCALE + (my + QUIET) as f32 * m + m / 2.0);
                let off = m / 3.0;
                let samples = [(0.0, 0.0), (-off, 0.0), (off, 0.0), (0.0, -off), (0.0, off)].map(|(dx, dy)| grey(cx + dx, cy + dy) < 128);
                // a mark is read at its modules' middles, but for its four outer corners: they
                // are rounded off (a reader finds a mark by its rings, whole along each side)
                let corner = code.in_mark(mx, my) && [0, 6, size - 7, size - 1].contains(&mx) && [0, 6, size - 7, size - 1].contains(&my);
                if code.in_mark(mx, my) {
                    assert!(corner || samples[0] == code.at(mx, my), "mark ({mx}, {my})");
                } else {
                    assert!(samples.iter().all(|&s| s == code.at(mx, my)), "module ({mx}, {my})");
                }
                read[(my * size + mx) as usize] = if corner { code.at(mx, my) } else { samples[0] };
            }
        }
        // the samples, as plain squares of 4 px with the quiet zone, through the decoder
        let w = (n * 4) as usize;
        let squares: Vec<u8> = (0..w * w).map(|i| {
            let (x, y) = ((i % w) as i32 / 4 - QUIET, (i / w) as i32 / 4 - QUIET);
            if (0..size).contains(&x) && (0..size).contains(&y) && read[(y * size + x) as usize] { 0 } else { 255 }
        }).collect();
        assert_eq!(crate::scan::decode(w, w, &squares), vec![url.to_string()]);
    }

    #[test]
    fn it_arrives_from_the_middle_outward() {
        let code = Code::new(URL).unwrap();
        let mid = (code.size() - 1) / 2;
        assert_eq!(code.ring(mid, mid), 0);
        assert_eq!(code.ring(0, 0), RINGS - 1);
        // nothing before 120 ms; the first ring whole by 620 ms, the last by 872 ms
        assert_eq!(ring_progress(0, 0.1), 0.0);
        assert_eq!(ring_progress(0, 0.62), 1.0);
        assert!(ring_progress(9, 0.85) < 1.0);
        assert_eq!(ring_progress(9, arrival()), 1.0);
        assert!((arrival() - 0.872).abs() < 1e-4);
        // the curve is the exponential one: a third of the way in its first 13th
        assert!((ring_progress(0, 0.12 + 0.5 / 13.0) - 0.3).abs() < 1e-4);
    }

    #[test]
    fn nothing_is_drawn_before_it_arrives() {
        let code = Code::new(URL).unwrap();
        let mut cv = Canvas::new(720, 1600);
        cv.fill(cv.bounds(), 0xffff_ffff);
        code.draw(&mut cv, 12.0, 204.0, 292.0, 0xff00_0000, 0xffff_ffff, Some(0.05));
        assert!((0..1600).all(|y| (0..720).all(|x| cv.get(x, y) == 0xffff_ffff)));
    }
}
