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
    lit::{self, Lit},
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
pub const HOLDS: [(&str, &str, &str); 4] = [("Talk", "mic", "talk"), ("Build", "build", "build"), ("Mod", "pen", "mod"), ("Other", "keys", "write")];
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
    lit: Lit,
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
        Within { cv: Canvas::new(720, (1600 - FROM) as usize), four: four.collect(), lit: Lit::new(DROP.2) }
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
    /// She lights the black she sits in (lit.rs).
    lit: bool,
    /// All of it as it was drawn last: where it reached up to.
    top: i32,
    drawn: Option<[i32; 13]>,
}
impl Default for Thumb {
    fn default() -> Self {
        let still = || Motion::at(0.0);
        Thumb { sits: still(), on: false, come: still(), page: still(), all: still(), swell: [still(); 4], gives: still(), means: None, chose: None, below: false, pull: None, base: DROP, foot: (0.0, 1.0), finger: None, opened: false, her: ring::Ring::settled(ring::TALK_POINTS, ring::Mode::Sits, 0.0), clock: 0.0, lit: false, top: 1600, drawn: None }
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
        let to = if there || self.on && self.come.target > 0.0 { 1.0 } else { 0.0 };
        if self.sits.target == to || self.chose.is_some() {
            return;
        }
        if still { self.sits.set(to) } else { self.sits.aim(to) }
    }
    /// From now on she lights the black she sits in, or does not.
    pub fn lights(&mut self, lit: bool) {
        if std::mem::replace(&mut self.lit, lit) != lit {
            self.drawn = None;
        }
    }
    /// She is there, and her ring moves: so many pictures of it a second are wanted (`BEAT`). Not for somebody who wants less movement.
    pub fn lives(&self) -> bool {
        self.is() && ring::moving(ring::Mode::Sits)
    }
    /// All of it is gone at once, the drop too.
    pub fn gone(&mut self) {
        let was = std::mem::take(self);
        *self = Thumb { top: was.top, drawn: was.drawn, her: was.her, clock: was.clock, below: was.below, lit: was.lit, ..std::mem::take(self) };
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
        self.sits.moving() || self.gives.moving() || self.pull.is_some_and(|p| p.high.moving()) || self.on && (self.come.moving() || self.page.moving() || self.all.moving() || self.swell.iter().any(Motion::moving))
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
        let (x0, y0, r0) = self.base;
        let (u, f, under) = (self.come.value.clamp(0.0, 1.0), self.all.value.clamp(0.0, 1.0), self.under());
        let k = lands(u);
        let (bx, by, bw, bh) = BODY;
        let (in_, give) = (under * UNDER, 3.0 * self.gives.value);
        let y = mix(mix(y0, by, k) + in_, 400.0, f);
        let bx = mix(x0, bx, k);
        let (w, h) = (mix(mix(2.0 * r0, bw, k), 400.0, f) - give, mix(mix(2.0 * r0, bh, k), 872.0, f) - give);
        let mut l = Liquid::new(Part::pill_bent(bx, y, w, h, mix(h / 2.0, 50.0, f), mix(2.0, 2.64, f)), 60.0);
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
        if holds > 0.4 && f < 0.02 {
            l.add(Part::edge(Side::Foot, |_| 0.0).runs(holds, holds));
        }
        l
    }

