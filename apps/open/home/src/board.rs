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
//! **One of them is the one it is about**: the tile that was held or picked up last, or touched since (`chosen`). A tap on that one makes it as wide as the next of the three widths, a
//! quarter, whole, half; the others make room as they always do. (There was a round key on it for that, for a day. The owner, 28 December: "this widening closing button sitting at the bottom of the widget is weird, I actually think
//! that actually tapping it just does that".) A tap on any other says that it is about that, and nothing more: so what stands at the foot belongs to the right one before anything is done with it. And the foot
//! says what can be done with that one, and nothing else: "lets say it cant be open sourced then we dont even neexd to shw thaht option at the bottom".
//!
//! **Its inner side can be pulled** (947 of the canvas; the owner, 28 December: "and I like: 947 pull its edge"). A short black line stands there on the one it is about. A finger that goes to the side from there has that side,
//! and nothing else of the tile (`Pull`). At each of the three widths the side is held (`held`): it gives a little, and has to be pulled out; then it goes after the finger, and follows that exactly until it comes near to
//! the next one and falls into it, which is felt, and the others make room for it in that moment. Let go it goes to that width, or to the nearest, with the weight of something that is thrown there: once a little past it and back, two
//! points at the most (`weighs`). (The owner, the same day: "this should have some nice physical feeling when dragging the button and tapping it, then it should snap more to the 3 different size options".) The line answers too: under a finger
//! it is thicker and shorter, and drawn out as fast as its side goes. A tap is all of that in one: the line dips, and the side springs over. A finger that goes any other way from there does what it does everywhere on a tile.
//!
//! **At the foot** wait the trash, if it can go, Mod, if Violet can change it, and Open source, if it can be given to everybody (hold.rs `Can`, bins.rs); a tile is carried there, or a touch is enough for the one it is about. Once the carried tile is near to one of them, all of them stand again as they stood before: the way there moves nothing. Let go over the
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
use crate::piece::{Look, Pose, Shape, Tone};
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
/// The line at the side that can be pulled (points): so wide and high, so far in from the side; and so far in and out from the side a finger has it.
const LINE: (f32, f32) = (4.0, 36.0);
const LINE_IN: f32 = 7.0;
const HAS_SIDE: (f32, f32) = (28.0, 12.0);
/// The line under a finger: so much thicker and shorter; and drawn out by its side's speed (points for a point a second), and so much at the most, for which it gets lower by more than that.
const GRIPPED: (f32, f32) = (2.5, 9.0);
const DRAWN: (f32, f32, f32) = (0.014, 8.0, 1.2);
const GRIPS: Spring = spring::spring(0.16, 1.0);
/// A tap dips it for so long at least.
const DIPS: Duration = Duration::from_millis(70);
/// A tile pulled further than the widest and the narrowest gives way less and less, never so much (points).
const GIVES_WAY: f32 = 10.0;
/// So near to the next of the widths (points) the side falls into it: before the name on it would be cut; and so near to the one it was pulled out of it falls back. So far it has to be pulled to get out; and until then it gives way by no
/// more than this, most of it in the first few.
const FALLS_IN: f32 = 26.0;
const FALLS_BACK: f32 = 14.0;
const PULLED_OUT: f32 = 22.0;
const HELD_GIVES: (f32, f32) = (4.0, 12.0);
/// How it falls in, and how it goes after the finger once it is out.
const IN: Spring = spring::spring(0.24, 0.70);
const OUT: Spring = spring::spring(0.16, 1.0);
/// Sent to another width from rest, by a tap or a finger that rested; and thrown there: by the way it has to go (points). The longer that is the less it swings, so it is a point or a little more past its place each time (`PAST`, points, at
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
/// A side that is let go between two widths is thrown: it goes to the one that is nearest to where it would be so much later (s).
const THROWN: f32 = 0.08;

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
    look: Option<Look>,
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
    /// How wide it is (device px); and while it gets another width, how it looked before, and how far it is from there (0 to 1).
    wide: Motion,
    weight: &'static Spring,
    was: Option<Look>,
    turn: Motion,
    /// The line at the side that can be pulled: how much of it is there, and at which side it stands; how much a finger has it, or a tap (until then); and how far it is drawn out (points).
    line: Motion,
    side: f32,
    grip: Motion,
    dips: Option<Instant>,
    drawn: Motion,
}
impl Tile {
    fn moves(&self) -> bool {
        self.waits.is_some() || self.at.iter().chain([&self.size, &self.tone, &self.wide, &self.turn, &self.line, &self.grip, &self.drawn]).any(|m| m.moving())
    }
    /// As large as it is now, in its own size (device px).
    fn large(&self) -> (i32, i32) {
        (self.wide.value.round() as i32, self.look.as_ref().map_or(0, |l| l.size().1))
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
    /// Where the finger was, and Home, as the others gave way last. (Tiles of several widths may leave another one under a finger that rests: that one does not give way as well.)
    gave: Option<((i32, i32), i32)>,
}
impl Hand {
    /// What is at the foot where the finger is, if it can be meant.
    fn near(&self, bins: &crate::bins::Bins) -> Option<Which> {
        let near = |at: (i32, i32)| bins.near(at.0 as f32 / SCALE, at.1 as f32 / SCALE);
        near(self.at).filter(|w| self.went > WAY || near(self.from) != Some(*w))
    }
}
/// A side in the hand.
struct Pull {
    name: String,
    /// The right one (1) or the left one (-1); where the finger took it, and where the tile was then and how wide (device px).
    side: f32,
    from: i32,
    was: [f32; 2],
    at: i32,
    /// The order of Home as one saw it then.
    seen: Vec<App>,
    /// The width it is held at, if it is; how wide the tile is seen, and how fast that goes (points).
    held: Option<TileSize>,
    /// The one it was held at last; and how far from there the finger may be by now (it falls in from further than it has to be pulled out).
    last: TileSize,
    grasp: f32,
    shown: f32,
    seen_at: f32,
    speed: f32,
    /// How much wider it is seen than it is to be, and how it gets there: it is taken a little later than the finger came down, falls into a width, and is pulled out of it.
    behind: Motion,
    how: &'static Spring,
}
impl Pull {
    /// How wide the finger would have it.
    fn wants(&self) -> f32 {
        (self.was[1] + (self.at - self.from) as f32 * self.side) / SCALE
    }
    /// How wide it is to be, held or not.
    fn takes(&mut self) -> f32 {
        let wants = self.wants();
        let (least, most) = (TileSize::Quarter.wide(), TileSize::Full.wide());
        // (there is nothing beyond the last of them: it stays with that, however far the finger goes)
        let within = |size: TileSize, by: f32| if wants <= least { size == TileSize::Quarter } else if wants >= most { size == TileSize::Full } else { (wants - size.wide()).abs() < by };
        let near = TileSize::nearest(wants);
        let was = self.held.filter(|size| within(*size, self.grasp));
        self.held = was.or_else(|| Some(near).filter(|size| within(*size, if near == self.last { FALLS_BACK } else { FALLS_IN })));
        let Some(size) = self.held else { return wants };
        let far = (wants - size.wide()).abs() + 4.0;
        self.grasp = PULLED_OUT.max(if was.is_some() { self.grasp.min(far) } else { far });
        self.last = size;
        let by = wants - size.wide();
        size.wide() + if wants < least || wants > most { spring::rubberband(by, GIVES_WAY) } else { HELD_GIVES.0 * (1.0 - (-by.abs() / HELD_GIVES.1).exp()) * by.signum() }
    }
}
/// How a side goes `by` (points) from where it is, and how fast it sets off: as fast as it is let go, but never so fast that it is further past its place than `PAST`.
fn weighs(by: f32, speed: f32) -> (&'static Spring, f32) {
    let (_, rest, how) = &WEIGHS[WEIGHS.iter().position(|w| by.abs() <= w.0).unwrap_or(WEIGHS.len() - 1)];
    if speed.abs() < SLOW {
        return (rest, 0.0);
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
    (how, speed)
}
struct Down {
    at: (i32, i32),
    /// It came down where the line is.
    side: bool,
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
    /// It is to be as wide as the next width.
    Wider(String),
    /// What lies in the trash is wanted back: by a touch, or by a finger that pulls it out and is here now.
    Back(Option<(i32, i32)>),
    /// They stand in another order.
    Moved,
    /// Enough.
    Ends,
}

#[derive(Default)]
pub struct Board {
    tiles: Vec<Tile>,
    /// The shapes of tiles of the widths there are.
    shapes: Vec<Rc<Shape>>,
    /// What stands over the tiles and goes with them (an update, a build), if anything does, and how far Home had scrolled then.
    page: Option<(Canvas, f32)>,
    pub knows: Knows,
    /// The foot has the key Done (bins.rs), as the phone's top edge says nothing.
    pub done_here: bool,
    /// What the phone says of its apps has been heard: the foot can say what can be done.
    heard: bool,
    /// The one it is about; and whether the line at its side is on the glass.
    chosen: Option<String>,
    lined: bool,
    hand: Option<Hand>,
    pull: Option<Pull>,
    /// The one whose side was pulled last, the order of Home before that, and the one after it: pulled once more it goes from the first, so that pulled back all of Home is as it was.
    pulled_last: Option<(String, Vec<App>, Vec<String>)>,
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

/// The order once what stands at `i` has gone to `to` (None: away), as what stood where: so that as few as can be change their column (`columns`: that of every place). In its own column only those between the two go up or
/// down by one; if that cannot be, every one between them goes on by one.
/// (Where they are not all as wide as each other a column says nothing: then those between the two go on by one, and every tile takes the first place that is wide enough.)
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

/// The same for the tiles as they stand on Home.
fn moved_on(home: &Home, i: usize, to: Option<usize>) -> Vec<usize> {
    let even = home.cells.windows(2).all(|c| c[0].width == c[1].width);
    let columns: Vec<usize> = home.cells.iter().map(|c| c.column).collect();
    if even {
        return moved(&columns, i, to);
    }
    let mut on: Vec<usize> = (0..columns.len()).filter(|&k| k != i).collect();
    if let Some(to) = to {
        on.insert(to, i);
    }
    on
}

impl Board {
    // ---- its beginning and its end

    /// It begins: every tile stands in its place. `calm`: it is over once everything stands. (Those pictures that are not made yet are made now: main.rs has them made while a finger rests.)
    pub fn begins(&mut self, home: &mut Home, s: &State, calm: bool) {
        self.tiles.retain(|t| s.apps.iter().any(|a| a.name == t.name));
        for (i, app) in s.apps.iter().enumerate() {
            let Some(at) = spot(home, i) else { continue };
            let k = self.tile(&app.name).unwrap_or_else(|| self.comes_new(&app.name));
            let t = &mut self.tiles[k];
            (t.at, t.goal, t.size, t.tone) = (at.map(Motion::at), at, Motion::at(1.0), Motion::at(0.0));
            let wide = home.tile_rect(i).map_or(0, |r| r.width());
            (t.wide, t.was, t.turn, t.line) = (Motion::at(wide as f32), None, Motion::at(1.0), Motion::at(0.0));
            // (it had another width when it was drawn)
            t.look.take_if(|l| l.size().0 != wide);
            (t.waits, t.over, t.goes) = (None, Over::Rest, false);
        }
        (self.hand, self.pull, self.down, self.rolls, self.ends, self.seen) = (None, None, None, None, calm, None);
        home.stays = None;
        self.pulled_last = None;
        (self.closes, self.has_it) = (None, None);
        self.runs = Motion::at(0.0);
        self.page = None;
        self.owes = true;
        (self.chosen, self.lined, self.slide) = (None, false, Motion::at(0.0));
        while self.prepare(home, s, true) {}
    }
    /// So far down Home is on the glass (device px).
    fn sees(&self, home: &Home) -> f32 {
        px(home.scroll) as f32 - self.slide.value
    }
    /// It ends once everything stands.
    pub fn end(&mut self, home: &mut Home, s: &State, now: Instant) {
        self.lets_go(home, s, (0.0, 0.0), now);
        self.leaves(home, s, 0.0, now);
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
        self.ends && !self.lined && self.hand.is_none() && self.down.is_none() && self.closes.is_none() && self.has_it.is_none() && !self.slide.moving() && !self.tiles.iter().any(Tile::moves)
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
                let k = self.comes_new(&a.name);
                let at = spot(home, i).unwrap_or_default();
                (self.tiles[k].at, self.tiles[k].goal) = (at.map(Motion::at), at);
            }
        }
        let scroll = px(home.scroll) as f32;
        let in_sight = |t: &Tile| t.at[1].value - scroll < H as f32 && t.at[1].value - scroll > -(H as f32) / 2.0;
        let of = |none: bool, near: bool| self.tiles.iter().position(|t| (if none { t.look.is_none() } else { t.old }) && (in_sight(t) || !near));
        let Some(k) = of(true, true).or_else(|| of(true, false).filter(|_| !seen)).or_else(|| of(false, false).filter(|_| !seen)) else { return false };
        self.draws(k, home, s);
        true
    }
    fn draws(&mut self, k: usize, home: &Home, s: &State) {
        self.tiles[k].old = false;
        let Some(i) = s.apps.iter().position(|a| a.name == self.tiles[k].name) else { return };
        let (Some(r), Some(cell)) = (home.tile_rect(i), home.cell(i)) else { return };
        // (a finger may still be on it: it is a tile at rest here)
        let pressed = s.pressed == Some(i);
        let (w, h, ground) = (r.width().max(1), r.height().max(1), fp::g().chassis);
        let shape = self.shapes.iter().find(|s| s.size() == (w, h)).cloned().unwrap_or_else(|| {
            let shape = Shape::of(w as usize, h as usize);
            self.shapes.push(shape.clone());
            shape
        });
        let mut own = Canvas::new(w as usize, h as usize);
        let all = own.bounds();
        own.fill(all, ground);
        if pressed {
            home.draw_tile_with(&mut own, s, i, all, cell, all, false);
        } else {
            home.draw_tile_at_rest(&mut own, s, i, all, cell);
        }
        own.reset_clip();
        self.tiles[k].look = Some(Look::of(own, &shape, ground));
        if self.tiles[k].was.is_none() {
            self.tiles[k].wide = Motion::at(w as f32);
        }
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
    fn comes_new(&mut self, name: &str) -> usize {
        self.tiles.push(Tile { name: name.into(), look: None, old: false, at: [Motion::at(0.0); 2], size: Motion::at(1.0), tone: Motion::at(0.0), goal: [0.0; 2], waits: None, how: &GIVES, over: Over::Rest, goes: false, wide: Motion::at(0.0), weight: &GIVES, was: None, turn: Motion::at(1.0), line: Motion::at(0.0), side: 1.0, grip: Motion::at(0.0), dips: None, drawn: Motion::at(0.0) });
        self.tiles.len() - 1
    }
    /// Every tile that has another place now goes there, one after the other from the gap at `gap` on.
    fn flows(&mut self, home: &Home, s: &State, gap: usize, now: Instant) {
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
        let each = EACH.min(LAST / go.len().max(1) as f32);
        for (n, (_, k, to)) in go.into_iter().enumerate() {
            let t = &mut self.tiles[k];
            t.goal = to;
            // (one that still comes down out of the hand goes to where its place is now)
            if t.over == Over::Held || still() {
                t.aim(t.how, now);
                continue;
            }
            t.over = if (t.at[1].value - to[1]).abs() > 1.0 { Over::Low } else { Over::Moves };
            t.how = &GIVES;
            t.waits = Some(now + Duration::from_secs_f32(n as f32 * each));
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
            let (k, Some(at)) = (self.comes_new(&app.name), spot(home, i)) else { continue };
            let t = &mut self.tiles[k];
            (t.at, t.goal, t.over) = (at.map(Motion::at), at, Over::Held);
            // (it grows out of its place)
            t.size = Motion::at(if still() { 1.0 } else { 0.7 });
            t.size.aim_at(1.0, now);
        }
        if let Some(h) = self.hand.as_mut().filter(|_| others) {
            h.was = s.apps.clone();
        }
        if let Some(p) = self.pull.as_mut().filter(|_| others) {
            p.seen = s.apps.clone();
        }
        self.page_changed();
        self.flows(home, s, 0, now);
    }
    /// They stand in the order `apps`.
    fn orders(home: &mut Home, s: &mut State, apps: Vec<App>) {
        s.apps = apps;
        home.layout.order = s.apps.iter().map(|a| a.name.clone()).collect();
        home.arrange_for(&s.apps, s);
    }
    /// The order in which one sees them, row after row. (What is narrow closes the rows before it, so that is not always the order they are kept in. Kept as it is seen every tile stands where it stands.)
    fn as_seen(home: &Home, s: &State) -> Vec<App> {
        let mut on: Vec<usize> = (0..s.apps.len()).collect();
        on.sort_by_key(|&i| home.cell(i).map(|c| (c.row, c.column)));
        on.into_iter().map(|i| s.apps[i].clone()).collect()
    }
    /// They stand as in `seen`, and the one called `name`, which has another width now, stays in its row: if it needs the room of those before it there, they go on behind it.
    /// (Under a finger that has its side. With a touch the order is kept as it is: after three of them all of Home is as before.)
    fn makes_room(home: &mut Home, s: &mut State, seen: &[App], name: &str, row: usize) {
        let Some(i) = seen.iter().position(|a| a.name == name) else { return };
        for to in (0..=i).rev() {
            let mut apps = seen.to_vec();
            let own = apps.remove(i);
            apps.insert(to, own);
            Self::orders(home, s, apps);
            if home.cell(to).is_some_and(|c| c.row <= row) {
                return;
            }
        }
    }
    /// The order of `s` once tile `i` is gone.
    pub fn without(home: &Home, s: &State, i: usize) -> Vec<App> {
        moved_on(home, i, None).into_iter().map(|k| s.apps[k].clone()).collect()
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
            self.flows(home, s, gap, now);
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
        let even = home.cells.windows(2).all(|c| c[0].width == c[1].width);
        // (The order is the one that is seen: what is narrow closes the rows before it, and a tile would go to a place where it stands already.)
        let mut seen: Vec<usize> = (0..s.apps.len()).collect();
        if !even {
            seen.sort_by_key(|&k| home.cell(k).map(|c| (c.row, c.column)));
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
            across && (r.y0 + r.height() / 5..r.y1 - r.height() / 5).contains(&mid.1)
        };
        let stands = seen.iter().position(|&k| k == i).unwrap_or(i);
        let under: Vec<usize> = (usize::from(first)..seen.len()).filter(|&n| seen[n] != i && home.tile_rect(seen[n]).is_some_and(well_in)).collect();
        // (over several of a row it goes before all of them on its way up, and behind them on its way down)
        let to = if under.first().is_some_and(|&n| n < stands) { under.first() } else { under.last() }.copied();
        let Some(to) = to.filter(|_| !(first && i == 0)) else { return };
        let on = if even {
            moved_on(home, i, Some(to))
        } else {
            seen.remove(stands);
            seen.insert(to, i);
            seen
        };
        let apps = on.into_iter().map(|k| s.apps[k].clone()).collect();
        Self::orders(home, s, apps);
        self.flows(home, s, i, now);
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
        let k = self.tile(name).unwrap_or_else(|| self.comes_new(name));
        if self.tiles[k].look.is_none() {
            self.draws(k, home, s);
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
        self.flows(home, s, s.apps.len(), now);
    }

    // ---- how wide it is

    /// The tile `name` is as wide as the next one of the widths: its sides go there, and the others make room for it, or close up.
    pub fn widens(&mut self, name: &str, home: &mut Home, s: &mut State, now: Instant) {
        self.sizes(name, home.size(name).next(), home, s, now);
        self.lands(name, 0.0, 0.0, home, s, now);
        if let Some(k) = self.tile(name) {
            self.tiles[k].dips = Some(now + DIPS);
        }
    }
    /// It is a tile of that width from now on, but for its sides: what stands on it goes over, and the others make room for it, or close up.
    /// (Pulled, it stays where it is seen. The owner's phone, 28 December: a tile of the whole width, pulled to half of it, went up two rows into a gap that another had closed before, away from under the finger.)
    fn sizes(&mut self, name: &str, size: TileSize, home: &mut Home, s: &mut State, now: Instant) {
        let (Some(i), Some(k)) = (s.apps.iter().position(|a| a.name == name), self.tile(name)) else { return };
        match (self.pull.as_ref(), home.stays.as_ref().map(|s| s.1)) {
            (Some(p), Some(row)) => {
                // (Home gets shorter or longer: as long as a finger has the side nothing slides for that, `leaves`)
                let at = home.scroll;
                home.sized(name, size);
                Self::makes_room(home, s, &p.seen, name, row);
                home.scroll = at;
            }
            _ => self.scrolls(home, |home| {
                home.sized(name, size);
                home.arrange_for(&s.apps, s);
            }, now),
        }
        let i = s.apps.iter().position(|a| a.name == name).unwrap_or(i);
        let wide = self.tiles[k].wide;
        self.tiles[k].was = self.tiles[k].look.take();
        self.draws(k, home, s);
        self.flows(home, s, i, now);
        let t = &mut self.tiles[k];
        (t.size, t.wide, t.turn) = (Motion::at(1.0), wide, Motion::at(0.0));
        aims(&mut t.turn, 1.0, now);
        // (over the others, and at once: it is what one looks at)
        t.over = Over::Held;
        t.aim(&GIVES, now);
        fp::feel::haptic("tick");
    }
    /// Its sides go to where a tile of its width has them, with their weight: `side` (-1: the left one) with this speed (points a second, of its width), and all of it is to be seen.
    fn lands(&mut self, name: &str, side: f32, speed: f32, home: &mut Home, s: &State, now: Instant) {
        let (Some(i), Some(k)) = (s.apps.iter().position(|a| a.name == name), self.tile(name)) else { return };
        self.in_sight(i, home, now);
        let to = home.tile_rect(i).map_or(0.0, |r| r.width() as f32);
        let t = &mut self.tiles[k];
        t.over = Over::Held;
        let (how, speed) = weighs((to - t.wide.value) / SCALE, speed);
        let how = if still() { &GIVES } else { how };
        t.aim(how, now);
        t.weight = how;
        if speed != 0.0 {
            t.wide.velocity = speed * SCALE;
            // (the side that stays, stays)
            t.at[0].velocity = if side < 0.0 { -speed * SCALE } else { 0.0 };
        }
        aims(&mut t.wide, to, now);
        aims(&mut t.tone, 0.0, now);
        saves(home);
    }

    /// Whether the finger that comes down at (x, y), device px, is at the side of the one it is about that can be pulled.
    fn on_side(&self, home: &Home, x: i32, y: i32) -> bool {
        let Some(t) = self.chosen.as_ref().filter(|_| !self.ends && !home.index).and_then(|n| self.tile(n)).map(|k| &self.tiles[k]) else { return false };
        if t.name.starts_with(crate::edit::SUGGEST) || t.goes {
            return false;
        }
        let [x0, y0, x1, y1] = Pose::at(t.at[0].value, t.at[1].value - self.sees(home)).bounds(t.large());
        let out = if t.side < 0.0 { x0 - x as f32 } else { x as f32 - x1 };
        (-HAS_SIDE.0 * SCALE..HAS_SIDE.1 * SCALE).contains(&out) && (y0..y1).contains(&(y as f32))
    }
    /// The finger, which came down at `from` and is at `at` now, has its side.
    fn pulls(&mut self, from: i32, at: i32, home: &mut Home, s: &mut State, now: Instant) {
        let Some(k) = self.chosen.as_ref().and_then(|n| self.tile(n)) else { return };
        let same = |last: &(String, Vec<App>, Vec<String>)| last.0 == self.tiles[k].name && last.2.iter().eq(s.apps.iter().map(|a| &a.name));
        let seen = self.pulled_last.take_if(|l| same(l)).map_or_else(|| Self::as_seen(home, s), |l| l.1);
        home.stays = s.apps.iter().position(|a| a.name == self.tiles[k].name).and_then(|i| home.cell(i)).map(|c| (self.tiles[k].name.clone(), c.row));
        let t = &mut self.tiles[k];
        t.over = Over::Held;
        // (pressed: so it is told from one it is pulled over)
        aims(&mut t.tone, 1.0 / HELD, now);
        let mut p = Pull { name: t.name.clone(), side: t.side, from, was: [t.at[0].value, t.wide.value], at, seen, held: Some(home.size(&t.name)), last: home.size(&t.name), grasp: PULLED_OUT, shown: t.wide.value / SCALE, seen_at: t.wide.value / SCALE, speed: 0.0, behind: Motion::at(0.0), how: &OUT };
        p.behind = Motion::at(p.shown - p.takes());
        aims(&mut p.behind, 0.0, now);
        self.pull = Some(p);
        fp::feel::haptic("press");
        self.pulled(home, s, now);
    }
    /// The side is where the finger is, or held at one of the widths, and the tile is of that width from then on; the other side stays.
    fn pulled(&mut self, home: &mut Home, s: &mut State, now: Instant) {
        let Some(p) = self.pull.as_mut() else { return };
        let was = p.held;
        let to = p.takes();
        if p.held != was {
            // (from where it is seen, as fast as it goes)
            let by = to - p.shown;
            p.how = if p.held.is_some() { &IN } else { &OUT };
            p.behind = Motion::at(-by);
            aims(&mut p.behind, 0.0, now);
            if p.held.is_some() && !still() && p.speed * by > 0.0 {
                p.behind.velocity = p.speed.clamp(-160.0, 160.0);
            }
        }
        let wide = to + p.behind.value;
        p.shown = wide;
        let (name, side, [x, w], falls) = (p.name.clone(), p.side, p.was, p.held.filter(|_| p.held != was));
        match falls {
            Some(size) if size != home.size(&name) => self.sizes(&name, size, home, s, now),
            Some(_) => _ = fp::feel::haptic("tick"),
            None => {}
        }
        let Some(k) = self.tile(&name) else { return };
        let t = &mut self.tiles[k];
        t.wide.set(wide * SCALE);
        t.at[0].set(if side < 0.0 { x + w - wide * SCALE } else { x });
    }
    /// The finger is about to let go of the side, which goes with this speed (points a second): it is a tile of the width it is held at from now on, or of the one it is thrown to.
    fn settles(&mut self, home: &mut Home, s: &mut State, speed: f32, now: Instant) {
        let Some((name, size)) = self.pull.as_ref().map(|p| (p.name.clone(), p.held.unwrap_or_else(|| TileSize::nearest(p.shown + speed * p.side * THROWN)))) else { return };
        if size != home.size(&name) {
            self.sizes(&name, size, home, s, now);
        }
        if let Some(p) = self.pull.as_mut() {
            p.held = Some(size);
        }
    }
    /// The finger lets go of the side, with this speed (points a second).
    fn leaves(&mut self, home: &mut Home, s: &State, speed: f32, now: Instant) {
        let Some(p) = self.pull.take() else { return };
        // (held at a width it does not go as fast as the finger)
        let speed = if p.held.is_some() && p.speed.abs() < speed.abs() { p.speed * p.side } else { speed };
        // (what is narrow closes a gap before it, as everywhere, and Home is as long as it is now)
        home.stays = None;
        self.pulled_last = Some((p.name.clone(), p.seen.clone(), s.apps.iter().map(|a| a.name.clone()).collect()));
        self.scrolls(home, |home| home.arrange_for(&s.apps, s), now);
        self.flows(home, s, s.apps.iter().position(|a| a.name == p.name).unwrap_or(0), now);
        self.lands(&p.name, p.side, speed * p.side, home, s, now);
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
        self.down = Some(Down { at, side: false, came: 0, on: On::Tile(self.tiles[k].name.clone()), moved: true, trail });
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
                self.leaves(home, s, 0.0, now);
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
                let side = !caught && !matches!(on, On::Bin(_) | On::Foot) && self.on_side(home, at.0, at.1);
                self.down = Some(Down { at, side, came: t_us, on, moved: caught, trail: Trail::new(at.0, at.1, t_us) });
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
                if let Some(p) = self.pull.as_mut() {
                    p.at = at.0;
                    self.pulled(home, s, now);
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
                if d.side && !upright && !self.ends {
                    self.pulls(from.0, at.0, home, s, now);
                    return None;
                }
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
                if self.pull.is_some() {
                    self.settles(home, s, speed.0, now);
                    self.leaves(home, s, speed.0, now);
                    return None;
                }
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
                        // (a list has one width, and all of a row is its name)
                        Some(if home.index || home.on_name(s, i, into) { Out::Name(name) } else { Out::Wider(name) })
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
            Out::Wider(name) => self.widens(&name, home, s, now),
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
        if let Some(p) = self.pull.as_mut().filter(|p| p.behind.moving()) {
            p.behind.advance(now, p.how, 0.05);
            self.pulled(home, s, now);
        }
        if let Some(p) = self.pull.as_mut().filter(|_| dt > 0.0) {
            p.speed = (p.shown - std::mem::replace(&mut p.seen_at, p.shown)) / dt;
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
            self.flows(home, s, gap, now);
        }
        if self.has_it.take_if(|at| now >= *at).is_some() {
            home.bins.closes(Which::Trash, now);
            home.bins.has = true;
            self.foot(home, s, now);
        }
        let held = self.hand.as_ref().map(|h| &h.name).or(self.pull.as_ref().map(|p| &p.name)).cloned();
        let lined = self.chosen.clone().filter(|n| !self.ends && !home.index && self.hand.is_none() && !n.starts_with(crate::edit::SUGGEST));
        let inner = lined.as_ref().and_then(|n| s.apps.iter().position(|a| a.name == *n)).and_then(|i| home.cell(i)).map(|c| self.pull.as_ref().map_or(c.inner(), |p| p.side));
        // (a finger is on the one it is about, and has not gone anywhere yet; or it has its side)
        let gripped = self.pull.as_ref().map(|p| p.name.clone()).or_else(|| self.down.as_ref().filter(|d| !d.moved && (d.side || matches!(&d.on, On::Tile(n) if Some(n) == self.chosen.as_ref()))).and(self.chosen.clone()));
        for t in &mut self.tiles {
            let was = t.wide.value;
            // (it goes from one side before it comes at the other)
            let side = inner.filter(|_| lined.as_ref() == Some(&t.name));
            if t.line.value == 0.0 {
                t.side = side.unwrap_or(t.side);
            }
            aims(&mut t.line, if side == Some(t.side) { 1.0 } else { 0.0 }, now);
            t.line.advance(now, &LIFTS, 0.01);
            if t.waits.is_some_and(|at| now >= at) {
                let at = t.waits.unwrap_or(now);
                t.aim(t.how, at);
            }
            t.at.iter_mut().for_each(|m| m.advance(now, t.how, 0.04));
            t.wide.advance(now, t.weight, 0.04);
            t.turn.advance(now, &GIVES, 0.001);
            t.dips.take_if(|until| now >= *until);
            aims(&mut t.grip, if t.dips.is_some() || gripped.as_ref() == Some(&t.name) { 1.0 } else { 0.0 }, now);
            t.grip.advance(now, &GRIPS, 0.01);
            let speed = if let Some(p) = self.pull.as_ref().filter(|p| p.name == t.name) { p.speed } else if dt > 0.0 { (t.wide.value - was) / SCALE / dt } else { 0.0 };
            aims(&mut t.drawn, if t.line.value > 0.0 && !still() { (speed.abs() * DRAWN.0).min(DRAWN.1) } else { 0.0 }, now);
            t.drawn.advance(now, &GRIPS, 0.05);
            if !t.turn.moving() {
                t.was = None;
            }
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
        (Pose { x: t.at[0].value, y: t.at[1].value - scroll, size: t.size.value }, tone)
    }
    /// The tiles as they are now, into `c`.
    pub fn draw(&mut self, c: &mut Canvas, home: &mut Home, s: &State, fonts: &violet::Fonts) {
        while self.prepare(home, s, true) {}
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
        self.lined = order.iter().any(|t| t.line.value > 0.0);
        for t in order {
            let Some(look) = &t.look else { continue };
            let (at, tone) = self.pose(t, scroll);
            let (x0, x1, y0) = (at.x.round() as i32, (at.x + t.wide.value).round() as i32, at.y.round() as i32);
            if t.was.is_some() || x1 - x0 != look.size().0 {
                look.widens(t.was.as_ref().unwrap_or(look), t.turn.value.clamp(0.0, 1.0), c, [x0, y0, x1 - x0], tone, all);
            } else {
                look.lay(c, at, tone, all);
            }
            if t.line.value > 0.0 {
                let (wide, high) = (LINE.0 + GRIPPED.0 * t.grip.value + t.drawn.value, LINE.1 - GRIPPED.1 * t.grip.value - DRAWN.2 * t.drawn.value);
                let (wide, high) = (px(wide), px(high / 2.0) * 2);
                let (from, y) = (if t.side < 0.0 { x0 + px(LINE_IN) } else { x1 - px(LINE_IN) - wide }, y0 + (look.size().1 - high) / 2);
                c.round_rect_alpha(Rect::new(from, y, from + wide, y + high), wide.min(high) as f32 / 2.0, fp::b().ink_1, t.line.value.clamp(0.0, 1.0));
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
mod tests {
    use super::*;
    use crate::app_remove::Way;
    use crate::carrysim::{self, Sim};
    use violet::device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};

    /// The first at the foot is the trash, the last is Open source of what is one's own, and Mod of everything else that can go.
    const FOOT_LEFT: (f32, f32) = (108.0, 752.0);
    const FOOT_RIGHT: (f32, f32) = (252.0, 752.0);
    /// The trash of what lies in it, and Mod of what cannot go: it stands there alone.
    const FOOT_ALONE: (f32, f32) = (180.0, 752.0);

    impl Sim {
        /// Where every tile that is not carried is on the glass (device px), and over what it lies.
        fn boxes(&self) -> Vec<(String, [f32; 4], Over)> {
            let scroll = self.board.sees(&self.home);
            let carried = self.board.hand.as_ref().map(|h| h.name.clone());
            self.board.tiles.iter().filter(|t| Some(&t.name) != carried.as_ref() && !t.goes).map(|t| (t.name.clone(), self.board.pose(t, scroll).0.bounds(t.large()), t.over)).collect()
        }
        /// Every tile stands in its place, in its own size.
        fn stands(&self) -> bool {
            self.board.tiles.iter().all(|t| !t.moves() && t.over == Over::Rest && t.at[0].value == t.goal[0] && t.at[1].value == t.goal[1])
                && self.s.apps.iter().enumerate().all(|(i, a)| self.board.tile(&a.name).is_some_and(|k| Some(self.board.tiles[k].goal) == spot(&self.home, i)))
        }
    }
    /// No picture has more than two of them over each other, and one that changes its row is under one that does not.
    fn never_three(sim: &mut Sim) {
        let b = sim.boxes();
        let common = |of: &[&[f32; 4]]| {
            let at = |k: usize, most: bool| of.iter().map(|r| r[k]).fold(if most { f32::MAX } else { f32::MIN }, |a, v| if most { a.min(v) } else { a.max(v) });
            at(2, true) - at(0, false) > 2.0 && at(3, true) - at(1, false) > 2.0
        };
        for i in 0..b.len() {
            for j in i + 1..b.len() {
                if !common(&[&b[i].1, &b[j].1]) {
                    continue;
                }
                assert!(b[i].2 != b[j].2 || b[i].2 == Over::Low, "{} and {} lie over each other: one of them is under the other", b[i].0, b[j].0);
                for k in j + 1..b.len() {
                    assert!(!common(&[&b[i].1, &b[j].1, &b[k].1]), "three over each other: {} {} {}: {:?} {:?} {:?}", b[i].0, b[j].0, b[k].0, b[i].1, b[j].1, b[k].1);
                }
            }
        }
    }
    fn order(columns: &[usize], i: usize, to: Option<usize>) -> String {
        moved(columns, i, to).into_iter().map(|k| (b'a' + k as u8) as char).collect()
    }

    /// As few as can be change their column.
    #[test]
    fn the_others_stay_in_their_column_where_they_can() {
        let grid: Vec<usize> = (0..8).map(|k| k % 2 * 2).collect();
        // a b / c d / e f / g h: c goes, e and g go up, and h takes the place that is free
        assert_eq!([order(&grid, 2, None), order(&grid, 3, None), order(&grid, 7, None), order(&grid, 6, None)], ["abedgfh", "abcfehg", "abcdefg", "abcdefh"]);
        assert_eq!([order(&grid, 0, Some(6)), order(&grid, 6, Some(0)), order(&grid, 3, Some(5))], ["cbedgfah", "gbadcfeh", "abcfedgh"]);
        assert_eq!([order(&grid, 4, Some(3)), order(&grid, 7, Some(1)), order(&grid, 0, Some(1))], ["abcedfgh", "ahcbedgf", "bacdefgh"]);
        // to the other column there is no other way than that all between go on by one
        assert_eq!(order(&grid, 0, Some(7)), "bcdefgha");
        // a list has one column
        assert_eq!([order(&[0; 5], 1, None), order(&[0; 5], 0, Some(3))], ["acde", "bcdae"]);
    }

    /// The owner's lead, 27 December: "half way five of them lie over each other in the middle of the screen … No picture may show more than two tiles over each other". Every tile is carried to every place, and every picture
    /// is looked at: those that give way do it one after the other, within 0.3 s, one that changes its row under the ones that stay in theirs; and then all of them stand in their places.
    #[test]
    fn they_give_way_one_after_the_other_and_never_three_lie_over_each_other() {
        let _held = fp::look::hold_worn();
        for (looks, all) in [(&[][..], vec![1, 2, 5, 8, 9]), (&[("home", "index")], vec![1, 4, 7])] {
            let n = carrysim::home(looks).1.apps.len();
            for &from in &all {
                for to in (1..n).filter(|t| *t != from) {
                    let mut sim = Sim::new(looks, false);
                    sim.frames(2, |_| {});
                    let (a, b) = (sim.middle(from), sim.middle(to));
                    // (what is under the glass, or where the trash is, is not a place to carry something to)
                    if a.1 > 780.0 || b.1 > 680.0 {
                        continue;
                    }
                    let want: Vec<String> = moved(&sim.home.cells.iter().map(|c| c.column).collect::<Vec<_>>(), from, Some(to)).into_iter().map(|k| sim.s.apps[k].name.clone()).collect();
                    sim.drags(&[a, b], 12, never_three);
                    let (mut first, mut last, mut k) = (None, 0, 0);
                    sim.rests(b, 60, |sim| {
                        never_three(sim);
                        k += 1;
                        if sim.board.tiles.iter().any(|t| matches!(t.over, Over::Low | Over::Moves)) {
                            first.get_or_insert(k);
                        }
                        if first.is_none() || sim.board.tiles.iter().any(|t| t.waits.is_some()) {
                            last = k;
                        }
                    });
                    assert_eq!(sim.names(), want, "{from} to {to}");
                    let first = first.unwrap_or(k);
                    assert!((6..=12).contains(&first), "the finger rests for 0.12 s first: {first} pictures");
                    assert!(last - first <= 13, "the last of them sets off within 0.2 s: {} pictures", last - first);
                    sim.finger(TOUCH_UP, b.0, b.1);
                    sim.frames(60, never_three);
                    assert!(sim.stands() && sim.names() == want, "{from} to {to}");
                }
            }
        }
        fp::look::wear(fp::look::Settings::default());
    }

    /// A finger that only passes over them moves nothing, however far it goes.
    #[test]
    fn a_finger_that_passes_moves_nothing() {
        let _held = fp::look::hold_worn();
        let mut sim = Sim::new(&[], false);
        let before: Vec<String> = sim.names().iter().map(|n| n.to_string()).collect();
        let way: Vec<(f32, f32)> = [4, 3, 1, 2, 5, 7, 6].map(|i| sim.middle(i)).into();
        let was = sim.boxes();
        sim.drags(&way, 7, |sim| {
            for (name, at, over) in sim.boxes() {
                let home = was.iter().find(|w| w.0 == name).unwrap();
                assert!(over == Over::Rest && at == home.1, "{name} moved");
            }
        });
        assert_eq!(sim.names(), before);
        // and once it rests they do
        sim.rests(way[6], 12, |_| {});
        assert!(sim.names() != before);
        // Missions is always the first in Studio
        let first = sim.middle(0);
        sim.drags(&[way[6], first], 12, |_| {});
        sim.rests(first, 40, never_three);
        assert_eq!(sim.names()[0], "missions");
        fp::look::wear(fp::look::Settings::default());
    }

    /// The owner's lead, 27 December: "a tile carried toward the foot must not make the list give way on its last stretch: once the finger is within reach of Delete or Open source, the order goes back to what it was before".
    #[test]
    fn a_tile_carried_to_the_foot_leaves_the_others_where_they_were() {
        let _held = fp::look::hold_worn();
        // (it rests on the way, so that they give way there; long enough for them to stand, or not; or not at all)
        for rest in [0, 9, 14, 20, 60] {
            for (foot, out) in [(FOOT_RIGHT, Some(Out::Source("weather".into()))), (FOOT_LEFT, None)] {
                let mut sim = Sim::new(&[], false);
                let before: Vec<String> = sim.names().iter().map(|n| n.to_string()).collect();
                let on = sim.middle(5);
                sim.drags(&[sim.middle(2), on], 10, never_three);
                sim.rests(on, rest, never_three);
                assert_eq!(sim.names() != before, rest >= 9, "they gave way");
                for k in 1..=10 {
                    sim.finger(TOUCH_MOVE, on.0 + (foot.0 - on.0) * k as f32 / 10.0, on.1 + (foot.1 - on.1) * k as f32 / 10.0);
                    sim.frames(1, never_three);
                }
                sim.rests(foot, 30, never_three);
                assert_eq!(sim.names(), before, "near to the foot they stand as before");
                if let Some(out) = out {
                    sim.finger(TOUCH_UP, foot.0, foot.1);
                    sim.frames(60, never_three);
                    assert!(sim.stands() && sim.did == [out]);
                    assert_eq!(sim.names(), before);
                } else {
                    // (away from there again they give way again)
                    for k in 1..=8 {
                        sim.finger(TOUCH_MOVE, foot.0 + (on.0 - foot.0) * k as f32 / 8.0, foot.1 + (on.1 - foot.1) * k as f32 / 8.0);
                        sim.frames(1, never_three);
                    }
                    sim.rests(on, 40, never_three);
                    assert!(sim.names() != before);
                }
            }
        }
        fp::look::wear(fp::look::Settings::default());
    }

    /// Let go over the trash it goes in, the others close up, and the trash has it: touched, or pulled out of it, it is where it was.
    #[test]
    fn the_trash_takes_it_and_gives_it_back() {
        let _held = fp::look::hold_worn();
        for pulled in [false, true] {
            let mut sim = Sim::new(&[], false);
            let before: Vec<String> = sim.names().iter().map(|n| n.to_string()).collect();
            sim.drags(&[sim.middle(2), FOOT_LEFT], 24, never_three);
            sim.finger(TOUCH_UP, FOOT_LEFT.0, FOOT_LEFT.1);
            let mut small = LIFT + 0.001;
            sim.frames(60, |sim| {
                never_three(sim);
                if let Some(t) = sim.board.tiles.iter().find(|t| t.goes) {
                    assert!(t.size.value <= small + 1e-4, "it only gets smaller");
                    small = t.size.value;
                }
            });
            assert!(sim.did == [Out::Thrown("weather".into())] && !sim.names().contains(&"weather") && sim.stands() && sim.home.bins.has && small < 0.2);
            assert!(sim.throws.keeps() && sim.home.layout.thrown.len() == 1, "nothing was deleted yet");
            if pulled {
                sim.drags(&[FOOT_ALONE, (180.0, 700.0), (120.0, 420.0)], 12, never_three);
                assert!(sim.board.hand.as_ref().is_some_and(|h| h.name == "weather"), "it is in the hand");
                sim.finger(TOUCH_UP, 120.0, 420.0);
            } else {
                sim.tap(FOOT_ALONE.0, FOOT_ALONE.1);
            }
            sim.frames(80, never_three);
            assert!(sim.names() == before && sim.stands() && !sim.home.bins.has && !sim.throws.keeps() && sim.home.layout.thrown.is_empty(), "pulled {pulled}: {:?}", sim.names());
        }
        fp::look::wear(fp::look::Settings::default());
    }

    /// No tile can be moved any more, and the trash has something: the foot is there only for that, and goes once it is back, touched or pulled out of it; or once it cannot be had back any more.
    #[test]
    fn the_foot_goes_once_what_it_kept_is_back() {
        let _held = fp::look::hold_worn();
        for how in ["touched", "pulled", "over"] {
            let mut sim = Sim::new(&[], true);
            let before = sim.names().join(" ");
            sim.board.does(Out::Thrown("weather".into()), &mut sim.home, &mut sim.s, &mut sim.throws, &sim.installed, 0, sim.now);
            sim.frames(120, |_| {});
            assert!(sim.board.over() && sim.home.bins.has && !sim.home.bins.falling() && sim.names().len() == 9, "{how}");
            // (a finger comes down on it: main.rs has the board begin again)
            sim.board.begins(&mut sim.home, &sim.s, true);
            match how {
                "touched" => sim.tap(180.0, 752.0),
                "pulled" => {
                    sim.drags(&[(180.0, 752.0), (180.0, 690.0), (120.0, 420.0)], 12, |_| {});
                    assert!(sim.board.hand.is_some() && !sim.home.bins.falling(), "it can be let go over it again");
                    sim.finger(TOUCH_UP, 120.0, 420.0);
                }
                _ => sim.board.keeps_no_more(&mut sim.home, &sim.s, sim.now),
            }
            sim.frames(120, |_| {});
            assert!(sim.board.over() && sim.home.bins.falling() && !sim.home.bins.has && !sim.home.bins.shown(), "{how}: it is gone");
            assert_eq!(sim.names().join(" ") == before, how != "over", "{how}");
        }
        fp::look::wear(fp::look::Settings::default());
    }

    /// One's own app let go over Open source comes back to its place, moving is over, and the App Store has it; let go over Mod it does the same, and Violet has it, also an app of the phone and one that has to stay, which cannot go at all.
    #[test]
    fn the_foot_takes_only_what_can_be_done() {
        let _held = fp::look::hold_worn();
        let mut sim = Sim::new(&[], false);
        for (i, foot) in [(7, FOOT_LEFT), (6, FOOT_RIGHT)] {
            sim.drags(&[sim.middle(i), foot], 20, |_| {});
            sim.finger(TOUCH_UP, foot.0, foot.1);
            sim.frames(50, |_| {});
        }
        assert!(sim.did.is_empty() && sim.names().len() == 10 && sim.stands());
        sim.drags(&[sim.middle(2), FOOT_RIGHT], 20, |_| {});
        sim.finger(TOUCH_UP, FOOT_RIGHT.0, FOOT_RIGHT.1);
        assert_eq!(sim.did, [Out::Source("weather".into())]);
        sim.frames(80, |_| {});
        assert!(sim.board.over() && sim.stands() && sim.names().len() == 10);
        for (i, name, foot) in [(3, "compass", FOOT_RIGHT), (2, "weather", FOOT_ALONE), (7, "settings", FOOT_ALONE), (6, "store", FOOT_ALONE)] {
            for touched in [false, true] {
                let mut sim = Sim::new(&[], false);
                let before = sim.names().join(" ");
                if touched {
                    let (x, y) = sim.middle(i);
                    sim.tap(x, y + 10.0);
                    sim.frames(40, |_| {});
                    sim.tap(foot.0, foot.1);
                } else {
                    sim.drags(&[sim.middle(i), foot], 24, never_three);
                    sim.rests(foot, 12, |_| {});
                    carrysim::shot(&sim.c, "HOLD_SHOTS", &format!("mod-{name}"));
                    sim.finger(TOUCH_UP, foot.0, foot.1);
                }
                assert_eq!(sim.did, [Out::Mod(name.into())], "{name} {touched}");
                sim.frames(80, |_| {});
                assert!(sim.board.over() && sim.stands() && sim.names().join(" ") == before && sim.home.layout.thrown.is_empty() && !sim.home.bins.shown(), "{name} {touched}: all of Home is as it was");
            }
        }
        fp::look::wear(fp::look::Settings::default());
    }

    /// Held by a finger that was on it already: it lifts from as small as its press has left it, without a step, is in the hand and follows; let go where it was it lies down again, nothing is done, and all of them can still be moved. (Low on the
    /// glass too, where the trash comes up under the finger: nothing is thrown away by holding it.)
    #[test]
    fn one_that_is_held_lifts_and_let_go_lies_down_again() {
        let _held = fp::look::hold_worn();
        for (i, off) in [(2, (10.0, 30.0)), (4, (0.0, 0.0)), (8, (20.0, 55.0)), (9, (-60.0, -20.0))] {
            for goes in [false, true] {
                let mut sim = Sim::new(&[], false);
                sim.board.begins(&mut sim.home, &sim.s, false);
                let (mid, before) = (sim.middle(i), sim.names().join(" "));
                let at = (px(mid.0 + off.0), px((mid.1 + off.1).min(790.0)));
                fp::feel::record(true);
                sim.board.lifts(i, (0.976, -0.1), at, Trail::new(at.0, at.1, 0), &mut sim.home, &sim.s, sim.now);
                assert_eq!(fp::feel::take(), ["press"], "felt as it lifts");
                let (name, mut size) = (sim.s.apps[i].name.clone(), 0.976);
                let is = |sim: &Sim| { let t = &sim.board.tiles[sim.board.tile(&name).unwrap()]; (t.at[0].value, t.at[1].value - px(sim.home.scroll) as f32, t.size.value) };
                let first = is(&sim);
                sim.frames(40, |sim| {
                    let now = is(sim);
                    assert!((now.0, now.1) == (first.0, first.1) && now.2 >= size - 0.004 && now.2 - size < 0.02, "it lifts where it is: {now:?} after {size}");
                    size = now.2;
                });
                assert!(size == LIFT && sim.home.bins.shown() && sim.home.scroll == 0.0);
                let (x, y) = (at.0 as f32 / SCALE, at.1 as f32 / SCALE);
                if goes {
                    for k in 1..=12 {
                        sim.finger(TOUCH_MOVE, x, y - 16.0 * k as f32);
                        let now = is(&sim);
                        assert!((now.0 - first.0).abs() < 0.1 && (now.1 - first.1 + 32.0 * k as f32).abs() < 1.1, "with the finger: {now:?} {first:?} {k}");
                        sim.frames(1, |_| {});
                    }
                    sim.finger(TOUCH_UP, x, y - 192.0);
                } else {
                    sim.finger(TOUCH_MOVE, x + 1.0, y);
                    sim.finger(TOUCH_UP, x + 1.0, y);
                    assert_eq!(fp::feel::take(), Vec::<&str>::new(), "nothing was done");
                }
                fp::feel::record(false);
                sim.frames(60, never_three);
                assert!(sim.did.is_empty() && sim.stands() && sim.names().join(" ") == before && !sim.board.ending(), "{i} {goes}: {:?}", sim.did);
            }
        }
        fp::look::wear(fp::look::Settings::default());
    }

    /// Where a tile in the hand lies over another there is no edge between them, lighter or darker than both: only its own tone tells it from that, light and dark; and it comes from the tone of a pressed tile, without a step back.
    #[test]
    fn no_edge_is_round_a_tile_in_the_hand() {
        let _held = fp::look::hold_worn();
        for looks in [&[][..], &[("appearance", "dark")]] {
            let mut sim = Sim::new(looks, false);
            let (x, y) = sim.middle(2);
            sim.board.lifts(2, (0.976, 0.0), (px(x), px(y)), Trail::new(px(x), px(y), 0), &mut sim.home, &sim.s, sim.now);
            let plate = |sim: &Sim| sim.c.get(px(x) + 60, px(y)) & 255;
            let (own, pressed) = (fp::b().key & 255, fp::b().key_pressed & 255);
            let mut was = pressed;
            sim.frames(20, |sim| {
                assert!(plate(sim).abs_diff(own) + 1 >= was.abs_diff(own), "{looks:?}: only further from its own tone: {:x} {was:x}", plate(sim));
                was = plate(sim);
            });
            assert!(was.abs_diff(own) >= 2 * pressed.abs_diff(own) - 2 && (was > own) == (pressed > own), "{own:x} {pressed:x} {was:x}");
            // (its right side over the tile beside it)
            sim.finger(TOUCH_MOVE, x + 85.0, y);
            sim.frames(4, |_| {});
            let row: Vec<u32> = (0..80).map(|k| sim.c.get(px(x + 85.0 + 83.0 * LIFT) - 40 + k, px(y)) & 255).collect();
            sim.finger(TOUCH_MOVE, x + 60.0, y + 90.0);
            sim.frames(40, |_| {});
            carrysim::shot(&sim.c, "HOLD_SHOTS", if looks.is_empty() { "held-light" } else { "held-dark" });
            assert!((row[0], row[79]) == (was, own) && row.iter().all(|v| (was.min(own)..=was.max(own)).contains(v)), "{looks:?}: {row:x?}");
        }
        fp::look::wear(fp::look::Settings::default());
    }

    /// (The owner, 28 December: "when hpdlign on an app on the home screen lets say it cant be open sourced then we dont even neexd to shw thaht option at the bottom, for beter UX just have the rmeove there and then if you cna open source
    /// it we have both ptiosn there"; and later: "for apps you downloaded I also want the option for modding there".) The foot says what can be done with the one it is about, held, carried or touched, and nothing else: Remove, Mod and Open source,
    /// the first two, or Mod alone in the middle. And each of them does what it says, by a touch as well.
    #[test]
    fn the_foot_says_what_can_be_done_with_the_one_it_is_about() {
        let _held = fp::look::hold_worn();
        let heads = |sim: &Sim| if sim.home.bins.falling() { Vec::new() } else { sim.home.bins.says_now() };
        let (remove, mods, open) = ((Which::Trash, Says::Remove), (Which::Mod, Says::Mod), (Which::Source, Says::OpenSource));
        for (name, way, with) in [("weather", Some(Way::Deleted), vec![remove, mods, open]), ("compass", Some(Way::Off), vec![remove, mods]), ("settings", None, vec![mods]), ("store", None, vec![mods])] {
            for touched in [false, true] {
                let mut sim = Sim::new(&[], false);
                sim.frames(40, |_| {});
                assert!(heads(&sim).is_empty(), "it is about none of them yet");
                let i = sim.names().iter().position(|n| *n == name).unwrap();
                let (x, y) = sim.middle(i);
                if touched {
                    sim.tap(x, y + 10.0);
                } else {
                    sim.board.lifts(i, (0.976, 0.0), (px(x), px(y)), Trail::new(px(x), px(y), 0), &mut sim.home, &sim.s, sim.now);
                }
                assert_eq!(heads(&sim), with, "{name}: at once");
                sim.frames(60, |_| {});
                carrysim::shot(&sim.c, "HOLD_SHOTS", &format!("foot-{name}-{touched}"));
                assert_eq!(sim.home.bins.shown(), !with.is_empty(), "{name}: with nothing to say it is not there");
                if with.len() == 1 {
                    assert_eq!(sim.home.bins.mouth(Which::Mod)[0], 180.0, "alone it stands in the middle");
                }
                if !touched {
                    sim.finger(TOUCH_UP, x, y);
                }
                // and what it says is done by a touch
                let foot = sim.home.bins.mouth(if way.is_some() { Which::Trash } else { Which::Mod });
                sim.tap(foot[0], foot[1]);
                assert_eq!(sim.did, [if way.is_some() { Out::Thrown(name.into()) } else { Out::Mod(name.into()) }]);
                sim.frames(90, |_| {});
                assert_eq!(sim.home.layout.thrown.iter().map(|t| (t.id.as_str(), t.way)).collect::<Vec<_>>(), way.map(|w| (name, w)).into_iter().collect::<Vec<_>>());
                assert_eq!(sim.names().contains(&name), way.is_none());
                if way.is_some() {
                    assert_eq!(heads(&sim), [(Which::Trash, Says::Undo)], "{name}: it can be had back");
                    sim.throws.left();
                    sim.board.keeps_no_more(&mut sim.home, &sim.s, sim.now);
                    sim.frames(60, |_| {});
                    assert!(heads(&sim).is_empty() && !sim.home.bins.shown(), "{name}: and then there is nothing to say");
                }
            }
        }
        // from one to the other what is new comes and what is not for that one goes; and moving is over with something in the trash: that alone stays
        let mut sim = Sim::new(&[], false);
        for (i, with) in [(2, vec![remove, mods, open]), (3, vec![remove, mods]), (2, vec![remove, mods, open]), (7, vec![mods]), (3, vec![remove, mods])] {
            let (x, y) = sim.middle(i);
            sim.tap(x, y + 10.0);
            sim.frames(12, |_| {});
            assert_eq!(heads(&sim), with, "{i}");
        }
        sim.tap(FOOT_LEFT.0, FOOT_LEFT.1);
        sim.frames(60, |_| {});
        sim.board.end(&mut sim.home, &sim.s, sim.now);
        sim.frames(90, |_| {});
        assert!(sim.board.over() && heads(&sim) == [(Which::Trash, Says::Undo)] && sim.home.bins.mouth(Which::Trash)[0] == 180.0);
        // the App Store has one's own by a touch too
        let mut sim = Sim::new(&[], false);
        let (x, y) = sim.middle(2);
        sim.tap(x, y + 10.0);
        sim.frames(40, |_| {});
        sim.tap(FOOT_RIGHT.0, FOOT_RIGHT.1);
        assert_eq!(sim.did, [Out::Source("weather".into())]);
        fp::look::wear(fp::look::Settings::default());
    }

    /// On tile `i`, where it says nothing (points): between its name and its picture, at its left.
    fn on_it(sim: &Sim, i: usize) -> (f32, f32) {
        let r = sim.home.tile_rect(i).unwrap();
        (r.x0 as f32 / SCALE + 30.0, r.y0 as f32 / SCALE + 82.0)
    }
    /// (The owner, 28 December: "I actually think that actually tapping it just does that".) The one that was held is as wide as the next width with each tap: its sides go
    /// there without a step, what stands on it stays or goes over, the others make room, and none is ever seen to jump. It is kept, and all of it is Home at rest in the end.
    #[test]
    fn a_tap_on_the_one_it_is_about_goes_from_one_width_to_the_next() {
        let _held = fp::look::hold_worn();
        for looks in [&[][..], &[("appearance", "dark")]] {
            let night = !looks.is_empty();
            // (one at the left, one at the right, the first of all, and the last row)
            for i in [2, 3, 0, 9, 8] {
                let mut sim = Sim::new(looks, false);
                sim.frames(2, |_| {});
                let (x, y) = sim.middle(i);
                sim.board.lifts(i, (0.976, 0.0), (px(x), px(y.min(790.0))), Trail::new(px(x), px(y), 0), &mut sim.home, &sim.s, sim.now);
                sim.frames(20, |_| {});
                sim.finger(TOUCH_UP, x, y.min(790.0));
                sim.frames(50, |_| {});
                let (name, order) = (sim.s.apps[i].name.clone(), sim.names().join(" "));
                for (n, wide) in [162.0, 672.0, 332.0].into_iter().enumerate() {
                    let at = on_it(&sim, i);
                    assert!((60.0..CLEAR - 20.0).contains(&at.1), "{name}: it can be reached: {at:?}");
                    let k = sim.board.tile(&name).unwrap();
                    let from = sim.board.tiles[k].wide.value;
                    sim.did.clear();
                    sim.film = std::env::var_os("FILM_WIDE").filter(|_| i == 2).map(|_| ("HOLD_SHOTS", format!("wide-{}{n}", if night { "dark-" } else { "" }), 0));
                    let seen = |sim: &Sim| sim.board.tiles.iter().map(|t| (t.name.clone(), t.at[0].value, t.at[1].value - sim.board.sees(&sim.home))).collect::<Vec<_>>();
                    let mut was = seen(&sim);
                    sim.tap(at.0, at.1);
                    assert_eq!(sim.did, [Out::Wider(name.clone())]);
                    let mut ways = vec![from];
                    sim.frames(70, |sim| {
                        let k = sim.board.tile(&name).unwrap();
                        ways.push(sim.board.tiles[k].wide.value);
                        // nothing jumps, not even where Home has other rows now
                        let now = seen(sim);
                        for (a, b) in was.iter().zip(&now) {
                            assert!((a.1 - b.1).hypot(a.2 - b.2) < 110.0, "{name}: {} jumps from {:?} to {:?}", a.0, (a.1, a.2), (b.1, b.2));
                        }
                        was = now;
                    });
                    sim.film = None;
                    assert_eq!(*ways.last().unwrap(), wide);
                    // (with its weight, once a little past it: the owner, 28 December, "a nice physical feeling")
                    let there = ways.iter().position(|w| (w - wide) * (wide - from) >= 0.0).unwrap();
                    assert!(ways[..=there].windows(2).all(|w| (w[1] - w[0]) * (wide - from) >= 0.0), "never back on its way: {ways:?}");
                    assert!(ways.iter().all(|w| (w - wide) * (wide - from).signum() <= PAST * SCALE + 0.1), "{ways:?}");
                    assert!(sim.stands() && sim.board.rests(&sim.home) && sim.names().join(" ") == order, "{name}");
                    let r = sim.home.tile_rect(i).unwrap();
                    assert!(r.width() as f32 == wide && r.y0 >= 0 && r.y1 <= px(CLEAR) + 2, "{name}: all of it is in sight: {r:?}");
                    // (what is on the glass is Home at rest, but for the foot and the line at its side)
                    let mut rest = Canvas::new(W, H);
                    let all = rest.bounds();
                    sim.home.draw(&mut rest, &sim.fonts, &sim.s, all);
                    let inner = if sim.home.cell(i).unwrap().inner() < 0.0 { r.x0 + 14..r.x0 + 22 } else { r.x1 - 22..r.x1 - 14 };
                    let line = Rect::new(inner.start, (r.y0 + r.y1) / 2 - 36, inner.end, (r.y0 + r.y1) / 2 + 36);
                    let wrong = (90 * W..1360 * W).filter(|i| sim.c.px[*i] != rest.px[*i] && !line.contains((i % W) as i32, (i / W) as i32)).count();
                    assert_eq!(wrong, 0, "{name} at {wide}");
                    carrysim::shot(&sim.c, "HOLD_SHOTS", &format!("width-{}{name}-{wide}", if night { "dark-" } else { "" }));
                }
                assert!(sim.home.layout.sizes.is_empty(), "a half again is what every tile is");
            }
        }
        fp::look::wear(fp::look::Settings::default());
    }

    /// (The owner, 28 December: "And I like: 947 pull its edge", and of that "it should snap more to the 3 different size options".) The side of the one it is about is where the finger is, but near one of the three widths, where it is held;
    /// the other side stays. It falls into the next one, both ways and as often as the finger likes, and let go it stands at exactly one of them. The rest of the tile is carried as before, and a tap at the side is a tap.
    #[test]
    fn its_side_is_pulled_to_the_nearest_of_the_three_widths() {
        let _held = fp::look::hold_worn();
        for (night, i) in [(false, 2), (true, 3), (false, 0), (false, 9)] {
            let mut sim = Sim::new(if night { &[("appearance", "dark")] } else { &[] }, false);
            sim.frames(2, |_| {});
            let (x, y) = sim.middle(i);
            sim.board.lifts(i, (0.976, 0.0), (px(x), px(y.min(790.0))), Trail::new(px(x), px(y), 0), &mut sim.home, &sim.s, sim.now);
            sim.frames(20, |_| {});
            sim.finger(TOUCH_UP, x, y.min(790.0));
            sim.frames(50, |_| {});
            let name = sim.s.apps[i].name.clone();
            let ix = |sim: &Sim| sim.s.apps.iter().position(|a| a.name == name).unwrap();
            let of = |sim: &Sim| { let t = &sim.board.tiles[sim.board.tile(&name).unwrap()]; (t.at[0].value, t.wide.value, t.side) };
            // (its line is there, and black on white: four points wide, and nothing beside it)
            let line = |sim: &Sim| {
                let (r, side) = (sim.home.tile_rect(ix(sim)).unwrap(), of(sim).2);
                let x = if side < 0.0 { r.x0 + 18 } else { r.x1 - 18 };
                sim.c.get(x, (r.y0 + r.y1) / 2) == fp::b().ink_1 && sim.c.get(x + 12, (r.y0 + r.y1) / 2) != fp::b().ink_1
            };
            assert!(line(&sim) && sim.board.rests(&sim.home), "{name}");
            for (to, size) in [(76.0, TileSize::Quarter), (300.0, TileSize::Full), (180.0, TileSize::Half), (400.0, TileSize::Full), (112.0, TileSize::Quarter), (138.0, TileSize::Half)] {
                let (x0, w0, side) = of(&sim);
                let r = sim.home.tile_rect(ix(&sim)).unwrap();
                let (from, y) = (if side < 0.0 { x0 / SCALE + 6.0 } else { (x0 + w0) / SCALE - 6.0 }, (r.y0 + r.y1) as f32 / 4.0);
                let goes = from + side * (to - w0 / SCALE);
                let was = std::cell::Cell::new(of(&sim));
                let mut sizes = vec![sim.home.size(&name)];
                sim.did.clear();
                sim.drags(&[(from, y), (goes, y + 6.0)], 30, |sim| {
                    let now = of(sim);
                    // it goes with the finger, without a step, and the other side does not move at all
                    assert!((now.1 - was.get().1).abs() < 60.0, "{name}: {:?} {now:?}", was.get());
                    let stays = |o: (f32, f32, f32)| if side < 0.0 { o.0 + o.1 } else { o.0 };
                    assert!((stays(now) - stays(was.get())).abs() < 0.1, "{name}: its other side stays: {:?} {now:?}", was.get());
                    was.set(now);
                    sizes.push(sim.home.size(&name));
                });
                sim.rests((goes, y + 6.0), 20, |_| {});
                let wide = of(&sim).1 / SCALE;
                let (least, most) = (TileSize::Quarter.wide(), TileSize::Full.wide());
                let near = (size.wide() - to).abs() <= FALLS_BACK + 0.1;
                if to < least || to > most {
                    assert!((wide - to.clamp(least, most)).abs() < GIVES_WAY && (wide - to).abs() < (to.clamp(least, most) - to).abs(), "{name}: past the last of them it gives way: {wide} for {to}");
                } else if near {
                    assert!((wide - size.wide()).abs() < HELD_GIVES.0 && (wide - size.wide()) * (to - size.wide()) >= 0.0, "{name}: held at {}: {wide} for {to}", size.wide());
                } else {
                    assert!((wide - to).abs() < 1.1, "{name}: between them it is where the finger is: {wide} for {to}");
                }
                if near || to < least || to > most {
                    assert_eq!(sim.home.size(&name), size, "{name} at {to}");
                }
                sizes.dedup();
                assert!(sizes.len() <= 3 && sim.did.is_empty(), "{name}: from one to the next: {sizes:?}");
                let was = std::cell::Cell::new(of(&sim).1);
                sim.finger(TOUCH_UP, goes, y + 6.0);
                sim.frames(70, |sim| {
                    assert!((of(sim).1 - was.get()).abs() < 90.0);
                    was.set(of(sim).1);
                });
                assert_eq!(of(&sim).1, size.wide() * SCALE);
                assert!(sim.stands() && sim.board.rests(&sim.home) && line(&sim), "{name} at {to}: at rest, with its line");
                let r = sim.home.tile_rect(ix(&sim)).unwrap();
                assert!(r.y0 >= 0 && r.y1 <= px(CLEAR) + 2, "{name}: all of it is in sight: {r:?}");
            }
            // a tap there is a tap; up and down it is no pull; and the tile is carried from anywhere else
            let r = sim.home.tile_rect(ix(&sim)).unwrap();
            let side = of(&sim).2;
            let (x, y) = ((if side < 0.0 { r.x0 + 12 } else { r.x1 - 12 }) as f32 / SCALE, (r.y0 + r.y1) as f32 / 4.0);
            sim.drags(&[(x, y), (x + 3.0, y - 40.0)], 12, |sim| assert!(sim.board.pull.is_none()));
            assert!(sim.board.hand.is_some());
            sim.drags(&[(x + 3.0, y - 40.0), (x, y)], 12, |_| {});
            sim.finger(TOUCH_UP, x, y);
            sim.frames(70, |_| {});
            sim.did.clear();
            sim.tap(x, y);
            assert_eq!(sim.did, [Out::Wider(name.clone())]);
            sim.frames(70, |_| {});
            let (x, y) = sim.middle(ix(&sim));
            sim.drags(&[(x, y), (x + 60.0, y)], 12, |sim| assert!(sim.board.pull.is_none()));
            assert!(sim.board.hand.is_some());
            sim.finger(TOUCH_UP, x, y);
            sim.frames(90, |_| {});
            assert!(sim.stands());
            // (it is over, and no line is left)
            sim.board.end(&mut sim.home, &sim.s, sim.now);
            sim.frames(60, |_| {});
            assert!(sim.board.tiles.iter().all(|t| t.line.value == 0.0));
        }
        fp::look::wear(fp::look::Settings::default());
    }

    /// Something one can feel: at each width the side gives a little and stays, however slowly it is pulled, until it is pulled out; it falls into the next one with a tick and one swing, and what is let go, thrown or sent there by a tap
    /// is past its place once, by two points at the most, and there within half a second. No picture has a step in it that the finger did not make. The line at the side is thicker and shorter under the finger, longer while the side goes, and
    /// itself again in the end; and a tap dips it.
    #[test]
    fn a_side_that_is_pulled_has_weight_and_is_felt_at_each_width() {
        let _held = fp::look::hold_worn();
        let mut sim = Sim::new(&[], false);
        sim.frames(2, |_| {});
        let (x, y) = sim.middle(2);
        sim.board.lifts(2, (0.976, 0.0), (px(x), px(y)), Trail::new(px(x), px(y), 0), &mut sim.home, &sim.s, sim.now);
        sim.frames(20, |_| {});
        sim.finger(TOUCH_UP, x, y);
        sim.frames(50, |_| {});
        let name = sim.s.apps[2].name.clone();
        let of = |sim: &Sim| { let t = &sim.board.tiles[sim.board.tile(&name).unwrap()]; (t.at[0].value / SCALE, t.wide.value / SCALE, t.grip.value, t.drawn.value) };
        let at_side = |sim: &Sim| { let (x, w, ..) = of(sim); let r = sim.home.tile_rect(sim.s.apps.iter().position(|a| a.name == name).unwrap()).unwrap(); (x + w - 6.0, (r.y0 + r.y1) as f32 / 4.0) };
        let mut ticks = 0;
        // slowly, from the half to the quarter and on to all of it: a point in every picture
        let (half, quarter, full) = (TileSize::Half.wide(), TileSize::Quarter.wide(), TileSize::Full.wide());
        let (from, y) = at_side(&sim);
        assert_eq!(of(&sim).1, half);
        sim.finger(TOUCH_DOWN, from, y);
        sim.frames(12, |_| {});
        assert!(of(&sim).2 > 0.9 && of(&sim).3 == 0.0, "the line has the finger at once");
        fp::feel::record(true);
        let (mut was, mut out, mut most) = (of(&sim).1, Vec::new(), 0.0f32);
        for k in 1..=(half - quarter + 6.0) as i32 + (full - quarter + 12.0) as i32 {
            let down = (half - quarter + 6.0) as i32;
            let finger = if k <= down { from - k as f32 } else { from - down as f32 + (k - down) as f32 };
            sim.finger(TOUCH_MOVE, finger, y);
            sim.frames(1, |_| {});
            ticks += fp::feel::take().iter().filter(|k| **k == "tick").count();
            let wide = of(&sim).1;
            assert!((wide - was).abs() < 7.0, "no step: {was} to {wide} with the finger at {}", finger - from + half);
            (was, most) = (wide, most.max(of(&sim).3));
            out.push((finger - from + half, wide));
        }
        // (how long it stays at each of them)
        let stays = |at: f32| out.iter().filter(|(_, w)| (w - at).abs() < HELD_GIVES.0).count();
        assert!(stays(half) > 30 && stays(quarter) > 30 && stays(full) > 14, "{} {} {}", stays(half), stays(quarter), stays(full));
        assert!(out.iter().all(|(f, w)| (f - w).abs() < FALLS_IN + 1.0), "never far from the finger");
        assert_eq!(ticks, 3, "into the quarter, the half and all of it: one tick each");
        assert!(most > 0.4, "the line is drawn out as it goes: {most}");
        sim.finger(TOUCH_UP, from - half + full + 6.0, y);
        sim.frames(60, |_| {});
        assert!(of(&sim) == (of(&sim).0, full, 0.0, 0.0) && sim.stands());
        // let go between two of them, still, slowly and thrown either way; and by a tap
        for (goes, frames, rests) in [(-60.0, 20, 12), (-110.0, 20, 12), (-60.0, 7, 0), (-120.0, 5, 0), (-30.0, 4, 0), (0.0, 0, 0), (0.0, 0, 0), (0.0, 0, 0)] {
            let (at, y) = at_side(&sim);
            let left = of(&sim).0;
            if frames == 0 {
                sim.finger(TOUCH_DOWN, left + 60.0, y);
                sim.frames(3, |_| {});
                sim.finger(TOUCH_UP, left + 60.0, y);
            } else {
                // (outward from the narrowest one)
                let goes = if of(&sim).1 <= quarter + 1.0 { -goes } else { goes };
                sim.finger(TOUCH_DOWN, at, y);
                sim.frames(3, |_| {});
                for k in 1..=frames {
                    sim.finger(TOUCH_MOVE, at + goes * k as f32 / frames as f32, y);
                    sim.frames(1, |_| {});
                }
                sim.frames(rests, |_| {});
                sim.finger(TOUCH_UP, at + goes, y);
            }
            let (start, end) = (of(&sim).1, sim.home.size(&name).wide());
            let (mut way, mut dip) = (vec![start], 0.0f32);
            sim.frames(40, |sim| { way.push(of(sim).1); dip = dip.max(of(sim).2); });
            let past = way.iter().map(|w| (w - end) * (end - start).signum()).fold(0.0f32, f32::max);
            let what = format!("{goes} in {frames}: from {start} to {end}");
            assert!(past <= PAST + 0.05, "{what}: {past} past its place");
            assert!((end - start).abs() < 12.0 || past > 0.3, "{what}: it has weight: {past}");
            let there = way.iter().rposition(|w| (w - end).abs() > 0.5).map_or(0, |k| k + 1);
            assert!(there <= 32, "{what}: there after {there} pictures");
            let turns = way.windows(3).filter(|w| (w[1] - w[0]) * (w[2] - w[1]) < 0.0 && (w[1] - end).abs() > 0.25).count();
            assert!(turns <= 2, "{what}: once past it and back: {way:?}");
            if frames == 0 {
                assert!(dip > 0.5, "{what}: the line dips: {dip}");
            }
            sim.frames(30, |_| {});
            assert!(sim.stands() && of(&sim).1 == end && of(&sim).2 == 0.0 && of(&sim).3 == 0.0, "{what}");
        }
        fp::feel::record(false);
        fp::look::wear(fp::look::Settings::default());
    }

    /// (The owner's phone, 28 December: Settings, as wide as the glass, pulled to half of that, was two rows higher at once, beside another, and Home had slid down under the finger.) Home as it was there, seen at its lower end: the
    /// one whose side is pulled stays in its row and at its height as long as a finger has it, whichever width it gets; and pulled back all of Home is as one saw it before.
    #[test]
    fn the_one_that_is_pulled_stays_under_the_finger() {
        let _held = fp::look::hold_worn();
        fp::look::wear(fp::look::Settings::default());
        for which in 3..9 {
            let mut sim = Sim::new(&[], false);
            for i in 3..6 {
                let name = sim.s.apps[i].name.clone();
                sim.home.sized(&name, TileSize::Full);
            }
            sim.home.arrange_for(&sim.s.apps.clone(), &sim.s);
            sim.home.scroll = sim.home.max_scroll();
            sim.board.begins(&mut sim.home, &sim.s, false);
            sim.frames(4, |_| {});
            let name = sim.s.apps[which].name.clone();
            let ix = |sim: &Sim| sim.s.apps.iter().position(|a| a.name == name).unwrap();
            let places = |sim: &Sim| { let mut p: Vec<_> = sim.s.apps.iter().enumerate().map(|(i, a)| (a.name.clone(), sim.home.cell(i).map(|c| (c.row, c.column, c.width)))).collect(); p.sort(); p };
            let (x, y) = sim.middle(which);
            if !(100.0..680.0).contains(&y) {
                continue;
            }
            sim.board.lifts(which, (0.976, 0.0), (px(x), px(y)), Trail::new(px(x), px(y), 0), &mut sim.home, &sim.s, sim.now);
            sim.frames(20, |_| {});
            sim.finger(TOUCH_UP, x, y);
            sim.frames(60, |_| {});
            let (was, own) = (places(&sim), sim.home.size(&name));
            let on_glass = |sim: &Sim| { let t = &sim.board.tiles[sim.board.tile(&name).unwrap()]; (t.at[1].value - sim.board.sees(&sim.home), t.goal[1] - px(sim.home.scroll) as f32) };
            let (r, side) = (sim.home.tile_rect(ix(&sim)).unwrap(), sim.board.tiles[sim.board.tile(&name).unwrap()].side);
            let (from, y, high) = (if side < 0.0 { r.x0 + 12 } else { r.x1 - 12 } as f32 / SCALE, (r.y0 + r.y1) as f32 / 4.0, on_glass(&sim));
            let mut widths = std::collections::HashSet::new();
            let [there, on] = if side < 0.0 { [330.0, 20.0] } else { [40.0, 345.0] };
            sim.drags(&[(from, y), (there, y + 3.0), (on, y), (from, y + 3.0)], 40, |sim| {
                assert_eq!(on_glass(sim), high, "{name}: it stays at its height under the finger");
                widths.insert(sim.home.size(&name).wide() as i32);
            });
            sim.rests((from, y + 3.0), 20, |sim| assert_eq!(on_glass(sim), high, "{name}: and while that rests"));
            assert!(widths.len() >= 2, "{name}: {widths:?}");
            assert_eq!((sim.home.size(&name), places(&sim)), (own, was.clone()), "{name}: back where it was taken all of Home is as before");
            sim.finger(TOUCH_UP, from, y + 3.0);
            sim.frames(70, |_| {});
            assert!(sim.stands() && places(&sim) == was && sim.home.stays.is_none(), "{name}");
            // (let go at another width, and pulled back to its own with a second pull: Home is as it was before the first)
            let other = if own == TileSize::Full { TileSize::Half } else { TileSize::Full };
            for wants in [other, own] {
                let (r, side) = (sim.home.tile_rect(ix(&sim)).unwrap(), sim.board.tiles[sim.board.tile(&name).unwrap()].side);
                let (x, y) = (if side < 0.0 { r.x0 + 12 } else { r.x1 - 12 } as f32 / SCALE, (r.y0 + r.y1) as f32 / 4.0);
                let to = x + side * (wants.wide() - sim.home.size(&name).wide());
                sim.drags(&[(x, y), (to, y + 3.0)], 30, |_| {});
                sim.finger(TOUCH_UP, to, y + 3.0);
                sim.frames(80, |_| {});
                assert!(sim.stands() && sim.home.size(&name) == wants, "{name}");
            }
            assert_eq!((sim.home.size(&name), places(&sim)), (own, was.clone()), "{name}: with two pulls, too");
            sim.board.end(&mut sim.home, &sim.s, sim.now);
        }
    }

    /// A finger that goes on from the one it is about has it in the hand, and its width stays. Tiles of all widths are carried and dropped among each other:
    /// they come to stand, each where the order says, and a finger that rests moves them once.
    #[test]
    fn tiles_of_all_widths_are_carried_like_any_other() {
        let _held = fp::look::hold_worn();
        let mut sim = Sim::new(&[], false);
        for name in ["music", "compass", "notes", "calculator", "health", "health"] {
            sim.home.sized(name, sim.home.size(name).next());
        }
        sim.home.arrange_for(&sim.s.apps.clone(), &sim.s);
        sim.board.begins(&mut sim.home, &sim.s, false);
        sim.frames(4, |_| {});
        carrysim::shot(&sim.c, "HOLD_SHOTS", "mixed");
        let n = sim.names().len();
        for from in 1..n {
            for to in 1..n {
                let (a, b) = (sim.middle(from), sim.middle(to));
                if from == to || a.1 > 640.0 || b.1 > 620.0 {
                    continue;
                }
                sim.drags(&[a, b], 8, |_| {});
                let (mut orders, mut was) = (0, sim.names().join(" "));
                sim.rests(b, 90, |sim| {
                    let now = sim.names().join(" ");
                    orders += usize::from(now != was);
                    was = now;
                });
                assert!(orders <= 1, "{from} to {to}: {orders} times");
                sim.finger(TOUCH_UP, b.0, b.1);
                sim.frames(70, |_| {});
                assert!(sim.stands() && sim.names().len() == n, "{from} to {to}");
            }
        }
        // from the one it is about
        let mut sim = Sim::new(&[], false);
        let (x, y) = sim.middle(4);
        sim.tap(x, y + 10.0);
        sim.frames(30, |_| {});
        let at = on_it(&sim, 4);
        sim.finger(TOUCH_DOWN, at.0, at.1);
        sim.frames(10, |_| {});
        for k in 1..=6 {
            sim.finger(TOUCH_MOVE, at.0 - 8.0 * k as f32, at.1 - 10.0 * k as f32);
            sim.frames(1, |_| {});
        }
        assert!(sim.board.hand.as_ref().is_some_and(|h| h.name == "notes"));
        sim.finger(TOUCH_UP, at.0 - 48.0, at.1 - 60.0);
        sim.frames(60, |_| {});
        assert!(sim.did.is_empty() && sim.stands() && sim.home.layout.sizes.is_empty(), "{:?}", sim.did);
        // a list has one width
        let mut sim = Sim::new(&[("home", "index")], false);
        let (x, y) = sim.middle(3);
        sim.tap(x, y);
        sim.tap(x, y);
        assert_eq!(sim.did, [Out::Name("compass".into())]);
        fp::look::wear(fp::look::Settings::default());
    }

    /// (The owner's phone, 28 December.) A tile as wide as the glass is put before two that stand beside each other, and behind them again, wherever the finger has it; and none of the others changes its place but those.
    #[test]
    fn a_wide_one_goes_before_two_and_behind_them() {
        let _held = fp::look::hold_worn();
        fp::look::wear(fp::look::Settings::default());
        for side in [-110.0, 0.0, 110.0] {
            let mut sim = Sim::new(&[], false);
            let wide = sim.s.apps[4].name.clone();
            sim.home.sized(&wide, TileSize::Full);
            sim.home.arrange_for(&sim.s.apps.clone(), &sim.s);
            sim.board.begins(&mut sim.home, &sim.s, false);
            sim.frames(4, |_| {});
            let ix = |sim: &Sim, name: &str| sim.s.apps.iter().position(|a| a.name == name).unwrap();
            let row = |sim: &Sim, name: &str| sim.home.cell(ix(sim, name)).unwrap().row;
            let seen = |sim: &Sim| Board::as_seen(&sim.home, &sim.s).iter().map(|a| a.name.clone()).collect::<Vec<_>>();
            let (before, at) = (seen(&sim), row(&sim, &wide));
            let pair: Vec<String> = sim.s.apps.iter().filter(|a| row(&sim, &a.name) == at - 2).map(|a| a.name.clone()).collect();
            assert_eq!(pair.len(), 2);
            let mut carry = |sim: &mut Sim, by: f32| {
                let (x, y) = sim.middle(ix(sim, &wide));
                sim.drags(&[(x + side, y), (x + side, y + by)], 14, |_| {});
                sim.rests((x + side, y + by), 60, |_| {});
                sim.finger(TOUCH_UP, x + side, y + by);
                sim.frames(80, |_| {});
                assert!(sim.stands());
            };
            let high = (sim.home.tile_rect(ix(&sim, &wide)).unwrap().y0 - sim.home.tile_rect(ix(&sim, &pair[0])).unwrap().y0) as f32 / SCALE;
            carry(&mut sim, -high);
            assert!(row(&sim, &wide) < row(&sim, &pair[0]) && row(&sim, &pair[0]) == row(&sim, &pair[1]), "{side}: {:?}", seen(&sim));
            carry(&mut sim, high);
            assert_eq!(seen(&sim), before, "{side}: and back");
        }
    }

    /// A touch on its name gives it another one; on the rest of it another width; the first one on another tile chooses that, wherever it is, and does nothing else. Where nothing is, it is enough. A tap is a tap: what is touched does not come into the hand.
    #[test]
    fn a_tap_is_a_tap() {
        let _held = fp::look::hold_worn();
        let mut sim = Sim::new(&[], false);
        let (x, y) = sim.middle(3);
        // (the first touch says that it is about this one)
        sim.tap(x - 30.0, y - 50.0);
        assert!(sim.did.is_empty() && sim.board.chosen.as_deref() == Some("compass") && sim.home.layout.sizes.is_empty());
        sim.tap(x - 30.0, y - 50.0);
        assert_eq!(sim.did, [Out::Name("compass".into())], "its name");
        // (beside its name it is the width; and on another one nothing again)
        for (dx, dy) in [(55.0, -50.0), (-30.0, 50.0)] {
            sim.tap(x + dx, y + dy);
            assert_eq!(sim.did.last(), Some(&Out::Wider("compass".into())));
            sim.frames(60, |_| {});
            sim.home.layout.sizes.clear();
            sim.home.arrange_for(&sim.s.apps.clone(), &sim.s);
            sim.board.begins(&mut sim.home, &sim.s, false);
            sim.board.chosen = Some("compass".into());
        }
        sim.did.clear();
        let (a, b) = sim.middle(4);
        sim.tap(a, b);
        assert!(sim.did.is_empty() && sim.board.chosen.as_deref() == Some("notes"));
        sim.tap(x, y);
        assert!(sim.did.is_empty() && sim.board.chosen.as_deref() == Some("compass") && sim.home.layout.sizes.is_empty());
        sim.finger(TOUCH_DOWN, x, y);
        sim.finger(TOUCH_MOVE, x + 3.0, y - 3.0);
        assert!(!sim.board.hand.is_some(), "a tremble");
        sim.finger(TOUCH_UP, x + 3.0, y - 3.0);
        sim.tap(180.0, 300.0);
        assert_eq!(sim.did.last(), Some(&Out::Ends));
        let mut k = 0;
        while !sim.board.over() {
            sim.frames(1, |_| {});
            k += 1;
            assert!(k < 90);
        }
        fp::look::wear(fp::look::Settings::default());
    }

    /// Held near to the foot of the glass, Home goes on under the tile, and nothing gives way meanwhile; the tile stays under the finger.
    #[test]
    fn home_goes_on_under_a_tile_that_is_held_at_its_end() {
        let _held = fp::look::hold_worn();
        let mut sim = Sim::new(&[], false);
        for k in 0..10 {
            sim.installed.push(App { name: format!("app{k}"), title: format!("App {k}") });
        }
        sim.s.apps = sim.installed.clone();
        sim.home.arrange_for(&sim.s.apps.clone(), &sim.s);
        sim.board.changes(&mut sim.home, &sim.s, sim.now);
        let (n, max) = (sim.names().len(), sim.home.max_scroll());
        assert!(n == 20 && max > 600.0);
        let before: Vec<String> = sim.names().iter().map(|n| n.to_string()).collect();
        sim.drags(&[sim.middle(4), (180.0, 672.0)], 14, |_| {});
        let under = |sim: &Sim| {
            let (h, t) = (sim.board.hand.as_ref().unwrap(), &sim.board.tiles[sim.board.tile("notes").unwrap()]);
            let far = (t.at[0].value - (h.at.0 - h.grab.0) as f32).hypot(t.at[1].value - (px(sim.home.scroll) + h.at.1 - h.grab.1) as f32);
            assert!(far < 1.0, "{far}");
        };
        let (mut was, mut speeds) = (0.0, Vec::new());
        sim.rests((180.0, 672.0), 150, |sim| {
            under(sim);
            speeds.push(sim.home.scroll - was);
            was = sim.home.scroll;
            if sim.home.scroll < max && speeds.last() != Some(&0.0) {
                assert_eq!(sim.names(), before);
            }
        });
        assert!(speeds[..12].iter().all(|v| *v == 0.0), "a tile that only comes past does not set it going: {speeds:?}");
        assert!(speeds.windows(2).filter(|w| w[1] > 0.0).all(|w| w[1] - w[0] < 1.6), "its speed comes and goes softly: {speeds:?}");
        assert_eq!(sim.home.scroll, max, "to its end");
        sim.finger(TOUCH_UP, 180.0, 600.0);
        sim.frames(60, |_| {});
        assert!(sim.stands());
        fp::look::wear(fp::look::Settings::default());
    }

    /// Pushed fast, Home goes on by itself and nothing is taken along; a touch stops it and is no tap. A finger that is on a tile for a moment first, or goes slowly, takes it. (On an iPhone it is the same.)
    #[test]
    fn a_quick_push_is_for_home_and_a_finger_that_stays_for_the_tile() {
        let mut sim = Sim::new(&[], false);
        sim.frames(30, |_| {});
        let (before, max) = (sim.names().join(" "), sim.home.max_scroll());
        assert!(max > 100.0, "{max}");
        let pushes = |sim: &mut Sim, by: f32| {
            sim.finger(TOUCH_DOWN, 100.0, 500.0);
            sim.frames(1, |_| {});
            for k in 1..=5 {
                sim.finger(TOUCH_MOVE, 101.0, 500.0 + by * k as f32);
                sim.frames(1, |_| {});
            }
            sim.finger(TOUCH_UP, 101.0, 500.0 + by * 5.0);
        };
        pushes(&mut sim, -12.0);
        assert!(sim.board.hand.is_none() && sim.board.rolls.is_some());
        let (mut was, mut far) = (sim.home.scroll, Vec::new());
        assert!(was > 30.0, "with the finger: {was}");
        sim.frames(20, |sim| {
            far.push(sim.home.scroll - was);
            was = sim.home.scroll;
        });
        assert!(far.iter().all(|d| *d >= 0.0) && far.iter().sum::<f32>() > 10.0, "and on by itself: {far:?}");
        // a finger that comes down stops it, and that is all it does
        sim.finger(TOUCH_DOWN, 100.0, 300.0);
        sim.frames(6, |_| {});
        let stands = sim.home.scroll;
        sim.finger(TOUCH_UP, 100.0, 300.0);
        sim.frames(30, |sim| assert_eq!(sim.home.scroll, stands));
        assert!(sim.did.is_empty() && sim.names().join(" ") == before && sim.board.rolls.is_none(), "{:?}", sim.did);
        // back to its beginning, where it stops
        (0..4).for_each(|_| {
            pushes(&mut sim, 30.0);
            sim.frames(40, |_| {});
        });
        sim.frames(120, |_| {});
        assert!(sim.home.scroll == 0.0 && sim.board.rolls.is_none() && sim.did.is_empty() && sim.stands());
        // (slowly, or after a moment: the tile)
        for (first, by) in [(0, -2.0), (10, -12.0)] {
            sim.finger(TOUCH_DOWN, 100.0, 500.0);
            sim.frames(first, |_| {});
            for k in 1..=8 {
                sim.finger(TOUCH_MOVE, 101.0, 500.0 + by * k as f32);
                sim.frames(1, |_| {});
            }
            assert!(sim.board.hand.is_some() && sim.board.rolls.is_none() && sim.home.scroll == 0.0, "after {first} pictures, {by} in each");
            sim.finger(TOUCH_UP, 101.0, 500.0);
            sim.frames(60, |_| {});
        }
    }

    /// Up from the foot of the glass is enough, as it is everywhere; not out of the trash that has something, which gives that back.
    #[test]
    fn up_from_the_foot_ends_it() {
        for x in [20.0, 180.0, 340.0] {
            let mut sim = Sim::new(&[], false);
            sim.frames(30, |_| {});
            sim.finger(TOUCH_DOWN, x, 795.0);
            for k in 1..=6 {
                sim.finger(TOUCH_MOVE, x, 795.0 - 14.0 * k as f32);
                sim.frames(1, |_| {});
            }
            sim.finger(TOUCH_UP, x, 711.0);
            assert_eq!(sim.did, [Out::Ends], "from {x}");
            sim.frames(60, |_| {});
            assert!(sim.board.over() && sim.stands());
        }
    }

    /// Everything comes to rest without a step: of all the pictures of a tile that is let go, of those that give way and of one that comes out of the trash, the last is as good as the one before it, and nothing goes past its
    /// place by a pixel and back.
    #[test]
    fn nothing_shifts_as_it_comes_to_rest() {
        let _held = fp::look::hold_worn();
        let mut sim = Sim::new(&[], false);
        let (a, b) = (sim.middle(2), sim.middle(5));
        sim.drags(&[a, b], 10, |_| {});
        sim.rests(b, 60, |_| {});
        let mut before = Canvas::new(W, H);
        let settles = |sim: &mut Sim, before: &mut Canvas, what: &str| {
            let mut steps = Vec::new();
            let mut k = 0;
            while k == 0 || !sim.stands() || sim.home.bins.moving() {
                before.copy_rows(&sim.c, 0, H as i32);
                sim.frames(1, |_| {});
                let far = before.px.iter().zip(sim.c.px.iter()).map(|(a, b)| (0..3).map(|k| (a >> (8 * k) & 255).abs_diff(b >> (8 * k) & 255)).max().unwrap()).max().unwrap();
                steps.push(far);
                k += 1;
                assert!(k < 200, "{what}");
            }
            assert!(*steps.last().unwrap() <= 12, "{what}: the last picture is another than the one before: {steps:?}");
        };
        sim.finger(TOUCH_UP, b.0, b.1);
        settles(&mut sim, &mut before, "let go");
        sim.drags(&[sim.middle(3), FOOT_LEFT], 20, |_| {});
        sim.finger(TOUCH_UP, FOOT_LEFT.0, FOOT_LEFT.1);
        sim.frames(20, |_| {});
        settles(&mut sim, &mut before, "thrown away");
        sim.tap(FOOT_ALONE.0, FOOT_ALONE.1);
        settles(&mut sim, &mut before, "back again");
        fp::look::wear(fp::look::Settings::default());
    }

    /// After all of it (`calm`): the foot has the trash alone, and it is over once everything stands.
    #[test]
    fn one_goes_and_comes_back_and_it_is_over() {
        let _held = fp::look::hold_worn();
        let mut sim = Sim::new(&[], true);
        let before: Vec<String> = sim.names().iter().map(|n| n.to_string()).collect();
        let does = |sim: &mut Sim, out: Out| {
            sim.board.does(out, &mut sim.home, &mut sim.s, &mut sim.throws, &sim.installed, 0, sim.now);
            let mut k = 0;
            while !sim.board.over() {
                sim.frames(1, never_three);
                k += 1;
                assert!(k < 90, "it is over");
            }
        };
        does(&mut sim, Out::Thrown("weather".into()));
        assert!(!sim.names().contains(&"weather") && sim.home.bins.has);
        sim.board.begins(&mut sim.home, &sim.s, true);
        does(&mut sim, Out::Back(None));
        assert_eq!(sim.names(), before);
        fp::look::wear(fp::look::Settings::default());
    }

    /// Somebody who wants nothing to move: everything is where it belongs with the next picture.
    #[test]
    fn without_movement_all_of_it_is_there_at_once() {
        let _held = fp::look::hold_worn();
        let mut sim = Sim::new(&[("reduce", "on")], false);
        sim.frames(2, |_| {});
        assert!(!sim.home.bins.moving() && !sim.home.bins.shown(), "it is about none of them yet");
        let (a, b) = (sim.middle(2), sim.middle(5));
        sim.drags(&[a, b], 3, |_| {});
        sim.rests(b, 14, |_| {});
        assert!(sim.names()[5] == "weather" && sim.boxes().iter().all(|t| t.2 == Over::Rest));
        sim.finger(TOUCH_UP, b.0, b.1);
        sim.frames(2, |_| {});
        assert!(sim.stands() && sim.board.rests(&sim.home) && sim.home.bins.shown() && !sim.home.bins.moving());
        fp::look::wear(fp::look::Settings::default());
    }

    /// The owner, 28 December: "what is this wiggling, that's super weird". While nobody touches it every picture is the one before it, to the pixel, and none is asked for (`rests`): held and let go, carried, thrown away and back,
    /// with a name or a look that is another; light, dark and as a list. And nothing is left undrawn for that: once it rests, one more picture would be the same.
    #[test]
    fn nothing_moves_and_nothing_is_drawn_while_nobody_touches_it() {
        let _held = fp::look::hold_worn();
        for looks in [&[][..], &[("appearance", "dark")], &[("home", "index")], &[("reduce", "on")], &[("searchBar", "always")]] {
            let mut sim = Sim::new(looks, false);
            let rests = |sim: &mut Sim, what: &str| {
                let mut k = 0;
                while !sim.board.rests(&sim.home) {
                    sim.frames(1, |_| {});
                    k += 1;
                    assert!(k < 90, "{looks:?}, {what}: it comes to rest");
                }
                let was = sim.c.px.to_vec();
                sim.frames(40, |sim| assert!(sim.board.rests(&sim.home) && sim.c.px[..] == was[..], "{looks:?}, {what}: nothing moves"));
            };
            rests(&mut sim, "it has begun");
            let (a, b) = (sim.middle(2), sim.middle(1));
            sim.finger(TOUCH_DOWN, a.0, a.1);
            assert!(!sim.board.rests(&sim.home), "a finger is on it");
            sim.finger(TOUCH_UP, a.0, a.1);
            rests(&mut sim, "touched");
            sim.drags(&[a, b], 10, |sim| assert!(!sim.board.rests(&sim.home)));
            sim.rests(b, 30, |_| {});
            sim.finger(TOUCH_UP, b.0, b.1);
            rests(&mut sim, "carried");
            sim.board.does(Out::Thrown("weather".into()), &mut sim.home, &mut sim.s, &mut sim.throws, &sim.installed, 0, sim.now);
            rests(&mut sim, "thrown away");
            sim.board.does(Out::Back(None), &mut sim.home, &mut sim.s, &mut sim.throws, &sim.installed, 0, sim.now);
            rests(&mut sim, "back again");
            let was = sim.c.px.to_vec();
            sim.home.layout.rename("missions", "Work", "Missions");
            sim.board.renew(Some("missions"));
            assert!(!sim.board.rests(&sim.home));
            rests(&mut sim, "with another name");
            assert!(sim.c.px[..] != was[..], "{looks:?}: the name is there");
            sim.home.layout.rename("missions", "Missions", "Missions");
            // (and it ends from there)
            sim.board.does(Out::Ends, &mut sim.home, &mut sim.s, &mut sim.throws, &sim.installed, 0, sim.now);
            assert!(!sim.board.rests(&sim.home));
            sim.frames(60, |_| {});
            assert!(sim.board.over());
        }
        fp::look::wear(fp::look::Settings::default());
    }

    /// What stands on Home's page beside its tiles stays there while they are moved, and goes with them.
    #[test]
    fn what_stands_over_the_tiles_stays() {
        let _held = fp::look::hold_worn();
        let mut sim = Sim::new(&[("searchBar", "always")], false);
        assert!(sim.home.has_more_than_tiles());
        sim.frames(40, |_| {});
        let mut rest = Canvas::new(W, H);
        let all = rest.bounds();
        sim.home.bare = true;
        sim.home.draw(&mut rest, &sim.fonts, &sim.s, all);
        sim.home.bare = false;
        let field = bento::field();
        // (the first row of tiles begins two points over its end)
        for y in (field.y0..field.y1 - 8).step_by(3) {
            for x in (field.x0..field.x1).step_by(3) {
                assert_eq!(sim.c.get(x, y), rest.get(x, y), "{x} {y} of {field:?}");
            }
        }
        fp::look::wear(fp::look::Settings::default());
    }

    /// For the eye: HOLD_SHOTS=dir FILM=light writes every picture of all of it (or `dark`, or `list`).
    #[test]
    fn films() {
        if std::env::var("HOLD_SHOTS").is_err() {
            return;
        }
        let _held = fp::look::hold_worn();
        let which = std::env::var("FILM").unwrap_or_default();
        for (name, looks) in [("light", &[][..]), ("dark", &[("appearance", "dark")]), ("list", &[("home", "index")])].into_iter().filter(|f| f.0 == which) {
            let mut sim = Sim::new(looks, false);
            sim.film = Some(("HOLD_SHOTS", format!("board-{name}"), 0));
            sim.frames(50, |_| {});
            let (from, to) = (sim.middle(4), sim.middle(3));
            sim.drags(&[from, to], 22, |_| {});
            sim.rests(to, 40, |_| {});
            sim.finger(TOUCH_UP, to.0, to.1);
            sim.frames(30, |_| {});
            sim.drags(&[sim.middle(2), FOOT_RIGHT], 34, |_| {});
            sim.rests(FOOT_RIGHT, 10, |_| {});
            sim.finger(TOUCH_UP, FOOT_RIGHT.0, FOOT_RIGHT.1);
            sim.frames(40, |_| {});
            sim.drags(&[sim.middle(5), FOOT_LEFT], 34, |_| {});
            sim.rests(FOOT_LEFT, 10, |_| {});
            sim.finger(TOUCH_UP, FOOT_LEFT.0, FOOT_LEFT.1);
            sim.frames(60, |_| {});
            sim.tap(FOOT_ALONE.0, FOOT_ALONE.1);
            sim.frames(60, |_| {});
            sim.tap(180.0, 300.0);
            while !sim.board.over() {
                sim.frames(1, |_| {});
            }
        }
        fp::look::wear(fp::look::Settings::default());
    }

    /// The same for 945 and 947 of the canvas: HOLD_SHOTS=dir FILM=edge, a tile pulled at its side to each of the widths, another one that is only touched, and one carried among tiles of all widths; or FILM=foot, one that can be removed and changed, one that can be
    /// opened too, one that can only be changed; one goes and is back, and one is carried over Mod.
    #[test]
    fn films_of_the_width_and_the_foot() {
        let which = std::env::var("FILM").unwrap_or_default();
        if std::env::var("HOLD_SHOTS").is_err() || !matches!(which.as_str(), "edge" | "foot") {
            return;
        }
        let _held = fp::look::hold_worn();
        let mut sim = Sim::new(&[], false);
        sim.film = Some(("HOLD_SHOTS", format!("canvas-{which}"), 0));
        sim.frames(24, |_| {});
        let holds = |sim: &mut Sim, name: &str, frames: u32| {
            let i = sim.names().iter().position(|n| *n == name).unwrap();
            let (x, y) = sim.middle(i);
            sim.board.lifts(i, (0.976, 0.0), (px(x), px(y)), Trail::new(px(x), px(y), 0), &mut sim.home, &sim.s, sim.now);
            sim.frames(frames, |_| {});
            sim.finger(TOUCH_UP, x, y);
        };
        if which == "foot" {
            for name in ["compass", "weather", "settings", "compass"] {
                holds(&mut sim, name, 30);
                sim.frames(60, |_| {});
            }
            // removed by a touch, and back; and one carried over Mod: moving is over with that
            sim.tap(FOOT_LEFT.0, FOOT_LEFT.1);
            sim.frames(80, |_| {});
            sim.tap(FOOT_ALONE.0, FOOT_ALONE.1);
            sim.frames(80, |_| {});
            let from = sim.middle(sim.names().iter().position(|n| *n == "compass").unwrap());
            sim.drags(&[from, (250.0, 742.0)], 30, |_| {});
            sim.rests((250.0, 742.0), 16, |_| {});
            sim.finger(TOUCH_UP, 250.0, 742.0);
            sim.frames(80, |_| {});
        } else {
            holds(&mut sim, "weather", 26);
            sim.frames(40, |_| {});
            let pull = |sim: &mut Sim, name: &str, by: f32, frames: u32| {
                let t = &sim.board.tiles[sim.board.tile(name).unwrap()];
                let (x, y) = ((if t.side < 0.0 { t.at[0].value + 12.0 } else { t.at[0].value + t.wide.value - 12.0 }) / SCALE, (t.at[1].value - sim.board.sees(&sim.home)) / SCALE + 84.0);
                sim.drags(&[(x, y), (x + by, y + 3.0)], frames, |_| {});
                sim.rests((x + by, y + 3.0), 6, |_| {});
                sim.finger(TOUCH_UP, x + by, y + 3.0);
                sim.frames(46, |_| {});
            };
            pull(&mut sim, "weather", -80.0, 34);
            pull(&mut sim, "weather", 240.0, 56);
            pull(&mut sim, "weather", -166.0, 44);
            let at = on_it(&sim, 3);
            sim.tap(at.0, at.1);
            sim.frames(34, |_| {});
            pull(&mut sim, "compass", 78.0, 34);
            let at = on_it(&sim, 3);
            sim.tap(at.0, at.1);
            sim.frames(56, |_| {});
            let i = |sim: &Sim, name: &str| sim.names().iter().position(|n| *n == name).unwrap();
            let (from, to) = (sim.middle(i(&sim, "notes")), sim.middle(i(&sim, "music")));
            sim.drags(&[from, to], 26, |_| {});
            sim.rests(to, 40, |_| {});
            sim.finger(TOUCH_UP, to.0, to.1);
            sim.frames(70, |_| {});
        }
        fp::look::wear(fp::look::Settings::default());
    }

    /// cargo test --release … board -- --ignored --nocapture
    #[test]
    #[ignore = "a measurement"]
    fn what_it_costs() {
        let _held = fp::look::hold_worn();
        let t = Instant::now();
        let mut sim = Sim::new(&[], false);
        println!("Home, and it begins: {:.2} ms", t.elapsed().as_secs_f64() * 1000.0);
        let took = |sim: &mut Sim, what: &str, n: u32| {
            let (mut all, mut most) = (0.0, 0.0f64);
            for _ in 0..n {
                let t = Instant::now();
                sim.frames(1, |_| {});
                let ms = t.elapsed().as_secs_f64() * 1000.0;
                (all, most) = (all + ms, most.max(ms));
            }
            println!("{what}: {:.3} ms a picture, at most {most:.3}", all / f64::from(n));
        };
        took(&mut sim, "they stand", 120);
        let (a, b) = (sim.middle(2), sim.middle(7));
        sim.drags(&[a, b], 10, |_| {});
        sim.finger(TOUCH_MOVE, b.0, b.1);
        took(&mut sim, "one is carried, and the others give way", 40);
        let t = Instant::now();
        (0..100).for_each(|_| sim.home.bins.lay(&mut sim.c));
        println!("the foot of that: {:.3} ms", t.elapsed().as_secs_f64() * 10.0);
    }
}
