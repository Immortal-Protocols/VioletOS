//! Violet at the thumb (503, and 594 of the canvas): one of the things one can have from the OS Store (`fp.violet` = `thumb`). The owner, 26 December 2026: "as a thing to download from the
//! OS Store: the 503 variant of the agent".
//!
//! **She sits at the foot of Home**, a black drop with her ring in it, where the thumb is, for as long as Home is there. A finger on her, and she is one black body with four things in it:
//! Talk, Build, Mod, Other. The page behind gets a fifth darker, all of it alike. The thumb slides to one and lets go; or it only taps her, and then one of the four; or beside her, and she is the drop again.
//! Then the same black runs on over all of the glass, and her page comes out of it. (Until 27 December they were Talk, Write, Look, Make: "doesn't really make sense, the write talk look thing ... let's change it to something
//! more useful, which is Talk, Build, Mod, other". Build opens a new app, Mod the list of apps, Other the talk with the keyboard.)
//!
//! In an application there is no drop: it would lie on what is there. She has gone into the glass, and comes up out of its foot when the side key is held (the runtime says "thumb" then,
//! where it would have called her page: runtime/open/power.rs). (For a day that was the only way to her, and nobody was told: "the at your thumb is not really working, because I don't see the
//! agent there", 27 December. In 503 she had been there from the start.)
//!
//! **From below** (`fp.violet` = `below`, the second one; 27 December, the owner: "create one variant where we have 594, and you can access it by liquid swiping up from the bottom, connecting it to that"). On Home nothing sits at the
//! foot. A finger that comes up from the glass's lower edge pulls the black up out of it, one to one, and is in its tip all the time (`Pull`): first a flat hill, then a neck, and some seventy points up that gets thin and lets go of the
//! glass, as a drop does. What the finger holds then is her body with the four in it; it goes to its place while the finger slides on to one of them. Let go before that it sinks back; thrown up it opens. The page behind gets
//! darker with the way. In an application the foot is the way Home: there she comes with the side key.
//!
//! **Her ring lives, for as long as she is there** (28 December, the owner: "the agent button at the bottom, the ring is not really moving"): its dust drifts, a soft light goes round in it, it breathes (`ring::Mode::Sits`). It
//! lived for five seconds after a touch and then rested until then. A picture of it is 88 by 88 pixels of the 1.15 million there are, `BEAT` of them a second; none while the screen is off or something other than Home is in
//! front, for then she is not there. It is 27 across, a little more than half of the drop, and as large wherever she is: in the drop, in the hand that pulls her up, at the foot of the open body. (18 until 27 December, then 32:
//! "slightly smaller again".)
//!
//! **Behind her there is only a shade** (28 December: "the blurred background on the phone is too much when you click that"; of the one behind Home's menu: "that is better"): a light page keeps four fifths of its light (a dark one 55 of 100: faceplate/afar.rs).
//!
//! **The four move with the liquid** (as they did until midday of 27 December; the owner, 28 December: "we had it perfect once, the only problem was some slight pixel shift"). Sign and word come out of her ring as it opens, 34 lower at
//! first and all the way to their places, and get their light on the way; the one under the thumb rises by 5 and is white, and its round of the black swells with it; let go of, and as it closes, all goes back the same way. Every number and
//! every spring of that is the one it was (`path_of`, `they_go_the_way_they_went`), but for how they land (`parts`, `lands`): nothing is to be added to it. For a day they stood still, and then there were a grey pill behind the one that is meant and a stronger pull to the thumb;
//! nobody had asked for either.
//!
//! **What shifted was how they were laid**, on whole pixels, which they took one by one, the last ones slowly: each is drawn once now, where it rests, and laid between the pixels on its way (faceplate/carried.rs); **and that they landed one
//! after the other**: up they went straight along the spring, across by a curve, and rose on alone at the end (`parts`).
//!
//! It is the liquid of the branches (violet::faceplate::branch): a body and four round shapes that run into each other and into the glass's edge, until it lets go of that. Nothing here knows the
//! screen or the system: edge.rs asks it, and does what was chosen.
use crate::{
    draw::{words, BLACK, T14},
    lit::{self, Is, Lit, Look, Page},
    signs,
};
use violet::{
    faceplate::{
        afar,
        branch::{smooth, Liquid, Part, Side},
        carried::Mask,
        dark, ring,
        spring::{spring, Motion},
        tokens::Spring,
        Typography, SCALE,
    },
    Canvas, Color, Rect,
};

