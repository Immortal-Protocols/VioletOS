//! Home while its tiles can be moved, thrown away and opened to everybody (773 of the canvas). The owner, 27 December: "hold long and then all widgets wiggling, plus maybe at the bottom then a trash and an open source that you can
//! drag it in"; and on the 28th, when they saw every tile turn to and fro: "what is this wiggling, that's super weird, that's not the wiggle I meant, also I think without the wiggle it's just better". So nothing moves here but what a
//! finger moves and what makes room for it. That they can be moved is seen by the foot, and by Done. While nobody touches Home it is not drawn at all (`rests`).
//!
//! It begins with the tile that is held (hold.rs): that lifts under the finger and is in the hand (`lifts`), and the same finger carries it on. Let go without having gone anywhere it lies down again, and all of them can still be moved. A tap
//! on the name of the one it is about gives it another one; Done at the phone's top edge, or a touch where nothing is, ends it.
//!
//! **A finger on a tile has it at once** (version 28; the owner, 28 December: "right now it's very hard to move them around. It is possible, but it's like not really responsive"). It lifts in the picture after the touch and is where the
//! finger is from the first point on; let go within `SLOP` it was a tap. (Until then it had to go 10 points first, more if it went fast, and a quick push up or down was for Home: of 200 fingers 98 brought a tile to where they carried it, of
//! the fast ones none.) Home itself is moved beside the tiles, by two fingers wherever they are (`fingers`), and by a tile that is held near the top or the foot, the faster the nearer.
//!
//! **The others make room** as soon as its middle is over theirs (`ways::over`), all at once and on one spring, and go back in the moment it does: how they stand is always worked out from how they stood as it was taken. Tiles of one size
//! change places, however far they are from each other, and of different sizes as few move as can be (`ways::orders`). Where it would lie its place is seen in the ground (`Place`). Thrown, it goes to where it is thrown. One that crosses others
//! goes under them, so never more than two lie over each other, the carried one not counted. (Until then the finger had to rest for 0.12 s, and they went one after the other; that is how a gap in the trash still closes.)
//!
//! **One of them is the one it is about**: the tile that was held or picked up last, or touched since (`chosen`). A tap on that one gives it the next of the four sizes, a quarter, half, flat, whole; the others make room as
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
use crate::hold::{aims, still, Can, Knows, HOLDS};
use crate::piece::{self, Grown, Look, Pose, Shape, Tone};
use crate::trail::Trail;
use crate::ui::{App, State};
use violet::faceplate::{
    self as fp,
    spring::{self, Motion},
    tokens::{gesture, Spring},
    SCALE,
};
use violet::{Canvas, Pinch, PinchEvent, Rect, H, W};

