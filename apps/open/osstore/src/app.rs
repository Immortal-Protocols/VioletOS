//! The OS Store's pages (companion/mac/taste/os-store, 956 of version 26): the store with all there is and Time Machine's key at its foot (front.rs); one page for a change and for a system, a phone in its middle, which says
//! whether it is on the phone and takes it off; what you made, on its way into the store. There is no place for what is installed (the owner,
//! 27 December: "I don't particularly like the Installed section"): all of it stands in one list behind Time Machine. Each page is laid out in points from the top of what scrolls and drawn from that; a touch is looked
//! up in the same layout.
use crate::data::{self, Index, Installed, Item, Ref, SYSTEMS};
use crate::edit::{self, Edit, Sheet};
use crate::front::Front;
use crate::job::{Job, Mine, State};
use crate::time::{Moment, Time};
use crate::seam::Seam;
use crate::{board, pic, ships};
use std::{cell::RefCell, collections::HashMap, rc::Rc, time::Instant};
use violet::{
    device::{TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP},
    faceplate::{self as fp, ask::Said, made::{Form as Size, Made, Moves, Stands, What}, scroll::Scroller, spring::{Motion, Tracker}, studio as st, tokens::gesture, touch::{Pressed, Touch}, Typography},
    keyboard::Keyboard,
    select::Field,
    shop::{
        arrival::{self, Arrival, Goal, Line},
        bar,
        page::{self, Card, Pen},
        parts::{self as p, Says, INK, SOFT, TW, TX, W, X},
        pics::{self, Picture},
        stars::Stars,
        worn::{Form, Tried},
    },
    Canvas, Color, Fonts, Rect,
};

/// What a touch can press. A change by its place in the store's list, what was made by its place in that list.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    Back,
    Plus,
    /// The first page's foot: the kinds rise out of the round key, and sink into it again; the search, and the cross that ends it; one of the kinds.
    Kinds,
    Fold,
    Search,
    Clear,
    Of(u8),
    Item(u16),
    /// The page's one key.
    Do,
    /// The other way to do it, when two changes do not fit.
    Instead,
    /// Beside it, of what comes with the phone: it is there until the phone is locked; or, while it is tried, it goes again.
    Try,
    Remove(u16),
    /// The same of a keyboard that is on this phone while another one is in use.
    Lose,
    /// The newer one of a change that is on the phone.
    Renew(u16),
    Forks,
    Mod,
    /// The phone on a page: it fills the screen; and there the next picture of it.
    Full,
    Next,
    /// The star, given or taken back.
    Star,
    Maker,
    /// Time Machine; and from there all that is on the phone.
    Time,
    Had,
    /// The owner's own phone on the first page (wall.rs).
    Yours,
    Board,
    /// What was there before a new Violet came, built into it.
    Again,
    Mine(u16),
    Add(u16),
    /// Put what you made on this phone, in the store or not.
    Own(u16),
    /// Your page: what on it is yours to change, and there (edit.rs) a field, a category, a picture, Done.
    Edit,
    Field(u8),
    Kind(u8),
    Away(u8),
    /// Another picture, and of which application.
    More,
    Take(u8),
    Done,
    Make,
    Retry,
    Violet,
    Person(u16),
    /// Time Machine's key, and a question's Not now.
    Go,
    Not,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Scr {
    Main,
    Item(u16),
    Full,
    Add,
    Working,
    /// What was made, as people will see it.
    Page,
    Edit,
    Time,
    /// What is on this phone, one row each.
    Had,
    Board,
    Person(u16),
}

/// What only this store draws: a line of the leaderboard (its place, whether it is the owner's), a person's face, large,
/// and the parts of the page that edits yours (edit.rs `draw`).
pub enum Own {
    Board(usize, bool),
    Face(String),
    Cross,
    /// Another picture; or it is being taken.
    More(bool),
    Kinds(bool, String),
    Kind(usize, bool),
    Pale(f32, f32),
    /// So much of what stands there has gone into the page.
    Gone(f32),
    /// The phone of a change's page with yours and theirs on it (seam.rs); the change by its place in the list.
    Both(u16),
    /// The second key on its way out, so far (0 to 1), with the line under it; and the line that comes under the key that stays.
    Turns(f32, [String; 2], String),
    /// A line in the middle that is on its way from one thing it says to the next (`Line`).
    Says(String, p::There),
}

pub type El = page::El<Hit, Own>;
pub type Trail = page::Trail<Hit>;
pub type Page = page::Page<Hit, Own>;

pub struct Over {
    pub scr: Scr,
    pub scroll: Scroller,
    leaf: Option<Leaf>,
}

/// What the page of a change has as long as it is open.
struct Leaf {
    /// How wide the screen of its phone is; where nothing but the picture is on it as wide as on any page.
    wide: f32,
    seam: Option<Seam>,
    /// Of what comes with the phone: two keys (0), or the one that says that it is on (1); what the second of the two said last, and the line under it.
    one: Motion,
    two: [String; 2],
    was: f32,
    /// The finger that is on the phone, or was last, is on yours.
    yours: bool,
}
impl Leaf {
    /// Where its phone begins on the page.
    fn top(&self) -> f32 {
        if self.wide > page::ONE { PHONE + LOWER } else { PHONE }
    }
}

#[derive(Default)]
struct Down {
    at: (f32, f32),
    in_list: bool,
    /// A finger on the phone of a page that has more than one picture: where they stood when it came down, once it turns them.
    turns: Option<(f32, bool)>,
    /// A finger near the line between yours and theirs: whether it pushes it, and when it came down.
    seam: Option<(bool, u64)>,
    trail: Tracker,
    /// The key it came down on, and where that is on the screen: near it the key stays pressed.
    key: Option<(Hit, [f32; 4])>,
}

/// What a touch asks of the loop.
#[derive(Debug, PartialEq)]
pub enum Ask {
    Open(Scr),
    Close,
    Build { how: &'static str, about: String, title: String, list: Vec<Ref> },
    /// Something that comes with the phone is put on, at once; or (`true`) what was there before it is.
    Wear(Form, bool),
    /// What was on then, back in Time Machine: its phone fills the glass, and that is the phone now.
    WearAgain(Vec<Form>),
    /// It is tried until the phone is locked. What is tried stays, or goes.
    Try(String),
    Ends(bool),
    Restart,
    Mod(String),
    Make(String),
    Prepare(String),
    Publish,
    /// What was changed on your page is kept.
    Keep,
    /// A picture of this application (its place in edit::PLACES).
    Shoot(usize),
    Refresh,
    Violet,
    /// The list goes there.
    Glide(f32),
}

/// The row of something that comes with the phone and is not on any more, on its way out (0 to 1) where it stood in the list of what is on the phone.
struct Leaves {
    at: usize,
    sign: String,
    name: String,
    line: String,
    gone: Motion,
}

pub struct App {
    /// The first page; and the pages over it.
    pub front: Front,
    pub stack: Vec<Over>,
    pub pressed: Option<Hit>,
    /// The rows a finger is on or has just left; the keys, which give in under it; the keys that fetch something, by what they are about,
    /// each with how its picture is seen (shop/arrival.rs), and whether one has gone through its words where nobody saw it.
    pub fading: fp::parts::Fading<Hit>,
    pub press: Touch<Hit>,
    arrivals: HashMap<String, Arrival>,
    /// The lines under those of a change's page, and the word in the corner of yours (`EDIT`).
    lines: HashMap<String, Line>,
    rehearsed: bool,
    /// So many parts of Time Machine have been drawn where nobody saw it.
    timed: usize,
    /// A page is drawn as it is in the picture in which it comes in (`draw_coming`).
    begins: bool,
    /// The touch that came last did nothing but press one of them.
    pub quiet: bool,
    down: Option<Down>,
    pub index: Index,
    pub loading: bool,
    pub error: String,
    pub installed: Installed,
    /// What is on the phone and not in use (`ships::rest`).
    pub rests: Vec<String>,
    pub pics: HashMap<String, Picture>,
    pub job: Job,
    making: RefCell<Option<Making>>,
    pub mine: Vec<Mine>,
    /// What comes with the phone and is in the store beside what people made (ships.rs); what of it is only tried now.
    ships: Vec<Item>,
    pub tried: Option<Tried>,
    leaves: Option<Leaves>,
    /// What another application leads to, as long as the store does not know it yet.
    lead: Option<String>,
    pub paired: bool,
    /// What is yours on the page of what you made, and the page that changes it.
    pub sheet: Sheet,
    pub edit: Edit,
    /// Since when what was changed there is on its way to the Mac, which says how the page stands then; and whether it goes
    /// into the store right after that.
    pub keeping: Option<Instant>,
    pub goes: bool,
    /// Which picture of the open page is to be seen (a fraction between two).
    pub turn: Motion,
    pub stars: Stars,
    /// What GitHub says of a change's releases, once its page was open.
    pub abouts: HashMap<String, crate::hub::About>,
    pub time: Time,
    pub people: Vec<board::Person>,
    pub me: String,
    pub faces: pic::Faces,
    /// Which page came up when: its signs draw themselves from then on. And the moment the last frame was for.
    pub since: Instant,
    frame: Instant,
    pub now: i64,
    pub still: bool,
}

/// What is prepared for the store, as it is put together on its own page: what that is, and when it was brought on last.
struct Making {
    about: String,
    is: Rc<RefCell<Made>>,
    at: Instant,
}

/// What a job is about that puts back everything that was there (its `how` too), and what the keys are about that are on no change's page:
/// the one at the foot of what one made, and Time Machine's.
const AGAIN: &str = "again";
const YOURS: &str = "yours";
const EDIT: &str = "edit";
const TIME: &str = "time";

/// What the second key on the page of `repo` is about.
fn beside(repo: &str) -> String {
    format!("{repo} beside")
}

/// What stands under the key of what the phone came with, when it is on.
const CAME: &str = "It came with Violet";
/// What a key says while the phone's own question is up.
pub const ALLOW: &str = "Allow it on your phone";
/// The key about `about` as it is to be: on Time Machine's black page it is white.
fn first(about: &str, goal: &Goal) -> Arrival {
    let arrival = Arrival::new(goal);
    if about == TIME { arrival.night() } else { arrival }
}

/// Where the screen of the phone on a change's page begins; how two keys turn into one.
const PHONE: f32 = p::BELOW + 4.0;
/// The phone of what comes with this one begins so much lower: the message that says that it is on now is 106 deep and as black as the phone's own frame, and there is white between them.
const LOWER: f32 = 12.0;
/// So many phones are kept ready for Time Machine: two that went by, those one sees, and as many more as a finger throws by.
const NEAR: usize = 12;
/// Its key at the foot of the store: what it says, how large its sign is, and from where to where across that one sees something of it.
const MACHINE: &str = "Time Machine";
pub const PAST: f32 = 28.0;
const PAST_INK: [f32; 2] = [3.0, 25.0];
const KEYS: violet::faceplate::tokens::Spring = violet::faceplate::spring::spring(0.30, 1.0);

/// The second of two keys on its way out, `one` of the way (0 to 1): it goes where it stands, with the line under it, and then the line comes that stands under the one key from now on. (That key is one that fetches
/// something and turns by itself: arrival.rs.) No word moves: what is under all that closes up meanwhile, and nothing of it is over the key any more when it does.
fn turns(cv: &mut Canvas, f: &Typography, [x, y]: [f32; 2], one: f32, [word, line]: &[String; 2], then: &str) {
    use violet::shop::parts::{clear, key_ground, key_words, Look, There};
    let (goes, comes) = (There::at(1.0 - (one / GOES).clamp(0.0, 1.0), 5.0, 1.0), There::at(((one - GOES) / (1.0 - GOES)).clamp(0.0, 1.0), 5.0, 1.0));
    let mut says = |line: &str, top: f32, there: There| clear(cv, f, p::body(), line, 180.0 - f.width(p::body(), line) / 2.0, top, SOFT, there);
    if comes.seen > 0.0 {
        says(then, y - p::GAP + SAYS, comes);
    }
    if goes.seen > 0.0 {
        says(line, y + st::KEY_H + SAYS, goes);
        key_ground(cv, [x, y, TW], st::FOOT_CORNER, Look { rest: violet::mix(st::GROUND, st::TILE, goes.seen), ..Look::LIGHT }, Pressed::default());
        key_words(cv, f, [x, y, TW], &Says::word(word.as_str()), INK, 0.0, goes);
    }
}
/// So much of that way the second key goes on; and so far under a key its line stands.
const GOES: f32 = 0.4;
const SAYS: f32 = 12.0;

/// The question before another picture is taken.
const SHOOT: (&str, &str) = ("What should it show?", "Your Mac opens it on a test phone with your change and takes the picture.");

/// The steps of making a change ready for the store, as its page says them.
pub const STEPS: [&str; 4] = ["Read the code", "Build it", "Try it on a test phone", "Record how it looks"];

impl App {
    pub fn new(index: Index, installed: Installed) -> App {
        App {
            front: Front::new(),
            stack: Vec::new(),
            pressed: None,
            fading: Default::default(),
            press: Touch::default(),
            arrivals: HashMap::new(),
            lines: HashMap::new(),
            rehearsed: false,
            timed: 0,
            begins: false,
            quiet: false,
            down: None,
            loading: index.items.is_empty(),
            index,
            error: String::new(),
            installed,
            rests: ships::rest(),
            pics: HashMap::new(),
            job: Job::default(),
            making: RefCell::default(),
            mine: Vec::new(),
            ships: Vec::new(),
            tried: None,
            leaves: None,
            lead: None,
            paired: false,
            sheet: Sheet::default(),
            edit: Edit::default(),
            keeping: None,
            goes: false,
            turn: Motion::at(0.0),
            stars: Stars::default(),
            abouts: HashMap::new(),
            time: Time::default(),
            people: Vec::new(),
            me: String::new(),
            faces: pic::Faces::new(std::iter::empty::<&str>()),
            since: Instant::now(),
            frame: Instant::now(),
            now: 0,
            still: false,
        }
    }

