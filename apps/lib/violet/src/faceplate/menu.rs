//! A menu that comes out of a key, as the iPhone's does out of its globe: a card with rows, one word each. A finger that stays down goes over the rows and lifts on one; a tap leaves it open, and a second one chooses. A touch beside it closes it,
//! and does nothing else. (The keyboard's two signs open one: ../keyboard/choose.rs.)
//!
//! Its measures are the rules for a container in a container (docs/design/os-store/v27.md, measured on the iPhone): a row is a capsule, `ROW` high, no gap between two; the card stands `ROUND` round them on every side, so its corner is the
//! capsule's and that, about one centre; a word begins twice as far from its row's end; two groups are `ROUND` further apart. One grey, and what is chosen lies in it in white.
//!
//! It comes out of its key as a drop that gets large, with its rows on it, and goes back into that (pours.rs). Rows do not slide: the one a finger is on is another one at once, with a tick; and the one that was chosen is seen for four pictures
//! before the card goes.
use crate::faceplate::{self as fp, branch::smooth, pours::{Pour, Shape}, tokens::device, Style, Typography, SCALE};
use crate::{device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP}, Canvas, Color};
use std::hash::{Hash, Hasher};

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
/// How far from the side of the glass it stands: as far as the keys do, so that its edge is theirs. (It stood four points further in, and beside it one saw a little of the keys it covers.)
const BESIDE: f32 = fp::interactions::keyboard::SIDE;
/// About as wide as a key with a letter: of something it covers at least so much is seen beside it, or nothing.
const LOOKS_OUT: f32 = 30.0;
/// How far under the glass's upper edge at least.
const UNDER_TOP: f32 = 10.0;
/// So far over its lowest row, or beside it, a finger still is on that one: a thumb is not a point.
const NEAR: f32 = 6.0;
const WORD: Style = Style { mono: false, size: 16.0, line: 24.0, weight: 400, tracking_em: 0.0, uppercase: false };
/// So long the chosen row is seen (seconds).
const SEEN: f32 = 0.067;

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
/// Its tones: what the key's sign stands on, the card, the row a finger is on (or that is chosen), and the words.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tones {
    pub key: Color,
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
    /// The place of the key it came out of, where a finger still is on that (left, top, width, height: points of the glass).
    from: [f32; 4],
    pour: Pour,
    at: Option<usize>,
    /// It was chosen, and is seen for so long yet.
    chose: Option<f32>,
    /// The finger that opened it is still down, and has not left its key.
    first: bool,
    /// A finger came down beside it: until that lifts nothing is anybody's.
    beside: bool,
}
impl Menu {
    /// It opens out of `key`, which a finger has anywhere in `from` (left, top, width, height), and stands over that, its lower edge at `foot`: at the side of the glass the key is nearer to.
    pub fn open(f: &Typography, rows: Vec<Row>, key: Shape, from: [f32; 4], foot: f32) -> Menu {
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
        let mut pour = Pour::new(key, Shape { at: [left, (foot - high).max(UNDER_TOP), wide, high], corner: CORNER, tone: key.tone });
        pour.opens();
        Menu { rows, tops, from, pour, at: None, chose: None, first: true, beside: false }
    }
    /// Its rows say something else (another one is in use): they are as many, and where they were.
    pub fn says(&mut self, rows: Vec<Row>) {
        if rows.len() == self.rows.len() {
            self.rows = rows;
        }
    }
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }
    /// It is on its way back, or about to be: no touch is its own any more.
    pub fn goes(&self) -> bool {
        self.pour.goes() || self.chose.is_some()
    }
    pub fn gone(&self) -> bool {
        self.pour.gone()
    }
    pub fn moving(&self) -> bool {
        self.pour.moving() || self.chose.is_some()
    }
    /// How far it is open, 0 to 1.
    pub fn far(&self) -> f32 {
        self.pour.far()
    }
    /// The row a finger is on, or that was chosen.
    pub fn at(&self) -> Option<usize> {
        self.at
    }
    pub fn closes(&mut self) {
        (self.at, self.chose) = (None, None);
        self.pour.closes();
    }
    /// It is not there any more, at once.
    pub fn leaves(&mut self) {
        self.closes();
        self.pour.at_once();
    }
    pub fn step(&mut self, dt: f32) {
        if let Some(left) = &mut self.chose {
            *left -= dt;
            if *left <= 0.0 {
                self.chose = None;
                self.pour.closes();
            }
        }
        self.pour.step(dt);
    }
    /// The card and the key as one body, as far as they are now.
    pub fn pour(&self) -> &Pour {
        &self.pour
    }
    /// How much there is to be seen now of something that lies at `place` (left, top, width, height) under it: 1, all of it. What counts is how much of it would look out where the card stands: where that is less than `LOOKS_OUT` it goes, as
    /// fast as the card gets over it, and is back as that leaves; or slivers of it would stand beside the card and in its round corners. Where more of it is seen (the space bar) it stays as it is: that is only covered.
    pub fn spares(&self, [x, y, w, h]: [f32; 4]) -> f32 {
        let ([left, top, wide, high], all) = (self.card(), self.pour.card.covers([x, y, w, h]));
        let out = (left - x).max(x + w - left - wide).max(top - y).max(y + h - top - high);
        if all <= 0.0 || out >= LOOKS_OUT { 1.0 } else { 1.0 - smooth(0.30, 0.90, self.pour.body().covers([x, y, w, h]) / all) }
    }
    /// Where it stands open: left, top, width, height.
    pub fn card(&self) -> [f32; 4] {
        self.pour.card.at
    }
    /// The middle of a row.
    pub fn middle(&self, n: usize) -> (f32, f32) {
        (self.card()[0] + self.card()[2] / 2.0, self.card()[1] + self.tops[n] + ROW / 2.0)
    }
    fn on(&self, x: f32, y: f32) -> Option<usize> {
        let [left, top, wide, _] = self.card();
        // (a gap between two groups is nobody's; at the outer sides one is a little more generous)
        (left - NEAR..left + wide + NEAR).contains(&x).then(|| self.tops.iter().position(|t| (top + t..top + t + ROW).contains(&y))).flatten()
    }
    fn inside(&self, x: f32, y: f32) -> bool {
        let [left, top, wide, high] = self.card();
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
                return match self.at {
                    Some(n) => {
                        self.chose = Some(SEEN);
                        Did::Chose(n)
                    }
                    None if std::mem::take(&mut self.first) || self.inside(x, y) => Did::Nothing,
                    None => Did::Left,
                };
            }
            _ => {}
        }
        Did::Nothing
    }

    /// It with its key, everything `down` lower (whole device pixels). The key's sign belongs on top of that.
    pub fn draw(&self, c: &mut Canvas, f: &Typography, down: i32, t: &Tones) {
        // (which writing it is)
        let mut what = std::hash::DefaultHasher::new();
        (self.at, [t.card, t.row, t.ink], self.rows.iter().map(|r| r.on).collect::<Vec<_>>()).hash(&mut what);
        self.pour.toned(t.key, t.card).draw(c, [0, down], what.finish(), |c, dx, dy| c.shifted(dy, |c| {
            let [left, top, wide, _] = self.card();
            let (dx, dy) = (dx as f32 / SCALE, dy as f32 / SCALE);
            for (n, (row, at)) in self.rows.iter().zip(&self.tops).enumerate() {
                let (left, top, wide) = (left + ROUND + dx, top + at + dy, wide - 2.0 * ROUND);
                if self.at == Some(n) {
                    c.soft_rect_in(fp::bounds(left, top, wide, ROW), ROW / 2.0 * SCALE, crate::corner::KEY_CURVE, t.row);
                }
                let room = wide - 2.0 * IN - if row.on { SIGN + APART } else { 0.0 };
                f.label(c, WORD, &f.fit(WORD, &row.word, room), left + IN, top + (ROW - WORD.line) / 2.0, t.ink);
                if row.on {
                    check(c, left + wide - IN - SIGN, top + (ROW - SIGN) / 2.0, t.ink);
                }
            }
        }));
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
