//! A menu that comes out of a key, as the iPhone's does out of its globe: a card with rows, one word each. A finger that stays down goes over the rows and lifts on one; a tap leaves it open, and a second one chooses. A touch beside it closes it,
//! and does nothing else. (The keyboard's two signs open one: ../keyboard/choose.rs.)
//!
//! Its measures are the rules for a container in a container (docs/design/os-store/v27.md, measured on the iPhone): a row is a capsule, `ROW` high, no gap between two; the card stands `ROUND` round them on every side, so its corner is the
//! capsule's and that, about one centre; a word begins twice as far from its row's end; two groups are `ROUND` further apart. One grey, and what is chosen lies in it in white.
//!
//! It opens out of the key level: all four sides set off together and arrive together, in a quarter of a second; it goes back faster. Rows do not slide: the one a finger is on is another one at once, with a tick.
use crate::faceplate::{self as fp, spring::{smoothstep, spring, Motion}, tokens::{device, Spring}, Style, Typography, SCALE};
use crate::{device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP}, Canvas, Color};

pub const ROW: f32 = 48.0;
/// Between the card and what lies in it.
pub const ROUND: f32 = 10.0;
/// The card's corner: a row's and the distance between the two.
pub const CORNER: f32 = ROW / 2.0 + ROUND;
/// From a row's end to its word, and to its sign.
const IN: f32 = 18.0;
const SIGN: f32 = 18.0;
/// Between a word and the sign behind it.
const APART: f32 = 14.0;
const LEAST: f32 = 196.0;
/// How far from the side of the glass it stands.
const BESIDE: f32 = 10.0;
/// So far over its lowest row, or beside it, a finger still is on that one: a thumb is not a point.
const NEAR: f32 = 6.0;
const WORD: Style = Style { mono: false, size: 16.0, line: 24.0, weight: 400, tracking_em: 0.0, uppercase: false };
const OPENS: Spring = spring(0.25, 1.0);
const CLOSES: Spring = spring(0.17, 1.0);

/// What a row says.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub word: String,
    /// It is in use: a check stands at its end.
    pub on: bool,
    /// It begins another group.
    pub apart: bool,
}
impl Row {
    pub fn new(word: impl Into<String>, on: bool) -> Row {
        Row { word: word.into(), on, apart: false }
    }
    pub fn apart(self) -> Row {
        Row { apart: true, ..self }
    }
}
/// Its tones: the card, the row a finger is on (or that is chosen), and the words.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tones {
    pub card: Color,
    pub row: Color,
    pub ink: Color,
}

/// What a touch did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Did {
    Nothing,
    /// This row is chosen; the menu goes.
    Chose(usize),
    /// It goes, and nothing is chosen.
    Left,
}

