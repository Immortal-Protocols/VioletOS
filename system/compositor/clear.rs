//! What passes behind the time and the charge.
//!
//! (25 December, the owner: "the top white edge is bad … I want free flow") No haze lies under the band any more: a page runs
//! to the glass's own edge. Only its words and line signs keep clear of the time and of the charge: one that would stand
//! behind these goes, whole (never half a word), into the colour of what it is written on, as it comes up under them. That
//! is worked out row by row from the app's own pixels: what most of a row is, is its ground; what stands on it falls into
//! parts; a part no larger than a letter is one, and what is larger (a box, a key, a picture, the frame of a phone) passes as
//! it is, with the words written on it looked at in the same way. A row of no one colour (a photograph) is left alone.
//! Display does all this, so it holds for every app. In static memory: Display's stack is a few pages.
//!
//! (27 December, the owner: "on the home screen's top edge, icons shimmering weirdly through") The system's own pages go
//! softly out of sight up there by themselves now (apps/lib/violet/src/faceplate/edges.rs): where nothing under the time is
//! sharp there is nothing to be cleared, and nothing is touched (`soft`). What is written here is for an app that has no such edge.
use super::{contrast, luma, mix, over, Hardware, HeaderColors, Pen, BAND_H, LINE_ROWS, W};

/// How near to the print no word comes, how large a letter or a line sign can be, each way (the signs in the boxes are 44 pt
/// high), and how far apart the letters of a word, the words of a line and the dots of a sign stand at the most (device px). From `SOLID` each way what is mostly
/// filled is a shape; from `SURFACE` on words may stand on it. `ROUND` the print its ground is looked for.
const NEAR: u32 = 32;
const LETTER: u32 = 104;
const SOLID: u32 = 24;
const SURFACE: usize = 40;
const ROUND: u32 = 72;
const IN_WORD: u32 = 6;
const IN_LINE: u32 = 14;
const UPRIGHT: u32 = 5;
/// Down to this row whole, gone at the band's foot.
const WHOLE: u32 = LINE_ROWS.1 - 8;
const FULL: u32 = 255;
/// Half the screen on each side (not at all where the band has rows of its own: nothing passes behind it), and the most
/// runs of pixels, parts and letters there: more than words and signs ever have, a photograph is left alone.
const HALF: usize = if cfg!(any(band_over_app, test)) { W as usize / 2 } else { 0 };
const RUNS: usize = if HALF > 0 { 4096 } else { 0 };
const LAID: usize = RUNS;
const PARTS: usize = RUNS / 4;
const LETTERS: usize = 256;
const BAND: usize = BAND_H as usize;
const LINE: usize = (LINE_ROWS.1 - LINE_ROWS.0) as usize;
/// (stands on the row's own ground, not on another part)
const NOTHING: u16 = u16::MAX;

pub struct Clear {
    /// What is laid, row after row: from which of it to which on each side and row.
    laid: [Laid; LAID],
    rows: [[(u16, u16); BAND]; 2],
    /// Each row's own ground round the print (0: it has none).
    ground: [[u32; BAND]; 2],
    /// The pixels of the print that take the other ink than the rest of it: where something large and dark ends behind it
    /// (a black key, the frame of a phone), each pixel has the ink that reads on what is right behind it.
    other: [[[u32; 12]; LINE]; 2],
    /// While it is worked out: what is not the ground it stands on, run by run, the parts these runs make up, and the
    /// letters among them.
    runs: [Run; RUNS],
    parts: [Part; PARTS],
    letters: [u16; LETTERS],
    seen: [Seen; LETTERS],
    taken: [bool; LETTERS],
    stack: [u16; LETTERS],
}

/// `ground` over the columns `x0..x1` of its half, by `share` of `FULL`; 0: nothing is laid, there is a picture.
#[derive(Clone, Copy)]
struct Laid {
    ground: u32,
    x0: u16,
    x1: u16,
    share: u8,
}

#[derive(Clone, Copy)]
struct Run {
    /// What it stands on, and which part it is of.
    ground: u32,
    x0: u16,
    x1: u16,
    of: u16,
    y: u8,
    /// It is large, and what stands on it itself is looked at: its own ground (0: it has none, a picture).
    large: bool,
    own: u32,
}

