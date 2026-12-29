//! The system's question: a card that comes out of the island and goes back into it (28 December, the owner: "I want this pop up to come from the
//! top dynamic island and not from the bottom"). Who may ask, when a key counts and who hears the answer is trusted.rs and server.rs; here is only
//! how it looks. Display draws it itself, so it has its own of everything: the phone's other cards are the top edge's (apps/open/topedge).
//!
//! **One body.** The black round the camera gets as large as the card: its width, its depth and its corners by one number (`Way`), and it hangs from
//! the glass's edge all the way, as every card there does (topedge/src/liquid.rs: the same field of distances, the same rest and the same card).
//!
//! **What is written goes with it** (as in apps/lib/violet/src/faceplate/pours.rs, whose measures these are): about the middle of the room under the
//! camera, as much smaller as that room is, pale and out of focus at first. No edge uncovers it, none of it goes behind the camera, and nothing
//! has a way of its own. There is no room here for a picture of it: each letter is drawn at its place on the way, out of the type itself. Where
//! the card rests it is drawn as it is.
use super::prompt_type::{self, Face};
use super::things::{things, Stands, Things};
use super::status_band::{self, mix};
use super::{expf, lnf, sqrtf, trusted, Hardware, Pen, W};

pub const BLACK: u32 = 0xff00_0000;
pub const WHITE: u32 = 0xffff_ffff;
/// The second line, and the key that does not allow (apps/lib/violet/src/faceplate/dark.rs).
pub const SECOND: u32 = 0xff9a_9a9a;
pub const GREY: u32 = 0xff23_2323;

// ---- how far it is

/// It opens on a spring that passes its place by a fiftieth, once, and shuts on one that does not: how quick each is and how much it brakes. (Two poles that swing, or do not, and a third beside them, so that it sets off softly:
/// apps/lib/violet/src/faceplate/spring.rs `goes`, its 0.36 s and 0.30 s.)
const OPENS: (f32, f32) = (core::f32::consts::TAU / 0.36 * 1.28, 0.66);
const SHUTS: (f32, f32) = (core::f32::consts::TAU / 0.30 * 1.368, 1.0);
/// All of the glass.
const COVERS: (f32, f32) = (core::f32::consts::TAU / 0.36 * 1.368, 1.0);
/// What is written leaves sooner than it came: in this time (s) it turns from the one into the other.
const TURNS: f32 = 0.12;

/// How far it is on its way: 0 the black round the camera, 1 the card.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way {
    pub at: f32,
    speed: f32,
    push: f32,
    /// 0: what is written comes; 1: it leaves.
    leaves: f32,
}
impl Way {
    pub const SHUT: Way = Way { at: 0.0, speed: 0.0, push: 0.0, leaves: 0.0 };
    pub const OPEN: Way = Way { at: 1.0, ..Way::SHUT };

