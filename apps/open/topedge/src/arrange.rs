//! The control center is put together another way (28 December 2026, the owner: "when you click edit I want to have the option to customize this bar by adding or removing controls from it, exactly like on the iOS control center").
//!
//! The plus in its corner. The two signs, the search and what lies there go, and the controls move up into that room, a little larger, each with a minus at its upper left; the places where nothing stands are pale rounds, and where Violet's
//! ring is "Add a control" stands. All of it on one spring (`OPENS`): how far that is says where everything is, there and back, at any moment.
//!
//! **A finger takes a control at once**, and it is under it, one to one. Where it rests for a moment what stands there gives way (controls.rs `moved`: two change places, and nobody moves who need not), always from how it was when the finger
//! took it: gone on, all of that goes back. Let go it goes into its place with the speed of the hand. The minus: that one gets small and is gone, and leaves a gap. A touch on nothing ends it.
//!
//! **What can be added** stands in the same black, which goes on over all of the glass: everything there is and is not there yet, by groups. All of it fits on one page, so there is nothing to search. A touch: the black goes back, and the new
//! one grows in the first free place.
use crate::{
    controls::{Layout, Place, ALL, COLS, GROUPS, ROWS, WIDE},
    panel::{self, Plan},
};
use violet::faceplate::{
    spring::{rubberband, spring, Motion},
    tokens::Spring,
};

/// It opens and closes; those that give way, and one that goes into its place; one is taken, and let go of; one comes, and one goes.
const OPENS: Spring = spring(0.52, 1.0);
const GIVES_WAY: Spring = spring(0.42, 1.0);
const TAKEN: Spring = spring(0.22, 1.0);
const WIDENS: Spring = spring(0.42, 0.82);
const GROWS: Spring = spring(0.44, 0.74);
const SHRINKS: Spring = spring(0.26, 1.0);
/// What stands on the page where one is chosen.
const COMES: Spring = spring(0.40, 1.0);
/// A place gets free, or is taken.
const FREE: Spring = spring(0.30, 1.0);
const GOES: Spring = spring(0.18, 1.0);
/// So long a finger is over a place before that gives way (s): what it only passes stands still.
const RESTS: f64 = 0.16;
/// A new one waits until the black has come up to where it stands.
const WAITS: f32 = 0.40;
/// Down from the glass's edge: the first row's top; from one to the next.
pub const TOP: f32 = 56.0;
pub const PITCH: f32 = 76.0;
/// So much larger each is.
pub const LARGER: f32 = 0.08;
/// The minus: its middle is so far to the upper left of the middle of a round one; how large it is; and what a finger has of it. (Of a line it is a little further out: its sign stands there.)
pub const MINUS: (f32, f32) = (21.5, 11.0);
const FURTHER: f32 = 1.75;
const TAKES_MINUS: f32 = 19.0;

/// What there is in use is gone by this much of the way, and what there is only here begins to come by that.
const GONE: f32 = 0.45;
const COME: f32 = 0.35;

/// On the page where one is chosen: where the first group begins, how high its word is with the room under it, one row of keys with their names, and what is between two groups. (All there are, in five rows, end over the key at the foot.)
const PAGE: (f32, f32, f32, f32) = (64.0, 30.0, 84.0, 14.0);
/// The way back from there: the middle of a round key, where the cross of the page that switches the phone off is.
pub const BACK: (f32, f32, f32) = (180.0, 706.0, 26.0);

/// The handle at its lower right: a part of a ring so far outside its edge, so long to each side of there (degrees), and what a finger has of it.
pub const HANDLE: (f32, f32) = (4.5, 27.0);
const TAKES_HANDLE: f32 = 19.0;
/// Pulled by that, its end snaps to the two sizes as a tile's side does on Home (../../home/src/board.rs `Pull`, with the same measures, in points): held at one it gives as much as the first of two, and less and less of it; it has to be pulled
/// out so far; then it goes with the finger, and falls into the other one so far before that. Beyond the last of them it gives this much.
const HELD_GIVES: (f32, f32) = (4.0, 12.0);
const PULLED_OUT: f32 = 22.0;
const FALLS_IN: f32 = 26.0;
const FALLS_BACK: f32 = 14.0;
const GIVES: f32 = 10.0;
const IN: Spring = spring(0.24, 0.70);
const OUT: Spring = spring(0.16, 1.0);
/// Let go of between the two it goes where it would be after so long (s).
const THROWN: f32 = 0.08;