/// What it holds: the word, its sign, and the word the agent is told it by (`ui.agent`, agent/src/told.rs). (Other has a keyboard: what one gets is said at once.)
pub const HOLDS: [(&str, &str, &str); 4] = [("Talk", "mic", "talk"), ("Build", "build", "build"), ("Mod", "fork", "mod"), ("Other", "keys", "write")];
/// Where each stands, between its sign and its word: on one arc (its middle 864 down, 216 from there), as far from one to the next everywhere.
const AT: [(f32, f32); 4] = [(64.5, 681.5), (139.5, 652.0), (220.5, 652.0), (295.5, 681.5)];
/// The round of the inner two and of the outer two: how large, and where its middle is from there, outwards and down; how softly all of it runs together; the body (its middle, how wide, how high), and her ring in it.
/// So there is as much black round each of the four, 24, and all but that under her ring, which is a little higher than the smaller one was for it (`the_four_stand_evenly`). The black itself is as it was on 27 December.
const ROUND: [(f32, f32, f32); 2] = [(41.4, 0.0, -1.0), (45.0, 0.5, 1.4)];
const SOFT: f32 = 84.0;
const BODY: (f32, f32, f32, f32) = (180.0, 727.0, 156.0, 106.0);
const HER: (f32, f32, f32) = (180.0, 744.4, 41.0);
/// Which of the two rounds one of them has, and which side of the middle it is on.
fn round_of(i: usize) -> ((f32, f32, f32), f32) {
    (ROUND[usize::from(i == 0 || i == AT.len() - 1)], if i < AT.len() / 2 { -1.0 } else { 1.0 })
}
/// Where she sits: the drop's middle, and half its width; and how much lower it is when it has gone into the glass. (14 over the foot, as all that floats there; and she stands between
/// Home's two rows of tiles without touching a name: those of the right one begin at 206. 60 wide she lay on the N of Notes.)
const DROP: (f32, f32, f32) = (180.0, 762.0, 24.0);
const UNDER: f32 = 84.0;
/// How much lower the four stand as long as it opens; and how much higher the one that is meant.
const LOWER: f32 = 34.0;
const RISES_BY: f32 = 5.0;
/// So little of her way out of the glass nothing of her button is above its edge, whatever it is.
const UNSEEN: f32 = 0.07;
/// How much lower a drop's middle is that stands on the glass's edge (lit.rs `Is::Drop`); and the gap round a tile: as between two of Home's.
const SITS_LOW: f32 = 13.0;
const GAP: f32 = 4.0;
/// From 0 to 1, with no corner at either end.
fn soft(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    v * v * v * (v * (v * 6.0 - 15.0) + 10.0)
}
/// A finger this near to the drop's middle is on it.
const ON_DROP: f32 = 42.0;
/// A thumb this near to one means that one; and nearer than this to her ring it is on that.
const NEAR: f32 = 58.0;
const ON_HER: f32 = 34.0;
/// Farther from the black than this a touch is beside it.
const BESIDE: f32 = 10.0;
/// **All of it lands at once.** One spring opens it (`COMES`), and what it moves are two curves over how far that is, both with no speed left at their end, so that nothing creeps on in a black that stands. (Straight along the spring the last
/// two hundredths of a way of 34 are a pixel and a half: the signs rose by that for twelve pictures after everything else had come to rest. "They then shift up weirdly", the owner, 28 December.)
/// The four and their rounds: they come out of the body only once there is some of it, and go up as they go apart.
fn parts(u: f32) -> f32 {
    smooth(0.2, 1.0, u)
}
/// The body and her ring in it: they set off with the spring, for a finger is on them, as fast as it is (the slope at 0 is 1), and only land differently (at 1 it is 0).
fn lands(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    u * (1.0 + u * (1.0 - u))
}
/// So near to its place (a share of its way) it is there: less than a hundredth of a pixel.
const HAIR: f32 = 0.0001;
/// The drop comes up out of the glass, and goes into it; it opens, closes, and runs over all of the glass; the one that is meant swells.
const RISES: Spring = spring(0.50, 1.0);
const SINKS: Spring = spring(0.40, 1.0);
const GIVES: Spring = spring(0.16, 1.0);
/// So many pictures of her ring there are in a second: every third of the panel's. (Its light goes round in five seconds, a pixel and a half from one to the next, and has no edge that one would see step.)
pub const BEAT: f64 = 1.0 / 20.0;
const COMES: Spring = spring(0.50, 1.0);
const GOES: Spring = spring(0.40, 1.0);
const ALL: Spring = spring(0.62, 1.0);
const SWELLS: Spring = spring(0.22, 1.0);
const PAGE: Spring = spring(0.44, 1.0);
/// The rows its picture holds (device pixels): what stands in it lies between them.
const FROM: i32 = 1210;
/// Her ring's square, half of it (device pixels).
const RING_HALF: i32 = 44;

/// A finger that comes down so near to the glass's lower edge pulls her up out of it (points), once it has gone so far up (before that it only touched what lies there); she is under it soon, over so long a way, and her tip so
/// much over its middle.
const FROM_BELOW: f32 = 24.0;
const PULLS: f32 = 3.0;
const REACHES: f32 = 34.0;
const TIP: f32 = 14.0;
/// So high the neck has let go of the glass; from the first of the others to the second it gets thin.
const PARTS: f32 = 88.0;
const THINS: (f32, f32) = (72.0, 108.0);
/// What is pulled up is round: so large as a flat hill, and so large as a drop; and how widely it runs out into the edge.
const HEAD: (f32, f32) = (44.0, 26.0);
const FOOT: f32 = 90.0;
/// Let go too soon it sinks back (as far as so much under the edge, so that nothing of it creeps along there); and so much of the shade there is as she parts.
const SINKS_BACK: Spring = spring(0.36, 1.0);
const PAST: f32 = 8.0;
const PAGE_PARTS: f32 = 0.6;
/// Thrown up so fast (points a second), from so high on, she opens wherever she is.
const THROWN: f32 = 480.0;
const THROWN_FROM: f32 = 16.0;

/// The black as a finger pulls it up out of the lower edge.
#[derive(Clone, Copy, Debug)]
struct Pull {
    /// Where it is along the edge, and how high its tip.
    x: f32,
    high: Motion,
    /// Where the finger took it, and how high it was then.
    from: (f32, f32),
    held: bool,
}
impl Pull {
    fn at(&self) -> f32 {
        self.high.value.max(0.0)
    }
    /// The round it ends in: its middle and its radius.
    fn head(&self) -> (f32, f32, f32) {
        let r = HEAD.0 + (HEAD.1 - HEAD.0) * smooth(20.0, 90.0, self.at());
        (self.x, 800.0 - self.at() + r, r)
    }
    /// How softly that runs into the glass's edge. (Never more softly than it is high: its tip is where it is said to be.)
    fn foot(&self) -> f32 {
        FOOT.min(1.15 * self.at()) * (1.0 - smooth(THINS.0, THINS.1, self.at()))
    }
    /// How much of her ring is there: once there is black round it.
    fn ring(&self) -> f32 {
        smooth(58.0, 84.0, self.at())
    }
    /// How much of the shade there is: with its way, up and down.
    fn page(&self) -> f32 {
        PAGE_PARTS * smooth(6.0, PARTS, self.at())
    }
}

