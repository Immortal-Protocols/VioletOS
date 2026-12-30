//! What is written in the black goes with it (docs/design/os-store/v28.md, the rule for every movement: "what is written on it is carried by it, never uncovered, never on a way of its own"). Until 28 December it stood where it would be from the first
//! moment on, and the sides and the foot of the black went over it: the sign of "Undo" and its key were cut by them for eight pictures.
//!
//! It lies in the room there is under the camera, as far down in that as it is written; it is as much smaller as the black is narrower, and where the black only gets lower (a finger pushes it up) it goes up with it first and gets smaller once there is no room for it; where the black rests it is what was drawn, dot for dot. Nothing of it moves by itself: the black does, and has it with it. The
//! same as a menu out of its key (apps/lib/violet/src/faceplate/pours.rs) and a question of the system (system/compositor/ask_card.rs).
//!
//! A picture of it on its way is taken from four of the thing itself, each half as large as the one before, and lies between two of them: the smaller it is, and the farther out of focus, the smaller the one it is taken from. So it costs as much whatever it is.
use crate::{draw::BLACK, liquid::{Shape, CAMERA_Y, HALF_W}};
use violet::{canvas::{fill_u32, mix_slices, mix_w}, faceplate::SCALE, Canvas, Color};

/// The room begins this far under the glass's edge (points): nothing that is written goes behind the camera.
pub const HEAD: f32 = 38.0;
/// In a round body it is so much smaller than in a card, whose corners are not in its way.
const INSIDE: f32 = 0.15;
/// So much of what is free over it and under it stays free, however little room there is.
const FREE: f32 = 0.4;
/// All the way out of focus it is taken from one that is so many times smaller than it would have to be (as powers of 2): a card, and a word beside the camera, one of which goes into the next one where it stands.
const FOCUS: f32 = 2.2;
const FOCUS_WORD: f32 = 3.0;
/// What stands beside the camera is carried from here on (points from its middle), to both sides: nothing goes through the hole.
const HOLE: f32 = 14.0;
/// And it is at its place, softly, once the black's end is so near to its own: there are 16 between the two at rest. (So a figure that gets a place longer moves nothing.)
const ARRIVES_WORD: (f32, f32) = (8.0, 20.0);
/// It is at its place before the black is, softly: when that is so near to its own (points), and from there on it goes with it. ("Before settling, icons and text shift position by a few pixels", the owner, 27 December: with the last hair of the black it went on for a third of a second.)
const ARRIVES: (f32, f32) = (1.0, 10.0);
/// So near to its place (of its size) it is there.
const THERE: f32 = 0.0006;

