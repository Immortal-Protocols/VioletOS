//! One frame of an application's movement: what is behind its window, out of focus and darker, and
//! the window over it (app_motion.rs says where it stands and what stands in it, stage.rs puts the
//! two together). It reads frames through `Frame`, so the same code draws
//! on the phone (the surfaces' pool pages) and in the host's tests and timings (plain buffers).
//!
//! **Between pixels.** The window's edges stand between pixels and are drawn by how much of a pixel
//! they cover, its corners are the superellipse every corner of the phone is (violet's corner.rs),
//! and its page is read from between its own pixels. Close to its full size the page's rows and
//! columns are taken whole but for the few where one is left out (`steep`), so its print is as sharp
//! as at rest and the last frame is the page itself, pixel by pixel.
//!
//! **What a frame costs** on the Moto G Play is what is reckoned for each of its 1.15 million pixels, at
//! most twice a row read between its own pixels (README.md has the times); a refresh has 16.7 ms. So
//! every pixel is written once, in its place, the loops are compiled for speed (pixels.rs), and as
//! little is done as can be:
//! - what is behind is read once and made small (`Behind`); its frames come from pictures a quarter
//!   its size, which stay in the processor's cache. Once it is all out of focus, or back in it, it
//!   stands still and only the window is drawn;
//! - nothing is drawn under the window's whole part, only its edges are mixed with what is behind;
//! - a small window is read from its page made half size once (`HalfState`);
//! - a curtain's page is not read between its pixels: its rows are put where they are now, straight from it.
extern crate alloc;
use alloc::vec::Vec;

#[path = "../../system/compositor/motion_math.rs"]
#[allow(dead_code)]
mod math;
/// The loops over rows of pixels, compiled for speed.
#[path = "pixels.rs"]
pub mod pixels;
/// The line of a page's foot that goes up into the top edge.
#[path = "curtain.rs"]
#[allow(dead_code)]
pub mod curtain;
use curtain::Curtain;
use pixels::mix;

pub const W: usize = 720;
pub const H: usize = 1600;
/// The half-size frame: `halve` makes it.
pub const HW: usize = W / 2;
pub const HH: usize = H / 2;
/// The pictures of what is behind, out of focus.
const QW: usize = W / 4;
const QH: usize = H / 4;

/// A frame, read a span of a row at a time.
pub trait Frame {
    /// `out.len()` pixels of row `y` from column `x0`.
    fn read(&self, y: usize, x0: usize, out: &mut [u32]);
}

/// A frame in plain memory, `w` wide.
pub struct Flat<'a> {
    pub px: &'a [u32],
    pub w: usize,
}

impl Frame for Flat<'_> {
    fn read(&self, y: usize, x0: usize, out: &mut [u32]) {
        let at = y * self.w + x0;
        pixels::copy(out, &self.px[at..at + out.len()]);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const GLASS: Rect = Rect { x: 0, y: 0, w: W as i32, h: H as i32 };

    /// The smallest that holds both.
    pub fn with(self, o: Rect) -> Rect {
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        Rect { x, y, w: (self.x + self.w).max(o.x + o.w) - x, h: (self.y + self.h).max(o.y + o.h) - y }
    }

    /// What of it is on the glass, from row `band` on.
    pub fn on_glass(self, band: usize) -> Rect {
        let (x0, y0) = (self.x.clamp(0, W as i32), self.y.clamp(band as i32, H as i32));
        Rect { x: x0, y: y0, w: (self.x + self.w).clamp(x0, W as i32) - x0, h: (self.y + self.h).clamp(y0, H as i32) - y0 }
    }

    /// The columns of row `y` that are in it, within `x0..x1`.
    fn columns(&self, y: usize, x0: usize, x1: usize) -> Option<(usize, usize)> {
        if (y as i32) < self.y || y as i32 >= self.y + self.h {
            return None;
        }
        let a = (self.x.max(0) as usize).max(x0);
        let b = ((self.x + self.w).max(0) as usize).min(x1);
        (a < b).then_some((a, b))
    }
}

fn floor(x: f32) -> i32 {
    let i = x as i32;
    if (i as f32) > x { i - 1 } else { i }
}

fn ceil(x: f32) -> i32 {
    -floor(-x)
}

fn ln(x: f32) -> f32 {
    if x <= 0.0 {
        return -87.0;
    }
    let bits = x.to_bits();
    let (mut e, mut m) = ((bits >> 23) as i32 - 127, f32::from_bits((bits & 0x007f_ffff) | 0x3f80_0000));
    if m > 1.414_213_6 {
        (e, m) = (e + 1, m / 2.0);
    }
    let s = (m - 1.0) / (m + 1.0);
    let q = s * s;
    2.0 * s * (1.0 + q * (1.0 / 3.0 + q * (0.2 + q * (1.0 / 7.0 + q / 9.0)))) + e as f32 * core::f32::consts::LN_2
}

fn powf(x: f32, n: f32) -> f32 {
    if x <= 0.0 { 0.0 } else { math::expf(n * ln(x)) }
}

/// Rows `rows` of the half-size frame `out` (HW x HH) from `src`: each pixel the mean of the
/// four under it. (Never inlined: its two scratch rows stay out of the caller's frame.)
#[inline(never)]
pub fn halve(src: &dyn Frame, out: &mut [u32], rows: core::ops::Range<usize>) {
    let mut a = [0u32; W];
    let mut b = [0u32; W];
    for r in rows.start..rows.end.min(HH) {
        src.read(2 * r, 0, &mut a);
        src.read(2 * r + 1, 0, &mut b);
        pixels::halve_row(&a, &b, &mut out[r * HW..(r + 1) * HW]);
    }
}

/// Which of an app's frames the half-size copy (`halve`) was made from, and how far: it is made a
/// part a frame while the window is on its way to small, and drawn from once whole.
#[derive(Clone, Copy, Debug, Default)]
pub struct HalfState {
    owner: u32,
    /// The app's present count when it was begun (the buffer index repeats every two presents).
    frame: u32,
    rows: usize,
    /// It may be drawn from: whole for this use. An app that drew a new frame while its window is
    /// small (a timer, a spinner) has it made again a part a frame while the window goes on
    /// drawing from it (half old, half new for a frame, unseen that small): never back to nearest
    /// sampling and again, which would make the small window flicker between the two.
    whole: bool,
    begun: bool,
}

impl HalfState {
    /// The next `rows` rows of `src` (app `owner`'s `frame`th frame) made half size into `px`
    /// (HW x HH). Whether `px` may be drawn from now.
    pub fn step(&mut self, px: &mut [u32], owner: u32, frame: u32, src: &dyn Frame, rows: usize) -> bool {
        if !self.begun || self.owner != owner {
            *self = HalfState { owner, frame, rows: 0, whole: false, begun: true };
        } else if self.frame != frame {
            self.frame = frame;
            self.rows = 0;
        }
        if self.rows < HH {
            let to = (self.rows + rows.max(1)).min(HH);
            halve(src, px, self.rows..to);
            self.rows = to;
        }
        self.whole |= self.rows >= HH;
        self.whole
    }

    /// `rows` of `src`, the app's `frame`th, were handed over, and nothing else of it changed: they are made again.
    pub fn again(&mut self, px: &mut [u32], frame: u32, src: &dyn Frame, rows: core::ops::Range<usize>) {
        halve(src, px, rows.start.min(HH)..rows.end.min(HH));
        self.frame = frame;
    }
    /// All of a frame of app `owner`'s is in it, whichever: it may be drawn from.
    pub fn as_handed(&mut self, owner: u32) -> bool {
        self.whole |= self.is_of(owner) && self.rows >= HH;
        self.whole_of(owner) && self.rows >= HH
    }

    /// The window is not small (or there is none): the next use draws from the copy only once it
    /// is whole for that use (made again if the app drew since; at once if it did not).
    pub fn rest(&mut self) {
        self.whole = false;
    }

    /// All of app `owner`'s `frame`th frame is in it.
    pub fn is_all_of(&self, owner: u32, frame: u32) -> bool {
        self.is_of(owner) && self.frame == frame && self.rows >= HH
    }
    /// It is app `owner`'s; and may be drawn from.
    pub fn is_of(&self, owner: u32) -> bool {
        self.begun && self.owner == owner
    }
    pub fn whole_of(&self, owner: u32) -> bool {
        self.whole && self.is_of(owner)
    }
}

/// `n` zeros, or nothing where there is no room for them (never a failed allocation that takes
/// the runtime down).
fn room<T: Clone + Default>(v: &mut Vec<T>, n: usize) -> bool {
    if v.len() < n {
        if v.try_reserve_exact(n - v.len()).is_err() {
            return false;
        }
        v.resize(n, T::default());
    }
    true
}

// ---- what is behind the windows

/// All the way out of focus: 12 pt, and this much darker. (A third darker made a heavy grey of a white Home.)
const DARK: f32 = 0.18;
/// How far out of focus the pictures of it are (device px, one standard deviation): as it is; read half its size; read a quarter its size
/// and spread again; and each further one is a few running means of the one before (how often, over how many of its pixels). Between two
/// of them stands every one that is needed: nothing of it goes in steps.
const FOCUS: [f32; LEVELS + 2] = [0.0, 1.0, 2.0, 5.0, 11.0, 24.5];
const MEANS: [(usize, usize); LEVELS - 1] = [(2, 3), (3, 5), (3, 11)];
const LEVELS: usize = 4;
const LEVEL: usize = QW * QH;
/// The columns of the glass that are looked at together for what half its size does not show (`fine`), and by how much a colour may be
/// another one there that is the same to the eye.
const BLOCK: usize = 16;
const ALIKE: u8 = 3;
/// With more of it in the picture than this (a photograph) it is shown as it is or half its size, never both over each other.
const BUSY: usize = H * W / BLOCK * 5 / 8;
/// Signs that can be away from it at once.
pub const AWAY: usize = 4;
pub type Away = [Option<(Rect, u32)>; AWAY];
/// What is under a sign's place, as its colour (no page has this one): in each row what the page has beside the place there. (A key at the foot of a page
/// stands on what scrolls and grows pale under it: one colour in its place was a box with four edges, 27 December.)
pub const BESIDE: u32 = 0;

/// Columns `a..` of the glass in `out`, of a place from column `x0` to `x1` with these colours left and right of it.
fn as_beside(out: &mut [u32], a: usize, [x0, x1]: [i32; 2], sides: [Option<u32>; 2]) {
    let (l, r) = match sides {
        [Some(l), Some(r)] => (l, r),
        [Some(one), None] | [None, Some(one)] => (one, one),
        [None, None] => return,
    };
    if l == r {
        return pixels::fill(out, l);
    }
    let wide = (x1 - x0).max(1);
    for (i, p) in out.iter_mut().enumerate() {
        let k = ((a as i32 + i as i32 - x0) * 256 / wide).clamp(0, 256) as u32;
        let of = |by: u32| ((l >> by & 255) * (256 - k) + (r >> by & 255) * k) >> 8;
        *p = 0xff00_0000 | of(16) << 16 | of(8) << 8 | of(0);
    }
}

/// How what is behind is shown: while this stays the same, nothing of it need be drawn. It never moves: it only gets out of focus and
/// darker. (Version 13 of the canvas pushed Home's signs aside as one of them opened. 25 December, the owner: "all the apps gliding in the
/// center on the home screen is not really smooth".)
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Focus {
    /// As it is.
    Clear,
    /// Between two of its pictures (`FOCUS`; 256ths of a step), with this much of its light (of 256).
    Soft { step: u32, keep: u32 },
}