/// What a finger did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Did {
    Nothing,
    /// She has let go of the glass, and opens.
    Comes,
    /// It only touched where she may be pulled up (there, in points): that was Home's.
    Touched(f32, f32),
    /// Another one is meant now: it is felt.
    Meant,
    /// This one was chosen: the black is on its way over the glass.
    Chose(usize),
    /// It goes.
    Goes,
}

/// What stands in the black, as it is laid; and the four as they stand when she is open, each drawn once, to be carried. (Drawn anew with every picture while she opens they took 4 ms of the 17 there are, on the Moto G Play, and just
/// then the page behind gets darker.)
pub struct Within {
    pub cv: Canvas,
    four: Vec<Mask>,
    /// Her own light on the drop, for whoever has that on.
    lit: Option<Lit>,
}
/// How much room each of the four has, and where in it is what `AT` says (points).
const ROOM: (f32, f32) = (92.0, 54.0);
const IN_ROOM: (f32, f32) = (46.0, 27.0);
impl Within {
    pub fn new(f: &Typography) -> Within {
        let four = HOLDS.into_iter().zip(AT).map(|((word, sign, _), at)| {
            let mut own = Canvas::new((ROOM.0 * SCALE) as usize, (ROOM.1 * SCALE) as usize);
            own.fill(own.bounds(), BLACK);
            let ((x, y), w) = (IN_ROOM, f.width(T14, word));
            signs::draw(&mut own, sign, x - 12.0, y - 23.0, 24.0, 1.8, dark::WHITE, 0.0);
            words(&mut own, f, T14, word, x - w / 2.0, y + 3.0, w + 4.0, dark::WHITE);
            // (where it rests, on the glass)
            let (left, top) = (((at.0 - x) * SCALE).round() as i32, ((at.1 - y) * SCALE).round() as i32 - FROM);
            Mask::of(Rect::new(left, top, left + own.w as i32, top + own.h as i32), |cv, dx, dy| {
                for (row, from) in own.px.chunks_exact(own.w).enumerate() {
                    let to = (top + dy) as usize * cv.w + (left + dx) as usize + row * cv.w;
                    cv.px[to..to + own.w].copy_from_slice(from);
                }
            })
        });
        Within { cv: Canvas::new(720, (1600 - FROM) as usize), four: four.collect(), lit: None }
    }
}

pub struct Thumb {
    /// She sits at the foot, or comes up for a moment: how much of the drop is out of the glass.
    sits: Motion,
    /// It is open, or on its way there or back.
    on: bool,
    come: Motion,
    page: Motion,
    all: Motion,
    swell: [Motion; 4],
    /// The drop gives in under a finger.
    gives: Motion,
    /// What the thumb means, and what was chosen.
    means: Option<usize>,
    pub chose: Option<usize>,
    /// A finger from below pulls her up, and one does so now; and where she opens from: the drop, or what the finger held (its middle and its radius), how softly that ran into the glass's edge as it let go of it, and how much of her ring was there.
    below: bool,
    pull: Option<Pull>,
    base: (f32, f32, f32),
    foot: (f32, f32),
    /// Where the finger came down; and it is the one that opened it.
    finger: Option<(f32, f32)>,
    opened: bool,
    /// Her ring, of as many grains as in the control center, and its clock.
    her: ring::Ring,
    clock: f64,
    /// What the button is and how she lights it (lit.rs), and what the page under it is made of.
    lit: Option<&'static Look>,
    page_is: Page,
    /// What it is next, once what stands there now has gone into the glass.
    next: Option<Option<&'static Look>>,
    /// All of it as it was drawn last: where it reached up to.
    top: i32,
    drawn: Option<[i32; 13]>,
}
impl Default for Thumb {
    fn default() -> Self {
        let still = || Motion::at(0.0);
        Thumb { sits: still(), on: false, come: still(), page: still(), all: still(), swell: [still(); 4], gives: still(), means: None, chose: None, below: false, pull: None, base: DROP, foot: (0.0, 1.0), finger: None, opened: false, her: ring::Ring::settled(ring::TALK_POINTS, ring::Mode::Sits, 0.0), clock: 0.0, lit: None, next: None, page_is: Page { ground: dark::WHITE, tile: violet::faceplate::studio::TILE, ink: BLACK, night: false }, top: 1600, drawn: None }
    }
}

