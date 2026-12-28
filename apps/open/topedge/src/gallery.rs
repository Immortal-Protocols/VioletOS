//! What can be put into the control center, on a page of its own in the black that went over all of the glass (arrange.rs): one grid, four across, each a round key with its name under it, and the way back at the foot, where a thumb is.
//! (28 December 2026, the owner, of the four groups with a word over each: "we don't need the categories, they can be in the grid; then let's also make the text below them slightly smaller and more off-white than bright white".)
//!
//! It is drawn while the black goes down, a few of its keys with each picture: all of them in one were three frames left out on the Moto G Play. From then on it only gets its light, or loses it.
use crate::{
    arrange::{Arrange, BACK},
    controls::ALL,
    draw::{Hit, Tones, BLACK, T13, WHITE},
    panel::Plan,
    signs,
};
use violet::{
    faceplate::{self as fp, touch::Touch, Typography, SCALE},
    Canvas, Color, Rect,
};

const ROWS: f32 = 752.0;
/// With one picture so many of its pieces are drawn.
const AT_ONCE: usize = 2;
/// A name begins so far under its key's middle (8 under the key), and has so much room to each side. It is off-white, 76 of 100 (11.8 to 1 on the black): the signs are what one looks for.
const NAME: (f32, f32) = (36.0, 41.0);
pub const QUIET: Color = 0xFFC2_C2C2;

#[derive(Clone, Copy, PartialEq)]
enum Piece {
    Key(usize, (f32, f32)),
    Back,
}
impl Piece {
    fn area(&self) -> Rect {
        match *self {
            Piece::Key(_, (x, y)) => fp::bounds(x - NAME.1, y - 30.0, 2.0 * NAME.1, 86.0),
            Piece::Back => fp::bounds(BACK.0 - BACK.2 - 2.0, BACK.1 - BACK.2 - 2.0, 2.0 * BACK.2 + 4.0, 2.0 * BACK.2 + 4.0),
        }
    }
    fn hit(&self) -> Hit {
        match *self {
            Piece::Key(what, _) => Hit::Offer(what),
            Piece::Back => Hit::Back,
        }
    }
}

pub struct Shelf {
    cv: Canvas,
    pieces: Vec<Piece>,
    done: usize,
    /// Of which arrangement these are what is left.
    of: String,
    /// What was under a finger in the picture before this one.
    held: Vec<Hit>,
    much: u32,
}
impl Shelf {
    pub fn new(a: &Arrange, plan: &Plan) -> Shelf {
        let mut cv = Canvas::new(720, (ROWS * SCALE) as usize);
        cv.fill(cv.bounds(), BLACK);
        let pieces: Vec<Piece> = a.offers(plan).into_iter().map(|o| Piece::Key(o.what, o.at)).chain([Piece::Back]).collect();
        Shelf { cv, pieces, done: 0, of: a.layout.write(), held: Vec::new(), much: 0 }
    }
    pub fn is_of(&self, a: &Arrange) -> bool {
        self.of == a.layout.write()
    }
    /// All of it is drawn.
    pub fn is_whole(&self) -> bool {
        self.done == self.pieces.len()
    }
    /// One picture on: what of the glass is another by that.
    pub fn draw(&mut self, f: &Typography, t: &Tones, a: &Arrange, touch: &Touch<Hit>) -> Rect {
        let upto = (self.done + AT_ONCE).min(self.pieces.len());
        for n in self.done..upto {
            self.piece(f, t, touch, self.pieces[n]);
        }
        self.done = upto;
        let held: Vec<Hit> = touch.alive().copied().collect();
        let mut out = Rect::new(0, 0, 0, 0);
        for n in 0..self.done {
            let p = self.pieces[n];
            if held.contains(&p.hit()) || self.held.contains(&p.hit()) {
                self.piece(f, t, touch, p);
                out = out.union(p.area());
            }
        }
        self.held = held;
        let much = (256.0 * a.seen.value.clamp(0.0, 1.0)).round() as u32;
        if std::mem::replace(&mut self.much, much) != much { self.at() } else { out }
    }
    fn piece(&mut self, f: &Typography, t: &Tones, touch: &Touch<Hit>, p: Piece) {
        let cv = &mut self.cv;
        cv.fill(p.area().intersect(cv.bounds()), BLACK);
        let k = touch.of(&p.hit());
        let key = |cv: &mut Canvas, (x, y, r): (f32, f32, f32), sign: &str, (side, weight): (f32, f32), full: f32| {
            let side = side * k.scale(2.0 * r, 2.0 * r);
            let (x, y, r) = k.circle(x, y, r);
            cv.circle(x * SCALE, y * SCALE, r * SCALE, violet::mix(t.key, t.key_down, k.tone));
            signs::draw(cv, sign, x - side / 2.0, y - side / 2.0, side, weight, WHITE, full);
        };
        match p {
            Piece::Key(what, (x, y)) => {
                let c = &ALL[what];
                key(cv, (x, y, 28.0), c.sign, (26.0, 1.9), if c.is_line() && c.sign == "sun" { 1.0 } else { 0.0 });
                f.label_mid(cv, T13, c.title, x - NAME.1, x + NAME.1, y + NAME.0, QUIET);
            }
            Piece::Back => key(cv, BACK, "cross", (24.0, 1.9), 0.0),
        }
    }
    /// Where anything of it is on the glass (device pixels).
    pub fn at(&self) -> Rect {
        self.pieces.iter().fold(Rect::new(0, 0, 0, 0), |all, p| if all.is_empty() { p.area() } else { all.union(p.area()) })
    }
    fn whole_under(&self, under: &[Color]) -> bool {
        under.iter().fold(u32::MAX, |all, c| all & c) >> 24 == 255 && under.iter().fold(0, |any, c| any | c) & 0x00ff_ffff == 0
    }
    /// It lies on the black, where all of a pixel is that.
    pub fn lay(&self, out: &mut [Color], r: Rect) {
        if self.much == 0 {
            return;
        }
        // (nothing is asked of what is black between them)
        for r in self.pieces.iter().map(|p| p.area().intersect(r).intersect(self.cv.bounds())).filter(|r| !r.is_empty()) {
            for y in r.y0 as usize..r.y1 as usize {
                let row = y * 720 + r.x0 as usize..y * 720 + r.x1 as usize;
                let (to, from) = (&mut out[row.clone()], &self.cv.px[row]);
                if self.whole_under(to) {
                    // (black under all of it, which is so but for a picture or two)
                    if self.much == 256 {
                        to.copy_from_slice(from);
                    } else {
                        to.iter_mut().zip(from).for_each(|(d, &s)| *d = BLACK | (s & 0x00ff_00ff) * self.much >> 8 & 0x00ff_00ff | (s & 0x0000_ff00) * self.much >> 8 & 0x0000_ff00);
                    }
                    continue;
                }
                for (d, &s) in to.iter_mut().zip(from).filter(|(d, s)| **s != BLACK && **d >> 24 == 255) {
                    *d = if self.much == 256 { s } else { violet::canvas::mix_w(BLACK, s, self.much) };
                }
            }
        }
    }
}
