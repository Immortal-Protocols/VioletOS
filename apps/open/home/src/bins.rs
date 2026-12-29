//! What waits at the foot of the glass while the tiles can be moved (773 of the canvas), and as long as something lies in it. The owner, 27 December: "hold long and then all widgets wiggling, plus maybe at the bottom then
//! a trash and an open source that you can drag it in"; and of the trash, the day after: "don't say delete, just remove". So it says Remove for every app, whatever becomes of that (app_remove.rs `Way`).
//!
//! One soft body of the black liquid (black.rs) comes up out of the edge, with what can be done with the tile it is about, and nothing else: the trash and Open source beside each other, or the trash alone in the middle,
//! or it does not come at all (28 December; board.rs `foot`). Between them stands Mod, for every app Violet can change (the owner, the same day: "for apps you downloaded I also want the option for modding there, where you can drag it over that
//! and then you open the agent with that"). A touch on one of them does it, and a tile can be carried there. A tile carried near to one of them is meant for it (`near`): it opens towards the tile, wider and a little higher, its sign a tenth larger, and is felt. What was let go in
//! it goes in (board.rs), and it closes with one small swing.
//!
//! **The trash keeps what was thrown into it for a while** (app_remove.rs): it says Undo then. Once nobody moves the tiles any more it stays there alone for that, and goes to the middle; what stood beside it goes (`rises`). A phone
//! whose top edge says nothing has the key Done here too.
//!
//! Nothing that stands in it moves as it comes up: signs and words get clear where they are. What turns into something else goes first, then that comes; nothing of it is out of focus.
use std::cell::RefCell;
use std::time::Instant;

use crate::black::{self, Item, Sign};
use crate::hold::aims;
use violet::faceplate::{
    self as fp,
    branch::{smooth, Liquid, Part, Side},
    spring::{self, Motion},
    tokens::Spring,
    Typography, SCALE,
};
use violet::{Canvas, Rect, H, W};

const COMES: Spring = spring::spring(0.46, 1.0);
const GOES: Spring = spring::spring(0.36, 1.0);
const OPENS: Spring = spring::spring(0.24, 1.0);
/// (one small swing past its place)
const CLOSES: Spring = spring::spring(0.42, 0.5);
const LETS_OUT: Spring = spring::spring(0.14, 1.0);
const TURNS: Spring = spring::spring(0.26, 1.0);
/// One of them comes beside the others, or goes, and they make room for that.
const MOVES: Spring = spring::spring(0.42, 1.0);
/// The middle of what stands in it, and how far all of it is under the glass before it comes (points).
const Y: f32 = 767.0;
const UNDER: f32 = 104.0;
/// So near a tile is meant for one of them; so far round its middle a finger touches it.
pub const NEAR: f32 = 72.0;
const TOUCHED: (f32, f32) = (46.0, 36.0);
/// (Done has the black beside it too.)
const TOUCHED_DONE: f32 = 78.0;
/// As high as it ever gets (device px).
pub const TOP: i32 = 1380;
/// How much is seen of one that cannot take what is carried.
const DIM: f32 = 0.36;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Which {
    Trash,
    Mod,
    Done,
    Source,
}
/// What one of them says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Says {
    Remove,
    Undo,
    Mod,
    Done,
    OpenSource,
}
impl Says {
    fn looks(self) -> (Sign, &'static str) {
        match self {
            Says::Remove => (Sign::Bin, "Remove"),
            Says::Undo => (Sign::Undo, "Undo"),
            Says::Mod => (Sign::Pen, "Mod"),
            Says::Done => (Sign::Check, "Done"),
            Says::OpenSource => (Sign::Code, "Open source"),
        }
    }
}

struct Head {
    which: Which,
    /// Its place, and where it is on its way there.
    x: f32,
    at: Motion,
    /// How much of it is there: it comes beside others that stand there already, or goes and leaves them.
    here: Motion,
    says: Says,
    /// What it says, drawn for this place.
    it: (Item, f32),
    /// What it said before, and how far that has turned into what it says.
    was: Option<(Item, f32)>,
    turned: Motion,
    /// How far it is open, on what it goes there, and whether it closes again as soon as it is.
    open: Motion,
    how: &'static Spring,
    shuts: bool,
    /// Whether it can take what is carried.
    can: Motion,
}