/// Where what is written stands now.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Carried {
    pub size: f32,
    /// Its middle where it rests, and now (points).
    open: [f32; 2],
    now: [f32; 2],
    /// So far from the middle to both sides nothing is carried (0: all of it is).
    hole: f32,
    focus: f32,
}
impl Carried {
    /// `now`: the black; `open`: the one it is written for, from row `written.0` to `written.1` of it. None: it stands at its place. (It never gets larger than it is written: black that passes its place by a hair, or goes on to something
    /// larger, leaves it where it is.)
    pub fn by(now: &Shape, open: &Shape, head: f32, written: (f32, f32)) -> Option<Carried> {
        let round = |s: &Shape| s.r.min(s.w) / s.w.min(s.h / 2.0).max(1.0);
        let rounder = ((round(now) - round(open)) / (1.0 - round(open)).max(0.05)).clamp(0.0, 1.0);
        let arrives = |now: f32, open: f32| { let less = (open - now).max(0.0); (1.0 - less * smooth(ARRIVES.0, ARRIVES.1, less) / open).max(0.0) };
        let (wide, low) = (arrives(now.w, open.w), arrives(now.h - head, open.h - head));
        // (what is free over it and under it gives way first, but for a part of that)
        let (all, tall) = (open.h - head, written.1 - written.0);
        let fits = ((low * all - FREE * low * (all - tall)) / tall).min(1.0);
        let size = wide.min(fits);
        let size = size * (1.0 - INSIDE * rounder * (1.0 - smooth(0.7, 1.0, size)));
        let middle = (written.0 + written.1) / 2.0;
        let now_at = [now.x, head + low * (middle - head)];
        (size < 1.0 - THERE || middle - now_at[1] > 0.02).then(|| Carried { size: size.max(0.01), open: [open.x, middle], now: now_at, hole: 0.0, focus: FOCUS })
    }
    /// It is at its place, but not all there yet, or any more: a card, or a word.
    pub fn stands(word: bool) -> Carried {
        Carried { size: 1.0, open: [HALF_W, 0.0], now: [HALF_W, 0.0], hole: 0.0, focus: if word { FOCUS_WORD } else { FOCUS } }
    }
    /// The same for a word beside the camera, whose black reaches as far as `open` to both sides of that when it is all there.
    pub fn word(now: &Shape, open: &Shape) -> Option<Carried> {
        let ends = |s: &Shape| [HALF_W - (s.x - s.w), s.x + s.w - HALF_W];
        let [a, b] = [0, 1].map(|n| beside(ends(now)[n], ends(open)[n]));
        let size = a.min(b);
        (size < 1.0 - THERE).then(|| Carried { size: size.max(0.01), open: [HALF_W, CAMERA_Y], now: [HALF_W, CAMERA_Y], hole: HOLE, focus: FOCUS_WORD })
    }
    /// How far out of focus it is, by how large it is (1: all the way).
    pub fn soft(&self) -> f32 {
        1.0 - smooth(0.28, 0.82, self.size)
    }
    /// How much of its light it may have by now.
    pub fn light(&self) -> f32 {
        smooth(0.14, 0.60, self.size)
    }
    /// Which place of what is written lies on a place of the glass (points).
    fn from(&self, v: f32, k: usize) -> f32 {
        let (d, hole) = (v - self.now[k], if k == 0 { self.hole } else { 0.0 });
        self.open[k] + if d.abs() <= hole { d } else { d.signum() * (hole + (d.abs() - hole) / self.size) }
    }
    /// Where a place of what is written is.
    #[cfg(test)]
    pub fn to(&self, v: f32, k: usize) -> f32 {
        let (d, hole) = (v - self.open[k], if k == 0 { self.hole } else { 0.0 });
        self.now[k] + if d.abs() <= hole { d } else { d.signum() * (hole + (d.abs() - hole) * self.size) }
    }
}
/// How large what stands beside the camera is, to one side of it: the black reaches so far there `now` (points from the camera's middle), and is to reach `open`.
fn beside(now: f32, open: f32) -> f32 {
    let less = (open - now).max(0.0);
    ((open - less * smooth(ARRIVES_WORD.0, ARRIVES_WORD.1, less) - HOLE) / (open - HOLE).max(1.0)).clamp(0.0, 1.0)
}
/// Where her sign is and how large: its middle is to be at `x`, half as wide as `half` and `air` from the end of the black, which reaches to `ends` (points) now.
pub fn sign(x: f32, half: f32, air: f32, ends: [f32; 2]) -> (f32, f32) {
    let away = x - HALF_W;
    let now = if away < 0.0 { HALF_W - ends[0] } else { ends[1] - HALF_W };
    let size = beside(now, away.abs() + half + air);
    (HALF_W + away.signum() * (HOLE + (away.abs() - HOLE).max(0.0) * size), size)
}
fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Half as large, half of that, and once more; and in which rows of each, and of the thing itself, there is anything.
pub struct Smaller {
    half: Canvas,
    quarter: Canvas,
    eighth: Canvas,
    full: [Vec<bool>; 4],
    /// Of which picture: whose, and the how manyeth.
    of: (f64, u32),
    row: [Vec<Color>; 3],
    across: [Vec<(u32, u32)>; 2],
    /// Down to which row of the last picture anything was drawn.
    was: usize,
}
impl Smaller {
    pub fn new(rows: usize) -> Smaller {
        Smaller { half: Canvas::new(360, rows / 2), quarter: Canvas::new(180, rows / 4), eighth: Canvas::new(90, rows / 8), full: Default::default(), of: (f64::MIN, 0), row: Default::default(), across: Default::default(), was: rows }
    }
    /// They are made of the upper `rows` of `whole`, once for each picture of it.
    fn is(&mut self, of: (f64, u32), whole: &Canvas, rows: usize) {
        if self.of == of {
            return;
        }
        self.of = of;
        let lit = |cv: &Canvas, rows: usize| cv.px[..rows * cv.w].chunks_exact(cv.w).map(|r| r.iter().any(|c| *c != BLACK)).collect::<Vec<_>>();
        self.full[0] = lit(whole, rows);
        halve(whole, &mut self.half, &self.full[0]);
        self.full[1] = lit(&self.half, rows / 2);
        halve(&self.half, &mut self.quarter, &self.full[1]);
        self.full[2] = lit(&self.quarter, rows / 4);
        halve(&self.quarter, &mut self.eighth, &self.full[2]);
        self.full[3] = lit(&self.eighth, rows / 8);
    }

