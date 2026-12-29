//! Home while its tiles can be moved, thrown away and opened to everybody (773 of the canvas). The owner, 27 December: "hold long and then all widgets wiggling, plus maybe at the bottom then a trash and an open source that you can
//! drag it in"; and on the 28th, when they saw every tile turn to and fro: "what is this wiggling, that's super weird, that's not the wiggle I meant, also I think without the wiggle it's just better". So nothing moves here but what a
//! finger moves and what makes room for it. That they can be moved is seen by the foot, and by Done. While nobody touches Home it is not drawn at all (`rests`).
//!
//! It begins with the tile that is held (hold.rs): that lifts under the finger and is in the hand (`lifts`). Let go without having gone anywhere it lies down again, and all of them can still be moved. Every
//! tile is picked up by a finger that goes on from it, which it then follows exactly. A tap on the name of the one it is about gives it another one; Done at the phone's top edge, or a touch where nothing is, ends it.
//!
//! **The others make room** once the finger rests over a new place (`RESTS`), and not for one that only passes. They go one after the other from the gap on, and as few as can be change their column (`moved`). One that goes
//! to another row goes under those that stay in theirs: so never more than two lie over each other, the carried one not counted. While they still go nothing else is asked of them.
//!
//! **One of them is the one it is about**: the tile that was held or picked up last, or touched since (`chosen`). A tap on that one gives it the next of the three sizes, half as high, whole, half the glass wide; the others make room as
//! they always do. (There was a round key on it for that, for a day. The owner, 28 December: "this widening closing button sitting at the bottom of the widget is weird, I actually think that actually tapping it just does that".) A tap on
//! any other says that it is about that, and nothing more: so what stands at the foot belongs to the right one before anything is done with it. And the foot says what can be done with that one, and nothing else: "lets say it cant be open
//! sourced then we dont even neexd to shw thaht option at the bottom".
//!
//! **Its corner can be pulled** (version 27; the owner, 28 December: "I'm thinking we should maybe do this to control their size button like we did it for the control center. But first I want some nice feedback feeling animation for when
//! gripping that"). A handle lies in its lower corner, the same one as in the control center (faceplate/grip.rs, which says how it answers a finger, how the corner is held at each of the three sizes, and how it falls into the next). The
//! tile goes with the finger, down as well as to the side; in the moment it falls into another size the others make room for that, all at once and on one spring, and as few as can be go to another column (`around`). Let go it goes to that
//! size, or to the nearest, with the weight of something that is thrown there: once a little past it and back, two points at the most (`weighs`).
//! It is the lower right corner, and the lower left one of a tile at the glass's right edge: out of there it can be pulled both ways, and outwards there is no room. As long as a finger has it a tile stays where it is seen; the lower one of
//! two quarters, made as high as the others, takes the place of both, and goes up into that as it is let go.
//!
//! **At the foot** wait two things at the most: the trash, if it can go, and Open source, if it can be given to everybody, or else Mod, if Violet can change it (hold.rs `Can`, bins.rs); a tile is carried there, or a touch is enough for the one it is about. Once the carried tile is near to one of them, all of them stand again as they stood before: the way there moves nothing. Let go over the
//! trash it goes in, and can be had back for a while (app_remove.rs): touched, or pulled out again. Let go over Open source it leads to its page in the App Store, over Mod to Violet, who asks what should change in it; and it goes back into its place. What a finger is on already as it takes a
//! tile low on the glass is not meant until it has gone from there (`WAY`): one that is held and let go stays.
//!
//! After all of this the trash is still there for as long as it has something. That comes out of it in the same way (`calm`), and it is over once everything stands.
//!
//! What it costs: every tile is one picture (piece.rs), drawn once; a frame is those laid where they are now, and the foot. Nothing of Home is drawn anew while it goes on, and at the end the last frame is Home at rest, to
//! the pixel.
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::app_remove::{Throws, Thrown};
use crate::bento::{self, Home, TileSize};
use crate::bins::{Says, Which};
use crate::hold::{aims, still, Can, Knows};
use crate::piece::{self, Grown, Look, Pose, Shape, Tone};
use crate::trail::Trail;
use crate::ui::{App, State};
use violet::faceplate::{
    self as fp,
    spring::{self, Motion},
    tokens::{gesture, Spring},
    SCALE,
};
use violet::{Canvas, Rect, H, W};

/// Others make room; one that was let go comes down; into the trash and out of it; larger in the hand; how fast Home goes on under it.
const GIVES: Spring = spring::spring(0.34, 1.0);
const LANDS: Spring = spring::spring(0.38, 1.0);
const INTO: Spring = spring::spring(0.36, 1.0);
const BACK: Spring = spring::spring(0.44, 1.0);
const LIFTS: Spring = spring::spring(0.20, 1.0);
const RUNS: Spring = spring::spring(0.30, 1.0);
/// As large in the hand, and as small in the trash.
const LIFT: f32 = 1.04;
const SMALL: f32 = 0.16;
/// A finger rests once it has stayed within so much (points) for so long; then they give way.
const STAYS: f32 = 10.0;
const RESTS: Duration = Duration::from_millis(120);
/// So much later than the one before it each of them sets off (seconds), so that the one before has begun to leave the place it goes to: all of them set off softly. The last of them so much later than the first at the most.
const EACH: f32 = 0.05;
const LAST: f32 = 0.2;
/// The gap one leaves by going into the trash closes a moment later; and then the trash has it.
const CLOSES: Duration = Duration::from_millis(90);
const HAS_IT: Duration = Duration::from_millis(200);
/// Home goes on under a tile that is held near the top or over the foot: from here on (points), after so long, so fast at the most (points a second).
const TOP: f32 = 64.0;
const FOOT: (f32, f32) = (630.0, 690.0);
const BEFORE_IT_RUNS: Duration = Duration::from_millis(280);
const FASTEST: f32 = 720.0;
/// Down to here nothing of a tile lies under what stands at the foot (points).
const CLEAR: f32 = 680.0;
/// So soon after it came (µs, the touch's own time) a finger that goes up or down fast pushes Home on; later it takes the tile it is on.
const PUSHES: u64 = gesture::SCROLL_TOUCH_DELAY as u64 * 1000;
/// From here on (device px) a finger comes from the foot of the glass; up from there, moving is over.
const FROM_FOOT: i32 = 1564;
/// One that is not further from its place than this (points) lies over none of the others.
const NEARLY: f32 = 4.0;
/// The tile in the hand is told from what is under it by its tone alone, twice as far from its own as a pressed one's is; and one that goes under others is so much paler until it is this near to its place (points). (The owner, 28
/// December: "when dragging around widgets they have a white edge around them, I don't get that". It had kept the gap round itself that all of them have between them.)
const HELD: f32 = 2.0;
const PALE: (f32, f32) = (0.4, 30.0);
/// So far a finger has to go with a tile (points) before what it was on as it took that is meant.
const WAY: f32 = 24.0;
/// The handle lies about the corner's own centre, 5 (points) from the tile's edge: its middle so far; and a finger so far in and out from the corner has it.
const HANDLE_IN: f32 = 6.25;
const HAS_CORNER: (f32, f32) = (42.0, 12.0);
/// How far the handle is from the tile it lies on, on the way from that to ink.
const HANDLE_TONE: f32 = 0.46;
/// A tap takes it for so long at least.
const DIPS: Duration = Duration::from_millis(70);
/// Sent to another size from rest, by a tap or a finger that rested; and thrown there: by the way it has to go (points). The longer that is the less it swings, so it is a point or a little more past its place each time (`PAST`, points, at
/// the most).
const WEIGHS: [(f32, Spring, Spring); 5] = [
    (12.0, spring::spring(0.28, 0.42), spring::spring(0.28, 0.62)),
    (24.0, spring::spring(0.30, 0.54), spring::spring(0.30, 0.71)),
    (48.0, spring::spring(0.33, 0.63), spring::spring(0.33, 0.78)),
    (90.0, spring::spring(0.36, 0.69), spring::spring(0.36, 0.82)),
    (f32::MAX, spring::spring(0.40, 0.75), spring::spring(0.40, 0.86)),
];
const PAST: f32 = 2.0;
/// Slower than this (points a second) it is let go at rest.
const SLOW: f32 = 30.0;