    /// What was changed on your page is kept: what the Mac is told of it. None: nothing was.
    pub fn keep(&mut self) -> Option<String> {
        let sheet = self.edit.sheet.tidy();
        (sheet != self.sheet).then(|| {
            self.sheet = sheet;
            crate::job::sheet(&self.job.about, &self.sheet)
        })
    }

    /// The Agent said how the job stands. Whether what was made goes into the store now: somebody waited for it.
    pub fn heard(&mut self, job: Job) -> bool {
        let (kept, was) = (self.keeping.is_some() && (job.state == State::Failed || job.page != self.job.page), self.job.state);
        // (your page stands as the Mac says; what is being changed on it is the other page's own)
        if job.page != self.job.page || kept {
            if let Some(m) = &job.page {
                self.sheet = Sheet::of(m);
            }
        }
        let mut goes = false;
        if kept {
            self.keeping = None;
            goes = std::mem::take(&mut self.goes) && job.state == State::Page;
        }
        // another picture came, or did not
        if self.edit.taking.is_some() && !job.going() {
            match job.shot.clone().filter(|_| job.state == State::Page) {
                Some(shot) => self.edit.came(shot),
                None => (self.edit.taking, self.edit.why) = (None, job.message.clone()),
            }
        }
        self.job = job;
        // the page of what was made comes up by itself while one waits for it
        if self.job.state == State::Page && was != State::Page && self.scr() == Scr::Working {
            self.stack.last_mut().unwrap().scr = Scr::Page;
            self.since = Instant::now();
        }
        goes
    }

    pub fn scr(&self) -> Scr {
        self.stack.last().map_or(Scr::Main, |o| o.scr)
    }
    pub fn list(&mut self) -> &mut Scroller {
        match self.stack.last_mut() {
            Some(o) => &mut o.scroll,
            None => self.front.list(),
        }
    }
    pub fn list_ref(&self) -> &Scroller {
        match self.stack.last() {
            Some(o) => &o.scroll,
            None => self.front.list_ref(),
        }
    }
    /// A page whose head goes with what scrolls, and is there again at the top. (One that is written on keeps its keys.)
    pub(super) fn goes(back: bool) -> Page {
        Page { along: true, ..Page::new(800.0, back) }
    }

    pub fn item(&self, i: u16) -> Option<&Item> {
        self.index.items.get(i as usize)
    }
    pub(super) fn number(&self, item: &Item) -> u16 {
        self.index.items.iter().position(|i| i.repo == item.repo).unwrap_or(0) as u16
    }

    /// What was made on the Mac and is not in the store: it stands there for its maker all the same, to be looked at and
    /// installed. Nobody else sees it. And what came with this phone.
    fn with_mine(&self, mut index: Index) -> Index {
        index.items.retain(Item::public);
        let not_there: Vec<Item> = self.mine.iter().filter(|m| !m.here.is_empty() && (m.repo.is_empty() || index.find(&m.repo).is_none())).map(|m| m.item(&self.me)).collect();
        index.items.extend(not_there);
        index.items.extend(self.ships.iter().cloned());
        index
    }
    /// What came with the phone is in the store from the beginning, whether its list has come or not.
    pub fn bring(&mut self, ships: Vec<Item>) {
        self.ships = ships;
        let index = std::mem::take(&mut self.index);
        self.index = self.with_mine(index);
    }
    /// Whether this is the list the store has already, apart from what only this phone knows.
    pub fn knows(&self, list: &Index) -> bool {
        list.github == self.index.github && list.items.iter().eq(self.index.items.iter().filter(|i| i.public()))
    }

    /// Something that comes with the phone is on from now on, or (`off`) what was there before it: at once, and one step more in Time Machine.
    /// `tells`: the phone's top edge says so, with the way back.
    pub fn wear(&mut self, f: &Typography, forms: &[Form], off: bool, tells: bool) {
        // (in the list of what is installed its row closes, and what is under it comes up)
        let own: Vec<_> = self.installed.own().cloned().collect();
        let goes = |c: &data::Kept| ships::form(&c.at.repo).is_some_and(|g| forms.iter().any(|f| f.key == g.key));
        let row = own.iter().rev().position(goes).filter(|_| off && !self.still && self.scr() == Scr::Had);
        self.leaves = row.map(|at| {
            let c = &own[own.len() - 1 - at];
            Leaves { at, sign: c.sign.clone(), name: c.name.clone(), line: self.since_when(c), gone: Motion::at(0.0) }
        });
        if let Some(l) = &mut self.leaves {
            l.gone.to(1.0, 0.0);
        }
        // (one that is on the phone already is only used: there is nothing to take back)
        let tells = tells && !self.rests.iter().any(|r| ships::form(r).is_some_and(|f| forms.contains(&f)));
        forms.iter().for_each(|form| ships::wear(*form, tells, off, self.tried.as_ref()));
        // (whoever puts something on for the part of the phone that something is tried for has chosen: Home sees that it is over)
        self.tried.take_if(|t| forms.iter().any(|f| f.key == t.form.key));
        if !self.worn(f, crate::time::now()) {
            self.time.ride();
        }
    }
    /// What is on for good may be another since `at`. True: it is.
    pub fn worn(&mut self, f: &Typography, at: i64) -> bool {
        self.installed.wear(ships::kept(self.tried.as_ref()));
        self.rests = ships::rest();
        let new = self.time.turned(&self.installed, at);
        self.installed.in_order(|repo| self.time.since(repo));
        self.fit(f);
        new
    }
    /// What is tried stays (`true`) or goes: said to Home, which does it, and shown here at once.
    pub fn ends(&mut self, f: &Typography, stays: bool) {
        if self.tried.take().is_some() {
            ships::ends(stays);
            if stays {
                self.worn(f, crate::time::now());
            }
        }
    }
    /// Whether a change is on this phone. (What the phone came with is, as long as nothing else is on for its part.)
    pub(super) fn on(&self, item: &Item) -> bool {
        if ships::came(&item.repo) { !self.installed.own().any(|c| c.part == item.part) } else { self.installed.has(&item.repo) }
    }
    /// Whether it is only tried.
    fn trying(&self, item: &Item) -> bool {
        self.tried.as_ref().is_some_and(|t| ships::form(&item.repo) == Some(t.form))
    }
    /// The picture of Home as it looks now: of the newest thing on the phone that changes how it looks, or as it came.
    pub(super) fn home_now(&self) -> String {
        let own: Vec<_> = self.installed.own().collect();
        let seen = |c: &&data::Kept| self.index.find(&c.at.repo).filter(|i| i.shows_home() && !i.picture.is_empty()).map(|i| i.picture.clone());
        own.iter().rev().find_map(seen).unwrap_or_else(|| "home".into())
    }
    /// The picture that is "yours" beside theirs on the page of `item`: the phone as it is now. None: there is nothing to compare, or it makes no
    /// sense. (It is on the phone; its picture shows something that is not to be seen on every phone; there are several, which a finger turns.)
    fn beside(&self, item: &Item) -> Option<String> {
        if self.on(item) || item.more > 0 || item.picture.is_empty() || self.newer(item) {
            return None;
        }
        let yours = if ships::is(&item.repo) { ships::shown(&item.repo, self.tried.as_ref()).unwrap_or_else(|| self.home_now()) } else { item.shows_home().then(|| self.home_now())? };
        (yours != item.picture).then_some(yours)
    }

    /// The Mac said what was made there.
    pub fn made(&mut self, mine: Vec<Mine>) {
        self.mine = mine;
        let (index, loading) = (std::mem::take(&mut self.index), self.loading);
        // (`learn` looks for the pages that are open in the list from before)
        self.index = index.clone();
        self.learn(index);
        self.loading = loading;
    }

    /// Another application leads here: "installed", to all that is on the phone, or to what is missing there (`news`); "time", or "time/N" for the Nth moment back; "made/ID", what was made on the Mac; or
    /// "publish/ID<TAB>NAME", on its way into the store already.
    pub fn led(&mut self, f: &Typography, to: &str) {
        self.stack.clear();
        self.lead = None;
        if let Some(n) = to.trim().strip_prefix("time") {
            self.time.start(n.trim_start_matches('/').parse().unwrap_or(0));
            self.deepen(true);
            return self.open(f, Scr::Time);
        }
        match to.trim().split_once('/') {
            Some(("made", _)) => {
                self.lead = Some(to.trim().into());
                self.follow(f);
            }
            Some(("publish", rest)) => {
                let (id, title) = rest.split_once('\t').unwrap_or((rest, ""));
                if self.job.how != "publish" || self.job.about != id {
                    self.job = Job { state: State::Asked, how: "publish".into(), about: id.into(), title: title.into(), ..Default::default() };
                }
                self.open(f, if self.job.state == State::Page { Scr::Page } else { Scr::Working });
            }
            _ => {
                self.front.list().set(0.0);
                if self.time.lost(&self.installed).is_none() {
                    self.time.start(0);
                    self.open(f, Scr::Time);
                    self.open(f, Scr::Had);
                }
            }
        }
    }
    /// The page one was led to, once the Mac has said what was made there (unless a finger came first).
    pub fn follow(&mut self, f: &Typography) {
        let Some(to) = &self.lead else { return };
        let published = self.mine.iter().find(|m| m.at() == *to).map(|m| m.repo.as_str()).filter(|r| !r.is_empty());
        let at = |repo: &str| self.index.items.iter().position(|i| i.repo.eq_ignore_ascii_case(repo));
        if let Some(n) = at(to).or_else(|| published.and_then(at)) {
            self.lead = None;
            self.open(f, Scr::Item(n as u16));
        }
    }

    /// A new list from the store: pages of what is still in it stay on it, others close.
    pub fn learn(&mut self, index: Index) {
        let index = self.with_mine(index);
        let old = std::mem::replace(&mut self.index, index);
        let new = &self.index;
        let to = |i: u16| old.items.get(i as usize).and_then(|o| new.items.iter().position(|n| n.repo == o.repo)).map(|n| n as u16);
        self.stack.retain_mut(|o| match o.scr {
            Scr::Item(i) => to(i).map(|n| o.scr = Scr::Item(n)).is_some(),
            Scr::Person(i) => to(i).map(|n| o.scr = Scr::Person(n)).is_some(),
            _ => true,
        });
        self.loading = false;
        self.lets_go();
        // (what is found among them is another as well, and nobody typed: it stands there)
        if self.front.find.finding() && self.seek() {
            self.front.sift.stands();
        }
        self.front.spoilt();
    }

    // ------------------------------------------------------------ the pages

    pub fn page(&self, f: &Typography, scr: Scr) -> Page {
        match scr {
            Scr::Main => self.first_page(f),
            Scr::Had => self.had(f),
            Scr::Board => self.board(),
            Scr::Item(i) => self.about(f, i),
            Scr::Full => Page { full: true, ..Page::new(800.0, false) },
            Scr::Add => self.adding(f),
            Scr::Working => self.working(f),
            Scr::Page => self.yours(f),
            Scr::Edit => self.edit.page(f),
            Scr::Time => Page::new(800.0, true),
            Scr::Person(i) => self.person(i),
        }
    }

    fn row(&self, page: &mut Page, gap: f32, item: &Item) {
        let n = self.number(item);
        let trail = if self.job.going() && self.job.of(&item.repo) {
            Trail::Share(self.job.share())
        } else if self.newer(item) {
            Trail::Pill("Update", Hit::Item(n))
        } else if self.on(item) {
            Trail::Check
        } else if !item.checked {
            Trail::Going
        } else {
            Trail::Pill("Get", Hit::Item(n))
        };
        let second = if item.checked { item.line.clone() } else { "Being checked".into() };
        page.row(gap, El::Row { sign: item.sign.clone(), face: false, first: item.name.clone(), second, trail }, Some(Hit::Item(n)));
    }
    fn rows(&self, page: &mut Page, items: &[&Item]) {
        for (n, item) in items.iter().enumerate() {
            self.row(page, if n > 0 { p::GAP } else { 0.0 }, item);
        }
    }

    /// A look as a phone two across: its name, and who made it.
    pub(super) fn card(&self, f: &Typography, item: &Item) -> Card<Hit> {
        let second = if self.on(item) { "On your phone".into() } else if item.checked { format!("@{}", item.by) } else { "Being checked".into() };
        // (nearly every name has room: a page is laid out for every picture of a movement, and measuring them all took longer than drawing it)
        let first = if item.name.len() < 14 { item.name.clone() } else { p::short(f, &item.name, page::under(page::TWO)) };
        Card { pic: crate::wall::listed(item, ships::TWO), sign: String::new(), first, second, hit: Some(Hit::Item(self.number(item))) }
    }