/// One of those that stand there, or are on their way out.
#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub what: usize,
    /// Its middle, where it stands while they are arranged (of one that takes two places, of the first of them).
    pub at: [Motion; 2],
    /// How far it is on into its second place, 0 to 1.
    pub wide: Motion,
    /// It grows to the left: the middle of its last round end, which stays where it is.
    end: Option<f32>,
    /// How much of it there is, 0 to 1.
    pub there: Motion,
    waits: f32,
}

/// The one under the finger.
struct Held {
    what: usize,
    /// Where it was taken, from its middle; and where the finger is.
    grab: [f32; 2],
    finger: [f32; 2],
    /// How everything stood then.
    from: Layout,
    /// The place it is over, since when, and that this has given way.
    over: Place,
    since: f64,
    gave: bool,
}

/// A finger has the handle of one.
struct Pull {
    what: usize,
    /// Which end of it goes: 1 its right one, -1 its left one, at the end of a row.
    side: f32,
    /// Where the finger took it, and where it is; how much wider than one place it was then; and how everything stood.
    from: f32,
    at: f32,
    was: f32,
    stood: Layout,
    /// The size it is held at, and the last one it was; how far it has to be pulled out of that.
    held: Option<usize>,
    last: usize,
    grasp: f32,
    /// How much wider it is seen, and by how much that is behind where it is to be.
    shown: f32,
    behind: Motion,
    how: &'static Spring,
}
impl Pull {
    fn wants(&self) -> f32 {
        self.was + (self.at - self.from) * self.side
    }
    /// How much wider it is to be, held or not. `most`: from one size to the other.
    fn takes(&mut self, most: f32) -> f32 {
        let wants = self.wants();
        let of = |size: usize| if size == WIDE { most } else { 0.0 };
        let within = |size: usize, by: f32| if wants <= 0.0 { size == 1 } else if wants >= most { size == WIDE } else { (wants - of(size)).abs() < by };
        let near = if wants > most / 2.0 { WIDE } else { 1 };
        let was = self.held.filter(|size| within(*size, self.grasp));
        self.held = was.or_else(|| Some(near).filter(|size| within(*size, if near == self.last { FALLS_BACK } else { FALLS_IN })));
        let Some(size) = self.held else { return wants };
        let far = (wants - of(size)).abs() + 4.0;
        self.grasp = PULLED_OUT.max(if was.is_some() { self.grasp.min(far) } else { far });
        self.last = size;
        let by = wants - of(size);
        of(size) + if wants < 0.0 || wants > most { rubberband(by, GIVES) } else { HELD_GIVES.0 * (1.0 - (-by.abs() / HELD_GIVES.1).exp()) * by.signum() }
    }
}

/// What a finger came down on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum On {
    Minus(usize),
    Control(usize),
    /// Its handle.
    Handle(usize),
    Add,
    Nothing,
}

#[derive(Default)]
pub struct Arrange {
    pub layout: Layout,
    on: bool,
    open: Motion,
    pub items: Vec<Item>,
    held: Option<Held>,
    pulled: Option<Pull>,
    pub lifted: Option<usize>,
    /// How free each place is, row by row: there is a pale round where nothing stands.
    free: Vec<Motion>,
    pub lift: Motion,
    /// What can be added is shown, or on its way there or back; and how much of that page there is.
    pub page: bool,
    pub seen: Motion,
    /// That page is drawn (gallery.rs).
    pub drawn: bool,
    /// It is another picture in this frame.
    stirred: bool,
    /// So far down it was drawn since it began.
    pub low: f32,
    /// What a finger came down on.
    pub finger: Option<(On, [f32; 2])>,
}

fn wide(p: &Place) -> f32 {
    if p.takes == WIDE { 1.0 } else { 0.0 }
}
/// Where a key of the page stands: its middle.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Offer {
    pub what: usize,
    pub at: (f32, f32),
}