    /// How much of its light the page behind it keeps, of 256: a light one four fifths, a dark one (`night`) a little more than half, as behind all that lies over a page (faceplate/afar.rs). (It is composed anew wherever that is another: so it goes in whole steps, and none is lost on a hair.)
    pub fn keeps(&self, night: bool) -> i32 {
        let k = if self.on || self.pull.is_some() { self.page.value.clamp(0.0, 1.0) } else { 0.0 };
        256 - (256.0 * if night { afar::UNDER.1 } else { afar::UNDER.0 } * k).round() as i32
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
            let top = if self.is() { ((self.liquid().bounds()[1] - 1.0) * SCALE).floor().clamp(0.0, 1600.0) as i32 } else { 1600 };
            let from = top.min(self.top);
            (self.drawn, self.top) = (now, top);
            return if from < 1600 { Rect::new(0, from, 720, 1600) } else { Rect::new(0, 0, 0, 0) };
        }
        let (x, y) = self.ring_at();
        let (x, y) = ((x * SCALE) as i32, (y * SCALE) as i32);
        if self.lives() && beaten && self.all.value < 0.3 {
            // (and as far as what she lights, where that is seen)
            let half = if self.glows() > 0.0 { lit::HALF } else { RING_HALF };
            Rect::new(x - half, y - half, x + half, (y + half).min(1600))
        } else { Rect::new(0, 0, 0, 0) }
    }
    /// How much of its way out of the glass's foot it still has before it, 0 to 1: it lands as all of it does.
    fn under(&self) -> f32 {
        1.0 - lands(self.sits.value)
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
    /// How much of what she lights there is: all of it in the drop, none once she opens (or is pulled up from below: then she is no drop).
    fn glows(&self) -> f32 {
        if self.lit && self.pull.is_none() && self.base == DROP { 1.0 - smooth(0.0, 0.45, self.come.value) } else { 0.0 }
    }
    /// The middle of her ring.
    fn ring_at(&self) -> (f32, f32) {
        if let Some(p) = &self.pull {
            let (x, y, _) = p.head();
            return (x, y);
        }
        let ((x, y, _), k) = (self.base, lands(self.come.value));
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
        cv.fill(r, BLACK);
        let (u, gone) = (self.come.value, 1.0 - smooth(0.0, 0.3, self.all.value));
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
        if self.glows() * hers > 0.004 {
            let ((x, y), come) = (self.ring_at(), smooth(0.2, 0.8, self.sits.value));
            // (at rest it is worked out once; as she comes, is pressed or opens the rim goes with the black, and is gone before that has grown)
            let rests = u == 0.0 && self.sits.value == 1.0 && self.gives.value == 0.0;
            let black = (!rests).then(|| self.liquid());
            let moves = black.as_ref().map(|black| lit::Moves { pressed: self.gives.value, pool: self.glows() * come, rim: (1.0 - smooth(0.0, 0.14, u)) * smooth(0.55, 1.0, self.sits.value), black });
            light.draw(cv, (x * SCALE, (y + up) * SCALE), self.her.lamp(), FROM as f32, moves);
        }
        if hers > 0.01 {
            let (x, y) = self.ring_at();
            self.her.draw(cv, x, y + up, HER.2, violet::mix(BLACK, dark::WHITE, hers) | BLACK);
        }
        cv.reset_clip();
    }
    /// It lies over whatever is in the edge's picture (premultiplied), within `r`.
    pub fn lay(&self, cv: &Canvas, out: &mut [Color], r: Rect) {
        if !self.is() || r.y1 <= self.top {
            return;
        }
        crate::beside::lay(&self.liquid(), cv, (0, FROM), out, r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every number the four move by, as they were at midday of 27 December (commit 1eb87779), written out: how far a spring of its two poles is after so many seconds, and where sign and word stand then. `then` so far under the drop's place
    /// she is, `meant` as much the thumb means it.
    fn path_of(i: usize, come: f32, meant: f32) -> (f32, f32) {
        let (x, y) = [(64.5, 681.5), (139.5, 652.0), (220.5, 652.0), (295.5, 681.5)][i];
        // (up by the same curve as across: straight along the spring, as it was, it rose on for twelve pictures after all else stood, `nothing_creeps_once_the_rest_stands`)
        (180.0 + (x - 180.0) * smooth(0.2, 1.0, come), y + 34.0 * (1.0 - smooth(0.2, 1.0, come)) - 5.0 * meant)
    }
    fn after(seconds: f32, response: f32) -> f32 {
        let w = std::f32::consts::TAU / response * seconds;
        1.0 - (1.0 + w) * (-w).exp()
    }
    /// (her ring goes on by itself: only what stands over it is looked at)
    fn words_of(t: &Thumb, w: &mut Within) -> Vec<u8> {
        t.draw(w, Rect::new(0, 0, 720, 1600));
        w.cv.px[..720 * 190].iter().map(|p| *p as u8).collect()
    }
    fn apart(a: &[u8], b: &[u8]) -> u8 {
        a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max().unwrap()
    }

    /// The owner, 28 December: "we had it perfect once, the only problem was some slight pixel shift". Opening, under a thumb that goes from one to the next, let go of and closing, sign and word stand where they stood then, in every picture,
    /// to a twentieth of a pixel; their black goes with them; there is nothing but black behind them; and the last picture that moves is the one that stays: nothing shifts.
    #[test]
    fn they_go_the_way_they_went() {
        let mut within = Within::new(&Typography::load());
        let mut t = Thumb::default();
        t.sit(true, true);
        t.called(false);
        let near = |t: &Thumb, i: usize, is: (f32, f32), what: &str| {
            let at = t.stands(i);
            assert!((at.0 - is.0).abs() < 0.03 && (at.1 - is.1).abs() < 0.03, "{what}: {i} is at {at:?} and was at {is:?}");
        };
        let settles = |t: &mut Thumb, within: &mut Within, what: &str| {
            let mut last = words_of(t, within);
            for n in 0..120 {
                step(t);
                let now = words_of(t, within);
                if !t.moving() {
                    assert!(apart(&now, &last) <= 3, "{what}: the last picture that moves is the one that stays: {}", apart(&now, &last));
                    return now;
                }
                assert!(n < 110, "{what}: it does not end");
                last = now;
            }
            last
        };
        for n in 1..=36 {
            step(&mut t);
            (0..4).for_each(|i| near(&t, i, path_of(i, after(n as f32 / 60.0, 0.50), 0.0), "it opens"));
        }
        let rest = settles(&mut t, &mut within, "it opens");
        (0..4).for_each(|i| assert_eq!(t.stands(i), AT[i]));
        // the thumb comes down on one, and goes on to the next
        assert_eq!(t.down(AT[1].0 + 12.0, AT[1].1 + 9.0), Did::Meant);
        let foot = |t: &Thumb, i: usize| (0..200).map(|k| AT[i].1 - 60.0 + k as f32 * 0.1).find(|y| t.liquid().at(AT[i].0, *y) < 0.0).unwrap();
        let black = foot(&t, 1);
        for n in 1..=20 {
            step(&mut t);
            near(&t, 1, path_of(1, 1.0, after(n as f32 / 60.0, 0.22)), "it is meant");
            [0, 2, 3].into_iter().for_each(|i| assert_eq!(t.stands(i), AT[i], "the others stand"));
        }
        assert!((6.0..10.0).contains(&(black - foot(&t, 1))), "its black swells and rises with it: {}", black - foot(&t, 1));
        let meant = settles(&mut t, &mut within, "it is meant");
        // (white it is, a little lighter than the others; and behind it there is nothing but black)
        let (x, y) = ((AT[1].0 * SCALE) as usize, (AT[1].1 * SCALE) as usize - FROM as usize);
        let round = |px: &[u8], far: usize| (0..40).map(|k| (k as f32 * 9.0).to_radians().sin_cos()).map(|(s, c)| px[(y as f32 + far as f32 * s) as usize * 720 + (x as f32 + far as f32 * c) as usize]).max().unwrap();
        assert!((60..68).all(|far| round(&meant, far) == 0), "nothing lies behind it");
        assert_eq!(t.moved(AT[2].0 - 9.0, AT[2].1 + 6.0, false), Did::Meant);
        for n in 1..=20 {
            step(&mut t);
            let k = after(n as f32 / 60.0, 0.22);
            near(&t, 2, path_of(2, 1.0, k), "the thumb goes on");
            near(&t, 1, path_of(1, 1.0, 1.0 - k), "the thumb goes on");
        }
        t.moved(180.0, 540.0, false);
        assert!(settles(&mut t, &mut within, "beside them") == rest, "beside them everything is as it was");
        t.goes(false);
        for n in 1..=24 {
            step(&mut t);
            (0..4).for_each(|i| near(&t, i, path_of(i, 1.0 - after(n as f32 / 60.0, 0.40), 0.0), "it closes"));
        }
    }

    fn step(t: &mut Thumb) {
        t.step(1.0 / 60.0, t.clock + 1.0 / 60.0);
    }
    fn run(t: &mut Thumb, frames: usize) {
        (0..frames).for_each(|_| step(t));
    }

    /// How far each part of it still is from where it rests (device pixels): the outer and the inner sign across and up, their rounds, her ring, and the black where one sees it: over a sign, beside an outer one, at its side below, and its foot.
    const PARTS_OF_IT: [&str; 9] = ["sign x", "sign y", "round x", "round y", "ring", "black over", "black beside", "black's side", "foot"];
    fn places(t: &Thumb) -> [f32; 9] {
        let l = t.liquid();
        // (from inside the black straight out to its edge, to a hundredth of a point)
        let edge = |x: f32, y: f32, (dx, dy): (f32, f32)| {
            let (mut a, mut b) = (0.0f32, 120.0f32);
            for _ in 0..16 {
                let m = 0.5 * (a + b);
                if l.at(x + dx * m, y + dy * m) < 0.0 { a = m } else { b = m }
            }
            a
        };
        let ((x0, y0), (rx, ry)) = (t.stands(0), t.round_at(0));
        [x0, y0, rx, ry, t.ring_at().1, edge(AT[1].0, AT[1].1, (0.0, -1.0)), edge(AT[0].0 + 10.0, AT[0].1, (-1.0, 0.0)), edge(180.0, 762.0, (1.0, 0.0)), edge(180.0, 750.0, (0.0, 1.0))].map(|v| v * SCALE)
    }

    /// **Nothing creeps on once the rest stands** (28 December 2026, the owner: "eventually all icons settle on their position; on the last few frames where they should be settling they then shift up weirdly"). Sign and word came up straight
    /// along the spring, and across, with their rounds, by a curve that has no speed left at its end: for some twelve pictures they crept up by the last one and a half pixels in a black that stood. All of it lands by one progress now. As it opens and
    /// as it closes: no part has more than a third of a pixel to go once half of them have less than a tenth.
    #[test]
    fn nothing_creeps_once_the_rest_stands() {
        let show = std::env::var_os("THUMB_SHOW").is_some();
        // (from the drop on Home; back into it; and out of the glass's foot, in an application)
        for (what, sits, closes) in [("opens", true, false), ("closes", true, true), ("comes", false, false)] {
            let mut t = Thumb::default();
            t.sit(sits, true);
            t.called(closes);
            if closes {
                t.goes(false);
            }
            let mut all = vec![places(&t)];
            while t.moving() {
                step(&mut t);
                all.push(places(&t));
            }
            let rest = all[all.len() - 1];
            // (what is not seen may go as it likes: closing, sign and round are gone long before the drop stands)
            let parts: Vec<usize> = if closes { vec![4, 7, 8] } else { (0..9).collect() };
            let far: Vec<Vec<f32>> = all.iter().map(|p| parts.iter().map(|i| (p[*i] - rest[*i]).abs()).collect()).collect();
            let from = far.iter().position(|f| f.iter().all(|v| *v < 9.0)).unwrap();
            if show {
                println!("{what}: {:?}", parts.iter().map(|i| PARTS_OF_IT[*i]).collect::<Vec<_>>());
                far.iter().enumerate().skip(from).take(25).for_each(|(n, f)| println!("{n:3} {}", f.iter().map(|v| format!("{v:6.2}")).collect::<String>()));
            }
            for (n, f) in far.iter().enumerate() {
                let (last, most) = f.iter().copied().enumerate().fold((0, 0.0f32), |a, b| if b.1 > a.1 { b } else { a });
                let stand = f.iter().filter(|v| **v < 0.1).count();
                assert!(2 * stand < f.len() || most <= 0.35, "{what}, picture {n}: {} has {most} pixels to go, and {stand} of {} stand", PARTS_OF_IT[parts[last]], f.len());
            }
            // (to half a pixel each: the signs are up no later than they are apart)
            if !closes {
                let stands = |i: usize| far.iter().rposition(|f| f[i] > 0.5).unwrap();
                let (first, last) = (parts.iter().map(|i| stands(*i)).min().unwrap(), parts.iter().map(|i| stands(*i)).max().unwrap());
                assert!(stands(1) <= stands(0) && stands(1) <= stands(2), "the signs do not rise once they stand across: {} and {}", stands(1), stands(0));
                if show {
                    println!("half a pixel: the first after {first}, the last after {last}");
                }
            }
        }
    }

    /// For the canvas (THUMB_FILM=DIR): the thumb on its way over the four, a picture for each eighth point or so, and none of them under it.
    #[test]
    fn a_film_of_a_thumb_over_the_four() {
        let Some(dir) = std::env::var_os("THUMB_FILM") else { return };
        let (mut within, all) = (Within::new(&Typography::load()), Rect::new(0, 0, 720, 1600));
        for n in 0..=46 {
            let mut t = Thumb::default();
            t.called(true);
            t.step(1.0 / 60.0, 1.0);
            if n > 0 {
                let x = 40.0 + 280.0 * (n - 1) as f32 / 45.0;
                let y = 864.0 - (216.0f32.powi(2) - (x - 180.0).powi(2)).sqrt();
                t.down(x, y + 6.0);
                run(&mut t, 60);
            }
            t.changed(true);
            t.draw(&mut within, all);
            let mut out = vec![0; 720 * 1600];
            t.lay(&within.cv, &mut out, all);
            let mut raw = b"P6 720 480 255\n".to_vec();
            raw.extend(out[1120 * 720..].iter().flat_map(|c| [16, 8, 0].map(|s| ((c >> s & 255) + 0xD4 * (255 - (c >> 24)) / 255).min(255) as u8)));
            std::fs::write(std::path::Path::new(&dir).join(format!("four-{n:02}.ppm")), raw).unwrap();
        }
    }

    /// It rises out of the foot, holds four things that all lie in the black with room round them, and goes back the way it came; it is one body from the first moment to the last.
    #[test]
    fn one_body_with_four_things_in_it() {
        let mut t = Thumb::default();
        assert!(t.called(false) && t.on());
        let mut was = 900.0;
        for i in 0..70 {
            step(&mut t);
            let top = t.liquid().bounds()[1];
            assert!(top <= was + 0.6, "picture {i}: it only rises, {top} after {was}");
            was = top;
            // (over the middle there is one piece of black from its top to its foot)
            let l = t.liquid();
            let inside: Vec<bool> = (500..800).map(|y| l.at(180.0, y as f32) < 0.0).collect();
            assert!(inside.windows(2).filter(|w| w[0] != w[1]).count() <= 2, "picture {i}: it is in two pieces");
        }
        let l = t.liquid();
        for ((x, y), (word, ..)) in AT.into_iter().zip(HOLDS) {
            for (dx, dy) in [(-20.0, -23.0), (20.0, -23.0), (-20.0, 22.0), (20.0, 22.0)] {
                assert!(l.at(x + dx, y + dy) < -4.0, "{word} has room: {}", l.at(x + dx, y + dy));
            }
        }
        assert!(l.at(180.0, HER.1 + 16.0) < -16.0 && l.at(180.0, 790.0) > 2.0, "her ring has room, and it has let go of the glass");
        t.goes(false);
        run(&mut t, 60);
        assert!(!t.on() && !t.moving());
    }

    /// The four stand evenly: their middles on one arc, as far from one to the next; each sign as far over its word; and as much black round every one of them, and under her ring, as round the others.
    #[test]
    fn the_four_stand_evenly() {
        let apart: Vec<f32> = AT.windows(2).map(|w| (w[1].0 - w[0].0).hypot(w[1].1 - w[0].1)).collect();
        assert!(apart.iter().all(|d| (d - apart[0]).abs() < 0.6) && AT.iter().all(|(x, y)| ((x - 180.0).hypot(y - 864.0) - 216.0).abs() < 0.6), "{apart:?}");
        let mut t = Thumb::default();
        t.called(true);
        let l = t.liquid();
        let within = Within::new(&Typography::load());
        // (from a place in the black straight to its edge, whichever way is nearest)
        let far = |x: f32, y: f32| (0..60).map(|a| (a as f32 * 6.0).to_radians().sin_cos()).map(|(s, c)| (0..140).map(|n| n as f32 / 2.0).find(|n| l.at(x + c * n, y + s * n) > 0.0).unwrap_or(70.0)).fold(f32::MAX, f32::min);
        let mut gaps = Vec::new();
        for ((x, _), of) in AT.into_iter().zip(&within.four) {
            let (mut cv, room) = (Canvas::new(720, (1600 - FROM) as usize), of.room());
            of.lay(&mut cv, [0.0; 2], 1.0, dark::WHITE);
            let (w, h) = (room.width() as usize, room.height() as usize);
            let lit = |px: usize, py: usize| cv.px[(room.y0 as usize + py) * 720 + room.x0 as usize + px] & 255 > 0x80;
            let rows: Vec<usize> = (0..h).filter(|&py| (0..w).any(|px| lit(px, py))).collect();
            // (the row between the sign and the word)
            let gap = rows.windows(2).max_by_key(|w| w[1] - w[0]).unwrap();
            gaps.push((gap[1] - gap[0]) as f32 / SCALE);
            let mut least = f32::MAX;
            for &py in &rows {
                let all: Vec<usize> = (0..w).filter(|&px| lit(px, py)).collect();
                for px in [all[0], all[all.len() - 1]] {
                    least = least.min(far((room.x0 as f32 + px as f32) / SCALE, (room.y0 + FROM) as f32 / SCALE + py as f32 / SCALE));
                }
            }
            // (24 round three of them; the microphone and "Talk" are narrower than the others, and all of it is as wide left as right)
            assert!((23.0..26.6).contains(&least), "{least} of black round what stands at {x}");
        }
        assert!(gaps.iter().all(|g| (g - gaps[0]).abs() <= 1.5), "from sign to word: {gaps:?}");
        let under = far(HER.0, HER.1 + 0.33 * HER.2);
        assert!((22.0..26.6).contains(&under), "{under} under her ring");
        // (and what a finger can take is 52 by 52 at least)
        assert!(NEAR >= 26.0 && ON_DROP >= 26.0 && apart[0] >= 52.0);
    }

    /// The thumb slides: the nearest one swells, each is felt once; let go on one it is chosen, and the black runs over all of the glass.
    #[test]
    fn a_thumb_slides_to_one_and_lets_go() {
        let mut t = Thumb::default();
        t.called(false);
        run(&mut t, 60);
        assert_eq!(t.down(180.0, 760.0), Did::Nothing);
        let mut felt = Vec::new();
        for i in 0..=40 {
            let k = i as f32 / 40.0;
            if t.moved(180.0 + 116.0 * k, 760.0 - 90.0 * k, false) == Did::Meant {
                felt.push(t.means.unwrap());
            }
            step(&mut t);
        }
        assert!(felt.last() == Some(&3) && felt.len() <= 2, "{felt:?}");
        assert_eq!(t.up(296.0, 670.0, 0.0, false, false), Did::Chose(3));
        let mut n = 0;
        while !t.covers() {
            step(&mut t);
            n += 1;
            assert!(n < 80);
        }
        assert!((25..70).contains(&n), "{n}");
        let l = t.liquid();
        assert!([(2.0, 60.0), (358.0, 60.0), (180.0, 1.0), (180.0, 799.0), (2.0, 740.0)].iter().all(|p| l.at(p.0, p.1) < 0.0), "all of the glass");
        // nothing that comes after changes that
        assert!(t.down(20.0, 100.0) == Did::Nothing && t.up(20.0, 100.0, 0.0, false, false) == Did::Nothing);
    }

    /// Her ring is Talk; beside the black it goes, on the black between them nothing happens; thrown down it goes.
    #[test]
    fn beside_it_it_goes() {
        let mut t = Thumb::default();
        let opened = |t: &mut Thumb| {
            *t = Thumb::default();
            t.called(false);
            run(t, 60);
        };
        opened(&mut t);
        t.down(184.0, 750.0);
        assert_eq!(t.up(184.0, 750.0, 0.0, false, false), Did::Chose(0));
        opened(&mut t);
        t.down(180.0, 200.0);
        assert_eq!(t.up(180.0, 200.0, 0.0, false, false), Did::Goes);
        opened(&mut t);
        t.down(180.0, 706.0);
        assert_eq!(t.up(180.0, 706.0, 0.0, false, false), Did::Nothing);
        assert!(t.on() && t.come.target == 1.0);
        t.down(180.0, 700.0);
        t.moved(180.0, 780.0, false);
        assert_eq!(t.up(180.0, 790.0, 900.0, false, false), Did::Goes);
        // held once more it goes too, and with less movement it is there at once
        opened(&mut t);
        assert!(!t.called(false));
        let mut still = Thumb::default();
        still.called(true);
        assert!(!still.moving() && still.liquid().at(180.0, 720.0) < 0.0);
    }
}
