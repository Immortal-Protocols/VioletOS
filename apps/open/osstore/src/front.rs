//! The store's first page (956 and 980 of the canvas, companion/mac/taste/os-store/v26). The owner, 28 December: "in the New section add not just the four but let's add all that we have there, and then at the bottom also add the different
//! categories and search bar like we have on the App Store"; "I don't like the large text for the categories"; "another idea would be: bottom large Time Machine button and next to it a categories button … and then when you click back or
//! select it goes back to the Time Machine button"; and of the grey bar that was made of that, with its words cut at the side: "the categories icon … should also be black, and then we need a better solution for the different categories".
//!
//! So it is phones and nothing else, two across, the newest first, as many as there are, no word over them; and over their soft edge at the foot two black keys: Time Machine's, and a round one out of which the kinds rise (violet's
//! shop/foot.rs), all that have something in them, with the search and the way back. The finger that pressed the key can go on to one of them and let go. A kind that is chosen comes from the side, as a page beside this one (a finger
//! pushes it as well), the black sinks into its key again, and its sign is drawn there. The search is the same black (shop/find.rs): the page stays, and what does not fit goes (shop/sift.rs).
use crate::app::{App, El, Hit, Own, Page};
use crate::data::{Index, Item, CATEGORIES};
use crate::wall;
use std::time::Instant;
use violet::{
    device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP},
    faceplate::{self as fp, edges, scroll::Scroller, spring::{spring, Motion}, studio as st, tokens::{gesture, Spring}, touch::Pressed, Typography, SCALE},
    keyboard::Key,
    shop::{
        bar,
        find::{Find, SAYS_NONE},
        foot::{self, Foot, Part},
        page,
        parts::{self as p, W, X},
        sift::{self, Sift},
        strip::Strip,
        turn,
    },
    Canvas, Fonts, Rect,
};

/// One of the pages side by side.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    All,
    Of(usize),
    /// Whole systems.
    Systems,
}
impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::All => "All",
            Kind::Of(n) => CATEGORIES[n].0,
            Kind::Systems => "Systems",
        }
    }
    /// The drawn sign that stands before it, and on the round key while it is chosen.
    pub fn sign(self) -> &'static str {
        match self {
            Kind::All => foot::ALL,
            Kind::Of(n) => CATEGORIES[n].1,
            Kind::Systems => "system",
        }
    }
}

/// How the black of the foot goes, up and down again: the two keys run into one, it rises over the round one, and a moment later at the other end, where it is the first to sink.
const JOINS: [Spring; 2] = [spring(0.24, 1.0), spring(0.50, 1.0)];
const RIGHT: [Spring; 2] = [spring(0.36, 1.0), spring(0.44, 1.0)];
const LEFT: [Spring; 2] = [spring(0.50, 1.0), spring(0.34, 1.0)];
/// The white shape goes to the row under a finger, and to the one that is chosen; the field comes.
const LIT: [Spring; 2] = [spring(0.20, 1.0), spring(0.30, 1.0)];
const FIELD: Spring = spring(0.40, 1.0);
/// A chosen kind's sign begins to be drawn so many seconds later: when the black over it is a key again.
const SIGNED: f64 = 0.24;
/// The head of the page is gone once it is so far up; what was found begins where the round keys stood.
const LOW: f32 = st::HEAD_END;
const FOUND: f32 = st::HEAD_TOP;
/// So far under the bar's upper edge nothing of a page is seen.
const HIDES: f32 = 16.0;
/// A finger pushes a page to the side if it goes so much more across than along, from no nearer to the glass's edge than this.
const ACROSS: f32 = 1.6;
const SIDE: f32 = 24.0;

/// What a finger that is down took hold of.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Hold {
    /// The cross or the field of the search, or Time Machine's key (None).
    Key(Option<Part>),
    /// The rows of the foot: whether it came down on the round key, and they rose for it.
    Rows(bool),
    /// The page, sideways.
    Side,
    /// The page as any page (app.rs): it may still be pushed sideways.
    Page,
}

/// Which page is drawn on one of two canvases: which, how far down, with its head, and as of when.
type Drawn = (usize, i32, bool, u32, bool);

pub struct Front {
    /// The kinds that have something in them, a page each, side by side.
    pub kinds: Vec<Kind>,
    pub strip: Strip,
    /// Their signs and words, as they stand at the foot.
    rows: Vec<(&'static str, &'static str)>,
    pub find: Find,
    /// What was found stands there, or did in the last picture.
    finds: bool,
    pub sift: Sift<Hit, Own>,
    /// How the looks stand on it (wall.rs); and that is another since somebody asked (`App::another_front`).
    way: wall::Front,
    pub(super) other: bool,
    /// The foot is one, or will be, with the kinds in it or the search.
    pub whole: bool,
    joins: Motion,
    right: Motion,
    left: Motion,
    /// The row the white shape lies on, and the one under a finger that has moved (the search is the last; None: it is over all of them).
    lit: Motion,
    aim: Option<Option<usize>>,
    /// Since when the sign on the round key is another.
    signed: Option<Instant>,
    /// The field of the search; the head gone for what was found.
    field: Motion,
    away: Motion,
    hold: Option<Hold>,
    at: (f32, f32),
    trail: fp::spring::Tracker,
    drawn: [Option<Drawn>; 2],
    /// The page as it was laid out for the movement that goes on: nothing is laid out anew for every picture of it.
    laid: std::cell::RefCell<Option<(Page, Page)>>,
    /// It moved in the last picture: it is drawn once more as it stands.
    moved: bool,
    /// The rows of the glass (device px) this picture is another in than the last, where that is not all of them.
    part: Option<[i32; 2]>,
}
impl Front {
    pub fn new() -> Front {
        Front {
            kinds: vec![Kind::All],
            strip: Strip::new(1, 800.0).leaping(),
            rows: Vec::new(),
            find: Find::new(800.0),
            finds: false,
            sift: Sift::default(),
            way: wall::Front::worn(),
            other: false,
            whole: false,
            joins: Motion::at(0.0),
            right: Motion::at(0.0),
            left: Motion::at(0.0),
            lit: Motion::at(0.0),
            aim: None,
            signed: None,
            field: Motion::at(0.0),
            away: Motion::at(0.0),
            hold: None,
            at: (0.0, 0.0),
            trail: Default::default(),
            drawn: [None; 2],
            laid: Default::default(),
            moved: false,
            part: None,
        }
    }
    pub fn kind(&self) -> Kind {
        self.kinds[self.strip.goal().min(self.kinds.len() - 1)]
    }
    /// The list of the page in front.
    pub fn list(&mut self) -> &mut Scroller {
        if self.find.finding() { &mut self.find.list } else { self.strip.list() }
    }
    pub fn list_ref(&self) -> &Scroller {
        if self.find.finding() { &self.find.list } else { self.strip.list_ref() }
    }
    /// Its keyboard is up: what is typed is the search's.
    pub fn typing(&self) -> bool {
        self.find.open && self.find.up
    }
    fn top(&self) -> f32 {
        bar::top(&self.find.keyboard, self.find.open)
    }
    /// Two pages are to be seen beside each other.
    pub fn beside(&self) -> bool {
        self.strip.pair().2 != 0.0
    }
    /// Something on the page is another: it is laid out again.
    pub fn laid_anew(&mut self) {
        self.laid.take();
    }
    /// What was drawn of them is not there any more.
    pub fn spoilt(&mut self) {
        self.drawn = [None; 2];
        self.laid.take();
    }
    /// All that goes somewhere, and where that is.
    fn ends(&mut self) -> [(&mut Motion, f32); 6] {
        let (open, finding) = (self.find.open, self.find.finding());
        let rows = on(self.whole && !open);
        let lit = self.aim.flatten().unwrap_or(self.strip.goal()) as f32;
        [(&mut self.joins, on(self.whole)), (&mut self.right, rows), (&mut self.left, rows), (&mut self.lit, lit), (&mut self.field, on(open)), (&mut self.away, on(finding))]
    }
    /// The black of the foot, and what lies in it.
    fn foot_moves(&self) -> bool {
        [&self.joins, &self.right, &self.left, &self.lit].iter().any(|m| m.moving())
    }
    fn page_moves(&self) -> bool {
        self.away.moving() || self.strip.moving() || self.strip.held() || self.sift.moving()
    }
    fn moves(&self) -> bool {
        self.foot_moves() || self.page_moves() || self.field.moving() || self.find.keyboard.moving()
    }
    pub fn moving(&self) -> bool {
        self.moved || self.moves()
    }
    /// The rows of the glass (device px) that are others than in the last picture, where what moves is all in some of them: over a keyboard that stands, or at the foot.
    pub fn part(&self) -> Option<[i32; 2]> {
        self.part
    }
    /// That, worked out before it goes on.
    fn parts(&self) -> Option<[i32; 2]> {
        let list = self.list_ref();
        if self.find.open && self.find.keys_rest() {
            (!self.foot_moves() && !self.field.moving() && !self.strip.moving() && !self.strip.held()).then_some([0, violet::keyboard::TOP])
        } else if self.foot_moves() && !self.page_moves() && !self.field.moving() && !self.find.keyboard.moving() && !list.moving() && !list.tracking() {
            Some([fp::px(bar::TOP - foot::ROW * self.rows.len() as f32) - 1, violet::H as i32])
        } else {
            None
        }
    }
    /// It stands there as it does when the store is opened, at once: all looks from the top, the search over, and Time Machine's key at the foot.
    pub fn begins(&mut self) {
        self.find.over();
        (self.finds, self.whole) = (false, false);
        self.strip.put(0);
        self.strip.lists.iter_mut().for_each(|l| l.set(0.0));
        self.signed = None;
        self.settle();
    }
    /// The finger on the rows is somebody else's now: they stand there, and none of them is meant.
    pub fn lifted(&mut self) {
        if matches!(self.hold, Some(Hold::Rows(_))) {
            (self.hold, self.aim) = (None, None);
        }
    }
    /// Everything is where it is going, at once.
    pub fn settle(&mut self) {
        self.hold = None;
        self.strip.put(self.strip.goal());
        self.sift.stands();
        self.aim = None;
        self.ends().into_iter().for_each(|(m, to)| m.set(to));
        self.spoilt();
    }
}