impl Arrange {
    /// They are being arranged.
    pub fn on(&self) -> bool {
        self.on
    }
    /// They are, or are on their way back from it: then all of it is drawn as it is on that way.
    pub fn is(&self) -> bool {
        self.on || self.open.value > 0.0
    }
    /// How much there is of what stands there in use only; and of what is there only now.
    pub fn rest(&self) -> f32 {
        let k = (1.0 - self.open() / GONE).max(0.0);
        k * k * (3.0 - 2.0 * k)
    }
    pub fn there(&self) -> f32 {
        let k = ((self.open() - COME) / (1.0 - COME)).max(0.0);
        k * k * (3.0 - 2.0 * k)
    }
    /// How far that is, 0 to 1.
    pub fn open(&self) -> f32 {
        self.open.value.clamp(0.0, 1.0)
    }
    pub fn moving(&self) -> bool {
        self.open.moving() || self.lift.moving() || self.seen.moving() || self.free.iter().any(Motion::moving) || self.items.iter().any(|i| i.there.moving() || i.wide.moving() || i.waits > 0.0 || i.at.iter().any(Motion::moving))
    }
    /// It is drawn anew: something of it moves, or a finger has one.
    pub fn stirs(&self) -> bool {
        self.stirred || self.moving() || self.held.is_some() || self.pulled.is_some()
    }
    pub fn holds(&self) -> bool {
        self.held.is_some()
    }

    /// How it is kept on the phone, or was put back to. (Not while somebody arranges it.)
    pub fn kept(&mut self, text: &str) -> bool {
        let layout = Layout::read(text).unwrap_or_default();
        if self.on || self.open.moving() || layout == self.layout {
            return false;
        }
        self.layout = layout;
        self.items.clear();
        true
    }
    /// All of it comes down anew: nobody arranges anything, and each stands where it does.
    pub fn rests(&mut self, plan: &Plan) {
        let layout = std::mem::take(&mut self.layout);
        *self = Arrange { layout, ..Arrange::default() };
        self.settle(plan);
    }
    fn settle(&mut self, plan: &Plan) {
        self.items = self.layout.all().iter().map(|(what, p)| Item { what: *what, at: plan.arranged(p).map(Motion::at), wide: Motion::at(wide(p)), end: None, there: Motion::at(1.0), waits: 0.0 }).collect();
    }
    pub fn begins(&mut self, plan: &Plan, still: bool) {
        if self.items.is_empty() {
            self.settle(plan);
        }
        self.free = (0..ROWS * COLS).map(|n| Motion::at(self.freedom(n))).collect();
        self.on = true;
        if still { self.open.set(1.0) } else { self.open.aim(1.0) }
    }
    pub fn ends(&mut self, plan: &Plan, still: bool) {
        self.drops(plan, [0.0; 2]);
        self.on = false;
        if self.open.target != 0.0 {
            if still { self.open.set(0.0) } else { self.open.aim(0.0) }
        }
        self.leaves_page();
    }
    /// (The one a finger has is not in its place: that is where it would go.)
    fn freedom(&self, n: usize) -> f32 {
        let one = Place { row: n / COLS, col: n % COLS, takes: 1 };
        let held = self.held.as_ref().map(|h| h.what);
        if self.layout.all().iter().all(|(what, p)| Some(*what) == held || !p.touches(&one)) { 1.0 } else { 0.0 }
    }
    pub fn free(&self, row: usize, col: usize) -> f32 {
        self.free.get(row * COLS + col).map_or(0.0, |m| m.value.clamp(0.0, 1.0))
    }
    /// So many rows stand there while it is arranged: those with something in them, and one more.
    pub fn rows(&self) -> usize {
        (self.layout.rows() + 1).clamp(2, ROWS)
    }
    /// How far down they reach then.
    pub fn base(&self, plan: &Plan) -> f32 {
        TOP + (self.rows() - 1) as f32 * PITCH + plan.key + 4.0
    }
    /// Where the middle of one is now: from where it stands in use to where it does while they are arranged, or is on its way to there.
    pub fn middle(&self, plan: &Plan, i: &Item) -> [f32; 2] {
        let k = self.open();
        let at = i.at.map(|m| m.value);
        let Some(p) = self.layout.of(i.what).filter(|_| k < 1.0) else { return at };
        let rest = plan.middle(&p);
        std::array::from_fn(|n| rest[n] + (at[n] - rest[n]) * k)
    }

