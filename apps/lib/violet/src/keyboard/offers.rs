//! What a letter offers that is held: the head over it gets as wide as they need, and the finger goes along them; the one it is on lies in the tone of the tray, and is written when the finger lifts.
//!
//! The iPhone's, measured as the head itself (keyboard.rs `HEAD`): the first one stands right over the key, each has 37.5 by 47 there, 10 between them and the head. Its outer corners go round the inner ones at that distance.
use super::*;

/// One of them, and how far the head goes round them.
const CELL: (f32, f32) = (33.5, 42.0);
const ROUND_THEM: f32 = (HEAD.1 - CELL.1) / 2.0;
const INNER: f32 = 8.0;
/// A letter is held for so long before they come.
pub(super) const HOLDS: Duration = Duration::from_millis(420);
const SIZE: f32 = 22.0;

#[derive(Clone, PartialEq, Debug)]
pub(super) struct Offers {
    /// The letter itself, and what else it offers; from the key on, to the right or to the left.
    all: Vec<char>,
    /// The one the finger is on.
    pub at: usize,
    /// The left side of the head, and the upper edge of its key.
    x: f32,
    key_y: f32,
    leftwards: bool,
}
impl Offers {
    /// Of the letter of a key at (x, y), so wide. None: it offers nothing.
    pub fn of(c: char, (x, y, w): (f32, f32, f32)) -> Option<Offers> {
        let all = tongue::now().offers(c);
        if all.is_empty() {
            return None;
        }
        let (wide, mid) = (all.len() as f32 * CELL.0 + 2.0 * ROUND_THEM, x + w / 2.0);
        let right = mid - CELL.0 / 2.0 - ROUND_THEM;
        let leftwards = right + wide > device::HANDSET.width;
        let x = if leftwards { mid + CELL.0 / 2.0 + ROUND_THEM - wide } else { right };
        Some(Offers { all, at: 0, x: fp::snap(x.clamp(0.0, device::HANDSET.width - wide)), key_y: y, leftwards })
    }
    fn wide(&self) -> f32 {
        self.all.len() as f32 * CELL.0 + 2.0 * ROUND_THEM
    }
    /// Which place, from the left, the one with this number has; and the other way round.
    fn place(&self, n: usize) -> usize {
        if self.leftwards { self.all.len() - 1 - n } else { n }
    }
    /// Its left side.
    fn cell(&self, n: usize) -> f32 {
        self.x + ROUND_THEM + self.place(n) as f32 * CELL.0
    }
    /// A finger is at `x` (points). True: on another one than before.
    pub fn goes(&mut self, x: f32) -> bool {
        let place = ((x - self.x - ROUND_THEM) / CELL.0).floor().clamp(0.0, self.all.len() as f32 - 1.0) as usize;
        let at = self.place(place);
        std::mem::replace(&mut self.at, at) != at
    }
    pub fn means(&self) -> char {
        self.all[self.at]
    }
    /// It over its key, everything `drop` lower.
    pub fn draw(&self, c: &mut Canvas, f: &Typography, drop: f32, upper: bool, tones: &Tray) {
        let y = fp::snap(self.key_y + drop - OVER - HEAD.1);
        head_in(c, fp::bounds(self.x, y, self.wide(), HEAD.1), (INNER + ROUND_THEM) * fp::SCALE, crate::corner::CURVE, tones);
        let style = fp::Style { mono: false, size: SIZE, line: 28.0, weight: 400, tracking_em: 0.0, uppercase: false };
        for (n, one) in self.all.iter().enumerate() {
            let x = self.cell(n);
            if n == self.at {
                c.soft_rect(fp::bounds(x, y + ROUND_THEM, CELL.0, CELL.1), INNER * fp::SCALE, tones.offered);
            }
            let one = if upper { tongue::capital(*one) } else { *one };
            f.label_mid(c, style, one.encode_utf8(&mut [0; 4]), x, x + CELL.0, y + (HEAD.1 - 28.0) / 2.0 - 1.0, tones.letter);
        }
    }
}

#[cfg(test)]
mod tests;