    /// What is said before anything else in the store, and mostly there is nothing: what a new Violet came without, what the Mac works on, that one restart is
    /// missing, and what there is a newer one of.
    pub(super) fn news(&self, page: &mut Page, f: &Typography) {
        let from = page.height;
        self.lost(page, f);
        if self.job.going() && !matches!(self.job.how.as_str(), "publish" | AGAIN) {
            let (sign, hit) = self.about_what();
            let says = match self.job.how.as_str() {
                "remove" => "Removing",
                "back" => "Going back",
                _ => "Installing",
            };
            page.row(20.0, El::Row { sign, face: false, first: self.job.title.clone(), second: says.into(), trail: Trail::Share(self.job.share()) }, hit);
        } else if matches!(self.job.state, State::Restart | State::Leaving) {
            let (sign, hit) = self.about_what();
            let second = if self.job.how == "remove" { "Gone after the restart" } else { "There after the restart" };
            page.row(20.0, El::Row { sign, face: false, first: self.job.title.clone(), second: second.into(), trail: Trail::None }, hit);
            self.restart(page, f, p::GAP);
        }
        for (n, item) in self.installed.own().filter_map(|c| self.index.find(&c.at.repo)).filter(|i| self.newer(i) && !self.job.going() && !self.job.of(&i.repo)).enumerate() {
            let i = self.number(item);
            page.row(if n > 0 { p::GAP } else { 20.0 }, El::Row { sign: item.sign.clone(), face: false, first: item.name.clone(), second: "There is a new one".into(), trail: Trail::Pill("Update", Hit::Renew(i)) }, Some(Hit::Item(i)));
        }
        if page.height > from {
            page.height += 8.0;
        }
    }
    /// The sign of what the Mac works on, and where that is.
    fn about_what(&self) -> (String, Option<Hit>) {
        if self.job.how == "back" {
            return ("home".into(), Some(Hit::Time));
        }
        let there = self.index.find(&self.job.about);
        let own = self.installed.own().find(|c| c.at.repo.eq_ignore_ascii_case(&self.job.about));
        (there.map(|i| i.sign.clone()).or(own.map(|c| c.sign.clone())).unwrap_or_default(), there.map(|i| Hit::Item(self.number(i))))
    }
    /// What a new Violet came without, and the key that puts it back.
    fn lost(&self, page: &mut Page, f: &Typography) {
        let Some(before) = self.time.lost(&self.installed) else { return };
        let names: Vec<String> = before.list.iter().map(|(_, n, _)| n.clone()).collect();
        page.middle(f, 24.0, &format!("Violet is new on this phone. {} not on it yet.", if names.len() == 1 { format!("{} is", names[0]) } else { format!("{} are", crate::time::names(&names)) }));
        if self.job.state == State::Failed && self.job.about == AGAIN {
            page.text(f, 14.0, &self.job.message);
        }
        if let Some((goal, on)) = self.goal_again().filter(|_| !matches!(self.job.state, State::Restart | State::Leaving)) {
            page.arrival(16.0, self.arrival(AGAIN, &goal), Hit::Again, on);
        }
    }
    /// What the Mac built is there with the next start of the phone.
    fn restart(&self, page: &mut Page, f: &Typography, gap: f32) {
        if self.job.state == State::Restart {
            page.key(gap, "Restart", "turn", true, Some(Hit::Done));
            self.note(page, f);
        } else if self.job.state == State::Leaving {
            page.off(gap, "Restarting", "");
        }
    }

    /// Whether the phone has it, and its maker a newer one since.
    fn newer(&self, item: &Item) -> bool {
        item.checked && self.installed.own().any(|c| c.at.repo.eq_ignore_ascii_case(&item.repo) && c.at.commit != item.commit)
    }

    /// What a change's one key is to be, what it does, and whether it does now. It stands where it is whatever happens, and so does the one
    /// line under it (`under`). What takes it off is another key (`beside`, `key_of`), and never where a finger has just put it on.
    fn goal(&self, item: &Item) -> (Goal, Hit, bool) {
        let ours = self.job.of(&item.repo);
        let key = |word: &str, icon| (self.job.key(ours, Says::icon(word, icon)), Hit::Do, true);
        let off = |word: &str, icon| (Goal::Off(Says::icon(word, icon)), Hit::Do, false);
        // (whatever the Mac is building: what comes with the phone is there already)
        if ships::is(&item.repo) {
            return match self.on(item) {
                true => off("On your phone", "check"),
                _ if self.rests.contains(&item.repo) => key("Use", ""),
                _ => key("Install", "get"),
            };
        }
        match self.job.state {
            State::Asked | State::Working if ours => (Goal::Comes(Says::word(if self.job.how == "remove" { "Removing" } else { "Installing" }), self.job.share()), Hit::Do, false),
            State::Allow if ours => (Goal::Lands(Says::word(ALLOW)), Hit::Do, false),
            State::Restart if ours => key("Restart", "turn"),
            State::Leaving => off("Restarting", ""),
            _ if self.job.going() => off("One at a time", ""),
            _ if !item.checked => off("Being checked", ""),
            _ if self.newer(item) => key("Update", "get"),
            _ if self.installed.has(&item.repo) => off("On your phone", "check"),
            _ => key("Install", "get"),
        }
    }
    /// The one line under that key.
    fn under(&self, item: &Item) -> String {
        let ours = self.job.of(&item.repo);
        let since = |at| format!("Since {}", crate::time::lower(&data::day(data::here(at), self.now)));
        if ships::is(&item.repo) {
            return match (self.on(item), self.trying(item)) {
                (true, _) if ships::came(&item.repo) => CAME.into(),
                (true, _) => self.time.since(&item.repo).map_or("Since today".into(), since),
                (_, true) => "Until you lock the phone".into(),
                _ if self.rests.contains(&item.repo) => "On your phone, not in use".into(),
                _ => "No restart needed".into(),
            };
        }
        match self.job.state {
            State::Asked if ours => "Asking your Mac".into(),
            State::Working | State::Allow if ours => self.job.message.clone(),
            State::Restart if ours => "One restart, and it is there".into(),
            State::Failed if ours => "It did not work".into(),
            _ if self.job.going() => format!("{} is on its way", self.job.title),
            _ if !item.checked => "It is tried before anybody gets it".into(),
            // (what it brings, here where it is offered)
            _ if self.newer(item) => if item.news.is_empty() { "There is a new one".into() } else { item.news.clone() },
            _ if self.installed.has(&item.repo) => self.time.since(&item.repo).map_or("Part of the system you installed".into(), since),
            _ if !self.paired => "Your Mac builds it. Pair it in Violet first.".into(),
            _ => "Your Mac builds it, then the phone restarts".into(),
        }
    }
    /// Which of what is installed this is; None: it is not there, or a part of a whole system.
    fn own_of(&self, item: &Item) -> Option<u16> {
        self.installed.own().position(|c| c.at.repo.eq_ignore_ascii_case(&item.repo)).map(|n| n as u16)
    }
    /// The second key of what comes with the phone, under the one that puts it on: it is tried, or goes again; and once it is on it is taken off there.
    fn beside_goal(&self, item: &Item) -> (Goal, Hit) {
        let hit = match self.own_of(item) {
            _ if self.trying(item) => Hit::Try,
            Some(n) => Hit::Remove(n),
            None if self.rests.contains(&item.repo) => Hit::Lose,
            None => Hit::Try,
        };
        (Goal::Quiet(Says::word(self.second(item))), hit)
    }
    fn second(&self, item: &Item) -> &'static str {
        match self.own_of(item) {
            _ if self.trying(item) => "Go back",
            Some(_) => "Remove",
            None if self.rests.contains(&item.repo) => "Remove",
            None => "Try",
        }
    }
    /// The page's one key for a change, and what stands under it.
    fn key_of(&self, page: &mut Page, f: &Typography, item: &Item) {
        let (goal, hit, on) = self.goal(item);
        page.arrival(20.0, self.arrival(&item.repo, &goal), hit, on);
        // what comes with the phone has a second key under that one: it can be tried first, and taken off when it is on. (The owner, 28 December: "the try and install button in the OS store should be below each other".
        // They stood side by side.) Of what the phone came with nothing can be taken off: when it is on again there is one key, and the room of the other closes.
        let two = self.leaf(item).filter(|_| ships::is(&item.repo)).map(|l| if ships::came(&item.repo) { l.one.value } else { 0.0 });
        if let Some(one) = two {
            let (goal, hit) = self.beside_goal(item);
            let closes = ((one - GOES) / (1.0 - GOES)).clamp(0.0, 1.0);
            if one <= 0.0 {
                page.arrival(p::GAP, self.arrival(&beside(&item.repo), &goal), hit, true);
            } else if one < 1.0 {
                let (now, came) = ([self.second(item).into(), self.under(item)], self.on(item));
                let (two, then) = if came { (self.leaf(item).map_or(now.clone(), |l| l.two.clone()), now[1].clone()) } else { (now, CAME.into()) };
                let y = page.height;
                page.at(TX, y + p::GAP, TW, st::KEY_H + SAYS + 20.0, El::Own(Own::Turns(one, two, then)), None);
                page.height = y + (p::GAP + st::KEY_H) * (1.0 - closes) + SAYS + 20.0;
            }
            if one <= 0.0 || one >= 1.0 {
                // (as long as the second key is still there, so is what stood under it)
                let was = self.leaf(item).filter(|_| one <= 0.0 && ships::came(&item.repo) && self.on(item)).map(|l| l.two[1].clone());
                match was {
                    Some(was) => page.say(SAYS, &was),
                    None => self.says(page, item),
                }
            }
            return;
        } else if let Some(n) = self.own_of(item).filter(|_| !self.job.going() && !matches!(self.job.state, State::Restart | State::Leaving)) {
            page.key(p::GAP, "Remove", "", false, Some(Hit::Remove(n)));
        }
        self.says(page, item);
        if self.job.state == State::Restart && self.job.of(&item.repo) {
            self.note(page, f);
        }
        if self.job.state == State::Failed && self.job.of(&item.repo) {
            // (words for the person: why, and the way round it when two do not fit)
            page.text(f, 14.0, &self.job.message);
            if let Some(other) = self.job.conflict.iter().find(|n| **n != item.name) {
                page.key(12.0, &format!("Install without {other}"), "get", false, Some(Hit::Instead));
            }
        }
    }