/// What a tile lies over.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Over {
    /// It goes to another row: under the others.
    Low,
    Rest,
    Moves,
    /// In the hand, or on its way from there, or to the trash.
    Held,
}
struct Tile {
    name: String,
    /// Its picture in each of the sizes there are (bento.rs `TileSize::ALL`), as far as they are made, and which of them it has. (In a list all have the first.)
    looks: [Option<Look>; 3],
    is: usize,
    /// Something of it is another than its picture shows.
    old: bool,
    /// Its left upper corner on Home's page (device px), and its size.
    at: [Motion; 2],
    size: Motion,
    /// Its own tone (0), the one it has in the hand (1), or the one it has under others (-1).
    tone: Motion,
    goal: [f32; 2],
    /// It sets off then.
    waits: Option<Instant>,
    how: &'static Spring,
    over: Over,
    /// It goes into the trash, and is not there any more once it is in.
    goes: bool,
    /// How wide and how high it is (device px).
    large: [Motion; 2],
    weight: &'static Spring,
    /// The handle in its corner: how much of it is there, and in which corner, the right one (1) or the left one (-1); how it answers a finger, or a tap (until then).
    handle: Motion,
    side: f32,
    grip: fp::grip::Grip,
    dips: Option<Instant>,
}
impl Tile {
    fn moves(&self) -> bool {
        self.waits.is_some() || self.grip.moving() || self.at.iter().chain(&self.large).chain([&self.size, &self.tone, &self.handle]).any(|m| m.moving())
    }
    fn look(&self) -> Option<&Look> {
        self.looks[self.is].as_ref()
    }
    /// As large as it is now, in its own size (device px).
    fn large(&self) -> (i32, i32) {
        self.large.map(|m| m.value.round() as i32).into()
    }
    /// It is of one of its sizes, and no finger has its corner: it is its picture.
    fn plain(&self) -> bool {
        self.grip.rests() && self.look().is_some_and(|l| self.large.map(|m| m.value) == [l.size().0 as f32, l.size().1 as f32])
    }
    /// How far it is from its place (device px).
    fn far(&self) -> f32 {
        (self.at[0].value - self.goal[0]).hypot(self.at[1].value - self.goal[1])
    }
    fn aim(&mut self, how: &'static Spring, now: Instant) {
        self.how = how;
        self.waits = None;
        let goal = self.goal;
        self.at.iter_mut().zip(goal).for_each(|(m, to)| aims(m, to, now));
    }
}
struct Hand {
    name: String,
    /// Where on it the finger came down (device px), and where the finger is; and how far the tile still is behind it: it is picked up a little later, and catches up.
    grab: (i32, i32),
    at: (i32, i32),
    behind: [Motion; 2],
    /// Where the finger rests, and since when.
    rests: ((i32, i32), Instant),
    /// How they stood when it was picked up.
    was: Vec<App>,
    can: Can,
    /// What it is held over.
    meant: Option<Which>,
    /// Where the finger took it, and how far it has been from there (points).
    from: (i32, i32),
    went: f32,
    /// Where the finger was, and Home, as the others gave way last. (Tiles of several sizes may leave another one under a finger that rests: that one does not give way as well.)
    gave: Option<((i32, i32), i32)>,
}
impl Hand {
    /// What is at the foot where the finger is, if it can be meant.
    fn near(&self, bins: &crate::bins::Bins) -> Option<Which> {
        let near = |at: (i32, i32)| bins.near(at.0 as f32 / SCALE, at.1 as f32 / SCALE);
        near(self.at).filter(|w| self.went > WAY || near(self.from) != Some(*w))
    }
}
/// A corner in the hand.
struct Pull {
    name: String,
    /// The right one (1) or the left one (-1); where the finger took it, and where it is now; and where the tile was then, and how wide (device px).
    side: f32,
    from: (i32, i32),
    at: (i32, i32),
    was: [f32; 2],
    corner: fp::grip::Pull,
    /// How large it was seen in the picture before, and how fast that goes (points, and points a second).
    seen: [f32; 2],
    speed: [f32; 2],
}
impl Pull {
    /// How far the finger is from where it took it, outwards and down (points).
    fn by(&self) -> [f32; 2] {
        [(self.at.0 - self.from.0) as f32 * self.side / SCALE, (self.at.1 - self.from.1) as f32 / SCALE]
    }
}
/// How something of a tile goes `by` (points) from where it is, if it is let go at rest or `thrown`.
fn weighs(by: f32, thrown: bool) -> &'static Spring {
    let (_, rest, how) = &WEIGHS[WEIGHS.iter().position(|w| by.abs() <= w.0).unwrap_or(WEIGHS.len() - 1)];
    if thrown { how } else { rest }
}
/// How fast it sets off then: as fast as it is let go, but never so fast that it is further past its place than `PAST`.
fn sets_off(by: f32, speed: f32, how: &'static Spring) -> f32 {
    if speed.abs() < SLOW {
        return 0.0;
    }
    let past = |speed: f32| {
        let mut m = Motion::at(-by);
        m.aim_at(0.0, Instant::now());
        m.velocity = speed;
        // (towards its place, or away from it: either way that is where it turns round)
        (0..40).fold(0.0f32, |most, _| { m.step(1.0 / 120.0, how, 0.02); most.max(m.value * by.signum()) })
    };
    let mut speed = speed;
    while speed * by > 0.0 && speed.abs() > SLOW && past(speed) > PAST {
        speed *= 0.85;
    }
    speed
}
struct Down {
    at: (i32, i32),
    /// It came down where the handle is.
    corner: bool,
    /// When it came, by the touch's own time (0: it was down before).
    came: u64,
    on: On,
    moved: bool,
    trail: Trail,
}
#[derive(Clone, PartialEq, Debug)]
enum On {
    Tile(String),
    Bin(Which),
    /// The black at the foot.
    Foot,
    Nothing,
}

/// What a finger did, for main.rs.
#[derive(Clone, PartialEq, Debug)]
pub enum Out {
    /// Its name was touched.
    Name(String),
    /// It was let go over the trash; over Mod; over Open source.
    Thrown(String),
    Mod(String),
    Source(String),
    /// It is to have the next size.
    Other(String),
    /// What lies in the trash is wanted back: by a touch, or by a finger that pulls it out and is here now.
    Back(Option<(i32, i32)>),
    /// They stand in another order.
    Moved,
    /// Enough.
    Ends,
}

/// Home as it was before the tile `name` got another size: whatever size that gets now, the others make room for it from here, so that all of Home is as it was once it has its own again.
struct Base {
    name: String,
    size: TileSize,
    apps: Vec<App>,
    cells: Vec<bento::Cell>,
    /// How they stand since; and the sizes of all of them but its own. If somebody has moved anything after that it does not hold any more.
    now: Vec<String>,
}

impl Base {
    fn at(&self) -> usize {
        self.apps.iter().position(|a| a.name == self.name).unwrap_or(0)
    }
}

#[derive(Default)]
pub struct Board {
    tiles: Vec<Tile>,
    /// The shapes of tiles of the sizes there are.
    shapes: Vec<Rc<Shape>>,
    /// What stands over the tiles and goes with them (an update, a build), if anything does, and how far Home had scrolled then.
    page: Option<(Canvas, f32)>,
    pub knows: Knows,
    /// The foot has the key Done (bins.rs), as the phone's top edge says nothing.
    pub done_here: bool,
    /// What the phone says of its apps has been heard: the foot can say what can be done.
    heard: bool,
    /// The one it is about; and whether the handle in its corner is on the glass.
    chosen: Option<String>,
    handled: bool,
    hand: Option<Hand>,
    pull: Option<Pull>,
    /// How Home was before one of them got another size.
    base: Option<Base>,
    down: Option<Down>,
    seen: Option<Instant>,
    /// Something of it may be another than on the glass; and how the foot is there.
    owes: bool,
    laid: u64,
    /// It is over once everything stands.
    ends: bool,
    /// Home was scrolled just now for a tile to be seen, and all of it still goes there: so far it is seen under its place (device px).
    slide: Motion,
    /// How fast Home goes on under the hand (points a second), since when that is wanted, and exactly how far it has.
    runs: Motion,
    edge: Option<Instant>,
    exact: f32,
    /// A finger pushes Home on, or it still goes from that.
    rolls: Option<fp::scroll::Scroller>,
    /// The others close the gap then; the trash has what went in then; and so long the foot says what was done.
    closes: Option<(Instant, usize)>,
    has_it: Option<Instant>,
}

fn px(v: f32) -> i32 {
    fp::px(v)
}
/// The place of tile `i` on Home's page (device px).
fn spot(home: &Home, i: usize) -> Option<[f32; 2]> {
    home.tile_rect(i).map(|r| [r.x0 as f32, (r.y0 + px(home.scroll)) as f32])
}

/// Which of the sizes (bento.rs `TileSize::ALL`) the tile `name` has; and how large tile `i` is on Home (device px).
fn which(home: &Home, name: &str) -> usize {
    if home.index { 0 } else { TileSize::ALL.iter().position(|s| *s == home.size(name)).unwrap_or(1) }
}
fn large(home: &Home, i: usize) -> [Motion; 2] {
    home.tile_rect(i).map_or([0.0; 2], |r| [r.width() as f32, r.height() as f32]).map(Motion::at)
}

/// The order once what stands at `i` has gone to `to` (None: away), as what stood where: so that as few as can be change their column (`columns`: that of every place). In its own column only those between the two go up or
/// down by one; if that cannot be, every one between them goes on by one.
/// (For tiles that are all as large as each other. For all others: bento.rs `around`.)
fn moved(columns: &[usize], i: usize, to: Option<usize>) -> Vec<usize> {
    let mut on: Vec<usize> = (0..columns.len()).filter(|&k| k != i).collect();
    if let Some(to) = to {
        on.insert(to, i);
    }
    if to.is_some_and(|to| columns[to] != columns[i]) {
        return on;
    }
    let mut own: Vec<usize> = (0..columns.len()).collect();
    let mut hole = i;
    let mut fill = |k: usize| {
        if columns[k] == columns[i] {
            (own[hole], hole) = (k, k);
        }
    };
    match to {
        Some(to) if to < i => (to..i).rev().for_each(&mut fill),
        to => (i + 1..to.map_or(columns.len(), |to| to + 1)).for_each(&mut fill),
    }
    if to.is_some() {
        own[hole] = i;
    } else {
        own.remove(hole);
    }
    let way = |order: &[usize]| order.iter().enumerate().filter(|&(at, &k)| k != i && k != at).map(|(at, &k)| if columns[k] == columns[at] { 1 } else { 3 }).sum::<usize>();
    if way(&own) <= way(&on) { own } else { on }
}

/// Whether all of them are as large as each other.
fn even(home: &Home) -> bool {
    home.cells.windows(2).all(|c| c[0].dims() == c[1].dims())
}

impl Board {
    // ---- its beginning and its end