impl Focus {
    /// A colour in the light what is behind has.
    pub fn lit(&self, colour: u32) -> u32 {
        match self {
            Focus::Soft { keep, .. } if *keep < 256 => mix(0, colour, *keep),
            _ => colour | 0xff00_0000,
        }
    }
}

/// How far out of focus it is (device px) `v` of the way. How sharp a picture looks changes most over the first pixels it is out of focus
/// and hardly any more after ten of them: so the first come slowly and the last fast, and it is lost and found as evenly over the whole
/// way as its light is, not in three pictures of it.
fn blur(v: f32) -> f32 {
    const EVEN: f32 = 9.0;
    EVEN * v * math::sqrtf(v) + (FOCUS[LEVELS + 1] - EVEN) * v * v * v * v * v * v
}

/// How what is behind is shown `veil` of the way out of focus and dark (app_motion.rs `Look`).
pub fn focus(veil: f32) -> Focus {
    let v = veil.clamp(0.0, 1.0);
    let (keep, blur) = (256 - (DARK * v * 256.0 + 0.5) as u32, blur(v));
    if keep == 256 && blur < 0.05 || cfg!(small_catalog) {
        return Focus::Clear;
    }
    let mut step = 0;
    for k in 0..LEVELS + 1 {
        if blur >= FOCUS[k] {
            // (two pictures over each other are out of focus as far as the mean of their squares is)
            let (a, b) = (FOCUS[k] * FOCUS[k], FOCUS[k + 1] * FOCUS[k + 1]);
            step = k as u32 * 256 + (((blur * blur - a) / (b - a)).min(1.0) * 256.0 + 0.5) as u32;
        }
    }
    Focus::Soft { step, keep }
}

/// Which of its pictures a step begins at, and how far it is to the next (of 256).
fn between(step: u32) -> (usize, u32) {
    let k = (step / 256) as usize;
    if k > LEVELS { (LEVELS, 256) } else { (k, step % 256) }
}

/// A picture that is seen out of focus, read once and made small: what is behind the windows. (Any application's; and every row of
/// it may be shown at a step of its own: `at`.)
#[derive(Default)]
pub struct Behind {
    /// Half its size (HW x HH), as it was read, down to this row.
    half: Vec<u32>,
    rows: usize,
    /// Where that does not show all there is: for each row of the glass a bit for every `BLOCK` of its columns. Only there it is read again
    /// when it is all but clear (a sixth of Home). And whether that is most of it (`BUSY`).
    fine: Vec<u64>,
    busy: bool,
    /// A quarter of its size, `LEVELS` times, each further out of focus than the one before, with
    /// the signs that are away left out of it; how many of them are made.
    soft: Vec<u32>,
    made: usize,
    away: Away,
    /// As large as one of them, while they are made.
    side: Vec<u32>,
    /// The row that is being drawn, between two of the half picture's, and between two of one or two quarter ones', a pixel more at either
    /// end; of which row, step and light that is; and one row of the glass.
    line: Vec<u32>,
    below: Vec<u32>,
    other: Vec<u32>,
    line_of: Option<(usize, u32, u32)>,
    spare: Vec<u32>,
}

impl Behind {
    /// Another picture stands behind now: it is read anew.
    pub fn forget(&mut self) {
        (self.rows, self.made) = (0, 0);
    }

    /// It is read and small.
    pub fn ready(&self) -> bool {
        self.rows >= HH
    }

    /// Some of it is.
    pub fn begun(&self) -> bool {
        self.rows > 0
    }

    /// The next `rows` half rows of it read from `of`. Whether it is all there.
    pub fn take(&mut self, of: &dyn Frame, rows: usize) -> bool {
        if self.rows < HH && room(&mut self.half, HW * HH) && room(&mut self.fine, H) && self.lines_there() {
            let to = (self.rows + rows).min(HH);
            self.read(of, self.rows..to);
            self.rows = to;
        }
        self.ready()
    }

    /// The next part of all its pictures, with nothing left out of them: `rows` half rows of it read from `of`, or one of the four. Whether
    /// they are all there: from then on `at` shows any row of it at any step.
    #[allow(dead_code)]
    pub fn ahead(&mut self, of: &dyn Frame, rows: usize) -> bool {
        if !self.ready() {
            self.take(of, rows);
            return false;
        }
        self.soften(&[None; AWAY], 1)
    }

    /// It changed in `part`, a little: that is read again.
    pub fn again(&mut self, of: &dyn Frame, part: Rect) {
        let part = part.on_glass(0);
        if self.rows < HH || part.w <= 0 || part.h <= 0 {
            return; // (all of it is, when it is needed)
        }
        // (a row beside it is read between what changed and what did not)
        self.read(of, (part.y as usize / 2).saturating_sub(1)..((part.y + part.h + 1) as usize / 2 + 1).min(HH));
        self.made = 0;
    }

    fn lines_there(&mut self) -> bool {
        room(&mut self.line, HW + 2) && room(&mut self.below, QW + 2) && room(&mut self.other, QW) && room(&mut self.spare, W)
    }

    /// Its half rows `rows`, and what of it they do not show. (Never inlined: its rows stay out of the caller's frame.)
    #[inline(never)]
    fn read(&mut self, of: &dyn Frame, rows: core::ops::Range<usize>) {
        let (mut over, mut a, mut b) = ([0u32; W], [0u32; W], [0u32; W]);
        let last = rows.end;
        if rows.start > 0 {
            of.read(2 * rows.start - 1, 0, &mut over);
        }
        for r in rows {
            of.read(2 * r, 0, &mut a);
            of.read(2 * r + 1, 0, &mut b);
            pixels::halve_row(&a, &b, &mut self.half[r * HW..(r + 1) * HW]);
            // (the last row of the pair lies between this one and the next)
            if r > 0 {
                self.look(2 * r - 1, &over);
            }
            self.look(2 * r, &a);
            if r + 1 == HH {
                self.look(2 * r + 1, &b);
            }
            pixels::copy(&mut over, &b);
        }
        self.line_of = None;
        if last == HH || self.ready() {
            self.busy = self.fine.iter().map(|bits| bits.count_ones() as usize).sum::<usize>() > BUSY;
        }
    }

    /// Where half its size, read back, is not what its row `y` `is`.
    fn look(&mut self, y: usize, is: &[u32]) {
        self.lines(0, 0, 256, y);
        fold(&self.line, 2, 0, W, &mut self.spare);
        self.fine[y] = pixels::unlike(&self.spare, is, ALIKE);
    }

    /// It is to be shown so, without the signs `away`: what is needed for that is made. How it can
    /// be shown (as it is, where there is no room for the pictures).
    #[inline(never)]
    pub fn show(&mut self, of: &dyn Frame, focus: Focus, away: &Away) -> Focus {
        let Focus::Soft { step, .. } = focus else { return focus };
        if !self.take(of, HH) || step > 256 && !self.soften(away, LEVELS) {
            return Focus::Clear;
        }
        self.line_of = None;
        focus
    }

    /// The next `n` of the four pictures a quarter its size, without the signs `away`. Whether they are all there.
    #[inline(never)]
    fn soften(&mut self, away: &Away, n: usize) -> bool {
        if !(room(&mut self.soft, LEVELS * LEVEL) && room(&mut self.side, LEVEL)) {
            return false;
        }
        if self.made > 0 && self.away != *away {
            self.made = 0;
        }
        for k in self.made..(self.made + n).min(LEVELS) {
            if k == 0 {
                self.away = *away;
                self.quarter();
            } else {
                let (times, over) = MEANS[k - 1];
                let (from, to) = self.soft[(k - 1) * LEVEL..(k + 1) * LEVEL].split_at_mut(LEVEL);
                // down the picture, turned on its side, down it again, and turned back
                means(from, to, &mut self.side, QW, QH, times, over);
                pixels::turn(to, &mut self.side, QW, QH);
                pixels::copy(to, &self.side);
                means_in(to, &mut self.side, QH, QW, times, over);
                pixels::turn(to, &mut self.side, QH, QW);
                pixels::copy(to, &self.side);
            }
            self.made = k + 1;
        }
        self.made == LEVELS
    }

    /// The first of them: a quarter of its size, and no more.
    fn quarter(&mut self) {
        let mut a = [0u32; HW];
        let mut b = [0u32; HW];
        for y in 0..QH {
            for (row, y) in [(&mut a, 2 * y), (&mut b, 2 * y + 1)] {
                pixels::copy(row, &self.half[y * HW..(y + 1) * HW]);
                for (r, ground) in self.away.iter().flatten() {
                    let r = halved(*r);
                    let Some((x0, x1)) = r.columns(y, 0, HW) else { continue };
                    if *ground == BESIDE {
                        let sides = [x0.checked_sub(1).filter(|_| r.x > 0), Some(x1).filter(|x| *x < HW)].map(|x| x.map(|x| row[x]));
                        as_beside(&mut row[x0..x1], x0, [r.x, r.x + r.w], sides);
                    } else {
                        pixels::fill(&mut row[x0..x1], *ground);
                    }
                }
            }
            pixels::halve_row(&a, &b, &mut self.soft[y * QW..(y + 1) * QW]);
        }
    }

    /// The rows of the small pictures that row `y` of the glass lies between are read between them: those of the picture `k` and, `w` of
    /// the way (of 256), of the next.
    fn lines(&mut self, k: usize, w: u32, keep: u32, y: usize) {
        if k < 2 {
            // (the glass's rows lie a quarter to either side of a small row's middle)
            let (r, at) = ((y + 1) / 2, if y % 2 == 1 { 1 } else { 3 });
            let (up, down) = (r.saturating_sub(1), r.min(HH - 1));
            pixels::rows_between(&self.half[up * HW..(up + 1) * HW], &self.half[down * HW..(down + 1) * HW], at, 2, &mut self.line[1..HW + 1]);
            (self.line[0], self.line[HW + 1]) = (self.line[1], self.line[HW]);
        }
        if k > 1 || k == 1 && w > 0 {
            let (r, at) = ((y + 2) / 4, 1 + 2 * ((y + 2) % 4) as u32);
            let (up, down) = (r.saturating_sub(1), r.min(QH - 1));
            let soft = &self.soft;
            let line = |level: usize, out: &mut [u32]| pixels::rows_between(&soft[level * LEVEL + up * QW..][..QW], &soft[level * LEVEL + down * QW..][..QW], at, 3, out);
            let below = &mut self.below[1..QW + 1];
            match (k, w) {
                (1, _) => line(0, below),
                (_, 256..) => line(k - 1, below),
                _ => line(k - 2, below),
            }
            if k > 1 && w > 0 && w < 256 {
                line(k - 1, &mut self.other[..QW]);
                pixels::blend(below, &self.other[..QW], w);
            }
            if k > 1 && keep < 256 {
                pixels::dim(below, keep);
            }
            (self.below[0], self.below[QW + 1]) = (self.below[1], self.below[QW]);
        }
    }

