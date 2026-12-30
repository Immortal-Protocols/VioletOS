//! A question, the lock or the pad on its way over a page that lies on a plane of its own (services/display/process.rs: the application's surface below, Display's transparent scanout over it, blended by the display engine). **Nothing of the page is read or written**: it is held as it
//! is and gets darker by its plane's own alpha (`Hardware::page_keeps`), and of Display's plane only what is another thing in this picture is written.
//!
//! That memory is device memory on the Moto G Play 2024: each read of it is a bus transaction, and each write counts. So for each row of each of its two buffers it is known what is there (`Row`): how far the black reaches, from where on it is whole, and from where to where something stands
//! on it. A row is put together in this processor's own memory, and only those parts of it that were something or are something now go out. (Every picture was the whole surface read, made darker and written, 1.15 million pixels each: 58 ms, 17 pictures a second. 28 December.)
use super::ask_card::{Body, BLACK};
use super::things::{Spans, Stands, Stood, Things};
use super::{Hardware, Pen, Rect, H, W};

const HALF: usize = W as usize / 2;
/// So many rows are put together at a time.
pub const STRIP: usize = 16;
/// Down to here the time and the signs stand, and the point: these rows are written whole.
pub const TOP: u32 = 72;

/// What a row has: from its middle to both sides so many columns are black and all but the last few of them whole; and where something stands on that, and a number for what that is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Row {
    whole: u16,
    black: u16,
    at: Stood,
    what: u32,
}
const NOTHING: Row = Row { whole: 0, black: 0, at: Stood::NONE, what: 0 };