#[derive(Clone, Copy)]
struct Part {
    x0: u16,
    x1: u16,
    y0: u8,
    y1: u8,
    /// How many pixels it has.
    all: u16,
    /// The part it was joined to (itself: none), and the one it stands on.
    up: u16,
    on: u16,
    /// The glass's side cuts it, or it is the edge of what it stands on: no letter.
    cut: bool,
    /// It goes, and where the lowest of what goes with it ends.
    gone: bool,
    foot: u8,
}

/// What is known of a letter's line: nothing yet, that it is longer than what is looked at, or that it goes.
#[derive(Clone, Copy, PartialEq)]
enum Seen {
    Not,
    Long,
    Gone,
}

impl Part {
    const NONE: Self = Self { x0: 0, x1: 0, y0: 0, y1: 0, all: 0, up: 0, on: NOTHING, cut: false, gone: false, foot: 0 };
    /// Both.
    fn with(self, other: Self) -> Self {
        let all = self.all.saturating_add(other.all);
        Self { x0: self.x0.min(other.x0), x1: self.x1.max(other.x1), y0: self.y0.min(other.y0), y1: self.y1.max(other.y1), all, cut: self.cut | other.cut, ..self }
    }
    /// A letter or a line sign: no larger than these are, not filled (a round key, a badge), and no long straight line (the
    /// side of a phone's frame, of which a key that floats leaves a piece).
    fn letter(&self) -> bool {
        let (w, h) = ((self.x1 - self.x0) as u32, (self.y1 - self.y0) as u32 + 1);
        let line = w.min(h) <= 12 && w.max(h) >= 40 && self.all as u32 * 4 >= w * h * 3;
        !self.cut && !line && w <= LETTER && h <= LETTER && (w.min(h) < SOLID || self.all as u32 * 5 < w * h * 3)
    }
    /// No more than `gap` lies between them.
    fn beside(&self, other: &Self, gap: u32) -> bool {
        self.x0 as u32 <= other.x1 as u32 + gap && other.x0 as u32 <= self.x1 as u32 + gap && self.y0 as u32 <= other.y1 as u32 + UPRIGHT && other.y0 as u32 <= self.y1 as u32 + UPRIGHT
    }
}

/// The same colour to the eye.
#[inline(always)]
fn alike(a: u32, b: u32) -> bool {
    let near = |shift: u32| ((a >> shift) & 255u32).abs_diff((b >> shift) & 255) <= 5;
    a == b || (near(0) && near(8) && near(16))
}

/// Nothing in the band's rows is sharp: no pixel is another than its neighbour by more than a haze is. (Of the softest letter a page draws half of it lies between two pixels.)
fn soft(under: &[u32]) -> bool {
    let steep = |some: &[u32], beside: &[u32]| some.iter().zip(beside).fold(false, |found, (a, b)| found | ((a >> 8 & 255).abs_diff(b >> 8 & 255) > 24));
    let rows = |from: u32| under[(from * W) as usize..((from + BAND_H) * W) as usize].chunks_exact(W as usize);
    rows(0).zip(rows(1)).all(|(row, next)| !steep(row, &row[1..]) && !steep(row, next))
}

/// From `x` on along `row`, past all that is `g`.
#[inline(always)]
fn past(row: &[u32], mut x: usize, g: u32) -> usize {
    while x + 8 <= row.len() && row[x..x + 8].iter().fold(0, |unlike, &c| unlike | (c ^ g)) == 0 {
        x += 8;
    }
    while x < row.len() && alike(row[x], g) {
        x += 1;
    }
    x
}

/// What a row stands on: the ground of the row over it (`over`) while a quarter of it is that, or what nearly half of it is.
fn ground_of(row: &[u32], over: Option<u32>) -> Option<u32> {
    let share = |g: u32, step: usize| row.iter().step_by(step).filter(|&&c| alike(c, g)).count() * step;
    // (as good as always: a quarter of it is just that colour still)
    if let Some(g) = over.filter(|&g| row.iter().step_by(4).filter(|&&c| c == g).count() * 16 >= row.len()) {
        return Some(g);
    }
    let ground = over.filter(|&g| share(g, 4) * 4 >= row.len());
    let ground = ground.or_else(|| most_of(row.iter().copied(), alike).filter(|&g| share(g, 1) * 20 >= row.len() * 9))?;
    // (its own colour, as most of it is: never that of a softened edge, by which the ground would creep from row to row into
    // the next one)
    most_of(row.iter().copied().filter(|&c| alike(c, ground)), |a, b| a == b)
}

