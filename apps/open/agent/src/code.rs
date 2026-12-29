//! The code that pairs the agent with a Mac, in the system's dots (round 26: os/apps/handset.js
//! `pairing` › `code`, os/os.css `.hs-plate[data-mode="code"]` and `.hs-ring`, at a445383).
//!
//! The content and the error correction are the port's own (the pairing address, level M by
//! the standard) with the standard's quiet zone of four modules inside the square. What is new
//! is the drawing: every module a round dot 0.9 of its place across; the three corner marks a
//! rounded frame (7 × 7, corner 2.1) round a rounded core (3 × 3, corner 0.9), the shape of a
//! key. A reader still takes it as any code: the dots are large enough to be read as full
//! modules (the test below reads it back with the decoder the camera uses).
//!
//! **It is there with the page or the card it stands on, whole** (27 December, late, the owner of the light that ran out of its middle: "the code for your Mac: the animation is unnecessary"). Only one
//! that comes later than its page, because the internet does, gets its light, all of it at once, in 120 ms where it stands (`Shown`).
use std::time::Instant;
use violet::{faceplate::SCALE, Canvas, Color, Rect};

/// The standard's quiet zone round the code, in modules (`n = c.size + 8`).
pub const QUIET: i32 = 4;
/// A module's dot, of its place across (handset.js: `R = 0.45`, a radius).
pub const DOT: f32 = 0.9;
/// A corner mark, outward in: the frame in ink, the paper inside it, the core in ink, each
/// (inset from the mark's corner, side, corner radius) in modules.
const MARK: [(f32, f32, f32); 3] = [(0.0, 7.0, 2.1), (1.0, 5.0, 1.25), (2.0, 3.0, 0.9)];
/// The corner marks of `draw_round`. The Mac's reader takes them round or square alike (40 of 40 codes, through a picture as
/// its camera takes it, down to 3.2 px a module). A plain reader (rqrr) works out every module from their corners: of 500
/// codes it reads all at the page's size with these and 496 at the card's; with corners of 1.2 modules only half of those.
const FIRM: [(f32, f32, f32); 3] = [(0.0, 7.0, 0.8), (1.0, 5.0, 0.5), (2.0, 3.0, 0.4)];
/// The least white round the code of `draw_round`, in modules.
const AROUND: f32 = 3.5;
/// How far from the middle a code leaves room for the ring, as a share of its side.
const MIDDLE: f32 = 0.125;
/// The light plate under the code is this many modules of the screen high (`--fp-u * 3.6`);
/// the code is as high as the plate and square, in its middle.
pub const PLATE_MODULES: f32 = 3.6;

/// One that comes later than what it stands on has all its light after so long (s), and one that nobody could answer any more is gone as soon.
const LIGHT: f32 = 0.12;
/// What stands where something else is to come goes first, only paler (s).
pub const BEFORE: f32 = 0.14;

/// The code as it is seen. A new one of these is a page nobody has seen yet: what there is for it is there at once.
#[derive(Default)]
pub struct Shown {
    code: Option<Code>,
    /// How much of its light it has, whether there is one to be seen, and when that was looked at.
    light: f32,
    there: bool,
    seen: Option<Instant>,
}
impl Shown {
    /// One picture further: this is the code; None: there is none. (Another one in its place is there at once.) `still`: with no movement.
    pub fn turn(&mut self, code: Option<&Code>, now: Instant, still: bool) {
        let by = self.seen.replace(now).filter(|_| !still).map_or(1.0, |at| now.saturating_duration_since(at).as_secs_f32() / LIGHT);
        if code.is_some() && self.code.as_ref() != code {
            self.code = code.cloned();
        }
        self.there = code.is_some();
        self.light += (f32::from(u8::from(self.there)) - self.light).clamp(-by, by);
    }
    pub fn moves(&self) -> bool {
        self.light != f32::from(u8::from(self.there))
    }
    /// How much of it is there.
    pub fn light(&self) -> f32 {
        self.light
    }
    /// Lay it into a white tile, as `Code::draw_round` does, and only `seen` of it.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(&self, cv: &mut Canvas, x: f32, y: f32, side: f32, ink: Color, paper: Color, ring: bool, seen: f32) {
        if let Some(code) = self.code.as_ref().filter(|_| self.light * seen > 0.0) {
            code.draw_round(cv, x, y, side, violet::mix(paper, ink, self.light * seen) | 0xff00_0000, paper, ring);
        }
    }
}