    /// So many seconds on, to the card (`open`) or back, from wherever it is and as fast as it goes there. True: it is where it goes to.
    /// `swings`: a card may pass its place by a hair, a page that is all of the glass does not.
    pub fn step(&mut self, dt: f32, open: bool, swings: bool) -> bool {
        let ((w, brakes), to) = match (open, swings) { (true, true) => (OPENS, 1.0), (true, false) => (COVERS, 1.0), _ => (SHUTS, 0.0) };
        let turn = dt / TURNS;
        self.leaves = (self.leaves + if open { -turn } else { turn }).clamp(0.0, 1.0);
        let mut left = dt;
        while left > 0.0 {
            let h = left.min(0.0005);
            let more = -(w + 2.0 * brakes * w) * self.push - (1.0 + 2.0 * brakes) * w * w * self.speed - w * w * w * (self.at - to);
            self.push += more * h;
            self.speed += self.push * h;
            self.at += self.speed * h;
            left -= h;
        }
        // (what is left is less than half a pixel of the deepest card)
        let there = near(self.at - to, 0.002) && near(self.speed, 0.06);
        if there {
            *self = if open { Way::OPEN } else { Way::SHUT };
        }
        there
    }
    /// How much of the shade lies on the page.
    pub fn shade(&self) -> f32 {
        self.at.clamp(0.0, 1.0)
    }
    /// How much there still is of the time and the signs, which the black comes over.
    pub fn band(&self) -> f32 {
        1.0 - smooth(0.02, 0.30, self.at)
    }
    /// How much of what is written is seen, and how far out of focus that is (0 to 1).
    pub fn clear(&self) -> (f32, f32) {
        let both = |comes: (f32, f32), goes: (f32, f32)| smooth(comes.0, comes.1, self.at) * (1.0 - self.leaves) + smooth(goes.0, goes.1, self.at) * self.leaves;
        (both((0.20, 0.76), (0.38, 0.97)), 1.0 - both((0.28, 0.82), (0.44, 1.0)))
    }
}
fn near(v: f32, by: f32) -> bool {
    v > -by && v < by
}
fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
fn part(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

// ---- its black

/// The black round the camera: half as wide as this, so deep, and how wide it runs out into the glass's edge (device px, as everything here;
/// topedge/src/liquid.rs `REST`). While somebody sees the screen it is wider by a point beside the camera (`SEEN`).
const REST: (f32, f32, f32) = (28.4, 72.0, 44.0);
const SEEN: f32 = 53.0;
/// The card: half its width, its corner as the curve has it, and how wide it runs out (topedge/src/card.rs `CARD`).
const CARD: (f32, f32, f32) = (304.0, 96.37, 68.0);
/// Black that is all of the glass, its corners out of sight: half its width and its depth (topedge/src/isle.rs `BEYOND`, `DEEPEST`).
const ALL: (f32, f32) = (480.0, 1760.0);
/// The glass's own corner (liquid.rs `GLASS`).
const GLASS: f32 = 98.9;
const GLASS_BEND: f32 = 2.64;
/// The black is this far above the glass's edge, so that it has no upper end.
const ABOVE: f32 = 240.0;

#[derive(Clone, Copy, PartialEq)]
pub struct Body {
    /// Half its width, how deep it is, its corner, on which curve, and how wide it runs out into the edge.
    w: f32,
    pub h: f32,
    r: f32,
    bend: f32,
    runs: f32,
}
impl Body {
    /// `k` of the way to a card that is `deep`; `seen`: how much of the room for the point there is where it comes from.
    pub fn new(k: f32, deep: f32, seen: f32) -> Body {
        let (w, h) = (part(part(REST.0, SEEN, seen), CARD.0, k), part(REST.1, deep, k));
        // (as round as it can be, until it is a card)
        let r = part(w.min(h / 2.0), CARD.1, smooth(0.16, 0.70, k)).min(w);
        Body { w, h, r, bend: 2.05 + 0.65 * ((w - 36.0) / 140.0).clamp(0.0, 1.0), runs: part(REST.2, CARD.2, smooth(0.0, 0.4, k)) }
    }
    #[cfg(test)]
    pub fn half(&self) -> f32 {
        self.w
    }
    /// The same on its way to all of the glass and over it, `k` of that.
    pub fn over_all(&self, k: f32) -> Body {
        let k = k.clamp(0.0, 1.0);
        let r = part(self.r, CARD.1, smooth(0.0, 0.5, k));
        // (it gets wide first: the glass is more than twice as high, and in the same measure it was a long finger at both ends of its way)
        let w = part(self.w, ALL.0, k * (1.7 - 0.7 * k));
        Body { w, h: part(self.h, ALL.1, k), r: r.min(w), bend: 2.05 + 0.65 * ((w - 36.0) / 140.0).clamp(0.0, 1.0), runs: part(self.runs, CARD.2, smooth(0.0, 0.4, k)) }
    }
    /// How far a place is outside it: `x` from the middle of the glass, `y` from its edge.
    fn away(&self, x: f32, y: f32) -> f32 {
        self.away_by(x, y, |a, b| length(a, b, self.bend), |a, b| length(a, b, GLASS_BEND))
    }
    fn away_by(&self, x: f32, y: f32, own: impl Fn(f32, f32) -> f32, glass: impl Fn(f32, f32) -> f32) -> f32 {
        let r = self.r;
        let (qx, qy) = (x - self.w + r, y - self.h + r);
        let body = if qx > 0.0 && qy > 0.0 { own(qx, qy) - r } else { qx.max(qy).max(-y - ABOVE) - r };
        let round = GLASS - (W as f32 / 2.0 - x);
        let edge = if round > 0.0 {
            // (the glass is round there, and what is near flows into that round: it leaves it softly, and the glass's side under it, too)
            let (far, down) = ((body - self.runs).max(0.0), (y - GLASS).max(0.0));
            y.min(GLASS - glass(round, (GLASS - y).max(0.0)) + 0.3 * far * far / (far + 24.0) + down * down / (down + 120.0))
        } else {
            y
        };
        // (the two are one liquid)
        let (low, apart) = if body < edge { (body, edge - body) } else { (edge, body - edge) };
        let h = ((self.runs - apart) / self.runs).max(0.0);
        low - h * h * h * self.runs / 6.0
    }
    /// The two curves of it as tables, for a picture.
    pub fn curves(&self) -> (Curve, Curve) {
        (Curve::new(self.bend), Curve::new(GLASS_BEND))
    }
    /// The rows in which its sides are straight, and nothing runs into them any more.
    pub fn flat(&self) -> core::ops::Range<u32> {
        // (beside a body as wide as the glass there is nothing; else the glass's side lets go of it by there: `down` over its 120)
        let from = if self.w >= W as f32 / 2.0 + 2.0 { self.runs + 2.0 } else { GLASS + 160.0 };
        from as u32 + 1..((self.h - self.r - 2.0).max(0.0) as u32)
    }
    /// Row `y` of it as `row` has it, from the middle to one side: how many columns are whole, and how many there is anything of; and how much each is covered, of 255.
    pub fn across(&self, y: u32, own: &Curve, glass: &Curve, cover: &mut [u8; W as usize / 2]) -> (u16, u16) {
        let half = W / 2;
        let away = |x: f32, y: f32| self.away_by(x, y, |a, b| own.length(a, b), |a, b| glass.length(a, b));
        let (mut x, mut whole, mut black) = (0, None, 0);
        while x < half {
            let d = away(x as f32 + 0.5, y as f32 + 0.5);
            let far = if d < 0.0 { -d } else { d };
            let n = (((far - 0.5) * 0.8) as u32).clamp(1, half - x);
            let much = if d <= -0.5 {
                255
            } else if d < 0.5 {
                let (gx, gy) = (away(x as f32 + 1.5, y as f32 + 0.5) - d, away(x as f32 + 0.5, y as f32 + 1.5) - d);
                ((0.5 - d / sqrtf(gx * gx + gy * gy).clamp(0.35, 1.0)).clamp(0.0, 1.0) * 255.0) as u8
            } else {
                0
            };
            cover[x as usize..(x + n) as usize].fill(much);
            if much > 0 {
                black = x + n;
            }
            if much < 255 && whole.is_none() {
                whole = Some(x);
            }
            x += n;
        }
        (whole.unwrap_or(half) as u16, black as u16)
    }
    /// Row `y` of it.
    pub fn row<B: Hardware>(&self, p: &mut Pen<B>, y: u32) {
        let half = W / 2;
        let mut x = 0;
        // (from the middle out: as far as it says the outline is away nothing changes)
        while x < half {
            let d = self.away(x as f32 + 0.5, y as f32 + 0.5);
            let far = if d < 0.0 { -d } else { d };
            let n = (((far - 0.5) * 0.8) as u32).clamp(1, half - x);
            if d <= -0.5 {
                p.rect(half + x, y, n, 1, BLACK);
                p.rect(half - x - n, y, n, 1, BLACK);
            } else if d < 0.5 {
                // (where the two meet the field is flatter than a distance is: by its slope the rim is as sharp there)
                let (gx, gy) = (self.away(x as f32 + 1.5, y as f32 + 0.5) - d, self.away(x as f32 + 0.5, y as f32 + 1.5) - d);
                let much = 0.5 - d / sqrtf(gx * gx + gy * gy).clamp(0.35, 1.0);
                for at in [half + x, half - 1 - x] {
                    if let Some(px) = p.px(at as i32, y as i32) {
                        *px = mix(*px, BLACK, much);
                    }
                }
            }
            x += n;
        }
    }
}
/// The curve |x|^n + |y|^n = 1 as a table: how long (1, t) is on it, for t from 0 to 1. (A row asks at many places, and two powers at each were most of what the black cost. Between two of the table's the largest corner is a hundredth of a pixel off.)
pub struct Curve([f32; Curve::STEPS + 2]);
impl Curve {
    const STEPS: usize = 64;
    fn new(n: f32) -> Curve {
        let mut t = [1.0; Curve::STEPS + 2];
        for (i, v) in t.iter_mut().enumerate() {
            *v = length(1.0, (i as f32 / Self::STEPS as f32).min(1.0), n);
        }
        Curve(t)
    }
    fn length(&self, a: f32, b: f32) -> f32 {
        let (long, short) = if a > b { (a, b) } else { (b, a) };
        if short <= 0.0 || long <= 0.0 {
            return long.max(0.0);
        }
        let t = short / long * Self::STEPS as f32;
        let i = (t as usize).min(Self::STEPS);
        long * (self.0[i] + (self.0[i + 1] - self.0[i]) * (t - i as f32))
    }
}
/// How long (a, b) is on the curve |x|^n + |y|^n = 1; both over 0.
fn length(a: f32, b: f32, n: f32) -> f32 {
    let (long, short) = if a > b { (a, b) } else { (b, a) };
    if short <= 0.0 || long <= 0.0 {
        return long.max(0.0);
    }
    long * expf(lnf(1.0 + expf(n * lnf(short / long))) / n)
}

// ---- what is written, on its way

/// What stands at a place of the card stands here while that is on its way.
#[derive(Clone, Copy)]
pub struct Carried {
    /// The middle of the room under the camera, open and now, and how large it is now.
    open: (f32, f32),
    now: (f32, f32),
    pub size: f32,
    /// How far out of focus (device px each way).
    pub soft: f32,
}
/// The room under the camera begins here: nothing that is written goes behind that (the band, trusted.rs `BAND_H`, and a little).
const HEAD: f32 = 76.0;
/// In a round body what is written is so much smaller than in the card.
const INSIDE: f32 = 0.15;
const SOFT: f32 = 3.0;
impl Carried {
    pub const SOFTEST: f32 = SOFT;
    fn new(body: &Body, deep: f32, soft: f32) -> Carried {
        let round = |w: f32, h: f32, r: f32| r / w.min(h / 2.0);
        let (now, all) = (round(body.w, body.h, body.r), round(CARD.0, deep, CARD.1));
        let rounder = ((now - all) / (1.0 - all).max(0.05)).clamp(0.0, 1.0);
        let size = (body.w / CARD.0).min((body.h - HEAD) / (deep - HEAD)).max(0.01) * (1.0 - INSIDE * rounder);
        let m = W as f32 / 2.0;
        Carried { open: (m, (HEAD + deep) / 2.0), now: (m, (HEAD + body.h) / 2.0), size, soft: SOFT * soft }
    }
    pub fn to(&self, x: f32, y: f32) -> (f32, f32) {
        (self.now.0 + (x - self.open.0) * self.size, self.now.1 + (y - self.open.1) * self.size)
    }
}

/// All of the glass on its way, `k` of that: it grows out of the camera's foot.
pub fn sheet(k: f32, soft: f32) -> Carried {
    let (m, foot) = (W as f32 / 2.0, (HEAD + 1600.0) / 2.0);
    let size = k.clamp(0.01, 1.0);
    Carried { open: (m, foot), now: (m, HEAD + (foot - HEAD) * size), size, soft: SOFT * soft }
}

// ---- the card

/// The type: the question 17/22, why 14/20, the keys 15/20, a pairing's figures 50/52 (prompt_type.rs). Inter as the phone has it is wider than what the measures were taken from.
pub const QUESTION: Face = prompt_type::face(0).narrow(973);
pub const WHY: Face = prompt_type::face(1).narrow(983);
pub const KEY: Face = prompt_type::face(2).narrow(980);
const FIGURES: Face = prompt_type::face(3).track(32);
/// What is asked, why, and its two answers: the one that allows, the one that does not.
pub struct Asked<'a> {
    pub line: [u8; 96],
    pub n: usize,
    pub why: &'a [u8],
    pub picture: Option<usize>,
    pub code: Option<&'a [u8]>,
    pub keys: [&'a [u8]; 2],
}
/// How wide words may be, where the first thing stands, and how far things are apart: as in every card there that asks (topedge/src/card.rs `asked`).
const WORDS: u32 = 496;
const TOP: u32 = 104;
const PICTURE: u32 = 128;

/// One picture of it.
pub struct Card<'a> {
    asked: &'a Asked<'a>,
    lines: ([(usize, usize); 4], usize),
    whys: ([(usize, usize); 4], usize),
    ask_y: u32,
    why_y: u32,
    code_y: u32,
    /// Where its two keys begin.
    pub keys_y: u32,
    pub body: Body,
    carried: Option<Carried>,
    seen: f32,
}
impl<'a> Card<'a> {
    pub fn new(asked: &'a Asked<'a>, way: &Way, seen: f32) -> Card<'a> {
        let lines = QUESTION.balanced(&asked.line[..asked.n], WORDS);
        let whys = WHY.balanced(asked.why, WORDS);
        let ask_y = TOP + if asked.picture.is_some() { PICTURE + 20 } else { 0 };
        let why_y = ask_y + lines.1 as u32 * QUESTION.line + 4;
        // (what is written ends so far over the keys, whatever it is: figures are that much larger than their ink)
        let whys_end = why_y + whys.1 as u32 * WHY.line;
        let (code_y, keys_y) = match asked.code {
            Some(code) if code.len() == 6 => (whys_end + 20, whys_end + 20 + FIGURES.line + 28),
            Some(_) => (whys_end + 24, whys_end + 24 + QUESTION.line + 36),
            None => (whys_end, whys_end + 36),
        };
        let deep = (keys_y + trusted::STUDIO_KEY + trusted::STUDIO_IN) as f32;
        let body = Body::new(way.at, deep, seen);
        let (seen, soft) = way.clear();
        let carried = (*way != Way::OPEN).then(|| Carried::new(&body, deep, soft));
        Card { asked, lines, whys, ask_y, why_y, code_y, keys_y, body, carried, seen: if carried.is_some() { seen } else { 1.0 } }
    }
    /// The first row there is nothing of it in.
    pub fn rows(&self) -> u32 {
        (self.body.h + 2.0) as u32
    }
    /// What stands on it.
    pub fn lay(&self, t: &mut Things) {
        let a = self.asked;
        if let Some(at) = a.picture {
            prompt_type::put_picture(t, at, (W - PICTURE) / 2, TOP - 4, WHITE);
        }
        for (i, &(from, to)) in self.lines.0[..self.lines.1].iter().enumerate() {
            QUESTION.centre(t, self.ask_y + i as u32 * QUESTION.line, &a.line[from..to], WHITE);
        }
        for (i, &(from, to)) in self.whys.0[..self.whys.1].iter().enumerate() {
            WHY.centre(t, self.why_y + i as u32 * WHY.line, &a.why[from..to], SECOND);
        }
        if let Some(code) = a.code.filter(|c| c.len() != 6) {
            // a key's code (letters too, which the figures have none of): a line of the question's type
            let mut line = [0u8; 32];
            let n = super::join(&mut line, &[b"Your Mac shows ", code]);
            QUESTION.centre(t, self.code_y, &line[..n], WHITE);
        } else if let Some(code) = a.code {
            // two threes, 24 apart
            let (one, two) = (&code[..3], &code[3..]);
            let (w1, w2) = (FIGURES.width(one) as i32, FIGURES.width(two) as i32);
            let x = (W * 16) as i32 / 2 - (w1 + 48 * 16 + w2) / 2;
            FIGURES.print(t, x, self.code_y, one, WHITE, None);
            FIGURES.print(t, x + w1 + 48 * 16, self.code_y, two, WHITE, None);
        }
        for (b, label, tone, ink) in [(trusted::ALLOW, a.keys[0], WHITE, BLACK), (trusted::DENY, a.keys[1], GREY, WHITE)] {
            let [x, y, w, h] = trusted::studio_rect(b, self.keys_y);
            t.key([x as f32, y as f32, w as f32, h as f32], h as f32 / 2.0, tone);
            let middle = ((2 * x + w) * 8) as i32;
            KEY.print(t, middle - KEY.width(label) as i32 / 2, y + (h - KEY.line) / 2, label, ink, None);
        }
    }
    /// Where that stands in this picture.
    pub fn stands(&self) -> Stands<'_> {
        Stands { share: (self.seen * 256.0 + 0.5) as u32, by: self.carried.as_ref() }
    }
    /// The rows of all of it that are in the pen's clip.
    pub fn draw<B: Hardware>(&self, p: &mut Pen<B>) {
        for y in p.clip.y0..p.clip.y1.min(self.rows()) {
            self.body.row(p, y);
        }
        things().begin(|t| self.lay(t));
        things().draw(p, self.stands());
    }
}