/// The page without what stands at its head, and that.
fn parted(mut page: Page) -> (Page, Page) {
    let rest = page.put.split_off(page.put.iter().take_while(|q| matches!(q.el, El::Disc(_) | El::Title(_))).count());
    let head = Page { put: std::mem::replace(&mut page.put, rest), bare: true, ..Page::new(800.0, false) };
    (Page { bare: true, ..page }, head)
}
fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn on(b: bool) -> f32 {
    if b { 1.0 } else { 0.0 }
}

impl App {
    // ------------------------------------------------------------ what stands there

    /// What this phone may see of that kind, the newest first.
    pub fn of_kind(&self, kind: Kind) -> Vec<&Item> {
        let mut all: Vec<&Item> = self.index.items.iter().filter(|i| i.checked || i.by.eq_ignore_ascii_case(&self.me)).collect();
        all.retain(|i| match kind {
            Kind::All => true,
            Kind::Of(n) => !i.system && i.category == CATEGORIES[n].0,
            Kind::Systems => i.system,
        });
        all.sort_by_key(|i| std::cmp::Reverse(i.date));
        all
    }
    /// The kinds that have something in them; the one that is chosen stays chosen as long as it is one of them.
    pub(super) fn stock(&mut self) {
        // (the page is built another way from now on: it begins at its top)
        if std::mem::replace(&mut self.front.way, wall::Front::worn()) != self.front.way {
            self.front.begins();
            self.front.other = true;
        }
        let kinds: Vec<Kind> = [Kind::All].into_iter().chain((0..CATEGORIES.len()).map(Kind::Of)).chain([Kind::Systems]).filter(|k| *k == Kind::All || !self.of_kind(*k).is_empty()).collect();
        let front = &mut self.front;
        if kinds == front.kinds && !front.rows.is_empty() {
            return;
        }
        let (was, at) = (front.kind(), front.strip.list_ref().offset());
        front.rows = kinds.iter().map(|k| (k.sign(), k.name())).collect();
        if kinds != front.kinds {
            front.strip = Strip::new(kinds.len(), 800.0).leaping();
            if let Some(n) = kinds.iter().position(|k| *k == was) {
                front.strip.put(n);
                front.strip.list().resize(800.0, f32::MAX);
                front.strip.list().set(at);
            }
            front.kinds = kinds;
            front.spoilt();
        }
        front.lit.set(front.strip.goal() as f32);
    }

    /// The first page as it is, or what was found.
    pub(super) fn first_page(&self, f: &Typography) -> Page {
        if self.front.find.finding() { self.found(f) } else { self.shelf(f, self.front.strip.goal()) }
    }
    /// What stands at its head, and goes with it.
    fn head(&self, page: &mut Page) {
        page.at(X, p::DISC_Y, 44.0, 44.0, El::Disc("ranks"), Some(Hit::Board));
        page.at(304.0, p::DISC_Y, 44.0, 44.0, El::Disc("plus"), Some(Hit::Plus));
        page.at(X, p::NAME_Y, W, 22.0, El::Title("OS Store".into()), None);
        page.height = p::DISC_Y + 44.0;
    }
    /// The `n`th of the pages side by side.
    fn shelf(&self, f: &Typography, n: usize) -> Page {
        let kind = self.front.kinds.get(n).copied().unwrap_or(Kind::All);
        let mut page = App::goes(false);
        self.head(&mut page);
        if kind == Kind::All {
            self.news(&mut page, f);
        }
        let all = self.wall(kind);
        if all.iter().all(|part| part.items.is_empty()) {
            page.middle(f, 64.0, if self.loading { "The store is on its way" } else if self.error.is_empty() { "Nothing is in the store yet" } else { &self.error });
            if !self.loading {
                page.key(24.0, "Try again", "turn", false, Some(Hit::Retry));
            }
        } else {
            // (whole phones, two in a row: one sees at once what each of them changes. As names they were a page of grey boxes, and the owner, 26
            // December: "so the OS Store is not as empty")
            self.hangs(&mut page, f, &all, st::BELOW - st::HEAD_END);
            // (only what comes with the phone, or was made on the Mac: the store's own list is not there)
            if kind == Kind::All && !self.index.items.iter().any(Item::public) {
                if self.loading {
                    page.say(16.0, "Loading more");
                } else if !self.error.is_empty() {
                    page.text(f, 16.0, &self.error);
                    page.key(16.0, "Try again", "turn", false, Some(Hit::Retry));
                }
            }
        }
        // (the last of it comes to stand clear of what stands at the foot)
        page.height += 800.0 - bar::TOP + bar::CLEAR;
        page
    }
    /// What was found: the same phones in the same order, but for those that do not fit.
    fn found(&self, f: &Typography) -> Page {
        let find = &self.front.find;
        let mut page = Page::new(if find.up { violet::keyboard::TOP as f32 / SCALE } else { 800.0 }, false);
        page.height = FOUND;
        let all: Vec<&Item> = find.found.iter().filter_map(|repo| self.index.find(repo)).collect();
        let none = all.is_empty();
        self.hangs(&mut page, f, &[self.wall_of(all)], 0.0);
        if none {
            page.height = 220.0;
            page.middle(f, 0.0, &format!("Nobody has made “{}” yet.", find.said));
            page.violet(24.0, "Make it with Violet", Hit::Make);
        }
        page.height += 800.0 - bar::TOP + bar::CLEAR;
        page
    }
    /// What fits what is typed is looked for: what is on the page and fits goes to its new place, the rest goes, and what else fits comes.
    pub fn look_for(&mut self, f: &Typography) {
        let (is, stood) = (self.front.find.finding(), self.front.finds);
        let (goal, now) = (self.front.strip.goal(), violet::frame::time());
        let of = |app: &App, finds: bool| if finds { (app.found(f), app.front.find.list.shown()) } else { (app.shelf(f, goal), app.front.strip.list_ref().shown()) };
        let (was, off) = of(self, stood);
        let new = is && self.seek() || is != stood;
        self.front.finds = is;
        if new && (self.still || !self.stack.is_empty()) {
            self.front.sift.stands();
        } else if new {
            let (page, to) = of(self, is);
            let foot = self.front.top() + HIDES;
            // (the head goes by itself: it is the same on both)
            self.front.sift.turns(parted(was).0, off, &parted(page).0, to, foot, now);
        }
        self.fit(f);
    }
    /// True: something else fits than before.
    pub(super) fn seek(&mut self) -> bool {
        let said = self.front.find.typed.trim().to_string();
        let mut hits = Index::search(self.of_kind(Kind::All), &said);
        if hits.is_empty() && said.chars().count() < SAYS_NONE {
            // (nobody is told after a letter that there is nothing: what stood there stays)
            hits = self.of_kind(self.front.kind());
        }
        let found = hits.into_iter().map(|i| i.repo.clone()).collect();
        self.front.find.said = said;
        self.front.find.finds(found)
    }

    // ------------------------------------------------------------ what a touch does