    /// The line under that key, as it stands now.
    fn says(&self, page: &mut Page, item: &Item) {
        match self.lines.get(&item.repo).map(Line::seen) {
            Some((words, there)) if there != p::There::WHOLE => {
                page.add(SAYS, 20.0, El::Own(Own::Says(words.into(), there)), None);
            }
            // (what it is to say from now on it says from the next picture on, as the key does: not once before the old words go)
            Some((words, _)) if !self.still => page.say(SAYS, words),
            _ => page.say(SAYS, &self.under(item)),
        }
    }
    /// What those on a page are to say; None: at once, for something else moves there.
    fn lines_of(&self, scr: Scr) -> Option<(String, String, bool)> {
        match scr {
            Scr::Item(i) => self.item(i).map(|item| (item.repo.clone(), self.under(item), self.leaf(item).is_some_and(|l| ships::came(&item.repo) && (l.one.moving() || l.was != l.one.value)))),
            Scr::Page => Some((EDIT.into(), if self.goal_yours().1 { "Edit".into() } else { String::new() }, false)),
            _ => None,
        }
    }
    /// A key that fetches something, as it stands now: on its way there, if its page is or was open.
    fn arrival(&self, about: &str, goal: &Goal) -> Arrival {
        self.arrivals.get(about).cloned().unwrap_or_else(|| first(about, goal))
    }
    /// Those on a page, and what each is to be.
    fn goals(&self, scr: Scr) -> Vec<(String, Goal)> {
        match scr {
            // (the page's one key is the last of them)
            Scr::Item(i) => self.item(i).map_or(Vec::new(), |item| {
                let second = ships::is(&item.repo).then(|| (beside(&item.repo), self.beside_goal(item).0));
                second.into_iter().chain([(item.repo.clone(), self.goal(item).0)]).collect()
            }),
            Scr::Main => self.goal_again().map(|g| (AGAIN.to_string(), g.0)).into_iter().collect(),
            Scr::Add => self.mine.first().map_or(Vec::new(), |m| vec![(format!("add {}", m.id), self.goal_add(m).0), (m.at(), self.goal_own(m).0)]),
            Scr::Page => vec![(YOURS.to_string(), self.goal_yours().0)],
            Scr::Time => vec![(TIME.to_string(), self.time.goal(&self.job))],
            _ => Vec::new(),
        }
    }
    /// A page comes up, for the first time or again: its keys and its picture stand there as things are now.
    pub fn stands(&mut self, scr: Scr) {
        for (about, goal) in self.goals(scr) {
            let new = first(&about, &goal);
            self.arrivals.entry(about).and_modify(|a| a.again(&goal)).or_insert(new);
        }
        if let Some((about, says, _)) = self.lines_of(scr) {
            self.lines.insert(about, Line::stands(says));
        }
    }
    /// One frame of them and of the keys under a finger. True while something of it moves.
    pub fn flow(&mut self, now: Instant) -> bool {
        self.frame = now;
        // (a light runs through the row of what the Mac works on, on a page that has rows)
        let mut moves = !self.still && self.job.going() && matches!(self.scr(), Scr::Main | Scr::Had | Scr::Item(_));
        for (about, goal) in self.goals(self.scr()) {
            let new = first(&about, &goal);
            let arrival = self.arrivals.entry(about).or_insert(new);
            moves |= arrival.go(&goal, now, self.still);
            if arrival.arrived() {
                fp::feel::haptic("success");
            }
        }
        if let Some((about, says, at_once)) = self.lines_of(self.scr()) {
            let line = self.lines.entry(about).or_insert_with(|| Line::stands(says.clone()));
            moves |= line.go(&says, now, self.still || at_once);
        }
        if let (Scr::Working, Some(m)) = (self.scr(), self.making.get_mut()) {
            let dt = now.saturating_duration_since(std::mem::replace(&mut m.at, now)).as_secs_f32();
            let stands = if self.job.state == State::Failed { Stands::Failed } else { Stands::Goes };
            // (after the page's own way it goes on from where it is; one nobody saw for longer stands as far as the work is)
            m.is.borrow_mut().step(self.job.share(), stands, if dt < 1.5 { dt.min(0.05) } else { dt });
        }
        if let Some(l) = &mut self.leaves {
            l.gone.advance(now, &violet::faceplate::tokens::spring::MOVE, 0.002);
            if !l.gone.moving() {
                self.leaves = None;
            }
        }
        // (yours and theirs, and the keys under them, as things are now)
        let state = match self.scr() {
            Scr::Item(i) => self.item(i).map(|item| ([self.second(item).to_string(), self.under(item)], self.on(item), self.job.of(&item.repo) && (self.job.going() || matches!(self.job.state, State::Restart | State::Leaving)))),
            _ => None,
        };
        let still = self.still;
        if let (Some((says, on, comes)), Some(leaf)) = (state, self.stack.last_mut().and_then(|o| o.leaf.as_mut())) {
            if let Some(seam) = &mut leaf.seam {
                seam.goes(on || comes, still);
                moves |= seam.step(now);
            }
            if !on {
                leaf.two = says;
            }
            leaf.was = leaf.one.value;
            leaf.one.aim_at(if on { 1.0 } else { 0.0 }, now);
            if still {
                leaf.one.set(leaf.one.target);
            }
            leaf.one.advance(now, &KEYS, 0.004);
            moves |= leaf.was != leaf.one.value;
        }
        self.fading.see(self.row_pressed());
        self.press.step(now) || moves || self.fading.moving() || self.stars.moving() || self.pics.values().any(|p| p.there() < 1.0)
    }
    /// What a phone does the first time takes many times as long. So the key that would fetch something goes once through what it will say
    /// where nobody sees it (on `cv`), and what its picture is out of focus with is made, a small part a turn, as long as nothing moves. True: something was drawn there.
    pub fn rehearse(&mut self, cv: &mut Canvas, f: &Typography) -> bool {
        let page = self.scr();
        let pics: Vec<String> = match page {
            Scr::Time => self.time.moments().get(self.time.chosen()).map(|m| self.picture_of(m)).into_iter().collect(),
            _ => self.pictures(page),
        };
        if matches!(page, Scr::Main | Scr::Time) && self.time.write(f, self) {
            return false;
        }
        if page == Scr::Main && self.timed < Time::PARTS {
            self.time.rehearse(cv, f, self.timed);
            self.timed += 1;
            return true;
        }
        let Some((_, Goal::Key(says) | Goal::Back(says))) = self.goals(page).pop().filter(|_| !self.still && !self.job.going()) else { return false };
        let more = pics.get(self.turn.target.max(0.0) as usize).and_then(|p| self.pics.get(p)).is_some_and(Picture::soften);
        if more || std::mem::replace(&mut self.rehearsed, true) {
            return false;
        }
        arrival::rehearse(cv, f, [88.0, 604.0, 264.0], &says, &Says::word("Installing"));
        true
    }
    /// A picture came. If somebody sees its phone, empty until now, it fades in there.
    pub fn came(&mut self, f: &Typography, path: String, pic: Picture) {
        let off = self.list_ref().shown();
        let shows = |el: &El| match el {
            El::Phone { pic, .. } => *pic == path,
            El::Own(Own::Both(i)) => self.both(*i).is_some_and(|two| two.contains(&path)),
            _ => false,
        };
        let seen = |p: &page::Put<Hit, Own>| shows(&p.el) && p.y < off + 800.0 && p.y + p.h > off;
        if !self.still && !self.pics.contains_key(&path) && self.page(f, self.scr()).put.iter().any(seen) {
            pic.comes();
        }
        self.pics.insert(path, pic);
    }
    /// Whether what stands on the page moves, so that all of it has to be drawn again.
    pub fn closes(&self) -> bool {
        self.leaves.is_some()
    }
    /// The row a finger is on (a key says itself how it stands: `press`).
    fn row_pressed(&self) -> Option<Hit> {
        self.pressed.filter(|_| self.down.as_ref().is_some_and(|d| d.key.is_none()))
    }

    /// What the phone will be without, if it is.
    fn note(&self, page: &mut Page, f: &Typography) {
        if !self.job.note.is_empty() {
            page.text(f, 14.0, &self.job.note);
        }
    }

    /// How many stars it has, this phone's own among them; None where nobody counts them.
    fn stars_of(&self, item: &Item) -> Option<u32> {
        if !item.public() {
            return None;
        }
        let listed = if self.index.github { item.stars as u32 } else { 0 };
        (self.index.github || self.stars.given(&item.repo)).then(|| self.stars.count(&item.repo, listed))
    }

    fn about(&self, f: &Typography, i: u16) -> Page {
        let mut page = Page { along: true, ..Page::new(800.0, true) };
        let Some(item) = self.item(i) else { return page };
        page.head(&item.name, &item.line);
        self.phone_of(&mut page, i, item);
        let only_here = item.only_here();
        let forks = self.index.forks_of(&item.repo).len();
        let about = self.abouts.get(&item.repo);
        let one = |n: u32, word: &str| (data::count(n), format!("{word}{}", if n == 1 { "" } else { "s" }));
        let none = |word: &str| ("\u{2013}".to_string(), word.to_string());
        let stars = self.stars_of(item).map_or(none("stars"), |n| one(n, "star"));
        let installs = match about {
            Some(a) => one(a.installs as u32, "install"),
            None if self.index.github => none("installs"),
            None => one(item.installs, "install"),
        };
        if item.public() {
            page.add(24.0, 50.0, El::Figures(vec![stars, installs, one(forks as u32, "fork")]), Some(Hit::Forks));
        }
        let keys = page.put.len();
        self.key_of(&mut page, f, item);
        if item.public() {
            page.star(keys, self.stars.given(&item.repo), Hit::Star);
        }
        if let Some(n) = self.mine.iter().position(|m| only_here && item.repo == m.at()).filter(|_| !self.job.going()) {
            page.key(p::GAP, "Add to the store", "put", false, Some(Hit::Add(n as u16)));
            page.say(12.0, "Only you see it until then.");
        }
        if !item.text.is_empty() {
            // (under two keys it begins right below the glass: no line of it is cut at the foot)
            let two = self.leaf(item).filter(|_| ships::is(&item.repo)).map_or(0.0, |l| if ships::came(&item.repo) { 1.0 - ((l.one.value - GOES) / (1.0 - GOES)).clamp(0.0, 1.0) } else { 1.0 });
            page.text(f, 20.0 + 16.0 * two, &item.text);
        }
        page.row(24.0, El::Row { sign: String::new(), face: true, first: format!("@{}", item.by), second: "Maker".into(), trail: Trail::Arrow }, Some(Hit::Maker));
        if let Some(from) = self.index.find(&item.from) {
            page.row(p::GAP, El::Row { sign: from.sign.clone(), face: false, first: from.name.clone(), second: "Forked from this".into(), trail: Trail::Arrow }, Some(Hit::Item(self.number(from))));
        }
        let inner: Vec<&Item> = item.with.iter().filter_map(|r| self.index.find(&r.repo)).collect();
        if !inner.is_empty() {
            page.group("Take just a part");
            self.rows(&mut page, &inner);
        }
        if item.public() {
            page.group("Forks");
            let mut rows = vec![(None, item.name.clone(), format!("By @{}", item.by), String::new(), 0)];
            rows.extend(self.index.tree(&item.repo).into_iter().map(|(g, deep)| {
                let count = if g.installs > 0 { data::count(g.installs) } else { String::new() };
                (Some(Hit::Item(self.number(g))), g.name.clone(), format!("@{}", g.by), count, deep)
            }));
            page.tree(rows);
        }
        page.violet(12.0, "Mod with Violet", Hit::Mod);
        let mut facts = vec![("Category", if item.system { SYSTEMS.to_string() } else { item.category.clone() })];
        if item.size > 0 {
            facts.push(("Size", data::megabytes(item.size)));
        }
        let date = (item.date > 0).then(|| data::day(data::here(item.date), self.now));
        if !item.public() {
            facts.extend(date.map(|d| ("Made", d)));
        } else {
            let version = about.map_or(item.version.clone(), |a| a.version.clone());
            match date {
                Some(d) if version.is_empty() => facts.push(("Version", d)),
                Some(d) => facts.push(("Version", format!("{version}, {}", crate::time::lower(&d)))),
                None if !version.is_empty() => facts.push(("Version", version)),
                None => {}
            }
            facts.push(("Code", "GitHub".into()));
        }
        page.facts(facts);
        page.height += 48.0;
        page
    }

    /// What the page of `item` has as long as it is open.
    fn leaf(&self, item: &Item) -> Option<&Leaf> {
        let is = |o: &&Over| matches!(o.scr, Scr::Item(n) if self.item(n).is_some_and(|i| i.repo == item.repo));
        self.stack.iter().rev().find(is).and_then(|o| o.leaf.as_ref())
    }
    /// A page of `item` is opened now.
    fn new_leaf(&self, item: &Item) -> Leaf {
        let ship = ships::is(&item.repo);
        let wide = if ship { ships::WIDE } else { page::ONE };
        let one = if self.on(item) { 1.0 } else { 0.0 };
        // (what comes with the phone has pictures for a phone that large)
        let yours = self.beside(item).map(|p| if ship { ships::large(&p) } else { p });
        Leaf { wide, seam: yours.map(|p| Seam::new(p, wide, ships::dark(&item.repo), ships::cut(&item.repo))), one: Motion::at(one), two: [self.second(item).into(), self.under(item)], was: one, yours: false }
    }
    /// The picture of theirs that its page shows.
    fn theirs(item: &Item) -> String {
        if ships::is(&item.repo) { ships::large(&item.picture) } else { item.picture.clone() }
    }
    /// The phone of a change's page: theirs alone, or with yours beside it. Under the phone of what comes with this one
    /// nothing is counted, so there it is as large as the page has room for.
    fn phone_of(&self, page: &mut Page, i: u16, item: &Item) {
        let Some(leaf) = self.leaf(item).filter(|l| l.seam.is_some() || l.wide > page::ONE) else { return page.turning(&item.pictures(), self.turn.value, Some(Hit::Full)) };
        let (w, h, top) = (leaf.wide, pics::tall(leaf.wide), leaf.top());
        let x = 180.0 - w / 2.0;
        let el = if leaf.seam.as_ref().is_some_and(Seam::there) {
            El::Own(Own::Both(i))
        } else {
            El::Phone { pic: Self::theirs(item), sign: String::new(), first: String::new(), second: String::new(), focus: Default::default() }
        };
        page.at(x, top, w, h, el, Some(Hit::Full));
        // (its figures begin where they do under every other phone; a key alone has more room, as at the page's other end)
        page.height = top + h + if item.public() { 4.0 } else { 12.0 };
    }
    /// The two pictures on the phone of that change's page.
    fn both(&self, i: u16) -> Option<[String; 2]> {
        let item = self.item(i)?;
        Some([self.leaf(item)?.seam.as_ref()?.yours.clone(), Self::theirs(item)])
    }
    /// Whether that phone is another than in the frame before, all of it: it comes into focus, or a picture of it has just come.
    fn both_move(&self, i: u16) -> bool {
        let coming = |two: [String; 2]| two.iter().any(|p| self.pics.get(p).is_some_and(|p| p.there() < 1.0));
        self.item(i).and_then(|t| self.arrivals.get(&t.repo)).is_some_and(|a| a.focus().moves) || self.both(i).is_some_and(coming)
    }
    /// The line between yours and theirs on the page in front, and where that phone's screen begins on the glass.
    fn seam(&self) -> Option<(&Seam, [f32; 2])> {
        let over = self.stack.last()?;
        let leaf = over.leaf.as_ref()?;
        Some((leaf.seam.as_ref()?, [180.0 - leaf.wide / 2.0, leaf.top() - over.scroll.shown()]))
    }
    fn seam_mut(&mut self) -> Option<&mut Seam> {
        self.stack.last_mut()?.leaf.as_mut()?.seam.as_mut()
    }
    /// It stands there.
    #[cfg(test)]
    pub fn line_at(&mut self, x: f32) {
        if let Some(seam) = self.seam_mut() {
            seam.stands(x);
        }
    }
    /// Whether a finger at (x, y) may push it: it is near the line, and no key lies there.
    pub fn on_seam(&self, f: &Typography, x: f32, y: f32) -> bool {
        self.seam().is_some_and(|(s, at)| s.near(x, y, at)) && matches!(self.hit(f, x, y), None | Some((Hit::Full, _)))
    }