    /// It begins: every tile stands in its place. `calm`: it is over once everything stands. (Those pictures that are not made yet are made now: main.rs has them made while a finger rests.)
    pub fn begins(&mut self, home: &mut Home, s: &State, calm: bool) {
        self.tiles.retain(|t| s.apps.iter().any(|a| a.name == t.name));
        for (i, app) in s.apps.iter().enumerate() {
            let Some(at) = spot(home, i) else { continue };
            let k = self.tile(&app.name).unwrap_or_else(|| self.comes_new(&app.name, i, home));
            let t = &mut self.tiles[k];
            (t.at, t.goal, t.size, t.tone) = (at.map(Motion::at), at, Motion::at(1.0), Motion::at(0.0));
            (t.is, t.large, t.handle, t.grip, t.dips) = (which(home, &app.name), large(home, i), Motion::at(0.0), Default::default(), None);
            // (a list and tiles are drawn another way)
            let (is, now) = (t.is, t.large.map(|m| m.value as i32));
            for (n, look) in t.looks.iter_mut().enumerate() {
                look.take_if(|l| <[i32; 2]>::from(l.size()) != if n == is { now } else { TileSize::ALL[n].large().map(px) });
            }
            (t.waits, t.over, t.goes) = (None, Over::Rest, false);
        }
        (self.hand, self.pull, self.down, self.rolls, self.ends, self.seen) = (None, None, None, None, calm, None);
        home.stays = None;
        self.base = None;
        (self.closes, self.has_it) = (None, None);
        self.runs = Motion::at(0.0);
        self.page = None;
        self.owes = true;
        (self.chosen, self.handled, self.slide) = (None, false, Motion::at(0.0));
        while self.prepare(home, s, true) {}
    }
    /// So far down Home is on the glass (device px).
    fn sees(&self, home: &Home) -> f32 {
        px(home.scroll) as f32 - self.slide.value
    }
    /// It ends once everything stands.
    pub fn end(&mut self, home: &mut Home, s: &State, now: Instant) {
        self.lets_go(home, s, (0.0, 0.0), now);
        self.leaves(home, s, [0.0; 2], now);
        saves(home);
        self.ends = true;
        self.chosen = None;
        // (there was more room under the last row, for what stood at the foot)
        self.scrolls(home, |home| home.foot_room = 0.0, now);
        self.rolls = None;
        if home.bins.has {
            // (the trash alone stays, for what it has)
            self.foot(home, s, now);
            home.bins.opens(None, now);
        } else {
            home.bins.falls(now);
        }
        self.owes = true;
    }
    /// What waits at the foot comes up, or is another now: while the tiles can be moved, what can be done with the one it is about, and nothing else; and the trash as long as it has something. If there is nothing it goes.
    pub fn foot(&self, home: &mut Home, s: &State, now: Instant) {
        let about = self.chosen.as_ref().filter(|n| home.editing && (!self.ends || self.hand.is_some()) && s.apps.iter().any(|a| a.name == **n));
        let can = about.map_or(Can::default(), |n| self.knows.can(n));
        let mut with = Vec::new();
        if can.go.is_some() || home.bins.has {
            with.push((Which::Trash, if home.bins.has && self.hand.is_none() { Says::Undo } else { Says::Remove }));
        }
        if home.editing && !self.ends {
            with.extend(self.done_here.then_some((Which::Done, Says::Done)));
        }
        with.extend(can.change.then_some((Which::Mod, Says::Mod)));
        with.extend(can.open.then_some((Which::Source, Says::OpenSource)));
        let Home { bins, fonts, .. } = home;
        if with.is_empty() { bins.falls(now) } else { bins.rises(fonts, &with, now) }
    }
    /// From now on it is about this one.
    fn chooses(&mut self, name: &str, home: &mut Home, s: &State, now: Instant) {
        self.chosen = Some(name.into());
        // (the foot comes up once it is known what can be done there)
        if self.heard {
            self.foot(home, s, now);
        }
    }
    /// The phone has said what can be done with its apps.
    pub fn learns(&mut self, knows: Knows, home: &mut Home, s: &State, now: Instant) {
        (self.knows, self.heard) = (knows, true);
        self.foot(home, s, now);
        self.carries(home, now);
    }
    pub fn over(&self) -> bool {
        self.ends && !self.handled && self.hand.is_none() && self.down.is_none() && self.closes.is_none() && self.has_it.is_none() && !self.slide.moving() && !self.tiles.iter().any(Tile::moves)
    }
    /// Nothing of it goes on, nobody touches it, and what is on the glass is what it is: no picture is to be drawn. (It was drawn sixty times a second for as long as the tiles could be moved, as long as they turned.)
    pub fn rests(&self, home: &Home) -> bool {
        !self.owes
            && self.hand.is_none()
            && self.down.is_none()
            && self.rolls.is_none()
            && self.closes.is_none()
            && self.has_it.is_none()
            && !home.bins.moving()
            && !self.slide.moving()
            && home.bins.stamp() == self.laid
            && !self.tiles.iter().any(Tile::moves)
    }
    /// What is on the glass is not its any more (something else stood over it).
    pub fn again(&mut self) {
        self.owes = true;
    }
    /// It is over as soon as everything stands: nobody edits Home (any more).
    pub fn ending(&self) -> bool {
        self.ends
    }
    /// The finger of `e` is its: it is down already, or comes down at the foot.
    pub fn has_finger(&self, home: &Home, e: &violet::Event) -> bool {
        self.down.is_some() || (e.kind == violet::device::TOUCH_DOWN && home.bins.touched(e.x as f32 / SCALE, e.y as f32 / SCALE).is_some())
    }
    /// Its pictures are let go of.
    pub fn forget(&mut self) {
        *self = Board { knows: std::mem::take(&mut self.knows), done_here: self.done_here, ..Board::default() };
    }

    // ---- the pictures

    /// One more picture is made, of a tile that has none, those in sight first (`seen`: only those), or whose picture is old; false: there is none to make. One a call: a tile is some milliseconds on the phone.
    pub fn prepare(&mut self, home: &Home, s: &State, seen: bool) -> bool {
        for (i, a) in s.apps.iter().enumerate() {
            if self.tile(&a.name).is_none() {
                let k = self.comes_new(&a.name, i, home);
                let at = spot(home, i).unwrap_or_default();
                (self.tiles[k].at, self.tiles[k].goal) = (at.map(Motion::at), at);
            }
        }
        let scroll = px(home.scroll) as f32;
        let in_sight = |t: &Tile| t.at[1].value - scroll < H as f32 && t.at[1].value - scroll > -(H as f32) / 2.0;
        let of = |none: bool, near: bool| self.tiles.iter().position(|t| (if none { t.look().is_none() } else { t.old }) && (in_sight(t) || !near));
        if let Some(k) = of(true, true).or_else(|| of(true, false).filter(|_| !seen)).or_else(|| of(false, false).filter(|_| !seen)) {
            self.draws(k, self.tiles[k].is, home, s);
            return true;
        }
        // (and then the one it is about in the two other sizes, for the finger that may take its corner)
        let about = self.chosen.as_ref().filter(|_| !seen && !home.index && !self.ends).and_then(|n| self.tile(n));
        let Some((k, n)) = about.and_then(|k| Some((k, self.tiles[k].looks.iter().position(Option::is_none)?))) else { return false };
        self.draws(k, n, home, s);
        true
    }
    /// Tile `k` in its size `n`.
    fn draws(&mut self, k: usize, n: usize, home: &Home, s: &State) {
        let Some(i) = s.apps.iter().position(|a| a.name == self.tiles[k].name) else { return self.tiles[k].old = false };
        if std::mem::take(&mut self.tiles[k].old) {
            self.tiles[k].looks = Default::default();
        }
        let Some(mut cell) = home.cell(i) else { return };
        let [w, h] = if home.index { large(home, i).map(|m| m.value as i32) } else { TileSize::ALL[n].large().map(px) };
        if !home.index {
            (cell.width, cell.height) = TileSize::ALL[n].modules();
        }
        let ground = fp::g().chassis;
        let shape = self.shapes.iter().find(|s| s.size() == (w, h)).cloned().unwrap_or_else(|| {
            let shape = Shape::of(w as usize, h as usize);
            self.shapes.push(shape.clone());
            shape
        });
        let mut own = Canvas::new(w as usize, h as usize);
        let all = own.bounds();
        own.fill(all, ground);
        // (a finger may still be on it: it is a tile at rest here. In a size it does not have Home keeps no picture of it)
        if s.pressed == Some(i) || n != self.tiles[k].is {
            home.draw_tile_with(&mut own, s, i, all, cell, all, false);
        } else {
            home.draw_tile_at_rest(&mut own, s, i, all, cell);
        }
        own.reset_clip();
        self.tiles[k].looks[n] = Some(Look::of(own, &shape, ground, Home::sign_box(&s.apps[i], cell.dims(), h as f32 / SCALE)));
    }
    /// What is on Home looks another way now (all of it, or this one): each is drawn anew, one a frame.
    pub fn renew(&mut self, name: Option<&str>) {
        self.tiles.iter_mut().filter(|t| name.is_none_or(|n| n == t.name)).for_each(|t| t.old = true);
        self.page_changed();
        if name.is_none() {
            self.shapes.clear();
        }
    }

    /// What stands on Home's page beside its tiles is another.
    pub fn page_changed(&mut self) {
        self.page = None;
        self.owes = true;
    }

    // ---- the tiles

