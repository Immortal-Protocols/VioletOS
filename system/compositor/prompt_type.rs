//! Studio's prompt type and pictures (tools/build_faceplate_prompt.py): Inter as the reference
//! sets the system's prompts (Faceplate os/looks.css `.sy-ask`, handoff/screens/owner-ask-*), cut to
//! its ink and kept as runs of 16 levels, kerned as the browser kerns it; and the rough marker
//! pictures, at rest, of the apps that ask and of a pairing.
use super::{Hardware, Pen, W};

const ATLAS: &[u8] = include_bytes!("faceplate-prompt.alpha");
const _: () = assert!(ATLAS[0] == b'F' && ATLAS[1] == b'P' && ATLAS[2] == b'P' && ATLAS[3] == b'1', "faceplate-prompt.alpha: run tools/build_faceplate_prompt.py");

const fn u16_at(i: usize) -> u32 {
    ATLAS[i] as u32 | (ATLAS[i + 1] as u32) << 8
}
const fn u32_at(i: usize) -> usize {
    (ATLAS[i] as u32 | (ATLAS[i + 1] as u32) << 8 | (ATLAS[i + 2] as u32) << 16 | (ATLAS[i + 3] as u32) << 24) as usize
}
const KERNS: usize = u16_at(6) as usize;
const KERN_AT: usize = u32_at(8);
const PICTURES_AT: usize = u32_at(12);

/// The code of a tabular figure (the band's time): 0x80 + the figure.
pub const TABULAR: u8 = 0x80;
/// ’ and · as the atlas has them (a manifest's UTF-8 is turned into these: runtime/open/sysui.rs
/// `manifest_why`).
pub const QUOTE: u8 = 0x92;
pub const MIDDOT: u8 = 0xb7;

/// One size of the type: its line box and baseline (device px), its glyphs, and how far its pen
/// goes: each advance and kerning by `narrow` thousandths, `track` sixteenths of a px after
/// every letter (CSS letter-spacing).
#[derive(Clone, Copy)]
pub struct Face {
    pub size: u32,
    pub line: u32,
    pub base: u32,
    count: usize,
    dir: usize,
    runs: usize,
    upm: i32,
    kerned: bool,
    narrow: i32,
    track: i32,
}

struct Glyph {
    w: i32,
    h: i32,
    x: i32,
    y: i32,
    adv: i32,
    at: usize,
}

/// Face `i` of the atlas (0 the question, 1 why and the band, 2 the keys, 3 the figures).
pub const fn face(i: usize) -> Face {
    let at = 16 + 16 * i;
    Face {
        size: ATLAS[at] as u32,
        line: ATLAS[at + 1] as u32,
        base: ATLAS[at + 2] as u32,
        count: ATLAS[at + 3] as usize,
        dir: u32_at(at + 4),
        runs: u32_at(at + 8),
        upm: u16_at(at + 12) as i32,
        kerned: ATLAS[at + 14] != 0,
        narrow: 1000,
        track: 0,
    }
}

impl Face {
    pub const fn narrow(mut self, thousandths: i32) -> Face {
        self.narrow = thousandths;
        self
    }
    pub const fn track(mut self, sixteenths: i32) -> Face {
        self.track = sixteenths;
        self
    }

    fn glyph(&self, code: u8) -> Option<Glyph> {
        let (mut lo, mut hi) = (0, self.count);
        while lo < hi {
            let mid = (lo + hi) / 2;
            let at = self.dir + 12 * mid;
            match ATLAS[at].cmp(&code) {
                core::cmp::Ordering::Less => lo = mid + 1,
                core::cmp::Ordering::Greater => hi = mid,
                core::cmp::Ordering::Equal => {
                    return Some(Glyph {
                        w: ATLAS[at + 1] as i32,
                        h: ATLAS[at + 2] as i32,
                        x: ATLAS[at + 3] as i8 as i32,
                        y: ATLAS[at + 4] as i8 as i32,
                        adv: u16_at(at + 6) as i32,
                        at: self.runs + u32_at(at + 8),
                    })
                }
            }
        }
        None
    }

    /// The kerning between `a` and `b`, in sixteenths of a device px.
    fn kern(&self, a: u8, b: u8) -> i32 {
        if !self.kerned {
            return 0;
        }
        let key = (a as u32) << 8 | b as u32;
        let (mut lo, mut hi) = (0, KERNS);
        while lo < hi {
            let mid = (lo + hi) / 2;
            let at = KERN_AT + 4 * mid;
            let k = (ATLAS[at] as u32) << 8 | ATLAS[at + 1] as u32;
            if k < key {
                lo = mid + 1;
            } else if k > key {
                hi = mid;
            } else {
                let units = u16_at(at + 2) as u16 as i16 as i32;
                return units * self.size as i32 * 16 / self.upm;
            }
        }
        0
    }

    /// How far the pen goes past `c` when `next` follows it (sixteenths of a px).
    fn step(&self, c: u8, next: Option<u8>) -> i32 {
        let adv = self.glyph(c).map_or(0, |g| g.adv) + next.map_or(0, |n| self.kern(c, n));
        adv * self.narrow / 1000 + self.track
    }

    /// `s` set in a line: its advance in sixteenths of a px (its letter-spacing too, as CSS
    /// measures it).
    pub fn width(&self, s: &[u8]) -> u32 {
        (0..s.len()).map(|i| self.step(s[i], s.get(i + 1).copied())).sum::<i32>().max(0) as u32
    }