impl Thumb {
    /// It is open, and all of the glass is the finger's.
    pub fn on(&self) -> bool {
        self.on
    }
    /// Something of it is there: open, or the drop.
    pub fn is(&self) -> bool {
        self.on || self.sits.value > 0.0 || self.pull.is_some()
    }
    /// A finger has her: from below, though she is not open yet.
    pub fn held(&self) -> bool {
        self.pull.is_some_and(|p| p.held)
    }
    /// A finger from below may pull her up from now on; or not any more, and what is there sinks back.
    pub fn waits(&mut self, there: bool, still: bool) {
        self.below = there;
        if !there && self.held() {
            self.lets_go(0.0, still);
        }
    }
    /// The drop sits there, for a finger to take.
    pub fn sits(&self) -> bool {
        !self.on && self.sits.target > 0.0 && self.sits.value > 0.5
    }
    /// She sits at the foot from now on, or goes into the glass. (Open she stays: then it is where she goes when she closes.)
    pub fn sit(&mut self, there: bool, still: bool) {
        // (the last of its way is under the glass's edge, where nobody waits for it)
        if let Some(next) = self.next.take_if(|_| self.sits.value < UNSEEN && !self.on && self.pull.is_none()) {
            self.sits.set(self.sits.value);
            self.lights(next, self.page_is);
        }
        let to = if there && self.next.is_none() || self.on && self.come.target > 0.0 { 1.0 } else { 0.0 };
        if self.sits.target == to || self.chose.is_some() {
            return;
        }
        if still { self.sits.set(to) } else { self.sits.aim(to) }
    }
    /// The same, for whoever is looking: what stands there goes into the glass as what it is, and the other comes out of it. (Taken off, a tile was a black round for one picture, and then sank.)
    pub fn wears(&mut self, lit: Option<&'static Look>, page: Page, still: bool) {
        self.next = (self.lit != lit && self.is() && !still).then_some(lit);
        self.lights(if self.next.is_some() { self.lit } else { lit }, page);
    }
    /// From now on the button is this, or plain black; on such a page.
    pub fn lights(&mut self, lit: Option<&'static Look>, page: Page) {
        if (self.lit, self.page_is) != (lit, page) {
            (self.lit, self.page_is, self.drawn) = (lit, page, None);
        }
    }
    /// She is there, and her ring moves: so many pictures of it a second are wanted (`BEAT`). Not for somebody who wants less movement.
    pub fn lives(&self) -> bool {
        self.is() && ring::moving(ring::Mode::Sits)
    }
    /// All of it is gone at once, the drop too.
    pub fn gone(&mut self) {
        let was = std::mem::take(self);
        *self = Thumb { top: was.top, drawn: was.drawn, her: was.her, clock: was.clock, below: was.below, lit: was.next.unwrap_or(was.lit), page_is: was.page_is, ..std::mem::take(self) };
    }
    /// The side key is held, or a finger is on the drop: it opens; and held again it closes.
    pub fn called(&mut self, still: bool) -> bool {
        if self.on && self.come.target > 0.0 {
            self.goes(still);
            return false;
        }
        if self.pull.is_some() {
            self.parts(0.0, 0.0, still);
            self.finger = None;
            return true;
        }
        (self.on, self.chose, self.means) = (true, None, None);
        (self.base, self.foot) = (DROP, (0.0, 1.0));
        for m in [&mut self.come, &mut self.page, &mut self.sits] {
            if still { m.set(1.0) } else { m.aim(1.0) }
        }
        true
    }
    /// It closes: it is the drop again, where that sits (`sit` says the next moment whether it does).
    pub fn goes(&mut self, still: bool) {
        if !self.on || self.chose.is_some() {
            return;
        }
        self.finger = None;
        self.mean(None);
        for m in [&mut self.come, &mut self.page] {
            if still { m.set(0.0) } else { m.aim(0.0) }
        }
    }
    /// What was chosen opens nothing: it closes, the way it always does.
    pub fn goes_back(&mut self, still: bool) {
        self.chose = None;
        self.all.set(0.0);
        self.goes(still);
    }
    /// A finger comes down on the drop: it opens under it at once, and the same finger may slide on.
    pub fn taken(&mut self, x: f32, y: f32, still: bool) -> bool {
        // (caught as it sinks back it is in the hand again)
        let high = self.pull.map_or(0.0, |p| p.at());
        if self.below && !self.on && (y >= 800.0 - FROM_BELOW || high > 0.0 && (x - self.pull.map_or(x, |p| p.x)).abs() < 52.0 && y > 800.0 - high - 10.0) {
            self.pull = Some(Pull { x: if high > 0.0 { self.pull.map_or(x, |p| p.x) } else { x }, high: Motion::at(high), from: (y, high), held: true });
            self.finger = Some((x, y));
            return true;
        }
        if !self.sits() || (x - DROP.0).hypot(y - DROP.1) > ON_DROP {
            return false;
        }
        self.called(still);
        (self.finger, self.opened) = (Some((x, y)), true);
        self.gives.aim(1.0);
        true
    }
    fn mean(&mut self, which: Option<usize>) -> Did {
        if self.means == which {
            return Did::Nothing;
        }
        self.means = which;
        for (i, m) in self.swell.iter_mut().enumerate() {
            m.aim(if which == Some(i) { 1.0 } else { 0.0 });
        }
        if which.is_some() { Did::Meant } else { Did::Nothing }
    }
    fn near(x: f32, y: f32) -> Option<usize> {
        let far = |i: &usize| (x - AT[*i].0).hypot(y - AT[*i].1);
        (0..AT.len()).min_by(|a, b| far(a).total_cmp(&far(b))).filter(|i| far(i) < NEAR)
    }
    fn choose(&mut self, i: usize, still: bool) -> Did {
        self.chose = Some(i);
        self.mean(None);
        if still { self.all.set(1.0) } else { self.all.aim(1.0) }
        Did::Chose(i)
    }