    /// Row `y` of it, read from `of` where that is needed, as far out of focus as `step` says (`FOCUS`; 256ths, up to 5 * 256) and with `keep`
    /// of its light (of 256): from `x0` to `x1`, into `out` (all of the glass's row). The step may be another one in every row. (What it
    /// needs is made: `show`, or `ahead`.)
    pub fn at(&mut self, of: &dyn Frame, step: u32, keep: u32, y: usize, x0: usize, x1: usize, out: &mut [u32]) {
        let (k, w) = between(step);
        if self.line_of != Some((y, step, keep)) {
            self.lines(k, w, keep, y);
            self.line_of = Some((y, step, keep));
        }
        if k > 1 {
            return fold(&self.below, 4, x0, x1, out);
        }
        fold(&self.line, 2, x0, x1, out);
        if k == 0 {
            self.nearly(of, y, w, x0, x1, out);
        } else if w > 0 {
            fold(&self.below, 4, x0, x1, &mut self.spare);
            pixels::blend(&mut out[x0..x1], &self.spare[x0..x1], w);
        }
        if keep < 256 {
            pixels::dim(&mut out[x0..x1], keep);
        }
    }

    /// Row `y` of what is behind from `x0` to `x1`, into `out` (all of the glass's row).
    fn row(&mut self, of: &dyn Frame, focus: Focus, away: &Away, y: usize, x0: usize, x1: usize, out: &mut [u32]) {
        if x0 >= x1 {
            return;
        }
        // (the signs that are away are left out of the quarter pictures; read half its size, the two pixels round one have something of it too)
        let by = match focus {
            Focus::Clear => {
                of.read(y, x0, &mut out[x0..x1]);
                0
            }
            Focus::Soft { step, keep } => {
                // (a photograph is as it is, or half its size: both of it, all over the glass, is more than a frame has time for)
                let step = if self.busy && step < 256 { (step + 128) / 256 * 256 } else { step };
                self.at(of, step, keep, y, x0, x1, out);
                if step >= 512 {
                    return;
                }
                2
            }
        };
        for (r, ground) in away.iter().flatten() {
            let r = Rect { x: r.x - by, y: r.y - by, w: r.w + 2 * by, h: r.h + 2 * by };
            let Some((a, b)) = r.columns(y, x0, x1) else { continue };
            if *ground == BESIDE {
                let side = |x: i32| {
                    let mut one = [0u32; 1];
                    (0..W as i32).contains(&x).then(|| of.read(y, x as usize, &mut one))?;
                    Some(focus.lit(one[0] | 0xff00_0000))
                };
                as_beside(&mut out[a..b], a, [r.x, r.x + r.w], [side(r.x - 1), side(r.x + r.w)]);
            } else {
                pixels::fill(&mut out[a..b], focus.lit(*ground));
            }
        }
    }

    /// `out` has the row half its size: where it has detail it is as it is, but for `soft` of 256.
    fn nearly(&mut self, of: &dyn Frame, y: usize, soft: u32, x0: usize, x1: usize, out: &mut [u32]) {
        let bits = self.fine[y];
        let mut k = x0 / BLOCK;
        while k * BLOCK < x1 {
            let on = (bits >> k).trailing_ones() as usize;
            if on == 0 {
                k += 1;
                continue;
            }
            let (a, b) = ((k * BLOCK).max(x0), ((k + on) * BLOCK).min(x1));
            if soft == 0 {
                of.read(y, a, &mut out[a..b]);
            } else {
                of.read(y, a, &mut self.spare[a..b]);
                pixels::blend(&mut out[a..b], &self.spare[a..b], 256 - soft);
            }
            k += on;
        }
    }
}

/// A sign's place in the half-size picture: all of what it touches (round it is Home's ground).
fn halved(r: Rect) -> Rect {
    let (x0, y0) = (r.x.div_euclid(2), r.y.div_euclid(2));
    Rect { x: x0, y: y0, w: (r.x + r.w + 1).div_euclid(2) - x0, h: (r.y + r.h + 1).div_euclid(2) - y0 }
}

/// Columns `x0..x1` of a row read from one `by` (2 or 4) times smaller, a pixel more at either end
/// of it: the glass's pixels lie between two of its own.
fn fold(line: &[u32], by: usize, x0: usize, x1: usize, out: &mut [u32]) {
    let half = by / 2;
    let (first, last) = ((x0 + half) / by, (x1 + half).div_ceil(by));
    // the pairs that lie within the span whole, in one go; those at its ends pixel by pixel
    let (a, b) = ((x0 + half).div_ceil(by), (x1 + half) / by);
    if a < b {
        let at = by * a - half;
        if by == 4 {
            pixels::four_fold(&line[a..], b - a, &mut out[at..]);
        } else {
            pixels::two_fold(&line[a..], b - a, &mut out[at..]);
        }
    }
    for k in (first..a.min(last)).chain(b.max(a)..last) {
        for i in 0..by {
            let x = by * k + i;
            if x >= x0 + half && x < x1 + half {
                out[x - half] = pixels::between(line[k], line[k + 1], 1 + 2 * i as u32, if by == 4 { 3 } else { 2 });
            }
        }
    }
}

/// Running means down a picture `w` wide and `h` high, `times` one after the other, each over
/// `over` of its rows; `spare` is as large.
fn means(from: &[u32], to: &mut [u32], spare: &mut [u32], w: usize, h: usize, times: usize, over: usize) {
    mean(from, to, w, h, over);
    for _ in 1..times {
        pixels::copy(spare, to);
        mean(spare, to, w, h, over);
    }
}

fn means_in(px: &mut [u32], spare: &mut [u32], w: usize, h: usize, times: usize, over: usize) {
    for _ in 0..times {
        pixels::copy(spare, px);
        mean(spare, px, w, h, over);
    }
}

#[inline(never)]
fn mean(from: &[u32], to: &mut [u32], w: usize, h: usize, over: usize) {
    let r = over / 2;
    let row = |y: isize| {
        let y = y.clamp(0, h as isize - 1) as usize;
        &from[y * w..(y + 1) * w]
    };
    let mut sums = [0u16; 4 * QH];
    let sums = &mut sums[..4 * w];
    // (as if row 0 were the one before it already)
    for y in -(r as isize) - 1..r as isize {
        for (s, px) in sums.chunks_exact_mut(4).zip(row(y)) {
            for (c, s) in s.iter_mut().enumerate() {
                *s += (px >> (8 * c) & 255) as u16;
            }
        }
    }
    let share = (32768 / over + (32768 % over * 2 / over)) as i16;
    for y in 0..h {
        pixels::mean_step(sums, row(y as isize + r as isize), row(y as isize - r as isize - 1), share, &mut to[y * w..(y + 1) * w]);
    }
}

// ---- the window

/// The curve of the phone's corners (violet's corner.rs `CURVE`): |x|^n + |y|^n = 1. Home's signs
/// are circles (its canvas's `round_rect`).
pub const CURVE: f32 = 2.639;
pub const CIRCLE: f32 = 2.0;

/// The window's outline.
struct Cut {
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    /// How far along its sides the bend of a corner reaches, and its curve.
    bend: f32,
    n: f32,
}

/// What of a row the outline takes in: a part of each pixel from `o0`, all of them from `i0` to
/// `i1`, a part of each again to `o1`.
#[derive(Clone, Copy)]
struct Span {
    o0: usize,
    i0: usize,
    i1: usize,
    o1: usize,
}

impl Cut {
    /// Corners on the curve `n` that look as round as `corner`: the circle that cuts as much off at
    /// 45 degrees. Where a side is too short for the soft bend it is a rounder one, up to the circle
    /// itself.
    fn new(x0: f32, y0: f32, x1: f32, y1: f32, corner: f32, n: f32) -> Cut {
        const HALF: f32 = 1.0 - core::f32::consts::FRAC_1_SQRT_2;
        let half = (x1 - x0).min(y1 - y0) / 2.0;
        let corner = corner.min(half);
        if corner < 0.05 {
            return Cut { x0, y0, x1, y1, bend: 0.0, n };
        }
        let soft = HALF / (1.0 - powf(0.5, 1.0 / n));
        if corner * soft <= half {
            return Cut { x0, y0, x1, y1, bend: corner * soft, n };
        }
        let n = (core::f32::consts::LN_2 / -ln(1.0 - HALF * corner / half)).clamp(CIRCLE, n);
        Cut { x0, y0, x1, y1, bend: half, n }
    }

    /// How far in from its side the outline stands `t` below its top (or above its foot).
    fn inset(&self, t: f32) -> f32 {
        if t >= self.bend {
            return 0.0;
        }
        let u = 1.0 - t.max(0.0) / self.bend;
        self.bend * (1.0 - powf(1.0 - powf(u, self.n), 1.0 / self.n))
    }

    /// How far outside the outline the middle of pixel (x, y) stands (negative: inside). A pixel
    /// half a pixel in or more is whole, one half a pixel out is none of it: as Home and every page
    /// draw their own corners (violet's canvas.rs, corner.rs), so that a window in its sign's place
    /// has the sign's own edge.
    fn out(&self, x: usize, y: usize) -> f32 {
        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
        let a = (px - self.x0).min(self.x1 - px);
        let b = (py - self.y0).min(self.y1 - py);
        if a >= self.bend || b >= self.bend {
            return -a.min(b);
        }
        let (u, v) = (1.0 - a / self.bend, 1.0 - b / self.bend);
        let (un, vn) = (powf(u, self.n), powf(v, self.n));
        let g = un + vn;
        if g < 0.25 {
            return -self.bend * 0.25;
        }
        let far = powf(g, 1.0 / self.n);
        let (du, dv) = (if u > 0.0 { un / u } else { 0.0 }, if v > 0.0 { vn / v } else { 0.0 });
        self.bend * (far - 1.0) * (g / far) / math::sqrtf(du * du + dv * dv)
    }

    /// Row `y` of it, and `by` more all round.
    fn row(&self, y: usize, by: f32) -> Option<Span> {
        let (top, foot) = (y as f32 - self.y0, self.y1 - y as f32 - 1.0);
        if top <= -1.0 - by || foot <= -1.0 - by {
            return None;
        }
        // (from the nearer of its two ends: where the outline may enter the row, and by where it
        // has left it; an edge half a pixel to either side of it reaches 0.21 rows further at most)
        let t = top.min(foot);
        let (far, near) = if self.bend == 0.0 { (0.0, 0.0) } else { (self.inset(t - 0.21), self.inset(t + 1.21 + by)) };
        let (slack, on) = (if far > 0.0 { 0.21 } else { 0.0 }, |x: i32| x.clamp(0, W as i32) as usize);
        // (never a pixel beyond its own, `Window::bounds`: no column is made ready for one)
        let (o0, o1) = (on(floor(self.x0 - by + (near - slack).max(0.0))), on(ceil(self.x1 + by - (near - slack).max(0.0))));
        let (i0, i1) = (on(ceil(self.x0 + far + slack)), on(floor(self.x1 - far - slack)));
        // (a row at its top or foot that is not all in it has no whole pixel)
        let (i0, i1) = if t < 0.0 || i0 >= i1 { (o1, o1) } else { (i0, i1) };
        (o0 < o1).then_some(Span { o0, i0, i1, o1 })
    }
}

/// How sharply the pixels between two of a picture's are told apart: read `scale` times its size
/// it is 1, evenly between them; from 0.93 on more and more of them are one or the other, whole,
/// until at full size all of them are. (A page at 0.99 of its size read evenly is soft in bands
/// that wander over it as it grows, and sharp at once when it arrives.)
fn steep(scale: f32) -> f32 {
    1.0 + ((scale - 0.93) / 0.07).clamp(0.0, 1.0) * 11.0
}