    /// `s` with its pen starting at `x16` (sixteenths of a px) in the line box whose top is row
    /// `top`, each glyph at the whole px nearest its place, in `ink` at `share` (of 256) over
    /// what is there.
    pub fn print<B: Hardware>(&self, p: &mut Pen<B>, x16: i32, top: u32, s: &[u8], ink: u32, share: u32) {
        let mut pen = x16;
        let base = (top + self.base) as i32;
        for i in 0..s.len() {
            if let Some(g) = self.glyph(s[i]) {
                draw(p, &g, (pen + 8).div_euclid(16) + g.x, base + g.y, ink, share);
            }
            pen += self.step(s[i], s.get(i + 1).copied());
        }
    }

    /// `s` centred on the screen (Studio's card and keys are), in the line box at `top`.
    pub fn centre<B: Hardware>(&self, p: &mut Pen<B>, top: u32, s: &[u8], ink: u32, share: u32) {
        self.print(p, (W * 16) as i32 / 2 - self.width(s) as i32 / 2, top, s, ink, share);
    }

    /// `s` broken into lines no wider than `max` px at its spaces, as the browser breaks a
    /// paragraph (a word wider than the line stands alone on it): each line's bytes (start, end),
    /// at most four.
    pub fn wrap(&self, s: &[u8], max: u32) -> ([(usize, usize); 4], usize) {
        let mut out = [(0, 0); 4];
        let (mut n, mut start) = (0, 0);
        while n < out.len() {
            while start < s.len() && s[start] == b' ' {
                start += 1;
            }
            if start >= s.len() {
                break;
            }
            let (mut end, mut i) = (start, start);
            loop {
                let mut j = i;
                while j < s.len() && s[j] != b' ' {
                    j += 1;
                }
                if end > start && self.width(&s[start..j]) > max * 16 {
                    break;
                }
                end = j;
                if j >= s.len() {
                    break;
                }
                i = j + 1;
            }
            out[n] = (start, end);
            n += 1;
            start = end;
        }
        (out, n)
    }
}

/// `under` with `ink` laid over it by `a` (0..255).
fn blend(under: u32, ink: u32, a: u32) -> u32 {
    let ch = |s: u32| ((((under >> s) & 255) * (255 - a) + ((ink >> s) & 255) * a + 127) / 255) << s;
    0xff00_0000 | ch(16) | ch(8) | ch(0)
}

/// A glyph's runs, its ink's top left corner at (x, y).
fn draw<B: Hardware>(p: &mut Pen<B>, g: &Glyph, x: i32, y: i32, ink: u32, share: u32) {
    let (total, mut i, mut at) = (g.w * g.h, 0, g.at);
    while i < total {
        let b = ATLAS[at];
        at += 1;
        let (n, level) = ((b >> 4) as i32 + 1, (b & 15) as u32);
        if level != 0 {
            let a = level * 17 * share >> 8;
            for k in i..i + n {
                if let Some(px) = p.px(x + k % g.w, y + k / g.w) {
                    *px = blend(*px, ink, a);
                }
            }
        }
        i += n;
    }
}

/// The picture called `name` (an app's, as its folder is named, or "bluetooth"): where its
/// strokes are in the atlas.
pub fn picture(name: &[u8]) -> Option<usize> {
    let mut at = PICTURES_AT;
    for _ in 0..ATLAS[5] {
        let n = ATLAS[at] as usize;
        let found = &ATLAS[at + 1..at + 1 + n] == name;
        at += 1 + n;
        if found {
            return Some(at);
        }
        let strokes = u16_at(at);
        at += 2;
        for _ in 0..strokes {
            at += 3 + 2 * u16_at(at + 1) as usize;
        }
    }
    None
}

/// The picture whose strokes are at `at`, drawn into the square at (x, y), `side` across, on the
/// design's 100 grid: each pixel covered by how near it lies to the nearest stroke (its half
/// width, smoothed over one pixel), round at the ends and the joins.
pub fn draw_picture<B: Hardware>(p: &mut Pen<B>, at: usize, x: u32, y: u32, side: u32, ink: u32) {
    let k = side as f32 / 100.0;
    let point = |i: usize| (x as f32 + (ATLAS[i] as f32 / 2.0 - 14.0) * k, y as f32 + (ATLAS[i + 1] as f32 / 2.0 - 14.0) * k);
    let strokes = u16_at(at);
    for row in y..y + side {
        let Some((x0, d)) = p.span(row, x, x + side) else { continue };
        let py = row as f32 + 0.5;
        for (i, px) in d.iter_mut().enumerate() {
            let qx = (x0 as usize + i) as f32 + 0.5;
            let mut cover = 0.0f32;
            let mut s = at + 2;
            for _ in 0..strokes {
                let half = ATLAS[s] as f32 / 10.0 * k / 2.0;
                let points = u16_at(s + 1) as usize;
                let first = s + 3;
                s = first + 2 * points;
                for n in 0..points.saturating_sub(1) {
                    let ((ax, ay), (bx, by)) = (point(first + 2 * n), point(first + 2 * n + 2));
                    let reach = half + 1.0;
                    if qx < ax.min(bx) - reach || qx > ax.max(bx) + reach || py < ay.min(by) - reach || py > ay.max(by) + reach {
                        continue;
                    }
                    let (vx, vy) = (bx - ax, by - ay);
                    let len = vx * vx + vy * vy;
                    let t = if len > 0.0 { (((qx - ax) * vx + (py - ay) * vy) / len).clamp(0.0, 1.0) } else { 0.0 };
                    let (dx, dy) = (qx - ax - t * vx, py - ay - t * vy);
                    cover = cover.max((half + 0.5 - super::sqrtf(dx * dx + dy * dy)).clamp(0.0, 1.0));
                }
            }
            if cover > 0.0 {
                *px = blend(*px, ink, (cover * 255.0 + 0.5) as u32);
            }
        }
    }
}