    /// The kinds rise out of the round key, or sink into it.
    pub(super) fn grows(&mut self, whole: bool) {
        let front = &mut self.front;
        if whole && !front.right.moving() && front.right.value <= 0.0 {
            front.lit.set(front.strip.goal() as f32);
        }
        (front.whole, front.aim) = (whole, None);
    }
    /// The search opens in the lowest row, or ends: then there are two keys again.
    pub(super) fn searches(&mut self, f: &Typography, open: bool) {
        self.grows(open);
        if open {
            let at = self.front.strip.list_ref().offset().max(0.0);
            self.front.strip.list().set(at);
            self.front.strip.put(self.front.strip.goal());
        }
        self.front.find.opens(open);
        self.look_for(f);
    }
    /// The `n`th kind: its page comes, and the black has done what it rose for.
    pub(super) fn turns_to(&mut self, f: &Typography, n: usize) {
        let was = self.front.strip.goal();
        self.front.strip.go(n);
        self.grows(false);
        self.turned(f, was);
    }
    fn turned(&mut self, f: &Typography, was: usize) {
        if self.front.strip.goal() != was {
            self.front.signed = Some(violet::frame::time());
        }
        if self.still {
            self.front.strip.put(self.front.strip.goal());
        }
        self.fit(f);
    }
    /// The page is pushed up or down: what stands at the foot makes room.
    fn scrolls(&mut self, f: &Typography) {
        if self.front.typing() {
            self.front.find.keys(false);
            self.fit(f);
        } else if self.front.whole && !self.front.find.open {
            self.grows(false);
        }
    }
    pub fn typed_key(&mut self, f: &Typography, key: Key) {
        if key == Key::Go {
            // (what was found has the whole glass)
            self.front.find.keys(false);
            return self.fit(f);
        }
        self.front.find.press(key);
        self.look_for(f);
    }