    /// The middles of its round ends: of a key they are one.
    pub fn round_ends(&self, plan: &Plan, i: &Item, at: [f32; 2]) -> (f32, f32) {
        if ALL[i.what].is_line() {
            let half = (plan.w - plan.key) / 2.0 + panel::OUT;
            return (at[0] - half, at[0] + half);
        }
        (at[0], at[0] + i.wide.value.max(0.0) * plan.pitch())
    }
    /// Where its minus is.
    pub fn minus(&self, plan: &Plan, i: &Item, at: [f32; 2]) -> (f32, f32) {
        let by = MINUS.0 + if ALL[i.what].is_line() { FURTHER } else { 0.0 };
        (self.round_ends(plan, i, at).0 - by, at[1] - by)
    }
    /// The middle of its handle.
    pub fn handle(&self, plan: &Plan, i: &Item, at: [f32; 2]) -> (f32, f32) {
        let by = (plan.key / 2.0 * (1.0 + LARGER) + HANDLE.0) * std::f32::consts::FRAC_1_SQRT_2;
        (self.round_ends(plan, i, at).1 + by, at[1] + by)
    }
    /// What is under a finger there.
    pub fn hit(&self, plan: &Plan, x: f32, y: f32) -> On {
        let there = |i: &&Item| i.there.target > 0.0;
        for i in self.items.iter().filter(there) {
            let at = self.middle(plan, i);
            let (left, (mx, my)) = (self.round_ends(plan, i, at).0, self.minus(plan, i, at));
            if (x - mx).hypot(y - my) < TAKES_MINUS && (x - left).hypot(y - at[1]) > 14.0 {
                return On::Minus(i.what);
            }
        }
        for i in self.items.iter().filter(there).filter(|i| !ALL[i.what].is_line()) {
            let at = self.middle(plan, i);
            let (mx, my) = self.handle(plan, i, at);
            if (x - mx).hypot(y - my) < TAKES_HANDLE && (x - self.round_ends(plan, i, at).1).hypot(y - at[1]) > 17.0 {
                return On::Handle(i.what);
            }
        }
        for i in self.items.iter().filter(there) {
            let at = self.middle(plan, i);
            let (a, b) = self.round_ends(plan, i, at);
            if (x - x.clamp(a, b)).hypot(y - at[1]) < plan.key / 2.0 + 7.0 {
                return On::Control(i.what);
            }
        }
        On::Nothing
    }

    /// A finger takes one.
    pub fn takes(&mut self, plan: &Plan, what: usize, x: f32, y: f32, now: f64) {
        let Some(over) = self.layout.of(what) else { return };
        let Some(n) = self.items.iter().position(|i| i.what == what) else { return };
        let at = self.middle(plan, &self.items[n]);
        self.held = Some(Held { what, grab: [x - at[0], y - at[1]], finger: [x, y], from: self.layout.clone(), over, since: now, gave: true });
        self.lifted = Some(what);
        self.lift.aim(1.0);
        // (it lies over all the others)
        let mut item = self.items.remove(n);
        item.end = None;
        self.items.push(item);
    }
    /// It goes with the finger.
    pub fn carries(&mut self, plan: &Plan, x: f32, y: f32, now: f64) {
        let rows = self.rows();
        let Some(h) = &mut self.held else { return };
        h.finger = [x, y];
        let at = [x - h.grab[0], y - h.grab[1]];
        if let Some(i) = self.items.iter_mut().find(|i| i.what == h.what) {
            i.at[0].set(at[0]);
            i.at[1].set(at[1]);
        }
        let over = plan.nearest(at, h.over.takes, rows);
        if over != h.over {
            (h.over, h.since, h.gave) = (over, now, false);
        }
    }
    /// It rests over a place: what stands there gives way. True: something has.
    fn gives_way(&mut self, plan: &Plan) -> bool {
        let Some(h) = &mut self.held else { return false };
        h.gave = true;
        let what = h.what;
        let Some(layout) = h.from.moved(what, h.over) else { return false };
        if layout == self.layout {
            return false;
        }
        self.layout = layout;
        self.go(plan, Some(what));
        true
    }
    /// Each goes to its place, but for the one under the finger.
    fn go(&mut self, plan: &Plan, but: Option<usize>) {
        for i in self.items.iter_mut().filter(|i| Some(i.what) != but) {
            let Some(p) = self.layout.of(i.what) else { continue };
            // (one that grows to the left stands with its other end)
            let [x, y] = plan.arranged(&p);
            if i.end.is_some_and(|end| (end - x - wide(&p) * plan.pitch()).abs() > 0.1) {
                i.end = None;
            }
            for (m, to) in i.at.iter_mut().zip([x, y]).skip(usize::from(i.end.is_some())).chain([(&mut i.wide, wide(&p))]) {
                if m.target != to {
                    m.aim(to);
                }
            }
        }
    }