    fn tile(&self, name: &str) -> Option<usize> {
        self.tiles.iter().position(|t| t.name == name)
    }
    fn comes_new(&mut self, name: &str, i: usize, home: &Home) -> usize {
        self.tiles.push(Tile { name: name.into(), looks: Default::default(), is: which(home, name), old: false, at: [Motion::at(0.0); 2], size: Motion::at(1.0), tone: Motion::at(0.0), goal: [0.0; 2], waits: None, how: &GIVES, over: Over::Rest, goes: false, large: large(home, i), weight: &GIVES, handle: Motion::at(0.0), side: 1.0, grip: Default::default(), dips: None });
        self.tiles.len() - 1
    }
    /// Every tile that has another place now goes there, one after the other from the gap at `gap` on. `once`: those that stay in their column all at once, for none of them passes another one.
    fn flows(&mut self, home: &Home, s: &State, gap: usize, once: bool, now: Instant) {
        let mut go: Vec<(usize, usize, [f32; 2])> = Vec::new();
        for (i, app) in s.apps.iter().enumerate() {
            let (Some(k), Some(to)) = (self.tile(&app.name), spot(home, i)) else { continue };
            let t = &mut self.tiles[k];
            if self.hand.as_ref().is_some_and(|h| h.name == app.name) {
                t.goal = to;
            } else if t.goal != to {
                go.push((i.abs_diff(gap), k, to));
            }
        }
        go.sort_by_key(|g| g.0);
        let stays = |t: &Tile, to: &[f32; 2]| once && (t.at[0].value - to[0]).abs() < 1.0;
        let each = EACH.min(LAST / go.iter().filter(|g| !stays(&self.tiles[g.1], &g.2)).count().max(1) as f32);
        let mut n = 0;
        for (_, k, to) in go {
            let t = &mut self.tiles[k];
            let with = stays(t, &to);
            let wait = if with { 0.0 } else { n as f32 * each };
            n += usize::from(!with);
            t.goal = to;
            // (one that still comes down out of the hand goes to where its place is now)
            if t.over == Over::Held || still() {
                t.aim(t.how, now);
                continue;
            }
            t.over = if !with && (once || (t.at[1].value - to[1]).abs() > 1.0) { Over::Low } else { Over::Moves };
            t.how = &GIVES;
            t.waits = Some(now + Duration::from_secs_f32(wait));
        }
    }
    /// The apps of Home are others now, or stand in another order: who is gone goes, who is new is there, all of them go to their places.
    pub fn changes(&mut self, home: &mut Home, s: &State, now: Instant) {
        let others = self.tiles.iter().filter(|t| !t.goes).count() != s.apps.len() || s.apps.iter().any(|a| self.tile(&a.name).is_none());
        if self.hand.as_ref().is_some_and(|h| !s.apps.iter().any(|a| a.name == h.name)) {
            (self.hand, self.down) = (None, None);
        }
        if self.pull.as_ref().is_some_and(|p| !s.apps.iter().any(|a| a.name == p.name)) {
            (self.pull, self.down, home.stays) = (None, None, None);
        }
        self.tiles.retain(|t| t.goes || s.apps.iter().any(|a| a.name == t.name));
        for (i, app) in s.apps.iter().enumerate().filter(|(_, a)| !self.tiles.iter().any(|t| t.name == a.name)).collect::<Vec<_>>() {
            let (k, Some(at)) = (self.comes_new(&app.name, i, home), spot(home, i)) else { continue };
            let t = &mut self.tiles[k];
            (t.at, t.goal, t.over) = (at.map(Motion::at), at, Over::Held);
            // (it grows out of its place)
            t.size = Motion::at(if still() { 1.0 } else { 0.7 });
            t.size.aim_at(1.0, now);
        }
        if let Some(h) = self.hand.as_mut().filter(|_| others) {
            h.was = s.apps.clone();
        }
        if others {
            self.base = None;
        }
        // (somebody else gave one of them another size)
        for (i, app) in s.apps.iter().enumerate() {
            let (is, to) = (which(home, &app.name), large(home, i));
            if let Some(t) = self.tiles.iter_mut().find(|t| t.name == app.name && t.is != is) {
                t.is = is;
                t.large.iter_mut().zip(to).for_each(|(m, to)| aims(m, to.value, now));
            }
        }
        self.page_changed();
        self.flows(home, s, 0, false, now);
    }
    /// They stand in the order `apps`.
    fn orders(home: &mut Home, s: &mut State, apps: Vec<App>) {
        s.apps = apps;
        home.layout.order = s.apps.iter().map(|a| a.name.clone()).collect();
        home.arrange_for(&s.apps, s);
    }
    /// The order in which one reads them, row after row. (What is small closes the rows before it, so that is not always the order they are kept in. Kept as it is read every tile stands where it stands.)
    fn as_read(home: &Home, s: &State) -> Vec<App> {
        let mut on: Vec<usize> = (0..s.apps.len()).collect();
        on.sort_by_key(|&i| home.cell(i).map(bento::Cell::read));
        on.into_iter().map(|i| s.apps[i].clone()).collect()
    }
    /// The order of `s` once tile `i` is gone.
    pub fn without(home: &Home, s: &State, i: usize) -> Vec<App> {
        let on = if even(home) { moved(&home.cells.iter().map(|c| c.column).collect::<Vec<_>>(), i, None) } else { bento::around(&home.cells, i, None) };
        on.into_iter().map(|k| s.apps[k].clone()).collect()
    }

    // ---- the hand

    /// Tile `k` is picked up by a finger that came down at `from` and is at `finger` now.
    fn takes(&mut self, k: usize, from: (i32, i32), finger: (i32, i32), home: &mut Home, s: &State, now: Instant) {
        let scroll = px(home.scroll);
        let t = &mut self.tiles[k];
        (t.waits, t.over, t.how) = (None, Over::Held, &LANDS);
        let grab = (from.0 - t.at[0].value.round() as i32, from.1 - (t.at[1].value.round() as i32 - scroll));
        aims(&mut t.size, LIFT, now);
        aims(&mut t.tone, 1.0, now);
        let name = t.name.clone();
        self.chooses(&name, home, s, now);
        self.holds(name, grab, finger, home, s, now);
        fp::feel::haptic("press");
    }
    /// It is in the hand from here on: held at `grab`, from where it is now.
    fn holds(&mut self, name: String, grab: (i32, i32), finger: (i32, i32), home: &mut Home, s: &State, now: Instant) {
        let is = self.tile(&name).map_or([0.0; 2], |k| [self.tiles[k].at[0].value, self.tiles[k].at[1].value - px(home.scroll) as f32]);
        let mut behind = [(finger.0 - grab.0) as f32 - is[0], (finger.1 - grab.1) as f32 - is[1]].map(Motion::at);
        behind.iter_mut().for_each(|m| aims(m, 0.0, now));
        self.exact = home.scroll;
        self.hand = Some(Hand { name, grab, at: finger, behind, rests: (finger, now), was: s.apps.clone(), can: Can::default(), meant: None, from: finger, went: 0.0, gave: None });
        self.carries(home, now);
        self.follows(finger, home, now);
    }
    /// The foot says what it can do with what is in the hand.
    fn carries(&mut self, home: &mut Home, now: Instant) {
        let Some(h) = self.hand.as_mut() else { return };
        h.can = self.knows.can(&h.name);
        let Home { bins, fonts, .. } = home;
        bins.says(fonts, Which::Trash, Says::Remove, now);
        bins.can(Which::Trash, h.can.go.is_some(), now);
        bins.can(Which::Mod, h.can.change, now);
        bins.can(Which::Source, h.can.open, now);
    }
    /// The tile is where the finger is.
    fn follows(&mut self, finger: (i32, i32), home: &mut Home, now: Instant) {
        let Some(h) = self.hand.as_mut() else { return };
        h.at = finger;
        if ((finger.0 - h.rests.0 .0) as f32).hypot((finger.1 - h.rests.0 .1) as f32) > STAYS * SCALE {
            h.rests = (finger, now);
        }
        h.went = h.went.max(((finger.0 - h.from.0) as f32).hypot((finger.1 - h.from.1) as f32) / SCALE);
        h.meant = h.near(&home.bins).filter(|w| match w {
            Which::Trash => h.can.go.is_some(),
            Which::Mod => h.can.change,
            _ => h.can.open,
        });
        home.bins.opens(h.meant, now);
        let at = [(finger.0 - h.grab.0) as f32 - h.behind[0].value, (finger.1 - h.grab.1 + px(home.scroll)) as f32 - h.behind[1].value];
        if let Some(t) = self.tiles.iter_mut().find(|t| t.name == h.name) {
            t.at.iter_mut().zip(at).for_each(|(m, v)| m.set(v));
        }
    }
    /// Near to the foot they stand again as they did before it was picked up.
    fn as_before(&mut self, home: &mut Home, s: &mut State, now: Instant) {
        let Some(h) = self.hand.as_mut().filter(|h| h.near(&home.bins).is_some()) else { return };
        // (and there nothing gives way)
        h.rests = (h.at, now);
        if h.was != s.apps {
            let (gap, was) = (s.apps.iter().position(|a| a.name == h.name).unwrap_or(0), h.was.clone());
            Self::orders(home, s, was);
            self.flows(home, s, gap, false, now);
        }
    }
    /// The finger rests over a new place, and none of them is on its way any more: they give way.
    fn gives(&mut self, home: &mut Home, s: &mut State, now: Instant) {
        let Some(h) = self.hand.as_ref() else { return };
        let near = |at: (i32, i32)| ((h.at.0 - at.0) as f32).hypot((h.at.1 - at.1) as f32) < STAYS * SCALE;
        if h.gave.is_some_and(|(at, scroll)| scroll == px(home.scroll) && near(at)) {
            return;
        }
        let goes = |t: &Tile| t.name != h.name && (t.waits.is_some() || t.far() > NEARLY * SCALE);
        if now.saturating_duration_since(h.rests.1) < RESTS || self.runs.value != 0.0 || self.tiles.iter().any(goes) {
            return;
        }
        let (name, at, grab) = (h.name.clone(), h.at, h.grab);
        let even = even(home);
        // (The order is the one that is read: what is small closes the rows before it, and a tile would go to a place where it stands already.)
        let mut seen: Vec<usize> = (0..s.apps.len()).collect();
        if !even {
            seen.sort_by_key(|&k| home.cell(k).map(bento::Cell::read));
        }
        let Some(i) = s.apps.iter().position(|a| a.name == name) else { return };
        let Some(own) = home.tile_rect(i) else { return };
        let (left, mid) = (at.0 - grab.0, (at.0 - grab.0 + own.width() / 2, at.1 - grab.1 + own.height() / 2));
        // (Missions is always the first in Studio: the owner, 9 December)
        let first = fp::studio::on() && s.apps.first().is_some_and(|a| a.name == "missions");
        // It is over one of its own width with its middle; over one of another width if it covers half of the narrower one. (By its middle alone a tile as wide as the glass was never over one of two beside each other: that is always
        // between them. The owner's phone, 28 December.)
        let well_in = |r: Rect| {
            let across = if r.width() == own.width() { (r.x0 + r.width() / 5..r.x1 - r.width() / 5).contains(&mid.0) } else { 2 * ((left + own.width()).min(r.x1) - left.max(r.x0)) >= own.width().min(r.width()) };
            // (the middle of the lower one of the two lies well in the higher one: so a high one is over both of two that stand over each other)
            let (top, r_mid) = (at.1 - grab.1, (r.y0 + r.y1) / 2);
            across && if own.height() > r.height() { (top + own.height() / 5..top + own.height() - own.height() / 5).contains(&r_mid) } else { (r.y0 + r.height() / 5..r.y1 - r.height() / 5).contains(&mid.1) }
        };
        let stands = seen.iter().position(|&k| k == i).unwrap_or(i);
        let under: Vec<usize> = (usize::from(first)..seen.len()).filter(|&n| seen[n] != i && home.tile_rect(seen[n]).is_some_and(well_in)).collect();
        // (over several of a row it goes before all of them on its way up, and behind them on its way down)
        let to = if under.first().is_some_and(|&n| n < stands) { under.first() } else { under.last() }.copied();
        let Some(to) = to.filter(|_| !(first && i == 0)) else { return };
        if even {
            let on = moved(&home.cells.iter().map(|c| c.column).collect::<Vec<_>>(), i, Some(to));
            Self::orders(home, s, on.into_iter().map(|k| s.apps[k].clone()).collect());
        } else {
            // it stands where that one stands, and the others go up and down round it; or it goes before or behind that one in their order: whichever brings it nearer to where it is held
            let (Some(own_cell), Some(at_cell)) = (home.cell(i), home.cell(seen[to])) else { return };
            let to_cell = bento::Cell { column: if own_cell.width == 4 { 0 } else { at_cell.column }, row: at_cell.row - if own_cell.height == 2 { at_cell.row % 2 } else { 0 }, ..own_cell };
            let round = bento::around(&home.cells, i, Some(to_cell));
            seen.remove(stands);
            seen.insert(to, i);
            let held = [left as f32, (at.1 - grab.1) as f32];
            let was = s.apps.clone();
            let far = |home: &Home, s: &State| s.apps.iter().position(|a| a.name == name).and_then(|i| home.tile_rect(i)).map_or(f32::MAX, |r| (r.x0 as f32 - held[0]).hypot(r.y0 as f32 - held[1]));
            let mut best: Option<(f32, Vec<App>)> = None;
            for on in [round, seen] {
                Self::orders(home, s, on.into_iter().map(|k| was[k].clone()).collect());
                let far = far(home, s);
                if best.as_ref().is_none_or(|b| far < b.0 - 1.0) {
                    best = Some((far, s.apps.clone()));
                }
            }
            Self::orders(home, s, best.map_or(was, |b| b.1));
        }
        self.flows(home, s, i, false, now);
        let scroll = px(home.scroll);
        if let Some(h) = self.hand.as_mut().filter(|_| !even) {
            h.gave = Some((h.at, scroll));
        }
        fp::feel::haptic("tick");
    }
    /// The foot says what it says as long as nothing is carried.
    fn nothing_carried(&self, home: &mut Home, s: &State, now: Instant) {
        for w in [Which::Trash, Which::Mod, Which::Source] {
            home.bins.can(w, true, now);
        }
        self.foot(home, s, now);
    }
    /// The tile in the hand comes down in its place, with this speed (points a second).
    fn lets_go(&mut self, home: &mut Home, s: &State, speed: (f32, f32), now: Instant) {
        let Some(h) = self.hand.take() else { return };
        self.runs.set(0.0);
        self.edge = None;
        self.nothing_carried(home, s, now);
        home.bins.opens(None, now);
        let (Some(k), Some(to)) = (self.tile(&h.name), s.apps.iter().position(|a| a.name == h.name).and_then(|i| spot(home, i))) else { return };
        let t = &mut self.tiles[k];
        t.goal = to;
        t.at.iter_mut().zip([speed.0, speed.1]).for_each(|(m, v)| m.velocity = v * SCALE);
        t.aim(&LANDS, now);
        aims(&mut t.size, 1.0, now);
        aims(&mut t.tone, 0.0, now);
    }

