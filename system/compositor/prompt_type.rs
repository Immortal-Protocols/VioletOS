//! Studio's prompt type and pictures (tools/build_faceplate_prompt.py): Inter as the reference
//! sets the system's prompts (Faceplate os/looks.css `.sy-ask`, handoff/screens/owner-ask-*), cut to
//! its ink and kept as runs of 16 levels, kerned as the browser kerns it; and the rough marker
//! pictures, at rest, of the apps that ask and of a pairing (9 Dec: as Chrome draws them from the
//! design's own code, tools/render_marks.mjs, kept as 8-bit coverage in runs).
use super::things::{self, Things};
use super::W;

const ATLAS: &[u8] = include_bytes!("faceplate-prompt.alpha");
const _: () = assert!(ATLAS[0] == b'F' && ATLAS[1] == b'P' && ATLAS[2] == b'P' && ATLAS[3] == b'2', "faceplate-prompt.alpha: run tools/build_faceplate_prompt.py");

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
    /// `top`, each glyph at the whole px nearest its place, in `ink`. `small`: so much smaller than it is kept, about a place.
    pub fn print(&self, t: &mut Things, x16: i32, top: u32, s: &[u8], ink: u32, small: Option<(f32, (f32, f32))>) {
        let mut pen = x16;
        let base = (top + self.base) as i32;
        for i in 0..s.len() {
            if let Some(g) = self.glyph(s[i]) {
                things::letter(t, g.at, (g.w, g.h), ((pen + 8).div_euclid(16) + g.x, base + g.y), ink, small);
            }
            pen += self.step(s[i], s.get(i + 1).copied());
        }
    }

    /// `s` centred on the screen (Studio's card and keys are), in the line box at `top`.
    pub fn centre(&self, t: &mut Things, top: u32, s: &[u8], ink: u32) {
        self.print(t, (W * 16) as i32 / 2 - self.width(s) as i32 / 2, top, s, ink, None);
    }

    /// `s` broken into lines no wider than `max` px at its spaces, as the browser breaks a
    /// paragraph (a word wider than the line stands alone on it): each line's bytes (start, end),
    /// at most eight for installer details.
    pub fn wrap(&self, s: &[u8], max: u32) -> ([(usize, usize); 8], usize) {
        let mut out = [(0, 0); 8];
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

impl Face {
    /// The same, its lines about as long as each other: as narrow as they get without one more of them. (27 December: "Allow Compass to use where you / are?")
    /// (A card is put together anew for each picture of its way, and this was a third of that: the last two are kept.)
    pub fn balanced(&self, s: &[u8], max: u32) -> Lines {
        let key = s.iter().fold((self.dir as u32).wrapping_mul(31) ^ max, |h, b| (h ^ *b as u32).wrapping_mul(0x0100_0193));
        let kept = kept();
        if let Some(k) = kept.iter().find(|k| k.0 == (key, s.len())) {
            return k.1;
        }
        let lines = self.balance(s, max);
        (kept[1], kept[0]) = (kept[0], ((key, s.len()), lines));
        lines
    }
    fn balance(&self, s: &[u8], max: u32) -> Lines {
        let (mut best, n) = self.wrap(s, max);
        let Some(end) = n.checked_sub(1).map(|last| best[last].1) else { return (best, n) };
        let (mut lo, mut hi) = (max / 3, max);
        while n > 1 && hi - lo > 4 {
            let mid = (lo + hi) / 2;
            let (lines, m) = self.wrap(s, mid);
            // (a word that is wider stands on a line of its own, past that width)
            if m == n && lines[m - 1].1 == end && lines[..m].iter().all(|&(a, b)| self.width(&s[a..b]) <= mid * 16) {
                (best, hi) = (lines, mid);
            } else {
                lo = mid;
            }
        }
        (best, n)
    }
}

/// The lines a text is broken into, each from one byte to another, and how many.
pub type Lines = ([(usize, usize); 8], usize);
type Kept = [((u32, usize), Lines); 2];
const NONE: Kept = [((0, usize::MAX), ([(0, 0); 8], 0)); 2];
#[cfg(not(test))]
fn kept() -> &'static mut Kept {
    static mut KEPT: Kept = NONE;
    unsafe { &mut *core::ptr::addr_of_mut!(KEPT) }
}
#[cfg(test)]
fn kept() -> &'static mut Kept {
    std::thread_local!(static KEPT: *mut Kept = Box::into_raw(Box::new(NONE)));
    unsafe { &mut *KEPT.with(|k| *k) }
}

/// `under` with `ink` laid over it by `a` (0..255).
pub fn blend(under: u32, ink: u32, a: u32) -> u32 {
    let ch = |s: u32| ((((under >> s) & 255) * (255 - a) + ((ink >> s) & 255) * a + 127) / 255) << s;
    0xff00_0000 | ch(16) | ch(8) | ch(0)
}

/// The runs at `at`, `n` pixels of them: `each` hears from which one to which how much is covered (0 to 255), where that is anything.
pub fn runs(mut at: usize, n: i32, each: &mut dyn FnMut(i32, i32, u32)) {
    let mut i = 0;
    while i < n {
        let b = ATLAS[at];
        at += 1;
        let (run, level) = ((b >> 4) as i32 + 1, (b & 15) as u32);
        if level != 0 {
            each(i, i + run, level * 17);
        }
        i += run;
    }
}
/// The same for a picture's.
fn picture_runs(mut at: usize, n: i32, each: &mut dyn FnMut(i32, i32, u32)) {
    let mut i = 0;
    while i < n {
        let t = ATLAS[at] as i32;
        at += 1;
        if t & 0x80 != 0 {
            let run = (t & 0x3f) + 1;
            if t & 0x40 != 0 {
                each(i, i + run, 255);
            }
            i += run;
        } else {
            for k in i..i + t + 1 {
                each(k, k + 1, ATLAS[at] as u32);
                at += 1;
            }
            i += t + 1;
        }
    }
}

/// The picture called `name` (an app's, as its folder is named, or "bluetooth"): where its
/// coverage is in the atlas.
pub fn picture(name: &[u8]) -> Option<usize> {
    let mut at = PICTURES_AT;
    for _ in 0..ATLAS[5] {
        let n = ATLAS[at] as usize;
        let found = &ATLAS[at + 1..at + 1 + n] == name;
        at += 1 + n;
        if found {
            return Some(at);
        }
        let total = (u16_at(at + 4) * u16_at(at + 6)) as usize;
        at += 8;
        let mut i = 0;
        while i < total {
            let t = ATLAS[at] as usize;
            if t & 0x80 != 0 {
                i += (t & 0x3f) + 1;
                at += 1;
            } else {
                i += t + 1;
                at += 1 + t + 1;
            }
        }
    }
    None
}

/// The picture whose coverage is at `at`, its box (128 across) at (x, y): the browser's pixels of it at rest, in `ink`.
pub fn put_picture(t: &mut Things, at: usize, x: u32, y: u32, ink: u32) {
    let (ox, oy) = (u16_at(at) as u16 as i16 as i32, u16_at(at + 2) as u16 as i16 as i32);
    let (w, h) = (u16_at(at + 4) as i32, u16_at(at + 6) as i32);
    t.cut(at, (w, h), [(x as i32 + ox) as f32, (y as i32 + oy) as f32, w as f32, h as f32], ink, |each| picture_runs(at + 8, w * h, each));
}