pub struct Menu {
    rows: Vec<Row>,
    /// The upper edge of each row, from the card's.
    tops: Vec<f32>,
    /// The key it came out of, and the card: left, top, width, height (points of the glass).
    from: [f32; 4],
    card: [f32; 4],
    open: Motion,
    at: Option<usize>,
    /// The finger that opened it is still down, and has not left its key.
    first: bool,
    /// A finger came down beside it: until that lifts nothing is anybody's.
    beside: bool,
}
impl Menu {
    /// It opens out of the key at `from` (left, top, width, height), and stands over that, its lower edge at `foot`: at the side of the glass the key is nearer to.
    pub fn open(f: &Typography, rows: Vec<Row>, from: [f32; 4], foot: f32, still: bool) -> Menu {
        let (mut tops, mut y) = (Vec::new(), ROUND);
        for (n, row) in rows.iter().enumerate() {
            y += if row.apart && n > 0 { ROUND } else { 0.0 };
            tops.push(y);
            y += ROW;
        }
        let glass = device::HANDSET.width;
        // (where one has a check all leave room for it)
        let sign = if rows.iter().any(|r| r.on) { APART + SIGN } else { 0.0 };
        let words = rows.iter().map(|r| f.width(WORD, &r.word)).fold(0.0, f32::max);
        let wide = (words + sign + 2.0 * (IN + ROUND)).ceil().clamp(LEAST, glass - 2.0 * BESIDE);
        let high = y + ROUND;
        let left = if from[0] + from[2] / 2.0 > glass / 2.0 { glass - BESIDE - wide } else { BESIDE };
        let mut open = Motion::at(if still { 1.0 } else { 0.0 });
        open.target = 1.0;
        Menu { rows, tops, from, card: [left, (foot - high).max(BESIDE), wide, high], open, at: None, first: true, beside: false }
    }
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }
    /// It is on its way back.
    pub fn goes(&self) -> bool {
        self.open.target < 0.5
    }
    pub fn gone(&self) -> bool {
        self.goes() && self.open.value <= 0.001
    }
    pub fn moving(&self) -> bool {
        self.open.value != self.open.target
    }
    /// How far it is open, 0 to 1.
    pub fn far(&self) -> f32 {
        self.open.value.clamp(0.0, 1.0)
    }
    /// The row a finger is on.
    pub fn at(&self) -> Option<usize> {
        self.at
    }
    pub fn closes(&mut self, still: bool) {
        self.open.target = 0.0;
        self.at = None;
        if still {
            self.open.set(0.0);
        }
    }
    pub fn step(&mut self, dt: f32) {
        self.open.step(dt, if self.goes() { &CLOSES } else { &OPENS }, 0.002);
    }
    /// Where it stands open: left, top, width, height.
    pub fn card(&self) -> [f32; 4] {
        self.card
    }
    /// The middle of a row.
    pub fn middle(&self, n: usize) -> (f32, f32) {
        (self.card[0] + self.card[2] / 2.0, self.card[1] + self.tops[n] + ROW / 2.0)
    }
    fn on(&self, x: f32, y: f32) -> Option<usize> {
        let [left, top, wide, _] = self.card;
        // (a gap between two groups is nobody's; at the outer sides one is a little more generous)
        (left - NEAR..left + wide + NEAR).contains(&x).then(|| self.tops.iter().position(|t| (top + t..top + t + ROW).contains(&y))).flatten()
    }
    fn inside(&self, x: f32, y: f32) -> bool {
        let [left, top, wide, high] = self.card;
        (left - NEAR..left + wide + NEAR).contains(&x) && (top - NEAR..top + high + NEAR).contains(&y)
    }
    /// A touch, wherever it is: all of them are the menu's while it stands.
    pub fn touch(&mut self, kind: u16, x: f32, y: f32) -> Did {
        if self.goes() {
            return Did::Nothing;
        }
        match kind {
            TOUCH_DOWN => {
                self.first = false;
                self.beside = !self.inside(x, y);
                self.at = self.on(x, y);
                if self.beside {
                    return Did::Left;
                }
                if self.at.is_some() {
                    fp::feel::haptic("tick");
                }
            }
            TOUCH_MOVE if !self.beside => {
                let at = self.on(x, y);
                if at != self.at {
                    self.at = at;
                    if at.is_some() {
                        fp::feel::haptic("tick");
                    }
                }
                let [left, top, wide, high] = self.from;
                self.first &= (left - NEAR..left + wide + NEAR).contains(&x) && (top - NEAR..top + high + NEAR).contains(&y);
            }
            TOUCH_UP if !self.beside => {
                // (the finger that opened it lifts where it came down: that was a tap, and it stays)
                return match self.at.take() {
                    Some(n) => Did::Chose(n),
                    None if std::mem::take(&mut self.first) || self.inside(x, y) => Did::Nothing,
                    None => Did::Left,
                };
            }
            _ => {}
        }
        Did::Nothing
    }

    /// It, everything `down` lower.
    pub fn draw(&self, c: &mut Canvas, f: &Typography, down: f32, t: &Tones) {
        let k = self.far();
        if k <= 0.0 {
            return;
        }
        let side = |n: usize| self.from[n] + (self.card[n] - self.from[n]) * k;
        let [x, y, w, h] = [0, 1, 2, 3].map(side);
        let round = |v: f32| (v * SCALE).round() as i32;
        let room = crate::Rect::new(round(x), round(y + down), round(x + w), round(y + down + h));
        let corner = CORNER.min(room.width().min(room.height()) as f32 / 2.0 / SCALE);
        c.soft_rect(room, corner * SCALE, t.card);
        // (what is in it goes with its lower edge and its left side, so no word is ever cut by that, and is there once it has room)
        let seen = smoothstep(0.45, 0.95, k);
        if seen <= 0.0 {
            return;
        }
        let clip = c.clip();
        let shift = c.shift_y();
        c.set_clip(crate::Rect::new(room.x0, room.y0 + shift, room.x1, room.y1 + shift).intersect(clip));
        let by = (fp::snap(x), fp::snap(y + h - self.card[3] + down));
        let ink = crate::mix(t.card, t.ink, seen) | 0xFF00_0000;
        for (n, (row, top)) in self.rows.iter().zip(&self.tops).enumerate() {
            let (left, top, wide) = (by.0 + ROUND, by.1 + top, w - 2.0 * ROUND);
            if self.at == Some(n) {
                c.soft_rect_in(fp::bounds(left, top, wide, ROW), ROW / 2.0 * SCALE, crate::corner::KEY_CURVE, crate::mix(t.card, t.row, seen) | 0xFF00_0000);
            }
            let room = self.card[2] - 2.0 * (ROUND + IN) - if row.on { SIGN + APART } else { 0.0 };
            f.label(c, WORD, &f.fit(WORD, &row.word, room), left + IN, top + (ROW - WORD.line) / 2.0, ink);
            if row.on {
                check(c, left + wide - IN - SIGN, top + (ROW - SIGN) / 2.0, ink);
            }
        }
        c.set_clip(clip);
    }
}

/// The check at the end of a row, `SIGN` across at (x, y): the one the stores have (shop/parts.rs), which is not there in an application that needs no network.
fn check(c: &mut Canvas, x: f32, y: f32, ink: Color) {
    const WAY: [(f32, f32); 3] = [(5.0, 12.5), (9.7, 17.2), (19.0, 7.5)];
    let side = (SIGN * SCALE) as usize;
    let at = |p: (f32, f32)| (p.0 / 24.0 * side as f32, p.1 / 24.0 * side as f32);
    let mut cover = vec![0u8; side * side];
    for two in WAY.windows(2) {
        super::flower::stroke(&mut cover, side, at(two[0]), at(two[1]), 1.7 * SCALE / 2.0);
    }
    for (n, row) in cover.chunks_exact(side).enumerate() {
        c.blend_row(fp::px(x), fp::px(y) + n as i32, row, ink);
    }
}

#[cfg(test)]
mod tests;