/// The modules of the code for `text` (level M), or None when it does not fit a code.
#[derive(Clone, PartialEq)]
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

    /// Draw it as the agent's pages show it (24 Dec, v8/agent.js `qr7`), in a white tile `side` across at (x, y) (logical
    /// px). A module is whole px of the screen, the most the tile takes with `AROUND` of them left white on every side: the
    /// Mac's camera has three or four px for one of them at an arm's length, and each px more is read from farther away. The
    /// dots touch, and the corner marks are only a little round: a reader finds the code by their corners. With `ring` there
    /// is nothing in the middle, where the ring stands: a twentieth of the code, which a reader makes good.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_round(&self, cv: &mut Canvas, x: f32, y: f32, side: f32, ink: Color, paper: Color, ring: bool) {
        let (n, m) = (self.size as usize, self.module(side) as usize);
        let edge = |at: f32| (at * SCALE + (side * SCALE - (n * m) as f32) / 2.0).round() as i32;
        let (ox, oy, mid) = (edge(x), edge(y), n as f32 / 2.0);
        let all = Rect::new(ox, oy, ox + (n * m) as i32, oy + (n * m) as i32).intersect(cv.clip());
        // (a dot is as wide as a module, which is whole pixels: every one of them has the same picture)
        let shape = {
            let mut own = Canvas::new(m, m);
            own.fill(own.bounds(), 0xff00_0000);
            own.circle(m as f32 / 2.0, m as f32 / 2.0, m as f32 / 2.0, 0xffff_ffff);
            own.px.iter().map(|p| (p & 0xff) + ((p & 0xff) >> 7)).collect::<Vec<u32>>()
        };
        let free = |mx: usize, my: usize| ring && (mx as f32 + 0.5 - mid).hypot(my as f32 + 0.5 - mid) < n as f32 * MIDDLE;
        for my in 0..n {
            let rows = (oy + (my * m) as i32).max(all.y0)..(oy + ((my + 1) * m) as i32).min(all.y1);
            if rows.is_empty() {
                continue;
            }
            let dots: Vec<i32> = (0..n).filter(|&mx| self.at(mx as i32, my as i32) && !self.in_mark(mx as i32, my as i32) && !free(mx, my)).map(|mx| ox + (mx * m) as i32).collect();
            for y in rows {
                let (line, row) = (&shape[(y - oy) as usize % m * m..][..m], y as usize * cv.w);
                for &left in &dots {
                    for x in left.max(all.x0)..(left + m as i32).min(all.x1) {
                        let px = &mut cv.px[row + x as usize];
                        *px = violet::canvas::mix_w(*px, ink, line[(x - left) as usize]);
                    }
                }
            }
        }
        let far = self.size - 7;
        for (mx, my) in [(0, 0), (far, 0), (0, far)] {
            for (i, (inset, s, corner)) in FIRM.iter().enumerate() {
                let at = |v: f32| (v * m as f32) as i32;
                let (mx, my) = (mx as f32, my as f32);
                let r = Rect::new(ox + at(mx + inset), oy + at(my + inset), ox + at(mx + inset + s), oy + at(my + inset + s));
                cv.round_rect(r, corner * m as f32, if i == 1 { paper } else { ink });
            }
        }
    }

    /// How large `draw_round` draws a module in a tile `side` across (logical px): whole px of the screen.
    pub fn module(&self, side: f32) -> f32 {
        (side * SCALE / (self.size as f32 + 2.0 * AROUND)).floor().max(1.0)
    }

    /// Draw it in a square of `side` at (x, y) (logical px), the quiet zone included: the dots
    /// and the marks in `ink`, the marks' paper in `paper` (the plate's own tone).
    pub fn draw(&self, cv: &mut Canvas, x: f32, y: f32, side: f32, ink: Color, paper: Color) {
        let m = side * SCALE / (self.size + 2 * QUIET) as f32;
        let place = |v: f32, from: f32| from * SCALE + (QUIET as f32 + v) * m;
        for my in 0..self.size {
            for mx in (0..self.size).filter(|&mx| self.at(mx, my) && !self.in_mark(mx, my)) {
                cv.circle(place(mx as f32 + 0.5, x), place(my as f32 + 0.5, y), DOT / 2.0 * m, ink);
            }
        }
        let far = (self.size - 7) as f32;
        for (mx, my) in [(0.0, 0.0), (far, 0.0), (0.0, far)] {
            for (i, (inset, s, corner)) in MARK.iter().enumerate() {
                let at = |v: f32, from: f32| place(v, from).round() as i32;
                let frame = Rect::new(at(mx + inset, x), at(my + inset, y), at(mx + inset + s, x), at(my + inset + s, y));
                cv.round_rect(frame, corner * m, if i == 1 { paper } else { ink });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str = "violet-agent:1?r=https://example.apps.chariots.sh&k=nif642QP8M59daxr5YLqmjdgUWfZVPTYZFsd-zX23_Y&s=Cgs7s24Ubm5GCft4oiKaZJgeb61R67Vkao0TtA2kv0U&n=Moto";

    /// The code of the agent's pages is read off its tile as it stands, with other keys in it each time, on the page (with
    /// the ring in its middle) and at the size of the first run's card.
    #[test]
    fn the_code_of_the_pages_is_read_with_any_keys_in_it() {
        // (the same keys on every run: a plain reader misses one code in a hundred at the card's size)
        let mut seed = 20_261_225u32;
        for (side, ring) in [(336.0, true), (228.0, false)] {
            for _ in 0..12 {
                let mut key = || {
                    crate::secure::b64url(&[0u8; 32].map(|_| {
                        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                        (seed >> 24) as u8
                    }))
                };
                let url = format!("violet-agent:1?r=https://relay.chariots.sh&k={}&s={}&n=Violet", key(), key());
                let mut cv = Canvas::new(720, 720);
                cv.fill(cv.bounds(), 0xffff_ffff);
                let at = (360.0 - side) / 2.0;
                Code::new(&url).unwrap().draw_round(&mut cv, at, at, side, 0xff00_0000, 0xffff_ffff, ring);
                let grey: Vec<u8> = cv.px.iter().map(|p| *p as u8).collect();
                assert_eq!(crate::scan::decode(720, 720, &grey), [url], "{side}");
            }
        }
    }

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
        code.draw(&mut cv, left, 204.0, side, ink, paper);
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

    fn code(n: u32) -> Code {
        Code::new(&URL.replace("nif642", &format!("nif{n:03}"))).unwrap()
    }
    const SIDE: f32 = 336.0;
    /// The tile as it is seen.
    fn tile(s: &Shown) -> Canvas {
        let mut cv = Canvas::new(720, 720);
        cv.fill(cv.bounds(), 0xffff_ffff);
        s.draw(&mut cv, 12.0, 12.0, SIDE, 0xff00_0000, 0xffff_ffff, false, 1.0);
        cv
    }

    /// It is there with its page, whole, from the first picture on; and one that takes its place is there at once, too.
    #[test]
    fn the_code_is_there_with_its_page() {
        let (mut s, t) = (Shown::default(), Instant::now());
        for (n, it) in [code(1), code(1), code(2)].iter().enumerate() {
            s.turn(Some(it), t + std::time::Duration::from_millis(16 * n as u64), false);
            let mut whole = Canvas::new(720, 720);
            whole.fill(whole.bounds(), 0xffff_ffff);
            it.draw_round(&mut whole, 12.0, 12.0, SIDE, 0xff00_0000, 0xffff_ffff, false);
            assert!(!s.moves() && tile(&s).px[..] == whole.px[..], "picture {n}");
        }
        assert_eq!(crate::scan::decode(720, 720, &tile(&s).px.iter().map(|p| *p as u8).collect::<Vec<u8>>()).len(), 1);
    }

    /// The internet comes later than the page, and with it the code: all of it gets its light at once, in 120 ms, and nothing of it is anywhere but where it stands. The same backwards.
    #[test]
    fn a_code_that_comes_later_only_gets_its_light() {
        let (mut s, it, t) = (Shown::default(), code(1), Instant::now());
        let at = |n: u64| t + std::time::Duration::from_millis(16 * n);
        s.turn(None, at(0), false);
        assert!(!s.moves() && tile(&s).px.iter().all(|p| *p == 0xffff_ffff));
        let mut end = Canvas::new(720, 720);
        end.fill(end.bounds(), 0xffff_ffff);
        it.draw_round(&mut end, 12.0, 12.0, SIDE, 0xff00_0000, 0xffff_ffff, false);
        // (a pixel in the middle of a dot near the middle, and one of a corner mark)
        let dark: Vec<usize> = (0..720 * 720).filter(|i| end.px[*i] == 0xff00_0000).collect();
        let mut way = vec![255];
        for n in 1..=9 {
            s.turn(Some(&it), at(n), false);
            let is = tile(&s);
            let light = is.px[dark[0]] & 255;
            assert!(dark.iter().all(|i| is.px[*i] & 255 == light), "picture {n}: as much of every dot");
            assert!(light < *way.last().unwrap() || light == 0, "picture {n}: {light} after {way:?}");
            way.push(light);
        }
        assert!(way[7] > 0 && way[8] == 0 && !s.moves() && tile(&s).px[..] == end.px[..], "in 120 ms: {way:?}");
        s.turn(None, at(10), false);
        assert!(s.moves() && tile(&s).px[dark[0]] & 255 > 0);
        (11..19).for_each(|n| s.turn(None, at(n), false));
        assert!(!s.moves() && tile(&s).px.iter().all(|p| *p == 0xffff_ffff));
        // (with less movement it is there at once)
        s.turn(Some(&it), at(19), true);
        assert!(!s.moves() && tile(&s).px[..] == end.px[..]);
    }
}