/// Others make room; one that was let go comes down; into the trash and out of it; larger in the hand; how fast Home goes on under it.
const GIVES: Spring = spring::spring(0.34, 1.0);
const LANDS: Spring = spring::spring(0.38, 1.0);
const INTO: Spring = spring::spring(0.36, 1.0);
const BACK: Spring = spring::spring(0.44, 1.0);
const LIFTS: Spring = spring::spring(0.20, 1.0);
const TAKEN: Spring = spring::spring(0.13, 1.0);
const RUNS: Spring = spring::spring(0.30, 1.0);
/// As large in the hand, and as small in the trash.
const LIFT: f32 = 1.03;
const SMALL: f32 = 0.16;
/// So far ahead of itself a tile is that goes, for the others (seconds); thrown it goes on for so long. Faster than this (points a second) it shoots over them, and nobody gives way before it is slower.
const AHEAD: f32 = 0.06;
const THROWN: f32 = 0.10;
const SHOOTS: f32 = 1000.0;
/// For so long after a tile was taken no picture is made beside those one sees.
const NOTHING_ELSE: Duration = Duration::from_millis(100);
/// The speed of a finger is taken over so long (seconds).
const FEELS: f32 = 0.03;
/// So much later than the one before it each of them sets off (seconds), so that the one before has begun to leave the place it goes to: all of them set off softly. The last of them so much later than the first at the most.
const EACH: f32 = 0.05;
const LAST: f32 = 0.2;
/// The gap one leaves by going into the trash closes a moment later; and then the trash has it.
const CLOSES: Duration = Duration::from_millis(90);
const HAS_IT: Duration = Duration::from_millis(200);
/// Home goes on under a tile that is held near the top or over the foot: from here on (points), after so long, so fast at the most (points a second), the faster the nearer it is.
const TOP: f32 = 88.0;
const FOOT: (f32, f32) = (610.0, 694.0);
const BEFORE_IT_RUNS: Duration = Duration::from_millis(200);
const FASTEST: f32 = 900.0;
/// Down to here nothing of a tile lies under what stands at the foot (points).
const CLEAR: f32 = 680.0;
/// From here on (device px) a finger comes from the foot of the glass; up from there, moving is over.
const FROM_FOOT: i32 = 1564;
/// The tile in the hand is told from what is under it by its tone alone, twice as far from its own as a pressed one's is; and one that goes under others is so much paler until it is this near to its place (points). (The owner, 28
/// December: "when dragging around widgets they have a white edge around them, I don't get that". It had kept the gap round itself that all of them have between them.)
const HELD: f32 = 2.0;
const PALE: (f32, f32) = (0.4, 30.0);
/// So far a finger has to go with a tile (points) before what it was on as it took that is meant.
const WAY: f32 = 24.0;
/// The handle lies about the corner's own centre, 5 (points) from the tile's edge: its middle so far; and a finger that is on it has it, so far in from the corner and so far out. (Until version 28 it was 42 to each side, a quarter of the
/// width of a tile: who took a tile low at its side had its corner.)
const HANDLE_IN: f32 = 6.25;
const HAS_CORNER: (f32, f32) = (34.0, 10.0);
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
    /// It goes across others: under them.
    Low,
    Rest,
    Moves,
    /// In the hand, or on its way from there, or to the trash.
    Held,
}
struct Tile {
    name: String,
    /// Its picture in each of the sizes there are (bento.rs `TileSize::ALL`), as far as they are made, and which of them it has. (In a list all have the first.)
    looks: [Option<Look>; 4],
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
    /// It was let go: as large as it was in the hand, and in that tone, until it is near to its place. (In its own tone one did not see where it ended on those it flew over: that cut the names of them.)
    lands: bool,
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
        self.waits.is_some() || self.lands || self.grip.moving() || self.at.iter().chain(&self.large).chain([&self.size, &self.tone, &self.handle]).any(|m| m.moving())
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
    /// It has a picture, and is seen as none of them: it is on its way from one size to another, or a finger has its corner. (One below the glass that has no picture yet is not: until version 28 every one of those was drawn in all of its sizes
    /// in the picture after the hold. With twenty tiles Home stood still for a tenth of a second, just as one pulled.)
    fn between(&self) -> bool {
        self.look().is_some() && !self.plain()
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
    /// When it was taken.
    since: Instant,
    /// Where the finger was in the picture before, and how fast it goes (device px a second).
    seen: (i32, i32),
    speed: [f32; 2],
    /// How they stood when it was picked up.
    was: Vec<App>,
    /// Every place it can have, and which of them it is over.
    ways: ways::Ways,
    can: Can,
    /// What it is held over.
    meant: Option<Which>,
    /// Where the finger took it, and how far it has been from there (points).
    from: (i32, i32),
    went: f32,
}
/// Two fingers have Home: which of them carries a tile meanwhile, if one does.
struct Two {
    carries: Option<u16>,
}
/// Where the tile in the hand would lie: its place on Home's page (device px), how large that is, and how much of it is seen.
struct Place {
    at: [i32; 2],
    large: (i32, i32),
    seen: Motion,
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
    /// It was about the tile it is on already.
    about: bool,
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

/// What a tap does.
enum Tap {
    /// It is about that one now, and that is all.
    About(String),
    Does(Out),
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
    /// Pictures that are not needed any more (`gives_back`).
    gone: Vec<Look>,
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
    /// Every finger on the glass, where the phone says so; two of them that have Home; and the one it was about before the first of them came.
    fingers: Pinch,
    two: Option<Two>,
    before: Option<String>,
    /// A tap, if it was one: another finger may have come down in the same moment (`fingers`).
    tap: Option<Tap>,
    /// Where the tile in the hand would lie; and where it would have, as long as that is still seen.
    places: Vec<Place>,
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
    if home.index { 0 } else { home.size(name).of_all() }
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

/// The row the band begins with that has this one in it (bento/rows.rs).
fn band(cells: &[bento::Cell], row: usize) -> usize {
    bento::rows::top(cells, row)
}
/// Every place the tile `name` can have.
fn ways_of(home: &Home, s: &State, name: &str) -> ways::Ways {
    let i = s.apps.iter().position(|a| a.name == name).unwrap_or(0);
    if home.index {
        return ways::Ways::of(&home.cells, i, true, |on| Some((0..on.len()).map(|row| bento::Cell { column: 0, row, width: 4, height: 1 }).collect()));
    }
    // (Missions is always the first in Studio: the owner, 9 December)
    let missions = s.apps.first().is_some_and(|a| a.name == "missions");
    let stays = missions && fp::studio::on();
    ways::Ways::of(&home.cells, i, false, |on| {
        if stays && on.first() != Some(&0) {
            return None;
        }
        Some(home.places(on.iter().map(|&k| home.cells[k].dims()), missions && on.first() == Some(&0))).filter(|c| !stays || c[0] == home.cells[0])
    })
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
            (t.waits, t.over, t.goes, t.lands) = (None, Over::Rest, false, false);
        }
        (self.hand, self.pull, self.down, self.rolls, self.ends, self.seen) = (None, None, None, None, calm, None);
        (self.two, self.tap) = (None, None);
        self.places.clear();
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
        self.ends && !self.handled && self.places.is_empty() && self.hand.is_none() && self.down.is_none() && self.closes.is_none() && self.has_it.is_none() && !self.slide.moving() && !self.tiles.iter().any(Tile::moves)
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
            && self.places.is_empty()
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
    /// Its pictures are let go of, one with every turn of the loop from now on (`gives_back`).
    pub fn forget(&mut self) {
        let mut gone = std::mem::take(&mut self.gone);
        gone.extend(self.tiles.drain(..).flat_map(|t| t.looks.into_iter().flatten()));
        *self = Board { knows: std::mem::take(&mut self.knows), done_here: self.done_here, gone, ..Board::default() };
    }
    /// One picture nobody needs any more gives its memory back; true: there are more. (Together they are some megabytes, which the phone takes back page by page: at Done Home stood still for 40 ms, 28 December.)
    pub fn gives_back(&mut self) -> bool {
        self.gone.pop();
        !self.gone.is_empty()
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
        let of = |none: bool, near: bool| self.tiles.iter().position(|t| (if none { t.look().is_none() } else { t.old }) && (in_sight(t) || !near)).map(|k| (k, self.tiles[k].is));
        // (after those in sight the one it is about in its other sizes, for the finger that may take its corner; and then those one comes to later)
        let about = self.chosen.as_ref().filter(|_| !home.index && !self.ends).and_then(|n| self.tile(n)).and_then(|k| Some((k, self.tiles[k].looks.iter().position(Option::is_none)?)));
        let next = of(true, true).or_else(|| if seen { None } else { of(false, true).or(about).or_else(|| of(true, false)).or_else(|| of(false, false)) });
        next.map(|(k, n)| self.draws(k, n, home, s)).is_some()
    }
    fn shape(&mut self, (w, h): (i32, i32)) -> Rc<Shape> {
        self.shapes.iter().find(|s| s.size() == (w, h)).cloned().unwrap_or_else(|| {
            let shape = Shape::of(w as usize, h as usize);
            self.shapes.push(shape.clone());
            shape
        })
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
        let shape = self.shape((w, h));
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
        self.tiles.push(Tile { name: name.into(), looks: Default::default(), is: which(home, name), old: false, at: [Motion::at(0.0); 2], size: Motion::at(1.0), tone: Motion::at(0.0), goal: [0.0; 2], waits: None, how: &GIVES, over: Over::Rest, goes: false, lands: false, large: large(home, i), weight: &GIVES, handle: Motion::at(0.0), side: 1.0, grip: Default::default(), dips: None });
        self.tiles.len() - 1
    }
    /// Every tile that has another place now goes there, all at once and on one spring. One that crosses others, which stand or come the other way, goes under them.
    fn gives_way(&mut self, home: &Home, s: &State, now: Instant) {
        let held = self.hand.as_ref().map(|h| h.name.clone());
        let bounds = |at: [f32; 2], to: [f32; 2], (w, h): (i32, i32)| [at[0].min(to[0]), at[1].min(to[1]), at[0].max(to[0]) + w as f32, at[1].max(to[1]) + h as f32];
        // which tile, over what it goes, and which way
        let mut all: Vec<(usize, [f32; 4], [f32; 2])> = Vec::new();
        for (i, app) in s.apps.iter().enumerate() {
            let (Some(k), Some(to)) = (self.tile(&app.name), spot(home, i)) else { continue };
            let t = &mut self.tiles[k];
            t.goal = to;
            if held.as_ref() == Some(&t.name) {
                continue;
            }
            let at = t.at.map(|m| m.value);
            all.push((k, bounds(at, to, t.large()), [to[0] - at[0], to[1] - at[1]]));
        }
        let small = |k: usize| { let (w, h) = self.tiles[k].large(); (w * h, k) };
        let crosses = |(k, a, way): &(usize, [f32; 4], [f32; 2])| all.iter().any(|(other, b, goes)| {
            let meet = a[2].min(b[2]) - a[0].max(b[0]) > 2.0 && a[3].min(b[3]) - a[1].max(b[1]) > 2.0;
            other != k && meet && (*goes == [0.0; 2] || way[0] * goes[0] + way[1] * goes[1] < 0.0 && small(*k) < small(*other))
        });
        let low: Vec<bool> = all.iter().map(crosses).collect();
        for ((k, _, way), low) in all.into_iter().zip(low) {
            let t = &mut self.tiles[k];
            if way == [0.0; 2] && !t.moves() {
                continue;
            }
            // (one that still comes down out of the hand stays over them; and nobody comes up from under another before it is there)
            if t.over != Over::Held && !still() {
                t.over = if low || t.over == Over::Low { Over::Low } else { Over::Moves };
            }
            let how = if t.over == Over::Held { t.how } else { &GIVES };
            t.aim(how, now);
        }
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
            (h.was, h.ways) = (s.apps.clone(), ways_of(home, s, &h.name));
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
        bento::rows::read(&home.cells).into_iter().map(|i| s.apps[i].clone()).collect()
    }
    /// The order of `s` once tile `i` is gone.
    pub fn without(home: &Home, s: &State, i: usize) -> Vec<App> {
        let on = if even(home) { moved(&home.cells.iter().map(|c| c.column).collect::<Vec<_>>(), i, None) } else { bento::rows::around(&home.cells, i, None) };
        on.into_iter().map(|k| s.apps[k].clone()).collect()
    }