    pub fn down(&mut self, x: f32, y: f32) -> Did {
        if self.chose.is_some() || self.come.target == 0.0 {
            return Did::Nothing;
        }
        (self.finger, self.opened) = (Some((x, y)), false);
        self.mean(Self::near(x, y))
    }
    pub fn moved(&mut self, x: f32, y: f32, still: bool) -> Did {
        if let Some(p) = self.pull.as_mut().filter(|p| p.held) {
            let (y0, high) = p.from;
            // (it comes out of the edge, is under the finger soon, and stays under it)
            let way = if high > 0.0 { y0 - y } else { (y0 - y - PULLS).max(0.0) };
            let lead = if high > 0.0 { 0.0 } else { (800.0 - y0 + TIP + PULLS) * smooth(0.0, REACHES, way) };
            p.high.set((high + way + lead).max(0.0));
            p.x = x.clamp(30.0, 330.0);
            self.page.set(p.page());
            return if p.at() >= PARTS { self.parts(x, y, still) } else { Did::Nothing };
        }
        if self.finger.is_none() || self.unseen() { Did::Nothing } else { self.mean(Self::near(x, y)) }
    }
    /// The finger that pulled her up is there before the four are: it means none of what nobody has seen yet.
    fn unseen(&self) -> bool {
        self.opened && self.base != DROP && self.come.value < 0.7
    }
    /// What the finger holds has let go of the glass: it is her body from here on, and goes to its place, and the finger is free to slide on to one of the four.
    fn parts(&mut self, x: f32, y: f32, still: bool) -> Did {
        let Some(p) = self.pull.take() else { return Did::Nothing };
        (self.on, self.chose, self.means) = (true, None, None);
        (self.base, self.foot) = (p.head(), (p.foot(), p.ring()));
        self.come.set(0.0);
        self.sits.set(1.0);
        for m in [&mut self.come, &mut self.page] {
            if still { m.set(1.0) } else { m.aim(1.0) }
        }
        (self.finger, self.opened) = (Some((x, y)), true);
        Did::Comes
    }
    /// It sinks back into the edge, `speed` fast at first (up).
    fn lets_go(&mut self, speed: f32, still: bool) {
        if let Some(p) = &mut self.pull {
            p.held = false;
            p.high.to(-PAST, speed);
            if still || p.at() == 0.0 {
                self.pull = None;
                self.page.set(0.0);
            }
        }
        self.finger = None;
    }
    /// It is let go of: on one, or on her ring, that is chosen; beside the black, or thrown down, it goes; anywhere else on the black nothing happens. The finger that opened it
    /// may let go where it came down: then it stays open.
    pub fn up(&mut self, x: f32, y: f32, down_speed: f32, lost: bool, still: bool) -> Did {
        if let Some(p) = self.pull.filter(|p| p.held) {
            if !lost && down_speed < -THROWN && p.at() > THROWN_FROM {
                let did = self.parts(x, y, still);
                (self.finger, self.opened) = (None, false);
                return did;
            }
            let at = self.finger.unwrap_or((x, y));
            let touched = !lost && p.from.1 == 0.0 && (x - at.0).hypot(y - at.1) < 2.0 * PULLS;
            self.lets_go(if lost { 0.0 } else { -down_speed }, still);
            return if touched { Did::Touched(at.0, at.1) } else { Did::Nothing };
        }
        self.gives.aim(0.0);
        let Some((x0, y0)) = self.finger.take() else { return Did::Nothing };
        let opened = std::mem::take(&mut self.opened);
        if lost {
            return self.mean(None);
        }
        let moved = (x - x0).hypot(y - y0) > 12.0;
        if down_speed > 480.0 && moved {
            self.goes(still);
            return Did::Goes;
        }
        // (nor does the one that pulled it up mean what lies on its way: before the four are there, or thrown)
        if opened && (!moved || self.base != DROP && (down_speed < -THROWN || self.come.value < 0.7)) {
            return self.mean(None);
        }
        if let Some(i) = Self::near(x, y) {
            return self.choose(i, still);
        }
        if (x - HER.0).hypot(y - HER.1) < ON_HER && !moved {
            return self.choose(0, still);
        }
        self.mean(None);
        if self.liquid().at(x, y) > BESIDE && !moved {
            self.goes(still);
            return Did::Goes;
        }
        Did::Nothing
    }

    /// `now`: her ring goes by the clock. (It went by `dt`, which after every rest is one picture's: between two of its own pictures it was half as fast as it is.)
    pub fn step(&mut self, dt: f32, now: f64) {
        self.clock = now;
        // (all of it by the spring's own two poles, the way it went when it was good; to the last hair, so that nothing is left to jump)
        self.sits.step_loose(dt, if self.sits.target == 0.0 { &SINKS } else { &RISES }, HAIR);
        if !self.is() {
            return;
        }
        self.her.advance_to(self.clock);
        self.gives.step_loose(dt, &GIVES, 0.002);
        if let Some(p) = self.pull.as_mut().filter(|p| !p.held) {
            p.high.step(dt, &SINKS_BACK, 0.3);
            self.page.set(p.page());
            if p.at() == 0.0 {
                self.pull = None;
            }
        }
        if !self.on {
            return;
        }
        let back = self.come.target == 0.0;
        self.come.step_loose(dt, if back { &GOES } else { &COMES }, HAIR);
        self.page.step_loose(dt, &PAGE, 0.004);
        self.all.step_loose(dt, &ALL, 0.001);
        for m in &mut self.swell {
            m.step_loose(dt, &SWELLS, 5.0 * HAIR);
        }
        if self.come.value > 0.998 {
            // (she is in her place: from here she goes back the way she always goes)
            (self.base, self.foot) = (DROP, (0.0, 1.0));
        }
        if back && self.come.value < 0.004 && self.page.value < 0.004 {
            self.on = false;
            for m in [&mut self.come, &mut self.page].into_iter().chain(&mut self.swell) {
                m.set(0.0);
            }
        }
    }
    pub fn moving(&self) -> bool {
        self.next.is_some() && !self.on || self.sits.moving() || self.gives.moving() || self.pull.is_some_and(|p| p.high.moving()) || self.on && (self.come.moving() || self.page.moving() || self.all.moving() || self.swell.iter().any(Motion::moving))
    }
    /// One was chosen: the black is on its way over all of the glass, and what is opened waits under it.
    pub fn runs(&self) -> bool {
        self.on && self.chose.is_some()
    }
    /// All of the glass is black.
    pub fn covers(&self) -> bool {
        self.on && self.all.value > 0.985
    }