/// Reads a picture larger or smaller than it is, a row of the glass at a time.
#[derive(Default)]
struct Reader {
    /// For each column of the glass: which of the picture's, and how far toward the next (256ths);
    /// and where the run of whole ones ends that begins there.
    at: Vec<u16>,
    toward: Vec<u8>,
    run: Vec<u16>,
    runs: bool,
    steep: f32,
    /// The picture's columns that are read, and its size.
    from: usize,
    to: usize,
    high: usize,
    /// Two of its rows, one after the other, a pixel more at their end, and the one between them.
    rows: Vec<u32>,
    held: [usize; 2],
    /// Which of the three the glass's row is.
    line: usize,
    /// A curtain's line: how deep it is at each column, and how much of a depth is a distance there; where it is lowest; and between which
    /// columns it only gets less deep from there. (Beside those the page under it has its round corners.)
    foot: Vec<[f32; 2]>,
    low: usize,
    sides: (usize, usize),
    /// The same in whole rows, and how much of the page is gone so many rows over it (of 256).
    deep: Vec<i16>,
    sinks: Vec<u16>,
}

const LINE: usize = W + 2;
/// Runs at least this long on average are copied.
const LONG: usize = 20;

impl Reader {
    fn room(&mut self) -> bool {
        room(&mut self.at, W) && room(&mut self.toward, W) && room(&mut self.run, W) && room(&mut self.rows, 3 * LINE)
    }

    /// The line of a curtain, worked out once a frame. False: there is no room for it.
    fn hangs(&mut self, c: &Curtain, drop: bool) -> bool {
        if !(room(&mut self.foot, W) && room(&mut self.deep, W) && room(&mut self.sinks, Curtain::CLEAR as usize)) {
            return false;
        }
        c.line(drop, &mut self.foot[..W]);
        self.deep.iter_mut().zip(&self.foot).for_each(|(deep, foot)| *deep = foot[0] as i16);
        self.sinks.iter_mut().enumerate().for_each(|(over, by)| *by = (c.rim(over as f32) * 256.0 + 0.5) as u16);
        let deep = |x: usize| self.foot[x][0];
        self.low = (0..W).fold(0, |low, x| if deep(x) > deep(low) { x } else { low });
        let left = (0..self.low).fold(self.low, |least, x| if deep(x) < deep(least) { x } else { least });
        let right = (self.low..W).fold(self.low, |least, x| if deep(x) <= deep(least) { x } else { least });
        self.sides = (left, right + 1);
        true
    }

    /// How far outside that line the middle of pixel (x, y) stands (negative: inside).
    fn past(&self, x: usize, y: usize) -> f32 {
        (y as f32 + 0.5 - self.foot[x][0]) * self.foot[x][1]
    }

    /// Row `y` of what hangs above it, and `by` more: what hangs round its lowest place, and the corners beside that where they are by themselves.
    fn hanging(&self, y: usize, by: f32) -> [Option<Span>; 3] {
        let past = |p: &[f32; 2]| (y as f32 + 0.5 - p[0]) * p[1];
        let (a, b) = self.sides;
        // (towards its lowest place it only gets deeper, and from there less deep)
        let deeper = |from: usize, to: usize| {
            let part = &self.foot[from..to];
            (from + part.partition_point(|p| past(p) >= 0.5 + by), from + part.partition_point(|p| past(p) > -0.5))
        };
        let shallower = |from: usize, to: usize| {
            let part = &self.foot[from..to];
            (from + part.partition_point(|p| past(p) < 0.5 + by), from + part.partition_point(|p| past(p) <= -0.5))
        };
        let ((mut o0, i0), (mut o1, i1)) = (deeper(a, self.low), shallower(self.low, b));
        let (mut i0, mut i1) = if i0 >= i1 { (o1, o1) } else { (i0, i1) };
        let ((l1, l), (r1, r)) = (shallower(0, a), deeper(b, W));
        // (a row that is in it as far as a corner goes on into that)
        let (mut left, mut right) = (l1 > 0, r1 < W);
        if i0 == a && l == a {
            (o0, i0, left) = (0, 0, false);
        }
        if i1 == b && r == b {
            (o1, i1, right) = (W, W, false);
        }
        [
            (o0 < o1).then_some(Span { o0, i0, i1, o1 }),
            left.then_some(Span { o0: 0, i0: 0, i1: l, o1: l1 }),
            right.then_some(Span { o0: r1, i0: r, i1: W, o1: W }),
        ]
    }

    /// The glass's columns `u..v` of a picture `wide` by `high` whose left edge stands at `x0`,
    /// `k` of its pixels to one of the glass's.
    #[inline(never)]
    fn columns(&mut self, u: usize, v: usize, x0: f32, k: f32, steep: f32, wide: usize, high: usize) {
        for x in u..v {
            let (i, w) = part((x as f32 + 0.5 - x0) * k - 0.5, wide, steep);
            (self.at[x], self.toward[x]) = (i as u16, w as u8);
        }
        self.runs = steep > 2.0;
        if self.runs {
            let mut count = 0;
            for x in (u..v).rev() {
                let on = x + 1 < v && self.toward[x] == 0 && self.toward[x + 1] == 0 && self.at[x + 1] == self.at[x] + 1;
                self.run[x] = if on { self.run[x + 1] } else { x as u16 + 1 };
                count += usize::from(!on);
            }
            // (short runs take longer one by one than all of the row read between its pixels, which is the same: a closing began with a
            // frame of 17 ms on the Moto G Play, 9 of them for runs of a few pixels)
            self.runs = count * LONG < v - u;
        }
        (self.from, self.to) = if u < v { (self.at[u] as usize, (self.at[v - 1] as usize + 2).min(wide)) } else { (0, 0) };
        (self.steep, self.high, self.held) = (steep, high, [usize::MAX; 2]);
    }

    /// The picture's row at `at` (its rows' middles at whole numbers), read as it is needed.
    fn row(&mut self, of: &dyn Frame, at: f32) {
        let (r, w) = part(at, self.high, self.steep);
        let k = self.fetch(of, r, r + 1);
        self.line = k;
        if w > 0 {
            let j = self.fetch(of, r + 1, r);
            let (rows, between) = self.rows.split_at_mut(2 * LINE);
            pixels::mix_rows(&rows[k * LINE + self.from..k * LINE + self.to], &rows[j * LINE + self.from..j * LINE + self.to], w, &mut between[self.from..self.to]);
            between[self.to] = between[self.to - 1];
            self.line = 2;
        }
    }

    /// Row `want` of the picture in one of the two, without letting go of `keep`.
    fn fetch(&mut self, of: &dyn Frame, want: usize, keep: usize) -> usize {
        if let Some(k) = self.held.iter().position(|&h| h == want) {
            return k;
        }
        let k = usize::from(self.held[0] == keep);
        let row = &mut self.rows[k * LINE..(k + 1) * LINE];
        of.read(want, self.from, &mut row[self.from..self.to]);
        row[self.to] = row[self.to - 1];
        self.held[k] = want;
        k
    }

    /// The glass's columns `u..v` of the row.
    fn across(&self, u: usize, v: usize, out: &mut [u32]) {
        let row = &self.rows[self.line * LINE..(self.line + 1) * LINE];
        if !self.runs {
            return pixels::stretch(row, &self.at, &self.toward, u, v, out);
        }
        let mut x = u;
        while x < v {
            let (end, i, w) = ((self.run[x] as usize).clamp(x + 1, v), self.at[x] as usize, self.toward[x] as u32);
            if w == 0 {
                pixels::copy(&mut out[x - u..end - u], &row[i..i + end - x]);
            } else {
                out[x - u] = mix(row[i], row[i + 1], w);
            }
            x = end;
        }
    }
}

/// Which of a picture's `n` rows or columns `at` falls on, and how far toward the next (256ths).
fn part(at: f32, n: usize, steep: f32) -> (usize, u32) {
    let at = at.clamp(0.0, n as f32 - 1.0);
    let i = at as usize;
    let f = (at - i as f32) * 256.0;
    if steep <= 1.0 {
        return (i, (f as u32).min(255));
    }
    let f = (f - 128.0) * steep + 128.0;
    if f <= 0.0 {
        (i, 0)
    } else if f >= 255.0 {
        ((i + 1).min(n - 1), 0)
    } else {
        (i, f as u32)
    }
}

/// The sign a window comes out of or goes into.
#[derive(Clone, Copy)]
pub struct Sign<'a> {
    /// The picture it is in, and where.
    pub of: &'a dyn Frame,
    pub at: Rect,
    /// Its corner: this much of its foot stays the window's foot, what the window is longer by goes in above it.
    pub corner: i32,
    /// The rows from its top that hold its name, and the tone of its box.
    pub name_rows: i32,
    pub tone: u32,
}

/// A window, and what stands in it (app_motion.rs `Look`; shares of 256).
pub struct Window<'a> {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
    pub corner: f32,
    /// The curve its corners are on (`CURVE`, `CIRCLE`).
    pub curve: f32,
    pub there: u32,
    /// How light a line runs round it, one pixel wide (of 256 to white).
    pub line: u32,
    /// The page's ground, the page, and the page half its size, when that is made and the window
    /// is small.
    pub paper: u32,
    pub page: u32,
    pub of: Option<&'a dyn Frame>,
    pub half: Option<Flat<'a>>,
    pub sign: u32,
    pub name: u32,
    pub from: Option<Sign<'a>>,
    /// It is a curtain (curtain.rs): all of the glass above this line, the rows of its page gone up with it. And whether it is as black as
    /// the drop round the camera, and there is one.
    pub curtain: Option<(Curtain, bool)>,
}

impl Window<'_> {
    /// The pixels of the glass it touches.
    pub fn bounds(&self) -> Rect {
        let by = if self.line > 0 { 1.0 } else { 0.0 };
        if let Some((c, drop)) = self.curtain {
            return Rect { x: 0, y: 0, w: W as i32, h: ceil(c.low(drop) + by) };
        }
        let (x, y) = (floor(self.x0 - by), floor(self.y0 - by));
        Rect { x, y, w: ceil(self.x1 + by) - x, h: ceil(self.y1 + by) - y }
    }

    /// What is seen round it, `by` wide: a window of one colour under it, `there` of 256.
    pub fn round(&self, by: f32, colour: u32, there: u32) -> Window<'static> {
        let (x0, y0, x1, y1) = (self.x0 - by, self.y0 - by, self.x1 + by, self.y1 + by);
        let corner = if self.corner > 0.0 { self.corner + by } else { 0.0 };
        Window { x0, y0, x1, y1, corner, curve: self.curve, there, line: 0, paper: colour, page: 0, of: None, half: None, sign: 0, name: 0, from: None, curtain: None }
    }
}

/// What a frame of a movement left on the glass: how what is behind was shown, and all of the glass
/// that its windows stood on and the signs they are away from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Last {
    pub focus: Focus,
    pub away: Away,
    pub windows: Option<Rect>,
}

impl Last {
    /// No movement yet: what is behind it is on the glass as it is.
    pub const NONE: Last = Last { focus: Focus::Clear, away: [None; AWAY], windows: None };

    pub fn of(focus: Focus, away: Away, windows: &[Window]) -> Last {
        let all = windows.iter().map(|w| w.bounds()).chain(away.iter().flatten().map(|(r, _)| *r));
        Last { focus, away, windows: all.reduce(Rect::with) }
    }