    // ---- the hand

    /// Tile `k` is picked up by a finger that came down at `from` and is at `finger` now.
    fn takes(&mut self, k: usize, from: (i32, i32), finger: (i32, i32), home: &mut Home, s: &State, now: Instant) {
        let scroll = px(home.scroll);
        let t = &mut self.tiles[k];
        (t.waits, t.over, t.how, t.lands) = (None, Over::Held, &LANDS, false);
        let grab = (from.0 - t.at[0].value.round() as i32, from.1 - (t.at[1].value.round() as i32 - scroll));
        // (it may be on its way from another finger: it is where it is, and this one has it there)
        t.at.iter_mut().for_each(|m| m.set(m.value));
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
        let ways = ways_of(home, s, &name);
        self.hand = Some(Hand { name, grab, at: finger, behind, since: now, seen: finger, speed: [0.0; 2], was: s.apps.clone(), ways, can: Can::default(), meant: None, from: finger, went: 0.0 });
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
    /// The others stand as they have to for where it is held: over another place they give way, all of them at once; over its own, or near to the foot, they stand as they stood before it was picked up. `thrown`: it is let go with this speed
    /// (points a second), and has the place it goes to.
    fn gives(&mut self, home: &mut Home, s: &mut State, thrown: Option<(f32, f32)>, now: Instant) {
        let Some(h) = self.hand.as_mut() else { return };
        let at_the_foot = h.near(&home.bins).is_some() || home.bins.shown() && h.went > WAY && h.at.1 as f32 / SCALE > FOOT.1;
        let over = if at_the_foot {
            0
        } else if thrown.is_none() && (self.runs.value != 0.0 || self.two.is_some() || h.speed[0].hypot(h.speed[1]) > SHOOTS * SCALE) {
            return;
        } else {
            let held = home.on_grid([(h.at.0 - h.grab.0) as f32, (h.at.1 - h.grab.1 + px(home.scroll)) as f32]);
            let ahead = thrown.map_or(h.speed.map(|v| v * AHEAD), |v| [v.0, v.1].map(|v| v * SCALE * THROWN));
            h.ways.over(held, ahead.map(|v| v / (bento::STEP * SCALE)), thrown.is_some())
        };
        if over == h.ways.now {
            return;
        }
        h.ways.now = over;
        let order: Vec<App> = h.ways.order().iter().map(|&k| h.was[k].clone()).collect();
        self.scrolls(home, |home| Self::orders(home, s, order), now);
        self.gives_way(home, s, now);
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
        // (let go exactly over its place it has none: it kept that, and was ahead of the others the next time they went together)
        t.at.iter_mut().zip([speed.0, speed.1]).zip(to).filter(|((m, _), to)| m.value != *to).for_each(|((m, v), _)| m.velocity = v * SCALE);
        t.aim(&LANDS, now);
        t.lands = true;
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
            (t.over, t.goes, t.lands) = (Over::Held, true, false);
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
                t.lands = true;
            }
        }
        self.flows(home, s, s.apps.len(), false, now);
    }

