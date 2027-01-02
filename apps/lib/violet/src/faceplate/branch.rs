//! A black liquid that branches (the canvas, versions 19 and 20: companion/mac/taste/os-store/v19/liquid19.js; what was measured and why it looks so:
//! docs/design/os-store/branching.md).
//!
//! Shapes on the glass, in points, whose outlines flow into each other: a body, branches that grow out of it with a wide root, a neck and a full head; heads
//! that reach for each other, join, and part again. All of it is one field of distances, joined by soft minimums, so no neck and no shoulder is ever drawn.
//!
//! ```ignore
//! let mut l = Liquid::new(Part::disc(180., 748., 34.), 70.);
//! let b = Branch { way: Way::new((200., 730.), (0.8, -0.6), (262., 590.), Some((0., -1.)), 0.46), grown: g, head: Head::round(64.), ..Default::default() }.part();
//! let at = b.at;            // where its head is: what stands in it is drawn there, over the black
//! l.add(b);
//! l.draw(cv, BLACK, 0, 0);
//! ```
//!
//! **What it costs.** Only where the outline is anything is worked out. The glass is looked at in cells of 16 device pixels: one the outline does not come near is all in it or
//! all out of it by one question to the field; one it crosses is asked at every fourth pixel, and a smooth curve through those says the rest. A stem with six leaves
//! asks some twenty thousand times where every pixel would ask a million, and each time only of what matters in that cell. A fan of four takes 1.6 ms on a Mac, about five times that on the Moto G
//! Play: draw it while something moves, in its own box, and not more often than 30 times a second where limbs are many; round shapes and boxes cost next to nothing.
use super::SCALE;
use crate::{Canvas, Color, Rect};

pub type At = (f32, f32);

fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}
/// From nothing to all of it, soft at both ends.
pub fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
/// The smaller of two, with a soft bend where they meet, `k` wide.
#[inline(always)]
fn smin(a: f32, b: f32, k: f32) -> f32 {
    let (low, apart) = if a < b { (a, b - a) } else { (b, a - b) };
    let h = k - apart;
    if h <= 0.0 { low } else { low - h * h * h / (6.0 * k * k) }
}

// ---------------------------------------------------------------- the shapes

/// How a corner bends: |x|^n + |y|^n = 1, as a table: how long (1, t) is on it.
type Bend = [f32; 130];
fn bends(n: f32) -> Bend {
    std::array::from_fn(|i| (1.0 + (i as f32 / 128.0).min(1.0).powf(n)).powf(1.0 / n))
}
/// The curve of the phone's own corners.
const GLASS: f32 = 2.64;
fn glass() -> &'static Bend {
    static BEND: std::sync::OnceLock<Bend> = std::sync::OnceLock::new();
    BEND.get_or_init(|| bends(GLASS))
}
#[inline(always)]
fn bent(a: f32, b: f32, table: &Bend) -> f32 {
    let (long, short) = if a > b { (a, b) } else { (b, a) };
    if short <= 0.0 {
        return long;
    }
    let t = short / long * 128.0;
    let i = (t as usize).min(128);
    long * (table[i] + (table[i + 1] - table[i]) * (t - i as f32))
}

/// An edge of the glass (360 by 800) something comes out of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Top,
    Foot,
    Left,
    Right,
}

#[derive(Clone, Debug)]
enum Form {
    /// A box with round corners, its middle at x, y; `a`, `b`: half of it less the corner; how that bends.
    Pill { x: f32, y: f32, a: f32, b: f32, r: f32, bend: Corner },
    Limb(Box<Limb>),
    Edge(Box<Edge>),
}
/// A corner: a quarter of a circle, the phone's own, or one on its way from the one to the other.
#[derive(Clone, Debug)]
enum Corner {
    Round,
    Glass,
    Own(std::rc::Rc<Bend>),
}
/// Which pieces of a limb can be the nearest one to any place of a cell, from the one up to the other; and that a shape is too far from it to matter.
type Those = (u8, u8);
const EVERY: Those = (0, PIECES as u8);
const FAR: Those = (1, 0);
impl Form {
    #[inline(always)]
    fn of(&self, x: f32, y: f32, some: Those) -> f32 {
        match self {
            Form::Pill { x: mx, y: my, a, b, r, bend } => {
                let (qx, qy) = ((x - mx).abs() - a, (y - my).abs() - b);
                if qx <= 0.0 || qy <= 0.0 {
                    return qx.max(qy) - r;
                }
                let far = match bend {
                    Corner::Round => (qx * qx + qy * qy).sqrt(),
                    Corner::Glass => bent(qx, qy, glass()),
                    Corner::Own(table) => bent(qx, qy, table),
                };
                far - r
            }
            Form::Limb(l) => l.of(x, y, some),
            Form::Edge(e) => e.of(x, y),
        }
    }
    /// What of it matters `half` round (x, y), where nothing farther than `reach` does.
    fn within(&self, x: f32, y: f32, half: f32, reach: f32) -> Those {
        match self {
            Form::Limb(l) => l.within(x, y, half, reach),
            _ if self.of(x, y, EVERY) - half > reach => FAR,
            _ => EVERY,
        }
    }
}

/// Everything beyond an edge of the glass, as far in as its table says, every other point along it.
#[derive(Clone, Debug)]
struct Edge {
    side: Side,
    /// (how far in, and how much of a depth is a distance there)
    deep: Vec<(f32, f32)>,
}
impl Edge {
    #[inline(always)]
    fn of(&self, x: f32, y: f32) -> f32 {
        let (along, far) = match self.side {
            Side::Top => (x, y),
            Side::Foot => (x, 800.0 - y),
            Side::Left => (y, x),
            Side::Right => (y, 360.0 - x),
        };
        let s = ((along + 24.0) / 2.0).clamp(0.0, self.deep.len() as f32 - 1.001);
        let i = s as usize;
        let ((a, la), (b, lb), k) = (self.deep[i], self.deep[i + 1], s - i as f32);
        (far - mix(a, b, k)) * mix(la, lb, k)
    }
}