// ---- something looks or listens

/// One small white point in the black beside the camera, for as long as the microphone or the camera runs, or Violet, or whoever else was allowed to, sees the screen: one for all three, however many of them there are (28 December, the owner: "a red
/// bulb running at the top I don't want": the time stood on a red pill, and the lamps behind it were orange). Display alone sets it, from what is really on, over everything that is drawn there and with black of its own
/// round it: no application can hide it, it is as clear over every page, and one that is drawn by an application there lies under that black. A touch on it ends that somebody sees the screen.
pub const POINT: (u32, u32) = (400, 44);
const POINT_R: f32 = 4.0;
const POINT_ROUND: f32 = 10.0;
/// `seen` of its room is there, 0 to 1. It comes out from the camera with the edge of the black and goes back so, as far from that as at rest: all of it is in the black, on every picture of the way. (It stood where it would be, and as the black drew back
/// its own black stuck out of that, grey on a light page.)
pub fn point<B: Hardware>(p: &mut Pen<B>, seen: f32) {
    let share = smooth(0.3, 1.0, seen);
    if share <= 0.0 {
        return;
    }
    let x = POINT.0 as f32 - (SEEN - part(REST.0, SEEN, smooth(0.0, 1.0, seen)));
    status_band::disc(p, x, POINT.1 as f32, POINT_ROUND, BLACK, share);
    status_band::disc(p, x, POINT.1 as f32, POINT_R, WHITE, share);
}

#[cfg(test)]
#[path = "tests/ask_card.rs"]
pub mod tests;
