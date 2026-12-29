//! The store's first page (956 and 980 of the canvas, companion/mac/taste/os-store/v26). The owner, 28 December: "in the New section add not just the four but let's add all that we have there, and then at the bottom also add the different
//! categories and search bar like we have on the App Store"; "I don't like the large text for the categories"; "another idea would be: bottom large Time Machine button and next to it a categories button … and then when you click back or
//! select it goes back to the Time Machine button"; and of the grey bar that was made of that, with its words cut at the side: "the categories icon … should also be black, and then we need a better solution for the different categories".
//!
//! So it is phones and nothing else, two across, the newest first, as many as there are, no word over them; and over their soft edge at the foot two black keys: Time Machine's, and a round one out of which the card of the kinds grows (violet's
//! shop/foot.rs), with all that have something in them, the search and the way back. The finger that pressed the key can go on to one of them and let go: the white shape goes with it (shop/selector.rs). A kind that is chosen comes from the side, as a
//! page beside this one (a finger pushes it as well). The search is the card's lowest row (shop/find.rs): the page stays, and what does not fit goes (shop/sift.rs).
//!
//! **The card stays.** (The owner, 28 December, of version 27: "when I click a category right now, it like automatically closes the categories, but I want to stay in the categories until I either click on the X or somewhere else or something".) One
//! goes through the kinds with it, each page is there at once over it, and may be scrolled or pushed to the next. It goes by the cross, by a touch beside it, which does nothing else, or thrown down; and by a finger from the glass's side.
use crate::app::{App, El, Hit, Own, Page};
use crate::data::{Index, Item, CATEGORIES};
use crate::wall;
use std::time::Instant;
use violet::{
    device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP},
    faceplate::{self as fp, edges, pours::{Pour, Shape}, scroll::Scroller, spring::{spring, Motion}, studio as st, tokens::{gesture, Spring}, touch::Pressed, Typography, SCALE},
    keyboard::Key,
    shop::{
        bar,
        find::{Find, SAYS_NONE},
        foot::{self, Foot, Part},
        page,
        parts::{self as p, W, X},
        sift::{self, Sift},
        selector::{Place, Selector},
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

/// The field of the search comes.
const FIELD: Spring = spring(0.40, 1.0);
/// The sign on the round key becomes another kind's in so many seconds: there is one in every picture.
const SIGNED: f64 = 0.18;
/// Thrown down so fast (points a second) and so far, the card goes: from its lowest row, and from one of the kinds, where a finger goes up and down to choose.
const THROWN: [(f32, f32); 2] = [(500.0, 20.0), (900.0, 60.0)];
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
    /// The rows of the card: whether it came down on the round key, and the card grew for it.
    Rows(bool),
    /// The page, sideways.
    Side,
    /// The page as any page (app.rs): it may still be pushed sideways.
    Page,
}

