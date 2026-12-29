//! What can be put into the control center, on a page of its own in the black that went over all of the glass (arrange.rs): by groups, four across, each a round key with its name under it, and the way back at the foot, where a thumb is.
//!
//! It is drawn while the black goes down, a few of its keys with each picture: all of them in one were three frames left out on the Moto G Play. From then on it only gets its light, or loses it.
use crate::{
    arrange::{Arrange, BACK},
    controls::ALL,
    draw::{Hit, Tones, BLACK, T14, WHITE},
    panel::Plan,
    signs,
};
use violet::{
    faceplate::{self as fp, dark, touch::Touch, Typography, SCALE},
    Canvas, Color, Rect,
};

const ROWS: f32 = 752.0;
/// With one picture so many of its pieces are drawn.
const AT_ONCE: usize = 2;
/// A name begins so far under its key's middle, and has so much room to each side.
const NAME: (f32, f32) = (34.0, 41.0);

#[derive(Clone, Copy, PartialEq)]
enum Piece {
    Group(&'static str, f32),
    Key(usize, (f32, f32)),
    Back,
}
impl Piece {
    fn area(&self) -> Rect {
        match *self {
            Piece::Group(_, y) => fp::bounds(20.0, y - 2.0, 320.0, 24.0),
            Piece::Key(_, (x, y)) => fp::bounds(x - NAME.1, y - 30.0, 2.0 * NAME.1, 86.0),
            Piece::Back => fp::bounds(BACK.0 - BACK.2 - 2.0, BACK.1 - BACK.2 - 2.0, 2.0 * BACK.2 + 4.0, 2.0 * BACK.2 + 4.0),
        }
    }
    fn hit(&self) -> Option<Hit> {
        match *self {
            Piece::Group(..) => None,
            Piece::Key(what, _) => Some(Hit::Offer(what)),
            Piece::Back => Some(Hit::Back),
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
        let mut pieces = Vec::new();
        for (name, y, keys) in a.offers(plan) {
            pieces.push(Piece::Group(name, y));
            pieces.extend(keys.into_iter().map(|o| Piece::Key(o.what, o.at)));
        }
        pieces.push(Piece::Back);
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
            if p.hit().is_some_and(|h| held.contains(&h) || self.held.contains(&h)) {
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
        let k = p.hit().map(|h| touch.of(&h)).unwrap_or_default();
        let key = |cv: &mut Canvas, (x, y, r): (f32, f32, f32), sign: &str, (side, weight): (f32, f32), full: f32| {
            let side = side * k.scale(2.0 * r, 2.0 * r);
            let (x, y, r) = k.circle(x, y, r);
            cv.circle(x * SCALE, y * SCALE, r * SCALE, violet::mix(t.key, t.key_down, k.tone));
            signs::draw(cv, sign, x - side / 2.0, y - side / 2.0, side, weight, WHITE, full);
        };
        match p {
            Piece::Group(name, y) => f.label(cv, T14, name, 26.0, y, t.soft),
            Piece::Key(what, (x, y)) => {
                let c = &ALL[what];
                key(cv, (x, y, 28.0), c.sign, (26.0, 1.9), if c.is_line() && c.sign == "sun" { 1.0 } else { 0.0 });
                f.label_mid(cv, T14, c.title, x - NAME.1, x + NAME.1, y + NAME.0, dark::WORDS);
            }
            Piece::Back => key(cv, BACK, "cross", (24.0, 1.9), 0.0),
        }
    }
    /// Where it is on the glass (device pixels).
    pub fn at(&self) -> Rect {
        self.cv.bounds()
    }
    /// It lies on the black, where all of a pixel is that.
    pub fn lay(&self, out: &mut [Color], r: Rect) {
        let r = r.intersect(self.at());
        if self.much == 0 || r.is_empty() {
            return;
        }
        for y in r.y0 as usize..r.y1 as usize {
            let from = &self.cv.px[y * 720 + r.x0 as usize..y * 720 + r.x1 as usize];
            let to = &mut out[y * 720 + r.x0 as usize..y * 720 + r.x1 as usize];
            for (d, &s) in to.iter_mut().zip(from).filter(|(d, s)| **s != BLACK && **d >> 24 == 255) {
                *d = if self.much == 256 { s } else { violet::canvas::mix_w(BLACK, s, self.much) };
            }
        }
    }
}