    // ---- the trash

    /// The tile `name`, which stood at `gap`, goes into the trash, and the others close up without it: it is not among Home's apps any more.
    pub fn away(&mut self, home: &mut Home, name: &str, gap: usize, now: Instant) {
        self.hand = self.hand.take().filter(|h| h.name != name);
        self.pull = self.pull.take().filter(|p| p.name != name);
        for w in [Which::Trash, Which::Mod, Which::Source] {
            home.bins.can(w, true, now);
        }
        home.bins.opens(Some(Which::Trash), now);
        self.chosen.take_if(|n| n == name);
        if let Some(k) = self.tile(name) {
            let (w, h) = self.tiles[k].large();
            let t = &mut self.tiles[k];
            let mouth = home.bins.mouth(Which::Trash);
            t.goal = [mouth[0] * SCALE - w as f32 / 2.0, mouth[1] * SCALE + px(home.scroll) as f32 - h as f32 / 2.0];
            (t.over, t.goes) = (Over::Held, true);
            t.aim(&INTO, now);
            aims(&mut t.size, SMALL, now);
        }
        self.closes = Some((now + if still() { Duration::ZERO } else { CLOSES }, gap));
        self.has_it = Some(now + if still() { Duration::ZERO } else { HAS_IT });
    }
    /// What lay in the trash is on Home again (`s`): it comes out of it into its place, or into the hand at `finger`, and the others make room.
    pub fn comes(&mut self, home: &mut Home, s: &State, name: &str, finger: Option<(i32, i32)>, now: Instant) {
        let Some(i) = s.apps.iter().position(|a| a.name == name) else { return };
        let Some(to) = spot(home, i) else { return };
        let k = self.tile(name).unwrap_or_else(|| self.comes_new(name, i, home));
        if self.tiles[k].look().is_none() {
            self.draws(k, self.tiles[k].is, home, s);
        }
        let (w, h) = self.tiles[k].large();
        let mouth = home.bins.mouth(Which::Trash);
        // (it is about this one again)
        if !self.ends || finger.is_some() {
            self.chosen = Some(name.into());
        }
        let t = &mut self.tiles[k];
        if !t.goes {
            let at = [mouth[0] * SCALE - w as f32 / 2.0, mouth[1] * SCALE + px(home.scroll) as f32 - h as f32 / 2.0];
            (t.at, t.size, t.tone) = (at.map(Motion::at), Motion::at(SMALL), Motion::at(1.0));
        }
        (t.goal, t.goes, t.over) = (to, false, Over::Held);
        (self.closes, self.has_it) = (None, None);
        home.bins.has = false;
        home.bins.lets_out(Which::Trash, now);
        // (nobody moves the tiles: it goes down with what it says, `step`)
        if !self.ends || finger.is_some() {
            self.nothing_carried(home, s, now);
        }
        match finger {
            Some(finger) => {
                aims(&mut self.tiles[k].size, LIFT, now);
                self.holds(name.into(), (w / 2, h / 2), finger, home, s, now);
                // (it can be let go over the trash again)
                self.foot(home, s, now);
            }
            None => {
                let t = &mut self.tiles[k];
                t.aim(&BACK, now);
                aims(&mut t.size, 1.0, now);
                aims(&mut t.tone, 0.0, now);
            }
        }
        self.flows(home, s, s.apps.len(), false, now);
    }

    // ---- how large it is

    /// The tile `name` gets the next one of the sizes: its corner goes there, and the others make room for it, or close up.
    pub fn other_size(&mut self, name: &str, home: &mut Home, s: &mut State, now: Instant) {
        self.sizes(name, home.size(name).next(), home, s, now);
        self.lands(name, 1.0, [0.0; 2], home, s, now);
        if let Some(k) = self.tile(name) {
            self.tiles[k].grip.takes(still());
            self.tiles[k].dips = Some(now + DIPS);
        }
    }
    /// It is a tile of that size from now on, but for how large it is seen; and the others make room for it, or close up, from how Home was before it got another size for the first time (`Base`).
    /// (Pulled, it stays where it is seen. The owner's phone, 28 December: a tile of the whole width, pulled to half of it, went up two rows into a gap that another had closed before, away from under the finger.)
    fn sizes(&mut self, name: &str, size: TileSize, home: &mut Home, s: &mut State, now: Instant) {
        let (Some(i), Some(k)) = (s.apps.iter().position(|a| a.name == name), self.tile(name)) else { return };
        let stood = home.cell(i);
        let holds = |b: &Base| b.name == name && b.now.iter().eq(s.apps.iter().map(|a| &a.name)) && (self.pull.is_none() || b.cells[b.at()].row / 2 == stood.map_or(0, |c| c.row / 2));
        if !self.base.as_ref().is_some_and(holds) {
            Self::orders(home, s, Self::as_read(home, s));
            self.base = Some(Base { name: name.into(), size: home.size(name), apps: s.apps.clone(), cells: home.cells.clone(), now: Vec::new() });
        }
        let Some(b) = self.base.as_ref() else { return };
        let ((width, height), i) = (size.modules(), b.at());
        let on = if size == b.size {
            b.apps.clone()
        } else {
            let was = b.cells[i];
            // (the lower one of two gets the place of both)
            let own = bento::Cell { column: if width == 4 { 0 } else { was.column }, row: if height == 2 { was.row / 2 * 2 } else { was.row }, width, height };
            bento::around(&b.cells, i, Some(own)).into_iter().map(|k| b.apps[k].clone()).collect()
        };
        let lays = |home: &mut Home, s: &mut State| {
            home.sized(name, size);
            Self::orders(home, s, on);
        };
        if self.pull.is_some() {
            // (Home gets shorter or longer: as long as a finger has the corner nothing slides for that, `leaves`)
            let at = home.scroll;
            lays(home, s);
            home.scroll = at;
        } else {
            self.scrolls(home, |home| lays(home, s), now);
        }
        if let Some(b) = self.base.as_mut() {
            b.now = s.apps.iter().map(|a| a.name.clone()).collect();
        }
        let t = &mut self.tiles[k];
        t.is = which(home, name);
        // (over the others, and at once: it is what one looks at)
        (t.size, t.over) = (Motion::at(1.0), Over::Held);
        self.flows(home, s, s.apps.iter().position(|a| a.name == name).unwrap_or(0), true, now);
        fp::feel::haptic("tick");
    }
    /// Its corner goes to where a tile of its size has it, with its weight: `side` (-1: the left one) with this speed (points a second, outwards and down), and all of it is to be seen.
    fn lands(&mut self, name: &str, side: f32, speed: [f32; 2], home: &mut Home, s: &State, now: Instant) {
        let (Some(i), Some(k)) = (s.apps.iter().position(|a| a.name == name), self.tile(name)) else { return };
        self.in_sight(i, home, now);
        let to = large(home, i).map(|m| m.value);
        let t = &mut self.tiles[k];
        t.over = Over::Held;
        let by = [0, 1].map(|n| (to[n] - t.large[n].value) / SCALE);
        let far = [0, 1].map(|n| (t.goal[n] - t.at[n].value) / SCALE);
        let longest = by.iter().chain(&far).fold(0.0f32, |most, v| most.max(v.abs()));
        let how = if still() { &GIVES } else { weighs(longest, speed.iter().any(|v| v.abs() >= SLOW)) };
        t.aim(how, now);
        t.weight = how;
        for n in 0..2 {
            let v = sets_off(by[n], speed[n], how) * SCALE;
            if v != 0.0 {
                t.large[n].velocity = v;
            }
            // (the side that stays, stays)
            t.at[n].velocity = if n == 0 && side < 0.0 { -v } else { 0.0 };
            aims(&mut t.large[n], to[n], now);
        }
        aims(&mut t.tone, 0.0, now);
        saves(home);
    }