#[derive(Default)]
pub struct Bins {
    up: Motion,
    heads: Vec<Head>,
    /// Something lies in the trash, and can be had back.
    pub has: bool,
    /// Its ground with what stands in it, from the row on where it begins.
    inside: RefCell<Option<Canvas>>,
}

impl Bins {
    /// It comes up with these in it, from the left to the right. If it is up with others already, those that are not among these go where they are, the ones that are new come, and all of them make room.
    pub fn rises(&mut self, f: &Typography, with: &[(Which, Says)], now: Instant) {
        let seen = self.up.value > 0.0;
        if !seen {
            self.heads.clear();
        }
        let at: &[f32] = match with.len() {
            1 => &[180.0],
            2 => &[114.0, 246.0],
            3 => &[70.0, 180.0, 290.0],
            _ => &[52.0, 134.0, 216.0, 304.0],
        };
        for h in self.heads.iter_mut().filter(|h| !with.iter().any(|w| w.0 == h.which)) {
            aims(&mut h.here, 0.0, now);
        }
        for (&(which, says), &x) in with.iter().zip(at) {
            if let Some(h) = self.head(which) {
                aims(&mut h.here, 1.0, now);
                if h.x != x {
                    (h.x, h.it) = (x, item(f, h.says, x));
                    aims(&mut h.at, x, now);
                }
                self.says(f, which, says, now);
                continue;
            }
            let mut here = Motion::at(if seen { 0.0 } else { 1.0 });
            aims(&mut here, 1.0, now);
            self.heads.push(Head { which, x, at: Motion::at(x), here, says, it: item(f, says, x), was: None, turned: Motion::at(1.0), open: Motion::at(0.0), how: &OPENS, shuts: false, can: Motion::at(1.0) });
        }
        self.heads.sort_by(|a, b| a.x.total_cmp(&b.x));
        aims(&mut self.up, 1.0, now);
    }
    pub fn falls(&mut self, now: Instant) {
        aims(&mut self.up, 0.0, now);
        self.opens(None, now);
    }
    /// It is on its way down, or is there.
    pub fn falling(&self) -> bool {
        self.up.target == 0.0
    }
    /// It is not there any more, at once.
    pub fn gone(&mut self) {
        self.up.set(0.0);
        self.heads.clear();
        self.has = false;
    }

    fn head(&mut self, which: Which) -> Option<&mut Head> {
        self.heads.iter_mut().find(|h| h.which == which)
    }
    pub fn says(&mut self, f: &Typography, which: Which, what: Says, now: Instant) {
        let seen = self.up.value > 0.6;
        let Some(h) = self.head(which).filter(|h| h.says != what) else { return };
        let was = std::mem::replace(&mut h.it, item(f, what, h.x));
        h.says = what;
        if seen {
            // (one that had not come yet is not there to go)
            if h.turned.value > 0.5 || h.was.is_none() {
                h.was = Some(was);
            }
            h.turned.set(0.0);
            aims(&mut h.turned, 1.0, now);
        }
    }
    /// Whether `which` can take what is carried (nothing is: all of them can).
    pub fn can(&mut self, which: Which, can: bool, now: Instant) {
        if let Some(h) = self.head(which) {
            aims(&mut h.can, if can { 1.0 } else { 0.0 }, now);
        }
    }
    /// What is carried is meant for this one, or for none: it opens, the others close.
    pub fn opens(&mut self, which: Option<Which>, now: Instant) {
        for h in &mut self.heads {
            let to = if which == Some(h.which) { 1.0 } else { 0.0 };
            if h.open.target != to {
                (h.how, h.shuts) = (&OPENS, false);
                aims(&mut h.open, to, now);
                if to > 0.0 {
                    fp::feel::haptic("tick");
                }
            }
        }
    }
    /// Something went in, or came out: it closes with a swing.
    pub fn closes(&mut self, which: Which, now: Instant) {
        if let Some(h) = self.head(which) {
            (h.how, h.shuts) = (&CLOSES, false);
            aims(&mut h.open, 0.0, now);
        }
    }
    /// It opens for something that comes out of it, and closes behind that.
    pub fn lets_out(&mut self, which: Which, now: Instant) {
        if let Some(h) = self.head(which) {
            (h.how, h.shuts) = (&LETS_OUT, true);
            aims(&mut h.open, 1.0, now);
        }
    }