    /// The foot as it stands now.
    fn foot(&self, front: bool) -> Foot<'_> {
        let s = &self.front;
        let of = |h: Hit| if front { self.press.of(&h) } else { Pressed::default() };
        let part = |m: &Motion| m.value.clamp(0.0, 1.0);
        Foot {
            y: s.top(),
            rows: &s.rows,
            joins: part(&s.joins),
            right: part(&s.right),
            left: part(&s.left),
            lit: s.lit.value.clamp(0.0, s.rows.len() as f32),
            open: part(&s.field),
            typed: s.find.shows(),
            leaves: !s.find.open && !s.find.shows().is_empty(),
            sign: s.kind().sign(),
            drawn: self.sign_drawn(),
            still: self.still,
            time: of(Hit::Time),
            cross: of(Hit::Clear),
        }
    }
    /// For how long the sign on the round key has been drawn (seconds): with the page, or since another kind was chosen.
    fn sign_drawn(&self) -> f64 {
        self.front.signed.map_or(self.t(), |at| violet::frame::time().saturating_duration_since(at).as_secs_f64() - SIGNED)
    }
    /// What of the foot is at (x, y), as it is or will be. None: the page is; Some(None): Time Machine's key.
    fn at_foot(&self, x: f32, y: f32) -> Option<Option<Part>> {
        if let Some(part) = self.foot(false).at([x, y], self.front.whole, self.front.find.open) {
            return Some(Some(part));
        }
        (!self.front.whole && y >= bar::TOP && (X..X + foot::OTHER + foot::APART / 2.0).contains(&x)).then_some(None)
    }
    /// What a key of it does. None: Time Machine's.
    fn hit_of(part: Option<Part>) -> Option<Hit> {
        match part {
            None => Some(Hit::Time),
            Some(Part::Cross) => Some(Hit::Clear),
            _ => None,
        }
    }
    /// Where a key at the foot is.
    pub(super) fn foot_key(&self, hit: Hit) -> Option<[f32; 4]> {
        match hit {
            Hit::Time => Some([X, bar::TOP, foot::OTHER, bar::HIGH]),
            Hit::Clear => Some(self.foot(false).place(Part::Cross)),
            _ => None,
        }
    }

    /// A finger on the first page. Some: it is the foot's, the search's or it pushes the page to the side, and the rest of the page has nothing to do with it; what it asks to have done.
    pub(super) fn touch_front(&mut self, f: &Typography, kind: u16, x: f32, y: f32, t_us: u64) -> Option<Option<Hit>> {
        // the words of the search, and what is taken of them
        if self.front.find.open {
            let find = &mut self.front.find;
            if let Some(did) = find.field.touch(&mut find.typed, kind, x, y) {
                use violet::select::Did;
                self.cancel_touch();
                self.front.hold = None;
                match did {
                    Did::Caret(_) if !self.front.find.up => self.front.find.keys(true),
                    Did::Put { .. } => self.look_for(f),
                    _ => {}
                }
                self.fit(f);
                return Some(None);
            }
        }
        match kind {
            TOUCH_DOWN => {
                self.front.at = (x, y);
                self.front.trail.start(t_us, x, y);
                let Some(part) = self.at_foot(x, y) else {
                    self.front.hold = Some(Hold::Page);
                    return None;
                };
                self.quiet = true;
                if let Some(Part::Key | Part::Row(_) | Part::Search | Part::Back) = part {
                    // (they rise as the finger comes down: it can go on to one of them)
                    let came = part == Some(Part::Key);
                    if came {
                        self.grows(true);
                    } else if let Some(Part::Row(n)) = part {
                        self.front.aim = Some(Some(n));
                    }
                    self.front.hold = Some(Hold::Rows(came));
                    return Some(None);
                }
                self.front.hold = Some(Hold::Key(part));
                if let Some(hit) = Self::hit_of(part) {
                    self.pressed = Some(hit);
                    self.press.down(hit);
                }
                Some(None)
            }
            TOUCH_MOVE => {
                let (dx, dy) = (x - self.front.at.0, y - self.front.at.1);
                self.front.trail.add(t_us, x, y);
                match self.front.hold? {
                    Hold::Rows(_) => {
                        if self.front.aim.is_some() || dx.hypot(dy) > gesture::SLOP {
                            let aim = self.foot(false).row_at(y);
                            if self.front.aim != Some(aim) {
                                if aim.is_some() && self.front.aim.is_some() {
                                    fp::feel::haptic("tick");
                                }
                                self.front.aim = Some(aim);
                            }
                        }
                    }
                    Hold::Key(part) => {
                        self.quiet = true;
                        // near its key the finger presses it; farther off nothing will happen, until it comes back
                        if let Some(hit) = Self::hit_of(part) {
                            let (is, was) = (self.foot_key(hit).is_some_and(|at| page::on_key(at, x, y)), self.pressed.is_some());
                            if is && !was {
                                self.pressed = Some(hit);
                                self.press.back();
                            } else if !is && was {
                                self.pressed = None;
                                self.press.leave();
                            }
                        }
                    }
                    Hold::Side => self.front.strip.pull(dx),
                    Hold::Page => {
                        let may = !self.front.find.open && self.front.kinds.len() > 1 && (SIDE..360.0 - SIDE).contains(&self.front.at.0) && !self.front.list_ref().tracking();
                        if !may || dx.hypot(dy) <= gesture::SLOP || dx.abs() <= dy.abs() * ACROSS {
                            return None;
                        }
                        // (one to one from here on, what it took to know that taken out)
                        self.cancel_touch();
                        self.front.hold = Some(Hold::Side);
                        self.front.at.0 += dx.signum() * gesture::SLOP;
                        self.grows(false);
                        self.front.strip.grab();
                        self.front.strip.pull(x - self.front.at.0);
                    }
                }
                Some(None)
            }
            TOUCH_UP => {
                self.front.trail.add(t_us, x, y);
                let hold = self.front.hold.take()?;
                match hold {
                    Hold::Page => return None,
                    Hold::Rows(came) => return Some(self.picks(came, x)),
                    Hold::Side => {
                        let (speed, was) = (self.front.trail.velocity().0, self.front.strip.goal());
                        if self.front.strip.let_go(speed) {
                            fp::feel::haptic("tick");
                        }
                        self.turned(f, was);
                    }
                    Hold::Key(part) => {
                        self.press.up();
                        let pressed = self.pressed.take();
                        if let (Some(hit), Some(at)) = (pressed, pressed.and_then(|h| self.foot_key(h))) {
                            fp::leads::touched(at, bar::HIGH / 2.0);
                            return Some(Some(hit));
                        }
                        if part == Some(Part::Field) && self.at_foot(x, y) == Some(part) && !self.front.find.up {
                            self.front.find.keys(true);
                            self.fit(f);
                        }
                    }
                }
                Some(None)
            }
            _ => None,
        }
    }
    /// A finger lifts off the rows, at x: what it asks for. `came`: it came down on the round key.
    fn picks(&mut self, came: bool, x: f32) -> Option<Hit> {
        let (aim, search, back) = (self.front.aim.take(), self.front.rows.len(), x >= X + W - bar::HIGH);
        match aim {
            // (it never left its place: on the key, and the kinds stand there now; or on the lowest row)
            None if came => None,
            None => Some(if back { Hit::Fold } else { Hit::Search }),
            Some(None) => Some(Hit::Fold),
            Some(Some(n)) if n < search => Some(Hit::Of(n as u8)),
            // (back over the key it rose from: as if it had not gone anywhere)
            _ if came && back => None,
            _ => Some(if back { Hit::Fold } else { Hit::Search }),
        }
    }
    /// The page was touched as any page (app.rs): it may be on its way up or down now.
    pub(super) fn touched_front(&mut self, f: &Typography, kind: u16, tapped: bool) {
        if self.front.hold == Some(Hold::Page) && self.front.list_ref().tracking() && kind == TOUCH_MOVE {
            self.scrolls(f);
        }
        // (a tap beside the phones: the keyboard goes, or the bar)
        if kind == TOUCH_UP && tapped && !self.front.list_ref().moving() {
            self.scrolls(f);
        }
    }

    // ------------------------------------------------------------ a frame

    /// One picture further. True: it is another than the last.
    pub fn goes_on(&mut self, f: &Typography, now: Instant) -> bool {
        let still = self.still;
        let s = &mut self.front;
        let mut leapt = false;
        for (m, to) in s.ends() {
            if still {
                leapt |= m.value != to;
                m.set(to);
            } else {
                m.aim_at(to, now);
            }
        }
        s.moved |= leapt;
        if !s.moving() {
            return false;
        }
        s.part = s.parts().filter(|_| !still);
        // (each by as much of a point as it carries: it begins to brake where the last of them are left)
        let (down, high) = (usize::from(!s.whole || s.find.open), 30.0 / (foot::ROW * s.rows.len().max(1) as f32));
        s.joins.advance_evenly(now, &JOINS[usize::from(!s.whole)], 30.0 / bar::HIGH);
        s.right.advance_evenly(now, &RIGHT[down], high);
        s.left.advance_evenly(now, &LEFT[down], high);
        s.lit.advance_evenly(now, &LIT[usize::from(s.aim.is_none())], 30.0 / foot::ROW);
        s.field.advance_evenly(now, &FIELD, 30.0 / bar::HIGH);
        s.away.advance_evenly(now, &sift::GOES, 30.0 / LOW);
        s.strip.advance(now);
        s.sift.step(now);
        let stood = s.find.step(now);
        s.moved = s.moves();
        if stood {
            self.fit(f);
        }
        true
    }

    // ------------------------------------------------------------ drawing

    /// How high its head stands: with the page, or out of sight for what was found.
    fn head_up(&self) -> f32 {
        mix(self.front.strip.down().clamp(-LOW, LOW), LOW, self.front.away.value.clamp(0.0, 1.0))
    }
    fn edge(&self, off: f32) -> edges::Page {
        let top = self.front.top();
        // (where something was found the head goes out of sight under the time as it would with a page)
        let away = self.front.away.value.clamp(0.0, 1.0);
        edges::Page::new().head(edges::TIME, off.max(4.0 * LOW * away * (1.0 - away))).foot_to(top, top + self.deep(), f32::MAX)
    }

    /// The first page, with its head, its soft edges and what stands at its foot. (Of two beside each other the one that is chosen: `draw_beside`.)
    pub(super) fn draw_front(&self, cv: &mut Canvas, f: &Typography, fonts: &Fonts, front: bool) {
        let kept = self.front.laid.take().filter(|_| self.front.sift.moving());
        let ((page, head), off) = (kept.unwrap_or_else(|| parted(self.first_page(f))), self.front.list_ref().shown());
        let edge = self.edge(off);
        let part = cv.clip() != cv.bounds();
        let soft = part.then(|| edge.under(cv));
        // (what is behind the bar and the keyboard is not drawn)
        let clip = cv.clip();
        cv.set_clip(clip.intersect(Rect::new(0, 0, violet::W as i32, fp::px(self.front.top() + self.deep()))));
        self.with_pen(f, front, |pen| if front { pen.sifted(cv, &page, off, Hit::Back, &self.front.sift) } else { pen.page(cv, &page, off, Hit::Back, (&[], 0.0)) });
        cv.set_clip(clip);
        let head = if self.front.sift.moving() {
            self.front.laid.replace(Some((page, Page::new(800.0, false))));
            None
        } else {
            Some(head)
        };
        self.draw_head(cv, f, head.filter(|h| !h.put.is_empty()), front);
        match soft {
            Some(soft) => soft.lay(cv),
            None => self.edge(off).over(cv),
        }
        self.draw_foot(cv, f, fonts, front);
    }
    fn draw_head(&self, cv: &mut Canvas, f: &Typography, head: Option<Page>, front: bool) {
        let up = self.head_up();
        if up >= LOW {
            return;
        }
        // (what was found has none: it is still to be seen for a moment)
        let head = head.unwrap_or_else(|| {
            let mut page = Page::new(800.0, false);
            self.head(&mut page);
            page
        });
        self.with_pen(f, front, |pen| pen.over(cv, &head, up));
    }
    fn deep(&self) -> f32 {
        bar::deep(&self.front.find.keyboard, self.front.find.open)
    }
    fn draw_foot(&self, cv: &mut Canvas, f: &Typography, fonts: &Fonts, front: bool) {
        let (s, top) = (&self.front, self.front.top());
        let keys = s.find.keyboard.in_view() && (s.find.open || s.find.keyboard.moving());
        // (under a keyboard nothing is to be seen)
        cv.fill(Rect::new(0, fp::px(top + self.deep()), violet::W as i32, if keys { fp::px(s.find.keyboard.top()) + 80 } else { violet::H as i32 }).intersect(cv.clip()), st::GROUND);
        // (its caret comes with the field)
        s.find.field.awake(s.find.up && s.field.value > 0.5);
        self.foot(front).draw(cv, f, &|cv, ink, there| self.machine(cv, f, [X, top, foot::OTHER], self.t(), ink, there), s.find.open.then_some(&s.find.field));
        if keys && cv.clip().y1 <= fp::px(s.find.keyboard.top()) {
            // (only what is over it is drawn, and the letter over a pressed key reaches up there)
            s.find.keyboard.draw_letter(cv, false);
        } else if keys {
            s.find.keyboard.draw_grey(cv, fonts);
        }
    }

    /// Which of two canvases a page is drawn on.
    fn place(left: usize, right: Option<usize>, n: usize) -> usize {
        match right {
            // (two that are not beside each other may both be even)
            Some(right) if left % 2 == right % 2 => usize::from(n == right),
            _ => n % 2,
        }
    }
    fn have(&mut self, f: &Typography, sheet: &mut Canvas, n: usize, at: usize, head: bool, asof: u32) {
        let off = self.front.strip.lists[n].shown();
        let what = Some((n, fp::px(off), head, asof, fp::look::exchanged()));
        if self.front.drawn[at] == what {
            return;
        }
        self.front.drawn[at] = what;
        sheet.reset_clip();
        sheet.in_the_dark(fp::look::exchanged());
        let (page, own) = parted(self.shelf(f, n));
        self.with_pen(f, false, |pen| {
            pen.page(sheet, &page, off, Hit::Back, (&[], 0.0));
            if head {
                pen.over(sheet, &own, off);
            }
        });
    }
    /// Two pages beside each other, on their way: each is drawn once, and what stands over them again in every picture.
    pub fn draw_beside(&mut self, cv: &mut Canvas, f: &Typography, fonts: &Fonts, sheets: [&mut Canvas; 2], asof: u32) {
        let (left, right, x) = self.front.strip.pair();
        let gone = |app: &App, n: usize| app.front.strip.lists[n].shown() >= LOW;
        // (where one of them has no head to be seen, that of the other is its own and goes with it)
        let own = right.is_some_and(|r| gone(self, left) != gone(self, r));
        let [a, b] = sheets;
        for n in [Some(left), right].into_iter().flatten() {
            let (at, head) = (Self::place(left, right, n), own && !gone(self, n));
            self.have(f, if at == 0 { &mut *a } else { &mut *b }, n, at, head, asof);
        }
        let of = |n: usize| if Self::place(left, right, n) == 0 { &*a } else { &*b };
        cv.reset_clip();
        cv.in_the_dark(fp::look::exchanged());
        turn::beside(cv, Some(of(left)), right.map(of), (x * violet::W as f32).round() as i32, [0, violet::H], st::GROUND);
        if !own {
            self.draw_head(cv, f, None, true);
        }
        self.edge(self.front.strip.down()).over(cv);
        self.draw_foot(cv, f, fonts, true);
    }
    /// The pictures of what may come next, those one would see first before the others: of the pages beside this one, of the other kinds, and of all there is, for a letter brings any of them.
    pub fn soon(&self) -> Vec<String> {
        let here = self.front.strip.goal();
        let mut kinds: Vec<usize> = (0..self.front.kinds.len()).filter(|n| *n != here).collect();
        kinds.sort_by_key(|n| n.abs_diff(here));
        let first = kinds.into_iter().flat_map(|n| self.of_kind(self.front.kinds[n]).into_iter().take(4));
        let mut out: Vec<String> = Vec::new();
        for item in first.chain(self.of_kind(Kind::All)) {
            let pic = wall::picture(item);
            if !pic.is_empty() && !out.contains(&pic) {
                out.push(pic);
            }
        }
        out
    }
    /// All that says which pictures the first page needs.
    pub fn looks_at(&self) -> (usize, bool, bool, usize, String) {
        let s = &self.front;
        (s.strip.goal(), s.whole, s.find.finding(), s.find.found.len(), s.find.found.iter().take(6).cloned().collect::<Vec<_>>().join(" "))
    }
    /// While nothing moves: the page in front and the one a finger would push in are drawn, one a turn. True: there may be more of it.
    pub fn ready(&mut self, f: &Typography, sheets: [&mut Canvas; 2], asof: u32) -> bool {
        let n = self.front.kinds.len();
        if n < 2 || self.front.find.open || self.front.moving() {
            return false;
        }
        let here = self.front.strip.goal();
        let next = if here + 1 < n { here + 1 } else { here - 1 };
        let gone = |app: &App, n: usize| app.front.strip.lists[n].shown() >= LOW;
        let own = gone(self, here) != gone(self, next);
        let [a, b] = sheets;
        for n in [here, next] {
            let was = self.front.drawn;
            let head = own && !gone(self, n);
            self.have(f, if n % 2 == 0 { &mut *a } else { &mut *b }, n, n % 2, head, asof);
            if self.front.drawn != was {
                return true;
            }
        }
        false
    }

    /// Where the keys of the foot are drawn otherwise than at rest.
    pub(super) fn foot_rooms(&self) -> Vec<Rect> {
        [Hit::Time, Hit::Clear].into_iter().filter(|h| !self.press.of(h).rests()).filter_map(|h| self.foot_key(h)).map(page::room).collect()
    }
    /// Where the signs of the two keys are, while they draw themselves.
    pub(super) fn foot_signs(&self, f: &Typography) -> Vec<Rect> {
        if self.still || self.front.whole || self.front.foot_moves() {
            return Vec::new();
        }
        let [x, y] = Self::machine_sign(f, [X, bar::TOP, foot::OTHER]);
        let [kx, ky, w, h] = self.foot(false).place(Part::Key);
        let all = [(self.t(), [x, y]), (self.sign_drawn(), [kx + (w - crate::app::PAST) / 2.0, ky + (h - crate::app::PAST) / 2.0])];
        all.into_iter().filter(|(t, _)| *t < p::RESTS).map(|(_, [x, y])| st::rect(x - 3.0, y - 3.0, crate::app::PAST + 6.0, crate::app::PAST + 6.0)).collect()
    }
}