    /// Whether the finger that comes down at (x, y), device px, is on the handle of the one it is about.
    fn on_corner(&self, home: &Home, x: i32, y: i32) -> bool {
        let Some(t) = self.chosen.as_ref().filter(|_| !self.ends && !home.index).and_then(|n| self.tile(n)).map(|k| &self.tiles[k]) else { return false };
        if t.name.starts_with(crate::edit::SUGGEST) || t.goes {
            return false;
        }
        let [x0, _, x1, y1] = Pose::at(t.at[0].value, t.at[1].value - self.sees(home)).bounds(t.large());
        let out = [if t.side < 0.0 { x0 - x as f32 } else { x as f32 - x1 }, y as f32 - y1];
        out.iter().all(|v| (-HAS_CORNER.0 * SCALE..HAS_CORNER.1 * SCALE).contains(v))
    }
    /// A finger comes down on the handle: that answers at once, and the tile with it.
    fn grips(&mut self, now: Instant) {
        let Some(k) = self.chosen.as_ref().and_then(|n| self.tile(n)) else { return };
        let t = &mut self.tiles[k];
        t.grip.takes(still());
        t.over = Over::Held;
        // (pressed: so it is told from one it is pulled over)
        aims(&mut t.tone, 1.0 / HELD, now);
        fp::feel::haptic("press");
    }
    /// The finger, which came down at `from` and is at `at` now, has its corner.
    fn pulls(&mut self, from: (i32, i32), at: (i32, i32), home: &mut Home, s: &mut State, now: Instant) {
        let Some(k) = self.chosen.as_ref().and_then(|n| self.tile(n)) else { return };
        let t = &mut self.tiles[k];
        home.stays = s.apps.iter().position(|a| a.name == t.name).and_then(|i| home.cell(i)).map(|c| (t.name.clone(), c.row));
        (t.over, t.waits) = (Over::Held, None);
        let seen = t.large.map(|m| m.value / SCALE);
        let was = [t.at[0].value + if t.side < 0.0 { t.large[0].value } else { 0.0 }, t.at[1].value];
        let corner = fp::grip::Pull::new(TileSize::ALL.map(TileSize::large).into(), t.is, seen);
        self.pull = Some(Pull { name: t.name.clone(), side: t.side, from, at, was, corner, seen, speed: [0.0; 2] });
        self.pulled(home, s, now);
    }
    /// The corner is where the finger is, or held at one of the sizes, and the tile is of that size from then on; the corner across from it stays.
    fn pulled(&mut self, home: &mut Home, s: &mut State, now: Instant) {
        let Some(p) = self.pull.as_mut() else { return };
        let (did, name) = (p.corner.to(p.by(), still()), p.name.clone());
        self.follows_corner();
        match did {
            Some(fp::grip::Did::Fell(n)) if TileSize::ALL[n] != home.size(&name) => self.sizes(&name, TileSize::ALL[n], home, s, now),
            Some(_) => _ = fp::feel::haptic("tick"),
            None => {}
        }
        self.follows_corner();
    }
    fn follows_corner(&mut self) {
        let Some(p) = self.pull.as_ref() else { return };
        let Some(t) = self.tiles.iter_mut().find(|t| t.name == p.name) else { return };
        let to = p.corner.shown().map(|v| v * SCALE);
        t.large.iter_mut().zip(to).for_each(|(m, v)| m.set(v));
        t.at[0].set(p.was[0] - if p.side < 0.0 { to[0] } else { 0.0 });
        t.at[1].set(p.was[1]);
        t.grip.pulled(p.corner.ahead());
    }
    /// The finger lets go of the corner, with this speed (points a second): it is a tile of the size it is held at from now on, or of the one it is thrown to.
    fn settles(&mut self, home: &mut Home, s: &mut State, speed: (f32, f32), now: Instant) {
        let Some((name, side, size)) = self.pull.as_ref().map(|p| (p.name.clone(), p.side, TileSize::ALL[p.corner.lets_go([speed.0 * p.side, speed.1])])) else { return };
        if size != home.size(&name) {
            self.sizes(&name, size, home, s, now);
        }
        self.leaves(home, s, [speed.0 * side, speed.1], now);
    }
    /// No finger has the corner any more; it went with this speed (points a second, outwards and down).
    fn leaves(&mut self, home: &mut Home, s: &State, speed: [f32; 2], now: Instant) {
        let Some(p) = self.pull.take() else { return };
        // (held at a size it does not go as fast as the finger)
        let speed = [0, 1].map(|n| if p.corner.held().is_some() && p.speed[n].abs() < speed[n].abs() { p.speed[n] } else { speed[n] });
        // (what is small closes a gap before it, as everywhere, and Home is as long as it is now)
        home.stays = None;
        self.scrolls(home, |home| home.arrange_for(&s.apps, s), now);
        self.flows(home, s, s.apps.iter().position(|a| a.name == p.name).unwrap_or(0), true, now);
        self.lands(&p.name, p.side, speed, home, s, now);
    }
    /// Home is scrolled to somewhere else by what `does` does: nothing on the glass jumps for that, all of it goes there.
    fn scrolls(&mut self, home: &mut Home, does: impl FnOnce(&mut Home), now: Instant) {
        let was = px(home.scroll);
        does(home);
        home.scroll = bento::snap_within(home.scroll, home.max_scroll());
        let by = (px(home.scroll) - was) as f32;
        if by != 0.0 {
            self.exact = home.scroll;
            let from = self.slide.value + by;
            let speed = self.slide.velocity;
            self.slide = Motion::at(from);
            self.slide.velocity = speed;
            aims(&mut self.slide, 0.0, now);
            self.page = None;
        }
    }
    /// Tile `i` is to be seen, all of it, clear of the line of the time and of what stands at the foot.
    fn in_sight(&mut self, i: usize, home: &mut Home, now: Instant) {
        let Some(r) = home.tile_rect(i) else { return };
        let [top, low] = [r.y0, r.y1].map(|y| (y + px(home.scroll)) as f32 / SCALE);
        let wants = home.scroll.min(top - TOP).max(low - CLEAR);
        self.scrolls(home, |home| home.scroll = wants.max(0.0), now);
    }

    // ---- fingers