    // ---- how large it is

    /// The tile `name` gets the next one of the sizes: its corner goes there, and the others make room for it, or close up.
    pub fn other_size(&mut self, name: &str, home: &mut Home, s: &mut State, now: Instant) {
        self.sizes(name, home.size(name).next(), home, s, now);
        self.lands(name, 1.0, [0.0; 2], home, s, now);
        // (tapped at its corner it has been taken there, and is held for a moment; on the rest of it, it was lifted, and lies down as it goes)
        if let Some(t) = self.tiles.iter_mut().find(|t| t.name == name && t.grip.has) {
            t.dips = Some(now + DIPS);
        }
    }
    /// It is a tile of that size from now on, but for how large it is seen; and the others make room for it, or close up, from how Home was before it got another size for the first time (`Base`).
    /// (Pulled, it stays where it is seen. The owner's phone, 28 December: a tile of the whole width, pulled to half of it, went up two rows into a gap that another had closed before, away from under the finger.)
    fn sizes(&mut self, name: &str, size: TileSize, home: &mut Home, s: &mut State, now: Instant) {
        let (Some(i), Some(k)) = (s.apps.iter().position(|a| a.name == name), self.tile(name)) else { return };
        let stood = home.cell(i);
        let holds = |b: &Base| b.name == name && b.now.iter().eq(s.apps.iter().map(|a| &a.name)) && (self.pull.is_none() || band(&b.cells, b.cells[b.at()].row) == band(&home.cells, stood.map_or(0, |c| c.row)));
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
            let own = bento::Cell { column: if width == 4 { 0 } else { was.column }, row: if height == 2 || width == 4 { band(&b.cells, was.row) } else { was.row }, width, height };
            bento::rows::around(&b.cells, i, Some(own)).into_iter().map(|k| b.apps[k].clone()).collect()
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
            if v != 0.0 && by[n] != 0.0 {
                t.large[n].velocity = v;
            }
            // (the side that stays, stays)
            t.at[n].velocity = if n == 0 && side < 0.0 && far[n] != 0.0 { -v } else { 0.0 };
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
        home.stays = s.apps.iter().position(|a| a.name == t.name).and_then(|i| home.cell(i)).map(|c| (t.name.clone(), band(&home.cells, c.row)));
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
        self.down = Some(Down { at, corner: false, came: 0, about: false, on: On::Tile(self.tiles[k].name.clone()), moved: true, trail });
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
        // (two of them have Home: `fingers`)
        if self.two.as_ref().is_some_and(|t| t.carries.is_none()) {
            return None;
        }
        match kind {
            TOUCH_DOWN => {
                self.lets_go(home, s, (0.0, 0.0), now);
                self.leaves(home, s, [0.0; 2], now);
                // (Home still goes somewhere: it stays where it is seen)
                if self.slide.value != 0.0 {
                    home.scroll = bento::snap_within(self.sees(home) / SCALE, home.max_scroll());
                    self.slide = Motion::at(0.0);
                }
                // (Home still goes on by itself: a finger stops it, and has it from there; that is no tap on what is under it)
                let caught = self.rolls.as_mut().is_some_and(|r| r.down(at.1 as f32 / SCALE, t_us, now));
                self.rolls.take_if(|_| !caught);
                if self.tap.take().is_none() {
                    self.before = self.chosen.clone();
                }
                let on = self.at(home, at.0, at.1);
                match &on {
                    // (it opens for what can be done with a touch)
                    On::Bin(which) if *which != Which::Done && (home.bins.has || self.chosen.is_some()) => home.bins.opens(Some(*which), now),
                    _ => {}
                }
                let corner = !matches!(on, On::Bin(_) | On::Foot) && self.on_corner(home, at.0, at.1);
                let about = matches!(&on, On::Tile(name) if self.chosen.as_ref() == Some(name));
                self.down = Some(Down { at, corner, came: t_us, about, on: on.clone(), moved: caught, trail: Trail::new(at.0, at.1, t_us) });
                if corner {
                    self.rolls = None;
                    self.grips(now);
                } else if let On::Tile(name) = &on {
                    // (one that comes from the glass's own foot may be on its way up, as one leaves everything: it says so in a moment)
                    if let Some(k) = self.tile(name).filter(|_| !self.ends && (at.1 < FROM_FOOT || t_us == 0)) {
                        self.rolls = None;
                        self.takes(k, at, at, home, s, now);
                    }
                }
                None
            }
            TOUCH_MOVE => {
                let d = self.down.as_mut()?;
                d.trail.push(at.0, at.1, t_us);
                if self.hand.is_some() {
                    self.follows(at, home, now);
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
                match d.on.clone() {
                    // (up out of it)
                    On::Bin(Which::Trash) if home.bins.has && dy < 0.0 => Some(Out::Back(Some(at))),
                    // (up from the glass's own foot, as one leaves everything)
                    _ if !self.ends && came > 0 && upright && dy < 0.0 && from.1 >= FROM_FOOT => Some(Out::Ends),
                    // (beside the tiles it is Home that goes)
                    On::Nothing if !self.ends => {
                        self.rolls(from.1, came, home, now);
                        self.rolls.as_mut()?.moved(at.1 as f32 / SCALE, t_us);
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
                if let Some(h) = self.hand.as_ref() {
                    // (it has not gone from where it was taken: a tap, if it was no longer than that; what is held any longer lies down again, and nothing is done)
                    let tap = !d.moved && h.went < gesture::SLOP && t_us.saturating_sub(d.came) < HOLDS.as_micros() as u64;
                    if !tap {
                        return self.dropped(at, speed, home, s, now);
                    }
                    self.lets_go(home, s, (0.0, 0.0), now);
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
                let does = match d.on {
                    _ if d.moved => return None,
                    On::Bin(Which::Trash) if home.bins.has => Tap::Does(Out::Back(None)),
                    // (nothing has to be carried there: a touch is for the one it is about)
                    On::Bin(which @ (Which::Trash | Which::Mod | Which::Source)) if !self.ends => {
                        let name = self.chosen.clone()?;
                        Tap::Does(match which { Which::Trash => Out::Thrown(name), Which::Mod => Out::Mod(name), _ => Out::Source(name) })
                    }
                    On::Bin(Which::Done) | On::Nothing if !self.ends => Tap::Does(Out::Ends),
                    On::Tile(name) if !self.ends && !name.starts_with(crate::edit::SUGGEST) => {
                        let k = self.tile(&name)?;
                        let i = s.apps.iter().position(|a| a.name == name)?;
                        let t = &self.tiles[k];
                        let into = [at.0 as f32 - t.at[0].value, at.1 as f32 + self.sees(home) - t.at[1].value].map(|v| v / SCALE);
                        // (the first touch on another one says that it is about that, and does nothing else; a list has one size, and all of a row is its name)
                        if !d.about { Tap::About(name) } else { Tap::Does(if !d.corner && (home.index || home.on_name(s, i, into)) { Out::Name(name) } else { Out::Other(name) }) }
                    }
                    _ => return None,
                };
                // (where the phone says of every finger where it is, it says in the same moment whether this one has gone, or a second one has come: `fingers`)
                self.tap = Some(does);
                if self.fingers.count() == 0 { self.taps(home, s, now) } else { None }
            }
            _ => None,
        }
    }
    /// It was a tap.
    fn taps(&mut self, home: &mut Home, s: &State, now: Instant) -> Option<Out> {
        match self.tap.take()? {
            Tap::Does(out) => Some(out),
            Tap::About(name) => {
                self.chooses(&name, home, s, now);
                self.in_sight(s.apps.iter().position(|a| a.name == name)?, home, now);
                None
            }
        }
    }
    /// Home goes with a finger that came down at this height (device px).
    fn rolls(&mut self, from: i32, came: u64, home: &Home, now: Instant) {
        let mut r = fp::scroll::Scroller::new(H as f32 / SCALE, home.max_scroll()).hard_start(true);
        r.set(home.scroll);
        r.down(from as f32 / SCALE, came, now);
        self.rolls = Some(r);
    }
    /// Each of several fingers, where the phone says of all of them where they are (`violet::enable_multitouch`: main.rs asks for that while Home is changed). Two of them have Home, wherever they are: what the first one had taken lies down
    /// again; but if it has carried that somewhere already it goes on with it, and Home goes with the other.
    pub fn fingers(&mut self, e: &violet::Event, t_us: u64, home: &mut Home, s: &State, now: Instant) -> Option<Out> {
        use violet::device::{MT_DOWN, MT_UP};
        self.owes = true;
        let there = e.value & 255;
        if e.kind == MT_DOWN && there == 1 {
            self.fingers.reset();
        }
        let was = self.fingers.slot(e.code).map_or(e.y as f32, |p| p.1);
        match self.fingers.feed(e) {
            Some(PinchEvent::Start { cy, .. }) if !self.ends && self.pull.is_none() => {
                self.tap = None;
                let carries = self.hand.as_ref().filter(|h| h.went >= gesture::SLOP).map(|h| h.at);
                self.rolls = None;
                if carries.is_none() {
                    self.lets_go(home, s, (0.0, 0.0), now);
                    self.leaves(home, s, [0.0; 2], now);
                    self.down = None;
                    home.bins.opens(None, now);
                    if self.chosen != self.before {
                        self.chosen = self.before.clone();
                        self.foot(home, s, now);
                    }
                    self.rolls(cy.round() as i32, t_us, home, now);
                }
                let far = |id: u16, at: (i32, i32)| self.fingers.slot(id).map_or(f32::MAX, |p| (p.0 - at.0 as f32).hypot(p.1 - at.1 as f32));
                let carries = carries.and_then(|at| (0..16).min_by(|a, b| far(*a, at).total_cmp(&far(*b, at))));
                self.two = Some(Two { carries });
            }
            Some(PinchEvent::Move { cy, .. }) => match (&self.two, self.rolls.as_mut()) {
                (Some(Two { carries: None }), Some(r)) => r.moved(cy / SCALE, t_us),
                (Some(Two { carries: Some(id) }), _) if *id != e.code => {
                    self.exact = (self.exact - (e.y as f32 - was) / SCALE).clamp(0.0, home.max_scroll());
                    home.scroll = bento::snap_within(self.exact, home.max_scroll());
                    if let Some(at) = self.hand.as_ref().map(|h| h.at) {
                        self.follows(at, home, now);
                    }
                }
                _ => {}
            },
            Some(PinchEvent::End { .. }) => {
                if let Some(r) = self.rolls.as_mut().filter(|_| self.two.is_some()) {
                    r.up(t_us, now);
                }
                self.two.take_if(|t| t.carries.is_some());
            }
            _ => {}
        }
        if e.kind == MT_UP && there == 0 {
            self.fingers.reset();
            self.two = None;
            return self.taps(home, s, now);
        }
        None
    }
    fn dropped(&mut self, at: (i32, i32), speed: (f32, f32), home: &mut Home, s: &mut State, now: Instant) -> Option<Out> {
        self.follows(at, home, now);
        // (held, and let go where it was: nothing was done)
        let stayed = self.hand.as_ref().is_some_and(|h| h.went < gesture::SLOP);
        // (a finger that has slowed down over the place it wants throws nothing, however fast it was a moment before)
        let speed = self.hand.as_ref().map_or(speed, |h| if h.speed[0].hypot(h.speed[1]) < speed.0.hypot(speed.1) * SCALE { (h.speed[0] / SCALE, h.speed[1] / SCALE) } else { speed });
        self.gives(home, s, Some(speed).filter(|_| !stayed), now);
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
            self.follows(at, home, now);
        }
    }

    /// How fast the hand goes.
    fn feels(&mut self, dt: f32) {
        let Some(h) = self.hand.as_mut().filter(|_| dt > 0.0) else { return };
        let was = std::mem::replace(&mut h.seen, h.at);
        let now = [(h.at.0 - was.0) as f32 / dt, (h.at.1 - was.1) as f32 / dt];
        let k = 1.0 - (-dt / FEELS).exp();
        h.speed.iter_mut().zip(now).for_each(|(v, now)| *v += (now - *v) * k);
    }
    /// The place of the tile in the hand is seen in the ground, as large as it is: it was under it all the time, so the first one is there at once; where that is another one now it comes there, and goes where it was. Once the tile lies on it
    /// there is none.
    fn shows_its_place(&mut self, home: &Home, s: &State, now: Instant) {
        let held = self.hand.as_ref().and_then(|h| s.apps.iter().position(|a| a.name == h.name));
        let to = held.and_then(|i| home.tile_rect(i)).map(|r| ([r.x0, r.y0 + px(home.scroll)], (r.width(), r.height())));
        if let Some((at, large)) = to {
            if !self.places.iter().any(|p| (p.at, p.large) == (at, large)) {
                let mut seen = Motion::at(if self.places.is_empty() { 1.0 } else { 0.0 });
                aims(&mut seen, 1.0, now);
                self.places.push(Place { at, large, seen });
            }
        }
        for p in &mut self.places {
            // (let go, it stays until the tile has come down on it)
            let its = self.tiles.iter().find(|t| t.over != Over::Rest && t.goal == p.at.map(|v| v as f32) && t.large() == p.large);
            let stays = if held.is_some() { to == Some((p.at, p.large)) } else { p.seen.target > 0.0 && its.is_some_and(|t| t.over == Over::Held) };
            if held.is_none() && its.is_some_and(|t| t.far() <= 0.5) {
                p.seen.set(0.0);
            } else {
                aims(&mut p.seen, if stays { 1.0 } else { 0.0 }, now);
            }
            p.seen.advance(now, &LIFTS, 0.01);
        }
        self.places.retain(|p| p.seen.value > 0.0 || p.seen.target > 0.0);
    }

    /// One picture further.
    pub fn step(&mut self, home: &mut Home, s: &mut State, now: Instant) {
        let dt = self.seen.replace(now).map_or(0.0, |was| now.saturating_duration_since(was).as_secs_f32().min(0.05));
        if let Some(h) = self.hand.as_mut() {
            h.behind.iter_mut().for_each(|m| m.advance(now, &LIFTS, 0.1));
            // (where the finger was at this picture's own moment, as everything on the phone that goes with one: spring.rs `was_at`)
            let at = self.down.as_ref().and_then(|d| d.trail.at(fp::back::touch_time(now).saturating_sub(fp::back::LOOKS_BACK))).unwrap_or(h.at);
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
        self.feels(dt);
        self.gives(home, s, None, now);
        self.shows_its_place(home, s, now);
        if let Some((_, gap)) = self.closes.take_if(|c| now >= c.0) {
            self.flows(home, s, gap, false, now);
        }
        if self.has_it.take_if(|at| now >= *at).is_some() {
            home.bins.closes(Which::Trash, now);
            home.bins.has = true;
            self.foot(home, s, now);
        }
        let held = self.hand.as_ref().map(|h| &h.name).or(self.pull.as_ref().map(|p| &p.name)).cloned();
        let handled = self.chosen.clone().filter(|n| !self.ends && !home.index && !n.starts_with(crate::edit::SUGGEST));
        // (carried, it keeps its handle where it is, if it had one: that is a part of it)
        let carried = self.hand.as_ref().map(|h| h.name.clone());
        let inner = handled.as_ref().and_then(|n| s.apps.iter().position(|a| a.name == *n)).and_then(|i| home.cell(i)).map(|c| self.pull.as_ref().map_or(c.inner(), |p| p.side));
        // (a finger is on the handle)
        let gripped = self.pull.as_ref().map(|p| p.name.clone()).or_else(|| self.down.as_ref().filter(|d| d.corner).and(self.chosen.clone()));
        for t in &mut self.tiles {
            // (it goes from one corner before it comes in the other)
            let side = if carried.as_ref() == Some(&t.name) { Some(t.side).filter(|_| t.handle.target > 0.0) } else { inner.filter(|_| handled.as_ref() == Some(&t.name)) };
            if t.handle.value == 0.0 {
                t.side = side.unwrap_or(t.side);
            }
            aims(&mut t.handle, if side == Some(t.side) { 1.0 } else { 0.0 }, now);
            t.handle.advance(now, &LIFTS, 0.01);
            if let Some(other) = side.filter(|side| *side != t.side && t.handle.value == 0.0) {
                t.side = other;
                aims(&mut t.handle, 1.0, now);
            }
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
            if t.lands && (t.far() < PALE.1 * SCALE || still()) {
                t.lands = false;
                aims(&mut t.size, 1.0, now);
                aims(&mut t.tone, 0.0, now);
            }
            t.large.iter_mut().for_each(|m| m.advance(now, t.weight, 0.04));
            t.size.advance(now, if t.size.target == LIFT { &TAKEN } else if t.how.response == LANDS.response { &LIFTS } else { t.how }, 0.0004);
            if t.over == Over::Low && t.waits.is_none() {
                let pale = if t.far() > PALE.1 * SCALE { -1.0 } else { 0.0 };
                aims(&mut t.tone, pale, now);
            }
            t.tone.advance(now, if t.size.target == LIFT { &TAKEN } else { &LIFTS }, 0.01);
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
        // (one that is between two sizes is drawn out of all of them)
        for k in 0..if home.index { 0 } else { self.tiles.len() } {
            if self.tiles[k].between() {
                (0..4).filter(|&n| self.tiles[k].looks[n].is_none()).collect::<Vec<_>>().into_iter().for_each(|n| self.draws(k, n, home, s));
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
        // (between the ground and a tile: a place, and no empty tile)
        let well = violet::canvas::mix(fp::g().chassis, fp::b().key, 0.6);
        for (at, large, seen) in self.places.iter().map(|p| (p.at, p.large, p.seen.value)).collect::<Vec<_>>() {
            self.shape(large).fill(c, at[0], at[1] - scroll.round() as i32, well, seen);
        }
        let mut order: Vec<&Tile> = self.tiles.iter().collect();
        order.sort_by_key(|t| t.over);
        self.handled = order.iter().any(|t| t.handle.value > 0.0);
        for t in order {
            let Some(look) = t.look() else { continue };
            let (at, tone) = self.pose(t, scroll);
            let large = t.large.map(|m| m.value);
            match &t.looks {
                [Some(q), Some(h), Some(f), Some(w)] if !t.plain() => Grown { looks: [q, h, f, w], at: [at.x, at.y], large, size: at.size, bulge: t.grip.bulge().map(|v| v * SCALE), side: t.side }.lay(c, tone, all),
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
        // (while a finger goes with a tile, and as one has just been taken, there is nothing beside that: it is made once that rests)
        let goes = self.hand.as_ref().is_some_and(|h| h.speed[0].hypot(h.speed[1]) > SLOW * SCALE || h.behind.iter().any(|m| m.moving()) || now.saturating_duration_since(h.since) < NOTHING_ELSE);
        self.owes = goes || self.prepare(home, s, false);
    }
}
fn saves(home: &Home) {
    if let Err(err) = home.layout.save() {
        println!("home: layout save: {err}");
    }
}

mod ways;
#[cfg(test)]
mod held;
#[cfg(test)]
mod moving;
#[cfg(test)]
mod tests;