/// A way from one point to another: a cubic, held by two points between them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way(pub [At; 4]);
impl Way {
    /// From a body at `from`, first in the direction `dir`, to `to`, which it comes to in the direction `lean` (if not said, straight). `bend`: how long both hold on (0.46).
    pub fn new(from: At, dir: At, to: At, lean: Option<At>, bend: f32) -> Way {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let long = (dx * dx + dy * dy).sqrt().max(0.001);
        let one = |v: At| {
            let l = (v.0 * v.0 + v.1 * v.1).sqrt();
            if l > 0.0 { (v.0 / l, v.1 / l) } else { v }
        };
        let (d, a) = (one(dir), lean.map_or((dx / long, dy / long), one));
        let (p, q) = (long * bend, long * bend * 0.87);
        Way([from, (from.0 + d.0 * p, from.1 + d.1 * p), (to.0 - a.0 * q, to.1 - a.1 * q), to])
    }
    pub fn at(&self, u: f32) -> At {
        let ([a, b, c, d], v) = (self.0, 1.0 - u);
        let (p, q, r, s) = (v * v * v, 3.0 * v * v * u, 3.0 * v * u * u, u * u * u);
        (p * a.0 + q * b.0 + r * c.0 + s * d.0, p * a.1 + q * b.1 + r * c.1 + s * d.1)
    }
    /// The first part of it, up to `g` (a little past its end, too): what has grown of it.
    pub fn first(&self, g: f32) -> Way {
        let l = |p: At, q: At| (mix(p.0, q.0, g), mix(p.1, q.1, g));
        let [a, b, c, d] = self.0;
        let (ab, bc, cd) = (l(a, b), l(b, c), l(c, d));
        let (abc, bcd) = (l(ab, bc), l(bc, cd));
        Way([a, ab, abc, l(abc, bcd)])
    }
}

/// So many pieces a limb is looked for on, and so many places its thickness is known at.
const PIECES: usize = 11;
const THICK: usize = 32;
/// A limb along a way, as thick at every place of it as it is told: the nearest point is looked for on eleven pieces, then on the curve itself, so nothing has corners.
#[derive(Clone, Debug)]
struct Limb {
    /// x and y as polynomials of u.
    x: [f32; 4],
    y: [f32; 4],
    from: f32,
    to: f32,
    pieces: [[f32; 7]; PIECES],
    thick: [f32; THICK + 2],
}
impl Limb {
    fn new(way: &Way, from: f32, to: f32, thick: impl Fn(f32) -> f32) -> (Limb, [f32; 4]) {
        let [a, b, c, d] = way.0;
        let by = |a: f32, b: f32, c: f32, d: f32| {
            let l = 3.0 * (b - a);
            let q = 3.0 * (c - b) - l;
            [d - a - l - q, q, l, a]
        };
        let (x, y) = (by(a.0, b.0, c.0, d.0), by(a.1, b.1, c.1, d.1));
        let mut l = Limb { x, y, from, to, pieces: [[0.0; 7]; PIECES], thick: std::array::from_fn(|i| thick(mix(from, to, (i.min(THICK)) as f32 / THICK as f32))) };
        let (mut most, mut bounds, mut last) = (0f32, [f32::MAX, f32::MAX, f32::MIN, f32::MIN], (0.0, 0.0, 0.0));
        for i in 0..=PIECES {
            let u = mix(from, to, i as f32 / PIECES as f32);
            let (px, py, r) = (l.on(&l.x, u), l.on(&l.y, u), l.r(u));
            if i > 0 {
                let (dx, dy) = (px - last.0, py - last.1);
                let long = dx * dx + dy * dy;
                l.pieces[i - 1] = [last.0, last.1, dx, dy, 1.0 / if long > 0.0 { long } else { 1e-6 }, last.2, r - last.2];
            }
            last = (px, py, r);
            most = most.max(r);
            bounds = [bounds[0].min(px), bounds[1].min(py), bounds[2].max(px), bounds[3].max(py)];
        }
        (l, [bounds[0] - most, bounds[1] - most, bounds[2] + most, bounds[3] + most])
    }
    #[inline(always)]
    fn on(&self, p: &[f32; 4], u: f32) -> f32 {
        ((p[0] * u + p[1]) * u + p[2]) * u + p[3]
    }
    #[inline(always)]
    fn r(&self, u: f32) -> f32 {
        let s = ((u - self.from) / (self.to - self.from).max(1e-6) * THICK as f32).clamp(0.0, THICK as f32);
        let i = (s as usize).min(THICK - 1);
        mix(self.thick[i], self.thick[i + 1], s - i as f32)
    }
    /// How far (x, y) is from piece `i`, less how thick that is; and where along it.
    #[inline(always)]
    fn piece(&self, i: usize, x: f32, y: f32) -> (f32, f32, f32) {
        let q = &self.pieces[i];
        let (ox, oy) = (x - q[0], y - q[1]);
        let t = ((ox * q[2] + oy * q[3]) * q[4]).clamp(0.0, 1.0);
        let (ex, ey) = (ox - q[2] * t, oy - q[3] * t);
        (ex * ex + ey * ey, q[5] + q[6] * t, t)
    }
    fn within(&self, x: f32, y: f32, half: f32, reach: f32) -> Those {
        let far: [f32; PIECES] = std::array::from_fn(|i| {
            let (d2, r, _) = self.piece(i, x, y);
            d2.sqrt() - r
        });
        let least = far.iter().fold(f32::MAX, |a, d| a.min(*d));
        if least - half > reach {
            return FAR;
        }
        // (two of them may change places within the cell, and a thicker one beside the nearest counts too)
        let may = |d: &f32| *d <= least + 2.0 * half + 2.0;
        let (a, b) = (far.iter().position(may).unwrap_or(0), far.iter().rposition(may).unwrap_or(PIECES - 1));
        (a as u8, b as u8 + 1)
    }
    fn of(&self, x: f32, y: f32, (first, last): Those) -> f32 {
        let (mut best, mut at) = (1e9f32, 0.0);
        for i in first as usize..last as usize {
            let (d2, r, t) = self.piece(i, x, y);
            // (the root of it only where it is nearer)
            let most = best + r;
            if most > 0.0 && d2 < most * most {
                (best, at) = (d2.sqrt() - r, i as f32 + t);
            }
        }
        if best > 24.0 {
            return best;
        }
        // from the nearest piece onto the curve itself (two steps), then a little along it to where the limb is thicker; at both ends it is round
        let far = |u: f32| {
            let (dx, dy) = (x - self.on(&self.x, u), y - self.on(&self.y, u));
            (dx * dx + dy * dy).sqrt()
        };
        let mut u = mix(self.from, self.to, at / PIECES as f32);
        let end = |p: At, r: f32| ((x - p.0) * (x - p.0) + (y - p.1) * (y - p.1)).sqrt() - r;
        let (a, z) = (&self.pieces[0], &self.pieces[PIECES - 1]);
        let mut found = far(u) - self.r(u);
        if first == 0 {
            found = found.min(end((a[0], a[1]), a[5]));
        }
        if last as usize == PIECES {
            found = found.min(end((z[0] + z[2], z[1] + z[3]), z[5] + z[6]));
        }
        let mut s2 = 1.0;
        for _ in 0..2 {
            let (ex, ey) = (x - self.on(&self.x, u), y - self.on(&self.y, u));
            let (vx, vy) = ((3.0 * self.x[0] * u + 2.0 * self.x[1]) * u + self.x[2], (3.0 * self.y[0] * u + 2.0 * self.y[1]) * u + self.y[2]);
            s2 = (vx * vx + vy * vy).max(1e-6);
            u = (u + (ex * vx + ey * vy) / s2).clamp(self.from, self.to);
        }
        let (d, long) = (far(u), s2.sqrt());
        let own = d - self.r(u);
        let slope = (self.r((u + 0.006).min(1.0)) - self.r((u - 0.006).max(0.0))) / (0.012 * long);
        if !(0.02..=0.92).contains(&slope.abs()) {
            return own.min(found);
        }
        let v = (u + slope * d / (1.0 - slope * slope).sqrt() / long).clamp(self.from, self.to);
        own.min(found).min(far(v) - self.r(v))
    }
}