    /// Its shape now (v21/thumb21.js).
    pub fn liquid(&self) -> Liquid {
        let mix = |a: f32, b: f32, k: f32| a + (b - a) * k;
        if let Some(p) = &self.pull {
            let (x, y, r) = p.head();
            let mut l = Liquid::new(Part::disc(x, y, r), 60.0);
            if p.foot() > 0.4 {
                l.add(Part::edge(Side::Foot, |_| 0.0).runs(p.foot(), p.foot()));
            }
            return l;
        }
        let is = self.is_what();
        let (x0, mut y0, mut r0) = self.base;
        let (u, f, under) = (self.come.value.clamp(0.0, 1.0), self.all.value.clamp(0.0, 1.0), self.under());
        let k = lands(u);
        // (what it is at rest turns into her own body while that is small)
        let (mut corner, mut turns) = (None, 0.0);
        match is {
            Is::Drop => (y0, r0) = (y0 + SITS_LOW + 3.0 * self.gives.value, 26.0),
            // (never a dot in the middle of her ring, which would be an eye: the black is as large as that from the first moment, and there by and by)
            Is::Bare => r0 *= 0.56 + 0.44 * soft(u / 0.24),
            Is::Tile => {
                let g = soft(u / 0.34);
                (r0, corner) = (22.0, (g < 1.0).then_some((16.0, 2.4 - 0.4 * g)));
                turns = g;
            }
            Is::Round | Is::Hole => {}
        }
        let (bx, by, bw, bh) = BODY;
        let (in_, give) = (under * UNDER, if is == Is::Round || is == Is::Hole { 3.0 * self.gives.value } else { 0.0 });
        let y = mix(mix(y0, by, k) + in_, 400.0, f);
        let bx = mix(x0, bx, k);
        let (w, h) = (mix(mix(2.0 * r0, bw, k), 400.0, f) - give, mix(mix(2.0 * r0, bh, k), 872.0, f) - give);
        let body = match corner {
            _ if is == Is::Bare && self.fills() == 0.0 => Part::disc(bx, y, -4.0),
            Some((round, bend)) => Part::pill_bent(bx, y, w, h, mix(round, h / 2.0, turns), bend),
            None => Part::pill_bent(bx, y, w, h, mix(h / 2.0, 50.0, f), mix(2.0, 2.64, f)),
        };
        let mut l = Liquid::new(body, 60.0);
        // (as it runs over the glass the round of each stays until the body has grown past it: the black only gets more, and none of the words is cut by it as it goes)
        let there = parts(u) * (1.0 - smooth(0.86, 0.98, f));
        if there > 0.02 {
            let soft = SOFT * (0.3 + there).min(1.0);
            for (i, ((x, ay), m)) in AT.into_iter().zip(&self.swell).enumerate() {
                let ((r, out, down), side) = round_of(i);
                let size = mix(0.5, 1.0, there) * (1.0 + 0.09 * m.value);
                l.add(Part::disc(mix(bx, x + side * out, there), mix(y + 4.0, ay + down - RISES_BY * m.value, there), r * size).runs(soft, soft));
            }
        }
        // (it comes out of the glass's edge, and goes into it, as one liquid with that; and once it is under it nothing of it creeps along there: for ten pictures a thin black line was left)
        let holds = 44.0 * smooth(0.02, 0.3, under) * (1.0 - smooth(0.74, 0.92, under));
        // (and what was pulled up lets go of it as it opens)
        let holds = holds.max(self.foot.0 * (1.0 - smooth(0.0, 0.3, u)));
        // (a drop is one with it as long as it rests)
        let stands = if is == Is::Drop { 1.0 - smooth(0.0, 0.34, u) } else { 0.0 };
        let (holds, sunk) = if stands > 0.02 { ((58.0 + 10.0 * self.gives.value) * stands * (1.0 - smooth(0.74, 0.92, under)), 26.0 * (1.0 - stands)) } else { (holds, 0.0) };
        if holds > 0.4 && f < 0.02 && !matches!(is, Is::Bare | Is::Tile) {
            l.add(Part::edge(Side::Foot, |_| -sunk).runs(holds, holds));
        }
        l
    }

    /// How much of its light the page behind it keeps, of 256: a light one four fifths, a dark one (`night`) a little more than half, as behind all that lies over a page (faceplate/afar.rs). (It is composed anew wherever that is another: so it goes in whole steps, and none is lost on a hair.)
    pub fn keeps(&self, night: bool) -> i32 {
        let k = if self.on || self.pull.is_some() { self.page.value.clamp(0.0, 1.0) } else { 0.0 };
        afar::keeps(k, night)
    }
    /// How much of anything larger than her drop is out there, 0 to 1: as much as there is of the shade.
    pub fn out(&self) -> f32 {
        if self.on || self.pull.is_some() { self.page.value.clamp(0.0, 1.0) } else { 0.0 }
    }
    /// The first row anything of it is in (device pixels).
    pub fn first_row(&self) -> i32 {
        if self.is() { self.top.max(0) } else { 1600 }
    }
    /// Where a finger is hers while she sits there, or may be pulled up.
    pub fn grip(&self) -> [i32; 4] {
        if self.below && !self.on {
            return [0, ((800.0 - FROM_BELOW.max(self.pull.map_or(0.0, |p| p.at() + 10.0))) * SCALE) as i32, 720, 1600];
        }
        if !self.sits() {
            return [0; 4];
        }
        [((DROP.0 - ON_DROP) * SCALE) as i32, ((DROP.1 - ON_DROP) * SCALE) as i32, ((DROP.0 + ON_DROP) * SCALE) as i32, 1600]
    }