/// What more than half of them are, if anything is.
fn most_of(all: impl Iterator<Item = u32>, same: fn(u32, u32) -> bool) -> Option<u32> {
    let (mut most, mut n) = (None, 0u32);
    for c in all {
        match most {
            Some(m) if n > 0 => n = if same(c, m) { n + 1 } else { n - 1 },
            _ => (most, n) = (Some(c), 1),
        }
    }
    most
}

/// `t` of `n` steps of the way, eased at both ends, of 256.
fn eased(t: u32, n: u32) -> u32 {
    let t = t.min(n) * 256 / n;
    t * t / 256 * (768 - 2 * t) / 256
}

/// The first column of a side.
fn half(side: usize) -> u32 {
    side as u32 * W / 2
}

impl Clear {
    pub const NONE: Self = Self {
        laid: [Laid { ground: 0, x0: 0, x1: 0, share: 0 }; LAID],
        rows: [[(0, 0); BAND]; 2],
        ground: [[0; BAND]; 2],
        other: [[[0; 12]; LINE]; 2],
        runs: [Run { ground: 0, x0: 0, x1: 0, of: 0, y: 0, large: false, own: 0 }; RUNS],
        // (all of it is noughts, so that it takes no room in the package: 137 KB. A part is written before it is read)
        parts: [Part { on: 0, ..Part::NONE }; PARTS],
        letters: [0; LETTERS],
        seen: [Seen::Not; LETTERS],
        taken: [false; LETTERS],
        stack: [0; LETTERS],
    };
    /// The rows of the app's surface it is worked out from (a letter that has just come under the band is seen whole).
    pub const ROWS: u32 = BAND_H + LETTER;

    /// And something of the system's own lies over the page there, all of one brightness (`luma`): on row `y` over the columns `spans(y)`. The
    /// print has the ink that reads on that as far as it goes: it passes behind the time and the charge as a page does.
    pub fn over_all(&mut self, printed: [(u32, u32); 2], palette: HeaderColors, luma: u32, spans: impl Fn(u32) -> (u32, u32)) {
        if HALF == 0 {
            return;
        }
        for (side, (x0, x1)) in printed.into_iter().enumerate().filter(|(_, (a, b))| a < b) {
            let (from, last) = (half(side), if side == 0 { palette.left } else { palette.right });
            let other = contrast(luma, last) != last;
            for y in LINE_ROWS.0..LINE_ROWS.1 {
                let (a, b) = spans(y);
                for x in a.max(x0).max(from)..b.min(x1).min(from + HALF as u32) {
                    let (word, bit) = (&mut self.other[side][(y - LINE_ROWS.0) as usize][(x - from) as usize / 32], 1 << ((x - from) % 32));
                    if other { *word |= bit } else { *word &= !bit }
                }
            }
        }
    }
    pub fn none(&mut self) {
        for side in 0..2 {
            self.rows[side].fill((0, 0));
            self.ground[side].fill(0);
            self.other[side].iter_mut().for_each(|row| row.fill(0));
        }
    }

    /// Work it out for an app that shows `under` (its surface, from the first row on), where the band prints `printed`.
    pub fn read(&mut self, under: &[u32], printed: [(u32, u32); 2]) {
        self.none();
        if HALF == 0 || under.len() < (Self::ROWS * W) as usize || soft(under) {
            return;
        }
        let mut laid = 0;
        for (side, (x0, x1)) in printed.into_iter().enumerate().filter(|(_, (a, b))| a < b) {
            let from = half(side);
            let at = |x: u32| x.saturating_sub(from).min(HALF as u32) as u16;
            // (what the print stands on is looked for round it, not on the key beside the box it is over)
            let near = at(x0.saturating_sub(ROUND)) as usize..at(x1 + ROUND) as usize;
            let Some((runs, parts)) = self.take_apart(under, side, near) else {
                self.ground[side].fill(0);
                continue;
            };
            self.choose(parts, (at(x0.saturating_sub(NEAR)), at(x1 + NEAR)), if side == 0 { HALF as u16 } else { 0 });
            for k in 0..runs {
                let run = self.runs[k];
                let part = self.parts[self.whole(run.of) as usize];
                if !part.gone && !(run.large && run.own == 0) {
                    continue;
                }
                let (y, foot) = (run.y as u32, part.foot as u32);
                let left = if y > WHOLE { eased(y - WHOLE, BAND_H - WHOLE) } else { 0 };
                // (its last rows go together, so that no crumbs of it lie under the time)
                let left = if foot < BAND_H { left * eased(foot.saturating_sub(WHOLE), BAND_H - WHOLE) / 256 } else { left };
                if laid == LAID {
                    self.rows[side].fill((0, 0));
                    break;
                }
                self.laid[laid] = Laid { ground: run.ground, x0: run.x0, x1: run.x1, share: if part.gone { ((256 - left) * FULL / 256) as u8 } else { 0 } };
                let row = &mut self.rows[side][y as usize];
                *row = (if row.0 == row.1 { laid as u16 } else { row.0 }, laid as u16 + 1);
                laid += 1;
            }
        }
    }