    /// How much this one lies over the others: under a finger, and on its way from there.
    pub fn lies_over(&self, i: &Item) -> f32 {
        let pulled = self.pulled.as_ref().is_some_and(|p| p.what == i.what) || i.wide.moving();
        if pulled { 1.0 } else if self.lifted == Some(i.what) { self.lift.value.clamp(0.0, 1.0) } else { 0.0 }
    }
    /// A finger takes the handle of one: that one lies over the others.
    pub fn takes_handle(&mut self, plan: &Plan, what: usize, x: f32) {
        let (Some(p), Some(n)) = (self.layout.of(what), self.items.iter().position(|i| i.what == what)) else { return };
        let mut item = self.items.remove(n);
        let side = if p.takes == 1 && p.col + 1 == COLS { -1.0 } else { 1.0 };
        item.end = (side < 0.0).then(|| plan.arranged(&p)[0]);
        let was = item.wide.value * plan.pitch();
        self.items.push(item);
        self.pulled = Some(Pull { what, side, from: x, at: x, was, stood: self.layout.clone(), held: Some(p.takes), last: p.takes, grasp: PULLED_OUT, shown: was, behind: Motion::at(0.0), how: &IN });
    }
    /// Its end is where the finger is, or held at one of the two sizes; and what stands there gives way as it gets to that. True: it is another size now.
    pub fn pulls_handle(&mut self, plan: &Plan, x: f32, still: bool) -> bool {
        let Some(p) = &mut self.pulled else { return false };
        p.at = x;
        let was = p.held;
        let to = p.takes(plan.pitch());
        if p.held != was {
            // (from where it is seen)
            p.how = if p.held.is_some() { &IN } else { &OUT };
            p.behind = Motion::at(if still { 0.0 } else { p.shown - to });
            p.behind.aim(0.0);
        }
        let falls = p.held.filter(|_| p.held != was);
        self.shows_pulled(plan);
        falls.is_some_and(|size| self.is_sized(plan, size))
    }
    fn shows_pulled(&mut self, plan: &Plan) {
        let Some(p) = &mut self.pulled else { return };
        p.shown = p.takes(plan.pitch()) + p.behind.value;
        if let Some(i) = self.items.iter_mut().find(|i| i.what == p.what) {
            i.wide.set((p.shown / plan.pitch()).max(0.0));
        }
    }
    /// The one a finger pulls is of this size: always from how all of it stood when that took it. True: that is another one.
    fn is_sized(&mut self, plan: &Plan, takes: usize) -> bool {
        let Some(p) = &self.pulled else { return false };
        let to = if p.stood.of(p.what).is_some_and(|at| at.takes == takes) { Some(p.stood.clone()) } else { p.stood.sized(p.what, takes) };
        let Some(layout) = to.filter(|l| *l != self.layout) else { return false };
        let what = p.what;
        self.layout = layout;
        self.go(plan, Some(what));
        true
    }
    /// The finger lets go of it, with this speed (`taps`: it was only touched): it is of the size it is held at, or of the one it is thrown to; touched, of the other one. True: that is another one than it was in the picture before.
    pub fn drops_handle(&mut self, plan: &Plan, speed: f32, taps: bool) -> bool {
        let Some(p) = &self.pulled else { return false };
        let far = p.shown + speed * p.side * THROWN;
        let size = if taps { WIDE + 1 - p.last } else { p.held.unwrap_or(if far > plan.pitch() / 2.0 { WIDE } else { 1 }) };
        let new = self.is_sized(plan, size);
        self.pulled = None;
        self.go(plan, None);
        new
    }
    /// Let go of, `speed` fast: into its place. True: it stands another way than when it was taken.
    pub fn drops(&mut self, plan: &Plan, speed: [f32; 2]) -> bool {
        if self.held.as_ref().is_some_and(|h| !h.gave) {
            self.gives_way(plan);
        }
        let Some(h) = self.held.take() else { return false };
        self.lift.aim(0.0);
        if let (Some(p), Some(i)) = (self.layout.of(h.what), self.items.iter_mut().find(|i| i.what == h.what)) {
            for ((m, to), v) in i.at.iter_mut().zip(plan.arranged(&p)).zip(speed) {
                m.to(to, v);
            }
        }
        self.stirred = true;
        self.layout != h.from
    }
    /// It is taken out: it gets small where it is, and leaves a gap.
    pub fn takes_out(&mut self, what: usize) {
        self.layout = self.layout.without(what);
        if let Some(i) = self.items.iter_mut().find(|i| i.what == what) {
            i.there.aim(0.0);
        }
    }
    /// One more. True: there was room for it.
    pub fn puts_in(&mut self, plan: &Plan, what: usize, still: bool) -> bool {
        let Some(layout) = self.layout.with(what) else { return false };
        self.layout = layout;
        self.items.retain(|i| i.what != what);
        self.go(plan, None);
        let Some(p) = self.layout.of(what) else { return false };
        let mut there = Motion::at(if still { 1.0 } else { 0.0 });
        if still { there.set(1.0) }
        self.items.push(Item { what, at: plan.arranged(&p).map(Motion::at), wide: Motion::at(0.0), end: None, there, waits: if still { 0.0 } else { WAITS } });
        true
    }