    /// What of the glass has to be drawn again (device pixels). `beaten`: her ring turned a little.
    pub fn changed(&mut self, beaten: bool) -> Rect {
        // (exactly: the last hair of its way was none, and as long as her ring turned its edge changed between the picture before that and the one after it)
        let q = |m: &Motion| m.value.to_bits() as i32;
        let pull = self.pull.map_or([0; 3], |p| [p.high.value.to_bits() as i32, p.x.to_bits() as i32, 1]);
        let now = self.is().then(|| {
            let mut all = [0; 13];
            all[..9].copy_from_slice(&[pull[0], pull[1], pull[2], q(&self.come), q(&self.all), q(&self.sits), q(&self.gives), self.means.map_or(-1, |i| i as i32), i32::from(self.on)]);
            all[9..].iter_mut().zip(&self.swell).for_each(|(to, m)| *to = q(m));
            all
        });
        if now != self.drawn {
            let gap = if self.is_what() == Is::Tile { GAP * self.beside() } else { 0.0 };
            let top = if self.is() { ((self.liquid().bounds()[1] - 1.0 - gap) * SCALE).floor().clamp(0.0, 1600.0) as i32 } else { 1600 };
            // (and as far as what is round it)
            let top = if self.is() && matches!(self.is_what(), Is::Bare | Is::Tile) { top.min(((self.ring_at().1 - 29.0) * SCALE) as i32) } else { top };
            let from = top.min(self.top);
            (self.drawn, self.top) = (now, top);
            return if from < 1600 { Rect::new(0, from, 720, 1600) } else { Rect::new(0, 0, 0, 0) };
        }
        let (x, y) = self.ring_at();
        let (x, y) = ((x * SCALE) as i32, (y * SCALE) as i32);
        if self.lives() && beaten && self.all.value < 0.3 {
            // (and as far as what she lights, where that is seen)
            let half = if self.glows() > 0.0 { lit::half(self.is_what()) } else { RING_HALF };
            Rect::new(x - half, y - half, x + half, (y + half).min(1600))
        } else { Rect::new(0, 0, 0, 0) }
    }
    /// How much of its way out of the glass's foot it still has before it, 0 to 1: it lands as all of it does.
    fn under(&self) -> f32 {
        1.0 - lands(self.sits.value)
    }
    /// Where her ring is (for a test).
    #[cfg(test)]
    pub fn lamp_at(&self) -> (f32, f32) {
        self.ring_at()
    }
    /// Where her soft light is (for a test).
    #[cfg(test)]
    pub fn lamp(&self) -> f32 {
        self.her.lamp()
    }
    /// Where its round is now (for a test).
    #[cfg(test)]
    fn round_at(&self, i: usize) -> (f32, f32) {
        let mix = |a: f32, b: f32, k: f32| a + (b - a) * k;
        let ((_, out, down), side) = round_of(i);
        let (u, (x, y)) = (self.come.value, AT[i]);
        let (there, k) = (parts(u), lands(u));
        (mix(mix(self.base.0, BODY.0, k), x + side * out, there), mix(mix(self.base.1, BODY.1, k) + self.under() * UNDER + 4.0, y + down, there))
    }
    /// Where one of the four stands now: from her ring to its place.
    fn stands(&self, i: usize) -> (f32, f32) {
        let (k, (x, y), from) = (parts(self.come.value), AT[i], self.ring_at().0);
        (from + (x - from) * k, y + LOWER * (1.0 - k) + self.under() * UNDER - RISES_BY * self.swell[i].value)
    }
    /// What the button is, as long as she sits in it or opens out of it.
    fn is_what(&self) -> Is {
        self.lit.filter(|_| self.pull.is_none() && self.base == DROP).map_or(Is::Round, |l| l.is)
    }
    /// How much of what is round it at rest is still there: a tile's gap, her dust on the page.
    fn beside(&self) -> f32 {
        1.0 - soft(self.come.value / 0.3)
    }
    /// How much of the black there is where only she was.
    fn fills(&self) -> f32 {
        soft(self.come.value / 0.10)
    }
    /// How large her ring is, and how much of it one sees.
    fn her_size(&self) -> (f32, f32) {
        let (u, mix) = (self.come.value, |a: f32, b: f32, k: f32| a + (b - a) * k);
        match self.is_what() {
            Is::Bare => (mix(47.0, HER.2, lands(u)), 1.0),
            Is::Hole => { let up = self.gives.value; (mix(33.0 + 8.0 * up, HER.2, soft(u / 0.4)), mix(0.62 + 0.38 * up, 1.0, soft(u / 0.3))) }
            _ => (HER.2, 1.0),
        }
    }
    /// How much of what she lights there is: all of it in the drop, none once she opens (or is pulled up from below: then she is no drop).
    fn glows(&self) -> f32 {
        if self.lit.is_some() && self.pull.is_none() && self.base == DROP { 1.0 - smooth(0.0, 0.45, self.come.value) } else { 0.0 }
    }
    /// The middle of her ring.
    fn ring_at(&self) -> (f32, f32) {
        if let Some(p) = &self.pull {
            let (x, y, _) = p.head();
            return (x, y);
        }
        let ((x, mut y, _), k) = (self.base, lands(self.come.value));
        if self.is_what() == Is::Drop {
            y += SITS_LOW - 1.0 + 3.0 * self.gives.value;
        }
        (x + (HER.0 - x) * k, y + (HER.1 - y) * k + self.under() * UNDER)
    }
    /// What stands in it, on black: the four, each a sign and its word under it, and her ring. As much of it is there as there is black round it.
    pub fn draw(&self, within: &mut Within, r: Rect) {
        let Within { cv, four, lit: light } = within;
        let r = r.offset(0, -FROM).intersect(cv.bounds());
        if !self.is() || r.is_empty() {
            return;
        }
        cv.set_clip(r);
        let (u, gone) = (self.come.value, 1.0 - smooth(0.0, 0.3, self.all.value));
        // (in one of the looks she sits in grey: that is black again before there is anything else in it)
        let (ground, ink) = self.lit.filter(|_| self.glows() > 0.0).map_or((0.0, 1.0), |l| l.ground(self.page_is.night, smooth(0.0, 0.45, u)));
        let is = self.is_what();
        // (a tile has the tone of Home's, a little deeper under a finger, and her dust their ink)
        let (paper, dusts) = if is == Is::Tile && self.glows() > 0.0 {
            let Page { tile, ink, .. } = self.page_is;
            {
                // (she is in the ink that stands out from it, and never as grey as that: there was one picture in which she was not to be seen)
                let opens = soft(u / 0.20);
                let paper = violet::mix(violet::mix(tile, ink, 0.05 * self.gives.value), BLACK, opens) | BLACK;
                (paper, if paper >> 8 & 255 > 0x78 { ink } else { dark::WHITE } | BLACK)
            }
        } else {
            (lit::grey(ground), if ink == 1.0 { dark::WHITE } else { lit::grey(ink) })
        };
        cv.fill(r, paper);
        let up = -(FROM as f32) / SCALE;
        let there = smooth(0.6, 1.0, u) * gone;
        if there > 0.01 {
            for (i, own) in four.iter().enumerate() {
                let (x, y) = self.stands(i);
                own.lay(cv, [(x - AT[i].0) * SCALE, (y - AT[i].1) * SCALE], there, violet::mix(dark::WORDS, dark::WHITE, self.swell[i].value.clamp(0.0, 1.0)));
            }
        }
        let hers = match &self.pull {
            Some(p) => p.ring(),
            None => smooth(0.2, 0.8, self.sits.value) * gone * (self.foot.1 + (1.0 - self.foot.1) * smooth(0.0, 0.3, u)),
        };
        if self.glows() * hers > 0.004 && self.lit.is_some_and(|l| l.is_lit()) {
            let ((x, y), come) = (self.ring_at(), smooth(0.2, 0.8, self.sits.value));
            // (at rest it is worked out once; as she comes, is pressed or opens the rim goes with the black, and is gone before that has grown)
            let rests = u == 0.0 && self.sits.value == 1.0 && self.gives.value == 0.0;
            let black = (!rests).then(|| self.liquid());
            let moves = black.as_ref().map(|black| lit::Moves { pressed: self.gives.value, pool: self.glows() * come, rim: (1.0 - smooth(0.0, 0.14, u)) * smooth(0.55, 1.0, self.sits.value), cut: (1.0 - 0.55 * self.gives.value) * self.beside(), black });
            if let Some(look) = self.lit {
                light.take_if(|l| !l.is(look, self.page_is.night));
                light.get_or_insert_with(|| {
                    // (as it stands at rest)
                    let rests = Thumb { lit: self.lit, sits: Motion::at(1.0), ..Thumb::default() };
                    let (black, (hx, hy)) = (rests.liquid(), rests.ring_at());
                    Lit::new(look, self.page_is.night, |x, y| -black.at(hx + x, hy + y))
                }).draw(cv, (x * SCALE, (y + up) * SCALE), self.her.lamp(), FROM as f32, ground, moves);
            }
        }
        if hers > 0.01 {
            let (x, y) = self.ring_at();
            let (size, seen) = self.her_size();
            self.her.draw(cv, x, y + up, size, violet::mix(paper, dusts, hers * seen) | BLACK);
        }
        cv.reset_clip();
    }
    /// It lies over whatever is in the edge's picture (premultiplied), within `r`.
    pub fn lay(&self, cv: &Canvas, out: &mut [Color], r: Rect) {
        if !self.is() || r.y1 <= self.top {
            return;
        }
        let (is, liquid) = (self.is_what(), self.liquid());
        // (the gap round a tile: the page's own ground, as between Home's)
        if is == Is::Tile && self.beside() > 0.01 {
            let mut gap = self.liquid();
            gap.grown = GAP * self.beside();
            crate::beside::lay_in(&gap, &Canvas::new(1, 1), (0, -9), self.page_is.ground, out, r);
        }
        crate::beside::lay(&liquid, cv, (0, FROM), out, r);
        // (where there is no black yet her dust is on the page, in its ink, as much of that as the picture has white there; and where there is, it is white. Until all of the black is there it is that which more of it is)
        if is == Is::Bare && self.beside() > 0.0 {
            let ((x, y), half, ink, fills) = (self.ring_at(), 68, self.page_is.ink, (self.fills() * 256.0) as u32);
            let on = Rect::new((x * SCALE) as i32 - half, (y * SCALE) as i32 - half, (x * SCALE) as i32 + half, (y * SCALE) as i32 + half).intersect(r).intersect(Rect::new(0, FROM, 720, 1600));
            for y in on.y0..on.y1 {
                for x in on.x0..on.x1 {
                    let (d, there) = (&mut out[(y * 720 + x) as usize], cv.px[((y - FROM) * 720 + x) as usize] & 255);
                    let black = (*d >> 24) * fills >> 8;
                    let dust = if black > 127 { dark::WHITE } else { ink };
                    *d = there + black * (255 - there) / 255 << 24 | [16, 8, 0].map(|n| (dust >> n & 255) * there / 255 << n).into_iter().sum::<u32>();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
