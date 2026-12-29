//! Light turns into dark, and dark into light, on all of the glass in one movement (the owner, 28 December: "switching from light mode to dark mode is glitchy").
//!
//! What was seen before, from the code: applications draw straight into the memory the runtime shows (violet's device.rs `Screen::canvas`). As the look changed the page in front was drawn anew in there, most of a tenth of a second on
//! the phone, and whatever was laid over it meanwhile (the control center, which moves then) brought the half of it that was done onto the glass; then the application put the old page back and faded over from that, each at its own
//! time. In Settings the new page came as a circle with a hard edge, drawn whole for every picture while Home drew itself anew at the same time.
//!
//! So it is done here, where all of it comes together. **The page as it was stands** (`was`) until the application in front has read the new look and handed over a whole picture in it. **Then the one goes into the other** for
//! `SECONDS`, whatever the application draws by then; what lies over it, the top edge, stays itself, and Display prints the time over what is there, in the ink that reads on it: that turns as the page is half way. Behind it Home draws
//! itself anew once the page in front has done so, and the others after that (turning.rs).
//!
//! Without the screen and seL4: host tests in tests/integration/scenarios/turn.rs.
use super::motion_draw::{pixels, Frame, Rect, H, W};
use alloc::vec::Vec;

/// So long the one goes into the other.
pub const SECONDS: f32 = 0.30;
/// An application that has not read the look by then has no other page to show. (Nanoseconds, all of these.)
const READS_IN: u64 = 250_000_000;
/// One that has read it and still hands nothing whole over is not waited for any longer.
const DRAWN_IN: u64 = 1_200_000_000;
/// A picture for each refresh of the panel: the first is one refresh on its way already.
const REFRESH: u64 = 16_666_667;

pub struct Turn {
    /// Whose page.
    pub pid: u32,
    was: Vec<u32>,
    asked: u64,
    read: bool,
    drawn: bool,
    stage: Stage,
    /// How much of the new page is there, of 256.
    there: u32,
    /// Nothing is to move (Settings › Reduce motion): the new page is there at once, but whole.
    still: bool,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Waits,
    /// The new page is there; the picture of it that is out of focus, under the control center, is made.
    Softens,
    Ready,
    Goes { began: u64, next: u64 },
}
/// What is to be done now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Nothing,
    /// The new page is there: is there something of it to be made first (`softened` once that is done)?
    Softens,
    /// The glass is to be composed again; `begins`: for the first time.
    Frame { begins: bool },
    /// The page is the application's own from now on. The glass is composed once more.
    Over,
}

impl Turn {
    /// Application `pid`, whose page is seen as `page`, is about to wear another look. `knows`: it changed that itself. None: there is no memory for it, and it turns as it can.
    pub fn of(pid: u32, page: &dyn Frame, knows: bool, still: bool, now: u64) -> Option<Turn> {
        let mut was = Vec::new();
        was.try_reserve_exact(W * H).ok()?;
        was.resize(W * H, 0);
        was.chunks_exact_mut(W).enumerate().for_each(|(y, row)| page.read(y, 0, row));
        Some(Turn { pid, was, asked: now, read: knows, drawn: false, stage: Stage::Waits, there: 0, still })
    }
    /// The look changed once more before all of it was over: from what is seen now, and to the look that comes.
    pub fn again(&mut self, page: &dyn Frame, knows: bool, now: u64) {
        let mut row = Vec::new();
        if row.try_reserve_exact(W).is_ok() {
            row.resize(W, 0);
            for y in 0..H {
                self.row(y, 0, page, &mut row);
                self.was[y * W..(y + 1) * W].copy_from_slice(&row);
            }
        }
        (self.asked, self.read, self.drawn, self.stage, self.there) = (now, knows, false, Stage::Waits, 0);
    }
    /// It has read the look (`get-prefix fp.`): what it hands over from now on is in that.
    pub fn reads(&mut self, pid: u32) {
        self.read |= pid == self.pid;
    }
    /// It hands over `part` of its page.
    pub fn handed(&mut self, part: Rect) {
        self.drawn |= self.read && part.w >= W as i32 && part.h * 4 >= H as i32 * 3;
    }
    /// The one goes into the other, a picture with every refresh.
    pub fn goes(&self) -> bool {
        matches!(self.stage, Stage::Goes { .. })
    }
    pub fn softened(&mut self) {
        if self.stage == Stage::Softens {
            self.stage = Stage::Ready;
        }
    }

    pub fn step(&mut self, now: u64) -> Step {
        match self.stage {
            Stage::Waits => {
                let since = now.saturating_sub(self.asked);
                if !self.read && since >= READS_IN {
                    return Step::Over;
                }
                if !self.drawn && since < DRAWN_IN {
                    return Step::Nothing;
                }
                if self.still {
                    return Step::Over;
                }
                self.stage = Stage::Softens;
                Step::Softens
            }
            Stage::Ready => {
                self.stage = Stage::Goes { began: now.saturating_sub(REFRESH), next: now };
                self.frame(now, true)
            }
            Stage::Softens => Step::Softens,
            Stage::Goes { next, .. } if now < next => Step::Nothing,
            Stage::Goes { .. } => self.frame(now, false),
        }
    }
    fn frame(&mut self, now: u64, begins: bool) -> Step {
        let Stage::Goes { began, next } = self.stage else { return Step::Nothing };
        let t = (now.saturating_sub(began)) as f32 / (SECONDS * 1e9);
        if t >= 1.0 {
            return Step::Over;
        }
        self.there = (t * t * (3.0 - 2.0 * t) * 256.0) as u32;
        // (on the panel's own beat, however late this one is)
        let late = now.saturating_sub(next) / REFRESH;
        self.stage = Stage::Goes { began, next: next + (late + 1) * REFRESH };
        Step::Frame { begins }
    }
    /// When there is something to do next.
    pub fn deadline(&self) -> u64 {
        match self.stage {
            Stage::Waits if !self.drawn => self.asked + if self.read { DRAWN_IN } else { READS_IN },
            Stage::Waits | Stage::Softens | Stage::Ready => 0,
            Stage::Goes { next, .. } => next,
        }
    }
    pub fn there(&self) -> u32 {
        self.there
    }

    /// Row `y` of what is seen, from column `x0` on. `page`: the application's as it is now, which may be half drawn until it is asked for.
    pub fn row(&self, y: usize, x0: usize, page: &dyn Frame, out: &mut [u32]) {
        let was = &self.was[y * W + x0..y * W + x0 + out.len()];
        if self.there == 0 {
            return pixels::copy(out, was);
        }
        page.read(y, x0, out);
        pixels::blend(out, was, 256 - self.there);
    }
}