    /// What is at (x, y), device px: the tile that lies over the others there.
    fn at(&self, home: &Home, x: i32, y: i32) -> On {
        match home.bins.touched(x as f32 / SCALE, y as f32 / SCALE) {
            Some(Ok(which)) => return On::Bin(which),
            Some(Err(())) => return On::Foot,
            None => {}
        }
        let scroll = self.sees(home);
        let on = |t: &&Tile| {
            let [x0, y0, x1, y1] = Pose { x: t.at[0].value, y: t.at[1].value - scroll, size: t.size.value }.bounds(t.large());
            !t.goes && (x0..x1).contains(&(x as f32)) && (y0..y1).contains(&(y as f32))
        };
        self.tiles.iter().filter(on).max_by_key(|t| t.over).map_or(On::Nothing, |t| On::Tile(t.name.clone()))
    }
    /// The tile `i` is held by a finger that is at `at` now, on the way `trail`: it lifts, from as large as its press has left it (and how fast that goes), and is in the hand.
    pub fn lifts(&mut self, i: usize, press: (f32, f32), at: (i32, i32), trail: Trail, home: &mut Home, s: &State, now: Instant) {
        let Some(k) = s.apps.get(i).and_then(|a| self.tile(&a.name)) else { return };
        self.down = Some(Down { at, corner: false, came: 0, on: On::Tile(self.tiles[k].name.clone()), moved: true, trail });
        self.tiles[k].size = Motion::at(press.0);
        self.tiles[k].size.velocity = press.1;
        // (it was pressed: it only gets a step darker from there)
        self.tiles[k].tone = Motion::at(1.0 / HELD);
        self.takes(k, at, at, home, s, now);
    }
    /// A finger on the glass. `t_us`: the touch's own time.
    pub fn touch(&mut self, kind: u16, at: (i32, i32), t_us: u64, home: &mut Home, s: &mut State, now: Instant) -> Option<Out> {
        use violet::device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};
        self.owes = true;
        match kind {
            TOUCH_DOWN => {
                self.lets_go(home, s, (0.0, 0.0), now);
                self.leaves(home, s, [0.0; 2], now);
                // (Home still goes somewhere: it stays where it is seen)
                if self.slide.value != 0.0 {
                    home.scroll = bento::snap_within(self.sees(home) / SCALE, home.max_scroll());
                    self.slide = Motion::at(0.0);
                }
                // (Home still goes on by itself: a finger stops it, and has it from there; that is no touch of what is under it)
                let caught = self.rolls.as_mut().is_some_and(|r| r.down(at.1 as f32 / SCALE, t_us, now));
                self.rolls.take_if(|_| !caught);
                let on = self.at(home, at.0, at.1);
                match &on {
                    // (it opens for what can be done with a touch)
                    On::Bin(which) if *which != Which::Done && (home.bins.has || self.chosen.is_some()) => home.bins.opens(Some(*which), now),
                    _ => {}
                }
                let corner = !caught && !matches!(on, On::Bin(_) | On::Foot) && self.on_corner(home, at.0, at.1);
                if corner {
                    self.grips(now);
                }
                self.down = Some(Down { at, corner, came: t_us, on, moved: caught, trail: Trail::new(at.0, at.1, t_us) });
                None
            }
            TOUCH_MOVE => {
                let d = self.down.as_mut()?;
                d.trail.push(at.0, at.1, t_us);
                if self.hand.is_some() {
                    self.follows(at, home, now);
                    self.as_before(home, s, now);
                    return None;
                }
                if d.corner && !self.ends {
                    // (at once: it is held there, and gives)
                    d.moved |= ((at.0 - d.at.0) as f32).hypot((at.1 - d.at.1) as f32) >= gesture::SLOP * SCALE;
                    let from = d.at;
                    match self.pull.as_mut() {
                        Some(p) => {
                            p.at = at;
                            self.pulled(home, s, now);
                        }
                        None => self.pulls(from, at, home, s, now),
                    }
                    return None;
                }
                if let Some(r) = self.rolls.as_mut() {
                    r.moved(at.1 as f32 / SCALE, t_us);
                    return None;
                }
                let (dx, dy) = ((at.0 - d.at.0) as f32 / SCALE, (at.1 - d.at.1) as f32 / SCALE);
                if d.moved || dx.abs().max(dy.abs()) < gesture::SLOP {
                    return None;
                }
                d.moved = true;
                let (from, came) = (d.at, d.came);
                let upright = dy.abs() > dx.abs();
                // (thrown up or down as soon as it came, it is Home that goes: a tile is taken by a finger that is on it for a moment, or goes slowly, or to the side. Without that nobody got further down but with a tile in the hand)
                let pushes = upright && t_us.saturating_sub(came) < PUSHES && d.trail.velocity().1.abs() > gesture::FLICK_VELOCITY && home.max_scroll() > 0.0;
                match d.on.clone() {
                    // (up out of it)
                    On::Bin(Which::Trash) if home.bins.has && dy < 0.0 => Some(Out::Back(Some(at))),
                    // (up from the glass's own foot, as one leaves everything)
                    _ if !self.ends && came > 0 && upright && dy < 0.0 && from.1 >= FROM_FOOT => Some(Out::Ends),
                    On::Tile(_) | On::Nothing if !self.ends && pushes => {
                        let mut r = fp::scroll::Scroller::new(H as f32 / SCALE, home.max_scroll()).hard_start(true);
                        r.set(home.scroll);
                        r.down(from.1 as f32 / SCALE, came, now);
                        r.moved(at.1 as f32 / SCALE, t_us);
                        self.rolls = Some(r);
                        None
                    }
                    On::Tile(name) if !self.ends => {
                        let k = self.tile(&name)?;
                        self.takes(k, from, at, home, s, now);
                        None
                    }
                    _ => None,
                }
            }
            TOUCH_UP => {
                let mut d = self.down.take()?;
                let speed = d.trail.release(at.0, at.1, t_us);
                if self.hand.is_some() {
                    return self.dropped(at, speed, home, s, now);
                }
                if self.pull.is_some() && d.moved {
                    self.settles(home, s, speed, now);
                    return None;
                }
                self.leaves(home, s, [0.0; 2], now);
                home.bins.opens(None, now);
                if let Some(r) = self.rolls.as_mut() {
                    r.up(t_us, now);
                    return None;
                }
                match d.on {
                    _ if d.moved => None,
                    On::Bin(Which::Trash) if home.bins.has => Some(Out::Back(None)),
                    // (nothing has to be carried there: a touch is for the one it is about)
                    On::Bin(Which::Trash) if !self.ends => self.chosen.clone().map(Out::Thrown),
                    On::Bin(Which::Mod) if !self.ends => self.chosen.clone().map(Out::Mod),
                    On::Bin(Which::Source) if !self.ends => self.chosen.clone().map(Out::Source),
                    On::Bin(Which::Done) | On::Nothing if !self.ends => Some(Out::Ends),
                    On::Tile(name) if !self.ends && !name.starts_with(crate::edit::SUGGEST) => {
                        let k = self.tile(&name)?;
                        let i = s.apps.iter().position(|a| a.name == name)?;
                        // (the first touch on another one says that it is about that, and does nothing else)
                        if self.chosen.as_ref() != Some(&name) {
                            self.chooses(&name, home, s, now);
                            self.in_sight(i, home, now);
                            return None;
                        }
                        let t = &self.tiles[k];
                        let into = [at.0 as f32 - t.at[0].value, at.1 as f32 + self.sees(home) - t.at[1].value].map(|v| v / SCALE);
                        // (a list has one size, and all of a row is its name)
                        Some(if home.index || home.on_name(s, i, into) { Out::Name(name) } else { Out::Other(name) })
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }
    fn dropped(&mut self, at: (i32, i32), speed: (f32, f32), home: &mut Home, s: &mut State, now: Instant) -> Option<Out> {
        self.follows(at, home, now);
        self.as_before(home, s, now);
        // (held, and let go where it was: nothing was done)
        let stayed = self.hand.as_ref().is_some_and(|h| h.went < gesture::SLOP);
        if !stayed {
            fp::feel::haptic("commit");
        }
        let (name, meant, was) = self.hand.as_ref().map(|h| (h.name.clone(), h.meant, h.was.clone()))?;
        match meant {
            // (main.rs says whether it can go, and `away` takes it out of the hand)
            Some(Which::Trash) => return Some(Out::Thrown(name)),
            Some(which) => home.bins.closes(which, now),
            None => {}
        }
        self.lets_go(home, s, speed, now);
        if let Some(i) = s.apps.iter().position(|a| a.name == name).filter(|_| stayed) {
            self.in_sight(i, home, now);
        }
        if let Some(which) = meant { Some(if which == Which::Mod { Out::Mod(name) } else { Out::Source(name) }) } else { (was != s.apps).then_some(Out::Moved) }
    }

    // ---- what comes of it

    /// What a finger did is done. Some: that app is to be given another name (main.rs has the sheet for it).
    #[allow(clippy::too_many_arguments)]
    pub fn does(&mut self, out: Out, home: &mut Home, s: &mut State, throws: &mut Throws, installed: &[App], visit: usize, now: Instant) -> Option<String> {
        match out {
            Out::Name(name) => return Some(name),
            Out::Moved => saves(home),
            Out::Other(name) => self.other_size(&name, home, s, now),
            Out::Ends => {
                self.end(home, s, now);
                fp::feel::haptic("tick");
            }
            // (main.rs goes on to Violet or to the App Store with it)
            Out::Mod(_) | Out::Source(_) => self.end(home, s, now),
            Out::Thrown(name) => self.throws(&name, home, s, throws, installed, visit, now),
            Out::Back(finger) => {
                if let Some(name) = throws.back(&mut home.layout) {
                    s.apps = home.layout.visible(installed, visit);
                    home.arrange_for(&s.apps, s);
                    self.comes(home, s, &name, finger, now);
                }
            }
        }
        None
    }
    fn throws(&mut self, name: &str, home: &mut Home, s: &mut State, throws: &mut Throws, installed: &[App], visit: usize, now: Instant) {
        let (Some(i), Some(way)) = (s.apps.iter().position(|a| a.name == name), self.knows.can(name).go) else { return self.lets_go(home, s, (0.0, 0.0), now) };
        let title = crate::edit::renamed(name).unwrap_or_else(|| crate::ui::display_label(&s.apps[i]).to_string());
        let names = |apps: &[App]| apps.iter().map(|a| a.name.clone()).collect::<Vec<_>>();
        let (before, after) = (names(&s.apps), names(&Self::without(home, s, i)));
        home.layout.order = after.clone();
        throws.throw(&mut home.layout, Thrown { id: name.into(), title, way }, before, after, now);
        s.apps = home.layout.visible(installed, visit);
        home.arrange_for(&s.apps, s);
        self.away(home, name, i, now);
    }
    /// What lay in the trash cannot be had back any more.
    pub fn keeps_no_more(&self, home: &mut Home, s: &State, now: Instant) {
        home.bins.has = false;
        if home.editing && !self.ends {
            // (while something is carried it stands as it does, `nothing_carried`)
            if self.hand.is_none() {
                self.foot(home, s, now);
            }
        } else {
            home.bins.falls(now);
        }
    }

    // ---- a frame

    /// Home goes on under a tile that is held at its top or over its foot.
    fn goes_on(&mut self, home: &mut Home, dt: f32, now: Instant) {
        let Some(h) = self.hand.as_ref() else { return };
        let y = h.at.1 as f32 / SCALE;
        // (a tile that is only held, low on the glass or high up, pushes nothing on)
        let deep = if h.went < WAY || h.near(&home.bins).is_some() {
            0.0
        } else if y < TOP {
            -((TOP - y) / TOP).clamp(0.2, 1.0)
        } else if y > FOOT.0 {
            ((y - FOOT.0) / (FOOT.1 - FOOT.0)).clamp(0.2, 1.0)
        } else {
            0.0
        };
        self.edge = if deep == 0.0 { None } else { self.edge.or(Some(now)) };
        let wants = if self.edge.is_some_and(|since| now.saturating_duration_since(since) >= BEFORE_IT_RUNS) { deep * FASTEST } else { 0.0 };
        self.runs.aim_at(wants, now);
        self.runs.advance(now, &RUNS, 0.5);
        if self.runs.value == 0.0 {
            self.exact = home.scroll;
            return;
        }
        // (the exact way is kept, and Home stands on whole pixels)
        let max = home.max_scroll();
        self.exact = (self.exact + self.runs.value * dt).clamp(0.0, max);
        if (self.exact <= 0.0 && self.runs.value < 0.0) || (self.exact >= max && self.runs.value > 0.0) {
            self.runs.set(0.0);
        }
        let was = home.scroll;
        home.scroll = bento::snap_within(self.exact, max);
        if home.scroll != was {
            let at = h.at;
            if let Some(h) = self.hand.as_mut() {
                h.rests = (at, now);
            }
            self.follows(at, home, now);
        }
    }

    /// One picture further.
    pub fn step(&mut self, home: &mut Home, s: &mut State, now: Instant) {
        let dt = self.seen.replace(now).map_or(0.0, |was| now.saturating_duration_since(was).as_secs_f32().min(0.05));
        if let Some(h) = self.hand.as_mut().filter(|h| h.behind.iter().any(|m| m.moving())) {
            h.behind.iter_mut().for_each(|m| m.advance(now, &LIFTS, 0.1));
            let at = h.at;
            self.follows(at, home, now);
        }
        if let Some(p) = self.pull.as_mut().filter(|_| dt > 0.0) {
            p.corner.step(dt);
            let was = std::mem::replace(&mut p.seen, p.corner.shown());
            p.speed = [0, 1].map(|n| (p.seen[n] - was[n]) / dt);
            self.follows_corner();
        }
        if let Some(r) = self.rolls.as_mut() {
            let max = home.max_scroll();
            let goes = r.step(now) || r.tracking();
            home.scroll = bento::snap_within(r.offset().clamp(0.0, max), max);
            self.rolls.take_if(|_| !goes);
        }
        // (nobody moves them, nothing lies in the trash, and nothing is carried: the foot was there for what is back now. After Undo it stood on Home for good)
        if self.ends && self.hand.is_none() && self.has_it.is_none() && !home.bins.has && !home.bins.falling() {
            home.bins.falls(now);
        }
        self.goes_on(home, dt, now);
        self.as_before(home, s, now);
        self.gives(home, s, now);
        if let Some((_, gap)) = self.closes.take_if(|c| now >= c.0) {
            self.flows(home, s, gap, false, now);
        }
        if self.has_it.take_if(|at| now >= *at).is_some() {
            home.bins.closes(Which::Trash, now);
            home.bins.has = true;
            self.foot(home, s, now);
        }
        let held = self.hand.as_ref().map(|h| &h.name).or(self.pull.as_ref().map(|p| &p.name)).cloned();
        let handled = self.chosen.clone().filter(|n| !self.ends && !home.index && self.hand.is_none() && !n.starts_with(crate::edit::SUGGEST));
        let inner = handled.as_ref().and_then(|n| s.apps.iter().position(|a| a.name == *n)).and_then(|i| home.cell(i)).map(|c| self.pull.as_ref().map_or(c.inner(), |p| p.side));
        // (a finger is on the handle)
        let gripped = self.pull.as_ref().map(|p| p.name.clone()).or_else(|| self.down.as_ref().filter(|d| d.corner).and(self.chosen.clone()));
        for t in &mut self.tiles {
            // (it goes from one corner before it comes in the other)
            let side = inner.filter(|_| handled.as_ref() == Some(&t.name));
            if t.handle.value == 0.0 {
                t.side = side.unwrap_or(t.side);
            }
            aims(&mut t.handle, if side == Some(t.side) { 1.0 } else { 0.0 }, now);
            t.handle.advance(now, &LIFTS, 0.01);
            t.dips.take_if(|until| now >= *until);
            if t.grip.has && t.dips.is_none() && gripped.as_ref() != Some(&t.name) {
                t.grip.lets_go(still());
                if self.hand.as_ref().is_none_or(|h| h.name != t.name) {
                    aims(&mut t.tone, 0.0, now);
                }
            }
            t.grip.step(dt);
            if t.waits.is_some_and(|at| now >= at) {
                let at = t.waits.unwrap_or(now);
                t.aim(t.how, at);
            }
            t.at.iter_mut().for_each(|m| m.advance(now, t.how, 0.04));
            t.large.iter_mut().for_each(|m| m.advance(now, t.weight, 0.04));
            t.size.advance(now, if t.how.response == LANDS.response { &LIFTS } else { t.how }, 0.0004);
            if t.over == Over::Low && t.waits.is_none() {
                let pale = if t.far() > PALE.1 * SCALE { -1.0 } else { 0.0 };
                aims(&mut t.tone, pale, now);
            }
            t.tone.advance(now, &LIFTS, 0.01);
            if t.over != Over::Rest && !t.moves() && held.as_ref() != Some(&t.name) {
                t.over = Over::Rest;
            }
        }
        self.tiles.retain(|t| !t.goes || t.moves());
        // (the pictures of the other sizes are only kept of the one it is about)
        for t in self.tiles.iter_mut().filter(|t| self.chosen.as_ref() != Some(&t.name) && t.plain()) {
            let is = t.is;
            t.looks.iter_mut().enumerate().filter(|l| l.0 != is).for_each(|l| *l.1 = None);
        }
        self.slide.advance(now, &GIVES, 0.04);
    }

    /// Where a tile is on the glass, and in which tone.
    fn pose(&self, t: &Tile, scroll: f32) -> (Pose, Tone) {
        let part = |v: f32| (v.clamp(0.0, 1.0) * 256.0).round() as u32;
        let tone = if t.tone.value < 0.0 {
            Tone(fp::g().chassis, part(-t.tone.value * PALE.0))
        } else {
            // (towards black on a light page and towards white on a dark one, so that what is written on it stays as clear)
            let (own, pressed) = [fp::b().key, fp::b().key_pressed].map(|c| (c >> 8 & 255) as f32).into();
            let end = if pressed < own { 0.0 } else { 255.0 };
            Tone(if end == 0.0 { 0xFF00_0000 } else { 0xFFFF_FFFF }, part((HELD * t.tone.value * (pressed - own) / (end - own)).min(0.5)))
        };
        (Pose { x: t.at[0].value, y: t.at[1].value - scroll, size: t.size.value * t.grip.scale() }, tone)
    }
    /// The tiles as they are now, into `c`.
    pub fn draw(&mut self, c: &mut Canvas, home: &mut Home, s: &State, fonts: &violet::Fonts) {
        while self.prepare(home, s, true) {}
        // (one that is between two sizes is drawn out of all three)
        for k in 0..if home.index { 0 } else { self.tiles.len() } {
            if !self.tiles[k].plain() {
                (0..3).filter(|&n| self.tiles[k].looks[n].is_none()).collect::<Vec<_>>().into_iter().for_each(|n| self.draws(k, n, home, s));
            }
        }
        let (all, scroll) = (Rect::new(0, 0, W as i32, H as i32), self.sees(home));
        c.reset_clip();
        if home.has_more_than_tiles() {
            let page = self.page.take().filter(|p| p.1 == home.scroll).unwrap_or_else(|| {
                let mut own = Canvas::new(W, H);
                home.bare = true;
                home.draw(&mut own, fonts, s, all);
                home.bare = false;
                own.reset_clip();
                (own, home.scroll)
            });
            let by = self.slide.value.round() as i32;
            if by == 0 {
                c.copy_rows(&page.0, 0, H as i32);
            } else {
                c.fill(all, fp::g().chassis);
                for y in (0..H as i32).filter(|y| (0..H as i32).contains(&(y - by))) {
                    let (to, from) = (y as usize * W, (y - by) as usize * W);
                    c.px[to..to + W].copy_from_slice(&page.0.px[from..from + W]);
                }
            }
            self.page = Some(page);
        } else {
            c.fill(all, fp::g().chassis);
        }
        let mut order: Vec<&Tile> = self.tiles.iter().collect();
        order.sort_by_key(|t| t.over);
        self.handled = order.iter().any(|t| t.handle.value > 0.0);
        for t in order {
            let Some(look) = t.look() else { continue };
            let (at, tone) = self.pose(t, scroll);
            let large = t.large.map(|m| m.value);
            match &t.looks {
                [Some(q), Some(h), Some(f)] if !t.plain() => Grown { looks: [q, h, f], at: [at.x, at.y], large, size: at.size, bulge: t.grip.bulge().map(|v| v * SCALE), side: t.side }.lay(c, tone, all),
                _ => look.lay(c, at, tone, all),
            }
            if t.handle.value > 0.0 {
                let round = fp::look().corner.tile;
                let r = round - HANDLE_IN;
                let ground = tone.of(look.plate());
                // (a tone of the tile it lies on, between that and ink)
                let ink = piece::other(ground, fp::b().ink_1, fp::g().chassis);
                let middle = piece::lower_corner([at.x, at.y], large, at.size, t.side, round * SCALE);
                t.grip.draw(c, middle, r * SCALE * at.size, SCALE, t.side, (violet::canvas::mix(ground, ink, HANDLE_TONE), ink), t.handle.value);
            }
        }
        home.draw_own_status(c, s);
    }
    /// A frame: a picture further, the foot over it. Something may still be to be drawn (`prepare`): one tile of that.
    pub fn frame(&mut self, c: &mut Canvas, home: &mut Home, s: &mut State, fonts: &violet::Fonts, now: Instant) {
        self.step(home, s, now);
        home.bins.step(now);
        self.draw(c, home, s, fonts);
        home.bins.lay(c);
        self.laid = home.bins.stamp();
        self.owes = self.prepare(home, s, false);
    }
}
fn saves(home: &Home) {
    if let Err(err) = home.layout.save() {
        println!("home: layout save: {err}");
    }
}

#[cfg(test)]
mod tests;