fn round_all(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

/// One or several shapes that belong together, and how softly they run into the others.
#[derive(Clone, Debug)]
pub struct Part {
    forms: Vec<Form>,
    /// How softly its own shapes run into each other.
    soft: f32,
    bounds: [f32; 4],
    /// How softly it leaves the body, and how softly it meets another one away from that.
    pub near: f32,
    pub far: f32,
    /// What is left at the body of a branch that has parted.
    root: Option<(Form, f32)>,
    /// Where its head is, and how large (1: all of it).
    pub at: At,
    pub size: f32,
}
impl Part {
    fn one(form: Form, bounds: [f32; 4], at: At) -> Part {
        Part { forms: vec![form], soft: 0.0, bounds, near: 0.0, far: 0.0, root: None, at, size: 1.0 }
    }
    pub fn disc(x: f32, y: f32, r: f32) -> Part {
        Part::one(Form::Pill { x, y, a: 0.0, b: 0.0, r, bend: Corner::Round }, [x - r, y - r, x + r, y + r], (x, y))
    }
    /// A box with round corners, its middle at x, y. `as_glass`: its corners bend as the phone's own.
    pub fn pill(x: f32, y: f32, w: f32, h: f32, r: f32, as_glass: bool) -> Part {
        Self::boxed(x, y, w, h, r, if as_glass { Corner::Glass } else { Corner::Round })
    }
    /// The same with a corner that bends as `n` says: 2 a circle, 2.64 the phone's own. (For one that turns from the one into the other.)
    pub fn pill_bent(x: f32, y: f32, w: f32, h: f32, r: f32, n: f32) -> Part {
        Self::boxed(x, y, w, h, r, if n < 2.005 { Corner::Round } else if n > GLASS - 0.005 { Corner::Glass } else { Corner::Own(std::rc::Rc::new(bends(n))) })
    }
    fn boxed(x: f32, y: f32, w: f32, h: f32, r: f32, bend: Corner) -> Part {
        let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
        Part::one(Form::Pill { x, y, a: w / 2.0 - r, b: h / 2.0 - r, r, bend }, [x - w / 2.0, y - h / 2.0, x + w / 2.0, y + h / 2.0], (x, y))
    }
    /// All beyond an edge of the glass, `deep(s)` in at `s` along it.
    pub fn edge(side: Side, deep: impl Fn(f32) -> f32) -> Part {
        let long = if matches!(side, Side::Top | Side::Foot) { 360.0 } else { 800.0 };
        let table: Vec<(f32, f32)> = (0..=((long + 48.0) / 2.0) as usize)
            .map(|i| {
                let s = 2.0 * i as f32 - 24.0;
                let m = (deep(s + 1.5) - deep(s - 1.5)) / 3.0;
                (deep(s), 1.0 / (1.0 + m * m).sqrt())
            })
            .collect();
        let most = table.iter().fold(0f32, |a, d| a.max(d.0)) + 1.0;
        let bounds = match side {
            Side::Top => [-24.0, -24.0, 384.0, most],
            Side::Foot => [-24.0, 800.0 - most, 384.0, 824.0],
            Side::Left => [-24.0, -24.0, most, 824.0],
            Side::Right => [360.0 - most, -24.0, 384.0, 824.0],
        };
        Part::one(Form::Edge(Box::new(Edge { side, deep: table })), bounds, (180.0, 400.0))
    }
    /// A limb along a way from `from` to `to` of it (0 to 1), `thick(u)` half as wide as it is there.
    pub fn limb(way: &Way, from: f32, to: f32, thick: impl Fn(f32) -> f32) -> Part {
        let (l, bounds) = Limb::new(way, from, to, thick);
        Part::one(Form::Limb(Box::new(l)), bounds, way.at(to))
    }
    /// Several as one, `soft` between them.
    pub fn joined(soft: f32, all: impl IntoIterator<Item = Part>) -> Part {
        let mut all = all.into_iter();
        let mut one = all.next().expect("one at least");
        for p in all {
            one.bounds = round_all(one.bounds, p.bounds);
            one.forms.extend(p.forms);
        }
        one.soft = soft;
        one
    }
    /// It runs into the body over `near`, and into others away from that over `far`.
    pub fn runs(mut self, near: f32, far: f32) -> Part {
        (self.near, self.far) = (near, far);
        self
    }
    #[inline(always)]
    fn of(&self, x: f32, y: f32, some: &Pieces) -> f32 {
        let mut d = 1e9f32;
        for (i, f) in self.forms.iter().enumerate() {
            let some = some.0.get(i).copied().unwrap_or(EVERY);
            if some == FAR {
                continue;
            }
            let v = f.of(x, y, some);
            d = if self.soft > 0.0 { smin(d, v, self.soft) } else { d.min(v) };
        }
        d
    }
    /// What of it matters in a cell round (x, y) where the outline of everything is `d` away.
    fn within(&self, x: f32, y: f32, half: f32, reach: f32) -> Pieces {
        let mut out = Pieces::default();
        // (its own shapes run into each other: one that is that much farther than the nearest of them still bends it)
        let own = self.forms.iter().map(|f| f.of(x, y, EVERY)).fold(f32::MAX, f32::min);
        let all = own - half > reach + self.soft / 6.0;
        let limit = own + 2.0 * half + self.soft + 1.0;
        for (at, f) in out.0.iter_mut().zip(&self.forms) {
            *at = if all { FAR } else { f.within(x, y, half, limit) };
        }
        out.2 = !all && self.forms.iter().skip(out.0.len()).any(|f| f.within(x, y, half, limit) != FAR);
        if let Some((root, k)) = &self.root {
            out.1 = root.within(x, y, half, reach + k);
        }
        out
    }
}
/// What of a part matters in a cell: of each of its shapes, of what is left at its root,
/// and whether any form beyond the first three is within reach.
#[derive(Clone, Copy)]
struct Pieces([Those; 3], Those, bool);
impl Default for Pieces {
    fn default() -> Self {
        Pieces([EVERY; 3], EVERY, false)
    }
}

/// The head of a branch: how large it is, its corner, and whether that bends as the phone's own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Head {
    pub w: f32,
    pub h: f32,
    pub r: f32,
    pub as_glass: bool,
}
impl Head {
    pub fn round(d: f32) -> Head {
        Head { w: d, h: d, r: d / 2.0, as_glass: false }
    }
    pub fn pill(w: f32, h: f32) -> Head {
        Head { w, h, r: h / 2.0, as_glass: false }
    }
}