    /// With what has been worked out for `under`: which pixels of the print take the other ink than `palette` gives it.
    pub fn inks(&mut self, under: &[u32], printed: [(u32, u32); 2], palette: HeaderColors) {
        if HALF == 0 {
            return;
        }
        for (side, (x0, x1)) in printed.into_iter().enumerate().filter(|(_, (a, b))| a < b) {
            let (from, last) = (half(side), if side == 0 { palette.left } else { palette.right });
            let (a, b) = (x0.max(from), x1.min(from + HALF as u32));
            for y in LINE_ROWS.0..LINE_ROWS.1 {
                let ground = self.ground[side][y as usize];
                let Some(row) = under.get((y * W + a) as usize..(y * W + b) as usize).filter(|_| ground != 0) else { continue };
                if past(row, 0, ground) == row.len() && contrast(luma(ground), last) == last {
                    continue;
                }
                for (x, &rgb) in (a - from..).zip(row) {
                    // (a picture is judged as a whole, by the mean the palette is made of)
                    let on = self.over(side, x, y);
                    if on.is_some_and(|l| l.share == 0) || contrast(luma(self.laid_on(rgb, on)), last) == last {
                        continue;
                    }
                    self.other[side][(y - LINE_ROWS.0) as usize][x as usize / 32] |= 1 << (x % 32);
                }
            }
        }
    }

    /// The print of row `y` has both inks: then pixel `x` of it is the other one where `other` says so.
    pub fn both(&self, y: u32) -> bool {
        (LINE_ROWS.0..LINE_ROWS.1).contains(&y) && (0..2).any(|side| self.other[side][(y - LINE_ROWS.0) as usize].iter().any(|&bits| bits != 0))
    }
    pub fn other(&self, x: u32, y: u32) -> bool {
        let side = (x >= W / 2) as usize;
        let x = x - half(side);
        (LINE_ROWS.0..LINE_ROWS.1).contains(&y) && self.other[side][(y - LINE_ROWS.0) as usize].get(x as usize / 32).is_some_and(|bits| bits >> (x % 32) & 1 != 0)
    }

    /// What is laid at column `x` of a half, or the picture there.
    fn over(&self, side: usize, x: u32, y: u32) -> Option<Laid> {
        let (a, b) = *self.rows[side].get(y as usize)?;
        self.laid.get(a as usize..b as usize)?.iter().copied().find(|l| (l.x0 as u32..l.x1 as u32).contains(&x))
    }
    fn laid_on(&self, rgb: u32, on: Option<Laid>) -> u32 {
        match on.filter(|l| l.share > 0) {
            Some(l) => mix(rgb, l.ground, l.share as f32 / FULL as f32),
            None => rgb,
        }
    }

    /// What is seen at (x, y), where the app shows `rgb`.
    pub fn behind(&self, rgb: u32, x: u32, y: u32) -> u32 {
        let side = (x >= W / 2) as usize;
        self.laid_on(rgb, self.over(side, x - half(side), y))
    }

    /// Row `y` of it, over the app's pixels.
    pub fn lay(&self, p: &mut Pen<impl Hardware>, y: u32) {
        self.lay_part(p, y, 1.0);
    }
    /// So much of it.
    pub fn lay_part(&self, p: &mut Pen<impl Hardware>, y: u32, much: f32) {
        for side in 0..2 {
            let Some(&(a, b)) = self.rows[side].get(y as usize) else { return };
            for l in self.laid.get(a as usize..b as usize).unwrap_or(&[]).iter().filter(|l| l.share > 0) {
                for x in l.x0..l.x1 {
                    over(p, (half(side) + x as u32) as i32, y as i32, l.ground & 0x00ff_ffff, much * l.share as f32 / FULL as f32);
                }
            }
        }
    }