    /// All that is on the phone, one row each. (Black as Time Machine, behind which it stands.)
    fn had(&self, f: &Typography) -> Page {
        let mut page = App::goes(true);
        page.head("On your phone", "");
        let mut any = false;
        // the newest first
        let own: Vec<_> = self.installed.own().enumerate().collect();
        let (top, none) = (page.height, own.is_empty());
        for (i, (n, c)) in own.into_iter().rev().enumerate() {
            self.leaving(&mut page, i, any);
            let there = self.index.find(&c.at.repo);
            let new = there.filter(|i| self.newer(i)).map(|i| self.number(i));
            let built = self.job.of(&c.at.repo) && matches!(self.job.state, State::Restart | State::Leaving);
            let trail = match new {
                _ if built => Trail::None,
                _ if self.job.going() && self.job.of(&c.at.repo) => Trail::Share(self.job.share()),
                // (Remove is on its page)
                Some(i) if !self.job.going() => Trail::Pill("Update", Hit::Renew(i)),
                _ => Trail::Pill("Remove", Hit::Remove(n as u16)),
            };
            let second = match new {
                _ if built => if self.job.how == "remove" { "Gone after the restart" } else { "Updated after the restart" }.into(),
                Some(_) => "There is a new one".into(),
                None => self.since_when(c),
            };
            let hit = there.map(|i| Hit::Item(self.number(i)));
            page.row(if any { p::GAP } else { 0.0 }, El::Row { sign: c.sign.clone(), face: false, first: c.name.clone(), second, trail }, hit);
            any = true;
        }
        if !none {
            self.leaving(&mut page, usize::MAX, any);
        }
        if none {
            let from = page.put.len();
            page.middle(f, 74.0, "Nothing yet. What you install shows up here, and this is where you remove it.");
            page.height += 80.0;
            if let Some(l) = &self.leaves {
                // (the last row goes, and these words come where it was)
                let (gone, end) = (l.gone.value.clamp(0.0, 1.0), page.height);
                if let (Some(a), Some(b)) = (page.put.get(from), page.put.last()) {
                    let at = [a.x, a.y - 4.0, a.w, b.y + b.h - a.y + 8.0];
                    page.at(at[0], at[1], at[2], at[3], El::Own(Own::Gone(1.0 - ((gone - 0.45) / 0.55).max(0.0))), None);
                }
                page.height = top;
                self.leaving(&mut page, l.at, false);
                page.height = top + p::ROW_H + (end - top - p::ROW_H) * gone;
            }
        }
        self.restart(&mut page, f, 12.0);
        page.height += 42.0;
        page
    }

    /// The day something came onto the phone, as its row says it.
    fn since_when(&self, c: &data::Kept) -> String {
        self.time.since(&c.at.repo).map_or(c.line.clone(), |at| data::day(data::here(at), self.now))
    }
    /// The row that is on its way out, where it stood before row `i` (or after the last): those under it come up as it goes.
    fn leaving(&self, page: &mut Page, i: usize, any: bool) {
        let Some(l) = self.leaves.as_ref().filter(|l| l.at == i || i == usize::MAX && l.at >= self.installed.own().count()) else { return };
        let (from, gone) = (page.height, l.gone.value.clamp(0.0, 1.0));
        let y = from + if any { p::GAP } else { 0.0 };
        page.at(TX, y, TW, p::ROW_H, El::Row { sign: l.sign.clone(), face: false, first: l.name.clone(), second: l.line.clone(), trail: Trail::None }, None);
        page.at(TX, y, TW, p::ROW_H, El::Own(Own::Gone((gone * 1.6).min(1.0))), None);
        // (and one gap with it)
        page.height = from + (p::ROW_H + p::GAP) * (1.0 - gone);
    }

    /// The key that puts back what a new Violet came without.
    fn goal_again(&self) -> Option<(Goal, bool)> {
        let one = self.time.lost(&self.installed)?.list.len() == 1;
        let ours = self.job.about == AGAIN;
        let key = |word: String| (self.job.key(ours, Says::icon(word, "undo")), true);
        Some(match self.job.state {
            State::Asked | State::Working if ours => (Goal::Comes(Says::word("Installing"), self.job.share()), false),
            State::Allow if ours => (Goal::Lands(Says::word(ALLOW)), false),
            _ if self.job.going() => (Goal::Off(Says::word("One at a time")), false),
            State::Failed if ours => key(self.job.conflict.last().filter(|_| !one).map_or("Try again".into(), |name| format!("Put them back without {name}"))),
            _ => key(if one { "Put it back" } else { "Put them back" }.into()),
        })
    }

    /// When a moment of the Time Machine was, inside a sentence: "Yesterday, 21:40".
    pub fn moment(&self, n: usize, m: &Moment) -> String {
        let at = data::here(m.at);
        match (n, data::day(at, self.now)) {
            (0, _) => "Now".to_string(),
            (_, d) if d == "Today" || d == "Yesterday" => format!("{d}, {}", data::clock(at)),
            (_, d) => d,
        }
    }
    /// The same beside its name: 13:05, Yesterday 21:40, 19 Dec.
    pub fn when(&self, n: usize, m: &Moment) -> String {
        if n == 0 { "Now".into() } else { data::short(data::here(m.at), self.now) }
    }
    /// Its picture: that of the newest change in it; where something only went, Home as it was then.
    pub fn picture_of(&self, m: &Moment) -> String {
        if self.time.only_less(m) && ships::built(&m.list).is_empty() { self.home_with_icons(m) } else { self.newest_of(m) }
    }
    /// What the glass shows once the phone has gone back there: Home. (Its picture may show something else of that day, a control center that is open, a note.)
    pub fn home_of(&self, m: &Moment) -> String {
        let own = self.newest_of(m);
        if ships::is(&own) { self.home_with_icons(m) } else { own }
    }
    fn newest_of(&self, m: &Moment) -> String {
        m.list.iter().rev().find_map(|(r, _, _)| self.index.find(&r.repo).map(|i| i.picture.clone())).unwrap_or_else(|| "home".into())
    }
    fn home_with_icons(&self, m: &Moment) -> String {
        m.list.iter().rev().filter(|c| ships::icons(&c.0.repo)).find_map(|(r, _, _)| self.index.find(&r.repo).map(|i| i.picture.clone())).unwrap_or_else(|| "home".into())
    }

    fn board(&self) -> Page {
        let mut page = App::goes(true);
        page.head("Leaderboard", "");
        let at = self.people.iter().position(|p| p.name.eq_ignore_ascii_case(&self.me));
        let (figure, say) = match at {
            Some(0) => (self.people[0].points, "your points: you lead".to_string()),
            Some(i) => (self.people[i - 1].points - self.people[i].points + 1, format!("points to pass @{}", self.people[i - 1].name)),
            None => (self.people.first().map_or(0, |p| p.points), self.people.first().map_or("the leaderboard is on its way".into(), |p| format!("@{} leads", p.name))),
        };
        page.at(X, 125.0, W, 64.0, El::Big(data::count(figure), " pt"), None);
        page.at(X, 195.0, W, 20.0, El::Centre(say, SOFT), None);
        page.height = 260.0;
        for (i, _) in self.people.iter().enumerate() {
            page.add(if i > 0 { p::GAP } else { 0.0 }, 86.0, El::Own(Own::Board(i, Some(i) == at)), Some(Hit::Person(i as u16)));
        }
        page.height += 36.0;
        page
    }

    fn person(&self, i: u16) -> Page {
        let mut page = Page { along: true, ..Page::new(800.0, true) };
        // (from a page of a change its maker; from the board that person)
        let name = match self.stack.iter().rev().find(|o| !matches!(o.scr, Scr::Person(_))).map(|o| o.scr) {
            Some(Scr::Item(_)) => self.item(i).map(|t| t.by.clone()),
            _ => self.people.get(i as usize).map(|p| p.name.clone()),
        }
        .unwrap_or_default();
        page.at(132.0, 48.0, 96.0, 96.0, El::Own(Own::Face(name.clone())), None);
        page.at(X, 158.0, W, 22.0, El::Title(format!("@{name}")), None);
        let place = self.people.iter().position(|p| p.name.eq_ignore_ascii_case(&name));
        let made: Vec<&Item> = self.index.items.iter().filter(|t| t.by.eq_ignore_ascii_case(&name) && t.checked).collect();
        let say = match place {
            Some(n) => format!("{} on the leaderboard", ["First", "Second", "Third", "Fourth", "Fifth"].get(n).map_or(format!("{}th", n + 1), |s| s.to_string())),
            None => format!("{} in the store", made.len()),
        };
        page.at(X, 182.0, W, 20.0, El::Centre(say, SOFT), None);
        page.height = 202.0;
        if let Some(n) = place {
            page.at(X, 238.0, W, 64.0, El::Big(data::count(self.people[n].points), " pt"), None);
            page.at(X, 308.0, W, 20.0, El::Centre(if name.eq_ignore_ascii_case(&self.me) { "your points" } else { "points" }.into(), SOFT), None);
            page.height = 328.0;
        }
        if !made.is_empty() {
            page.group("In the OS Store");
        }
        for (n, item) in made.iter().enumerate() {
            let forks = self.index.forks_of(&item.repo).len();
            // (GitHub says how often one was installed only on its own page: here how many like it)
            let (many, word) = self.stars_of(item).map_or((item.installs, "install"), |n| (n, "star"));
            let counts = format!("{} {word}{}{}", data::count(many), if many == 1 { "" } else { "s" }, if forks > 0 { format!(" · {forks} fork{}", if forks == 1 { "" } else { "s" }) } else { String::new() });
            let second = if item.public() { counts } else { item.line.clone() };
            page.row(if n > 0 { p::GAP } else { 0.0 }, El::Row { sign: item.sign.clone(), face: false, first: item.name.clone(), second, trail: Trail::Arrow }, Some(Hit::Item(self.number(item))));
        }
        page.height += 40.0;
        page
    }

    fn adding(&self, f: &Typography) -> Page {
        let mut page = Page { along: true, ..Page::new(800.0, true) };
        let Some(first) = self.mine.first() else {
            page.head("Add yours", "");
            page.height = 280.0;
            page.middle(f, 0.0, if self.paired { "What you make with Violet shows up here, ready to go into the store." } else { "What you make with Violet is on your Mac. Pair it in Violet, and it shows up here." });
            if self.paired { page.violet(32.0, "Make something with Violet", Hit::Make) } else { page.violet(32.0, "Open Violet", Hit::Violet) }
            return page;
        };
        let made = |m: &Mine| match data::day(data::here(m.when), self.now) {
            d if d == "Today" => "You made this today".to_string(),
            d if d == "Yesterday" => "You made this yesterday".into(),
            d => format!("You made this on {d}"),
        };
        page.head(&first.name, &made(first));
        page.phone(&first.picture, "", None);
        self.add_key(&mut page, f, first);
        if self.mine.len() > 1 {
            page.group("Also made by you");
            let card = |(n, m): (usize, &Mine)| {
                let [first, second] = page::small(f, &m.name, &if m.repo.is_empty() { data::day(data::here(m.when), self.now) } else { "In the store".into() });
                Card { pic: m.picture.clone(), sign: String::new(), first, second, hit: Some(Hit::Mine(n as u16)) }
            };
            page.phones(self.mine.iter().enumerate().skip(1).map(card).collect(), true);
        }
        page.height += 40.0;
        page
    }

    /// The key that puts what one made into the store: the Mac prepares it first, and says how far it is.
    fn goal_add(&self, m: &Mine) -> (Goal, bool) {
        let ours = self.job.how == "publish" && self.job.about == m.id;
        if ours && self.job.going() {
            (Goal::Comes(Says::word("Preparing"), self.job.share()), true)
        } else if !m.repo.is_empty() {
            (Goal::Off(Says::icon("In the store", "check")), false)
        } else {
            (self.job.key(ours, Says::icon("Add to the store", "put")), true)
        }
    }
    /// The key that puts it on this phone, before anybody else has it.
    fn goal_own(&self, m: &Mine) -> (Goal, Hit, bool) {
        let ours = self.job.about == m.at();
        let has = self.installed.has(&m.at()) || !m.repo.is_empty() && self.installed.has(&m.repo);
        let off = |word: &str, icon| (Goal::Off(Says::icon(word, icon)), Hit::Own(0), false);
        match self.job.state {
            State::Asked | State::Working if ours => (Goal::Comes(Says::word("Installing"), self.job.share()), Hit::Own(0), false),
            State::Allow if ours => (Goal::Lands(Says::word(ALLOW)), Hit::Own(0), false),
            State::Restart if ours => (Goal::Key(Says::icon("Restart", "turn")), Hit::Done, true),
            State::Leaving => off("Restarting", ""),
            _ if has => off("On your phone", "check"),
            _ if self.job.going() => off("One at a time", ""),
            _ => (Goal::Quiet(Says::icon("Install", "get")), Hit::Own(0), true),
        }
    }
    /// Both, for the one that was made last.
    fn add_key(&self, page: &mut Page, f: &Typography, m: &Mine) {
        let (goal, on) = self.goal_add(m);
        page.arrival(20.0, self.arrival(&format!("add {}", m.id), &goal), Hit::Add(0), on);
        if m.here.is_empty() {
            return;
        }
        let (goal, hit, on) = self.goal_own(m);
        page.arrival(p::GAP, self.arrival(&m.at(), &goal), hit, on);
        if self.job.about == m.at() && self.job.state == State::Failed {
            page.text(f, 14.0, &self.job.message);
        }
    }

    /// What is prepared, as far as that is: Violet's dots put it together, and what it will be is the phone, for it is a change of that. It is the same one as long as the work is; tried again it
    /// begins anew.
    fn making(&self) -> Rc<RefCell<Made>> {
        let (mut all, failed) = (self.making.borrow_mut(), self.job.state == State::Failed);
        if all.as_ref().is_none_or(|m| m.about != self.job.about || m.is.borrow().stands() == Stands::Failed && !failed) {
            let share = self.job.share();
            let mut is = if share > 0.1 || failed { Made::at(What::Phone, Size::Large, 120.0, share) } else { Made::begins(What::Phone, Size::Large, 120.0) };
            if failed {
                is.step(share, Stands::Failed, 99.0);
            }
            *all = Some(Making { about: self.job.about.clone(), is: Rc::new(RefCell::new(is)), at: self.frame });
        }
        all.as_ref().map(|m| m.is.clone()).expect("it is there")
    }
    /// Something of it is on its way: it has every picture of the panel.
    pub fn flies(&self) -> bool {
        self.scr() == Scr::Working && self.making.borrow().as_ref().is_some_and(|m| m.is.borrow().moves() == Moves::Flies)
    }