/// The sign on the round key: it draws itself with the page; it comes in the place of another one since then; or it is there.
#[derive(Clone, Copy)]
enum Signed {
    WithPage,
    Over(&'static str, Instant),
    Stands,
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
    pour: Pour,
    /// The last picture of its way.
    poured: Option<Instant>,
    /// The finger that is down came down beside the card: lifted where it is, it closes that.
    beside: bool,
    /// The white shape, and where it may lie; the row under a finger (the search is the last; None: it is over all of them).
    pub(super) white: Selector,
    places: Vec<Place>,
    aim: Option<Option<usize>>,
    signed: Signed,
    /// The field of the search; the head gone for what was found.
    field: Motion,
    away: Motion,
    hold: Option<Hold>,
    /// Where the finger came down, and how far across it was last.
    at: (f32, f32),
    last: f32,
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
            // (where the two are is the foot's to say)
            pour: Pour::new(Shape::round([0.0, 0.0, 1.0, 1.0], 0), Shape::round([0.0, 0.0, 1.0, 1.0], 0)).itself(),
            poured: None,
            beside: false,
            white: Selector::default(),
            places: Vec::new(),
            aim: None,
            signed: Signed::WithPage,
            field: Motion::at(0.0),
            away: Motion::at(0.0),
            hold: None,
            at: (0.0, 0.0),
            last: 0.0,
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
    fn ends(&mut self) -> [(&mut Motion, f32); 2] {
        let (open, finding) = (self.find.open, self.find.finding());
        // (a search that is over goes into the key as it is: the kinds do not come up again for that)
        let field = if open { 1.0 } else if !self.whole && !self.pour.gone() { self.field.value } else { 0.0 };
        [(&mut self.field, field), (&mut self.away, on(finding))]
    }
    /// The key becomes the card, or the card the key again: whichever is asked for.
    fn pours(&mut self) {
        if self.whole != self.pour.goes() {
            return;
        }
        if self.whole { self.pour.opens() } else { self.pour.closes() }
    }
    /// The card, and what lies in it.
    fn foot_moves(&self) -> bool {
        self.pour.moving() || self.white.moving() || self.whole == self.pour.goes()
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
            Some([fp::px(foot::highest(self.rows.len())), violet::H as i32])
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
        self.signed = Signed::WithPage;
        self.settle();
    }
    /// The finger on the rows is somebody else's now: they stand there, and none of them is meant.
    pub fn lifted(&mut self) {
        if matches!(self.hold, Some(Hold::Rows(_))) {
            (self.hold, self.aim) = (None, None);
            self.white.flies(&self.places, self.strip.goal());
        }
    }
    /// Everything is where it is going, at once.
    pub fn settle(&mut self) {
        (self.hold, self.beside) = (None, false);
        self.strip.put(self.strip.goal());
        self.sift.stands();
        self.aim = None;
        self.white.stands(&self.places, self.strip.goal());
        self.pours();
        self.pour.at_once();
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
        front.places = foot::places(front.rows.len());
        front.white.stands(&front.places, front.strip.goal());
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

    /// The card of the kinds grows out of the round key, or shrinks into it.
    pub(super) fn grows(&mut self, whole: bool) {
        let front = &mut self.front;
        if whole && front.pour.gone() {
            front.white.stands(&front.places, front.strip.goal());
        } else if front.white.held() {
            front.white.flies(&front.places, front.strip.goal());
        }
        (front.whole, front.aim) = (whole, None);
        if whole {
            // (it was seen: what comes back of it is all of it)
            front.signed = Signed::Stands;
        }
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
    /// The `n`th kind: its page comes, and the white shape goes there. The card stays for the next.
    pub(super) fn turns_to(&mut self, f: &Typography, n: usize) {
        let was = self.front.strip.goal();
        self.front.strip.go(n);
        self.front.white.flies(&self.front.places, n);
        self.front.aim = None;
        self.turned(f, was);
    }
    fn turned(&mut self, f: &Typography, was: usize) {
        let s = &mut self.front;
        if s.strip.goal() != was {
            // (under the card nobody sees it change)
            let unseen = s.whole || !s.pour.gone();
            s.signed = if unseen { Signed::Stands } else { Signed::Over(s.kinds[was].sign(), violet::frame::time()) };
        }
        if self.still {
            self.front.strip.put(self.front.strip.goal());
        }
        self.fit(f);
    }
    /// The page is pushed up or down, or touched where nothing is: the keyboard goes.
    fn scrolls(&mut self, f: &Typography) {
        if self.front.typing() {
            self.front.find.keys(false);
            self.fit(f);
        }
    }
    /// The card of the kinds stands there, or will, and not as the search.
    pub(super) fn chooses(&self) -> bool {
        self.front.whole && !self.front.find.open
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
            pour: &s.pour,
            white: s.white.seen(&s.places, None),
            open: part(&s.field),
            typed: s.find.shows(),
            leaves: !s.find.open && !s.find.shows().is_empty(),
            sign: s.kind().sign(),
            gone: match s.signed {
                Signed::Over(was, _) if !self.still => Some((was, 1.0 - turn::ramp((self.sign_drawn() / SIGNED) as f32, 0.0, 1.0))).filter(|g| g.1 > 0.0),
                _ => None,
            },
            drawn: if let Signed::WithPage = s.signed { self.t() } else { f64::MAX },
            still: self.still,
            time: of(Hit::Time),
            search: of(Hit::Search),
            cross: if s.find.open { of(Hit::Clear) } else { of(Hit::Fold) },
        }
    }
    /// For how long the sign on the round key has been there (seconds): with the page, or since another kind was chosen.
    fn sign_drawn(&self) -> f64 {
        match self.front.signed {
            Signed::WithPage => self.t(),
            Signed::Over(_, at) => violet::frame::time().saturating_duration_since(at).as_secs_f64(),
            Signed::Stands => f64::MAX,
        }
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
            Hit::Clear | Hit::Fold => Some(self.foot(false).place(Part::Cross)),
            Hit::Search => Some(self.foot(false).place(Part::Search)),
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
                (self.front.at, self.front.last) = ((x, y), x);
                self.front.trail.start(t_us, x, y);
                let Some(part) = self.at_foot(x, y) else {
                    // (one that catches the page on its way does only that)
                    (self.front.hold, self.front.beside) = (Some(Hold::Page), self.chooses() && !self.front.list_ref().moving());
                    return None;
                };
                self.quiet = true;
                if let Some(Part::Key | Part::Row(_) | Part::Search | Part::Back) = part {
                    // (the card grows as the finger comes down: it can go on to one of the rows)
                    let came = part == Some(Part::Key);
                    if came {
                        self.grows(true);
                    } else if let Some(Part::Row(n)) = part {
                        self.front.aim = Some(Some(n));
                        self.takes_white(y);
                    }
                    self.front.hold = Some(Hold::Rows(came));
                    if let Some(hit) = (!came).then(|| self.lowest(self.front.aim, x)).flatten() {
                        self.press.down(hit);
                    }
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
                    Hold::Rows(came) => {
                        let was = if came && self.front.aim.is_none() { None } else { self.lowest(self.front.aim, self.front.last) };
                        if self.front.aim.is_some() || dx.hypot(dy) > gesture::SLOP {
                            let aim = self.foot(false).row_at(y);
                            self.front.aim = Some(aim);
                            if aim.is_some_and(|n| n < self.front.rows.len()) {
                                self.takes_white(y);
                            } else if self.front.white.held() {
                                // (off the kinds: the one that is chosen stays that)
                                self.front.white.flies(&self.front.places, self.front.strip.goal());
                            }
                            // (the search and the way back are pressed while the finger is on them)
                            let is = self.lowest(self.front.aim, x).filter(|h| !came || *h != Hit::Fold);
                            if is != was {
                                self.press.up();
                                if let Some(hit) = is {
                                    self.press.down(hit);
                                }
                            }
                        }
                        self.front.last = x;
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
                        if self.front.beside && dx.hypot(dy) > gesture::SLOP {
                            self.front.beside = false;
                        }
                        if self.front.list_ref().tracking() || dx.hypot(dy) <= gesture::SLOP || dx.abs() <= dy.abs() * ACROSS {
                            return None;
                        }
                        if self.chooses() && self.front.at.0 < SIDE && dx > 0.0 {
                            // (from the glass's side, as one leaves any page: here it is the card one leaves)
                            self.cancel_touch();
                            self.front.hold = None;
                            self.grows(false);
                            return Some(None);
                        }
                        if self.front.find.open || self.front.kinds.len() < 2 || !(SIDE..360.0 - SIDE).contains(&self.front.at.0) {
                            return None;
                        }
                        // (one to one from here on, what it took to know that taken out)
                        self.cancel_touch();
                        self.front.hold = Some(Hold::Side);
                        self.front.at.0 += dx.signum() * gesture::SLOP;
                        self.front.strip.grab();
                        if self.front.whole {
                            // (the white shape goes with the pages)
                            self.front.white.goes_with_pages(&self.front.places, self.front.strip.at());
                        }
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
                    Hold::Rows(came) => {
                        self.press.up();
                        return Some(self.picks(came, x, y));
                    }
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
    /// The white shape is with the finger; a tick as it is over another one.
    fn takes_white(&mut self, y: f32) {
        if self.front.white.goes(&self.front.places, y) {
            fp::feel::haptic("tick");
        }
    }
    /// The key of the lowest row a finger means that is on that row, or never left where it came down on it.
    fn lowest(&self, aim: Option<Option<usize>>, x: f32) -> Option<Hit> {
        aim.unwrap_or(Some(self.front.rows.len())).filter(|n| *n >= self.front.rows.len()).map(|_| if x >= X + W - bar::HIGH { Hit::Fold } else { Hit::Search })
    }
    /// A finger lifts off the rows, at (x, y): what it asks for. `came`: it came down on the round key.
    fn picks(&mut self, came: bool, x: f32, y: f32) -> Option<Hit> {
        let (aim, search, back) = (self.front.aim.take(), self.front.rows.len(), x >= X + W - bar::HIGH);
        let ((_, speed), way) = (self.front.trail.velocity(), y - self.front.at.1);
        let (fast, far) = THROWN[usize::from(self.foot(false).row_at(self.front.at.1).is_some_and(|n| n < search))];
        if speed > fast && way > far {
            // (thrown down: the one that was chosen stays that)
            return Some(Hit::Fold);
        }
        match aim {
            // (it never left its place: on the key, and the kinds stand there now; or on the lowest row)
            None if came => None,
            None => Some(if back { Hit::Fold } else { Hit::Search }),
            Some(None) => Some(Hit::Fold),
            Some(Some(n)) if n < search => Some(Hit::Of(self.front.white.lets_go(&self.front.places, self.front.trail.velocity().1) as u8)),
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
        if kind != TOUCH_UP {
            return;
        }
        if std::mem::take(&mut self.front.beside) {
            fp::feel::haptic("tick");
            self.grows(false);
        } else if tapped && !self.front.list_ref().moving() {
            // (a tap beside the phones: the keyboard goes)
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
        if still && s.white.moving() {
            s.white.at_once();
            leapt = true;
        }
        s.pours();
        if still && s.pour.moving() {
            s.pour.at_once();
            leapt = true;
        }
        s.moved |= leapt;
        if !s.moving() {
            return false;
        }
        s.part = s.parts().filter(|_| !still);
        // (each by as much of a point as it carries: it begins to brake where the last of them are left)
        // (the first picture of its way is one already)
        let dt = s.poured.map_or(1.0 / 60.0, |then| now.saturating_duration_since(then).as_secs_f32().min(0.05));
        s.pour.step(dt);
        // (one that begins later begins with its first picture, however long ago this was)
        s.poured = s.pour.moving().then_some(now);
        s.strip.advance(now);
        s.white.step(now, &s.places, Some((s.strip.at(), !s.strip.moving() && !s.strip.held())));
        if !s.whole && s.pour.gone() {
            s.field.set(0.0);
        }
        s.field.advance_evenly(now, &FIELD, 30.0 / bar::HIGH);
        s.away.advance_evenly(now, &sift::GOES, 30.0 / LOW);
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
        [Hit::Time, Hit::Clear, Hit::Search, Hit::Fold].into_iter().filter(|h| !self.press.of(h).rests()).filter_map(|h| self.foot_key(h)).map(page::room).collect()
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
pub(crate) mod tests;