    // ------------------------------------------------------------ the page where one is chosen

    pub fn shows_page(&mut self) {
        (self.page, self.drawn) = (true, false);
    }
    /// All of the glass is black: it gets its light.
    pub fn page_there(&mut self, still: bool) {
        if self.page && self.drawn && self.seen.target == 0.0 {
            if still { self.seen.set(1.0) } else { self.seen.aim(1.0) }
        }
    }
    pub fn leaves_page(&mut self) {
        self.page = false;
        if self.seen.target != 0.0 {
            self.seen.aim(0.0);
        }
    }
    /// What there is to choose from, by groups: the word of each, how far down it stands, and its keys.
    pub fn offers(&self, plan: &Plan) -> Vec<(&'static str, f32, Vec<Offer>)> {
        let mut y = PAGE.0;
        GROUPS.iter().enumerate().filter_map(|(n, name)| {
            let of: Vec<usize> = (0..ALL.len()).filter(|w| ALL[*w].group == n && self.layout.of(*w).is_none()).collect();
            if of.is_empty() {
                return None;
            }
            let top = y;
            let keys = of.iter().enumerate().map(|(i, what)| Offer { what: *what, at: (plan.column(i % COLS) + plan.key / 2.0, top + PAGE.1 + (i / COLS) as f32 * PAGE.2 + plan.key / 2.0) }).collect();
            y += PAGE.1 + of.len().div_ceil(COLS) as f32 * PAGE.2 + PAGE.3;
            Some((*name, top, keys))
        }).collect()
    }
    pub fn offered(&self, plan: &Plan, x: f32, y: f32) -> Option<usize> {
        self.offers(plan).into_iter().flat_map(|g| g.2).find(|o| (x - o.at.0).abs() < 38.0 && (-32.0..54.0).contains(&(y - o.at.1))).map(|o| o.what)
    }

    /// One picture on. True: something gave way under the finger.
    pub fn step(&mut self, plan: &Plan, dt: f32, now: f64, still: bool) -> bool {
        self.stirred = false;
        self.open.step(dt, &OPENS, 0.0008);
        self.lift.step(dt, &TAKEN, 0.004);
        self.seen.step(dt, if self.seen.target > 0.0 { &COMES } else { &GOES }, 0.004);
        if self.lift.value == 0.0 && self.held.is_none() {
            self.lifted = None;
        }
        for n in 0..self.free.len() {
            let (to, m) = (self.freedom(n), &mut self.free[n]);
            if m.target != to {
                if still { m.set(to) } else { m.aim(to) }
            }
            m.step(dt, &FREE, 0.01);
        }
        if let Some(p) = &mut self.pulled {
            p.behind.step(dt, p.how, 0.02);
            self.shows_pulled(plan);
        }
        for i in &mut self.items {
            i.at.iter_mut().for_each(|m| m.step_evenly(dt, &GIVES_WAY, crate::liquid::PACE));
            i.wide.step(dt, &WIDENS, 0.002);
            if let Some(end) = i.end {
                i.at[0].set(end - i.wide.value * plan.pitch());
                i.end = i.end.filter(|_| i.wide.moving() || self.pulled.is_some());
            }
            if i.waits > 0.0 {
                i.waits -= dt;
                if i.waits <= 0.0 {
                    i.there.aim(1.0);
                }
            }
            i.there.step(dt, if i.there.target > 0.0 { &GROWS } else { &SHRINKS }, 0.003);
            if still {
                let to = i.there.target;
                i.there.set(to);
                i.at.iter_mut().chain([&mut i.wide]).for_each(|m| { let to = m.target; m.set(to) });
            }
        }
        let was = self.items.len();
        self.items.retain(|i| i.there.target > 0.0 || i.waits > 0.0 || i.there.value > 0.0);
        self.stirred |= self.items.len() != was;
        let waits = self.held.as_ref().is_some_and(|h| !h.gave && now - h.since >= RESTS);
        waits && self.gives_way(plan)
    }
    /// A finger rests over a place: when that gives way.
    pub fn due(&self) -> Option<f64> {
        self.held.as_ref().filter(|h| !h.gave).map(|h| h.since + RESTS)
    }
}