#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::app::{Ask, Scr};
    use crate::data::Installed;
    use crate::ships;
    use std::time::Duration;

    /// The store with what comes with the phone in it, as the loop runs its first page.
    pub(crate) struct Stage {
        pub app: App,
        pub f: Typography,
        pub fonts: Fonts,
        pub cv: Canvas,
        sheets: [Canvas; 2],
        t: Instant,
        us: u64,
        pub film: Option<(String, String, usize)>,
        /// Whether two pages were beside each other in the last picture.
        beside: bool,
        /// A letter was typed since then: all of it is drawn (main.rs).
        typed: bool,
        /// How many pixels the last picture was made of, and whether only what is over the keyboard was drawn.
        made: (usize, bool),
    }
    impl Stage {
        fn new(still: bool) -> Stage {
            Stage::wearing("all", still)
        }
        /// The same where the first page stands another way (wall.rs).
        pub fn wearing(front: &'static str, still: bool) -> Stage {
            fp::look::wear(fp::look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("iconTheme", "rough"), (crate::wall::KEY, front)]));
            fp::look::exchange(std::env::var_os("DARK").is_some());
            let (f, fonts) = (Typography::load(), Fonts::faceplate());
            let mut app = App::new(Index { github: true, ..Index::default() }, Installed::default());
            app.bring(ships::items());
            (app.now, app.loading, app.still) = (90_000_000, false, still);
            app.time.learn(&Installed::default(), 100, 100);
            for name in app.index.items.iter().map(|i| i.picture.clone()).collect::<Vec<_>>() {
                app.pics.insert(name.clone(), ships::picture(&name).unwrap());
            }
            for name in app.index.items.iter().map(wall::picture).chain([format!("home{}", ships::YOURS)]).collect::<Vec<_>>() {
                app.pics.insert(name.clone(), ships::picture(&name).unwrap());
            }
            app.since -= Duration::from_secs(9);
            app.fit(&f);
            let t = violet::frame::time();
            let canvas = || Canvas::new(violet::W, violet::H);
            let mut s = Stage { app, f, fonts, cv: canvas(), sheets: [canvas(), canvas()], t, us: 1_000_000, film: None, beside: false, typed: false, made: (0, false) };
            if front != "all" {
                // (as the store finds it when it is seen: it is on)
                s.app.worn(&s.f, 100);
            }
            s.go(2);
            s
        }
        pub fn go(&mut self, frames: usize) {
            for _ in 0..frames {
                self.t += Duration::from_micros(16_667);
                self.us += 16_667;
                violet::frame::stands_at(Some(self.t));
                if self.app.list_ref().moving() || self.app.list_ref().tracking() {
                    self.app.list().step(self.t);
                }
                self.app.goes_on(&self.f, self.t);
                self.app.flow(self.t);
                if let Some((field, text, keys)) = self.app.written() {
                    field.step_at(text, keys, self.t);
                }
                self.cv.reset_clip();
                self.beside = self.app.front.beside();
                if self.beside {
                    let [a, b] = &mut self.sheets;
                    self.app.draw_beside(&mut self.cv, &self.f, &self.fonts, [a, b], 0);
                    fp::home_indicator(&mut self.cv);
                } else {
                    let over = self.app.front.part().filter(|_| !std::mem::take(&mut self.typed));
                    if let Some([y0, y1]) = over {
                        self.cv.set_clip(Rect::new(0, y0, violet::W as i32, y1));
                    }
                    violet::shop::meter::since();
                    self.app.draw(&mut self.cv, &self.f, &self.fonts);
                    self.made = (violet::shop::meter::since(), over.is_some());
                    self.cv.reset_clip();
                }
                if let Some((dir, name, n)) = &mut self.film {
                    crate::shot(&self.cv, std::path::Path::new(dir), &format!("{name}-{n:03}"));
                    *n += 1;
                }
            }
        }
        pub fn touch(&mut self, kind: u16, x: f32, y: f32) -> Option<Ask> {
            self.app.touch(&self.f, kind, x, y, self.us)
        }
        pub fn tap(&mut self, x: f32, y: f32) -> Option<Ask> {
            self.touch(TOUCH_DOWN, x, y);
            self.go(4);
            self.touch(TOUCH_UP, x, y)
        }
        pub fn drag(&mut self, from: (f32, f32), to: (f32, f32), frames: usize) {
            self.touch(TOUCH_DOWN, from.0, from.1);
            for k in 1..=frames {
                let t = k as f32 / frames as f32;
                self.touch(TOUCH_MOVE, from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t);
                self.go(1);
            }
            self.touch(TOUCH_UP, to.0, to.1);
        }
    }
    impl Drop for Stage {
        fn drop(&mut self) {
            violet::frame::stands_at(None);
            fp::look::wear(fp::look::Settings::default());
        }
    }
    impl Stage {
        /// The first page at rest, drawn whole.
        pub fn whole(&self) -> Canvas {
            let mut cv = Canvas::new(violet::W, violet::H);
            self.app.draw(&mut cv, &self.f, &self.fonts);
            cv
        }
        pub fn names(&self) -> Vec<String> {
            self.app.page(&self.f, Scr::Main).put.into_iter().filter_map(|q| if let El::Phone { first, .. } = q.el { Some(first) } else { None }).collect()
        }
        fn word(&self) -> Option<String> {
            self.app.page(&self.f, Scr::Main).put.into_iter().find_map(|q| if let El::Part(name, _) | El::Sub(name) = q.el { Some(name) } else { None })
        }
        /// Where the middle of a kind's row is, once they stand there.
        pub fn row(&self, n: usize) -> f32 {
            self.app.foot(false).row(n as f32)
        }
        /// The last picture is what all of it would be, drawn at once.
        fn whole_as_drawn(&self, of: &str) {
            let whole = self.whole();
            let other: Vec<(usize, usize)> = (0..self.cv.px.len()).filter(|i| self.cv.px[*i] != whole.px[*i]).map(|i| (i % violet::W, i / violet::W)).collect();
            assert!(other.is_empty(), "a part is what all of it is: {of}: {} from {:?} to {:?}", other.len(), other[0], other[other.len() - 1]);
        }
        fn state(&self) -> (bool, bool, Kind, bool) {
            let s = &self.app.front;
            (s.whole, s.find.open, s.kind(), s.moving())
        }
        /// These rows of the glass are as in `was`.
        fn same(&self, was: &Canvas, rows: std::ops::Range<i32>) -> bool {
            rows.clone().all(|y| self.cv.px[y as usize * violet::W..(y as usize + 1) * violet::W] == was.px[y as usize * violet::W..(y as usize + 1) * violet::W])
        }
    }
    /// (28 December, the owner's phone: with a letter each picture of the movement took 20 to 38 ms, twice what there is.) What it is made of is held to what the phone can do, whatever is typed and taken back and in the middle of what: only what is
    /// over the keyboard is drawn, that is what all of it would be, and each picture is made of less than two and a half times the pixels there are to be seen. (All of the glass once is 1.15 million; it was four to seven million.)
    #[test]
    fn a_letter_is_no_more_than_the_phone_can_do() {
        let _look = fp::look::hold_worn();
        for front in ["all", "wall", "parts"] {
            let mut s = Stage::wearing(front, false);
            s.tap(KEY, FOOT);
            s.go(60);
            s.tap(84.0, FOOT);
            s.go(60);
            let seen = violet::W * violet::keyboard::TOP as usize;
            let (mut most, mut all, mut frames) = (0, 0, 0);
            for (key, wait) in [(Key::Typed('e'), 40), (Key::Back, 40), (Key::Typed('e'), 3), (Key::Typed('s'), 3), (Key::Back, 5), (Key::Back, 40), (Key::Typed('w'), 6), (Key::Typed('i'), 40)] {
                s.app.typed_key(&s.f, key);
                s.typed = true;
                for _ in 0..wait {
                    let goes = s.app.front.sift.moving();
                    s.go(1);
                    s.whole_as_drawn(&format!("{key:?}"));
                    if goes && s.made.1 {
                        (most, all, frames) = (most.max(s.made.0), all + s.made.0, frames + 1);
                    }
                }
            }
            println!("clock: {front}: at the most {:.2}, in the middle {:.2} of what is seen, in {frames} pictures", most as f32 / seen as f32, all as f32 / frames as f32 / seen as f32);
            assert!(frames > 60 && most < seen * 5 / 2, "{front}: {:.2}", most as f32 / seen as f32);
        }
    }

    fn copy(cv: &Canvas) -> Canvas {
        let mut out = Canvas::new(violet::W, violet::H);
        out.copy_rows(cv, 0, violet::H as i32);
        out
    }

    /// (The owner, 28 December: "another idea would be: bottom large Time Machine button and next to it a categories button … and then when you click back or select it goes back"; and of the first of that: "the categories icon … should also be
    /// black, and then we need a better solution for the different categories, because the cut-off doesn't look nice".) The kinds rise out of the black key, all of them with all of their words, and nothing else on the glass moves for that. A kind
    /// that is chosen comes from the side and they have sunk into the key; so have they by the way back, by a finger that pushes the page and by one beside the phones.
    #[test]
    fn the_kinds_rise_out_of_a_black_key() {
        let _look = fp::look::hold_worn();
        let mut s = Stage::new(false);
        let all: Vec<&str> = s.app.front.kinds.iter().map(|k| k.name()).collect();
        assert_eq!(all, ["All", "Looks", "Animations", "Gestures"], "only those that have something in them");
        assert_eq!((s.names().len(), s.word().as_deref()), (ships::items().len(), None));
        // (both keys are black, and both signs white)
        let white = |cv: &Canvas, x: std::ops::Range<i32>| (1484..1540).flat_map(|y| x.clone().map(move |x| (x, y))).filter(|(x, y)| cv.get(*x, *y) & 0xFF > 0xE0).count();
        let first = copy(&s.cv);
        assert_eq!([first.get(60, 1512), first.get(600, 1512)].map(|c| c & 0xFF_FFFF), [0, 0]);
        assert!(white(&first, 600..664) > 500, "a sign one sees: {}", white(&first, 600..664));
        for way in 0..5 {
            if way == 4 {
                // (the finger that came down on the key goes on to one, and lets go)
                s.touch(TOUCH_DOWN, KEY, FOOT);
                s.go(12);
                (1..=10).for_each(|k| { s.touch(TOUCH_MOVE, KEY, FOOT - 10.0 * k as f32); s.go(1) });
                s.go(30);
                assert_eq!((s.app.front.aim, s.app.front.lit.value.round()), (Some(Some(2)), 2.0));
                s.touch(TOUCH_UP, KEY, FOOT - 100.0);
                s.go(100);
                assert_eq!(s.state(), (false, false, Kind::Of(1), false));
                continue;
            }
            assert_eq!(s.tap(KEY, FOOT), None);
            let mut high = 724.0;
            for k in 0..60 {
                s.go(1);
                let now = s.app.foot(true).highest();
                assert!(now <= high, "evenly, and never back: {high} {now}");
                high = now;
                assert!(s.same(&first, 0..fp::px(high) - 1), "the page stays where it is");
                s.whole_as_drawn(&format!("up {k}"));
            }
            assert_eq!((high, s.state()), (724.0 - 4.0 * 52.0, (true, false, Kind::All, false)));
            match way {
                0 => drop(s.tap(KEY, FOOT)),
                1 => s.drag((200.0, 400.0), (200.0, 340.0), 6),
                2 => drop(s.tap(180.0, 124.0)),
                _ => drop(s.tap(120.0, s.row(1))),
            }
            for k in 0..100 {
                s.go(1);
                if !s.beside && way != 1 {
                    s.whole_as_drawn(&format!("down {k}"));
                }
            }
            assert_eq!(s.state(), (false, false, if way == 3 { Kind::Of(0) } else { Kind::All }, false), "{way}");
            s.app.list().set(0.0);
            s.app.fit(&s.f);
            s.typed = true;
            s.go(2);
            s.cv = s.whole();
            assert!(way == 3 || s.same(&first, 0..1600), "{way}: all of it as it was");
        }
        // only those are there, and the round key has its sign
        assert_eq!((s.word().as_deref(), s.names()), (None, ships::items().into_iter().filter(|i| i.category == "Animations").map(|i| i.name).collect::<Vec<_>>()));
        assert!((600..664).any(|x| (1484..1540).any(|y| (first.get(x, y) & 0xFF).abs_diff(s.cv.get(x, y) & 0xFF) > 0xC0)));
        // Time Machine is where it was
        assert_eq!(s.tap(120.0, FOOT), Some(Ask::Open(Scr::Time)));
    }

    /// Wherever it is on its way it can be turned round: from one picture to the next the black goes no further than a hand's movement would, its two ends never cross, and it ends where it was asked to.
    #[test]
    fn the_foot_can_be_turned_round_anywhere() {
        let _look = fp::look::hold_worn();
        let mut s = Stage::new(false);
        let first = copy(&s.cv);
        let of = |s: &Stage| { let f = s.app.foot(false); [f.joins * 64.0, f.right * 208.0, f.left * 208.0, f.lit * 52.0] };
        for n in [1usize, 2, 3, 4, 6, 9, 13, 20] {
            let mut was = of(&s);
            for (k, hit) in [Hit::Kinds, Hit::Fold, Hit::Kinds, Hit::Search, Hit::Clear, Hit::Kinds, Hit::Fold].into_iter().enumerate() {
                s.app.act(&s.f, hit);
                for _ in 0..if k == 6 { 110 } else { n } {
                    s.go(1);
                    let now = of(&s);
                    assert!(now.iter().zip(&was).all(|(a, b)| (a - b).abs() < 24.0), "{n} {hit:?}: {was:?} {now:?}");
                    was = now;
                }
            }
            assert!(s.state() == (false, false, Kind::All, false) && s.same(&first, 0..1600), "{n}");
        }
        // the finger on them is taken away (another application comes): they stand there, and none is chosen
        s.touch(TOUCH_DOWN, KEY, FOOT);
        s.go(10);
        s.touch(TOUCH_MOVE, KEY, FOOT - 100.0);
        s.go(10);
        s.app.cancel_touch();
        s.go(80);
        assert_eq!((s.state(), s.app.front.lit.value), ((true, false, Kind::All, false), 0.0));
    }

    /// What rises is no more than the phone can do: only the foot of the glass is drawn for it.
    #[test]
    fn what_rises_is_no_more_than_the_phone_can_do() {
        let _look = fp::look::hold_worn();
        let mut s = Stage::new(false);
        s.tap(KEY, FOOT);
        let mut most = 0;
        for _ in 0..40 {
            s.go(1);
            if s.app.front.foot_moves() {
                assert!(s.made.1);
                most = most.max(s.made.0);
            }
        }
        println!("clock: the foot rises: at the most {:.2} of the glass", most as f32 / (violet::W * violet::H) as f32);
        assert!(most > 0 && most < violet::W * violet::H * 5 / 4, "{most}");
    }

    /// Any kind comes as the page beside this one, whichever it is and wherever this one is scrolled to; and at the end the glass is that page as it stands.
    #[test]
    fn a_kind_comes_from_the_side_by_the_bar_and_by_a_finger() {
        let _look = fp::look::hold_worn();
        for (front, off) in [("all", 0.0f32), ("all", 60.0), ("all", 900.0), ("all", 9_000.0), ("wall", 900.0), ("parts", 900.0)] {
            let mut s = Stage::wearing(front, false);
            let max = s.app.page(&s.f, Scr::Main).max();
            s.app.list().set(off.min(max));
            s.go(2);
            for (n, x) in [(3usize, None), (1, None), (0, Some(200.0)), (1, Some(-200.0))] {
                match x {
                    None => {
                        s.tap(KEY, FOOT);
                        s.go(60);
                        s.tap(120.0, s.row(n));
                    }
                    Some(dx) => s.drag((180.0 - dx / 2.0, 400.0), (180.0 + dx / 2.0, 404.0), 10),
                }
                let mut beside = 0;
                let mut far = (s.app.front.strip.at() - n as f32).abs();
                for _ in 0..90 {
                    s.go(1);
                    beside += usize::from(s.beside);
                    let now = (s.app.front.strip.at() - n as f32).abs();
                    assert!(now <= far + 1e-4, "{off} {n}: never back: {far} {now}");
                    far = now;
                }
                assert!(beside > 8, "{off} {n}: {beside}");
                assert_eq!((s.app.front.strip.goal(), s.state().0, s.state().3), (n, false, false));
                assert!(s.cv.px[..] == s.whole().px[..], "{off} {n}");
            }
        }
    }

    /// The search opened, one of the looks looked for, and all of it taken back with the cross: the page is what it was, and there are the two keys.
    fn searches(s: &mut Stage, hill: &str) {
        let first = copy(&s.cv);
        s.tap(KEY, FOOT);
        s.go(60);
        let risen = copy(&s.cv);
        s.tap(84.0, FOOT);
        assert!(s.app.front.typing() && s.app.scr() == Scr::Main && s.app.stack.is_empty(), "no other page");
        let mut apart = Vec::new();
        for _ in 0..60 {
            s.go(1);
            let (bar, keys) = (s.app.front.top(), s.app.front.find.keyboard.top());
            apart.push(keys - bar);
            // (over the black and its soft edge the page is what it was)
            assert!(s.same(&first, 0..(fp::px(s.app.foot(false).highest()) - 130).max(0)), "the page stays");
        }
        let rests = *apart.last().unwrap();
        assert!(apart.iter().skip(2).all(|a| (a - rests).abs() <= 1.0), "one with the keyboard: {apart:?}");
        "hill".chars().for_each(|c| {
            s.app.typed_key(&s.f, Key::Typed(c));
            s.go(3);
        });
        s.go(80);
        assert_eq!((s.names(), s.state()), (vec![hill.to_string()], (true, true, Kind::All, false)));
        assert!(s.same(&s.whole(), 0..860));
        s.tap(KEY, bar::TOP - violet::keyboard::FOOT_WAY + 32.0);
        s.go(110);
        assert_eq!(s.state(), (false, false, Kind::All, false), "the two keys again");
        assert!(s.same(&first, 0..1600), "and the page as it was");
        // (and the kinds rise as they did before)
        s.tap(KEY, FOOT);
        s.go(60);
        assert!(s.same(&risen, 0..1600), "nothing of what was looked for is left");
        s.tap(KEY, FOOT);
        s.go(80);
    }

    /// (The owner, 28 December: "I don't like the search bar interaction in the OS store when clicking there".) The bar is the field, up with the keyboard as one with it; the page stays; with a letter what fits goes to its place and the rest
    /// goes, and the cross takes all of it back. Its way back too; and it can be turned round anywhere.
    #[test]
    fn the_search_is_the_bar_and_the_page_stays() {
        let _look = fp::look::hold_worn();
        // (however the looks stand on it: wall.rs)
        for (front, hill) in [("wall", "\u{2713}Hill"), ("parts", "Hill")] {
            searches(&mut Stage::wearing(front, false), hill);
        }
        let mut s = Stage::new(false);
        let first = copy(&s.cv);
        (0..2).for_each(|_| searches(&mut s, "Hill"));
        // in the middle of all of it, again and again: it ends where it was asked to
        for n in [1usize, 2, 3, 5, 9] {
            s.tap(KEY, FOOT);
            s.go(n);
            s.app.act(&s.f, Hit::Search);
            s.go(n);
            s.app.typed_key(&s.f, Key::Typed('s'));
            s.go(n);
            s.app.act(&s.f, Hit::Clear);
            s.go(110);
            assert!(s.state() == (false, false, Kind::All, false) && s.same(&first, 0..1600), "{n}");
        }
        // what was found is looked at: the keyboard goes, the bar stays the field, and a touch on it brings the keyboard back
        s.app.act(&s.f, Hit::Search);
        s.app.typed_key(&s.f, Key::Typed('l'));
        s.go(80);
        s.drag((200.0, 400.0), (200.0, 330.0), 6);
        s.go(90);
        assert!(!s.app.front.typing() && s.app.front.find.open && s.app.front.top() == bar::TOP);
        s.tap(200.0, FOOT);
        s.go(60);
        assert!(s.app.front.typing());
        // (28 December, the owner's phone: "e", and "Nobody has made e yet", though half of them have it in their names) What begins so is the first, and what has it anywhere is there; and with one or two letters nobody is told that there
        // is nothing
        s.app.typed_key(&s.f, Key::Back);
        s.app.typed_key(&s.f, Key::Typed('e'));
        let e = s.names();
        assert!(e.len() > 12, "{e:?}");
        s.app.typed_key(&s.f, Key::Back);
        s.app.typed_key(&s.f, Key::Typed('h'));
        assert_eq!(s.names()[..2], ["Her own light", "Hill"], "what begins so, the newer one before");
        s.app.typed_key(&s.f, Key::Back);
        "xq".chars().for_each(|c| s.app.typed_key(&s.f, Key::Typed(c)));
        assert_eq!(s.names().len(), s.app.of_kind(Kind::All).len(), "what stood there stays");
        (0..2).for_each(|_| s.app.typed_key(&s.f, Key::Back));
        s.app.typed_key(&s.f, Key::Typed('l'));
        // nobody has made that: Violet can
        "zz".chars().for_each(|c| s.app.typed_key(&s.f, Key::Typed(c)));
        s.go(60);
        assert_eq!((s.names().len(), s.app.act(&s.f, Hit::Make)), (0, Some(Ask::Make("lzz".into()))));
    }

    /// While nobody touches it nothing of it is drawn. And where nothing is to move, all of it is there at once.
    #[test]
    fn it_rests_and_without_movement_it_is_there_at_once() {
        let _look = fp::look::hold_worn();
        let mut s = Stage::new(false);
        s.go(4);
        assert!((0..20).all(|_| {
            s.t += Duration::from_micros(16_667);
            !s.app.goes_on(&s.f, s.t)
        }));
        let mut s = Stage::new(true);
        s.tap(KEY, FOOT);
        s.go(2);
        assert_eq!((s.state(), s.app.foot(false).highest()), ((true, false, Kind::All, false), 516.0));
        s.tap(120.0, s.row(1));
        s.go(2);
        assert_eq!((s.state(), s.beside, s.app.foot(false).highest()), ((false, false, Kind::Of(0), false), false, 724.0));
    }

    trait Also: Sized {
        fn also(mut self, does: impl FnOnce(&mut Self)) -> Self {
            does(&mut self);
            self
        }
    }
    impl Also for Page {}

    const FOOT: f32 = 756.0;
    const KEY: f32 = 316.0;

    /// What each part of a picture takes while the field opens and a first letter is typed: CLOCK=1 … -- what_a_picture --nocapture
    #[test]
    fn what_a_picture_takes() {
        if std::env::var_os("CLOCK").is_none() {
            return;
        }
        let _look = fp::look::hold_worn();
        let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
        {
            let s = Stage::new(false);
            let many = |what: &str, does: &dyn Fn()| {
                let t = Instant::now();
                (0..200).for_each(|_| does());
                println!("0 {what}: {:.4} ms", ms(t) / 200.0);
            };
            let all = s.app.of_kind(Kind::All);
            many("which", &|| drop(s.app.of_kind(Kind::All)));
            many("the wall on a page", &|| s.app.hangs(&mut App::goes(false), &s.f, &[s.app.wall_of(all.clone())], 0.0));
            many("the page", &|| drop(s.app.page(&s.f, Scr::Main)));
            many("names", &|| all.iter().for_each(|i| drop(p::short(&s.f, &i.name, 160.0))));
            many("on", &|| all.iter().for_each(|i| drop(std::hint::black_box(s.app.on(i)))));
            many("number", &|| all.iter().for_each(|i| drop(std::hint::black_box(s.app.number(i)))));
            // (and one picture, from its file to the phone)
            let raw = crate::ships::raw("own.control/hill.png");
            let few = |what: &str, does: &dyn Fn()| {
                let best = (0..12).map(|_| { let t = Instant::now(); does(); ms(t) }).fold(f64::MAX, f64::min);
                println!("0 {what}: {best:.3} ms");
            };
            let px = violet::shop::pics::png(raw).unwrap();
            few("a picture is read", &|| drop(violet::shop::pics::png(raw)));
            few("and made ready", &|| drop(violet::shop::pics::Picture::ready(px.clone())));
            few("a copy of it", &|| drop(px.clone()));
            // (and each thing that is drawn)
            let mut s = s;
            s.tap(KEY, FOOT);
            s.go(60);
            s.app.act(&s.f, Hit::Search);
            s.go(60);
            let cv = std::cell::RefCell::new(Canvas::new(violet::W, violet::H));
            let (app, f, fonts) = (&s.app, &s.f, &s.fonts);
            let page = parted(app.first_page(f)).0;
            let one = page.put.iter().position(|q| matches!(q.el, El::Phone { .. })).unwrap();
            let only = |n: usize| Page { put: vec![], ..Page::new(800.0, false) }.also(|p| p.put.extend(parted(app.first_page(f)).0.put.into_iter().skip(one).take(n)));
            many("ground", &|| st::page(&mut cv.borrow_mut()));
            many("a phone and its names", &|| app.with_pen(f, true, |pen| pen.over(&mut cv.borrow_mut(), &only(1), 0.0)));
            many("four", &|| app.with_pen(f, true, |pen| pen.over(&mut cv.borrow_mut(), &only(4), 0.0)));
            many("no phone at all", &|| app.with_pen(f, true, |pen| pen.over(&mut cv.borrow_mut(), &only(0), 0.0)));
            many("one gone pale", &|| p::pale(&mut cv.borrow_mut(), st::rect(6.0, 110.0, 174.0, 406.0), 0.0, 0.4));
            many("one thin", &|| turn::thin(&mut cv.borrow_mut(), st::rect(6.0, 110.0, 174.0, 406.0), 0.4, |_| {}));
            many("edges", &|| app.edge(80.0).over(&mut cv.borrow_mut()));
            many("foot with keyboard", &|| app.draw_foot(&mut cv.borrow_mut(), f, fonts, true));
            many("keyboard", &|| app.front.find.keyboard.draw_grey(&mut cv.borrow_mut(), fonts));
            many("all of it", &|| app.draw(&mut cv.borrow_mut(), f, fonts));
        }
        for round in 0..2 {
            let mut s = Stage::new(false);
            s.tap(KEY, FOOT);
            s.go(60);
            for i in 0..60usize {
                let mut said = String::new();
                let t = Instant::now();
                match i {
                    2 => drop(s.app.act(&s.f, Hit::Search)),
                    30 => s.app.typed_key(&s.f, Key::Typed('e')),
                    _ => {}
                }
                said += &format!("act {:6.2} ", ms(t));
                s.t += Duration::from_micros(16_667);
                violet::frame::stands_at(Some(s.t));
                let t = Instant::now();
                s.app.goes_on(&s.f, s.t);
                said += &format!("step {:6.2} ", ms(t));
                let t = Instant::now();
                let page = s.app.page(&s.f, Scr::Main);
                said += &format!("page {:6.2} ", ms(t));
                let seen: Vec<u16> = page.put.iter().filter_map(|q| if let Some(Hit::Item(n)) = q.hit { Some(n) } else { None }).take(4).collect();
                let t = Instant::now();
                let _ = s.app.wanted(&seen);
                said += &format!("wanted {:6.2} ", ms(t));
                let t = Instant::now();
                let _ = s.app.soon();
                said += &format!("soon {:6.2} ", ms(t));
                let t = Instant::now();
                let _ = s.app.rooms(&s.f);
                said += &format!("rooms {:6.2} ", ms(t));
                let t = Instant::now();
                if let Some([y0, y1]) = s.app.front.part().filter(|_| i != 30) {
                    s.cv.set_clip(Rect::new(0, y0, violet::W as i32, y1));
                }
                s.app.draw(&mut s.cv, &s.f, &s.fonts);
                s.cv.reset_clip();
                said += &format!("draw {:6.2}", ms(t));
                if round == 1 || i < 4 || (29..34).contains(&i) {
                    println!("{round} {i:2} {said}");
                }
            }
        }
    }

    /// For the eye: OSSTORE_FEET=DIR writes the foot of the first page in every icon set, by day and in the dark: at rest, with a kind chosen, risen, halfway, and as the search.
    #[test]
    fn how_the_foot_looks() {
        let Ok(dir) = std::env::var("OSSTORE_FEET") else { return };
        let _look = fp::look::hold_worn();
        let dir = std::path::Path::new(&dir);
        for dark in [false, true] {
            for set in ["rough", "loop", "crayon", "pebble", "thread", "letter"] {
                let mut s = Stage::new(false);
                fp::look::wear(fp::look::settings_from(&[("form", "studio"), ("look", "Studio"), ("theme", "studio"), ("iconTheme", set)]));
                fp::look::exchange(dark);
                s.go(1);
                let shot = |s: &Stage, what: &str| crate::shot(&s.whole(), dir, &format!("{}-{set}-{what}", if dark { "dark" } else { "day" }));
                shot(&s, "a");
                s.tap(KEY, FOOT);
                s.go(12);
                shot(&s, "b");
                s.go(60);
                shot(&s, "c");
                s.tap(120.0, s.row(2));
                s.go(120);
                shot(&s, "d");
                s.app.act(&s.f, Hit::Search);
                s.app.typed_key(&s.f, Key::Typed('h'));
                s.go(80);
                shot(&s, "e");
            }
        }
        fp::look::exchange(false);
    }

    /// For the eye, and for 956 of the canvas: OSSTORE_FILMS=DIR.
    #[test]
    fn film_of_the_first_page() {
        let Ok(dir) = std::env::var("OSSTORE_FILMS") else { return };
        let _look = fp::look::hold_worn();
        let mut s = Stage::new(false);
        s.film = Some((dir, "front".into(), 0));
        s.go(24);
        s.drag((200.0, 620.0), (192.0, 300.0), 20);
        s.go(44);
        s.drag((200.0, 300.0), (204.0, 640.0), 16);
        s.go(56);
        s.tap(KEY, FOOT);
        s.go(56);
        s.tap(120.0, s.row(1));
        s.go(84);
        s.touch(TOUCH_DOWN, KEY, FOOT);
        s.go(26);
        (1..=22).for_each(|k| { s.touch(TOUCH_MOVE, KEY - 0.2 * k as f32, FOOT - 5.0 * k as f32); s.go(1) });
        s.go(14);
        s.touch(TOUCH_UP, KEY, FOOT - 110.0);
        s.go(84);
        s.drag((90.0, 420.0), (300.0, 424.0), 14);
        s.go(70);
        s.tap(KEY, FOOT);
        s.go(46);
        s.tap(120.0, FOOT);
        s.go(50);
        for c in "vio".chars() {
            s.app.typed_key(&s.f, Key::Typed(c));
            s.go(12);
        }
        s.go(50);
        s.tap(KEY, bar::TOP - violet::keyboard::FOOT_WAY + 32.0);
        s.go(70);
        s.tap(KEY, FOOT);
        s.go(50);
        s.tap(120.0, s.row(0));
        s.go(80);
    }
}