    /// One picture further.
    pub fn step(&mut self, now: Instant) {
        let up = if self.up.target > 0.0 { &COMES } else { &GOES };
        self.up.advance(now, up, 0.002);
        if self.up.value == 0.0 && !self.up.moving() {
            self.heads.clear();
        }
        for h in &mut self.heads {
            h.at.advance(now, &MOVES, 0.02);
            h.here.advance(now, &MOVES, 0.002);
            h.open.advance(now, h.how, 0.0015);
            if h.shuts && h.open.value > 0.8 {
                (h.how, h.shuts) = (&CLOSES, false);
                aims(&mut h.open, 0.0, now);
            }
            h.can.advance(now, &OPENS, 0.004);
            h.turned.advance(now, &TURNS, 0.004);
            if !h.turned.moving() {
                h.was = None;
            }
        }
        self.heads.retain(|h| h.here.target > 0.0 || h.here.moving());
    }
    pub fn moving(&self) -> bool {
        self.up.moving() || self.heads.iter().any(|h| [&h.open, &h.can, &h.turned, &h.at, &h.here].iter().any(|m| m.moving()))
    }
    /// Something of it is on the glass, or will be.
    pub fn shown(&self) -> bool {
        self.up.value > 0.0 || self.up.target > 0.0
    }
    /// What it looks like is another when this is.
    pub fn stamp(&self) -> u64 {
        let of = self.heads.iter().flat_map(|h| [h.open.value.to_bits(), h.can.value.to_bits(), h.turned.value.to_bits(), h.at.value.to_bits(), h.here.value.to_bits(), h.says as u32]);
        of.fold(u64::from(self.up.value.to_bits()), |all, v| all.rotate_left(9) ^ u64::from(v).wrapping_mul(0x9E37_79B9_7F4A_7C15))
    }

    /// Those that are there, or come.
    fn stay(&self) -> impl Iterator<Item = &Head> {
        self.heads.iter().filter(|h| h.here.target > 0.0)
    }
    /// Which one something at (x, y) (points) is meant for.
    pub fn near(&self, x: f32, y: f32) -> Option<Which> {
        let far = |h: &Head| (x - h.x).hypot(y - Y);
        self.stay().filter(|h| h.which != Which::Done && far(h) < NEAR).min_by(|a, b| far(a).total_cmp(&far(b))).map(|h| h.which)
    }
    /// Which one a finger at (x, y) (points) touches; `Err`: only the black between them.
    pub fn touched(&self, x: f32, y: f32) -> Option<Result<Which, ()>> {
        if self.up.target <= 0.0 {
            return None;
        }
        let wide = |h: &Head| if h.which == Which::Done { TOUCHED_DONE } else { TOUCHED.0 };
        let on = self.stay().find(|h| (x - h.x).abs() < wide(h) && (y - Y).abs() < TOUCHED.1);
        on.map(|h| Ok(h.which)).or_else(|| self.liquid().is_some_and(|l| l.at(x, y) < 0.0).then_some(Err(())))
    }
    /// Where a tile goes into it, and comes out of it (points).
    pub fn mouth(&self, which: Which) -> [f32; 2] {
        [self.heads.iter().find(|h| h.which == which).map_or(180.0, |h| h.x), Y + 10.0]
    }