    fn working(&self, f: &Typography) -> Page {
        let mut page = Page::new(800.0, true);
        let failed = self.job.state == State::Failed;
        page.at(120.0, 104.0, 120.0, 120.0, El::Made(self.making()), None);
        // (nothing is downloaded here: the Mac reads it, builds it and tries it)
        let title = if failed { format!("{} is not ready", self.job.title) } else { format!("Preparing {}", self.job.title) };
        page.at(X, 250.0, W, 22.0, El::Title(title), None);
        if failed {
            page.height = 280.0;
            page.middle(f, 0.0, &self.job.message);
            return page;
        }
        page.at(X, 274.0, W, 20.0, El::Centre("You can leave. Violet tells you when it’s done.".into(), SOFT), None);
        page.height = 294.0;
        page.add(40.0, 20.0 + 44.0 * STEPS.len() as f32, El::Steps(STEPS.to_vec(), self.job.step), None);
        page
    }

    /// What you made as people will see it, before it is in the store: Edit in its corner, one key at the foot.
    fn yours(&self, f: &Typography) -> Page {
        let mut page = App::goes(true);
        if self.job.page.is_none() {
            return page;
        }
        page.head(&self.sheet.name, &self.sheet.line);
        page.turning(&self.pictures(Scr::Page), self.turn.value, Some(Hit::Full));
        if !self.sheet.text.is_empty() {
            page.text(f, if self.sheet.shots.len() > 1 { 24.0 } else { 14.0 }, &self.sheet.text);
        }
        let (goal, on) = self.goal_yours();
        // (it goes and comes back with what the key says)
        let (word, there) = self.lines.get(EDIT).map_or((if on { "Edit" } else { "" }, 1.0), |l| (l.seen().0, l.seen().1.seen));
        if !word.is_empty() {
            page.word = Some(page::Word { text: "Edit", dark: false, off: !on || self.keeping.is_some(), hit: Hit::Edit, there });
        }
        // (it goes from here into the store: its pictures stay as they are)
        page.foot = Some((El::Arrival(Box::new(self.arrival(YOURS, &goal)), Hit::Do), on.then_some(Hit::Do)));
        if self.job.state == State::Failed {
            page.text(f, 14.0, &self.job.message);
        }
        page.height += 800.0 - page::FOOT_KEY + 16.0;
        page
    }
    fn goal_yours(&self) -> (Goal, bool) {
        if self.job.state == State::Published {
            (Goal::Off(Says::icon("It’s in the store", "check")), false)
        } else if self.job.going() && self.edit.taking.is_some() {
            (Goal::Off(Says::word("Taking a picture")), false)
        } else if self.job.going() || self.goes {
            (Goal::Comes(Says::word("Adding it"), if self.goes { 0.0 } else { self.job.share() }), false)
        } else {
            (self.job.key(true, Says::icon("Add to the store", "put")), true)
        }
    }
}

// ---------------------------------------------------------------- drawing

impl App {
    pub fn t(&self) -> f64 {
        if self.still || self.begins { 0.0 } else { self.since.elapsed().as_secs_f64() }
    }

    pub fn draw(&self, cv: &mut Canvas, f: &Typography, fonts: &Fonts) {
        self.draw_scr(cv, f, fonts, self.scr(), self.list_ref().shown(), true);
    }
    /// Time Machine and the `page` it was opened from, of which one goes into the black and the other comes out of it. (Leaving it that page is in front already.)
    pub fn draw_through(&self, cv: &mut Canvas, f: &Typography, page: &Canvas) {
        cv.in_the_dark(false);
        if self.time.seen_of()[0] <= 0.0 {
            self.draw_time(cv, f, self.scr() == Scr::Time);
        }
        self.time.from_page(cv, page);
    }
    fn draw_time(&self, cv: &mut Canvas, f: &Typography, front: bool) {
        let key = self.arrival(TIME, &self.time.goal(&self.job));
        self.time.draw(cv, f, self, &key, &|h: Hit| if front { self.press.of(&h) } else { Pressed::default() });
    }

    /// The same with nothing on it under a finger.
    pub fn draw_at_rest(&self, cv: &mut Canvas, f: &Typography, fonts: &Fonts) {
        self.draw_scr(cv, f, fonts, self.scr(), self.list_ref().shown(), false);
    }
    /// The page a finger that is down would open, as soon as all of its pictures are there: it is drawn before that lifts (turns.rs `prepares`).
    pub fn leads_to(&self) -> Option<Scr> {
        let to = match self.pressed? {
            Hit::Item(i) => Scr::Item(i),
            Hit::Person(i) => Scr::Person(i),
            Hit::Board => Scr::Board,
            Hit::Plus => Scr::Add,
            _ => return None,
        };
        (self.has_of(to) == self.pictures_of(to).len()).then_some(to)
    }
    /// The pictures on that page as it comes in, and how many of them are there.
    fn pictures_of(&self, scr: Scr) -> Vec<String> {
        let Scr::Item(i) = scr else { return self.pictures(scr) };
        let Some(item) = self.item(i) else { return Vec::new() };
        let leaf = self.new_leaf(item);
        if leaf.seam.is_none() && leaf.wide <= page::ONE {
            return item.pictures().into_iter().take(1).filter(|p| !p.is_empty()).collect();
        }
        leaf.seam.filter(Seam::there).map(|s| s.yours).into_iter().chain([Self::theirs(item)]).collect()
    }
    pub fn has_of(&self, scr: Scr) -> usize {
        self.pictures_of(scr).iter().filter(|p| self.pics.contains_key(*p)).count()
    }
    /// That page as it is when it comes in, before it is opened: at its top, its signs still to be drawn, and no finger on it. Nothing is another for that.
    pub fn draw_coming(&mut self, cv: &mut Canvas, f: &Typography, fonts: &Fonts, scr: Scr) {
        let leaf = if let Scr::Item(i) = scr { self.item(i).map(|item| self.new_leaf(item)) } else { None };
        let turn = self.turn;
        if scr != Scr::Full {
            self.turn.set(0.0);
        }
        self.stack.push(Over { scr, scroll: Scroller::new(800.0, 0.0), leaf });
        self.stands(scr);
        self.begins = true;
        self.draw_scr(cv, f, fonts, scr, 0.0, false);
        self.begins = false;
        self.stack.pop();
        self.turn = turn;
    }
    /// The page under the one in front, and how far down it is.
    pub fn below(&self) -> Option<(Scr, f32)> {
        let n = self.stack.len();
        match n {
            0 => None,
            1 => Some((Scr::Main, self.front.list_ref().shown())),
            _ => Some((self.stack[n - 2].scr, self.stack[n - 2].scroll.shown())),
        }
    }
    pub fn draw_under(&self, cv: &mut Canvas, f: &Typography, fonts: &Fonts) {
        if let Some((scr, off)) = self.below() {
            self.draw_scr(cv, f, fonts, scr, off, false);
        }
    }
    /// A question is up: every finger is its own.
    pub fn asks(&self) -> bool {
        match self.scr() {
            Scr::Time => self.time.asking(),
            Scr::Edit => self.edit.ask.target > 0.0,
            _ => false,
        }
    }
    /// The pen a page is drawn with, handed to `then`.
    pub(super) fn with_pen<R>(&self, f: &Typography, front: bool, then: impl FnOnce(&Pen<Hit, Own>) -> R) -> R {
        let t = self.t();
        then(&Pen {
            f,
            pics: &self.pics,
            t,
            still: self.still,
            lit: if front && !self.still { self.frame.saturating_duration_since(self.since).as_secs_f64() } else { 0.0 },
            tone: &|h: Hit| if front { self.fading.tone(h) } else { 0.0 },
            pressed: &|h: Hit| if front { self.press.of(&h) } else { Pressed::default() },
            star: self.stars.look(),
            ask: "",
            face: &|cv: &mut Canvas, name: &str, x, y| self.faces.draw(cv, name, x, y),
            own: &|cv: &mut Canvas, what: &Own, at: [f32; 4], down, pressed| self.own(cv, f, what, at, (down, pressed), t),
            moves: &|what| matches!(what, Own::More(true)),
        })
    }

    /// The field one writes in, what stands in it, and its keyboard.
    pub fn written(&self) -> Option<(&Field, &str, &Keyboard)> {
        match self.scr() {
            Scr::Main if self.front.find.open => Some((&self.front.find.field, &self.front.find.typed, &self.front.find.keyboard)),
            Scr::Edit if self.edit.typing() => Some((&self.edit.field, self.edit.context(), self.edit.keyboard.as_ref()?)),
            _ => None,
        }
    }
    /// A page, and over it what is taken of what one writes there.
    fn paint(&self, cv: &mut Canvas, f: &Typography, page: &Page, off: f32, front: bool) {
        let draw = |cv: &mut Canvas| self.with_pen(f, front, |pen| pen.page(cv, page, off, Hit::Back, (&[], 0.0)));
        let Some((field, text, _)) = self.written().filter(|_| front) else { return draw(cv) };
        if self.scr() == Scr::Edit {
            field.between(page::HEAD, page.view);
        }
        field.around(cv, f, text, draw)
    }

    fn draw_scr(&self, cv: &mut Canvas, f: &Typography, fonts: &Fonts, scr: Scr, off: f32, front: bool) {
        // (Time Machine is black on every phone, and so is the list behind it)
        cv.in_the_dark(scr == Scr::Had || fp::look::exchanged() && scr != Scr::Time);
        let pressed = |h: Hit| if front { self.press.of(&h) } else { Pressed::default() };
        if scr == Scr::Time {
            return self.draw_time(cv, f, front);
        }
        if scr == Scr::Main {
            self.draw_front(cv, f, fonts, front);
            return fp::home_indicator(cv);
        }
        let page = self.page(f, scr);
        if page.full {
            self.draw_full(cv, pressed(Hit::Back));
            return;
        }
        self.paint(cv, f, &page, off, front);
        match scr {
            Scr::Edit => {
                self.edit.draw_keys(cv, fonts);
                if self.edit.ask.value > 0.001 {
                    let choice = |n: usize| p::Choice { says: Says::word(edit::PLACES[n].0), look: p::Look::LIGHT, pressed: pressed(Hit::Take(n as u8)) };
                    let not = p::Choice { says: Says::word("Not now"), look: p::Look::LIGHT, pressed: pressed(Hit::Not) };
                    p::pop(cv, f, self.edit.ask.value, SHOOT.0, &p::pop_lines(f, SHOOT.1), vec![vec![choice(0), choice(1)], vec![choice(2), choice(3)], vec![not]]);
                }
            }
            _ => {}
        }
        fp::home_indicator(cv);
    }

    /// What moves on the page by itself (its signs, the ring in a key, the caret), drawn again and nothing else; where that was.
    pub fn breathe(&self, cv: &mut Canvas, f: &Typography, fonts: &Fonts) -> Rect {
        let scr = self.scr();
        let mut all = Rect::new(0, 0, 0, 0);
        if matches!(scr, Scr::Time | Scr::Full) || scr == Scr::Main && self.front.moving() {
            return all;
        }
        let (page, off) = (self.page(f, scr), self.list_ref().shown());
        // (nothing under the keyboard)
        let view = st::rect(0.0, 0.0, 360.0, page.view + if page.view < 800.0 { -st::FOOT_EDGE } else { 0.0 });
        // (the signs in the keys at the foot draw themselves, as those of the page do)
        let keys = if scr == Scr::Main { self.foot_signs(f) } else { Vec::new() };
        self.with_pen(f, true, |pen| {
            let field = self.written().map_or(Vec::new(), |(field, text, _)| field.lives(text));
            for part in pen.lively(&page, off).into_iter().chain(field).chain(keys).map(|r| r.intersect(view)).filter(|r| !r.is_empty()) {
                cv.set_clip(part);
                if scr == Scr::Main { self.draw_front(cv, f, fonts, true) } else { self.paint(cv, f, &page, off, true) }
                all = all.union(part);
            }
        });
        cv.reset_clip();
        all
    }

    fn draw_full(&self, cv: &mut Canvas, pressed: Pressed) {
        let pic = self.full_picture().and_then(|k| self.pics.get(&k));
        match pic {
            Some(pic) => pics::whole(cv, pic),
            None => cv.fill(cv.bounds(), 0xFFFFFFFF),
        }
        p::disc(cv, X, p::DISC_Y, "x", pressed, false);
    }

    /// The pictures of the one thing a page is about.
    fn pictures(&self, scr: Scr) -> Vec<String> {
        match scr {
            Scr::Item(i) => self.item(i).map(Item::pictures).unwrap_or_default(),
            Scr::Page => self.sheet.shots.iter().map(|s| s.at.clone()).collect(),
            _ => Vec::new(),
        }
    }
    /// Those of the page that is open, or under the picture that fills the screen.
    pub fn all_pictures(&self) -> Vec<String> {
        self.stack.iter().rev().map(|o| self.pictures(o.scr)).find(|p| !p.is_empty()).unwrap_or_default()
    }
    /// Those the page that is open shows and may show at a touch: yours too, and as large as they are there. And for each change that is in sight what
    /// its page would show, since a page comes in with its pictures on it.
    pub fn wanted(&self, seen: &[u16]) -> Vec<String> {
        let open = self.stack.iter().filter_map(|o| Some((o.scr, o.leaf.as_ref()?))).flat_map(|(scr, l)| {
            let theirs = if let Scr::Item(i) = scr { self.item(i).map(Self::theirs) } else { None };
            l.seam.as_ref().map(|s| s.yours.clone()).into_iter().chain(theirs)
        });
        let next = seen.iter().filter_map(|i| self.item(*i)).flat_map(|item| [self.beside(item).map(|y| if ships::is(&item.repo) { ships::large(&y) } else { y }), Some(Self::theirs(item))]).flatten();
        self.all_pictures().into_iter().chain(open).chain(next).collect()
    }
    pub fn full_picture(&self) -> Option<String> {
        // (of two on one phone the one that was touched)
        if let Some(leaf) = self.stack.iter().rev().find_map(|o| o.leaf.as_ref()).filter(|l| l.yours) {
            return leaf.seam.as_ref().map(|s| s.yours.clone());
        }
        // (what comes with the phone has a larger one than the list shows)
        if let Some(own) = self.stack.iter().rev().find_map(|o| if let Scr::Item(i) = o.scr { self.item(i) } else { None }).filter(|i| ships::is(&i.repo)) {
            return Some(Self::theirs(own));
        }
        let all = self.all_pictures();
        all.get(self.turn.target.round().max(0.0) as usize).or(all.first()).cloned()
    }