/// A branch along `way`, of which `grown` has grown, with its head at the end of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Branch {
    pub way: Way,
    pub grown: f32,
    /// Its head is held here, whatever its way says.
    pub held: Option<At>,
    pub head: Head,
    /// Where in the head its way ends, from the head's middle.
    pub port: At,
    /// How large the head is, 0 to 1.
    pub size: f32,
    /// Half its width where it is thinnest; how thick it leaves its body; how fast it gets thin there, and wide again at the head; how full it comes into that.
    pub neck: f32,
    pub foot: f32,
    pub root: f32,
    pub tail: f32,
    pub full: f32,
    /// 0 grown together, up to 0.35 the neck gets thin, up to 1 its two ends flow away from each other.
    pub cut: f32,
    /// How softly its root runs out over the body, how softly it meets others, and how softly its neck runs into its head.
    pub near: f32,
    pub far: f32,
    pub soft: f32,
}
impl Default for Branch {
    fn default() -> Self {
        Branch { way: Way([(0.0, 0.0); 4]), grown: 1.0, held: None, head: Head::round(64.0), port: (0.0, 0.0), size: 1.0, neck: 3.2, foot: 13.0, root: 2.6, tail: 3.2, full: 0.86, cut: 0.0, near: 36.0, far: 5.0, soft: 18.0 }
    }
}
impl Branch {
    pub fn part(&self) -> Part {
        let b = self;
        let way = b.way.first(b.grown);
        let end = way.0[3];
        let (x, y) = b.held.unwrap_or((end.0 - b.port.0 * b.size, end.1 - b.port.1 * b.size));
        let head = {
            let r = b.head.r.min(b.head.w / 2.0).min(b.head.h / 2.0);
            Part::pill(x, y, b.head.w * b.size, b.head.h * b.size, r * b.size, b.head.as_glass)
        };
        if b.cut >= 0.999 {
            return Part { far: b.far, size: b.size, ..head };
        }
        let (thin, gap) = ((b.cut / 0.35).min(1.0), smooth(0.35, 1.0, b.cut));
        let (cup, neck) = (b.head.w.min(b.head.h) / 2.0 * b.size * b.full, b.neck * (0.25 + b.size).min(1.0));
        // wide at both ends and thinnest between them, in one long bend, as liquid that is pulled; parting, it gets thin in its middle first. Thinner than 1.3 it is not there
        let thick = |u: f32| {
            let r = neck + (b.foot - neck) * (1.0 - u).max(0.0).powf(b.root) + (cup - neck) * u.max(0.0).powf(b.tail);
            let v = (u - 0.5) / 0.3;
            let t = if thin > 0.0 { r * (1.0 - thin * (-(v * v * v * v)).exp()) } else { r };
            if t < 1.3 { 6.0 * t - 6.5 } else { t }
        };
        let near = b.near * (b.size * 1.4).min(1.0);
        let done = |own: Part, left: Option<Part>| {
            let near = if left.is_some() || gap > 0.0 { 0.0 } else { near };
            let bounds = left.as_ref().map_or(own.bounds, |l| round_all(own.bounds, l.bounds));
            Part { bounds, near, far: b.far, root: left.map(|mut l| (l.forms.remove(0), b.near)), at: (x, y), size: b.size, ..own }
        };
        if gap <= 0.0 {
            let all = Part::joined(b.soft, [head, Part::limb(&way, 0.0, 1.0, thick)]);
            return done(all, None);
        }
        let (low, high) = (0.5 * (1.0 - gap), 0.5 + 0.5 * gap);
        // (its two ends get round as they part: at first they are as thin as the neck was, or it would be whole again for a moment)
        let least = mix(-3.0, 1.4 + 2.0 * gap, smooth(0.0, 0.2, gap));
        let end = |u: f32| thick(u).max(least);
        let own = if high < 0.97 { Part::joined(b.soft, [head, Part::limb(&way, high, 1.0, end)]) } else { head };
        done(own, (low > 0.03).then(|| Part::limb(&way, 0.0, low, end)))
    }
}