    /// What has to be drawn of the frame `next` after it, from row `band` on: all of it, or, while
    /// what is behind stands still, only where the windows were and are, and where what is behind
    /// `changed` itself.
    pub fn to(&self, next: &Last, changed: Option<Rect>, band: usize) -> Rect {
        let still = self.focus == next.focus && (next.focus == Focus::Clear || self.away == next.away);
        if !still {
            return Rect::GLASS.on_glass(band);
        }
        let changed = changed.filter(|_| next.focus == Focus::Clear);
        let all = [self.windows, next.windows, changed].into_iter().flatten().reduce(Rect::with);
        all.unwrap_or(Rect { x: 0, y: 0, w: 0, h: 0 }).on_glass(band)
    }
}

/// The readers of a frame's windows, kept from frame to frame (12 KiB each: not on the stack).
#[derive(Default)]
pub struct Readers(Vec<Reader>);

/// One window's drawing.
struct Painter<'a, 'r> {
    w: &'a Window<'a>,
    cut: Cut,
    page: Option<(&'a dyn Frame, f32)>,
    /// Or its page, and how many rows that has gone up: read straight from it.
    risen: Option<(&'a dyn Frame, usize)>,
    /// A curtain, and the row of its page from which on it sinks into the rim.
    rim: Option<(Curtain, usize)>,
    y: usize,
    sign: Option<(Sign<'a>, f32)>,
    reader: &'r mut Reader,
    /// The columns of the glass it is drawn in: only for these is its reader ready.
    cols: (usize, usize),
    /// How much of the row of the moment is what the reader has, and of its ink; a sign's own
    /// corners lie before the first of these columns and from the second on.
    share: u32,
    ink: u32,
    box_from: usize,
    box_to: usize,
}

impl<'a, 'r> Painter<'a, 'r> {
    fn new(w: &'a Window<'a>, reader: &'r mut Reader, clip: Rect) -> Self {
        let cut = Cut::new(w.x0, w.y0, w.x1, w.y1, w.corner, w.curve);
        let wide = (w.x1 - w.x0).max(1.0);
        let on = w.bounds().on_glass(0);
        let (u, v) = ((on.x.max(clip.x)) as usize, (on.x + on.w).min(clip.x + clip.w).max(0) as usize);
        let v = v.max(u);
        let mut p = Painter { w, cut, page: None, risen: None, rim: None, y: 0, sign: None, reader, cols: (u, v), share: 0, ink: 256, box_from: 0, box_to: W };
        if let Some((c, drop)) = w.curtain {
            if !p.reader.hangs(&c, drop) {
                p.cols = (0, 0);
            }
            p.risen = w.of.filter(|_| w.page > 0).map(|of| (of, c.up()));
            let (a, b) = p.reader.sides;
            let least = p.reader.foot.get(a).map_or(0.0, |f| f[0]).min(p.reader.foot.get(b.max(1) - 1).map_or(0.0, |f| f[0]));
            p.rim = p.risen.map(|_| (c, (least - Curtain::CLEAR).max(0.0) as usize));
            return p;
        }
        if u == v || w.page == 0 && w.sign == 0 || !p.reader.room() {
            return p;
        }
        if let (true, Some(of)) = (w.page > 0, w.of) {
            let (of, src, high): (&dyn Frame, _, _) = match &w.half {
                Some(h) => (h, HW, HH),
                None => (of, W, H),
            };
            let k = src as f32 / wide;
            p.reader.columns(u, v, w.x0, k, if w.half.is_some() { 1.0 } else { steep(1.0 / k) }, src, high);
            p.page = Some((of, k));
        } else if let (true, Some(s)) = (w.sign > 0, w.from) {
            let k = s.at.w as f32 / wide;
            p.reader.columns(u, v, w.x0, k, 1.0, s.at.w.max(1) as usize, s.at.h.max(1) as usize);
            p.sign = Some((s, k));
        }
        p
    }

    /// Row `y` of what stands in it is read.
    fn read(&mut self, y: usize) {
        let from_top = y as f32 + 0.5 - self.w.y0;
        if self.risen.is_some() {
            (self.share, self.y) = (self.w.page, y);
        } else if let Some((of, k)) = self.page {
            self.share = self.w.page;
            self.reader.row(of, from_top * k - 0.5);
        } else if let Some((s, k)) = self.sign {
            // at its own proportions from the top; its foot at the window's foot; between them its
            // box, as it is just above its foot
            let foot = s.at.h as f32 - s.corner.min(s.at.h / 4) as f32;
            let at = (from_top * k - 0.5).min(foot).max(s.at.h as f32 - (self.w.y1 - y as f32 - 0.5) * k - 0.5);
            self.share = self.w.sign;
            self.ink = if at < s.name_rows as f32 { self.w.name } else { 256 };
            // (its corners as Home has them, with Home's ground beside them, are not the window's: its
            // box fills them, and the pixel after them, which is read with its neighbour)
            let r = s.corner.min(s.at.h / 2) as f32;
            let t = at.min(s.at.h as f32 - 1.0 - at).max(0.0);
            let by = if t < r { r - math::sqrtf(r * r - (r - t) * (r - t)) + 1.5 } else { 0.0 };
            self.box_from = ceil(self.w.x0 + by / k - 0.5).clamp(0, W as i32) as usize;
            self.box_to = floor(self.w.x1 - by / k + 0.5).clamp(0, W as i32) as usize;
            self.reader.row(&Place { of: s.of, x: s.at.x, y: s.at.y }, at);
        } else {
            self.share = 0;
        }
    }

    /// Its columns `u..v` of that row.
    fn fill(&self, u: usize, v: usize, out: &mut [u32]) {
        if self.share == 0 {
            return pixels::fill(out, self.w.paper | 0xff00_0000);
        }
        match self.risen {
            // (under the page's own foot the body is its ground)
            Some((_, up)) if self.y + up >= H => pixels::fill(out, self.w.paper | 0xff00_0000),
            Some((of, up)) => of.read(self.y + up, u, out),
            None => self.reader.across(u, v, out),
        }
        if let Some((s, _)) = self.sign {
            match self.ink {
                0 => pixels::fill(out, s.tone | 0xff00_0000),
                256.. => {}
                ink => pixels::toward(out, s.tone, 256 - ink),
            }
            let (a, b) = (self.box_from.clamp(u, v), self.box_to.clamp(u, v));
            pixels::fill(&mut out[..a - u], s.tone | 0xff00_0000);
            pixels::fill(&mut out[b - u..], s.tone | 0xff00_0000);
        }
        if self.share < 256 {
            pixels::toward(out, self.w.paper, 256 - self.share);
        }
        match self.rim.map_or(0, |(c, _)| (c.band(self.y as f32) * 256.0 + 0.5) as u32) {
            0 => {}
            256.. => pixels::fill(out, self.w.paper | 0xff00_0000),
            by => pixels::toward(out, self.w.paper, by),
        }
        if self.rim.is_some_and(|(_, from)| self.y >= from) {
            pixels::sink(out, &self.reader.deep[u..v], self.y as i32, &self.reader.sinks, self.w.paper);
        }
    }

    /// Its row `y`, if it has one there; the first is the largest of it.
    fn spans(&self, y: usize) -> [Option<Span>; 3] {
        let (u, v) = self.cols;
        let by = if self.w.line > 0 { 1.0 } else { 0.0 };
        if u >= v {
            return [None; 3];
        }
        let all = if self.w.curtain.is_some() { self.reader.hanging(y, by) } else { [self.cut.row(y, by), None, None] };
        all.map(|s| s.map(|s| Span { o0: s.o0.clamp(u, v), i0: s.i0.clamp(u, v), i1: s.i1.clamp(u, v), o1: s.o1.clamp(u, v) }))
    }

    /// Its part of columns `x0..x1` of row `y`, over what is there.
    fn row(&self, span: &Span, y: usize, x0: usize, x1: usize, out: &mut [u32], line: &mut [u32]) {
        let there = self.w.there;
        let (a, b) = (span.i0.clamp(x0, x1), span.i1.clamp(x0, x1));
        if a < b && there >= 256 {
            self.fill(a, b, &mut out[a..b]);
        } else if a < b && there > 0 {
            self.fill(a, b, &mut line[a..b]);
            for x in a..b {
                out[x] = mix(out[x], line[x], there);
            }
        }
        for (a, b) in [(span.o0.clamp(x0, x1), a), (b, span.o1.clamp(x0, x1))] {
            if a >= b {
                continue;
            }
            self.fill(a, b, &mut line[a..b]);
            for x in a..b {
                let d = if self.w.curtain.is_some() { self.reader.past(x, y) } else { self.cut.out(x, y) };
                let share = |d: f32, of: u32| ((0.5 - d).clamp(0.0, 1.0) * of as f32 + 0.5) as u32;
                if self.w.line > 0 {
                    out[x] = mix(out[x], 0xffff_ffff, share(d - 1.0, self.w.line));
                }
                out[x] = mix(out[x], line[x], share(d, there));
            }
        }
    }
}

/// A part of a frame, read from its own corner.
struct Place<'a> {
    of: &'a dyn Frame,
    x: i32,
    y: i32,
}

impl Frame for Place<'_> {
    fn read(&self, y: usize, x0: usize, out: &mut [u32]) {
        // (a sign scrolled part way off the glass is Home's edge there)
        let y = (self.y + y as i32).clamp(0, H as i32 - 1) as usize;
        let x = (self.x + x0 as i32).max(0) as usize;
        let n = out.len().min(W.saturating_sub(x));
        self.of.read(y, x, &mut out[..n]);
    }
}

/// The tone of a sign's box: the commonest of 49 points inside it (a sign is its box with a name
/// and a picture on it).
pub fn box_tone(of: &dyn Frame, sign: Rect) -> u32 {
    let mut seen = [(0u32, 0u32); 49];
    let mut kinds = 0;
    let mut px = [0u32; 1];
    for j in 1..=7 {
        for i in 1..=7 {
            let x = (sign.x + sign.w * i / 8).clamp(0, W as i32 - 1) as usize;
            let y = (sign.y + sign.h * j / 8).clamp(0, H as i32 - 1) as usize;
            of.read(y, x, &mut px);
            match seen[..kinds].iter_mut().find(|(c, _)| *c == px[0]) {
                Some((_, n)) => *n += 1,
                None => {
                    seen[kinds] = (px[0], 1);
                    kinds += 1;
                }
            }
        }
    }
    seen[..kinds].iter().max_by_key(|(_, n)| *n).map_or(0xff00_0000, |(c, _)| *c | 0xff00_0000)
}

/// Draw `clip` of a frame into `dst` (W x H): what is behind, read from `of`, and the windows over
/// it, the last on top. (Its scratch rows are kept out of the caller's frame: never inlined.)
#[inline(never)]
#[allow(clippy::too_many_arguments)]
pub fn draw(dst: &mut [u32], clip: Rect, of: &dyn Frame, behind: &mut Behind, focus: Focus, away: &Away, windows: &[Window], readers: &mut Readers) {
    let clip = clip.on_glass(0);
    let (x0, x1) = (clip.x as usize, (clip.x + clip.w) as usize);
    if x0 >= x1 || readers.0.len() < windows.len() && readers.0.try_reserve(windows.len()).is_err() {
        return;
    }
    while readers.0.len() < windows.len() {
        readers.0.push(Reader::default());
    }
    let mut painters = Vec::new();
    if painters.try_reserve(windows.len()).is_err() {
        return;
    }
    for (w, reader) in windows.iter().zip(readers.0.iter_mut()) {
        painters.push(Painter::new(w, reader, clip));
    }
    let mut line = [0u32; W];
    for y in clip.y as usize..(clip.y + clip.h) as usize {
        let row = &mut dst[y * W..(y + 1) * W];
        // under the whole part of the topmost window there is nothing to draw
        let top = painters.last().map_or([None; 3], |p| p.spans(y));
        let hidden = match (&top[0], painters.last()) {
            (Some(s), Some(p)) if p.w.there >= 256 => (s.i0.clamp(x0, x1), s.i1.clamp(x0, x1)),
            _ => (x1, x1),
        };
        for (a, b) in [(x0, hidden.0), (hidden.1, x1)] {
            behind.row(of, focus, away, y, a, b, row);
        }
        let under = painters.len().saturating_sub(1);
        for p in &mut painters[..under] {
            for (i, span) in p.spans(y).iter().flatten().enumerate() {
                if i == 0 {
                    p.read(y);
                }
                p.row(span, y, x0, hidden.0, row, &mut line);
                p.row(span, y, hidden.1, x1, row, &mut line);
            }
        }
        if let Some(p) = painters.last_mut() {
            for (i, span) in top.iter().flatten().enumerate() {
                if i == 0 {
                    p.read(y);
                }
                p.row(span, y, x0, x1, row, &mut line);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    const NOTHING: Away = [None; AWAY];

    fn noise(seed: u32) -> Vec<u32> {
        (0..W * H).map(|i| 0xff00_0000 | ((i as u32).wrapping_mul(2_654_435_761).wrapping_add(seed) & 0x00ff_ffff)).collect()
    }
    /// Something as a page or Home is: grounds, boxes, lines one pixel wide.
    fn drawn(seed: u32) -> Vec<u32> {
        let tone = |k: u32| 0xff00_0000 | (k.wrapping_mul(2_654_435_761) >> 8 & 0x3f_3f3f) + 0x20_2020 * (1 + seed % 5);
        (0..W * H)
            .map(|i| {
                let (x, y) = ((i % W) as u32, (i / W) as u32);
                if y % 57 == 3 || x % 91 == 7 { 0xff00_0000 } else { tone(y / 40 * 7 + x / 90 + seed) }
            })
            .collect()
    }
    fn flat(px: &[u32]) -> Flat<'_> {
        Flat { px, w: W }
    }
    fn window(x0: f32, y0: f32, x1: f32, y1: f32) -> Window<'static> {
        Window { x0, y0, x1, y1, corner: 0.0, curve: CURVE, there: 256, line: 0, paper: 0xffff_ffff, page: 0, of: None, half: None, sign: 0, name: 256, from: None, curtain: None }
    }
    fn whole(of: &dyn Frame, focus: Focus, away: &Away, windows: &[Window]) -> Vec<u32> {
        let mut dst = vec![0u32; W * H];
        let mut behind = Behind::default();
        let focus = behind.show(of, focus, away);
        draw(&mut dst, Rect::GLASS, of, &mut behind, focus, away, windows, &mut Readers::default());
        dst
    }
    fn levels(a: u32, b: u32) -> u32 {
        (0..4).map(|c| (a >> (8 * c) & 255).abs_diff(b >> (8 * c) & 255)).max().unwrap()
    }
    struct Dice(u32);
    impl Dice {
        fn next(&mut self) -> u32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 17;
            self.0 ^= self.0 << 5;
            self.0
        }
        fn from(&mut self, a: f32, b: f32) -> f32 {
            a + (b - a) * (self.next() >> 8) as f32 / (1u32 << 24) as f32
        }
        fn one(&mut self, of: u32) -> bool {
            self.next() >> 8 & 0xffff < 0x1_0000 / of
        }
    }

    /// A round box as Home draws its signs (violet's canvas.rs `round_rect`).
    fn sign_on(home: &mut [u32], at: Rect, corner: f32, tone: u32) {
        for y in at.y..at.y + at.h {
            for x in at.x..at.x + at.w {
                let near = |v: i32, a: i32, len: i32| (a as f32 + corner - (v as f32 + 0.5)).max(v as f32 + 0.5 - (a + len) as f32 + corner).max(0.0);
                let (dx, dy) = (near(x, at.x, at.w), near(y, at.y, at.h));
                let share = (0.5 - ((dx * dx + dy * dy).sqrt() - corner)).clamp(0.0, 1.0);
                let i = y as usize * W + x as usize;
                home[i] = mix(home[i], tone, (share * 256.0) as u32);
            }
        }
    }

    #[test]
    fn at_full_size_it_is_the_page_and_in_its_signs_place_it_is_the_sign() {
        let (page, mut home) = (noise(1), vec![0xff0f_0f11u32; W * H]);
        let of = flat(&page);
        let full = Window { page: 256, of: Some(&of), ..window(0.0, 0.0, W as f32, H as f32) };
        assert!(whole(&flat(&home), focus(1.0), &NOTHING, &[full]) == page, "every pixel of it, whatever stands behind");
        // the sign with its name and its picture, among its neighbours
        let at = Rect { x: 24, y: 760, w: 332, h: 332 };
        for (x, y) in [(24, 760), (364, 760), (24, 420), (24, 1100)] {
            sign_on(&mut home, Rect { x, y, ..at }, 46.0, 0xff2d_2d30);
        }
        for y in 820..1000 {
            for x in 80..300 {
                home[y * W + x] = page[y * W + x];
            }
        }
        let live = flat(&home);
        let sign = Sign { of: &live, at, corner: 46, name_rows: 132, tone: box_tone(&live, at) };
        assert_eq!(sign.tone, 0xff2d_2d30);
        let mut away = NOTHING;
        away[0] = Some((at, 0xff0f_0f11));
        let w = Window { corner: 46.0, curve: CIRCLE, sign: 256, from: Some(sign), ..window(24.0, 760.0, 356.0, 1092.0) };
        let got = whole(&live, Focus::Clear, &away, &[w.round(8.0, 0xff0f_0f11, 256), w]);
        let most = got.iter().zip(&home).map(|(a, b)| levels(*a, *b)).max().unwrap();
        assert!(most <= 1, "its own edge too: {most} levels");
        // moved a hundredth of a pixel, as in the frame before, it is seen by no more than that
        let w = Window { corner: 46.0, curve: CIRCLE, sign: 256, from: Some(sign), ..window(24.01, 760.01, 355.99, 1091.99) };
        let got = whole(&live, Focus::Clear, &away, &[w.round(8.0, 0xff0f_0f11, 256), w]);
        assert!(got.iter().zip(&home).all(|(a, b)| levels(*a, *b) <= 8));
    }

    #[test]
    fn its_edges_cover_as_much_of_the_glass_as_it_does() {
        let black = vec![0xff00_0000u32; W * H];
        let light = |w: Window| whole(&flat(&black), Focus::Clear, &NOTHING, &[w]).iter().map(|p| (p & 255) as f64 / 255.0).sum::<f64>();
        let mut dice = Dice(0x1234_5678);
        for _ in 0..6 {
            let (x, y, w, h) = (dice.from(2.0, 200.0), dice.from(2.0, 700.0), dice.from(150.0, 400.0), dice.from(150.0, 700.0));
            let area = (w * h) as f64;
            let got = light(window(x, y, x + w, y + h));
            assert!((got - area).abs() < 4.0 + 0.003 * 2.0 * (w + h) as f64, "{got} for {area}");
            // cut by four quarters of a circle, and by the softer curve
            let r = dice.from(10.0, 70.0);
            let cut = (4.0 - core::f64::consts::PI) * (r * r) as f64;
            let round = light(Window { corner: r, curve: CIRCLE, ..window(x, y, x + w, y + h) });
            assert!((got - round - cut).abs() < 6.0, "a corner of {r}: {} for {cut}", got - round);
            let soft = light(Window { corner: r, ..window(x, y, x + w, y + h) });
            assert!(soft < round && round - soft < 0.35 * cut, "as round to the eye, and longer: {}", (round - soft) / cut);
        }
    }

    #[test]
    fn what_stands_in_it_moves_as_it_does_between_the_pixels() {
        // a dark bar across a white page, forty rows of it about row 1500, in the last tenth of an
        // opening: where it is seen, against where it should be
        let page: Vec<u32> = (0..W * H).map(|i| if (1480..1520).contains(&(i / W)) { 0xff00_0000 } else { 0xffff_ffff }).collect();
        let (of, white) = (flat(&page), vec![0xffff_ffffu32; W * H]);
        let mut off = 0.0f32;
        let mut was: Option<(f32, f32)> = None;
        for k in 0..=80 {
            let s = 0.90 + k as f32 / 800.0;
            let (w, h) = (W as f32 * s, H as f32 * s);
            let (x0, y0) = ((W as f32 - w) / 2.0, (H as f32 - h) * 0.47);
            let mut dst = vec![0u32; W * H];
            let mut b = Behind::default();
            let clip = Rect { x: 300, y: 1200, w: 1, h: 400 };
            let win = Window { page: 256, of: Some(&of), ..window(x0, y0, x0 + w, y0 + h) };
            draw(&mut dst, clip, &flat(&white), &mut b, Focus::Clear, &NOTHING, &[win], &mut Readers::default());
            let (mut sum, mut at) = (0.0f32, 0.0f32);
            for y in 1200..1560 {
                let dark = 255.0 - (dst[y * W + 300] & 255) as f32;
                (sum, at) = (sum + dark, at + dark * (y as f32 + 0.5));
            }
            let (seen, should) = (at / sum, y0 + 1500.0 * s);
            off = off.max((seen - should).abs());
            if let Some((a, b)) = was {
                assert!((seen - a) * (should - b) >= -0.12, "{s}: it goes back: {a} to {seen}, for {b} to {should}");
            }
            was = Some((seen, should));
        }
        assert!(off < 0.35, "never a third of a pixel off: {off}");
    }

    #[test]
    fn a_part_of_a_frame_is_what_all_of_it_would_show_there_whatever_its_windows() {
        // windows of every size and place, on the glass, over its edges and beside it: a part of the
        // frame is the same as in the whole, nothing outside it is touched, and nothing panics (one a
        // fifth of a pixel over a whole one once read a column that was not made ready)
        let (home, page) = (drawn(3), drawn(8));
        let (hf, pf) = (flat(&home), flat(&page));
        let mut small = vec![0u32; HW * HH];
        halve(&pf, &mut small, 0..HH);
        let mut dice = Dice(0x9e37_79b9);
        let (mut all, mut behind, mut readers) = (vec![0u32; W * H], Behind::default(), Readers::default());
        for case in 0..60 {
            let mut windows = Vec::new();
            for _ in 0..1 + dice.next() % 4 {
                let (w, h) = (dice.from(4.0, 760.0), dice.from(4.0, 1700.0));
                let (mut x, mut y) = (dice.from(-w - 20.0, 740.0), dice.from(-h - 20.0, 1620.0));
                if dice.one(3) {
                    (x, y) = (dice.from(-3.0, 3.0), dice.from(-3.0, 3.0));
                }
                if dice.one(4) {
                    (x, y) = ((x as i32) as f32, (y as i32) as f32);
                }
                let share = |d: &mut Dice| [0, 90, 256][(d.next() >> 9) as usize % 3];
                let sign = Sign { of: &hf, at: Rect { x: 24, y: dice.from(-150.0, 1500.0) as i32, w: 332, h: 332 }, corner: 46, name_rows: 132, tone: 0xff33_4455 };
                let picture = dice.one(2);
                windows.push(Window {
                    corner: if dice.one(4) { 0.0 } else { dice.from(0.0, 400.0) },
                    curve: if dice.one(2) { CIRCLE } else { dice.from(CIRCLE, CURVE) },
                    there: if dice.one(3) { 130 } else { 256 },
                    line: if dice.one(3) { 23 } else { 0 },
                    page: if picture { share(&mut dice) } else { 0 },
                    of: Some(&pf),
                    half: dice.one(2).then(|| Flat { px: &small, w: HW }),
                    sign: if picture { 0 } else { share(&mut dice) },
                    name: share(&mut dice),
                    from: Some(sign),
                    ..window(x, y, x + w, y + h)
                });
            }
            let mut away = NOTHING;
            away[1] = Some((Rect { x: 360, y: [-200, 611, 1400][case / 20], w: 340, h: 340 }, 0xff10_1018));
            let f = behind.show(&hf, focus([0.0, 0.05, 0.12, 0.25, 0.4, 0.77, 1.0][dice.next() as usize % 7]), &away);
            // (eighty rows across the glass, and a part of them)
            let top = dice.from(-20.0, 1580.0) as i32;
            let across = Rect { x: 0, y: top, w: W as i32, h: 80 };
            draw(&mut all, across, &hf, &mut behind, f, &away, &windows, &mut readers);
            let clip = Rect { x: dice.from(-60.0, 700.0) as i32, y: top + dice.from(0.0, 40.0) as i32, w: dice.from(1.0, 760.0) as i32, h: dice.from(1.0, 40.0) as i32 };
            let mut dst = vec![7u32; W * H];
            draw(&mut dst, clip, &hf, &mut behind, f, &away, &windows, &mut readers);
            let on = clip.on_glass(0);
            for y in 0..H {
                let row = &dst[y * W..(y + 1) * W];
                let (u, v) = on.columns(y, 0, W).unwrap_or((0, 0));
                assert!(row[u..v] == all[y * W + u..y * W + v], "case {case}, row {y} of {clip:?}, windows at {:?}", windows.iter().map(|w| w.bounds()).collect::<Vec<_>>());
                assert!(row[..u].iter().chain(&row[v..]).all(|p| *p == 7), "case {case}: row {y} is touched outside {clip:?}");
            }
        }
    }

    #[test]
    fn one_frame_after_the_other_only_what_changed_is_drawn() {
        // each drawn over the one before in the part `Last::to` gives, against each drawn whole
        let (home, page) = (drawn(5), drawn(6));
        let (hf, pf) = (flat(&home), flat(&page));
        let at = Rect { x: 24, y: 420, w: 332, h: 332 };
        let mut away = NOTHING;
        away[0] = Some((at, 0xff10_1010));
        let (mut dst, mut last, mut behind, mut readers) = (home.clone(), Last::NONE, Behind::default(), Readers::default());
        let mut parts = 0;
        // a closing's end: Home comes back into focus, then only the window moves; then it is gone
        for (k, veil) in [0.2f32, 0.1, 0.05, 0.02, 0.0, 0.0, 0.0, 0.0, 0.0].into_iter().enumerate() {
            let g = 40.0 / (1 << k) as f32;
            let w = Window { corner: 46.0, sign: 0, page: 200, of: Some(&pf), ..window(24.0 - g, 420.0 - g, 356.0 + g, 752.0 + g) };
            let windows = if k == 8 { vec![] } else { vec![w.round(8.0, 0xff10_1010, 256), w] };
            let away = if k == 8 { NOTHING } else { away };
            let f = behind.show(&hf, focus(veil), &away);
            let next = Last::of(f, away, &windows);
            let part = last.to(&next, None, 0);
            draw(&mut dst, part, &hf, &mut behind, f, &away, &windows, &mut readers);
            assert!(dst == whole(&hf, focus(veil), &away, &windows), "frame {k}");
            parts += (part != Rect::GLASS) as i32;
            last = next;
        }
        assert!(parts >= 4 && dst == home, "{parts} of them a part only, and Home at the end");
        // Home's own changes are part of it, and rows above the band are never touched
        let same = last.to(&last, Some(Rect { x: 300, y: 0, w: 60, h: 90 }), 64);
        assert_eq!(same, Rect { x: 300, y: 64, w: 60, h: 26 });
        assert!(last.to(&last, None, 0).w == 0 || last.windows.is_some());
        let soft = Last { focus: focus(0.5), ..last };
        assert_eq!(last.to(&soft, None, 64), Rect { x: 0, y: 64, w: W as i32, h: H as i32 - 64 });
    }

    /// Home as it is: a light ground, boxes on it, and small dark things on these.
    fn boxes() -> Vec<u32> {
        let mut px = vec![0xffff_ffffu32; W * H];
        for (k, (x, y)) in (0..5).flat_map(|j| [(24, 96 + 340 * j), (364, 96 + 340 * j)]).enumerate() {
            sign_on(&mut px, Rect { x, y, w: 332, h: 332.min(H as i32 - y) }, 46.0, 0xfff0_f0f0);
            for (dx, dy, w, h) in [(48, 50, 6, 24), (60, 50, 4, 24), (72, 56, 90, 5), (90, 170 + k as i32 * 3, 70, 8), (120, 180, 8, 70)] {
                for y in y + dy..(y + dy + h).min(H as i32) {
                    px[y as usize * W + (x + dx) as usize..][..w].fill(0xff18_1818);
                }
            }
        }
        px
    }

    #[test]
    fn what_is_behind_goes_out_of_focus_and_dark_step_by_step() {
        // a light half and a dark one: how far apart a tenth and nine tenths of the way are
        let half: Vec<u32> = (0..W * H).map(|i| if i % W < 360 { 0xffe0_e0e0 } else { 0xff20_2020 }).collect();
        let of = flat(&half);
        let (mut dst, mut behind) = (vec![0u32; W * H], Behind::default());
        let mut row = |veil: f32| {
            let f = behind.show(&of, focus(veil), &NOTHING);
            draw(&mut dst, Rect { y: 800, h: 1, ..Rect::GLASS }, &of, &mut behind, f, &NOTHING, &[], &mut Readers::default());
            dst[800 * W..801 * W].iter().map(|p| (p & 255) as f32).collect::<Vec<_>>()
        };
        let (mut wide, mut light) = (0, 256.0);
        let mut was = row(0.0);
        assert_eq!((was[10], was[700]), (224.0, 32.0), "as it is");
        for k in 1..=100 {
            let r = row(k as f32 / 100.0);
            let (hi, lo) = (r[60], r[660]);
            assert!(hi <= light + 0.5, "never lighter again: {light} then {hi}");
            let at = |s: f32| r.iter().position(|v| *v < lo + (hi - lo) * s).unwrap();
            let now = at(0.1) - at(0.9);
            assert!(now + 1 >= wide, "{k}: never sharper again: {wide} then {now}");
            // no step is seen: from one to the next, a hundredth of the way, no pixel changes much, those at the edge least of all where it
            // begins to be soft (as it is and half its size are other pictures of one: they are never changed for each other at once)
            let most = r.iter().zip(&was).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(most < 9.0, "{k}: a step of {most} levels");
            (wide, light, was) = (now.max(wide), hi, r);
        }
        // (24 px, 12 pt: a tenth to nine tenths are 2.56 of it apart; and `DARK` darker)
        assert!((52..=72).contains(&wide), "{wide}");
        assert!((light - 224.0 * (1.0 - DARK)).abs() < 2.0, "{light}");
        // a sign that is away leaves nothing of itself, out of focus or not
        let mut home = vec![0xff40_4040u32; W * H];
        let at = Rect { x: 200, y: 600, w: 333, h: 331 };
        sign_on(&mut home, at, 46.0, 0xffff_ffff);
        let mut away = NOTHING;
        away[2] = Some((at, 0xff40_4040));
        let (of, mut behind) = (flat(&home), Behind::default());
        for veil in [0.0, 0.03, 0.08, 0.12, 0.22, 0.3, 0.6, 1.0] {
            let f = behind.show(&of, focus(veil), &away);
            let about = Rect { x: 150, y: 560, w: 440, h: 410 };
            draw(&mut dst, about, &of, &mut behind, f, &away, &[], &mut Readers::default());
            let first = dst[560 * W + 150];
            assert!((560..970).all(|y| dst[y * W + 150..y * W + 590].iter().all(|p| levels(*p, first) <= 1)), "{veil}: its place is Home's ground");
        }
    }

    /// Every row may be out of focus by a step of its own, and is then as it would be in a picture that all is so; the pictures are made in parts
    /// before, of any application's frame.
    #[test]
    fn each_row_may_have_a_step_of_its_own() {
        let page = boxes();
        let of = flat(&page);
        let (mut one, mut parts) = (Behind::default(), 0);
        while !one.ahead(&of, HH / 8) {
            parts += 1;
            assert!(parts < 20);
        }
        assert_eq!(parts, 8 + LEVELS - 1, "half its size in eight parts, then the four pictures one by one");
        // (a band of it, soft in its middle and as it is at both ends)
        let step = |y: usize| if (200..1480).contains(&y) { ((640 - (y as i32 - 840).abs()) * 2) as u32 } else { 0 };
        let (mut got, mut want) = (vec![0u32; W], vec![0u32; W * H]);
        for y in (0..H).step_by(7) {
            let mut all = Behind::default();
            let (s, keep) = (step(y), if y % 2 == 0 { 256 } else { 200 });
            one.at(&of, s, keep, y, 0, W, &mut got);
            if y % 49 == 0 {
                let f = all.show(&of, Focus::Soft { step: s, keep }, &NOTHING);
                draw(&mut want, Rect { x: 0, y: y as i32, w: W as i32, h: 1 }, &of, &mut all, f, &NOTHING, &[], &mut Readers::default());
                assert!(got == want[y * W..(y + 1) * W], "row {y} at {s}");
            }
            if s == 0 && keep == 256 {
                assert!(got.iter().zip(&page[y * W..]).all(|(a, b)| levels(*a, *b) <= ALIKE as u32), "row {y} is as it is");
            }
            // and a part of it is that part
            let mut part = vec![7u32; W];
            one.at(&of, s, keep, y, 100, 333, &mut part);
            assert!(part[100..333] == got[100..333] && part[..100].iter().chain(&part[333..]).all(|p| *p == 7), "row {y}");
        }
    }

    /// How sharp a picture looks: how much its pixels differ from the ones beside them. And how light it is.
    fn looks(px: &[u32]) -> (f64, f64) {
        let l = |i: usize| (px[i] >> 8 & 255) as f64;
        let all = (100..H - 1).flat_map(|y| (0..W - 1).map(move |x| y * W + x));
        let (sharp, light) = all.fold((0.0, 0.0), |(s, m), i| (s + (l(i) - l(i + 1)).abs() + (l(i) - l(i + W)).abs(), m + l(i)));
        (sharp, light)
    }

    /// As a window goes (0.3 s, critically damped, sixty pictures a second) Home gets dark and out of focus, or light and clear again, evenly: no two
    /// pictures after each other differ by much, and there is no rush at the end. (An opening lost 60 of 100 parts of its sharpness in one picture,
    /// and a closing found the last 40 in two.)
    #[test]
    fn it_is_lost_and_found_evenly() {
        let home = boxes();
        let of = flat(&home);
        let (mut dst, mut behind) = (vec![0u32; W * H], Behind::default());
        let mut at = |veil: f32| {
            let f = behind.show(&of, focus(veil), &NOTHING);
            draw(&mut dst, Rect::GLASS, &of, &mut behind, f, &NOTHING, &[], &mut Readers::default());
            looks(&dst)
        };
        let whole = at(0.0);
        // the window's way by itself, a sixtieth of a second at a time (app_motion.rs `SIZE`), and what of it is seen behind it (`veiled`)
        let way = |n: i32| {
            let wt = core::f32::consts::TAU / 0.30 * n as f32 / 60.0;
            1.0 - (1.0 + wt) * (-wt).exp()
        };
        let veiled = |x: f32| ((if x < 0.05 { 0.0 } else if x < 0.15 { (x - 0.05) * (x - 0.05) / 0.2 } else { x - 0.1 }) / 0.9).min(1.0);
        let goes: Vec<(f64, f64)> = (0..=24).map(|n| at(veiled(way(n)))).map(|(s, l)| (s / whole.0, l / whole.1)).collect();
        let comes: Vec<(f64, f64)> = (0..=24).map(|n| at(veiled(1.0 - way(n)))).map(|(s, l)| (s / whole.0, l / whole.1)).collect();
        assert_eq!(goes[0], (1.0, 1.0));
        for (what, all, sign) in [("goes", &goes, -1.0), ("comes", &comes, 1.0)] {
            let steps: Vec<(f64, f64)> = all.windows(2).map(|w| ((w[1].0 - w[0].0) * sign, (w[1].1 - w[0].1) * sign)).collect();
            // (a hair of it is the eight bits of a colour)
            assert!(steps.iter().all(|s| s.0 > -0.02 && s.1 > -0.006), "{what}: never back: {steps:.3?}");
            assert!(steps.iter().all(|s| s.0 < 0.27 && s.1 < 0.06), "{what}: no step of it is seen: {steps:.3?}");
            assert!(steps[0].0 < 0.05 && steps[0].1 < 0.05 && steps[steps.len() - 4..].iter().all(|s| s.0 < 0.03 && s.1 < 0.02), "{what}: slow at both ends: {steps:.3?}");
        }
        // (what is left to see of it in the end, for as light as it is then)
        assert!(goes[24].0 / goes[24].1 < 0.18 && (goes[24].1 - 1.0 + DARK as f64).abs() < 0.01, "{:?}", goes[24]);
        assert_eq!(comes[24], (1.0, 1.0));
    }

    /// Nothing of it moves, however far it is out of focus: neither beside the sign that opens nor anywhere else. (25 December, the owner: "all
    /// the apps gliding in the center on the home screen is not really smooth".)
    #[test]
    fn what_is_behind_stands_still() {
        // upright lines and lines across, near and far; and a sign that is away in their middle
        let (xs, ys) = ([40usize, 150, 420, 560, 690], [120usize, 560, 1180, 1500]);
        let px: Vec<u32> = (0..W * H).map(|i| if xs.iter().any(|x| (i % W).abs_diff(*x) < 6) || ys.iter().any(|y| (i / W).abs_diff(*y) < 6) { 0xffff_ffff } else { 0xff20_2020 }).collect();
        let mut away = NOTHING;
        away[0] = Some((Rect { x: 200, y: 700, w: 160, h: 331 }, 0xff20_2020));
        let (of, mut dst, mut behind) = (flat(&px), vec![0u32; W * H], Behind::default());
        for k in 0..=20 {
            let f = behind.show(&of, focus(k as f32 / 20.0), &away);
            draw(&mut dst, Rect::GLASS, &of, &mut behind, f, &away, &[], &mut Readers::default());
            // where each line is: the middle of all its light, thirty pixels to each side (what of another line reaches there is on both)
            let middle = |of: &dyn Fn(usize) -> u32, at: usize| {
                let (a, b) = (at.saturating_sub(30), at + 30);
                let least = (a..b).map(|i| of(i) & 255).min().unwrap() as f32;
                let (sum, all) = (a..b).fold((0.0, 0.0), |(s, m), i| { let v = (of(i) & 255) as f32 - least; (s + v, m + v * (i as f32 + 0.5)) });
                all / sum
            };
            for x in xs.into_iter().filter(|x| (100..600).contains(x)) {
                let is = middle(&|i| dst[900 * W + i], x);
                assert!((is - x as f32).abs() < 0.8, "{k}: the line at {x} stands at {is}");
            }
            for y in ys {
                let is = middle(&|i| dst[i * W + 490], y);
                assert!((is - y as f32).abs() < 0.8, "{k}: the line at row {y} stands at {is}");
            }
        }
    }

    #[test]
    fn a_window_that_is_not_all_there_and_a_line_round_it_are_blended_over_what_is_under_them() {
        let home = drawn(4);
        let hf = flat(&home);
        let w = Window { there: 100, paper: 0xff12_3456, ..window(100.0, 300.0, 500.0, 900.0) };
        let got = whole(&hf, Focus::Clear, &NOTHING, &[w]);
        for (x, y) in [(100, 300), (499, 899), (300, 600)] {
            assert_eq!(got[y * W + x], mix(home[y * W + x], 0xff12_3456, 100));
        }
        assert!(got[600 * W + 99] == home[600 * W + 99] && got[600 * W + 500] == home[600 * W + 500]);
        // one pixel round it, no more, and none of it in the window
        let w = Window { line: 64, paper: 0xff00_0000, ..window(100.0, 300.0, 500.0, 900.0) };
        assert_eq!(w.bounds(), Rect { x: 99, y: 299, w: 402, h: 602 });
        let got = whole(&hf, Focus::Clear, &NOTHING, &[w]);
        let at = |x: usize, y: usize| (got[y * W + x], home[y * W + x]);
        for (x, y) in [(99, 600), (500, 600), (300, 299), (300, 900)] {
            assert_eq!(at(x, y).0, mix(at(x, y).1, 0xffff_ffff, 64), "{x},{y}");
        }
        for (x, y) in [(98, 600), (501, 600), (300, 298), (300, 901)] {
            assert_eq!(at(x, y).0, at(x, y).1, "{x},{y}");
        }
        assert_eq!(at(100, 600).0, 0xff00_0000);
    }

    #[test]
    fn a_small_window_shows_the_same_from_its_page_half_its_size() {
        let page = drawn(9);
        let pf = flat(&page);
        let mut small = vec![0u32; HW * HH];
        halve(&pf, &mut small, 0..HH);
        let of = |half: bool, x: f32| {
            let w = Window { page: 256, of: Some(&pf), half: half.then(|| Flat { px: &small, w: HW }), ..window(x, 300.0, x + 360.0, 1100.0) };
            whole(&pf, Focus::Clear, &NOTHING, &[w])
        };
        let mean = |px: &[u32]| (300..1100).flat_map(|y| px[y * W + 101..y * W + 459].iter()).map(|p| (p >> 8 & 255) as f64).sum::<f64>() / (800.0 * 358.0);
        let (a, b) = (of(false, 100.0), of(true, 100.0));
        assert!((mean(&a) - mean(&b)).abs() < 1.0, "as light: {} {}", mean(&a), mean(&b));
        // exactly half its size, on whole pixels: the small page itself
        assert!((0..800).all(|y| b[(300 + y) * W + 100..(300 + y) * W + 460] == small[y * HW..(y + 1) * HW]));
    }

    #[test]
    fn the_half_frame_is_never_drawn_stale_and_never_toggles_while_in_use() {
        let (a, b) = (noise(10), noise(11));
        let (af, bf) = (flat(&a), flat(&b));
        let (mut half, mut want) = (vec![0u32; HW * HH], vec![0u32; HW * HH]);
        let mut s = HalfState::default();
        assert!(!s.is_of(7));
        // made in two parts: drawn from only once whole
        assert!(!s.step(&mut half, 7, 1, &af, HH / 2) && !s.whole_of(7));
        assert!(s.step(&mut half, 7, 1, &af, HH / 2) && s.whole_of(7) && !s.whole_of(8));
        halve(&af, &mut want, 0..HH);
        assert!(half == want);
        // the app draws a new frame while its window is small: made again, drawn from all along
        // (no frame goes back to the whole one)
        assert!(s.step(&mut half, 7, 2, &bf, HH / 2));
        assert!(s.step(&mut half, 7, 2, &bf, HH / 2));
        halve(&bf, &mut want, 0..HH);
        assert!(half == want);
        // the window big again, then small in the next swipe: the same frame is drawn from at
        // once; one drawn since (even into the same buffer) only once made again whole
        s.rest();
        assert!(s.is_of(7) && s.step(&mut half, 7, 2, &bf, HH / 2), "nothing new: at once");
        s.rest();
        assert!(!s.step(&mut half, 7, 4, &af, HH / 2), "a later frame: not the old copy");
        assert!(s.step(&mut half, 7, 4, &af, HH / 2));
        halve(&af, &mut want, 0..HH);
        assert!(half == want);
        // another app: made from the start
        assert!(!s.step(&mut half, 8, 4, &bf, HH / 2));
    }

    #[test]
    fn what_is_behind_is_read_once_a_slice_at_a_time() {
        use core::cell::Cell;
        struct Count<'a>(Flat<'a>, Cell<usize>);
        impl Frame for Count<'_> {
            fn read(&self, y: usize, x0: usize, out: &mut [u32]) {
                self.1.set(self.1.get() + out.len());
                self.0.read(y, x0, out);
            }
        }
        let home = drawn(2);
        let of = Count(flat(&home), Cell::new(0));
        let mut b = Behind::default();
        for k in 1..=8 {
            assert!(!b.ready());
            assert_eq!(b.take(&of, HH / 8), k == 8);
            // (and the row over each slice once more: it lies between this and the one before)
            assert_eq!(of.1.get(), k * W * H / 8 + (k - 1) * W);
        }
        // out of focus, and further: nothing more of it is read, whatever is drawn
        let mut dst = vec![0u32; W * H];
        for veil in [0.3, 0.8, 1.0] {
            let f = b.show(&of, focus(veil), &NOTHING);
            assert_ne!(f, Focus::Clear);
            draw(&mut dst, Rect::GLASS, &of, &mut b, f, &NOTHING, &[], &mut Readers::default());
        }
        assert_eq!(of.1.get(), W * H + 7 * W, "read once");
        // all but clear, only where it has detail; and there it is as it is
        let boxes = boxes();
        let of = Count(flat(&boxes), Cell::new(0));
        let mut b = Behind::default();
        while !b.take(&of, HH) {}
        let was = of.1.get();
        let f = b.show(&of, Focus::Soft { step: 0, keep: 256 }, &NOTHING);
        draw(&mut dst, Rect::GLASS, &of, &mut b, f, &NOTHING, &[], &mut Readers::default());
        assert!(of.1.get() - was < W * H / 4, "{} of {}", of.1.get() - was, W * H);
        assert!(dst.iter().zip(&boxes).all(|(a, b)| levels(*a, *b) <= ALIKE as u32));
        b.forget();
        assert!(!b.ready() && !b.begun());
    }
}