    /// Where on the screen something is drawn otherwise than in the frame before, or than at rest because of a finger; None: all of the
    /// page, a question is up. `calm`: all of the first page was drawn, and no key on it is touched: then it is only the caret's place.
    pub fn rooms_if(&self, f: &Typography, calm: bool) -> Option<Vec<Rect>> {
        if calm && self.scr() == Scr::Main {
            return Some(self.written().and_then(|(field, text, _)| field.covers(text)).into_iter().collect());
        }
        self.rooms(f)
    }
    pub fn rooms(&self, f: &Typography) -> Option<Vec<Rect>> {
        let scr = self.scr();
        if scr == Scr::Time {
            return self.time.rooms(&self.press, self.arrivals.get(TIME));
        }
        if scr == Scr::Edit && self.edit.ask.value > 0.001 {
            return None;
        }
        let page = self.page(f, scr);
        let off = self.list_ref().shown();
        let mut out = self.with_pen(f, true, |pen| pen.touched(&page, off, Hit::Back));
        if let Some((seam, [x, y])) = self.seam() {
            out.extend(seam.rooms(x, y));
        }
        if scr == Scr::Main {
            out.extend(self.foot_rooms());
        }
        for q in &page.put {
            match &q.el {
                // (all that is under it closes up)
                El::Own(Own::Turns(..)) => out.push(st::rect(0.0, q.y - off - 12.0, 360.0, 800.0)),
                El::Own(Own::Says(..)) => out.push(st::rect(0.0, q.y - off - 6.0, 360.0, 32.0)),
                El::Own(Own::Both(i)) if self.both_move(*i) => out.push(page::room([q.x, q.y - off, q.w, q.h])),
                _ => {}
            }
        }
        out.extend(self.written().and_then(|(field, text, _)| field.covers(text)));
        Some(out)
    }

    fn own(&self, cv: &mut Canvas, f: &Typography, what: &Own, [x, y, w, h]: [f32; 4], (down, pressed): (f32, Pressed), t: f64) {
        match what {
            Own::Board(i, you) => {
                let Some(who) = self.people.get(*i) else { return };
                st::tile(cv, x, y, w, h, st::pressed_fill(if *you { st::CHOSEN } else { st::TILE }, st::PRESSED, down));
                f.label(cv, p::thin(34.0, 34.0), &(i + 1).to_string(), p::IN, y + 26.0, INK);
                let name = if *you { format!("@{} · you", who.name) } else { format!("@{}", who.name) };
                p::words(cv, f, &name, 94.0, y + 18.0, 177.0, INK);
                f.label(cv, p::thin(24.0, 30.0), &format!("{} pt", data::count(who.points)), 94.0, y + 38.0, INK);
                // (as far from the row's end as from its edges over and under it)
                self.faces.draw(cv, &who.name, x + w - 21.0 - p::FACE, y + 21.0);
            }
            Own::Face(name) => self.faces.draw_big(cv, name, x, y),
            Own::Gone(share) => p::pale(cv, st::rect(x, y, w, h), st::ROW_RADIUS, *share),
            Own::Both(i) => {
                let Some((item, seam)) = self.item(*i).and_then(|t| Some((t, self.leaf(t)?.seam.as_ref()?))) else { return };
                seam.draw(cv, &self.pics, &Self::theirs(item), [x, y], self.arrivals.get(&item.repo).map_or(0.0, |a| a.focus().blur));
                if down > 0.0 {
                    let e = pics::body(w);
                    p::pale(cv, st::rect(x - e, y - e, w + 2.0 * e, h + 2.0 * e), pics::round(w) + e, down * 0.28);
                }
            }
            Own::Turns(one, two, then) => turns(cv, f, [x, y], *one, two, then),
            Own::Says(words, there) => {
                let words = f.fit(p::body(), words, w);
                p::clear(cv, f, p::body(), &words, fp::snap(180.0 - f.width(p::body(), &words) / 2.0), y, p::SOFT, *there);
            }
            yours => edit::draw(cv, f, yours, [x, y, w, h], down, pressed, t),
        }
    }

    /// The key that leads to Time Machine (841 of the canvas): black, and white on a black page, as every key there that matters. Its sign is a clock that is turned back, drawn with the marker. (The owner, 27
    /// December, of the three small phones that stood in it: "I don't want the icon for the Time Machine to be the phone … I want that to be in our Tell-Violet scribble, rough sketched marker".)
    /// What it says, in this ink, so much of it: the black round it is the foot's (violet's shop/foot.rs).
    pub(super) fn machine(&self, cv: &mut Canvas, f: &Typography, at: [f32; 3], t: f64, ink: Color, there: f32) {
        let Some(ink) = p::faint(ink, there) else { return };
        let [left, top] = Self::machine_sign(f, at);
        p::sign(cv, "time", left, top, PAST, t, self.still, ink);
        f.label(cv, p::key_style(), MACHINE, left + PAST_INK[1] + 12.0, at[1] + (bar::HIGH - p::key_style().line) / 2.0, ink);
    }
    /// Where that sign stands in the key: what one sees of it and the word, 12 after it, are together in the middle.
    pub(super) fn machine_sign(f: &Typography, [x, y, w]: [f32; 3]) -> [f32; 2] {
        let both = PAST_INK[1] - PAST_INK[0] + 12.0 + f.width(p::key_style(), MACHINE);
        [(x + (w - both) / 2.0 - PAST_INK[0]).round(), y + (bar::HIGH - PAST) / 2.0]
    }

    // ------------------------------------------------------------ touch

    /// What lies under a finger, and whether it is in what scrolls.
    pub fn hit(&self, f: &Typography, x: f32, y: f32) -> Option<(Hit, bool)> {
        let scr = self.scr();
        if scr == Scr::Time {
            return self.time.hit(&self.job, x, y).map(|h| (h, false));
        }
        if scr == Scr::Edit && self.edit.ask.target > 0.0 {
            let at = match p::pop_at(x, y, p::pop_lines(f, SHOOT.1).len(), &[2, 2, 1]) {
                Ok(Some(n @ 0..=3)) => Some(Hit::Take(n as u8)),
                Ok(None) => None,
                Ok(Some(_)) | Err(()) => Some(Hit::Not),
            };
            return at.map(|h| (h, false));
        }
        let hit = self.page(f, scr).hit(x, y, self.list_ref().shown(), Hit::Back);
        // (the picture fills the screen: beside the cross a touch goes on to the next one, and after the last back)
        let cross = (x - X - 22.0).hypot(y - p::DISC_Y - 22.0) < 28.0;
        if scr == Scr::Full && !cross && self.turn.target as usize + 1 < self.all_pictures().len() { Some((Hit::Next, false)) } else { hit }
    }

    pub fn touch(&mut self, f: &Typography, kind: u16, x: f32, y: f32, t_us: u64) -> Option<Ask> {
        let now = Instant::now();
        self.quiet = false;
        if let Some(ask) = self.time.ask.as_mut().filter(|_| self.stack.last().is_some_and(|o| o.scr == Scr::Time)) {
            self.time.asks = true;
            if ask.touch(kind, x, y, t_us) != Some(Said::Yes) {
                return None;
            }
            let (choice, m) = self.time.choice()?;
            // (what the Mac has nothing to do for is done at once)
            let Some(list) = choice.build else { return Some(Ask::WearAgain(choice.worn)) };
            return Some(Ask::Build { how: "back", about: format!("{}", m.at), title: crate::time::title(self, self.time.chosen()), list });
        }
        if self.scr() == Scr::Main {
            if let Some(hit) = self.touch_front(f, kind, x, y, t_us) {
                return self.act(f, hit?);
            }
            let ask = self.touch_page(f, kind, x, y, t_us, now);
            if self.chooses() {
                // (over the card the page scrolls, and nothing on it is pressed: a touch beside a card only closes that)
                self.lets_go();
            }
            self.touched_front(f, kind, ask.is_none());
            return ask;
        }
        // the words of the field that is open, and what is taken of them
        if self.scr() == Scr::Edit && self.edit.touch(kind, x, y) {
            self.cancel_touch();
            self.quiet = kind != TOUCH_UP;
            return None;
        }
        // the phones and the wheel are the finger's own; the keys are looked up as everywhere
        if self.scr() == Scr::Time && self.time.touch(kind, x, y, t_us) {
            self.lets_go();
            self.down = None;
            return None;
        }
        self.touch_page(f, kind, x, y, t_us, now)
    }
    /// A finger on what scrolls, and on what stands over that.
    fn touch_page(&mut self, f: &Typography, kind: u16, x: f32, y: f32, t_us: u64, now: Instant) -> Option<Ask> {
        match kind {
            TOUCH_DOWN => {
                self.lead = None;
                self.lets_go();
                let scr = self.scr();
                let hit = self.hit(f, x, y);
                let view = self.page(f, scr).view;
                let asks = scr == Scr::Edit && self.edit.ask.target > 0.0;
                let in_list = y < view && !matches!(hit, Some((_, false))) && scr != Scr::Time && !asks;
                let caught = in_list && self.list().down(y, t_us, now);
                let mut d = Down { at: (x, y), in_list, ..Down::default() };
                // (beside the line it is the line that is touched, not the phone; up and down the page is pushed from there as from anywhere)
                d.seam = (!caught && self.on_seam(f, x, y)).then_some((false, t_us));
                if let Some((hit, _)) = hit.filter(|_| !caught && d.seam.is_none()) {
                    self.pressed = Some(hit);
                    d.key = self.place_of(f, hit).map(|at| (hit, at));
                    if d.key.is_some() {
                        self.press.down(hit);
                    }
                }
                self.quiet = !caught;
                if self.pressed == Some(Hit::Full) {
                    if let Some(leaf) = self.stack.last_mut().and_then(|o| o.leaf.as_mut()) {
                        leaf.yours = leaf.seam.as_ref().is_some_and(|s| s.on_yours(x, 180.0 - leaf.wide / 2.0));
                    }
                }
                if self.pressed == Some(Hit::Full) && self.all_pictures().len() > 1 {
                    d.turns = Some((self.turn.value, false));
                    d.trail.start(t_us, x, y);
                }
                self.down = Some(d);
                None
            }
            TOUCH_MOVE => {
                let d = self.down.as_mut()?;
                let (dx, dy) = (x - d.at.0, y - d.at.1);
                if let Some((pushes, since)) = &mut d.seam {
                    let begins = !*pushes && dx.abs() > gesture::SLOP && dx.abs() >= dy.abs();
                    if *pushes || begins {
                        *pushes = true;
                        self.quiet = true;
                        // (from where it was clear that the finger goes sideways, however far it is by now: so the line follows a fast one as it does a slow one)
                        let (from, since, still) = (d.at.0 + gesture::SLOP.copysign(dx), *since, self.still);
                        if let Some(seam) = self.seam_mut() {
                            if begins {
                                seam.touch(TOUCH_DOWN, from, since, still);
                            }
                            seam.touch(TOUCH_MOVE, x, t_us, still);
                        }
                        return None;
                    }
                    // (it goes up or down: the page is pushed)
                    if dy.abs() > gesture::SLOP {
                        d.seam = None;
                    }
                }
                if let Some((from, turning)) = &mut d.turns {
                    d.trail.add(t_us, x, y);
                    if *turning || dx.abs() > gesture::SLOP && dx.abs() > dy.abs() {
                        if !*turning {
                            *turning = true;
                            // (from here one to one, the slop taken out)
                            *from += dx.signum() * gesture::SLOP / page::TURN;
                            // (it came down on a phone, which is no key)
                            self.pressed = None;
                        }
                        let (at, end) = (*from - dx / page::TURN, self.all_pictures().len() as f32 - 1.0);
                        self.turn.set(if at < 0.0 { at * 0.32 } else if at > end { end + (at - end) * 0.32 } else { at });
                        return None;
                    }
                }
                // (a key goes a little way with the finger, so only up and down is a list pulled from under it)
                let far = if d.key.is_some() { dy.abs() > gesture::SLOP && dy.abs() >= dx.abs() } else { dx.hypot(dy) > gesture::SLOP };
                let (in_list, key) = (d.in_list, d.key);
                if in_list && (self.list_ref().tracking() || far) {
                    if !self.list_ref().tracking() {
                        self.lets_go();
                    }
                    self.list().moved(y, t_us);
                    return None;
                }
                if in_list {
                    self.list().sample(y, t_us);
                }
                self.quiet = true;
                if let Some((hit, at)) = key {
                    // near its key the finger presses it; farther off nothing will happen, until it comes back. (Clearly across it is a swipe, also where no page lies under this one)
                    let (on, was) = (page::on_key(at, x, y) && !(in_list && fp::back::across(dx, dy)), self.pressed.is_some());
                    if on && !was {
                        self.pressed = Some(hit);
                        self.press.back();
                    } else if !on && was {
                        self.pressed = None;
                        self.press.leave();
                    }
                } else if !in_list && self.pressed.is_some_and(|h| fp::back::across(dx, dy) || self.hit(f, x, y).map(|h| h.0) != Some(h)) {
                    self.pressed = None;
                }
                None
            }
            TOUCH_UP => {
                let mut d = self.down.take()?;
                let pressed = self.pressed.take();
                self.press.up();
                if d.seam.is_some_and(|s| s.0) {
                    let still = self.still;
                    if let Some(seam) = self.seam_mut() {
                        seam.touch(TOUCH_UP, x, t_us, still);
                    }
                    self.quiet = true;
                    self.list().cancel(now);
                    return None;
                }
                if let Some((_, true)) = d.turns {
                    d.trail.add(t_us, x, y);
                    let speed = (-d.trail.velocity().0 / page::TURN).clamp(-8.0, 8.0);
                    let (was, end) = (self.turn.value, self.all_pictures().len() as f32 - 1.0);
                    // (a flick goes on to the next one, never over it)
                    let to = if speed.abs() > 1.0 { if speed > 0.0 { was.floor() + 1.0 } else { was.ceil() - 1.0 } } else { was.round() };
                    self.turn.to(to.clamp(0.0, end), speed);
                    self.list().cancel(now);
                    return None;
                }
                if d.in_list {
                    self.list().up(t_us, now);
                }
                // (a tap beside the field that is open closes it)
                if pressed.is_none() && d.in_list && self.scr() == Scr::Edit && !self.list_ref().moving() && self.edit.on.is_some() && (x - d.at.0).hypot(y - d.at.1) < gesture::SLOP {
                    self.edit.open(None);
                }
                // (what leads to Violet becomes her page: faceplate/leads.rs)
                if let Some((_, at)) = d.key {
                    fp::leads::touched(at, st::FOOT_CORNER.min(at[3] / 2.0));
                }
                self.act(f, pressed?)
            }
            _ => None,
        }
    }