pub struct Plane {
    rows: [[Row; H as usize]; 2],
    /// It is known what is in each buffer, and with which outline.
    known: [bool; 2],
    body: [Option<Body>; 2],
    cover: [[u8; HALF]; STRIP],
}
/// What there is to be seen.
pub struct Picture<'a> {
    pub body: &'a Body,
    pub things: &'a Things,
    pub stands: Stands<'a>,
}
impl Plane {
    pub const fn new() -> Plane {
        // (all of it nought, so that it is no part of the package)
        Plane { rows: [[NOTHING; H as usize]; 2], known: [false; 2], body: [None; 2], cover: [[0; HALF]; STRIP] }
    }
    /// Something else was drawn there.
    pub fn forget(&mut self) {
        self.known = [false; 2];
    }
    /// Onto buffer `at`, of which the first `clear` rows are as they were written last: down to row `rows`. `under` and `over`: what else stands in the first `TOP` rows, under the black and over it. `strip`: where rows are put together. How many pixels were written.
    #[allow(clippy::too_many_arguments)]
    pub fn paint<B: Hardware>(&mut self, hw: &mut B, strip: &mut [u32; W as usize * STRIP], at: usize, clear: u32, rows: u32, it: &Picture, under: impl Fn(&mut Pen<B>), over: impl Fn(&mut Pen<B>)) -> u64 {
        let at = at & 1;
        let clear = if self.known[at] { clear } else { 0 };
        // (the same black as there is: its edge is no other one)
        let same = self.body[at].is_some_and(|b| b == *it.body);
        let (bend, glass) = it.body.curves();
        let flat = it.body.flat();
        let mut lines = [NOTHING; STRIP];
        let (mut last, mut cover_of) = (NOTHING, None::<usize>);
        let mut written = 0;
        let mut y0 = 0;
        while y0 < rows {
            let n = (rows - y0).min(STRIP as u32) as usize;
            // what each row is now
            for (k, line) in lines[..n].iter_mut().enumerate() {
                let y = y0 + k as u32;
                if y as f32 >= it.body.h + 1.0 {
                    *line = NOTHING;
                } else if let (true, Some(from)) = (flat.contains(&y), cover_of) {
                    // (its sides are straight here: as the row before)
                    if from != k {
                        let of = self.cover[from];
                        self.cover[k] = of;
                    }
                    (*line, cover_of) = (last, Some(k));
                } else {
                    let (whole, black) = it.body.across(y, &bend, &glass, &mut self.cover[k]);
                    *line = Row { whole, black, ..NOTHING };
                    (last, cover_of) = (*line, flat.contains(&y).then_some(k));
                }
            }
            let mut stands = [(Stood::NONE, 0u32); STRIP];
            it.things.across(y0, &mut stands[..n], it.stands);
            // where each is written: its two edges, and what stands on it, if one of them is another
            let mut parts = [Spans::<6>::NONE; STRIP];
            for k in 0..n {
                let y = y0 + k as u32;
                (lines[k].at, lines[k].what) = stands[k];
                let (new, old) = (lines[k], self.rows[at][y as usize]);
                if y >= clear || y < TOP {
                    parts[k].add(0, W);
                    continue;
                }
                if !same && (new.black > 0 || old.black > 0) {
                    let (half, a, b) = (HALF as u32, new.whole.min(old.whole) as u32, new.black.max(old.black) as u32);
                    parts[k].add(half - b, half - a);
                    parts[k].add(half + a, half + b);
                }
                if new.what != old.what {
                    new.at.each(|l, r| parts[k].add(l, r));
                    old.at.each(|l, r| parts[k].add(l, r));
                }
            }
            let any = parts[..n].iter().any(|p| *p != Spans::NONE);
            if any {
                let clip = Rect::new(0, y0, W, y0 + n as u32);
                if y0 < TOP {
                    strip[..W as usize * n].fill(0);
                    under(&mut Pen { hw: &mut *hw, clip, row: Some((y0, &mut strip[..])) });
                }
                for k in 0..n {
                    let row = &mut strip[W as usize * k..W as usize * (k + 1)];
                    parts[k].each(|a, b| lay_black(row, (a as usize, b as usize), lines[k], &self.cover[k], y0 >= TOP));
                }
                let mut pen = Pen { hw: &mut *hw, clip, row: Some((y0, &mut strip[..])) };
                it.things.draw(&mut pen, it.stands);
                if y0 < TOP {
                    over(&mut pen);
                }
                for k in 0..n {
                    parts[k].each(|a, b| {
                        hw.put_row(y0 + k as u32, a, &strip[W as usize * k + a as usize..W as usize * k + b as usize]);
                        written += (b - a) as u64;
                    });
                }
            }
            self.rows[at][y0 as usize..y0 as usize + n].copy_from_slice(&lines[..n]);
            y0 += n as u32;
        }
        (self.known[at], self.body[at]) = (true, Some(*it.body));
        written
    }
}
/// The black of a row from one column to another, over nothing (`clear`) or over what is there.
fn lay_black(row: &mut [u32], (a, b): (usize, usize), line: Row, cover: &[u8; HALF], clear: bool) {
    if a >= b {
        return;
    }
    let (whole, black) = (line.whole as usize, line.black as usize);
    let (l, r) = ((HALF - whole).clamp(a, b), (HALF + whole).clamp(a, b));
    super::super::blit::fill(&mut row[l..r], BLACK);
    let far = |x: usize| if x < HALF { HALF - 1 - x } else { x - HALF };
    for x in (a..l).chain(r..b) {
        let c = if far(x) < black { cover[far(x)] as u32 } else { 0 };
        if clear {
            row[x] = c << 24;
        } else if c > 0 {
            row[x] = super::status_band::mix(row[x], BLACK, c as f32 / 255.0);
        }
    }
}

/// Display's own (it is one thread; a test has one for each of its).
#[cfg(not(test))]
pub fn plane() -> &'static mut Plane {
    static mut PLANE: Plane = Plane::new();
    unsafe { &mut *core::ptr::addr_of_mut!(PLANE) }
}
#[cfg(test)]
pub fn plane() -> &'static mut Plane {
    std::thread_local!(static PLANE: *mut Plane = Box::into_raw(Box::new(Plane::new())));
    unsafe { &mut *PLANE.with(|p| *p) }
}

#[cfg(test)]
#[path = "tests/plane.rs"]
mod tests;