// ---------------------------------------------------------------- all of it

#[cfg(test)]
thread_local! { static ASKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

/// What everything grows out of, and what has grown out of it. Within `span` of the body roots are wide; farther away two of them only meet as softly as their `far` says.
#[derive(Clone, Debug)]
pub struct Liquid {
    body: Part,
    span: f32,
    parts: Vec<Part>,
    /// It is drawn so much larger on every side (points): half a point of a lighter grey under it is a fine line along its edge.
    pub grown: f32,
}

/// The side of a cell, and how far apart it is asked where the outline crosses it (device pixels).
pub const CELL: i32 = 16;
const FINE: i32 = 4;
const ASKED: usize = (CELL / FINE) as usize + 3;
/// So far from a cell's middle (points) nothing of the outline is in it: half its diagonal, and a little, since a field of joined shapes is not a distance everywhere.
const CLEAR: f32 = 6.7;
/// And so far from it the farthest place is that is asked for it.
const AROUND: f32 = 8.6;
/// Of how far it is to the outline, so much can be left out along a row without asking: nothing of it can be nearer.
const LEAP: f32 = 0.5 * SCALE / CELL as f32;

/// Something in this cell is finer than what was asked of it: the ridge of a neck a few pixels wide, a very small round. Then every pixel is asked.
fn fine(asked: &[[f32; ASKED]; ASKED]) -> bool {
    const BENDS: f32 = 2.4;
    let bends = |a: f32, b: f32, c: f32| b.abs() < 6.0 && (a - 2.0 * b + c).abs() > BENDS;
    (0..ASKED).any(|j| (1..ASKED - 1).any(|i| bends(asked[j][i - 1], asked[j][i], asked[j][i + 1]) || bends(asked[i - 1][j], asked[i][j], asked[i + 1][j])))
}

/// How much of a cell is in the liquid.
pub enum Cover<'a> {
    All,
    Some(&'a [u8; (CELL * CELL) as usize]),
}

impl Liquid {
    pub fn new(body: Part, span: f32) -> Liquid {
        Liquid { body, span, parts: Vec::new(), grown: 0.0 }
    }
    pub fn add(&mut self, part: Part) {
        self.parts.push(part);
    }
    /// How far a point is from the outline; under 0 it is inside.
    pub fn at(&self, x: f32, y: f32) -> f32 {
        self.at_all(x, y, |_| ()).1
    }
    /// The same: how far the body alone is, and all of it. `each`: how far each part is, if it matters there.
    #[inline(always)]
    fn at_all(&self, x: f32, y: f32, mut each: impl FnMut(f32)) -> (f32, f32) {
        #[cfg(test)]
        ASKS.with(|n| n.set(n.get() + 1));
        let b = self.body.of(x, y, &Pieces::default());
        let (mut d, near) = (b, smooth(4.0, self.span, b));
        for p in &self.parts {
            let v;
            (d, v) = Self::with(p, d, near, x, y, &Pieces::default());
            each(v);
        }
        (b, d)
    }
    /// What was `d` away, with one part more; and how far that is (`f32::MAX`: too far to matter).
    #[inline(always)]
    fn with(p: &Part, mut d: f32, near: f32, x: f32, y: f32, some: &Pieces) -> (f32, f32) {
        let k = mix(p.near, p.far, near);
        let q = &p.bounds;
        let away = (q[0] - x).max(x - q[2]).max(q[1] - y).max(y - q[3]);
        if away > d + k.max(p.root.as_ref().map_or(0.0, |r| r.1)) + 1.0 {
            return (d, f32::MAX);
        }
        let v = p.of(x, y, some);
        d = if k > 0.01 { smin(d, v, k) } else { d.min(v) };
        if let Some((root, k)) = &p.root {
            if some.1 != FAR {
                d = smin(d, root.of(x, y, some.1), k * (1.0 - near) + 1.0);
            }
        }
        (d, v)
    }
    /// The same for the places of one cell, of which is known what matters there.
    #[inline(always)]
    fn at_near(&self, x: f32, y: f32, own: &Pieces, some: &[(usize, Pieces)]) -> f32 {
        #[cfg(test)]
        ASKS.with(|n| n.set(n.get() + 1));
        let b = self.body.of(x, y, own);
        let (mut d, near) = (b, smooth(4.0, self.span, b));
        for (i, some) in some {
            (d, _) = Self::with(&self.parts[*i], d, near, x, y, some);
        }
        d
    }
    /// Outside of this there is nothing of it (points).
    pub fn bounds(&self) -> [f32; 4] {
        let all = self.parts.iter().fold(self.body.bounds, |a, p| round_all(a, p.bounds));
        // (where two run into each other they are more than both, by a sixth of how softly at the most; and where another runs into those, by as much again)
        let [one, other] = self.parts.iter().map(|p| p.near.max(p.far).max(p.soft)).fold([0f32; 2], |[a, b], k| if k > a { [k, a] } else { [a, b.max(k)] });
        let more = 1.0 + self.grown + (one + other).max(self.body.soft) / 6.0;
        [all[0] - more, all[1] - more, all[2] + more, all[3] + more]
    }

    /// Every cell of `within` (device pixels) that has something of it, row by row: its left and upper corner, and how much of it is black.
    pub fn cells(&self, within: Rect, mut put: impl FnMut(i32, i32, Cover)) {
        let b = self.bounds();
        let all = Rect::new((b[0] * SCALE).floor() as i32, (b[1] * SCALE).floor() as i32, (b[2] * SCALE).ceil() as i32, (b[3] * SCALE).ceil() as i32).intersect(within);
        if all.is_empty() {
            return;
        }
        // (a curve through four of what was asked, for the four pixels between two of them)
        const THROUGH: [[f32; 4]; 4] = {
            let mut out = [[0.0; 4]; 4];
            let mut i = 0;
            while i < 4 {
                let t = (i as f32 + 0.5) / 4.0;
                out[i] = [((2.0 - t) * t - 1.0) * t / 2.0, ((3.0 * t - 5.0) * t * t + 2.0) / 2.0, ((4.0 - 3.0 * t) * t + 1.0) * t / 2.0, (t - 1.0) * t * t / 2.0];
                i += 1;
            }
            out
        };
        const N: usize = CELL as usize;
        let mut mask = [0u8; N * N];
        let mut some: Vec<(usize, Pieces)> = Vec::with_capacity(self.parts.len());
        // (how far each part is from a cell's middle, and how near anything that comes after it brings the outline)
        let (mut far, mut after) = (Vec::<f32>::with_capacity(self.parts.len()), Vec::<f32>::with_capacity(self.parts.len() + 1));
        for cy in all.y0.div_euclid(CELL)..=(all.y1 - 1).div_euclid(CELL) {
            let (mut next, last) = (all.x0.div_euclid(CELL), (all.x1 - 1).div_euclid(CELL));
            while next <= last {
                let cx = next;
                next += 1;
                let (x0, y0) = (cx * CELL, cy * CELL);
                let half = (CELL / 2) as f32;
                let (mx, my) = ((x0 as f32 + half) / SCALE, (y0 as f32 + half) / SCALE);
                far.clear();
                let (body, d) = self.at_all(mx, my, |v| far.push(v));
                let d = d - self.grown;
                // (far out, and deep in it, so are those beside it)
                if d > CLEAR {
                    next += ((d - CLEAR) * LEAP) as i32;
                    continue;
                }
                if d < -CLEAR {
                    next = (next + ((-CLEAR - d) * LEAP) as i32).min(last + 1);
                    (cx..next).for_each(|c| put(c * CELL, y0, Cover::All));
                    continue;
                }
                // (what of it matters here: seldom more than two parts and three pieces of each. A part bends what there is before it, if it is near enough to that; and what comes after it may be so near that neither
                // matters any more. All of it together is nearer than each: measured from there, one was left out that still bent the edge)
                let near = smooth(4.0, self.span, body - AROUND);
                let soft = |p: &Part| mix(p.near, p.far, near) + 1.0;
                after.clear();
                after.resize(self.parts.len() + 1, f32::MAX);
                for (i, p) in self.parts.iter().enumerate().rev() {
                    after[i] = after[i + 1].min(far[i] + soft(p));
                }
                let own = self.body.within(mx, my, AROUND, after[0].max(d) + AROUND + self.span.max(1.0));
                some.clear();
                let mut before = body;
                for (i, p) in self.parts.iter().enumerate() {
                    let pieces = p.within(mx, my, AROUND, before.min(after[i + 1]) + AROUND + soft(p));
                    if pieces.0.iter().take(p.forms.len()).any(|s| *s != FAR) || pieces.2 || p.root.is_some() && pieces.1 != FAR {
                        some.push((i, pieces));
                    }
                    before = before.min(far[i]);
                }
                let mut asked = [[0f32; ASKED]; ASKED];
                let (mut least, mut most) = (f32::MAX, f32::MIN);
                for (j, row) in asked.iter_mut().enumerate() {
                    for (i, v) in row.iter_mut().enumerate() {
                        *v = SCALE * (self.at_near((x0 + (i as i32 - 1) * FINE) as f32 / SCALE, (y0 + (j as i32 - 1) * FINE) as f32 / SCALE, &own, &some) - self.grown);
                        (least, most) = (least.min(*v), most.max(*v));
                    }
                }
                if least > 1.0 {
                    continue;
                }
                if most < -1.0 {
                    put(x0, y0, Cover::All);
                    continue;
                }
                let mut field = [[0f32; N]; N];
                if fine(&asked) {
                    for (j, row) in field.iter_mut().enumerate() {
                        for (i, v) in row.iter_mut().enumerate() {
                            *v = SCALE * (self.at_near((x0 as f32 + i as f32 + 0.5) / SCALE, (y0 as f32 + j as f32 + 0.5) / SCALE, &own, &some) - self.grown);
                        }
                    }
                } else {
                    let mut across = [[0f32; N]; ASKED];
                    for (row, from) in across.iter_mut().zip(&asked) {
                        for (i, v) in row.iter_mut().enumerate() {
                            let (w, q) = (&THROUGH[i % 4], &from[i / 4..i / 4 + 4]);
                            *v = w[0] * q[0] + w[1] * q[1] + w[2] * q[2] + w[3] * q[3];
                        }
                    }
                    for (j, row) in field.iter_mut().enumerate() {
                        let (w, k) = (&THROUGH[j % 4], j / 4);
                        for (i, v) in row.iter_mut().enumerate() {
                            *v = w[0] * across[k][i] + w[1] * across[k + 1][i] + w[2] * across[k + 2][i] + w[3] * across[k + 3][i];
                        }
                    }
                }
                // (where shapes run into each other the field is flatter than a distance: by how much it says itself)
                for j in 0..N {
                    let (up, down) = (j.saturating_sub(1), (j + 1).min(N - 1));
                    for i in 0..N {
                        let v = field[j][i];
                        let (l, r) = (i.saturating_sub(1), (i + 1).min(N - 1));
                        let (gx, gy) = ((field[j][r] - field[j][l]) / (r - l) as f32, (field[down][i] - field[up][i]) / (down - up) as f32);
                        let g = (gx * gx + gy * gy).sqrt().max(0.35);
                        mask[j * N + i] = ((0.5 - v / g).clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                    }
                }
                put(x0, y0, Cover::Some(&mask));
            }
        }
    }

    /// Laid onto the canvas in one colour, moved by so many device pixels.
    pub fn draw(&self, cv: &mut Canvas, ink: Color, dx: i32, dy: i32) {
        let clip = cv.clip();
        self.cells(clip.offset(-dx, -dy), |x, y, cover| {
            let (x, y) = (x + dx, y + dy);
            match cover {
                Cover::All => cv.fill(Rect::new(x, y, x + CELL, y + CELL), ink),
                Cover::Some(mask) => {
                    for (j, row) in mask.chunks_exact(CELL as usize).enumerate() {
                        cv.blend_row(x, y + j as i32, row, ink);
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: Color = 0xFF00_0000;
    const WHITE: Color = 0xFFFF_FFFF;

    /// Her key at the foot, a fan of four, one of them parting, one lying near another.
    fn fan(cut: f32) -> Liquid {
        let mut l = Liquid::new(Part::disc(180.0, 748.0, 34.0), 70.0);
        for (i, (from, dir, to)) in [((162.2, 734.9), (-0.98, -0.19), (60.0, 660.0)), ((172.7, 727.2), (-0.48, -0.88), (137.0, 602.0)), ((187.3, 727.2), (0.48, -0.88), (223.0, 602.0)), ((197.8, 734.9), (0.98, -0.19), (300.0, 660.0))].into_iter().enumerate() {
            l.add(Branch { way: Way::new(from, dir, to, Some((0.05, -1.0)), 0.46), cut: if i == 2 { cut } else { 0.0 }, size: if i == 3 { 0.8 } else { 1.0 }, ..Branch::default() }.part());
        }
        l
    }

    /// The canvas draws the same (v19/liquid19.js; made with `node`, see the numbers' script in v20/hold.mjs).
    #[test]
    fn it_is_the_one_on_the_canvas() {
        for line in include_str!("branch.txt").lines().filter(|l| !l.starts_with('#')) {
            let v: Vec<f32> = line.split_whitespace().map(|n| n.parse().unwrap()).collect();
            let d = fan(v[0]).at(v[1], v[2]);
            // (near the outline it is the same; how a neck's two ends get round is the phone's own)
            assert!((d - v[3]).abs() < if v[3].abs() < 8.0 { 0.15 } else { 1.2 } || v[3] > 20.0 && d > 14.0, "cut {} at {} {}: {d} for {}", v[0], v[1], v[2], v[3]);
        }
    }

    /// What is drawn from every fourth pixel is what every pixel would say: nowhere an edge that steps, nowhere a cell that is missing.
    #[test]
    fn it_is_drawn_as_every_pixel_would_say() {
        for l in [fan(0.0), fan(0.3), fan(0.7), fan(1.0), Liquid::new(Part::edge(Side::Left, |y| 34.0 * (-((y - 400.0) / 60.0).powi(2)).exp()), 70.0), Liquid::new(Part::pill(120.0, 300.0, 166.0, 166.0, 36.8, true), 70.0)] {
            let mut cv = Canvas::new(720, 1600);
            cv.fill(cv.bounds(), WHITE);
            l.draw(&mut cv, BLACK, 0, 0);
            let (mut most, mut sum, mut n) = (0f32, 0f32, 0);
            for y in (0..1600).step_by(3) {
                for x in 0..720 {
                    let at = |x: f32, y: f32| 2.0 * l.at((x + 0.5) / 2.0, (y + 0.5) / 2.0);
                    let (px, py) = (x as f32, y as f32);
                    let d = at(px, py);
                    let is = 1.0 - (cv.get(x, y) & 255) as f32 / 255.0;
                    if d.abs() > 1.6 {
                        assert!(is == if d < 0.0 { 1.0 } else { 0.0 }, "{x} {y}: {is} at {d}");
                        continue;
                    }
                    let g = (((at(px + 1.0, py) - at(px - 1.0, py)) / 2.0).powi(2) + ((at(px, py + 1.0) - at(px, py - 1.0)) / 2.0).powi(2)).sqrt().max(0.35);
                    let off = (is - (0.5 - d / g).clamp(0.0, 1.0)).abs();
                    assert!(off < 0.3, "{x} {y}: {is} drawn, {d} away, as steep as {g}");
                    (most, sum, n) = (most.max(off), sum + off, n + 1);
                }
            }
            assert!(n > 100 && most < 0.3 && sum / (n as f32) < 0.03, "{n} pixels of the edge, {most} off at the most, {} on the whole", sum / n as f32);
        }
    }

    /// Several that run into each other over a long way: from one cell to the next the edge goes on as every pixel would say. (It stepped by a quarter of a pixel, where a part was taken for too far away to bend it.)
    #[test]
    fn the_edge_does_not_step_between_two_cells() {
        // (Violet's body at the thumb with its four in it, as it opens: apps/open/topedge/src/thumb.rs)
        for i in 0..=20 {
            let u = i as f32 / 20.0;
            let mut l = Liquid::new(Part::pill(180.0, 727.0, 60.0 + 96.0 * u, 56.0 + 50.0 * u, 28.0 + 25.0 * u, false), 1.0);
            for (x, y, r) in [(64.5, 682.9, 45.0), (139.5, 651.0, 41.4), (220.5, 651.0, 41.4), (295.5, 682.9, 45.0)] {
                l.add(Part::disc(180.0 + (x - 180.0) * u, 727.0 + (y - 727.0) * u, r * (0.5 + 0.5 * u)).runs(84.0, 84.0));
            }
            let mut cv = Canvas::new(720, 1600);
            cv.fill(cv.bounds(), WHITE);
            l.draw(&mut cv, BLACK, 0, 0);
            let is = |x: i32, y: i32| 1.0 - (cv.get(x, y) & 255) as f32 / 255.0;
            let want = |x: i32, y: i32| {
                let at = |x: f32, y: f32| 2.0 * l.at((x + 0.5) / 2.0, (y + 0.5) / 2.0);
                let (px, py) = (x as f32, y as f32);
                let g = (((at(px + 1.0, py) - at(px - 1.0, py)) / 2.0).powi(2) + ((at(px, py + 1.0) - at(px, py - 1.0)) / 2.0).powi(2)).sqrt().max(0.35);
                (0.5 - at(px, py) / g).clamp(0.0, 1.0)
            };
            for y in 1100..1590 {
                for x in (16..704).step_by(16) {
                    let (a, b) = (is(x - 1, y) - is(x, y), want(x - 1, y) - want(x, y));
                    assert!((a - b).abs() < 0.1, "{u}: between {} and {x} in row {y} it steps by {a}, not {b}", x - 1);
                }
            }
        }
    }

    /// A corner on its way from a circle to the glass's own is between them, and as large a one it is that one; and drawn larger it is larger on every side.
    #[test]
    fn a_corner_turns_from_one_into_the_other() {
        let of = |n: f32| Liquid::new(Part::pill_bent(180.0, 400.0, 200.0, 200.0, 60.0, n), 70.0);
        let at = |l: &Liquid| l.at(262.0, 482.0);
        let (round, between, own) = (at(&of(2.0)), at(&of(2.3)), at(&of(2.64)));
        assert!(round > between && between > own && (own - at(&Liquid::new(Part::pill(180.0, 400.0, 200.0, 200.0, 60.0, true), 70.0))).abs() < 1e-5);
        let mut l = of(2.0);
        let wide = |l: &Liquid| {
            let mut cv = Canvas::new(720, 1600);
            cv.fill(cv.bounds(), WHITE);
            l.draw(&mut cv, BLACK, 0, 0);
            (0..720).filter(|x| cv.get(*x, 800) == BLACK).count()
        };
        assert_eq!(wide(&l), 400);
        l.grown = 0.5;
        assert_eq!(wide(&l), 402);
    }

    /// A neck that parts gets thin, breaks once and is gone: there is never a piece of it between its two ends.
    #[test]
    fn a_neck_parts_in_one_place() {
        let mut parted = false;
        for i in 0..=100 {
            let l = fan(i as f32 / 100.0);
            let way = Way::new((187.3, 727.2), (0.48, -0.88), (223.0, 602.0), Some((0.05, -1.0)), 0.46);
            let inside: Vec<bool> = (0..=200).map(|n| way.at(n as f32 / 200.0)).map(|p| l.at(p.0, p.1) < 0.0).collect();
            let turns = inside.windows(2).filter(|w| w[0] != w[1]).count();
            assert!(turns == 0 || turns == 2, "cut {i}: it changes {turns} times along the way");
            assert!(!(parted && turns == 0), "cut {i}: it is whole again");
            parted |= turns == 2;
        }
        assert!(parted);
    }

    /// Moved, drawn in part, and in the light of a clip it is the same picture.
    #[test]
    fn it_can_be_moved_and_cut() {
        let l = fan(0.0);
        let draw = |clip: Rect, dx: i32, dy: i32| {
            let mut cv = Canvas::new(720, 1600);
            cv.fill(cv.bounds(), WHITE);
            cv.set_clip(clip);
            l.draw(&mut cv, BLACK, dx, dy);
            cv
        };
        let (all, part, moved) = (draw(Rect::new(0, 0, 720, 1600), 0, 0), draw(Rect::new(201, 1111, 433, 1477), 0, 0), draw(Rect::new(0, 0, 720, 1600), 7, -30));
        for y in 0..1500 {
            for x in 0..700 {
                assert_eq!(part.get(x, y), if (201..433).contains(&x) && (1111..1477).contains(&y) { all.get(x, y) } else { WHITE });
                assert!(y < 31 || x < 8 || moved.get(x, y - 30) == all.get(x - 7, y), "{x} {y}");
            }
        }
    }

    /// Not a test of anything but time: `cargo test --release -p violet branch_time -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn branch_time() {
        let mut cv = Canvas::new(720, 1600);
        let began = std::time::Instant::now();
        for i in 0..100 {
            fan(i as f32 / 100.0).draw(&mut cv, BLACK, 0, 0);
        }
        println!("a fan of four: {:.2} ms, {} questions", began.elapsed().as_secs_f64() * 10.0, ASKS.with(|n| n.get()) / 100);
        for (what, l) in [("a round key", Liquid::new(Part::disc(180.0, 748.0, 34.0), 70.0)), ("grown together", fan(0.0)), ("half parted", fan(0.5))] {
            ASKS.with(|n| n.set(0));
            let began = std::time::Instant::now();
            for _ in 0..100 {
                l.draw(&mut cv, BLACK, 0, 0);
            }
            println!("{what}: {:.2} ms, {} questions", began.elapsed().as_secs_f64() * 10.0, ASKS.with(|n| n.get()) / 100);
        }
    }
}