    fn liquid(&self) -> Option<Liquid> {
        let up = self.up.value;
        if up < 0.003 {
            return None;
        }
        let (low, soft) = (UNDER * (1.0 - up), smooth(0.0, 0.3, up));
        let part = |x: f32, y: f32, w: f32, h: f32, k: f32| Part::pill(x, y + low, w, h, h / 2.0, false).runs(k * soft, k * soft);
        // (all of it runs together as softly everywhere, so how far that reaches does not matter; but four is no span at all, and there was a slit of light at both feet of the hill)
        let mut l = Liquid::new(Part::edge(Side::Foot, |_| 0.0), 8.0);
        // one of them alone has a round hill in the middle; more of them a wide one, and a small one each on that. So much it is the wide one:
        let wide = (self.heads.iter().map(|h| h.here.value).sum::<f32>() - 1.0).clamp(0.0, 1.0);
        let far = self.heads.last().map_or(0.0, |h| h.at.value) - self.heads.first().map_or(0.0, |h| h.at.value);
        let n = self.heads.first().map_or(0.0, |h| h.open.value) * (1.0 - wide);
        let mix = |one: f32, more: f32| one + (more - one) * wide;
        l.add(part(180.0, mix(782.0, 784.5) - 8.0 * n, mix(86.0, far + 78.0) + 12.0 * n, mix(88.0, 71.0) + 10.0 * n, mix(88.0, 85.0)));
        for h in &self.heads {
            let (n, k) = (h.open.value, wide * h.here.value.clamp(0.0, 1.0));
            if k > 0.01 {
                // (one that goes melts into the middle: shrinking where it stood it left a knob on the slope)
                l.add(part(180.0 + (h.at.value - 180.0) * h.here.value.clamp(0.0, 1.0), 782.5 - 15.0 * n, (88.0 + 24.0 * n) * k, (71.0 + 22.0 * n) * k, 68.0 * k));
            }
        }
        Some(l)
    }
    /// The part of the glass it takes now.
    pub fn over(&self) -> Rect {
        let whole = Rect::new(0, 0, W as i32, H as i32);
        self.liquid().map_or(Rect::new(0, H as i32, 0, H as i32), |l| Rect::new(0, black::bounds(&l).y0, W as i32, H as i32).intersect(whole))
    }

    /// All of it over `c`.
    pub fn lay(&self, c: &mut Canvas) {
        let Some(mut l) = self.liquid() else { return };
        let on = self.over().intersect(c.clip());
        if on.is_empty() {
            return;
        }
        let mut inside = self.inside.borrow_mut();
        let inside = inside.get_or_insert_with(|| Canvas::new(W, H - TOP as usize));
        inside.reset_clip();
        let own = on.offset(0, -TOP).intersect(inside.bounds());
        inside.fill(own, black::tones().0);
        inside.set_clip(own);
        let there = smooth(0.6, 0.98, self.up.value);
        for h in self.heads.iter().filter(|_| there > 0.0) {
            let (n, seen, t) = (h.open.value, there * smooth(0.6, 1.0, h.here.value) * (DIM + (1.0 - DIM) * h.can.value.clamp(0.0, 1.0)), h.turned.value);
            for (it, much) in [(h.was.as_ref(), 1.0 - smooth(0.0, 0.5, t)), (Some(&h.it), if h.was.is_some() { smooth(0.4, 1.0, t) } else { 1.0 })] {
                if let Some((it, x)) = it.filter(|_| seen * much > 0.0) {
                    it.lay_sized(inside, [*x, Y], 1.0 + 0.1 * n, [(h.at.value - x) * SCALE, -7.0 * n * SCALE - TOP as f32], seen * much);
                }
            }
        }
        inside.reset_clip();
        black::pour(&mut l, c, on, inside, (0, TOP));
    }
}
fn item(f: &Typography, what: Says, x: f32) -> (Item, f32) {
    let (sign, word) = what.looks();
    (Item::new(f, sign, word, x, Y), x)
}