    /// Where on the screen the key is that `hit` presses. None: it is a row, or a phone.
    fn place_of(&self, f: &Typography, hit: Hit) -> Option<[f32; 4]> {
        let scr = self.scr();
        if scr == Scr::Time {
            return self.time.place_of(hit);
        }
        if scr == Scr::Edit && self.edit.ask.target > 0.0 {
            let n = match hit {
                Hit::Take(n) => n as usize,
                _ => 4,
            };
            return p::pop_place(&[2, 2, 1], n);
        }
        let (page, off) = (self.page(f, scr), self.list_ref().shown());
        page.key_of(f, hit, off, Hit::Back).or_else(|| page.put.iter().rev().find(|q| q.hit == Some(hit) && matches!(q.el, El::Own(Own::Cross | Own::More(_) | Own::Kind(..)))).map(|q| [q.x, q.y - off, q.w, q.h]))
    }
    /// The phones Time Machine shows soon are made ready beside the loop: those round the one in front, or in the store the newest.
    pub fn deepen(&mut self, at_once: bool) {
        let from = self.time.chosen().saturating_sub(2);
        let names: Vec<String> = self.time.moments().iter().skip(from).take(NEAR).map(|m| self.picture_of(m)).collect();
        self.time.near(&names, &self.pics, at_once);
    }

    /// A finger is on nothing any more: what it does belongs to something else.
    fn lets_go(&mut self) {
        self.pressed = None;
        self.press.up();
        if let Some(d) = &mut self.down {
            d.key = None;
        }
    }

    /// The finger has the page: nothing on it is pressed any more, nor gets lighter again (the same thing may stand on the page under it).
    pub fn rests(&mut self) {
        self.cancel_touch();
        self.press.rest();
        self.fading.clear();
    }
    pub fn cancel_touch(&mut self) {
        self.lets_go();
        self.front.lifted();
        if self.down.take().is_some_and(|d| d.turns.is_some_and(|t| t.1)) {
            self.turn.to(self.turn.value.round(), 0.0);
        }
        if let Some(seam) = self.seam_mut() {
            seam.cancel();
        }
        self.time.cancel();
        self.list().cancel(Instant::now());
    }

    fn build(&self, how: &'static str, item: &Item) -> Ask {
        let list = if how == "remove" { self.installed.without(&item.repo) } else { self.installed.with(item) };
        Ask::Build { how, about: item.repo.clone(), title: item.name.clone(), list }
    }

    pub fn act(&mut self, f: &Typography, hit: Hit) -> Option<Ask> {
        fp::feel::haptic("tick");
        let page = self.scr();
        let shown = match page {
            Scr::Item(i) => self.item(i).cloned(),
            _ => None,
        };
        Some(match hit {
            Hit::Back => Ask::Close,
            Hit::Do | Hit::Try | Hit::Done | Hit::Go | Hit::Instead | Hit::Remove(_) | Hit::Renew(_) | Hit::Again | Hit::Own(_) if self.job.state == State::Leaving => return None,
            Hit::Plus => Ask::Open(Scr::Add),
            Hit::Kinds | Hit::Fold | Hit::Search | Hit::Clear | Hit::Of(_) => {
                match hit {
                    Hit::Kinds => self.grows(true),
                    // (the way back is out of the search first)
                    Hit::Fold if !self.front.find.open => self.grows(false),
                    Hit::Search => self.searches(f, true),
                    Hit::Of(n) => self.turns_to(f, n as usize),
                    _ => self.searches(f, false),
                }
                return None;
            }
            Hit::Item(i) => Ask::Open(Scr::Item(i)),
            Hit::Person(i) => Ask::Open(Scr::Person(i)),
            Hit::Maker => match page {
                Scr::Item(i) => Ask::Open(Scr::Person(i)),
                _ => return None,
            },
            Hit::Full => Ask::Open(Scr::Full),
            Hit::Next => {
                self.turn.set(self.turn.target + 1.0);
                return None;
            }
            Hit::Forks => Ask::Glide(self.forks_at(f)),
            // (what was changed just now is not on the Mac yet: it goes when it is)
            Hit::Do if page == Scr::Page && self.keeping.is_some() => {
                self.goes = true;
                return None;
            }
            Hit::Do if page == Scr::Page => Ask::Publish,
            Hit::Done if page == Scr::Edit => Ask::Keep,
            Hit::Do | Hit::Done | Hit::Go if self.job.state == State::Restart => Ask::Restart,
            Hit::Go if !self.paired && self.time.choice().is_none_or(|(c, _)| c.build.is_some()) => Ask::Violet,
            Hit::Go => {
                self.time.ask = self.time.question(f, self);
                // (its phone may fill the glass then)
                if let Some(name) = self.time.moments().get(self.time.chosen()).map(|m| self.home_of(m)) {
                    self.time.may_fill(&name, &self.pics);
                }
                return None;
            }
            Hit::Not => {
                self.edit.ask.to(0.0, 0.0);
                return None;
            }
            Hit::Do => {
                let item = shown?;
                if let Some(form) = ships::form(&item.repo) {
                    return Some(if self.trying(&item) { Ask::Ends(true) } else { Ask::Wear(form, false) });
                }
                if !self.paired {
                    Ask::Violet
                } else {
                    self.build(if self.installed.has(&item.repo) { "update" } else { "install" }, &item)
                }
            }
            Hit::Try => {
                let item = shown?;
                if self.trying(&item) { Ask::Ends(false) } else { Ask::Try(item.repo) }
            }
            Hit::Renew(_) if !self.paired => Ask::Violet,
            Hit::Renew(i) => {
                let item = self.item(i)?.clone();
                self.build("update", &item)
            }
            Hit::Instead => {
                let item = shown?;
                let other = self.job.conflict.iter().find(|n| **n != item.name).cloned()?;
                let gone = self.installed.own().find(|c| c.name == other).map(|c| c.at.repo.clone()).unwrap_or_default();
                let list = self.installed.with(&item).into_iter().filter(|r| r.repo != gone).collect();
                Ask::Build { how: "install", about: item.repo.clone(), title: item.name.clone(), list }
            }
            Hit::Remove(n) => {
                let c = self.installed.own().nth(n as usize)?.clone();
                if let Some(before) = ships::without(&c.at.repo) {
                    return Some(Ask::Wear(before, true));
                }
                Ask::Build { how: "remove", about: c.at.repo.clone(), title: c.name.clone(), list: self.installed.without(&c.at.repo) }
            }
            Hit::Lose => {
                ships::loses(&shown?.repo);
                self.rests = ships::rest();
                return None;
            }
            Hit::Again if !self.paired => Ask::Violet,
            Hit::Again => {
                let gone = self.job.conflict.last().filter(|_| self.job.state == State::Failed && self.job.about == AGAIN).cloned().unwrap_or_default();
                let list = self.time.lost(&self.installed)?.list.iter().filter(|(_, n, _)| *n != gone).map(|(r, _, _)| r.clone()).collect();
                Ask::Build { how: AGAIN, about: AGAIN.into(), title: "Your changes".into(), list }
            }
            Hit::Mod if shown.as_ref().is_some_and(Item::only_here) => Ask::Mod(format!("Change {}, the change to my phone’s system I made with you: ", shown?.name)),
            Hit::Mod if shown.as_ref().is_some_and(|i| ships::is(&i.repo)) => Ask::Mod(ships::asks(&shown?.repo)?),
            Hit::Mod => {
                let item = shown?;
                Ask::Mod(format!("Mod {} for me. Copy it to my GitHub and change this: ", item.link()))
            }
            // (a star is given on GitHub by who is signed in there: the owner's Mac)
            Hit::Star if !self.paired => Ask::Violet,
            Hit::Star => {
                let item = shown?;
                self.stars.turn(&item.repo, if self.index.github { item.stars as u32 } else { 0 });
                return None;
            }
            Hit::Time | Hit::Yours => {
                self.time.start(0);
                Ask::Open(Scr::Time)
            }
            Hit::Had => Ask::Open(Scr::Had),
            Hit::Board => Ask::Open(Scr::Board),
            Hit::Mine(n) => {
                let m = self.mine.remove(n as usize);
                self.mine.insert(0, m);
                self.list().set(0.0);
                return None;
            }
            Hit::Add(n) => {
                let m = self.mine.get(n as usize)?;
                if self.job.how == "publish" && self.job.about == m.id && self.job.going() { Ask::Open(Scr::Working) } else { Ask::Prepare(m.id.clone()) }
            }
            Hit::Own(n) => {
                let m = self.mine.get(n as usize)?.clone();
                if !self.paired {
                    return Some(Ask::Violet);
                }
                let at = Ref { repo: m.at(), commit: m.here.clone() };
                Ask::Build { how: "install", about: at.repo.clone(), title: m.name.clone(), list: self.installed.with_one(at, &m.part, m.system) }
            }
            Hit::Edit => {
                self.edit = Edit::begin(self.sheet.clone(), self.job.page.as_ref().is_some_and(|m| m.system));
                Ask::Open(Scr::Edit)
            }
            Hit::Field(n) => {
                self.edit.open((self.edit.on != Some(n)).then_some(n));
                if !self.edit.typing() {
                    return None;
                }
                Ask::Glide(self.edit.reach(f, self.list_ref().offset()))
            }
            Hit::Kind(n) => {
                self.edit.choose(n as usize);
                return None;
            }
            Hit::Away(n) => {
                self.edit.away(n as usize);
                return None;
            }
            Hit::More if !self.paired => Ask::Violet,
            Hit::More => {
                self.edit.open(None);
                self.edit.ask.to(1.0, 0.0);
                return None;
            }
            Hit::Take(n) => {
                self.edit.ask.to(0.0, 0.0);
                Ask::Shoot(n as usize)
            }
            Hit::Done => return None,
            Hit::Make => Ask::Make(if page == Scr::Main && self.front.find.finding() { self.front.find.typed.trim().to_string() } else { String::new() }),
            Hit::Retry => Ask::Refresh,
            Hit::Violet => Ask::Violet,
        })
    }

    pub fn open(&mut self, f: &Typography, scr: Scr) {
        if scr != Scr::Full {
            self.turn.set(0.0);
        }
        let leaf = match scr {
            Scr::Item(i) => self.item(i).map(|item| self.new_leaf(item)),
            _ => None,
        };
        if self.stack.is_empty() {
            self.front.settle();
        }
        self.stack.push(Over { scr, scroll: Scroller::new(800.0, 0.0), leaf });
        self.since = Instant::now();
        self.stands(scr);
        self.fit(f);
    }

    /// The lists know how far they scroll (after something on the page changed).
    pub fn fit(&mut self, f: &Typography) {
        self.front.laid_anew();
        self.stock();
        let page = self.page(f, self.scr());
        let (view, max) = (page.view, page.max());
        // (the keyboard goes, and the page stood further up than it can without it: it comes down with it)
        let (at, held) = (self.list_ref().offset(), self.list_ref().moving() || self.list_ref().tracking());
        if self.scr() == Scr::Edit && self.edit.goes_down() && at > max {
            if !self.edit.room.goes() && !held {
                self.edit.rides(at, max);
            }
            return self.list().resize(view, at);
        }
        if self.scr() == Scr::Main && self.front.find.finding() {
            return self.front.find.fit(view, max);
        }
        self.list().resize(view, max);
    }

    /// Where the page's forks begin, for the figure that leads there.
    pub fn forks_at(&self, f: &Typography) -> f32 {
        let page = self.page(f, self.scr());
        let y = page.put.iter().find(|p| matches!(p.el, El::Tree(_))).map_or(0.0, |p| p.y - 120.0);
        y.clamp(0.0, page.max())
    }
}

#[cfg(test)]
mod tests;