    /// Which letters go: those of a line of words, or of a sign, that comes into the columns `at`; of a line longer than what
    /// is looked at (its `end`) only the word that does.
    fn choose(&mut self, parts: usize, at: (u16, u16), end: u16) {
        let mut n = 0;
        for k in 0..parts {
            let part = self.parts[k];
            // (what stands on a letter is a hole in it)
            let hole = part.on != NOTHING && self.parts[self.whole(part.on) as usize].letter();
            if part.up as usize != k || hole || !part.letter() {
                continue;
            }
            let part = &mut self.parts[k];
            (part.gone, part.foot) = (part.x0 < at.1 && part.x1 > at.0, part.y1);
            if n < LETTERS {
                (self.letters[n], self.seen[n]) = (k as u16, Seen::Not);
            }
            n += 1;
        }
        // (where there are more than words have, each goes by itself)
        for i in 0..if n > LETTERS { 0 } else { n } {
            if !self.parts[self.letters[i] as usize].gone {
                continue;
            }
            if self.seen[i] == Seen::Not && self.with_it(i, n, IN_LINE, end) {
                continue;
            }
            if self.seen[i] != Seen::Gone {
                self.with_it(i, n, IN_WORD, end);
            }
        }
    }

    /// Whatever stands no more than `gap` from letter `i`, or from what does, goes with it. False: that runs out of what is
    /// looked at, and nothing went.
    fn with_it(&mut self, i: usize, n: usize, gap: u32, end: u16) -> bool {
        let mut all = self.parts[self.letters[i] as usize];
        self.taken[..n].fill(false);
        self.taken[i] = true;
        self.stack[0] = i as u16;
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let one = self.parts[self.letters[self.stack[top] as usize] as usize];
            for j in 0..n {
                let other = self.parts[self.letters[j] as usize];
                if !self.taken[j] && one.beside(&other, gap) {
                    (self.taken[j], self.stack[top]) = (true, j as u16);
                    top += 1;
                    all = all.with(other);
                }
            }
        }
        let whole = gap == IN_WORD || if end > 0 { all.x1 < end } else { all.x0 > 0 };
        for j in 0..n {
            if self.taken[j] {
                if whole {
                    let part = &mut self.parts[self.letters[j] as usize];
                    (part.gone, part.foot) = (true, all.y1);
                }
                self.seen[j] = if whole { Seen::Gone } else { Seen::Long };
            }
        }
        whole
    }

    /// What stands on each row's own ground on a side, and on what is large there, in `runs` (of the band's rows) and
    /// `parts`: how many of both (none: more than there is room for).
    fn take_apart(&mut self, under: &[u32], side: usize, near: core::ops::Range<usize>) -> Option<(usize, usize)> {
        let at = |y: u32| &under[(y * W + half(side)) as usize..][..HALF];
        let (mut count, mut kept) = ((0, 0), 0);
        let mut over: Option<u32> = None;
        // the runs of the row over it: on its ground, and on what is large there
        let mut before = [(0, 0); 2];
        for y in 0..Self::ROWS {
            let row = at(y);
            if y == BAND_H {
                kept = count.0;
            } else if y > BAND_H {
                // (under the band only what began in it matters, while that may still be a letter, and of each row only what
                // the next one joins to it)
                let part = |k: usize| self.parts[self.whole(self.runs[k].of) as usize];
                if !(before[0].0..before[1].1).map(part).any(|p| (p.y0 as u32) < BAND_H && p.letter()) {
                    break;
                }
                self.runs.copy_within(before[0].0..before[1].1, kept);
                before = moved(before, kept);
                count.0 = before[1].1;
            }
            let first = count.0;
            if y > 0 && row == at(y - 1) {
                // (most rows are just like the one over them)
                let n = before[1].1 - before[0].0;
                if first + n > RUNS {
                    return None;
                }
                self.runs.copy_within(before[0].0..before[1].1, first);
                for k in first..first + n {
                    self.runs[k].y = y as u8;
                    let (part, more) = (self.whole(self.runs[k].of) as usize, self.runs[k].x1 - self.runs[k].x0);
                    (self.parts[part].y1, self.parts[part].all) = (y as u8, self.parts[part].all.saturating_add(more));
                }
                if y < BAND_H {
                    self.ground[side][y as usize] = self.ground[side][y as usize - 1];
                }
                (count.0, before) = (first + n, moved(before, first));
                continue;
            }
            let ground = ground_of(&row[near.clone()], over);
            if let (Some(g), Some(kept)) = (ground, self.ground[side].get_mut(y as usize)) {
                *kept = g;
            }
            if let Some(g) = ground {
                let cut = if side == 0 { 0 } else { HALF };
                self.stretches(row, 0..HALF, g, (y, NOTHING, cut), before[0], &mut count)?;
            }
            let one = (first, count.0);
            for k in one.0..one.1 {
                let run = self.runs[k];
                let on = run.x0 as usize..run.x1 as usize;
                if on.len() < SURFACE {
                    continue;
                }
                // (as it was on the row over it; whether a picture has come to an end is asked every fourth row)
                let over = (before[0].0..before[0].1).map(|k| self.runs[k]).find(|r| r.large && r.x0 < run.x1 && run.x0 < r.x1);
                let own = match over {
                    Some(over) if over.own == 0 && y % 4 != 0 => None,
                    _ => ground_of(&row[on.clone()], over.map(|r| r.own).filter(|&g| g != 0)),
                };
                (self.runs[k].large, self.runs[k].own) = (true, own.unwrap_or(0));
                if let Some(g) = own {
                    self.stretches(row, on, g, (y, run.of, 0), before[1], &mut count)?;
                }
            }
            (over, before) = (ground, [one, (one.1, count.0)]);
        }
        Some((kept, count.1))
    }

    /// The stretches of `row` within `span` that are not `ground`, each with what it touches of the row over it (`above`);
    /// `y`, the part it stands on, and the glass's side. None: no room for them.
    fn stretches(&mut self, row: &[u32], span: core::ops::Range<usize>, ground: u32, (y, on, side): (u32, u16, usize), mut above: (usize, usize), count: &mut (usize, usize)) -> Option<()> {
        let row = &row[..span.end];
        let mut x = span.start;
        loop {
            x = past(row, x, ground);
            if x == row.len() {
                return Some(());
            }
            let x0 = x;
            while x < row.len() && !alike(row[x], ground) {
                x += 1;
            }
            while above.0 < above.1 && (self.runs[above.0].x1 as usize) < x0 {
                above.0 += 1;
            }
            let mut of = None;
            for k in above.0..above.1 {
                let over = self.runs[k];
                if over.x0 as usize > x {
                    break;
                }
                if alike(over.ground, ground) {
                    let other = self.whole(over.of);
                    of = Some(of.map_or(other, |one| self.join(one, other)));
                }
            }
            if count.0 == RUNS || (of.is_none() && count.1 == PARTS) {
                return None;
            }
            let cut = if on == NOTHING { (if side == 0 { x0 } else { x }) == side } else { x0 == span.start || x == span.end };
            let run = Part { x0: x0 as u16, x1: x as u16, y0: y as u8, y1: y as u8, all: (x - x0) as u16, up: count.1 as u16, on, cut, ..Part::NONE };
            let of = match of {
                Some(of) => {
                    self.parts[of as usize] = self.parts[of as usize].with(run);
                    of
                }
                None => {
                    self.parts[count.1] = run;
                    count.1 += 1;
                    run.up
                }
            };
            self.runs[count.0] = Run { ground, x0: x0 as u16, x1: x as u16, of, y: y as u8, large: false, own: 0 };
            count.0 += 1;
        }
    }

    /// The part `n` now belongs to.
    fn whole(&self, mut n: u16) -> u16 {
        while self.parts[n as usize].up != n {
            n = self.parts[n as usize].up;
        }
        n
    }

    /// Two parts, each whole, are one: which.
    fn join(&mut self, a: u16, b: u16) -> u16 {
        if a != b {
            self.parts[a as usize] = self.parts[a as usize].with(self.parts[b as usize]);
            self.parts[b as usize].up = a;
        }
        a
    }
}

/// The same runs from `to` on.
fn moved([one, two]: [(usize, usize); 2], to: usize) -> [(usize, usize); 2] {
    let at = |k: usize| k - one.0 + to;
    [(at(one.0), at(one.1)), (at(two.0), at(two.1))]
}
