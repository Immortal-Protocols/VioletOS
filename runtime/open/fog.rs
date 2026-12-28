//! Violet looks at a page, and where her look is the page goes softly out of focus and comes back (426 to 428 of the canvas). The top edge
//! says where that is, frame by frame (apps/open/topedge/src/see.rs); here it is laid over the application in front, under the edge.
//!
//! 25 December, the owner, of what ran down the page before: "horrible ... I was thinking of a super soft blur gradient running from top or
//! bottom, really soft blur, sexy, satisfying". So it has no edge and no line: from nothing to its middle it is half a page, every row is as
//! far out of focus as the blur is there, and with it comes a little milk.
//!
//! The page is read once and made small and soft in a few parts, before anything of it is seen (motion_draw.rs `Behind`, which shows what
//! lies behind a window). Each row of a frame is then between two of those pictures, or between one of them and the page as it is. Host tests:
//! tests/integration/scenarios/topedge.rs.
use super::motion_draw::{focus, pixels, Behind, Focus, Frame, H, W};
use alloc::vec::Vec;

/// Where a page is out of focus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fog {
    /// The row in its middle; `ALL`: everywhere alike.
    pub at: i32,
    /// How far out of focus the page is there, of `DEEP`, and how much milk is in it, of 256.
    pub deep: u32,
    pub milk: u32,
}

impl Fog {
    pub const ALL: i32 = i32::MIN;
    pub const DEEP: u32 = 1024;
    /// To its ends, where there is nothing of it (rows of the glass).
    const HALF: i32 = 640;

    /// As the edge says it in three words: none, where it is not out of focus at all.
    pub fn read(at: i32, deep: i32, milk: i32) -> Option<Fog> {
        (deep > 0).then(|| Fog { at: if at == Self::ALL { at } else { at.clamp(-4 * Self::HALF, 4 * H as i32) }, deep: (deep as u32).min(Self::DEEP), milk: milk.clamp(0, 256) as u32 })
    }

    /// The same, and all of the page lighter by so much (toplayer.rs `lighten`): with the milk that is in it anyway, in one go. None: it is not out of focus everywhere alike, and is made lighter by itself.
    pub fn lighter(self, by: u32) -> Option<Fog> {
        (self.at == Self::ALL).then(|| Fog { milk: self.milk + by - (self.milk * by + 128) / 256, ..self })
    }

    /// From which row to which there is anything of it.
    pub fn rows(&self) -> [u32; 2] {
        if self.at == Self::ALL {
            return [0, H as u32];
        }
        [self.at - Self::HALF, self.at + Self::HALF].map(|y| y.clamp(0, H as i32) as u32)
    }

    /// How much of it there is in row `y`, of 1: a hill that begins and ends flat, and is flat on its top.
    fn much(&self, y: usize) -> f32 {
        if self.at == Self::ALL {
            return 1.0;
        }
        let up = 1.0 - (y as i32 - self.at).abs() as f32 / Self::HALF as f32;
        if up <= 0.0 { 0.0 } else { (up * up * (3.0 - 2.0 * up) * 1.2).min(1.0) }
    }

    /// Row `y`: which step out of focus (`Behind::at`), and how much milk.
    fn row(&self, y: usize) -> (u32, u32) {
        let much = self.much(y);
        let step = match focus(much * self.deep as f32 / Self::DEEP as f32) {
            Focus::Soft { step, .. } => step,
            Focus::Clear => 0,
        };
        (step, (self.milk as f32 * much + 0.5) as u32)
    }
}

/// So many half rows of the page are read with each frame of the edge, and then one of its soft pictures is made: with eight it is all
/// there, and she looks for twenty before the blur comes.
const PART: usize = H / 8;
const WHITE: u32 = 0xffff_ffff;

/// The page it is laid over.
#[derive(Default)]
pub struct Haze {
    page: Behind,
    /// Whose page that is, and which of its pictures.
    of: (u32, u32),
    /// It was read to its end once; and it is, for this picture.
    whole: bool,
    done: bool,
    /// The row that was laid last, out of focus, and which it is (`lay`).
    row: Vec<u32>,
    row_of: Option<(usize, u32, u32, usize, usize)>,
}

impl Haze {
    /// The next part of the page `of` (its application, and the how manyeth of its frames) is read. Another application's is read from the
    /// start before anything is laid; one that draws on is read again beside being shown.
    pub fn reads(&mut self, page: &dyn Frame, of: (u32, u32)) {
        self.row_of = None;
        if self.row.len() != W && self.row.try_reserve_exact(W).is_ok() {
            self.row.resize(W, 0);
        }
        if self.of.0 != of.0 {
            self.whole = false;
        }
        if self.of.0 != of.0 || self.done && self.of.1 != of.1 {
            self.page.forget();
            (self.of, self.done) = (of, false);
        }
        if !self.done {
            self.done = self.page.ahead(page, PART);
            self.whole |= self.done;
        }
    }

    /// There is a page to lay.
    pub fn ready(&self) -> bool {
        self.whole
    }

    /// Row `y` of what is on the glass, from column `x0` on: as far out of focus as the blur is there.
    pub fn lay(&mut self, fog: &Fog, y: usize, x0: usize, px: &mut [u32]) {
        let (step, milk) = fog.row(y);
        let x1 = x0 + px.len();
        if step == 0 && milk == 0 || !self.whole || x1 > W || y >= H || self.row.len() != W {
            return;
        }
        if step > 0 {
            // (from the first picture on it needs nothing of the page itself. And two rows on end are one there: what differs between them was lost when the page was made
            // small. So each is made once and laid twice, its milk in it: all of the glass out of focus took 13 ms on the Moto G Play, with every picture of a movement)
            let with = if step < 256 { 0 } else { milk };
            let is = (y / 2, step.max(256), with, x0, x1);
            if self.row_of != Some(is) {
                // (the upper one of the two, also where what is laid again begins with the lower one: or that row would be another than when all of the glass was laid)
                self.page.at(&Nothing, step.max(256), 256, y / 2 * 2, x0, x1, &mut self.row);
                if with > 0 {
                    pixels::toward(&mut self.row[x0..x1], WHITE, with);
                }
                self.row_of = Some(is);
            }
            if step >= 256 {
                return pixels::copy(px, &self.row[x0..x1]);
            }
            pixels::blend(px, &self.row[x0..x1], step);
        }
        if milk > 0 {
            pixels::toward(px, WHITE, milk);
        }
    }
}

struct Nothing;
impl Frame for Nothing {
    fn read(&self, _y: usize, _x0: usize, _out: &mut [u32]) {}
}