    /// `whole`, the `of`th picture of what is written, whose upper `rows` are its own, onto the black in `out`, where `c` has it now and `soft` (0 to 1) out of focus. So many rows of `out` are its own then.
    pub fn lay(&mut self, out: &mut Canvas, whole: &Canvas, of: (f64, u32), rows: usize, c: &Carried, soft: f32) -> usize {
        let rows = rows.next_multiple_of(8).min(whole.h / 8 * 8);
        self.is(of, whole, rows);
        // (nothing of it is lower than the foot of its room)
        let end = (((c.now[1] + (rows as f32 / SCALE - c.open[1]) * c.size) * SCALE) as usize + 2).min(out.h);
        fill_u32(&mut out.px[..self.was.max(end).min(out.h) * out.w], BLACK);
        self.was = end;
        // the two it lies between
        // (nearly as large as it is written it is taken from that alone: no eye tells the two apart, and it is half the work)
        let depth = ((1.0 / c.size).log2().max(0.0) + c.focus * soft - 0.12).clamp(0.0, if c.focus > FOCUS { 3.0 } else { 2.0 });
        let first = (depth as usize).min(2);
        let share = ((depth - first as f32) * 256.0).round() as u32;
        let shares = [256 - share, share];
        let wide = out.w;
        for (n, across) in self.across.iter_mut().enumerate() {
            let small = (1 << (first + n)) as f32;
            let w = (720 >> (first + n)) as i32;
            across.clear();
            if shares[n] > 0 {
                across.extend((0..wide).map(|x| {
                    let at = ((c.from((x as f32 + 0.5) / SCALE, 0) * SCALE / small - 0.5) * 256.0).round() as i32;
                    let (i, f) = (at >> 8, (at & 255) as u32);
                    if i < 0 || i >= w - 1 { (0, 0) } else { (i as u32, f) }
                }));
            }
        }
        // (beside its sides there is nothing: what is written begins well within them)
        let side = |v: f32| (((c.now[0] + v * c.size + v.signum() * c.hole) * SCALE) as i32).clamp(0, wide as i32) as usize;
        let (a, b) = (side(-HALF_W), side(HALF_W));
        self.row.iter_mut().for_each(|r| r.resize(720, BLACK));
        let all = [whole, &self.half, &self.quarter, &self.eighth];
        for y in 0..end {
            let mut has = [false; 2];
            for n in 0..2 {
                let (cv, full) = (all[first + n], &self.full[first + n]);
                if shares[n] == 0 {
                    continue;
                }
                let at = ((c.from((y as f32 + 0.5) / SCALE, 1) * SCALE / (1 << (first + n)) as f32 - 0.5) * 256.0).round() as i32;
                let (v, f) = (at >> 8, (at & 255) as u32);
                let there = |r: i32| r >= 0 && full.get(r as usize).copied().unwrap_or(false);
                if !there(v) && !there(v + 1) {
                    continue;
                }
                has[n] = true;
                let line = |r: i32| &cv.px[r.clamp(0, full.len() as i32 - 1) as usize * cv.w..][..cv.w];
                let [between, to @ ..] = &mut self.row;
                mix_slices(&mut between[..cv.w], line(v), line(v + 1), f);
                let to = &mut to[n];
                for (to, (i, f)) in to[a..b].iter_mut().zip(&self.across[n][a..b]) {
                    *to = mix_w(between[*i as usize], between[*i as usize + 1], *f);
                }
            }
            if !has[0] && !has[1] {
                continue;
            }
            let [_, one, two] = &mut self.row;
            for (row, _) in [&mut *one, two].into_iter().zip(has).filter(|(_, has)| !has) {
                fill_u32(&mut row[a..b], BLACK);
            }
            mix_slices(&mut out.px[y * wide + a..y * wide + b], &one[a..b], &two[a..b], share);
        }
        end
    }
}
/// Every pixel of `to` from four of `from`.
fn halve(from: &Canvas, to: &mut Canvas, full: &[bool]) {
    const RB: u32 = 0x00ff_00ff;
    const G: u32 = 0x0000_ff00;
    for (y, row) in to.px.chunks_exact_mut(to.w).enumerate().take(full.len() / 2) {
        if !full[2 * y] && !full[2 * y + 1] {
            fill_u32(row, BLACK);
            continue;
        }
        let (upper, lower) = from.px[2 * y * from.w..][..2 * from.w].split_at(from.w);
        for ((d, p), q) in row.iter_mut().zip(upper.chunks_exact(2)).zip(lower.chunks_exact(2)) {
            let rb = (p[0] & RB) + (p[1] & RB) + (q[0] & RB) + (q[1] & RB);
            let g = (p[0] & G) + (p[1] & G) + (q[0] & G) + (q[1] & G);
            *d = BLACK | rb >> 2 & RB | g >> 2 & G;
        }
    }
}

#[cfg(test)]
mod tests;