#[cfg(test)]
impl Bins {
    /// What it has, and what that says.
    pub fn says_now(&self) -> Vec<(Which, Says)> {
        self.stay().map(|h| (h.which, h.says)).collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::carrysim;
    use std::time::Duration;

    const BOTH: [(Which, Says); 2] = [(Which::Trash, Says::Remove), (Which::Source, Says::OpenSource)];
    fn at(t0: Instant, frame: u32) -> Instant {
        t0 + Duration::from_micros(u64::from(frame) * 16_667)
    }
    fn page() -> Canvas {
        let mut c = Canvas::new(W, H);
        c.fill(c.bounds(), 0xFFF0_F0F0);
        c
    }
    /// It stands, `with` these in it.
    fn stands(f: &Typography, with: &[(Which, Says)], t0: Instant) -> Bins {
        let mut b = Bins::default();
        b.rises(f, with, t0);
        (0..60).for_each(|k| b.step(at(t0, k)));
        assert!(!b.moving() && b.up.value == 1.0);
        b
    }
    fn light(c: &Canvas, r: Rect) -> [f64; 3] {
        let (mut all, mut x, mut y) = (0.0, 0.0, 0.0);
        for py in r.y0..r.y1 {
            for px in r.x0..r.x1 {
                let v = f64::from(c.get(px, py) & 255);
                (all, x, y) = (all + v, x + v * f64::from(px), y + v * f64::from(py));
            }
        }
        [x / all.max(1.0), y / all.max(1.0), all]
    }

    /// It comes up out of the glass in one piece and what stands in it gets clear in its place; it goes down again and nothing is left.
    #[test]
    fn it_comes_up_and_nothing_in_it_moves() {
        let _held = fp::look::hold_worn();
        let f = Typography::load();
        for with in [&BOTH[..1], &BOTH[..], &[BOTH[0], (Which::Done, Says::Done), BOTH[1]]] {
            let t0 = Instant::now();
            let mut b = Bins::default();
            assert!(!b.shown());
            b.rises(&f, with, t0);
            let mut c = page();
            let (mut top, mut ways) = (H as i32, vec![Vec::new(); with.len()]);
            for k in 0..60 {
                b.step(at(t0, k));
                c = page();
                b.lay(&mut c);
                assert!(b.over().y0 <= top, "it only comes up");
                top = b.over().y0;
                // (as it is before the edge of the liquid cuts it)
                for (way, h) in ways.iter_mut().zip(&b.heads).filter(|_| b.liquid().is_some()) {
                    way.push(light(b.inside.borrow().as_ref().unwrap(), black::room(h.x, Y, (43.0, 24.0)).offset(0, -TOP)));
                }
            }
            for way in &ways {
                let end = *way.last().unwrap();
                assert!(end[2] > 1000.0);
                assert!(way.iter().filter(|p| p[2] > end[2] * 0.25).all(|p| (p[0] - end[0]).abs() < 0.1 && (p[1] - end[1]).abs() < 0.1), "{way:?}");
            }
            // (all of what is said is in the black, with 12 of it over the sign and 8 beside the word: the hills are as small as they can be)
            let l = b.liquid().unwrap();
            carrysim::shot(&c, "HOLD_SHOTS", &format!("bins-{}", with.len()));
            for h in &b.heads {
                for (x, y) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0)] {
                    let word = f.width(black::T14, h.says.looks().1).max(22.0) / 2.0;
                    assert!(l.at(h.x + x * (word + 8.0), Y + y * (15.0 + 12.0)) < 0.0, "{:?} {x} {y}", h.says);
                }
            }
            b.falls(at(t0, 60));
            (60..120).for_each(|k| b.step(at(t0, k)));
            let mut c = page();
            b.lay(&mut c);
            assert!(!b.shown() && c.px[..] == page().px[..]);
        }
    }

    /// It is one piece with the edge of the glass in every picture, as it comes up, opens, closes with its swing and goes down, light and dark: what lies behind it is nowhere seen under its outline.
    #[test]
    fn nothing_is_seen_under_its_outline() {
        let _held = fp::look::hold_worn();
        let (f, mut c) = (Typography::load(), page());
        const THREE: [(Which, Says); 3] = [BOTH[0], (Which::Done, Says::Done), BOTH[1]];
        for dark in [false, true] {
            fp::look::wear(fp::look::settings_from(if dark { &[("appearance", "dark")] } else { &[] }));
            for with in [&BOTH[..1], &BOTH[..], &THREE[..]] {
                let t0 = Instant::now();
                let mut b = Bins::default();
                b.rises(&f, with, t0);
                for k in 0..210 {
                    match k {
                        40 => b.opens(Some(Which::Trash), at(t0, k)),
                        70 => b.opens(Some(Which::Source), at(t0, k)),
                        95 => b.closes(Which::Source, at(t0, k)),
                        115 => b.lets_out(Which::Trash, at(t0, k)),
                        170 => b.falls(at(t0, k)),
                        _ => {}
                    }
                    b.step(at(t0, k));
                    c.fill(Rect::new(0, TOP - 2, W as i32, H as i32), carrysim::LOUD);
                    b.lay(&mut c);
                    assert_eq!(carrysim::shut_in(&c, Rect::new(0, TOP - 2, W as i32, H as i32), true), 0, "dark {dark}, {} of them, picture {k}", with.len());
                }
            }
        }
        fp::look::wear(fp::look::Settings::default());
    }

    /// One that is meant opens towards the tile, and is felt once; it closes with one small swing past its place, and then stands as before.
    #[test]
    fn the_one_that_is_meant_opens_and_closes_with_a_swing() {
        let _held = fp::look::hold_worn();
        let f = Typography::load();
        let t0 = Instant::now();
        let mut b = stands(&f, &BOTH, t0);
        let mut before = page();
        b.lay(&mut before);
        fp::feel::record(true);
        assert_eq!((b.near(108.0, 700.0), b.near(250.0, 760.0), b.near(180.0, 600.0)), (Some(Which::Trash), Some(Which::Source), None));
        b.opens(Some(Which::Trash), at(t0, 60));
        b.opens(Some(Which::Trash), at(t0, 61));
        let top = b.over().y0;
        (60..90).for_each(|k| b.step(at(t0, k)));
        assert_eq!(fp::feel::take(), ["tick"]);
        fp::feel::record(false);
        assert!(b.over().y0 < top - 20, "it is higher: {} {top}", b.over().y0);
        b.closes(Which::Trash, at(t0, 90));
        let mut least: f32 = 1.0;
        for k in 90..190 {
            b.step(at(t0, k));
            least = least.min(b.heads[0].open.value);
        }
        assert!((-0.25..-0.02).contains(&least), "one small swing: {least}");
        let mut after = page();
        b.lay(&mut after);
        assert!(!b.moving() && after.px[..] == before.px[..]);
    }

    /// The trash turns into the way back where it stands: what was goes, then that comes; and only what can take the tile is white.
    #[test]
    fn what_it_says_changes_in_its_place() {
        let _held = fp::look::hold_worn();
        let f = Typography::load();
        let t0 = Instant::now();
        let mut b = stands(&f, &BOTH, t0);
        let r = black::room(114.0, Y, (43.0, 24.0));
        let shows = |b: &Bins| {
            // (what stands in it, as it is before the liquid's edge cuts it)
            b.lay(&mut page());
            light(b.inside.borrow().as_ref().unwrap(), r.offset(0, -TOP))[2]
        };
        let remove = shows(&b);
        b.says(&f, Which::Trash, Says::Undo, at(t0, 60));
        let all: Vec<f64> = (60..100).map(|k| { b.step(at(t0, k)); shows(&b) }).collect();
        let least = all.iter().copied().fold(f64::MAX, f64::min);
        assert!(least < remove * 0.4 && all.windows(2).all(|w| (w[1] - w[0]).abs() < remove * 0.45), "{all:?}");
        let mut undo = page();
        b.lay(&mut undo);
        let mut own = page();
        stands(&f, &[(Which::Trash, Says::Undo), BOTH[1]], t0).lay(&mut own);
        assert!(own.px[..] == undo.px[..]);
        b.can(Which::Source, false, at(t0, 100));
        (100..130).for_each(|k| b.step(at(t0, k)));
        let source = |b: &Bins| {
            b.lay(&mut page());
            light(b.inside.borrow().as_ref().unwrap(), black::room(246.0, Y, (43.0, 24.0)).offset(0, -TOP))[2]
        };
        assert!((source(&b) / source(&stands(&f, &BOTH, t0)) - f64::from(DIM)).abs() < 0.05);
    }

    /// Nobody moves the tiles any more, and the trash has something: Open source goes where it is, the trash goes to the middle in one even way, and then it is what it is when it comes up alone; and back. In every picture it is
    /// one piece with the edge of the glass, and no part of its outline jumps.
    #[test]
    fn the_trash_stays_alone_and_goes_to_the_middle() {
        let _held = fp::look::hold_worn();
        let (f, t0) = (Typography::load(), Instant::now());
        const UNDO: (Which, Says) = (Which::Trash, Says::Undo);
        for (n, (from, to)) in [(vec![UNDO, BOTH[1]], vec![UNDO]), (vec![UNDO, (Which::Done, Says::Done), BOTH[1]], vec![UNDO]), (vec![UNDO], vec![BOTH[0], BOTH[1]])].into_iter().enumerate() {
            let mut b = stands(&f, &from, t0);
            b.rises(&f, &to, at(t0, 60));
            assert_eq!(b.stay().map(|h| h.which).collect::<Vec<_>>(), to.iter().map(|w| w.0).collect::<Vec<_>>(), "a finger finds what stays, at once");
            assert_eq!(b.touched(b.mouth(Which::Trash)[0], Y), Some(Ok(Which::Trash)));
            let high = |b: &Bins| -> Vec<f32> { let l = b.liquid().unwrap(); (0..36).map(|x| (0..220).map(|y| 690.0 + y as f32 / 2.0).find(|y| l.at(x as f32 * 10.0 + 5.0, *y) < 0.0).unwrap_or(800.0)).collect() };
            let (mut c, mut k, mut was, mut x) = (page(), 60, high(&b), b.heads[0].at.value);
            while k == 60 || b.moving() {
                b.step(at(t0, k));
                let (now, trash) = (high(&b), b.heads.iter().find(|h| h.which == Which::Trash).unwrap().at.value);
                assert!(now.iter().zip(&was).all(|(a, b)| (a - b).abs() <= 40.0), "{n}, picture {k}: {was:?} {now:?}");
                assert!((trash - x) * (b.heads[0].x - x) >= -0.01, "one way");
                (was, x) = (now, trash);
                c.fill(Rect::new(0, TOP - 2, W as i32, H as i32), carrysim::LOUD);
                b.lay(&mut c);
                assert_eq!(carrysim::shut_in(&c, Rect::new(0, TOP - 2, W as i32, H as i32), true), 0, "{n}, picture {k}");
                carrysim::shot(&c, "HOLD_SHOTS", &format!("alone-{n}-{k:03}"));
                k += 1;
                assert!(k < 130, "it comes to rest");
            }
            let (mut c, mut own) = (page(), page());
            b.lay(&mut c);
            stands(&f, &to, t0).lay(&mut own);
            assert!(b.heads.len() == to.len() && c.px[..] == own.px[..], "{n}: as if it had come up like that");
        }
    }

    /// A finger finds every one of them with room round it; the black between them is nothing's.
    #[test]
    fn a_finger_finds_them() {
        let _held = fp::look::hold_worn();
        let f = Typography::load();
        let mut b = stands(&f, &BOTH, Instant::now());
        for (x, y, on) in [(108.0, 762.0, Some(Ok(Which::Trash))), (70.0, 790.0, Some(Ok(Which::Trash))), (252.0, 735.0, Some(Ok(Which::Source))), (180.0, 770.0, Some(Err(()))), (180.0, 600.0, None)] {
            assert_eq!(b.touched(x, y), on, "{x} {y}");
        }
        b.falls(Instant::now());
        assert_eq!(b.touched(108.0, 762.0), None, "it goes");
    }

    /// cargo test --release … bins -- --ignored --nocapture
    #[test]
    #[ignore = "a measurement"]
    fn what_it_costs() {
        let _held = fp::look::hold_worn();
        let f = Typography::load();
        let b = stands(&f, &BOTH, Instant::now());
        let mut c = page();
        let t = Instant::now();
        (0..200).for_each(|_| b.lay(&mut c));
        println!("the foot, laid: {:.3} ms", t.elapsed().as_secs_f64() * 1000.0 / 200.0);
    }
}
