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
//! **What stands in the open body never moves.** Each of the four signs and its word is drawn once, where it stands, and gets clear there, from out of focus and dark, once there is black all round it; it goes the same way. (They
//! rose with the black, by whole pixels in the end: "the talk, build, mod, other icons and text have at the end a weird pixel shift animation that I want to fix", the owner, the same evening.)
//!
//! It is the liquid of the branches (violet::faceplate::branch): a body and four round shapes that run into each other and into the glass's edge, until it lets go of that. Nothing here knows the
//! screen or the system: edge.rs asks it, and does what was chosen.
use crate::{
    draw::{words, BLACK, T14},
    signs,
};
use violet::{
    faceplate::{
        afar,
        branch::{smooth, Liquid, Part, Side},
        dark, focus, ring,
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
/// So there is as much black round each of the four, 24, and under her ring (`the_four_stand_evenly`).
const ROUND: [(f32, f32, f32); 2] = [(41.4, 0.0, -1.0), (45.0, 0.5, 1.4)];
const SOFT: f32 = 84.0;
const BODY: (f32, f32, f32, f32) = (180.0, 730.0, 156.0, 112.0);
const HER: (f32, f32, f32) = (180.0, 747.5, 41.0);
/// Which of the two rounds one of them has, and which side of the middle it is on.
fn round_of(i: usize) -> ((f32, f32, f32), f32) {
    (ROUND[usize::from(i == 0 || i == AT.len() - 1)], if i < AT.len() / 2 { -1.0 } else { 1.0 })
}
/// Where she sits: the drop's middle, and half its width; and how much lower it is when it has gone into the glass. (14 over the foot, as all that floats there; and she stands between
/// Home's two rows of tiles without touching a name: those of the right one begin at 206. 60 wide she lay on the N of Notes.)
const DROP: (f32, f32, f32) = (180.0, 762.0, 24.0);
const UNDER: f32 = 84.0;
/// From when on, and until when, the four get clear as it opens (a share of its way): there is black round all of them by then.
const CLEARS: (f32, f32) = (0.78, 0.97);
/// A finger this near to the drop's middle is on it.
const ON_DROP: f32 = 42.0;
/// A thumb this near to one means that one; and nearer than this to her ring it is on that.
const NEAR: f32 = 58.0;
const ON_HER: f32 = 34.0;
/// Farther from the black than this a touch is beside it.
const BESIDE: f32 = 10.0;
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

/// What stands in the black, as it is laid; and the four as they stand when she is open, each drawn once: how light every pixel is, clear and at each step out of focus. (Drawn anew with every picture while she opens they took 4 ms
/// of the 17 there are, on the Moto G Play, and just then the page behind goes out of focus.)
pub struct Within {
    pub cv: Canvas,
    four: Vec<[Vec<u8>; OUT_OF_FOCUS.len()]>,
}
/// So far out of focus are the pictures there are of each (points); on its way it lies between two of them.
const OUT_OF_FOCUS: [f32; 4] = [0.0, 1.2, 2.6, 5.0];
/// How much room each of the four has, and where in it is what `AT` says (points).
const ROOM: (f32, f32) = (104.0, 80.0);
const IN_ROOM: (f32, f32) = (52.0, 40.0);
impl Within {
    pub fn new(f: &Typography) -> Within {
        let four = HOLDS.map(|(word, sign, _)| {
            let ((x, y), w) = (IN_ROOM, f.width(T14, word));
            OUT_OF_FOCUS.map(|blur| {
                let mut cv = Canvas::new((ROOM.0 * SCALE) as usize, (ROOM.1 * SCALE) as usize);
                cv.fill(cv.bounds(), BLACK);
                let all = violet::faceplate::bounds(x - 24.0, y - 24.0, 48.0, 48.0);
                focus::soft(&mut cv, all, blur, 1.0, dark::WHITE, |own, dx, dy| {
                    let (dx, dy) = (dx as f32 / SCALE, dy as f32 / SCALE);
                    signs::draw(own, sign, x - 12.0 + dx, y - 23.0 + dy, 24.0, 1.8, dark::WHITE, 0.0);
                    words(own, f, T14, word, x - w / 2.0 + dx, y + 3.0 + dy, w + 4.0, dark::WHITE);
                });
                cv.px.iter().map(|p| (p & 255) as u8).collect()
            })
        });
        Within { cv: Canvas::new(720, (1600 - FROM) as usize), four: four.into() }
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
    /// All of it as it was drawn last: where it reached up to.
    top: i32,
    drawn: Option<[i32; 13]>,
}
impl Default for Thumb {
    fn default() -> Self {
        let still = || Motion::at(0.0);
        Thumb { sits: still(), on: false, come: still(), page: still(), all: still(), swell: [still(); 4], gives: still(), means: None, chose: None, below: false, pull: None, base: DROP, foot: (0.0, 1.0), finger: None, opened: false, her: ring::Ring::settled(ring::TALK_POINTS, ring::Mode::Sits, 0.0), clock: 0.0, top: 1600, drawn: None }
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
    /// She is there, and her ring moves: so many pictures of it a second are wanted (`BEAT`). Not for somebody who wants less movement.
    pub fn lives(&self) -> bool {
        self.is() && ring::moving(ring::Mode::Sits)
    }
    /// All of it is gone at once, the drop too.
    pub fn gone(&mut self) {
        let was = std::mem::take(self);
        *self = Thumb { top: was.top, drawn: was.drawn, her: was.her, clock: was.clock, below: was.below, ..std::mem::take(self) };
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
        self.sits.step(dt, if self.sits.target == 0.0 { &SINKS } else { &RISES }, 0.002);
        if !self.is() {
            return;
        }
        self.her.advance_to(self.clock);
        self.gives.step(dt, &GIVES, 0.01);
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
        self.come.step(dt, if back { &GOES } else { &COMES }, 0.002);
        self.page.step(dt, &PAGE, 0.004);
        self.all.step(dt, &ALL, 0.001);
        for m in &mut self.swell {
            m.step(dt, &SWELLS, 0.004);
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
        let (u, f, s) = (self.come.value.clamp(0.0, 1.04), self.all.value.clamp(0.0, 1.0), self.sits.value.clamp(0.0, 1.0));
        let (bx, by, bw, bh) = BODY;
        let (in_, give) = ((1.0 - s) * UNDER, 3.0 * self.gives.value);
        let y = mix(mix(y0, by, u) + in_, 400.0, f);
        let bx = mix(x0, bx, u.min(1.0));
        let (w, h) = (mix(mix(2.0 * r0, bw, u), 400.0, f) - give, mix(mix(2.0 * r0, bh, u), 872.0, f) - give);
        let mut l = Liquid::new(Part::pill_bent(bx, y, w, h, mix(h / 2.0, 50.0, f), mix(2.0, 2.64, f)), 60.0);
        // (as it runs over the glass the round of each stays until the body has grown past it: the black only gets more, and none of the words is cut by it as it goes)
        let there = smooth(0.12, 1.0, u) * (1.0 - smooth(0.86, 0.98, f));
        if there > 0.02 {
            let soft = SOFT * (0.3 + there).min(1.0);
            for (i, ((x, ay), m)) in AT.into_iter().zip(&self.swell).enumerate() {
                let ((r, out, down), side) = round_of(i);
                let size = mix(0.5, 1.0, there) * (1.0 + 0.09 * m.value);
                l.add(Part::disc(mix(bx, x + side * out, there), mix(y + 4.0, ay + down, there), r * size).runs(soft, soft));
            }
        }
        // (it comes out of the glass's edge, and goes into it, as one liquid with that; and once it is under it nothing of it creeps along there: for ten pictures a thin black line was left)
        let holds = 44.0 * smooth(0.02, 0.3, 1.0 - s) * (1.0 - smooth(0.74, 0.92, 1.0 - s));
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
        let now = self.is().then(|| [pull[0], pull[1], pull[2], q(&self.come), q(&self.all), q(&self.swell[0]), q(&self.swell[1]), q(&self.swell[2]), q(&self.swell[3]), self.means.map_or(-1, |i| i as i32), q(&self.sits), q(&self.gives), i32::from(self.on)]);
        if now != self.drawn {
            let top = if self.is() { ((self.liquid().bounds()[1] - 1.0) * SCALE).floor().clamp(0.0, 1600.0) as i32 } else { 1600 };
            let from = top.min(self.top);
            (self.drawn, self.top) = (now, top);
            return if from < 1600 { Rect::new(0, from, 720, 1600) } else { Rect::new(0, 0, 0, 0) };
        }
        let (x, y) = self.ring_at();
        let (x, y) = ((x * SCALE) as i32, (y * SCALE) as i32);
        if self.lives() && beaten && self.all.value < 0.3 { Rect::new(x - RING_HALF, y - RING_HALF, x + RING_HALF, (y + RING_HALF).min(1600)) } else { Rect::new(0, 0, 0, 0) }
    }
    /// How clear the four are, 0 to 1, and as much of their light they have.
    pub fn clear(&self) -> f32 {
        if self.on { smooth(CLEARS.0, CLEARS.1, self.come.value) } else { 0.0 }
    }
    /// The middle of her ring.
    fn ring_at(&self) -> (f32, f32) {
        if let Some(p) = &self.pull {
            let (x, y, _) = p.head();
            return (x, y);
        }
        let ((x, y, _), u) = (self.base, self.come.value);
        (x + (HER.0 - x) * u.min(1.0), y + (HER.1 - y) * u + (1.0 - self.sits.value) * UNDER)
    }
    /// What stands in it, on black: the four, each a sign and its word under it, and her ring. As much of it is there as there is black round it.
    pub fn draw(&self, within: &mut Within, r: Rect) {
        let Within { cv, four } = within;
        let r = r.offset(0, -FROM).intersect(cv.bounds());
        if !self.is() || r.is_empty() {
            return;
        }
        cv.set_clip(r);
        cv.fill(r, BLACK);
        let (u, gone) = (self.come.value, 1.0 - smooth(0.0, 0.3, self.all.value));
        let up = -(FROM as f32) / SCALE;
        let there = self.clear() * gone;
        if there > 0.004 {
            // (which two of its pictures it lies between, the clearer one first, and how far on its way to the other)
            let blur = OUT_OF_FOCUS[OUT_OF_FOCUS.len() - 1] * (1.0 - there);
            let i = OUT_OF_FOCUS.windows(2).position(|w| blur <= w[1]).unwrap_or(0);
            let k = ((blur - OUT_OF_FOCUS[i]) / (OUT_OF_FOCUS[i + 1] - OUT_OF_FOCUS[i]) * 256.0) as u32;
            let w = (ROOM.0 * SCALE) as usize;
            for (((x, y), m), own) in AT.into_iter().zip(&self.swell).zip(four.iter()) {
                let ink = violet::mix(BLACK, violet::mix(dark::WORDS, dark::WHITE, m.value), there) & 0xff;
                let (x, y) = (((x - IN_ROOM.0) * SCALE).round() as i32, ((y + up - IN_ROOM.1) * SCALE).round() as i32);
                let on = Rect::new(x, y, x + w as i32, y + (ROOM.1 * SCALE) as i32).intersect(r);
                if on.is_empty() {
                    continue;
                }
                for py in on.y0..on.y1 {
                    let (to, from) = (py as usize * 720, (py - y) as usize * w);
                    let row = |of: usize| &own[of][from + (on.x0 - x) as usize..from + (on.x1 - x) as usize];
                    for ((d, a), b) in cv.px[to + on.x0 as usize..to + on.x1 as usize].iter_mut().zip(row(i)).zip(row(i + 1)) {
                        // (white on black; where the light of two meets, the lighter)
                        let v = (u32::from(*a) * (256 - k) + u32::from(*b) * k >> 8) * ink / 255;
                        if v > *d & 0xff {
                            *d = BLACK | v * 0x01_0101;
                        }
                    }
                }
            }
        }
        let hers = match &self.pull {
            Some(p) => p.ring(),
            None => smooth(0.2, 0.8, self.sits.value) * gone * (self.foot.1 + (1.0 - self.foot.1) * smooth(0.0, 0.3, u)),
        };
        if hers > 0.01 {
            let (x, y) = self.ring_at();
            self.her.draw(cv, x, y + up, HER.2, violet::mix(BLACK, dark::WHITE, hers) | BLACK);
        }
        cv.reset_clip();
    }
    /// It lies over whatever is in the edge's picture (premultiplied), within `r`. `line`: how light a fine line along its edge is, over a dark page.
    pub fn lay(&self, cv: &Canvas, out: &mut [Color], r: Rect, line: f32) {
        if !self.is() || r.y1 <= self.top {
            return;
        }
        crate::beside::lay(&mut self.liquid(), cv, (0, FROM), out, r, line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(t: &mut Thumb) {
        t.step(1.0 / 60.0, t.clock + 1.0 / 60.0);
    }
    fn run(t: &mut Thumb, frames: usize) {
        (0..frames).for_each(|_| step(t));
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
        let (w, h) = ((ROOM.0 * SCALE) as usize, (ROOM.1 * SCALE) as usize);
        for ((x, y), of) in AT.into_iter().zip(&within.four) {
            let lit = |px: usize, py: usize| of[0][py * w + px] > 0x80;
            let rows: Vec<usize> = (0..h).filter(|&py| (0..w).any(|px| lit(px, py))).collect();
            // (the row between the sign and the word)
            let gap = rows.windows(2).max_by_key(|w| w[1] - w[0]).unwrap();
            gaps.push((gap[1] - gap[0]) as f32 / SCALE);
            let mut least = f32::MAX;
            for &py in &rows {
                let all: Vec<usize> = (0..w).filter(|&px| lit(px, py)).collect();
                for px in [all[0], all[all.len() - 1]] {
                    least = least.min(far(x - IN_ROOM.0 + px as f32 / SCALE, y - IN_ROOM.1 + py as f32 / SCALE));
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
